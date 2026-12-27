//! The numbers `harness message` chose, and why each one has its value
//! (→ docs/decisions/message.md#harness-message-の待つ時間と上限は測った窓の内側に取る).

use std::time::Duration;

/// The largest body, in bytes. The reader gets the body as the output of a tool, and Claude Code cuts a tool output at about 30,000 characters, so a body of 32 KiB (about 10,000 Japanese
/// characters) still arrives whole.
pub const BODY_MAX_BYTES: usize = 32 * 1024;

/// The wait between typing the notice and sending Enter. The measured window in which Codex took the Enter 4 times out of 4 was 0.2 to 1 second (an Enter sent at once was lost once for each CLI), and this is
/// the middle of it.
pub const ENTER_DELAY: Duration = Duration::from_millis(500);

/// How often the state is read while waiting to see that the notice was sent.
pub const CONFIRM_STEP: Duration = Duration::from_millis(250);

/// How long to wait for the state to change after the first Enter, and again after the second. A turn starts within a second or two of the Enter, so 4 seconds leaves room for a slow machine, and the
/// two waits together (8 seconds) bound how long one send holds the target's lock.
pub const CONFIRM_WAIT: Duration = Duration::from_secs(4);

/// A key pressed in the target's pane within this many seconds means a person is typing there, so nothing is typed. A pause longer than this between two keys of one sentence is uncommon, and a longer
/// guard would hold a notice back while the person has stopped.
pub const RECENT_KEY_SECONDS: u64 = 10;

/// How long to wait for a lock held by another `harness message`. The holders keep a lock for under 10 seconds (the two confirmation waits), so 15 seconds is a wait for a holder that is slow, not stuck.
pub const LOCK_WAIT: Duration = Duration::from_secs(15);

/// How many characters of a shown id prefix must be given: the first 8 of a conversation id, as the design fixed.
pub const MIN_PREFIX: usize = 8;

/// How long the Claude hook `message-wait` waits for a message before it gives up: 8 hours, a working day. A Stop hook starts at the end of every turn, so a session that works at all has a new waiter
/// whenever the old one has gone; past the limit the hook only stops, and a message sent to an idle session is typed into its pane, as when no hook is waiting. Claude Code cuts a hook at the wiring's
/// `timeout`, and at 600 seconds when the wiring has none (measured on Claude Code 2.1.317, 2026-11-03: `"timeout": 30` ended an `asyncRewake` hook at 30 seconds), so the wiring's `timeout` is longer than this limit
/// and the hook ends by itself (→ docs/decisions/message.md#claude-の待つ-hook-は配線の-timeout-を待つ上限より長く取る).
pub const WAIT_LIMIT: Duration = Duration::from_hours(8);

/// How long `message-wait` waits before it wakes a session again after turns that ended with an API error, one for each failure in a row. The first is short for an error that passes at once, the last
/// covers an outage of about an hour, and after the last nothing is scheduled, so an error that does not pass wakes a session 4 times and no more
/// (→ docs/decisions/message.md#api-の失敗で終わったターンの後は間隔を空けて読んでいないメッセージで動かし直す).
pub const RETRY_DELAYS: [Duration; 4] = [
    Duration::from_mins(1),
    Duration::from_mins(5),
    Duration::from_mins(15),
    Duration::from_hours(1),
];

/// How often `message-wait` looks for a pending message. A message is woken for within this long of being written, which is late by no more than a person notices, and a look at one directory's
/// modification time every 2 seconds costs nothing.
pub const WAIT_STEP: Duration = Duration::from_secs(2);

/// How often the messages are read in full even when the directory's modification time has not changed (a clock that moved back, a file system with a coarse time).
pub const FULL_SCAN: Duration = Duration::from_secs(30);

/// How long `message-wait` retries to take its lock before it concludes that another waiter holds it. A `send` takes the same lock for an instant to see whether a waiter exists, so a waiter that
/// starts at that instant would otherwise give up; a real waiter holds it for hours.
pub const WAITER_PROBE: Duration = Duration::from_millis(500);

/// How long the Codex hook `message-stop` waits for its session to become idle: 10 minutes. The Stop hook starts at the end of a turn, when the session is idle within a second or two, so the wait
/// is for a person who is typing or a screen that is in copy mode; a session that stays busy has a Stop hook again at the end of its next turn. The hook is wired with a timeout above this, so it ends by itself.
pub const STOP_LIMIT: Duration = Duration::from_mins(10);

/// How often `message-stop` reads the session's state while it waits. A read starts a few processes, so this is not shorter than 2 seconds.
pub const STOP_STEP: Duration = Duration::from_secs(2);
