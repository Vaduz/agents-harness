//! Decision table for harness-only
//! (→ docs/decisions/devtools.md#開発用の下位コマンドはハーネスのリポジトリでだけ回す).
//!
//! Checks, with pairs of failing and passing examples, that harness-only rejects a clone that was broken after only
//! installing the executable and running init
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//! The list of delivered files is bundled in the executable, so a sh placed in `--package-dir` that "launches the
//! built binary and, after init, deletes one kind of delivered item" creates the breakage.
//!
//! - Passing example: an executable with no changes.
//! - Failing examples: an executable that deletes one kind of delivered item at a time (git hook, role prompt,
//!   document, skill, Codex wiring, tool declaration, Node fragment), and an executable that returns 3 immediately.
//!   Check that each fails with the name of the deleted kind as the reason.
//! - Failing examples (→ docs/decisions/doctor.md#派生の-clone-の確認は固定したバージョンの-bootstrap-を通して行う): an executable whose check hook returns 0 without running anything (a commit that should
//!   be stopped is not stopped), and an executable that replaces the bootstrap delivered after init with one that "does
//!   nothing and returns 0" (this confirms that check and doctor are launched from the bootstrap; if the executable at
//!   the install location were launched directly, this example would pass).
//! - When mise is absent, print 1 line and finish with 0.
//! - In every case, leave no temporary directory that was used (point TMPDIR to an empty directory and check that it is
//!   empty after finishing).
//!
//! On a machine without mise, the examples that need mise are not run; print that they were not run, and pass.

mod common;

use std::path::Path;
use std::process::Output;

use common::repo_run::{in_parallel, package_dir, run_at_repo_root};
use common::{Scratch, find_mise, text};

/// (destination to delete, words expected in the reason when it fails)
const REMOVALS: [(&str, &str); 7] = [
    (
        ".agents/harness/githooks",
        "core.hooksPath がフックの無いディレクトリを指している",
    ),
    (".agents/harness/prompts", "役割プロンプト"),
    (".agents/harness/docs", "ハーネスの文書"),
    (".agents/skills/tmp-workspace", "skill tmp-workspace"),
    (".agents/hooks.json", "Codex のフックの設定"),
    (".config/mise/conf.d/harness-tools.toml", "ツールの宣言"),
    (".agents/harness/package.fragment.json", "Node の断片"),
];

/// Launches harness-only at the root of this repository. Returns (result, what remained in the root of the temporary
/// directory after it finished).
fn harness_only(scratch: &Scratch, args: &[&str], path: Option<&str>) -> (Output, Vec<String>) {
    run_at_repo_root(scratch, "harness-only", args, |command| {
        if let Some(path) = path {
            command.env("PATH", path).env("HOME", &scratch.path);
        }
    })
}

/// A sh that, after init, deletes the destination `rel` and passes everything else to the built binary.
fn removing(rel: &str) -> String {
    format!(
        "if [ \"$1\" = init ]; then \"$real\" \"$@\" || exit $?; rm -rf \"{rel}\"; exit 0; fi\nexec \"$real\" \"$@\"\n"
    )
}

fn dir_arg(dir: &Path) -> String {
    dir.display().to_string()
}

// The behavior on a machine without mise is checked on every machine (PATH is /usr/bin:/bin, and HOME is a temporary
// directory).
#[test]
fn without_mise_says_so_and_passes() {
    if ["/usr/bin/mise", "/bin/mise", "/usr/local/bin/mise"]
        .iter()
        .any(|path| Path::new(path).exists())
    {
        eprintln!("mise is in /usr/bin or a similar directory, so this example cannot be built");
        return;
    }
    let scratch = Scratch::new("harness-only-nomise");
    let (done, left) = harness_only(&scratch, &[], Some("/usr/bin:/bin"));
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert!(text(&done.stdout).contains("mise が無いので実行しない"));
    assert!(left.is_empty(), "a temporary directory was left behind: {left:?}");
}

/// What one launch of harness-only returned: the exit code, the standard output, and what remained in the temporary directory.
struct Ran {
    code: Option<i32>,
    out: String,
    left: Vec<String>,
}

