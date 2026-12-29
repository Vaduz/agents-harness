//! Decision table for the display language (→ src/agents_harness/docs/configuration.md#表示の言語は環境と設定で決める).
//! It holds failing examples and passing examples in pairs (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! The other decision tables launch with the language pinned by `AGENTS_HARNESS_LANG=ja` (`common::LANG_ENV`). This one
//! removes or overrides the pin, and checks that `main()` of the executable decides the language from the environment
//! and the settings, and that translated messages come out in English. The table that decides the language from a
//! combination of environment and settings is held by the crate's unit tests (`crates/agents-harness/src/i18n/language.rs`).
//!
//! The cases that launch `doctor` are in the files under tests/i18n/: `doctor` (the output of the subcommand) and `c33` (the C33
//! item). The cases that decide the language, and those that launch several subcommands in one scene, are in this file, with
//! the helpers that several files share. Cargo builds the test executable `i18n` from this file alone, so the files below are
//! modules of it, not executables of their own.

mod common;

use std::path::Path;
use std::process::Output;

use common::*;
use serde_json::Value;

// The cases that launch `doctor` are under tests/i18n/ (a `mod` in this file would look for them in tests/). The helpers they share with
// this file stay here.
#[path = "i18n"]
mod cases {
    mod c33;
    mod doctor;
    mod reasons;
}

const CONFIG: &str = ".config/agent-harness.toml";

/// Launches the executable with `env`. The pin variable is emptied (it is treated as absent), so `env` decides the
/// language.
fn run_lang(root: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut all: Vec<(&str, String)> = vec![(LANG_ENV, String::new())];
    all.extend(env.iter().map(|(key, value)| (*key, value.to_string())));
    run_isolated(root, args, &all)
}

fn tree(scratch: &Scratch, config: Option<&str>) -> std::path::PathBuf {
    let mut files = vec![("README.md", "# probe\n")];
    if let Some(body) = config {
        files.push((CONFIG, body));
    }
    git_tree(scratch, &files)
}

// One line for an unknown subcommand. A passing example (it becomes English), and a pair of the pin, the ja environment
// and an environment that does not indicate a language (they stay Japanese).
#[test]
fn unknown_subcommand_follows_the_language() {
    let scratch = Scratch::new("i18n-unknown");
    let root = tree(&scratch, None);
    let first_line = |env: &[(&str, &str)]| {
        let done = run_lang(&root, &["no-such"], env);
        assert_eq!(done.status.code(), Some(2));
        text(&done.stderr).lines().next().unwrap_or("").to_string()
    };
    assert_eq!(first_line(&[("LC_ALL", "en_US.UTF-8")]), "unknown subcommand: no-such");
    assert_eq!(first_line(&[("LANG", "en_US.UTF-8")]), "unknown subcommand: no-such");
    assert_eq!(first_line(&[("LANG", "ja_JP.UTF-8")]), "知らない下位コマンド: no-such");
    // The pin variable takes precedence over LC_ALL.
    assert_eq!(
        first_line(&[(LANG_ENV, "ja"), ("LC_ALL", "en_US.UTF-8")]),
        "知らない下位コマンド: no-such"
    );
    assert_eq!(
        first_line(&[(LANG_ENV, "en"), ("LC_ALL", "ja_JP.UTF-8")]),
        "unknown subcommand: no-such"
    );
    // With an environment that does not indicate a language and no settings, the default applies (en since v2.0.0).
    assert_eq!(first_line(&[("LANG", "C.UTF-8")]), "unknown subcommand: no-such");
    // The pin of the decision tables (the default of run_isolated) is Japanese even if the developer has LC_ALL.
    let fixed = run_isolated(&root, &["no-such"], &[("LC_ALL", "en_US.UTF-8".to_string())]);
    assert!(text(&fixed.stderr).starts_with("知らない下位コマンド: no-such"));
}

