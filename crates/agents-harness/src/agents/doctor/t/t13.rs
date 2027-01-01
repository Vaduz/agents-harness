//! T13: the lag of the harness version.

use crate::agents::doctor::conditions::words::Arg;
use std::path::{Path, PathBuf};

use crate::agents::doctor::common::cell::unknown_text;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::install::{Install, cascade_env_reason, env_remediation, harness_install};
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Form, Per, Reach};
use crate::agents::doctor::conditions::reused_decls::NO_LATEST;
use crate::agents::doctor::row::{NOT_CHECKED, Origin, Row, skipped};
use crate::agents::doctor::words::list;
use crate::data::{self};
use crate::here;
use crate::i18n::Lang;
use crate::pin;
use crate::pyjson::value::Json as J;
use crate::{config, msg, msg_in};

/// The reason a condition shows when there is no pinned version, for the installed and invocation cells: whether it is
/// installed, and whether the name starts it, are not checked (the same sentence as `notCheckedHere`).
fn unpinned_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t13.not_checked_unpinned",
        "固定したバージョンが無い（「設定」が fail）ので、インストールされているかも起動するかも確認していない"
    )
}

/// The reason of the configured cell's version condition when there is no pinned version: there is nothing to compare.
fn unpinned_latest_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t13.cond.unpinned_latest",
        "固定したバージョンが無い（pinned が fail）ので、最新の Release と比較していない"
    )
}

fn hidden_reason(lang: Lang, hidden: &str) -> String {
    msg_in!(
        lang,
        "doctor.t13.cond.hidden",
        "minimum_release_age で隠れている新しい Release {hidden} がある（公開されたばかりである）ので、固定したバージョンが最新とは言えない",
        hidden = hidden
    )
}

fn bin_paths_reason(lang: Lang, why: &str) -> String {
    msg_in!(
        lang,
        "doctor.t13.bin_paths",
        "mise bin-paths を実行できない（{why}）",
        why = why
    )
}

fn none_provided_reason(lang: Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t13.cond.none_provided",
        "返る実行ファイルが無い（上の条件が fail）ので、別のツールに同じ名前の実行ファイルがあるかは確認していない"
    )
}

const UNPINNED: Exc = Exc {
    name: "unpinned",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: unpinned_reason,
};

const NOT_LAUNCHABLE: Exc = Exc {
    name: "not_launchable",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: cascade_env_reason,
};

const BIN_PATHS: Exc = Exc {
    name: "bin_paths",
    outcome: Outcome::NotChecked,
    arg: Arg::Reason,
    reason: bin_paths_reason,
};

static PINNED: Decl = Decl {
    id: "pinned",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t13.cond.pinned",
            "{conf} に {tool} のバージョンが固定されている",
            conf = pin::CONF_D,
            tool = pin::TOOL
        )
    },
    exceptions: &[],
    reach: Reach::Only(Form::Package),
};

static LATEST: Decl = Decl {
    id: "latest",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t13.cond.latest",
            "固定したバージョンが最新の Release である（minimum_release_age で隠れた Release も含めて取得する）"
        )
    },
    exceptions: &[
        Exc {
            name: "unpinned",
            outcome: Outcome::NotChecked,
            arg: Arg::Reason,
            reason: unpinned_latest_reason,
        },
        NO_LATEST,
        Exc {
            name: "hidden",
            outcome: Outcome::NotChecked,
            arg: Arg::Version,
            reason: hidden_reason,
        },
    ],
    reach: Reach::Only(Form::Package),
};

static INSTALLED: Decl = Decl {
    id: "installed",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t13.cond.installed",
            "固定したバージョンがインストールされていて、そのディレクトリに {executable} の実行ファイルがある",
            executable = data::EXECUTABLE
        )
    },
    exceptions: &[UNPINNED],
    reach: Reach::Only(Form::Package),
};

static PROVIDED: Decl = Decl {
    id: "bin_paths.provided",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t13.cond.provided",
            "clone の中の mise bin-paths が、{tool} の {executable} を返す",
            tool = pin::TOOL,
            executable = data::EXECUTABLE
        )
    },
    exceptions: &[UNPINNED, NOT_LAUNCHABLE, BIN_PATHS],
    reach: Reach::Only(Form::Package),
};

