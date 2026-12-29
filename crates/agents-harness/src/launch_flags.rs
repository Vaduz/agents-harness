//! Where the flags of a restart or a launch come from: reuse the argv of the running agent, or build them from the config's `[launch]` of the clone of the side that ran the command,
//! the rule that the config must be the same as HEAD, and the reasons to stop (→ docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).
//! `harness restart`, `harness workers add` / `open` and the dashboard's restart read it. The form of the command line itself is in `launch_line`.
//!
//! When restarting its own pane and with `--resume`, the flags for restarting are reused from the argv of the running claude (`/proc/<pid>/cmdline`).
//! The config's `[launch]` is not read again. If it were read again, an agent could write an arbitrary flag (such as a flag that turns off the permission
//! prompt) into the config of its own clone and restart itself without confirmation. Since restart is allowed by `permissions.allow`, what can be reproduced
//! is limited to the flags the user launched with.
//!
//! When an Organizer restarts another pane with `--new` or `--closed`, the flags are built from `[launch]` without using the argv (the Organizer's
//! decision, 2026-10-05; → docs/decisions/restart.md#organizer-が他のペインを再起動するときは打った側の設定の-launch-からフラグを組む). What is read is the config of the clone of the side that ran the command (the Organizer), a Worker does not write other clones, and the side that ran the command
//! is limited to `AGENT_ROLE=organizer`, so the form above does not apply. A change to `[launch]` takes effect at each restart on task completion.
//! A change to organizer_flags takes effect at the next `harness start`, when launched by hand, and at a restart that builds from `[launch]` (`--from-config`, or an argv with no flag to reuse).
//!
//! With `--from-config` (on `--resume` or `--new`; → docs/decisions/restart.md#restart-はフラグの誤ったペインを設定から組み直せる--from-config) the argv flags are discarded and the flags are built from `[launch]` in the same way, for the pane itself and for a pane an
//! Organizer points at (`Basis::Requested`). A Worker may not use it on its own pane, since the config it would read is its own clone's.
//!
//! When there is not a single flag to reuse (a pane the user launched by hand without using the launcher's line), the flags are likewise built, as by the launcher, from
//! the per-role flags of `[launch]` (for claude, organizer_flags / worker_flags; for codex, codex_organizer_flags / codex_worker_flags), and `${AGENT_REPO_NAME}` is filled,
//! as by the launcher, with the name of the Organizer's clone.
//!
//! When built from `[launch]`, in both cases it is the config of the clone of the side that ran the command, and only when that file is the same as HEAD (when there are no uncommitted
//! changes; `config::committed::config_changed`). If there is a change, it stops with the reason, even with `--check`. This is to stop the form in which an agent writes a flag into the config and restarts immediately; the form that remains
//! (commit the config and then run) leaves the changed flag in the history and passes the Organizer's review.
//!
//! In a Codex pane, the flags are reused from the codex argv, and the role prompt (`-c developer_instructions`), the way of choosing resume, and positional arguments are
//! dropped (`launch_line`).

use std::path::{Path, PathBuf};

use crate::config::committed::config_changed;
use crate::config::load::CONFIG_REL;
use crate::config::{self, defaults};
use crate::launch;
use crate::launch_line::reused_from_argv;
use crate::msg;
use crate::pyshlex;
use crate::role;

/// Builds the flags of that agent and role from the value of the config's `[launch]` (the same expansion as the launcher). Err if the value cannot be split.
fn launch_flag_list(
    values: &[(String, config::value::Value)],
    agent: &str,
    role: &str,
    repo_name: &str,
    repo_root: &Path,
) -> Result<Vec<String>, String> {
    let env = launch::base_env(repo_root, repo_name);
    pyshlex::split_plain(&launch::slot(agent, role).value(values, &env))
}