// When the environment does not indicate a language, the settings' [language] repository applies. If the environment
// does indicate one, the environment comes first.
#[test]
fn repository_setting_applies_when_the_environment_is_silent() {
    let scratch = Scratch::new("i18n-config");
    // Set the settings to ja, which differs from the default (en), to tell that the settings took effect.
    let root = tree(&scratch, Some("[language]\nrepository = \"ja\"\n"));
    let first_line = |env: &[(&str, &str)]| {
        let done = run_lang(&root, &["no-such"], env);
        text(&done.stderr).lines().next().unwrap_or("").to_string()
    };
    assert_eq!(first_line(&[("LANG", "C.UTF-8")]), "知らない下位コマンド: no-such");
    assert_eq!(first_line(&[]), "知らない下位コマンド: no-such");
    assert_eq!(first_line(&[("LANG", "en_US.UTF-8")]), "unknown subcommand: no-such");
    // An unsupported language goes on to the settings instead of falling to a lower level.
    assert_eq!(
        first_line(&[("LC_ALL", "fr_FR.UTF-8"), ("LANG", "en_US.UTF-8")]),
        "知らない下位コマンド: no-such"
    );
}

fn json_rows(done: &Output) -> Vec<Value> {
    serde_json::from_slice::<Vec<Value>>(&done.stdout).unwrap_or_else(|err| {
        panic!(
            "cannot read the JSON ({err}): {}{}",
            text(&done.stdout),
            text(&done.stderr)
        )
    })
}

fn c33(rows: &[Value]) -> &Value {
    rows.iter().find(|row| row["id"] == "C33").expect("C33 row")
}

/// Returns (exit code, standard output, standard error output) of launching `args`, in an English environment and in a
/// Japanese environment.
fn both(root: &Path, args: &[&str]) -> [(Option<i32>, String, String); 2] {
    [("LC_ALL", "en_US.UTF-8"), ("LANG", "ja_JP.UTF-8")].map(|env| {
        let done = run_lang(root, args, &[env]);
        (done.status.code(), text(&done.stdout), text(&done.stderr))
    })
}

