//! Self-check of the message markers (→ docs/decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める). Runs in the test stage of `check --harness`.
//!
//! Scans the `.rs` files in `crates/agents-harness/src/`, collects the calls of `msg!` and `msg_in!` (the key, the Japanese text, and the names of the interpolations passed;
//! for how they are read, see `super::scan`), and compares them with the English translations (`src/agents_harness/locales/en/messages.toml` and
//! `src/agents_harness/locales/en/help.toml`). What it checks:
//!
//! - The key and the Japanese text (the 1st and 2nd arguments of `msg!`, the 2nd and 3rd arguments of `msg_in!`) are string literals (not raw ones), and the key is of the form
//!   `<namespace>.<name>`. The 1st argument of `msg_in!` (the language) is an identifier or a path. The arguments after the text are a sequence of
//!   `name = value`.
//! - In every call, the set of names passed is the same as the set of interpolation names of the Japanese text (a `{name}` that was not passed is left as written by
//!   `super::messages::fill`, and a surplus name is not used).
//! - The same key does not have different Japanese texts.
//! - A translation file is in the form of one table per key (`source`, and either `text` or the pair `one` and `other`), and the key exists in the code.
//! - A key is in the file it should be in (`<subcommand>.help` in help.toml, everything else in messages.toml; `file_for`), and is not in both of
//!   the two files.
//! - A subcommand of the `Group::Develop` group (run only in the harness repository) has no translation of `<subcommand>.help` (its description is not translated and is
//!   printed in Japanese; → docs/decisions/i18n.md#--help-の訳は-helptoml-に分け開発用の下位コマンドは訳さない).
//! - The translation's `source` is the same as the first 12 hex digits of the sha256 of the Japanese text in the code (staleness of the translation; if they do not match, the current value is shown).
//! - The set of interpolation names is the same as in Japanese (only `one` may omit `count`). If it has `one` / `other`, the Japanese has `count`.
//! - A document reference (`.md#`) is not written outside a `{ref:…}` mark (in both the Japanese text and the translation).

use std::collections::{BTreeMap, BTreeSet};

use super::messages::{ENTRY_KEYS, Entry, HELP_FILE, MESSAGE_FILES, parse_messages, walk_tables};
use super::scan::{Call, calls};
use crate::cli::Group;

/// The interpolation names inside a text (excluding `{ref:…}`, `{{`, and `}}`. Read the same way as `super::messages::fill`).
pub fn placeholders(template: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        let tail = &rest[at..];
        if let Some(after) = tail.strip_prefix("{{") {
            rest = after;
            continue;
        }
        match tail.find('}') {
            Some(close) => {
                let inner = &tail[1..close];
                if !inner.starts_with("ref:") {
                    out.insert(inner.to_string());
                }
                rest = &tail[close + 1..];
            }
            None => break,
        }
    }
    out
}

/// The hash of a Japanese text (the value written in the translation's `source`).
pub(super) fn source_hash(ja: &str) -> String {
    crate::sha256::hex(ja.as_bytes())[..12].to_string()
}

fn key_shape(key: &str) -> bool {
    let parts: Vec<&str> = key.split('.').collect();
    parts.len() >= 2
        && parts.iter().all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        })
}

/// The name of the translation file that holds the key (help.toml if the last segment of the key is `help`, otherwise messages.toml).
fn file_for(key: &str) -> &'static str {
    if key.rsplit('.').next() == Some("help") {
        HELP_FILE
    } else {
        MESSAGE_FILES[0]
    }
}

/// Whether the key is the `--help` description of a developer subcommand (`Group::Develop`), such as `issue_refs.help` for `issue-refs`.
fn is_develop_help(key: &str) -> bool {
    Group::Develop
        .members()
        .any(|command| key == format!("{}.help", command.name.replace('-', "_")))
}

/// Whether there is a `.md#` outside `{ref:…}`.
fn bare_doc_ref(text: &str) -> bool {
    let mut rest = text.to_string();
    while let Some(at) = rest.find("{ref:") {
        let close = rest[at..].find('}').map_or(rest.len(), |end| at + end + 1);
        rest.replace_range(at..close, "");
    }
    rest.contains(".md#")
}

