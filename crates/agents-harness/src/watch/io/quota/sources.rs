//! **Where the quota figures come from**: the credentials on disk, the usage endpoint, and one round trip through the Codex app server.
//!
//! This holds the fetching only. How long a figure stays fresh, how long to back off, and what to say when it fails stay with `cards`. Failures come back **as a shape**,
//! and turning one into a sentence is the caller's job.
//!
//! **No function here prints, returns, or logs the token** other than handing it to the request that needs it: a failure names the source and no more.

use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::process::background::interactive;
use crate::process::{self};
use crate::watch::core::quota::credentials::{CredentialSource, Picked, credential_sources, pick_claude_credentials};
use crate::watch::core::quota::protocol::{
    CodexStep, claude_rate_limits_of, codex_initialize_line, codex_rate_limits_step, parse_json_line,
};
use crate::watch::core::quota::value::retry_after_ms;
use crate::watch::io::http;

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const FETCH_TIMEOUT: Duration = Duration::from_secs(5);
const APP_SERVER_TIMEOUT: Duration = Duration::from_secs(10);
/// On macOS the CLI keeps its credentials in the login keychain rather than in a file. The service name is the one the CLI itself uses.
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";
const KEYCHAIN_TIMEOUT_SECONDS: u64 = 5;

/// The OAuth token and the plan name. With nothing readable, `NotFound` says where it looked.
pub fn read_claude_credentials() -> Picked {
    let claude_home = crate::host_homes::from_env().claude;
    pick_claude_credentials(&credential_sources(cfg!(target_os = "macos")), |source| {
        read_source(claude_home.as_deref(), source)
    })
}

/// The actual reads. Which of them to try, in which order, is decided in `core`. **Looking only at the file is wrong on macOS**: since the CLI moved to the keychain
/// there is no credentials file in the home directory there, and the whole quota section would disappear.
fn read_source(claude_home: Option<&Path>, source: CredentialSource) -> Option<String> {
    match source {
        CredentialSource::File => std::fs::read_to_string(claude_home?.join(".credentials.json")).ok(),
        // Only stdout is taken. Neither `security`'s stderr nor an error is passed on: this path holds the credentials themselves, so a failure names the source and no more.
        CredentialSource::Keychain => {
            let done = process::timed::run(
                Path::new("security"),
                &["find-generic-password", "-s", KEYCHAIN_SERVICE, "-w"],
                Path::new("/"),
                KEYCHAIN_TIMEOUT_SECONDS,
            )
            .ok()?;
            done.success().then_some(done.stdout)
        }
    }
}

/// What the usage endpoint said. A 429 is **the endpoint's own rate limit, not an exhausted quota**, so it is kept apart from other HTTP errors: the caller decides how
/// long not to ask again.
#[derive(Debug, PartialEq)]
pub enum ClaudeUsage {
    Ok(Map<String, Value>),
    RateLimited {
        retry_after_ms: i64,
    },
    HttpError(u16),
    /// The message is the library's (it never contains a header) or ours.
    Failed(String),
}

/// What a response means. Separate from the request so a table can check it without a network.
fn classify_usage(response: &http::Response, now_ms: i64, fallback_backoff_ms: i64) -> ClaudeUsage {
    if response.status == 429 {
        return ClaudeUsage::RateLimited {
            retry_after_ms: retry_after_ms(response.header("retry-after"), now_ms, fallback_backoff_ms),
        };
    }
    if !(200..300).contains(&response.status) {
        return ClaudeUsage::HttpError(response.status);
    }
    match serde_json::from_str::<Value>(&response.body) {
        Ok(body) => ClaudeUsage::Ok(claude_rate_limits_of(&body)),
        Err(_) => ClaudeUsage::Failed("invalid JSON".to_string()),
    }
}

