//! Decision table for the named paths of the commands that read them (lint, ts-syntax, docs, terms, claims, markup): an entry
//! that `git ls-files` lists but that has no text of its own (a symlink to a directory, a submodule) is skipped, and
//! what else cannot be read is not a pass (→
//! docs/decisions/architecture.md#余分な引数と読み取れない指定ファイルは通したことにしない).
//!
//! One clone serves every row. It holds a file with a finding for each command, so a command that fell back from "only
//! skipped paths were named" to "every tracked file" fails its rows. ts-syntax is judged by the real bun (the harness
//! repository declares it); lint sees a fake shellcheck only.

mod common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;

use common::{Scratch, bare_path, bin, fake_bin, git, git_tree, text, write};

/// (command, extension of the files it reads, body with a finding, body without).
fn commands() -> [(&'static str, &'static str, String, &'static str); 6] {
    [
        ("lint", "sh", "echo\n".to_string(), "echo\n"),
        (
            "ts-syntax",
            "ts",
            // A glob inside a block comment closes the comment.
            format!("/** `{}/page.tsx` */\nexport const value = 1;\n", "*".repeat(2)),
            "export const value = 1;\n",
        ),
        (
            "terms",
            "md",
            "# s\n\nリリースの起こし直しをする。\n".to_string(),
            "# s\n",
        ),
        ("docs", "md", "# s\n\n[x](no-such.md)\n".to_string(), "# s\n"),
        ("claims", "md", "# s\n\n`MISSING_NAME`\n".to_string(), "# s\n"),
        ("markup", "md", "# s\n\n| a |\n| - |\n".to_string(), "# s\n"),
    ]
}

/// (named paths, expected exit, what the output names, what it does not name)
type Row<'a> = (&'a [&'a str], i32, &'a [&'a str], &'a [&'a str]);

/// The clone for one command: `bad.<ext>` and `good.<ext>`, a symlink to each, a directory, a symlink to it with and
/// without the extension, a submodule, and a symlink without a target. Everything is tracked.
fn clone(scratch: &Scratch, ext: &str, bad: &str, good: &str) -> PathBuf {
    let bad_name = format!("bad.{ext}");
    let good_name = format!("good.{ext}");
    let inside = format!("dir/inside.{ext}");
    let root = git_tree(scratch, &[(&bad_name, bad), (&good_name, good), (&inside, good)]);
    write(&root, ".config/agent-harness.toml", "[docs]\nenabled = true\n");
    symlink(&bad_name, root.join(format!("link-bad.{ext}"))).expect("symlink");
    symlink(&good_name, root.join(format!("link-good.{ext}"))).expect("symlink");
    symlink("dir", root.join("dirlink")).expect("symlink");
    symlink("dir", root.join(format!("dirlink.{ext}"))).expect("symlink");
    symlink("nowhere", root.join("dangling")).expect("symlink");
    git(&root, &["add", "-A", "--", "."]);
    // A submodule that is not checked out: an empty directory and a commit id in the index.
    fs::create_dir(root.join("sub")).expect("submodule directory");
    git(
        &root,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            "160000,0123456789012345678901234567890123456789,sub",
        ],
    );
    fake_bin(
        &root.join(".tools/bin"),
        "shellcheck",
        "case \"$*\" in *bad*) echo \"finding: $*\"; exit 1;; esac",
    );
    root
}

/// (exit code, standard output and standard error).
fn run(root: &Path, command: &str, args: &[&str]) -> (i32, String) {
    let mut process = Command::new(bin());
    process.arg(command).args(args).current_dir(root);
    if command == "lint" {
        let outside = root.parent().expect("parent");
        let path = format!("{}:{}", root.join(".tools/bin").display(), bare_path(outside));
        process
            .env_clear()
            .envs(crate::common::profile_env())
            .env("HOME", outside)
            .env("PATH", path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null");
    }
    let done = process.env(common::LANG_ENV, common::LANG_JA).output().expect("run");
    (
        done.status.code().unwrap_or(-1),
        format!("{}{}", text(&done.stdout), text(&done.stderr)),
    )
}

#[test]
fn a_path_without_text_is_skipped_and_an_unreadable_one_is_not_a_pass() {
    let mut wrong = Vec::new();
    for (command, ext, bad, good) in commands() {
        let scratch = Scratch::new("named-paths");
        let root = clone(&scratch, ext, &bad, good);
        let dirlink = format!("dirlink.{ext}");
        let link_bad = format!("link-bad.{ext}");
        let link_good = format!("link-good.{ext}");
        let missing = format!("missing.{ext}");
        let rows: [Row; 10] = [
            (&["dirlink"], 0, &[], &["unreadable", "bad"]),
            (&[&dirlink], 0, &[], &["unreadable", "bad"]),
            (&["sub"], 0, &[], &["unreadable", "bad"]),
            (&["dir"], 1, &["unreadable"], &[]),
            (&["dangling"], 1, &["unreadable"], &[]),
            (&[&missing], 1, &["unreadable", &missing], &[]),
            (&[&link_good], 0, &[], &["unreadable"]),
            (&[&link_bad], 1, &[&link_bad], &["unreadable"]),
            (&[&dirlink, &link_bad], 1, &[&link_bad], &["unreadable"]),
            (&[&dirlink, &missing], 1, &[&missing], &["dirlink"]),
        ];
        for (named, expected, names, not_named) in rows {
            let (code, said) = run(&root, command, named);
            let ok = code == expected
                && names.iter().all(|word| said.contains(word))
                && !not_named.iter().any(|word| said.contains(word));
            if !ok {
                wrong.push(format!("{command} {named:?}: expected {expected}, got {code}\n{said}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
