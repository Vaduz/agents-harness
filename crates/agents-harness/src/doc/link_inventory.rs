//! Traverses the `.md` links breadth-first from the table of contents as the root and writes a ledger with one line per
//! link as TSV (`harness link-inventory`. → src/agents_harness/skills/doc-link-audit/SKILL.md#文書間リンクの意味監査).
//!
//! The default of the root is the working directory at run time (not the root of the config). Unlike the check of the
//! existence of references, the way of picking up links also looks inside fences and inline code (the ledger is a full
//! survey).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::common;
use crate::msg;
use crate::pytext;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "link_inventory.help",
        "AGENTS.md から `.md` のリンクをたどり、リンク 1 本を 1 行にした一覧を TSV で書き出す。文書間リンクの意味監査に使う。

    harness link-inventory <出力先.tsv> [リポジトリのルート]

読むもの:
- AGENTS.md から、リンク先の `.md` を幅優先でたどる。ルートを省略すると、実行した作業ディレクトリ。
- コードブロックとインラインコードの中のリンクも 1 行にする（`harness docs` はそこを見ない）。`http`・`mailto` のリンクと、`#` で始まるリンク（同じファイルの見出しへのリンク）は含めない。
- このコマンドは一覧を作るだけで、判定はしない。

出力:
- 列は `id`・`depth`・`src`・`line`・`target`・`anchor`・`nth`・`text`。`depth` は AGENTS.md からの距離、`text` はリンクの表示文字列で、連続する空白は 1 つにする。
- `nth` は、同じファイルの中で、同じ `target`・`anchor`・`text` の組み合わせが何番目かを示す。
- `id` は並び順で付けるので、作り直すと変わる。`line` も編集でずれる。行を識別するには `src`・`target`・`anchor`・`text`・`nth` を使う。
- 件数の要約は標準エラー出力に出す。

終了コード:
    0  書き出した
    1  ルートに AGENTS.md が無いか、出力先に書けない
    2  出力先の指定が無い、知らないフラグ、余分な引数

詳しくは {ref:src/agents_harness/skills/doc-link-audit/SKILL.md#文書間リンクの意味監査} を参照。"
    )
}

/// Everything in the shape of a link. Fences and inline code are not excluded.
static LINK_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)\s\x1c-\x1f]+)\)").unwrap());
static SKIP_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(https?:|mailto:)").unwrap());
static SPACES_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!("{}+", pytext::SPACE)).unwrap());
/// The root. The traversal starts here.
const ROOT_DOC: &str = "AGENTS.md";

/// One link.
#[derive(Clone)]
pub struct Link {
    pub src: String,
    pub line: usize,
    pub text: String,
    pub target: String,
    pub anchor: String,
    pub md: bool,
    pub exists: bool,
}

/// A string made by joining `root` and `path` with `/` of pathlib and folding `..` lexically (symlinks are not
/// followed).
fn joined(root: &Path, rel: &str) -> PathBuf {
    root.join(rel)
}

/// Takes the links from one file. None if it cannot be read (it is removed from what is traversed).
pub fn scan(root: &Path, rel: &str) -> Option<Vec<Link>> {
    let source = common::read_text(&joined(root, rel))?;
    let base = common::pure(&joined(root, rel))
        .parent()
        .map_or_default(Path::to_path_buf);
    let root_text = root.to_string_lossy().into_owned();
    let mut out = Vec::new();
    for (index, line) in source.split('\n').enumerate() {
        for found in LINK_RE.captures_iter(line) {
            let (text, raw) = (&found[1], &found[2]);
            if SKIP_RE.is_match(raw) || raw.starts_with('#') {
                continue;
            }
            let (path, anchor) = raw.split_once('#').unwrap_or((raw, ""));
            let target_abs = crate::pypath::normpath(&common::pure(&base.join(path)).to_string_lossy());
            let target = match Path::new(&target_abs).strip_prefix(&root_text) {
                Ok(relative) if relative.as_os_str().is_empty() => ".".to_string(),
                Ok(relative) => relative.to_string_lossy().into_owned(),
                Err(_) => target_abs.clone(),
            };
            out.push(Link {
                src: rel.to_string(),
                line: index + 1,
                text: text.to_string(),
                md: target.ends_with(".md"),
                exists: root.join(&target).exists(),
                target,
                anchor: anchor.to_string(),
            });
        }
    }
    Some(out)
}

/// Traverses breadth-first from the root. Returns (the files and links in the order traversed, file → depth). Only
/// `.md` is traversed.
/// The files in the order traversed, and the links of each file.
pub type Seen = Vec<(String, Vec<Link>)>;

