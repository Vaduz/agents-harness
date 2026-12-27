//! The name of the project that is put in the heading of the README the template places. The seed has a placeholder
//! heading (`# <プロジェクト名>` or `# (Project name)`), and a unit with `fill_project_name` gets the name in its place when
//! the file is placed (→ docs/decisions/template.md#readme-の-seed-は実際のプロジェクトの名前を-init-のときだけ入れその後は触らない).
//!
//! The name comes from the repository name in the URL of the `origin` remote, and if there is none, from the name of the
//! directory of the clone. The remote comes first because the directory of a clone can have another name (`app2` for
//! the second clone of `app`), while every clone has the same remote. If neither gives a usable name, the placeholder is
//! left as it is.

use std::fs;
use std::path::Path;

use super::git::git_bytes;

/// The placeholder headings, one per language (the first line of the seed).
const PLACEHOLDERS: [&str; 2] = ["# <プロジェクト名>", "# (Project name)"];

/// The name of the project for the clone at `root`, or None if no usable name is found.
pub(super) fn project_name(root: &Path) -> Option<String> {
    from_remote(root).or_else(|| from_directory(root))
}

/// The repository name in the URL of `origin`. None if there is no `origin` (or `root` is not a git repository).
fn from_remote(root: &Path) -> Option<String> {
    let url = git_bytes(root, &["remote", "get-url", "origin"])?;
    name_of_url(&String::from_utf8_lossy(&url))
}

/// The name of the directory of the clone.
fn from_directory(root: &Path) -> Option<String> {
    let path = fs::canonicalize(root).ok()?;
    usable(path.file_name()?.to_str()?)
}

/// The repository name at the end of a remote URL (`https://host/owner/name.git`, `git@host:owner/name.git`,
/// `host:name`, or a local path). None if there is none that can be used.
fn name_of_url(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches('/');
    let trimmed = trimmed.strip_suffix(".git").unwrap_or(trimmed);
    let last = trimmed.rsplit(['/', ':']).next()?;
    usable(last)
}

/// `name` if it can be put in a heading: not empty, not `.` or `..`, with no control character (a newline would end the
/// heading) and no space at either end.
fn usable(name: &str) -> Option<String> {
    let name = name.trim();
    let bad = name.is_empty() || name == "." || name == ".." || name.chars().any(char::is_control);
    (!bad).then(|| name.to_string())
}

/// `body` with its first line replaced by `# <name>`, if the first line is a placeholder heading. Any other `body` is
/// returned as it is, so a seed without the placeholder is never changed.
pub(super) fn filled(body: &[u8], name: &str) -> Vec<u8> {
    for placeholder in PLACEHOLDERS {
        let Some(rest) = body.strip_prefix(placeholder.as_bytes()) else {
            continue;
        };
        if rest.is_empty() || rest.starts_with(b"\n") || rest.starts_with(b"\r\n") {
            let mut out = format!("# {name}").into_bytes();
            out.extend_from_slice(rest);
            return out;
        }
    }
    body.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Decision table of `name_of_url()`: the repository name from each form of URL.
    #[test]
    fn name_of_url_cases() {
        let cases: [(&str, Option<&str>, &str); 12] = [
            (
                "https://github.com/owner/app.git\n",
                Some("app"),
                "https URL (with .git and a newline)",
            ),
            ("https://github.com/owner/app\n", Some("app"), "https URL without .git"),
            ("git@github.com:owner/app.git\n", Some("app"), "scp-style URL"),
            ("ssh://git@host:2222/owner/app.git", Some("app"), "ssh URL"),
            ("git@host:app.git", Some("app"), "scp style without an owner"),
            ("/srv/git/app.git", Some("app"), "local path"),
            ("https://github.com/owner/app/", Some("app"), "a trailing / is removed"),
            (
                "https://github.com/owner/my.tool.git",
                Some("my.tool"),
                "a . inside the name stays, only the trailing .git is removed",
            ),
            ("", None, "empty"),
            ("\n", None, "only a newline"),
            (
                "https://github.com/owner/.git",
                None,
                "a name that is only .git cannot be used",
            ),
            ("https://github.com/owner/..", None, ".. cannot be used"),
        ];
        for (url, want, label) in cases {
            assert_eq!(name_of_url(url).as_deref(), want, "{label}: {url:?}");
        }
    }

    // Decision table of `usable()`.
    #[test]
    fn usable_cases() {
        assert_eq!(
            usable(" app2 ").as_deref(),
            Some("app2"),
            "spaces at both ends are removed"
        );
        assert_eq!(
            usable("my project").as_deref(),
            Some("my project"),
            "spaces in the middle stay"
        );
        assert_eq!(
            usable("a\nb"),
            None,
            "a name with a newline cannot be used because it ends the heading"
        );
        assert_eq!(usable("a\tb"), None, "a name with control characters cannot be used");
        assert_eq!(usable(""), None, "an empty name cannot be used");
    }

    // Decision table of `filled()`: the placeholder heading of each language is replaced, and anything else is not.
    #[test]
    fn filled_cases() {
        let ja = "# <プロジェクト名>\n\n説明\n".as_bytes();
        let en = "# (Project name)\n\nabout\n".as_bytes();
        assert_eq!(filled(ja, "app"), "# app\n\n説明\n".as_bytes());
        assert_eq!(filled(en, "app"), "# app\n\nabout\n".as_bytes());
        assert_eq!(
            filled("# (Project name)".as_bytes(), "app"),
            "# app".as_bytes(),
            "a single line without a newline"
        );
        assert_eq!(
            filled("# (Project name)\r\nx".as_bytes(), "app"),
            "# app\r\nx".as_bytes(),
            "CRLF"
        );
        let other = "# 別の見出し\n".as_bytes();
        assert_eq!(
            filled(other, "app"),
            other,
            "a first line that is not the placeholder is not replaced"
        );
        let later = "説明\n# (Project name)\n".as_bytes();
        assert_eq!(
            filled(later, "app"),
            later,
            "a placeholder on the second line or later is not replaced"
        );
        let longer = "# (Project name) と続く\n".as_bytes();
        assert_eq!(
            filled(longer, "app"),
            longer,
            "another heading that only starts with the placeholder is not replaced"
        );
    }

    // The directory name is used when the clone has no `origin`, and the remote comes first when it has one.
    #[test]
    fn the_remote_comes_before_the_directory() {
        let dir = std::env::temp_dir().join(format!("agents-harness-project-name-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let clone = dir.join("app2");
        fs::create_dir_all(&clone).unwrap();
        // Not a git repository: the directory name.
        assert_eq!(project_name(&clone).as_deref(), Some("app2"));
        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .arg("-C")
                .arg(&clone)
                .args(args)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .expect("git");
            assert!(done.status.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        // A git repository without `origin`: the directory name.
        assert_eq!(project_name(&clone).as_deref(), Some("app2"));
        git(&["remote", "add", "origin", "git@example.com:owner/app.git"]);
        // With `origin`: the repository name of the remote, not the name of the clone.
        assert_eq!(project_name(&clone).as_deref(), Some("app"));
        let _ = fs::remove_dir_all(&dir);
    }
}
