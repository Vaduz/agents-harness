//! The writes of `harness records`: setting aside, adopting and confirming. Nothing is deleted: what leaves a key is moved under `set-aside/`, and a log that is written over is copied there first
//! (→ docs/decisions/records.md#記録を移すコマンドは持ち主の判断で-organizer-が実行する).

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use super::files::{LOG, ROOT, Set, log_text, under, within};
use super::plan::Plan;
use super::sources::{Origin, aside_dir, read_from, write_from};
use super::undo::{Adoption, record};
use super::view::View;
use super::{claims, clone_id, notice};
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::lock::Lock;
use crate::message::io::store::write_private;
use crate::recall::io::store::entries;
use crate::records::core::claim::{Claim, Former, Owner};
use crate::records::core::matching::Place;
use crate::records::core::merge::{merge, without_approvals};
use crate::records::core::standing::Standing;
use crate::repo_log::{LogLine, RepoLog};
use crate::schedule::core::record::Line;
use crate::tasks::core::event::Event;

/// The time as a part of a directory name.
fn stamp() -> String {
    crate::iso::format(crate::clock::now_ms())
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect()
}

/// A name under `set-aside/` that nothing has.
fn fresh(dirs: &Dirs, base: &str) -> String {
    let base = format!("{base}-{}", stamp());
    let mut name = base.clone();
    let mut number = 1;
    while aside_dir(dirs).join(&name).exists() {
        number += 1;
        name = format!("{base}-{number}");
    }
    name
}

pub(super) fn failed(path: &Path, err: &std::io::Error) -> String {
    crate::msg!(
        "records.move_failed",
        "{path} を移せない: {err}",
        path = path.display(),
        err = err
    )
}

/// The claim of `key` to change. A file that cannot be read is kept beside itself and an empty claim is returned.
fn claim_to_change(dirs: &Dirs, key: &str) -> Result<Claim, String> {
    if let Ok(claim) = claims::read(dirs, key) {
        return Ok(claim);
    }
    let path = claims::path(dirs, key);
    let kept = path.with_extension(format!("json.unreadable-{}", stamp()));
    fs::rename(&path, &kept).map_err(|err| failed(&path, &err))?;
    Ok(Claim::default())
}

/// The locks the logs of a set are appended under, so that no line is written while its file is moved. A log that has no directory has no writer.
pub(super) fn locks<L: LogLine>(dir: &Path, make: bool) -> Result<Option<Lock>, String> {
    if !make && !dir.is_dir() {
        return Ok(None);
    }
    RepoLog::<L>::at(dir).hold().map(|held| Some(held.into_lock()))
}

/// Moves the file `name` of `from` into `to`, when there is one.
pub(super) fn move_file(from: &Path, to: &Path, name: &str) -> Result<(), String> {
    let source = from.join(name);
    if !source.is_file() {
        return Ok(());
    }
    ensure_private(to)?;
    fs::rename(&source, to.join(name)).map_err(|err| failed(&source, &err))
}

/// Moves the records of the key `key` into a new set under `set-aside/`, not yet adopted. Returns its name.
fn move_out(dirs: &Dirs, key: &str, owner: Option<Owner>) -> Result<String, String> {
    let from = under(dirs, key);
    let _tasks = locks::<Event>(&from.tasks, false)?;
    let _schedule = locks::<Line>(&from.schedule, false)?;
    let name = fresh(dirs, key);
    // Written first: a set that was moved only in part still says where it came from.
    write_from(
        dirs,
        &name,
        &Origin {
            key: key.to_string(),
            owner,
            adopted: false,
        },
    )?;
    let to = within(&aside_dir(dirs).join(&name));
    move_file(&from.tasks, &to.tasks, LOG)?;
    move_file(&from.tasks, &to.tasks, ROOT)?;
    move_file(&from.schedule, &to.schedule, LOG)?;
    for entry in entries(&from.recall) {
        move_file(&from.recall, &to.recall, &entry.name)?;
    }
    Ok(name)
}

/// Records in the claim of `key` that its records left it: nobody owns it, and these conversations were the owner's.
fn leave(dirs: &Dirs, key: &str, owner: Option<Owner>, conversations: BTreeSet<String>) -> Result<(), String> {
    let mut claim = claim_to_change(dirs, key)?;
    claim.owner = None;
    claim.former.push(Former {
        id: owner.as_ref().and_then(|owner| owner.id.clone()),
        origin: owner.and_then(|owner| owner.origin),
        conversations: conversations.into_iter().collect(),
        at: crate::iso::format(crate::clock::now_ms()),
    });
    claims::write(dirs, key, &claim)
}

/// Writes the claim of this clone's key with this clone as the owner.
fn own(dirs: &Dirs, view: &View) -> Result<(), String> {
    let mut claim = claim_to_change(dirs, &view.key)?;
    claim.owner = Some(Owner {
        id: clone_id::ensure(&view.root),
        origin: view.me.origin.clone(),
        root: view.root.to_string_lossy().to_string(),
        at: crate::iso::format(crate::clock::now_ms()),
    });
    claims::write(dirs, &view.key, &claim)
}

