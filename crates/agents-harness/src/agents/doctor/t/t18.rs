//! T18: whether the readers of the harness can still read the files the hosts (Claude Code and Codex) wrote last.

use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{NOT_CHECKED, Row};
use crate::events::core::record::{Body, parse_lines};
use crate::events::io::store::events_root;
use crate::here;
use crate::hostforms::core::judge::{Reader, Report, Sampled, note};
use crate::hostforms::core::table::{MEASURED_CLAUDE, MEASURED_CODEX};
use crate::hostforms::core::tally::{self, Taken, Tally};
use crate::hostforms::io::sample::{self, Window};
use crate::iso;
use crate::message::io::dirs;
use crate::msg_in;
use crate::pyjson::value::Json as J;
use crate::recall::core::codex::codex;
use crate::recall::core::extract::claude;
use crate::recall::core::item::Who;
use crate::stats::core::tokens::Record;
use crate::stats::io::transcripts::Transcripts;
use crate::watch::core::sessions::claude::parse_agent_session;

fn no_records_reason(lang: crate::i18n::Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t18.cond.no_records",
        "ホストの記録が 1 つも無い（確認する対象が無い）"
    )
}

/// The condition of the invocation cell: the newest records the hosts wrote could be read with the readers. What a reader did not take is a note and not a failure: it is a fact about the host on this machine,
/// not a defect of the clone, and it must not stop a commit (a note on a pass, as T15 and T17 do).
static READ: Decl = Decl {
    id: "records.read",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t18.cond.read",
            "ホストが最後に書いた記録を、ハーネスの読み取り処理で読める（読み取れなかったことは注で示し、fail にしない）"
        )
    },
    exceptions: &[Exc {
        name: "no_records",
        outcome: Outcome::NotChecked,
        arg: Arg::Reason,
        reason: no_records_reason,
    }],
    reach: Reach::Always,
};

// The check reads files and nothing is set up for it, so the settings and the installed cells have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);
static INSTALLED_FIXED: Decl = fixed_pass("installed.fixed", "installed", &[]);

/// The declarations of T18, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &INSTALLED_FIXED, &READ];

/// The readers, each of which is handed in as the number of things it takes from a text. The real ones are the ones the harness uses; a table of cases hands in an old one.
pub struct Readers<'a> {
    pub claude_speech: Taken<'a>,
    pub claude_tokens: Taken<'a>,
    pub claude_ledger: Taken<'a>,
    pub codex_speech: Taken<'a>,
    pub codex_tokens: Taken<'a>,
    pub quota: Taken<'a>,
}

/// The files that were sampled, by what they are.
pub struct Files {
    pub claude: Vec<Window>,
    pub ledger: Vec<Window>,
    pub codex: Vec<Window>,
    pub events: Option<Window>,
}

/// What was read, and what the readers took from it: the report of each reader, and the time of the newest quota reading.
pub struct Reading {
    pub reports: Vec<Report>,
    pub sampled: usize,
    pub last_quota_ms: Option<i64>,
}

fn sampled(files: &[Window], count: impl Fn(&str) -> Tally) -> Vec<Sampled> {
    files
        .iter()
        .map(|file| Sampled {
            id: file.id.clone(),
            tally: count(&file.text),
        })
        .collect()
}

/// Counts every reader over the files. Pure in what it is handed: the files and the readers.
pub fn read(files: &Files, readers: &Readers) -> Reading {
    let events: Vec<Window> = files.events.iter().cloned().collect();
    let per_reader = [
        (
            Reader::ClaudeSpeech,
            sampled(&files.claude, |text| tally::claude_speech(text, readers.claude_speech)),
        ),
        (
            Reader::ClaudeTokens,
            sampled(&files.claude, |text| tally::claude_tokens(text, readers.claude_tokens)),
        ),
        (
            Reader::ClaudeLedger,
            sampled(&files.ledger, |text| tally::claude_ledger(text, readers.claude_ledger)),
        ),
        (
            Reader::CodexSpeech,
            sampled(&files.codex, |text| tally::codex_speech(text, readers.codex_speech)),
        ),
        (
            Reader::CodexTokens,
            sampled(&files.codex, |text| tally::codex_tokens(text, readers.codex_tokens)),
        ),
        (
            Reader::Quota,
            sampled(&events, |text| tally::quota(text, readers.quota)),
        ),
    ];
    let last_quota_ms = events
        .iter()
        .flat_map(|window| parse_lines(&window.text).0)
        .filter(|record| matches!(record.body, Body::Quota(_)))
        .map(|record| record.at_ms)
        .max();
    Reading {
        reports: per_reader
            .iter()
            .map(|(reader, files)| Report::of(*reader, files))
            .collect(),
        sampled: files.claude.len() + files.ledger.len() + files.codex.len() + events.len(),
        last_quota_ms,
    }
}

