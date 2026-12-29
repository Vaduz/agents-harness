//! Decision table for release-check.
//!
//! In a temporary directory it builds a bare repository (a stand-in for origin) and a clone, places only the crate's
//! Cargo.toml in the clone, and launches release-check of the built binary. It does not use the network. It holds
//! failing examples and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{Scratch, bare_path, git, run_isolated, text};

const CARGO_REL: &str = "crates/agents-harness/Cargo.toml";
const WHO: [&str; 4] = [
    "-c",
    "user.email=release-check@example.invalid",
    "-c",
    "user.name=release-check",
];

/// Launches git with a fixed author, without reading the user's git settings.
fn g(root: &Path, args: &[&str]) {
    let mut all: Vec<&str> = WHO.to_vec();
    all.extend_from_slice(args);
    git(root, &all);
}

/// How the clone is built.
struct Fixture {
    cargo: &'static str,
    tags: &'static [&'static str],
    name: &'static str,
}

const BASE: Fixture = Fixture {
    cargo: "0.2.0",
    tags: &["v0.1.0"],
    name: "agents-harness",
};

/// origin (bare) and a clone to which main was pushed (`<scratch>/work`). `tags` are created as annotated tags and sent
/// to origin.
fn fixture(scratch: &Scratch, shape: &Fixture) -> PathBuf {
    let origin = scratch.path.join("origin.git");
    let work = scratch.path.join("work");
    g(
        &scratch.path,
        &["init", "-q", "--bare", "-b", "main", &origin.display().to_string()],
    );
    g(
        &scratch.path,
        &["init", "-q", "-b", "main", &work.display().to_string()],
    );
    fs::create_dir_all(work.join(CARGO_REL).parent().unwrap()).unwrap();
    fs::write(
        work.join(CARGO_REL),
        format!("[package]\nname = \"{}\"\nversion = \"{}\"\n", shape.name, shape.cargo),
    )
    .unwrap();
    g(&work, &["add", "--", CARGO_REL]);
    g(&work, &["commit", "-q", "-m", "base", "--", CARGO_REL]);
    g(&work, &["remote", "add", "origin", &origin.display().to_string()]);
    g(&work, &["push", "-q", "origin", "main"]);
    for tag in shape.tags {
        g(&work, &["tag", "-a", tag, "-m", tag]);
        g(&work, &["push", "-q", "origin", tag]);
    }
    work
}

fn commit_file(work: &Path, rel: &str, push: bool) {
    fs::write(work.join(rel), format!("{rel}\n")).unwrap();
    g(work, &["add", "--", rel]);
    g(work, &["commit", "-q", "-m", rel, "--", rel]);
    if push {
        g(work, &["push", "-q", "origin", "main"]);
    }
}

// --- Modifications to the clone (applied after the fixture) ---

fn nothing(_work: &Path) {}

fn local_tag(work: &Path) {
    g(work, &["tag", "-a", "v0.2.0", "-m", "v0.2.0"]);
}

fn remote_tag_only(work: &Path) {
    g(work, &["tag", "-a", "v0.2.0", "-m", "v0.2.0"]);
    g(work, &["push", "-q", "origin", "v0.2.0"]);
    g(work, &["tag", "-d", "v0.2.0"]);
}

fn edit_tracked(work: &Path) {
    let path = work.join(CARGO_REL);
    let body = fs::read_to_string(&path).unwrap();
    fs::write(path, format!("{body}# 手を入れた\n")).unwrap();
}

fn add_untracked(work: &Path) {
    fs::write(work.join("scratch.txt"), "x\n").unwrap();
}

fn hide_untracked(work: &Path) {
    g(work, &["config", "status.showUntrackedFiles", "no"]);
}

fn add_hidden_untracked(work: &Path) {
    hide_untracked(work);
    add_untracked(work);
}

fn unpushed_commit(work: &Path) {
    commit_file(work, "unpushed.txt", false);
}

/// Advances main from another clone, and does not fetch in this clone.
fn origin_ahead(work: &Path) {
    let base = work.parent().unwrap();
    let other = base.join("other");
    g(
        base,
        &[
            "clone",
            "-q",
            &base.join("origin.git").display().to_string(),
            &other.display().to_string(),
        ],
    );
    commit_file(&other, "ahead.txt", true);
}

