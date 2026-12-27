//! C35 The code size check: the settings, the step that runs it in a derived repository, and the tools of each language.
//!
//! The clones that are built here have no pinned binary, so a derived clone's settings cell is `fail` for `install.launchable`
//! whatever else it holds. The tests of the derived form therefore read the conditions, and the state that follows from a
//! missing step is a unit test of `c35.rs`.

use std::fs;
use std::path::{Path, PathBuf};

use super::support::*;
use crate::common;
use crate::common::*;

const STEP: &str =
    "[git.pre_commit]\nsteps = [{ id = \"size\", cmd = \".agents/harness/bin/bootstrap size\", lane = \"heavy\" }]\n";
const CARGO: (&str, &str) = ("Cargo.toml", "[package]\nname = \"derived\"\n");
const TYPESCRIPT: (&str, &str) = ("package.json", "{}\n");
const TYPESCRIPT_PACKAGE: (&str, &str) = ("node_modules/typescript/package.json", "{\"version\": \"5.9.2\"}\n");

/// The PATH that holds a fake `cargo` (`cargo clippy --version` runs `clippy`; nothing else is asked of it) when `clippy` is
/// given and a fake `bun` (its `--version` runs `bun`) when `bun` is given, then what the clone's bare PATH has.
fn fake_path(scratch: &Scratch, root: &Path, clippy: Option<&str>, bun: Option<&str>) -> String {
    let bin = scratch.path.join("fakebin");
    fs::create_dir_all(&bin).expect("directory for the fake tools");
    if let Some(clippy) = clippy {
        common::fake_bin(&bin, "cargo", &format!("if [ \"$1\" = clippy ]; then\n{clippy}\nfi"));
    }
    if let Some(bun) = bun {
        common::fake_bin(&bin, "bun", bun);
    }
    format!("{}:{}", bin.display(), common::bare_path(root))
}

/// What a test puts on the PATH of the clone: the answer of `cargo clippy --version` and of `bun --version` (None: not there).
#[derive(Clone, Copy)]
struct Tools {
    clippy: Option<&'static str>,
    bun: Option<&'static str>,
}

const NONE: Tools = Tools {
    clippy: None,
    bun: None,
};
const CLIPPY: Tools = Tools {
    clippy: Some("exit 0"),
    bun: None,
};

/// The rows of a clone with `files`, in the harness form or the derived form, run with the tools on the PATH.
fn scan(label: &str, harness_form: bool, files: &[(&str, &str)], tools: Tools) -> Rows {
    let scratch = Scratch::new(label);
    let root: PathBuf = if harness_form {
        harness_tree(&scratch, files)
    } else {
        git_tree(&scratch, files)
    };
    let path = fake_path(&scratch, &root, tools.clippy, tools.bun);
    let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
    assert_t03_passes(&rows);
    rows
}

/// A harness-form clone with `config` (the harness form has no step condition and no pinned binary to look for).
fn harness_rows(label: &str, config: &str, tools: Tools) -> Rows {
    scan(label, true, &[(CONFIG, config)], tools)
}

/// A derived clone of Rust with `config`, and a cargo whose clippy starts.
fn derived_rows(label: &str, config: &str) -> Rows {
    scan(label, false, &[CARGO, (CONFIG, config)], CLIPPY)
}

/// The result of the condition `id` of C35, or `none` when the row has no such condition.
fn result(rows: &Rows, id: &str) -> String {
    condition(rows, "C35", id).map_or("none".to_string(), |found| found.0)
}

