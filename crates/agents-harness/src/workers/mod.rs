//! `harness workers`: the Worker manager. An Organizer adds and removes Worker panes within the range of the settings
//! (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする, src/agents_harness/docs/multi-agent.md#起動の形).
//!
//! It handles clones and tmux only. A Worker is a pane in the Organizer's tmux session whose agent works in a clone next to the Organizer's (`<name><number>`).
//! `add` and `remove` take the same stops as `restart` toward another pane, and all of them stop even with `--check`: the side that typed it is an Organizer; the tmux server `TMUX` names
//! is the one that started the session; the agent found is in the pane `TMUX_PANE` names; the config is the same as HEAD (for the flags). `list` only reads, so it does not need to be an Organizer.
//!
//! The work is split by what changes together. `limits` is the range and the decisions that depend only on counts, `worker_panes` (at the crate root) talks to tmux and finds the Worker panes,
//! `spawn` opens one pane (also used by `start`), `add` and `remove` are the two operations (`open` opens a clone that is there; `pane_steps` is what `add` and `open` share), and this module holds the arguments, the context they share, and `list`.

pub mod add;
pub mod files;
pub mod limits;
pub mod open;
mod open_source;
mod open_view;
mod pane_steps;
mod phase;
mod previous;
mod profiles;
pub mod remove;
mod request;
pub mod set;
pub mod spawn;
pub mod trust;

use std::path::PathBuf;

use crate::config;
use crate::config::committed::config_changed;
use crate::msg;
use crate::own_agent::current_pane;
use crate::pane_caller::{from_pane, require_organizer, shown};
use crate::process::tmux::{Tmux, here, tmux_session};
use crate::restart::pinned::not_pinned;
use crate::role::ORGANIZER;
use crate::tmux_server::current_role;
use crate::worker_clone::{clones_parent, repo_name};

use crate::worker_panes::find_workers;
use limits::read_limits;
use request::{Request, read_request};

