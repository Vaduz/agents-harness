//! The command-line arguments of `harness watch`. The meaning and the default of every flag is decided here.
//!
//! What a section of the panel does is **not** a flag. Those are switches in the settings (`[watch]`), because they describe the machine rather than
//! this run of the watcher. The flags that exist are the ones that change what a run does; a flag with no effect is not added,
//! because a flag that is listed in `--help` and then quietly ignored is worse than a
//! flag that is not there.

use super::tree::TreeFlags;
use crate::msg;
use crate::watch::core::quota::schedule::parse_schedule_times;

/// How often the screen is redrawn and the local state is polled, in seconds, when `--sample` is not given.
const DEFAULT_SAMPLE_SECONDS: u64 = 1;

/// How often the panel is printed off a terminal, in seconds, when `--panel` is not given. 0 prints none.
const DEFAULT_PANEL_SECONDS: u64 = 600;

/// The arguments of one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Print one panel and end, without watching. Sends nothing, updates nothing, and merges nothing.
    pub once: bool,
    /// Print the panel as JSON (needs `--once`).
    pub json: bool,
    /// How often the screen is redrawn and the local state is polled (seconds).
    pub sample_seconds: u64,
    /// How often the panel is printed when stdout is not a terminal (seconds, 0 for never). On a terminal the screen is redrawn every sample.
    pub panel_seconds: u64,
    /// Rows of the event pane (0 hides it); None fits it to the height of the terminal.
    pub log_lines: Option<usize>,
    /// `--quota-session`: open a closed five-hour window of both CLIs, for this run. It counts only where `[watch]` writes no `quota_session*` key (the settings decide
    /// what this machine does, and a flag must not quietly overrule them).
    pub quota_session: bool,
    /// `--quota-session-at HH:MM,HH:MM`: open the window only at these times (checked here). Naming times is asking for the session, so this needs no `--quota-session`.
    pub quota_session_at: Vec<String>,
    /// Rows of each access pane (0 hides them); None fits them to the height of the terminal.
    pub access_lines: Option<usize>,
    /// The flags the clone group reads: `--interval`, `--dry-run`, `--no-restart`, `--verbose`, `--start`, `--build`.
    pub tree: TreeFlags,
}

/// Reads the arguments after `watch`. Err is the message to print (and the exit code is 2).
///
/// The stages, in order: [`default_options`] → [`read_flag`] for each flag (which hands the value of a flag to its own `read_*` function) →
/// [`check_json`] → [`check_quota_times`] → [`check_build`]. The order of the checks decides which message a person sees first when two things are wrong.
pub fn parse(args: &[String]) -> Result<Options, String> {
    let mut options = default_options();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        read_flag(&mut options, arg, &mut rest)?;
    }
    check_json(&options)?;
    check_quota_times(args, &options)?;
    check_build(&options)?;
    Ok(options)
}

/// The options of a run that is given no flag.
fn default_options() -> Options {
    Options {
        once: false,
        json: false,
        sample_seconds: DEFAULT_SAMPLE_SECONDS,
        panel_seconds: DEFAULT_PANEL_SECONDS,
        log_lines: None,
        quota_session: false,
        quota_session_at: Vec::new(),
        access_lines: None,
        tree: TreeFlags::default(),
    }
}

