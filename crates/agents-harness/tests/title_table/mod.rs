//! Rows of the session-title decision table.
//!
//! The payload is held as a JSON string.

#![allow(dead_code)]

pub const ROOT_NAME: &str = "myrepo";
pub const SESSION_ID: &str = "9816a9ac-d0cc-4883-b6c8-4964b82caf06";
pub const CROSS_SESSION: &str = "<cross-session-message from=\"uds:/run/user/1000/cc-socks/324629.sock\" from-name=\"別セッションからの連絡の 1 行目\" from-mode=\"prompting\">\nIssue #764 を担当してください。\n</cross-session-message>";
pub const MAX_TASK_CHARS: usize = 100;

/// (expected summary, prompt).
pub const PHRASE: &[(Option<&str>, &str)] = &[
    (
        None,
        "<cross-session-message from=\"uds:/run/user/1000/cc-socks/324629.sock\" from-name=\"別セッションからの連絡の 1 行目\" from-mode=\"prompting\">\nIssue #764 を担当してください。\n</cross-session-message>",
    ),
    (
        None,
        "<task-notification>\n<task-id>bg5fbya27</task-id>\n<status>completed</status>\n</task-notification>",
    ),
    (
        None,
        "<system-reminder>\nこのセッションで .md を編集した。\n</system-reminder>",
    ),
    (None, "<command-name>/code-review</command-name>\n変更を見てください"),
    (
        None,
        "<local-command-caveat>実行しました</local-command-caveat>\nつぎはこれ",
    ),
    (
        None,
        "<cross-session-message from=\"x\">\nドロワーの設定タブを元に戻してください\n</cross-session-message>",
    ),
    (None, "/clear"),
    (None, "/code-review high"),
    (None, "!make build"),
    (None, "# メモ: あとで直す"),
    (None, "OK"),
    (None, "つづけて"),
    (None, ""),
    (None, "   \n  \n"),
    (
        Some("ドロワーの設定タブを元に戻してください"),
        "ドロワーの設定タブを元に戻してください",
    ),
    (
        Some("Fix #764 セッション名の不具合を直して"),
        "Fix #764 セッション名の不具合を直して",
    ),
    (
        Some("検索の索引を月ごとに分けたい"),
        "\n\nはい\n検索の索引を月ごとに分けたい\nそのあと ADR も",
    ),
    (Some("a b c を直したい"), "a   b\tc を直したい"),
    (
        Some(
            "ああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああ",
        ),
        "ああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああああ",
    ),
    (None, "/rename\nほんとうのタスクはこちら"),
];

/// (whether a name is attached, transcript lines (None does not create the file)).
pub const NAMED: &[(bool, Option<&[&str]>)] = &[
    (false, None),
    (false, Some(&[])),
    (
        false,
        Some(&["{\"type\":\"user\",\"message\":{\"content\":\"custom-title の話をしている\"}}"]),
    ),
    (
        false,
        Some(&["{\"type\":\"assistant\",\"message\":{\"content\":\"\\\"custom-title\\\" を返す hook\"}}"]),
    ),
    (false, Some(&["壊れた JSON {"])),
    (true, Some(&["{\"type\":\"custom-title\",\"title\":\"myrepo なにか\"}"])),
    (
        true,
        Some(&[
            "{\"type\":\"user\",\"message\":{\"content\":\"x\"}}",
            "{\"type\":\"custom-title\",\"title\":\"x\"}",
        ]),
    ),
    (
        true,
        Some(&["{\"type\":\"custom-title\",\"customTitle\":\"myrepo 画面の見た目を直す\"}"]),
    ),
    (
        false,
        Some(&[
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
        ]),
    ),
    (
        false,
        Some(&[
            "{\"type\":\"user\",\"message\":{\"content\":\"x\"}}",
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
        ]),
    ),
    (
        false,
        Some(&[
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
        ]),
    ),
    (
        true,
        Some(&[
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo <cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行\"}",
            "{\"type\":\"custom-title\",\"customTitle\":\"myrepo セッション名を直す\"}",
        ]),
    ),
    (true, Some(&["{\"type\":\"custom-title\"}"])),
];

