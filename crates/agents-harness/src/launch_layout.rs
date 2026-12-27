//! Where the layout of `harness start` is and which Workers it names: the path of the layout file (`layout_rel`) and the Worker numbers in its text (`worker_numbers`).
//!
//! `start` reads the layout to open the panes, `clone_place` reads it to decide the clone line-up, and `agents sync` reads the path of the repository's own layout, so it is a crate-root component
//! beside `launch`, which fills the `${AGENT_REPO_ROOT}` it counts (→ docs/decisions/architecture.md#配置のパスと-worker-の番号の読みは-crate-直下に置く). `layout_rel` reads the file system, so `crates/agents-harness/src/layering.rs` lists it
//! in `MACHINE_ROOTS`; `worker_numbers` is a pure function of its text. Reading the panes and writing the layout stay in `start`.

use std::path::Path;

use crate::launch::harness_dir;
use crate::pytext;

/// The repository's own layout. If a repository has this file, it is used instead of the harness's layout (→ docs/decisions/restart.md#tmux-の配置はハーネスの持ち物にする).
pub const OWN_REL: &str = ".config/tmuxp.yaml";

/// The path, from the root of the clone, of the layout that `start` reads: the repository's own `.config/tmuxp.yaml` if it exists, and otherwise the harness's layout
/// (in a derived repository `.agents/harness/tmuxp.yaml` delivered by sync, and in the harness repository `src/agents_harness/tmuxp.yaml`).
pub fn layout_rel(root: &Path) -> String {
    if root.join(OWN_REL).is_file() {
        OWN_REL.to_string()
    } else {
        format!("{}/tmuxp.yaml", harness_dir(root))
    }
}

/// The Worker numbers that the YAML names (the number after `${AGENT_REPO_ROOT}2`).
const WORKER_REF: &str = "${AGENT_REPO_ROOT}";

/// The digits that follow each `${AGENT_REPO_ROOT}` in a line. It is a scan by hand, not a regular expression: a regular expression keeps a cache per thread that used it until the
/// process ends, and the schedule delivery of `harness watch` calls this from a new thread every pass.
fn worker_refs(line: &str) -> impl Iterator<Item = &str> {
    line.split(WORKER_REF).skip(1).filter_map(|rest| {
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        (end > 0).then(|| &rest[..end])
    })
}

pub fn worker_numbers(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    // Comment lines are not read: the layouts of v2.26.x write `start_directory: ${AGENT_REPO_ROOT}2` in a comment, and a copy that someone edited
    // used to be read as a layout that names a Worker pane.
    for line in pytext::splitlines(text)
        .into_iter()
        .filter(|line| !pytext::strip(line).starts_with('#'))
    {
        for found in worker_refs(line) {
            let number = found.to_string();
            if !out.contains(&number) {
                out.push(number);
            }
        }
    }
    // Python's `sorted(set(...), key=int)`. So that numbers with many digits can be compared, compare by the digit count with leading 0s removed and then by the text.
    let key = |number: &String| {
        let digits = number.trim_start_matches('0');
        (digits.len(), digits.to_string())
    };
    out.sort_by_key(key);
    out
}

#[cfg(test)]
mod tests {
    //! Checks the Worker numbers read from a layout's text.
    use super::*;
    use crate::config::repo_root::{HARNESS_DIST, HARNESS_MARKER};
    use crate::tempdir::TempDir;

    #[test]
    fn the_layout_is_the_repositorys_own_if_it_has_one_and_otherwise_the_harnesss() {
        // (label, whether the root declares the harness repository, whether it has its own layout, expected path).
        // Failing examples: the own layout wins in both kinds of repository. Passing examples: without it, the harness's layout of that kind of repository.
        let rows: &[(&str, bool, bool, &str)] = &[
            (
                "a derived repository has its own layout",
                false,
                true,
                ".config/tmuxp.yaml",
            ),
            (
                "the harness repository has its own layout",
                true,
                true,
                ".config/tmuxp.yaml",
            ),
            (
                "a derived repository has no layout of its own",
                false,
                false,
                ".agents/harness/tmuxp.yaml",
            ),
            (
                "the harness repository has no layout of its own",
                true,
                false,
                "src/agents_harness/tmuxp.yaml",
            ),
        ];
        for (label, harness, own, want) in rows {
            let scratch = TempDir::new("launch-layout-").unwrap();
            let root = &scratch.path;
            if *harness {
                let marker = root.join(HARNESS_MARKER);
                std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
                std::fs::write(marker, format!("[package]\nname = \"{HARNESS_DIST}\"\n")).unwrap();
            }
            if *own {
                std::fs::create_dir_all(root.join(".config")).unwrap();
                std::fs::write(root.join(OWN_REL), "").unwrap();
            }
            assert_eq!(layout_rel(root), *want, "{label}");
        }
    }

    #[test]
    fn worker_numbers_come_from_the_layout() {
        let rows: &[(&str, &str, &[&str])] = &[
            (
                "picks up the numbers in ascending order",
                "${AGENT_REPO_ROOT}3 ${AGENT_REPO_ROOT}2",
                &["2", "3"],
            ),
            (
                "the same number only once",
                "${AGENT_REPO_ROOT}2 ${AGENT_REPO_ROOT}2",
                &["2"],
            ),
            // Failing examples: a reference with no digit, or a digit that is cut by a letter. Passing example: digits right after the reference, even when a letter follows.
            (
                "picks up only digits right after the reference",
                "${AGENT_REPO_ROOT}12ab ${AGENT_REPO_ROOT}x7 ${AGENT_REPO_ROOT}",
                &["12"],
            ),
            (
                "does not pick up a reference without a number",
                "${AGENT_REPO_ROOT} ${AGENT_REPO_NAME}2",
                &[],
            ),
            (
                "picks up 2 digits too",
                "${AGENT_REPO_ROOT}10 ${AGENT_REPO_ROOT}9",
                &["9", "10"],
            ),
            // Failing example: a comment line that names a Worker (the v2.26.x layout has one) is not a Worker pane. Passing example: the same text in a pane is.
            (
                "a number named in a comment line is not counted",
                "# 例: start_directory: ${AGENT_REPO_ROOT}2\n  # - start_directory: ${AGENT_REPO_ROOT}3\n",
                &[],
            ),
            (
                "with both a comment line and a pane, only the number of the pane is counted",
                "# 例: start_directory: ${AGENT_REPO_ROOT}2\n      - start_directory: ${AGENT_REPO_ROOT}4\n",
                &["4"],
            ),
        ];
        for (label, text, want) in rows {
            assert_eq!(worker_numbers(text), *want, "{label}");
        }
    }
}
