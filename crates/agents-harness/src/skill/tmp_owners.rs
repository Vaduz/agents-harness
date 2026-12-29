//! For each working directory under `tmp/`, shows "whether the owner session is alive" (`harness tmp-owners`).
//!
//! An entry point for a person to decide which tmp can be deleted (-> the tmp-workspace skill). The name is
//! `claude-<first 8 characters of the session id>-<work name>`, so the owner is looked up from it. The `tmp/` examined
//! is the one seen from where the command was run (cwd).
//!
//! Grounds for the judgment (it is wrong unless all are looked at; the reading and the judgment are those of `harness sessions`, in `watch::io::sessions`, so the two cannot disagree about which
//! sessions are alive):
//!
//! - Whether an owner that is not found running is over can be said only when the reading is whole (`tmp_clean::core::reading`); else the state is unknown.
//! - `<Claude home>/sessions/<pid>.json` (`~/.claude` unless `CLAUDE_CONFIG_DIR` moves it) has `sessionId` / `status`(busy|idle) / `procStart`. This is the PID <-> session
//!   id table, and the only place it can be looked up from outside.
//! - This file remains even after the session dies (measured at the export source: of 67 entries, the process was alive for 3). Its existence is not evidence
//!   of being alive. Three checks must agree: the pid can be signalled, the starttime of `/proc/<pid>/stat` matches `procStart` (PIDs are reused, so if they do not match, another
//!   process just picked up the same number), and the `ps` command of that pid is claude.
//! - `status` is looked at so that a live session that is stopped waiting for input (idle) is not mistaken for a dead session. The mtime of the conversation
//!   log alone cannot tell them apart.
//!
//! Reads Linux `/proc` and `ps`. In an environment without `/proc`, a record with no way to compare its start time is left to the other checks.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::msg;
use crate::tmp_clean::io::owners::Reading;
use crate::watch::core::ps::ProcInfo;
use crate::watch::core::sessions::claude::AgentSessionRecord;
use crate::watch::io::processes::PsReader;
use crate::watch::io::sessions::claude::{live_flags, read_session_records};

pub fn description() -> String {
    msg!(
        "tmp_owners.help",
        "tmp/ の作業ディレクトリごとに、持ち主のセッションが生きているかを表示する。

    harness tmp-owners

読むもの:
- コマンドを実行したディレクトリの tmp/ の直下。
- claude-<セッション id の先頭 8 桁>-<作業名> という名前のディレクトリは、その 8 桁で持ち主を探す。
- 持ち主は ~/.claude/sessions/<pid>.json の sessionId で探し、pid のプロセスが claude として動いていれば生きていると判断する（/proc と ps を読むので、Linux で使う）。

出力:
- ディレクトリごとに、名前・生死と状態（busy か idle）・最終更新・持ち主。idle は入力待ちで、生きている。
- 持ち主の記録が無いディレクトリは「終了している」と「(記録なし)」を表示する。
- 動いている Codex のセッションのディレクトリは、生きていると表示する。
- セッションの記録を読めないときは、生きていると分かったもの以外を「不明」と表示し、読めないものを 1 行で表示する。当たるのは、次のいずれかである。
  - Claude のホームが決まらない。
  - sessions のディレクトリを一覧できない。
  - ps が失敗した。
  - 動いている claude の記録を読めない。
  - 動いているセッションが 1 件も読めないのに、エージェントのセッションの中で実行している。
  - 動いているセッションが 1 件も読めないのに、別の HOME の claude か codex が動いている。
- エージェントの外で実行して、動いているエージェントが 1 つも無いときは、読めている。
- 最終更新は、持ち主の会話のファイルを最後に書いた時刻。claude- の形でない名前は、ディレクトリの更新時刻。入力待ちのセッションは、時刻が古くなる。
- 生きているセッションのディレクトリは、変更も削除もしない。削除するディレクトリは、人が決める。

終了コード:
    0  表示した（tmp/ が無いときも）
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/agent-rules.md#他のセッションの作業ディレクトリを使わない} を参照。"
    )
}

/// The record of one session (the content of `<Claude home>/sessions/<pid>.json`) and whether its process is alive.
struct Session {
    record: AgentSessionRecord,
    alive: bool,
}

