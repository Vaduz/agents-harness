//! The script an interpreter takes from the line (`-c`, `-e`, a heredoc): whether it writes a file, judged by what it
//! holds. A script that only reads does not change what is sent.

use super::super::{Target, Value, Walk, Why, Written};
use super::flags;
use crate::hooks::guard::publish::gh::literal;
use crate::hooks::guard::publish::shell::{Command, Redirect, Word};

/// Programs whose script can be written on the line.
const INTERPRETERS: &[&str] = &[
    "bash", "bun", "deno", "node", "perl", "python", "python3", "ruby", "sh", "zsh",
];

const SHELLS: &[&str] = &["bash", "sh", "zsh"];

/// What writes a file in a script of a language other than a shell, besides `open` with a mode that writes.
const WRITES: &[&str] = &[
    ".write(",
    ".writelines(",
    "write_text",
    "write_bytes",
    "writeFile",
    "appendFile",
    "createWriteStream",
    "shutil.",
    "os.rename(",
    "os.replace(",
    "inplace=",
];

/// Commands that write a file in a shell script, matched as whole words.
const SHELL_WRITES: &[&str] = &["cp", "dd", "install", "mv", "patch", "tee", "truncate"];

/// Redirects that write no file, dropped before looking for `>`.
const NO_FILE: &[&str] = &[
    "2>&1",
    ">&2",
    "1>&2",
    "2>/dev/null",
    "1>/dev/null",
    "&>/dev/null",
    ">/dev/null",
    "> /dev/null",
];

fn shell_writes(script: &str) -> bool {
    let script = NO_FILE
        .iter()
        .fold(script.to_string(), |script, part| script.replace(part, ""));
    let mut words = script.split(|ch: char| ch.is_whitespace() || ";&|()".contains(ch));
    let in_place = |word: &str| word.starts_with("-i") || word.starts_with("--in-place");
    let edits = words.clone().any(|word| word == "sed") && words.clone().any(in_place);
    script.contains('>') || edits || words.any(|word| SHELL_WRITES.contains(&word))
}

/// Whether one of the calls of `open` in the script is given a mode that writes.
fn opens_to_write(script: &str) -> bool {
    script.split("open(").skip(1).any(|call| {
        let mut depth = 0;
        let end = call.find(|ch| {
            depth += match ch {
                '(' => 1,
                ')' => -1,
                _ => 0,
            };
            depth < 0
        });
        let quoted = call[..end.unwrap_or(call.len())].split(['\'', '"']).skip(1).step_by(2);
        quoted.into_iter().any(|mode| {
            mode.len() <= 3 && mode.chars().all(|ch| "rwaxbt+".contains(ch)) && mode.contains(['w', 'a', 'x', '+'])
        })
    })
}

fn writes(shell: bool, script: &str) -> bool {
    if shell {
        return shell_writes(script);
    }
    let script = script.replace("stdout.write(", "").replace("stderr.write(", "");
    WRITES.iter().any(|mark| script.contains(mark)) || opens_to_write(&script)
}

impl Walk<'_> {
    /// Looks at the script the command takes from the line, and records the files it names when it writes. Whether it
    /// writes, or None when the line holds no script (it is a file, or the command is not an interpreter).
    pub(super) fn inline_script(
        &mut self,
        index: usize,
        command: &Command,
        program: &[String],
        args: &[Word],
    ) -> Option<bool> {
        let base = |word: &String| word.rsplit('/').next().unwrap_or_default().to_string();
        // A runner before it (`mise exec --`, `uv run`) is passed over.
        let at = program
            .iter()
            .position(|word| INTERPRETERS.contains(&base(word).as_str()))?;
        let name = base(&program[at]);
        let shell = SHELLS.contains(&name.as_str());
        let args = &args[at.min(args.len())..];
        // `-c`, `-e`, and clusters such as `-lc` and `-pe`.
        let takes = if shell || name.starts_with("python") {
            ['c', 'c']
        } else {
            ['e', 'p']
        };
        let given = args.windows(2).filter(|pair| {
            literal(&pair[0]).is_some_and(|flag| {
                flag == "--eval" || (flag.starts_with('-') && !flag.starts_with("--") && flag.ends_with(takes))
            })
        });
        let mut scripts: Vec<String> = given.map(|pair| self.word(&pair[1]).text).collect();
        let positional = args
            .iter()
            .find(|word| !literal(word).is_some_and(|text| text.len() > 1 && text.starts_with('-')));
        let from_stdin = positional.is_none_or(|word| literal(word) == Some("-"));
        let heredoc = command
            .redirects
            .iter()
            .any(|redirect| matches!(redirect, Redirect::Doc(_) | Redirect::Here(_)));
        if heredoc && from_stdin {
            scripts.push(self.stdin(index).text);
        }
        if scripts.is_empty() {
            return None;
        }
        // `perl -pi -e` and `ruby -i` rewrite the files they are given.
        let in_place = matches!(name.as_str(), "perl" | "ruby") && flags(args).any(|flag| flag.contains('i'));
        let mut writing = in_place;
        for script in scripts {
            if writes(shell, &script) {
                writing = true;
                self.written.push(Written {
                    target: Target::Named(script),
                    value: Value::hidden(Why::Written),
                });
            }
        }
        Some(writing)
    }
}
