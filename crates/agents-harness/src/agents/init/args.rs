//! The arguments of `init`.

use crate::i18n::Lang;
use crate::msg;

/// The one-line usage.
fn usage() -> String {
    msg!(
        "init.usage",
        "使い方: init [--target <clone>] [--language <ja|en>] [--no-template] [--version <tag>] [--dry]"
    )
}

/// The arguments. An empty value is treated the same as "not given".
#[derive(Default)]
pub(super) struct Options {
    pub(super) target: String,
    pub(super) version: String,
    /// The language given with `--language`. None if not given.
    pub(super) language: Option<Lang>,
    /// `--dry`: writes nothing, and shows what init would do and where a problem would appear.
    pub(super) dry: bool,
    pub(super) no_template: bool,
}

/// Reads the arguments. Returns Err(the text to stop with) if they cannot be read.
///
/// `--target` and `--version` take the following word as their value if there is one (even if it is `--dry`). One placed
/// last with no value stops as an unknown argument. `--template` has been removed, so it stops
/// whether or not a value follows.
pub(super) fn parse(rest: &[String]) -> Result<Options, String> {
    let mut opts = Options::default();
    let mut index = 0;
    while index < rest.len() {
        let arg = rest[index].as_str();
        index += 1;
        match arg {
            "--dry" => opts.dry = true,
            // `--check` was renamed to `--dry` (the name read as an inspection, not as "try without writing"). It is a
            // usage error that names the new flag, so a script that still passes it stops instead of writing.
            "--check" => {
                return Err(msg!(
                    "init.check_renamed",
                    "--check は --dry に改名した（書かずに、何をしようとして、どこで問題が出るかを出す。{usage}）",
                    usage = usage()
                ));
            }
            "--no-template" => opts.no_template = true,
            "--template" => {
                return Err(msg!(
                    "init.template_removed",
                    "--template は無くした（seed はハーネスに同梱した。docs/adr/0003-bundle-template-seeds-in-harness.md）。\
                     init は同梱の seed を当てる。当てないなら --no-template（{usage}）",
                    usage = usage()
                ));
            }
            "--target" | "--version" if index < rest.len() => {
                let value = rest[index].clone();
                index += 1;
                if arg == "--target" {
                    opts.target = value;
                } else {
                    opts.version = value;
                }
            }
            "--language" if index < rest.len() => {
                let value = rest[index].as_str();
                index += 1;
                let Some(lang) = Lang::from_code(value) else {
                    return Err(msg!(
                        "init.unknown_language",
                        "--language の {value} は言語でない（ja か en。{usage}）",
                        value = value,
                        usage = usage()
                    ));
                };
                opts.language = Some(lang);
            }
            _ => {
                return Err(msg!(
                    "init.unknown_arg",
                    "知らない引数: {arg}（{usage}）",
                    arg = arg,
                    usage = usage()
                ));
            }
        }
    }
    Ok(opts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn parse_takes_values_and_stops_unknown_words() {
        // Passing example: a flag that takes a value uses the following word as its value (even `--dry`). The one given
        // later wins.
        let opts = parse(&strings(&["--target", "a", "--version", "--dry", "--target", "b"])).unwrap();
        assert_eq!(
            (opts.target.as_str(), opts.version.as_str(), opts.dry),
            ("b", "--dry", false)
        );
        let opts = parse(&strings(&["--no-template", "--dry"])).unwrap();
        assert!(opts.no_template && opts.dry);
        // Failing examples: an unknown word, a flag without a value, and the removed --template (whether or not a value
        // follows).
        assert_eq!(
            parse(&strings(&["--bogus"])).err().unwrap(),
            format!("知らない引数: --bogus（{}）", usage())
        );
        assert_eq!(
            parse(&strings(&["--dry", "--version"])).err().unwrap(),
            format!("知らない引数: --version（{}）", usage())
        );
        // `--check` was renamed to `--dry`: it stops as a usage error that names the new flag, wherever it is placed.
        for given in [
            vec!["--check"],
            vec!["--no-template", "--check"],
            vec!["--check", "--dry"],
        ] {
            let err = parse(&strings(&given)).err().unwrap();
            assert!(
                err.starts_with("--check は --dry に改名した") && err.ends_with(&format!("{}）", usage())),
                "{given:?} → {err}"
            );
        }
        for given in [vec!["--template", "x"], vec!["--no-template", "--template"]] {
            let err = parse(&strings(&given)).err().unwrap();
            assert!(
                err.starts_with("--template は無くした（seed はハーネスに同梱した。")
                    && err.ends_with(&format!("（{}）", usage())),
                "{given:?} → {err}"
            );
        }
    }
}
