//! T15: the lag of the versions of the agent CLIs (claude and codex).

use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::NO_LATEST;
use crate::agents::doctor::conditions::words::{Arg, Label};
use crate::agents::doctor::row::{NOT_CHECKED, Row, disabled};
use crate::agents::doctor::words::{list, notes};
use crate::clock::now_ms;
use crate::here;
use crate::i18n::Lang;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::watch::cli::machine;
use crate::watch::core::tools::{Standing, standing};
use crate::watch::io::releases_cache;
use crate::watch::io::tool_versions::{TTL_MS, ToolSpec, ToolVersions};
use crate::{msg, msg_in};

fn none_on_path_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t15.cond.none_on_path",
        "PATH にある CLI が 1 つも無い（確認対象の CLI がインストールされていない）"
    )
}

fn unrankable_reason(lang: Lang, version: &str) -> String {
    msg_in!(
        lang,
        "doctor.t15.cond.unrankable",
        "インストール済みのバージョン {version} と最新の Release の、どちらが新しいか比較できない",
        version = version
    )
}

/// The condition of the three cells together: a CLI to watch is on PATH. With none on PATH there is nothing to check, so every
/// cell is `missing` (a CLI that is not on PATH is left out when another one is, and has no condition of its own).
static ON_PATH: Decl = Decl {
    id: "on_path.any",
    cell: CellOf::All3,
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t15.cond.on_path",
            "確認対象の CLI（[watch] tool_repos。既定は claude と codex）が 1 つ以上 PATH にある"
        )
    },
    exceptions: &[Exc {
        name: "none",
        outcome: Outcome::Missing,
        arg: Arg::Reason,
        reason: none_on_path_reason,
    }],
    reach: Reach::Always,
};

/// The condition of the configured cell for each CLI that is on PATH and printed a version: it can be ranked against the newest Release.
/// A lag is advice, so a CLI that is behind passes (the note says what to run). A CLI whose version could not be read has no
/// such condition: the cell stays as it is, and the invocation cell fails.
static RANKABLE: Decl = Decl {
    id: "rankable",
    cell: CellOf::One("configured"),
    per: Per::Runtime(Label::Command),
    text: |lang, command| {
        msg_in!(
            lang,
            "doctor.t15.cond.rankable",
            "{command} のインストール済みのバージョンを、最新の Release と比較できる（遅れは助言なので、遅れていても pass）",
            command = command
        )
    },
    exceptions: &[
        Exc {
            name: "unrankable",
            outcome: Outcome::NotChecked,
            arg: Arg::Version,
            reason: unrankable_reason,
        },
        NO_LATEST,
    ],
    reach: Reach::Always,
};

