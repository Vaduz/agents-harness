//! The decision table for `install`: the group that applies the template from install.
//!
//! The group that applies the template from install runs on a clone whose pinned version is this build's version
//! and whose location is a symlink to this build (`pin::exe::runs_from` becomes true, and the template is applied inside the
//! same process). `DerivedTree::run` closes the child's environment, so the environment variable CI is not passed even
//! when this runs inside CI. The CI group sets it explicitly with `run_env`.

use std::fs;
use std::path::Path;
use std::process::Command;

use crate::common::{self, Bundle, ClosedMise, DerivedTree, git_as, running, text, write, write_exec};

const RECORD: &str = ".config/agent-harness-template.toml";
const CONFIG: &str = ".config/agent-harness.toml";
/// The unit and the file that `forget_unit` takes out of the record.
const UNIT: &str = "harness-docs";
const UNIT_FILE: &str = "docs/harness/overview.md";
/// What Claude Code on the web sets.
const CLOUD: (&str, &str) = ("CLAUDE_CODE_REMOTE", "true");
const README: &str = "docs/directories.md";
/// The user name of the commits this table makes through `common::git_as`.
const WHO: &str = "install-cases";

#[test]
fn install_uses_the_placed_version_and_does_not_fetch() {
    let Some(mise) = ClosedMise::new("install") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.1");
    // Passing example: an installed version (a location placed by hand; the pin keeps the tag with its `v`). It prints
    // the location and exits 0 without calling mise install. If it were called, mise, which does not go out to the
    // network, would fail to fetch and end with 1.
    let placed = mise.install("v0.0.1");
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    let place = placed.parent().unwrap().display().to_string();
    assert_eq!(
        out.lines().next().unwrap_or_default(),
        format!(
            "インストール済み: agents-harness {}（v0.0.1・インストール先 {place}）",
            env!("CARGO_PKG_VERSION")
        )
    );
    // The clone has no record, so the template is not applied and only guidance is printed (see the group below).
    assert!(
        out.contains(&format!("\nテンプレート: 記録（{RECORD}）が無いので適用しない")),
        "{out}"
    );
    // Failing example: a version that is not installed. It prints why it cannot be installed and exits 1.
    let done = tree.run(None, &["__pin", "write", "v0.0.2"]);
    assert!(done.status.success());
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert!(
        text(&done.stderr).starts_with("github:Vaduz/agents-harness@v0.0.2 を mise でインストールできない: "),
        "{}",
        text(&done.stderr)
    );
}

#[test]
fn install_refuses_without_a_pin_and_in_the_harness_repo() {
    let Some(mise) = ClosedMise::new("install-none") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.1");
    // install takes no flags. Even with the overwrite flag (only template apply has it), it is a usage error and
    // writes nothing.
    for args in [vec!["install", "x"], vec!["install", "--overwrite", "directories"]] {
        let done = tree.run(None, &args);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert_eq!(text(&done.stderr).trim_end(), "使い方: install（引数は取らない）");
        assert_eq!(text(&done.stdout), "", "{args:?}");
    }
    // A clone with no pin prints guidance to run init and exits 1.
    fs::remove_file(tree.root.join(common::CONF_D)).unwrap();
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        text(&done.stderr).trim_end(),
        format!(
            "{} に固定したバージョンが無い（harness init で導入する）",
            common::CONF_D
        )
    );
    // The harness repository does not install (0).
    write(
        &tree.root,
        common::HARNESS_MARKER,
        "[package]\nname = \"agents-harness\"\nversion = \"0.0.2\"\n",
    );
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(0));
    assert!(
        text(&done.stdout).contains("ハーネスのリポジトリではインストールしない"),
        "{}",
        text(&done.stdout)
    );
}

