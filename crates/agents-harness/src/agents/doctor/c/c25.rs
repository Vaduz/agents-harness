//! C25: the declared tools and the installed tools.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::spawn::run_with;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::node::{guard_off_row, node_guard};
use crate::agents::doctor::row::Row;
use crate::agents::doctor::words::notes;
use crate::i18n::Lang;
use crate::pin;
use crate::{here, msg, msg_in};

use super::mise::{self, READ_SECONDS};

fn not_installed_reason(lang: Lang, runner: &str) -> String {
    msg_in!(
        lang,
        "doctor.c25.cond.not_installed",
        "{runner} は mise に宣言されているが、インストールされていない",
        runner = runner
    )
}

fn not_on_path_reason(lang: Lang, runner: &str) -> String {
    msg_in!(
        lang,
        "doctor.c25.cond.not_on_path",
        "{runner} は mise でインストールされているが、PATH に無い",
        runner = runner
    )
}

fn undeclared_reason(lang: Lang, runner: &str) -> String {
    msg_in!(
        lang,
        "doctor.c25.cond.undeclared",
        "{runner} が PATH に無く、mise にも宣言されていない",
        runner = runner
    )
}

fn not_found_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c25.cond.not_found",
        "runner が見つからないので、実行していない"
    )
}

static INSTALL_AGREES: Decl = Decl {
    id: "install.agrees",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c25.cond.agrees",
            "[node] install の最初の語が runner の名前（bun・pnpm・yarn・npm）なら、使う runner と同じ"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static RUNNER_FOUND: Decl = Decl {
    id: "runner.found",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c25.cond.found",
            "runner が見つかる（ハーネスと同じ順で探す。bun は mise、次に PATH。ほかは PATH）"
        )
    },
    exceptions: &[
        Exc {
            name: "not_installed",
            outcome: Outcome::Missing,
            arg: Arg::Runner,
            reason: not_installed_reason,
        },
        Exc {
            name: "not_on_path",
            outcome: Outcome::Missing,
            arg: Arg::Runner,
            reason: not_on_path_reason,
        },
        Exc {
            name: "undeclared",
            outcome: Outcome::Missing,
            arg: Arg::Runner,
            reason: undeclared_reason,
        },
    ],
    reach: Reach::Always,
};

static RUNNER_STARTS: Decl = Decl {
    id: "runner.version",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c25.cond.version",
            "見つかった runner を --version で実行すると、終了コード 0 で終わり、バージョンを出力する"
        )
    },
    exceptions: &[
        Exc {
            name: "not_found",
            outcome: Outcome::Missing,
            arg: Arg::None,
            reason: not_found_reason,
        },
        PROCESS_TIMED_OUT,
    ],
    reach: Reach::Always,
};

/// The declarations of C25, in the order they are shown.
pub static DECLS: &[&Decl] = &[&INSTALL_AGREES, &RUNNER_FOUND, &RUNNER_STARTS];

/// What the runner is in mise, from `mise ls --current`.
enum Declared {
    /// Declared and installed.
    Installed,
    /// Declared and not installed (`mise install <tool>` fixes it).
    NotInstalled,
    /// Not declared, or mise is absent or does not answer (nothing can be said about the declaration).
    Unknown,
}

/// The name of the tool in mise that provides the runner (npm comes with node).
fn mise_tool(runner: &str) -> &str {
    if runner == "npm" { "node" } else { runner }
}

/// Where the harness starts the runner from: bun from mise first, then PATH (`registered_shell` puts the directory of
/// the bun that mise resolves at the head of PATH); the other runners, and `[node] install`, from PATH only. Returns the
/// path and where it was found ("mise" or "PATH"), empty when not found.
fn resolve_runner(runner: &str) -> (String, &'static str) {
    if runner == "bun" {
        return crate::languages::tools::resolve(root(), runner);
    }
    match pin::exe::which(runner) {
        Some(path) => (path.display().to_string(), "PATH"),
        None => (String::new(), ""),
    }
}

/// Reads the runner in `mise ls --current`.
fn declared_in_mise(runner: &str) -> Declared {
    let tool = mise_tool(runner);
    let Some(mise) = pin::mise::find_mise() else {
        return Declared::Unknown;
    };
    let current = mise::json(&mise, &["ls", "--current"], READ_SECONDS);
    let Some(current) = current.as_ref().ok().and_then(serde_json::Value::as_object) else {
        return Declared::Unknown;
    };
    if !current.contains_key(tool) {
        return Declared::Unknown;
    }
    let (_, missing) = mise::split_installed(&[tool.to_string()], current);
    if missing.is_empty() {
        Declared::Installed
    } else {
        Declared::NotInstalled
    }
}

