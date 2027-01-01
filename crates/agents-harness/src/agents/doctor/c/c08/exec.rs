//! C08: the part that finds the formatter through a `mise exec` line and compares it with what mise declares.
//!
//! Given the command of `[advisory.format]`, this reads the tool after `--` of `mise exec`, looks for it through mise
//! without starting it, and, when it is not found, asks `mise ls --current --json` and the tool specs of the line what is
//! declared, to tell a tool that is not installed from a broken declaration. Only C08 reads this (C25 and C31 read mise
//! through `crates/agents-harness/src/agents/doctor/c/mise.rs`). The cells, the declarations and the verdict of the item stay in `crates/agents-harness/src/agents/doctor/c/c08.rs`.

use std::path::Path;

use super::super::mise::{self, Unread};
use super::{Found, Why};
use crate::agents::doctor::common::cell::timeout_reason;
use crate::agents::doctor::common::root;
use crate::process::{self, Failure};
use crate::pyjson::value::Json as J;
use crate::{msg, pin};

/// The exit code the probe script returns when the tool is not found (mise passes the code of the command through).
const NOT_FOUND: i32 = 44;

/// Seconds to wait for `mise exec` to look for the tool.
const PROBE_SECONDS: u64 = 30;

/// The probe that mise runs: prints where the tool is, without starting it, so no file is written.
const PROBE_SCRIPT: &str = "command -v \"$1\" || exit 44";

/// The tool after `--` when `argv` is `mise exec ... -- <tool> ...` (the launcher that runs a tool of mise). None for any
/// other shape (including `mise exec` with no `--`, where the tool cannot be told from the options).
pub(super) fn mise_exec_tool(argv: &[String]) -> Option<(usize, &str)> {
    let head = Path::new(argv.first()?).file_name()?.to_str()?;
    if head != "mise" || !matches!(argv.get(1).map(String::as_str), Some("exec" | "x")) {
        return None;
    }
    let dashes = argv.iter().position(|arg| arg == "--")?;
    Some((dashes, argv.get(dashes + 1)?.as_str()))
}

/// A tool that mise declares for this repository (a key of `mise ls --current --json`).
#[derive(Debug, PartialEq)]
struct Declared {
    /// The name with its version, e.g. `npm:prettier@3.0.0`.
    label: String,
    /// The name without the backend and the scope, e.g. `prettier` for `npm:prettier` and `biome` for `npm:@biomejs/biome`.
    short: String,
    installed: bool,
}

/// What `mise ls --current --json` and the tool specs of `mise exec` say about the formatter that was not found.
#[derive(Debug, PartialEq)]
enum Absence {
    /// A declared tool with the name of the formatter is not installed (what to install).
    Declared(Vec<String>),
    /// No name matches, but declared tools are not installed; the formatter may be the executable of one of them (the
    /// names of the tools not installed).
    Unclear(Vec<String>),
    /// Every declared tool is installed, and none provides the formatter: the declaration is broken.
    Broken,
}

/// Reads the table of `mise ls --current --json`. An error is the reason it could not be read.
fn parse_declared(value: &serde_json::Value) -> Result<Vec<Declared>, String> {
    let Some(table) = value.as_object() else {
        return Err("not an object".to_string());
    };
    Ok(table
        .iter()
        .map(|(key, entries)| {
            let version = entries
                .as_array()
                .map_or(&[][..], Vec::as_slice)
                .iter()
                .find_map(|entry| entry.get("requested_version").and_then(serde_json::Value::as_str))
                .unwrap_or("");
            let label = if version.is_empty() {
                key.clone()
            } else {
                format!("{key}@{version}")
            };
            let short = key.rsplit([':', '/']).next().unwrap_or(key).to_string();
            Declared {
                label,
                short,
                installed: mise::is_installed(Some(entries)),
            }
        })
        .collect())
}

/// The tool specs written between `exec` and `--` of `mise exec` (`prettier@3`), which declare a tool for that call only.
/// They are not installed unless the tool was found.
fn exec_specs(argv: &[String], dashes: usize) -> Vec<Declared> {
    argv[2..dashes]
        .iter()
        .filter(|arg| !arg.starts_with('-') && arg.contains('@'))
        .map(|arg| {
            let key = arg.split('@').next().unwrap_or(arg);
            Declared {
                label: arg.clone(),
                short: key.rsplit([':', '/']).next().unwrap_or(key).to_string(),
                installed: false,
            }
        })
        .collect()
}

