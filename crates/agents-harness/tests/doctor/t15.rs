//! T15 The lag of the agent CLIs.

use super::support::*;
use crate::common::*;

/// What `t15_run` saw: the rows, the output for people, and the name the CLI is called by.
struct T15Run {
    rows: Rows,
    people: String,
    command: String,
}

/// Runs `doctor` on a `T15Tree` (see there).
fn t15_run(label: &str, watch: &dyn Fn(&str) -> String, output: Option<&str>) -> T15Run {
    let tree = T15Tree::new(label, watch, output, None);
    let env = [("TMPDIR", tree.tmp.display().to_string())];
    let json = run_isolated(&tree.root, &["doctor", "--json"], &env);
    let people = run_isolated(&tree.root, &["doctor"], &env);
    T15Run {
        rows: rows_of(&json),
        people: text(&people.stdout),
        command: tree.command.clone(),
    }
}

#[test]
fn t15_is_disabled_when_the_tools_are_off() {
    // Passing example: `[watch] tools = false` is disabled (the 3 cells are not checked), with the reason.
    let T15Run { rows, people, .. } = t15_run("off", &|_| "[watch]\ntools = false\n".to_string(), Some("2.1.236"));
    assert_eq!(cells(&rows, "T15"), [UNCHECKED, UNCHECKED, UNCHECKED]);
    assert_eq!(state(&rows, "T15"), "disabled");
    let reason = evidence(&rows, "T15")["reason"].as_str().unwrap_or("").to_string();
    assert!(!reason.is_empty());
    // The reason is in the brackets of the row itself. A failing example: a line of its own that starts with the heading
    // of the reason under the row.
    let line = people
        .lines()
        .find(|line| line.split_whitespace().nth(2) == Some("T15"))
        .expect("T15 row");
    assert!(line.ends_with(&format!("[disabled: {reason}]")), "{line}");
    assert!(
        !people.lines().any(|line| line.trim_start().starts_with("理由")),
        "{people}"
    );
}

#[test]
fn t15_shows_a_lag_as_a_note_on_a_pass_and_does_not_fail() {
    // Failing example: the CLI is behind (2.1.236 against 2.1.237). The row is pass, with a note that says what is out and what to run, and the note
    // is on the line for people. No cell of the row is fail, which is all that the exit code follows (every clone these tests build has other items that
    // fail, so the exit code itself cannot tell; the exit code is 1 only when a fail cell exists, which `json_rows_are_sorted_and_exit_code_follows_fail` holds).
    let (api, requests) = serve_latest("v2.1.237");
    let T15Run {
        rows, people, command, ..
    } = t15_run(
        "behind",
        &|command| t15_watch(command, &api),
        Some("2.1.236 (Claude Code)"),
    );
    assert_eq!(cells(&rows, "T15"), [PASS, PASS, PASS], "{}", evidence(&rows, "T15"));
    let note = cell(&rows, "T15", "remediation");
    assert!(note.contains("2.1.236 → 2.1.237") && note.contains("update"), "{note}");
    assert!(people.contains("2.1.236 → 2.1.237"), "{people}");
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["standing"], "behind");
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["latest"], "2.1.237");
    // Both runs of `doctor` (the JSON one and the one for people) come out of one request: the second is answered from the cache file.
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Passing example: the same version has no note.
    let (api, _) = serve_latest("v2.1.236");
    let T15Run {
        rows, people, command, ..
    } = t15_run(
        "current",
        &|command| t15_watch(command, &api),
        Some("2.1.236 (Claude Code)"),
    );
    assert_eq!(cells(&rows, "T15"), [PASS, PASS, PASS]);
    assert_eq!(cell(&rows, "T15", "remediation"), "");
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["standing"], "current");
    assert!(!people.contains("→ 2.1.236"), "{people}");
}

