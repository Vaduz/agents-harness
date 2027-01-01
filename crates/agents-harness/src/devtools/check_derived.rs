//! check-derived.
//!
//! This module holds the entry (arguments and `-h`), the order of the stages, and the check of the tools. The parts shared
//! with harness-only are in the siblings `closed_clone` (the closed mise environment and launching a child) and
//! `doctor_json` (reading `doctor --json`). The children, by what changes together:
//! - `build`: building the first-run clone (`init` and its commit) and the handle (`Built`) the stages use.
//! - `harness`: the stages (a) and (c), the checks of the harness in the built clone.
//! - `node`: the stage (b), the first run of Node and the harness document's `steps` example.
//! - `tsx`: the `.tsx` pass and fail pairs of the stage (b).
//! - `readme`: reading the harness document's `steps` example.

mod build;
mod harness;
mod node;
mod readme;
mod tsx;

use std::path::{Path, PathBuf};
use std::time::Instant;

use self::build::Built;
use super::closed_clone::seconds;
use crate::i18n::Lang;
use crate::msg;
use crate::pin;
use crate::tempdir::TempDir;
use crate::{config, languages};

/// The description for `check-derived -h`.
pub fn description() -> String {
    msg!(
        "check_derived.help",
        "派生リポジトリを新しく作る手順を一時ディレクトリで実行し、ハーネスのチェックと Node の初回の実行が成功するかを確認する。

    harness check-derived [--keep] [--package-dir <dir>] [--language <ja|en>]

clone を作る手順:
1. 一時ディレクトリに隔離した mise のディレクトリを作り、いまのバージョンのディレクトリに実行ファイルを置く。
2. 空の git の clone で `init --language <言語>` を実行する。配布するファイルと、同梱の seed が置かれる。
3. 置かれたファイルを commit する。

チェックするステップ（表示する順に実行する）:
- (a) ハーネス: bootstrap の `sync --check` と `check hook` が 0 で終わり、doctor に defect が無く、clone が変更されない。
- (c) `.agents/*` を無視し、配布したディレクトリだけを除外から戻す形で、(a) と同じことが成功する。
- (b) Node の初回の実行。内容は次のとおり。
  - 配布した package.fragment.json の scripts と devDependencies から、ルートの package.json を作る。
  - `template apply` を実行し、node を条件にする単位が追加で適用され（前に適用した単位は記録に残る）、`template apply --check` が 0 になる。
  - `bun install`・`bun run lint`・`bun run check:format` が成功する。
  - docs/harness/overview.md の [git.pre_commit] steps の例を設定に書くと、`.ts` の commit が git のフックを通り、すべての step が実行される。
  - 例のコメントになっている lint と typecheck の step を追加しても、同じように成功する。
  - `.tsx` は、問題の無いものが typecheck と lint を通り、型の誤りと層の規則の違反がエラーになる。

オプション:
    --language <ja|en>   clone の言語。既定は ja
    --package-dir <dir>  この実行ファイルの代わりに <dir>/harness を置く
    --keep               一時ディレクトリを残して、場所を出す

出力は、言語と結果とステップごとの時間の 1 行と、失敗した内容。

終了コード:
    0  成功した
    1  失敗した。bun か mise が無い。Cargo.toml のバージョンが prerelease（init が固定を拒むため、clone を作れない）
    2  引数の誤り、ハーネスのリポジトリでない

bun install がネットワークに接続するので、commit 前のチェックには入れていない。詳細は {ref:docs/development.md#派生リポジトリの形での確認}。"
    )
}

/// The bun executable, resolved as the harness resolves any tool (`languages::tools::resolve`: mise first, then PATH).
/// Empty if absent.
fn find_bun() -> String {
    languages::tools::resolve(config::repo_root::root(), "bun").0
}

const USAGE: &str = "使い方: check-derived [--keep] [--package-dir <dir>] [--language <ja|en>]";

/// The parsed arguments.
#[derive(Debug, PartialEq)]
struct Options {
    package_dir: Option<PathBuf>,
    keep: bool,
    /// The language of the clone to build (passed to init's `--language`). The default is ja.
    language: Lang,
}

/// Parses the arguments. Returns the parsed arguments or the usage-error message.
fn parse(args: &[String]) -> Result<Options, String> {
    if args.iter().any(|arg| arg == "--template") {
        return Err(format!(
            "--template はない。check-derived は同梱の seed を空の clone に適用するので、テンプレートの checkout は必要ない（{USAGE}）"
        ));
    }
    let keep = args.iter().any(|arg| arg == "--keep");
    let rest: Vec<&String> = args.iter().filter(|arg| *arg != "--keep").collect();
    let mut package_dir = None;
    let mut language = Lang::Ja;
    let mut index = 0;
    while index < rest.len() {
        let arg = rest[index].as_str();
        match (arg, rest.get(index + 1)) {
            ("--package-dir", Some(value)) => {
                package_dir =
                    Some(std::fs::canonicalize(value.as_str()).unwrap_or_else(|_| PathBuf::from(value.as_str())));
            }
            ("--language", Some(value)) => {
                language = Lang::from_code(value)
                    .ok_or_else(|| format!("--language の {value} は言語でない（ja か en。{USAGE}）"))?;
            }
            _ => return Err(format!("知らない引数: {arg}（{USAGE}）")),
        }
        index += 2;
    }
    Ok(Options {
        package_dir,
        keep,
        language,
    })
}

/// The names of the tools that are absent (`bun` first, then `mise`). Empty if both are there.
fn lacking_tools(bun: &str, mise_found: bool) -> Vec<&'static str> {
    [("bun", !bun.is_empty()), ("mise", mise_found)]
        .into_iter()
        .filter(|(_, found)| !found)
        .map(|(name, _)| name)
        .collect()
}

