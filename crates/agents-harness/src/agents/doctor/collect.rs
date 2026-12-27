//! Running the checks of doctor: the functions to run, a function that panics, the order rows are printed in, and
//! collecting the rows.

use std::sync::mpsc;

use crate::msg;
use crate::pyjson::value::Json as J;

use super::tree::{DEPENDENT, DisplayKey, display_key};
use crate::here;

use super::row::{FAIL, Row};

/// Functions to run (the item ids they can return, and the function).
pub type Check = (&'static [&'static str], fn() -> Vec<Row>);
/// Functions that look at the results of other items (the item ids and the function).
pub type Dependent = (&'static str, fn(&[Row]) -> Row);

/// Identity of a row ((position of the function, position within what the function returned)). Even if there are two
/// rows with the same id, the row that was printed is not mixed up.
type RowKey = (usize, usize);

/// In the output for people, prints rows in display order, one at a time, as soon as they can be printed.
struct Stream<'a> {
    emit: Option<&'a mut dyn FnMut(&Row)>,
    waiting: Vec<(usize, Vec<DisplayKey>)>,
    ready: Vec<(RowKey, Row)>,
    shown: Vec<RowKey>,
}

impl<'a> Stream<'a> {
    fn new(tasks: &[Check], emit: Option<&'a mut dyn FnMut(&Row)>) -> Self {
        let waiting = tasks
            .iter()
            .enumerate()
            .map(|(index, (ids, _))| (index, ids.iter().map(|id| display_key(id)).collect()))
            .collect();
        Stream {
            emit,
            waiting,
            ready: Vec::new(),
            shown: Vec::new(),
        }
    }

    fn finished(&mut self, index: usize, produced: &[Row]) {
        self.waiting.retain(|(i, _)| *i != index);
        self.ready
            .extend(produced.iter().cloned().enumerate().map(|(k, row)| ((index, k), row)));
        let mut blockers: Vec<DisplayKey> = self.waiting.iter().flat_map(|(_, keys)| keys.iter().cloned()).collect();
        blockers.extend(DEPENDENT.iter().map(|id| display_key(id)));
        let limit = blockers.into_iter().min();
        self.flush(limit);
    }

    /// Prints all rows that have not been printed yet, including the items that look at the results of other items.
    fn close(&mut self, rows: Vec<(RowKey, Row)>) {
        self.ready = rows.into_iter().filter(|(key, _)| !self.shown.contains(key)).collect();
        self.flush(None);
    }

    fn flush(&mut self, limit: Option<DisplayKey>) {
        let Some(emit) = self.emit.as_mut() else {
            return;
        };
        self.ready.sort_by_key(|(_, row)| display_key(&row.id));
        while let Some((_, first)) = self.ready.first() {
            if limit.as_ref().is_some_and(|limit| display_key(&first.id) >= *limit) {
                break;
            }
            let (key, row) = self.ready.remove(0);
            self.shown.push(key);
            emit(&row);
        }
    }
}

/// The remediation for a function stopped by an exception (the cause is added in parentheses after it).
fn crash_remediation(why: &str) -> String {
    msg!(
        "doctor.crash_remediation",
        "doctor の不具合として報告する（{why}）",
        why = why
    )
}
/// The exception type cell. It is always panic regardless of the shape of the payload.
const CRASH_KIND: &str = "panic";
/// The length at which the text of the cause is cut (in characters).
const CRASH_TEXT_LIMIT: usize = 200;

/// The reason a function was stopped by an exception ("the check was stopped by an exception (<type>: <text>)".
/// Newlines in the text become spaces, it is cut at 200 characters, and if it is empty only the type is shown).
fn crash_reason(kind: &str, message: &str) -> String {
    let text: String = message
        .replace("\r\n", " ")
        .replace(['\n', '\r'], " ")
        .chars()
        .take(CRASH_TEXT_LIMIT)
        .collect();
    if text.is_empty() {
        msg!("doctor.crashed", "検査が例外で止まった（{kind}）", kind = kind)
    } else {
        msg!(
            "doctor.crashed_with_text",
            "検査が例外で止まった（{kind}: {text}）",
            kind = kind,
            text = text
        )
    }
}

/// The rows for each item id that a function stopped by an exception can return.
/// The 3 cells are `fail` (a defect of doctor itself, which makes the exit code 1 instead of hiding it), `crash` of the
/// evidence has the reason, and remediation has the same reason in parentheses after the fix by `crash_remediation`
/// (because the output for people prints only "what to do next" for a row that has remediation).
pub fn crashed_rows(ids: &[&str], message: &str) -> Vec<Row> {
    let why = crash_reason(CRASH_KIND, message);
    ids.iter()
        .map(|id| {
            let mut evidence = J::obj();
            evidence.set("crash", why.as_str());
            Row::new(id, here!("crashed_rows"))
                .cells(FAIL, FAIL, FAIL)
                .evidence(evidence)
                .remediation(crash_remediation(&why))
        })
        .collect()
}

/// The text of a panic (the string of `panic!`; empty if the payload is not a string).
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_default()
}

thread_local! {
    /// True only while the current thread is running a check function. Only panics that go into a row have their panic
    /// notice silenced.
    static IN_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Silences the default panic notice while a check function runs (see `guarded()`); a panic anywhere else is reported as
/// usual.
pub(super) fn silence_check_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if !IN_CHECK.with(std::cell::Cell::get) {
            default(info);
        }
    }));
}

/// Runs a check function and catches a panic (the panic notice is silenced while it runs).
fn guarded<T>(body: impl FnOnce() -> T) -> std::thread::Result<T> {
    IN_CHECK.with(|flag| flag.set(true));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
    IN_CHECK.with(|flag| flag.set(false));
    result
}

