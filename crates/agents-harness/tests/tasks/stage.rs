//! A command whose message was sent and whose record could not be written says which stage is done and how to mend it without sending again; the mend writes the record and sends nothing.

use std::fs;
use std::os::unix::fs::PermissionsExt;

use crate::agent_world::{Kind, World, wait_until};
use crate::organizer_clone::{events, log_file, organizer_clone, worker_clone};

#[test]
fn a_record_that_cannot_be_written_after_the_send_says_the_stage_and_the_mend_sends_nothing_more() {
    let Some(mut world) = World::new("tasks-stage") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let site3 = worker_clone(&world, &site, 3);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let worker2 = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    let worker3 = world.agent(Kind::Claude, "t", "c03d2533-aaaa-bbbb", Some("worker"), &site3);
    let (code, out) = organizer.run("tasks assign 656 --worker 2");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| worker2.received().len() == 1));
    // Failing: the log cannot be appended to (read-only), so the message of the second assignment is sent and the record is not written.
    let file = log_file(&world).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o400)).unwrap();
    let (code, out) = organizer.run("tasks assign 700 --worker 3 --note 急ぎ");
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("The message was sent") && out.contains("deliver the message twice"),
        "{out}"
    );
    let mend = out
        .split("--record-only ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap_or_else(|| panic!("no mend in: {out}"))
        .to_string();
    assert!(
        out.contains("harness tasks assign 700 --worker 3 --note '急ぎ' --record-only"),
        "{out}"
    );
    assert!(wait_until(|| worker3.received().len() == 1), "the message was sent");
    assert_eq!(events(&world).len(), 1, "the record was not written");
    // Passing: the mend, once the log can be written, writes the record with the id of the message that was sent, and sends nothing.
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let (code, out) = organizer.run(&format!("tasks assign 700 --worker 3 --note 急ぎ --record-only {mend}"));
    assert_eq!(code, 0, "{out}");
    let logged = events(&world);
    assert_eq!(logged.len(), 2, "{logged:?}");
    assert_eq!(
        (logged[1]["event"].as_str(), logged[1]["message"].as_str()),
        (Some("assigned"), Some(mend.as_str()))
    );
    assert_eq!(worker3.received().len(), 1, "the mend sent nothing");
    // A mend with no task to record for is still judged: the clone now holds Issue 700.
    let (code, out) = organizer.run(&format!("tasks assign 701 --worker 3 --record-only {mend}"));
    assert_eq!(code, 1, "{out}");
}
