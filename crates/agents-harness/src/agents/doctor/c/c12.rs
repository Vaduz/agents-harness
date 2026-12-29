//! C12: the checks before commit (the hook and the provider).
//!
//! `check_c12` calls the stage functions in this order: `base_evidence` (1) → `locate_hook` and `record_hook_file` (2)
//! → `read_hook_body` (3) → `record_hook_wiring` (4) → `no_pre_commit_row` (5) → `steps_empty_row` (6, which chooses
//! among `wiring_only_row`, `harness_check_row`, `tracked_hook_row`, `broken_hook_row`, and `steps_unset_row`) or
//! `planned_row` (7).

use crate::agents::doctor::conditions::words::Arg;
use std::path::PathBuf;

use crate::agents::doctor::common::cell::unset_text;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::spawn::{own_command, run};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::row::{Origin, Row, not_set_up};
use crate::agents::doctor::words::notes;
use crate::config::value::Value;
use crate::config::{self};
use crate::i18n::Lang;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::pre_commit::{
    PlanRun, PreCommitSettings, disabled_row, plan_of, pre_commit_settings, step_ids, steps_empty_note,
};

fn not_set_up_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c12.cond.not_set_up",
        "steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）"
    )
}

fn no_hook_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c12.cond.no_hook",
        "git が起動する pre-commit が無いので、確認していない"
    )
}

/// The reason that `invocation` is not checked, because git does not launch the hook (the "installed" cell fails).
fn hook_not_launched_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c12.cascade_hook",
        "「実体」が fail（git が起動するフックに問題がある）なので、「動作」は確認していない"
    )
}

const NOT_SET_UP: Exc = Exc {
    name: "not_set_up",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: not_set_up_reason,
};

const NO_HOOK: Exc = Exc {
    name: "no_hook",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_hook_reason,
};

/// The runner is this executable itself, so the cell has nothing to check; it is `missing` when the item is not used yet.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[NOT_SET_UP]);

static HOOK_EXISTS: Decl = Decl {
    id: "hook.exists",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c12.cond.hook_exists",
            "git が起動する pre-commit がある（core.hooksPath を設定していれば、そのディレクトリのもの）"
        )
    },
    exceptions: &[NOT_SET_UP, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static HOOK_EXECUTABLE: Decl = Decl {
    id: "hook.executable",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| msg_in!(lang, "doctor.c12.cond.hook_executable", "pre-commit に実行権限がある"),
    exceptions: &[NOT_SET_UP, PROCESS_TIMED_OUT, NO_HOOK],
    reach: Reach::Always,
};

static HOOK_RUNS: Decl = Decl {
    id: "hook.runs_checks",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c12.cond.hook_runs",
            "pre-commit の本文がチェックを起動する（bootstrap を呼ぶ。フックを管理するツールを使う clone では、そのツールを呼ぶ形でもよい。本文が読めないときは、呼んでいないとは数えない）"
        )
    },
    exceptions: &[NOT_SET_UP, PROCESS_TIMED_OUT, NO_HOOK],
    reach: Reach::Always,
};

static PLAN_BUILT: Decl = Decl {
    id: "plan.built",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c12.cond.plan_built",
            "フックが実行するチェックの実行計画を作れる（steps があれば `check all --plan --json`、steps が空でフックがハーネス自身のチェックを起動するなら `check --harness --plan --json` が作る。どちらでもなければ harness check の固定のステップだけが実行されるので、確認するものは無い）"
        )
    },
    exceptions: &[
        NOT_SET_UP,
        PROCESS_TIMED_OUT,
        Exc {
            name: "hook_not_launched",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: hook_not_launched_reason,
        },
    ],
    reach: Reach::Always,
};

/// The declarations of C12, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &CONFIGURED_FIXED,
    &HOOK_EXISTS,
    &HOOK_EXECUTABLE,
    &HOOK_RUNS,
    &PLAN_BUILT,
];

/// The facts about the hook that decide the verdict. The row functions take them as values; the same facts are written into
/// the evidence by `record_hook_file` and `record_hook_wiring`, and are not read back from there.
#[derive(Default)]
struct HookFacts {
    /// The path of the pre-commit that git launches (empty if git did not answer).
    effective: String,
    exists: bool,
    executable: bool,
    /// Whether the body of the hook launches the checks (None if the body could not be read).
    runs_checks: Option<bool>,
    /// Whether the body of the hook launches the harness's self-check (None if the body could not be read).
    runs_harness: Option<bool>,
}

