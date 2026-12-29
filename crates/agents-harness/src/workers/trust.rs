//! Detecting that a pane that `workers add` or `restart` just started is stopped at one of the agent's trust screens, and saying so in the output
//! (→ docs/decisions/restart.md#新しく始める-codex-が信頼の画面で止まったことを-workers-add-と-restart-が出力に出す and
//! docs/decisions/restart.md#新しく始める-claude-がフォルダの信頼の確認で止まったことを-workers-add-と-restart-が出力に出す).
//!
//! A Claude Code in a clone that its owner has not trusted yet asks one question before its input prompt is drawn: the folder (`Trust this folder?`; `Quick safety check` in older versions). Unlike Codex, nothing
//! is drawn before it (measured on Claude Code v2.1.317, 2026-11-03, and v2.1.358, 2026-12-28: the banner `Claude Code v…` never showed on a screen that also showed the question, sampled every 0.2 seconds),
//! so the banner means the start passed. The newer heading of Claude is the heading of Codex's folder screen too, and the two screens have different keys: the agent that was started tells them apart, not the text.
//!
//! A Codex in a clone that its owner has not trusted yet asks two questions before the first prompt runs: the folder (`Trust this folder?`), and then the hooks of the clone
//! (`Hooks need review`). The harness neither answers them nor writes the trust (the trust is recorded by Codex itself in the user's Codex settings); it reads the pane's
//! screen with `tmux capture-pane` and tells the Organizer which screen it stopped at. Only the headings are matched: the texts of the options differ by version
//! (measured on codex-cli 0.166.0, 2026-11-03: the second option of the folder screen was `Back to Agent Command Center`, while an earlier report quoted `Quit`).
//! The input prompt (`Ask Codex to do anything`) is already drawn about a second before the folder screen, so it does not mean the start passed; only the first prompt running
//! (`esc to interrupt` while it works, `Worked for` after) does.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::msg;

use crate::launch::CLAUDE;
use crate::process::tmux::{Tmux, Unanswered};

/// The heading of the folder trust screen of Codex, and of Claude Code since its newer wording (seen in 2.1.358).
const FOLDER_HEADING: &str = "Trust this folder?";

/// The older wording of the folder confirmation of Claude Code (seen up to 2.1.332). The whole question wraps in a narrow pane, so only its first words are matched.
const CLAUDE_OLD_FOLDER_HEADING: &str = "Quick safety check";

/// The banner that Claude Code draws once the folder confirmation is passed.
const CLAUDE_BANNER: &str = "Claude Code v";

/// The heading of the hook trust screen.
const HOOKS_HEADING: &str = "Hooks need review";

/// How long to watch. `codex update` runs before `codex` in the launch line, so the first screen can come several seconds after the line is typed.
pub const WINDOW: Duration = Duration::from_secs(45);

/// How often to read the screen.
pub const EVERY: Duration = Duration::from_secs(1);

