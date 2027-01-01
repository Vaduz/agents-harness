//! Checks only that the bundled TypeScript can be read as syntax (`harness ts-syntax`).
//!
//! It looks at syntax only, not types or style (those are the derived repository's `typecheck` and `lint`).
//!
//! This step is needed because the harness repository has no `package.json` at its root, so `typecheck` / `lint` / `check:format`
//! never run in the harness repository (→
//! docs/development.md#typescript-のテストと-doctor). Even if a bundled `.ts` is syntactically broken, nobody in a derived
//! repository notices until they `bun install`. In fact a glob written inside `/** … */` closed the comment, the derived repository's
//! pre-commit failed with a SyntaxError, and the import was reverted.
//!
//! `harness check-derived` closes the same gap more widely, but it needs `bun install` and the network, so it is not run before commit.
//! This one needs neither the network nor `bun install` (it only passes the source to bun's transpiler), so it can be placed before commit.
//!
//! A missing tool does not fail the run. If bun is missing it prints one line and exits 0
//! (→ src/agents_harness/docs/languages.md#ツールが無いマシン). It fails only when bun is present and the syntax is
//! broken.
//!
//! The body of the check lives in the executable, so this step does not disappear even in a clone where the place for Node tools (`src/agents_harness/code/` etc.; delete
//! it if Node is not used → src/agents_harness/docs/layout.md#削除したファイルを参照するチェック) has been removed.

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::targets::report_unreadable;
use crate::config;
use crate::languages;
use crate::msg;
use crate::named_paths;
use crate::pyjson::{self, value::Json};

pub fn description() -> String {
    msg!(
        "ts_syntax.help",
        "追跡している TypeScript のファイルが構文として読めるかをチェックし、読めないファイルがあれば終了コード 1 で終わる。

    harness ts-syntax [パス...] [--json]

チェックすること:
- 対象は `.ts` と `.tsx`。パスを指定しなければ、追跡ファイルの全部が対象。
- 見るのは構文だけで、型とコードの書き方は見ない。
- bun の transpiler を使う。ネットワークと `bun install` は要らない。bun が無ければ、その旨を出力して何もチェックしない。

オプション:
    --json  結果を JSON で出力する

指定したパスが、ディレクトリを指すシンボリックリンクかサブモジュールのときは、読まずに除き、指摘にしない。

終了コード:
    0  読めないファイルが無い（bun が無いか起動できない場合も含む）
    1  読めないファイルがある、または指定したパスのファイルを読み取れない
    2  知らないフラグ"
    )
}

const EXTENSIONS: &[&str] = &[".ts", ".tsx"];
const PARSE_TIMEOUT: u64 = 120;

/// The body run on the bun side. Targets are passed on stdin, one path per line. `.tsx` uses a different loader.
const PARSER: &str = r#"
const names = (await Bun.stdin.text()).split("\n").filter(Boolean);
const loaders = { ts: new Bun.Transpiler({ loader: "ts" }), tsx: new Bun.Transpiler({ loader: "tsx" }) };
const broken = [];
for (const name of names) {
  const loader = name.endsWith(".tsx") ? loaders.tsx : loaders.ts;
  try {
    loader.transformSync(await Bun.file(name).text());
  } catch (error) {
    broken.push({ file: name, detail: String(error).split("\n")[0] });
  }
}
console.log(JSON.stringify({ checked: names.length, broken }));
"#;

fn typescript(name: &str) -> bool {
    EXTENSIONS.iter().any(|extension| name.ends_with(extension))
}

/// The `.ts` / `.tsx` files to check. With no paths, they are picked from all tracked files.
fn targets(root: &Path, given: &[String]) -> Vec<String> {
    if !given.is_empty() {
        return named_paths::with_text(root, given)
            .into_iter()
            .filter(|name| typescript(name))
            .collect();
    }
    languages::tracked_files(root)
        .into_iter()
        .filter(|name| typescript(name))
        .collect()
}

/// A broken file (file, detail).
struct Broken {
    file: String,
    detail: String,
}

