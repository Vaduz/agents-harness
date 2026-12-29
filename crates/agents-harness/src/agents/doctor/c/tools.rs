//! The declared CLI tools of the harness, read by C31, C32 and C34, and what C32 and C34 say alike about them.

use crate::agents::doctor::conditions::words::Label;
use std::path::Path;

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{env_remediation, harness_install};
use crate::agents::doctor::common::is_harness;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Form, Per, Reach};
use crate::{msg, msg_in};

/// Declaration of the tools the harness needs (linters and so on). Kept in a file separate from the project's mise
/// settings.
pub const HARNESS_TOOLS_REL: &str = ".config/mise/conf.d/harness-tools.toml";

/// The tool names in `[tools]` of the declaration file (in the order of the file). If unreadable, (empty, reason).
pub fn declared_tools(path: &Path) -> (Vec<String>, String) {
    let body = match std::fs::read_to_string(path) {
        Ok(body) => body,
        Err(err) => return (Vec::new(), crate::reasons::os_error(&err, path)),
    };
    let data: toml::Table = match body.parse() {
        Ok(data) => data,
        Err(err) => return (Vec::new(), crate::reasons::toml_error(&err, &body)),
    };
    match data.get("tools") {
        None => (Vec::new(), msg!("doctor.c31.no_tools", "[tools] の表が無い")),
        Some(toml::Value::Table(tools)) => (
            keys_in_file_order(&body, "tools", tools.keys().cloned().collect()),
            String::new(),
        ),
        Some(_) => (
            Vec::new(),
            msg!("doctor.c31.tools_not_table", "[tools] が表になっていない"),
        ),
    }
}

/// Lists the keys of a table in the order written in the file (the crate's toml reorders keys, but the written order
/// is kept because it shows in the order of sources and missing in the evidence). Takes the order from the
/// `<key> =` lines under `[<table>]`, and appends keys it could not find (such as those in an inline table) afterwards,
/// sorted.
fn keys_in_file_order(text: &str, table: &str, keys: Vec<String>) -> Vec<String> {
    let header = regex::Regex::new(r"^\[\s*([^\[\]]+?)\s*\]").expect("regex");
    let mut inside = false;
    let mut ordered: Vec<String> = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(found) = header.captures(trimmed) {
            inside = &found[1] == table;
            continue;
        }
        let Some((raw, _)) = trimmed.split_once('=').filter(|_| inside) else {
            continue;
        };
        let name = raw.trim().trim_matches('"').trim_matches('\'');
        if keys.iter().any(|key| key == name) && !ordered.iter().any(|key| key == name) {
            ordered.push(name.to_string());
        }
    }
    let mut rest: Vec<String> = keys.into_iter().filter(|key| !ordered.contains(key)).collect();
    rest.sort();
    ordered.extend(rest);
    ordered
}

/// The sentence for the settings of C32 and C34 when tools of the table are not declared in `HARNESS_TOOLS_REL`. `tools` is the
/// list of the tools that are not.
pub(super) fn undeclared_problem(tools: &str) -> String {
    msg!(
        "doctor.c_tools.undeclared",
        "次のツールを {path} の [tools] に追加する: {tools}",
        path = HARNESS_TOOLS_REL,
        tools = tools
    )
}

/// The condition of the settings cell that a tool of the table (the linter of C32, the tool that measures a language of C34) is
/// declared in `HARNESS_TOOLS_REL`: one for each tool.
pub(super) static TOOL_DECLARED: Decl = Decl {
    id: "declared",
    cell: CellOf::One("configured"),
    per: Per::Runtime(Label::Tool),
    text: |lang, tool| {
        msg_in!(
            lang,
            "doctor.c_tools.cond.declared",
            "{tool} が {path} に宣言されている",
            tool = tool,
            path = HARNESS_TOOLS_REL
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The condition of the settings cell, in a clone in the package form, that the executable of the pinned version can be started
/// (the tool of C32 and C34 is that executable).
pub(super) static INSTALL_LAUNCHABLE: Decl = Decl {
    id: "install.launchable",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c_tools.cond.launchable",
            "ハーネスの固定したバージョンの実行ファイルを起動できる"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

/// The fix to add in a clone in the package form, where the tool that runs linters and the coverage is the binary in the pinned
/// version's location. `None` in the harness repository, or if the binary can be launched.
fn install_problem() -> Option<String> {
    if is_harness() {
        return None;
    }
    let install = harness_install();
    if install.problems.is_empty() {
        None
    } else {
        Some(env_remediation(&install.problems))
    }
}

/// Puts `INSTALL_LAUNCHABLE` into the conditions of `draft`, and the fix into its notes when the binary cannot be launched (the
/// condition fails). In the harness repository there is no pinned binary, so the condition is not there.
pub(super) fn put_install_launchable(draft: &mut Draft) {
    if let Some(note) = install_problem() {
        draft.conds.put(&INSTALL_LAUNCHABLE, "", Outcome::Fail, note.as_str());
        draft.notes.push(note);
    } else if !is_harness() {
        draft.conds.put(&INSTALL_LAUNCHABLE, "", Outcome::Pass, "");
    }
}
