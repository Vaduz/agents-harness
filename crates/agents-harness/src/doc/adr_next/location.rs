//! Where the reservations are kept: the reservation directory in the OS temporary directory, named by the first commit
//! of the repository and the identity of origin, so that every clone of the same repository looks at the same place. The
//! reason and the way the identity is made are in
//! docs/decisions/docs-checks.md#adr-の番号の予約の置き場は-origin-の識別も鍵にする.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::doc::common;
use crate::private_dir;
use crate::process;
use crate::sha256;

/// The upper limit of the depth to follow when origin is a local path.
const ORIGIN_DEPTH: usize = 8;
static SHA_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9a-f]{40}$").unwrap());

/// The mark of the history of the repository. The first 12 characters of the SHA of the first commit (the smallest if
/// there are several). Empty if there is no commit.
fn history_key() -> String {
    let Some(done) = process::git::git(&["rev-list", "--max-parents=0", "HEAD"], common::root(), 30) else {
        return String::new();
    };
    let mut roots: Vec<&str> = done
        .stdout
        .lines()
        .map(str::trim)
        .filter(|line| SHA_RE.is_match(line))
        .collect();
    roots.sort_unstable();
    match roots.first() {
        Some(first) if done.success() => first[..12].to_string(),
        _ => String::new(),
    }
}

/// The standard output of running git in `repo` (surrounding whitespace removed). None if it cannot be launched, exits
/// non-zero, or is empty. It does not search above the parent of `repo` for a repository (so that, when the destination
/// is not a git clone, it does not read another repository that contains it).
///
/// The variables of git in the environment (`GIT_DIR`, `GIT_INDEX_FILE`, ...) are removed: `repo` is often origin's place, another repository than this one,
/// and git would read the repository `GIT_DIR` names instead of `repo`. (`history_key`, which reads this repository, keeps them.)
fn git_in(repo: &Path, args: &[&str]) -> Option<String> {
    let ceiling = repo.parent().unwrap_or(repo).display().to_string();
    let done = process::git::git_clean_with_env(args, repo, 30, &[("GIT_CEILING_DIRECTORIES", &ceiling)])?;
    let out = done.stdout.trim();
    (done.success() && !out.is_empty()).then(|| out.to_string())
}

/// The path, if the URL of origin is a local path (including `file://`). As in git, it is read as a local path when it
/// has no `://` and has no `:`, or the `:` comes after a `/`. A relative path is resolved from `repo`.
fn local_path(url: &str, repo: &Path) -> Option<PathBuf> {
    let path = match url.strip_prefix("file://") {
        Some(rest) => rest,
        None if url.contains("://") => return None,
        None => match (url.find(':'), url.find('/')) {
            (None, _) => url,
            (Some(colon), Some(slash)) if slash < colon => url,
            _ => return None,
        },
    };
    Some(repo.join(path))
}

/// The form of the URL of origin with differences in notation removed (`host/path` in lowercase). Removes the scheme,
/// the user name and credentials, and the port, rewrites the scp form (`[user@]host:path`) to `host/path`, and removes
/// the trailing `/` and `.git`. The same repository in the ssh form and the https form gets the same form.
fn normalize_remote(url: &str) -> String {
    let url = url.trim();
    let (authority, path, url_form) = if let Some((_, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        (authority, path, true)
    } else {
        let (authority, path) = url.split_once(':').unwrap_or((url, ""));
        (authority, path, false)
    };
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    let host = match host.rsplit_once(':') {
        Some((name, port)) if url_form && port.bytes().all(|byte| byte.is_ascii_digit()) => name,
        _ => host,
    };
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    format!("{host}/{path}").to_lowercase()
}

/// The absolute path of the common git directory of that clone (the `.git` shared among worktrees). The path of the clone
/// itself if it cannot be read.
fn common_dir(repo: &Path) -> String {
    git_in(repo, &["rev-parse", "--git-common-dir"])
        .map_or_else(|| common::resolve(repo), |dir| common::resolve(&repo.join(dir)))
        .display()
        .to_string()
}

/// The identity of origin that separates the sequences of reservations. The URL of origin (`git remote get-url origin`;
/// the value with insteadOf expanded) aligned by `normalize_remote`. If origin is a local path, the origin of that
/// repository is followed (up to a depth of `ORIGIN_DEPTH`; stops when it returns to a repository already reached). If
/// the repository reached has no origin, the common git directory of that repository.
fn origin_identity(start: &Path) -> String {
    let mut repo = common::resolve(start);
    let mut seen = vec![repo.clone()];
    for _ in 0..ORIGIN_DEPTH {
        let Some(url) = git_in(&repo, &["remote", "get-url", "origin"]) else {
            break;
        };
        let Some(path) = local_path(&url, &repo) else {
            return normalize_remote(&url);
        };
        let next = common::resolve(&path);
        if seen.contains(&next) {
            break;
        }
        seen.push(next.clone());
        repo = next;
    }
    common_dir(&repo)
}

/// Python's `tempfile.gettempdir()` (TMPDIR, TEMP, TMP in this order; if none, the first of /tmp, /var/tmp, /usr/tmp
/// and cwd in which a file can be created).
fn temp_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = ["TMPDIR", "TEMP", "TMP"]
        .iter()
        .filter_map(|name| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        })
        .collect();
    candidates.extend(["/tmp", "/var/tmp", "/usr/tmp"].map(PathBuf::from));
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    for candidate in candidates {
        let absolute = if candidate.is_absolute() {
            candidate
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&candidate))
                .unwrap_or(candidate)
        };
        let probe = absolute.join(format!(".adr-next-probe-{}", std::process::id()));
        if OpenOptions::new().write(true).create_new(true).open(&probe).is_ok() {
            let _ = fs::remove_file(&probe);
            return common::pure(&absolute);
        }
    }
    PathBuf::from("/tmp")
}

