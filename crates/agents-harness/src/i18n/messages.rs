//! Reading the translation files and rendering messages: `msg!`, `msg_in!` (→ docs/decisions/i18n.md#--help-の訳は-helptoml-に分け開発用の下位コマンドは訳さない).
//!
//! The form of `msg!` and of the interpolation is written at the head of the parent module. This file holds the files of translations
//! (`MESSAGE_FILES`), reading them (`parse_messages`, `walk_tables`), choosing and filling a text (`pick`, `fill`), and the two markers.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::language::current;
use super::{Lang, refs};
use crate::data;

/// Names of the translation files (under `locales/<language>/`), in reading order.
pub const MESSAGE_FILES: [&str; 2] = ["messages.toml", HELP_FILE];
/// The file that holds the translations of `<subcommand> --help` descriptions (those whose last key segment is `help`; the self-check looks for misplacement).
pub const HELP_FILE: &str = "help.toml";

impl Lang {
    /// Translation files of messages (paths inside the package, in reading order). Empty for the original language (ja).
    pub fn messages_paths(self) -> Vec<String> {
        match self {
            Lang::Ja => Vec::new(),
            Lang::En => MESSAGE_FILES
                .iter()
                .map(|file| format!("locales/{}/{file}", self.code()))
                .collect(),
        }
    }
}

/// One translation entry. Has `text`, or a pair of `one` and `other`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// The first 12 hex digits of the sha256 of the Japanese text at the time of translation (checked by the self-check).
    pub source: String,
    pub text: Option<String>,
    pub one: Option<String>,
    pub other: Option<String>,
}

/// Reads a translation file (key → entry). A table that has any of `source`, `text`, `one`, `other` is one entry, and the path of that table
/// is the key. Err if it cannot be read.
pub fn parse_messages(text: &str) -> Result<BTreeMap<String, Entry>, String> {
    let table: toml::Table = text.parse().map_err(|err| crate::reasons::toml_error(&err, text))?;
    let mut out = BTreeMap::new();
    walk_tables(&table, "", &mut |table, prefix| {
        let is_entry = table.keys().any(|key| ENTRY_KEYS.contains(&key.as_str()));
        if !is_entry || prefix.is_empty() {
            return true;
        }
        let field = |name: &str| table.get(name).and_then(|value| value.as_str()).map(str::to_string);
        out.insert(
            prefix.to_string(),
            Entry {
                source: field("source").unwrap_or_default(),
                text: field("text"),
                one: field("one"),
                other: field("other"),
            },
        );
        false
    });
    Ok(out)
}

pub(super) const ENTRY_KEYS: [&str; 4] = ["source", "text", "one", "other"];

/// Walks the nested tables of a translation file from `table` (path `prefix`; "" for the root). Calls `visit(table, path)` on each table, and
/// goes into the tables inside it (with the path `prefix.key`) only when it returns true. The one place that makes the path.
pub(super) fn walk_tables(table: &toml::Table, prefix: &str, visit: &mut impl FnMut(&toml::Table, &str) -> bool) {
    if !visit(table, prefix) {
        return;
    }
    for (key, value) in table {
        if let Some(inner) = value.as_table() {
            let path = if prefix.is_empty() {
                key.clone()
            } else {
                format!("{prefix}.{key}")
            };
            walk_tables(inner, &path, visit);
        }
    }
}

/// The bundled translations (read once per language). Follows the file reading order, and for the same key the one read first is used. Files
/// that are missing or unreadable are skipped.
fn catalog(lang: Lang) -> &'static BTreeMap<String, Entry> {
    static EN: OnceLock<BTreeMap<String, Entry>> = OnceLock::new();
    static EMPTY: BTreeMap<String, Entry> = BTreeMap::new();
    match lang {
        Lang::Ja => &EMPTY,
        Lang::En => EN.get_or_init(|| {
            let mut out = BTreeMap::new();
            for path in lang.messages_paths() {
                let entries = data::text(&path)
                    .and_then(|text| parse_messages(text).ok())
                    .unwrap_or_default();
                for (key, entry) in entries {
                    out.entry(key).or_insert(entry);
                }
            }
            out
        }),
    }
}

/// The state of the bundled translation files (doctor looks at it). Ok(0) for the original language, Ok(sum of entries) if all can be read, and
/// Err if even one is missing or unreadable.
pub fn bundled_messages(lang: Lang) -> Result<usize, String> {
    let mut count = 0;
    for path in lang.messages_paths() {
        let text = data::text(&path).ok_or_else(|| format!("{path} が同梱されていない"))?;
        count += parse_messages(text).map_err(|why| format!("{path}: {why}"))?.len();
    }
    Ok(count)
}

/// Whether a message can be rendered from the bundled translations (doctor looks at it). Renders the first translation entry with a mark that
/// stands in for the Japanese text, and checks that the translation was used. Ok for the original language (ja).
pub fn renders(lang: Lang) -> Result<(), String> {
    if lang.messages_paths().is_empty() {
        return Ok(());
    }
    let Some((key, _)) = catalog(lang).iter().next() else {
        return Err("訳が 1 つも無い".to_string());
    };
    let probe = "\u{0}";
    if render_in(lang, key, probe, &[("count", "2".to_string())]) == probe {
        return Err(format!("{key} の訳が使われない"));
    }
    Ok(())
}

