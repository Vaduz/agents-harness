//! The round an Organizer and two Workers go through: assign, report, send back, report again, accept, and the refusals the machine makes on the way, each beside the example that goes through.

use std::fs;

use crate::agent_world::{Agent, Kind, World, wait_until};
use crate::organizer_clone::{commit, events, names, organizer_clone, worker_clone};

fn json(out: &str) -> serde_json::Value {
    serde_json::from_str(out).unwrap_or_else(|err| panic!("{err}: {out}"))
}

fn row(list: &serde_json::Value, worker: u64) -> serde_json::Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|row| row["worker"] == worker)
        .cloned()
        .unwrap_or_else(|| panic!("no row for Worker {worker}: {list}"))
}

fn world_with_agents(label: &str) -> Option<(World, Agent, Agent, Agent)> {
    let mut world = World::new(label)?;
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let site3 = worker_clone(&world, &site, 3);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let worker2 = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    let worker3 = world.agent(Kind::Claude, "t", "c03d2533-aaaa-bbbb", Some("worker"), &site3);
    Some((world, organizer, worker2, worker3))
}

#[test]
fn an_assignment_is_recorded_and_told_in_one_command_and_a_second_one_is_refused() {
    let Some((world, organizer, worker2, worker3)) = world_with_agents("tasks-assign") else {
        return;
    };
    // Passing: the Worker is told (one notice line) and the record holds one `assigned` with the Worker's session and the id of the message that carried it.
    let (code, out) = organizer.run("tasks assign 656 --worker 2 --note '先に別の Issue'");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 1), "{:?}", worker2.received());
    let logged = events(&world);
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0]["event"], "assigned");
    assert_eq!(logged[0]["session"], worker2.ident());
    assert_eq!(logged[0]["note"], "先に別の Issue");
    assert_eq!(logged[0]["by"]["role"], "organizer");
    let message_id = logged[0]["message"].as_str().unwrap();
    assert!(
        world
            .messages()
            .iter()
            .any(|m| m["id"] == message_id && m["to"] == worker2.ident())
    );
    // Failing: a second Issue for the same clone, and the same Issue for another clone. Nothing is told and nothing is written.
    for (args, want) in [
        ("tasks assign 700 --worker 2", "which is not done"),
        ("tasks assign 656 --worker 3", "is held by site2"),
    ] {
        let (code, out) = organizer.run(args);
        assert_eq!(code, 1, "{args}: {out}");
        assert!(out.contains(want), "{args}: {out}");
    }
    assert_eq!(
        (events(&world).len(), worker2.received().len(), worker3.received().len()),
        (1, 1, 0)
    );
    // Passing: another Issue for the other clone.
    let (code, out) = organizer.run("tasks assign 700 --worker 3");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker3.received().len() == 1));
    // Failing: a Worker's clone cannot assign, and a Worker with no clone next to the Organizer's is refused.
    let (code, out) = worker2.run("tasks assign 800 --worker 3");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Organizer's clone"), "{out}");
    let (code, out) = organizer.run("tasks assign 800 --worker 9");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("Worker 9 has no clone"), "{out}");
    assert!(out.contains("2, 3"), "the Worker clones that exist are named: {out}");
    // --check goes through the same decisions and writes and sends nothing.
    let (code, out) = organizer.run("tasks assign 900 --worker 2 --check");
    assert_eq!(code, 1, "the refusal is the same under --check: {out}");
    assert_eq!(events(&world).len(), 2);
}

