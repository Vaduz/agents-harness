//! The set-up that the cases of `harness message` share.

use crate::agent_world::{Agent, Kind, World};

/// The two agents most cases start with, in this order in the tmux session `t`: the Organizer, a Claude in the clone `site`, and the Worker, a Codex in the clone `site2`.
pub fn organizer_and_worker(world: &mut World) -> (Agent, Agent) {
    let site = world.clone_dir("site");
    let organizer = world.agent(Kind::Claude, "t", "a81b0311-aaaa-bbbb", Some("organizer"), &site);
    let site2 = world.clone_dir("site2");
    let worker = world.agent(Kind::Codex, "t", "019a1b2c-cccc-dddd", Some("worker"), &site2);
    (organizer, worker)
}
