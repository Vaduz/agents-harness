//! Reading the layout (`layout_rel`): the panes to open, and the Worker numbers it names.
//!
//! The layout is held by the file `layout_rel` names, and the launcher only passes values to it through environment variables. Neither the directory names nor the arguments at launch are
//! written in the YAML. The Worker numbers are owned by the YAML, and this only reads the numbers that appear there, so adding a pane needs a fix in only one
//! place. It has no YAML parser and reads only the range the template uses.

use std::fs;
use std::path::Path;

use crate::launch::{Env, expand};
use crate::launch_layout::layout_rel;
use crate::{msg, pytext};

/// The session name the layout gives (`session_name:` at the top level), with the launcher's values expanded. Empty if the layout has none.
pub(super) fn session_name(text: &str, env: &Env) -> String {
    for raw in pytext::splitlines(text) {
        if let Some(value) = raw.strip_prefix("session_name:") {
            return expand(
                pytext::strip(value.trim_matches(|c| c == '"' || c == '\'' || c == ' ')),
                env,
            );
        }
    }
    String::new()
}

/// One pane of the layout (directory, command).
#[derive(Default)]
struct Pane {
    dir: String,
    command: String,
}

/// One window of the layout.
#[derive(Default)]
struct Window {
    name: String,
    dir: String,
    panes: Vec<Pane>,
}

/// Reads the layout. Returns the session's directory and the panes of each window.
///
/// The form where `- window_name:` entries line up under `windows:` and
/// `- start_directory:` / `shell_command:` line up under their `panes:`, and a string-only pane (`- claude` = command only).
fn layout(text: &str) -> (String, Vec<Window>) {
    let mut session_dir = String::new();
    let mut windows: Vec<Window> = Vec::new();
    let mut panes_indent: i64 = -1;
    for raw in pytext::splitlines(text) {
        let line = pytext::strip(raw);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let indent = (raw.len() - raw.trim_start_matches(' ').len()) as i64;
        let item = line.starts_with("- ");
        let body = if item { pytext::strip(&line[2..]) } else { line };
        let (key, value) = body.split_once(':').unwrap_or((body, ""));
        let (key, value) = (pytext::strip(key), pytext::strip(value));
        if indent == 0 && key == "start_directory" {
            session_dir = value.to_string();
            continue;
        }
        if key == "panes" && value.is_empty() {
            panes_indent = indent;
            continue;
        }
        if item && (panes_indent < 0 || indent <= panes_indent) {
            // The start of a window (an item at a shallower position than `panes:`).
            windows.push(Window::default());
            panes_indent = -1;
        }
        let Some(window) = windows.last_mut() else {
            continue;
        };
        if panes_indent < 0 {
            // Not yet inside `panes:` = a key of the window itself.
            if key == "window_name" {
                window.name = value.to_string();
            } else if key == "start_directory" {
                window.dir = value.to_string();
            }
            continue;
        }
        if item {
            window.panes.push(Pane::default());
            if value.is_empty() && !body.is_empty() {
                // A string-only pane is the command itself (tmuxp's way of writing).
                window.panes.last_mut().unwrap().command = body.to_string();
                continue;
            }
        }
        let Some(pane) = window.panes.last_mut() else {
            continue;
        };
        if key == "start_directory" {
            pane.dir = value.to_string();
        } else if key == "shell_command" {
            pane.command = value.to_string();
        }
    }
    (session_dir, windows)
}

/// A pane to open, as `--check` lists it: its name, the directory it opens in, and its command, with the values of the layout expanded.
#[derive(Debug, PartialEq)]
pub(super) struct Opening {
    pub(super) name: String,
    pub(super) place: String,
    pub(super) command: String,
}

/// Lists the panes to open.
///
/// The directory is not carried over from the previous pane. A pane without one inherits the window's directory, and if that is also absent, the session's directory
/// (the same direction as tmuxp's resolution). When it was carried over, merely reordering the panes paired them with a different directory.
///
/// Stopping a pane without one is not adopted. Inheriting is a correct way to write a layout, and the template itself uses it in the organizer pane.
/// Stopping the launch for the sake of listing would make the launch fail for a display reason. Instead, it prints where it was inherited from.
pub(super) fn panes(text: &str, env: &Env, root: &Path) -> Vec<Opening> {
    let (session_dir, windows) = layout(text);
    let mut out = Vec::new();
    for window in &windows {
        for (index, pane) in window.panes.iter().enumerate() {
            let name = format!(
                "{}/{}",
                if window.name.is_empty() { "window" } else { &window.name },
                index + 1
            );
            let root_text = root.display().to_string();
            let place = [&pane.dir, &window.dir, &session_dir]
                .into_iter()
                .find(|dir| !dir.is_empty())
                .unwrap_or(&root_text);
            let source = if !pane.dir.is_empty() {
                String::new()
            } else if !window.dir.is_empty() {
                msg!("start.from_window", "（window から）")
            } else {
                msg!("start.from_session", "（session から）")
            };
            out.push(Opening {
                name,
                place: format!("{}{source}", expand(place, env)),
                command: expand(&pane.command, env),
            });
        }
    }
    out
}

/// Turns the bytes of the layout into text. For bytes that are not UTF-8, returns the line saying where.
fn decode_layout(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|err| crate::reasons::utf8_error(err.as_bytes(), err.utf8_error()))
}

