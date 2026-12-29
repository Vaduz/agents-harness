//! The kinds that delivered files always include, and matching them against the derived repository's clone (→
//! docs/distribution.md#派生リポジトリが持つもの).
//!
//! The kinds that delivered files always include (`FILES`, `TREES`, `SKILLS`, `LINKS`, `MERGED`) are held separately from
//! the list (`list`), so that a gap in the list is caught on grounds other than the list
//! (→ docs/decisions/delivery.md#届けるファイルの一覧の欠けは一覧とは別に宣言した必ず含む種類と照合して落とす). If the list were the source of truth and the check
//! guarded the list, anything removed from the list would look like only "fewer things to deliver", and the role
//! prompts and the git hooks would silently disappear from derived repositories (measured on 2026-09-27: a form in which the
//! check stays green even with 0 targets → src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
//!
//! There are 3 kinds of grounds, and none of them reads the list.
//!
//! - Files read at fixed paths (`FILES`). The bootstrap (named by the git hooks, CI, and the wiring), the Codex wiring
//!   (read through `.codex/hooks.json`), the tool declaration (mise conf.d), and the Node fragment (named by the Node
//!   steps in the derived repository's README →
//!   docs/decisions/delivery.md#node-の断片は届けるファイルとして-agentsharness-に置く).
//! - That everything inside the locations in the package is delivered (`TREES`). The documents, the role prompts, and
//!   the git hooks. Which files are needed is decided by the contents of the package, so removing a whole clone from the
//!   list shows all of its contents as missing.
//! - Named skills (`SKILLS`; the 3 harness skills that are delivered), symlinks of the host entry points (`LINKS`), and
//!   the keys of the merged wiring (`MERGED`).
//!
//! When adding or removing a kind, fix this and the list together; the aim is to fail when only the list is fixed. The rule
//! for what is delivered at all is in docs/distribution.md#派生リポジトリが持つもの.

use std::fs;
use std::path::Path;

use super::walk_bundled;
use crate::{data, githooks, msg};

/// Files read at fixed paths (path in the derived repository's clone → kind).
pub const FILES: &[(&str, &str)] = &[
    (githooks::ENTRY, "bootstrap"),
    (".agents/hooks.json", "Codex のフックの設定"),
    (".config/mise/conf.d/harness-tools.toml", "ツールの宣言"),
    (".agents/harness/package.fragment.json", "Node の断片"),
    (".agents/harness/tmuxp.yaml", "tmux の配置"),
];
/// Locations inside the package → (destination, kind). Everything inside must be delivered.
pub const TREES: &[(&str, &str, &str)] = &[
    ("docs", ".agents/harness/docs", "ハーネスの文書"),
    ("prompts", ".agents/harness/prompts", "役割プロンプト"),
    ("githooks", githooks::HOOKS_DIR, "git のフック"),
];
/// Human-facing names of the kinds. The kind names in the table are also identifiers (a development subcommand matches
/// against them), so no translation is placed in the table; they are put into the display language here when output. In
/// Japanese they equal the names in the table (a unit test checks this).
fn kind_label(kind: &str) -> String {
    match kind {
        "Codex のフックの設定" => msg!("delivery.kind.codex_wiring", "Codex のフックの設定"),
        "ツールの宣言" => msg!("delivery.kind.tools", "ツールの宣言"),
        "Node の断片" => msg!("delivery.kind.node_fragment", "Node の断片"),
        "tmux の配置" => msg!("delivery.kind.tmuxp", "tmux の配置"),
        "ハーネスの文書" => msg!("delivery.kind.docs", "ハーネスの文書"),
        "役割プロンプト" => msg!("delivery.kind.prompts", "役割プロンプト"),
        "git のフック" => msg!("delivery.kind.githooks", "git のフック"),
        other => other.to_string(),
    }
}

