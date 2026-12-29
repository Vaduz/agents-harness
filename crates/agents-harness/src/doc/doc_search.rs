//! Finds the sections of the tracked documents that match a query, the best first (`harness doc-search`. →
//! docs/decisions/search.md#文書の検索は下位コマンド-doc-search-にする).
//!
//! Nothing is stored: the documents are read and ranked at every run. This module reads the arguments and the files and
//! prints; what changes together is in the children: `sections` (the unit), `tokens` (the terms) and `rank` (the order
//! and the shown line), `choose` (the way of splitting the clone chose, and what is used when it cannot be).

mod choose;
mod morphemes;
mod rank;
mod sections;
mod tokens;

use std::collections::BTreeSet;
use std::fs;
use std::num::NonZero;
use std::path::Path;
use std::thread;

use self::tokens::Splitter;
use super::common;
use crate::pyjson::{self, value::Json};
use crate::{config, languages, msg};

/// The threads of the morphological analysis: the number of malloc arenas of the executable (`crate::malloc`). With more
/// threads than arenas they wait for each other's lock, and the search gets slower than on one thread (→
/// docs/decisions/search.md#形態素解析の-thread-は-malloc-の-arena-の数にする).
const ANALYSIS_THREADS: usize = 2;
/// The number of sections printed when `--limit` is not given.
const DEFAULT_LIMIT: usize = 10;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "doc_search.help",
        "追跡している文書の節のうち、クエリの語を含むものを、順位の高い順に出力する。過去の決定や規則を、言い回しを知らずに検索するときに使う。

    harness doc-search <語>...                      対象の全部から検索する
    harness doc-search --path docs/decisions <語>... そのファイルかディレクトリの節だけを出力する（複数回指定できる）
    harness doc-search --limit 3 <語>...            出力する件数（既定は 10）
    harness doc-search --json <語>...               結果を JSON で出力する
    harness doc-search -- <語>...                   `-` で始まる語を検索する（`--` より後ろは全部が語）

検索するもの:
- 対象は、追跡している .md の全部（ワーキングツリーの内容を読む。symlink は除く）。配布した文書と ADR も、追跡していれば含む。
- 設定の `[docs] search_exclude` の接頭辞で始まるものは除く（既定は tmp/）。
- 節は、見出し（深さは問わない）から次の見出しの前まで。
- 語は、英字・数字と `_` の連続を 1 語とし、小文字にする（ラテン文字やキリル文字のように、語の間を空白で区切る文字）。そのほかの文字（かな・漢字・ハングル・タイ文字などと記号）は、隣り合う 2 文字ずつにする。かな・漢字などは 1 文字では検索できない。
- 順位は BM25 で決める。`--path` を付けても、統計は対象の全部から取る。
- インデックスは作って保存しない。実行のたびに読む。文書の本文はマシンの外へ送らない。
- 設定 `[docs] search_tokenizer = \"sudachi\"` の clone では、2 文字ずつの代わりに、Sudachi の形態素解析で内容語に分ける。辞書は doc-search では取得せず、`harness install` とセッション開始時のフックがインストールする。辞書が無いか読めなければ、その旨を標準エラー出力に出して、2 文字ずつで検索する。

出力:
- 1 件につき `パス:開始行-終了行  見出し` と、クエリの語が最も多い 1 行。本文は出力しないので、続きは出力された行の範囲を読む。
- --json は、path・start・end・heading・line の配列。

終了コード:
    0  検索した（該当が無いときも）
    1  追跡ファイルを一覧できないか、`--path` の下に対象の文書が無い
    2  使い方の誤り"
    )
}

/// What the arguments ask for.
#[derive(Debug, PartialEq)]
struct Asked {
    query: String,
    paths: Vec<String>,
    limit: usize,
    json: bool,
}

