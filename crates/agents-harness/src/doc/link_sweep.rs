//! Sweeps the forms in the ledger that a machine can judge (`harness link-sweep`. →
//! src/agents_harness/skills/doc-link-audit/SKILL.md#文書間リンクの意味監査).
//!
//! There are 5 forms swept (A to C are judgments, and D and E are a sorting of candidates to read). The 4 forms that
//! are excluded, and the reasons, are in `description` (the description shown by `--help`). The rule for slugs is the
//! same one as in the check of the existence of references (`slug::slugify_heading`).
//!
//! This file holds the entry point, the reading of the ledger, and the lines that close the report. The forms are in the
//! children.
//!
//! - `judgment` — forms A to C, the judgments.
//! - `candidates` — forms D and E, the sortings of what to read.

mod candidates;
mod judgment;

use std::path::Path;

use regex::Regex;

use super::common;
use crate::msg;
use crate::pytext;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "link_sweep.help",
        "台帳のうち、機械で判定できる形を掃く。手で読む前にここを通して、手作業の範囲を削る。

    harness link-sweep <台帳.tsv> [リポジトリのルート]

台帳は `harness link-inventory` が作る。
文書間リンクの意味監査（→ {ref:src/agents_harness/skills/doc-link-audit/SKILL.md#文書間リンクの意味監査}）の 2 工程目。

見るのは「表示文字列が名乗っているもの」と「行き先」の対応だけ。行き先の中身が参照元の
主張と合っているかは機械では見られない。そこは人が読む。

掃く形は 5 つ。A〜C は判定で、D と E は**判定ではなく読むべき候補の振り分け**。

正常なのに落ちる形を 4 つ外してある。**外す条件を変えるときは、わざと壊すと落ちることを
先に確認すること**（台帳の `text` を 1 行書き換えれば試せる）。どれも派生リポジトリで
実際に誤検出を出してから外したもの。

- 番号の後ろに文が続く名乗り（`ADR NNNN の次` の形）。形 B は番号だけの形に限る。
- 見出しの一部だけ・番号を落として名乗る形。読み手は迷わないので形 C から外す。
- ファイルの題を追記節と取り違える形。題に「更新」を含む文書のリンクを全部拾ってしまう。
  先頭の見出し（＝題）を除き、追記を名乗る語に絞る。
- 置き換え**た**側を置き換え**られた**側と取り違える形。「…を置き換える」の節を先に落として
  から取り下げの語を見る。落とさずに書くと、現役の側が候補に混ざる。"
    )
}

/// A regular expression whose `\s` is the whitespace of Python (shared by the children).
fn re(pattern: &str) -> Regex {
    Regex::new(&pattern.replace(r"\s", pytext::SPACE)).unwrap()
}

/// One line of the ledger.
#[derive(Clone)]
pub struct Entry {
    pub id: String,
    pub src: String,
    pub line: String,
    pub target: String,
    pub anchor: String,
    pub text: String,
}

/// Reads the ledger (`text` contains no tab, but the remainder is joined just in case).
fn read_ledger(text: &str) -> Vec<Entry> {
    pytext::strip(text)
        .split('\n')
        .skip(1)
        .filter_map(|line| {
            let parts: Vec<&str> = line.split('\t').collect();
            (parts.len() >= 8).then(|| Entry {
                id: parts[0].to_string(),
                src: parts[2].to_string(),
                line: parts[3].to_string(),
                target: parts[4].to_string(),
                anchor: parts[5].to_string(),
                text: parts[7..].join("\t"),
            })
        })
        .collect()
}

/// The ledger and the root of the repository that are named by the arguments (flags are skipped; the root is `.` when it
/// is not given). Err is the text of the usage.
fn request(args: &[String]) -> Result<(&str, &str), String> {
    let mut given = args.iter().filter(|arg| !arg.starts_with('-'));
    let Some(ledger) = given.next() else {
        return Err(msg!(
            "link_sweep.usage",
            "使い方: harness link-sweep <台帳.tsv> [リポジトリのルート]"
        ));
    };
    Ok((ledger, given.next().map_or(".", String::as_str)))
}

