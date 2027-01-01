//! The range of the number of Workers (`[launch] min_workers` / `max_workers`), and the decisions that depend only on counts and numbers: whether one more may be added,
//! whether one may be removed, which clone number is next, and which window a new pane goes to.
//!
//! Nothing here reads tmux or git, so the decision table can run without them (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする).

use crate::config::{self, defaults};
use crate::msg;

use crate::worker_panes::WorkerPane;

/// The most Worker panes one window holds. The fifth goes to the next window.
pub const PER_WINDOW: usize = 4;
/// The first clone number of a Worker (the Organizer's clone has no number).
pub const FIRST_NUMBER: u32 = 2;

/// The minimum and maximum number of Workers.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Limits {
    pub min: usize,
    pub max: usize,
}

/// The limits from the two integers of the settings. Err is the reason: both must be at least 1, and the minimum must not exceed the maximum.
pub fn judge_limits(min: i64, max: i64) -> Result<Limits, String> {
    if min < 1 || max < 1 || min > max {
        return Err(msg!(
            "workers.limits_invalid",
            "[launch] の min_workers（{min}）と max_workers（{max}）は、どちらも 1 以上で、min_workers ≦ max_workers にする",
            min = min,
            max = max
        ));
    }
    Ok(Limits {
        min: min as usize,
        max: max as usize,
    })
}

/// The limits from the values of `[launch]`.
pub fn limits_from(values: &[(String, config::value::Value)]) -> Result<Limits, String> {
    judge_limits(
        config::typed::int(values, "MIN_WORKERS"),
        config::typed::int(values, "MAX_WORKERS"),
    )
}

/// Reads the limits from `[launch]`. A value of the wrong type and an unreadable config are not read as the default but returned as the reason.
pub fn read_limits() -> Result<Limits, String> {
    let values = config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
        msg!(
            "workers.limits_unreadable",
            "設定を読めないので、[launch] の min_workers と max_workers が分からない（{why}）",
            why = why
        )
    })?;
    limits_from(&values)
}

/// The maximum number of cloud Workers from the values of `[launch]`: 0 or more.
pub fn cloud_limit_from(values: &[(String, config::value::Value)]) -> Result<usize, String> {
    let max = config::typed::int(values, "MAX_CLOUD_WORKERS");
    usize::try_from(max).map_err(|_| {
        msg!(
            "workers.cloud_limit_invalid",
            "[launch] の max_cloud_workers（{max}）は 0 以上にする",
            max = max
        )
    })
}

/// Reads `[launch] max_cloud_workers`, as `read_limits` reads the other two.
pub fn read_cloud_limit() -> Result<usize, String> {
    let values = config::section::values_strict("launch", &defaults::defaults("launch")).map_err(|why| {
        msg!(
            "workers.cloud_limit_unreadable",
            "設定を読めないので、[launch] の max_cloud_workers が分からない（{why}）",
            why = why
        )
    })?;
    cloud_limit_from(&values)
}

/// The reason to stop if one more cloud Worker would exceed the maximum. `count` is the number of cloud Workers recorded now.
pub fn check_add_cloud(count: usize, max: usize) -> Result<(), String> {
    if max == 0 {
        return Err(msg!(
            "workers.cloud_off",
            "[launch] の max_cloud_workers が 0（既定）なので、クラウドの Worker は追加できない。使うときは、設定の max_cloud_workers を 1 以上にして commit する"
        ));
    }
    if count >= max {
        return Err(msg!(
            "workers.cloud_at_max",
            "クラウドの Worker は今 {count} 個で、最大（max_cloud_workers = {max}）に達しているので、追加できない。増やすときは、設定の max_cloud_workers を変えて commit する。減らすときは harness workers remove --worker <名前> を使う",
            count = count,
            max = max
        ));
    }
    Ok(())
}

/// The reason to stop if one more Worker would exceed the maximum. `count` is the number of Workers now.
pub fn check_add(count: usize, limits: Limits) -> Result<(), String> {
    if count >= limits.max {
        return Err(msg!(
            "workers.at_max",
            "Worker は今 {count} 個で、最大（max_workers = {max}）に達しているので、追加できない。増やすときは、設定の max_workers を変えて commit する",
            count = count,
            max = limits.max
        ));
    }
    Ok(())
}

