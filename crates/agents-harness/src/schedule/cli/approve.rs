//! `harness schedule approve`: the owner of the machine approves the definitions that wait, on a terminal, after reading them in full (→ docs/decisions/schedule.md#承認は持ち主が端末で行い定義の-hash-を機械の側に記録する).
//!
//! The text of a request is committed to the repository, so it reaches the Organizer of whoever cloned it. The approval is the owner's, kept outside the clones (`schedule/<repository>/`), and names the hash of the whole
//! definition, so a request that was pulled in, or edited, waits until the owner reads it and approves it again. It is accepted only where standard input and standard output are both a terminal: a command that an agent types
//! through a tool has its output captured, so it is refused. This does not stop a person-less terminal (`script`, or keys sent to a pane by `tmux send-keys`); that is a known limit, in the decision record.

use std::io::BufRead;

use super::place::repository;
use crate::iso;
use crate::msg;
use crate::records::io::access::{Use, access};
use crate::schedule::core::record::Line;
use crate::schedule::core::spec::{Item, describe, hash};
use crate::schedule::core::state::{ItemState, fold};
use crate::schedule::io::settings;
use crate::schedule::io::store::ScheduleLog;

/// Whether standard input and standard output are both a terminal.
fn on_terminal() -> bool {
    // SAFETY: isatty only reads the state of a file descriptor.
    unsafe { libc::isatty(libc::STDIN_FILENO) == 1 && libc::isatty(libc::STDOUT_FILENO) == 1 }
}

fn show(item: &Item) {
    println!(
        "{}",
        msg!(
            "schedule.approve_item",
            "予定 {name}（{when}）",
            name = item.name,
            when = describe(&item.when)
        )
    );
    println!("---\n{}\n---", item.message.trim_end_matches('\n'));
}

/// The requests whose definition the log has not approved, in the order written.
fn waiting<'a>(items: &'a [Item], states: &std::collections::BTreeMap<String, ItemState>) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|item| {
            !states
                .get(&item.name)
                .is_some_and(|state| state.approved.contains_key(&hash(item)))
        })
        .collect()
}

/// `harness schedule approve`.
pub fn approve(check: bool) -> i32 {
    let (dirs, repo) = match (crate::message::io::dirs::current(), repository()) {
        (Ok(dirs), Ok(repo)) => (dirs, repo),
        (Err(why), _) | (_, Err(why)) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let found = match settings::read(&repo.root) {
        Ok(found) => found,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    for problem in &found.problems {
        eprintln!(
            "{}",
            msg!("schedule.list_problem", "誤り: {problem}", problem = problem)
        );
    }
    let records = access(&dirs, &repo.here, Use::writing(check));
    records.say();
    if !records.usable {
        return 1;
    }
    let log = ScheduleLog::of(&dirs, &repo.key);
    let pending: Vec<Item> = waiting(&found.items, &fold(&log.read().0))
        .into_iter()
        .cloned()
        .collect();
    if pending.is_empty() {
        println!("{}", msg!("schedule.approve_none", "承認を待つ依頼は無い"));
        return i32::from(!found.problems.is_empty());
    }
    for item in &pending {
        show(item);
    }
    if check {
        println!(
            "{}",
            msg!(
                "schedule.approve_check",
                "上の {count} 件が承認を待っている（--check は何も書かない）",
                count = pending.len()
            )
        );
        return 0;
    }
    if !on_terminal() {
        eprintln!(
            "{}",
            msg!(
                "schedule.approve_not_terminal",
                "承認は、標準入力と標準出力がどちらもターミナルのときだけ受け付ける（エージェントがツールで実行したコマンドと pipe は止める）。持ち主が自分のターミナルで実行する"
            )
        );
        return 1;
    }
    println!(
        "{}",
        msg!(
            "schedule.approve_ask",
            "上の {count} 件を承認すると、決まった時刻に、このリポジトリの Organizer へ、この文がメッセージとして送られる。承認するなら yes と入力する:",
            count = pending.len()
        )
    );
    let mut answer = String::new();
    if std::io::stdin().lock().read_line(&mut answer).is_err() || answer.trim() != "yes" {
        println!(
            "{}",
            msg!("schedule.approve_declined", "承認しなかった（何も書いていない）")
        );
        return 1;
    }
    match write(&log, &pending) {
        Ok(count) => {
            println!(
                "{}",
                msg!(
                    "schedule.approve_done",
                    "{count} 件を承認した。回は、今から数える",
                    count = count
                )
            );
            0
        }
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

/// Writes `approved` for each of `pending` that the log still does not approve (read again under the lock), and returns how many.
fn write(log: &ScheduleLog, pending: &[Item]) -> Result<usize, String> {
    let held = log.hold()?;
    let states = fold(&held.read().0);
    let mut count = 0;
    for item in waiting(pending, &states) {
        held.append(&Line::Approved {
            at: iso::format(crate::clock::now_ms()),
            name: item.name.clone(),
            hash: hash(item),
        })?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schedule::core::spec::When;
    use crate::tempdir::TempDir;

    fn item(name: &str, message: &str) -> Item {
        Item {
            name: name.into(),
            when: When::At {
                minute: 540,
                days: 0b0111_1111,
            },
            message: message.into(),
        }
    }

    #[test]
    fn what_is_approved_is_not_asked_again_and_an_edited_request_is_asked_again() {
        let scratch = TempDir::new("schedule-approve-").unwrap();
        let log = ScheduleLog::at(&scratch.path.join("schedule/repo"));
        let (a, b) = (item("a", "m"), item("b", "n"));
        let both = [a.clone(), b.clone()];
        assert_eq!(write(&log, &both).unwrap(), 2);
        // Passing: a second approval of the same definitions writes nothing. Failing: the text of b edited is waiting again, and a is not.
        assert_eq!(write(&log, &both).unwrap(), 0);
        let edited = [a, item("b", "n2")];
        let states = fold(&log.read().0);
        assert_eq!(
            waiting(&edited, &states)
                .iter()
                .map(|item| item.name.as_str())
                .collect::<Vec<_>>(),
            ["b"]
        );
        assert_eq!(write(&log, &edited).unwrap(), 1);
    }
}
