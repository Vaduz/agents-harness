//! The table of stages of the harness's own checks (`check --harness`).
//!
//! **The source of truth for the list of stages is this table.** The settings (`[git.pre_commit] steps`) are where a
//! derived repository writes its own checks, so these are placed here (→
//! src/agents_harness/docs/checks.md#ハーネス自身の検査は配る設定に置かない).
//!
//! Stages in the same lane run in series in the written order, and different lanes in parallel. Cheaper ones are placed
//! first so that a failure is known early. The order of the lanes (rust, docs, doctor, lint) is decided by the order in
//! which a stage first appears (the order of the `--plan` output).

use std::path::Path;

use super::steps::Step;
use crate::{coverage, languages, pin, pyshlex};

/// A marker for launching cargo only in a clone that has the crate (the harness repository).
const RUST_CRATE: &str = "crates/agents-harness/Cargo.toml";
/// The id of the test stage when the coverage tools are present.
const COVERAGE_STEP: &str = "rust-coverage";
/// The one line the rust stage outputs on a machine without mise (do not turn red on a machine without the tools).
const NO_MISE: &str = "echo 'mise が無いので、Rust のテストとチェックは実行していない'";
/// The location of the dependencies of the TypeScript decision tables. `bun install` of tests/package.json creates it,
/// and its postinstall makes the root's node_modules a symlink to it (because the .ts files of src/agents_harness that
/// the decision tables import look up typescript there).
const TS_DEPS: &str = "tests/node_modules";
/// The one line the bun stage outputs in a clone that has not installed the decision tables' dependencies. Installing
/// needs `bun install` and a network, so the stage does not install.
const NO_TS_DEPS: &str = "echo 'tests/node_modules が無いので、TypeScript のテストは実行していない（インストールする: cd tests && bun install）'";
/// The one line the bun stage outputs on a machine without bun.
const NO_BUN: &str = "echo 'bun が無いので、TypeScript のテストは実行していない'";