/// The Organizer's clone, which the launcher puts into `${AGENT_REPO_*}`. For a Worker's clone it is the one `clone_place` decides from the clones next to it (`clone_place`, by `worker_clone::readings`),
/// so a name that ends in a digit (`app1` with its Worker `app12`) is not cut at the wrong place. A clone that does not read as a Worker is its own Organizer's clone.
pub fn organizer_root(role: &str, root: &Path) -> PathBuf {
    if role == role::ORGANIZER {
        return root.to_path_buf();
    }
    let here = crate::clone_place::here_of(root);
    match here.place {
        crate::worker_clone::Place::Worker { .. } => here.organizer_root,
        _ => root.to_path_buf(),
    }
}

/// Where the flags of a restart may come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Basis {
    /// Reuse the flags of the running agent's argv if there are any, and build them from `[launch]` of the config of the clone of the side that ran the command only if there is not a single one
    /// (restarting one's own pane, and `--resume`).
    ArgvFirst,
    /// Never use the argv flags: always build from `[launch]`, and list the argv flags that were discarded in the description of the source
    /// (when an Organizer restarts another pane with `--new` or `--closed`).
    ConfigOnly,
    /// Never use the argv flags, because `--from-config` was given: build from `[launch]` the same way, and word the reasons to stop for the flag
    /// (the argv has flags that are wrong or missing, and the pane is restarted again with the flags of the committed settings).
    Requested,
}

impl Basis {
    /// The reason to stop when the config differs from HEAD (`changed` is what `config_changed` returned). The wording follows who is restarting,
    /// the pane itself or an Organizer restarting another pane.
    fn need_commit_problem(self, key: &str, changed: &str) -> String {
        match self {
            Basis::Requested => msg!(
                "restart.flags_requested_need_commit",
                "--from-config は [launch] の {key} から起動の引数を作るが、{changed}。commit してから実行し直す（書いたばかりのフラグですぐに再起動できないようにするため）",
                key = key,
                changed = changed
            ),
            Basis::ConfigOnly => msg!(
                "restart.flags_other_need_commit",
                "ほかのペインを --new か --closed で再起動するときは [launch] の {key} から起動の引数を作るが、{changed}。commit してから実行し直す",
                key = key,
                changed = changed
            ),
            Basis::ArgvFirst => msg!(
                "restart.flags_need_commit",
                "使い回すフラグが無いので [launch] の {key} から起動の引数を作るが、{changed}。commit してから実行し直す（書いたばかりのフラグですぐに自分を再起動できないようにするため）",
                key = key,
                changed = changed
            ),
        }
    }

    /// Reads `[launch]`. When restarting another pane, as `--closed` does when it reads `[harness]`, an unreadable config and a value of the wrong type are stopped
    /// rather than falling back to the default. Err is the reason to stop.
    fn launch_values(self, key: &str) -> Result<Vec<(String, config::value::Value)>, String> {
        match self {
            Basis::ArgvFirst => Ok(config::section::values("launch", &defaults::defaults("launch"))),
            Basis::ConfigOnly => config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
                msg!(
                    "restart.flags_other_unreadable",
                    "ほかのペインを --new か --closed で再起動するときは [launch] の {key} から起動の引数を作るが、設定を読めない（{why}）",
                    key = key,
                    why = why
                )
            }),
            Basis::Requested => config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
                msg!(
                    "restart.flags_requested_unreadable",
                    "--from-config は [launch] の {key} から起動の引数を作るが、設定を読めない（{why}）",
                    key = key,
                    why = why
                )
            }),
        }
    }

    /// The description of where the flags built from `[launch]` came from. An Organizer restarting another pane says whether the argv flags it did not use differ
    /// from what was built.
    fn built_source(self, reused: &[String], flags: &[String], path: &Path, key: &str) -> String {
        match self {
            Basis::ArgvFirst => msg!(
                "restart.flags_from_config",
                "使い回すフラグが無いので、{path} の [launch] の {key} から作る",
                path = path.display(),
                key = key
            ),
            Basis::ConfigOnly | Basis::Requested if reused.is_empty() || reused == flags => msg!(
                "restart.flags_other_from_config",
                "{path} の [launch] の {key} から作る",
                path = path.display(),
                key = key
            ),
            Basis::ConfigOnly | Basis::Requested => msg!(
                "restart.flags_other_replace",
                "{path} の [launch] の {key} から作る（動いているエージェントの argv のフラグ {dropped} は使わない）",
                path = path.display(),
                key = key,
                dropped = pyshlex::join(reused)
            ),
        }
    }
}