static ONLY_PINNED: Decl = Decl {
    id: "bin_paths.only_pinned",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t13.cond.only_pinned",
            "mise bin-paths が返す {executable} は、固定したバージョンのディレクトリのものだけである",
            executable = data::EXECUTABLE
        )
    },
    exceptions: &[
        UNPINNED,
        NOT_LAUNCHABLE,
        BIN_PATHS,
        Exc {
            name: "none_provided",
            outcome: Outcome::NotChecked,
            arg: Arg::Reason,
            reason: none_provided_reason,
        },
    ],
    reach: Reach::Only(Form::Package),
};

/// The declarations of T13, in the order they are shown. All of them are of the clone in the package form: the harness
/// repository is `skipped`.
pub static DECLS: &[&Decl] = &[&PINNED, &LATEST, &INSTALLED, &PROVIDED, &ONLY_PINNED];

/// T13 (a clone in the package form): the pinned version is installed, and the harness called by name launches it. The
/// location has the form of the github backend, and the own bin location of safeguard B is the
/// location itself.
///
/// The configured cell fails if the answer of `mise latest` (which does not answer versions hidden by
/// minimum_release_age) is newer than the pin. When the pin looks like the latest, `mise latest` is launched once more
/// without the narrowing (`pin::mise::latest_including_hidden`), and if a new hidden Release exists, the cell is not checked
/// (previously, while it was hidden, the old pin was treated as the latest and passed; →
/// docs/decisions/doctor.md#t13-は-minimum_release_age-で隠れたバージョンを別に問い合わせる). The text
/// of mise's warning is not read (if the text changed with the version of mise, it would silently go back to pass).
/// mise is launched twice, so the elapsed time of this item includes up to twice `pin::mise::LATEST_TIMEOUT` seconds.
///
/// The conditions, by cell. Configured: a version is pinned (`pinned`, which fails when it is not), and the pin is the latest Release
/// (`latest`: fail when older, not checked when the Release cannot be asked or a newer one is hidden, and not checked with a reason when
/// there is no pin). Installed: the pinned version is installed and its location has the executable (`installed`). Invocation: `mise
/// bin-paths` returns the executable (`bin_paths.provided`) and returns only the one in the pinned location
/// (`bin_paths.only_pinned`). A condition that a row stops before is not checked, with the reason (no pin, a pin that cannot be launched,
/// `mise bin-paths` that cannot be asked). All of them are of the clone in the package form.
///
/// The stages: build the evidence (`base_evidence`), return at once if no version is pinned (`not_pinned_row`), decide
/// the configured cell (`configured_cell`, and `hidden_cell` when the pin looks like the latest), return if the pinned
/// version cannot be launched (`not_launchable_row`), ask which executables the name resolves to
/// (`providers_evidence`), and judge the invocation cell (`other_providers`, `invocation_note`). The cells that depend on the network (the latest Release cannot be
/// fetched, a newer Release is hidden) and on mise (`mise bin-paths` fails) are not checked, and a note goes to the
/// remediation. They are not made `missing`, so that the exit code does not change with the machine or the time.
fn check_t13_package() -> Vec<Row> {
    let origin = here!("check_t13_package");
    let root = root();
    let install = harness_install();
    let mut draft = Draft::of(Conds::new(DECLS), base_evidence());
    if install.version.is_empty() {
        return vec![not_pinned_row(install, draft.evidence, origin)];
    }
    draft
        .evidence
        .set("pinned", install.version.as_str())
        .set("place", install.place.as_ref().map(|place| place.display().to_string()));
    let latest = pin::mise::latest(root);
    draft.evidence.set("latest", latest_text(&latest));
    draft.conds.put(&PINNED, "", Outcome::Pass, "");
    configured_cell(&mut draft, &latest, &install.version, || {
        pin::mise::latest_including_hidden(root)
    });
    let Some(place) = install.place.as_ref().filter(|_| install.problems.is_empty()) else {
        return vec![not_launchable_row(draft, install, origin)];
    };
    draft.conds.put(&INSTALLED, "", Outcome::Pass, "");
    draft
        .evidence
        .set("installed", installed_text(&pin::exe::place_version(place)));
    let found = match providers_evidence(root, &mut draft.evidence) {
        Ok(found) => found,
        Err(why) => {
            draft.put_not_checked(&PROVIDED, "", "bin_paths", &why);
            draft.conds.put_exc(&ONLY_PINNED, "", "bin_paths", &why);
            let remediation = crate::agents::doctor::words::notes(&draft.notes);
            return vec![draft.row("T13", origin).remediation(remediation)];
        }
    };
    let others = put_providers(&mut draft.conds, &found, place);
    if found.is_empty() || !others.is_empty() {
        draft.notes.push(invocation_note(&others, &install.version));
    }
    let remediation = crate::agents::doctor::words::notes(&draft.notes);
    vec![draft.row("T13", origin).remediation(remediation)]
}

