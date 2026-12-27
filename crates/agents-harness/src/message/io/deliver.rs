//! Delivering a session's outbox from outside Codex's sandbox: resolve each entry's `--to`, write the message to the store, and tell the sender when it cannot be delivered
//! (→ docs/decisions/message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける).
//!
//! The entries are the sender's own, claimed by renaming (`outbox::claim_all`), so two runs at once deliver an entry once. What an entry says about its sender is not believed: `from` is the owner of the
//! directory the entry was in, and the body is checked again, since what a sandboxed process wrote is not what `send` checked. An entry that cannot be delivered is answered with a message from `harness` to
//! its sender (`from` is the word `harness`, which no session can have, because identifiers start with `claude-` or `codex-`), carrying the reason in a body made only of the text of the entry's `--to`, quoted.
//! If even that cannot be written, the entry is put back so that the next run tries again.

use std::path::Path;

use super::log::Log;
use super::notify::notify_oldest;
use super::outbox::{self, Claimed};
use super::peers::{Sessions, resolve_to};
use super::salt::salt;
use super::store::Store;
use crate::message::core::body::{check_body, quote};
use crate::message::core::organizer::choose_in_clone;
use crate::message::core::record::Event;
use crate::message::core::schema::{Message, State};
use crate::message::core::target::{Me, Peer};
use crate::message::core::tune::BODY_MAX_BYTES;
use crate::tasks::core::organizer::OUTBOX_TO;
use crate::{msg, msg_in};

/// The sender of the answers `harness` writes.
pub const HARNESS: &str = "harness";

/// How many characters of a `--to` an answer quotes.
const QUOTE_CHARS: usize = 80;

/// Everything delivering needs, besides the sessions reader.
pub struct Delivery<'a> {
    pub outbox: &'a Path,
    pub store: &'a Store,
    pub log: &'a Log,
    pub max_lines: usize,
    pub peers: &'a [Peer],
    pub me: &'a Me,
    /// The root of the repository the session works in, for `worker:<number>`.
    pub root: Option<&'a Path>,
    /// The Organizer's clone of that repository, for the entries addressed to `tasks:organizer` (the reports typed in the sandbox).
    pub organizer_root: Option<&'a Path>,
}

/// What a delivery did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// The ids written to the store as messages to their targets.
    pub delivered: Vec<String>,
    /// The ids that could not be delivered and were answered.
    pub refused: Vec<String>,
}

/// Writes a message and logs it as sent.
fn put(delivery: &Delivery, message: &Message) -> Result<(), String> {
    delivery.store.write(message)?;
    let _ = delivery.log.append(
        &Event::Sent(message.clone()),
        crate::clock::now_ms(),
        delivery.max_lines,
    );
    Ok(())
}

/// What keeping the entries needs: the targets are not looked up, so there are no sessions.
pub struct Waiting<'a> {
    pub outbox: &'a Path,
    pub store: &'a Store,
    pub log: &'a Log,
    pub max_lines: usize,
    pub sender: &'a str,
    pub root: Option<&'a Path>,
}

/// Leaves every entry where it is because the targets cannot be looked up (`why`), and tells the sender once for each that it waits. Nothing else would mention an entry of a session that has no turn
/// with an answering tmux after this one.
pub fn keep(waiting: &Waiting, why: &str) {
    let told = waiting.store.all();
    let lang = waiting
        .root
        .map_or_else(crate::i18n::language::message, crate::i18n::language::message_in);
    for claimed in outbox::claim_all(waiting.outbox, waiting.sender) {
        let _ = std::fs::rename(&claimed.path, claimed.path.with_extension(""));
        let said = |message: &Message| message.from == HARNESS && message.reply_to.as_deref() == Some(&*claimed.id);
        if told.iter().any(said) {
            continue;
        }
        let to = claimed
            .entry
            .as_ref()
            .ok()
            .map_or("?".to_string(), |entry| quote(&entry.to, QUOTE_CHARS));
        let body = msg_in!(
            lang,
            "message.outbox_waiting",
            "送り箱の {id}（宛先 {to}）はまだ届けていない: {why}。送り箱に残してあり、このセッションのターンの終わりにもう一度届ける",
            id = claimed.id,
            to = to,
            why = quote(why, 400)
        );
        let message = Message::pending(
            crate::clock::now_ms(),
            salt(),
            HARNESS.to_string(),
            waiting.sender.to_string(),
            body,
            Some(claimed.id.clone()),
        );
        if waiting.store.write(&message).is_ok() {
            let _ = waiting
                .log
                .append(&Event::Sent(message), crate::clock::now_ms(), waiting.max_lines);
        }
    }
}

