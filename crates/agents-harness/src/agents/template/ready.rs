//! What stops before applying, and the entries that make the plan for a caller: `ready` checks first (and is called by
//! `template apply` and `install`), `prepare` makes the plan without the checks (and is called by `init`), `look` reads the
//! bundle and makes that plan (and is called by `sync`). None of them writes anything.

use std::path::Path;

use super::place::overwritten_rel;
use super::plan::record::read_record;
use super::plan::units::{PlanError, plan, plan_refusing};
use super::plan::{Options, Plan};
use super::source::{Source, running_version};
use super::{APPLY_SINCE, list_separator};
use crate::delivery::template_ledger::record::Record;
use crate::{config, i18n, msg, pin};

/// Reads the record and makes the plan. Returns Ok(plan), or Err(the reason the record or a file cannot be read).
/// **Writes nothing**.
pub fn prepare(dst: &Path, source: &Source, options: &Options) -> Result<Plan, String> {
    let record = read_record(dst)?;
    plan(dst, source, record.as_ref(), options, &overwritten_rel())
}

/// The plan that `template apply --check` shows for `dst`, without the checks of `ready` that the caller has made itself
/// (`sync` has refused another version and the harness repository before). **Writes nothing**.
pub fn look(dst: &Path) -> Result<Plan, String> {
    let source = load_source(dst).map_err(|(_, why)| why)?;
    prepare(dst, &source, &Options::default())
}

/// Checks what stops before applying (not a harness repository, no pin file for the version, differs from the pinned
/// version, the bundle is broken, an unknown unit, the record cannot be read) and makes the plan. Returns Ok((bundle,
/// plan)) or Err((exit code, reason)). **Writes nothing**. Called by `template apply` and `install` (→
/// docs/decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない).
///
/// The stages run in this order, and the first one that stops decides the exit code and the reason: `check_target`
/// (not a harness repository, a pin file exists) → `check_conflict_mark` → `check_pinned_version` (the pinned version equals the running one)
/// → `load_source` (the bundled template in the language of the target) → `check_units` and `check_resolved` (the names
/// given are known) → `read_record_for_apply` (the record can be read) → `plan::plan`.
pub fn ready(dst: &Path, options: &Options) -> Result<(Source, Plan), (i32, String)> {
    check_target(dst)?;
    check_conflict_mark(dst)?;
    check_pinned_version(pin::files::read_version(dst).as_deref(), &running_version())?;
    let source = load_source(dst)?;
    check_units(&source, options)?;
    check_resolved(&source, options)?;
    let record = read_record_for_apply(dst)?;
    let plan =
        plan_refusing(dst, &source, record.as_ref(), options, &overwritten_rel()).map_err(PlanError::into_exit)?;
    Ok((source, plan))
}

/// Stops (exit code 2) if `dst` is the harness repository, or if it has no pin file for the version.
fn check_target(dst: &Path) -> Result<(), (i32, String)> {
    if config::repo_root::declares_harness(dst) {
        return Err((
            2,
            msg!(
                "template.harness_repository",
                "{dst} はハーネスを配布する側のリポジトリなので、template は何も書かない",
                dst = dst.display()
            ),
        ));
    }
    if !dst.join(pin::PATH).is_file() {
        return Err((
            2,
            msg!(
                "template.no_pin",
                "{dst} にバージョンの固定ファイル（{pin_file}）が無い。template は、ハーネスを導入したリポジトリで使う（先に harness init を実行する）",
                dst = dst.display(),
                pin_file = pin::PATH
            ),
        ));
    }
    Ok(())
}

/// Stops (exit code 2) if the pin file has a conflict mark: it names no version, and `sync --to` (which the reason for a
/// differing version shows) is not the way out.
fn check_conflict_mark(dst: &Path) -> Result<(), (i32, String)> {
    if !pin::files::has_conflict_mark(dst) {
        return Ok(());
    }
    Err((
        2,
        msg!(
            "template.pin_conflict",
            "バージョンの固定のファイル（{conf_d}）に衝突のマーカー（<<<<<<<）があり、固定したバージョンが決まっていないので、何も書かない。{ways}",
            conf_d = pin::CONF_D,
            ways = pin::files::conflict_ways(dst, pin::files::Marked::Pin)
        ),
    ))
}