/// Tells why the formatter was not found. The name is used only to choose what to say; `Broken` needs every declared tool
/// to be installed, because the name of a tool and the name of its executable can differ (`npm:@biomejs/biome` is `biome`).
fn explain_absence(tool: &str, declared: &[Declared]) -> Absence {
    let missing: Vec<&Declared> = declared.iter().filter(|item| !item.installed).collect();
    let named: Vec<String> = missing
        .iter()
        .filter(|item| item.short == tool)
        .map(|item| item.label.clone())
        .collect();
    if !named.is_empty() {
        Absence::Declared(named)
    } else if !missing.is_empty() {
        Absence::Unclear(missing.iter().map(|item| item.label.clone()).collect())
    } else {
        Absence::Broken
    }
}

/// Asks mise which tools the repository declares (read only; nothing is installed).
fn declared_tools(mise: &Path) -> Result<Vec<Declared>, String> {
    match mise::json(mise, &["ls", "--current"], mise::READ_SECONDS) {
        Ok(value) => parse_declared(&value),
        Err(Unread::Timeout(seconds)) => Err(timeout_reason(seconds)),
        Err(Unread::Spawn(why) | Unread::Parse(why)) => Err(why),
        Err(Unread::Exited(done)) => Err(pin::mise::last_line(&done)),
    }
}

/// Whether the path is a shim of mise (`.../mise/shims/<name>`). A shim exists whether or not the tool of the requested
/// version is installed, so finding one proves nothing.
pub(super) fn is_shim(path: &str) -> bool {
    Path::new(path)
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|name| name == "shims")
}

/// The command that installs the declared tools `names`: a bare `mise install`, and in a cloud session the one that names them.
fn declared_install(names: &[String]) -> String {
    if crate::pin::mise::in_cloud_session() {
        crate::languages::tools::install_hint(names)
    } else {
        "mise install".to_string()
    }
}

/// The sentence for a formatter that was not found, and the verdict. `through_mise` is whether the command is `mise exec`,
/// the only form whose declaration can be proved broken (fail); a declared tool that is not installed, and a bare name that
/// nothing declares (a name that is not installed or a misspelled one, which cannot be told apart), are missing: the user
/// has yet to install it or fix the spelling.
fn absent(tool: &str, absence: Absence, through_mise: bool, evidence: J) -> Found {
    let (why, fix) = match absence {
        Absence::Declared(names) => (
            Why::Missing("declared_not_installed", names.join(", ")),
            msg!(
                "doctor.c08.declared_missing",
                "mise に宣言したツール {declared} がインストールされていない。{install} を実行する",
                declared = names.join(", "),
                install = declared_install(&names)
            ),
        ),
        Absence::Unclear(names) => (
            Why::Missing("declared_unclear", names.join(", ")),
            msg!(
                "doctor.c08.declared_unclear",
                "mise に宣言したツール {declared} がインストールされていないので、{tool} が無い原因を判別できない。{tool} がそのツールの実行ファイルなら {install} を実行し、そうでなければ command の綴りを直す",
                declared = names.join(", "),
                tool = tool,
                install = declared_install(&names)
            ),
        ),
        Absence::Broken if through_mise => {
            let fix = msg!(
                "doctor.c08.tool_missing",
                "mise exec で起動するフォーマッタ {tool} が、mise の宣言にも PATH にも無い。command の綴りを直すか、mise の [tools] に宣言する",
                tool = tool
            );
            (Why::Fail(fix.clone()), fix)
        }
        Absence::Broken => (
            Why::Missing("not_on_path", String::new()),
            msg!(
                "doctor.c08.not_on_path",
                "[advisory.format] の command の 1 語目 {tool} が PATH に無い。インストールしていないのか、綴りの誤りかは判別できない。{tool} がツールの実行ファイルなら、mise の [tools] に宣言して mise install を実行する。綴りの誤りなら command を直す",
                tool = tool
            ),
        ),
    };
    Found::new(why, evidence, Some(fix))
}

/// The `installed` cell when the formatter was not found (or only a shim of mise was): asks mise what is declared.
fn explain(mise: Option<&Path>, tool: &str, specs: Vec<Declared>, through_mise: bool, evidence: J) -> Found {
    let mut declared = specs;
    if let Some(mise) = mise {
        match declared_tools(mise) {
            Ok(found) => declared.extend(found),
            Err(why) => return unchecked_through_mise(evidence, &why),
        }
    }
    let absence = explain_absence(tool, &declared);
    absent(tool, absence, through_mise, evidence)
}

