//! Reading the arguments of `harness restart` (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す): the mode, `--check`, the pane pointed at by
//! `--pane` or `--worker`, and `--role`, and the sentence to stop with when the form is wrong.

use crate::msg;

use super::either;
use super::role::{ROLES, TARGET_ROLE};

/// The one-line usage shown on a malformed invocation.
fn usage() -> String {
    msg!(
        "restart.usage",
        "使い方: restart --resume か restart --new（どちらか 1 つ。--check は予定の表示だけ）か、restart --status（このペインが harness restart で再起動されたかを表示する）。Organizer は --pane <ペイン id> か --worker <番号> で Worker のペインを再起動し、Issue を閉じた後は --worker <番号> --closed を使う。手動で起動したペイン（AGENT_ROLE が無い）は --role <organizer|worker> で役割を指定する。フラグが誤っているペインは、--resume か --new に --from-config を付ける。詳しくは --help"
    )
}

/// How the target pane is pointed at: `--pane <pane id>` or `--worker <number>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Pointer {
    Pane(String),
    Worker(u32),
}

/// The `(flag, value)` pairs of the flags `take_values` removed, in the order given.
type FlagValues = Vec<(String, String)>;

/// Removes every `<flag> <value>` of the flags in `names`. Returns (remaining arguments, (flag, value) in the order given).
/// The error is the sentence for a flag that has no value (it is the last argument, or the next one starts with `--`).
fn take_values(argv: &[String], names: &[&str]) -> Result<(Vec<String>, FlagValues), String> {
    let mut rest = Vec::new();
    let mut found = Vec::new();
    let mut index = 0;
    while index < argv.len() {
        let arg = &argv[index];
        index += 1;
        if !names.contains(&arg.as_str()) {
            rest.push(arg.clone());
            continue;
        }
        if index >= argv.len() || argv[index].starts_with("--") {
            return Err(msg!("restart.no_value", "{arg} に値が無い", arg = arg));
        }
        found.push((arg.clone(), argv[index].clone()));
        index += 1;
    }
    Ok((rest, found))
}

/// Removes `--pane <id>` and `--worker <number>`. Returns (remaining arguments, how pointed at). The error is the malformed-form sentence.
fn split_target(argv: &[String]) -> Result<(Vec<String>, Option<Pointer>), String> {
    let (rest, mut found) = take_values(argv, &["--pane", "--worker"])?;
    if found.len() > 1 {
        return Err(msg!(
            "restart.pane_or_worker",
            "--pane と --worker はどちらか 1 つを指定する"
        ));
    }
    let Some((flag, value)) = found.pop() else {
        return Ok((rest, None));
    };
    if flag == "--worker" {
        // The same number `message send --to worker:<number>` reads: an integer of 1 or more.
        let number = value
            .chars()
            .all(|ch| ch.is_ascii_digit())
            .then(|| value.parse::<u32>().ok().filter(|number| *number >= 1))
            .flatten();
        let Some(number) = number else {
            return Err(msg!(
                "restart.worker_value",
                "--worker の値は clone の番号（数字）にする: {value}",
                value = value
            ));
        };
        return Ok((rest, Some(Pointer::Worker(number))));
    }
    if !value.starts_with('%') {
        return Err(msg!(
            "restart.pane_value",
            "--pane の値はペイン id（%<数字>）にする: {value}",
            value = value
        ));
    }
    Ok((rest, Some(Pointer::Pane(value))))
}

/// Removes `--role <organizer|worker>`. Returns (remaining arguments, the role if given). The error is the malformed-form sentence.
fn split_role(argv: &[String]) -> Result<(Vec<String>, Option<String>), String> {
    let (rest, mut found) = take_values(argv, &["--role"])?;
    if found.len() > 1 {
        return Err(msg!("restart.role_once", "--role は 1 回だけ指定する"));
    }
    let role = found.pop().map(|(_, role)| role);
    if let Some(role) = &role
        && !ROLES.contains(&role.as_str())
    {
        return Err(msg!(
            "restart.role_value",
            "--role の値は {roles} にする: {role}",
            roles = either(ROLES),
            role = role
        ));
    }
    Ok((rest, role))
}

