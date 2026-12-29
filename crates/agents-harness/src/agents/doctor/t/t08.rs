//! T08: no repository-specific values in the text of deny.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use crate::agents::doctor::common::cell::shown;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{env_remediation, harness_install, install_command, run_placed};
use crate::agents::doctor::common::is_harness;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::list;
use crate::data::{self};
use crate::here;
use crate::hooks::literals::{self, Literal};
use crate::i18n::Lang;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{msg, msg_in};

/// The forms that, if written directly in the text of deny / ask, point to nothing in a derived repository (`\s` is a
/// Python set). For now only ADR numbers are looked at (→ src/agents_harness/docs/hooks.md#deny-の文面に固有の値を書き戻さない).
fn foreign_ref_re() -> regex::Regex {
    regex::Regex::new(&format!(r"ADR{}*\d{{4}}", crate::pytext::SPACE)).expect("regex")
}

fn table_unread_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t08.not_checked_invocation",
        "hook の本体の文字列の一覧を読めないので、確認する対象が無い（「実体」が fail のため）"
    )
}

// The text that deny returns is fixed by the hooks bundled in the executable, so the settings have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);

static TABLE_READ: Decl = Decl {
    id: "hook_table.read",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t08.cond.table_read",
            "同梱した hook の本体の文字列リテラルの一覧を 1 件以上読める"
        )
    },
    exceptions: &[PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static NO_ADR_NUMBER: Decl = Decl {
    id: "deny.no_adr_number",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t08.cond.no_adr_number",
            "読めた文面に、`ADR` と 4 桁の番号の組み合わせが無い"
        )
    },
    exceptions: &[
        Exc {
            name: "table_unread",
            outcome: Outcome::NotChecked,
            arg: Arg::None,
            reason: table_unread_reason,
        },
        PROCESS_TIMED_OUT,
    ],
    reach: Reach::Always,
};

/// The declarations of T08, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &TABLE_READ, &NO_ADR_NUMBER];

/// The conditions of T08 with the settings put (the cell that has nothing to check).
fn fixed_conds() -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds
}

/// The body of the hook that T08 read.
struct HookTable {
    /// What was read (hookCode in evidence. It shows that the target of reading changes with the form of the clone).
    code: String,
    /// The number of files read and the table of string literals. If it could not be read, the reason it could not be
    /// read (empty if there is no location).
    read: Result<(usize, Vec<Literal>), String>,
    /// The process that did not end in time while the table was being read (None otherwise); `read` is then an error with
    /// no reason, and the table is not known.
    timed_out: Option<String>,
}

