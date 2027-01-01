//! C31: the CLI tools the harness needs.

use crate::agents::doctor::conditions::words::{Arg, Label};
use std::path::Path;

use crate::agents::doctor::common::cell::timeout_reason;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::exists_text;
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::notes;
use crate::i18n::{self, Lang};
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::files::resolve;
use super::mise::{self, Unread};
use super::tools::{HARNESS_TOOLS_REL, declared_tools};

fn no_file_reason(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.c31.cond.no_file", "ファイルが無い")
}

fn no_declaration_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c31.cond.no_declaration",
        "宣言のファイルが無いか、読めない"
    )
}

fn ready_text(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c31.cond.ready",
        "宣言のファイルがあって読め、ツールが 1 つ以上宣言されている（「設定」と同じ前提）"
    )
}

fn mise_found_text(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.c31.cond.mise_found", "mise が見つかる")
}

fn none_declared_reason(lang: Lang, _: &str) -> String {
    msg_in!(lang, "doctor.c31.cond.none_declared", "ツールが 1 つも宣言されていない")
}

fn optional_mise_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c31.no_mise_harness",
        "mise が見つからない（ハーネスのリポジトリでは必須ではない）"
    )
}

fn not_installed_reason(lang: Lang, tool: &str) -> String {
    // The command without its note: the note is in the display language, and this line can be in the other. The item's own note
    // carries both. A placeholder of the generated document (`<tool>`) is no shipped tool, so it keeps the plain command.
    let (install, _) = crate::languages::tools::install_command(&[tool.to_string()]);
    msg_in!(
        lang,
        "doctor.c31.cond.not_installed",
        "インストールされていない（{install}）",
        install = install
    )
}

fn list_unreadable_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.c31.ls_current_reason",
        "mise ls --current が読めない（{why}）",
        why = why
    )
}

fn config_ls_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.c31.config_ls",
        "mise config ls が読めない（{why}）",
        why = why
    )
}

/// The exception of the conditions that need the declaration file: it is not there or cannot be read, so they are not checked.
const NO_DECLARATION: Exc = Exc {
    name: "no_declaration",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: no_declaration_reason,
};

/// The exception of the conditions that rest on at least one declared tool: none is declared, so they are `missing` (nothing is
/// set up).
const NONE_DECLARED: Exc = Exc {
    name: "none_declared",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: none_declared_reason,
};

/// The exception of the conditions that mise is found: mise is not on PATH, which the harness repository allows (it uses mise when it
/// is there), so the condition is not checked.
const OPTIONAL_MISE: Exc = Exc {
    name: "optional",
    outcome: Outcome::NotChecked,
    arg: Arg::None,
    reason: optional_mise_reason,
};

static EXISTS: Decl = Decl {
    id: "declaration.exists",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| exists_text(lang, HARNESS_TOOLS_REL),
    exceptions: &[],
    reach: Reach::Always,
};

static READABLE: Decl = Decl {
    id: "declaration.readable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c31.cond.readable",
            "{path} が TOML として読め、[tools] が表になっている",
            path = HARNESS_TOOLS_REL
        )
    },
    exceptions: &[Exc {
        name: "no_file",
        outcome: Outcome::NotChecked,
        arg: Arg::None,
        reason: no_file_reason,
    }],
    reach: Reach::Always,
};

static DECLARED: Decl = Decl {
    id: "tools.declared",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c31.cond.declared",
            "ツールが 1 つ以上宣言されている（派生リポジトリでは、conf.d に固定したハーネスも数える）"
        )
    },
    exceptions: &[NONE_DECLARED, NO_DECLARATION],
    reach: Reach::Always,
};

/// The condition of the installed cell that the declaration is there, readable, and has a tool: the installed cell fails when the
/// file is missing or unreadable (the same as the settings cell), and is `missing` when no tool is declared.
static READY_INSTALLED: Decl = Decl {
    id: "installed.declaration_ready",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: ready_text,
    exceptions: &[NONE_DECLARED],
    reach: Reach::Always,
};

