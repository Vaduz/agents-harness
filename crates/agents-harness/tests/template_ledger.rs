//! Decision table for template-ledger (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定).
//!
//! In a temporary directory it builds a stand-in for the harness repository (a git clone that holds only the crate's
//! Cargo.toml and the ledger) and launches template-ledger of the built binary. It does not use the network. It holds failing examples and passing
//! examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). The rules for reading
//! and writing the ledger and the record are checked by the crate's unit tests
//! (crates/agents-harness/src/delivery/template_ledger.rs).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::subcommand::{expect_exit, harness_repo, run_in_real_repo, run_subcommand};
use common::{Scratch, git, text, write};

const LEDGER: &str = "src/agents_harness/harness-template.toml";
const PLACE: &str = "src/agents_harness/template";
const WHO: [&str; 4] = [
    "-c",
    "user.email=template-ledger@example.invalid",
    "-c",
    "user.name=template-ledger",
];

/// A ledger with 3 units (file, directory, conditional). The head line is a description written by hand (to check that
/// it survives a rewrite).
const UNITS: &str = "# 手で書いた説明\n\
[[unit]]\nname = \"readme\"\ndescription = \"README\"\npaths = [\"README.md\"]\n\n\
[[unit]]\nname = \"skill-a\"\ndescription = \"skill\"\npaths = [\".agents/skills/a/\"]\n\n\
[[unit]]\nname = \"node\"\ndescription = \"Node\"\npaths = [\"tsconfig.json\"]\nwhen = \"node\"\n";

/// Launches git with a fixed author, without reading the user's git settings.
fn g(root: &Path, args: &[&str]) -> Output {
    let mut all: Vec<&str> = WHO.to_vec();
    all.extend_from_slice(args);
    git(root, &all)
}

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "template-ledger", args)
}

/// The blob name of that path in the version sequence `[history.ja]` of the source text in the ledger (newest first).
fn versions(root: &Path, rel: &str) -> Vec<String> {
    let table: toml::Table = fs::read_to_string(root.join(LEDGER)).unwrap().parse().unwrap();
    table["history"]["ja"][rel]
        .as_array()
        .unwrap_or_else(|| panic!("{rel} is not in history"))
        .iter()
        .map(|blob| blob.as_str().unwrap().to_string())
        .collect()
}

fn stored(root: &Path, rel: &str) -> PathBuf {
    root.join(PLACE).join(format!("{rel}.seed"))
}

/// Writes the bundled seeds of the stand-in (the files the units of `UNITS` name) into the bundle location.
fn write_seeds(root: &Path) {
    write(root, &format!("{PLACE}/README.md.seed"), "v3\n");
    write(root, &format!("{PLACE}/.agents/skills/a/SKILL.md.seed"), "s2\n");
    write(root, &format!("{PLACE}/tsconfig.json.seed"), "{}\n");
}

#[test]
fn check_and_update_round_trip() {
    let scratch = Scratch::new("template-ledger");
    let root = harness_repo(&scratch, &[(LEDGER, UNITS)]);
    write_seeds(&root);

    // Failing example: before git add, it is not counted as bundled (build.rs bundles only tracked files).
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(!out.contains("合っている"), "{out}");

    // Failing example: after git add, the ledger has no history yet, so it does not match.
    g(&root, &["add", "--", PLACE]);
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(out.contains("history.ja に README.md が無い"), "{out}");

    // Passing example: running with no argument adds the bundled content at the head, and then it matches. The
    // units and descriptions written by hand remain.
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("先頭に追加した: README.md"), "{out}");
    assert!(out.contains("合っている（単位 3 個・同梱 3 個）"), "{out}");
    let readme = text(&g(&root, &["hash-object", "--", &format!("{PLACE}/README.md.seed")]).stdout)
        .trim()
        .to_string();
    assert_eq!(versions(&root, "README.md"), vec![readme.clone()]);
    assert_eq!(versions(&root, ".agents/skills/a/SKILL.md").len(), 1);
    assert_eq!(versions(&root, "tsconfig.json").len(), 1);
    assert!(fs::read_to_string(root.join(LEDGER)).unwrap().starts_with(UNITS));
    expect_exit(&run(&root, &["--check"]), 0);

    // Failing example: a seed was fixed and the ledger was not updated.
    fs::write(stored(&root, "README.md"), "v5\n").unwrap();
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(out.contains("history.ja の README.md: 先頭が同梱する今の中身"), "{out}");
    // Passing example: adding at the head with no argument makes it match, and the earlier version stays below it.
    expect_exit(&run(&root, &[]), 0);
    let now = text(&g(&root, &["hash-object", "--", &format!("{PLACE}/README.md.seed")]).stdout)
        .trim()
        .to_string();
    assert_eq!(versions(&root, "README.md"), vec![now, readme]);
    assert!(fs::read_to_string(root.join(LEDGER)).unwrap().starts_with(UNITS));
    expect_exit(&run(&root, &["--check"]), 0);
    // Passing example: running with no argument on a ledger that matches does not change the ledger.
    let before = fs::read_to_string(root.join(LEDGER)).unwrap();
    expect_exit(&run(&root, &[]), 0);
    assert_eq!(fs::read_to_string(root.join(LEDGER)).unwrap(), before);

    // Failing example: a file without the marker is tracked in the bundle location.
    write(&root, &format!("{PLACE}/notes.md"), "x\n");
    g(&root, &["add", "--", &format!("{PLACE}/notes.md")]);
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(out.contains("template/notes.md: 名前に .seed が付いていない"), "{out}");
}