/// The reason to stop if removing one Worker would go below the minimum.
pub fn check_remove(count: usize, limits: Limits) -> Result<(), String> {
    if count <= limits.min {
        return Err(msg!(
            "workers.at_min",
            "Worker は今 {count} 個で、最小（min_workers = {min}）に達しているので、削除できない。減らすときは、設定の min_workers を変えて commit する",
            count = count,
            min = limits.min
        ));
    }
    Ok(())
}

/// The reason to stop if `harness tasks` would not accept the number to add as a Worker clone (the same rule as how a clone is read as a Worker clone). `used` are the numbers the Workers use now.
pub fn check_number(number: u32, max: usize, used: &[u32]) -> Result<(), String> {
    let allowed = crate::worker_clone::Allowed {
        max: u32::try_from(max).unwrap_or(u32::MAX),
        listed: used.to_vec(),
    };
    if !allowed.has(number) {
        return Err(msg!(
            "workers.number_not_accepted",
            "追加する番号 {number} は、max_workers = {max} の clone の番号に使えないので、追加できない",
            number = number,
            max = max
        ));
    }
    Ok(())
}

/// The lowest clone number from 2 that no Worker uses.
pub fn next_number(used: &[u32]) -> u32 {
    (FIRST_NUMBER..)
        .find(|number| !used.contains(number))
        .unwrap_or(FIRST_NUMBER)
}

/// Where a new Worker pane goes.
#[derive(Debug, PartialEq, Eq)]
pub enum Placement {
    /// Split the window `window` (its id), after the pane `after`.
    Split { window: String, after: String },
    /// Open a new window with this name.
    NewWindow { name: String },
}