/// The flag that discards the flags of the running agent and builds them from the committed `[launch]`.
const FROM_CONFIG: &str = "--from-config";

/// Removes `--from-config`. Returns (remaining arguments, whether it was given). The error is the malformed-form sentence (it was given more than once).
fn split_from_config(argv: &[String]) -> Result<(Vec<String>, bool), String> {
    let given = argv.iter().filter(|arg| arg.as_str() == FROM_CONFIG).count();
    if given > 1 {
        return Err(msg!("restart.from_config_once", "--from-config は 1 回だけ指定する"));
    }
    let rest = argv.iter().filter(|arg| arg.as_str() != FROM_CONFIG).cloned().collect();
    Ok((rest, given == 1))
}

/// What `harness restart` is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    /// `--resume`: continue the conversation.
    Resume,
    /// `--new`: start a new conversation.
    New,
    /// `--closed`: restarts the same as `--new` or does nothing, by the config.
    Closed,
    /// `--status`: shows whether this pane was restarted.
    Status,
}

impl Mode {
    /// The `mode` written to the record. `--closed` restarts the same as `--new`, so it is written as `new`.
    pub(super) fn record_name(self) -> &'static str {
        match self {
            Mode::Resume => "resume",
            Mode::New | Mode::Closed => "new",
            Mode::Status => "status",
        }
    }
}

/// (the mode, whether --check). None if the form is wrong. `--status` is run alone.
fn parse(argv: &[String]) -> Option<(Mode, bool)> {
    if argv.len() == 1 && argv[0] == "--status" {
        return Some((Mode::Status, false));
    }
    let modes: Vec<Mode> = argv
        .iter()
        .filter_map(|arg| match arg.as_str() {
            "--resume" => Some(Mode::Resume),
            "--new" => Some(Mode::New),
            "--closed" => Some(Mode::Closed),
            _ => None,
        })
        .collect();
    let rest = argv
        .iter()
        .any(|arg| !matches!(arg.as_str(), "--resume" | "--new" | "--closed" | "--check"));
    if modes.len() != 1 || rest {
        return None;
    }
    Some((modes[0], argv.iter().any(|arg| arg == "--check")))
}

/// What the arguments of `harness restart` asked for: the mode, whether `--check`, how the target
/// pane was pointed at, the role given by `--role`, and whether `--from-config` was given.
pub(super) struct Options {
    pub(super) mode: Mode,
    pub(super) checking: bool,
    pub(super) target: Option<Pointer>,
    pub(super) given: Option<String>,
    /// `--from-config`: the flags of the running agent are discarded and built from the committed `[launch]`.
    pub(super) from_config: bool,
}

impl Options {
    /// The `--role` value for restarting the pane that was pointed at. When it was pointed at with `--worker`, the role is fixed to worker.
    pub(super) fn role_given(&self) -> Option<&str> {
        match &self.target {
            Some(Pointer::Worker(_)) => Some(TARGET_ROLE),
            _ => self.given.as_deref(),
        }
    }
}

/// The reason to stop if `--worker` is combined with a `--role` other than worker (`--worker` fixes the role).
fn check_worker_role(target: Option<&Pointer>, given: Option<&str>) -> Result<(), String> {
    if let (Some(Pointer::Worker(_)), Some(given)) = (target, given)
        && given != TARGET_ROLE
    {
        return Err(msg!(
            "restart.worker_with_role",
            "--worker を指定すると役割は {target_role} になるので、--role {given} とは一緒に指定できない",
            target_role = TARGET_ROLE,
            given = given
        ));
    }
    Ok(())
}

