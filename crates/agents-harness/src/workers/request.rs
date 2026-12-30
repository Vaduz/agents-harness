//! The arguments of `harness workers`: which operation they ask for.

use crate::launch::{CLAUDE, CODEX};
use crate::msg;

use super::{add, open, previous, set};

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Request {
    Help,
    List,
    Add {
        agent: String,
        check: bool,
    },
    Remove {
        number: u32,
        check: bool,
    },
    Set {
        number: u32,
        model: Option<String>,
        effort: Option<String>,
        check: bool,
    },
    Open {
        number: u32,
        agent: String,
        mode: open::Mode,
        check: bool,
    },
}

/// Reads the arguments. Err is the line to print (the exit code is 2).
pub(super) fn read_request(args: &[String]) -> Result<Request, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Request::Help);
    }
    let Some((verb, rest)) = args.split_first() else {
        return Err(msg!(
            "workers.no_verb",
            "list・add・remove・set・open のどれかを指定する（使い方は harness workers --help）"
        ));
    };
    let mut check = false;
    let mut agent = CLAUDE.to_string();
    let mut number: Option<u32> = None;
    let mut model: Option<String> = None;
    let mut effort: Option<String> = None;
    let mut resume = false;
    let mut resume_id: Option<String> = None;
    let mut new = false;
    let mut index = 0;
    while index < rest.len() {
        let arg = rest[index].as_str();
        let value = rest.get(index + 1);
        match (verb.as_str(), arg) {
            (_, "--check") => check = true,
            ("open", "--resume") => {
                resume = true;
                if let Some(id) = value.filter(|next| !next.starts_with("--")) {
                    resume_id = Some(id.clone());
                    index += 1;
                }
            }
            ("open", "--new") => new = true,
            ("add" | "open", "--agent") if value.is_some() => {
                agent = value.cloned().unwrap_or_default();
                index += 1;
            }
            ("set", "--model") if value.is_some() => {
                model = value.cloned();
                index += 1;
            }
            ("set", "--effort") if value.is_some() => {
                effort = value.cloned();
                index += 1;
            }
            ("remove" | "set" | "open", "--worker") if value.is_some() => {
                number = value.and_then(|text| text.parse().ok()).filter(|number| *number >= 1);
                if number.is_none() {
                    return Err(msg!("workers.bad_number", "--worker には 1 以上の番号を指定する"));
                }
                index += 1;
            }
            _ => {
                return Err(msg!(
                    "workers.unknown_arg",
                    "{verb} に指定できない引数か、値の無いフラグ: {arg}（使い方は harness workers --help）",
                    verb = verb,
                    arg = arg
                ));
            }
        }
        index += 1;
    }
    match verb.as_str() {
        "list" if !check => Ok(Request::List),
        "add" if add::AGENTS.contains(&agent.as_str()) => Ok(Request::Add { agent, check }),
        "add" => Err(msg!("workers.bad_agent", "--agent には claude か codex を指定する")),
        "remove" => number
            .map(|number| Request::Remove { number, check })
            .ok_or_else(|| msg!("workers.need_worker", "remove には --worker <番号> を指定する")),
        "open" => open_request(number, agent, (resume, resume_id, new), check),
        "set" => {
            let number =
                number.ok_or_else(|| msg!("workers.need_worker_set", "set には --worker <番号> を指定する"))?;
            set::given_profile(model.as_deref(), effort.as_deref())?;
            Ok(Request::Set {
                number,
                model,
                effort,
                check,
            })
        }
        _ => Err(msg!(
            "workers.unknown_verb",
            "{verb} の指定が正しくない。サブコマンドは list（引数なし）・add・remove・set・open（使い方は harness workers --help）",
            verb = verb
        )),
    }
}

