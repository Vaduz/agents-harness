//! The decision table of the merge on the bundled settings seeds of both languages. The template of the next version is
//! the seed with every comment line changed. Passing rows and stopping rows stand in pairs (→
//! src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

use super::lines::{Item, Slot, items};
use super::merge;
use crate::agents::template::merge3::merge_bytes;
use crate::configure::keys;
use crate::configure::plan::{Plan, plan};

const SEEDS: &[(&str, &str, &str)] = &[
    (
        "ja",
        include_str!("../../../../../../src/agents_harness/template/.config/agent-harness.toml.seed"),
        include_str!("../../../../../../src/agents_harness/template/.config/agent-harness-cases.toml.seed"),
    ),
    (
        "en",
        include_str!("../../../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed"),
        include_str!("../../../../../../src/agents_harness/locales/en/template/.config/agent-harness-cases.toml.seed"),
    ),
];

/// `text` with `from` replaced by `to`, once. A row whose line is not there fails.
fn sub(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from:?}");
    text.replacen(from, to, 1)
}

/// `text` with every comment line changed, and no heading or key.
fn reworded(text: &str) -> String {
    items(text)
        .unwrap()
        .iter()
        .map(|item| match item.slot {
            None if item.text.starts_with('#') => format!("{} (new)\n", item.text.trim_end()),
            _ => item.text.to_string(),
        })
        .collect()
}

/// The merged text, or None.
fn merged(ours: &str, base: &str, theirs: &str) -> Option<String> {
    merge(ours.as_bytes(), base.as_bytes(), theirs.as_bytes()).map(|out| String::from_utf8(out).unwrap())
}

/// The number of conflicts `git merge-file` leaves.
fn git_conflicts(ours: &str, base: &str, theirs: &str) -> i32 {
    merge_bytes(ours.as_bytes(), base.as_bytes(), theirs.as_bytes(), ["o", "b", "t"]).0
}

fn values(text: &str) -> toml::Table {
    text.parse().unwrap()
}

const STEPS: &str = "steps = [{ id = \"lint\", cmd = \"true\" }]\n";

/// A repository that wrote `[git.pre_commit] steps`.
fn wrote_steps(base: &str) -> String {
    let headed = sub(base, "# [git.pre_commit]\n", "[git.pre_commit]\n");
    sub(&headed, "# steps = []\n", STEPS)
}

/// A repository that wrote five keys in five tables.
fn wrote_five(base: &str) -> String {
    let mut text = wrote_steps(base);
    for (from, to) in [
        ("# [session]\n", "[session]\n"),
        ("# rename = true\n", "rename = false\n"),
        ("# [tasks]\n", "[tasks]\n"),
        ("# flow = \"pr\"\n", "flow = \"push\"\n"),
        ("# worker_reply = \"\"\n", "worker_reply = \"ja\"\n"),
        ("\"SKILL.md\" = \"", "\"SKILL.md\" = \"own: "),
    ] {
        text = sub(&text, from, to);
    }
    text
}

/// A repository that wrote a value below the commented default of its key, in `[git]`.
fn wrote_below_the_default(base: &str) -> String {
    let headed = sub(base, "# [git]\n", "[git]\n");
    sub(
        &headed,
        "# forbid_add_all = true\n",
        "# forbid_add_all = true\nforbid_add_all = false\n",
    )
}

/// A repository that took the commented line of a key out and wrote the key under another table. The key stands between
/// two keys, so no comment is next to the line it left (a line next to a changed comment that is taken out stops the
/// merge).
fn moved_to_github(base: &str) -> String {
    let taken = sub(base, "# worker_odd_effort = \"\"\n", "");
    sub(&taken, "# [github]\n", "[github]\nworker_odd_effort = \"own\"\n")
}

