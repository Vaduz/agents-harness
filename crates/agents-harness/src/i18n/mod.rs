//! Display language and the message marker `msg!` (→ src/agents_harness/docs/configuration.md#表示の言語, docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
//!
//! - The language is decided once, in `main()` (`language::init`). Before it is decided (unit tests), it is treated as Japanese, so that unit tests
//!   do not depend on the developer's `LANG`. This is a value separate from the config default (`language::default_lang`; en since v2.0.0):
//!   even when the default is en, it is Japanese before it is decided.
//! - The decision is made by `language::decide`: the harness-specific variable (`language::ENV`) → `LC_ALL` → `LC_MESSAGES` → `LANG` → `[language] repository`
//!   in the config → the default. For `LC_*` and `LANG`, only the first non-empty one is looked at, and if it does not indicate a language
//!   (`C`, `POSIX`, an unsupported language), the decision does not fall through to the lower variables but goes on to the config (POSIX
//!   convention). When the harness-specific variable holds an unsupported value, it is treated as absent and the lookup starts at `LC_ALL`.
//! - A message is written as `msg!("<key>", "<Japanese text>", name = value, …)`. The Japanese text stays in the code, and only the English
//!   translation is kept by key in the translation files under `src/agents_harness/locales/en/`. When the display language is ja, or the key
//!   has no translation, the Japanese text is used. The key and the Japanese text must be literals (the self-check scans the source to read
//!   them; `lexer`, `scan`, `audit`).
//! - There are two translation files (`messages::MESSAGE_FILES`). The `<subcommand> --help` description (key `<subcommand>.help`) goes in help.toml and
//!   everything else in messages.toml (so that long descriptions and short messages are read separately; → docs/decisions/i18n.md#--help-の訳は-helptoml-に分け開発用の下位コマンドは訳さない). The reading order is the order
//!   of `messages::MESSAGE_FILES`, and when the same key is in both files, the one read first is used. The self-check fails on a misplaced key and on a
//!   key that is in both files.
//! - The English names of the features of the registry are in `src/agents_harness/locales/en/features.toml` (`features`), in the form of the message
//!   translations; they are data, so they have no `msg!` mark.
//! - Interpolation is by named `{name}` only. `{{` and `}}` are literal braces. When there is an interpolation named `count` and the translation
//!   has `one` and `other`, `one` is used when `count` is 1 and `other` otherwise. A document reference `{ref:<path>#<Japanese slug>}` is
//!   rendered by mapping it to the slug of the document in the configured language and to a path that can be opened in that clone (`refs`).
//!   References to sections of documents that are not delivered (such as this repository's `docs/`) also go inside the
//!   mark (the self-check fails on a `.md#` outside a mark). References outside `src/agents_harness/` are rendered as their content as is.
//!   A bare `.md` mention without a `#` is not made into a mark.
//! - The nested tables of a translation file are walked by `messages::walk_tables` (the path `prefix.key` is made in this one place). `messages::parse_messages` (reading) and `audit` (the shape check) call it and differ only in what they do at each table.
//! - The translations of delivered documents and the table mapping them to the sections of the original are read by `sections` (→ docs/decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める).
//! - Messages that remain in the repository (commit messages, comments in the config template, etc.) are rendered in the configured language
//!   (`repository`), not the display language. The mark is `msg_in!(<language>, "<key>", "<Japanese text>", name = value, …)`, and the language
//!   argument is limited to an identifier or a path (the self-check skips it; → docs/decisions/i18n.md#リポジトリに残る文面は設定の言語だけで決め環境では変えない).
//!
//! Verdicts, values, exit codes, and machine-read output (the keys and values of doctor's `--json`, the hook JSON) do not change with the language.

#[cfg(test)]
mod audit;
pub mod features;
pub mod language;
pub mod lexer;
pub mod messages;
pub mod refs;
pub mod reply;
pub mod scan;
pub mod sections;
#[cfg(test)]
mod separators;

/// The display language.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ja,
    En,
}

impl Lang {
    /// All supported languages.
    pub const ALL: [Lang; 2] = [Lang::Ja, Lang::En];
    /// Languages that have translations (excluding the original ja).
    pub const TRANSLATED: [Lang; 1] = [Lang::En];

    /// The name written in config and environment (`ja`, `en`).
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ja => "ja",
            Lang::En => "en",
        }
    }

    /// Language from a name. None for an unsupported name.
    pub fn from_code(code: &str) -> Option<Lang> {
        match code {
            "ja" => Some(Lang::Ja),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}
