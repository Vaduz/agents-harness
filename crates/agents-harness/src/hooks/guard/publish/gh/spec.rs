//! The writing commands of `gh` other than `api`, and the flags that carry their text.

/// How one writing command takes its text.
pub(super) struct Spec {
    /// The command and the subcommands written this way (`new` is the alias of `create`).
    pub(super) command: &'static str,
    pub(super) actions: &'static [&'static str],
    /// Flags whose value is sent as text: (short, long). A short of `' '` means there is none.
    pub(super) text: &'static [(char, &'static str)],
    /// Flags whose value is a file whose content is sent.
    pub(super) files: &'static [(char, &'static str)],
    /// Short flags that take no value (they can be joined in front of a flag that does).
    pub(super) switches: &'static str,
    /// Flags that take the text from an editor or from a file the line does not name.
    pub(super) unseen: &'static [(char, &'static str)],
}

const BODY: (char, &str) = ('b', "--body");
const TITLE: (char, &str) = ('t', "--title");
const BODY_FILE: (char, &str) = ('F', "--body-file");
const EDITOR: (char, &str) = ('e', "--editor");
const RECOVER: (char, &str) = (' ', "--recover");
const DESCRIPTION: (char, &str) = ('d', "--description");

const PLAIN: Spec = Spec {
    command: "",
    actions: &[],
    text: &[],
    files: &[],
    switches: "",
    unseen: &[],
};

pub(super) const SPECS: &[Spec] = &[
    Spec {
        command: "issue",
        actions: &["create", "new"],
        text: &[BODY, TITLE],
        files: &[BODY_FILE],
        switches: "ew",
        unseen: &[EDITOR, RECOVER],
    },
    Spec {
        command: "issue",
        actions: &["edit"],
        text: &[BODY, TITLE],
        files: &[BODY_FILE],
        ..PLAIN
    },
    Spec {
        command: "issue",
        actions: &["comment"],
        text: &[BODY],
        files: &[BODY_FILE],
        switches: "ew",
        unseen: &[EDITOR],
    },
    Spec {
        command: "issue",
        actions: &["close", "reopen"],
        text: &[('c', "--comment")],
        ..PLAIN
    },
    Spec {
        command: "pr",
        actions: &["create", "new"],
        text: &[BODY, TITLE],
        files: &[BODY_FILE, ('T', "--template")],
        switches: "defw",
        unseen: &[EDITOR, RECOVER],
    },
    Spec {
        command: "pr",
        actions: &["edit", "revert"],
        text: &[BODY, TITLE],
        files: &[BODY_FILE],
        switches: "d",
        ..PLAIN
    },
    Spec {
        command: "pr",
        actions: &["comment"],
        text: &[BODY],
        files: &[BODY_FILE],
        switches: "ew",
        unseen: &[EDITOR],
    },
    Spec {
        command: "pr",
        actions: &["merge"],
        text: &[BODY, ('t', "--subject")],
        files: &[BODY_FILE],
        switches: "dmrs",
        ..PLAIN
    },
    Spec {
        command: "pr",
        actions: &["review"],
        text: &[BODY],
        files: &[BODY_FILE],
        switches: "acr",
        ..PLAIN
    },
    Spec {
        command: "pr",
        actions: &["close", "reopen"],
        text: &[('c', "--comment")],
        switches: "d",
        ..PLAIN
    },
    Spec {
        command: "release",
        actions: &["create", "new", "edit"],
        text: &[('n', "--notes"), TITLE],
        files: &[('F', "--notes-file")],
        switches: "dp",
        ..PLAIN
    },
    Spec {
        command: "gist",
        actions: &["create", "new"],
        text: &[('d', "--desc")],
        switches: "pw",
        ..PLAIN
    },
    Spec {
        command: "gist",
        actions: &["edit"],
        text: &[('d', "--desc")],
        files: &[('a', "--add")],
        ..PLAIN
    },
    Spec {
        command: "repo",
        actions: &["create", "new", "edit"],
        text: &[DESCRIPTION, ('h', "--homepage")],
        ..PLAIN
    },
    Spec {
        command: "label",
        actions: &["create", "edit"],
        text: &[DESCRIPTION, ('n', "--name")],
        switches: "f",
        ..PLAIN
    },
    Spec {
        command: "project",
        actions: &["create", "copy", "edit", "item-create", "item-edit"],
        text: &[
            (' ', "--title"),
            (' ', "--body"),
            (' ', "--text"),
            (' ', "--readme"),
            DESCRIPTION,
        ],
        ..PLAIN
    },
    Spec {
        command: "project",
        actions: &["field-create"],
        text: &[(' ', "--name"), (' ', "--single-select-options")],
        ..PLAIN
    },
    Spec {
        command: "discussion",
        actions: &["create", "edit"],
        text: &[BODY, TITLE],
        files: &[BODY_FILE],
        ..PLAIN
    },
    Spec {
        command: "discussion",
        actions: &["comment"],
        text: &[BODY],
        files: &[BODY_FILE],
        ..PLAIN
    },
    Spec {
        command: "issue",
        actions: &["develop"],
        text: &[('n', "--name")],
        switches: "cl",
        ..PLAIN
    },
];