/// C25: whether the language runner can be resolved and started (`<runner> --version`, which neither writes files nor uses
/// the network; `[node] install` itself is not started because it writes `node_modules` of the clone), and whether it
/// disagrees with `[node] install`.
pub fn check_c25() -> Vec<Row> {
    let origin = || here!("check_c25");
    let root = root();
    let guard = node_guard();
    if !guard.enabled {
        return vec![guard_off_row("C25", &guard, None, origin())];
    }
    let runner = guard.runner;
    let Resolution { found, source, in_mise } = resolve_with_mise(&runner);
    let setting = InstallSetting::read(root, &runner);
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("runner", runner.as_str())
        .set("resolved", found.as_str())
        .set("resolvedFrom", source)
        .set("miseTool", mise_tool(&runner))
        .set("install", setting.install.as_str())
        .set("installRunner", setting.declared.as_str())
        .set("lockfiles", setting.lockfiles.clone())
        .set("runnerSetting", setting.runner_setting.clone());
    if found.is_empty() {
        draft.notes.push(not_found_problem(&runner, &in_mise));
    }
    if setting.mismatch {
        draft.notes.push(msg!(
            "doctor.c25.mismatch",
            "[node] install は {declared} を使うが、ハーネスが使う runner は {runner}。.config/agent-harness.toml の [node] runner に {declared} を書くか、[node] install のコマンドを {runner} を使うものに変える",
            declared = setting.declared,
            runner = runner
        ));
    }
    draft.conds.put(
        &INSTALL_AGREES,
        "",
        if setting.mismatch { Outcome::Fail } else { Outcome::Pass },
        if setting.mismatch {
            format!("[node] install: {}, runner: {runner}", setting.declared)
        } else {
            String::new()
        },
    );
    if found.is_empty() {
        // Not installed: the next step is the remediation, so the conditions carry only that they are missing.
        let name = match in_mise {
            Declared::NotInstalled => "not_installed",
            Declared::Installed => "not_on_path",
            Declared::Unknown => "undeclared",
        };
        draft.conds.put_exc(&RUNNER_FOUND, "", name, &runner);
        draft.conds.put_exc(&RUNNER_STARTS, "", "not_found", "");
    } else {
        draft.conds.put(&RUNNER_FOUND, "", Outcome::Pass, "");
        start_runner(&mut draft, &runner, &found);
    }
    let remediation = notes(&draft.notes);
    vec![draft.row("C25", origin()).remediation(remediation)]
}

/// Where the runner was resolved to: the path (empty when not found), where it was found, and what mise says.
struct Resolution {
    found: String,
    source: &'static str,
    in_mise: Declared,
}

/// Resolves the runner and asks mise about it. What mise says is read unless mise itself resolved the runner: a declared
/// runner that is not installed is not started even when a shim of it is on PATH (C31 reports the same cause as `missing`).
fn resolve_with_mise(runner: &str) -> Resolution {
    let (mut found, mut source) = resolve_runner(runner);
    let in_mise = if source == "mise" {
        Declared::Installed
    } else {
        declared_in_mise(runner)
    };
    if matches!(in_mise, Declared::NotInstalled) {
        found.clear();
        source = "";
    }
    Resolution { found, source, in_mise }
}

/// What `[node]` says about the runner and the lockfiles of the clone.
struct InstallSetting {
    install: String,
    declared: String,
    mismatch: bool,
    lockfiles: Vec<String>,
    runner_setting: String,
}

impl InstallSetting {
    /// Reads `[node] install` and `[node] runner`, and the lockfiles at the root. `mismatch` is true when `install` names a known
    /// runner other than `runner`.
    fn read(root: &Path, runner: &str) -> InstallSetting {
        let settings = crate::languages::node::settings("node").unwrap_or_default();
        let install = crate::config::typed::python_text(&settings, "INSTALL");
        let declared = install.split_whitespace().next().unwrap_or("").to_string();
        let known = crate::languages::node::NODE_LOCKFILES
            .iter()
            .any(|(_, name)| *name == declared);
        let mismatch = !declared.is_empty() && known && declared != runner;
        let lockfiles = crate::languages::node::NODE_LOCKFILES
            .iter()
            .filter(|(name, _)| root.join(name).exists())
            .map(|(name, _)| (*name).to_string())
            .collect();
        let runner_setting = crate::config::typed::python_text(&settings, "RUNNER");
        InstallSetting {
            install,
            declared,
            mismatch,
            lockfiles,
            runner_setting,
        }
    }
}

/// The sentence for a runner that was not found, by what mise says about it.
fn not_found_problem(runner: &str, in_mise: &Declared) -> String {
    let tool = mise_tool(runner);
    match in_mise {
        Declared::NotInstalled => msg!(
            "doctor.c25.not_installed",
            "宣言した {runner} がインストールされていない。{install} を実行する",
            runner = runner,
            install = crate::languages::tools::install_hint(&[tool.to_string()])
        ),
        Declared::Installed => msg!(
            "doctor.c25.not_on_path",
            "{runner} は mise でインストールされているが、PATH に無い。mise の shims か activate で PATH に追加する（ハーネスは runner を PATH から探す。bun では mise も PATH から探す）",
            runner = runner
        ),
        Declared::Unknown => msg!(
            "doctor.c25.undeclared",
            "{runner} が PATH に無く、mise にも宣言されていない。.config/mise.toml に宣言して mise install を実行するか、別の方法でインストールする",
            runner = runner
        ),
    }
}

/// Starts the runner found at `found` with `--version` and puts the condition of the invocation cell. A runner that did not start
/// (and did not time out) adds a sentence to the notes of `draft`; a timeout makes the cell not checked.
fn start_runner(draft: &mut Draft, runner: &str, found: &str) {
    let done = run_with(&[found, "--version"], root(), None, &[], false);
    let version = done.stdout.lines().next().unwrap_or("").trim().to_string();
    draft.evidence.set("version", version.as_str());
    let started = done.code == 0 && !version.is_empty();
    if !started && !done.timed_out {
        draft.notes.push(msg!(
            "doctor.c25.not_runnable",
            "{runner} を --version で実行できない（{path}・終了コード {code}）。runner を入れ直す。出力: {output}",
            runner = runner,
            path = found,
            code = done.code,
            output = format!("{}{}", done.stdout, done.stderr)
                .chars()
                .take(200)
                .collect::<String>()
        ));
    }
    if done.timed_out {
        let shown = format!("{found} --version");
        draft.put_timed_out(&RUNNER_STARTS, "", &shown);
    } else if started {
        draft.conds.put(&RUNNER_STARTS, "", Outcome::Pass, "");
    } else {
        draft
            .conds
            .put(&RUNNER_STARTS, "", Outcome::Fail, format!("exit {}", done.code));
    }
}