// Short output messages. The usage table, the one-line usage of restart, the result of
// tmp-owners, and the errors of start. They become English in an English environment (passing examples) and stay
// Japanese in a Japanese environment (the same messages as the pin), and the exit code does not change with the
// language.
#[test]
fn short_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-short");
    let root = tree(&scratch, None);

    // The head and rows of the usage table, the list of hook names, and an unknown hook.
    let [en, ja] = both(&root, &["--help"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert!(en.1.starts_with("Usage: harness <subcommand> [args...]\n"), "{}", en.1);
    assert!(
        en.1.lines()
            .any(|line| line.starts_with("    doctor ")
                && line.ends_with("inspection (what is in effect and what is not)")),
        "{}",
        en.1
    );
    // The group names follow the language too (the rows are under a group line).
    assert!(
        en.1.lines().any(|line| line == "  Checks, inspection, and hooks:"),
        "{}",
        en.1
    );
    assert!(ja.1.lines().any(|line| line == "  検査・点検・hook:"), "{}", ja.1);
    assert!(
        ja.1.starts_with("使い方: harness <下位コマンド> [引数...]\n"),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["doctor", "--help"]);
    assert!(
        en.1.starts_with("doctor — inspection (what is in effect and what is not)\n"),
        "{}",
        en.1
    );
    assert!(
        ja.1.starts_with("doctor — 点検（何が効いていて何が効いていないか）\n"),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["hook", "no-such"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert!(
        en.2.starts_with("unknown hook: no-such\n\nUsage: harness hook <name> [args...]"),
        "{}",
        en.2
    );
    assert!(
        ja.2.starts_with("知らない hook: no-such\n\n使い方: harness hook <名前> [引数...]"),
        "{}",
        ja.2
    );

    let [en, ja] = both(&root, &["restart"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert!(
        en.2.starts_with("Usage: restart --resume or restart --new (exactly one;"),
        "{}",
        en.2
    );
    assert!(
        ja.2.starts_with("使い方: restart --resume か restart --new（"),
        "{}",
        ja.2
    );

    let [en, ja] = both(&root, &["restart", "--role"]);
    assert!(en.2.starts_with("--role has no value. Usage: restart"), "{}", en.2);
    assert!(ja.2.starts_with("--role に値が無い。使い方: restart"), "{}", ja.2);

    let [en, ja] = both(&root, &["tmp-owners"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert_eq!(
        (en.1.as_str(), ja.1.as_str()),
        ("There is no tmp/\n", "tmp/ がありません\n")
    );

    // A tree where init has not been run is told to run init; once the version pin exists, the same missing layout is a matter for sync.
    let [en, ja] = both(&root, &["start", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert_eq!(
        en.2,
        "This repository does not have the harness (.agents/harness/tmuxp.yaml and .config/mise/conf.d/agents-harness.toml do not exist), so nothing is launched. Introduce it with `harness init` (`harness init --dry` shows what it writes first; the language is `--language ja|en`, and the default is en). A `harness start` typed on a terminal asks whether to run init\n"
    );
    assert!(ja.2.starts_with("このリポジトリにはハーネスが入っていない（.agents/harness/tmuxp.yaml も .config/mise/conf.d/agents-harness.toml も無い）ので、起動しない。`harness init` で入れる"), "{}", ja.2);
    std::fs::create_dir_all(root.join(".config/mise/conf.d")).unwrap();
    std::fs::write(root.join(".config/mise/conf.d/agents-harness.toml"), "").unwrap();
    let [en, ja] = both(&root, &["start", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert_eq!(
        en.2,
        ".agents/harness/tmuxp.yaml does not exist (the harness's layout; `harness sync` delivers it)\n"
    );
    assert_eq!(
        ja.2,
        ".agents/harness/tmuxp.yaml が無い（ハーネスの配置。`harness sync` で届く）\n"
    );
}

/// Subcommands that have English translations (Subcommands for development are not translated and come out in
/// Japanese).
const TRANSLATED_HELP: [&str; 24] = [
    "version",
    "doctor",
    "install",
    "git-hooks",
    "check",
    "lint",
    "ts-syntax",
    "docs",
    "markup",
    "claims",
    "drift",
    "doc-search",
    "adr-next",
    "link-inventory",
    "link-sweep",
    "guard-cases",
    "sync",
    "init",
    "template",
    "start",
    "restart",
    "tmp-owners",
    "watch",
    "sessions",
];

/// The description part of `<subcommand> --help`. The first line `名前 — 説明` (name — description) and the blank line are
/// the messages of the usage table, so they are excluded.
fn help_body(root: &Path, name: &str, env: &[(&str, &str)]) -> String {
    let done = run_lang(root, &[name, "--help"], env);
    assert_eq!(done.status.code(), Some(0), "{name}: {}", text(&done.stderr));
    let out = text(&done.stdout);
    out.split_once("\n\n").map_or_default(|(_, body)| body.to_string())
}

/// Whether it contains kana, kanji or full-width characters.
fn has_japanese(text: &str) -> bool {
    text.chars()
        .any(|ch| matches!(ch, '\u{3000}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
}

/// A sentence for finding untranslated parts. It excludes document references (they have Japanese slugs; mapping them
/// to per-language slugs is done by the translation correspondence table) and inline code (which writes examples of the Japanese words to be matched as is).
fn prose(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().filter(|word| !word.contains(".md#")).collect();
    words.join(" ").split('`').step_by(2).collect()
}

// In English, the --help of the subcommands that have translations leaves no Japanese in sentences, and in Japanese it
// still comes out in Japanese as now (the failing example is Japanese output). No extra newline enters the head or the
// end of a translated string (how ''' is placed in help.toml).
#[test]
fn translated_help_has_no_japanese_prose() {
    let scratch = Scratch::new("i18n-help");
    let root = tree(&scratch, None);
    for name in TRANSLATED_HELP {
        let english = help_body(&root, name, &[("LC_ALL", "en_US.UTF-8")]);
        assert!(!has_japanese(&prose(&english)), "{name}:\n{english}");
        assert!(
            !english.contains("{ref:") && !english.contains("{{"),
            "{name}:\n{english}"
        );
        assert!(
            !english.starts_with('\n') && english.ends_with('\n') && !english.ends_with("\n\n"),
            "{name}: {english:?}"
        );
        let japanese = help_body(&root, name, &[("LANG", "ja_JP.UTF-8")]);
        assert!(has_japanese(&prose(&japanese)), "{name}:\n{japanese}");
    }
}

// Pairs of the English and Japanese of representative --help. `{{ }}` is drawn as a single brace. The mark of a
// document reference is drawn as the delivered path that can be opened in this clone (a clone that is not the harness
// repository) if the document is delivered, and as the content as is if it is not delivered. The
// path that outputs from inside main() (start --check --help) gives the same messages.
#[test]
fn representative_help_follows_the_language() {
    let scratch = Scratch::new("i18n-help-pairs");
    // Document references are drawn in the settings' language, so write a ja that differs from the display language,
    // and also check that references do not depend on the display language.
    let root = tree(&scratch, Some("[language]\nrepository = \"ja\"\n"));
    let en = [("LC_ALL", "en_US.UTF-8")];
    let ja = [("LANG", "ja_JP.UTF-8")];
    let doctor = help_body(&root, "doctor", &en);
    assert!(
        doctor.starts_with(
            "The checker of the agent settings. It reports \"is it in place\" and \"does it work\" separately.\n"
        ),
        "{doctor}"
    );
    assert!(doctor.ends_with("that does not stop commits is `T07`.\n"), "{doctor}");
    assert!(
        help_body(&root, "doctor", &ja)
            .starts_with("エージェント設定の検査器。「配置されているか」と「動くか」を分けて返す。\n")
    );
    let check = help_body(&root, "check", &en);
    assert!(
        check.contains("(→ .agents/harness/docs/checks.md#commit-前の検査は言語を知らない)"),
        "{check}"
    );
    let sync = help_body(&root, "sync", &en);
    assert!(
        sync.starts_with("Makes the delivered files and the wiring match the installed version.\n"),
        "{sync}"
    );
    let guard_cases = help_body(&root, "guard-cases", &en);
    assert!(
        guard_cases.contains("\n${guard.<key>} in command, config, and owner_config"),
        "{guard_cases}"
    );
    assert!(guard_cases.contains("A literal ${ is written as $${."), "{guard_cases}");
    // The pin of the decision tables (the default of run_isolated) is Japanese even if the developer has LC_ALL.
    let fixed = run_isolated(&root, &["doctor", "--help"], &[("LC_ALL", "en_US.UTF-8".to_string())]);
    assert!(text(&fixed.stdout).contains("\n\nエージェント設定の検査器。"));
    let start = text(&run_lang(&root, &["start", "--check", "--help"], &en).stdout);
    assert!(
        start.starts_with("The launcher that starts the Organizer and the Workers with one command"),
        "{start}"
    );
}

// Messages of the document check. The notes and guidance on notation, and the findings
// for a missing link target and an unreadable table of contents, become English in an English environment and stay
// Japanese in a Japanese environment. The kind of finding ([table], [missing-file]) and the count do not change with
// the language.
#[test]
fn doc_checks_follow_the_language() {
    let scratch = Scratch::new("i18n-docs");
    let root = git_tree(&scratch, &[("README.md", "# p\n\n| a | b |\n\n[x](missing.md#y)\n")]);
    let [en, ja] = both(&root, &["markup"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(
        en.1.contains("README.md:3  [table] do not use tables; write lists"),
        "{}",
        en.1
    );
    assert!(
        en.1.contains("\n  - write tables and directory trees as nested lists"),
        "{}",
        en.1
    );
    assert!(
        ja.1.contains("README.md:3  [table] 表は使わず、リストで書く"),
        "{}",
        ja.1
    );
    assert!(
        ja.1.contains("\n  ・表とディレクトリツリーは、入れ子のリストで書く"),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["docs"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    for out in [&en.1, &ja.1] {
        assert!(out.contains("README.md:5  [missing-file] missing.md"), "{out}");
    }
    assert!(
        en.1.contains("[missing-index] cannot read the table of contents file"),
        "{}",
        en.1
    );
    assert!(
        ja.1.contains("[missing-index] 目次のファイルを読み取れない"),
        "{}",
        ja.1
    );
}

// A settings warning is built after the display language is decided (commit 580e8a8). On a clone with no
// settings and an environment that does not indicate a language (LANG=C.UTF-8), the default applies (en since v2.0.0) and it is English, and if the pin variable is ja it stays Japanese. This checks that reading the settings in
// the middle of deciding the language does not fix the warning at that point (Japanese before the decision).
#[test]
fn config_warning_is_built_after_the_language_is_decided() {
    let scratch = Scratch::new("i18n-config-warning");
    let root = tree(&scratch, None);
    let notice = |env: &[(&str, &str)]| -> String {
        let done = run_lang(&root, &["hook", "guard"], env);
        assert_eq!(done.status.code(), Some(0), "{}", text(&done.stderr));
        let out = text(&done.stdout);
        serde_json::from_str::<Value>(&out).unwrap_or_else(|err| panic!("not JSON ({err}): {out}"))["systemMessage"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let english = notice(&[("LANG", "C.UTF-8")]);
    assert!(
        english.ends_with(
            "/.config/agent-harness.toml does not exist, so the agent settings run with the default values \
             (repository-specific rules do not apply)."
        ),
        "{english}"
    );
    let japanese = notice(&[(LANG_ENV, "ja"), ("LANG", "C.UTF-8")]);
    assert!(
        japanese.ends_with(
            "/.config/agent-harness.toml が無いため、エージェント設定は既定値で動いている（リポジトリ固有の規則は当たらない）。"
        ),
        "{japanese}"
    );
}

// Messages of settings, the pre-commit check and lint. The guard notice
// for a clone with no settings (systemMessage), a plan with empty steps, and a row with no linter to run become English
// in an English environment and stay Japanese in a Japanese environment. The notice of a settings type error also comes
// out in the display language (if the settings' [language] repository is en, it is English even when the environment
// does not indicate a language).
#[test]
fn tool_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-tools");
    let root = tree(&scratch, None);
    let notice = |out: &str| -> String {
        serde_json::from_str::<Value>(out).unwrap_or_else(|err| panic!("not JSON ({err}): {out}"))["systemMessage"]
            .as_str()
            .unwrap_or("")
            .to_string()
    };
    let [en, ja] = both(&root, &["hook", "guard"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert!(
        notice(&en.1).ends_with(
            "/.config/agent-harness.toml does not exist, so the agent settings run with the default values \
             (repository-specific rules do not apply)."
        ),
        "{}",
        en.1
    );
    assert!(
        notice(&ja.1).ends_with(
            "/.config/agent-harness.toml が無いため、エージェント設定は既定値で動いている（リポジトリ固有の規則は当たらない）。"
        ),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["check", "--plan"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert_eq!(
        (en.1.as_str(), ja.1.as_str()),
        (
            "[git.pre_commit] steps is empty, so only the fixed steps were run. To check with your commands, add them to [git.pre_commit] steps in .config/agent-harness.toml\n",
            "[git.pre_commit] steps が空なので、固定のステップ以外は実行していない。コマンドでチェックするには、.config/agent-harness.toml の [git.pre_commit] steps に追加する\n"
        )
    );
    let [en, ja] = both(&root, &["lint"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert!(en.1.starts_with("no linter to run ("), "{}", en.1);
    assert!(ja.1.starts_with("回す linter が無い（"), "{}", ja.1);

    let scratch = Scratch::new("i18n-config-type");
    let root = tree(
        &scratch,
        Some("[language]\nrepository = \"en\"\n\n[git]\nforbid_add_all = \"x\"\n"),
    );
    let done = run_lang(&root, &["hook", "guard"], &[("LANG", "C.UTF-8")]);
    assert_eq!(
        notice(&text(&done.stdout)),
        "git.forbid_add_all has the wrong type (write it as a bool)"
    );
    let done = run_lang(&root, &["hook", "guard"], &[("LANG", "ja_JP.UTF-8")]);
    assert_eq!(
        notice(&text(&done.stdout)),
        "git.forbid_add_all の型が違う（bool で書く）"
    );
}

// Messages of installation and the decision-table subcommands. In the first line of
// guard-cases the count part does not depend on the language (doctor's C07 reads it), and only the naming and the
// disclaimer that follow take the display language. The messages of version, install and init also become English in an
// English environment and stay Japanese in a Japanese environment. The exit code does not change with the language.
#[test]
fn install_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-install");
    let root = git_tree(
        &scratch,
        &[
            (CONFIG, "[guard]\nirreversible_scripts = [\"deploy\"]\n"),
            (
                ".config/agent-harness-cases.toml",
                "[[config]]\nexpect = \"deny\"\ncommand = \"echo hello\"\n",
            ),
        ],
    );
    let [en, ja] = both(&root, &["guard-cases"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert_eq!(
        (en.1.as_str(), ja.1.as_str()),
        (
            "0 config + 0 owner cases, 0 failures (.config/agent-harness-cases.toml); config-dependent cases were not run \
             (guard.name in the TOML is empty)\n",
            "0 config + 0 owner cases, 0 failures（.config/agent-harness-cases.toml）・config 依存のケースは回していない\
             （TOML の guard.name が空）\n"
        )
    );
    let [en, ja] = both(&root, &["version"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert!(
        en.1.starts_with(
            "pinned version: none (.config/mise/conf.d/agents-harness.toml; install it with init)\n\
             installed version: not looked up because nothing is pinned\nrunning package: "
        ),
        "{}",
        en.1
    );
    assert!(
        ja.1.starts_with(
            "固定したバージョン: 無い（.config/mise/conf.d/agents-harness.toml。init で導入する）\n\
             入っているバージョン: 固定が無いので引かない\n起動している package: "
        ),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["install"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(
        en.2.contains(".config/mise/conf.d/agents-harness.toml has no pinned version (install it with init)"),
        "{}",
        en.2
    );
    assert!(
        ja.2.contains(".config/mise/conf.d/agents-harness.toml に固定したバージョンが無い（init で導入する）"),
        "{}",
        ja.2
    );
    let [en, ja] = both(&root, &["init", "--bogus"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert!(
        en.2.contains(
            "unknown argument: --bogus (usage: init [--target <clone>] [--language <ja|en>] [--no-template] [--version <tag>] [--dry])"
        ),
        "{}",
        en.2
    );
    assert!(
        ja.2.contains(
            "知らない引数: --bogus（使い方: init [--target <clone>] [--language <ja|en>] [--no-template] [--version <tag>] [--dry]）"
        ),
        "{}",
        ja.2
    );
}

// Messages of version pinning. The reasons for fetching and installing the pinned
// version on a machine without mise, and the reason a prerelease version cannot be used as the pin, become English in
// an English environment and stay Japanese in a Japanese environment. The exit code does not change with the language.
#[test]
fn pin_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-pin");
    let root = git_tree(
        &scratch,
        &[(
            ".config/mise/conf.d/agents-harness.toml",
            "[tools]\n\"github:Vaduz/agents-harness\" = \"v1.1.0\"\n",
        )],
    );
    let [en, ja] = both(&root, &["version"]);
    assert_eq!((en.0, ja.0), (Some(0), Some(0)));
    assert!(
        en.1.contains(
            "installed version: not installed (mise is missing (how to install: https://mise.jdx.dev/installing-mise.html))\n"
        ),
        "{}",
        en.1
    );
    assert!(
        ja.1.contains(
            "入っているバージョン: 入っていない（mise が無い（入れ方: https://mise.jdx.dev/installing-mise.html））\n"
        ),
        "{}",
        ja.1
    );
    let [en, ja] = both(&root, &["install"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(
        en.2.contains(
            "with mise: mise is missing or cannot be started (how to install: https://mise.jdx.dev/installing-mise.html)"
        ),
        "{}",
        en.2
    );
    assert!(
        ja.2.contains(
            "を mise で入れられない: mise が無いか起動できない（入れ方: https://mise.jdx.dev/installing-mise.html）"
        ),
        "{}",
        ja.2
    );
    let [en, ja] = both(&root, &["sync", "--to", "v1.0.0-rc.1"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(
        en.2.starts_with("v1.0.0-rc.1 is a prerelease version and cannot be pinned ("),
        "{}",
        en.2
    );
    assert!(
        ja.2.starts_with("v1.0.0-rc.1 は prerelease のバージョンで、固定に使えない（"),
        "{}",
        ja.2
    );
}

// Messages of sync. The --check list (headings, section names, counts,
// mixed keys, the location of git hooks, the record written last), and the reasons for an unknown argument and for --to
// given a prerelease, become English in an English environment and stay Japanese in a Japanese environment. The order
// of delivered paths and the exit code do not change with the language.
#[test]
fn sync_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-sync");
    let root = tree(&scratch, None);
    let [en, ja] = both(&root, &["sync", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    for want in [
        "what will be touched\n  remove (delivered before and not delivered by this version): 0\n",
        "\n  merge only some keys (keys the harness owns): 1\n    hooks, env, ",
        " in .claude/settings.json (the whole file is missing, so it is placed)\n",
        "\n  written last: delivered in .agents/harness/harness-pin.toml (the list delivered before; ",
        "\n\nnothing was written because of --check.\n",
    ] {
        assert!(en.1.contains(want), "{want}\n{}", en.1);
    }
    for want in [
        "これから触るもの\n  消す（前に届けて、このバージョンでは届けないもの）: 0 件\n",
        "\n  一部のキーだけ混ぜる（ハーネスが持つキー）: 1 件\n    .claude/settings.json の hooks・env・",
        "（ファイルごと無いので置く）\n",
        "\n  最後に書く: .agents/harness/harness-pin.toml の delivered（前に届けた一覧。",
        "\n\n--check なので何も書いていない。\n",
    ] {
        assert!(ja.1.contains(want), "{want}\n{}", ja.1);
    }
    let paths = |out: &str| -> Vec<String> {
        out.lines()
            .filter(|line| line.starts_with("    .") && !line.trim().contains([' ', '（']))
            .map(str::to_string)
            .collect()
    };
    assert_eq!(paths(&en.1), paths(&ja.1));
    let [en, ja] = both(&root, &["sync", "--bogus"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert_eq!(
        (en.2.as_str(), ja.2.as_str()),
        (
            "unknown arguments: --bogus (usage: sync [--check] [--to [<tag>|latest]])\n",
            "知らない引数: --bogus（使い方: sync [--check] [--to [<tag>|latest]]）\n"
        )
    );
    let [en, ja] = both(&root, &["sync", "--to", "v1.0.0-rc.1"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    assert!(en.2.ends_with("start harness) (nothing was written)\n"), "{}", en.2);
    assert!(ja.2.ends_with("起動できない）（何も書いていない）\n"), "{}", ja.2);
}

// Messages of template application and the ledger. The template apply
// --check list (headings, handling of units, handling of files, records, summary), and the reasons for a usage error
// and an unreadable record, become English in an English environment and stay Japanese in a Japanese environment. The
// names and order of units and the exit code do not change with the language.
#[test]
fn template_messages_follow_the_language() {
    let scratch = Scratch::new("i18n-template");
    let conf = format!("[tools]\n\"{TOOL}\" = \"v{}\"\n", env!("CARGO_PKG_VERSION"));
    let pin = (".agents/harness/harness-pin.toml", "delivered = []\n");
    // The clone is ja, so write the language in the settings (init writes it too).
    let config = (".config/agent-harness.toml", "[language]\nrepository = \"ja\"\n");
    let root = git_tree(&scratch, &[pin, config, (CONF_D, conf.as_str())]);
    let [en, ja] = both(&root, &["template", "apply", "--check"]);
    assert_eq!((en.0, ja.0), (Some(1), Some(1)));
    for want in [
        "what will be touched (template apply; bundled template: v",
        "\n  agents-md: apply\n    place: AGENTS.md\n",
        "\n  node: not applicable (the condition for applying it is not met: auto: package.json does not exist)\n",
        "\n  record (.config/agent-harness-template.toml): create\nsummary: apply ",
        "\n\nnothing was written because of --check.\n",
    ] {
        assert!(en.1.contains(want), "{want}\n{}", en.1);
    }
    for want in [
        "これから触るもの（template apply。同梱のテンプレート: v",
        "\n  agents-md: 当てる\n    置く: AGENTS.md\n",
        "\n  node: 対象外（当てる条件に合わない: auto: package.json が無い）\n",
        "\n  記録（.config/agent-harness-template.toml）: 作る\n要約: 当てる ",
        "\n\n--check なので何も書いていない。\n",
    ] {
        assert!(ja.1.contains(want), "{want}\n{}", ja.1);
    }
    let units = |out: &str| -> Vec<String> {
        out.lines()
            .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
            .filter_map(|line| line.trim().split_once(": ").map(|(unit, _)| unit.to_string()))
            .filter(|unit| !unit.contains([' ', '（']))
            .collect()
    };
    assert_eq!(units(&en.1), units(&ja.1));
    let [en, ja] = both(&root, &["template", "apply", "--decline"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert!(
        en.2.starts_with("--decline has no unit name (usage: template apply [<unit>...] "),
        "{}",
        en.2
    );
    assert!(
        ja.2.starts_with("--decline に単位の名前が無い（使い方: template apply [<単位>...] "),
        "{}",
        ja.2
    );

    let scratch = Scratch::new("i18n-template-record");
    let record = (".config/agent-harness-template.toml", "bogus = 1\n");
    let root = git_tree(&scratch, &[pin, (CONF_D, conf.as_str()), record]);
    let [en, ja] = both(&root, &["template", "apply", "--check"]);
    assert_eq!((en.0, ja.0), (Some(2), Some(2)));
    assert!(
        en.2.contains("unknown key bogus (only version, applied, declined and files can be used)"),
        "{}",
        en.2
    );
    assert!(
        ja.2.contains("知らないキー bogus（使えるのは version・applied・declined・files）"),
        "{}",
        ja.2
    );
}
