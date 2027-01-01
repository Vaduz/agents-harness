//! The flags and values of one verb of `harness tasks`, and the readings of the ones several verbs share.

use super::{Common, Extra};
use crate::msg;
use crate::tasks::core::forms::{one_line, parse_issue};

pub(super) fn unknown(arg: &str, verb: &str) -> String {
    msg!(
        "tasks.unknown_arg",
        "知らない引数: {arg}（使えるフラグは harness tasks {verb} --help）",
        arg = arg,
        verb = verb
    )
}

fn need_value(flag: &str) -> String {
    msg!("tasks.need_value", "{flag} には値が要る", flag = flag)
}

/// The flags and values of one verb, read in the order written: `flags` take no value, `valued` take one; what is neither is a positional.
pub(super) struct Parsed {
    flags: Vec<String>,
    valued: Vec<(String, String)>,
    pub(super) positional: Vec<String>,
}

pub(super) fn parse(args: &[String], verb: &str, flags: &[&str], valued: &[&str]) -> Result<Parsed, String> {
    let mut out = Parsed {
        flags: Vec::new(),
        valued: Vec::new(),
        positional: Vec::new(),
    };
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        if flags.contains(&arg) {
            out.flags.push(arg.to_string());
        } else if valued.contains(&arg) {
            let value = args.get(index + 1).ok_or_else(|| need_value(arg))?;
            out.valued.push((arg.to_string(), value.clone()));
            index += 1;
        } else if arg.starts_with("--") {
            return Err(unknown(arg, verb));
        } else {
            out.positional.push(arg.to_string());
        }
        index += 1;
    }
    Ok(out)
}

impl Parsed {
    pub(super) fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|flag| flag == name)
    }

    pub(super) fn value(&self, name: &str) -> Option<&str> {
        self.valued
            .iter()
            .rev()
            .find(|(flag, _)| flag == name)
            .map(|(_, value)| value.as_str())
    }

    pub(super) fn issue(&self, verb: &str, required: bool) -> Result<Option<String>, String> {
        match self.positional.as_slice() {
            [] if required => Err(msg!(
                "tasks.no_issue",
                "Issue（番号か短い名前）を書く: harness tasks {verb} <Issue>",
                verb = verb
            )),
            [] => Ok(None),
            [one] => parse_issue(one).map(Some),
            [_, extra, ..] => Err(unknown(extra, verb)),
        }
    }

    pub(super) fn common(&self) -> Result<Common, String> {
        let record_only = match self.value("--record-only") {
            Some(id) if crate::message::core::ids::is_message_id(id) || crate::tasks::core::cloud::is_mark(id) => {
                Some(id.to_string())
            }
            Some(id) => {
                return Err(msg!(
                    "tasks.record_only_form",
                    "--record-only の値（{id}）がメッセージの id の形でない",
                    id = id
                ));
            }
            None => None,
        };
        let extra = match (self.value("--body-file"), self.flag("--stdin")) {
            (Some(_), true) => {
                return Err(msg!(
                    "tasks.both_bodies",
                    "--body-file と --stdin は、どちらか 1 つだけ書く"
                ));
            }
            (Some(path), false) => Extra::File(path.to_string()),
            (None, true) => Extra::Stdin,
            (None, false) => Extra::None,
        };
        Ok(Common {
            extra,
            check: self.flag("--check"),
            record_only,
        })
    }

    /// The value of `--head`: hex of 12 digits or more (the length a report records), in lower case.
    pub(super) fn head(&self) -> Result<Option<String>, String> {
        self.value("--head")
            .map(|text| {
                let head = text.to_ascii_lowercase();
                if head.len() >= 12 && head.chars().all(|ch| ch.is_ascii_hexdigit()) {
                    Ok(head)
                } else {
                    Err(msg!(
                        "tasks.head_form",
                        "--head の値（{head}）が commit の形でない（12 桁以上の 16 進数）",
                        head = text
                    ))
                }
            })
            .transpose()
    }

    pub(super) fn line(&self, flag: &str) -> Result<Option<String>, String> {
        self.value(flag).map(|text| one_line(flag, text)).transpose()
    }
}
