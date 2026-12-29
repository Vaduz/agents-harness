//! C34 The toolchain of each language and the settings of the test coverage guard.

use std::fs;
use std::path::Path;

use super::support::*;
use crate::common;
use crate::common::*;

// C34: the test coverage guard. A repository that switched it off is disabled (a repository without a language marker is
// skipped; that is a unit test of `stopped_row`, because a harness-form clone always has a Cargo.toml). Failing examples: a tool that is not declared, a regular expression that cannot be read, a
// share outside 0 to 100. The passing example is the same clone with sound settings.
#[test]
fn c34_settings_must_be_sound_and_switching_it_off_is_disabled() {
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let declared = (".config/mise/conf.d/harness-tools.toml", tools.as_str());
    let run = |label: &str, files: &[(&str, &str)]| {
        let scratch = Scratch::new(label);
        let mut all = vec![declared];
        all.extend_from_slice(files);
        doctor(&harness_tree(&scratch, &all))
    };
    let rows = run("doctor-c34-pass", &[]);
    assert_eq!(cell(&rows, "C34", "configured"), PASS, "{}", evidence(&rows, "C34"));
    assert_eq!(strings(&evidence(&rows, "C34")["active"]), ["rust"]);
    let rows = run(
        "doctor-c34-undeclared",
        &[(".config/mise/conf.d/harness-tools.toml", "[tools]\nruff = \"0.16\"\n")],
    );
    assert_eq!(cell(&rows, "C34", "configured"), FAIL);
    assert!(cell(&rows, "C34", "remediation").contains("github:taiki-e/cargo-llvm-cov"));
    let rows = run("doctor-c34-regex", &[(CONFIG, "[coverage]\nexclude = [\"(\"]\n")]);
    assert_eq!(cell(&rows, "C34", "configured"), FAIL);
    assert!(cell(&rows, "C34", "remediation").contains("正規表現"));
    let rows = run("doctor-c34-share", &[(CONFIG, "[coverage]\nmin_changed = 101\n")]);
    assert_eq!(cell(&rows, "C34", "configured"), FAIL);
    // Switched off: disabled, nothing checked.
    let rows = run("doctor-c34-off", &[(CONFIG, "[coverage]\nenabled = false\n")]);
    assert_eq!(cells(&rows, "C34"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "C34"), "disabled");
}

// The tools of the language that is present: missing ones make the installed cell `missing` and the item `partial`, with
// the install command (the machine is not to blame, so the item is not a defect); with every tool present, the cell passes
// and the tool must start (a tool that fails on its version question fails the invocation cell).
#[test]
fn c34_missing_tools_are_partial_and_a_tool_that_does_not_start_fails() {
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let files = [(".config/mise/conf.d/harness-tools.toml", tools.as_str())];
    // Missing: the PATH holds git only.
    let scratch = Scratch::new("doctor-c34-missing");
    let rows = doctor(&harness_tree(&scratch, &files));
    assert_eq!(cell(&rows, "C34", "installed"), MISSING, "{}", evidence(&rows, "C34"));
    assert_eq!(cell(&rows, "C34", "invocation"), MISSING);
    assert_eq!(state(&rows, "C34"), "partial");
    let remediation = cell(&rows, "C34", "remediation");
    assert!(
        remediation.contains("mise install github:taiki-e/cargo-llvm-cov && rustup component add llvm-tools"),
        "{remediation}"
    );
    // Present: a fake cargo-llvm-cov and a fake rustc whose sysroot has llvm-profdata.
    for (label, version, want) in [("starts", "exit 0", PASS), ("broken", "echo boom >&2\nexit 2", FAIL)] {
        let scratch = Scratch::new(&format!("doctor-c34-{label}"));
        let root = harness_tree(&scratch, &files);
        let path = fake_llvm_cov_path(&scratch, &root, version, true);
        let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
        assert_eq!(
            cell(&rows, "C34", "installed"),
            PASS,
            "{label}: {}",
            evidence(&rows, "C34")
        );
        assert_eq!(
            cell(&rows, "C34", "invocation"),
            want,
            "{label}: {}",
            evidence(&rows, "C34")
        );
        if want == FAIL {
            assert_eq!(state(&rows, "C34"), "defect");
            assert!(cell(&rows, "C34", "remediation").contains("boom"), "{label}");
        } else {
            assert_eq!(state(&rows, "C34"), "implemented");
            assert_eq!(cell(&rows, "C34", "remediation"), "");
        }
    }
}

/// The rows of a harness-form C34 clone with a fake `cargo-llvm-cov` whose version question runs `version`, and a fake rustc
/// whose sysroot has `llvm-profdata` when `with_component`.
fn c34_rows(label: &str, version: &str, with_component: bool) -> Rows {
    c34_rows_in(label, true, version, with_component)
}

