//! What the screen loop does with what reaches it: a key, a typed line, a verb, and a quit; and what the watcher starts on its own initiative once the updates are applied.

use std::sync::mpsc::Sender;

use super::input::Input;
use crate::clock::now_ms;
use crate::msg;
use crate::watch::cli::auto_restart::AutoRestart;
use crate::watch::cli::auto_update::AutoUpdate;
use crate::watch::cli::disk_alert::DiskAlert;
use crate::watch::cli::dispatch::{self, Started};
use crate::watch::cli::event_recorder::EventRecorder;
use crate::watch::cli::github_news::GithubNews;
use crate::watch::cli::quota_session::QuotaSession;
use crate::watch::cli::schedule_delivery::ScheduleDelivery;
use crate::watch::cli::screen::Screen;
use crate::watch::cli::task_alerts::TaskAlerts;
use crate::watch::cli::tree::apply::TreeApply;
use crate::watch::core::interaction::{KeyContext, WatchAction, apply_key, toggle_focus};
use crate::watch::core::keys::Key;
use crate::watch::core::section::{ActionDone, Section, Update};
use crate::watch::core::ssh_agent::should_offer_key;
use crate::watch::core::targets::{TargetKind, WatchTarget, watch_targets};
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::core::types::machine::SshAgentCard;
use crate::watch::core::verbs::{WatchCommand, action_label, help_lines, parse_watch_command};
use crate::watch::io::terminal;

/// The state of the quit rule: the first attempt while a verb runs is refused, because leaving mid-restart can strand a half-stopped server. It does not refuse for
/// ever, or there would be no way out: a second Ctrl-C or `quit` leaves anyway.
#[derive(Default)]
pub(super) struct QuitRule {
    insisted: bool,
}

/// The question about adding an ssh key: whether it is asked at all (`ask`, from the settings), whether the watch is on a terminal, and whether it was already
/// asked in this watch. An agent that was not reachable at the start and is found empty later is asked about then, so the question comes from the loop and not
/// from the start of the watch (→ docs/decisions/architecture.md#watch-が-ssh-の鍵を足すかの質問は設定で選び既定は尋ねず尋ねるときは画面の-loop-から-1-度だけ尋ねる).
pub(super) struct KeyOffer {
    pub(super) ask: bool,
    pub(super) terminal: bool,
    pub(super) asked: bool,
}

/// What the loop does after a key.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    Go,
    Leave,
}

/// Everything the loop touches besides the screen.
pub(super) struct Loop {
    pub(super) screen: Screen,
    pub(super) input: Input,
    pub(super) updates: Sender<Update>,
    pub(super) quit: QuitRule,
    /// The CLI updates the watcher starts by itself. They run a child too, so a typed verb waits for them, and they wait for a typed verb (`busy`).
    pub(super) auto: AutoUpdate,
    /// The restart of an idle session that runs an older version of its CLI. It stops a session and starts a pane's shell, so it follows the same rule: one at a time, and a typed verb waits for it.
    pub(super) restart: AutoRestart,
    /// The notices about tasks (the session of a task is gone, or its Worker stays idle). It sends a message from a thread, so a typed verb is not made to wait for it, and it waits for the others.
    pub(super) tasks: TaskAlerts,
    /// The requests of `[schedule]` that the owner approved, delivered to the Organizer at their times. It sends a message from a thread, like the notices above.
    pub(super) schedule: ScheduleDelivery,
    /// The notice that the free space of the disk is low, told to the Organizer of the repository the watch runs in. It sends a message from a thread, like the two above.
    pub(super) disk: DiskAlert,
    /// New comments and reviews on GitHub, told to the Organizer of each repository. It reads GitHub and sends from a thread, like the three above.
    pub(super) github: GithubNews,
    /// The events log. It appends a few small lines at a sample and starts no child, so it waits for nothing.
    pub(super) events: EventRecorder,
    /// The send that opens a closed quota window. It runs a child too, under the same rule: one at a time, and a typed verb waits for it.
    pub(super) quota: QuotaSession,
    /// The clone group's acting side (merge, install, restart): it runs a worker too, so a typed verb waits for it and it waits for a typed verb.
    pub(super) tree: TreeApply,
    pub(super) offer: KeyOffer,
}