/// Advances main by one and pushes, then returns HEAD to the previous one (an ancestor of main).
fn behind_main(work: &Path) {
    commit_file(work, "next.txt", true);
    g(work, &["checkout", "-q", "--detach", "HEAD~1"]);
}

/// Creates a maintenance branch (release/v0.4) from main, advances it by one, and sends it to origin. HEAD is not an
/// ancestor of main.
fn maintenance_branch(work: &Path) {
    g(work, &["checkout", "-q", "-b", "release/v0.4"]);
    commit_file(work, "fix.txt", false);
    g(work, &["push", "-q", "origin", "release/v0.4"]);
}

fn unreachable_origin(work: &Path) {
    let missing = work.parent().unwrap().join("missing.git");
    g(work, &["remote", "set-url", "origin", &missing.display().to_string()]);
}

/// Launches release-check inside the clone (the PATH location and HOME are placed outside the clone. Placed inside, the
/// working tree would not be clean).
fn release_check(scratch: &Scratch, work: &Path, args: &[&str]) -> std::process::Output {
    let mut argv = vec!["release-check"];
    argv.extend_from_slice(args);
    let env = [
        ("PATH", bare_path(&scratch.path)),
        ("HOME", scratch.path.display().to_string()),
    ];
    run_isolated(work, &argv, &env)
}

type Case = (
    &'static str,
    Fixture,
    fn(&Path),
    &'static [&'static str],
    i32,
    &'static [&'static str],
);

