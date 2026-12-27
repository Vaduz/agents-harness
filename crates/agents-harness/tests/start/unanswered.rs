//! `start` while tmux does not say whether the session is there: nothing is prepared and nothing is opened.

use std::fs;

use crate::common::{Scratch, bare_path, fake_bin};
use crate::{fixture, run};

#[test]
fn start_prepares_nothing_while_tmux_does_not_say_whether_the_session_is_there() {
    // (what has-session is refused with, whether the launch goes on)
    let rows = [("lost server", false), ("can't find session: repo", true)];
    for (index, (words, goes_on)) in rows.iter().enumerate() {
        let scratch = Scratch::new(&format!("start-silent-{index}"));
        let root = fixture(&scratch, Some(true));
        let dir = scratch.path.join("tools");
        fs::create_dir_all(&dir).unwrap();
        fake_bin(&dir, "tmux", &format!("echo \"{words}\" >&2; exit 1"));
        fake_bin(&dir, "tmuxp", "exit 0");
        let path = format!("{}:{}", dir.display(), bare_path(&scratch.path));
        let done = run(&scratch, &root, &["-d"], &path);
        let err = String::from_utf8_lossy(&done.stderr);
        assert_eq!(done.status.code(), Some(i32::from(!*goes_on)), "{words}: {err}");
        assert_eq!(scratch.path.join("repo3").is_dir(), *goes_on, "{words}: {err}");
        assert_eq!(err.contains(words), !*goes_on, "{words}: {err}");
    }
}
