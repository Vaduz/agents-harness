//! What the counts of the sampled records say: which readers took nothing from a record that has something to take, which met lines that lack what they need, and what the note of T18 says about it (→ docs/decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる).
//!
//! A note is made only when a reader took nothing from a record that has something to take, or met a line that lacks what it needs. The kinds it does not know and a host version newer than the measured one are put on that note
//! as a clue to the cause, and are not a note by themselves: a host is new every few days, so a note that stood for those would always be there and nobody would read it.

use std::collections::BTreeMap;

use super::table::Host;
use super::tally::Tally;
use crate::msg;
use crate::watch::core::tools::{Standing, standing};

/// The readers that T18 looks at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reader {
    ClaudeSpeech,
    ClaudeTokens,
    ClaudeLedger,
    CodexSpeech,
    CodexTokens,
    Quota,
}

impl Reader {
    /// The name in `--json`.
    pub fn key(self) -> &'static str {
        match self {
            Reader::ClaudeSpeech => "claudeSpeech",
            Reader::ClaudeTokens => "claudeTokens",
            Reader::ClaudeLedger => "claudeLedger",
            Reader::CodexSpeech => "codexSpeech",
            Reader::CodexTokens => "codexTokens",
            Reader::Quota => "quota",
        }
    }

    /// The host whose files it reads (the quota readings are the harness's own log).
    pub fn host(self) -> Option<Host> {
        match self {
            Reader::ClaudeSpeech | Reader::ClaudeTokens | Reader::ClaudeLedger => Some(Host::Claude),
            Reader::CodexSpeech | Reader::CodexTokens => Some(Host::Codex),
            Reader::Quota => None,
        }
    }

    /// What it is called in the note.
    pub fn label(self) -> String {
        match self {
            Reader::ClaudeSpeech => msg!(
                "doctor.t18.reader.claude_speech",
                "Claude の会話の記録から発言を読み取る処理（recall）"
            ),
            Reader::ClaudeTokens => msg!(
                "doctor.t18.reader.claude_tokens",
                "Claude の会話の記録からトークンを読み取る処理（stats）"
            ),
            Reader::ClaudeLedger => msg!(
                "doctor.t18.reader.claude_ledger",
                "Claude のセッションの一覧を読み取る処理（watch）"
            ),
            Reader::CodexSpeech => msg!(
                "doctor.t18.reader.codex_speech",
                "Codex の rollout から発言を読み取る処理（recall）"
            ),
            Reader::CodexTokens => msg!(
                "doctor.t18.reader.codex_tokens",
                "Codex の rollout からトークンを読み取る処理（stats）"
            ),
            Reader::Quota => msg!("doctor.t18.reader.quota", "watch の記録から quota を読み取る処理"),
        }
    }
}

/// One sampled file: what to call it in the note (the start of its name), and its counts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sampled {
    pub id: String,
    pub tally: Tally,
}

/// What the sampled files say about one reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub reader: Reader,
    /// How many files were read.
    pub files: usize,
    /// The files that have something to take and from which the reader took nothing, newest first.
    pub lost: Vec<String>,
    /// How many lines lack what the reader needs.
    pub missing: usize,
    /// The kinds of lines the table does not know, with the number of lines.
    pub unknown: BTreeMap<String, usize>,
    /// The version of the host that wrote the newest file that says it.
    pub version: Option<String>,
}

impl Report {
    pub fn of(reader: Reader, sampled: &[Sampled]) -> Report {
        let mut unknown: BTreeMap<String, usize> = BTreeMap::new();
        for file in sampled {
            for (kind, count) in &file.tally.unknown {
                *unknown.entry(kind.clone()).or_default() += count;
            }
        }
        Report {
            reader,
            files: sampled.len(),
            lost: sampled
                .iter()
                .filter(|file| file.tally.coarse > 0 && file.tally.taken == 0)
                .map(|file| file.id.clone())
                .collect(),
            missing: sampled.iter().map(|file| file.tally.missing).sum(),
            unknown,
            version: sampled.iter().find_map(|file| file.tally.version.clone()),
        }
    }

    /// Whether the reader has something to say: it took nothing from a file that has something to take, or it met a line that lacks what it needs.
    pub fn speaks(&self) -> bool {
        !self.lost.is_empty() || self.missing > 0
    }

    /// Whether the host that wrote the files is newer than the one the readers were checked against. Nothing is said when either version cannot be ranked.
    pub fn host_is_newer(&self) -> bool {
        let Some(host) = self.reader.host() else {
            return false;
        };
        standing(Some(host.measured()), self.version.as_deref()) == Standing::Behind
    }
}

/// How many ids a note names, and how many kinds.
const NAMED: usize = 3;
const KINDS: usize = 8;

fn first_of(text: &str, count: usize) -> String {
    text.chars().take(count).collect()
}

