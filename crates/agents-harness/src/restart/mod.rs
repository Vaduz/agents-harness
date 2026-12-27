//! harness restart (→ src/agents_harness/docs/multi-agent.md#起動の形, docs/decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す).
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
        "Organizer / Worker のセッションが、自分のペインで自分を再起動する。

    harness restart --resume   今の会話を続けて再起動する
    harness restart --new      役割文だけで新しく再起動する
    harness restart --resume --check   何をするかを出すだけで何もしない
    harness restart --status   このセッションが harness restart で再起動したかを確認する
    harness restart --pane <ペイン id> --resume   Organizer が Worker のペインを再起動する
    harness restart --worker <番号> --new       同じ（Worker の clone の番号で指す）
    harness restart --worker <番号> --closed    Organizer が Issue を閉じた後に、担当していた Worker のペインの会話を新しくする
                                               （設定の [harness] worker_on_close が auto なら、CLI のバージョンが導入済みより遅れていれば再起動し、
                                               遅れていなければ /clear を送る・clear ならいつも /clear を送る・restart ならいつも再起動する・
                                               none なら何もしない。既定は auto）
    harness restart --resume --from-config   argv のフラグを捨て、commit した設定の [launch] から組んで、会話を続けて再起動する
    harness restart --role <organizer|worker> --resume   手で起動したペイン（AGENT_ROLE が無い）の役割を渡す（--new とも組める）

セッションの中（Bash）から打つ。自分のペインと --resume では、再起動するフラグは動いているエージェントの argv を使い
回し、設定の `[launch]` は読み直さない（使い回すフラグが無いときだけ、commit した設定から組む）。Organizer が --pane か
--worker で指したペインを --new か --closed で再起動するときは、argv のフラグを捨てて commit した設定の `[launch]` から
組む。この再起動の前に、設定の `[launch]` の worker_copy_files のファイルを Organizer の clone から Worker の clone へ写す（--check は予定を出すだけ）。--worker で指したペインを --new か --closed で再起動したときは、ペインを tmux へ渡した後に、その Worker の clone の tmp/claude-<8 桁>-*/ のうち、名前の 8 桁が、動いているどの会話の id の先頭 8 桁とも違うものを消す（harness tmp-clean と同じ。担当が終わった clone だけ。git が追跡するファイルを含むものは残す。--check は消すものを出すだけ。設定の [harness] worker_tmp_clean が false なら消さない）。organizer_flags の変更は、次の start か手で起動するときにだけ効く。手で付けたフラグを保つなら --resume を使うか、
設定に書く。--from-config は --resume か --new に付けて、動いているエージェントの argv のフラグを捨て、commit した設定の `[launch]`（役割に応じて organizer_flags・worker_flags・Codex の codex_*_flags）から組む（argv のフラグが誤っているか足りないペインを直す）。会話の id は、argv の --resume の値でなく、ハーネスが読んだ全体を使う。自分のペインでも、Organizer が --pane か --worker で指した Worker のペインでも使える。Worker が自分のペインに打つことは止める（自分の clone の設定に書いたフラグで、確認なしに自分を再起動する形になるため）。設定のファイルが HEAD と違えば --check でも止める。--check は、捨てるフラグと組んだ行を出す。Organizer のモデルが Fable（フラグの --model が fable か claude-fable- で始まる id）のときは、argv に無ければ、
advisor の道具を止めるフラグ --settings を足す（Worker と Codex は足さない）。ペインの起動コマンドが claude か codex を起動する行を含むとき
（zsh -ic 'claude …; exec zsh' の形）は、再起動すると、そのコマンドが役割の環境変数なしで実行し直されるので、理由を出して止める。--new と --closed で新しく始める会話は、再起動する clone が Worker の clone で、担当が作業中なら、最初の入力に担当の Issue と、割り当て（差し戻しの後は差し戻しも）の内容を読む harness tasks brief を言い、新しいセッションが自分から着手する（--resume と、担当が無い・報告済み・終了の clone には付けない。Codex は何もしない最初の入力の代わりに渡す）。--closed が clear のとき（と、auto で、セッションの CLI が導入済みより遅れていないか遅れを決められないとき）は、担当が終了・セッションが idle・入力欄が空・保留のメッセージが無いときだけ /clear をペインへ打ち、会話の id が替わるのを確認する（合わなければ理由を出して終了コード 1 で終わる。--check は何も打たずに同じ判断を出す）。auto は、比べた 2 つのバージョン（動いているものと導入済みのもの）と、どちらを選んだかの理由を先に出す（遅れを決められないときは /clear の側に倒す）。auto で再起動する側も、/clear と同じ条件（担当が終了・idle・入力欄が空・保留のメッセージが無い）を満たすときだけ再起動し、合わなければ再起動せずに理由を出して終了コード 1 で終わる（restart を書いた設定は、この条件を見ない）。Codex のペインは auto でも clear でも再起動する。終わらせることと再起動することは tmux サーバへ渡し、
再起動したことはペインの tmux のオプション（@agents-harness-restart）に記録する。再起動した側は --status と
SessionStart の知らせで確認できる（→ {ref:src/agents_harness/docs/multi-agent.md#起動の形}）。"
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
                    "{unanswered}。ペイン {pane} の画面は確認していない（tmux capture-pane -p -t {pane} で読む）",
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
            "/proc が無い OS では、動いているエージェントのフラグを読めないので止める"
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
