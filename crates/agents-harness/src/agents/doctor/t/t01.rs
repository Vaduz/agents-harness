//! T01: the directories that should exist from the start.

use crate::agents::doctor::common::cell::timed_out_cell;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::seed::{absent_template_files, seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::{run, tracked};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, same_as_configured};
use crate::agents::doctor::conditions::reused_decls::{PROCESS_TIMED_OUT, SEED_ABSENT, SEED_PLACED, tracked_text};
use crate::agents::doctor::row::{FAIL, Row, UNCHECKED};
use crate::agents::doctor::words::{list, sentences};
use crate::here;
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{config, msg, msg_in};

/// Directories that should exist from the start, even in a repository made from the template.
const REQUIRED_DIRS: [&str; 3] = ["log", "tmp", ".config"];

/// The answer of git on whether a path is tracked, as the item counts it: `Some` when git answered. When git did not end in
/// time (`Err` with the process as the reader would type it), the process goes to `timed_out` (the first one stays) and the
/// result is None: it is not known, and it is not counted as "not tracked".
fn counted(answer: Result<bool, String>, timed_out: &mut Option<String>) -> Option<bool> {
    match answer {
        Ok(yes) => Some(yes),
        Err(shown) => {
            timed_out.get_or_insert(shown);
            None
        }
    }
}

/// What is wrong with the settings: the directory `.config/` is missing, or the settings file is not tracked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ConfigProblem {
    None,
    NoDirectory,
    Untracked,
}

/// The remediation of the row: one sentence for each condition that failed (empty when none failed). `missing` are the
/// `log/`·`tmp/` that do not exist and `unignored` the ones whose contents are not ignored.
fn remediation_of(missing: &[&str], unignored: &[&str], config: ConfigProblem) -> String {
    let dirs = |names: &[&str]| list(&names.iter().map(|name| format!("{name}/")).collect::<Vec<String>>());
    let mut steps: Vec<String> = Vec::new();
    if !missing.is_empty() {
        steps.push(msg!(
            "doctor.t01.create",
            "{dirs} のディレクトリを作り、それぞれに空の .gitkeep を置いて git add する",
            dirs = dirs(missing)
        ));
    }
    if !unignored.is_empty() {
        steps.push(msg!(
            "doctor.t01.ignore",
            "{dirs} の中のファイルを git が無視するように、.gitignore に行を足す（log/ なら `log/*` と `!log/.gitkeep`）",
            dirs = dirs(unignored)
        ));
    }
    match config {
        ConfigProblem::NoDirectory => steps.push(msg!(
            "doctor.t01.create_config",
            ".config/ を作り、{path} を置いて git add する（ハーネスを入れたリポジトリでは harness init が置く）",
            path = config::load::CONFIG_REL
        )),
        ConfigProblem::Untracked => steps.push(msg!(
            "doctor.t01.track_config",
            "{path} を置いて git add する（ハーネスを入れたリポジトリでは harness init が置く）",
            path = config::load::CONFIG_REL
        )),
        ConfigProblem::None => {}
    }
    sentences(&steps)
}

fn exists_text(lang: Lang, dir: &str) -> String {
    msg_in!(lang, "doctor.t01.cond.exists", "{dir}/ ディレクトリがある", dir = dir)
}

fn is_dir_text(lang: Lang, dir: &str) -> String {
    msg_in!(lang, "doctor.t01.cond.is_dir", "{dir}/ ディレクトリがある", dir = dir)
}

static LOG_TMP_EXIST: Decl = Decl {
    id: "exists",
    cell: CellOf::One("configured"),
    per: Per::Fixed(&["log", "tmp"]),
    text: exists_text,
    exceptions: &[SEED_ABSENT],
    reach: Reach::Always,
};

static CONFIG_DIR_EXISTS: Decl = Decl {
    id: "exists",
    cell: CellOf::One("configured"),
    per: Per::Fixed(&[".config"]),
    text: exists_text,
    exceptions: &[],
    reach: Reach::Always,
};

