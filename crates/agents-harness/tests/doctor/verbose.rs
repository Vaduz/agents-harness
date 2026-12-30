//! `-v` shows the conditions of the cells of several items, in the display language.

use super::support::*;
use crate::common::*;

#[test]
fn verbose_shows_the_conditions_of_each_cell_and_without_it_the_output_is_as_before() {
    // `-v` lists the conditions under the heading of each cell, with the mark of the result (a failing one with `✗`), in the
    // display language; without `-v` no condition is shown, and the lines under an item are the same as before.
    let scratch = Scratch::new("doctor-t01-verbose");
    let body = template(&scratch);
    let root = git_tree(
        &scratch,
        &[(".gitignore", IGNORE_RULES), ("log/.gitkeep", ""), ("tmp/.gitkeep", "")],
    );
    write(&root, CONFIG, &body);
    let run = |args: &[&str], lang: &str| text(&run_isolated(&root, args, &[(LANG_ENV, lang.to_string())]).stdout);
    let plain = run(&["doctor", "--local"], "ja");
    assert!(!plain.contains("の中のファイルを git が無視する"), "{plain}");
    assert!(plain.contains("次にすること"), "{plain}");
    let verbose = run(&["doctor", "-v", "--local"], "ja");
    assert!(verbose.contains("✓ log/ の中のファイルを git が無視する"), "{verbose}");
    assert!(
        verbose.contains("✗ .config/agent-harness.toml を git が追跡している"),
        "{verbose}"
    );
    let english = run(&["doctor", "-v", "--local"], "en");
    assert!(english.contains("✓ git ignores the files in log/"), "{english}");
    assert!(english.contains("✗ git tracks .config/agent-harness.toml"), "{english}");
    assert!(!english.contains("の中のファイルを git が無視する"), "{english}");
}

#[test]
fn verbose_shows_the_conditions_of_t03_t05_t06_t07_and_t08_in_english_and_in_japanese() {
    // `-v` in a clone in the form of the harness repository lists the conditions of the five items in the display language: English
    // with `en` (no Japanese sentence of them is left), Japanese with `ja`. Failing example: a sentence that has no translation is
    // shown in Japanese with `en`.
    let scratch = Scratch::new("doctor-verbose-t03-t08");
    let root = t05_tree(&scratch);
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let english = run("en");
    for sentence in [
        "item ids are not duplicated",
        "the file of the checker exports exists",
        "nothing is checked in this aspect (always pass)",
        "ends with exit code 0",
        "took at least one .md as its target",
        "no pair of `ADR` and a 4-digit number",
    ] {
        assert!(english.contains(sentence), "{sentence}\n{english}");
    }
    for sentence in [
        "項目の id が重複していない",
        "チェッカー exports のファイルがある",
        "終了コードが 0 になる",
        "が 1 件以上ある",
        "の組み合わせが無い",
    ] {
        assert!(!english.contains(sentence), "{sentence}\n{english}");
    }
    let japanese = run("ja");
    for sentence in [
        "項目の id が重複していない",
        "チェッカー exports のファイルがある",
        "この観点で確認するものは無い（常に pass）",
        "終了コードが 0 になる",
    ] {
        assert!(japanese.contains(sentence), "{sentence}\n{japanese}");
    }
}

#[test]
fn verbose_shows_the_conditions_of_t09_t10_and_t12_in_english_and_in_japanese() {
    // `-v` in a clone in the form of the harness repository lists the conditions of the three items in the display language: English
    // with `en` (no Japanese sentence of them is left), Japanese with `ja`. Failing example: a sentence that has no translation is
    // shown in Japanese with `en`.
    let scratch = Scratch::new("doctor-verbose-t09-t12");
    let body = template(&scratch);
    let ledger = package_file("src/agents_harness/harness-template.toml");
    let real = package_file(FEATURES);
    let root = harness_tree(
        &scratch,
        &[
            (CONFIG, &body),
            (FEATURES, &real),
            ("src/agents_harness/harness-template.toml", &ledger),
            ("README.md", "# probe\n"),
        ],
    );
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let english = run("en");
    for sentence in [
        "the distributed settings file (.config/agent-harness.toml) exists and can be read",
        "the uncommented lines can be read as TOML, table by table",
        "the values in the comments are the same as the defaults in the code",
        "the list of boundaries (the template manifest) exists and can be read",
        "the distributed files match the pinned version",
        "the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature",
        "every feature id of the registry belongs to one feature only",
        "every doctor item id the registry lists exists",
        "no feature leaves out a doctor item that exists",
    ] {
        assert!(english.contains(sentence), "{sentence}\n{english}");
    }
    for sentence in [
        "配布する設定ファイル（",
        "TOML として読める",
        "境界の一覧（テンプレートのマニフェスト）があり、読める",
        "機能のレジストリ（",
        "どれもいずれかの機能に書かれている",
        "それぞれ 1 つの機能だけが持つ",
    ] {
        assert!(!english.contains(sentence), "{sentence}\n{english}");
    }
    let japanese = run("ja");
    for sentence in [
        "配布する設定ファイル（.config/agent-harness.toml）があり、読める",
        "コメントを外した行が、テーブルごとに TOML として読める",
        "境界の一覧（テンプレートのマニフェスト）があり、読める",
        "存在する doctor の項目は、どれもいずれかの機能に書かれている",
        "レジストリの機能の id は、それぞれ 1 つの機能だけが持つ",
    ] {
        assert!(japanese.contains(sentence), "{sentence}\n{japanese}");
    }
}