/// Skills to deliver (names under skills/ in the package).
pub const SKILLS: &[&str] = &["_template", "doc-link-audit", "tmp-workspace"];
/// Symlinks of the host entry points (path in the derived repository's clone → what the link points to).
pub const LINKS: &[(&str, &str)] = &[
    (".claude/skills", "../.agents/skills"),
    (".codex/hooks.json", "../.agents/hooks.json"),
];
/// Wiring to merge (path in the derived repository's clone → keys the harness owns).
pub const MERGED: &[(&str, &[&str])] = &[(
    CLAUDE_SETTINGS,
    &[
        "hooks",
        "env",
        "autoMemoryEnabled",
        "permissions.allow",
        "permissions.deny",
    ],
)];
/// Where Claude's settings (the wiring the harness merges into) sit, relative to the root.
pub const CLAUDE_SETTINGS: &str = ".claude/settings.json";
pub const CLAUDE_WIRING: &str = "wiring/claude-settings.json";
/// Subcommands wired into permissions.allow (→ docs/decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける). For all of them, the wiring holds both the form that calls by name (`Bash(harness <subcommand>:*)`) and the
/// form that calls the bootstrap by path. The version that renamed the bootstrap (v1.1.0) and the next v1.2.0
/// also held the form that calls by the previous path (`githooks::PREVIOUS_ENTRIES`); in v1.3.0 it was removed from the
/// wiring and added to `RETIRED_ALLOW`
/// (→ docs/decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる).
pub const ALLOW_SUBCOMMANDS: &[&str] = &[
    "install",
    "sync",
    "version",
    "restart",
    "doctor",
    "docs",
    "markup",
    "terms",
    "claims",
    "drift",
    "lint",
    "ts-syntax",
    "tmp-owners",
    // Read-only: lists the live agent sessions (the user's decision, 2026-10-16; → docs/watch-design.md#範囲と構成).
    // `watch` is not here: it can run merge, `claude -p`, and `claude update`.
    "sessions",
    // Adds and removes Worker panes within the range of the settings, and lists them (the user's decision, 2026-10-31; → docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).
    // The launch line is built from the committed `[launch]` and the layout file is not read, as with `restart`, so no command that a config names is run.
    "workers",
    // Sends, reads and lists messages between agent sessions (Claude and Codex) (the user's decision, 2026-11-02). What is typed into another pane is one fixed
    // notice line that harness builds, never the body, and only when that session is idle
    // (→ docs/decisions/message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ).
    "message",
    // Ranks the sections of the tracked documents against the words of a query, and stores nothing (the user's decision,
    // 2026-12-07; → docs/decisions/search.md#harness-doc-search-を通す許可の規則は-2-つの形を配線で届ける).
    "doc-search",
];

/// The value of a key of the form `a.b`. None if an intermediate is not a table or the key is missing. A JSON null
/// value is also None (not distinguished from "missing").
pub fn get_path<'a>(data: &'a serde_json::Value, key: &str) -> Option<&'a serde_json::Value> {
    key.split('.')
        .try_fold(data, |node, part| node.as_object()?.get(part))
        .filter(|value| !value.is_null())
}

/// Truthiness of a value (missing, null, empty, 0, and false are false).
fn truthy(value: Option<&serde_json::Value>) -> bool {
    match value {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(flag)) => *flag,
        Some(serde_json::Value::Number(number)) => number.as_f64().is_some_and(|n| n != 0.0),
        Some(serde_json::Value::String(text)) => !text.is_empty(),
        Some(serde_json::Value::Array(items)) => !items.is_empty(),
        Some(serde_json::Value::Object(map)) => !map.is_empty(),
    }
}

fn read_json(path: &Path) -> serde_json::Value {
    fs::read(path)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()))
}

/// The form in which an item of the list appears in a message (a string as it is; others in JSON form).
fn item_text(item: &serde_json::Value) -> String {
    item.as_str().map_or_else(|| item.to_string(), str::to_string)
}

/// What of the contents of the package location `source` has not arrived under `dest` in the clone.
fn tree_lacking(root: &Path, source: &str, dest: &str) -> Vec<String> {
    walk_bundled(source)
        .into_iter()
        .filter(|rel| !root.join(dest).join(rel).is_file())
        .map(|rel| format!("{dest}/{rel}"))
        .collect()
}

/// Of the always-included kinds, what has not arrived in the clone (kind and path). Empty if all are present.
///
/// The stages follow the order of the tables above, and the lines are joined in that order: the files read at fixed paths
/// (`missing_files`), the trees (`missing_trees`), the skills (`missing_skills`), the symlinks of the host entry points
/// (`missing_links`), then the keys of the merged wiring (`missing_merged`). Each stage reads only the clone and the
/// package, and does not depend on another stage.
pub fn missing(root: &Path) -> Vec<String> {
    let mut out = missing_files(root);
    out.extend(missing_trees(root));
    out.extend(missing_skills(root));
    out.extend(missing_links(root));
    out.extend(missing_merged(root));
    out
}

/// The files read at fixed paths (`FILES`) that are not a file in the clone, one line each.
fn missing_files(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, kind) in FILES {
        if !root.join(rel).is_file() {
            out.push(msg!(
                "delivery.missing_file",
                "{kind}（{path}）",
                kind = kind_label(kind),
                path = rel
            ));
        }
    }
    out
}

/// The trees (`TREES`) with a file that has not arrived, one line each (the first lacking path and how many more).
fn missing_trees(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (source, dest, kind) in TREES {
        let lacking = tree_lacking(root, source, dest);
        if let Some(line) = tree_line(kind, &lacking) {
            out.push(line);
        }
    }
    out
}