/// (expected name, payload).
pub const NAME: &[(Option<&str>, &str)] = &[
    (
        Some("myrepo-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"ドロワーの設定タブを元に戻して\"}",
    ),
    (
        Some("myrepo-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"<cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行目\\\" from-mode=\\\"prompting\\\">\\nIssue #764 を担当してください。\\n</cross-session-message>\"}",
    ),
    (
        Some("myrepo-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"\"}",
    ),
    (
        Some("myrepo-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"/clear\"}",
    ),
    (Some("myrepo-abc"), "{\"session_id\": \"abc\", \"prompt\": \"x\"}"),
    (
        Some("myrepo-ab12cd"),
        "{\"session_id\": \"ab 12/cd\", \"prompt\": \"x\"}",
    ),
    (
        Some("myrepo ドロワーの設定タブを元に戻して"),
        "{\"prompt\": \"ドロワーの設定タブを元に戻して\"}",
    ),
    (
        None,
        "{\"prompt\": \"<cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行目\\\" from-mode=\\\"prompting\\\">\\nIssue #764 を担当してください。\\n</cross-session-message>\"}",
    ),
    (
        None,
        "{\"prompt\": \"<task-notification>\\n<task-id>bg5fbya27</task-id>\\n<status>completed</status>\\n</task-notification>\"}",
    ),
    (None, "{\"prompt\": \"OK\"}"),
    (None, "{\"session_id\": \"\", \"prompt\": \"OK\"}"),
    (None, "{\"session_id\": 12345, \"prompt\": \"OK\"}"),
];

/// (expected name, payload, role).
pub const ROLE_NAME: &[(Option<&str>, &str, &str)] = &[
    (
        Some("myrepo-organizer-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"x\"}",
        "organizer",
    ),
    (
        Some("myrepo-worker-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"<cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行目\\\" from-mode=\\\"prompting\\\">\\nIssue #764 を担当してください。\\n</cross-session-message>\"}",
        "worker",
    ),
    (
        Some("myrepo-9816a9ac"),
        "{\"session_id\": \"9816a9ac-d0cc-4883-b6c8-4964b82caf06\", \"prompt\": \"x\"}",
        "",
    ),
    (
        Some("myrepo ドロワーの設定タブを元に戻して"),
        "{\"prompt\": \"ドロワーの設定タブを元に戻して\"}",
        "worker",
    ),
    (
        None,
        "{\"prompt\": \"<cross-session-message from=\\\"uds:/run/user/1000/cc-socks/324629.sock\\\" from-name=\\\"別セッションからの連絡の 1 行目\\\" from-mode=\\\"prompting\\\">\\nIssue #764 を担当してください。\\n</cross-session-message>\"}",
        "worker",
    ),
];

/// (expected role, environment).
pub const ROLE_ENV: &[(&str, &[(&str, &str)])] = &[
    ("organizer", &[("AGENT_ROLE", "organizer")]),
    ("", &[]),
    ("", &[("AGENT_ROLE", "   ")]),
    ("organizer2", &[("AGENT_ROLE", " organ izer/2 ")]),
    ("", &[("CLAUDE_REMOTE_CONTROL_SESSION_NAME_PREFIX", "myrepo-organizer")]),
];

/// (TOML, kind of the expected name ({root}, {id8}, {id4}), description, payload shape, environment). The payload shape
/// is with_id (whether to attach session_id) and wrapped (whether to make it a wrapped prompt).
/// The shape of a row.
pub type SessionRow = (
    &'static str,
    Option<&'static str>,
    &'static str,
    (bool, bool),
    &'static [(&'static str, &'static str)],
);

pub const SESSION: &[SessionRow] = &[
    (
        "[session]\nrename = false\n",
        None,
        "rename = false sets no session title",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"{root}-{id}\"\n",
        Some("{root}-{id8}"),
        "the default form",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"{id}\"\n",
        Some("{id8}"),
        "a form with only the id",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"wt-{root}\"\n",
        Some("wt-{root}"),
        "a form without the id (no summary is made either)",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"wt-{root}\"\n",
        None,
        "a call without an id sets no session title",
        (false, true),
        &[],
    ),
    (
        "[session]\nformat = \"{root}-{id}\"\nid_chars = 4\n",
        Some("{root}-{id4}"),
        "shorten id_chars to 4",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"{root}/{task}\"\n",
        Some("{root}/ドロワーの設定タブを元に戻す"),
        "a summary is made only when {task} is present",
        (true, false),
        &[],
    ),
    (
        "[session]\nformat = \"{root}-{nope}\"\n",
        Some("{root}-{id8}"),
        "an unknown placeholder falls back to the default form",
        (true, false),
        &[],
    ),
    (
        "",
        Some("{root}-organizer-{id8}"),
        "with a role, the role_format form",
        (true, false),
        &[("AGENT_ROLE", "organizer")],
    ),
    (
        "",
        Some("{root}-worker-{id8}"),
        "the Worker has the same form",
        (true, false),
        &[("AGENT_ROLE", "worker")],
    ),
    (
        "",
        Some("{root}-{id8}"),
        "without a role, format is kept (no double hyphen)",
        (true, false),
        &[],
    ),
    (
        "",
        Some("{root}-{id8}"),
        "an empty role string means no role",
        (true, false),
        &[("AGENT_ROLE", "   ")],
    ),
    (
        "[session]\nrole_format = \"\"\n",
        Some("{root}-{id8}"),
        "with an empty role_format, format is used even with a role",
        (true, false),
        &[("AGENT_ROLE", "organizer")],
    ),
    (
        "[session]\nrole_env = \"MY_ROLE\"\n",
        Some("{root}-organizer-{id8}"),
        "the withdrawn role_env is ignored even if written, and AGENT_ROLE is read (MY_ROLE is not read)",
        (true, false),
        &[("MY_ROLE", "lead"), ("AGENT_ROLE", "organizer")],
    ),
    (
        "[session]\nrole_env = \"MY_ROLE\"\n",
        Some("{root}-{id8}"),
        "a role only in the variable that role_env pointed to means no role",
        (true, false),
        &[("MY_ROLE", "lead")],
    ),
    (
        "[session]\nrole_env = \"\"\n",
        Some("{root}-organizer-{id8}"),
        "even with an empty role_env, AGENT_ROLE sets the session title with the role",
        (true, false),
        &[("AGENT_ROLE", "organizer")],
    ),
    (
        "[session]\nformat = \"{role}/{root}-{id}\"\nrole_format = \"\"\n",
        Some("organizer/{root}-{id8}"),
        "with an empty role_format, the session title uses {role} of format",
        (true, false),
        &[("AGENT_ROLE", "organizer")],
    ),
    (
        "[session]\nformat = \"{root}-{role}-{id}\"\n",
        Some("{root}--{id8}"),
        "{role} written in format is filled with an empty string when there is no role",
        (true, false),
        &[],
    ),
    (
        "[session]\nrole_format = \"{role}:{root}:{id}\"\n",
        Some("worker:{root}:{id8}"),
        "role_format can also be changed",
        (true, false),
        &[("AGENT_ROLE", "worker")],
    ),
    (
        "[session]\nrole_format = \"{role}-{nope}\"\n",
        Some("{root}-organizer-{id8}"),
        "an unknown placeholder falls back to the default form with the role",
        (true, false),
        &[("AGENT_ROLE", "organizer")],
    ),
    (
        "",
        Some("{root}-organizer2-{id8}"),
        "symbols and spaces in the role are removed",
        (true, false),
        &[("AGENT_ROLE", "organ izer/2")],
    ),
    (
        "",
        Some("{root}-worker-{id8}"),
        "a wrapped prompt also sets the session title with the role",
        (true, true),
        &[("AGENT_ROLE", "worker")],
    ),
    (
        "",
        Some("{root} ドロワーの設定タブを元に戻す"),
        "without session_id, the older summary form (the role is not included)",
        (false, false),
        &[("AGENT_ROLE", "worker")],
    ),
];

/// (TOML (None means not placed), description).
pub const TOML: &[(Option<&str>, &str)] = &[
    (Some("[advisory]\nledger_dir = \"log/agent\"\n"), "valid TOML"),
    (Some("[advisory\nledger_dir = "), "broken TOML"),
    (None, "no TOML"),
];