pub fn description() -> String {
    msg!(
        "workers.help",
        "Organizer が Worker のペインを、設定の最小と最大の範囲で足し引きする。

    harness workers list                          今の Worker と数を、最小と最大と並べて出す
    harness workers add [--agent claude|codex]    Worker の clone を用意し、ペインを作って Worker を起動する
    harness workers remove --worker <番号>        指した Worker のエージェントを終わらせ、そのペインを閉じる
    harness workers set --worker <番号> [--model <名前>] [--effort <段階>]
                                                  動いている Worker のモデルと effort を、ペインを建て直さずに、そのセッションだけ替える
    harness workers open --worker <番号> --resume [<会話の id>] [--agent claude|codex]
                                                  在る clone（担当の途中の clone など）のペインを、前の会話を続けて開く
    harness workers open --worker <番号> --new [--agent claude|codex]
                                                  同じ clone を、新しい会話で開く
    harness workers add --check                   何をするかを出して何もしない（remove・set・open も同じ）

範囲は設定の `[launch]` の min_workers（既定 2）と max_workers（既定 4）。最大を超える add と、最小を割る remove は止める。
1 つの window に置く Worker のペインは 4 つまでで、5 つ目からは次の window に置く。起動の行は commit した設定の `[launch]`
（worker_flags。--agent codex は codex_worker_flags）から組む。add は、clone を用意した後、ペインを開く前に、worker_copy_files のファイルを Organizer の clone から写す。remove は、エージェントが busy か waiting のとき、clone に commit
していない変更かどの remote にも無い commit があるときに止め、clone は消さない。add・remove・set・open は Organizer のペインから打つ
（→ {ref:src/agents_harness/docs/multi-agent.md#起動の形}）。

open は、全部のセッションが終わった後など、ペインが無くなった clone を開き直す（clone は用意せず、在る clone だけ。ペインの数は add と同じ範囲と置き場で数える）。--resume か --new のどちらか 1 つを必ず付ける。
続けない方がよい会話（最後の操作が事故の原因だった会話など）は --new を選ぶ。--resume は、~/.claude/projects/ の下の、その clone の project のディレクトリの会話の記録（<id>.jsonl）のうち、最後に書いたものを開き
（tmux のサーバが終わると Claude Code は自分のセッションの記録を消すので、会話の記録が残る。--check が候補を新しい順に並べる）、会話の id を書けばそれを開く（形は UUID だけ。その clone の project のディレクトリに会話の記録が無ければ止める）。
--check は、候補の一覧・開く会話・担当の記録が持つ会話との一致・起動の行を出す。clone で生きているセッションが在るとき・同じ番号のペインが在るときは止める。Codex の Worker は --new だけ。

set は、`/model` の選択画面と `/effort` の目盛りへキーを打って、値をこのセッションだけに使う（`/model <名前>` の形は、ユーザの既定のモデルを書き換えるので使わない）。--model と --effort の両方を
省くと、設定の `[launch]` の worker_odd_* / worker_even_* のうち、その番号のものを当てる。担当が作業中か受け入れ待ちのとき・入力欄に文が在るとき・idle でないときは、送らず理由を出して終了コード 1。
Codex の Worker は対象の外。"
    )
}

/// What the three operations share: the pane they were typed in, the tmux session (its id) and server, and the Organizer's clone with its name and parent directory.
pub struct Ctx {
    pub pane: String,
    pub session: String,
    pub tmux: Tmux,
    pub root: PathBuf,
    pub name: String,
    pub parent: PathBuf,
}

pub(crate) fn refuse(message: &str) -> i32 {
    eprintln!("workers: {message}");
    1
}

/// The reason to stop if the side that ran `workers add` or `workers remove` is not an Organizer. The sentence names `workers`, not the restart that the same role check serves.
fn check_caller_role(caller_role: &str) -> Result<(), String> {
    require_organizer(caller_role, || {
        msg!(
            "workers.only_by_role",
            "workers の add・remove・set・open を打てるのは {by_role} のペインだけ（このペインの役割は {shown}）",
            by_role = ORGANIZER,
            shown = shown(caller_role)
        )
    })
}

/// The context, or the reason to stop. `organizer_only` is whether the side that typed it must be an Organizer. The stops are in the order `restart` takes them.
fn context(args: &[String], organizer_only: bool) -> Result<Ctx, String> {
    let root = config::repo_root::root();
    if let Some(problem) = not_pinned(root, "workers", args) {
        return Err(problem);
    }
    let running = from_pane(current_pane()?)?;
    if organizer_only {
        check_caller_role(&current_role())?;
        // The range is read from the working tree's settings, so an uncommitted lower minimum would let `remove` go below the committed one (`add` also needs the committed
        // `[launch]` for the flags, and stops again there).
        if let Some(changed) = config_changed(root) {
            return Err(msg!(
                "workers.config_uncommitted",
                "workers は [launch] の min_workers と max_workers を読むところだが、{changed}。commit してから打つ",
                changed = changed
            ));
        }
    }
    let pane = running.pane;
    let unknown = || {
        msg!(
            "workers.own_pane_unknown",
            "このペイン（{pane}）を tmux から引けない",
            pane = pane
        )
    };
    let own_ref = here().pane_ref(&pane)?.ok_or_else(unknown)?;
    let session = here().query(&pane, "#{session_id}")?.ok_or_else(|| {
        msg!(
            "workers.session_unknown",
            "ペイン {pane}（{own_ref}）の tmux セッションを引けない",
            pane = pane,
            own_ref = tmux_session(&own_ref)
        )
    })?;
    Ok(Ctx {
        session,
        pane,
        tmux: crate::worker_panes::tmux(Vec::new()),
        root: root.to_path_buf(),
        name: repo_name(root),
        parent: clones_parent(root).to_path_buf(),
    })
}

/// `workers list`: the number of Workers with the minimum and the maximum, and a line for each Worker.
fn list(ctx: &Ctx) -> i32 {
    let workers = match find_workers(&ctx.tmux, &ctx.session, &ctx.parent, &ctx.name) {
        Ok(workers) => workers,
        Err(problem) => return refuse(&problem),
    };
    let limits = match read_limits() {
        Ok(limits) => msg!(
            "workers.list_limits",
            "最小 {min}・最大 {max}",
            min = limits.min,
            max = limits.max
        ),
        Err(problem) => problem,
    };
    println!(
        "{}",
        msg!(
            "workers.list_head",
            "Worker: 今 {count} 個（{limits}）",
            count = workers.len(),
            limits = limits
        )
    );
    let profiles = profiles::profile_lines(&workers);
    for worker in &workers {
        let agent = worker.agent.map_or_else(
            || msg!("workers.list_no_agent", "エージェントなし"),
            |(pid, name)| msg!("workers.list_agent", "{name}（pid {pid}）", name = name, pid = pid),
        );
        let status = remove::agent_status(worker.agent).map_or_else(|| "-".to_string(), |status| status.to_string());
        println!(
            "  {}",
            msg!(
                "workers.list_row",
                "Worker {number}: ペイン {pane}・window {window}・{agent}・状態 {status}・{clone}",
                number = worker.number,
                pane = worker.pane,
                window = worker.window_name,
                agent = agent,
                status = status,
                clone = worker.clone.display()
            )
        );
        if let Some(line) = profiles.get(&worker.number) {
            println!("    {line}");
        }
    }
    0
}

/// The entry of `harness workers`.
pub fn main(args: &[String]) -> i32 {
    let request = match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            return 0;
        }
        Ok(request) => request,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    let ctx = match context(args, !matches!(request, Request::List)) {
        Ok(ctx) => ctx,
        Err(problem) => return refuse(&problem),
    };
    match request {
        Request::List | Request::Help => list(&ctx),
        Request::Add { agent, check } => add::add(&ctx, &agent, check),
        Request::Remove { number, check } => remove::remove(&ctx, number, check),
        Request::Open {
            number,
            agent,
            mode,
            check,
        } => open::open(&ctx, number, &agent, &mode, check),
        Request::Set {
            number,
            model,
            effort,
            check,
        } => set::set(&ctx, number, model, effort, check),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_organizer_may_add_or_remove_and_the_sentence_names_workers() {
        assert!(check_caller_role(ORGANIZER).is_ok());
        // Failing examples: a Worker, an unknown role and no role.
        for role in ["worker", "other", ""] {
            let problem = check_caller_role(role).unwrap_err();
            assert!(problem.contains("workers の add・remove・set"), "{role:?}: {problem}");
            assert!(!problem.contains("再起動"), "{role:?}: {problem}");
        }
    }
}