pub fn walk(root: &Path) -> (Seen, HashMap<String, i64>) {
    let mut seen: Vec<(String, Vec<Link>)> = Vec::new();
    let mut depth: HashMap<String, i64> = HashMap::from([(ROOT_DOC.to_string(), 0)]);
    let mut queue: VecDeque<String> = VecDeque::from([ROOT_DOC.to_string()]);
    while let Some(rel) = queue.pop_front() {
        if seen.iter().any(|(name, _)| *name == rel) {
            continue;
        }
        let Some(links) = scan(root, &rel) else {
            continue;
        };
        let targets: Vec<String> = links
            .iter()
            .filter(|Link { md, .. }| *md)
            .map(|link| link.target.clone())
            .collect();
        seen.push((rel.clone(), links));
        for target in targets {
            if !depth.contains_key(&target) {
                let next = depth.get(&rel).copied().unwrap_or(-1) + 1;
                depth.insert(target.clone(), next);
            }
            if !seen.iter().any(|(name, _)| *name == target) {
                queue.push_back(target);
            }
        }
    }
    (seen, depth)
}

/// One line of the ledger.
pub struct Row {
    pub id: String,
    pub depth: i64,
    pub nth: usize,
    pub link: Link,
}

/// Builds the lines of the ledger. `nth` is counted per file, and `id` is assigned in the order of depth → referrer
/// (case-insensitive) → referrer → line.
pub fn rows_of(seen: &[(String, Vec<Link>)], depth: &HashMap<String, i64>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (rel, links) in seen {
        let mut nth: HashMap<(String, String, String), usize> = HashMap::new();
        for link in links {
            let count = nth
                .entry((link.target.clone(), link.anchor.clone(), link.text.clone()))
                .or_insert(0);
            *count += 1;
            rows.push(Row {
                id: String::new(),
                depth: depth.get(rel).copied().unwrap_or(-1),
                nth: *count,
                link: link.clone(),
            });
        }
    }
    rows.sort_by(|a, b| {
        (a.depth, a.link.src.to_lowercase(), &a.link.src, a.link.line).cmp(&(
            b.depth,
            b.link.src.to_lowercase(),
            &b.link.src,
            b.link.line,
        ))
    });
    for (index, row) in rows.iter_mut().enumerate() {
        row.id = format!("L{:04}", index + 1);
    }
    rows
}

/// The path of the output and the root of the repository that are named by the arguments (flags are skipped; the root is
/// `.` when it is not given). Err is the text of the usage.
fn request(args: &[String]) -> Result<(&str, &str), String> {
    let mut given = args.iter().filter(|arg| !arg.starts_with('-'));
    let Some(out_path) = given.next() else {
        return Err(msg!(
            "link_inventory.usage",
            "使い方: harness link-inventory <出力先.tsv> [リポジトリのルート]"
        ));
    };
    Ok((out_path, given.next().map_or(".", String::as_str)))
}

/// The root of the repository, if the table of contents is in it. Err is the text of the failure.
fn find_root(given: &str) -> Result<PathBuf, String> {
    let root = common::resolve(Path::new(given));
    if root.join(ROOT_DOC).is_file() {
        Ok(root)
    } else {
        Err(msg!(
            "link_inventory.no_root_doc",
            "{doc} が {root} に無い。リポジトリのルートで実行する。",
            doc = ROOT_DOC,
            root = root.display()
        ))
    }
}

/// The lines of the TSV: the header, and then a line for each row of the ledger (the spaces in the text are folded
/// into one).
fn tsv_lines(rows: &[Row]) -> Vec<String> {
    let mut lines = vec!["id\tdepth\tsrc\tline\ttarget\tanchor\tnth\ttext".to_string()];
    for row in rows {
        lines.push(
            [
                row.id.clone(),
                row.depth.to_string(),
                row.link.src.clone(),
                row.link.line.to_string(),
                row.link.target.clone(),
                row.link.anchor.clone(),
                row.nth.to_string(),
                SPACES_RE.replace_all(&row.link.text, " ").into_owned(),
            ]
            .join("\t"),
        );
    }
    lines
}

/// Writes the lines of the TSV. Err is the text of the failure.
fn write_tsv(out_path: &str, lines: &[String]) -> Result<(), String> {
    fs::write(out_path, format!("{}\n", lines.join("\n"))).map_err(|err| {
        msg!(
            "link_inventory.cannot_write",
            "{path} に書けない: {err}",
            path = out_path,
            err = err
        )
    })
}

