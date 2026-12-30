//! How the clones are called in a report of the whole machine: by their directory name, and where two shown clones have the same one, by as many parents as tell them apart (`one/app2`). Pure.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use super::report::{Input, IssueRow, overlap};
use super::repository::root_among;
use crate::events::core::timeline::Segment;

/// A row of the Issues with the root of the clone it was held in.
pub(super) struct Labeled {
    pub root: Option<PathBuf>,
    pub row: IssueRow,
}

/// The root of the clone a session was in: the one of the repository it belongs to, else the nearest directory above the cwd that has the session's `clone` as its name.
fn root_of(input: &Input, segment: &Segment) -> Option<PathBuf> {
    let name = segment.clone.as_deref()?;
    root_among(input.logs.iter().map(|log| &log.repository), segment).or_else(|| {
        Path::new(&segment.cwd)
            .ancestors()
            .find(|dir| dir.file_name().is_some_and(|own| own == name))
            .map(Path::to_path_buf)
    })
}

/// The last `parts` names of the path, or the whole path when it has no more.
fn tail(root: &Path, parts: usize) -> String {
    let names: Vec<_> = root.iter().map(|part| part.to_string_lossy()).collect();
    if parts >= names.len() {
        return root.to_string_lossy().to_string();
    }
    names[names.len() - parts..].join("/")
}

/// The label of each root whose directory name another of the roots has too.
fn distinct(roots: &BTreeSet<PathBuf>) -> BTreeMap<PathBuf, String> {
    let mut by_name: BTreeMap<String, Vec<&PathBuf>> = BTreeMap::new();
    for root in roots {
        by_name.entry(tail(root, 1)).or_default().push(root);
    }
    let mut labels = BTreeMap::new();
    for same in by_name.values().filter(|same| same.len() > 1) {
        let deepest = same.iter().map(|root| root.iter().count()).max().unwrap_or(1);
        // The whole paths differ, so the longest tail always tells them apart.
        let parts = (2..deepest)
            .find(|parts| {
                same.iter()
                    .map(|root| tail(root, *parts))
                    .collect::<BTreeSet<_>>()
                    .len()
                    == same.len()
            })
            .unwrap_or(deepest);
        for root in same {
            labels.insert((*root).clone(), tail(root, parts));
        }
    }
    labels
}

pub(super) struct Labels(BTreeMap<PathBuf, String>);

impl Labels {
    /// The labels for the clones that the report shows.
    pub fn of(input: &Input, segments: &[Segment], issues: &[Labeled]) -> Labels {
        let roots: BTreeSet<PathBuf> = segments
            .iter()
            .filter(|segment| overlap(segment.start_ms, segment.end_ms, input.span.from_ms, input.span.to_ms) > 0)
            .filter_map(|segment| root_of(input, segment))
            .chain(issues.iter().filter_map(|issue| issue.root.clone()))
            .collect();
        Labels(distinct(&roots))
    }

    pub fn apply(&self, input: &Input, segments: &mut [Segment], issues: &mut [Labeled]) {
        for segment in segments {
            if let Some(label) = root_of(input, segment).and_then(|root| self.0.get(&root)) {
                segment.clone = Some(label.clone());
            }
        }
        for issue in issues {
            if let Some(label) = issue.root.as_ref().and_then(|root| self.0.get(root)) {
                issue.row.run.clone.clone_from(label);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The roots shown, and the labels wanted for those that need one.
    type Case<'a> = (&'a [&'a str], &'a [(&'a str, &'a str)]);

    #[test]
    fn only_the_clones_that_share_a_name_get_parents_and_as_many_as_tell_them_apart() {
        let cases: [Case; 4] = [
            // Failing example: different names stay as they are.
            (&["/w/app", "/w/app2"], &[]),
            (
                &["/w/one/app", "/w/two/app", "/w/two/app2"],
                &[("/w/one/app", "one/app"), ("/w/two/app", "two/app")],
            ),
            // The whole path, where only that tells them apart.
            (&["/app", "/x/app"], &[("/app", "/app"), ("/x/app", "x/app")]),
            (
                &["/h/a/x/app", "/h/b/x/app"],
                &[("/h/a/x/app", "a/x/app"), ("/h/b/x/app", "b/x/app")],
            ),
        ];
        for (roots, want) in cases {
            let roots: BTreeSet<PathBuf> = roots.iter().map(PathBuf::from).collect();
            let want: BTreeMap<PathBuf, String> = want
                .iter()
                .map(|(root, label)| (PathBuf::from(root), (*label).to_string()))
                .collect();
            assert_eq!(distinct(&roots), want);
        }
    }
}
