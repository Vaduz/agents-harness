//! Checkers written in TypeScript and launched with bun (exports, cycles, mocks, deps. → docs/architecture.md#typescript-のチェッカー
//! and → docs/decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する).
//!
//! The checkers stay as TS and are launched with bun. The bundled .ts files (code/, deps/, _lib/) are written out to a per-binary-version cache location
//! (`$XDG_CACHE_HOME`, or agents-harness/<version>/ under `~/.cache` if unset), and `bun <written entry point> <args>` is exec'd
//! (cwd, standard input/output and exit code are passed through as is). Only files whose content differs are rewritten (a development build
//! changes content even at the same version). Writing goes through a temporary file and rename, so files are not corrupted when launched in parallel. Launching builds with the same version but
//! different content in parallel (only development builds in the harness repository) can mix them as a set. In a derived repository this does not happen,
//! because the version is pinned.
//!
//! bun is looked up first at the declared version (mise) and put on PATH (`languages::tools::resolve`). If missing, it prints how to install it and exits with 127.
//!
//! A check registered in `[node.commands]` is run instead of the bundled checker: `/bin/sh -c "<command> \"$@\"" ` with the arguments given to the subcommand
//! (the same registration is what doctor runs; → docs/decisions/languages.md#派生リポジトリの-node-の検査はコマンドを登録して回し同梱の検査器はフラグで調整する). While the registered command runs,
//! `REGISTERED_ENV` names the check, so that a registered command that calls `harness <name>` again reaches the bundled checker instead of itself.
//!
//! There are 2 points to note.
//!
//! - bun looks up the packages of an import from the file's location, so a checker launched from a location outside the clone cannot resolve the clone's node_modules typescript
//!   (measured with bun 1.4.2). The clone root's node_modules is prepended to `NODE_PATH` and passed.
//! - When it cannot resolve, bun by default installs the latest from the registry into its own cache (the user's bun cache) and uses it. The latest 7.x of typescript
//!   lacks the JS API the checkers use, so the checker fails with a TypeError and no install instructions are shown (→ docs/decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る). bun is
//!   launched with `--no-install`, and a checker that imports typescript looks up typescript and checks its version before launching, in the same order as bun. If missing,
//!   it prints install instructions and exits with 127 (the same as when bun is missing); if it is not 5.x or 6.x, it prints the location and version it resolved and exits with 1.

use std::fs;
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::args::wants_help;
use crate::{config, data, languages, msg, private_dir};

pub mod capture;
pub mod flags;
mod help;
pub mod registered;

use registered::registered_for;
pub use registered::registered_shell;

/// The bundled locations to write out (relative to src/agents_harness/). Includes the entry points and every .ts the entry points import.
const PLACES: &[&str] = &["code/", "deps/", "_lib/"];

/// Checkers (destinations) that import typescript at the end of following relative imports from the entry point. A unit test compares against the imports.
const NEEDS_TYPESCRIPT: [&str; 4] = [
    "code/check-exports.ts",
    "code/check-cycles.ts",
    "code/check-mocks.ts",
    "code/check-size.ts",
];

/// The typescript version (leading number) the checkers run on. The package entry of 7.x lacks the JS API the checkers use (such as createSourceFile)
/// (5.9.3 and 6.0.3 work, and 7.0.2 failed with a TypeError → docs/decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る).
const TYPESCRIPT_MAJORS: [u64; 2] = [5, 6];

/// The location to write out to (per version). Under `XDG_CACHE_HOME` (when an absolute path) or `HOME/.cache`. None if neither exists.
pub fn cache_dir() -> Option<PathBuf> {
    Some(cache_home()?.join("agents-harness").join(env!("CARGO_PKG_VERSION")))
}

/// The user's cache directory: `XDG_CACHE_HOME` (when an absolute path) or `HOME/.cache`. None if neither exists.
pub fn cache_home() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(".cache"))
        })
}