/// The note of T18, or None when no reader has anything to say. The first line of each reader says which reader, and how many of the files read are the ones it took nothing from.
pub fn note(reports: &[Report]) -> Option<String> {
    let separator = msg!("hostforms.list_separator", "・");
    let mut lines: Vec<String> = Vec::new();
    for report in reports.iter().filter(|report| report.speaks()) {
        let ids: Vec<String> = report.lost.iter().take(NAMED).map(|id| first_of(id, 8)).collect();
        lines.push(msg!(
            "doctor.t18.note.head",
            "{reader}: 新しい順に読んだ {files} ファイルのうち、読み取る内容があるのに何も読み取れなかったのが {lost} ファイル{ids}。必要な項目が無い行が {missing} 行",
            reader = report.reader.label(),
            files = report.files,
            lost = report.lost.len(),
            ids = if ids.is_empty() {
                String::new()
            } else {
                format!("（{}）", ids.join(&separator))
            },
            missing = report.missing
        ));
        if !report.unknown.is_empty() {
            let kinds: Vec<&str> = report.unknown.keys().map(String::as_str).take(KINDS).collect();
            lines.push(msg!(
                "doctor.t18.note.kinds",
                "  表に無い行の種類: {kinds}",
                kinds = kinds.join(&separator)
            ));
        }
        if report.host_is_newer() {
            lines.push(msg!(
                "doctor.t18.note.newer",
                "  記録を書いたホストのバージョン（{written}）が、読み取りを確認したバージョン（{measured}）より新しい",
                written = report.version.as_deref().unwrap_or(""),
                measured = report.reader.host().map_or("", Host::measured)
            ));
        }
    }
    if lines.is_empty() {
        return None;
    }
    lines.push(msg!(
        "doctor.t18.note.fix",
        "読み取り処理をホストの今の形式に合わせて直し、同じ commit で、表（crates/agents-harness/src/hostforms/core/table.rs）の測定したバージョンと行の種類を更新する（決定の記録 doctor の T18。tag を付ける前に、Organizer がこの注を読む）"
    ));
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str, coarse: usize, taken: usize, missing: usize) -> Sampled {
        Sampled {
            id: id.to_string(),
            tally: Tally {
                coarse,
                taken,
                missing,
                ..Tally::default()
            },
        }
    }

    #[test]
    fn a_reader_that_took_nothing_from_a_file_with_something_to_take_is_named_and_the_others_are_not() {
        // Failing: the newest file has speech and nothing taken; the second is fine; the third has nothing to take at all.
        let report = Report::of(
            Reader::CodexSpeech,
            &[
                file("01a1c28c-675b", 3, 0, 0),
                file("01a1c000-0000", 2, 2, 0),
                file("01a1b000-0000", 0, 0, 0),
            ],
        );
        assert_eq!(
            (report.files, report.lost.clone(), report.missing),
            (3, vec!["01a1c28c-675b".to_string()], 0)
        );
        assert!(report.speaks());
        // Passing: every file with something to take had it taken.
        let fine = Report::of(Reader::CodexSpeech, &[file("a", 3, 1, 0), file("b", 0, 0, 0)]);
        assert!(!fine.speaks());
        assert_eq!(note(&[fine]), None);
    }

    #[test]
    fn a_line_that_lacks_what_the_reader_needs_makes_a_note_even_when_the_reader_took_something() {
        let report = Report::of(Reader::ClaudeTokens, &[file("a", 4, 3, 1)]);
        assert!(report.speaks());
        let note = note(&[report]).expect("there is a note");
        assert!(
            note.contains("1 ファイルのうち") && note.contains("必要な項目が無い行が 1 行"),
            "{note}"
        );
        assert!(note.contains("table.rs"), "{note}");
    }

    #[test]
    fn the_kinds_and_the_newer_version_are_put_on_a_note_and_are_not_a_note_by_themselves() {
        let mut tally = Tally {
            coarse: 1,
            taken: 0,
            version: Some("0.200.0".to_string()),
            ..Tally::default()
        };
        tally.unknown.insert("event_msg/item_completed/BrandNew".to_string(), 2);
        let speaking = Report::of(
            Reader::CodexSpeech,
            &[Sampled {
                id: "x".into(),
                tally: tally.clone(),
            }],
        );
        let note = note(&[speaking]).expect("there is a note");
        assert!(
            note.contains("BrandNew") && note.contains("0.200.0") && note.contains("0.167.1"),
            "{note}"
        );
        // Passing: the same kinds and version, with everything taken: no note.
        tally.taken = 1;
        let quiet = Report::of(Reader::CodexSpeech, &[Sampled { id: "x".into(), tally }]);
        assert!(quiet.host_is_newer() && !quiet.speaks());
        assert_eq!(note_of(&quiet), None);
    }

    fn note_of(report: &Report) -> Option<String> {
        note(std::slice::from_ref(report))
    }

    #[test]
    fn a_host_version_is_newer_only_when_it_ranks_above_the_measured_one() {
        let at = |version: &str| {
            let tally = Tally {
                version: Some(version.to_string()),
                ..Tally::default()
            };
            Report::of(Reader::ClaudeSpeech, &[Sampled { id: "a".into(), tally }])
        };
        // Failing: newer, and newer in a number that a text comparison would put the other way (2.1.1000 against 2.1.322).
        assert!(at("2.1.323").host_is_newer() && at("2.1.1000").host_is_newer() && at("2.2.0").host_is_newer());
        // Passing: the same, older, and a version that is not one.
        assert!(!at("2.1.322").host_is_newer() && !at("2.1.300").host_is_newer() && !at("dev").host_is_newer());
        // The quota readings belong to no host.
        assert!(!Report::of(Reader::Quota, &[]).host_is_newer());
    }
}