/// The condition of the invocation cell for each CLI that is on PATH: `--version` prints a version.
static PRINTS_VERSION: Decl = Decl {
    id: "prints_version",
    cell: CellOf::One("invocation"),
    per: Per::Runtime(Label::Command),
    text: |lang, command| {
        msg_in!(
            lang,
            "doctor.t15.cond.prints_version",
            "{command} --version がバージョンを出力する",
            command = command
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The declarations of T15, in the order they are shown.
pub static DECLS: &[&Decl] = &[&ON_PATH, &RANKABLE, &PRINTS_VERSION];

/// What was seen of one CLI: whether it is on PATH, and what `ToolVersions` read (its version, the newest Release, and why either is missing).
#[derive(Clone, Debug, Default)]
struct Seen {
    command: String,
    repo: String,
    on_path: bool,
    /// The file that `command` resolves to on PATH, which is what `--version` started.
    path: Option<String>,
    version: Option<String>,
    error: Option<String>,
    latest: Option<String>,
    latest_error: Option<String>,
}

impl Seen {
    fn standing(&self) -> Standing {
        standing(self.version.as_deref(), self.latest.as_deref())
    }
}

fn standing_name(standing: Standing) -> &'static str {
    match standing {
        Standing::Behind => "behind",
        Standing::Current => "current",
        Standing::Ahead => "ahead",
        Standing::Unrankable => "unrankable",
        Standing::Unknown => "unknown",
    }
}

/// The 3 cells and what to tell the reader, from what was seen. Pure, so the table of cases below can cover every standing without a network.
///
/// - `installed`: the CLIs that are on PATH are installed. A CLI that is not on PATH is left out, with a note: a CI runner or a machine that uses only one
///   of the two has no reason to be red (the release smoke needs `harness doctor` to exit 0), so it does not turn the cell into a fail. When no CLI at all
///   is on PATH, there is nothing to check and all three cells are `missing` (the item is `missing`, which does not stop the exit code, and the
///   remediation says what to do).
/// - `invocation`: `--version` of a CLI that is on PATH printed a version. One that did not (a hang, no version in the output) is fail.
/// - `configured` (the lag, as in T13): behind is **pass with a note** (a lag is advice about the machine, not a defect of the clone, and a Release that
///   came out an hour ago must not stop a commit or a Release of the harness; the line shows the note). Unrankable and the newest Release being out of
///   reach are not checked (it depends on the network or on the version text), with the reason and a note, never `missing`.
///
/// The stages: the CLIs that are not on PATH are left out with a note (`note_absent`), return at once if none is on PATH (`note_nothing_to_run`), and
/// each CLI that is on PATH is judged by `judge_tool` (`note_no_version` if its version cannot be read, otherwise one of `note_behind`,
/// `note_unrankable`, `note_no_latest` and `note_ahead` by its standing).
fn judge(seen: &[Seen]) -> Judged {
    let mut judged = Judged::new();
    let absent: Vec<&Seen> = seen.iter().filter(|tool| !tool.on_path).collect();
    let present: Vec<&Seen> = seen.iter().filter(|tool| tool.on_path).collect();
    note_absent(&mut judged, &absent);
    if note_nothing_to_run(&mut judged, &present) {
        return judged;
    }
    judged.conds.put(&ON_PATH, "", Outcome::Pass, "");
    for tool in &present {
        judge_tool(&mut judged, tool);
    }
    judged
}

/// The CLIs that are not on PATH: they are left out of the check, and a note names them and says what to do (the installed cell stays as it is for the
/// CLIs that are on PATH). Does nothing for an empty list.
fn note_absent(judged: &mut Judged, absent: &[&Seen]) {
    if absent.is_empty() {
        return;
    }
    let commands: Vec<&str> = absent.iter().map(|tool| tool.command.as_str()).collect();
    judged.remediation.push(msg!(
        "doctor.t15.not_installed",
        "{commands} は PATH に無いので確認していない",
        commands = list(&commands)
    ));
    judged.remediation.push(msg!(
        "doctor.t15.install_or_drop",
        "インストールするか、使わない CLI を外す（[watch] tool_repos に、使う CLI だけを <コマンド>=<owner>/<repo> で書く）"
    ));
}

/// The cells when no CLI is on PATH: all three are `missing` (there is nothing to check, and the user has not installed a CLI to watch), with the note
/// that says so. Returns whether it did so (the caller returns at once, as there is nothing to run or compare).
fn note_nothing_to_run(judged: &mut Judged, present: &[&Seen]) -> bool {
    if !present.is_empty() {
        return false;
    }
    judged.conds.put_exc(&ON_PATH, "", "none", "");
    judged.remediation.push(msg!(
        "doctor.t15.nothing_to_run",
        "バージョンを確認できる CLI が 1 つも無い（PATH にある CLI が無い）。確認対象の CLI をインストールする"
    ));
    true
}

/// One CLI that is on PATH: if its version could not be read, the invocation cell fails; otherwise its standing decides the configured cell and the notes.
fn judge_tool(judged: &mut Judged, tool: &Seen) {
    let Some(version) = &tool.version else {
        note_no_version(judged, tool);
        return;
    };
    judged.conds.put(&PRINTS_VERSION, &tool.command, Outcome::Pass, "");
    match tool.standing() {
        Standing::Behind => note_behind(judged, tool, version),
        Standing::Unrankable => note_unrankable(judged, tool, version),
        Standing::Unknown => note_no_latest(judged, tool),
        Standing::Ahead => note_ahead(judged, tool, version),
        Standing::Current => judged.conds.put(&RANKABLE, &tool.command, Outcome::Pass, ""),
    }
}

/// `--version` printed no version: the invocation cell fails. Doctor has already started the command, so the remediation does not ask the
/// reader to start it again: it names the file that was started and what to change (the CLI is broken, or something else is in front of it on PATH).
fn note_no_version(judged: &mut Judged, tool: &Seen) {
    judged.conds.put(
        &PRINTS_VERSION,
        &tool.command,
        Outcome::Fail,
        tool.error.clone().unwrap_or_default(),
    );
    judged.remediation.push(msg!(
        "doctor.t15.no_version",
        "{command} --version からバージョンを読めない（{why}。実行したのは {path}）。{command} をインストールし直す。実行されたファイルが {command} 本体でなければ（別のツールやラッパー）、PATH の前のほうから外す",
        command = tool.command,
        why = tool.error.clone().unwrap_or_default(),
        path = tool.path.clone().unwrap_or_else(|| tool.command.clone())
    ));
}

/// Behind: only a note that says what to run. The cells stay as they are (a lag is advice, not a defect).
fn note_behind(judged: &mut Judged, tool: &Seen, version: &str) {
    judged.conds.put(&RANKABLE, &tool.command, Outcome::Pass, "");
    judged.remediation.push(msg!(
        "doctor.t15.behind",
        "{command} {version} → {latest} がリリースされている。`{command} update` でインストールする（harness watch が動いていて [watch] tools_auto_update が有効なら、自動でインストールされる）",
        command = tool.command,
        version = version,
        latest = tool.latest.clone().unwrap_or_default()
    ));
}

/// Unrankable: the configured cell is not checked, because the installed version and the newest Release cannot be compared.
fn note_unrankable(judged: &mut Judged, tool: &Seen, version: &str) {
    judged.conds.put_exc(&RANKABLE, &tool.command, "unrankable", version);
    judged.not_checked.push((
        "configured",
        msg!(
            "doctor.t15.unrankable",
            "{command} のインストール済みのバージョン {version} と最新の Release {latest} は、どちらが新しいか比較できない",
            command = tool.command,
            version = version,
            latest = tool.latest.clone().unwrap_or_default()
        ),
    ));
    judged.remediation.push(msg!(
        "doctor.t15.compare_by_hand",
        "{command} のバージョン {version} は、doctor が新旧を判定できない形式である。最新の Release にするには `{command} update` を実行する。遅れを確認しなくてよい CLI は、[watch] tool_repos から {command} を外す",
        command = tool.command,
        version = version
    ));
}

/// No newest Release: it is out of reach, so the configured cell is not checked (it depends on the network), with the reason and a note.
fn note_no_latest(judged: &mut Judged, tool: &Seen) {
    judged.conds.put_exc(
        &RANKABLE,
        &tool.command,
        "no_latest",
        tool.latest_error.as_deref().unwrap_or_default(),
    );
    judged.not_checked.push((
        "configured",
        msg!(
            "doctor.t15.no_latest",
            "{command} の最新の Release が分からない（{why}）",
            command = tool.command,
            why = tool.latest_error.clone().unwrap_or_default()
        ),
    ));
    judged.remediation.push(msg!(
        "doctor.t15.retry_later",
        "GitHub に接続できる状態で、{command} について doctor をもう一度実行する（レート制限中なら、時間を置く）",
        command = tool.command
    ));
}

/// Ahead (a prerelease, for example): only a note. The cells stay as they are.
fn note_ahead(judged: &mut Judged, tool: &Seen, version: &str) {
    judged.conds.put(&RANKABLE, &tool.command, Outcome::Pass, "");
    judged.remediation.push(msg!(
        "doctor.t15.ahead",
        "{command} {version} は最新の Release {latest} より新しい（prerelease など）",
        command = tool.command,
        version = version,
        latest = tool.latest.clone().unwrap_or_default()
    ));
}

/// The answer of `judge`: the conditions (the cells follow them), the reason each cell that is not checked is not checked (for
/// `notCheckedHere`), and what to do.
struct Judged {
    conds: Conds,
    not_checked: Vec<(&'static str, String)>,
    remediation: Vec<String>,
}

impl Judged {
    /// The start of `judge`: no condition yet, no reason and no remediation.
    fn new() -> Judged {
        Judged {
            conds: Conds::new(DECLS),
            not_checked: Vec::new(),
            remediation: Vec::new(),
        }
    }

    /// The value of a cell, from its conditions.
    #[cfg(test)]
    fn cell(&self, name: &str) -> crate::agents::doctor::row::Verdict {
        self.conds.verdict(name)
    }
}

/// What `ToolVersions` reads for the CLIs that are on PATH. A CLI that is not on PATH is not started and GitHub is not asked about it, so a machine
/// without the CLIs (a CI runner) makes no request. The answers and the back-off are kept in the cache file that `harness watch` and the other runs of
/// `doctor` share, so running this again within ten minutes asks GitHub nothing.
fn observe(tools: &[ToolSpec], api: &str) -> Vec<Seen> {
    let found: Vec<ToolSpec> = tools
        .iter()
        .filter(|tool| pin::exe::which(&tool.command).is_some())
        .cloned()
        .collect();
    let user_agent = format!("agents-harness/{}", env!("CARGO_PKG_VERSION"));
    let rows = if found.is_empty() {
        Vec::new()
    } else {
        ToolVersions::with_api(found, api, &user_agent, TTL_MS)
            .with_store(releases_cache::dir(), true)
            .rows(now_ms())
            .unwrap_or_default()
    };
    tools
        .iter()
        .map(|tool| {
            let row = rows.iter().find(|row| row.name == tool.command);
            Seen {
                command: tool.command.clone(),
                repo: tool.repo.clone(),
                on_path: row.is_some(),
                path: pin::exe::which(&tool.command).map(|path| path.display().to_string()),
                version: row.and_then(|row| row.version.clone()),
                error: row.and_then(|row| row.error.clone()),
                latest: row.and_then(|row| row.latest.clone()),
                latest_error: row.and_then(|row| row.latest_error.clone()),
            }
        })
        .collect()
}

/// The conditions, by cell. Shared by the three cells: a CLI to watch is on PATH (`on_path.any.<cell>`, `missing` when none is). For each
/// CLI that is on PATH: configured `<command>.rankable` (not checked when the versions cannot be ranked or the newest Release is out of
/// reach; a lag passes), invocation `<command>.prints_version` (fails when `--version` prints none; such a CLI has no `rankable`). A CLI
/// that is not on PATH has no condition, so it changes no cell.
///
/// T15: the installed versions of the CLIs of `[watch] tools` against the newest Release of each (the same readers as `harness watch`, so the same
/// answer). `[watch] tools = false` is `disabled`. It only reads: it never runs `<command> update`. GitHub's `releases/latest` carries no minimum release age, and
/// these CLIs are not installed through mise, so T13's hidden Releases do not apply: a Release published just now counts as the newest at once.
pub fn check_t15() -> Vec<Row> {
    let origin = here!("check_t15");
    let settings = machine::settings();
    let Some(tools) = &settings.tools else {
        return vec![disabled(
            "T15",
            &msg!(
                "doctor.t15.off",
                "[watch] tools が false なので、CLI のバージョンは確認しない"
            ),
            None,
            origin,
        )];
    };
    let seen = observe(tools, &settings.github_api);
    let mut judged = judge(&seen);
    // An entry that was left out changes no cell; it is a note, as a CLI that is behind is.
    judged.remediation.extend(settings.tool_problems.iter().cloned());
    let mut evidence = J::obj();
    evidence.set("githubApi", settings.github_api.as_str());
    let mut listed = J::obj();
    for tool in &seen {
        let mut one = J::obj();
        one.set("repo", tool.repo.as_str())
            .set("onPath", tool.on_path)
            .set("path", tool.path.clone())
            .set("version", tool.version.clone())
            .set("latest", tool.latest.clone())
            .set("standing", standing_name(tool.standing()))
            .set("error", tool.error.clone())
            .set("latestError", tool.latest_error.clone());
        listed.set(&tool.command, one);
    }
    evidence.set("tools", listed);
    for (cell, why) in &judged.not_checked {
        let entry = evidence.entry(NOT_CHECKED);
        let text = match entry.get(cell).and_then(J::as_str) {
            Some(known) => notes(&[known.to_string(), why.clone()]),
            None => why.clone(),
        };
        entry.set(cell, text);
    }
    vec![
        Row::new("T15", origin)
            .judged(judged.conds)
            .evidence(evidence)
            .remediation(notes(&judged.remediation)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::row::{FAIL, MISSING, PASS, UNCHECKED, Verdict};

    fn tool(command: &str, version: Option<&str>, latest: Option<&str>) -> Seen {
        Seen {
            command: command.to_string(),
            repo: format!("owner/{command}"),
            on_path: true,
            path: Some(format!("/usr/bin/{command}")),
            version: version.map(str::to_string),
            error: version.is_none().then(|| "hang".to_string()),
            latest: latest.map(str::to_string),
            latest_error: latest.is_none().then(|| "no network".to_string()),
        }
    }

    /// The state `judge` starts a CLI from: a CLI to watch is on PATH, so every cell passes until a note changes it.
    fn started() -> Judged {
        let mut judged = Judged::new();
        judged.conds.put(&ON_PATH, "", Outcome::Pass, "");
        judged
    }

    fn cells(seen: &[Seen]) -> [Verdict; 3] {
        let judged = judge(seen);
        [
            judged.cell("configured"),
            judged.cell("installed"),
            judged.cell("invocation"),
        ]
    }

    #[test]
    fn the_cells_follow_what_was_seen() {
        // Passing examples: the same version, and a prerelease that is newer than the latest Release.
        assert_eq!(
            cells(&[
                tool("a", Some("1.0.0"), Some("1.0.0")),
                tool("b", Some("2.0.0-rc.1"), Some("1.9.0"))
            ]),
            [PASS, PASS, PASS]
        );
        // Behind is pass with a note that says what to run (never fail or missing); an unrankable pair is not checked.
        let behind = judge(&[tool("a", Some("1.0.0"), Some("1.1.0"))]);
        assert_eq!(
            [
                behind.cell("configured"),
                behind.cell("installed"),
                behind.cell("invocation")
            ],
            [PASS, PASS, PASS]
        );
        let note = behind.remediation.concat();
        assert!(note.contains("a 1.0.0 → 1.1.0") && note.contains("a update"), "{note}");
        assert_eq!(
            cells(&[tool("a", Some("nightly"), Some("1.1.0"))]),
            [UNCHECKED, PASS, PASS]
        );
        let ahead = judge(&[tool("a", Some("1.2.0-rc.1"), Some("1.1.0"))]);
        assert!(ahead.remediation.concat().contains("より新しい"));
        // Not reaching the newest Release is not checked, with the reason and a note (never `missing`).
        let offline = judge(&[tool("a", Some("1.0.0"), None)]);
        assert_eq!(offline.cell("configured"), UNCHECKED);
        assert!(offline.not_checked[0].1.contains("no network"));
        assert!(!offline.remediation.is_empty());
        // A CLI that hangs is fail. A CLI that is not on PATH is left out with a note, and does not hide the lag of the other
        // nor turn installed into a fail.
        assert_eq!(cells(&[tool("a", None, Some("1.0.0"))]), [PASS, PASS, FAIL]);
        let missing = Seen {
            on_path: false,
            ..tool("b", None, None)
        };
        assert_eq!(
            cells(&[tool("a", Some("1.0.0"), None), missing.clone()]),
            [UNCHECKED, PASS, PASS]
        );
        let behind_and_absent = judge(&[tool("a", Some("1.0.0"), Some("1.1.0")), missing.clone()]);
        assert_eq!(
            [
                behind_and_absent.cell("configured"),
                behind_and_absent.cell("installed"),
                behind_and_absent.cell("invocation")
            ],
            [PASS, PASS, PASS]
        );
        let note = behind_and_absent.remediation.concat();
        assert!(note.contains("a 1.0.0 → 1.1.0") && note.contains('b'), "{note}");
        // No CLI on PATH at all: all three cells are `missing`, with a remediation.
        assert_eq!(cells(std::slice::from_ref(&missing)), [MISSING, MISSING, MISSING]);
        assert!(!judge(&[missing]).remediation.is_empty());
    }

    #[test]
    fn note_absent_only_adds_a_note_for_a_missing_cli() {
        // Failing example: a CLI that is not on PATH (a note naming it; the cells stay as they are, so a machine that uses one of the two stays green).
        // Passing example: none missing, which leaves everything as it was.
        let missing = Seen {
            on_path: false,
            ..tool("b", None, None)
        };
        let mut judged = started();
        note_absent(&mut judged, &[]);
        assert_eq!(judged.cell("installed"), PASS);
        assert!(judged.not_checked.is_empty() && judged.remediation.is_empty());
        note_absent(&mut judged, &[&missing]);
        assert_eq!(
            [
                judged.cell("configured"),
                judged.cell("installed"),
                judged.cell("invocation")
            ],
            [PASS, PASS, PASS]
        );
        assert!(judged.not_checked.is_empty());
        assert_eq!(judged.remediation.len(), 2);
        assert!(judged.remediation[0].contains('b'));
    }

    #[test]
    fn note_nothing_to_run_returns_only_when_no_cli_is_on_path() {
        // Failing example: an empty list (all three cells missing, with a note, and true). Passing example: one CLI (nothing changed, false).
        let one = tool("a", Some("1.0.0"), Some("1.0.0"));
        let mut judged = started();
        assert!(!note_nothing_to_run(&mut judged, &[&one]));
        assert_eq!(
            [
                judged.cell("configured"),
                judged.cell("installed"),
                judged.cell("invocation")
            ],
            [PASS, PASS, PASS]
        );
        assert!(judged.not_checked.is_empty() && judged.remediation.is_empty());
        let mut judged = Judged::new();
        assert!(note_nothing_to_run(&mut judged, &[]));
        assert_eq!(
            [
                judged.cell("configured"),
                judged.cell("installed"),
                judged.cell("invocation")
            ],
            [MISSING, MISSING, MISSING]
        );
        assert_eq!(judged.remediation.len(), 1);
    }

    #[test]
    fn judge_tool_decides_by_the_version_and_the_standing() {
        // Failing examples: no version (invocation fail), nothing to compare with (configured not checked). Passing example: the same version.
        let mut judged = started();
        judge_tool(&mut judged, &tool("a", Some("1.0.0"), Some("1.0.0")));
        assert_eq!([judged.cell("configured"), judged.cell("invocation")], [PASS, PASS]);
        assert!(judged.not_checked.is_empty() && judged.remediation.is_empty());
        judge_tool(&mut judged, &tool("a", None, Some("1.0.0")));
        assert_eq!(judged.cell("invocation"), FAIL);
        judge_tool(&mut judged, &tool("a", Some("1.0.0"), None));
        assert_eq!(judged.cell("configured"), UNCHECKED);
    }

    #[test]
    fn the_notes_of_each_standing_change_only_their_cells() {
        // Failing examples: unrankable and no latest leave configured not checked, with the reason and a note. Passing examples: behind and ahead only add a note.
        let one = tool("a", Some("1.0.0"), Some("1.1.0"));
        let mut judged = started();
        note_behind(&mut judged, &one, "1.0.0");
        note_ahead(&mut judged, &one, "1.0.0");
        assert_eq!(judged.cell("configured"), PASS);
        assert!(judged.not_checked.is_empty());
        assert_eq!(judged.remediation.len(), 2);
        let mut judged = started();
        note_unrankable(&mut judged, &one, "nightly");
        assert_eq!(judged.cell("configured"), UNCHECKED);
        assert!(judged.not_checked[0].1.contains("nightly"));
        assert_eq!(judged.remediation.len(), 1);
        // The note says what to do (update, or drop the CLI from the watch), not to compare by hand. Failing example: the old note.
        let note = &judged.remediation[0];
        assert!(
            note.contains("a update") && note.contains("tool_repos") && note.contains("nightly"),
            "{note}"
        );
        assert!(!note.contains("見比べ"), "{note}");
        let mut judged = started();
        note_no_latest(&mut judged, &tool("a", Some("1.0.0"), None));
        assert_eq!(judged.cell("configured"), UNCHECKED);
        assert!(judged.not_checked[0].1.contains("no network"));
        assert_eq!(judged.remediation.len(), 1);
        let mut judged = started();
        note_no_version(&mut judged, &tool("a", None, Some("1.0.0")));
        assert_eq!([judged.cell("configured"), judged.cell("invocation")], [PASS, FAIL]);
        assert!(judged.remediation[0].contains("hang"));
        // The note names the file that was started and a change to make; it does not hand the check back to the reader (doctor has
        // started the command already). Failing example: a note that asks the reader to start the command by hand. Passing example: the
        // note of a command that did print a version holds no such request either.
        let note = &judged.remediation[0];
        assert!(
            note.contains("/usr/bin/a") && note.contains("インストールし直す"),
            "{note}"
        );
        assert!(!note.contains("手で") && !note.contains("確認する"), "{note}");
        let mut judged = started();
        note_behind(&mut judged, &one, "1.0.0");
        note_unrankable(&mut judged, &one, "nightly");
        assert!(!judged.remediation.concat().contains("手で起動"));
    }

    fn conditions(seen: &[Seen]) -> Vec<(String, String, Outcome, String)> {
        judge(seen)
            .conds
            .into_vec()
            .into_iter()
            .map(|c| (c.cell.to_string(), c.id, c.outcome, c.reason))
            .collect()
    }

    // A CLI that is on PATH has one condition for its version and one for its comparison with the newest Release; a CLI that is not
    // on PATH has none (it must change no cell), and one that printed no version has the first only, failed with the error (its
    // comparison is not made, and the configured cell stays as it is). Failing example: the CLI that printed nothing. Passing
    // example: the CLI that printed its version, which is current.
    #[test]
    fn each_cli_on_path_has_its_own_conditions_and_one_that_is_not_there_has_none() {
        let absent = Seen {
            on_path: false,
            ..tool("gone", None, None)
        };
        let got = conditions(&[
            tool("a", Some("1.0.0"), Some("1.0.0")),
            tool("b", None, Some("1.0.0")),
            absent,
        ]);
        let pass = |cell: &str, id: &str| (cell.to_string(), id.to_string(), Outcome::Pass, String::new());
        assert_eq!(
            got[..5],
            [
                pass("configured", "on_path.any.configured"),
                pass("installed", "on_path.any.installed"),
                pass("invocation", "on_path.any.invocation"),
                pass("invocation", "a.prints_version"),
                pass("configured", "a.rankable"),
            ]
        );
        assert_eq!(got.len(), 6, "{got:?}");
        assert_eq!(
            (got[5].0.as_str(), got[5].1.as_str(), got[5].2),
            ("invocation", "b.prints_version", Outcome::Fail)
        );
        assert_eq!(got[5].3, "hang");
        assert!(!got.iter().any(|c| c.1.starts_with("gone.") || c.1 == "b.rankable"));
    }

    // The comparison condition is not checked in two ways, each with its reason: the two versions cannot be ranked (the reason names
    // the installed version), and the newest Release is out of reach (the reason names the answer). A CLI that is behind or ahead still
    // passes. With no CLI on PATH the shared condition is `missing` in all three cells. Failing example: the first three; passing
    // example: behind and ahead.
    #[test]
    fn the_comparison_condition_is_not_checked_with_its_reason_and_a_lag_passes() {
        let rank = |version: &str, latest: Option<&str>| {
            conditions(&[tool("a", Some(version), latest)])
                .into_iter()
                .find(|c| c.1 == "a.rankable")
                .map(|c| (c.2, c.3))
                .expect("a.rankable")
        };
        let (outcome, reason) = rank("nightly", Some("1.1.0"));
        assert_eq!(outcome, Outcome::NotChecked);
        assert!(reason.contains("nightly"), "{reason}");
        let (outcome, reason) = rank("1.0.0", None);
        assert_eq!(outcome, Outcome::NotChecked);
        assert!(reason.contains("no network"), "{reason}");
        assert_eq!(rank("1.0.0", Some("1.1.0")), (Outcome::Pass, String::new()));
        assert_eq!(rank("1.2.0-rc.1", Some("1.1.0")), (Outcome::Pass, String::new()));
        let none = conditions(&[Seen {
            on_path: false,
            ..tool("a", None, None)
        }]);
        assert_eq!(
            none.iter().map(|c| (c.0.as_str(), c.2)).collect::<Vec<_>>(),
            [
                ("configured", Outcome::Missing),
                ("installed", Outcome::Missing),
                ("invocation", Outcome::Missing)
            ]
        );
    }
}
