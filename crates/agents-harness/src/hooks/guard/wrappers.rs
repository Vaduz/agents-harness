//! Reads a wrapper command (`timeout 60 X`, `nice -n 10 X`, `xargs X`) so that the rules look at the command it runs.
//!
//! A wrapper is a command that runs the words after its own options and arguments as a command. The guard reads the command
//! at the head of a segment, so a wrapper in front of a command hid it. `skip` returns how many words a wrapper, its options
//! and its fixed arguments take. The words are judged as they are written: `xargs` adds arguments from the standard input,
//! which the guard does not see, so `… | xargs git add` is read as `git add`.
//! docs/decisions/guard.md#guard-は包みのコマンドの後ろに書いたコマンドも裸のコマンドと同じに読む

/// The word that stands for the arguments `xargs` adds from the standard input.
pub const XARGS_ARGUMENT: &str = "<xargs>";

/// How one wrapper is written: the flags that take the next word as their value, the number of arguments that stand before
/// the command, and the flags that replace those arguments.
struct Spec {
    name: &'static str,
    value_flags: &'static [&'static str],
    /// Arguments before the command (`timeout 60`, `flock <file>`, `chrt -i 0`).
    args: usize,
    /// A flag that takes the place of those arguments (`taskset -c <list>` instead of `taskset <mask>`).
    instead: &'static [&'static str],
    /// A flag that gives the command as one string (`flock <file> -c '…'`). The form is not read.
    string_flags: &'static [&'static str],
}

