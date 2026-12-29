//! Reading the arguments of `harness config`. Pure. An error is the line to print, and the exit code is 2.

use crate::msg;

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    /// `harness config [--check]`: ask about the keys one by one.
    Ask {
        check: bool,
    },
    /// `harness config get <section>.<key>`.
    Get {
        spec: String,
    },
    /// `harness config set <section>.<key> <value> [--check]`.
    Set {
        spec: String,
        text: String,
        check: bool,
    },
}

fn unknown(arg: &str) -> String {
    msg!(
        "configure.unknown_arg",
        "知らない引数: {arg}（使い方は harness config --help）",
        arg = arg
    )
}

fn missing(what: &str) -> String {
    msg!(
        "configure.missing_arg",
        "{what} が要る（使い方は harness config --help）",
        what = what
    )
}

/// How the usage lines and the errors write the key to give.
fn key_placeholder() -> String {
    msg!("configure.key_placeholder", "<節>.<キー>")
}

/// How they write the value to give.
fn value_placeholder() -> String {
    msg!("configure.value_placeholder", "<値>")
}

/// The arguments of `get`: the key.
fn read_get(args: &[String]) -> Result<Request, String> {
    let mut spec = None;
    for arg in args {
        if arg.starts_with('-') {
            return Err(unknown(arg));
        }
        if spec.is_some() {
            return Err(unknown(arg));
        }
        spec = Some(arg.clone());
    }
    Ok(Request::Get {
        spec: spec.ok_or_else(|| missing(&key_placeholder()))?,
    })
}

/// The arguments of `set`: the key, the value, and `--check`. The value is the argument after the key whatever it starts with (a command
/// line such as `--model sonnet` is a value), so a flag is read only before the key or after the value.
fn read_set(args: &[String]) -> Result<Request, String> {
    let (mut spec, mut text, mut check) = (None, None, false);
    for arg in args {
        if arg == "--check" {
            check = true;
        } else if spec.is_none() {
            if arg.starts_with('-') {
                return Err(unknown(arg));
            }
            spec = Some(arg.clone());
        } else if text.is_none() {
            text = Some(arg.clone());
        } else {
            return Err(unknown(arg));
        }
    }
    Ok(Request::Set {
        spec: spec.ok_or_else(|| missing(&key_placeholder()))?,
        text: text.ok_or_else(|| missing(&value_placeholder()))?,
        check,
    })
}

/// Reads the arguments after `harness config`.
pub fn read_request(args: &[String]) -> Result<Request, String> {
    match args.first().map(String::as_str) {
        None => Ok(Request::Ask { check: false }),
        Some("-h" | "--help") => Ok(Request::Help),
        Some("get") => read_get(&args[1..]),
        Some("set") => read_set(&args[1..]),
        Some("--check") if args.len() == 1 => Ok(Request::Ask { check: true }),
        Some(other) => Err(unknown(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(args: &[&str]) -> Result<Request, String> {
        read_request(&args.iter().map(ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn the_forms_are_read() {
        assert_eq!(read(&[]), Ok(Request::Ask { check: false }));
        assert_eq!(read(&["--check"]), Ok(Request::Ask { check: true }));
        assert_eq!(read(&["--help"]), Ok(Request::Help));
        assert_eq!(
            read(&["get", "launch.max_workers"]),
            Ok(Request::Get {
                spec: "launch.max_workers".to_string()
            })
        );
        assert_eq!(
            read(&["set", "launch.max_workers", "6", "--check"]),
            Ok(Request::Set {
                spec: "launch.max_workers".to_string(),
                text: "6".to_string(),
                check: true
            })
        );
        assert_eq!(
            read(&["set", "--check", "launch.max_workers", "6"]),
            read(&["set", "launch.max_workers", "6", "--check"])
        );
    }

    #[test]
    fn a_value_may_start_with_a_dash_and_an_unknown_flag_is_refused() {
        assert_eq!(
            read(&["set", "launch.worker_flags", "--model sonnet"]),
            Ok(Request::Set {
                spec: "launch.worker_flags".to_string(),
                text: "--model sonnet".to_string(),
                check: false
            })
        );
        assert_eq!(
            read(&["set", "launch.max_workers", "-1"]),
            Ok(Request::Set {
                spec: "launch.max_workers".to_string(),
                text: "-1".to_string(),
                check: false
            })
        );
        for bad in [
            &["--bogus-flag"][..],
            &["get", "launch.max_workers", "--bogus-flag"],
            &["get", "--bogus-flag"],
            &["set", "--bogus-flag", "x"],
            &["set", "launch.max_workers", "6", "7"],
            &["frobnicate"],
            &["--check", "get"],
        ] {
            assert!(read(bad).unwrap_err().contains("知らない引数"), "{bad:?}");
        }
    }

    #[test]
    fn a_missing_key_or_value_is_named() {
        assert!(read(&["get"]).unwrap_err().contains("<節>.<キー>"));
        assert!(read(&["set"]).unwrap_err().contains("<節>.<キー>"));
        assert!(read(&["set", "launch.max_workers"]).unwrap_err().contains("<値>"));
    }
}