/// The answer to the sender of an entry that could not be delivered.
fn answer(delivery: &Delivery, claimed: &Claimed, to: Option<&str>, why: &str) -> Message {
    let now = crate::clock::now_ms();
    // The answer is a message between agents, so it is in the language of the repository the session works in (`[language] message`), not the display language.
    let lang = delivery
        .root
        .map_or_else(crate::i18n::language::message, crate::i18n::language::message_in);
    let body = msg_in!(
        lang,
        "message.outbox_refused",
        "送り箱の {id}（宛先 {to}）を届けられなかった: {why}",
        id = claimed.id,
        to = to.map_or_else(|| "?".to_string(), |to| quote(to, QUOTE_CHARS)),
        why = quote(why, 400)
    );
    Message::pending(
        now,
        salt(),
        HARNESS.to_string(),
        delivery.me.ident.clone(),
        body,
        Some(claimed.id.clone()),
    )
}

/// Why the entry cannot be delivered, or the target it goes to.
fn target_of<'a>(delivery: &'a Delivery, entry: &Message) -> Result<&'a Peer, String> {
    check_body(&entry.body, BODY_MAX_BYTES)?;
    if entry.to == OUTBOX_TO {
        let root = delivery.organizer_root.ok_or_else(|| {
            msg!(
                "message.outbox_no_organizer_root",
                "Organizer の clone を決められない（このセッションの作業するディレクトリがリポジトリの中に無い）"
            )
        })?;
        return choose_in_clone(delivery.peers, root, &delivery.me.ident);
    }
    resolve_to(&entry.to, delivery.peers, delivery.me, delivery.root)
}