/// Reads one argument into `options`, and takes the next argument from `rest` when the flag wants a value that was not written with `=`.
fn read_flag<'a>(options: &mut Options, arg: &str, rest: &mut impl Iterator<Item = &'a String>) -> Result<(), String> {
    let (name, inline) = match arg.split_once('=') {
        Some((name, value)) if name.starts_with("--") => (name, Some(value.to_string())),
        _ => (arg, None),
    };
    match name {
        "--once" if inline.is_none() => options.once = true,
        "--json" if inline.is_none() => options.json = true,
        "--quota-session" if inline.is_none() => options.quota_session = true,
        "--dry-run" if inline.is_none() => options.tree.dry_run = true,
        "--no-restart" if inline.is_none() => options.tree.restart = false,
        "--verbose" if inline.is_none() => options.tree.verbose = true,
        "--quota-session-at" => read_quota_session_at(options, inline.or_else(|| rest.next().cloned())),
        "--sample" => read_sample(options, inline.or_else(|| rest.next().cloned()))?,
        "--panel" => read_panel(options, inline.or_else(|| rest.next().cloned()))?,
        "--log" => read_log(options, inline.or_else(|| rest.next().cloned()))?,
        "--access" => read_access(options, inline.or_else(|| rest.next().cloned()))?,
        "--interval" => read_interval(options, inline.or_else(|| rest.next().cloned()))?,
        "--start" => read_start(options, inline.or_else(|| rest.next().cloned()))?,
        "--build" => read_build(options, inline.or_else(|| rest.next().cloned()))?,
        _ => {
            return Err(msg!(
                "watch.args.unknown",
                "知らない引数: {arg}（使えるフラグは harness watch --help）",
                arg = arg
            ));
        }
    }
    Ok(())
}

/// Reads a whole number from the text of a flag's value. None when the value is missing or is not a number of the type.
fn parse_number<T: std::str::FromStr>(value: Option<&str>) -> Option<T> {
    value.and_then(|text| text.parse::<T>().ok())
}

/// Reads the name of an npm script from the value of `--start` or `--build`. Err is the value as written (empty when there was none),
/// for the message. A name that starts with `--` is the next flag, not a name.
fn script_name(value: Option<String>) -> Result<String, String> {
    match value {
        Some(script) if !script.is_empty() && !script.starts_with("--") => Ok(script),
        other => Err(other.unwrap_or_default()),
    }
}

/// `--quota-session-at`: adds the times. May be repeated and comma-separated: a person writes it both ways. The times are checked later, by [`check_quota_times`].
fn read_quota_session_at(options: &mut Options, value: Option<String>) {
    options.quota_session_at.extend(
        value
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|time| !time.is_empty())
            .map(str::to_string),
    );
}

/// `--sample`: seconds, 1 or more.
fn read_sample(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.sample_seconds = parse_number::<u64>(value.as_deref())
        .filter(|seconds| *seconds >= 1)
        .ok_or_else(|| {
            msg!(
                "watch.args.bad_sample",
                "--sample には 1 以上の整数（秒）を渡す: {value}",
                value = value.unwrap_or_default()
            )
        })?;
    Ok(())
}

/// `--panel`: seconds, 0 or more (0 prints no panel).
fn read_panel(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.panel_seconds = parse_number::<u64>(value.as_deref()).ok_or_else(|| {
        msg!(
            "watch.args.bad_panel",
            "--panel には 0 以上の整数（秒。0 で panel を出さない）を渡す: {value}",
            value = value.unwrap_or_default()
        )
    })?;
    Ok(())
}

/// `--log`: rows of the event pane, 0 or more (0 hides it).
fn read_log(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.log_lines = Some(parse_number::<usize>(value.as_deref()).ok_or_else(|| {
        msg!(
            "watch.args.bad_log",
            "--log には 0 以上の整数（イベントログの行数。0 で隠す）を渡す: {value}",
            value = value.unwrap_or_default()
        )
    })?);
    Ok(())
}

/// `--access`: rows of each access pane, 0 or more (0 hides them).
fn read_access(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.access_lines = Some(parse_number::<usize>(value.as_deref()).ok_or_else(|| {
        msg!(
            "watch.args.bad_access",
            "--access には 0 以上の整数（各 access の pane の行数。0 で隠す）を渡す: {value}",
            value = value.unwrap_or_default()
        )
    })?);
    Ok(())
}

/// `--interval`: seconds between the checks of git, 1 or more.
fn read_interval(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.tree.interval_seconds = parse_number::<u64>(value.as_deref())
        .filter(|seconds| *seconds >= 1)
        .ok_or_else(|| {
            msg!(
                "watch.args.bad_interval",
                "--interval には 1 以上の整数（git を確認する間隔の秒）を渡す: {value}",
                value = value.unwrap_or_default()
            )
        })?;
    Ok(())
}

