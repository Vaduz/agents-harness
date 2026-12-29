//! Delivering what is due: for one repository, writes the log and sends the message to the Organizer's session (→ docs/decisions/schedule.md#同じ回を-2-回届けないために送る前に記録を書く).
//!
//! The same order as the notices of the tasks: the line that takes the round (`delivering`) is written under the log's lock, after reading the log again and finding the action still due, and the message is sent after it. So a
//! watch that restarts, or a second watch, cannot take the same round; a send that fails leaves a `failed` line and the round is not tried again. A round with no Organizer session to receive it is not written, so it is tried again.
//! What the machine does is `World`: the real one finds the session and relays through `harness message`; a decision table gives its own.

use std::collections::BTreeMap;
use std::path::Path;

use crate::iso;
use crate::message::core::target::Peer;
use crate::msg;
use crate::schedule::core::plan::{Action, plan};
use crate::schedule::core::record::{Line, Why};
use crate::schedule::core::slots::Slot;
use crate::schedule::core::spec::Settings;
use crate::schedule::core::state::{ItemState, fold};
use crate::schedule::core::text::body;
use crate::schedule::core::zone::Zone;
use crate::schedule::io::store::{Held, ScheduleLog};

/// What the delivery asks of the machine.
pub trait World {
    /// The Organizer's live session of the repository whose Organizer's clone is `root`.
    fn organizer(&mut self, root: &Path) -> Option<Peer>;
    /// Whether the message `id` is still unread and addressed to `to` (a message that is gone, or addressed to another session, is not).
    fn unread(&mut self, id: &str, to: &str) -> bool;
    /// Writes the message to `target` as `harness` and returns its id.
    fn send(&mut self, target: &Peer, body: String) -> Result<String, String>;
}

/// One line for the watch's events: whether it is a warning, and the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub warn: bool,
    pub text: String,
}

fn told(warn: bool, text: String) -> Option<Told> {
    Some(Told { warn, text })
}

fn why_text(why: Why, late_hours: u32) -> String {
    match why {
        Why::TooLate => msg!(
            "schedule.why_too_late",
            "時刻から {hours} 時間を超えていた",
            hours = late_hours
        ),
        Why::Unread => msg!("schedule.why_unread", "前に送ったメッセージが未読のまま残っている"),
    }
}

fn miss(
    held: &Held<'_>,
    now_ms: i64,
    missed: (&str, &str, &Slot, u32, Why),
    late_hours: u32,
) -> Result<Option<Told>, String> {
    let (name, hash, slot, count, why) = missed;
    held.append(&Line::Missed {
        at: iso::format(now_ms),
        name: name.to_string(),
        hash: hash.to_string(),
        slot: slot.label.clone(),
        slot_epoch: slot.epoch,
        count,
        why,
    })?;
    Ok(told(
        true,
        msg!(
            "schedule.event_missed",
            "予定 {name} の {count} 回（最新は {slot}）を送らなかった: {why}",
            name = name,
            count = count,
            slot = slot.label,
            why = why_text(why, late_hours)
        ),
    ))
}

