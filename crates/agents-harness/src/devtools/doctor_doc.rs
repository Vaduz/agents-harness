//! `doctor-doc`: checks that the lines of an item's section in `docs/doctor.md#項目ごとの内容と詳細` and in `docs/en/doctor.md#doctor-items` that say what each cell checks (`設定`, `実体`,
//! `動作`) are the conditions the item declares, and with `--write` writes those lines from the declarations. The source of truth
//! of a condition is its declaration (`crate::agents::doctor::conditions::decl::Decl`), the same one that gives the sentences of
//! `harness doctor -v`; the lines of the document are generated from it (→
//! docs/decisions/doctor.md#doctor-の条件は項目ごとの宣言を-1-つの元にして実行時の文と文書を作る).
//!
//! Only part of the document is generated: in the section of each item (`### <id> …`), the block that
//! starts at the first line `- 設定:` and runs over the lines `- 設定:`, `- 実体:`, `- 動作:` and the lines that are indented
//! under them. The rest of the document is written by hand and is not looked at. The sentences are rendered in each document's
//! language in this process (the declarations take the language), so a document does not depend on the language of the environment.

use crate::agents::doctor::conditions::doc_lines::{DOC_CELLS, doc_block};
use crate::agents::doctor::conditions::registry::registered;
use crate::agents::doctor::words::cell_name_in;
use crate::i18n::Lang;
use crate::msg;
use std::path::Path;

use super::first_difference::first_difference;
use super::harness_entry;

/// The description for `doctor-doc -h`.
pub fn description() -> String {
    msg!(
        "doctor_doc.help",
        "doctor の項目の文書にある条件の行が、コードの宣言と一致するかをチェックする。

    doctor-doc           一致をチェックする（書き換えない）
    doctor-doc --write   条件の行を、コードの宣言から書き直す

対象は docs/doctor.md と docs/en/doctor.md:
- 各項目の節の「設定」「実体」「動作」の行と、その下のインデントした行。項目の宣言（Decl）から生成する。
- 宣言の文は `harness doctor -v` も出力する。
- ほかの行（位置づけ・内容・状態など）は手動で書き、チェックしない。

--write は、条件の行がある節だけを書き直す。節か「- 設定:」の行が無い項目があると、その文書は書かない。

出力は、成功なら文書ごとの項目の数。食い違いは、項目の id と、最初に違う行の期待する内容と実際の内容。

終了コード:
    0  一致している。--write では書いたか、書き直す所が無い
    1  食い違いがある。文書を読めない。--write では書けなかった
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#人向けの文書のチェックと生成}。"
    )
}

const USAGE: &str = "使い方: doctor-doc [--write]";
/// The documents, in the language their generated lines are written in.
const DOCUMENTS: [(Lang, &str); 2] = [(Lang::Ja, "docs/doctor.md"), (Lang::En, "docs/en/doctor.md")];

/// The starts of the lines that head the generated block, one for each cell, in order.
fn heads(lang: Lang) -> [String; 3] {
    DOC_CELLS.map(|cell| format!("- {}:", cell_name_in(lang, cell)))
}

/// The generated block in `lines`: the range that starts at the first line headed by the first cell and goes on while a
/// line is headed by a cell or is indented. The one rule for which lines are generated: `doctor-doc` replaces these
/// lines, and the hashes of `translations` leave them out.
fn block_in<S: AsRef<str>>(lines: &[S], lang: Lang) -> Option<(usize, usize)> {
    let heads = heads(lang);
    let start = lines.iter().position(|line| line.as_ref().starts_with(&heads[0]))?;
    let stop = lines[start..]
        .iter()
        .position(|line| {
            let line = line.as_ref();
            !(heads.iter().any(|head| line.starts_with(head)) || line.starts_with("  "))
        })
        .map_or(lines.len(), |at| start + at);
    Some((start, stop))
}

/// The body of a section without its generated block.
pub(super) fn without_condition_lines(lang: Lang, body: &str) -> String {
    let mut lines: Vec<&str> = body.split('\n').collect();
    if let Some((start, stop)) = block_in(&lines, lang) {
        lines.drain(start..stop);
    }
    lines.join("\n")
}

