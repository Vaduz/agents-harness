//! Decision table for the search of the documents (`harness doc-search`), for the cases that need a git clone: what is
//! searched, the exit codes and the form of `--json`. Splitting into sections, terms and ranking are covered by the unit
//! tests (src/doc/doc_search.rs and its children).

mod common;
mod doc_tree;

use std::os::unix::fs::symlink;

use common::{bare_path, fake_bin, text, write};
use doc_tree::Tree;
use serde_json::{Value, json};

const FILES: doc_tree::Files = &[
    ("docs/a.md", "# 空き\n\nディスクの空きを知らせる。\n"),
    ("tmp/note.md", "# 下書き\n\nディスクの下書き。\n"),
    ("vendor/b.md", "# 外のもの\n\nディスクの別の文書。\n"),
];

/// The paths of the hits of `--json`, sorted.
fn paths(found: &Value) -> Vec<&str> {
    let mut paths: Vec<&str> = found
        .as_array()
        .expect("array")
        .iter()
        .map(|hit| hit["path"].as_str().expect("path"))
        .collect();
    paths.sort_unstable();
    paths
}

#[test]
fn only_tracked_documents_outside_the_excluded_prefixes_are_searched() {
    let tree = Tree::new(FILES, "");
    write(&tree.root, "docs/untracked.md", "# 未追跡\n\nディスク。\n");
    // The default leaves out tmp/; an untracked file is not searched.
    assert_eq!(
        paths(&tree.json("doc-search", &["--json", "ディスク"])),
        ["docs/a.md", "vendor/b.md"]
    );
    // The setting replaces the default.
    tree.config("[docs]\nsearch_exclude = [\"vendor/\"]\n");
    assert_eq!(
        paths(&tree.json("doc-search", &["--json", "ディスク"])),
        ["docs/a.md", "tmp/note.md"]
    );
}

#[test]
fn a_tracked_symlink_is_not_searched() {
    let tree = Tree::new(&[("docs/a.md", "# a\n\ndisk\n")], "");
    symlink("a.md", tree.root.join("docs/link.md")).expect("symlink");
    common::git(&tree.root, &["add", "--", "docs/link.md"]);
    assert_eq!(paths(&tree.json("doc-search", &["--json", "disk"])), ["docs/a.md"]);
}

#[test]
fn the_working_tree_is_read_and_the_json_has_the_five_fields() {
    let tree = Tree::new(FILES, "");
    write(
        &tree.root,
        "docs/a.md",
        "# 空き\n\n前の行\nディスクの空きを書き替えた。\n",
    );
    assert_eq!(
        tree.json("doc-search", &["--json", "--path", "docs", "ディスク"]),
        json!([{"path": "docs/a.md", "start": 1, "end": 4, "heading": "空き", "line": "ディスクの空きを書き替えた。"}])
    );
}

#[test]
fn the_exit_code_tells_a_search_without_a_hit_from_a_run_that_could_not_search() {
    let tree = Tree::new(FILES, "");
    let none = tree.run("doc-search", &["tmux"]);
    assert_eq!(none.status.code(), Some(0), "{}", text(&none.stderr));
    assert_eq!(text(&none.stdout), "該当する節は無い\n");
    assert_eq!(tree.json("doc-search", &["--json", "tmux"]), json!([]));
    // Nothing is searched under the path: 1.
    for path in ["no-such", "tmp"] {
        let out = tree.run("doc-search", &["--path", path, "ディスク"]);
        assert_eq!(out.status.code(), Some(1), "{path}");
        assert!(out.stdout.is_empty(), "{path}: {}", text(&out.stdout));
    }
    // Usage errors: 2.
    for args in [&[][..], &["--limit", "0", "ディスク"], &["--bogus-flag", "ディスク"]] {
        let out = tree.run("doc-search", args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn a_word_that_starts_with_a_hyphen_is_searched_after_two_hyphens() {
    let tree = Tree::new(&[("a.md", "# a\n\nrun it with --force\n")], "");
    assert_eq!(paths(&tree.json("doc-search", &["--json", "--", "--force"])), ["a.md"]);
}

// With Sudachi chosen but no dictionary that can be used, the search goes on with the pairs: stdout and the exit code
// stay as they are, and one line on stderr says why. The default says nothing.
#[test]
fn without_a_usable_dictionary_the_search_goes_on_and_says_why() {
    let tree = Tree::new(FILES, "");
    let args = ["--json", "--path", "docs", "ディスク"];
    let plain = tree.run("doc-search", &args);
    assert_eq!(text(&plain.stderr), "");

    tree.config("[docs]\nsearch_tokenizer = \"sudachi\"\n");
    let absent = tree.run("doc-search", &args);
    assert_eq!(absent.status.code(), Some(0));
    assert_eq!(text(&absent.stdout), text(&plain.stdout));
    assert_eq!(
        text(&absent.stderr),
        "Sudachi の辞書が無いので、2 文字ずつの語で検索した。辞書をインストールする: harness install\n"
    );

    // mise says the dictionary is there, but the file is not one.
    let place = tree.scratch.path.join("dictionary");
    write(&place, "system_small.dic", "not a dictionary");
    let bin = tree.scratch.path.join("bin");
    fake_bin(&bin, "mise", &format!("echo '{}'", place.display()));
    let path = format!("{}:{}", bin.display(), bare_path(&tree.scratch.path));
    let broken = tree.run_env("doc-search", &args, &[("PATH", path)]);
    assert_eq!(broken.status.code(), Some(0));
    assert_eq!(text(&broken.stdout), text(&plain.stdout));
    assert!(
        text(&broken.stderr).starts_with("Sudachi の辞書を読めないので、2 文字ずつの語で検索した（"),
        "{}",
        text(&broken.stderr)
    );

    tree.config("[docs]\nsearch_tokenizer = \"mecab\"\n");
    let unknown = tree.run("doc-search", &args);
    assert_eq!(unknown.status.code(), Some(0));
    assert_eq!(text(&unknown.stdout), text(&plain.stdout));
    assert!(text(&unknown.stderr).contains("mecab"), "{}", text(&unknown.stderr));
}

#[test]
fn outside_a_git_repository_it_cannot_search() {
    let tree = Tree::new(FILES, "");
    std::fs::remove_dir_all(tree.root.join(".git")).expect(".git");
    let out = tree.run("doc-search", &["ディスク"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
}