/// The bundled .ts files to write out (paths relative to src/agents_harness/, and content).
fn bundled_sources() -> Vec<(String, &'static [u8])> {
    data::files()
        .into_iter()
        .filter(|(rel, _)| rel.ends_with(".ts") && PLACES.iter().any(|place| rel.starts_with(place)))
        .collect()
}

/// Writes the bundled .ts files into `dir`. Files with the same content are left untouched.
pub fn write_out(dir: &Path) -> io::Result<()> {
    for (rel, body) in bundled_sources() {
        let path = dir.join(&rel);
        if fs::read(&path).is_ok_and(|have| have == body) {
            continue;
        }
        let parent = path.parent().unwrap_or(dir);
        fs::create_dir_all(parent)?;
        let name = path
            .file_name()
            .map_or_default(|name| name.to_string_lossy().to_string());
        let temp = parent.join(format!(".{name}.{}.tmp", private_dir::writer_mark()));
        fs::write(&temp, body)?;
        fs::rename(&temp, &path)?;
    }
    Ok(())
}

/// The description of a checker shown by `<subcommand> --help` (`help`). A notice to that effect if it has none.
pub fn describe(name: &str) -> String {
    help::description(name).unwrap_or_else(|| {
        msg!(
            "node_checks.no_description",
            "{name} のチェッカーの説明が無い",
            name = name
        )
    })
}

/// The value of `NODE_PATH`. Puts the clone root's node_modules first and keeps the original value after it.
fn node_path(root: &Path) -> std::ffi::OsString {
    let mut parts = vec![root.join("node_modules")];
    if let Some(given) = std::env::var_os("NODE_PATH") {
        parts.extend(std::env::split_paths(&given));
    }
    std::env::join_paths(parts).unwrap_or_default()
}

/// The package.json that bun resolves `package` to from `entry`. Searches the node_modules of the entry point's ancestors, then each element of `node_path`, in that order
/// (the same order as measured with bun 1.4.2). None if found nowhere.
fn find_package(entry: &Path, node_path: &std::ffi::OsStr, package: &str) -> Option<PathBuf> {
    let near = entry.ancestors().skip(1).map(|dir| dir.join("node_modules"));
    near.chain(std::env::split_paths(node_path))
        .map(|dir| dir.join(package).join("package.json"))
        .find(|file| file.is_file())
}

/// The `version` of package.json. None if it cannot be read.
fn package_version(file: &Path) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    json.get("version")?.as_str().map(str::to_string)
}

/// Whether bun can resolve the typescript the checkers run on. If not, the message to print and the exit code (127 if missing, 1 if the version does not match).
fn check_typescript(name: &str, entry: &Path, root: &Path, node_path: &std::ffi::OsStr) -> Result<(), Refusal> {
    let Some(file) = find_package(entry, node_path, "typescript") else {
        return Err((
            msg!(
                "node_checks.no_typescript",
                "{name} には typescript の 5 系か 6 系が必要（{dir} に無い。package.json の devDependencies に typescript を追加してインストールする）",
                name = name,
                dir = root.join("node_modules").display()
            ),
            127,
        ));
    };
    let version = package_version(&file);
    let major = version
        .as_deref()
        .and_then(|version| version.split('.').next())
        .and_then(|major| major.parse::<u64>().ok());
    if major.is_some_and(|major| TYPESCRIPT_MAJORS.contains(&major)) {
        return Ok(());
    }
    Err((
        msg!(
            "node_checks.typescript_version",
            "{name} は typescript の 5 系か 6 系で動く。見つかったのは {version}（{file}）。7 系には、チェッカーが使う JS の API（createSourceFile など）が無い。package.json の devDependencies の typescript を 5 系か 6 系にして、インストールし直す",
            name = name,
            version = version.as_deref().unwrap_or("?"),
            file = file.display()
        ),
        1,
    ))
}

