//! The test of the direction of the layers: in every module that has them, `core` reads neither `io` nor `cli` (of its own module or of any other), none of the crate-root modules that read the machine (`MACHINE_ROOTS`: its processes, environment, tmux, clock and time zone; the pure calendar is `crate::iso`), and nothing outside the process, and `io` does not read `cli`.
//! `io` reading the `io` of another module is allowed: a module may build on what another module does with the machine. The rule is in docs/decisions/architecture.md#module-の層の向きは全-module-の単体テストが見る.
//!
//! The modules are found from the directories of `src/` (every directory with a `core` or `io` directory), so a module added later is checked without a list of names. A file is read as code: strings and comments are skipped by `crate::rustlex`, and what follows the first test module whose body is in the same file (as `crate::rusttests` reads it) is not read. A `#[cfg(test)] mod name;` only declares a file, so what follows it is read.

use std::fs;
use std::path::{Path, PathBuf};

use crate::rustlex::{Lexeme, lexeme_at};
use crate::rusttests::test_mods;

/// The crate-root modules that read the machine (the processes, the environment of this process, tmux, the clock and the time zone), which `core` may not read: it takes what they answer as arguments (→ docs/decisions/architecture.md#エージェントのプロセスと-tmux-の部品は-crate-直下に置く).
const MACHINE_ROOTS: [&str; 15] = [
    "agent_process",
    "ci",
    "clock",
    "clone_place",
    "clone_prepare",
    "launch_flags",
    "launch_layout",
    "launch_line",
    "named_paths",
    "own_agent",
    "pane_caller",
    "repo_log",
    "tmux_server",
    "unsaved_work",
    "worker_panes",
];

/// What `core` may not touch outside the process (the layers are checked apart from these words).
const CORE_FORBIDDEN: [&str; 11] = [
    "std::fs",
    "std::net",
    "std::process",
    "std::thread",
    "std::env",
    "std::io",
    "SystemTime",
    "Instant",
    "libc::",
    "ureq::",
    "rustls::",
];

/// `code` as it is written, with the strings and the comments blanked (a newline is kept), up to the first test module whose body is in the same file: only the code before the unit tests, where a test may reach across layers.
fn code_of(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::new();
    let mut pos = 0;
    while pos < chars.len() {
        let mut lines = 0;
        if let Some(lexeme) = lexeme_at(&chars, pos, &mut lines) {
            let end = lexeme.end().max(pos + 1);
            let is_char = matches!(lexeme, Lexeme::Char { .. });
            for &ch in &chars[pos..end] {
                // A lifetime's `'` and a character literal become one space; nothing in them is a path.
                out.push(if ch == '\n' && !is_char { '\n' } else { ' ' });
            }
            pos = end;
        } else {
            out.push(chars[pos]);
            pos += 1;
        }
    }
    // The code ends at the first test module whose body is in the same file, as for the other readers (`crate::rusttests`):
    // a `#[cfg(test)] mod name;` only declares a file, and what follows it is code.
    match test_mods(&out).into_iter().find(|(_, _, out_of_line)| !out_of_line) {
        Some((index, _, _)) => out.split('\n').take(index).collect::<Vec<_>>().join("\n"),
        None => out,
    }
}

/// The paths in the code that start with `prefix` (`crate::` or `super::super::`), each as its segments after the prefix. A brace group (`use crate::{message::io::dirs, tasks::core}`, `crate::message::{io::dirs}`) gives one path per leaf.
fn paths_after(code: &str, prefix: &str) -> Vec<Vec<String>> {
    let chars: Vec<char> = code.chars().collect();
    let key: Vec<char> = prefix.chars().collect();
    let mut found = Vec::new();
    let mut pos = 0;
    while pos + key.len() <= chars.len() {
        let here = chars[pos..pos + key.len()] == key[..];
        let after_ident = pos > 0 && (chars[pos - 1].is_alphanumeric() || chars[pos - 1] == '_');
        if here && !after_ident {
            let mut at = pos + key.len();
            tree(&chars, &mut at, &mut Vec::new(), &mut found);
            pos = at.max(pos + 1);
        } else {
            pos += 1;
        }
    }
    found
}

