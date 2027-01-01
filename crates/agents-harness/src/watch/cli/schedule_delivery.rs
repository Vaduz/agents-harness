//! The delivery of the requests of `[schedule]`: the watch reads the settings of every repository it can find an Organizer for, and delivers what is due and approved (→ docs/decisions/schedule.md#決まった時刻の依頼は承認した定義だけを-organizer-へ文として届ける).
//!
//! The watch sees the whole machine, so the repositories are found two ways: the Organizer's clones that the tasks logs remember, and the clones the live sessions work in (a session started by hand, in an Organizer's clone or in a
//! Worker's, has no task). A clone is classified by its neighbours (`clone_place`), and the settings are read from the Organizer's clone. All of it runs in a thread, because it reads files and asks git; a pass starts one only
//! when the last has ended. The decisions are `schedule::core::plan`, and what is written and sent is `schedule::io::deliver`. `harness watch --once` never builds one of these.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use super::organizer::{Teller, say_once};
use crate::clone_place::here_of;
use crate::follow::Follow;
use crate::message::core::target::Peer;
use crate::message::io::dirs::{self, Dirs};
use crate::message::io::store::Store;
use crate::msg;
use crate::schedule::core::state::ItemState;
use crate::schedule::io::deliver::{Told, World, run_from};
use crate::schedule::io::settings;
use crate::schedule::io::store::ScheduleLog;
use crate::schedule::io::zone::Machine;
use crate::tasks::io::store::repos;
use crate::watch::core::section::Update;
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::stream_command::{Emit, emit_to};
use crate::worker_clone::Place;

/// How often the settings and the logs are read, in milliseconds. A round is a minute of the clock, so ten seconds of delay is within the "on time" of the text that is delivered.
const EVERY_MS: i64 = 10_000;

/// The repositories found so far (the clone's root → the key and the Organizer's clone, or None for a clone that belongs to none), kept because classifying a clone asks git.
/// Only the roots that the sessions of the latest pass work in stay (the rest are dropped at the end of `found`), so the table is as large as the number of clones in use, not the number ever seen.
pub(super) type Places = BTreeMap<PathBuf, Option<(String, PathBuf)>>;

/// The schedule logs followed so far (the key → the state of the log), kept for the life of the watch, so that a pass reads only what was appended (the state, not the lines).
type Logs = BTreeMap<String, Follow<BTreeMap<String, ItemState>>>;

/// The delivery of one `harness watch`.
pub struct ScheduleDelivery {
    enabled: bool,
    updates: Sender<Update>,
    last_ms: i64,
    job: BackgroundJob,
    places: Arc<Mutex<Places>>,
    logs: Arc<Mutex<Logs>>,
    said: Arc<Mutex<BTreeSet<String>>>,
}

impl ScheduleDelivery {
    pub fn new(enabled: bool, updates: Sender<Update>) -> ScheduleDelivery {
        ScheduleDelivery {
            enabled,
            updates,
            last_ms: 0,
            job: BackgroundJob::new(Some("watch-schedule")),
            places: Arc::new(Mutex::new(BTreeMap::new())),
            logs: Arc::new(Mutex::new(BTreeMap::new())),
            said: Arc::new(Mutex::new(BTreeSet::new())),
        }
    }

    /// Whether a thread is still running.
    pub fn is_running(&self) -> bool {
        self.job.is_running()
    }

    /// One pass: starts the thread that delivers what is due. Returns whether it started one.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64, busy: bool) -> bool {
        if !self.enabled || busy || self.is_running() || now_ms - self.last_ms < EVERY_MS {
            return false;
        }
        let (Some(rows), Ok(dirs)) = (panel.sessions.as_deref(), dirs::current()) else {
            return false;
        };
        self.last_ms = now_ms;
        let cwds: BTreeSet<String> = rows.iter().map(|row| row.cwd.clone()).collect();
        let (emit, places, logs, said) = (
            emit_to(&self.updates, crate::clock::now_ms),
            Arc::clone(&self.places),
            Arc::clone(&self.logs),
            Arc::clone(&self.said),
        );
        let started = self.job.start(move || {
            let mut world = Real {
                dirs: dirs.clone(),
                teller: Teller::new(emit.clone()),
            };
            let keys = found(&dirs, &cwds, &places);
            if let Ok(mut logs) = logs.lock() {
                logs.retain(|key, _| keys.contains_key(key));
            }
            for (key, root) in keys {
                serve(&dirs, (&key, &root), (&emit, &said, &logs), &mut world);
            }
        });
        started.is_ok()
    }
}

