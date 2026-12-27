//! What a row holds of its conditions: the result of one condition, the condition, and the set an item puts its
//! conditions into and judges its cells by.

use super::decl::{CellOf, Decl, Per};
use crate::agents::doctor::row::{CELLS, FAIL, MISSING, PASS, UNCHECKED, Verdict};
use crate::i18n;
use crate::pyjson::value::Json as J;

/// The result of one condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Pass,
    Fail,
    Missing,
    NotChecked,
}

impl Outcome {
    /// The value in `--json`: the same words as a cell (`null` for a condition that is not checked).
    fn json(self) -> J {
        match self {
            Outcome::Pass => J::from("pass"),
            Outcome::Fail => J::from("fail"),
            Outcome::Missing => J::from("missing"),
            Outcome::NotChecked => J::Null,
        }
    }

    /// The mark at the head of a line (the same marks as the rows of items), and the style that colors it.
    pub fn mark(self) -> (&'static str, &'static str) {
        match self {
            Outcome::Pass => ("✓", "pass"),
            Outcome::Fail => ("✗", "fail"),
            Outcome::Missing => ("○", "missing"),
            Outcome::NotChecked => ("—", "dim"),
        }
    }

    fn of_verdict(value: Verdict) -> Outcome {
        match value {
            Verdict::Pass => Outcome::Pass,
            Verdict::Fail => Outcome::Fail,
            Verdict::Missing => Outcome::Missing,
            Verdict::Unchecked => Outcome::NotChecked,
        }
    }
}

/// One condition that a cell checks, as a row of an item holds it. `decl` is the declaration it came from. `id` is stable, does not
/// follow the display language, and is unique in the item. `text` is the sentence for people (in the display language). `reason`
/// is empty or says why the condition is not `pass` (what is missing, why it is not checked, what was found).
#[derive(Clone, Debug)]
pub struct Condition {
    pub decl: &'static Decl,
    pub cell: &'static str,
    pub id: String,
    pub text: String,
    pub outcome: Outcome,
    pub reason: String,
}

impl Condition {
    pub fn to_json(&self) -> J {
        let mut out = J::obj();
        out.set("cell", self.cell)
            .set("id", self.id.as_str())
            .set("text", self.text.as_str())
            .set("result", self.outcome.json());
        if !self.reason.is_empty() {
            out.set("reason", self.reason.as_str());
        }
        out
    }

    /// The line for people: the sentence, then the reason when there is one.
    pub fn line(&self) -> String {
        if self.reason.is_empty() {
            self.text.clone()
        } else {
            format!("{}: {}", self.text, self.reason)
        }
    }
}

/// The conditions of an item, in the order they are shown (the order of putting; the cells are grouped when shown). They are put
/// by declaration: `Conds::new` takes the item's declarations, and a declaration that is not among them is refused.
#[derive(Clone, Debug, Default)]
pub struct Conds {
    declared: &'static [&'static Decl],
    list: Vec<Condition>,
}