/// Reads the ledger file. Err is the text of the failure.
fn read_rows(ledger: &str) -> Result<Vec<Entry>, String> {
    common::read_text(Path::new(ledger))
        .map(|body| read_ledger(&body))
        .ok_or_else(|| msg!("link_sweep.unreadable", "台帳を読めない: {ledger}", ledger = ledger))
}

/// The line that closes the report.
fn done_lines(count: usize) -> Vec<String> {
    vec![
        String::new(),
        msg!(
            "link_sweep.done",
            "台帳 {count} 本。機械で判定できるのはここまで。",
            count = count
        ),
    ]
}

fn print_lines(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

fn fail(text: &str) -> i32 {
    eprintln!("{text}");
    1
}

/// Prints the report in the order of the stages: forms A to C (judgments), form D, form E (sortings) and the closing
/// line. A stage prints only after the stage before it has been printed, so that a ledger whose line number is broken
/// still shows the report up to form D before the error.
pub fn main(args: &[String]) -> i32 {
    let (ledger, given_root) = match request(args) {
        Ok(found) => found,
        Err(text) => {
            eprintln!("{text}");
            return 2;
        }
    };
    let root = common::resolve(Path::new(given_root));
    let rows = match read_rows(ledger) {
        Ok(found) => found,
        Err(text) => return fail(&text),
    };
    print_lines(&judgment::judgment_report(&rows));
    let (by_adr, no_status) = candidates::form_d(&rows, &root);
    print_lines(&candidates::form_d_lines(by_adr, no_status));
    match candidates::form_e_report(&rows, &root) {
        Ok(lines) => print_lines(&lines),
        Err(text) => return fail(&text),
    }
    print_lines(&done_lines(rows.len()));
    0
}

/// A row of the ledger for the tests (the target and the text are fixed). Shared by the tests of the children.
#[cfg(test)]
fn entry(id: &str, src: &str, line: &str) -> Entry {
    Entry {
        id: id.to_string(),
        src: src.to_string(),
        line: line.to_string(),
        target: "docs/a.md".to_string(),
        anchor: String::new(),
        text: "t".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn request_skips_the_flags_and_defaults_the_root_to_the_current_directory() {
        assert_eq!(request(&args(&["--x", "l.tsv"])), Ok(("l.tsv", ".")));
        assert_eq!(request(&args(&["l.tsv", "-y", "r"])), Ok(("l.tsv", "r")));
    }

    #[test]
    fn request_without_a_ledger_returns_the_usage() {
        assert_eq!(
            request(&args(&["--help"])),
            Err("使い方: harness link-sweep <台帳.tsv> [リポジトリのルート]".to_string())
        );
        assert!(request(&[]).is_err());
    }

    #[test]
    fn read_rows_fails_only_when_the_file_cannot_be_read() {
        let dir = std::env::temp_dir().join(format!("link-sweep-read-rows-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.tsv");
        std::fs::write(
            &path,
            "id\tdepth\tsrc\tline\ttarget\tanchor\tnth\ttext\nL1\t0\ta.md\t3\tb.md\t\t1\tx\n",
        )
        .unwrap();
        let rows = read_rows(path.to_str().unwrap()).unwrap();
        assert_eq!((rows.len(), rows[0].id.as_str(), rows[0].line.as_str()), (1, "L1", "3"));
        let missing = dir.join("none.tsv");
        assert!(
            read_rows(missing.to_str().unwrap())
                .err()
                .unwrap()
                .starts_with("台帳を読めない: ")
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn done_lines_show_the_number_of_rows_after_a_blank_line() {
        assert_eq!(done_lines(18), vec!["", "台帳 18 本。機械で判定できるのはここまで。"]);
    }
}
