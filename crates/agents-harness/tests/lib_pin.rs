//! Decision tables for pinning the version (conf.d) and for the install location of the pinned version
//! (→ docs/decisions/sync.md#バージョンの固定は-confd-の-1-行で持ちmise-where-で置き場を引く).
//!
//! The cases that use mise run with a closed mise (`ClosedMise`, which does not go out to the network); on a machine
//! without mise they print that the cases were not run and pass. They query through the hidden subcommand `__pin`.
//! Failing and passing examples are kept in pairs. That where and install, when not given a version, state the conf.d
//! version explicitly (→ docs/decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す) is checked with the way a fake mise is called and with a proxy that only
//! counts outgoing requests.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::process::Command;

use common::{
    CONF_D, ClosedMise, CountingProxy, DerivedTree, Scratch, TOOL, git_tree, json_of, run_isolated, text, write,
    write_exec,
};
use serde_json::{Value, json};

fn pin(root: &Path, args: &[&str]) -> Value {
    let mut full = vec!["__pin"];
    full.extend_from_slice(args);
    let done = run_isolated(root, &full, &[]);
    assert!(done.status.success(), "__pin {args:?} failed: {}", text(&done.stderr));
    json_of(&done)
}

fn in_tree(tree: &DerivedTree, executable: Option<&Path>, args: &[&str]) -> Value {
    let mut full = vec!["__pin"];
    full.extend_from_slice(args);
    let done = tree.run(executable, &full);
    assert!(done.status.success(), "__pin {args:?} failed: {}", text(&done.stderr));
    json_of(&done)
}

#[test]
fn write_then_read_version() {
    let scratch = Scratch::new("pin-write");
    let root = git_tree(&scratch, &[]);
    assert_eq!(
        pin(&root, &[])["read_version"],
        json!(null),
        "None when there is no conf.d"
    );
    let done = run_isolated(&root, &["__pin", "write", "v0.0.1"], &[]);
    assert!(done.status.success() && done.stdout.is_empty());
    let got = pin(&root, &[]);
    assert_eq!(got["read_version"], json!("v0.0.1"));
    let written = fs::read_to_string(root.join(CONF_D)).unwrap();
    assert_eq!(
        json!(written.replace("v0.0.1", "v0.0.0")),
        got["conf_text"],
        "the body of conf.d differs from conf_text"
    );
    assert!(
        written.ends_with(&format!("[tools]\n\"{TOOL}\" = \"v0.0.1\"\n")),
        "{written}"
    );
    // Failing example: a version without v (the form of mise latest's answer) is also normalized to the form of the tag
    // name (with v), and the same bytes are written.
    let done = run_isolated(&root, &["__pin", "write", "0.0.1"], &[]);
    assert!(done.status.success() && done.stdout.is_empty());
    assert_eq!(
        fs::read_to_string(root.join(CONF_D)).unwrap(),
        written,
        "a version without v was written as bytes that differ from the one with v"
    );
    // Passing example: a name that does not start with a digit is written as it is.
    let done = run_isolated(&root, &["__pin", "write", "probe-121"], &[]);
    assert!(done.status.success());
    assert_eq!(pin(&root, &[])["read_version"], json!("probe-121"));
    // The flag that writes requires a version (a usage error).
    assert_eq!(run_isolated(&root, &["__pin", "write"], &[]).status.code(), Some(2));
}

