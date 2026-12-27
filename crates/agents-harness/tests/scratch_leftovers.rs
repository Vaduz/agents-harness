//! Decision tables of what a case leaves in its scratch directory: the check that it leaves no session `dbus-daemon` behind
//! (`common::leftover_dbus`), and the built binary placed as a link (`common::built::link_built`, and the check that nothing changed
//! the built binary through one).

mod common;

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::UNIX_EPOCH;

use common::built::InodeState;
use common::{Scratch, leftover_dbus};

/// A copy of `sleep` named `name` (the name of a process is that of the executable), started with `MARK` in its environment.
fn started(scratch: &Scratch, name: &str, mark: &str) -> std::process::Child {
    let bin = scratch.path.join(name);
    // Copied by a child: the tests of this file run side by side and start children (`copy_exec` says why).
    common::copy_exec(Path::new("/bin/sleep"), &bin);
    Command::new(&bin)
        .arg("30")
        .env("MARK", mark)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_dbus_daemon_that_names_the_directory_is_found_and_other_processes_and_other_directories_are_not() {
    let scratch = Scratch::new("leftovers");
    let mark = scratch.path.display().to_string();
    // Failing: a process named dbus-daemon whose environment names the directory.
    let mut daemon = started(&scratch, "dbus-daemon", &mark);
    // Passing: another name with the directory in its environment, and a dbus-daemon that names another directory.
    let mut other_name = started(&scratch, "sleeper", &mark);
    let elsewhere = Scratch::new("leftovers-else");
    let mut other_dir = started(&elsewhere, "dbus-daemon", &elsewhere.path.display().to_string());
    // `spawn` returns a little before the kernel has filled in the environment that the search reads.
    for child in [&daemon, &other_name, &other_dir] {
        common::wait_for_environment(child.id());
    }
    assert_eq!(leftover_dbus(&scratch.path), [daemon.id()]);
    assert_eq!(leftover_dbus(&elsewhere.path), [other_dir.id()]);
    for child in [&mut daemon, &mut other_name, &mut other_dir] {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert!(
        leftover_dbus(&scratch.path).is_empty(),
        "a process that has ended is not found"
    );
}

#[test]
fn a_placed_built_binary_is_one_file_with_it_and_replacing_it_leaves_the_built_one() {
    let scratch = Scratch::new("link-built");
    let placed = scratch.path.join("place/harness");
    common::built::link_built(&placed);
    let built = fs::metadata(common::bin()).unwrap();
    let found = fs::metadata(&placed).unwrap();
    assert_eq!(found.len(), built.len());
    // On another file system no link can be made, and the file there is a copy.
    if fs::metadata(&scratch.path).unwrap().dev() == built.dev() {
        assert_eq!(found.ino(), built.ino(), "the built binary was copied, not linked");
    }
    // Failing form of a replacement: writing into the link. `write_exec` removes it first, so the built binary stays.
    common::write_exec(&placed, "#!/bin/sh\n");
    let after = fs::metadata(common::bin()).unwrap();
    assert_eq!((after.len(), after.mtime()), (built.len(), built.mtime()));
    assert_ne!(fs::metadata(&placed).unwrap().ino(), built.ino());
}

/// On a stand-in for the built binary, so that the failing forms do not touch the real one.
#[test]
fn a_change_through_a_link_is_seen_and_replacing_the_link_is_not() {
    let scratch = Scratch::new("link-changes");
    let built = scratch.path.join("built");
    let placed = scratch.path.join("placed");
    common::write_exec(&built, "#!/bin/sh\n");
    fs::hard_link(&built, &placed).unwrap();
    let state = || InodeState::of(&built).unwrap();
    let changed = |operation: &dyn Fn()| {
        let before = state();
        operation();
        before.changed_in_place(&state())
    };
    // Passing: another link, the link removed, and another file put where the link was.
    assert!(!changed(&|| fs::hard_link(&built, scratch.path.join("second")).unwrap()));
    assert!(!changed(&|| common::write_exec(&placed, "#!/bin/sh\nexit 1\n")));
    fs::remove_file(&placed).unwrap();
    fs::hard_link(&built, &placed).unwrap();
    // Failing: the content, the mode and the time, each through the link.
    assert!(changed(&|| fs::write(&placed, "#!/bin/sh\nexit 2\n").unwrap()));
    assert!(changed(&|| fs::set_permissions(
        &placed,
        fs::Permissions::from_mode(0o700)
    )
    .unwrap()));
    assert!(changed(&|| {
        let file = fs::File::open(&placed).unwrap();
        file.set_modified(UNIX_EPOCH).unwrap();
    }));
}