static IGNORED: Decl = Decl {
    id: "ignored",
    cell: CellOf::One("configured"),
    per: Per::Fixed(&["log", "tmp"]),
    text: |lang, dir| {
        msg_in!(
            lang,
            "doctor.t01.cond.ignored",
            "{dir}/ の中のファイルを git が無視する",
            dir = dir
        )
    },
    exceptions: &[SEED_ABSENT, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static CONFIG_TRACKED: Decl = Decl {
    id: "config.tracked",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| tracked_text(lang, config::load::CONFIG_REL),
    exceptions: &[SEED_ABSENT, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static LOG_TMP_ARE_DIRS: Decl = Decl {
    id: "is_dir",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&["log", "tmp"]),
    text: is_dir_text,
    exceptions: &[SEED_ABSENT],
    reach: Reach::Always,
};

static CONFIG_IS_DIR: Decl = Decl {
    id: "is_dir",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&[".config"]),
    text: is_dir_text,
    exceptions: &[],
    reach: Reach::Always,
};

static SAME_AS_CONFIGURED: Decl = same_as_configured(
    "invocation.same_as_configured",
    "invocation",
    |lang, _| {
        msg_in!(
            lang,
            "doctor.t01.cond.same_as_configured",
            "「設定」と同じ条件（実行して確認するものは無い）"
        )
    },
    Reach::Always,
);

/// The declarations of T01, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &LOG_TMP_EXIST,
    &CONFIG_DIR_EXISTS,
    &IGNORED,
    &CONFIG_TRACKED,
    &LOG_TMP_ARE_DIRS,
    &CONFIG_IS_DIR,
    &SAME_AS_CONFIGURED,
    &SEED_PLACED,
];

/// T01: `log/`, `tmp/`, and `.config/` exist right after cloning.
///
/// The conditions, by cell. Configured: for `log/` and `tmp/`, that it exists and that its contents are ignored; for `.config/`,
/// that it exists and that git tracks the settings file. Installed: that each of the 3 directories is a real directory.
/// Invocation: the same as configured (nothing is run). A condition that the seed settles (the template places the file that
/// would show it) is `missing` when the file is not in this clone; one that git did not answer in time is not checked.
pub fn check_t01() -> Vec<Row> {
    let origin = here!("check_t01");
    let mut scan = Scan::new();
    let mut evidence = J::obj();
    for name in REQUIRED_DIRS {
        let exists = root().join(name).is_dir();
        let mut row = J::obj();
        row.set("exists", exists);
        if name == "log" || name == "tmp" {
            scan.log_or_tmp(name, exists, &mut row);
        } else {
            scan.config_dir(name, exists, &mut row);
        }
        evidence.set(name, row);
    }
    let Scan {
        absent,
        mut conds,
        missing,
        unignored,
        config_problem,
        timed_out,
    } = scan;
    let ok = conds.verdict("configured") != FAIL;
    let waived = ok && conds.has("configured", Outcome::Missing);
    conds.same_as(&SAME_AS_CONFIGURED, "configured");
    // Findings that do not need git's answer still count; with none, a timeout leaves the two cells that depend on it
    // not checked (the reason goes to evidence as well).
    if let Some(shown) = &timed_out {
        for cell in ["configured", "invocation"] {
            if conds.verdict(cell) == UNCHECKED {
                timed_out_cell(&mut evidence, cell, shown);
            }
        }
    }
    let remediation = if waived {
        // The seed that the repository should have is gone, so nothing can be checked: the item is `missing` in all 3 cells,
        // with the conditions that were checked kept as they are.
        evidence.set("absentSeed", absent.clone());
        conds.put_exc(&SEED_PLACED, "", "absent", &list(&absent));
        msg!(
            "doctor.t01.absent_seed",
            "{placer}（{paths}）がこの clone に無い。log/ は編集の記録と実行時のログ、tmp/ は作業用のファイルの保存先である。使うなら、ファイルを置き、log/ と tmp/ の中のファイルを git が無視するようにする{hint}",
            placer = seed_placer(""),
            paths = list(&absent),
            hint = seed_fetch_hint(&absent)
        )
    } else {
        remediation_of(&missing, &unignored, config_problem)
    };
    vec![
        Row::new("T01", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(remediation),
    ]
}

/// What T01 has found while it looks at the 3 directories one by one.
struct Scan {
    /// The seed files that the template places and that are not in this clone.
    absent: Vec<String>,
    conds: Conds,
    /// The conditions that failed, for the remediation: the missing `log/`·`tmp/`, the `log/`·`tmp/` whose contents are not
    /// ignored, and what is wrong with the settings (`.config/` or the tracking of the settings file).
    missing: Vec<&'static str>,
    unignored: Vec<&'static str>,
    config_problem: ConfigProblem,
    /// The first `git` that did not end in time. Whether the contents are ignored (or the settings file is tracked) is not known
    /// then, so it is not counted as "not ignored" ("not tracked").
    timed_out: Option<String>,
}

impl Scan {
    fn new() -> Scan {
        Scan {
            absent: absent_template_files(&["log/.gitkeep", "tmp/.gitkeep", ".gitignore", config::load::CONFIG_REL]),
            conds: Conds::new(DECLS),
            missing: Vec::new(),
            unignored: Vec::new(),
            config_problem: ConfigProblem::None,
            timed_out: None,
        }
    }

    fn has(&self, rel: &str) -> bool {
        self.absent.iter().any(|a| a == rel)
    }

    /// `log/` or `tmp/`: that it exists and is a directory, and that its contents are ignored.
    fn log_or_tmp(&mut self, name: &'static str, exists: bool, row: &mut J) {
        let gitkeep = format!("{name}/.gitkeep");
        // A directory that the seed would have placed with its `.gitkeep` is `missing`, not `fail`, when the `.gitkeep` is
        // not in this clone.
        let seed_decides = !exists && self.has(&gitkeep);
        if exists {
            self.conds.put(&LOG_TMP_ARE_DIRS, name, Outcome::Pass, "");
            self.conds.put(&LOG_TMP_EXIST, name, Outcome::Pass, "");
        } else if seed_decides {
            self.conds.put_exc(&LOG_TMP_ARE_DIRS, name, "seed_absent", &gitkeep);
            self.conds.put_exc(&LOG_TMP_EXIST, name, "seed_absent", &gitkeep);
        } else {
            self.missing.push(name);
            self.conds.put(&LOG_TMP_ARE_DIRS, name, Outcome::Fail, "");
            self.conds.put(&LOG_TMP_EXIST, name, Outcome::Fail, "");
        }
        // Only evidence (no cell reads it): a git that did not end in time leaves it unknown (null).
        row.set("gitkeepTracked", tracked(&gitkeep).ok());
        let probe_path = format!("{name}/probe.txt");
        let probe = run(&["git", "check-ignore", "-q", "--", &probe_path], root());
        if probe.timed_out {
            let shown = format!("git check-ignore -q -- {probe_path}");
            self.conds.put_exc(&IGNORED, name, "timed_out", &shown);
            self.timed_out.get_or_insert(shown);
        } else {
            row.set("contentsIgnored", probe.code == 0);
            if probe.code == 0 {
                self.conds.put(&IGNORED, name, Outcome::Pass, "");
            } else if self.has(".gitignore") {
                self.conds.put_exc(&IGNORED, name, "seed_absent", ".gitignore");
            } else {
                self.unignored.push(name);
                self.conds.put(&IGNORED, name, Outcome::Fail, "");
            }
        }
    }

    /// `.config/`: that it exists and is a directory, and that git tracks the settings file.
    fn config_dir(&mut self, name: &'static str, exists: bool, row: &mut J) {
        self.conds.check(&CONFIG_IS_DIR, name, exists);
        self.conds.check(&CONFIG_DIR_EXISTS, name, exists);
        // Whether the settings file is tracked is not known when git did not end in time, so it is not counted as
        // "not tracked" (the same as the check-ignore above).
        let answer = tracked(config::load::CONFIG_REL);
        let shown = answer.clone().err().unwrap_or_default();
        let found = counted(answer, &mut self.timed_out);
        let outcome = match found {
            Some(true) => {
                self.conds.put(&CONFIG_TRACKED, "", Outcome::Pass, "");
                Outcome::Pass
            }
            Some(false) if self.has(config::load::CONFIG_REL) => {
                self.conds
                    .put_exc(&CONFIG_TRACKED, "", "seed_absent", config::load::CONFIG_REL);
                Outcome::Missing
            }
            Some(false) => {
                self.conds.put(&CONFIG_TRACKED, "", Outcome::Fail, "");
                Outcome::Fail
            }
            None => {
                self.conds.put_exc(&CONFIG_TRACKED, "", "timed_out", &shown);
                Outcome::NotChecked
            }
        };
        if found.is_some() {
            row.set("configTracked", outcome == Outcome::Pass);
        }
        self.config_problem = if !exists {
            ConfigProblem::NoDirectory
        } else if outcome == Outcome::Fail {
            ConfigProblem::Untracked
        } else {
            ConfigProblem::None
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{ConfigProblem, counted, remediation_of};

    // A git that did not end in time is not counted as "not tracked": the answer is None and the process is kept (the first
    // one). Failing example: git answered "not tracked" (Some(false), nothing kept). Passing example: git did not answer
    // (None, kept), and a later one does not replace the kept one.
    #[test]
    fn a_timeout_of_git_is_not_counted_as_untracked() {
        let mut timed_out = None;
        assert_eq!(counted(Ok(false), &mut timed_out), Some(false));
        assert_eq!(counted(Ok(true), &mut timed_out), Some(true));
        assert_eq!(timed_out, None);
        assert_eq!(counted(Err("first".to_string()), &mut timed_out), None);
        assert_eq!(counted(Err("second".to_string()), &mut timed_out), None);
        assert_eq!(timed_out.as_deref(), Some("first"));
    }

    // The remediation names the condition that failed, not the ones that held. Failing example: only the settings file is
    // not tracked, and the remediation speaks of `log/` and `tmp/`. Passing examples: nothing failed
    // (empty); each condition alone names its own work; several conditions give one sentence each, in the order of the
    // conditions.
    #[test]
    fn the_remediation_names_the_condition_that_failed() {
        assert_eq!(remediation_of(&[], &[], ConfigProblem::None), "");
        let untracked = remediation_of(&[], &[], ConfigProblem::Untracked);
        assert!(untracked.contains(".config/agent-harness.toml"), "{untracked}");
        assert!(
            !untracked.contains("log/") && !untracked.contains("tmp/"),
            "{untracked}"
        );
        let missing = remediation_of(&["tmp"], &[], ConfigProblem::None);
        assert!(
            missing.contains("tmp/") && !missing.contains("log/") && !missing.contains("agent-harness.toml"),
            "{missing}"
        );
        let unignored = remediation_of(&[], &["log", "tmp"], ConfigProblem::None);
        assert!(
            unignored.contains("gitignore") && unignored.contains("log/") && unignored.contains("tmp/"),
            "{unignored}"
        );
        assert!(!unignored.contains("git add"), "{unignored}");
        let no_config = remediation_of(&[], &[], ConfigProblem::NoDirectory);
        assert!(no_config.starts_with(".config/ を作り"), "{no_config}");
        let all = remediation_of(&["log"], &["tmp"], ConfigProblem::Untracked);
        assert_eq!(all.matches('。').count(), 2, "{all}");
    }
}
