//! How the arguments of an agent are built from `[launch]` in the settings. The launcher (`start`) and `restart` both read it, so it is one component here.
//!
//! It holds three things that change together when the way an agent is launched changes. The table of the four slots (which `[launch]` key and which environment variable of the
//! layout belong to an agent and a role), the expansion of a value (`${AGENT_REPO_ROOT}` and `${AGENT_REPO_NAME}` are filled in by the harness, not by the pane's shell), and the
//! rule that an Organizer on Fable does not use the advisor (→ docs/decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない).
//! The default values of the keys are owned by `launch()` in `crates/agents-harness/src/config/defaults.rs`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::config::value::Value;
use crate::role;

pub mod profile;

pub const CLAUDE: &str = "claude";
pub const CODEX: &str = "codex";

/// The table of environment variables (name → value).
pub type Env = HashMap<String, String>;

/// How to write the environment variables, in a value that is expanded.
static VAR_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\$\{(\w+)\}").unwrap());

/// The current environment (values that cannot be read are replaced when reading).
pub fn environ() -> Env {
    std::env::vars_os()
        .map(|(key, value)| (key.to_string_lossy().to_string(), value.to_string_lossy().to_string()))
        .collect()
}

/// Fills in `${NAME}` from `env`. A name that `env` does not have is left as it is.
pub fn expand(text: &str, env: &Env) -> String {
    VAR_RE
        .replace_all(text, |found: &regex::Captures| {
            env.get(&found[1]).cloned().unwrap_or_else(|| found[0].to_string())
        })
        .to_string()
}

/// The environment that a value of `[launch]` is expanded with: the current environment, the root and the name of the Organizer's clone.
///
/// `${AGENT_REPO_NAME}` is filled in by the harness. If left to the pane's shell, it becomes empty when opened in the environment of a tmux server that is already running.
pub fn base_env(root: &Path, name: &str) -> Env {
    let mut env = environ();
    env.insert("AGENT_REPO_ROOT".to_string(), root.display().to_string());
    env.insert("AGENT_REPO_NAME".to_string(), name.to_string());
    env.insert("AGENT_HARNESS_DIR".to_string(), harness_dir(root));
    env
}

/// The directory of the harness's files (the layout and the role prompts), from the root of the clone, without a trailing `/`. In the harness repository it is
/// the package `src/agents_harness`, and in a derived repository it is the location of delivered files `.agents/harness` (→ docs/distribution.md#派生リポジトリが持つもの).
pub fn harness_dir(root: &Path) -> String {
    if crate::config::repo_root::declares_harness(root) {
        crate::data::PACKAGE_PREFIX.trim_end_matches('/').to_string()
    } else {
        ".agents/harness".to_string()
    }
}

/// The path, from the root of the clone, of the role prompt (what the layout reads with `$(cat …)`). `start`, `restart`, `workers` and the dashboard's restart read the same one.
/// In the harness repository it is src/agents_harness/prompts/ inside the package, and in a derived repository it is the location of delivered files
/// `.agents/harness/prompts/` (→ docs/distribution.md#派生リポジトリが持つもの).
pub fn role_rel(role: &str, root: &Path) -> String {
    format!("{}/prompts/{role}.md", harness_dir(root))
}

/// One of the four places where flags are passed: the key of `[launch]` that holds them, and the environment variable that hands them to the layout.
/// claude and Codex have separate slots, and the flags of the two are never mixed (→ docs/decisions/restart.md#codex-のペインは-codex-update-を挟んで起動する).
pub struct Slot {
    pub agent: &'static str,
    pub role: &'static str,
    pub env: &'static str,
    pub key: &'static str,
}

/// The four slots, in the order the layout's variables are listed.
pub const SLOTS: [Slot; 4] = [
    Slot {
        agent: CLAUDE,
        role: role::ORGANIZER,
        env: "AGENT_ORGANIZER_FLAGS",
        key: "ORGANIZER_FLAGS",
    },
    Slot {
        agent: CLAUDE,
        role: role::WORKER,
        env: "AGENT_WORKER_FLAGS",
        key: "WORKER_FLAGS",
    },
    Slot {
        agent: CODEX,
        role: role::ORGANIZER,
        env: "AGENT_CODEX_ORGANIZER_FLAGS",
        key: "CODEX_ORGANIZER_FLAGS",
    },
    Slot {
        agent: CODEX,
        role: role::WORKER,
        env: "AGENT_CODEX_WORKER_FLAGS",
        key: "CODEX_WORKER_FLAGS",
    },
];

