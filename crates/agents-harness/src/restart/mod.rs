//! harness restart (→ src/agents_harness/docs/sessions.md#セッションの再起動, docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).
//! An Organizer / Worker session restarts itself in its own pane.
//!
//! Run from inside a session (Bash) as `harness restart` (for usage, see `DESCRIPTION`). A tool for restarting with the new harness and role prompt after the harness
//! version is raised, saving the user the trouble of restarting by hand.
//!
//! - The flags for restarting one's own pane reuse the argv of the running agent, and the config's `[launch]` is not read again. The reason, the exception for when there is not a single flag
//!   to reuse, and the form in which an Organizer builds from `[launch]` when it restarts another pane with `--new` or `--closed` are written in `launch_flags`. `--from-config` (on `--resume` or `--new`) discards the flags of the running agent
//!   and builds them from the committed `[launch]` the same way, for a pane whose argv is wrong (→ docs/decisions/restart.md#restart-はフラグの誤ったペインを設定から組み直せる--from-config); a Worker may not use it on its own pane (`own::check_from_config`).
//! - A pane launched by hand has no `AGENT_ROLE`, so the role to restart as is passed with `--role <organizer|worker>`. If `--role` and `AGENT_ROLE` both exist and disagree,
//!   it stops. `--worker N` fixes the role to worker.
//! - `AGENT_REPO_*` in the tmux server's environment is not read. It is overwritten by the value of the repository launched last on the same server
//!   (measured 2026-09-27). Only `AGENT_ROLE`, `TMUX_PANE`, and `CLAUDE_CODE_SESSION_ID` can be trusted per process.
//! - This tool is a child of claude's Bash, so it ends together with claude. Ending and restarting are handed to the tmux server (`run-shell -b -d <seconds> -C`). The delay is so that
//!   the result of this tool remains in the conversation record. The tmux server ends the pane's shell and claude with `respawn-pane -k`, starts a new interactive shell, and
//!   types in the launch line, the same as the launcher's placement (tmuxp). The `$(cat …)` of the role prompt is evaluated by that shell, so it picks up the new role prompt delivered by sync.
//!   Passing the command directly to respawn-pane is not adopted: a non-interactive shell does not read the user's rc, and claude may not be in PATH.
//! - It stops when the pane's start command launches the agent (`zsh -ic "claude …; exec zsh"`): a `respawn-pane` without a command runs that command again, with no `AGENT_ROLE`, and the launch line typed afterwards would be left in the
//!   new agent's input box. All four paths that restart a pane (this one, an Organizer's, the dashboard's, the watch's) build the sequence in `record::tmux_args`, which refuses it (→ `start_command`).
//! - Work running in the background (Monitor, background Bash) stops as well.
//! - It stops on an OS without /proc.
//! - It stops unless the agent found is in the pane `TMUX_PANE` names on the server `TMUX` reaches. A pane id is unique only per tmux server, so when the socket in `TMUX` now reaches a server other than the one that started the
//!   session (the pid in `TMUX` differs), the same id is another server's pane, and `respawn-pane -k` would end that pane's agent (→ docs/decisions/restart.md#restart-は-tmux-のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する).
//! - A Codex pane is restarted in the same way. The first claude or codex found by walking up the parents is taken as that pane's agent. The shared app-server daemon of
//!   codex also claims the same name, so if the codex found is that daemon it is read over to the terminal codex of this pane that talks to it (one terminal below the pane's shell, joined by the unix socket; otherwise it stops), and if the codex found is not a descendant of this pane's shell, it stops. The launch line is written in `launch_line::launch_line`. Inside Codex's sandbox
//!   (read-only, workspace-write), the process namespace is separate so the ancestors are not visible, and the tmux socket is not reachable either (measured on codex-cli 0.157.1), so
//!   it stops with a reason asking to run from outside the sandbox.
//!
//! The record that a restart was done, and the decision on whether the restarted side may claim it, are in `record`, and the form in which an Organizer restarts a Worker's pane is in
//! `other`. `--closed`, run after an Organizer closes an Issue (it reads the config and decides whether to restart the same as `--new` or do nothing),
//! is also in `other`.
//! The tail both paths share, "show the plan, and unless `--check`, hand the sequence to tmux and say it was restarted", is `carry_out` in this module; each path decides who is
//! restarted and builds the sequence, and passes the sentence for its own side in `Plan`.
//!
//! The work is split by what changes together. `args` reads the arguments, `role` holds the roles and how a role is decided, `assemble` builds the flags and the tmux sequence every path that restarts a pane goes through (the launch line is `launch_line::for_clone`), `route` decides whether this pane or another pane is restarted,
//! `own` restarts this pane and answers `--status`, and `pinned` checks the version of the running `harness`. What other commands read too sits at the crate root: the agent of this pane (`own_agent`), the side that ran a command (`pane_caller`), the tmux server (`tmux_server`) and the agent processes (`agent_process`). This module keeps the entry (`main`), the sentences and helpers more than one of them use,
//! and `Plan` with `carry_out`, the tail both paths share.