#[test]
fn read_version_accepts_mise_forms() {
    // (description, contents of conf.d, readable version)
    let rows: &[(&str, String, Value)] = &[
        (
            "string (surrounding whitespace is trimmed)",
            format!("[tools]\n\"{TOOL}\" = \" v1.0.0 \"\n"),
            json!("v1.0.0"),
        ),
        (
            "table",
            format!("[tools]\n\"{TOOL}\" = {{ version = \"v1.1.0\" }}\n"),
            json!("v1.1.0"),
        ),
        (
            "array (first element)",
            format!("[tools]\n\"{TOOL}\" = [\"v1.2.0\", \"v1.1.0\"]\n"),
            json!("v1.2.0"),
        ),
        (
            "first element of the array is a table",
            format!("[tools]\n\"{TOOL}\" = [{{ version = \"v1.3.0\" }}]\n"),
            json!("v1.3.0"),
        ),
        ("number", format!("[tools]\n\"{TOOL}\" = 2\n"), json!("2")),
        (
            "only a line for another tool",
            "[tools]\n\"pipx:Vaduz/agents-harness\" = \"v1.0.0\"\n".to_string(),
            json!(""),
        ),
        ("broken TOML", "[tools\n".to_string(), json!("")),
        ("empty array", format!("[tools]\n\"{TOOL}\" = []\n"), json!("")),
    ];
    for (label, body, want) in rows {
        let scratch = Scratch::new("pin-read");
        let root = git_tree(&scratch, &[]);
        write(&root, CONF_D, body);
        assert_eq!(&pin(&root, &[])["read_version"], want, "{label}");
    }
}

#[test]
fn version_order_and_spec() {
    let scratch = Scratch::new("pin-pure");
    let root = git_tree(&scratch, &[]);
    let got = pin(&root, &[]);
    assert_eq!(got["spec"], json!(TOOL));
    assert_eq!(got["spec_version"], json!(format!("{TOOL}@v1.2.3")));
    assert_eq!(got["version_key"]["v0.0.2-probe"], json!([0, 0, 2]));
    assert_eq!(got["version_key"][" v1.2 "], json!([1, 2]));
    assert_eq!(got["version_key"]["probe-121"], json!(null));
    assert_eq!(
        got["newer"],
        json!([
            ["v0.3.1", "v0.3.0", true],
            ["v0.3.0", "v0.3.0", false],
            ["v0.10.0", "v0.9.9", true],
            ["probe", "v0.3.0", false]
        ])
    );
    assert_eq!(got["read"], json!(null), "None when there is no record");
    write(&root, ".agents/harness/harness-pin.toml", "delivered = [\"a\"]\n");
    assert_eq!(pin(&root, &[])["read"], json!({"delivered": ["a"]}));
    write(&root, ".agents/harness/harness-pin.toml", "delivered = [\n");
    assert_eq!(
        pin(&root, &[])["read"],
        json!({}),
        "an empty table when it cannot be read"
    );
}