/// Compares the pinned version (`fixed`: the version read from conf.d, None if there is no conf.d) with the running
/// one, and stops (exit code 2) if they differ. If there is no pinned version, or it is a version without template
/// apply, the reason does not show the way to run it from the bootstrap of the pinned version.
fn check_pinned_version(fixed: Option<&str>, running: &str) -> Result<(), (i32, String)> {
    let fixed = fixed.map(pin::version::tag_form);
    if fixed.as_deref() == Some(running) {
        return Ok(());
    }
    let without_apply = fixed
        .as_ref()
        .is_none_or(|fixed| pin::version::newer(APPLY_SINCE, fixed));
    let fixed = fixed.unwrap_or_else(|| msg!("template.pin_missing", "無い（{conf_d}）", conf_d = pin::CONF_D));
    let why = if without_apply {
        msg!(
            "template.version_mismatch_sync",
            "実行中のバージョン（{running}）が固定したバージョン（{fixed}）と違うので、何も書かない。固定したバージョンの bootstrap では template apply を実行できない（apply は {since} から）ので、harness sync --to でバージョンをそろえてから実行する",
            running = running,
            fixed = fixed,
            since = APPLY_SINCE
        )
    } else {
        msg!(
            "template.version_mismatch",
            "実行中のバージョン（{running}）が固定したバージョン（{fixed}）と違うので、何も書かない。.agents/harness/bin/bootstrap template apply で固定したバージョンを実行するか、harness sync --to でバージョンをそろえてから実行する",
            running = running,
            fixed = fixed
        )
    };
    Err((2, why))
}

/// Reads the bundled template. The language to apply is the language in the settings of the target clone (not changed by
/// the display language of the environment; → docs/decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める).
/// Stops (exit code 1) if the bundle is broken.
fn load_source(dst: &Path) -> Result<Source, (i32, String)> {
    let mut source = Source::bundled(i18n::language::repository_in(dst)).map_err(|why| (1, why))?;
    source.fill_project_name(dst);
    Ok(source)
}

/// Stops (exit code 2) if a unit named in `--only`, `--decline`, or `--overwrite` is not in the ledger.
fn check_units(source: &Source, options: &Options) -> Result<(), (i32, String)> {
    let names: Vec<&str> = source.ledger.units.iter().map(|unit| unit.name.as_str()).collect();
    if let Some(unknown) = options
        .only
        .iter()
        .chain(&options.decline)
        .chain(&options.overwrite)
        .find(|name| !names.contains(&name.as_str()))
    {
        return Err((
            2,
            msg!(
                "template.unknown_unit",
                "知らない単位（まとめて適用するファイルのグループ）: {unknown}（指定できる単位は {units}）",
                unknown = unknown,
                units = names.join(&list_separator())
            ),
        ));
    }
    Ok(())
}

/// Stops (exit code 2) if a path named in `--resolved` is not a bundled seed.
fn check_resolved(source: &Source, options: &Options) -> Result<(), (i32, String)> {
    if let Some(unknown) = options
        .resolved
        .iter()
        .find(|rel| !source.files.contains_key(rel.as_str()))
    {
        return Err((
            2,
            msg!(
                "template.resolved_not_seed",
                "--resolved {unknown}: 同梱した seed のパスではない（リポジトリのルートからの相対パスを、--check の一覧の形で指定する）",
                unknown = unknown
            ),
        ));
    }
    Ok(())
}

