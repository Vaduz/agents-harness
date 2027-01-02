//! Decision table for the `session-start` hook.

use crate::common::{self, ClosedMise, DerivedTree, LANG_ENV, Scratch, git_tree, write};
use crate::{SESSION, body, context, run_hook, start};
use serde_json::json;
use std::fs;
use std::os::unix::net::UnixListener;
use std::path::Path;

#[test]
fn start_lists_dirty_paths_and_peers() {
    let scratch = Scratch::new("start-dirty");
    let root = git_tree(&scratch, &[("a.txt", "a\n")]);
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    write(
        &root,
        ".config/agent-harness.toml",
        "[advisory]\nnoise_prefixes = [\"dist/\"]\n",
    );
    for index in 0..13 {
        write(&root, &format!("new-{index:02}.txt"), "x\n");
    }
    write(&root, "dist/out.js", "x\n");
    let done = start(&root, &[]);
    let got = context(&done);
    assert!(
        got.starts_with(
            "セッションの開始の時点で、ワーキングツリーに commit していない変更がある（パイプラインの出力を除く）: "
        ),
        "{got}"
    );
    assert!(
        got.contains("（ほか 2 件）"),
        "only 12 of the 13 new files and the settings file are listed: {got}"
    );
    assert!(!got.contains("dist/"), "noise_prefixes were counted: {got}");
    // Other live sessions (only sockets that respond are counted).
    let runtime = root.parent().unwrap().join("runtime/cc-socks");
    fs::create_dir_all(&runtime).unwrap();
    let _first = UnixListener::bind(runtime.join("1.sock")).unwrap();
    let _second = UnixListener::bind(runtime.join("2.sock")).unwrap();
    fs::write(runtime.join("3.sock"), "").unwrap();
    let got = context(&start(&root, &[]));
    assert!(
        got.starts_with("このマシンで Claude Code のセッションが 2 個動いている（このセッションを含む）。"),
        "{got}"
    );
}

// Without `XDG_RUNTIME_DIR` (an empty one is not given), the sessions are the ones the records of the Claude home name.
// The sockets of `runtime/cc-socks` are not looked for.
#[test]
fn start_counts_the_sessions_of_the_records_without_a_runtime_directory() {
    let scratch = Scratch::new("start-records");
    let root = git_tree(&scratch, &[("a.txt", "a\n")]);
    // `run_hook` gives the directory of the clone's parent as `HOME`.
    let home = root.parent().unwrap();
    let sessions = home.join(".claude/sessions");
    fs::create_dir_all(&sessions).unwrap();
    let sockets = home.join("s");
    fs::create_dir_all(&sockets).unwrap();
    let mut listening = Vec::new();
    for name in ["1", "2"] {
        let socket = sockets.join(format!("{name}.sock"));
        listening.push(UnixListener::bind(&socket).unwrap());
        let record = serde_json::json!({
            "pid": std::process::id(),
            "sessionId": name,
            "messagingSocketPath": socket.to_str(),
        });
        fs::write(sessions.join(format!("{name}.json")), record.to_string()).unwrap();
    }
    let got = context(&start(&root, &[("XDG_RUNTIME_DIR", String::new())]));
    assert!(
        got.contains("このマシンで Claude Code のセッションが 2 個動いている（このセッションを含む）。"),
        "{got}"
    );
}

// The setting that hides untracked files from `git status` does not hide them from the notice, and a clean tree with that
// setting gets none.
#[test]
fn start_lists_untracked_files_that_the_git_settings_hide() {
    let scratch = Scratch::new("start-hidden");
    let root = git_tree(&scratch, &[("a.txt", "a\n")]);
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    common::git(&root, &["config", "status.showUntrackedFiles", "no"]);
    let got = context(&start(&root, &[]));
    assert!(!got.contains("ワーキングツリーに commit していない変更がある"), "{got}");
    write(&root, "new.txt", "x\n");
    let got = context(&start(&root, &[]));
    assert!(got.contains("new.txt"), "{got}");
}

