//! Where the two hosts keep their files for this user: the home of Claude Code and the home of Codex. The one answer; every reader of a host's records, ledger, settings or credentials asks here.
//!
//! The rule: a variable that is unset or empty is **not given**, for `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `HOME` alike. The Claude home is `$CLAUDE_CONFIG_DIR` if given, else `$HOME/.claude`; the Codex home is
//! `$CODEX_HOME` if given, else `$HOME/.codex`. With no override and no `HOME` there is no home (`None`) and a reader reads nothing: it never falls back to a path relative to the working directory. A value is used as it is
//! (no `~` expansion; a relative value stays relative), as the hosts do. Measured on Claude Code 2.1.337 (2026-12-05): under `CLAUDE_CONFIG_DIR` the host writes `sessions/<pid>.json`, `projects/`, `settings.json`,
//! the host's own settings file (the counterpart of `~/.claude.json`) and `.credentials.json` in that directory and creates no `$HOME/.claude`
//! (→ docs/decisions/architecture.md#ホストのホームを答える所と-codex-の記録の先頭行を読む所は-1-か所ずつにする).
//!
//! **Only `from_env` touches the process.** `homes_in` takes the values and is pure, so its tests never read the real environment, and a reader that takes a `HostHomes` (or a home) is tested with a place of its own.
//! The readers are in `stats`, `workers`, `watch`, `skill`, `message` and `restart`, so the part sits at the crate root. The one place that cannot call it is the `sh` line of `restart`, which resolves the Codex home in the
//! shell of the pane (`CODEX_HOME_SH` is the same rule in `sh`, and a test ties the two).

use std::ffi::OsString;
use std::path::PathBuf;

/// The name of the variable that moves the Claude home.
pub const CLAUDE_CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";
/// The name of the variable that moves the Codex home.
pub const CODEX_HOME: &str = "CODEX_HOME";
/// The name of the variable that holds the user's home.
pub const HOME: &str = "HOME";

/// The Codex home as `sh` says it. The same rule as `homes_in`: `:-` takes the fallback when the variable is unset **or empty**. The one row where the two differ: with no `CODEX_HOME` and an empty or unset `HOME`, `sh`
/// says `/.codex` and `homes_in` says none; neither finds a file there to read.
pub const CODEX_HOME_SH: &str = "${CODEX_HOME:-$HOME/.codex}";

/// The homes of the two hosts, each None when it cannot be named.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HostHomes {
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
}

