//! GH-token: reading the shell of a `run:` step as simple commands.

/// Splits the shell of a run into sequences of words of simple commands. Comment lines and end-of-line comments are not
/// read. Separators are newline, `;`, `&&`, `||`, `|`, `&`, and parentheses; redirects are removed together with their
/// targets. The inside of `sh -c` is not read.
pub(super) fn shell_commands(script: &str) -> Vec<Vec<String>> {
    let joined = script.replace("\\\r\n", " ").replace("\\\n", " ");
    let mut out = Vec::new();
    for line in joined.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let words =
            crate::pyshlex::split(line).unwrap_or_else(|_| line.split_whitespace().map(str::to_string).collect());
        let mut current = Vec::new();
        let mut target = false;
        for word in words {
            if std::mem::take(&mut target) {
                continue;
            }
            if !word.is_empty() && word.chars().all(|ch| "();<>|&".contains(ch)) {
                if word.contains(['<', '>']) {
                    // The `2` in `2>&1` is not an argument but the number of the redirect.
                    if current
                        .last()
                        .is_some_and(|last: &String| !last.is_empty() && last.chars().all(|ch| ch.is_ascii_digit()))
                    {
                        current.pop();
                    }
                    target = true;
                } else {
                    out.push(std::mem::take(&mut current));
                }
                continue;
            }
            current.push(word);
        }
        out.push(current);
    }
    out.into_iter()
        .map(command_words)
        .filter(|words| !words.is_empty())
        .collect()
}

/// From the head of a simple command, strips reserved words, variable assignments, prefix commands (`exec`, `env` and
/// so on), and the shell of `sh <file>`. Returns empty for `sh -c` because its content is not read.
fn command_words(words: Vec<String>) -> Vec<String> {
    const PREFIXES: [&str; 16] = [
        "!", "{", "}", "then", "do", "else", "elif", "if", "while", "until", "time", "exec", "command", "nohup",
        "sudo", "env",
    ];
    const SHELLS: [&str; 4] = ["sh", "bash", "dash", "zsh"];
    let assignment = |word: &str| {
        word.split_once('=').is_some_and(|(name, _)| {
            name.starts_with(|ch: char| ch == '_' || ch.is_ascii_alphabetic())
                && name.chars().all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
        })
    };
    let mut at = 0;
    let mut prefixed = false;
    while let Some(word) = words.get(at) {
        if PREFIXES.contains(&word.as_str()) || assignment(word) {
            prefixed = true;
        } else if !(prefixed && word.starts_with('-')) {
            break;
        }
        at += 1;
    }
    let mut rest = &words[at..];
    if rest
        .first()
        .is_some_and(|word| SHELLS.contains(&word.rsplit('/').next().unwrap_or(word)))
    {
        let mut skip = 1;
        while let Some(flag) = rest.get(skip).filter(|word| word.starts_with('-')) {
            if flag == "-c" {
                return Vec::new();
            }
            skip += 1;
        }
        rest = &rest[skip..];
    }
    rest.to_vec()
}

/// Whether the shell of a run contains the variable `name` as a word. Comment lines and end-of-line comments are not
/// read.
pub(super) fn mentions(script: &str, name: &str) -> bool {
    let word = |ch: char| ch == '_' || ch.is_ascii_alphanumeric();
    script
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .any(|line| {
            let code = line.find(" #").map_or(line, |at| &line[..at]);
            code.match_indices(name)
                .any(|(at, _)| !code[..at].ends_with(word) && !code[at + name.len()..].starts_with(word))
        })
}