// In an English environment, the notice of a dirty working tree becomes English. Document references ({ref:…}) are not
// changed by the display language, and are drawn with the slug of the settings' language (this clone writes ja) and the
// delivered path that can be opened in a clone that is not the harness repository. The Japanese
// pair is start_lists_dirty_paths_and_peers above.
#[test]
fn start_lists_dirty_paths_in_english() {
    let scratch = Scratch::new("start-dirty-en");
    let root = git_tree(&scratch, &[("a.txt", "a\n")]);
    write(&root, ".config/agent-harness.toml", "[language]\nrepository = \"ja\"\n");
    let got = context(&start(&root, &[(common::LANG_ENV, "en".to_string())]));
    assert!(
        got.starts_with(
            "The working tree had uncommitted changes when the session started (pipeline output excluded): "
        ),
        "{got}"
    );
    assert!(
        got.contains("decide the order with the session that owns them (.agents/harness/docs/agent-rules.md#エージェント運用の原則)."),
        "{got}"
    );
}

#[test]
fn start_tells_when_not_running_from_the_pinned_place() {
    let Some(mise) = ClosedMise::new("start-pin") else {
        return;
    };
    let tree = DerivedTree::build(&mise, "v0.0.0");
    common::git(&tree.root, &["add", "-A"]);
    common::git(
        &tree.root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    let placed = mise.install("v0.0.0");
    let payload = json!({"cwd": tree.root.display().to_string()}).to_string();
    let run = |executable: Option<&Path>| {
        use std::process::Command;
        let mut command = Command::new(executable.map_or_else(common::bin, Path::to_path_buf));
        command
            .args(["hook", "session-start"])
            .current_dir(&tree.root)
            .env_clear()
            .envs(crate::common::profile_env())
            .env(common::LANG_ENV, common::LANG_JA);
        for (key, value) in &mise.env {
            command.env(key, value);
        }
        command.env("XDG_RUNTIME_DIR", mise.scratch.path.join("runtime"));
        body(&common::output_with_input(&mut command, payload.as_bytes()))
    };
    let got = run(None)["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap_or("")
        .to_string();
    assert!(
        got.contains("は、この clone が固定したバージョン（v0.0.0・ディレクトリ "),
        "{got}"
    );
    assert!(
        got.contains(".agents/harness/bin/bootstrap restart --resume で再起動する"),
        "{got}"
    );
    // If it runs on the executable in the location itself, no notice is given (the clone has no settings, so only that
    // one line goes to the person).
    let quiet = run(Some(&placed));
    assert!(quiet.get("hookSpecificOutput").is_none(), "{quiet}");
    assert!(
        quiet["systemMessage"]
            .as_str()
            .unwrap_or("")
            .contains("agent-harness.toml が無いので"),
        "{quiet}"
    );
}

/// The notice that the socket in `TMUX` does not reach the server that started the session: failing examples are a socket that reaches another server and one that
/// is gone while the server runs; passing examples are the same server and no `TMUX`
/// (→ docs/decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる).
#[test]
fn start_tells_when_the_tmux_socket_does_not_reach_the_server_that_started_the_session() {
    use crate::common::tmux::Tmux;
    let scratch = Scratch::new("start-tmux-server");
    let root = git_tree(&scratch, &[("a.txt", "a\n")]);
    let sockets = scratch.path.join("sockets");
    fs::create_dir_all(&sockets).unwrap();
    let (first, second) = (sockets.join("first"), sockets.join("second"));
    let Some(started_by) = Tmux::start(&scratch.path, Some(&first)) else {
        return;
    };
    let Some(other) = Tmux::start(&scratch.path, Some(&second)) else {
        return;
    };
    let ask = |socket: &Path, pid: &str| {
        let path = format!("{}:/usr/bin:/bin", common::bare_path(&scratch.path));
        context(&start(
            &root,
            &[("TMUX", format!("{},{pid},0", socket.display())), ("PATH", path)],
        ))
    };
    // Passing example: the same server.
    let got = ask(&first, &started_by.pid);
    assert!(!got.contains("TMUX のソケット"), "{got}");
    // Failing example: another server. Both pids and the socket that reaches the server that started the session are in the notice.
    let got = ask(&second, &started_by.pid);
    for want in [
        started_by.pid.as_str(),
        other.pid.as_str(),
        &first.display().to_string(),
    ] {
        assert!(got.contains(want), "{want}: {got}");
    }
    // Only a Worker is sent to the Organizer.
    let path = format!("{}:/usr/bin:/bin", common::bare_path(&scratch.path));
    let as_role = |role: &str| {
        context(&start(
            &root,
            &[
                ("TMUX", format!("{},{},0", second.display(), started_by.pid)),
                ("PATH", path.clone()),
                ("AGENT_ROLE", role.to_string()),
            ],
        ))
    };
    assert!(as_role("worker").contains("必要なら Organizer に頼む"));
    assert!(!as_role("organizer").contains("Organizer に頼む"));
    assert!(!got.contains("Organizer に頼む"), "{got}");
    // Failing example: the socket is gone while the server runs.
    let moved = sockets.join("moved");
    fs::rename(&first, &moved).unwrap();
    let got = ask(&first, &started_by.pid);
    for want in ["どのサーバにも届かない", &moved.display().to_string()] {
        assert!(got.contains(want), "{want}: {got}");
    }
    // Passing example: no `TMUX` (the hook runs outside a pane).
    let got = context(&start(&root, &[]));
    assert!(!got.contains("TMUX のソケット"), "{got}");
}

// --- The sentence about where working files go ----------------------------------------------------------------------

/// A clean clone (the files are committed).
fn clean_tree(scratch: &Scratch, files: &[(&str, &str)]) -> std::path::PathBuf {
    let root = git_tree(scratch, files);
    common::git(
        &root,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "x",
        ],
    );
    root
}

/// `session-start` with the payload of the given `source` ("startup", "compact", ...).
fn start_from(root: &Path, source: &str) -> String {
    context(&run_hook(
        root,
        "session-start",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION, "source": source}),
        &[],
    ))
}