/// The `installed` cell for a bare name (not behind `mise exec`) that was not found: nothing is declared by the line itself.
pub(super) fn explain_bare(mise: Option<&Path>, tool: &str, evidence: J) -> Found {
    explain(mise, tool, Vec::new(), false, evidence)
}

/// Looks for the tool that `mise exec` would start, with the options of the setting (`-C`, `tool@version` and so on).
/// The tool is not started, and mise is not allowed to install anything. A shim of mise is not a finding: it exists
/// whether or not the declared version is installed, so the result would depend on the PATH of the machine.
pub(super) fn find_through_mise(mise: &Path, argv: &[String], dashes: usize, tool: &str, mut evidence: J) -> Found {
    let mut args: Vec<&str> = argv[1..=dashes].iter().map(String::as_str).collect();
    args.extend(["sh", "-c", PROBE_SCRIPT, "sh", tool]);
    let env = [("MISE_EXEC_AUTO_INSTALL", "0"), ("MISE_NOT_FOUND_AUTO_INSTALL", "0")];
    let done = match process::timed::run_with_env(mise, &args, root(), PROBE_SECONDS, &env) {
        Ok(done) => done,
        Err(failure) => {
            let why = match failure {
                Failure::Timeout => timeout_reason(PROBE_SECONDS),
                Failure::Spawn(err) => err.to_string(),
            };
            return unchecked_through_mise(evidence, &why);
        }
    };
    let found = done.stdout.trim().to_string();
    match done.code {
        Some(0) if !is_shim(&found) => {
            evidence.set("found", found);
            Found::new(Why::Pass, evidence, None)
        }
        Some(0) => {
            evidence.set("shim", found);
            explain(Some(mise), tool, exec_specs(argv, dashes), true, evidence)
        }
        Some(NOT_FOUND) => explain(Some(mise), tool, exec_specs(argv, dashes), true, evidence),
        _ => unchecked_through_mise(evidence, &pin::mise::last_line(&done)),
    }
}

/// The `installed` cell when mise ran but did not answer whether the tool exists (a failure or timeout of the probe is an
/// observation of the environment, so the cell is not checked; the reason is shown, not guessed as a missing tool).
fn unchecked_through_mise(mut evidence: J, why: &str) -> Found {
    evidence.set("reason", why);
    let fix = msg!(
        "doctor.c08.probe_failed",
        "mise でフォーマッタを検索できなかったので、あるかどうかを確認しない（{why}）",
        why = why
    );
    Found::new(Why::Unchecked("probe_failed", why.to_string()), evidence, Some(fix))
}

#[cfg(test)]
mod tests {
    use super::{
        Absence, Declared, absent, exec_specs, explain_absence, is_shim, mise_exec_tool, parse_declared,
        unchecked_through_mise,
    };
    use crate::agents::doctor::row::{FAIL, MISSING, UNCHECKED};
    use crate::pyjson::value::Json as J;

