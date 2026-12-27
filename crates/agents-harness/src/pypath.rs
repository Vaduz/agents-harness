//! The part of Python's `posixpath` that the checks need (`dirname`, `normpath`, `join` and `relpath`) and the parts of
//! `PurePosixPath` (`suffix`, `parts`, `parents`), kept in one place so that every caller gets Python's answer (for example,
//! `dirname("//a")` is `//`, and `normpath` keeps exactly two leading slashes).
//!
//! Origin: `normpath` and its neighbours follow CPython's Lib/posixpath.py, rewritten in Rust. Copyright (c) 2001, 2002, 2003, 2004, 2005, 2006, 2007, 2008, 2009, 2010, 2011, 2012, 2013, 2014, 2015, 2016, 2017, 2018, 2019, 2020, 2021, 2022, 2023 Python Software Foundation; All Rights Reserved. The PSF licence is in
//! `src/devtools/release_assets/license_texts/cpython-LICENSE`, and is shipped in each Release archive.

/// `posixpath.normpath`.
pub fn normpath(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let leading = path.len() - path.trim_start_matches('/').len();
    let initial = match leading {
        0 => "",
        2 => "//",
        _ => "/",
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if (initial.is_empty() && parts.is_empty()) || parts.last() == Some(&"..") {
                    parts.push("..");
                } else if !parts.is_empty() {
                    parts.pop();
                }
            }
            other => parts.push(other),
        }
    }
    let joined = format!("{initial}{}", parts.join("/"));
    if joined.is_empty() { ".".to_string() } else { joined }
}

/// `posixpath.dirname`.
pub fn dirname(path: &str) -> &str {
    match path.rfind('/') {
        Some(at) => {
            let head = &path[..=at];
            let trimmed = head.trim_end_matches('/');
            if trimmed.is_empty() { head } else { trimmed }
        }
        None => "",
    }
}

/// `posixpath.join(a, b)` (two arguments only).
pub fn join(base: &str, rest: &str) -> String {
    if rest.starts_with('/') || base.is_empty() {
        rest.to_string()
    } else if base.ends_with('/') {
        format!("{base}{rest}")
    } else {
        format!("{base}/{rest}")
    }
}

/// `posixpath.relpath(path, start)` (both are relative paths).
pub fn relpath(path: &str, start: &str) -> String {
    let split = |text: &str| -> Vec<String> {
        let norm = normpath(if text.is_empty() { "." } else { text });
        if norm == "." {
            Vec::new()
        } else {
            norm.split('/').map(str::to_string).collect()
        }
    };
    let (to, from) = (split(path), split(start));
    let common = to.iter().zip(from.iter()).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = vec!["..".to_string(); from.len() - common];
    parts.extend(to[common..].iter().cloned());
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// The extension of a path (Python's `PurePosixPath(rel).suffix`. A `.` at the start or end of the name is not an extension).
pub fn suffix(rel: &str) -> &str {
    let name = rel
        .split('/')
        .rfind(|part| !part.is_empty() && *part != ".")
        .unwrap_or("");
    match name.rfind('.') {
        Some(at) if at > 0 && at < name.len() - 1 => &name[at..],
        _ => "",
    }
}

/// The parts of a path (Python's `PurePosixPath(rel).parts` without the root; empty parts and `.` are dropped).
pub fn parts(rel: &str) -> Vec<&str> {
    rel.split('/').filter(|part| !part.is_empty() && *part != ".").collect()
}

/// The parents of `rel` (deepest first; what Python's `PurePosixPath(rel).parent` gives, followed up to `.`).
pub fn parents(rel: &str) -> Vec<String> {
    let parts = parts(rel);
    (1..parts.len()).rev().map(|n| parts[..n].join("/")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normpath_like_python() {
        // python3 -c 'import posixpath as p; print([p.normpath(x) for x in ["", "a/../..", "/../a", "//a//b/", "///a", "a/./b/../c", "../../x", "//", "//a", "a/b/../c", "/a//b/"]])'
        let cases = [
            ("", "."),
            ("a/../..", ".."),
            ("/../a", "/a"),
            ("//a//b/", "//a/b"),
            ("///a", "/a"),
            ("a/./b/../c", "a/c"),
            ("../../x", "../../x"),
            ("//", "//"),
            ("//a", "//a"),
            ("a/b/../c", "a/c"),
            ("/a//b/", "/a/b"),
            ("docs/../x.md", "x.md"),
        ];
        for (path, want) in cases {
            assert_eq!(normpath(path), want, "{path:?}");
        }
    }

    #[test]
    fn dirname_like_python() {
        // python3 -c 'import posixpath as p; print([p.dirname(x) for x in ["a/b.md", "b.md", "/b", "a//b", "//a", "//", "///a", "//a/b", "a/b/..", "/", "", "a"]])'
        let paths = [
            "a/b.md", "b.md", "/b", "a//b", "//a", "//", "///a", "//a/b", "a/b/..", "/", "", "a",
        ];
        let want = ["a", "", "/", "a", "//", "//", "///", "//a", "a/b", "/", "", ""];
        assert_eq!(paths.map(dirname), want);
        assert_eq!(dirname("docs/a.md"), "docs");
    }

    #[test]
    fn join_like_python() {
        // python3 -c 'import posixpath as p; print([p.join(*x) for x in [("", "../x"), ("docs", "../x"), ("//a", "b"), ("a", "/b"), ("a/", "b")]])'
        assert_eq!(join("", "../x"), "../x");
        assert_eq!(join("docs", "../x"), "docs/../x");
        assert_eq!(join("//a", "b"), "//a/b");
        assert_eq!(join("a", "/b"), "/b");
        assert_eq!(join("a/", "b"), "a/b");
    }

    #[test]
    fn relpath_like_python() {
        // python3 -c 'import posixpath as p; print([p.relpath(*x) for x in [(".agents/harness/docs/a.md", ".agents/harness/docs"), ("README.md", ".agents/harness/docs"), ("a/b", "a/b"), ("a", ""), ("a/b/c", "a/d"), ("../x", "a")]])'
        assert_eq!(relpath(".agents/harness/docs/a.md", ".agents/harness/docs"), "a.md");
        assert_eq!(relpath("README.md", ".agents/harness/docs"), "../../../README.md");
        assert_eq!(relpath("a/b", "a/b"), ".");
        assert_eq!(relpath("a", ""), "a");
        assert_eq!(relpath("a/b/c", "a/d"), "../b/c");
        assert_eq!(relpath("../x", "a"), "../../x");
    }

    #[test]
    fn suffix_follows_pure_posix_path() {
        assert_eq!(suffix("a/b.py"), ".py");
        assert_eq!(suffix("a/.bashrc"), "");
        assert_eq!(suffix("a/b."), "");
        assert_eq!(suffix("a/b.tar.gz"), ".gz");
        assert_eq!(suffix("a/b.py/"), ".py");
        assert_eq!(suffix(""), "");
    }

    #[test]
    fn parts_drop_the_root_empty_parts_and_dots() {
        assert_eq!(parts("a//b/./c/"), vec!["a", "b", "c"]);
        assert_eq!(parts("/etc/passwd"), vec!["etc", "passwd"]);
        assert_eq!(parts("../a"), vec!["..", "a"]);
        assert!(parts(".").is_empty());
        assert!(parts("").is_empty());
    }

    #[test]
    fn parents_walk_up_to_the_root() {
        assert_eq!(parents(".codex/hooks.json"), vec![".codex".to_string()]);
        assert_eq!(parents("a//b/./c"), vec!["a/b".to_string(), "a".to_string()]);
        assert!(parents("top").is_empty());
    }
}
