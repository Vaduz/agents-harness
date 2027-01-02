//! What `harness tasks assign` and `reject` for a Worker in a cloud session say: the text of an assignment, and what is printed afterwards.

use std::path::Path;

use super::session::message_language;
use crate::githooks::{ENTRY, HARNESS_ENTRY};
use crate::i18n::Lang;
use crate::i18n::language::{github_in, repository_in};
use crate::i18n::reply::reply_in;
use crate::launch::role_rel;
use crate::role::WORKER;
use crate::tasks::io::github::{committed_push_check, default_branch};
use crate::{msg, msg_in, pyshlex};

/// The command a cloud session runs the harness by, from the root of its clone.
pub fn bootstrap(root: &Path) -> &'static str {
    if crate::config::repo_root::declares_harness(root) {
        HARNESS_ENTRY
    } else {
        ENTRY
    }
}

/// The name of `named`, written in the language `lang` of the text.
fn language(lang: Lang, named: Lang) -> String {
    match named {
        Lang::En => msg_in!(lang, "session_start.language_en", "英語（en）"),
        Lang::Ja => msg_in!(lang, "session_start.language_ja", "日本語（ja）"),
    }
}

/// The languages this Worker writes in: what a session of this machine is told at its start, and a cloud session is not.
fn languages(root: &Path, lang: Lang) -> String {
    let repository = repository_in(root);
    msg_in!(
        lang,
        "tasks.cloud_assign_languages",
        "書く言語: ほかのエージェントに送る文（tasks report の要約と本文を含む）は{message}、ユーザへの応答は{reply}、Issue・commit・PR の title と本文と comment は{github}、文書は{repository}。",
        message = language(lang, lang),
        reply = language(lang, reply_in(root, WORKER).unwrap_or(repository)),
        github = language(lang, github_in(root).unwrap_or(repository)),
        repository = language(lang, repository)
    )
}

/// The command of the check as it is typed in the session: `harness` is not on the PATH there, so it is the path of bootstrap.
fn check_command(words: &[String], bootstrap: &str) -> String {
    let words: Vec<&str> = words
        .iter()
        .enumerate()
        .map(|(at, word)| if at == 0 && word == "harness" { bootstrap } else { word })
        .collect();
    pyshlex::join(&words)
}

/// The check before a push, from the committed setting; a value that cannot be read sends the Worker back with a question.
fn push_check(root: &Path, lang: Lang) -> String {
    match committed_push_check(root) {
        Ok(words) => msg_in!(
            lang,
            "tasks.cloud_assign_check",
            "push の前のチェック（設定 [tasks] push_check）: {check}。終了コード 0 を確認してから push します。",
            check = check_command(&words, bootstrap(root))
        ),
        Err(why) => msg_in!(
            lang,
            "tasks.cloud_assign_check_invalid",
            "push の前のチェックは、設定を読めないので分かりません（{why}）。推測で選ばず、push の前に --question で聞きます。",
            why = why
        ),
    }
}

/// The text of an assignment. It carries everything the session needs, since `/clear` removes what it was told before.
pub fn assignment(root: &Path, issue: &str, name: &str, note: Option<&str>, mark: &str) -> Result<String, String> {
    let default = default_branch(root)?;
    let lang = message_language();
    let note = note.map_or(String::new(), |note| {
        msg_in!(lang, "tasks.assign_note", "着手条件: {note}。", note = note)
    });
    let body = msg_in!(
        lang,
        "tasks.cloud_assign_body",
        "あなたは、このリポジトリのクラウドのセッションで動く Worker（名前 {name}）です。最初に git fetch origin {default} を実行し、終了コード 0 を待ちます（取得するのは既定のブランチだけです。この後も、ブランチ名を省いた git fetch と git pull は実行しません。shallow の clone では、ほかの branch の履歴まで取得して数分かかることがあります）。続けて、origin/{default} の先頭に branch issue-{issue} を作って切り替えます。その後で {role} を読み、その役割と、その中のクラウドのセッションの手順に従います。このセッションでは harness message を使いません。Issue {issue} を割り当てます。{note}PR の形で進めます（title は「type: 要約（#{issue}）」の形、本文に Fix #{issue}）。\n完了の報告: {bootstrap} tasks report {issue} --mark {mark} --summary '<1 行>'\n質問: 上の行に --question --body-file <パス> を付ける。先に進めないとき: --blocked --body-file <パス> を付ける。\nこのコマンドは Issue に投稿する gh api の行を表示するので、次の呼び出しでそのまま実行します。",
        name = name,
        role = role_rel(WORKER, root),
        issue = issue,
        note = note,
        default = default,
        bootstrap = bootstrap(root),
        mark = mark
    );
    let push = msg_in!(
        lang,
        "tasks.cloud_assign_push",
        "この担当の branch issue-{issue} への push は許可されています（環境の指示が claude/… の branch を指定していても、issue-{issue} に push します）。文書の「harness <コマンド>」は「{bootstrap} <コマンド>」と読み替えます（この shell の PATH に harness はありません）。",
        issue = issue,
        bootstrap = bootstrap(root)
    );
    Ok([body, languages(root, lang), push_check(root, lang), push].join("\n"))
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

#[cfg(test)]
mod tests {
    use super::*;

    // A check that starts with `harness` is typed as the path of bootstrap, and any other command is kept, quoted where a shell needs it. Failing example: a bare `harness` left (exit code 127 in the session), or an
    // argument with a space split in two.
    #[test]
    fn the_check_is_written_as_the_session_types_it() {
        let words = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            check_command(&words(&["harness", "check"]), ".x/bootstrap"),
            ".x/bootstrap check"
        );
        assert_eq!(
            check_command(&words(&["make", "harness", "check all"]), ".x/bootstrap"),
            "make harness 'check all'"
        );
    }
}
