//! Decision table for check-derived
//! (→ docs/decisions/devtools.md#開発用の下位コマンドはハーネスのリポジトリでだけ回す).
//!
//! check-derived builds the first run of a derived repository and runs its three stages, with bun and the network for
//! `bun install`. The examples here give a sh named `bun` as the one mise resolves (and another one, which always fails, on
//! PATH), so that the stages run without the network: `bun install` and `bun run <script>` answer with an exit code the
//! example chooses. The bun that really installs and
//! runs the scripts is run by hand (→ src/agents_harness/harness-features.toml, the entry check-derived).
//!
//! - Passing examples: a bun that succeeds except on the two `.tsx` probes that must fail, with the language of the built clone ja (the default) and en.
//! - Failing examples: a bun that always succeeds (the `.tsx` probes that must fail pass), a bun whose `install` fails (only the stage (b) fails), an executable that deletes the delivered
//!   git hooks after init (the stage (a) fails), and an executable that fails at init (the clone cannot be built).
//! - Usage error: an argument it does not know.
//! - In every case, leave no temporary directory that was used (point TMPDIR to an empty directory and check that it is
//!   empty after finishing).
//!
//! On a machine without mise, the examples are not run; print that they were not run, and pass.

mod common;

use std::path::Path;
use std::process::Output;

use common::repo_run::{in_parallel, package_dir, run_at_repo_root};
use common::{Scratch, fake_bin, find_mise, text};

/// Launches check-derived at the root of this repository with a `bun` (a sh whose body is `bun_body`) that only mise
/// knows: a `mise` at the head of PATH answers `which bun` with it and hands every other call to the real mise. The `bun`
/// on PATH is another one, which fails whatever it is asked, so a case passes its stage only if mise's was the one used.
/// Returns (result, what remained in the root of the temporary directory after it finished).
fn check_derived(scratch: &Scratch, args: &[&str], bun_body: &str) -> (Output, Vec<String>) {
    let mise = find_mise().expect("the caller has found mise");
    let bun = fake_bin(&scratch.path.join("bun-of-mise"), "bun", bun_body);
    let bin = scratch.path.join("bin");
    fake_bin(&bin, "bun", "echo 'the bun on PATH was started' >&2\nexit 99");
    fake_bin(
        &bin,
        "mise",
        &format!(
            "if [ \"$1 $2\" = 'which bun' ]; then echo '{}'; exit 0; fi\nexec '{}' \"$@\"",
            bun.display(),
            mise.display()
        ),
    );
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default());
    run_at_repo_root(scratch, "check-derived", args, |command| {
        // A NODE_PATH of the machine that holds typescript gets the checkers past the gate, and the fake bun answers nothing to them. The derived repository of the examples has no typescript.
        command.env("PATH", path).env_remove("NODE_PATH");
    })
}

/// A bun that answers the two `.tsx` probes that must fail as the seeded tsc and eslint do, and succeeds otherwise.
const SEEDED_BUN: &str = r#"probe='<layer-a>/probe.tsx'
if [ "$1 $2" = "run typecheck" ] && grep -qs 'string = 1;' "$probe"; then echo 'error TS2322'; exit 2; fi
if [ "$1 $2" = "run lint" ] && grep -qs "from '\.\./" "$probe"; then echo 'no-restricted-imports'; exit 1; fi
exit 0"#;

fn dir_arg(dir: &Path) -> String {
    dir.display().to_string()
}

#[test]
fn a_bun_that_succeeds_passes_in_each_language() {
    if find_mise().is_none() {
        eprintln!("no mise, so the check-derived set is not run");
        return;
    }
    // The two languages build separate clones and share nothing, so they are launched at the same time.
    let runs: [(Vec<&str>, &str); 2] = [(vec![], "ja"), (vec!["--language", "en"], "en")];
    let ran = in_parallel(&runs, |(args, _)| {
        let scratch = Scratch::new("check-derived-pass");
        let (done, left) = check_derived(&scratch, args, SEEDED_BUN);
        (done.status.code(), text(&done.stdout), left)
    });
    for ((_, language), (code, out, left)) in runs.iter().zip(ran) {
        assert_eq!(code, Some(0), "{language}: {out}");
        assert!(
            out.starts_with(&format!("check-derived --language {language}: 成功（")),
            "{language}: {out}"
        );
        for stage in [
            "(a) ハーネス 成功",
            "(c) .agents/* を無視する派生リポジトリの形 成功",
            "(b) Node の初回 成功",
        ] {
            assert!(out.contains(stage), "{language}: {stage} is missing: {out}");
        }
        assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
    }
}