const SPECS: &[Spec] = &[
    // `env -i -u NAME -C dir A=1 X`: the variable assignments after the options are dropped by the caller.
    // `-S <string>` gives the command as one string, which is not read.
    Spec {
        name: "env",
        value_flags: &["-u", "--unset", "-C", "--chdir"],
        args: 0,
        instead: &[],
        string_flags: &["-S", "--split-string"],
    },
    Spec {
        name: "timeout",
        value_flags: &["-k", "--kill-after", "-s", "--signal"],
        args: 1,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "nice",
        value_flags: &["-n", "--adjustment"],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "ionice",
        value_flags: &[
            "-c",
            "--class",
            "-n",
            "--classdata",
            "-p",
            "--pid",
            "-P",
            "--pgid",
            "-u",
            "--uid",
        ],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "stdbuf",
        value_flags: &["-i", "--input", "-o", "--output", "-e", "--error"],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    // `setpriv --bounding-set=-<caps> -- X`: the form the documents give a session that runs as root. A value is also written
    // as the next word.
    Spec {
        name: "setpriv",
        value_flags: &[
            "--ambient-caps",
            "--inh-caps",
            "--bounding-set",
            "--ruid",
            "--euid",
            "--rgid",
            "--egid",
            "--reuid",
            "--regid",
            "--groups",
            "--securebits",
            "--pdeathsig",
            "--selinux-label",
            "--apparmor-profile",
        ],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "setsid",
        value_flags: &[],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "chrt",
        value_flags: &[],
        args: 1,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "taskset",
        value_flags: &["-c", "--cpu-list"],
        args: 1,
        instead: &["-c", "--cpu-list"],
        string_flags: &[],
    },
    Spec {
        name: "flock",
        value_flags: &["-w", "--timeout", "-E", "--conflict-exit-code"],
        args: 1,
        instead: &[],
        string_flags: &["-c", "--command"],
    },
    Spec {
        name: "watch",
        value_flags: &["-n", "--interval"],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
    Spec {
        name: "xargs",
        value_flags: &[
            "-a",
            "--arg-file",
            "-d",
            "--delimiter",
            "-E",
            "-I",
            "-L",
            "-n",
            "--max-args",
            "-P",
            "--max-procs",
            "-s",
            "--max-chars",
        ],
        args: 0,
        instead: &[],
        string_flags: &[],
    },
];

/// A command word reduced to the name it is looked up by: the last part of a path (`/usr/bin/env` is `env`). Every
/// recognition of a prefix, a wrapper or `git` goes through this one reduction.
pub fn name(word: &str) -> &str {
    word.rsplit('/').next().filter(|last| !last.is_empty()).unwrap_or(word)
}

/// The number of words at the head of `seg` that are `mise exec [tools…] --` (also `mise x`), or 0. The command it runs
/// follows the first `--`; a form without `--` is not read. `mise` keeps its place as a launcher for the rules that ask
/// how a command was launched (see `common::peel`).
pub fn mise_exec(seg: &[String]) -> usize {
    if seg.first().map(|head| name(head)) != Some("mise")
        || !matches!(seg.get(1).map(String::as_str), Some("exec" | "x"))
    {
        return 0;
    }
    seg[2..].iter().position(|token| token == "--").map_or(0, |at| at + 3)
}

/// The number of words at the head of `seg` that are a wrapper, its options and its arguments, or 0 when the head is not a
/// wrapper or the form gives the command as one string. A flag that is not listed is read as a flag with no value: the
/// words after it are still read from the front, and a misread leaves a word that is no command at the head, which no rule
/// matches (the same verdict as before the wrapper was read).
pub fn skip(seg: &[String]) -> usize {
    let Some(spec) = seg
        .first()
        .and_then(|head| SPECS.iter().find(|spec| spec.name == name(head)))
    else {
        return 0;
    };
    let mut at = 1;
    let mut args = spec.args;
    while at < seg.len() {
        let token = seg[at].as_str();
        if token == "--" {
            at += 1;
            break;
        }
        if !token.starts_with('-') || token == "-" {
            break;
        }
        if spec.string_flags.iter().any(|flag| is_flag(token, flag)) {
            return 0;
        }
        if spec.instead.iter().any(|flag| is_flag(token, flag)) {
            args = 0;
        }
        at += if spec.value_flags.contains(&token) { 2 } else { 1 };
    }
    // A number of arguments stands before the command (`timeout 60`).
    at = (at + args).min(seg.len());
    // The command given as a string after the arguments (`flock <file> -c '…'`) is not read.
    if seg
        .get(at)
        .is_some_and(|token| spec.string_flags.iter().any(|flag| is_flag(token, flag)))
    {
        return 0;
    }
    at
}

/// Whether `token` is the flag `flag`, written alone, attached (`-c0`) or with `=` (`--cpu-list=0`).
fn is_flag(token: &str, flag: &str) -> bool {
    if flag.starts_with("--") {
        token == flag || token.starts_with(&format!("{flag}="))
    } else {
        token == flag || (!token.starts_with("--") && token.starts_with(flag))
    }
}

/// The command string of `script -c <command>` (also `-qfc <command>`, `--command <command>`, `--command=<command>`), or
/// `None`. `script` runs the string through a shell, so the guard reads it as commands of its own.
pub fn script_command(seg: &[String]) -> Option<&str> {
    if seg.first().map(String::as_str) != Some("script") {
        return None;
    }
    let mut at = 1;
    while at < seg.len() {
        let token = seg[at].as_str();
        if token == "--command" {
            return seg.get(at + 1).map(String::as_str);
        }
        if let Some(value) = token.strip_prefix("--command=") {
            return Some(value);
        }
        if !token.starts_with('-') || token == "--" {
            return None;
        }
        // A short cluster that ends in `c` takes the next word as the command (`-qfc`). The other short flags that take
        // a value (`-I`, `-O`, `-B`, `-T`, `-m`, `-E`, `-o`) take the next word too, so it is skipped.
        if !token.starts_with("--") && token.ends_with('c') {
            return seg.get(at + 1).map(String::as_str);
        }
        let takes_value = !token.starts_with("--") && token.len() == 2 && "IOBTmEo".contains(&token[1..]);
        at += if takes_value { 2 } else { 1 };
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    fn rest(text: &str) -> String {
        let seg = words(text);
        seg[skip(&seg)..].join(" ")
    }

    // Failing: the command after each wrapper is the head again, whatever options and arguments stand between.
    #[test]
    fn the_command_after_a_wrapper_is_the_head() {
        for line in [
            "timeout 60 X",
            "timeout -k 5 60 X",
            "timeout --signal=KILL 60 X",
            "timeout -s KILL 60 X",
            "timeout --foreground --preserve-status 60 X",
            "timeout -- 60 X",
            "nice X",
            "nice -n 10 X",
            "nice -10 X",
            "nice --adjustment=5 X",
            "ionice -c3 X",
            "ionice -c 2 -n 4 X",
            "stdbuf -oL X",
            "stdbuf -o L -e0 X",
            "setsid X",
            "setsid -f X",
            "setpriv X",
            "setpriv --bounding-set=-dac_override --inh-caps=-dac_override -- X",
            "setpriv --bounding-set -dac_override --inh-caps -dac_override X",
            "setpriv --reuid 1000 --regid 1000 --clear-groups X",
            "chrt -i 0 X",
            "chrt --idle 0 X",
            "taskset -c 0 X",
            "taskset -c0-3 X",
            "taskset --cpu-list=0 X",
            "taskset 0x1 X",
            "flock /tmp/l X",
            "flock -n /tmp/l X",
            "flock -w 5 /tmp/l X",
            "watch X",
            "watch -n 5 X",
            "xargs X",
            "xargs -0 -n 1 X",
            "xargs -I {} X",
            "xargs -P 4 -a list.txt X",
        ] {
            assert_eq!(rest(line), "X", "{line}");
        }
    }

    // Passing: a word that is no wrapper, or a form that gives the command as a string, is not skipped.
    #[test]
    fn what_is_not_a_wrapper_is_not_skipped() {
        for line in [
            "git add -A",
            "echo timeout 60 git add -A",
            "flock /tmp/l -c X",
            "flock -c X /tmp/l",
            "flock --command X /tmp/l",
            "flock --command=X /tmp/l",
        ] {
            assert_eq!(skip(&words(line)), 0, "{line}");
        }
        // Nothing is left after a wrapper that has no command.
        assert_eq!(rest("timeout 60"), "");
        assert_eq!(rest("nice"), "");
    }

    #[test]
    fn script_gives_the_command_as_a_string() {
        for (line, expected) in [
            ("script -qfc CMD /dev/null", Some("CMD")),
            ("script -c CMD", Some("CMD")),
            ("script --command CMD x", Some("CMD")),
            ("script --command=CMD x", Some("CMD")),
            ("script -q -c CMD x", Some("CMD")),
            ("script -I log.txt -c CMD", Some("CMD")),
            ("script -q x", None),
            ("script", None),
            ("echo script -c CMD", None),
        ] {
            assert_eq!(script_command(&words(line)), expected, "{line}");
        }
    }
}