static READY_INVOCATION: Decl = Decl {
    id: "invocation.declaration_ready",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: ready_text,
    exceptions: &[NONE_DECLARED],
    reach: Reach::Always,
};

/// The condition that mise is found, for the installed cell. mise is required in a derived repository (the condition fails), and
/// the harness repository uses it when it is there (the condition is not checked).
static MISE_INSTALLED: Decl = Decl {
    id: "installed.mise_found",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: mise_found_text,
    exceptions: &[OPTIONAL_MISE],
    reach: Reach::Always,
};

static MISE_INVOCATION: Decl = Decl {
    id: "invocation.mise_found",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: mise_found_text,
    exceptions: &[OPTIONAL_MISE],
    reach: Reach::Always,
};

static TOOL_INSTALLED: Decl = Decl {
    id: "installed",
    cell: CellOf::One("installed"),
    per: Per::Runtime(Label::Tool),
    text: |lang, tool| {
        msg_in!(
            lang,
            "doctor.c31.cond.tool_installed",
            "{tool} が mise でインストールされている",
            tool = tool
        )
    },
    exceptions: &[
        Exc {
            name: "not_installed",
            outcome: Outcome::Missing,
            arg: Arg::Tool,
            reason: not_installed_reason,
        },
        Exc {
            name: "list_unreadable",
            outcome: Outcome::NotChecked,
            arg: Arg::Cause,
            reason: list_unreadable_reason,
        },
    ],
    reach: Reach::Always,
};

static READS_DECLARATION: Decl = Decl {
    id: "mise.reads_declaration",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c31.cond.reads_declaration",
            "mise が {path} を読み込んでいる（mise config ls の一覧にある）",
            path = HARNESS_TOOLS_REL
        )
    },
    exceptions: &[Exc {
        name: "config_ls_unreadable",
        outcome: Outcome::NotChecked,
        arg: Arg::Cause,
        reason: config_ls_reason,
    }],
    reach: Reach::Always,
};

static READS_CONF_D: Decl = Decl {
    id: "mise.reads_conf_d",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c31.cond.reads_conf_d",
            "mise が、ハーネスのバージョンを固定した {path} を読み込んでいる",
            path = pin::CONF_D
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

/// The declarations of C31, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &EXISTS,
    &READABLE,
    &DECLARED,
    &READY_INSTALLED,
    &MISE_INSTALLED,
    &TOOL_INSTALLED,
    &READY_INVOCATION,
    &MISE_INVOCATION,
    &READS_DECLARATION,
    &READS_CONF_D,
];

/// Puts the conditions that hold up to the point where the declaration is read (the file is there and readable, and at least
/// one tool is declared): the settings conditions and the premise of the other two cells, all `pass`.
fn put_declaration_ready(conds: &mut Conds) {
    conds.put(&EXISTS, "", Outcome::Pass, "");
    conds.put(&READABLE, "", Outcome::Pass, "");
    conds.put(&DECLARED, "", Outcome::Pass, "");
    conds.put(&READY_INSTALLED, "", Outcome::Pass, "");
    conds.put(&READY_INVOCATION, "", Outcome::Pass, "");
}

/// Reads `mise <args> --json`. If unreadable, (None, reason) (it only reads and does not install).
fn mise_json(mise: &Path, args: &[&str]) -> (Option<serde_json::Value>, String) {
    match mise::json(mise, args, mise::READ_SECONDS) {
        Ok(value) => (Some(value), String::new()),
        Err(Unread::Timeout(seconds)) => (None, timeout_reason(seconds)),
        Err(Unread::Spawn(_)) => (None, msg!("doctor.c31.no_mise", "mise を起動できない")),
        Err(Unread::Exited(done)) => {
            let out = if done.stderr.trim().is_empty() {
                &done.stdout
            } else {
                &done.stderr
            };
            let head = out.trim().lines().next().map(str::to_string);
            (None, head.unwrap_or_else(|| format!("exit {}", done.code.unwrap_or(1))))
        }
        Err(Unread::Parse(why)) => (None, why),
    }
}