/// Reads the arguments. What follows `--` is query words whatever it starts with. The error is the line of the usage
/// error.
fn read_arguments(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked {
        query: String::new(),
        paths: Vec::new(),
        limit: DEFAULT_LIMIT,
        json: false,
    };
    let mut words: Vec<&str> = Vec::new();
    let mut rest = args.iter().map(String::as_str);
    while let Some(arg) = rest.next() {
        match arg {
            "--" => words.extend(rest.by_ref()),
            "--json" => asked.json = true,
            "--path" => asked.paths.push(under_root(value_of(arg, rest.next())?)),
            "--limit" => {
                let value = value_of(arg, rest.next())?;
                asked.limit = value.parse().ok().filter(|&limit| limit > 0).ok_or_else(|| {
                    msg!(
                        "doc_search.bad_limit",
                        "--limit には 1 以上の整数を指定する: {value}",
                        value = value
                    )
                })?;
            }
            word => words.push(word),
        }
    }
    asked.query = words.join(" ");
    Ok(asked)
}

/// The terms of the query. A query without a term is a usage error.
fn query_terms(query: &str, splitter: &Splitter) -> Result<BTreeSet<String>, String> {
    let terms: BTreeSet<String> = splitter.terms(query).into_iter().collect();
    if terms.is_empty() {
        return Err(msg!(
            "doc_search.no_query",
            "検索できる語が無い（かな・漢字などは 1 文字では検索できない。Sudachi では助詞だけでも検索できない）。使い方: harness doc-search -h"
        ));
    }
    Ok(terms)
}

/// The value that follows a flag.
fn value_of<'a>(flag: &str, value: Option<&'a str>) -> Result<&'a str, String> {
    value.ok_or_else(|| msg!("doc_search.no_value", "{flag} の値が無い", flag = flag))
}

/// A `--path` as it is compared: without a leading `./` and a trailing `/`. `.` is the root (empty).
fn under_root(path: &str) -> String {
    let path = path.strip_prefix("./").unwrap_or(path).trim_end_matches('/');
    if path == "." { String::new() } else { path.to_string() }
}

