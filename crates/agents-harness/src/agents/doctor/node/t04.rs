//! T04: the names in `[node] checks` and `[node.commands]` that are not a bundled checker, and the conditions of that row.

use crate::agents::doctor::conditions::conds::{Conds, Outcome as Cond};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, same_as_configured};
use crate::agents::doctor::conditions::reused_decls::same_values_text;
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::list;
use crate::msg;
use crate::msg_in;
use crate::pyjson::value::Json as J;

use super::NODE_CHECKS;

static CHECKS_KNOWN: Decl = Decl {
    id: "checks.known",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t04.cond.checks_known",
            "[node] checks に書いた名前が、すべて同梱のチェッカーの名前である（exports・cycles・mocks・deps）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static COMMANDS_KNOWN: Decl = Decl {
    id: "commands.known",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t04.cond.commands_known",
            "[node.commands] の名前がすべて同梱のチェッカーの名前で、値が空でない文字列である"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static T04_INSTALLED_SAME_AS_CONFIGURED: Decl = same_as_configured(
    "installed.same_as_configured",
    "installed",
    same_values_text,
    Reach::Always,
);

static T04_INVOCATION_SAME_AS_CONFIGURED: Decl = same_as_configured(
    "invocation.same_as_configured",
    "invocation",
    same_values_text,
    Reach::Always,
);

/// The declarations of T04, in the order they are shown.
pub static T04_DECLS: &[&Decl] = &[
    &CHECKS_KNOWN,
    &COMMANDS_KNOWN,
    &T04_INSTALLED_SAME_AS_CONFIGURED,
    &T04_INVOCATION_SAME_AS_CONFIGURED,
];

/// The names in `wanted` that are not a checker of `NODE_CHECKS`, in the order they are listed.
pub(super) fn unknown_names(wanted: &[String]) -> Vec<String> {
    wanted
        .iter()
        .filter(|name| !NODE_CHECKS.iter().any(|(known, _, _)| known == *name))
        .cloned()
        .collect()
}

/// The names in `[node.commands]` that cannot be run: a name that is not a checker of `NODE_CHECKS`, or a value that is not a non-empty
/// string. In the order written.
pub(super) fn bad_command_names(entries: &[(String, crate::config::value::Value)]) -> Vec<String> {
    entries
        .iter()
        .filter(|(name, value)| {
            let runnable = matches!(value, crate::config::value::Value::Str(text) if !text.trim().is_empty());
            !(runnable && NODE_CHECKS.iter().any(|(known, _, _)| known == name))
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// The T04 row: `unknown` (not empty) lists the names in `[node] checks` that are not a checker, and `bad_commands` the names in
/// `[node.commands]` that cannot be run, with the known names.
pub(super) fn unknown_names_row(unknown: &[String], bad_commands: &[String], origin: Origin) -> Row {
    let mut known: Vec<&str> = NODE_CHECKS.iter().map(|(name, _, _)| *name).collect();
    known.sort_unstable();
    let mut evidence = J::obj();
    evidence.set("known", J::strings(&known));
    let mut problems = Vec::new();
    if !unknown.is_empty() {
        evidence.set("unknownChecks", unknown.to_vec());
        problems.push(msg!(
            "doctor.t04.unknown_names",
            "[node] checks に知らない名前がある: {names}。綴りを直すか、その名前を削除する",
            names = list(unknown)
        ));
    }
    if !bad_commands.is_empty() {
        evidence.set("unknownCommands", bad_commands.to_vec());
        problems.push(msg!(
            "doctor.t04.unknown_commands",
            "[node.commands] に知らない名前か空のコマンドがある: {names}。名前を直すか、コマンドを書くか、その行を削除する",
            names = list(bad_commands)
        ));
    }
    // The row exists only for a problem, and it fails every cell: the two conditions of the settings cell say which side is wrong
    // (the names are the reason), and the other cells are judged by the same conditions.
    let mut conds = Conds::new(T04_DECLS);
    for (decl, bad) in [(&CHECKS_KNOWN, unknown), (&COMMANDS_KNOWN, bad_commands)] {
        if bad.is_empty() {
            conds.put(decl, "", Cond::Pass, "");
        } else {
            conds.put(decl, "", Cond::Fail, list(bad));
        }
    }
    conds.same_as(&T04_INSTALLED_SAME_AS_CONFIGURED, "configured");
    conds.same_as(&T04_INVOCATION_SAME_AS_CONFIGURED, "configured");
    Row::new("T04", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(crate::agents::doctor::words::notes(&problems))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::FAIL;
    use crate::config::value::Value;
    use crate::here;
    use crate::test_support::strings;

    fn origin() -> Origin {
        here!("tests")
    }

    // A listed name that is a checker is not unknown; a spelling mistake is, and the order of the list is kept.
    #[test]
    fn only_names_that_are_not_checkers_are_unknown() {
        assert!(unknown_names(&strings(&["exports", "cycles", "mocks", "deps"])).is_empty());
        assert!(unknown_names(&[]).is_empty());
        assert_eq!(
            unknown_names(&strings(&["mock", "exports", "dep"])),
            strings(&["mock", "dep"])
        );
    }

    // A registered command that cannot run is a bad name: a name that is not a checker, or a value that is not a non-empty string.
    // A pair: a checker with a command is not bad.
    #[test]
    fn a_registered_command_that_cannot_run_is_a_bad_name() {
        let entry = |name: &str, value: Value| (name.to_string(), value);
        let entries = vec![
            entry("exports", Value::str("bun a.ts")),
            entry("exprots", Value::str("bun b.ts")),
            entry("cycles", Value::str("  ")),
            entry("mocks", Value::Bool(true)),
        ];
        assert_eq!(bad_command_names(&entries), strings(&["exprots", "cycles", "mocks"]));
        assert!(bad_command_names(&entries[..1]).is_empty());
        assert!(bad_command_names(&[]).is_empty());
    }

    // The T04 row fails every cell, lists the unknown names as they are, the bad commands, and the known names sorted. Each list
    // is left out of evidence when it is empty, and the remediation names only what is wrong.
    #[test]
    fn the_unknown_names_row_fails_and_lists_both_sides() {
        let row = unknown_names_row(&strings(&["mock", "dep"]), &[], origin());
        assert_eq!(row.id, "T04");
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, FAIL, FAIL));
        assert_eq!(row.evidence.get("unknownChecks"), Some(&J::strings(&["mock", "dep"])));
        assert!(row.evidence.get("unknownCommands").is_none());
        assert_eq!(
            row.evidence.get("known"),
            Some(&J::strings(&["cycles", "deps", "exports", "mocks"]))
        );
        assert!(row.remediation.contains("mock") && row.remediation.contains("dep"));

        let row = unknown_names_row(&[], &strings(&["exprots"]), origin());
        assert!(row.evidence.get("unknownChecks").is_none());
        assert_eq!(row.evidence.get("unknownCommands"), Some(&J::strings(&["exprots"])));
        assert!(row.remediation.contains("exprots") && row.remediation.contains("[node.commands]"));
    }
}