/// Chooses, from a translation entry, the text that fits the interpolated values (`one` if `count` is 1).
fn pick<'a>(entry: &'a Entry, args: &[(&str, String)]) -> Option<&'a str> {
    if let Some(text) = &entry.text {
        return Some(text);
    }
    let count = args
        .iter()
        .find(|(name, _)| *name == "count")
        .and_then(|(_, value)| value.trim().parse::<i64>().ok());
    match count {
        Some(1) => entry.one.as_deref().or(entry.other.as_deref()),
        _ => entry.other.as_deref().or(entry.one.as_deref()),
    }
}

/// The body of `msg!`. Uses the translation for `lang` if there is one and the Japanese text otherwise, and fills the interpolations.
pub fn render_in(lang: Lang, key: &str, ja: &str, args: &[(&str, String)]) -> String {
    let template = catalog(lang).get(key).and_then(|entry| pick(entry, args)).unwrap_or(ja);
    fill(template, args, &refs::current)
}

/// Renders `msg!` in the display language.
pub fn render(key: &str, ja: &str, args: &[(&str, String)]) -> String {
    render_in(current(), key, ja, args)
}

/// Fills the interpolations. `{{` and `}}` are literal braces, `{ref:…}` is the content rendered with `reference` (`render_in` passes
/// `refs::current`), and an unknown `{name}` is left as written.
pub fn fill(template: &str, args: &[(&str, String)], reference: &dyn Fn(&str) -> String) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        if tail.starts_with('{')
            && let Some(close) = tail.find('}')
        {
            let inner = &tail[1..close];
            if let Some(found) = inner.strip_prefix("ref:") {
                out.push_str(&reference(found));
            } else if let Some((_, value)) = args.iter().find(|(name, _)| *name == inner) {
                out.push_str(value);
            } else {
                out.push_str(&tail[..=close]);
            }
            rest = &tail[close + 1..];
            continue;
        }
        out.push_str(&tail[..1]);
        rest = &tail[1..];
    }
    out.push_str(rest);
    out
}

/// The message marker. `msg!("<key>", "<Japanese text>", name = value, …)` returns the message in the display language as a `String` (for the
/// form, see the description at the head of the module). The values must implement `Display`.
#[macro_export]
macro_rules! msg {
    ($key:literal, $ja:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::messages::render($key, $ja, &[$((stringify!($name), ($value).to_string())),*])
    };
}

