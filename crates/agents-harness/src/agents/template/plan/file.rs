//! The handling of one file: whether to place it, pass it, overwrite it, or apply the three-way merge, and what the
//! three-way merge returns. It reads the file of the derived repository and its git, and writes nothing.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use super::{Action, Choice, OlderBase};
use crate::agents::template::git::{self, history_blobs, index_blobs};
use crate::agents::template::merge3::{common_lines_base, merge_bytes, seed_base};
use crate::agents::template::place;
use crate::agents::template::settings_merge;
use crate::agents::template::source::Source;
use crate::blob::ObjectFormat;
use crate::config;
use crate::delivery::template_ledger::blob_of;
use crate::delivery::template_ledger::record::Record;
use crate::delivery::tree::is_symlink;
use crate::i18n::Lang;
use crate::msg;

/// What is read from the git of the derived repository (candidates for the base, and content).
pub(super) struct Derived<'a> {
    root: &'a Path,
    format: ObjectFormat,
    history: BTreeMap<String, Vec<String>>,
    staged: BTreeMap<String, String>,
}

impl Derived<'_> {
    pub(super) fn new<'a>(root: &'a Path, probe: &[String]) -> Derived<'a> {
        let answer = git::git_bytes(root, &["rev-parse", "--show-object-format"]).unwrap_or_default();
        Derived {
            root,
            format: ObjectFormat::from_answer(&String::from_utf8_lossy(&answer)),
            history: history_blobs(root, probe),
            staged: index_blobs(root, probe),
        }
    }

    /// The content of a blob (None if it cannot be looked up).
    fn read(&self, oid: &str) -> Option<Vec<u8>> {
        git::git_bytes(self.root, &["cat-file", "blob", oid])
    }

    /// The blobs the path took (the history of HEAD and the index), returned as name in the ledger's form (SHA-1) →
    /// name in the git of the derived repository. In a SHA-256 clone, the content is read and the SHA-1 name is
    /// recomputed.
    fn names(&self, rel: &str) -> BTreeMap<String, String> {
        let oids = self
            .history
            .get(rel)
            .into_iter()
            .flatten()
            .chain(self.staged.get(rel))
            .cloned();
        match self.format {
            ObjectFormat::Sha1 => oids.map(|oid| (oid.clone(), oid)).collect(),
            ObjectFormat::Sha256 => oids
                .filter_map(|oid| self.read(&oid).map(|content| (blob_of(&content), oid)))
                .collect(),
        }
    }
}

/// The file under judgment: its path in the derived repository, the bundle it is compared with, and the git of the
/// derived repository. `classify`, `merge` and `choose` all work on one file with these three.
#[derive(Clone, Copy)]
pub(super) struct FileCtx<'a> {
    pub(super) rel: &'a str,
    pub(super) source: &'a Source,
    pub(super) derived: &'a Derived<'a>,
}

/// The content of a file. Err(the reason) if it cannot be read. Going on without reading would treat the unreadable
/// file as a "version with no content", so it stops.
fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|err| {
        msg!(
            "template.cannot_read_stop",
            "{path} を読めない: {err}（何も書いていない）",
            path = path.display(),
            err = err
        )
    })
}

/// The handling of one file. `overwrite` is whether the unit has the overwrite flag, and `backups` is the location for
/// saved content (relative to the repository). The second value is set when the handling is a merge over another base
/// than the version in the record.
pub(super) fn classify(
    file: FileCtx,
    overwrite: bool,
    record: &Record,
    backups: &str,
) -> Result<(Action, Option<OlderBase>), String> {
    let FileCtx { rel, source, derived } = file;
    let target = derived.root.join(rel);
    let theirs = &source.files[rel];
    if is_symlink(&target) || (target.exists() && !target.is_file()) {
        let why = msg!("template.not_regular", "通常のファイルでない");
        return Ok((Action::Unmergeable(why), None));
    }
    if !target.exists() {
        let action = if !overwrite && record.blob(rel).is_some() {
            Action::Deleted
        } else {
            Action::Place
        };
        return Ok((action, None));
    }
    let ours = read(&target)?;
    if ours == *theirs {
        return Ok((Action::Same, None));
    }
    if overwrite {
        let backup = format!("{backups}/{rel}");
        let saved = derived.root.join(&backup);
        // A save of the same day that holds the same content as the file is left by an earlier run that stopped between
        // the save and the write (→ docs/decisions/template.md#seed-を当てる途中で書けなくなったときは戻さず打ち直しで収束させる).
        // Nothing is lost by writing it again, so the run goes on. A save with other content is never overwritten.
        let reusable = saved.is_file() && !is_symlink(&saved) && fs::read(&saved).is_ok_and(|kept| kept == ours);
        let action = if saved.exists() && !reusable {
            Action::Unmergeable(msg!(
                "template.backup_exists",
                "退避先 {backup} がすでにある（前の退避は上書きしない。その退避を移すか削除してから、もう一度実行する）",
                backup = backup
            ))
        } else {
            Action::Overwrite
        };
        return Ok((action, None));
    }
    // Still the template that init wrote (a template of any language will do, including one written before the default
    // language changed, and the template in which only the `repository` line of [language] is active, which is the form
    // init writes now).
    if rel == config::load::CONFIG_REL
        && Lang::ALL.into_iter().any(|lang| {
            config::template::template_in(lang).into_bytes() == ours
                || config::template::scaffold_in(lang).into_bytes() == ours
        })
    {
        return Ok((Action::Scaffold, None));
    }
    let ours_name = blob_of(&ours);
    let current = blob_of(theirs);
    let recorded = record.blob(rel);
    // If there is no record, a past version in any language is read as only out of date (even in a clone whose language
    // was changed, a file nobody edited is overwritten with the current version in the language to apply).
    let stale = match recorded {
        Some(blob) => ours_name == blob,
        None => source.any_version(rel, &ours_name),
    };
    if stale {
        return Ok((Action::Stale, None));
    }
    if recorded == Some(current.as_str()) {
        // The template has not changed since it was last applied.
        return Ok((Action::Taken, None));
    }
    // If the version in the record is a seed of another language, it is a file edited in a clone whose language setting
    // was changed. The three-way merge is not applied (if an old version in the language to apply remains in the
    // history of the derived repository, it would be read as the base and as already taken in, and the file would pass
    // with content in another language).
    if let Some(lang) = recorded.and_then(|blob| source.other_language(rel, blob)) {
        return Ok((Action::OtherLanguage(lang), None));
    }
    merge(file, &ours, &ours_name, &current, recorded)
}

