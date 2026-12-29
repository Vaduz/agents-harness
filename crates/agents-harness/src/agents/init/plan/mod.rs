//! The display of the plan of `init`: the stages 1 to 3 and the ending of `--dry`. The stage 4 (the delivered files and
//! the wiring) is in `delivery`, and the stage 5 (the seeds) is in `seeds`.

mod delivery;
mod seeds;

use std::collections::BTreeSet;

use super::ask::Asking;
use super::decide::Decision;
use super::view::{Mark, View};
use crate::agents::{sync, template};
use crate::delivery::list::Ledger;
use crate::{config, msg, pin};

/// Prints the plan of every stage (what init is going to touch), before anything is written: the stages 1 to 5. The sixth
/// stage ("next steps") is printed after the writing.
pub(super) fn print_plan(
    view: &View,
    decision: &Decision,
    plan: &sync::plan::Plan,
    preview: Option<&template::plan::Plan>,
    asking: Asking,
) {
    println!(
        "{}",
        msg!(
            "init.plan_head",
            "harness init（対象: {root}）",
            root = decision.root.display()
        )
    );
    println!(
        "{}",
        msg!(
            "init.marks_legend",
            "記号: {pass} することは無い・{write} 書く・{ask} 選ぶか確認する・{problem} 問題",
            pass = view.mark(Mark::Pass),
            write = view.mark(Mark::Write),
            ask = view.mark(Mark::Ask),
            problem = view.mark(Mark::Problem)
        )
    );
    view.stage(1, &msg!("init.stage_decide", "決める"));
    view.item(
        Mark::Pass,
        &msg!(
            "init.decided_language",
            "リポジトリの言語: {code}（{origin}。配布する文書・指示文・seed・設定ファイルのコメントの言語）",
            code = decision.lang.code(),
            origin = decision.lang_origin
        ),
    );
    view.item(
        Mark::Pass,
        &msg!(
            "init.decided_version",
            "固定するバージョン（このリポジトリが使うハーネスのバージョン）: {version}{before}",
            version = decision.version,
            before = pin_before(decision)
        ),
    );
    if let Some(note) = decision.fallback_note() {
        view.item(Mark::Ask, &note[0]);
        for line in &note[1..] {
            view.note(line);
        }
    }
    view.stage(
        2,
        &msg!(
            "init.stage_config",
            "設定ファイル（{config}）",
            config = config::load::CONFIG_REL
        ),
    );
    if decision.config_missing {
        view.item(
            Mark::Write,
            &msg!(
                "init.config_place",
                "置く（無いので作る。既定値を全行コメントで示し、[language] の repository の行だけを有効にする）"
            ),
        );
    } else {
        view.item(Mark::Pass, &msg!("init.config_keep", "変えない（すでにある）"));
    }
    view.stage(3, &msg!("init.stage_pin", "バージョンの固定とインストール"));
    print_pin_items(view, decision);
    view.stage(
        4,
        &msg!(
            "init.stage_delivery",
            "ハーネスのファイルとフックの設定（sync と同じ判定）"
        ),
    );
    delivery::print_delivery_items(view, plan);
    view.stage(
        5,
        &msg!(
            "init.stage_seed",
            "seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル）"
        ),
    );
    seeds::print_seed_items(view, decision, preview, asking);
}

/// The text "(now <version>)" after the version to pin, if it differs from the current pin (empty otherwise).
fn pin_before(decision: &Decision) -> String {
    let before = decision.current.clone().unwrap_or_default();
    if !before.is_empty() && before != decision.version {
        msg!("init.pin_before", "（現在は {before}）", before = before)
    } else {
        String::new()
    }
}

/// The items of stage 3: the version pin (whether conf.d is written) and the installation (no mise, already installed,
/// or installed with mise install).
fn print_pin_items(view: &View, decision: &Decision) {
    if decision.pin_changed() {
        view.item(
            Mark::Write,
            &msg!(
                "init.pin_write",
                "{conf_d} に書く: {tool} = {version}{before}",
                conf_d = pin::CONF_D,
                tool = pin::TOOL,
                version = decision.version,
                before = pin_before(decision)
            ),
        );
    } else {
        view.item(
            Mark::Pass,
            &msg!(
                "init.pin_keep",
                "{conf_d} は変わらない: {tool} = {version}",
                conf_d = pin::CONF_D,
                tool = pin::TOOL,
                version = decision.version
            ),
        );
    }
    if decision.mise.is_none() {
        view.item(
            Mark::Problem,
            &msg!(
                "init.plan_no_mise",
                "インストール: mise が無い（{mise_help}）。mise をインストールしてから、もう一度実行する",
                mise_help = pin::mise::mise_help()
            ),
        );
    } else if decision.env_ready {
        view.item(
            Mark::Pass,
            &msg!(
                "init.plan_installed",
                "インストール: {tool}@{version} はインストール済み",
                tool = pin::TOOL,
                version = decision.version
            ),
        );
    } else {
        view.item(
            Mark::Write,
            &msg!(
                "init.plan_install",
                "インストール: mise install {tool}@{version} を実行する",
                tool = pin::TOOL,
                version = decision.version
            ),
        );
    }
}

/// The ending of `--dry`: what was not written, the paths that a run without `--dry` would stage, and the exit code (1 if anything
/// would be written).
pub(super) fn dry_end(
    decision: &Decision,
    ledger: &Ledger,
    plan: &sync::plan::Plan,
    preview: Option<&template::plan::Plan>,
) -> i32 {
    println!();
    let seeds_todo = preview.is_some_and(template::plan::Plan::has_diff);
    let todo =
        decision.config_missing || decision.pin_changed() || !decision.env_ready || plan.has_diff() || seeds_todo;
    let stage = planned_stage(decision, ledger, plan, preview);
    if !stage.is_empty() {
        println!(
            "{}",
            msg!(
                "init.dry_stage",
                "書くときは、init が次のパスを git add でステージする（置いた・書き換えた・消したファイル。commit はしない）:"
            )
        );
        for rel in &stage {
            println!("  {rel}");
        }
        println!();
    }
    if todo {
        for line in super::documents::unchecked() {
            println!("{line}");
        }
    }
    println!("{}", msg!("init.dry_only", "--dry なので何も書いていない。"));
    i32::from(todo)
}

/// The paths a run without `--dry` would stage, from the plans before anything is written (sorted, without duplicates). The
/// ones that exist only after writing are included; the paths that are unchanged are not (a run stages them too, but it has
/// nothing to add there).
fn planned_stage(
    decision: &Decision,
    ledger: &Ledger,
    plan: &sync::plan::Plan,
    preview: Option<&template::plan::Plan>,
) -> BTreeSet<String> {
    let mut stage: BTreeSet<String> = sync::stage::planned_paths(ledger, plan).into_iter().collect();
    if decision.pin_changed() {
        stage.insert(pin::CONF_D.to_string());
        stage.insert(pin::PATH.to_string());
    }
    if decision.config_missing {
        stage.insert(config::load::CONFIG_REL.to_string());
    }
    if let Some(preview) = preview.filter(|preview| preview.has_diff()) {
        stage.extend(template::output::report::stage_paths(preview));
    }
    stage
}