impl Conds {
    pub fn new(declared: &'static [&'static Decl]) -> Conds {
        Conds {
            declared,
            list: Vec::new(),
        }
    }

    /// The conditions of a row, to judge the cells by them again (T03 does, to see that a row still agrees with them).
    pub fn of(conditions: &[Condition]) -> Conds {
        Conds {
            declared: &[],
            list: conditions.to_vec(),
        }
    }

    /// Puts the condition(s) of a declaration with a result. `arg` is the value of `per` (empty for `One`). A declaration
    /// of `All3` makes one condition for each cell. Only `Pass` and `Fail` come here; `Missing` and not checked go through
    /// `put_exc`, so that the reason is the sentence the declaration holds.
    pub fn put(&mut self, decl: &'static Decl, arg: &str, outcome: Outcome, reason: impl Into<String>) {
        debug_assert!(matches!(outcome, Outcome::Pass | Outcome::Fail), "{}", decl.id);
        self.emit(decl, arg, outcome, reason.into());
    }

    /// Puts a declaration as `pass` or `fail`, and returns `ok` so that a caller can keep a running total.
    pub fn check(&mut self, decl: &'static Decl, arg: &str, ok: bool) -> bool {
        self.put(decl, arg, if ok { Outcome::Pass } else { Outcome::Fail }, "");
        ok
    }

    /// Puts a declaration with the result and the reason of one of its exceptions (`name`). `reason_arg` is the argument of the
    /// reason sentence.
    pub fn put_exc(&mut self, decl: &'static Decl, arg: &str, name: &str, reason_arg: &str) {
        let exc = decl.exceptions.iter().find(|exc| exc.name == name);
        debug_assert!(exc.is_some(), "{}: exception {name} is not declared", decl.id);
        match exc {
            Some(exc) => self.emit(
                decl,
                arg,
                exc.outcome,
                (exc.reason)(i18n::language::current(), reason_arg),
            ),
            None => self.emit(decl, arg, Outcome::NotChecked, name.to_string()),
        }
    }

    /// Puts a condition of a cell that is judged by the conditions of another cell of the same item (no check of its own, as
    /// with the invocation of an item that has nothing to run). It carries the result of `from` as it stands now, so put it
    /// after the conditions of `from`.
    pub fn same_as(&mut self, decl: &'static Decl, from: &'static str) {
        let outcome = Outcome::of_verdict(self.verdict(from));
        self.emit(decl, "", outcome, String::new());
    }

    fn emit(&mut self, decl: &'static Decl, arg: &str, outcome: Outcome, reason: String) {
        debug_assert!(
            self.declared.iter().any(|d| std::ptr::eq(*d, decl)),
            "{}: not in the declaration of this item",
            decl.id
        );
        let lang = i18n::language::current();
        let text = (decl.text)(lang, arg);
        let base = match decl.per {
            Per::One => decl.id.to_string(),
            Per::Fixed(_) | Per::Runtime(_) => format!("{arg}.{}", decl.id),
        };
        match decl.cell {
            CellOf::One(cell) => {
                debug_assert!(CELLS.contains(&cell), "{cell}");
                self.list.push(Condition {
                    decl,
                    cell,
                    id: base,
                    text,
                    outcome,
                    reason,
                });
            }
            CellOf::All3 => {
                for cell in CELLS {
                    self.list.push(Condition {
                        decl,
                        cell,
                        id: format!("{base}.{cell}"),
                        text: text.clone(),
                        outcome,
                        reason: reason.clone(),
                    });
                }
            }
        }
    }

    /// The value of a cell by the conditions of the cell (see the head of this file).
    pub fn verdict(&self, cell: &str) -> Verdict {
        let mut seen = self
            .list
            .iter()
            .filter(|c| c.cell == cell)
            .map(|c| c.outcome)
            .peekable();
        if seen.peek().is_none() {
            return UNCHECKED;
        }
        let all: Vec<Outcome> = seen.collect();
        if all.contains(&Outcome::Fail) {
            FAIL
        } else if all.contains(&Outcome::Missing) {
            MISSING
        } else if all.contains(&Outcome::NotChecked) {
            UNCHECKED
        } else {
            PASS
        }
    }

    /// Whether a condition of the cell has the result.
    pub fn has(&self, cell: &str, outcome: Outcome) -> bool {
        self.list.iter().any(|c| c.cell == cell && c.outcome == outcome)
    }

    pub fn into_vec(self) -> Vec<Condition> {
        self.list
    }
}