/// The slot of an agent and a role. Any agent other than Codex is claude, and any role other than an Organizer is a Worker.
pub fn slot(agent: &str, role: &str) -> &'static Slot {
    let [claude_organizer, claude_worker, codex_organizer, codex_worker] = &SLOTS;
    match (agent, role) {
        (CODEX, role::ORGANIZER) => codex_organizer,
        (CODEX, _) => codex_worker,
        (_, role::ORGANIZER) => claude_organizer,
        _ => claude_worker,
    }
}

impl Slot {
    /// The value of this slot in `[launch]` with `${NAME}` filled in from `env` (empty if the key is absent).
    pub fn value(&self, values: &[(String, Value)], env: &Env) -> String {
        let text = crate::config::typed::python_text(values, self.key);
        expand(&text, env)
    }

    /// Whether the flags of this slot get the advisor-off pair. Only an Organizer's claude flags do: a Worker and Codex are left as they are.
    pub fn turns_advisor_off(&self) -> bool {
        advisor_off_applies(self.agent, self.role)
    }
}

/// Whether an agent and a role are the ones that do not use the advisor when on Fable (a claude Organizer).
pub fn advisor_off_applies(agent: &str, role: &str) -> bool {
    agent == CLAUDE && role == role::ORGANIZER
}

/// The `--settings` value that turns the advisor tool off for the process. Claude Code applies the `env` of an inline `--settings` to its own process before it decides on the
/// advisor, and it merges with the `env` of the user's and the project's settings (claude 2.1.301, 2026-10-16). `{"advisorModel":""}` prints `Advisor: off` but the tool stays on, and `--advisor off`
/// stops the start (→ docs/decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない).
pub const ADVISOR_OFF_SETTINGS: &str = r#"{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}"#;

/// The model that the flags choose (the last `--model`, in the `--model <id>` and `--model=<id>` forms).
fn flag_model(flags: &[String]) -> Option<&str> {
    let mut model = None;
    let mut index = 0;
    while index < flags.len() {
        let flag = flags[index].as_str();
        index += 1;
        if flag == "--model" {
            model = flags.get(index).map(String::as_str);
            index += 1;
        } else if let Some(value) = flag.strip_prefix("--model=") {
            model = Some(value);
        }
    }
    model
}

/// Whether the flags choose a Fable model: the alias `fable`, or an id that begins with `claude-fable-` (a `[1m]`-style suffix is ignored).
fn chooses_fable(flags: &[String]) -> bool {
    flag_model(flags).is_some_and(|model| {
        let name = model.split('[').next().unwrap_or(model).to_lowercase();
        name == "fable" || name.starts_with("claude-fable-")
    })
}

/// The flags to append to an Organizer's claude flags so that its pane does not use the advisor (empty when nothing is appended). It is empty when the model is not Fable, when the flags
/// already turn the advisor tool off (a launch that is reused with `--resume` carries the pair from the earlier launch), and when the flags carry another `--settings`, because a second
/// `--settings` replaces the first instead of merging with it (claude 2.1.301, 2026-10-16), so the user's own file would be lost.
pub fn advisor_off_flags(flags: &[String]) -> Vec<String> {
    if !chooses_fable(flags) {
        return Vec::new();
    }
    let has_settings = flags
        .iter()
        .any(|flag| flag == "--settings" || flag.starts_with("--settings="));
    if has_settings {
        return Vec::new();
    }
    vec!["--settings".to_string(), ADVISOR_OFF_SETTINGS.to_string()]
}

#[cfg(test)]
mod tests {
    //! Checks the advisor rule, the keys of the four slots, and which agent and role are looked up to which slot.
    use super::*;
    use crate::config::defaults;
    use crate::pyshlex;

