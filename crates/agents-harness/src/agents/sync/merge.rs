//! Merge the wiring.
//!
//! Only the keys named by `merge` in the list (nested paths such as `permissions.deny` can be written) are merged, item
//! by item. Lists are a union (the derived repository's items are kept). However, the previous-name rules of
//! permissions.allow (`delivery::retired::RETIRED_ALLOW`) are retired by name when the current wiring no longer holds them. For
//! hooks, only the harness's items (those that point to the bootstrap) are replaced, and the items added by the
//! derived repository are kept. Other keys are not touched. Values are held as order-preserving JSON (the crate's
//! `pyjson`; →
//! docs/decisions/architecture.md#json-の読み書きは-pyjson-の-1-か所に持つ), and writing does not change the order
//! that was read. Comparison follows Python's `==`: objects are compared regardless of key order and numbers by value
//! (`py_eq`; wirings that differ only in order are not counted as a difference).

use std::fs;
use std::path::Path;

use crate::delivery::{self, list::Ledger};
use crate::pyjson::{self, value::Json};
use crate::{data, githooks, msg};

/// The post-merge content of one file to merge.
pub struct Merged {
    /// The path in the derived repository's clone.
    pub rel: String,
    /// The content after merging.
    pub data: Json,
    /// The keys that change (in the order of the list).
    pub keys: Vec<String>,
    /// Whether the file is missing altogether.
    pub missing: bool,
}

/// The key from which the previous-name rules are retired.
const ALLOW_KEY: &str = "permissions.allow";

/// A text standing in for Python's `str()` (a string as is, others in JSON form; used only to see whether it contains
/// the bootstrap path).
fn text_of(value: &Json) -> String {
    match value {
        Json::Str(text) => text.clone(),
        other => pyjson::dump::dumps_with(other, Some(2), false),
    }
}

/// Whether a hook is wired by the harness. It is if its command points to the bootstrap or to the bootstrap path of a
/// previous version (`githooks::PREVIOUS_ENTRIES`; →
/// docs/decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする).
/// Items with a previous path are also replaced as harness items, so after a rename, sync never leaves an item with the
/// previous path as a derived repository's item and launches it twice alongside the new item.
pub fn is_harness_entry(entry: &Json) -> bool {
    entry
        .lookup("command")
        .is_some_and(|command| is_harness_command(&text_of(command)))
}

/// Whether a hook's command text points to the bootstrap or to the bootstrap path of a previous version. The test of
/// `is_harness_entry`, for a caller that holds the command as a string.
pub fn is_harness_command(command: &str) -> bool {
    std::iter::once(githooks::ENTRY)
        .chain(githooks::PREVIOUS_ENTRIES.iter().copied())
        .any(|path| command.contains(path))
}

/// The elements of an array (empty if not an array).
fn items(value: Option<&Json>) -> &[Json] {
    value.and_then(Json::as_array).map_or(&[], Vec::as_slice)
}

/// A copy of `group` with its `hooks` replaced.
fn with_hooks(group: &[(String, Json)], hooks: Vec<Json>) -> Vec<(String, Json)> {
    let mut out = group.to_vec();
    pyjson::value::insert(&mut out, "hooks", Json::Array(hooks));
    out
}

/// Whether two possibly-absent values are equal under Python's `==` (equal if both are absent; Python's `None ==
/// None`).
fn same(a: Option<&Json>, b: Option<&Json>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.py_eq(b),
        _ => false,
    }
}

