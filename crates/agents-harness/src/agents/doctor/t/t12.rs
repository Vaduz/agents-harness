//! T12: the feature registry.

use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Form, Per, Reach};
use crate::agents::doctor::row::{Origin, PASS, Row, skipped};
use crate::agents::doctor::words::{list, sentences};
use crate::here;
use crate::msg;
use crate::msg_in;
use crate::pyjson::value::Json as J;
use crate::strings::toml_strings;

// The registry belongs to the harness repository, so every condition of T12 is of that form (T12 is skipped in a derived clone).

/// The registry exists, can be read, and lists a feature. It is a condition of all 3 cells: when it fails, the other cells have
/// nothing to compare and fail with it.
static REGISTRY_READ: Decl = Decl {
    id: "registry.read",
    cell: CellOf::All3,
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t12.cond.registry_read",
            "機能のレジストリ（{path}）があり、読めて、機能が 1 つ以上ある",
            path = crate::agents::doctor::refs::FEATURES_REL
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static IDS_UNIQUE: Decl = Decl {
    id: "ids.unique",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t12.cond.ids_unique",
            "レジストリの機能の id は、それぞれ 1 つの機能だけが持つ"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static FILES_EXIST: Decl = Decl {
    id: "files.exist",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t12.cond.files_exist",
            "レジストリがハーネスの管理するファイルとして挙げたファイルが、すべて存在する"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static ITEMS_RESOLVE: Decl = Decl {
    id: "items.resolve",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t12.cond.items_resolve",
            "レジストリに書いた doctor の項目の id が、すべて存在する"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

static ITEMS_CLAIMED: Decl = Decl {
    id: "items.claimed",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t12.cond.items_claimed",
            "存在する doctor の項目は、どれもいずれかの機能に書かれている"
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Harness),
};

/// The declarations of T12, in the order they are shown.
pub static DECLS: &[&Decl] = &[
    &REGISTRY_READ,
    &IDS_UNIQUE,
    &FILES_EXIST,
    &ITEMS_RESOLVE,
    &ITEMS_CLAIMED,
];

/// The conditions of a registry that could not be read (it is missing, cannot be read, or lists no feature): all 3 cells fail.
/// `why` is what was found.
fn unread_conds(why: &str) -> Conds {
    let mut conds = Conds::new(DECLS);
    conds.put(&REGISTRY_READ, "", Outcome::Fail, why);
    conds
}

/// The columns of the registry's files (`files` is what the harness owns, and `template_files` is what the template
/// places).
const FEATURE_COLUMNS: [&str; 2] = ["files", "template_files"];

/// How to look up a prerequisite that is not a tool.
const FEATURE_ROOT_FILES: [&str; 1] = ["package.json"];

const FEATURE_UNRESOLVABLE: [&str; 1] = ["GitHub Actions"];

/// The status of a feature in `byFeature` whose prerequisite tool is not in this clone (the feature is out of scope here).
const STATUS_SKIPPED: &str = "skipped";

/// The status of a feature in `byFeature` that this clone cannot verify (no doctor item or decision table, a prerequisite
/// that cannot be decided locally, or a file of the template that is absent).
const STATUS_UNVERIFIED: &str = "unverified";

/// Whether the prerequisites are met. What cannot be decided locally is None. Looked up only once per name.
fn requirement_state(name: &str, cache: &mut Vec<(String, Option<bool>)>) -> Option<bool> {
    if FEATURE_UNRESOLVABLE.contains(&name) {
        return None;
    }
    if FEATURE_ROOT_FILES.contains(&name) {
        return Some(root().join(name).is_file());
    }
    if let Some((_, state)) = cache.iter().find(|(known, _)| known == name) {
        return *state;
    }
    let state = Some(!crate::languages::tools::resolve(root(), name).0.is_empty());
    cache.push((name.to_string(), state));
    state
}

/// "Does it work in this clone" for one feature.
fn feature_status(feature: &toml::Table, cache: &mut Vec<(String, Option<bool>)>, absent_seed: &[String]) -> J {
    let requires = toml_strings(feature.get("requires"));
    let missing: Vec<String> = requires
        .iter()
        .filter(|n| requirement_state(n, cache) == Some(false))
        .cloned()
        .collect();
    let unresolvable: Vec<String> = requires
        .iter()
        .filter(|n| requirement_state(n, cache).is_none())
        .cloned()
        .collect();
    let verified = !toml_strings(feature.get("doctor")).is_empty() || !toml_strings(feature.get("cases")).is_empty();
    let mut out = J::obj();
    if !missing.is_empty() {
        out.set("status", STATUS_SKIPPED).set("missingRequires", missing);
    } else if !verified {
        let gaps = feature.get("gaps").and_then(toml::Value::as_str).unwrap_or("");
        out.set("status", STATUS_UNVERIFIED)
            .set(
                "why",
                msg!("doctor.t12.unverified", "doctor の項目もテーブルテストも無い"),
            )
            .set("gaps", gaps);
    } else {
        // A feature that has a doctor item or a decision table is verified. That the seed files are not in this clone (the
        // harness repository is not their owner) and that a prerequisite cannot be decided here are structural, so they
        // are facts in the evidence, not a missing way of checking.
        out.set("status", PASS.as_str());
        if !absent_seed.is_empty() {
            out.set("absentSeed", absent_seed.to_vec());
        }
        if !unresolvable.is_empty() {
            out.set("unresolvableRequires", unresolvable);
        }
    }
    out
}

/// The registry that was read: the features, and the evidence built so far (the registry's path and the number of
/// features).
type Registry = (Vec<toml::Table>, J);

/// What the features say, compared with this clone.
struct Audit {
    /// `ident: path` of the files the harness owns that do not exist.
    gone: Vec<String>,
    /// `ident: path` of the files the template places that this clone does not have.
    seed_absent: Vec<String>,
    /// `ident: item` of the doctor items that resolve to nothing.
    unknown_items: Vec<String>,
    /// The names of the prerequisites that were looked up, with the answers.
    cache: Vec<(String, Option<bool>)>,
    /// The status of each feature.
    per_feature: J,
}

/// The id of a feature (an empty string if it has none).
fn feature_ident(feature: &toml::Table) -> String {
    feature
        .get("id")
        .and_then(toml::Value::as_str)
        .map_or_else(String::new, str::to_string)
}

/// The ids that more than one feature has, in name order. A second feature with an id would replace the first in
/// `byFeature`, so T12 would say nothing about the first.
fn duplicate_ids(features: &[toml::Table]) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let repeated: std::collections::BTreeSet<String> = features
        .iter()
        .map(feature_ident)
        .filter(|ident| !seen.insert(ident.clone()))
        .collect();
    repeated.into_iter().collect()
}

/// The row for a registry that is missing or lists no feature: all cells fail, with what to do.
fn registry_row(evidence: J, remediation: String, origin: Origin) -> Row {
    Row::new("T12", origin)
        .judged(unread_conds(&remediation))
        .evidence(evidence)
        .remediation(remediation)
}

/// Reads the registry, or returns the item at once if there is nothing to compare: the clone is not the harness's
/// (`skipped`), or the registry is missing, unreadable, or lists no feature (a defect, with all cells failing: the
/// harness repository owns the registry, so its absence is a break of the repository).
fn load_registry(origin: Origin) -> Result<Registry, Box<Row>> {
    let features_rel = crate::agents::doctor::refs::FEATURES_REL;
    if !is_harness() {
        return Err(Box::new(skipped(
            "T12",
            &msg!(
                "doctor.t12.not_delivered",
                "機能のレジストリは package の形の clone には配布されない（ハーネスのリポジトリの T12 が点検する）"
            ),
            None,
            origin,
        )));
    }
    let mut evidence = J::obj();
    evidence.set("registry", features_rel);
    if !root().join(features_rel).is_file() {
        return Err(Box::new(registry_row(
            evidence,
            msg!(
                "doctor.t12.no_registry_fix",
                "機能のレジストリ（{path}）が無い。ハーネスのリポジトリに置く",
                path = features_rel
            ),
            origin,
        )));
    }
    let (features, error) = crate::agents::doctor::refs::feature_registry(root());
    evidence.set("features", features.len());
    if !error.is_empty() {
        let conds = unread_conds(&error);
        evidence.set("error", error);
        return Err(Box::new(
            Row::new("T12", origin)
                .judged(conds)
                .evidence(evidence)
                .remediation(msg!(
                    "doctor.t12.unreadable",
                    "{path}（ハーネスが管理する機能のレジストリ）を読めない",
                    path = features_rel
                )),
        ));
    }
    if features.is_empty() {
        return Err(Box::new(registry_row(
            evidence,
            msg!(
                "doctor.t12.empty_fix",
                "レジストリ（{path}）に機能が 1 つも無い。機能を書く",
                path = features_rel
            ),
            origin,
        )));
    }
    Ok((features, evidence))
}

/// The ids a feature can list under `doctor`: the items of the results so far, and the items in the table.
fn known_items(rows: &[Row]) -> std::collections::BTreeSet<String> {
    let mut known: std::collections::BTreeSet<String> = rows.iter().map(|row| row.id.clone()).collect();
    known.extend(
        crate::agents::doctor::items::ITEMS
            .iter()
            .map(|(id, _, _)| (*id).to_string()),
    );
    known
}

/// Splits the files a feature lists into the missing ones of `files` (`gone`) and of `template_files` (`absent_seed`).
/// `exists` answers for a path with the trailing `/` removed.
fn missing_files(feature: &toml::Table, ident: &str, exists: impl Fn(&str) -> bool) -> (Vec<String>, Vec<String>) {
    let mut gone = Vec::new();
    let mut absent_seed = Vec::new();
    for column in FEATURE_COLUMNS {
        for rel in toml_strings(feature.get(column)) {
            if exists(rel.trim_end_matches('/')) {
                continue;
            }
            if column == "template_files" {
                absent_seed.push(format!("{ident}: {rel}"));
            } else {
                gone.push(format!("{ident}: {rel}"));
            }
        }
    }
    (gone, absent_seed)
}

/// The doctor items a feature lists that are not in `known`.
fn unknown_items_of(feature: &toml::Table, ident: &str, known: &std::collections::BTreeSet<String>) -> Vec<String> {
    toml_strings(feature.get("doctor"))
        .into_iter()
        .filter(|item| !known.contains(item))
        .map(|item| format!("{ident}: {item}"))
        .collect()
}

/// Goes through the features and compares what each lists with this clone.
fn audit_features(features: &[toml::Table], known: &std::collections::BTreeSet<String>) -> Audit {
    let mut audit = Audit {
        gone: Vec::new(),
        seed_absent: Vec::new(),
        unknown_items: Vec::new(),
        cache: Vec::new(),
        per_feature: J::obj(),
    };
    for feature in features {
        let ident = feature_ident(feature);
        let (gone, absent_seed) = missing_files(feature, &ident, |rel| root().join(rel).exists());
        audit.gone.extend(gone);
        audit.seed_absent.extend(absent_seed.iter().cloned());
        audit.unknown_items.extend(unknown_items_of(feature, &ident, known));
        let status = feature_status(feature, &mut audit.cache, &absent_seed);
        audit.per_feature.set(&ident, status);
    }
    audit
}

/// The items in `known` that no feature lists under `doctor`.
fn unclaimed_items(features: &[toml::Table], known: &std::collections::BTreeSet<String>) -> Vec<String> {
    let claimed: std::collections::BTreeSet<String> =
        features.iter().flat_map(|f| toml_strings(f.get("doctor"))).collect();
    known.difference(&claimed).cloned().collect()
}

/// The prerequisites that were looked up, in name order, with the answers.
fn tools_evidence(mut cache: Vec<(String, Option<bool>)>) -> J {
    cache.sort_by(|a, b| a.0.cmp(&b.0));
    let mut tools = J::obj();
    for (name, state) in &cache {
        tools.set(name, J::from(*state));
    }
    tools
}

/// The ids of the features whose status is unverified, in name order.
fn unverified_features(per_feature: &J) -> Vec<String> {
    match per_feature {
        J::Object(pairs) => {
            let mut names: Vec<String> = pairs
                .iter()
                .filter(|(_, status)| status.get("status").and_then(J::as_str) == Some(STATUS_UNVERIFIED))
                .map(|(name, _)| name.clone())
                .collect();
            names.sort();
            names
        }
        _ => Vec::new(),
    }
}

/// `pass` or `fail`.
fn outcome(ok: bool) -> Outcome {
    if ok { Outcome::Pass } else { Outcome::Fail }
}

/// The first five of `items`, joined for a sentence.
fn first5(items: &[String]) -> String {
    list(&items.iter().take(5).collect::<Vec<_>>())
}

/// The problem sentences, one for each group that is not empty, in the order of the remediation.
fn problem_sentences(
    duplicates: &[String],
    gone: &[String],
    unknown_items: &[String],
    unclaimed: &[String],
    unverified: &[String],
) -> Vec<String> {
    let mut problems = Vec::new();
    if !duplicates.is_empty() {
        problems.push(msg!(
            "doctor.t12.duplicate_ids",
            "複数の機能が同じ id を持っている: {ids}",
            ids = first5(duplicates)
        ));
    }
    if !gone.is_empty() {
        problems.push(msg!(
            "doctor.t12.missing_files",
            "存在しないファイルが書かれている: {files}",
            files = first5(gone)
        ));
    }
    if !unknown_items.is_empty() {
        problems.push(msg!(
            "doctor.t12.unknown_items",
            "存在しない doctor の項目の id が書かれている: {ids}",
            ids = first5(unknown_items)
        ));
    }
    if !unclaimed.is_empty() {
        problems.push(msg!(
            "doctor.t12.unclaimed",
            "どの機能にも書かれていない doctor の項目がある（レジストリに追加する）: {ids}",
            ids = first5(unclaimed)
        ));
    }
    if !unverified.is_empty() {
        problems.push(msg!(
            "doctor.t12.unverified_features",
            "確認方法が無い機能がある（doctor の項目もテーブルテストも無い）: {features}",
            features = list(unverified)
        ));
    }
    problems
}

/// T12: whether the feature registry disagrees with this clone.
///
/// The stages: read the registry, or return at once if there is nothing to compare (`load_registry`), find the ids that
/// more than one feature has (`duplicate_ids`), collect the ids
/// that can be listed (`known_items`), compare each feature (`audit_features`, which uses `missing_files` and
/// `unknown_items_of`), find the items no feature lists (`unclaimed_items`), arrange the evidence (`tools_evidence`,
/// `unverified_features`), and write the problems (`problem_sentences`). The cells are decided here: the features' ids
/// for the configured cell, the registry's
/// files for the installed cell, and the doctor items for the invocation cell.
pub fn check_t12(rows: &[Row]) -> Row {
    let origin = here!("check_t12");
    let (features, mut evidence) = match load_registry(origin) {
        Ok(registry) => registry,
        Err(row) => return *row,
    };
    let duplicates = duplicate_ids(&features);
    let known = known_items(rows);
    let audit = audit_features(&features, &known);
    let unclaimed = unclaimed_items(&features, &known);
    let unverified = unverified_features(&audit.per_feature);
    evidence
        .set("duplicateIds", duplicates.clone())
        .set("missingFiles", audit.gone.clone())
        .set("absentSeed", audit.seed_absent)
        .set("unknownItems", audit.unknown_items.clone())
        .set("unclaimedItems", unclaimed.clone())
        .set("byFeature", audit.per_feature)
        .set("tools", tools_evidence(audit.cache));
    let problems = problem_sentences(&duplicates, &audit.gone, &audit.unknown_items, &unclaimed, &unverified);
    let mut conds = Conds::new(DECLS);
    conds.check(&REGISTRY_READ, "", true);
    conds.put(&IDS_UNIQUE, "", outcome(duplicates.is_empty()), first5(&duplicates));
    conds.put(&FILES_EXIST, "", outcome(audit.gone.is_empty()), first5(&audit.gone));
    conds.put(
        &ITEMS_RESOLVE,
        "",
        outcome(audit.unknown_items.is_empty()),
        first5(&audit.unknown_items),
    );
    conds.put(&ITEMS_CLAIMED, "", outcome(unclaimed.is_empty()), first5(&unclaimed));
    Row::new("T12", origin)
        .judged(conds)
        .evidence(evidence)
        .remediation(sentences(&problems))
}

#[cfg(test)]
mod tests {
    use super::{
        STATUS_SKIPPED, STATUS_UNVERIFIED, duplicate_ids, feature_ident, feature_status, missing_files,
        problem_sentences, registry_row, tools_evidence, unclaimed_items, unknown_items_of, unverified_features,
    };
    use crate::agents::doctor::row::{FAIL, State, item_state};
    use crate::here;
    use crate::pyjson::value::Json as J;
    use std::collections::BTreeSet;

    fn feature(text: &str) -> toml::Table {
        toml::from_str(text).expect("a feature table")
    }

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    // A feature that has a doctor item or a decision table is verified (`pass`) even when its seed files are not in this
    // clone and a prerequisite cannot be decided here: both are facts in the evidence. A feature with neither is
    // `unverified`, with or without seed files. A pair on the same absent seed.
    #[test]
    fn a_feature_is_verified_by_a_doctor_item_or_cases_whatever_its_seed_or_prerequisite() {
        let absent = strings(&["f: seed.toml"]);
        let mut cache = Vec::new();
        let verified = feature_status(
            &feature("doctor = [\"T10\"]\nrequires = [\"GitHub Actions\"]"),
            &mut cache,
            &absent,
        );
        assert_eq!(verified.get("status").and_then(J::as_str), Some("pass"));
        assert!(verified.get("absentSeed").is_some() && verified.get("unresolvableRequires").is_some());
        let by_cases = feature_status(&feature("cases = [\"tests/x.rs\"]"), &mut cache, &[]);
        assert_eq!(by_cases.get("status").and_then(J::as_str), Some("pass"));
        let unverified = feature_status(&feature("doctor = []\ncases = []"), &mut cache, &absent);
        assert_eq!(unverified.get("status").and_then(J::as_str), Some(STATUS_UNVERIFIED));
        assert!(unverified.get("absentSeed").is_none());
    }

    #[test]
    fn a_feature_without_an_id_has_an_empty_ident() {
        assert_eq!(feature_ident(&feature("id = \"guard\"")), "guard");
        assert_eq!(feature_ident(&feature("name = \"guard\"")), "");
    }

    #[test]
    fn an_id_that_two_features_have_is_listed_once_and_distinct_ids_are_not() {
        let features = [
            feature("id = \"config\""),
            feature("id = \"sync\""),
            feature("id = \"config\""),
            feature("id = \"config\""),
        ];
        assert_eq!(duplicate_ids(&features), strings(&["config"]));
        assert!(duplicate_ids(&features[..2]).is_empty());
    }

    #[test]
    fn missing_files_split_by_column_and_files_that_exist_are_not_listed() {
        let table = feature("files = [\"a.md\", \"dir/\"]\ntemplate_files = [\"seed.toml\"]");
        let (gone, absent_seed) = missing_files(&table, "f", |_| false);
        assert_eq!(gone, strings(&["f: a.md", "f: dir/"]));
        assert_eq!(absent_seed, strings(&["f: seed.toml"]));
        let (gone, absent_seed) = missing_files(&table, "f", |_| true);
        assert!(gone.is_empty() && absent_seed.is_empty());
    }

    #[test]
    fn missing_files_ask_with_the_trailing_slash_removed() {
        let table = feature("files = [\"dir/\", \"a.md\"]");
        let (gone, _) = missing_files(&table, "f", |rel| rel == "dir");
        assert_eq!(gone, strings(&["f: a.md"]));
    }

    #[test]
    fn only_the_doctor_items_that_are_not_known_are_listed() {
        let table = feature("doctor = [\"T01\", \"T99\"]");
        let known = set(&["T01", "T02"]);
        assert_eq!(unknown_items_of(&table, "f", &known), strings(&["f: T99"]));
        assert!(unknown_items_of(&feature("doctor = [\"T01\"]"), "f", &known).is_empty());
        assert!(unknown_items_of(&feature("id = \"f\""), "f", &known).is_empty());
    }

    #[test]
    fn an_item_listed_by_no_feature_is_unclaimed_and_a_listed_one_is_not() {
        let features = [feature("doctor = [\"T01\"]"), feature("doctor = [\"T02\"]")];
        assert_eq!(
            unclaimed_items(&features, &set(&["T01", "T02", "T03"])),
            strings(&["T03"])
        );
        assert!(unclaimed_items(&features, &set(&["T01", "T02"])).is_empty());
    }

    #[test]
    fn the_tools_are_in_name_order_with_an_undecided_answer_as_null() {
        let tools = tools_evidence(vec![
            ("rust".to_string(), Some(true)),
            ("go".to_string(), None),
            ("node".to_string(), Some(false)),
        ]);
        let J::Object(pairs) = &tools else {
            panic!("an object");
        };
        let names: Vec<&str> = pairs.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["go", "node", "rust"]);
        assert_eq!(tools.get("go"), Some(&J::from(None::<bool>)));
    }

    #[test]
    fn only_the_features_with_the_unverified_status_are_unverified() {
        let mut per_feature = J::obj();
        let mut unverified = J::obj();
        unverified.set("status", STATUS_UNVERIFIED);
        let mut pass = J::obj();
        pass.set("status", "pass");
        let mut skipped = J::obj();
        skipped.set("status", STATUS_SKIPPED);
        per_feature
            .set("b", unverified.clone())
            .set("c", pass)
            .set("d", skipped)
            .set("a", unverified);
        assert_eq!(unverified_features(&per_feature), strings(&["a", "b"]));
        assert!(unverified_features(&J::obj()).is_empty());
        assert!(unverified_features(&J::from("not an object")).is_empty());
    }

    #[test]
    fn one_sentence_is_written_for_each_group_that_is_not_empty() {
        let none: Vec<String> = Vec::new();
        assert!(problem_sentences(&none, &none, &none, &none, &none).is_empty());
        let one = strings(&["x"]);
        assert_eq!(problem_sentences(&one, &none, &none, &none, &none).len(), 1);
        assert_eq!(problem_sentences(&one, &one, &one, &one, &one).len(), 5);
    }

    #[test]
    fn a_sentence_names_the_first_five_only() {
        let many = strings(&["a", "b", "c", "d", "e", "f"]);
        let none: Vec<String> = Vec::new();
        let sentences = problem_sentences(&none, &many, &none, &none, &none);
        assert!(sentences[0].contains('e'));
        assert!(!sentences[0].contains('f'));
    }

    // A registry that is missing or lists no feature is a defect with all cells failing and a remediation (falsifying: a
    // row that is `skipped` hides a broken harness repository; passing: the row names what to do).
    #[test]
    fn a_missing_or_empty_registry_is_a_defect_with_a_remediation() {
        let row = registry_row(J::obj(), "登録簿を置く".to_string(), here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (FAIL, FAIL, FAIL));
        assert_eq!(item_state(&row), State::Defect);
        assert!(!row.remediation.is_empty());
        // Each cell fails by its own condition of the registry, with the remediation as the reason.
        assert_eq!(row.conditions.len(), 3);
        assert!(row.conditions.iter().all(
            |c| c.outcome == crate::agents::doctor::conditions::conds::Outcome::Fail && c.reason == "登録簿を置く"
        ));
    }
}