#[test]
fn where_install_latest_and_providers_with_closed_mise() {
    let Some(mise) = ClosedMise::new("pin-mise") else {
        eprintln!("no mise, so the install-directory set is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.0");
    // A version that is not installed. The install location cannot be looked up, and a reason is attached.
    let got = in_tree(&tree, None, &["where"]);
    assert_eq!(got["where"]["value"], json!(null));
    assert!(!got["where"]["reason"].as_str().unwrap().is_empty(), "{got}");
    assert_eq!(got["place"], json!(null));
    assert_eq!(
        in_tree(&tree, None, &["providers"])["value"],
        json!([]),
        "when not installed, there is no location for guard B either"
    );
    // A mise that does not go out to the network cannot install a version that is not installed (a reason is attached).
    // The latest is not known either.
    let got = in_tree(&tree, None, &["install"]);
    assert_eq!(got["value"], json!(null));
    assert!(!got["reason"].as_str().unwrap().is_empty(), "{got}");
    let got = in_tree(&tree, None, &["latest"]);
    assert_eq!(got["value"], json!(null));
    assert!(!got["reason"].as_str().unwrap().is_empty(), "{got}");

    // An installed version. The install location and its version, and the install location of guard B, can be looked
    // up.
    let placed = mise.install("v0.0.0");
    let place = placed.parent().unwrap().display().to_string();
    let got = in_tree(&tree, None, &["where"]);
    assert_eq!(got["where"], json!({"value": place, "reason": ""}));
    assert_eq!(
        got["place"],
        json!({"place": place, "version": env!("CARGO_PKG_VERSION"), "runs_from": false})
    );
    // If the executable of the install location itself is launched, it is read as its own install location.
    let got = in_tree(&tree, Some(&placed), &["where"]);
    assert_eq!(got["place"]["runs_from"], json!(true));
    assert_eq!(in_tree(&tree, None, &["providers"])["value"], json!([place]));
    // If it is installed, do nothing. For an install location placed by hand (a name with v removed), if the pin stays
    // at the version with v, `mise install` regards it as not installed and goes to fetch it (it fails because it does
    // not go out to the network; `mise where` can look it up. Measured 2026-10-01, mise 2026.8.10). Here the pin is
    // rewritten to a version without v, and the answer for the installed case is checked (sync --to
    // and init look at the install location first in `pin::mise::ensure_installed`, so they do not call mise install). The pin is written by hand (`__pin write` writes it normalized to have v).
    write(&tree.root, CONF_D, &format!("[tools]\n\"{TOOL}\" = \"0.0.0\"\n"));
    assert_eq!(
        in_tree(&tree, None, &["install"]),
        json!({"value": true, "reason": ""}),
        "nothing is done when already installed"
    );
}

#[test]
fn where_and_install_name_the_pinned_version() {
    // Where_place and install, when not given a version (used by the session-start notice,
    // version, install and doctor), pass the pinned conf.d version to mise explicitly (without a version, mise resolves
    // the versions of all tools in the clone and goes out). The fake mise records the arguments it receives and exits
    // with 1.
    let calls = |label: &str, conf: Option<&str>, args: &[&str]| -> Vec<String> {
        let scratch = Scratch::new(label);
        let fakebin = scratch.path.join("bin");
        fs::create_dir_all(&fakebin).unwrap();
        let record = scratch.path.join("calls.txt");
        write_exec(
            &fakebin.join("mise"),
            &format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 1\n", record.display()),
        );
        let tree = git_tree(&scratch, &[("README.md", "# probe\n")]);
        if let Some(body) = conf {
            write(&tree, CONF_D, body);
        }
        let path = format!("{}:/usr/bin:/bin", fakebin.display());
        let done = run_isolated(&tree, args, &[("PATH", path)]);
        assert!(done.status.success(), "{label}: {}", text(&done.stderr));
        fs::read_to_string(&record)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    };
    let line = |value: &str| format!("[tools]\n\"{TOOL}\" = {value}\n");
    // Failing example: in a clone that has a pin, where and install get the conf.d version attached (a table form is
    // also the same version as read_version).
    for (label, conf, want) in [
        ("pin-spec-string", line("\"v1.2.3\""), "v1.2.3"),
        ("pin-spec-table", line("{ version = \"v1.1.0\" }"), "v1.1.0"),
    ] {
        assert_eq!(
            calls(label, Some(&conf), &["__pin", "where"]),
            [format!("where {TOOL}@{want}")],
            "{label}: where"
        );
        assert_eq!(
            calls(label, Some(&conf), &["__pin", "install"]),
            [format!("install {TOOL}@{want}")],
            "{label}: install"
        );
    }
    // If a version is given, that version is used instead of the conf.d version (the form of sync --to and init).
    assert_eq!(
        calls(
            "pin-spec-given",
            Some(&line("\"v1.2.3\"")),
            &["__pin", "where", "v9.9.9"]
        ),
        [format!("where {TOOL}@v9.9.9")]
    );
    // Passing example: a clone where conf.d is absent, the tool's line is absent, or the value is empty or contains
    // whitespace gets no version attached (the same result as the bootstrap).
    for (label, conf) in [
        ("pin-spec-none", None),
        (
            "pin-spec-other",
            Some("[tools]\n\"github:example/other\" = \"v1.2.3\"\n".to_string()),
        ),
        ("pin-spec-empty", Some(line("\"\""))),
        ("pin-spec-space", Some(line("\"v1.2.3 x\""))),
    ] {
        assert_eq!(
            calls(label, conf.as_deref(), &["__pin", "where"]),
            [format!("where {TOOL}")],
            "{label}"
        );
    }
}

#[test]
fn a_location_without_the_executable_is_installed_again() {
    // mise counts such a directory as installed, so a plain install changes nothing (the same repair as the bootstrap's
    // install). The fake mise answers `where` with `place`, and records what it is called with.
    let calls = |label: &str, mode: Option<u32>| -> Vec<String> {
        let scratch = Scratch::new(label);
        let fakebin = scratch.path.join("bin");
        let place = scratch.path.join("place");
        fs::create_dir_all(&fakebin).unwrap();
        fs::create_dir_all(&place).unwrap();
        if let Some(mode) = mode {
            write_exec(&place.join("harness"), "#!/bin/sh\n");
            fs::set_permissions(place.join("harness"), fs::Permissions::from_mode(mode)).unwrap();
        }
        let record = scratch.path.join("calls.txt");
        write_exec(
            &fakebin.join("mise"),
            &format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\n[ \"$1\" != where ] || echo '{}'\n",
                record.display(),
                place.display()
            ),
        );
        let tree = git_tree(&scratch, &[("README.md", "# probe\n")]);
        let path = format!("{}:/usr/bin:/bin", fakebin.display());
        let done = run_isolated(&tree, &["__pin", "ensure", "v1.2.3"], &[("PATH", path)]);
        assert!(done.status.success(), "{label}: {}", text(&done.stderr));
        fs::read_to_string(&record)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect()
    };
    let found = format!("where {TOOL}@v1.2.3");
    let forced = format!("install --force {TOOL}@v1.2.3");
    for (label, mode) in [("ensure-missing", None), ("ensure-mode", Some(0o644))] {
        assert_eq!(calls(label, mode), [found.clone(), forced.clone()], "{label}");
    }
    // Passing example: a location with an executable is not installed again.
    assert_eq!(calls("ensure-present", Some(0o755)), [found]);
}

#[test]
fn pinned_where_stays_inside_with_closed_mise() {
    // A clone that declares a tool that is not installed as latest. `mise where` without a version
    // tries to go out, but where_place, which is not given a version, and the session-start notice that uses it state
    // the conf.d version explicitly, so they do not go out. Outgoing requests are directed to a proxy that only counts
    // connections and closes them immediately (nothing goes outside the machine).
    let Some(mise) = ClosedMise::new("pin-online") else {
        eprintln!("no mise, so the set of where with an explicit version is not run");
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.0");
    mise.install("v0.0.0");
    write(
        &tree.root,
        ".config/mise.toml",
        "[tools]\n\"github:jqlang/jq\" = \"latest\"\n",
    );
    let proxy = CountingProxy::start();
    let env = mise.online_env(&proxy.url);
    let run = |program: &Path, args: &[&str], stdin: &str| {
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(&tree.root)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA)
            .envs(env.iter().map(|(key, value)| (key, value)))
            .env("XDG_RUNTIME_DIR", mise.scratch.path.join("runtime"));
        common::output_with_input(&mut command, stdin.as_bytes())
    };
    // Failing example: where without a version tries to go out (if it is 0, mise no longer resolves this tool's
    // version, so switch to another tool that goes out).
    run(&mise.mise, &["where", TOOL], "");
    let reached = proxy.settled();
    assert!(
        reached > 0,
        "where without a version does not try to go out (0 connections to the counting proxy)"
    );
    // Passing example: where_place, which is not given a version, looks up the install location and does not go out.
    let done = run(&common::bin(), &["__pin", "where"], "");
    let got = json_of(&done);
    assert_eq!(got["where"]["reason"], json!(""), "{got}");
    assert_eq!(proxy.settled() - reached, 0, "where_place tried to go out");
    // Passing example: session-start (the notice of whether it runs in the install location of the pinned version) does
    // not go out either.
    let payload = json!({"cwd": tree.root.display().to_string()}).to_string();
    let done = run(&common::bin(), &["hook", "session-start"], &payload);
    assert!(done.status.success(), "session-start failed: {}", text(&done.stderr));
    let told = json_of(&done)["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(
        told.contains("は、この clone が固定したバージョン（v0.0.0・ディレクトリ "),
        "session-start does not print the notice of the pinned version: {told}"
    );
    assert_eq!(proxy.settled() - reached, 0, "session-start tried to go out");
}

#[test]
fn mise_children_get_versions_host_off() {
    // Even if the caller's environment has true, the mise that harness launches receives MISE_USE_VERSIONS_HOST=false
    // (this stops queries to mise's aggregation destination). The fake mise records the value it
    // receives and exits with 1.
    let scratch = Scratch::new("pin-versions-host");
    let fakebin = scratch.path.join("bin");
    fs::create_dir_all(&fakebin).unwrap();
    let record = scratch.path.join("versions-host.txt");
    let fake = fakebin.join("mise");
    write_exec(
        &fake,
        &format!(
            "#!/bin/sh\necho \"${{MISE_USE_VERSIONS_HOST-unset}}\" >> '{}'\nexit 1\n",
            record.display()
        ),
    );
    let tree = git_tree(&scratch, &[("README.md", "# probe\n")]);
    let path = format!("{}:/usr/bin:/bin", fakebin.display());
    let env = [("PATH", path), ("MISE_USE_VERSIONS_HOST", "true".to_string())];
    // Passing example: the mise for latest (automatic upgrade) and for install (the install of sync --to and init) both
    // receive false.
    for args in [["__pin", "latest"], ["__pin", "install"]] {
        let done = run_isolated(&tree, &args, &env);
        assert!(done.status.success(), "{args:?}: {}", text(&done.stderr));
    }
    assert_eq!(fs::read_to_string(&record).unwrap(), "false\nfalse\n");
    // Failing example: if the same fake mise is launched without going through harness, the caller's value is recorded
    // (the record is looking at the variable).
    let direct = std::process::Command::new(&fake)
        .env("MISE_USE_VERSIONS_HOST", "true")
        .status()
        .unwrap();
    assert_eq!(direct.code(), Some(1));
    assert_eq!(fs::read_to_string(&record).unwrap(), "false\nfalse\ntrue\n");
}

#[test]
fn a_cloud_session_installs_a_named_version_through_the_versions_host() {
    // In a cloud session api.github.com answers only for the attached repositories: the install of a version of the
    // harness asks the versions host and reads no settings. The fake mise records the two variables with each call.
    let run = |label: &str, conf: Option<&str>, remote: Option<&str>, call: &str| -> Vec<String> {
        let scratch = Scratch::new(label);
        let fakebin = scratch.path.join("bin");
        fs::create_dir_all(&fakebin).unwrap();
        let record = scratch.path.join("calls.txt");
        write_exec(
            &fakebin.join("mise"),
            &format!(
                "#!/bin/sh\necho \"$MISE_USE_VERSIONS_HOST ${{MISE_NO_CONFIG-unset}} $*\" >> '{}'\nexit 1\n",
                record.display()
            ),
        );
        let tree = git_tree(&scratch, &[("README.md", "# probe\n")]);
        if let Some(body) = conf {
            write(&tree, CONF_D, body);
        }
        let mut env = vec![("PATH", format!("{}:/usr/bin:/bin", fakebin.display()))];
        env.extend(remote.map(|value| ("CLAUDE_CODE_REMOTE", value.to_string())));
        let done = run_isolated(&tree, &["__pin", call], &env);
        assert!(done.status.success(), "{label}: {}", text(&done.stderr));
        fs::read_to_string(&record)
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    };
    let pinned = format!("[tools]\n\"{TOOL}\" = \"v1.2.3\"\n");
    assert_eq!(
        run("pin-cloud", Some(&pinned), Some("true"), "install"),
        [format!("true 1 install {TOOL}@v1.2.3")]
    );
    // Failing examples: outside a cloud session, and for a lookup, the host stays off. Without a version mise would
    // need the settings to resolve one, so the host stays off there too.
    assert_eq!(
        run("pin-local", Some(&pinned), None, "install"),
        [format!("false unset install {TOOL}@v1.2.3")]
    );
    assert_eq!(
        run("pin-cloud-where", Some(&pinned), Some("true"), "where"),
        [format!("false unset where {TOOL}@v1.2.3")]
    );
    assert_eq!(
        run("pin-cloud-unpinned", None, Some("true"), "install"),
        [format!("false unset install {TOOL}")]
    );
}