/// The refusals before a report goes through: changes that are not committed, then a commit that is on no remote, then an Issue the clone does not hold; and the report that does go through.
fn refused_until_clean_then_reported(world: &World, organizer: &Agent, worker2: &Agent) {
    let clone = world.scratch.path.join("clones/site2");
    // Failing: changes that are not committed, then a commit that is on no remote. Passing: committed and pushed.
    fs::write(clone.join("work.txt"), "x").unwrap();
    for (setup, want) in [
        (false, "changes that are not committed"),
        (true, "commits that are on no remote"),
    ] {
        if setup {
            commit(&clone, "work");
        }
        let (code, out) = worker2.run("tasks report --summary 終わった");
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(want), "{out}");
    }
    assert_eq!(names(world), ["assigned"], "a refused report writes nothing");
    crate::common::git(&clone, &["push", "-q", "origin", "main"]);
    // A report for an Issue the clone does not hold is refused even when it is clean.
    let (code, out) = worker2.run("tasks report 999 --summary 終わった");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("is Issue 656"), "{out}");
    let (code, out) = worker2.run("tasks report 656 --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(
        wait_until(|| organizer.received().len() == 1),
        "{:?}",
        organizer.received()
    );
    assert_eq!(names(world), ["assigned", "reported"]);
    assert_eq!(events(world)[1]["by"]["role"], "worker");
    assert_eq!(events(world)[1]["summary"], "終わった");
    // A second report while it is reported is refused.
    let (code, out) = worker2.run("tasks report --summary 二度目");
    assert_eq!(code, 1, "{out}");
}

#[test]
fn a_report_is_refused_until_the_clone_is_committed_and_pushed_and_then_it_is_recorded_and_told() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-report") else {
        return;
    };
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    refused_until_clean_then_reported(&world, &organizer, &worker2);
    let (code, list) = organizer.run("tasks list --json");
    assert_eq!(code, 0, "{list}");
    assert_eq!(row(&json(&list), 2)["phase"], "reported");
}

/// A report with no content (nothing after `--summary`, an empty or blank `--body-file`, an empty `--stdin`) is refused with nothing sent and nothing recorded, `--check` included; each form with content goes through.
#[test]
fn a_report_with_no_content_is_refused_and_sends_and_records_nothing_and_each_form_with_content_goes_through() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-report-empty") else {
        return;
    };
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    let clone = world.scratch.path.join("clones/site2");
    fs::write(clone.join("work.txt"), "x").unwrap();
    commit(&clone, "work");
    crate::common::git(&clone, &["push", "-q", "origin", "main"]);
    let empty = world.scratch.path.join("empty.txt");
    let blank = world.scratch.path.join("blank.txt");
    let full = world.scratch.path.join("full.txt");
    fs::write(&empty, "").unwrap();
    fs::write(&blank, " \n\n").unwrap();
    fs::write(&full, "検査は全部通った。\n").unwrap();
    // Failing: no content in any form. The clone is clean and pushed, so only the content can refuse.
    for args in [
        "tasks report".to_string(),
        "tasks report 656".to_string(),
        "tasks report --check".to_string(),
        "tasks report --stdin".to_string(),
        format!("tasks report --body-file {}", empty.display()),
        format!("tasks report --body-file {}", blank.display()),
    ] {
        let (code, out) = worker2.run(&args);
        assert_eq!(code, 1, "{args}: {out}");
        // `--stdin` is read from the terminal when the tests run in one, and that is refused with its own text.
        assert!(
            out.contains("has no content") || args.ends_with("--stdin"),
            "{args}: {out}"
        );
    }
    assert_eq!(names(&world), ["assigned"], "a refused report writes nothing");
    assert!(organizer.received().is_empty(), "{:?}", organizer.received());
    // Passing: the same with content. `--check` still sends and writes nothing.
    let (code, out) = worker2.run("tasks report --check --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&world), ["assigned"]);
    assert!(organizer.received().is_empty());
    let (code, out) = worker2.run(&format!("tasks report --body-file {}", full.display()));
    assert_eq!(code, 0, "{out}");
    assert!(
        wait_until(|| organizer.received().len() == 1),
        "{:?}",
        organizer.received()
    );
    // The notice line is all the Organizer's pane receives; the body is in the message.
    assert!(
        world
            .messages()
            .iter()
            .any(|m| m["body"].as_str().is_some_and(|body| body.contains("検査は全部通った"))),
        "{:?}",
        world.messages()
    );
    assert_eq!(names(&world), ["assigned", "reported"]);
}