    fn argv(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn the_tool_after_the_dashes_of_mise_exec_is_the_formatter() {
        let plain = argv(&["mise", "exec", "--", "prettier", "--write", "--"]);
        assert_eq!(mise_exec_tool(&plain), Some((2, "prettier")));
        let short = argv(&["mise", "x", "node@22", "--", "prettier", "--write"]);
        assert_eq!(mise_exec_tool(&short), Some((3, "prettier")));
        let by_path = argv(&["/home/me/.local/bin/mise", "exec", "--", "ruff", "format"]);
        assert_eq!(mise_exec_tool(&by_path), Some((2, "ruff")));
    }

    #[test]
    fn other_shapes_have_no_tool_behind_a_launcher() {
        // The trailing `--` of prettier is the end of options, not a launcher.
        assert_eq!(mise_exec_tool(&argv(&["prettier", "--write", "--"])), None);
        assert_eq!(mise_exec_tool(&argv(&["mise", "run", "--", "fmt"])), None);
        assert_eq!(mise_exec_tool(&argv(&["mise", "exec", "prettier"])), None);
        assert_eq!(mise_exec_tool(&argv(&["mise", "exec", "--"])), None);
        assert_eq!(mise_exec_tool(&argv(&[])), None);
    }

    fn declared(key: &str, short: &str, installed: bool) -> Declared {
        Declared {
            label: key.to_string(),
            short: short.to_string(),
            installed,
        }
    }

    #[test]
    fn a_declared_tool_that_is_not_installed_is_named_for_the_formatter() {
        let items = [
            declared("npm:prettier@3.0.0", "prettier", false),
            declared("bun@1", "bun", true),
        ];
        assert_eq!(
            explain_absence("prettier", &items),
            Absence::Declared(vec!["npm:prettier@3.0.0".to_string()])
        );
    }

    #[test]
    fn a_name_that_matches_nothing_is_unclear_while_a_declared_tool_is_missing_and_broken_when_all_are_installed() {
        // `biome` is the executable of `npm:@biomejs/biome`, so a missing tool can be the one that provides it.
        let missing = [declared("npm:@biomejs/biome@2", "biome", false)];
        assert!(matches!(explain_absence("bio", &missing), Absence::Unclear(_)));
        let all = [declared("npm:@biomejs/biome@2", "biome", true)];
        assert_eq!(explain_absence("bio", &all), Absence::Broken);
        assert_eq!(explain_absence("anything", &[]), Absence::Broken);
    }

    #[test]
    fn mise_ls_is_read_with_the_backend_and_scope_dropped_from_the_name() {
        let text = r#"{"npm:@biomejs/biome":[{"requested_version":"2","installed":true}],
            "npm:prettier":[{"requested_version":"3.0.0","installed":false}],"bun":[]}"#;
        let value: serde_json::Value = serde_json::from_str(text).expect("JSON");
        let found = parse_declared(&value).expect("readable");
        let by = |short: &str| found.iter().find(|item| item.short == short).expect(short);
        assert_eq!(by("biome").label, "npm:@biomejs/biome@2");
        assert!(by("biome").installed);
        assert!(!by("prettier").installed);
        assert!(!by("bun").installed);
        assert_eq!(by("prettier").label, "npm:prettier@3.0.0");
        assert!(parse_declared(&serde_json::json!([])).is_err());
    }

    #[test]
    fn tool_specs_of_mise_exec_count_as_declared_but_not_installed() {
        let argv: Vec<String> = ["mise", "exec", "-C", "dir", "prettier@3", "--", "prettier"]
            .iter()
            .map(|item| (*item).to_string())
            .collect();
        let specs = exec_specs(&argv, 5);
        assert_eq!(specs.len(), 1);
        assert_eq!((specs[0].short.as_str(), specs[0].installed), ("prettier", false));
    }

    #[test]
    fn only_a_file_in_a_shims_directory_is_a_shim() {
        assert!(is_shim("/home/me/.local/share/mise/shims/prettier"));
        assert!(!is_shim(
            "/home/me/.local/share/mise/installs/npm-prettier/3.0.0/bin/prettier"
        ));
        assert!(!is_shim("prettier"));
    }

    // A declared tool that is not installed, and an unclear case, are missing; the declaration proved broken is a fail only
    // through `mise exec`, and a bare name that nothing declares is missing (a misspelling cannot be told from a name that
    // is not installed). Each verdict has its fix sentence.
    #[test]
    fn an_absent_formatter_is_missing_except_a_broken_declaration_behind_mise_exec() {
        let found = |absence: Absence, through_mise: bool| absent("fmt", absence, through_mise, J::obj());
        let declared = found(Absence::Declared(vec!["npm:fmt@1".to_string()]), true);
        let unclear = found(Absence::Unclear(vec!["npm:x@1".to_string()]), false);
        let broken_mise = found(Absence::Broken, true);
        let broken_bare = found(Absence::Broken, false);
        assert_eq!(declared.verdict(), MISSING);
        assert_eq!(unclear.verdict(), MISSING);
        assert_eq!(broken_mise.verdict(), FAIL);
        assert_eq!(broken_bare.verdict(), MISSING);
        assert!(
            [&declared, &unclear, &broken_mise, &broken_bare]
                .iter()
                .all(|item| item.fix.as_ref().is_some_and(|fix| !fix.is_empty()))
        );
    }

    // A probe of mise that failed is not checked (an observation of the environment), with the reason as the fix; it is not
    // a missing tool.
    #[test]
    fn a_failed_probe_of_mise_is_not_checked_and_keeps_its_reason() {
        let found = unchecked_through_mise(J::obj(), "boom");
        assert_eq!(found.verdict(), UNCHECKED);
        assert!(found.fix.is_some_and(|fix| fix.contains("boom")));
    }
}
