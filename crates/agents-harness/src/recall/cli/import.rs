//! The verb `import` of `harness recall`: what it asks of the import, and what it prints (→ docs/decisions/recall.md#前から在る会話の記録は手で取り込む).

use serde_json::{Value, json};

use super::out::plain;
use crate::clock::now_ms;
use crate::clone_place::Here;
use crate::message::io::dirs::Dirs;
use crate::msg;
use crate::recall::core::item::Who;
use crate::recall::io::import::{Options, Report, Side, run};
use crate::recall::io::settings::Settings;
use crate::stats::io::transcripts::Transcripts;

fn side_json(side: &Side) -> Value {
    let who: serde_json::Map<String, Value> = Who::ALL
        .iter()
        .zip(side.who)
        .map(|(who, count)| (who.word().to_string(), json!(count)))
        .collect();
    json!({
        "scanned": side.scanned,
        "sessions": {"new": side.new, "continued": side.continued, "unchanged": side.unchanged},
        "items": side.items, "who": who, "read_bytes": side.read,
        "skipped": {"other": side.other, "subagent": side.subagent, "old": side.old, "busy": side.busy},
        "failures": side.failures.iter().map(|(ident, reason)| json!({"ident": ident, "reason": reason})).collect::<Vec<_>>(),
    })
}

/// The report as JSON.
pub fn report_json(report: &Report, check: bool, repository: &str) -> Value {
    let agents: serde_json::Map<String, Value> = report
        .sides
        .iter()
        .map(|(agent, side)| ((*agent).to_string(), side_json(side)))
        .collect();
    let mut value = json!({"check": check, "repository": repository, "clones": report.clones, "agents": agents});
    // The keys are there only where another repository used the path, so the report is otherwise what it always was.
    if report.reused_path {
        value["otherRepository"] = json!(report.sides.iter().map(|(_, side)| side.theirs).sum::<usize>());
    }
    value
}

/// The report as text for a person: a line for the whole, then, for each agent, what was taken and what was left.
pub fn report_text(report: &Report, check: bool, repository: &str) -> String {
    let mode = if check {
        msg!("recall.import_mode_check", "数えただけ（--check。何も書いていない）")
    } else {
        msg!("recall.import_mode_done", "インポートした")
    };
    let mut out = vec![msg!(
        "recall.import_head",
        "{mode}: リポジトリ {repository}・比較した clone {clones} 個",
        mode = mode,
        repository = repository,
        clones = report.clones
    )];
    for (agent, side) in &report.sides {
        let sessions = side.new + side.continued + side.unchanged;
        out.push(msg!(
            "recall.import_side",
            "{agent}: 見た記録 {scanned} 個・セッション {sessions} 個（新しい {new}・続き {continued}・変わらない {unchanged}）・件 {items}（user {user}・notice {notice}・agent {speaker}・command {command}）・読んだ記録 {read} バイト",
            agent = agent,
            scanned = side.scanned,
            sessions = sessions,
            new = side.new,
            continued = side.continued,
            unchanged = side.unchanged,
            items = side.items,
            user = side.who[0],
            notice = side.who[1],
            speaker = side.who[2],
            command = side.who[3],
            read = side.read
        ));
        out.push(msg!(
            "recall.import_skipped",
            "  インポートしなかった: ほかの場所で作業した（作業した場所が分からない記録を含む）{other}・subagent {subagent}・残す期間より古い {old}・別の回収が持っていた {busy}・失敗 {failed}",
            other = side.other,
            subagent = side.subagent,
            old = side.old,
            busy = side.busy,
            failed = side.failures.len()
        ));
        for (ident, reason) in &side.failures {
            out.push(msg!(
                "recall.import_failure",
                "  失敗 {ident}: {reason}",
                ident = ident,
                reason = reason
            ));
        }
    }
    if report.reused_path {
        out.push(msg!(
            "recall.import_reused_path",
            "このパスは前に別のリポジトリが使っていた。そのリポジトリの記録にある会話 {count} 個はインポートしなかった。記録に無い会話は区別できないので、インポートに含まれることがある",
            count = report.sides.iter().map(|(_, side)| side.theirs).sum::<usize>()
        ));
    }
    if check {
        out.push(msg!(
            "recall.import_hint",
            "インポートするには、--check を付けずに実行する（実行するたびに、続きだけをインポートする）"
        ));
    }
    plain(&out.join("\n"))
}

/// Runs the verb. The setting is looked at first: with the keeping turned off nothing is taken in, and the reason is printed.
pub fn import(dirs: &Dirs, here: &Here, settings: Settings, check: bool, agent: Option<&str>, json: bool) -> i32 {
    if !settings.enabled {
        eprintln!(
            "{}",
            msg!(
                "recall.import_off",
                "保管は止めてある（[recall] enabled = false）ので、インポートしなかった"
            )
        );
        return 1;
    }
    let options = Options {
        check,
        agents: agent.map(str::to_string).into_iter().collect(),
    };
    match run(dirs, here, settings, &options, &Transcripts::of_this_user(), now_ms()) {
        Ok(report) => {
            if json {
                println!("{}", report_json(&report, check, &here.repo));
            } else {
                println!("{}", report_text(&report, check, &here.repo));
            }
            i32::from(report.sides.iter().any(|(_, side)| !side.failures.is_empty()))
        }
        Err(reason) => {
            eprintln!("{reason}");
            1
        }
    }
}
