//! At the start of a session, presents the state of other sessions and of the working tree (SessionStart →
//! src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ).
//!
//! A SessionStart hook (matchers: `startup|resume`, and `compact` and `clear` as separate blocks that run only this hook; see below).
//! src/agents_harness/docs/agent-rules.md#自分が変更していないファイルを-commit-に含めない = not silently carrying forward and not
//! taking over changes one did not touch, which does not take the form of a command and so cannot be blocked by
//! PreToolUse. Even if it is written in a document, whether it is read depends on the mood of that session. If the
//! facts (who is running and what is dirty) are put in as context at the start, at least "I did not know" is gone.
//!
//! It outputs only the following.
//!
//! - The number of other live sessions. It actually connects to $XDG_RUNTIME_DIR/cc-socks/*.sock and counts (the
//!   sockets of sessions that died remain, so counting the files alone would give a false number).
//! - The dirty state of the working tree. Generated files that are always rewritten are dropped with `[advisory]
//!   noise_prefixes` in `.config/agent-harness.toml`. Without that, the same lines would appear every time and people
//!   would get into the habit of skipping them (when the setting is empty, everything is counted).
//! - That this session was restarted by restart (→
//!   docs/decisions/restart.md#再起動したセッションは-tmux-のペインの記録で名乗る). The responses between the launch
//!   and the relaunch may not remain in the conversation record, and the restarted side cannot trace from the
//!   conversation that it issued restart itself. The record is in the tmux option of the pane, and the decision on whether to
//!   announce it is held by `verdict` in `crates/agents-harness/src/restart/record.rs`. Outside a tmux pane, tmux is
//!   not called, and the only call is the one that reads the record. When it cannot be read, is broken, or cannot be
//!   announced, it stays silent. When relaunched from the Organizer's pane, which pane it was
//!   relaunched from also appears in the same line.
//! - That the harness of this session is not running from the location of the version pinned for this clone (conf.d; →
//!   docs/decisions/sync.md#バージョンの固定は-confd-の-1-行で持ちmise-where-で置き場を引く). The hook is launched after bootstrap has installed the pinned version with mise, so it is
//!   normally silent. Only when it started from, for example, a stale PATH shim, it prints one line telling to
//!   relaunch with restart. Whether an installation is in progress or cannot be done is not handled in this hook (if it
//!   is not installed, bootstrap installs it; concurrent installations are put in order by the lock on mise's
//!   location, and if it cannot be installed, bootstrap prints one line). It is not checked in the harness repository
//!   or in a clone without conf.d.
//! - That the socket in `TMUX` does not reach the tmux server that started this session (it reaches another server, or no server while the one that
//!   started this session is still running; → docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
//!   The judgment is `crates/agents-harness/src/tmux_server.rs`. Outside a tmux pane tmux is not called, and where tmux or `/proc` cannot be used it stays silent.
//! - That the session runs in a clone of the repository without a role (→ docs/decisions/hooks.md#役割の無い-pane-が-clone-で動いていることをセッションの頭で知らせる). A pane started by hand has no `AGENT_ROLE` and was
//!   not given the role prompt, so `workers add` and the like refuse it. The judgment is `crates/agents-harness/src/hooks/session_role.rs`, and `[advisory] role_notice = false` turns it off.
//! - Where working files go (→ docs/decisions/hooks.md#作業用のファイルの置き場はセッションの頭で伝え圧縮の後にも伝える). The host tells
//!   the session to put its temporary files in a directory outside the repository, which nobody sees and no tool lists. One sentence says
//!   that they go to `tmp/claude-<the first 8 characters of the session id>-<the task>/` of the repository, and that what has to be kept goes
//!   to docs or an Issue. It is given only when the repository has `tmp/`, and `[advisory] tmp_notice = false` turns it off.
//! - The language the messages between agents are written in (→ docs/decisions/i18n.md#エージェントの間のメッセージの言語は設定だけで決め既定は英語にする). A session that has a role is
//!   told the value of `[language] message` of the repository in one sentence (the role prompt is fixed and can say only "the configured language"), and the language of its replies to the user (`[language] organizer_reply` or
//!   `[language] worker_reply`, the key of its own role) in another. A session without a role is not told. The judgment is `crates/agents-harness/src/hooks/message_note.rs`.
//! - The flow the work of the repository goes in (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ). A session that has a role is told the value of `[tasks] flow` that the clone
//!   has committed (the push flow or the PR flow, and in the PR flow how a pull request is merged) in one sentence, as the sentence about the language is. The judgment is `crates/agents-harness/src/hooks/flow_note.rs`.
//!
//! When the host has compacted the conversation (`source` is `compact`; a separate block of the wiring that runs only this hook), or has started a new conversation in the same process with `/clear`
//! (`source` is `clear`; another separate block of the same shape), only those sentences (the working files, the language of the messages and of the replies, and the flow of the work) are given again.
//! The summary that replaces the conversation leaves the host's own instruction and drops them, and a new conversation has only the host's own instruction, so without them the
//! working files would go back to the host's place and a session with a role would not know the languages and the flow. The others are not given again: the count of the sessions, the dirty tree, the restart, the version and the tmux server
//! are what was true when the session started (a dirty tree after a compaction is mostly the session's own work, so its sentence would be wrong), and the collection of
//! the conversation record keeps to `startup|resume`.
//!
//! In a cloud session, `clear` also writes back to the environment file of the new conversation what `[node] install` had
//! written to it at the start of the session, and says so when the command had not completed then (→
//! `crates/agents-harness/src/hooks/install_record.rs`).
//!
//! When there is nothing, it stays silent.
//!
//! This hook does not point the git hook location (core.hooksPath) of a new clone. That is done by
//! `crates/agents-harness/src/hooks/session_start_tools.rs` (→
//! docs/decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く). This hook used to do the pointing,
//! but in the first session where the installation of the pinned version is needed, either the timeout of
//! this hook ran out before bootstrap finished the installation, or it did not start because mise was missing, so the
//! pointing did not happen until the second session.