/// The message marker that renders in a given language. `msg_in!(<language>, "<key>", "<Japanese text>", name = value, …)` returns the message
/// in `<language>` (`Lang`) as a `String`. Used by messages that remain in the repository (rendered in the `repository` language). `<language>`
/// is written as an identifier or a path (the form the self-check skips).
#[macro_export]
macro_rules! msg_in {
    ($lang:expr, $key:literal, $ja:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::i18n::messages::render_in($lang, $key, $ja, &[$((stringify!($name), ($value).to_string())),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    // msg_in! renders in the language passed, regardless of the display language (here, Japanese before it is decided).
    #[test]
    fn msg_in_follows_the_given_language() {
        let lang = Lang::En;
        assert_eq!(current(), Lang::Ja);
        assert_eq!(
            crate::msg_in!(lang, "cli.unknown_command", "知らないサブコマンド: {name}", name = "x"),
            "unknown subcommand: x"
        );
        assert_eq!(
            crate::msg_in!(
                Lang::Ja,
                "cli.unknown_command",
                "知らないサブコマンド: {name}",
                name = "x"
            ),
            "知らないサブコマンド: x"
        );
    }

    #[test]
    fn fill_names_braces_and_refs() {
        let args = [("name", "x".to_string()), ("count", "2".to_string())];
        let same = &str::to_string;
        assert_eq!(fill("a {name} b {count}", &args, same), "a x b 2");
        assert_eq!(fill("{{name}} と }} {", &args, same), "{name} と } {");
        assert_eq!(
            fill(
                "→ {ref:src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則}",
                &args,
                same
            ),
            "→ src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則"
        );
        // An unknown name is left as written.
        assert_eq!(fill("{other}", &args, same), "{other}");
        // The content of {ref:…} is rendered by the function passed.
        assert_eq!(
            fill("→ {ref:a.md#b}", &args, &|found: &str| format!("<{found}>")),
            "→ <a.md#b>"
        );
    }

    #[test]
    fn plural_picks_one_or_other() {
        let entry = Entry {
            source: String::new(),
            text: None,
            one: Some("{count} item".to_string()),
            other: Some("{count} items".to_string()),
        };
        let with = |n: &str| vec![("count", n.to_string())];
        assert_eq!(pick(&entry, &with("1")), Some("{count} item"));
        assert_eq!(pick(&entry, &with("0")), Some("{count} items"));
        assert_eq!(pick(&entry, &with("37")), Some("{count} items"));
        assert_eq!(pick(&entry, &[]), Some("{count} items"));
    }

    // The bundled English sentences that carry a count use `one` for 1 and `other` otherwise (the `harness size` stop line among them).
    // The Japanese text is not used here: every key has a translation.
    #[test]
    fn bundled_counted_sentences_agree_with_the_number() {
        let at = |key: &str, count: u32, extra: &[(&str, &str)]| {
            let mut args = vec![("count", count.to_string())];
            args.extend(extra.iter().map(|(name, value)| (*name, value.to_string())));
            render_in(Lang::En, key, "", &args)
        };
        assert!(at("size.fix_files", 1, &[]).starts_with("there is 1 file over the limit. Split it into"));
        assert!(at("size.fix_files", 2, &[]).starts_with("there are 2 files over the limit. Split each into"));
        assert_eq!(
            at("size.fix_stale", 1, &[]),
            "`[size.exempt]` has 1 row that is not needed. Delete the row, or add its reason"
        );
        assert_eq!(
            at("size.fix_stale", 3, &[]),
            "`[size.exempt]` has 3 rows that are not needed. Delete the rows, or add their reasons"
        );
        assert_eq!(
            at("session_stop.over_limit", 1, &[]),
            "This session edited 1 file subject to the check, so it is not run automatically. Run it by hand."
        );
        assert_eq!(
            at("session_stop.over_limit", 2, &[]),
            "This session edited 2 files subject to the check, so it is not run automatically. Run it by hand."
        );
        assert_eq!(
            at("docs.adr_no_index", 1, &[]),
            "there is 1 ADR, but this list file cannot be read"
        );
        assert_eq!(
            at("docs.adr_no_index", 2, &[]),
            "there are 2 ADRs, but this list file cannot be read"
        );
        assert!(at("claims.fix", 1, &[]).starts_with("1 identifier is not declared. If it is a name left over"));
        assert!(at("claims.fix", 2, &[]).starts_with("2 identifiers are not declared. If they are names left over"));
        assert_eq!(
            at("guard_cases.bad_shape", 1, &[("cases_rel", "c.toml")]),
            "the tables in c.toml have the wrong shape: 1 problem"
        );
        assert_eq!(
            at("guard_cases.bad_shape", 2, &[("cases_rel", "c.toml")]),
            "the tables in c.toml have the wrong shape: 2 problems"
        );
        assert_eq!(
            at("lint.ran", 1, &[("name", "ruff"), ("source", "git")]),
            "ruff 1 file (git)"
        );
        assert_eq!(
            at("lint.ran", 2, &[("name", "ruff"), ("source", "git")]),
            "ruff 2 files (git)"
        );
        assert!(at("drift.head", 1, &[("minimum", "20")]).ends_with("Threshold --min 20 or more, up to 1 section."));
        assert!(at("drift.head", 25, &[("minimum", "20")]).ends_with("Threshold --min 20 or more, up to 25 sections."));
        // A message with more than one number keeps the form of `other` for the numbers that are not `count`.
        assert!(
            at(
                "issue_refs.headline",
                1,
                &[("numbers", "1"), ("files", "1"), ("mode", "m")]
            )
            .starts_with("1 Issue-number reference (")
        );
    }

    // Translation files are read in the order messages.toml, help.toml.
    #[test]
    fn message_files_in_reading_order() {
        assert_eq!(
            Lang::En.messages_paths(),
            ["locales/en/messages.toml", "locales/en/help.toml"]
        );
        assert!(Lang::Ja.messages_paths().is_empty());
    }

    #[test]
    fn messages_are_tables_per_key() {
        let entries = parse_messages(
            "[cli.unknown_command]\nsource = \"abc\"\ntext = \"unknown: {name}\"\n\n\
             [doctor.summary_items]\nsource = \"def\"\none = \"1\"\nother = \"n\"\n",
        )
        .unwrap();
        assert_eq!(
            entries.keys().collect::<Vec<_>>(),
            ["cli.unknown_command", "doctor.summary_items"]
        );
        assert_eq!(entries["cli.unknown_command"].text.as_deref(), Some("unknown: {name}"));
        assert_eq!(entries["doctor.summary_items"].other.as_deref(), Some("n"));
        assert!(parse_messages("[a\n").is_err());
    }

    // If there is an English translation, English; a key without a translation falls back to Japanese.
    #[test]
    fn english_falls_back_to_japanese() {
        assert_eq!(
            render_in(
                Lang::En,
                "cli.unknown_command",
                "知らないサブコマンド: {name}",
                &[("name", "x".to_string())]
            ),
            "unknown subcommand: x"
        );
        assert_eq!(
            render_in(
                Lang::En,
                "test.no_such_key",
                "訳の無い文面 {name}",
                &[("name", "x".to_string())]
            ),
            "訳の無い文面 x"
        );
        assert_eq!(
            render_in(
                Lang::Ja,
                "cli.unknown_command",
                "知らないサブコマンド: {name}",
                &[("name", "x".to_string())]
            ),
            "知らないサブコマンド: x"
        );
    }
}