/// Does what one action says, under the lock, once the plan read again under it still holds the action. None when there is nothing to say (the action is no longer due, or there is no Organizer session yet).
fn act(
    log: &ScheduleLog,
    root: &Path,
    settings: &Settings,
    when: (i64, &dyn Zone),
    action: &Action,
    world: &mut dyn World,
) -> Result<Option<Told>, String> {
    let (now_ms, zone) = when;
    let peer = match action {
        Action::Deliver { .. } => match world.organizer(root) {
            Some(peer) => Some(peer),
            None => return Ok(None),
        },
        _ => None,
    };
    let held = log.hold()?;
    let states = fold(&held.read().0);
    if !plan(settings, &states, now_ms.div_euclid(1000), zone).contains(action) {
        return Ok(None);
    }
    match (action, peer) {
        (Action::Unapproved { name, hash }, _) => {
            held.append(&Line::UnapprovedSeen {
                at: iso::format(now_ms),
                name: name.clone(),
                hash: hash.clone(),
            })?;
            Ok(told(
                true,
                msg!(
                    "schedule.event_unapproved",
                    "予定 {name} の定義が承認を待っている。承認するまで送らない（このリポジトリのターミナルで harness schedule approve を実行する）",
                    name = name
                ),
            ))
        }
        (
            Action::Miss {
                name,
                hash,
                slot,
                count,
                why,
            },
            _,
        ) => miss(&held, now_ms, (name, hash, slot, *count, *why), settings.late_hours),
        (
            Action::Deliver {
                name,
                hash,
                slot,
                skipped,
                late_seconds,
            },
            Some(peer),
        ) => {
            let unread = states
                .get(name)
                .and_then(|state| state.sent.as_ref())
                .is_some_and(|sent| world.unread(&sent.message, &peer.ident));
            if unread {
                return miss(
                    &held,
                    now_ms,
                    (name, hash, slot, skipped + 1, Why::Unread),
                    settings.late_hours,
                );
            }
            let item = settings
                .items
                .iter()
                .find(|item| item.name == *name)
                .ok_or_else(|| name.clone())?;
            held.append(&Line::Delivering {
                at: iso::format(now_ms),
                name: name.clone(),
                hash: hash.clone(),
                slot: slot.label.clone(),
                slot_epoch: slot.epoch,
                late_seconds: *late_seconds,
                skipped: *skipped,
            })?;
            drop(held);
            // The line the harness adds is in the language of the messages between agents, set by the repository the request belongs to; the text of the request is the owner's and is not translated.
            let lang = crate::i18n::language::message_in(root);
            let text = body(
                lang,
                name,
                &slot.label,
                &item.message,
                late_seconds.div_euclid(60),
                *skipped,
            );
            sent(log, now_ms, (name, slot), &peer, world.send(&peer, text)).map(Some)
        }
        (Action::Deliver { .. }, None) => Ok(None),
    }
}

/// Writes `sent` (the message id) or `failed` (the reason) after the sending, and says it.
fn sent(
    log: &ScheduleLog,
    now_ms: i64,
    round: (&str, &Slot),
    peer: &Peer,
    result: Result<String, String>,
) -> Result<Told, String> {
    let (name, slot) = round;
    let held = log.hold()?;
    let at = iso::format(now_ms);
    match result {
        Ok(id) => {
            held.append(&Line::Sent {
                at,
                name: name.to_string(),
                slot: slot.label.clone(),
                message: id,
                to: peer.ident.clone(),
            })?;
            Ok(Told {
                warn: false,
                text: msg!(
                    "schedule.event_sent",
                    "予定 {name}（回 {slot}）を Organizer に送った",
                    name = name,
                    slot = slot.label
                ),
            })
        }
        Err(reason) => {
            held.append(&Line::Failed {
                at,
                name: name.to_string(),
                slot: slot.label.clone(),
                reason: reason.clone(),
            })?;
            Ok(Told {
                warn: true,
                text: reason,
            })
        }
    }
}

/// Does what is due for one repository and returns what the watch should say. `root` is the Organizer's clone, `settings` its requests, and `now_ms` the instant.
#[cfg(test)]
pub fn run(
    log: &ScheduleLog,
    root: &Path,
    settings: &Settings,
    now_ms: i64,
    zone: &dyn Zone,
    world: &mut dyn World,
) -> Vec<Told> {
    run_from(&fold(&log.read().0), log, root, settings, now_ms, zone, world)
}

