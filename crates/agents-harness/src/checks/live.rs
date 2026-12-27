//! The live region of `check` on a terminal: one row per lane that says which stage is running, for how long, and how many
//! stages of the lane are done. The rows are rewritten in place, and the end line of a stage is left above them as a fixed line
//! (→ docs/decisions/checks.md#commit-前の検査は回している間の進行を標準出力に出す). The escape sequences are written by hand, as the screen of `watch`
//! does, and no terminal crate is added.
//!
//! The text of a row, and the escape sequences that erase and draw the region, are pure functions of their arguments, so the
//! decision table (the tests below) holds the form of the screen without a terminal. `Screen` only keeps the state and writes
//! what these functions return, holding one lock while it writes, so the output of lanes that run at the same time does not mix.

use std::io::Write;
use std::sync::Mutex;
use std::time::Instant;

use super::row::Outcome;
use crate::msg;
use crate::watch::core::text_width::{display_width, pad_display, truncate_display};
use crate::watch::io::terminal;

/// The most rows of the screen that the region may take, besides the rows kept for the lines above it. If the terminal is
/// shorter than the region plus this many rows, the rewriting would scroll the region away, so the plain lines are used.
const SPARE_ROWS: usize = 2;

/// Where a lane stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// No stage of the lane has started (it waits for a free slot of the parallel limit).
    Waiting,
    /// A stage is running, and has been for `secs` seconds.
    Running { id: String, secs: u64 },
    /// Every stage of the lane passed.
    Passed,
    /// The stage `id` failed (the later stages of the lane are not started).
    Failed { id: String },
}

/// One row of the region: a lane and how far it has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub name: String,
    pub done: usize,
    pub total: usize,
    pub status: Status,
}

/// The time a running stage has taken: `42s` under a minute, `1m05s` from a minute on.
fn elapsed_text(secs: u64) -> String {
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m{:02}s", secs / 60, secs % 60)
    }
}

/// The text of one row of the region. The names of the lanes are padded to `name_width` so that the marks line up.
fn region_line(view: &View, name_width: usize) -> String {
    let name = pad_display(&view.name, name_width);
    let count = format!("{}/{}", view.done, view.total);
    match &view.status {
        Status::Waiting => format!("{name}  {}  {count}", msg!("check.live.waiting", "待ち")),
        Status::Running { id, secs } => format!("{name}  ▶ {id}  {}  {count}", elapsed_text(*secs)),
        Status::Passed => format!("{name}  ✓ {count}"),
        Status::Failed { id } => format!("{name}  ✗ {id}  {count}"),
    }
}

/// The text of the whole region, one string per row, each cut to `width` cells so that no row wraps (a wrapped row would
/// make the count of rows to go back up wrong).
fn region_lines(views: &[View], width: usize) -> Vec<String> {
    let name_width = views.iter().map(|view| display_width(&view.name)).max().unwrap_or(0);
    views
        .iter()
        .map(|view| truncate_display(&region_line(view, name_width), width))
        .collect()
}

/// The escape sequences that erase a region of `rows` rows that has been drawn: go up that many rows to the head of the region
/// and clear from there to the end of the screen.
pub fn erase(rows: usize) -> String {
    if rows == 0 {
        "\r\x1b[J".to_string()
    } else {
        format!("\x1b[{rows}A\r\x1b[J")
    }
}

