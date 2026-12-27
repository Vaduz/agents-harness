//! Linters decided by file extension: the table, which linters are active in a repository, and how the given paths are divided
//! by linter (→ src/agents_harness/docs/languages.md#拡張子から-linter-を決める).
//!
//! The same idea as the language guard of Node is used for the linters chosen by extension. The linters made active by the extensions of tracked
//! files (`active`) and the table that divides the given paths by linter (`group`) are decided in this one place. The tool binaries
//! are resolved in `super::tools` (mise first, then PATH).

use std::collections::BTreeSet;
use std::path::Path;

use crate::config::{self, defaults, typed, value::Value};
use crate::pypath;

/// One row of the linter table.
pub struct Linter {
    pub name: &'static str,
    pub extensions: &'static [&'static str],
    /// When narrowing by location (a prefix relative to the root). If empty, no narrowing.
    pub prefix: &'static str,
    pub tool: &'static str,
    /// The backend binary (needed by mise to install this tool).
    pub requires: &'static [&'static str],
    /// Other tools called from PATH.
    pub uses: &'static [&'static str],
    pub command: &'static [&'static str],
    /// The files doctor puts in a temporary directory to see that the resolved tool starts and reports: the path (it is
    /// a target of this linter), a content with no finding, and a content with a finding.
    pub probe: Probe,
}

/// The files of one linter's probe (→ `Linter::probe`).
pub struct Probe {
    pub path: &'static str,
    pub clean: &'static str,
    pub flawed: &'static str,
}

/// Extension (and location) → that linter. This table is the source of truth and is not copied into documents or the distributed settings
/// (→ src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない). The versions of the tools are held by
/// `.config/mise/conf.d/harness-tools.toml`
/// (→ src/agents_harness/docs/layout.md#ハーネスが要る-cli-の道具は-mise-の-confd-に置く).
///
/// `command` is written to apply the harness's minimal set. With the default, some tools produce a flood of style findings, and turning a repository red with a style it
/// did not choose gets the tool itself switched off (the measurement is in
/// src/agents_harness/docs/languages.md#拡張子から-linter-を決める). No ready-made tool is applied to `.md`. The document checks are held by
/// the 3 in `crates/agents-harness/src/doc/`.
pub const LINTERS: &[Linter] = &[
    Linter {
        name: "shellcheck",
        extensions: &[".sh"],
        prefix: "",
        tool: "shellcheck",
        requires: &[],
        uses: &[],
        command: &["shellcheck"],
        probe: Probe {
            path: "probe.sh",
            clean: "#!/bin/sh\ntrue\n",
            flawed: "#!/bin/sh\necho $1\n",
        },
    },
    Linter {
        name: "ruff",
        extensions: &[".py"],
        prefix: "",
        tool: "ruff",
        requires: &[],
        uses: &[],
        // `--isolated` is so that the repository-side settings are not read (the rules that apply do not differ between machine and repository). `--no-cache` is so that
        // the check does not drop `.ruff_cache/` into the repository.
        command: &["ruff", "check", "--isolated", "--no-cache", "--select", "E4,E7,E9,F"],
        probe: Probe {
            path: "probe.py",
            clean: "x = 1\n",
            flawed: "import os\n",
        },
    },
    Linter {
        name: "yamllint",
        extensions: &[".yml", ".yaml"],
        prefix: "",
        tool: "yamllint",
        // The pipx backend binary. mise cannot install this tool without uv or pipx, so when installing, it is named together
        // (measured: on a machine without it, it fails with "pipx is required to install yamllint but was not found").
        requires: &["uv"],
        uses: &[],
        // `relaxed` downgrades line length, document start, and truthy to warnings (exit 0 on a warning).
        command: &["yamllint", "-d", "relaxed"],
        probe: Probe {
            path: "probe.yml",
            clean: "a: 1\n",
            flawed: "a: [\n",
        },
    },
    Linter {
        name: "taplo",
        extensions: &[".toml"],
        prefix: "",
        tool: "taplo",
        requires: &[],
        uses: &[],
        command: &["taplo", "lint"],
        probe: Probe {
            path: "probe.toml",
            clean: "a = 1\n",
            flawed: "a = \n",
        },
    },
    Linter {
        name: "actionlint",
        extensions: &[".yml", ".yaml"],
        // It looks at the meaning of the workflow, not the YAML syntax, so it is narrowed by location.
        prefix: ".github/workflows/",
        tool: "actionlint",
        requires: &[],
        // Passes the content of `run:` to the external shellcheck. The callee is looked up from PATH, so the directory of the binary resolved here is put
        // at the head of PATH so that the declared version is picked up (measured: on a machine without it, the integration silently drops out and the exit is 0).
        uses: &["shellcheck"],
        command: &["actionlint"],
        probe: Probe {
            path: ".github/workflows/probe.yml",
            clean: "on: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    steps:\n      - run: \"true\"\n",
            flawed: "on: push\njobs:\n  j:\n    runs-on: ubuntu-latest\n    stepz: []\n",
        },
    },
];

pub fn linter(name: &str) -> Option<&'static Linter> {
    LINTERS.iter().find(|linter| linter.name == name)
}

fn settings() -> Vec<(String, Value)> {
    config::section::values("linters", &defaults::defaults("linters"))
}

pub fn enabled() -> bool {
    typed::truthy(&settings(), "ENABLED")
}

pub fn install_enabled() -> bool {
    let values = settings();
    typed::truthy(&values, "ENABLED") && typed::truthy(&values, "INSTALL")
}

/// The names of linters set not to run (names not in the table are returned as they are. doctor picks them up).
pub fn skipped() -> Vec<String> {
    typed::texts(&settings(), "SKIP")
}

/// Whether a path relative to the repository root is a target of that linter.
pub fn matches(name: &str, rel: &str) -> bool {
    let Some(spec) = linter(name) else { return false };
    if !spec.extensions.contains(&pypath::suffix(rel)) {
        return false;
    }
    spec.prefix.is_empty() || rel.starts_with(spec.prefix)
}

/// Divides the given paths by linter (in the order of the table). Linters switched off by the settings are not output. One path can go into 2 linters
/// (a workflow YAML goes into both yamllint and actionlint). The tool that looks at syntax and the tool that looks at meaning are different things, so
/// they are not merged into one.
pub fn group(paths: &[String]) -> Vec<(&'static str, Vec<String>)> {
    let values = settings();
    if !typed::truthy(&values, "ENABLED") {
        return Vec::new();
    }
    let skip: BTreeSet<String> = typed::texts(&values, "SKIP").into_iter().collect();
    LINTERS
        .iter()
        .filter(|spec| !skip.contains(spec.name))
        .map(|spec| {
            (
                spec.name,
                paths
                    .iter()
                    .filter(|rel| matches(spec.name, rel))
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, hits)| !hits.is_empty())
        .collect()
}

/// The names of the linters active in that repository. The trigger is the extensions of tracked files. If there are none, it is not active (so that an empty repository
/// just created from the template is not told about missing tools over and over).
pub fn active(root: &Path) -> Vec<&'static str> {
    group(&super::tracked_files(root))
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workflow_yaml_goes_to_both_linters() {
        assert!(matches("yamllint", ".github/workflows/ci.yml"));
        assert!(matches("actionlint", ".github/workflows/ci.yml"));
        assert!(!matches("actionlint", "config/ci.yml"));
        assert!(!matches("nothing", "a.sh"));
    }
}
