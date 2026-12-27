//! HTTPS requests inside the process (`ureq` with rustls). Used by the quota, tools, and services readers.
//!
//! Why not `curl`: a request carries an OAuth token, and the dashboard promises that **the token appears in no log, no event, and no file**. A `curl`
//! child would show the token in `ps` if it were in argv, and would put it on disk if it were passed through a temporary file
//! (→ docs/decisions/architecture.md#watch-の依存は-libc-と-https-の-crate-を足す). Headers are arguments of `get` and are not kept, and
//! nothing here prints a request or an error that contains one.
//!
//! The trust roots are the ones bundled in the executable (`webpki-roots`), so a machine without a certificate store behaves the same.
//!
//! The crypto provider is `ring`, and each agent is handed it (`tls_config`): ureq is built without one, and panics at the TLS handshake when it has none.

use std::sync::Arc;
use std::time::{Duration, Instant};

/// The upper limit of a response body that is read (bytes). The responses read here are small JSON documents.
const BODY_LIMIT: u64 = 2 * 1024 * 1024;

/// A response that arrived. A status of 400 or above is still a response: the caller decides what 403 and 429 mean (they have back-offs).
#[derive(Debug, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// The response headers, with the names in lower case. A header that appears twice appears twice here.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl Response {
    /// The value of the first header called `name` (compared without regard to case), or None. The callers read `Retry-After` (the quota and releases back-offs) and
    /// `x-ratelimit-reset` this way.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Why no response arrived.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The time limit passed.
    Timeout,
    /// The connection, the TLS handshake, or reading the body failed. The text is the library's, which never contains a header.
    Transport(String),
}

/// GET `url` with `headers`, giving up after `timeout` in total. No redirect is followed to another scheme. A request that is interrupted by a signal (EINTR) is sent again
/// with the time that is left, so a child of this process that ends while the request waits does not turn a wait into a failure.
pub fn get(url: &str, headers: &[(&str, &str)], timeout: Duration) -> Result<Response, Failure> {
    retry_interrupted(timeout, |remaining| get_once(url, headers, remaining))
}

/// Runs `attempt` with the time that is left of `timeout`, and runs it again while it fails with an interrupted system call (the connection, a send, or a read of the
/// body alike). When no time is left it is a `Timeout` and `attempt` is not run again. A GET can be sent again, so a second request does no harm.
fn retry_interrupted(
    timeout: Duration,
    mut attempt: impl FnMut(Duration) -> Result<Response, ureq::Error>,
) -> Result<Response, Failure> {
    let deadline = Instant::now() + timeout;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(Failure::Timeout);
        }
        match attempt(remaining) {
            // Interrupted: try again with the time left
            Err(ureq::Error::Io(error)) if error.kind() == std::io::ErrorKind::Interrupted => {}
            other => return other.map_err(classify),
        }
    }
}

/// One request and the read of its body, with `timeout` for the two together.
fn get_once(url: &str, headers: &[(&str, &str)], timeout: Duration) -> Result<Response, ureq::Error> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .tls_config(tls_config())
        .build()
        .into();
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.call()?;
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .filter_map(|(name, value)| Some((name.as_str().to_ascii_lowercase(), value.to_str().ok()?.to_string())))
        .collect();
    let body = response.body_mut().with_config().limit(BODY_LIMIT).read_to_string()?;
    Ok(Response { status, headers, body })
}

/// The TLS settings of an agent: ureq's defaults (the bundled roots, verification on) with the `ring` provider. Handed to each agent rather than installed for the process,
/// so that no request depends on something else having run first.
fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(ring_provider()))
        .build()
}