/// Decides the placement: the first window (in order) that holds fewer than `PER_WINDOW` Worker panes is split, and if every window is full (or there is none), a new window is opened.
/// Its name is the first of `workers`, `workers-2`, `workers-3` … that no window of the session uses (`window_names`).
pub fn place(workers: &[WorkerPane], window_names: &[String]) -> Placement {
    let mut windows: Vec<(&str, usize, &str)> = Vec::new();
    for worker in workers {
        match windows.iter_mut().find(|(id, _, _)| *id == worker.window_id) {
            Some(entry) => {
                entry.1 += 1;
                entry.2 = &worker.pane;
            }
            None => windows.push((&worker.window_id, 1, &worker.pane)),
        }
    }
    if let Some((window, _, after)) = windows.iter().find(|(_, count, _)| *count < PER_WINDOW) {
        return Placement::Split {
            window: (*window).to_string(),
            after: (*after).to_string(),
        };
    }
    let name = std::iter::once("workers".to_string())
        .chain((2..).map(|index| format!("workers-{index}")))
        .find(|name| !window_names.contains(name))
        .unwrap_or_else(|| "workers".to_string());
    Placement::NewWindow { name }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn pane(window: &str, pane: &str, number: u32) -> WorkerPane {
        WorkerPane {
            number,
            pane: pane.to_string(),
            window_id: window.to_string(),
            window_name: String::new(),
            agent: None,
            clone: PathBuf::from("/x"),
        }
    }

    fn names(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn limits_must_be_at_least_one_and_ordered() {
        let rows: &[(i64, i64, bool)] = &[
            (2, 4, true),
            (1, 8, true),
            (3, 3, true),
            (0, 4, false),
            (2, 0, false),
            (-1, 4, false),
            (5, 4, false),
        ];
        for (min, max, ok) in rows {
            assert_eq!(judge_limits(*min, *max).is_ok(), *ok, "{min} {max}");
        }
        assert_eq!(judge_limits(1, 8), Ok(Limits { min: 1, max: 8 }));
    }

    #[test]
    fn a_cloud_worker_is_added_only_below_its_own_maximum() {
        // (recorded, maximum, stops)
        let rows: &[(usize, usize, bool)] = &[(0, 0, true), (0, 1, false), (1, 1, true), (1, 2, false), (3, 2, true)];
        for (count, max, stops) in rows {
            assert_eq!(check_add_cloud(*count, *max).is_err(), *stops, "{count} {max}");
        }
        assert!(check_add_cloud(1, 1).unwrap_err().contains("max_cloud_workers"));
        // The value of the setting: 0 or more passes, below 0 does not.
        let value = |max| vec![("MAX_CLOUD_WORKERS".to_string(), config::value::Value::Int(max))];
        assert_eq!(cloud_limit_from(&value(0)), Ok(0));
        assert_eq!(cloud_limit_from(&value(3)), Ok(3));
        assert!(cloud_limit_from(&value(-1)).is_err());
    }

    #[test]
    fn the_number_to_add_is_one_that_tasks_accepts() {
        // (max_workers, the numbers used, the number to add, accepted)
        let rows: &[(usize, &[u32], u32, bool)] = &[
            // Passing: clones 2 to 8 with max 8 add 9.
            (8, &[2, 3, 4, 5, 6, 7, 8], 9, true),
            (4, &[], 2, true),
            // Failing: 10 is over the highest number of 8 Workers.
            (8, &[2, 3, 4, 5, 6, 7, 8], 10, false),
        ];
        for (max, used, number, ok) in rows {
            assert_eq!(
                check_number(*number, *max, used).is_ok(),
                *ok,
                "{max} {used:?} {number}"
            );
        }
    }

    #[test]
    fn add_stops_at_the_maximum_and_remove_stops_at_the_minimum() {
        let limits = Limits { min: 2, max: 4 };
        // (count, add stops, remove stops)
        let rows: &[(usize, bool, bool)] = &[
            (1, false, true),
            (2, false, true),
            (3, false, false),
            (4, true, false),
            (5, true, false),
        ];
        for (count, add_stops, remove_stops) in rows {
            assert_eq!(check_add(*count, limits).is_err(), *add_stops, "add {count}");
            assert_eq!(check_remove(*count, limits).is_err(), *remove_stops, "remove {count}");
        }
        let text = check_add(4, limits).unwrap_err();
        assert!(text.contains('4') && text.contains("max_workers"), "{text}");
    }

    #[test]
    fn the_next_number_is_the_lowest_unused_from_two() {
        assert_eq!(next_number(&[]), 2);
        assert_eq!(next_number(&[2, 3]), 4);
        assert_eq!(next_number(&[3, 4]), 2);
        assert_eq!(next_number(&[2, 4, 5]), 3);
        // The Organizer's clone has no number, and 1 is not a Worker's.
        assert_eq!(next_number(&[1]), 2);
    }

    #[test]
    fn a_window_holds_four_worker_panes() {
        let full = vec![
            pane("@1", "%2", 2),
            pane("@1", "%3", 3),
            pane("@1", "%4", 4),
            pane("@1", "%5", 5),
        ];
        // Failing example: four in the window, so a new window is opened.
        assert_eq!(
            place(&full, &names(&["organizer", "workers", "watch"])),
            Placement::NewWindow {
                name: "workers-2".to_string()
            }
        );
        // Passing example: three in the window, so it is split after the last pane.
        assert_eq!(
            place(&full[..3], &names(&["workers"])),
            Placement::Split {
                window: "@1".to_string(),
                after: "%4".to_string()
            }
        );
        // The first window with room wins, even when a later one has fewer.
        let mut two = full.clone();
        two.push(pane("@2", "%6", 6));
        assert_eq!(
            place(&two, &names(&["workers", "workers-2"])),
            Placement::Split {
                window: "@2".to_string(),
                after: "%6".to_string()
            }
        );
        // No Worker yet: the first window is named `workers`, and a name in use is skipped.
        assert_eq!(
            place(&[], &names(&["organizer"])),
            Placement::NewWindow {
                name: "workers".to_string()
            }
        );
        assert_eq!(
            place(&[], &names(&["workers", "workers-2"])),
            Placement::NewWindow {
                name: "workers-3".to_string()
            }
        );
    }
}