/// Merge the hook wiring item by item. Only the harness's items are replaced, and the items added by the derived
/// repository are kept. Within a block of the same matcher, the harness's items are placed first. A block whose matcher
/// differs from the derived repository's blocks is appended after them, so the harness's block is not always the first
/// one; a reader of the wiring (doctor's C04) must find the block by its hook, not by its position.
fn merge_hooks(local: &Json, template: &Json) -> Json {
    let none = Vec::new();
    let local = local.as_object().unwrap_or(&none);
    let template = template.as_object().unwrap_or(&none);
    let mut events: Vec<&str> = local.iter().map(|(event, _)| event.as_str()).collect();
    for (event, _) in template {
        if !events.contains(&event.as_str()) {
            events.push(event);
        }
    }
    let mut out = Vec::new();
    for event in events {
        let mut groups: Vec<Vec<(String, Json)>> = Vec::new();
        for group in items(pyjson::value::lookup(local, event)) {
            let Some(pairs) = group.as_object() else { continue };
            let kept: Vec<Json> = items(group.lookup("hooks"))
                .iter()
                .filter(|entry| !is_harness_entry(entry))
                .cloned()
                .collect();
            if !kept.is_empty() {
                groups.push(with_hooks(pairs, kept));
            }
        }
        for group in items(pyjson::value::lookup(template, event)) {
            let Some(pairs) = group.as_object() else { continue };
            let harness: Vec<Json> = items(group.lookup("hooks"))
                .iter()
                .filter(|entry| is_harness_entry(entry))
                .cloned()
                .collect();
            if harness.is_empty() {
                continue;
            }
            let matcher = group.lookup("matcher");
            match groups
                .iter_mut()
                .find(|found| same(pyjson::value::lookup(found, "matcher"), matcher))
            {
                None => groups.push(with_hooks(pairs, harness)),
                Some(found) => {
                    let mut hooks = harness;
                    hooks.extend(items(pyjson::value::lookup(found, "hooks")).iter().cloned());
                    pyjson::value::insert(found, "hooks", Json::Array(hooks));
                }
            }
        }
        if !groups.is_empty() {
            out.push((
                event.to_string(),
                Json::Array(groups.into_iter().map(Json::Object).collect()),
            ));
        }
    }
    Json::Object(out)
}

/// The value after merging one key the harness holds. None means "do not write" (neither side has it).
///
/// hooks is merged per wiring item. For the others: if both are tables, only the items present in the list are
/// overwritten; if both are lists, the derived repository's items are kept in the current order and those in the list
/// but absent are appended; anything else takes the list's value. An item removed from the list
/// does not disappear (because which items were the harness's is not recorded). The exception is the previous-name
/// rules of permissions.allow, where those named by `retired()` are retired.
fn merge_key(key: &str, local: Option<&Json>, template: Option<&Json>) -> Option<Json> {
    if key == "hooks" {
        if local.is_none() && !template.is_some_and(Json::truthy) {
            return None;
        }
        let empty = Json::obj();
        let pick = |value: Option<&Json>| value.filter(|value| value.truthy()).cloned().unwrap_or(empty.clone());
        return Some(merge_hooks(&pick(local), &pick(template)));
    }
    let Some(template) = template else {
        return local.cloned();
    };
    match (local, template) {
        (Some(Json::Object(have)), Json::Object(want)) => {
            let mut out = have.clone();
            for (name, value) in want {
                pyjson::value::insert(&mut out, name, value.clone());
            }
            Some(Json::Object(out))
        }
        (Some(Json::Array(have)), Json::Array(want)) => {
            let mut out = have.clone();
            out.extend(
                want.iter()
                    .filter(|item| !have.iter().any(|known| known.py_eq(item)))
                    .cloned(),
            );
            let gone = retired(key, want);
            out.retain(|item| !gone.iter().any(|rule| item.py_eq(rule)));
            Some(Json::Array(out))
        }
        _ => Some(template.clone()),
    }
}

/// The items to retire by name from the list key `key` to merge.
///
/// A union never removes an item once delivered, so sync deletes the previous-name rules of permissions.allow
/// (`delivery::retired::RETIRED_ALLOW`). It deletes only the rules that the current wiring (`want`) no longer holds (deleting
/// while the wiring still holds them would make the next sync add them again and leave a difference forever). Other
/// rules the user added by hand are kept.
fn retired(key: &str, want: &[Json]) -> Vec<Json> {
    if key != ALLOW_KEY {
        return Vec::new();
    }
    delivery::retired::RETIRED_ALLOW
        .iter()
        .map(|rule| Json::Str((*rule).to_string()))
        .filter(|rule| !want.iter().any(|item| item.py_eq(rule)))
        .collect()
}

