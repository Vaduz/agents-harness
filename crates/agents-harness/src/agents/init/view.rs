//! The staged display of `init`.
//!
//! `init` prints its plan stage by stage (decide, the settings template, the version pin and the installation, the
//! delivered files and the wiring, the seeds, and the next steps). Under each heading, every item starts with a mark:
//! `✓` (passed, nothing to do), `→` (init will write it), `?` (the user is asked to choose or to look) and `✗` (a problem).
//! The marks are always printed; the color (`doctor::color::use_color`: only on a terminal, and not with `NO_COLOR` or
//! `TERM=dumb`) is added to them only when standard output is a terminal. `--dry` adds "(--dry: nothing is written)" to
//! every heading. The lists of `sync::plan::render::render` and `template::output::list::render` are not used, because they are shared with `sync` and
//! `template apply` and have no marks (→ docs/decisions/template.md#init-は段階ごとに印をつけて出し基点の無い-seed-は端末でだけ聞く).

use std::io::IsTerminal;

use crate::agents::doctor::color::{paint, use_color};
use crate::msg;

/// The kind of an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    /// Passed; there is nothing to do (`✓`, green).
    Pass,
    /// init will write it (`→`).
    Write,
    /// The user is asked to choose or to look (`?`, yellow).
    Ask,
    /// A problem (`✗`, red).
    Problem,
}

impl Mark {
    /// The character of the mark.
    pub fn symbol(self) -> &'static str {
        match self {
            Mark::Pass => "✓",
            Mark::Write => "→",
            Mark::Ask => "?",
            Mark::Problem => "✗",
        }
    }
}

/// The output of one run: whether to color, and whether it is `--dry`.
pub struct View {
    color: bool,
    dry: bool,
}

impl View {
    /// The view of this run. The color is decided by `doctor::color::use_color` on standard output.
    pub fn new(dry: bool) -> View {
        View {
            color: use_color(std::io::stdout().is_terminal()),
            dry,
        }
    }

    /// The mark, with its color if colored.
    pub fn mark(&self, mark: Mark) -> String {
        let style = match mark {
            Mark::Pass => "pass",
            Mark::Ask => "unknown",
            Mark::Problem => "fail",
            Mark::Write => return mark.symbol().to_string(),
        };
        paint(mark.symbol(), style, self.color)
    }

    /// The heading of a stage (a blank line before it).
    pub fn stage(&self, number: usize, title: &str) {
        println!();
        if self.dry {
            println!(
                "{}",
                msg!(
                    "init.stage_head_dry",
                    "{number}. {title} — --dry: 書かない",
                    number = number,
                    title = title
                )
            );
        } else {
            println!(
                "{}",
                msg!("init.stage_head", "{number}. {title}", number = number, title = title)
            );
        }
    }

    /// An item of a stage.
    pub fn item(&self, mark: Mark, text: &str) {
        println!("  {} {text}", self.mark(mark));
    }

    /// An item under an item (a file of a unit, for example).
    pub fn detail(&self, mark: Mark, text: &str) {
        println!("      {} {text}", self.mark(mark));
    }

    /// A line of explanation under an item (no mark).
    pub fn note(&self, text: &str) {
        println!("      {text}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_plain_characters_and_color_is_added_only_when_asked() {
        // Passing examples: each kind has its own character.
        let symbols: Vec<&str> = [Mark::Pass, Mark::Write, Mark::Ask, Mark::Problem]
            .iter()
            .map(|mark| mark.symbol())
            .collect();
        assert_eq!(symbols, ["✓", "→", "?", "✗"]);
        // Failing example: without color, the mark is the bare character (no escape sequence).
        let plain = View {
            color: false,
            dry: false,
        };
        for mark in [Mark::Pass, Mark::Write, Mark::Ask, Mark::Problem] {
            assert_eq!(plain.mark(mark), mark.symbol());
        }
        // Passing example: with color, ✓ is green and ✗ is red, and → carries no color.
        let colored = View {
            color: true,
            dry: false,
        };
        assert_eq!(colored.mark(Mark::Pass), "\u{1b}[32m✓\u{1b}[0m");
        assert_eq!(colored.mark(Mark::Problem), "\u{1b}[1;31m✗\u{1b}[0m");
        assert_eq!(colored.mark(Mark::Write), "→");
    }
}
