//! The launcher that starts the Organizer and the Workers with one command (`harness start`).
//!
//! The clone where the command is typed is the Organizer, and the same directory name with a different number (`<name>2` …) is treated as a Worker clone.
//! If it does not exist, it is prepared from origin before launching (→ src/agents_harness/docs/sessions.md#セッションの起動).
//!
//! Arguments are resolved before clones. Just typing `--help` used to create 4 clones without starting tmux
//! (measured). `--check` writes not a single byte, and ends after printing the clones to prepare and the panes to start (the same "enumerate
//! before writing" form as sync and init).
//!
//! The stages are split by what changes together. `layout` reads the layout (the harness's `.agents/harness/tmuxp.yaml`, or the repository's own `.config/tmuxp.yaml`), `clones` is the Worker clones and the role prompt,
//! `check` is the output of `--check`, and `exec` is the launch (the environment passed to the layout, and the hand-over to tmuxp). The way the
//! arguments of each role are built from `[launch]` is shared with restart, so it is `crate::launch`, not a child here.

mod boot_cleanup;
pub mod check;
mod check_web;
pub mod clones;
pub mod exec;
pub mod layout;
mod prepare;
mod session;
mod stale_pin;
mod tools;
mod uncommitted;
mod uninitialized;
pub mod web;
mod wiring;
mod worker_lines;

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use crate::config;
use crate::launch::Env;
use crate::msg;
use crate::role;

pub fn description() -> String {
    msg!(
        "start.help",
        "Organizer と Worker の tmux セッションを 1 コマンドで起動する。

    harness start [--web] [--check] [tmuxp load への引数]

実行すること:
- 実行した clone を Organizer にする。Worker の clone は、同じ親ディレクトリにある番号違い（`<名前>2` …）。無い clone は origin から作る。
- 配置 `.agents/harness/tmuxp.yaml`（ハーネスのリポジトリでは `src/agents_harness/tmuxp.yaml`）を tmuxp で読み込む。リポジトリに `.config/tmuxp.yaml` があれば、そちらだけを読み込む。
- 役割ごとの引数を、設定の `[launch]` の organizer_flags・worker_flags（Codex は codex_organizer_flags・codex_worker_flags）から加える。
- 配置が Worker のペインを書いていなければ、min_workers の数の Worker を追加する。
- Worker のペインを開く前に、worker_copy_files（既定は `.env`）のファイルを Worker の clone にコピーする。git が無視していないコピー先にはコピーしない。
- commit していないハーネスのファイルがあれば、この実行で作る Worker の clone にコピーして `.git/info/exclude` に書き、警告を出す。すでにある clone は変更しない。commit と push はしない。
- WSL の起動直後は、`/tmp` の掃除が終わるのを待ってから起動する。掃除は tmux のソケットを消す。待つ時間には上限がある。--check は待たない。

起動しない条件:
- tmux か tmuxp が PATH に無い（--check は確認しない）。
- 役割プロンプトか、設定ファイル（`.claude/settings.json` とホストのリンク）を持たない Worker の clone がある。
- ハーネスが必要とする設定ファイルを `.gitignore` が無視している。
- Worker の clone の固定したバージョンが古く、名前を指定して実行した harness をその clone の bootstrap に引き継がない。
- 配置が無い。`harness init` を実行していないリポジトリでは、ターミナルから実行すると実行するかを聞く。init 済みで配置だけが無ければ、`harness sync` を実行するように案内する。init が終了コード 1 でも、起動に必要なもの（配置・役割プロンプト・設定ファイル）が揃っていれば、続けて起動する。

オプション:
    --web        セッションに ttyd のウィンドウ `web` を追加し、ブラウザからセッションを操作できるようにする
    --check      実行することを表示するだけで何もしない
    -h, --help   この説明を表示する
    その他の引数は `tmuxp load` に渡す（`-d`、`-L <名前>`、`-S <パス>` など）。

`--web` の条件:
- ttyd は `127.0.0.1` だけで待ち受ける。ポートは `[launch]` の web_port（既定は 7681）で、使われていれば起動しない。
- ブラウザからの入力を受け付け、別の origin からの WebSocket を拒否する。ブラウザの接続は、ウィンドウの大きさを変えない。
- ttyd が無ければ、ハーネスが指定するバージョンを mise でインストールする。mise の設定ファイルは書かない。
- セッションがすでにあるときは、ウィンドウが無ければ追加する。
- 別のデバイスから開くための設定（`tailscale serve`）はしない。

終了コード:
    0  起動した。--check では起動を止める条件が無い
    1  起動しない条件に該当した、または失敗した
    tmuxp が失敗したときは、その終了コード

詳しくは {ref:src/agents_harness/docs/sessions.md#セッションの起動} を参照。"
    )
}

/// What the stages after the arguments work with: the root of the clone, the text of the layout, the Worker clones, the path of the role prompt,
/// and the environment passed to the layout.
struct Setup<'a> {
    root: &'a Path,
    /// The path of the layout from the root (`layout::layout_rel`).
    layout_path: String,
    layout: String,
    /// The Worker clones the layout names (the legacy form, where tmuxp opens their panes).
    workers: Vec<PathBuf>,
    /// The Worker clones that `[launch] min_workers` adds because the layout names none (opened by the Worker manager after tmuxp).
    added: Vec<(u32, PathBuf)>,
    role: String,
    /// The port of ttyd, when `--web` was given.
    web: Option<u16>,
    env: Env,
}