/// The `open` request: one of `--resume` (with its optional id) and `--new` is required, with the number and an agent that can run a Worker.
fn open_request(
    number: Option<u32>,
    agent: String,
    (resume, resume_id, new): (bool, Option<String>, bool),
    check: bool,
) -> Result<Request, String> {
    if resume == new {
        return Err(msg!(
            "workers.open_need_mode",
            "open には --resume（前の会話を続ける）か --new（新しい会話）のどちらか 1 つを指定する"
        ));
    }
    if !add::AGENTS.contains(&agent.as_str()) {
        return Err(msg!("workers.bad_agent", "--agent には claude か codex を指定する"));
    }
    if agent == CODEX && resume {
        return Err(msg!(
            "workers.open_codex_resume",
            "Codex の Worker の会話は open で続けられない（Codex の thread は読まない）。--new で開く"
        ));
    }
    if let Some(id) = &resume_id {
        previous::check_conversation_id(id)?;
    }
    let number = number.ok_or_else(|| msg!("workers.need_worker_open", "open には --worker <番号> を指定する"))?;
    let mode = if new {
        open::Mode::New
    } else {
        open::Mode::Resume(resume_id)
    };
    Ok(Request::Open {
        number,
        agent,
        mode,
        check,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn the_arguments_name_one_operation() {
        let add = |agent: &str, check: bool| Request::Add {
            agent: agent.to_string(),
            check,
        };
        // (arguments, expected request; None means it is refused)
        let rows: &[(&[&str], Option<Request>)] = &[
            (&["list"], Some(Request::List)),
            (&["add"], Some(add("claude", false))),
            (&["add", "--check"], Some(add("claude", true))),
            (&["add", "--agent", "codex"], Some(add("codex", false))),
            (
                &["remove", "--worker", "3"],
                Some(Request::Remove {
                    number: 3,
                    check: false,
                }),
            ),
            (
                &["remove", "--check", "--worker", "3"],
                Some(Request::Remove { number: 3, check: true }),
            ),
            (
                &["set", "--worker", "2", "--model", "haiku", "--effort", "low"],
                Some(Request::Set {
                    number: 2,
                    model: Some("haiku".into()),
                    effort: Some("low".into()),
                    check: false,
                }),
            ),
            (
                &["set", "--check", "--worker", "3"],
                Some(Request::Set {
                    number: 3,
                    model: None,
                    effort: None,
                    check: true,
                }),
            ),
            (
                &["open", "--worker", "4", "--resume"],
                Some(Request::Open {
                    number: 4,
                    agent: "claude".into(),
                    mode: open::Mode::Resume(None),
                    check: false,
                }),
            ),
            (
                &[
                    "open",
                    "--resume",
                    "11111111-1111-4111-8111-111111111111",
                    "--worker",
                    "4",
                    "--check",
                ],
                Some(Request::Open {
                    number: 4,
                    agent: "claude".into(),
                    mode: open::Mode::Resume(Some("11111111-1111-4111-8111-111111111111".into())),
                    check: true,
                }),
            ),
            (
                &["open", "--worker", "3", "--new", "--agent", "codex"],
                Some(Request::Open {
                    number: 3,
                    agent: "codex".into(),
                    mode: open::Mode::New,
                    check: false,
                }),
            ),
            // A bare --resume before another flag does not take the flag as the id.
            (
                &["open", "--resume", "--worker", "2"],
                Some(Request::Open {
                    number: 2,
                    agent: "claude".into(),
                    mode: open::Mode::Resume(None),
                    check: false,
                }),
            ),
            (&["--help"], Some(Request::Help)),
            (&["add", "-h"], Some(Request::Help)),
            // Failing examples.
            (&["open", "--worker", "2"], None),
            (&["open", "--worker", "2", "--resume", "--new"], None),
            (&["open", "--resume"], None),
            (&["open", "--worker", "0", "--new"], None),
            (&["open", "--worker", "2", "--new", "--agent", "gemini"], None),
            (&["add", "--resume"], None),
            (&["set"], None),
            (&["set", "--model", "haiku"], None),
            (&["set", "--worker", "2", "--model"], None),
            (&["set", "--worker", "0"], None),
            (&["add", "--model", "haiku"], None),
            (&["remove", "--worker", "2", "--effort", "low"], None),
            (&[], None),
            (&["scale"], None),
            (&["add", "--agent", "gemini"], None),
            (&["add", "--agent"], None),
            (&["remove"], None),
            (&["remove", "--worker", "0"], None),
            (&["remove", "--worker", "x"], None),
            (&["list", "--check"], None),
            (&["list", "--worker", "2"], None),
            (&["add", "--worker", "2"], None),
        ];
        for (args, want) in rows {
            assert_eq!(read_request(&strings(args)).ok(), *want, "{args:?}");
        }
    }
}
