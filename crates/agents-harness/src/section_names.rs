//! The test of the sections that texts name in plain words instead of a link: `<document> の「name」` and
//! `"name" of <document>` (→ docs/decisions/docs-checks.md#文書の節の名前を挙げる文はその節があることを単体テストで確認する).
//! `harness docs` checks links only, so without this test a renamed heading leaves such a name pointing at nothing.
//!
//! It is a unit test inside the crate, not a part of `harness docs`: only the texts of this repository are read, and the
//! readers of headings (`crate::doc::slug`), of `msg!` (`crate::i18n::scan`) and of the translations of messages
//! (`crate::i18n::messages`) are used as they are.
//!
//! What is read as a reference (a name written in another form is not checked):
//!
//! - `<document> の「name」`, also after `）` or `seed の`, and as a chain `「A」と「B」` (`・`, `、`), or a section inside a
//!   section, `「A」の「B」`.
//! - `"name" of <document>`, `in <document>`, `the "name" section of <document>`, `"name" and others in <document>`, also
//!   as a chain with `and`, `or`, `,`, or a section inside a section (`"A" in "B" in <document>`).
//! - `<document>, "name"`, also after `of agents-harness` and before `under`.
//!
//! In the English forms a name may be followed by its meaning in brackets, as English documents do for a Japanese title:
//! `"name" (meaning) in <document>`.
//!
//! A quoted word in no such form is not read. A name is compared with the headings of any level outside code fences,
//! ignoring backticks, white space and letter case. A text in English is compared with the translation of the document
//! where there is one.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::doc::slug::heading_lines;
use crate::i18n::Lang;
use crate::i18n::messages::parse_messages;
use crate::i18n::scan::calls;

/// A `.md` path or file name, with or without backticks.
const DOCUMENT: &str = r"`?(?P<document>[A-Za-z0-9_./-]*[A-Za-z0-9_-]\.md)`?";

/// A document followed by `の` and the first 「, where the chain of names starts.
static JAPANESE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"{DOCUMENT}[）)]?\s*の\s*(?:seed\s*の\s*)?「")).unwrap());

/// What may stand between two names of a Japanese chain.
static JAPANESE_NEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:と、?|・|、|の)\s*「").unwrap());

/// One quoted name of an English chain, with the meaning that may follow it in brackets (which may hold a pair of its
/// own).
const ITEM: &str = r#""[^"]+"(?:\s*\((?:[^()]|\([^()]*\))*\))?"#;

/// The quoted names of an English form.
fn chain() -> String {
    format!(r"{ITEM}(?:(?:\s*,)?\s*(?:(?:and|or|in|of)\s+)?{ITEM})*")
}

/// What ties the names before it to the document after it.
const BEFORE_DOCUMENT: &str = r"(?:\s+and\s+others)?\s+(?:section\s+)?(?:of|in)\s+(?:the\s+)?";

/// A chain of quoted names followed by the document.
static ENGLISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"(?P<names>{}){BEFORE_DOCUMENT}{DOCUMENT}", chain())).unwrap());

/// A document followed by a chain of quoted names.
static ENGLISH_DOCUMENT_FIRST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"{DOCUMENT}(?:\s+of\s+agents-harness)?,\s+(?:under\s+)?(?P<names>{})",
        chain()
    ))
    .unwrap()
});

/// Whether the names just read belong to the document that follows them, not to the one before.
static TIED_TO_NEXT: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^{BEFORE_DOCUMENT}{DOCUMENT}")).unwrap());

static QUOTED_ITEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(ITEM).unwrap());

/// A line that starts a new block: a heading, an item of a list, or a row of a table.
static BLOCK_START: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:#{1,6}\s|[-*] |\d+\. |\|)").unwrap());

/// One section named in a text.
#[derive(Debug, PartialEq)]
struct Naming {
    line: usize,
    document: String,
    name: String,
}

/// The consecutive lines of one block joined into one string, so that a naming broken over two lines reads as one, with
/// the byte at which each line starts.
#[derive(Default)]
struct Block {
    text: String,
    starts: Vec<(usize, usize)>,
}

impl Block {
    fn push(&mut self, number: usize, line: &str) {
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.starts.push((self.text.len(), number));
        self.text.push_str(line);
    }