#[test]
fn verbose_shows_the_conditions_of_t13_t14_and_t15_in_english_and_in_japanese() {
    // `-v` lists the conditions of T13, T14 and T15 in the display language: English with `en` (no Japanese sentence of them is left,
    // including the reasons that come from the run), Japanese with `ja`. Failing example: a sentence or a reason that has no
    // translation is shown in Japanese with `en`.
    let japanese_left = |output: &str, sentences: &[&str]| {
        for sentence in sentences {
            assert!(!output.contains(sentence), "{sentence}\n{output}");
        }
    };
    let scratch = Scratch::new("doctor-verbose-t14");
    let root = t14_root(&scratch, Some(("tests/x-cases.py", false)), &[]);
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let english = run("en");
    for sentence in [
        "✓ the executable of the list of distributed files (harness-delivery.toml) agrees with the mode in the git index",
        "✗ under src/agents_harness/ and tests/, a file with a shebang has the execute permission",
        "shebang without the execute permission: tests/x-cases.py",
    ] {
        assert!(english.contains(sentence), "{sentence}\n{english}");
    }
    japanese_left(
        &english,
        &["配布するファイルの一覧", "shebang のある", "実行権限が無い"],
    );
    let japanese = run("ja");
    assert!(
        japanese.contains(
            "✓ 配布するファイルの一覧（harness-delivery.toml）の executable と、git の index の mode が一致する"
        ),
        "{japanese}"
    );
    assert!(
        japanese.contains("shebang があるのに実行権限が無い: tests/x-cases.py"),
        "{japanese}"
    );

    let Some(mut mise) = ClosedMise::new("doctor-verbose-t13") else {
        return;
    };
    mise.fake_latest("v99.0.0");
    mise.install(VERSION);
    let tree = DerivedTree::build(&mise, VERSION);
    let verbose = |lang: &str| {
        text(
            &tree
                .run_env(None, &["doctor", "-v", "--local"], &[(LANG_ENV, lang)])
                .stdout,
        )
    };
    let english = verbose("en");
    for sentence in [
        "✓ the version of github:Vaduz/agents-harness is pinned in .config/mise/conf.d/agents-harness.toml",
        "✗ the pinned version is the latest Release (the query includes the Releases hidden by minimum_release_age): the latest Release is v99.0.0 (pinned v0.0.0)",
        "✓ mise bin-paths in the clone returns harness of github:Vaduz/agents-harness",
    ] {
        assert!(english.contains(sentence), "{sentence}\n{english}");
    }
    japanese_left(&english, &["固定したバージョンが最新", "最新の Release は"]);
    assert!(verbose("ja").contains("✗ 固定したバージョンが最新の Release である"));

    let (api, _) = serve_latest("v1.0.0");
    let (tree, _command) = {
        let tree = T15Tree::new(
            "verbose",
            &|command| t15_watch(command, &api),
            Some("99999999999999999999999.1.0"),
            None,
        );
        let command = tree.command.clone();
        (tree, command)
    };
    let verbose = |lang: &str| {
        let env = [(LANG_ENV, lang.to_string()), ("TMPDIR", tree.tmp.display().to_string())];
        text(&run_isolated(&tree.root, &["doctor", "-v", "--local"], &env).stdout)
    };
    let english = verbose("en");
    for sentence in [
        "✓ at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH",
        "can be ranked against the latest Release (a lag is advice, so it passes even when behind): the installed version 99999999999999999999999.1.0 and the latest Release cannot be ranked",
        "--version prints a version",
    ] {
        assert!(english.contains(sentence), "{sentence}\n{english}");
    }
    japanese_left(&english, &["見張る CLI", "比べられる", "バージョンを出力する"]);
    assert!(verbose("ja").contains("--version がバージョンを出力する"));
}