const TMP_SENTENCE: &str = "作業用のファイル（メモ・下書き・使い捨てのスクリプト・中間データ）は、ホストが示すリポジトリの外の scratchpad に置かず、\
このリポジトリの tmp/claude-aaaaaaaa-<作業名>/ に置く。残す内容（決定・理由・手順）は docs か Issue に書く。\
規則は skill tmp-workspace。";

#[test]
fn start_says_where_working_files_go_when_the_repository_has_tmp() {
    let scratch = Scratch::new("start-tmp");
    let root = clean_tree(&scratch, &[("a.txt", "a\n"), ("tmp/.gitkeep", "")]);
    // The directory carries the first 8 characters of the session id.
    assert_eq!(start_from(&root, "startup"), TMP_SENTENCE);
    assert_eq!(start_from(&root, "resume"), TMP_SENTENCE);
    // Pair: a repository without `tmp/` is told nothing.
    let scratch = Scratch::new("start-no-tmp");
    let root = clean_tree(&scratch, &[("a.txt", "a\n")]);
    assert_eq!(start_from(&root, "startup"), "");
}

#[test]
fn start_names_the_directory_with_a_placeholder_when_the_payload_has_no_session_id() {
    let scratch = Scratch::new("start-tmp-no-id");
    let root = clean_tree(&scratch, &[("tmp/.gitkeep", "")]);
    let got = context(&run_hook(
        &root,
        "session-start",
        &json!({"cwd": root.display().to_string()}),
        &[],
    ));
    assert!(
        got.contains("tmp/claude-<セッション id の先頭 8 桁>-<作業名>/"),
        "{got}"
    );
}