/// Reads `<Claude home>/sessions/*.json` and builds a table of first 8 characters of the session id -> record. If there are several records with the same prefix, the live
/// one is preferred.
fn sessions_by_prefix(dir: &Path, procs: &[ProcInfo], ps_failed: bool) -> HashMap<String, Session> {
    let records = read_session_records(dir);
    let flags = live_flags(&records, procs, ps_failed);
    let mut out: HashMap<String, Session> = HashMap::new();
    for (record, alive) in records.into_iter().zip(flags) {
        let prefix: String = record.session_id.chars().take(8).collect();
        let replace = out.get(&prefix).is_none_or(|previous| alive && !previous.alive);
        if replace {
            out.insert(prefix, Session { record, alive });
        }
    }
    out
}

/// The last modification of a file (seconds since the epoch, and the nanoseconds within). Links are followed.
fn mtime(path: &Path) -> Option<(i64, u32)> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let since = modified.duration_since(UNIX_EPOCH).ok()?;
    Some((since.as_secs() as i64, since.subsec_nanos()))
}

/// The last modification of the conversation log (= the time the session last acted). None if not found.
fn last_activity(projects: &Path, prefix: &str) -> Option<(i64, u32)> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(projects)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    let mut newest: Option<(i64, u32)> = None;
    for project in dirs {
        let Ok(entries) = fs::read_dir(&project) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if !(name.starts_with(prefix) && name.ends_with(".jsonl")) {
                continue;
            }
            if let Some(found) = mtime(&entry.path())
                && newest.is_none_or(|current| found > current)
            {
                newest = Some(found);
            }
        }
    }
    newest
}

/// Python's `datetime.datetime.fromtimestamp(t).strftime("%Y-%m-%d %H:%M")` (local time. Round to microseconds, then truncate to the minute).
fn fmt(timestamp: Option<(i64, u32)>) -> String {
    let Some((seconds, nanos)) = timestamp else {
        return unknown();
    };
    // The edge where rounding to microseconds gives the next second (Python's fromtimestamp rounds, then makes the time).
    let seconds = if nanos >= 999_999_500 { seconds + 1 } else { seconds };
    crate::clock::local(seconds, ' ').chars().take(16).collect()
}

/// The state of an owner that is running.
fn alive(status: &str) -> String {
    msg!("tmp_owners.alive", "生きている ({status})", status = status)
}

/// What is said when it cannot be told.
fn unknown() -> String {
    msg!("tmp_owners.unknown", "不明")
}

/// The state of an owner that is not running.
fn dead() -> String {
    msg!("tmp_owners.dead", "終了している")
}

