//! Decision tables for the TypeScript checkers run on bun (exports, cycles, mocks, deps)
//! (→ docs/decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する).
//!
//! Each case builds a git clone in a temporary directory and launches the built executable. Three kinds of setup are
//! used: a machine without bun; a fake bun (it records the arguments and environment it receives and exits with a
//! chosen exit code); and the real bun (only on machines that have it: deps, which does not use typescript, and
//! exports, cycles and mocks, which use the typescript in tests/node_modules of the harness clone, all run without
//! going out to the network). Failing and passing examples are kept in pairs.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::bun::{link_bun, real_bun, real_bun_and_typescript};
use common::{Scratch, git, git_tree, repo_root, run_isolated, text, write_exec};

/// The 4 subcommands and their targets (relative to src/agents_harness/).
const CHECKERS: [(&str, &str); 4] = [
    ("exports", "code/check-exports.ts"),
    ("cycles", "code/check-cycles.ts"),
    ("mocks", "code/check-mocks.ts"),
    ("deps", "deps/check-deps.ts"),
];

/// A fake bun that records the display language, arguments, NODE_PATH and cwd it receives, and exits with `FAKE_EXIT`.
/// It prints 1 line to standard output.
const FAKE_BUN: &str = "#!/bin/sh\n\
printf 'lang=%s\\n' \"${AGENTS_HARNESS_LANG-unset}\" >> \"$FAKE_LOG\"\n\
printf 'args=%s\\n' \"$*\" >> \"$FAKE_LOG\"\n\
printf 'node_path=%s\\n' \"${NODE_PATH-unset}\" >> \"$FAKE_LOG\"\n\
printf 'cwd=%s\\n' \"$PWD\" >> \"$FAKE_LOG\"\n\
echo fake-out\n\
exit \"$FAKE_EXIT\"\n";

struct Lab {
    scratch: Scratch,
    tree: PathBuf,
    bin: PathBuf,
}

impl Lab {
    fn new(label: &str) -> Lab {
        let scratch = Scratch::new(label);
        let tree = git_tree(&scratch, &[("README.md", "# probe\n")]);
        let bin = scratch.path.join("bin");
        fs::create_dir_all(&bin).unwrap();
        fs::create_dir_all(scratch.path.join("home")).unwrap();
        Lab { scratch, tree, bin }
    }

    fn home(&self) -> PathBuf {
        self.scratch.path.join("home")
    }

    /// Places an executable in `bin`.
    fn place(&self, name: &str, body: &str) {
        write_exec(&self.bin.join(name), body);
    }

    fn log(&self) -> PathBuf {
        self.scratch.path.join("bun.log")
    }

    /// Launches in a clone. PATH is only `bin`, /usr/bin and /bin (neither mise nor bun is visible).
    fn run(&self, args: &[&str], extra: &[(&str, String)]) -> Output {
        let mut env = vec![
            ("HOME", self.home().display().to_string()),
            ("PATH", format!("{}:/usr/bin:/bin", self.bin.display())),
            ("FAKE_LOG", self.log().display().to_string()),
        ];
        env.extend(extra.iter().cloned());
        run_isolated(&self.tree, args, &env)
    }
}

fn cache(home: &Path) -> PathBuf {
    home.join(".cache/agents-harness").join(env!("CARGO_PKG_VERSION"))
}

/// The 3 checkers that import typescript (the typescript version is checked before launching).
const NEEDS_TYPESCRIPT: [&str; 3] = ["exports", "cycles", "mocks"];

/// Places a typescript that has only a version in `node_modules` (the fake bun does not read its contents).
fn place_typescript(node_modules: &Path, version: &str) {
    let dir = node_modules.join("typescript");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("package.json"),
        format!("{{\n  \"name\": \"typescript\",\n  \"version\": \"{version}\"\n}}\n"),
    )
    .unwrap();
}

fn package(rel: &str) -> Vec<u8> {
    fs::read(repo_root().join("src/agents_harness").join(rel)).unwrap()
}