/// The conditions, the note and the evidence from what was read. With nothing to read the invocation cell is not checked, and nothing is said.
pub fn judge(reading: &Reading) -> (Conds, Option<String>, J) {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds.check(&INSTALLED_FIXED, "", true);
    let mut evidence = J::obj();
    evidence
        .entry("measured")
        .set("claude", MEASURED_CLAUDE)
        .set("codex", MEASURED_CODEX);
    evidence.set("sampledFiles", reading.sampled);
    if reading.sampled == 0 {
        let reason = crate::msg!(
            "doctor.t18.cond.no_records",
            "ホストの記録が 1 つも無い（確認する対象が無い）"
        );
        conds.put_exc(&READ, "", "no_records", &reason);
        evidence.entry(NOT_CHECKED).set("invocation", reason.as_str());
        return (conds, None, evidence);
    }
    conds.check(&READ, "", true);
    for report in &reading.reports {
        let slot = evidence.entry("readers").entry(report.reader.key());
        slot.set("files", report.files)
            .set("notTaken", report.lost.len())
            .set("missingLines", report.missing)
            .set("unknownKinds", report.unknown.keys().cloned().collect::<Vec<String>>())
            .set("newerThanMeasured", report.host_is_newer());
        if let Some(version) = &report.version {
            slot.set("writtenBy", version.as_str());
        }
    }
    if let Some(at) = reading.last_quota_ms {
        evidence.set("lastQuotaAt", iso::format(at).as_str());
    }
    (conds, note(&reading.reports), evidence)
}

/// The files the hosts wrote last, on this machine.
fn sample_here() -> Files {
    let transcripts = Transcripts::of_this_user();
    Files {
        claude: transcripts
            .claude_projects()
            .map_or_default(|dir| sample::claude_records(&dir)),
        ledger: transcripts
            .claude_sessions()
            .map_or_default(|dir| sample::ledgers(&dir)),
        codex: transcripts
            .codex_sessions()
            .map_or_default(|dir| sample::codex_records(&dir)),
        events: dirs::current()
            .ok()
            .and_then(|dirs| sample::events_tail(&events_root(&dirs))),
    }
}

fn speech_of(text: &str, take: impl Fn(&str) -> Vec<crate::recall::core::item::Item>) -> usize {
    text.lines()
        .flat_map(take)
        .filter(|item| item.who != Who::Command)
        .count()
}