/// Whether the declaration file is in the list of settings files that mise reads. None if the list cannot be read.
fn reads_file(configs: Option<&serde_json::Value>, path: &Path) -> Option<bool> {
    let rows = configs?.as_array()?;
    let target = resolve(path);
    Some(rows.iter().any(|row| {
        let raw = row.get("path").and_then(serde_json::Value::as_str).unwrap_or("");
        !raw.is_empty() && resolve(Path::new(raw)) == target
    }))
}

/// Names sorted for the evidence. Declaration order does not carry meaning.
fn sorted(tools: &[String]) -> Vec<String> {
    let mut names = tools.to_vec();
    names.sort();
    names
}

/// The row for a declaration file that does not exist (all three cells FAIL).
fn missing_row(evidence: J, origin: Origin) -> Row {
    let remediation = if is_harness() {
        msg!(
            "doctor.c31.restore",
            "{path} が無い。ハーネスのリポジトリが管理するファイルなので、git で元に戻す",
            path = HARNESS_TOOLS_REL
        )
    } else {
        msg!(
            "doctor.c31.deliver",
            "{path} が無い。harness sync を実行して配布する",
            path = HARNESS_TOOLS_REL
        )
    };
    let mut conds = Conds::new(DECLS);
    conds.put(&EXISTS, "", Outcome::Fail, "");
    conds.put_exc(&READABLE, "", "no_file", "");
    conds.put_exc(&DECLARED, "", "no_declaration", "");
    let why = no_file_reason(i18n::language::current(), "");
    conds.put(&READY_INSTALLED, "", Outcome::Fail, why.as_str());
    conds.put(&READY_INVOCATION, "", Outcome::Fail, why.as_str());
    Row::new("C31", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(remediation)
}

/// The row for a declaration file that cannot be read (all three cells FAIL). `error` is also put in the evidence.
fn unreadable_row(mut evidence: J, error: &str, origin: Origin) -> Row {
    evidence.set("error", error);
    let mut conds = Conds::new(DECLS);
    conds.put(&EXISTS, "", Outcome::Pass, "");
    conds.put(&READABLE, "", Outcome::Fail, error);
    conds.put_exc(&DECLARED, "", "no_declaration", "");
    conds.put(&READY_INSTALLED, "", Outcome::Fail, error);
    conds.put(&READY_INVOCATION, "", Outcome::Fail, error);
    Row::new("C31", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.c31.unreadable",
            "{path} を読めない（{why}）。ファイルを直すか、git で元に戻す",
            path = HARNESS_TOOLS_REL,
            why = error
        ))
}

/// The version pinned in conf.d. None in the harness repository itself, and when the pin is absent or empty.
fn pinned_version() -> Option<String> {
    if is_harness() {
        None
    } else {
        pin::files::read_version(root()).filter(|version| !version.is_empty())
    }
}

/// Adds the harness itself (the pin in conf.d) to the declared tools and rewrites `declared` in the evidence.
fn add_pinned_tool(tools: &mut Vec<String>, evidence: &mut J) {
    if !tools.iter().any(|name| name == pin::TOOL) {
        tools.push(pin::TOOL.to_string());
    }
    evidence.set("declared", sorted(tools)).set("pinnedConf", pin::CONF_D);
}

