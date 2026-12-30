//! The sentences about whose records are whose. A sentence states the fact and names the command as the owner's to decide: an agent reads it too, and must not take it as an order (→ docs/decisions/records.md#記録を移すコマンドは持ち主の判断で-organizer-が実行する).

use super::claims;
use super::files::Counts;
use super::sources::Found;
use super::view::View;
use crate::message::io::dirs::Dirs;
use crate::msg;
use crate::records::core::matching::Match;
use crate::records::core::standing::{Standing, Why};
use crate::worker_clone::Place;

/// What the claim of the key says of its owner: (the clone, the `origin`), `-` where it says nothing.
pub fn owner_of(view: &View) -> (String, String) {
    let owner = view.claim.as_ref().ok().and_then(|claim| claim.owner.as_ref());
    (
        owner.map_or_else(|| "-".to_string(), |owner| owner.root.clone()),
        owner
            .and_then(|owner| owner.origin.clone())
            .unwrap_or_else(|| "-".to_string()),
    )
}

/// The sentence that records under the clone's key are not this repository's, with what the owner can do. None when they are.
pub fn foreign(dirs: &Dirs, view: &View, place: &Place) -> Option<String> {
    let Standing::Foreign(why) = view.standing else {
        return None;
    };
    let (root, origin) = owner_of(view);
    let key = view.key.as_str();
    let mut text = match why {
        Why::SameOrigin => msg!(
            "records.foreign_same_origin",
            "{key} の下の記録は、同じ origin の別の clone（{root}）のものなので、表示も変更もしない。このリポジトリをここに clone し直したのなら、持ち主の判断で harness records adopt {key} を実行すると引き継げる。そうでなければ、harness records set-aside で退避できる（削除はしない）",
            key = key,
            root = root
        ),
        Why::Other => msg!(
            "records.foreign_other",
            "{key} の下の記録は、別のリポジトリ（clone {root}・origin {origin}）のものなので、表示も変更もしない。持ち主の判断で harness records set-aside を実行すると退避できる（削除はしない）",
            key = key,
            root = root,
            origin = origin
        ),
        Why::MovedHere => msg!(
            "records.foreign_moved_here",
            "{key} の下の記録は、この clone がここへ移る前に書かれたものなので、表示も変更もしない。持ち主の判断で harness records set-aside を実行すると退避できる（削除はしない）",
            key = key
        ),
        Why::Unreadable => msg!(
            "records.foreign_unreadable",
            "claim {path} を読めないので、{key} の下の記録を、表示も変更もしない。このリポジトリの記録なら、持ち主の判断で harness records adopt {key} を実行する",
            path = claims::path(dirs, key).display(),
            key = key
        ),
    };
    if matches!(place, Place::Worker { .. }) {
        text.push_str(&msg!(
            "records.tell_organizer",
            "。records の操作は Organizer の clone で行うので、Worker は実行せず、Organizer に知らせる"
        ));
    }
    Some(text)
}

/// The sentence for a set of records that may be this repository's.
pub fn moved(found: &Found) -> String {
    let at = found.source.recorded_root().unwrap_or("-");
    let name = found.source.name.as_str();
    if found.matched == Match::Certain {
        msg!(
            "records.moved",
            "このリポジトリの記録が、前の場所（{at}）の {name} にある。持ち主の判断で harness records adopt {name} を実行すると引き継げる",
            at = at,
            name = name
        )
    } else {
        msg!(
            "records.moved_possible",
            "このリポジトリのものかもしれない記録が {name}（{at}）にある。harness records list で確認する",
            name = name,
            at = at
        )
    }
}

/// The line at the first claim of records that an earlier version wrote.
pub fn first_claim(view: &View, counts: Counts) -> String {
    msg!(
        "records.first_claim",
        "{key} の下の記録（tasks {tasks} 行・会話 {sessions} 件・schedule {schedule} 行。clone {root}）を、このリポジトリのものとして持ち主を記録した。違うときは、持ち主の判断で harness records set-aside を実行すると退避できる",
        key = view.key,
        tasks = counts.tasks,
        sessions = counts.sessions,
        schedule = counts.schedule,
        root = view.root.display()
    )
}
