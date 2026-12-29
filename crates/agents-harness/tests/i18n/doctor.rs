//! Decision table for the output of `doctor` in each display language (rows, columns, notes, legend, and JSON).

use crate::common::*;
use crate::{c33, json_rows, run_lang, tree};
use serde_json::Value;
use std::sync::OnceLock;

// The "item N" line of the doctor summary. In English one / other is chosen by the count (plural here).
#[test]
fn doctor_summary_line_follows_the_language() {
    let scratch = Scratch::new("i18n-doctor-summary");
    let root = tree(&scratch, None);
    let summary = |env: &[(&str, &str)]| text(&run_lang(&root, &["doctor"], env).stdout);
    let english = summary(&[("LC_ALL", "en_US.UTF-8")]);
    let line = english
        .lines()
        .find(|line| line.contains(" items: ✓ implemented "))
        .unwrap_or_else(|| panic!("the English summary line is missing:\n{english}"));
    assert!(line.ends_with(" s)"), "{line}");
    assert!(!english.lines().any(|line| line.starts_with("項目 ")), "{english}");
    assert!(
        english.contains("Language: display en (from LC_ALL), setting not written (default en)"),
        "{english}"
    );
    let japanese = summary(&[("LANG", "ja_JP.UTF-8")]);
    assert!(japanese.lines().any(|line| line.starts_with("項目 ")), "{japanese}");
    assert!(!japanese.contains(" items: "), "{japanese}");
    assert!(
        japanese.contains("言語: 表示 ja（LANG から）・設定 書かれていない（既定は en）"),
        "{japanese}"
    );
}

/// The output of `doctor` in an English environment and in a Japanese environment of the same clone (one run for all
/// the tests that read the frame of the output).
struct DoctorText {
    english: String,
    japanese: String,
}

fn doctor_text() -> &'static DoctorText {
    static TEXT: OnceLock<DoctorText> = OnceLock::new();
    TEXT.get_or_init(|| {
        let scratch = Scratch::new("i18n-doctor-lines");
        let root = tree(&scratch, None);
        let output = |env: &[(&str, &str)]| text(&run_lang(&root, &["doctor"], env).stdout);
        DoctorText {
            english: output(&[("LC_ALL", "en_US.UTF-8")]),
            japanese: output(&[("LANG", "ja_JP.UTF-8")]),
        }
    })
}

// The line under a row that points at the registry ("Overview") names the feature in the display language: no Japanese in
// English, and the name of the registry in Japanese. The location is the same in both.
#[test]
fn doctor_overview_names_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    let lines = |text: &str, heading: &str| -> Vec<String> {
        text.lines()
            .filter_map(|line| line.trim_start().strip_prefix(heading))
            .map(|rest| rest.trim_start().to_string())
            .collect()
    };
    let (english, japanese_lines) = (lines(english, "Overview "), lines(japanese, "概要 "));
    assert!(!english.is_empty(), "no overview line");
    assert_eq!(english.len(), japanese_lines.len());
    for (en, ja) in english.iter().zip(&japanese_lines) {
        assert!(!en.chars().any(self::japanese), "{en}");
        assert!(ja.chars().any(self::japanese), "{ja}");
        assert_eq!(en.split_whitespace().next(), ja.split_whitespace().next());
    }
}

// The frame of doctor's output for people. The item descriptions, the headings under the
// rows, the field names, and the cell and fail summary lines become English, and stay Japanese in a Japanese
// environment. The mark of a row (the first word of the row) and the item id do not change with the language.
#[test]
fn doctor_item_rows_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    let t02 = head(english, "T02");
    assert!(t02.contains("  loading the settings file (TOML)"), "{t02}");
    let t02_ja = head(japanese, "T02");
    assert!(t02_ja.contains("  設定ファイル（TOML）の読み込み"), "{t02_ja}");
    // The mark of a row does not change with the language.
    assert_eq!(t02.split_whitespace().next(), t02_ja.split_whitespace().next());
    assert!(t02.trim_start().starts_with("○ required T02"), "{t02}");
    assert!(t02_ja.trim_start().starts_with("○ 必須 T02"), "{t02_ja}");
}

/// The column where the description starts, for each item row whose severity word is one of `words`.
fn description_columns(text: &str, words: [&str; 4]) -> Vec<usize> {
    text.lines()
        .filter_map(|line| {
            let mut found = line.split_whitespace();
            let mark = found.next()?;
            let word = found.next()?;
            let id = found.next()?;
            (["✓", "✗", "?", "○", "⊘", "—"].contains(&mark) && words.contains(&word)).then(|| {
                let id_at = line.find(id).unwrap_or(0) + id.len();
                let rest = &line[id_at..];
                line[..id_at].chars().count() + rest.chars().take_while(|c| *c == ' ').count()
            })
        })
        .collect()
}

