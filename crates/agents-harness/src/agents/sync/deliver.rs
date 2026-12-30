//! The two ways a run delivers: the plain sync (`sync_tree()`, which makes the files match the running executable's bundle)
//! and `sync --to <tag>` (`retarget()`, which changes the pinned version first).

use std::path::Path;

use super::plan::{diff, render};
use super::version::handover;
use super::{apply, check_only, list_separator, next, repair, seeds, stage};
use crate::{delivery, i18n, msg, pin};

/// Make the delivered files and the wiring match the bundle of the running executable. Returns the exit code.
pub(super) fn sync_tree(root: &Path, checking: bool) -> i32 {
    let ledger = match delivery::list::ledger() {
        Ok(ledger) => ledger,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let plan = match diff::plan_sync(root, &ledger, i18n::language::repository_in(root)) {
        Ok(plan) => plan,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    // With --check nothing is staged; the paths a run without it would stage are listed, as `init --dry` does.
    let stage = if checking {
        stage::paths_to_stage(root, &ledger, &plan)
    } else {
        Vec::new()
    };
    render::render(&plan, checking, &msg!("sync.plan_head", "これから触るもの"), &stage);
    if checking {
        return i32::from(plan.delivered_diff());
    }
    if !plan.has_diff() {
        println!();
        let pending = stage::uncommitted_records(root);
        if pending.is_empty() {
            println!("{}", msg!("sync.no_diff", "差は無かった。"));
            return 0;
        }
        // Even if nothing delivered differs, commit the records rewritten by sync --to and init.
        println!(
            "{}",
            msg!(
                "sync.no_diff_records",
                "ハーネスのファイルとフックの設定に差は無かった。{records} に commit していない変更がある。",
                records = pending.join(&list_separator())
            )
        );
        println!();
        let staged = stage::stage_in_index(root, &pending);
        next::print_next_steps(root, &pending, &staged, &seeds::of(root), false, &[]);
        return 0;
    }
    // A change of only the executable bit leaves the content the same, so the trust hash does not change.
    let wiring = next::CODEX_WIRING.to_string();
    let codex_hooks =
        plan.create.contains(&wiring) || plan.overwrite.iter().any(|item| item.rel == wiring && !item.mode_only);
    let hooks_wrote = match apply::apply(root, &ledger, &plan) {
        Ok(wrote) => wrote,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    println!();
    apply::report_applied(&plan, hooks_wrote);
    let paths = stage::stage_paths(root, &ledger, &plan);
    let staged = stage::stage_in_index(root, &paths);
    let stale_launch = next::stale_launch_paths(root, &ledger, &plan);
    println!();
    // After `apply`: it deletes the retired copies of seeds, which changes what `template apply` would do.
    next::print_next_steps(root, &paths, &staged, &seeds::of(root), codex_hooks, &stale_launch);
    if !plan.blocked.is_empty() {
        println!(
            "{}",
            msg!(
                "sync.blocked_left",
                "  書けなかったもの {count} 件は、上の一覧を確認して手動で片付ける（sync は中身を削除しない）",
                count = plan.blocked.len()
            )
        );
        return 1;
    }
    0
}

/// `sync --to <tag>`. Install with mise, rewrite conf.d, and hand over to the sync of that version to make things match
/// (→ docs/distribution.md#バージョンアップ).
///
/// If it cannot install, it writes nothing. Whether it is installed is checked by `pin::mise::ensure_installed` in the location
/// (the github backend's mise install goes to fetch for a v-prefixed pin even if it is installed; →
/// docs/decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない).
///
/// The tag is first normalized to the written form (`pin::version::tag_form`) and then used for output, the --check comparison,
/// installation, and writing. A pin of the same version in a different written form is rewritten (--check gives 1;
/// → docs/decisions/sync.md#confd-の固定のバージョンは-tag-の名前v-付きにそろえて書く).
pub(super) fn retarget(root: &Path, tag: &str, checking: bool) -> i32 {
    // A prerelease version cannot be used for a pin (stops even with --check, before launching mise; →
    // docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む).
    if let Some(why) = pin::version::prerelease_refusal(tag) {
        eprintln!(
            "{}",
            msg!("sync.nothing_written", "{why}（何も書いていない）", why = why)
        );
        return 1;
    }
    let tag = pin::version::tag_form(tag);
    let tag = tag.as_str();
    // Read before anything is written: a record that cannot be repaired stops the run with the pin as it was.
    let repair = match repair::plan(root).transpose() {
        Ok(repair) => repair,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let fixed = pin::files::read_version(root);
    println!("{}", msg!("sync.pin_head", "バージョンの固定"));
    let before = if pin::files::has_conflict_mark(root) {
        msg!("sync.pin_marked", "衝突のマーカーあり")
    } else {
        fixed
            .as_deref()
            .filter(|fixed| !fixed.is_empty())
            .map_or_else(|| msg!("sync.pin_none", "無し"), str::to_string)
    };
    println!("  {}: {before} → {tag}", pin::CONF_D);
    println!(
        "{}",
        msg!(
            "sync.pin_plan",
            "  {tool}@{tag} を mise でインストールしてから、そのバージョンでハーネスのファイルとフックの設定を一致させる",
            tool = pin::TOOL,
            tag = tag
        )
    );
    if let Some(repair) = &repair {
        println!(
            "{}",
            msg!(
                "sync.record_repair",
                "  {pin_file}: 衝突のマーカーがあるので、衝突の両側にある項目だけで書き直す（片側だけの {count} 件は一覧から外し、ファイルはこの書き直しでは削除しない）",
                pin_file = pin::PATH,
                count = repair.one_sided.len()
            )
        );
        for rel in &repair.one_sided {
            println!("    {rel}");
        }
    }
    if checking {
        println!();
        println!("{}", check_only());
        return i32::from(repair.is_some() || fixed.as_deref() != Some(tag));
    }
    if let Err(why) = pin::mise::ensure_installed(root, tag) {
        eprintln!(
            "{}",
            msg!(
                "sync.install_failed",
                "{tool}@{tag} を mise でインストールできない: {why}（何も書いていない）",
                tool = pin::TOOL,
                tag = tag,
                why = why
            )
        );
        return 1;
    }
    // Before the hand-over: the sync of the pinned version reads the record from disk, and a version before this one cannot
    // read the markers.
    if let Some(repair) = &repair
        && let Err(why) = repair.write(root)
    {
        eprintln!("{why}");
        return 1;
    }
    // Render the leading comment in the language of the target clone's settings (the same language as the delivered documents;
    // → docs/decisions/i18n.md#派生リポジトリに残るファイルの頭の注釈は設定の言語で書く).
    if let Err(err) = pin::files::write_version(root, tag, i18n::language::repository_in(root)) {
        eprintln!("{}", crate::reasons::os_error(&err, &root.join(pin::CONF_D)));
        return 1;
    }
    let before = stage::BeforeHandover::read(root);
    // A sync that failed before it wrote its record says nothing of what it distributes, so nothing is named then: the
    // one-sided entries are in the lines above.
    let name_left = |code: i32| {
        if let Some(repair) = &repair
            && (code == 0 || repair.replaced(root))
        {
            repair.name_left(root);
        }
    };
    if let Some(code) = handover(root, tag, || {}) {
        // Only when that sync succeeded: after a failure it is not known what was written, and the record may list files that
        // were not written (untracked ones would be staged), so the sync handed over to is left to say what to do.
        if code == 0 {
            stage_after_handover(root, &before, repair.is_some());
        }
        name_left(code);
        return code;
    }
    println!();
    let code = sync_tree(root, false);
    name_left(code);
    code
}

/// After `sync --to` handed over to the sync of the pinned version, stage what that sync wrote. The sync it handed over to may be
/// an older version that does not stage by itself, so the files are named from the record (→
/// docs/decisions/sync.md#手で打つ-sync-は届けたファイルを自分でステージするcommit-はしない). A version that stages by itself
/// has staged the same paths, so doing it again changes nothing. `repaired` is true when this run wrote a record with
/// conflict markers anew: the handed-over sync may find nothing to rewrite in it, and it is staged here.
fn stage_after_handover(root: &Path, before: &stage::BeforeHandover, repaired: bool) {
    let mut paths = before.paths_to_stage(root);
    if repaired && !paths.iter().any(|path| path == pin::PATH) {
        paths.push(pin::PATH.to_string());
    }
    let already = stage::staged_count(root, &paths);
    match stage::stage_in_index(root, &paths) {
        // Nothing new was staged: the sync it handed over to staged them itself (or there was nothing to stage). Saying the
        // count again would print a second line for the same files.
        Ok(count) if already == Some(count) => {}
        Ok(count) => println!(
            "{}",
            msg!(
                "sync.handover_staged",
                "固定したバージョンの sync が書いたファイルを、sync --to が git add でステージした（{count} 個のファイル。commit はしていない。上に git add の行が出ていても、実行しなくてよい）",
                count = count
            )
        ),
        Err(why) => {
            println!(
                "{}",
                msg!(
                    "sync.handover_stage_failed",
                    "sync --to の git add が失敗した（{why}）。一部のパスはステージされていることがある。失敗の原因（.git/index.lock など）を取り除いてから、次の行を実行して、配布したファイルと書き換えたファイルをステージする",
                    why = why
                )
            );
            for line in stage::stage_command(&paths).split('\n') {
                println!("  {line}");
            }
        }
    }
}
