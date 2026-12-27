//! The terminal: raw mode, the size, redrawing, reading keys, and the stop signals. The escape sequences are written by hand (no terminal crate).
//!
//! - Raw mode **does not use the alternate screen buffer**. A full-screen TUI is deliberately not built: the value of a watcher is the
//!   history left in the scrollback. Only the input side is touched: no echo, no line buffering, no signal characters (so Ctrl-C arrives as the key
//!   `0x03`, not SIGINT), and output processing stays on so that `\n` still returns to the first column.
//! - The terminal is **always restored**: `RawMode` restores it when dropped, and the screen loop drops it on every way out. Leaving raw mode
//!   set would make the shell afterwards look broken.
//! - SIGINT, SIGTERM and SIGHUP do not stop the process on the spot. They set a flag that the loop reads, so the stop is recorded, the terminal is restored and the
//!   servers the watch spawned are signalled first. SIGHUP is what closing the terminal sends: its default would end the process without any of that.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

use crate::watch::core::keys::Decoder;
use crate::watch::core::section::Update;

/// Whether the file descriptor is a terminal.
pub fn is_tty(fd: i32) -> bool {
    // SAFETY: isatty only inspects the descriptor.
    unsafe { libc::isatty(fd) == 1 }
}

/// The size of the terminal on stdout as (columns, rows). None when stdout is not a terminal or reports no size.
pub fn size() -> Option<(usize, usize)> {
    // SAFETY: TIOCGWINSZ writes only into the winsize it is given.
    let mut winsize: libc::winsize = unsafe { std::mem::zeroed() };
    let done = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut winsize) };
    (done == 0 && winsize.ws_col > 0 && winsize.ws_row > 0)
        .then_some((usize::from(winsize.ws_col), usize::from(winsize.ws_row)))
}

/// Raw mode on stdin, restored when dropped.
pub struct RawMode {
    saved: libc::termios,
}

impl RawMode {
    /// Puts stdin into raw mode. None when stdin is not a terminal (a pipe receives no keys) or the settings cannot be changed.
    pub fn enter() -> Option<RawMode> {
        if !is_tty(libc::STDIN_FILENO) {
            return None;
        }
        // SAFETY: tcgetattr and tcsetattr read and write only the termios they are given.
        unsafe {
            let mut saved: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(libc::STDIN_FILENO, &raw mut saved) != 0 {
                return None;
            }
            let mut raw = saved;
            raw.c_iflag &= !(libc::BRKINT | libc::ICRNL | libc::INPCK | libc::ISTRIP | libc::IXON);
            raw.c_cflag |= libc::CS8;
            raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
            raw.c_cc[libc::VMIN] = 1;
            raw.c_cc[libc::VTIME] = 0;
            if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const raw) != 0 {
                return None;
            }
            Some(RawMode { saved })
        }
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        // SAFETY: tcsetattr reads only the termios it is given.
        unsafe {
            libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const self.saved);
        }
    }
}

/// Return to the home position / clear the rest of this row / clear everything below.
const HOME: &str = "\x1b[H";
const CLEAR_EOL: &str = "\x1b[K";
const CLEAR_BELOW: &str = "\x1b[J";

