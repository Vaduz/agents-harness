use super::*;
use crate::tempdir::TempDir;

#[test]
fn the_oldest_outputs_are_deleted_so_that_the_newest_keep_stay() {
    let scratch = TempDir::new("phases-log-").unwrap();
    let dir = &scratch.path;
    for n in 0..25 {
        fs::write(dir.join(format!("{n:013}-task_accept-x.log")), "o").unwrap();
    }
    // Something that is not an output is never deleted.
    fs::write(dir.join("clone2.lock"), "").unwrap();
    prune(dir, 19);
    let mut left: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    left.sort();
    assert_eq!(left.iter().filter(|name| name.ends_with(".log")).count(), 19);
    assert!(left.contains(&"clone2.lock".to_string()));
    // Failing example: the oldest are gone. Passing example: the newest stay.
    assert!(!left.contains(&format!("{:013}-task_accept-x.log", 0)));
    assert!(left.contains(&format!("{:013}-task_accept-x.log", 24)));
    prune(dir, 100);
    assert_eq!(fs::read_dir(dir).unwrap().count(), 20);
}
