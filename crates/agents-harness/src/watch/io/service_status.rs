//! Reading the **public status pages** of the services the machine depends on.
//!
//! They run on statuspage.io, where the summary endpoint (version 2 of the API) returns the same shape for every page. No authentication, and nothing is sent but a read.
//! Give the **final URL**: some of these redirect (`status.anthropic.com` → `status.claude.com`), and relying on redirects being followed means a
//! configuration that does not follow them fails silently. The watcher stays up and calls this repeatedly, so there is always a time limit, and what
//! could not be fetched becomes a row saying so.

use std::thread;
use std::time::Duration;

use crate::msg;
use crate::watch::core::service_status::{parse_service_summary, unavailable_service};
use crate::watch::core::types::machine::ServiceCard;
use crate::watch::io::http::{self, Failure};

/// The limit on one summary request.
const FETCH_TIMEOUT: Duration = Duration::from_secs(6);
/// How long the cards are kept before they are read again: a minute, fast enough to notice and slow enough not to be noticed.
pub const TTL_MS: i64 = 60_000;

/// One status page. `name` appears on the panel as written here, and `page` is what a person opens: the summary URL is derived from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceSpec {
    pub name: String,
    pub page: String,
}

/// The status pages that matter to a machine running these CLIs.
pub fn default_services() -> Vec<ServiceSpec> {
    [
        ("Claude", "https://status.claude.com"),
        ("OpenAI", "https://status.openai.com"),
    ]
    .iter()
    .map(|(name, page)| ServiceSpec {
        name: (*name).to_string(),
        page: (*page).to_string(),
    })
    .collect()
}

fn summary_url(page: &str) -> String {
    format!("{}/api/v2/summary.json", page.trim_end_matches('/'))
}

fn fetch_one(spec: &ServiceSpec) -> ServiceCard {
    match http::get(&summary_url(&spec.page), &[], FETCH_TIMEOUT) {
        Ok(response) if (200..300).contains(&response.status) => {
            parse_service_summary(&spec.name, &spec.page, &response.body)
        }
        Ok(response) => unavailable_service(
            &spec.name,
            &spec.page,
            &msg!(
                "watch.services.status",
                "status ページが {status} を返した",
                status = response.status
            ),
        ),
        Err(error) => unavailable_service(
            &spec.name,
            &spec.page,
            &msg!(
                "watch.services.unreachable",
                "status ページに接続できない（{detail}）",
                detail = match error {
                    Failure::Timeout => msg!("watch.services.timeout", "タイムアウト"),
                    Failure::Transport(text) => text,
                }
            ),
        ),
    }
}

/// The reader of the status cards. It owns the cache, so one of these per `harness watch`.
pub struct ServiceStatus {
    services: Vec<ServiceSpec>,
    ttl_ms: i64,
    cache_at_ms: Option<i64>,
}

impl ServiceStatus {
    pub fn new(services: Vec<ServiceSpec>) -> ServiceStatus {
        ServiceStatus::with_ttl(services, TTL_MS)
    }

    fn with_ttl(services: Vec<ServiceSpec>, ttl_ms: i64) -> ServiceStatus {
        ServiceStatus {
            services,
            ttl_ms,
            cache_at_ms: None,
        }
    }

    /// The cards read at `now_ms`, or None while the previous answer is still fresh (the caller keeps what it has).
    pub fn cards(&mut self, now_ms: i64) -> Option<Vec<ServiceCard>> {
        if self.cache_at_ms.is_some_and(|at| now_ms - at < self.ttl_ms) {
            return None;
        }
        // The pages are asked at the same time: each has its own six seconds.
        let cards = thread::scope(|scope| {
            let handles: Vec<_> = self
                .services
                .iter()
                .map(|spec| scope.spawn(move || fetch_one(spec)))
                .collect();
            handles
                .into_iter()
                .zip(&self.services)
                .map(|(handle, spec)| {
                    handle.join().unwrap_or_else(|_| {
                        unavailable_service(
                            &spec.name,
                            &spec.page,
                            &msg!("watch.services.read_failed", "読み取りに失敗した"),
                        )
                    })
                })
                .collect()
        });
        self.cache_at_ms = Some(now_ms);
        Some(cards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::machine::ServiceIndicator;
    use crate::watch::io::test_scripts::serve;
    use std::net::TcpListener;

    fn reply(status: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    }

    fn spec(name: &str, page: &str) -> ServiceSpec {
        ServiceSpec {
            name: name.to_string(),
            page: page.to_string(),
        }
    }

    #[test]
    fn the_summary_of_the_page_becomes_a_card_and_is_kept_for_a_minute() {
        let (page, seen) = serve(vec![reply(
            "200 OK",
            r#"{"status":{"indicator":"minor","description":"Partially Degraded"},"components":[{"name":"API","status":"degraded_performance"}]}"#,
        )]);
        let mut status = ServiceStatus::new(vec![spec("Claude", &format!("{page}/"))]);
        let cards = status.cards(5_000).expect("the first read");
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].indicator, ServiceIndicator::Minor);
        assert_eq!(cards[0].degraded, ["API (degraded_performance)"]);
        // The page given with a trailing slash still asks for the summary path once.
        let request_lines: Vec<String> = seen
            .lock()
            .unwrap()
            .iter()
            .map(|request| request.lines().next().unwrap_or("").to_string())
            .collect();
        assert_eq!(request_lines, ["GET /api/v2/summary.json HTTP/1.1"]);
        assert_eq!(
            cards[0].page_url,
            format!("{page}/"),
            "the page a person opens is the one given"
        );
        assert_eq!(status.cards(5_000 + TTL_MS - 1), None);
        assert!(status.cards(5_000 + TTL_MS).is_some());
    }

    #[test]
    fn a_page_that_fails_keeps_its_row_with_the_reason() {
        // Failing examples: a 503, a body that is not a summary, and a port nothing listens on. Passing example: the page next to them still reads.
        let (down, _seen) = serve(vec![reply("503 Service Unavailable", "")]);
        let (odd, _seen) = serve(vec![reply("200 OK", "<html>")]);
        let (good, _seen) = serve(vec![reply(
            "200 OK",
            r#"{"status":{"indicator":"none","description":"ok"}}"#,
        )]);
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}", listener.local_addr().unwrap())
        };
        let mut status = ServiceStatus::new(vec![
            spec("Down", &down),
            spec("Odd", &odd),
            spec("Good", &good),
            spec("Closed", &closed),
        ]);
        let cards = status.cards(0).unwrap();
        assert_eq!(
            cards.iter().map(|card| card.name.as_str()).collect::<Vec<_>>(),
            ["Down", "Odd", "Good", "Closed"]
        );
        assert!(cards[0].error.as_deref().unwrap().contains("503"), "{:?}", cards[0]);
        assert_eq!(
            cards[1].error.as_deref(),
            Some(msg!("watch.services.unreadable", "応答を読めなかった").as_str())
        );
        assert_eq!(
            (cards[2].indicator, cards[2].error.clone()),
            (ServiceIndicator::None, None)
        );
        assert!(cards[3].error.is_some());
        for failed in [&cards[0], &cards[1], &cards[3]] {
            assert_eq!(failed.indicator, ServiceIndicator::Unknown);
        }
    }

    #[test]
    fn the_defaults_are_the_two_final_urls() {
        let services = default_services();
        assert_eq!(
            services.iter().map(|spec| spec.page.as_str()).collect::<Vec<_>>(),
            ["https://status.claude.com", "https://status.openai.com"]
        );
    }
}
