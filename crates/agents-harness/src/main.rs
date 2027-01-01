//! The harness executable `harness`.
//!
//! A subcommand that the table lists but the dispatcher has no body for prints an error and exits with 2.

mod agent_process;
mod agents;
mod args;
mod blob;
mod checks;
mod ci;
mod cli;
mod clock;
mod clone_place;
mod clone_prepare;
mod cloud_check;
mod config;
mod configure;
mod coverage;
mod data;
mod delivery;
mod dev;
mod devtools;
mod doc;
mod events;
mod external_text;
mod follow;
mod git_diff;
mod git_status;
mod githooks;
mod github_news;
mod hooks;
mod host_homes;
#[cfg(test)]
mod host_screens;
mod hostforms;
mod i18n;
mod ignored;
mod iso;
mod jsonl;
mod languages;
mod launch;
mod launch_flags;
mod launch_layout;
mod launch_line;
#[cfg(test)]
mod layering;
mod lint;
mod malloc;
mod markdown;
mod marked;
mod message;
mod mise_env;
mod named_paths;
mod node_checks;
mod not_run;
mod own_agent;
mod pane_caller;
mod pane_listing;
mod period;
mod phases;
mod pin;
mod private_dir;
mod private_names;
mod process;
mod procstat;
mod publish_check;
mod pyjson;
mod pypath;
mod pyshlex;
mod pytext;
mod reasons;
mod recall;
mod records;
mod repo_log;
mod restart;
mod role;
mod rustlex;
mod rusttests;
mod schedule;
#[cfg(test)]
mod section_names;
mod session_status;
mod sha256;
mod size;
mod skill;
mod stamp;
mod start;
mod stats;
mod stdin_file;
mod stop;
mod strings;
mod sudachi_dict;
mod tasks;
mod tempdir;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod test_wait;
#[cfg(test)]
mod test_watchdog;
mod testrun;
mod tmp_clean;
mod tmux_server;
mod unsaved_work;
mod watch;
mod worker_clone;
mod worker_panes;
mod workers;

fn main() {
    // Before any thread starts: the arenas of glibc that exist already are not taken back
    // (→ docs/decisions/release.md#glibc-の-build-の-malloc-の-arena-は実行ファイルの中で-2-つに制限する).
    malloc::limit_arenas();
    restore_sigpipe();
    pin::mise::keep_versions_host_off();
    drop_caller_pythonpath();
    // Read the marker of an already decided launch, and remove it from the environment so that no child or session inherits it
    // (→ docs/decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ).
    let marked = pin::handover::take_marker();
    // The display language is decided only once, here (unit tests before this point use Japanese →
    // docs/decisions/i18n.md#表示の言語は環境変数設定既定の順で実行ごとに-1-回決める).
    i18n::language::init();
    let args: Vec<String> = std::env::args().skip(1).collect();
    cli::force_english_before_handover(&args);
    pin::handover::run(&args, marked);
    std::process::exit(cli::run(&args));
}

/// Removes the caller's `PYTHONPATH` from the environment of this process, so that no child or grandchild (a linter such as
/// yamllint written in Python, a step of a check, a hook) receives it (→ docs/decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す).
///
/// The bootstrap already does `unset PYTHONPATH`, but `harness <subcommand>` started from the shims or `mise activate` does not go
/// through it. Instead of removing it at each place that starts a child, it is removed once at the head of the process, in the same way
/// as `pin::mise::keep_versions_host_off`. Call it only at the head of main (before creating threads).
fn drop_caller_pythonpath() {
    // SAFETY: called once at the head of main, before any other thread is created.
    unsafe { std::env::remove_var("PYTHONPATH") };
}

/// Restore SIGPIPE to its default handling so that the process exits silently when stdout is closed first (`| head`). Rust
/// ignores SIGPIPE by default, and println panics when a write fails (design measurement 6-2).
fn restore_sigpipe() {
    #[cfg(unix)]
    {
        // SIGPIPE is 13 and SIG_DFL is 0 on both linux and macOS.
        unsafe extern "C" {
            fn signal(signum: i32, handler: usize) -> usize;
        }
        unsafe {
            signal(13, 0);
        }
    }
}