// The three rows of the Issue: what git leaves as conflicts merges, and the written values are the same afterwards.
#[test]
fn written_keys_merge_with_changed_comments() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        assert_eq!(merged(base, base, &theirs).as_deref(), Some(theirs.as_str()), "{lang}");
        for (ours, conflicts) in [(wrote_steps(base), 2), (wrote_five(base), 5)] {
            assert_eq!(git_conflicts(&ours, base, &theirs), conflicts, "{lang}");
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
            assert_eq!(values(&out), values(&ours), "{lang}");
            assert_eq!(out.lines().count(), theirs.lines().count(), "{lang}");
        }
    }
}

#[test]
fn own_lines_and_other_forms_are_kept() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        let five = wrote_five(base);
        let own = sub(
            &five,
            "flow = \"push\"\n",
            "# we push directly\nflow = \"push\"\nmine = 1\n",
        ) + "\n[ourown]\nkey = \"v\"\n";
        let out = merged(&own, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
        assert!(
            out.contains("# we push directly\nflow = \"push\"\nmine = 1\n"),
            "{lang}"
        );
        assert!(out.ends_with("\n[ourown]\nkey = \"v\"\n"), "{lang}");
        assert_eq!(values(&out), values(&own), "{lang}");
        let several = sub(
            &wrote_steps(base),
            STEPS,
            "steps = [\n  # why\n  { id = \"lint\", cmd = \"true\" },\n]\n",
        );
        let kept_default = wrote_below_the_default(base);
        let inline = sub(base, "# [guard]\n", "session = { rename = false }\n# [guard]\n");
        let dotted = sub(base, "# [guard]\n", "session.rename = false\n# [guard]\n");
        // A key written under another table, where the template did not change its line.
        let moved = moved_to_github(base);
        let tables = format!("{base}\n[[git.pre_commit.steps]]\nid = \"lint\"\ncmd = \"true\"\n");
        for ours in [several, kept_default, inline, dotted, moved, tables] {
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged:\n{ours}"));
            assert_eq!(values(&out), values(&ours), "{lang}");
        }
    }
}

#[test]
fn the_changes_of_the_template_arrive() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        let five = wrote_five(base);
        // A default of a key the repository did not write.
        let changed = sub(&theirs, "# web_port = 7681\n", "# web_port = 7000\n");
        assert!(
            merged(&five, base, &changed).unwrap().contains("# web_port = 7000\n"),
            "{lang}"
        );
        // A new key in a table the repository wrote appears as a comment line in it.
        let added = sub(&theirs, "# flow = \"pr\"\n", "# flow = \"pr\"\n# new_key = 1\n");
        let out = merged(&five, base, &added).unwrap();
        assert!(out.contains("flow = \"push\"\n# new_key = 1\n"), "{lang}");
    }
}

/// Each row stops: it returns None, and the caller keeps the conflict of git.
fn stops(lang: &str, rows: &[(&str, String, String)], base: &str) {
    for (name, ours, theirs) in rows {
        assert_eq!(merged(ours, base, theirs), None, "{lang}: {name}");
    }
}

#[test]
fn a_changed_default_or_name_of_a_written_key_stops() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        let steps = wrote_steps(base);
        let new_default = sub(&theirs, "# steps = []\n", "# steps = [\"x\"]\n");
        let several = sub(&steps, STEPS, "steps = [\n  { id = \"lint\", cmd = \"true\" },\n]\n");
        let kept_default = wrote_below_the_default(base);
        let inline = sub(base, "# [guard]\n", "session = { rename = false }\n# [guard]\n");
        let moved = moved_to_github(base);
        let rows = [
            ("default changed", steps.clone(), new_default.clone()),
            ("default changed, value over several lines", several, new_default),
            (
                "default changed, written below the kept default",
                kept_default,
                sub(&theirs, "# forbid_add_all = true\n", "# forbid_add_all = false\n"),
            ),
            (
                "default changed, written as an inline table",
                inline,
                sub(&theirs, "# rename = true\n", "# rename = false\n"),
            ),
            (
                "default changed, written under another table",
                moved,
                sub(&theirs, "# worker_odd_effort = \"\"\n", "# worker_odd_effort = \"x\"\n"),
            ),
            ("renamed", steps, sub(&theirs, "# steps = []\n", "# checks = []\n")),
        ];
        stops(lang, &rows, base);
    }
}

