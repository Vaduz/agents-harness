//! `harness records adopt` and `set-aside`. Each says what it did, or with `--check` what it would do (→ docs/decisions/records.md#記録を移すコマンドは持ち主の判断で-organizer-が実行する).

use super::list::{counts_text, whose};
use super::{setup, stop};
use crate::external_text::one_line;
use crate::message::io::dirs::Dirs;
use crate::msg;
use crate::records::core::standing::Standing;
use crate::records::io::files::under;
use crate::records::io::moves::{confirm, set_aside, take};
use crate::records::io::notice::owner_of;
use crate::records::io::plan::{Plan, Refusal, plan};
use crate::records::io::view::View;

fn checked() -> String {
    msg!("records.checked", "--check なので何も書いていない。")
}

pub fn set_aside_verb(check: bool) -> i32 {
    let (dirs, _here, view) = match setup() {
        Ok(setup) => setup,
        Err(why) => return stop(&why),
    };
    let counts = under(&dirs, &view.key).counts();
    if counts.is_empty() {
        println!(
            "{}",
            msg!(
                "records.nothing_to_set_aside",
                "{key} の下に、退避する記録は無い",
                key = view.key
            )
        );
        return 0;
    }
    let counts = counts_text(counts);
    if check {
        println!(
            "{}",
            msg!(
                "records.check_set_aside",
                "{key} の下の記録（{counts}）を退避する",
                key = view.key,
                counts = counts
            )
        );
        println!("{}", checked());
        return 0;
    }
    match set_aside(&dirs, &view) {
        Ok(name) => {
            println!(
                "{}",
                msg!(
                    "records.set_aside_done",
                    "{key} の下の記録（{counts}）を set-aside/{name} に退避した（削除はしていない）。引き継ぐには、引き継ぐ clone で harness records adopt {name} を実行する",
                    key = view.key,
                    counts = counts,
                    name = name
                )
            );
            0
        }
        Err(why) => stop(&why),
    }
}

/// `adopt <own key>`: confirms that the records under the key are this clone's, whoever the claim names.
fn confirm_verb(dirs: &Dirs, view: &View, check: bool) -> i32 {
    let done = if under(dirs, &view.key).counts().is_empty() {
        msg!("records.confirm_nothing", "{key} の下に記録は無い", key = view.key)
    } else if view.standing == Standing::Own {
        msg!(
            "records.confirm_own",
            "{key} の下の記録は、すでにこの clone のもの",
            key = view.key
        )
    } else {
        let (root, origin) = owner_of(view);
        if check {
            msg!(
                "records.check_confirm",
                "{key} の下の記録を、この clone のものにする（今の持ち主の記録: clone {root}・origin {origin}）",
                key = view.key,
                root = one_line(&root),
                origin = one_line(&origin)
            )
        } else if let Err(why) = confirm(dirs, view) {
            return stop(&why);
        } else {
            msg!(
                "records.confirmed",
                "{key} の下の記録を、この clone のものにした（前の持ち主の記録: clone {root}・origin {origin}）",
                key = view.key,
                root = one_line(&root),
                origin = one_line(&origin)
            )
        }
    };
    println!("{done}");
    if check {
        println!("{}", checked());
    }
    0
}

fn refusal_text(view: &View, name: &str, refusal: &Refusal) -> String {
    match refusal {
        Refusal::NoSuch => msg!(
            "records.no_such",
            "{name} という名前の記録は無い（harness records list で確認する）",
            name = one_line(name)
        ),
        Refusal::OwnForeign => msg!(
            "records.own_foreign",
            "{key} の下に、この clone のものでない記録がある。先に harness records set-aside を実行する",
            key = view.key
        ),
        Refusal::Stands(root) => msg!(
            "records.stands",
            "{name} の記録の場所（{root}）に別の clone があるので、引き継がない。その clone のものでないときは、その clone で harness records set-aside を実行し、退避した記録をここで adopt する",
            name = one_line(name),
            root = one_line(root)
        ),
    }
}

/// What there is to say about the approvals and the tasks of a plan.
fn notes(plan: &Plan) -> Vec<String> {
    let mut lines = Vec::new();
    if plan.found.counts.schedule > 0 {
        lines.push(if plan.certain() {
            msg!("records.approvals_taken", "予定の承認も引き継ぐ。")
        } else {
            msg!(
                "records.approvals_left",
                "この clone のものと確定できないので、予定の承認は引き継がない。依頼は harness schedule approve で承認し直す。"
            )
        });
    }
    for (task, now) in &plan.hidden {
        lines.push(msg!(
            "records.hidden_task",
            "{clone} の Issue {issue}（{phase}）は、同じ clone に後の割り当て（Issue {now}）があるので、一覧に出ない。",
            clone = one_line(&task.clone),
            issue = one_line(&task.issue),
            phase = task.phase.label(),
            now = one_line(now)
        ));
    }
    for task in &plan.missing {
        lines.push(msg!(
            "records.missing_clone",
            "{clone} の Issue {issue}（{phase}）の clone は、この clone の隣に無い。",
            clone = one_line(&task.clone),
            issue = one_line(&task.issue),
            phase = task.phase.label()
        ));
    }
    lines
}

pub fn adopt_verb(name: &str, check: bool) -> i32 {
    let (dirs, _here, view) = match setup() {
        Ok(setup) => setup,
        Err(why) => return stop(&why),
    };
    if name == view.key {
        return confirm_verb(&dirs, &view, check);
    }
    let plan = match plan(&dirs, &view, name) {
        Ok(plan) => plan,
        Err(refusal) => return stop(&refusal_text(&view, name, &refusal)),
    };
    let (root, origin) = whose(&plan.found);
    let what = msg!(
        "records.what",
        "{name} の記録（clone {root}・origin {origin}・{counts}）",
        name = one_line(name),
        root = root,
        origin = origin,
        counts = counts_text(plan.found.counts)
    );
    let done = if check {
        msg!(
            "records.check_adopt",
            "{what}を {key} に引き継ぐ。",
            what = what,
            key = view.key
        )
    } else {
        match take(&dirs, &view, &plan) {
            Ok(kept) => msg!(
                "records.adopted",
                "{what}を {key} に引き継いだ。引き継ぐ前のログは set-aside/{kept} に残る。",
                what = what,
                key = view.key,
                kept = kept
            ),
            Err(why) => return stop(&why),
        }
    };
    println!("{done}");
    for line in notes(&plan) {
        println!("{line}");
    }
    if check {
        println!("{}", checked());
    }
    0
}