/// The lines of the summary: the counts of the links (all, with an anchor, whose destination is missing), the counts by
/// depth (ascending), and the count of the files that were reached.
fn summary_lines(rows: &[Row], reached: usize) -> Vec<String> {
    let anchored = rows.iter().filter(|row| !row.link.anchor.is_empty()).count();
    let missing = rows.iter().filter(|row| !row.link.exists).count();
    let mut by_depth: BTreeMap<i64, usize> = BTreeMap::new();
    for row in rows {
        *by_depth.entry(row.depth).or_insert(0) += 1;
    }
    let parts: Vec<String> = by_depth
        .iter()
        .map(|(depth, count)| format!("{depth}:{count}"))
        .collect();
    vec![
        msg!(
            "link_inventory.summary",
            "リンク {links} ／ アンカー付き {anchored} ／ リンク先が無い {missing}",
            links = rows.len(),
            anchored = anchored,
            missing = missing
        ),
        msg!("link_inventory.by_depth", "深さ別: {parts}", parts = parts.join(" ")),
        msg!("link_inventory.reached", "到達したファイル {count}", count = reached),
    ]
}

/// Runs the steps in this order: reading the arguments (`request`), finding the root (`find_root`), traversing and
/// building the rows (`walk`, `rows_of`), writing the TSV (`tsv_lines`, `write_tsv`), and then the summary to the
/// standard error (`summary_lines`). A failure of a step before the writing is returned with its text on the standard
/// error and the exit code 1, and nothing after it runs (the summary is not printed when the TSV cannot be written).
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("link-inventory", args) {
        return code;
    }
    // A missing output path is a usage error (exit code 2) and stops before anything is read or written.
    let (out_path, given) = match request(args) {
        Ok(found) => found,
        Err(text) => {
            eprintln!("{text}");
            return 2;
        }
    };
    let run = || -> Result<Vec<String>, String> {
        let root = find_root(given)?;
        let (seen, depth) = walk(&root);
        let rows = rows_of(&seen, &depth);
        write_tsv(out_path, &tsv_lines(&rows))?;
        Ok(summary_lines(&rows, seen.len()))
    };
    match run() {
        Ok(lines) => {
            for line in lines {
                eprintln!("{line}");
            }
            0
        }
        Err(text) => {
            eprintln!("{text}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    fn row(id: &str, depth: i64, nth: usize, anchor: &str, exists: bool, text: &str) -> Row {
        Row {
            id: id.to_string(),
            depth,
            nth,
            link: Link {
                src: "a.md".to_string(),
                line: 3,
                text: text.to_string(),
                target: "b.md".to_string(),
                anchor: anchor.to_string(),
                md: true,
                exists,
            },
        }
    }

    #[test]
    fn request_takes_the_output_and_the_root_and_skips_flags() {
        assert_eq!(request(&args(&["out.tsv"])).unwrap(), ("out.tsv", "."));
        assert_eq!(
            request(&args(&["--x", "out.tsv", "-y", "root"])).unwrap(),
            ("out.tsv", "root")
        );
    }

    #[test]
    fn request_without_an_output_is_the_usage() {
        assert!(request(&args(&[])).unwrap_err().contains("link-inventory"));
        assert!(request(&args(&["--help", "-x"])).is_err());
    }

    #[test]
    fn tsv_lines_have_the_header_and_a_line_per_row_with_folded_spaces() {
        let lines = tsv_lines(&[row("L0001", 0, 2, "sec", true, "a  b\t c")]);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "id\tdepth\tsrc\tline\ttarget\tanchor\tnth\ttext");
        assert_eq!(lines[1], "L0001\t0\ta.md\t3\tb.md\tsec\t2\ta b c");
    }

    #[test]
    fn tsv_lines_of_no_rows_are_the_header_only() {
        assert_eq!(tsv_lines(&[]).len(), 1);
    }

    #[test]
    fn summary_lines_count_the_anchored_and_the_missing_and_group_by_depth() {
        let rows = [
            row("L0001", 0, 1, "", true, "x"),
            row("L0002", 0, 1, "sec", false, "y"),
            row("L0003", 2, 1, "sec", true, "z"),
        ];
        let lines = summary_lines(&rows, 4);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains('3') && lines[0].contains('2') && lines[0].contains('1'));
        assert!(lines[1].contains("0:2 2:1"));
        assert!(lines[2].contains('4'));
    }

    #[test]
    fn summary_lines_of_no_rows_have_an_empty_depth_list() {
        let lines = summary_lines(&[], 0);
        assert_eq!(lines.len(), 3);
        assert!(!lines[1].chars().any(|c| c.is_ascii_digit()));
    }
}
