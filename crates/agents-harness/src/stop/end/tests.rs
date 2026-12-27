//! The ending of agents with keys, against a scripted tmux: which keys go to which agent, in what order, and what is left at the cut-off.

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use crate::launch::CLAUDE;

/// A scripted world: the agents that end when they have been sent a key (`ends_on`: the key after which the pane's agent is gone, for a pane named in it), the keys sent, and the seconds waited.
struct World {
    ends_on: BTreeMap<&'static str, &'static str>,
    sent: RefCell<Vec<(String, String)>>,
    gone: RefCell<Vec<String>>,
    waited: RefCell<f64>,
}

impl World {
    fn new(ends_on: &[(&'static str, &'static str)]) -> World {
        World {
            ends_on: ends_on.iter().copied().collect(),
            sent: RefCell::default(),
            gone: RefCell::default(),
            waited: RefCell::default(),
        }
    }

    /// Runs `end_all` against the world and gives the panes still there.
    fn run(&self, targets: &[Target], cutoff: f64) -> Vec<String> {
        let send = |pane: &str, key: &str| {
            self.sent.borrow_mut().push((pane.to_string(), key.to_string()));
            if self.ends_on.get(pane).is_some_and(|ends| *ends == key) {
                self.gone.borrow_mut().push(pane.to_string());
            }
            Ok(())
        };
        let alive = |target: &Target| !self.gone.borrow().contains(&target.pane);
        let wait = |duration: Duration| *self.waited.borrow_mut() += duration.as_secs_f64();
        let io = Io {
            send: &send,
            alive: &alive,
            wait: &wait,
        };
        end_all(&io, targets, cutoff)
            .into_iter()
            .map(|target| target.pane)
            .collect()
    }

    fn keys_to(&self, pane: &str) -> Vec<String> {
        self.sent
            .borrow()
            .iter()
            .filter(|(to, _)| to == pane)
            .map(|(_, key)| key.clone())
            .collect()
    }
}

fn target(pane: &str, agent: &'static str) -> Target {
    Target {
        pane: pane.to_string(),
        agent,
        shell: 1,
    }
}

#[test]
fn the_first_attempt_is_escape_and_three_ctrl_c_for_both_agents() {
    // (agent, keys sent before the first look)
    for agent in [CLAUDE, CODEX] {
        let world = World::new(&[("%1", "C-c")]);
        let left = world.run(&[target("%1", agent)], 30.0);
        assert!(left.is_empty(), "{agent}");
        // The first attempt is sent whole, since an agent that ended at the first Ctrl-C leaves the rest to the shell.
        assert_eq!(world.keys_to("%1"), ["Escape", "C-c", "C-c", "C-c"], "{agent}");
        // A typed `/exit` is never sent: it is joined to an unsent input.
        assert!(!world.keys_to("%1").iter().any(|key| key.contains("exit")), "{agent}");
    }
}

#[test]
fn agents_are_sent_keys_together_and_only_the_ones_still_there_are_retried() {
    // %1 ends at the first Ctrl-C; %2 (Claude) ends when it is sent Enter (its confirmation of the exit).
    let world = World::new(&[("%1", "C-c"), ("%2", "Enter")]);
    let left = world.run(&[target("%1", CLAUDE), target("%2", CLAUDE)], 30.0);
    assert!(left.is_empty());
    assert_eq!(world.keys_to("%1"), ["Escape", "C-c", "C-c", "C-c"]);
    assert_eq!(world.keys_to("%2"), ["Escape", "C-c", "C-c", "C-c", "Enter"]);
}

#[test]
fn a_codex_agent_is_retried_with_escape_and_ctrl_c_not_with_enter() {
    // Its Ctrl-C menu defaults to "Cancel task", so an Enter would keep it running.
    let world = World::new(&[("%1", "never")]);
    let left = world.run(&[target("%1", CODEX)], 6.0);
    assert_eq!(left, ["%1"]);
    let keys = world.keys_to("%1");
    assert!(!keys.contains(&"Enter".to_string()), "{keys:?}");
    assert_eq!(&keys[4..], ["Escape", "C-c", "Escape", "C-c"], "{keys:?}");
}

#[test]
fn a_claude_agent_is_retried_with_enter_not_with_escape() {
    // Escape cancels the confirmation of the exit, so it is not sent again.
    let world = World::new(&[("%1", "never")]);
    let left = world.run(&[target("%1", CLAUDE)], 8.0);
    assert_eq!(left, ["%1"]);
    let keys = world.keys_to("%1");
    assert_eq!(keys.iter().filter(|key| *key == "Escape").count(), 1, "{keys:?}");
    assert_eq!(&keys[4..], ["Enter", "Enter", "Enter"], "{keys:?}");
}

#[test]
fn what_is_still_there_at_the_cut_off_is_left_and_the_wait_stops_there() {
    let world = World::new(&[("%1", "C-c")]);
    let left = world.run(&[target("%1", CLAUDE), target("%2", CODEX)], 10.0);
    // %2 never ends; %1 does.
    assert_eq!(left, ["%2"]);
    let waited = *world.waited.borrow();
    assert!((10.0..11.5).contains(&waited), "waited {waited}");
    // Nothing else is done to it: only keys.
    assert!(
        world
            .sent
            .borrow()
            .iter()
            .all(|(_, key)| ["Escape", "C-c", "Enter"].contains(&key.as_str()))
    );
}

#[test]
fn no_targets_end_at_once_and_a_target_that_ended_early_is_not_waited_for() {
    let world = World::new(&[]);
    assert!(world.run(&[], 30.0).is_empty());
    assert_eq!(*world.waited.borrow(), 0.0);
    assert!(world.sent.borrow().is_empty());
    let world = World::new(&[("%1", "Escape")]);
    assert!(world.run(&[target("%1", CLAUDE)], 30.0).is_empty());
    assert!(*world.waited.borrow() < 2.0);
}

#[test]
fn the_timeline_for_a_pane_ended_by_the_server_starts_with_the_same_keys() {
    let keys: Vec<(f64, &str)> = timeline(CLAUDE, 3.0, 3.0, 2);
    let first: Vec<&str> = keys.iter().take(4).map(|(_, key)| *key).collect();
    assert_eq!(first, ["Escape", "C-c", "C-c", "C-c"]);
    assert_eq!(keys[0].0, 3.0);
    let retries: Vec<(f64, &str)> = keys[4..].to_vec();
    assert_eq!(retries, [(6.0, "Enter"), (9.0, "Enter")]);
    let codex = timeline(CODEX, 3.0, 3.0, 1);
    assert_eq!(codex[4..], [(6.0, "Escape"), (6.5, "C-c")]);
}
