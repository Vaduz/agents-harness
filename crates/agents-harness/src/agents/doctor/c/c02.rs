//! C02: the shared entities of hooks and skills.

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::spawn::tracked;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::row::{NOT_CHECKED, Row};
use crate::agents::doctor::words::{list, notes};
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};
use std::path::Path;

use super::files::resolve;

/// The symlinks in the list of delivered files (location to create -> target relative to the root).
fn delivered_symlinks() -> Vec<(String, String)> {
    use crate::pypath::{dirname, join, normpath};
    let Ok(ledger) = crate::delivery::list::ledger() else {
        return Vec::new();
    };
    ledger
        .symlink
        .iter()
        .filter(|(to, target)| !to.is_empty() && !target.is_empty())
        .map(|(to, target)| (to.clone(), normpath(&join(dirname(to), target))))
        .collect()
}

/// The symlinks C02 expects: the three fixed ones in the harness repository (`harness`), the symlinks of the list of
/// delivered files otherwise. (link location, target relative to the root.)
fn expected_links(harness: bool) -> Vec<(String, String)> {
    if harness {
        [
            (".claude/skills", concat!(crate::data::package_dir!(), "/skills")),
            (".agents/skills", concat!(crate::data::package_dir!(), "/skills")),
            (".codex/hooks.json", ".agents/hooks.json"),
        ]
        .iter()
        .map(|(link, want)| ((*link).to_string(), (*want).to_string()))
        .collect()
    } else {
        delivered_symlinks()
    }
}

/// What was found at one link location: whether it is a symlink, whether it resolves to the wanted target, and the
/// resolved target (empty if it is not a symlink).
struct LinkState {
    is_symlink: bool,
    resolves: bool,
    target: String,
}

/// Looks at `link` under `root`: it resolves only if it is a symlink whose real target exists and is the same as the
/// real form of `want` under `root`.
fn link_state(root: &Path, link: &str, want: &str) -> LinkState {
    let path = root.join(link);
    let is_symlink = std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.file_type().is_symlink());
    if !is_symlink {
        return LinkState {
            is_symlink,
            resolves: false,
            target: String::new(),
        };
    }
    let found = resolve(&path);
    let resolves = found.exists() && found == resolve(&root.join(want));
    LinkState {
        is_symlink,
        resolves,
        target: found.display().to_string(),
    }
}

/// What was found at each link location, in the order of `links`.
fn link_states(root: &Path, links: &[(String, String)]) -> Vec<LinkState> {
    links.iter().map(|(link, want)| link_state(root, link, want)).collect()
}

/// Whether there are links and every one is a symlink that resolves (false if there are no links).
fn all_resolve(states: &[LinkState]) -> bool {
    !states.is_empty() && states.iter().all(|state| state.is_symlink && state.resolves)
}

/// The evidence of each link (keyed by the link location).
fn links_evidence(links: &[(String, String)], states: &[LinkState]) -> J {
    let mut evidence = J::obj();
    for ((link, _), state) in links.iter().zip(states) {
        let mut row = J::obj();
        row.set("isSymlink", state.is_symlink)
            .set("resolves", state.resolves)
            .set("target", state.target.as_str());
        evidence.set(link, row);
    }
    evidence
}

/// What asking git whether each link is tracked came to: whether each link is tracked (keyed by the link location; null
/// when git did not end in time), the links that are not tracked, sorted, and the first process that did not end in time
/// (None when every answer came).
struct TrackedLinks {
    tracked: J,
    untracked: Vec<String>,
    timed_out: Option<String>,
}

/// Asks, for each link, whether git tracks it. `is_tracked` answers for one location (`Err` with the process as the reader
/// would type it for a git that did not end in time: not known, so the link is not counted as untracked).
fn tracked_evidence(links: &[(String, String)], is_tracked: impl Fn(&str) -> Result<bool, String>) -> TrackedLinks {
    let mut tracked_links = J::obj();
    let mut untracked = Vec::new();
    let mut timed_out = None;
    for (link, _) in links {
        match is_tracked(link) {
            Ok(yes) => {
                tracked_links.set(link, yes);
                if !yes {
                    untracked.push(link.clone());
                }
            }
            Err(shown) => {
                tracked_links.set(link, J::Null);
                timed_out.get_or_insert(shown);
            }
        }
    }
    untracked.sort();
    TrackedLinks {
        tracked: tracked_links,
        untracked,
        timed_out,
    }
}

