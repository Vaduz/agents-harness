//! `harness sessions [--json]`: prints the live agent sessions and ends. It only reads, so the permission rule that delivers it can be allowed.
//!
//! The list is what the sessions reader (`watch::io::sessions`) finds, the same reader the dashboard's screen runs, so the two never disagree about which sessions are alive
//! (→ docs/watch-design.md#範囲と構成). The JSON form is an object with the list under `sessions`, so that fields beside the list can be added without breaking a reader.

use crate::external_text;
use crate::msg;
use crate::watch::core::types::session::AgentSessionRow;
use crate::watch::io::sessions::SessionsReader;

/// The text of `harness sessions --help`.
pub fn description() -> String {
    msg!(
        "sessions.help",
        "このマシンで動いているエージェント（Claude・Codex）のセッションの一覧を表示して終了する。

    harness sessions            人が読む表
    harness sessions --json     機械が読む JSON（キー sessions に一覧を持つ object）

表示するもの:
- ペイン・cwd・会話の id・resume の行・状態・モデル・コンテキストのトークン・バージョン。
- pid の末尾の * は、このコマンドを実行したセッション自身。
- role は AGENT_ROLE の値。ハーネスが起動したペインだけが持つ。
- JSON の identifier は、harness message の宛先に指定できる識別子（<claude か codex>-<会話の id>）。会話の id を読めない行は null。

読むもの:
- ps、tmux list-panes、/proc、~/.claude、~/.codex。
- ss -x（Codex のターミナルと daemon の両方が動いているときだけ）。
- Codex の行のバージョンは、動いている実行ファイル（/proc/<pid>/exe）を --version 付きで実行して読む（プロセスごとに 1 回）。

送信も更新もしない。/proc が無い OS（macOS）では、Codex の行、記録の無い Claude の行、role は表示されない。

Organizer は、ListAgents の補助として使う。

オプション:
    --json        JSON で出力する
    -h, --help    この説明を表示する

終了コード:
    0  表示した
    2  引数の誤り

詳しくはハーネスのリポジトリの {ref:docs/dashboard.md#セッションの行} を参照。"
    )
}

/// The JSON document for these sessions.
pub fn to_json(rows: &[AgentSessionRow]) -> serde_json::Value {
    serde_json::json!({ "sessions": rows.iter().map(AgentSessionRow::to_json).collect::<Vec<_>>() })
}

/// The lines for a person: a header, then one tab-separated row per session (so `column -t` aligns it), with `-` for what is not known.
fn to_text(rows: &[AgentSessionRow]) -> String {
    if rows.is_empty() {
        return msg!("sessions.none", "動いているセッションは無い");
    }
    let or_dash = |value: Option<&str>| value.filter(|value| !value.is_empty()).unwrap_or("-").to_string();
    let mut lines = vec![msg!(
        "sessions.columns",
        "PID\t種類\t役割\t状態\tペイン\tモデル\tコンテキスト\tバージョン\tclone\t会話の id\tディレクトリ\tresume"
    )];
    for row in rows {
        lines.push(
            [
                format!("{}{}", row.pid, if row.is_self { "*" } else { "" }),
                row.agent.clone(),
                or_dash(row.role.as_deref()),
                row.status.to_string(),
                or_dash(row.pane.as_deref()),
                or_dash(row.model.as_deref()),
                row.context_tokens
                    .map_or_else(|| "-".to_string(), |tokens| tokens.to_string()),
                or_dash(row.version.as_deref()),
                row.tree.clone(),
                or_dash(row.session_id.as_deref()),
                or_dash(Some(row.cwd.as_str())),
                or_dash(row.resume.as_deref()),
            ]
            .map(|column| external_text::one_line(&column))
            .join("\t"),
        );
    }
    lines.join("\n")
}

/// Runs the subcommand.
pub fn main(args: &[String]) -> i32 {
    let mut json = false;
    for arg in args {
        match arg.as_str() {
            "--json" => json = true,
            other => {
                eprintln!(
                    "{}",
                    msg!(
                        "sessions.unknown_arg",
                        "知らない引数: {arg}（使えるフラグは harness sessions --help）",
                        arg = other
                    )
                );
                return 2;
            }
        }
    }
    let now_ms = crate::clock::now_ms();
    let rows = SessionsReader::from_env().read(now_ms, std::process::id());
    if json {
        println!("{}", serde_json::to_string_pretty(&to_json(&rows)).unwrap_or_default());
    } else {
        println!("{}", to_text(&rows));
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::watch::core::sessions::claude::{RowExtra, to_session_row};

    fn row(pid: u32, change: impl FnOnce(&mut AgentSessionRow)) -> AgentSessionRow {
        let mut record = crate::test_support::session_record();
        record.pid = pid;
        let mut row = to_session_row(&record, 0, RowExtra::default());
        change(&mut row);
        row
    }

    #[test]
    fn an_empty_list_is_an_object_with_an_empty_array() {
        assert_eq!(to_json(&[]), serde_json::json!({ "sessions": [] }));
    }

    #[test]
    fn the_text_has_a_header_and_one_tab_separated_row_per_session_with_dashes_for_the_unknown() {
        let text = to_text(&[
            row(7, |row| {
                row.is_self = true;
                row.role = Some("worker".to_string());
                row.pane = Some("%3".to_string());
                row.context_tokens = Some(1200);
                row.resume = Some("claude --resume sid".to_string());
            }),
            row(8, |_| {}),
        ]);
        let lines: Vec<Vec<&str>> = text.lines().map(|line| line.split('\t').collect()).collect();
        assert_eq!(lines.len(), 3);
        // Every line has the same number of columns, so the header and the rows line up.
        assert!(lines.iter().all(|columns| columns.len() == lines[0].len()), "{lines:?}");
        assert_eq!(
            lines[1],
            [
                "7*",
                "claude",
                "worker",
                "idle",
                "%3",
                "-",
                "1200",
                "-",
                "site",
                "sid",
                "/work/site",
                "claude --resume sid"
            ]
        );
        assert_eq!(
            lines[2],
            [
                "8",
                "claude",
                "-",
                "idle",
                "-",
                "-",
                "-",
                "-",
                "site",
                "sid",
                "/work/site",
                "-"
            ]
        );
    }

    #[test]
    fn the_text_carries_nothing_a_terminal_would_act_on() {
        // Failing example: a conceal sequence, a newline, a C1 control and a title sequence in what a session says about itself. The row stays one line of
        // the same columns. Passing example: Japanese stays.
        let text = to_text(&[row(7, |row| {
            row.tree = "a\u{1b}[8mb\nc\u{9b}d\te".to_string();
            row.cwd = "/w/\u{1b}]0;t\u{7}担当".to_string();
        })]);
        let lines: Vec<Vec<&str>> = text.lines().map(|line| line.split('\t').collect()).collect();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(lines[1].len(), lines[0].len(), "{lines:?}");
        assert!(
            lines[1].contains(&"ab cd e") && lines[1].contains(&"/w/担当"),
            "{lines:?}"
        );
    }
}
