//! **One background thread of a job at a time.** The jobs the screen loop starts on its own (the CLI update, the restart of a session that is behind, the clone group's merge and builds, the notices and the scheduled requests) each take
//! longer than a tick, so each runs in a thread of its own, and the next pass must not start a second one while it runs.
//!
//! The thread is followed by a flag that is set when the thread ends **for any reason**, a panic included: a flag that stayed down would refuse the job, and the typed verbs that wait for it, until the watch ends.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// Sets the flag when dropped, so a thread that panics still releases the next pass.
struct Finished(Arc<AtomicBool>);

impl Drop for Finished {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// A job that runs in a thread of its own, one at a time.
pub struct BackgroundJob {
    /// The name of the thread; None leaves it unnamed.
    name: Option<&'static str>,
    /// Set by the running thread when it has ended; None when none was started.
    running: Option<Arc<AtomicBool>>,
}

impl BackgroundJob {
    pub fn new(name: Option<&'static str>) -> BackgroundJob {
        BackgroundJob { name, running: None }
    }

    /// Whether the thread of this job is still running.
    pub fn is_running(&self) -> bool {
        self.running
            .as_ref()
            .is_some_and(|finished| !finished.load(Ordering::SeqCst))
    }

    /// Runs `work` in a thread and does not wait for it. Err when the job is still running or the thread cannot be started: `work` is then dropped without being called.
    pub fn start(&mut self, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
        if self.is_running() {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let finished = Arc::new(AtomicBool::new(false));
        let flag = Finished(Arc::clone(&finished));
        let builder = self.name.map_or_else(thread::Builder::new, |name| {
            thread::Builder::new().name(name.to_string())
        });
        builder.spawn(move || {
            let _flag = flag;
            work();
        })?;
        self.running = Some(finished);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn wait_until_ended(job: &BackgroundJob) {
        let until = Instant::now() + crate::test_support::EVENT_LIMIT;
        while job.is_running() {
            assert!(Instant::now() < until, "the job still reads as running");
            thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_job_that_is_still_running_is_not_started_a_second_time() {
        let mut job = BackgroundJob::new(Some("watch-test"));
        assert!(!job.is_running(), "nothing was started yet");
        let (release, held) = mpsc::channel::<()>();
        let (names, named) = mpsc::channel();
        job.start(move || {
            let _ = names.send(thread::current().name().map(str::to_string));
            let _ = held.recv();
        })
        .unwrap();
        assert!(job.is_running());
        assert_eq!(named.recv().unwrap().as_deref(), Some("watch-test"));
        // Failing example: refused while the first runs, and the second work is dropped without being called (its sender goes with it and nothing was sent).
        let (second, ran) = mpsc::channel();
        assert!(job.start(move || second.send(()).unwrap()).is_err());
        assert!(ran.recv().is_err());
        assert!(job.is_running(), "the refusal left the first as it was");
        // Passing example: once the first has ended, the next one starts.
        release.send(()).unwrap();
        wait_until_ended(&job);
        let (third, ran) = mpsc::channel();
        job.start(move || third.send(()).unwrap()).unwrap();
        assert!(ran.recv().is_ok());
    }

    #[test]
    fn a_job_whose_thread_panics_can_be_started_again() {
        let mut job = BackgroundJob::new(None);
        job.start(|| panic!("a test panics the thread of a job")).unwrap();
        wait_until_ended(&job);
        let (again, ran) = mpsc::channel();
        job.start(move || again.send(()).unwrap()).unwrap();
        assert!(ran.recv().is_ok());
    }
}