/// T18: whether the readers can still read what the hosts wrote last. It reads files only (it starts no host and makes no network call), and it is `implemented` whatever it finds: a reader that took nothing is a note.
pub fn check_t18() -> Vec<Row> {
    let origin = here!("check_t18");
    let readers = Readers {
        claude_speech: &|text| speech_of(text, claude),
        claude_tokens: &|text| match Record::of_claude(text) {
            Record::Replies(replies) => replies.len(),
            Record::Cumulative(_) => 0,
        },
        claude_ledger: &|text| usize::from(parse_agent_session(text).is_some()),
        codex_speech: &|text| speech_of(text, codex),
        codex_tokens: &|text| match Record::of_codex(text) {
            Record::Cumulative(totals) => totals.len(),
            Record::Replies(_) => 0,
        },
        quota: &|text| {
            parse_lines(text)
                .0
                .iter()
                .filter(|record| matches!(record.body, Body::Quota(_)))
                .count()
        },
    };
    let reading = read(&sample_here(), &readers);
    let (conds, note, evidence) = judge(&reading);
    vec![
        Row::new("T18", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(note.unwrap_or_default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{PASS, UNCHECKED, Verdict};
    use serde_json::json;

    fn cells(conds: &Conds) -> [Verdict; 3] {
        [
            conds.verdict("configured"),
            conds.verdict("installed"),
            conds.verdict("invocation"),
        ]
    }

    fn jsonl(lines: &[serde_json::Value]) -> String {
        lines.iter().map(|line| line.to_string() + "\n").collect()
    }

    /// A rollout of Codex in the form it writes now: the speech as `item_completed`, and the agent's message as a `response_item` too. The words are made up for the case.
    fn current_codex() -> String {
        jsonl(&[
            json!({"type":"session_meta","payload":{"id":"x","cli_version":"0.167.1"}}),
            json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"打つ"}]}}}),
            json!({"type":"event_msg","payload":{"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"output_text","text":"返す"}]}}}),
            json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"返す"}]}}),
        ])
    }

    fn files_of(codex: String) -> Files {
        Files {
            claude: Vec::new(),
            ledger: Vec::new(),
            codex: vec![Window {
                id: "01a1c8fc-0000".to_string(),
                text: codex,
            }],
            events: None,
        }
    }

    fn real_speech(text: &str) -> usize {
        speech_of(text, codex)
    }

    /// The reader of the first version of the keeping, which knew only the older form (`user_message` and `agent_message`).
    fn old_speech(text: &str) -> usize {
        text.lines()
            .filter(|line| line.contains("\"user_message\"") || line.contains("\"agent_message\""))
            .count()
    }

    fn readers(codex_speech: Taken<'_>) -> Readers<'_> {
        Readers {
            claude_speech: &|_| 1,
            claude_tokens: &|_| 1,
            claude_ledger: &|_| 1,
            codex_speech,
            codex_tokens: &|_| 1,
            quota: &|_| 1,
        }
    }

    #[test]
    fn a_rollout_in_the_current_form_is_read_by_the_current_reader_and_not_by_the_old_one() {
        let files = files_of(current_codex());
        // Passing: the reader the harness has takes the words of the current form; it is a pass and says nothing.
        let (conds, note, _) = judge(&read(&files, &readers(&real_speech)));
        assert_eq!((cells(&conds), note), ([PASS, PASS, PASS], None));
        // Failing: the old reader takes nothing from the same file, which has speech; the note names the reader and the file, and the cells still pass.
        let (conds, note, evidence) = judge(&read(&files, &readers(&old_speech)));
        assert_eq!(cells(&conds), [PASS, PASS, PASS]);
        let note = note.expect("there is a note");
        assert!(
            note.contains("Codex の rollout から発言を読み取る処理")
                && note.contains("1 ファイルのうち")
                && note.contains("01a1c8fc"),
            "{note}"
        );
        assert_eq!(
            evidence
                .get("readers")
                .and_then(|readers| readers.get("codexSpeech"))
                .and_then(|slot| slot.get("notTaken"))
                .map(|value| value.py_eq(&J::from(1usize))),
            Some(true)
        );
    }

    #[test]
    fn a_machine_with_no_record_is_not_checked_and_says_nothing() {
        let (conds, note, evidence) = judge(&read(&files_of(String::new()), &readers(&real_speech)));
        // A file with nothing in it is a file that was read: the cells pass and there is nothing to take.
        assert_eq!((cells(&conds), note), ([PASS, PASS, PASS], None));
        let empty = Files {
            claude: Vec::new(),
            ledger: Vec::new(),
            codex: Vec::new(),
            events: None,
        };
        let (conds, note, evidence_none) = judge(&read(&empty, &readers(&real_speech)));
        assert_eq!((cells(&conds), note), ([PASS, PASS, UNCHECKED], None));
        assert!(evidence_none.get(NOT_CHECKED).is_some() && evidence.get(NOT_CHECKED).is_none());
    }

    #[test]
    fn the_note_holds_no_word_of_what_was_said() {
        // The words of the case are in the file; none of them is in the note or in the evidence.
        let files = files_of(
            current_codex()
                .replace("打つ", "秘密の語-ALPHA")
                .replace("返す", "秘密の語-BETA"),
        );
        let (_, note, evidence) = judge(&read(&files, &readers(&old_speech)));
        let shown = format!("{}{}", note.unwrap_or_default(), crate::pyjson::dump::dumps(&evidence));
        assert!(!shown.contains("ALPHA") && !shown.contains("BETA"), "{shown}");
    }

    #[test]
    fn the_newest_quota_reading_is_in_the_evidence_and_a_line_the_reader_could_not_take_is_a_note() {
        let log = jsonl(&[
            json!({"schema":1,"event":"quota","at":"2026-11-11T07:00:00.000Z","backend":"claude","window":"5h","used_percent":3.0,"resets_at":null}),
            json!({"schema":1,"event":"quota","at":"2026-11-11T08:00:00.000Z","backend":"claude","window":"5h","used_percent":4.0,"resets_at":null}),
        ]);
        let files = Files {
            events: Some(Window {
                id: "2026-11".to_string(),
                text: log,
            }),
            ..files_of(String::new())
        };
        let real = Readers {
            quota: &|text| {
                parse_lines(text)
                    .0
                    .iter()
                    .filter(|record| matches!(record.body, Body::Quota(_)))
                    .count()
            },
            ..readers(&real_speech)
        };
        let (_, note, evidence) = judge(&read(&files, &real));
        assert_eq!(
            evidence.get("lastQuotaAt").and_then(J::as_str),
            Some("2026-11-11T08:00:00.000Z")
        );
        assert_eq!(note, None);
        // The same log with a reader that takes none of its lines.
        let blind = Readers {
            quota: &|_| 0,
            ..readers(&real_speech)
        };
        assert!(
            judge(&read(&files, &blind))
                .1
                .is_some_and(|note| note.contains("quota"))
        );
    }
}
