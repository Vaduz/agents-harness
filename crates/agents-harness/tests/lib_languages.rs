//! Decision tables for the language guard and the linters decided by file extension
//! (→ docs/decisions/architecture.md#rust-の依存は-serde_json-と-regex-だけを足す).
//!
//! The decisions depend on facts of the clone (tracked files) and on the settings, so each case builds a temporary git
//! clone and queries it through the hidden subcommand `__languages`. The decisions must not depend on whether tools are
//! installed. Only tool resolution looks at the machine, so it is checked with a PATH that holds only git and with fake
//! tools on the PATH (including a fake mise). Failing and
//! passing examples are kept in pairs
//! (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).

mod common;

use std::path::Path;

use common::{Scratch, bare_path, fake_bin, git_tree, json_of, run_isolated, write};
use serde_json::{Value, json};

/// Queries `__languages <args>` inside a clone. If `path` is given, tools are resolved with that PATH.
fn judge(root: &Path, args: &[&str], path: Option<String>) -> Value {
    let mut full = vec!["__languages"];
    full.extend_from_slice(args);
    let env: Vec<(&str, String)> = path.map_or_default(|path| vec![("PATH", path)]);
    let done = run_isolated(root, &full, &env);
    assert!(done.status.success(), "__languages {args:?} failed");
    json_of(&done)
}

/// A temporary clone with the given files created and tracked. The settings (`.config/agent-harness.toml`) are written
/// but not tracked (so taplo does not take them as a target).
fn tree(scratch: &Scratch, files: &[&str], config: &str) -> std::path::PathBuf {
    let all: Vec<(&str, &str)> = files.iter().map(|rel| (*rel, "x\n")).collect();
    let root = git_tree(scratch, &all);
    write(&root, ".config/agent-harness.toml", config);
    root
}

fn sorted(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().unwrap().to_string())
        .collect();
    out.sort();
    out
}

#[test]
fn active_follows_tracked_extensions() {
    // (description, tracked files, linters that become active)
    let rows: &[(&str, &[&str], &[&str])] = &[
        (
            "empty repository (the state right after creation from the template)",
            &[],
            &[],
        ),
        ("a clone with only .sh", &["tools/deploy.sh"], &["shellcheck"]),
        (
            "a clone with .py and .toml",
            &["src/main.py", "pyproject.toml"],
            &["ruff", "taplo"],
        ),
        (
            "workflow YAML gets both the syntax and the semantic check",
            &[".github/workflows/ci.yml"],
            &["actionlint", "yamllint"],
        ),
        (
            "YAML outside workflows gets only yamllint",
            &["config/app.yaml"],
            &["yamllint"],
        ),
        ("no off-the-shelf linter is applied to .md", &["README.md"], &[]),
    ];
    for (label, files, want) in rows {
        let scratch = Scratch::new("languages-active");
        let root = tree(&scratch, files, "");
        assert_eq!(sorted(&judge(&root, &[], None)["active"]), *want, "{label}");
    }
    // Untracked files do not affect the decision (they count once `git add` is run).
    let scratch = Scratch::new("languages-loose");
    let root = git_tree(&scratch, &[]);
    std::fs::write(root.join("loose.sh"), "x\n").unwrap();
    assert_eq!(judge(&root, &[], None)["active"], json!([]), "an untracked .sh");
}

#[test]
fn settings_turn_linters_and_install_off() {
    let cases: &[(&str, &[&str], &str, &str, Value)] = &[
        (
            "enabled = false",
            &["tools/deploy.sh"],
            "[linters]\nenabled = false\n",
            "active",
            json!([]),
        ),
        (
            "exclude one with skip",
            &[".github/workflows/ci.yml"],
            "[linters]\nskip = [\"yamllint\"]\n",
            "active",
            json!(["actionlint"]),
        ),
        (
            "install is on by default",
            &["tools/deploy.sh"],
            "",
            "install_enabled",
            json!(true),
        ),
        (
            "install = false",
            &["tools/deploy.sh"],
            "[linters]\ninstall = false\n",
            "install_enabled",
            json!(false),
        ),
        (
            "nothing is installed either when enabled = false",
            &["tools/deploy.sh"],
            "[linters]\nenabled = false\n",
            "install_enabled",
            json!(false),
        ),
    ];
    for (label, files, config, key, want) in cases {
        let scratch = Scratch::new("languages-settings");
        let root = tree(&scratch, files, config);
        let got = judge(&root, &[], None);
        assert_eq!(&got[*key], want, "{label}");
    }
}

#[test]
fn group_splits_paths_by_linter() {
    let scratch = Scratch::new("languages-group");
    let root = tree(&scratch, &[], "");
    let paths = [
        "a.sh",
        "b.py",
        "docs/c.md",
        "config/app.yml",
        ".github/workflows/ci.yml",
    ];
    let mut args = vec!["group"];
    args.extend(paths);
    let got = judge(&root, &args, None);
    assert_eq!(got["shellcheck"], json!(["a.sh"]));
    assert_eq!(got["ruff"], json!(["b.py"]));
    assert_eq!(got["yamllint"], json!(["config/app.yml", ".github/workflows/ci.yml"]));
    // Do not pass a YAML outside the workflow location to actionlint (that would make it read the file as a workflow).
    assert_eq!(got["actionlint"], json!([".github/workflows/ci.yml"]));
    assert!(!got.to_string().contains("c.md"), ".md is not a target: {got}");
}