/// The body of the hook that T08 reads (→
/// docs/decisions/doctor.md#t08-は同梱した-hook-の本体の文字列リテラルの表を読む) and the translations
/// of its text (`literals::translations`). In the harness repository, it reads on the spot the table bundled into the
/// executable that is running doctor. In a clone in the package form, it makes the binary at the location of the pinned
/// version print the table with `__hooks literals` and reads that (the executable running doctor is not necessarily
/// the hook of the pinned version). The number of files is, in both cases, the number of files that appear in the
/// table (a file that has no string literal does not appear in the table).
fn hook_table() -> HookTable {
    let described = |exe: &Path| {
        msg!(
            "doctor.t08.bundled_hooks",
            "同梱した hook の本体（{exe}）",
            exe = shown(exe)
        )
    };
    let with_files = |rows: Vec<Literal>| {
        let files = rows
            .iter()
            .map(|row| row.file.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        (files, rows)
    };
    if is_harness() {
        let exe = pin::exe::current_exe().unwrap_or_default();
        return HookTable {
            code: described(&exe),
            read: Ok(with_files(literals::rows())),
            timed_out: None,
        };
    }
    let install = harness_install();
    let Some(place) = install.place.as_ref() else {
        return HookTable {
            code: msg!(
                "doctor.t08.placed_hooks",
                "同梱した hook の本体（固定したバージョンのディレクトリの {executable}）",
                executable = data::EXECUTABLE
            ),
            read: Err(String::new()),
            timed_out: None,
        };
    };
    let code = described(&pin::exe::place_executable(place));
    let Some(out) = run_placed(&["__hooks", "literals"]) else {
        return HookTable {
            code,
            read: Err(String::new()),
            timed_out: None,
        };
    };
    if out.timed_out {
        let shown = format!("{} __hooks literals", shown(&pin::exe::place_executable(place)));
        return HookTable {
            code,
            read: Err(String::new()),
            timed_out: Some(shown),
        };
    }
    let read = if out.code != 0 {
        Err(msg!(
            "doctor.t08.literals_exit",
            "__hooks literals が終了コード {code} で終わった",
            code = out.code
        ))
    } else {
        placed_literals(&out.stdout).map(with_files).ok_or_else(|| {
            msg!(
                "doctor.t08.literals_shape",
                "__hooks literals の出力が、想定した JSON ではない"
            )
        })
    };
    HookTable {
        code,
        read,
        timed_out: None,
    }
}

/// Reads the answer of `__hooks literals` (an array of {"file", "line", "text"}). If even one row has a different
/// shape, None.
fn placed_literals(stdout: &str) -> Option<Vec<Literal>> {
    let parsed = crate::pyjson::load::loads(stdout).ok()?;
    parsed
        .as_array()?
        .iter()
        .map(|row| {
            let line = match row.lookup("line")? {
                J::Int(number) => usize::try_from(*number).ok()?,
                _ => return None,
            };
            Some(Literal {
                file: row.lookup("file")?.as_str()?.to_string(),
                line,
                text: row.lookup("text")?.as_str()?.to_string(),
            })
        })
        .collect()
}

/// The row for a hook table that could not be read: installed fails, and invocation is not checked because there is
/// nothing to scan (the reason is left in `notCheckedHere`).
fn unreadable_row(evidence: J, remediation: String, reason: &str, origin: Origin) -> Row {
    let mut draft = Draft::of(fixed_conds(), evidence);
    draft.conds.put(&TABLE_READ, "", Outcome::Fail, reason);
    draft.put_not_checked(&NO_ADR_NUMBER, "", "table_unread", "");
    draft.row("T08", origin).remediation(remediation)
}

/// T08: whether the ADR numbers of the source of export are written directly in the text that guard returns. What is
/// looked at is the string literals of the bundled hook bodies (comments and doc comments are not looked at; the
/// document checks look at those) and the bundled translations of the text keyed by its mark. If
/// not even one can be read, the installed cell is fail and the invocation cell is not checked (it follows from the
/// installed cell that failed), and a remediation is shown (it does not say "no leftovers" after looking at 0 items).
pub fn check_t08() -> Vec<Row> {
    table_rows(hook_table(), here!("check_t08"))
}

/// The rows of T08 from the hook table that was read (`check_t08` without reading it).
fn table_rows(table: HookTable, origin: Origin) -> Vec<Row> {
    let (scanned, rows) = match &table.read {
        Ok((scanned, rows)) => (*scanned, rows.as_slice()),
        Err(_) => (0, &[][..]),
    };
    let pattern = foreign_ref_re();
    let hits: std::collections::BTreeSet<String> = rows
        .iter()
        .filter(|row| pattern.is_match(&row.text))
        .map(|row| format!("{}:{}", row.file, row.line))
        .collect();
    let mut draft = Draft::of(fixed_conds(), J::obj());
    draft
        .evidence
        .set("scanned", scanned)
        .set("hits", hits.iter().cloned().collect::<Vec<_>>())
        .set("hookCode", table.code.as_str());
    if let Some(shown) = &table.timed_out {
        // The table is not known, so neither "cannot be read" nor "no leftovers" can be said.
        draft.put_timed_out(&TABLE_READ, "", shown);
        draft.put_timed_out(&NO_ADR_NUMBER, "", shown);
        return vec![draft.row("T08", origin)];
    }
    if scanned == 0 {
        let why = match &table.read {
            Err(why) if !why.is_empty() => msg!("doctor.t08.why", "（{why}）", why = why),
            _ => String::new(),
        };
        let missing = msg!(
            "doctor.t08.unreadable",
            "{code}を読めない{why}",
            code = table.code,
            why = why
        );
        let reason = missing.clone();
        let remediation = if is_harness() {
            missing
        } else {
            let problems = &harness_install().problems;
            if problems.is_empty() {
                msg!(
                    "doctor.t08.reinstall",
                    "{problem}。{command} でインストールし直す",
                    problem = missing,
                    command = install_command()
                )
            } else {
                env_remediation(problems)
            }
        };
        return vec![unreadable_row(draft.evidence, remediation, &reason, origin)];
    }
    let ok = hits.is_empty();
    draft.conds.check(&TABLE_READ, "", true);
    draft.conds.put(
        &NO_ADR_NUMBER,
        "",
        if ok { Outcome::Pass } else { Outcome::Fail },
        list(&hits.iter().cloned().collect::<Vec<_>>()),
    );
    let remediation = if ok {
        String::new()
    } else {
        msg!(
            "doctor.t08.fix",
            "deny の文面から ADR の番号を削除し、参照先は [guard.docs] から取得する"
        )
    };
    vec![draft.row("T08", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, UNCHECKED};

    // The form in which T08 reads the answer of the binary at the location: it reads it if the form of the rows is
    // uniform, and it does not read it if even one row differs (the line number is a string, or there is no content),
    // if it is not an array, or if it is not JSON.
    #[test]
    fn t08_reads_placed_literals() {
        let rows = placed_literals("[{\"file\": \"a.rs\", \"line\": 3, \"text\": \"x\"}]").expect("readable");
        assert_eq!(
            rows,
            [Literal {
                file: "a.rs".to_string(),
                line: 3,
                text: "x".to_string()
            }]
        );
        assert_eq!(placed_literals("[]"), Some(Vec::new()));
        for broken in [
            "[{\"file\": \"a.rs\", \"line\": \"3\", \"text\": \"x\"}]",
            "[{\"file\": \"a.rs\", \"line\": 3}]",
            "{\"file\": \"a.rs\"}",
            "未実装",
            "",
        ] {
            assert_eq!(placed_literals(broken), None, "{broken}");
        }
    }

    // The form of T08: whitespace and newlines between the number and the text are spanned. A `\n` left as an escape is
    // not spanned.
    #[test]
    fn t08_pattern_matches_python() {
        let pattern = foreign_ref_re();
        let adr = "ADR";
        for text in [format!("{adr} 0042"), format!("x {adr}0042"), format!("{adr}\n0042")] {
            assert!(pattern.is_match(&text), "{text}");
        }
        for text in [format!("{adr}\\n0042"), format!("{adr} 42"), format!("{adr}-0042")] {
            assert!(!pattern.is_match(&text), "{text}");
        }
    }

    // A table that could not be read gives [pass, fail, not checked] with a reason for the cell that is not checked and a
    // remediation (falsifying: a reason is missing, which T03 reports; passing: the reason is under `notCheckedHere`).
    #[test]
    fn t08_unreadable_table_leaves_the_invocation_unchecked_with_a_reason() {
        let row = unreadable_row(J::obj(), "入れ直す".to_string(), "読めない", here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, FAIL, UNCHECKED));
        assert!(!row.remediation.is_empty());
        let reasons = row.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("invocation").is_some() && reasons.get("installed").is_none());
    }

    // A table that could not be read because the process did not end in time is not "cannot be read": installed and
    // invocation are not checked and there is no remediation. The pair is a table that could not be read for another reason
    // (no location), which fails installed and has a remediation.
    #[test]
    fn a_table_that_timed_out_is_not_checked_and_one_that_is_absent_fails() {
        let table = |timed_out| HookTable {
            code: "hook".to_string(),
            read: Err(String::new()),
            timed_out,
        };
        let slow = table_rows(table(Some("exe __hooks literals".to_string())), here!("test")).remove(0);
        assert_eq!(
            (slow.configured, slow.installed, slow.invocation),
            (PASS, UNCHECKED, UNCHECKED)
        );
        assert!(slow.remediation.is_empty());
        assert_eq!(slow.evidence.get("timedOut"), Some(&J::Bool(true)));
        // Both conditions are not checked, with the process as the reason, and the settings keep theirs.
        let kinds: Vec<(&str, Outcome)> = slow.conditions.iter().map(|c| (c.id.as_str(), c.outcome)).collect();
        assert_eq!(
            kinds,
            [
                ("configured.fixed", Outcome::Pass),
                ("hook_table.read", Outcome::NotChecked),
                ("deny.no_adr_number", Outcome::NotChecked)
            ]
        );
        assert!(slow.conditions[1].reason.contains("exe __hooks literals"));
        let absent = table_rows(table(None), here!("test")).remove(0);
        assert_eq!((absent.installed, absent.invocation), (FAIL, UNCHECKED));
        assert!(!absent.remediation.is_empty());
        assert!(absent.evidence.get("timedOut").is_none());
        // The pair: a table that cannot be read fails the first condition and leaves the second not checked, with its own reason.
        let kinds: Vec<(&str, Outcome)> = absent.conditions.iter().map(|c| (c.id.as_str(), c.outcome)).collect();
        assert_eq!(
            kinds,
            [
                ("configured.fixed", Outcome::Pass),
                ("hook_table.read", Outcome::Fail),
                ("deny.no_adr_number", Outcome::NotChecked)
            ]
        );
        assert!(absent.conditions[2].reason.contains("「実体」が fail"));
    }
}
