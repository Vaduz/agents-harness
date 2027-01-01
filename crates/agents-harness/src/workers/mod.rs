//! `harness workers`: the Worker manager. An Organizer adds and removes Worker panes within the range of the settings
//! (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする, src/agents_harness/docs/sessions.md#worker-の数).
//!
//! It handles clones and tmux only. A Worker is a pane in the Organizer's tmux session whose agent works in a clone next to the Organizer's (`<name><number>`).
//! `add` and `remove` take the same stops as `restart` toward another pane, and all of them stop even with `--check`: the side that typed it is an Organizer; the tmux server `TMUX` names
//! is the one that started the session; the agent found is in the pane `TMUX_PANE` names; the config is the same as HEAD (for the flags). `list` only reads, so it does not need to be an Organizer.
//!
//! The work is split by what changes together. `limits` is the range and the decisions that depend only on counts, `worker_panes` (at the crate root) talks to tmux and finds the Worker panes,
//! `spawn` opens one pane (also used by `start`), `add` and `remove` are the two operations (`open` opens a clone that is there; `pane_steps` is what `add` and `open` share), and this module holds the arguments, the context they share, and `list`.

pub mod add;
pub mod cloud;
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
        "Worker のペインを追加・削除・開き直し、動いている Worker のモデルと effort を変える。

    harness workers list
    harness workers add [--agent claude|codex] [--check]
    harness workers add --cloud [--check]
    harness workers remove --worker <番号|cloud-番号> [--check]
    harness workers open --worker <番号> --resume [<会話の id>] [--agent claude|codex] [--check]
    harness workers open --worker <番号> --new [--agent claude|codex] [--check]
    harness workers set --worker <番号> [--model <名前>] [--effort <段階>] [--check]

使う設定:
- `[launch]` の min_workers（既定 2）と max_workers（既定 4）が Worker の数の範囲。
- 1 つのウィンドウに置く Worker のペインは 4 つまでで、超える分は次のウィンドウに置く。
- 起動の行は `[launch]` の worker_flags（`--agent codex` は codex_worker_flags）から作る。
- add と open は、ペインを開く前に、`[launch]` の worker_copy_files のファイルを Worker の clone にコピーする。
- add と open は、起動の後にペインの画面を最大 45 秒読み、信頼の画面で止まったかを出力する。
- add と open は、clone の固定したバージョンが v2.39.0 より古ければ、ペインを開かない。
- add・remove・set・open は、Organizer のペインから実行する。設定のファイルに commit していない変更があれば実行しない。

クラウドの Worker（claude.ai のクラウドのセッション）:
- `[launch]` の max_cloud_workers（既定 0）が数の上限。min_workers と max_workers は、このマシンの Worker だけを数える。
- add --cloud は、クラウドのセッションを 1 つ起動して（model は sonnet）、このマシンに記録する。名前は cloud-1 の形。
- add --cloud は、claude.ai のログイン、GitHub の origin、PR の形（[tasks] flow）が要る。
- remove --worker cloud-1 は記録を消すだけで、セッションは残る。表示されたアドレスを人がブラウザで開いて、archive するか削除する。
- 割り当てと報告は、harness tasks を使う（harness tasks --help）。harness start は、クラウドの Worker を扱わない。

サブコマンド:
    list     Worker の一覧と数を、最小と最大と一緒に表示する。クラウドの Worker があるか上限が 1 以上なら、それも表示する。
    add      Worker の clone を用意し、ペインを作って Worker を起動する。
    remove   Worker のエージェントを終了させて、ペインを閉じる。clone は残す。
    open     ペインの無い clone を開き直す。新しい clone は作らない。
    set      動いている claude の Worker のモデルと effort を、そのセッションだけ変える。

止める条件:
- add は最大を超えるとき、remove は最小を下回るときに止まる。
- remove は、エージェントが busy か waiting のとき、状態を読めない claude のエージェントのとき、clone に commit していない変更かどの remote にも無い commit があるときに止まる。
- open は、最大を超えるとき、同じ番号のペインがあるとき、clone で生きているセッションがあるときに止まる。
- set は、担当が作業中か報告済みのとき、入力欄に文字があるか入力欄を読めないとき、セッションが idle でないときなどに、キーを送らずに止まる。

open の会話:
- --new は新しい会話で開く。続けない方がよい会話があるときに使う。Codex の Worker は --new だけ。
- --resume は、その clone の会話の記録（`~/.claude/projects/` の下の `<id>.jsonl`）のうち、最後に書かれたものを開く。
- --resume <会話の id> は、指定した会話を開く。id は小文字の UUID で、その clone の記録が必要。
- clone のパスを前に別のリポジトリが使っていたとき、id の無い --resume は、このリポジトリの記録にある会話だけを選ぶ。
- --check は、候補を新しい順に表示し、担当の記録が持つ会話と一致するかも表示する。

set の値:
- --model と --effort を両方省くと、`[launch]` の worker_odd_* か worker_even_* のうち、番号に対応する値を使う。
- `/model` と `/effort` の画面を操作して、このセッションだけに値を使う。ユーザの既定のモデルは変えない。
- 画面が閉じたと確認できなければ、終了コード 1 で終わる。そのペインには何も入力せず、画面を見る。
- `harness restart --closed` は、`/clear` を送った後に、この設定の値を Worker に適用する。

オプション:
    --cloud      add で、このマシンのペインでなくクラウドのセッションを起動する
    --check      予定を表示するだけで何もしない（list には使えない）
    -h, --help   この説明を表示する

終了コード:
    0  成功した。--check では止める理由が無い
    1  止める理由がある、または失敗した
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/sessions.md#worker-の数} を参照。"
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
            "このペインの役割は {shown} なので、workers の add・remove・set・open は実行できない。{by_role} のペインで実行する",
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
                "workers は [launch] の Worker の数の設定を使うが、{changed}。commit してから実行し直す",
                changed = changed
            ));
        }
    }
    let pane = running.pane;
    let unknown = || {
        msg!(
            "workers.own_pane_unknown",
            "このペイン（{pane}）の情報を tmux から取得できない",
            pane = pane
        )
    };
    let own_ref = here().pane_ref(&pane)?.ok_or_else(unknown)?;
    let session = here().query(&pane, "#{session_id}")?.ok_or_else(|| {
        msg!(
            "workers.session_unknown",
            "ペイン {pane}（{own_ref}）の tmux セッションを取得できない",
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
                "Worker {number}: ペイン {pane}・ウィンドウ {window}・{agent}・状態 {status}・{clone}",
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
    for line in cloud::list_lines(&ctx.root) {
        println!("{line}");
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
        Request::AddCloud { check } => cloud::add(&ctx, check),
        Request::RemoveCloud { name, check } => cloud::remove(&ctx, &name, check),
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
