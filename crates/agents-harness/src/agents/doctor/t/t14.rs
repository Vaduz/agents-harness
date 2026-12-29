//! T14: the executable permissions of files that are launched directly.

use std::collections::BTreeSet;
use std::path::Path;

use crate::agents::doctor::common::cell::note_not_checked;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::spawn::run;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Form, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::row::{Origin, Row, skipped};
use crate::agents::doctor::words::{list, sentences};
use crate::data::{PACKAGE_DIR, PACKAGE_PREFIX};
use crate::delivery;
use crate::here;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// The locations that T14 looks at (prefixes of tree paths in the harness repository): the package, and the decision
/// tables and development tools.
const T14_PLACES: [&str; 2] = [PACKAGE_PREFIX, "tests/"];

static LEDGER_MATCHES: Decl = Decl {
    id: "ledger.matches",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t14.cond.ledger_matches",
            "配布するファイルの一覧（harness-delivery.toml）の executable と、git の index の mode が一致する"
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Only(Form::Harness),
};

static SHEBANG_MATCHES: Decl = Decl {
    id: "shebang.matches",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t14.cond.shebang_matches",
            "{package} と {tests} の下で、shebang のあるファイルには実行権限があり、実行権限のあるファイルには shebang がある",
            package = T14_PLACES[0],
            tests = T14_PLACES[1]
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Only(Form::Harness),
};

/// The declarations of T14, in the order they are shown. The invocation cell has none: it is never checked.
pub static DECLS: &[&Decl] = &[&LEDGER_MATCHES, &SHEBANG_MATCHES];

/// The mode of each file in the git index, and the files whose shebang and mode disagree.
struct ModeScan {
    /// (path, mode) in the order of first appearance.
    modes: Vec<(String, String)>,
    /// Files with a shebang and without the executable permission.
    without_exec: Vec<String>,
    /// Files with the executable permission and without a shebang.
    without_shebang: Vec<String>,
}

/// Why the invocation cell is never checked: an executable permission has no behavior to run.
fn invocation_reason() -> String {
    msg!(
        "doctor.t14.not_checked_invocation",
        "実行権限は、実行して確認するものが無い（配布したファイルの実行権限は、配布するファイルの一覧と sync --check（T10）が点検する）"
    )
}

/// The row for when `git ls-files` did not end in time. Every cell reads the index (the ledger is compared with the modes in
/// it), so no cell can be checked, and a row with no checked cell is a `defect` (T03 reports it). It is not `skipped`: the
/// item is in the scope of this clone. Each cell says why in `notCheckedHere` (the timeout for the first two, the usual reason
/// for the invocation cell), and the row has no remediation (waiting does not fix it).
fn timed_out_row(origin: Origin) -> Row {
    const SHOWN: &str = "git ls-files -s -z";
    let mut draft = Draft::new(DECLS);
    draft.put_timed_out(&LEDGER_MATCHES, "", SHOWN);
    draft.put_timed_out(&SHEBANG_MATCHES, "", SHOWN);
    note_not_checked(&mut draft.evidence, "invocation", invocation_reason());
    draft.row("T14", origin)
}

/// The row for when the index of git cannot be read: the configured and installed cells fail (what they check cannot be
/// read), and the invocation cell stays not checked. Up to 200 characters of `stderr` go into the evidence.
fn no_index_row(stderr: &str, origin: Origin) -> Row {
    let mut evidence = J::obj();
    let error: String = stderr.trim().chars().take(200).collect();
    evidence.set("error", error.as_str());
    note_not_checked(&mut evidence, "invocation", invocation_reason());
    let reason = msg!(
        "doctor.t14.cond.no_index",
        "git の index が読めない: {error}",
        error = error
    );
    let mut conds = Conds::new(DECLS);
    conds.put(&LEDGER_MATCHES, "", Outcome::Fail, reason.as_str());
    conds.put(&SHEBANG_MATCHES, "", Outcome::Fail, reason);
    Row::new("T14", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.t14.no_index",
            "git の index を読めない（git のリポジトリの中で実行する）"
        ))
}

