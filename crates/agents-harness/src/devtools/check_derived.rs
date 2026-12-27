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
        "派生リポジトリの 1 回目を組んで、ハーネスの検査と Node の 1 回目が実際に通るかを見る（同梱した seed から組む形）。

    harness check-derived [--keep] [--package-dir <dir>] [--language <ja|en>]

組み方は harness-only と同じで、部品もそこから使う。新しいリポジトリの作り方（空の git の clone に init。ADR 0003）をそのまま踏む。

1. 一時ディレクトリに mise の置き場を閉じ（ネットワークに出ない）、いま起動しているバージョンの置き場（github の backend の形）に
   この実行ファイルを置く。`--package-dir <dir>` を渡すと、<dir>/harness を置く。
2. 一時ディレクトリの空の git の clone で、その置き場の実行ファイルから init を `--language <言語>` を付けて打つ。言語は
   `--language` で選び、既定は ja（init の既定に任せず、毎回明示して渡す）。届けるファイルと配線に
   加えて、実行ファイルに同梱したテンプレートの seed がその言語で当たり、当てた記録ができる。当てたものを commit する。
   置き場のバージョンをいま起動しているバージョンにするのは、init が、固定するバージョンといま起動しているバージョンが同じときだけ seed を当てるため。
   Cargo.toml のバージョンが prerelease の間は、init が固定を拒むので組めずに落ちる。

工程は 3 つ。どれも、落ちたら理由と出力を並べて exit 1 にする。検査と点検は、届けた bootstrap から起動する。

- (a) ハーネス — bootstrap の sync --check が 0、check hook が 0、doctor の fail が 0 で、どれも clone を汚さない。
- (c) `.agents/*` を無視して、届けた置き場だけを打ち消す派生の形で、(a) と同じ 3 つが通る。打ち消しの規則はバージョンの固定
  ファイルの delivered から組む。
- (b) Node の 1 回目 — 届けた断片の scripts と devDependencies からルートの package.json を書き、ハーネスの説明の文書の手順どおり
  bootstrap の template apply で当てる条件 node の単位（Node の設定ファイルなど。空の clone の init では置かれない）を置く。
  記録の当てた単位が増えて前の単位が残り、続けて打つ template apply --check が 0 であることを確認し、commit する（単位の
  名前は check-derived 自身の同梱から引かず、置き場の実行ファイルの台帳と判定に任せる）。bun install し、lint と check:format を回す。ハーネスの説明の文書の [git.pre_commit] steps の
  例を設定に入れて計画に全部が出ることを確認し、`.ts` を 1 本足して、git の hook（届けた hook は bootstrap の check hook を
  起動する）を通して commit し、その例の工程が全部回って通ることを見る。続けて、ハーネスの説明の文書が「自分の `.ts` を追加してから入れる」と
  する typecheck の工程のコメントを外して足し、もう 1 本で同じことを見る。最後に `.tsx` を 1 本ずつ置いて typecheck と lint を回し、
  違反の無い形（JSX の有無）は通り、型の誤りと層の規則の違反は落ちることを見る。

bun・mise・ネットワーク（bun install）が要るので、commit の前には回さない。bun か mise が無ければ、回していないことを出して
exit 1 にする。結果の行には組んだ clone の言語を添える。ハーネスのリポジトリでだけ回る（入口の開発用の
下位コマンド）。使う一時ディレクトリは終わったら消す（`--keep` なら残して場所を出す）。"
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
            "--template は外した。check-derived は実行ファイルに同梱した seed を空の clone に当てて組むので、テンプレートの checkout は要らない（{USAGE}）"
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
            "(c) .agents/* を無視する派生の形",
            Box::new(|_| harness::ignored_problems(built)),
        ),
        (
            "(b) Node の 1 回目",
            Box::new(|timings| node::node_problems(built, bun, timings)),
        ),
    ];
    let mut blocks = Vec::new();
    for (label, stage) in stages {
        let start = Instant::now();
        let found = stage(timings);
        let verdict = if found.is_empty() { "通った" } else { "落ちた" };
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
        if passed { "通った" } else { "落ちた" },
        timings.join("・")
    )
}

/// Returns the path of mise when both bun and mise are there; otherwise the line to print saying what is missing.
fn require_tools(bun: &str, mise: Option<PathBuf>) -> Result<PathBuf, String> {
    let lacking = lacking_tools(bun, mise.is_some());
    match mise {
        Some(mise) if lacking.is_empty() => Ok(mise),
        _ => Err(format!(
            "check-derived: 回していない（{} が無い。入れる: mise install {}）",
            lacking.join("・"),
            lacking.join(" ")
        )),
    }
}

/// Builds the closed environment in `scratch` and runs the stages. Appends the times to `timings` and returns the
/// blocks of the problems (the one block "could not be built" if the build failed).
fn build_and_run(scratch: &Path, mise: &Path, bun: &str, options: &Options, timings: &mut Vec<String>) -> Vec<String> {
    match build::build(scratch, mise, options.package_dir.as_deref(), options.language, timings) {
        Err(problem) => vec![format!("--- 組めなかった ---\n{problem}")],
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
            println!("check-derived: 落ちた（一時ディレクトリを作れない: {err}）");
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
            assert!(why.contains("--template は外した"), "{given:?}: {why}");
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
            "(a) ハーネス 通った（1 秒）".to_string(),
            "(b) Node の 1 回目 落ちた（2 秒）".to_string(),
        ];
        // Passing example: passed, removed.
        assert_eq!(
            summary_line(Lang::En, true, &timings, ""),
            "check-derived --language en: 通った（(a) ハーネス 通った（1 秒）・(b) Node の 1 回目 落ちた（2 秒））"
        );
        // Failing example: failed, kept.
        assert_eq!(
            summary_line(Lang::Ja, false, &[], " 残した: /t"),
            "check-derived --language ja: 落ちた（） 残した: /t"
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
        assert_eq!(
            require_tools("", Some(PathBuf::from("/bin/mise"))),
            Err("check-derived: 回していない（bun が無い。入れる: mise install bun）".to_string())
        );
        assert_eq!(
            require_tools("", None),
            Err("check-derived: 回していない（bun・mise が無い。入れる: mise install bun mise）".to_string())
        );
    }
}
