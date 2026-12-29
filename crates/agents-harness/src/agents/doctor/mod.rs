//! doctor (`harness doctor`).
//!
//! Reports "placed" and "works" separately. Each item has 3 cells (configured, installed, invocation), and each value
//! is one of pass, fail, missing, and not checked (`null` in `--json`); the item has one of the 6 states implemented,
//! defect, partial, missing, disabled, and skipped, derived from the cells (→
//! src/agents_harness/docs/checks.md#doctor-の観点と項目の状態). The meanings of the cells and values and how item ids are assigned
//! are in `description()` (the description shown by `--help`); the form of the output for people and the reasons for it are
//! in the description of `main`.
//!
//! - Items are registered in `ITEMS` (items.rs: the description and the setup section), in `TREE` (tree.rs: the parent and
//!   the severity), and in the lists of functions to run (`tasks()` and `dependent()` below).
//! - This file declares the modules and holds the order of the checks and the entry (`tasks()`, `dependent()`, `main()`); it
//!   re-exports nothing, and a caller names the file it uses (`row::Row`, `words::list`, `color::use_color`). The rest has
//!   one file per role: row.rs (the types of a row and the state of an item), words.rs (the names of cells, the marks, the
//!   severity words, and the separators), color.rs (whether to color and the colors), items.rs (the item table), tree.rs
//!   (the tree and the order items are shown in), refs.rs (the locations an item points at), render.rs (the lines of an
//!   item for people), summary.rs (the summary for people), collect.rs (running the checks, a function that panics, and
//!   the order rows are printed in), run.rs (the run and `--json`), and help.rs (`--help`). fixtures.rs holds the rows
//!   the unit tests share, and each role has the unit tests of its own.
//! - The T group is in t/, the C group is in c/, and the GH group is in gh/. t/ and c/ have one file per item (t/t01.rs,
//!   c/c12.rs, and so on; the checks that return several ids, such as C09 and C10, share an entry file, c/c09_c10.rs, whose
//!   children c09, c10, and repo are under c/c09_c10/), and a helper that two
//!   or more items of the group read is in a shared file of the group (c/launch.rs, c/files.rs, c/pre_commit.rs,
//!   c/tools.rs, t/py_repr.rs). The module file of each directory only declares the modules, so the registry below names
//!   the check functions by their files, as `c::c01::check_c01`. The checks of C16 to C19 and T04 are one function
//!   that returns the ids of both groups, so the entry is node.rs (the table of the checkers is read by t/t05.rs; the
//!   conditions, the run, and the rows are in node/). What the groups share (the
//!   clone's root, the runner of external processes, the pinned version's location, the decision tables, the settings)
//!   is in common/ (one file for each kind: spawn.rs, cell.rs, seed.rs, install.rs, settings.rs, and cases.rs); c/, gh/, and t/ do
//!   not read each other (→
//!   docs/decisions/doctor.md#doctor-の共有の小道具は-common-に置き-c-群t-群gh-群は互いを読まない).
//! - Items run in parallel; in the output for people, lines are printed in display order, one at a time, as soon as
//!   they can be printed (`Stream`).
//! - `--json` is a value that keeps insertion order (`Json` of pyjson, called `J` here), written with an indent of 2
//!   and without escaping to ASCII (`pyjson::dump::dumps_with`).
//! - If a function panics, a row stopped by an exception is returned for each item id that the function can return, and
//!   the other items keep running (→
//!   docs/decisions/doctor.md#doctor-は-1-項目の例外で全体を止めず項目ごとに理由つきの-unknown-にする).

pub mod c;
mod collect;
pub mod color;
pub mod common;
pub mod conditions;
pub mod gh;
pub mod h;
pub mod help;
mod items;
pub mod node;
mod refs;
mod render;
mod row;
mod run;
mod summary;
pub mod t;
mod tree;
pub(crate) mod words;

#[cfg(test)]
mod fixtures;