    #[test]
    fn the_advisor_is_off_only_for_a_fable_organizer() {
        let words = |text: &str| pyshlex::split_plain(text).expect("splits");
        let pair = vec!["--settings".to_string(), ADVISOR_OFF_SETTINGS.to_string()];
        // (description, the flags, whether the pair is appended). Failing examples and passing examples are in pairs.
        let rows: &[(&str, &str, bool)] = &[
            (
                "failing example: the alias fable",
                "--model fable --remote-control",
                true,
            ),
            ("failing example: the = form", "--model=fable", true),
            ("failing example: a claude-fable- id", "--model claude-fable-5-1", true),
            ("failing example: a trailing [1m] is ignored", "--model fable[1m]", true),
            ("failing example: uppercase", "--model Fable", true),
            (
                "failing example: the last --model decides (opus → fable)",
                "--model opus --model fable",
                true,
            ),
            ("passing example: opus", "--model opus", false),
            ("passing example: a sonnet id", "--model claude-sonnet-5-5", false),
            (
                "passing example: the last --model decides (fable → opus)",
                "--model fable --model opus",
                false,
            ),
            (
                "passing example: no --model (the model in the user settings is not read)",
                "--remote-control",
                false,
            ),
            ("passing example: --model without a value", "--model", false),
            (
                "passing example: a name that only contains fable",
                "--model not-fable",
                false,
            ),
            (
                "passing example: the value of --name is fable",
                "--name fable --model opus",
                false,
            ),
            (
                "passing example: already has the pair (flags reused by --resume)",
                &format!("--model fable --settings '{ADVISOR_OFF_SETTINGS}'"),
                false,
            ),
            (
                "passing example: the own --settings of the user is not replaced (a second one cancels the first)",
                "--model fable --settings /x/own.json",
                false,
            ),
            (
                "passing example: --settings in the = form",
                "--model fable --settings=/x/own.json",
                false,
            ),
        ];
        for (label, flags, want) in rows {
            let got = advisor_off_flags(&words(flags));
            assert_eq!(got, if *want { pair.clone() } else { Vec::new() }, "{label}: {flags}");
        }
        // The pair survives the shell: splitting the quoted text gives the JSON back as one word.
        assert_eq!(words(&pyshlex::join(&pair)), pair);
    }

    #[test]
    fn codex_flags_have_their_own_keys() {
        // The Codex flags passed to the layout come from a `[launch]` key separate from the claude flags. It also checks that the default values have them.
        let launch = defaults::defaults("launch");
        for (variable, key) in [
            ("AGENT_CODEX_WORKER_FLAGS", "CODEX_WORKER_FLAGS"),
            ("AGENT_CODEX_ORGANIZER_FLAGS", "CODEX_ORGANIZER_FLAGS"),
            ("AGENT_WORKER_FLAGS", "WORKER_FLAGS"),
        ] {
            let found = SLOTS.iter().find(|slot| slot.env == variable).map(|slot| slot.key);
            assert_eq!(found, Some(key), "{variable}");
            assert!(
                launch.iter().any(|(name, _)| *name == key),
                "the defaults have no {key}"
            );
        }
    }

    #[test]
    fn an_agent_and_a_role_are_looked_up_to_one_slot() {
        // (description, agent, role, the key). A role other than an Organizer is a Worker, and an agent other than Codex is claude.
        let rows: &[(&str, &str, &str, &str)] = &[
            ("claude Organizer", CLAUDE, "organizer", "ORGANIZER_FLAGS"),
            ("claude Worker", CLAUDE, "worker", "WORKER_FLAGS"),
            ("codex Organizer", CODEX, "organizer", "CODEX_ORGANIZER_FLAGS"),
            ("codex Worker", CODEX, "worker", "CODEX_WORKER_FLAGS"),
            ("an unknown role is a Worker", CLAUDE, "reviewer", "WORKER_FLAGS"),
            (
                "an unknown role is a Worker with codex too",
                CODEX,
                "reviewer",
                "CODEX_WORKER_FLAGS",
            ),
            (
                "an agent that is not codex is claude",
                "other",
                "organizer",
                "ORGANIZER_FLAGS",
            ),
            // A spelling that is not the Organizer's word is a Worker.
            (
                "Organizer with an uppercase letter is a Worker",
                CLAUDE,
                "Organizer",
                "WORKER_FLAGS",
            ),
            (
                "organizer with a trailing space is a Worker",
                CODEX,
                "organizer ",
                "CODEX_WORKER_FLAGS",
            ),
        ];
        for (label, agent, role, key) in rows {
            assert_eq!(slot(agent, role).key, *key, "{label}");
        }
        // The advisor rule is read from the word exactly. Failing example: another spelling of the Organizer.
        assert!(advisor_off_applies(CLAUDE, "organizer"));
        assert!(!advisor_off_applies(CLAUDE, "Organizer"));
        assert!(!advisor_off_applies(CODEX, "organizer"));
        // Only the claude Organizer's slot gets the advisor rule.
        let turned_off: Vec<&str> = SLOTS
            .iter()
            .filter(|slot| slot.turns_advisor_off())
            .map(|slot| slot.env)
            .collect();
        assert_eq!(turned_off, ["AGENT_ORGANIZER_FLAGS"]);
    }
}