/// Reads one path tree at `at` (`a::b::c`, or `a::{b::c, d}`): pushes each leaf path into `found`, and leaves `at` after the tree.
fn tree(chars: &[char], at: &mut usize, path: &mut Vec<String>, found: &mut Vec<Vec<String>>) {
    let blanks = |at: &mut usize| {
        while chars.get(*at).is_some_and(|ch| ch.is_whitespace()) {
            *at += 1;
        }
    };
    let pushed = path.len();
    loop {
        blanks(at);
        match chars.get(*at) {
            Some('{') => {
                *at += 1;
                loop {
                    tree(chars, at, &mut path.clone(), found);
                    blanks(at);
                    match chars.get(*at) {
                        Some(',') => *at += 1,
                        Some('}') => {
                            *at += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                break;
            }
            Some(ch) if ch.is_alphanumeric() || *ch == '_' || *ch == '*' => {
                let start = *at;
                while chars
                    .get(*at)
                    .is_some_and(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '*')
                {
                    *at += 1;
                }
                path.push(chars[start..*at].iter().collect());
                if chars.get(*at) == Some(&':') && chars.get(*at + 1) == Some(&':') {
                    *at += 2;
                    continue;
                }
                found.push(path.clone());
                break;
            }
            _ => {
                if path.len() > pushed {
                    found.push(path.clone());
                }
                break;
            }
        }
    }
}

/// The layers of the other kind that `code` reaches, among `layers`: the second segment of a `crate::<module>::<layer>` path, or the first of a `super::super::<layer>` path. The names are whole segments: `client` or `cli_args` is not `cli`.
fn layers_reached(code: &str, layers: &[&str]) -> Vec<String> {
    let mut reached = Vec::new();
    for path in paths_after(code, "crate::") {
        if let Some(layer) = path.get(1).filter(|segment| layers.contains(&segment.as_str())) {
            reached.push(format!("crate::{}::{layer}", path[0]));
        }
    }
    for path in paths_after(code, "super::super::") {
        if let Some(layer) = path.first().filter(|segment| layers.contains(&segment.as_str())) {
            reached.push(format!("super::super::{layer}"));
        }
    }
    reached
}

/// The root files that are held to the rule of `core` though they have no `core` directory: the pure parts that `core` may read (`git_status`, `iso`, `jsonl`, `markdown`, `pane_listing`, `period` and `worker_clone` read nothing of the machine; `crate::clock` does).
const PURE_ROOT_FILES: [&str; 7] = [
    "git_status.rs",
    "iso.rs",
    "jsonl.rs",
    "markdown.rs",
    "pane_listing.rs",
    "period.rs",
    "worker_clone.rs",
];

/// What in `code` breaks the rule of `core`: a read of `io` or `cli`, a read of one of the `MACHINE_ROOTS` (also `crate::clock`), or one of the words that touch the outside of the process.
fn core_breaks(code: &str) -> Vec<String> {
    let mut breaks = layers_reached(code, &["io", "cli"]);
    breaks.extend(paths_after(code, "crate::").iter().filter_map(|path| {
        path.first()
            .filter(|segment| MACHINE_ROOTS.contains(&segment.as_str()))
            .map(|segment| format!("crate::{segment}"))
    }));
    breaks.extend(
        CORE_FORBIDDEN
            .iter()
            .filter(|word| code.contains(*word))
            .map(|word| (*word).to_string()),
    );
    breaks
}

/// What in `code` breaks the rule of `io`: a read of `cli`.
fn io_breaks(code: &str) -> Vec<String> {
    layers_reached(code, &["cli"])
}

/// The `.rs` files under `dir`, each as its path and its code (see `code_of`).
fn sources(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let text = fs::read_to_string(&path).unwrap();
                found.push((path, code_of(&text)));
            }
        }
    }
    found
}