/// The one call of a function rustls deprecates.
#[expect(
    deprecated,
    reason = "ring stays: docs/decisions/architecture.md#watch-の依存は-libc-と-https-の-crate-を足す"
)]
fn ring_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn classify(error: ureq::Error) -> Failure {
    match error {
        ureq::Error::Timeout(_) => Failure::Timeout,
        other => Failure::Transport(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::io::test_scripts::serve;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn get_returns_the_status_and_body_and_sends_the_headers() {
        let (address, seen) = serve(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nContent-Type: application/json\r\n\r\n{\"ok\":true}".to_string(),
        ]);
        let url = format!("{address}/usage");
        let response = get(
            &url,
            &[("Authorization", "Bearer not-a-real-token"), ("anthropic-beta", "x")],
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!((response.status, response.body.as_str()), (200, "{\"ok\":true}"));
        // The header names are lower case, and `header` finds one without regard to case.
        assert!(
            response
                .headers
                .iter()
                .any(|(name, value)| name == "content-type" && value == "application/json")
        );
        assert_eq!(response.header("Content-Type"), Some("application/json"));
        assert_eq!(response.header("Retry-After"), None);
        let request = seen.lock().unwrap()[0].to_ascii_lowercase();
        assert!(request.starts_with("get /usage http/1.1"), "{request}");
        assert!(request.contains("authorization: bearer not-a-real-token"), "{request}");
        assert!(request.contains("anthropic-beta: x"), "{request}");
    }

    #[test]
    fn an_error_status_is_a_response_not_a_failure() {
        let (address, _seen) = serve(vec![
            "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 4\r\nRetry-After: 30\r\n\r\nslow".to_string(),
        ]);
        let url = format!("{address}/usage");
        let response = get(&url, &[], Duration::from_secs(5)).unwrap();
        assert_eq!((response.status, response.body.as_str()), (429, "slow"));
        assert_eq!(response.header("retry-after"), Some("30"));
    }

    #[test]
    fn nothing_listening_and_a_silent_server_are_failures() {
        // A port that was just closed refuses the connection.
        let closed = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            format!("http://{}/", listener.local_addr().unwrap())
        };
        assert!(matches!(
            get(&closed, &[], Duration::from_secs(5)),
            Err(Failure::Transport(_))
        ));
        // A server that accepts and never answers hits the time limit.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let silent = format!("http://{}/", listener.local_addr().unwrap());
        let (release, released) = std::sync::mpsc::channel::<()>();
        let hold = thread::spawn(move || {
            let _held = listener.accept();
            // Hold the connection, silent, until the request has timed out (a fixed sleep would be waited for by `join`).
            let _ = released.recv();
        });
        assert_eq!(get(&silent, &[], Duration::from_millis(300)), Err(Failure::Timeout));
        let _ = release.send(());
        let _ = hold.join();
    }

    fn interrupted() -> ureq::Error {
        ureq::Error::Io(std::io::Error::from(std::io::ErrorKind::Interrupted))
    }

    fn ok_response() -> Response {
        Response {
            status: 200,
            headers: vec![],
            body: "{}".to_string(),
        }
    }

    #[test]
    fn an_interrupted_request_is_sent_again_with_the_time_that_is_left() {
        // Passing example: the first attempt is interrupted (the way a child that ends makes a waiting read fail with EINTR), the second gets the answer, and the second is given
        // no more time than what was left.
        let timeout = Duration::from_secs(5);
        let mut given = Vec::new();
        let result = retry_interrupted(timeout, |remaining| {
            given.push(remaining);
            if given.len() == 1 {
                Err(interrupted())
            } else {
                Ok(ok_response())
            }
        });
        assert_eq!(result, Ok(ok_response()));
        assert_eq!(given.len(), 2);
        assert!(given[0] <= timeout && given[1] <= given[0], "{given:?}");
        // The same holds however many times it is interrupted, while time is left.
        let mut count = 0;
        let result = retry_interrupted(timeout, |_| {
            count += 1;
            if count < 20 {
                Err(interrupted())
            } else {
                Ok(ok_response())
            }
        });
        assert_eq!((result, count), (Ok(ok_response()), 20));
    }

    #[test]
    fn an_interrupted_request_with_no_time_left_is_a_timeout() {
        // Failing examples: a request that is interrupted until the time is gone ends as `Timeout` (and is not sent again after that), and so does a time of zero, without any attempt.
        let started = Instant::now();
        let mut attempts = 0;
        let result = retry_interrupted(Duration::from_millis(100), |_| {
            attempts += 1;
            std::thread::sleep(Duration::from_millis(30));
            Err(interrupted())
        });
        assert_eq!(result, Err(Failure::Timeout));
        assert!((1..=4).contains(&attempts), "{attempts}");
        assert!(started.elapsed() < crate::test_support::EVENT_LIMIT);
        let mut attempts = 0;
        let result = retry_interrupted(Duration::ZERO, |_| {
            attempts += 1;
            Ok(ok_response())
        });
        assert_eq!((result, attempts), (Err(Failure::Timeout), 0));
    }

    #[test]
    fn only_an_interrupted_call_is_sent_again() {
        // Failing examples: another I/O error, and a timeout of the library, come back after one attempt.
        let mut attempts = 0;
        let result = retry_interrupted(Duration::from_secs(5), |_| {
            attempts += 1;
            Err(ureq::Error::Io(std::io::Error::from(
                std::io::ErrorKind::ConnectionReset,
            )))
        });
        assert!(matches!(result, Err(Failure::Transport(_))));
        assert_eq!(attempts, 1);
        let mut attempts = 0;
        let result = retry_interrupted(Duration::from_secs(5), |_| {
            attempts += 1;
            Err(ureq::Error::Timeout(ureq::Timeout::Global))
        });
        assert_eq!((result, attempts), (Err(Failure::Timeout), 1));
    }

    #[test]
    fn an_https_request_starts_a_tls_handshake_and_its_failure_is_a_transport_failure() {
        // The peer is on this machine and answers in plaintext, so the handshake fails. The connection has to be accepted for this to mean anything: ureq asks for the
        // crypto provider only once TCP is up, and panics here when there is none.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("https://{}/", listener.local_addr().unwrap());
        let peer = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut first = [0u8; 1];
            stream.read_exact(&mut first).unwrap();
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
            first[0]
        });
        let result = get(&url, &[], Duration::from_secs(5));
        assert!(matches!(result, Err(Failure::Transport(_))), "{result:?}");
        // 0x16 opens a TLS handshake record: what arrived was not a plaintext request.
        assert_eq!(peer.join().unwrap(), 0x16);
    }
}
