//! Decision table for the exit code of a usage error in the 10 subcommands that used to return 1 for it (sync, init, template, install,
//! adr-next, version, link-inventory, link-sweep, check-derived, harness-only; → docs/decisions/architecture.md#使い方の誤りの終了コードは-2-にそろえる).
//!
//! In a temporary clone it launches each subcommand of the built binary with a usage error (an unknown flag, a missing argument, a value
//! that cannot be read) and checks that it stops with the exit code 2 and prints nothing on standard output (nothing ran and nothing was
//! written). The pairs are the same subcommands without the error: a finding or a failure is still 1 (`sync --check` and `init --dry` with
//! something to write, a ledger that cannot be read, an install without the pin) and nothing to report is still 0.

mod common;

use std::path::Path;

use common::{LANG_ENV, Scratch, git_tree, run_isolated, text};

const HARNESS_MARKER_BODY: &str = "[package]\nname = \"agents-harness\"\n";

fn run(root: &Path, scratch: &Scratch, args: &[&str]) -> (Option<i32>, String, String) {
    // TMPDIR points into the scratch directory, so that the reservation of `adr-next` is not left in the OS temporary directory.
    let tmp = scratch.path.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    let done = run_isolated(
        root,
        args,
        &[
            (LANG_ENV, "ja".to_string()),
            ("TMPDIR", tmp.display().to_string()),
            ("PATH", "/usr/bin:/bin".to_string()),
        ],
    );
    (done.status.code(), text(&done.stdout), text(&done.stderr))
}

fn assert_stops_with_2(root: &Path, scratch: &Scratch, args: &[&str]) {
    let (code, out, err) = run(root, scratch, args);
    assert_eq!(code, Some(2), "{args:?}\n{out}{err}");
    assert!(out.is_empty(), "{args:?} printed on standard output:\n{out}");
    assert!(!err.is_empty(), "{args:?} said nothing on standard error");
}

#[test]
fn a_usage_error_stops_with_2_and_writes_nothing() {
    let scratch = Scratch::new("usage-error");
    let root = git_tree(&scratch, &[("AGENTS.md", "# a\n")]);
    for args in [
        &["sync", "--check", "--bogus-flag"][..],
        &["sync", "--to", "a", "b"],
        &["init", "--dry", "--bogus-flag"],
        &["init", "--check"],
        &["init", "--language", "xx"],
        &["template"],
        &["template", "apply", "--check", "--bogus-flag"],
        &["template", "apply", "--decline"],
        &["install", "--bogus-flag"],
        &["adr-next"],
        &["adr-next", "--bogus-flag"],
        &["adr-next", "--release"],
        &["adr-next", "--release", "abc"],
        &["adr-next", "Bad_Slug"],
        &["version", "--bogus-flag"],
        &["link-inventory"],
        &["link-inventory", "--bogus-flag"],
        &["link-sweep"],
        &["link-sweep", "--bogus-flag"],
    ] {
        assert_stops_with_2(&root, &scratch, args);
    }
}

#[test]
fn a_usage_error_of_the_developer_subcommands_stops_with_2() {
    let scratch = Scratch::new("usage-error-dev");
    let root = git_tree(
        &scratch,
        &[
            ("AGENTS.md", "# a\n"),
            ("crates/agents-harness/Cargo.toml", HARNESS_MARKER_BODY),
        ],
    );
    for args in [
        &["check-derived", "--bogus-flag"][..],
        &["check-derived", "--language", "xx"],
        &["check-derived", "--package-dir"],
        &["harness-only", "--bogus-flag"],
        &["harness-only", "--package-dir"],
    ] {
        assert_stops_with_2(&root, &scratch, args);
    }
    // Passing example: `--help` is read in the harness repository and ends with 0.
    for name in ["check-derived", "harness-only"] {
        let (code, out, _) = run(&root, &scratch, &[name, "--help"]);
        assert_eq!(code, Some(0), "{name}");
        assert!(!out.is_empty(), "{name}");
    }
}

#[test]
fn a_finding_or_a_failure_is_still_1_and_nothing_to_report_is_still_0() {
    let scratch = Scratch::new("usage-error-pairs");
    let root = git_tree(&scratch, &[("AGENTS.md", "# a\n")]);
    // 0: nothing to report.
    for args in [
        &["version"][..],
        &["adr-next", "--list"],
        &["adr-next", "--release", "9999"],
    ] {
        let (code, _, err) = run(&root, &scratch, args);
        assert_eq!(code, Some(0), "{args:?}\n{err}");
    }
    let out_tsv = scratch.path.join("out.tsv");
    let (code, _, err) = run(&root, &scratch, &["link-inventory", &out_tsv.display().to_string()]);
    assert_eq!(code, Some(0), "link-inventory\n{err}");
    // 1: there is something to write (`--check` and `--dry` write nothing), or it failed.
    for args in [&["sync", "--check"][..], &["init", "--dry"]] {
        let (code, out, err) = run(&root, &scratch, args);
        assert_eq!(code, Some(1), "{args:?}\n{out}{err}");
        assert!(!out.is_empty(), "{args:?} printed no plan");
    }
    let missing = scratch.path.join("none.tsv").display().to_string();
    for args in [&["link-sweep", missing.as_str()][..], &["install"]] {
        let (code, out, err) = run(&root, &scratch, args);
        assert_eq!(code, Some(1), "{args:?}\n{out}{err}");
    }
    // `link-inventory` run where the table of contents is not (a failure, not a usage error).
    let bare_scratch = Scratch::new("usage-error-bare");
    let bare = git_tree(&bare_scratch, &[("a.md", "# a\n")]);
    let (code, _, err) = run(&bare, &scratch, &["link-inventory", &out_tsv.display().to_string()]);
    assert_eq!(code, Some(1), "{err}");
}