/// The homes, from the values of the variables (`get` answers `None` for a variable that is not set). Pure.
pub fn homes_in(get: impl Fn(&str) -> Option<OsString>) -> HostHomes {
    let given = |name: &str| get(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let under_home = |dir: &str| given(HOME).map(|home| home.join(dir));
    HostHomes {
        claude: given(CLAUDE_CONFIG_DIR).or_else(|| under_home(".claude")),
        codex: given(CODEX_HOME).or_else(|| under_home(".codex")),
    }
}

/// The homes of this user, from the environment of the process.
pub fn from_env() -> HostHomes {
    homes_in(|name| std::env::var_os(name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// The homes for a set of variables written as `(name, value)`; a name that is not listed is unset.
    fn with(vars: &[(&str, &str)]) -> HostHomes {
        let table: BTreeMap<&str, &str> = vars.iter().copied().collect();
        homes_in(|name| table.get(name).map(OsString::from))
    }

    fn homes(claude: Option<&str>, codex: Option<&str>) -> HostHomes {
        HostHomes {
            claude: claude.map(PathBuf::from),
            codex: codex.map(PathBuf::from),
        }
    }

    #[test]
    fn a_variable_that_is_given_moves_the_home_and_one_that_is_not_leaves_it_under_the_users_home() {
        // Passing examples: nothing moved reads `$HOME/.claude` and `$HOME/.codex`; each variable moves only its own host.
        assert_eq!(with(&[("HOME", "/h")]), homes(Some("/h/.claude"), Some("/h/.codex")));
        assert_eq!(
            with(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", "/c")]),
            homes(Some("/c"), Some("/h/.codex"))
        );
        assert_eq!(
            with(&[("HOME", "/h"), ("CODEX_HOME", "/x")]),
            homes(Some("/h/.claude"), Some("/x"))
        );
        // Failing example (before the one rule): the Claude home with `CLAUDE_CONFIG_DIR` set is not `$HOME/.claude`.
        assert_ne!(
            with(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", "/c")]).claude.as_deref(),
            Some(Path::new("/h/.claude"))
        );
    }

    #[test]
    fn an_empty_variable_is_not_given_and_without_a_home_or_an_override_there_is_no_home() {
        // An empty override is not given, for either host.
        assert_eq!(
            with(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", ""), ("CODEX_HOME", "")]),
            homes(Some("/h/.claude"), Some("/h/.codex"))
        );
        // An empty or unset `HOME` gives no home (and never a path relative to the working directory) unless the override is given.
        assert_eq!(with(&[]), HostHomes::default());
        assert_eq!(with(&[("HOME", "")]), HostHomes::default());
        assert_eq!(with(&[("HOME", ""), ("CLAUDE_CONFIG_DIR", "")]), HostHomes::default());
        assert_eq!(
            with(&[("HOME", ""), ("CLAUDE_CONFIG_DIR", "/c")]),
            homes(Some("/c"), None)
        );
        assert_eq!(with(&[("CODEX_HOME", "/x")]), homes(None, Some("/x")));
    }

    #[test]
    fn a_relative_value_is_used_as_it_is() {
        assert_eq!(
            with(&[("HOME", "/h"), ("CLAUDE_CONFIG_DIR", "rel/c")]).claude,
            Some(PathBuf::from("rel/c"))
        );
    }

    /// What `sh` makes of `CODEX_HOME_SH` in an environment of its own (nothing else is passed).
    fn in_sh(vars: &[(&str, &str)]) -> String {
        let done = std::process::Command::new("sh")
            .args(["-c", &format!("printf %s \"{CODEX_HOME_SH}\"")])
            .env_clear()
            .envs(vars.iter().copied())
            .output()
            .expect("sh runs");
        String::from_utf8_lossy(&done.stdout).into_owned()
    }

    #[test]
    fn the_sh_expression_of_the_codex_home_says_what_the_rule_says() {
        // Passing examples: where the rule gives a Codex home, `sh` gives the same.
        for vars in [
            vec![("HOME", "/h")],
            vec![("HOME", "/h"), ("CODEX_HOME", "")],
            vec![("HOME", "/h"), ("CODEX_HOME", "/x")],
            vec![("CODEX_HOME", "/x")],
            vec![("HOME", ""), ("CODEX_HOME", "/x")],
        ] {
            let want = with(&vars).codex.expect("the rule gives a home");
            assert_eq!(in_sh(&vars), want.display().to_string(), "{vars:?}");
        }
        // The one row where they differ (stated, not hidden): no `CODEX_HOME` and an empty or unset `HOME`. The rule says none; `sh` says `/.codex`.
        for vars in [vec![], vec![("HOME", "")]] {
            assert_eq!(with(&vars).codex, None, "{vars:?}");
            assert_eq!(in_sh(&vars), "/.codex", "{vars:?}");
        }
        // Failing example: a `sh` expression without the colon (`${CODEX_HOME-…}`) keeps an empty `CODEX_HOME`, so it would not say what the rule says.
        let without_colon = CODEX_HOME_SH.replace(":-", "-");
        let done = std::process::Command::new("sh")
            .args(["-c", &format!("printf %s \"{without_colon}\"")])
            .env_clear()
            .envs([("HOME", "/h"), ("CODEX_HOME", "")])
            .output()
            .expect("sh runs");
        assert_ne!(String::from_utf8_lossy(&done.stdout), "/h/.codex");
    }

    /// The lines of `source` (the code before its unit tests, without comment lines) that name a host's home in their own way: a variable that moves a home, or a `.claude` / `.codex` directory in a file that reads `HOME`.
    fn strays(source: &str) -> Vec<String> {
        let code: Vec<&str> = source
            .split("#[cfg(test)]")
            .next()
            .unwrap_or_default()
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect();
        let reads_home = code
            .iter()
            .any(|line| line.contains("var_os(\"HOME\")") || line.contains("var(\"HOME\")"));
        let names_variable = |line: &str| line.contains("\"CLAUDE_CONFIG_DIR\"") || line.contains("\"CODEX_HOME\"");
        let names_directory = |line: &str| {
            [".claude\"", ".codex\"", ".claude/", ".codex/"]
                .iter()
                .any(|name| line.contains(name))
        };
        code.into_iter()
            .filter(|line| names_variable(line) || (reads_home && names_directory(line)))
            .map(|line| line.trim().to_string())
            .collect()
    }

    /// The files of `src/` that are code of the harness and not a test (a file the tests own, or a fixture, is left out), as (path, text).
    fn code_files() -> Vec<(PathBuf, String)> {
        let mut found = Vec::new();
        let mut pending = vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = pending.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.is_dir() {
                    if name != "tests" && name != "fixtures" {
                        pending.push(path);
                    }
                } else if name.ends_with(".rs")
                    && !(name == "tests.rs"
                        || name.starts_with("test_")
                        || name.starts_with("testing")
                        || name.starts_with("fixtures"))
                {
                    found.push((path.clone(), std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        found
    }

    #[test]
    fn no_other_code_decides_where_a_host_keeps_its_files() {
        // The code that is allowed to name these: this file (the rule), the list of variables a launched child keeps (`CLAUDE_CONFIG_DIR`, `CODEX_HOME` in `agents/doctor/h/host/launch.rs`), and the child
        // `codex --version` that is given a `CODEX_HOME` of its own (`watch/io/sessions/codex/version.rs`). Each reads or sets a variable for a purpose of its own and answers no question of "where".
        const ALLOWED: [&str; 3] = [
            "host_homes.rs",
            "agents/doctor/h/host/launch.rs",
            "watch/io/sessions/codex/version.rs",
        ];
        let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        for (path, text) in code_files() {
            let relative = path.strip_prefix(&src).unwrap().to_string_lossy().replace('\\', "/");
            if ALLOWED.contains(&relative.as_str()) {
                continue;
            }
            for line in strays(&text) {
                found.push(format!("{relative}: {line}"));
            }
        }
        assert!(found.is_empty(), "{found:#?}");
        // Failing examples: a reader that names the variable, and one that joins `.claude` onto the `HOME` it read itself. Passing examples: `.claude` in a file that does not read `HOME` (the settings of a repository), a line
        // in a comment, and the code after the unit tests.
        assert_eq!(strays("let a = std::env::var_os(\"CLAUDE_CONFIG_DIR\");").len(), 1);
        assert_eq!(strays("let a = std::env::var_os(\"CODEX_HOME\");").len(), 1);
        assert_eq!(
            strays("let h = std::env::var_os(\"HOME\");\nlet d = PathBuf::from(h).join(\".claude\");").len(),
            1
        );
        assert!(strays("let d = root.join(\".claude\");").is_empty());
        assert!(strays("// CODEX_HOME is named \"CODEX_HOME\" here").is_empty());
        assert!(strays("fn f() {}\n#[cfg(test)]\nmod t { const X: &str = \"CODEX_HOME\"; }").is_empty());
    }
}