// `harness install` installs the dictionary of the document search where Sudachi is chosen, whatever the hook remembers
// about an earlier failure; where it cannot, it says why and ends with 1. The harness repository is used as the clone,
// because install does nothing else there.
#[test]
fn install_installs_the_search_dictionary_where_sudachi_is_chosen() {
    let scratch = common::Scratch::new("install-dictionary");
    let root = common::git_tree(&scratch, &[("a.txt", "x\n")]);
    write(
        &root,
        common::HARNESS_MARKER,
        "[package]\nname = \"agents-harness\"\nversion = \"0.0.2\"\n",
    );
    let place = scratch.path.join("dictionary");
    let bin = scratch.path.join("bin");
    let log = scratch.path.join("calls.log");
    fs::create_dir_all(&place).unwrap();
    let fake = |install: &str| {
        common::fake_bin(
            &bin,
            "mise",
            &format!(
                "echo \"$*\" >> '{log}'\ncase \"$1\" in\nwhere) [ -f '{place}/system_small.dic' ] || exit 1; echo '{place}';;\ninstall) {install};;\nesac",
                log = log.display(),
                place = place.display()
            ),
        );
    };
    let env = vec![
        ("HOME", scratch.path.display().to_string()),
        (
            "PATH",
            format!("{}:{}", bin.display(), common::bare_path(&scratch.path)),
        ),
        ("XDG_STATE_HOME", scratch.path.join("state").display().to_string()),
    ];
    let install = || common::run_isolated(&root, &["install"], &env);

    // The default does not call mise.
    fake("exit 1");
    assert_eq!(install().status.code(), Some(0));
    assert!(!log.exists());

    write(
        &root,
        ".config/agent-harness.toml",
        "[docs]\nsearch_tokenizer = \"sudachi\"\n",
    );
    write(&scratch.path, "state/agents-harness/sudachi/20261015.failed", "");
    fake("echo 'mise ERROR no network' >&2; exit 1");
    let failed = install();
    assert_eq!(failed.status.code(), Some(1));
    assert_eq!(
        text(&failed.stderr).trim_end(),
        "文書の検索の Sudachi の辞書を入れられない: mise ERROR no network"
    );

    fake(&format!(": > '{}/system_small.dic'", place.display()));
    let done = install();
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        text(&done.stdout).contains("辞書を入れた（20261015）"),
        "{}",
        text(&done.stdout)
    );
    assert!(
        !scratch
            .path
            .join("state/agents-harness/sudachi/20261015.failed")
            .exists()
    );
}

// --- Applying the template from install ------------------------------------------------------

/// Commits the whole clone (a temporary repository, so everything is enough).
fn commit(root: &Path, message: &str) {
    git_as(root, WHO, &["add", "--all"]);
    git_as(
        root,
        WHO,
        &["commit", "-q", "--allow-empty", "--no-verify", "-m", message],
    );
}

/// The state of the clone (git status including untracked and ignored files). Used to check that install writes nothing.
fn state(root: &Path) -> String {
    text(
        &git_as(
            root,
            WHO,
            &["status", "--porcelain", "--untracked-files=all", "--ignored"],
        )
        .stdout,
    )
}

/// The paths staged now (`git diff --cached --name-only`; sorted).
fn staged(root: &Path) -> Vec<String> {
    let mut paths: Vec<String> = text(&git_as(root, WHO, &["diff", "--cached", "--name-only"]).stdout)
        .lines()
        .map(str::to_string)
        .collect();
    paths.sort();
    paths
}

/// The blob name of the content (`git hash-object`).
fn blob_of(root: &Path, body: &[u8]) -> String {
    let probe = root.join(".git/blob-probe");
    fs::write(&probe, body).expect("cannot write");
    let name = text(&git_as(root, WHO, &["hash-object", "--no-filters", ".git/blob-probe"]).stdout);
    fs::remove_file(&probe).expect("cannot remove");
    name.trim().to_string()
}