/// A row as it may reach the terminal: of the control characters only the colour sequences watch paints with (`ESC [ digits ; m`) and the newline stay, and a tab
/// becomes a space. Every row goes through this, so text from outside that no reader cleaned cannot move the cursor, clear the screen or set the title
/// (→ docs/decisions/events.md#外から来る文字列は端末の制御文字を除いてから出す).
fn printable(row: &str) -> String {
    let mut out = String::with_capacity(row.len());
    let mut rest = row;
    while let Some(ch) = rest.chars().next() {
        if let Some(colour) = colour_at(rest) {
            out.push_str(colour);
            rest = &rest[colour.len()..];
            continue;
        }
        match ch {
            '\n' => out.push('\n'),
            '\t' => out.push(' '),
            _ if ch.is_control() => {}
            _ => out.push(ch),
        }
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// The colour sequence `text` starts with.
fn colour_at(text: &str) -> Option<&str> {
    let body = text.strip_prefix("\x1b[")?;
    let parameters = body.find(|ch: char| !(ch.is_ascii_digit() || ch == ';'))?;
    body[parameters..]
        .starts_with('m')
        .then(|| &text[..text.len() - body.len() + parameters + 1])
}

/// Draws one screen **over the previous one from the top left**, leaving the scrollback alone. No newline after the last row: it would push the
/// cursor one row past the bottom and scroll the screen. A failure to write (a closed terminal) is ignored.
pub fn draw(rows: &[String]) {
    let mut out = String::from(HOME);
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push('\n');
        }
        out.push_str(&printable(row));
        out.push_str(CLEAR_EOL);
    }
    out.push_str(CLEAR_BELOW);
    write_out(&out);
}

/// Writes rows as they are, one per line (not a terminal: nothing is redrawn). A failure to write (a closed pipe) is ignored.
pub fn stream_lines(rows: &[String]) {
    let mut out = String::new();
    for row in rows {
        out.push_str(&printable(row));
        out.push('\n');
    }
    write_out(&out);
}

/// Return to the start of the row and erase it.
const CLEAR_LINE: &str = "\r\x1b[2K";

/// Erases the row that is rewritten in place (the heartbeat off a terminal).
pub fn clear_line() {
    write_out(CLEAR_LINE);
}

/// Writes `row` over that row, with no newline after it.
pub fn rewrite_line(row: &str) {
    write_out(&format!("{CLEAR_LINE}{}", printable(row)));
}

fn write_out(text: &str) {
    let mut stdout = std::io::stdout().lock();
    if stdout.write_all(text.as_bytes()).and_then(|()| stdout.flush()).is_err() {
        // The reader of stdout has gone (`| head`, a closed terminal): there is no one to watch for, so the loop ends.
        OUTPUT_CLOSED.store(true, Ordering::SeqCst);
    }
}

/// Whether the reader of stdout has gone, found without writing anything (`poll` reports an error or a hangup on the write end of a pipe whose reader closed). A watch off a
/// terminal writes only when an event happens, so without this it would not notice `| head` until the next event.
pub fn stdout_gone() -> bool {
    let mut poll = libc::pollfd {
        fd: libc::STDOUT_FILENO,
        events: 0,
        revents: 0,
    };
    // SAFETY: poll reads and writes only the one pollfd it is given.
    let ready = unsafe { libc::poll(&raw mut poll, 1, 0) };
    let gone = ready > 0 && poll.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0;
    if gone {
        OUTPUT_CLOSED.store(true, Ordering::SeqCst);
    }
    gone
}

static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
static OUTPUT_CLOSED: AtomicBool = AtomicBool::new(false);

/// Has a write to a closed pipe return an error (EPIPE) instead of ending the process with SIGPIPE. `main` restores SIGPIPE to its default so that
/// a short-lived subcommand ends silently under `| head`; an entry point that talks to children over pipes (`process::background::interactive`) calls this at its start:
/// `watch`, which is long-running, and `watch --once`, whose quota reader asks `codex app-server`. A write to a child that has already ended must be an error
/// the reader can report, not the end of the run. Children do not inherit the ignoring: the standard library resets SIGPIPE to the default in a child it starts.
pub fn ignore_broken_pipe() {
    // SAFETY: signal with SIG_IGN only sets the disposition.
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_IGN);
    }
}

extern "C" fn on_stop_signal(_signal: libc::c_int) {
    STOP_REQUESTED.store(true, Ordering::SeqCst);
}

/// Has SIGINT, SIGTERM and SIGHUP set the flag `stop_requested` reads, instead of ending the process on the spot. SIGHUP reaches the watch when its terminal is closed;
/// the servers it spawned are in process groups of their own and get no SIGHUP from the terminal, so they are stopped only if the loop ends through its own exit.
pub fn install_stop_signals() {
    let handler = on_stop_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // SAFETY: the handler only stores into an atomic, which is async-signal-safe.
    unsafe {
        libc::signal(libc::SIGINT, handler);
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGHUP, handler);
    }
}