impl HookFacts {
    fn new(hook: &HookFile, wiring: &HookWiring) -> Self {
        HookFacts {
            effective: hook.effective(),
            exists: hook.exists,
            executable: hook.executable,
            runs_checks: wiring.runs_checks,
            runs_harness: wiring.runs_harness,
        }
    }

    /// The conditions of the cells that the hook decides, with the first cell (nothing to check). A hook that is not there
    /// leaves the other two conditions of the cell not checked; a body that could not be read is not counted as not calling
    /// the checks.
    fn conds(&self) -> Conds {
        let mut conds = Conds::new(DECLS);
        conds.check(&CONFIGURED_FIXED, "", true);
        if !conds.check(&HOOK_EXISTS, "", self.exists) {
            conds.put_exc(&HOOK_EXECUTABLE, "", "no_hook", "");
            conds.put_exc(&HOOK_RUNS, "", "no_hook", "");
            return conds;
        }
        conds.check(&HOOK_EXECUTABLE, "", self.executable);
        conds.check(&HOOK_RUNS, "", self.runs_checks != Some(false));
        conds
    }

    /// Whether `.git/hooks/pre-commit` is installed in a form that "actually runs the check". Empty if there is no problem.
    fn problem(&self, provider: &str) -> String {
        let hook = if self.effective.is_empty() {
            ".git/hooks/pre-commit"
        } else {
            self.effective.as_str()
        };
        if !self.exists {
            return msg!(
                "doctor.c12.no_hook",
                "commit の前にチェックが実行されない（{hook} が無い）。{hint}",
                hook = hook,
                hint = hook_install_hint()
            );
        }
        if !self.executable {
            return msg!(
                "doctor.c12.not_executable",
                "{hook} に実行権限が無いので、git が実行せず、チェックも実行されない。chmod +x {hook} を実行する",
                hook = hook
            );
        }
        if self.runs_checks == Some(false) {
            return if provider.is_empty() {
                msg!(
                    "doctor.c12.not_calling",
                    "{hook} が bootstrap を呼んでいないので、steps が実行されない。{hook} に `{entry} check hook` を実行する行を足す",
                    hook = hook,
                    entry = crate::githooks::entry(root())
                )
            } else {
                msg!(
                    "doctor.c12.not_calling_provider",
                    "{hook} が bootstrap も {provider} も呼んでいないので、steps が実行されない。{provider} のフックを入れ直して {provider} の設定から `{entry} check hook` を実行するか、{hook} に `{entry} check hook` を実行する行を足す",
                    hook = hook,
                    entry = crate::githooks::entry(root()),
                    provider = provider
                )
            };
        }
        String::new()
    }
}

