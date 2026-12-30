//! What the hooks do about the kept conversations: the Stop hooks collect the session that ended its turn, and sweep the repository once a day; the SessionStart hook sweeps it every time (→ docs/decisions/recall.md#取りこぼしの回収と古いものの削除は-sessionstart-と-recall-の動詞と-stop-の-1-日-1-回).
//!
//! These hooks are on the side that never blocks: nothing is written to the standard output or the standard error (a Stop hook's output is read by the host), a failure is put in the errors file, and the caller goes on whatever happened here.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::collect::{Context, READ_CAP, collect};
use super::errors;
use super::place::{errors_file, marker, repo_dir};
use super::settings::{self, Settings};
use super::sweep::{due, sweep, touch};
use crate::clock::now_ms;
use crate::clone_place::here_of;
use crate::config::repo_root::find_root_from;
use crate::message::core::ids::ident;
use crate::message::io::dirs::{self, Dirs};
use crate::stats::io::transcripts::Transcripts;

/// The most bytes a sweep reads in all.
const SWEEP_CAP: u64 = 128 * 1024 * 1024;

fn text(payload: &Value, name: &str) -> String {
    payload.get(name).and_then(Value::as_str).unwrap_or("").to_string()
}

/// What a hook needs to keep the session it was called for.
struct Job {
    dirs: Dirs,
    settings: Settings,
    context: Context,
    repo_dir: PathBuf,
    organizer_root: PathBuf,
    host: Option<PathBuf>,
}

/// The job for a payload, or None when there is nothing to keep: the setting is off, the payload has no session, or the session is in no git clone.
fn job(agent: &str, payload: &Value, settings: Settings, dirs: Dirs, transcripts: &Transcripts) -> Option<Job> {
    if !settings.enabled {
        return None;
    }
    let session_id = text(payload, "session_id");
    if session_id.is_empty() {
        return None;
    }
    let cwd = text(payload, "cwd");
    let root = find_root_from((!cwd.is_empty()).then(|| Path::new(&cwd)))?;
    let here = here_of(&root);
    let host = Some(text(payload, "transcript_path"))
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_file())
        .or_else(|| transcripts.path_of(&ident(agent, &session_id)));
    let own = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    Some(Job {
        repo_dir: repo_dir(&dirs, &here.repo),
        organizer_root: here.organizer_root.clone(),
        dirs,
        settings,
        context: Context {
            agent: agent.to_string(),
            session_id,
            clone: here.root.to_string_lossy().to_string(),
            cwd: if cwd.is_empty() {
                here.root.to_string_lossy().to_string()
            } else {
                cwd
            },
            role: own(crate::role::ENV),
            pane: own("TMUX_PANE"),
            imported: false,
        },
        host,
    })
}

/// Why nothing is added under the key of the clone at `root` now, when it is not.
fn not_kept(dirs: &Dirs, root: &Path) -> Option<String> {
    let view = crate::records::io::view::view(dirs, root);
    if !view.standing.usable() {
        return Some(crate::msg!(
            "records.not_saved",
            "保管する場所の下の記録が別のリポジトリのものなので、会話を保管しなかった（harness records list で確認する）"
        ));
    }
    crate::records::io::access::held(&view).then(|| {
        crate::msg!(
            "records.not_saved_yet",
            "この場所の記録の持ち主がまだ記録されていないので、会話を保管しなかった。Organizer の clone で Claude Code のセッションを始めるか harness tasks list を実行した後の Stop で、最初から保管する"
        )
    })
}

/// Keeps the session, and sweeps when asked or when a day has passed. Every failure goes to the errors file.
fn run(job: &Job, always_sweep: bool) {
    let now = now_ms();
    let errors = errors_file(&job.dirs);
    let name = ident(&job.context.agent, &job.context.session_id);
    // Records of another repository stand under this key, or the key waits for its claim: nothing is added and none is swept. The host keeps its record, and no position is kept, so a later Stop takes the
    // conversation from its beginning.
    if let Some(reason) = not_kept(&job.dirs, &job.organizer_root) {
        errors::record(&errors, now, &name, &reason);
        return;
    }
    if let Some(host) = &job.host
        && let Err(reason) = collect(&job.repo_dir, &job.context, host, READ_CAP, now)
    {
        errors::record(&errors, now, &name, &reason);
    }
    let marker = marker(&job.repo_dir);
    if always_sweep || due(&marker, now) {
        // The directory is made by the first collection; a repository with nothing kept has nothing to sweep and no marker to write.
        if job.repo_dir.is_dir() {
            sweep(&job.repo_dir, &errors, job.settings.keep_days, now, SWEEP_CAP);
            touch(&marker, now);
        }
    }
}

/// The Stop hook of an agent: keeps the session that ended its turn, and sweeps the repository once a day (a repository that only Codex works in has no SessionStart to sweep from).
pub fn on_stop(agent: &str, payload: &Value) {
    let Ok(dirs) = dirs::current() else {
        return;
    };
    if let Some(job) = job(agent, payload, settings::read(), dirs, &Transcripts::of_this_user()) {
        run(&job, false);
    }
}