#[test]
fn c35_settings_must_be_sound_and_switching_it_off_is_disabled() {
    // Passing example: the harness-form clone with the settings as they are. Failing examples (the pairs): a row of the exemption
    // table with no reason, and a list of arguments that has an element that is not a string. Switched off: `disabled`, and
    // nothing is checked.
    let rows = harness_rows("doctor-c35-pass", "", CLIPPY);
    assert_eq!(cell(&rows, "C35", "configured"), PASS, "{}", evidence(&rows, "C35"));
    assert_eq!(strings(&evidence(&rows, "C35")["active"]), ["rust"]);
    let rows = harness_rows(
        "doctor-c35-exempt",
        "[size.exempt]\n\"a.rs\" = \"\"\n\"b.rs\" = \"意味空間が 1 つ\"\n",
        CLIPPY,
    );
    assert_eq!(cell(&rows, "C35", "configured"), FAIL);
    let (found, reason) = condition(&rows, "C35", "exempt.valid").expect("exempt");
    assert_eq!(found, FAIL);
    assert!(reason.contains("a.rs") && !reason.contains("b.rs"), "{reason}");
    assert!(cell(&rows, "C35", "remediation").contains("a.rs"));
    let rows = harness_rows(
        "doctor-c35-args",
        "[size.rust]\nargs = [\"--all-targets\", 1]\n",
        CLIPPY,
    );
    assert_eq!(cell(&rows, "C35", "configured"), FAIL);
    assert!(condition_reason(&rows, "C35", "args.valid").contains("rust"));
    let rows = harness_rows(
        "doctor-c35-args-sound",
        "[size.rust]\nargs = [\"--all-targets\"]\n",
        CLIPPY,
    );
    assert_eq!(cell(&rows, "C35", "configured"), PASS);
    let rows = harness_rows("doctor-c35-off", "[size]\nenabled = false\n", CLIPPY);
    assert_eq!(cells(&rows, "C35"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "C35"), "disabled");
}

#[test]
fn c35_a_derived_clone_needs_a_step_that_runs_size() {
    // Passing example: a step that runs `size` through bootstrap. Failing examples (the pairs): steps that are written and
    // have no such step make the condition `missing`, with the step to add as the reason and in the remediation; `size
    // --no-gate` does not count (it stops nothing). Steps that are empty, and checks before a commit that are switched off,
    // leave the condition not checked (C13 says that `steps` is empty).
    let rows = derived_rows("doctor-c35-step", STEP);
    assert_eq!(result(&rows, "step.present"), PASS, "{}", evidence(&rows, "C35"));
    assert_eq!(cells(&rows, "C35")[1..], [PASS, PASS]);

    let other = "[git.pre_commit]\nsteps = [{ id = \"lint\", cmd = \"bun run lint\", lane = \"static\" }]\n";
    let rows = derived_rows("doctor-c35-no-step", other);
    assert_eq!(result(&rows, "step.present"), MISSING);
    assert!(condition_reason(&rows, "C35", "step.present").contains("bootstrap size"));
    assert!(cell(&rows, "C35", "remediation").contains("bootstrap size"));
    assert_eq!(cells(&rows, "C35")[1..], [PASS, PASS]);

    let no_gate = STEP.replace("bootstrap size", "bootstrap size --no-gate");
    let rows = derived_rows("doctor-c35-no-gate", &no_gate);
    assert_eq!(result(&rows, "step.present"), MISSING);

    for (label, config) in [
        ("empty", "[git.pre_commit]\nsteps = []\n"),
        ("off", "[git.pre_commit]\nenabled = false\n"),
    ] {
        let rows = derived_rows(&format!("doctor-c35-{label}"), config);
        assert_eq!(result(&rows, "step.present"), UNCHECKED, "{label}");
    }
}

#[test]
fn c35_the_harness_repository_has_no_step_condition() {
    // The harness repository runs its own check (`check --harness`), which has the stage, so the condition is only in a derived
    // clone. The document lists each condition with the form it is in.
    let harness = harness_rows("doctor-c35-harness", "", CLIPPY);
    assert_eq!(result(&harness, "step.present"), "none");
    assert_eq!(
        cells(&harness, "C35"),
        [PASS, PASS, PASS],
        "{}",
        evidence(&harness, "C35")
    );
    let derived = derived_rows("doctor-c35-listed", STEP);
    assert_listed_conditions("C35", &derived, Some(&harness));
}

#[test]
fn c35_a_missing_rust_tool_is_partial_and_names_the_command() {
    // Passing example: cargo with clippy starts, and both cells pass. Failing examples (the pairs): no cargo at all makes the
    // installed and invocation conditions `missing` with the command that installs it; a cargo whose clippy does not answer
    // (a component that is not installed) makes them `missing` with `rustup component add clippy`. The machine is not to
    // blame, so the item is `partial`, not a defect.
    let rows = harness_rows("doctor-c35-tools-pass", "", CLIPPY);
    assert_eq!(cells(&rows, "C35"), [PASS, PASS, PASS]);
    let rows = harness_rows("doctor-c35-no-cargo", "", NONE);
    assert_eq!(cells(&rows, "C35"), [PASS, MISSING, MISSING]);
    assert_eq!(state(&rows, "C35"), "partial");
    assert!(cell(&rows, "C35", "remediation").contains("mise install rust"));
    assert!(condition_reason(&rows, "C35", "rust.works").contains("mise install rust"));
    let no_component = Tools {
        clippy: Some("exit 101"),
        bun: None,
    };
    let rows = harness_rows("doctor-c35-no-clippy", "", no_component);
    assert_eq!(cells(&rows, "C35"), [PASS, MISSING, MISSING]);
    assert!(cell(&rows, "C35", "remediation").contains("rustup component add clippy"));
    assert_eq!(
        ids_with(&rows, "C35", MISSING),
        [("installed", "rust.tools"), ("invocation", "rust.works")].map(|(a, b)| (a.to_string(), b.to_string()))
    );
}

