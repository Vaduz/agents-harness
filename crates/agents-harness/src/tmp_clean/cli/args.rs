//! Reading the arguments of `harness tmp-clean`: `[--worker <number>] [--check]`.

use crate::msg;

/// What the arguments ask for.
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Help,
    Clean { worker: Option<u32>, check: bool },
}

/// Reads the arguments. The Err is the exit code, after the sentence is printed.
pub fn read_request(args: &[String]) -> Result<Request, i32> {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Ok(Request::Help);
    }
    if let Some(code) = crate::args::refuse_unknown_flag("tmp-clean", args) {
        return Err(code);
    }
    let usage = || {
        eprintln!(
            "{}",
            msg!(
                "tmp_clean.usage",
                "使い方: tmp-clean [--worker <番号>] [--check]（--help で説明）"
            )
        );
        2
    };
    let (mut worker, mut check) = (None, false);
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--check" => check = true,
            "--worker" if worker.is_none() => match rest.next().and_then(|value| value.parse::<u32>().ok()) {
                Some(number) if number > 0 => worker = Some(number),
                _ => return Err(usage()),
            },
            _ => return Err(usage()),
        }
    }
    Ok(Request::Clean { worker, check })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn the_worker_and_the_check_are_read_and_a_form_that_does_not_fit_is_refused() {
        // Passing: no argument, either flag, both in either order, and help. Failing: no number, a number that is not one, zero, the flag twice, a positional argument.
        let clean = |worker, check| Ok(Request::Clean { worker, check });
        assert_eq!(read_request(&words("")), clean(None, false));
        assert_eq!(read_request(&words("--check")), clean(None, true));
        assert_eq!(read_request(&words("--worker 2")), clean(Some(2), false));
        assert_eq!(read_request(&words("--check --worker 3")), clean(Some(3), true));
        assert_eq!(read_request(&words("--worker 3 --check")), clean(Some(3), true));
        assert_eq!(read_request(&words("--help")), Ok(Request::Help));
        for bad in ["--worker", "--worker x", "--worker 0", "--worker 2 --worker 3", "2"] {
            assert_eq!(read_request(&words(bad)), Err(2), "{bad}");
        }
    }
}