#[test]
fn without_bun_each_checker_says_how_to_install_it() {
    // Failing example: on a machine without bun (neither mise nor a bun on the PATH), print how to install it and exit
    // with 127.
    let lab = Lab::new("node-checks-no-bun");
    if Path::new("/usr/bin/bun").exists() || Path::new("/bin/bun").exists() {
        eprintln!("bun is in /usr/bin or /bin, so the set for a machine without bun is not run");
        return;
    }
    for (name, _) in CHECKERS {
        let done = lab.run(&[name], &[]);
        assert_eq!(done.status.code(), Some(127), "{name}: {}", text(&done.stderr));
        assert_eq!(
            text(&done.stderr),
            format!("{name} には bun が必要（インストールする: mise install bun）\n")
        );
        assert_eq!(text(&done.stdout), "");
    }
    assert!(!cache(&lab.home()).exists(), "wrote files out although bun is missing");
    // Passing example: even without bun, --help prints the one-line description and the description of the checker, and exits
    // with 0.
    let firsts = [
        (
            "exports",
            "どこからも import されていない export を検出し、値の export があれば終了コード 1 で終わる。",
        ),
        (
            "cycles",
            "親のファイル `<名前>.ts` と子のファイル `<名前>/<意味空間>.ts` が互いに import しているペアを検出し",
        ),
        (
            "mocks",
            "`vi.mock` の factory が返す名前が、差し替える相手のモジュールの export にあるかをチェックし",
        ),
        (
            "deps",
            "package.json に宣言せずに import しているパッケージ（phantom dependency）を検出し",
        ),
    ];
    assert_eq!(firsts.map(|(name, _)| name), CHECKERS.map(|(name, _)| name));
    for (name, first) in firsts {
        let done = lab.run(&[name, "--help"], &[]);
        assert_eq!(done.status.code(), Some(0), "{name}");
        assert!(
            text(&done.stdout).starts_with(&format!("{name} — ")),
            "{name}: {}",
            text(&done.stdout)
        );
        assert!(
            text(&done.stdout).contains(&format!("\n\n{first}")),
            "{name}: {}",
            text(&done.stdout)
        );
    }
}