/// The form of a stage's command.
enum Cmd {
    /// A cargo command (its arguments). In a clone that has the crate, launches the cargo under mise.
    Rust(&'static str),
    /// Every Rust test (→ `crate::testrun`): under measurement by `coverage --parallel` when the coverage tools are present, by `__test-run` otherwise.
    Tests,
    /// A subcommand of this executable.
    Own(&'static str),
    /// A development subcommand of this executable. The entry point stops outside the harness repository, so it is
    /// launched only in a clone that has the crate (the same marker as the rust stage).
    Dev(&'static str),
    /// The TypeScript decision tables (bun arguments). In a clone that has installed the decision tables' dependencies,
    /// launches the bun of the declared version.
    Bun(&'static str),
}

/// One row of the table.
struct Entry {
    id: &'static str,
    cmd: Cmd,
    lane: &'static str,
    docs_only: bool,
}

const fn entry(id: &'static str, cmd: Cmd, lane: &'static str) -> Entry {
    Entry {
        id,
        cmd,
        lane,
        docs_only: false,
    }
}

const fn docs_entry(id: &'static str, cmd: Cmd) -> Entry {
    Entry {
        id,
        cmd,
        lane: "docs",
        docs_only: true,
    }
}

const TABLE: &[Entry] = &[
    // --- The Rust tests and the other stages that use cargo, in one lane so that they do not contend for cargo's
    // target lock ---
    // Every test of the workspace, several test executables at a time (→
    // docs/decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す).
    entry("rust-test", Cmd::Tests, "rust"),
    // Formatting of the Rust sources (max_width = 120 in rustfmt.toml). Fix with `mise exec -- cargo fmt`. It is placed
    // last in the lane so that a formatting difference alone does not stop the decision tables of the same lane (→
    // docs/decisions/checks.md#ハーネス自身の検査に-rust-の整形と-clippy-の工程を置く).
    entry("rust-fmt", Cmd::Rust("cargo fmt --check"), "rust"),
    // clippy. Warnings also fail (-D warnings). If warnings were not made to fail, findings would go straight into main.
    entry(
        "rust-clippy",
        Cmd::Rust("cargo clippy --all-targets --quiet -- -D warnings"),
        "rust",
    ),
    // The size of the code (a file, a function, the arguments of a function; the limits are `[size]` in
    // .config/agent-harness.toml, and the files that stay over the limit are `[size.exempt]`). It is in the rust lane because the
    // length and the arguments of a function are measured by `cargo clippy`, which would otherwise contend for cargo's target
    // lock with the stages of that lane. Without cargo it prints one line and passes. It reads the source files and is not for
    // documentation-only changes.
    entry("size", Cmd::Own("size"), "rust"),
    // --- Document checks (run even for documentation-only changes) ---
    docs_entry("docs", Cmd::Own("docs")),
    docs_entry("markup", Cmd::Own("markup")),
    // The old terms in prose, by the words of `src/agents_harness/docs/terms.md#用語`. All the words not to use are looked for here.
    docs_entry("terms", Cmd::Own("terms")),
    docs_entry("claims", Cmd::Own("claims")),
    // Names that must not be published, compared with a list outside the repository (→
    // docs/decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす). Documents hold such names, so it runs even
    // for documentation-only changes. A clone without the list passes and says that nothing was compared.
    docs_entry("private-names", Cmd::Dev("private-names")),
    // The translations of the delivered documents and the correspondence table of the original's sections. A
    // commit that fixed only the original stops stale translations, so it runs even for documentation-only changes.
    docs_entry("translations", Cmd::Dev("translations --check")),
    // The template ledger and the bundled seeds, the existence of the seeds' links, and the coverage of the seeds'
    // table of contents. Fixing or adding a heading of a delivered document breaks or leaves out the
    // seeds' table of contents, so it runs even for documentation-only changes.
    docs_entry("template-ledger", Cmd::Dev("template-ledger --check")),
    // The Issue-number references in the tracked files. The references have been replaced by the decision records, so
    // this stage stops on even one new reference (→ docs/development.md#決定の記録の保存先と-1-件の形式).
    docs_entry("issue-refs", Cmd::Dev("issue-refs")),
    // The copies of the subcommand descriptions in the comments of the dispatcher against the `-h` output (→
    // docs/decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す).
    docs_entry("help-comments", Cmd::Dev("help-comments")),
    // Japanese text in the code comments of the tracked files. Code comments are written in English only
    // (→ docs/development.md#コードのコメントは英語だけで書く).
    docs_entry("comment-language", Cmd::Dev("comment-language")),
    // The command reference that people read as a list (docs/commands.md#コマンドリファレンス) against the `-h` output (→
    // docs/decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める).
    docs_entry("commands-doc", Cmd::Dev("commands-doc")),
    // The command forms in the role texts and the skills against the `-h` output (→
    // docs/decisions/docs-checks.md#役割文と-skill-に書いたコマンドの形は--h-の出力と照らし食い違いは-command-forms-が止める).
    docs_entry("command-forms", Cmd::Dev("command-forms")),
    // The lines of docs/doctor.md#項目ごとの内容と詳細 that say what each cell checks, against the conditions that the
    // items declare (→ docs/decisions/doctor.md#doctor-の条件は項目ごとの宣言を-1-つの元にして実行時の文と文書を作る).
    docs_entry("doctor-doc", Cmd::Dev("doctor-doc")),
    // --- Doctor ---
    // `--local`: the observation of the latest run on GitHub (network, and the result of a run that this commit may be
    // fixing) is not taken before a commit.
    entry("doctor", Cmd::Own("doctor --local"), "doctor"),
    // --- Linters decided by extension (→ src/agents_harness/docs/languages.md#拡張子ごとの-linter) ---
    // If the tools are missing, it outputs the command to install them and ends with 0, so on a machine without the
    // tools installed, this stage does not stop a commit.
    entry("lint", Cmd::Own("lint"), "lint"),
    // Whether the bundled TypeScript can be read as syntax. The root of the harness repository has no package.json, so
    // neither typecheck nor lint runs in this clone, and even if the syntax is broken, nobody notices until a derived
    // repository runs bun install. If bun is missing, it outputs one line and ends with 0.
    entry("ts-syntax", Cmd::Own("ts-syntax"), "lint"),
    // The decision tables of the TypeScript checkers (*.test.ts under tests/). Since the checkers were moved into
    // src/, they failed to load and were not run anywhere. In a clone that has not installed the dependencies
    // (tests/node_modules), it outputs one line and ends with 0. The location of
    // the arguments is stated explicitly (`bun test` with no arguments also picks up places outside the location, and a
    // specification with 0 matches fails with exit 1) (→
    // docs/decisions/languages.md#typescript-の判定表は-tests-に置き-ts-unit-の工程で回す).
    entry("ts-unit", Cmd::Bun("test ./tests"), "lint"),
];

/// Whether the single measured stage can replace the Rust test stages here: the language's coverage is on and its tools are
/// present (→ src/agents_harness/docs/code-checks.md#カバレッジのツールと実行). The test stages run again when the tools are
/// absent, so a machine that cannot measure still runs every test.
fn coverage_ready(root: &Path) -> bool {
    languages::coverage::active(root)
        .into_iter()
        .any(|spec| spec.name == "rust" && coverage::measure::missing(root, spec).is_empty())
}

/// A stage of the harness's own checks. A stage of a subcommand launches the executable that is running now.
pub fn steps(root: &Path) -> Vec<Step> {
    let exe = pin::exe::current_exe()
        .or_else(|| std::env::current_exe().ok())
        .map_or_else(|| "harness".to_string(), |path| path.to_string_lossy().into_owned());
    let (bun, _) = languages::tools::resolve(root, "bun");
    let mise = pin::mise::find_mise();
    let coverage = mise.is_some() && coverage_ready(root);
    render(
        &exe,
        mise.as_deref(),
        Some(bun.as_str()).filter(|bun| !bun.is_empty()),
        coverage,
    )
}

/// Turns the table into stages (`exe` is the executable that the subcommand stages launch, `mise` is the mise that the
/// rust stage launches, `bun` is the bun that the bun stage launches, and `coverage` makes the test stage the
/// `rust-coverage` stage, which runs the tests under measurement and judges the changed lines).
///
/// The `rust-coverage` stage is started with the git variables (`git_env`): it reads `git diff --cached`, which must name
/// the index of the commit being made. It drops them itself for the run it starts.
fn render(exe: &str, mise: Option<&Path>, bun: Option<&str>, coverage: bool) -> Vec<Step> {
    let own = pyshlex::quote(exe);
    let rust = |cmd: &str| match mise {
        Some(mise) => format!(
            "[ ! -f {RUST_CRATE} ] || {} exec -- {cmd}",
            pyshlex::quote(&mise.to_string_lossy())
        ),
        None => NO_MISE.to_string(),
    };
    let bun = |cmd: &str| match bun {
        Some(bun) => format!(
            "if [ -d {TS_DEPS} ]; then {} {cmd}; else {NO_TS_DEPS}; fi",
            pyshlex::quote(bun)
        ),
        None => NO_BUN.to_string(),
    };
    TABLE
        .iter()
        .map(|entry| {
            let measured = coverage && matches!(entry.cmd, Cmd::Tests);
            Step {
                id: if measured { COVERAGE_STEP } else { entry.id }.to_string(),
                cmd: match entry.cmd {
                    Cmd::Rust(cmd) => rust(cmd),
                    Cmd::Tests if measured => format!("[ ! -f {RUST_CRATE} ] || {own} coverage --always --parallel"),
                    Cmd::Tests => rust(&format!("{own} __test-run")),
                    Cmd::Own(name) => format!("{own} {name}"),
                    Cmd::Dev(name) => format!("[ ! -f {RUST_CRATE} ] || {own} {name}"),
                    Cmd::Bun(cmd) => bun(cmd),
                },
                lane: entry.lane.to_string(),
                docs_only: entry.docs_only,
                git_env: measured,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "/opt/x y/harness";

    fn rows(mise: Option<&Path>) -> Vec<Step> {
        render(EXE, mise, None, false)
    }

    fn find<'a>(steps: &'a [Step], id: &str) -> &'a Step {
        steps
            .iter()
            .find(|step| step.id == id)
            .unwrap_or_else(|| panic!("no step {id}"))
    }

    #[test]
    fn ids_are_unique_and_lanes_keep_their_order() {
        let steps = rows(None);
        let mut ids: Vec<&str> = steps.iter().map(|step| step.id.as_str()).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "duplicate step ids");
        let mut lanes: Vec<&str> = Vec::new();
        for step in &steps {
            if lanes.last() != Some(&step.lane.as_str()) {
                assert!(
                    !lanes.contains(&step.lane.as_str()),
                    "lane {} is not contiguous",
                    step.lane
                );
                lanes.push(&step.lane);
            }
        }
        assert_eq!(lanes, ["rust", "docs", "doctor", "lint"]);
        // Only the 9 stages of the docs lane run for a documentation-only change.
        let docs_only: Vec<&str> = steps
            .iter()
            .filter(|step| step.docs_only)
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(
            docs_only,
            [
                "docs",
                "markup",
                "terms",
                "claims",
                "private-names",
                "translations",
                "template-ledger",
                "issue-refs",
                "help-comments",
                "comment-language",
                "commands-doc",
                "command-forms",
                "doctor-doc"
            ]
        );
        assert!(steps.iter().all(|step| !step.git_env));
    }

    #[test]
    fn the_coverage_tools_change_the_test_stage_and_only_it() {
        let mise = Some(Path::new("/home/a b/.local/bin/mise"));
        let plain = render(EXE, mise, None, false);
        let measured = render(EXE, mise, None, true);
        let test = find(&plain, "rust-test");
        assert_eq!(
            test.cmd,
            format!(
                "[ ! -f crates/agents-harness/Cargo.toml ] || '/home/a b/.local/bin/mise' exec -- '{EXE}' __test-run"
            )
        );
        assert!(!test.git_env && !test.docs_only);
        let coverage = find(&measured, COVERAGE_STEP);
        assert_eq!(
            coverage.cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' coverage --always --parallel")
        );
        // It reads the index of the commit being made, so it is the one stage started with the git variables; and it runs for
        // a documentation-only change no more than the plain test stage does.
        assert!(coverage.git_env && !coverage.docs_only);
        assert_eq!(measured.iter().filter(|step| step.git_env).count(), 1);
        // Everything else is the same, in the same place.
        let others = |steps: &[Step]| {
            steps
                .iter()
                .skip(1)
                .map(|step| (step.id.clone(), step.cmd.clone(), step.docs_only, step.git_env))
                .collect::<Vec<_>>()
        };
        assert_eq!(others(&plain), others(&measured));
        let rust: Vec<&str> = measured
            .iter()
            .filter(|step| step.lane == "rust")
            .map(|step| step.id.as_str())
            .collect();
        assert_eq!(rust, [COVERAGE_STEP, "rust-fmt", "rust-clippy", "size"]);
    }

    #[test]
    fn own_subcommands_run_this_executable() {
        let steps = rows(None);
        for id in ["docs", "markup", "terms", "claims", "lint", "ts-syntax", "size"] {
            assert_eq!(find(&steps, id).cmd, format!("'{EXE}' {id}"));
        }
        // doctor is started with `--local`: a commit does not wait for the network, and does not stop on the result of
        // a GitHub run that the commit itself would fix.
        assert_eq!(find(&steps, "doctor").cmd, format!("'{EXE}' doctor --local"));
        // There is no stage that launches Python (all the stages run even on a machine without the development
        // environment).
        let some_mise = rows(Some(Path::new("/usr/bin/mise")));
        assert!(
            steps
                .iter()
                .chain(&some_mise)
                .all(|step| !step.cmd.contains("python") && !step.cmd.contains(".venv")),
            "there is a step that starts Python"
        );
        assert_eq!(
            find(&steps, "private-names").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' private-names")
        );
        // A development subcommand is launched only in a clone that has the crate (because the entry point stops in
        // other clones).
        assert_eq!(
            find(&steps, "translations").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' translations --check")
        );
        assert_eq!(
            find(&steps, "template-ledger").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' template-ledger --check")
        );
        assert_eq!(
            find(&steps, "issue-refs").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' issue-refs")
        );
        assert_eq!(
            find(&steps, "help-comments").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' help-comments")
        );
        assert_eq!(
            find(&steps, "commands-doc").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' commands-doc")
        );
        assert_eq!(
            find(&steps, "command-forms").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' command-forms")
        );
        assert_eq!(
            find(&steps, "doctor-doc").cmd,
            format!("[ ! -f crates/agents-harness/Cargo.toml ] || '{EXE}' doctor-doc")
        );
    }

    #[test]
    fn rust_steps_follow_mise() {
        let steps = rows(Some(Path::new("/home/a b/.local/bin/mise")));
        assert_eq!(
            find(&steps, "rust-fmt").cmd,
            "[ ! -f crates/agents-harness/Cargo.toml ] || '/home/a b/.local/bin/mise' exec -- cargo fmt --check"
        );
        // On a machine without mise, it outputs one line saying it was not run and exits with 0.
        let steps = rows(None);
        // The size stage is a subcommand of this executable, which finds mise itself.
        for step in steps.iter().filter(|step| step.lane == "rust" && step.id != "size") {
            assert_eq!(step.cmd, NO_MISE, "{}", step.id);
        }
    }

    #[test]
    fn bun_steps_need_the_test_dependencies() {
        let steps = render(EXE, None, Some("/home/a b/.local/bin/bun"), false);
        assert_eq!(
            find(&steps, "ts-unit").cmd,
            format!(
                "if [ -d tests/node_modules ]; then '/home/a b/.local/bin/bun' test ./tests; else {NO_TS_DEPS}; fi"
            )
        );
        // On a machine without bun, it outputs one line saying it was not run and exits with 0.
        assert_eq!(find(&rows(None), "ts-unit").cmd, NO_BUN);
    }
}
