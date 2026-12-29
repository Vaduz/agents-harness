//! Decision table for the content delivered in the settings' language, the record's `language`, `sync --check`, and the doctor
//! C33 and the reference to the setup method (`refs.setup`). It builds a git clone in a temporary directory and launches sync
//! and doctor of the built executable (mise is not used). The files that have translations are taken from this
//! repository's mapping table (`src/agents_harness/locales/en/sections.toml`)
//! (→ docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Output;

use crate::common::{self, Scratch, bare_path, repo_root, run_isolated, text, write};
use serde_json::Value;

const SETTINGS: &str = ".config/agent-harness.toml";
const RECORD: &str = ".agents/harness/harness-pin.toml";
const HOOKS: &str = ".agents/harness/docs/hooks.md";
const RULES: &str = ".agents/harness/docs/agent-rules.md";
const BOOTSTRAP: &str = ".agents/harness/bin/bootstrap";
const HOOKS_EN_SLUG: &str = "blocking-and-advisory-hooks";
const HOOKS_JA_SLUG: &str = "止めるフックと止めないフック";
const RULES_EN_SLUG: &str = "agent-operating-principles";
const REGISTRY: &str = "src/agents_harness/harness-features.toml";

/// A clone that has only been through git init (`<scratch>/tree`). If `language` is given, it writes `[language]
/// repository` into the settings.
struct Tree {
    scratch: Scratch,
    root: PathBuf,
}

impl Tree {
    fn new(label: &str, language: Option<&str>) -> Tree {
        let scratch = Scratch::new(label);
        let root = scratch.path.join("tree");
        fs::create_dir_all(&root).expect("clone");
        fs::create_dir_all(scratch.path.join("home")).expect("HOME");
        common::git(&root, &["init", "-q", "."]);
        let tree = Tree { scratch, root };
        if let Some(code) = language {
            tree.set_language(code);
        }
        tree
    }

    fn set_language(&self, code: &str) {
        write(&self.root, SETTINGS, &format!("[language]\nrepository = \"{code}\"\n"));
    }

    /// Launches the built executable with HOME outside the clone and a PATH that has only git.
    fn harness(&self, args: &[&str]) -> Output {
        let env = [
            ("HOME", self.scratch.path.join("home").display().to_string()),
            ("PATH", bare_path(&self.scratch.path)),
        ];
        run_isolated(&self.root, args, &env)
    }

    fn sync(&self, args: &[&str]) -> Output {
        let mut full = vec!["sync"];
        full.extend_from_slice(args);
        self.harness(&full)
    }

    fn synced(label: &str, language: Option<&str>) -> Tree {
        let tree = Tree::new(label, language);
        let done = tree.sync(&[]);
        assert_eq!(done.status.code(), Some(0), "sync failed: {}", text(&done.stderr));
        tree
    }

    fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap_or_else(|err| panic!("{rel}: {err}"))
    }

    /// The rows of `doctor --json` (id → row).
    fn doctor(&self) -> Vec<Value> {
        let done = self.harness(&["doctor", "--json"]);
        serde_json::from_slice(&done.stdout)
            .unwrap_or_else(|err| panic!("cannot read the doctor JSON ({err}): {}", text(&done.stderr)))
    }
}

/// Rows of the mapping table (path inside the source text's package, source slug, translation slug). The order is as in
/// the table.
fn table_rows() -> Vec<(String, String, String)> {
    let path = repo_root().join("src/agents_harness/locales/en/sections.toml");
    let table: toml::Table = fs::read_to_string(&path)
        .expect("the section table")
        .parse()
        .expect("the section table can be read");
    let rows = table["section"].as_array().expect("the [[section]] array");
    rows.iter()
        .map(|row| {
            let field = |key: &str| {
                row[key]
                    .as_str()
                    .unwrap_or_else(|| panic!("{key} is missing"))
                    .to_string()
            };
            let file = field("file");
            let rel = file
                .strip_prefix("src/agents_harness/")
                .expect("a path inside the package");
            (rel.to_string(), field("ja"), field("en"))
        })
        .collect()
}