#[test]
fn changes_of_both_to_the_same_place_stop() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        // Two comment lines that follow each other in one block.
        let found = items(base).unwrap();
        let pair = found
            .windows(2)
            .filter(|pair| {
                pair.iter()
                    .all(|item| item.slot.is_none() && item.text.starts_with("# "))
            })
            .nth(3)
            .unwrap();
        let (first, second) = (pair[0].text, pair[1].text);
        let both = format!("{first}{second}");
        let edited = format!("{} ours\n", second.trim_end());
        let reason = |text: &str, value: &str| {
            let at = text.find("\"SKILL.md\" = ").unwrap();
            let end = at + text[at..].find('\n').unwrap();
            format!("{}\"SKILL.md\" = \"{value}\"{}", &text[..at], &text[end..])
        };
        let rows = [
            (
                "own comment inside a changed comment block",
                sub(base, &both, &format!("{first}# mine\n{second}")),
                theirs.clone(),
            ),
            ("comment edited by both", sub(base, second, &edited), theirs.clone()),
            (
                "comment removed by the repository and changed by the template",
                sub(base, &both, second),
                theirs.clone(),
            ),
            (
                "own line and new key between two keys",
                // Two keys of the seeds with no comment between them.
                sub(
                    base,
                    "# codex_organizer_flags = \"\"\n",
                    "# codex_organizer_flags = \"\"\n# mine\n",
                ),
                sub(
                    &theirs,
                    "# codex_organizer_flags = \"\"\n",
                    "# codex_organizer_flags = \"\"\n# new_key = 1\n",
                ),
            ),
            (
                "active line changed by both",
                reason(base, "ours"),
                reason(&theirs, "theirs"),
            ),
        ];
        stops(lang, &rows, base);
        // Passing pair: a removed comment stays removed when the template did not change that block.
        let kept = sub(base, "# web_port = 7681\n", "# web_port = 7000\n");
        let out = merged(&sub(base, &both, second), base, &kept).unwrap_or_else(|| panic!("{lang}: not merged"));
        assert!(!out.contains(first), "{lang}");
    }
}

#[test]
fn a_file_that_cannot_be_told_apart_stops() {
    for (lang, base, _) in SEEDS {
        let theirs = reworded(base);
        let reordered = sub(base, "# forbid_add_all = true\n", "");
        let reordered = sub(
            &reordered,
            "# require_commit_pathspec = true\n",
            "# require_commit_pathspec = true\n# forbid_add_all = true\n",
        );
        let rows = [
            ("keys reordered", reordered, theirs.clone()),
            (
                "a key twice, neither as in the base",
                sub(base, "# steps = []\n", "# steps = [1]\n# steps = [2]\n"),
                theirs.clone(),
            ),
            ("a line that is no key", format!("{base}just words\n"), theirs.clone()),
            (
                "a heading that stayed commented over a written key of another table",
                sub(base, "# rename = true\n", "rename = false\n"),
                sub(&theirs, "# [session]\n", "[session]\n"),
            ),
        ];
        stops(lang, &rows, base);
        // Not UTF-8.
        assert_eq!(merge(b"\xff\n", base.as_bytes(), theirs.as_bytes()), None, "{lang}");
    }
}