/// Why bun cannot resolve the typescript that the bundled checker `target` runs on: the message and the exit code of the refusal
/// that a launch would give (127 if missing, 1 if the version does not match). `None` if it can. For doctor, which looks at what
/// the checker needs without starting it.
pub fn typescript_problem(name: &str, target: &str, root: &Path) -> Option<Refusal> {
    let dir = cache_dir().unwrap_or_else(|| root.to_path_buf());
    check_typescript(name, &dir.join(target), root, &node_path(root)).err()
}

/// What stops a launch: the message to print on standard error and the exit code.
type Refusal = (String, i32);

/// The body of the bundled checker `target`. If it is absent, the package is broken, so the message and exit code 1.
fn checker_body(name: &str, target: &str) -> Result<&'static str, Refusal> {
    data::text(target).ok_or_else(|| {
        (
            msg!(
                "node_checks.no_target",
                "{name} のチェッカーのファイルが無い: {target}（ハーネスの package が壊れている）",
                name = name,
                target = target
            ),
            1,
        )
    })
}

/// What `<subcommand> --help` prints: the name, the one-line description `text`, and the description of the checker.
fn help_text(name: &str, text: &str) -> String {
    format!("{name} — {text}\n\n{}", describe(name))
}

/// The bun to launch. If it is missing, how to install it and exit code 127.
fn find_bun(name: &str, root: &Path) -> Result<String, Refusal> {
    let (bun, _source) = languages::tools::resolve(root, "bun");
    if bun.is_empty() {
        return Err((
            msg!(
                "node_checks.no_bun",
                "{name} には bun が必要（インストールする: {install}）",
                name = name,
                install = languages::tools::install_hint(&["bun".to_string()])
            ),
            127,
        ));
    }
    Ok(bun)
}

/// The location to write the checkers out to. If neither `XDG_CACHE_HOME` nor `HOME` gives one, the message and exit code 1.
fn cache_dir_or_refuse(name: &str) -> Result<PathBuf, Refusal> {
    cache_dir().ok_or_else(|| {
        (
            msg!(
                "node_checks.no_cache_dir",
                "{name} のチェッカーを書き出すディレクトリが分からない（XDG_CACHE_HOME も HOME も無い）",
                name = name
            ),
            1,
        )
    })
}

/// Checks typescript before launching, only for a checker that imports it (`NEEDS_TYPESCRIPT`). Others pass without looking.
fn gate_typescript(
    name: &str,
    target: &str,
    dir: &Path,
    root: &Path,
    node_path: &std::ffi::OsStr,
) -> Result<(), Refusal> {
    if NEEDS_TYPESCRIPT.contains(&target) {
        check_typescript(name, &dir.join(target), root, node_path)?;
    }
    Ok(())
}

/// Writes the bundled checkers into `dir`. If it fails, the message and exit code 1.
fn write_checkers(name: &str, dir: &Path) -> Result<(), Refusal> {
    write_out(dir).map_err(|err| {
        (
            msg!(
                "node_checks.cannot_write",
                "{name} のチェッカーを書き出せない（{dir}）: {err}",
                name = name,
                dir = dir.display(),
                err = err
            ),
            1,
        )
    })
}

/// Replaces this process with `bun --no-install <written checker> <rest>`. Returns only when exec fails, as the message and exit code 1.
///
/// The checker cannot read the executable's translations, so pass the decided display language (as determined including settings) (the reader is
/// src/agents_harness/_lib/lang.ts). `--no-install` keeps bun from installing a package it cannot resolve from the registry into the user's bun cache.
fn exec_bun(name: &str, bun: &str, entry: &Path, rest: &[String], node_path: &std::ffi::OsStr) -> Refusal {
    let err = Command::new(bun)
        .arg("--no-install")
        .arg(entry)
        .args(rest)
        .env("NODE_PATH", node_path)
        .env(crate::i18n::language::ENV, crate::i18n::language::current().code())
        .exec();
    spawn_refusal(name, bun, &err)
}