/// Whether SIGINT, SIGTERM or SIGHUP arrived (also true once the reader of stdout has gone).
pub fn stop_requested() -> bool {
    STOP_REQUESTED.load(Ordering::SeqCst) || OUTPUT_CLOSED.load(Ordering::SeqCst)
}

static CHILD_INTERRUPT: AtomicBool = AtomicBool::new(false);

extern "C" fn on_child_interrupt(_signal: libc::c_int) {
    CHILD_INTERRUPT.store(true, Ordering::SeqCst);
}

/// Whether a SIGINT that arrived while a child had the terminal must stop the watch: it must unless the child itself ended by that SIGINT. With the terminal handed back
/// (cooked mode) Ctrl-C reaches the whole foreground process group, so the watch gets the same SIGINT as the child. When the child ended by it, the person cancelled the
/// child's question and nothing else; when the child ended another way, the SIGINT came from outside.
fn interrupt_must_stop(arrived: bool, ended_by_it: bool) -> bool {
    arrived && !ended_by_it
}

/// Runs `run`, a child that has the terminal (`ssh-add` asking for a passphrase), with SIGINT not stopping the watch. Ctrl-C then only cancels the child's question: the
/// handler of the stop signals is replaced by one that records the arrival, and put back after. The child starts with the default handling (a caught signal goes back to the
/// default across `exec`), so it still ends by Ctrl-C. `ended_by_interrupt` says whether the result is the child ending by SIGINT; if the signal arrived and it is not, the
/// SIGINT was sent from outside and the watch is asked to stop after all. SIGTERM and SIGHUP are not touched.
pub fn with_interrupt_left_to_child<T>(run: impl FnOnce() -> T, ended_by_interrupt: impl FnOnce(&T) -> bool) -> T {
    CHILD_INTERRUPT.store(false, Ordering::SeqCst);
    let handler = on_child_interrupt as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // SAFETY: the handler only stores into an atomic, which is async-signal-safe; signal returns the handler it replaces.
    let previous = unsafe { libc::signal(libc::SIGINT, handler) };
    let result = run();
    // SAFETY: puts back the disposition that signal returned.
    unsafe {
        libc::signal(libc::SIGINT, previous);
    }
    if interrupt_must_stop(
        CHILD_INTERRUPT.swap(false, Ordering::SeqCst),
        ended_by_interrupt(&result),
    ) {
        STOP_REQUESTED.store(true, Ordering::SeqCst);
    }
    result
}

/// How long to wait for the rest of an escape sequence after an Esc. A terminal sends a whole sequence at once, so a gap this long means the
/// key was a lone Esc.
const ESCAPE_WAIT_MS: i32 = 40;
/// How often the key reader looks at its stop flag while no key arrives.
const STOP_POLL_MS: i32 = 100;