/// What the flags are built for: the agent and its role, the Organizer's clone (`org_root`, which the launcher puts into `${AGENT_REPO_*}`), the clone of the side that ran
/// the command (`root`, whose config `[launch]` is read from), and where the flags may come from.
pub struct Build<'a> {
    pub agent: &'a str,
    pub role: &'a str,
    pub org_root: &'a Path,
    pub root: &'a Path,
    pub basis: Basis,
    /// The number of the Worker the flags are for, when it is known: the profile of `[launch]` for that number is applied to a claude Worker's flags
    /// (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).
    pub worker: Option<u32>,
}

/// The flags for restarting and the description of where they came from.
#[derive(Debug, PartialEq, Eq)]
pub struct FlagSet {
    pub list: Vec<String>,
    pub source: String,
}

/// The flags for restarting. Err is the reason they cannot be built. Where they come from follows `build.basis`.
pub fn flags_for(args: &[String], build: &Build) -> Result<FlagSet, String> {
    let mut set = base_flags_for(args, build)?;
    apply_profile(&mut set, build)?;
    // An Organizer on Fable does not use the advisor, whichever way its flags were obtained, so a `--resume` of an Organizer that was launched before this rule also gets the pair
    // (→ docs/decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない). A Worker, and Codex, are left as they are.
    if launch::advisor_off_applies(build.agent, build.role) {
        let extra = launch::advisor_off_flags(&set.list);
        if !extra.is_empty() {
            set.list.extend(extra);
            set.source = format!(
                "{}{}",
                set.source,
                msg!(
                    "restart.flags_advisor_off",
                    "。モデルが Fable の Organizer なので、advisor ツールを無効にするフラグ --settings を追加する"
                )
            );
        }
    }
    Ok(set)
}

/// Applies the profile of the Worker's number to the flags of a claude Worker (the model and the effort of `[launch]` `worker_odd_*` / `worker_even_*`), whichever way the flags were obtained: a reused argv
/// would otherwise bring the value of the earlier launch back (a `--resume` after the settings changed, and the auto restart of `harness watch`). The profile is read from the committed settings only, as the flags
/// are when they are built from `[launch]`: when the config differs from HEAD the reused argv is left as it is and the source says so (a Worker cannot restart itself with a profile it wrote in its own clone).
/// Nothing happens when no profile is written, so the flags and their source stay as they were.
fn apply_profile(set: &mut FlagSet, build: &Build) -> Result<(), String> {
    let Some(number) = build.worker else {
        return Ok(());
    };
    if build.agent != launch::CLAUDE || build.role == role::ORGANIZER {
        return Ok(());
    }
    // The values are the ones committed in the Organizer's clone at this moment (never the settings that the running process loaded at its start, and never an uncommitted edit): a restart that cannot establish them
    // keeps what it has, and says why. A value that is refused stops a restart that builds from `[launch]` (the flags would be wrong), but not a reuse of the argv: the pane goes on with the flags it has.
    let read = config::committed::launch_values(build.org_root, &defaults::defaults("launch"))
        .and_then(|values| launch::profile::profile_for(&values, number));
    let profile = match read {
        Ok(profile) => profile,
        Err(why) if build.basis == Basis::ArgvFirst => {
            set.source = format!(
                "{}{}",
                set.source,
                msg!(
                    "restart.flags_profile_unreadable",
                    "。Worker {number} のプロファイルは適用しない（{why}）",
                    number = number,
                    why = why
                )
            );
            return Ok(());
        }
        Err(why) => return Err(why),
    };
    if profile.is_empty() {
        return Ok(());
    }
    if build.basis == Basis::ArgvFirst
        && let Some(changed) = config_changed(build.org_root)
    {
        set.source = format!(
            "{}{}",
            set.source,
            msg!(
                "restart.flags_profile_uncommitted",
                "。Worker {number} のプロファイルは適用しない（{changed}）",
                number = number,
                changed = changed
            )
        );
        return Ok(());
    }
    set.list = launch::profile::apply(&set.list, &profile);
    set.source = format!(
        "{}{}",
        set.source,
        msg!(
            "restart.flags_profile",
            "。Worker {number} のプロファイル（{profile}）を適用する",
            number = number,
            profile = profile.describe()
        )
    );
    Ok(())
}