/// `records set-aside`: the records under the clone's key, moved out of the way. Returns the name of the set.
pub fn set_aside(dirs: &Dirs, view: &View) -> Result<String, String> {
    let _lock = claims::hold(dirs, &view.key)?;
    let owner = claims::read(dirs, &view.key).ok().and_then(|claim| claim.owner);
    let conversations = under(dirs, &view.key).conversations();
    let name = move_out(dirs, &view.key, owner.clone())?;
    leave(dirs, &view.key, owner, conversations)?;
    Ok(name)
}

/// `records adopt <own key>`: the records under the key are this clone's from now on. Only the claim changes.
pub fn confirm(dirs: &Dirs, view: &View) -> Result<(), String> {
    let _lock = claims::hold(dirs, &view.key)?;
    own(dirs, view)
}

/// Copies the logs that are about to be written over into a set of their own, `<key>-<why>-<time>`, and returns its name.
pub(super) fn keep(dirs: &Dirs, key: &str, why: &str, dest: &Set) -> Result<String, String> {
    let name = fresh(dirs, &format!("{key}-{why}"));
    let origin = Origin {
        key: key.to_string(),
        owner: None,
        adopted: true,
    };
    write_from(dirs, &name, &origin)?;
    let to = within(&aside_dir(dirs).join(&name));
    for (dir, text) in [
        (to.tasks, log_text(&dest.tasks)),
        (to.schedule, log_text(&dest.schedule)),
    ] {
        if !text.is_empty() {
            ensure_private(&dir)?;
            write_private(&dir.join(LOG), text.as_bytes())?;
        }
    }
    Ok(name)
}

/// Writes the lines of the log of `added` into the log of `kept`, in the order of their times.
fn join(kept: &Path, added: &Path, takes: &dyn Fn(&str) -> bool) -> Result<(), String> {
    let more = log_text(added);
    if more.is_empty() {
        return Ok(());
    }
    ensure_private(kept)?;
    write_private(&kept.join(LOG), merge(&log_text(kept), &more, takes).as_bytes())
}

/// Puts the set `from` into the records of the clone's key. Returns the name of the set that holds what was there before, which also says what was added.
fn put_in(dirs: &Dirs, view: &View, from: &str, certain: bool) -> Result<String, String> {
    let source = &within(&aside_dir(dirs).join(from));
    let dest = under(dirs, &view.key);
    let _tasks = locks::<Event>(&dest.tasks, true)?;
    let _schedule = locks::<Line>(&dest.schedule, true)?;
    let before = keep(dirs, &view.key, "before-adopt", &dest)?;
    let added: Vec<_> = entries(&source.recall)
        .into_iter()
        .filter(|entry| !dest.recall.join(&entry.name).exists())
        .map(|entry| entry.name)
        .collect();
    // Written first: an adoption that stopped part way can be taken back too.
    record(
        dirs,
        &before,
        &Adoption {
            source: from.to_string(),
            added: added.clone(),
        },
    )?;
    join(&dest.tasks, &source.tasks, &|_| true)?;
    if !log_text(&dest.tasks).is_empty() {
        write_private(&dest.tasks.join(ROOT), view.root.to_string_lossy().as_bytes())?;
    }
    let takes: &dyn Fn(&str) -> bool = if certain { &|_| true } else { &without_approvals };
    join(&dest.schedule, &source.schedule, takes)?;
    for name in &added {
        if let Some(parent) = dest.recall.parent() {
            ensure_private(parent)?;
        }
        move_file(&source.recall, &dest.recall, name)?;
    }
    Ok(before)
}

/// `records adopt <name>`: the set of `plan` becomes part of the records of the clone's key. Returns the name of the set under `set-aside/` that takes the adoption back, and the sentence of a first claim when the
/// records that were already under the key had no claim: the adoption makes them this clone's too.
pub fn take(dirs: &Dirs, view: &View, plan: &Plan) -> Result<(String, Option<String>), String> {
    let name = plan.found.source.name.as_str();
    let _own = claims::hold(dirs, &view.key)?;
    // Read under the lock, as `access` does: another process may have claimed in between. The sentence is made before the other set is merged in, so that it counts the records that were there.
    let unclaimed =
        view.standing == Standing::Unclaimed && claims::read(dirs, &view.key).is_ok_and(|claim| claim.owner.is_none());
    let first = unclaimed.then(|| notice::first_claim(view, under(dirs, &view.key).counts()));
    let from_key = plan.found.source.place != Place::SetAside;
    let _other = from_key.then(|| claims::hold(dirs, name)).transpose()?;
    let kept_as = if from_key {
        let owner = plan.found.source.owner.clone();
        let conversations = plan.found.set.conversations();
        let kept_as = move_out(dirs, name, owner.clone())?;
        leave(dirs, name, owner, conversations)?;
        kept_as
    } else {
        name.to_string()
    };
    let before = put_in(dirs, view, &kept_as, plan.certain())?;
    // Marked last: a set that was not put in whole is offered again, and putting it in twice adds no line.
    if let Some(origin) = read_from(dirs, &kept_as) {
        write_from(
            dirs,
            &kept_as,
            &Origin {
                adopted: true,
                ..origin
            },
        )?;
    }
    own(dirs, view)?;
    Ok((before, first))
}