#[test]
fn usage_and_place_errors() {
    let scratch = Scratch::new("template-ledger-usage");
    let root = harness_repo(&scratch, &[(LEDGER, UNITS)]);
    // Failing example: a usage error. `--import` is one of them, because the path that took in the seeds from a
    // checkout of the template was removed.
    for args in [&["--import"][..], &["--import", "x"], &["--check", "x"], &["--what"]] {
        let done = run(&root, args);
        expect_exit(&done, 2);
        assert!(text(&done.stderr).contains("使い方: template-ledger"), "{args:?}");
    }
    // Failing example: a clone that is not the harness repository (the rule for the cli's development subcommands).
    let plain = scratch.path.join("plain");
    fs::create_dir_all(&plain).unwrap();
    g(&plain, &["init", "-q", "-b", "main", "."]);
    let done = run(&plain, &["--check"]);
    expect_exit(&done, 2);
    // Failing example: there is no ledger, or it cannot be read.
    fs::remove_file(root.join(LEDGER)).unwrap();
    let done = run(&root, &["--check"]);
    expect_exit(&done, 1);
    assert!(
        text(&done.stderr).contains("harness-template.toml が読めない"),
        "{}",
        text(&done.stderr)
    );
    write(&root, LEDGER, "[[unit]]\nname = \"a\"\n");
    let done = run(&root, &["--check"]);
    expect_exit(&done, 1);
    assert!(
        text(&done.stderr).contains("description が無い"),
        "{}",
        text(&done.stderr)
    );
    // Failing example: a ledger with no units (it does not turn green with 0 targets).
    write(&root, LEDGER, "# 空\n");
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(out.contains("単位が 1 つも無い"), "{out}");
}

/// The bundled name of that path in the location of seed translations (`locales/en/template/` in the package).
fn stored_en(root: &Path, rel: &str) -> PathBuf {
    root.join("src/agents_harness/locales/en/template")
        .join(format!("{rel}.seed"))
}

