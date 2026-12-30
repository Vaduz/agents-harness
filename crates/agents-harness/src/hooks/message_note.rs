//! The sentences SessionStart gives to a session that has a role: which language the messages between agents are written in
//! (→ docs/decisions/i18n.md#エージェントの間のメッセージの言語は設定だけで決め既定は英語にする), and which language the replies to the user are written in, per role
//! (→ docs/decisions/i18n.md#harness-message-と-harness-tasks-の出力は表示の言語に依らず英語にし応答の言語は役割ごとに設定で選ぶ).
//!
//! The role prompt is a fixed text, so it can only say "the language set in the config (the default is English)"; the concrete value of `[language] message` of this repository is told here. The
//! sentence is given at the start of the session and again after a compaction and after `/clear`, because the summary that replaces the conversation keeps the host's own instruction and drops what was told at the start, and a new conversation after `/clear` has only the host's own instruction.
//! A session without a role (one started by hand) writes no such messages by the rule and is not told. Codex has no SessionStart wiring, so it reads the same rule in src/agents_harness/docs/multi-agent.md#メッセージの内容と宛先.

use std::env;
use std::path::Path;

use crate::i18n::Lang;
use crate::i18n::language::{github_in, message_in};
use crate::i18n::reply;
use crate::msg;
use crate::role;

/// The name of a language as the sentences write it.
fn named(lang: Lang) -> String {
    match lang {
        Lang::En => msg!("session_start.language_en", "英語（en）"),
        Lang::Ja => msg!("session_start.language_ja", "日本語（ja）"),
    }
}

/// What both sentences say about the text they do not cover. `github` is `[language] github` when it is written; without it the sentence is the one from before the key existed.
fn uncovered(github: Option<Lang>) -> String {
    match github {
        None => msg!(
            "session_start.uncovered",
            "Issue・commit・文書・PR の title と本文と comment は、この規則の対象でなく、リポジトリの言語で書く。"
        ),
        Some(lang) => msg!(
            "session_start.uncovered_github",
            "Issue・commit・PR の title と本文と comment と review・Release の本文は、この規則の対象でなく、{language}で書く（設定 [language] github）。文書は、リポジトリの言語で書く。",
            language = named(lang)
        ),
    }
}

/// The sentence for a session with `role` in the repository whose language is `lang`; empty for a session with no role.
pub fn sentence(role: &str, lang: Lang, github: Option<Lang>) -> String {
    if role.trim().is_empty() {
        return String::new();
    }
    msg!(
        "session_start.message_language",
        "ほかのエージェントへ送るメッセージ（harness message send の本文・SendMessage・harness tasks report の要約と本文・harness tasks reject の理由と本文）は、{language}で書く\
         （設定 [language] message）。{uncovered}\
         届いたメッセージが別の言語でも、そのまま読み、返す言語は届いた言語に合わせず{language}にする。",
        language = named(lang),
        uncovered = uncovered(github)
    )
}

/// The sentence about the language of the replies to the user, for a session with `role` whose reply language is `lang`: the language, the key of the setting, and what a reply covers. Empty for a role that has no
/// key (`reply::key_of`), so a session with no role is not told.
pub fn reply_sentence(role: &str, lang: Lang, github: Option<Lang>) -> String {
    let Some(key) = reply::key_of(role) else {
        return String::new();
    };
    msg!(
        "session_start.reply_language",
        "ユーザへの応答（答え・ユーザへの報告・ユーザへの質問）は、{language}で書く（設定 [language] {key}）。{uncovered}",
        language = named(lang),
        key = key,
        uncovered = uncovered(github)
    )
}

/// The sentences for this session in the repository at `root` (the language of the messages between agents, and the language of the replies to the user): empty when the session has no role.
pub fn note(root: &Path) -> String {
    let role = env::var(role::ENV).unwrap_or_default();
    let github = github_in(root);
    let messages = sentence(&role, message_in(root), github);
    match reply::reply_in(root, &role) {
        Some(lang) => format!("{messages}\n{}", reply_sentence(&role, lang, github)),
        None => messages,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The sentence names the language the repository writes, and a session with no role is not told. Failing example: a roleless session told, or the sentence naming the other language.
    #[test]
    fn a_session_with_a_role_is_told_the_language_and_one_without_is_not() {
        let english = sentence("worker", Lang::En, None);
        let japanese = sentence("organizer", Lang::Ja, None);
        assert!(
            english.contains("英語（en）") && !english.contains("日本語（ja）"),
            "{english}"
        );
        assert!(
            japanese.contains("日本語（ja）") && !japanese.contains("英語（en）"),
            "{japanese}"
        );
        assert_eq!(sentence("", Lang::En, None), "");
        assert_eq!(sentence("  ", Lang::Ja, None), "");
    }

    // The reply sentence names the language of the role and the key of that role, covers the replies only, and a session with no role (or a role with no key) is not told. Failing example: the organizer told the worker's
    // key, the sentence naming the other language, or a roleless session told.
    #[test]
    fn the_reply_sentence_names_the_language_and_the_key_of_the_role() {
        let organizer = reply_sentence("organizer", Lang::Ja, None);
        let worker = reply_sentence("worker", Lang::En, None);
        assert!(
            organizer.contains("日本語（ja）で書く")
                && organizer.contains("[language] organizer_reply")
                && !organizer.contains("worker_reply")
                && organizer.contains("PR の title と本文と comment"),
            "{organizer}"
        );
        assert!(
            worker.contains("英語（en）で書く")
                && worker.contains("[language] worker_reply")
                && !worker.contains("organizer_reply"),
            "{worker}"
        );
        assert_eq!(reply_sentence("", Lang::Ja, None), "");
        assert_eq!(reply_sentence("reviewer", Lang::Ja, None), "");
    }

    // With `[language] github` written, both sentences name that language for the text on GitHub and keep documents on the repository's language; without it they are the sentences from before the key. Failing example:
    // the key ignored, documents moved to the language of the key, or a sentence changed for a clone that does not write it.
    #[test]
    fn a_written_github_language_is_named_and_documents_stay_with_the_repository() {
        for said in [
            sentence("worker", Lang::En, Some(Lang::En)),
            reply_sentence("worker", Lang::En, Some(Lang::En)),
        ] {
            assert!(
                said.contains("英語（en）で書く（設定 [language] github）。文書は、リポジトリの言語で書く。"),
                "{said}"
            );
        }
        for said in [
            sentence("worker", Lang::En, None),
            reply_sentence("worker", Lang::En, None),
        ] {
            assert!(
                said.contains("Issue・commit・文書・PR の title と本文と comment は、この規則の対象でなく、リポジトリの言語で書く。")
                    && !said.contains("[language] github"),
                "{said}"
            );
        }
    }
}