/// The row for a machine without mise. Required in a derived repository (the install cell FAILs); in the harness
/// repository mise is used when present, so the installed and invocation cells are not checked (the reason is under
/// `NOT_CHECKED`).
fn no_mise_row(mut evidence: J, origin: Origin) -> Row {
    let mut conds = Conds::new(DECLS);
    put_declaration_ready(&mut conds);
    if is_harness() {
        evidence.set("reason", optional_mise_reason(i18n::language::current(), ""));
        let mut draft = Draft::of(conds, evidence);
        draft.put_not_checked(&MISE_INSTALLED, "", "optional", "");
        draft.put_not_checked(&MISE_INVOCATION, "", "optional", "");
        return draft.row("C31", origin);
    }
    let why = msg!(
        "doctor.c31.no_mise_derived",
        "mise が見つからない（派生リポジトリでは必須）"
    );
    evidence.set("reason", why.as_str());
    conds.put(&MISE_INSTALLED, "", Outcome::Fail, why.as_str());
    conds.put(&MISE_INVOCATION, "", Outcome::Fail, why.as_str());
    Row::new("C31", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.c31.install_mise",
            "mise をインストールする（派生リポジトリでは必須。bootstrap は mise でインストールした harness を起動する。手順: https://mise.jdx.dev/installing-mise.html）"
        ))
}

/// The invocation cell: whether mise reads the declaration file (and conf.d when the pin is used). Records
/// `readByMise` (and `readConfD`) in the evidence, and a problem when mise does not read the file. When `mise config ls`
/// cannot be read, the cell is not checked (the reason under `NOT_CHECKED`, and the same text as a note of `draft`).
fn check_invocation(draft: &mut Draft, mise: &Path, path: &Path, pinned: bool) {
    let (configs, config_error) = mise_json(mise, &["config", "ls"]);
    let mut read_by_mise = reads_file(configs.as_ref(), path);
    let declaration_read = read_by_mise;
    let mut conf_d_read = None;
    if read_by_mise == Some(true) && pinned {
        conf_d_read = reads_file(configs.as_ref(), &root().join(pin::CONF_D));
        read_by_mise = conf_d_read;
        draft.evidence.set("readConfD", read_by_mise);
    }
    draft.evidence.set("readByMise", read_by_mise);
    let off_path = msg!("doctor.c31.cond.off_path", "mise が読み込むパスに無い");
    match declaration_read {
        None => {
            draft.put_not_checked(&READS_DECLARATION, "", "config_ls_unreadable", &config_error);
            draft.notes.push(msg!(
                "doctor.c31.config_ls_next",
                "mise config ls が読めない（{why}）。mise が動くように直してから、harness doctor をもう一度実行する",
                why = config_error
            ));
            return;
        }
        Some(false) => draft
            .conds
            .put(&READS_DECLARATION, "", Outcome::Fail, off_path.as_str()),
        Some(true) => draft.conds.put(&READS_DECLARATION, "", Outcome::Pass, ""),
    }
    if declaration_read == Some(true) && pinned {
        draft.conds.check(&READS_CONF_D, "", read_by_mise == Some(true));
    }
    if read_by_mise == Some(false) {
        let unread = if conf_d_read == Some(false) {
            pin::CONF_D
        } else {
            HARNESS_TOOLS_REL
        };
        draft.notes.push(msg!(
            "doctor.c31.unread",
            "mise が {path} を読み込んでいない。mise config ls を実行し、mise が読み込む設定ファイルを確認する",
            path = unread
        ));
    }
}

/// The installed cell when mise cannot list the installed tools: not checked, with the condition of each of `tools`. That mise does not answer is a failed
/// observation of the environment, not something the user has left unimplemented, so it is not `missing` (the reason is
/// under `NOT_CHECKED`, and the same text is a note of `draft` with how to run it again).
fn unreadable_installed(draft: &mut Draft, tools: &[String], why: &str) {
    draft.evidence.set("listError", why);
    for tool in tools {
        draft.put_not_checked(&TOOL_INSTALLED, tool, "list_unreadable", why);
    }
    draft.notes.push(msg!(
        "doctor.c31.ls_current",
        "mise ls --current の結果を読めない（{why}）。mise が動くように直してから、harness doctor をもう一度実行する",
        why = why
    ));
}