/// The name of the tmux session that `harness start` builds for `root`: the `session_name` of the layout with the launcher's values expanded (`harness stop` finds the session by it). Err is the line to print when the layout cannot be read or
/// names no session.
pub fn session_of(root: &Path) -> Result<String, String> {
    let layout = layout::read_layout(root)?;
    let name = layout::session_name(&layout, &exec::launch_env(root, &crate::worker_clone::repo_name(root)));
    if name.is_empty() {
        return Err(msg!(
            "start.no_session_name",
            "配置に session_name が無いので、harness start が作るセッションの名前が決まらない"
        ));
    }
    Ok(name)
}

/// What the arguments ask for.
#[derive(Debug, PartialEq)]
enum Request {
    /// `-h` / `--help`: print the description and stop.
    Help,
    /// Go on. `check` is `--check`, `web` is `--web`, and `passthrough` is every other argument (given to `tmuxp load`).
    Run {
        check: bool,
        web: bool,
        passthrough: Vec<String>,
    },
}

/// Reads the arguments. The first `-h` / `--help` wins, even after other arguments.
///
/// Arguments first. No clone is created before this (4 used to be created with `--help`).
fn take_args(args: &[String]) -> Request {
    let mut check = false;
    let mut web = false;
    let mut passthrough: Vec<String> = Vec::new();
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Request::Help,
            "--check" => check = true,
            "--web" => web = true,
            _ => passthrough.push(arg.clone()),
        }
    }
    Request::Run {
        check,
        web,
        passthrough,
    }
}

