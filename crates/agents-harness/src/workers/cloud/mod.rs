//! The Workers that run in cloud sessions of Claude Code: `workers add --cloud`, `workers remove` for one, and their lines of `workers list`
//! (→ docs/decisions/restart.md#クラウドの-worker-は-workers-add---cloud-がセッションを起動してこのマシンに記録する).
//!
//! There is no pane and no clone on this machine: a cloud Worker is a record. The first message of the session is built here from the harness's own sentence, so that a commit cannot change what an allowed command sends.

pub mod records;

use std::path::Path;

use crate::cloud_check::core::lines::view_address;
use crate::cloud_check::io::claude::{logged_in, quoted, start};
use crate::launch::role_rel;
use crate::role::WORKER;
use crate::tasks::core::flow::{Flow, obstacle, obstacle_why};
use crate::tasks::io::github::{ability, committed_setting};
use crate::{msg, msg_in};

use super::limits::{check_add_cloud, read_cloud_limit};
use super::{Ctx, refuse};
use records::{Record, Records, next_name};

/// `workers add --cloud`.
pub fn add(ctx: &Ctx, checking: bool) -> i32 {
    match run_add(ctx, checking) {
        Ok(()) => 0,
        Err(problem) => refuse(&problem),
    }
}

/// The first message of the session: what makes it a Worker.
fn first_text(name: &str, role: &str) -> String {
    let lang = crate::tasks::cli::session::message_language();
    msg_in!(
        lang,
        "workers.cloud_first_text",
        "あなたは、このリポジトリのクラウドのセッションで動く Worker（名前 {name}）です。{role} を読み、その役割に従います。このセッションには担当の記録と harness message が無い（Organizer のマシンにある）ので、harness tasks と harness message は使いません。割り当ては、このセッションへの次のメッセージで届きます。それまで何も変えずに待ちます。",
        name = name,
        role = role
    )
}

/// What a cloud session needs and this repository does not have, or the `claude` to start.
fn requirements(ctx: &Ctx, role: &str) -> Result<std::path::PathBuf, String> {
    if committed_setting(&ctx.root)?.flow != Flow::Pr {
        return Err(msg!(
            "workers.cloud_push_flow",
            "クラウドの Worker は PR の形だけで使える。設定 [tasks] flow が push である"
        ));
    }
    if let Some(blocked) = obstacle(&ability(&ctx.root, true)) {
        return Err(msg!(
            "workers.cloud_obstacle",
            "クラウドの Worker は使えない: {why}",
            why = obstacle_why(&blocked)
        ));
    }
    if !ctx.root.join(role).is_file() {
        return Err(msg!(
            "workers.cloud_without_role",
            "役割プロンプト（{role}）が無いので、クラウドのセッションを起動しない",
            role = role
        ));
    }
    logged_in(&ctx.root)
}

fn run_add(ctx: &Ctx, checking: bool) -> Result<(), String> {
    // The maximum is judged first: with the default 0, nothing else is asked of the machine.
    let max = read_cloud_limit()?;
    let records = Records::of(&ctx.root)?;
    let known = records.all()?;
    check_add_cloud(known.len(), max)?;
    let role = role_rel(WORKER, &ctx.root);
    let claude = requirements(ctx, &role)?;
    let name = next_name(&known);
    let text = first_text(&name, &role);
    println!(
        "{}",
        msg!(
            "workers.cloud_plan",
            "追加するクラウドの Worker: {name}（claude --cloud、model sonnet）\n最初に送る文: {text}",
            name = name,
            text = text
        )
    );
    if checking {
        println!("\n{}", msg!("workers.checked", "--check なので何もしていない。"));
        return Ok(());
    }
    records.prepare()?;
    let started = start(&claude, &ctx.root, &text, &format!("{}-{name}", ctx.name))?;
    let Some((address, session)) = view_address(&started.output).filter(|_| started.ok) else {
        return Err(msg!(
            "workers.cloud_start_failed",
            "クラウドのセッションを起動できなかったので、記録していない。セッションが作られている場合は、人がブラウザ（claude.ai/code）で削除する。claude の出力:\n{output}",
            output = quoted(&started.output)
        ));
    };
    let record = Record {
        name: name.clone(),
        session,
        address: address.clone(),
    };
    records.write(&record).map_err(|why| {
        msg!(
            "workers.cloud_unrecorded",
            "クラウドのセッションは起動したが、記録できなかった: {why}。人がブラウザで {address} を開いて削除する",
            why = why,
            address = address
        )
    })?;
    println!(
        "\n{}",
        msg!(
            "workers.cloud_added",
            "クラウドの Worker {name} を追加した（{address}）。",
            name = name,
            address = address
        )
    );
    Ok(())
}

/// `workers remove --worker cloud-<n>`. It needs no sign-in and no maximum, so that a record can always be forgotten.
pub fn remove(ctx: &Ctx, name: &str, checking: bool) -> i32 {
    match run_remove(&ctx.root, name, checking) {
        Ok(()) => 0,
        Err(problem) => refuse(&problem),
    }
}

fn run_remove(root: &Path, name: &str, checking: bool) -> Result<(), String> {
    let records = Records::of(root)?;
    let record = records
        .all()?
        .into_iter()
        .find(|record| record.name == name)
        .ok_or_else(|| {
            msg!(
                "workers.cloud_unknown",
                "クラウドの Worker {name} の記録が無い（harness workers list で確認する）",
                name = name
            )
        })?;
    println!(
        "{}",
        msg!(
            "workers.cloud_plan_remove",
            "削除するクラウドの Worker: {name}。このマシンの記録を消すだけで、セッションそのものは残る。人がブラウザで {address} を開いて、archive するか削除する。",
            name = name,
            address = record.address
        )
    );
    if checking {
        println!("\n{}", msg!("workers.checked", "--check なので何もしていない。"));
        return Ok(());
    }
    records.forget(name)?;
    println!(
        "\n{}",
        msg!(
            "workers.cloud_removed",
            "クラウドの Worker {name} の記録を消した。",
            name = name
        )
    );
    Ok(())
}

/// The lines of `workers list` about the cloud Workers. None while the maximum is 0 and there is no record, which leaves the list as it was before cloud Workers.
pub fn list_lines(root: &Path) -> Vec<String> {
    let max = read_cloud_limit();
    let records = match Records::of(root).and_then(|records| records.all()) {
        Ok(records) => records,
        Err(problem) => return vec![problem],
    };
    if records.is_empty() && max == Ok(0) {
        return Vec::new();
    }
    let limit = match max {
        Ok(max) => msg!("workers.cloud_list_limit", "最大 {max}", max = max),
        Err(problem) => problem,
    };
    let head = msg!(
        "workers.cloud_list_head",
        "クラウドの Worker: 今 {count} 個（{limit}）",
        count = records.len(),
        limit = limit
    );
    std::iter::once(head)
        .chain(records.iter().map(|record| {
            let row = msg!(
                "workers.cloud_list_row",
                "Worker {name}: クラウドのセッション・{address}",
                name = record.name,
                address = record.address
            );
            format!("  {row}")
        }))
        .collect()
}
