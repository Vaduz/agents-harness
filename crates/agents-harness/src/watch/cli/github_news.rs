//! The notices about GitHub: new comments and reviews, told to the Organizer of each repository (→ docs/decisions/github-news.md#watch-は-github-の新しいコメントと-review-を-organizer-へ知らせこのマシンのエージェントが書いた分は-guard-の記録で除く).
//!
//! The repositories are the ones the scheduled requests find: from the tasks logs and from the clones the sessions work in. Only one with an Organizer session and an origin on GitHub is read, so a machine with no
//! Organizer asks nothing. What is read and what is sent is `github_news`; this decides for which repository and says on the screen what went wrong, once until it goes well again.
//! `harness watch --once` never builds one of these.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use super::organizer::Teller;
use super::schedule_delivery::{Places, found};
use crate::github_news::io::poll::{self, Target};
use crate::github_news::io::store::Store;
use crate::github_news::io::written;
use crate::message::io::dirs::{self, Dirs};
use crate::msg;
use crate::tasks::io::github::{github_place, origin_url};
use crate::watch::core::section::Update;
use crate::watch::core::types::event::{Mark, Tone};
use crate::watch::core::types::panel::WatchPanel;
use crate::watch::io::background_job::BackgroundJob;
use crate::watch::io::stream_command::{Emit, emit_to};

/// How often the repositories are looked at. Each is read at its own pace (`poll::run`), which this only has to be shorter than.
const EVERY_MS: i64 = 15_000;

/// What is kept between passes.
#[derive(Default)]
struct Memory {
    places: Arc<Mutex<Places>>,
    /// The account of `gh`, by host.
    logins: BTreeMap<String, String>,
    /// The repositories whose failure has been said and has not gone away.
    failing: BTreeSet<String>,
}

/// The notices of one `harness watch`.
pub struct GithubNews {
    enabled: bool,
    updates: Sender<Update>,
    last_ms: i64,
    job: BackgroundJob,
    memory: Arc<Mutex<Memory>>,
}

impl GithubNews {
    pub fn new(enabled: bool, updates: Sender<Update>) -> GithubNews {
        GithubNews {
            enabled,
            updates,
            last_ms: 0,
            job: BackgroundJob::new(Some("watch-github")),
            memory: Arc::default(),
        }
    }

    /// One pass: starts the thread that reads what is due. Returns whether it started one.
    pub fn pass(&mut self, panel: &WatchPanel, now_ms: i64) -> bool {
        if !self.enabled || self.job.is_running() || now_ms - self.last_ms < EVERY_MS {
            return false;
        }
        let (Some(rows), Ok(dirs)) = (panel.sessions.as_deref(), dirs::current()) else {
            return false;
        };
        self.last_ms = now_ms;
        let cwds: BTreeSet<String> = rows.iter().map(|row| row.cwd.clone()).collect();
        let (emit, memory) = (emit_to(&self.updates, crate::clock::now_ms), Arc::clone(&self.memory));
        let started = self.job.start(move || {
            let Ok(mut memory) = memory.lock() else {
                return;
            };
            let places = Arc::clone(&memory.places);
            let mut teller = Teller::new(emit.clone());
            for (key, root) in found(&dirs, &cwds, &places) {
                if crate::records::io::access::current(&dirs, &key, &root) {
                    serve(&dirs, &root, &mut memory, &mut teller, &emit);
                }
            }
        });
        started.is_ok()
    }
}

/// Reads the repository of the Organizer's clone `root` when it is due.
fn serve(dirs: &Dirs, root: &Path, memory: &mut Memory, teller: &mut Teller, emit: &Emit) {
    let Ok(place) = github_place(origin_url(root).as_deref()) else {
        return;
    };
    let Some(organizer) = teller.organizer(root) else {
        return;
    };
    let repository = format!("{}/{}/{}", place.host, place.owner, place.name);
    let Some(gh) = crate::pin::exe::which("gh") else {
        return say_failure(
            memory,
            emit,
            &repository,
            &msg!("tasks.gh_missing", "gh が PATH に無い"),
        );
    };
    let target = Target {
        gh,
        root: root.to_path_buf(),
        host: place.host.clone(),
        owner: place.owner,
        name: place.name,
        written: written::dir(dirs),
        lang: crate::i18n::language::message_in(root),
    };
    let mut login = memory.logins.get(&place.host).cloned();
    let store = Store::of(dirs, &repository);
    let result = poll::run(&target, &store, crate::clock::now_ms(), &mut login, &mut |body| {
        teller.send(dirs, &organizer, body).map(|_| ())
    });
    if let Some(login) = login {
        memory.logins.insert(place.host, login);
    }
    match result {
        Ok(sent) => {
            memory.failing.remove(&repository);
            if sent {
                emit(
                    Mark::Info,
                    msg!(
                        "watch.github_news.sent",
                        "GitHub の新しい書き込みを Organizer に知らせた: {repo}",
                        repo = repository
                    ),
                    Some(Tone::Dim),
                );
            }
        }
        Err(why) => say_failure(memory, emit, &repository, &why),
    }
}

fn say_failure(memory: &mut Memory, emit: &Emit, repository: &str, why: &str) {
    if memory.failing.insert(repository.to_string()) {
        emit(
            Mark::Warn,
            msg!(
                "watch.github_news.failed",
                "GitHub の新しい書き込みを知らせられない（間隔を空けて、もう一度試す）: {repo}: {why}",
                repo = repository,
                why = why
            ),
            Some(Tone::Dim),
        );
    }
}
