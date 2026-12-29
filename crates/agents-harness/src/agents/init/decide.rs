//! What `init` decides before it prints or writes anything: the root of the target clone, the version to pin, the
//! language of the repository and the handling of the seeds.

use std::env;
use std::path::{Path, PathBuf};

use super::args::Options;
use crate::agents::template;
use crate::i18n::Lang;
use crate::{config, i18n, msg, pin, process};

/// The time to wait for git (seconds).
const GIT_TIMEOUT: u64 = 60;

/// The top of the git working tree of `dir` (the first line of `git rev-parse --show-toplevel`).
/// None if it is outside a git clone or git cannot be launched.
fn toplevel(dir: &Path) -> Option<String> {
    let done = process::git::git_in(dir, &["rev-parse", "--show-toplevel"], GIT_TIMEOUT)?;
    if !done.success() {
        return None;
    }
    done.stdout
        .split('\n')
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

/// The root of the target clone. If `--target` is omitted, it is the top of the git working tree at cwd.
/// `CLAUDE_PROJECT_DIR` is not consulted. Returns Err(the text to
/// stop with) if it cannot be decided.
pub(super) fn resolve_root(target: &str) -> Result<PathBuf, String> {
    let target = if target.is_empty() {
        let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        toplevel(&cwd).ok_or_else(|| {
            msg!(
                "init.not_in_tree",
                "今のディレクトリが git の clone の中でない。git init か git clone をしたディレクトリで実行するか、--target で clone を指定する"
            )
        })?
    } else {
        target.to_string()
    };
    let root = config::repo_root::resolve(Path::new(&target)).unwrap_or_else(|| PathBuf::from(&target));
    if !root.is_dir() {
        return Err(msg!("init.no_target", "対象の clone が無い: {target}", target = target));
    }
    let top = toplevel(&root).and_then(|top| config::repo_root::resolve(Path::new(&top)));
    if top.as_deref() != Some(root.as_path()) {
        return Err(msg!(
            "init.not_top",
            "{root} は clone の最上位のディレクトリでない。init は clone の最上位だけを対象にする",
            root = root.display()
        ));
    }
    Ok(root)
}

/// The word shown in the output when the language came from `--language`.
fn language_given() -> String {
    msg!("init.language_given", "--language の指定")
}

/// The language of the repository and where it came from (the word shown in the output), in the order `--language` >
/// the settings of the target clone > the default (→ docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める).
/// Existing settings are not rewritten, so if `--language` differs from the language of the settings (the default if
/// none is written), it returns Err (nothing has been written).
fn decide_language(root: &Path, config_missing: bool, given: Option<Lang>) -> Result<(Lang, String), String> {
    if config_missing {
        return Ok(match given {
            Some(lang) => (lang, language_given()),
            None => (
                i18n::language::repository_lang(None),
                msg!("init.language_default", "既定値"),
            ),
        });
    }
    let written = i18n::language::written_repository_in(root);
    let have = i18n::language::repository_lang(written.as_deref());
    match given {
        Some(lang) if lang != have => Err(msg!(
            "init.language_conflict",
            "--language の {given} が、{config} の言語（{have}）と違う。init はすでにある設定ファイルを書き換えないので、設定の [language] の repository を書き換えてから実行するか、--language を外す（何も書いていない）",
            given = lang.code(),
            config = config::load::CONFIG_REL,
            have = have.code()
        )),
        Some(lang) => Ok((lang, language_given())),
        None if written.as_deref().and_then(Lang::from_code).is_some() => {
            Ok((have, msg!("init.language_config", "対象の clone の設定ファイルから")))
        }
        None => Ok((
            have,
            msg!(
                "init.language_config_default",
                "対象の clone の設定ファイルに書かれていないので既定値"
            ),
        )),
    }
}

/// What init decided before it prints or writes anything (the stages up to the plan of the first stage). The stage
/// functions below take it instead of a long list of values.
pub(super) struct Decision {
    pub(super) root: PathBuf,
    /// Whether the settings skeleton is missing in the target clone (so init places it).
    pub(super) config_missing: bool,
    /// The pin now written in the target clone (None if there is none).
    pub(super) current: Option<String>,
    /// The version of the running executable.
    pub(super) running: String,
    /// The version to pin, in the form that is written (`pin::version::tag_form`).
    pub(super) version: String,
    /// Where the version to pin came from.
    pub(super) origin: Origin,
    pub(super) lang: Lang,
    /// Where the language came from (the word shown in the output).
    pub(super) lang_origin: String,
    /// How the seeds are handled, and the seeds to apply here when they are applied here.
    pub(super) seeds: Seeds,
    pub(super) mise: Option<PathBuf>,
    /// Whether the version to pin is already installed (mise exists and `mise where` returns a location).
    pub(super) env_ready: bool,
}

/// Where the version to pin came from (→ docs/decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる).
#[derive(Debug, PartialEq)]
pub(super) enum Origin {
    /// `--version`.
    Given,
    /// The pin written in the target clone.
    Current,
    /// The latest Release (`mise latest`).
    Latest,
    /// The running version, because it is newer than the latest Release (the latest Release is the one that has waited out
    /// minimum_release_age; the running version was installed by the user, so it is not made to wait). Not lowered.
    Kept,
    /// The running version, because the latest Release could not be used. Holds the reason (shown in the output).
    Running(String),
}

impl Decision {
    /// Whether the run that writes hands over to the executable of the latest Release: the version to pin came from the
    /// latest Release and differs from the running version (so that the seeds are those of the pinned version).
    pub(super) fn hands_over(&self) -> bool {
        self.origin == Origin::Latest && self.version != self.running
    }

    /// The lines that say the latest Release could not be used and the running version is pinned instead (None if it was
    /// used): what happened and what init does first, then the reason, which can be the several lines of an error of mise.
    pub(super) fn fallback_note(&self) -> Option<Vec<String>> {
        let Origin::Running(why) = &self.origin else {
            return None;
        };
        let mut lines = vec![msg!(
            "init.latest_unused",
            "最新の Release を使えないので、固定するバージョンを実行中のバージョン（{running}）にした。ほかのバージョンは --version <tag> で指定できる",
            running = self.running
        )];
        lines.extend(
            msg!("init.latest_reason", "理由: {why}", why = why)
                .lines()
                .map(str::to_string),
        );
        Some(lines)
    }

    /// Whether the pin written in the target clone differs from the version to pin (so init writes it).
    pub(super) fn pin_changed(&self) -> bool {
        self.current.as_deref() != Some(self.version.as_str())
    }
}

/// How the template seeds are handled, from `--no-template` and whether the version to pin is the running one.
pub(super) enum Seeds {
    /// Applied here (the bundle of the running executable).
    Apply(template::source::Source),
    /// Left to the pinned version (shown in "next steps").
    Defer,
    /// Applied by the executable of the latest Release, which the run that writes hands over to (`--dry` does not hand over).
    Handover,
    /// Not applied (`--no-template`).
    Off,
}

impl Seeds {
    /// The seeds to apply here, or None if they are not applied here.
    pub(super) fn source(&self) -> Option<&template::source::Source> {
        match self {
            Seeds::Apply(source) => Some(source),
            Seeds::Defer | Seeds::Handover | Seeds::Off => None,
        }
    }
}

/// Decides everything that is decided before the first output: the version, the language and the handling of the seeds.
/// Nothing is printed or written, and the order of the stops is the order of the calls.
///
/// `latest` is asked only when neither `--version` nor a pin in the clone gives the version.
pub(super) fn decide(
    opts: &Options,
    root: PathBuf,
    latest: impl FnOnce(&Path) -> Result<String, String>,
) -> Result<Decision, String> {
    let current = pin::files::read_version(&root);
    let running = template::source::running_version();
    let (version, origin) = decide_version(&opts.version, current.as_deref(), &running, || latest(&root))?;
    let config_missing = !root.join(config::load::CONFIG_REL).exists();
    // The language of the repository (see the description at the top). The same language is passed to
    // the settings skeleton, the delivered files and the seeds. The settings of the clone at cwd (`i18n::language::repository()`) are
    // not used (the target may be a different clone from cwd).
    let (lang, lang_origin) = decide_language(&root, config_missing, opts.language)?;
    let hands_over = origin == Origin::Latest && version != running;
    let seeds = decide_seeds(opts.no_template, &version, &running, hands_over, lang, &root)?;
    let mise = pin::mise::find_mise();
    let env_ready = mise.is_some() && pin::mise::where_place(&root, &version).is_ok();
    Ok(Decision {
        root,
        config_missing,
        current,
        running,
        version,
        origin,
        lang,
        lang_origin,
        seeds,
        mise,
        env_ready,
    })
}

/// The version to pin and where it came from: `--version` > the current pin > the latest Release, the first one that is not
/// empty, in the form that is written (`pin::version::tag_form`), and then used for the output, the comparison with the
/// current pin, the installation and the writing. If the latest Release is older than the running version, it is the running
/// version (`Origin::Kept`; not lowered). If the latest Release is unknown (`latest` returns Err(reason)), it is the
/// running version with the reason (`Origin::Running`). Returns Err(the text to stop with) if it is a prerelease.
fn decide_version(
    requested: &str,
    current: Option<&str>,
    running: &str,
    latest: impl FnOnce() -> Result<String, String>,
) -> Result<(String, Origin), String> {
    let current = current.unwrap_or("");
    let (chosen, origin) = if !requested.is_empty() {
        (requested.to_string(), Origin::Given)
    } else if !current.is_empty() {
        (current.to_string(), Origin::Current)
    } else {
        match latest() {
            // Not lowered: the running version is not made to wait for minimum_release_age, because the user installed it.
            Ok(found) if pin::version::newer(running, &found) => (running.to_string(), Origin::Kept),
            Ok(found) => (found, Origin::Latest),
            Err(why) => (running.to_string(), Origin::Running(why)),
        }
    };
    let version = pin::version::tag_form(&chosen);
    // A prerelease version cannot be used as a pin (wherever it comes from: --version, the current pin, the latest Release
    // or the running version; → docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む).
    if let Some(why) = pin::version::prerelease_refusal(&version) {
        return Err(msg!("init.nothing_written", "{why}（何も書いていない）", why = why));
    }
    Ok((version, origin))
}

/// Asks for the latest Release the way `sync --to latest` does (`mise latest`, which follows the user's minimum_release_age).
pub(super) fn ask_latest(root: &Path) -> Result<String, String> {
    pin::mise::latest(root)
        .map_err(|why| msg!("init.latest_unknown", "最新の Release を調べられない: {why}", why = why))
}

/// How the seeds are handled. The seeds are the bundle of the running version. If it differs from the version to pin, they
/// are not applied here (item 4 at the top): when the run hands over to the executable of the latest Release they are
/// that executable's, otherwise they are left to the pinned version. Err(the text to stop with) if the bundle cannot be read.
fn decide_seeds(
    no_template: bool,
    version: &str,
    running: &str,
    hands_over: bool,
    lang: Lang,
    root: &Path,
) -> Result<Seeds, String> {
    if no_template {
        Ok(Seeds::Off)
    } else if hands_over {
        Ok(Seeds::Handover)
    } else if version != running {
        Ok(Seeds::Defer)
    } else {
        let mut source = template::source::Source::bundled(lang)?;
        source.fill_project_name(root);
        Ok(Seeds::Apply(source))
    }
}

/// The list of the seeds on the current clone. None if the seeds are not applied here. With `dry`, an error is returned;
/// otherwise an error is dropped here (`apply_seeds` meets it again after the writing, as before).
pub(super) fn preview_seeds(decision: &Decision, dry: bool) -> Result<Option<template::plan::Plan>, String> {
    let Some(source) = decision.seeds.source() else {
        return Ok(None);
    };
    let planned = template::ready::prepare(&decision.root, source, &template::plan::Options::default());
    if dry { planned.map(Some) } else { Ok(planned.ok()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_latest() -> Result<String, String> {
        panic!("asked for the latest although --version or the pin of the clone exists")
    }

    #[test]
    fn decide_version_takes_the_first_non_empty_and_refuses_a_prerelease() {
        // Passing examples: --version wins over the current pin, and the current pin over the latest Release (the latest
        // Release is not asked for in both); the written form gets the v.
        let got = |requested, current, latest: Result<String, String>| {
            decide_version(requested, current, "v2.0.0", || latest).unwrap()
        };
        let panics = |requested, current| decide_version(requested, current, "v2.0.0", no_latest).unwrap();
        assert_eq!(panics("1.2.3", Some("v1.0.0")), ("v1.2.3".to_string(), Origin::Given));
        assert_eq!(panics("", Some("v1.0.0")), ("v1.0.0".to_string(), Origin::Current));
        // Failing example: with neither, the latest Release is used, even when the running version is older (the form that
        // was the default until the latest Release became the default is the running version).
        assert_eq!(
            got("", None, Ok("2.5.0".to_string())),
            ("v2.5.0".to_string(), Origin::Latest)
        );
        assert_eq!(
            got("", Some(""), Ok("v2.5.0".to_string())),
            ("v2.5.0".to_string(), Origin::Latest)
        );
        // Failing example: a latest Release older than the running version (newer ones hidden by minimum_release_age) does not
        // lower the pin; an equal or newer one is the latest Release (the pair: a newer one is handed over to, see below).
        assert_eq!(
            got("", None, Ok("1.9.0".to_string())),
            ("v2.0.0".to_string(), Origin::Kept)
        );
        assert_eq!(
            got("", None, Ok("v2.0.0".to_string())),
            ("v2.0.0".to_string(), Origin::Latest)
        );
        // Failing example: with the latest Release unknown, the running version is pinned and the reason is kept; the same
        // inputs with a pin do not ask, so the reason does not appear.
        assert_eq!(
            got("", None, Err("オフライン".to_string())),
            ("v2.0.0".to_string(), Origin::Running("オフライン".to_string()))
        );
        // Failing examples: a prerelease stops, wherever it comes from; a stable one with the same source does not.
        for (requested, current, latest) in [
            ("v1.0.0-rc.1", Some("v1.0.0"), Ok("v9.0.0".to_string())),
            ("", Some("1.0.0-rc.1"), Ok("v9.0.0".to_string())),
            ("", None, Ok("v3.0.0-rc.1".to_string())),
            ("", None, Err("オフライン".to_string())),
        ] {
            let running = if latest.is_err() { "v2.0.0-rc.1" } else { "v2.0.0" };
            let err = decide_version(requested, current, running, || latest.clone()).unwrap_err();
            assert!(
                err.contains("prerelease のバージョンで") && err.ends_with("（何も書いていない）"),
                "{requested} {current:?} {running} → {err}"
            );
        }
    }

    #[test]
    fn the_latest_release_is_handed_over_to_only_when_it_differs_from_the_running_version() {
        let with = |origin, version: &str| Decision {
            root: PathBuf::new(),
            config_missing: false,
            current: None,
            running: "v2.0.0".to_string(),
            version: version.to_string(),
            origin,
            lang: Lang::Ja,
            lang_origin: String::new(),
            seeds: Seeds::Off,
            mise: None,
            env_ready: false,
        };
        // Passing examples: the latest Release equal to the running version, and every other origin, do not hand over.
        assert!(!with(Origin::Latest, "v2.0.0").hands_over());
        assert!(!with(Origin::Given, "v1.0.0").hands_over());
        assert!(!with(Origin::Current, "v1.0.0").hands_over());
        assert!(!with(Origin::Running("x".to_string()), "v2.0.0").hands_over());
        assert!(!with(Origin::Kept, "v2.0.0").hands_over());
        assert!(with(Origin::Kept, "v2.0.0").fallback_note().is_none());
        // Failing example: the latest Release that differs from the running version hands over.
        assert!(with(Origin::Latest, "v2.5.0").hands_over());
        // The note appears only for the fallback.
        assert!(with(Origin::Latest, "v2.5.0").fallback_note().is_none());
        let note = with(
            Origin::Running("オフライン\nhttps://example.invalid".to_string()),
            "v2.0.0",
        )
        .fallback_note()
        .unwrap();
        // The first line says what happened and what init does, and the reason comes after it, one line of the error each.
        assert!(
            note[0].contains("v2.0.0") && note[0].contains("--version <tag>") && !note[0].contains("オフライン"),
            "{note:?}"
        );
        assert_eq!(note[1..], ["理由: オフライン", "https://example.invalid"]);
    }

    #[test]
    fn seeds_are_deferred_only_when_the_pin_differs_from_the_running_version() {
        // Passing examples: the same version applies the seeds; --no-template never does, even if the version differs.
        let seeds = |no_template, version, running, hands_over| {
            decide_seeds(no_template, version, running, hands_over, Lang::Ja, Path::new(".")).unwrap()
        };
        assert!(matches!(seeds(false, "v1.0.0", "v1.0.0", false), Seeds::Apply(_)));
        assert!(matches!(seeds(true, "v1.0.0", "v1.0.0", false), Seeds::Off));
        assert!(matches!(seeds(true, "v1.0.0", "v2.0.0", false), Seeds::Off));
        assert!(matches!(seeds(true, "v1.0.0", "v2.0.0", true), Seeds::Off));
        // Failing examples: a different version leaves the seeds to the pinned version, and to the executable that is handed
        // over to when the latest Release is pinned.
        assert!(matches!(seeds(false, "v1.0.0", "v2.0.0", false), Seeds::Defer));
        assert!(matches!(seeds(false, "v2.5.0", "v2.0.0", true), Seeds::Handover));
    }

    #[test]
    fn the_pin_changed_unless_the_current_pin_is_the_version_to_pin() {
        // Failing examples: no pin yet, and a different pin. Passing example: the same pin.
        let with = |current: Option<&str>| Decision {
            root: PathBuf::new(),
            config_missing: false,
            current: current.map(str::to_string),
            running: "v1.0.0".to_string(),
            version: "v1.0.0".to_string(),
            origin: Origin::Current,
            lang: Lang::Ja,
            lang_origin: String::new(),
            seeds: Seeds::Off,
            mise: None,
            env_ready: false,
        };
        assert!(with(None).pin_changed());
        assert!(with(Some("v0.9.0")).pin_changed());
        assert!(!with(Some("v1.0.0")).pin_changed());
    }

    #[test]
    fn the_given_language_has_one_word_for_both_places_that_decide_it() {
        // Passing example: with `--language` and no settings file, the word is the one `decide_language` returns. Failing example: with the settings
        // file present, the same word is returned for a `--language` that agrees with it.
        let dir = crate::tempdir::TempDir::new("decide-language-").unwrap();
        let missing = decide_language(&dir.path, true, Some(Lang::Ja)).unwrap();
        assert_eq!(missing.1, language_given());
        let present = decide_language(&dir.path, false, Some(i18n::language::repository_lang(None))).unwrap();
        assert_eq!(present.1, language_given());
    }
}
