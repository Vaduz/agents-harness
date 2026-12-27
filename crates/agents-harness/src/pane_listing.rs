//! The one reading of a `tmux list-panes` line: the format tmux is asked for, the separator between its fields, and the row it is read into. Pure: it touches neither tmux nor the machine.
//!
//! Every reader of a pane list (the Worker manager's session listing, the dashboard's listing of every pane, the tmux session of a pane for a message) asks for this format with its own scope (`-a`, or `-s -t <session>`)
//! and reads the output with `parse`, so no reader reads a line another way. A reader takes the fields it needs.

/// The pane option that marks a Worker pane with its clone number.
pub const WORKER_OPTION: &str = "@agents-harness-worker";

/// What separates the fields of a line. A tab or any other control character would do, but tmux prints a control character as `_` when the locale is not UTF-8
/// (measured with tmux 3.4 and an environment without `LANG`: the launcher, which runs outside a pane, got `_` and found no Worker), so the separator is printable ASCII. A space is not used either,
/// because a session name, a window name and a command contain spaces.
const SEPARATOR: &str = "~|~";

/// The fields asked for, in the order `parse` reads them, before the last one (the value of `WORKER_OPTION`, which `format` builds from the constant).
const FIELDS: [&str; 7] = [
    "#{pane_id}",
    "#{session_name}",
    "#{window_id}",
    "#{window_name}",
    "#{pane_pid}",
    "#{pane_current_command}",
    "#{pane_current_path}",
];
/// One pane as tmux says it. Nothing is checked beyond the number of fields: whether the id is a pane id, or whether the pid is a number, is for the reader to decide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedPane {
    pub pane: String,
    pub session: String,
    pub window_id: String,
    pub window_name: String,
    /// `pane_pid`, the pane's root process (None if tmux printed something that is not a number).
    pub pid: Option<i64>,
    /// `pane_current_command`, what the pane runs in the foreground.
    pub command: String,
    pub path: String,
    /// The value of the Worker pane option (empty if none).
    pub marked: String,
}

/// The format to give `list-panes -F` (or `display-message -p`). It pairs one-to-one with `parse`.
pub fn format() -> String {
    let mut fields: Vec<String> = FIELDS.iter().map(ToString::to_string).collect();
    fields.push(format!("#{{{WORKER_OPTION}}}"));
    fields.join(SEPARATOR)
}

/// Reads the output of `tmux list-panes -F <format()>`. A line that does not have every field is skipped: one broken line does not make the other panes unusable.
pub fn parse(stdout: &str) -> Vec<ListedPane> {
    stdout
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(SEPARATOR).collect();
            let [pane, session, window_id, window_name, pid, command, path, marked] = fields[..] else {
                return None;
            };
            Some(ListedPane {
                pane: pane.to_string(),
                session: session.to_string(),
                window_id: window_id.to_string(),
                window_name: window_name.to_string(),
                pid: pid.parse().ok(),
                command: command.to_string(),
                path: path.to_string(),
                marked: marked.to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(fields: [&str; 8]) -> String {
        fields.join(SEPARATOR)
    }

    #[test]
    fn the_format_has_one_field_for_each_field_of_a_row() {
        let sample = line(["%1", "s", "@1", "w", "10", "zsh", "/p", "2"]);
        assert_eq!(format().split(SEPARATOR).count(), 8);
        assert_eq!(parse(&sample).len(), 1);
        assert_eq!(parse(&sample)[0].marked, "2");
    }

    #[test]
    fn the_last_field_of_the_format_is_the_worker_option_named_by_the_constant() {
        assert!(format().ends_with(&format!("{SEPARATOR}#{{{WORKER_OPTION}}}")));
    }

    #[test]
    fn a_session_name_a_window_name_and_a_command_with_a_space_are_kept_whole() {
        let sample = line([
            "%3",
            "my session",
            "@2",
            "a b",
            "3359",
            "tmux: server",
            "/w/app one",
            "",
        ]);
        let rows = parse(&sample);
        assert_eq!(rows.len(), 1);
        assert_eq!(
            (
                rows[0].session.as_str(),
                rows[0].window_name.as_str(),
                rows[0].command.as_str()
            ),
            ("my session", "a b", "tmux: server")
        );
        assert_eq!((rows[0].path.as_str(), rows[0].marked.as_str()), ("/w/app one", ""));
        assert_eq!(rows[0].pid, Some(3359));
    }

    #[test]
    fn a_line_without_every_field_is_skipped_and_a_pid_that_is_not_a_number_is_none() {
        let text = [
            line(["%1", "s", "@1", "w", "10", "zsh", "/p", ""]),
            "nonsense".to_string(),
            "%2 s".to_string(),
            "%3~|~s~|~@1~|~w~|~10~|~zsh~|~/p".to_string(),
            line(["%4", "s", "@1", "w", "abc", "zsh", "/p", ""]),
            String::new(),
        ]
        .join("\n");
        let rows = parse(&text);
        let got: Vec<(&str, Option<i64>)> = rows.iter().map(|row| (row.pane.as_str(), row.pid)).collect();
        assert_eq!(got, [("%1", Some(10)), ("%4", None)]);
        assert!(parse("").is_empty());
    }
}