/// The form of a translation file (every table has only nested tables, or only strings of `ENTRY_KEYS`). `file` is the name attached to a problem.
fn shape_problems(file: &str, table: &toml::Table, prefix: &str, out: &mut Vec<String>) {
    walk_tables(table, prefix, &mut |table, prefix| {
        let leaves: Vec<&String> = table.keys().filter(|key| !table[*key].is_table()).collect();
        if leaves.is_empty() {
            return true;
        }
        let at = if prefix.is_empty() { "表の外" } else { prefix };
        for key in &leaves {
            if !ENTRY_KEYS.contains(&key.as_str()) || !table[*key].is_str() || prefix.is_empty() {
                out.push(format!(
                    "{file} の {at} の {key} は使えない（source・text・one・other の文字列だけ）"
                ));
            }
        }
        if table.values().any(toml::Value::is_table) {
            out.push(format!("{file} の {at} は訳と入れ子の表を両方持っている"));
        }
        false
    });
}

fn entry_problems(key: &str, entry: &Entry, ja: &str, out: &mut Vec<String>) {
    let want = source_hash(ja);
    if entry.source != want {
        out.push(format!(
            "{key} の訳が古い（source が {:?}、今の日本語の文面の値は \"{want}\"。訳を直してから source を書き換える）",
            entry.source
        ));
    }
    let names = placeholders(ja);
    let plural = entry.one.is_some() || entry.other.is_some();
    match (&entry.text, &entry.one, &entry.other) {
        (Some(_), None, None) | (None, Some(_), Some(_)) => {}
        _ => out.push(format!("{key} は text か、one と other のペアのどちらかを持つ")),
    }
    if plural && !names.contains("count") {
        out.push(format!(
            "{key} は one / other を持つが、日本語の文面に {{count}} が無い"
        ));
    }
    let mut check = |label: &str, text: &str, may_omit_count: bool| {
        let got = placeholders(text);
        let mut want = names.clone();
        if may_omit_count && !got.contains("count") {
            want.remove("count");
        }
        if got != want {
            out.push(format!(
                "{key} の {label} の差し込み {got:?} が日本語の文面 {names:?} と違う"
            ));
        }
        if bare_doc_ref(text) {
            out.push(format!("{key} の {label} が {{ref:…}} の外に .md# を書いている"));
        }
    };
    for (label, text, may_omit) in [
        ("text", &entry.text, false),
        ("one", &entry.one, true),
        ("other", &entry.other, false),
    ] {
        if let Some(text) = text {
            check(label, text, may_omit);
        }
    }
}

/// The self-check. `sources` are (path from the root, content), and `files` are the English translation files (name, content) in reading order.
/// Returns the list of problems. Runs the stages in order: collect the calls by key (`collect_calls`), check each key and its calls
/// (`key_problems`), then check the translation files against the calls (`translation_problems`). The stages hand their results on as
/// values and do not read each other's state; the problems are in the order of the stages.
pub fn audit(sources: &[(String, String)], files: &[(&str, &str)]) -> Vec<String> {
    let (by_key, mut problems) = collect_calls(sources);
    for (key, calls) in &by_key {
        key_problems(key, calls, &mut problems);
    }
    translation_problems(files, &by_key, &mut problems);
    problems
}

/// Collects the calls of every source by key, with the problems of the sources that cannot be read.
fn collect_calls(sources: &[(String, String)]) -> (BTreeMap<String, Vec<Call>>, Vec<String>) {
    let mut problems = Vec::new();
    let mut by_key: BTreeMap<String, Vec<Call>> = BTreeMap::new();
    for (file, source) in sources {
        let (found, unreadable) = calls(file, source);
        problems.extend(unreadable);
        for call in found {
            by_key.entry(call.key.clone()).or_default().push(call);
        }
    }
    (by_key, problems)
}

/// The problems of one key and its calls: the form of the key, different Japanese texts for the same key, then (per call) the checks of `call_problems`.
fn key_problems(key: &str, calls: &[Call], out: &mut Vec<String>) {
    if !key_shape(key) {
        out.push(format!(
            "{}:{}: キー {key:?} は <意味空間>.<名前> の形（ASCII の小文字・数字・_）でない",
            calls[0].file, calls[0].line
        ));
    }
    let texts: BTreeSet<&str> = calls.iter().map(|call| call.ja.as_str()).collect();
    if texts.len() > 1 {
        let places: Vec<String> = calls
            .iter()
            .map(|call| format!("{}:{}", call.file, call.line))
            .collect();
        out.push(format!(
            "キー {key} に違う日本語の文面が付いている（{}）",
            places.join("・")
        ));
    }
    for call in calls {
        call_problems(key, call, out);
    }
}