/// From the body of a hook, reads "which check it launches". The launching side is `harness` called by name, or the
/// bootstrap path (`.../bin/bootstrap`. The previous version's path `.../bin/harness` counts as the harness side).
fn hook_harness_re() -> regex::Regex {
    regex::Regex::new(r#"(harness|bootstrap)["']?\s+check\s+(--harness|harness)\b"#).expect("regex")
}

fn hook_auto_re() -> regex::Regex {
    regex::Regex::new(r#"(harness|bootstrap)["']?\s+check\s+hook\b"#).expect("regex")
}

/// The procedure to point the hook. For a clone that does not point it because of another hook or a provider, a form
/// that concatenates while keeping them is also added. The concatenation launches bootstrap (C12 looks at whether the
/// hook launches the check by the bootstrap path, so a form that launches the path of a tracked hook cannot be
/// recognized).
fn hook_install_hint() -> String {
    let root = root();
    let (state, reason) = crate::githooks::decide(root, false);
    if state == crate::githooks::State::Skip {
        let steps = crate::githooks::steps_for(&reason);
        let chained = !crate::githooks::other_hooks(root).is_empty()
            || crate::githooks::provider(root).is_some_and(|name| !name.is_empty());
        if !chained {
            return steps;
        }
        return msg!(
            "doctor.c12.chain",
            "{steps}。ほかのフックを残すには、pre-commit（フックを管理するツールを使う clone では、そのツールの設定）から {entry} check hook を実行する",
            steps = steps,
            entry = crate::githooks::entry(root)
        );
    }
    // Guide with the bootstrap path, not the bare harness (same as steps_for in the Skip branch). In the harness
    // repository, the bare harness launches the version installed on the user's machine, not the build of this clone
    // (→ docs/development.md#このリポジトリのフックの設定).
    msg!(
        "doctor.c12.git_hooks",
        "{entry} git-hooks を実行する（この clone の core.hooksPath を {dir} にする）",
        entry = crate::githooks::entry(root),
        dir = crate::githooks::hooks_dir(root)
    )
}

/// Where git launches `pre-commit` from, and whether that file exists and can be run.
struct HookFile {
    /// The value of `core.hooksPath` (empty if unset).
    hooks_path: String,
    /// The path of the pre-commit that git launches (None if git did not answer).
    path: Option<PathBuf>,
    exists: bool,
    executable: bool,
    /// The git command that did not end in time (None if both ended); then the fields above mean nothing.
    timed_out: Option<String>,
}

impl HookFile {
    /// The path of the pre-commit that git launches, as a string (empty if git did not answer).
    fn effective(&self) -> String {
        self.path.as_ref().map_or_default(|path| path.display().to_string())
    }
}

/// What the body of the hook says about the checks it launches (None for both if the body could not be read).
struct HookWiring {
    runs_checks: Option<bool>,
    runs_harness: Option<bool>,
}

/// Stage 1: the evidence common to every verdict (the runner, the steps, and the provider).
fn base_evidence(steps: &[Value], provider: &str) -> J {
    let mut evidence = J::obj();
    evidence
        .set("runner", own_command("check"))
        .set("runnerExists", true)
        .set("steps", J::Array(step_ids(steps)))
        .set(
            "provider",
            if provider.is_empty() {
                unset_text()
            } else {
                provider.to_string()
            },
        );
    evidence
}

/// Stage 2: asks git where `pre-commit` is, and checks that it exists and can be run.
fn locate_hook() -> HookFile {
    let root = root();
    let configured = run(&["git", "config", "--get", "core.hooksPath"], root);
    let located = run(&["git", "rev-parse", "--git-path", "hooks/pre-commit"], root);
    let timed_out = if configured.timed_out {
        Some("git config --get core.hooksPath".to_string())
    } else if located.timed_out {
        Some("git rev-parse --git-path hooks/pre-commit".to_string())
    } else {
        None
    };
    let hooks_path = configured.stdout.trim().to_string();
    let pre_commit = located.stdout.trim().to_string();
    let path = (!pre_commit.is_empty()).then(|| root.join(&pre_commit));
    let exists = path.as_ref().is_some_and(|hook| hook.exists());
    let executable = exists && path.as_ref().is_some_and(|hook| pin::exe::is_executable(hook));
    HookFile {
        hooks_path,
        path,
        exists,
        executable,
        timed_out,
    }
}

/// Stage 2 (continued): puts where the hook is into the evidence.
fn record_hook_file(evidence: &mut J, hook: &HookFile) {
    evidence
        .set(
            "hooksPath",
            if hook.hooks_path.is_empty() {
                msg!("doctor.default_marker", "（既定）")
            } else {
                hook.hooks_path.clone()
            },
        )
        .set("effectiveHook", hook.effective())
        .set("hookExists", hook.exists)
        .set("hookExecutable", hook.executable);
}

/// Stage 3: reads the body of the hook. An empty string if there is no hook; None (with `hookReadError` in the
/// evidence) if it cannot be read.
fn read_hook_body(evidence: &mut J, hook: &HookFile) -> Option<String> {
    let Some(path) = hook.path.as_ref().filter(|_| hook.exists) else {
        return Some(String::new());
    };
    match std::fs::read(path) {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(err) => {
            evidence.set("hookReadError", crate::reasons::os_error(&err, path));
            None
        }
    }
}

/// The names whose appearance in the body of a hook means that it launches the checks. Hooks that launch the previous
/// version's bootstrap path are not counted. The forwarding sh at that path was removed in v1.3.0 (→
/// docs/decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる).
fn launch_names(provider: &str) -> Vec<String> {
    let mut names: Vec<String> = crate::githooks::ENTRY_MARKS
        .iter()
        .map(|mark| (*mark).to_string())
        .collect();
    if !provider.is_empty() && provider != "none" {
        names.push(provider.to_string());
    }
    names
}

/// Stage 4: reads from the body of the hook which checks it launches, puts it into the evidence, and returns it.
fn record_hook_wiring(evidence: &mut J, body: Option<&str>, provider: &str) -> HookWiring {
    let derived = !is_harness();
    let (harness_re, auto_re) = (hook_harness_re(), hook_auto_re());
    let Some(text) = body else {
        evidence.set("hookRunsChecks", J::Null).set("hookRunsHarness", J::Null);
        return HookWiring {
            runs_checks: None,
            runs_harness: None,
        };
    };
    let names = launch_names(provider);
    let wiring = HookWiring {
        runs_checks: Some(names.iter().any(|name| text.contains(name.as_str()))),
        runs_harness: Some(harness_re.is_match(text) || (auto_re.is_match(text) && !derived)),
    };
    evidence
        .set("hookRunsChecks", wiring.runs_checks)
        .set("hookRunsHarness", wiring.runs_harness);
    if text.is_empty() {
        return wiring;
    }
    let auto = auto_re.is_match(text);
    let mode = if harness_re.is_match(text) || (auto && !derived) {
        "harness"
    } else if auto {
        "pre-commit"
    } else {
        ""
    };
    evidence.set("hookMode", mode);
    if auto {
        evidence.set(
            "hookModeFrom",
            msg!(
                "doctor.c12.mode_from",
                "harness check hook（派生リポジトリなら pre-commit）"
            ),
        );
    }
    wiring
}

/// Stage 5: the row for a `core.hooksPath` that points to a place without `pre-commit` (git passes the commit
/// without launching a hook). The "invocation" cell is not checked.
fn no_pre_commit_row(evidence: J, hook: &HookFacts, hooks_path: &str, origin: Origin) -> Row {
    let mut draft = Draft::of(hook.conds(), evidence);
    draft.evidence.set(
        "note",
        msg!(
            "doctor.c12.no_pre_commit_note",
            "core.hooksPath のディレクトリに pre-commit が無い"
        ),
    );
    draft.put_not_checked(&PLAN_BUILT, "", "hook_not_launched", "");
    draft.row("C12", origin)
        .remediation(msg!(
            "doctor.c12.no_pre_commit",
            "core.hooksPath（{hooks_path}）のディレクトリに pre-commit が無い（{effective}）。git はフックを実行せずに commit する。{hint}",
            hooks_path = hooks_path,
            effective = hook.effective,
            hint = hook_install_hint()
        ))
}

/// Stage 6a (empty steps): the row for a hook that launches pre-commit and not the harness's self-check. The only step
/// that runs is the one the runner has for reading the wiring, and it really runs, so every cell is `pass`. That `steps` is
/// empty is said by C13 as `missing`, so this row has no remediation (a note would overlap with C13).
fn wiring_only_row(mut evidence: J, hook: &HookFacts, origin: Origin) -> Row {
    evidence.set(
        "note",
        msg!(
            "doctor.c12.wiring_only_note",
            "フックは pre-commit を起動するが、[git.pre_commit] steps が空なので、harness check の固定のステップだけが実行される"
        ),
    );
    let mut conds = hook.conds();
    conds.put(
        &PLAN_BUILT,
        "",
        Outcome::Pass,
        msg!(
            "doctor.c12.cond.wiring_only",
            "フックはハーネス自身のチェックを起動せず、harness check の固定のステップだけが実行される"
        ),
    );
    Row::new("C12", origin).judged(conds).evidence(evidence)
}

/// Stage 6b (empty steps): the row for a hook that launches the harness's self-check. Whether the plan can be built
/// decides the invocation.
fn harness_check_row(evidence: J, hook: &HookFacts, origin: Origin) -> Row {
    let mut draft = Draft::of(hook.conds(), evidence);
    let PlanRun { plan, timed_out, .. } = plan_of(&["--harness"]);
    let planned = plan.is_some();
    draft.evidence.set("harnessPlan", plan.unwrap_or(J::Null));
    draft.evidence.set(
        "note",
        msg!(
            "doctor.c12.harness_note",
            "[git.pre_commit] steps は空。フックが起動するのはハーネス自身のチェック"
        ),
    );
    let remediation = if planned || timed_out {
        String::new()
    } else {
        msg!(
            "doctor.c12.harness_unplanned",
            "harness check --harness が実行計画を作れない。`harness check --harness --plan --json` を実行してエラーを確認する"
        )
    };
    if timed_out {
        let shown = own_command("check --harness --plan --json");
        draft.put_timed_out(&PLAN_BUILT, "", &shown);
    } else {
        draft.conds.check(&PLAN_BUILT, "", planned);
    }
    draft.row("C12", origin).remediation(remediation)
}

/// Stage 6c (empty steps): the row for a clone that has a delivered hook but where git does not launch it. It fails
/// even with empty steps (the "invocation" cell is not checked). The hook runs the harness's self-check or the stage of the runner that reads the wiring, so
/// some checks run even with empty steps (→ docs/decisions/doctor.md#hook-を-git-が起動しない-clone-は-c12-を-fail-にする).
/// init, sync, and session-start-tools point it, so a freshly created clone does not come here.
fn tracked_hook_row(evidence: J, hook: &HookFacts, tracked: String, problem: String, origin: Origin) -> Row {
    let mut draft = Draft::of(hook.conds(), evidence);
    draft.evidence.set("trackedHook", tracked).set(
        "note",
        msg!(
            "doctor.c12.tracked_note",
            "git が追跡するフックはあるが、git が起動する pre-commit が無い"
        ),
    );
    draft.put_not_checked(&PLAN_BUILT, "", "hook_not_launched", "");
    draft.row("C12", origin).remediation(problem)
}

/// Stage 6d (empty steps): the row for a hook that git launches but that does not run the checks (it cannot be run, or it
/// does not call bootstrap). The problem was hidden before; it fails the "installed" cell with `problem` as the
/// remediation, and the "invocation" cell is not checked.
fn broken_hook_row(evidence: J, hook: &HookFacts, problem: String, origin: Origin) -> Row {
    let mut draft = Draft::of(hook.conds(), evidence);
    draft.evidence.set("note", steps_empty_note());
    draft.put_not_checked(&PLAN_BUILT, "", "hook_not_launched", "");
    draft.row("C12", origin).remediation(problem)
}

/// Stage 6e (empty steps): the row for the rest, where no hook is placed at all (and no tracked hook exists): the item is
/// not set up (all 3 cells are missing). The remediation says to write the steps and how to point the hook (`problem`).
fn steps_unset_row(mut evidence: J, problem: String, origin: Origin) -> Row {
    evidence.set("note", steps_empty_note());
    let write_steps = msg!(
        "doctor.c12.write_steps",
        "{path} の [git.pre_commit] steps にチェックを書くと、この項目を点検する",
        path = config::load::CONFIG_REL
    );
    let mut conds = Conds::new(DECLS);
    for decl in DECLS {
        conds.put_exc(decl, "", "not_set_up", "");
    }
    not_set_up("C12", evidence, notes(&[write_steps, problem]), origin).judged(conds)
}

/// Stage 6 (empty steps): chooses the row among stages 6a to 6e. The hook that git launches exists in 6a, 6b, and 6d, so
/// configured is a confirmed value. Even with empty steps the runner runs the stage that reads the wiring, so a sound
/// hook is `implemented` (6a, 6b; the empty steps are C13's to report; →
/// docs/decisions/doctor.md#hook-が回る-clone-では-steps-が空でも-c12-は何も回らないと案内しない).
fn steps_empty_row(evidence: J, hook: &HookFacts, provider: &str, origin: Origin) -> Row {
    let problem = hook.problem(provider);
    if hook.exists && problem.is_empty() {
        return if hook.runs_harness == Some(false) {
            wiring_only_row(evidence, hook, origin)
        } else {
            harness_check_row(evidence, hook, origin)
        };
    }
    let tracked = format!("{}/pre-commit", crate::githooks::hooks_dir(root()));
    if !hook.exists && root().join(&tracked).is_file() {
        return tracked_hook_row(evidence, hook, tracked, problem, origin);
    }
    if hook.exists {
        return broken_hook_row(evidence, hook, problem, origin);
    }
    steps_unset_row(evidence, problem, origin)
}

/// Stage 7 (steps are written): the row from the plan that this executable builds with `check all --plan --json`
/// (`all` is not narrowed to the `docs_only` steps by what is staged, so the row does not depend on the index) and from
/// whether the hook runs the checks.
fn planned_row(evidence: J, hook: &HookFacts, provider: &str, origin: Origin) -> Row {
    let mut draft = Draft::of(hook.conds(), evidence);
    let PlanRun { code, plan, timed_out } = plan_of(&["all"]);
    let planned = code == 0 && plan.as_ref().is_some_and(J::truthy);
    if !timed_out {
        draft.evidence.set("planExit", i64::from(code));
    }
    draft.evidence.set("plan", plan.unwrap_or(J::Null));
    let problem = hook.problem(provider);
    let mut problems = Vec::new();
    if !problem.is_empty() {
        problems.push(problem.clone());
    }
    if !planned && !timed_out {
        problems.push(msg!(
            "doctor.c12.unplanned",
            "harness check が実行計画を作れない。`harness check all --plan --json` を実行してエラーを確認し、.config/agent-harness.toml の [git.pre_commit] steps を直す"
        ));
    }
    if timed_out {
        let shown = own_command("check all --plan --json");
        draft.put_timed_out(&PLAN_BUILT, "", &shown);
    } else {
        draft.conds.check(&PLAN_BUILT, "", planned);
    }
    draft.row("C12", origin).remediation(notes(&problems))
}

/// C12: whether the check run before commit is configured and a plan can actually be built. The plan is built by this
/// executable's `check ... --plan --json`. The stages run in order (1 to 7 above); the row is decided at the first
/// stage that has an answer.
pub fn check_c12() -> Vec<Row> {
    let origin = here!("check_c12");
    let PreCommitSettings {
        enabled,
        steps,
        provider,
    } = pre_commit_settings();
    if !enabled {
        return disabled_row("C12", origin);
    }
    let mut draft = Draft::of(Conds::new(DECLS), base_evidence(&steps, &provider));
    let hook = locate_hook();
    if let Some(shown) = &hook.timed_out {
        // Where git launches the hook from is not known, so the hook and what it runs are not checked. `configured` is the
        // setting, which was read before git was asked.
        draft.conds.check(&CONFIGURED_FIXED, "", true);
        for decl in [&HOOK_EXISTS, &HOOK_EXECUTABLE, &HOOK_RUNS, &PLAN_BUILT] {
            draft.put_timed_out(decl, "", shown);
        }
        return vec![draft.row("C12", origin)];
    }
    record_hook_file(&mut draft.evidence, &hook);
    let body = read_hook_body(&mut draft.evidence, &hook);
    let wiring = record_hook_wiring(&mut draft.evidence, body.as_deref(), &provider);
    let facts = HookFacts::new(&hook, &wiring);
    if !hook.hooks_path.is_empty() && !hook.exists {
        return vec![no_pre_commit_row(draft.evidence, &facts, &hook.hooks_path, origin)];
    }
    let shown_provider = if provider == "none" { "" } else { provider.as_str() };
    vec![if steps.is_empty() {
        steps_empty_row(draft.evidence, &facts, shown_provider, origin)
    } else {
        planned_row(draft.evidence, &facts, shown_provider, origin)
    }]
}

#[cfg(test)]
mod tests {
    use super::{HookFacts, broken_hook_row, launch_names, steps_unset_row, wiring_only_row};
    use crate::agents::doctor::row::{FAIL, MISSING, NOT_CHECKED, PASS, UNCHECKED};
    use crate::here;
    use crate::pyjson::value::Json as J;

    // With empty steps and a hook that launches pre-commit, the item is implemented and has no remediation (C13 says that
    // steps is empty). A pair with a hook that is placed but broken, which keeps its problem as the remediation.
    #[test]
    fn a_sound_hook_with_empty_steps_has_no_remediation() {
        use crate::agents::doctor::row::{State, item_state};
        let hook = hook_facts(true, true, Some(true));
        let sound = wiring_only_row(J::obj(), &hook, here!("test"));
        assert_eq!(item_state(&sound), State::Implemented);
        assert!(sound.remediation.is_empty());
        let broken = broken_hook_row(
            J::obj(),
            &HookFacts::default(),
            "hook が実行できない".to_string(),
            here!("test"),
        );
        assert!(!broken.remediation.is_empty());
    }

    // With empty steps and no hook placed at all, the item is not set up (all cells missing); a hook that is placed but
    // broken is not that row: it fails "installed", leaves "invocation" unchecked with its reason, and keeps the problem
    // as the remediation (it was hidden before).
    #[test]
    fn empty_steps_without_a_hook_are_missing_and_a_broken_hook_is_a_failure() {
        let unset = steps_unset_row(J::obj(), "point the hook".to_string(), here!("test"));
        assert_eq!(
            (unset.configured, unset.installed, unset.invocation),
            (MISSING, MISSING, MISSING)
        );
        assert!(unset.remediation.contains("point the hook"));
        let broken = broken_hook_row(
            J::obj(),
            &HookFacts::default(),
            "not executable".to_string(),
            here!("test"),
        );
        assert_eq!(
            (broken.configured, broken.installed, broken.invocation),
            (PASS, FAIL, UNCHECKED)
        );
        assert_eq!(broken.remediation, "not executable");
        assert!(
            broken
                .evidence
                .get(NOT_CHECKED)
                .and_then(|reasons| reasons.get("invocation"))
                .is_some()
        );
    }

    #[test]
    fn the_entry_marks_are_always_counted() {
        let marks = launch_names("");
        assert!(!marks.is_empty());
        assert_eq!(launch_names("none"), marks);
    }

    #[test]
    fn a_provider_is_counted_after_the_entry_marks() {
        let marks = launch_names("");
        let names = launch_names("lefthook");
        assert_eq!(names[..marks.len()], marks[..]);
        assert_eq!(names.last().map(String::as_str), Some("lefthook"));
        assert_eq!(names.len(), marks.len() + 1);
    }

    // With every process timing out, git's answer about the hook and the plan are both not known: `locate_hook` says which git
    // command did not end, and `planned_row` keeps the "invocation" cell not checked and does not say the plan cannot be
    // built. The pair is the same call with the processes running, which finds a hook location and no timeout.
    #[test]
    fn a_timeout_is_not_an_unbuildable_plan_or_a_missing_hook() {
        use super::{locate_hook, planned_row};
        use crate::agents::doctor::common::spawn::with_every_process_timing_out;
        let slow = with_every_process_timing_out(locate_hook);
        assert!(
            slow.timed_out
                .as_deref()
                .is_some_and(|shown| shown.starts_with("git config"))
        );
        assert!(locate_hook().timed_out.is_none());

        let row = with_every_process_timing_out(|| planned_row(J::obj(), &HookFacts::default(), "", here!("test")));
        assert_eq!(row.invocation, UNCHECKED);
        assert!(
            !row.remediation.contains("計画を組めない") && !row.remediation.contains("plan"),
            "{}",
            row.remediation
        );
        assert_eq!(row.evidence.get("timedOut"), Some(&J::Bool(true)));
        assert!(row.evidence.get("planExit").is_none());
    }

    fn hook_facts(exists: bool, executable: bool, runs_checks: Option<bool>) -> HookFacts {
        HookFacts {
            effective: "hooks/pre-commit".to_string(),
            exists,
            executable,
            runs_checks,
            runs_harness: None,
        }
    }

    // Each way a pre-commit hook can fail to run the checks gets its own problem, in the order the checks are made: there is no file,
    // the file cannot be run, and the file does not call the harness (or the provider). A hook that exists, can be run and calls
    // the checks (or whose body was not read) has no problem. A hook that cannot be run is reported even when it also fails to call
    // the harness, since git would skip it first.
    #[test]
    fn a_hook_that_does_not_run_the_checks_is_told_apart_by_why() {
        let none = HookFacts::default().problem("");
        assert!(none.contains(".git/hooks/pre-commit"), "{none}");
        let missing = hook_facts(false, false, None).problem("");
        assert!(missing.contains("hooks/pre-commit") && missing != none, "{missing}");
        let stuck = hook_facts(true, false, Some(false)).problem("");
        assert!(stuck.contains("hooks/pre-commit") && stuck != missing, "{stuck}");
        let silent = hook_facts(true, true, Some(false)).problem("");
        assert!(
            silent.contains("hooks/pre-commit") && silent != stuck && silent != missing,
            "{silent}"
        );
        let with_provider = hook_facts(true, true, Some(false)).problem("simple-git-hooks");
        assert!(with_provider.contains("simple-git-hooks") && !silent.contains("simple-git-hooks"));
        // Passing examples: it calls the checks, or whether it does is not known (the body was not read).
        assert_eq!(hook_facts(true, true, Some(true)).problem(""), "");
        assert_eq!(hook_facts(true, true, None).problem("simple-git-hooks"), "");
    }
}