#[test]
fn reinstall_is_needed_unless_mise_has_the_tool() {
    // Even if the tool is on the PATH, it must be reinstalled when mise does not have it (mise answers "not
    // installed").
    let scratch = Scratch::new("languages-reinstall");
    let root = tree(&scratch, &["tools/deploy.sh"], "");
    let bin = scratch.path.join("bin");
    fake_bin(&bin, "shellcheck", "exit 0");
    fake_bin(&bin, "mise", "if [ \"$1\" = \"which\" ]; then exit 1; fi\nexit 0");
    let got = judge(&root, &[], Some(format!("{}:{}", bin.display(), bare_path(&root))));
    assert_eq!(got["missing_tools"], json!(["shellcheck"]), "on PATH but not in mise");
    assert_eq!(
        got["resolve"]["shellcheck"][1],
        json!("PATH"),
        "the source it resolves from in that case"
    );

    // mise returns the real path (the declared version is installed).
    let scratch = Scratch::new("languages-reinstall-mise");
    let root = tree(&scratch, &["tools/deploy.sh"], "");
    let bin = scratch.path.join("bin");
    fake_bin(&bin, "shellcheck", "exit 0");
    let real = fake_bin(&scratch.path.join("mise-installs"), "shellcheck", "exit 0");
    fake_bin(
        &bin,
        "mise",
        &format!(
            "if [ \"$1\" = \"which\" ]; then echo \"{}\"; exit 0; fi\nexit 0",
            real.display()
        ),
    );
    let got = judge(&root, &[], Some(format!("{}:{}", bin.display(), bare_path(&root))));
    assert_eq!(got["missing_tools"], json!([]), "in mise");
    assert_eq!(
        got["resolve"]["shellcheck"],
        json!([real.display().to_string(), "mise"]),
        "the source it resolves from in that case"
    );

    // On a machine where mise is not on the PATH, answer that no reinstall is needed (because nothing can be
    // installed).
    let scratch = Scratch::new("languages-reinstall-nomise");
    let root = tree(&scratch, &["tools/deploy.sh"], "");
    let bin = scratch.path.join("bin");
    let shellcheck = fake_bin(&bin, "shellcheck", "exit 0");
    let got = judge(&root, &[], Some(format!("{}:{}", bin.display(), bare_path(&root))));
    assert_eq!(got["missing_tools"], json!([]), "a machine without mise");
    assert_eq!(
        got["resolve"]["shellcheck"],
        json!([shellcheck.display().to_string(), "PATH"]),
        "a tool on PATH"
    );
    assert_eq!(got["resolve"]["ruff"], json!(["", ""]), "a missing tool");
}

#[test]
fn install_reason_is_the_first_error_line() {
    // The shape of the output when the installer fails (measured: a CI run that failed because the pipx backend binary
    // was missing). The last line is guidance, so check that the reason line is not swallowed by it.
    let scratch = Scratch::new("languages-install");
    let root = tree(&scratch, &[], "");
    let bin = scratch.path.join("bin");
    let sample = "\\033[31mmise\\033[0m ERROR Failed to install pipx:yamllint@1.38: \
                  pipx is required to install yamllint but was not found.\\nmise ERROR Run with --verbose or MISE_VERBOSE=1 for more information";
    fake_bin(&bin, "mise", &format!("printf '{sample}\\n' >&2\nexit 1"));
    let got = judge(
        &root,
        &["install", "yamllint", "uv"],
        Some(format!("{}:{}", bin.display(), bare_path(&root))),
    );
    let message = got["message"].as_str().unwrap();
    assert_eq!(got["ok"], json!(false));
    assert!(
        message.contains("pipx is required"),
        "picks up the reason line: {message}"
    );
    assert!(
        !message.contains("--verbose"),
        "not replaced by the guidance line: {message}"
    );
    assert!(!message.contains('\u{1b}'), "removes the terminal colors: {message}");
    assert!(
        message.ends_with("手動でインストールする: mise install uv yamllint"),
        "{message}"
    );

    // With no mise, do nothing (do not stop a machine that cannot install).
    let got = judge(&root, &["install", "yamllint"], None);
    assert_eq!(got, json!({"ok": false, "message": ""}));
    // When the install succeeds.
    fake_bin(&bin, "mise", "exit 0");
    let got = judge(
        &root,
        &["install", "yamllint", "uv"],
        Some(format!("{}:{}", bin.display(), bare_path(&root))),
    );
    assert_eq!(
        got,
        json!({"ok": true, "message": "linter のツールをインストールした: uv yamllint"})
    );
}