/// The row for one directory (name, state, last modification, owner).
fn describe(
    entry: &Path,
    sessions: &HashMap<String, Session>,
    reading: &Reading,
    projects: Option<&Path>,
) -> [String; 4] {
    let name = entry
        .file_name()
        .map_or(String::new(), |name| name.to_string_lossy().to_string());
    let Some((prefix, work)) = crate::tmp_clean::core::name::parse(&name) else {
        return [
            name.clone(),
            "—".to_string(),
            fmt(mtime(entry)),
            msg!("tmp_owners.by_hand", "—（人が置いたもの）"),
        ];
    };
    let seen = fmt(projects.and_then(|dir| last_activity(dir, &prefix)));
    let session = sessions.get(&prefix);
    let owner_of = |id: &str, pid: u32| format!("{id} / pid {pid} / {work}");
    if let Some(found) = session.filter(|found| found.alive) {
        let state = alive(found.record.status.as_deref().unwrap_or("?"));
        return [
            name.clone(),
            state,
            seen,
            owner_of(&found.record.session_id, found.record.pid),
        ];
    }
    // A running conversation that the record chosen for this name does not show: a Codex one.
    let running = reading.running.iter().find(|one| {
        let start: String = one.session_id.chars().take(8).collect();
        start.eq_ignore_ascii_case(&prefix)
    });
    if let Some(one) = running {
        let owner = owner_of(&one.session_id, u32::try_from(one.pid).unwrap_or(0));
        return [name.clone(), alive(&one.status), seen, owner];
    }
    // With a gap, a process that is not seen proves nothing: in a process namespace of its own (Codex's sandbox) a running session has a record and no process.
    let state = if reading.gap.is_some() { unknown() } else { dead() };
    let owner = match session {
        Some(found) => owner_of(&found.record.session_id, found.record.pid),
        None => msg!("tmp_owners.no_record", "{prefix} (記録なし)", prefix = prefix),
    };
    [name.clone(), state, seen, owner]
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("tmp-owners", args) {
        return code;
    }
    let tmp = Path::new("tmp");
    if !tmp.is_dir() {
        println!("{}", msg!("tmp_owners.no_tmp", "tmp/ がありません"));
        return 0;
    }
    let claude_home = crate::host_homes::from_env().claude;
    let snapshot = PsReader::new().snapshot();
    let sessions = claude_home
        .as_ref()
        .map_or_default(|home| sessions_by_prefix(&home.join("sessions"), &snapshot.procs, snapshot.error.is_some()));
    let projects = claude_home.as_ref().map(|home| home.join("projects"));
    let reading = crate::tmp_clean::io::owners::read_now(-1);
    let mut rows: Vec<[String; 4]> = fs::read_dir(tmp).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .map(|path| describe(&path, &sessions, &reading, projects.as_deref()))
            .collect()
    });
    if rows.is_empty() {
        println!("{}", msg!("tmp_owners.empty", "tmp/ に作業ディレクトリはありません"));
        return 0;
    }
    rows.sort_by(|a, b| a[0].cmp(&b[0]));
    let width = rows.iter().map(|row| row[0].chars().count()).max().unwrap_or(0);
    for [name, state, seen, owner] in &rows {
        println!(
            "{}",
            msg!(
                "tmp_owners.row",
                "{name}  {state} 最終更新 {seen}  {owner}",
                name = format!("{name:<width$}"),
                state = format!("{state:<16}"),
                seen = seen,
                owner = owner
            )
        );
    }
    if let Some(gap) = &reading.gap {
        println!(
            "\n{}",
            msg!(
                "tmp_owners.records_unread",
                "セッションの記録を読めない: {why}。「不明」のディレクトリは削除しない。",
                why = gap.sentence()
            )
        );
    }
    println!(
        "\n{}",
        msg!(
            "tmp_owners.note",
            "※ 生きているセッションのディレクトリは、変更も削除もしない（idle は入力待ちで、生きている）。"
        )
    );
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmp_clean::core::reading::Gap;

    #[test]
    fn the_dead_state_is_not_empty() {
        // Passing example: the state of a dead owner is not empty. Failing example: it is not the state of a live one (`alive` has a status in it).
        assert!(!dead().is_empty());
        assert!(!dead().contains("idle"));
    }

    #[test]
    fn a_running_session_with_no_claude_record_owns_its_directory_and_the_others_depend_on_the_reading() {
        let mut reading = Reading {
            running: vec![crate::tmp_clean::core::reading::Running {
                pid: 7,
                session_id: "ABCDEF01-thread".to_string(),
                status: "busy".to_string(),
            }],
            gap: None,
        };
        let state =
            |name: &str, reading: &Reading| describe(Path::new(name), &HashMap::new(), reading, None)[1].clone();
        // Passing: the running one is alive, whatever the case of the id.
        assert_eq!(state("claude-abcdef01-x", &reading), alive("busy"));
        // Failing: another name is over when the reading is whole, and unknown when it is not.
        assert_eq!(state("claude-11111111-x", &reading), dead());
        reading.gap = Some(Gap::PsFailed);
        assert_eq!(state("claude-11111111-x", &reading), unknown());
        assert_eq!(state("claude-abcdef01-x", &reading), alive("busy"));
    }

    #[test]
    fn a_record_whose_process_is_not_seen_says_dead_only_when_the_reading_is_whole() {
        let record = crate::watch::core::sessions::claude::parse_agent_session(
            r#"{"pid":7,"sessionId":"abcdef01-over","entrypoint":"cli"}"#,
        )
        .unwrap();
        let sessions = HashMap::from([("abcdef01".to_string(), Session { record, alive: false })]);
        let state = |gap: Option<Gap>| {
            let reading = Reading {
                running: Vec::new(),
                gap,
            };
            describe(Path::new("claude-abcdef01-x"), &sessions, &reading, None)[1].clone()
        };
        // Passing: the reading is whole. Failing: nothing is read from inside a session, where the process of a running one may not be seen.
        assert_eq!(state(None), dead());
        let records = PathBuf::from("/h/.claude/sessions");
        assert_eq!(state(Some(Gap::NoneRead { records })), unknown());
    }
}