/// Throws the files at bun and returns (broken files, reason it could not be launched).
fn parse(root: &Path, bun: &str, names: &[String]) -> (Vec<Broken>, String) {
    // The list of file names is passed through a temporary file (so that even if the list exceeds the pipe capacity and
    // bun exits before reading it all, it does not end silently with SIGPIPE; →
    // docs/decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す).
    let stdin = match crate::stdin_file::stdin_with(names.join("\n").as_bytes()) {
        Ok(stdin) => stdin,
        Err(err) => return (Vec::new(), err.to_string()),
    };
    // Stdout and stderr are read while waiting for the end (if bun writes more than the pipe capacity, the side that
    // waits without reading and bun stall each other and it goes on until the timeout; →
    // docs/decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す).
    // `run_prepared()` does the reading and the waiting.
    let mut command = Command::new(bun);
    command.args(["-e", PARSER]).current_dir(root).stdin(stdin);
    let raw = match crate::process::timed::run_prepared(&mut command, Duration::from_secs(PARSE_TIMEOUT)) {
        Ok(raw) => raw,
        Err(crate::process::Failure::Spawn(err)) => return (Vec::new(), err.to_string()),
        Err(crate::process::Failure::Timeout) => {
            return (
                Vec::new(),
                format!("Command '[{bun:?}, '-e', ...]' timed out after {PARSE_TIMEOUT} seconds"),
            );
        }
    };
    let stdout = String::from_utf8_lossy(&raw.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&raw.stderr).into_owned();
    let last = crate::pytext::splitlines(stdout.trim())
        .last()
        .map_or_default(std::string::ToString::to_string);
    if let Ok(serde_json::Value::Object(body)) = serde_json::from_str::<serde_json::Value>(&last) {
        let rows = body
            .get("broken")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let text = |row: &serde_json::Value, key: &str| {
            row.get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        (
            rows.iter()
                .map(|row| Broken {
                    file: text(row, "file"),
                    detail: text(row, "detail"),
                })
                .collect(),
            String::new(),
        )
    } else {
        let reason = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        (Vec::new(), reason.chars().take(400).collect())
    }
}

fn compact(value: &Json) -> String {
    pyjson::dump::dumps_with(value, None, false)
}

fn answer(checked: usize, broken: &[Broken], skipped: &str) -> String {
    let rows = broken
        .iter()
        .map(|row| Json::object(vec![("file", Json::str(&row.file)), ("detail", Json::str(&row.detail))]))
        .collect();
    compact(&Json::object(vec![
        ("checked", Json::Int(checked as i64)),
        ("broken", Json::Array(rows)),
        ("skipped", Json::str(skipped)),
    ]))
}

pub fn main(args: &[String]) -> i32 {
    if let Some(code) = crate::args::refuse_args("ts-syntax", args) {
        return code;
    }
    let root = config::repo_root::root();
    let as_json = args.iter().any(|arg| arg == "--json");
    let given: Vec<String> = args.iter().filter(|arg| !arg.starts_with('-')).cloned().collect();
    if report_unreadable(root, &given) {
        return 1;
    }
    let names = targets(root, &given);

    let (bun, place) = languages::tools::resolve(root, "bun");
    if bun.is_empty() {
        if as_json {
            println!("{}", answer(0, &[], &msg!("ts_syntax.no_bun", "bun が無い")));
        } else {
            println!(
                "— {}",
                msg!(
                    "ts_syntax.no_bun_note",
                    "bun が無いので、TS の構文をチェックしていない（対象 {count} ファイル）。インストールする: {install}",
                    count = names.len(),
                    install = languages::tools::install_hint(&["bun".to_string()])
                )
            );
        }
        return 0;
    }
    if names.is_empty() {
        if as_json {
            println!("{}", answer(0, &[], ""));
        } else {
            println!(
                "{}",
                msg!("ts_syntax.no_targets", "チェックする TypeScript のファイルが無い")
            );
        }
        return 0;
    }
    let (broken, error) = parse(root, &bun, &names);
    if !error.is_empty() {
        // Failing to launch is distinct from "broken". The reason is reported without failing (a problem on the tool side).
        if as_json {
            println!("{}", answer(0, &[], &error));
        } else {
            println!(
                "— {}",
                msg!(
                    "ts_syntax.spawn",
                    "bun を起動できないので、TS の構文をチェックしていない: {error}",
                    error = error
                )
            );
        }
        return 0;
    }
    if as_json {
        println!("{}", answer(names.len(), &broken, ""));
    } else {
        println!(
            "{}",
            msg!(
                "ts_syntax.summary",
                "TypeScript の {count} ファイルのうち、構文として読めないのは {broken} ファイル（bun: {place}）",
                count = names.len(),
                broken = broken.len(),
                place = place
            )
        );
        for row in &broken {
            println!("  {}  {}", row.file, row.detail);
        }
        if !broken.is_empty() {
            println!(
                "\n{}",
                msg!(
                    "ts_syntax.glob_hint",
                    "よくある原因は、ブロックコメントの中に書いた glob（アスタリスク 2 つと `/`）で、そこでコメントが\n\
                     閉じる。例のパスは山括弧の形で書く。"
                )
            );
        }
    }
    i32::from(!broken.is_empty())
}