/// The first row of each file listed in the mapping table (path inside the source text's package, source slug,
/// translation slug).
fn first_rows() -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    // The translations of template seeds (under template/) are not delivered by sync but applied
    // by template apply, so they are excluded from the decision table of delivered content (applying the seed
    // translations is checked by the per-language seed decision table in tests/agents_init.rs).
    for row in table_rows().into_iter().filter(|row| !row.0.starts_with("template/")) {
        if !out.iter().any(|(file, _, _)| *file == row.0) {
            out.push(row);
        }
    }
    out
}

/// The mapping of delivered files from paths inside the package to paths in the clone (the hidden subcommand `__delivery
/// ledger`).
fn delivered_paths(tree: &Tree) -> BTreeMap<String, String> {
    let done = tree.harness(&["__delivery", "ledger"]);
    let ledger: Value = serde_json::from_slice(&done.stdout)
        .unwrap_or_else(|err| panic!("cannot read the delivery list ({err}): {}", text(&done.stderr)));
    ledger["files"]
        .as_object()
        .expect("files")
        .iter()
        .map(|(dest, source)| (source.as_str().expect("the source").to_string(), dest.clone()))
        .collect()
}

fn row<'a>(rows: &'a [Value], id: &str) -> &'a Value {
    rows.iter()
        .find(|row| row["id"] == id)
        .unwrap_or_else(|| panic!("no row for {id}"))
}

/// The slug of a heading (GitHub-compatible form. The inside of fences is not looked at. The second and later headings
/// with the same slug get a number).
fn anchors(markdown: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in markdown.lines() {
        if line.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || !line.starts_with('#') {
            continue;
        }
        let title = line.trim_start_matches('#').trim().to_lowercase();
        let base: String = title
            .chars()
            .filter_map(|ch| match ch {
                ' ' => Some('-'),
                '-' | '_' => Some(ch),
                _ if ch.is_alphanumeric() => Some(ch),
                _ => None,
            })
            .collect();
        let count = out
            .iter()
            .filter(|found| **found == base || found.starts_with(&format!("{base}-")))
            .count();
        out.push(if count == 0 { base } else { format!("{base}-{count}") });
    }
    out
}

// --- Delivered content -------------------------------------------------------------------------------

// On a clone whose settings say en, all the translations listed in the mapping table are delivered as translations to
// the same destinations as the source text (the slug of the first heading is the translation slug of the table). Links
// between delivered translated documents point to English slugs. A file without a translation (bootstrap) is delivered
// with the same content regardless of the language. The record's language is en. As the pair, a clone whose settings say
// ja delivers the source text and Japanese slugs, and the record's language is ja.
#[test]
fn english_setting_delivers_the_translation() {
    let tree = Tree::synced("translations-en", Some("en"));
    let plain = Tree::synced("translations-ja", Some("ja"));
    let paths = delivered_paths(&tree);
    let rows = first_rows();
    assert!(rows.len() >= 2, "the section table has too few rows: {rows:?}");
    for (file, ja, en) in &rows {
        let dest = paths
            .get(file)
            .unwrap_or_else(|| panic!("the translated {file} is not among the delivered files"));
        if ja.is_empty() {
            // A translation that is not .md (one line with no slug) is delivered with its content as is.
            let package = repo_root().join("src/agents_harness");
            let read =
                |rel: String| fs::read_to_string(package.join(&rel)).unwrap_or_else(|err| panic!("{rel}: {err}"));
            assert_eq!(
                tree.read(dest),
                read(format!("locales/en/{file}")),
                "{dest} is not delivered as the translation"
            );
            assert_eq!(
                plain.read(dest),
                read(file.clone()),
                "{dest} is not delivered as the original"
            );
            continue;
        }
        assert_eq!(
            anchors(&tree.read(dest)).first(),
            Some(en),
            "{dest} is not delivered as the translation"
        );
        assert_eq!(
            anchors(&plain.read(dest)).first(),
            Some(ja),
            "{dest} is not delivered as the original"
        );
    }
    let hooks = tree.read(HOOKS);
    assert!(
        hooks.contains(&format!("](./agent-rules.md#{RULES_EN_SLUG})")),
        "a link from a translation to a translation does not point to the English slug: {hooks}"
    );
    assert!(
        tree.read(RULES).contains(&format!("](./hooks.md#{HOOKS_EN_SLUG})")),
        "a link from a translation to a translation does not point to the English slug"
    );
    let content = tree.harness(&["__delivery", "content", HOOKS]);
    assert_eq!(
        text(&content.stdout),
        hooks,
        "the delivered content differs from the rewritten bundled content"
    );
    assert_eq!(
        tree.read(BOOTSTRAP),
        plain.read(BOOTSTRAP),
        "the content of a file without a translation changed with the configured language"
    );
    // The role prompt is read by the tmuxp layout and restart with `$(cat .agents/harness/prompts/<role>.md)`, so the style
    // section of the delivered role prompt becomes the style of the language the agent writes in (the language of the replies is a setting).
    for role in ["organizer", "worker"] {
        let path = format!(".agents/harness/prompts/{role}.md");
        let (english, japanese) = (tree.read(&path), plain.read(&path));
        assert!(
            english.contains("\n# Writing style\n") && english.contains("in standard technical English"),
            "the writing style section of {path} does not name English: {english}"
        );
        assert!(
            japanese.contains("\n# 文体\n") && japanese.contains("標準的な技術文書の日本語で書く"),
            "the writing style section of {path} does not name Japanese: {japanese}"
        );
    }
    assert!(tree.read(RECORD).contains("\nlanguage = \"en\"\n"));
    assert_eq!(
        tree.sync(&["--check"]).status.code(),
        Some(0),
        "--check right after delivery reports a difference"
    );
    assert!(plain.read(RULES).contains(&format!("](./hooks.md#{HOOKS_JA_SLUG})")));
    assert!(plain.read(RECORD).contains("\nlanguage = \"ja\"\n"));
}