#[test]
fn start_says_nothing_of_working_files_when_the_key_is_off_and_does_when_it_is_not_written() {
    let scratch = Scratch::new("start-tmp-key");
    let root = clean_tree(
        &scratch,
        &[
            ("tmp/.gitkeep", ""),
            (".config/agent-harness.toml", "[advisory]\ntmp_notice = false\n"),
        ],
    );
    assert_eq!(start_from(&root, "startup"), "");
    assert_eq!(start_from(&root, "compact"), "");
    assert_eq!(start_from(&root, "clear"), "");
    // Pair: written as true, and not written, it is said (the default is on).
    //
    // (Rewriting the settings makes the tree dirty, so the sentence is the last line of the context.)
    write(&root, ".config/agent-harness.toml", "[advisory]\ntmp_notice = true\n");
    assert!(start_from(&root, "startup").ends_with(TMP_SENTENCE));
    write(&root, ".config/agent-harness.toml", "[advisory]\nnoise_prefixes = []\n");
    assert!(start_from(&root, "startup").ends_with(TMP_SENTENCE));
    assert_eq!(start_from(&root, "compact"), TMP_SENTENCE);
    assert_eq!(start_from(&root, "clear"), TMP_SENTENCE);
}

#[test]
fn after_a_compaction_only_the_sentence_about_working_files_is_given_again() {
    let scratch = Scratch::new("start-compact");
    let root = clean_tree(&scratch, &[("a.txt", "a\n"), ("tmp/.gitkeep", "")]);
    write(&root, "other.txt", "x\n");
    let runtime = root.parent().unwrap().join("runtime/cc-socks");
    fs::create_dir_all(&runtime).unwrap();
    let _first = UnixListener::bind(runtime.join("1.sock")).unwrap();
    let _second = UnixListener::bind(runtime.join("2.sock")).unwrap();
    // A start shows the dirty working tree, the other sessions and the sentence; a compaction only the sentence.
    let started = start_from(&root, "startup");
    assert!(
        started.contains("ワーキングツリーに commit していない変更がある"),
        "{started}"
    );
    assert!(started.contains("セッションが 2 個動いている"), "{started}");
    assert!(started.ends_with(TMP_SENTENCE), "{started}");
    assert_eq!(start_from(&root, "compact"), TMP_SENTENCE);
    // `/clear` starts a new conversation in the same process: the same as a compaction, and not the facts of the start.
    assert_eq!(start_from(&root, "clear"), TMP_SENTENCE);
    // Pair: a compaction or a `/clear` in a repository without `tmp/` says nothing, even where the tree is dirty.
    let scratch = Scratch::new("start-compact-no-tmp");
    let root = clean_tree(&scratch, &[("a.txt", "a\n")]);
    write(&root, "other.txt", "x\n");
    assert_eq!(start_from(&root, "compact"), "");
    assert_eq!(start_from(&root, "clear"), "");
}

// The wiring: `compact` and `clear` are blocks of their own that run `session-start` only. `session-start-tools` installs tools and runs the
// commands of `[phase] session_start`, and `session-start-remote` prepares the cloud, neither of which belongs after a compaction or a `/clear`.
#[test]
fn the_compact_and_clear_blocks_of_the_wiring_run_session_start_alone() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        ".claude/settings.json",
        "src/agents_harness/wiring/claude-settings.json",
    ] {
        let settings: serde_json::Value = serde_json::from_str(&fs::read_to_string(repo.join(file)).unwrap()).unwrap();
        let blocks = settings["hooks"]["SessionStart"].as_array().unwrap();
        let commands = |matcher: &str| -> Vec<String> {
            let found: Vec<_> = blocks.iter().filter(|block| block["matcher"] == matcher).collect();
            assert_eq!(
                found.len(),
                1,
                "{file}: there is not exactly one block for matcher {matcher}"
            );
            found[0]["hooks"]
                .as_array()
                .unwrap()
                .iter()
                .map(|hook| {
                    hook["command"]
                        .as_str()
                        .unwrap()
                        .rsplit(' ')
                        .next()
                        .unwrap()
                        .to_string()
                })
                .collect()
        };
        assert_eq!(
            commands("startup|resume"),
            ["session-start", "session-start-tools", "session-start-remote"],
            "{file}"
        );
        assert_eq!(commands("compact"), ["session-start"], "{file}");
        assert_eq!(commands("clear"), ["session-start"], "{file}");
        // Pair: no block runs `-tools` or `-remote` outside `startup|resume`.
        assert_eq!(blocks.len(), 3, "{file}");
    }
}

