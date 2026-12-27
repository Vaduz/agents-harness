//! The pure part of the two Stop hooks: their arguments, and the text the Claude hook hands to Claude when it wakes it
//! (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける).
//!
//! The hooks take optional arguments, `limit=<seconds>`, `step=<milliseconds>` and `retry=<seconds>,<seconds>…` (the delays after failed turns), as `hook guard` takes `agent=codex`: a decision table shortens
//! them, and the wiring does not use them.

use std::time::Duration;

use super::notify::notice_line;
use super::schema::Message;
use super::tune::RETRY_DELAYS;
use crate::msg;

/// The limit and the step of one run of a hook, and the delays after failed turns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookArgs {
    pub limit: Duration,
    pub step: Duration,
    pub retry: Vec<Duration>,
}

/// Reads the arguments of a hook, with the defaults for what is not given. The reason if an argument is not one of the three forms. A hook that cannot read its arguments prints the reason and ends with 0: the
/// exit code 2 of `message-wait` wakes Claude, and a mistake in the wiring must not do that at every turn.
pub fn parse_hook_args(args: &[String], limit: Duration, step: Duration) -> Result<HookArgs, String> {
    let mut out = HookArgs {
        limit,
        step,
        retry: RETRY_DELAYS.to_vec(),
    };
    for arg in args {
        if let Some(seconds) = arg.strip_prefix("limit=") {
            out.limit = seconds.parse::<u64>().map(Duration::from_secs).map_err(|_| {
                msg!(
                    "message.hook_arg_limit",
                    "limit=<秒> の値が整数でない（{arg}）",
                    arg = arg
                )
            })?;
        } else if let Some(millis) = arg.strip_prefix("step=") {
            out.step = millis
                .parse::<u64>()
                .ok()
                .filter(|millis| *millis >= 1)
                .map(Duration::from_millis)
                .ok_or_else(|| {
                    msg!(
                        "message.hook_arg_step",
                        "step=<ミリ秒> の値が 1 以上の整数でない（{arg}）",
                        arg = arg
                    )
                })?;
        } else if let Some(list) = arg.strip_prefix("retry=") {
            out.retry = list
                .split(',')
                .map(|seconds| seconds.parse::<u64>().map(Duration::from_secs))
                .collect::<Result<_, _>>()
                .map_err(|_| {
                    msg!(
                        "message.hook_arg_retry",
                        "retry=<秒>,<秒>… の値が整数の並びでない（{arg}）",
                        arg = arg
                    )
                })?;
        } else {
            return Err(msg!(
                "message.hook_arg_unknown",
                "知らない引数: {arg}（hook message-wait と message-stop が取るのは limit=<秒>・step=<ミリ秒>・retry=<秒>,<秒>…）",
                arg = arg
            ));
        }
    }
    Ok(out)
}