#[test]
fn a_bun_that_fails_to_install_fails_only_the_node_stage() {
    if find_mise().is_none() {
        eprintln!("no mise, so the check-derived set is not run");
        return;
    }
    // The two bun scripts build separate clones and share nothing, so they are launched at the same time.
    let buns = [
        "if [ \"$1\" = install ]; then echo no network >&2; exit 7; fi\nexit 0",
        // Failing example: a bun whose script fails.
        "if [ \"$1\" = run ]; then exit 5; fi\nexit 0",
        // Failing example: a bun whose typecheck and lint see nothing, as with a seed that leaves `.tsx` out.
        "exit 0",
    ];
    let mut ran = in_parallel(&buns, |bun| {
        let scratch = Scratch::new("check-derived-bun");
        let (done, left) = check_derived(&scratch, &[], bun);
        (done.status.code(), text(&done.stdout), left)
    })
    .into_iter();
    let (code, out, left) = ran.next().unwrap();
    assert_eq!(code, Some(1), "{out}");
    for wanted in [
        "(a) ハーネス 成功",
        "(c) .agents/* を無視する派生リポジトリの形 成功",
        "(b) Node の初回 失敗",
        "bun install が 7 で終わった",
    ] {
        assert!(out.contains(wanted), "{wanted} is missing: {out}");
    }
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
    let (code, out, left) = ran.next().unwrap();
    assert_eq!(code, Some(1), "{out}");
    assert!(
        out.contains("(b) Node の初回 失敗") && out.contains("bun run lint が 5 で終わった"),
        "{out}"
    );
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
    let (code, out, left) = ran.next().unwrap();
    assert_eq!(code, Some(1), "{out}");
    for wanted in [
        "型の誤りがある .tsx: 失敗するはずが成功した",
        "層の規則に反する .tsx: 失敗するはずが成功した",
    ] {
        assert!(out.contains(wanted), "{wanted} is missing: {out}");
    }
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
}

#[test]
fn broken_executables_fail_at_the_stage_they_break() {
    if find_mise().is_none() {
        eprintln!("no mise, so the check-derived set is not run");
        return;
    }
    // The two executables build separate clones and share nothing, so they are launched at the same time.
    let packages = [
        // Failing example: delete the delivered git hooks after init (the stage (a) sees that the delivered files are
        // missing).
        (
            "without-githooks",
            "if [ \"$1\" = init ]; then \"$real\" \"$@\" || exit $?; rm -rf .agents/harness/githooks; exit 0; fi\nexec \"$real\" \"$@\"\n",
        ),
        // Failing example: an executable that returns 3 at once cannot build the clone.
        ("broken-entry", "exit 3\n"),
    ];
    let mut ran = in_parallel(&packages, |(name, body)| {
        let scratch = Scratch::new("check-derived-broken");
        let dir = package_dir(&scratch, name, body);
        let (done, left) = check_derived(&scratch, &["--package-dir", &dir_arg(&dir)], "exit 0");
        (done.status.code(), text(&done.stdout), left)
    })
    .into_iter();
    let (code, out, left) = ran.next().unwrap();
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("(a) ハーネス 失敗"), "{out}");
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
    let (code, out, left) = ran.next().unwrap();
    assert_eq!(code, Some(1), "{out}");
    assert!(out.contains("--- clone を作れなかった ---"), "{out}");
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
}

#[test]
fn an_unknown_argument_is_a_usage_error() {
    let scratch = Scratch::new("check-derived-usage");
    let (done, left) = check_derived(&scratch, &["--no-such"], "exit 0");
    let err = text(&done.stderr);
    assert_eq!(done.status.code(), Some(2), "{err}");
    assert!(err.contains("知らない引数: --no-such"), "{err}");
    assert!(left.is_empty(), "left a temporary directory behind: {left:?}");
}