/// `session-start` with the payload of the given `source` and the role variable set to `role` (empty: not set).
fn start_with_role(root: &Path, source: &str, role: &str) -> String {
    let env: Vec<(&str, String)> = if role.is_empty() {
        Vec::new()
    } else {
        vec![("AGENT_ROLE", role.to_string())]
    };
    context(&run_hook(
        root,
        "session-start",
        &json!({"cwd": root.display().to_string(), "session_id": SESSION, "source": source}),
        &env,
    ))
}

#[test]
fn a_session_with_a_role_is_told_the_language_of_the_messages_at_the_start_and_after_a_compaction() {
    let scratch = Scratch::new("start-message-language");
    let root = clean_tree(&scratch, &[("a.txt", "a\n")]);
    // Passing example (the settings write nothing about the messages): a Worker is told English, at the start and again after a compaction and after `/clear`.
    for source in ["startup", "resume", "compact", "clear"] {
        let got = start_with_role(&root, source, "worker");
        assert!(
            got.contains("英語（en）で書く")
                && got.contains("[language] message")
                && !got.contains("日本語（ja）で書く"),
            "{source}: {got}"
        );
    }
    // The pair: a session without a role is told nothing, whatever the source (the role prompt it was not given has no rule to be told the value of).
    for source in ["startup", "compact", "clear"] {
        assert_eq!(start_with_role(&root, source, ""), "", "{source}");
    }
    // Failing example: `[language] message = "ja"` written in the clone makes the sentence name Japanese, at the start and after a compaction. (Writing the settings makes the tree dirty,
    // so the sentence is checked by what it contains.)
    //
    // The settings write `repository = "ja"` too, so the sentence about the replies (which follows the repository) names Japanese as well and the only English in the note could come from the messages.
    write(
        &root,
        ".config/agent-harness.toml",
        "[language]\nrepository = \"ja\"\nmessage = \"ja\"\n",
    );
    for source in ["startup", "compact", "clear"] {
        let got = start_with_role(&root, source, "organizer");
        assert!(
            got.contains("日本語（ja）で書く") && !got.contains("英語（en）で書く"),
            "{source}: {got}"
        );
    }
}

#[test]
fn a_session_with_a_role_is_told_the_language_of_its_replies_to_the_user_per_role() {
    let scratch = Scratch::new("start-reply-language");
    let root = clean_tree(&scratch, &[("a.txt", "a\n")]);
    // Passing example (the settings write nothing about the replies): both roles are told the language of the repository (English when it is not written either), with the key of their own role,
    // at the start and again after a compaction, and the sentence covers the replies to the user and not the Issues and the pull requests.
    for source in ["startup", "compact", "clear"] {
        let organizer = start_with_role(&root, source, "organizer");
        let worker = start_with_role(&root, source, "worker");
        assert!(
            organizer.contains("ユーザへの応答（答え・ユーザへの報告・ユーザへの質問）は、英語（en）で書く（設定 [language] organizer_reply）")
                && organizer.contains("PR の title と本文と comment は、この規則の対象でなく")
                && !organizer.contains("worker_reply"),
            "{source}: {organizer}"
        );
        assert!(
            worker.contains("ユーザへの応答（答え・ユーザへの報告・ユーザへの質問）は、英語（en）で書く（設定 [language] worker_reply）")
                && !worker.contains("organizer_reply"),
            "{source}: {worker}"
        );
    }
    // The pair: a session without a role is told nothing about the replies.
    assert_eq!(start_with_role(&root, "startup", ""), "");
    // Failing example (the same clone with `organizer_reply = "ja"`, `worker_reply = "en"` and `repository = "en"` written): the two roles are told different languages, each its own, at the start and after a compaction.
    write(
        &root,
        ".config/agent-harness.toml",
        "[language]\nrepository = \"en\"\norganizer_reply = \"ja\"\nworker_reply = \"en\"\n",
    );
    for source in ["startup", "compact", "clear"] {
        let organizer = start_with_role(&root, source, "organizer");
        let worker = start_with_role(&root, source, "worker");
        assert!(
            organizer.contains("は、日本語（ja）で書く（設定 [language] organizer_reply）"),
            "{source}: {organizer}"
        );
        assert!(
            worker.contains("は、英語（en）で書く（設定 [language] worker_reply）"),
            "{source}: {worker}"
        );
    }
    // The pair: an empty value and a value that is not a language fall back to the language of the repository (Japanese here), so a mistyped value does not change the language.
    for value in ["", "jp"] {
        write(
            &root,
            ".config/agent-harness.toml",
            &format!("[language]\nrepository = \"ja\"\nworker_reply = \"{value}\"\n"),
        );
        let worker = start_with_role(&root, "startup", "worker");
        assert!(
            worker.contains("は、日本語（ja）で書く（設定 [language] worker_reply）"),
            "{value}: {worker}"
        );
    }
}