impl Loop {
    /// What is running that a new verb has to wait for, as the words of the refusal; None when nothing is.
    fn running(&self) -> Option<String> {
        self.screen
            .ui
            .busy
            .clone()
            .or_else(|| {
                self.auto
                    .is_running()
                    .then(|| msg!("watch.loop.auto_update", "自動の更新"))
                    .or_else(|| {
                        self.restart
                            .is_running()
                            .then(|| msg!("watch.loop.auto_restart", "セッションの自動の再起動"))
                    })
                    .or_else(|| {
                        self.quota
                            .sending()
                            .then(|| msg!("watch.loop.quota_session", "クォータのウィンドウを開ける送信"))
                    })
            })
            .or_else(|| {
                self.tree
                    .is_running()
                    .then(|| msg!("watch.loop.tree_work", "clone グループの処理（pull・再起動）"))
            })
    }

    /// Decides to ask whether to add an ssh key, and says the question; the caller then runs the `add` verb the person could type: the same busy rule, the same event log,
    /// the same terminal hand-over. Returns the target of that verb, or None when nothing is asked. It asks at most once
    /// per watch. If something is running at that moment, nothing is asked and `asked` stays false, so the next card the ssh reader sends (one a minute) asks instead:
    /// a refusal because of a busy child is not a question that was shown.
    fn take_offer(&mut self, card: &SshAgentCard) -> Option<WatchTarget> {
        if !should_offer_key(self.offer.ask, self.offer.terminal, self.offer.asked, card) || self.running().is_some() {
            return None;
        }
        let target = watch_targets(&self.screen.panel)
            .into_iter()
            .find(|target| target.kind == TargetKind::Ssh)?;
        self.offer.asked = true;
        self.screen.say(
            Mark::Prompt,
            msg!(
                "watch.loop.ssh_offer",
                "ssh-agent にキーが無い。今追加する（Ctrl-C で中止）:"
            ),
            None,
            now_ms(),
        );
        Some(target)
    }

    fn request_quit(&mut self) -> Next {
        if let Some(busy) = self.screen.ui.busy.clone()
            && !self.quit.insisted
        {
            self.quit.insisted = true;
            self.screen.ui.status = Some(msg!(
                "watch.loop.busy_quit",
                "実行中: {busy} - もう一度 Ctrl-C（または quit）で、実行したまま終了する",
                busy = busy
            ));
            return Next::Go;
        }
        Next::Leave
    }

    /// Starts one verb. This does not wait: the event log and the bottom line say when it finished. One at a time, because an install or a build takes tens of
    /// seconds and two overlapping would make it impossible to tell whose result is whose.
    fn start_verb(&mut self, target: &WatchTarget, verb: &str) {
        let running = self.running();
        if let Some(busy) = running {
            self.screen.ui.status = Some(msg!("watch.loop.busy", "実行中: {busy} - 終わるまで待つ", busy = busy));
            return;
        }
        self.screen.ui.busy = Some(action_label(target, verb));
        self.screen
            .say(Mark::Cmd, format!("{verb} {} ...", target.key), None, now_ms());
        match dispatch::start(target, verb, &self.updates, now_ms) {
            Started::Running => {}
            Started::Foreground(run) => self.run_foreground(run, target, verb),
        }
    }

    /// Runs a verb that needs the terminal for itself: raw mode and the key reader are given up, one blank row separates the frame from the question, and
    /// everything is taken back afterwards. Nothing is drawn meanwhile: a frame must not overwrite a question the person is answering.
    fn run_foreground(
        &mut self,
        run: fn(&WatchTarget, &str, &dispatch::ActionContext) -> bool,
        target: &WatchTarget,
        verb: &str,
    ) {
        let began = std::time::Instant::now();
        self.input.suspend();
        terminal::stream_lines(&[String::new()]);
        let ok = dispatch::run_foreground(run, target, verb, &self.updates, now_ms);
        self.input.start(&self.updates);
        let _ = self.updates.send(Update::Done(ActionDone {
            target: target.key.clone(),
            verb: verb.to_string(),
            ok,
            elapsed_ms: u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
        }));
    }