/// (description, how the clone is built, modification, arguments of release-check, expected exit code, strings that must
/// be in the output). Version matching is against Cargo.toml only.
fn cases() -> Vec<Case> {
    vec![
        (
            "a matching clone exits 0",
            BASE,
            nothing,
            &["v0.2.0"],
            0,
            &[
                "を作ってよい",
                "✓ HEAD の crates/agents-harness/Cargo.toml の version: 0.2.0",
                "✓ ほかの v の形の tag の最新: v0.1.0",
            ],
        ),
        (
            "a clone without tags also exits 0",
            Fixture { tags: &[], ..BASE },
            nothing,
            &["v0.2.0"],
            0,
            &["を作ってよい", "✓ ほかの v の形の tag: 無い"],
        ),
        (
            "the version of Cargo.toml differs: exits 1",
            Fixture { cargo: "0.3.0", ..BASE },
            nothing,
            &["v0.2.0"],
            1,
            &[
                "✗ HEAD の crates/agents-harness/Cargo.toml の version: 0.3.0（名前のバージョン 0.2.0 と違う）",
                "は作れない（失敗した項目 1 件）",
            ],
        ),
        (
            "the tag exists locally: exits 1",
            BASE,
            local_tag,
            &["v0.2.0"],
            1,
            &["✗ ローカルの tag: 既にある", "✓ origin の tag: 無い"],
        ),
        (
            "the tag exists only on origin: exits 1",
            BASE,
            remote_tag_only,
            &["v0.2.0"],
            1,
            &["✓ ローカルの tag: 無い", "✗ origin の tag: 既にある"],
        ),
        (
            "the name of a measurement tag exits 1",
            BASE,
            nothing,
            &["probe-22-3"],
            1,
            &["✗ 名前の形: probe-22-3"],
        ),
        (
            "a name with a missing field exits 1",
            BASE,
            nothing,
            &["v0.2"],
            1,
            &["✗ 名前の形: v0.2"],
        ),
        (
            "a name with a leading 0 exits 1",
            BASE,
            nothing,
            &["v01.2.0"],
            1,
            &["✗ 名前の形: v01.2.0"],
        ),
        (
            "a version older than an existing tag exits 1",
            Fixture {
                tags: &["v0.3.0"],
                ..BASE
            },
            nothing,
            &["v0.2.0"],
            1,
            &["✗ ほかの v の形の tag の最新: v0.3.0（v0.2.0 はそれより新しくない）"],
        ),
        // A prerelease tag. Cargo.toml is aligned in the semver form with the v removed from the
        // name.
        (
            "an rc name with a matching version exits 0",
            Fixture {
                cargo: "1.0.0-rc.1",
                ..BASE
            },
            nothing,
            &["v1.0.0-rc.1"],
            0,
            &[
                "✓ 名前の形: v1.0.0-rc.1",
                "✓ HEAD の crates/agents-harness/Cargo.toml の version: 1.0.0-rc.1",
                "を作ってよい",
            ],
        ),
        (
            "an rc name that Cargo.toml does not match exits 1",
            Fixture { cargo: "1.0.0", ..BASE },
            nothing,
            &["v1.0.0-rc.1"],
            1,
            &["✗ HEAD の crates/agents-harness/Cargo.toml の version: 1.0.0（名前のバージョン 1.0.0-rc.1 と違う）"],
        ),
        (
            "an rc name with Cargo.toml in PEP 440 form exits 1",
            Fixture {
                cargo: "1.0.0rc1",
                ..BASE
            },
            nothing,
            &["v1.0.0-rc.1"],
            1,
            &["✗ HEAD の crates/agents-harness/Cargo.toml の version: 1.0.0rc1（名前のバージョン 1.0.0-rc.1 と違う）"],
        ),
        // Identifiers other than rc.N, alpha.N and beta.N also pass if Cargo.toml matches.
        (
            "an identifier that is not in the rc.N form also exits 0 if Cargo.toml matches",
            Fixture {
                cargo: "1.0.0-foo",
                ..BASE
            },
            nothing,
            &["v1.0.0-foo"],
            0,
            &[
                "✓ 名前の形: v1.0.0-foo",
                "✓ HEAD の crates/agents-harness/Cargo.toml の version: 1.0.0-foo",
                "を作ってよい",
            ],
        ),
        (
            "a name with a leading 0 in the number of the identifier exits 1",
            BASE,
            nothing,
            &["v1.0.0-rc.01"],
            1,
            &["✗ 名前の形: v1.0.0-rc.01"],
        ),
        (
            "the release version after an rc is newer",
            Fixture {
                cargo: "1.0.0",
                tags: &["v0.4.0", "v1.0.0-rc.1"],
                ..BASE
            },
            nothing,
            &["v1.0.0"],
            0,
            &["✓ ほかの v の形の tag の最新: v1.0.0-rc.1", "を作ってよい"],
        ),
        (
            "an rc after the release version is not newer",
            Fixture {
                cargo: "1.0.0-rc.2",
                tags: &["v1.0.0"],
                ..BASE
            },
            nothing,
            &["v1.0.0-rc.2"],
            1,
            &["✗ ほかの v の形の tag の最新: v1.0.0（v1.0.0-rc.2 はそれより新しくない）"],
        ),
        (
            "a clone with a changed tracked file exits 1",
            BASE,
            edit_tracked,
            &["v0.2.0"],
            1,
            &["✗ ワーキングツリー: clean でない（1 件"],
        ),
        (
            "a clone with an added untracked file exits 1",
            BASE,
            add_untracked,
            &["v0.2.0"],
            1,
            &["✗ ワーキングツリー: clean でない（1 件"],
        ),
        (
            "an untracked file that the setting hides from git status exits 1",
            BASE,
            add_hidden_untracked,
            &["v0.2.0"],
            1,
            &["✗ ワーキングツリー: clean でない（1 件"],
        ),
        (
            "a clean clone with that setting passes",
            BASE,
            hide_untracked,
            &["v0.2.0"],
            0,
            &["✓ ワーキングツリー: clean"],
        ),
        (
            "HEAD is not on main of origin: exits 1",
            BASE,
            unpushed_commit,
            &["v0.2.0"],
            1,
            &["の祖先でない）"],
        ),
        (
            "main of origin is ahead: exits 1",
            BASE,
            origin_ahead,
            &["v0.2.0"],
            1,
            &["がローカルに無い（origin が先に進んでいる"],
        ),
        (
            "HEAD is an ancestor of main of origin: exits 0",
            BASE,
            behind_main,
            &["v0.2.0"],
            0,
            &["✓ HEAD が origin の main にあるか: main（"],
        ),
        // A maintenance branch. Even if a newer tag outside the series (v1.0.0) exists, it passes
        // if it is newer within the same v0.4 series.
        (
            "--branch passed on a maintenance branch: exits 0",
            Fixture {
                cargo: "0.4.2",
                tags: &["v0.4.1", "v1.0.0"],
                ..BASE
            },
            maintenance_branch,
            &["v0.4.2", "--branch", "release/v0.4"],
            0,
            &[
                "✓ v0.4 の系列のほかの tag の最新: v0.4.1",
                "✓ HEAD が origin の release/v0.4 にあるか: 同じ commit",
                "を作ってよい",
            ],
        ),
        (
            "--branch not passed on a maintenance branch: exits 1",
            Fixture {
                cargo: "0.4.2",
                tags: &["v0.4.1", "v1.0.0"],
                ..BASE
            },
            maintenance_branch,
            &["v0.4.2"],
            1,
            &[
                "✗ ほかの v の形の tag の最新: v1.0.0（v0.4.2 はそれより新しくない）",
                "は main（",
                "の祖先でない）",
            ],
        ),
        (
            "there is a newer tag in the release series: exits 1",
            Fixture {
                cargo: "0.4.2",
                tags: &["v0.4.3", "v1.0.0"],
                ..BASE
            },
            maintenance_branch,
            &["--branch", "release/v0.4", "v0.4.2"],
            1,
            &["✗ v0.4 の系列のほかの tag の最新: v0.4.3（v0.4.2 はそれより新しくない）"],
        ),
        (
            "exits 0 even without other tags in the series",
            Fixture {
                cargo: "0.4.2",
                tags: &["v1.0.0"],
                ..BASE
            },
            maintenance_branch,
            &["v0.4.2", "--branch", "release/v0.4"],
            0,
            &["✓ v0.4 の系列のほかの tag: 無い", "を作ってよい"],
        ),
        (
            "a branch that is not on origin exits 1",
            BASE,
            nothing,
            &["v0.2.0", "--branch", "release/v9"],
            1,
            &["✗ HEAD が origin の release/v9 にあるか: origin の release/v9 をリクエストできない"],
        ),
        (
            "origin cannot be queried: exits 1",
            BASE,
            unreachable_origin,
            &["v0.2.0"],
            1,
            &["✗ origin の tag: リクエストできない"],
        ),
        (
            "no arguments: exits 2",
            BASE,
            nothing,
            &[],
            2,
            &["使い方: release-check <tag>"],
        ),
        (
            "--branch without a value exits 2",
            BASE,
            nothing,
            &["v0.2.0", "--branch"],
            2,
            &["使い方: release-check <tag> [--branch <名前>]"],
        ),
        (
            "--branch passed twice exits 2",
            BASE,
            nothing,
            &["v0.2.0", "--branch", "main", "--branch", "release/v0.4"],
            2,
            &["使い方: release-check <tag> [--branch <名前>]"],
        ),
        (
            "a clone that is not the harness repository exits 2",
            Fixture { name: "other", ..BASE },
            nothing,
            &["v0.2.0"],
            2,
            &["ハーネスのリポジトリ"],
        ),
    ]
}

