//! Taking a wrong `records adopt` back: `records adopt <key>-before-adopt-<time>`. The lines the adopted records added leave the logs, the conversations they added go back, and the set they came from is offered
//! again. What was written since stays (→ docs/decisions/records.md#誤った引き継ぎは引き継ぎ前の名前を-adopt-すると取り消せる).

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::claims;
use super::files::{LOG, Set, log_text, under, within};
use super::moves::{keep, locks, move_file};
use super::sources::{Origin, aside_dir, read_from, write_from};
use super::view::View;
use crate::message::io::dirs::{Dirs, ensure_private};
use crate::message::io::store::write_private;
use crate::records::core::merge::without;
use crate::schedule::core::record::Line;
use crate::tasks::core::event::Event;

/// The file of a `before-adopt` set that says what the adoption added.
const ADOPTION: &str = "adopt.json";

/// What one `adopt` added to the records of a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adoption {
    /// The set under `set-aside/` the records came from.
    pub source: String,
    /// The names of the conversation files that moved into the key.
    pub added: Vec<String>,
    /// The names of the files of cloud Workers that were copied into the key.
    pub clouds: Vec<String>,
}

pub fn record(dirs: &Dirs, before: &str, adoption: &Adoption) -> Result<(), String> {
    let value = json!({"source": adoption.source, "added": adoption.added, "clouds": adoption.clouds});
    write_private(
        &aside_dir(dirs).join(before).join(ADOPTION),
        value.to_string().as_bytes(),
    )
}

/// The adoption that the set `name` was made for, when it was made for the key of `view` and has not been taken back.
pub fn adoption(dirs: &Dirs, view: &View, name: &str) -> Option<Adoption> {
    // A name, never a path.
    if name.contains('/') || read_from(dirs, name)?.key != view.key {
        return None;
    }
    let value: Value =
        serde_json::from_str(&fs::read_to_string(aside_dir(dirs).join(name).join(ADOPTION)).ok()?).ok()?;
    let texts = |value: &Value| -> Option<Vec<String>> {
        value
            .as_array()?
            .iter()
            .map(|entry| entry.as_str().map(str::to_string))
            .collect()
    };
    Some(Adoption {
        source: value.get("source")?.as_str()?.to_string(),
        added: texts(value.get("added")?)?,
        // An adoption made before cloud Workers were taken along names none.
        clouds: match value.get("clouds") {
            Some(clouds) => texts(clouds)?,
            None => Vec::new(),
        },
    })
}

/// Whether the set the adoption came from is still there. Without it nothing says which lines it brought.
pub fn source_is_there(dirs: &Dirs, adoption: &Adoption) -> bool {
    read_from(dirs, &adoption.source).is_some()
}

/// Writes the log of `dest` without the lines the log of `source` added to what `before` held.
fn take_back(dest: &Path, source: &Path, before: &Path) -> Result<(), String> {
    let added = log_text(source);
    if added.is_empty() || !dest.join(LOG).is_file() {
        return Ok(());
    }
    let left = without(&log_text(dest), &added, &log_text(before));
    write_private(&dest.join(LOG), left.as_bytes())
}

/// Takes `adoption` back, which the set `name` was made for. Returns the name of the set that holds the logs from before this.
pub fn undo(dirs: &Dirs, view: &View, name: &str, adoption: &Adoption) -> Result<String, String> {
    let _claim = claims::hold(dirs, &view.key)?;
    let dest = under(dirs, &view.key);
    let _tasks = locks::<Event>(&dest.tasks, true)?;
    let _schedule = locks::<Line>(&dest.schedule, true)?;
    let kept = keep(dirs, &view.key, "before-undo", &dest)?;
    let [source, before]: [Set; 2] = [adoption.source.as_str(), name].map(|set| within(&aside_dir(dirs).join(set)));
    take_back(&dest.tasks, &source.tasks, &before.tasks)?;
    take_back(&dest.schedule, &source.schedule, &before.schedule)?;
    for conversation in &adoption.added {
        if !source.recall.join(conversation).exists() {
            ensure_private(&aside_dir(dirs).join(&adoption.source))?;
            move_file(&dest.recall, &source.recall, conversation)?;
        }
    }
    // Only a record that is still the copy is removed: one made since under the same name is another session's.
    for file in &adoption.clouds {
        let (here, copy) = (dest.cloud.join(file), source.cloud.join(file));
        if fs::read(&here).is_ok_and(|bytes| fs::read(&copy).is_ok_and(|copied| copied == bytes)) {
            fs::remove_file(&here).map_err(|err| super::moves::failed(&here, &err))?;
        }
    }
    if let Some(origin) = read_from(dirs, &adoption.source) {
        write_from(
            dirs,
            &adoption.source,
            &Origin {
                adopted: false,
                ..origin
            },
        )?;
    }
    let file = aside_dir(dirs).join(name).join(ADOPTION);
    fs::rename(&file, file.with_extension("json.undone")).map_err(|err| super::moves::failed(&file, &err))?;
    Ok(kept)
}
