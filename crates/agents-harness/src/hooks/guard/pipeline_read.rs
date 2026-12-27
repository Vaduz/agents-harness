//! Reads which command a launcher segment runs, so the pipeline rule applies to a segment that runs a pipeline command
//! and not to one that only passes its name or file to another tool (`bunx prettier --write cli/x/run.ts`).
//!
//! The reading looks at the position that runs: the script of `npm run <script>`, the file of `node <file>`, the program
//! of `npx <program>`, and the command after `mise exec --` or after a wrapper's `--`. A form that is not understood is
//! `Unknown` and the caller falls back to matching at any position, which is the safe side (the command stays stopped).
//! docs/decisions/guard.md#工程コマンドの規則は走らせる位置に在るときだけ当てる

use super::common::{LAUNCHERS, launched};
use super::dev_server;

/// What a segment does with a pipeline command, as far as the reading goes.
#[derive(Debug, PartialEq)]
pub enum Reading {
    /// The segment runs this pipeline command.
    Command(String),
    /// The form is understood and runs no pipeline command.
    Clear,
    /// The form is not understood.
    Unknown,
}

/// Flags that take the next word as their value, in addition to the ones the dev server rule reads
/// (`dev_server::VALUE_FLAGS`, the single source of the runner flags that take a value).
const EXTRA_VALUE_FLAGS: &[&str] = &[
    "--package",
    "--import",
    "--require",
    "--loader",
    "--experimental-loader",
    "--env-file",
    "--conditions",
    "--registry",
    "--cache",
    "--tsconfig",
    "--loglevel",
    "-j",
    "--jobs",
];

/// Programs that do not run their words as a command or a file by default (formatters, linters, search, display, file
/// tools). They have options that run a command given among the words (`git bisect run`, `rg --pre`), so a launcher among
/// their words is not read as an argument but as an unreadable form. A program that is on no list is `Unknown`: the guard cannot tell whether it runs the words after it (`env`, `time`,
/// `xargs`, `bash -c`, `cross-env`, `ts-node`), so it stays on the safe side.
const INERT_PROGRAMS: &[&str] = &[
    "prettier",
    "eslint",
    "biome",
    "oxlint",
    "stylelint",
    "tsc",
    "vitest",
    "jest",
    "git",
    "rg",
    "grep",
    "egrep",
    "fgrep",
    "ag",
    "cat",
    "head",
    "tail",
    "less",
    "more",
    "wc",
    "ls",
    "tree",
    "diff",
    "stat",
    "file",
    "sort",
    "uniq",
    "cut",
    "echo",
    "printf",
    "jq",
    "du",
    "basename",
    "dirname",
    "realpath",
    "readlink",
    "touch",
    "mkdir",
    "cp",
    "mv",
    "rm",
    "chmod",
];

/// Subcommands of the package managers that do not run a pipeline command by their words (`bun test F`, `yarn install`).
const PACKAGE_SUBCOMMANDS: &[&str] = &[
    "test", "install", "add", "remove", "update", "upgrade", "outdated", "audit", "list", "ls", "why", "info", "view",
    "pack", "cache", "config", "init", "build", "start",
];

/// Extensions of a file a program runs. A word with one is a file given to a program, not a program.
const FILE_EXTENSIONS: &[&str] = &[
    ".ts", ".js", ".mjs", ".cjs", ".mts", ".cts", ".tsx", ".jsx", ".sh", ".py",
];

/// Flags known to take no value. A flag in neither list (and without `=`) makes the reading `Unknown`, because the word
/// after it may be its value and not the program.
const PLAIN_FLAGS: &[&str] = &[
    "-y",
    "--yes",
    "--no",
    "--no-install",
    "-q",
    "--quiet",
    "-s",
    "--silent",
    "--if-present",
    "--bun",
    "--watch",
    "--hot",
    "--no-warnings",
    "--enable-source-maps",
    "--experimental-strip-types",
    "--no-cache",
    "--ignore-scripts",
    "--verbose",
];

enum Step {
    Word(usize),
    /// A `--` or the end of the segment, with no word before it.
    End,
    Unknown,
}