use crate::records::io::access::{Use, access};
use std::env;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};

use super::util::{self, Advisory};
use crate::pin::mise::in_cloud_session;
use crate::restart::record;
use crate::tmux_server;
use crate::{config, git_status, githooks, msg, pin, process};

const MAX_LISTED: usize = 12;

unsafe extern "C" {
    fn getuid() -> u32;
}

/// Connects to the UNIX sockets of other sessions and counts only those that respond.
fn live_peers() -> usize {
    let runtime = env::var("XDG_RUNTIME_DIR")
        .ok()
        .filter(|dir| !dir.is_empty())
        .unwrap_or_else(|| {
            // SAFETY: getuid takes no arguments and cannot fail.
            format!("/run/user/{}", unsafe { getuid() })
        });
    let socks = Path::new(&runtime).join("cc-socks");
    let Ok(entries) = socks.read_dir() else { return 0 };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        // As with Python's glob (`*.sock`), names that start with a dot are not counted.
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
                && path.extension().is_some_and(|ext| ext == "sock")
        })
        .collect();
    paths.sort();
    paths.iter().filter(|path| UnixStream::connect(path).is_ok()).count()
}

/// Returns the dirty paths from git status, dropping the places that are always dirty (`[advisory] noise_prefixes`).
fn dirty_paths(advisory: &Advisory, root: &Path) -> Vec<String> {
    let Some(done) = process::git::git(&[&git_status::STATUS[..], &["-z"]].concat(), root, 10) else {
        return Vec::new();
    };
    if !done.success() {
        return Vec::new();
    }
    dirty_in(&done.stdout, &advisory.strs("NOISE_PREFIXES"))
}

/// The paths of `git status --porcelain -z` (one per change; a rename is its new path), without those that start with one of `noise`.
fn dirty_in(status: &str, noise: &[String]) -> Vec<String> {
    git_status::parse_nul(status)
        .into_iter()
        .map(|entry| entry.path)
        .filter(|rel| !noise.iter().any(|prefix| rel.starts_with(prefix.as_str())))
        .collect()
}