/// A body that is never accepted (over 32 KiB) is refused before the send, with "nothing was sent": the advice of a failed send, to look for the message and run the command again, cannot help with it. A body under the limit goes through.
#[test]
fn a_body_over_the_limit_is_refused_before_the_send_and_one_under_it_goes_through() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-too-large") else {
        return;
    };
    let large = world.scratch.path.join("large.txt");
    let fits = world.scratch.path.join("fits.txt");
    fs::write(&large, "x".repeat(33 * 1024)).unwrap();
    fs::write(&fits, "x".repeat(1024)).unwrap();
    // Failing: the assignment with a body over the limit. Nothing is told, nothing is written, and the advice of a failed send is not printed.
    let (code, out) = organizer.run(&format!("tasks assign 656 --worker 2 --body-file {}", large.display()));
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("too large") && out.contains("Nothing was sent or recorded."),
        "{out}"
    );
    assert!(!out.contains("--record-only"), "{out}");
    assert!(events(&world).is_empty() && worker2.received().is_empty());
    // Failing: `--check` of the same assignment. Passing: `--check` of one with a body under the limit, which only plans.
    let (code, out) = organizer.run(&format!(
        "tasks assign 656 --worker 2 --body-file {} --check",
        large.display()
    ));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("too large"), "{out}");
    let (code, out) = organizer.run(&format!(
        "tasks assign 656 --worker 2 --body-file {} --check",
        fits.display()
    ));
    assert_eq!(code, 0, "{out}");
    assert!(events(&world).is_empty() && worker2.received().is_empty());
    // Passing: the same assignment with a body under it.
    let (code, out) = organizer.run(&format!("tasks assign 656 --worker 2 --body-file {}", fits.display()));
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&world), ["assigned"]);
    // Failing: the report, `--check` included.
    let clone = world.scratch.path.join("clones/site2");
    commit(&clone, "work");
    crate::common::git(&clone, &["push", "-q", "origin", "main"]);
    for check in ["", " --check"] {
        let (code, out) = worker2.run(&format!("tasks report --body-file {}{check}", large.display()));
        assert_eq!(code, 1, "{out}");
        assert!(
            out.contains("too large") && out.contains("Nothing was sent or recorded."),
            "{out}"
        );
        assert!(!out.contains("--record-only"), "{out}");
    }
    assert_eq!(names(&world), ["assigned"]);
    assert!(organizer.received().is_empty());
    // Passing: with `--record-only` nothing is sent, so the same body is not judged and the report is recorded.
    let (code, out) = worker2.run(&format!(
        "tasks report --body-file {} --record-only m-19a2c3d4e5f-0a1b2c3d",
        large.display()
    ));
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&world), ["assigned", "reported"]);
    assert!(organizer.received().is_empty());
    // Failing: `reject --check` with a body over the limit. Passing: with one under it, which only plans.
    let (code, out) = organizer.run(&format!(
        "tasks reject 656 --reason again --body-file {} --check",
        large.display()
    ));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("too large"), "{out}");
    let (code, out) = organizer.run(&format!(
        "tasks reject 656 --reason again --body-file {} --check",
        fits.display()
    ));
    assert_eq!(code, 0, "{out}");
    assert_eq!(names(&world), ["assigned", "reported"]);
}

#[test]
fn a_rejection_recorded_only_is_not_written_with_check() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-reject-check") else {
        return;
    };
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("sent: ") && out.contains("Recorded the assignment"),
        "{out}"
    );
    let clone = world.scratch.path.join("clones/site2");
    commit(&clone, "work");
    crate::common::git(&clone, &["push", "-q", "origin", "main"]);
    let (code, out) = worker2.run("tasks report --summary done");
    assert_eq!(code, 0, "{out}");
    let reject = "tasks reject 656 --reason again --record-only m-19a2c3d4e5f-0a1b2c3d";
    // Failing: with `--check` the rejection is only planned and the record is unchanged.
    let (code, out) = organizer.run(&format!("{reject} --check"));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Would write only the record: rejected"), "{out}");
    assert_eq!(names(&world), ["assigned", "reported"]);
    // Passing: the same command without `--check` adds it, and nothing is sent.
    let (code, out) = organizer.run(reject);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Recorded the rejection") && !out.contains("sent: "),
        "{out}"
    );
    assert_eq!(names(&world), ["assigned", "reported", "rejected"]);
    assert_eq!(worker2.received().len(), 1);
    let (code, out) = organizer.run("tasks assign 657 --worker 3 --record-only m-19a2c3d4e5f-0a1b2c3e");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Recorded the assignment") && !out.contains("Sent"),
        "{out}"
    );
}

