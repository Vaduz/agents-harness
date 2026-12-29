//! C21: the index and the links of the documents.

use crate::agents::doctor::common::cases::Cases;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::settings::docs_disabled_reason;
use crate::agents::doctor::common::spawn::own_command;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach, fixed_pass};
use crate::agents::doctor::conditions::reused_decls::PROCESS_TIMED_OUT;
use crate::agents::doctor::conditions::words::Arg;
use crate::agents::doctor::row::{Origin, Row};
use crate::config::typed;
use crate::config::{self};
use crate::doc::ways::{self, Finding, Kind};
use crate::i18n::Lang;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

use super::launch::{headline, own_run};

/// The decision table of C21 (the check that the link targets of the documents exist).
const C21_CASES: Cases = Cases {
    file: "crates/agents-harness/tests/doc_docs.rs",
};

fn no_index_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.c21.cond.no_index",
        "[docs] index のファイルが無い（未設定）"
    )
}

/// The exception of every condition: the index file is unset or missing, so the item is not set up yet (`missing`).
const NO_INDEX: Exc = Exc {
    name: "no_index",
    outcome: Outcome::Missing,
    arg: Arg::None,
    reason: no_index_reason,
};

/// The settings cell has nothing to check (the verdict of the docs belongs to the checker).
static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[NO_INDEX]);

/// The installed cell has nothing to check.
static INSTALLED: Decl = fixed_pass("installed.fixed", "installed", &[NO_INDEX]);

