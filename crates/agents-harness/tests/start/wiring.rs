//! The decision table of the wiring of the guard at launch: the wiring that a `.gitignore` ignores stops `start`, the wiring that is not ignored reaches the new Worker clones, and an existing clone without the wiring is found
//! (→ docs/decisions/restart.md#init-と-start-は-gitignore-に無視されたハーネスの配線を見つけて止める). Failing and passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).

use std::fs;
use std::path::Path;

use super::{fake_tmuxp, fixture, run, run_env};
use crate::common::{self, Scratch, git, text, write};

/// The wiring of a derived repository, placed in the Organizer's clone and staged, not committed: the settings, the links of the hosts and what the links point to.
fn place_wiring(root: &Path) {
    write(root, ".claude/settings.json", "{}\n");
    write(root, ".agents/hooks.json", "{}\n");
    write(root, ".agents/skills/_template/SKILL.md", "skill\n");
    fs::create_dir_all(root.join(".codex")).unwrap();
    std::os::unix::fs::symlink("../.agents/skills", root.join(".claude/skills")).unwrap();
    std::os::unix::fs::symlink("../.agents/hooks.json", root.join(".codex/hooks.json")).unwrap();
    write(
        root,
        ".agents/harness/harness-pin.toml",
        "delivered = [\".agents/hooks.json\", \".agents/skills/_template/SKILL.md\", \".claude/skills\", \".codex/hooks.json\"]\n",
    );
}

fn stage_wiring(root: &Path) {
    git(
        root,
        &[
            "add",
            "-f",
            "--",
            ".claude/settings.json",
            ".claude/skills",
            ".codex/hooks.json",
            ".agents/hooks.json",
            ".agents/skills",
            ".agents/harness/harness-pin.toml",
        ],
    );
}

#[test]
fn wiring_that_a_gitignore_ignores_stops_start_and_an_exception_that_works_lets_it_go() {
    let scratch = Scratch::new("start-ignored");
    let root = fixture(&scratch, None);
    write(&root, ".claude/settings.json", "{}\n");
    let (path, record) = fake_tmuxp(&scratch);
    // (label, the .gitignore, whether start stops). Failing examples: the directory, and an exception under a directory that stays excluded (git cannot take the file back). Passing examples: the
    // contents with the exceptions after them, and unrelated lines.
    let rows: [(&str, &str, bool); 4] = [
        ("directory", ".claude/\n.env\n", true),
        (
            "exception under a directory",
            ".claude/\n!.claude/settings.json\n",
            true,
        ),
        (
            "contents and the exception",
            ".claude/*\n!.claude/settings.json\n",
            false,
        ),
        ("unrelated", ".env\n.DS_Store\n", false),
    ];
    for (label, ignore, stops) in rows {
        write(&root, ".gitignore", ignore);
        let done = run(&scratch, &root, &["--check"], &path);
        let said = format!("{}{}", text(&done.stdout), text(&done.stderr));
        assert_eq!(done.status.code(), Some(i32::from(stops)), "{label}: {said}");
        assert_eq!(said.contains("無視されている"), stops, "{label}: {said}");
        if stops {
            assert!(
                said.contains("`.claude/*` に書き換え") && said.contains("`!.claude/settings.json`"),
                "{label}: {said}"
            );
            // The launch stops too, before a clone is made or tmuxp is started.
            let done = run(&scratch, &root, &["-d"], &path);
            assert_eq!(done.status.code(), Some(1), "{label}: {}", text(&done.stderr));
            assert!(
                !record.exists() && !scratch.path.join("repo2").exists(),
                "{label}: launched"
            );
        }
    }
}

#[test]
fn wiring_that_is_not_ignored_reaches_a_new_worker_clone_with_its_links_and_their_targets() {
    let scratch = Scratch::new("start-wiring-given");
    let root = fixture(&scratch, None);
    place_wiring(&root);
    stage_wiring(&root);
    let (path, record) = fake_tmuxp(&scratch);
    let done = run(&scratch, &root, &["-d"], &path);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(record.exists(), "tmuxp was not started");
    for clone in ["repo2", "repo3"] {
        let worker = scratch.path.join(clone);
        for link in [".claude/skills", ".codex/hooks.json"] {
            let meta = fs::symlink_metadata(worker.join(link)).unwrap_or_else(|_| panic!("{clone}: no {link}"));
            assert!(meta.file_type().is_symlink(), "{clone}: {link} is not a link");
        }
        for file in [
            ".claude/settings.json",
            ".agents/hooks.json",
            ".agents/skills/_template/SKILL.md",
        ] {
            assert!(worker.join(file).is_file(), "{clone}: no {file}");
        }
    }
}

#[test]
fn an_existing_worker_clone_without_the_wiring_is_found_and_one_with_it_is_not() {
    let scratch = Scratch::new("start-wiring-lacking");
    let root = fixture(&scratch, Some(true));
    write(&root, ".claude/settings.json", "{}\n");
    let (path, record) = fake_tmuxp(&scratch);
    // Failing example: the clone that exists has the role prompt but not the settings.
    let done = run(&scratch, &root, &["--check"], &path);
    let said = text(&done.stdout);
    assert_eq!(done.status.code(), Some(1), "{said}{}", text(&done.stderr));
    assert!(
        said.contains("設定ファイルを持たない clone: 1 件") && said.contains("repo2"),
        "{said}"
    );
    let done = run(&scratch, &root, &["-d"], &path);
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert!(
        text(&done.stderr).contains("設定ファイル（guard の hook と許可のルール）を持たない clone")
            && text(&done.stderr).contains(".claude/settings.json"),
        "{}",
        text(&done.stderr)
    );
    assert!(!record.exists(), "tmuxp was started");
    // Passing example: the same clone with the settings.
    write(&scratch.path.join("repo2"), ".claude/settings.json", "{}\n");
    let done = run(&scratch, &root, &["--check"], &path);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
}

/// The list of what a clone lacks follows the display language: ja joins with `、` and full-width parentheses, en with `, ` and half-width ones. The pair keeps the separator from being fixed in one language.
#[test]
fn the_list_of_what_a_clone_lacks_takes_the_separator_and_the_parentheses_of_the_display_language() {
    let scratch = Scratch::new("start-wiring-lacking-lang");
    let root = fixture(&scratch, Some(true));
    place_wiring(&root);
    let (path, _record) = fake_tmuxp(&scratch);
    let said = |lang: &str| {
        let done = run_env(&scratch, &root, &["-d"], &path, &[(common::LANG_ENV, lang.to_string())]);
        assert_eq!(done.status.code(), Some(1), "{lang}: {}", text(&done.stderr));
        text(&done.stderr)
    };
    let ja = said("ja");
    let en = said("en");
    let line = |said: &str| said.lines().find(|line| line.contains("repo2")).map(str::to_string);
    let (ja, en) = (line(&ja).expect(&ja), line(&en).expect(&en));
    // Failing examples: the characters of the other language.
    assert!(ja.contains('（') && ja.contains('、') && !ja.contains(", "), "{ja}");
    assert!(
        en.contains('(') && en.contains(", ") && !en.contains('（') && !en.contains('、'),
        "{en}"
    );
}
