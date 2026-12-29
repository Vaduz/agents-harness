//! `guard-cases`. Runs the guard decision table specific to the derived repository on that clone.
//!
//! The decision table file is the TOML file `.config/agent-harness-cases.toml`, and python3 is not launched (the user's
//! decision G2). Values assembled from the settings are looked up with an interpolation inside a string
//! (`${guard.<key>}`).

mod interpolate;
mod launch;
mod shape;

use std::fs;
use std::path::Path;

use crate::config;
use crate::msg;
use crate::tempdir::TempDir;

use interpolate::GuardValues;

/// The description shown by `guard-cases --help`.
pub fn description() -> String {
    msg!(
        "guard_cases.help",
        "派生リポジトリ固有の guard のテーブルテストを実行し、期待と判定が違う行があれば終了コード 1 で終わる。

    harness guard-cases

commit の前に実行するには、設定の [git.pre_commit] steps に足す。

読むファイル:
- その clone の .config/agent-harness-cases.toml の 3 つの表。ハーネスの共通の行は実行しない。
  - [[config]]: expect と command。[guard] の値で判定が変わる規則の行。
  - [[codex]]: 同じ形で、Codex の経路（agent=codex）の行。
  - [[owner]]: expect・owner・command・description と、任意の config。DB の持ち主かどうかで判定が変わる規則の行。
- .config/agent-harness.toml の [guard]。

行の書き方:
- expect は allow・ask・deny のどれか。コマンドは実行せず、判定だけを比較する。
- owner は true（行の一時リポジトリが持ち主）・false（持ち主の記録を置かない）・\"other\"（別のワーキングツリーが持ち主）のどれか。
- config は、行の一時リポジトリに置く .config/agent-harness.toml の内容。書かなければ最上位の owner_config を使う。
- command・config・owner_config の ${{guard.<キー>}} は、[guard] の値（書いていなければ既定値）に置き換える。配列は TOML の配列の形で入る。
- ${{guard.<キー>[<番号>]}} は配列の 1 要素（番号は 0 から）。文字どおりの ${{ は $${{ と書く。
- 知らないキー・範囲外の番号・型の違いは、表の形の誤り。

実行する行:
- [[config]] と [[codex]] は、[guard] name が空でなく、行が 1 つ以上あるときに実行する。
- [[owner]] は常に実行する。
- 出力の 1 行目の <N> config は、実行した行の数。実行しなければ 0 と理由を出す。

終了コード:
    0  違う行が無い。ファイルが無いときも 0 で、実行していないことを 1 行出す
    1  違う行がある。またはファイルが壊れている（TOML として読めない・表の形の誤り・プレースホルダの誤り）
    2  引数がある

詳しくは {ref:src/agents_harness/docs/hooks.md#固有のテーブルテスト} を参照。"
    )
}

/// The decision table file (relative to the root).
pub const CASES_REL: &str = ".config/agent-harness-cases.toml";
const DECISIONS: &[&str] = &["allow", "ask", "deny"];

/// One `(expectation, command)` row (`[[config]]` and `[[codex]]`). The command is the string after the interpolations
/// have been replaced.
struct BashCase {
    expect: String,
    command: String,
}

/// How the marker of an owner row is placed (`true`, `false` and `"other"` for owner in the decision table).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Owner {
    Here,
    Absent,
    Other,
}

/// The TOML placed in the temporary repository of an owner row (the top-level `owner_config` or the `config` of a row),
/// and its `[guard] db_owner_marker`.
#[derive(Clone, Debug, PartialEq)]
struct OwnerConfig {
    toml: String,
    marker: String,
}

/// An owner row (`[[owner]]`).
struct OwnerCase {
    expect: String,
    owner: Owner,
    config: OwnerConfig,
    command: String,
    description: String,
}

struct Cases {
    config: Vec<BashCase>,
    codex: Vec<BashCase>,
    owner: Vec<OwnerCase>,
}

/// Runs the decision table of this clone and returns the exit code.
///
/// The stages, in order: `early_exit` (`--help` and arguments); `missing_file` (no decision table file); `read_report`
/// (reading the TOML) and `shape_report` (the shape of the tables), each of which prints the reason and returns 1 when it
/// fails; `run_cases` (running guard for each row); `print_report` (the count line and the failed rows). `run` hands the
/// exit code up as `Err(code)` from a stage that ends the run, and the order of the output follows the order of the
/// stages.
pub fn main(rest: &[String]) -> i32 {
    match run(rest) {
        Ok(code) | Err(code) => code,
    }
}

fn run(rest: &[String]) -> Result<i32, i32> {
    if let Some(code) = early_exit(rest) {
        return Err(code);
    }
    let root = config::repo_root::root();
    let path = root.join(CASES_REL);
    if !path.is_file() {
        return Err(missing_file());
    }
    let table = read_report(&path)?;
    let guard = GuardValues::load();
    let cases = shape_report(&table, &guard)?;

    let written = cases.config.len() + cases.codex.len();
    let configured = guard.truthy("NAME") && written > 0;
    let failures = run_cases(&cases, configured, root)?;
    print_report(&cases, written, configured, &failures);
    Ok(i32::from(!failures.is_empty()))
}

/// Handles `--help` (0) and arguments (2, since none are taken). None when neither applies.
fn early_exit(rest: &[String]) -> Option<i32> {
    if rest
        .first()
        .is_some_and(|arg| matches!(arg.as_str(), "-h" | "--help" | "help"))
    {
        println!("{}", description());
        return Some(0);
    }
    if !rest.is_empty() {
        eprintln!(
            "{}",
            msg!("guard_cases.no_args", "引数は取らない: {value}", value = rest.join(" "))
        );
        return Some(2);
    }
    None
}

/// The exit code of a clone that has no decision table file: 0 (the file may be deleted in a derived repository).
fn missing_file() -> i32 {
    // The count part of the first line (`N config + M owner cases, K failures`) is printed in a form independent of the
    // language (the inspection C07 reads it).
    println!(
        "0 config + 0 owner cases, 0 failures{}",
        msg!(
            "guard_cases.no_cases",
            "・{path} が無いので、固有の guard のテーブルテストは実行していない",
            path = CASES_REL
        )
    );
    0
}

/// Reads the decision table file. If it cannot be read, prints the reason and returns `Err(1)`.
fn read_report(path: &Path) -> Result<toml::Table, i32> {
    read_table(path).map_err(|why| {
        println!(
            "{}",
            msg!(
                "guard_cases.unreadable",
                "{cases_rel} を読み込めない: {why}",
                cases_rel = CASES_REL,
                why = why
            )
        );
        1
    })
}

/// Builds the tables into a runnable form. If the shape is wrong, prints the number of problems and each of them, and
/// returns `Err(1)`.
fn shape_report(table: &toml::Table, guard: &GuardValues) -> Result<Cases, i32> {
    shape::shape(table, guard).map_err(|problems| {
        println!(
            "{}",
            msg!(
                "guard_cases.bad_shape",
                "{cases_rel} の表の形が違う: {count} 件",
                cases_rel = CASES_REL,
                count = problems.len()
            )
        );
        for line in &problems {
            println!("  {line}");
        }
        1
    })
}

/// Runs guard for each row and returns the lines of the rows that differ. The `[[config]]` and `[[codex]]` rows are run
/// only when `configured`; the `[[owner]]` rows are always run. If there is nothing to run, the temporary directory is not
/// made. If it cannot be made, prints the reason to standard error and returns `Err(1)`.
fn run_cases(cases: &Cases, configured: bool, root: &Path) -> Result<Vec<String>, i32> {
    let mut failures = Vec::new();
    if configured || !cases.owner.is_empty() {
        let scratch = match TempDir::new("agents-harness-guard-cases-") {
            Ok(mut scratch) => {
                let _ = scratch.resolve();
                scratch
            }
            Err(err) => {
                eprintln!(
                    "{}",
                    msg!("guard_cases.no_temp", "一時ディレクトリを作れない: {err}", err = err)
                );
                return Err(1);
            }
        };
        if configured {
            failures.extend(launch::bash_failures(&scratch, &cases.config, &[], root));
            failures.extend(launch::bash_failures(&scratch, &cases.codex, &["agent=codex"], root));
        }
        failures.extend(launch::owner_failures(&scratch, &cases.owner));
    }
    Ok(failures)
}

/// Prints the count line (the number of rows run, with a note if the config rows were skipped) and the failed rows.
/// `written` is the number of `[[config]]` and `[[codex]]` rows written.
fn print_report(cases: &Cases, written: usize, configured: bool, failures: &[String]) {
    let skipped = if configured || written == 0 {
        String::new()
    } else {
        msg!(
            "guard_cases.config_skipped",
            "・設定に依存する行は実行していない（TOML の guard.name が空）"
        )
    };
    // The count part is in a form independent of the language (the inspection C07 reads it). Only the trailing reference to
    // the decision table and the note are printed in the display language.
    println!(
        "{} config + {} owner cases, {} failures{}{skipped}",
        if configured { written } else { 0 },
        cases.owner.len(),
        failures.len(),
        msg!("guard_cases.cases_file", "（{path}）", path = CASES_REL)
    );
    for line in failures {
        println!("{line}");
    }
}

/// Reads the decision table file as TOML. If it cannot be read, the reason (a TOML error comes with its position).
fn read_table(path: &Path) -> Result<toml::Table, String> {
    let text = fs::read_to_string(path).map_err(|err| crate::reasons::os_error(&err, path))?;
    text.parse::<toml::Table>()
        .map_err(|err| crate::reasons::toml_error(&err, &text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use interpolate::tests::guard;

    fn table(text: &str) -> toml::Table {
        toml::from_str(text).unwrap()
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn early_exit_answers_help_and_arguments_only() {
        assert_eq!(early_exit(&[]), None);
        for flag in ["-h", "--help", "help"] {
            assert_eq!(early_exit(&strings(&[flag])), Some(0), "{flag}");
        }
        assert_eq!(early_exit(&strings(&["x"])), Some(2));
        assert_eq!(early_exit(&strings(&["a", "b"])), Some(2));
        // Only the first argument is looked at for the help; an argument before it is an error.
        assert_eq!(early_exit(&strings(&["x", "--help"])), Some(2));
    }

    #[test]
    fn missing_file_is_zero() {
        // A clone without the decision table file passes with 0 (the file may be deleted in a derived repository).
        assert_eq!(missing_file(), 0);
    }

    #[test]
    fn read_report_returns_the_table_or_one() {
        let dir = TempDir::new("agents-harness-guard-cases-test-").unwrap();
        let path = dir.path.join("cases.toml");
        fs::write(&path, "owner_config = \"\"\n").unwrap();
        assert!(read_report(&path).is_ok_and(|table| table.contains_key("owner_config")));
        fs::write(&path, "owner_config = [\n").unwrap();
        assert_eq!(read_report(&path).err(), Some(1));
        assert_eq!(read_report(&dir.path.join("absent.toml")).err(), Some(1));
    }

    #[test]
    fn shape_report_returns_the_cases_or_one() {
        let values = guard("");
        let ok = shape_report(&table("[[config]]\nexpect = \"allow\"\ncommand = \"ls\"\n"), &values);
        assert!(ok.is_ok_and(|cases| cases.config.len() == 1 && cases.codex.is_empty() && cases.owner.is_empty()));
        assert_eq!(shape_report(&table("stray = 1\n"), &values).err(), Some(1));
    }

    #[test]
    fn run_cases_runs_nothing_without_rows_to_run() {
        let empty = Cases {
            config: Vec::new(),
            codex: Vec::new(),
            owner: Vec::new(),
        };
        let root = Path::new(".");
        assert_eq!(run_cases(&empty, true, root), Ok(Vec::new()));
        assert_eq!(run_cases(&empty, false, root), Ok(Vec::new()));
        // Rows are written but not configured (guard.name is empty): they are not run, so guard is not launched.
        let written = Cases {
            config: vec![BashCase {
                expect: "deny".to_string(),
                command: "x".to_string(),
            }],
            codex: Vec::new(),
            owner: Vec::new(),
        };
        assert_eq!(run_cases(&written, false, root), Ok(Vec::new()));
    }
}
