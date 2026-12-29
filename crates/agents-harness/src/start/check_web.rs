//! The part of `--check` for `--web`: what would be done about the ttyd window, the ttyd program and the port.

use std::path::Path;

use super::Setup;
use super::layout::session_name;
use super::web::{self, Ttyd};
use crate::msg;
use crate::process::tmux::Unanswered;
use crate::pyshlex;
use crate::worker_panes::{socket_args, tmux};

/// The lines about ttyd for `--web`: whether it is installed, would be installed, or cannot be (no mise). Returns the program the command line shows and whether the launch would stop.
fn print_ttyd(root: &Path) -> (String, bool) {
    let mut stops = false;
    let program = match web::locate(root) {
        Ttyd::Ready(path) => {
            println!(
                "    {}",
                msg!(
                    "start.plan_web_ttyd_ready",
                    "ttyd: インストール済み（{path}）",
                    path = path.display()
                )
            );
            path.to_string_lossy().to_string()
        }
        Ttyd::Missing => {
            println!(
                "    {}",
                msg!(
                    "start.plan_web_ttyd_install",
                    "ttyd: 未インストール。起動のときに mise でインストールする（mise install {spec}。mise の設定は書かない）",
                    spec = web::spec()
                )
            );
            "ttyd".to_string()
        }
        Ttyd::NoMise => {
            println!(
                "    {}",
                msg!(
                    "start.plan_web_ttyd_no_mise",
                    "ttyd: 未インストールで、インストールに使う mise も無いので、--web は使えない（{help}）",
                    help = crate::pin::mise::mise_help()
                )
            );
            stops = true;
            "ttyd".to_string()
        }
    };
    (program, stops)
}

/// The part of `--check` for `--web`: the window, the ttyd that would be used or installed, the port, and the command line. Returns whether the launch would stop.
/// Nothing is installed or started: `mise where` and `tmux list-windows` only read, and the port is tried by binding and dropping it.
pub(super) fn print_web(setup: &Setup, port: u16, passthrough: &[String]) -> bool {
    let name = session_name(&setup.layout, &setup.env);
    let tmux = tmux(socket_args(passthrough));
    println!(
        "  {}",
        msg!(
            "start.plan_web",
            "--web: ttyd のウィンドウ（ここでは予定を表示するだけで、インストールも起動もしない）"
        )
    );
    let asked = || -> Result<(bool, bool), Unanswered> {
        let exists = !name.is_empty() && tmux.has_session(&name)?;
        Ok((exists, exists && web::window_exists(&tmux, &name)?))
    };
    let (exists, present) = match asked() {
        Ok(found) => found,
        Err(unanswered) => {
            println!("    {}", String::from(unanswered));
            return true;
        }
    };
    if name.is_empty() {
        println!(
            "    {}",
            msg!(
                "start.plan_web_no_session",
                "配置に session_name が無いので、--web は使えない（ttyd が attach するセッションが決まらない）"
            )
        );
        return true;
    }
    println!(
        "    {}",
        if exists {
            msg!("start.plan_web_session_exists", "セッション {name}: ある", name = name)
        } else {
            msg!(
                "start.plan_web_session_new",
                "セッション {name}: まだ無い（tmuxp が作った後にウィンドウを追加する）",
                name = name
            )
        }
    );
    if present {
        println!(
            "    {}",
            msg!(
                "start.plan_web_window_present",
                "ウィンドウ {window}: あるので追加しない。ブラウザで開く: {url}",
                window = web::WINDOW,
                url = web::url(port)
            )
        );
        return false;
    }
    println!(
        "    {}",
        msg!(
            "start.plan_web_window_add",
            "ウィンドウ {window}: 追加する（ttyd が {name} に attach する。ブラウザで開く: {url}）",
            window = web::WINDOW,
            name = name,
            url = web::url(port)
        )
    );
    let (program, mut stops) = print_ttyd(setup.root);
    match web::port_problem(port) {
        None => println!(
            "    {}",
            msg!("start.plan_web_port_free", "ポート {port}: 空いている", port = port)
        ),
        Some(problem) => {
            println!("    {problem}");
            stops = true;
        }
    }
    match web::window_argv(&program, port, tmux.server_args(), &name) {
        Ok(argv) => println!(
            "    {}",
            msg!(
                "start.plan_web_command",
                "ウィンドウのコマンド（loopback のみ・入力を受け付ける・origin を確認する・ウィンドウの大きさを変えない）: {line}",
                line = pyshlex::join(&argv)
            )
        ),
        Err(problem) => {
            println!("    {problem}");
            stops = true;
        }
    }
    stops
}