/// The ids that appear more than once in `conditions` (each once, in the order of their second appearance).
pub fn duplicated_ids(conditions: &[Condition]) -> Vec<String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for condition in conditions {
        if seen.contains(&condition.id.as_str()) {
            if !out.contains(&condition.id) {
                out.push(condition.id.clone());
            }
        } else {
            seen.push(&condition.id);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach};
    use crate::agents::doctor::conditions::probe::{
        CONFIG_A, CONFIG_B, EVERY_CELL, INSTALLED_DIR, INVOCATION_TOOL, OTHER_ITEM, PROBE, probe_text,
    };
    use crate::pyjson::value::Json as J;

    // A cell follows its conditions: fail beats missing, missing beats not checked, not checked beats pass, and a cell with
    // no condition is not checked. Each case has a pair: the cell does not take a value that a condition of another cell
    // gives.
    #[test]
    fn a_cell_follows_its_conditions() {
        let mut c = Conds::new(PROBE);
        c.put(&CONFIG_B, "", Outcome::Fail, "");
        c.put_exc(&CONFIG_A, "", "absent", "p");
        c.put_exc(&INSTALLED_DIR, "x", "slow", "git");
        c.put(&INSTALLED_DIR, "y", Outcome::Pass, "");
        assert_eq!(c.verdict("configured"), FAIL);
        assert_eq!(c.verdict("installed"), UNCHECKED);
        assert_eq!(c.verdict("invocation"), UNCHECKED);
        let mut missing = Conds::new(PROBE);
        missing.put_exc(&CONFIG_A, "", "absent", "p");
        missing.check(&CONFIG_B, "", true);
        assert_eq!(missing.verdict("configured"), MISSING);
        let mut all_pass = Conds::new(PROBE);
        all_pass.check(&CONFIG_A, "", true);
        all_pass.check(&CONFIG_B, "", true);
        assert_eq!(all_pass.verdict("configured"), PASS);
        assert_eq!(all_pass.verdict("installed"), UNCHECKED);
    }

    // The id of a condition follows its declaration: `<id>` for `One`, `<value>.<id>` for each value of `Fixed` and `Runtime`, and
    // `<id>.<cell>` for each cell of `All3`; a reason comes from the sentence of the exception, and `check` returns what it was
    // given. Failing example: a declaration that is not among those of the item is refused.
    #[test]
    fn ids_follow_the_declaration() {
        let mut c = Conds::new(PROBE);
        assert!(c.check(&CONFIG_A, "", true));
        assert!(!c.check(&CONFIG_B, "", false));
        c.put(&INSTALLED_DIR, "x", Outcome::Pass, "");
        c.put(&INVOCATION_TOOL, "gcc", Outcome::Pass, "");
        c.put_exc(&EVERY_CELL, "", "absent", "tmp/.gitkeep");
        let list = c.into_vec();
        let ids: Vec<&str> = list.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "a",
                "b",
                "x.dir",
                "gcc.tool",
                "seed.configured",
                "seed.installed",
                "seed.invocation"
            ]
        );
        assert_eq!(list[0].outcome, Outcome::Pass);
        assert_eq!(list[1].outcome, Outcome::Fail);
        assert_eq!(list[4].reason, "tmp/.gitkeep が無い");
        assert!(duplicated_ids(&list).is_empty());
    }

    #[test]
    #[should_panic(expected = "not in the declaration of this item")]
    fn a_declaration_of_another_item_is_refused() {
        let mut c = Conds::new(PROBE);
        c.check(&OTHER_ITEM, "", true);
    }

    // `same_as` carries the result of the other cell as it stands. Failing example: two conditions with one id (the item would
    // repeat an id) are found by `duplicated_ids`.
    #[test]
    fn same_as_and_duplicated_ids() {
        static MIRROR: Decl = Decl {
            id: "mirror",
            cell: CellOf::One("invocation"),
            per: Per::One,
            text: probe_text,
            exceptions: &[],
            reach: Reach::Always,
        };
        static MIRRORED: &[&Decl] = &[&CONFIG_B, &MIRROR];
        let mut c = Conds::new(MIRRORED);
        c.check(&CONFIG_B, "", false);
        c.same_as(&MIRROR, "configured");
        assert_eq!(c.verdict("invocation"), FAIL);
        let mut twice = c.clone().into_vec();
        twice.push(twice[0].clone());
        assert_eq!(duplicated_ids(&twice), ["b"]);
    }

    // `--json` has the same words as the cells (null for a condition that is not checked), and `reason` only when there is one.
    #[test]
    fn json_has_the_words_of_the_cells_and_a_reason_only_when_there_is_one() {
        let mut c = Conds::new(PROBE);
        c.put_exc(&INSTALLED_DIR, "x", "slow", "git");
        c.put(&INSTALLED_DIR, "y", Outcome::Pass, "");
        let list = c.into_vec();
        let first = list[0].to_json();
        assert_eq!(first.get("result"), Some(&J::Null));
        assert_eq!(first.get("reason"), Some(&J::from("git が無い")));
        let second = list[1].to_json();
        assert_eq!(second.get("result"), Some(&J::from("pass")));
        assert!(second.get("reason").is_none());
    }
}