#[test]
fn t15_names_an_entry_of_tool_repos_that_was_left_out_and_changes_no_cell() {
    // Failing example: an entry that is not `<command>=<owner>/<repo>` beside a valid one is named in the note, whether or not a CLI to watch is on PATH.
    // Passing example (no entry left out, no note) is the "current" run of the test above.
    let (api, _) = serve_latest("v2.1.236");
    let with_wrong = |command: &str| {
        format!("[watch]\ntool_repos = [\"{command}=owner/fake\", \"claude\"]\ngithub_api = \"{api}\"\n")
    };
    let T15Run { rows, people, .. } = t15_run("dropped", &with_wrong, Some("2.1.236"));
    assert_eq!(cells(&rows, "T15"), [PASS, PASS, PASS], "{}", evidence(&rows, "T15"));
    let note = cell(&rows, "T15", "remediation");
    assert!(
        note.contains("\"claude\"") && note.contains("<command>=<owner>/<repo>"),
        "{note}"
    );
    assert!(people.contains("<command>=<owner>/<repo>"), "{people}");
    let gone = |_: &str| "[watch]\ntool_repos = [\"no-such-cli-here=owner/fake\", \"claude\"]\n".to_string();
    let T15Run { rows, .. } = t15_run("dropped-none-on-path", &gone, None);
    assert_eq!(cells(&rows, "T15"), [MISSING, MISSING, MISSING]);
    let note = cell(&rows, "T15", "remediation");
    assert!(note.contains("\"claude\""), "{note}");
}

#[test]
fn t15_does_not_check_the_configured_cell_when_the_two_cannot_be_ranked_or_the_latest_is_out_of_reach() {
    // Failing example 1: a version with a place too large to rank (it does not fit in u64) cannot be ranked against the latest Release, so the cell is
    // not checked (null), with the reason; the item stays implemented because the cell is left out of the state. (What the readers dig out of the output and the tag always looks like a version, so a number that overflows is how this is reached.)
    let (api, _) = serve_latest("v9.9.9");
    let T15Run { rows, command, .. } = t15_run(
        "unrankable",
        &|command| t15_watch(command, &api),
        Some("99999999999999999999999.1.0"),
    );
    assert_eq!(
        cell(&rows, "T15", "configured"),
        UNCHECKED,
        "{}",
        evidence(&rows, "T15")
    );
    assert_eq!(state(&rows, "T15"), "implemented");
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["standing"], "unrankable");
    assert!(evidence(&rows, "T15")["notCheckedHere"]["configured"].is_string());
    // Failing example 2: GitHub cannot be reached (the address refuses every connection), so the configured cell is not checked (null), with the reason; the installed version is still read.
    // The address is not a fixed port: on the WSL2 machine it was measured on (2026-12-27), a connect to 127.0.0.1:1 was not refused and waited out the time limit of the request (→ `RefusedAddress`).
    let refused = RefusedAddress::take();
    let T15Run { rows, command, .. } = t15_run("offline", &|command| t15_watch(command, &refused.url), Some("2.1.236"));
    assert_eq!(
        cells(&rows, "T15"),
        [UNCHECKED, PASS, PASS],
        "{}",
        evidence(&rows, "T15")
    );
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["version"], "2.1.236");
    let error = evidence(&rows, "T15")["tools"][&command]["latestError"]
        .as_str()
        .expect("why GitHub was not read");
    assert!(!error.contains("タイムアウト"), "{error}");
    assert!(evidence(&rows, "T15")["notCheckedHere"]["configured"].is_string());
    assert!(!cell(&rows, "T15", "remediation").is_empty());
    // Failing example 3: GitHub takes the connection and never answers (a listener nobody accepts from), so the request waits out its time limit. It is the other way not to be reached: the cell is not checked all the same, and the reason says it timed out.
    let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
    let api = format!("http://{}", silent.local_addr().expect("address"));
    let tree = T15Tree::new("no-answer", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    let (rows, _) = tree.doctor(&[]);
    assert_eq!(
        cells(&rows, "T15"),
        [UNCHECKED, PASS, PASS],
        "{}",
        evidence(&rows, "T15")
    );
    let error = evidence(&rows, "T15")["tools"][&tree.command]["latestError"]
        .as_str()
        .expect("why GitHub was not read");
    assert!(error.contains("タイムアウト"), "{error}");
    assert!(evidence(&rows, "T15")["notCheckedHere"]["configured"].is_string());
}

