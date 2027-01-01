//! What `harness tasks assign` and `reject` for a Worker in a cloud session say: the text of an assignment, and what is printed afterwards.

use std::path::Path;

use super::session::message_language;
use crate::githooks::{ENTRY, HARNESS_ENTRY};
use crate::launch::role_rel;
use crate::role::WORKER;
use crate::tasks::io::github::default_branch;
use crate::{msg, msg_in};

/// The command a cloud session runs the harness by, from the root of its clone.
pub fn bootstrap(root: &Path) -> &'static str {
    if crate::config::repo_root::declares_harness(root) {
        HARNESS_ENTRY
    } else {
        ENTRY
    }
}

/// The text of an assignment. It carries everything the session needs, since `/clear` removes what it was told before.
pub fn assignment(root: &Path, issue: &str, name: &str, note: Option<&str>, mark: &str) -> Result<String, String> {
    let default = default_branch(root)?;
    let lang = message_language();
    let note = note.map_or(String::new(), |note| {
        msg_in!(lang, "tasks.assign_note", "着手条件: {note}。", note = note)
    });
    Ok(msg_in!(
        lang,
        "tasks.cloud_assign_body",
        "あなたは、このリポジトリのクラウドのセッションで動く Worker（名前 {name}）です。最初に git fetch origin を実行し、origin/{default} の先頭に branch issue-{issue} を作って切り替えます。その後で {role} を読み、その役割と、その中のクラウドのセッションの手順に従います。このセッションでは harness message を使いません。Issue {issue} を割り当てます。{note}PR の形で進めます（title は「type: 要約（#{issue}）」の形、本文に Fix #{issue}）。\n完了の報告: {bootstrap} tasks report {issue} --mark {mark} --summary '<1 行>'\n質問: 上の行に --question --body-file <パス> を付ける。先に進めないとき: --blocked --body-file <パス> を付ける。\nこのコマンドは Issue に投稿する gh api の行を表示するので、次の呼び出しでそのまま実行します。",
        name = name,
        role = role_rel(WORKER, root),
        issue = issue,
        note = note,
        default = default,
        bootstrap = bootstrap(root),
        mark = mark
    ))
}

/// What an assignment did: with `--record-only` nothing was sent.
pub fn say_assigned(issue: &str, name: &str, sent: bool) {
    let done = if sent {
        msg!(
            "tasks.cloud_assigned",
            "割り当てを送って記録した: Issue {issue} → {name}",
            issue = issue,
            name = name
        )
    } else {
        msg!(
            "tasks.cloud_assign_recorded",
            "割り当てを記録した（本文は送っていない）: Issue {issue} → {name}",
            issue = issue,
            name = name
        )
    };
    println!("{done}");
    println!(
        "{}",
        msg!(
            "tasks.cloud_take_in",
            "報告は harness tasks take {issue} --wait <分> で取り込む（watch の GitHub の知らせが届くと分かるときは --wait は要らない）",
            issue = issue
        )
    );
}

/// What a rejection did: with `--record-only` nothing was sent.
pub fn say_rejected(issue: &str, name: &str, sent: bool) {
    let done = if sent {
        msg!(
            "tasks.cloud_rejected",
            "差し戻しを送って記録した: Issue {issue}（{name}）は作業中に戻る",
            issue = issue,
            name = name
        )
    } else {
        msg!(
            "tasks.cloud_reject_recorded",
            "差し戻しを記録した（本文は送っていない）: Issue {issue}（{name}）は作業中に戻る",
            issue = issue,
            name = name
        )
    };
    println!("{done}");
}
