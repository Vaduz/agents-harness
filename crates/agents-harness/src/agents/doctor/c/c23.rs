//! C23: the check of the documents at the end of a session.

use crate::agents::doctor::conditions::words::Arg;
use std::path::Path;

use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::seed::{seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::{Ran, own_command};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::row::{Origin, Row};
use crate::agents::doctor::words::list;
use crate::doc::{adr_rules, common};
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::own_run;

fn no_adr_reason(lang: Lang, place: &str) -> String {
    msg_in!(
        lang,
        "doctor.c23.cond.no_adr",
        "{place}/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）",
        place = place
    )
}

/// The exception of every condition: the place of the ADRs (`[docs] adr_dir`, `docs/adr/` by default; the default is a seed) is
/// not in this clone, so the item is not set up yet (`missing`). The argument is the place that was looked at.
const NO_ADR: Exc = Exc {
    name: "no_adr",
    outcome: Outcome::Missing,
    arg: Arg::Location,
    reason: no_adr_reason,
};

static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[NO_ADR]);

static INSTALLED: Decl = fixed_pass("installed.fixed", "installed", &[NO_ADR]);

static UNIQUE_NUMBERS: Decl = Decl {
    id: "numbers.unique",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c23.cond.unique",
            "ADR の番号が重複していない（ADR のディレクトリにある .md のうち、名前が 4 桁の数字と - で始まるものを数える）"
        )
    },
    exceptions: &[NO_ADR],
    reach: Reach::Always,
};

static INDEXED: Decl = Decl {
    id: "index.listed",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c23.cond.indexed",
            "すべての ADR のファイル名が、インデックス（[docs] adr_index。空なら ADR のディレクトリの README.md）に書かれている（インデックスを読めないときは pass）"
        )
    },
    exceptions: &[NO_ADR],
    reach: Reach::Always,
};