#[test]
fn translations_and_seed_links_are_checked() {
    // The version sequence is per (path, language). The links of a seed are checked on a clone
    // built per language (the delivered files and the seed; the translation of that language if there is one). The clone
    // is built from the working tree.
    let scratch = Scratch::new("template-ledger-langs");
    let root = harness_repo(&scratch, &[(LEDGER, UNITS)]);
    write(
        &root,
        "src/agents_harness/harness-delivery.toml",
        "[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n",
    );
    let doc = "src/agents_harness/docs/x.md";
    write(&root, doc, "# 頭\n\n# 次の節\n");
    write(
        &root,
        &format!("{PLACE}/README.md.seed"),
        "# README\n\n[x](./.agents/harness/docs/x.md#次の節)\n",
    );
    write(&root, &format!("{PLACE}/.agents/skills/a/SKILL.md.seed"), "s\n");
    write(&root, &format!("{PLACE}/tsconfig.json.seed"), "{}\n");
    g(&root, &["add", "-A"]);

    // Passing example: creating the version sequence of the source text makes it match. There is no seed translation,
    // so only the clone of the source language is checked.
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("seed のリンク（ja）: 1 個をチェックした"), "{out}");
    assert!(!out.contains("（en）"), "{out}");
    assert!(out.contains("合っている（単位 3 個・同梱 3 個）"), "{out}");

    // Failing example: fixing a heading of a delivered document breaks a link of the seed (checked even for a change to
    // a document only, and even before git add).
    write(&root, doc, "# 頭\n\n# 改めた節\n");
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(
        out.contains(
            "seed のリンク（ja）: README.md:3: ./.agents/harness/docs/x.md#次の節 → .agents/harness/docs/x.md に見出し #次の節 が無い"
        ),
        "{out}"
    );
    write(&root, doc, "# 頭\n\n# 次の節\n");
    expect_exit(&run(&root, &["--check"]), 0);

    // Failing example: a translation was added and the version sequence of that language was not added.
    let readme_en = stored_en(&root, "README.md");
    let en_body = "# README\n\n[x](./.agents/harness/docs/x.md#next-section)\n";
    write(&root, "src/agents_harness/locales/en/template/README.md.seed", en_body);
    write(
        &root,
        "src/agents_harness/locales/en/docs/x.md",
        "# Head\n\n# Next section\n",
    );
    g(&root, &["add", "-A"]);
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(out.contains("history.en に README.md が無い"), "{out}");

    // Passing example: adding the version sequence of en with no argument makes it match. Links are also checked on the
    // en clone (translated documents and translated seeds).
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("先頭に追加した: README.md（en の訳）"), "{out}");
    assert!(out.contains("seed のリンク（en）: 1 個をチェックした"), "{out}");
    assert!(out.contains("合っている（単位 3 個・同梱 3 個・訳 1 個）"), "{out}");
    let ledger = fs::read_to_string(root.join(LEDGER)).unwrap();
    assert!(ledger.contains("\n[history.en]\n\"README.md\" = [\n"), "{ledger}");
    assert_eq!(
        versions(&root, "README.md").len(),
        1,
        "the list for the original text does not change"
    );

    // Failing example: a translated seed still points to a heading of the source text (it does not reach, because the
    // translated document is delivered to the en clone).
    fs::write(&readme_en, "# README\n\n[x](./.agents/harness/docs/x.md#次の節)\n").unwrap();
    let out = expect_exit(&run(&root, &[]), 1);
    assert!(
        out.contains("seed のリンク（en）: README.md:3: ./.agents/harness/docs/x.md#次の節 → .agents/harness/docs/x.md に見出し #次の節 が無い"),
        "{out}"
    );
    fs::write(&readme_en, en_body).unwrap();
    expect_exit(&run(&root, &[]), 0);

    // Failing example: a translation with no source text at the same path, and a file without the marker in the
    // translation location.
    write(&root, "src/agents_harness/locales/en/template/LICENSE.seed", "x\n");
    write(&root, "src/agents_harness/locales/en/template/notes.md", "x\n");
    g(&root, &["add", "-A"]);
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(
        out.contains("LICENSE（en の訳）: 同じパスの原文の seed が無い"),
        "{out}"
    );
    assert!(
        out.contains("locales/en/template/notes.md: 名前に .seed が付いていない"),
        "{out}"
    );
}