/// The path and the mode of one entry of `git ls-files -s -z`. None for an entry without a path and for a mode that is
/// not a regular file (100644 or 100755).
fn index_entry(entry: &str) -> Option<(&str, &str)> {
    let (meta, rel) = entry.split_once('\t').unwrap_or((entry, ""));
    let mode = meta.split(' ').next().unwrap_or("");
    (!rel.is_empty() && (mode == "100644" || mode == "100755")).then_some((rel, mode))
}

/// Records the mode of `rel`. For a path that has appeared already, the later mode replaces the earlier one.
fn record_mode(modes: &mut Vec<(String, String)>, rel: &str, mode: &str) {
    match modes.iter_mut().find(|(known, _)| known == rel) {
        Some(slot) => slot.1 = mode.to_string(),
        None => modes.push((rel.to_string(), mode.to_string())),
    }
}

/// Whether the file starts with `#!`. None if it cannot be opened.
fn has_shebang(path: &Path) -> Option<bool> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut head = [0u8; 2];
    let mut got = 0;
    while got < 2 {
        match file.read(&mut head[got..]) {
            Ok(0) | Err(_) => break,
            Ok(n) => got += n,
        }
    }
    Some(got == 2 && head == *b"#!")
}

/// Reads the output of `git ls-files -s -z` and checks the shebang of each file under `root` against its mode. A file
/// that cannot be opened is recorded in `modes` and left out of the two lists.
fn scan_index(stdout: &str, root: &Path) -> ModeScan {
    let mut scan = ModeScan {
        modes: Vec::new(),
        without_exec: Vec::new(),
        without_shebang: Vec::new(),
    };
    for entry in stdout.split('\0') {
        let Some((rel, mode)) = index_entry(entry) else {
            continue;
        };
        record_mode(&mut scan.modes, rel, mode);
        let Some(shebang) = has_shebang(&root.join(rel)) else {
            continue;
        };
        if shebang && mode == "100644" {
            scan.without_exec.push(rel.to_string());
        } else if !shebang && mode == "100755" {
            scan.without_shebang.push(rel.to_string());
        }
    }
    scan
}

/// (destination, path in the clone) of each delivered file, and the destinations the list declares executable.
type Delivered = (Vec<(String, String)>, BTreeSet<String>);

/// The files that the list of delivered files delivers, as (destination, path in the clone), sorted, and the destinations
/// the list declares executable. The list is read from the package of this clone (`delivery::list::ledger_in_tree`). The reason if
/// the list cannot be read (a wrong form, a row that lacks a key, a missing file) or delivers nothing (an empty file; the
/// list of the harness repository always delivers something, the same as the translations check reads it): the caller fails
/// the ledger condition with it instead of comparing against nothing.
fn delivered_in_tree(root: &Path) -> Result<Delivered, String> {
    let package = root.join(PACKAGE_DIR);
    let ledger = delivery::list::ledger_in_tree(&package)?;
    if ledger.deliver.is_empty() {
        return Err(msg!(
            "doctor.t14.no_deliver",
            "配布するもの（[[deliver]]）が 1 つも無い"
        ));
    }
    let mut files: Vec<(String, String)> = delivery::list::delivered_files_in_tree(&ledger, &package)
        .into_iter()
        .map(|(dest, source)| (dest, format!("{PACKAGE_DIR}/{source}")))
        .collect();
    files.sort();
    Ok((files, ledger.executable.into_iter().collect()))
}

