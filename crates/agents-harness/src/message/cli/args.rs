//! Reading the arguments of `harness message <send|read|list>`. Pure. An error is the line to print, and the exit code is 2.

use crate::message::core::ids::is_message_id;
use crate::msg;

/// Where the body of a message to send comes from.
#[derive(Debug, PartialEq, Eq)]
pub enum BodySource {
    Inline(String),
    File(String),
    Stdin,
}

/// `harness message send`.
#[derive(Debug, PartialEq, Eq)]
pub struct Send {
    pub to: String,
    pub reply_to: Option<String>,
    pub check: bool,
    pub body: BodySource,
}

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Send(Send),
    Read {
        ids: Vec<String>,
        json: bool,
    },
    List {
        pending: bool,
        with: Option<String>,
        json: bool,
    },
}

fn unknown(arg: &str, verb: &str) -> String {
    msg!(
        "message.unknown_arg",
        "知らない引数: {arg}（使えるフラグは harness message {verb} --help）",
        arg = arg,
        verb = verb
    )
}

fn need_value(flag: &str) -> String {
    msg!("message.need_value", "{flag} には値が要る", flag = flag)
}

/// The value after the flag at `index`, taking it from `args`.
fn value_of(args: &[String], index: usize, flag: &str) -> Result<String, String> {
    args.get(index + 1).cloned().ok_or_else(|| need_value(flag))
}

fn read_send(args: &[String]) -> Result<Request, String> {
    let (mut to, mut reply_to, mut check) = (None, None, false);
    let (mut inline, mut file) = (None, None);
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--check" => check = true,
            "--to" | "--reply-to" | "--body" | "--body-file" => {
                let value = value_of(args, index, arg)?;
                index += 1;
                match arg {
                    "--to" => to = Some(value),
                    "--reply-to" => reply_to = Some(value),
                    "--body" => inline = Some(value),
                    _ => file = Some(value),
                }
            }
            other => return Err(unknown(other, "send")),
        }
        index += 1;
    }
    let to = to.ok_or_else(|| msg!("message.no_to", "--to <宛先> を書く"))?;
    if let Some(id) = &reply_to
        && !is_message_id(id)
    {
        return Err(msg!(
            "message.reply_form",
            "--reply-to の値（{id}）がメッセージの id の形でない",
            id = id
        ));
    }
    let body = match (inline, file) {
        (Some(_), Some(_)) => {
            return Err(msg!(
                "message.both_bodies",
                "--body と --body-file は、どちらか 1 つだけ書く"
            ));
        }
        (Some(text), None) => BodySource::Inline(text),
        (None, Some(path)) => BodySource::File(path),
        (None, None) => BodySource::Stdin,
    };
    Ok(Request::Send(Send {
        to,
        reply_to,
        check,
        body,
    }))
}

fn read_read(args: &[String]) -> Result<Request, String> {
    let mut ids = Vec::new();
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other if other.starts_with('-') => return Err(unknown(other, "read")),
            id if is_message_id(id) => ids.push(id.to_string()),
            other => {
                return Err(msg!(
                    "message.id_form",
                    "メッセージの id（{id}）が id の形でない",
                    id = other
                ));
            }
        }
    }
    Ok(Request::Read { ids, json })
}

fn read_list(args: &[String]) -> Result<Request, String> {
    let (mut pending, mut json, mut with) = (false, false, None);
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--pending" => pending = true,
            "--json" => json = true,
            "--with" => {
                with = Some(value_of(args, index, "--with")?);
                index += 1;
            }
            other => return Err(unknown(other, "list")),
        }
        index += 1;
    }
    Ok(Request::List { pending, with, json })
}

/// Whether the arguments ask for the usage: `-h` or `--help` anywhere.
pub fn wants_help(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "-h" || arg == "--help")
}

/// Reads the arguments after `harness message`.
pub fn read_request(args: &[String]) -> Result<Request, String> {
    if wants_help(args) {
        return Ok(Request::Help);
    }
    match args.split_first() {
        Some((verb, rest)) => match verb.as_str() {
            "send" => read_send(rest),
            "read" => read_read(rest),
            "list" => read_list(rest),
            other => Err(msg!(
                "message.unknown_verb",
                "知らない動詞: {verb}（send・read・list のどれか。harness message --help）",
                verb = other
            )),
        },
        None => Err(msg!(
            "message.no_verb",
            "send・read・list のどれかを書く（harness message --help）"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn send(items: &[&str]) -> Result<Request, String> {
        let mut args = vec!["send"];
        args.extend_from_slice(items);
        read_request(&strings(&args))
    }

    #[test]
    fn send_reads_its_flags_and_the_one_source_of_the_body() {
        let id = "m-1-12345678";
        let got = send(&["--to", "organizer", "--reply-to", id, "--check", "--body", "完了"]).unwrap();
        assert_eq!(
            got,
            Request::Send(Send {
                to: "organizer".into(),
                reply_to: Some(id.into()),
                check: true,
                body: BodySource::Inline("完了".into())
            })
        );
        assert_eq!(
            send(&["--to", "x", "--body-file", "/tmp/b"]).unwrap(),
            Request::Send(Send {
                to: "x".into(),
                reply_to: None,
                check: false,
                body: BodySource::File("/tmp/b".into())
            })
        );
        assert!(matches!(
            send(&["--to", "x"]).unwrap(),
            Request::Send(Send {
                body: BodySource::Stdin,
                ..
            })
        ));
        // Failing: no --to, both body flags, a flag with no value, a reply-to that is not an id, an unknown flag.
        for args in [
            vec!["--body", "x"],
            vec!["--to", "x", "--body", "a", "--body-file", "b"],
            vec!["--to"],
            vec!["--to", "x", "--reply-to", "../x"],
            vec!["--to", "x", "--from", "y"],
        ] {
            assert!(send(&args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn read_and_list_read_their_flags_and_stop_at_a_strange_one() {
        let read = |items: &[&str]| {
            let mut args = vec!["read"];
            args.extend_from_slice(items);
            read_request(&strings(&args))
        };
        assert_eq!(
            read(&[]).unwrap(),
            Request::Read {
                ids: vec![],
                json: false
            }
        );
        assert_eq!(
            read(&["m-1-12345678", "--json", "m-2-12345678"]).unwrap(),
            Request::Read {
                ids: vec!["m-1-12345678".into(), "m-2-12345678".into()],
                json: true
            }
        );
        assert!(read(&["../x"]).is_err() && read(&["--all"]).is_err());
        let list = |items: &[&str]| {
            let mut args = vec!["list"];
            args.extend_from_slice(items);
            read_request(&strings(&args))
        };
        assert_eq!(
            list(&["--pending", "--with", "organizer", "--json"]).unwrap(),
            Request::List {
                pending: true,
                with: Some("organizer".into()),
                json: true
            }
        );
        assert!(list(&["--with"]).is_err() && list(&["--bogus"]).is_err());
    }

    #[test]
    fn help_wins_and_a_missing_or_strange_verb_stops() {
        assert_eq!(read_request(&strings(&["send", "-h"])), Ok(Request::Help));
        assert_eq!(read_request(&strings(&["--help"])), Ok(Request::Help));
        assert!(read_request(&[]).is_err());
        assert!(read_request(&strings(&["deliver"])).is_err());
    }
}