static LIST_RUNS: Decl = Decl {
    id: "adr_next.list",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c23.cond.list",
            "番号を割り当てるコマンド adr-next の --list が、終了コード 0 で終わる"
        )
    },
    exceptions: &[NO_ADR, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

/// The declarations of C23, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED, &INSTALLED, &UNIQUE_NUMBERS, &INDEXED, &LIST_RUNS];

/// C23: whether ADR numbering is usable and no number is duplicated. The place is `[docs] adr_dir`; when it is absent the item
/// is not set up (`missing`) with the way to place it (the default place, `docs/adr/`, is a seed).
pub fn check_c23() -> Vec<Row> {
    let origin = || here!("check_c23");
    let values = common::settings();
    let place = adr_rules::adr_dir(&values);
    let adr_dir = root().join(&place);
    if !adr_dir.is_dir() {
        return vec![no_adr_row(&place, origin())];
    }
    let numbers = adr_numbers(&adr_dir);
    let mut duplicates = J::obj();
    for (number, files) in &numbers {
        if files.len() > 1 {
            duplicates.set(number, files.clone());
        }
    }
    let listed = own_run(&["adr-next", "--list"]);
    let (indexed, missing) = index_coverage(&root().join(adr_rules::adr_index(&values)), &numbers);
    // A timed-out `adr-next --list` says nothing about the listing, but duplicates and missing index entries were read
    // from the files and still count.
    let unique = !duplicates.truthy();
    let ok = unique && missing.is_empty() && (listed.code == 0 || listed.timed_out);
    let mut draft = Draft::new(DECLS);
    draft
        .evidence
        .set("tool", own_command("adr-next"))
        .set("adrCount", numbers.iter().map(|(_, files)| files.len()).sum::<usize>())
        .set("duplicates", duplicates);
    if !listed.timed_out {
        draft.evidence.set("listExit", i64::from(listed.code));
    }
    draft
        .evidence
        .set("indexed", indexed)
        .set("missingFromIndex", missing.clone());
    draft.conds.check(&CONFIGURED, "", true);
    draft.conds.check(&INSTALLED, "", true);
    let numbers_with_duplicates: Vec<String> = numbers
        .iter()
        .filter(|(_, files)| files.len() > 1)
        .map(|(number, _)| number.clone())
        .collect();
    draft.conds.put(
        &UNIQUE_NUMBERS,
        "",
        if unique { Outcome::Pass } else { Outcome::Fail },
        list(&numbers_with_duplicates),
    );
    draft.conds.put(
        &INDEXED,
        "",
        if missing.is_empty() {
            Outcome::Pass
        } else {
            Outcome::Fail
        },
        list(&missing),
    );
    put_list_runs(&mut draft, &listed, ok);
    let remediation = if ok {
        String::new()
    } else {
        msg!(
            "doctor.c23.fix",
            "ADR の番号の重複を直し、インデックス（[docs] adr_index。空なら ADR のディレクトリの README.md）に無い ADR のファイル名を書き足す。どちらも無ければ harness adr-next --list を実行してエラーを直す"
        )
    };
    vec![draft.row("C23", origin()).remediation(remediation)]
}

/// The row when the place of the ADRs (`place`) is not in this clone: not set up (`missing`), with the way to place it.
fn no_adr_row(place: &str, origin: Origin) -> Row {
    let mut evidence = J::obj();
    evidence.set(
        "note",
        msg!(
            "doctor.c23.no_adr",
            "{place}/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）",
            place = place
        ),
    );
    let absent = vec![format!("{place}/")];
    let mut conds = Conds::new(DECLS);
    for decl in DECLS {
        conds.put_exc(decl, "", "no_adr", place);
    }
    crate::agents::doctor::row::not_set_up(
        "C23",
        evidence,
        msg!(
            "doctor.c23.place_adr",
            "{place}/ は{placer}（この clone には無い）。ADR を使うなら配置する{hint}",
            place = place,
            placer = seed_placer(""),
            hint = seed_fetch_hint(&absent)
        ),
        origin,
    )
    .judged(conds)
}

/// The ADR files of `adr_dir` grouped by their number (`adr_rules::adr_number_of`: 4 digits and `-` at the start of the name of
/// a `.md` file). A file that is not an ADR's name has no number and is left out.
fn adr_numbers(adr_dir: &Path) -> Vec<(String, Vec<String>)> {
    let mut names: Vec<String> = std::fs::read_dir(adr_dir).map_or_default(|entries| {
        entries
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect()
    });
    names.sort();
    let mut numbers: Vec<(String, Vec<String>)> = Vec::new();
    for name in &names {
        if let Some(head) = adr_rules::adr_number_of(name) {
            match numbers.iter_mut().find(|(known, _)| known == head) {
                Some(slot) => slot.1.push(name.clone()),
                None => numbers.push((head.to_string(), vec![name.clone()])),
            }
        }
    }
    numbers
}

/// The ADR files whose names the index (`index`, the file) contains, and those it does not. Both are empty when the index cannot
/// be read.
fn index_coverage(index: &Path, numbers: &[(String, Vec<String>)]) -> (Vec<String>, Vec<String>) {
    let mut indexed = Vec::new();
    let mut missing = Vec::new();
    if let Ok(body) = std::fs::read_to_string(index) {
        for (_, files) in numbers {
            for name in files {
                if body.contains(name.as_str()) {
                    indexed.push(name.clone());
                } else {
                    missing.push(name.clone());
                }
            }
        }
    }
    (indexed, missing)
}

/// The condition that `adr-next --list` ends with exit code 0. A timeout is not checked; it also makes the invocation cell not
/// checked when nothing else failed (`ok`).
fn put_list_runs(draft: &mut Draft, listed: &Ran, ok: bool) {
    if listed.timed_out {
        let shown = own_command("adr-next --list");
        if ok {
            draft.put_timed_out(&LIST_RUNS, "", &shown);
        } else {
            draft.conds.put_exc(&LIST_RUNS, "", "timed_out", &shown);
        }
    } else if listed.code == 0 {
        draft.conds.put(&LIST_RUNS, "", Outcome::Pass, "");
    } else {
        draft
            .conds
            .put(&LIST_RUNS, "", Outcome::Fail, format!("exit {}", listed.code));
    }
}