/// In a clone after applying (with a record), sets the record value of README.md to the blob name of `body` and places
/// `body` (makes an "only outdated" seed that keeps the recorded version).
fn record_readme_as(root: &Path, body: &[u8]) {
    let text = fs::read_to_string(root.join(RECORD)).expect("record");
    let table: toml::Table = text.parse().expect("TOML of the record");
    let old = table["files"][README]
        .as_str()
        .expect("README.md in the record")
        .to_string();
    let line = format!("\"{README}\" = \"{old}\"");
    assert!(text.contains(&line), "{line} is missing from the record: {text}");
    let replaced = text.replace(&line, &format!("\"{README}\" = \"{}\"", blob_of(root, body)));
    fs::write(root.join(RECORD), replaced).expect("cannot write");
    fs::write(root.join(README), body).expect("cannot write");
}

/// A clone where the pinned version is this build's version, the location is a symlink to this build, init has run, and
/// everything is committed. If `template` is true, init applies the seeds and creates a record; if false,
/// `--no-template` makes a clone with no record.
fn tree_at_running(mise: &ClosedMise, template: bool) -> DerivedTree<'_> {
    let version = running();
    mise.self_install(&version);
    if !template {
        return DerivedTree::init(mise, &version, &[], true);
    }
    let root = mise.scratch.path.join("tree");
    fs::create_dir_all(&root).expect("clone");
    git_as(&root, WHO, &["init", "-q", "."]);
    let tree = DerivedTree { mise, root };
    // The language is fixed to ja (to compare with the bundled original seeds; with the default en, the translated
    // seeds are applied).
    let done = tree.run(None, &["init", "--language", "ja", "--version", &version]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "init: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    commit(&tree.root, "init した clone");
    tree
}

#[test]
fn install_after_init_writes_nothing_and_updates_stale_seeds() {
    let Some(mise) = ClosedMise::new("install-template") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let bundle = Bundle::read();
    let tree = tree_at_running(&mise, true);
    assert!(tree.root.join(RECORD).is_file(), "init does not create the record");
    // Passing example: in a clone where init applied the seeds, install prints one line saying there is no difference
    // and writes nothing. The location is this build, so it applies inside the same process without handing off to the
    // executable in the location.
    let before = state(&tree.root);
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert!(
        out.contains("\nテンプレート: 差は無い（要約: 適用する 0・変更なし "),
        "{out}"
    );
    assert_eq!(
        state(&tree.root),
        before,
        "install with no difference wrote to the clone"
    );
    assert!(
        mise.calls().is_empty(),
        "handed over to the executable at the location: {:?}",
        mise.calls()
    );

    // Make an only-outdated seed (keeping the recorded version).
    let own = b"# own\n".to_vec();
    record_readme_as(&tree.root, &own);
    commit(&tree.root, "古いだけの README");
    let before = state(&tree.root);
    // Failing example: inside CI (environment variable CI=true) it does not apply. It prints one line, exits 0, and
    // does not write the clone.
    let done = tree.run_env(None, &["install"], &[("CI", "true")]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0) && out.contains("\nテンプレート: CI の中（環境変数 CI=true）なので適用しない\n"),
        "install in CI does not skip: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(state(&tree.root), before, "install in CI wrote to the clone");
    assert!(staged(&tree.root).is_empty(), "install in CI staged");
    assert_eq!(fs::read(tree.root.join(README)).ok(), Some(own.clone()));
    // Failing example: GITHUB_ACTIONS alone says CI too, also beside CI=false. The line names the variable that says so.
    let done = tree.run_env(None, &["install"], &[("CI", "false"), ("GITHUB_ACTIONS", "true")]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains("\nテンプレート: CI の中（環境変数 GITHUB_ACTIONS=true）なので適用しない\n"),
        "install with GITHUB_ACTIONS only does not skip: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(state(&tree.root), before, "install in CI wrote to the clone");
    assert!(staged(&tree.root).is_empty(), "install in CI staged");
    // Passing example: CI=false is outside CI. The seed is only outdated, so it overwrites with the current version, stages
    // the README and the record by itself (it does not commit), and prints the same output as template apply.
    let done = tree.run_env(None, &["install"], &[("CI", "false")]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains(&format!("    上書き（編集していない古いバージョン）: {README}\n"))
            && out.contains("\nやったこと\n")
            && out.contains("template apply が git add でステージした（")
            && !out.contains("     git add -- "),
        "install does not overwrite a seed that is only outdated: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(
        fs::read(tree.root.join(README)).ok().as_ref(),
        Some(&bundle.files[README])
    );
    assert_eq!(
        staged(&tree.root),
        [RECORD.to_string(), README.to_string()],
        "the staged files are not exactly the README and the record that install overwrote"
    );
    // The second run writes nothing.
    commit(&tree.root, "当てた");
    let before = state(&tree.root);
    let done = tree.run(None, &["install"]);
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains("\nテンプレート: 差は無い（要約: "),
        "the second install reported a difference: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(state(&tree.root), before, "the second install wrote to the clone");
}

#[test]
fn install_leaves_a_tree_without_a_record_alone() {
    let Some(mise) = ClosedMise::new("install-no-record") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, false);
    let before = state(&tree.root);
    // A clone with no record (init --no-template). template apply would place the seeds (the "apply" count in the
    // summary is not 0), but install writes nothing and prints only the summary and the guidance, exiting 0.
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert_eq!(done.status.code(), Some(0), "{out}{}", text(&done.stderr));
    assert!(
        out.contains(&format!("\nテンプレート: 記録（{RECORD}）が無いので適用しない")),
        "{out}"
    );
    assert!(
        out.contains("\n  template apply で適用したときの要約: 適用する ") && !out.contains("要約: 適用する 0・"),
        "on a clone with no record, does not print the summary of what applying would do: {out}"
    );
    assert!(
        out.contains("harness template apply --check") && out.contains("--decline <単位>"),
        "on a clone with no record, does not show the person the steps to apply: {out}"
    );
    assert_eq!(state(&tree.root), before, "install wrote to a clone with no record");
    assert!(!tree.root.join(README).exists() && !tree.root.join(RECORD).exists());
    // A cloud session says the same thing for a clone with no record.
    let cloud = tree.run_env(None, &["install"], &[CLOUD]);
    assert_eq!(text(&cloud.stdout), out);
    assert_eq!(
        state(&tree.root),
        before,
        "the cloud install wrote to a clone with no record"
    );
}