/// The `<layer>` directories of every module of `src/`.
fn layer_dirs(layer: &str) -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dirs: Vec<PathBuf> = fs::read_dir(src)
        .unwrap()
        .flatten()
        .map(|entry| entry.path().join(layer))
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rule_of_core_finds_a_violation_and_passes_clean_code() {
        // Failing examples: `core` reaches `io` or `cli` of its own module or of another (also in a brace group and by `super::super`), touches the disk, or reads the clock.
        for (code, want) in [
            ("use crate::watch::io::terminal;", vec!["crate::watch::io"]),
            ("use crate::message::io::dirs::Dirs;", vec!["crate::message::io"]),
            (
                "let n = crate::watch::cli::event_recorder::X;",
                vec!["crate::watch::cli"],
            ),
            (
                "use crate::{message::io::dirs, tasks::core::x};",
                vec!["crate::message::io"],
            ),
            ("use crate::message::{core::a, io::dirs};", vec!["crate::message::io"]),
            ("use super::super::io::dirs;", vec!["super::super::io"]),
            ("use super::super::{cli::a};", vec!["super::super::cli"]),
            ("let t = std::fs::read(p);", vec!["std::fs"]),
            ("let now = SystemTime::now();", vec!["SystemTime"]),
            ("use rustls::crypto::CryptoProvider;", vec!["rustls::"]),
            ("use crate::tmux_server::current_role;", vec!["crate::tmux_server"]),
            (
                "let a = crate::agent_process::find_agent(1);",
                vec!["crate::agent_process"],
            ),
            (
                "use crate::{own_agent::env, pane_caller::shown};",
                vec!["crate::own_agent", "crate::pane_caller"],
            ),
            ("use crate::clock::now_ms;", vec!["crate::clock"]),
            ("use crate::launch_line::for_clone;", vec!["crate::launch_line"]),
            (
                "let f = crate::launch_flags::flags_for(a, b);",
                vec!["crate::launch_flags"],
            ),
            (
                "use crate::{clone_prepare::prepare, unsaved_work::clone_state};",
                vec!["crate::clone_prepare", "crate::unsaved_work"],
            ),
            ("let now = crate::clock::now_ms();", vec!["crate::clock"]),
            ("use crate::{clock::utc_offset_minutes, iso};", vec!["crate::clock"]),
        ] {
            assert_eq!(core_breaks(&code_of(code)), want, "{code}");
        }
        // Passing examples: pure code; `core` reading `core`; a name that only starts with a layer name; a layer name in a string, a comment or a doc comment.
        for code in [
            "use super::types::WatchEvent;",
            "use crate::watch::core::keys::Decoder;",
            "use crate::role::ORGANIZER; use crate::tmux_server_like::x; use crate::agent_processes::y;",
            "let s = \"crate::tmux_server::current_role\";",
            "// use crate::own_agent::env;\nlet x = 1;",
            "fn f() {}\n#[cfg(test)]\nmod tests { use crate::pane_caller::shown; }",
            "use crate::iso::{self, DAY_MS};",
            "let s = \"rustls::crypto\";",
            "use crate::period::Span; use crate::clock_like::x; use crate::clocks::y;",
            "use crate::launch::{CLAUDE, role_rel}; use crate::launch_lines::x; use crate::unsaved_works::y;",
            "let s = \"crate::launch_line::for_clone\";",
            "// use crate::unsaved_work::clone_state;\nlet x = 1;",
            "fn f() {}\n#[cfg(test)]\nmod tests { use crate::clone_prepare::prepare; use crate::launch_flags::Basis; }",
            "let s = \"crate::clock::now_ms\";",
            "// use crate::clock::now_ms;\nlet x = 1;",
            "fn f() {}\n#[cfg(test)]\nmod tests { use crate::clock::now_ms; }",
            "use crate::{message::core::ids, tasks::core::x};",
            "use crate::message::client::x; use crate::message::cli_args::y; use crate::message::io_like::z;",
            "let s = \"crate::watch::io::terminal\";",
            "// use crate::watch::io::terminal;\nlet x = 1;",
            "/// Calls `crate::watch::io::terminal`.\nfn f() {}",
            "/* crate::watch::cli::x */ fn f() {}",
            "let c = '\"'; let d = 1;",
            "fn f() {}\n#[cfg(test)]\nmod tests { use crate::watch::io::terminal; }",
        ] {
            assert!(core_breaks(&code_of(code)).is_empty(), "{code}");
        }
    }

    /// Failing example: the line that reaches `io` stands after `#[cfg(test)] mod name;` (a declaration of a file, which is not
    /// where the unit tests start) or after an item-level `#[cfg(test)]`. Passing example: the same line inside
    /// `#[cfg(test)] mod tests { … }`.
    #[test]
    fn what_follows_a_declared_test_file_is_read_and_what_is_in_a_test_module_is_not() {
        let line = "use crate::watch::io::terminal;";
        for (name, code) in [
            (
                "after a declaration of a file",
                format!("#[cfg(test)]\nmod fixtures;\n{line}\n"),
            ),
            (
                "after a declaration of a pub file",
                format!("#[cfg(test)]\npub mod fixtures;\n{line}\n"),
            ),
            (
                "after a cfg(test) on an item",
                format!("#[cfg(test)]\nuse super::types::Fixture;\n{line}\n"),
            ),
        ] {
            assert_eq!(core_breaks(&code_of(&code)), vec!["crate::watch::io"], "{name}");
        }
        for (name, code) in [
            (
                "inside a test module",
                format!("fn f() {{}}\n#[cfg(test)]\nmod tests {{\n    {line}\n}}\n"),
            ),
            (
                "inside a pub test module",
                format!("fn f() {{}}\n#[cfg(test)]\npub mod t {{\n    {line}\n}}\n"),
            ),
            (
                "a test module after a declaration of a file",
                format!("#[cfg(test)]\nmod fixtures;\n#[cfg(test)]\nmod tests {{\n    {line}\n}}\n"),
            ),
        ] {
            assert!(core_breaks(&code_of(&code)).is_empty(), "{name}");
        }
    }

    #[test]
    fn the_rule_of_io_finds_a_violation_and_passes_clean_code() {
        // Failing examples: `io` reaches `cli` of its own module or of another.
        for (code, want) in [
            ("use crate::message::cli::settings;", vec!["crate::message::cli"]),
            ("use crate::{watch::cli::x};", vec!["crate::watch::cli"]),
            ("use super::super::cli::args;", vec!["super::super::cli"]),
        ] {
            assert_eq!(io_breaks(&code_of(code)), want, "{code}");
        }
        // Passing examples: `io` reading `core`, or the `io` of another module (this is allowed), and what `core` may not do.
        for code in [
            "use crate::watch::core::keys::Decoder;",
            "use crate::message::io::dirs::Dirs;",
            "use super::super::core::x;",
            "let t = std::fs::read(p);",
        ] {
            assert!(io_breaks(&code_of(code)).is_empty(), "{code}");
        }
    }

    #[test]
    fn the_layers_are_found_from_the_directories() {
        // Every module with the layer is found by its directory: the ones that were checked first (`watch`) and the ones that were not.
        let names = |layer| -> Vec<String> {
            layer_dirs(layer)
                .iter()
                .map(|dir| {
                    dir.parent()
                        .unwrap()
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        for module in ["watch", "message", "schedule", "events"] {
            assert!(names("core").contains(&module.to_string()), "{module}");
        }
        assert!(names("io").contains(&"message".to_string()));
    }

    /// Failing examples: a pure root file that reads the machine's clock, a file, the environment or the `io` layer. Passing examples: the arithmetic and the reads of another pure root file that the two files really have.
    #[test]
    fn the_pure_root_files_read_nothing_of_the_machine() {
        for (code, want) in [
            ("let now = crate::clock::now_ms();", vec!["crate::clock"]),
            ("use crate::clock::utc_offset_minutes;", vec!["crate::clock"]),
            ("let t = SystemTime::now();", vec!["SystemTime"]),
            ("let v = std::env::var(\"TZ\");", vec!["std::env"]),
            ("let text = std::fs::read_to_string(path);", vec!["std::fs"]),
            ("use crate::message::io::dirs;", vec!["crate::message::io"]),
        ] {
            assert_eq!(core_breaks(&code_of(code)), want, "{code}");
        }
        for code in [
            "use crate::iso::{self, DAY_MS, day_start};",
            "pub fn day_start(at_ms: i64, offset_minutes: i32) -> i64 { at_ms.div_euclid(DAY_MS) }",
        ] {
            assert!(core_breaks(&code_of(code)).is_empty(), "{code}");
        }
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for name in PURE_ROOT_FILES {
            let path = src.join(name);
            let code = code_of(&fs::read_to_string(&path).unwrap());
            assert!(
                core_breaks(&code).is_empty(),
                "{}: {:?}",
                path.display(),
                core_breaks(&code)
            );
        }
    }

    #[test]
    fn every_core_reads_neither_io_nor_cli_and_nothing_outside_the_process() {
        for dir in layer_dirs("core") {
            for (path, code) in sources(&dir) {
                assert!(
                    core_breaks(&code).is_empty(),
                    "{}: {:?}",
                    path.display(),
                    core_breaks(&code)
                );
            }
        }
    }

    #[test]
    fn every_io_does_not_read_cli() {
        for dir in layer_dirs("io") {
            for (path, code) in sources(&dir) {
                assert!(
                    io_breaks(&code).is_empty(),
                    "{}: {:?}",
                    path.display(),
                    io_breaks(&code)
                );
            }
        }
    }
}
