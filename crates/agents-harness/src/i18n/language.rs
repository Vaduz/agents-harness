//! Deciding the display language (→ src/agents_harness/docs/configuration.md#表示の言語, docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
//!
//! The order of the decision (the harness-specific variable → `LC_ALL` → `LC_MESSAGES` → `LANG` → the config → the default) is written at the head of the parent module.
//! This file holds the decision (`decide`), the language of this process (`init`, `current`), and the language of messages that remain in the repository (`repository`).

use std::sync::OnceLock;

use super::Lang;
use crate::config;

/// The harness-specific language variable. Used in decision tables and to pin the language of children that read the harness's own output.
pub const ENV: &str = "AGENTS_HARNESS_LANG";

/// Where the language came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The harness-specific variable (`ENV`).
    Harness,
    LcAll,
    LcMessages,
    Lang,
    /// `[language] repository` in the config.
    Config,
    /// The default in code.
    Default,
}

impl Source {
    /// The name shown in doctor's evidence (does not change with the language).
    pub fn name(self) -> &'static str {
        match self {
            Source::Harness => ENV,
            Source::LcAll => "LC_ALL",
            Source::LcMessages => "LC_MESSAGES",
            Source::Lang => "LANG",
            Source::Config => "config",
            Source::Default => "default",
        }
    }
}

/// Locale variables, in lookup order.
const LOCALE_ENVS: [(&str, Source); 3] = [
    ("LC_ALL", Source::LcAll),
    ("LC_MESSAGES", Source::LcMessages),
    ("LANG", Source::Lang),
];

/// The language decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    pub lang: Lang,
    pub source: Source,
    /// The value of the harness-specific variable that was not used (non-empty but did not indicate a language).
    pub ignored: Option<String>,
}

/// Takes a language from a locale value (`ja_JP.UTF-8` → ja, `en` → en). None for `C`, `C.UTF-8`, `POSIX`, and unsupported languages.
fn locale_lang(value: &str) -> Option<Lang> {
    let head = value.split(['_', '.', '@', '-']).next().unwrap_or("");
    Lang::from_code(&head.to_ascii_lowercase())
}

/// The language of the config default (the default of `[language] repository`).
pub fn default_lang() -> Lang {
    config::defaults::defaults("language")
        .into_iter()
        .find_map(|(name, value)| match value {
            config::value::Value::Str(code) if name == "REPOSITORY" => Lang::from_code(&code),
            _ => None,
        })
        .unwrap_or(Lang::En)
}

/// Decides the language. `env` returns the value for a variable name (None if absent). `repository` is the value of `[language] repository`
/// written in the config (None if not written), and is called only when the environment did not decide.
pub fn decide(env: impl Fn(&str) -> Option<String>, repository: impl FnOnce() -> Option<String>) -> Decision {
    let given = |name: &str| env(name).filter(|value| !value.is_empty());
    let mut ignored = None;
    if let Some(value) = given(ENV) {
        match locale_lang(&value) {
            Some(lang) => {
                return Decision {
                    lang,
                    source: Source::Harness,
                    ignored,
                };
            }
            None => ignored = Some(value),
        }
    }
    if let Some((value, source)) = LOCALE_ENVS
        .iter()
        .find_map(|(name, source)| given(name).map(|value| (value, *source)))
        && let Some(lang) = locale_lang(&value)
    {
        return Decision { lang, source, ignored };
    }
    if let Some(lang) = repository().as_deref().and_then(Lang::from_code) {
        return Decision {
            lang,
            source: Source::Config,
            ignored,
        };
    }
    Decision {
        lang: default_lang(),
        source: Source::Default,
        ignored,
    }
}

/// `[language] repository` written in the config (None if not a string).
pub fn configured_repository() -> Option<String> {
    config::section::written_value("language", "repository").and_then(|value| value.as_str().map(str::to_string))
}

/// The language of messages that remain in the repository. `written` is the value of `[language] repository` written in the config; if it is
/// `ja` or `en`, that is used, and if it is not written or is an unknown value, the default language is used (doctor's C33 fails on an
/// unknown value). The environment is not looked at, because varying it per person who runs the command would mix languages in the history of
/// one repository (→ docs/decisions/i18n.md#リポジトリに残る文面は設定の言語だけで決め環境では変えない).
pub fn repository_lang(written: Option<&str>) -> Lang {
    written.and_then(Lang::from_code).unwrap_or_else(default_lang)
}

/// The language of messages that remain in the repository, decided from the config of this process's target repository (`config::repo_root::root`).
pub fn repository() -> Lang {
    repository_lang(configured_repository().as_deref())
}

