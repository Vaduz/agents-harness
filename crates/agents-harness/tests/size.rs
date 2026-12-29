//! Decision table for size (the code size check; → src/agents_harness/docs/code-checks.md#コードの大きさ).
//!
//! In a temporary directory it builds a stand-in repository (a git clone with a `Cargo.toml` and some files) and launches
//! `size` of the built binary. The directory has no `cargo`, so it also checks that a machine without the tool still judges
//! the size of a file and passes with one line saying what was not measured. The length and the arguments of a function are
//! judged from the JSON of `--findings` (the form the measurers hand over), so no table here runs clippy. It holds failing
//! examples and passing examples in pairs (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ). How
//! a file is counted and judged is checked by the crate's unit tests (crates/agents-harness/src/size/).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::subcommand::{expect_exit, run_subcommand};
use common::{Scratch, git, run_isolated, text, write};

const SRC: &str = "crates/x/src";

/// A stand-in repository: a Rust manifest (the marker of the language), the settings `config`, and `files`, all added to
/// the index.
fn repo(scratch: &Scratch, config: &str, files: &[(&str, String)]) -> PathBuf {
    let root = scratch.path.join("repo");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main", "."]);
    write(&root, "Cargo.toml", "[workspace]\n");
    write(&root, ".config/agent-harness.toml", config);
    git(&root, &["add", "--", "Cargo.toml", ".config/agent-harness.toml"]);
    for (rel, body) in files {
        write(&root, rel, body);
        git(&root, &["add", "--", rel]);
    }
    root
}

/// A source of `lines` lines of code.
fn code(lines: usize) -> String {
    "fn f() {}\n".repeat(lines)
}

fn run(root: &Path, args: &[&str]) -> Output {
    run_subcommand(root, "size", args)
}

fn expect(done: &Output, code: i32) -> String {
    expect_exit(done, code)
}

