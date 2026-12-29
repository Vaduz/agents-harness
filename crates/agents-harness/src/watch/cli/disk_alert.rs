//! The notice about the disk: the watch tells the Organizer of the repository it runs in, once, that the free space of the file system it runs in is under a tenth (→ docs/decisions/architecture.md#watch-はディスクの空きが少ないことを-organizer-へ-1-回だけ知らせる).
//!
//! The free space is the one the `MACHINE` row shows (the panel's resources), and the decision is `watch::core::disk_alert`, which the watch keeps in memory only. A thread finds the Organizer's live session in the repository of the directory the watch
//! was started in, and sends the message as `harness`. With no such session nothing is sent and nothing is remembered, so the next pass tries again. A repository other than that one is not told, and two watches on the machine send two
//! notices. Nothing is deleted or changed. `harness watch --once` never builds one of these.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use super::organizer::Teller;
use crate::clone_place::here_of;
use crate::message::core::target::Peer;
use crate::message::io::dirs::{self, Dirs};
use crate::msg;
use crate::watch::core::disk_alert::{Alarm, body};
use crate::watch::core::section::Update;
use crate::watch::core::sessions::resources::DiskUse;
use crate::watch::core::term::{format_bytes, format_percent};
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::stream_command::{Emit, emit_to};
use crate::worker_clone::Place;

/// How often a thread may be started to look for the Organizer, in milliseconds. A notice that has no session to go to is tried again at this pace, and the sessions are read from a thread each time.
const EVERY_MS: i64 = 15_000;

/// The notice of one `harness watch`.
pub struct DiskAlert {
    enabled: bool,
    here: PathBuf,
    updates: Sender<Update>,
    last_ms: i64,
    job: BackgroundJob,
    alarm: Arc<Mutex<Alarm>>,
}

impl DiskAlert {
    /// `here` is the directory the watch was started in: the file system the resources read, and the repository whose Organizer is told.
    pub fn new(enabled: bool, here: PathBuf, updates: Sender<Update>) -> DiskAlert {
        DiskAlert {
            enabled,
            here,
            updates,
            last_ms: 0,
            job: BackgroundJob::new(Some("watch-disk")),
            alarm: Arc::new(Mutex::new(Alarm::default())),
        }
    }

    /// Whether a thread is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    /// One pass: looks at the free space the panel holds, and starts the thread that tells it when it is due. Returns whether it started one.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64, busy: bool) -> bool {
        if !self.enabled {
            return false;
        }
        let disk = panel
            .resources
            .as_ref()
            .and_then(|found| found.machine.as_ref())
            .and_then(|machine| machine.disk);
        let due = self.alarm.lock().is_ok_and(|mut alarm| alarm.look(disk, now_ms));
        let (true, Some(disk), Ok(dirs)) = (due, disk, dirs::current()) else {
            return false;
        };
        if busy || self.is_running() || now_ms - self.last_ms < EVERY_MS {
            return false;
        }
        self.last_ms = now_ms;
        let (emit, alarm, here) = (
            emit_to(&self.updates, crate::clock::now_ms),
            Arc::clone(&self.alarm),
            self.here.clone(),
        );
        let started = self.job.start(move || {
            let mut world = Real {
                dirs,
                teller: Teller::new(emit.clone()),
            };
            run(&here, Some(disk), now_ms, &alarm, &emit, &mut world);
        });
        started.is_ok()
    }
}

/// What `run` asks of the machine: the Organizer's live session for the repository at `here`, and the sending of a message. The real one reads the sessions and relays through `harness message`; a decision table gives its own.
pub trait World {
    fn organizer(&mut self, here: &Path) -> Option<Peer>;
    fn send(&mut self, target: &Peer, body: String) -> Result<(), String>;
}

struct Real {
    dirs: Dirs,
    teller: Teller,
}

impl World for Real {
    /// The repository `here` belongs to (a clone of an Organizer or of a Worker, found by its neighbours), and in it the session that has the role, or the one at its root. A directory that is in no repository has none.
    fn organizer(&mut self, here: &Path) -> Option<Peer> {
        let root = crate::config::repo_root::find_root_from(Some(here))?;
        let place = here_of(&root);
        if place.place == Place::Outside {
            return None;
        }
        self.teller.organizer(&place.organizer_root)
    }

    fn send(&mut self, target: &Peer, body: String) -> Result<(), String> {
        self.teller.send(&self.dirs, target, body).map(|_| ())
    }
}