#[test]
fn the_github_language_is_named_only_when_it_is_written() {
    // Passing example (`[language] github` not written): the two sentences are, byte for byte, the ones a clone got before the key existed, in both languages. Failing example (the same clone with `github = "en"` written):
    // both sentences name that language for the text on GitHub and keep documents on the repository's language.
    let scratch = Scratch::new("start-github-language");
    let root = clean_tree(&scratch, &[("a.txt", "a\n")]);
    for (repository, message, reply) in [
        (
            "ja",
            "ほかのエージェントへ送るメッセージ（harness message send の本文・SendMessage・harness tasks report の要約と本文・harness tasks reject の理由と本文）は、日本語（ja）で書く（設定 [language] message）。Issue・commit・文書・PR の title と本文と comment は、この規則の対象でなく、リポジトリの言語で書く。届いたメッセージが別の言語でも、そのまま読み、返す言語は届いた言語に合わせず日本語（ja）にする。",
            "ユーザへの応答（答え・ユーザへの報告・ユーザへの質問）は、日本語（ja）で書く（設定 [language] worker_reply）。Issue・commit・文書・PR の title と本文と comment は、この規則の対象でなく、リポジトリの言語で書く。",
        ),
        (
            "en",
            "Write the messages you send to other agents (the body of harness message send, SendMessage, the summary and body of harness tasks report, the reason and body of harness tasks reject) in English (en) (the setting [language] message). Issues, commit messages, documents, and the titles, bodies and comments of pull requests are not covered by this rule and are written in the language of the repository. When a message arrives in another language, read it as it is, and reply in English (en), not in the language it arrived in.",
            "Write your replies to the user (your answers, your reports to the user and your questions to the user) in English (en) (the setting [language] worker_reply). Issues, commit messages, documents, and the titles, bodies and comments of pull requests are not covered by this rule and are written in the language of the repository.",
        ),
    ] {
        write(
            &root,
            ".config/agent-harness.toml",
            &format!("[language]\nrepository = \"{repository}\"\nmessage = \"{repository}\"\n"),
        );
        let env = [("AGENT_ROLE", "worker".to_string()), (LANG_ENV, repository.to_string())];
        let said = context(&run_hook(
            &root,
            "session-start",
            &json!({"cwd": root.display().to_string(), "session_id": SESSION, "source": "startup"}),
            &env,
        ));
        assert!(said.contains(message), "{repository}: {said}");
        assert!(said.contains(reply), "{repository}: {said}");
    }
    write(
        &root,
        ".config/agent-harness.toml",
        "[language]\nrepository = \"ja\"\ngithub = \"en\"\n",
    );
    for source in ["startup", "compact"] {
        let said = start_with_role(&root, source, "worker");
        assert_eq!(
            said.matches("英語（en）で書く（設定 [language] github）。文書は、リポジトリの言語で書く。")
                .count(),
            2,
            "{source}: {said}"
        );
    }
}