// Changing the settings' language makes --check show a difference until sync is run, and the entity field of doctor's
// C33 becomes fail. Running sync fixes it.
#[test]
fn changing_the_setting_needs_a_sync() {
    let tree = Tree::synced("translations-switch", Some("en"));
    tree.set_language("ja");
    let checked = tree.sync(&["--check"]);
    let out = text(&checked.stdout);
    assert_eq!(
        checked.status.code(),
        Some(1),
        "--check after changing the setting reports no difference: {out}"
    );
    assert!(
        out.contains(HOOKS) && out.contains("language（配布する文書の言語。ja）"),
        "{out}"
    );
    let c33 = row(&tree.doctor(), "C33").clone();
    assert_eq!(c33["installed"], "fail", "{c33}");
    assert_eq!(c33["evidence"]["delivered"], "en", "{c33}");
    assert!(
        c33["remediation"].as_str().unwrap_or("").contains("harness sync"),
        "{c33}"
    );
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert!(tree.read(HOOKS).starts_with("# 止めるフックと止めないフック\n"));
    assert!(tree.read(RECORD).contains("\nlanguage = \"ja\"\n"));
    assert_eq!(tree.sync(&["--check"]).status.code(), Some(0));
    let c33 = row(&tree.doctor(), "C33").clone();
    assert_eq!(c33["installed"], "pass", "{c33}");
    assert_eq!(c33["evidence"]["delivered"], "ja", "{c33}");
}

// A record with no language line (a sync from before the version that writes this line) is read as delivered in ja.
// sync adds that line.
#[test]
fn records_without_language_read_as_japanese() {
    let tree = Tree::synced("translations-old-record", Some("ja"));
    let record = tree.read(RECORD).replace("language = \"ja\"\n", "");
    fs::write(tree.root.join(RECORD), &record).unwrap();
    let c33 = row(&tree.doctor(), "C33").clone();
    assert_eq!(c33["evidence"]["delivered"], "ja", "{c33}");
    assert_eq!(c33["installed"], "pass", "{c33}");
    let checked = tree.sync(&["--check"]);
    assert_eq!(
        checked.status.code(),
        Some(1),
        "there is no difference that adds the language line"
    );
    assert_eq!(tree.sync(&[]).status.code(), Some(0));
    assert!(tree.read(RECORD).contains("\nlanguage = \"ja\"\n"));
}