/// The PATH that holds a fake `cargo-llvm-cov` (its version question runs `version`) and a fake rustc whose sysroot has `llvm-profdata` if `with_component`, then what `root` has.
fn fake_llvm_cov_path(scratch: &Scratch, root: &Path, version: &str, with_component: bool) -> String {
    let bin = scratch.path.join("fakebin");
    let sysroot = scratch.path.join("sysroot");
    fs::create_dir_all(&bin).expect("directory for the fake tools");
    if with_component {
        common::write(&sysroot, "lib/rustlib/x86_64-unknown-linux-gnu/bin/llvm-profdata", "");
    }
    common::fake_bin(&bin, "cargo-llvm-cov", version);
    common::fake_bin(
        &bin,
        "rustc",
        &format!(
            "case \"$*\" in *--print*) echo '{}';; *-vV*) echo 'host: x86_64-unknown-linux-gnu';; esac",
            sysroot.display()
        ),
    );
    format!("{}:{}", bin.display(), common::bare_path(root))
}

/// `c34_rows` in the harness form (`harness_form`) or the derived form (which has a `Cargo.toml` at the root, the marker of Rust).
fn c34_rows_in(label: &str, harness_form: bool, version: &str, with_component: bool) -> Rows {
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let scratch = Scratch::new(label);
    let files = [
        (C31_DECLARATION, tools.as_str()),
        ("Cargo.toml", "[package]\nname = \"derived\"\n"),
    ];
    let root = if harness_form {
        harness_tree(&scratch, &files[..1])
    } else {
        git_tree(&scratch, &files)
    };
    let path = fake_llvm_cov_path(&scratch, &root, version, with_component);
    let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
    assert_t03_passes(&rows);
    rows
}

#[test]
fn c34_has_a_condition_for_each_language() {
    // Passing example: a clone with the tool and the component, and a tool that starts, has the settings conditions (one for
    // each declared tool, the expression, the two numbers) and in each of the other cells the condition that a language is
    // present and one for the language, all "pass". Failing examples (the pairs): the component missing (the tool starts) makes
    // the installed condition and the invocation condition of the language "missing", with the command as the reason (the
    // invocation cell is `missing` although the tool started); a tool that answers with an error makes only the invocation
    // condition "fail".
    let rows = c34_rows("doctor-c34-conditions", "exit 0", true);
    assert_eq!(cells(&rows, "C34"), [PASS, PASS, PASS], "{}", evidence(&rows, "C34"));
    assert!(conditions_of(&rows, "C34").iter().all(|(_, _, result)| result == PASS));
    assert_eq!(
        cell_ids(&rows, "C34", "installed"),
        ["installed.has_language", "rust.tools"]
    );
    assert_eq!(
        cell_ids(&rows, "C34", "invocation"),
        ["invocation.has_language", "rust.works"]
    );
    let configured = cell_ids(&rows, "C34", "configured");
    assert!(
        configured.contains(&"min_changed.valid".to_string()) && configured.contains(&"exclude.readable".to_string())
    );
    let derived = c34_rows_in("doctor-c34-listed-derived", false, "exit 0", true);
    assert_listed_conditions("C34", &derived, Some(&rows));

    let rows = c34_rows("doctor-c34-component", "exit 0", false);
    assert_eq!(cells(&rows, "C34"), [PASS, MISSING, MISSING]);
    assert_eq!(
        ids_with(&rows, "C34", MISSING),
        [("installed", "rust.tools"), ("invocation", "rust.works")].map(|(a, b)| (a.to_string(), b.to_string()))
    );
    let (_, reason) = condition(&rows, "C34", "rust.works").expect("rust");
    assert!(reason.contains("rustup component add llvm-tools"), "{reason}");

    let rows = c34_rows("doctor-c34-broken", "echo boom >&2\nexit 2", true);
    assert_eq!(cells(&rows, "C34"), [PASS, PASS, FAIL]);
    assert_eq!(
        ids_with(&rows, "C34", FAIL),
        [("invocation".to_string(), "rust.works".to_string())]
    );
    assert!(condition(&rows, "C34", "rust.works").expect("rust").1.contains("boom"));
}

// The note on a `coverage` step without `--always` is for a derived repository that has Rust. Failing example (the note):
// a tracked Cargo.toml and the bare step. Passing examples: the step with `--always`, and the bare step where no
// Cargo.toml is tracked (the row stops before the note).
#[test]
fn c34_tells_a_derived_rust_repository_to_add_always_to_its_step() {
    const NOTE: &str = "coverage の step に --always が無い";
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let step =
        |flag: &str| format!("[git.pre_commit]\nsteps = [{{ id = \"coverage\", cmd = \"harness coverage{flag}\" }}]\n");
    let remediation = |label: &str, rust: bool, flag: &str| {
        let scratch = Scratch::new(label);
        let config = step(flag);
        let mut files = vec![(C31_DECLARATION, tools.as_str()), (CONFIG, config.as_str())];
        if rust {
            files.push(("Cargo.toml", "[package]\nname = \"derived\"\n"));
        }
        let root = git_tree(&scratch, &files);
        let path = fake_llvm_cov_path(&scratch, &root, "exit 0", true);
        let rows = rows_of(&run_isolated(&root, &["doctor", "--json"], &[("PATH", path)]));
        cell(&rows, "C34", "remediation")
    };
    let told = remediation("doctor-c34-note", true, "");
    assert!(told.contains(NOTE), "{told}");
    let with_always = remediation("doctor-c34-note-always", true, " --always");
    assert!(!with_always.contains(NOTE), "{with_always}");
    let no_rust = remediation("doctor-c34-note-no-rust", false, "");
    assert!(!no_rust.contains(NOTE), "{no_rust}");
}
