//! The mismatches between the ledger and the bundle (→ docs/adr/0003-bundle-template-seeds-in-harness.md#決定).

use std::collections::{BTreeMap, BTreeSet};

use regex::Regex;

use super::ledger::{HISTORY, Ledger, Unit, hits};
use super::retired;
use super::{ORIGINAL, is_blob, list_separator};
use crate::i18n::Lang;
use crate::languages;
use crate::msg;

/// The bundled files. A sequence of (path in the derived repository, blob name of the current contents) per language;
/// the original (`ORIGINAL`) holds everything bundled, and a translation's language holds only what has a translation.
pub type Bundled = Vec<(Lang, Vec<(String, String)>)>;

/// Of the bundled files, those of that language (empty if none).
pub fn bundled_in(bundled: &[(Lang, Vec<(String, String)>)], lang: Lang) -> &[(String, String)] {
    bundled
        .iter()
        .find(|(each, _)| *each == lang)
        .map_or(&[], |(_, files)| files.as_slice())
}

/// The form of a unit's name (lowercase alphanumerics joined with `-`).
fn name_shape() -> Regex {
    Regex::new(r"^[a-z0-9]+(?:-[a-z0-9]+)*$").expect("regex")
}

/// The reason a form cannot be used as a path in the derived repository. None if it can be used.
pub(super) fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() || path == "/" {
        Some(msg!("template_ledger.path_empty", "空"))
    } else if path.starts_with('/') {
        Some(msg!("template_ledger.path_absolute", "絶対パス"))
    } else if path.starts_with("./") {
        Some(msg!("template_ledger.path_dot_slash", "./ で始まる"))
    } else if path.contains('\\') {
        Some(msg!("template_ledger.path_backslash", "\\ を含む"))
    } else if path
        .trim_end_matches('/')
        .split('/')
        .any(|part| part == ".." || part == "." || part.is_empty())
    {
        Some(msg!("template_ledger.path_bad_part", ".・..・空の要素を含む"))
    } else {
        None
    }
}

/// Mismatches between the ledger and the bundle. `bundled` is the bundled files (per language; `Bundled`). Empty if
/// they match.
///
/// What is checked: the unit names (non-empty, form, not overlapping); that the description is non-empty; that the
/// condition is a language name of the language guard; the form of `paths` and that each matches at least one bundled
/// file of the original; that each bundled file of the original belongs to exactly one unit; that a translation has an
/// original at the same path; and, per language, that `[history.<language>]` holds all of that language's bundled files
/// and only them, with the head being the current contents and the blob names well formed and not overlapping. A ledger
/// with no units is also failed (so that the check does not stay green with 0 targets).
///
/// The steps run in this order, and the problems are listed in the order of the steps: the check for no units,
/// `unit_problems` (the units), `owner_problems` (the owners of the files), `orphan_translation_problems` (the
/// translations), and `history_problems` per language.
pub fn problems(ledger: &Ledger, bundled: &[(Lang, Vec<(String, String)>)]) -> Vec<String> {
    let original = bundled_in(bundled, ORIGINAL);
    let mut out = Vec::new();
    if ledger.units.is_empty() {
        out.push(msg!("template_ledger.no_units", "単位が 1 つも無い"));
    }
    out.extend(unit_problems(&ledger.units, original));
    out.extend(owner_problems(&ledger.units, original));
    out.extend(orphan_translation_problems(bundled, original));
    out.extend(retired::problems(&ledger.retired, &ledger.units));
    for lang in Lang::ALL {
        history_problems(lang, ledger.rows(lang), bundled_in(bundled, lang), &mut out);
    }
    out
}

/// The units' own mismatches, in the order of the units: for each unit, the name, the description, the condition, and
/// the `paths` (`unit_label`, `name_problem`, `description_problem`, `when_problem`, `paths_problems`).
fn unit_problems(units: &[Unit], original: &[(String, String)]) -> Vec<String> {
    let shape = name_shape();
    let known: Vec<&str> = languages::node::MARKERS.iter().map(|(name, _)| *name).collect();
    let mut names = BTreeSet::new();
    let mut out = Vec::new();
    for unit in units {
        let label = unit_label(unit);
        out.extend(name_problem(unit, &label, &shape, &mut names));
        out.extend(description_problem(unit, &label));
        out.extend(when_problem(unit, &label, &known));
        out.extend(paths_problems(unit, &label, original));
    }
    out
}

