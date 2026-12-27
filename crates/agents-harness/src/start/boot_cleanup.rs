//! Waiting, right after a WSL distribution boots, until the boot-time cleanup of `/tmp` has ended before `harness start` goes on
//! (→ docs/decisions/restart.md#wsl-の起動直後の-start-は-tmp-の掃除の終わりを待つ).
//!
//! `systemd-tmpfiles-setup.service` removes the contents of `/tmp`, the tmux socket included, so a session being built while it runs loses its server. The state is read from `/proc` alone:
//! `systemctl` run by a normal user needs the system D-Bus, which starts listening only after this cleanup has ended. Everything here only reads, and what cannot be read means "do not wait".

use std::path::PathBuf;
use std::time::{Duration, Instant};

use crate::msg;
use crate::procstat::parse_proc_start_ticks;

/// How long after PID 1 started a distribution counts as just booted, in seconds.
const BOOT_WINDOW_SECS: f64 = 600.0;

/// The longest the launch waits for the cleanup.
const WAIT_LIMIT: Duration = Duration::from_secs(300);

/// The interval between two looks at the processes.
const POLL: Duration = Duration::from_secs(1);

/// Where the state of the machine is read from. The tests give a tree of their own.
struct Machine {
    /// `/proc`.
    proc_dir: PathBuf,
    /// `/run/systemd/system`, which exists only where systemd is the init (`sd_booted`).
    systemd_dir: PathBuf,
    /// `CLK_TCK`, the unit of `starttime`.
    ticks_per_second: Option<f64>,
}

impl Machine {
    fn this() -> Self {
        Self {
            proc_dir: PathBuf::from("/proc"),
            systemd_dir: PathBuf::from("/run/systemd/system"),
            ticks_per_second: crate::agent_process::clock_ticks_per_second(),
        }
    }

    fn text(&self, rel: &str) -> Option<String> {
        std::fs::read_to_string(self.proc_dir.join(rel)).ok()
    }

    /// Whether this is WSL: the kernel release names Microsoft or WSL.
    fn is_wsl(&self) -> bool {
        self.text("sys/kernel/osrelease").is_some_and(|release| {
            let release = release.to_ascii_lowercase();
            release.contains("microsoft") || release.contains("wsl")
        })
    }

    /// The seconds since PID 1 started. Not the uptime of the kernel: WSL2 shares one virtual machine among distributions, so a distribution can boot long after the kernel did.
    fn init_age(&self) -> Option<f64> {
        let uptime: f64 = self.text("uptime")?.split_whitespace().next()?.parse().ok()?;
        let ticks: f64 = parse_proc_start_ticks(&self.text("1/stat")?)?.parse().ok()?;
        let per_second = self.ticks_per_second?;
        Some(uptime - ticks / per_second)
    }

    /// Whether the boot-time cleanup is running now: a `systemd-tmpfiles` with both `--boot` and `--remove`. None when the processes cannot be listed.
    fn cleaning(&self) -> Option<bool> {
        let entries = std::fs::read_dir(&self.proc_dir).ok()?;
        Some(entries.filter_map(Result::ok).any(|entry| {
            let name = entry.file_name();
            name.to_str()
                .is_some_and(|name| name.bytes().all(|byte| byte.is_ascii_digit()))
                && std::fs::read(entry.path().join("cmdline")).is_ok_and(|line| is_boot_cleanup(&line))
        }))
    }

    /// Whether the launch has to wait: WSL, booted by systemd, just booted, and the cleanup running.
    fn must_wait(&self) -> bool {
        self.is_wsl()
            && self.systemd_dir.is_dir()
            && self.init_age().is_some_and(|age| age < BOOT_WINDOW_SECS)
            && self.cleaning() == Some(true)
    }