/// The escape sequences that draw a region: each row, with its line cleared first, then a newline.
pub fn draw(lines: &[String]) -> String {
    let mut out = String::new();
    for line in lines {
        out.push_str("\r\x1b[2K");
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Rewrites the region in place: erases the `rows` rows that were drawn and draws `lines`.
fn repaint(rows: usize, lines: &[String]) -> String {
    format!("{}{}", erase(rows), draw(lines))
}

/// Leaves a fixed line above the region: erases the region, writes `fixed` and a newline, and draws the region again.
pub fn commit(rows: usize, fixed: &str, lines: &[String]) -> String {
    format!("{}{fixed}\n{}", erase(rows), draw(lines))
}

/// The width to cut a row to, if the region fits the terminal. `size` is the (columns, rows) of the terminal, or `None` when
/// standard output is not a terminal. `lane_count` rows are needed, and the lines above need `SPARE_ROWS` more. One column is
/// left free so that a row that fills the width does not wrap.
pub fn region_width(size: Option<(usize, usize)>, lane_count: usize) -> Option<usize> {
    let (columns, rows) = size?;
    (lane_count > 0 && rows >= lane_count + SPARE_ROWS && columns >= 2).then(|| columns - 1)
}

/// The stage that is running in a lane.
struct Running {
    id: String,
    since: Instant,
}

/// What `Screen` keeps for a lane.
struct Lane {
    name: String,
    total: usize,
    done: usize,
    running: Option<Running>,
    failed: Option<String>,
}

impl Lane {
    fn view(&self, now: Instant) -> View {
        let status = if let Some(id) = &self.failed {
            Status::Failed { id: id.clone() }
        } else if let Some(running) = &self.running {
            Status::Running {
                id: running.id.clone(),
                secs: now.saturating_duration_since(running.since).as_secs(),
            }
        } else if self.done >= self.total {
            Status::Passed
        } else {
            Status::Waiting
        };
        View {
            name: self.name.clone(),
            done: self.done,
            total: self.total,
            status,
        }
    }
}

struct Inner {
    lanes: Vec<Lane>,
    /// The rows of the region that are on the screen now (0 before the first draw and after `end`).
    drawn: usize,
}

/// The live region on the terminal. All the writing happens under one lock.
pub struct Screen {
    width: usize,
    inner: Mutex<Inner>,
}

impl Screen {
    /// `lanes` is the (name, number of stages) of each lane in the order of the plan; `width` is the width to cut a row to.
    pub fn new(lanes: &[(String, usize)], width: usize) -> Self {
        Self {
            width,
            inner: Mutex::new(Inner {
                lanes: lanes
                    .iter()
                    .map(|(name, total)| Lane {
                        name: name.clone(),
                        total: *total,
                        done: 0,
                        running: None,
                        failed: None,
                    })
                    .collect(),
                drawn: 0,
            }),
        }
    }

    fn write(text: &str) {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(text.as_bytes());
        let _ = out.flush();
    }

    fn lines(inner: &Inner, width: usize) -> Vec<String> {
        let now = Instant::now();
        let views: Vec<View> = inner.lanes.iter().map(|lane| lane.view(now)).collect();
        region_lines(&views, width)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Writes a fixed line above the region (the plan, and the end line of a stage).
    pub fn fixed(&self, text: &str) {
        let mut inner = self.lock();
        let lines = Self::lines(&inner, self.width);
        Self::write(&commit(inner.drawn, text, &lines));
        inner.drawn = lines.len();
    }

    /// Redraws the region (the first draw, and every second so that the time of a running stage moves).
    pub fn tick(&self) {
        let mut inner = self.lock();
        let lines = Self::lines(&inner, self.width);
        Self::write(&repaint(inner.drawn, &lines));
        inner.drawn = lines.len();
    }

    /// A stage of `lane` started.
    pub fn started(&self, lane: &str, id: &str) {
        {
            let mut inner = self.lock();
            if let Some(entry) = inner.lanes.iter_mut().find(|entry| entry.name == lane) {
                entry.running = Some(Running {
                    id: id.to_string(),
                    since: Instant::now(),
                });
            }
        }
        self.tick();
    }

    /// A stage of `lane` ended as `outcome`, and `fixed` is its end line. A stage that was not started is not counted as
    /// done.
    pub fn ended(&self, lane: &str, id: &str, outcome: Outcome, fixed: &str) {
        {
            let mut inner = self.lock();
            if let Some(entry) = inner.lanes.iter_mut().find(|entry| entry.name == lane)
                && !matches!(outcome, Outcome::NotStarted { .. })
            {
                entry.running = None;
                entry.done += 1;
                if outcome == Outcome::Failed {
                    entry.failed = Some(id.to_string());
                }
            }
        }
        self.fixed(fixed);
    }

    /// Erases the region (when the stages are over, before the output of the failed stages).
    pub fn end(&self) {
        let mut inner = self.lock();
        Self::write(&erase(inner.drawn));
        inner.drawn = 0;
    }
}

/// Whether standard output is a terminal, and its (columns, rows).
pub fn terminal_size() -> Option<(usize, usize)> {
    terminal::is_tty(libc::STDOUT_FILENO).then(terminal::size).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(name: &str, done: usize, total: usize, status: Status) -> View {
        View {
            name: name.to_string(),
            done,
            total,
            status,
        }
    }

    fn running(id: &str, secs: u64) -> Status {
        Status::Running {
            id: id.to_string(),
            secs,
        }
    }

    #[test]
    fn elapsed_text_switches_to_minutes_at_sixty_seconds() {
        assert_eq!(elapsed_text(0), "0s");
        assert_eq!(elapsed_text(42), "42s");
        assert_eq!(elapsed_text(59), "59s");
        assert_eq!(elapsed_text(60), "1m00s");
        assert_eq!(elapsed_text(65), "1m05s");
        assert_eq!(elapsed_text(3_725), "62m05s");
    }

    #[test]
    fn region_line_tells_waiting_running_passed_and_failed_apart() {
        assert_eq!(
            region_line(&view("rust", 1, 11, running("rust-lib", 42)), 6),
            "rust    ▶ rust-lib  42s  1/11"
        );
        assert_eq!(region_line(&view("docs", 9, 9, Status::Passed), 6), "docs    ✓ 9/9");
        assert_eq!(
            region_line(
                &view(
                    "lint",
                    2,
                    3,
                    Status::Failed {
                        id: "ts-syntax".to_string()
                    }
                ),
                6
            ),
            "lint    ✗ ts-syntax  2/3"
        );
        assert_eq!(
            region_line(&view("rust", 0, 11, Status::Waiting), 6),
            "rust    待ち  0/11"
        );
    }

    #[test]
    fn region_lines_pad_every_lane_name_to_the_longest_one() {
        let views = [
            view("rust", 1, 11, running("rust-lib", 42)),
            view("docs", 1, 9, running("markup", 2)),
            view("doctor", 0, 1, running("doctor", 3)),
            view("lint", 3, 3, Status::Passed),
        ];
        assert_eq!(
            region_lines(&views, 80),
            [
                "rust    ▶ rust-lib  42s  1/11",
                "docs    ▶ markup  2s  1/9",
                "doctor  ▶ doctor  3s  0/1",
                "lint    ✓ 3/3",
            ]
        );
    }

    #[test]
    fn region_lines_are_cut_to_the_width_so_that_no_row_wraps() {
        let views = [view("rust", 1, 11, running("rust-lib", 42))];
        let cut = region_lines(&views, 12);
        assert_eq!(cut, ["rust  ▶ rus…"]);
        assert!(display_width(&cut[0]) <= 12);
        // A row that fits is not touched.
        assert_eq!(region_lines(&views, 27), ["rust  ▶ rust-lib  42s  1/11"]);
    }

    #[test]
    fn erase_goes_up_by_the_rows_drawn_and_clears_to_the_end_of_the_screen() {
        assert_eq!(erase(4), "\x1b[4A\r\x1b[J");
        // Before the first draw there is nothing to go up over.
        assert_eq!(erase(0), "\r\x1b[J");
    }

    #[test]
    fn repaint_erases_the_old_rows_and_draws_each_new_row_with_its_line_cleared() {
        let lines = vec!["a".to_string(), "b".to_string()];
        assert_eq!(repaint(2, &lines), "\x1b[2A\r\x1b[J\r\x1b[2Ka\n\r\x1b[2Kb\n");
    }

    #[test]
    fn commit_puts_the_fixed_line_where_the_region_was_and_draws_the_region_below_it() {
        let lines = vec!["a".to_string()];
        assert_eq!(commit(1, "✓ x/y  1s", &lines), "\x1b[1A\r\x1b[J✓ x/y  1s\n\r\x1b[2Ka\n");
    }

    #[test]
    fn region_width_needs_a_terminal_that_is_tall_enough_for_the_region_and_the_lines_above() {
        // Passing: 4 lanes need 4 rows and 2 spare rows.
        assert_eq!(region_width(Some((100, 6)), 4), Some(99));
        assert_eq!(region_width(Some((100, 50)), 4), Some(99));
        // Failing: standard output is not a terminal, the terminal is too short, or there is no lane.
        assert_eq!(region_width(None, 4), None);
        assert_eq!(region_width(Some((100, 5)), 4), None);
        assert_eq!(region_width(Some((100, 50)), 0), None);
        assert_eq!(region_width(Some((1, 50)), 4), None);
    }

    #[test]
    fn a_lane_waits_runs_fails_and_passes_in_the_order_of_its_events() {
        let mut lane = Lane {
            name: "x".to_string(),
            total: 2,
            done: 0,
            running: None,
            failed: None,
        };
        let now = Instant::now();
        assert_eq!(lane.view(now).status, Status::Waiting);
        lane.running = Some(Running {
            id: "a".to_string(),
            since: now,
        });
        assert_eq!(lane.view(now).status, running("a", 0));
        assert_eq!(
            lane.view(now + std::time::Duration::from_secs(70)).status,
            running("a", 70)
        );
        lane.running = None;
        lane.done = 2;
        assert_eq!(lane.view(now).status, Status::Passed);
        lane.failed = Some("b".to_string());
        assert_eq!(lane.view(now).status, Status::Failed { id: "b".to_string() });
    }
}
