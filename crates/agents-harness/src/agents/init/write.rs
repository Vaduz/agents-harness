//! The writing of `init`: the version pin and its installation, the settings skeleton, the delivered files and the
//! wiring, and the template seeds.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use super::decide::Decision;
use super::view::{Mark, View};
use crate::agents::{sync, template};
use crate::{config, delivery, msg, pin};

/// What init wrote for the delivered files and the wiring (the stage of item 3 at the top).
pub(super) struct Delivered {
    /// The plan rebuilt on the clone after the settings skeleton and conf.d are written.
    pub(super) plan: sync::plan::Plan,
    pub(super) hooks_wrote: bool,
    /// The exit code of the sync of the pinned version, if init delivered again with it.
    pub(super) redelivered: Option<i32>,
}

/// The reason a write failed.
fn write_failed(path: &Path, err: &std::io::Error) -> String {
    msg!(
        "init.cannot_write",
        "{path} に書けない: {err}",
        path = path.display(),
        err = err
    )
}

/// Item 2 at the top. If the version to pin is not installed, install it with mise. If it cannot be installed, stop
/// without writing anything (if mise is missing, show how to install it).
pub(super) fn install_pin(decision: &Decision) -> Result<(), String> {
    if decision.mise.is_none() {
        return Err(msg!(
            "init.no_mise",
            "mise が無い（{mise_help}）。何も書いていない",
            mise_help = pin::mise::mise_help()
        ));
    }
    if let Err(why) = pin::mise::ensure_installed(&decision.root, &decision.version) {
        return Err(msg!(
            "init.install_failed",
            "mise で {tool}@{version} をインストールできない: {why}（何も書いていない）",
            tool = pin::TOOL,
            version = decision.version,
            why = why
        ));
    }
    Ok(())
}

/// Item 1 at the top. The settings skeleton. The comments at the head are rendered in the decided language, and only the
/// repository line of [language] is made active, with that language written in it.
/// `config::template::template()` reads the settings of the clone at cwd, so it is not used (the target may be a different clone
/// from cwd).
pub(super) fn write_config(decision: &Decision) -> Result<(), String> {
    if !decision.config_missing {
        return Ok(());
    }
    let config_path = decision.root.join(config::load::CONFIG_REL);
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent).map_err(|err| write_failed(parent, &err))?;
    }
    let scaffold = config::template::scaffold_in(decision.lang);
    fs::write(&config_path, scaffold).map_err(|err| write_failed(&config_path, &err))
}

/// Item 3 at the top. The version pin (conf.d; the comments at the head are rendered in the decided language), the
/// delivered files and the wiring (the plan is rebuilt on the clone after writing), and the delivery again with the sync
/// of the pinned version (so that the files are those of that version).
pub(super) fn write_delivery(decision: &Decision, ledger: &delivery::list::Ledger) -> Result<Delivered, String> {
    let root = &decision.root;
    pin::files::write_version(root, &decision.version, decision.lang)
        .map_err(|err| write_failed(&root.join(pin::CONF_D), &err))?;
    let plan = sync::plan::diff::plan_sync(root, ledger, decision.lang)?;
    let hooks_wrote = if plan.has_diff() {
        sync::apply::apply(root, ledger, &plan)?
    } else {
        false
    };
    // The child prints its own lists, with its own "next steps". The two lines around them say whose they are. They are
    // printed here and not asked of the child, because the pinned version can be an older release.
    let redelivered = sync::version::handover(root, &decision.version, || {
        println!(
            "{}",
            msg!(
                "init.sync_output_begin",
                "--- ここから、固定したバージョン（{version}）の sync の出力。この中の「次にすること」は sync のもので、init の一覧は最後のステップ 6 に出る ---",
                version = decision.version
            )
        );
    });
    if redelivered.is_some() {
        println!(
            "{}",
            msg!(
                "init.sync_output_end",
                "--- 固定したバージョンの sync の出力はここまで ---"
            )
        );
    }
    Ok(Delivered {
        plan,
        hooks_wrote,
        redelivered,
    })
}

