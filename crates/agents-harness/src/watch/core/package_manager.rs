//! Which package manager a checkout uses, and what to run with it. Pure: the answer is read off a directory listing.
//!
//! Two places need it and they must not disagree. A server's `<pm> run <script>` and the install that follows a dependency change `<pm> install` use the
//! same manager: running one project with two managers is how a package-lock.json appears in a bun repository and how `node_modules` stops matching what the lockfile pins.

/// Which lockfile means which manager, **in the order they are looked for**. The order is the whole content of this list, because a clone with several lockfiles
/// is ordinary: a repository that moved from npm to bun and never deleted package-lock.json still installs with bun. The first hit wins, so npm is last.
/// It is also the answer for a clone with no lockfile at all, which is an npm clone nobody has installed yet. corepack's `packageManager` field is not read.
const LOCKFILES: [(&str, &str); 5] = [
    ("bun.lock", "bun"),
    ("bun.lockb", "bun"),
    ("pnpm-lock.yaml", "pnpm"),
    ("yarn.lock", "yarn"),
    ("package-lock.json", "npm"),
];

/// The manager for a directory, and the lockfile it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub manager: &'static str,
    /// The lockfile it was read from, or None when there was none. It is also what counts as a dependency change, so the caller needs the name and not only the manager.
    pub lockfile: Option<&'static str>,
}

/// The package manager for a directory holding these entries.
pub fn package_manager_for(entries: &[String]) -> Choice {
    LOCKFILES
        .iter()
        .find(|(lockfile, _)| entries.iter().any(|entry| entry == lockfile))
        .map_or(
            Choice {
                manager: "npm",
                lockfile: None,
            },
            |(lockfile, manager)| Choice {
                manager,
                lockfile: Some(lockfile),
            },
        )
}

/// How to install with a given manager. All four spell it the same way today. It is a function rather than a template because this is the one place to change if one of them ever
/// needs an argument (a frozen install, say).
pub fn install_command(manager: &str) -> (String, Vec<String>) {
    (manager.to_string(), vec!["install".to_string()])
}

/// How to run a script with a manager: `<pm> run <script>`.
pub fn run_command(manager: &str, script: &str) -> (String, Vec<String>) {
    (manager.to_string(), vec!["run".to_string(), script.to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| (*name).to_string()).collect()
    }

    #[test]
    fn the_manager_is_read_off_the_lockfile_names_in_order() {
        let cases: &[(&str, &[&str], &str, Option<&str>)] = &[
            (
                "npm",
                &["package.json", "package-lock.json"],
                "npm",
                Some("package-lock.json"),
            ),
            ("bun", &["package.json", "bun.lock"], "bun", Some("bun.lock")),
            (
                "bun, binary lockfile",
                &["package.json", "bun.lockb"],
                "bun",
                Some("bun.lockb"),
            ),
            (
                "pnpm",
                &["package.json", "pnpm-lock.yaml"],
                "pnpm",
                Some("pnpm-lock.yaml"),
            ),
            ("yarn", &["package.json", "yarn.lock"], "yarn", Some("yarn.lock")),
            // The case the order exists for: a repository that moved to bun and left the old lockfile behind installs with bun.
            (
                "bun beside a leftover package-lock.json",
                &["bun.lock", "package-lock.json"],
                "bun",
                Some("bun.lock"),
            ),
            (
                "pnpm beside a leftover yarn.lock",
                &["yarn.lock", "pnpm-lock.yaml"],
                "pnpm",
                Some("pnpm-lock.yaml"),
            ),
            ("no lockfile at all", &["package.json", "src"], "npm", None),
            ("an empty directory", &[], "npm", None),
            // A near miss does not match: this reader only sees names.
            ("a near miss", &["package-lock.json.bak", "bun.lock.txt"], "npm", None),
        ];
        for (name, listing, manager, lockfile) in cases {
            assert_eq!(
                package_manager_for(&entries(listing)),
                Choice {
                    manager,
                    lockfile: *lockfile
                },
                "{name}"
            );
        }
    }

    #[test]
    fn the_commands_are_what_runs_against_the_checkout() {
        for manager in ["npm", "bun", "pnpm", "yarn"] {
            assert_eq!(
                install_command(manager),
                (manager.to_string(), vec!["install".to_string()])
            );
            assert_eq!(
                run_command(manager, "dev"),
                (manager.to_string(), vec!["run".to_string(), "dev".to_string()])
            );
        }
    }
}
