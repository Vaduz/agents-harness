//! Decision tables for the list of delivered files, the kinds that must always be included, the delivered contents, and
//! the list of seeds
//! (→ docs/decisions/delivery.md#届けるファイルの一覧の欠けは一覧とは別に宣言した必ず含む種類と照合して落とす).
//!
//! The delivered files are placed in a temporary clone using the output of the hidden subcommand `__delivery content
//! <destination>`. The rules for rewriting the named references in the delivered `.md` files
//! are checked by the crate's unit tests (src/delivery/rewrite/references.rs). Failing and passing examples are kept in pairs.

mod common;

use std::fs;
use std::path::Path;

use common::{Scratch, bare_path, bin, git_tree, json_of, repo_root, run_isolated, text, write};
use serde_json::{Value, json};

const ENTRY: &str = ".agents/harness/bin/bootstrap";
const SETTINGS: &str = ".claude/settings.json";

fn delivery(root: &Path, args: &[&str]) -> Value {
    let mut full = vec!["__delivery"];
    full.extend_from_slice(args);
    // When launching in this repository's clone, put HOME and PATH in a temporary directory (do not write to the clone).
    let scratch = Scratch::new("delivery-home");
    let env = vec![
        ("HOME", scratch.path.display().to_string()),
        ("PATH", bare_path(&scratch.path)),
    ];
    let done = run_isolated(root, &full, &env);
    assert!(
        done.status.success(),
        "__delivery {args:?} failed: {}",
        text(&done.stderr)
    );
    json_of(&done)
}

fn wiring() -> Value {
    let path = repo_root().join("src/agents_harness/wiring/claude-settings.json");
    serde_json::from_str(&fs::read_to_string(path).expect("wiring")).expect("wiring JSON")
}

/// Rules missing from the wiring's permissions.allow (for each subcommand, the form that calls by name and the form
/// that calls the bootstrap by path).
fn allow_lacking(allow: &[Value], subcommands: &[Value]) -> Vec<String> {
    subcommands
        .iter()
        .map(|name| name.as_str().unwrap())
        .flat_map(|name| [format!("Bash(harness {name}:*)"), format!("Bash({ENTRY} {name}:*)")])
        .filter(|rule| !allow.contains(&json!(rule)))
        .collect()
}

#[test]
fn wiring_allows_every_subcommand_in_both_forms() {
    let scratch = Scratch::new("delivery-allow");
    let root = git_tree(&scratch, &[]);
    let tables = delivery(&root, &["tables"]);
    let subcommands = tables["allow_subcommands"].as_array().unwrap().clone();
    let allow = wiring()["permissions"]["allow"].as_array().unwrap().clone();
    assert_eq!(allow_lacking(&allow, &subcommands), Vec::<String>::new());
    // Failing example. Lists with one rule removed each from the form that calls by name and the form that calls by
    // path.
    let path = format!("Bash({ENTRY} sync:*)");
    let broken: Vec<Value> = allow
        .into_iter()
        .filter(|rule| rule != "Bash(harness doctor:*)" && *rule != json!(path))
        .collect();
    assert_eq!(
        allow_lacking(&broken, &subcommands),
        vec![path.clone(), "Bash(harness doctor:*)".to_string()]
    );
}