/// How a unit is called in a problem sentence: its name, or a stand-in when the name is empty.
fn unit_label(unit: &Unit) -> String {
    if unit.name.is_empty() {
        msg!("template_ledger.unnamed_unit", "（名前の無い単位）")
    } else {
        unit.name.clone()
    }
}

/// The problem with a unit's name: a wrong form, or one already in `names` (the names of the units seen so far; a name
/// of the right form is added to it).
fn name_problem<'a>(unit: &'a Unit, label: &str, shape: &Regex, names: &mut BTreeSet<&'a str>) -> Option<String> {
    if !shape.is_match(&unit.name) {
        Some(msg!(
            "template_ledger.bad_name",
            "単位 {label}: 名前は小文字の英数字を - でつないだ形にする",
            label = label
        ))
    } else if !names.insert(unit.name.as_str()) {
        Some(msg!(
            "template_ledger.duplicate_name",
            "単位 {label}: 名前が重なっている",
            label = label
        ))
    } else {
        None
    }
}

/// The problem when a unit's description is empty.
fn description_problem(unit: &Unit, label: &str) -> Option<String> {
    unit.description.trim().is_empty().then(|| {
        msg!(
            "template_ledger.empty_description",
            "単位 {label}: description が空",
            label = label
        )
    })
}

/// The problem when a unit's condition is not one of the language names `known` of the language guard.
fn when_problem(unit: &Unit, label: &str, known: &[&str]) -> Option<String> {
    let when = unit.when.as_ref().filter(|when| !known.contains(&when.as_str()))?;
    Some(msg!(
        "template_ledger.bad_when",
        "単位 {label}: when の {when} は言語ガードの言語でない（使えるのは {known}）",
        label = label,
        when = when,
        known = known.join(&list_separator())
    ))
}

/// The problems with a unit's `paths`: empty, a form that cannot be used, or matching no bundled file of the original.
fn paths_problems(unit: &Unit, label: &str, original: &[(String, String)]) -> Vec<String> {
    let mut out = Vec::new();
    if unit.paths.is_empty() {
        out.push(msg!(
            "template_ledger.empty_paths",
            "単位 {label}: paths が空",
            label = label
        ));
    }
    for path in &unit.paths {
        if let Some(why) = path_problem(path) {
            out.push(msg!(
                "template_ledger.bad_path",
                "単位 {label}: paths の {path} が使えない形（{why}）",
                label = label,
                path = format!("{path:?}"),
                why = why
            ));
        } else if !original.iter().any(|(rel, _)| hits(path, rel)) {
            out.push(msg!(
                "template_ledger.path_no_file",
                "単位 {label}: paths の {path} に一致する同梱のファイルが無い",
                label = label,
                path = path
            ));
        }
    }
    out
}

/// The mismatches in the owners of the original's bundled files, in the order of the files (`owner_problem`).
fn owner_problems(units: &[Unit], original: &[(String, String)]) -> Vec<String> {
    original
        .iter()
        .filter_map(|(rel, _)| owner_problem(units, rel))
        .collect()
}

/// The problem when the file `rel` belongs to no unit or to 2 or more units.
fn owner_problem(units: &[Unit], rel: &str) -> Option<String> {
    let owners: Vec<&str> = units
        .iter()
        .filter(|unit| unit.covers(rel))
        .map(|unit| unit.name.as_str())
        .collect();
    match owners.len() {
        0 => Some(msg!(
            "template_ledger.in_no_unit",
            "{rel}: どの単位にも入っていない",
            rel = rel
        )),
        1 => None,
        count => Some(msg!(
            "template_ledger.in_many_units",
            "{rel}: {count} 個の単位に入っている（{units}）",
            rel = rel,
            count = count,
            units = owners.join(&list_separator())
        )),
    }
}