/// The refusal for a bun that cannot be started.
fn spawn_refusal(name: &str, bun: &str, err: &io::Error) -> Refusal {
    (
        msg!(
            "node_checks.spawn",
            "{name}: bun を起動できない（{bun}）: {err}",
            name = name,
            bun = bun,
            err = err
        ),
        1,
    )
}

/// Replaces this process with the registered command of `name`, with the arguments given to the subcommand as the positional parameters (`"$@"`). Returns only when exec fails, as the message and exit code 1.
fn exec_registered(name: &str, command: &str, root: &Path, rest: &[String]) -> Refusal {
    let err = registered_shell(name, command, root, rest)
        .env(crate::i18n::language::ENV, crate::i18n::language::current().code())
        .exec();
    (
        msg!(
            "node_checks.spawn_registered",
            "{name}: 登録したコマンドを起動できない（{command}）: {err}",
            name = name,
            command = command,
            err = err
        ),
        1,
    )
}

/// The steps of a launch, in order. `Ok` is the exit code of a launch that ends without exec (`--help`); `Err` is the step that stopped it.
///
/// The order matters: the bundled target is confirmed and `--help` answered first, so they work without bun or a cache location; bun and
/// the cache location are settled before anything is written; typescript is checked before writing, so a refused launch leaves the cache
/// untouched; exec comes last because it does not return.
fn launch(name: &str, target: &str, text: &str, rest: &[String]) -> Result<i32, Refusal> {
    checker_body(name, target)?;
    if wants_help(rest) {
        let mut help = help_text(name, text);
        if let Some(command) = registered_for(name) {
            help.push_str("\n\n");
            help.push_str(&msg!(
                "node_checks.registered",
                "[node.commands] に登録されたコマンドを実行する: {command}",
                command = command
            ));
        }
        println!("{help}");
        return Ok(0);
    }
    let root = config::repo_root::root();
    if let Some(command) = registered_for(name) {
        return Err(exec_registered(name, &command, root, rest));
    }
    if let Some(code) = flags::refuse(name, rest) {
        return Ok(code);
    }
    let bun = find_bun(name, root)?;
    let dir = cache_dir_or_refuse(name)?;
    let node_path = node_path(root);
    gate_typescript(name, target, &dir, root, &node_path)?;
    write_checkers(name, &dir)?;
    Err(exec_bun(name, &bun, &dir.join(target), rest, &node_path))
}

