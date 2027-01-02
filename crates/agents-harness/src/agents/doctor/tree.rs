//! The tree of doctor: the parent and the severity of each item, and the order the items are shown in.

/// One row of the tree table (item id, the parent item it depends on, the severity).
pub type Node = (&'static str, Option<&'static str>, u8);

/// The severity levels run from 1 (the heaviest) to 4, and the output for people shows them by the words `severity_word()`
/// gives (required, high, medium, low). The meaning of each level is this description. 1: what, if lost, leaves accidents unstopped, or what other items rest on (the wiring and verdicts of guard, the runner before a commit, the working directory, the
/// loading of the settings). 2: the formatting and ledger after an edit, the check at the end of a turn, linters, the Node checkers,
/// the regression check of guard, and the contents of the check plan. 3: the shared instructions, skills, document
/// checks, ADRs, the installation of tools, language, the boundary, and doctor itself. 4: what does not stop work even
/// if left unfixed (version lags, execute permissions, logs, the GitHub side).
///
/// Item id → (parent, severity). The parent is the item whose result the item rests on (an item with no parent is a
/// root). The output for people puts the children under the parent, in the order of severity, and shows the severity
/// word on each line (→ docs/decisions/doctor.md#doctor-の出力は依存関係の木にし同じ深さは重要度の順に並べる and
/// docs/decisions/doctor.md#doctor-の人向けの行は重要度を印の右に必須高中低の語で出す). Every id in `ITEMS` is
/// listed exactly once; the unit tests of this file match that, the existence of the parents, and the absence of cycles.
/// The severity and the parent also appear on the placement line of the item in the document of the items, which a unit
/// test next to `ITEMS` matches (→ docs/doctor.md#読み方).
pub const TREE: &[Node] = &[
    ("T01", None, 1),
    ("T02", Some("T01"), 1),
    ("C33", Some("T02"), 3),
    ("T09", Some("T02"), 3),
    ("C24", Some("T01"), 3),
    ("C04-claude", None, 1),
    ("C05", Some("C04-claude"), 1),
    ("C06", Some("C04-claude"), 1),
    ("C07", Some("C04-claude"), 2),
    ("T08", Some("C04-claude"), 3),
    ("C04-codex", None, 1),
    ("C12", None, 1),
    ("C13", Some("C12"), 2),
    ("C30", Some("C12"), 4),
    ("C09", None, 2),
    ("C08", Some("C09"), 2),
    ("C10", Some("C09"), 2),
    ("T05", None, 2),
    ("T04", Some("T05"), 2),
    ("C16", Some("T05"), 2),
    ("C17", Some("T05"), 2),
    ("C18", Some("T05"), 2),
    ("C19", Some("T05"), 2),
    ("C31", None, 3),
    ("C32", Some("C31"), 2),
    ("C34", Some("C31"), 2),
    ("C35", Some("C31"), 2),
    ("C25", None, 3),
    ("C01", None, 3),
    ("C02", Some("C01"), 3),
    ("C03", Some("C01"), 3),
    ("C11", None, 3),
    ("C21", None, 3),
    ("T06", Some("C21"), 3),
    ("C23", Some("C21"), 3),
    ("T07", Some("C21"), 4),
    ("T10", None, 3),
    ("T13", None, 4),
    ("T03", None, 3),
    ("T12", None, 3),
    ("T14", None, 4),
    ("T15", None, 4),
    ("T16", None, 4),
    ("T17", None, 4),
    ("T18", None, 4),
    ("GH", None, 4),
    ("GH-token", Some("GH"), 4),
    ("H01", None, 2),
    ("H02", None, 4),
    ("H03", Some("C01"), 3),
    ("H04", Some("C04-claude"), 2),
];

/// The parent of an item (`None` for a root and for an id that is not in the table).
pub fn item_parent(id: &str) -> Option<&'static str> {
    TREE.iter()
        .find(|(ident, _, _)| *ident == id)
        .and_then(|(_, parent, _)| *parent)
}

/// The severity of an item (`None` for an id that is not in the table).
pub fn item_severity(id: &str) -> Option<u8> {
    TREE.iter()
        .find(|(ident, _, _)| *ident == id)
        .map(|(_, _, severity)| *severity)
}