// What a repository has that merged once and whose base is found again as the version before: its comments are the
// ones of the version it merged. Only a text the template changed twice stops.
#[test]
fn an_older_base_merges_what_the_template_changed_once() {
    for (lang, base, _) in SEEDS {
        let second = reworded(base);
        let once = wrote_five(&second);
        // The template did not change the text again, then it changed one default.
        let third = sub(&second, "# web_port = 7681\n", "# web_port = 7000\n");
        for theirs in [&second, &third] {
            let out = merged(&once, base, theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
            assert_eq!(values(&out), values(&once), "{lang}");
        }
        // Own lines at the edge of the new text are kept.
        let noted = sub(&once, "flow = \"push\"\n", "# we push directly\nflow = \"push\"\n");
        assert!(
            merged(&noted, base, &third).unwrap().contains("# we push directly\n"),
            "{lang}"
        );
        // Stopping pair: the template changes the same comments a second time.
        let twice = reworded(&second);
        stops(lang, &[("comments changed twice", once, twice)], base);
    }
}

// The cases file has no headings or keys in its seed: the rows a repository adds are its own lines.
#[test]
fn rows_of_the_cases_file_are_kept() {
    for (lang, _, base) in SEEDS {
        let theirs = reworded(base);
        let rows = "\n[[config]]\nexpect = \"ask\"\ncommand = \"x\"\n";
        let ours = format!("{base}{rows}");
        assert_eq!(git_conflicts(&ours, base, &theirs), 1, "{lang}");
        assert_eq!(merged(&ours, base, &theirs), Some(format!("{theirs}{rows}")), "{lang}");
        // Stopping pair: rows written between two comment lines that the template changed.
        let head: usize = base.split_inclusive('\n').take(3).map(str::len).sum();
        let inside = format!("{}{rows}{}", &base[..head], &base[head..]);
        stops(lang, &[("rows inside a changed comment block", inside, theirs)], base);
    }
}

// A new key of the template is a comment line, so the values do not show where it ended up.
#[test]
fn a_new_key_of_the_template_stays_in_its_table() {
    let base = "# [a]\n# k = 1\n\n# about b\n# [b]\n# j = 1\n";
    let ours = "# [a]\n# k = 1\n\n[own]\nx = 1\n\n# about b\n# [b]\n# j = 1\n";
    let reworded = "# [a]\n# k = 1\n\n# about b, reworded\n# [b]\n# j = 1\n";
    let added = "# [a]\n# k = 1\n# new = 1\n\n# about b, reworded\n# [b]\n# j = 1\n";
    // Passing example: without a new key, the own table stays where it is.
    assert!(merged(ours, base, reworded).is_some_and(|out| out.contains("[own]\nx = 1\n")));
    // Failing example: the new key of [a] would stand under the own table.
    assert_eq!(merged(ours, base, added), None);
}

// A table whose keys the repository names has a heading in the seed and no key lines.
#[test]
fn a_renamed_table_with_a_written_key_stops() {
    let base = "# about t\n# [t]\n\n# [b]\n# j = 1\n";
    let ours = format!("{base}\n[t]\nx = 1\n");
    // Passing example: only the comment changed.
    assert!(merged(&ours, base, "# about t, reworded\n# [t]\n\n# [b]\n# j = 1\n").is_some());
    // Failing examples: the table is renamed, and it is gone.
    for theirs in [
        "# about t, reworded\n# [t2]\n\n# [b]\n# j = 1\n",
        "# about t, reworded\n\n# [b]\n# j = 1\n",
    ] {
        assert_eq!(merged(&ours, base, theirs), None);
    }
}

/// The line of `text` that starts with `head`, with its newline.
fn row<'a>(text: &'a str, head: &str) -> &'a str {
    text.split_inclusive('\n')
        .find(|line| line.starts_with(head))
        .unwrap_or_else(|| panic!("{head:?}"))
}

/// `text` with the last line above the line `below` changed.
fn reworded_above(text: &str, below: &str) -> String {
    let at = text.find(below).unwrap_or_else(|| panic!("{below:?}"));
    let start = text[..at - 1].rfind('\n').map_or(0, |end| end + 1);
    format!("{}# reworded\n{}", &text[..start], &text[at..])
}

