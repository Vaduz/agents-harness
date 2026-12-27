//! Decision table for size on a TypeScript clone (→ docs/decisions/languages.md#typescript-の大きさは同梱の検査器が構文木から測る).
//!
//! In a temporary directory it builds a stand-in repository (a git clone with a `package.json` and some files) and
//! launches `size` of the built binary. One case has no bun, so it checks that a machine without the tool passes with one
//! line saying nothing was measured. The other runs the bundled checker with the real bun and the typescript in
//! tests/node_modules of the harness clone (it does not go out to the network, and does not run on a machine that lacks
//! either). How the checker counts is checked by the bun tests in tests/code/.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::bun::{link_bun, real_bun_and_typescript};
use common::subcommand::{expect_exit, run_subcommand};
use common::{Scratch, git, run_isolated, write};

/// A stand-in repository with `files`, all added to the index.
fn clone(scratch: &Scratch, files: &[(&str, String)]) -> PathBuf {
    let root = scratch.path.join("repo");
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q", "-b", "main", "."]);
    for (rel, body) in files {
        write(&root, rel, body);
        git(&root, &["add", "--", rel]);
    }
    root
}

/// A stand-in repository of the language: a `package.json` at the root (what the language guard of Node looks for in `auto`)
/// and `files`.
fn repo(scratch: &Scratch, files: &[(&str, String)]) -> PathBuf {
    let mut all = vec![("package.json", "{}\n".to_string())];
    all.extend(files.iter().map(|(rel, body)| (*rel, body.clone())));
    clone(scratch, &all)
}

/// A source of `lines` statements.
fn statements(lines: usize) -> String {
    "const a = 1;\n".repeat(lines)
}

/// A function named `name` with `body` statements and `arguments` parameters.
fn function(name: &str, body: usize, arguments: usize) -> String {
    let params: Vec<String> = (0..arguments).map(|i| format!("p{i}: number")).collect();
    format!(
        "export function {name}({}) {{\n{}}}\n",
        params.join(", "),
        statements(body)
    )
}

fn run_with_bun(scratch: &Scratch, root: &Path, bun: &Path) -> Output {
    let bin = scratch.path.join("bin");
    link_bun(&bin, bun);
    let home = scratch.path.join("home");
    fs::create_dir_all(&home).unwrap();
    let env = [
        ("HOME", home.display().to_string()),
        ("PATH", format!("{}:/usr/bin:/bin", bin.display())),
    ];
    run_isolated(root, &["size"], &env)
}

#[test]
fn a_machine_without_bun_passes_with_one_line() {
    // Passing example: a 400-line file and no bun: one line saying nothing was measured, exit 0. Failing example (of the
    // same clone): the line is not a failure, so no file is reported as over the limit, and without the marker (package.json) the
    // language is not even mentioned.
    let scratch = Scratch::new("size-ts-no-bun");
    let root = repo(&scratch, &[("src/big.ts", statements(400))]);
    let done = run_subcommand(&root, "size", &[]);
    let out = expect_exit(&done, 0);
    assert!(out.contains("— typescript: 測っていない"), "{out}");
    assert!(!out.contains("src/big.ts"), "{out}");
    git(&root, &["rm", "-q", "-f", "--", "package.json"]);
    assert_eq!(expect_exit(&run_subcommand(&root, "size", &[]), 0), "");
}

#[test]
fn the_language_guard_of_node_decides_whether_typescript_is_measured() {
    // Each case is a clone with a 400-line `.ts` file and no bun, so a language that is measured shows as the one line saying
    // nothing was measured, and one that is not shows as nothing at all. Failing examples (measured): `enabled = true` with no
    // package.json (and no tsconfig.json), and `auto` with a package.json at the root and no tsconfig.json. Passing examples
    // (not measured): `enabled = false` with both files, and `auto` with a package.json only under tests/.
    let note = "— typescript: 測っていない";
    let cases: [(&str, &str, &[&str], bool); 6] = [
        (
            "off",
            "[node]\nenabled = false\n",
            &["package.json", "tsconfig.json"],
            false,
        ),
        ("forced", "[node]\nenabled = true\n", &[], true),
        ("auto-root", "", &["package.json"], true),
        ("auto-tests-only", "", &["tests/package.json", "tsconfig.json"], false),
        ("auto-neither", "", &["tsconfig.json"], false),
        ("auto-both", "", &["package.json", "tsconfig.json"], true),
    ];
    for (label, config, markers, measured) in cases {
        let scratch = Scratch::new(&format!("size-ts-guard-{label}"));
        let mut files: Vec<(&str, String)> = markers.iter().map(|rel| (*rel, "{}\n".to_string())).collect();
        files.push((".config/agent-harness.toml", config.to_string()));
        files.push(("src/big.ts", statements(400)));
        let root = clone(&scratch, &files);
        let out = expect_exit(&run_subcommand(&root, "size", &[]), 0);
        assert_eq!(out.contains(note), measured, "{label}: {out}");
    }
}

#[test]
fn the_bundled_checker_measures_files_functions_and_arguments() {
    let Some((bun, typescript)) = real_bun_and_typescript() else {
        return;
    };
    // Failing example: a file of 301 lines, a function of 101 lines and a function of 8 parameters. Passing example: the
    // files of 300 lines and of 100 lines and 7 parameters next to them, and a test file of 400 lines.
    let scratch = Scratch::new("size-ts-real");
    let root = repo(
        &scratch,
        &[
            ("src/big.ts", statements(301)),
            ("src/edge.ts", statements(300)),
            (
                "src/fns.ts",
                format!("{}{}", function("tooLong", 101, 1), function("manyArgs", 1, 8)),
            ),
            (
                "src/edge_fns.ts",
                format!("{}{}", function("longest", 100, 1), function("widest", 1, 7)),
            ),
            ("src/big.test.ts", statements(400)),
        ],
    );
    fs::create_dir_all(root.join("node_modules")).unwrap();
    std::os::unix::fs::symlink(&typescript, root.join("node_modules/typescript")).unwrap();
    let done = run_with_bun(&scratch, &root, &bun);
    let out = expect_exit(&done, 1);
    assert!(out.contains("src/big.ts  301 行（限度 300）"), "{out}");
    assert!(out.contains("src/fns.ts:1  tooLong  101 行（限度 100）"), "{out}");
    assert!(out.contains("manyArgs  引数 8（限度 7）"), "{out}");
    for passing in ["src/edge.ts", "src/edge_fns.ts", "big.test.ts"] {
        assert!(!out.contains(passing), "{passing}: {out}");
    }
    write(&root, "src/big.ts", &statements(300));
    write(
        &root,
        "src/fns.ts",
        &format!("{}{}", function("tooLong", 100, 1), function("manyArgs", 1, 7)),
    );
    git(&root, &["add", "--", "src"]);
    let fixed = run_with_bun(&scratch, &root, &bun);
    let out = expect_exit(&fixed, 0);
    assert!(out.contains("限度を超えるファイル 0 件"), "{out}");
}
