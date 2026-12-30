//! `harness schedule list`: the requests of the repository, whether the owner approved each, when the next round falls, and what became of the last (→ docs/decisions/schedule.md#schedule-list-は承認と次の回と最後の結果を出しcheck-は設定の誤りだけを見る).
//!
//! It writes nothing but the claim of the records (→ docs/decisions/records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ). `--check` looks only for mistakes in the settings (a request that is not valid, a file that cannot be read) and ends with 1 when there are any; a request that waits for approval is
//! not a mistake, and is told in the plain list.

use serde_json::{Value, json};

use super::place::repository;
use crate::msg;
use crate::records::io::access::{Use, access};
use crate::schedule::core::slots::next;
use crate::schedule::core::spec::{Item, Settings, describe, hash};
use crate::schedule::core::state::{ItemState, fold};
use crate::schedule::io::settings;
use crate::schedule::io::store::ScheduleLog;
use crate::schedule::io::zone::Machine;

fn state_text(item: &Item, state: &ItemState) -> String {
    let approved = state.approved.contains_key(&hash(item));
    if approved {
        msg!("schedule.state_approved", "承認済み")
    } else if state.approved.is_empty() {
        msg!("schedule.state_unapproved", "未承認")
    } else {
        msg!("schedule.state_changed", "未承認（承認した定義から変わっている）")
    }
}

fn item_value(item: &Item, state: &ItemState, now: i64) -> Value {
    let upcoming = next(item, &Machine, now);
    json!({
        "name": item.name,
        "when": describe(&item.when),
        "hash": hash(item),
        "approved": state.approved.contains_key(&hash(item)),
        "next": upcoming.map(|slot| slot.label),
        "last_sent": state.sent.as_ref().map(|sent| json!({
            "slot": sent.slot, "at": sent.at, "message": sent.message, "to": sent.to,
        })),
        "last_missed": state.missed.as_ref().map(|(slot, count, why)| json!({
            "slot": slot, "count": count, "why": why.as_str(),
        })),
        "last_failed": state.failed.as_ref().map(|(slot, reason)| json!({ "slot": slot, "reason": reason })),
    })
}

fn item_lines(item: &Item, state: &ItemState, now: i64) -> Vec<String> {
    let mut lines = vec![format!(
        "- {} ({}): {}",
        item.name,
        describe(&item.when),
        state_text(item, state)
    )];
    if !state.approved.contains_key(&hash(item)) {
        lines.push(msg!(
            "schedule.list_approve_hint",
            "  承認するには、ターミナルで harness schedule approve を実行する（送るのは承認の後。承認の前の回は送らない）"
        ));
    }
    match next(item, &Machine, now) {
        Some(slot) => lines.push(msg!("schedule.list_next", "  次の回: {slot}", slot = slot.label)),
        None => lines.push(msg!("schedule.list_next_none", "  次の回: 8 日以内には無い")),
    }
    if let Some(sent) = &state.sent {
        lines.push(msg!(
            "schedule.list_sent",
            "  最後に送った回: {slot}（{at}・メッセージ {id}・宛先 {to}）",
            slot = sent.slot,
            at = sent.at,
            id = sent.message,
            to = sent.to
        ));
    }
    if let Some((slot, count, why)) = &state.missed {
        lines.push(msg!(
            "schedule.list_missed",
            "  最後に送らなかった回: {slot}（{count} 回・{why}）",
            slot = slot,
            count = count,
            why = why.as_str()
        ));
    }
    if let Some((slot, reason)) = &state.failed {
        lines.push(msg!(
            "schedule.list_failed",
            "  最後に送れなかった回: {slot}（{reason}）",
            slot = slot,
            reason = reason
        ));
    }
    lines
}

fn print_check(read: &Result<Settings, String>) -> i32 {
    match read {
        Err(why) => {
            println!("{why}");
            1
        }
        Ok(found) if !found.problems.is_empty() => {
            for problem in &found.problems {
                println!("{problem}");
            }
            1
        }
        Ok(found) => {
            println!(
                "{}",
                msg!(
                    "schedule.check_ok",
                    "設定に誤りは無い（依頼 {count} 件）",
                    count = found.items.len()
                )
            );
            0
        }
    }
}

/// `harness schedule list`.
pub fn list(json_out: bool, check: bool) -> i32 {
    let (dirs, repo) = match (crate::message::io::dirs::current(), repository()) {
        (Ok(dirs), Ok(repo)) => (dirs, repo),
        (Err(why), _) | (_, Err(why)) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let read = settings::read(&repo.root);
    if check {
        return print_check(&read);
    }
    let found = match read {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let records = access(&dirs, &repo.here, Use::Read);
    records.say();
    let states = if records.usable {
        fold(&ScheduleLog::of(&dirs, &repo.key).read().0)
    } else {
        std::collections::BTreeMap::new()
    };
    let now = crate::clock::now();
    let empty = ItemState::default();
    if json_out {
        let items: Vec<Value> = found
            .items
            .iter()
            .map(|item| item_value(item, states.get(&item.name).unwrap_or(&empty), now))
            .collect();
        let value = json!({
            "repository": repo.root.display().to_string(),
            "late_hours": found.late_hours,
            "problems": found.problems,
            "items": items,
        });
        println!("{value}");
        return 0;
    }
    println!(
        "{}",
        msg!(
            "schedule.list_head",
            "{root}: 依頼 {count} 件（時刻から {hours} 時間を超えた回は送らない）",
            root = repo.root.display(),
            count = found.items.len(),
            hours = found.late_hours
        )
    );
    for item in &found.items {
        for line in item_lines(item, states.get(&item.name).unwrap_or(&empty), now) {
            println!("{line}");
        }
    }
    for problem in &found.problems {
        println!(
            "{}",
            msg!("schedule.list_problem", "誤り: {problem}", problem = problem)
        );
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::core::record::Line;
    use crate::schedule::core::spec::When;

    fn item() -> Item {
        Item {
            name: "daily".into(),
            when: When::At {
                minute: 540,
                days: 0b0111_1111,
            },
            message: "m".into(),
        }
    }

    #[test]
    fn an_unapproved_request_says_how_to_approve_and_a_changed_one_says_it_changed() {
        let item = item();
        let none = ItemState::default();
        let text = item_lines(&item, &none, 1_794_355_200).join("\n");
        // Failing (the state is not approved): the line says so and names the command. Passing: an approved one has no such line.
        assert!(text.contains("未承認") && text.contains("harness schedule approve"));
        let approved = fold(&[Line::Approved {
            at: "2026-11-10T00:00:00.000Z".into(),
            name: "daily".into(),
            hash: hash(&item),
        }]);
        let text = item_lines(&item, &approved["daily"], 1_794_355_200).join("\n");
        assert!(text.contains("承認済み") && !text.contains("harness schedule approve"));
        let changed = fold(&[Line::Approved {
            at: "2026-11-10T00:00:00.000Z".into(),
            name: "daily".into(),
            hash: "other".into(),
        }]);
        assert!(item_lines(&item, &changed["daily"], 1_794_355_200)[0].contains("変わっている"));
    }
}