// The base of a repository that merged once, without the object of that version, is the version before: the lines the
// template added in between are not in the base, and may not stand twice in the result.
#[test]
fn lines_the_template_added_before_are_not_doubled() {
    for (lang, base, _) in SEEDS {
        let pushed = row(base, "# push_check = ");
        let second = sub(base, pushed, &format!("{pushed}# About the new key.\n# new_key = 1\n"));
        let ours = sub(&second, "# [github]\n", "[github]\n");
        let third = reworded_above(&second, "# [github]\n");
        let changed = sub(&third, "# new_key = 1\n", "# new_key = 2\n");
        // A new table at the end of the file, whose lines the template changes afterwards.
        let tailed = format!("{base}\n# About the new table.\n# [newtable]\n# on = true\n");
        let written = sub(&tailed, "# worker_reply = \"\"\n", "worker_reply = \"ja\"\n");
        let rows = [
            ("a comment reworded", ours.clone(), third),
            ("the added default changed too", ours.clone(), changed),
            (
                "the table at the end reworded",
                written.clone(),
                sub(&tailed, "# About the new table.\n", "# About that table.\n"),
            ),
            (
                "the default of the table at the end changed",
                written.clone(),
                sub(&tailed, "# on = true\n", "# on = false\n"),
            ),
        ];
        stops(lang, &rows, base);
        // Passing pairs: the template did not change that text again.
        let elsewhere = |text: &str| sub(text, "# web_port = 7681\n", "# web_port = 7000\n");
        for (ours, theirs) in [(ours, elsewhere(&second)), (written, elsewhere(&tailed))] {
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
            let added = |text: &str| text.matches("# About the new ").count();
            assert_eq!(added(&out), 1, "{lang}");
        }
    }
}

// At the end of the file the lines of the template come first, and a new table there would take the keys that the
// repository wrote below the last line.
#[test]
fn a_key_of_the_repository_stays_in_its_table() {
    for (lang, base, _) in SEEDS {
        let last = row(base, "# message = ");
        assert!(base.ends_with(last), "{lang}");
        let section = format!("{base}\n# [newsection]\n# on = true\n");
        let note = format!("{base}# one more line\n");
        for written in ["message = \"ja\"\n", "mine = 1\n"] {
            let ours = format!("{base}{written}");
            // Passing example: the template adds a comment, and the key stays in [language].
            let out = merged(&ours, base, &note).unwrap_or_else(|| panic!("{lang}: not merged"));
            assert_eq!(values(&out), values(&ours), "{lang}");
            // Failing example: the key would stand under the new table.
            stops(lang, &[("a new table at the end", ours, section.clone())], base);
        }
    }
}

// With an older base, a key that the template added since is not in the base, and its rename shows only as a key that
// neither the base nor the new template has, beside a key added to the same table.
#[test]
fn a_written_key_that_the_template_added_and_renamed_stops() {
    let base = "# [a]\n# k = 1\n\n# about b\n# [b]\n# j = 1\n";
    let ours = "[a]\n# k = 1\n# about new\nnew = 5\n\n# about b\n# [b]\n# j = 1\n";
    let renamed = "# [a]\n# k = 1\n# about renamed\n# renamed = 1\n\n# about b\n# [b]\n# j = 1\n";
    let elsewhere = "# [a]\n# k = 1\n\n# about b\n# [b]\n# j = 1\n# other = 1\n";
    // Passing examples: the added key is in another table, and the repository's key is in a table of its own.
    assert!(merged(ours, base, elsewhere).is_some());
    let own = format!("{base}\n[own]\nnew = 5\n");
    assert!(merged(&own, base, &renamed.replace("# about b\n", "# about b, reworded\n")).is_some());
    // Failing example: the written key was renamed.
    assert_eq!(merged(ours, base, renamed), None);
}