/// Reads the arguments into `Options`. The error is the sentence to print to stderr when the form is wrong (the exit code is 2): a malformed
/// `--pane` / `--worker` / `--role`, a form `parse` does not accept (`--status` with a target, `--role` or `--from-config` too), `--from-config`
/// given twice or with `--closed` (which always builds from the settings), `--closed` without a target, or a `--role` other than worker with
/// `--worker` or `--closed` (both are only for a Worker's pane). With `--pane` alone such a role is judged later, since the pane may be this one.
pub(super) fn read_options(args: &[String]) -> Result<Options, String> {
    let with_usage = |problem: String| {
        msg!(
            "restart.with_usage",
            "{problem}。{usage}",
            problem = problem,
            usage = usage()
        )
    };
    let (argv, target) = split_target(args).map_err(with_usage)?;
    let (argv, given) = split_role(&argv).map_err(with_usage)?;
    let (argv, from_config) = split_from_config(&argv).map_err(with_usage)?;
    check_worker_role(target.as_ref(), given.as_deref()).map_err(with_usage)?;
    let Some((mode, checking)) = parse(&argv)
        .filter(|(mode, _)| !((target.is_some() || given.is_some() || from_config) && *mode == Mode::Status))
    else {
        return Err(usage());
    };
    if mode == Mode::Closed && from_config {
        return Err(msg!(
            "restart.closed_from_config",
            "--closed は常に commit した設定の [launch] から起動の引数を作るので、--from-config は指定できない。{usage}",
            usage = usage()
        ));
    }
    if mode == Mode::Closed && target.is_none() {
        return Err(msg!(
            "restart.closed_needs_target",
            "--closed は --worker <番号> か --pane <ペイン id> で Worker のペインを指定する。{usage}",
            usage = usage()
        ));
    }
    if mode == Mode::Closed
        && let Some(given) = given.as_deref().filter(|given| *given != TARGET_ROLE)
    {
        return Err(with_usage(msg!(
            "restart.closed_with_role",
            "--closed は {target_role} のペインを再起動するので、--role {given} とは一緒に指定できない",
            target_role = TARGET_ROLE,
            given = given
        )));
    }
    Ok(Options {
        mode,
        checking,
        target,
        given,
        from_config,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn a_role_other_than_worker_is_a_wrong_form_with_worker_and_closed() {
        // (arguments, read)
        let rows: &[(&[&str], bool)] = &[
            (&["--new", "--worker", "2", "--role", "organizer"], false),
            (&["--resume", "--worker", "2", "--role", "organizer"], false),
            (&["--closed", "--pane", "%3", "--role", "organizer"], false),
            (&["--new", "--worker", "2", "--role", "worker"], true),
            (&["--new", "--worker", "2"], true),
            (&["--closed", "--pane", "%3", "--role", "worker"], true),
            // The pane may be this one, so it is not decided from the arguments.
            (&["--new", "--pane", "%3", "--role", "organizer"], true),
            (&["--new", "--role", "organizer"], true),
        ];
        for (args, read) in rows {
            assert_eq!(read_options(&strings(args)).is_ok(), *read, "{args:?}");
        }
    }

    #[test]
    fn parse_accepts_one_mode_or_status() {
        // (arguments, the form read, or None)
        type Row<'a> = (&'a [&'a str], Option<(Mode, bool)>);
        let rows: &[Row] = &[
            (&["--resume"], Some((Mode::Resume, false))),
            (&["--status"], Some((Mode::Status, false))),
            (&["--status", "--check"], None),
            (&["--new", "--check"], Some((Mode::New, true))),
            (&[], None),
            (&["--check"], None),
            (&["--resume", "--new"], None),
            (&["--resume", "--model", "x"], None),
            // --closed is a third mode alongside --resume and --new, and --check can be added.
            (&["--closed"], Some((Mode::Closed, false))),
            (&["--closed", "--check"], Some((Mode::Closed, true))),
            (&["--closed", "--new"], None),
            (&["--closed", "--resume"], None),
            (&["--closed", "--status"], None),
        ];
        for (argv, want) in rows {
            assert_eq!(parse(&strings(argv)), *want, "{argv:?}");
        }
    }

    #[test]
    fn the_record_writes_closed_as_new() {
        // (mode, the `mode` written to the record)
        let rows = [
            (Mode::Resume, "resume"),
            (Mode::New, "new"),
            (Mode::Closed, "new"),
            (Mode::Status, "status"),
        ];
        for (mode, want) in rows {
            assert_eq!(mode.record_name(), want, "{mode:?}");
        }
    }

    #[test]
    fn take_values_removes_each_flag_with_its_value() {
        let names = ["--pane", "--worker"];
        let (rest, found) =
            take_values(&strings(&["--new", "--pane", "%3", "--check", "--worker", "2"]), &names).unwrap();
        assert_eq!(rest, strings(&["--new", "--check"]));
        assert_eq!(
            found,
            vec![
                ("--pane".to_string(), "%3".to_string()),
                ("--worker".to_string(), "2".to_string())
            ]
        );
        // A flag with no value stops, whether it is last or followed by another flag; the sentence names the flag.
        for argv in [&["--new", "--pane"][..], &["--pane", "--new"]] {
            let problem = take_values(&strings(argv), &names).unwrap_err();
            assert!(problem.contains("--pane"), "{argv:?} {problem}");
        }
    }

    #[test]
    fn target_and_role_options() {
        // Decision table of `split_target()` and `split_role()`.
        let pane = |id: &str| Some(Pointer::Pane(id.to_string()));
        let worker = |number: u32| Some(Pointer::Worker(number));
        assert_eq!(
            split_target(&strings(&["--pane", "%3", "--resume"])),
            Ok((strings(&["--resume"]), pane("%3")))
        );
        assert_eq!(
            split_target(&strings(&["--new", "--worker", "2"])),
            Ok((strings(&["--new"]), worker(2)))
        );
        // `02` is read as the number 2, the way `message send --to worker:02` reads it.
        assert_eq!(
            split_target(&strings(&["--new", "--worker", "02"])),
            Ok((strings(&["--new"]), worker(2)))
        );
        assert_eq!(
            split_target(&strings(&["--closed", "--pane", "%3", "--check"])),
            Ok((strings(&["--closed", "--check"]), pane("%3")))
        );
        assert_eq!(
            split_target(&strings(&["--resume"])),
            Ok((strings(&["--resume"]), None))
        );
        for argv in [
            &["--worker", "x", "--new"][..],
            // Not a clone number: zero, and a number that does not fit.
            &["--worker", "0", "--new"],
            &["--worker", "99999999999", "--new"],
            &["--pane", "3", "--new"],
            &["--pane", "%3", "--worker", "2", "--new"],
            &["--pane"],
        ] {
            assert!(
                split_target(&strings(argv)).is_err(),
                "does not catch the error: {argv:?}"
            );
        }
        assert_eq!(
            split_role(&strings(&["--role", "worker", "--new"])),
            Ok((strings(&["--new"]), Some("worker".to_string())))
        );
        assert_eq!(
            split_role(&strings(&["--resume", "--role", "organizer", "--check"])),
            Ok((strings(&["--resume", "--check"]), Some("organizer".to_string())))
        );
        assert_eq!(split_role(&strings(&["--resume"])), Ok((strings(&["--resume"]), None)));
        for argv in [
            &["--role"][..],
            &["--role", "--new"],
            &["--role", "reviewer"],
            &["--role", "worker", "--role", "worker"],
        ] {
            assert!(
                split_role(&strings(argv)).is_err(),
                "does not catch the error: {argv:?}"
            );
        }
    }

    #[test]
    fn read_options_reads_or_returns_the_sentence_to_stop_with() {
        // (arguments, the (mode, --check, has a target, --role given) read, or None)
        type Row<'a> = (&'a [&'a str], Option<(Mode, bool, bool, Option<&'a str>)>);
        let rows: &[Row] = &[
            (&["--resume"], Some((Mode::Resume, false, false, None))),
            (
                &["--new", "--check", "--role", "worker"],
                Some((Mode::New, true, false, Some("worker"))),
            ),
            (&["--closed", "--worker", "2"], Some((Mode::Closed, false, true, None))),
            (&["--status"], Some((Mode::Status, false, false, None))),
            // --status is run alone: neither a target nor a role is added.
            (&["--status", "--pane", "%3"], None),
            (&["--status", "--role", "worker"], None),
            // --closed without a target, malformed options, and no mode.
            (&["--closed"], None),
            (&["--worker", "x", "--new"], None),
            (&["--role", "other", "--new"], None),
            (&[], None),
        ];
        for (argv, want) in rows {
            let got = read_options(&strings(argv));
            assert_eq!(
                got.as_ref()
                    .ok()
                    .map(|o| (o.mode, o.checking, o.target.is_some(), o.given.as_deref())),
                *want,
                "{argv:?}"
            );
            if want.is_none() {
                assert!(
                    !got.err().unwrap_or_default().is_empty(),
                    "the stop message is empty: {argv:?}"
                );
            }
        }
    }

    #[test]
    fn from_config_goes_with_resume_or_new_only() {
        // (arguments, the (mode, --check, --from-config) read, or None)
        type Row<'a> = (&'a [&'a str], Option<(Mode, bool, bool)>);
        let rows: &[Row] = &[
            // Passing examples: without the flag it is off; with `--resume` or `--new`, on a target or not, with `--check` or not, it is on.
            (&["--resume"], Some((Mode::Resume, false, false))),
            (&["--resume", "--from-config"], Some((Mode::Resume, false, true))),
            (&["--from-config", "--new", "--check"], Some((Mode::New, true, true))),
            (
                &["--worker", "2", "--resume", "--from-config"],
                Some((Mode::Resume, false, true)),
            ),
            (
                &["--role", "organizer", "--resume", "--from-config", "--check"],
                Some((Mode::Resume, true, true)),
            ),
            // Failing examples: `--closed` always builds from the settings, `--status` is run alone, there is no mode, and it is given twice.
            (&["--worker", "2", "--closed", "--from-config"], None),
            (&["--status", "--from-config"], None),
            (&["--from-config"], None),
            (&["--resume", "--from-config", "--from-config"], None),
        ];
        for (argv, want) in rows {
            let got = read_options(&strings(argv));
            assert_eq!(
                got.as_ref().ok().map(|o| (o.mode, o.checking, o.from_config)),
                *want,
                "{argv:?}"
            );
            if want.is_none() {
                assert!(
                    !got.err().unwrap_or_default().is_empty(),
                    "the stop message is empty: {argv:?}"
                );
            }
        }
        // The sentence for `--closed` names both flags, and the one for a second `--from-config` names the flag.
        let closed = read_options(&strings(&["--worker", "2", "--closed", "--from-config"])).err();
        assert!(
            closed.is_some_and(|text| text.contains("--closed") && text.contains("--from-config")),
            "the sentence for --closed does not name the two flags"
        );
        let twice = read_options(&strings(&["--resume", "--from-config", "--from-config"])).err();
        assert!(
            twice.is_some_and(|text| text.contains("--from-config は 1 回だけ指定する")),
            "the sentence for the second occurrence does not name the flag"
        );
    }

    #[test]
    fn role_given_fixes_the_role_only_when_pointed_at_with_worker() {
        let options = |target: Option<Pointer>, given: Option<&str>| Options {
            mode: Mode::New,
            checking: false,
            target,
            given: given.map(str::to_string),
            from_config: false,
        };
        let worker = Some(Pointer::Worker(2));
        let pane = Some(Pointer::Pane("%3".to_string()));
        assert_eq!(options(worker, None).role_given(), Some(TARGET_ROLE));
        assert_eq!(options(pane, Some("organizer")).role_given(), Some("organizer"));
        assert_eq!(options(None, None).role_given(), None);
    }
}
