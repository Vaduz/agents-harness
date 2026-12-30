//! The scenes that check `harness watch` and `harness sessions` together: the help of both, that neither starts anything outside the process, the refusal of arguments that cannot be read, and the session with no conversation record
//! (a scene that checks two targets is one pair and is not cut in two, which would change the scene and the values it asserts).

use super::support::{CONFIG, FakeClone, bar_of, codex_calls, command, listing, put_live_session, run, setup};
use crate::common;
use crate::common::{Scratch, text};
use std::fs;

#[test]
fn help_is_shown_for_both_subcommands_and_listed_in_the_table() {
    let scratch = Scratch::new("watch-help");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    for name in ["watch", "sessions"] {
        let done = run(&root, &[name, "--help"], &path, &home);
        assert_eq!(done.status.code(), Some(0), "{name}: {}", text(&done.stderr));
        let out = text(&done.stdout);
        assert!(out.starts_with(&format!("{name} — ")), "{out}");
        assert!(out.contains("harness"), "{out}");
    }
    let table = text(&run(&root, &["--help"], &path, &home).stdout);
    for name in ["watch", "sessions"] {
        assert!(
            table.lines().any(|line| line.trim_start().starts_with(name)),
            "{name} is not in the table: {table}"
        );
    }
}

/// Whether `text` has a character of Japanese (kana, kanji, or the full-width marks).
fn has_japanese(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3000}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ff60}'))
}

#[test]
fn watch_is_in_english_and_its_help_and_sessions_are_not_in_every_japanese_setting() {
    let scratch = Scratch::new("watch-english");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[(CONFIG, "[language]\nrepository = \"ja\"\n")]);
    // A second clone whose setting stops the run.
    let other = Scratch::new("watch-english-settings");
    let settings = "[language]\nrepository = \"ja\"\n[watch]\nquota_session_at = [\"25:00\"]\n";
    let refused = setup(&other, &[(CONFIG, settings)]);
    // The display language is Japanese in each: the variable of the harness, the locale, and (with a locale that names none) the settings.
    let environments: [(&str, Option<&str>); 3] = [("ja", None), ("", Some("ja_JP.UTF-8")), ("", Some("C.UTF-8"))];
    for (harness_lang, locale) in environments {
        let ran_in = |root: &std::path::Path, args: &[&str]| {
            let mut command = command(root, args, &path, &home, harness_lang);
            if let Some(locale) = locale {
                command.env("LANG", locale);
            }
            let done = command.output().expect("cannot start");
            (done.status.code(), text(&done.stdout), text(&done.stderr))
        };
        let ran = |args: &[&str]| ran_in(&root, args);
        // Passing examples (English): the panel, a refused argument, and a refused setting.
        let (code, out, err) = ran(&["watch", "--once"]);
        assert_eq!(code, Some(0), "{err}");
        assert!(
            out.contains("no live AI sessions") && !has_japanese(&out),
            "{locale:?}: {out}"
        );
        let (code, _, refusal) = ran_in(&refused.root, &["watch", "--once"]);
        assert_eq!(code, Some(2), "{refusal}");
        assert!(
            refusal.contains("is not a time") && !has_japanese(&refusal),
            "{locale:?}: {refusal}"
        );
        let (code, _, err) = ran(&["watch", "--nope"]);
        assert_eq!(code, Some(2));
        assert!(
            err.contains("unknown argument") && !has_japanese(&err),
            "{locale:?}: {err}"
        );
        // Failing examples (still Japanese): the description of `watch`, and `sessions`.
        let (_, out, _) = ran(&["watch", "-h"]);
        assert!(has_japanese(&out), "{locale:?}: {out}");
        let (_, out, _) = ran(&["sessions"]);
        assert!(has_japanese(&out), "{locale:?}: {out}");
    }
}

#[test]
fn once_and_sessions_cause_nothing_outside_the_process() {
    // Passing examples: each form ends with 0. The same table says what they must not do: start any tool, and write any file (in the clone or in HOME).
    //
    // `pull` is not set: with the clone group on, `--once` fetches (an observation that runs git), which `once_with_the_pull_on_reports_what_would_come_in_and_changes_nothing`
    // holds to its own table. Here the group is off, and git must not run at all.
    let scratch = Scratch::new("watch-once");
    let FakeClone {
        root,
        path,
        calls,
        home,
    } = setup(&scratch, &[(CONFIG, "[watch]\nlog_dir = \"out/logs\"\n")]);
    let tree_before = listing(&root);
    let home_before = listing(&home);
    for args in [
        &["watch", "--once", "--json"][..],
        &["watch", "--once"],
        &["watch", "--once", "--sample", "5"],
        &["sessions"],
        &["sessions", "--json"],
    ] {
        let done = run(&root, args, &path, &home);
        assert_eq!(done.status.code(), Some(0), "{args:?}: {}", text(&done.stderr));
        assert!(!text(&done.stdout).is_empty(), "{args:?} printed nothing");
        // Failing example: any call but the observation of the panes.
        let started = fs::read_to_string(&calls).unwrap_or_default();
        let unexpected: Vec<&str> = started
            .lines()
            .filter(|line| !line.starts_with("tmux list-panes -a -F "))
            .collect();
        assert!(unexpected.is_empty(), "{args:?} started a tool: {unexpected:?}");
        let _ = fs::remove_file(&calls);
    }
    // The one tool an observation starts is `codex app-server` (never `codex exec`), and only `watch` does, for the quota.
    let codex = fs::read_to_string(codex_calls(&calls)).unwrap_or_default();
    assert!(codex.lines().all(|line| line == "codex app-server"), "{codex}");
    assert_eq!(listing(&root), tree_before, "a file was written in the clone");
    assert_eq!(listing(&home), home_before, "a file was written in HOME");
}

#[test]
fn arguments_that_cannot_be_read_are_refused_with_2() {
    // Failing examples: each is refused with 2 and a message on stderr, and nothing is printed on stdout. The flags that this program does not
    // give an effect to are refused too, rather than accepted and ignored.
    let scratch = Scratch::new("watch-args");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    for args in [
        &["watch", "--json"][..],
        &["watch", "--bogus"],
        &["watch", "--interval", "0"],
        &["watch", "--interval", "often"],
        &["watch", "--start"],
        &["watch", "--build", "build"],
        &["watch", "--sample", "0"],
        &["watch", "--sample", "fast"],
        &["sessions", "--bogus"],
    ] {
        let done = run(&root, args, &path, &home);
        assert_eq!(done.status.code(), Some(2), "{args:?}");
        assert!(text(&done.stdout).is_empty(), "{args:?}: {}", text(&done.stdout));
        assert!(!text(&done.stderr).is_empty(), "{args:?} gave no reason");
    }
}

#[test]
fn a_session_with_no_conversation_record_has_a_bar_of_none_and_sessions_has_no_bar() {
    let scratch = Scratch::new("watch-bar-none");
    let FakeClone { root, path, home, .. } = setup(&scratch, &[]);
    put_live_session(&home, None);
    let done = run(&root, &["watch", "--once", "--json"], &path, &home);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let (seconds, ticks) = bar_of(&common::json_of(&done));
    assert_eq!(seconds, 1200);
    assert!(
        ticks.len() == 24 && ticks.iter().all(|tick| tick == "none"),
        "{ticks:?}"
    );
    // `harness sessions` is not changed: its rows have no bar, and it never reads a record whole.
    let listed = common::json_of(&run(&root, &["sessions", "--json"], &path, &home));
    assert!(listed["sessions"][0].get("activity").is_none(), "{listed}");
}