/// The line for a tree whose lacking paths are `lacking`: the first path, and the count of the rest if there are any.
/// None if nothing lacks.
fn tree_line(kind: &str, lacking: &[String]) -> Option<String> {
    let first = lacking.first()?;
    let more = if lacking.len() > 1 {
        msg!("delivery.more", " ほか {count} 件", count = lacking.len() - 1)
    } else {
        String::new()
    };
    Some(msg!(
        "delivery.missing_tree",
        "{kind}（{first}{more}）",
        kind = kind_label(kind),
        first = first,
        more = more
    ))
}

/// The skills (`SKILLS`) that have not arrived, one line each.
fn missing_skills(root: &Path) -> Vec<String> {
    SKILLS.iter().filter_map(|name| skill_line(root, name)).collect()
}

/// The line for the skill `name` if it has not arrived: the package's own location when the package holds nothing under
/// that name, otherwise the first lacking path in the clone. None if all of it has arrived.
fn skill_line(root: &Path, name: &str) -> Option<String> {
    let source = format!("skills/{name}");
    let present = !walk_bundled(&source).is_empty();
    let lacking = if present {
        tree_lacking(root, &source, &format!(".agents/skills/{name}"))
    } else {
        vec![source.clone()]
    };
    let first = lacking.first()?;
    Some(msg!(
        "delivery.missing_skill",
        "skill {name}（{first}）",
        name = name,
        first = first
    ))
}

/// The symlinks of the host entry points (`LINKS`) that are not a symlink with the expected content, one line each.
fn missing_links(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (rel, target) in LINKS {
        if !is_linked(root, rel, target) {
            out.push(msg!(
                "delivery.missing_link",
                "ホストのエントリーポイントの symlink（{path} → {target}）",
                path = rel,
                target = target
            ));
        }
    }
    out
}

/// Whether `rel` in the clone is a symlink whose content is `target`.
fn is_linked(root: &Path, rel: &str, target: &str) -> bool {
    let path = root.join(rel);
    fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink())
        && fs::read_link(&path).is_ok_and(|found| found.as_os_str() == target)
}

/// The keys of the merged wiring (`MERGED`) that the clone lacks, one line each. The wiring the package holds is read once
/// and compared with the file of the clone.
fn missing_merged(root: &Path) -> Vec<String> {
    let wiring = data::text(CLAUDE_WIRING)
        .and_then(|text| serde_json::from_str(text).ok())
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));
    let mut out = Vec::new();
    for (rel, keys) in MERGED {
        let found = read_json(&root.join(rel));
        for key in *keys {
            if let Some(line) = merged_line(rel, key, get_path(&found, key), get_path(&wiring, key)) {
                out.push(line);
            }
        }
    }
    out
}

/// The line for one key of the merged wiring, given its `value` in the clone and what the package wants (`want`).
/// `hooks` and `env` must be non-empty, and `hooks` must also hold the entry that starts the bootstrap. For the other keys
/// the key must exist, and if the package wants a list, every item of it must be in the list of the clone. None if the key
/// is as wanted.
fn merged_line(
    rel: &str,
    key: &str,
    value: Option<&serde_json::Value>,
    want: Option<&serde_json::Value>,
) -> Option<String> {
    if matches!(key, "hooks" | "env") {
        if !truthy(value) {
            return Some(merged_key(rel, key));
        }
        if key == "hooks" && !value.is_some_and(|value| value.to_string().contains(githooks::ENTRY)) {
            return Some(msg!(
                "delivery.merged_no_bootstrap",
                "マージする設定（{path} の hooks に bootstrap を起動する項目が無い）",
                path = rel
            ));
        }
        return None;
    }
    if value.is_none() {
        return Some(merged_key(rel, key));
    }
    let Some(serde_json::Value::Array(wanted)) = want else {
        return None;
    };
    let have = value.and_then(serde_json::Value::as_array);
    let item = wanted
        .iter()
        .find(|item| !have.is_some_and(|have| have.contains(item)))?;
    Some(msg!(
        "delivery.merged_missing_item",
        "マージする設定（{path} の {key} にハーネスの項目 {item} が無い）",
        path = rel,
        key = key,
        item = item_text(item)
    ))
}