mod args;
pub(crate) mod assemble;
pub mod other;
mod own;
pub(crate) mod pinned;
pub mod record;
pub(crate) mod role;
mod route;
pub mod start_command;

use std::path::Path;

use crate::config;
use crate::msg;

use crate::own_agent::current_pane;
use crate::pane_caller::from_pane;
use crate::tmux_server::require_tmux;
use args::{Mode, read_options};
use own::{own_plan, status};
use pinned::not_pinned;
use route::{Route, check_worker_role, restart_elsewhere, route};

pub fn description() -> String {
    msg!(
        "restart.help",
        "Organizer と Worker のペインの claude か codex を再起動する。

    harness restart --resume|--new [--from-config] [--role organizer|worker] [--check]
    harness restart --resume|--new (--worker <番号> | --pane <ペイン id> [--role worker]) [--from-config] [--check]
    harness restart --closed (--worker <番号> | --pane <ペイン id> [--role worker]) [--check]
    harness restart --status

モード:
    --resume   今の会話を続けて再起動する
    --new      新しい会話で再起動する
    --closed   Organizer が Issue を閉じた後に、担当していた Worker のペインの会話を新しくする
    --status   このペインが harness restart で再起動されたかを表示する

対象:
- --worker も --pane も書かなければ、実行したセッションのペイン。セッションの中の Bash から実行する。
- --worker <番号> か --pane <ペイン id> は Worker のペイン。Organizer のペインだけが指定できる。
- ペインの起動コマンドに claude か codex を起動する行があるときは、再起動しない。

起動の引数:
- 自分のペインと --resume では、動いているエージェントの argv のフラグを使い回す。使い回すフラグが無いときは、commit した設定の `[launch]` から作る。
- 設定から引数を作るときに、設定のファイルに commit していない変更があれば、再起動しない（--check でも）。
- ほかのペインの --new と --closed では、commit した設定の `[launch]` から作る。
- --new と --closed で、再起動する clone の担当が作業中なら、新しい会話の最初の入力に、担当の Issue と `harness tasks brief` を入れる。
- --from-config を --resume か --new に付けると、argv のフラグを使わず、commit した設定の `[launch]` から作る。フラグが誤っているか足りないペインを直すときに使う。
- Worker は自分のペインに --from-config を使えない。Organizer が --worker を指定して実行する。
- 使う設定は、役割に応じて organizer_flags・worker_flags・codex_organizer_flags・codex_worker_flags。
- モデルが Fable の claude の Organizer には、argv に無ければ、advisor ツールを無効にする --settings を追加する。
- --resume の会話の id は、ハーネスが読み取った id の全体を使う。

ほかのペインを再起動するときの追加の処理:
- 再起動の前に、`[launch]` の worker_copy_files のファイルを Organizer の clone から Worker の clone にコピーする。
- --resume でも、claude の Worker には、`[launch]` の worker_odd_* か worker_even_* のうち番号に対応するモデルと effort を適用する。
- clone の固定したバージョンが v2.39.0 より古ければ、--resume を除いて再起動しない。
- --new と、--closed でペインを再起動するときは、起動の後にペインの画面を最大 45 秒読み、信頼の画面で止まったかを出力する。
- --new と --closed では、その clone の `tmp/claude-<8 桁>-*/` のうち、動いている会話のものでないディレクトリを削除する。対象は担当が終了した clone だけで、git が追跡するファイルのあるディレクトリは残す。`[harness] worker_tmp_clean = false` なら削除しない。

--closed の動き（`[harness] worker_on_close`。既定は auto）:
    auto      エージェントのバージョンが、インストール済みのバージョンより古ければ再起動し、そうでなければ /clear を送る
    clear     /clear を送る
    restart   条件を確認せずに再起動する
    none      何もしない
- Codex のペインは、auto でも clear でも、条件を確認せずに再起動する。
- claude のペインに /clear を送るのと、auto で再起動するのは、担当が終了し、セッションが idle で、入力欄が空で、保留のメッセージが無いときだけ。満たさなければ終了コード 1。
- /clear の後は、会話の id が変わったことを確認し、`[launch]` のプロファイル（モデルと effort）を Worker に適用する。
- モデルの画面が閉じたと確認できなければ、終了コード 1 で終わる。

再起動は tmux サーバに任せる。記録はペインの tmux のオプション（@agents-harness-restart）に残り、--status と SessionStart の知らせで確認できる。

オプション:
    --role <organizer|worker>   手動で起動したペイン（AGENT_ROLE が無い）の役割を指定する
    --check                     予定を表示するだけで何もしない
    -h, --help                  この説明を表示する

終了コード:
    0  再起動を tmux サーバに渡した。/clear を送った。--check では止める理由が無い。--status では再起動されている
    1  止める理由がある、または失敗した。--status では再起動の記録が無いか一致しない
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/sessions.md#セッションの再起動} を参照。"
    )
}