    /// Waits while the cleanup runs, up to `WAIT_LIMIT`, telling `say` that it waits and how it ended. Says nothing when there is nothing to wait for. The window of "just booted" is judged once, before the wait.
    fn wait(&self, elapsed: &dyn Fn() -> Duration, pause: &mut dyn FnMut(), say: &mut dyn FnMut(String)) {
        if !self.must_wait() {
            return;
        }
        say(msg!(
            "start.boot_cleanup_waiting",
            "WSL の起動直後で、起動時の /tmp の掃除（systemd-tmpfiles-setup.service）が動いている。掃除は tmux のソケットを消すので、終わるのを待ってから起動する（最長 {limit} 秒。Ctrl-C で中止できる）",
            limit = WAIT_LIMIT.as_secs()
        ));
        let mut state = Some(true);
        while state == Some(true) && elapsed() < WAIT_LIMIT {
            pause();
            state = self.cleaning();
        }
        let waited = elapsed().as_secs();
        say(if state == Some(false) {
            msg!(
                "start.boot_cleanup_ended",
                "/tmp の掃除が終わった（{waited} 秒待った）。起動を続ける",
                waited = waited
            )
        } else {
            msg!(
                "start.boot_cleanup_unconfirmed",
                "{waited} 秒待ったが、/tmp の掃除の終わりを確認できないまま起動を続ける。起動が途中で止まったら、掃除が終わってから打ち直す",
                waited = waited
            )
        });
    }
}

/// Whether a `/proc/<pid>/cmdline` is that of the boot-time cleanup. The other boot-time run (`--prefix=/dev --create --boot`) and the daily `--clean` remove nothing of `/tmp`.
fn is_boot_cleanup(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|byte| *byte == 0);
    let program = args.next().unwrap_or_default();
    if program.rsplit(|byte| *byte == b'/').next() != Some(b"systemd-tmpfiles") {
        return false;
    }
    let rest: Vec<&[u8]> = args.collect();
    rest.contains(&b"--boot".as_slice()) && rest.contains(&b"--remove".as_slice())
}

/// Before the launch: waits for the cleanup where this machine needs it, saying so on the terminal (stderr).
pub(super) fn wait_before_launch() {
    let started = Instant::now();
    Machine::this().wait(&|| started.elapsed(), &mut || std::thread::sleep(POLL), &mut |line| {
        eprintln!("{line}");
    });
}

/// For `--check`, which never waits: the line saying that a launch would wait now, if it would.
pub(super) fn check_note() -> Option<String> {
    note_of(&Machine::this())
}

fn note_of(machine: &Machine) -> Option<String> {
    machine.must_wait().then(|| {
        msg!(
            "start.plan_boot_cleanup",
            "WSL の起動直後で、起動時の /tmp の掃除が動いている。harness start は終わりを待ってから起動する（--check は待たない）"
        )
    })
}

#[cfg(test)]
mod tests {
    //! Checks which machines are waited for, and that the wait always ends.
    use std::cell::Cell;
    use std::path::Path;

    use super::*;
    use crate::tempdir::TempDir;

    const WSL: &str = "6.6.87.2-microsoft-standard-WSL2\n";
    const CLEANUP: &str = "systemd-tmpfiles\0--create\0--remove\0--boot\0--exclude-prefix=/dev\0";

    /// The tree of one machine. The defaults are the failing example: WSL, systemd, 100 seconds of uptime with PID 1 started at 52 seconds, and the cleanup running as pid 70.
    struct Tree {
        release: &'static str,
        systemd: bool,
        uptime: &'static str,
        init_ticks: u64,
        process: &'static str,
    }

    const BOOTING: Tree = Tree {
        release: WSL,
        systemd: true,
        uptime: "100.00 400.00\n",
        init_ticks: 5199,
        process: CLEANUP,
    };

    fn place(dir: &Path, tree: &Tree) -> Machine {
        let proc_dir = dir.join("proc");
        let systemd_dir = dir.join("systemd");
        for sub in ["sys/kernel", "1", "70"] {
            std::fs::create_dir_all(proc_dir.join(sub)).unwrap();
        }
        if tree.systemd {
            std::fs::create_dir_all(&systemd_dir).unwrap();
        }
        let stat = format!("1 (systemd) S {} {} 0", "0 ".repeat(18).trim_end(), tree.init_ticks);
        std::fs::write(proc_dir.join("sys/kernel/osrelease"), tree.release).unwrap();
        std::fs::write(proc_dir.join("uptime"), tree.uptime).unwrap();
        std::fs::write(proc_dir.join("1/stat"), stat).unwrap();
        std::fs::write(proc_dir.join("1/cmdline"), "/sbin/init\0").unwrap();
        std::fs::write(proc_dir.join("70/cmdline"), tree.process).unwrap();
        Machine {
            proc_dir,
            systemd_dir,
            ticks_per_second: Some(100.0),
        }
    }

