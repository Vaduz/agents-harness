//! The two role words of an agent session, `organizer` and `worker`: the one place they are written as values. Whatever compares a role with a word, builds a name or a path from one, writes one into a record, or lists them reads these constants.
//!
//! Built from the words, so they read the constants: the path of a role prompt (`prompts/<role>.md`, from `role_rel` and the list of the role prompts a check reads), the role field of the task records (`Role::as_str`), and the line that starts a pane (`AGENT_ROLE=<role>`).
//! Other vocabularies that only share the spelling, so they keep their own form: the JSON key `worker` of the task records (the number of a Worker), the keys of the settings (`organizer_reply`, `worker_reply`), and the grammar of the `--to` argument of `harness message send` (`organizer`, `worker:<number>`), which a person types.

/// The role that runs the session of the repository: it may restart other panes, manage Workers and stop sessions.
pub const ORGANIZER: &str = "organizer";

/// The role that works on an assigned Issue: the one that is restarted, added and removed.
pub const WORKER: &str = "worker";

/// The name of the environment variable that carries the role of a session. The launch line puts it on the command that starts the agent (`AGENT_ROLE=<role>`), and everything that reads the role of a session (the hooks, `tmux_server::current_role`, the reading of another process or pane, the records of `recall`) reads this name. There is no setting for it.
pub const ENV: &str = "AGENT_ROLE";

/// Every role, in the order they are named in texts (`organizer`, `worker`).
pub const ALL: &[&str] = &[ORGANIZER, WORKER];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_the_ones_the_launcher_and_the_records_carry() {
        assert_eq!(ORGANIZER, "organizer");
        assert_eq!(WORKER, "worker");
        assert_eq!(ALL, ["organizer", "worker"]);
    }

    // The layout files are YAML and cannot read `ENV`, so the name they write is tied here: each delivered layout (the Japanese original and the English translation) starts the Organizer's agent with `ENV=organizer`. Failing example: a layout that writes another name, or the constant changed alone.
    #[test]
    fn the_delivered_layouts_start_the_organizer_with_the_name_of_the_constant() {
        let layouts = [
            include_str!("../../../src/agents_harness/tmuxp.yaml"),
            include_str!("../../../src/agents_harness/locales/en/tmuxp.yaml"),
        ];
        let start = format!("shell_command: {ENV}={ORGANIZER} claude ");
        for layout in layouts {
            assert!(layout.contains(&start), "{start}");
            assert!(!layout.contains("shell_command: MY_ROLE=organizer claude "));
        }
        assert!(!"shell_command: MY_ROLE=organizer claude ".contains(&start));
    }

    #[test]
    fn all_holds_each_word_once_and_nothing_else() {
        assert!(ALL.contains(&ORGANIZER) && ALL.contains(&WORKER));
        assert_eq!(ALL.len(), 2);
        // Failing examples: other words, and the plural or capitalized forms.
        for other in ["", "Organizer", "workers", "reviewer"] {
            assert!(!ALL.contains(&other), "{other:?}");
        }
    }
}
