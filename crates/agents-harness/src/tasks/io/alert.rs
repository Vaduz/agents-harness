//! Telling the Organizer that a task is late: the part of the notice that writes the log and sends the message (→ docs/decisions/tasks.md#担当の遅れの知らせの記録と文面は-tasks-が持つ). The watch decides when a notice is due (`tasks::core::alert::due`) and shows the result; this decides the rest.

use std::path::Path;

use crate::message::core::target::Peer;
use crate::message::io::dirs::Dirs;
use crate::tasks::core::alert::{Due, alerted_event, notice_text, sent_text, still_due};
use crate::tasks::core::state::fold;
use crate::tasks::io::store::TaskLog;

/// What the notice needs from outside the log: the live session of the repository's Organizer, and sending a message to it.
pub trait World {
    fn organizer(&mut self, root: &Path) -> Option<Peer>;
    fn send(&mut self, dirs: &Dirs, target: &Peer, body: String) -> Result<(), String>;
}

/// A line for the dashboard: `warn` marks a failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub warn: bool,
    pub text: String,
}

/// Tells one due notice: finds the Organizer's session (without one nothing is written, so it is tried again), writes the `alerted` line under the log's lock after checking again that it is still due, then sends the message as `harness`. `minutes` is (idle threshold, gone gap). Returns the line to show, or nothing when there was nothing to tell.
pub fn tell(dirs: &Dirs, item: &Due, minutes: (u64, u64), world: &mut dyn World) -> Option<Told> {
    let target = world.organizer(&item.root)?;
    let log = TaskLog::of(dirs, &item.repo);
    let written = log.hold().and_then(|held| {
        if !still_due(&fold(&held.read().0), item) {
            return Ok(false);
        }
        held.append(&alerted_event(item, crate::iso::format(crate::clock::now_ms())))
            .map(|()| true)
    });
    match written {
        Ok(true) => {}
        Ok(false) => return None,
        Err(why) => return Some(Told { warn: true, text: why }),
    }
    let lang = crate::i18n::language::message_in(&item.root);
    Some(match world.send(dirs, &target, notice_text(lang, item, minutes)) {
        Ok(()) => Told {
            warn: false,
            text: sent_text(item),
        },
        Err(why) => Told { warn: true, text: why },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::core::event::{AlertKind, Kind, Role, sample};
    use crate::tempdir::TempDir;
    use std::path::PathBuf;

    struct Fake {
        organizer: bool,
        sent: Vec<String>,
    }

    impl World for Fake {
        fn organizer(&mut self, _root: &Path) -> Option<Peer> {
            self.organizer.then(|| Peer {
                ident: "claude-aaaa".into(),
                agent: "claude".into(),
                session_id: "aaaa".into(),
                pid: 1,
                pane: Some("%1".into()),
                tmux_session: Some("t".into()),
                role: Some("organizer".into()),
                cwd: "/clones/repo".into(),
                status: crate::session_status::Status::Idle,
                status_at_ms: None,
            })
        }

        fn send(&mut self, _dirs: &Dirs, _target: &Peer, body: String) -> Result<(), String> {
            self.sent.push(body);
            Ok(())
        }
    }

    fn log_with_task(scratch: &TempDir) -> (Dirs, String, TaskLog) {
        let dirs = Dirs {
            store: scratch.path.join("agents-harness/messages"),
            outbox: scratch.path.join("outbox"),
        };
        let repo = "repo-1".to_string();
        let log = TaskLog::of(&dirs, &repo);
        let held = log.hold().unwrap();
        let mut event = sample(Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: None,
            merge_method: None,
        });
        event.repo = repo.clone();
        held.append(&event).unwrap();
        drop(held);
        (dirs, repo, log)
    }

    #[test]
    fn a_notice_is_written_and_sent_once_per_phase_and_not_written_when_there_is_nobody_to_receive_it() {
        let scratch = TempDir::new("tasks-alert-io-").unwrap();
        let (dirs, repo, log) = log_with_task(&scratch);
        let item = |kind| Due {
            repo: repo.clone(),
            root: PathBuf::from("/clones/repo"),
            clone: "repo4".into(),
            issue: "656".into(),
            worker: 4,
            kind,
        };
        // Failing: no Organizer session to receive it, so nothing is written (the notice is tried again).
        let mut nobody = Fake {
            organizer: false,
            sent: Vec::new(),
        };
        tell(&dirs, &item(AlertKind::Idle), (30, 3), &mut nobody);
        assert!(nobody.sent.is_empty());
        assert_eq!(log.read().0.len(), 1);
        // Passing: the first time it is written and sent; the second time (a watch that restarted) it is neither.
        let mut world = Fake {
            organizer: true,
            sent: Vec::new(),
        };
        let first = tell(&dirs, &item(AlertKind::Idle), (30, 3), &mut world);
        let second = tell(&dirs, &item(AlertKind::Idle), (30, 3), &mut world);
        // The line for the dashboard: told once, not a warning; nothing the second time.
        assert_eq!(
            first,
            Some(Told {
                warn: false,
                text: sent_text(&item(AlertKind::Idle))
            })
        );
        assert_eq!(second, None);
        assert_eq!(world.sent.len(), 1, "{:?}", world.sent);
        // The repository writes no `[language] message`, so the notice is English (the display language of this test is Japanese).
        assert!(
            world.sent[0].contains("30 minutes")
                && world.sent[0].contains("Issue 656")
                && !world.sent[0].contains("分"),
            "{:?}",
            world.sent
        );
        let events = log.read().0;
        assert_eq!(events.len(), 2);
        assert_eq!(events[1].kind.name(), "alerted");
        assert_eq!(events[1].by.role, Role::Harness);
        // The other kind is told once too, with its own words.
        tell(&dirs, &item(AlertKind::NoSession), (30, 3), &mut world);
        assert_eq!(world.sent.len(), 2);
        assert!(
            world.sent[1].contains("3 minutes") && world.sent[1].contains("withdraw"),
            "{:?}",
            world.sent
        );
        // A task that is no longer working (the Organizer withdrew it while the notice was on its way) is not told.
        let held = log.hold().unwrap();
        let mut withdrawn = sample(Kind::Withdrawn { reason: None });
        withdrawn.repo = repo.clone();
        held.append(&withdrawn).unwrap();
        drop(held);
        let mut late = Fake {
            organizer: true,
            sent: Vec::new(),
        };
        let mut fresh = item(AlertKind::Idle);
        fresh.issue = "656".into();
        tell(&dirs, &fresh, (30, 3), &mut late);
        assert!(late.sent.is_empty());
    }

    // A repository that writes `[language] message = "ja"` gets the Japanese notice: the language is read from the config of the repository the task belongs to (`item.root`). Failing example: the English notice with the setting written.
    #[test]
    fn a_repository_that_writes_ja_gets_the_japanese_notice() {
        let scratch = TempDir::new("tasks-alert-io-ja-").unwrap();
        let (dirs, repo, _log) = log_with_task(&scratch);
        let root = scratch.path.join("repo");
        std::fs::create_dir_all(root.join(".config")).unwrap();
        std::fs::write(
            root.join(".config/agent-harness.toml"),
            "[language]\nmessage = \"ja\"\n",
        )
        .unwrap();
        let item = Due {
            repo,
            root,
            clone: "repo4".into(),
            issue: "656".into(),
            worker: 4,
            kind: AlertKind::Idle,
        };
        let mut world = Fake {
            organizer: true,
            sent: Vec::new(),
        };
        tell(&dirs, &item, (30, 3), &mut world);
        assert_eq!(world.sent.len(), 1, "{:?}", world.sent);
        assert!(
            world.sent[0].contains("30 分") && world.sent[0].contains("Issue 656"),
            "{:?}",
            world.sent
        );
    }

    struct Broken;

    impl World for Broken {
        fn organizer(&mut self, root: &Path) -> Option<Peer> {
            Fake {
                organizer: true,
                sent: Vec::new(),
            }
            .organizer(root)
        }

        fn send(&mut self, _dirs: &Dirs, _target: &Peer, _body: String) -> Result<(), String> {
            Err("no way to send".into())
        }
    }

    // A send that fails is shown as a warning with the reason. Failing example: the failure shown as a sent notice.
    #[test]
    fn a_failed_send_is_a_warning_line_with_the_reason() {
        let scratch = TempDir::new("tasks-alert-io-fail-").unwrap();
        let (dirs, repo, _log) = log_with_task(&scratch);
        let item = Due {
            repo,
            root: PathBuf::from("/clones/repo"),
            clone: "repo4".into(),
            issue: "656".into(),
            worker: 4,
            kind: AlertKind::Idle,
        };
        assert_eq!(
            tell(&dirs, &item, (30, 3), &mut Broken),
            Some(Told {
                warn: true,
                text: "no way to send".into()
            })
        );
    }
}