/// Joins names with "or" (`organizer or worker`).
fn either(names: &[&str]) -> String {
    names.join(&msg!("restart.or", " か "))
}

fn refuse(message: &str) -> i32 {
    eprintln!("restart: {message}");
    1
}

/// What `harness restart` shows and hands to tmux for one pane: the first line of the plan (which pane), where the flags came from, the launch line,
/// the tmux sequence, and the sentence to print once tmux has accepted it. `check_tmux` is whether to stop when there is no tmux
/// before handing over (only the side restarting its own pane does; the other side reaches tmux as the caller).
struct Plan {
    header: String,
    source: String,
    line: String,
    command: Vec<String>,
    check_tmux: bool,
    done: String,
    /// The untracked settings files to copy into the restarted Worker's clone before the restart (only when an Organizer restarts a Worker's pane).
    copy: Option<Copy>,
    /// The working directories (`tmp/claude-*`) of the Worker's clone to clear once the pane has been handed to tmux (only when an Organizer restarts a Worker's pane with `--closed` or `--new`; → docs/decisions/tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する).
    clean: Option<Clean>,
    /// The agent (claude or codex) and the pane of a new session that this restart starts, to watch for a trust screen after the sequence is handed to tmux (only when an Organizer restarts a Worker's pane).
    watch: Option<(&'static str, String)>,
}

/// Which clone's working directories to clear, and the pid of the agent that the restart ends (its own directories count as its owner's that has ended).
struct Clean {
    clone: std::path::PathBuf,
    pid: i64,
}

/// What to copy before restarting a Worker's pane: from the Organizer's clone `org` into the Worker's clone `clone`, the names in `files`.
struct Copy {
    org: std::path::PathBuf,
    clone: std::path::PathBuf,
    files: Vec<String>,
}

/// Shows the plan, and unless `checking`, hands the sequence to tmux and prints the done sentence. The tail the own-pane path and the
/// other-pane path share; they differ only in the plan's first line and the done sentence, which the caller passes in `plan`.
fn carry_out(plan: &Plan, checking: bool) -> i32 {
    println!("{}", plan.header);
    println!(
        "{}",
        msg!("restart.plan_flags", "フラグ: {source}", source = plan.source)
    );
    println!("{}", msg!("restart.plan_line", "起動の行: {line}", line = plan.line));
    println!("tmux: {}", crate::pyshlex::join(&plan.command));
    if let Some(copy) = &plan.copy {
        crate::workers::files::carry(&copy.org, &copy.clone, &copy.files, !checking);
    }
    if checking {
        if let Some(clean) = &plan.clean {
            crate::tmp_clean::cli::run::run(&clean.clone, clean.pid, false);
        }
        println!("\n{}", msg!("restart.checked", "--check なので何もしていない。"));
        return 0;
    }
    if plan.check_tmux
        && let Err(problem) = require_tmux()
    {
        return refuse(&problem);
    }
    let tmux = crate::worker_panes::tmux(Vec::new());
    let before = plan.watch.as_ref().map(|(_, pane)| tmux.pane_pid(pane));
    if let Err(problem) = tmux.send(&plan.command) {
        return refuse(&problem.to_string());
    }
    println!("\n{}", plan.done);
    if let Some(clean) = &plan.clean {
        crate::tmp_clean::cli::run::run(&clean.clone, clean.pid, true);
    }
    if let Some((agent, pane)) = &plan.watch {
        match before {
            // Without the pid from before, the screen of the agent that was ended could be read as that of the new one.
            Some(Err(unanswered)) => println!(
                "{}",
                msg!(
                    "restart.screen_not_watched",
                    "{unanswered}。ペイン {pane} の画面は確認していない（tmux capture-pane -p -t {pane} で確認する）",
                    unanswered = unanswered,
                    pane = pane
                )
            ),
            before => crate::workers::trust::watch_and_print(&tmux, agent, pane, before.and_then(Result::ok).flatten()),
        }
    }
    0
}

/// The entry of `harness restart`. The steps, in the order they can stop: read the arguments (`read_options`), `--status` (`status`), find the pane and the
/// agent (`current_pane`, `check_worker_role`, `find_running`), decide where the restart goes (`route`), then either restart another pane
/// (`restart_elsewhere`) or build the plan for this pane (`own_plan`) and carry it out (`carry_out`).
pub fn main(args: &[String]) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("{}", description());
        return 0;
    }
    let options = match read_options(args) {
        Ok(options) => options,
        Err(message) => {
            eprintln!("{message}");
            return 2;
        }
    };
    if !Path::new("/proc/self/cmdline").is_file() {
        return refuse(&msg!(
            "restart.no_proc",
            "/proc の無い OS では、動いているエージェントのフラグを読めないので、再起動しない"
        ));
    }
    if options.mode == Mode::Status {
        return status();
    }
    let root = config::repo_root::root();
    if let Some(problem) = not_pinned(root, "restart", args) {
        return refuse(&problem);
    }
    let running = match current_pane()
        .and_then(|pane| check_worker_role(&options).map(|()| pane))
        .and_then(from_pane)
    {
        Ok(running) => running,
        Err(problem) => return refuse(&problem),
    };
    match route(&options, &running, root) {
        Err(problem) => refuse(&problem),
        Ok(Route::Other { found, own_ref }) => restart_elsewhere(&options, &running, &found, &own_ref, root),
        Ok(Route::Own) => match own_plan(&options, &running, root) {
            Ok(plan) => carry_out(&plan, options.checking),
            Err(problem) => refuse(&problem),
        },
    }
}