/// The value of a key of the form `a.b`. None if an intermediate is not a table or is absent. Also None when the value
/// is null.
pub fn get_path<'a>(data: &'a Json, key: &str) -> Option<&'a Json> {
    key.split('.').try_fold(data, |node, part| node.lookup(part))
}

/// Put a value at a key of the form `a.b`. If an intermediate is absent or not a table, create a table.
fn set_path(data: &mut Json, key: &str, value: Json) {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, heads) = parts.split_last().expect("the key is not empty");
    let mut node = data;
    for part in heads {
        let Json::Object(pairs) = node else { return };
        if !matches!(pairs.iter().find(|(name, _)| name == part), Some((_, Json::Object(_)))) {
            pyjson::value::insert(pairs, part, Json::obj());
        }
        node = pairs
            .iter_mut()
            .find(|(name, _)| name == part)
            .map(|(_, value)| value)
            .expect("just inserted");
    }
    if let Json::Object(pairs) = node {
        pyjson::value::insert(pairs, last, value);
    }
}

/// Read a JSON table. If it cannot be read, a reason for stopping.
fn read_json(text: Result<String, String>, rel: &str) -> Result<Json, String> {
    let data = text
        .and_then(|text| pyjson::load::loads(&text).map_err(|err| err.to_string()))
        .map_err(|why| {
            msg!(
                "sync.json_unreadable",
                "{rel} が JSON として読めない: {why}",
                rel = rel,
                why = why
            )
        })?;
    if data.as_object().is_none() {
        return Err(msg!(
            "sync.json_not_object",
            "{rel} の最上位が JSON のオブジェクトでない",
            rel = rel
        ));
    }
    Ok(data)
}

/// Read a file in the clone as UTF-8. If it cannot be read, a text in the form of a Python exception.
fn read_tree_text(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|err| crate::reasons::os_error(&err, path))?;
    String::from_utf8(bytes).map_err(|err| crate::reasons::utf8_error(err.as_bytes(), err.utf8_error()))
}