/// The evidence that every row of T13 has: the form of the clone, the conf.d directory and the tool name.
fn base_evidence() -> J {
    let mut evidence = J::obj();
    evidence
        .set("tree", "package")
        .set("conf", pin::CONF_D)
        .set("tool", pin::TOOL);
    evidence
}

/// The row for a clone with no pinned version: only the configured cell fails, the other two cells are not checked (a
/// cascade, with the reason in `notCheckedHere`), and the reason it cannot be launched is the evidence and the remediation.
fn not_pinned_row(install: &Install, evidence: J, origin: Origin) -> Row {
    let mut draft = Draft::of(Conds::new(DECLS), evidence);
    draft.evidence.set("problems", install.problems.clone());
    draft.conds.put(
        &PINNED,
        "",
        Outcome::Fail,
        crate::agents::doctor::words::notes(&install.problems),
    );
    draft.conds.put_exc(&LATEST, "", "unpinned", "");
    draft.put_not_checked(&INSTALLED, "", "unpinned", "");
    draft.put_not_checked(&PROVIDED, "", "unpinned", "");
    draft.conds.put_exc(&ONLY_PINNED, "", "unpinned", "");
    draft.row("T13", origin).remediation(env_remediation(&install.problems))
}

/// The text of the answer of `mise latest` in evidence: the version, or the reason it could not be found.
///
/// The text for a latest version that is not known; `why` is what `mise latest` answered.
fn latest_unknown(why: &str) -> String {
    msg!("doctor.t13.latest_unknown", "分からない（{why}）", why = why)
}

/// The text of the answer of `mise latest` in evidence: the version, or the reason it is not known.
fn latest_text(latest: &Result<String, String>) -> String {
    match latest {
        Ok(version) => version.clone(),
        Err(why) => latest_unknown(why),
    }
}

/// The configured cell: whether the pin is the latest Release. When the latest Release cannot be asked, the cell is not
/// checked (the reason is in `notCheckedHere`; there is no remediation, because the observation depends on the network). `hidden` asks for the latest version including the
/// ones hidden by minimum_release_age, and is called only when the pin looks like the latest (so mise is launched
/// once more only then). The evidence and the remediation of each outcome are written to `draft`.
fn configured_cell(
    draft: &mut Draft,
    latest: &Result<String, String>,
    pinned: &str,
    hidden: impl FnOnce() -> Result<String, String>,
) {
    match latest {
        Err(why) => {
            draft.put_not_checked(&LATEST, "", "no_latest", why);
        }
        Ok(version) if pin::version::newer(version, pinned) => {
            draft.notes.push(msg!(
                "doctor.t13.behind",
                "最新の Release {version} より古い（固定は {pinned}）。push の形では harness sync --to でバージョンアップする（[harness] auto_update が有効なら、次のセッションの開始時にバージョンアップされる）。PR の形では Organizer がバージョンアップの PR を出して merge する",
                version = version,
                pinned = pinned
            ));
            draft.conds.put(
                &LATEST,
                "",
                Outcome::Fail,
                msg!(
                    "doctor.t13.cond.behind",
                    "最新の Release は {version}（固定 {pinned}）",
                    version = version,
                    pinned = pinned
                ),
            );
        }
        Ok(_) => hidden_cell(draft, hidden(), pinned),
    }
}

