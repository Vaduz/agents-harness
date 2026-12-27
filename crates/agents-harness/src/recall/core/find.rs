//! Which kept items a search asks for: the words, the speaker, the span, the session, and the excerpt around a match (→ docs/decisions/recall.md#検索は追記だけのファイルを走査し語の部分一致で探す).
//!
//! Pure. A word matches as a substring, and the letters A to Z are compared without regard to case (the other characters, Japanese included, are compared as they are).

use super::item::{Head, Item, Who};
use crate::iso;

/// What an item must satisfy. An empty `terms` matches every item (the span and the speaker still apply).
#[derive(Clone, Debug, Default)]
pub struct Filter {
    /// Every word must be in the text (the words are ANDed).
    pub terms: Vec<String>,
    /// Empty: any speaker.
    pub who: Vec<Who>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
}

/// The characters of `text` after folding, so a position in the result is a position in `text`.
fn folded(text: &str) -> Vec<char> {
    text.chars().map(|c| c.to_ascii_lowercase()).collect()
}

/// `text` with the letters A to Z lowercased and every other character as it is, as a string: the folding the match uses. Only ASCII letters are folded (the other letters, and Japanese, are compared as they are), which also keeps the
/// text byte for byte as long, so a position in the result is a position in `text`, and it is cheap enough to run over every line of a search.
pub fn fold(text: &str) -> String {
    text.to_ascii_lowercase()
}

/// The words that can be looked for in the text of a kept line before it is read as JSON: those with no character that JSON writes as an escape (`"`, `\` and the control characters). A line that does not hold such a word
/// cannot match, so it is not parsed; a word that has such a character is left to the real match.
pub fn prefilter_terms(terms: &[String]) -> Vec<String> {
    terms
        .iter()
        .filter(|term| !term.chars().any(|c| c == '"' || c == '\\' || c.is_control()))
        .map(|term| fold(term))
        .collect()
}

/// The position of the first occurrence of `needle` in `hay`, in characters.
fn find(hay: &[char], needle: &[char]) -> Option<usize> {
    if needle.is_empty() || needle.len() > hay.len() {
        return None;
    }
    hay.windows(needle.len()).position(|window| window == needle)
}

/// The time of an item in epoch milliseconds; None when the host gave none or it cannot be read.
pub fn time_of(item: &Item) -> Option<i64> {
    iso::parse(&item.time)
}

impl Filter {
    pub fn matches(&self, item: &Item) -> bool {
        if !self.who.is_empty() && !self.who.contains(&item.who) {
            return false;
        }
        if self.from_ms.is_some() || self.to_ms.is_some() {
            let Some(at) = time_of(item) else {
                return false;
            };
            if self.from_ms.is_some_and(|from| at < from) || self.to_ms.is_some_and(|to| at >= to) {
                return false;
            }
        }
        let text = folded(&item.text);
        self.terms.iter().all(|term| find(&text, &folded(term)).is_some())
    }
}

/// The part of `text` around the first match of the first word that is in it, `width` characters on each side, with `…` where it was cut and line breaks shown as `⏎`. With no word, the start of the text.
pub fn excerpt(text: &str, terms: &[String], width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let hay = folded(text);
    let at = terms
        .iter()
        .find_map(|term| find(&hay, &folded(term)).map(|at| (at, folded(term).len())));
    let (from, to) = match at {
        Some((at, len)) => (at.saturating_sub(width), (at + len + width).min(chars.len())),
        None => (0, (width * 2).min(chars.len())),
    };
    let body: String = chars[from..to]
        .iter()
        .map(|c| if matches!(c, '\n' | '\r') { '⏎' } else { *c })
        .collect();
    format!(
        "{}{body}{}",
        if from > 0 { "…" } else { "" },
        if to < chars.len() { "…" } else { "" }
    )
}

/// What a session must satisfy: the role, the clone's name, the agent, and the identifier (or the start of it, or of the conversation id).
#[derive(Clone, Debug, Default)]
pub struct SessionFilter {
    pub role: Option<String>,
    pub clone: Option<String>,
    pub agent: Option<String>,
    pub session: Option<String>,
}

/// The directory name of a clone: the last part of its path.
pub fn clone_name(head: &Head) -> String {
    std::path::Path::new(&head.clone)
        .file_name()
        .map_or_default(|name| name.to_string_lossy().to_string())
}

impl SessionFilter {
    pub fn matches(&self, head: &Head) -> bool {
        let same = |want: &Option<String>, have: Option<&str>| want.as_deref().is_none_or(|want| have == Some(want));
        same(&self.role, head.role.as_deref())
            && same(&self.clone, Some(&clone_name(head)))
            && same(&self.agent, Some(&head.agent))
            && self
                .session
                .as_deref()
                .is_none_or(|want| head.ident.starts_with(want) || head.session_id.starts_with(want))
    }
}

/// The spans in which a clone held an Issue: the clone's name, and from when to when (the end is exclusive).
pub type Windows = Vec<(String, i64, i64)>;