/// `[language] repository` written in the config (`.config/agent-harness.toml`) of the clone at `root`. None if there is no config, it cannot be
/// read, or it is not written. Used when deciding the language of a clone other than `config::repo_root::root` (init's `--target`, the clone the template
/// is applied to), since `repository()` reads the config of the cwd clone only once.
pub fn written_repository_in(root: &std::path::Path) -> Option<String> {
    written_in(root, "repository")
}

/// `[language] <key>` written in the config of the clone at `root`. None if there is no config, it cannot be read, or the key is
/// not written as a string.
pub(super) fn written_in(root: &std::path::Path, key: &str) -> Option<String> {
    config::other::written_key_at(root, "language", key)?
        .as_str()
        .map(str::to_string)
}

/// The language of messages that remain in the repository, for the clone at `root` (`written_repository_in` read through `repository_lang`).
pub fn repository_in(root: &std::path::Path) -> Lang {
    repository_lang(written_repository_in(root).as_deref())
}

/// The language of the messages the agents send to each other (`[language] message`), from the written value: `ja` or `en` is used, and a value that is not written
/// or is unknown gives the default language of this key (doctor's C33 fails on an unknown value). The environment is not looked at, as with the language of the
/// messages that remain in the repository: the agents of one repository would otherwise write in different languages
/// (→ docs/decisions/i18n.md#エージェントの間のメッセージの言語は設定だけで決め既定は英語にする).
pub fn message_lang(written: Option<&str>) -> Lang {
    written.and_then(Lang::from_code).unwrap_or_else(default_message_lang)
}

/// The language of the config default of `[language] message`.
pub fn default_message_lang() -> Lang {
    config::defaults::defaults("language")
        .into_iter()
        .find_map(|(name, value)| match value {
            config::value::Value::Str(code) if name == "MESSAGE" => Lang::from_code(&code),
            _ => None,
        })
        .unwrap_or(Lang::En)
}

/// `[language] message` written in the config (None if not a string).
pub fn configured_message() -> Option<String> {
    config::section::written_value("language", "message").and_then(|value| value.as_str().map(str::to_string))
}

/// The language of the messages the agents send to each other, decided from the config of this process's target repository.
pub fn message() -> Lang {
    message_lang(configured_message().as_deref())
}

/// The language of the text that goes to GitHub (`[language] github`: Issues, pull requests, commit messages, the body of a Release) of the clone at `root`: Some only when the key is written as `ja` or `en`. None when it is not
/// written, is empty or is not a language; that text then follows the language of the repository (doctor's C33 fails on a value that is not a language).
pub fn github_in(root: &std::path::Path) -> Option<Lang> {
    written_in(root, "github").as_deref().and_then(Lang::from_code)
}

/// `[language] message` written in the config of the clone at `root`. None if there is no config, it cannot be read, or it is not written.
pub fn written_message_in(root: &std::path::Path) -> Option<String> {
    written_in(root, "message")
}

/// The language of the messages the agents send to each other, for the clone at `root`. The watch serves several repositories from one process, so it reads the
/// config of the repository a message is about, not that of its own directory.
pub fn message_in(root: &std::path::Path) -> Lang {
    message_lang(written_message_in(root).as_deref())
}

static DECIDED: OnceLock<Decision> = OnceLock::new();

/// Decides this process's language (called once by `main()`).
pub fn init() {
    DECIDED.get_or_init(|| decide(|name| std::env::var(name).ok(), configured_repository));
}

/// The language decided for this process (None before `init`).
pub fn decided() -> Option<&'static Decision> {
    DECIDED.get()
}

static FORCED: OnceLock<Lang> = OnceLock::new();

/// Fixes the display language of this process to English, whatever the environment and the config say. `harness message`, `harness tasks` and `harness watch` call it before they print, so that
/// their notices, results and screen are English in a repository whose display language is Japanese (→ docs/decisions/i18n.md#harness-message-と-harness-tasks-の出力は表示の言語に依らず英語にし応答の言語は役割ごとに設定で選ぶ,
/// docs/decisions/i18n.md#harness-watch-の画面とイベントログは表示の言語に依らず英語にする).
pub fn force_english() {
    let _ = FORCED.set(Lang::En);
}