/// The screen as one line of words: the block-element glyphs of the logo (U+2580–U+259F) are dropped and every run of whitespace, including a line break, becomes one space. A narrow pane wraps a
/// phrase at a word boundary (measured with Claude Code 2.1.325 and codex-cli 0.169.0 in isolated panes of 19 and 29 columns, 2026-11-16: `Claude` / `Code` / `v2.1.325` at 19, `Claude Code` and, after a line of the
/// logo, `v2.1.325` at 29; `Quick safety` / `check:` and `Trust this` / `folder? Codex` at 19), so a phrase is matched on this text and not on a line.
fn flatten(screen: &str) -> String {
    let kept: String = screen
        .chars()
        .map(|ch| {
            if ('\u{2580}'..='\u{259f}').contains(&ch) {
                ' '
            } else {
                ch
            }
        })
        .collect();
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The trust screen a pane is stopped at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The folder screen, with the heading that was matched (Claude Code has had two).
    Folder(&'static str),
    Hooks,
}

/// The trust screen that `screen` (the text of a pane of `agent`) shows, or None. The headings are matched and the options are not.
pub fn classify(agent: &str, screen: &str) -> Option<Screen> {
    let flat = flatten(screen);
    let screen = flat.as_str();
    if agent == CLAUDE {
        return [FOLDER_HEADING, CLAUDE_OLD_FOLDER_HEADING]
            .into_iter()
            .find(|heading| screen.contains(heading))
            .map(Screen::Folder);
    }
    if screen.contains(FOLDER_HEADING) {
        Some(Screen::Folder(FOLDER_HEADING))
    } else if screen.contains(HOOKS_HEADING) {
        Some(Screen::Hooks)
    } else {
        None
    }
}

/// Whether `screen` shows that the start of `agent` passed the trust screens. Codex: the first prompt is running or has run. Claude: the banner is drawn (it has no first prompt).
pub fn started(agent: &str, screen: &str) -> bool {
    let flat = flatten(screen);
    let screen = flat.as_str();
    if agent == CLAUDE {
        return screen.contains(CLAUDE_BANNER);
    }
    screen.contains("esc to interrupt") || screen.contains("Worked for ")
}

/// What a watch saw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// The pane is stopped at a trust screen.
    Stopped(Screen),
    /// The first prompt ran.
    Passed,
    /// Neither appeared in the time.
    Nothing,
    /// The time ran out and the last question to tmux was not answered: what the screen shows is not known.
    Unanswered(Unanswered),
}

/// Reads `pane` (of `agent`) every `every` for up to `window` and returns at the first trust screen or the first sign that the prompt ran. `before` is `pane_pid` from before a restart (None for a new pane).
/// A pane that no longer exists ends the watch with `Nothing`.
pub fn watch(tmux: &Tmux, agent: &str, pane: &str, before: Option<i64>, window: Duration, every: Duration) -> Seen {
    let deadline = Instant::now() + window;
    let mut unanswered;
    loop {
        unanswered = None;
        let restarted = match before {
            Some(old) => match tmux.pane_pid(pane) {
                Ok(Some(now)) => now != old,
                Ok(None) => return Seen::Nothing,
                // Asked again at the next turn: not answering does not say that the pane is gone.
                Err(late) => {
                    unanswered = Some(late);
                    false
                }
            },
            None => true,
        };
        if restarted {
            match tmux.ask(&["capture-pane", "-p", "-t", pane]) {
                Ok(Some(screen)) => {
                    if let Some(found) = classify(agent, &screen) {
                        return Seen::Stopped(found);
                    }
                    if started(agent, &screen) {
                        return Seen::Passed;
                    }
                }
                Ok(None) => return Seen::Nothing,
                Err(late) => unanswered = Some(late),
            }
        }
        if Instant::now() >= deadline {
            return unanswered.map_or(Seen::Nothing, Seen::Unanswered);
        }
        sleep(every);
    }
}