/// The configured cell when the pin looks like the latest, from the answer that includes the hidden versions: a newer
/// hidden Release leaves it not checked (with a note), and a pass otherwise.
fn hidden_cell(draft: &mut Draft, hidden: Result<String, String>, pinned: &str) {
    match hidden {
        Ok(hidden) if pin::version::newer(&hidden, pinned) => {
            draft.evidence.set("latestIncludingHidden", hidden.as_str());
            draft.evidence.entry(NOT_CHECKED).set(
                "configured",
                msg!(
                    "doctor.t13.hidden",
                    "minimum_release_age で隠れている新しい Release {hidden} がある（公開されたばかりである）ので、固定 {pinned} が最新とは言えない",
                    hidden = hidden,
                    pinned = pinned
                ),
            );
            draft.notes.push(msg!(
                "doctor.t13.hidden_next",
                "時間が経てば自動でバージョンアップされる。すぐにするには harness sync --to {hidden} を実行する",
                hidden = hidden
            ));
            draft.conds.put_exc(&LATEST, "", "hidden", &hidden);
        }
        Ok(hidden) => {
            draft.evidence.set("latestIncludingHidden", hidden);
            draft.conds.put(&LATEST, "", Outcome::Pass, "");
        }
        // When it cannot be determined whether a hidden version exists, the verdict uses the latest visible
        // version, as before.
        Err(why) => {
            draft.evidence.set("latestIncludingHidden", latest_unknown(&why));
            draft.conds.put(&LATEST, "", Outcome::Pass, "");
        }
    }
}

/// The row for a pin that cannot be launched (no location, or the location has problems): the installed cell fails, and
/// the invocation cell is not checked (a cascade, with the reason in `notCheckedHere`).
fn not_launchable_row(mut draft: Draft, install: &Install, origin: Origin) -> Row {
    draft.evidence.set("problems", install.problems.clone());
    draft.notes.push(env_remediation(&install.problems));
    draft.conds.put(
        &INSTALLED,
        "",
        Outcome::Fail,
        crate::agents::doctor::words::notes(&install.problems),
    );
    draft.put_not_checked(&PROVIDED, "", "not_launchable", "");
    draft.conds.put_exc(&ONLY_PINNED, "", "not_launchable", "");
    let remediation = crate::agents::doctor::words::notes(&draft.notes);
    draft.row("T13", origin).remediation(remediation)
}

/// The text of the installed version in evidence. An empty version (the location has no version file) is shown as "不明" (not known).
fn installed_text(have: &str) -> String {
    if have.is_empty() {
        unknown_text()
    } else {
        have.to_string()
    }
}

/// Asks `mise bin-paths` for the executables the name resolves to, and writes them to evidence (`providers`). If it
/// cannot be asked, the result is `Err` with the reason.
fn providers_evidence(root: &Path, evidence: &mut J) -> Result<Vec<PathBuf>, String> {
    let (found, why) = match pin::mise::providers(root) {
        Ok(found) => (found, None),
        Err(why) => (Vec::new(), Some(why)),
    };
    evidence.set(
        "providers",
        found.iter().map(|path| path.display().to_string()).collect::<Vec<_>>(),
    );
    match why {
        Some(why) => Err(why),
        None => Ok(found),
    }
}