use collect::{Check, Dependent};

// --- Item order ----------------------------------------------------------------------------

/// Items that do not look at the results of other items. A list of (item ids it can return, function).
pub fn tasks() -> Vec<Check> {
    vec![
        (&["T01"], t::t01::check_t01),
        (&["T02"], t::t02::check_t02),
        (&["C01"], c::c01::check_c01),
        (&["C02"], c::c02::check_c02),
        (&["C03"], c::c03::check_c03),
        (&["C04-claude"], c::c04::check_c04_claude),
        (&["C04-codex"], c::c04::check_c04_codex),
        (&["C05"], c::c05::check_c05),
        (&["C06"], c::c06::check_c06),
        (&["C07"], c::c07::check_c07),
        (&["C08"], c::c08::check_c08),
        (&["C09", "C10"], c::c09_c10::check_c09_c10),
        (&["C11"], c::c11::check_c11),
        (&["C12"], c::c12::check_c12),
        (&["C13"], c::c13::check_c13),
        (&["C16", "C17", "C18", "C19", "T04"], node::check_node_checks),
        (&["GH"], gh::alerts::check_gh),
        (&["GH-token"], gh::token::check_gh_token),
        (&["C23"], c::c23::check_c23),
        (&["C21"], c::c21::check_docs),
        (&["T06"], t::t06::check_markup),
        (&["T07"], t::t07::check_doc_claims),
        (&["T08"], t::t08::check_t08),
        (&["T10"], t::t10::check_t10),
        (&["T13"], t::t13::check_t13),
        (&["T14"], t::t14::check_t14),
        (&["T15"], t::t15::check_t15),
        (&["T16"], t::t16::check_t16),
        (&["T17"], t::t17::check_t17),
        (&["T18"], t::t18::check_t18),
        (&["T09"], t::t09::check_t09),
        (&["T05"], t::t05::check_t05),
        (&["C24"], c::c24::check_c24),
        (&["C25"], c::c25::check_c25),
        (&["C30"], c::c30::check_c30),
        (&["C31"], c::c31::check_c31),
        (&["C32"], c::c32::check_c32),
        (&["C33"], c::c33::check_c33),
        (&["C34"], c::c34::check_c34),
        (&["C35"], c::c35::check_c35),
        (&["H01"], h::h01::check_h01),
        (&["H02"], h::h02::check_h02),
        (&["H03"], h::h03::check_h03),
        (&["H04"], h::h04::check_h04),
    ]
}

/// Items that look at the results of other items (T03 after T12).
pub fn dependent() -> Vec<Dependent> {
    vec![("T12", t::t12::check_t12), ("T03", t::t03::check_t03)]
}

