//! The two files the harness writes: the record of the list delivered last time and the version pin in conf.d (their leading comments, reading, writing).

use crate::msg;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use crate::i18n::Lang;

use super::version::{prerelease_refusal, tag_form};
use super::{CONF_D, DELIVERED, LANGUAGE, PATH, TOOL};

/// A comment with `# ` added to the head of each line of the text (each line ends with a newline).
fn comment_lines(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let _ = writeln!(out, "# {line}");
    }
    out
}

/// The leading comment used when sync newly creates the version pin file. It is text that stays in the repository, so it is rendered in `lang` (the language of the settings of the target clone)
/// (→ docs/decisions/i18n.md#派生リポジトリに残るファイルの頭の注釈は設定の言語で書く, handled the same as the other text that stays in the repository → docs/decisions/i18n.md#リポジトリに残る文面は設定の言語だけで決め環境では変えない). The key line does not change by language.
pub fn header(lang: Lang) -> String {
    comment_lines(&crate::msg_in!(
        lang,
        "pin.header",
        "ハーネスが前に配布した一覧（{delivered}）と、配布した文書の言語（{language}）。sync が書く。\nバージョンの固定は {conf_d} にある。",
        delivered = DELIVERED,
        language = LANGUAGE,
        conf_d = CONF_D
    ))
}

/// The leading comment of conf.d (rendered in `lang` like `header` → docs/decisions/i18n.md#派生リポジトリに残るファイルの頭の注釈は設定の言語で書く).
fn conf_header(lang: Lang) -> String {
    comment_lines(&crate::msg_in!(
        lang,
        "pin.conf_header",
        "agents-harness のバージョンの固定。書くのは agents-harness の init と sync --to だけ（guard が止める）。\nツールの名前は package が持ち、ここからはバージョン（tag）だけを読む。"
    ))
}

/// The pinned version in conf.d. None if conf.d does not exist. Empty if it exists but cannot be read, or has no line for that tool.
/// Besides a string, the value also accepts the table mise reads (`{ version = "…" }`) and an array (the first element).
pub fn read_version(root: &Path) -> Option<String> {
    let path = root.join(CONF_D);
    if !path.is_file() {
        return None;
    }
    Some(fs::read_to_string(path).map_or_default(|text| version_of(&text)))
}

/// Whether conf.d has a conflict mark of git (a line that starts with `<<<<<<<` or `>>>>>>>`: a rebase or merge stopped on the pin
/// line). Such a file is not TOML, so mise fails on it (measured: mise 2026.10.17), and the pin cannot be read (`read_version` is
/// empty). False if conf.d is absent or cannot be read.
pub fn has_conflict_mark(root: &Path) -> bool {
    fs::read_to_string(root.join(CONF_D)).is_ok_and(|text| {
        text.lines()
            .any(|line| line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>"))
    })
}

/// What to do about a pin file with a conflict mark, for the texts that say so (`install`, `template apply`, T13 and C01 of
/// `doctor`, the start of a session), so that they name the same ways.
pub fn conflict_ways() -> String {
    msg!(
        "pin.conflict_ways",
        "rebase の途中で、衝突した commit が自動のバージョンアップの commit なら git rebase --skip を実行し、それ以外なら git rebase --abort を実行する。merge の途中なら git merge --abort を実行する。バージョンの固定のファイルは guard が編集を止めるので、直接編集しない"
    )
}

/// The pinned version in the text of conf.d (how to read it is `read_version`). Empty if it cannot be read as TOML, or has no line for that tool.
pub fn version_of(text: &str) -> String {
    let Ok(table) = text.parse::<toml::Table>() else {
        return String::new();
    };
    let mut value = table.get("tools").and_then(|tools| tools.get(TOOL)).cloned();
    if let Some(toml::Value::Array(items)) = &value {
        value = items.first().cloned();
    }
    if let Some(toml::Value::Table(inner)) = &value {
        value = inner.get("version").cloned();
    }
    // Make the same string as Python's `str(value).strip()` (bool passes as a kind of int and becomes `True` / `False`).
    match value {
        Some(toml::Value::String(text)) => text.trim().to_string(),
        Some(toml::Value::Integer(number)) => number.to_string(),
        Some(toml::Value::Float(number)) => format!("{number:?}"),
        Some(toml::Value::Boolean(flag)) => if flag { "True" } else { "False" }.to_string(),
        _ => String::new(),
    }
}

/// The text of conf.d (only the one line for that tool). The leading comment is rendered in `lang`.
pub fn conf_text(version: &str, lang: Lang) -> String {
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_default();
    format!("{}[tools]\n{} = {}\n", conf_header(lang), quote(TOOL), quote(version))
}

/// Writes the pinned version to conf.d (only init and `sync --to` write it; it is the harness's record). The written form follows `tag_form`.
/// A prerelease version is not written (`prerelease_refusal`. The caller refuses it first, but the writing entry guards against it too). `lang` is the language of the leading comment,
/// and the caller passes the language of the target clone (the target of init can differ from the clone at cwd, so the settings are not read here).
pub fn write_version(root: &Path, version: &str, lang: Lang) -> std::io::Result<()> {
    if let Some(why) = prerelease_refusal(version) {
        return Err(std::io::Error::other(why));
    }
    let path = root.join(CONF_D);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, conf_text(&tag_form(version), lang))
}