#[test]
fn a_session_with_a_role_is_told_the_flow_the_clone_committed_at_the_start_and_after_a_compaction() {
    // Passing example (nothing written about the flow): the PR flow, which is the default, squashed. Failing examples: `[tasks] flow = "push"` committed in the clone makes the sentence name the push flow and not the PR flow, and
    // `[tasks] flow = "pr"` with `merge_method = "merge"` names the way it is merged; each at the start and after a compaction. A session without a role is told nothing in any flow.
    let scratch = Scratch::new("start-flow");
    let plain = clean_tree(&scratch, &[("a.txt", "a\n")]);
    for source in ["startup", "compact", "clear"] {
        let got = start_with_role(&plain, source, "worker");
        assert!(
            got.contains("PR の形") && got.contains("squash で merge してから") && !got.contains("push の形"),
            "{source}: {got}"
        );
        assert_eq!(start_with_role(&plain, source, ""), "", "{source}");
    }
    let scratch = Scratch::new("start-flow-push");
    let push = clean_tree(
        &scratch,
        &[(".config/agent-harness.toml", "[tasks]\nflow = \"push\"\n")],
    );
    for source in ["startup", "compact", "clear"] {
        let got = start_with_role(&push, source, "worker");
        assert!(got.contains("push の形") && !got.contains("PR の形"), "{source}: {got}");
        assert_eq!(start_with_role(&push, source, ""), "", "{source}");
    }
    let scratch = Scratch::new("start-flow-pr");
    let pr = clean_tree(
        &scratch,
        &[(
            ".config/agent-harness.toml",
            "[tasks]\nflow = \"pr\"\nmerge_method = \"merge\"\n",
        )],
    );
    for source in ["startup", "compact", "clear"] {
        let got = start_with_role(&pr, source, "organizer");
        assert!(
            got.contains("PR の形") && got.contains("merge で merge してから") && !got.contains("push の形"),
            "{source}: {got}"
        );
        assert_eq!(start_with_role(&pr, source, ""), "", "{source}");
    }
}

#[test]
fn a_session_in_the_pr_flow_is_told_the_check_to_run_before_a_push() {
    // Passing example (no key): the default, `harness check`. Failing examples: a committed `push_check = ["make", "check"]` is named instead of the default; a value that is not a list is not named, its reason is told and the Worker is sent to the Organizer;
    // each at the start, after a compaction and after `/clear`. The push flow names no check.
    let scratch = Scratch::new("start-check");
    let plain = clean_tree(&scratch, &[("a.txt", "a\n")]);
    let scratch = Scratch::new("start-check-set");
    let set = clean_tree(
        &scratch,
        &[(
            ".config/agent-harness.toml",
            "[tasks]\npush_check = [\"make\", \"check\"]\n",
        )],
    );
    let scratch = Scratch::new("start-check-bad");
    let bad = clean_tree(
        &scratch,
        &[(
            ".config/agent-harness.toml",
            "[tasks]\npush_check = \"harness check\"\n",
        )],
    );
    let scratch = Scratch::new("start-check-push");
    let push = clean_tree(
        &scratch,
        &[(
            ".config/agent-harness.toml",
            "[tasks]\nflow = \"push\"\npush_check = [\"make\", \"check\"]\n",
        )],
    );
    for source in ["startup", "compact", "clear"] {
        let got = start_with_role(&plain, source, "worker");
        assert!(got.contains("チェックは harness check（設定"), "{source}: {got}");
        let got = start_with_role(&set, source, "worker");
        assert!(
            got.contains("チェックは make check（") && !got.contains("チェックは harness check（"),
            "{source}: {got}"
        );
        let got = start_with_role(&bad, source, "worker");
        assert!(
            got.contains("[tasks] push_check の値を読めない")
                && got.contains("Organizer に聞く")
                && !got.contains("チェックは harness check"),
            "{source}: {got}"
        );
        let got = start_with_role(&push, source, "worker");
        assert!(
            !got.contains("push_check") && !got.contains("make check"),
            "{source}: {got}"
        );
    }
}