#[test]
fn t15_does_not_fail_for_a_cli_that_is_not_there_but_fails_for_one_that_prints_no_version() {
    // Failing example 1: a CLI that is not on PATH (a CI runner) is not counted: no CLI is left to check, so the item is
    // missing (all 3 cells; exit code 0, not partial, because the CLIs a machine happens to have are not a gap of the
    // repository), and GitHub is not asked about it.
    let (api, requests) = serve_latest("v1.0.0");
    let T15Run { rows, command, .. } = t15_run("absent", &|command| t15_watch(command, &api), None);
    assert_eq!(
        cells(&rows, "T15"),
        [MISSING, MISSING, MISSING],
        "{}",
        evidence(&rows, "T15")
    );
    assert_eq!(state(&rows, "T15"), "missing");
    assert_eq!(evidence(&rows, "T15")["tools"][&command]["onPath"], false);
    assert!(!cell(&rows, "T15", "remediation").is_empty());
    assert_eq!(
        requests.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "GitHub was asked about a CLI that is not there"
    );
    // The default tools (claude and codex) on a PATH that has neither: the same.
    let (api, requests) = serve_latest("v1.0.0");
    let T15Run { rows, .. } = t15_run("default", &|_| format!("[watch]\ngithub_api = \"{api}\"\n"), None);
    assert_eq!(cells(&rows, "T15"), [MISSING, MISSING, MISSING]);
    assert_eq!(requests.load(std::sync::atomic::Ordering::SeqCst), 0);
    // Failing example 2: a CLI that is there but prints no version is fail in the invocation cell, with what to do.
    let (api, _) = serve_latest("v1.0.0");
    let T15Run { rows, .. } = t15_run("silent", &|command| t15_watch(command, &api), Some("oops"));
    assert_eq!(cell(&rows, "T15", "invocation"), FAIL, "{}", evidence(&rows, "T15"));
    assert!(!cell(&rows, "T15", "remediation").is_empty());
}

