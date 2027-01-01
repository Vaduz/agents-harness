//! The watch: the setup, the screen loop's turns, and the way out, until Ctrl-C (as a key in raw mode), SIGINT, SIGTERM, or SIGHUP (the terminal was closed).

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

use super::input::Input;
use super::screen_loop::{KeyOffer, Loop, Next, QuitRule};
use crate::clock::{now_ms, utc_offset_minutes};
use crate::config;
use crate::msg;
use crate::watch::cli::args::Options;
use crate::watch::cli::auto_restart::AutoRestart;
use crate::watch::cli::auto_update::AutoUpdate;
use crate::watch::cli::disk_alert::DiskAlert;
use crate::watch::cli::event_recorder::EventRecorder;
use crate::watch::cli::github_news::GithubNews;
use crate::watch::cli::machine;
use crate::watch::cli::quota::QuotaSettings;
use crate::watch::cli::quota_session::QuotaSession;
use crate::watch::cli::readers;
use crate::watch::cli::schedule_delivery::ScheduleDelivery;
use crate::watch::cli::screen::{Screen, ScreenSetup};
use crate::watch::cli::task_alerts::TaskAlerts;
use crate::watch::cli::tree::apply::TreeApply;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::Mark;
use crate::watch::io::reader::Readers;
use crate::watch::io::terminal;

/// The action that opens a closed quota window, for the settings of this run. Nothing is sent unless the settings say so; settings that cannot be read give an action
/// with no plan (`readers::check` has already refused them at the start).
fn quota_session_for(options: &Options, updates: Sender<Update>) -> QuotaSession {
    match QuotaSettings::load(options, config::repo_root::root()) {
        Ok(settings) => QuotaSession::new(settings.plans, settings.cwd, updates),
        Err(_) => QuotaSession::new(Vec::new(), PathBuf::new(), updates),
    }
}

/// The notice about the free space of the disk: on by `[watch] disk` (and `resources`), for the repository of the directory the watch was started in, which is also the file system the resources read.
fn disk_alert(updates: Sender<Update>) -> DiskAlert {
    DiskAlert::new(
        machine::settings().disk,
        std::env::current_dir().unwrap_or_default(),
        updates,
    )
}

/// The events log of this run: on or off by `[watch] events`, with the place under the state directory (nothing is recorded where it cannot be decided).
fn event_recorder() -> EventRecorder {
    let settings = machine::settings();
    EventRecorder::new(
        settings.events,
        settings.events_keep_days,
        crate::message::io::dirs::current()
            .ok()
            .map(|dirs| crate::events::io::store::events_root(&dirs)),
    )
}

/// The watch: until Ctrl-C (as a key in raw mode), SIGINT, SIGTERM, or SIGHUP (the terminal was closed).
pub(super) fn watch(options: &Options, log_dir: &Path, self_version: Option<String>) -> i32 {
    terminal::install_stop_signals();
    terminal::ignore_broken_pipe();
    let started = now_ms();
    let live = terminal::is_tty(libc::STDOUT_FILENO);
    let mut screen = Screen::new(ScreenSetup {
        live,
        log_dir: log_dir.to_path_buf(),
        offset_minutes: utc_offset_minutes(started),
        log_lines: options.log_lines,
        access_lines: options.access_lines,
        started_ms: started,
        self_version,
        quiet: false,
    });
    // Replay the previous watch's events into the pane. They are not printed again: they happened last time.
    screen.restore(crate::watch::io::watch_log_file::load(log_dir, started));
    screen.say(
        Mark::Watch,
        msg!("watch.event.started", "harness watch を開始した"),
        None,
        started,
    );

    let (updates, receiver) = mpsc::channel::<Update>();
    let specs = readers::all(options);
    let has_readers = !specs.is_empty();
    let mut state = Loop {
        screen,
        // Raw mode only on a terminal; `Input` restores it on every way out of this function.
        input: Input::new(live),
        updates: updates.clone(),
        quit: QuitRule::default(),
        auto: AutoUpdate::new(machine::auto_update_names(&machine::settings()), updates.clone()),
        restart: AutoRestart::new(
            machine::settings().sessions_auto_restart,
            config::repo_root::root(),
            updates.clone(),
        ),
        tasks: TaskAlerts::new(
            machine::settings().tasks,
            machine::settings().task_idle_minutes,
            updates.clone(),
        ),
        schedule: ScheduleDelivery::new(machine::settings().schedule, updates.clone()),
        disk: disk_alert(updates.clone()),
        github: GithubNews::new(machine::settings().github_comments, updates.clone()),
        events: event_recorder(),
        // The question about an ssh key is asked from the loop, when the ssh card arrives, and only where `ssh-add` can read the keyboard.
        offer: KeyOffer {
            ask: machine::settings().ssh_agent_ask,
            terminal: live && terminal::is_tty(libc::STDIN_FILENO),
            asked: false,
        },
        quota: quota_session_for(options, updates.clone()),
        tree: TreeApply::new(crate::watch::cli::tree::runtime_for(options), updates.clone()),
    };
    state.input.start(&updates);
    let mut readers = Readers::new();
    for spec in specs {
        readers.spawn_spec(spec, updates.clone());
    }

    let sample = Duration::from_secs(options.sample_seconds);
    'watching: loop {
        let now = now_ms();
        state.screen.redraw(now);
        let first = receiver.recv_timeout(sample).unwrap_or(Update::Tick);
        for update in std::iter::once(first).chain(std::iter::from_fn(|| receiver.try_recv().ok())) {
            if state.apply(update) == Next::Leave {
                break 'watching;
            }
        }
        if terminal::stop_requested() {
            break;
        }
        state.on_own(now_ms());
        if !live {
            state
                .screen
                .off_terminal_tick(now_ms(), options.panel_seconds, started, has_readers);
            terminal::stdout_gone();
        }
    }

    // Record the stop first, and only then restore the terminal and end the threads.
    let now = now_ms();
    let watched = state.screen.watched(now);
    state.events.finish(now);
    state.screen.finish();
    state.screen.say(
        Mark::Watch,
        msg!(
            "watch.event.stopped",
            "harness watch を終了した（監視した時間 {watched}）",
            watched = watched
        ),
        None,
        now,
    );
    state.input.suspend();
    readers.stop(Duration::from_secs(1));
    if live {
        // Leave below the drawn screen, so the shell prompt does not land on the frame.
        terminal::stream_lines(&[String::new()]);
    }
    0
}