/// One line saying that the session was restarted by harness restart. Not read outside a tmux pane.
fn restart_note(payload: &serde_json::Value) -> String {
    if env::var("TMUX_PANE").unwrap_or_default().is_empty() || env::var("TMUX").unwrap_or_default().is_empty() {
        return String::new();
    }
    let session = match payload.get("session_id") {
        Some(serde_json::Value::String(text)) => text.clone(),
        Some(serde_json::Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    };
    record::session_start_note(&session)
}

/// The sentence if the socket in `TMUX` does not reach the tmux server that started this session. Not read outside a tmux pane, and silent where tmux
/// or `/proc` cannot be used (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
fn server_note() -> String {
    if env::var("TMUX").unwrap_or_default().is_empty() {
        return String::new();
    }
    tmux_server::notice().unwrap_or_default()
}

/// One line if the harness of this session is not running from the location of the pinned version. Silent if it cannot
/// be looked up.
fn pinned_note(root: &Path) -> String {
    if config::repo_root::declares_harness(root) {
        return String::new();
    }
    let Some(fixed) = pin::files::read_version(root).filter(|fixed| !fixed.is_empty()) else {
        return String::new();
    };
    let Ok(place) = pin::mise::where_place(root, "") else {
        return String::new();
    };
    if pin::exe::runs_from(&place) {
        return String::new();
    }
    let running = pin::exe::current_exe().map_or(String::new(), |exe| exe.display().to_string());
    msg!(
        "session_start.not_pinned",
        "このセッションの harness（{running}）は、この clone が固定したバージョン（{fixed}・ディレクトリ {place}）ではない。\
         {entry} restart --resume で再起動する（名前で呼ぶ harness は開始の時点の PATH を使い続け、古いバージョンのディレクトリを探して失敗する）。",
        running = running,
        fixed = fixed,
        place = place.display(),
        entry = githooks::ENTRY
    )
}

/// The sentence that says where working files go, when the repository has `tmp/` and `[advisory] tmp_notice` is not off. The directory
/// carries the first 8 characters of the session id when the payload has one.
fn tmp_note(advisory: &Advisory, root: &Path, payload: &serde_json::Value) -> String {
    if !advisory.cfg("TMP_NOTICE").truthy() || !root.join("tmp").is_dir() {
        return String::new();
    }
    let id: String = util::text(payload, "session_id").chars().take(8).collect();
    let id = if id.is_empty() {
        format!("<{}>", msg!("session_start.tmp_id", "セッション id の先頭 8 桁"))
    } else {
        id
    };
    msg!(
        "session_start.tmp",
        "作業用のファイル（メモ・下書き・使い捨てのスクリプト・中間データ）は、ホストが示すリポジトリの外の scratchpad に置かず、このリポジトリの {dir} に置く。\
         残す内容（決定・理由・手順）は docs か Issue に書く。規則は skill tmp-workspace。",
        dir = format!("tmp/claude-{id}-<{}>/", msg!("session_start.tmp_name", "作業名"))
    )
}

fn build_context(peers: usize, paths: &[String], notes: &[&str; 4]) -> String {
    let mut lines: Vec<String> = notes
        .iter()
        .filter(|line| !line.is_empty())
        .map(std::string::ToString::to_string)
        .collect();
    if peers > 1 {
        lines.push(msg!(
            "session_start.peers",
            "このマシンで Claude Code のセッションが {peers} 個動いている（このセッションを含む）。\
             ListAgents で相手を確認し、担当の範囲が重なるなら、SendMessage で先に順番を決める。",
            peers = peers
        ));
    }
    if !paths.is_empty() {
        let shown = &paths[..paths.len().min(MAX_LISTED)];
        let more = if paths.len() > shown.len() {
            msg!(
                "session_start.more",
                "（ほか {count} 件）",
                count = paths.len() - shown.len()
            )
        } else {
            String::new()
        };
        lines.push(msg!(
            "session_start.dirty",
            "セッションの開始の時点で、ワーキングツリーに commit していない変更がある（パイプラインの出力を除く）: {paths}{more}。\
             このセッションの変更ではないので、直さず、消さず、commit に入れず、持ち主のセッションと順番を決める（{ref:src/agents_harness/docs/agent-rules.md#エージェント運用の原則}）。\
             commit には、触ったパスだけを指定する。",
            paths = shown.join(" / "),
            more = more
        ));
    }
    lines.join("\n")
}

/// Two parts of the context joined by a line break; a part that is empty is left out.
fn join(first: &str, second: &str) -> String {
    match (first.is_empty(), second.is_empty()) {
        (_, true) => first.to_string(),
        (true, false) => second.to_string(),
        (false, false) => format!("{first}\n{second}"),
    }
}

/// What is said about the records of this repository (tasks, saved conversations, schedule, cloud Workers): they are not its own, or older ones were taken as its own, or its own are at another key. In the Organizer's clone this also claims them
/// (→ docs/decisions/records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ). Returns what goes into the context, and what is shown to the person as well: the line of a first claim, which is said
/// only once.
fn records_note(root: &Path) -> (String, String) {
    let Ok(dirs) = crate::message::io::dirs::current() else {
        return (String::new(), String::new());
    };
    access(&dirs, &crate::clone_place::here_of(root), Use::Write).into_context()
}

/// What a session with a role is told about this repository: the language of the messages, and the flow of the work.
fn role_notes(root: &Path) -> String {
    join(&super::message_note::note(root), &super::flow_note::note(root))
}

pub fn main() -> i32 {
    let advisory = Advisory::load();
    let payload = util::read_payload();
    let Some(root) = util::repo_root(&payload) else {
        return 0;
    };
    // After a compaction, and after `/clear` (a new conversation in the same process), only the sentence about the working files and the notes for a session with a role are given again (the reason is in the header).
    let source = util::text(&payload, "source");
    if matches!(source.as_str(), "compact" | "clear") {
        // The conversation after `/clear` has an empty environment file: a cloud session gets back what `[node] install` wrote
        // at its start. After a compaction the shell keeps what it had.
        let prepared = if source == "clear" && in_cloud_session() {
            super::install_record::replay(&root)
        } else {
            String::new()
        };
        let notes = join(&tmp_note(&advisory, &root, &payload), &role_notes(&root));
        return util::finish(util::emit("SessionStart", &join(&notes, &prepared), &prepared, ""));
    }
    let (context, for_person) = at_start(&advisory, &root, &payload);
    util::finish(util::emit("SessionStart", &context, &for_person, ""))
}

/// What the start of a session says: (the context for the model, the line for the person). `session-start-tools` says it too, when `session-start` could not reach the
/// harness in a new cloud container (→ docs/decisions/hooks.md#クラウドの新しいコンテナで-session-start-が始められなかった分は-session-start-tools-が出す).
pub fn at_start(advisory: &Advisory, root: &Path, payload: &serde_json::Value) -> (String, String) {
    let context = build_context(
        live_peers(),
        &dirty_paths(advisory, root),
        &[
            &restart_note(payload),
            &pinned_note(root),
            &server_note(),
            &super::session_role::note(advisory, root),
        ],
    );
    let context = match crate::tasks::io::clone_task::session_note(root) {
        Some(note) if context.is_empty() => note,
        Some(note) => format!("{context}\n{note}"),
        None => context,
    };
    let (records, for_person) = records_note(root);
    let context = join(&context, &records);
    let context = join(&context, &join(&tmp_note(advisory, root, payload), &role_notes(root)));
    // What the session has said so far is kept now (a resumed session already has a record), and the repository is swept. It prints nothing: the output of this hook is the host's to read.
    crate::recall::io::hook::on_start("claude", payload);
    (context, for_person)
}

#[cfg(test)]
mod tests {
    use super::*;

    // One path per change, without the noise prefixes. A rename is its new path, once: the record of its old path has no status columns, and used to be read as a path of its own
    // with its first three characters cut off (`old/a.md` came out as `/a.md`), which counted the rename twice.
    #[test]
    fn dirty_paths_are_one_per_change_without_the_noise() {
        let noise = vec!["log/".to_string()];
        for (status, want) in [
            ("", vec![]),
            (" M src/a.rs\0?? b c.md\0", vec!["src/a.rs", "b c.md"]),
            (" M log/x.md\0 M src/a.rs\0", vec!["src/a.rs"]),
            ("R  new/a.md\0old/a.md\0", vec!["new/a.md"]),
            (
                " M src/a.rs\0R  new/a.md\0old/a.md\0?? z.md\0",
                vec!["src/a.rs", "new/a.md", "z.md"],
            ),
        ] {
            assert_eq!(dirty_in(status, &noise), want, "{status:?}");
        }
    }
}
