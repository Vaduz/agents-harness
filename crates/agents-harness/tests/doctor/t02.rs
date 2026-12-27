//! T02 Loading the settings.

use super::support::*;
use crate::common::*;

#[test]
fn t02_catches_unknown_keys() {
    let scratch = Scratch::new("doctor-t02");
    let body = template(&scratch);
    let rows = doctor(&git_tree(&scratch, &[(CONFIG, &body)]));
    assert_eq!(cells(&rows, "T02"), [PASS, PASS, PASS], "{}", evidence(&rows, "T02"));
    // In a derived clone the decision tables are not delivered, so they are not run, and the fact that they were not run
    // is shown.
    assert!(evidence(&rows, "T02")["casesNotRun"].is_string());
    let other = Scratch::new("doctor-t02-unknown");
    let rows = doctor(&git_tree(&other, &[(CONFIG, "[docs]\nno_such_key = 1\n")]));
    assert_eq!(cell(&rows, "T02", "invocation"), FAIL);
    assert_eq!(strings(&evidence(&rows, "T02")["unknownKeys"]), ["docs.no_such_key"]);
}

#[test]
fn t02_knows_the_keys_of_the_watch_section_and_no_others() {
    // Passing example: the keys the template shows for `[watch]` are read. Failing examples: a key of the section that is not in the list (a
    // misspelling, and `restart_paths`, which belongs to a server entry and not to the section itself) is reported by its path.
    let known = Scratch::new("doctor-t02-watch");
    let rows = doctor(&git_tree(
        &known,
        &[(
            CONFIG,
            "[watch]\nlog_dir = \"log\"\npull = false\ntools = true\ntools_auto_update = true\ntool_repos = []\ngithub_api = \"https://api.github.com\"\nservices = true\nservice_pages = []\nssh_agent = true\nquota = true\nquota_session = false\nquota_session_at = []\nquota_session_cwd = \"\"\nquota_session_claude = \"\"\nquota_session_claude_at = []\nquota_session_codex = \"\"\nquota_session_codex_at = []\npull_branch = \"main\"\npull_remote = \"\"\npull_blocked = []\npull_dependency_paths = []\n\n[[watch.after_pull]]\nlabel = \"cron\"\ncommand = \"make\"\nargs = [\"cron\"]\nrun_on = [\"cron/schedule.json\"]\n\n[[watch.servers]]\nid = \"web\"\nscript = \"dev\"\nbuild = \"build\"\nrestart_paths = [\"web/\"]\n\n[[watch.servers]]\nid = \"api\"\nstart = [\"systemctl\", \"start\", \"api\"]\nstop = [\"systemctl\", \"stop\", \"api\"]\nprobe = [\"systemctl\", \"is-active\", \"api\"]\n",
        )],
    ));
    assert_eq!(cells(&rows, "T02"), [PASS, PASS, PASS], "{}", evidence(&rows, "T02"));
    // The rows of an array of tables are looked into: a misspelling inside one is reported with its row number (counted from 1), the rows next to it are not.
    let rowed = Scratch::new("doctor-t02-watch-rows");
    let rows = doctor(&git_tree(
        &rowed,
        &[(
            CONFIG,
            "[watch]\n\n[[watch.servers]]\nid = \"web\"\nscript = \"dev\"\n\n[[watch.servers]]\nid = \"api\"\nscript = \"dev\"\nrestart_pathes = [\"x/\"]\n\n[[watch.after_pull]]\ncommand = \"make\"\nrun = true\n",
        )],
    ));
    assert_eq!(cell(&rows, "T02", "invocation"), FAIL, "{}", evidence(&rows, "T02"));
    assert_eq!(
        strings(&evidence(&rows, "T02")["unknownKeys"]),
        ["watch.after_pull[1].run", "watch.servers[2].restart_pathes"]
    );
    for key in ["no_such_key", "restart_paths", "logdir"] {
        let other = Scratch::new("doctor-t02-watch-unknown");
        let rows = doctor(&git_tree(&other, &[(CONFIG, &format!("[watch]\n{key} = \"x\"\n"))]));
        assert_eq!(cell(&rows, "T02", "invocation"), FAIL, "{key}");
        assert_eq!(
            strings(&evidence(&rows, "T02")["unknownKeys"]),
            [format!("watch.{key}")],
            "{key}"
        );
    }
}

#[test]
fn t02_reports_every_wrong_typed_value_and_the_same_row_each_time() {
    // The warning of T02 does not depend on which sections the other items have read by then (they run in parallel).
    // Failing example: wrong types in 4 sections give `installed` fail, with all 4 keys in the warning, in every run, and the row is the
    // same in every run. Passing example: the same sections with the right types give pass and an empty warning.
    let bad = Scratch::new("doctor-t02-types");
    let tree = git_tree(
        &bad,
        &[(
            CONFIG,
            "[coverage]\nenabled = \"yes\"\n[docs]\nenabled = 3\n[guard]\nname = 5\n[linters]\nskip = 7\n",
        )],
    );
    let mut first: Option<([String; 3], serde_json::Value)> = None;
    for run in 0..6 {
        let rows = doctor(&tree);
        let warning = evidence(&rows, "T02")["warning"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        for key in ["guard.name", "linters.skip", "coverage.enabled", "docs.enabled"] {
            assert!(warning.contains(key), "run {run}: {key} is missing from: {warning}");
        }
        assert_eq!(cell(&rows, "T02", "installed"), FAIL, "run {run}: {warning}");
        let this = (cells(&rows, "T02"), evidence(&rows, "T02").clone());
        match &first {
            None => first = Some(this),
            Some(first) => assert_eq!(*first, this, "run {run} differs from the first run"),
        }
    }
    let good = Scratch::new("doctor-t02-types-good");
    let rows = doctor(&git_tree(
        &good,
        &[(
            CONFIG,
            "[coverage]\nenabled = true\n[docs]\nenabled = true\n[guard]\nname = \"x\"\n[linters]\nskip = [\"a\"]\n",
        )],
    ));
    assert_eq!(cells(&rows, "T02"), [PASS, PASS, PASS], "{}", evidence(&rows, "T02"));
    assert_eq!(evidence(&rows, "T02")["warning"], "");
}
