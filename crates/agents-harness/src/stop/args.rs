//! The arguments of `harness stop`.

use crate::msg;

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Request {
    Help,
    Run {
        check: bool,
        force: bool,
        socket: Vec<String>,
    },
}

/// Reads the arguments. Err is the line to print (the exit code is 2).
pub(super) fn read_request(args: &[String]) -> Result<Request, String> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Request::Help);
    }
    let (mut check, mut force) = (false, false);
    let mut socket: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--check" => check = true,
            "--force" => force = true,
            flag @ ("-L" | "-S") if args.get(index + 1).is_some() => {
                socket.extend([flag.to_string(), args[index + 1].clone()]);
                index += 1;
            }
            other => {
                return Err(msg!(
                    "stop.unknown_arg",
                    "stop にこの引数は無い: {arg}（使い方は harness stop --help）",
                    arg = other
                ));
            }
        }
        index += 1;
    }
    Ok(Request::Run { check, force, socket })
}
