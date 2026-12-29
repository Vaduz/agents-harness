//! T16: whether the socket in `TMUX` reaches the tmux server that started this session.

use crate::agents::doctor::conditions::words::Arg;
use std::path::PathBuf;

use crate::agents::doctor::common::cell::note_not_checked;
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Exc, Per, Reach as WhenReached, fixed_pass};
use crate::agents::doctor::row::{Row, skipped};
use crate::here;
use crate::pyjson::value::Json as J;
use crate::tmux_server::{self, Reach, Standing};
use crate::{msg, msg_in};

fn unreadable_reason(lang: crate::i18n::Lang, _: &str) -> String {
    msg_in!(
        lang,
        "doctor.t16.cond.unreadable",
        "TMUX のソケットの接続先を、ここからは確認できない（tmux もソケットも使えない。sandbox の中など）"
    )
}

/// The condition of the invocation cell: what the socket in `TMUX` reaches could be looked at. A different server, or no server, is a note and not a
/// failure: it is a fact about the machine's tmux servers, not a defect of the clone, and it must not stop a commit or a Release made in that pane.
static REACH_READ: Decl = Decl {
    id: "socket.examined",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.t16.cond.examined",
            "TMUX のソケットの接続先のサーバ（または、接続できないこと）を確認できる（食い違いは注で示し、fail にしない）"
        )
    },
    exceptions: &[Exc {
        name: "unreadable",
        outcome: Outcome::NotChecked,
        arg: Arg::Reason,
        reason: unreadable_reason,
    }],
    reach: WhenReached::Always,
};

// The check reads the process's own environment, so the settings and the installed cell have nothing to check.
static CONFIGURED_FIXED: Decl = fixed_pass("configured.fixed", "configured", &[]);
static INSTALLED_FIXED: Decl = fixed_pass("installed.fixed", "installed", &[]);

/// The declarations of T16, in the order they are shown.
pub static DECLS: &[&Decl] = &[&CONFIGURED_FIXED, &INSTALLED_FIXED, &REACH_READ];

/// The conditions and the note, from the facts. Pure, so the table of cases can cover every standing without a tmux server.
/// `found` is the sockets that reach the server that started the session (only looked up when the standing is not `Fine`).
fn judge(tmux_env: &str, reach: &Reach, running: bool, found: &[PathBuf], role: &str) -> (Conds, Option<String>) {
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED_FIXED, "", true);
    conds.check(&INSTALLED_FIXED, "", true);
    if *reach == Reach::Unknown {
        conds.put_exc(&REACH_READ, "", "unreadable", "");
        return (conds, None);
    }
    conds.check(&REACH_READ, "", true);
    let standing = tmux_server::standing(tmux_env, reach, running);
    (conds, tmux_server::sentence(&standing, found, role))
}

fn reach_json(reach: &Reach) -> J {
    match reach {
        Reach::Pid(pid) => J::from(pid.as_str()),
        Reach::Gone => J::from("gone"),
        Reach::Unknown => J::Null,
    }
}

/// T16: whether the session that runs doctor is in a tmux pane whose `TMUX` still reaches the server that started it. It reads only (it connects to the socket, runs
/// `tmux display-message` and reads `/proc`). Outside a tmux pane it is `skipped`.
pub fn check_t16() -> Vec<Row> {
    let origin = here!("check_t16");
    let tmux_env = std::env::var("TMUX").unwrap_or_default();
    let Some((socket, started)) = tmux_server::parse_tmux_env(&tmux_env) else {
        return vec![skipped(
            "T16",
            &msg!(
                "doctor.t16.not_in_tmux",
                "tmux のペインの中ではない（TMUX が無いか、読めない）"
            ),
            None,
            origin,
        )];
    };
    let reach = tmux_server::reach(socket);
    let running = tmux_server::is_server(started);
    let found = match tmux_server::standing(&tmux_env, &reach, running) {
        Standing::Fine => Vec::new(),
        Standing::Other { .. } | Standing::Lost { .. } => tmux_server::reaching_paths(socket, started),
    };
    let (conds, note) = judge(&tmux_env, &reach, running, &found, &tmux_server::current_role());
    let mut evidence = J::obj();
    evidence
        .set("socket", socket)
        .set("startedBy", started)
        .set("reached", reach_json(&reach))
        .set("startedIsRunning", running)
        .set(
            "reachingPaths",
            J::Array(
                found
                    .iter()
                    .map(|path| J::from(path.display().to_string().as_str()))
                    .collect(),
            ),
        );
    if reach == Reach::Unknown {
        note_not_checked(
            &mut evidence,
            "invocation",
            unreadable_reason(crate::i18n::language::current(), ""),
        );
    }
    vec![
        Row::new("T16", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(note.unwrap_or_default()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::row::{PASS, UNCHECKED};

    const ENV: &str = "/tmp/tmux-1000/default,7046,0";

    fn cells(conds: &Conds) -> [crate::agents::doctor::row::Verdict; 3] {
        [
            conds.verdict("configured"),
            conds.verdict("installed"),
            conds.verdict("invocation"),
        ]
    }

    #[test]
    fn a_different_server_and_a_lost_one_are_a_note_on_a_pass() {
        let other = Reach::Pid("1100".into());
        // Failing examples: the socket reaches another server; the socket is gone and the server runs.
        for (reach, running, want) in [(&other, true, "1100"), (&Reach::Gone, true, "7046")] {
            let (conds, note) = judge(
                ENV,
                reach,
                running,
                &[PathBuf::from("/tmp/tmux-1000/agents-harness")],
                "",
            );
            assert!(!note.as_deref().unwrap_or("").contains("Organizer"));
            assert_eq!(cells(&conds), [PASS, PASS, PASS]);
            let note = note.expect("there is a note");
            // A Worker is sent to the Organizer; an Organizer and a session with no role are not.
            let (_, worker) = judge(ENV, reach, running, &[], "worker");
            assert!(worker.is_some_and(|text| text.ends_with("。必要なら Organizer に頼む")));
            assert!(
                note.contains(want) && note.contains("/tmp/tmux-1000/agents-harness"),
                "{note}"
            );
        }
    }

    #[test]
    fn the_same_server_and_what_cannot_be_read_say_nothing() {
        // Passing examples: the same server; no server and the one that started the session is not running (nothing to point at).
        for (reach, running) in [(Reach::Pid("7046".into()), true), (Reach::Gone, false)] {
            let (conds, note) = judge(ENV, &reach, running, &[], "worker");
            assert_eq!(cells(&conds), [PASS, PASS, PASS]);
            assert_eq!(note, None);
        }
        // Where tmux or the socket cannot be used, the invocation cell is not checked, with no note.
        let (conds, note) = judge(ENV, &Reach::Unknown, true, &[], "worker");
        assert_eq!(cells(&conds), [PASS, PASS, UNCHECKED]);
        assert_eq!(note, None);
    }
}