#[test]
fn linked_tools_are_resolved_or_named() {
    // mise returns the real path. Nothing is placed on the PATH.
    let scratch = Scratch::new("languages-linked");
    let root = tree(&scratch, &[".github/workflows/ci.yml"], "");
    let linked = fake_bin(&scratch.path.join("installs"), "shellcheck", "exit 0");
    let bin = scratch.path.join("bin");
    fake_bin(
        &bin,
        "mise",
        &format!(
            "if [ \"$1\" = \"which\" ]; then echo \"{}\"; exit 0; fi\nexit 0",
            linked.display()
        ),
    );
    let got = judge(&root, &[], Some(format!("{}:{}", bin.display(), bare_path(&root))));
    assert_eq!(
        got["linked_tools"]["actionlint"],
        json!([[linked.display().to_string()], []]),
        "resolves the tool that is called"
    );
    // Neither mise nor the PATH has it. Do not drop it silently; return the name.
    let got = judge(&root, &[], None);
    assert_eq!(
        got["linked_tools"]["actionlint"],
        json!([[], ["shellcheck"]]),
        "returns the name when the called tool is missing"
    );
}

#[test]
fn node_guard_follows_marker_and_settings() {
    // (description, files to place, settings, answer of enabled, answer of runner)
    let rows: &[(&str, &[&str], &str, Value, &str)] = &[
        ("no marker", &[], "", json!([false, "auto: package.json が無い"]), "npm"),
        (
            "the marker is present",
            &["package.json", "pnpm-lock.yaml"],
            "",
            json!([true, "auto: package.json がある"]),
            "pnpm",
        ),
        (
            "disabled by settings",
            &["package.json"],
            "[node]\nenabled = false\n",
            json!([false, "[node] enabled = false（設定で無効）"]),
            "npm",
        ),
        (
            "enabled by settings, no marker",
            &[],
            "[node]\nenabled = \"TRUE\"\n",
            json!([true, "[node] enabled = true（package.json は無い）"]),
            "npm",
        ),
        (
            "runner is chosen by settings",
            &["bun.lock"],
            "[node]\nrunner = \"Yarn\"\n",
            json!([false, "auto: package.json が無い"]),
            "yarn",
        ),
        (
            "a value other than the 3 values falls back to the default",
            &["package.json"],
            "[node]\nenabled = \"maybe\"\n",
            json!([true, "auto: package.json がある"]),
            "npm",
        ),
    ];
    for (label, files, config, enabled, runner) in rows {
        let scratch = Scratch::new("languages-node");
        let root = tree(&scratch, files, config);
        let got = judge(&root, &[], None);
        assert_eq!(&got["enabled"], enabled, "{label}");
        assert_eq!(got["runner"], json!(runner), "{label}");
        assert_eq!(
            got["unknown_language"],
            json!({"error": "知らない言語: cobol"}),
            "{label}"
        );
    }
    // The location of tools is judged from facts of the clone (not from the settings). In an empty clone, all of them are
    // gone.
    let scratch = Scratch::new("languages-places");
    let root = tree(&scratch, &["tsconfig.json"], "");
    let missing = judge(&root, &[], None)["missing_places"].clone();
    assert!(
        missing
            .as_array()
            .unwrap()
            .iter()
            .any(|place| place == "src/agents_harness/code/"),
        "{missing}"
    );
    assert!(
        !missing.as_array().unwrap().iter().any(|place| place == "tsconfig.json"),
        "says an existing location is gone: {missing}"
    );
}

#[test]
fn unreadable_names_are_left_out_and_counted() {
    // In a clone that tracks a file whose name is not UTF-8, collecting targets does not stop, and the unreadable names
    // are left out and counted. Only when something was left out, lint prints one line (`unreadableNames` with
    // `--json`), and the output for a clone with valid names does not change (the pair).
    use std::os::unix::ffi::OsStrExt;
    for bad in [true, false] {
        let scratch = Scratch::new("languages-unreadable");
        let root = tree(&scratch, &["ok.py"], "");
        if bad {
            let name = std::ffi::OsStr::from_bytes(b"bad\xe9.py");
            std::fs::write(root.join(name), "x\n").unwrap();
            std::process::Command::new("git")
                .args(["add", "-f", "--"])
                .arg(name)
                .current_dir(&root)
                .output()
                .unwrap();
        }
        let got = judge(&root, &[], None);
        assert_eq!(
            got["group"],
            json!({"ruff": ["ok.py"]}),
            "only readable names are targets (bad={bad})"
        );
        let text_done = run_isolated(&root, &["lint"], &[]);
        let said =
            common::text(&text_done.stdout).contains("名前が UTF-8 でないファイル 1 件は、lint の対象にしていない");
        assert_eq!(
            said,
            bad,
            "the lint line for people (bad={bad}): {}",
            common::text(&text_done.stdout)
        );
        let done = run_isolated(&root, &["lint", "--json"], &[]);
        let body = json_of(&done);
        assert_eq!(
            body.get("unreadableNames").cloned(),
            if bad { Some(json!(1)) } else { None },
            "{body}"
        );
    }
}