/// Runs one function. If it panics, it returns `crashed_rows()` for each item id that the function can return, and
/// keeps running the other items (one item's exception does not stop the whole doctor run. →
/// docs/decisions/doctor.md#doctor-は-1-項目の例外で全体を止めず項目ごとに理由つきの-unknown-にする).
fn run_check(ids: &[&str], check: fn() -> Vec<Row>) -> Vec<Row> {
    match guarded(check) {
        Ok(rows) => rows,
        Err(payload) => crashed_rows(ids, &panic_message(payload.as_ref())),
    }
}

/// Runs a function that looks at the results of other items (panics are handled the same as in `run_check()`).
fn run_dependent(id: &str, check: fn(&[Row]) -> Row, rows: &[Row]) -> Row {
    match guarded(|| check(rows)) {
        Ok(row) => row,
        Err(payload) => crashed_rows(&[id], &panic_message(payload.as_ref())).remove(0),
    }
}

/// Runs all items. Items that do not look at the results of other items run in parallel, and the order is the order of
/// the calls (not the order of completion). T12 and T03, which look at the results of other items, run in order after
/// those results are complete. Finally the rows are sorted by id (T first).
pub fn collect(tasks: &[Check], dependent: &[Dependent], emit: Option<&mut dyn FnMut(&Row)>) -> Vec<Row> {
    let mut stream = Stream::new(tasks, emit);
    let mut results: Vec<Vec<Row>> = vec![Vec::new(); tasks.len()];
    std::thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        for (index, (ids, check)) in tasks.iter().enumerate() {
            let sender = sender.clone();
            let (ids, check) = (*ids, *check);
            scope.spawn(move || {
                let _ = sender.send((index, run_check(ids, check)));
            });
        }
        drop(sender);
        for (index, produced) in receiver {
            stream.finished(index, &produced);
            results[index] = produced;
        }
    });
    let mut keyed: Vec<(RowKey, Row)> = results
        .into_iter()
        .enumerate()
        .flat_map(|(index, produced)| produced.into_iter().enumerate().map(move |(k, row)| ((index, k), row)))
        .collect();
    for (position, (id, check)) in dependent.iter().enumerate() {
        let rows: Vec<Row> = keyed.iter().map(|(_, row)| row.clone()).collect();
        let row = run_dependent(id, *check, &rows);
        keyed.push(((tasks.len() + position, 0), row));
    }
    let mut rows: Vec<Row> = keyed.iter().map(|(_, row)| row.clone()).collect();
    stream.close(keyed);
    rows.sort_by(|a, b| (!a.id.starts_with('T'), &a.id).cmp(&(!b.id.starts_with('T'), &b.id)));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::fixtures::{one_probe, probe};
    use crate::agents::doctor::row::{PASS, State, item_state};

    fn panics() -> Vec<Row> {
        std::panic::panic_any("probe の\npanic")
    }

    fn panics_without_text() -> Vec<Row> {
        std::panic::panic_any(7_i32)
    }

    fn same_id_again(_rows: &[Row]) -> Row {
        probe("X01")
    }

    fn dependent_panics(_rows: &[Row]) -> Row {
        panic!("dependent")
    }

    // Failing example: a function that panicked becomes rows for each id it can return, with 3 fail cells (state defect), a
    // reason, and a remediation.
    #[test]
    fn panicking_check_becomes_crash_rows() {
        let rows = run_check(&["X01", "X02"], panics);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["X01", "X02"]
        );
        let why = "検査が例外で止まった（panic: probe の panic）";
        for row in &rows {
            assert_eq!(row.values(), [FAIL, FAIL, FAIL]);
            assert_eq!(item_state(row), State::Defect);
            assert_eq!(row.evidence.get("crash").and_then(J::as_str), Some(why));
            assert_eq!(row.remediation, format!("doctor の不具合として報告する（{why}）"));
        }
        // A payload without text gives only the type.
        let bare = run_check(&["X01"], panics_without_text);
        assert_eq!(
            bare[0].remediation,
            "doctor の不具合として報告する（検査が例外で止まった（panic））"
        );
        // Passing example: the row of a function that does not panic stays as it is.
        assert_eq!(run_check(&["X01"], one_probe)[0].values(), [PASS, PASS, PASS]);
    }

    #[test]
    fn crash_reason_cuts_at_200_chars() {
        let long = "あ".repeat(300);
        let reason = crash_reason(CRASH_KIND, &long);
        assert_eq!(reason, format!("検査が例外で止まった（panic: {}）", "あ".repeat(200)));
        assert_eq!(
            crash_reason(CRASH_KIND, "a\r\nb\rc"),
            "検査が例外で止まった（panic: a b c）"
        );
    }

    // Even if an item that looks at the results of other items panics, it becomes a row with that id and doctor
    // continues.
    #[test]
    fn panicking_dependent_becomes_crash_row() {
        let rows = collect(&[(&["X01"], one_probe)], &[("T12", dependent_panics)], None);
        let crashed = rows.iter().find(|row| row.id == "T12").expect("the T12 row");
        assert_eq!(crashed.values(), [FAIL, FAIL, FAIL]);
        assert!(crashed.remediation.starts_with("doctor の不具合として報告する（"));
        assert!(rows.iter().any(|row| row.id == "X01"));
    }

    // In the output for people, even if there are two rows with the same id, both are printed once each (if printed
    // rows were identified by id, the later row would disappear).
    #[test]
    fn stream_shows_rows_with_the_same_id() {
        let mut shown = Vec::new();
        let mut emit = |row: &Row| shown.push(row.id.clone());
        let rows = collect(&[(&["X01"], one_probe)], &[("T12", same_id_again)], Some(&mut emit));
        assert_eq!(rows.len(), 2);
        assert_eq!(shown, ["X01", "X01"]);
    }
}