static LINKS_TRACKED: Decl = Decl {
    id: "links.tracked",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c02.cond.tracked",
            "必要な symlink をすべて git が追跡している（追跡していない symlink は clone した先に無い）"
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static LINKS_RESOLVE: Decl = Decl {
    id: "links.resolve",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c02.cond.resolve",
            "必要な symlink が 1 つ以上あり、すべてが symlink で、リンク先が正しく、存在する"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The declarations of C02, in the order they are shown.
pub static DECLS: &[&Decl] = &[&LINKS_TRACKED, &LINKS_RESOLVE];

/// The condition of the configured cell: fail if some link is untracked (that stands whatever the other answers were, and the
/// reason names them), otherwise not checked if some answer did not come in time (recorded in the evidence of `draft`), otherwise pass.
fn put_tracked(draft: &mut Draft, untracked: &[String], timed_out: Option<&str>) {
    match timed_out {
        _ if !untracked.is_empty() => draft.conds.put(&LINKS_TRACKED, "", Outcome::Fail, list(untracked)),
        Some(shown) => {
            draft.put_timed_out(&LINKS_TRACKED, "", shown);
        }
        None => draft.conds.put(&LINKS_TRACKED, "", Outcome::Pass, ""),
    }
}

/// The condition of the installed cell: there is a link, and every one is a symlink that resolves. The reason names the links
/// that do not (or says that none is expected).
fn put_resolve(conds: &mut Conds, links: &[(String, String)], states: &[LinkState]) {
    if all_resolve(states) {
        conds.put(&LINKS_RESOLVE, "", Outcome::Pass, "");
        return;
    }
    let bad: Vec<&str> = links
        .iter()
        .zip(states)
        .filter(|(_, state)| !(state.is_symlink && state.resolves))
        .map(|((link, _), _)| link.as_str())
        .collect();
    let reason = if bad.is_empty() {
        msg!("doctor.c02.cond.no_links", "必要な symlink が 1 つも無い")
    } else {
        list(&bad)
    };
    conds.put(&LINKS_RESOLVE, "", Outcome::Fail, reason);
}

/// The reasons for what C02 cannot check (the evidence under `NOT_CHECKED`).
fn not_checked_reasons() -> J {
    let mut reasons = J::obj();
    reasons.set(
        "invocation",
        msg!(
            "doctor.c02.host_only",
            "ホストが内部で何を読み込むかは、外から確認できない（フックの起動は C04-claude と C04-codex、skill の書式は C03、Claude Code が guard を呼ぶかは H04（--with-ai）が点検する）"
        ),
    );
    reasons
}

/// The problem sentences: the untracked links, and (if the links are not all sound) how to make them so, which
/// depends on whether this is the harness repository (`harness`) and whether the list of links could be read. If there
/// is no problem, the list is empty (what the check cannot see is in `notCheckedHere`, not a task for the user).
fn problem_lines(harness: bool, links: &[(String, String)], ok: bool, untracked: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if !untracked.is_empty() {
        problems.push(msg!(
            "doctor.c02.untracked",
            "git が追跡していない symlink がある（clone した先に無い）: {links}。symlink が正しい状態になったら git add する",
            links = list(untracked)
        ));
    }
    if !ok {
        problems.push(if harness {
            msg!(
                "doctor.c02.harness_links",
                "`.claude/skills` と `.agents/skills` を src/agents_harness/skills/ への symlink にし、`.codex/hooks.json` を `.agents/hooks.json` への symlink にする（`.codex` は通常のディレクトリ）"
            )
        } else if links.is_empty() {
            msg!(
                "doctor.c02.ledger_unreadable",
                "配布するファイルの一覧（harness-delivery.toml）が読めない（ハーネスの package が壊れている。harness sync --to で別のバージョンに替えるか、ハーネスのリポジトリに報告する）"
            )
        } else {
            let names: Vec<&str> = links.iter().map(|(link, _)| link.as_str()).collect();
            msg!(
                "doctor.c02.make_links",
                "harness sync を実行して、{links} を配布するファイルの一覧のとおりの symlink にする",
                links = list(&names)
            )
        });
    }
    problems
}

/// C02: whether `.claude/skills` and `.codex/hooks.json` are symlinks to the corresponding locations under `.agents/`.
/// The steps, in order: the symlinks expected (`expected_links`), what each one is (`links_evidence`), whether git
/// tracks each (`tracked_evidence`), what cannot be checked (`not_checked_reasons`), the problem sentences
/// (`problem_lines`), then the one row.
pub fn check_c02() -> Vec<Row> {
    let origin = here!("check_c02");
    let harness = is_harness();
    let links = expected_links(harness);
    let states = link_states(root(), &links);
    let ok = all_resolve(&states);
    let mut draft = Draft::of(Conds::new(DECLS), links_evidence(&links, &states));
    let TrackedLinks {
        tracked: tracked_links,
        untracked,
        timed_out,
    } = tracked_evidence(&links, tracked);
    draft
        .evidence
        .set("tracked", tracked_links)
        .set(NOT_CHECKED, not_checked_reasons());
    put_tracked(&mut draft, &untracked, timed_out.as_deref());
    put_resolve(&mut draft.conds, &links, &states);
    let problems = problem_lines(harness, &links, ok, &untracked);
    vec![draft.row("C02", origin).remediation(notes(&problems))]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::common::cell::verdict;
    use crate::agents::doctor::row::{UNCHECKED, Verdict};
    use crate::test_support::strings;

    /// The value of the configured cell from its condition, and what it leaves in `evidence`.
    fn configured_cell(untracked: &[String], timed_out: Option<&str>, evidence: &mut J) -> Verdict {
        let mut draft = Draft::of(Conds::new(DECLS), std::mem::replace(evidence, J::obj()));
        put_tracked(&mut draft, untracked, timed_out);
        *evidence = draft.evidence;
        draft.conds.verdict("configured")
    }

    fn pair(link: &str, want: &str) -> (String, String) {
        (link.to_string(), want.to_string())
    }

    // The harness repository expects its three fixed symlinks, in this order.
    #[test]
    fn the_harness_expects_three_fixed_links() {
        let links = expected_links(true);
        let places: Vec<&str> = links.iter().map(|(link, _)| link.as_str()).collect();
        assert_eq!(places, [".claude/skills", ".agents/skills", ".codex/hooks.json"]);
        assert_eq!(links[2].1, ".agents/hooks.json");
    }

    // A link resolves only if it is a symlink to the wanted target. A pair of examples per way of not resolving: a path
    // that does not exist, a regular file, a symlink to somewhere else, a symlink whose target does not exist, and the
    // symlink that resolves.
    #[test]
    fn a_link_resolves_only_to_the_wanted_target() {
        let dir = crate::tempdir::TempDir::new("c02-link").expect("temp directory");
        let root = &dir.path;
        std::fs::write(root.join("want"), "x").expect("write");
        std::fs::write(root.join("other"), "x").expect("write");
        std::fs::write(root.join("plain"), "x").expect("write");
        std::os::unix::fs::symlink("want", root.join("good")).expect("symlink");
        std::os::unix::fs::symlink("other", root.join("wrong")).expect("symlink");
        std::os::unix::fs::symlink("nowhere", root.join("dangling")).expect("symlink");

        let missing = link_state(root, "absent", "want");
        assert!(!missing.is_symlink && !missing.resolves && missing.target.is_empty());
        let plain = link_state(root, "plain", "want");
        assert!(!plain.is_symlink && !plain.resolves && plain.target.is_empty());
        let wrong = link_state(root, "wrong", "want");
        assert!(wrong.is_symlink && !wrong.resolves && wrong.target.ends_with("other"));
        let dangling = link_state(root, "dangling", "want");
        assert!(dangling.is_symlink && !dangling.resolves && dangling.target.ends_with("nowhere"));
        let good = link_state(root, "good", "want");
        assert!(good.is_symlink && good.resolves && good.target.ends_with("want"));
    }

    // With no links the evidence is empty and not ok; with links, ok only if every one resolves.
    #[test]
    fn links_are_ok_only_when_there_are_some_and_all_resolve() {
        let dir = crate::tempdir::TempDir::new("c02-links").expect("temp directory");
        let root = &dir.path;
        std::fs::write(root.join("want"), "x").expect("write");
        std::os::unix::fs::symlink("want", root.join("good")).expect("symlink");

        let evidence_and_ok = |links: &[(String, String)]| {
            let states = link_states(root, links);
            (links_evidence(links, &states), all_resolve(&states))
        };
        let (evidence, ok) = evidence_and_ok(&[]);
        assert!(!ok && evidence == J::obj());
        let (evidence, ok) = evidence_and_ok(&[pair("good", "want")]);
        assert!(ok);
        assert_eq!(
            evidence.get("good").and_then(|row| row.get("resolves")),
            Some(&J::from(true))
        );
        let (evidence, ok) = evidence_and_ok(&[pair("good", "want"), pair("absent", "want")]);
        assert!(!ok);
        assert_eq!(
            evidence.get("absent").and_then(|row| row.get("isSymlink")),
            Some(&J::from(false))
        );
    }

    // The untracked links are the ones the answer says no to, sorted; when all are tracked the list is empty.
    #[test]
    fn untracked_links_are_the_refused_ones_sorted() {
        let links = [pair("b", "t"), pair("a", "t"), pair("c", "t")];
        let refused = tracked_evidence(&links, |link| Ok(link == "c"));
        assert_eq!(refused.timed_out, None);
        assert_eq!(refused.untracked, strings(&["a", "b"]));
        assert_eq!(refused.tracked.get("c"), Some(&J::from(true)));
        assert_eq!(refused.tracked.get("a"), Some(&J::from(false)));
        assert!(tracked_evidence(&links, |_| Ok(true)).untracked.is_empty());
    }

    // A link whose answer did not come in time is neither tracked nor untracked: the evidence is null, it is not listed as
    // untracked, and the configured cell is not checked. An untracked link fails whatever the other answers were (a timeout
    // does not hide it). Failing example: one link refused, one timed out. Passing example: one timed out and the rest
    // answered yes.
    #[test]
    fn a_link_whose_answer_timed_out_is_not_untracked() {
        let links = [pair("a", "t"), pair("b", "t"), pair("c", "t")];
        let answer = |link: &str| match link {
            "a" => Ok(false),
            "b" => Err("git ls-files --error-unmatch -- b".to_string()),
            _ => Ok(true),
        };
        let answered = tracked_evidence(&links, answer);
        assert_eq!(answered.untracked, strings(&["a"]));
        assert_eq!(answered.tracked.get("b"), Some(&J::Null));
        assert_eq!(answered.timed_out.as_deref(), Some("git ls-files --error-unmatch -- b"));
        let mut evidence = J::obj();
        assert_eq!(
            configured_cell(&answered.untracked, answered.timed_out.as_deref(), &mut evidence),
            verdict(false)
        );
        assert_eq!(evidence.get("timedOut"), None);
        let slow = tracked_evidence(&links, |link| if link == "b" { answer(link) } else { Ok(true) });
        assert!(slow.untracked.is_empty());
        assert_eq!(
            configured_cell(&slow.untracked, slow.timed_out.as_deref(), &mut evidence),
            UNCHECKED
        );
        assert_eq!(evidence.get("timedOut"), Some(&J::from(true)));
        assert_eq!(configured_cell(&[], None, &mut J::obj()), verdict(true));
    }

    // Without a problem there is no sentence (no task is handed to the user); an untracked link, or a link that does not
    // resolve, is named. Which fix is named depends on the repository and on whether the list of links could be read.
    #[test]
    fn problem_lines_name_each_problem_and_are_empty_without_one() {
        let links = [pair(".claude/skills", "t")];
        assert!(problem_lines(false, &links, true, &[]).is_empty());

        let untracked = problem_lines(false, &links, true, &strings(&[".claude/skills"]));
        assert_eq!(untracked.len(), 1);
        assert!(untracked[0].contains(".claude/skills"));

        let unresolved = problem_lines(false, &links, false, &[]);
        assert_eq!(unresolved.len(), 1);
        assert!(unresolved[0].contains(".claude/skills"));

        let unreadable = problem_lines(false, &[], false, &[]);
        assert_eq!(unreadable.len(), 1);
        assert!(unreadable[0].contains("harness-delivery.toml"));

        let harness = problem_lines(true, &[], false, &strings(&["x"]));
        assert_eq!(harness.len(), 2);
        assert!(harness[1].contains(".agents/hooks.json") && !harness[1].contains("harness-delivery.toml"));
    }

    // The condition of the installed cell passes only when there is a link and every one resolves; the reason names the links that
    // do not, or says that none is expected. Failing examples: a regular file where a symlink is expected, and no link at all.
    #[test]
    fn the_installed_condition_names_the_links_that_do_not_resolve() {
        let dir = crate::tempdir::TempDir::new("c02-resolve").expect("temp directory");
        let root = &dir.path;
        std::fs::write(root.join("want"), "x").expect("write");
        std::os::unix::fs::symlink("want", root.join("good")).expect("symlink");
        std::fs::write(root.join("plain"), "x").expect("write");
        let installed = |links: &[(String, String)]| {
            let states = link_states(root, links);
            let mut conds = Conds::new(DECLS);
            put_resolve(&mut conds, links, &states);
            let list = conds.into_vec();
            (list[0].outcome, list[0].reason.clone())
        };
        assert_eq!(installed(&[pair("good", "want")]), (Outcome::Pass, String::new()));
        let (outcome, reason) = installed(&[pair("good", "want"), pair("plain", "want")]);
        assert_eq!(outcome, Outcome::Fail);
        assert!(reason.contains("plain") && !reason.contains("good"), "{reason}");
        let (outcome, reason) = installed(&[]);
        assert_eq!(outcome, Outcome::Fail);
        assert!(!reason.is_empty());
    }
}
