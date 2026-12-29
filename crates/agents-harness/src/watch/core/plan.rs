//! Whether the remote may be pulled, what to restart once it has been, and which running servers are out of date. Pure.
//!
//! There are two decisions here, and both are held to a table. **What to do with a pull** follows from the incoming paths alone (`plan_from_incoming`). The half that matters
//! most is the refusals: pulling something that must not be pulled is not undone by restarting afterwards. Which paths must never arrive, and which of them mean a rebuild, differs in every
//! repository, so the rules arrive as a `PullPolicy` and a list of server policies (from `[watch]`).
//!
//! **Which servers are out of date** does not follow from a pull at all (`unbuilt_servers`). HEAD also moves by a pull by hand and by a commit in the clone, and then nothing arrives, so the incoming
//! paths say nothing. The question is asked of each server instead: what differs between the commit its build came from and HEAD now. Only the restart rules apply to that: `blocked` is about what must
//! not arrive from the remote, and a path that this clone itself committed was never going to arrive (→ docs/decisions/architecture.md#watch-はサーバの-build-に入っていない変更をbuild-の元の-commit-と-head-の差で見つけpull-の外で-head-が動いても-build-し直す).

use crate::msg;

/// A path that must never arrive from the remote, and why. What belongs here is anything this checkout is the one that writes: receiving it means
/// somewhere else wrote it, which is not a change to overwrite silently.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockedPath {
    pub prefix: String,
    pub reason: String,
}

/// A reason not to pull: the incoming path that triggered a rule, and the rule's reason. One is enough to leave the remote alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blocker {
    pub path: String,
    pub reason: String,
}

/// What to do after pulling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub blockers: Vec<Blocker>,
    /// The dependencies moved, so an install is needed.
    pub install: bool,
    /// The servers to restart, by id, in the order they were given.
    pub restart: Vec<String>,
}

/// The rules for deciding whether to pull.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PullPolicy {
    pub blocked: Vec<BlockedPath>,
    /// Paths (whole, not prefixes) that mean the dependencies moved. An install implies restarting everything.
    pub dependency_paths: Vec<String>,
}

/// What makes one server need a restart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RestartRule {
    /// Restart for **anything except** the given prefixes (and test-only files, and documents at the root). Listing what does not matter, rather than what does,
    /// makes an unfamiliar path fall on the restarting side: a needless rebuild costs ten seconds, a missed one is invisible.
    Unless(Vec<String>),
    /// Restart **only** for paths under one of the given prefixes. A whole file name works too, because a path is its own prefix. Nothing is exempt: a list that says what
    /// matters is taken at its word.
    IfPrefixed(Vec<String>),
}

fn starts_with_any(path: &str, prefixes: &[String]) -> bool {
    prefixes.iter().any(|prefix| path.starts_with(prefix.as_str()))
}

/// A file that exists only for the tests, and so never reaches a build.
fn is_test_only(path: &str) -> bool {
    path.ends_with(".test.ts") || path.ends_with(".test.tsx")
}

/// A document at the repository root (`README.md` and friends).
fn is_root_doc(path: &str) -> bool {
    !path.contains('/') && path.ends_with(".md")
}

impl RestartRule {
    /// Whether these incoming paths mean a restart.
    pub fn matches(&self, paths: &[String]) -> bool {
        match self {
            RestartRule::Unless(prefixes) => paths
                .iter()
                .any(|path| !is_test_only(path) && !is_root_doc(path) && !starts_with_any(path, prefixes)),
            RestartRule::IfPrefixed(prefixes) => paths.iter().any(|path| starts_with_any(path, prefixes)),
        }
    }
}

/// One server, and what makes it need a restart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerPolicy {
    pub id: String,
    pub rule: RestartRule,
}

/// A command to run after a pull that brought something in. The servers restart because files they serve changed; this is for the rest of what a checkout owns
/// (a crontab to rewrite, a cache to warm), which no server covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AfterPullHook {
    /// What the event log calls it.
    pub label: String,
    pub command: String,
    pub args: Vec<String>,
    /// The paths that call for it, compared **whole**. None means every pull, which is the right default for something
    /// cheap and idempotent.
    pub run_on: Option<Vec<String>>,
}

/// The hooks these paths call for, in the order the config gave them. Filtering is separate from running so the choice is a table with no process in sight.
pub fn hooks_to_run<'a>(hooks: &'a [AfterPullHook], paths: &[String]) -> Vec<&'a AfterPullHook> {
    hooks
        .iter()
        .filter(|hook| match &hook.run_on {
            None => true,
            Some(wanted) => paths.iter().any(|path| wanted.contains(path)),
        })
        .collect()
}