#[test]
fn install_sets_nothing_up_while_the_pin_file_has_a_conflict_mark() {
    let Some(mise) = ClosedMise::new("install-conflict") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    forget_unit(&tree.root);
    commit(&tree.root, "a unit that is not applied yet");
    git_as(&tree.root, WHO, &["config", "--unset", "core.hooksPath"]);
    let pinned = fs::read_to_string(tree.root.join(common::CONF_D)).expect("conf.d");
    let conflicted = format!("<<<<<<< HEAD\n{pinned}=======\n{pinned}>>>>>>> origin/main\n");
    fs::write(tree.root.join(common::CONF_D), &conflicted).expect("conf.d");
    let before = state(&tree.root);
    let unpointed = hooks_path(&tree.root);
    // Failing example: a conflicted pin. The clone would be set up otherwise, and nothing is.
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert!(
        text(&done.stderr).contains("bootstrap sync --to <tag>"),
        "{}",
        text(&done.stderr)
    );
    assert_eq!(text(&done.stdout), "");
    assert_eq!(state(&tree.root), before);
    assert_eq!(hooks_path(&tree.root), unpointed);
    assert!(!tree.root.join(UNIT_FILE).exists());
    // Passing example: the same clone with a readable pin is set up.
    fs::write(tree.root.join(common::CONF_D), &pinned).expect("conf.d");
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert!(
        hooks_path(&tree.root).contains(".agents/harness/githooks"),
        "{}",
        hooks_path(&tree.root)
    );
    assert!(tree.root.join(UNIT_FILE).exists(), "{}", text(&done.stdout));
}