/// The repositories to look at: (the key, the Organizer's clone), from the tasks logs and from the clones the sessions work in.
pub(super) fn found(dirs: &Dirs, cwds: &BTreeSet<String>, places: &Mutex<Places>) -> BTreeMap<String, PathBuf> {
    let mut all: BTreeMap<String, PathBuf> = repos(dirs).into_iter().map(|(key, root, _)| (key, root)).collect();
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    for cwd in cwds {
        let Some(root) = crate::config::repo_root::find_root_from(Some(Path::new(cwd))) else {
            continue;
        };
        seen.insert(root.clone());
        let known = places.lock().ok().and_then(|places| places.get(&root).cloned());
        let place = known.unwrap_or_else(|| {
            let here = here_of(&root);
            let place = (here.place != Place::Outside).then_some((here.repo, here.organizer_root));
            if let Ok(mut places) = places.lock() {
                places.insert(root.clone(), place.clone());
            }
            place
        });
        if let Some((key, organizer_root)) = place {
            all.entry(key).or_insert(organizer_root);
        }
    }
    forget_gone(places, &seen);
    all
}

/// Drops the roots that no session worked in on this pass, and keeps the others as they are (so git is not asked again for a root that is still in use).
fn forget_gone(places: &Mutex<Places>, seen: &BTreeSet<PathBuf>) {
    if let Ok(mut places) = places.lock() {
        places.retain(|root, _| seen.contains(root));
    }
}

fn serve(
    dirs: &Dirs,
    (key, root): (&str, &Path),
    (emit, said, logs): (&Emit, &Mutex<BTreeSet<String>>, &Mutex<Logs>),
    world: &mut Real,
) {
    let found = match settings::read(root) {
        Ok(found) => found,
        Err(why) => return say_once(said, emit, why),
    };
    for problem in &found.problems {
        say_once(
            said,
            emit,
            msg!(
                "schedule.event_problem",
                "予定の設定に誤りがある（その依頼は送らない）: {problem}",
                problem = problem
            ),
        );
    }
    if found.items.is_empty() || !crate::records::io::access::current(dirs, key, root) {
        return;
    }
    let log = ScheduleLog::of(dirs, key);
    // The follower is taken out for the pass and put back after it, so the state is not copied and no lock is held while delivering.
    let mut follow = logs
        .lock()
        .ok()
        .and_then(|mut logs| logs.remove(key))
        .unwrap_or_default();
    let told = run_from(
        log.follow(&mut follow).0,
        &log,
        root,
        &found,
        crate::clock::now_ms(),
        &Machine,
        world,
    );
    if let Ok(mut logs) = logs.lock() {
        logs.insert(key.to_string(), follow);
    }
    for Told { warn, text } in told {
        emit(if warn { Mark::Warn } else { Mark::Info }, text, Some(Tone::Dim));
    }
}

/// The machine's side of the delivery: the Organizer's live session, the store of messages, and `harness message`'s way of sending.
struct Real {
    dirs: Dirs,
    teller: Teller,
}

impl World for Real {
    fn organizer(&mut self, root: &Path) -> Option<Peer> {
        self.teller.organizer(root)
    }

    fn unread(&mut self, id: &str, to: &str) -> bool {
        Store::at(&self.dirs.store)
            .read(id)
            .is_some_and(|message| message.to == to && message.read_at.is_none())
    }

    fn send(&mut self, target: &Peer, body: String) -> Result<String, String> {
        self.teller.send(&self.dirs, target, body)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_root_that_is_gone_is_forgotten_and_one_in_use_is_kept() {
        let place = Some(("repo".to_string(), PathBuf::from("/org")));
        let places = Mutex::new(Places::from([
            (PathBuf::from("/in/use"), place.clone()),
            (PathBuf::from("/in/use-outside"), None),
            (PathBuf::from("/gone"), place.clone()),
        ]));
        let seen = BTreeSet::from([PathBuf::from("/in/use"), PathBuf::from("/in/use-outside")]);
        forget_gone(&places, &seen);
        let kept = places.lock().unwrap();
        // Failing example: the gone root is no longer held. Passing examples: the roots in use keep their answers, including "belongs to none".
        assert_eq!(
            kept.keys().cloned().collect::<Vec<_>>(),
            [PathBuf::from("/in/use"), PathBuf::from("/in/use-outside")]
        );
        assert_eq!(kept[&PathBuf::from("/in/use")], place);
        assert_eq!(kept[&PathBuf::from("/in/use-outside")], None);
    }
}