// The severity words of the lines are the words of the display language, and the descriptions start in the same column
// on every item row whatever the width of the word (a failing example: the words padded to the Japanese width, or not
// padded).
#[test]
fn doctor_descriptions_start_in_one_column() {
    let english = &doctor_text().english;
    let columns = description_columns(english, ["required", "high", "medium", "low"]);
    // The skipped items (14 in this clone) have no row without `-v`, so 35 of the 49 rows are there.
    assert!(columns.len() >= 30, "{columns:?}");
    assert!(
        columns.windows(2).all(|pair| pair[0] == pair[1]),
        "{columns:?}\n{english}"
    );
    for word in ["required", "high", "medium", "low"] {
        assert!(
            english.lines().any(|line| line.split_whitespace().nth(1) == Some(word)),
            "{word}\n{english}"
        );
    }
}

// The state word at the end of a row is English in both languages, and the names of the cells that are not pass follow
// it in the display language.
#[test]
fn doctor_row_ends_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    let (t02, t02_ja) = (head(english, "T02"), head(japanese, "T02"));
    assert!(
        t02.ends_with("  [missing]") && t02_ja.ends_with("  [missing]"),
        "{t02} {t02_ja}"
    );
    let t01 = head(english, "T01");
    let t01_ja = head(japanese, "T01");
    assert!(
        t01.ends_with("[defect: configured, installed, invocation fail]"),
        "{t01}"
    );
    assert!(t01_ja.ends_with("[defect: 設定・実体・動作 fail]"), "{t01_ja}");
}

// The lines under the rows that say what is left out or what `--with-ai` runs. Between the line of items and the
// legend is the line that says how many skipped items are left out (shown with `-v`). The English line of
// `--with-ai` has no Japanese in it.
#[test]
fn doctor_notes_under_the_rows_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    assert!(
        english
            .lines()
            .any(|line| line == "14 skipped items are not shown (-v shows them with the reason)"),
        "{english}"
    );
    assert!(
        japanese
            .lines()
            .any(|line| line == "skipped の 14 項目は出力していない（-v で理由と一緒に出力する）"),
        "{japanese}"
    );
    // The line that names the items `--with-ai` runs is in both languages, and the English one has no Japanese in it.
    assert!(
        english
            .lines()
            .any(|line| line == "items that --with-ai runs 4: H01, H02, H03, H04 (starts the host agent and calls AI)"),
        "{english}"
    );
    assert!(
        japanese.lines().any(|line| line
            == "--with-ai で実行できる項目 4: H01・H02・H03・H04（ホストのエージェントを起動し、AI を呼ぶ）"),
        "{japanese}"
    );
}

/// Whether the line that follows the line of items by 2 is `sentence`.
fn legend(text: &str, sentence: &str) -> bool {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .position(|line| line.starts_with("項目 ") || line.contains(" items: ") || line.contains(" item: "))
        .is_some_and(|at| lines.get(at + 2) == Some(&sentence))
}

// The legend of the severity follows the line of items in the summary, in the display language, and the headings of the
// detail of an item are in the display language too.
#[test]
fn doctor_legend_and_detail_headings_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    assert!(
        legend(
            english,
            "Severity: 4 levels, required, high, medium, low (required is for items without which accidents cannot be stopped, and items that other items depend on)"
        ),
        "{english}"
    );
    assert!(
        legend(
            japanese,
            "重要度は必須・高・中・低の 4 段階（必須は、欠けると事故を止められない項目と、ほかの項目の前提になる項目）"
        ),
        "{japanese}"
    );
    let detail = |text: &str, title: &str| text.lines().any(|line| line.trim_start().starts_with(title));
    assert!(
        detail(english, "Next step  ") && detail(english, "Source  "),
        "{english}"
    );
    assert!(!detail(english, "次にすること"), "{english}");
    assert!(
        detail(japanese, "次にすること  ") && detail(japanese, "ソース  "),
        "{japanese}"
    );
}

// The lines that sum up the cells and the defect items.
#[test]
fn doctor_cell_and_defect_summaries_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    assert!(
        english
            .lines()
            .any(|line| line.ends_with("(configured, installed and invocation of the items in scope)")),
        "{english}"
    );
    assert!(
        english.lines().any(|line| line.contains(" defect items: ")),
        "{english}"
    );
    assert!(
        japanese.lines().any(|line| line.starts_with("defect の項目 ")),
        "{japanese}"
    );
}