static DOCS_EXIT: Decl = Decl {
    id: "docs.exit_zero",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c21.cond.exit_zero",
            "harness docs を実行すると、終了コード 0 で終わる"
        )
    },
    exceptions: &[NO_INDEX, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

/// The declarations of C21, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED, &INSTALLED, &DOCS_EXIT];

/// C21: whether the index and the document links exist. The verdict belongs to `docs` of the `doc` module;
/// this only returns "is the setting enabled", "is there an index", and "is the exit code 0" separately.
///
/// The stages, in order: `disabled` when `[docs] enabled` is false (`disabled_row`); the evidence of the setting
/// (`setting_evidence`) and of the delivered files and the retired places (`note_delivered_and_retired`); the row with
/// the `missing` row when the index file is missing (`index_missing`, `no_index_row`); otherwise the run of the child
/// `docs` and the row from its exit code (`result_row`).
pub fn check_docs() -> Vec<Row> {
    let origin = || here!("check_docs");
    let docs = crate::agents::doctor::common::settings::docs_settings();
    if !typed::truthy(&docs, "ENABLED") {
        return vec![disabled_row(origin())];
    }
    let index_rel = typed::python_text(&docs, "INDEX");
    let delivered = crate::delivery::tree::delivered_files();
    let mut evidence = setting_evidence(&docs, &index_rel, !delivered.is_empty());
    note_delivered_and_retired(
        &mut evidence,
        delivered.len(),
        crate::delivery::tree::retired_places().len(),
    );
    if index_missing(&index_rel, root()) {
        return vec![no_index_row(origin(), evidence)];
    }
    vec![result_row(origin(), evidence)]
}

/// The `disabled` row for when `[docs] enabled` is false.
fn disabled_row(origin: Origin) -> Row {
    crate::agents::doctor::row::disabled("C21", &docs_disabled_reason(), None, origin)
}

/// The note of what the registry of the documents is; whether the delivered files are subtracted from it depends on
/// whether any were delivered.
fn registry_note(has_delivered: bool) -> String {
    if has_delivered {
        msg!(
            "doctor.c21.registry_without_delivered",
            "一覧は使わない（対象は、git が追跡するすべての .md から、[docs.exempt] と配布したファイルを除いたもの）"
        )
    } else {
        msg!(
            "doctor.c21.registry",
            "一覧は使わない（対象は、git が追跡するすべての .md から、[docs.exempt] を除いたもの）"
        )
    }
}

/// What `docs` covers, as the list shown in the evidence.
fn covers() -> Vec<String> {
    vec![
        msg!("doctor.c21.covers_backquoted", "①バッククォートの中のパス"),
        msg!("doctor.c21.covers_headings", "②リンクの見出し"),
        msg!(
            "doctor.c21.covers_code",
            "③コードからの参照（参照先があるかはファイル全体を、アンカーが必須かはコメントだけをチェックする）"
        ),
        msg!("doctor.c21.covers_missing_docs", "存在しない文書への参照"),
        msg!("doctor.c21.covers_external_adr", "外部の ADR の書き方"),
        msg!("doctor.c21.covers_adr_status", "ADR のステータスが一覧と一致するか"),
        msg!(
            "doctor.c21.covers_adr_backlinks",
            "ADR の参照元に挙げた文書から ADR への逆リンク"
        ),
        msg!(
            "doctor.c21.covers_scripts",
            "手順の文書に書いたスクリプト名があるか（Node の言語ガードが有効なときだけ）"
        ),
    ]
}

/// The evidence that comes from the `[docs]` settings: the checker, the registry, what is covered, the index, the removed
/// places, and the switches.
fn setting_evidence(docs: &[(String, crate::config::value::Value)], index_rel: &str, has_delivered: bool) -> J {
    let mut evidence = J::obj();
    evidence
        .set("checker", own_command("docs"))
        .set("registry", registry_note(has_delivered))
        .set("covers", J::strings(&covers()))
        .set("index", index_rel)
        .set(
            "removedPlaces",
            J::strings(&crate::languages::node::missing_places(root(), Some("node"))),
        )
        .set("requireAnchor", typed::truthy(docs, "REQUIRE_ANCHOR"))
        .set("requireAdrQualifier", typed::truthy(docs, "REQUIRE_ADR_QUALIFIER"))
        .set("requireIndexCoverage", typed::truthy(docs, "REQUIRE_INDEX_COVERAGE"))
        .set(
            "exempt",
            typed::get(docs, "EXEMPT").map_or_else(J::obj, crate::agents::doctor::common::settings::value_json),
        );
    evidence
}

/// Puts the counts of the delivered files and of the retired places into `evidence`, each only when it is not zero.
fn note_delivered_and_retired(evidence: &mut J, delivered: usize, retired: usize) {
    if delivered > 0 {
        evidence.set("deliveredExcluded", delivered);
    }
    if retired > 0 {
        evidence.set("retiredPlaces", retired);
    }
}

/// Whether the index file is unset or does not exist under `root`.
fn index_missing(index_rel: &str, root: &std::path::Path) -> bool {
    index_rel.is_empty() || !root.join(index_rel).exists()
}

/// The row for when the index file is missing: not set up (`missing`; all three cells missing), with how to write it.
fn no_index_row(origin: Origin, mut evidence: J) -> Row {
    evidence.set(
        "note",
        msg!("doctor.c21.no_index", "[docs] index のファイルが無い（未設定）"),
    );
    let mut conds = Conds::new(DECLS);
    for decl in DECLS {
        conds.put_exc(decl, "", "no_index", "");
    }
    crate::agents::doctor::row::not_set_up(
        "C21",
        evidence,
        msg!(
            "doctor.c21.write_index",
            "目次の文書を作り、そのパスを {path} の [docs] index に書く",
            path = config::load::CONFIG_REL
        ),
        origin,
    )
    .judged(conds)
}

/// The remediation for the result of `docs`: empty when it passed. When it failed, one entry per kind of finding with its
/// way out, in the order of `Kind` (`link_lines` are the lines for the headings in the documents that the harness placed);
/// only the general guidance when no finding has a way out of its own.
fn fix_remediation(ok: bool, findings: &[Finding], link_lines: &[String], settings: &str) -> String {
    if ok {
        return String::new();
    }
    let general = msg!(
        "doctor.c21.fix",
        "harness docs を実行し、出力された指摘に従って文書かコードの参照を直す"
    );
    // Without a way out of its own: `Other`, and a table of contents that cannot be read (`NoIndex`).
    let plain = |finding: &&Finding| matches!(finding.kind, Kind::Other | Kind::NoIndex);
    if findings.iter().all(|finding| plain(&finding)) {
        return general;
    }
    let mut lines = vec![msg!(
        "doctor.c21.fix_by_kind",
        "harness docs を実行すると指摘の一覧が出る。種類ごとの直し方と、確認のやめ方は次のとおり"
    )];
    lines.extend(not_in_index_step(findings, link_lines));
    lines.extend(no_anchor_step(findings));
    lines.extend(missing_target_step(findings, settings));
    let others = findings.iter().filter(plain).count();
    if others > 0 {
        lines.push(msg!(
            "doctor.c21.fix_other",
            "そのほか（{count} 件）: 出力された指摘に従って文書かコードの参照を直す",
            count = others
        ));
    }
    lines.join("\n")
}

/// The entry for the headings missing from the table of contents, with the lines to add for the documents the harness
/// placed. Empty when there is none.
fn not_in_index_step(findings: &[Finding], link_lines: &[String]) -> Vec<String> {
    let Some(first) = ways::of_kind(findings, Kind::NotInIndex).next() else {
        return Vec::new();
    };
    let mut lines = vec![msg!(
        "doctor.c21.fix_not_in_index",
        "目次に無い見出し（{count} 件）: 見出しへのリンクを {index} に足す。この確認をやめるなら harness config set docs.require_index_coverage false（目次の抜けを確認しなくなる）",
        count = ways::of_kind(findings, Kind::NotInIndex).count(),
        index = first.from
    )];
    if !link_lines.is_empty() {
        lines.push(msg!(
            "doctor.c21.fix_placed_lines",
            "ハーネスが置いた文書の分は、次の行を {index} に足す",
            index = first.from
        ));
        lines.extend(link_lines.iter().map(|line| format!("  {line}")));
    }
    lines
}

/// The entry for the links without a heading. None when there is none.
fn no_anchor_step(findings: &[Finding]) -> Option<String> {
    let count = ways::of_kind(findings, Kind::NoAnchor).count();
    (count > 0).then(|| {
        msg!(
            "doctor.c21.fix_no_anchor",
            "見出しの無いリンク（{count} 件）: リンクに `#見出し` を足す。この確認をやめるなら harness config set docs.require_anchor false（見出しの無いリンクを通すようになる）",
            count = count
        )
    })
}

/// The entry for the references without a target, and the form that leaves a whole directory out. Empty when there is
/// none.
fn missing_target_step(findings: &[Finding], settings: &str) -> Vec<String> {
    let Some(first) = ways::of_kind(findings, Kind::MissingTarget).next() else {
        return Vec::new();
    };
    let mut lines = vec![msg!(
        "doctor.c21.fix_missing_target",
        "行き先の無い参照（{count} 件）: 参照を直す。直さないファイルは、{row}（1 ファイルに 1 行。そのファイルは参照の確認と claims の定期精査の対象から外れる）",
        count = ways::of_kind(findings, Kind::MissingTarget).count(),
        row = ways::table_row(settings, "docs.exempt", &first.file)
    )];
    let files = ways::of_kind(findings, Kind::MissingTarget).map(|finding| finding.file.as_str());
    lines.extend(ways::directory_row(settings, "docs.exempt_dirs", files).map(|line| format!("  {line}")));
    lines
}

/// The findings of `docs --json`; none when it does not end or does not print the list (the general guidance is given).
fn findings_of_docs() -> Vec<Finding> {
    let out = own_run(&["docs", "--json"]);
    if out.timed_out {
        return Vec::new();
    }
    ways::docs_findings(&out.stdout).unwrap_or_default()
}

/// The remediation of a failed `docs`, from its findings and the settings of this clone.
fn advice_for_this_clone() -> String {
    let findings = findings_of_docs();
    let placed = crate::agents::template::withheld::applied_paths(root());
    let lines = ways::link_lines(root(), &findings, &|file| {
        crate::agents::template::withheld::among(&placed, file)
    });
    fix_remediation(false, &findings, &lines, &ways::settings_text(root()))
}

/// Runs the child `docs` and returns the row from its exit code. The exit code and the headline, and the decision table,
/// go to `evidence`.
fn result_row(origin: Origin, evidence: J) -> Row {
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    let out = own_run(&["docs"]);
    if !out.timed_out {
        draft.evidence.set("exit", i64::from(out.code));
    }
    draft.evidence.set("headline", headline(&out.stdout));
    crate::agents::doctor::common::cases::cases_evidence(&mut draft.evidence, &C21_CASES);
    draft.conds.check(&CONFIGURED, "", true);
    draft.conds.check(&INSTALLED, "", true);
    if out.timed_out {
        let shown = own_command("docs");
        draft.put_timed_out(&DOCS_EXIT, "", &shown);
        return draft.row("C21", origin);
    }
    let ok = out.code == 0;
    let reason = if ok {
        String::new()
    } else {
        format!("exit {}", out.code)
    };
    draft
        .conds
        .put(&DOCS_EXIT, "", if ok { Outcome::Pass } else { Outcome::Fail }, reason);
    let remediation = if ok { String::new() } else { advice_for_this_clone() };
    draft.row("C21", origin).remediation(remediation)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The counts go to the evidence only when they are not zero. A pair of examples: neither key when both are zero,
    // and only the key of the one that is not zero.
    #[test]
    fn delivered_and_retired_are_noted_only_when_present() {
        let mut none = J::obj();
        note_delivered_and_retired(&mut none, 0, 0);
        assert!(none.get("deliveredExcluded").is_none() && none.get("retiredPlaces").is_none());
        let mut delivered_only = J::obj();
        note_delivered_and_retired(&mut delivered_only, 3, 0);
        assert!(delivered_only.get("deliveredExcluded").is_some());
        assert!(delivered_only.get("retiredPlaces").is_none());
        let mut retired_only = J::obj();
        note_delivered_and_retired(&mut retired_only, 0, 2);
        assert!(retired_only.get("deliveredExcluded").is_none());
        assert!(retired_only.get("retiredPlaces").is_some());
    }

    // The index is missing when it is unset or the file does not exist, and not when the file exists.
    #[test]
    fn index_missing_when_unset_or_absent() {
        let dir = crate::tempdir::TempDir::new("agents-harness-c21-").expect("tempdir");
        assert!(index_missing("", &dir.path));
        assert!(index_missing("README.md", &dir.path));
        std::fs::write(dir.path.join("README.md"), "").expect("write");
        assert!(!index_missing("README.md", &dir.path));
    }

    // A missing index is `missing` (all 3 cells missing, with how to write it); a disabled setting is `disabled` with
    // its reason and no checked cell. Two different states for the two causes.
    #[test]
    fn a_missing_index_is_missing_and_a_disabled_setting_is_disabled() {
        let origin = here!("tests");
        let missing = no_index_row(origin, J::obj());
        assert_eq!(
            crate::agents::doctor::row::item_state(&missing),
            crate::agents::doctor::row::State::Missing
        );
        assert!(!missing.remediation.is_empty());
        let disabled = disabled_row(origin);
        assert_eq!(
            crate::agents::doctor::row::item_state(&disabled),
            crate::agents::doctor::row::State::Disabled
        );
        assert!(disabled.evidence.get("reason").is_some());
    }

    fn finding(kind: Kind, file: &str) -> Finding {
        Finding {
            kind,
            file: file.to_string(),
            anchor: "a".to_string(),
            from: "AGENTS.md".to_string(),
        }
    }

    // The remediation is empty when `docs` passed and is not when it failed.
    #[test]
    fn fix_remediation_only_when_failed() {
        assert!(fix_remediation(true, &[finding(Kind::NoAnchor, "a.md")], &[], "").is_empty());
        assert!(!fix_remediation(false, &[], &[], "").is_empty());
    }

    // Each kind that occurs is named once with its way out, in the order of `Kind`, whatever the order of the findings; a
    // kind that does not occur is not named.
    #[test]
    fn fix_remediation_names_each_kind_once_in_a_fixed_order() {
        let findings = [
            finding(Kind::MissingTarget, "docs/m.md"),
            finding(Kind::NoAnchor, "docs/n.md"),
            finding(Kind::NotInIndex, "docs/i.md"),
            finding(Kind::NoAnchor, "docs/n.md"),
            finding(Kind::Other, "docs/o.md"),
        ];
        let text = fix_remediation(false, &findings, &[], "[docs.exempt]\n");
        let at = |word: &str| {
            assert_eq!(text.matches(word).count(), 1, "{word}: {text}");
            text.find(word).expect("present")
        };
        let order = [
            at("docs.require_index_coverage false"),
            at("docs.require_anchor false"),
            at("\"docs/m.md\" = \"<reason>\""),
            at("そのほか（1 件）"),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{text}");
        assert!(text.contains("見出しの無いリンク（2 件）"), "{text}");

        let only_links = fix_remediation(false, &findings[1..2], &[], "");
        assert!(only_links.contains("docs.require_anchor"), "{only_links}");
        assert!(!only_links.contains("require_index_coverage"), "{only_links}");
        assert!(!only_links.contains("docs.exempt"), "{only_links}");
    }

    // A table of contents that cannot be read is counted with the findings that have no way out of their own, alone and
    // next to the others.
    #[test]
    fn fix_remediation_counts_an_unreadable_table_of_contents_with_the_others() {
        let alone = fix_remediation(false, &[finding(Kind::NoIndex, "AGENTS.md")], &[], "");
        assert_eq!(alone, fix_remediation(false, &[], &[], ""));
        let mixed = [finding(Kind::NoIndex, "AGENTS.md"), finding(Kind::NoAnchor, "a.md")];
        assert!(fix_remediation(false, &mixed, &[], "").contains("そのほか（1 件）"));
    }

    // The lines for the documents the harness placed follow the entry of the table of contents; without them there is no
    // introduction to them, and findings of other kinds only get the general guidance.
    #[test]
    fn fix_remediation_gives_the_lines_of_the_placed_documents() {
        let findings = [finding(Kind::NotInIndex, "docs/directories.md")];
        let lines = ["- [Map](./docs/directories.md#map)".to_string()];
        let with = fix_remediation(false, &findings, &lines, "");
        assert!(with.ends_with("\n  - [Map](./docs/directories.md#map)"), "{with}");
        assert!(with.contains("ハーネスが置いた文書の分"), "{with}");
        assert!(!fix_remediation(false, &findings, &[], "").contains("ハーネスが置いた文書の分"));
        let other = fix_remediation(false, &[finding(Kind::Other, "a.md")], &[], "");
        assert!(!other.contains('\n') && !other.contains("config set"), "{other}");
    }

    // The registry note subtracts the delivered files only when some were delivered.
    #[test]
    fn registry_note_differs_by_delivered() {
        assert_ne!(registry_note(true), registry_note(false));
    }
}
