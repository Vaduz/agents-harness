//! `stop` while tmux does not say which server `-S` names: the check of who typed it cannot be made, so nothing is ended, the caller's own pane included.

use crate::common::silent_tmux::{LOST, answer_lost};
use crate::{Scene, alive};

#[test]
fn stop_ends_nothing_while_tmux_does_not_say_which_server_it_is() {
    let Some(scene) = Scene::new("stop-silent", "organizer", false) else {
        return;
    };
    let (organizer, worker) = scene.all_are("idle");
    answer_lost(&scene.scratch.path.join("bin"), "#{pid}");
    let (code, out) = scene.stop_inside(&format!("-S {}", scene.sock().display()));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains(LOST), "{out}");
    assert!(alive(organizer) && alive(worker) && scene.session_exists(), "{out}");
}