/// Creates the scratch directory under the temp directory (`TempDir`: the one way to make one, mode 0700, removed on drop unless `--keep`) and resolves its path to the canonical form. The error is the
/// reason it could not be created.
fn make_scratch() -> Result<TempDir, std::io::Error> {
    let mut scratch = TempDir::new("agents-check-derived-")?;
    scratch.resolve()?;
    Ok(scratch)
}

/// Runs the stages (a), (c) and (b) in this order against the built environment. Appends each stage's time and
/// verdict to `timings` and returns the blocks of the problems found (empty if every stage passed).
fn run_stages(built: &Built, bun: &str, timings: &mut Vec<String>) -> Vec<String> {
    type Stage<'a> = (&'a str, Box<dyn FnOnce(&mut Vec<String>) -> Vec<String> + 'a>);
    let stages: Vec<Stage> = vec![
        ("(a) ハーネス", Box::new(|_| harness::harness_problems(built))),
        (
            "(c) .agents/* を無視する派生リポジトリの形",
            Box::new(|_| harness::ignored_problems(built)),
        ),
        (
            "(b) Node の初回",
            Box::new(|timings| node::node_problems(built, bun, timings)),
        ),
    ];
    let mut blocks = Vec::new();
    for (label, stage) in stages {
        let start = Instant::now();
        let found = stage(timings);
        let verdict = if found.is_empty() { "成功" } else { "失敗" };
        timings.push(format!("{label} {verdict}（{} 秒）", seconds(start)));
        blocks.extend(found.into_iter().map(|row| format!("--- {label} ---\n{row}")));
    }
    blocks
}

/// The first line of the result: the language, the verdict, the times of the stages, and where the scratch directory
/// was kept (`kept` is empty if it was removed).
fn summary_line(language: Lang, passed: bool, timings: &[String], kept: &str) -> String {
    format!(
        "check-derived --language {}: {}（{}）{kept}",
        language.code(),
        if passed { "成功" } else { "失敗" },
        timings.join("・")
    )
}

/// Returns the path of mise when both bun and mise are there; otherwise the line to print saying what is missing.
fn require_tools(bun: &str, mise: Option<PathBuf>) -> Result<PathBuf, String> {
    let lacking = lacking_tools(bun, mise.is_some());
    match mise {
        Some(mise) if lacking.is_empty() => Ok(mise),
        _ => Err(format!(
            "check-derived: 実行していない（{} が無い。インストール: {}）",
            lacking.join("・"),
            crate::languages::tools::install_hint(&lacking.iter().map(ToString::to_string).collect::<Vec<_>>())
        )),
    }
}

/// Builds the closed environment in `scratch` and runs the stages. Appends the times to `timings` and returns the
/// blocks of the problems (the one block "could not be built" if the build failed).
fn build_and_run(scratch: &Path, mise: &Path, bun: &str, options: &Options, timings: &mut Vec<String>) -> Vec<String> {
    match build::build(scratch, mise, options.package_dir.as_deref(), options.language, timings) {
        Err(problem) => vec![format!("--- clone を作れなかった ---\n{problem}")],
        Ok(mut built) => {
            build::add_bun_to_path(&mut built.env, bun);
            run_stages(&built, bun, timings)
        }
    }
}