/// The first word at or after `from` that is not a flag. A flag in `stop` ends the search with no word.
fn first_word(seg: &[String], from: usize, stop: &[&str]) -> Step {
    let mut i = from;
    while i < seg.len() {
        let token = seg[i].as_str();
        if token == "--" || stop.contains(&token) {
            return Step::End;
        }
        if !token.starts_with('-') {
            return Step::Word(i);
        }
        if token.contains('=') || PLAIN_FLAGS.contains(&token) {
            i += 1;
        } else if dev_server::VALUE_FLAGS.contains(&token) || EXTRA_VALUE_FLAGS.contains(&token) {
            i += 2;
        } else {
            return Step::Unknown;
        }
    }
    Step::End
}

type Named<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Reads the command that starts at `seg[0]` (after `mise exec --` or a wrapper's `--`): a pipeline command, a launcher,
/// a file, a program that runs nothing, or a program the guard does not know (`Unknown`).
fn command(seg: &[String], named: Named) -> Reading {
    // A wrapper, `env` and the like in front of the command are read as the guard reads them at the head of a segment
    // (`mise exec -- timeout 60 bun F`).
    //
    // Only a pipeline command read through a wrapper is new; a form that runs nothing stays `Unknown` there, as before
    // (`mise exec -- timeout 60 git diff F` stays on the safe side).
    let stripped = launched(seg);
    if stripped != seg {
        return match command(&stripped, named) {
            Reading::Clear => Reading::Unknown,
            reading => reading,
        };
    }
    let Some(head) = seg.first().map(String::as_str) else {
        return Reading::Clear;
    };
    if let Some(name) = named(head) {
        return Reading::Command(name);
    }
    // A version after the name (`tsx@latest`, `prettier@3`) names the same program.
    let base = head.rfind('@').filter(|at| *at > 0).map_or(head, |at| &head[..at]);
    if LAUNCHERS.contains(&base) {
        let mut same = seg.to_vec();
        same[0] = base.to_string();
        return read(&same, named);
    }
    if is_file(base) || INERT_PROGRAMS.contains(&base) {
        // A tool or a file may run a command given among its words (`git bisect run bun F`, `rg --pre bun F`,
        // `wrapper.sh bun F`), so a launcher among the words makes the form unreadable.
        if seg[1..].iter().any(|word| holds_launcher(word)) {
            return Reading::Unknown;
        }
        return after_dashes(seg, 1, named);
    }
    Reading::Unknown
}

/// Whether a word is a launcher, or a command string that holds a launcher as any of its tokens (`'bun F'`,
/// `'cd app && bun F'`, `'A=1 bun F'`, `--exec='mise exec -- bun F'`). A token ends at whitespace and at a shell operator or
/// bracket (`app&&bun`, `true;bun`, `(bun`). A launcher written as a path (`./node_modules/.bin/tsx`) is read by its last segment.
fn holds_launcher(word: &str) -> bool {
    let value = if word.starts_with('-') {
        word.split_once('=').map_or(word, |(_, rest)| rest)
    } else {
        word
    };
    value
        .split(|ch: char| ch.is_whitespace() || ";&|(){}`\"'".contains(ch))
        .any(|token| LAUNCHERS.contains(&super::wrappers::name(token)))
}

fn is_file(word: &str) -> bool {
    FILE_EXTENSIONS.iter().any(|ext| word.ends_with(ext))
}

/// The words after the first `--` from `from`, after a script, a file or a tool. They are the arguments of that script,
/// except for a wrapper (`bun w.ts label -- bun cli/x/run.ts`), whose command is read again: a launcher is read as a
/// launcher; a flag, a file, a name the pipeline rule matches (the script's argument: `npm run cli -- find-lead` passes,
/// a known gap) and a tool that runs nothing are arguments; any other program is `Unknown`.
fn after_dashes(seg: &[String], from: usize, named: Named) -> Reading {
    let Some(at) = seg[from.min(seg.len())..].iter().position(|token| token == "--") else {
        return Reading::Clear;
    };
    let rest = &seg[from + at + 1..];
    let Some(head) = rest.first().map(String::as_str) else {
        return Reading::Clear;
    };
    if head.starts_with('-') || named(head).is_some() {
        return Reading::Clear;
    }
    command(rest, named)
}

/// Reads one launcher segment. `named` gives the pipeline command a word names (by name or by implementation path).
pub fn read(seg: &[String], named: Named) -> Reading {
    let Some(head) = seg.first().map(String::as_str) else {
        return Reading::Clear;
    };
    if !LAUNCHERS.contains(&head) {
        return Reading::Clear;
    }
    // A word that is a file or a script name given to the launcher: only its own name counts; the words after it are its
    // arguments.
    let at_file = |at: usize| named(&seg[at]).map_or_else(|| after_dashes(seg, at + 1, named), Reading::Command);
    // The script of `run`: as the file, but a launcher here (`bun run tsx F`) is read again. Which script does what is not
    // read (`npm run ts -- F` passes; a known gap).
    let script_from = |from: usize| match first_word(seg, from, &[]) {
        Step::Word(at) if LAUNCHERS.contains(&seg[at].as_str()) && named(&seg[at]).is_none() => read(&seg[at..], named),
        Step::Word(at) => at_file(at),
        Step::Unknown => Reading::Unknown,
        Step::End => Reading::Clear,
    };
    // The program that `npx`, `bunx`, `npm exec` and the like run.
    let program_from = |from: usize| {
        let mut i = from;
        loop {
            match first_word(seg, i, &[]) {
                Step::Word(at) => return command(&seg[at..], named),
                Step::Unknown => return Reading::Unknown,
                Step::End => match seg[i..].iter().position(|token| token == "--") {
                    Some(at) => i += at + 1,
                    None => return Reading::Clear,
                },
            }
        }
    };
    match head {
        "npx" | "bunx" => program_from(1),
        "node" => {
            if let Some(at) = seg
                .iter()
                .position(|token| token == "--run" || token.starts_with("--run="))
            {
                return match seg[at].strip_prefix("--run=") {
                    Some(name) => named(name).map_or_else(|| after_dashes(seg, at + 1, named), Reading::Command),
                    None if at + 1 < seg.len() => at_file(at + 1),
                    None => Reading::Clear,
                };
            }
            // `node --check <file>` only parses the file.
            match first_word(seg, 1, &["--check", "-c"]) {
                Step::Word(at) => at_file(at),
                Step::Unknown => Reading::Unknown,
                Step::End => Reading::Clear,
            }
        }
        "tsx" => match first_word(seg, 1, &[]) {
            Step::Word(at) if seg[at] == "watch" => match first_word(seg, at + 1, &[]) {
                Step::Word(file) => at_file(file),
                Step::Unknown => Reading::Unknown,
                Step::End => Reading::Clear,
            },
            Step::Word(at) => at_file(at),
            Step::Unknown => Reading::Unknown,
            Step::End => Reading::Clear,
        },
        "mise" => match first_word(seg, 1, &[]) {
            Step::Word(at) => match seg[at].as_str() {
                "exec" | "x" => match seg[at..].iter().position(|token| token == "--") {
                    Some(dash) => command(&seg[at + dash + 1..], named),
                    None => Reading::Unknown,
                },
                "run" | "r" => script_from(at + 1),
                // These run tasks by the words that follow.
                "tasks" | "task" | "t" | "watch" | "w" => Reading::Unknown,
                _ => at_file(at),
            },
            Step::Unknown => Reading::Unknown,
            Step::End => Reading::Clear,
        },
        _ => match first_word(seg, 1, &[]) {
            Step::Word(at) => {
                let word = seg[at].as_str();
                match word {
                    "run" | "run-script" | "rum" | "urn" => script_from(at + 1),
                    "exec" | "x" | "dlx" => program_from(at + 1),
                    "workspace" | "workspaces" => Reading::Unknown,
                    // `npm` takes only its own subcommands and `run`; the words after them are arguments.
                    _ if head == "npm" => at_file(at),
                    // `yarn`, `pnpm` and `bun` also run a binary or a file by its name (`yarn ts-node F`, `bun x.ts`).
                    _ if PACKAGE_SUBCOMMANDS.contains(&word) || is_file(word) => at_file(at),
                    _ => command(&seg[at..], named),
                }
            }
            Step::Unknown => Reading::Unknown,
            Step::End => Reading::Clear,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    /// `pipe-x` is a name and `f/x.ts` a file of the pipeline command `p`.
    fn named(token: &str) -> Option<String> {
        (token == "pipe-x" || token == "f/x.ts").then(|| "p".to_string())
    }

    fn reading(text: &str) -> Reading {
        read(&seg(text), &named)
    }

    // Failing: the word that runs is the pipeline command, through every form a launcher has (the script of `run`, the
    // file of `node`/`tsx`/`bun`, the program of `npx`/`bunx`/`exec`, the command after `mise exec --` or a wrapper's `--`,
    // and a value-taking flag in between). Passing: the same word given to another tool as an argument.
    #[test]
    fn only_the_word_that_runs_is_the_pipeline_command() {
        for line in [
            "npm run pipe-x",
            "npm --prefix web run pipe-x",
            "pnpm --filter web run --silent pipe-x",
            "yarn pipe-x",
            "bun f/x.ts",
            "bun run --watch f/x.ts",
            "node f/x.ts",
            "node --import tsx f/x.ts",
            "node --run=pipe-x",
            "node --run pipe-x",
            "tsx f/x.ts",
            "tsx watch f/x.ts",
            "npx pipe-x",
            "bunx -y tsx f/x.ts",
            "npm exec -- tsx f/x.ts",
            "pnpm dlx pipe-x",
            "mise exec -- npm run pipe-x",
            "mise x node@22 -- bun f/x.ts",
            "mise run pipe-x",
            "mise pipe-x",
            "bun w.ts label -- npm run pipe-x",
            "yarn tsx f/x.ts",
            "pnpm node f/x.ts",
            "bun tsx f/x.ts",
            "yarn bun f/x.ts",
            "mise exec -- bunx tsx@latest f/x.ts",
            "bun w.ts label -- yarn tsx f/x.ts",
            "mise exec -- pnpm tsx f/x.ts",
            "bun run tsx f/x.ts",
            "npm rum pipe-x",
            "npm urn pipe-x",
            "mise exec -- pipe-x",
            "mise exec -- env A=1 bun f/x.ts",
            "mise exec -- time bun f/x.ts",
            "mise exec -- timeout 60 bun f/x.ts",
            "mise exec -- timeout -k 5 60 nice -n 10 bun f/x.ts",
            "mise exec -- xargs bun f/x.ts",
        ] {
            assert_eq!(reading(line), Reading::Command("p".to_string()), "{line}");
        }
        for line in [
            "mise exec -- bunx prettier --write f/x.ts",
            "bunx eslint f/x.ts",
            "npx prettier pipe-x",
            "npm exec -- prettier f/x.ts",
            "pnpm exec prettier f/x.ts",
            "yarn prettier f/x.ts",
            "bun run prettier f/x.ts",
            "bun test f/x.ts",
            "npm run lint -- f/x.ts",
            "npm run lint f/x.ts",
            "node --check f/x.ts",
            "node tools/fmt.js f/x.ts pipe-x",
            "tsx tools/fmt.ts f/x.ts",
            "mise exec -- git diff -- f/x.ts",
            "mise exec -- rg pipe-x",
            "mise run lint f/x.ts",
            "bun w.ts label -- git diff f/x.ts",
            "pnpm exec prettier f/x.ts",
            "mise exec -- git diff -- f/x.ts",
            "mise exec -- git bisect log f/x.ts",
            "mise exec -- wrapper.sh f/x.ts",
            "mise exec -- bunx prettier@3 --write f/x.ts",
            "yarn install f/x.ts",
            "npm start -- pipe-x",
            "node tools/run.js f/x.ts",
            "bun tools/run.ts pipe-x",
        ] {
            assert_eq!(reading(line), Reading::Clear, "{line}");
        }
    }

    // A form that is not understood is `Unknown` (the caller then matches at any position, the safe side): a flag that is
    // in neither list, `workspace`, `mise` forms that run tasks by the words after them, `mise exec` with no `--`, and a
    // program that is on no list and may run the words after it or the file it is given.
    #[test]
    fn a_form_that_is_not_understood_is_unknown() {
        for line in [
            "node --some-new-flag val f/x.ts",
            "npx --unknown val pipe-x",
            "yarn workspace web pipe-x",
            "mise tasks run pipe-x",
            "mise watch pipe-x",
            "mise exec node@22 pipe-x",
            "yarn ts-node f/x.ts",
            "pnpm exec ts-node f/x.ts",
            "mise exec -- npx ts-node f/x.ts",
            "mise exec -- timeout 60 git diff f/x.ts",
            "mise exec -- xargs git diff",
            "mise exec -- git bisect run bun f/x.ts",
            "mise exec -- rg --pre bun pattern f/x.ts",
            "mise exec -- wrapper.sh bun f/x.ts",
            "bun w.ts label -- git bisect run bun f/x.ts",
            "mise exec -- git rebase --exec bun f/x.ts HEAD~1",
            "mise exec -- git rebase -x bun f/x.ts HEAD~1",
            "mise exec -- git rebase --exec=bun f/x.ts HEAD~1",
            "mise exec -- rg --pre bun f/x.ts x",
            "mise exec -- bash -c bun f/x.ts",
            "bunx cross-env A=1 tsx f/x.ts",
            "npx dotenv -e .env tsx f/x.ts",
            "npx nodemon f/x.ts",
            "bun w.ts label -- bash x.sh f/x.ts",
        ] {
            assert_eq!(reading(line), Reading::Unknown, "{line}");
        }
    }

    // A command given to a tool or a file as one quoted word (`git rebase --exec 'bun f/x.ts'`) is a launcher among the
    // words, like the unquoted form. A quoted word that does not start with a launcher is an argument.
    #[test]
    fn a_command_given_as_one_quoted_word_is_read_as_a_launcher() {
        let words = |items: &[&str]| items.iter().map(ToString::to_string).collect::<Vec<_>>();
        for line in [
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "bun f/x.ts", "HEAD~1"]),
            words(&["mise", "exec", "--", "git", "rebase", "-x", "bun f/x.ts", "HEAD~1"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec=bun f/x.ts", "HEAD~1"]),
            words(&[
                "mise",
                "exec",
                "--",
                "git",
                "rebase",
                "--exec",
                "mise exec -- bun f/x.ts",
            ]),
            words(&["mise", "exec", "--", "git", "bisect", "run", "sh", "-c", "bun f/x.ts"]),
            words(&["mise", "exec", "--", "rg", "--pre", "bun f/x.ts", "x"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "cd app && bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "A=1 bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "time bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "exec bun f/x.ts"]),
            words(&[
                "mise",
                "exec",
                "--",
                "git",
                "bisect",
                "run",
                "sh",
                "-c",
                "cd app; bun f/x.ts",
            ]),
            words(&[
                "mise",
                "exec",
                "--",
                "git",
                "submodule",
                "foreach",
                "cd x && bun f/x.ts",
            ]),
            words(&["mise", "exec", "--", "wrapper.sh", "( bun f/x.ts )"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "cd app&&bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "true;bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "A=1;bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "true||bun f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "echo x|bun f/x.ts"]),
            words(&[
                "mise",
                "exec",
                "--",
                "git",
                "rebase",
                "--exec",
                "./node_modules/.bin/tsx f/x.ts",
            ]),
            words(&["mise", "exec", "--", "wrapper.sh", "bun f/x.ts"]),
            words(&[
                "mise",
                "exec",
                "--",
                "bun",
                "w.ts",
                "label",
                "--",
                "git",
                "rebase",
                "--exec",
                "bun f/x.ts",
            ]),
        ] {
            assert_eq!(read(&line, &named), Reading::Unknown, "{line:?}");
        }
        for line in [
            words(&["mise", "exec", "--", "git", "commit", "-m", "fix: tidy f/x.ts"]),
            words(&["mise", "exec", "--", "git", "rebase", "--exec", "make test", "HEAD~1"]),
            words(&["mise", "exec", "--", "git", "log", "--grep", "fix f/x.ts"]),
        ] {
            assert_eq!(read(&line, &named), Reading::Clear, "{line:?}");
        }
    }
}
