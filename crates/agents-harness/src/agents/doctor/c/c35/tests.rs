use super::*;
use crate::agents::doctor::row::{FAIL, MISSING, PASS, UNCHECKED, Verdict};
use crate::size::tools::Missing;

fn language(name: &str) -> &'static Size {
    sizes::SIZES
        .iter()
        .find(|spec| spec.name == name)
        .expect("a language in the table")
}

fn seen(name: &str, needed: bool, missing: Vec<Missing>, answer: Option<Answer>) -> Seen {
    Seen {
        spec: language(name),
        hint: tools::install_hint(&missing),
        found: Inspection {
            needed,
            missing,
            answer,
        },
    }
}

fn cells(rows: &[Seen]) -> (Verdict, Verdict, bool) {
    let mut draft = Draft::new(DECLS);
    let cut_off = put_language_conditions(&mut draft, rows);
    (
        draft.conds.verdict("installed"),
        draft.conds.verdict("invocation"),
        cut_off,
    )
}

// The reason for not looking up the tools is the item's own: size switched off, or no language present. What the row is then is in
// `language_tools`.
#[test]
fn the_stop_reason_is_off_first_then_no_language() {
    let rust = language("rust");
    assert!(matches!(stop_reason(false, &[rust]), Some(Stop::Off(_))));
    assert!(matches!(stop_reason(true, &[]), Some(Stop::NoLanguage(_))));
    assert_eq!(stop_reason(true, &[rust]), None);
}

// Each answer reaches the cells as the shared code reads it (the cases of that code are in `language_tools`), and a language that
// needs no tool has no condition and does not change the others.
#[test]
fn each_answer_reaches_the_cells_and_a_language_that_needs_no_tool_asks_nothing() {
    assert_eq!(
        cells(&[seen("rust", true, vec![], Some(Answer::Works))]),
        (PASS, PASS, false)
    );
    assert_eq!(
        cells(&[seen("typescript", true, vec![Missing::Typescript], Some(Answer::Works))]),
        (MISSING, MISSING, false)
    );
    assert_eq!(
        cells(&[seen("rust", true, vec![], Some(Answer::CutOff))]),
        (PASS, UNCHECKED, true)
    );
    assert_eq!(
        cells(&[seen(
            "typescript",
            true,
            vec![Missing::Bun],
            Some(Answer::Fails("壊れている".to_string()))
        )]),
        (MISSING, FAIL, false)
    );
    let idle = seen("rust", false, vec![], None);
    let works = seen("typescript", true, vec![], Some(Answer::Works));
    assert_eq!(cells(&[idle, works]), (PASS, PASS, false));
    let mut draft = Draft::new(DECLS);
    put_language_conditions(&mut draft, &[seen("rust", false, vec![], None)]);
    assert!(draft.conds.into_vec().is_empty());
}

// A step that is not there is `missing` and makes the item `partial` (the other cells pass), and a step that is not looked at (steps
// are empty, or the checks before a commit are switched off) is not checked, so the item is `implemented`.
#[test]
fn a_missing_step_makes_the_item_partial_and_an_unlooked_at_step_does_not() {
    use crate::agents::doctor::row::{State, item_state};
    let item = |exception: &str| {
        let mut draft = Draft::new(DECLS);
        draft.conds.put(&EXEMPT_VALID, "", Outcome::Pass, "");
        draft.conds.put(&ARGS_VALID, "", Outcome::Pass, "");
        draft.conds.put_exc(&STEP_PRESENT, "", exception, "x");
        draft.conds.put(&HAS_LANGUAGE_INSTALLED, "", Outcome::Pass, "");
        draft.conds.put(&HAS_LANGUAGE_INVOCATION, "", Outcome::Pass, "");
        item_state(&draft.row("C35", here!("tests")))
    };
    assert_eq!(item("no_step"), State::Partial);
    assert_eq!(item("no_steps"), State::Implemented);
    assert_eq!(item("pre_commit_off"), State::Implemented);
}
