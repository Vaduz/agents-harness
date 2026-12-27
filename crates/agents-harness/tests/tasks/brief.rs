//! `harness tasks brief` shows the assignment of the clone's task, which a new conversation of the clone cannot read with `harness message read` (→ docs/decisions/tasks.md#担当の割り当ての文は-harness-tasks-brief-で読み直す).

use crate::agent_world::{Kind, World, wait_until};
use crate::organizer_clone::{events, organizer_clone, worker_clone};

#[test]
fn a_new_conversation_of_the_clone_reads_the_assignment_with_brief_and_not_with_message_read() {
    let Some(mut world) = World::new("tasks-brief") else {
        return;
    };
    let site = organizer_clone(&world, "site");
    let site2 = worker_clone(&world, &site, 2);
    let site3 = worker_clone(&world, &site, 3);
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let first = world.agent(Kind::Claude, "t", "b92c1422-aaaa-bbbb", Some("worker"), &site2);
    let (code, out) = organizer.run("tasks assign 656 --worker 2 --note 急ぎ");
    assert_eq!(code, 0, "{out}");
    assert!(wait_until(|| first.received().len() == 1));
    let id = events(&world)[0]["message"]
        .as_str()
        .expect("the id of the assignment message")
        .to_string();
    // Failing example (message read is the reader's own only): the new conversation of the clone, as after `restart --new`, is not what the message was addressed to, so it cannot read it. The rule of the
    // message is unchanged.
    let second = world.agent(Kind::Claude, "t", "c03d2533-aaaa-bbbb", Some("worker"), &site2);
    let (code, out) = second.run(&format!("message read {id}"));
    assert_eq!(code, 1, "{out}");
    // Passing example (brief reads it): the same conversation reads the assignment with `tasks brief`, with the body, the sender and the time, and nothing is marked read (the conversation it was addressed to
    // still has it unread).
    let (code, out) = second.run("tasks brief");
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("Issue 656")
            && out.contains("急ぎ")
            && out.contains("sender claude-a81b0311")
            && out.contains("the assignment message"),
        "{out}"
    );
    let (code, out) = first.run("message read");
    assert!(code == 0 && out.contains(&id), "marked it as read: {out}");
    // Passing examples (nothing to show): a Worker clone with no task, and the Organizer's clone.
    let other = world.agent(Kind::Claude, "t", "d14e3644-aaaa-bbbb", Some("worker"), &site3);
    let (code, out) = other.run("tasks brief");
    assert!(code == 0 && out.contains("holds no task that is not done"), "{out}");
    let (code, out) = organizer.run("tasks brief");
    assert!(code == 0 && out.contains("is not a Worker's clone"), "{out}");
    // Passing example: once the task is done, there is nothing to show.
    let (code, out) = organizer.run("tasks withdraw 656");
    assert_eq!(code, 0, "{out}");
    let (code, out) = second.run("tasks brief");
    assert!(
        code == 0 && out.contains("holds no task that is not done") && !out.contains("急ぎ"),
        "{out}"
    );
}