/// The SessionStart hook: keeps what a resumed session has already, and sweeps the repository.
pub fn on_start(agent: &str, payload: &Value) {
    let Ok(dirs) = dirs::current() else {
        return;
    };
    if let Some(job) = job(agent, payload, settings::read(), dirs, &Transcripts::of_this_user()) {
        run(&job, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_homes::HostHomes;

    /// The records of a machine with no host home: a test reads no record of the machine that runs it.
    fn nowhere() -> Transcripts {
        Transcripts::of(HostHomes::default())
    }
    use crate::message::io::dirs::dirs_for;
    use crate::recall::io::place::session_file;
    use crate::tempdir::TempDir;
    use serde_json::json;
    use std::fs;

    struct World {
        scratch: TempDir,
    }

    impl World {
        fn new() -> World {
            let scratch = TempDir::new("agents-harness-recall-hook-").unwrap();
            let clone = scratch.path.join("work").join("repo");
            fs::create_dir_all(clone.join(".git")).unwrap();
            World { scratch }
        }
        fn dirs(&self) -> Dirs {
            dirs_for(&self.scratch.path.join("state").display().to_string(), "/h", "", 1000).unwrap()
        }
        fn clone(&self) -> PathBuf {
            self.scratch.path.join("work").join("repo")
        }
        fn host(&self, text: &str) -> PathBuf {
            let path = self.scratch.path.join("host.jsonl");
            fs::write(&path, text).unwrap();
            path
        }
        fn payload(&self, host: &Path) -> Value {
            json!({"session_id": "aaaa-1111", "cwd": self.clone().display().to_string(), "transcript_path": host.display().to_string()})
        }
        fn kept(&self) -> Vec<PathBuf> {
            let root = crate::recall::io::place::recall_root(&self.dirs());
            let mut found = Vec::new();
            for repo in fs::read_dir(&root).into_iter().flatten().flatten() {
                for file in fs::read_dir(repo.path()).into_iter().flatten().flatten() {
                    found.push(file.path());
                }
            }
            found
        }
    }

    const LINE: &str =
        r#"{"type":"user","uuid":"u1","timestamp":"2026-11-11T00:00:00Z","message":{"role":"user","content":"x"}}"#;

    fn on(enabled: bool) -> Settings {
        Settings {
            enabled,
            keep_days: 365,
        }
    }

    #[test]
    fn the_session_of_a_payload_is_kept_under_its_repository_with_what_the_payload_says() {
        let world = World::new();
        let host = world.host(&format!("{LINE}\n"));
        let found = job("claude", &world.payload(&host), on(true), world.dirs(), &nowhere()).unwrap();
        run(&found, false);
        let kept = world.kept();
        // The session file, and the marker of the first sweep.
        assert_eq!(kept.len(), 2, "{kept:?}");
        let file = session_file(&found.repo_dir, "claude-aaaa-1111");
        assert!(kept.contains(&file));
        let head = crate::recall::io::store::head_of(&file).unwrap();
        assert_eq!(
            (head.agent.as_str(), head.cwd.as_str()),
            ("claude", world.clone().to_str().unwrap())
        );
        assert!(found.repo_dir.starts_with(world.dirs().store.with_file_name("recall")));
    }

    #[test]
    fn nothing_is_written_when_the_setting_is_off_or_there_is_no_session_or_no_clone_or_no_record() {
        let world = World::new();
        let host = world.host(&format!("{LINE}\n"));
        let payload = world.payload(&host);
        assert!(job("claude", &payload, on(false), world.dirs(), &nowhere()).is_none());
        let mut no_session = payload.clone();
        no_session["session_id"] = json!("");
        assert!(job("claude", &no_session, on(true), world.dirs(), &nowhere()).is_none());
        let mut outside = payload.clone();
        outside["cwd"] = json!(world.scratch.path.join("state").display().to_string());
        assert!(job("claude", &outside, on(true), world.dirs(), &nowhere()).is_none());
        // A session whose record is not there is not an error and writes nothing.
        let mut gone = payload.clone();
        gone["transcript_path"] = json!("/nowhere/x.jsonl");
        let found = job("claude", &gone, on(true), world.dirs(), &nowhere()).unwrap();
        assert!(found.host.is_none());
        run(&found, false);
        assert!(world.kept().is_empty());
        assert!(!world.scratch.path.join("state").exists());
    }

    #[test]
    fn a_worker_clone_and_its_organizer_are_kept_in_one_directory() {
        let world = World::new();
        let worker = world.scratch.path.join("work").join("repo2");
        fs::create_dir_all(worker.join(".git")).unwrap();
        for dir in [world.clone(), worker.clone()] {
            let _ = std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&dir)
                .status();
            let _ = std::process::Command::new("git")
                .args(["remote", "add", "origin", "https://example.invalid/r.git"])
                .current_dir(&dir)
                .status();
        }
        let host = world.host(&format!("{LINE}\n"));
        let mut payload = world.payload(&host);
        let organizer = job("claude", &payload, on(true), world.dirs(), &nowhere()).unwrap();
        payload["cwd"] = json!(worker.display().to_string());
        let child = job("claude", &payload, on(true), world.dirs(), &nowhere()).unwrap();
        assert_eq!(organizer.repo_dir, child.repo_dir);
    }
}