/// Reads the layout (`layout_rel`). If it is absent or cannot be read, returns the line to print.
pub(super) fn read_layout(root: &Path) -> Result<String, String> {
    let rel = layout_rel(root);
    let config_file = root.join(&rel);
    if !config_file.is_file() {
        return Err(msg!(
            "start.no_config",
            "{path}（ハーネスの配置）が無い。`harness sync` を実行すると配布される",
            path = rel
        ));
    }
    match fs::read(&config_file) {
        Ok(bytes) => decode_layout(bytes),
        Err(err) => Err(msg!(
            "start.unreadable",
            "{path} を読めない: {err}",
            path = config_file.display(),
            err = err
        )),
    }
}

#[cfg(test)]
mod tests {
    //! Checks how the layout is read: the panes and where each opens, the Worker numbers, and the bytes that are not UTF-8.
    use super::super::fixtures::{CODEX_LINE, env, window, yaml};
    use super::*;

    #[test]
    fn panes_follow_tmuxp() {
        type Case<'a> = (&'a str, String, Vec<(&'a str, &'a str, &'a str)>);

        // (name, layout, expected list of panes). The expectation is (name, directory, command).
        let codex = format!(
            "      - start_directory: ${{AGENT_REPO_ROOT}}2\n        shell_command: {}\n",
            CODEX_LINE.replace("{role}", "w.md")
        );
        let cases: Vec<Case> = vec![
            (
                "a pane that sets a start directory keeps it",
                yaml(&[window(
                    "workers",
                    "      - start_directory: ${AGENT_REPO_ROOT}2\n        shell_command: claude\n",
                    "",
                )]),
                vec![("workers/1", "/repo2", "claude")],
            ),
            (
                "a pane without a start directory inherits it from the session",
                yaml(&[window("organizer", "      - shell_command: claude\n", "")]),
                vec![("organizer/1", "/repo（session から）", "claude")],
            ),
            (
                "if the window has a start directory, that one is inherited",
                yaml(&[window("side", "      - shell_command: claude\n", "/elsewhere")]),
                vec![("side/1", "/elsewhere（window から）", "claude")],
            ),
            (
                "not carried over from the previous pane",
                yaml(&[window(
                    "organizer",
                    "      - start_directory: ~/Code/other\n        shell_command: codex\n      - shell_command: claude\n",
                    "",
                )]),
                vec![
                    ("organizer/1", "~/Code/other", "codex"),
                    ("organizer/2", "/repo（session から）", "claude"),
                ],
            ),
            (
                "a pane with no command is also listed (shell only)",
                yaml(&[window("organizer", "      - start_directory: ${AGENT_REPO_ROOT}\n", "")]),
                vec![("organizer/1", "/repo", "")],
            ),
            (
                "a pane that is only a string is a command",
                yaml(&[window("organizer", "      - claude ${AGENT_WORKER_FLAGS}\n", "")]),
                vec![("organizer/1", "/repo（session から）", "claude -w")],
            ),
            (
                "numbering restarts across windows",
                yaml(&[
                    window("organizer", "      - shell_command: claude\n", ""),
                    window(
                        "workers",
                        "      - start_directory: ${AGENT_REPO_ROOT}2\n        shell_command: claude\n",
                        "",
                    ),
                ]),
                vec![
                    ("organizer/1", "/repo（session から）", "claude"),
                    ("workers/1", "/repo2", "claude"),
                ],
            ),
            (
                "comments and blank lines are skipped",
                yaml(&[window(
                    "organizer",
                    "      # 役割文はペインごとに読み込ませる。\n\n      - shell_command: claude\n",
                    "",
                )]),
                vec![("organizer/1", "/repo（session から）", "claude")],
            ),
            (
                "a Codex pane starts with codex update && and expands the Codex flags",
                yaml(&[window("workers", &codex, "")]),
                vec![(
                    "workers/1",
                    "/repo2",
                    "codex update && AGENT_ROLE=worker codex -s read-only -c developer_instructions=\"$(cat w.md)\"",
                )],
            ),
        ];
        for (label, text, want) in cases {
            let got = panes(&text, &env(), Path::new("/fallback"));
            let want: Vec<Opening> = want
                .iter()
                .map(|(name, place, command)| Opening {
                    name: name.to_string(),
                    place: place.to_string(),
                    command: command.to_string(),
                })
                .collect();
            assert_eq!(got, want, "{label}");
        }
    }

    #[test]
    fn the_session_name_is_read_from_the_top_level_and_expanded() {
        let rows: &[(&str, &str)] = &[
            ("session_name: ${AGENT_REPO_NAME}\nwindows:\n", "repo"),
            ("session_name: \"fixed\"\n", "fixed"),
            // A nested key of the same name is not the session's.
            ("windows:\n  - session_name: nested\n", ""),
            ("windows:\n", ""),
        ];
        for (text, want) in rows {
            assert_eq!(session_name(text, &env()), *want, "{text:?}");
        }
    }

    #[test]
    fn the_layout_must_be_utf8() {
        assert_eq!(
            decode_layout("session_name: 日本語\n".as_bytes().to_vec()),
            Ok("session_name: 日本語\n".to_string()),
            "passing example: UTF-8 is read as is"
        );
        let broken = decode_layout(vec![b'a', 0xff, b'b'])
            .expect_err("failing example: bytes that are not UTF-8 cannot be read");
        assert_eq!(broken, "UTF-8 として読めない（先頭から 1 バイトの位置の 0xff が不正）");
    }
}
