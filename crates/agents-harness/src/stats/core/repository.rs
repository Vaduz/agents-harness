//! Which of the observed sessions are one repository's (→ docs/decisions/events.md#セッションがどのリポジトリのものかは記録が名前を持つ会話は記録で決めほかは場所で決める). Pure.
//!
//! The records decide; where no record names a conversation, the place decides.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::events::core::timeline::Segment;

/// What tells the sessions of one repository apart from the rest of the machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repository {
    /// The roots of its clones: the Organizer's, the Workers' that exist, and those the tasks log names.
    pub clones: Vec<PathBuf>,
    /// Conversations (`claude-<id>`, `codex-<id>`) its records name.
    pub own: BTreeSet<String>,
    /// Conversations the records of another owner of its path name.
    pub theirs: BTreeSet<String>,
    /// When the records of another owner last left the path's key: before this, the place says nothing.
    pub since_ms: Option<i64>,
}

impl Repository {
    /// The root of its clone called `name`.
    pub fn clone_named(&self, name: &str) -> Option<PathBuf> {
        self.clones
            .iter()
            .find(|root| root.file_name().is_some_and(|own| own == name))
            .cloned()
    }

    /// The root of its clone the session was in: the one the cwd is under, when the session's `clone` is its name.
    pub fn root_of(&self, segment: &Segment) -> Option<&Path> {
        let name = segment.clone.as_deref()?;
        self.clones
            .iter()
            .find(|root| root.file_name().is_some_and(|own| own == name) && Path::new(&segment.cwd).starts_with(root))
            .map(PathBuf::as_path)
    }

    /// The part of the stretch that is this repository's.
    pub fn part(&self, segment: &Segment) -> Option<Segment> {
        if let Some(session) = &segment.session {
            if self.own.contains(session) {
                return Some(segment.clone());
            }
            if self.theirs.contains(session) {
                return None;
            }
        }
        self.root_of(segment)?;
        let start_ms = self
            .since_ms
            .map_or(segment.start_ms, |since| segment.start_ms.max(since));
        (start_ms < segment.end_ms).then(|| Segment {
            start_ms,
            ..segment.clone()
        })
    }

    pub fn parts(&self, segments: &[Segment]) -> Vec<Segment> {
        segments.iter().filter_map(|segment| self.part(segment)).collect()
    }
}

/// The root of the clone a session was in, over every repository of the machine and by the same rule: the repository whose records name the conversation, else the one whose place it is.
pub fn root_among<'a>(
    repositories: impl Iterator<Item = &'a Repository> + Clone,
    segment: &Segment,
) -> Option<PathBuf> {
    let name = segment.clone.as_deref()?;
    let named = segment.session.as_ref().and_then(|session| {
        repositories
            .clone()
            .filter(|repository| repository.own.contains(session))
            .find_map(|repository| repository.clone_named(name))
    });
    named.or_else(|| {
        repositories.into_iter().find_map(|repository| {
            let part = repository.part(segment)?;
            repository.root_of(&part).map(Path::to_path_buf)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::core::record::State;

    fn segment(session: Option<&str>, clone: &str, cwd: &str) -> Segment {
        Segment {
            pid: 1,
            agent: "claude".into(),
            session: session.map(str::to_string),
            clone: Some(clone.into()),
            cwd: cwd.into(),
            state: State::Busy,
            start_ms: 100,
            end_ms: 200,
        }
    }

    fn repository() -> Repository {
        Repository {
            clones: vec!["/one/app".into(), "/one/app2".into()],
            own: ["claude-ours".to_string()].into(),
            theirs: ["claude-theirs".to_string()].into(),
            since_ms: None,
        }
    }

    #[test]
    fn a_named_conversation_goes_by_the_records_and_any_other_by_the_place() {
        let cases = [
            // Passing: named by our records wherever it is (a clone that was moved); unnamed, in a clone of ours or below it.
            (segment(Some("claude-ours"), "app2", "/old/app2"), true),
            (segment(Some("claude-new"), "app2", "/one/app2"), true),
            (segment(Some("claude-new"), "app", "/one/app/src/app"), true),
            (segment(None, "app", "/one/app"), true),
            // Failing: another owner's conversation in our clone; the same names elsewhere; a directory whose name only begins like ours; another working tree inside our clone.
            (segment(Some("claude-theirs"), "app2", "/one/app2"), false),
            (segment(Some("claude-new"), "app2", "/two/app2"), false),
            (segment(None, "app2", "/one/app20"), false),
            (segment(Some("claude-new"), "vendor", "/one/app/vendor"), false),
        ];
        for (segment, want) in cases {
            assert_eq!(repository().part(&segment).is_some(), want, "{segment:?}");
        }
    }

    #[test]
    fn before_another_owner_left_the_path_the_place_says_nothing() {
        let mut repository = repository();
        repository.since_ms = Some(150);
        let unnamed = repository.part(&segment(None, "app", "/one/app")).unwrap();
        assert_eq!((unnamed.start_ms, unnamed.end_ms), (150, 200));
        // A conversation our records name keeps all of it.
        let named = repository
            .part(&segment(Some("claude-ours"), "app", "/one/app"))
            .unwrap();
        assert_eq!(named.start_ms, 100);
        repository.since_ms = Some(200);
        assert_eq!(repository.part(&segment(None, "app", "/one/app")), None);
    }
}