/// Reads the record of `dst`. Stops (exit code 2) if it cannot be read, and says that nothing was written.
fn read_record_for_apply(dst: &Path) -> Result<Option<Record>, (i32, String)> {
    read_record(dst).map_err(|why| {
        (
            2,
            msg!(
                "template.nothing_written",
                "{why}（何も書いていない。直してから、もう一度実行する）",
                why = why
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delivery::template_ledger::record::RECORD;
    use std::fs;

    fn bundled() -> Source {
        Source::bundled(crate::delivery::template_ledger::ORIGINAL).unwrap()
    }

    #[test]
    fn check_target_stops_the_harness_repository_and_a_clone_without_a_pin() {
        // Failing examples: the harness repository (exit code 2, the marker names the harness) and a clone with no pin
        // file (exit code 2, the reason names the pin file). Passing example: a clone with the pin file.
        let harness = crate::tempdir::TempDir::new("agents-harness-template-target-").unwrap();
        let marker = harness.path.join(config::repo_root::HARNESS_MARKER);
        fs::create_dir_all(marker.parent().unwrap()).unwrap();
        fs::write(
            &marker,
            format!("[package]\nname = \"{}\"\n", config::repo_root::HARNESS_DIST),
        )
        .unwrap();
        let (code, why) = check_target(&harness.path).unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains(&harness.path.display().to_string()), "{why}");

        let bare = crate::tempdir::TempDir::new("agents-harness-template-target-").unwrap();
        let (code, why) = check_target(&bare.path).unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains(pin::PATH), "{why}");

        fs::create_dir_all(bare.path.join(pin::PATH).parent().unwrap()).unwrap();
        fs::write(bare.path.join(pin::PATH), "").unwrap();
        assert!(check_target(&bare.path).is_ok());
    }

    #[test]
    fn check_pinned_version_compares_in_tag_form() {
        // Passing examples: the pinned version equals the running one, with or without the leading `v`.
        assert!(check_pinned_version(Some("v9.9.9"), "v9.9.9").is_ok());
        assert!(check_pinned_version(Some("9.9.9"), "v9.9.9").is_ok());
    }

    #[test]
    fn check_pinned_version_shows_the_way_only_for_versions_with_apply() {
        // Failing examples: a different version at or after the first version with template apply shows the way from the
        // bootstrap of the pinned version (`version_mismatch`); a version before it, or no pinned version, does not
        // (`version_mismatch_sync`, which names the first version). All stop with exit code 2.
        let (code, why) = check_pinned_version(Some("v9.0.0"), "v9.9.9").unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains("v9.0.0") && why.contains("v9.9.9"), "{why}");
        assert!(why.contains(".agents/harness/bin/bootstrap template apply"), "{why}");
        assert!(!why.contains(APPLY_SINCE), "{why}");

        let (code, why) = check_pinned_version(Some("v1.0.0"), "v9.9.9").unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains("v1.0.0") && why.contains(APPLY_SINCE), "{why}");
        assert!(!why.contains(".agents/harness/bin/bootstrap template apply"), "{why}");

        let (code, why) = check_pinned_version(None, "v9.9.9").unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains(pin::CONF_D) && why.contains(APPLY_SINCE), "{why}");
    }

    #[test]
    fn check_units_stops_an_unknown_unit_in_any_of_the_three_options() {
        // Failing examples: an unknown name in `only`, `decline`, or `overwrite` stops with exit code 2 and names the
        // unknown unit. Passing example: known names (and no names).
        let source = bundled();
        let known = source.ledger.units[0].name.clone();
        assert!(check_units(&source, &Options::default()).is_ok());
        let options = Options {
            only: vec![known.clone()],
            decline: vec![known.clone()],
            overwrite: vec![known],
            ..Options::default()
        };
        assert!(check_units(&source, &options).is_ok());
        for which in 0..3 {
            let mut options = Options::default();
            let list = match which {
                0 => &mut options.only,
                1 => &mut options.decline,
                _ => &mut options.overwrite,
            };
            list.push("no-such-unit".to_string());
            let (code, why) = check_units(&source, &options).unwrap_err();
            assert_eq!(code, 2);
            assert!(why.contains("no-such-unit"), "{why}");
        }
    }

    #[test]
    fn check_resolved_stops_a_path_that_is_not_a_bundled_seed() {
        // Failing example: a path that is not a bundled seed stops with exit code 2 and names the path. Passing example: a
        // bundled seed.
        let source = bundled();
        let seed = source.files.keys().next().unwrap().clone();
        let good = Options {
            resolved: vec![seed],
            ..Options::default()
        };
        assert!(check_resolved(&source, &good).is_ok());
        let bad = Options {
            resolved: vec!["no/such/seed.md".to_string()],
            ..Options::default()
        };
        let (code, why) = check_resolved(&source, &bad).unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains("no/such/seed.md"), "{why}");
    }

    #[test]
    fn read_record_for_apply_says_nothing_was_written() {
        // Failing example: a record that cannot be read stops with exit code 2 and says that nothing was written. Passing
        // example: no record.
        let dir = crate::tempdir::TempDir::new("agents-harness-template-record-").unwrap();
        assert!(read_record_for_apply(&dir.path).unwrap().is_none());
        fs::create_dir_all(dir.path.join(RECORD).parent().unwrap()).unwrap();
        fs::write(dir.path.join(RECORD), "not = [toml").unwrap();
        let (code, why) = read_record_for_apply(&dir.path).unwrap_err();
        assert_eq!(code, 2);
        assert!(why.contains(RECORD) && why.contains("何も書いていない"), "{why}");
    }
}