/// The entry of the subcommand. The panic text of a check function goes into the evidence of a row, so the default
/// panic notice (standard error) is silenced only while it runs. Panics outside check functions (such as while
/// assembling the output) are reported as usual.
///
/// For people, it prints one line per item so that the verdict marks of the lines can be followed from the top.
/// The form adopted and the reasons for it.
///
/// - A line is `<mark> <severity> <item id> <description>  [<state word>: <cells that are not pass>]`. The mark shows the
///   state of the item that `item_state()` derives from the 3 cells and the scope (`state_mark()`: `✓` implemented, `✗`
///   defect, `?` partial, `○` missing, `⊘` disabled, `—` skipped); the state is also in the `state` of the JSON. The English
///   word of the state is at the head of the brackets at the end of the line (an implemented row has no brackets). The severity is the word for the level 1 to 4 of `TREE` (`severity_word()`: required, high,
///   medium, low; `-` for an id that is not in `TREE`), placed to the right of the mark and padded to the widest word of
///   the display language, so that the descriptions stay aligned. The mark and the severity are placed to the left of the
///   id and are indented together with it, so that they can be read at the same depth as the item they belong to. Only
///   the mark is colored. There is no fixed column for the verdict: a column
///   at the left edge stays at the same place whatever the depth, and it is hard to tell which item a verdict belongs
///   to. `✓` and `✗` are the marks `harness check` uses for a passed and a failed stage, `—` is the mark of a stage that
///   was not started, and `?` is the mark init uses for "the user chooses or looks" (→
///   docs/decisions/doctor.md#doctor-の人向けの行は判定を印で示しid-の左に置いて-id-と一緒に字下げする and
///   docs/decisions/doctor.md#doctor-の人向けの行は重要度を印の右に必須高中低の語で出す).
/// - Summarizing alone loses the distinction between "wired but no binary" and "not wired" (a form that collapses into
///   one pass or fail is not adopted → src/agents_harness/docs/checks.md#doctor-の観点と項目の状態). So the cells that are not pass
///   remain on the same line with the cell name and value. A cell that is not written is pass, so the values of the cells that
///   are checked can be read from the line (the cells that are not checked are listed with `—` by `-v`). The legend of the marks is the line of items in the summary, whose values carry the same marks, and the
///   legend of the severity is the line right after it.
/// - For items that are not `implemented` (except `disabled` and `skipped`), the line is followed by what to do next
///   (`remediation`; if there is none, the reason in `notCheckedHere`) and the locations of the overview, what is checked, and the setup (`references()`).
///   Previously the guidance was collected after the table with item ids, and following it from a line required
///   matching ids.
/// - Locations are printed relative to the repository (no host names or absolute paths are mixed in). The registry and
///   the code are pointed to by line number, and documents by heading. The existence of the headings of documents is
///   matched against the strings of `ITEMS` by the document checks before a commit.
/// - For `disabled` and `skipped` items the reason (`reason` in evidence) is written on the same line, after the state
///   word in the brackets (`[disabled: <reason>]`), and nothing follows the line (no locations either). They mean "not
///   relevant to this clone", and listing setup steps would be read as something that should be run. The reason goes into
///   the brackets, not into a line of its own, because it is the same kind of content as the cells after `defect:`
///   (why the state is what it is), and a line that carries its state and its reason stays one line to follow from the top.
///   A `skipped` item is printed only with `-v`.
/// - For items that are `implemented` but have `remediation` (a note, such as the default language applied in C33), only
///   what to do next is printed. With `-v`, the reasons for the cells that are not checked are printed for every item.
///
/// The form of sequential output and the reasons.
///
/// - Items run in parallel (`collect()`), and lines are printed in display order, one at a time, as soon as the line
///   before them has been printed. A later line is not printed until the earlier item finishes. As with a test runner,
///   the slow item can be seen at the position where output stops.
/// - In the output for people, the items are arranged as a tree (`tree_order()`): a child is indented under the parent
///   it depends on, and among the same parent the heavier severity comes first (→
///   docs/decisions/doctor.md#doctor-の出力は依存関係の木にし同じ深さは重要度の順に並べる). A line is printed once every
///   line before it in the tree has been printed, so T03 and T12, which look at the results of all other items, hold
///   back the lines after them until all items have finished. The order of `--json` does not change (id order, with the
///   `parent` and `severity` added).
/// - Only when printing to a terminal, the marks and state words are colored and the headings under a line are dimmed
///   (`use_color()`). The color of a mark is the color the name of the state has. Each mark is a different character, so
///   the same content can be read with the colors removed. No colors are used for pipes, CI, or `NO_COLOR`.
/// - The summary has one line each for items and cells, lists the states in the order implemented, defect, partial,
///   missing, disabled, skipped, and adds the elapsed time (`summary_lines()`). Each state of the line of items carries
///   the same mark as the rows, so that the line is the legend of the marks; the cells line keeps the words (pass, fail,
///   missing, and `—` for the cells that are not checked). The line right after the items line (and the line that says how
///   many `skipped` items are not shown, without `-v`) is followed by the legend of the severity (the 4 words, with what
///   required means). If there is a defect or a partial item, its item ids are printed on the last lines.
/// - A child whose parent is not shown (a `skipped` parent without `-v`) stands at the place of the parent.
///
/// `--json` only adds the same locations to each row as `refs`, and does not change the other keys or where the summary
/// goes (standard error). The decision table, the runner of the checks before a commit, and CI read the JSON on
/// standard output. `-v` only adds the `skipped` items to the output for people; `--json` always has every item.
pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("doctor", args) {
        return code;
    }
    collect::silence_check_panics();
    run::run(args, &tasks(), &dependent())
}