#[test]
fn ledger_matches_git_modes_of_this_tree() {
    // The declaration of execute permission does not disagree with git's mode in this clone.
    let root = repo_root();
    let ledger = delivery(&root, &["ledger"]);
    let staged = common::git(&root, &["ls-files", "-s", "--", "src/agents_harness"]);
    let modes: Vec<(String, String)> = text(&staged.stdout)
        .lines()
        .filter_map(|line| {
            let (head, path) = line.split_once('\t')?;
            Some((
                path.trim_start_matches("src/agents_harness/").to_string(),
                head.split(' ').next()?.to_string(),
            ))
        })
        .collect();
    let executable: Vec<&str> = ledger["executable"]
        .as_array()
        .unwrap()
        .iter()
        .map(|rel| rel.as_str().unwrap())
        .collect();
    let files = ledger["files"].as_object().unwrap();
    assert!(files.len() > 10, "too few delivered files: {}", files.len());
    for (dest, source) in files {
        let mode = modes
            .iter()
            .find(|(path, _)| path == source.as_str().unwrap())
            .map(|(_, mode)| mode.as_str());
        let mode = mode.unwrap_or_else(|| panic!("the source file of a delivered file is not tracked: {source}"));
        assert_eq!(
            mode == "100755",
            executable.contains(&dest.as_str()),
            "the declaration of the executable permission differs from the git mode ({mode}): {dest}"
        );
    }
    for dest in &executable {
        assert!(
            files.contains_key(*dest),
            "a file declared executable is not delivered: {dest}"
        );
    }
    // The delivered contents are the package's file itself unless it is a .md.
    let scratch = Scratch::new("delivery-content");
    let tree = git_tree(&scratch, &[]);
    let done = std::process::Command::new(bin())
        .args(["__delivery", "content", ENTRY])
        .current_dir(&tree)
        .env(common::LANG_ENV, common::LANG_JA)
        .output()
        .unwrap();
    assert_eq!(
        done.stdout,
        fs::read(root.join("src/agents_harness/bin/bootstrap")).unwrap()
    );
    let done = std::process::Command::new(bin())
        .args(["__delivery", "content", "no/such"])
        .current_dir(&tree)
        .env(common::LANG_ENV, common::LANG_JA)
        .output()
        .unwrap();
    assert_eq!(
        (done.status.code(), text(&done.stderr)),
        (Some(1), "配布するファイルに無い: no/such\n".to_string())
    );
}

/// A clone in which everything in the list is placed using the output of `__delivery content`, symlinks are made, and
/// the wiring is placed as it is (a stand-in for a clone after sync).
fn delivered_tree(scratch: &Scratch) -> std::path::PathBuf {
    delivered_tree_from(git_tree(scratch, &[]))
}

/// `delivered_tree` in a clone whose `[language] repository` is `language`, which decides the language of the delivered files.
fn delivered_tree_in(scratch: &Scratch, language: &str) -> std::path::PathBuf {
    let config = format!("[language]\nrepository = \"{language}\"\n");
    delivered_tree_from(git_tree(scratch, &[(".config/agent-harness.toml", &config)]))
}

fn delivered_tree_from(root: std::path::PathBuf) -> std::path::PathBuf {
    let ledger = delivery(&root, &["ledger"]);
    for dest in ledger["files"].as_object().unwrap().keys() {
        let done = std::process::Command::new(bin())
            .args(["__delivery", "content", dest])
            .current_dir(&root)
            .env(common::LANG_ENV, common::LANG_JA)
            .output()
            .unwrap();
        assert!(done.status.success(), "{dest}");
        let path = root.join(dest);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, &done.stdout).unwrap();
    }
    for (link, target) in ledger["symlinks"].as_object().unwrap() {
        let path = root.join(link);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target.as_str().unwrap(), &path).unwrap();
    }
    write(&root, SETTINGS, &wiring().to_string());
    root
}

fn settings_with(root: &Path, change: impl Fn(&mut Value)) {
    let mut data = wiring();
    change(&mut data);
    write(root, SETTINGS, &data.to_string());
}

#[test]
fn delivered_tree_lacks_nothing() {
    let mut workers = Vec::new();
    for language in ["ja", "en"] {
        let scratch = Scratch::new("delivery-missing");
        let root = delivered_tree_in(&scratch, language);
        workers.push(delivered_tree_holds_no_source_path(&root, language));
    }
    // The two runs did read two languages.
    assert_ne!(workers[0], workers[1]);
}