/// Whether `file` is `path` or is under the directory `path`.
fn is_under(file: &str, path: &str) -> bool {
    path.is_empty()
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The documents to search, as (path, content): the tracked .md files that are not excluded, are not symlinks and can be
/// read.
fn documents(root: &Path, names: Vec<String>, excluded: &[String]) -> Vec<(String, String)> {
    names
        .into_iter()
        .filter(|name| !excluded.iter().any(|prefix| name.starts_with(prefix.as_str())))
        .filter_map(|name| {
            let file = root.join(&name);
            if fs::symlink_metadata(&file).ok()?.is_symlink() {
                return None;
            }
            Some((name, common::read_text(&file)?))
        })
        .collect()
}

/// One section that matched.
#[derive(Debug, PartialEq)]
struct Hit {
    path: String,
    start: usize,
    end: usize,
    heading: String,
    line: String,
}

/// The best `limit` sections of the documents. The statistics of the ranking are of all of them; `paths` only narrows
/// what is returned.
fn search(documents: &[(String, String)], query: &BTreeSet<String>, asked: &Asked, splitter: &Splitter) -> Vec<Hit> {
    let found: Vec<(&str, sections::Section)> = documents
        .iter()
        .flat_map(|(path, text)| {
            sections::split(text)
                .into_iter()
                .map(move |section| (path.as_str(), section))
        })
        .collect();
    let counted = count_all(&found, query, splitter);
    rank::rank(query, &counted)
        .into_iter()
        .map(|(index, _)| &found[index])
        .filter(|(path, _)| asked.paths.is_empty() || asked.paths.iter().any(|under| is_under(path, under)))
        .take(asked.limit)
        .map(|(path, section)| Hit {
            path: (*path).to_string(),
            start: section.start,
            end: section.end,
            heading: section.heading.to_string(),
            line: rank::shown_line(query, section.body(), splitter),
        })
        .collect()
}

/// `rank::count` of every section, in order. The morphological analysis of a large set of documents takes more than a
/// second on one thread, so it uses `ANALYSIS_THREADS`; the pairs are faster on one.
fn count_all(found: &[(&str, sections::Section)], query: &BTreeSet<String>, splitter: &Splitter) -> Vec<rank::Counted> {
    let threads = match splitter {
        Splitter::Pairs => 1,
        Splitter::Morphemes(_) => thread::available_parallelism()
            .map_or(1, NonZero::get)
            .min(ANALYSIS_THREADS),
    };
    let size = found.len().div_ceil(threads).max(1);
    let count = |part: &[(&str, sections::Section)]| -> Vec<rank::Counted> {
        part.iter()
            .map(|(_, section)| rank::count(query, &section.lines, splitter))
            .collect()
    };
    thread::scope(|scope| {
        let parts: Vec<_> = found
            .chunks(size)
            .map(|part| scope.spawn(move || count(part)))
            .collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    })
}

/// The output of `--json`.
fn as_json(hits: &[Hit]) -> String {
    let rows = Json::Array(
        hits.iter()
            .map(|hit| {
                Json::object(vec![
                    ("path", Json::str(&hit.path)),
                    ("start", Json::Int(hit.start as i64)),
                    ("end", Json::Int(hit.end as i64)),
                    ("heading", Json::str(&hit.heading)),
                    ("line", Json::str(&hit.line)),
                ])
            })
            .collect(),
    );
    pyjson::dump::dumps_with(&rows, Some(2), false)
}

/// The output for people and agents: 2 lines a section.
fn as_text(hits: &[Hit]) -> String {
    if hits.is_empty() {
        return msg!("doc_search.none", "該当する節は無い");
    }
    let rows: Vec<String> = hits
        .iter()
        .map(|hit| {
            let heading = if hit.heading.is_empty() {
                msg!("doc_search.preamble", "（見出しの前）")
            } else {
                hit.heading.clone()
            };
            let head = format!("{}:{}-{}  {heading}", hit.path, hit.start, hit.end);
            if hit.line.is_empty() {
                head
            } else {
                format!("{head}\n    {}", hit.line)
            }
        })
        .collect();
    rows.join("\n")
}

/// The tracked .md files, or the line that says why they cannot be listed.
fn tracked(root: &Path) -> Result<Vec<String>, String> {
    match languages::split_tracked_outcome(root, &["*.md"], common::TRACKED_TIMEOUT) {
        languages::Listing::Names(readable, unreadable) => {
            if !unreadable.is_empty() {
                eprintln!(
                    "{}",
                    msg!(
                        "doc_search.unreadable",
                        "名前が UTF-8 でないファイル {count} 件は対象にしない",
                        count = unreadable.len()
                    )
                );
            }
            Ok(readable)
        }
        languages::Listing::TimedOut | languages::Listing::Failed => Err(msg!(
            "doc_search.not_listed",
            "追跡ファイルを一覧できない（git のリポジトリの中で実行する）: {root}",
            root = root.display()
        )),
    }
}

/// Searches and prints. The error is the line of a run that could not search.
fn run(root: &Path, query: &BTreeSet<String>, asked: &Asked, splitter: &Splitter) -> Result<(), String> {
    let excluded = config::typed::texts(&common::settings(), "SEARCH_EXCLUDE");
    let documents = documents(root, tracked(root)?, &excluded);
    if let Some(path) = asked
        .paths
        .iter()
        .find(|path| !documents.iter().any(|(file, _)| is_under(file, path)))
    {
        return Err(msg!(
            "doc_search.nothing_under",
            "対象の文書が無い（パスはリポジトリのルートからの相対で書く）: {path}",
            path = path
        ));
    }
    let hits = search(&documents, query, asked, splitter);
    println!("{}", if asked.json { as_json(&hits) } else { as_text(&hits) });
    Ok(())
}

pub fn main(args: &[String]) -> i32 {
    // The words after `--` may start with `-`, so only what comes before it is checked for unknown flags.
    let flags = args.split(|arg| arg == "--").next().unwrap_or(args);
    if let Some(code) = crate::args::refuse_unknown_flag("doc-search", flags) {
        return code;
    }
    let asked = match read_arguments(args) {
        Ok(asked) => asked,
        Err(line) => {
            eprintln!("{line}");
            return 2;
        }
    };
    let (splitter, note) = choose::splitter(common::root());
    if let Some(note) = note {
        eprintln!("{note}");
    }
    let query = match query_terms(&asked.query, &splitter) {
        Ok(query) => query,
        Err(line) => {
            eprintln!("{line}");
            return 2;
        }
    };
    match run(common::root(), &query, &asked, &splitter) {
        Ok(()) => 0,
        Err(line) => {
            eprintln!("{line}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ANALYSIS_THREADS, Asked, DEFAULT_LIMIT, Hit, Splitter, as_text, description, is_under, query_terms,
        read_arguments, under_root,
    };
    use crate::config::{defaults, typed};

    fn args(words: &[&str]) -> Vec<String> {
        words.iter().map(ToString::to_string).collect()
    }

    fn search(documents: &[(String, String)], asked: &Asked) -> Vec<Hit> {
        let query = query_terms(&asked.query, &Splitter::Pairs).expect("there are words");
        super::search(documents, &query, asked, &Splitter::Pairs)
    }

    fn asked(query: &str, paths: &[&str], limit: usize) -> Asked {
        Asked {
            query: query.to_string(),
            paths: args(paths),
            limit,
            json: false,
        }
    }

    // The help writes the two defaults as text, in either language.
    #[test]
    fn the_help_states_the_defaults_of_the_code() {
        let help = description();
        let says =
            |value: &str| help.contains(&format!("既定は {value}）")) || help.contains(&format!("{value} by default"));
        assert!(says(&DEFAULT_LIMIT.to_string()), "{help}");
        let docs = defaults::defaults("docs");
        let excluded = typed::list_strings(defaults::find(&docs, "SEARCH_EXCLUDE").expect("default value"));
        assert!(says(&excluded.join("・")), "{help}");
        // Failing example: another value is not what the help says.
        assert!(!says("11"), "{help}");
    }

    #[test]
    fn the_arguments_are_words_paths_limit_and_json() {
        let read = read_arguments(&args(&["disk", "--path", "./docs/", "--limit", "3", "full"]));
        assert_eq!(read, Ok(asked("disk full", &["docs"], 3)));
        // What follows `--` is words even if it looks like a flag.
        let read = read_arguments(&args(&["--json", "--", "--limit", "x"])).expect("readable");
        assert_eq!((read.query.as_str(), read.json, read.limit), ("--limit x", true, 10));
    }

    #[test]
    fn a_bad_value_is_a_usage_error() {
        for words in [
            &["disk", "--limit", "0"][..],
            &["disk", "--limit", "x"],
            &["disk", "--limit"],
            &["disk", "--path"],
        ] {
            assert!(read_arguments(&args(words)).is_err(), "{words:?}");
        }
        // Passing example: the smallest limit.
        assert!(read_arguments(&args(&["鍵盤", "--limit", "1"])).is_ok());
    }

    #[test]
    fn a_query_without_a_term_is_a_usage_error() {
        for query in ["", "鍵", " - "] {
            assert!(query_terms(query, &Splitter::Pairs).is_err(), "{query:?}");
        }
        assert!(query_terms("鍵盤", &Splitter::Pairs).is_ok());
    }

    #[test]
    fn the_analysis_uses_as_many_threads_as_the_executable_has_arenas() {
        assert_eq!(i32::try_from(ANALYSIS_THREADS), Ok(crate::malloc::ARENA_MAX));
    }

    #[test]
    fn a_path_covers_the_file_itself_and_what_is_under_it() {
        assert!(is_under("docs/a.md", "docs"));
        assert!(is_under("docs/a.md", "docs/a.md"));
        assert!(is_under("a.md", &under_root(".")));
        assert!(!is_under("docs-old/a.md", "docs"));
        assert!(!is_under("a.md", "docs"));
    }

    #[test]
    fn a_path_narrows_the_result_and_keeps_the_order() {
        let documents = [
            ("a.md".to_string(), "# one\ndisk disk\n".to_string()),
            ("docs/b.md".to_string(), "# two\ndisk and other words\n".to_string()),
        ];
        let names = |found: Vec<Hit>| found.into_iter().map(|hit| hit.path).collect::<Vec<_>>();
        assert_eq!(
            names(search(&documents, &asked("disk", &[], 10))),
            ["a.md", "docs/b.md"]
        );
        assert_eq!(names(search(&documents, &asked("disk", &["docs"], 10))), ["docs/b.md"]);
        assert_eq!(names(search(&documents, &asked("disk", &[], 1))), ["a.md"]);
        assert!(search(&documents, &asked("tmux", &[], 10)).is_empty());
    }

    #[test]
    fn a_hit_is_the_place_the_heading_and_one_line() {
        let documents = [("a.md".to_string(), "# 空き\nx\nディスクの空き\n\n".to_string())];
        let hits = search(&documents, &asked("ディスク", &[], 10));
        assert_eq!(as_text(&hits), "a.md:1-3  空き\n    ディスクの空き");
    }
}
