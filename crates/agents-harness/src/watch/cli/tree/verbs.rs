//! The verbs typed at a server row: `start`, `stop`, `restart`. They are plain function pointers in `dispatch::handler_for`,
//! so they reach the servers through the process-wide runtime (`apply::runtime`).
//!
//! They run on a thread of their own and the screen loop reports the end (`Update::Done`), the same rule as every other blocking handler. `restart` goes through the **same path a
//! pull takes** (`lifecycle::restart`: build, prepare, stop, start), so the two cannot drift apart.

use crate::msg;
use crate::watch::cli::dispatch::ActionContext;
use crate::watch::cli::tree::{apply, lifecycle};
use crate::watch::core::targets::WatchTarget;
use crate::watch::core::types::event::Mark;

/// Runs `verb` on the server `target` names, and says whether it worked.
pub fn server_verb(target: &WatchTarget, verb: &str, context: &ActionContext) -> bool {
    let emit = &context.emit;
    let Some(rt) = apply::runtime() else {
        emit(
            Mark::Warn,
            msg!("watch.verb.no_tree", "clone グループは動いていないので、サーバは無い"),
            None,
        );
        return false;
    };
    let Some(managed) = rt.servers.iter().find(|managed| managed.spec.id == target.id) else {
        emit(
            Mark::Warn,
            msg!("watch.verb.no_server", "サーバ {id} は設定に無い", id = target.id),
            None,
        );
        return false;
    };
    match verb {
        "start" => lifecycle::start(&rt, managed, emit),
        "stop" => lifecycle::stop(managed, emit),
        "restart" => lifecycle::restart(&rt, managed, emit),
        other => {
            emit(
                Mark::Warn,
                msg!(
                    "watch.verb.not_for_servers",
                    "サーバには {verb} を実行できない",
                    verb = other
                ),
                None,
            );
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::watch::core::targets::TargetKind;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_verb_with_no_tree_group_says_so_and_fails() {
        // The process-wide runtime is never set in a unit test, so this is the "clone group off" case: a warning, and a failed end.
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&seen);
        let context = ActionContext {
            emit: Arc::new(move |mark, text, _| sink.lock().unwrap().push((mark, text))),
        };
        let target = WatchTarget {
            key: "server:web".to_string(),
            kind: TargetKind::Server,
            id: "web".to_string(),
            verbs: vec!["restart"],
            note: None,
            pid: None,
            url: None,
            pane: None,
            resume: None,
        };
        assert!(apply::runtime().is_none());
        assert!(!server_verb(&target, "restart", &context));
        assert_eq!(seen.lock().unwrap().len(), 1);
        assert_eq!(seen.lock().unwrap()[0].0, Mark::Warn);
    }
}
