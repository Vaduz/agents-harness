//! The arguments of `harness cloud-check`. No disk.

use crate::msg;

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Ask {
        issue: String,
        also: Vec<String>,
    },
    Session {
        given: Option<String>,
        forget: bool,
    },
    Wait {
        issue: String,
        minutes: u64,
    },
    Run {
        pr: u64,
        commit: String,
        nonce: String,
        steps: Vec<String>,
    },
}

/// The minutes `wait` looks for a result unless told otherwise: a new container takes about 2 minutes, the checks of this repository about 7.
const WAIT_MINUTES: u64 = 45;

fn unknown(arg: &str) -> String {
    msg!(
        "cli.unknown_flag",
        "知らない引数: {arg}（使い方は harness {name} --help）",
        arg = arg,
        name = "cloud-check"
    )
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn issue_of(word: &str) -> Option<String> {
    let issue = word.strip_prefix('#').unwrap_or(word);
    (!issue.is_empty() && !issue.starts_with('-')).then(|| issue.to_string())
}

/// Each flag that takes a value with its value, in the order written, and the other words.
type Split = (Vec<(String, String)>, Vec<String>);

fn split(rest: &[String], valued: &[&str], flags: &[&str]) -> Result<Split, String> {
    let mut values = Vec::new();
    let mut words = Vec::new();
    let mut args = rest.iter();
    while let Some(arg) = args.next() {
        if valued.contains(&arg.as_str()) {
            let value = args.next().ok_or_else(|| unknown(arg))?;
            values.push((arg.clone(), value.clone()));
        } else if flags.contains(&arg.as_str()) || !arg.starts_with('-') {
            words.push(arg.clone());
        } else {
            return Err(unknown(arg));
        }
    }
    Ok((values, words))
}

fn all(values: &[(String, String)], flag: &str) -> Vec<String> {
    values
        .iter()
        .filter(|(name, _)| name == flag)
        .map(|(_, value)| value.clone())
        .collect()
}

fn one(values: &[(String, String)], flag: &str) -> Result<String, String> {
    all(values, flag).pop().ok_or_else(|| {
        msg!(
            "cloud_check.flag_needed",
            "{flag} <値> を書く（使い方は harness cloud-check --help）",
            flag = flag
        )
    })
}

fn one_issue(words: &[String]) -> Result<String, String> {
    match words {
        [word] => issue_of(word).ok_or_else(|| unknown(word)),
        [] => Err(msg!("cloud_check.no_issue", "Issue の番号を 1 つ書く")),
        [_, extra, ..] => Err(unknown(extra)),
    }
}

pub fn read_request(args: &[String]) -> Result<Request, String> {
    crate::args::nothing_after_help("cloud-check", args)?;
    let Some(verb) = args.first().map(String::as_str) else {
        return Err(msg!(
            "cloud_check.no_verb",
            "動詞を書く（request・session・wait・run）。使い方は harness cloud-check --help"
        ));
    };
    if verb == "help" || crate::args::wants_help(args) || args.get(1).is_some_and(|arg| arg == "-h" || arg == "--help")
    {
        return Ok(Request::Help);
    }
    let rest = &args[1..];
    match verb {
        "request" => {
            let (values, words) = split(rest, &["--also"], &[])?;
            Ok(Request::Ask {
                issue: one_issue(&words)?,
                also: all(&values, "--also"),
            })
        }
        "session" => {
            let (_, mut words) = split(rest, &[], &["--forget"])?;
            let forget = words.iter().any(|word| word == "--forget");
            words.retain(|word| word != "--forget");
            if words.len() > 1 || (forget && !words.is_empty()) {
                return Err(unknown(&words[words.len() - 1]));
            }
            Ok(Request::Session {
                given: words.pop(),
                forget,
            })
        }
        "wait" => {
            let (values, words) = split(rest, &["--timeout"], &[])?;
            let minutes = match all(&values, "--timeout").pop() {
                Some(text) => text.parse().map_err(|_| unknown(&text))?,
                None => WAIT_MINUTES,
            };
            Ok(Request::Wait {
                issue: one_issue(&words)?,
                minutes,
            })
        }
        "run" => {
            let (values, words) = split(rest, &["--pr", "--commit", "--nonce", "--step"], &[])?;
            if let Some(word) = words.first() {
                return Err(unknown(word));
            }
            let pr = one(&values, "--pr")?;
            let commit = one(&values, "--commit")?;
            let nonce = one(&values, "--nonce")?;
            let steps = all(&values, "--step");
            if !is_hex(&commit, 40) || !is_hex(&nonce, 16) || steps.is_empty() {
                return Err(msg!(
                    "cloud_check.run_form",
                    "--commit は 40 桁、--nonce は 16 桁の 16 進、--step は 1 つ以上を書く"
                ));
            }
            Ok(Request::Run {
                pr: pr.parse().map_err(|_| unknown(&pr))?,
                commit,
                nonce,
                steps,
            })
        }
        other => Err(unknown(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn the_verbs_are_read() {
        assert_eq!(
            read_request(&strings(&[
                "request",
                &format!("{}7", '#'),
                "--also",
                "make x",
                "--also",
                "false"
            ])),
            Ok(Request::Ask {
                issue: "7".to_string(),
                also: strings(&["make x", "false"]),
            })
        );
        assert_eq!(
            read_request(&strings(&["wait", "7"])),
            Ok(Request::Wait {
                issue: "7".to_string(),
                minutes: WAIT_MINUTES,
            })
        );
        assert_eq!(
            read_request(&strings(&["session", "--forget"])),
            Ok(Request::Session {
                given: None,
                forget: true,
            })
        );
        assert_eq!(read_request(&strings(&["wait", "--help"])), Ok(Request::Help));
    }

    #[test]
    fn a_wrong_form_is_refused() {
        // Failing examples: no verb, an unknown one, no Issue, two Issues, a flag with no value, a short commit, no step.
        let commit = "a".repeat(40);
        let nonce = "b".repeat(16);
        for args in [
            vec![],
            strings(&["merge", "7"]),
            strings(&["request"]),
            strings(&["wait", "7", "8"]),
            strings(&["request", "7", "--also"]),
            strings(&["session", "a", "b"]),
            strings(&["run", "--pr", "1", "--commit", "abc", "--nonce", &nonce, "--step", "x"]),
            strings(&["run", "--pr", "1", "--commit", &commit, "--nonce", &nonce]),
        ] {
            assert!(read_request(&args).is_err(), "{args:?}");
        }
        // Passing example: the run line that `request` prints.
        assert!(
            read_request(&strings(&[
                "run", "--pr", "1", "--commit", &commit, "--nonce", &nonce, "--step", "x"
            ]))
            .is_ok()
        );
    }
}
