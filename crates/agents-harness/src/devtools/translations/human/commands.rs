//! The code blocks that hold what the reader types or pastes, which are the same in both languages. Only comments may
//! differ. The language of a block decides: `bash`, `sh`, `toml`, `yaml`, `yml` and `json` are compared, `text` and
//! `mermaid` show output or a diagram and are not, and any other block, one without a language included, is a mismatch,
//! so that no block is left out without being decided.

use crate::i18n::sections::Part;
use crate::markdown::{self, Step};

/// How the content of a block is read.
#[derive(Clone, Copy)]
enum Kind {
    /// Compared without blank lines, comment lines and trailing `#` comments.
    Hash,
    /// Compared without blank lines.
    Plain,
    /// Not compared.
    Shown,
}

fn kind(language: &str) -> Option<Kind> {
    match language {
        "bash" | "sh" | "toml" | "yaml" | "yml" => Some(Kind::Hash),
        "json" => Some(Kind::Plain),
        "text" | "mermaid" => Some(Kind::Shown),
        _ => None,
    }
}

/// The lines of the compared blocks of a section, each block headed by its language, and the languages that decide
/// nothing.
fn commands(body: &str) -> (Vec<String>, Vec<String>) {
    let (mut out, mut undecided) = (Vec::new(), Vec::new());
    let mut open = None;
    let mut current = Kind::Shown;
    for line in body.split('\n') {
        match markdown::advance(line, &mut open) {
            Step::Opened => {
                let info = line.trim_start().trim_start_matches(['`', '~']).trim();
                current = kind(info).unwrap_or_else(|| {
                    undecided.push(info.to_string());
                    Kind::Shown
                });
                if !matches!(current, Kind::Shown) {
                    out.push(format!("```{info}"));
                }
            }
            Step::Inside => {
                let command = match current {
                    Kind::Hash => without_comment(line.trim()).trim_end(),
                    Kind::Plain => line.trim(),
                    Kind::Shown => "",
                };
                if !command.is_empty() {
                    out.push(command.to_string());
                }
            }
            _ => {}
        }
    }
    (out, undecided)
}

/// The line up to a `#` that starts a shell comment (at the start of a word and outside quotes).
fn without_comment(line: &str) -> &str {
    let mut quote = None;
    let mut before = ' ';
    for (at, ch) in line.char_indices() {
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None if ch == '\'' || ch == '"' => quote = Some(ch),
            None if ch == '#' && before.is_whitespace() => return &line[..at],
            None => {}
        }
        before = ch;
    }
    line
}

pub(super) fn command_mismatch((original, translation): (&str, &str), ja: &Part, en: &Part) -> Vec<String> {
    let ((want, ja_undecided), (have, en_undecided)) = (commands(&ja.body), commands(&en.body));
    let mut out: Vec<String> = [(original, ja, ja_undecided), (translation, en, en_undecided)]
        .into_iter()
        .flat_map(|(at, part, languages)| {
            languages.into_iter().map(move |language| {
                format!(
                    "{at}: 節 #{} のコードブロックの言語 {language:?} では、比べるかどうかが決まらない（入力するか貼り付ける内容には bash・sh・toml・yaml・json、出力や図には text・mermaid を付ける）",
                    part.slug
                )
            })
        })
        .collect();
    if want != have {
        out.push(format!(
            "{original}: 節 #{} のコードブロックのコマンドが原文と違う（原文 {want:?}・訳 {have:?}。訳してよいのはコメントだけ）",
            en.slug
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // What follows `#` outside quotes is a comment, and a `#` inside quotes or a word is not.
    #[test]
    fn comments_and_shown_blocks_are_left_out() {
        assert_eq!(without_comment("a '# b' c#d # e"), "a '# b' c#d ");
        let (lines, undecided) = commands("```bash\n\n# c\n  x   # y\n```\n```text\nz\n```\n```json\n\"#\"\n```\n");
        assert_eq!(lines, ["```bash", "x", "```json", "\"#\""]);
        assert!(undecided.is_empty());
    }

    #[test]
    fn a_block_of_a_pasted_language_is_compared_and_an_undecided_one_fails() {
        let part = |body: &str| Part {
            level: 1,
            slug: "s".to_string(),
            body: body.to_string(),
        };
        let mismatch = |ja: &str, en: &str| command_mismatch(("a.ja.md", "a.md"), &part(ja), &part(en));
        for language in ["toml", "json", "yaml"] {
            let block = |value: &str| format!("```{language}\n{value}\n```\n");
            assert!(mismatch(&block("a"), &block("a")).is_empty());
            assert!(mismatch(&block("a"), &block("b"))[0].contains("コマンドが原文と違う"));
        }
        for block in ["```\nx\n```\n", "```console\nx\n```\n"] {
            let found = mismatch(block, block);
            assert_eq!(found.len(), 2, "{found:?}");
            assert!(found[0].contains("決まらない"), "{found:?}");
        }
        assert!(mismatch("```text\nx\n```\n", "```text\ny\n```\n").is_empty());
    }
}