/// The places where executable in the list of delivered files and the mode of the actual file disagree. A file whose
/// mode is not in the index is skipped. An entry of `runnable` that is not delivered is also listed.
fn ledger_mismatches(
    files: &[(String, String)],
    modes: &[(String, String)],
    runnable: &BTreeSet<String>,
) -> Vec<String> {
    let mode_of = |rel: &str| {
        modes
            .iter()
            .find(|(known, _)| known == rel)
            .map(|(_, mode)| mode.as_str())
    };
    let mut problems = Vec::new();
    for (dest, rel) in files {
        let Some(mode) = mode_of(rel) else { continue };
        let listed = runnable.contains(dest);
        if (mode == "100755") != listed {
            problems.push(if listed {
                msg!(
                    "doctor.t14.mode_listed",
                    "{dest}（元のファイル {rel} の mode {mode}・一覧にある）",
                    dest = dest,
                    rel = rel,
                    mode = mode
                )
            } else {
                msg!(
                    "doctor.t14.mode_unlisted",
                    "{dest}（元のファイル {rel} の mode {mode}・一覧に無い）",
                    dest = dest,
                    rel = rel,
                    mode = mode
                )
            });
        }
    }
    for dest in runnable {
        if !files.iter().any(|(known, _)| known == dest) {
            problems.push(msg!(
                "doctor.t14.not_delivered",
                "{dest}（一覧にあるのに配布しない）",
                dest = dest
            ));
        }
    }
    problems
}

/// The places where the list and the modes disagree, or the reason the list could not be read.
type LedgerProblems = Result<Vec<String>, String>;

/// The remediation: one sentence for each kind of problem, with up to 5 paths each.
fn t14_remediation(scan: &ModeScan, ledger_problems: &LedgerProblems) -> String {
    let mut fixes = Vec::new();
    if !scan.without_exec.is_empty() {
        fixes.push(msg!(
            "doctor.t14.without_exec",
            "shebang があるのに実行権限が無い。直接起動するファイルなら実行権限を付け（git update-index --chmod=+x）、ほかから読み込むコンポーネントなら shebang を削除する: {paths}",
            paths = head(&scan.without_exec)
        ));
    }
    if !scan.without_shebang.is_empty() {
        fixes.push(msg!(
            "doctor.t14.without_shebang",
            "実行権限があるのに shebang が無い。直接起動するファイルなら shebang を付け、ほかから読み込むコンポーネントなら実行権限を外す（git update-index --chmod=-x）: {paths}",
            paths = head(&scan.without_shebang)
        ));
    }
    match ledger_problems {
        Ok(problems) if !problems.is_empty() => fixes.push(msg!(
            "doctor.t14.ledger_mismatch",
            "配布するファイルの一覧（harness-delivery.toml）の executable と、元のファイルの mode が一致しない: {paths}",
            paths = head(problems)
        )),
        Ok(_) => {}
        Err(_) => fixes.push(msg!(
            "doctor.t14.ledger_unreadable",
            "配布するファイルの一覧（harness-delivery.toml）を読める形に直す（読めない理由は「設定」に出ている）"
        )),
    }
    sentences(&fixes)
}