/// The checks of one delivered tree. Returns its role prompt worker.md.
fn delivered_tree_holds_no_source_path(root: &Path, language: &str) -> String {
    // Passing example. Do not read false of autoMemoryEnabled as "absent".
    assert_eq!(delivery(root, &["missing"]), json!([]));
    // The delivered .md can be opened (the role prompt worker.md points to the delivered operating documents by their
    // paths).
    let worker = fs::read_to_string(root.join(".agents/harness/prompts/worker.md")).unwrap();
    assert!(
        worker.contains("`.agents/harness/docs/multi-agent.md`")
            && root.join(".agents/harness/docs/multi-agent.md").is_file()
    );
    assert!(
        !worker.contains("src/agents_harness"),
        "the harness source path remains in worker.md ({language})"
    );
    // The restart commands written with the bootstrap path of the harness repository are delivered with the path of a derived
    // repository (the Organizer's role prompt and the operating document).
    let organizer = fs::read_to_string(root.join(".agents/harness/prompts/organizer.md")).unwrap();
    assert!(
        organizer.contains("`.agents/harness/bin/bootstrap restart --worker <")
            && !organizer.contains("`harness restart --worker <"),
        "the restart command in organizer.md is not in the derived repository form ({language})"
    );
    assert!(
        !organizer.contains("src/agents_harness"),
        "the harness source path remains in organizer.md ({language})"
    );
    let sessions = fs::read_to_string(root.join(".agents/harness/docs/sessions.md")).unwrap();
    assert!(
        sessions.contains("`.agents/harness/bin/bootstrap restart --resume`"),
        "the restart command in sessions.md is not in the derived repository form ({language})"
    );
    worker
}

#[test]
fn missing_kinds_are_reported() {
    // (description, what to do to the clone, a string expected in the missing line)
    type Change = fn(&Path);
    let rows: &[(&str, Change, &str)] = &[
        (
            "remove bootstrap",
            |root| fs::remove_file(root.join(ENTRY)).unwrap(),
            "bootstrap（.agents/harness/bin/bootstrap）",
        ),
        (
            "remove two documents",
            |root| {
                fs::remove_file(root.join(".agents/harness/docs/layout.md")).unwrap();
                fs::remove_file(root.join(".agents/harness/docs/hooks.md")).unwrap();
            },
            "ハーネスの文書（.agents/harness/docs/hooks.md ほか 1 件）",
        ),
        (
            "remove a skill",
            |root| fs::remove_dir_all(root.join(".agents/skills/tmp-workspace")).unwrap(),
            "skill tmp-workspace（.agents/skills/tmp-workspace/",
        ),
        (
            "remove the symlink of the host entry point",
            |root| fs::remove_file(root.join(".claude/skills")).unwrap(),
            "ホストのエントリーポイントの symlink（.claude/skills → ../.agents/skills）",
        ),
        (
            "the symlink points to a different target",
            |root| {
                fs::remove_file(root.join(".codex/hooks.json")).unwrap();
                std::os::unix::fs::symlink("../elsewhere.json", root.join(".codex/hooks.json")).unwrap();
            },
            "ホストのエントリーポイントの symlink（.codex/hooks.json → ../.agents/hooks.json）",
        ),
        (
            "remove autoMemoryEnabled",
            |root| {
                settings_with(root, |data| {
                    data.as_object_mut().unwrap().remove("autoMemoryEnabled");
                });
            },
            "マージする設定（.claude/settings.json の autoMemoryEnabled）",
        ),
        (
            "set autoMemoryEnabled to null (null is read as absent)",
            |root| settings_with(root, |data| data["autoMemoryEnabled"] = json!(null)),
            "マージする設定（.claude/settings.json の autoMemoryEnabled）",
        ),
        (
            "remove one harness entry from deny",
            |root| {
                settings_with(root, |data| {
                    data["permissions"]["deny"].as_array_mut().unwrap().pop();
                });
            },
            "マージする設定（.claude/settings.json の permissions.deny にハーネスの項目",
        ),
        (
            "remove one harness rule from allow",
            |root| {
                settings_with(root, |data| {
                    data["permissions"]["allow"].as_array_mut().unwrap().remove(0);
                });
            },
            "マージする設定（.claude/settings.json の permissions.allow にハーネスの項目",
        ),
        (
            "hooks has no entry that launches bootstrap",
            |root| {
                settings_with(root, |data| {
                    data["hooks"] = json!({"Stop": [{"hooks": [{"type": "command", "command": "echo"}]}]});
                });
            },
            "マージする設定（.claude/settings.json の hooks に bootstrap を起動する項目が無い）",
        ),
        (
            "env is empty",
            |root| settings_with(root, |data| data["env"] = json!({})),
            "マージする設定（.claude/settings.json の env）",
        ),
        (
            "the wiring cannot be read",
            |root| write(root, SETTINGS, "{"),
            "マージする設定（.claude/settings.json の hooks）",
        ),
    ];
    for (label, change, want) in rows {
        let scratch = Scratch::new("delivery-lacking");
        let root = delivered_tree(&scratch);
        change(&root);
        let got = delivery(&root, &["missing"]);
        let lines: Vec<&str> = got
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line.as_str().unwrap())
            .collect();
        assert!(lines.iter().any(|line| line.contains(want)), "{label}: {lines:?}");
    }
}