/// Asks the usage endpoint once. `fallback_backoff_ms` is how long to wait when `Retry-After` could not be read.
pub fn fetch_claude_usage(token: &str, now_ms: i64, fallback_backoff_ms: i64, user_agent: &str) -> ClaudeUsage {
    let authorization = format!("Bearer {token}");
    let headers = [
        ("Authorization", authorization.as_str()),
        ("anthropic-beta", "oauth-2025-04-20"),
        ("user-agent", user_agent),
    ];
    match http::get(USAGE_URL, &headers, FETCH_TIMEOUT) {
        Ok(response) => classify_usage(&response, now_ms, fallback_backoff_ms),
        Err(http::Failure::Timeout) => ClaudeUsage::Failed("timed out".to_string()),
        Err(http::Failure::Transport(message)) => ClaudeUsage::Failed(message),
    }
}

/// What the Codex app server said.
#[derive(Debug, PartialEq)]
pub enum CodexRateLimits {
    Ok(Map<String, Value>),
    NoRateLimits,
    TimedOut,
    /// The server ended before it answered.
    Ended,
    CannotStart(String),
}

/// One round trip through `codex app-server` for the quota (the CLI holds its own credentials, so nothing here reads them). **It always ends**: the time limit stops
/// it. This is not a supported interface, so a failure comes back as a reason.
pub fn read_codex_rate_limits(client_name: &str) -> CodexRateLimits {
    read_app_server(Path::new("codex"), client_name)
}