/// The post-merge content of each file to merge. Files that do not change are not included.
pub fn merged_settings(ledger: &Ledger, root: &Path) -> Result<Vec<Merged>, String> {
    let mut out = Vec::new();
    for item in &ledger.merge {
        let bundled = data::text(&item.from).map(str::to_string).ok_or_else(|| {
            crate::reasons::os_error(
                &std::io::Error::from(std::io::ErrorKind::NotFound),
                Path::new(&item.from),
            )
        });
        let want = read_json(bundled, &item.from)?;
        let target = root.join(&item.to);
        let missing = !target.exists() && fs::symlink_metadata(&target).is_err();
        let mut have = if missing {
            Json::obj()
        } else {
            read_json(read_tree_text(&target), &item.to)?
        };
        let mut keys = Vec::new();
        for key in &item.keys {
            let current = get_path(&have, key).cloned();
            let merged = merge_key(key, current.as_ref(), get_path(&want, key));
            if let Some(merged) = merged
                && !same(Some(&merged), current.as_ref())
            {
                set_path(&mut have, key, merged);
                keys.push(key.clone());
            }
        }
        if !keys.is_empty() {
            out.push(Merged {
                rel: item.to.clone(),
                data: have,
                keys,
                missing,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Json {
        pyjson::load::loads(text).unwrap()
    }

    /// Python's `json.dumps(value, ensure_ascii=False, indent=2)` (the form sync writes).
    fn dumps(value: &Json) -> String {
        pyjson::dump::dumps_with(value, Some(2), false)
    }

    // --- Decision table for the list keys of merge_key -------------------------------------------------------

    #[test]
    fn list_keys_are_unions() {
        // Keep the derived items in the current order and append the wiring's items that are absent. Items removed from
        // the wiring also remain.
        let got = merge_key(
            "permissions.allow",
            Some(&parse("[\"Bash(mine)\", \"Bash(old-a)\", \"Bash(old-b)\"]")),
            Some(&parse("[\"Bash(old-b)\", \"Bash(new)\"]")),
        );
        assert_eq!(
            got.map(|value| dumps(&value)),
            Some(dumps(&parse(
                "[\"Bash(mine)\", \"Bash(old-a)\", \"Bash(old-b)\", \"Bash(new)\"]"
            )))
        );
    }

    #[test]
    fn retired_allow_rules_are_withdrawn_by_name() {
        // Failing-example side: the previous-name rules (which the wiring no longer holds) are removed, the user's
        // rules stay in the current order, and the wiring's rules follow.
        let got = merge_key(
            "permissions.allow",
            Some(&parse(
                "[\"Bash(agents-harness sync:*)\", \"Bash(mine)\", \"Bash(agents-harness ts-syntax:*)\"]",
            )),
            Some(&parse("[\"Bash(harness sync:*)\"]")),
        );
        assert_eq!(
            got.map(|value| dumps(&value)),
            Some(dumps(&parse("[\"Bash(mine)\", \"Bash(harness sync:*)\"]")))
        );
        // Passing example: while the wiring still holds them, they are not removed (removing them would make the next
        // sync add them again and leave a difference).
        let kept = merge_key(
            "permissions.allow",
            Some(&parse("[\"Bash(agents-harness sync:*)\"]")),
            Some(&parse("[\"Bash(agents-harness sync:*)\"]")),
        );
        assert_eq!(kept, Some(parse("[\"Bash(agents-harness sync:*)\"]")));
        // Passing example: lists of other keys are not removed from.
        let other = merge_key(
            "permissions.deny",
            Some(&parse("[\"Bash(agents-harness sync:*)\"]")),
            Some(&parse("[\"Read(./.env)\"]")),
        );
        assert_eq!(
            other,
            Some(parse("[\"Bash(agents-harness sync:*)\", \"Read(./.env)\"]"))
        );
        // The list is the 11 of the wiring before v1.0.0 and the 12 of the previous bootstrap path, and is not built
        // from the list of subcommands of the current wiring (tmp-owners was not in the wiring before v1.0.0).
        assert_eq!(delivery::retired::RETIRED_ALLOW.len(), 23);
        assert!(!delivery::retired::RETIRED_ALLOW.contains(&"Bash(agents-harness tmp-owners:*)"));
        assert!(delivery::retired::RETIRED_ALLOW.contains(&"Bash(.agents/harness/bin/harness tmp-owners:*)"));
    }

    #[test]
    fn rules_at_the_previous_path_are_withdrawn() {
        // The rules that the wiring of v1.1.0 and v1.2.0 held with the previous bootstrap path are removed by
        // the sync of the version that dropped the forwarding sh (v1.3.0). The rules of the current path, the rules
        // called by name, and the user's rules stay.
        let got = merge_key(
            "permissions.allow",
            Some(&parse(
                "[\"Bash(harness sync:*)\", \"Bash(.agents/harness/bin/bootstrap sync:*)\", \
                 \"Bash(.agents/harness/bin/harness sync:*)\", \"Bash(.agents/harness/bin/harness tmp-owners:*)\", \
                 \"Bash(.agents/harness/bin/harness check:*)\"]",
            )),
            Some(&parse(
                "[\"Bash(harness sync:*)\", \"Bash(.agents/harness/bin/bootstrap sync:*)\"]",
            )),
        );
        // Passing-example side: a rule of the previous path that is not in the list (a check the user added by hand) is
        // kept, because it is not an exact match.
        assert_eq!(
            got.map(|value| dumps(&value)),
            Some(dumps(&parse(
                "[\"Bash(harness sync:*)\", \"Bash(.agents/harness/bin/bootstrap sync:*)\", \
                 \"Bash(.agents/harness/bin/harness check:*)\"]"
            )))
        );
    }

    #[test]
    fn harness_entries_are_those_pointing_at_the_bootstrap() {
        let entry = |command: &str| Json::Object(vec![("command".to_string(), Json::Str(command.to_string()))]);
        assert!(is_harness_entry(&entry(
            "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\" hook guard"
        )));
        // An item of the previous version's path is also a harness item.
        assert!(is_harness_entry(&entry(
            "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/harness\" hook guard"
        )));
        assert!(!is_harness_entry(&entry("echo mine")));
        // Other files in the same location are not harness items (judged by the whole path).
        assert!(!is_harness_entry(&entry(
            "\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/mine\" hook guard"
        )));
    }

    #[test]
    fn hooks_at_the_previous_path_are_replaced_not_doubled() {
        // An item of the previous version's path (delivered before the rename of the bootstrap) is replaced by an item
        // of the new path and does not remain twice. Items added by the derived repository remain. Without recognizing
        // the previous path, the item of the previous path would remain as a derived repository's item and the hook
        // would fire twice.
        let local = parse(
            "{\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [\
             {\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/harness\\\" hook guard\"}, \
             {\"command\": \"echo mine\"}]}], \
             \"Stop\": [{\"hooks\": [{\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/harness\\\" hook session-stop\"}]}]}",
        );
        let template = parse(
            "{\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [\
             {\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook guard\"}]}], \
             \"Stop\": [{\"hooks\": [{\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook session-stop\"}]}]}",
        );
        let got = dumps(&merge_key("hooks", Some(&local), Some(&template)).unwrap());
        let want = parse(
            "{\"PreToolUse\": [{\"matcher\": \"Bash\", \"hooks\": [\
             {\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook guard\"}, \
             {\"command\": \"echo mine\"}]}], \
             \"Stop\": [{\"hooks\": [{\"command\": \"\\\"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap\\\" hook session-stop\"}]}]}",
        );
        assert_eq!(got, dumps(&want));
        assert!(
            !got.contains("bin/harness"),
            "an entry of the previous path remains: {got}"
        );
    }

    // --- Checks of the merge of tables, hooks and paths ------------------------------------------------

    #[test]
    fn tables_keep_local_order_and_take_template_values() {
        let got = merge_key(
            "env",
            Some(&parse("{\"B\": \"1\", \"A\": \"x\"}")),
            Some(&parse("{\"A\": \"2\", \"C\": \"3\"}")),
        )
        .unwrap();
        assert_eq!(dumps(&got), "{\n  \"B\": \"1\",\n  \"A\": \"2\",\n  \"C\": \"3\"\n}");
        // If neither has it, do not write. If it is not in the list, keep the local one. If the types differ, take the
        // list's value.
        assert!(merge_key("env", None, None).is_none());
        assert_eq!(merge_key("env", Some(&parse("1")), None), Some(parse("1")));
        assert_eq!(
            merge_key("env", Some(&parse("[1]")), Some(&parse("{}"))),
            Some(parse("{}"))
        );
    }

    #[test]
    fn hooks_replace_only_harness_entries() {
        let entry = ".agents/harness/bin/bootstrap";
        let local = parse(&format!(
            "{{\"Stop\": [{{\"hooks\": [{{\"command\": \"mine\"}}]}}], \"PreToolUse\": [{{\"matcher\": \"Bash\", \
             \"hooks\": [{{\"command\": \"{entry} hook stale\"}}, {{\"command\": \"echo\"}}]}}]}}"
        ));
        let template = parse(&format!(
            "{{\"PreToolUse\": [{{\"matcher\": \"Bash\", \"hooks\": [{{\"command\": \"{entry} hook guard\"}}]}}], \
             \"SessionStart\": [{{\"hooks\": [{{\"command\": \"{entry} hook session-start\"}}, {{\"command\": \"x\"}}]}}]}}"
        ));
        let got = merge_key("hooks", Some(&local), Some(&template)).unwrap();
        let want = parse(&format!(
            "{{\"Stop\": [{{\"hooks\": [{{\"command\": \"mine\"}}]}}], \"PreToolUse\": [{{\"matcher\": \"Bash\", \
             \"hooks\": [{{\"command\": \"{entry} hook guard\"}}, {{\"command\": \"echo\"}}]}}], \
             \"SessionStart\": [{{\"hooks\": [{{\"command\": \"{entry} hook session-start\"}}]}}]}}"
        ));
        assert_eq!(dumps(&got), dumps(&want));
        // If it is not local and the list is empty, do not write.
        assert!(merge_key("hooks", None, Some(&parse("{}"))).is_none());
    }

    // A block of its own (a different matcher) that the template adds is added to a clone that does not have it, and a second merge does not
    // add it again. The blocks for `compact` and `clear` are such blocks: they run `session-start` alone.
    #[test]
    fn a_block_with_another_matcher_is_added_once() {
        let entry = ".agents/harness/bin/bootstrap";
        let local = parse(&format!(
            "{{\"SessionStart\": [{{\"matcher\": \"startup|resume\", \"hooks\": [{{\"command\": \"{entry} hook session-start\"}}, \
             {{\"command\": \"{entry} hook session-start-tools\"}}]}}]}}"
        ));
        let template = parse(&format!(
            "{{\"SessionStart\": [{{\"matcher\": \"startup|resume\", \"hooks\": [{{\"command\": \"{entry} hook session-start\"}}, \
             {{\"command\": \"{entry} hook session-start-tools\"}}]}}, \
             {{\"matcher\": \"compact\", \"hooks\": [{{\"command\": \"{entry} hook session-start\"}}]}}, \
             {{\"matcher\": \"clear\", \"hooks\": [{{\"command\": \"{entry} hook session-start\"}}]}}]}}"
        ));
        let once = merge_key("hooks", Some(&local), Some(&template)).unwrap();
        assert_eq!(dumps(&once), dumps(&template));
        let twice = merge_key("hooks", Some(&once), Some(&template)).unwrap();
        assert_eq!(dumps(&twice), dumps(&template));
    }

    // An event the clone does not have at all is added with the delivered wiring, once. `StopFailure` is such an event: a clone that was installed before it was wired has only `Stop`.
    #[test]
    fn an_event_the_clone_does_not_have_is_added_from_the_delivered_wiring() {
        let delivered = parse(include_str!(
            "../../../../../src/agents_harness/wiring/claude-settings.json"
        ));
        let template = get_path(&delivered, "hooks").unwrap();
        let failure = dumps(get_path(&delivered, "hooks.StopFailure").unwrap());
        assert!(failure.contains("hook message-wait"), "{failure}");
        let local =
            parse("{\"Stop\": [{\"hooks\": [{\"command\": \".agents/harness/bin/bootstrap hook session-stop\"}]}]}");
        assert!(get_path(&local, "StopFailure").is_none());
        let once = merge_key("hooks", Some(&local), Some(template)).unwrap();
        let twice = merge_key("hooks", Some(&once), Some(template)).unwrap();
        for merged in [once, twice] {
            assert_eq!(dumps(get_path(&merged, "StopFailure").unwrap()), failure);
        }
    }

    #[test]
    fn paths_dig_and_build_tables() {
        let mut data = parse("{\"permissions\": {\"ask\": [1]}, \"x\": 1}");
        assert_eq!(get_path(&data, "permissions.ask"), Some(&parse("[1]")));
        assert!(get_path(&data, "x.y").is_none());
        set_path(&mut data, "permissions.deny", parse("[2]"));
        set_path(&mut data, "x.y", parse("3"));
        assert_eq!(
            dumps(&data),
            dumps(&parse(
                "{\"permissions\": {\"ask\": [1], \"deny\": [2]}, \"x\": {\"y\": 3}}"
            ))
        );
        assert!(
            get_path(&parse("{\"a\": null}"), "a").is_none(),
            "null is read as absent"
        );
    }
}