/// Delivers every entry in the sender's outbox, then notifies each target of its oldest pending message. An entry that cannot be written anywhere is put back.
pub fn deliver(delivery: &Delivery, sessions: &mut Sessions) -> Done {
    let mut done = Done::default();
    let mut targets: Vec<Peer> = Vec::new();
    for claimed in outbox::claim_all(delivery.outbox, &delivery.me.ident) {
        let verdict = match &claimed.entry {
            Ok(entry) => target_of(delivery, entry).map(|target| (entry, target.clone())),
            Err(why) => Err(why.clone()),
        };
        let written = match verdict {
            Ok((entry, target)) => {
                let message = Message {
                    id: entry.id.clone(),
                    from: delivery.me.ident.clone(),
                    to: target.ident.clone(),
                    body: entry.body.clone(),
                    sent_at: entry.sent_at.clone(),
                    reply_to: entry.reply_to.clone(),
                    state: State::Pending,
                    read_at: None,
                };
                // An entry delivered before and not yet removed (an interrupted run) is not written again: that would turn a message already notified back into a pending one.
                let result = if delivery.store.read(&entry.id).is_some() {
                    Ok(())
                } else {
                    put(delivery, &message)
                };
                if result.is_ok() {
                    done.delivered.push(claimed.id.clone());
                    if !targets.iter().any(|known| known.ident == target.ident) {
                        targets.push(target);
                    }
                }
                result
            }
            Err(why) => {
                let to = claimed.entry.as_ref().ok().map(|entry| entry.to.clone());
                let reply = answer(delivery, &claimed, to.as_deref(), &why);
                let result = put(delivery, &reply);
                if result.is_ok() {
                    done.refused.push(claimed.id.clone());
                }
                result
            }
        };
        if written.is_ok() {
            let _ = std::fs::remove_file(&claimed.path);
        } else {
            let _ = std::fs::rename(&claimed.path, claimed.path.with_extension(""));
        }
    }
    for target in &targets {
        let _ = notify_oldest(delivery.store, delivery.log, delivery.max_lines, sessions, target);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::core::schema::Via;
    use crate::tempdir::TempDir;
    use std::fs;

    fn peer(ident: &str, role: Option<&str>, session: &str) -> Peer {
        let (agent, id) = ident.split_once('-').unwrap();
        Peer {
            ident: ident.to_string(),
            agent: agent.to_string(),
            session_id: id.to_string(),
            pid: 1,
            pane: Some("%1".to_string()),
            tmux_session: Some(session.to_string()),
            role: role.map(str::to_string),
            cwd: "/clones/repo2".to_string(),
            status: crate::session_status::Status::Idle,
            status_at_ms: None,
        }
    }

    fn entry(id: &str, to: &str, body: &str) -> Message {
        Message {
            id: id.to_string(),
            from: "codex-forged".into(),
            to: to.to_string(),
            body: body.to_string(),
            sent_at: "2026-11-02T00:00:00.000Z".into(),
            reply_to: None,
            state: State::Pending,
            read_at: None,
        }
    }

    struct Setup {
        _scratch: TempDir,
        outbox: std::path::PathBuf,
        store: Store,
        log: Log,
    }

    fn setup() -> Setup {
        let scratch = TempDir::new("message-deliver-").unwrap();
        let outbox = scratch.path.join("agents-harness-1000/outbox");
        let store = Store::at(&scratch.path.join("m"));
        store.prepare().unwrap();
        let log = Log::in_dir(store.dir());
        Setup {
            _scratch: scratch,
            outbox,
            store,
            log,
        }
    }

    #[test]
    fn an_entry_is_delivered_from_the_directory_owner_and_one_that_cannot_be_is_answered_by_harness() {
        // Passing: `organizer` resolves in the sender's tmux session, and the message is written to the store with the directory's owner as `from` (the entry says otherwise). Failing: a `--to` that names
        // nobody, a body with a control character, and a file that is not an entry each come back as a message from `harness` to the sender, with the entry's id as `replyTo`.
        let s = setup();
        let me = Me {
            ident: "codex-019a".into(),
            tmux_session: Some("main".into()),
        };
        let peers = [
            peer("claude-aaaa1111", Some("organizer"), "main"),
            peer("codex-019a", None, "main"),
        ];
        let ok = entry("m-1-12345678", "organizer", "完了");
        let nobody = entry("m-2-12345678", "claude-ffffffff", "宛先が居ない");
        let control = entry("m-3-12345678", "organizer", "a\u{1b}[31m");
        outbox::write(&s.outbox, "codex-019a", &ok).unwrap();
        outbox::write(&s.outbox, "codex-019a", &nobody).unwrap();
        outbox::write(&s.outbox, "codex-019a", &control).unwrap();
        fs::write(s.outbox.join("codex-019a/m-4-12345678.json"), "not json").unwrap();
        let delivery = Delivery {
            outbox: &s.outbox,
            store: &s.store,
            log: &s.log,
            max_lines: 100,
            peers: &peers,
            me: &me,
            root: None,
            organizer_root: None,
        };
        let done = deliver(&delivery, &mut Sessions::without_homes());
        assert_eq!(done.delivered, ["m-1-12345678"]);
        assert_eq!(done.refused, ["m-2-12345678", "m-3-12345678", "m-4-12345678"]);
        let stored = s.store.read("m-1-12345678").unwrap();
        assert_eq!(
            (stored.from.as_str(), stored.to.as_str()),
            ("codex-019a", "claude-aaaa1111")
        );
        let answers: Vec<Message> = s
            .store
            .all()
            .into_iter()
            .filter(|message| message.from == HARNESS)
            .collect();
        assert_eq!(answers.len(), 3);
        for answer in &answers {
            assert_eq!(answer.to, "codex-019a");
            assert!(check_body(&answer.body, BODY_MAX_BYTES).is_ok(), "{}", answer.body);
            assert!(answer.reply_to.as_deref().is_some_and(|id| id.ends_with("-12345678")));
        }
        assert!(
            answers.iter().any(|answer| answer.body.contains("claude-ffffffff")),
            "{answers:?}"
        );
        // Every entry was taken out, and a second delivery has nothing to do.
        let left: Vec<String> = fs::read_dir(s.outbox.join("codex-019a"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(deliver(&delivery, &mut Sessions::without_homes()), Done::default());
    }

    // The answer `harness` sends back is a message between agents: English when the repository writes no `[language] message` (the display language of a unit test is Japanese), and Japanese
    // when it writes `ja`. Failing example: the answer follows the display language or ignores the repository the session works in.
    #[test]
    fn the_answer_is_in_the_message_language_of_the_repository_the_session_works_in() {
        let s = setup();
        let me = Me {
            ident: "codex-019a".into(),
            tmux_session: Some("main".into()),
        };
        let peers: [Peer; 0] = [];
        let claimed = Claimed {
            id: "m-1-12345678".into(),
            path: std::path::PathBuf::new(),
            entry: Err("x".into()),
        };
        let scratch = TempDir::new("message-deliver-lang-").unwrap();
        let ja_root = scratch.path.join("ja");
        fs::create_dir_all(ja_root.join(".config")).unwrap();
        fs::write(
            ja_root.join(".config/agent-harness.toml"),
            "[language]\nmessage = \"ja\"\n",
        )
        .unwrap();
        let plain_root = scratch.path.join("plain");
        fs::create_dir_all(&plain_root).unwrap();
        let said = |root: &std::path::Path| {
            let delivery = Delivery {
                outbox: &s.outbox,
                store: &s.store,
                log: &s.log,
                max_lines: 100,
                peers: &peers,
                me: &me,
                root: Some(root),
                organizer_root: None,
            };
            answer(&delivery, &claimed, Some("organizer"), "宛先が居ない").body
        };
        let english = said(&plain_root);
        assert!(
            english.starts_with("could not deliver outbox entry m-1-12345678"),
            "{english}"
        );
        let japanese = said(&ja_root);
        assert!(
            japanese.starts_with("送り箱の m-1-12345678（宛先 organizer）を届けられなかった"),
            "{japanese}"
        );
    }

    #[test]
    fn an_entry_delivered_before_is_not_written_again_and_a_worker_name_resolves_from_the_given_root() {
        let s = setup();
        let me = Me {
            ident: "codex-019a".into(),
            tmux_session: Some("main".into()),
        };
        let peers = [peer("claude-aaaa1111", Some("worker"), "main")];
        let delivery = |root: Option<&'static Path>| Delivery {
            outbox: &s.outbox,
            store: &s.store,
            log: &s.log,
            max_lines: 100,
            peers: &peers,
            me: &me,
            root,
            organizer_root: None,
        };
        // Failing: `worker:2` with no root cannot be resolved (it is answered). Passing: with the Organizer's clone as the root, `/clones/repo` + `2` is where the worker works.
        outbox::write(&s.outbox, "codex-019a", &entry("m-1-12345678", "worker:2", "x")).unwrap();
        let none = deliver(&delivery(None), &mut Sessions::without_homes());
        assert_eq!((none.delivered.len(), none.refused.len()), (0, 1));
        outbox::write(&s.outbox, "codex-019a", &entry("m-2-12345678", "worker:2", "y")).unwrap();
        let some = deliver(
            &delivery(Some(Path::new("/clones/repo"))),
            &mut Sessions::without_homes(),
        );
        assert_eq!(some.delivered, ["m-2-12345678"]);
        // The entry delivered once and left behind by an interrupted run is only removed: the message already notified stays so.
        let mut sent = s.store.read("m-2-12345678").unwrap();
        sent.state = State::Notified {
            at: "t".into(),
            via: Via::Pane,
        };
        s.store.write(&sent).unwrap();
        outbox::write(&s.outbox, "codex-019a", &entry("m-2-12345678", "worker:2", "y")).unwrap();
        deliver(
            &delivery(Some(Path::new("/clones/repo"))),
            &mut Sessions::without_homes(),
        );
        assert_eq!(s.store.read("m-2-12345678").unwrap().state, sent.state);
    }

    #[test]
    fn an_entry_that_cannot_be_written_anywhere_is_put_back_for_the_next_run() {
        // Failing: the store directory is gone (read-only). Passing: the entry is back under its own name, so the next run delivers it.
        let s = setup();
        let me = Me {
            ident: "codex-019a".into(),
            tmux_session: Some("main".into()),
        };
        let peers = [peer("claude-aaaa1111", Some("organizer"), "main")];
        outbox::write(&s.outbox, "codex-019a", &entry("m-1-12345678", "organizer", "x")).unwrap();
        fs::remove_dir_all(s.store.dir()).unwrap();
        fs::write(s.store.dir(), "a file where the directory was").unwrap();
        let delivery = Delivery {
            outbox: &s.outbox,
            store: &s.store,
            log: &s.log,
            max_lines: 100,
            peers: &peers,
            me: &me,
            root: None,
            organizer_root: None,
        };
        assert_eq!(deliver(&delivery, &mut Sessions::without_homes()), Done::default());
        assert!(s.outbox.join("codex-019a/m-1-12345678.json").exists());
    }

    #[test]
    fn a_report_left_for_the_tasks_organizer_goes_to_the_session_in_the_organizers_clone_and_to_no_one_else() {
        let s = setup();
        let me = Me {
            ident: "codex-019a".into(),
            tmux_session: Some("main".into()),
        };
        // A pane started by hand has no role; it runs at the Organizer's clone. Another repository's Organizer has the role but is elsewhere.
        let mut at_root = peer("claude-aaaa1111", None, "main");
        at_root.cwd = "/clones/repo".to_string();
        let mut elsewhere = peer("claude-bbbb2222", Some("organizer"), "main");
        elsewhere.cwd = "/clones/other".to_string();
        let peers = [at_root, elsewhere];
        let delivery = |organizer_root: Option<&'static Path>| Delivery {
            outbox: &s.outbox,
            store: &s.store,
            log: &s.log,
            max_lines: 100,
            peers: &peers,
            me: &me,
            root: None,
            organizer_root,
        };
        // Failing: with no Organizer's clone the entry is answered, and `organizer` still means the session with the role, which here is the other repository's.
        outbox::write(&s.outbox, "codex-019a", &entry("m-1-12345678", OUTBOX_TO, "報告")).unwrap();
        let none = deliver(&delivery(None), &mut Sessions::without_homes());
        assert_eq!((none.delivered.len(), none.refused.len()), (0, 1));
        outbox::write(&s.outbox, "codex-019a", &entry("m-2-12345678", "organizer", "報告")).unwrap();
        let by_role = deliver(&delivery(None), &mut Sessions::without_homes());
        assert_eq!(s.store.read("m-2-12345678").unwrap().to, "claude-bbbb2222");
        assert_eq!(by_role.delivered, ["m-2-12345678"]);
        // Passing: with the Organizer's clone, the session at its root gets it, and the one with the role elsewhere does not.
        outbox::write(&s.outbox, "codex-019a", &entry("m-3-12345678", OUTBOX_TO, "報告")).unwrap();
        let done = deliver(
            &delivery(Some(Path::new("/clones/repo"))),
            &mut Sessions::without_homes(),
        );
        assert_eq!(done.delivered, ["m-3-12345678"]);
        assert_eq!(s.store.read("m-3-12345678").unwrap().to, "claude-aaaa1111");
        // Failing: an Organizer's clone with no session in it.
        outbox::write(&s.outbox, "codex-019a", &entry("m-4-12345678", OUTBOX_TO, "報告")).unwrap();
        let empty = deliver(
            &delivery(Some(Path::new("/clones/empty"))),
            &mut Sessions::without_homes(),
        );
        assert_eq!((empty.delivered.len(), empty.refused.len()), (0, 1));
    }

    #[test]
    fn an_entry_that_waits_for_tmux_stays_and_its_sender_is_told_once() {
        let at = setup();
        outbox::write(&at.outbox, "codex-me", &entry("m-1-aaaaaaaa", "organizer", "hello")).unwrap();
        let waiting = Waiting {
            outbox: &at.outbox,
            store: &at.store,
            log: &at.log,
            max_lines: 100,
            sender: "codex-me",
            root: None,
        };
        keep(&waiting, "tmux did not answer");
        keep(&waiting, "tmux did not answer");
        let said = at.store.all();
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!((said[0].from.as_str(), said[0].to.as_str()), (HARNESS, "codex-me"));
        assert_eq!(said[0].reply_to.as_deref(), Some("m-1-aaaaaaaa"));
        assert!(said[0].body.contains("tmux did not answer"), "{}", said[0].body);
        // The entry is still there to be delivered.
        let left = outbox::claim_all(&at.outbox, "codex-me");
        assert_eq!(
            left.iter().map(|claimed| claimed.id.as_str()).collect::<Vec<_>>(),
            ["m-1-aaaaaaaa"]
        );
    }
}