/// The display language. Japanese before `init`; English when `force_english` was called.
pub fn current() -> Lang {
    if let Some(lang) = FORCED.get() {
        return *lang;
    }
    decided().map_or(Lang::Ja, |decision| decision.lang)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let pairs: Vec<(String, String)> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        move |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        }
    }

    fn decide_with(pairs: &[(&str, &str)], repository: Option<&str>) -> (Lang, Source) {
        let decision = decide(env_of(pairs), || repository.map(str::to_string));
        (decision.lang, decision.source)
    }

    /// One row of the table (environment, config, expected language and source).
    type Case<'a> = (&'a [(&'a str, &'a str)], Option<&'a str>, (Lang, Source));

    // Decision table for how the language is decided (environment and config pairs → language). Includes the examples of the design proposal for how the language is decided (→ docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
    #[test]
    fn decision_table() {
        use Lang::{En, Ja};
        let cases: &[Case] = &[
            // Higher-priority variables come first.
            (
                &[("LC_ALL", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")],
                None,
                (En, Source::LcAll),
            ),
            (
                &[("LC_MESSAGES", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")],
                None,
                (En, Source::LcMessages),
            ),
            (&[("LANG", "en_US.UTF-8")], Some("ja"), (En, Source::Lang)),
            // An unsupported language does not fall to lower variables but goes on to the config. If the config has none either, the default (en since v2.0.0).
            (
                &[("LC_ALL", "fr_FR.UTF-8"), ("LANG", "en_US.UTF-8")],
                None,
                (En, Source::Default),
            ),
            (
                &[("LC_ALL", "fr_FR.UTF-8"), ("LANG", "ja_JP.UTF-8")],
                Some("en"),
                (En, Source::Config),
            ),
            // C.UTF-8, C, and POSIX specify no language.
            (&[("LANG", "C.UTF-8")], Some("en"), (En, Source::Config)),
            (&[("LC_ALL", "C"), ("LANG", "en_US.UTF-8")], None, (En, Source::Default)),
            (&[("LC_ALL", "POSIX")], Some("ja"), (Ja, Source::Config)),
            // An empty variable is treated as absent and the next is looked at.
            (&[("LC_ALL", ""), ("LANG", "en_US.UTF-8")], None, (En, Source::Lang)),
            // The harness-specific variable comes before LC_ALL.
            (
                &[(ENV, "ja"), ("LC_ALL", "en_US.UTF-8")],
                Some("en"),
                (Ja, Source::Harness),
            ),
            (&[(ENV, "en")], Some("ja"), (En, Source::Harness)),
            // An unsupported value of the harness-specific variable is treated as absent and the lookup starts at LC_ALL.
            (&[(ENV, "fr"), ("LC_ALL", "en_US.UTF-8")], None, (En, Source::LcAll)),
            // An unknown value in the config falls back to the default (doctor's C33 fails on it).
            (&[], Some("fr"), (En, Source::Default)),
            (&[], None, (En, Source::Default)),
            // Differences in how the locale is written.
            (&[("LANG", "en")], None, (En, Source::Lang)),
            (&[("LANG", "ja_JP.eucJP")], Some("en"), (Ja, Source::Lang)),
            (&[("LANG", "en_GB@euro")], None, (En, Source::Lang)),
        ];
        for (env, repository, want) in cases {
            assert_eq!(
                decide_with(env, *repository),
                *want,
                "{env:?} and config {repository:?}"
            );
        }
    }

    // Keeps the value of the harness-specific variable that was not used (doctor outputs it).
    #[test]
    fn ignored_harness_value_is_kept() {
        let decision = decide(env_of(&[(ENV, "fr")]), || None);
        assert_eq!(decision.ignored.as_deref(), Some("fr"));
        let decision = decide(env_of(&[(ENV, "en")]), || None);
        assert_eq!(decision.ignored, None);
    }

    // The config is read only when the environment did not decide.
    #[test]
    fn repository_is_read_only_when_needed() {
        let decision = decide(env_of(&[("LANG", "en_US.UTF-8")]), || panic!("read the config"));
        assert_eq!(decision.lang, Lang::En);
    }

    // The language of messages that remain in the repository is decided only by the value written in the config (it takes no environment argument).
    // A value that is not written or is unknown gives the default language.
    #[test]
    fn repository_lang_reads_only_the_setting() {
        assert_eq!(repository_lang(Some("en")), Lang::En);
        assert_eq!(repository_lang(Some("ja")), Lang::Ja);
        assert_eq!(repository_lang(Some("fr")), default_lang());
        assert_eq!(repository_lang(Some("en_US.UTF-8")), default_lang());
        assert_eq!(repository_lang(None), default_lang());
    }

    // The language of the messages the agents send to each other is decided only by the value written in the config, and the default is English even though the
    // display language before it is decided is Japanese (the failing example is a default that follows the display language).
    #[test]
    fn message_lang_reads_only_the_setting_and_defaults_to_english() {
        assert_eq!(current(), Lang::Ja);
        assert_eq!(message_lang(None), Lang::En);
        assert_eq!(message_lang(Some("ja")), Lang::Ja);
        assert_eq!(message_lang(Some("en")), Lang::En);
        assert_eq!(message_lang(Some("fr")), Lang::En);
        assert_eq!(default_message_lang(), Lang::En);
    }

    // Before it is decided (unit tests), it is Japanese.
    #[test]
    fn undecided_is_japanese() {
        assert_eq!(current(), Lang::Ja);
        assert_eq!(crate::msg!("test.probe", "日本語 {name}", name = "x"), "日本語 x");
    }
}