/// The lines to print for what a watch of `pane` saw over `window`.
pub fn report(agent: &str, pane: &str, seen: Seen, window: Duration) -> String {
    match seen {
        Seen::Stopped(Screen::Folder(heading)) if agent == CLAUDE => msg!(
            "workers.trust_claude_folder",
            "ペイン {pane} の claude が、フォルダの信頼の確認（{heading}）で止まっている。入力欄は出ていない。答え方は Organizer の役割プロンプトの「Claude のフォルダの信頼の確認」にある。",
            pane = pane,
            heading = heading
        ),
        Seen::Stopped(Screen::Folder(heading)) => msg!(
            "workers.trust_folder",
            "ペイン {pane} の codex が、フォルダの信頼の画面（{heading}）で止まっている。最初のプロンプトは実行されていない。この画面に答えると、続けてフックの信頼の画面（{next}）が表示される。答え方は Organizer の役割プロンプトの「Codex の信頼の画面」にある。",
            pane = pane,
            heading = heading,
            next = HOOKS_HEADING
        ),
        Seen::Stopped(Screen::Hooks) => msg!(
            "workers.trust_hooks",
            "ペイン {pane} の codex が、フックの信頼の画面（{heading}）で止まっている。最初のプロンプトは実行されていない。答え方は Organizer の役割プロンプトの「Codex の信頼の画面」にある。",
            pane = pane,
            heading = HOOKS_HEADING
        ),
        Seen::Passed if agent == CLAUDE => msg!(
            "workers.trust_claude_passed",
            "ペイン {pane} の claude は、フォルダの信頼の確認で止まらず、起動の表示まで進んだ。",
            pane = pane
        ),
        Seen::Passed => msg!(
            "workers.trust_passed",
            "ペイン {pane} の codex は、信頼の画面で止まらず、最初のプロンプトまで進んだ。",
            pane = pane
        ),
        Seen::Unanswered(unanswered) => msg!(
            "workers.trust_unanswered",
            "{unanswered}。ペイン {pane} の画面は確認していない（tmux capture-pane -p -t {pane} で読む）",
            unanswered = unanswered,
            pane = pane
        ),
        Seen::Nothing if agent == CLAUDE => msg!(
            "workers.trust_claude_nothing",
            "ペイン {pane} の claude は、{seconds} 秒の間、フォルダの信頼の確認も起動の表示も画面に出なかった。tmux capture-pane -p -t {pane} で画面を確認する。",
            pane = pane,
            seconds = window.as_secs()
        ),
        Seen::Nothing => msg!(
            "workers.trust_nothing",
            "ペイン {pane} の codex は、{seconds} 秒の間、信頼の画面も最初のプロンプトの実行も画面に出なかった。tmux capture-pane -p -t {pane} で画面を確認する。",
            pane = pane,
            seconds = window.as_secs()
        ),
    }
}