/// The text a woken Claude receives: one notice line for each message, oldest first. The lines are the ones the pane gets, made from the id and the sender only.
pub fn wake_text(messages: &[Message]) -> String {
    messages
        .iter()
        .map(|message| notice_line(&message.id, &message.from))
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::State;
    use crate::message::core::tune::{RETRY_DELAYS, WAIT_LIMIT};

    const LIMIT: Duration = Duration::from_secs(100);
    const STEP: Duration = Duration::from_secs(2);

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_string()).collect()
    }

    fn message(id: &str, from: &str) -> Message {
        Message {
            id: id.to_string(),
            from: from.to_string(),
            to: "claude-a".into(),
            body: "本文".into(),
            sent_at: "t".into(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        }
    }

    #[test]
    fn the_arguments_override_the_defaults_and_anything_else_is_refused() {
        // Passing: none (the defaults), either, both. Failing: a value that is not a number, a zero step, an argument of another form.
        assert_eq!(
            parse_hook_args(&[], LIMIT, STEP),
            Ok(HookArgs {
                limit: LIMIT,
                step: STEP,
                retry: RETRY_DELAYS.to_vec()
            })
        );
        assert_eq!(
            parse_hook_args(&args(&["limit=5"]), LIMIT, STEP),
            Ok(HookArgs {
                limit: Duration::from_secs(5),
                step: STEP,
                retry: RETRY_DELAYS.to_vec()
            })
        );
        assert_eq!(
            parse_hook_args(&args(&["step=200", "limit=0", "retry=0,2"]), LIMIT, STEP),
            Ok(HookArgs {
                limit: Duration::ZERO,
                step: Duration::from_millis(200),
                retry: vec![Duration::ZERO, Duration::from_secs(2)]
            })
        );
        for bad in [
            "limit=x",
            "limit=",
            "step=0",
            "step=-1",
            "retry=",
            "retry=1,x",
            "agent=codex",
            "5",
        ] {
            assert!(parse_hook_args(&args(&[bad]), LIMIT, STEP).is_err(), "{bad}");
        }
    }

    /// The `timeout` of the hook `message-wait` under `event` in a Claude settings file, in seconds, when it runs with `asyncRewake`: None when the event has no such hook, or the hook has no `timeout` (the host
    /// then cuts it at 600 seconds).
    fn wait_timeout(settings: &str, event: &str) -> Option<u64> {
        let settings: serde_json::Value = serde_json::from_str(settings).expect("the settings are JSON");
        let hooks = settings.pointer(&format!("/hooks/{event}/0/hooks"))?.as_array()?;
        let wait = hooks.iter().find(|hook| {
            hook["asyncRewake"] == true
                && hook["command"]
                    .as_str()
                    .is_some_and(|c| c.ends_with("hook message-wait"))
        })?;
        wait.get("timeout")?.as_u64()
    }

    #[test]
    fn the_wait_hook_is_wired_for_both_ends_of_a_turn_with_a_timeout_longer_than_its_own_limit() {
        // Failing: no `timeout` (the host cuts the hook at 600 seconds, which ended it long before the 8-hour limit), 600 itself, the limit itself (the host would cut the hook as it makes its last look), no
        // `asyncRewake` (the exit code would wake nobody), and wiring for one end of a turn only (a turn that ends with an API error runs `StopFailure` and not `Stop`).
        // Passing: the package's wiring and this repository's own wiring.
        let outlasts = |settings: &str| {
            ["Stop", "StopFailure"]
                .iter()
                .all(|event| wait_timeout(settings, event).is_some_and(|secs| secs > WAIT_LIMIT.as_secs()))
        };
        let group = |rest: &str| {
            format!(
                r#"[{{"hooks": [{{"command": "x hook session-stop", "timeout": 200}},
                {{"command": "x hook message-wait"{rest}}}]}}]"#
            )
        };
        let long = format!(r#", "asyncRewake": true, "timeout": {}"#, WAIT_LIMIT.as_secs() + 1);
        let both = |stop: &str, failure: &str| {
            format!(
                r#"{{"hooks": {{"Stop": {}, "StopFailure": {}}}}}"#,
                group(stop),
                group(failure)
            )
        };
        assert!(outlasts(&both(&long, &long)));
        for bad in [
            r#", "asyncRewake": true"#.to_string(),
            r#", "asyncRewake": true, "timeout": 600"#.to_string(),
            format!(r#", "asyncRewake": true, "timeout": {}"#, WAIT_LIMIT.as_secs()),
            format!(r#", "timeout": {}"#, WAIT_LIMIT.as_secs() + 1),
        ] {
            assert!(!outlasts(&both(&bad, &long)), "{bad}");
            assert!(!outlasts(&both(&long, &bad)), "{bad}");
        }
        assert!(!outlasts(&format!(r#"{{"hooks": {{"Stop": {}}}}}"#, group(&long))));
        assert!(!outlasts(&format!(
            r#"{{"hooks": {{"StopFailure": {}}}}}"#,
            group(&long)
        )));
        let package = include_str!("../../../../../src/agents_harness/wiring/claude-settings.json");
        let own = include_str!("../../../../../.claude/settings.json");
        assert!(outlasts(package));
        assert!(outlasts(own));
    }

    #[test]
    fn the_wake_text_has_one_notice_line_for_each_message_and_nothing_of_the_body() {
        let text = wake_text(&[
            message("m-1-12345678", "codex-019a"),
            message("m-2-12345678", "harness"),
        ]);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains("m-1-12345678") && lines[0].contains("codex-019a"),
            "{text}"
        );
        assert!(
            lines[1].contains("m-2-12345678") && lines[1].contains("harness"),
            "{text}"
        );
        assert!(!text.contains("本文"));
        assert_eq!(wake_text(&[]), "");
    }
}