/// The problems of one call: a document reference outside `{ref:…}`, a name in the Japanese text that was not passed, and a name passed that is not in the Japanese text.
fn call_problems(key: &str, call: &Call, out: &mut Vec<String>) {
    if bare_doc_ref(&call.ja) {
        out.push(format!(
            "{}:{}: {key} の日本語の文面が {{ref:…}} の外に .md# を書いている",
            call.file, call.line
        ));
    }
    let names = placeholders(&call.ja);
    let missing: Vec<&String> = names.difference(&call.names).collect();
    if !missing.is_empty() {
        out.push(format!(
            "{}:{}: {key} の日本語の文面の差し込み {missing:?} を渡していない",
            call.file, call.line
        ));
    }
    let surplus: Vec<&String> = call.names.difference(&names).collect();
    if !surplus.is_empty() {
        out.push(format!(
            "{}:{}: {key} に渡した {surplus:?} が日本語の文面の差し込みに無い",
            call.file, call.line
        ));
    }
}

/// The problems of the translation files, read in order (`files`: name, content). A key in two files is read from the first one (`seen` holds where each key was first seen).
fn translation_problems(files: &[(&str, &str)], by_key: &BTreeMap<String, Vec<Call>>, out: &mut Vec<String>) {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for (file, messages) in files {
        file_problems(file, messages, by_key, &mut seen, out);
    }
}