#[test]
fn a_report_that_is_sent_back_goes_round_again_and_ends_in_an_accept_and_a_withdrawal_is_the_organizers_alone() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-round") else {
        return;
    };
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    refused_until_clean_then_reported(&world, &organizer, &worker2);
    // Sent back with a reason: the Worker is told, and the task is working again. Accepting what is not reported is refused.
    let (code, out) = organizer.run("tasks reject 656 --reason 判定表が足りない");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("sent: ") && out.contains("Recorded the rejection"),
        "{out}"
    );
    assert!(wait_until(|| worker2.received().len() == 2), "{:?}", worker2.received());
    let (code, list) = organizer.run("tasks list --json");
    assert_eq!(code, 0, "{list}");
    let second = row(&json(&list), 2);
    assert_eq!(
        (second["phase"].as_str(), second["rejectedFor"].as_str()),
        (Some("working"), Some("判定表が足りない"))
    );
    assert_eq!(second["session"]["identifier"], worker2.ident());
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("working"), "{out}");
    let (code, out) = worker2.run("tasks report --summary 直した");
    assert_eq!(code, 0, "{out}");
    let (code, out) = organizer.run("tasks accept 656");
    assert_eq!(code, 0, "{out}");
    // The clone is free again: the next assignment goes through. The Worker was not told of the acceptance.
    assert_eq!(worker2.received().len(), 2);
    let (code, out) = organizer.run("tasks assign 900 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        names(&world),
        ["assigned", "reported", "rejected", "reported", "accepted", "assigned"]
    );
    // A task is withdrawn by the Organizer only, and the clone is then free.
    let (code, out) = worker2.run("tasks withdraw 900");
    assert_eq!(code, 1, "{out}");
    let (code, out) = organizer.run("tasks withdraw 900 --reason 付け替える");
    assert_eq!(code, 0, "{out}");
    assert_eq!(events(&world).last().unwrap()["event"], "withdrawn");
}

/// An Organizer started by hand has no role, and another repository's Organizer (with the role) is alive in the same tmux session. The report goes to the session in the Organizer's clone, and not to the one with the role elsewhere: the
/// machine decides it by the clone, as the watch does.
#[test]
fn a_report_reaches_an_organizer_without_a_role_by_its_clone_and_not_another_repositorys_organizer() {
    let Some(mut world) = World::new("tasks-no-role") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let elsewhere = organizer_clone(&world, "elsewhere");
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", None, &site);
    let decoy = world.agent(Kind::Claude, "t", "d1e2f3a4-aaaa-bbbb", Some("organizer"), &elsewhere);
    let worker2 = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 1));
    // Passing: the report goes to the session at the root of the Organizer's clone and is recorded.
    let (code, out) = worker2.run("tasks report 656 --summary 終わった");
    assert_eq!(code, 0, "{out}");
    assert!(
        wait_until(|| organizer.received().len() == 1),
        "{:?}",
        organizer.received()
    );
    assert_eq!(names(&world), ["assigned", "reported"]);
    // Failing: the Organizer of the other repository is not told.
    assert!(decoy.received().is_empty(), "{:?}", decoy.received());
}

/// The bodies of the three messages a round sends (the assignment, the report and the rejection), in the order they were sent. The world's message store holds them as the fake agents received them.
fn round_bodies(world: &World, organizer: &Agent, worker2: &Agent) -> Vec<String> {
    let (code, out) = organizer.run("tasks assign 656 --worker 2 --note 'after another Issue'");
    assert_eq!(code, 0, "{out}");
    refused_until_clean_then_reported(world, organizer, worker2);
    let (code, out) = organizer.run("tasks reject 656 --reason 'the table is short'");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 2), "{:?}", worker2.received());
    let mut messages = world.messages();
    messages.sort_by_key(|message| message["id"].as_str().unwrap_or_default().to_string());
    messages
        .iter()
        .map(|message| message["body"].as_str().unwrap_or_default().to_string())
        .collect()
}