/// Puts the conditions of the invocation cell from the executables `mise bin-paths` returned, and returns the providers whose
/// location is not the pinned one. With none returned the first condition fails and the second is not checked (there is nothing
/// to compare); otherwise the second fails when another tool provides the executable too.
fn put_providers<'a>(conds: &mut Conds, found: &'a [PathBuf], place: &Path) -> Vec<&'a PathBuf> {
    let others = other_providers(found, place);
    if found.is_empty() {
        conds.put(&PROVIDED, "", Outcome::Fail, "");
        conds.put_exc(&ONLY_PINNED, "", "none_provided", "");
    } else {
        conds.put(&PROVIDED, "", Outcome::Pass, "");
        let listed: Vec<String> = others.iter().map(|path| path.display().to_string()).collect();
        let outcome = if others.is_empty() {
            Outcome::Pass
        } else {
            Outcome::Fail
        };
        conds.put(&ONLY_PINNED, "", outcome, list(&listed));
    }
    others
}

/// The providers of the executable whose location is not the pinned location (after resolving symlinks).
fn other_providers<'a>(found: &'a [PathBuf], place: &Path) -> Vec<&'a PathBuf> {
    let resolve = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let own = resolve(place);
    found.iter().filter(|path| resolve(path) != own).collect()
}

/// The remediation when the name does not launch the pinned version: no provider at all (`others` is empty), or
/// another tool that has an executable of the same name.
fn invocation_note(others: &[&PathBuf], pinned: &str) -> String {
    if others.is_empty() {
        msg!(
            "doctor.t13.not_provided",
            "clone の中の mise bin-paths に {tool} の {executable} が無い。doctor は原因を区別できない（mise が conf.d を読んでいないか、インストールした内容が欠けている）。C31 が mise の読み込みで fail なら、C31 の次にすることに従う。C31 が pass なら、{prefix}mise install --force {spec} でインストールし直す",
            prefix = pin::mise::ask_host_prefix(pin::mise::in_cloud_session()),
            tool = pin::TOOL,
            executable = data::EXECUTABLE,
            spec = pin::mise::spec(pinned)
        )
    } else {
        let listed: Vec<String> = others.iter().map(|path| path.display().to_string()).collect();
        msg!(
            "doctor.t13.other_providers",
            "{tool} のほかに、{executable} という実行ファイルを持つツールがある（{paths}）。名前で実行する {executable} がそちらになることがあるので、そのツールを mise の設定から削除する",
            executable = data::EXECUTABLE,
            tool = pin::TOOL,
            paths = list(&listed)
        )
    }
}

/// T13: the lag of the harness version (only in a clone in the package form). The harness repository (the mark:
/// `[package] name` in crates/agents-harness/Cargo.toml is the harness) is the source of delivery and does not pin the
/// version, so it is `skipped`. `executable` in evidence is the executable that ran doctor.
pub fn check_t13() -> Vec<Row> {
    if !is_harness() {
        return check_t13_package();
    }
    let exe = pin::exe::current_exe().map_or_default(|path| path.display().to_string());
    let mut tree = J::obj();
    tree.set("executable", exe)
        .set("tree", "harness")
        .set("marker", config::repo_root::HARNESS_MARKER)
        .set("markerDeclaresHarness", true);
    vec![skipped(
        "T13",
        &msg!(
            "doctor.t13.harness",
            "ハーネスのリポジトリ（{marker} の [package] name が {name}）。バージョンの固定は派生リポジトリにだけある",
            marker = config::repo_root::HARNESS_MARKER,
            name = config::repo_root::HARNESS_DIST
        ),
        Some(tree),
        here!("check_t13"),
    )]
}

#[cfg(test)]
mod tests {
    use super::{
        DECLS, PINNED, configured_cell, hidden_cell, installed_text, invocation_note, latest_text, not_launchable_row,
        not_pinned_row, other_providers, put_providers,
    };
    use crate::agents::doctor::common::draft::Draft;
    use crate::agents::doctor::common::install::Install;
    use crate::agents::doctor::conditions::conds::{Conds, Outcome};
    use crate::agents::doctor::row::{FAIL, NOT_CHECKED, PASS, UNCHECKED, Verdict};
    use crate::here;
    use crate::pyjson::value::Json as J;
    use std::path::PathBuf;

    fn ok(version: &str) -> Result<String, String> {
        Ok(version.to_string())
    }

    fn err(why: &str) -> Result<String, String> {
        Err(why.to_string())
    }