/// One line for when a key of the merged wiring is missing (or empty).
fn merged_key(rel: &str, key: &str) -> String {
    msg!(
        "delivery.merged_key",
        "マージする設定（{path} の {key}）",
        path = rel,
        key = key
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    // The display name of a kind is, in Japanese, the same as the name in the table (if the name in the table is fixed
    // and the translation side is forgotten, the Japanese output changes).
    #[test]
    fn kind_labels_match_the_tables_in_japanese() {
        for (_, kind) in FILES {
            assert_eq!(kind_label(kind), *kind);
        }
        for (_, _, kind) in TREES {
            assert_eq!(kind_label(kind), *kind);
        }
    }

    // A tree line names the first lacking path, and counts the rest only when there are more.
    #[test]
    fn tree_line_names_the_first_and_counts_the_rest() {
        assert_eq!(tree_line("役割プロンプト", &[]), None);
        let one = tree_line("役割プロンプト", &strings(&[".agents/harness/prompts/a.md"])).expect("1 entry");
        assert!(one.contains(".agents/harness/prompts/a.md") && !one.contains('1'));
        let three =
            tree_line("役割プロンプト", &strings(&[".agents/harness/prompts/a.md", "b", "c"])).expect("3 entries");
        assert!(three.contains(".agents/harness/prompts/a.md") && three.contains('2'));
    }

    // A skill the package does not hold is reported by its location in the package; a skill with a lacking file by that
    // file of the clone; a skill whose files have all arrived is not reported.
    #[test]
    fn skill_line_reports_only_what_has_not_arrived() {
        let dir = crate::tempdir::TempDir::new("skill-line").expect("temp directory");
        let line = skill_line(&dir.path, "no-such-skill").expect("not in the package");
        assert!(line.contains("skills/no-such-skill"));
        let line = skill_line(&dir.path, "_template").expect("not in the clone");
        assert!(line.contains(".agents/skills/_template/"));
        for rel in walk_bundled("skills/_template") {
            let path = dir.path.join(".agents/skills/_template").join(rel);
            fs::create_dir_all(path.parent().expect("parent")).expect("create");
            fs::write(path, "").expect("write");
        }
        assert_eq!(skill_line(&dir.path, "_template"), None);
    }

    // Only a symlink with the expected content counts as linked: a missing path, a plain file, and a link to somewhere
    // else do not.
    #[test]
    fn is_linked_needs_a_symlink_with_the_expected_content() {
        let dir = crate::tempdir::TempDir::new("is-linked").expect("temp directory");
        assert!(!is_linked(&dir.path, "entry", "../target"));
        fs::write(dir.path.join("entry"), "").expect("write");
        assert!(!is_linked(&dir.path, "entry", "../target"));
        fs::remove_file(dir.path.join("entry")).expect("remove");
        std::os::unix::fs::symlink("../other", dir.path.join("entry")).expect("link");
        assert!(!is_linked(&dir.path, "entry", "../target"));
        fs::remove_file(dir.path.join("entry")).expect("remove");
        std::os::unix::fs::symlink("../target", dir.path.join("entry")).expect("link");
        assert!(is_linked(&dir.path, "entry", "../target"));
    }

    // `hooks` and `env` must be non-empty, and `hooks` must hold the entry that starts the bootstrap; the other keys must
    // exist and hold every item of the list the package wants.
    #[test]
    fn merged_line_checks_each_kind_of_key() {
        let entry = serde_json::json!({ "hooks": [{ "command": githooks::ENTRY }] });
        let other = serde_json::json!({ "hooks": [{ "command": "other" }] });
        let none = serde_json::json!({});
        assert!(merged_line("f", "hooks", None, None).is_some());
        assert!(merged_line("f", "hooks", Some(&none), None).is_some());
        let no_bootstrap = merged_line("f", "hooks", Some(&other), None).expect("no bootstrap");
        assert!(no_bootstrap.contains("bootstrap"));
        assert_eq!(merged_line("f", "hooks", Some(&entry), None), None);
        assert!(merged_line("f", "env", Some(&none), None).is_some());
        assert_eq!(
            merged_line("f", "env", Some(&serde_json::json!({"A": "1"})), None),
            None
        );
        assert!(merged_line("f", "autoMemoryEnabled", None, None).is_some());
        assert_eq!(
            merged_line("f", "autoMemoryEnabled", Some(&serde_json::json!(false)), None),
            None
        );
        let want = serde_json::json!(["a", "b"]);
        let line = merged_line("f", "permissions.allow", Some(&serde_json::json!(["a"])), Some(&want)).expect("no b");
        assert!(line.contains('b'));
        assert_eq!(
            merged_line(
                "f",
                "permissions.allow",
                Some(&serde_json::json!(["b", "a", "c"])),
                Some(&want)
            ),
            None
        );
    }

    #[test]
    fn get_path_digs_tables() {
        let data: serde_json::Value = serde_json::json!({"permissions": {"allow": ["x"]}, "list": [1]});
        assert_eq!(get_path(&data, "permissions.allow"), Some(&serde_json::json!(["x"])));
        assert_eq!(get_path(&data, "list.0"), None);
        assert_eq!(get_path(&data, "nothing"), None);
        assert_eq!(
            get_path(&serde_json::json!({"a": null}), "a"),
            None,
            "null is read as absent"
        );
    }
}