/// Whether an item of the session whose head is given falls in one of the spans.
pub fn in_windows(windows: &Windows, head: &Head, item: &Item) -> bool {
    let Some(at) = time_of(item) else {
        return false;
    };
    let name = clone_name(head);
    windows
        .iter()
        .any(|(clone, from, to)| *clone == name && *from <= at && at < *to)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(who: Who, time: &str, text: &str) -> Item {
        Item::new(time, who, text, "k".into(), None)
    }

    fn head(ident: &str, role: Option<&str>, clone: &str) -> Head {
        Head {
            ident: ident.into(),
            agent: ident.split('-').next().unwrap().into(),
            session_id: ident.split_once('-').unwrap().1.into(),
            clone: clone.into(),
            cwd: clone.into(),
            role: role.map(str::to_string),
            pane: None,
            host_path: String::new(),
            parent: None,
            imported: false,
        }
    }

    #[test]
    fn a_word_in_japanese_matches_as_it_is_and_letters_without_case_and_all_words_are_needed() {
        let said = item(Who::User, "2026-11-11T00:00:00Z", "保管の Hook を直す");
        let filter = |terms: &[&str]| Filter {
            terms: terms.iter().map(ToString::to_string).collect(),
            ..Filter::default()
        };
        assert!(filter(&["保管"]).matches(&said));
        assert!(filter(&["hook"]).matches(&said));
        assert!(filter(&["保管", "HOOK"]).matches(&said));
        // Failing: a word that is not there, and one of two that is not.
        assert!(!filter(&["検索"]).matches(&said));
        assert!(!filter(&["保管", "検索"]).matches(&said));
        // Only the letters A to Z are folded: another cased letter is compared as it is.
        assert!(!filter(&["ä"]).matches(&item(Who::User, "2026-11-11T00:00:00Z", "Ä")));
        // No word matches everything.
        assert!(filter(&[]).matches(&said));
    }

    #[test]
    fn the_speaker_and_the_span_narrow_the_items_and_an_item_without_a_time_is_out_of_a_span() {
        let said = item(Who::Agent, "2026-11-11T12:00:00Z", "x");
        let noon = iso::parse("2026-11-11T12:00:00Z").unwrap();
        let only = |who: &[Who], from: Option<i64>, to: Option<i64>| Filter {
            who: who.to_vec(),
            from_ms: from,
            to_ms: to,
            ..Filter::default()
        };
        assert!(only(&[Who::Agent], Some(noon), Some(noon + 1)).matches(&said));
        assert!(!only(&[Who::User], None, None).matches(&said));
        // The end of a span is exclusive.
        assert!(!only(&[], None, Some(noon)).matches(&said));
        assert!(!only(&[], Some(noon + 1), None).matches(&said));
        assert!(!only(&[], Some(0), None).matches(&item(Who::Agent, "", "x")));
    }

    #[test]
    fn a_word_with_an_escaped_character_is_not_used_to_skip_lines() {
        let words = |terms: &[&str]| prefilter_terms(&terms.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(words(&["Hook", "保管"]), ["hook", "保管"]);
        // Failing: a quote, a backslash and a line break are written as escapes in the file, so they cannot be looked for in the line as they are.
        assert_eq!(words(&["a\"b", "c\\d", "e\nf", "ok"]), ["ok"]);
    }

    #[test]
    fn the_excerpt_shows_the_match_with_its_surroundings_and_marks_the_cuts() {
        let text = format!("{}検索{}", "あ".repeat(50), "い\nう".repeat(30));
        let cut = excerpt(&text, &["検索".to_string()], 5);
        assert_eq!(cut, "…あああああ検索い⏎うい⏎…");
        assert_eq!(excerpt("短い", &["短".to_string()], 20), "短い");
        // With no word in the text, its start.
        assert_eq!(excerpt("abcdefghij", &[], 3), "abcdef…");
    }

    #[test]
    fn a_session_is_picked_by_role_clone_agent_and_the_start_of_its_identifier() {
        let worker = head("claude-0a1b-22", Some("worker"), "/w/repo2");
        let by_hand = head("codex-0a1b-33", None, "/w/repo");
        let ask = |role: Option<&str>, clone: Option<&str>, agent: Option<&str>, session: Option<&str>| SessionFilter {
            role: role.map(str::to_string),
            clone: clone.map(str::to_string),
            agent: agent.map(str::to_string),
            session: session.map(str::to_string),
        };
        assert!(ask(Some("worker"), Some("repo2"), Some("claude"), Some("claude-0a1b")).matches(&worker));
        assert!(ask(None, None, None, Some("0a1b-22")).matches(&worker));
        // Failing: another role, another clone, another agent, a session that is not its. A hand-started session has no role to match.
        assert!(!ask(Some("organizer"), None, None, None).matches(&worker));
        assert!(!ask(None, Some("repo"), None, None).matches(&worker));
        assert!(!ask(None, None, Some("codex"), None).matches(&worker));
        assert!(!ask(None, None, None, Some("claude-ffff")).matches(&worker));
        assert!(!ask(Some("worker"), None, None, None).matches(&by_hand));
    }

    #[test]
    fn an_issues_span_picks_the_items_of_the_clone_that_held_it_in_that_time_only() {
        let held: Windows = vec![(
            "repo2".to_string(),
            iso::parse("2026-11-10T00:00:00Z").unwrap(),
            iso::parse("2026-11-11T00:00:00Z").unwrap(),
        )];
        let worker = head("claude-aa-1", Some("worker"), "/w/repo2");
        let other = head("claude-bb-2", Some("worker"), "/w/repo3");
        let during = item(Who::User, "2026-11-10T12:00:00Z", "x");
        let after = item(Who::User, "2026-11-11T00:00:00Z", "x");
        assert!(in_windows(&held, &worker, &during));
        assert!(!in_windows(&held, &worker, &after));
        assert!(!in_windows(&held, &other, &during));
    }
}