#[test]
fn help_follows_the_display_language() {
    // In an English environment, both the one-line description and the description of the checker print the English
    // translation (translations are `cli.command.<name>` and `<name>.help` in locales/en/). The executable prints
    // --help before launching bun, so this runs whether or not bun exists. The case for a
    // Japanese environment is in without_bun_each_checker_says_how_to_install_it.
    let lab = Lab::new("node-checks-help-en");
    let english = [(common::LANG_ENV, "en".to_string())];
    let messages: toml::Table = String::from_utf8(package("locales/en/messages.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let help: toml::Table = String::from_utf8(package("locales/en/help.toml"))
        .unwrap()
        .parse()
        .unwrap();
    for (name, target) in CHECKERS {
        let done = lab.run(&[name, "--help"], &english);
        assert_eq!(done.status.code(), Some(0), "{name}");
        let one = messages["cli"]["command"][name]["text"].as_str().unwrap();
        let body = help[name]["help"]["text"].as_str().unwrap();
        assert_eq!(text(&done.stdout), format!("{name} — {one}\n\n{body}\n"), "{name}");
        let ja = String::from_utf8(package(target)).unwrap();
        let ja_first = ja.lines().nth(1).unwrap().trim().trim_start_matches('*').trim();
        assert!(!text(&done.stdout).contains(ja_first), "{name}: {ja_first}");
    }
}

#[test]
fn checkers_are_written_out_and_handed_to_bun() {
    let lab = Lab::new("node-checks-fake");
    lab.place("bun", FAKE_BUN);
    place_typescript(&lab.tree.join("node_modules"), "5.9.3");
    let root = fs::canonicalize(&lab.tree).unwrap();
    for (index, (name, target)) in CHECKERS.iter().enumerate() {
        let code = (index + 3).to_string();
        let done = lab.run(&[name, "--roots", "x y"], &[("FAKE_EXIT", code.clone())]);
        // Pass the arguments as they are, and return bun's standard output and exit code as they are (exec). Do not let
        // bun install anything automatically.
        assert_eq!(
            done.status.code(),
            Some(index as i32 + 3),
            "{name}: {}",
            text(&done.stderr)
        );
        assert_eq!(text(&done.stdout), "fake-out\n", "{name}");
        let log = fs::read_to_string(lab.log()).unwrap();
        let entry = cache(&lab.home()).join(target);
        assert!(
            log.ends_with(&format!(
                "args=--no-install {} --roots x y\nnode_path={}/node_modules\ncwd={}\n",
                entry.display(),
                root.display(),
                root.display()
            )),
            "{name}: {log}"
        );
    }
    // The written contents are the bundled ones (the entry point, and the _lib that the entry point imports).
    let dir = cache(&lab.home());
    for rel in [
        "code/check-exports.ts",
        "deps/check-deps.ts",
        "_lib/git.ts",
        "_lib/lang.ts",
        "_lib/options.ts",
    ] {
        assert_eq!(fs::read(dir.join(rel)).unwrap(), package(rel), "{rel}");
    }
    // Failing example side: if the written files are rewritten, the next launch restores the bundled contents.
    fs::write(dir.join("_lib/options.ts"), "// 壊した\n").unwrap();
    let done = lab.run(&["exports"], &[("FAKE_EXIT", "0".to_string())]);
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(
        fs::read(dir.join("_lib/options.ts")).unwrap(),
        package("_lib/options.ts")
    );
    // The original NODE_PATH is kept at the end, and if XDG_CACHE_HOME is set, files are written under it.
    let xdg = lab.scratch.path.join("xdg");
    let done = lab.run(
        &["deps"],
        &[
            ("FAKE_EXIT", "0".to_string()),
            ("NODE_PATH", "/given/a".to_string()),
            ("XDG_CACHE_HOME", xdg.display().to_string()),
        ],
    );
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    let log = fs::read_to_string(lab.log()).unwrap();
    let entry = xdg
        .join("agents-harness")
        .join(env!("CARGO_PKG_VERSION"))
        .join("deps/check-deps.ts");
    assert!(
        log.ends_with(&format!(
            "args=--no-install {}\nnode_path={}/node_modules:/given/a\ncwd={}\n",
            entry.display(),
            root.display(),
            root.display()
        )),
        "{log}"
    );
}

/// Writes `.config/agent-harness.toml` in the clone with a `[node.commands]` table of the given lines.
fn register(lab: &Lab, lines: &[&str]) {
    let body = format!("[node.commands]\n{}\n", lines.join("\n"));
    let path = lab.tree.join(".config/agent-harness.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

// A check registered in `[node.commands]` is run by the subcommand instead of the bundled checker, through `/bin/sh -c`, with the arguments the
// subcommand received passed on as positional parameters, and its output and exit code returned as they are. Failing example side: a check that is not
// registered still launches the bundled checker (the fake bun records it), and a registered one never reaches bun or writes the cache.
#[test]
fn a_registered_command_runs_instead_of_the_bundled_checker() {
    let lab = Lab::new("node-checks-registered");
    lab.place("bun", FAKE_BUN);
    register(
        &lab,
        &["exports = \"printf 'got:%s\\\\n'\"", "mocks = \"sh -c 'exit 4' _\""],
    );
    let done = lab.run(&["exports", "--list", "a b"], &[("FAKE_EXIT", "0".to_string())]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout), "got:--list\ngot:a b\n");
    let done = lab.run(&["mocks"], &[("FAKE_EXIT", "0".to_string())]);
    assert_eq!(done.status.code(), Some(4), "{}", text(&done.stderr));
    assert!(!lab.log().exists(), "the registered command started bun");
    assert!(
        !cache(&lab.home()).exists(),
        "wrote out the checker although the command is registered"
    );
    // Not registered: the bundled checker runs through bun.
    let done = lab.run(&["deps"], &[("FAKE_EXIT", "5".to_string())]);
    assert_eq!(done.status.code(), Some(5), "{}", text(&done.stderr));
    assert!(fs::read_to_string(lab.log()).unwrap().contains("args=--no-install"));
}

// A bundled checker stops on a flag it does not read before bun is looked up and before anything is written to the cache (exit 2; the fake bun records
// nothing). Failing example side: the same flag given to a registered command is the user's own, so it is passed on as it is and not stopped.
#[test]
fn a_bundled_checker_stops_on_an_unknown_flag_and_a_registered_command_does_not() {
    let lab = Lab::new("node-checks-unknown-flag");
    lab.place("bun", FAKE_BUN);
    place_typescript(&lab.tree.join("node_modules"), "5.9.3");
    for (name, _) in CHECKERS {
        let done = lab.run(&[name, "--bogus-flag"], &[("FAKE_EXIT", "9".to_string())]);
        assert_eq!(done.status.code(), Some(2), "{name}: {}", text(&done.stderr));
        assert!(text(&done.stdout).is_empty(), "{name}");
        assert!(
            text(&done.stderr).starts_with(&format!("知らない引数: --bogus-flag（使い方は harness {name} --help）")),
            "{name}: {}",
            text(&done.stderr)
        );
    }
    assert!(!lab.log().exists(), "starts bun");
    assert!(!cache(&lab.home()).exists(), "writes to the cache");
    register(&lab, &["exports = \"echo registered\""]);
    let done = lab.run(&["exports", "--bogus-flag"], &[]);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout), "registered --bogus-flag\n");
}

// A surplus word that reaches the bundled checker inside the registered command stops it, and a second line names the registration,
// whether the word is written in the setting or was typed. Failing example side: without a registration there is no such line.
#[test]
fn a_surplus_word_inside_a_registered_command_names_the_registration() {
    let lab = Lab::new("node-checks-surplus");
    lab.place("bun", FAKE_BUN);
    place_typescript(&lab.tree.join("node_modules"), "5.9.3");
    let hint = "[node.commands] の cycles に登録したコマンドから渡されている";
    let done = lab.run(&["cycles", "typed"], &[]);
    assert_eq!(done.status.code(), Some(2), "{}", text(&done.stderr));
    assert!(!text(&done.stderr).contains(hint), "{}", text(&done.stderr));
    // The value list written with a space instead of a comma, in the setting.
    register(
        &lab,
        &[&format!("cycles = \"{} cycles --roots a b\"", common::bin().display())],
    );
    for (args, word) in [(&["cycles"][..], "b"), (&["cycles", "typed"][..], "b")] {
        let done = lab.run(args, &[]);
        let err = text(&done.stderr);
        assert_eq!(done.status.code(), Some(2), "{args:?}: {err}");
        assert!(
            err.starts_with(&format!("知らない引数: {word}（")) && err.contains(hint),
            "{args:?}: {err}"
        );
    }
    // The setting is right and the word is typed.
    register(
        &lab,
        &[&format!("cycles = \"{} cycles --roots a,b\"", common::bin().display())],
    );
    let done = lab.run(&["cycles", "typed"], &[]);
    let err = text(&done.stderr);
    assert_eq!(done.status.code(), Some(2), "{err}");
    assert!(err.starts_with("知らない引数: typed（") && err.contains(hint), "{err}");
    assert!(!lab.log().exists(), "started bun");
}

// A registered command that calls `harness <name>` again does not start itself again: while it runs, the name of the check is in the environment and
// the registration of that name is not looked at, so the call reaches the bundled checker (the fake bun records it). Failing example side: without that,
// the call starts the registered command again and again. `run_isolated` has no time limit, so the elapsed time is only looked at after the command has
// returned: a run that returns fails on it, on the exit code or on the log, and one that does not return is not ended by this test.
#[test]
fn a_registered_command_that_calls_the_subcommand_again_reaches_the_bundled_checker() {
    let lab = Lab::new("node-checks-registered-again");
    lab.place("bun", FAKE_BUN);
    register(&lab, &[&format!("deps = \"{} deps --roots\"", common::bin().display())]);
    let started = std::time::Instant::now();
    let done = lab.run(&["deps"], &[("FAKE_EXIT", "6".to_string())]);
    assert!(
        started.elapsed() < common::EVENT_LIMIT,
        "the registered command keeps restarting itself"
    );
    assert_eq!(done.status.code(), Some(6), "{}", text(&done.stderr));
    let log = fs::read_to_string(lab.log()).unwrap();
    assert!(log.contains("deps/check-deps.ts --roots\n"), "{log}");
}

// `--help` names the registered command. Failing example side: without a registration the description has no such line.
#[test]
fn help_names_the_registered_command() {
    let lab = Lab::new("node-checks-registered-help");
    let plain = lab.run(&["exports", "--help"], &[]);
    assert_eq!(plain.status.code(), Some(0));
    assert!(
        !text(&plain.stdout).contains("登録されたコマンドを実行する"),
        "{}",
        text(&plain.stdout)
    );
    register(&lab, &["exports = \"bun scripts/check-exports.ts\""]);
    let done = lab.run(&["exports", "--help"], &[]);
    assert_eq!(done.status.code(), Some(0));
    assert!(
        text(&done.stdout).contains("登録されたコマンドを実行する: bun scripts/check-exports.ts"),
        "{}",
        text(&done.stdout)
    );
}

// Before launching bun, the 3 checkers that import typescript look for typescript in the same order as bun
// (node_modules of the ancestors of the written entry point, then NODE_PATH) and check its version. If it is missing, print how to install it and exit with 127; if it is not 5.x or 6.x, exit with 1. Neither
// launches bun.
#[test]
fn typescript_is_looked_up_before_bun() {
    let lab = Lab::new("node-checks-typescript");
    lab.place("bun", FAKE_BUN);
    let root = fs::canonicalize(&lab.tree).unwrap();
    let modules = root.join("node_modules");
    let started = || fs::read_to_string(lab.log()).map_or(0, |log| log.lines().count());
    let exit = [("FAKE_EXIT", "0".to_string())];
    // Failing example: the clone has no typescript (no node_modules either). Do not launch bun, and do not write the
    // checkers.
    for name in NEEDS_TYPESCRIPT {
        let done = lab.run(&[name], &exit);
        assert_eq!(done.status.code(), Some(127), "{name}: {}", text(&done.stderr));
        assert_eq!(
            text(&done.stderr),
            format!(
                "{name} には typescript の 5 系か 6 系が必要（{}/node_modules に無い。package.json の devDependencies に typescript を追加してインストールする）\n",
                root.display()
            )
        );
        assert_eq!(text(&done.stdout), "");
    }
    assert_eq!(started(), 0, "started bun although typescript is missing");
    assert!(
        !cache(&lab.home()).exists(),
        "wrote files out although typescript is missing"
    );
    // Passing example: deps does not import typescript, so it is launched.
    let done = lab.run(&["deps"], &exit);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert!(fs::read_to_string(lab.log()).unwrap().contains("args=--no-install "));
    // Failing example: 7.x (which has no JS API) and versions before 5. Print the location looked up and the version,
    // and exit with 1.
    for version in ["7.0.2", "4.9.5"] {
        place_typescript(&modules, version);
        let before = started();
        for name in NEEDS_TYPESCRIPT {
            let done = lab.run(&[name], &exit);
            assert_eq!(done.status.code(), Some(1), "{name} {version}: {}", text(&done.stderr));
            assert_eq!(
                text(&done.stderr),
                format!(
                    "{name} は typescript の 5 系か 6 系で動く。見つかったのは {version}（{}/typescript/package.json）。7 系には、チェッカーが使う JS の API（createSourceFile など）が無い。package.json の devDependencies の typescript を 5 系か 6 系にして、インストールし直す\n",
                    modules.display()
                )
            );
        }
        assert_eq!(started(), before, "started bun with {version}");
    }
    // Passing example: 5.x and 6.x are launched.
    for version in ["5.9.3", "6.0.3"] {
        place_typescript(&modules, version);
        for name in NEEDS_TYPESCRIPT {
            let before = started();
            let done = lab.run(&[name], &exit);
            assert_eq!(done.status.code(), Some(0), "{name} {version}: {}", text(&done.stderr));
            assert_eq!(started(), before + 4, "{name} {version}");
        }
    }
    // Lookup order: node_modules at the root of the clone is looked up before the original NODE_PATH.
    let given = lab.scratch.path.join("given");
    place_typescript(&given, "7.0.2");
    let with_given = [exit[0].clone(), ("NODE_PATH", given.display().to_string())];
    assert_eq!(lab.run(&["exports"], &with_given).status.code(), Some(0));
    // If the clone does not have it, look in the original NODE_PATH.
    fs::remove_dir_all(&modules).unwrap();
    let done = lab.run(&["exports"], &with_given);
    assert_eq!(done.status.code(), Some(1));
    assert!(text(&done.stderr).contains(&format!("{}/typescript/package.json", given.display())));
    place_typescript(&given, "6.0.3");
    assert_eq!(lab.run(&["exports"], &with_given).status.code(), Some(0));
    // node_modules of an ancestor of the written entry point is looked up before node_modules at the root of the clone
    // (the same order as measured with bun 1.4.2).
    place_typescript(&modules, "5.9.3");
    let xdg = lab.scratch.path.join("xdg");
    place_typescript(&xdg.join("node_modules"), "7.0.2");
    let done = lab.run(
        &["cycles"],
        &[exit[0].clone(), ("XDG_CACHE_HOME", xdg.display().to_string())],
    );
    assert_eq!(done.status.code(), Some(1), "{}", text(&done.stderr));
    assert!(text(&done.stderr).contains(&format!("{}/node_modules/typescript/package.json", xdg.display())));
}

#[test]
fn deps_runs_with_a_real_bun() {
    // Only on machines that have the real bun. deps does not import typescript, so it runs without going out to the
    // network even if node_modules is missing.
    let Some(bun) = real_bun() else {
        eprintln!("no bun, so the set with the real bun is not run");
        return;
    };
    let lab = Lab::new("node-checks-real");
    link_bun(&lab.bin, &bun);
    fs::write(
        lab.tree.join("package.json"),
        "{\n  \"name\": \"probe\",\n  \"private\": true\n}\n",
    )
    .unwrap();
    fs::create_dir_all(lab.tree.join("src")).unwrap();
    fs::write(lab.tree.join("src/a.ts"), "export const a = 1;\n").unwrap();
    git(&lab.tree, &["add", "--", "package.json", "src/a.ts"]);
    // Passing example: there is no undeclared import.
    let done = lab.run(&["deps"], &[]);
    assert_eq!(
        done.status.code(),
        Some(0),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    assert!(
        text(&done.stdout).contains("宣言されています"),
        "{}",
        text(&done.stdout)
    );
    // Failing example: package.json imports a package that is not declared.
    fs::write(
        lab.tree.join("src/b.ts"),
        "import pad from 'left-pad';\nexport const b = pad;\n",
    )
    .unwrap();
    git(&lab.tree, &["add", "--", "src/b.ts"]);
    let done = lab.run(&["deps"], &[]);
    assert_eq!(
        done.status.code(),
        Some(1),
        "{}{}",
        text(&done.stdout),
        text(&done.stderr)
    );
    // What was found goes to standard error (console.error of the checker).
    assert!(
        text(&done.stderr).contains("✗ 宣言されていない import 1 件") && text(&done.stderr).contains("left-pad"),
        "{}",
        text(&done.stderr)
    );
    // In an English environment, the checker's wording is also English (the language the executable decided is received
    // through AGENTS_HARNESS_LANG).
    let english = [(common::LANG_ENV, String::new()), ("LC_ALL", "en_US.UTF-8".to_string())];
    let done = lab.run(&["deps"], &english);
    assert_eq!(done.status.code(), Some(1));
    assert!(
        text(&done.stderr).contains("✗ undeclared imports: 1") && text(&done.stderr).contains("left-pad"),
        "{}",
        text(&done.stderr)
    );
    fs::remove_file(lab.tree.join("src/b.ts")).unwrap();
    git(&lab.tree, &["rm", "-q", "--cached", "--", "src/b.ts"]);
    let done = lab.run(&["deps"], &english);
    assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
    assert_eq!(
        text(&done.stdout),
        "✓ every imported package is declared in package.json\n"
    );
}

// With the real bun and the real typescript, run the 3 checkers that import typescript.
// typescript is taken from tests/node_modules of the harness clone (installed by `cd tests && bun install`), symlinked
// into node_modules of the clone. It does not go out to the network and does not write to bun's cache (HOME is a
// temporary directory). It does not run on machines that lack bun or the typescript in tests/node_modules.
#[test]
fn typescript_checkers_run_with_a_real_bun() {
    let Some((bun, typescript)) = real_bun_and_typescript() else {
        return;
    };
    let lab = Lab::new("node-checks-real-typescript");
    link_bun(&lab.bin, &bun);
    fs::create_dir_all(lab.tree.join("node_modules")).unwrap();
    std::os::unix::fs::symlink(&typescript, lab.tree.join("node_modules/typescript")).unwrap();
    // Clone for the passing example: every export is used, the parent (view.ts) imports the child but the child does not
    // import the parent, and the mock's name exists in its counterpart.
    let files: [(&str, &str); 6] = [
        ("package.json", "{\n  \"name\": \"probe\",\n  \"private\": true\n}\n"),
        ("src/a.ts", "export const used = 1;\n"),
        (
            "src/b.ts",
            "import { used } from './a';\nimport { whole } from './view';\nconsole.log(used, whole);\n",
        ),
        (
            "src/view.ts",
            "import { part } from './view/part';\nexport const whole = part;\n",
        ),
        ("src/view/part.ts", "export const part = 2;\n"),
        (
            "src/a.test.ts",
            "import { vi } from 'vitest';\nvi.mock('./a', () => ({ used: 3 }));\n",
        ),
    ];
    for (rel, body) in files {
        common::write(&lab.tree, rel, body);
    }
    git(&lab.tree, &["add", "--", "package.json", "src"]);
    let run = |name: &str| {
        let done = lab.run(&[name], &[]);
        (
            done.status.code(),
            format!("{}{}", text(&done.stdout), text(&done.stderr)),
        )
    };
    for name in NEEDS_TYPESCRIPT {
        let (code, out) = run(name);
        assert_eq!(code, Some(0), "{name}: {out}");
        assert!(out.starts_with('✓'), "{name}: {out}");
    }
    // Failing example: an unused export, a cycle in which the child imports back the parent, and a mock of a name its
    // counterpart does not have. Fixing them makes it pass again.
    let breaks: [(&str, &str, &str, &str); 3] = [
        (
            "exports",
            "src/a.ts",
            "export const used = 1;\nexport const unused = 2;\n",
            "unused",
        ),
        (
            "cycles",
            "src/view/part.ts",
            "import { whole } from '../view';\nexport const part = 2;\nconsole.log(() => whole);\n",
            "src/view.ts ⇄ src/view/part.ts",
        ),
        (
            "mocks",
            "src/a.test.ts",
            "import { vi } from 'vitest';\nvi.mock('./a', () => ({ gone: 3 }));\n",
            "./a → gone",
        ),
    ];
    for (name, rel, body, shown) in breaks {
        let kept = fs::read_to_string(lab.tree.join(rel)).unwrap();
        common::write(&lab.tree, rel, body);
        let (code, out) = run(name);
        assert_eq!(code, Some(1), "{name}: {out}");
        assert!(out.contains(shown), "{name}: {out}");
        common::write(&lab.tree, rel, &kept);
        assert_eq!(run(name).0, Some(0), "{name}");
    }
}

// The display language handed to the checkers. The language the executable decided from the
// environment and the settings is passed through AGENTS_HARNESS_LANG. The checkers do not read the settings, so
// `[language] repository` in the settings takes effect only through this path.
#[test]
fn checkers_receive_the_display_language() {
    let lab = Lab::new("node-checks-lang");
    lab.place("bun", FAKE_BUN);
    place_typescript(&lab.tree.join("node_modules"), "5.9.3");
    let handed = |extra: &[(&str, String)]| -> String {
        let mut env = vec![("FAKE_EXIT", "0".to_string())];
        env.extend(extra.iter().cloned());
        let done = lab.run(&["cycles"], &env);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        let log = fs::read_to_string(lab.log()).unwrap();
        log.lines()
            .rev()
            .find_map(|line| line.strip_prefix("lang="))
            .unwrap_or("")
            .to_string()
    };
    // The decision tables pin the language (the default of run_isolated) to ja.
    assert_eq!(handed(&[]), "ja");
    let unset = (common::LANG_ENV, String::new());
    assert_eq!(handed(&[unset.clone(), ("LC_ALL", "en_US.UTF-8".to_string())]), "en");
    // If the environment does not indicate a language and the settings have none, pass the default (en since v2.0.0).
    assert_eq!(handed(&[unset.clone(), ("LANG", "C.UTF-8".to_string())]), "en");
    // When the environment does not indicate a language, pass the language of the settings.
    common::write(
        &lab.tree,
        ".config/agent-harness.toml",
        "[language]\nrepository = \"ja\"\n",
    );
    assert_eq!(handed(&[unset, ("LANG", "C.UTF-8".to_string())]), "ja");
}