// The setup-method references of doctor point to the delivered documents in the settings' language. A reference to a
// document that has a translation becomes the mapping table's translation slug on a clone whose settings say en, and the
// source slug on a ja clone, and the heading of every reference exists in the delivered document. A reference to a file that is not delivered, and the
// place of a check, are written with the repository and the version, and the file (and the heading) exists in the harness repository.
#[test]
fn doctor_setup_refs_follow_the_setting() {
    let table = table_rows();
    for (label, language) in [
        ("translations-refs-en", Some("en")),
        ("translations-refs-ja", Some("ja")),
    ] {
        let tree = Tree::synced(label, language);
        // Delivered path → the set of slugs of that document in the settings' language.
        let paths = delivered_paths(&tree);
        let mut slugs: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (file, ja, en) in &table {
            if let Some(dest) = paths.get(file) {
                let slug = if language == Some("en") { en } else { ja };
                slugs.entry(dest.as_str()).or_default().push(slug);
            }
        }
        let rows = tree.doctor();
        let mut to_translated = 0;
        for found in &rows {
            // The place of the check is the Rust source in the harness repository, which a derived clone does not have, so it is written with the repository and the version.
            if let Some(at) = found["refs"]["check"]["at"].as_str() {
                let prefix = format!("Vaduz/agents-harness@v{}:", env!("CARGO_PKG_VERSION"));
                let Some(file) = at.strip_prefix(&prefix).and_then(|rest| rest.rsplit_once(':')) else {
                    panic!(
                        "{}: the check reference {at} is not in the form with the repository and the version ({label})",
                        found["id"]
                    );
                };
                assert!(
                    common::repo_root().join(file.0).is_file() && file.1.parse::<u32>().is_ok(),
                    "{}: the file or line of the check reference {at} is not in the harness repository ({label})",
                    found["id"]
                );
            }
            let Some(setup) = found["refs"]["setup"].as_str() else {
                continue;
            };
            let Some((path, anchor)) = setup.split_once('#') else {
                continue;
            };
            if !path.starts_with(".agents/") {
                // A file that is not delivered: the repository, the version and the path from the repository root, and the file and the heading exist in the harness
                // repository (so a reader who opens that file reaches the heading).
                let prefix = format!("Vaduz/agents-harness@v{}:", env!("CARGO_PKG_VERSION"));
                let Some(repo_path) = path.strip_prefix(&prefix) else {
                    panic!(
                        "{}: the setup reference {setup} is neither a delivered path nor in the form for files that are not delivered ({label})",
                        found["id"]
                    );
                };
                let source = fs::read_to_string(common::repo_root().join(repo_path)).unwrap_or_else(|_| {
                    panic!(
                        "{}: the file of the setup reference {setup} is not in the harness repository ({label})",
                        found["id"]
                    )
                });
                assert!(
                    anchors(&source).iter().any(|slug| slug == anchor),
                    "{}: the heading of the setup reference {setup} is not in that file ({label})",
                    found["id"]
                );
                continue;
            }
            let body = tree.read(path);
            assert!(
                anchors(&body).iter().any(|slug| slug == anchor),
                "{}: the heading of the setup reference {setup} is not in the delivered document ({label})",
                found["id"]
            );
            if let Some(known) = slugs.get(path) {
                to_translated += 1;
                assert!(
                    known.contains(&anchor),
                    "{}: the slug of the setup reference {setup} is not in the section table of the configured language ({label})",
                    found["id"]
                );
            }
        }
        assert!(
            to_translated >= 3,
            "only {to_translated} setup references point to a translated document ({label})"
        );
    }
}

