//! C33: the language.
//!
//! `check_c33` calls the stage functions in this order: `display_decision` and `base_evidence` (1) →
//! `configured_cell` (2, the settings column) → `translation_cells` (3, the behavior column and part of the entity
//! column) → `delivered_language` and `note_delivered_differs` (4) → `seeded_others` and `note_seed_differs` (5, the
//! rest of the entity column).

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Form, Per, Reach};
use crate::agents::doctor::conditions::words::Phrase;
use crate::agents::doctor::row::{FAIL, PASS, Row, Verdict};
use crate::agents::doctor::words::{list, notes};
use crate::config::{self};
use crate::i18n::language::Decision;
use crate::i18n::{self, Lang};
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

/// The codes of the translated languages, as the conditions of the entity and behavior cells name them (a unit test sees that
/// they are `Lang::TRANSLATED`).
const TRANSLATED_CODES: &[&str] = &["en"];

static REPOSITORY_VALID: Decl = Decl {
    id: "repository.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.repository",
            "[language] repository は、書かれていないか、ja か en"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static MESSAGE_VALID: Decl = Decl {
    id: "message.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.message",
            "[language] message は、書かれていないか、ja か en"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static ORGANIZER_REPLY_VALID: Decl = Decl {
    id: "organizer_reply.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.organizer_reply",
            "[language] organizer_reply は、書かれていないか、空か、ja か en"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static WORKER_REPLY_VALID: Decl = Decl {
    id: "worker_reply.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.worker_reply",
            "[language] worker_reply は、書かれていないか、空か、ja か en"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static GITHUB_VALID: Decl = Decl {
    id: "github.valid",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.github",
            "[language] github は、書かれていないか、空か、ja か en"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static TRANSLATION_READABLE: Decl = Decl {
    id: "translation.readable",
    cell: CellOf::One("installed"),
    per: Per::Fixed(TRANSLATED_CODES),
    text: |lang, language| {
        msg_in!(
            lang,
            "doctor.c33.cond.readable",
            "実行ファイルに同梱した {language} の訳を読める",
            language = language
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static DELIVERED_LANGUAGE: Decl = Decl {
    id: "delivered.language",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.delivered",
            "配布した文書の言語が、設定の言語と同じ（固定のファイルに記録があるとき）"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static SEED_LANGUAGE: Decl = Decl {
    id: "seed.language",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c33.cond.seed",
            "適用した seed が、設定の言語のバージョンである（テンプレートの記録がある派生リポジトリ）"
        )
    },
    exceptions: &[],
    reach: Reach::When(Phrase::TemplateRecord),
};

static TRANSLATION_RENDERS: Decl = Decl {
    id: "translation.renders",
    cell: CellOf::One("invocation"),
    per: Per::Fixed(TRANSLATED_CODES),
    text: |lang, language| {
        msg_in!(
            lang,
            "doctor.c33.cond.renders",
            "同梱した {language} の訳から、文を生成できる",
            language = language
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The declarations of C33, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &REPOSITORY_VALID,
    &MESSAGE_VALID,
    &ORGANIZER_REPLY_VALID,
    &WORKER_REPLY_VALID,
    &GITHUB_VALID,
    &TRANSLATION_READABLE,
    &DELIVERED_LANGUAGE,
    &SEED_LANGUAGE,
    &TRANSLATION_RENDERS,
];

/// C33: language. The settings column is whether `[language] repository` is a language (a value that is not a language
/// fails; a key that is not written passes, because the default language is applied, with a note in the remediation that
/// a clone that uses another language writes it), and whether each of `message`, `organizer_reply`, `worker_reply` and `github`,
/// when written, is a language. The entity
/// column is whether the bundled translations can be read and whether the language of the delivered documents
/// (`language` of the record; ja if there is no line) is the same as the configured language (derived clones only). The
/// behavior column is whether messages can be rendered from the translations. The three columns do not depend on the
/// environment. The display language and its source appear only in evidence and the summary line.
pub fn check_c33() -> Vec<Row> {
    let origin = here!("check_c33");
    let decision = display_decision();
    let written = config::section::written_value("language", "repository");
    let repository_text = written.as_ref().map(written_text);
    let mut draft = Draft::of(Conds::new(DECLS), base_evidence(&decision, repository_text.as_deref()));
    configured_cell(&mut draft, written.as_ref());
    let written_message = config::section::written_value("language", "message");
    draft
        .evidence
        .set("message", written_message.as_ref().map(written_text));
    message_cell(&mut draft, written_message.as_ref());
    for (decl, key) in [
        (&ORGANIZER_REPLY_VALID, "organizer_reply"),
        (&WORKER_REPLY_VALID, "worker_reply"),
        (&GITHUB_VALID, "github"),
    ] {
        let written_reply = config::section::written_value("language", key);
        draft.evidence.set(key, written_reply.as_ref().map(written_text));
        reply_cell(&mut draft, decl, key, written_reply.as_ref());
    }
    translation_cells(&mut draft);
    let delivered = delivered_language();
    let repository = i18n::language::repository();
    if let Some(found) = &delivered {
        let differs = note_delivered_differs(&mut draft, delivered.as_deref(), repository);
        let reason = if differs {
            msg!(
                "doctor.c33.cond.delivered_reason",
                "配布した文書の言語は {delivered}（設定の言語は {repository}）",
                delivered = found,
                repository = repository.code()
            )
        } else {
            String::new()
        };
        draft.conds.put(
            &DELIVERED_LANGUAGE,
            "",
            if differs { Outcome::Fail } else { Outcome::Pass },
            reason,
        );
    }
    draft.evidence.set("delivered", delivered);
    let seeded = seeded_others(repository);
    if let Some(others) = &seeded {
        let differs = note_seed_differs(&mut draft, others, repository);
        let reason = if differs {
            msg!(
                "doctor.c33.cond.seed_reason",
                "{count} 件が別の言語（{langs}）のバージョン（設定の言語は {repository}）",
                count = others.len(),
                langs = list(&seed_langs(others)),
                repository = repository.code()
            )
        } else {
            String::new()
        };
        draft.conds.put(
            &SEED_LANGUAGE,
            "",
            if differs { Outcome::Fail } else { Outcome::Pass },
            reason,
        );
    }
    let remediation = notes(&draft.notes);
    vec![draft.row("C33", origin).remediation(remediation)]
}

/// The display language that was decided at startup; decided here again if `init` has not run.
fn display_decision() -> Decision {
    i18n::language::decided().cloned().unwrap_or_else(|| {
        i18n::language::decide(|name| std::env::var(name).ok(), i18n::language::configured_repository)
    })
}

/// The value of `[language] repository` as text (a value that is not a string is shown as written in TOML).
fn written_text(value: &toml::Value) -> String {
    value.as_str().map_or_else(|| value.to_string(), str::to_string)
}

/// The evidence that does not depend on the checks below: the display language and its source, the written
/// `[language] repository`, this version's default, and the ignored environment variable (if any).
fn base_evidence(decision: &Decision, written_text: Option<&str>) -> J {
    let mut evidence = J::obj();
    evidence
        .set("display", decision.lang.code())
        .set("displaySource", decision.source.name())
        .set("repository", written_text)
        .set("default", i18n::language::default_lang().code());
    if let Some(value) = &decision.ignored {
        evidence.set("ignoredEnv", format!("{}={value}", i18n::language::ENV));
    }
    evidence
}

/// What the settings column says about `[language] repository` (the message to add, if any).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfiguredNote {
    BadValue,
    Write,
}

/// The settings column from "is the key written, and is its value a language". `written` is `None` if the key is not
/// written (pass: the default language is applied; the note says how to write it), `Some(true)` if it is a language
/// code, and `Some(false)` if not (fail).
fn configured_state(written: Option<bool>) -> (Verdict, Option<ConfiguredNote>) {
    match written {
        Some(true) => (PASS, None),
        Some(false) => (FAIL, Some(ConfiguredNote::BadValue)),
        None => (PASS, Some(ConfiguredNote::Write)),
    }
}

/// The condition of the settings column, with the guidance for a value that is not a language and the note for a key that is not
/// written.
fn configured_cell(draft: &mut Draft, written: Option<&toml::Value>) {
    let is_language = written.map(|value| value.as_str().and_then(Lang::from_code).is_some());
    let (cell, note) = configured_state(is_language);
    match note {
        Some(ConfiguredNote::BadValue) => draft.notes.push(msg!(
            "doctor.c33.bad_value",
            "[language] repository には \"ja\" か \"en\" を書く"
        )),
        Some(ConfiguredNote::Write) => draft.notes.push(msg!(
            "doctor.c33.write",
            "[language] repository が書かれていないので、既定の言語（{default}）でファイルを配布する。別の言語を使うなら \"ja\" か \"en\" を書く",
            default = i18n::language::default_lang().code()
        )),
        None => {}
    }
    if cell == PASS {
        draft.conds.put(&REPOSITORY_VALID, "", Outcome::Pass, "");
    } else {
        draft.conds.put(
            &REPOSITORY_VALID,
            "",
            Outcome::Fail,
            written.map_or_default(written_text),
        );
    }
}

/// The settings column for `[language] message`, the language of the messages between agents: a value that is not a language fails (the default language would be applied
/// silently, so a mistyped `"jp"` would turn the messages English with nothing said), and a key that is not written passes with the default (en).
fn message_cell(draft: &mut Draft, written: Option<&toml::Value>) {
    let is_language = written.map(|value| value.as_str().and_then(Lang::from_code).is_some());
    if is_language == Some(false) {
        draft.notes.push(msg!(
            "doctor.c33.bad_message",
            "[language] message には \"ja\" か \"en\" を書く"
        ));
        draft
            .conds
            .put(&MESSAGE_VALID, "", Outcome::Fail, written.map_or_default(written_text));
    } else {
        draft.conds.put(&MESSAGE_VALID, "", Outcome::Pass, "");
    }
}

/// The settings column for `[language] organizer_reply`, `[language] worker_reply` and `[language] github`, the language a role replies to the user in and the language of the text on GitHub: a value that is not a language fails (it would silently
/// give the language of the repository, so a mistyped `"jp"` would change nothing with nothing said), and a key that is not written or is empty passes (the language of the repository applies).
fn reply_cell(draft: &mut Draft, decl: &'static Decl, key: &str, written: Option<&toml::Value>) {
    let is_language = written.map(|value| {
        value
            .as_str()
            .is_some_and(|text| text.is_empty() || Lang::from_code(text).is_some())
    });
    if is_language == Some(false) {
        draft.notes.push(msg!(
            "doctor.c33.bad_reply",
            "[language] {key} には \"ja\" か \"en\" を書く。空にするか行を削除すると、リポジトリの言語になる",
            key = key
        ));
        draft
            .conds
            .put(decl, "", Outcome::Fail, written.map_or_default(written_text));
    } else {
        draft.conds.put(decl, "", Outcome::Pass, "");
    }
}

/// Reads the bundled translations of every translated language: the entity column (can they be read) and the behavior
/// column (can messages be rendered from them), as conditions. Sets the count of messages to the evidence of `draft`.
fn translation_cells(draft: &mut Draft) {
    let mut messages = J::obj();
    for lang in Lang::TRANSLATED {
        match i18n::messages::bundled_messages(lang) {
            Ok(count) => {
                messages.set(lang.code(), count);
                draft.conds.put(&TRANSLATION_READABLE, lang.code(), Outcome::Pass, "");
            }
            Err(why) => {
                messages.set(lang.code(), why.as_str());
                draft
                    .conds
                    .put(&TRANSLATION_READABLE, lang.code(), Outcome::Fail, why.as_str());
                draft.notes.push(msg!(
                    "doctor.c33.unreadable",
                    "同梱した {lang} の訳を読めない（{why}）。ハーネスの不具合として報告する",
                    lang = lang.code(),
                    why = why
                ));
            }
        }
        match i18n::messages::renders(lang) {
            Ok(()) => draft.conds.put(&TRANSLATION_RENDERS, lang.code(), Outcome::Pass, ""),
            Err(why) => {
                draft
                    .conds
                    .put(&TRANSLATION_RENDERS, lang.code(), Outcome::Fail, why.as_str());
                draft.notes.push(msg!(
                    "doctor.c33.cannot_render",
                    "{lang} の訳から文を生成できない（{why}）。ハーネスの不具合として報告する",
                    lang = lang.code(),
                    why = why
                ));
            }
        }
    }
    draft.evidence.set("messages", messages);
}

/// The language of the delivered documents (null for the harness repository and for a clone that has not run sync).
fn delivered_language() -> Option<String> {
    // A record with conflict markers says nothing of the language (T10 names the markers).
    (!is_harness() && !pin::files::record_has_conflict_mark(root()))
        .then(|| pin::files::read(root()))
        .flatten()
        .map(|record| pin::files::written_language(&record).unwrap_or_else(|| Lang::Ja.code().to_string()))
}

/// Whether the delivered language differs from the configured one and the guidance to deliver again should be shown.
fn delivered_differs(delivered: Option<&str>, repository_code: &str) -> bool {
    delivered.is_some_and(|found| found != repository_code)
}

/// Adds the guidance to deliver again if `delivered_differs`. Returns whether it was added.
fn note_delivered_differs(draft: &mut Draft, delivered: Option<&str>, repository: Lang) -> bool {
    let Some(found) = delivered.filter(|_| delivered_differs(delivered, repository.code())) else {
        return false;
    };
    draft.notes.push(msg!(
        "doctor.c33.delivered_differs",
        "配布した文書の言語 {delivered} が、設定の言語 {repository} と違う。harness sync を実行して配布し直す",
        delivered = found,
        repository = repository.code()
    ));
    true
}

/// The language of the applied seeds (→
/// docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める). Counts the blobs of
/// the record that are not in the list of versions applied in the configured language but are in the list of
/// versions in another language, as `(path, language)` sorted by path. In a clone where only sync was run after
/// changing the configured language, the index of the seeds does not match the headings of the delivered documents and
/// C21 fails, so the cause is named. `None` for a clone with no record and for the harness repository.
fn seeded_others(repository: Lang) -> Option<Vec<(String, Lang)>> {
    (!is_harness())
        .then(|| {
            crate::agents::template::plan::record::read_record(root())
                .ok()
                .flatten()
        })
        .flatten()
        .and_then(|record| {
            let source = crate::agents::template::source::Source::bundled(repository).ok()?;
            let mut others: Vec<(String, Lang)> = record
                .files
                .iter()
                .filter_map(|(rel, blob)| source.other_language(rel, blob).map(|lang| (rel.clone(), lang)))
                .collect();
            others.sort_by(|a, b| a.0.cmp(&b.0));
            Some(others)
        })
}

/// The codes of the languages in `others`, sorted and without duplicates.
fn seed_langs(others: &[(String, Lang)]) -> Vec<&str> {
    let mut langs: Vec<&str> = others.iter().map(|(_, lang)| lang.code()).collect();
    langs.sort_unstable();
    langs.dedup();
    langs
}

/// Sets the paths of the seeds in another language to the evidence of `draft`, and adds the guidance to apply again if there is one.
/// Returns whether the guidance was added.
fn note_seed_differs(draft: &mut Draft, others: &[(String, Lang)], repository: Lang) -> bool {
    let paths: Vec<String> = others.iter().map(|(rel, _)| rel.clone()).collect();
    draft.evidence.set("seedOtherLanguage", paths);
    if others.is_empty() {
        return false;
    }
    draft.notes.push(msg!(
        "doctor.c33.seed_differs",
        "適用した seed のうち {count} 件が別の言語（{langs}）のバージョン（設定の言語は {repository}）。harness template apply --check で内容を確認してから、harness template apply を実行する。変更していないファイルは今のバージョンに置き換わる。変更したファイルには --resolved か --overwrite を指定する",
        count = others.len(),
        langs = list(&seed_langs(others)),
        repository = repository.code()
    ));
    true
}

#[cfg(test)]
mod tests {
    use super::{ConfiguredNote, configured_state, delivered_differs, seed_langs};
    use crate::agents::doctor::row::{FAIL, PASS};
    use crate::i18n::Lang;

    // The languages the conditions name are the ones that are translated. Failing example: a language is translated and has no
    // condition (or a condition names a language that is not translated).
    #[test]
    fn the_conditions_name_the_translated_languages() {
        let codes: Vec<&str> = Lang::TRANSLATED.iter().map(|lang| lang.code()).collect();
        assert_eq!(codes, super::TRANSLATED_CODES);
    }

    #[test]
    fn a_language_code_passes() {
        // Passing example: a written language code is pass, with no guidance.
        assert_eq!(configured_state(Some(true)), (PASS, None));
    }

    #[test]
    fn a_value_that_is_not_a_language_fails_with_the_guidance() {
        assert_eq!(configured_state(Some(false)), (FAIL, Some(ConfiguredNote::BadValue)));
    }

    #[test]
    fn a_key_that_is_not_written_passes_with_the_note() {
        // Passing example: the default language is applied, so the cell passes and the note says how to write it.
        // The failing example is the value that is not a language, above.
        assert_eq!(configured_state(None), (PASS, Some(ConfiguredNote::Write)));
    }

    #[test]
    fn a_different_delivered_language_asks_to_deliver_again() {
        assert!(delivered_differs(Some("ja"), "en"));
    }

    #[test]
    fn no_guidance_to_deliver_again_for_the_same_language_or_no_record() {
        assert!(!delivered_differs(Some("en"), "en"));
        assert!(!delivered_differs(None, "en"));
    }

    #[test]
    fn the_seed_languages_are_sorted_without_duplicates() {
        let others = vec![
            ("b.md".to_string(), Lang::Ja),
            ("a.md".to_string(), Lang::En),
            ("c.md".to_string(), Lang::Ja),
        ];
        assert_eq!(seed_langs(&others), vec!["en", "ja"]);
        assert!(seed_langs(&[]).is_empty());
    }
}