// In a table where the repository chooses the keys, a key that only the repository has is not an old name.
#[test]
fn an_own_row_beside_a_new_row_of_the_template_is_merged() {
    for (lang, base, _) in SEEDS {
        let first = row(base, "\"package.json\" = ");
        let written = sub(base, "# steps = []\n", "steps = []\n");
        let ours = sub(&written, first, &format!("\"my/own.md\" = \"own reason\"\n{first}"));
        let last = row(base, "\".github/README.md\" = ");
        let added = sub(base, last, &format!("{last}\"docs/new.md\" = \"new reason\"\n"));
        let out = merged(&ours, base, &reworded(&added)).unwrap_or_else(|| panic!("{lang}: not merged"));
        assert!(
            out.contains("\"my/own.md\"") && out.contains("\"docs/new.md\""),
            "{lang}"
        );
        // Failing pair: the added line is a key with a default, and the repository wrote a key of an older name there.
        let pushed = row(base, "# push_check = ");
        let second = sub(base, pushed, &format!("{pushed}# new_key = 1\n"));
        let ours = sub(
            &sub(&second, "# [tasks]\n", "[tasks]\n"),
            "# new_key = 1\n",
            "new_key = 5\n",
        );
        let third = sub(&second, "# new_key = 1\n", "# renamed_key = 1\n");
        stops(lang, &[("a renamed key with a default", ours, third)], base);
    }
}

/// `text` after `harness config set <spec> <value>`, or None where that writes nothing.
fn try_set(text: &str, spec: &str, value: &str) -> Option<String> {
    let key = keys::resolve(spec).unwrap();
    let value = values(&format!("x = {value}")).remove("x").unwrap();
    match plan(text, &key, &value, false) {
        Ok(Plan::Changed { text, .. }) => Some(text),
        _ => None,
    }
}

/// `text` after a `config set` that writes.
fn set(text: &str, spec: &str, value: &str) -> String {
    try_set(text, spec, value).unwrap_or_else(|| panic!("{spec} = {value}"))
}

/// The seed as a template before it explained each key: no comment between a commented key and the line below it.
fn keys_next_to_each_other(seed: &str) -> String {
    let mut after_key = false;
    items(seed)
        .unwrap()
        .iter()
        .filter(|item| {
            let note = item.slot.is_none() && item.commented();
            if !note {
                after_key = matches!(item.slot, Some(Slot::Key(_))) && item.commented();
            }
            !(note && after_key)
        })
        .map(|item| item.text)
        .collect()
}

/// `text` with `line` added below every commented key.
fn added_below_the_keys(text: &str, line: &str) -> String {
    items(text)
        .unwrap()
        .iter()
        .map(|item| match item.slot {
            Some(Slot::Key(_)) if item.commented() => format!("{}{line}", item.text),
            _ => item.text.to_string(),
        })
        .collect()
}

/// The next template: every comment changed, and a comment line added below every commented key.
fn annotated(base: &str) -> String {
    added_below_the_keys(&reworded(base), "# added\n")
}

/// Keys whose commented line has the line of another key directly below it in `keys_next_to_each_other`, and values.
const ADJACENT: &[(&str, &str)] = &[
    ("tasks.flow", "\"push\""),
    ("tasks.merge_method", "\"rebase\""),
    ("git.forbid_add_all", "false"),
    ("git.require_commit_pathspec", "false"),
    ("git.forbid_force_push", "false"),
    ("git.forbid_no_verify", "false"),
    ("git.forbid_delete_push", "false"),
    ("guard.db_paths", "[\"a.db\"]"),
    ("guard.db_owner_hint", "\"ask\""),
    ("session.rename_once", "false"),
    ("advisory.format.command", "[\"fmt\"]"),
];