#[test]
fn c35_typescript_needs_bun_and_the_typescript_package() {
    // Passing example: bun that starts and a typescript the clone holds, all `pass`. Failing examples (the pairs): no bun is
    // `missing` with the command that installs it; no typescript package is `missing` with where to add it; a bun that exits
    // with an error on its version question fails the invocation condition (a defect, with what it said). Rust is present in
    // these clones too, and its cargo starts.
    let node = |label: &str, package: bool, bun: Option<&'static str>| {
        let mut files = vec![TYPESCRIPT];
        if package {
            files.push(TYPESCRIPT_PACKAGE);
        }
        scan(
            label,
            true,
            &files,
            Tools {
                clippy: Some("exit 0"),
                bun,
            },
        )
    };
    let rows = node("doctor-c35-ts-pass", true, Some("exit 0"));
    assert_eq!(cells(&rows, "C35"), [PASS, PASS, PASS], "{}", evidence(&rows, "C35"));
    assert_eq!(strings(&evidence(&rows, "C35")["active"]), ["rust", "typescript"]);
    let rows = node("doctor-c35-ts-no-bun", true, None);
    assert_eq!(cells(&rows, "C35"), [PASS, MISSING, MISSING]);
    assert!(cell(&rows, "C35", "remediation").contains("mise install bun"));
    let rows = node("doctor-c35-ts-no-package", false, Some("exit 0"));
    assert_eq!(cells(&rows, "C35"), [PASS, MISSING, MISSING]);
    assert!(condition_reason(&rows, "C35", "typescript.tools").contains("devDependencies"));
    assert_eq!(result(&rows, "rust.tools"), PASS);
    let rows = node("doctor-c35-ts-broken", true, Some("echo boom >&2\nexit 2"));
    assert_eq!(cells(&rows, "C35"), [PASS, PASS, FAIL]);
    assert_eq!(state(&rows, "C35"), "defect");
    assert!(condition_reason(&rows, "C35", "typescript.works").contains("boom"));
}

#[test]
fn c35_a_language_that_needs_no_tool_is_not_checked_for_one() {
    // Passing example: Rust with only the size of a file judged needs no cargo, so a clone with no cargo has no condition of the
    // language and the cells pass. Failing example (the pair): the same clone with the length of a function judged again (the
    // default) is `missing`.
    let rows = harness_rows("doctor-c35-idle", "[size]\nfunction_lines = -1\narguments = -1\n", NONE);
    assert_eq!(cells(&rows, "C35"), [PASS, PASS, PASS], "{}", evidence(&rows, "C35"));
    assert_eq!(result(&rows, "rust.tools"), "none");
    assert_eq!(result(&rows, "rust.works"), "none");
    let rows = harness_rows("doctor-c35-judged", "", NONE);
    assert_eq!(cells(&rows, "C35"), [PASS, MISSING, MISSING]);
}

#[test]
fn c35_without_a_language_the_settings_still_fail_the_item() {
    // A derived clone with no Rust and no Node marker has nothing to measure and no step is asked for; that it is `skipped` when
    // the settings are sound is a unit test of `stopped_row` (this clone's pinned binary is missing, which fails its settings
    // cell). The failing example: an exemption row with no reason is a defect, and the cells of the languages are not checked.
    let rows = scan(
        "doctor-c35-none",
        false,
        &[(CONFIG, "[size.exempt]\n\"a.rs\" = \"\"\n")],
        NONE,
    );
    assert_eq!(state(&rows, "C35"), "defect");
    assert_eq!(cells(&rows, "C35"), [FAIL, UNCHECKED, UNCHECKED]);
    assert_eq!(result(&rows, "exempt.valid"), FAIL);
    assert_eq!(result(&rows, "step.present"), "none");
}