/// Items that look at the results of other items (printed at the end of the output for people).
pub const DEPENDENT: &[&str] = &["T03", "T12"];

/// The order of the output for people: the tree of `TREE`, each parent followed by its children, and among items with the
/// same parent (or among the roots) the heavier severity first, then T first in id order. Each entry is (id, depth).
fn tree_order() -> &'static [(&'static str, usize)] {
    static ORDER: std::sync::LazyLock<Vec<(&'static str, usize)>> = std::sync::LazyLock::new(|| arranged(TREE));
    &ORDER
}

/// Arranges a tree table into the order of `tree_order()`.
fn arranged(tree: &'static [Node]) -> Vec<(&'static str, usize)> {
    fn visit(tree: &'static [Node], parent: Option<&'static str>, depth: usize, out: &mut Vec<(&'static str, usize)>) {
        let mut children: Vec<&Node> = tree
            .iter()
            .filter(|(_, own, _)| match parent {
                Some(_) => *own == parent,
                // An item with no parent, or whose parent is not in the table, is a root.
                None => own.is_none_or(|own| !tree.iter().any(|(known, _, _)| *known == own)),
            })
            .collect();
        children.sort_by_key(|(id, _, severity)| (*severity, !id.starts_with('T'), *id));
        for (id, _, _) in children {
            out.push((id, depth));
            visit(tree, Some(id), depth + 1, out);
        }
    }
    let mut out = Vec::new();
    visit(tree, None, 0, &mut out);
    out
}

/// The depth of an item in the tree (0 for a root and for an id that is not in the table).
#[cfg(test)]
pub fn item_depth(id: &str) -> usize {
    tree_order()
        .iter()
        .find(|(known, _)| *known == id)
        .map_or(0, |(_, depth)| *depth)
}

/// The deepest level of the tree.
pub(super) fn max_depth() -> usize {
    tree_order().iter().map(|(_, depth)| *depth).max().unwrap_or(0)
}

/// The sort key of an item in the output for people: its place in `tree_order()`, and the id (an id that is not in the
/// table comes after all the items in the table).
pub fn display_key(id: &str) -> DisplayKey {
    let place = tree_order()
        .iter()
        .position(|(known, _)| *known == id)
        .unwrap_or(usize::MAX);
    (place, id.to_string())
}

/// The sort key of the output for people (the place in the tree and the id. `display_key()`).
pub(super) type DisplayKey = (usize, String);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::items::ITEMS;

    const LIGHTEST: u8 = 4;

    /// What is wrong with a tree table: an id that is not an item or is listed twice, an item that is missing, a parent
    /// that is not an item, a severity out of 1..=LIGHTEST, and a cycle.
    fn tree_problems(tree: &[Node], items: &[&str]) -> Vec<String> {
        let mut problems = Vec::new();
        for (id, parent, severity) in tree {
            if !items.contains(id) {
                problems.push(format!("{id} is not an item"));
            }
            if tree.iter().filter(|(known, _, _)| known == id).count() > 1 {
                problems.push(format!("{id} is listed twice"));
            }
            if !(1..=LIGHTEST).contains(severity) {
                problems.push(format!("{id} has severity {severity}"));
            }
            if let Some(parent) = parent
                && !tree.iter().any(|(known, _, _)| known == parent)
            {
                problems.push(format!("{id} has parent {parent}, not in the table"));
            }
            let mut at = Some(*id);
            let mut steps = 0;
            while let Some(current) = at {
                at = tree
                    .iter()
                    .find(|(known, _, _)| *known == current)
                    .and_then(|(_, parent, _)| *parent);
                steps += 1;
                if steps > tree.len() {
                    problems.push(format!("{id} is in a cycle"));
                    break;
                }
            }
        }
        for item in items {
            if !tree.iter().any(|(known, _, _)| known == item) {
                problems.push(format!("{item} is missing"));
            }
        }
        problems
    }

    // Passing example: `TREE` lists every id in `ITEMS` exactly once, every parent is an item, the severities are in
    // range, and there is no cycle (an item added to one table and not the other would be shown as a root with no
    // severity).
    #[test]
    fn tree_table_is_sound() {
        let items: Vec<&str> = ITEMS.iter().map(|(id, _, _)| *id).collect();
        assert_eq!(tree_problems(TREE, &items), Vec::<String>::new());
    }

    // Failing examples: each kind of mistake is caught.
    #[test]
    fn tree_table_mistakes_are_caught() {
        let items = ["A", "B"];
        let one = |tree: &[Node]| tree_problems(tree, &items);
        assert_eq!(one(&[("A", None, 1), ("B", Some("A"), 2)]), Vec::<String>::new());
        assert_eq!(one(&[("A", None, 1)]), ["B is missing"]);
        assert_eq!(
            one(&[("A", None, 1), ("B", None, 1), ("C", None, 1)]),
            ["C is not an item"]
        );
        assert_eq!(
            one(&[("A", None, 1), ("A", None, 1), ("B", None, 1)]),
            ["A is listed twice", "A is listed twice"]
        );
        assert_eq!(
            one(&[("A", None, 1), ("B", Some("Z"), 1)]),
            ["B has parent Z, not in the table"]
        );
        assert_eq!(
            one(&[("A", None, 0), ("B", None, LIGHTEST + 1)]),
            ["A has severity 0", "B has severity 5"]
        );
        assert_eq!(
            one(&[("A", Some("B"), 1), ("B", Some("A"), 1)]),
            ["A is in a cycle", "B is in a cycle"]
        );
    }

    // Passing example: an id that is not in the table has no parent and no severity.
    #[test]
    fn item_not_in_the_table_has_no_parent_and_no_severity() {
        assert_eq!(item_parent("ZZ-probe"), None);
        assert_eq!(item_severity("ZZ-probe"), None);
        assert_eq!(item_parent("C05"), Some("C04-claude"));
        assert_eq!(item_severity("C05"), Some(1));
    }

    // Passing example: the children follow the parent, among the same parent the heavier severity comes first (then T
    // before the others, in id order), and the roots are arranged the same way.
    #[test]
    fn tree_puts_children_under_the_parent_in_the_order_of_severity() {
        const TABLE: &[Node] = &[
            ("C9", None, 2),
            ("B1", Some("A"), 3),
            ("A", None, 1),
            ("T1", Some("A"), 3),
            ("B2", Some("A"), 1),
            ("D", Some("B2"), 4),
            ("C1", None, 2),
        ];
        assert_eq!(
            arranged(TABLE),
            [
                ("A", 0),
                ("B2", 1),
                ("D", 2),
                ("T1", 1),
                ("B1", 1),
                ("C1", 0),
                ("C9", 0)
            ]
        );
    }

    // Failing example: an order by id alone (the order before the tree) differs from the tree order, so a regression to
    // it is seen. An item whose parent is not in the table is a root.
    #[test]
    fn tree_order_is_not_the_order_by_id_and_an_orphan_is_a_root() {
        const TABLE: &[Node] = &[("A", None, 3), ("B", Some("Z"), 1), ("C", Some("A"), 1)];
        let order: Vec<&str> = arranged(TABLE).iter().map(|(id, _)| *id).collect();
        assert_eq!(order, ["B", "A", "C"]);
        let mut by_id = order.clone();
        by_id.sort_unstable();
        assert_ne!(order, by_id);
        assert_eq!(arranged(TABLE)[0], ("B", 0));
    }

    // Passing example: the tree order of the real table has every item once, a child right after its parent's subtree
    // begins, and `display_key` agrees with it (an id that is not in the table comes last).
    #[test]
    fn display_key_follows_the_tree_and_puts_unknown_ids_last() {
        assert_eq!(tree_order().len(), TREE.len());
        assert!(display_key("C04-claude") < display_key("C05"));
        assert!(display_key("C05") < display_key("C04-codex"));
        assert!(display_key("C12") < display_key("C13"));
        assert!(display_key("C13") < display_key("C09"));
        assert!(display_key("T14") < display_key("ZZ-probe"));
        assert_eq!(
            (
                item_depth("C04-claude"),
                item_depth("C05"),
                item_depth("C33"),
                item_depth("ZZ-probe")
            ),
            (0, 1, 2, 0)
        );
    }
}