#[test]
fn t15_asks_github_once_in_ten_minutes_however_many_times_doctor_runs() {
    use std::sync::atomic::Ordering;
    let Recorder {
        address: api,
        count: requests,
        ..
    } = serve_recording(github_reply("200 OK", "", r#"{"tag_name":"v2.1.237"}"#));
    let tree = T15Tree::new("once", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    assert!(tree.cache().is_none());
    // Failing example: the first run has to ask, and leaves the answer and when it asked in the cache file.
    let (first, _) = tree.doctor(&[]);
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert_eq!(evidence(&first, "T15")["tools"][&tree.command]["latest"], "2.1.237");
    let cache = tree.cache().expect("the cache file");
    assert!(cache["lastAskedAtMs"].as_i64().unwrap_or(0) > 0, "{cache}");
    assert_eq!(cache["releases"]["owner/fake"]["latest"], "2.1.237");
    // Passing example: more runs, each a new process, ask nothing and give the same answer.
    for _ in 0..3 {
        let (rows, _) = tree.doctor(&[]);
        assert_eq!(evidence(&rows, "T15")["tools"][&tree.command]["latest"], "2.1.237");
        assert_eq!(evidence(&rows, "T15")["tools"][&tree.command]["standing"], "behind");
    }
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}

#[test]
fn t15_in_two_repositories_on_one_machine_asks_github_once() {
    use std::sync::atomic::Ordering;
    let Recorder {
        address: api,
        count: requests,
        ..
    } = serve_recording(github_reply("200 OK", "", r#"{"tag_name":"v2.1.237"}"#));
    let first = T15Tree::new("machine-a", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    first.doctor(&[]);
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    // Passing example: another repository (another root, another name) on the same machine reads the answer the first one left.
    let second =
        T15Tree::new("machine-b", &|command| t15_watch(command, &api), Some("2.1.236"), None).on_the_machine_of(&first);
    let (rows, _) = second.doctor(&[]);
    assert_eq!(evidence(&rows, "T15")["tools"][&second.command]["latest"], "2.1.237");
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    // Failing example: a repository that names another API does not read it, and asks that API.
    let Recorder {
        address: other_api,
        count: other_requests,
        ..
    } = serve_recording(github_reply("200 OK", "", r#"{"tag_name":"v9.9.9"}"#));
    let third = T15Tree::new(
        "machine-c",
        &|command| t15_watch(command, &other_api),
        Some("2.1.236"),
        None,
    )
    .on_the_machine_of(&first);
    let (rows, _) = third.doctor(&[]);
    assert_eq!(evidence(&rows, "T15")["tools"][&third.command]["latest"], "9.9.9");
    assert_eq!(other_requests.load(Ordering::SeqCst), 1);
}

#[test]
fn t15_waits_out_a_back_off_that_another_run_saw() {
    use std::sync::atomic::Ordering;
    let reset = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
        + 3600;
    let Recorder {
        address: api,
        count: requests,
        ..
    } = serve_recording(github_reply(
        "403 Forbidden",
        &format!("x-ratelimit-reset: {reset}\r\n"),
        "{}",
    ));
    let tree = T15Tree::new("backoff", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    let (first, _) = tree.doctor(&[]);
    // The first run is told to wait: the configured cell is not checked (null), with the reason, and the end of the wait
    // is in the cache file.
    assert_eq!(
        cell(&first, "T15", "configured"),
        UNCHECKED,
        "{}",
        evidence(&first, "T15")
    );
    assert!(
        evidence(&first, "T15")["tools"][&tree.command]["latestError"]
            .as_str()
            .is_some_and(|reason| reason.contains("403"))
    );
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    let cache = tree.cache().expect("the cache file");
    assert_eq!(
        cache["blockedUntilMs"].as_i64(),
        Some(i64::try_from(reset).unwrap() * 1000)
    );
    // Failing example: a later run in another process asks nothing during the wait, and says that it is waiting.
    let (second, _) = tree.doctor(&[]);
    assert_eq!(requests.load(Ordering::SeqCst), 1);
    assert_eq!(cell(&second, "T15", "configured"), UNCHECKED);
    assert!(evidence(&second, "T15")["tools"][&tree.command]["latestError"].is_string());
}

#[test]
fn t15_sends_a_token_when_there_is_one_and_never_prints_or_keeps_it() {
    let ok = github_reply("200 OK", "", r#"{"tag_name":"v2.1.237"}"#);
    let header =
        |seen: &std::sync::Mutex<Vec<String>>| -> String { seen.lock().unwrap().join("\n").to_ascii_lowercase() };
    // Passing example 1: GITHUB_TOKEN in the environment goes out as a bearer header, and the token is in no output of `doctor` and not in the cache file.
    let Recorder { address: api, seen, .. } = serve_recording(ok.clone());
    let tree = T15Tree::new("token-env", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    let (_, printed) = tree.doctor(&[("GITHUB_TOKEN", "fake-env-token")]);
    assert!(
        header(&seen).contains("authorization: bearer fake-env-token"),
        "{}",
        header(&seen)
    );
    assert!(!printed.contains("fake-env-token"), "{printed}");
    assert!(!tree.cache().expect("cache").to_string().contains("fake-env-token"));
    // Passing example 2: without the variable, `gh auth token` is asked (a fake `gh` on PATH); the variable wins when both are there.
    let gh = "[ \"$1 $2\" = \"auth token\" ] && echo fake-gh-token";
    let Recorder { address: api, seen, .. } = serve_recording(ok.clone());
    let tree = T15Tree::new(
        "token-gh",
        &|command| t15_watch(command, &api),
        Some("2.1.236"),
        Some(gh),
    );
    let (_, printed) = tree.doctor(&[]);
    assert!(
        header(&seen).contains("authorization: bearer fake-gh-token"),
        "{}",
        header(&seen)
    );
    assert!(!printed.contains("fake-gh-token"), "{printed}");
    let Recorder { address: api, seen, .. } = serve_recording(ok.clone());
    let tree = T15Tree::new(
        "token-both",
        &|command| t15_watch(command, &api),
        Some("2.1.236"),
        Some(gh),
    );
    tree.doctor(&[("GITHUB_TOKEN", "fake-env-token")]);
    assert!(header(&seen).contains("bearer fake-env-token") && !header(&seen).contains("fake-gh-token"));
    // Failing examples: no variable and no `gh`, or a `gh` that fails, send no Authorization header at all.
    let Recorder { address: api, seen, .. } = serve_recording(ok.clone());
    let tree = T15Tree::new("token-none", &|command| t15_watch(command, &api), Some("2.1.236"), None);
    tree.doctor(&[]);
    assert!(
        !seen.lock().unwrap().is_empty() && !header(&seen).contains("authorization"),
        "{}",
        header(&seen)
    );
    let Recorder { address: api, seen, .. } = serve_recording(ok.clone());
    let tree = T15Tree::new(
        "token-gh-fails",
        &|command| t15_watch(command, &api),
        Some("2.1.236"),
        Some("echo not logged in >&2; exit 1"),
    );
    tree.doctor(&[]);
    assert!(
        !seen.lock().unwrap().is_empty() && !header(&seen).contains("authorization"),
        "{}",
        header(&seen)
    );
    // Failing example: `github_api` comes from the repository's own settings, so a token is not sent to an address that is not GitHub's or this machine's
    // (`localhost` is the name of this machine but not one of the addresses a token may go to), and `gh` is not even run.
    let Recorder { address: api, seen, .. } = serve_recording(ok);
    let named = api.replace("127.0.0.1", "localhost");
    let tree = T15Tree::new(
        "token-elsewhere",
        &|command| t15_watch(command, &named),
        Some("2.1.236"),
        Some("touch gh-ran; echo fake-gh-token"),
    );
    let (_, printed) = tree.doctor(&[("GITHUB_TOKEN", "fake-env-token")]);
    assert!(
        !seen.lock().unwrap().is_empty(),
        "the server was not reached: {printed}"
    );
    assert!(
        !header(&seen).contains("authorization") && !header(&seen).contains("fake-"),
        "{}",
        header(&seen)
    );
    assert!(!tree.root.join("gh-ran").exists());
}

/// Runs `doctor --json` on a clone that watches `claude` (a fake that prints `claude`), `codex` (a fake that prints `codex`, or no
/// such file) and a third CLI that is never there, against the API at `api`.
fn t15_three(label: &str, api: &str, claude: &str, codex: Option<&str>) -> (Rows, [String; 3]) {
    let watch = |command: &str| {
        let second = command.replace("fake-claude", "fake-codex");
        let third = command.replace("fake-claude", "fake-gone");
        format!(
            "[watch]\ntool_repos = [\"{command}=owner/one\", \"{second}=owner/two\", \"{third}=owner/three\"]\ngithub_api = \"{api}\"\n"
        )
    };
    let tree = T15Tree::new(label, &watch, Some(claude), None);
    if let Some(output) = codex {
        fake_bin(&tree.bin.path, "fake-codex", &format!("echo '{output}'"));
    }
    let names = [
        tree.command.clone(),
        tree.command.replace("fake-claude", "fake-codex"),
        tree.command.replace("fake-claude", "fake-gone"),
    ];
    let env = [("TMPDIR", tree.tmp.display().to_string())];
    (rows_of(&run_isolated(&tree.root, &["doctor", "--json"], &env)), names)
}

#[test]
fn t15_lists_the_conditions_of_each_cli_that_is_on_path_and_none_for_one_that_is_not() {
    // Passing example: two CLIs on PATH that are current list, each, the version and the comparison (4 conditions) besides the
    // shared one of the three cells (3 conditions), all "pass"; the third CLI, which is not on PATH, has none and changes no cell.
    // The document's conditions are the row's (`assert_listed_conditions`; the ones with `<command>` are a set known only at run
    // time, shown here as many as the CLIs). Failing examples, each with only its own condition not "pass": a CLI that prints
    // no version (its version condition fails with the error, it has no comparison, and the configured cell stays "pass"), a CLI
    // that cannot be ranked or whose latest Release is out of reach (the comparison is not checked, with the reason), and no CLI
    // on PATH (the shared condition is `missing` in the three cells).
    let (api, _) = serve_latest("v1.0.0");
    let (rows, names) = t15_three("conditions-pass", &api, "1.0.0", Some("1.0.0"));
    let got = results_of(&rows, "T15");
    assert_eq!(got.len(), 7, "{got:?}");
    assert!(got.iter().all(|(_, result)| result == PASS), "{got:?}");
    for name in &names[..2] {
        for suffix in ["rankable", "prints_version"] {
            assert!(
                got.iter().any(|(id, _)| *id == format!("{name}.{suffix}")),
                "{name} {suffix}"
            );
        }
    }
    assert!(!got.iter().any(|(id, _)| id.starts_with(&names[2])), "{got:?}");
    assert_eq!(cells(&rows, "T15"), [PASS, PASS, PASS]);
    assert_listed_conditions("T15", &rows, None);

    let (rows, names) = t15_three("conditions-silent", &api, "1.0.0", Some("oops"));
    let got = results_of(&rows, "T15");
    let not_pass: Vec<&(String, String)> = got.iter().filter(|(_, result)| result != PASS).collect();
    assert_eq!(not_pass, [&(format!("{}.prints_version", names[1]), FAIL.to_string())]);
    assert!(!got.iter().any(|(id, _)| *id == format!("{}.rankable", names[1])));
    assert_eq!(cells(&rows, "T15"), [PASS, PASS, FAIL]);

    let (rows, names) = t15_three(
        "conditions-unrankable",
        &api,
        "99999999999999999999999.1.0",
        Some("1.0.0"),
    );
    let not_pass: Vec<(String, String)> = results_of(&rows, "T15")
        .into_iter()
        .filter(|(_, result)| result != PASS)
        .collect();
    assert_eq!(not_pass, [(format!("{}.rankable", names[0]), UNCHECKED.to_string())]);
    assert!(condition_reason(&rows, "T15", &format!("{}.rankable", names[0])).contains("99999999999999999999999.1.0"));
    assert_eq!(cells(&rows, "T15"), [UNCHECKED, PASS, PASS]);

    let refused = RefusedAddress::take();
    let (rows, names) = t15_three("conditions-offline", &refused.url, "1.0.0", None);
    let not_pass: Vec<(String, String)> = results_of(&rows, "T15")
        .into_iter()
        .filter(|(_, result)| result != PASS)
        .collect();
    assert_eq!(not_pass, [(format!("{}.rankable", names[0]), UNCHECKED.to_string())]);
    assert!(!condition_reason(&rows, "T15", &format!("{}.rankable", names[0])).is_empty());

    let (api, _) = serve_latest("v1.0.0");
    let T15Run { rows, .. } = t15_run("conditions-absent", &|command| t15_watch(command, &api), None);
    assert_eq!(
        conditions_of(&rows, "T15"),
        CELLS
            .iter()
            .map(|cell| (cell.to_string(), format!("on_path.any.{cell}"), MISSING.to_string()))
            .collect::<Vec<_>>()
    );
    assert!(!condition_reason(&rows, "T15", "on_path.any.configured").is_empty());
    assert_eq!(cells(&rows, "T15"), [MISSING, MISSING, MISSING]);
}