#[test]
fn install_exits_1_while_a_unit_cannot_be_applied() {
    let Some(mise) = ClosedMise::new("install-error") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, false);
    // A clone that already has a README (matching no version of the template), where a person ran template apply.
    let theirs = "# 前からある README\n";
    write(&tree.root, README, theirs);
    commit(&tree.root, "前からある README");
    let done = tree.run(None, &["template", "apply"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    commit(&tree.root, "当てた");
    // Failing example: while files that cannot be applied remain, install also skips without writing, prints how to fix
    // it, and exits 1.
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(1)
            && out.contains("  directories: エラー")
            && out.contains("harness template apply --decline <単位>"),
        "install with files that cannot be applied does not exit with 1 or does not print how to fix them: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(fs::read_to_string(tree.root.join(README)).ok().as_deref(), Some(theirs));
    // Passing example: after declining the unit, it is 0.
    let done = tree.run(None, &["template", "apply", "--decline", "directories"]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    commit(&tree.root, "readme を断った");
    let done = tree.run(None, &["install"]);
    assert!(
        done.status.code() == Some(0) && text(&done.stdout).contains("\nテンプレート: 差は無い（要約: "),
        "install after declining reported a difference: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

#[test]
fn install_hands_the_template_to_the_pinned_executable() {
    let Some(mise) = ClosedMise::new("install-handover") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    // Make the location a fake version that records the arguments it was called with (delete the symlink first, so the
    // build the symlink points to is not rewritten). The build now running is no longer the one in the location, so it
    // passes to template apply of the location (it applies with the bundle of the pinned version). The passing example
    // (the form that applies inside the same process) is the install_after_init_… group above.
    fs::remove_file(mise.place(&running()).join("harness")).expect("cannot remove the symlink at the location");
    mise.fake_install(&running(), "");
    // Failing example: a cloud session does not pass, because the `template apply` it would start writes.
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains(
                "\nテンプレート: クラウドのセッションなので適用しない。実行中の実行ファイルが固定したバージョンでない"
            ),
        "{out}{}",
        text(&done.stderr)
    );
    assert!(
        !mise.calls().iter().any(|call| call.contains("template")),
        "handed over to the template apply at the location in a cloud session: {:?}",
        mise.calls()
    );
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert!(
        mise.calls().contains(&format!("{} template apply", running())),
        "not handed over to the template apply at the location: {:?}",
        mise.calls()
    );
    // In a clone with no record it does not pass (the summary is not built from the bundle of a different version
    // either).
    fs::remove_file(tree.root.join(RECORD)).expect("cannot remove the record");
    let calls = mise.calls().len();
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains(&format!("\nテンプレート: 記録（{RECORD}）が無いので適用しない"))
            && !out.contains("適用したときの要約"),
        "on a clone with no record, printed the bundled summary although the version at the location differs: {out}"
    );
    assert!(
        !mise.calls()[calls..].iter().any(|call| call.contains("template")),
        "on a clone with no record, handed over to the template apply at the location: {:?}",
        mise.calls()
    );
}

#[test]
fn install_stages_what_the_pinned_executable_applied() {
    let Some(mise) = ClosedMise::new("install-handover-stages") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    record_readme_as(&tree.root, b"# own\n");
    commit(&tree.root, "古いだけの README");
    // The location holds an executable that is not this build but starts this build's `template apply` (delete the symlink
    // first, so the build the symlink points to is not rewritten). Passing example: install hands over, and what the
    // handed-over `template apply` wrote is staged (the README and the record; it does not commit). Failing example: the
    // fake version of install_hands_the_template_to_the_pinned_executable writes nothing, so nothing is staged.
    fs::remove_file(mise.place(&running()).join("harness")).expect("cannot remove the symlink at the location");
    write_exec(
        &mise.place(&running()).join("harness"),
        &format!("#!/bin/sh\nexec \"{}\" \"$@\"\n", common::bin().display()),
    );
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(
        staged(&tree.root),
        [RECORD.to_string(), README.to_string()],
        "what the template apply of the handover target wrote is not staged: {}",
        text(&done.stdout)
    );
}

#[test]
fn install_exits_1_when_the_pinned_executable_fails_to_apply() {
    let Some(mise) = ClosedMise::new("install-handover-fails") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    // Make an only-outdated seed, so that applying it would write the clone (the same form as in
    // install_after_init_writes_nothing_and_updates_stale_seeds).
    record_readme_as(&tree.root, b"# own\n");
    commit(&tree.root, "古いだけの README");
    let before = state(&tree.root);
    // The location holds an executable that is not this build and ends with 3 in template apply (delete the symlink
    // first, so the build the symlink points to is not rewritten). install hands over and reports its failure with exit
    // code 1, and the handing-over side does not write the clone either.
    fs::remove_file(mise.place(&running()).join("harness")).expect("cannot remove the symlink at the location");
    write_exec(
        &mise.place(&running()).join("harness"),
        "#!/bin/sh\n[ \"$1 $2\" = \"template apply\" ] && exit 3\nexit 0\n",
    );
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "install exited with 0 although the handover target failed: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert_eq!(
        state(&tree.root),
        before,
        "the clone changed although the handover target failed"
    );
    // Passing example: a hand-over target that ends with 0 makes install end with 0 (the form of
    // install_hands_the_template_to_the_pinned_executable).
    write_exec(&mise.place(&running()).join("harness"), "#!/bin/sh\nexit 0\n");
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

#[test]
fn install_applies_nothing_when_the_record_cannot_be_read() {
    let Some(mise) = ClosedMise::new("install-broken-record") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    // A record that is not TOML, and a seed that applying would overwrite (only outdated). Failing example: install
    // stops before planning, writes nothing (the README and the record stay as they are), and exits with 1.
    record_readme_as(&tree.root, b"# own\n");
    let broken = "[files\nこれは TOML ではない\n";
    fs::write(tree.root.join(RECORD), broken).expect("cannot break the record");
    commit(&tree.root, "壊れた記録");
    let before = state(&tree.root);
    let done = tree.run(None, &["install"]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "install does not stop on an unreadable record: {}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert!(
        text(&done.stderr).starts_with("テンプレートを適用しない: "),
        "does not print why it stopped: {}",
        text(&done.stderr)
    );
    assert_eq!(
        state(&tree.root),
        before,
        "install wrote to a clone with an unreadable record"
    );
    assert_eq!(fs::read(tree.root.join(README)).ok(), Some(b"# own\n".to_vec()));
    assert_eq!(fs::read_to_string(tree.root.join(RECORD)).ok().as_deref(), Some(broken));
}

/// Removes `UNIT` from the record's applied units and from its files, and deletes the file: a unit that the record
/// neither applied nor declined (as when a newer version adds a unit).
fn forget_unit(root: &Path) {
    let text = fs::read_to_string(root.join(RECORD)).expect("record");
    let listed = format!("\"{UNIT}\", ");
    let row = format!("\"{UNIT_FILE}\" = ");
    assert!(
        text.contains(&listed) && text.contains(&row),
        "{UNIT} is missing from the record: {text}"
    );
    let mut kept = text.replace(&listed, "");
    let at = kept.find(&row).expect("record row");
    let end = kept[at..].find('\n').map_or(kept.len(), |len| at + len + 1);
    kept.replace_range(at..end, "");
    fs::write(root.join(RECORD), kept).expect("cannot write");
    fs::remove_file(root.join(UNIT_FILE)).expect("cannot remove");
}

/// The core.hooksPath of the clone's own config (empty if unset). Not through `git_as`, which overrides the key with `-c`.
fn hooks_path(root: &Path) -> String {
    let done = Command::new("git")
        .args(["config", "--local", "--get", "core.hooksPath"])
        .current_dir(root)
        .output()
        .expect("git");
    text(&done.stdout).trim().to_string()
}

#[test]
fn install_in_a_cloud_session_says_the_difference_and_writes_nothing() {
    let Some(mise) = ClosedMise::new("install-cloud") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    let tree = tree_at_running(&mise, true);
    // Without a difference, the same line as outside the cloud.
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0) && out.contains("\nテンプレート: 差は無い（要約: "),
        "{out}{}",
        text(&done.stderr)
    );

    // A unit that the record neither applied nor declined, and an only-outdated seed of an applied unit.
    forget_unit(&tree.root);
    record_readme_as(&tree.root, b"# own\n");
    commit(&tree.root, "古い記録");
    git_as(&tree.root, WHO, &["config", "--unset", "core.hooksPath"]);
    let before = state(&tree.root);
    // Failing example (of applying): with the marker set, one line says there is a difference and how to apply it, and
    // nothing is written or staged. core.hooksPath is still pointed.
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    let line = out
        .lines()
        .find(|line| line.starts_with("テンプレート: "))
        .unwrap_or_default();
    assert!(
        done.status.code() == Some(0)
            && line.contains(
                "クラウドのセッション（CLAUDE_CODE_REMOTE=true）なので適用しない。差がある（要約: 適用する 2・"
            )
            && line.contains(".agents/harness/bin/bootstrap template apply --check"),
        "the cloud install does not report the difference and the steps: {out}{}",
        text(&done.stderr)
    );
    assert!(!out.contains("やったこと"), "the cloud install applied: {out}");
    assert_eq!(state(&tree.root), before, "the cloud install wrote to the clone");
    assert!(staged(&tree.root).is_empty(), "the cloud install staged");
    assert!(!hooks_path(&tree.root).is_empty(), "core.hooksPath is not set");
    // Passing example: a value other than true is not a cloud session, and both are applied and staged as before.
    let done = tree.run_env(None, &["install"], &[("CLAUDE_CODE_REMOTE", "false")]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stdout));
    assert_eq!(
        staged(&tree.root),
        [RECORD.to_string(), README.to_string(), UNIT_FILE.to_string()],
        "install outside the cloud does not apply: {}",
        text(&done.stdout)
    );
}

