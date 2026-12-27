//! The launch line of each Worker that `harness start --check` says it would open after tmuxp (the Workers of `[launch]` `min_workers`), with the profile of its number applied
//! (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).

use super::Setup;
use crate::msg;

pub(super) fn print(setup: &Setup) {
    for (number, _) in &setup.added {
        match super::exec::worker_line(setup, *number) {
            Ok(line) => println!(
                "    {}",
                msg!(
                    "start.plan_worker_line",
                    "Worker {number} の起動の行: {line}",
                    number = number,
                    line = line
                )
            ),
            Err(why) => println!("    {why}"),
        }
    }
}