fn blockers_for(paths: &[String], blocked: &[BlockedPath]) -> Vec<Blocker> {
    blocked
        .iter()
        .filter_map(|rule| {
            paths
                .iter()
                .find(|path| path.starts_with(rule.prefix.as_str()))
                .map(|hit| Blocker {
                    path: hit.clone(),
                    reason: rule.reason.clone(),
                })
        })
        .collect()
}

/// From the changes that exist only on the remote, decides whether to pull and what to restart.
///
/// When there are blockers, install and restart come back **empty**: nothing was pulled, and a flag saying "restart the server" would let a caller that
/// misread the result build from the old code and take down a server that was running. No field is left for nobody to read.
pub fn plan_from_incoming(paths: &[String], policy: &PullPolicy, servers: &[ServerPolicy]) -> Plan {
    let blockers = blockers_for(paths, &policy.blocked);
    if !blockers.is_empty() {
        return Plan {
            blockers,
            install: false,
            restart: Vec::new(),
        };
    }
    let install = paths.iter().any(|path| policy.dependency_paths.contains(path));
    Plan {
        blockers,
        install,
        restart: servers
            .iter()
            .filter(|server| install || server.rule.matches(paths))
            .map(|server| server.id.clone())
            .collect(),
    }
}

/// One server and what differs between the commit its build came from and HEAD. `paths` is None when that cannot be said (the commit is gone from the repository).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changes {
    pub id: String,
    pub paths: Option<Vec<String>>,
}

/// The servers whose build is out of date, by id, in the order `servers` gave them: those whose restart rule matches what changed since they were built. A server that has a
/// rule but no entry in `changes` is up to date. **A server whose paths cannot be known is out of date**: the same side as the `Unless` rule, because a needless rebuild costs
/// ten seconds and a missed one is invisible.
pub fn unbuilt_servers(changes: &[Changes], servers: &[ServerPolicy]) -> Vec<String> {
    servers
        .iter()
        .filter(|server| {
            changes
                .iter()
                .find(|change| change.id == server.id)
                .is_some_and(|change| change.paths.as_ref().is_none_or(|paths| server.rule.matches(paths)))
        })
        .map(|server| server.id.clone())
        .collect()
}

/// The local uncommitted changes that a pull would **overwrite**. Git detects this too and refuses the merge, but looking first lets the reason be stated:
/// git's message does not know which files this checkout is the rightful writer of.
pub fn conflicting_dirty_paths(dirty: &[String], incoming: &[String]) -> Vec<String> {
    dirty.iter().filter(|path| incoming.contains(path)).cloned().collect()
}