    /// The conditions of a pinned version, as `check_t13_package` starts them.
    fn pinned() -> Draft {
        let mut draft = Draft::new(DECLS);
        draft.conds.put(&PINNED, "", Outcome::Pass, "");
        draft
    }

    fn configured(conds: &Conds) -> Verdict {
        conds.verdict("configured")
    }

    #[test]
    fn a_pin_older_than_the_latest_fails_without_asking_for_hidden_versions() {
        let mut draft = pinned();
        configured_cell(&mut draft, &ok("2.0.0"), "1.0.0", || {
            panic!("the hidden versions are asked only when the pin looks like the latest")
        });
        assert_eq!(configured(&draft.conds), FAIL);
        assert!(draft.conds.has("configured", Outcome::Fail));
        assert_eq!(draft.notes.len(), 1);
        assert!(draft.evidence.get(NOT_CHECKED).is_none());
    }

    #[test]
    fn an_unreachable_latest_is_not_checked_with_a_reason_and_no_note_and_one_equal_to_the_pin_passes() {
        let mut draft = pinned();
        configured_cell(&mut draft, &err("timeout"), "1.0.0", || panic!("not asked"));
        assert_eq!(configured(&draft.conds), UNCHECKED);
        assert!(
            draft
                .evidence
                .get(NOT_CHECKED)
                .and_then(|part| part.get("configured"))
                .is_some()
        );
        // No note: the reason is in `notCheckedHere`, and the cell is never `missing` (it depends on the network).
        assert!(draft.notes.is_empty());
        let mut equal = pinned();
        configured_cell(&mut equal, &ok("1.0.0"), "1.0.0", || ok("1.0.0"));
        assert_eq!(configured(&equal.conds), PASS);
        assert_eq!(
            equal.evidence.get("latestIncludingHidden").and_then(J::as_str),
            Some("1.0.0")
        );
    }

    #[test]
    fn a_newer_hidden_release_leaves_the_cell_unchecked_and_an_older_or_unreachable_one_passes() {
        let mut newer = pinned();
        hidden_cell(&mut newer, ok("1.1.0"), "1.0.0");
        assert_eq!(configured(&newer.conds), UNCHECKED);
        assert_eq!(
            newer.evidence.get("latestIncludingHidden").and_then(J::as_str),
            Some("1.1.0")
        );
        assert!(
            newer
                .evidence
                .get(NOT_CHECKED)
                .and_then(|part| part.get("configured"))
                .is_some()
        );
        assert_eq!(newer.notes.len(), 1);
        let mut draft = pinned();
        hidden_cell(&mut draft, ok("1.0.0"), "1.0.0");
        assert_eq!(configured(&draft.conds), PASS);
        draft.conds = pinned().conds;
        hidden_cell(&mut draft, err("timeout"), "1.0.0");
        assert_eq!(configured(&draft.conds), PASS);
        assert!(draft.notes.is_empty());
        assert!(draft.evidence.get(NOT_CHECKED).is_none());
    }

    #[test]
    fn the_texts_of_evidence_show_the_value_or_the_reason_it_could_not_be_found() {
        assert_eq!(latest_text(&ok("1.2.3")), "1.2.3");
        assert!(latest_text(&err("timeout")).contains("timeout"));
        assert_eq!(installed_text("1.2.3"), "1.2.3");
        assert!(!installed_text("").is_empty());
    }

    #[test]
    fn providers_other_than_the_pinned_place_are_found() {
        let place = PathBuf::from("/nonexistent/t13/own");
        let own = vec![PathBuf::from("/nonexistent/t13/own")];
        assert!(other_providers(&own, &place).is_empty());
        assert!(other_providers(&[], &place).is_empty());
        let mixed = vec![
            PathBuf::from("/nonexistent/t13/own"),
            PathBuf::from("/nonexistent/t13/other"),
        ];
        let others = other_providers(&mixed, &place);
        assert_eq!(others, vec![&PathBuf::from("/nonexistent/t13/other")]);
    }