/// A JSON file of findings in the scratch directory, and its path.
fn findings(scratch: &Scratch, rows: &[(&str, &str, usize, usize)]) -> String {
    let rows: Vec<String> = rows
        .iter()
        .map(|(path, kind, line, value)| {
            format!(r#"{{"path":"{path}","kind":"{kind}","name":"f","line":{line},"value":{value}}}"#)
        })
        .collect();
    let file = scratch.path.join("findings.json");
    fs::write(&file, format!("[{}]", rows.join(","))).unwrap();
    file.to_string_lossy().into_owned()
}

#[test]
fn a_file_over_the_limit_stops_with_its_path_and_lines() {
    // Failing example: a file of 301 lines. Passing example: a file of 300 lines next to it, and the same clone with
    // `--no-gate`, which only lists. The machine has no cargo, so the functions are not measured and a line says so.
    let scratch = Scratch::new("size-over");
    let big = format!("{SRC}/big.rs");
    let edge = format!("{SRC}/edge.rs");
    let root = repo(&scratch, "", &[(&big, code(301)), (&edge, code(300))]);
    let done = run(&root, &[]);
    let out = expect(&done, 1);
    assert!(out.contains(&format!("{big}  301 行（限度 300）")), "{out}");
    assert!(!out.contains(&edge), "{out}");
    assert!(
        out.contains("— rust: cargo clippy が無いので、関数の行数と引数を測っていない"),
        "{out}"
    );
    assert!(text(&done.stderr).contains("意味空間"), "{}", text(&done.stderr));
    let listed = expect(&run(&root, &["--no-gate"]), 0);
    assert!(listed.contains(&format!("{big}  301 行")), "{listed}");
}

#[test]
fn a_missing_tool_does_not_stop_a_clean_repository() {
    // Passing example: nothing over the limit, and no cargo: one line saying the functions were not measured, exit 0.
    // Failing example (of the same repository): the file over the limit still stops, so the missing tool hides nothing of the
    // file sizes.
    let scratch = Scratch::new("size-no-tool");
    let root = repo(&scratch, "", &[(&format!("{SRC}/a.rs"), code(10))]);
    let out = expect(&run(&root, &[]), 0);
    assert!(
        out.contains("— rust: cargo clippy が無いので、関数の行数と引数を測っていない"),
        "{out}"
    );
    assert!(out.contains("限度を超えるファイル 0 件"), "{out}");
    write(&root, &format!("{SRC}/a.rs"), &code(301));
    expect(&run(&root, &[]), 1);
}

#[test]
fn a_repository_without_the_language_is_told_nothing() {
    // Passing example: a 400-line Rust file in a clone with no Cargo.toml prints nothing and exits 0, and so does
    // `enabled = false` in a clone that has it. Failing example: the same file in a clone with Cargo.toml stops.
    let scratch = Scratch::new("size-no-language");
    let path = format!("{SRC}/big.rs");
    let root = repo(&scratch, "", &[(&path, code(400))]);
    git(&root, &["rm", "-q", "-f", "--", "Cargo.toml"]);
    let done = run(&root, &[]);
    assert_eq!(expect(&done, 0), "");
    assert_eq!(text(&done.stderr), "");
    write(&root, "Cargo.toml", "[workspace]\n");
    git(&root, &["add", "--", "Cargo.toml"]);
    expect(&run(&root, &[]), 1);
    write(&root, ".config/agent-harness.toml", "[size]\nenabled = false\n");
    assert_eq!(expect(&run(&root, &[]), 0), "");
}

#[test]
fn lines_after_the_test_module_and_blank_and_comment_lines_are_not_counted() {
    // Passing example: 200 lines of code, 150 blank lines, 150 comment lines and a test module of 200 lines.
    // Failing example: the same file with 101 more lines of code before the test module.
    let scratch = Scratch::new("size-count");
    let path = format!("{SRC}/counted.rs");
    let tests = format!("#[cfg(test)]\nmod tests {{\n{}}}\n", code(200));
    let body = |lines: usize| format!("{}{}{}{tests}", code(lines), "\n".repeat(150), "// c\n".repeat(150));
    let root = repo(&scratch, "", &[(&path, body(200))]);
    let out = expect(&run(&root, &[]), 0);
    assert!(!out.contains(&path), "{out}");
    write(&root, &path, &body(301));
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{path}  301 行")), "{out}");
}

#[test]
fn a_file_that_only_holds_tests_is_not_counted_and_a_file_beside_it_is() {
    // Passing example: the file that `#[cfg(test)] mod tests;` declares, a file under its directory, and the `tests/` of a
    // package. Failing example: a file of the same size that no test declaration points to.
    let scratch = Scratch::new("size-test-only");
    let root = repo(
        &scratch,
        "",
        &[
            (&format!("{SRC}/tree/mod.rs"), "#[cfg(test)]\nmod tests;\n".to_string()),
            (&format!("{SRC}/tree/tests.rs"), code(400)),
            (&format!("{SRC}/tree/tests/deep.rs"), code(400)),
            (&format!("{SRC}/tree/other.rs"), code(400)),
            ("tests/it.rs", code(400)),
        ],
    );
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{SRC}/tree/other.rs  400 行")), "{out}");
    assert!(
        !out.contains("tests.rs") && !out.contains("deep.rs") && !out.contains("it.rs"),
        "{out}"
    );
}

#[test]
fn an_exempt_file_passes_and_a_look_alike_stops() {
    // Passing example: a file named in `[size.exempt]` by its exact path is not stopped, and is listed with its reason only
    // in the listing form. Failing example: a file whose name only starts with it.
    let scratch = Scratch::new("size-exempt");
    let table = format!("{SRC}/table.rs");
    let config = format!("[size.exempt]\n\"{table}\" = \"対応表で、意味空間が 1 つ\"\n");
    let root = repo(&scratch, &config, &[(&table, code(350))]);
    let out = expect(&run(&root, &[]), 0);
    assert!(!out.contains(&format!("{table}  ")), "{out}");
    let listed = expect(&run(&root, &["--no-gate"]), 0);
    assert!(
        listed.contains(&format!("{table}  350 行  除外  対応表で、意味空間が 1 つ")),
        "{listed}"
    );
    let more = format!("{SRC}/table_more.rs");
    write(&root, &more, &code(350));
    git(&root, &["add", "--", &more]);
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{more}  350 行")), "{out}");
}

#[test]
fn a_row_of_the_table_that_is_not_needed_stops() {
    // Failing example: a row without a reason, and a row whose file went under the limit, was removed, or is only tests.
    // Passing example: the same row with the file over the limit and a reason is needed.
    let scratch = Scratch::new("size-stale");
    let table = format!("{SRC}/table.rs");
    let config = |reason: &str| format!("[size.exempt]\n\"{table}\" = \"{reason}\"\n");
    let root = repo(&scratch, &config("対応表"), &[(&table, code(301))]);
    expect(&run(&root, &[]), 0);
    write(&root, ".config/agent-harness.toml", &config(""));
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{table}  理由が空")), "{out}");
    assert!(out.contains(&format!("{table}  301 行（限度 300）")), "{out}");
    write(&root, ".config/agent-harness.toml", &config("対応表"));
    write(&root, &table, &code(10));
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{table}  10 行で")), "{out}");
    git(&root, &["rm", "-q", "-f", "--", &table]);
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{table}  ファイルが無い")), "{out}");
    write(&root, &table, &code(301));
    write(&root, &format!("{SRC}/mod.rs"), "#[cfg(test)]\nmod table;\n");
    git(&root, &["add", "--", &table, &format!("{SRC}/mod.rs")]);
    let out = expect(&run(&root, &[]), 1);
    assert!(out.contains(&format!("{table}  数えないファイル")), "{out}");
}

#[test]
fn the_limits_follow_the_settings_and_the_language_section_overrides_them() {
    // Failing example: a file of 150 lines against a limit of 100 in `[size]`, and against 100 in `[size.rust]`. Passing
    // example: the same file when `[size.rust]` raises the limit above the common one, when the common limit is 0 (not
    // judged), and when `[size.rust]` is negative.
    let scratch = Scratch::new("size-limits");
    let root = repo(&scratch, "", &[(&format!("{SRC}/a.rs"), code(150))]);
    let with = |config: &str| {
        write(&root, ".config/agent-harness.toml", config);
        run(&root, &[])
    };
    expect(&with(""), 0);
    let out = expect(&with("[size]\nfile_lines = 100\n"), 1);
    assert!(out.contains("150 行（限度 100）"), "{out}");
    let out = expect(&with("[size.rust]\nfile_lines = 100\n"), 1);
    assert!(out.contains("150 行（限度 100）"), "{out}");
    expect(&with("[size]\nfile_lines = 100\n[size.rust]\nfile_lines = 200\n"), 0);
    expect(&with("[size]\nfile_lines = 0\n"), 0);
    expect(&with("[size]\nfile_lines = 100\n[size.rust]\nfile_lines = -1\n"), 0);
}

#[test]
fn functions_and_arguments_are_judged_from_the_findings_given() {
    // Failing example, for each of the two items: a function of 101 lines against 100, and one with 8 arguments against 7.
    // Passing example: 100 lines and 7 arguments, and the same findings against the raised limits of `[size.rust]`.
    let scratch = Scratch::new("size-findings");
    let root = repo(&scratch, "", &[]);
    let over = findings(
        &scratch,
        &[
            ("src/a.rs", "function_lines", 12, 101),
            ("src/a.rs", "arguments", 30, 8),
        ],
    );
    let out = expect(&run(&root, &["--findings", &over]), 1);
    assert!(out.contains("src/a.rs:12  f  101 行（限度 100）"), "{out}");
    assert!(out.contains("src/a.rs:30  f  引数 8（限度 7）"), "{out}");
    let edge = findings(
        &scratch,
        &[
            ("src/a.rs", "function_lines", 12, 100),
            ("src/a.rs", "arguments", 30, 7),
        ],
    );
    expect(&run(&root, &["--findings", &edge]), 0);
    write(
        &root,
        ".config/agent-harness.toml",
        "[size.rust]\nfunction_lines = 120\narguments = 9\n",
    );
    expect(&run(&root, &["--findings", &over]), 0);
    write(
        &root,
        ".config/agent-harness.toml",
        "[size.rust]\nfunction_lines = 60\narguments = 5\n",
    );
    expect(&run(&root, &["--findings", &edge]), 1);
    let bad = scratch.path.join("bad.json");
    fs::write(&bad, "[{\"path\":\"a\"}]").unwrap();
    expect(&run(&root, &["--findings", &bad.to_string_lossy()]), 2);
    expect(&run(&root, &["--findings", "/nonexistent.json"]), 2);
}

#[test]
fn the_unit_and_the_reason_follow_the_display_language() {
    // Passing example: in English, the unit is English only. Failing example (for the same words): in Japanese, the same
    // line has the Japanese unit, and neither has the other language.
    let scratch = Scratch::new("size-lang");
    let path = format!("{SRC}/big.rs");
    let root = repo(&scratch, "", &[(&path, code(350))]);
    let en = run_isolated(&root, &["size"], &[(common::LANG_ENV, "en".to_string())]);
    let out = expect(&en, 1);
    let line = out.lines().find(|line| line.contains(&path)).unwrap_or_default();
    assert!(line.contains("350 lines (limit 300)"), "{out}");
    assert!(!line.contains('行') && !line.contains("限度"), "{out}");
    let ja = expect(&run(&root, &[]), 1);
    let line = ja.lines().find(|line| line.contains(&path)).unwrap_or_default();
    assert!(line.contains("350 行（限度 300）"), "{ja}");
    assert!(!line.contains("lines") && !line.contains("limit"), "{ja}");
}

#[test]
fn usage_errors_exit_with_2() {
    let scratch = Scratch::new("size-usage");
    let root = repo(&scratch, "", &[]);
    for args in [&["--bogus"][..], &["--no-gate", "x"][..], &["--findings"][..]] {
        let done = run(&root, args);
        expect(&done, 2);
        assert!(text(&done.stderr).contains("使い方: harness size"), "{args:?}");
    }
}