/// The row of the result: the first cell is the list of delivered files, the second is the shebangs, the third is not
/// checked (the reason is in `notCheckedHere`). A list that could not be read fails the first cell with the reason (and
/// `ledgerError` in the evidence); the second cell does not depend on the list.
fn result_row(scan: &ModeScan, ledger_problems: &LedgerProblems, origin: Origin) -> Row {
    let mut evidence = J::obj();
    evidence
        .set("checked", scan.modes.len())
        .set("places", J::strings(&T14_PLACES))
        .set("shebangWithoutExec", scan.without_exec.clone())
        .set("execWithoutShebang", scan.without_shebang.clone())
        .set("executableMismatch", ledger_problems.clone().unwrap_or_default());
    if let Err(error) = ledger_problems {
        evidence.set("ledgerError", error.as_str());
    }
    note_not_checked(&mut evidence, "invocation", invocation_reason());
    let mut conds = Conds::new(DECLS);
    match ledger_problems {
        Ok(problems) => conds.put(
            &LEDGER_MATCHES,
            "",
            if problems.is_empty() {
                Outcome::Pass
            } else {
                Outcome::Fail
            },
            head(problems),
        ),
        Err(error) => conds.put(
            &LEDGER_MATCHES,
            "",
            Outcome::Fail,
            msg!(
                "doctor.t14.cond.ledger_unreadable",
                "配布するファイルの一覧（harness-delivery.toml）が読めない: {error}",
                error = error
            ),
        ),
    }
    conds.put(&SHEBANG_MATCHES, "", shebang_outcome(scan), shebang_reason(scan));
    Row::new("T14", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(t14_remediation(scan, ledger_problems))
}

/// Whether the shebangs and the modes agree in the scan.
fn shebang_outcome(scan: &ModeScan) -> Outcome {
    if scan.without_exec.is_empty() && scan.without_shebang.is_empty() {
        Outcome::Pass
    } else {
        Outcome::Fail
    }
}

/// The reason of the shebang condition: the files that disagree, up to 5 of each kind (empty when they agree).
fn shebang_reason(scan: &ModeScan) -> String {
    let mut parts = Vec::new();
    if !scan.without_exec.is_empty() {
        parts.push(msg!(
            "doctor.t14.cond.without_exec",
            "shebang があるのに実行権限が無い: {paths}",
            paths = head(&scan.without_exec)
        ));
    }
    if !scan.without_shebang.is_empty() {
        parts.push(msg!(
            "doctor.t14.cond.without_shebang",
            "実行権限があるのに shebang が無い: {paths}",
            paths = head(&scan.without_shebang)
        ));
    }
    sentences(&parts)
}

/// Up to 5 of the items, joined.
fn head(items: &[String]) -> String {
    list(&items.iter().take(5).collect::<Vec<_>>())
}

/// T14: executable permissions of files that are launched directly. It checks that the shebangs and the mode in the git
/// index agree, and that executable in the list of delivered files agrees with the mode of the actual file. `skipped` in
/// a derived repository.
///
/// The conditions, by cell. Configured: `ledger.matches`. Installed: `shebang.matches`. Invocation: none (never checked, with the
/// reason in evidence). An index that cannot be read fails both with the error as the reason; one that did not end in time leaves
/// both not checked. The stages: read the index (`scan_index`), expand the list of delivered files
/// (`delivered_in_tree`), compare it with the modes (`ledger_mismatches`), and build the row (`result_row`).
pub fn check_t14() -> Vec<Row> {
    if !is_harness() {
        return vec![skipped(
            "T14",
            &msg!(
                "doctor.t14.package",
                "配布したファイルの実行権限は、配布するファイルの一覧（executable）と sync --check（T10）が点検する"
            ),
            None,
            here!("check_t14"),
        )];
    }
    let origin = here!("check_t14");
    let root = root();
    let mut argv = vec!["git", "ls-files", "-s", "-z", "--"];
    argv.extend(T14_PLACES);
    let out = run(&argv, root);
    if out.timed_out {
        return vec![timed_out_row(origin)];
    }
    if out.code != 0 {
        return vec![no_index_row(&out.stderr, origin)];
    }
    let scan = scan_index(&out.stdout, root);
    let ledger_problems =
        delivered_in_tree(root).map(|(files, runnable)| ledger_mismatches(&files, &scan.modes, &runnable));
    vec![result_row(&scan, &ledger_problems, origin)]
}

#[cfg(test)]
mod tests {
    use super::{ModeScan, index_entry, ledger_mismatches, no_index_row, record_mode, result_row, timed_out_row};
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, Row, State, UNCHECKED, item_state};
    use crate::here;
    use crate::pyjson::value::Json as J;
    use std::collections::BTreeSet;

    fn pair(a: &str, b: &str) -> (String, String) {
        (a.to_string(), b.to_string())
    }

    #[test]
    fn an_entry_of_a_regular_file_gives_its_path_and_mode() {
        assert_eq!(index_entry("100755 abc 0\tsrc/a.sh"), Some(("src/a.sh", "100755")));
        assert_eq!(index_entry("100644 abc 0\ta.txt"), Some(("a.txt", "100644")));
    }

    #[test]
    fn an_entry_without_a_path_or_with_another_mode_is_skipped() {
        assert_eq!(index_entry(""), None);
        assert_eq!(index_entry("100644 abc 0\t"), None);
        assert_eq!(index_entry("120000 abc 0\tlink"), None);
        assert_eq!(index_entry("160000 abc 0\tsub"), None);
    }

    #[test]
    fn a_later_mode_replaces_the_earlier_one_for_the_same_path() {
        let mut modes = Vec::new();
        record_mode(&mut modes, "a", "100644");
        record_mode(&mut modes, "b", "100644");
        record_mode(&mut modes, "a", "100755");
        assert_eq!(modes, vec![pair("a", "100755"), pair("b", "100644")]);
    }

    #[test]
    fn modes_that_agree_with_the_list_give_no_problem() {
        let files = vec![pair("bin/run", "pkg/run"), pair("doc.md", "pkg/doc.md")];
        let modes = vec![pair("pkg/run", "100755"), pair("pkg/doc.md", "100644")];
        let runnable = BTreeSet::from(["bin/run".to_string()]);
        assert!(ledger_mismatches(&files, &modes, &runnable).is_empty());
    }

    #[test]
    fn a_mode_that_disagrees_with_the_list_is_a_problem_in_each_direction() {
        let files = vec![pair("bin/run", "pkg/run"), pair("doc.md", "pkg/doc.md")];
        let modes = vec![pair("pkg/run", "100644"), pair("pkg/doc.md", "100755")];
        let runnable = BTreeSet::from(["bin/run".to_string()]);
        assert_eq!(ledger_mismatches(&files, &modes, &runnable).len(), 2);
    }

    #[test]
    fn a_file_without_a_mode_is_skipped_and_an_undelivered_entry_is_a_problem() {
        let files = vec![pair("bin/run", "pkg/run")];
        let runnable = BTreeSet::from(["bin/run".to_string()]);
        assert!(ledger_mismatches(&files, &[], &runnable).is_empty());
        let runnable = BTreeSet::from(["bin/gone".to_string()]);
        assert_eq!(ledger_mismatches(&files, &[], &runnable).len(), 1);
    }

    // The invocation cell is never checked and always has a reason, whether the index could be read or not; an index that
    // cannot be read fails the two cells that need it, with a remediation (falsifying: a result with no reason for the
    // invocation cell fails T03; passing: the two rows below have it).
    #[test]
    fn the_invocation_cell_is_never_checked_and_an_unreadable_index_fails_the_other_two() {
        let scan = ModeScan {
            modes: Vec::new(),
            without_exec: Vec::new(),
            without_shebang: Vec::new(),
        };
        let row = result_row(&scan, &Ok(vec![]), here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, PASS, UNCHECKED));
        assert!(
            row.evidence
                .get(NOT_CHECKED)
                .and_then(|part| part.get("invocation"))
                .is_some()
        );
        let row = no_index_row("fatal: not a git repository", here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, FAIL, UNCHECKED));
        assert!(!row.remediation.is_empty());
        assert!(
            row.evidence
                .get(NOT_CHECKED)
                .and_then(|part| part.get("invocation"))
                .is_some()
        );
        let scan = ModeScan {
            modes: Vec::new(),
            without_exec: vec!["a.sh".to_string()],
            without_shebang: Vec::new(),
        };
        let row = result_row(&scan, &Ok(vec!["x".to_string()]), here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, FAIL, UNCHECKED));
        assert!(!row.remediation.is_empty());
    }

    #[test]
    fn a_timeout_leaves_no_checked_cell_and_says_why_in_every_cell() {
        // Every cell reads the index, so the row has no checked cell: a defect (T03 reports it), with the reason of each
        // cell and no remediation. Pair: the row for an index that cannot be read has two failed cells.
        let row = timed_out_row(here!("test"));
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (UNCHECKED, UNCHECKED, UNCHECKED)
        );
        assert_eq!(item_state(&row), State::Defect);
        assert!(row.remediation.is_empty());
        assert_eq!(row.evidence.get("timedOut"), Some(&J::Bool(true)));
        let reasons = row.evidence.get(NOT_CHECKED).expect("notCheckedHere");
        for cell in ["configured", "installed", "invocation"] {
            assert!(reasons.get(cell).is_some(), "{cell} has no reason");
        }
        let no_index = no_index_row("fatal: not a git repository", here!("test"));
        assert!(no_index.evidence.get("timedOut").is_none());
    }

    // Each cell has the condition of its own check, so that a failed condition is the only one that is not `pass`. Failing
    // example: a mode of the delivery list that disagrees fails only the ledger condition (the shebangs agree), and a shebang
    // without the permission fails only the shebang condition. Passing example: both agree. An index that cannot be read fails
    // both with the error as the reason, and a timeout leaves both not checked with the process as the reason.
    #[test]
    fn each_condition_fails_alone_and_an_unread_index_puts_its_reason_on_both() {
        let outcomes = |row: &Row| -> Vec<(String, Outcome)> {
            row.conditions
                .iter()
                .map(|condition| (condition.id.clone(), condition.outcome))
                .collect()
        };
        let agree = ModeScan {
            modes: Vec::new(),
            without_exec: Vec::new(),
            without_shebang: Vec::new(),
        };
        let row = result_row(&agree, &Ok(vec![]), here!("test"));
        assert_eq!(
            outcomes(&row),
            [
                ("ledger.matches".to_string(), Outcome::Pass),
                ("shebang.matches".to_string(), Outcome::Pass)
            ]
        );
        assert!(row.conditions.iter().all(|condition| condition.reason.is_empty()));
        let row = result_row(
            &agree,
            &Ok(vec!["x（実体 y の mode 100644・一覧に在る）".to_string()]),
            here!("test"),
        );
        assert_eq!(
            outcomes(&row),
            [
                ("ledger.matches".to_string(), Outcome::Fail),
                ("shebang.matches".to_string(), Outcome::Pass)
            ]
        );
        assert!(row.conditions[0].reason.contains("mode 100644"));
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, PASS, UNCHECKED));
        let bare = ModeScan {
            modes: Vec::new(),
            without_exec: vec!["a.sh".to_string()],
            without_shebang: vec!["b.txt".to_string()],
        };
        let row = result_row(&bare, &Ok(vec![]), here!("test"));
        assert_eq!(
            outcomes(&row),
            [
                ("ledger.matches".to_string(), Outcome::Pass),
                ("shebang.matches".to_string(), Outcome::Fail)
            ]
        );
        assert!(row.conditions[1].reason.contains("a.sh") && row.conditions[1].reason.contains("b.txt"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, FAIL, UNCHECKED));
        // An unreadable list fails only the ledger condition, with the reason and a remediation; the shebang condition is judged.
        let row = result_row(&agree, &Err("missing field `to`".to_string()), here!("test"));
        assert_eq!(
            outcomes(&row),
            [
                ("ledger.matches".to_string(), Outcome::Fail),
                ("shebang.matches".to_string(), Outcome::Pass)
            ]
        );
        assert!(row.conditions[0].reason.contains("missing field `to`"));
        assert_eq!(
            row.evidence.get("ledgerError"),
            Some(&J::Str("missing field `to`".to_string()))
        );
        assert!(!row.remediation.is_empty());
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, PASS, UNCHECKED));
        let row = no_index_row("fatal: not a git repository", here!("test"));
        assert!(
            row.conditions
                .iter()
                .all(|condition| condition.outcome == Outcome::Fail)
        );
        assert!(row.conditions.iter().all(|c| c.reason.contains("not a git repository")));
        let row = timed_out_row(here!("test"));
        assert!(row.conditions.iter().all(|c| c.outcome == Outcome::NotChecked));
        assert!(row.conditions.iter().all(|c| c.reason.contains("git ls-files -s -z")));
    }
}