    #[test]
    fn the_invocation_note_names_the_other_providers_only_when_there_are_some() {
        let other = PathBuf::from("/nonexistent/t13/other");
        assert!(invocation_note(&[&other], "v1.2.3").contains("/nonexistent/t13/other"));
        assert!(!invocation_note(&[], "v1.2.3").contains("/nonexistent/t13/other"));
        assert_ne!(invocation_note(&[], "v1.2.3"), invocation_note(&[&other], "v1.2.3"));
        // No provider at all is told a change (reinstall the pinned version), not to check mise. Failing example: the old advice.
        let none = invocation_note(&[], "v1.2.3");
        assert!(
            none.contains("mise install --force") && none.contains("@v1.2.3"),
            "{none}"
        );
        assert!(!none.contains("確認する"), "{none}");
    }

    // A clone with no pin fails only the configured cell and leaves the other two unchecked with a reason each (falsifying:
    // a cell without a reason fails T03; passing: both reasons are under `notCheckedHere`). A pin that cannot be launched
    // fails the installed cell and leaves the invocation cell unchecked, with the reason and the remediation.
    #[test]
    fn a_missing_pin_and_an_unlaunchable_pin_leave_the_later_cells_unchecked_with_a_reason() {
        let install = Install {
            version: String::new(),
            place: None,
            problems: vec!["conf.d が無い".to_string()],
        };
        let row = not_pinned_row(&install, J::obj(), here!("test"));
        assert_eq!(
            (row.configured, row.installed, row.invocation),
            (FAIL, UNCHECKED, UNCHECKED)
        );
        assert!(!row.remediation.is_empty());
        let reasons = row.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("installed").is_some() && reasons.get("invocation").is_some());