/// The content of the record of the list delivered last time. None if absent. An empty table if it cannot be read.
pub fn read(root: &Path) -> Option<toml::Table> {
    let path = root.join(PATH);
    if !path.is_file() {
        return None;
    }
    Some(
        fs::read_to_string(path)
            .ok()
            .and_then(|text| text.parse::<toml::Table>().ok())
            .unwrap_or_default(),
    )
}

/// The language of the delivered documents written in the record (the value of `LANGUAGE` → docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める). None if there is no line (sync of versions before the one that writes this line
/// delivers in ja, the language of the originals).
pub fn written_language(record: &toml::Table) -> Option<String> {
    record
        .get(LANGUAGE)
        .map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conf_text_writes_one_line() {
        let text = conf_text("v1.0.0", Lang::Ja);
        assert!(text.ends_with("[tools]\n\"github:Vaduz/agents-harness\" = \"v1.0.0\"\n"));
        assert!(text.parse::<toml::Table>().is_ok());
    }

    #[test]
    fn headers_follow_the_language_and_readers_skip_them() {
        // Only the leading comment changes by language, and the key line does not change (→ docs/decisions/i18n.md#派生リポジトリに残るファイルの頭の注釈は設定の言語で書く).
        assert!(
            conf_header(Lang::Ja).starts_with("# agents-harness のバージョンの固定。"),
            "{}",
            conf_header(Lang::Ja)
        );
        assert!(
            conf_header(Lang::En).starts_with("# Version pin of agents-harness."),
            "{}",
            conf_header(Lang::En)
        );
        assert!(
            header(Lang::Ja).starts_with(&format!("# ハーネスが前に配布した一覧（{DELIVERED}）")),
            "{}",
            header(Lang::Ja)
        );
        assert!(
            header(Lang::En).starts_with(&format!(
                "# The list of files the harness distributed last time ({DELIVERED})"
            )),
            "{}",
            header(Lang::En)
        );
        let body = |text: &str| text[text.find("[tools]").unwrap()..].to_string();
        assert_eq!(
            body(&conf_text("v1.0.0", Lang::Ja)),
            body(&conf_text("v1.0.0", Lang::En))
        );
        for lang in Lang::ALL {
            // A form in which the readers (TOML parse and the bootstrap's sed) do not read the leading comment: every line starts with `# ` and ends with a newline.
            for text in [header(lang), conf_header(lang)] {
                assert!(text.ends_with('\n'), "{lang:?}: {text}");
                for line in text.lines() {
                    assert!(line.starts_with("# "), "{lang:?}: {line}");
                }
            }
            let conf = conf_text("v1.0.0", lang);
            assert_eq!(version_of(&conf), "v1.0.0", "{lang:?}");
            let table: toml::Table = conf.parse().unwrap();
            assert_eq!(table.keys().collect::<Vec<_>>(), ["tools"], "{lang:?}");
            let record: toml::Table = format!("{}language = \"en\"\n{DELIVERED} = []\n", header(lang))
                .parse()
                .unwrap();
            assert!(
                record.len() == 2 && record.contains_key(DELIVERED) && record.contains_key(LANGUAGE),
                "{lang:?}: {record:?}"
            );
        }
    }
}