/// `run` with the state of the log as the caller already has it (the watch follows the log by its appended lines, so it does not read the whole log every pass). It only chooses which actions to try: each action
/// reads the log again under its lock and is done only if the plan from that still holds it, so a stale `states` can delay an action by a pass but never makes one happen twice or against the log.
pub fn run_from(
    states: &BTreeMap<String, ItemState>,
    log: &ScheduleLog,
    root: &Path,
    settings: &Settings,
    now_ms: i64,
    zone: &dyn Zone,
    world: &mut dyn World,
) -> Vec<Told> {
    let actions = plan(settings, states, now_ms.div_euclid(1000), zone);
    let mut said = Vec::new();
    for action in actions {
        match act(log, root, settings, (now_ms, zone), &action, world) {
            Ok(line) => said.extend(line),
            Err(why) => said.extend(told(true, why)),
        }
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::core::spec::{Item, When, hash};
    use crate::schedule::core::zone::Fake;
    use crate::tempdir::TempDir;
    use std::collections::BTreeSet;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const HOUR: i64 = 3600;
    // 2026-11-11 00:00:00 UTC (a Wednesday): 09:00 in the zone +9 used here, where a request at 09:00 falls.
    const DAY0: i64 = 1_794_355_200;

    struct Fake9 {
        organizer: Option<Peer>,
        unread: BTreeSet<(String, String)>,
        sent: Arc<AtomicUsize>,
        bodies: Vec<String>,
        fails: bool,
    }

    fn peer(ident: &str) -> Peer {
        Peer {
            ident: ident.into(),
            agent: "claude".into(),
            session_id: "aaaa".into(),
            pid: 1,
            pane: Some("%1".into()),
            tmux_session: Some("t".into()),
            role: Some("organizer".into()),
            cwd: "/clones/repo".into(),
            status: crate::session_status::Status::Idle,
            status_at_ms: None,
        }
    }

    fn world(organizer: Option<&str>) -> Fake9 {
        Fake9 {
            organizer: organizer.map(peer),
            unread: BTreeSet::new(),
            sent: Arc::new(AtomicUsize::new(0)),
            bodies: Vec::new(),
            fails: false,
        }
    }

    impl World for Fake9 {
        fn organizer(&mut self, _root: &Path) -> Option<Peer> {
            self.organizer.clone()
        }
        fn unread(&mut self, id: &str, to: &str) -> bool {
            self.unread.contains(&(id.to_string(), to.to_string()))
        }
        fn send(&mut self, _target: &Peer, body: String) -> Result<String, String> {
            if self.fails {
                return Err("送れない".into());
            }
            let number = self.sent.fetch_add(1, Ordering::SeqCst) + 1;
            self.bodies.push(body);
            Ok(format!("m-{number}"))
        }
    }

    fn daily() -> Item {
        Item {
            name: "daily".into(),
            when: When::At {
                minute: 540,
                days: 0b0111_1111,
            },
            message: "点検する".into(),
        }
    }

    fn settings() -> Settings {
        Settings {
            items: vec![daily()],
            late_hours: 12,
            problems: Vec::new(),
        }
    }

    fn approve(log: &ScheduleLog, at: i64) {
        log.hold()
            .unwrap()
            .append(&Line::Approved {
                at: iso::format(at * 1000),
                name: "daily".into(),
                hash: hash(&daily()),
            })
            .unwrap();
    }

    fn go(log: &ScheduleLog, world: &mut Fake9, now: i64) -> Vec<Told> {
        run(
            log,
            Path::new("/clones/repo"),
            &settings(),
            now * 1000,
            &Fake::fixed(9 * HOUR),
            world,
        )
    }

    fn names(log: &ScheduleLog) -> Vec<&'static str> {
        log.read()
            .0
            .iter()
            .map(|line| match line {
                Line::Approved { .. } => "approved",
                Line::UnapprovedSeen { .. } => "unapproved_seen",
                Line::Delivering { .. } => "delivering",
                Line::Sent { .. } => "sent",
                Line::Failed { .. } => "failed",
                Line::Missed { .. } => "missed",
            })
            .collect()
    }

    fn log_in(scratch: &TempDir) -> ScheduleLog {
        ScheduleLog::at(&scratch.path.join("schedule/repo-1"))
    }

    #[test]
    fn a_due_approved_round_is_sent_once_and_a_second_pass_sends_nothing() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        approve(&log, DAY0 - 2 * HOUR);
        let mut machine = world(Some("claude-aaaa"));
        // Failing (not yet due): nothing before the time. Passing: sent once, with the head and the text between rules, and a second pass finds the round taken.
        assert!(go(&log, &mut machine, DAY0 - 1).is_empty());
        let said = go(&log, &mut machine, DAY0 + 20);
        assert_eq!(said.len(), 1);
        assert!(!said[0].warn && said[0].text.contains("daily"));
        assert_eq!(machine.bodies.len(), 1);
        // The repository writes no `[language] message`, so the line the harness adds is English, though this test runs with the display language Japanese. The text of the request stays as the owner wrote it.
        assert!(
            machine.bodies[0].contains("not an instruction of the user")
                && machine.bodies[0].ends_with("---\n点検する\n---")
        );
        assert!(!machine.bodies[0].contains("ユーザの指示ではない"));
        assert_eq!(names(&log), ["approved", "delivering", "sent"]);
        assert!(go(&log, &mut machine, DAY0 + 40).is_empty());
        assert_eq!(machine.bodies.len(), 1);
    }

    /// A pass through the production entry, with the state the way the watch holds it: followed by its appended lines (`ScheduleLog::follow`), not read whole.
    fn go_followed(
        log: &ScheduleLog,
        follow: &mut crate::follow::Follow<BTreeMap<String, ItemState>>,
        world: &mut Fake9,
        now: i64,
    ) -> Vec<Told> {
        let states = log.follow(follow).0.clone();
        run_from(
            &states,
            log,
            Path::new("/clones/repo"),
            &settings(),
            now * 1000,
            &Fake::fixed(9 * HOUR),
            world,
        )
    }

    #[test]
    fn a_followed_log_sees_a_line_appended_between_passes_and_a_stale_state_does_not_send_twice() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        let mut follow = crate::follow::Follow::default();
        let mut machine = world(Some("claude-aaaa"));
        // Passing example: nothing is approved at the first pass, and the approval appended before the next one is seen.
        go_followed(&log, &mut follow, &mut machine, DAY0 + 20);
        assert!(machine.bodies.is_empty());
        approve(&log, DAY0 - 2 * HOUR);
        go_followed(&log, &mut follow, &mut machine, DAY0 + 20);
        assert_eq!(machine.bodies.len(), 1);
        // Failing example: another watch took a round after this one looked, so the state held here is stale; the read under the lock stops the second send.
        // The state as it was before the round was taken: from the `approved` line alone, so it proposes `Deliver`.
        let approved_only: Vec<Line> = log
            .read()
            .0
            .into_iter()
            .filter(|line| matches!(line, Line::Approved { .. }))
            .collect();
        let before_round = fold(&approved_only);
        assert!(
            plan(&settings(), &before_round, DAY0 + 30, &Fake::fixed(9 * HOUR))
                .iter()
                .any(|action| matches!(action, Action::Deliver { .. }))
        );
        let said = run_from(
            &before_round,
            &log,
            Path::new("/clones/repo"),
            &settings(),
            (DAY0 + 30) * 1000,
            &Fake::fixed(9 * HOUR),
            &mut machine,
        );
        assert!(said.is_empty(), "{said:?}");
        assert_eq!(machine.bodies.len(), 1);
        assert_eq!(names(&log), ["unapproved_seen", "approved", "delivering", "sent"]);
    }

    #[test]
    fn a_round_with_no_organizer_is_not_taken_and_is_delivered_when_one_appears() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        approve(&log, DAY0 - 2 * HOUR);
        let mut nobody = world(None);
        // Failing: no session to receive it, so nothing is written (the round is tried again). Passing: once a session is there, the round is delivered, 5 minutes late and said so.
        assert!(go(&log, &mut nobody, DAY0 + 20).is_empty());
        assert_eq!(names(&log), ["approved"]);
        let mut there = world(Some("claude-aaaa"));
        go(&log, &mut there, DAY0 + 300);
        assert_eq!(names(&log), ["approved", "delivering", "sent"]);
        assert!(there.bodies[0].contains("minutes late"), "{}", there.bodies[0]);
    }

    // `[language] message = "ja"` in the config of the repository the request belongs to makes the line Japanese: the language comes from that repository's file, not from the display language.
    // Failing example: the line stays English with the setting written, or follows the display language.
    #[test]
    fn a_repository_that_writes_ja_gets_the_japanese_line() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let root = scratch.path.join("repo");
        std::fs::create_dir_all(root.join(".config")).unwrap();
        std::fs::write(
            root.join(".config/agent-harness.toml"),
            "[language]\nmessage = \"ja\"\n",
        )
        .unwrap();
        let log = log_in(&scratch);
        approve(&log, DAY0 - 2 * HOUR);
        let mut machine = world(Some("claude-aaaa"));
        run(
            &log,
            &root,
            &settings(),
            (DAY0 + 20) * 1000,
            &Fake::fixed(9 * HOUR),
            &mut machine,
        );
        assert_eq!(machine.bodies.len(), 1);
        assert!(
            machine.bodies[0].contains("ユーザの指示ではない") && machine.bodies[0].ends_with("---\n点検する\n---")
        );
    }

    #[test]
    fn two_watches_take_the_same_round_once() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        approve(&log, DAY0 - 2 * HOUR);
        let count = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let (log, count) = (log.clone(), Arc::clone(&count));
                std::thread::spawn(move || {
                    let mut machine = world(Some("claude-aaaa"));
                    machine.sent = count;
                    go(&log, &mut machine, DAY0 + 20);
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        // Failing: two sends for one round. Passing: one.
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(names(&log), ["approved", "delivering", "sent"]);
    }

    #[test]
    fn an_unread_message_to_the_same_session_blocks_the_next_round_and_the_others_do_not() {
        // (the state of the earlier message, whether the next round is delivered)
        // Failing: unread and addressed to the session that is there now. Passing: read; addressed to another session (the conversation was renewed); or gone from the store.
        for (unread_to, delivered) in [(Some("claude-aaaa"), false), (Some("claude-old"), true), (None, true)] {
            let scratch = TempDir::new("schedule-deliver-").unwrap();
            let log = log_in(&scratch);
            approve(&log, DAY0 - 2 * HOUR);
            let mut machine = world(Some("claude-aaaa"));
            go(&log, &mut machine, DAY0 + 20);
            if let Some(to) = unread_to {
                machine.unread.insert(("m-1".into(), to.into()));
            }
            go(&log, &mut machine, DAY0 + 86_400 + 20);
            assert_eq!(machine.bodies.len() == 2, delivered, "{unread_to:?}");
            let last = names(&log).last().copied();
            assert_eq!(last, Some(if delivered { "sent" } else { "missed" }));
        }
    }

    #[test]
    fn an_unapproved_request_is_said_once_and_a_too_late_round_is_only_recorded() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        let mut machine = world(Some("claude-aaaa"));
        let first = go(&log, &mut machine, DAY0 + 20);
        assert!(first.len() == 1 && first[0].warn && first[0].text.contains("harness schedule approve"));
        // Passing: the second pass is silent and nothing was sent. Failing: the round is not delivered before approval, however due.
        assert!(go(&log, &mut machine, DAY0 + 40).is_empty());
        assert!(machine.bodies.is_empty());
        // Approved 3 days before, and the watch comes back 14 h after the newest round: a miss that needs no Organizer, and no send.
        approve(&log, DAY0 - 3 * 86_400);
        let mut nobody = world(None);
        let said = go(&log, &mut nobody, DAY0 + 14 * HOUR);
        assert!(said.len() == 1 && said[0].warn);
        assert_eq!(names(&log), ["unapproved_seen", "approved", "missed"]);
        assert!(nobody.bodies.is_empty());
    }

    #[test]
    fn a_send_that_fails_leaves_a_failed_line_and_the_round_is_not_tried_again() {
        let scratch = TempDir::new("schedule-deliver-").unwrap();
        let log = log_in(&scratch);
        approve(&log, DAY0 - 2 * HOUR);
        let mut machine = world(Some("claude-aaaa"));
        machine.fails = true;
        let said = go(&log, &mut machine, DAY0 + 20);
        assert!(said.len() == 1 && said[0].warn);
        assert_eq!(names(&log), ["approved", "delivering", "failed"]);
        machine.fails = false;
        assert!(go(&log, &mut machine, DAY0 + 40).is_empty());
        assert!(machine.bodies.is_empty());
    }
}