/// A world with the Organizer's clone `site` that writes `config` in its settings (committed and pushed before the Workers' clones are made, so the clones hold it too and stay clean), and two Workers.
fn world_with_settings(label: &str, config: &str) -> Option<(World, Agent, Agent)> {
    let mut world = World::new(label)?;
    let site = organizer_clone(&world, "site");
    fs::create_dir_all(site.join(".config")).unwrap();
    fs::write(
        site.join(".config/agent-harness.toml"),
        format!("{}\n{config}", crate::organizer_clone::PUSH_FLOW),
    )
    .unwrap();
    commit(&site, "settings");
    crate::common::git(&site, &["push", "-q", "origin", "main"]);
    let site2 = worker_clone(&world, &site, 2);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let worker2 = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    Some((world, organizer, worker2))
}

#[test]
fn the_bodies_of_a_round_are_english_unless_the_repository_writes_ja_for_the_messages() {
    // The two rounds are in worlds of their own and run at the same time.
    std::thread::scope(|scope| {
        crate::common::parallel::spawn_named(scope, round_in_english);
        round_in_japanese();
    });
}

fn round_in_english() {
    // Passing example (the settings write the Japanese display language and nothing about the messages): the assignment, the report and the rejection are English, though the
    // command's own lines on the screen stay in the display language (the `--check` and the refusals above are Japanese here).
    if let Some((world, organizer, worker2)) =
        world_with_settings("tasks-bodies-en", "[language]\nrepository = \"ja\"\n")
    {
        let bodies = round_bodies(&world, &organizer, &worker2);
        assert_eq!(bodies.len(), 3, "{bodies:?}");
        assert!(
            bodies[0].starts_with("Assigning Issue 656. Conditions to start: after another Issue. ")
                && bodies[0].contains("harness tasks report"),
            "{bodies:?}"
        );
        assert!(
            bodies[1].starts_with("Completion report for Issue 656 (site2)."),
            "{bodies:?}"
        );
        assert!(
            bodies[2].starts_with("The report for Issue 656 is sent back: the table is short"),
            "{bodies:?}"
        );
        assert!(
            bodies
                .iter()
                .all(|body| !body.contains("割り当てる") && !body.contains("完了報告"))
        );
    }
}

fn round_in_japanese() {
    // Failing example (the pair): the same round with `[language] message = "ja"` written is Japanese: the language comes from the settings, not from the display language.
    if let Some((world, organizer, worker2)) =
        world_with_settings("tasks-bodies-ja", "[language]\nrepository = \"ja\"\nmessage = \"ja\"\n")
    {
        let bodies = round_bodies(&world, &organizer, &worker2);
        assert_eq!(bodies.len(), 3, "{bodies:?}");
        assert!(
            bodies[0].starts_with("Issue 656 を割り当てる。着手条件: after another Issue。"),
            "{bodies:?}"
        );
        assert!(bodies[1].starts_with("Issue 656 の完了報告（site2）。"), "{bodies:?}");
        assert!(
            bodies[2].starts_with("Issue 656 の報告を差し戻す: the table is short"),
            "{bodies:?}"
        );
    }
}

#[test]
fn help_after_a_verb_prints_the_usage_and_sends_and_records_nothing_and_the_report_beside_it_goes_through() {
    let Some((world, organizer, worker2, _worker3)) = world_with_agents("tasks-help") else {
        return;
    };
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 1));
    // Passing: `--help` and `-h` after `report` (also after its own flags) in a Worker's clone with a task in progress print the usage and exit 0.
    // The record stays `assigned` and nothing reaches the Organizer.
    for args in [
        "tasks report --help",
        "tasks report -h",
        "tasks report 656 --summary x --help",
        "tasks list --help",
        "tasks brief -h",
    ] {
        let (code, out) = worker2.run(args);
        assert_eq!(code, 0, "{args}: {out}");
        assert!(out.contains("harness tasks report"), "{args}: {out}");
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(names(&world), ["assigned"]);
    assert!(organizer.received().is_empty(), "{:?}", organizer.received());
    // Passing, the pair: the same state with a report goes through, the record moves and the Organizer is told.
    refused_until_clean_then_reported(&world, &organizer, &worker2);
    assert_eq!(names(&world), ["assigned", "reported"]);
}