#[cfg(test)]
mod tests {
    use super::row::{State, item_state};
    use super::*;

    // The items that start a process with `common::spawn::run_with()` (via `run`, `run_with`, `own_run`, `hook_call`, `run_placed`
    // or `plan_of`). Each is run in this clone with every such process ending as a timeout, and a timeout must not be
    // read as the process's own result: no row is a defect, no remediation carries the runner's English text, every row
    // that met a timeout says so (`timedOut`) and keeps its cells not checked with a reason, and T03 still passes.
    // The pair is a real 127 (`common::spawn::tests`, and the per-item rows below), which is a failure.
    #[test]
    fn every_item_that_starts_a_process_reads_a_timeout_as_a_timeout() {
        const RUNS_PROCESSES: [&str; 21] = [
            "C04-claude",
            "C04-codex",
            "C05",
            "C06",
            "C07",
            "C09",
            "C10",
            "C11",
            "C12",
            "C13",
            "C21",
            "C23",
            "C24",
            "C25",
            "C30",
            "C01",
            "C02",
            "T01",
            "T02",
            "T08",
            "T10",
        ];
        let checks = tasks();
        let mut rows = Vec::new();
        for (ids, check) in &checks {
            if ids.iter().any(|id| RUNS_PROCESSES.contains(id) || *id == "T14") {
                rows.extend(common::spawn::with_every_process_timing_out(check));
            }
        }
        let timed: Vec<&str> = rows
            .iter()
            .filter(|row| row.evidence.get("timedOut") == Some(&crate::pyjson::value::Json::Bool(true)))
            .map(|row| row.id.as_str())
            .collect();
        for row in &rows {
            assert!(
                !row.remediation.contains("timed out after"),
                "{} puts the English timeout sentence in its remediation: {}",
                row.id,
                row.remediation
            );
            // T14 reads the index in every cell, so a timeout leaves it no checked cell: a defect by the rule of T03.
            if timed.contains(&row.id.as_str()) && row.id != "T14" {
                let state = item_state(row);
                assert!(
                    matches!(state, State::Implemented | State::Skipped),
                    "{} became {state:?} on a timeout: {:?} {}",
                    row.id,
                    (row.configured, row.installed, row.invocation),
                    row.remediation
                );
            }
        }
        for id in ["C21", "C24", "T01", "T14", "C11", "C01", "C02", "T02"] {
            assert!(
                timed.contains(&id),
                "{id} did not return a timeout as a timeout: {timed:?}"
            );
        }
        let t14 = rows.iter().find(|row| row.id == "T14").expect("T14");
        assert_eq!(item_state(t14), State::Defect, "{:?}", t14.remediation);
        let t03 = t::t03::check_t03(&rows);
        assert_eq!(item_state(&t03), State::Defect);
        assert_eq!(
            t03.evidence.get("noCheckedCellTimedOut"),
            Some(&crate::pyjson::value::Json::from(vec!["T14".to_string()])),
            "T03 reports only T14 as timed out: {:?}",
            t03.remediation
        );
        assert_eq!(
            t03.evidence.get("noCheckedCell"),
            Some(&crate::pyjson::value::Json::from(Vec::<String>::new())),
            "a timeout is not reported as an implementation error: {:?}",
            t03.remediation
        );
        assert!(!t03.remediation.contains("実装の誤り（"), "{}", t03.remediation);
    }
}
