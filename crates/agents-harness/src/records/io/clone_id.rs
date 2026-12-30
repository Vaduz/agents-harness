//! The id of an Organizer's clone: `<git directory>/agents-harness/repository-id`. It moves with the clone, a new clone has none, and a worktree has its own, since the git directory is per working tree
//! (→ docs/decisions/records.md#記録の持ち主は-clone-の-git-ディレクトリの-id-と-claim-で決める).

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use crate::private_dir;

const DIR: &str = "agents-harness";
const FILE: &str = "repository-id";

/// The git directory of the working tree at `root`: `.git`, or the directory the `.git` file of a worktree or a submodule names.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = fs::read_to_string(&dot).ok()?;
    let path = Path::new(text.strip_prefix("gitdir:")?.trim());
    Some(root.join(path))
}

fn valid(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The id of the clone at `root`, None when it has none.
pub fn read(root: &Path) -> Option<String> {
    let text = fs::read_to_string(git_dir(root)?.join(DIR).join(FILE)).ok()?;
    Some(text.trim().to_string()).filter(|id| valid(id))
}

/// 16 random bytes as hex. None where the machine gives no random bytes: the clone then goes without an id, and its `origin` is compared.
fn random() -> Option<String> {
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .ok()?;
    Some(format!("{:032x}", u128::from_be_bytes(bytes)))
}

/// The id of the clone at `root`, made when it has none. Processes that race agree on one: the file appears whole, and only if no other is there. None when it cannot be written (a read-only git directory).
pub fn ensure(root: &Path) -> Option<String> {
    if let Some(id) = read(root) {
        return Some(id);
    }
    let dir = git_dir(root)?.join(DIR);
    private_dir::make_dir(&dir).ok()?;
    let temp = dir.join(format!(".{FILE}.tmp{}", private_dir::writer_mark()));
    let made = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temp)
        .and_then(|mut file| file.write_all(format!("{}\n", random().unwrap_or_default()).as_bytes()))
        .and_then(|()| fs::hard_link(&temp, dir.join(FILE)));
    let _ = fs::remove_file(&temp);
    drop(made);
    read(root)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::process::git::git_in;
    use crate::tempdir::TempDir;

    fn init(dir: &Path) {
        fs::create_dir_all(dir).unwrap();
        for args in [
            vec!["init", "-q"],
            vec![
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "a",
            ],
        ] {
            assert!(git_in(dir, &args, 20).unwrap().success(), "{args:?}");
        }
    }

    #[test]
    fn an_id_is_made_once_and_a_worktree_has_its_own_while_a_copy_carries_it() {
        let scratch = TempDir::new("records-id-").unwrap();
        let app = scratch.path.join("app");
        init(&app);
        assert_eq!(read(&app), None);
        let id = ensure(&app).unwrap();
        assert_eq!((ensure(&app), read(&app)), (Some(id.clone()), Some(id.clone())));
        // A worktree shares the common git directory, not the git directory: another id.
        let tree = scratch.path.join("tree");
        assert!(
            git_in(&app, &["worktree", "add", "-q", tree.to_str().unwrap()], 20)
                .unwrap()
                .success()
        );
        assert_eq!(read(&tree), None);
        assert_ne!(ensure(&tree), Some(id.clone()));
        assert_eq!(read(&app), Some(id.clone()));
        // A copy of the directory carries the id; a new clone of it does not.
        let copy = scratch.path.join("copy");
        let done = std::process::Command::new("cp")
            .arg("-r")
            .arg(&app)
            .arg(&copy)
            .status()
            .unwrap();
        assert!(done.success());
        assert_eq!(read(&copy), Some(id));
        let cloned = scratch.path.join("cloned");
        assert!(
            git_in(&scratch.path, &["clone", "-q", "app", "cloned"], 20)
                .unwrap()
                .success()
        );
        assert_eq!(read(&cloned), None);
        // Failing: a directory that is no git clone gets none.
        assert_eq!(ensure(&scratch.path.join("none")), None);
    }
}
