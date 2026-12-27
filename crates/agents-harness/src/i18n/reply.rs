//! The language a role writes its replies to the user in (`[language] organizer_reply`, `[language] worker_reply`;
//! → docs/decisions/i18n.md#harness-message-と-harness-tasks-の出力は表示の言語に依らず英語にし応答の言語は役割ごとに設定で選ぶ).
//!
//! A reply is the text a session addresses to the user in the conversation: its answers, its reports to the user, and its questions to the user. Issues, commit messages, pull request titles, bodies and comments, and documents are not
//! replies; the text that goes to GitHub follows `[language] github`, and documents follow the language of the repository. The value is read from the config only, as the language of the messages between agents is, and a key that is not written, is empty or is not a language gives the language of the repository.

use std::path::Path;

use super::Lang;
use super::language::{repository_in, written_in};
use crate::role;

/// The key of `[language]` that holds the reply language of `role`; None for a role that has no key (it gets the language of the repository).
pub fn key_of(role: &str) -> Option<&'static str> {
    match role.trim() {
        role::ORGANIZER => Some("organizer_reply"),
        role::WORKER => Some("worker_reply"),
        _ => None,
    }
}

/// The reply language from the written value and the language of the repository: `ja` or `en` is used, and anything else gives `repository`.
pub fn reply_lang(written: Option<&str>, repository: Lang) -> Lang {
    written.and_then(Lang::from_code).unwrap_or(repository)
}

/// The reply language of `role` in the clone at `root`; None for a role that has no key.
pub fn reply_in(root: &Path, role: &str) -> Option<Lang> {
    let key = key_of(role)?;
    Some(reply_lang(written_in(root, key).as_deref(), repository_in(root)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;

    // The two roles have a key each and any other role has none. Failing example: a role mapped to the other role's key, or an unknown role given a key.
    #[test]
    fn each_role_has_its_own_key_and_other_roles_have_none() {
        assert_eq!(key_of("organizer"), Some("organizer_reply"));
        assert_eq!(key_of(" worker "), Some("worker_reply"));
        assert_eq!(key_of("reviewer"), None);
        assert_eq!(key_of(""), None);
    }

    // A word that is not in the definition has no key, whatever its spelling. Failing example: an upper-case or plural spelling read as the role.
    #[test]
    fn a_spelling_that_is_not_the_role_word_has_no_key() {
        for other in ["Organizer", "ORGANIZER", "workers", "Worker", "organizer:1"] {
            assert_eq!(key_of(other), None, "{other}");
        }
    }

    // A written language is used; a key that is not written, is empty, or is not a language gives the language of the repository. Failing example: an unknown value read as English, or a written value ignored.
    #[test]
    fn a_written_language_is_used_and_anything_else_follows_the_repository() {
        assert_eq!(reply_lang(Some("ja"), Lang::En), Lang::Ja);
        assert_eq!(reply_lang(Some("en"), Lang::Ja), Lang::En);
        assert_eq!(reply_lang(Some(" ja "), Lang::En), Lang::En);
        assert_eq!(reply_lang(None, Lang::Ja), Lang::Ja);
        assert_eq!(reply_lang(None, Lang::En), Lang::En);
        assert_eq!(reply_lang(Some(""), Lang::Ja), Lang::Ja);
        assert_eq!(reply_lang(Some("fr"), Lang::Ja), Lang::Ja);
    }

    // The value is read from the config of the clone, per role: only the organizer written as `ja` gives different languages for the two roles. Failing example: both roles given the same value, or a clone with no config given a language.
    #[test]
    fn the_value_is_read_per_role_from_the_config_of_the_clone() {
        let dir = std::env::temp_dir().join(format!("reply-lang-{}", std::process::id()));
        let config_path = dir.join(config::load::CONFIG_REL);
        std::fs::create_dir_all(config_path.parent().unwrap()).unwrap();
        std::fs::write(
            &config_path,
            "[language]\nrepository = \"en\"\norganizer_reply = \"ja\"\nworker_reply = \"en\"\n",
        )
        .unwrap();
        assert_eq!(reply_in(&dir, "organizer"), Some(Lang::Ja));
        assert_eq!(reply_in(&dir, "worker"), Some(Lang::En));
        assert_eq!(reply_in(&dir, "reviewer"), None);
        std::fs::write(&config_path, "[language]\nrepository = \"ja\"\n").unwrap();
        assert_eq!(reply_in(&dir, "organizer"), Some(Lang::Ja));
        assert_eq!(reply_in(&dir, "worker"), Some(Lang::Ja));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(reply_in(&dir, "worker"), Some(Lang::En));
    }
}