/// A past version (ja) of the seed of `README`, from before the current one: the base of a real three-way conflict. The
/// ledger's `[history.ja]` keeps its blob name, and history entries are not removed.
const PAST_README: &str = include_str!("../fixtures/seed_past/directories.md.past");

#[test]
fn install_in_a_cloud_session_exits_0_and_leaves_no_conflict_result() {
    let Some(mise) = ClosedMise::new("install-cloud-conflict") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    // A seed that conflicts: the record names the past version, and the repository has rewritten the line that the
    // current version also changed. The history never held the current version, so the past one is the base.
    let tree = tree_at_running(&mise, false);
    // The past version is a ja seed, so the clone applies ja.
    let config = tree.root.join(CONFIG);
    let english = fs::read_to_string(&config).expect("settings");
    assert!(english.contains("repository = \"en\""), "{english}");
    fs::write(&config, english.replace("repository = \"en\"", "repository = \"ja\"")).expect("cannot write");
    write(&tree.root, README, PAST_README);
    commit(&tree.root, "過去のバージョン");
    let mine = PAST_README.replace("テンプレートが同梱しているものの置き場は", "このリポジトリの置き場は");
    assert_ne!(mine, PAST_README, "there is no line to create a conflict with");
    write(&tree.root, README, &mine);
    let past = blob_of(&tree.root, PAST_README.as_bytes());
    write(&tree.root, RECORD, &format!("[files]\n\"{README}\" = \"{past}\"\n"));
    commit(&tree.root, "手を入れた");
    let before = state(&tree.root);
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains("差がある（要約: ")
            && out.contains("  衝突（")
            && out.contains(&format!(": {README}\n")),
        "the cloud install does not report the conflict or does not exit with 0: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(
        state(&tree.root),
        before,
        "the cloud install wrote the conflict result or another file"
    );
    // Passing example of writing: outside the cloud the same clone exits 1 and gets the result under tmp/.
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert!(
        state(&tree.root).contains("harness-seed-merge"),
        "no conflict result: {}",
        state(&tree.root)
    );

    // A record that cannot be read: 0 in a cloud session, with the reason (1 outside it, in `install_applies_nothing_when_the_record_cannot_be_read`).
    fs::write(tree.root.join(RECORD), "[files\n").expect("cannot break the record");
    let before = state(&tree.root);
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains("\nテンプレート: クラウドのセッションなので適用しない。差があるかは分からない: ")
            && out.contains(RECORD),
        "{out}{}",
        text(&done.stderr)
    );
    assert_eq!(
        state(&tree.root),
        before,
        "the cloud install wrote with an unreadable record"
    );
}