/// The problems of one translation file: whether it parses, its shape, then (per key) a key in both files, a key in the wrong file, and the checks against the call of the key.
fn file_problems<'a>(
    file: &'a str,
    messages: &str,
    by_key: &BTreeMap<String, Vec<Call>>,
    seen: &mut BTreeMap<String, &'a str>,
    out: &mut Vec<String>,
) {
    let table: toml::Table = match messages.parse() {
        Ok(table) => table,
        Err(err) => {
            out.push(format!(
                "{file} を読めない（{}）",
                crate::reasons::toml_error(&err, messages)
            ));
            return;
        }
    };
    shape_problems(file, &table, "", out);
    for (key, entry) in parse_messages(messages).unwrap_or_default() {
        if let Some(first) = seen.get(&key) {
            out.push(format!(
                "キー {key} が {first} と {file} の両方にある（{first} のほうが使われる）"
            ));
            continue;
        }
        seen.insert(key.clone(), file);
        let want = file_for(&key);
        if want != file {
            out.push(format!("{file} のキー {key} は {want} に置く"));
        }
        if is_develop_help(&key) {
            out.push(format!(
                "{file} のキー {key} は開発用のサブコマンドの説明で、訳さない（日本語で出す。訳を消す）"
            ));
        }
        match by_key.get(&key) {
            Some(calls) => entry_problems(&key, &entry, &calls[0].ja, out),
            None => out.push(format!("{file} のキー {key} がコードの msg! に無い")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(text: &str) -> Vec<(String, String)> {
        vec![("src/x.rs".to_string(), text.to_string())]
    }

    /// Passes only messages.toml.
    fn audit_messages(sources: &[(String, String)], messages: &str) -> Vec<String> {
        audit(sources, &[("messages.toml", messages)])
    }

    fn entry(key: &str, ja: &str, body: &str) -> String {
        format!("[{key}]\nsource = \"{}\"\n{body}\n", source_hash(ja))
    }

    const CODE: &str = r#"
fn f(name: &str) -> String {
    // msg!("comment.ignored", "コメントの中は数えない")
    let _ = "msg!(\"string.ignored\", \"文字列の中も数えない\")";
    msg!("cli.unknown_command", "知らないサブコマンド: {name}", name = name)
}
"#;

    #[test]
    fn placeholders_skip_braces_and_refs() {
        assert_eq!(
            placeholders("{name} {{x}} {ref:a.md#b} {count}"),
            ["count", "name"].iter().map(std::string::ToString::to_string).collect()
        );
    }

    #[test]
    fn key_shape_and_duplicates() {
        // Passing example.
        assert!(audit_messages(&source(CODE), "").is_empty());
        // Failing example: a key of the wrong form.
        let problems = audit_messages(&source("msg!(\"Cli.Unknown\", \"x\"); msg!(\"single\", \"y\");"), "");
        assert_eq!(problems.len(), 2, "{problems:?}");
        // Failing example: different Japanese for the same key. Passing example: the same Japanese for the same key.
        let twice = |second: &str| source(&format!("msg!(\"a.b\", \"一\"); msg!(\"a.b\", \"{second}\");"));
        assert_eq!(audit_messages(&twice("二"), "").len(), 1);
        assert!(audit_messages(&twice("一"), "").is_empty());
        // It fails if msg! and msg_in! have different Japanese for the same key.
        let mixed = source("msg!(\"a.b\", \"一\"); msg_in!(lang, \"a.b\", \"二\");");
        assert_eq!(audit_messages(&mixed, "").len(), 1);
    }

    // Compares, per call and in both directions, the set of names passed and the set of interpolation names of the Japanese text.
    #[test]
    fn passed_names_match_the_placeholders() {
        // Passing examples: all passed (msg! and msg_in!), no interpolation and nothing passed, and {ref:…} and {{ }} are not counted as names.
        for text in [
            "msg!(\"a.b\", \"{x} と {y}\", y = 2, x = 1)",
            "msg_in!(lang, \"a.b\", \"{x}\", x = 1,)",
            "msg!(\"a.b\", \"差し込みなし\")",
            "msg!(\"a.b\", \"{{x}} {ref:src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則} {y}\", y = 1)",
        ] {
            assert!(audit_messages(&source(text), "").is_empty(), "{text}");
        }
        // Failing examples: forgotten, surplus, and mixed up (both problems appear). The same for msg_in!.
        for (text, want) in [
            (
                "msg!(\"a.b\", \"{x} と {y}\", x = 1)",
                &["src/x.rs:1: a.b の日本語の文面の差し込み [\"y\"] を渡していない"][..],
            ),
            (
                "msg!(\"a.b\", \"{x}\", x = 1, z = 2)",
                &["src/x.rs:1: a.b に渡した [\"z\"] が日本語の文面の差し込みに無い"],
            ),
            (
                "msg_in!(lang, \"a.b\", \"{x}\", y = 1)",
                &[
                    "src/x.rs:1: a.b の日本語の文面の差し込み [\"x\"] を渡していない",
                    "src/x.rs:1: a.b に渡した [\"y\"] が日本語の文面の差し込みに無い",
                ],
            ),
        ] {
            assert_eq!(audit_messages(&source(text), ""), want, "{text}");
        }
        // Failing example: even if only one of two calls of the same key forgets to pass, it fails at the line of that call.
        let twice = source("msg!(\"a.b\", \"{x}\", x = 1);\nmsg!(\"a.b\", \"{x}\");");
        assert_eq!(
            audit_messages(&twice, ""),
            ["src/x.rs:2: a.b の日本語の文面の差し込み [\"x\"] を渡していない"]
        );
    }

    #[test]
    fn messages_keys_must_be_in_code() {
        let ja = "知らないサブコマンド: {name}";
        let good = entry("cli.unknown_command", ja, "text = \"unknown subcommand: {name}\"");
        assert!(audit_messages(&source(CODE), &good).is_empty());
        let extra = format!("{good}{}", entry("cli.gone", "x", "text = \"gone\""));
        let problems = audit_messages(&source(CODE), &extra);
        assert_eq!(problems, ["messages.toml のキー cli.gone がコードの msg! に無い"]);
    }

    #[test]
    fn stale_source_hash_fails_with_the_current_value() {
        let stale = "[cli.unknown_command]\nsource = \"000000000000\"\ntext = \"unknown subcommand: {name}\"\n";
        let problems = audit_messages(&source(CODE), stale);
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].contains(&source_hash("知らないサブコマンド: {name}")),
            "{problems:?}"
        );
    }

    #[test]
    fn placeholders_must_match() {
        let ja = "知らないサブコマンド: {name}";
        let with = |text: &str| entry("cli.unknown_command", ja, &format!("text = \"{text}\""));
        assert!(audit_messages(&source(CODE), &with("unknown: {name}")).is_empty());
        assert_eq!(audit_messages(&source(CODE), &with("unknown: {command}")).len(), 1);
        assert_eq!(audit_messages(&source(CODE), &with("unknown")).len(), 1);
        // {{ }} and {ref:…} are not counted as interpolations.
        assert!(audit_messages(&source(CODE), &with("unknown {{x}}: {name} {ref:a.md#b}")).is_empty());
    }

    #[test]
    fn plural_needs_count_and_both_forms() {
        let ja = "項目 {count}: {tally}";
        let code = source(&format!("msg!(\"doctor.items\", \"{ja}\", count = 1, tally = 2)"));
        let with = |body: &str| entry("doctor.items", ja, body);
        // Passing example: one may omit count.
        assert!(
            audit_messages(
                &code,
                &with("one = \"one item: {tally}\"\nother = \"{count} items: {tally}\"")
            )
            .is_empty()
        );
        // Failing examples: other omits count, one alone, and both text and one.
        assert_eq!(
            audit_messages(
                &code,
                &with("one = \"{count} item: {tally}\"\nother = \"items: {tally}\"")
            )
            .len(),
            1
        );
        assert_eq!(audit_messages(&code, &with("one = \"{count} item: {tally}\"")).len(), 1);
        assert_eq!(
            audit_messages(
                &code,
                &with("text = \"{count}: {tally}\"\none = \"{count} item: {tally}\"")
            )
            .len(),
            1
        );
        // Failing example: it has one / other although the Japanese has no {count}.
        let bare = source("msg!(\"doctor.items\", \"項目\")");
        let problems = audit_messages(
            &bare,
            &entry("doctor.items", "項目", "one = \"item\"\nother = \"items\""),
        );
        assert_eq!(problems.len(), 1, "{problems:?}");
    }

    #[test]
    fn doc_refs_stay_inside_the_marker() {
        let ja = "→ {ref:src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則}";
        let code = source(&format!("msg!(\"guard.escape\", \"{ja}\")"));
        let with = |text: &str| entry("guard.escape", ja, &format!("text = \"{text}\""));
        assert!(
            audit_messages(
                &code,
                &with("→ {ref:src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則}")
            )
            .is_empty()
        );
        assert_eq!(
            audit_messages(&code, &with("→ src/agents_harness/docs/hooks.md#the-only-escape")).len(),
            1
        );
        // The same for the Japanese text.
        let bare =
            source("msg!(\"guard.escape\", \"→ src/agents_harness/docs/hooks.md#agent_guard_ok1-で外せる規則\")");
        assert_eq!(audit_messages(&bare, "").len(), 1);
    }

    #[test]
    fn messages_shape() {
        let ja = "知らないサブコマンド: {name}";
        let good = entry("cli.unknown_command", ja, "text = \"unknown: {name}\"");
        // Failing examples: a value outside a table, an unknown key, a translation and a nested table together, and an unreadable TOML.
        for bad in [
            format!("text = \"x\"\n{good}"),
            entry("cli.unknown_command", ja, "text = \"unknown: {name}\"\nnote = \"x\""),
            format!("{good}[cli.unknown_command.more]\ntext = \"y\"\n"),
            "[cli\n".to_string(),
        ] {
            assert!(!audit_messages(&source(CODE), &bad).is_empty(), "{bad}");
        }
    }

    #[test]
    fn help_keys_go_to_the_help_file() {
        assert_eq!(file_for("doctor.help"), "help.toml");
        assert_eq!(file_for("git_hooks.help"), "help.toml");
        assert_eq!(file_for("doctor.summary_items"), "messages.toml");
        assert_eq!(file_for("cli.helpful"), "messages.toml");
    }

    // `<subcommand>.help` goes in help.toml, everything else in messages.toml. A key placed in both of the two files fails.
    #[test]
    fn keys_live_in_their_file() {
        let ja = "説明";
        let code = source(&format!("msg!(\"doctor.help\", \"{ja}\"); {CODE}"));
        let help = entry("doctor.help", ja, "text = '''description'''");
        let short = entry(
            "cli.unknown_command",
            "知らないサブコマンド: {name}",
            "text = \"unknown: {name}\"",
        );
        // Passing example: each is placed in its own file.
        assert!(audit(&code, &[("messages.toml", &short), ("help.toml", &help)]).is_empty());
        // Failing example: misplacement (both).
        let problems = audit(&code, &[("messages.toml", &help), ("help.toml", &short)]);
        assert_eq!(
            problems,
            [
                "messages.toml のキー doctor.help は help.toml に置く",
                "help.toml のキー cli.unknown_command は messages.toml に置く",
            ]
        );
        // Failing example: it is in both of the two files.
        let both = format!("{help}{short}");
        let problems = audit(&code, &[("messages.toml", &short), ("help.toml", &both)]);
        assert_eq!(
            problems,
            ["キー cli.unknown_command が messages.toml と help.toml の両方にある（messages.toml のほうが使われる）"]
        );
        // Failing example: an unreadable file has the name of that file attached.
        let problems = audit(&code, &[("messages.toml", &short), ("help.toml", "[a\n")]);
        assert!(
            problems
                .iter()
                .any(|problem| problem.starts_with("help.toml を読めない")),
            "{problems:?}"
        );
    }

    // The description of a developer subcommand (`Group::Develop`) is not translated. A translation of `issue-refs` or of `release-check` fails; the same key without a
    // translation, and a translation of a subcommand that is not for development, do not.
    #[test]
    fn develop_help_is_not_translated() {
        let ja = "説明";
        let code = source(&format!(
            "msg!(\"issue_refs.help\", \"{ja}\"); msg!(\"release_check.help\", \"{ja}\"); msg!(\"doctor.help\", \"{ja}\"); {CODE}"
        ));
        let short = entry(
            "cli.unknown_command",
            "知らないサブコマンド: {name}",
            "text = \"unknown: {name}\"",
        );
        let translated = |key: &str| entry(key, ja, "text = '''description'''");
        // Passing examples: no translation of a developer subcommand, and a translation of a subcommand that is not for development.
        let doctor = translated("doctor.help");
        assert!(audit(&code, &[("messages.toml", &short), ("help.toml", &doctor)]).is_empty());
        // Failing examples: a translation of a developer subcommand (the name with `-` written as `_` is the key).
        for key in ["issue_refs.help", "release_check.help"] {
            let help = format!("{doctor}{}", translated(key));
            let problems = audit(&code, &[("messages.toml", &short), ("help.toml", &help)]);
            assert_eq!(
                problems,
                [format!(
                    "help.toml のキー {key} は開発用のサブコマンドの説明で、訳さない（日本語で出す。訳を消す）"
                )]
            );
        }
        // A key that is not a `.help` of a subcommand, such as `issue_refs.headline`, is not mistaken for one.
        assert!(!is_develop_help("issue_refs.headline"));
        assert!(!is_develop_help("doctor.help"));
        // `size` (the code size check) is not for development, so its translation stays; `file-size`, which it replaced, no longer exists.
        assert!(!is_develop_help("size.help"));
        assert!(!is_develop_help("file_size.help"));
        assert!(is_develop_help("check_derived.help"));
    }

    fn call(key: &str, ja: &str, names: &[&str]) -> Call {
        Call {
            file: "src/x.rs".to_string(),
            line: 3,
            key: key.to_string(),
            ja: ja.to_string(),
            names: names.iter().map(std::string::ToString::to_string).collect(),
        }
    }

    // `call_problems` reports, per call, a bare document reference, a name not passed, and a name passed that is not in the text.
    #[test]
    fn call_problems_check_one_call() {
        let problems = |call: &Call| {
            let mut out = Vec::new();
            call_problems("a.b", call, &mut out);
            out
        };
        // Passing examples: all passed, and the reference is inside `{ref:…}`.
        assert!(problems(&call("a.b", "{name} {ref:x.md#y}", &["name"])).is_empty());
        // Failing examples.
        assert_eq!(problems(&call("a.b", "see x.md#y", &[])).len(), 1);
        assert_eq!(
            problems(&call("a.b", "{name}", &[])),
            ["src/x.rs:3: a.b の日本語の文面の差し込み [\"name\"] を渡していない"]
        );
        assert_eq!(
            problems(&call("a.b", "x", &["other"])),
            ["src/x.rs:3: a.b に渡した [\"other\"] が日本語の文面の差し込みに無い"]
        );
        // The problems of one call are in the order: reference, not passed, surplus.
        assert_eq!(problems(&call("a.b", "x.md# {a}", &["b"])).len(), 3);
    }

    // `key_problems` reports the form of the key and different Japanese texts for the key, then the problems of each call.
    #[test]
    fn key_problems_check_one_key() {
        let problems = |key: &str, calls: &[Call]| {
            let mut out = Vec::new();
            key_problems(key, calls, &mut out);
            out
        };
        // Passing example.
        assert!(problems("a.b", &[call("a.b", "一", &[]), call("a.b", "一", &[])]).is_empty());
        // Failing examples: the form of the key, and different texts (the places are listed).
        assert_eq!(problems("Bad", &[call("Bad", "一", &[])]).len(), 1);
        assert_eq!(
            problems("a.b", &[call("a.b", "一", &[]), call("a.b", "二", &[])]),
            ["キー a.b に違う日本語の文面が付いている（src/x.rs:3・src/x.rs:3）"]
        );
        // The problems of the key come before those of its calls.
        let both = problems("Bad", &[call("Bad", "{n}", &[])]);
        assert_eq!(both.len(), 2, "{both:?}");
        assert!(both[0].contains("<意味空間>.<名前>"), "{both:?}");
    }

    // `collect_calls` groups the calls of the sources by key, and keeps the problems of the sources that cannot be read.
    #[test]
    fn collect_calls_groups_by_key() {
        let sources = source("msg!(\"a.b\", \"一\"); msg!(\"c.d\", \"二\"); msg!(\"a.b\", \"一\");");
        let (by_key, problems) = collect_calls(&sources);
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(by_key.keys().map(String::as_str).collect::<Vec<_>>(), ["a.b", "c.d"]);
        assert_eq!(by_key["a.b"].len(), 2);
        // Failing example: a call that cannot be read is a problem, and is not in the groups.
        let (by_key, problems) = collect_calls(&source("msg!(name, \"x\");"));
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(by_key.is_empty());
    }

    // `file_problems` reads one translation file: a file that does not parse stops there, and a key already seen in an earlier file is left to that file.
    #[test]
    fn file_problems_check_one_file() {
        let by_key: BTreeMap<String, Vec<Call>> = [("a.b".to_string(), vec![call("a.b", "一", &[])])]
            .into_iter()
            .collect();
        let run = |file: &'static str, messages: &str, seen: &mut BTreeMap<String, &'static str>| {
            let mut out = Vec::new();
            file_problems(file, messages, &by_key, seen, &mut out);
            out
        };
        let good = entry("a.b", "一", "text = \"one\"");
        // Passing example: the key is in the code and in the file it belongs to; it is recorded in `seen`.
        let mut seen = BTreeMap::new();
        assert!(run("messages.toml", &good, &mut seen).is_empty());
        assert_eq!(seen.get("a.b"), Some(&"messages.toml"));
        // Failing example: the same key in a later file (the first one is used).
        assert_eq!(
            run("help.toml", &good, &mut seen),
            ["キー a.b が messages.toml と help.toml の両方にある（messages.toml のほうが使われる）"]
        );
        // Failing examples: a file that does not parse is one problem and nothing else; a key that is not in the code.
        let broken = run("messages.toml", "= broken", &mut BTreeMap::new());
        assert_eq!(broken.len(), 1, "{broken:?}");
        assert_eq!(
            run(
                "messages.toml",
                &entry("z.y", "x", "text = \"t\""),
                &mut BTreeMap::new()
            ),
            ["messages.toml のキー z.y がコードの msg! に無い"]
        );
    }

    /// The sources and translations of this repository pass the self-check, and the translations bundled in the executable are the same as the files in the clone (translations
    /// before `git add` are not bundled; build.rs).
    #[test]
    fn this_repository_passes() {
        let crate_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut sources = Vec::new();
        collect_rs(&crate_dir.join("src"), crate_dir, &mut sources);
        assert!(!sources.is_empty());
        let paths = super::super::Lang::En.messages_paths();
        let texts: Vec<String> = paths
            .iter()
            .map(|path| {
                std::fs::read_to_string(crate_dir.join("../..").join(crate::data::PACKAGE_DIR).join(path))
                    .unwrap_or_else(|err| panic!("cannot read {path} ({err})"))
            })
            .collect();
        let files: Vec<(&str, &str)> = super::super::messages::MESSAGE_FILES
            .iter()
            .copied()
            .zip(texts.iter().map(String::as_str))
            .collect();
        let problems = audit(&sources, &files);
        assert!(problems.is_empty(), "{}", problems.join("\n"));
        for (path, text) in paths.iter().zip(&texts) {
            assert_eq!(
                crate::data::text(path),
                Some(text.as_str()),
                "the bundled {path} differs from the file in the clone (git add it, then build)"
            );
        }
    }

    fn collect_rs(dir: &std::path::Path, base: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .expect("src")
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                collect_rs(&path, base, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let rel = path.strip_prefix(base).unwrap_or(&path).to_string_lossy().to_string();
                out.push((rel, std::fs::read_to_string(&path).expect("source")));
            }
        }
    }
}
