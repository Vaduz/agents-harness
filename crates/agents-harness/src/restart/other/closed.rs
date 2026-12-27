//! `--closed` (→ docs/decisions/restart.md#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る): reads `worker_on_close` in `[harness]` of the config of the clone of the side that ran the command
//! (or, when that is not written, the key before it, `restart_worker_on_close`; `close_mode`), and restarts the pane the same as `--new` when the session's CLI is behind the installed one and sends `/clear` when it is not (`auto`, the default),
//! sends `/clear` to the Worker's session (`clear`), restarts the pane the same as `--new` (`restart`), or does nothing (`none`).

use std::path::Path;

use crate::config::committed::config_changed;
use crate::config::{self, defaults};
use crate::msg;

use super::Caller;
use super::clear::clear_or_restart;
use super::close_mode::{Mode, Source, resolve};
use super::plan::restart_other;
use crate::restart::args::Options;
use crate::restart::refuse;

/// The config section that `--closed` reads, and the two keys: `worker_on_close`, and the key before it, `restart_worker_on_close`, which is read only when the first is not written.
const CLOSED_SECTION: &str = "harness";
const CLOSED_KEY: &str = "WORKER_ON_CLOSE";
const EARLIER_KEY: &str = "RESTART_WORKER_ON_CLOSE";

/// What `--closed` does, from the config of the clone of the side that ran the command (`root`). When there are uncommitted changes in the config, or it cannot be read, or a value is not one the key takes, returns the reason as Err.
fn close_mode(root: &Path) -> Result<(Mode, Source), String> {
    let key = CLOSED_KEY.to_lowercase();
    if let Some(changed) = config_changed(root) {
        return Err(msg!(
            "restart.closed_uncommitted",
            "--closed は [{section}] の {key} を読むところだが、{changed}。commit してから打つ",
            section = CLOSED_SECTION,
            key = key,
            changed = changed
        ));
    }
    // The types are read strictly (a wrong type is not the default), and the words are read from what is written (`close_mode::resolve`).
    config::section::values_strict(CLOSED_SECTION, &defaults::defaults(CLOSED_SECTION)).map_err(|why| {
        msg!(
            "restart.closed_unreadable",
            "--closed は [{section}] の {key} を読むところだが、設定を読めない（{why}）",
            section = CLOSED_SECTION,
            key = key,
            why = why
        )
    })?;
    resolve(
        config::section::written_value(CLOSED_SECTION, &key).as_ref(),
        config::section::written_value(CLOSED_SECTION, &EARLIER_KEY.to_lowercase()).as_ref(),
    )
}

/// The line that says what the settings say, printed before anything is done.
fn setting_line(mode: Mode, source: Source, config_path: &Path) -> String {
    match source {
        Source::Written => msg!(
            "restart.closed_setting_written",
            "設定: {path} の [{section}] {key} = {mode}",
            path = config_path.display(),
            section = CLOSED_SECTION,
            key = CLOSED_KEY.to_lowercase(),
            mode = mode.word()
        ),
        Source::EarlierKey(value) => msg!(
            "restart.closed_setting_earlier",
            "設定: {path} の [{section}] {earlier} = {value}（前のキー。{key} が書かれていないので {mode} と読む）",
            path = config_path.display(),
            section = CLOSED_SECTION,
            earlier = EARLIER_KEY.to_lowercase(),
            value = value,
            key = CLOSED_KEY.to_lowercase(),
            mode = mode.word()
        ),
        Source::Default => msg!(
            "restart.closed_setting_default",
            "設定: {path} の [{section}] に {key} が書かれていない（既定の {mode}）",
            path = config_path.display(),
            section = CLOSED_SECTION,
            key = CLOSED_KEY.to_lowercase(),
            mode = mode.word()
        ),
    }
}

/// `--closed`. By the config, restarts the pane when the session's CLI is behind the installed one and sends `/clear` when it is not (`auto`; `clear_or_restart` with `auto` true), sends `/clear` to the Worker's session (`clear`; a Codex pane is restarted),
/// restarts `target` the same as `--new` (`restart`), or does nothing (`none`).
pub(in crate::restart) fn restart_closed(options: &Options, target: &str, caller: &Caller, root: &Path) -> i32 {
    let (mode, source) = match close_mode(root) {
        Ok(found) => found,
        Err(problem) => return refuse(&problem),
    };
    let config_path = root.join(crate::config::load::CONFIG_REL);
    let line = setting_line(mode, source, &config_path);
    match mode {
        Mode::None => {
            println!(
                "{}",
                msg!("restart.closed_target", "対象のペイン: {target}", target = target)
            );
            println!("{line}");
            println!(
                "\n{}",
                msg!("restart.closed_none", "none なので、対象のペインに何もしない。")
            );
            0
        }
        Mode::Restart => {
            println!("{line}");
            restart_other(options, target, caller, root)
        }
        Mode::Clear => clear_or_restart(options, target, caller, root, &line, false),
        Mode::Auto => clear_or_restart(options, target, caller, root, &line, true),
    }
}