/// The entity cell: whether every declared tool is installed. Records `sources` and `missing` (or `listError`) in
/// the evidence, and adds to the notes of `draft` the command to install for each reason it is not `pass`. `missing` when a declared tool
/// is not installed; not checked when mise cannot list the installed tools (the note has how to run it again).
fn check_installed(draft: &mut Draft, mise: &Path, tools: &[String]) {
    let (current, list_error) = mise_json(mise, &["ls", "--current"]);
    let Some(current) = current.as_ref().and_then(serde_json::Value::as_object) else {
        unreadable_installed(draft, tools, &list_error);
        return;
    };
    let (found, missing) = mise::split_installed(tools, current);
    let mut sources = J::obj();
    for (name, source) in &found {
        sources.set(name, source.as_str());
    }
    draft.evidence.set("sources", sources).set("missing", missing.clone());
    if !missing.is_empty() {
        draft.notes.push(msg!(
            "doctor.c31.not_installed",
            "宣言したツールがインストールされていない。{install} を実行する",
            install = crate::languages::tools::install_hint(&missing)
        ));
    }
    for tool in tools {
        if missing.contains(tool) {
            draft.conds.put_exc(&TOOL_INSTALLED, tool, "not_installed", tool);
        } else {
            draft.conds.put(&TOOL_INSTALLED, tool, Outcome::Pass, "");
        }
    }
}