// What `config set` wrote below a commented key, where the template added a comment line: the written lines stay below
// the line above them, and the comment stays above the next key.
#[test]
fn written_settings_stay_above_an_added_comment() {
    for (lang, seed, _) in SEEDS {
        let base = &keys_next_to_each_other(seed);
        let theirs = added_below_the_keys(base, "# added\n");
        let ours = set(base, "tasks.flow", "\"push\"");
        assert_eq!(git_conflicts(&ours, base, &theirs), 1, "{lang}");
        let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
        let (flow, method) = (row(base, "# flow = "), row(base, "# merge_method = "));
        let wanted = format!("{flow}[tasks]\nflow = \"push\"\n# added\n{method}");
        assert!(out.contains(&wanted), "{lang}");
        // A second key of the table is written after the first, not below its own commented line. In either order, both
        // stand above the added comment. The rule applies in that place, and the comment the template added above the
        // line after it arrives by the rule for a text only the template changed.
        let both = set(&ours, "tasks.merge_method", "\"rebase\"");
        let out = merged(&both, base, &theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
        let next = row(base, "# push_check = ");
        let written = "[tasks]\nflow = \"push\"\nmerge_method = \"rebase\"\n";
        assert!(
            out.contains(&format!("{flow}{written}# added\n{method}# added\n{next}")),
            "{lang}"
        );
        for keys in [[0, 1], [1, 0]] {
            let ours = keys
                .iter()
                .fold(base.clone(), |text, at| set(&text, ADJACENT[*at].0, ADJACENT[*at].1));
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: {keys:?}"));
            assert_eq!(values(&out), values(&ours), "{lang}");
            assert_eq!(out.lines().count(), theirs.lines().count() + 3, "{lang}");
        }
    }
}

// Every key that has a commented line in the seed, one at a time, then several keys together in both orders.
#[test]
fn every_written_key_merges_with_comments_added_below_the_keys() {
    for (lang, seed, _) in SEEDS {
        let base = &keys_next_to_each_other(seed);
        let theirs = annotated(base);
        let commented: Vec<Vec<String>> = items(base)
            .unwrap()
            .into_iter()
            .filter(Item::commented)
            .filter_map(|item| match item.slot {
                Some(Slot::Key(path)) => Some(path),
                _ => None,
            })
            .collect();
        let written: Vec<String> = keys::all()
            .iter()
            .map(keys::Key::spec)
            .filter(|spec| commented.iter().any(|path| path.join(".") == *spec))
            .collect();
        assert!(written.len() > 150, "{lang}: {}", written.len());
        for spec in &written {
            let ours = ["\"zz\"", "false", "true", "7", "9", "1", "2", "3", "[\"zz\"]"]
                .iter()
                .find_map(|value| try_set(base, spec, value))
                .unwrap_or_else(|| panic!("{lang}: {spec} is not written"));
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: {spec}"));
            assert_eq!(values(&out), values(&ours), "{lang}: {spec}");
        }
        let mut several: Vec<(&str, &str)> = ADJACENT.to_vec();
        for _ in 0..2 {
            let ours = several
                .iter()
                .fold(base.clone(), |text, (spec, value)| set(&text, spec, value));
            let out = merged(&ours, base, &theirs).unwrap_or_else(|| panic!("{lang}: several keys"));
            assert_eq!(values(&out), values(&ours), "{lang}");
            several.reverse();
        }
    }
}

#[test]
fn other_lines_between_the_written_settings_and_the_added_comment_stop() {
    for (lang, seed, _) in SEEDS {
        let base = &keys_next_to_each_other(seed);
        let theirs = added_below_the_keys(base, "# added\n");
        let ours = set(base, "tasks.flow", "\"push\"");
        let written = "flow = \"push\"\n";
        let after = |line: &str| sub(&ours, written, &format!("{written}{line}"));
        let flow = row(base, "# flow = ");
        let of_the_template = |line: &str| sub(&theirs, &format!("{flow}# added\n"), &format!("{flow}{line}"));
        // Passing pair.
        assert!(merged(&ours, base, &theirs).is_some(), "{lang}");
        let rows = [
            (
                "own comment above the heading",
                sub(&ours, "[tasks]\n", "# mine\n[tasks]\n"),
                theirs.clone(),
            ),
            ("own comment below the key", after("# mine\n"), theirs.clone()),
            ("blank line", after("\n"), theirs.clone()),
            ("own key", after("mine = 1\n"), theirs.clone()),
            (
                "a key of another table",
                after("forbid_add_all = false\n"),
                theirs.clone(),
            ),
            (
                "a new key of the template",
                ours.clone(),
                of_the_template("# added\n# new_key = 1\n"),
            ),
            (
                "the default of the written key changed",
                ours.clone(),
                sub(&theirs, flow, "# flow = \"push\"\n"),
            ),
            (
                "the written key renamed",
                ours.clone(),
                sub(&theirs, flow, "# workflow = \"pr\"\n"),
            ),
        ];
        stops(lang, &rows, base);
    }
}

// A heading added in that place gives the key lines below it another table, so they are no longer points the texts are
// cut at, and the place has lines in the base: the rules for such a text apply, as before.
#[test]
fn a_heading_added_below_the_written_settings_keeps_them_in_their_table() {
    for (lang, seed, _) in SEEDS {
        let base = &keys_next_to_each_other(seed);
        let theirs = added_below_the_keys(base, "# added\n");
        let ours = set(base, "tasks.flow", "\"push\"");
        let (flow, method) = (row(base, "# flow = "), row(base, "# merge_method = "));
        let own = sub(&ours, "flow = \"push\"\n", "flow = \"push\"\n[own]\n");
        let new = sub(
            &theirs,
            &format!("{flow}# added\n"),
            &format!("{flow}# added\n# [newtable]\n"),
        );
        // A heading of another table of the template among the lines of the repository.
        let launch = "[launch]\nmin_workers = 3\n";
        let alone = sub(base, flow, &format!("{flow}{launch}"));
        let after = sub(&ours, "flow = \"push\"\n", &format!("flow = \"push\"\n{launch}"));
        for (ours, theirs, wanted) in [
            (&own, &theirs, "[tasks]\nflow = \"push\"\n[own]\n# added\n"),
            (&ours, &new, "[tasks]\nflow = \"push\"\n# added\n# [newtable]\n"),
            (&alone, &theirs, "[launch]\nmin_workers = 3\n# added\n"),
            (
                &after,
                &theirs,
                "[tasks]\nflow = \"push\"\n[launch]\nmin_workers = 3\n# added\n",
            ),
        ] {
            let out = merged(ours, base, theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
            assert!(out.contains(&format!("{flow}{wanted}{method}")), "{lang}");
            assert_eq!(values(&out), values(ours), "{lang}");
        }
    }
}

// The same before a heading of the base: the place has no line in the base, and only written settings of the template
// beside comment lines are merged there.
#[test]
fn a_table_added_before_the_next_heading_stops() {
    let base = "# [a]\n# k = 1\n# [b]\n# j = 1\n";
    let written = |more: &str| format!("# [a]\n# k = 1\n[a]\nk = 2\n{more}# [b]\n# j = 1\n");
    let added = |more: &str| format!("# [a]\n# k = 1\n# added\n{more}# [b]\n# j = 1\n");
    // Passing example.
    let wanted = "# [a]\n# k = 1\n[a]\nk = 2\n# added\n# [b]\n# j = 1\n";
    assert_eq!(merged(&written(""), base, &added("")).as_deref(), Some(wanted));
    // Failing examples: a table of the repository's own, and a new table of the template.
    assert_eq!(merged(&written("[own]\n"), base, &added("")), None);
    assert_eq!(merged(&written(""), base, &added("# [c]\n# m = 1\n")), None);
}

// The next upgrade of a repository that merged in this way.
#[test]
fn a_merged_file_merges_again() {
    for (lang, seed, _) in SEEDS {
        let base = &keys_next_to_each_other(seed);
        let second = added_below_the_keys(base, "# added\n");
        let ours = set(base, "tasks.flow", "\"push\"");
        let once = merged(&ours, base, &second).unwrap_or_else(|| panic!("{lang}: not merged"));
        let third = sub(&second, "# added\n# merge_method", "# added again\n# merge_method");
        // Passing examples: the base is the version it merged, and an older base with a comment not changed since.
        for (older, theirs) in [(&second, &third), (&base.clone(), &second)] {
            let out = merged(&once, older, theirs).unwrap_or_else(|| panic!("{lang}: not merged"));
            assert_eq!(values(&out), values(&once), "{lang}");
        }
        // Failing pair: an older base, and the comment the template added has changed again.
        stops(lang, &[("an older base", once, third)], base);
    }
}