    /// Runs the wait with a clock that advances one second per pause. `ends_after` is the pause at which the cleanup process disappears.
    fn run(machine: &Machine, ends_after: Option<u64>) -> (u64, Vec<String>) {
        let pauses = Cell::new(0);
        let mut said = Vec::new();
        machine.wait(
            &|| Duration::from_secs(pauses.get()),
            &mut || {
                pauses.set(pauses.get() + 1);
                assert!(pauses.get() <= 1000, "the wait does not end");
                if ends_after == Some(pauses.get()) {
                    std::fs::remove_file(machine.proc_dir.join("70/cmdline")).unwrap();
                }
            },
            &mut |line| said.push(line),
        );
        (pauses.get(), said)
    }

    #[test]
    fn only_a_just_booted_wsl_with_the_cleanup_running_is_waited_for() {
        let rows: &[(&str, Tree, bool)] = &[
            (
                "failing example: WSL just after boot with the cleanup running",
                BOOTING,
                true,
            ),
            (
                "failing example: just after the distribution booted, on a virtual machine that has been up for a long time",
                Tree {
                    uptime: "5000.00 1.00\n",
                    init_ticks: 495_000,
                    ..BOOTING
                },
                true,
            ),
            (
                "passing example: not WSL",
                Tree {
                    release: "6.8.0-45-generic\n",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: WSL not booted with systemd",
                Tree {
                    systemd: false,
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: not just after boot",
                Tree {
                    uptime: "1120.10 1.00\n",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: the cleanup has finished",
                Tree {
                    process: "/usr/bin/bash\0",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: the boot-time run for /dev does not remove /tmp",
                Tree {
                    process: "systemd-tmpfiles\0--prefix=/dev\0--create\0--boot\0",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: the daily cleanup",
                Tree {
                    process: "systemd-tmpfiles\0--clean\0",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: another program that has the cleanup arguments",
                Tree {
                    process: "echo\0systemd-tmpfiles\0--remove\0--boot\0",
                    ..BOOTING
                },
                false,
            ),
            (
                "passing example: uptime cannot be read",
                Tree { uptime: "", ..BOOTING },
                false,
            ),
        ];
        for (label, tree, want) in rows {
            let dir = TempDir::new("boot-cleanup").unwrap();
            let machine = place(&dir.path, tree);
            assert_eq!(note_of(&machine).is_some(), *want, "{label}");
            let (pauses, said) = run(&machine, Some(1));
            assert_eq!((pauses > 0, !said.is_empty()), (*want, *want), "{label}: {said:?}");
        }
    }

    #[test]
    fn the_wait_ends_with_the_cleanup_or_at_the_limit() {
        // Failing example turned passing: the cleanup ends at the third look.
        let dir = TempDir::new("boot-cleanup-end").unwrap();
        let (pauses, said) = run(&place(&dir.path, &BOOTING), Some(3));
        assert_eq!((pauses, said.len()), (3, 2), "{said:?}");
        assert!(said[0].contains("systemd-tmpfiles-setup.service"), "{said:?}");
        assert!(said[1].contains('3'), "{said:?}");

        // The cleanup that never ends: the wait stops at the limit and says another line.
        let dir = TempDir::new("boot-cleanup-stuck").unwrap();
        let (pauses, stuck) = run(&place(&dir.path, &BOOTING), None);
        assert_eq!((pauses, stuck.len()), (WAIT_LIMIT.as_secs(), 2), "{stuck:?}");
        assert_ne!(stuck[1], said[1]);
    }

    #[test]
    fn processes_that_cannot_be_listed_are_not_waited_for() {
        let dir = TempDir::new("boot-cleanup-unreadable").unwrap();
        let machine = place(&dir.path, &BOOTING);
        // Passing example: unreadable before the wait.
        let gone = Machine {
            proc_dir: dir.path.join("absent"),
            systemd_dir: machine.systemd_dir.clone(),
            ticks_per_second: Some(100.0),
        };
        assert_eq!(gone.cleaning(), None);
        assert_eq!(run(&gone, None), (0, Vec::new()));

        // Unreadable during the wait: it ends, without claiming that the cleanup ended.
        let pauses = Cell::new(0);
        let mut said = Vec::new();
        machine.wait(
            &|| Duration::from_secs(pauses.get()),
            &mut || {
                pauses.set(pauses.get() + 1);
                std::fs::remove_dir_all(&machine.proc_dir).unwrap();
            },
            &mut |line| said.push(line),
        );
        assert_eq!((pauses.get(), said.len()), (1, 2), "{said:?}");
    }
}