/// `--start`: the name of an npm script to keep running. May be repeated.
fn read_start(options: &mut Options, value: Option<String>) -> Result<(), String> {
    let script = script_name(value).map_err(|value| {
        msg!(
            "watch.args.bad_start",
            "--start には npm script の名前を渡す: {value}",
            value = value
        )
    })?;
    options.tree.start.push(script);
    Ok(())
}

/// `--build`: the name of the npm script that builds before the servers of `--start` start.
fn read_build(options: &mut Options, value: Option<String>) -> Result<(), String> {
    options.tree.build = Some(script_name(value).map_err(|value| {
        msg!(
            "watch.args.bad_build",
            "--build には npm script の名前を渡す: {value}",
            value = value
        )
    })?);
    Ok(())
}

/// `--json` prints one panel, so it needs `--once`.
fn check_json(options: &Options) -> Result<(), String> {
    if options.json && !options.once {
        return Err(msg!(
            "watch.args.json_needs_once",
            "--json は --once と一緒に渡す（見張りながら JSON は出さない）"
        ));
    }
    Ok(())
}

/// Checked here, so a mistyped time stops the run now and not at nine o'clock. A flag that was given with nothing in it is refused too.
fn check_quota_times(args: &[String], options: &Options) -> Result<(), String> {
    if args
        .iter()
        .any(|arg| arg == "--quota-session-at" || arg.starts_with("--quota-session-at="))
    {
        parse_schedule_times(&options.quota_session_at, "--quota-session-at")?;
    }
    Ok(())
}

