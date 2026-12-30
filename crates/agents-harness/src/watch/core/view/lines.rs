//! The single rows in the panel body: the repository, the ssh-agent, the CLI versions.
//!
//! These are not tables because each holds one or two values that move once every few days. Being a row rather than a table, the selection cursor
//! sits immediately before the text rather than in a column. The tables are `blocks`.

use super::{Canvas, WatchView, since};
use crate::msg;
use crate::watch::core::sessions::resources::DiskUse;
use crate::watch::core::ssh_agent::ssh_agent_summary;
use crate::watch::core::target_key::TargetKey;
use crate::watch::core::term::{Paint, format_bytes, format_percent};
use crate::watch::core::tools::is_behind;
use crate::watch::core::types::{
    event::Tone,
    machine::{SshState, ToolVersionRow},
    panel::WatchPanel,
};

/// One CLI: `claude 2.1.236`, plus `(latest 2.1.237)` when upstream is ahead. Nothing is added when it matches upstream: an ordinary state gets no
/// colour and no extra words. `(latest ?)` appears only when the fetch failed, so "nothing newer" and "could not look" never read the same.
fn version_part(row: &ToolVersionRow, paint: Paint, selected: bool) -> String {
    let head = match &row.version {
        Some(version) => version.clone(),
        None => paint.paint(
            &row.error
                .clone()
                .unwrap_or_else(|| msg!("watch.lines.unknown_version", "不明")),
            Tone::Warn,
        ),
    };
    let tail = if is_behind(row) {
        let latest = row.latest.clone().unwrap_or_default();
        format!(
            " {}",
            paint.paint(
                &msg!("watch.lines.latest", "（最新 {latest}）", latest = latest),
                Tone::Warn
            )
        )
    } else if row.latest.is_none() && row.latest_error.is_some() {
        format!(
            " {}",
            paint.paint(&msg!("watch.lines.latest_unknown", "（最新 ?）"), Tone::Dim)
        )
    } else {
        String::new()
    };
    // A row, not a table, so the cursor goes right before the name instead of in a column.
    format!(
        "{}{} {head}{tail}",
        if selected {
            paint.paint("›", Tone::Accent)
        } else {
            String::new()
        },
        paint.paint(&row.name, Tone::Bold)
    )
}

/// The CLI versions as one row (`TOOL     claude 2.1.236 · codex 0.147.0 (latest 0.148.0)`). One that could not be read stays on the row with its reason:
/// dropping it would hide the fact that it is missing.
pub fn version_line(panel: &WatchPanel, paint: Paint, view: &WatchView) -> Vec<String> {
    if panel.versions.is_empty() {
        return Vec::new();
    }
    let parts: Vec<String> = panel
        .versions
        .iter()
        .map(|row| {
            version_part(
                row,
                paint,
                TargetKey::Tool(&row.name).is_selected(view.selected.as_deref()),
            )
        })
        .collect();
    vec![format!(
        "{}     {}",
        paint.paint("TOOL", Tone::Dim),
        parts.join(&paint.paint(" · ", Tone::Dim))
    )]
}

/// The repository rows: which checkout, which branch, and how far along it is. Nothing while the clone group is off (the panel has no repository).
pub fn repo_lines(panel: &WatchPanel, canvas: Canvas) -> Vec<String> {
    let Canvas { paint, clock, .. } = canvas;
    let Some(repo) = &panel.repo else {
        return Vec::new();
    };
    let sync = if repo.behind == 0 {
        paint.paint(
            &msg!("watch.lines.in_sync", "{remote} と同じ", remote = repo.remote),
            Tone::Ok,
        )
    } else {
        paint.paint(
            &msg!(
                "watch.lines.behind",
                "{remote} より {behind} commit 遅れている",
                remote = repo.remote,
                behind = repo.behind
            ),
            Tone::Warn,
        )
    };
    let pulled = match &panel.last_pull {
        None => paint.paint(
            &msg!("watch.lines.nothing_pulled", "この watch ではまだ pull していない"),
            Tone::Dim,
        ),
        Some(pull) => paint.paint(
            &msg!(
                "watch.lines.last_pull",
                "最後の pull {time}（{ago} 前、{commits} commit）",
                time = clock.time(pull.at_ms),
                ago = since(panel.now_ms, Some(pull.at_ms)),
                commits = pull.commits
            ),
            Tone::Dim,
        ),
    };
    // The countdown to the next check goes here, not on the bottom line: it is part of the repository's story, and the bottom line belongs to what can be
    // typed. A single run has no next check, so it shows nothing.
    let next = match panel.next_check_seconds {
        None => String::new(),
        Some(seconds) => paint.paint(
            &msg!(
                "watch.lines.next_check",
                " · 次の git 確認まで {seconds}s",
                seconds = seconds
            ),
            Tone::Dim,
        ),
    };
    vec![
        format!(
            "{}     {}  {} {}  {sync}",
            paint.paint("REPO", Tone::Dim),
            repo.root,
            paint.paint(&repo.branch, Tone::Bold),
            paint.paint(&repo.head.chars().take(7).collect::<String>(), Tone::Accent)
        ),
        format!("         {pulled}{next}"),
    ]
}