/// The generated block of an item's section, as a range in `lines`. `Err` says why there is no block.
fn block_range(lines: &[String], item: &str, lang: Lang) -> Result<(usize, usize), String> {
    let heading = |line: &String| *line == format!("### {item}") || line.starts_with(&format!("### {item} "));
    let Some(from) = lines.iter().position(heading) else {
        return Err(format!(
            "{item} の節（`### {item} …`）が無い（先にその節を手動で追加する）"
        ));
    };
    let end = lines[from + 1..]
        .iter()
        .position(|line| line.starts_with('#'))
        .map_or(lines.len(), |at| from + 1 + at);
    let Some((start, stop)) = block_in(&lines[from + 1..end], lang) else {
        return Err(format!(
            "{item} の節に `{}` の行が無い（先にその行を手動で追加する）",
            heads(lang)[0]
        ));
    };
    Ok((from + 1 + start, from + 1 + stop))
}

/// What the generated blocks should be: each item and the lines of its block, in the order of the registry.
fn expected(lang: Lang) -> Vec<(String, Vec<String>)> {
    registered()
        .into_iter()
        .map(|(item, _)| (item.to_string(), doc_block(item, lang).unwrap_or_default()))
        .collect()
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// The document with each block replaced by the expected lines. `Err` for the first section that has no block to replace.
fn written(text: &str, expected: &[(String, Vec<String>)], lang: Lang) -> Result<String, String> {
    let mut lines = lines_of(text);
    for (item, block) in expected {
        let (start, stop) = block_range(&lines, item, lang)?;
        lines.splice(start..stop, block.iter().cloned());
    }
    let mut out = lines.join("\n");
    out.push('\n');
    Ok(out)
}

/// The problems of the document against the declarations, as text, one for each item whose block is not what is generated.
/// Empty when every block is.
fn problems(output: &str, text: &str, expected: &[(String, Vec<String>)], lang: Lang) -> Vec<String> {
    let lines = lines_of(text);
    let mut found = Vec::new();
    for (item, block) in expected {
        let (start, stop) = match block_range(&lines, item, lang) {
            Ok(range) => range,
            Err(why) => {
                found.push(format!("{output}: {why}"));
                continue;
            }
        };
        let actual = &lines[start..stop];
        if let Some(differs) = first_difference(block, actual) {
            found.push(format!(
                "{output}: {item} の節の {n} 行目で、宣言から生成した行と違う（期待 {want} 行・実際 {got} 行）\n{shown}",
                n = start + differs.at + 1,
                want = block.len(),
                got = actual.len(),
                shown = differs.shown,
            ));
        }
    }
    found
}

pub fn main(args: &[String]) -> i32 {
    let (write, root) = match harness_entry(args, super::parse_write, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let mut failed = false;
    for (lang, output) in DOCUMENTS {
        failed |= !if write {
            rewrite(root, lang, output)
        } else {
            verify(root, lang, output)
        };
    }
    if failed && !write {
        eprintln!(
            "直すには: doctor-doc --write（条件の行を宣言から書き直す）。文書か、項目の節か、その「- 設定:」の行が無いときは、先に手動で追加する"
        );
    }
    i32::from(failed)
}

fn read(root: &Path, output: &str) -> Option<String> {
    let text = std::fs::read_to_string(root.join(output)).ok();
    if text.is_none() {
        eprintln!("{output}: 文書が無い");
    }
    text
}

/// Writes the generated blocks of one document. False when it could not.
fn rewrite(root: &Path, lang: Lang, output: &str) -> bool {
    let Some(text) = read(root, output) else {
        return false;
    };
    let expected = expected(lang);
    let rewritten = match written(&text, &expected, lang) {
        Ok(rewritten) => rewritten,
        Err(why) => {
            eprintln!("doctor-doc: {output}: {why}");
            return false;
        }
    };
    if rewritten == text {
        println!(
            "{output}: 書き直す箇所は無い（{} 項目すべてが宣言と一致）",
            expected.len()
        );
    } else if let Err(why) = std::fs::write(root.join(output), rewritten) {
        eprintln!("doctor-doc: {output} に書けない: {why}");
        return false;
    } else {
        println!("{output}: 宣言から書き直した（{} 項目）", expected.len());
    }
    true
}

/// Compares the generated blocks of one document with the declarations. False when they differ.
fn verify(root: &Path, lang: Lang, output: &str) -> bool {
    let Some(text) = read(root, output) else {
        return false;
    };
    let expected = expected(lang);
    let found = problems(output, &text, &expected, lang);
    if found.is_empty() {
        println!("{output}: {} 項目の条件の行が宣言と一致", expected.len());
    }
    for problem in &found {
        eprintln!("{problem}");
    }
    found.is_empty()
}

/// The decision table of the block, the replacement and the comparison (the cases that start the subcommand are in
/// tests/doctor_doc.rs).
#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn block(tag: &str) -> Vec<String> {
        vec![
            "- 設定:".to_string(),
            format!("  - `a` — {tag}"),
            "- 実体: 条件を持たない（確認しない観点）".to_string(),
            "- 動作: 条件を持たない（確認しない観点）".to_string(),
        ]
    }

    fn document(blocks: &[(&str, &str)]) -> String {
        let mut text = String::from("# 項目\n");
        for (item, tag) in blocks {
            let _ = write!(text, "\n### {item} 名前\n\n- 内容: 手書き\n");
            text.push_str(&block(tag).join("\n"));
            text.push_str("\n- 状態: 手書き\n");
        }
        text
    }

    fn want(items: &[&str], tag: &str) -> Vec<(String, Vec<String>)> {
        items.iter().map(|item| (item.to_string(), block(tag))).collect()
    }

    // The block of a section starts at the first `- 設定:` and takes the 3 heads and the indented lines; the line before it
    // (`内容`) and after it (`状態`) are not in it. Failing examples: a section that is not there, and a section with no `- 設定:`.
    #[test]
    fn the_block_is_the_three_heads_with_their_indented_lines() {
        let lines = lines_of(&document(&[("T01", "x")]));
        let (start, stop) = block_range(&lines, "T01", Lang::Ja).unwrap();
        assert_eq!(lines[start], "- 設定:");
        assert_eq!(lines[stop], "- 状態: 手書き");
        assert_eq!(stop - start, 4);
        assert!(block_range(&lines, "T02", Lang::Ja).unwrap_err().contains("T02 の節"));
        let bare = lines_of("### T01 名前\n\n- 内容: 手書き\n");
        assert!(
            block_range(&bare, "T01", Lang::Ja)
                .unwrap_err()
                .contains("手動で追加する）")
        );
        // An id that only starts with the same letters is another section.
        let longer = lines_of("### T010 名前\n\n- 設定:\n");
        assert!(block_range(&longer, "T01", Lang::Ja).is_err());
    }

    // The comparison: a document whose blocks are the expected lines passes; one changed character in a condition, a line
    // that is missing, a line that is added, and a block that is not there each fail naming the item and the line. The item
    // whose block is right does not fail because another is wrong.
    #[test]
    fn a_changed_block_fails_naming_the_item_and_the_line() {
        let expected = want(&["T01", "T02"], "x");
        let good = document(&[("T01", "x"), ("T02", "x")]);
        assert!(problems("d", &good, &expected, Lang::Ja).is_empty());
        let changed = document(&[("T01", "x"), ("T02", "y")]);
        let found = problems("d", &changed, &expected, Lang::Ja);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].contains("T02 の節") && found[0].contains('y'), "{found:?}");
        let fewer = good.replacen("  - `a` — x\n", "", 1);
        assert!(problems("d", &fewer, &expected, Lang::Ja)[0].contains("T01 の節"));
        let more = good.replacen("  - `a` — x\n", "  - `a` — x\n  - `b` — z\n", 1);
        assert!(problems("d", &more, &expected, Lang::Ja)[0].contains("`b` — z"));
        let without = document(&[("T01", "x")]);
        assert!(problems("d", &without, &expected, Lang::Ja)[0].contains("T02 の節"));
    }

    // The replacement: it makes the document that passes, leaves every other line as it was (the hand-written lines, and the
    // section of an item that is not expected), and a second replacement changes nothing. Failing example: a document with a
    // section that has no block is refused, not guessed at.
    #[test]
    fn the_replacement_fixes_the_blocks_and_keeps_the_rest() {
        let expected = want(&["T01"], "x");
        let stale = format!(
            "{}\n### C01 名前\n\n- 設定: 手書き\n  - 手書き\n",
            document(&[("T01", "old")])
        );
        let fixed = written(&stale, &expected, Lang::Ja).unwrap();
        assert!(problems("d", &fixed, &expected, Lang::Ja).is_empty());
        assert!(fixed.contains("- 内容: 手書き") && fixed.contains("- 状態: 手書き"));
        assert!(fixed.contains("### C01 名前\n\n- 設定: 手書き\n  - 手書き\n"));
        assert_eq!(written(&fixed, &expected, Lang::Ja).unwrap(), fixed);
        assert!(written("### T01 名前\n", &expected, Lang::Ja).is_err());
    }
}