/// Launches the bun-destination subcommand (`name`, the destination `target`, and the one-line description `text`). Returns only when exec fails.
///
/// The steps are in `launch`; this prints what stopped a launch on standard error and returns its exit code.
pub fn run(name: &str, target: &str, text: &str, rest: &[String]) -> i32 {
    match launch(name, target, text, rest) {
        Ok(code) => code,
        Err((message, code)) => {
            eprintln!("{message}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::Regex;

    /// What is reached by following relative imports (`from './x'`, `from '../_lib/y'`) from `entry`. A pair of those bundled and those not.
    fn walk(entry: &str) -> (Vec<String>, Vec<String>) {
        // Looks only at import and export at the start of a line (including the closing-brace line of a multi-line import). Examples inside annotations are not counted.
        let import =
            Regex::new(r#"(?m)^\s*(?:import|export|\})[^'"\n]*\bfrom\s+['"](\.{1,2}/[^'"]+)['"]"#).expect("regex");
        let mut seen = std::collections::BTreeSet::new();
        let mut bundled = Vec::new();
        let mut missing = Vec::new();
        let mut queue = vec![entry.to_string()];
        while let Some(rel) = queue.pop() {
            if !seen.insert(rel.clone()) {
                continue;
            }
            let Some(text) = data::text(&rel) else {
                missing.push(rel);
                continue;
            };
            bundled.push(rel.clone());
            let base = Path::new(&rel).parent().unwrap_or(Path::new(""));
            for found in import.captures_iter(text) {
                let joined = normalize(&base.join(&found[1]));
                let file = if joined.ends_with(".ts") {
                    joined
                } else {
                    format!("{joined}.ts")
                };
                queue.push(file);
            }
        }
        bundled.sort();
        missing.sort();
        (bundled, missing)
    }

    /// Of what is reached by following relative imports from `entry`, those that are not bundled.
    pub fn missing_imports(entry: &str) -> Vec<String> {
        walk(entry).1
    }

    /// Whether any of what is reached by following relative imports from `entry` imports typescript as a value (`import type` disappears at run time, so it is
    /// not counted).
    fn imports_typescript(entry: &str) -> bool {
        let import = Regex::new(r#"(?m)^\s*import\s+(type\s)?[^'"\n]*\bfrom\s+['"]typescript['"]"#).expect("regex");
        walk(entry).0.iter().any(|rel| {
            import
                .captures_iter(data::text(rel).unwrap_or(""))
                .any(|found| found.get(1).is_none())
        })
    }

    /// Turns the form `a/./b/../c` into `a/c` (bundled paths are relative to src/agents_harness/, and a `..` that goes outside is kept).
    fn normalize(path: &Path) -> String {
        let mut parts: Vec<String> = Vec::new();
        for part in path.components() {
            match part {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    if parts.last().is_some_and(|last| last != "..") {
                        parts.pop();
                    } else {
                        parts.push("..".to_string());
                    }
                }
                other => parts.push(other.as_os_str().to_string_lossy().to_string()),
            }
        }
        parts.join("/")
    }

    /// The entry points that the subcommands of the table launch (the bun rows of `cli::COMMANDS`).
    const ENTRIES: [&str; 4] = [
        "code/check-exports.ts",
        "code/check-cycles.ts",
        "code/check-mocks.ts",
        "deps/check-deps.ts",
    ];

    /// The entry points that a subcommand with its own core launches (size), so they have no row of their own in the table.
    const CORE_ENTRIES: [&str; 1] = ["code/check-size.ts"];

    /// Every bundled entry point.
    fn all_entries() -> Vec<&'static str> {
        ENTRIES.iter().chain(CORE_ENTRIES.iter()).copied().collect()
    }

    #[test]
    fn every_relative_import_of_the_entries_is_bundled() {
        // Example that passes: everything reached by following relative imports from the 5 entry points is bundled (including _lib; → docs/decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する).
        for entry in all_entries() {
            assert_eq!(missing_imports(entry), Vec::<String>::new(), "{entry}");
        }
        // Example that fails: an entry point that is not bundled, and a form with no reachable destination, show up as gaps.
        assert_eq!(missing_imports("code/no-such.ts"), vec!["code/no-such.ts".to_string()]);
    }

    #[test]
    fn needs_typescript_matches_the_imports() {
        // A checker that requires typescript (one that checks the version before launching) imports typescript as a value in what it reaches. deps does not
        // import it, so it is launched even if the clone has no typescript.
        for entry in all_entries() {
            assert_eq!(imports_typescript(entry), NEEDS_TYPESCRIPT.contains(&entry), "{entry}");
        }
        assert!(NEEDS_TYPESCRIPT.iter().all(|target| all_entries().contains(target)));
    }

    #[test]
    fn a_bun_that_cannot_start_is_refused_with_code_1() {
        // Passing example: the refusal names the checker and the bun. Failing example: it is code 1, not 127 (127 is the
        // missing tool, which passes).
        let err = io::Error::from(io::ErrorKind::NotFound);
        let (message, code) = spawn_refusal("size", "/x/bun", &err);
        assert_eq!(code, 1);
        assert!(message.contains("size") && message.contains("/x/bun"), "{message}");
    }

    #[test]
    fn imports_are_normalized() {
        assert_eq!(normalize(Path::new("code/../_lib/options")), "_lib/options");
        assert_eq!(normalize(Path::new("code/./exportGraph/scan")), "code/exportGraph/scan");
        assert_eq!(normalize(Path::new("../x")), "../x");
    }

    #[test]
    fn every_checker_has_a_description_in_both_languages() {
        use crate::i18n::Lang;
        use crate::i18n::messages::render_in;
        // The bun rows of the subcommand table and the list of entry points here are the same (translation keys are built from the subcommand names).
        let bun: Vec<(&str, &str)> = crate::cli::COMMANDS
            .iter()
            .filter_map(|command| match command.kind {
                crate::cli::Kind::Bun(target) => Some((command.name, target)),
                _ => None,
            })
            .collect();
        assert_eq!(bun.iter().map(|(_, target)| *target).collect::<Vec<_>>(), ENTRIES);
        // Passing example: every checker has a `--help` description and an English translation of it (translation staleness is checked by the i18n self-check).
        let probe = "\u{0}";
        for (name, _) in &bun {
            assert!(help::description(name).is_some(), "{name}");
            assert_ne!(
                render_in(Lang::En, &format!("{name}.help"), probe, &[]),
                probe,
                "{name}"
            );
        }
        // Failing example: a checker without its help text is said to have none, and has no translation.
        assert_eq!(help::description("no-such"), None);
        assert!(describe("no-such").contains("no-such"));
        assert_eq!(render_in(Lang::En, "no-such.help", probe, &[]), probe);
    }

    #[test]
    fn help_text_joins_the_name_the_line_and_the_description() {
        let text = help_text("deps", "一行説明");
        assert!(text.starts_with("deps — 一行説明\n\n"), "{text}");
        assert!(text.ends_with(&describe("deps")), "{text}");
    }

    #[test]
    fn checker_body_refuses_a_target_that_is_not_bundled() {
        assert!(checker_body("exports", ENTRIES[0]).is_ok());
        let (message, code) = checker_body("no-such", "code/no-such.ts").unwrap_err();
        assert_eq!(code, 1);
        assert!(message.contains("code/no-such.ts"), "{message}");
    }

    #[test]
    fn gate_typescript_checks_only_the_checkers_that_need_it() {
        let tmp = crate::tempdir::TempDir::new("node-checks-gate-").expect("tmp");
        let dir = tmp.path.join("cache");
        let root = tmp.path.join("clone");
        // Only the clone's node_modules: the NODE_PATH of the machine may hold a typescript.
        let node_path = std::env::join_paths([root.join("node_modules")]).expect("node_path");
        let gate = |target: &str| gate_typescript("x", target, &dir, &root, &node_path);
        // Example that passes: deps does not import typescript, so it is launched even if the clone has none.
        assert_eq!(gate("deps/check-deps.ts"), Ok(()));
        // Examples that fail: a checker that needs typescript stops with 127 if missing and 1 if the version is 7.x, and passes with 5.x and 6.x.
        assert_eq!(gate("code/check-exports.ts").unwrap_err().1, 127);
        let package = root.join("node_modules/typescript");
        fs::create_dir_all(&package).expect("mkdir");
        for (version, passes) in [("7.0.2", false), ("5.9.3", true), ("6.0.3", true)] {
            fs::write(package.join("package.json"), format!("{{\"version\": \"{version}\"}}")).expect("write");
            match gate("code/check-cycles.ts") {
                Ok(()) => assert!(passes, "{version}"),
                Err((_, code)) => assert!(!passes && code == 1, "{version}"),
            }
        }
    }

    #[test]
    fn write_checkers_reports_a_place_it_cannot_write() {
        let tmp = crate::tempdir::TempDir::new("node-checks-write-").expect("tmp");
        // Example that passes: a new place gets every bundled checker.
        let dir = tmp.path.join("cache");
        assert_eq!(write_checkers("x", &dir), Ok(()));
        assert!(dir.join(ENTRIES[0]).is_file());
        // Example that fails: a place that is a file stops with the place in the message and exit code 1.
        let file = tmp.path.join("file");
        fs::write(&file, "").expect("write");
        let (message, code) = write_checkers("x", &file).unwrap_err();
        assert_eq!(code, 1);
        assert!(message.contains(&file.display().to_string()), "{message}");
    }
}