/// The flags before the advisor rule is applied (the body of `flags_for`). The stages run in this order, and the first one that settles the result returns:
/// reuse the argv, stop if the config changed, read `[launch]`, build the flags and say where they came from.
fn base_flags_for(args: &[String], build: &Build) -> Result<FlagSet, String> {
    let reused = reused_from_argv(args, build.agent);
    if build.basis == Basis::ArgvFirst && !reused.is_empty() {
        return Ok(FlagSet {
            list: reused,
            source: msg!("restart.flags_reused", "動いているエージェントの argv から使い回す"),
        });
    }
    let key = launch::slot(build.agent, build.role).key.to_lowercase();
    if let Some(changed) = config_changed(build.root) {
        return Err(build.basis.need_commit_problem(&key, &changed));
    }
    let values = build.basis.launch_values(&key)?;
    let name = build
        .org_root
        .file_name()
        .map_or(String::new(), |name| name.to_string_lossy().to_string());
    let list = launch_flag_list(&values, build.agent, build.role, &name, build.org_root)
        .map_err(|err| unsplittable_problem(&key, &err))?;
    let source = build
        .basis
        .built_source(&reused, &list, &build.root.join(CONFIG_REL), &key);
    Ok(FlagSet { list, source })
}

/// The reason to stop when the value of `[launch]` cannot be split into words (`err` is the reason from the split).
fn unsplittable_problem(key: &str, err: &str) -> String {
    msg!(
        "restart.flags_unsplittable",
        "[launch] の {key} を引数に分割できない（{err}）。引用符の対応を確認する",
        key = key,
        err = err
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch::{CLAUDE, CODEX};
    use crate::launch_line::{codex_reused_flags, launch_line};
    use crate::tempdir::TempDir;
    use crate::test_support::strings;

    #[test]
    fn a_fable_organizer_restarts_without_the_advisor() {
        let pair = strings(&["--settings", launch::ADVISOR_OFF_SETTINGS]);
        let root = Path::new("/nonexistent");
        let flags = |argv: &[&str], agent: &str, role: &str| {
            let build = Build {
                agent,
                role,
                org_root: root,
                root,
                basis: Basis::ArgvFirst,
                worker: None,
            };
            let set = flags_for(&strings(argv), &build)
                .unwrap_or_else(|problem| panic!("{argv:?} {agent} {role}: {problem}"));
            (set.list, set.source)
        };
        // Failing example: an Organizer launched before the rule (the argv has `--model fable` and no pair) gets the pair when it is reused with `--resume`.
        let (got, source) = flags(&["--model", "fable", "--effort", "high"], CLAUDE, "organizer");
        let mut want = strings(&["--model", "fable", "--effort", "high"]);
        want.extend(pair.clone());
        assert!(got == want && source.contains("--settings"), "{got:?} {source}");
        // Passing example: an Organizer that already carries the pair is not given a second one (a `--resume` of a `--resume`).
        let (again, source) = flags(
            &want.iter().map(String::as_str).collect::<Vec<_>>(),
            CLAUDE,
            "organizer",
        );
        assert!(again == want && !source.contains("--settings"), "{again:?} {source}");
        // Passing examples: another model, a Worker on Fable, and Codex are left as they are.
        for (argv, agent, role) in [
            (&["--model", "opus"][..], CLAUDE, "organizer"),
            (&["--model", "fable"][..], CLAUDE, "worker"),
            (&["--model", "fable"][..], CODEX, "organizer"),
        ] {
            let (got, _) = flags(argv, agent, role);
            let reused = if agent == CODEX {
                codex_reused_flags(&strings(argv))
            } else {
                strings(argv)
            };
            assert!(got == reused, "{argv:?} {agent} {role}: {got:?}");
        }
        // The flags that `start` hands to the layout and the flags that restart builds give the same words, so the two launch lines have the same argv.
        let launched = strings(&["--model", "fable", "--remote-control"]);
        let mut text = pyshlex::join(&launched);
        text = format!("{text} {}", pyshlex::join(&launch::advisor_off_flags(&launched)));
        let (restarted, _) = flags(&["--model", "fable", "--remote-control"], CLAUDE, "organizer");
        assert_eq!(pyshlex::split_plain(&text).unwrap(), restarted);
        let line = launch_line(
            "organizer",
            &restarted,
            "s-1",
            ".agents/harness/prompts/organizer.md",
            CLAUDE,
        );
        assert_eq!(
            line,
            format!(
                "AGENT_ROLE=organizer claude --model fable --remote-control --settings '{}' --resume s-1 --append-system-prompt \"$(cat .agents/harness/prompts/organizer.md)\"",
                launch::ADVISOR_OFF_SETTINGS
            )
        );
    }

    #[test]
    fn launch_flags_follow_the_launcher() {
        // Decision table of `launch_flag_list()` and `organizer_root()`.
        let values: Vec<(String, config::value::Value)> = [
            ("ORGANIZER_FLAGS", "--model o --name ${AGENT_REPO_NAME}-organizer"),
            ("WORKER_FLAGS", "--model 'a b' --x"),
            ("CODEX_ORGANIZER_FLAGS", ""),
            ("CODEX_WORKER_FLAGS", "-m gpt"),
        ]
        .iter()
        .map(|(key, value)| (key.to_string(), config::value::Value::str(value)))
        .collect();
        let root = Path::new("/r/proj");
        let rows: &[(&str, &str, &str, &[&str])] = &[
            (
                "claude Organizer",
                CLAUDE,
                "organizer",
                &["--model", "o", "--name", "proj-organizer"],
            ),
            (
                "claude Worker (a space inside quotes is part of 1 value)",
                CLAUDE,
                "worker",
                &["--model", "a b", "--x"],
            ),
            ("a codex Worker uses the codex key", CODEX, "worker", &["-m", "gpt"]),
            ("an empty value means no flags", CODEX, "organizer", &[]),
        ];
        for (label, agent, role, want) in rows {
            assert_eq!(
                launch_flag_list(&values, agent, role, "proj", root).unwrap(),
                strings(want),
                "{label}"
            );
        }
    }

    /// A git that does not read the user's git config.
    fn git(root: &Path, args: &[&str]) {
        let done = std::process::Command::new("git")
            .args(args)
            .current_dir(root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(
            done.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&done.stderr)
        );
    }

    /// A temporary directory with `.config` that is a git clone (removed on drop).
    fn clone_dir(label: &str) -> TempDir {
        let dir = TempDir::new(&format!("restart-flags-{label}-")).unwrap();
        std::fs::create_dir_all(dir.path.join(".config")).unwrap();
        git(&dir.path, &["init", "-q", "."]);
        dir
    }

    /// Git clones named `names` under one new directory, with the settings of the ones that are given them (the directory is removed on drop).
    fn clones_named(label: &str, names: &[(&str, Option<&str>)]) -> TempDir {
        let base = TempDir::new(&format!("restart-flags-{label}-")).unwrap();
        for (name, settings) in names {
            let dir = base.path.join(name);
            std::fs::create_dir_all(dir.join(".config")).unwrap();
            git(&dir, &["init", "-q", "."]);
            if let Some(text) = settings {
                std::fs::write(dir.join(".config/agent-harness.toml"), text).unwrap();
            }
        }
        base
    }

    #[test]
    fn the_organizers_clone_of_a_worker_is_the_one_the_clones_next_to_it_say() {
        type Row<'a> = (&'a str, Vec<(&'a str, Option<&'a str>)>, &'a str, &'a str, &'a str);
        let wide = "[launch]\nmax_workers = 12\n";
        // The clones on the machine, the role, the clone the command is in, and the Organizer's clone the answer names (all under one directory).
        let rows: Vec<Row> = vec![
            // Failing example: the Organizer's clone `app1` (it does not accept 12), so `app12` is its Worker 2 and the Organizer's clone is `app1`, not `app`.
            (
                "an Organizer whose name ends with a digit",
                vec![("app1", None), ("app12", None)],
                "worker",
                "app12",
                "app1",
            ),
            // Passing example: the Organizer's clone `app` accepts 12, and `app1` is not there, so the answer is `app` as before.
            (
                "an Organizer whose name does not end with a digit",
                vec![("app", Some(wide)), ("app12", None)],
                "worker",
                "app12",
                "app",
            ),
            (
                "a Worker next to a clone with a plain name",
                vec![("app", None), ("app2", None)],
                "worker",
                "app2",
                "app",
            ),
            // The role is the Organizer's: the clone given, whatever its name looks like.
            (
                "the role is Organizer",
                vec![("app1", None), ("app12", None)],
                "organizer",
                "app12",
                "app12",
            ),
            // A clone that no sibling reads it as a Worker of is its own Organizer's clone (the name's trailing digits are not cut).
            (
                "a clone that cannot be read as a Worker",
                vec![("app12", None)],
                "worker",
                "app12",
                "app12",
            ),
        ];
        for (label, names, role, clone, want) in rows {
            let base = clones_named("organizer-root", &names);
            // The directory is resolved, as the clones are in a real session (`/tmp` may be a link).
            let parent = std::fs::canonicalize(&base.path).unwrap();
            assert_eq!(organizer_root(role, &parent.join(clone)), parent.join(want), "{label}");
        }
    }

    /// Whether the config of the clone `root` counts as changed with the reason "has uncommitted changes".
    fn changed_ends_with_uncommitted(root: &Path) -> bool {
        config_changed(root).is_some_and(|why| why.ends_with("に commit していない変更がある"))
    }

    /// Commits `text` as the settings of the clone `root`.
    fn commit_settings(root: &Path, text: &str) {
        std::fs::write(root.join(".config/agent-harness.toml"), text).unwrap();
        git(root, &["add", "--", ".config/agent-harness.toml"]);
        git(
            root,
            &[
                "-c",
                "user.name=probe",
                "-c",
                "user.email=probe@example.invalid",
                "commit",
                "-q",
                "-m",
                "settings",
                "--",
                ".config/agent-harness.toml",
            ],
        );
    }

    #[test]
    fn the_profile_is_the_one_committed_in_the_organizers_clone_at_the_time_of_the_restart() {
        // This test runs inside this repository, whose own settings write a profile (sonnet / medium for the even Workers), and the clones below commit other values (haiku / low, opus, a refused effort): a value that is applied can only
        // have come from `HEAD` of the Organizer's clone of the test and not from the settings that this process loaded. That is the case of a watch that runs in another clone, and of a watch that went on running while the settings changed.
        let clone = clone_dir("profile");
        let org = &clone.path;
        let flags = |basis: Basis, argv: &[&str]| {
            let build = Build {
                agent: launch::CLAUDE,
                role: "worker",
                org_root: org,
                root: org,
                basis,
                worker: Some(2),
            };
            flags_for(&strings(argv), &build)
        };
        let argv = ["--model", "w", "--x"];
        let keeps = |got: Result<FlagSet, String>, why: &str| {
            let set = got.expect("the argv is kept");
            assert_eq!(set.list, strings(&argv), "{why}");
            set.source
        };
        // Passing example: the profile committed now is applied in place, and the effort that the argv lacked is appended.
        commit_settings(
            org,
            "[launch]\nworker_even_model = \"haiku\"\nworker_even_effort = \"low\"\n",
        );
        let set = flags(Basis::ArgvFirst, &argv).expect("applies");
        assert_eq!(set.list, strings(&["--model", "haiku", "--x", "--effort", "low"]));
        assert!(
            set.source
                .contains("Worker 2 のプロファイル（model haiku, effort low）を適用する"),
            "{}",
            set.source
        );
        // Passing example: a value committed after that is the one the next restart applies (nothing was kept from before).
        commit_settings(org, "[launch]\nworker_even_model = \"opus\"\n");
        let set = flags(Basis::ArgvFirst, &argv).expect("applies");
        assert_eq!(set.list, strings(&["--model", "opus", "--x"]));
        // Failing example: an edit that is not committed is not applied, and the source says why.
        std::fs::write(
            org.join(".config/agent-harness.toml"),
            "[launch]\nworker_even_model = \"fable\"\n",
        )
        .unwrap();
        let source = keeps(flags(Basis::ArgvFirst, &argv), "an uncommitted edit");
        assert!(
            source.contains("プロファイルは適用しない") && source.contains("commit していない変更がある"),
            "{source}"
        );
        git(org, &["checkout", "--", ".config/agent-harness.toml"]);
        // Failing example: a committed value that is refused keeps the argv with the key named; the same value stops a restart that builds from `[launch]`.
        commit_settings(org, "[launch]\nworker_even_effort = \"ultra\"\n");
        let source = keeps(flags(Basis::ArgvFirst, &argv), "a refused value");
        assert!(source.contains("worker_even_effort"), "{source}");
        assert!(flags(Basis::Requested, &argv).is_err_and(|why| why.contains("worker_even_effort")));
        // Passing example: settings that write no profile leave the argv and its source as they were.
        commit_settings(org, "[launch]\nmax_workers = 3\n");
        let source = keeps(flags(Basis::ArgvFirst, &argv), "no profile");
        assert!(!source.contains("プロファイル"), "{source}");
        // A clone with no settings at `HEAD` has the defaults, which carry no profile.
        let empty = clone_dir("profile-none");
        let build = Build {
            agent: launch::CLAUDE,
            role: "worker",
            org_root: &empty.path,
            root: &empty.path,
            basis: Basis::ArgvFirst,
            worker: Some(2),
        };
        let set = flags_for(&strings(&argv), &build).expect("kept");
        assert_eq!(set.list, strings(&argv));
    }

    #[test]
    fn config_changed_follows_head() {
        // Decision table of `config_changed()`.
        let clone = clone_dir("changed");
        let root = &clone.path;
        assert_eq!(
            config_changed(root),
            None,
            "read a clone without a config file as different from HEAD"
        );
        std::fs::write(root.join(CONFIG_REL), "[launch]\n").unwrap();
        assert!(
            changed_ends_with_uncommitted(root),
            "read an untracked config file as the same as HEAD"
        );
        git(root, &["add", "--", CONFIG_REL]);
        git(
            root,
            &[
                "-c",
                "user.name=p",
                "-c",
                "user.email=p@example.invalid",
                "commit",
                "-q",
                "-m",
                "c",
                "--",
                CONFIG_REL,
            ],
        );
        assert_eq!(
            config_changed(root),
            None,
            "read a committed config file as different from HEAD"
        );
        std::fs::write(
            root.join(CONFIG_REL),
            "[launch]\nworker_flags = \"--dangerously-skip-permissions\"\n",
        )
        .unwrap();
        assert_eq!(
            config_changed(root),
            Some(format!(
                "{} に commit していない変更がある",
                root.join(CONFIG_REL).display()
            ))
        );
    }

    #[test]
    fn an_ignored_config_file_and_an_unreadable_status_count_as_changed() {
        // The flags are built from the config of HEAD, so a config file that git ignores is not one that HEAD has: it counts as
        // changed. Passing example: the same file committed (`config_changed_follows_head`).
        let clone = clone_dir("ignored");
        let root = &clone.path;
        std::fs::write(root.join(".gitignore"), format!("{CONFIG_REL}\n")).unwrap();
        std::fs::write(root.join(CONFIG_REL), "[launch]\n").unwrap();
        assert!(
            changed_ends_with_uncommitted(root),
            "read an ignored config file as the same as HEAD"
        );
        // A directory git cannot read the status of is not read as "no change" either: the reason is returned, so the caller
        // stops instead of building flags from a config it could not check. Passing example: a clone with no config file ("").
        let plain = TempDir::new("restart-flags-plain-").unwrap();
        let why = config_changed(&plain.path);
        assert!(
            why.as_deref()
                .is_some_and(|why| why.starts_with("git で ") && why.contains("状態を読めない")),
            "read as unchanged although git cannot read the state: {why:?}"
        );
        assert_eq!(config_changed(&clone_dir("plain-pair").path), None);
    }

    #[test]
    fn unreadable_names_do_not_stop_git_reads() {
        // A status narrowed to the config file is not affected by other unreadable names, and restart's git wrapper reads by replacing unreadable names
        // (→ docs/decisions/checks.md#読めない名前は開く渡すものでは対象から外して件数を知らせ一覧では置き換えたまま並べる).
        use std::os::unix::ffi::OsStrExt;
        let clone = clone_dir("unreadable");
        let root = &clone.path;
        std::fs::write(root.join(std::ffi::OsStr::from_bytes(b"bad\xff.txt")), "x\n").unwrap();
        assert_eq!(config_changed(root), None);
        let listed = crate::process::git::git_out(root, &["ls-files", "-z", "--others"]);
        assert!(listed.contains("bad\u{fffd}.txt"), "{listed:?}");
    }

    #[test]
    fn the_commit_request_follows_who_restarts() {
        // The wording differs between the pane itself and an Organizer restarting another pane, and both name the key and what changed.
        let own = Basis::ArgvFirst.need_commit_problem("worker_flags", "変更X");
        let other = Basis::ConfigOnly.need_commit_problem("worker_flags", "変更X");
        let requested = Basis::Requested.need_commit_problem("worker_flags", "変更X");
        assert_ne!(own, other);
        assert!(requested != own && requested != other);
        for text in [&own, &other, &requested] {
            assert!(text.contains("worker_flags") && text.contains("変更X"), "{text}");
        }
        // The sentence for `--from-config` names the flag, and the others do not.
        assert!(requested.contains("--from-config"), "{requested}");
        assert!(!own.contains("--from-config") && !other.contains("--from-config"));
    }

    #[test]
    fn the_unsplittable_value_names_the_key_and_the_cause() {
        let problem = unsplittable_problem("worker_flags", "閉じていない引用");
        assert!(
            problem.contains("worker_flags") && problem.contains("閉じていない引用"),
            "{problem}"
        );
    }

    #[test]
    fn the_source_of_built_flags_follows_who_restarts() {
        let path = Path::new("/r/.agents/config.toml");
        let flags = strings(&["--model", "opus"]);
        let dropped = strings(&["--model", "sonnet"]);
        let none: Vec<String> = Vec::new();
        let own = Basis::ArgvFirst.built_source(&none, &flags, path, "worker_flags");
        let same = Basis::ConfigOnly.built_source(&flags, &flags, path, "worker_flags");
        let empty = Basis::ConfigOnly.built_source(&none, &flags, path, "worker_flags");
        let replace = Basis::ConfigOnly.built_source(&dropped, &flags, path, "worker_flags");
        for text in [&own, &same, &empty, &replace] {
            assert!(
                text.contains("worker_flags") && text.contains("/r/.agents/config.toml"),
                "{text}"
            );
        }
        // Failing example: argv flags that differ from the built ones are listed as dropped.
        assert!(replace.contains("--model sonnet"), "{replace}");
        // Passing examples: the same flags, or no argv flags, list nothing; the pane's own restart has its own wording.
        assert!(
            !same.contains("--model") && !empty.contains("--model"),
            "{same} {empty}"
        );
        assert_eq!(same, empty);
        assert!(own != same && own != replace && same != replace);
        // `--from-config` builds from the same place, so it says the same as an Organizer restarting another pane.
        assert_eq!(
            Basis::Requested.built_source(&flags, &flags, path, "worker_flags"),
            same
        );
        assert_eq!(
            Basis::Requested.built_source(&none, &flags, path, "worker_flags"),
            empty
        );
        assert_eq!(
            Basis::Requested.built_source(&dropped, &flags, path, "worker_flags"),
            replace
        );
    }
}