    /// Reads a typed line into one of: stop, refuse, show help, fold a pane, run a verb.
    fn submit(&mut self, line: &str) -> Next {
        let target = self
            .screen
            .targets
            .iter()
            .find(|target| Some(target.key.as_str()) == self.screen.ui.selected.as_deref())
            .cloned();
        match parse_watch_command(line, target.as_ref()) {
            WatchCommand::Quit => return self.request_quit(),
            WatchCommand::Error(message) => self.screen.ui.status = Some(message),
            WatchCommand::Help => {
                for line in help_lines() {
                    self.screen.say(
                        Mark::Info,
                        line,
                        Some(crate::watch::core::types::event::Tone::Dim),
                        now_ms(),
                    );
                }
            }
            WatchCommand::None => {}
            // Focusing a pane is presentation, so it does not take the path that starts children.
            WatchCommand::Run { target, verb } if target.kind == TargetKind::Pane => {
                let _ = verb;
                self.screen.ui = toggle_focus(&self.screen.ui, &target.id);
            }
            WatchCommand::Run { target, verb } => self.start_verb(&target, verb),
        }
        Next::Go
    }

    /// Consumes one key into one of: redraw, run a command, stop.
    fn key(&mut self, key: Key) -> Next {
        let (ui, action) = apply_key(
            &self.screen.ui,
            key,
            &KeyContext {
                targets: &self.screen.targets,
                scroll_max: &self.screen.scroll_max,
            },
        );
        self.screen.ui = ui;
        match action {
            WatchAction::None | WatchAction::Redraw => Next::Go,
            WatchAction::Quit => self.request_quit(),
            WatchAction::Submit(line) => self.submit(&line),
        }
    }

    /// Applies one thing that reached the loop.
    pub(super) fn apply(&mut self, update: Update) -> Next {
        let now = now_ms();
        match update {
            Update::Tick => {}
            Update::Key(key) => return self.key(key),
            Update::Section(section) => {
                let ssh = match &section {
                    Section::Ssh(Some(card)) => Some(card.clone()),
                    _ => None,
                };
                self.screen.apply_section(section, now);
                if let Some(target) = ssh.and_then(|card| self.take_offer(&card)) {
                    self.start_verb(&target, "add");
                }
            }
            Update::Event(event) => self.screen.emit(event),
            Update::Done(done) => self.screen.finish_action(&done, now),
        }
        Next::Go
    }