/// `read_codex_rate_limits` with the program given, so a table can play the app server with a script.
fn read_app_server(program: &Path, client_name: &str) -> CodexRateLimits {
    let mut command = Command::new(program);
    command.arg("app-server");
    let mut server = match interactive(&mut command) {
        Ok(server) => server,
        Err(error) => return CodexRateLimits::CannotStart(error.to_string()),
    };
    let deadline = Instant::now() + APP_SERVER_TIMEOUT;
    let result = (|| {
        if server.send_line(&codex_initialize_line(client_name)).is_err() {
            return CodexRateLimits::Ended;
        }
        loop {
            let now = Instant::now();
            if now >= deadline {
                return CodexRateLimits::TimedOut;
            }
            // `recv_line` gives None for a timeout and for a closed stdout alike: only the full wait is a timeout.
            let Some(line) = server.recv_line(deadline - now) else {
                return if Instant::now() >= deadline {
                    CodexRateLimits::TimedOut
                } else {
                    CodexRateLimits::Ended
                };
            };
            let Some(step) = parse_json_line(&line).and_then(|message| codex_rate_limits_step(&message)) else {
                continue;
            };
            match step {
                CodexStep::Send(lines) => {
                    for line in lines {
                        if server.send_line(&line).is_err() {
                            return CodexRateLimits::Ended;
                        }
                    }
                }
                CodexStep::Done(rate_limits) => return CodexRateLimits::Ok(rate_limits),
                CodexStep::NoRateLimits => return CodexRateLimits::NoRateLimits,
            }
        }
    })();
    server.finish(Duration::from_secs(1));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: u16, headers: &[(&str, &str)], body: &str) -> http::Response {
        http::Response {
            status,
            headers: headers
                .iter()
                .map(|(name, value)| (name.to_string(), value.to_string()))
                .collect(),
            body: body.to_string(),
        }
    }

    #[test]
    fn the_credentials_file_is_read_in_the_claude_home_that_is_given() {
        let scratch = crate::tempdir::TempDir::new("quota-credentials-").unwrap();
        let replaced = scratch.path.join("replaced");
        let default = scratch.path.join(".claude");
        std::fs::create_dir_all(&replaced).unwrap();
        std::fs::create_dir_all(&default).unwrap();
        std::fs::write(replaced.join(".credentials.json"), "replaced").unwrap();
        std::fs::write(default.join(".credentials.json"), "default").unwrap();
        // Passing example: the home that is given is the one read. Failing example (before the one rule): a replaced home was not read, `$HOME/.claude` was. With no home there is nothing to read.
        let file = |home: Option<&Path>| read_source(home, CredentialSource::File);
        assert_eq!(file(Some(&replaced)).as_deref(), Some("replaced"));
        assert_eq!(file(Some(&default)).as_deref(), Some("default"));
        assert_eq!(file(None), None);
    }

    #[test]
    fn a_usage_response_is_read_in_its_four_shapes() {
        let fallback = 600_000;
        // Passing examples: the limits nested under rate_limits, and at the top level.
        for body in [
            r#"{"rate_limits":{"five_hour":{"utilization":1}}}"#,
            r#"{"five_hour":{"utilization":1}}"#,
        ] {
            let ClaudeUsage::Ok(limits) = classify_usage(&response(200, &[], body), 0, fallback) else {
                panic!("{body}");
            };
            assert!(limits.contains_key("five_hour"), "{body}");
        }
        // A 429 is the endpoint's own limit: with Retry-After in seconds, as an HTTP date, and without it.
        let now = crate::iso::parse("2026-10-21T07:00:00Z").unwrap();
        for (headers, want) in [
            (vec![("retry-after", "45")], 45_000),
            (vec![("retry-after", "Wed, 21 Oct 2026 07:28:00 GMT")], 28 * 60_000),
            (vec![], fallback),
            (vec![("retry-after", "soon")], fallback),
        ] {
            assert_eq!(
                classify_usage(&response(429, &headers, "slow"), now, fallback),
                ClaudeUsage::RateLimited { retry_after_ms: want },
                "{headers:?}"
            );
        }
        // Failing examples: other HTTP errors (including 3xx, which are not followed), and a 200 that is not JSON.
        for status in [301, 401, 403, 500, 503] {
            assert_eq!(
                classify_usage(&response(status, &[], ""), 0, fallback),
                ClaudeUsage::HttpError(status)
            );
        }
        assert!(matches!(
            classify_usage(&response(200, &[], "<html>"), 0, fallback),
            ClaudeUsage::Failed(_)
        ));
    }

    #[cfg(unix)]
    mod codex {
        use super::*;

        /// Plays the app server with `script` (a fake `codex` that takes `app-server` as its argument and ignores it).
        fn play(name: &str, script: &str) -> CodexRateLimits {
            let dir = std::env::temp_dir().join(format!("harness-fake-codex-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let program = dir.join("codex");
            // Written by the shared helper, which waits out "Text file busy": another test's thread may have forked while this file was open for writing.
            crate::process::test_exec::write_exec(&program, &format!("#!/bin/sh\n{script}\n"));
            let result = read_app_server(&program, "probe");
            let _ = std::fs::remove_dir_all(&dir);
            result
        }

        #[test]
        fn the_conversation_with_a_fake_app_server_gives_the_limits() {
            // Reads the initialize line, answers it, reads `initialized` and the request, and answers with the limits. A diagnostic line that is not JSON comes first.
            let script = r#"
echo "starting up"
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{"rateLimits":{"planType":"plus","primary":{"usedPercent":3,"windowDurationMins":300,"resetsAt":1790000000}}}}'
"#;
            let result = play("ok", script);
            let CodexRateLimits::Ok(limits) = result else {
                panic!("{result:?}");
            };
            assert_eq!(limits["planType"], "plus");
        }

        #[test]
        fn an_answer_without_limits_an_early_end_and_a_missing_program_are_told_apart() {
            let no_limits = r#"
read line
echo '{"id":1,"result":{}}'
read line
read line
echo '{"id":2,"result":{}}'
"#;
            assert_eq!(play("none", no_limits), CodexRateLimits::NoRateLimits);
            // A server that exits at once has ended, which is not a timeout (and does not wait ten seconds).
            let started = Instant::now();
            assert_eq!(play("ended", "exit 0"), CodexRateLimits::Ended);
            assert!(started.elapsed() < APP_SERVER_TIMEOUT);
            assert!(matches!(
                read_app_server(Path::new("/nonexistent/codex"), "probe"),
                CodexRateLimits::CannotStart(_)
            ));
        }
    }
}