#[test]
fn verbose_shows_the_failing_condition_of_c21_c23_c24_c25_in_the_display_language() {
    // `-v` lists the conditions of C21, C23, C24 and C25 with the mark of the result in the display language; the same line is
    // in English with `en`. Failing examples, one condition each: a broken link (C21, the exit code of `harness docs`), a
    // duplicated ADR number (C23), a `.gitignore` that does not ignore `tmp/` (C24), and `[node] install` that names bun while
    // the runner is npm (C25). Passing example: a condition that held keeps `✓` on its own line.
    let scratch = Scratch::new("doctor-c2x-verbose");
    let config = uncomment(
        &template(&scratch),
        "install = \"\"",
        "install = \"bun install --frozen-lockfile\"",
    );
    let root = harness_tree(
        &scratch,
        &[
            (CONFIG, config.as_str()),
            ("package.json", "{\"name\": \"probe\", \"private\": true}\n"),
            (".gitignore", "log/\n"),
            ("AGENTS.md", "# 目次\n\n- [無い文書](./missing.md#無い節)\n"),
            ("docs/adr/README.md", "# ADR\n\n- 0001-a.md\n- 0001-b.md\n"),
            ("docs/adr/0001-a.md", "# a\n"),
            ("docs/adr/0001-b.md", "# b\n"),
        ],
    );
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let ja = run("ja");
    for line in [
        "✗ harness docs を実行すると、終了コード 0 で終わる",
        "✗ ADR の番号が重複していない",
        "✓ すべての ADR のファイル名が、インデックス",
        "✗ git が tmp/ の中のファイルを無視する",
        "✗ [node] install の最初の語が runner の名前",
    ] {
        assert!(ja.contains(line), "{line}\n{ja}");
    }
    let en = run("en");
    for line in [
        "✗ harness docs ends with exit code 0",
        "✗ no two ADRs have the same number",
        "✓ the name of every ADR file is written in the index",
        "✗ git ignores the files in tmp/",
        "✗ if the first word of [node] install is the name of a runner",
    ] {
        assert!(en.contains(line), "{line}\n{en}");
    }
    assert!(
        !en.contains("が重複していない") && !en.contains("中のファイルを無視する"),
        "{en}"
    );
}

#[test]
fn verbose_shows_the_failing_condition_of_c31_to_c34_in_the_display_language() {
    // `-v` lists the conditions of C32 and C34 with the mark of the result in the display language; a condition that fails
    // has `✗`, and the same line is in English with `en`. Failing examples: a tool of the table that is not declared (C32,
    // a condition of a set known only at run time) and a share outside 0 to 100 (C34). Passing example: the conditions that held
    // keep `✓` on their own lines.
    let tools = package_file("src/agents_harness/harness-tools.toml");
    let scratch = Scratch::new("doctor-c3x-verbose");
    let root = harness_tree(
        &scratch,
        &[
            ("a.sh", "#!/bin/sh\ntrue\n"),
            (C31_DECLARATION, &without_tool(&tools, "shellcheck")),
            (CONFIG, "[linters]\nskip = [\"taplo\"]\n[coverage]\nmin_changed = 101\n"),
        ],
    );
    let run =
        |lang: &str| text(&run_isolated(&root, &["doctor", "-v", "--local"], &[(LANG_ENV, lang.to_string())]).stdout);
    let ja = run("ja");
    assert!(
        ja.contains("✗ shellcheck が .config/mise/conf.d/harness-tools.toml に宣言されている"),
        "{ja}"
    );
    assert!(
        ja.contains("✓ ruff が .config/mise/conf.d/harness-tools.toml に宣言されている"),
        "{ja}"
    );
    assert!(ja.contains("✗ [coverage] min_changed が 0 から 100 までの整数"), "{ja}");
    let en = run("en");
    assert!(
        en.contains("✗ shellcheck is declared in .config/mise/conf.d/harness-tools.toml"),
        "{en}"
    );
    assert!(
        en.contains("✗ [coverage] min_changed is an integer from 0 to 100"),
        "{en}"
    );
    assert!(!en.contains("が 0 から 100 までの整数"), "{en}");
}

/// The clone of `t05_rows` as a path (for the tests that run the command themselves). A README.md is added, so T06 and T07 are in scope too.
fn t05_tree(scratch: &Scratch) -> std::path::PathBuf {
    let files = t05_files(|files| files.push(("README.md".to_string(), "# probe\n".to_string())));
    let borrowed: Vec<(&str, &str)> = files.iter().map(|(rel, body)| (rel.as_str(), body.as_str())).collect();
    harness_tree(scratch, &borrowed)
}