// Every item that the registry lists points at the features that list it (`refs.overview`) on a derived clone, in both languages,
// although the registry is not delivered: the location has the repository, the version and the line of the feature's `id` in the
// registry. The failing example is a feature whose `id` is on another line, or an item with no overview.
#[test]
fn doctor_overview_refs_reach_a_derived_clone() {
    let registry = fs::read_to_string(common::repo_root().join(REGISTRY)).expect("the registry");
    let lines: Vec<&str> = registry.lines().collect();
    let data: toml::Table = registry.parse().expect("the registry can be read");
    // (feature id, item id) for every item that a feature lists under `doctor`.
    let listed: Vec<(&str, &str)> = data["feature"]
        .as_array()
        .expect("the [[feature]] array")
        .iter()
        .flat_map(|feature| {
            let id = feature["id"].as_str().expect("the id");
            let items = feature.get("doctor").and_then(toml::Value::as_array);
            items
                .into_iter()
                .flatten()
                .map(move |item| (id, item.as_str().expect("an item id")))
        })
        .collect();
    for (label, language) in [("translations-overview-en", "en"), ("translations-overview-ja", "ja")] {
        let tree = Tree::synced(label, Some(language));
        let mut pointed = 0;
        for found in tree.doctor() {
            let id = found["id"].as_str().expect("the id");
            let mut expected: Vec<&str> = listed
                .iter()
                .filter(|(_, item)| *item == id)
                .map(|(feature, _)| *feature)
                .collect();
            let overview = found["refs"]["overview"].as_array().expect("overview");
            let mut features: Vec<&str> = overview
                .iter()
                .map(|entry| entry["feature"].as_str().expect("the feature"))
                .collect();
            expected.sort_unstable();
            features.sort_unstable();
            assert_eq!(features, expected, "{id}: the features of the overview ({label})");
            for entry in overview {
                let at = entry["at"].as_str().expect("the location");
                let prefix = format!("Vaduz/agents-harness@v{}:{REGISTRY}:", env!("CARGO_PKG_VERSION"));
                let line: usize = at
                    .strip_prefix(&prefix)
                    .and_then(|number| number.parse().ok())
                    .unwrap_or_else(|| {
                        panic!("{id}: the overview location {at} is not in the expected form ({label})")
                    });
                let feature = entry["feature"].as_str().expect("the feature");
                assert_eq!(
                    lines.get(line.wrapping_sub(1)).copied(),
                    Some(format!("id = \"{feature}\"").as_str()),
                    "{id}: line {line} of the registry is not the id of the feature ({label})"
                );
            }
            pointed += usize::from(!overview.is_empty());
        }
        assert!(pointed > 0, "no item has an overview ({label})");
    }
}

// On a clone with neither environment nor settings (the default language is en since v2.0.0), the
// output, the delivered documents and the role prompts are all in English. The same content as a clone whose settings
// say en is delivered, and the output of sync run with the display-language pin removed and an environment that does
// not indicate a language (LANG=C.UTF-8) is English. As the pair, a clone whose settings say ja outputs Japanese even in
// the same environment and delivers the source text.
#[test]
fn default_tree_is_english() {
    let english = Tree::synced("translations-default-en", Some("en"));
    let plain = Tree::new("translations-default", None);
    let japanese = Tree::new("translations-default-ja", Some("ja"));
    let silent = |tree: &Tree| {
        let env = [
            ("HOME", tree.scratch.path.join("home").display().to_string()),
            ("PATH", bare_path(&tree.scratch.path)),
            (common::LANG_ENV, String::new()),
            ("LANG", "C.UTF-8".to_string()),
        ];
        run_isolated(&tree.root, &["sync"], &env)
    };
    let done = silent(&plain);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        text(&done.stdout).starts_with("what will be touched\n"),
        "{}",
        text(&done.stdout)
    );
    let done = silent(&japanese);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(
        text(&done.stdout).starts_with("これから触るもの\n"),
        "{}",
        text(&done.stdout)
    );
    assert!(
        plain.read(RECORD).contains("language = \"en\""),
        "{}",
        plain.read(RECORD)
    );
    for rel in delivered_paths(&english).values() {
        assert_eq!(
            plain.read(rel),
            english.read(rel),
            "{rel} differs between the default clone and the en clone"
        );
    }
    let role = ".agents/harness/prompts/worker.md";
    assert_eq!(plain.read(role), english.read(role));
    assert_ne!(
        japanese.read(role),
        english.read(role),
        "the English role prompt was delivered to the ja clone"
    );
    assert_eq!(
        anchors(&plain.read(HOOKS)).first().map(String::as_str),
        Some(HOOKS_EN_SLUG)
    );
    assert_eq!(
        anchors(&japanese.read(HOOKS)).first().map(String::as_str),
        Some(HOOKS_JA_SLUG)
    );
}

// A delivery list that cannot be read as a whole (an item lacks a field, or it delivers nothing) is reported as
// broken with its reason, and the check does not run. It used to be read as less than it is, and every link of the
// seeds then looked mismatched. A list that is read passes, and a clone with no list is not required to have translations.