#[test]
fn install_reports_a_file_of_another_version_and_a_merge_over_another_base() {
    let Some(mise) = ClosedMise::new("install-other-version") else {
        eprintln!("no mise, so the install set is not run");
        return;
    };
    // The record names a version that is neither in the ledger nor readable, so nothing shows that a base is at least
    // as new. The past version is a ja seed, so the clone applies ja.
    let tree = tree_at_running(&mise, false);
    let config = tree.root.join(CONFIG);
    let english = fs::read_to_string(&config).expect("settings");
    fs::write(&config, english.replace("repository = \"en\"", "repository = \"ja\"")).expect("cannot write");
    write(&tree.root, README, PAST_README);
    let unlisted = "0123456789012345678901234567890123456789";
    // The settings file has no base once its language line is rewritten, so its unit is declined to leave the exit code
    // to the seed under test.
    write(
        &tree.root,
        RECORD,
        &format!("declined = [\"config\"]\n\n[files]\n\"{README}\" = \"{unlisted}\"\n"),
    );
    commit(&tree.root, "過去のバージョン");
    let before = state(&tree.root);
    // Failing example (of applying): the file is a past version of the seed, and it is reported, not replaced.
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0)
            && out.contains("  記録にあるのと別のバージョンと一致する（")
            && out.contains(&format!(": {README}\n")),
        "the cloud install does not report the file of another version: {out}{}",
        text(&done.stderr)
    );
    assert_eq!(state(&tree.root), before, "the cloud install wrote");
    let done = tree.run(None, &["install"]);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stdout));
    assert_eq!(
        fs::read_to_string(tree.root.join(README)).expect("seed"),
        PAST_README,
        "install replaced the file of another version"
    );

    // An edited file with the same record is merged over the past version, and the cloud install, `--check` and install
    // each say which base. The added line is after the first one, which the current version leaves as it is.
    let mine = PAST_README.replacen('\n', "\nこのリポジトリの行。\n", 1);
    write(&tree.root, README, &mine);
    commit(&tree.root, "手を入れた");
    let done = tree.run_env(None, &["install"], &[CLOUD]);
    let out = text(&done.stdout);
    let base: String = blob_of(&tree.root, PAST_README.as_bytes()).chars().take(12).collect();
    assert!(
        done.status.code() == Some(0)
            && out.contains("  注意: 記録にあるバージョンが")
            && out.contains(&base)
            && out.contains(README),
        "the cloud install does not say the other base: {out}{}",
        text(&done.stderr)
    );
    let note = |out: &str| out.contains("注意: 記録にあるバージョンが") && out.contains(&base) && out.contains(README);
    let done = tree.run(None, &["template", "apply", "--check"]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(1) && note(&out),
        "--check does not say the other base: {out}{}",
        text(&done.stderr)
    );
    // The merge is clean, so install applies it and exits with 0.
    let done = tree.run(None, &["install"]);
    let out = text(&done.stdout);
    assert!(
        done.status.code() == Some(0) && note(&out),
        "install does not say the other base or does not exit with 0: {out}{}",
        text(&done.stderr)
    );
}
