//! The keys `harness config` can read and write, and the keys it asks about.
//!
//! The list of keys and their defaults are not copied here: every key comes from `config::defaults` through
//! `config::paths::paths_for`, the same lists the checks and the template read (→
//! src/agents_harness/docs/configuration.md#キーの一覧はコードが正本). What is written here is only which of them the dialogue
//! asks about (`ASKED`) and a sentence about what each means.

use crate::config::defaults;
use crate::config::paths::paths_for;
use crate::config::value::Value;
use crate::msg;

/// The keys the dialogue (`harness config` without arguments) asks about, as `<section>.<key>`: the ones a person often decides when the
/// harness is introduced. This is the only place that lists them (→ docs/decisions/config.md#harness-config-は設定を対話と-get--set-で書き聞くキーはコードの-1-か所に置く).
pub const ASKED: &[&str] = &[
    "language.repository",
    "launch.min_workers",
    "launch.max_workers",
    "launch.organizer_flags",
    "launch.worker_flags",
    "launch.codex_organizer_flags",
    "launch.codex_worker_flags",
    "launch.web_port",
    "harness.auto_update",
    "harness.worker_on_close",
    "github.workflows",
];

/// Keys that are written even when the value equals the default: the repository's language is decided when it is created, so that the
/// clone's language does not change even if the default language changes (doctor's T09 reads this list for the same reason, →
/// src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる).
pub const ALWAYS_WRITTEN: &[&str] = &["language.repository"];

/// One key of the settings: where it is written and what it falls back to.
#[derive(Clone, Debug)]
pub struct Key {
    /// The section (`launch`).
    pub section: &'static str,
    /// The path inside the section (`max_workers`, or `pre_commit.enabled` for a key of a nested table).
    pub path: String,
    /// The name in `config::defaults`.
    pub name: String,
    /// The value when the key is not written.
    pub default: Value,
}

impl Key {
    /// `<section>.<path>`, the form the arguments and the messages use.
    pub fn spec(&self) -> String {
        format!("{}.{}", self.section, self.path)
    }

    /// The table the key is written in (`launch`, or `git.pre_commit`), and the key name inside it.
    pub fn place(&self) -> (String, String) {
        match self.path.rsplit_once('.') {
            Some((prefix, key)) => (format!("{}.{prefix}", self.section), key.to_string()),
            None => (self.section.to_string(), self.path.clone()),
        }
    }

    /// Whether the value is written even when it equals the default (`ALWAYS_WRITTEN`).
    pub fn always_written(&self) -> bool {
        ALWAYS_WRITTEN.contains(&self.spec().as_str())
    }
}

/// Every key of the sections, in the order of the template. A key whose default is a table is included (it can be read, not written).
pub fn all() -> Vec<Key> {
    let mut keys = Vec::new();
    for (section, defaults) in defaults::section_defaults() {
        for (path, name) in paths_for(section, &defaults) {
            if let Some(default) = defaults::find(&defaults, &name) {
                keys.push(Key {
                    section,
                    path,
                    name: name.clone(),
                    default: default.clone(),
                });
            }
        }
    }
    keys
}

/// The edit distance between two short strings (for "did you mean").
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let held = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(held + 1);
            prev = held;
        }
    }
    row[b.len()]
}

/// The keys that look like `spec`, nearest first (at most 3).
fn near(spec: &str) -> Vec<String> {
    let mut scored: Vec<(usize, String)> = all()
        .iter()
        .map(|key| (distance(spec, &key.spec()), key.spec()))
        .filter(|(far, _)| *far <= 3)
        .collect();
    scored.sort();
    scored.into_iter().take(3).map(|(_, spec)| spec).collect()
}

/// Finds the key named `spec` (`launch.max_workers`). An unknown name is refused with the reason, and with the keys that look like it.
pub fn resolve(spec: &str) -> Result<Key, String> {
    if !spec.contains('.') {
        return Err(msg!(
            "configure.key_shape",
            "キーは <節>.<キー> の形で書く（例: launch.max_workers）: {spec}",
            spec = spec
        ));
    }
    if let Some(key) = all().into_iter().find(|key| key.spec() == spec) {
        return Ok(key);
    }
    let near = near(spec);
    if near.is_empty() {
        Err(msg!(
            "configure.unknown_key",
            "知らないキー: {spec}。書けるキーは、設定ファイル（.config/agent-harness.toml）のコメントの行にある",
            spec = spec
        ))
    } else {
        Err(msg!(
            "configure.unknown_key_near",
            "知らないキー: {spec}。もしかして: {near}",
            spec = spec,
            near = near.join(&msg!("config.list_separator", "・"))
        ))
    }
}