/// Prints what items 1 to 3 at the top wrote.
pub(super) fn report_written(view: &View, decision: &Decision, delivered: &Delivered) {
    println!();
    println!(
        "{}",
        msg!(
            "init.written_delivery",
            "init が書いた結果（ステップ 2〜4: 設定ファイル・バージョンの固定・ハーネスのファイル）"
        )
    );
    sync::apply::report_applied(&delivered.plan, delivered.hooks_wrote);
    if decision.config_missing {
        view.item(
            Mark::Pass,
            &msg!(
                "init.config_placed",
                "{config} を置いた",
                config = config::load::CONFIG_REL
            ),
        );
    }
    view.item(
        Mark::Pass,
        &msg!(
            "init.pin_written",
            "{conf_d} に {version} を書いた",
            conf_d = pin::CONF_D,
            version = decision.version
        ),
    );
    view.item(
        Mark::Pass,
        &msg!(
            "init.installed",
            "{tool}@{version} は mise にインストールされている",
            tool = pin::TOOL,
            version = decision.version
        ),
    );
    if let Some(code) = delivered.redelivered {
        view.item(
            if code == 0 { Mark::Pass } else { Mark::Problem },
            &msg!(
                "init.redelivered",
                "固定したバージョンの sync でハーネスのファイルをもう一度置いた（終了コード {code}）",
                code = code
            ),
        );
    }
}

/// What to stage for items 1 to 3 at the top (without duplicates, sorted; the order is by code point).
pub(super) fn stage_set(
    decision: &Decision,
    ledger: &delivery::list::Ledger,
    plan: &sync::plan::Plan,
) -> BTreeSet<String> {
    let mut stage: BTreeSet<String> = sync::stage::stage_paths(&decision.root, ledger, plan)
        .into_iter()
        .collect();
    stage.insert(pin::PATH.to_string());
    stage.insert(pin::CONF_D.to_string());
    if decision.config_missing {
        stage.insert(config::load::CONFIG_REL.to_string());
    }
    stage
}

/// Item 4 at the top. The template seeds. The plan is rebuilt on the clone after init has written (they are applied even if
/// the environment or sync fails), with what the user chose for the files that have no base. Adds what to stage to `stage`,
/// and returns the plan (None if the seeds are not applied here).
pub(super) fn apply_seeds(
    view: &View,
    decision: &Decision,
    choices: BTreeMap<String, template::plan::Choice>,
    stage: &mut BTreeSet<String>,
) -> Result<Option<template::plan::Plan>, String> {
    let Some(source) = decision.seeds.source() else {
        return Ok(None);
    };
    let options = template::plan::Options {
        choices,
        ..template::plan::Options::default()
    };
    let planned = template::ready::prepare(&decision.root, source, &options)?;
    if planned.has_diff() {
        template::output::write::apply(&decision.root, source, &planned)
            .map_err(|why| template::output::report::failure(&why))?;
    }
    println!();
    println!("{}", msg!("init.written_seed", "init が書いた結果（ステップ 5: seed）"));
    report_choices(view, &options.choices, &planned);
    template::output::report::report_done(&planned);
    stage.extend(template::output::report::stage_paths(&planned));
    Ok(Some(planned))
}

/// Prints what came of each file the user made a choice for (not the ones skipped).
fn report_choices(view: &View, choices: &BTreeMap<String, template::plan::Choice>, planned: &template::plan::Plan) {
    for (rel, choice) in choices {
        if *choice == template::plan::Choice::Skip {
            continue;
        }
        let Some((_, action)) = planned.files().find(|(path, _)| path == rel) else {
            continue;
        };
        let (mark, text) = match action {
            template::plan::Action::ReplaceKeep(kept) => (
                Mark::Pass,
                msg!(
                    "init.chose_overwritten",
                    "{rel}: 同梱のバージョンで上書きした。元のファイルは {kept} に残した",
                    rel = rel,
                    kept = kept
                ),
            ),
            template::plan::Action::MergeKeep(_, kept) => (
                Mark::Pass,
                msg!(
                    "init.chose_merged",
                    "{rel}: マージして適用した。元のファイルは {kept} に残した",
                    rel = rel,
                    kept = kept
                ),
            ),
            template::plan::Action::Taken => (
                Mark::Pass,
                msg!(
                    "init.chose_taken",
                    "{rel}: 同梱の行をすべて含むので、変えなかった",
                    rel = rel
                ),
            ),
            other => (
                Mark::Problem,
                format!(
                    "{rel}: {}",
                    template::output::list::file_label(other)
                        .unwrap_or_else(|| msg!("init.chose_unknown", "適用できなかった"))
                ),
            ),
        };
        view.item(mark, &text);
    }
}