/// Launches harness-only once in a `Scratch` of its own. `package` is the (directory name, body of the sh) placed in
/// `--package-dir`, or `None` for the built binary.
fn launch(package: Option<&(String, String)>) -> Ran {
    let scratch = Scratch::new("harness-only");
    let (done, left) = match package {
        None => harness_only(&scratch, &[], None),
        Some((name, body)) => {
            let dir = package_dir(&scratch, name, body);
            harness_only(&scratch, &["--package-dir", &dir_arg(&dir)], None)
        }
    };
    Ran {
        code: done.status.code(),
        out: text(&done.stdout),
        left,
    }
}

#[test]
fn plain_binary_passes_and_broken_ones_fail() {
    if find_mise().is_none() {
        eprintln!("no mise, so the harness-only set is not run");
        return;
    }
    // Every example builds its own clone and shares nothing with the others, so they are launched at the same time. The
    // order is: the passing example, one kind of deletion at a time, an executable that returns 3 immediately, a check
    // hook that runs nothing, and a bootstrap that does nothing.
    let mut packages: Vec<Option<(String, String)>> = vec![None];
    for (index, (rel, _)) in REMOVALS.iter().enumerate() {
        packages.push(Some((format!("without-{index}"), removing(rel))));
    }
    packages.push(Some(("broken-entry".to_string(), "exit 3\n".to_string())));
    packages.push(Some((
        "idle-check".to_string(),
        "if [ \"$1 $2\" = \"check hook\" ]; then exit 0; fi\nexec \"$real\" \"$@\"\n".to_string(),
    )));
    packages.push(Some((
        "idle-bootstrap".to_string(),
        "if [ \"$1\" = init ]; then \"$real\" \"$@\" || exit $?; printf '#!/bin/sh\\nexit 0\\n' > .agents/harness/bin/bootstrap; exit 0; fi\nexec \"$real\" \"$@\"\n".to_string(),
    )));
    let mut ran = in_parallel(&packages, |package| launch(package.as_ref())).into_iter();
    // Passing example: an executable with no changes (the built binary).
    let plain = ran.next().unwrap();
    assert_eq!(plain.code, Some(0), "{}", plain.out);
    assert!(
        plain.out.contains("harness-only: 成功") && plain.out.contains("失敗するはずの commit が止まった"),
        "{}",
        plain.out
    );
    assert!(
        plain.left.is_empty(),
        "a temporary directory was left behind: {:?}",
        plain.left
    );
    // Failing example: delete one kind of delivered item at a time.
    let mut failures = Vec::new();
    for (rel, word) in &REMOVALS {
        let Ran { code, out, left } = ran.next().unwrap();
        if code != Some(1) || !out.contains(word) || !left.is_empty() {
            failures.push(format!(
                "an executable with {rel} removed does not fail with {word} as the reason: {code:?} {out} {left:?}"
            ));
        }
    }
    // Failing example: an executable that returns 3 immediately.
    let Ran { code, out, left } = ran.next().unwrap();
    if code != Some(1) || !out.contains("harness-only: 失敗") || !left.is_empty() {
        failures.push(format!(
            "an executable that returns 3 immediately does not fail: {code:?} {out}"
        ));
    }
    // Failing example: the check hook returns 0 without running anything (the git hook launches it through the
    // bootstrap, so a commit that adds a step that always fails passes).
    let Ran { code, out, left } = ran.next().unwrap();
    if code != Some(1) || !out.contains("失敗するはずの commit が止まらなかった") || !left.is_empty() {
        failures.push(format!(
            "an executable whose check hook runs nothing does not fail with the commit that should be stopped as the reason: {code:?} {out}"
        ));
    }
    // Failing example: replace the bootstrap delivered after init with one that "does nothing and returns 0" (the
    // executable at the install location is not modified).
    let Ran { code, out, left } = ran.next().unwrap();
    if code != Some(1) || !out.contains("失敗するはずの commit が止まらなかった") || !left.is_empty() {
        failures.push(format!(
            "an executable with bootstrap replaced by one that does nothing does not fail: {code:?} {out}"
        ));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