        let row = not_launchable_row(pinned(), &install, here!("test"));
        assert_eq!((row.configured, row.installed, row.invocation), (PASS, FAIL, UNCHECKED));
        assert!(!row.remediation.is_empty());
        let reasons = row.evidence.get(NOT_CHECKED).expect("reason");
        assert!(reasons.get("invocation").is_some() && reasons.get("installed").is_none());
    }

    fn outcomes(conds: &Conds, cell: &str) -> Vec<(String, Outcome)> {
        conds
            .clone()
            .into_vec()
            .into_iter()
            .filter(|condition| condition.cell == cell)
            .map(|condition| (condition.id, condition.outcome))
            .collect()
    }

    fn reason_of(conds: &Conds, id: &str) -> String {
        conds
            .clone()
            .into_vec()
            .into_iter()
            .find(|condition| condition.id == id)
            .map(|condition| condition.reason)
            .expect(id)
    }

    // The version condition of the configured cell has one result for each way the answer can come: older is fail (the reason
    // names the newest Release and the pin), a newer hidden Release or an unreachable Release is not checked (the reason names
    // the version or the answer), and equal passes. Failing example: each of the first three; passing example: the last.
    #[test]
    fn the_version_condition_has_one_result_for_each_way_the_answer_comes() {
        let mut behind = pinned();
        configured_cell(&mut behind, &ok("2.0.0"), "1.0.0", || err("not asked"));
        assert_eq!(
            outcomes(&behind.conds, "configured"),
            [
                ("pinned".to_string(), Outcome::Pass),
                ("latest".to_string(), Outcome::Fail)
            ]
        );
        let reason = reason_of(&behind.conds, "latest");
        assert!(reason.contains("2.0.0") && reason.contains("1.0.0"), "{reason}");
        let mut hidden = pinned();
        configured_cell(&mut hidden, &ok("1.0.0"), "1.0.0", || ok("1.1.0"));
        assert_eq!(
            outcomes(&hidden.conds, "configured")[1],
            ("latest".to_string(), Outcome::NotChecked)
        );
        assert!(reason_of(&hidden.conds, "latest").contains("1.1.0"));
        let mut offline = pinned();
        configured_cell(&mut offline, &err("timeout"), "1.0.0", || err("not asked"));
        assert_eq!(
            outcomes(&offline.conds, "configured")[1],
            ("latest".to_string(), Outcome::NotChecked)
        );
        assert!(reason_of(&offline.conds, "latest").contains("timeout"));
        let mut equal = pinned();
        configured_cell(&mut equal, &ok("1.0.0"), "1.0.0", || ok("1.0.0"));
        assert_eq!(
            outcomes(&equal.conds, "configured")[1],
            ("latest".to_string(), Outcome::Pass)
        );
        assert!(reason_of(&equal.conds, "latest").is_empty());
    }

    // The two conditions of the invocation cell: with no executable returned the first fails and the second is not checked (a
    // cascade, with its reason), with only the pinned one both pass, and with another tool's executable too the second fails and
    // names it. Failing example: the first two; passing example: the pinned one alone.
    #[test]
    fn the_conditions_of_the_invocation_cell_follow_the_executables_returned() {
        let place = PathBuf::from("/nonexistent/t13/own");
        let other = PathBuf::from("/nonexistent/t13/other");
        let mut alone = pinned().conds;
        put_providers(&mut alone, std::slice::from_ref(&place), &place);
        assert_eq!(
            outcomes(&alone, "invocation"),
            [
                ("bin_paths.provided".to_string(), Outcome::Pass),
                ("bin_paths.only_pinned".to_string(), Outcome::Pass)
            ]
        );
        let mut none = pinned().conds;
        put_providers(&mut none, &[], &place);
        assert_eq!(
            outcomes(&none, "invocation"),
            [
                ("bin_paths.provided".to_string(), Outcome::Fail),
                ("bin_paths.only_pinned".to_string(), Outcome::NotChecked)
            ]
        );
        assert!(!reason_of(&none, "bin_paths.only_pinned").is_empty());
        assert_eq!(none.verdict("invocation"), FAIL);
        let mut mixed = pinned().conds;
        put_providers(&mut mixed, &[place.clone(), other], &place);
        assert_eq!(
            outcomes(&mixed, "invocation"),
            [
                ("bin_paths.provided".to_string(), Outcome::Pass),
                ("bin_paths.only_pinned".to_string(), Outcome::Fail)
            ]
        );
        assert!(reason_of(&mixed, "bin_paths.only_pinned").contains("/nonexistent/t13/other"));
        assert_eq!(mixed.verdict("invocation"), FAIL);
    }

    // The rows that stop early keep a condition for every cell they could not reach, not checked with a reason: with no pin the
    // pin condition fails and the four others are not checked; a pin that cannot be launched fails the installed condition and
    // leaves the two of the invocation cell not checked. Failing example: the pin fails alone with no problem named; passing example:
    // the conditions that were reached stay `pass`.
    #[test]
    fn a_row_that_stops_early_keeps_the_conditions_it_did_not_reach_as_not_checked() {
        let install = Install {
            version: String::new(),
            place: None,
            problems: vec!["conf.d が無い".to_string()],
        };
        let row = not_pinned_row(&install, J::obj(), here!("test"));
        let got: Vec<(String, Outcome)> = row.conditions.iter().map(|c| (c.id.clone(), c.outcome)).collect();
        assert_eq!(
            got,
            [
                ("pinned".to_string(), Outcome::Fail),
                ("latest".to_string(), Outcome::NotChecked),
                ("installed".to_string(), Outcome::NotChecked),
                ("bin_paths.provided".to_string(), Outcome::NotChecked),
                ("bin_paths.only_pinned".to_string(), Outcome::NotChecked),
            ]
        );
        assert!(row.conditions[0].reason.contains("conf.d が無い"));
        assert!(row.conditions[1..].iter().all(|c| !c.reason.is_empty()));
        let row = not_launchable_row(pinned(), &install, here!("test"));
        let got: Vec<(String, Outcome)> = row.conditions.iter().map(|c| (c.id.clone(), c.outcome)).collect();
        assert_eq!(
            got,
            [
                ("pinned".to_string(), Outcome::Pass),
                ("installed".to_string(), Outcome::Fail),
                ("bin_paths.provided".to_string(), Outcome::NotChecked),
                ("bin_paths.only_pinned".to_string(), Outcome::NotChecked),
            ]
        );
    }
}
