use super::*;
use crate::phases::core::spec::parse;

fn settings(text: &str) -> Settings {
    let table: toml::Table = text.parse().unwrap();
    parse(table.get("phase").and_then(|value| value.as_table()).unwrap())
}

#[test]
fn every_phase_is_listed_with_its_commands_or_that_it_has_none() {
    let shown = lines(
        &settings(
            "[[phase.task_accept]]\nlabel = \"clean\"\ncommand = \"cargo\"\nargs = [\"clean\"]\nrequired = true\n",
        ),
        None,
    );
    let text = shown.join("\n");
    for phase in ["worker_add", "worker_remove", "task_accept", "session_start"] {
        assert!(text.contains(&format!("{phase}: ")), "{phase}");
    }
    assert!(text.contains("clean: cargo clean（タイムアウト 600 秒。失敗したら元の操作を止める）"));
    // Three phases have no command and say so; the one with a command does not.
    assert_eq!(text.matches("コマンドは無い").count(), 3);
}

#[test]
fn a_problem_and_a_working_tree_that_differs_from_head_are_told() {
    let shown = lines(
        &settings("[[phase.worker_add]]\nlabel = \"x\"\n"),
        Some("設定が違う".to_string()),
    )
    .join("\n");
    assert!(shown.contains("設定の誤り: worker_add の 1 番目を除いた: command が無い"));
    assert!(shown.contains("設定が違う。実行するのは HEAD"));
    assert!(
        !lines(&settings("[[phase.worker_add]]\ncommand = \"a\"\n"), None)
            .join("\n")
            .contains("設定の誤り")
    );
}