#[test]
fn seed_is_read_from_the_template_ledger_of_the_target_tree() {
    // In the harness repository, paths in units of the template ledger inside the package.
    let got = delivery(&repo_root(), &["seed"]);
    let seed = got["seed"].as_array().unwrap();
    assert!(seed.iter().any(|entry| entry == "AGENTS.md"), "{got}");
    assert_eq!(got["is_seed"]["AGENTS.md"], json!(true));
    assert_eq!(got["is_seed"]["src/x.py"], json!(false));

    // A derived repository is not delivered the ledger, so it is empty. If one is placed, it is read, and an entry
    // ending in `/` includes what is inside it.
    let scratch = Scratch::new("delivery-seed");
    let root = git_tree(&scratch, &[]);
    assert_eq!(delivery(&root, &["seed"])["seed"], json!([]));
    write(
        &root,
        ".agents/harness/harness-template.toml",
        "[[unit]]\nname = \"github\"\ndescription = \"d\"\npaths = [\".github/\"]\n\n\
         [[unit]]\nname = \"agents-md\"\ndescription = \"d\"\npaths = [\"AGENTS.md\"]\n",
    );
    let got = delivery(&root, &["seed"]);
    assert_eq!(got["seed"], json!([".github/", "AGENTS.md"]));
    assert_eq!(
        got["is_seed"],
        json!({"AGENTS.md": true, ".github/workflows/ci.yml": true, ".github": true, "src/x.py": false})
    );
    for broken in ["[[unit]\n", "seed = [\".github/\"]\n"] {
        write(&root, ".agents/harness/harness-template.toml", broken);
        assert_eq!(
            delivery(&root, &["seed"])["seed"],
            json!([]),
            "an unreadable ledger (including the earlier manifest form) is read as empty: {broken:?}"
        );
    }
}

/// The name of the top-level tables of the tool declaration (None if it cannot be read).
fn top_tables(text: &str) -> Option<Vec<String>> {
    text.parse::<toml::Table>()
        .ok()
        .map(|table| table.keys().cloned().collect())
}

#[test]
fn delivered_tool_declarations_need_no_trust() {
    // The delivered tool declaration (.config/mise/conf.d/harness-tools.toml) has only [tools]. If [settings] or
    // similar is added, mise asks for trust of that file, and in a clone that has not trusted it, mise where and mise
    // ls end with 1, so the delivered bootstrap cannot launch harness (measured with mise 2026.8.10 and 2026.9.17. This is the reason for not placing the aggregation destination's setting here).
    let scratch = Scratch::new("delivery-tool-tables");
    let tree = git_tree(&scratch, &[]);
    let done = std::process::Command::new(bin())
        .args(["__delivery", "content", ".config/mise/conf.d/harness-tools.toml"])
        .current_dir(&tree)
        .env(common::LANG_ENV, common::LANG_JA)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", text(&done.stderr));
    let delivered = String::from_utf8(done.stdout).unwrap();
    // Passing example: the delivered contents now have only [tools].
    assert_eq!(top_tables(&delivered), Some(vec!["tools".to_string()]), "{delivered}");
    // Failing example: contents with [settings] added are not only [tools].
    let with_settings = format!("[settings]\nuse_versions_host = false\n\n{delivered}");
    assert_ne!(top_tables(&with_settings), Some(vec!["tools".to_string()]));
}