/// The sentence shown with a key in the dialogue: what the key means.
pub fn meaning(spec: &str) -> String {
    match spec {
        "language.repository" => msg!(
            "configure.meaning.language_repository",
            "このリポジトリに残る文（commit のメッセージ・テンプレートのコメント）と、配布する文書・指示文の言語。ja か en"
        ),
        "launch.min_workers" => msg!(
            "configure.meaning.min_workers",
            "harness start が起動する Worker の数。harness workers remove はこれより少なくしない（1 以上で max_workers 以下）"
        ),
        "launch.max_workers" => msg!(
            "configure.meaning.max_workers",
            "Worker の数の上限。harness workers add はこれより多くしない（min_workers 以上）"
        ),
        "launch.organizer_flags" => msg!(
            "configure.meaning.organizer_flags",
            "Organizer の claude を起動する引数（モデル・effort・advisor など）"
        ),
        "launch.worker_flags" => msg!(
            "configure.meaning.worker_flags",
            "Worker の claude を起動する引数（モデル・effort・advisor など）"
        ),
        "launch.codex_organizer_flags" => msg!(
            "configure.meaning.codex_organizer_flags",
            "Organizer を Codex にするとき、codex に追加する引数。空なら ~/.codex/config.toml の設定を使う"
        ),
        "launch.codex_worker_flags" => msg!(
            "configure.meaning.codex_worker_flags",
            "Worker を Codex にするとき、codex に追加する引数。空なら ~/.codex/config.toml の設定を使う"
        ),
        "launch.web_port" => msg!(
            "configure.meaning.web_port",
            "harness start --web で ttyd が使うポート番号（1 から 65535。ほかのリポジトリと同時に使うなら別の番号にする）"
        ),
        "harness.auto_update" => msg!(
            "configure.meaning.auto_update",
            "push の形では、true ならセッションの開始時に新しい Release があればバージョンアップして commit し（push はしない）、false なら知らせるだけ。PR の形では自動ではバージョンアップせずに知らせる。true なら Organizer が PR でバージョンアップを反映し、false なら指示が無ければ反映しない"
        ),
        "harness.worker_on_close" => msg!(
            "configure.meaning.worker_on_close",
            "Organizer が Issue を閉じた後の harness restart --worker <番号> --closed が、担当した Worker のペインにすること。auto は CLI のバージョンが古ければ再起動し、古くなければ /clear を送る。clear はいつも /clear を送り、restart はいつも再起動し、none は何もしない"
        ),
        "harness.restart_worker_on_close" => msg!(
            "configure.meaning.restart_worker_on_close",
            "worker_on_close の前のキー。worker_on_close が書かれていないときだけ読む。true は restart、false は none"
        ),
        "github.workflows" => msg!(
            "configure.meaning.workflows",
            "true なら、sync が CI の workflow を配布し、doctor が GitHub 側の項目を確認する"
        ),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every asked key is a key the settings know, is not a table (a table cannot be asked), and has a sentence of meaning. The failing
    // example is a name that is not a key.
    #[test]
    fn every_asked_key_is_known_and_explained() {
        for spec in ASKED {
            let key = resolve(spec).unwrap_or_else(|why| panic!("{spec}: {why}"));
            assert!(!matches!(key.default, Value::Table(_)), "{spec} is a table");
            assert!(!meaning(spec).is_empty(), "{spec} has no meaning text");
        }
        assert!(resolve("launch.nope").is_err());
        assert!(meaning("launch.nope").is_empty());
    }

    #[test]
    fn unknown_key_names_the_near_ones() {
        let why = resolve("launch.max_worker").unwrap_err();
        assert!(why.contains("launch.max_workers"), "{why}");
        assert!(why.contains("launch.max_worker"), "{why}");
        let shape = resolve("max_workers").unwrap_err();
        assert!(shape.contains("<節>.<キー>"), "{shape}");
        // A name far from every key has no "did you mean".
        assert!(!resolve("zzzzzzzzzzzz.qqqqqqqqqqqq").unwrap_err().contains("もしかして"));
    }

    #[test]
    fn nested_keys_are_placed_in_their_own_table() {
        let key = resolve("git.pre_commit.enabled").unwrap();
        assert_eq!(key.place(), ("git.pre_commit".to_string(), "enabled".to_string()));
        let key = resolve("launch.max_workers").unwrap();
        assert_eq!(key.place(), ("launch".to_string(), "max_workers".to_string()));
        assert!(resolve("language.repository").unwrap().always_written());
        assert!(!key.always_written());
    }

    #[test]
    fn distance_counts_edits() {
        assert_eq!(distance("abc", "abc"), 0);
        assert_eq!(distance("abc", "abd"), 1);
        assert_eq!(distance("abc", "ab"), 1);
        assert_eq!(distance("", "ab"), 2);
    }
}
