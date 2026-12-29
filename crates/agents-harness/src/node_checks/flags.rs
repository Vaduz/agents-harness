//! The flags each bundled TypeScript checker reads (exports, cycles, mocks, deps), which `launch` uses to stop on a flag the checker does not read.

/// The flags the bundled checker `name` reads → (all of them, those that take a value). `--name=value` is accepted for each valued flag
/// (the prefix form). A test compares the union of these with the flags that `src/agents_harness/_lib/options.ts` reads, so a flag added there but not here (or here but not there) fails.
/// A registered command (`[node.commands]`) is the user's own and is not looked at.
pub(crate) fn accepted(name: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    match name {
        "exports" => Some((
            &[
                "--roots",
                "--roots=",
                "--next-dirs",
                "--next-dirs=",
                "--pages-functions-dir",
                "--pages-functions-dir=",
                "--allow",
                "--allow=",
                "--list",
                "--no-fail",
            ],
            &["--roots", "--next-dirs", "--pages-functions-dir", "--allow"],
        )),
        "cycles" | "mocks" => Some((&["--roots", "--roots="], &["--roots"])),
        "deps" => Some((
            &["--roots", "--roots=", "--provided", "--provided="],
            &["--roots", "--provided"],
        )),
        _ => None,
    }
}

/// Stops the bundled checker `name` on a flag it does not read or on a word that is no value of a flag (the exit code 2), or `None`
/// when every argument is read or `name` is not a bundled checker here. Inside the registered command of `name`, the argument is
/// either written in the settings or was typed after `harness <name>` (the registered command gets those too), so a second line
/// says where to look when it was not typed.
pub(super) fn refuse(name: &str, rest: &[String]) -> Option<i32> {
    let (known, valued) = accepted(name)?;
    let code = crate::args::refuse_args_in(name, rest, known, valued, 0)?;
    if super::registered::inside(name) {
        eprintln!(
            "{}",
            crate::msg!(
                "node_checks.from_settings",
                "この引数を入力していないときは、[node.commands] の {name} に登録したコマンドから渡されている。そのコマンドを .config/agent-harness.toml で直す",
                name = name
            )
        );
    }
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;
    use regex::Regex;

    /// The flags that `parseFlags` in `_lib/options.ts` reads, except the ones only `size` reads, are the union of the flags the four bundled checkers accept.
    /// A bundled checker refuses a flag that is not in its list, and the other three are asked by the same table (a pair: a flag of the checker passes, and
    /// a flag of another checker and a typo are refused).
    #[test]
    fn accepted_flags_match_what_the_options_reader_reads() {
        let text = data::text("_lib/options.ts").expect("bundled");
        let body = &text[text.find("export function parseFlags").expect("parseFlags")..];
        let flag = Regex::new(r"'(--[a-z-]+)'").expect("regex");
        let mut read: Vec<String> = flag.captures_iter(body).map(|found| found[1].to_string()).collect();
        read.retain(|name| name != "--function-lines" && name != "--arguments");
        read.sort();
        read.dedup();
        let mut union: Vec<String> = ["exports", "cycles", "mocks", "deps"]
            .iter()
            .flat_map(|name| accepted(name).expect("in the table").0.iter())
            .filter(|name| !name.ends_with('='))
            .map(ToString::to_string)
            .collect();
        union.sort();
        union.dedup();
        assert_eq!(read, union);

        let refuse = |name: &str, given: &[&str]| {
            let (known, valued) = accepted(name).expect("in the table");
            let given: Vec<String> = given.iter().map(ToString::to_string).collect();
            crate::args::unknown_flag(&given, known, valued).map(ToString::to_string)
        };
        assert_eq!(refuse("exports", &["--list", "--roots", "a,b", "--allow=x:y=z"]), None);
        assert_eq!(refuse("deps", &["--provided", "virtual:x", "--roots=src"]), None);
        assert_eq!(refuse("cycles", &["--roots", "src"]), None);
        assert_eq!(refuse("cycles", &["--list"]), Some("--list".to_string()));
        assert_eq!(refuse("mocks", &["--provided", "x"]).as_deref(), Some("--provided"));
        assert_eq!(refuse("exports", &["--lsit"]).as_deref(), Some("--lsit"));
        assert!(accepted("size").is_none());
    }
}
