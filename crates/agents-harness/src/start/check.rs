//! The output of `--check`: the clones to prepare, the existing clones, the clones without the role prompt, the values passed to the layout, and the panes to open.
//!
//! `--check` writes not a single byte, and ends after printing the clones to prepare and the panes to start (the same "enumerate before writing" form as sync and init).

use std::path::{Path, PathBuf};

use super::Setup;
use super::check_web::print_web;
use super::clones::{lacking_role, missing_roles};
use super::layout::panes;
use crate::launch::SLOTS;
use crate::msg;

/// Prints the paths one per line, under the line that gives their count.
pub(super) fn print_paths(heading: String, paths: &[&Path]) {
    println!("  {heading}");
    for path in paths {
        println!("    {}", path.display());
    }
}

/// The files of `[launch] worker_copy_files` that would be copied into each Worker clone, in the same form as a real run (no file is written, and no contents are read out).
fn print_copies(setup: &Setup) {
    let Ok(files) = crate::workers::files::read_files() else {
        return;
    };
    let lines: Vec<String> = setup
        .workers
        .iter()
        .chain(setup.added.iter().map(|(_, clone)| clone))
        .flat_map(|clone| {
            crate::workers::files::sync(setup.root, clone, &files, false)
                .into_iter()
                .filter_map(|entry| crate::workers::files::line(clone, &entry, false))
                .collect::<Vec<_>>()
        })
        .collect();
    if lines.is_empty() {
        return;
    }
    println!(
        "  {}",
        msg!(
            "start.plan_copy",
            "Worker の clone にコピーする追跡しないファイル（[launch] の worker_copy_files）"
        )
    );
    for text in lines {
        println!("    {text}");
    }
}

/// Prints the warning about the harness's files that are not committed, and what would be copied into the clones to prepare.
fn print_uncommitted(setup: &Setup, clones_to_prepare: bool) {
    let (changed, new) = super::uncommitted::changed(setup.root);
    if changed.is_empty() {
        return;
    }
    println!("  {}", super::uncommitted::warning(&changed, &[]));
    if clones_to_prepare && !new.is_empty() {
        println!(
            "  {}",
            msg!(
                "start.plan_give",
                "用意する clone には、HEAD に無いハーネスのファイル {count} 件をコピーする（.git/info/exclude に書く）",
                count = new.len()
            )
        );
    }
}

/// Prints the existing clones that lack the wiring of the guard, under the line that gives their count. Returns whether there are any.
fn print_without_wiring(setup: &Setup) -> bool {
    let without_wiring = super::wiring::lacking(setup);
    let clones: Vec<&Path> = without_wiring.iter().map(|(clone, _)| clone.as_path()).collect();
    print_paths(
        msg!(
            "start.plan_without_wiring",
            "設定ファイルを持たない clone: {count} 件（まだ無い clone は origin の内容で決まるので、ここでは確認しない）",
            count = clones.len()
        ),
        &clones,
    );
    !clones.is_empty()
}

/// `--check`: prints what would be done, and returns without writing. Returns 1 when a clone lacks the role prompt.
///
/// It only lists, but the exit code also shows that, as it stands, the launch will not happen.
pub(super) fn run_check(setup: &Setup, passthrough: &[String]) -> i32 {
    let added: Vec<PathBuf> = setup.added.iter().map(|(_, clone)| clone.clone()).collect();
    let mut without_role_owned = missing_roles(&setup.workers, &setup.layout, &setup.role);
    without_role_owned.extend(lacking_role(&added, &setup.role));
    let without_role: Vec<&Path> = without_role_owned.iter().map(PathBuf::as_path).collect();
    let (existing, to_clone): (Vec<&Path>, Vec<&Path>) = setup
        .workers
        .iter()
        .chain(added.iter())
        .map(PathBuf::as_path)
        .partition(|worker| worker.is_dir());
    println!("{}", msg!("start.plan", "これからやること"));
    println!(
        "  {}",
        msg!("start.plan_layout", "読む配置: {path}", path = setup.layout_path)
    );
    print_paths(
        msg!(
            "start.plan_to_clone",
            "用意する clone: {count} 件",
            count = to_clone.len()
        ),
        &to_clone,
    );
    print_paths(
        msg!(
            "start.plan_existing",
            "すでにある clone: {count} 件（変更しない）",
            count = existing.len()
        ),
        &existing,
    );
    print_paths(
        msg!(
            "start.plan_without_role",
            "役割プロンプトを持たない clone: {count} 件（まだ無い clone は origin の内容で決まるので、ここでは確認しない）",
            count = without_role.len()
        ),
        &without_role,
    );
    let lacking_wiring = print_without_wiring(setup);
    let old_pins = super::stale_pin::print_plan(setup);
    print_uncommitted(setup, !to_clone.is_empty());
    if !added.is_empty() {
        print_paths(
            msg!(
                "start.plan_added",
                "配置が Worker のペインを書いていないので、tmuxp の後に min_workers の数の Worker を追加する: {count} 件",
                count = added.len()
            ),
            &added.iter().map(PathBuf::as_path).collect::<Vec<_>>(),
        );
    }
    super::worker_lines::print(setup);
    if let Some(note) = super::exec::legacy_note(setup) {
        println!("  {note}");
    }
    print_copies(setup);
    println!("  {}", msg!("start.plan_env", "配置に渡す値"));
    let names = ["AGENT_REPO_ROOT", "AGENT_REPO_NAME", "AGENT_HARNESS_DIR"]
        .into_iter()
        .chain(SLOTS.iter().map(|slot| slot.env));
    for name in names {
        println!("    {name}={}", setup.env.get(name).map_or("", String::as_str));
    }
    println!(
        "  {}",
        msg!(
            "start.plan_panes",
            "開くペイン（ディレクトリを書いていないペインには、どこの指定を使うかを付ける）"
        )
    );
    for opening in panes(&setup.layout, &setup.env, setup.root) {
        let command = if opening.command.is_empty() {
            msg!("start.shell_only", "シェルだけ（コマンドなし）")
        } else {
            opening.command
        };
        println!("    {}  {}: {command}", opening.name, opening.place);
    }
    let web_stops = setup.web.is_some_and(|port| print_web(setup, port, passthrough));
    let notes = [super::exec::left_behind_note(), super::boot_cleanup::check_note()];
    for note in notes.into_iter().flatten() {
        println!("  {note}");
    }
    let mut tail = format!("\n{}", msg!("start.checked", "--check なので何もしていない。"));
    if !without_role.is_empty() {
        tail.push_str(&msg!(
            "start.checked_without_role",
            "役割プロンプトを持たない clone があるので、--check を外して実行すると tmux を起動せずに終了する。"
        ));
    }
    if lacking_wiring {
        tail.push_str(&msg!(
            "start.checked_without_wiring",
            "設定ファイルを持たない clone があるので、--check を外して実行すると tmux を起動せずに終了する。"
        ));
    }
    tail.push_str(&super::stale_pin::checked_note(old_pins));
    println!("{tail}");
    i32::from(!without_role.is_empty() || lacking_wiring || old_pins || web_stops)
}