/// `reserve_dir`, checked before it is read or written: another user can make a directory or a link of that name in the temporary directory. A directory of this
/// user's that an earlier version left group-writable (umask 002) is closed and used, so reservations that are still open survive
/// (→ docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う). An absent one passes: `reserve` makes it.
pub(super) fn checked_reserve_dir() -> Result<PathBuf, String> {
    let directory = reserve_dir();
    check_reservations(&directory, private_dir::own_uid())?;
    Ok(directory)
}

pub(super) fn check_reservations(directory: &Path, uid: u32) -> Result<(), String> {
    if fs::symlink_metadata(directory).is_err() {
        return Ok(());
    }
    private_dir::tighten_owned(directory, uid)
}

/// The reservation directory. All clones look at the same place (fixed by the SHA of the first commit and the identity
/// of origin).
pub(super) fn reserve_dir() -> PathBuf {
    let key = history_key();
    let root = common::root();
    let name = if key.is_empty() {
        format!(
            "{}-adr-numbers",
            root.file_name()
                .map_or_default(|name| name.to_string_lossy().into_owned())
        )
    } else {
        let origin = sha256::hex(origin_identity(root).as_bytes());
        format!("adr-numbers-{key}-{}", &origin[..12])
    };
    temp_dir().join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_forms() {
        // Differences in how the same repository is written (ssh form and https form, user name and credentials, port,
        // trailing `/` and `.git`, uppercase) give the same form.
        let same = "github.com/vaduz/sample-repo";
        for url in [
            "git@github.com:Vaduz/sample-repo.git",
            "https://github.com/Vaduz/sample-repo",
            "https://github.com/Vaduz/sample-repo.git/",
            "ssh://git@github.com:22/Vaduz/sample-repo.git",
            "https://user:token@github.com/Vaduz/sample-repo",
            "github.com:Vaduz/sample-repo",
            " git@github.com:Vaduz/sample-repo.git\n",
        ] {
            assert_eq!(normalize_remote(url), same, "{url:?}");
        }
        // A different repository or a different host gives a different form.
        assert_eq!(
            normalize_remote("git@github.com:Vaduz/agents-harness.git"),
            "github.com/vaduz/agents-harness"
        );
        assert_eq!(
            normalize_remote("git@gitlab.com:Vaduz/sample-repo.git"),
            "gitlab.com/vaduz/sample-repo"
        );
        // The `:` of the scp form is the separator of the path, not a port. The `:` of a bracketed IPv6 address is not
        // a port either.
        assert_eq!(normalize_remote("host:22/repo.git"), "host/22/repo");
        assert_eq!(normalize_remote("ssh://[::1]/repo.git"), "[::1]/repo");
    }

    #[test]
    fn local_paths() {
        let repo = Path::new("/w/project2");
        assert_eq!(local_path("/w/project", repo), Some(PathBuf::from("/w/project")));
        assert_eq!(
            local_path("../project", repo),
            Some(PathBuf::from("/w/project2/../project"))
        );
        assert_eq!(local_path("file:///w/project", repo), Some(PathBuf::from("/w/project")));
        // If the `:` comes after a `/`, it is a local path (read the same way as git).
        assert_eq!(local_path("./a:b", repo), Some(PathBuf::from("/w/project2/./a:b")));
        assert_eq!(local_path("git@github.com:Vaduz/x.git", repo), None);
        assert_eq!(local_path("github.com:Vaduz/x", repo), None);
        assert_eq!(local_path("https://github.com/Vaduz/x", repo), None);
        assert_eq!(local_path("ssh://git@github.com/Vaduz/x", repo), None);
    }
}