/// The ssh-agent row (`SSH      ssh-agent: no key loaded · git over SSH will fail`). It sits directly under the repository rows: whether a key is loaded
/// matters for talking to the remote, which is exactly what those rows are about. The cursor sits before the text, as on the TOOL row.
/// The row that stays for as long as the watch runs on the defaults because the settings file cannot be read.
pub fn settings_file_line(panel: &WatchPanel, paint: Paint) -> Vec<String> {
    panel
        .settings_file
        .iter()
        .map(|line| paint.paint(line, Tone::Warn))
        .collect()
}

pub fn ssh_line(panel: &WatchPanel, paint: Paint, view: &WatchView) -> Vec<String> {
    let Some(card) = &panel.ssh else {
        return Vec::new();
    };
    let tone = if card.state == SshState::Loaded {
        Tone::Dim
    } else {
        Tone::Warn
    };
    let cursor = if TargetKey::Ssh.is_selected(view.selected.as_deref()) {
        paint.paint("›", Tone::Accent)
    } else {
        String::new()
    };
    vec![format!(
        "{}      {cursor}{}",
        paint.paint("SSH", Tone::Dim),
        paint.paint(&ssh_agent_summary(card), tone)
    )]
}

/// The machine's CPU, load, memory and disk as one row (`MACHINE  CPU 37% (11.8 of 32 cores)  load 4.1 3.2 2.9  memory 21G of 62G (34%)  disk free 639G / 1007G (63%)`). The CPU is the share of all the cores, with the cores it is in the unit of the session
/// columns (100% is one core); memory is what programs hold, which is the total less what can be given without swapping (`MemAvailable`), so the page cache is not counted. The row is dim, and yellow when the CPU or
/// the memory is at 90% or more, or the free space of the disk is under 10% of it: colour marks exceptions only. The disk is the one file system the watch runs in (the clone's), and it says the free space, since its neighbour the memory says
/// what is held. The disk part alone is left out where the file system cannot be read. Nothing where the resources are not read. On WSL2 the numbers are those of the virtual machine (→ docs/decisions/architecture.md#watch-はマシンのディスクの空きを-machine-の行の末尾に出す).
pub fn machine_line(panel: &WatchPanel, paint: Paint) -> Vec<String> {
    let Some(machine) = panel.resources.as_ref().and_then(|found| found.machine.as_ref()) else {
        return Vec::new();
    };
    let used = machine.memory_total.saturating_sub(machine.memory_available);
    let memory_percent = if machine.memory_total == 0 {
        0.0
    } else {
        used as f64 * 100.0 / machine.memory_total as f64
    };
    let busy_cores = machine.cpu_percent.map_or_else(
        || "-".to_string(),
        |percent| format!("{:.1}", percent * f64::from(machine.cores) / 100.0),
    );
    let hot = machine.cpu_percent.is_some_and(|percent| percent >= 90.0)
        || memory_percent >= 90.0
        || machine.disk.is_some_and(DiskUse::is_low);
    let mut text = msg!(
        "watch.lines.machine",
        "CPU {cpu}（{cores} コアのうち {busy}）  負荷 {one} {five} {fifteen}  メモリ {used} / {total}（{percent}）",
        cpu = format_percent(machine.cpu_percent),
        cores = machine.cores,
        busy = busy_cores,
        one = format!("{:.1}", machine.load[0]),
        five = format!("{:.1}", machine.load[1]),
        fifteen = format!("{:.1}", machine.load[2]),
        used = format_bytes(used),
        total = format_bytes(machine.memory_total),
        percent = format_percent(Some(memory_percent))
    );
    if let Some(disk) = machine.disk {
        text.push_str("  ");
        text.push_str(&msg!(
            "watch.lines.machine_disk",
            "ディスク 空き {free} / {total}（{percent}）",
            free = format_bytes(disk.free),
            total = format_bytes(disk.total),
            percent = format_percent(Some(disk.free_percent()))
        ));
    }
    vec![format!(
        "{}  {}",
        paint.paint("MACHINE", Tone::Dim),
        paint.paint(&text, if hot { Tone::Warn } else { Tone::Dim })
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::types::{
        clone::{LastPull, RepoView},
        machine::SshAgentCard,
    };
    use crate::watch::core::view::Clock;

    const NOW: i64 = 1_787_136_127_000;
    const GIB: u64 = 1024 * 1024 * 1024;

    fn plain() -> Paint {
        Paint::new(false)
    }

    fn panel() -> WatchPanel {
        WatchPanel::empty(NOW, NOW - 4_320_000, None)
    }

    fn tool(name: &str, version: Option<&str>, latest: Option<&str>) -> ToolVersionRow {
        ToolVersionRow {
            name: name.to_string(),
            version: version.map(str::to_string),
            error: None,
            latest: latest.map(str::to_string),
            latest_error: None,
        }
    }

    #[test]
    fn the_versions_are_one_row_and_only_a_cli_behind_upstream_says_so() {
        let mut panel = panel();
        panel.versions = vec![
            tool("claude", Some("2.1.236"), Some("2.1.236")),
            tool("codex", Some("0.147.0"), Some("0.148.0")),
        ];
        let rows = version_line(&panel, plain(), &WatchView::default());
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0].starts_with("TOOL     claude 2.1.236 · codex 0.147.0"),
            "{rows:?}"
        );
        assert!(rows[0].contains("0.147.0 （最新 0.148.0）"), "{rows:?}");
        assert!(
            !rows[0].contains("2.1.236 （"),
            "an up-to-date CLI adds no words: {rows:?}"
        );
        // The cursor goes right before the name.
        let view = WatchView {
            selected: Some("tool:codex".to_string()),
            ..WatchView::default()
        };
        assert!(version_line(&panel, plain(), &view)[0].contains("›codex"));
        // A CLI that could not be read keeps its place with the reason, and a failed upstream fetch says `?` rather than nothing.
        panel.versions = vec![
            ToolVersionRow {
                error: Some("not installed".to_string()),
                ..tool("codex", None, None)
            },
            ToolVersionRow {
                latest_error: Some("rate limited".to_string()),
                ..tool("claude", Some("2.1.236"), None)
            },
        ];
        let text = version_line(&panel, plain(), &WatchView::default())[0].clone();
        assert!(
            text.contains("codex not installed") && text.contains("claude 2.1.236 （最新 ?）"),
            "{text}"
        );
        assert!(version_line(&WatchPanel::empty(0, 0, None), plain(), &WatchView::default()).is_empty());
    }

    #[test]
    fn the_repository_rows_carry_the_pull_and_the_countdown_and_vanish_with_the_tree_group() {
        let mut panel = panel();
        let layout = super::super::layout::watch_layout(Some(100), None, None, None);
        let canvas = Canvas::new(plain(), &layout, Clock::new(9 * 60));
        assert!(repo_lines(&panel, canvas).is_empty(), "no repository, no rows");
        panel.repo = Some(RepoView {
            root: "/home/user/site".to_string(),
            branch: "main".to_string(),
            head: "a1b2c3d4eeee".to_string(),
            remote: "origin/main".to_string(),
            behind: 0,
        });
        panel.last_pull = Some(LastPull {
            at_ms: NOW - 660_000,
            commits: 4,
        });
        panel.next_check_seconds = Some(42);
        let rows = repo_lines(&panel, canvas);
        assert_eq!(rows.len(), 2);
        assert!(
            rows[0].starts_with("REPO     /home/user/site  main a1b2c3d"),
            "{rows:?}"
        );
        assert!(rows[0].ends_with("origin/main と同じ"), "{rows:?}");
        assert!(
            rows[1].contains("11m") && rows[1].contains("4 commit") && rows[1].ends_with("42s"),
            "{rows:?}"
        );
        // No countdown when there is no next check; the number of commits waiting when behind.
        panel.next_check_seconds = None;
        panel.repo.as_mut().unwrap().behind = 3;
        let rows = repo_lines(&panel, canvas);
        assert!(
            !rows[1].contains("42s") && rows[0].ends_with("origin/main より 3 commit 遅れている"),
            "{rows:?}"
        );
        // A remote other than origin/main: its name is on the row, both in sync and behind.
        let repo = panel.repo.as_mut().unwrap();
        repo.remote = "upstream/release".to_string();
        repo.behind = 0;
        let rows = repo_lines(&panel, canvas);
        assert!(
            rows[0].ends_with("upstream/release と同じ") && !rows[0].contains("origin/main"),
            "{rows:?}"
        );
        panel.repo.as_mut().unwrap().behind = 2;
        let rows = repo_lines(&panel, canvas);
        assert!(
            rows[0].ends_with("upstream/release より 2 commit 遅れている") && !rows[0].contains("origin/main"),
            "{rows:?}"
        );
        panel.last_pull = None;
        assert!(repo_lines(&panel, canvas)[1].trim().len() > 5);
    }

    #[test]
    fn the_ssh_row_is_omitted_until_read_and_the_cursor_sits_before_the_text() {
        let mut panel = panel();
        assert!(ssh_line(&panel, plain(), &WatchView::default()).is_empty());
        panel.ssh = Some(SshAgentCard {
            state: SshState::Empty,
            keys: 0,
            error: None,
        });
        let plain_row = ssh_line(&panel, plain(), &WatchView::default());
        assert!(plain_row[0].starts_with("SSH      ssh-agent"), "{plain_row:?}");
        let view = WatchView {
            selected: Some(TargetKey::Ssh.to_key()),
            ..WatchView::default()
        };
        assert!(ssh_line(&panel, plain(), &view)[0].contains("›ssh-agent"));
        // A loaded agent is dim; one without keys is yellow.
        assert!(ssh_line(&panel, Paint::new(true), &WatchView::default())[0].contains("\x1b[33m"));
        panel.ssh = Some(SshAgentCard {
            state: SshState::Loaded,
            keys: 2,
            error: None,
        });
        assert!(ssh_line(&panel, Paint::new(true), &WatchView::default())[0].contains("\x1b[2m"));
    }
    #[test]
    fn the_machine_row_has_the_cpu_the_load_and_what_programs_hold_and_turns_yellow_only_when_near_full() {
        use crate::watch::core::sessions::resources::{MachineUse, ResourceSnapshot};
        let machine = |cpu: Option<f64>, available_gib: u64| MachineUse {
            cpu_percent: cpu,
            cores: 32,
            load: [4.12, 3.2, 2.95],
            memory_total: 64 * 1024 * 1024 * 1024,
            memory_available: available_gib * 1024 * 1024 * 1024,
            disk: Some(DiskUse {
                free: 639 * GIB,
                total: 1007 * GIB,
            }),
        };
        let panel_with = |machine: Option<MachineUse>| {
            let mut panel = panel();
            panel.resources = Some(ResourceSnapshot {
                machine,
                sessions: std::collections::BTreeMap::new(),
            });
            panel
        };
        // 37% of 32 cores is 11.8 cores; 40 GiB of 64 are available, so 24 GiB are held (38%).
        let rows = machine_line(&panel_with(Some(machine(Some(37.0), 40))), plain());
        assert_eq!(
            rows,
            [
                "MACHINE  CPU 37%（32 コアのうち 11.8）  負荷 4.1 3.2 3.0  メモリ 24G / 64G（38%）  ディスク 空き 639G / 1007G（63%）"
            ]
        );
        // No CPU before a second look: the rest is there.
        let first = machine_line(&panel_with(Some(machine(None, 40))), plain());
        assert!(first[0].contains("CPU -（32 コアのうち -）"), "{first:?}");
        // Colour: dim while there is room, yellow at 90% of the CPU or of the memory.
        let paint = Paint::new(true);
        let calm = machine_line(&panel_with(Some(machine(Some(37.0), 40))), paint);
        let cpu_full = machine_line(&panel_with(Some(machine(Some(95.0), 40))), paint);
        let memory_full = machine_line(&panel_with(Some(machine(Some(10.0), 4))), paint);
        assert!(
            !calm[0].contains("\x1b[33m") && cpu_full[0].contains("\x1b[33m") && memory_full[0].contains("\x1b[33m")
        );
        // The disk: yellow under a tenth free and dim at a tenth or more, with the CPU and the memory under 90% in both (the pair that fails and the pair that does not). The line is relative, so a small disk with the same share is alike.
        let with_disk = |free: u64, total: u64| {
            let mut machine = machine(Some(37.0), 40);
            machine.disk = Some(DiskUse { free, total });
            machine_line(&panel_with(Some(machine)), paint)
        };
        assert!(with_disk(99, 1000)[0].contains("\x1b[33m"));
        assert!(!with_disk(100, 1000)[0].contains("\x1b[33m"));
        assert!(
            with_disk(GIB / 20, GIB / 2)[0].contains("\x1b[33m") && with_disk(GIB / 5, GIB / 2)[0].contains("\x1b[2m")
        );
        // The disk part alone goes where the file system cannot be read; the CPU, the load and the memory stay, and the row is not yellow for it.
        let mut unread = machine(Some(37.0), 40);
        unread.disk = None;
        let rows = machine_line(&panel_with(Some(unread)), paint);
        assert!(
            rows[0].contains("メモリ 24G / 64G（38%）") && !rows[0].contains("ディスク"),
            "{rows:?}"
        );
        assert!(!rows[0].contains("\x1b[33m"));
        // Not read (off, or no /proc), or no machine part: no row.
        assert!(machine_line(&panel(), plain()).is_empty());
        assert!(machine_line(&panel_with(None), plain()).is_empty());
    }
}
