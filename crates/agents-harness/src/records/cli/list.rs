//! `harness records list`: the records under this clone's key and every other set on the machine, with how each matches. Writes nothing and claims nothing.

use super::{setup, stop};
use crate::external_text::one_line;
use crate::msg;
use crate::records::core::matching::{Match, Reason};
use crate::records::core::standing::Standing;
use crate::records::io::files::{Counts, under};
use crate::records::io::sources::{Found, all};

/// The four counts of a set, as every line of the command shows them.
pub fn counts_text(counts: Counts) -> String {
    msg!(
        "records.counts",
        "tasks {tasks} 行・会話 {sessions} 件・schedule {schedule} 行・クラウドの Worker {cloud} 個",
        tasks = counts.tasks,
        sessions = counts.sessions,
        schedule = counts.schedule,
        cloud = counts.cloud
    )
}

fn standing_text(standing: Standing) -> String {
    match standing {
        Standing::Free => msg!("records.standing_free", "記録は無い"),
        Standing::Own => msg!("records.standing_own", "この clone のもの"),
        Standing::Unclaimed => msg!("records.standing_unclaimed", "持ち主をまだ記録していない"),
        Standing::Foreign(_) => msg!("records.standing_foreign", "この clone のものでない"),
    }
}

pub fn match_text(matched: Match) -> String {
    match matched {
        Match::Certain => msg!("records.match_certain", "この clone のもの（id が一致する）"),
        Match::Possible(Reason::Copies) => msg!(
            "records.match_copies",
            "この clone のものかもしれない（id が一致するが、同じ id の clone がほかにもある）"
        ),
        Match::Possible(Reason::Origin) => {
            msg!("records.match_origin", "この clone のものかもしれない（origin が同じ）")
        }
        Match::Possible(Reason::Name) => msg!(
            "records.match_name",
            "この clone のものかもしれない（持ち主の記録が無く、ディレクトリ名が同じ）"
        ),
        Match::Possible(Reason::Unnamed) => msg!(
            "records.match_unnamed",
            "この clone のものかもしれない（持ち主の記録が無く、名前が key の形でない）"
        ),
        Match::Stands => msg!(
            "records.match_stands",
            "記録の場所に別の clone がある（ここでは引き継げない）"
        ),
        Match::No => msg!("records.match_no", "一致するものは無い"),
    }
}

/// The clone and the `origin` a set was kept for, `-` where it says nothing.
pub fn whose(found: &Found) -> (String, String) {
    let origin = found.source.owner.as_ref().and_then(|owner| owner.origin.clone());
    (
        one_line(found.source.recorded_root().unwrap_or("-")),
        one_line(&origin.unwrap_or_else(|| "-".to_string())),
    )
}

fn row(found: &Found) -> String {
    let (root, origin) = whose(found);
    msg!(
        "records.list_row",
        "  {name}: clone {root}・origin {origin}・{counts}: {matched}",
        name = one_line(&found.source.name),
        root = root,
        origin = origin,
        counts = counts_text(found.counts),
        matched = match_text(found.matched)
    )
}

pub fn list() -> i32 {
    let (dirs, _here, view) = match setup() {
        Ok(setup) => setup,
        Err(why) => return stop(&why),
    };
    println!(
        "{}",
        msg!(
            "records.list_own",
            "このリポジトリの記録（{key}）: {standing}。{counts}",
            key = view.key,
            standing = standing_text(view.standing),
            counts = counts_text(under(&dirs, &view.key).counts())
        )
    );
    let others = all(&dirs, &view);
    if others.is_empty() {
        println!("{}", msg!("records.list_none", "ほかの場所の記録は無い。"));
    } else {
        println!("{}", msg!("records.list_others", "ほかの場所の記録:"));
    }
    for found in &others {
        println!("{}", row(found));
    }
    0
}
