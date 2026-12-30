//! The two files the harness writes: the record of the list delivered last time and the version pin in conf.d (their leading comments, reading, writing).

use crate::process::git::{git_path, operations_in_progress};
use crate::{githooks, msg};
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

/// Which of the two files the harness writes holds the conflict marker.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Marked {
    /// The version pin file (`CONF_D`).
    Pin,
    /// The record of the list delivered last time (`PATH`).
    Record,
}

/// Whether conf.d has a conflict mark of git (a line that starts with `<<<<<<<` or `>>>>>>>`: a rebase or merge stopped on the pin
/// line). Such a file is not TOML, so mise fails on it (measured: mise 2026.10.17), and the pin cannot be read (`read_version` is
/// empty). False if conf.d is absent or cannot be read.
pub fn has_conflict_mark(root: &Path) -> bool {
    file_has_mark(&root.join(CONF_D))
}

/// Whether the record has a conflict mark of git (as `has_conflict_mark` for conf.d). The list of delivered files cannot
/// be read then.
pub fn record_has_conflict_mark(root: &Path) -> bool {
    file_has_mark(&root.join(PATH))
}

fn file_has_mark(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| {
        text.lines()
            .any(|line| line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>"))
    })
}

/// The two sides of a text with conflict markers, each as a whole text. The base section of the `diff3` styles belongs to
/// neither. None if the markers do not pair up.
///
/// Inside a base section git can leave the markers of a merge of the bases; those are longer than seven characters, so only
/// a line of exactly seven `=` ends the section.
pub fn conflict_sides(text: &str) -> Option<[String; 2]> {
    #[derive(Clone, Copy, PartialEq)]
    enum At {
        Outside,
        Ours,
        Base,
        Theirs,
    }
    let mut at = At::Outside;
    let mut sides = [String::new(), String::new()];
    for line in text.split_inclusive('\n') {
        let middle = line.trim_end() == "=======";
        match at {
            At::Outside if line.starts_with("<<<<<<<") => at = At::Ours,
            At::Outside if line.starts_with(">>>>>>>") => return None,
            At::Outside => sides.iter_mut().for_each(|side| side.push_str(line)),
            At::Ours if line.starts_with("|||||||") => at = At::Base,
            At::Ours | At::Base if middle => at = At::Theirs,
            At::Ours if line.starts_with("<<<<<<<") || line.starts_with(">>>>>>>") => return None,
            At::Ours => sides[0].push_str(line),
            At::Base => {}
            At::Theirs if line.starts_with(">>>>>>>") => at = At::Outside,
            At::Theirs if line.starts_with("<<<<<<<") => return None,
            At::Theirs => sides[1].push_str(line),
        }
    }
    (at == At::Outside).then_some(sides)
}

/// What to do about a file with a conflict mark in the clone `root`, for the texts that say so (`sync`, `init`,
/// `install`, `template apply`, the items of `doctor`, the start of a session), so that they name the same ways.
///
/// The way depends on the operation in progress, which is read from the git directory. A rebase is looked at first: a
/// stopped one can also leave `CHERRY_PICK_HEAD`, and `rebase-apply` with the file `applying` is `git am`. With none
/// (the markers are in a commit, or `git stash pop` left them), only writing the file anew helps. The record holds no
/// version, so the tag for it is the pinned one; with the pin file marked as well, the pin file's way repairs both.
pub fn conflict_ways(root: &Path, marked: Marked) -> String {
    let marked = if has_conflict_mark(root) { Marked::Pin } else { marked };
    let way = match interrupted(root) {
        Some("rebase") => msg!(
            "pin.way_rebase",
            "rebase の途中で、衝突した commit が自動のバージョンアップの commit なら git rebase --skip を実行し、それ以外なら git rebase --abort を実行する"
        ),
        Some(command) => msg!(
            "pin.way_abort",
            "git {command} の途中なので、git {command} --abort を実行する",
            command = command
        ),
        None if marked == Marked::Record => msg!(
            "pin.way_rewrite_record",
            "{entry} sync --to {tag} を実行して記録を書き直す。記録にはバージョンが無いので、{tag} は固定しているバージョンにする",
            entry = githooks::ENTRY,
            tag = read_version(root)
                .filter(|version| !version.is_empty())
                .unwrap_or_else(|| "<tag>".to_string())
        ),
        None => msg!(
            "pin.way_rewrite",
            "{entry} sync --to <tag> を実行してファイルを書き直す。<tag> は、ファイルの衝突のマーカーの間にある 2 つのバージョンのうち新しい方にする",
            entry = githooks::ENTRY
        ),
    };
    match marked {
        Marked::Pin => msg!(
            "pin.conflict_ways",
            "{way}。バージョンの固定のファイルは guard が編集を止めるので、直接編集しない",
            way = way
        ),
        Marked::Record => way,
    }
}