// The item sentences of the C group (the 2nd part of I-3b). C06 of a clone with no settings gives guidance to write
// [guard]. The name of the kind that the delivered files always include (the 4th part of I-3d. It appears in the fix
// for T10).
#[test]
fn doctor_item_sentences_follow_the_language() {
    let DoctorText { english, japanese } = doctor_text();
    let c06 = head(english, "C06");
    assert!(
        c06.contains("  limits on operations that cost money or publish"),
        "{c06}"
    );
    assert!(
        english.contains(
            "write the commands that cost money (such as calls to AI), the commands that cannot be undone, and the flags that limit counts in [guard] of .config/agent-harness.toml; then this item is inspected"
        ),
        "{english}"
    );
    assert!(
        japanese.contains(
            "AI を呼ぶなど費用がかかるコマンド、取り消せないコマンド、件数の上限のフラグを .config/agent-harness.toml の [guard] に書くと、この項目を点検する"
        ),
        "{japanese}"
    );
    assert!(
        english.contains("Codex hook settings (.agents/hooks.json)"),
        "{english}"
    );
    assert!(
        japanese.contains("Codex のフックの設定（.agents/hooks.json）"),
        "{japanese}"
    );
}

/// Reduces a row of `doctor --json` to only the fields that must not change with the language (id, the 3 fields, state,
/// refs).
/// evidence and remediation contain sentences.
fn invariant(rows: &[Value]) -> Vec<Value> {
    rows.iter()
        .map(|row| {
            serde_json::json!({
                "id": row["id"],
                "configured": row["configured"],
                "installed": row["installed"],
                "invocation": row["invocation"],
                "state": row["state"],
                "refs": row["refs"],
            })
        })
        .collect()
}

/// A string that contains Japanese characters in a JSON value (location, value).
fn japanese_strings(value: &Value, at: &str, out: &mut Vec<String>) {
    match value {
        Value::String(text) if text.chars().any(japanese) => out.push(format!("{at}: {text}")),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                japanese_strings(item, &format!("{at}[{index}]"), out);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                japanese_strings(item, &format!("{at}.{key}"), out);
            }
        }
        _ => {}
    }
}

// No untranslated Japanese remains in evidence and remediation of doctor --json in an English environment (This catches translation omissions that the pairs of representative messages cannot).
// refs does not change with the display language, so it is not checked. The failing example is a Japanese environment
// (the same clone gives Japanese).
#[test]
fn doctor_json_text_is_translated() {
    let scratch = Scratch::new("i18n-doctor-text");
    let root = tree(&scratch, Some("[language]\nrepository = \"ja\"\n"));
    let found = |env: &[(&str, &str)]| -> Vec<String> {
        let mut out = Vec::new();
        for row in json_rows(&run_lang(&root, &["doctor", "--json"], env)) {
            let id = row["id"].as_str().unwrap_or("").to_string();
            japanese_strings(&row["evidence"], &format!("{id}.evidence"), &mut out);
            japanese_strings(&row["remediation"], &format!("{id}.remediation"), &mut out);
        }
        out
    };
    let english = found(&[("LC_ALL", "en_US.UTF-8")]);
    assert!(
        english.is_empty(),
        "sentences that are not translated:\n{}",
        english.join("\n")
    );
    assert!(!found(&[("LANG", "ja_JP.UTF-8")]).is_empty());
}

// Running doctor --json on the same clone with ja and en gives the same verdicts and jump targets, and only the evidence
// of C33 shows the display language.
#[test]
fn doctor_json_does_not_depend_on_the_language() {
    let scratch = Scratch::new("i18n-doctor-json");
    let root = tree(&scratch, Some("[language]\nrepository = \"ja\"\n"));
    let ja = json_rows(&run_lang(&root, &["doctor", "--json"], &[("LANG", "ja_JP.UTF-8")]));
    let en = json_rows(&run_lang(&root, &["doctor", "--json"], &[("LC_ALL", "en_US.UTF-8")]));
    assert!(!ja.is_empty());
    assert_eq!(invariant(&ja), invariant(&en));
    assert_eq!(c33(&ja)["evidence"]["display"], "ja");
    assert_eq!(c33(&ja)["evidence"]["displaySource"], "LANG");
    assert_eq!(c33(&en)["evidence"]["display"], "en");
    assert_eq!(c33(&en)["evidence"]["displaySource"], "LC_ALL");
    assert_eq!(c33(&en)["evidence"]["repository"], "ja");
}

/// The row of item `id` (the third word of the row is the id).
fn head(text: &str, id: &str) -> String {
    text.lines()
        .find(|line| line.split_whitespace().nth(2) == Some(id))
        .unwrap_or_else(|| panic!("there is no row for {id}:\n{text}"))
        .to_string()
}

/// Whether it is a Japanese character (kana, kanji, full-width symbol).
fn japanese(ch: char) -> bool {
    matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}')
}