/// Watches `pane` (of `agent`) for the default time and prints what it saw. The exit code of the command is not changed by it: the pane was started, and a stop is reported as output.
pub fn watch_and_print(tmux: &Tmux, agent: &str, pane: &str, before: Option<i64>) {
    let seen = watch(tmux, agent, pane, before, WINDOW, EVERY);
    println!("{}", report(agent, pane, seen, WINDOW));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_screens::screen;
    use crate::launch::CODEX;

    const FOLDER_SCREEN: Screen = Screen::Folder(FOLDER_HEADING);
    const OLD_CLAUDE: Screen = Screen::Folder(CLAUDE_OLD_FOLDER_HEADING);
    const FOLDER: &str = "  Folder access\n  /tmp/x\n  Trust this folder? Codex can read, edit, and run files here. Your trust decision will be saved.\n› 1. Trust and continue\n  2. Back to Agent Command Center\n  enter continue · esc back\n";
    const FOLDER_OLD: &str = "Trust this folder?\n› 1. Trust and continue\n  2. Quit\n";
    const HOOKS: &str = "  Hooks need review\n  2 hooks are new or changed.\n› 1. Review hooks\n  2. Trust all and continue\n  3. Continue without trusting (hooks won't run)\n  enter confirm · esc skip\n";
    const SPLASH: &str = "  >_ OpenAI Codex (v0.166.0)\n     /tmp/x\n› Ask Codex to do anything\n  ? for shortcuts\n";
    const WORKING: &str = "› wait\n◦ Working (0s • esc to interrupt)\n› Ask Codex to do anything\n";
    const CLAUDE_FOLDER: &str = " Accessing workspace:\n\n /home/u/agents-harness6\n\n Quick safety check: Is this a project you created or one you trust? (Like your own code, a\n well-known open source project, or work from your team). If not, take a moment to review what's in\n this folder first.\n\n ⚠ This folder pre-approves 32 tool permissions in .claude/settings.json:\n\n ❯ No, exit\n   Yes, I trust this folder\n\n Enter to confirm · Esc to cancel\n";
    const CLAUDE_FOLDER_NARROW: &str = " Quick safety check: Is this a\n project you created or one you\n trust?\n ❯ No, exit\n   Yes, I trust this folder\n";
    const CLAUDE_IDLE: &str = " ▐▛███▛█   Claude Code v2.1.317\n▝▜██████▀  Opus 5.5\n ▝▝   ▝▝   ~/Code/agents-harness6\n────\n❯ \n────\n  ⏵⏵ auto mode on (shift+tab to cycle)\n";
    const CLAUDE_WORKING: &str = "❯ wait\n✻ Working… (3s · esc to interrupt)\n❯ \n";
    const WORKED: &str = "› wait\n• Okay, I’ll wait.\n  Worked for 3s • 01:43\n› Ask Codex to do anything\n";

    // Not measured: codex-cli 0.169.0 did not show this screen in an isolated pane. The text of an earlier measurement (codex-cli 0.166.0), wrapped at 19 columns by hand.
    const HOOKS_19: &str = "  Hooks need\n  review\n  2 hooks are new\n  or changed.\n› 1. Review hooks\n  2. Trust all and\n     continue\n  enter confirm ·\n  esc skip\n";
    const WORKED_19: &str = "› wait\n• Okay, I’ll\n  wait.\n  Worked for\n  3s • 01:43\n";
    const WORKING_19: &str = "◦ Working (0s •\n  esc to\n  interrupt)\n";

    #[test]
    fn a_phrase_that_a_narrow_pane_wraps_is_still_found_and_a_wrapped_screen_of_another_kind_is_not() {
        // The screens as the hosts drew them in isolated panes (Claude Code 2.1.325 and codex-cli 0.169.0, 2026-11-16; the headers of the files say the rest).
        let claude_banner_19 = screen("claude", "2.1.325", "banner-19");
        let claude_banner_29 = screen("claude", "2.1.325", "banner-29");
        let claude_folder_19 = screen("claude", "2.1.325", "trust-folder-19");
        let codex_folder_19 = screen("codex", "0.169.0", "trust-folder-19");
        // (agent, screen, trust screen, started) — passing: the wrapped folder and hooks screens, the wrapped banner of 19 and 29 columns (the logo sits between `Claude Code` and the version at 29), the wrapped running prompt.
        // Failing: the wrapped folder screen is not a started one, the wrapped banner is not a trust screen, and a wrapped Codex splash is neither.
        let rows = [
            (CLAUDE, claude_folder_19.as_str(), Some(OLD_CLAUDE), false),
            (CLAUDE, claude_banner_19.as_str(), None, true),
            (CLAUDE, claude_banner_29.as_str(), None, true),
            (CODEX, codex_folder_19.as_str(), Some(FOLDER_SCREEN), false),
            (CODEX, HOOKS_19, Some(Screen::Hooks), false),
            (CODEX, WORKED_19, None, true),
            (CODEX, WORKING_19, None, true),
            (CODEX, "  >_ OpenAI Codex\n  …\n› Ask Codex to do\n", None, false),
        ];
        for (agent, screen, trust, passed) in rows {
            assert_eq!(classify(agent, screen), trust, "{agent} {screen}");
            assert_eq!(started(agent, screen), passed, "{agent} {screen}");
        }
    }

    #[test]
    fn the_screens_of_claude_code_2_1_332_and_codex_cli_0_171_0_are_told_apart_and_a_changed_heading_is_not_matched() {
        // The screens as the hosts drew them in isolated panes of 100 columns (2026-11-27). Passing: the folder confirmation of each host is a trust screen and not a started one; the banner of Claude is a started one;
        // the Codex banner with the update notice above it is neither (its prompt is drawn, but nothing ran). Failing: the same screens with the heading changed, which is what a host update does.
        let claude_folder = screen("claude", "2.1.332", "trust-folder");
        let claude_banner = screen("claude", "2.1.332", "banner-empty");
        let codex_folder = screen("codex", "0.171.0", "trust-folder");
        let codex_banner = screen("codex", "0.171.0", "banner-empty");
        assert_eq!(classify(CLAUDE, &claude_folder), Some(OLD_CLAUDE));
        assert!(!started(CLAUDE, &claude_folder));
        assert_eq!(classify(CLAUDE, &claude_banner), None);
        assert!(started(CLAUDE, &claude_banner));
        assert_eq!(classify(CODEX, &codex_folder), Some(FOLDER_SCREEN));
        assert!(!started(CODEX, &codex_folder));
        assert_eq!(classify(CODEX, &codex_banner), None);
        assert!(!started(CODEX, &codex_banner));
        // The older heading of Claude is Claude's only. `Trust this folder?` is the heading of both hosts, so the agent that was started says which screen it is.
        assert_eq!(classify(CODEX, &claude_folder), None);
        assert_eq!(classify(CLAUDE, &codex_folder), Some(FOLDER_SCREEN));
        // Failing: the heading reworded (`Quick safety check` / `Trust this folder?`) and the banner reworded (`Claude Code v`).
        assert_eq!(
            classify(CLAUDE, &claude_folder.replace("Quick safety check", "Safety check")),
            None
        );
        assert_eq!(
            classify(
                CODEX,
                &codex_folder.replace("Trust this folder?", "Trust this directory?")
            ),
            None
        );
        assert!(!started(CLAUDE, &claude_banner.replace("Claude Code v", "Claude v")));
    }

    #[test]
    fn the_folder_confirmation_of_claude_code_2_1_358_is_a_trust_screen_and_its_banner_a_started_one() {
        // The screens as Claude Code drew them in isolated panes of 100 and 19 columns (2026-12-28). Passing: the confirmation with its newer heading is the folder screen and not a started one, also when the narrow pane wraps
        // the heading; the banner of this version is a started one and not a trust screen. Failing: the same confirmation with the heading changed (the option `Yes, I trust this folder` alone does not match).
        let folder = screen("claude", "2.1.358", "trust-folder");
        let folder_19 = screen("claude", "2.1.358", "trust-folder-19");
        let banner = screen("claude", "2.1.358", "banner-empty");
        for confirmation in [&folder, &folder_19] {
            assert_eq!(classify(CLAUDE, confirmation), Some(FOLDER_SCREEN), "{confirmation}");
            assert!(!started(CLAUDE, confirmation), "{confirmation}");
        }
        assert_eq!(classify(CLAUDE, &banner), None);
        assert!(started(CLAUDE, &banner));
        assert_eq!(
            classify(CLAUDE, &folder.replace("Trust this folder?", "Trust this directory?")),
            None
        );
    }

    #[test]
    fn a_phrase_split_over_two_unrelated_lines_is_matched_and_that_is_the_known_limit_of_the_flattening() {
        // Pins the limit written in the decision record: the flattening cannot tell a wrapped phrase from two lines that happen to end and begin with its halves. A trust screen is judged before the
        // start, so a screen that shows both reads as the trust screen; a phrase in other text alone passes the start (the single-line match did that too).
        let codex_folder_19 = screen("codex", "0.169.0", "trust-folder-19");
        let unrelated = "• see the logs, they say esc to\n  interrupt is not mapped here\n";
        assert!(started(CODEX, unrelated));
        assert_eq!(classify(CODEX, unrelated), None);
        let both = format!("{unrelated}{codex_folder_19}");
        assert_eq!(classify(CODEX, &both), Some(FOLDER_SCREEN));
    }

    #[test]
    fn the_headings_of_the_two_trust_screens_are_told_apart_and_nothing_else_matches() {
        // (screen, trust screen) — passing: the two screens (the option text may differ); failing: the splash, the running prompt, and an empty screen.
        let rows = [
            (FOLDER, Some(FOLDER_SCREEN)),
            (FOLDER_OLD, Some(FOLDER_SCREEN)),
            (HOOKS, Some(Screen::Hooks)),
            (SPLASH, None),
            (WORKING, None),
            (WORKED, None),
            ("", None),
        ];
        for (screen, want) in rows {
            assert_eq!(classify(CODEX, screen), want, "{screen}");
        }
    }

    #[test]
    fn the_folder_confirmation_of_claude_is_matched_by_its_heading_and_not_by_the_input_prompt() {
        // (screen, trust screen) — passing: the confirmation, also when a narrow pane wraps it; failing: the screen after it (its `❯` is the input prompt, as `❯ No, exit` is the cursor of the option), a running prompt, an empty screen,
        // and the hook screen of Codex.
        let rows = [
            (CLAUDE_FOLDER, Some(OLD_CLAUDE)),
            (CLAUDE_FOLDER_NARROW, Some(OLD_CLAUDE)),
            (CLAUDE_IDLE, None),
            (CLAUDE_WORKING, None),
            (HOOKS, None),
            ("", None),
        ];
        for (screen, want) in rows {
            assert_eq!(classify(CLAUDE, screen), want, "{screen}");
        }
        assert_eq!(classify(CODEX, CLAUDE_FOLDER), None);
    }

    #[test]
    fn the_start_of_claude_passed_when_its_banner_is_drawn_and_not_while_the_confirmation_is() {
        let rows = [
            (CLAUDE_IDLE, true),
            (CLAUDE_FOLDER, false),
            (CLAUDE_FOLDER_NARROW, false),
            ("", false),
        ];
        for (screen, want) in rows {
            assert_eq!(started(CLAUDE, screen), want, "{screen}");
        }
        // Codex's signs are not Claude's, and Claude's banner is not a sign for Codex.
        assert!(!started(CODEX, CLAUDE_IDLE) && !started(CLAUDE, WORKED));
    }

    #[test]
    fn only_the_prompt_running_or_having_run_shows_that_the_start_passed() {
        // The splash already draws the input prompt about a second before the folder screen, so it must not count.
        // The trust screens' footers (`esc back`, `esc skip`) are not `esc to interrupt`.
        let rows = [
            (WORKING, true),
            (WORKED, true),
            (SPLASH, false),
            (FOLDER, false),
            (HOOKS, false),
            ("", false),
        ];
        for (screen, want) in rows {
            assert_eq!(started(CODEX, screen), want, "{screen}");
        }
    }

    #[test]
    fn the_report_names_the_pane_and_the_screen_it_stopped_at() {
        let window = Duration::from_secs(45);
        let folder = report(CODEX, "%11", Seen::Stopped(FOLDER_SCREEN), window);
        let hooks = report(CODEX, "%11", Seen::Stopped(Screen::Hooks), window);
        let passed = report(CODEX, "%11", Seen::Passed, window);
        let nothing = report(CODEX, "%11", Seen::Nothing, window);
        assert!(folder.contains("%11") && folder.contains(FOLDER_HEADING) && folder.contains(HOOKS_HEADING));
        assert!(hooks.contains("%11") && hooks.contains(HOOKS_HEADING) && !hooks.contains(FOLDER_HEADING));
        assert!(passed.contains("%11") && !passed.contains("止まっている"));
        assert!(nothing.contains("45 秒") && nothing.contains("capture-pane -p -t %11"));
    }

    #[test]
    fn the_report_for_claude_names_the_pane_and_its_own_confirmation() {
        let window = Duration::from_secs(45);
        let folder = report(CLAUDE, "%11", Seen::Stopped(FOLDER_SCREEN), window);
        let old = report(CLAUDE, "%11", Seen::Stopped(OLD_CLAUDE), window);
        let passed = report(CLAUDE, "%11", Seen::Passed, window);
        let nothing = report(CLAUDE, "%11", Seen::Nothing, window);
        // The report names the heading that is on the screen, so the Organizer finds it in the pane.
        assert!(folder.contains("%11") && folder.contains(FOLDER_HEADING) && folder.contains("claude"));
        assert!(!folder.contains(HOOKS_HEADING) && !folder.contains("codex"));
        assert!(old.contains(CLAUDE_OLD_FOLDER_HEADING) && !old.contains(FOLDER_HEADING) && old.contains("claude"));
        assert!(passed.contains("%11") && passed.contains("claude") && !passed.contains("止まっている"));
        assert!(nothing.contains("45 秒") && nothing.contains("claude") && nothing.contains("capture-pane -p -t %11"));
    }
}