/// One look and, when it is due, one notice: the free space and the time come in as arguments, so a decision table hands in the values and the machine the real watch reads. With no Organizer session nothing is sent and nothing is remembered. A send
/// that fails is said on the screen and not tried again (it is dealt with), as the notices about tasks are.
pub fn run(here: &Path, disk: Option<DiskUse>, now_ms: i64, alarm: &Mutex<Alarm>, emit: &Emit, world: &mut dyn World) {
    let Some(disk) = disk else {
        return;
    };
    if !alarm.lock().is_ok_and(|mut alarm| alarm.look(Some(disk), now_ms)) {
        return;
    }
    let Some(target) = world.organizer(here) else {
        return;
    };
    // In the language of the repository the notice is about, which is not that of this process's directory when the watch serves several repositories.
    let root = crate::config::repo_root::find_root_from(Some(here)).unwrap_or_else(|| here.to_path_buf());
    let lang = crate::i18n::language::message_in(&root);
    let sent = world.send(&target, body(here, disk, lang));
    if let Ok(mut alarm) = alarm.lock() {
        alarm.told(now_ms);
    }
    match sent {
        Ok(()) => emit(
            Mark::Info,
            msg!(
                "watch.disk_alert_sent",
                "ディスクの空きの知らせを Organizer に送った: 空き {free} / {total}（{percent}）",
                free = format_bytes(disk.free),
                total = format_bytes(disk.total),
                percent = format_percent(Some(disk.free_percent()))
            ),
            Some(Tone::Dim),
        ),
        Err(why) => emit(Mark::Warn, why, Some(Tone::Dim)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::disk_alert::REPEAT_AFTER_MS;

    const GIB: u64 = 1024 * 1024 * 1024;

    /// A world with or without an Organizer session, that remembers what was sent and where it asked.
    struct Fake {
        organizer: bool,
        fail: bool,
        asked: Vec<PathBuf>,
        sent: Vec<(String, String)>,
    }

    impl Fake {
        fn new(organizer: bool) -> Fake {
            Fake {
                organizer,
                fail: false,
                asked: Vec::new(),
                sent: Vec::new(),
            }
        }
    }

    impl World for Fake {
        fn organizer(&mut self, here: &Path) -> Option<Peer> {
            self.asked.push(here.to_path_buf());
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

        fn send(&mut self, target: &Peer, body: String) -> Result<(), String> {
            if self.fail {
                return Err("send failed".to_string());
            }
            self.sent.push((target.ident.clone(), body));
            Ok(())
        }
    }

    fn disk(free_percent: u64) -> Option<DiskUse> {
        Some(DiskUse {
            free: free_percent * GIB,
            total: 100 * GIB,
        })
    }

    struct Table {
        alarm: Mutex<Alarm>,
        said: Arc<Mutex<Vec<(Mark, String)>>>,
        emit: Emit,
        world: Fake,
    }

    impl Table {
        fn new(world: Fake) -> Table {
            let said = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&said);
            Table {
                alarm: Mutex::new(Alarm::default()),
                said,
                emit: Arc::new(move |mark, text, _tone| sink.lock().unwrap().push((mark, text))),
                world,
            }
        }

        fn at(&mut self, free_percent: u64, now_ms: i64) {
            run(
                Path::new("/clones/repo"),
                disk(free_percent),
                now_ms,
                &self.alarm,
                &self.emit,
                &mut self.world,
            );
        }
    }

    #[test]
    fn a_fall_under_the_line_sends_one_message_to_the_organizer_and_one_line_to_the_screen() {
        let mut table = Table::new(Fake::new(true));
        // Passing example: at the line nothing goes. Failing example: under it, one message and one line.
        table.at(10, 0);
        assert!(table.world.sent.is_empty() && table.said.lock().unwrap().is_empty());
        table.at(9, 1_000);
        assert_eq!(table.world.sent.len(), 1, "{:?}", table.world.sent);
        assert_eq!(table.world.sent[0].0, "claude-aaaa");
        // The repository (the path does not exist, so no `[language] message` is written) gets the English text, though the display language of this test is Japanese; the line on the screen is in the display language.
        assert!(table.world.sent[0].1.contains("/clones/repo") && table.world.sent[0].1.contains("9.0G / 100G (9%)"));
        assert!(
            table.world.sent[0].1.contains("The harness deletes nothing.")
                && !table.world.sent[0].1.contains("何も削除しない"),
            "{:?}",
            table.world.sent
        );
        let said = table.said.lock().unwrap().clone();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].0 == Mark::Info && said[0].1.contains("ディスクの空きの知らせ"),
            "{said:?}"
        );
        // The Organizer is looked for in the directory the watch runs in.
        assert_eq!(table.world.asked, [PathBuf::from("/clones/repo")]);
    }

    // A repository that writes `[language] message = "ja"` gets the Japanese text. Failing example: the English text with the setting written.
    #[test]
    fn a_repository_that_writes_ja_gets_the_japanese_text() {
        let scratch = crate::tempdir::TempDir::new("disk-alert-ja-").unwrap();
        let root = scratch.path.join("repo");
        std::fs::create_dir_all(root.join(".config")).unwrap();
        std::fs::write(
            root.join(".config/agent-harness.toml"),
            "[language]\nmessage = \"ja\"\n",
        )
        .unwrap();
        let mut table = Table::new(Fake::new(true));
        run(&root, disk(9), 1_000, &table.alarm, &table.emit, &mut table.world);
        assert_eq!(table.world.sent.len(), 1, "{:?}", table.world.sent);
        assert!(
            table.world.sent[0].1.contains("何も削除しない"),
            "{:?}",
            table.world.sent
        );
    }

    #[test]
    fn staying_under_is_not_told_again_and_a_fall_again_is_told_at_the_hour_since_the_last_notice() {
        let mut table = Table::new(Fake::new(true));
        table.at(5, 0);
        table.at(5, 60_000);
        table.at(4, 600_000);
        assert_eq!(table.world.sent.len(), 1);
        // Back over and under again within the hour: not told then. Still under when the hour has passed: told, and once.
        table.at(40, 1_000_000);
        table.at(5, 1_200_000);
        assert_eq!(table.world.sent.len(), 1);
        table.at(5, REPEAT_AFTER_MS);
        assert_eq!(table.world.sent.len(), 2);
        table.at(5, REPEAT_AFTER_MS + 60_000);
        assert_eq!(table.world.sent.len(), 2);
    }

    #[test]
    fn with_no_organizer_session_nothing_is_sent_or_remembered_and_the_next_look_tries_again() {
        let mut table = Table::new(Fake::new(false));
        table.at(5, 0);
        table.at(5, 15_000);
        assert!(table.world.sent.is_empty() && table.said.lock().unwrap().is_empty());
        assert_eq!(table.world.asked.len(), 2, "each look asked again");
        // The session appears: the one notice goes at the next look, and then no more.
        table.world.organizer = true;
        table.at(5, 30_000);
        table.at(5, 45_000);
        assert_eq!(table.world.sent.len(), 1, "{:?}", table.world.sent);
    }

    #[test]
    fn a_send_that_fails_is_said_as_a_warning_and_is_not_tried_again() {
        let mut world = Fake::new(true);
        world.fail = true;
        let mut table = Table::new(world);
        table.at(5, 0);
        table.at(5, 15_000);
        let said = table.said.lock().unwrap().clone();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].0 == Mark::Warn && said[0].1 == "send failed", "{said:?}");
        assert!(table.world.sent.is_empty());
    }

    #[test]
    fn nothing_is_decided_where_the_space_could_not_be_read() {
        let mut table = Table::new(Fake::new(true));
        run(
            Path::new("/clones/repo"),
            None,
            0,
            &table.alarm,
            &table.emit,
            &mut table.world,
        );
        assert!(table.world.sent.is_empty() && table.world.asked.is_empty());
    }

    #[test]
    fn a_watch_that_is_switched_off_or_has_no_space_in_its_panel_starts_nothing() {
        let (updates, _receiver) = std::sync::mpsc::channel();
        let panel = WatchPanel::empty(0, 0, None);
        // Failing example: on, but the panel holds no resources (off, or no /proc). Passing pair: off, with a low space in the panel.
        assert!(!DiskAlert::new(true, PathBuf::from("/x"), updates.clone()).pass(&panel, 0, false));
        let mut low = panel.clone();
        low.resources = Some(crate::watch::core::sessions::resources::ResourceSnapshot {
            machine: Some(crate::watch::core::sessions::resources::MachineUse {
                cpu_percent: None,
                cores: 1,
                load: [0.0; 3],
                memory_total: 1,
                memory_available: 1,
                disk: disk(1),
            }),
            sessions: std::collections::BTreeMap::new(),
        });
        assert!(!DiskAlert::new(false, PathBuf::from("/x"), updates).pass(&low, 0, false));
    }
}