    /// What the watcher does on its own initiative once the updates are applied. Each pass starts a child and does not wait for it, and is told whether a typed verb
    /// is running (`busy`), so there is never more than one child.
    pub(super) fn on_own(&mut self, now_ms: i64) {
        let verb_busy = self.screen.ui.busy.is_some();
        self.auto.pass(
            &self.screen.panel,
            now_ms,
            verb_busy || self.quota.sending() || self.tree.is_running() || self.restart.is_running(),
        );
        let busy = verb_busy || self.auto.is_running() || self.tree.is_running() || self.restart.is_running();
        self.quota.pass(&mut self.screen.panel, now_ms, busy);
        let busy = verb_busy || self.auto.is_running() || self.quota.sending() || self.restart.is_running();
        self.tree.pass(&mut self.screen.panel, now_ms, busy);
        // The restart is last, and not while a CLI update runs: a session restarted in the middle of `claude update` would come back on whichever binary the update had written by then.
        let busy = verb_busy || self.auto.is_running() || self.quota.sending() || self.tree.is_running();
        self.restart.pass(&self.screen.panel, now_ms, busy);
        let busy = verb_busy
            || self.auto.is_running()
            || self.quota.sending()
            || self.tree.is_running()
            || self.restart.is_running();
        self.tasks.pass(&self.screen.panel, now_ms, busy);
        let busy = busy || self.tasks.is_running();
        self.schedule.pass(&self.screen.panel, now_ms, busy);
        let busy = busy || self.schedule.is_running();
        self.disk.pass(&self.screen.panel, now_ms, busy);
        // It holds nothing else up: a read of GitHub may take long, and it starts no command a verb waits for.
        self.github.pass(&self.screen.panel, now_ms);
        if let Some(text) = self.events.pass(&self.screen.panel, now_ms) {
            self.screen.say(Mark::Info, text, Some(Tone::Dim), now_ms);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::section::Section;
    use std::path::PathBuf;
    use std::sync::mpsc;

    fn quiet_loop() -> (Loop, mpsc::Receiver<Update>) {
        let (updates, receiver) = mpsc::channel();
        let screen = Screen::new(crate::test_support::screen_setup());
        (
            Loop {
                screen,
                input: Input::new(false),
                auto: AutoUpdate::new(Vec::new(), updates.clone()),
                restart: AutoRestart::new(false, std::path::Path::new("/"), updates.clone()),
                tasks: TaskAlerts::new(false, 30, updates.clone()),
                schedule: ScheduleDelivery::new(false, updates.clone()),
                disk: DiskAlert::new(false, PathBuf::new(), updates.clone()),
                github: GithubNews::new(false, updates.clone()),
                events: EventRecorder::new(false, 90, None),
                quota: QuotaSession::new(Vec::new(), PathBuf::new(), updates.clone()),
                tree: TreeApply::new(None, updates.clone()),
                updates,
                quit: QuitRule::default(),
                offer: KeyOffer {
                    ask: false,
                    terminal: false,
                    asked: false,
                },
            },
            receiver,
        )
    }

    fn type_text(state: &mut Loop, text: &str) -> Next {
        let mut next = Next::Go;
        for ch in text.chars() {
            next = state.key(Key::Char(ch));
        }
        next
    }

    /// The tests never use a kind whose handler is real (a tool, a service, ssh): pressing its verb would start a child of the machine they run on.
    #[test]
    fn a_verb_whose_handler_fails_ends_failed_and_clears_busy() {
        let (mut state, receiver) = quiet_loop();
        // A server the panel lists, selected with Tab; `s` is its stop verb. The unit tests never set the process-wide clone runtime, so the server handler answers "there is no clone
        // group" with a warning and a failed end, which is the shape every failing handler takes. (A session is not a kind without a handler.)
        state.screen.apply_section(
            Section::Tree(Box::new(crate::watch::core::section::TreeSnapshot {
                repo: None,
                last_pull: None,
                next_check_seconds: None,
                servers: vec![crate::test_support::server_row()],
                access: std::collections::BTreeMap::new(),
                incoming: None,
            })),
            1,
        );
        state.screen.targets = crate::watch::core::targets::watch_targets(&state.screen.panel);
        while state.screen.ui.selected.as_deref() != Some("server:admin") {
            assert_eq!(state.key(Key::Tab), Next::Go);
        }
        assert_eq!(state.key(Key::Char('s')), Next::Go);
        assert_eq!(state.screen.ui.busy.as_deref(), Some("stop admin"));
        // Another verb while one runs is refused with the reason.
        assert_eq!(type_text(&mut state, ":stop"), Next::Go);
        assert_eq!(state.key(Key::Enter), Next::Go);
        assert!(
            state
                .screen
                .ui
                .status
                .as_deref()
                .is_some_and(|status| status.contains("stop admin")),
            "{:?}",
            state.screen.ui.status
        );
        // The handler table answers with a reason and a failed end, in this order, and the loop closes the verb on the end.
        //
        // (A blocking handler runs on a thread of its own, so the two updates are waited for.)
        let mut seen = Vec::new();
        while seen.len() < 2 {
            seen.push(
                receiver
                    .recv_timeout(crate::test_support::EVENT_LIMIT)
                    .expect("an update"),
            );
        }
        assert!(
            matches!(seen.as_slice(), [Update::Event(event), Update::Done(ActionDone { ok: false, .. })] if event.mark == Mark::Warn),
            "{seen:?}"
        );
        for update in seen {
            state.apply(update);
        }
        assert_eq!(state.screen.ui.busy, None);
        let texts: Vec<String> = state
            .screen
            .panel
            .events
            .iter()
            .map(|event| event.text.clone())
            .collect();
        assert!(
            texts
                .first()
                .is_some_and(|text| text.starts_with("stop server:admin ...")),
            "{texts:?}"
        );
        assert!(
            texts
                .last()
                .is_some_and(|text| text.contains("stop server:admin") && text.contains("0.0s")),
            "{texts:?}"
        );
        assert_eq!(
            state.screen.panel.events.last().map(|event| event.mark),
            Some(Mark::Error)
        );
        let flash = state.screen.ui.flash.clone().expect("a result on the bottom line");
        assert!(!flash.ok);
    }

    /// An ssh card that says the agent holds no key. The tests below never let the question run: it would start `ssh-add` on the machine they run on.
    fn empty_ssh() -> Update {
        Update::Section(Section::Ssh(Some(SshAgentCard {
            state: crate::watch::core::types::machine::SshState::Empty,
            keys: 0,
            error: None,
        })))
    }

    #[test]
    fn an_empty_agent_asks_nothing_unless_the_setting_and_a_terminal_say_so() {
        // Failing examples: the default setting, and the setting on but not on a terminal. Nothing is asked, nothing runs, and the question stays unasked.
        for (ask, terminal) in [(false, true), (true, false), (false, false)] {
            let (mut state, receiver) = quiet_loop();
            state.offer = KeyOffer {
                ask,
                terminal,
                asked: false,
            };
            assert_eq!(state.apply(empty_ssh()), Next::Go);
            assert_eq!(state.screen.ui.busy, None, "{ask} {terminal}");
            assert!(!state.offer.asked, "{ask} {terminal}");
            assert!(state.screen.panel.events.is_empty(), "{ask} {terminal}");
            assert!(receiver.try_recv().is_err(), "{ask} {terminal}");
        }
    }

    #[test]
    fn a_question_that_found_something_running_is_not_counted_as_asked() {
        // The setting is on and the terminal is there, but a verb is running: nothing is asked (no second child), and the question is still to come.
        let (mut state, receiver) = quiet_loop();
        state.offer = KeyOffer {
            ask: true,
            terminal: true,
            asked: false,
        };
        state.screen.ui.busy = Some("restart admin".to_string());
        assert_eq!(state.apply(empty_ssh()), Next::Go);
        assert!(!state.offer.asked);
        assert!(state.screen.panel.events.is_empty());
        assert!(receiver.try_recv().is_err());
        // Once the question was asked, an empty agent does not ask again, even when nothing is running.
        let (mut state, receiver) = quiet_loop();
        state.offer = KeyOffer {
            ask: true,
            terminal: true,
            asked: true,
        };
        assert_eq!(state.apply(empty_ssh()), Next::Go);
        assert_eq!(state.screen.ui.busy, None);
        assert!(receiver.try_recv().is_err());
    }

    #[test]
    fn the_question_names_the_ssh_target_says_itself_once_and_is_not_asked_again() {
        // Passing example: the setting is on, on a terminal, nothing is running, and the panel has the empty ssh card. The decision names the target of the `add` verb and
        // puts the question in the event log. (The verb itself is not started here: it would start `ssh-add` on the machine the test runs on.)
        let (mut state, _receiver) = quiet_loop();
        state.offer = KeyOffer {
            ask: true,
            terminal: true,
            asked: false,
        };
        let Update::Section(section) = empty_ssh() else {
            unreachable!()
        };
        state.screen.apply_section(section, 1);
        let card = state.screen.panel.ssh.clone().expect("the ssh card");
        let target = state.take_offer(&card).expect("a question");
        assert_eq!((target.kind, target.key.as_str()), (TargetKind::Ssh, "ssh:agent"));
        assert!(state.offer.asked);
        let prompts: Vec<_> = state
            .screen
            .panel
            .events
            .iter()
            .filter(|event| event.mark == Mark::Prompt)
            .collect();
        assert_eq!(prompts.len(), 1);
        // Failing example: asked once already, so the same card asks nothing and says nothing more.
        assert!(state.take_offer(&card).is_none());
        assert_eq!(
            state
                .screen
                .panel
                .events
                .iter()
                .filter(|event| event.mark == Mark::Prompt)
                .count(),
            1
        );
    }

    #[test]
    fn quitting_while_a_verb_runs_is_refused_once_and_then_allowed() {
        let (mut state, _receiver) = quiet_loop();
        // Passing example: nothing running leaves at once.
        assert_eq!(state.key(Key::CtrlC), Next::Leave);
        let (mut state, _receiver) = quiet_loop();
        state.screen.ui.busy = Some("restart admin".to_string());
        assert_eq!(state.key(Key::CtrlC), Next::Go);
        assert!(
            state
                .screen
                .ui
                .status
                .as_deref()
                .is_some_and(|status| status.contains("restart admin"))
        );
        assert_eq!(state.key(Key::CtrlC), Next::Leave, "the second attempt leaves anyway");
    }

    #[test]
    fn help_goes_to_the_event_log_and_focus_does_not_start_anything() {
        let (mut state, receiver) = quiet_loop();
        assert_eq!(type_text(&mut state, "h"), Next::Go);
        assert_eq!(state.screen.panel.events.len(), help_lines().len());
        assert!(
            state
                .screen
                .panel
                .events
                .iter()
                .all(|event| event.tone == Some(Tone::Dim))
        );
        // Typing the pane's cursor and `f` folds the pane without a verb ever starting.
        state.screen.targets = crate::watch::core::targets::watch_targets(&state.screen.panel);
        state.key(Key::Tab);
        assert_eq!(state.screen.ui.selected.as_deref(), Some("pane:event"));
        state.key(Key::Char('f'));
        assert_eq!(state.screen.ui.focus.as_deref(), Some("event"));
        assert_eq!(state.screen.ui.busy, None);
        assert!(receiver.try_recv().is_err());
    }
}