/// Starts the thread that reads keys from stdin and sends them as `Update::Key`. It ends when `stop` is set, when stdin reaches its end, or when the
/// receiver is gone. Only for a terminal (a pipe receives no keys): None otherwise.
pub fn spawn_key_reader(updates: Sender<Update>, stop: Arc<AtomicBool>) -> Option<JoinHandle<()>> {
    if !is_tty(libc::STDIN_FILENO) {
        return None;
    }
    thread::Builder::new()
        .name("watch-keys".to_string())
        .spawn(move || {
            let mut decoder = Decoder::new();
            let mut buffer = [0u8; 64];
            while !stop.load(Ordering::SeqCst) {
                let mut poll = libc::pollfd {
                    fd: libc::STDIN_FILENO,
                    events: libc::POLLIN,
                    revents: 0,
                };
                let wait = if decoder.has_pending() {
                    ESCAPE_WAIT_MS
                } else {
                    STOP_POLL_MS
                };
                // SAFETY: poll reads and writes only the one pollfd it is given.
                let ready = unsafe { libc::poll(&raw mut poll, 1, wait) };
                let keys = if ready > 0 {
                    // SAFETY: read writes at most buffer.len() bytes into the buffer.
                    let count = unsafe { libc::read(libc::STDIN_FILENO, buffer.as_mut_ptr().cast(), buffer.len()) };
                    if count <= 0 {
                        break;
                    }
                    decoder.push(&buffer[..count as usize])
                } else if ready == 0 && decoder.has_pending() {
                    decoder.flush()
                } else {
                    Vec::new()
                };
                for key in keys {
                    if updates.send(Update::Key(key)).is_err() {
                        return;
                    }
                }
            }
        })
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::term::{Paint, event_line};
    use crate::watch::core::types::event::{Mark, Tone};

    /// Passing example: a SIGINT while the child runs, ended by that SIGINT, does not stop the watch and the earlier handling is back. Failing example (the pair):
    /// a SIGINT while the child runs, which ended another way (it came from outside), does. A run with no SIGINT stops nothing either. One test, because the signal
    /// handling is the process's and the flag is shared.
    #[test]
    fn a_sigint_during_the_childs_question_stops_the_watch_only_when_the_child_did_not_end_by_it() {
        let before = || {
            // SAFETY: reads the disposition by setting the default and putting the old one back.
            unsafe {
                let old = libc::signal(libc::SIGINT, libc::SIG_DFL);
                libc::signal(libc::SIGINT, old);
                old
            }
        };
        let raise = || {
            // SAFETY: raise delivers to the calling thread, whose handler is the one installed by the function under test.
            unsafe { libc::raise(libc::SIGINT) };
        };
        STOP_REQUESTED.store(false, Ordering::SeqCst);
        let original = before();
        with_interrupt_left_to_child(|| (), |()| true);
        assert!(!STOP_REQUESTED.load(Ordering::SeqCst), "no SIGINT stops nothing");
        with_interrupt_left_to_child(raise, |()| true);
        assert!(
            !STOP_REQUESTED.load(Ordering::SeqCst),
            "the child's cancel stops nothing"
        );
        assert_eq!(before(), original, "the handling is put back");
        with_interrupt_left_to_child(raise, |()| false);
        assert!(
            STOP_REQUESTED.load(Ordering::SeqCst),
            "a SIGINT from outside stops the watch"
        );
        STOP_REQUESTED.store(false, Ordering::SeqCst);
    }

    /// The four combinations of the pure rule: only "arrived and not ended by it" stops.
    #[test]
    fn only_a_sigint_the_child_did_not_end_by_stops_the_watch() {
        assert!(interrupt_must_stop(true, false));
        assert!(!interrupt_must_stop(true, true));
        assert!(!interrupt_must_stop(false, false));
        assert!(!interrupt_must_stop(false, true));
    }

    #[test]
    fn only_colour_and_the_newline_reach_the_terminal_as_controls() {
        // Passing: what watch paints with stays as it is, in any script.
        for tone in [Tone::Dim, Tone::Bold, Tone::Ok, Tone::Warn, Tone::Bad] {
            let row = event_line("12:00:00", Mark::Change, "日本語 🙂", Paint::new(true), Some(tone));
            assert_eq!(printable(&row), row);
        }
        assert_eq!(printable("a\nb"), "a\nb");
        // Failing: cursor moves, clearing, the alternate screen, the title, a link, C1, BEL and a carriage return lose what makes them act.
        for (row, want) in [
            ("a\x1b[2Jb", "a[2Jb"),
            ("a\x1b[H\x1b[5Ab", "a[H[5Ab"),
            ("a\x1b[?1049hb", "a[?1049hb"),
            ("a\x1b]0;t\x07b", "a]0;tb"),
            ("a\x1b]8;;u\x1b\\b", "a]8;;u\\b"),
            ("a\u{9b}2Jb\x07\rc", "a2Jbc"),
            ("a\tb\x1b", "a b"),
            ("a\x1b[31", "a[31"),
        ] {
            assert_eq!(printable(row), want, "{row:?}");
        }
    }
}
