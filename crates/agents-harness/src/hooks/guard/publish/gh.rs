//! Which `gh` commands send text to GitHub, and which of their words carry it (as `gh <command> --help` of gh 2.103.0
//! lists them). A command that is not listed here is never compared, so a reading command is never stopped.

mod api;
mod spec;

use super::shell::{Part, Word};
use api::api;
use spec::{SPECS, Spec};

/// A word of a writing command that matters.
#[derive(Debug, PartialEq, Eq)]
pub enum Item {
    Text(Word),
    /// A file whose content is sent; `-` is the standard input.
    File(Word),
    /// The same for the body of a request (`--input`), which is JSON.
    Input(Word),
    /// The address a merge commit is made with.
    Email(Word),
    /// The text comes from a place that cannot be read before the command runs.
    Unseen,
}

/// A `gh` command that writes.
#[derive(Debug, Default)]
pub struct Write {
    pub items: Vec<Item>,
    /// Set for `gh api graphql`: the call writes only when this query holds a mutation.
    pub query: Option<Item>,
}

/// The text of a word that is written as it is.
pub fn literal(word: &[Part]) -> Option<&str> {
    match word {
        [Part::Text(text)] => Some(text),
        _ => None,
    }
}

/// The word without its first `count` bytes, which are literal.
pub fn strip(word: &[Part], count: usize) -> Word {
    let mut rest = word.to_vec();
    if let Some(Part::Text(text)) = rest.first_mut() {
        text.drain(..count.min(text.len()));
        if text.is_empty() && rest.len() > 1 {
            rest.remove(0);
        }
    }
    rest
}

/// What the literal head of a word says: a long flag with its attached value, a cluster of short flags, or an argument.
enum Head<'a> {
    Long(&'a str, Option<Word>),
    Short(&'a str),
    Argument,
}

fn head(word: &[Part]) -> Head<'_> {
    let Some(Part::Text(text)) = word.first() else {
        return Head::Argument;
    };
    if text.starts_with("--") {
        return match text.split_once('=') {
            Some((name, _)) => Head::Long(name, Some(strip(word, name.len() + 1))),
            None => Head::Long(text, None),
        };
    }
    match text.strip_prefix('-').filter(|rest| !rest.is_empty()) {
        Some(rest) => Head::Short(rest),
        None => Head::Argument,
    }
}

/// The flag `word` writes, if it is one of `flags`, with the value attached to it.
fn find(word: &[Part], flags: &[(char, &str)], switches: &str) -> Option<Option<Word>> {
    match head(word) {
        Head::Long(name, value) => flags.iter().any(|(_, long)| *long == name).then_some(value),
        Head::Short(cluster) => {
            for (at, ch) in cluster.char_indices() {
                if flags.iter().any(|(short, _)| *short == ch) {
                    // `-F-`, `-bTEXT`, `-b=TEXT`, or the value is the next word.
                    let after = 1 + at + ch.len_utf8();
                    let attached = strip(word, after);
                    let attached = match literal(&attached) {
                        Some("") => return Some(None),
                        Some(text) if text.starts_with('=') => strip(&attached, 1),
                        _ => attached,
                    };
                    return Some(Some(attached));
                }
                if !switches.contains(ch) {
                    break;
                }
            }
            None
        }
        Head::Argument => None,
    }
}

/// Some flags, and what their value is.
type Kind<'a> = (&'a [(char, &'a str)], fn(Word) -> Item);

/// The values of the flags of `spec` among `args`.
fn flag_items(spec: &Spec, args: &[Word]) -> Vec<Item> {
    let email: &[(char, &str)] = &[('A', "--author-email")];
    let mut items = Vec::new();
    let mut at = 0;
    while at < args.len() {
        let word = &args[at];
        at += 1;
        if find(word, spec.unseen, spec.switches).is_some() {
            items.push(Item::Unseen);
            continue;
        }
        let kinds: [Kind; 3] = [(spec.text, Item::Text), (spec.files, Item::File), (email, Item::Email)];
        for (flags, item) in kinds {
            if let Some(attached) = find(word, flags, spec.switches) {
                let value = attached.or_else(|| {
                    at += 1;
                    args.get(at - 1).cloned()
                });
                items.extend(value.map(item));
                break;
            }
        }
    }
    items
}

/// What `gh <args>` writes; None for a command that sends no text.
pub fn write(args: &[Word]) -> Option<Write> {
    let mut names = Vec::new();
    let mut at = 0;
    while at < args.len() && names.len() < 2 {
        match literal(&args[at]) {
            Some("-R" | "--repo") => at += 1,
            Some(flag) if flag.starts_with('-') => {}
            Some(name) => names.push(name),
            None => break,
        }
        at += 1;
        if names == ["api"] {
            return api(&args[at..]);
        }
    }
    let [command, action] = names[..] else {
        return None;
    };
    let spec = SPECS
        .iter()
        .find(|spec| spec.command == command && spec.actions.contains(&action))?;
    let rest = &args[at..];
    if rest.iter().any(|word| literal(word) == Some("--help")) {
        return None;
    }
    let mut items = flag_items(spec, rest);
    // The files of a new gist are its arguments.
    if command == "gist" && spec.actions.contains(&"create") {
        items.extend(gist_files(spec, rest));
    }
    // Closing or reopening without a comment sends no text, and `issue develop` without a branch name only links or lists.
    let silent = matches!(action, "close" | "reopen" | "develop") && items.is_empty();
    (!silent).then_some(Write { items, query: None })
}

fn gist_files(spec: &Spec, args: &[Word]) -> Vec<Item> {
    let valued: &[(char, &str)] = &[('d', "--desc"), ('f', "--filename")];
    let mut files = Vec::new();
    let mut at = 0;
    while at < args.len() {
        let word = &args[at];
        at += 1;
        match find(word, valued, spec.switches) {
            Some(None) => at += 1,
            Some(Some(_)) => {}
            None if literal(word) == Some("-") => files.push(Item::File(word.clone())),
            None if matches!(head(word), Head::Argument) => files.push(Item::File(word.clone())),
            None => {}
        }
    }
    files
}