    fn line_at(&self, byte: usize) -> usize {
        self.starts
            .iter()
            .take_while(|(start, _)| *start <= byte)
            .last()
            .map_or(0, |(_, line)| *line)
    }
}

/// The blocks of a text. In a file that is not Markdown (`comments`), the mark of a comment is dropped from each line.
fn blocks(text: &str, comments: bool) -> Vec<Block> {
    let mut blocks = vec![Block::default()];
    for (index, line) in text.lines().enumerate() {
        let mut line = line.trim();
        if comments {
            line = line.trim_start_matches(['#', '/', '!']).trim_start();
        }
        if line.is_empty() || BLOCK_START.is_match(line) {
            blocks.push(Block::default());
        }
        if !line.is_empty() {
            blocks.last_mut().expect("one block at least").push(index + 1, line);
        }
    }
    blocks
}

/// The text up to the `」` that closes a `「` already read, and what follows it. A name may hold a pair of its own.
fn closing(rest: &str) -> Option<(&str, &str)> {
    let mut depth = 0;
    for (at, ch) in rest.char_indices() {
        match ch {
            '「' => depth += 1,
            '」' if depth == 0 => return Some((&rest[..at], &rest[at + ch.len_utf8()..])),
            '」' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The sections that a text names.
fn namings(text: &str, comments: bool) -> Vec<Naming> {
    let mut found = Vec::new();
    for block in blocks(text, comments) {
        let mut add = |at: usize, document: &str, name: &str| {
            found.push(Naming {
                line: block.line_at(at),
                document: document.to_string(),
                name: name.to_string(),
            });
        };
        for caps in JAPANESE.captures_iter(&block.text) {
            let mut start = caps.get(0).expect("whole match").end();
            while let Some((name, rest)) = closing(&block.text[start..]) {
                add(start, &caps["document"], name);
                let Some(next) = JAPANESE_NEXT.find(rest) else { break };
                start = block.text.len() - rest.len() + next.end();
            }
        }
        let document_first = ENGLISH_DOCUMENT_FIRST.captures_iter(&block.text).filter(|caps| {
            let end = caps.get(0).expect("whole match").end();
            !TIED_TO_NEXT.is_match(&block.text[end..])
        });
        for caps in ENGLISH.captures_iter(&block.text).chain(document_first) {
            let names = caps.name("names").expect("names");
            for item in QUOTED_ITEM.find_iter(names.as_str()) {
                let name = item.as_str()[1..].split('"').next().expect("a closing quote");
                add(names.start() + item.start(), &caps["document"], name);
            }
        }
    }
    found
}

/// The files that a written document name can mean, for a text of the language `lang`. `.agents/harness/` is where a
/// derived repository has `src/agents_harness/`, a document of a derived repository may be a seed, and a bare file name
/// is one of the two folders of documents.
fn files_of(written: &str, lang: Lang, exists: &dyn Fn(&str) -> bool) -> Vec<String> {
    let written = written.strip_prefix("./").unwrap_or(written);
    let name = match written.strip_prefix(".agents/harness/") {
        Some(rest) => format!("src/agents_harness/{rest}"),
        None => written.to_string(),
    };
    let mut candidates = vec![name.clone(), format!("src/agents_harness/template/{name}.seed")];
    if !name.contains('/') {
        candidates.push(format!("src/agents_harness/docs/{name}"));
        candidates.push(format!("docs/{name}"));
    }
    candidates
        .into_iter()
        .map(|path| translation(&path, lang).filter(|path| exists(path)).unwrap_or(path))
        .filter(|path| exists(path))
        .collect()
}

/// Where the translation of a document would be. None for the source language and for a document that has no place for
/// one (a decision record).
fn translation(path: &str, lang: Lang) -> Option<String> {
    if lang == Lang::Ja {
        return None;
    }
    if let Some(rest) = path.strip_prefix("src/agents_harness/") {
        return Some(format!("src/agents_harness/locales/en/{rest}"));
    }
    let rest = path.strip_prefix("docs/")?;
    (!rest.contains('/')).then(|| format!("docs/en/{rest}"))
}

/// What a name is compared by.
fn key(name: &str) -> String {
    name.chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '`')
        .flat_map(char::to_lowercase)
        .collect()
}

fn has_section(markdown: &str, name: &str) -> bool {
    let wanted = key(name);
    heading_lines(markdown)
        .iter()
        .any(|line| key(line.trim_start_matches('#')) == wanted)
}

/// (line, what is wrong) for each naming of `text` whose section is not there. `read` gives the contents of a file of the
/// repository.
fn problems(text: &str, comments: bool, lang: Lang, read: &dyn Fn(&str) -> Option<String>) -> Vec<(usize, String)> {
    let exists = |path: &str| read(path).is_some();
    let mut out = Vec::new();
    for Naming { line, document, name } in namings(text, comments) {
        let files = files_of(&document, lang, &exists);
        if files.is_empty() {
            out.push((line, format!("no document {document} (named for '{name}')")));
        } else if !files
            .iter()
            .any(|file| has_section(&read(file).unwrap_or_default(), &name))
        {
            out.push((line, format!("no section '{name}' in {}", files.join(", "))));
        }
    }
    out
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(relative: &str) -> Option<String> {
    fs::read_to_string(root().join(relative)).ok()
}

/// The files under a folder of the repository (relative paths, in order). `deep` follows the folders in it.
fn files_under(folder: &str, deep: bool) -> Vec<String> {
    let mut out = Vec::new();
    let entries = fs::read_dir(root().join(folder)).unwrap_or_else(|error| panic!("{folder}: {error}"));
    for entry in entries {
        let entry = entry.expect("an entry");
        let path = format!("{folder}/{}", entry.file_name().to_string_lossy());
        if !entry.file_type().expect("a file type").is_dir() {
            out.push(path);
        } else if deep {
            out.extend(files_under(&path, true));
        }
    }
    out.sort();
    out
}

/// The files that are read as a whole, with their language: what is delivered (and its translation), the documents for
/// people, and the other documents of this repository. The `-h` texts are read through the two command references
/// generated from them. The decision records, the ADRs and the reports are not read: they describe the state of their date.
fn text_files() -> Vec<(String, Lang)> {
    let mut out = Vec::new();
    for folder in ["prompts", "docs", "skills", "template"] {
        for path in files_under(&format!("src/agents_harness/{folder}"), true) {
            out.push((path, Lang::Ja));
        }
        for path in files_under(&format!("src/agents_harness/locales/en/{folder}"), true) {
            out.push((path, Lang::En));
        }
    }
    out.extend(files_under("docs", false).into_iter().map(|path| (path, Lang::Ja)));
    out.extend(files_under("docs/en", false).into_iter().map(|path| (path, Lang::En)));
    for path in ["AGENTS.md", "README.ja.md"] {
        out.push((path.to_string(), Lang::Ja));
    }
    for path in ["README.md", "CONTRIBUTING.md", "SECURITY.md"] {
        out.push((path.to_string(), Lang::En));
    }
    out
}

/// One output message: where it is written, its language and its text.
struct Message {
    place: String,
    lang: Lang,
    text: String,
}

/// The output messages in both languages: the `msg!` texts of the sources and their translations.
fn messages() -> Vec<Message> {
    let mut out = Vec::new();
    for path in files_under("crates/agents-harness/src", true) {
        let source = read(&path).unwrap_or_else(|| panic!("{path}: cannot be read"));
        for call in calls(&path, &source).0 {
            out.push(Message {
                place: format!("{path}:{} [{}]", call.line, call.key),
                lang: Lang::Ja,
                text: call.ja,
            });
        }
    }
    let path = "src/agents_harness/locales/en/messages.toml";
    let translations = parse_messages(&read(path).expect(path)).expect(path);
    for (name, entry) in translations {
        for text in [entry.text, entry.one, entry.other].into_iter().flatten() {
            out.push(Message {
                place: format!("{path} [{name}]"),
                lang: Lang::En,
                text,
            });
        }
    }
    out
}

#[test]
fn every_section_named_in_the_texts_of_this_repository_exists() {
    let mut out = Vec::new();
    for (path, lang) in text_files() {
        let text = read(&path).unwrap_or_else(|| panic!("{path}: cannot be read"));
        let comments = !(path.ends_with(".md") || path.ends_with(".md.seed"));
        for (line, problem) in problems(&text, comments, lang, &read) {
            out.push(format!("{path}:{line}: {problem}"));
        }
    }
    for message in messages() {
        for (_, problem) in problems(&message.text, false, message.lang, &read) {
            out.push(format!("{}: {problem}", message.place));
        }
    }
    assert!(out.is_empty(), "sections named but not found:\n{}", out.join("\n"));
}

#[test]
fn every_role_prompt_names_a_section() {
    // A reader that no longer finds anything must not pass.
    for base in ["src/agents_harness/prompts", "src/agents_harness/locales/en/prompts"] {
        for role in ["organizer", "worker"] {
            let path = format!("{base}/{role}.md");
            assert!(!namings(&read(&path).expect(&path), false).is_empty(), "{path}");
        }
    }
}

/// A repository of a few documents for the decision table.
fn sample(path: &str) -> Option<String> {
    let text = match path {
        "docs/dashboard.md" => "# dashboard\n\n## clone グループ\n",
        "docs/en/dashboard.md" => "# Dashboard\n\n## Clone groups\n\n```\n# Inside a fence\n```\n",
        "docs/decisions/tasks.md" => "# 作業の流れの既定は PR の形にする\n\n# 「使わない」の語を書かない\n",
        "src/agents_harness/docs/multi-agent.md" => "## push の形\n\n## `tasks` の記録\n\n## レビューと受け入れ\n",
        "src/agents_harness/locales/en/docs/multi-agent.md" => "## The push flow\n",
        "src/agents_harness/template/docs/harness/overview.md.seed" => "## 更新を受け取る\n",
        _ => return None,
    };
    Some(text.to_string())
}

/// The findings for a text of the sample repository.
fn sample_problems(lang: Lang, text: &str) -> Vec<(usize, String)> {
    problems(text, false, lang, &sample)
}

#[test]
fn a_name_that_is_not_a_heading_fails_and_a_heading_passes() {
    // Each row is (language, a text that fails, a text that passes).
    let rows = [
        // The Japanese form, with and without backticks, after a bracket and after `seed の`.
        (
            Lang::Ja,
            "`docs/dashboard.md` の「clone のグループ」",
            "`docs/dashboard.md` の「clone グループ」",
        ),
        (
            Lang::Ja,
            "（`docs/dashboard.md`）の「一覧」",
            "（`docs/dashboard.md`）の「clone グループ」",
        ),
        (
            Lang::Ja,
            "docs/harness/overview.md の seed の「更新」の節",
            "docs/harness/overview.md の seed の「更新を受け取る」の節",
        ),
        // A chain: the second name counts too.
        (
            Lang::Ja,
            "`multi-agent.md` の「push の形」と「受け入れ」",
            "`multi-agent.md` の「push の形」と、「レビューと受け入れ」・「tasks の記録」",
        ),
        // A name that holds a pair of brackets.
        (
            Lang::Ja,
            "docs/decisions/tasks.md の「「使う」の語を書かない」",
            "docs/decisions/tasks.md の「「使わない」の語を書かない」",
        ),
        // The English forms.
        (
            Lang::En,
            "\"clone group\" of `docs/dashboard.md`",
            "\"Clone groups\" of `docs/dashboard.md`",
        ),
        (
            Lang::En,
            "\"Clone group\" in docs/dashboard.md",
            "\"clone groups\" in docs/dashboard.md",
        ),
        (
            Lang::En,
            "the \"Groups\" section of docs/dashboard.md",
            "the \"clone groups\" section of docs/dashboard.md",
        ),
        (
            Lang::En,
            "\"Clone groups\" and \"Sessions\" of docs/dashboard.md",
            "\"Dashboard\", \"Clone groups\", or \"clone groups\" of docs/dashboard.md",
        ),
        // The meaning in brackets between a name and the document, also over lines and with brackets of its own.
        (
            Lang::En,
            "\"clone group\" (the group of clones) in docs/dashboard.md",
            "\"Clone groups\" (the groups\n(of clones)) in\ndocs/dashboard.md",
        ),
        (
            Lang::En,
            "\"Clone groups\" (groups) in \"Board\" (the page) in docs/dashboard.md",
            "\"Clone groups\" (groups) in \"Dashboard\" (the page) in docs/dashboard.md",
        ),
        // A section and the others like it.
        (
            Lang::En,
            "\"Groups\" and others in docs/dashboard.md",
            "\"Clone groups\" and others in docs/dashboard.md",
        ),
        // The document before the name.
        (
            Lang::En,
            "docs/decisions/tasks.md of agents-harness, \"作業の流れ\"",
            "docs/decisions/tasks.md of agents-harness, \"作業の流れの既定は PR の形にする\"",
        ),
        (
            Lang::En,
            "docs/dashboard.md of agents-harness, under\n\"Groups\"",
            "docs/dashboard.md of agents-harness, under\n\"Clone groups\"",
        ),
        // A name after a comma that goes with the document after it is not read for the one before.
        (
            Lang::En,
            "See docs/dashboard.md, \"Clone groups\" of multi-agent.md",
            "See docs/dashboard.md, \"The push flow\" of multi-agent.md",
        ),
        // A section inside a section, in Japanese.
        (
            Lang::Ja,
            "`multi-agent.md` の「push の形」の「受け入れ」",
            "`multi-agent.md` の「push の形」の「レビューと受け入れ」",
        ),
        // A heading inside a code fence is not a section.
        (
            Lang::En,
            "\"Inside a fence\" of docs/dashboard.md",
            "\"Dashboard\" of docs/dashboard.md",
        ),
        // A line break inside the name, and between the name and the document.
        (
            Lang::Ja,
            "`multi-agent.md` の「レビューと\n  受付」",
            "`multi-agent.md` の\n「レビューと\n  受け入れ」",
        ),
        (
            Lang::En,
            "\"The pull\nflow\" of `multi-agent.md`",
            "\"The push\nflow\" of\n`multi-agent.md`",
        ),
        // Several names for one document.
        (
            Lang::Ja,
            "`.agents/harness/docs/multi-agent.md` の「push の流れ」",
            "`.agents/harness/docs/multi-agent.md` の「push の形」と src/agents_harness/docs/multi-agent.md の「push の形」",
        ),
        // The language of the text decides the document. A decision record has its Japanese title in both.
        (
            Lang::En,
            "\"push の形\" of `src/agents_harness/docs/multi-agent.md`",
            "\"作業の流れの既定は PR の形にする\" of docs/decisions/tasks.md",
        ),
        (
            Lang::Ja,
            "`src/agents_harness/docs/multi-agent.md` の「The push flow」",
            "`src/agents_harness/docs/multi-agent.md` の「push の形」",
        ),
        // A document that is not there fails.
        (
            Lang::Ja,
            "`docs/package.md` の「clone グループ」",
            "`docs/dashboard.md` の「clone グループ」",
        ),
    ];
    for (lang, fails, passes) in rows {
        assert_eq!(sample_problems(lang, fails).len(), 1, "{fails}");
        assert_eq!(sample_problems(lang, passes), [], "{passes}");
    }
}

#[test]
fn a_quoted_word_tied_to_no_document_is_not_read() {
    for text in [
        "`docs/dashboard.md` の「clone グループ」に従い、その「使わない」の語",
        "完了サマリの「やること」は docs/dashboard.md に書く",
        "docs/dashboard.md は「やること」を持たない",
        "the message \"nothing to do\" is printed; see docs/dashboard.md",
        "\"やること\" (docs/dashboard.md)",
    ] {
        let names: Vec<String> = namings(text, false).into_iter().map(|naming| naming.name).collect();
        assert!(names.iter().all(|name| name == "clone グループ"), "{text}: {names:?}");
    }
    // The other way round: the same words in a form of a reference are read.
    assert_eq!(namings("docs/dashboard.md の「やること」", false).len(), 1);
}

#[test]
fn a_finding_has_the_line_the_document_and_the_name() {
    let text = "# Title\n\nSee\n\"Old name\" of\ndocs/dashboard.md.\n";
    assert_eq!(
        sample_problems(Lang::En, text),
        [(4, "no section 'Old name' in docs/en/dashboard.md".to_string())]
    );
    // In a file of comments, a name broken over two comment lines reads as one.
    let comments = "# See\n# `docs/dashboard.md` の「clone\n#   グループ」\n";
    assert_eq!(problems(comments, true, Lang::Ja, &sample), []);
    assert_eq!(namings(comments, true).len(), 1);
    assert_eq!(namings(comments, false).len(), 0);
}