/// The git command whose operation is in progress in `root` (None if none is, or git cannot be read).
fn interrupted(root: &Path) -> Option<&'static str> {
    let found = operations_in_progress(root);
    let has = |mark: &str| found.iter().any(|name| name == mark);
    if has("rebase-apply") && git_path(root, &["--git-path", "rebase-apply/applying"]).is_some_and(|path| path.exists())
    {
        return Some("am");
    }
    if has("rebase-merge") || has("rebase-apply") {
        return Some("rebase");
    }
    [
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
    ]
    .into_iter()
    .find_map(|(mark, command)| has(mark).then_some(command))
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
    fn conflict_sides_are_whole_texts_without_the_base() {
        let sides = |text: &str| conflict_sides(text).map(|[ours, theirs]| (ours, theirs));
        let pair = |ours: &str, theirs: &str| Some((ours.to_string(), theirs.to_string()));
        assert_eq!(sides("a\nb\n"), pair("a\nb\n", "a\nb\n"));
        assert_eq!(
            sides("a\n<<<<<<< HEAD\nb\n=======\nc\n>>>>>>> x\nd\n"),
            pair("a\nb\nd\n", "a\nc\nd\n")
        );
        // diff3, with the markers of a merge of the bases inside the base section, and CRLF.
        assert_eq!(
            sides(
                "<<<<<<< HEAD\nb\n||||||| base\n<<<<<<<<< one\no\n=========\np\n>>>>>>>>> two\n=======\nc\n>>>>>>> x\n"
            ),
            pair("b\n", "c\n")
        );
        assert_eq!(sides("<<<<<<< a\r\nb\r\n=======\r\n>>>>>>> x\r\n"), pair("b\r\n", ""));
        // Failing examples: markers that do not pair up.
        for text in [
            "<<<<<<< a\nb\n",
            "b\n>>>>>>> x\n",
            "<<<<<<< a\nb\n=======\nc\n",
            "<<<<<<< a\nb\n>>>>>>> x\n",
        ] {
            assert_eq!(sides(text), None, "{text:?}");
        }
    }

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

    #[test]
    fn the_way_out_follows_the_operation_in_progress() {
        let root = std::env::temp_dir().join(format!("agents-harness-pin-ways-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let done = std::process::Command::new("git")
            .args(["init", "-q", "."])
            .current_dir(&root)
            .status()
            .unwrap();
        assert!(done.success());
        let cases: &[(&[&str], Option<&str>)] = &[
            (&[], None),
            // Bisect stops nothing that left the markers.
            (&["BISECT_LOG"], None),
            (&["MERGE_HEAD"], Some("merge")),
            (&["CHERRY_PICK_HEAD"], Some("cherry-pick")),
            (&["REVERT_HEAD"], Some("revert")),
            (&["rebase-merge/"], Some("rebase")),
            // A stopped rebase can also leave CHERRY_PICK_HEAD, and its `merge` command MERGE_HEAD.
            (&["rebase-merge/", "CHERRY_PICK_HEAD", "MERGE_HEAD"], Some("rebase")),
            (&["rebase-apply/"], Some("rebase")),
            (&["rebase-apply/", "rebase-apply/applying"], Some("am")),
        ];
        for (marks, want) in cases {
            for mark in *marks {
                let path = root.join(".git").join(mark);
                if mark.ends_with('/') {
                    fs::create_dir_all(path).unwrap();
                } else {
                    fs::write(path, "0").unwrap();
                }
            }
            assert_eq!(interrupted(&root), *want, "{marks:?}");
            for mark in marks.iter().rev() {
                let path = root.join(".git").join(mark);
                let _ = fs::remove_dir_all(&path);
                let _ = fs::remove_file(&path);
            }
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