/// Applies the three-way merge to an edited file.
///
/// The candidates for the base are the blob name in the record, and the HEAD history, the index, and the current
/// content of that path in the derived repository. The content can be obtained only for the current bundled version and
/// for the versions in the git of the derived repository, so the column of versions passed to `seed_base` is also
/// narrowed to these two kinds (there is no search that advances the base to an intermediate version; the cost of ADR
/// 0003).
///
/// With a record, a base older than the version in the record would read a file that the repository set back as one it
/// did not change. A file that is itself a version of the template is then not merged (`Action::OtherVersion`), and an
/// edited file is merged with the base named in `OlderBase` (→
/// docs/decisions/template.md#記録より古いバージョンを基点にしてテンプレートの過去のバージョンと同じファイルをマージしない).
fn merge(
    file: FileCtx,
    ours: &[u8],
    ours_name: &str,
    current: &str,
    recorded: Option<&str>,
) -> Result<(Action, Option<OlderBase>), String> {
    let FileCtx { rel, source, derived } = file;
    let theirs = &source.files[rel];
    let names = derived.names(rel);
    let mut cache: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    cache.insert(current.to_string(), theirs.clone());
    cache.insert(ours_name.to_string(), ours.to_vec());
    let mut known: BTreeSet<String> = names.keys().cloned().collect();
    known.insert(ours_name.to_string());
    // The version in the record can be read even if it is not in the history, as long as the object exists (SHA-1 clones
    // only. The object names of a SHA-256 clone differ from the ledger).
    if let Some(blob) = recorded
        && !known.contains(blob)
        && derived.format == ObjectFormat::Sha1
        && let Some(content) = derived.read(blob)
        && blob_of(&content) == blob
    {
        cache.insert(blob.to_string(), content);
        known.insert(blob.to_string());
    }
    let versions: Vec<String> = source
        .versions(rel)
        .iter()
        .filter(|name| name.as_str() == current || known.contains(name.as_str()))
        .cloned()
        .collect();
    let mut lookup = |name: &str| -> Vec<u8> {
        cache
            .entry(name.to_string())
            .or_insert_with(|| names.get(name).and_then(|oid| derived.read(oid)).unwrap_or_default())
            .clone()
    };
    let Some(base) = seed_base(&versions, &known, ours, &mut lookup) else {
        // Separate this only when the content of the version in the record could not be read (a version that could be
        // read but is not in the ledger, for example in a clone where the version was reverted, is just a case of no
        // base).
        let action = if recorded.is_some_and(|blob| !known.contains(blob)) {
            Action::LostBase
        } else {
            Action::NoBase
        };
        return Ok((action, None));
    };
    if base == current {
        return Ok((Action::Taken, None));
    }
    // The column of versions is newest first, so a later position is an older version. A version in the record that is
    // not in the column cannot be compared, so no base is known to be at least as new.
    let position = |blob: &str| source.versions(rel).iter().position(|each| each == blob);
    let older = recorded.and_then(|blob| {
        let at = position(blob);
        let older = at.is_none_or(|at| position(&base).is_some_and(|base| base > at));
        older.then_some(at.is_some())
    });
    if let Some(listed) = older
        && position(ours_name).is_some()
    {
        return Ok((Action::OtherVersion { older: listed }, None));
    }
    let base_text = lookup(&base);
    let short: String = base.chars().take(12).collect();
    let label = msg!("template.label_base", "基点 {short}", short = short);
    let action = sort_merge(rel, ours, (&label, &base_text), theirs, Action::Merge);
    // A settings file that git cannot merge is merged by its headings and keys. None keeps the conflict.
    if matches!(action, Action::Conflict(..))
        && settings_merge::covers(rel)
        && let Some(merged) = settings_merge::merge(ours, &base_text, theirs)
    {
        return Ok(if merged == ours {
            (Action::Taken, None)
        } else {
            (
                Action::Merge(merged),
                older.map(|listed| OlderBase { base: short, listed }),
            )
        });
    }
    let said = matches!(action, Action::Merge(_) | Action::Conflict(..) | Action::Broken(_));
    let note = older.filter(|_| said).map(|listed| OlderBase { base: short, listed });
    Ok((action, note))
}

/// Applies the three-way merge to `ours` and `theirs` over `base` (the label of the base in the markers and its content)
/// and sorts what `git merge-file` returns into a handling. `clean` makes the handling for a merge that applies cleanly,
/// that differs from `ours`, and that can be read: `Action::Merge` for an edited file, and `Action::MergeKeep` for the
/// choice of `init` for a file with no base.
fn sort_merge(
    rel: &str,
    ours: &[u8],
    base: (&str, &[u8]),
    theirs: &[u8],
    clean: impl FnOnce(Vec<u8>) -> Action,
) -> Action {
    let labels = [
        msg!("template.label_ours", "このリポジトリ {rel}", rel = rel),
        base.0.to_string(),
        msg!("template.label_theirs", "テンプレート {rel}", rel = rel),
    ];
    let (code, merged) = merge_bytes(ours, base.1, theirs, [&labels[0], &labels[1], &labels[2]]);
    match code {
        0 if merged == ours => Action::Taken,
        0 if breaks_toml(rel, &merged) => Action::Broken(merged),
        0 => clean(merged),
        1..=127 => Action::Conflict(merged, code),
        _ => Action::Unmergeable(msg!(
            "template.merge_file_failed",
            "git merge-file でマージできない（バイナリのファイルなど）"
        )),
    }
}

/// Whether `merged`, the result of the three-way merge of the file `rel`, is a TOML file that cannot be read as TOML.
/// Even when it applies cleanly line by line, the result can be broken as TOML (a table the derived repository wrote in
/// another place and a table with the same name the template added are placed side by side, for example). If the
/// settings cannot be read, it falls back to the defaults and the rules specific to the repository are silently dropped,
/// so nothing is written.
fn breaks_toml(rel: &str, merged: &[u8]) -> bool {
    rel.ends_with(".toml") && std::str::from_utf8(merged).map_or(true, |text| text.parse::<toml::Table>().is_err())
}

/// The name of the copy of a file that is kept before it is written: `<rel>.orig` next to the file. If that exists, it
/// is `<rel>.<date>.orig`, and if that exists too, `<rel>.<date>-2.orig`, `-3` and so on (an earlier copy is never
/// overwritten). An empty `date` means today. A symlink counts as existing even if it dangles.
fn kept_rel(dst: &Path, rel: &str, date: &str) -> String {
    let taken = |path: &str| dst.join(path).symlink_metadata().is_ok();
    let first = format!("{rel}.orig");
    if !taken(&first) {
        return first;
    }
    let date = if date.is_empty() {
        place::today()
    } else {
        date.to_string()
    };
    let dated = format!("{rel}.{date}.orig");
    if !taken(&dated) {
        return dated;
    }
    (2..)
        .map(|number| format!("{rel}.{date}-{number}.orig"))
        .find(|path| !taken(path))
        .expect("infinite sequence")
}