/// `--build` belongs to the servers named by `--start` and to no others: a config file's own entries carry their own `build`, and a flag quietly building for them would change
/// what the file says without the file changing.
fn check_build(options: &Options) -> Result<(), String> {
    if options.tree.build.is_some() && options.tree.start.is_empty() {
        return Err(msg!(
            "watch.args.build_needs_start",
            "--build は --start で名指した npm script のサーバに掛かる。--start が無い"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(args: &[&str]) -> Result<Options, String> {
        parse(&args.iter().map(std::string::ToString::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn the_flags_that_exist_are_read() {
        let defaults = crate::test_support::options();
        assert_eq!(parse_all(&[]).unwrap(), defaults);
        assert_eq!(
            parse_all(&["--once", "--json"]).unwrap(),
            Options {
                once: true,
                json: true,
                ..defaults.clone()
            }
        );
        assert_eq!(parse_all(&["--panel", "0"]).unwrap().panel_seconds, 0);
        assert_eq!(parse_all(&["--panel=30", "--log", "5"]).unwrap().panel_seconds, 30);
        assert_eq!(parse_all(&["--log=0"]).unwrap().log_lines, Some(0));
        assert_eq!(parse_all(&["--log", "12"]).unwrap().log_lines, Some(12));
        assert_eq!(parse_all(&["--sample", "5"]).unwrap().sample_seconds, 5);
        assert_eq!(parse_all(&["--sample=7", "--once"]).unwrap().sample_seconds, 7);
    }

    #[test]
    fn the_quota_session_flags_are_read_and_the_times_checked() {
        assert!(parse_all(&["--quota-session"]).unwrap().quota_session);
        // The times may be comma-separated, repeated, and written with `=`.
        let options = parse_all(&["--quota-session-at", "09:00,14:00", "--quota-session-at=06:00"]).unwrap();
        assert_eq!(options.quota_session_at, ["09:00", "14:00", "06:00"]);
        assert!(!options.quota_session, "naming times is the asking by itself");
        // Failing examples: a time that is not HH:MM, a repeated time, a flag with nothing in it, and a missing value.
        for args in [
            &["--quota-session-at", "9:00"][..],
            &["--quota-session-at", "09:00,09:00"],
            &["--quota-session-at", ""],
            &["--quota-session-at"],
            &["--quota-session=1"],
        ] {
            let error = parse_all(args).unwrap_err();
            assert!(!error.is_empty(), "{args:?}");
        }
        assert!(
            parse_all(&["--quota-session-at", "noon"])
                .unwrap_err()
                .starts_with("--quota-session-at:")
        );
    }

    #[test]
    fn the_tree_flags_are_read() {
        assert_eq!(parse_all(&["--access", "12"]).unwrap().access_lines, Some(12));
        assert_eq!(parse_all(&["--access=0"]).unwrap().access_lines, Some(0));
        let tree = parse_all(&[
            "--interval=30",
            "--dry-run",
            "--no-restart",
            "--verbose",
            "--start",
            "dev",
            "--start=docs",
            "--build",
            "build",
        ])
        .unwrap()
        .tree;
        assert_eq!(
            tree,
            TreeFlags {
                dry_run: true,
                restart: false,
                verbose: true,
                interval_seconds: 30,
                start: vec!["dev".to_string(), "docs".to_string()],
                build: Some("build".to_string()),
            }
        );
        // Failing examples are in the table below; the defaults are as listed.
        let none = parse_all(&[]).unwrap().tree;
        assert_eq!(
            (none.interval_seconds, none.restart, none.dry_run, none.verbose),
            (60, true, false, false)
        );
    }

    #[test]
    fn what_cannot_be_read_is_refused_not_ignored() {
        // Failing examples: an unknown flag, a bad value, a missing value, and `--json` alone.
        for args in [
            &["--bogus"][..],
            &["--interval", "0"],
            &["--interval", "often"],
            &["--interval"],
            &["--dry-run=yes"],
            &["--no-restart=1"],
            &["--start"],
            &["--start", "--once"],
            &["--build", "build"],
            &["--start", "dev", "--build"],
            &["--access", "-1"],
            &["--access"],
            &["positional"],
            &["--sample", "0"],
            &["--sample", "-1"],
            &["--sample", "fast"],
            &["--sample"],
            &["--once=1"],
            &["--json"],
            &["--panel", "-1"],
            &["--panel", "soon"],
            &["--panel"],
            &["--log", "-3"],
            &["--log", "many"],
            &["--log"],
        ] {
            assert!(parse_all(args).is_err(), "{args:?}");
        }
    }

    #[test]
    fn parse_number_reads_only_a_number_of_the_type() {
        assert_eq!(parse_number::<u64>(Some("5")), Some(5));
        assert_eq!(parse_number::<usize>(Some("0")), Some(0));
        // Failing examples: no value, a negative number for an unsigned type, text, and an empty value.
        assert_eq!(parse_number::<u64>(None), None);
        assert_eq!(parse_number::<u64>(Some("-1")), None);
        assert_eq!(parse_number::<u64>(Some("fast")), None);
        assert_eq!(parse_number::<usize>(Some("")), None);
    }

    #[test]
    fn script_name_refuses_what_is_not_a_name() {
        assert_eq!(script_name(Some("dev".to_string())), Ok("dev".to_string()));
        // Failing examples: no value, an empty value, and the next flag. The Err is the value as written.
        assert_eq!(script_name(None), Err(String::new()));
        assert_eq!(script_name(Some(String::new())), Err(String::new()));
        assert_eq!(script_name(Some("--once".to_string())), Err("--once".to_string()));
    }

    #[test]
    fn the_checks_after_the_flags_are_read_stand_alone() {
        let defaults = default_options();
        assert!(check_json(&defaults).is_ok());
        assert!(
            check_json(&Options {
                json: true,
                once: true,
                ..defaults.clone()
            })
            .is_ok()
        );
        assert!(
            check_json(&Options {
                json: true,
                ..defaults.clone()
            })
            .is_err()
        );
        let mut with_build = defaults.clone();
        with_build.tree.build = Some("build".to_string());
        assert!(check_build(&defaults).is_ok());
        assert!(check_build(&with_build).is_err());
        with_build.tree.start.push("dev".to_string());
        assert!(check_build(&with_build).is_ok());
        // The times are checked only when the flag was written, even with nothing in it.
        let given = vec!["--quota-session-at".to_string()];
        assert!(check_quota_times(&given, &defaults).is_err());
        assert!(check_quota_times(&[], &defaults).is_ok());
    }
}