#[test]
fn release_check_cases() {
    let mut failures = Vec::new();
    for (label, shape, mutate, args, want_code, present) in cases() {
        let scratch = Scratch::new("release-check");
        let work = fixture(&scratch, &shape);
        mutate(&work);
        let done = release_check(&scratch, &work, args);
        let output = format!("{}{}", text(&done.stdout), text(&done.stderr));
        if done.status.code() != Some(want_code) {
            failures.push(format!(
                "{label}: exit code {:?} (expected {want_code})\n{output}",
                done.status.code()
            ));
            continue;
        }
        for expected in present {
            if !output.contains(expected) {
                failures.push(format!("{label}: {expected:?} is not in the output\n{output}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

// Development subcommands stop before -h on a clone that is not the harness repository.
#[test]
fn dev_commands_only_in_harness_tree() {
    let scratch = Scratch::new("release-check-dev");
    let work = fixture(&scratch, &Fixture { name: "other", ..BASE });
    let done = release_check(&scratch, &work, &["-h"]);
    assert_eq!(done.status.code(), Some(2));
    assert_eq!(
        text(&done.stderr).trim(),
        "release-check はハーネスのリポジトリ（agents-harness）でだけ回す"
    );
    // Passing example: in the harness repository, it outputs the description and gives 0.
    let harness = Scratch::new("release-check-help");
    let work = fixture(&harness, &BASE);
    let done = release_check(&harness, &work, &["-h"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(text(&done.stdout).starts_with("release-check — "));
}