/// The row for when no tool is declared (an empty `[tools]` and no pin): not set up (`missing`), with where to add the
/// tools.
fn no_tools_row(evidence: J, origin: Origin) -> Row {
    let mut conds = Conds::new(DECLS);
    conds.put(&EXISTS, "", Outcome::Pass, "");
    conds.put(&READABLE, "", Outcome::Pass, "");
    conds.put_exc(&DECLARED, "", "none_declared", "");
    conds.put_exc(&READY_INSTALLED, "", "none_declared", "");
    conds.put_exc(&READY_INVOCATION, "", "none_declared", "");
    Row::new("C31", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(msg!(
            "doctor.c31.add_tools",
            "{path} の [tools] に、ハーネスが使うツールを追加する",
            path = HARNESS_TOOLS_REL
        ))
}

/// C31: whether the CLI tools the harness needs are declared separately from the project's settings and visible to
/// mise. In a clone in the package form, the harness itself (the pin in conf.d) is checked in the same way.
///
/// The stages: the declaration file exists (`missing_row`), it is readable (`unreadable_row`), the pin is added
/// (`pinned_version`, `add_pinned_tool`), at least one tool is declared (`no_tools_row`), mise exists (`no_mise_row`),
/// mise reads the files (`check_invocation`), the tools are installed (`check_installed`).
pub fn check_c31() -> Vec<Row> {
    let origin = here!("check_c31");
    let path = root().join(HARNESS_TOOLS_REL);
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("path", HARNESS_TOOLS_REL)
        .set("exists", path.is_file());
    if !path.is_file() {
        return vec![missing_row(draft.evidence, origin)];
    }
    let (mut tools, error) = declared_tools(&path);
    draft.evidence.set("declared", sorted(&tools));
    if !error.is_empty() {
        return vec![unreadable_row(draft.evidence, &error, origin)];
    }
    let pinned = pinned_version().is_some();
    if pinned {
        add_pinned_tool(&mut tools, &mut draft.evidence);
    }
    if tools.is_empty() {
        return vec![no_tools_row(draft.evidence, origin)];
    }
    let mise = pin::mise::find_mise();
    draft
        .evidence
        .set("mise", mise.as_ref().map(|path| path.display().to_string()));
    let Some(mise) = mise else {
        return vec![no_mise_row(draft.evidence, origin)];
    };
    put_declaration_ready(&mut draft.conds);
    draft.conds.put(&MISE_INSTALLED, "", Outcome::Pass, "");
    draft.conds.put(&MISE_INVOCATION, "", Outcome::Pass, "");
    check_invocation(&mut draft, &mise, &path, pinned);
    check_installed(&mut draft, &mise, &tools);
    let remediation = notes(&draft.notes);
    vec![draft.row("C31", origin).remediation(remediation)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::NOT_CHECKED;
    use crate::agents::doctor::row::{MISSING, PASS, UNCHECKED};

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn sorted_orders_names() {
        assert_eq!(sorted(&names(&["b", "a"])), names(&["a", "b"]));
        assert!(sorted(&[]).is_empty());
    }

    /// A row of C31 whose mise answers, with one declared tool `jq` that `how` describes: `None` is installed, `Some("not_installed")`
    /// and `Some("list_unreadable")` are the exceptions of the declaration. The other conditions pass.
    fn row_with_tool(how: Option<&str>) -> Row {
        let mut conds = Conds::new(DECLS);
        put_declaration_ready(&mut conds);
        conds.put(&MISE_INSTALLED, "", Outcome::Pass, "");
        conds.put(&MISE_INVOCATION, "", Outcome::Pass, "");
        conds.put(&READS_DECLARATION, "", Outcome::Pass, "");
        match how {
            None => conds.put(&TOOL_INSTALLED, "jq", Outcome::Pass, ""),
            Some(name) => conds.put_exc(&TOOL_INSTALLED, "jq", name, "x"),
        }
        Row::new("C31", here!("tests")).judged(conds)
    }

    // A declared tool that is not installed makes the installed cell `missing` (the user has not installed it yet), and
    // none missing makes it `pass`. A pair; with the pass cells of the other 2 cells the first is `partial`.
    #[test]
    fn a_tool_that_is_not_installed_makes_the_cell_missing() {
        use crate::agents::doctor::row::{State, item_state};
        let partial = row_with_tool(Some("not_installed"));
        assert_eq!(
            (partial.configured, partial.installed, partial.invocation),
            (PASS, MISSING, PASS)
        );
        assert_eq!(item_state(&partial), State::Partial);
        let whole = row_with_tool(None);
        assert_eq!(
            (whole.configured, whole.installed, whole.invocation),
            (PASS, PASS, PASS)
        );
        assert_eq!(item_state(&whole), State::Implemented);
    }

    // No declared tool gives `missing` (all 3 cells missing, with where to add the tools). A pair with a row that has a
    // pass cell: it is not `missing`.
    #[test]
    fn no_declared_tool_is_missing() {
        use crate::agents::doctor::row::{State, item_state};
        let row = no_tools_row(J::obj(), here!("tests"));
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (MISSING, MISSING, MISSING)
        );
        assert_eq!(item_state(&row), State::Missing);
        assert!(row.remediation.contains(HARNESS_TOOLS_REL));
        assert_ne!(item_state(&row_with_tool(Some("not_installed"))), State::Missing);
    }

    // When mise cannot list the installed tools, the installed cell is not checked (the reason under `NOT_CHECKED`, a note
    // in the notes), so the item is not `partial`: the observation of the environment failed, which the user has not
    // left unimplemented. A pair with a declared tool that is not installed, which is `missing` and `partial`.
    #[test]
    fn an_unreadable_list_of_installed_tools_is_not_checked_and_not_partial() {
        use crate::agents::doctor::row::{State, item_state};
        let mut draft = Draft::new(DECLS);
        unreadable_installed(&mut draft, &["ripgrep".to_string()], "timeout");
        assert!(
            draft
                .evidence
                .get(NOT_CHECKED)
                .and_then(|reasons| reasons.get("installed"))
                .is_some_and(J::truthy)
        );
        assert_eq!(draft.notes.len(), 1);
        let row = row_with_tool(Some("list_unreadable"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, UNCHECKED, PASS));
        assert_eq!(item_state(&row), State::Implemented);
        assert_eq!(item_state(&row_with_tool(Some("not_installed"))), State::Partial);
    }
}