/// What one poll did, as the material for a single log row. `manager` names the command the install will actually run, so the row and the install cannot say
/// different things.
pub fn describe_plan(plan: &Plan, manager: &str) -> String {
    if !plan.blockers.is_empty() {
        return msg!("watch.tree.plan_skipped", "pull しなかった");
    }
    let mut todo = Vec::new();
    if plan.install {
        todo.push(msg!("watch.tree.plan_install", "{manager} install", manager = manager));
    }
    for id in &plan.restart {
        todo.push(msg!("watch.tree.plan_restart", "{id} を再起動する", id = id));
    }
    if todo.is_empty() {
        msg!(
            "watch.tree.plan_nothing",
            "再起動するものは無い（dev サーバが変更を反映する）"
        )
    } else {
        todo.join(" / ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    fn policy() -> PullPolicy {
        PullPolicy {
            blocked: vec![
                BlockedPath {
                    prefix: "data/db.sqlite3".to_string(),
                    reason: "the database came from the remote".to_string(),
                },
                BlockedPath {
                    prefix: "data/images/".to_string(),
                    reason: "the images move with the database".to_string(),
                },
            ],
            dependency_paths: strings(&["package.json", "package-lock.json"]),
        }
    }

    /// Two servers with the two shapes that exist: one that rebuilds for almost anything, and a dev server that only needs its build configuration.
    fn servers() -> Vec<ServerPolicy> {
        vec![
            ServerPolicy {
                id: "admin".to_string(),
                rule: RestartRule::Unless(strings(&["web/", "docs/", "scripts/"])),
            },
            ServerPolicy {
                id: "web".to_string(),
                rule: RestartRule::IfPrefixed(strings(&["web/next.config.ts", "web/tsconfig.json"])),
            },
        ]
    }

    /// One row of the table: (name, paths, blocked, restart, install).
    type PlanCase<'a> = (&'a str, &'a [&'a str], bool, &'a [&'a str], bool);

    fn plan(paths: &[&str]) -> Plan {
        plan_from_incoming(&strings(paths), &policy(), &servers())
    }

    #[test]
    fn the_plan_follows_the_incoming_paths() {
        // (name, paths, blocked, restart, install). Failing examples are the blocked rows and the rows that restart; passing examples are the rest.
        let cases: &[PlanCase] = &[
            ("stops on a blocked path", &["data/db.sqlite3"], true, &[], false),
            (
                "stops on a blocked prefix, not just an exact path",
                &["data/images/801.jpg"],
                true,
                &[],
                false,
            ),
            (
                "stops even when the blocked path arrives among ordinary code",
                &["lib/service/thing.ts", "data/db.sqlite3"],
                true,
                &[],
                false,
            ),
            (
                "does not stop on a path that merely looks similar",
                &["data/seeds/media.sql"],
                false,
                &["admin"],
                false,
            ),
            (
                "restarts the server whose rule matches",
                &["admin/app/page.tsx"],
                false,
                &["admin"],
                false,
            ),
            (
                "restarts nothing for paths every rule ignores",
                &["web/app/page.tsx", "web/components/Card.tsx"],
                false,
                &[],
                false,
            ),
            (
                "restarts only the server that asked for that path",
                &["web/next.config.ts"],
                false,
                &["web"],
                false,
            ),
            (
                "installs and restarts everything when the dependencies move",
                &["package.json", "package-lock.json"],
                false,
                &["admin", "web"],
                true,
            ),
            (
                "ignores documents at the root and under an ignored directory",
                &["AGENTS.md", "docs/development.md"],
                false,
                &[],
                false,
            ),
            (
                "ignores test-only files, which reach no build",
                &["lib/service/thing.test.ts", "src/core/plan.test.ts"],
                false,
                &[],
                false,
            ),
            (
                "falls on the restarting side for an unfamiliar path",
                &["newdir/thing.ts"],
                false,
                &["admin"],
                false,
            ),
            ("does nothing when nothing changed", &[], false, &[], false),
        ];
        for (name, paths, blocked, restart, install) in cases {
            let result = plan(paths);
            assert_eq!(!result.blockers.is_empty(), *blocked, "{name}");
            assert_eq!(result.restart, strings(restart), "{name}");
            assert_eq!(result.install, *install, "{name}");
        }
    }

    #[test]
    fn a_blocker_names_the_path_and_the_reason() {
        let result = plan(&["data/db.sqlite3"]);
        assert_eq!(result.blockers.len(), 1);
        assert_eq!(result.blockers[0].path, "data/db.sqlite3");
        assert!(result.blockers[0].reason.contains("database"));
    }

    #[test]
    fn nothing_is_left_set_for_a_caller_to_misread_when_anything_is_blocked() {
        let result = plan(&["package.json", "data/db.sqlite3"]);
        assert!(!result.install);
        assert!(result.restart.is_empty());
    }

    fn changes(id: &str, paths: &[&str]) -> Changes {
        Changes {
            id: id.to_string(),
            paths: Some(strings(paths)),
        }
    }

    #[test]
    fn what_changed_since_a_build_decides_which_servers_are_out_of_date() {
        // (name, what changed since each build, the servers out of date). A failing example is a row that names a server; a passing example is one that names none.
        let cases: &[(&str, &[Changes], &[&str])] = &[
            // The `Unless` side (admin: everything but web/, docs/, scripts/).
            (
                "a path outside ignore_paths",
                &[changes("admin", &["admin/app/page.tsx"])],
                &["admin"],
            ),
            (
                "a path that is not a server's own and not ignored",
                &[changes("admin", &["db/app.sqlite3"])],
                &["admin"],
            ),
            (
                "only paths inside ignore_paths",
                &[changes("admin", &["docs/a.md", "web/x.tsx"])],
                &[],
            ),
            (
                "a document at the root and a test-only file",
                &[changes("admin", &["README.md", "lib/a.test.ts"])],
                &[],
            ),
            // The `IfPrefixed` side (web: only its build configuration).
            (
                "a path under restart_paths",
                &[changes("web", &["web/next.config.ts"])],
                &["web"],
            ),
            (
                "a path outside restart_paths",
                &[changes("web", &["web/app/page.tsx", "admin/app/page.tsx"])],
                &[],
            ),
            // Servers are judged one by one, each against what changed since its own build.
            (
                "one server built later than the other",
                &[changes("admin", &["docs/a.md"]), changes("web", &["web/tsconfig.json"])],
                &["web"],
            ),
            ("nothing changed since the build", &[changes("admin", &[])], &[]),
            ("a server that has no entry is up to date", &[], &[]),
            // The commit the build came from is gone: nothing can be said, and the safe side is a rebuild.
            (
                "a base that is gone",
                &[Changes {
                    id: "web".to_string(),
                    paths: None,
                }],
                &["web"],
            ),
        ];
        for (name, changed, expected) in cases {
            assert_eq!(unbuilt_servers(changed, &servers()), strings(expected), "{name}");
        }
    }

    #[test]
    fn a_path_the_pull_policy_blocks_is_not_a_reason_to_leave_a_server_out_of_date() {
        // The blocked list is about what must not **arrive**. This clone's own commit of a blocked path is a change like any other, and the restart rule alone judges it.
        let local = [changes("admin", &["data/db.sqlite3"])];
        assert_eq!(unbuilt_servers(&local, &servers()), strings(&["admin"]));
        assert!(!plan(&["data/db.sqlite3"]).blockers.is_empty());
    }

    #[test]
    fn servers_out_of_date_come_in_the_order_they_were_given() {
        let mut reversed = servers();
        reversed.reverse();
        let both = [
            changes("admin", &["admin/a.ts"]),
            changes("web", &["web/next.config.ts"]),
        ];
        assert_eq!(unbuilt_servers(&both, &reversed), strings(&["web", "admin"]));
    }

    #[test]
    fn servers_restart_in_the_order_they_were_given() {
        let mut reversed = servers();
        reversed.reverse();
        let result = plan_from_incoming(&strings(&["package.json"]), &policy(), &reversed);
        assert_eq!(result.restart, strings(&["web", "admin"]));
    }

    #[test]
    fn no_servers_and_no_dependency_paths_are_not_errors() {
        let none = PullPolicy::default();
        assert!(
            plan_from_incoming(&strings(&["anything.ts"]), &none, &[])
                .restart
                .is_empty()
        );
        assert!(!plan_from_incoming(&strings(&["package.json"]), &none, &servers()).install);
        let many: Vec<ServerPolicy> = ["a", "b", "c"]
            .iter()
            .map(|id| ServerPolicy {
                id: (*id).to_string(),
                rule: RestartRule::IfPrefixed(Vec::new()),
            })
            .collect();
        assert_eq!(
            plan_from_incoming(&strings(&["package.json"]), &policy(), &many).restart,
            strings(&["a", "b", "c"])
        );
    }

    #[test]
    fn unless_restarts_for_what_is_outside_the_listed_prefixes() {
        let rule = RestartRule::Unless(strings(&["web/", "docs/"]));
        // Passing examples (it restarts): anything outside. Failing examples (it does not): everything inside, nothing, tests, and root documents.
        assert!(rule.matches(&strings(&["lib/a.ts"])));
        assert!(rule.matches(&strings(&["web/a.ts", "lib/a.ts"])));
        assert!(!rule.matches(&strings(&["web/a.ts", "docs/b.md"])));
        assert!(!rule.matches(&[]));
        assert!(!rule.matches(&strings(&["lib/a.test.ts", "lib/b.test.tsx", "README.md"])));
        // A document inside a directory is not exempt: only the root ones are.
        assert!(rule.matches(&strings(&["lib/notes.md"])));
    }

    #[test]
    fn if_prefixed_means_the_listed_directories_and_names() {
        let rule = RestartRule::IfPrefixed(strings(&["web/", "lib/", "package.json"]));
        let cases: &[(&str, &[&str], bool)] = &[
            ("a file under a listed directory", &["web/app/page.tsx"], true),
            ("a file directly in one", &["lib/a.ts"], true),
            ("a whole file name, which is its own prefix", &["package.json"], true),
            (
                "one match among several paths is enough",
                &["docs/x.md", "lib/a.ts"],
                true,
            ),
            ("nothing listed", &["docs/x.md", "admin/a.ts"], false),
            ("no changes at all", &[], false),
            // The prefix is text, not a path segment: a trailing slash is what confines `lib/` to that directory.
            (
                "a sibling directory whose name merely starts the same",
                &["libs/other.ts"],
                false,
            ),
            (
                "a file whose name merely starts the same as a listed one",
                &["package.json.bak"],
                true,
            ),
            (
                "a listed name deeper down is not a prefix",
                &["app/package.json"],
                false,
            ),
            // Unlike `Unless`, nothing is exempt here.
            (
                "a test file under a listed directory still counts",
                &["lib/a.test.ts"],
                true,
            ),
            (
                "a document under a listed directory still counts",
                &["web/notes.md"],
                true,
            ),
        ];
        for (name, paths, restarts) in cases {
            assert_eq!(rule.matches(&strings(paths)), *restarts, "{name}");
        }
        assert!(!RestartRule::IfPrefixed(Vec::new()).matches(&strings(&["anything.ts"])));
    }

    #[test]
    fn only_the_dirty_paths_a_pull_would_overwrite_conflict() {
        let dirty = strings(&["data/db.sqlite3", "admin/app/page.tsx"]);
        assert_eq!(
            conflicting_dirty_paths(&dirty, &strings(&["admin/app/page.tsx", "lib/x.ts"])),
            strings(&["admin/app/page.tsx"])
        );
        assert!(conflicting_dirty_paths(&strings(&["data/db.sqlite3"]), &strings(&["lib/x.ts"])).is_empty());
    }

    #[test]
    fn describe_plan_names_what_will_run() {
        // The language is not forced here, so the checks hold for the words that are the same in both: the commands and the ids.
        let described = describe_plan(&plan(&["package.json"]), "npm");
        assert!(described.starts_with("npm install / "), "{described}");
        assert!(described.contains("admin") && described.contains("web"), "{described}");
        // The row has to name the command that will actually run: a bun checkout told it was going to run `npm install` said something untrue.
        assert!(describe_plan(&plan(&["package.json"]), "bun").starts_with("bun install / "));
        assert!(describe_plan(&plan(&["package.json"]), "pnpm").contains("pnpm install"));
        assert_ne!(
            describe_plan(&plan(&["data/db.sqlite3"]), "npm"),
            describe_plan(&plan(&["web/app/page.tsx"]), "npm")
        );
        assert!(!describe_plan(&plan(&["data/db.sqlite3"]), "npm").contains("install"));
        assert!(!describe_plan(&plan(&["web/app/page.tsx"]), "npm").contains("install"));
    }

    fn hook(label: &str, run_on: Option<&[&str]>) -> AfterPullHook {
        AfterPullHook {
            label: label.to_string(),
            command: "npm".to_string(),
            args: Vec::new(),
            run_on: run_on.map(strings),
        }
    }

    #[test]
    fn hooks_run_when_they_are_ungated_or_their_path_arrives() {
        let hooks = vec![
            hook("always", None),
            hook("cron:restore", Some(&["cron/schedule.json"])),
            hook("warm:cache", Some(&["web/app/page.tsx", "web/app/layout.tsx"])),
        ];
        let labels = |paths: &[&str]| -> Vec<String> {
            hooks_to_run(&hooks, &strings(paths))
                .iter()
                .map(|hook| hook.label.clone())
                .collect()
        };
        let cases: &[(&str, &[&str], &[&str])] = &[
            (
                "a pull that touches nothing gated still runs the ungated one",
                &["README.md"],
                &["always"],
            ),
            (
                "a gated hook runs when its path arrives",
                &["cron/schedule.json"],
                &["always", "cron:restore"],
            ),
            (
                "two gates can match at once",
                &["cron/schedule.json", "web/app/page.tsx"],
                &["always", "cron:restore", "warm:cache"],
            ),
            // The whole path is compared, not a prefix.
            (
                "a path that merely starts the same does not match",
                &["cron/schedule.json.bak"],
                &["always"],
            ),
            (
                "the order is the config's, not the order the paths arrived in",
                &["web/app/page.tsx", "cron/schedule.json"],
                &["always", "cron:restore", "warm:cache"],
            ),
        ];
        for (name, paths, expected) in cases {
            assert_eq!(labels(paths), strings(expected), "{name}");
        }
        assert!(hooks_to_run(&[], &strings(&["cron/schedule.json"])).is_empty());
        let gated = vec![hook("cron:restore", Some(&["cron/schedule.json"]))];
        assert!(hooks_to_run(&gated, &strings(&["lib/x.ts"])).is_empty());
    }
}