/// The entry of `harness start`. It calls the stages in this order: the arguments (`take_args`), the layout (`layout::read_layout`), the clones (`worker_clone::repo_name`,
/// `clones::worker_clones`, `launch::role_rel`), the environment passed to the layout (`exec::launch_env`, then the warning of the settings), and `--check`
/// (`check::run_check`) or the launch (`exec::launch`). Every stage before the last two only reads, so nothing is written until the launch.
pub fn main(args: &[String]) -> i32 {
    let (check, web, passthrough) = match take_args(args) {
        Request::Help => {
            println!("{}", description());
            return 0;
        }
        Request::Run {
            check,
            web,
            passthrough,
        } => (check, web, passthrough),
    };
    let root = config::repo_root::root();
    // A repository where init has not been run: asks on a terminal whether to run it, and stops otherwise (→ `uninitialized`).
    let mut answer = || {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        line
    };
    let mut init = || crate::agents::init::main(&[]);
    let mut again = || uninitialized::start_again(args);
    let mut outside = uninitialized::Outside {
        terminal: std::io::stdin().is_terminal(),
        check,
        answer: &mut answer,
        init: &mut init,
        again: &mut again,
    };
    if let Err(code) = uninitialized::before_layout(root, &crate::launch_layout::layout_rel(root), &mut outside) {
        return code;
    }
    // The wiring of the guard that a `.gitignore` ignores never reaches a Worker clone: no launch, and `--check` says so too (→ `wiring`).
    if let Some(text) = wiring::ignored_stop(root) {
        eprintln!("{text}");
        return 1;
    }
    let layout = match layout::read_layout(root) {
        Ok(text) => text,
        Err(line) => {
            eprintln!("{line}");
            return 1;
        }
    };
    let name = crate::worker_clone::repo_name(root);
    let workers = clones::worker_clones(&layout, root);
    let added = match clones::added_clones(workers.is_empty(), root) {
        Ok(added) => added,
        Err(problem) => {
            eprintln!("{problem}");
            return 1;
        }
    };
    if let Err(problem) = crate::workers::files::read_files() {
        eprintln!("{problem}");
        return 1;
    }
    let web = if web {
        match web::read_port() {
            Ok(port) => Some(port),
            Err(problem) => {
                eprintln!("{problem}");
                return 1;
            }
        }
    } else {
        None
    };
    let setup = Setup {
        root,
        layout_path: crate::launch_layout::layout_rel(root),
        workers,
        added,
        role: crate::launch::role_rel(role::WORKER, root),
        web,
        env: exec::launch_env(root, &name),
        layout,
    };
    let warning = config::load::warning();
    if !warning.is_empty() {
        eprintln!("{warning}");
    }
    if check {
        check::run_check(&setup, &passthrough)
    } else {
        // Right after a WSL boot, the cleanup of /tmp would remove the tmux socket under the launch: wait before anything reaches tmux (→ `boot_cleanup`).
        boot_cleanup::wait_before_launch();
        exec::launch(&setup, &passthrough)
    }
}

#[cfg(test)]
mod tests {
    //! Checks that the arguments are read before anything else.
    use super::*;

    #[test]
    fn arguments_are_read_before_anything_else() {
        let rows: &[(&str, &[&str], Request)] = &[
            (
                "failing example: --help prints the help and exits",
                &["--help"],
                Request::Help,
            ),
            ("failing example: -h does the same", &["-h"], Request::Help),
            (
                "failing example: --help after other arguments also takes effect",
                &["--check", "--layout", "x", "--help"],
                Request::Help,
            ),
            (
                "passing example: no arguments means start (--web is not set)",
                &[],
                Request::Run {
                    check: false,
                    web: false,
                    passthrough: Vec::new(),
                },
            ),
            (
                "passing example: --check is not put into passthrough",
                &["--check"],
                Request::Run {
                    check: true,
                    web: false,
                    passthrough: Vec::new(),
                },
            ),
            (
                "passing example: unknown arguments are passed through to tmuxp",
                &["-y", "--check", "-d"],
                Request::Run {
                    check: true,
                    web: false,
                    passthrough: crate::test_support::strings(&["-y", "-d"]),
                },
            ),
            (
                "failing example: --web is read and not put into passthrough",
                &["--web"],
                Request::Run {
                    check: false,
                    web: true,
                    passthrough: Vec::new(),
                },
            ),
            (
                "failing example: with --web followed by --help, --help still takes effect first",
                &["--web", "--help"],
                Request::Help,
            ),
            (
                "passing example: --web can be combined with --check",
                &["--check", "--web"],
                Request::Run {
                    check: true,
                    web: true,
                    passthrough: Vec::new(),
                },
            ),
            (
                "passing example: arguments for tmuxp do not mix with --web",
                &["-d", "--web", "-L", "probe"],
                Request::Run {
                    check: false,
                    web: true,
                    passthrough: crate::test_support::strings(&["-d", "-L", "probe"]),
                },
            ),
            (
                "passing example: an argument that resembles --web is not read and is passed through to tmuxp",
                &["--webx", "-web"],
                Request::Run {
                    check: false,
                    web: false,
                    passthrough: crate::test_support::strings(&["--webx", "-web"]),
                },
            ),
        ];
        for (label, args, want) in rows {
            let got = take_args(&crate::test_support::strings(args));
            assert_eq!(got, *want, "{label}");
        }
    }
}

/// The layouts and environment that the children's unit tests share. It is declared after the tests so that the size of this file is counted up to the first `#[cfg(test)]`.
#[cfg(test)]
mod fixtures;