/// Applies what the user chose to a file with no base. A file that has a base, and the choice to skip, are returned
/// as they are. "Overwrite" keeps the local content as `<name>.orig` and uses the current bundled version. "Merge" uses
/// the lines both share as the base (`common_lines_base`): if it applies cleanly, the merged content is written with the
/// local content kept as `<name>.orig`; a conflict, a merge result that cannot be read as TOML, and a merge that cannot
/// be applied are handled as `merge` does (`sort_merge` sorts them, and nothing is written to the file).
pub(super) fn choose(file: FileCtx, action: Action, choice: Choice, date: &str) -> Result<Action, String> {
    let FileCtx { rel, source, derived } = file;
    let dst = derived.root;
    if !action.lacks_base() {
        return Ok(action);
    }
    match choice {
        Choice::Skip => Ok(action),
        Choice::Overwrite => Ok(Action::ReplaceKeep(kept_rel(dst, rel, date))),
        Choice::Merge => {
            let ours = read(&dst.join(rel))?;
            let theirs = &source.files[rel];
            let base = common_lines_base(&ours, theirs);
            let label = msg!("template.label_common", "両方にある行");
            Ok(sort_merge(rel, &ours, (&label, &base), theirs, |merged| {
                Action::MergeKeep(merged, kept_rel(dst, rel, date))
            }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::template::output::write::apply;
    use crate::agents::template::plan::record::read_record;
    use crate::agents::template::plan::test_support::{
        BACKUPS, Tree, V1, V2, action, docs, git, record, run, source, source_of, unit, write,
    };
    use crate::agents::template::plan::{Options, Outcome, Plan};

    /// The current version of the English translation of V2, and the version before it.
    const E2: &[u8] = b"A\nB\nC\nD\nE\n";
    const E1: &[u8] = b"A\nb\nC\nD\nE\n";

    /// `base` with a column of versions of the translation in `lang` added (`rows` is (path, column of versions of the
    /// translation (newest first))). The language to apply is not changed (the bundled ledger has the columns of
    /// versions of all languages whichever language is applied).
    fn with_rows(mut base: Source, lang: Lang, rows: &[(&str, &[&[u8]])]) -> Source {
        base.ledger.history.push((
            lang,
            rows.iter()
                .map(|(rel, versions)| (rel.to_string(), versions.iter().map(|body| blob_of(body)).collect()))
                .collect(),
        ));
        base
    }

    /// `with_rows`, made into a form that applies the translation of that language.
    fn translated(base: Source, lang: Lang, rows: &[(&str, &[&[u8]])]) -> Source {
        let mut base = with_rows(base, lang, rows);
        for (rel, versions) in rows {
            base.files.insert(rel.to_string(), versions[0].to_vec());
            base.translated.insert(rel.to_string());
        }
        base.lang = lang;
        base
    }

    #[test]
    fn absent_files_are_placed_unless_the_record_says_they_were_deleted() {
        let tree = Tree::new("sha1");
        // Passing example: in a clone with no record, a file missing locally is placed, and the unit is applied.
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Place);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Apply);
        assert!(plan.record_changed && !plan.record_existed);
        assert_eq!(plan.record.applied, ["docs"]);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        assert_eq!(plan.record.version, "v9.9.9");
        // Failing example: if according to the record it was applied before (the derived repository deleted it), it is
        // not placed. The value in the record is kept as it was.
        let before = record(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        let plan = run(&tree, &docs(), Some(&before), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Deleted);
        assert_eq!(*action(&plan, "extra.md"), Action::Deleted);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Pass);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V1).as_str()));
        // The overwrite flag places even a deleted file again.
        let opts = Options {
            overwrite: vec!["docs".to_string()],
            ..Options::default()
        };
        let plan = run(&tree, &docs(), Some(&before), &opts);
        assert_eq!(*action(&plan, "doc.md"), Action::Place);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
    }

    #[test]
    fn stale_copies_are_overwritten() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        // Passing example: in a clone with no record, a file that is still a past version in the ledger is only out of
        // date.
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Stale);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        // Passing example: a file that is still the version in the record (even content not in the ledger) is only out
        // of date.
        let own: &[u8] = b"own\n";
        write(&tree.root, "doc.md", own);
        let plan = run(&tree, &docs(), Some(&record(&[("doc.md", own)])), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Stale);
        // Failing example: if there is a record, it is not read as only out of date even when it equals a past version
        // in the ledger, if it differs from the version in the record (the derived repository reverted it).
        write(&tree.root, "doc.md", V1);
        let three: &[u8] = b"a\nb\nc\nd\nE\n";
        let source = source(
            &[("doc.md", &[V2, three, V1]), ("extra.md", &[b"extra\n"])],
            &[("docs", &["doc.md", "extra.md"], None)],
        );
        let plan = run(&tree, &source, Some(&record(&[("doc.md", three)])), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::OtherVersion { older: true });
    }

    /// Four versions of one seed, oldest first. `P4` is the bundled one.
    const P1: &[u8] = b"a\nb\nc\nd\ne\n";
    const P2: &[u8] = b"a\nB\nc\nd\ne\n";
    const P3: &[u8] = b"a\nB\nc\nD\ne\n";
    const P4: &[u8] = b"A\nB\nc\nD\ne\n";
    const UNLISTED: &[u8] = b"not a version of the seed\n";

    fn four_versions() -> Source {
        source_of(&[("doc.md", &[P4, P3, P2, P1]), ("extra.md", &[b"extra\n"])])
    }

    /// The plan for `doc.md` in a clone of `format` that committed `history` in order, holds the objects `objects` that
    /// no commit reaches, has `ours` as the file and `recorded` as the version in the record.
    fn judged(format: &str, history: &[&[u8]], objects: &[&[u8]], recorded: &[u8], ours: &[u8]) -> Plan {
        let tree = Tree::new(format);
        for body in history {
            tree.commit(&[("doc.md", body), ("extra.md", b"extra\n")]);
        }
        for body in objects {
            write(&tree.root, "object", body);
            git(&tree.root, &["hash-object", "-w", "object"]);
        }
        write(&tree.root, "doc.md", ours);
        run(
            &tree,
            &four_versions(),
            Some(&record(&[("doc.md", recorded)])),
            &Options::default(),
        )
    }

    /// The first twelve characters of the blob name, as the base is shown.
    fn short(body: &[u8]) -> String {
        blob_of(body).chars().take(12).collect()
    }

    /// (label, object format, commits, unreachable objects, version in the record, file, handling)
    type Case<'a> = (
        &'a str,
        &'a str,
        &'a [&'a [u8]],
        &'a [&'a [u8]],
        &'a [u8],
        &'a [u8],
        Action,
    );

    #[test]
    fn a_version_of_the_seed_is_not_merged_over_a_base_older_than_the_record() {
        const OLDER: Action = Action::OtherVersion { older: true };
        const UNKNOWN: Action = Action::OtherVersion { older: false };
        let merged = |body: &[u8]| Action::Merge(body.to_vec());
        let cases: &[Case] = &[
            // Passing examples: a file that is still the version in the record is only out of date, readable or not.
            ("the record, no history", "sha1", &[], &[], P3, P3, Action::Stale),
            ("the record, committed", "sha1", &[P3], &[], P3, P3, Action::Stale),
            // Passing example: the content of the record can be read, so the merge keeps the set-back lines.
            (
                "set back, object",
                "sha1",
                &[P2],
                &[P3],
                P3,
                P2,
                merged(b"A\nB\nc\nd\ne\n"),
            ),
            (
                "set back, committed",
                "sha1",
                &[P3, P2],
                &[],
                P3,
                P2,
                merged(b"A\nB\nc\nd\ne\n"),
            ),
            // Failing examples: without it, the file is not replaced, whatever older version the history holds.
            ("set back", "sha1", &[P2], &[], P3, P2, OLDER),
            (
                "set back, older still in the history",
                "sha1",
                &[P1, P2],
                &[],
                P3,
                P2,
                OLDER,
            ),
            ("set back two versions", "sha1", &[P2, P1], &[], P3, P1, OLDER),
            (
                "set back, SHA-256 with the object",
                "sha256",
                &[P2],
                &[P3],
                P3,
                P2,
                OLDER,
            ),
            // Passing example: the bundled version is in the history, so the file is already taken in.
            (
                "set back, current committed",
                "sha1",
                &[P4, P2],
                &[],
                P3,
                P2,
                Action::Taken,
            ),
            // Passing example: a version newer than the record is only behind in the record.
            ("newer than the record", "sha1", &[P2, P3], &[], P2, P3, merged(P4)),
            // Failing examples: the version in the record is not in the column, so nothing says which is older.
            ("unlisted record", "sha1", &[P2], &[], UNLISTED, P2, UNKNOWN),
            (
                "unlisted record, readable",
                "sha1",
                &[P2],
                &[UNLISTED],
                UNLISTED,
                P2,
                UNKNOWN,
            ),
        ];
        for (label, format, history, objects, recorded, ours, want) in cases {
            let plan = judged(format, history, objects, recorded, ours);
            assert_eq!(action(&plan, "doc.md"), want, "{label}");
            assert!(plan.older_bases.is_empty(), "{label}: {:?}", plan.older_bases);
            if want.is_error() {
                assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error, "{label}");
                assert_eq!(plan.record.blob("doc.md"), Some(blob_of(recorded).as_str()), "{label}");
                assert!(want.resolvable() && want.lacks_base(), "{label}");
            }
        }
    }

    #[test]
    fn an_edited_file_over_an_older_base_says_so() {
        let ours: &[u8] = b"a\nB\nc\nd\ne\nown\n";
        // Passing examples: with the content of the record, nothing is said, and the removed line stays removed.
        let plan = judged("sha1", &[P2, ours], &[P3], P3, ours);
        assert_eq!(
            *action(&plan, "doc.md"),
            Action::Merge(b"A\nB\nc\nd\ne\nown\n".to_vec())
        );
        assert!(plan.older_bases.is_empty());
        // Failing examples: without it, the merge is applied over the older version and says which one.
        let plan = judged("sha1", &[P2, ours], &[], P3, ours);
        assert_eq!(
            *action(&plan, "doc.md"),
            Action::Merge(b"A\nB\nc\nD\ne\nown\n".to_vec())
        );
        let note = |listed| {
            BTreeMap::from([(
                "doc.md".to_string(),
                OlderBase {
                    base: short(P2),
                    listed,
                },
            )])
        };
        assert_eq!(plan.older_bases, note(true));
        // The same with a conflict, whose markers hold a result of the same base.
        let conflicting: &[u8] = b"X\nB\nc\nd\ne\n";
        let plan = judged("sha1", &[P2, conflicting], &[], P3, conflicting);
        assert!(matches!(action(&plan, "doc.md"), Action::Conflict(..)));
        assert_eq!(plan.older_bases, note(true));
        // A version in the record that is not in the column is said in other words.
        let plan = judged("sha1", &[P2, ours], &[UNLISTED], UNLISTED, ours);
        assert!(matches!(action(&plan, "doc.md"), Action::Merge(_)));
        assert_eq!(plan.older_bases, note(false));
    }

    #[test]
    fn a_set_back_file_recorded_by_hand_is_not_replaced_by_the_next_version() {
        let next: &[u8] = b"A\nB\nc\nD\nE\n";
        let template = source_of(&[("doc.md", &[next, P4, P3, P2]), ("extra.md", &[b"extra\n"])]);
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", P2), ("extra.md", b"extra\n")]);
        let resolved = record(&[("doc.md", P4)]);
        // Passing example: while the bundled version is the recorded one, the file is taken in.
        let plan = run(&tree, &four_versions(), Some(&resolved), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
        // Failing example: at the next version, in a clone without the object of the recorded one, it is reported.
        let plan = run(&tree, &template, Some(&resolved), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::OtherVersion { older: true });
    }

    #[test]
    fn init_scaffold_is_replaced_but_an_edited_one_is_not() {
        let tree = Tree::new("sha1");
        let scaffold = config::template::template_in(Lang::Ja).into_bytes();
        let source = source(
            &[(config::load::CONFIG_REL, &[b"[docs]\nenabled = true\n"])],
            &[("config", &[config::load::CONFIG_REL], None)],
        );
        // Passing example: if it is still the init template, it is replaced whatever the language of the template.
        // So is a template in which only the language line is active (the form init places now).
        for lang in Lang::ALL {
            for body in [config::template::template_in(lang), config::template::scaffold_in(lang)] {
                write(&tree.root, config::load::CONFIG_REL, body.as_bytes());
                let plan = run(&tree, &source, None, &Options::default());
                assert_eq!(*action(&plan, config::load::CONFIG_REL), Action::Scaffold, "{lang:?}");
            }
        }
        // Failing example: a template edited by even one character matches no version, so there is no base.
        let mut edited = scaffold.clone();
        edited.extend_from_slice("# 編集\n".as_bytes());
        write(&tree.root, config::load::CONFIG_REL, &edited);
        let plan = run(&tree, &source, None, &Options::default());
        assert_eq!(*action(&plan, config::load::CONFIG_REL), Action::NoBase);
    }

    #[test]
    fn edited_files_are_merged_from_the_derived_history() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        // Passing example: the derived repository took in V1 and then fixed a distant line. With base V1, the change of
        // the current version applies cleanly.
        write(&tree.root, "doc.md", b"a\nb\nc\nd\nE\n");
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Merge(b"a\nB\nc\nd\nE\n".to_vec()));
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        // Failing example: if the same line was fixed into a different form, it conflicts. That file is not written to
        // the record, and the unit is not put into the applied units.
        write(&tree.root, "doc.md", b"a\nX\nc\nd\ne\n");
        let plan = run(&tree, &docs(), None, &Options::default());
        assert!(
            matches!(action(&plan, "doc.md"), Action::Conflict(merged, 1) if merged.starts_with(b"a\n<<<<<<< ")),
            "{:?}",
            action(&plan, "doc.md")
        );
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error);
        assert!(plan.record.blob("doc.md").is_none() && plan.record.applied.is_empty());
        // The file in the unit that applies (the same extra.md) is written to the record (only what applies is
        // applied).
        assert_eq!(plan.record.blob("extra.md"), Some(blob_of(b"extra\n").as_str()));
        assert!(plan.has_errors() && plan.has_diff());
    }

    /// Three versions of a settings file that differ in the comment above a key, and what a repository writes into the
    /// first one. `git merge-file` cannot merge the comment with the written lines next to it.
    const S1: &[u8] = b"# [a]\n# one\n# k = 1\n";
    const S2: &[u8] = b"# [a]\n# two\n# k = 1\n";
    const S3: &[u8] = b"# [a]\n# three\n# k = 1\n";
    const WRITTEN: &[u8] = b"[a]\n# one\nk = 2\n";
    const MERGED: &[u8] = b"[a]\n# two\nk = 2\n";

    #[test]
    fn a_settings_file_is_merged_by_its_keys_where_git_conflicts() {
        let rels = [config::load::CONFIG_REL, "other.toml"];
        let template = source(
            &[(rels[0], &[S2, S1]), (rels[1], &[S2, S1])],
            &[("config", &rels, None)],
        );
        let tree = Tree::new("sha1");
        tree.commit(&[(rels[0], S1), (rels[1], S1)]);
        write(&tree.root, rels[0], WRITTEN);
        write(&tree.root, rels[1], WRITTEN);
        let plan = run(&tree, &template, None, &Options::default());
        // Passing example: the settings file merges and keeps the written value.
        assert_eq!(*action(&plan, rels[0]), Action::Merge(MERGED.to_vec()));
        // Failing example: the same content in another file stays the conflict of git.
        assert!(matches!(action(&plan, rels[1]), Action::Conflict(..)));
        // Failing example: with a changed default of the written key, the settings file stays a conflict too.
        let changed = source(
            &[(rels[0], &[b"# [a]\n# two\n# k = 3\n", S1]), (rels[1], &[S2, S1])],
            &[("config", &rels, None)],
        );
        let plan = run(&tree, &changed, None, &Options::default());
        assert!(matches!(action(&plan, rels[0]), Action::Conflict(..)));
    }

    #[test]
    fn a_merged_file_merges_again_where_the_recorded_version_can_be_read() {
        let rel = config::load::CONFIG_REL;
        let second = source(&[(rel, &[S2, S1])], &[("config", &[rel], None)]);
        let third = source(&[(rel, &[S3, S2, S1])], &[("config", &[rel], None)]);
        let merged_once = |format: &str| {
            let tree = Tree::new(format);
            tree.commit(&[(rel, S1)]);
            write(&tree.root, rel, WRITTEN);
            let plan = run(&tree, &second, None, &Options::default());
            apply(&tree.root, &second, &plan).unwrap();
            tree.commit(&[]);
            let written = read_record(&tree.root).unwrap().unwrap();
            (tree, written)
        };
        // Passing example: the apply that merged wrote the content of the recorded version to the object store, so the
        // second change of the same comment merges.
        let (tree, written) = merged_once("sha1");
        assert_eq!(git(&tree.root, &["cat-file", "blob", &blob_of(S2)]), S2);
        let plan = run(&tree, &third, Some(&written), &Options::default());
        assert_eq!(*action(&plan, rel), Action::Merge(b"[a]\n# three\nk = 2\n".to_vec()));
        // Failing example: in a clone without that object (another clone, or after `git gc`), the base is the version
        // before, the comment changed twice, and the file is a conflict that writes nothing.
        let other = Tree::new("sha1");
        other.commit(&[(rel, S1)]);
        other.commit(&[(rel, MERGED)]);
        let plan = run(&other, &third, Some(&written), &Options::default());
        assert!(matches!(action(&plan, rel), Action::Conflict(..)));
        apply(&other.root, &third, &plan).unwrap();
        assert_eq!(fs::read(other.root.join(rel)).unwrap(), MERGED);
        // In a SHA-256 clone, the object is not written: it could not be found by the name in the record.
        let (tree, _) = merged_once("sha256");
        let objects = git(&tree.root, &["cat-file", "--batch-all-objects", "--batch"]);
        let holds = |text: &[u8]| objects.windows(text.len()).any(|found| found == text);
        assert!(holds(MERGED) && !holds(S2));
    }

    #[test]
    fn edited_binary_files_are_reported_and_never_merged() {
        // Failing example: git merge-file cannot merge a binary file. The handling is "cannot apply", the unit is an error,
        // and the file is not written to the record (so apply does not touch it).
        let old: &[u8] = b"a\0b\n";
        let new: &[u8] = b"a\0B\n";
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", old), ("extra.md", b"extra\n")]);
        write(&tree.root, "doc.md", b"a\0b\nown\n");
        let template = source_of(&[("doc.md", &[new, old]), ("extra.md", &[b"extra\n"])]);
        let plan = run(&tree, &template, None, &Options::default());
        assert!(
            matches!(action(&plan, "doc.md"), Action::Unmergeable(_)),
            "{:?}",
            action(&plan, "doc.md")
        );
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error);
        assert!(plan.record.blob("doc.md").is_none() && plan.record.applied.is_empty());
        // Passing example: the same edit in a text file merges cleanly.
        let text = Tree::new("sha1");
        text.commit(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        write(&text.root, "doc.md", b"a\nb\nc\nd\ne\nown\n");
        let plan = run(&text, &docs(), None, &Options::default());
        assert!(matches!(action(&plan, "doc.md"), Action::Merge(_)));
    }

    #[test]
    fn edited_files_without_a_base_are_skipped() {
        let tree = Tree::new("sha1");
        // Failing example: it matches no version, and there is no base in the history or the record.
        tree.commit(&[("doc.md", b"own\n")]);
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::NoBase);
        assert_eq!(*action(&plan, "extra.md"), Action::Place);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error);
        // Passing example: if the object of the version in the record exists in the derived repository (even if it is
        // not in the HEAD history), it is applied with that as the base.
        write(&tree.root, "base.md", V1);
        git(&tree.root, &["hash-object", "-w", "base.md"]);
        fs::remove_file(tree.root.join("base.md")).unwrap();
        write(&tree.root, "doc.md", b"a\nb\nc\nd\nE\n");
        let plan = run(&tree, &docs(), Some(&record(&[("doc.md", V1)])), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Merge(b"a\nB\nc\nd\nE\n".to_vec()));
    }

    #[test]
    fn taken_changes_are_not_merged_again() {
        // Passing example: if the version in the record is the same as the current version (the template has not
        // changed since it was last applied), it is already taken in. Even if the git of the derived repository does
        // not have the content of the current version (a clone where only the merge result was committed), the merge is
        // not applied again.
        let merged = Tree::new("sha1");
        merged.commit(&[("doc.md", b"a\nB\nc\nd\nE\n"), ("extra.md", b"extra\n")]);
        let plan = run(&merged, &docs(), Some(&record(&[("doc.md", V2)])), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Pass);
        // Failing example: in the same clone with no record, there is no base.
        let plan = run(&merged, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::NoBase);
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V2), ("extra.md", b"extra\n")]);
        write(&tree.root, "doc.md", b"a\nB\nc\nd\nE\n");
        // Passing example: even with no record, if the history of the derived repository has the current version, it is
        // already taken in.
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
        // Failing example: if the version in the record is old, it is not read as already taken in and is applied (the
        // base is V2 in the history, and the result is the same as the local file).
        let plan = run(&tree, &docs(), Some(&record(&[("doc.md", V1)])), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
        let fresh = Tree::new("sha1");
        fresh.commit(&[("doc.md", V1)]);
        write(&fresh.root, "doc.md", b"a\nb\nc\nd\nE\n");
        let plan = run(&fresh, &docs(), Some(&record(&[("doc.md", V1)])), &Options::default());
        assert!(matches!(action(&plan, "doc.md"), Action::Merge(_)));
    }

    #[test]
    fn sha256_trees_find_the_base_by_content() {
        let tree = Tree::new("sha256");
        tree.commit(&[("doc.md", V1), ("extra.md", b"extra\n")]);
        write(&tree.root, "doc.md", b"a\nb\nc\nd\nE\n");
        // Passing example: even in a SHA-256 clone, the SHA-1 name is recomputed from the content of the blob in the
        // history, and the base is found.
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Merge(b"a\nB\nc\nd\nE\n".to_vec()));
        // Failing example: if there is no history, there is no base.
        let bare = Tree::new("sha256");
        write(&bare.root, "doc.md", b"a\nb\nc\nd\nE\n");
        let plan = run(&bare, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::NoBase);
    }

    #[test]
    fn overwrite_backs_up_and_refuses_to_clobber_a_backup() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"own\n"), ("extra.md", b"extra\n")]);
        let opts = Options {
            overwrite: vec!["docs".to_string()],
            ..Options::default()
        };
        // Passing example: an edited file is saved and overwritten. A file the same as the current version is left
        // alone.
        let plan = run(&tree, &docs(), None, &opts);
        assert_eq!(*action(&plan, "doc.md"), Action::Overwrite);
        assert_eq!(*action(&plan, "extra.md"), Action::Same);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Apply);
        // Failing example: if a save of the same day already exists, it is skipped without writing, so that the
        // previous save is not overwritten.
        write(&tree.root, &format!("{BACKUPS}/doc.md"), b"earlier\n");
        let plan = run(&tree, &docs(), None, &opts);
        assert!(matches!(action(&plan, "doc.md"), Action::Unmergeable(why) if why.contains("退避先")));
        // Passing example: a save of the same day with the same content as the file was left by a run that stopped
        // between the save and the write, so the run goes on and writes it again.
        write(&tree.root, &format!("{BACKUPS}/doc.md"), b"own\n");
        let plan = run(&tree, &docs(), None, &opts);
        assert_eq!(*action(&plan, "doc.md"), Action::Overwrite);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Apply);
        // Failing example: a symlink in the place of the save is not read as the save, even when what it points to has
        // the same content.
        fs::remove_file(tree.root.join(BACKUPS).join("doc.md")).unwrap();
        write(&tree.root, "elsewhere.md", b"own\n");
        std::os::unix::fs::symlink(tree.root.join("elsewhere.md"), tree.root.join(BACKUPS).join("doc.md")).unwrap();
        let plan = run(&tree, &docs(), None, &opts);
        assert!(matches!(action(&plan, "doc.md"), Action::Unmergeable(why) if why.contains("退避先")));
    }

    #[test]
    fn irregular_files_are_not_touched() {
        let tree = Tree::new("sha1");
        write(&tree.root, "target.md", V2);
        std::os::unix::fs::symlink("target.md", tree.root.join("doc.md")).unwrap();
        // Failing example: a symlink is not applied (even if its content is the same as the current version).
        let plan = run(&tree, &docs(), None, &Options::default());
        assert!(matches!(action(&plan, "doc.md"), Action::Unmergeable(why) if why == "通常のファイルでない"));
        // Passing example: a regular file is the same and passes.
        fs::remove_file(tree.root.join("doc.md")).unwrap();
        write(&tree.root, "doc.md", V2);
        let plan = run(&tree, &docs(), None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Same);
    }

    #[test]
    fn switching_the_language_replaces_untouched_seeds_only() {
        // A clone whose language setting was changed from ja to en.
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", V2), ("extra.md", b"extra\n")]);
        let en = translated(docs(), Lang::En, &[("doc.md", &[E2, E1])]);
        // Passing example: in a clone with a record, a seed nobody edited (still the version in the record) is only out
        // of date and is overwritten with the current version in en. A seed with no translation (extra.md) stays as the
        // original and passes.
        let ja_record = record(&[("doc.md", V2), ("extra.md", b"extra\n")]);
        let plan = run(&tree, &en, Some(&ja_record), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Stale);
        assert_eq!(*action(&plan, "extra.md"), Action::Same);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(E2).as_str()));
        // Passing example: even in a clone with no record, a file that is still a past version in ja is only out of date
        // (columns of versions of any language are looked at).
        write(&tree.root, "doc.md", V1);
        let plan = run(&tree, &en, None, &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Stale);
        // Failing example: an edited seed has no base because the version in the record (ja) is not in the column of
        // versions of en, so it is not written, as a file of a changed language. The current bundled version (en) is
        // written out, and it can be recorded with --resolved.
        let edited: &[u8] = b"a\nB\nc\nd\ne\nown\n";
        tree.commit(&[("doc.md", edited)]);
        let plan = run(&tree, &en, Some(&ja_record), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::OtherLanguage(Lang::Ja));
        assert!(action(&plan, "doc.md").is_error() && action(&plan, "doc.md").resolvable());
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        // Pair: if the same clone is applied in ja as it was, the three-way merge applies with the version in the record
        // as the base (as before, when the language was not changed).
        let plan = run(&tree, &docs(), Some(&ja_record), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
        // The reverse direction (en to ja) is the same: the version in the record in en is not in the column of
        // versions of ja. Even if an old version in ja (V2) is in the history of the derived repository, it is not read
        // as already taken in with that as the base.
        tree.commit(&[("doc.md", b"A\nB\nC\nD\nE\nown\n")]);
        let en_record = record(&[("doc.md", E2), ("extra.md", b"extra\n")]);
        let ja = with_rows(docs(), Lang::En, &[("doc.md", &[E2, E1])]);
        let plan = run(&tree, &ja, Some(&en_record), &Options::default());
        assert_eq!(*action(&plan, "doc.md"), Action::OtherLanguage(Lang::En));
        // Pair: if the ledger has no column of versions of en (if the version in the record is not a version in any
        // language), it is not read as a file of a changed language.
        let plan = run(&tree, &docs(), Some(&en_record), &Options::default());
        assert_ne!(*action(&plan, "doc.md"), Action::OtherLanguage(Lang::En));
    }

    #[test]
    fn merges_that_break_a_toml_file_are_not_written() {
        // The derived repository wrote [language] at the top, and the template added the same
        // table at the end. It applies cleanly line by line, but the same table appears twice and it cannot be read as
        // TOML.
        let tree = Tree::new("sha1");
        let rel = "conf.toml";
        let base: &[u8] = b"# head\n\n[a]\nx = 1\n\n# middle\n# middle\n# middle\n\n[b]\ny = 2\n";
        let theirs: &[u8] =
            b"# head\n\n[a]\nx = 1\n\n# middle\n# middle\n# middle\n\n[b]\ny = 2\n\n[language]\nrepository = \"ja\"\n";
        let ours: &[u8] =
            b"# head\n\n[language]\nrepository = \"ja\"\n\n[a]\nx = 1\n\n# middle\n# middle\n# middle\n\n[b]\ny = 2\n";
        tree.commit(&[(rel, base)]);
        write(&tree.root, rel, ours);
        let source = source(&[(rel, &[theirs, base])], &[("conf", &[rel], None)]);
        let plan = run(&tree, &source, Some(&record(&[(rel, base)])), &Options::default());
        assert!(
            matches!(action(&plan, rel), Action::Broken(merged) if merged.ends_with(b"[language]\nrepository = \"ja\"\n")),
            "{:?}",
            action(&plan, rel)
        );
        assert!(action(&plan, rel).is_error() && action(&plan, rel).resolvable());
        // Pair of the passing example: if the derived repository only added a different table, it applies cleanly and
        // is written.
        let fine: &[u8] = b"# head\n\n[own]\nz = 3\n\n[a]\nx = 1\n\n# middle\n# middle\n# middle\n\n[b]\ny = 2\n";
        write(&tree.root, rel, fine);
        let plan = run(&tree, &source, Some(&record(&[(rel, base)])), &Options::default());
        assert!(
            matches!(action(&plan, rel), Action::Merge(_)),
            "{:?}",
            action(&plan, rel)
        );
    }

    /// The options of `init` that give one choice for one file.
    fn choosing(rel: &str, choice: Choice) -> Options {
        Options {
            choices: BTreeMap::from([(rel.to_string(), choice)]),
            date: "2000-01-01".to_string(),
            ..Options::default()
        }
    }

    #[test]
    fn a_choice_for_a_file_with_no_base_overwrites_or_skips_and_leaves_other_files_alone() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"own\n")]);
        // Passing example: "overwrite" keeps the original next to the file and counts as a write, and the record gets the
        // bundled blob (the same as the overwrite flag).
        let plan = run(&tree, &docs(), None, &choosing("doc.md", Choice::Overwrite));
        assert_eq!(*action(&plan, "doc.md"), Action::ReplaceKeep("doc.md.orig".to_string()));
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Apply);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        assert!(!plan.has_errors());
        // Failing example: "skip" is the same as no choice, so the unit stays an error and the record gets nothing for it.
        let plan = run(&tree, &docs(), None, &choosing("doc.md", Choice::Skip));
        assert_eq!(*action(&plan, "doc.md"), Action::NoBase);
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error);
        assert_eq!(plan.record.blob("doc.md"), None);
        // Failing example: a choice for a file that has a base (or none is needed) changes nothing.
        let plan = run(&tree, &docs(), None, &choosing("extra.md", Choice::Overwrite));
        assert_eq!(*action(&plan, "extra.md"), Action::Place);
        assert_eq!(*action(&plan, "doc.md"), Action::NoBase);
    }

    #[test]
    fn the_kept_name_never_overwrites_an_earlier_copy() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"own\n")]);
        let kept = |plan: &Plan| action(plan, "doc.md").kept_as().map(str::to_string);
        // Passing example: with no earlier copy, the name is `<name>.orig`.
        let first = run(&tree, &docs(), None, &choosing("doc.md", Choice::Overwrite));
        assert_eq!(kept(&first).as_deref(), Some("doc.md.orig"));
        // Failing examples: with `.orig`, the dated name; with that too, the dated name with a number. A dangling symlink
        // counts as existing.
        write(&tree.root, "doc.md.orig", b"earlier\n");
        let second = run(&tree, &docs(), None, &choosing("doc.md", Choice::Overwrite));
        assert_eq!(kept(&second).as_deref(), Some("doc.md.2000-01-01.orig"));
        std::os::unix::fs::symlink("nowhere", tree.root.join("doc.md.2000-01-01.orig")).unwrap();
        let third = run(&tree, &docs(), None, &choosing("doc.md", Choice::Overwrite));
        assert_eq!(kept(&third).as_deref(), Some("doc.md.2000-01-01-2.orig"));
    }

    #[test]
    fn a_merge_choice_applies_cleanly_for_distant_additions_and_conflicts_for_the_same_place() {
        let tree = Tree::new("sha1");
        // Passing example: the local file added a line at the end, and the template added one after the first line, so
        // both are kept (an empty base would conflict), and the original is kept next to the file.
        tree.commit(&[("doc.md", b"a\nc\nd\ne\nmine\n")]);
        let plan = run(&tree, &docs(), None, &choosing("doc.md", Choice::Merge));
        assert_eq!(
            *action(&plan, "doc.md"),
            Action::MergeKeep(b"a\nB\nc\nd\ne\nmine\n".to_vec(), "doc.md.orig".to_string())
        );
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Apply);
        assert_eq!(plan.record.blob("doc.md"), Some(blob_of(V2).as_str()));
        // Failing example: both added a different line in the same place, so the file is not changed, and the unit is an
        // error that records nothing for the file.
        tree.commit(&[("doc.md", b"a\nX\nc\nd\ne\n")]);
        let plan = run(&tree, &docs(), None, &choosing("doc.md", Choice::Merge));
        assert!(matches!(action(&plan, "doc.md"), Action::Conflict(_, 1)));
        assert_eq!(unit(&plan, "docs").outcome(), Outcome::Error);
        assert_eq!(plan.record.blob("doc.md"), None);
        // Passing example: a local file that already holds every bundled line is left as it is, as already taken in.
        tree.commit(&[("doc.md", b"a\nB\nc\nd\ne\nmine\n")]);
        let plan = run(&tree, &docs(), None, &choosing("doc.md", Choice::Merge));
        assert_eq!(*action(&plan, "doc.md"), Action::Taken);
    }

    #[test]
    fn a_merge_choice_that_breaks_a_toml_file_is_not_written() {
        let tree = Tree::new("sha1");
        let source = source(
            &[("cfg.toml", &[b"[t]\nb = 2\nk = 1\nm = 3\n"])],
            &[("cfg", &["cfg.toml"], None)],
        );
        // Failing example: the lines apply cleanly, but the result has the table [t] twice, so it is not a TOML file.
        tree.commit(&[("cfg.toml", b"k = 1\nm = 3\n[t]\na = 1\n")]);
        let plan = run(&tree, &source, None, &choosing("cfg.toml", Choice::Merge));
        assert!(matches!(action(&plan, "cfg.toml"), Action::Broken(_)));
        // Passing example: when the merge is still a TOML file, it is written (with the original kept).
        tree.commit(&[("cfg.toml", b"k = 1\nm = 3\nz = 9\n")]);
        let plan = run(&tree, &source, None, &choosing("cfg.toml", Choice::Merge));
        assert!(
            matches!(action(&plan, "cfg.toml"), Action::MergeKeep(..)),
            "{:?}",
            action(&plan, "cfg.toml")
        );
    }

    #[test]
    fn apply_keeps_the_original_next_to_the_file_before_it_writes() {
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"a\nc\nd\ne\nmine\n")]);
        let source = docs();
        // Passing examples: after an overwrite, the file is the bundled version and the original is next to it; after a
        // merge of the same file, the file is the merged content and the original is next to it. The record is written.
        let plan = run(&tree, &source, None, &choosing("doc.md", Choice::Merge));
        apply(&tree.root, &source, &plan).unwrap();
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), b"a\nB\nc\nd\ne\nmine\n");
        assert_eq!(fs::read(tree.root.join("doc.md.orig")).unwrap(), b"a\nc\nd\ne\nmine\n");
        let record = read_record(&tree.root).unwrap().unwrap();
        let again = run(&tree, &source, Some(&record), &Options::default());
        assert_eq!(
            unit(&again, "docs").outcome(),
            Outcome::Pass,
            "the next run passes: the record says it is taken in"
        );
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"own\n")]);
        let plan = run(&tree, &source, None, &choosing("doc.md", Choice::Overwrite));
        apply(&tree.root, &source, &plan).unwrap();
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), V2);
        assert_eq!(fs::read(tree.root.join("doc.md.orig")).unwrap(), b"own\n");
        let written = read_record(&tree.root).unwrap().unwrap();
        assert_eq!(written.blob("doc.md"), Some(blob_of(V2).as_str()));
        // Failing example: an original that appeared after the plan is never overwritten, and the file is not written.
        let tree = Tree::new("sha1");
        tree.commit(&[("doc.md", b"own\n")]);
        let plan = run(&tree, &source, None, &choosing("doc.md", Choice::Overwrite));
        write(&tree.root, "doc.md.orig", b"made after the plan\n");
        let err = apply(&tree.root, &source, &plan).unwrap_err();
        assert!(
            err.contains("doc.md.orig") && err.contains("前のコピーは上書きしない"),
            "{err}"
        );
        assert_eq!(fs::read(tree.root.join("doc.md")).unwrap(), b"own\n");
        assert_eq!(
            fs::read(tree.root.join("doc.md.orig")).unwrap(),
            b"made after the plan\n"
        );
    }

    /// The old copy is only in the root commit. `log.showRoot=false` would leave it out of the history that is read, and
    /// the edited file would have no base.
    #[test]
    fn a_copy_in_the_root_commit_is_the_base_whether_or_not_the_user_shows_root_diffs() {
        const EDITED: &[u8] = b"a\nb\nc\nd\nE\n";
        for show_root in [None, Some("false")] {
            let tree = Tree::new("sha1");
            tree.commit(&[("doc.md", V1)]);
            tree.commit(&[("doc.md", EDITED)]);
            if let Some(value) = show_root {
                git(&tree.root, &["config", "log.showRoot", value]);
            }
            let plan = run(&tree, &docs(), None, &Options::default());
            // Edited by hand (not only out of date), and merged over the copy of the root commit.
            assert!(
                matches!(action(&plan, "doc.md"), Action::Merge(merged) if merged == b"a\nB\nc\nd\nE\n"),
                "log.showRoot={show_root:?}"
            );
        }
    }
}