#[test]
fn seed_index_covers_delivered_doc_headings() {
    // Checks, on a clone built per language, whether the seed's table of contents (AGENTS.md)
    // points to all level-1 headings of the delivered documents. It fails when a level-1 heading is added to a delivered
    // document and not added to the table of contents, and passes when it is added to the table of contents. A new
    // heading of level 2 needs no row.
    let scratch = Scratch::new("template-ledger-index");
    let units = format!("{UNITS}\n[[unit]]\nname = \"agents-md\"\ndescription = \"目次\"\npaths = [\"AGENTS.md\"]\n");
    let root = harness_repo(&scratch, &[(LEDGER, &units)]);
    write(
        &root,
        "src/agents_harness/harness-delivery.toml",
        "[[deliver]]\nfrom = \"docs/\"\nto = \".agents/harness/docs/\"\n",
    );
    let doc = "src/agents_harness/docs/x.md";
    write(&root, doc, "# 頭\n\n# 次の節\n");
    let agents =
        "# 目次\n\n（→ [x](./.agents/harness/docs/x.md#頭)）\n\n- [次の節](./.agents/harness/docs/x.md#次の節)\n";
    let agents_seed = stored(&root, "AGENTS.md");
    write(&root, &format!("{PLACE}/AGENTS.md.seed"), agents);
    write(&root, &format!("{PLACE}/README.md.seed"), "# README\n");
    write(&root, &format!("{PLACE}/.agents/skills/a/SKILL.md.seed"), "s\n");
    write(&root, &format!("{PLACE}/tsconfig.json.seed"), "{}\n");
    g(&root, &["add", "-A"]);

    // Passing example: the table of contents points to all headings of the delivered documents.
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("seed の目次（ja）: 見出し 2 個をチェックした"), "{out}");

    // Passing example: a `##` added to a delivered document asks for no row.
    write(&root, doc, "# 頭\n\n## 深い節\n\n# 次の節\n");
    let out = expect_exit(&run(&root, &["--check"]), 0);
    assert!(out.contains("seed の目次（ja）: 見出し 2 個をチェックした"), "{out}");

    // Failing example: `#` was added to a delivered document and was not added to the table of contents (checked even
    // for a change to a document only, and even before git add).
    write(&root, doc, "# 頭\n\n# 次の節\n\n# 足した節\n");
    let out = expect_exit(&run(&root, &["--check"]), 1);
    assert!(
        out.contains(
            "seed の目次（ja）: AGENTS.md が .agents/harness/docs/x.md の見出し「足した節」（#足した節）を指していない"
        ),
        "{out}"
    );

    // Passing example: adding it to the table of contents makes it pass.
    fs::write(
        &agents_seed,
        format!("{agents}- [足した節](./.agents/harness/docs/x.md#足した節)\n"),
    )
    .unwrap();
    g(&root, &["add", "-A"]);
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("seed の目次（ja）: 見出し 3 個をチェックした"), "{out}");

    // Failing example: it is also checked on the en clone (translated documents and translated seeds). The translated
    // table of contents does not point to a heading in the translated document.
    write(
        &root,
        "src/agents_harness/locales/en/docs/x.md",
        "# Head\n\n## Deeper section\n\n# Next section\n\n# Added section\n",
    );
    let en_agents = "# Contents\n\n(→ [x](./.agents/harness/docs/x.md#head))\n\n- [Next section](./.agents/harness/docs/x.md#next-section)\n";
    let en_seed = stored_en(&root, "AGENTS.md");
    write(
        &root,
        "src/agents_harness/locales/en/template/AGENTS.md.seed",
        en_agents,
    );
    g(&root, &["add", "-A"]);
    let out = expect_exit(&run(&root, &[]), 1);
    assert!(
        out.contains(
            "seed の目次（en）: AGENTS.md が .agents/harness/docs/x.md の見出し「Added section」（#added-section）を指していない"
        ),
        "{out}"
    );
    assert!(!out.contains("seed の目次（ja）: AGENTS.md が"), "{out}");

    // Passing example: adding it to the translated table of contents makes it pass.
    fs::write(
        &en_seed,
        format!("{en_agents}- [Added section](./.agents/harness/docs/x.md#added-section)\n"),
    )
    .unwrap();
    g(&root, &["add", "-A"]);
    let out = expect_exit(&run(&root, &[]), 0);
    assert!(out.contains("seed の目次（en）: 見出し 3 個をチェックした"), "{out}");
}

#[test]
fn real_ledger_matches_the_bundled_seeds() {
    // The real ledger of this repository (src/agents_harness/harness-template.toml) and the bundle location do not
    // contradict. If a seed is fixed and template-ledger is not run, this fails (the test step of check
    // --harness).
    let scratch = Scratch::new("template-ledger-real");
    let done = run_in_real_repo(&scratch, &["template-ledger", "--check"]);
    let out = expect_exit(&done, 0);
    assert!(out.contains("マニフェストと同梱は合っている"), "{out}");
}

#[test]
fn real_ledger_has_a_node_conditioned_unit() {
    // The real ledger has a unit whose condition is node. (b) of check-derived checks that a unit that applies only
    // once package.json is placed exists (the unit name is decided by the ledger of the given executable), so that counterpart is checked here to be in the ledger.
    let text = fs::read_to_string(common::repo_root().join(LEDGER)).expect("the ledger");
    let table: toml::Table = text.parse().expect("the TOML of the ledger");
    let units = table
        .get("unit")
        .and_then(|value| value.as_array())
        .expect("[[unit]] of the ledger");
    let node: Vec<&str> = units
        .iter()
        .filter(|unit| unit.get("when").and_then(|when| when.as_str()) == Some("node"))
        .filter_map(|unit| unit.get("name").and_then(|name| name.as_str()))
        .collect();
    assert!(node.contains(&"node"), "units with the apply condition node: {node:?}");
}