/// The translations that have no original at the same path, in the order of the languages and files.
fn orphan_translation_problems(
    bundled: &[(Lang, Vec<(String, String)>)],
    original: &[(String, String)],
) -> Vec<String> {
    let mut out = Vec::new();
    for (lang, files) in bundled.iter().filter(|(lang, _)| *lang != ORIGINAL) {
        for (rel, _) in files {
            if !original.iter().any(|(other, _)| other == rel) {
                out.push(msg!(
                    "template_ledger.no_original",
                    "{rel}（{lang} の訳）: 同じパスの原文の seed が無い（訳だけの seed は置かない）",
                    rel = rel,
                    lang = lang.code()
                ));
            }
        }
    }
    out
}

/// Adds to `out` the mismatches between one language's history column and that language's bundle.
fn history_problems(lang: Lang, rows: &[(String, Vec<String>)], files: &[(String, String)], out: &mut Vec<String>) {
    let table = format!("{HISTORY}.{}", lang.code());
    let present: BTreeMap<&str, &str> = files.iter().map(|(rel, blob)| (rel.as_str(), blob.as_str())).collect();
    let mut seen = BTreeSet::new();
    for (rel, blobs) in rows {
        seen.insert(rel.as_str());
        let Some(now) = present.get(rel.as_str()) else {
            out.push(msg!(
                "template_ledger.not_bundled",
                "{table} の {rel}: 同梱に無いパス",
                table = table,
                rel = rel
            ));
            continue;
        };
        if blobs.first().map(String::as_str) != Some(*now) {
            out.push(msg!(
                "template_ledger.not_current",
                "{table} の {rel}: 先頭が同梱する今の中身（{now}）でない（開発用のサブコマンド template-ledger で更新する）",
                table = table,
                rel = rel,
                now = now
            ));
        }
        let mut once = BTreeSet::new();
        for blob in blobs {
            if !is_blob(blob) {
                out.push(msg!(
                    "template_ledger.history_not_blob",
                    "{table} の {rel}: {blob} は blob の名前（SHA-1 の 16 進 40 桁）でない",
                    table = table,
                    rel = rel,
                    blob = format!("{blob:?}")
                ));
            } else if !once.insert(blob.as_str()) {
                out.push(msg!(
                    "template_ledger.duplicate_blob",
                    "{table} の {rel}: {blob} が 2 回ある",
                    table = table,
                    rel = rel,
                    blob = blob
                ));
            }
        }
    }
    for (rel, _) in files {
        if !seen.contains(rel.as_str()) {
            out.push(msg!(
                "template_ledger.missing_path",
                "{table} に {rel} が無い（開発用のサブコマンド template-ledger で更新する）",
                table = table,
                rel = rel
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ledger::Retired;
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const C: &str = "cccccccccccccccccccccccccccccccccccccccc";

    fn unit(name: &str, paths: &[&str], when: Option<&str>) -> Unit {
        Unit {
            name: name.to_string(),
            description: format!("{name} の説明"),
            paths: paths.iter().map(std::string::ToString::to_string).collect(),
            when: when.map(str::to_string),
            skip_if_present: Vec::new(),
            fill_project_name: false,
        }
    }

    fn files(rows: &[(&str, &str)]) -> Vec<(String, String)> {
        rows.iter()
            .map(|(rel, blob)| (rel.to_string(), blob.to_string()))
            .collect()
    }

    fn history(rows: &[(&str, &[&str])]) -> Vec<(String, Vec<String>)> {
        rows.iter()
            .map(|(rel, blobs)| {
                (
                    rel.to_string(),
                    blobs.iter().map(std::string::ToString::to_string).collect(),
                )
            })
            .collect()
    }

    /// A ledger and bundle for the passing examples (2 units, 3 files of the original; including a directory unit and a
    /// conditional unit). No translations.
    fn good() -> (Ledger, Bundled) {
        let ledger = Ledger {
            units: vec![
                unit("readme", &["README.md"], None),
                unit("skill-fix-issue", &[".agents/skills/fix-issue/"], Some("node")),
            ],
            history: vec![(
                Lang::Ja,
                history(&[
                    ("README.md", &[A, B]),
                    (".agents/skills/fix-issue/SKILL.md", &[B]),
                    (".agents/skills/fix-issue/notes.md", &[C]),
                ]),
            )],
            retired: Vec::new(),
        };
        let bundled = vec![(
            Lang::Ja,
            files(&[
                ("README.md", A),
                (".agents/skills/fix-issue/SKILL.md", B),
                (".agents/skills/fix-issue/notes.md", C),
            ]),
        )];
        (ledger, bundled)
    }

    /// `good()` with the en translation of README.md added (current contents C, previous version A).
    fn translated() -> (Ledger, Bundled) {
        let (mut ledger, mut bundled) = good();
        ledger.history.push((Lang::En, history(&[("README.md", &[C, A])])));
        bundled.push((Lang::En, files(&[("README.md", C)])));
        (ledger, bundled)
    }

    fn only(problems: Vec<String>, needle: &str) {
        assert_eq!(problems.len(), 1, "not exactly 1: {problems:?}");
        assert!(problems[0].contains(needle), "does not contain {needle}: {problems:?}");
    }

    fn retired(path: &str, replaced_by: Option<&str>, blobs: &[&str]) -> Retired {
        Retired {
            path: path.to_string(),
            unit: None,
            replaced_by: replaced_by.map(str::to_string),
            blobs: blobs.iter().map(ToString::to_string).collect(),
        }
    }

    // Seeds that left the units: a well-formed entry passes; each of a directory path, a path a unit still lists, a repeated
    // path, a bad replacement, no blobs, a malformed blob and a repeated blob is one problem.
    #[test]
    fn retired_seeds_are_checked() {
        let (mut ledger, bundled) = good();
        ledger.retired = vec![
            retired(".github/dependabot.yml", None, &[A, B]),
            retired(
                ".github/workflows/checks.yml",
                Some(".github/workflows/harness-checks.yml"),
                &[C],
            ),
        ];
        assert_eq!(problems(&ledger, &bundled), Vec::<String>::new());
        let cases: [(Vec<Retired>, &str); 7] = [
            (vec![retired("docs/", None, &[A])], "ディレクトリ"),
            (vec![retired("README.md", None, &[A])], "単位がまだ"),
            (
                vec![retired("x.yml", None, &[A]), retired("x.yml", None, &[B])],
                "2 回ある",
            ),
            (vec![retired("x.yml", Some("/abs"), &[A])], "replaced_by"),
            (vec![retired("x.yml", None, &[])], "blobs が空"),
            (vec![retired("x.yml", None, &["zz"])], "blob の名前"),
            (vec![retired("x.yml", None, &[A, A])], "2 回ある"),
        ];
        for (items, needle) in cases {
            let mut broken = ledger.clone();
            broken.retired = items;
            only(problems(&broken, &bundled), needle);
        }
    }

    #[test]
    fn consistent_ledger_has_no_problems() {
        let (ledger, bundled) = good();
        assert_eq!(problems(&ledger, &bundled), Vec::<String>::new());
        let (ledger, bundled) = translated();
        assert_eq!(problems(&ledger, &bundled), Vec::<String>::new());
    }

    #[test]
    fn empty_ledger_is_a_problem() {
        only(problems(&Ledger::default(), &[]), "単位が 1 つも無い");
    }

    #[test]
    fn unit_names_and_fields_are_checked() {
        let (mut ledger, bundled) = good();
        ledger.units[0].name = "Read_me".to_string();
        only(problems(&ledger, &bundled), "名前は小文字の英数字");

        let (mut ledger, bundled) = good();
        ledger.units[1].name = "readme".to_string();
        only(problems(&ledger, &bundled), "名前が重なっている");

        let (mut ledger, bundled) = good();
        ledger.units[0].description = " ".to_string();
        only(problems(&ledger, &bundled), "description が空");

        let (mut ledger, bundled) = good();
        ledger.units[1].when = Some("python".to_string());
        only(problems(&ledger, &bundled), "言語ガードの言語でない");
    }

    #[test]
    fn unit_paths_are_checked() {
        for (path, needle) in [
            ("/README.md", "絶対パス"),
            ("./README.md", "./ で始まる"),
            ("docs/../README.md", "を含む"),
            ("", "空"),
        ] {
            let (mut ledger, bundled) = good();
            ledger.units[0].paths = vec![path.to_string(), "README.md".to_string()];
            only(problems(&ledger, &bundled), needle);
        }
        let (mut ledger, bundled) = good();
        ledger.units[0].paths.push("LICENSE".to_string());
        only(problems(&ledger, &bundled), "LICENSE に一致する同梱のファイルが無い");

        let (mut ledger, bundled) = good();
        ledger.units[0].paths.clear();
        let found = problems(&ledger, &bundled);
        assert!(found.iter().any(|p| p.contains("paths が空")), "{found:?}");
        assert!(
            found.iter().any(|p| p.contains("README.md: どの単位にも入っていない")),
            "{found:?}"
        );
    }

    #[test]
    fn unit_label_falls_back_for_an_empty_name() {
        // Passing example: a named unit is called by its name.
        assert_eq!(unit_label(&unit("readme", &[], None)), "readme");
        // Failing example: an empty name gets the stand-in.
        assert_eq!(unit_label(&unit("", &[], None)), "（名前の無い単位）");
    }

    #[test]
    fn name_problem_flags_a_wrong_form_and_a_repeat() {
        let shape = name_shape();
        let first = unit("readme", &[], None);
        let again = unit("readme", &[], None);
        let wrong = unit("Read_me", &[], None);
        let mut names = BTreeSet::new();
        // Passing example: a name of the right form seen for the first time.
        assert_eq!(name_problem(&first, "readme", &shape, &mut names), None);
        // Failing examples: the same name again, and a wrong form (which is not added to the names).
        let found = name_problem(&again, "readme", &shape, &mut names);
        assert!(found.is_some_and(|p| p.contains("名前が重なっている")));
        let found = name_problem(&wrong, "Read_me", &shape, &mut names);
        assert!(found.is_some_and(|p| p.contains("名前は小文字の英数字")));
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn description_problem_flags_a_blank_description() {
        let mut one = unit("readme", &[], None);
        assert_eq!(description_problem(&one, "readme"), None);
        one.description = " \t".to_string();
        let found = description_problem(&one, "readme");
        assert!(found.is_some_and(|p| p.contains("description が空")));
    }

    #[test]
    fn when_problem_flags_only_an_unknown_language() {
        let known = ["node", "rust"];
        // Passing examples: no condition, and a known language.
        assert_eq!(when_problem(&unit("a", &[], None), "a", &known), None);
        assert_eq!(when_problem(&unit("a", &[], Some("rust")), "a", &known), None);
        // Failing example: an unknown language, with the usable ones listed.
        let found = when_problem(&unit("a", &[], Some("python")), "a", &known);
        assert!(found.is_some_and(|p| p.contains("when の python") && p.contains("node・rust")));
    }

    #[test]
    fn paths_problems_list_each_problem_in_order() {
        let original = files(&[("README.md", A)]);
        // Passing example: a file that exists.
        assert_eq!(
            paths_problems(&unit("a", &["README.md"], None), "a", &original),
            Vec::<String>::new()
        );
        // Failing examples: no paths, then a bad form followed by a path that hits nothing.
        let found = paths_problems(&unit("a", &[], None), "a", &original);
        assert_eq!(found, vec!["単位 a: paths が空".to_string()]);
        let found = paths_problems(&unit("a", &["/x", "LICENSE"], None), "a", &original);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(found[0].contains("絶対パス"), "{found:?}");
        assert!(found[1].contains("LICENSE に一致する同梱のファイルが無い"), "{found:?}");
    }

    #[test]
    fn owner_problem_flags_no_owner_and_many_owners() {
        let units = vec![
            unit("readme", &["README.md"], None),
            unit("docs", &["docs/"], None),
            unit("docs-again", &["docs/"], None),
        ];
        // Passing example: exactly one owner.
        assert_eq!(owner_problem(&units, "README.md"), None);
        // Failing examples: no owner, and 2 owners.
        assert_eq!(
            owner_problem(&units, "LICENSE").as_deref(),
            Some("LICENSE: どの単位にも入っていない")
        );
        assert_eq!(
            owner_problem(&units, "docs/a.md").as_deref(),
            Some("docs/a.md: 2 個の単位に入っている（docs・docs-again）")
        );
    }

    #[test]
    fn orphan_translation_problems_flag_a_translation_without_an_original() {
        let original = files(&[("README.md", A)]);
        // Passing example: a translation with an original at the same path.
        let bundled = vec![(Lang::Ja, original.clone()), (Lang::En, files(&[("README.md", C)]))];
        assert_eq!(orphan_translation_problems(&bundled, &original), Vec::<String>::new());
        // Failing example: a translation of a file that has no original.
        let bundled = vec![
            (Lang::Ja, original.clone()),
            (Lang::En, files(&[("README.md", C), ("ORPHAN.md", C)])),
        ];
        let found = orphan_translation_problems(&bundled, &original);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("ORPHAN.md（en の訳）"), "{found:?}");
    }

    #[test]
    fn every_bundled_file_belongs_to_exactly_one_unit() {
        // Failing example: a bundled file that belongs to no unit.
        let (ledger, mut bundled) = good();
        bundled[0].1.push(("LICENSE".to_string(), A.to_string()));
        let found = problems(&ledger, &bundled);
        assert!(
            found.iter().any(|p| p == "LICENSE: どの単位にも入っていない"),
            "{found:?}"
        );

        // Failing example: a nested directory written as a separate unit, so that one file belongs to 2 units.
        let (mut ledger, bundled) = good();
        ledger.units.push(unit("skills", &[".agents/skills/"], None));
        let found = problems(&ledger, &bundled);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(
            found
                .iter()
                .all(|p| p.contains("2 個の単位に入っている（skill-fix-issue・skills）")),
            "{found:?}"
        );
    }

    #[test]
    fn history_must_match_the_bundled_content() {
        // Failing example: the head is not the current contents (the seed was fixed and the ledger update was
        // forgotten).
        let (mut ledger, bundled) = good();
        ledger.history[0].1[0].1 = [B, A].iter().map(std::string::ToString::to_string).collect();
        only(
            problems(&ledger, &bundled),
            "history.ja の README.md: 先頭が同梱する今の中身",
        );

        // Failing example: the bundled file has no history.
        let (mut ledger, bundled) = good();
        ledger.history[0].1.remove(2);
        only(
            problems(&ledger, &bundled),
            "history.ja に .agents/skills/fix-issue/notes.md が無い",
        );

        // Failing example: a history for a path that is not bundled.
        let (mut ledger, bundled) = good();
        ledger.history[0].1.push(("LICENSE".to_string(), vec![A.to_string()]));
        only(problems(&ledger, &bundled), "history.ja の LICENSE: 同梱に無いパス");

        // Failing example: the form of a blob name, and an overlap.
        let (mut ledger, bundled) = good();
        ledger.history[0].1[0].1.push("xyz".to_string());
        only(problems(&ledger, &bundled), "blob の名前");
        let (mut ledger, bundled) = good();
        ledger.history[0].1[0].1.push(B.to_string());
        only(problems(&ledger, &bundled), "2 回ある");
    }

    #[test]
    fn translated_history_is_kept_per_language() {
        // Failing example: a translation was added and the history column of that language was forgotten.
        let (mut ledger, bundled) = translated();
        ledger.history.pop();
        only(problems(&ledger, &bundled), "history.en に README.md が無い");

        // Failing example: the head of the translation's history column is not the translation's current contents
        // (fails even if the original's column matches).
        let (mut ledger, bundled) = translated();
        ledger.history[1].1[0].1 = vec![A.to_string(), C.to_string()];
        only(
            problems(&ledger, &bundled),
            "history.en の README.md: 先頭が同梱する今の中身",
        );

        // Failing example: a row for a path with no translation was written in the translation language's column (a
        // path with no translation looks up the original's column).
        let (mut ledger, bundled) = translated();
        ledger.history[1]
            .1
            .push((".agents/skills/fix-issue/SKILL.md".to_string(), vec![B.to_string()]));
        only(
            problems(&ledger, &bundled),
            "history.en の .agents/skills/fix-issue/SKILL.md: 同梱に無いパス",
        );

        // Failing example: a translation with no original at the same path (a seed of only a translation). It belongs
        // to no unit either, so that is checked on the original's side alone.
        let (mut ledger, mut bundled) = translated();
        bundled[1].1.push(("LICENSE".to_string(), A.to_string()));
        ledger.history[1].1.push(("LICENSE".to_string(), vec![A.to_string()]));
        only(
            problems(&ledger, &bundled),
            "LICENSE（en の訳）: 同じパスの原文の seed が無い",
        );
    }
}