/// Runs `check-derived`: reading the arguments, checking bun and mise, building the closed environment in a
/// scratch directory, running the stages, and printing the result. Returns 0 if every stage passed, 2 for a usage error (nothing is run), otherwise 1.
///
/// The stages in order: `parse` → `find_bun` and `require_tools` → `make_scratch` → `build_and_run`
/// (`build` → `add_bun_to_path` → `run_stages`) → remove the scratch directory (unless `--keep`) → `summary_line` and
/// the blocks.
pub fn main(args: &[String]) -> i32 {
    let options = match parse(args) {
        Ok(parsed) => parsed,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    let bun = find_bun();
    let mise = match require_tools(&bun, pin::mise::find_mise()) {
        Ok(mise) => mise,
        Err(line) => {
            println!("{line}");
            return 1;
        }
    };
    let scratch = match make_scratch() {
        Ok(scratch) => scratch,
        Err(err) => {
            println!("check-derived: 失敗（一時ディレクトリを作れない: {err}）");
            return 1;
        }
    };
    let mut timings: Vec<String> = Vec::new();
    let blocks = build_and_run(&scratch.path, &mise, &bun, &options, &mut timings);
    let kept = if options.keep {
        format!(" 残した: {}", scratch.keep().display())
    } else {
        drop(scratch);
        String::new()
    };
    println!("{}", summary_line(options.language, blocks.is_empty(), &timings, &kept));
    for block in &blocks {
        println!("{block}");
    }
    i32::from(!blocks.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_arguments() {
        let args = |list: &[&str]| list.iter().map(std::string::ToString::to_string).collect::<Vec<_>>();
        // Failing example: the removed --template is a usage error whether or not it has a value (it is not silently
        // ignored).
        for given in [vec!["--template"], vec!["--keep", "--template", "/x"]] {
            let why = parse(&args(&given)).unwrap_err();
            assert!(why.contains("--template はない"), "{given:?}: {why}");
        }
        assert!(parse(&args(&["--no-such"])).is_err());
        assert!(parse(&args(&["--package-dir"])).is_err());
        // Failing example: --language with no value, and a value that is not a language.
        assert!(parse(&args(&["--language"])).is_err());
        let why = parse(&args(&["--language", "fr"])).unwrap_err();
        assert!(why.starts_with("--language の fr は言語でない（ja か en。"), "{why}");
        // Passing example: runs with no arguments, and the language default is ja (it is not left to init's default).
        let options = |package_dir: Option<&str>, keep: bool, language: Lang| Options {
            package_dir: package_dir.map(PathBuf::from),
            keep,
            language,
        };
        assert_eq!(parse(&args(&[])).unwrap(), options(None, false, Lang::Ja));
        assert_eq!(
            parse(&args(&["--keep", "--package-dir", "/x"])).unwrap(),
            options(Some("/x"), true, Lang::Ja)
        );
        assert_eq!(
            parse(&args(&["--language", "en", "--keep"])).unwrap(),
            options(None, true, Lang::En)
        );
        assert_eq!(
            parse(&args(&["--package-dir", "/x", "--language", "ja"])).unwrap(),
            options(Some("/x"), false, Lang::Ja)
        );
    }

    #[test]
    fn lacking_tools_names_what_is_absent() {
        // Passing example: both are there.
        assert!(lacking_tools("/bin/bun", true).is_empty());
        // Failing example: one or both are absent, in the order bun then mise (an empty bun means absent).
        assert_eq!(lacking_tools("", true), vec!["bun"]);
        assert_eq!(lacking_tools("/bin/bun", false), vec!["mise"]);
        assert_eq!(lacking_tools("", false), vec!["bun", "mise"]);
    }

    #[test]
    fn summary_line_shows_the_verdict_and_where_it_was_kept() {
        let timings = vec![
            "(a) ハーネス 成功（1 秒）".to_string(),
            "(b) Node の初回 失敗（2 秒）".to_string(),
        ];
        // Passing example: passed, removed.
        assert_eq!(
            summary_line(Lang::En, true, &timings, ""),
            "check-derived --language en: 成功（(a) ハーネス 成功（1 秒）・(b) Node の初回 失敗（2 秒））"
        );
        // Failing example: failed, kept.
        assert_eq!(
            summary_line(Lang::Ja, false, &[], " 残した: /t"),
            "check-derived --language ja: 失敗（） 残した: /t"
        );
    }

    #[test]
    fn require_tools_returns_mise_or_the_line_saying_what_is_missing() {
        // Passing example: both are there, so mise's path comes back.
        assert_eq!(
            require_tools("/bin/bun", Some(PathBuf::from("/bin/mise"))),
            Ok(PathBuf::from("/bin/mise"))
        );
        // Failing example: each missing tool is named, and the install command lists the same names.
        // The command depends on the kind of session (`languages::install` holds both forms).
        let of = |tools: &[&str]| {
            crate::languages::tools::install_hint(&tools.iter().map(ToString::to_string).collect::<Vec<_>>())
        };
        assert_eq!(
            require_tools("", Some(PathBuf::from("/bin/mise"))),
            Err(format!(
                "check-derived: 実行していない（bun が無い。インストール: {}）",
                of(&["bun"])
            ))
        );
        assert_eq!(
            require_tools("", None),
            Err(format!(
                "check-derived: 実行していない（bun・mise が無い。インストール: {}）",
                of(&["bun", "mise"])
            ))
        );
    }
}
