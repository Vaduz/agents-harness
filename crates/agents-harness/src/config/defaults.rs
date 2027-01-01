//! The default values of each section of the distributed settings (`.config/agent-harness.toml`), and the list of
//! sections (→ docs/decisions/config.md#配る-toml-の節の一覧は-1-か所に持ち点検と-init-が同じ一覧を読む).
//!
//! **This is the source of truth for the list of keys and the default values**, and they are not copied into the TOML
//! or the documents (→ src/agents_harness/docs/configuration.md#キーと既定値). All sections are placed in one file
//! because there are several readers. The checks (T02 and T09 of doctor: looking for unknown keys, and looking at the
//! defaults the comments show) and init, which writes the settings template, read the same list. If the places were
//! divided per section, adding a section would make only one of them see it. Unknown keys and a forgotten addition to
//! the list are picked up by T02 of doctor.
//!
//! The main readers of each section are as follows.
//!
//! - `[guard]` — the blocking side (`Guard::cfg` in `crates/agents-harness/src/hooks/guard/common.rs`).
//! - `[advisory]` — the hooks of the non-blocking side (`crates/agents-harness/src/hooks/util.rs`).
//! - `[session]` — the session-title hook and doctor.
//! - `[git]` — the guard, doctor, and the checks before a commit.
//! - `[github]` — sync (the CI workflow it delivers) and doctor.
//! - `[node]` — the language guard (`crates/agents-harness/src/languages/node.rs`), doctor, and the Node checkers.
//! - `[linters]` — the language guard, the session-stop hook, the lint runner, and doctor.
//! - `[coverage]` — the coverage runner (`crates/agents-harness/src/coverage/`), the session-start-tools hook, and doctor.
//! - `[size]` — the code size check (`crates/agents-harness/src/size/`).
//! - `[docs]` — the document checks (under crates/agents-harness/src/doc/) and doctor.
//! - `[launch]` — the launcher (`crates/agents-harness/src/start.rs`) and doctor.
//! - `[harness]` — the session-start-tools hook, restart, and doctor (the behavior of the harness itself).
//! - `[watch]` — the dashboard `harness watch` (`crates/agents-harness/src/watch/`).
//! - `[language]` — deciding the display language (`crates/agents-harness/src/i18n/language.rs`) and doctor.

use super::value::Value;

/// Default values of a section (name → value. In the order written in the template).
pub type Defaults = Vec<(&'static str, Value)>;

/// The keys that can be written in `[guard]`, and the values when not written. An empty value = that rule does not
/// apply (the decision code is written so that it does not fail even when it receives empty). The same empty values
/// apply when there are no settings or the key is not written, and the guard keeps running.
fn guard() -> Defaults {
    let empty_list = || Value::List(Vec::new());
    vec![
        ("NAME", Value::str("")),
        ("DOCS", Value::empty_table()),
        ("BARE_RUNNERS", empty_list()),
        ("PIPELINE_NAME_PATTERN", Value::str("")),
        ("PIPELINE_PATH_PATTERN", Value::str("")),
        ("PIPELINE_PARENT_SCRIPT", Value::str("")),
        ("MAX_ITEMS", Value::Int(0)),
        ("REQUIRED_LIMITS", Value::empty_table()),
        ("LIMIT_FLAGS", empty_list()),
        ("LIMIT_VALUE_EXEMPT", empty_list()),
        ("SKIP_FOR_LIMIT", Value::empty_table()),
        ("FORCE_FLAGS", empty_list()),
        ("GRADES_FLAG", Value::str("")),
        ("GRADES_COMMANDS", empty_list()),
        ("ALLOWED_GRADES", empty_list()),
        ("IRREVERSIBLE_SCRIPTS", empty_list()),
        ("IRREVERSIBLE_TARGETS", Value::str("")),
        ("DEV_OWNER_SCRIPTS", empty_list()),
        ("DEV_STOP_SCRIPTS", empty_list()),
        ("DEV_OWNER_VALUE", Value::str("")),
        ("UNMANAGED_DEV_SCRIPTS", empty_list()),
        ("DEV_HINT", Value::str("")),
        ("DB_OWNER_CLAIMING_SCRIPTS", empty_list()),
        ("DB_OWNER_HINT", Value::str("")),
        ("DB_PATHS", empty_list()),
        ("DB_OWNER_MARKER", Value::str("")),
        // The root of the work area (a place for throwaway files). A delimiter written only to here does not stop even
        // if a memory path appears as data (→ `crates/agents-harness/src/hooks/guard/memory.rs`). If empty, the
        // relaxation does not apply.
        ("SCRATCH_DIRS", empty_list()),
        // Stops text sent to GitHub, and commits, that hold a name of the private list of the machine or an address
        // that is not a noreply one (→ `crates/agents-harness/src/hooks/guard/publish.rs` and
        // `crates/agents-harness/src/publish_check.rs`). Nothing is compared on a machine without a list.
        ("PRIVATE_NAMES", Value::Bool(false)),
    ]
}

/// The keys that can be written in `[advisory]`, and the values when not written. An empty value = that behavior does
/// not occur (only the record of the edit ledger runs regardless of the settings). The same form as `[guard]`.
fn advisory() -> Defaults {
    vec![
        // Formatting (PostToolUse). Launched with one repository-relative path appended to the end of argv.
        // e.g.: ["node_modules/.bin/prettier", "--write", "--"] / ["ruff", "format"] / ["gofmt", "-w"]
        // If empty, nothing is formatted (only the ledger record runs). If argv[0] is a relative path, it is relative
        // to the repository root.
        ("FORMAT_COMMAND", Value::List(Vec::new())),
        // The extensions to format. If empty, nothing is formatted. e.g.: [".ts", ".tsx"] / [".py"]
        ("FORMAT_EXTENSIONS", Value::empty_set()),
        // Additional excluded files in the same format as gitignore (repository-relative). Paths already gitignored are
        // excluded regardless of the settings, so what is written here is only what is "tracked but not formatted". If
        // empty, no additional exclusions.
        ("FORMAT_IGNORE_PATH", Value::str("")),
        // The seconds the formatter is given for one file. If it does not finish, it is stopped and one line says so. A
        // value that is not a positive integer is read as the default.
        ("FORMAT_TIMEOUT_SECONDS", Value::Int(15)),
        // Checking (Stop). Launched with the paths this session edited listed at the end of argv.
        // e.g.: ["node_modules/.bin/eslint", "--max-warnings", "0", "--"] / ["ruff", "check"]
        // If empty, nothing is checked.
        ("LINT_COMMAND", Value::List(Vec::new())),
        ("LINT_EXTENSIONS", Value::empty_set()),
        // The upper limit to put through one check at a time. If exceeded, it is not run automatically, and one line is
        // returned asking to run it by hand.
        ("MAX_LINT_FILES", Value::Int(20)),
        // Prefixes of paths that SessionStart does not count as "dirty". Places that are always dirty, such as
        // generated files and logs. e.g.: ["dist/", "log/"]
        ("NOISE_PREFIXES", Value::List(Vec::new())),
        // Whether SessionStart (and the start after a compaction) says that working files go to `tmp/` of the repository, and not to the
        // place the host names outside it. It is said only when the repository has `tmp/`. false turns it off.
        ("TMP_NOTICE", Value::Bool(true)),
        // Whether SessionStart says, to a session that runs in a tmux pane in a Worker's clone (or in an Organizer's clone with a Worker clone next to it) without a role (no `AGENT_ROLE`
        // variable, so the role prompt was not given either), that it has none and how to start it again with one. false turns it off.
        ("ROLE_NOTICE", Value::Bool(true)),
        // The location of the edit ledger (repository-relative). It must be a gitignored place.
        ("LEDGER_DIR", Value::str("log/agent")),
        // The one line returned at Stop of a session that edited .md. If empty, nothing is returned. e.g.: "Run the
        // docs check before committing."
        ("DOC_HINT", Value::str("")),
    ]
}

/// The session name (UserPromptSubmit).
fn session() -> Defaults {
    vec![
        // If false, it does not name itself (turn it off when you want to name it yourself).
        ("RENAME", Value::Bool(true)),
        // The form of the name. {root}=the working tree name, {id}=the first ID_CHARS digits of session_id, {task}=a
        // summary of the first request (the summary is made only when {task} is included).
        ("FORMAT", Value::str("{root}-{id}")),
        // The length of session_id to put in the name.
        ("ID_CHARS", Value::Int(8)),
        // Renaming happens only once per session. The name is also a destination, so if it were renamed per task, the
        // destination of a party who had just read the list would die silently.
        ("RENAME_ONCE", Value::Bool(true)),
        // The upper limit of the length to put in {task}.
        ("TASK_MAX_CHARS", Value::Int(100)),
        // The form of the name when there is a role. {role} is replaced by its value. If empty, FORMAT is used as it is
        // (you may also write {role} on the FORMAT side, and it becomes an empty string if there is no role).
        ("ROLE_FORMAT", Value::str("{root}-{role}-{id}")),
    ]
}

/// Of the blocking side, the on / off of the git rules. The defaults are all true = the same as the current generic
/// rules. Setting one to false makes only that rule stop applying. **The wording of the decisions does not change**.
fn git() -> Defaults {
    vec![
        ("FORBID_ADD_ALL", Value::Bool(true)),
        ("REQUIRE_COMMIT_PATHSPEC", Value::Bool(true)),
        ("FORBID_FORCE_PUSH", Value::Bool(true)),
        ("FORBID_NO_VERIFY", Value::Bool(true)),
        ("FORBID_DELETE_PUSH", Value::Bool(true)),
        ("FORBID_TEMP_INDEX", Value::Bool(true)),
        // The checks run before a commit ([git.pre_commit]).
        ("PRE_COMMIT_ENABLED", Value::Bool(true)),
        // simple-git-hooks / lefthook / husky / none. If none, no hook is installed.
        ("PRE_COMMIT_PROVIDER", Value::str("")),
        // The plan of the checks. An array of { id = "lint", cmd = "...", lane = "static", docs_only = false }. If
        // empty, no plan is made (doctor reports "not set").
        ("PRE_COMMIT_STEPS", Value::List(Vec::new())),
        // The number run at the same time. If 0, it is left to the number of CPUs.
        ("PRE_COMMIT_PARALLEL", Value::Int(0)),
        // Whether the added lines are checked for the shape of a key, and the exceptions as { path, rule, reason }.
        ("PRE_COMMIT_KEY_CHECK", Value::Bool(true)),
        ("PRE_COMMIT_KEY_CHECK_ALLOW", Value::List(Vec::new())),
    ]
}

/// Workflows on the GitHub side. `WORKFLOWS` switches the CI workflow that sync delivers and the item GH-token. The keys
/// `dependabot`, `audit_runner` and `audit_level` were retired (`config::audit::RETIRED_KEYS`).
fn github() -> Defaults {
    vec![("WORKFLOWS", Value::Bool(true))]
}

/// Used to decide whether to run the Node tools (the checkers in `src/agents_harness/` and the skeletons in
/// `.config/`).
fn node() -> Defaults {
    vec![
        // "auto" (decided by whether package.json exists) / true / false.
        ("ENABLED", Value::str("auto")),
        // "auto" (decided by the kind of lockfile) / bun / npm / pnpm.
        ("RUNNER", Value::str("auto")),
        // The set of checks run inside the language guard. doctor fails on unknown names.
        ("CHECKS", Value::List(Vec::new())),
        // The checks the repository runs itself (check name → the shell command). A registered name counts as run
        // without being in `checks`; `harness <name>` and doctor run the command, and run the bundled checker where
        // there is none. The name is one of exports / cycles / mocks / deps; doctor fails on an unknown name.
        ("COMMANDS", Value::empty_table()),
        // The command that installs dependencies (used by the cloud session preparation hook). If empty, nothing is
        // done.
        ("INSTALL", Value::str("")),
    ]
}

/// Linters decided by extension (`LINTERS` in `crates/agents-harness/src/languages/linters.rs`). Which tool runs for which
/// extension has its source of truth on the table's side, and is not written here. What is exposed in the settings is
/// only "whether to run" (→ src/agents_harness/docs/configuration.md#ふるまいのオンとオフ).
fn linters() -> Defaults {
    vec![
        // If false, none is run.
        ("ENABLED", Value::Bool(true)),
        // Names of linters not to run. doctor fails on a name that is not in the table (misspelling).
        ("SKIP", Value::List(Vec::new())),
        // At the head of the session, whether to install those of the enabled linters' tools that are not installed
        // (the session-start-tools hook; `crates/agents-harness/src/hooks/session_start_tools.rs`). If mise is absent,
        // nothing is done.
        ("INSTALL", Value::Bool(true)),
    ]
}

/// The test coverage guard (`harness coverage`; → src/agents_harness/docs/code-checks.md#テストのカバレッジ). What is
/// measured per language is decided by the table `COVERAGES` in `crates/agents-harness/src/languages/coverage.rs`, and is not
/// written here.
fn coverage() -> Defaults {
    vec![
        // If false, nothing is measured.
        ("ENABLED", Value::Bool(true)),
        // Stop the commit when the share of the changed lines that the tests run is below this (percent). 0 only
        // measures and shows it.
        ("MIN_CHANGED", Value::Int(80)),
        // Below this many changed lines that can be counted, the share is not judged (it is only shown). One uncovered
        // line moves the share of a small commit too much.
        ("MIN_LINES", Value::Int(10)),
        // Regular expressions on repository-relative paths. A file that matches is left out of the measurement (e.g.
        // generated code).
        ("EXCLUDE", Value::List(Vec::new())),
        // At the head of the session, whether to install the tools of the languages that are present and not installed
        // (the session-start-tools hook). Nothing is done if mise is absent.
        ("INSTALL", Value::Bool(true)),
    ]
}

/// The code size check (`harness size`). The three limits are common to the languages; a language that needs another
/// limit, or arguments for its tool, writes them in `[size.<language>]`. Which languages are measured, and how, is
/// decided by the table `SIZES` in `crates/agents-harness/src/languages/size.rs` and is not written here.
fn size() -> Defaults {
    vec![
        // If false, nothing is measured.
        ("ENABLED", Value::Bool(true)),
        // A file with more lines than this is stopped. A blank line and a comment line are not counted, nor is a file
        // that only holds tests. 0 or less: not judged.
        ("FILE_LINES", Value::Int(300)),
        // A function with more lines than this is stopped. 0 or less: not judged.
        ("FUNCTION_LINES", Value::Int(100)),
        // A function with more arguments than this is stopped. 0 or less: not judged.
        ("ARGUMENTS", Value::Int(7)),
        // Files that stay over the file limit (path → reason). The only reason is that the file holds one semantic space
        // and splitting it would only make files of one function or one type each. **A row without a reason stops the
        // check**, and so does a row whose file is no longer over the limit, missing, or not counted.
        ("EXEMPT", Value::empty_table()),
        // Rust: the limits of the language. 0 follows the common limit above, and a negative number does not judge that
        // item for the language.
        ("RUST_FILE_LINES", Value::Int(0)),
        ("RUST_FUNCTION_LINES", Value::Int(0)),
        ("RUST_ARGUMENTS", Value::Int(0)),
        // Rust: arguments added to `cargo clippy` (for example ["--all-targets"] to measure the test code too).
        ("RUST_ARGS", Value::List(Vec::new())),
        // TypeScript: the limits of the language. 0 follows the common limit above, and a negative number does not judge
        // that item for the language.
        ("TYPESCRIPT_FILE_LINES", Value::Int(0)),
        ("TYPESCRIPT_FUNCTION_LINES", Value::Int(0)),
        ("TYPESCRIPT_ARGUMENTS", Value::Int(0)),
        // TypeScript: arguments added to the checker (for example ["--roots", "src"] to measure only a directory).
        ("TYPESCRIPT_ARGS", Value::List(Vec::new())),
    ]
}

/// The document checks (existence of references, markup, terms, periodic review, co-change drift; under
/// crates/agents-harness/src/doc/).
fn docs() -> Defaults {
    let empty_list = || Value::List(Vec::new());
    vec![
        ("ENABLED", Value::Bool(true)),
        // The file that holds the table of contents.
        ("INDEX", Value::str("AGENTS.md")),
        // The places where the link targets of the table of contents are placed (the targets of the coverage check).
        ("ROOTS", Value::strs(&["docs"])),
        // Write links to `.md` with the heading. Pointing to a whole file makes "where it is written" vague.
        ("REQUIRE_ANCHOR", Value::Bool(true)),
        // Check whether the table of contents points to all the headings directly under roots.
        ("REQUIRE_INDEX_COVERAGE", Value::Bool(true)),
        // The depth of the headings that are covered (2 means `#` and `##`).
        ("INDEX_HEADING_DEPTH", Value::Int(2)),
        // .md files not checked (path → reason). It is made so that **it cannot be added without writing a reason**.
        // The files excluded here and by `EXEMPT_DIRS` also drop out of the check of references to documents inside the
        // comments of code and config files, and of the checks of ADRs.
        ("EXEMPT", Value::empty_table()),
        // Directories not checked (a prefix ending with `/` → reason). Same as above. A form so that places whose
        // contents increase and decrease every day are not listed file by file (→
        // src/agents_harness/docs/documentation.md#文書のチェック).
        ("EXEMPT_DIRS", Value::empty_table()),
        // --- Existence check of file paths inside backquotes (①) ---
        // The extensions treated as paths. They vary by language, so they are exposed in the settings.
        (
            "PATH_EXTENSIONS",
            Value::strs(&[
                "ts", "tsx", "mjs", "cjs", "js", "json", "sql", "sh", "md", "yml", "yaml", "py", "toml",
            ]),
        ),
        // If true, suffix matches also pass (`<dir>/x.ts` matches `<app>/<dir>/x.ts`). The default is false = an exact
        // match relative to the repository root, so as not to make "where it is written" ambiguous.
        ("ALLOW_SUFFIX_MATCH", Value::Bool(false)),
        // Paths that need not exist (path → reason). **They cannot be added without writing a reason**.
        ("PATH_PLACEHOLDERS", Value::empty_table()),
        // --- ADR conventions (status and list, back links from referrers, script names in procedure documents) ---
        // The place of the ADRs and the file that holds their list. If the list is empty, `<place>/README.md`.
        ("ADR_DIR", Value::str("docs/adr")),
        ("ADR_INDEX", Value::str("")),
        // Places where script names that do not exist may be written (file → name → reason). **They cannot be added
        // without writing a reason.** Do not classify by file as "it is an ADR, so it is history".
        ("SCRIPT_PLACEHOLDERS", Value::empty_table()),
        // --- Co-change drift (`crates/agents-harness/src/doc/doc_drift.rs`) ---
        // The extensions counted as reference paths. Only sources and specifications. Mixing in generated files or data
        // would pull the ranking toward things whose contents change every day and break it.
        (
            "DRIFT_EXTENSIONS",
            Value::strs(&[
                "py", "sh", "ts", "tsx", "mjs", "cjs", "js", "sql", "json", "toml", "yml", "yaml",
            ]),
        ),
        // Prefixes of paths not counted (places of generated files and data). The default is empty.
        ("DRIFT_EXCLUDE", empty_list()),
        // --- Search of the documents (`crates/agents-harness/src/doc/doc_search.rs`) ---
        // Prefixes of the paths that are not searched.
        ("SEARCH_EXCLUDE", Value::strs(&["tmp/"])),
        // How the text is split into terms: "bigram" (words, and pairs of characters; nothing to install) or "sudachi"
        // (morphological analysis of Japanese; the dictionary is installed per machine).
        ("SEARCH_TOKENIZER", Value::str("bigram")),
        // --- Matching references from code comments to documents (③) ---
        // The extensions of the sources scanned. The harness repository's code is Rust, so do not remove rs (if
        // removed, not a single reference from code to documents would be matched). py is included for derived
        // repositories written in Python.
        (
            "CODE_EXTENSIONS",
            Value::strs(&["py", "sh", "ts", "tsx", "mjs", "cjs", "js"]),
        ),
        // If `ADR NNNN` in a comment is a number not in this repository, fail (write an external ADR as `<repository
        // name>'s ADR NNNN`). Set to false in a repository that does not adopt this way of numbering.
        ("REQUIRE_ADR_QUALIFIER", Value::Bool(true)),
        // --- Periodic review of identifiers and countable claims (`crates/agents-harness/src/doc/doc_claims.rs`) ---
        // The extensions of the sources used for matching identifiers. The harness repository's code is Rust, so do not
        // remove rs (if removed, all the names of code that documents mention would appear as "nonexistent
        // identifiers"). py is included for derived repositories written in Python.
        (
            "IDENTIFIER_SOURCE_EXTENSIONS",
            Value::strs(&["py", "sh", "ts", "tsx", "mjs", "cjs", "js", "json"]),
        ),
        // Picks up "a number of 2 or more + this word" as a countable claim. The words of the units are specific to the
        // repository, so **the default is empty**. If empty, that section is not shown.
        ("COUNT_UNITS", empty_list()),
        // Identifiers that may be absent from the sources (identifier → reason). **They cannot be added without writing
        // a reason** (an empty reason is not considered a declaration). If an identifier not here appears in a
        // document, the periodic review (`harness claims`) fails.
        ("IDENTIFIER_PLACEHOLDERS", Value::empty_table()),
        // .md files and directories that only the periodic review does not look at (path / a prefix ending with `/` →
        // reason). Same as above. `[docs.exempt]` also excludes from the existence check of references, so things like
        // decision records, where "it is normal that the identifiers of the time remain, but the link targets should
        // still exist", are excluded here (→ src/agents_harness/docs/documentation.md#定期精査で-commit-を止めるのは識別子だけ).
        ("CLAIMS_EXEMPT", Value::empty_table()),
        ("CLAIMS_EXEMPT_DIRS", Value::empty_table()),
        // --- Markup check (`crates/agents-harness/src/doc/check_markup.rs`) ---
        // .md files whose markup is not checked (path → reason). **They cannot be added without writing a reason**.
        ("MARKUP_EXEMPT", Value::empty_table()),
        // Directories whose markup is not checked (a prefix ending with `/` → reason). Same as above.
        ("MARKUP_EXEMPT_DIRS", Value::empty_table()),
        // Characters excluded only from the symbol rule (`symbol`). A way out so that symbols that are content rather
        // than decoration, such as units, are not dropped. Unlike excluding by file, the other rules for that file
        // remain. Strings are split into single characters and collected, so `["℃°"]` and `["℃", "°"]` are the same.
        // **The default is empty = the current set as it is.**
        ("MARKUP_ALLOW_SYMBOLS", empty_list()),
        // --- Terms check (`crates/agents-harness/src/doc/check_terms.rs`) ---
        // Words that the terms check does not look for (word → reason). **They cannot be added without writing a
        // reason** (an empty reason is not regarded as a declaration, and that word is checked). In a derived
        // repository, the words looked for by default are only the ones of the terms list marked as checked there.
        ("TERMS_EXEMPT", Value::empty_table()),
        // Directories whose prose the terms check does not look at (a prefix ending with `/` → reason). Same as above.
        // For documents that keep old terms as history, such as decision records.
        ("TERMS_EXEMPT_DIRS", Value::empty_table()),
    ]
}

/// Launch when running with multiple agents (`crates/agents-harness/src/start.rs`). Arguments added to the agents
/// started in panes, divided by role (→ src/agents_harness/docs/sessions.md#役割ごとのフラグ). If empty, nothing is added.
///
/// `${AGENT_REPO_NAME}` in a value is filled in by the launcher (the directory name of the Organizer's clone). Remote
/// Control is enabled by default so that sessions can be viewed and directed from another terminal. The default of the
/// session name's prefix is the hostname, so it is added so that they are divided by role.
fn launch() -> Defaults {
    vec![
        (
            "ORGANIZER_FLAGS",
            Value::str(
                "--model opus --effort xhigh --advisor fable --remote-control --remote-control-session-name-prefix ${AGENT_REPO_NAME}-organizer",
            ),
        ),
        (
            "WORKER_FLAGS",
            Value::str(
                "--model sonnet --effort high --advisor opus --remote-control --remote-control-session-name-prefix ${AGENT_REPO_NAME}-worker",
            ),
        ),
        // Arguments added to Codex panes. The flag system differs from claude's, so they are not
        // mixed. The default is empty, and the model and sandbox are left to the user's ~/.codex/config.toml.
        ("CODEX_ORGANIZER_FLAGS", Value::str("")),
        ("CODEX_WORKER_FLAGS", Value::str("")),
        // The keys are `worker_odd_model`, `worker_odd_effort`, `worker_even_model` and `worker_even_effort` in the settings.
        //
        // The model and the effort of a claude Worker, by the parity of its number (the odd-numbered Workers 1, 3, 5 … and the even-numbered Workers 2, 4, 6 …). Empty: nothing is added to
        // `WORKER_FLAGS`. A profile carries a model and an effort only (→ docs/decisions/restart.md#worker-のモデルと-effort-は番号が奇数か偶数かで設定のプロファイルを選ぶ).
        ("WORKER_ODD_MODEL", Value::str("")),
        ("WORKER_ODD_EFFORT", Value::str("")),
        ("WORKER_EVEN_MODEL", Value::str("")),
        ("WORKER_EVEN_EFFORT", Value::str("")),
        // The number of Workers that `harness start` launches and that `harness workers remove` does not go below (the minimum), and the
        // number that `harness workers add` does not go above (the maximum). 1 <= min_workers <= max_workers.
        ("MIN_WORKERS", Value::Int(2)),
        ("MAX_WORKERS", Value::Int(4)),
        // The number of Workers that may run in cloud sessions (`harness workers add --cloud`). Counted apart from the two above, which are of this
        // machine. 0 or more; 0 starts none.
        ("MAX_CLOUD_WORKERS", Value::Int(0)),
        // The untracked settings files (relative to the root of the clone) that are copied from the Organizer's clone into a Worker's clone when `harness start`,
        // `harness workers add`, or an Organizer's `harness restart --worker` opens or restarts the Worker's pane. A file whose destination git does not ignore is not copied.
        // An empty list turns it off.
        ("WORKER_COPY_FILES", Value::strs(&[".env"])),
        // The port that `harness start --web` makes ttyd listen on (on the loopback address only). A repository that runs `--web` next to another one sets a different number.
        ("WEB_PORT", Value::Int(7681)),
    ]
}

/// The behavior of the harness itself.
fn harness() -> Defaults {
    vec![
        // It depends on `[tasks] flow`. In the push flow: if true, at the start of a session (the session-start-tools hook), if there is a new Release,
        // upgrade with `harness sync --to` and commit, naming explicitly only the delivered files and the rewritten ones (no push). When there are
        // uncommitted changes in the files the harness touches, or in the middle of a merge or rebase, it does not upgrade and only reports. If false,
        // it only reports that a new Release exists. In the PR flow (the default) no clone upgrades at session start, whatever the value: it reports.
        // If true, the Organizer brings the Release in through a PR; if false, it does so only when the user asks.
        ("AUTO_UPDATE", Value::Bool(true)),
        // What `harness restart --worker <number> --closed`, which the Organizer runs after closing an Issue, does to the pane of the Worker in charge, so that the previous task's conversation is not carried
        // into the next task: "auto" restarts the pane in the same way as `--new` when the CLI the session runs is behind the installed one (the judgment of the watcher's automatic restart), and sends `/clear` otherwise,
        // "clear" always sends `/clear` to the idle session (the same process goes on, and the conversation id is a new one), "restart" always restarts the pane in the same way as `--new`, and "none" does nothing.
        // A Codex pane is always restarted with "auto" and "clear" (→ docs/decisions/restart.md#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る).
        ("WORKER_ON_CLOSE", Value::str("auto")),
        // The key before `worker_on_close`, read only when `worker_on_close` is not written: true is "restart" and false is "none". Written files that have it keep working.
        // The default here does not decide anything (the default of `worker_on_close` does).
        ("RESTART_WORKER_ON_CLOSE", Value::Bool(true)),
        // If true, the working directories (`tmp/claude-<8 characters>-<work name>/`) of a Worker's clone whose 8 characters are not the start of the id of any conversation that is running are deleted, by
        // `harness tmp-clean` and when the Organizer restarts a Worker's pane into a new conversation (`harness restart --worker <number>` with `--closed` or `--new`). Only when the Worker's task is over (accepted or withdrawn).
        // Directories with a file that git tracks, and names that are not of that form, are kept. false keeps them all.
        ("WORKER_TMP_CLEAN", Value::Bool(true)),
        // How many days `harness message` keeps a message file (`~/.local/state/agents-harness/messages/<id>.json`). Older ones are removed when a message is sent.
        // The store is shared by every clone of the machine, so the clone that sends decides; a short value in one clone shortens it for all.
        ("MESSAGE_KEEP_DAYS", Value::Int(14)),
        // How many lines `harness message` keeps in its log (`messages.jsonl`). The newest lines are kept when a line is added.
        ("MESSAGE_LOG_LINES", Value::Int(1000)),
    ]
}

/// The dashboard `harness watch` (`crates/agents-harness/src/watch/`; → docs/watch-design.md#設定). The keys here are those of
/// the clone group's switch and of the sections (quota, tools, services, ssh).
fn watch() -> Defaults {
    vec![
        // The directory (relative to the repository root) where the event log `watch.jsonl` is kept. It should be a place that git ignores.
        ("LOG_DIR", Value::str("log")),
        // Taking in origin: fetching and merging it, and what follows a merge (install, restarting the servers it touches, the afterPull commands). **Off by default.** Even when
        // true, `watch` refuses to pull in a clone where an agent session of this machine is running, because the merge would change the clone the agent is editing (`pull_allow_roles` below can allow a clone where only an Organizer runs). The place
        // meant for it is a separate checkout for serving, which no one edits. Looking after the dev servers (`servers`, `--start`) does not depend on this.
        ("PULL", Value::Bool(false)),
        // The versions of the CLIs (claude and codex): `<command> --version` and the newest release on GitHub, shown on the panel.
        ("TOOLS", Value::Bool(true)),
        // If true, `harness watch` installs a new release of a CLI by itself (`<command> update`, once for each running watch and each pair of release and version before the update) when the installed one is behind.
        // `harness watch --once` never installs. If false, the versions are shown and nothing is installed.
        ("TOOLS_AUTO_UPDATE", Value::Bool(true)),
        // The CLIs to watch, as "<command>=<owner>/<repo>" (the repository whose releases are read). Empty means claude and codex.
        ("TOOL_REPOS", Value::strs(&[])),
        // The API that the newest release is read from. Change it for a GitHub Enterprise server.
        ("GITHUB_API", Value::str("https://api.github.com")),
        // The status pages (statuspage.io) of the services, shown on the panel.
        ("SERVICES", Value::Bool(true)),
        // The status pages to watch, as "<name>=<URL>" (the final URL of the page, not of its summary). Empty means Claude and OpenAI.
        ("SERVICE_PAGES", Value::strs(&[])),
        // Whether the ssh-agent holds a key (`ssh-add -l`), shown on the panel.
        ("SSH_AGENT", Value::Bool(true)),
        // If true, `harness watch` asks once whether to add an ssh key (`ssh-add`) when the ssh-agent holds no key. This includes an agent that could not be reached at the start and
        // is found, empty, later. It asks only on a terminal, never under `--once`, and at most once per watch. The `add` verb on the screen works either way. If `ssh_agent` is false,
        // nothing is read, so nothing is asked.
        ("SSH_AGENT_ASK", Value::Bool(false)),
        // If true, `harness watch` restarts an agent session of this repository (its clone and the Worker clones beside it) that runs an older version of its CLI than the installed one, continuing the
        // conversation, once it has been idle for five minutes. A session is left alone when it is not idle, has text in its input box, is not in a tmux pane, or has no role and was started with flags a
        // restart would lose. A restart discards what lives in the old process: the text in the input box (the session is held while there is some), background shells, monitors and subagents (the session is not
        // `idle` while they run), and reservations to be told when it is idle. The installed version is read the same way as the `tools` section, so nothing is restarted when `tools` is false. `harness watch --once` never restarts. The `restart` verb on the screen works either way.
        ("SESSIONS_AUTO_RESTART", Value::Bool(true)),
        // The length of one tick of the activity bar under each session on the panel, in minutes. The bar's right end is now and each tick says whether the session worked in that time; the
        // number of ticks follows the terminal's width, so a longer tick shows a longer stretch. It is built from the conversation records of the live sessions (read once whole, then only what is
        // appended), and nothing is written. 0 or more than 1440 (a day) is read as 20.
        ("SESSION_TICK_MINUTES", Value::Int(20)),
        // If true, the panel shows the CPU, the memory and the load of the machine in one row above the sessions, and the CPU and memory each session uses (the agent and every process below it: the shell a tool runs in, `cargo`,
        // a dev server) as two columns of the session table. 100% is one core, as `top` shows it. It reads `/proc` of the sessions' processes once per sample (a few dozen small files) and nothing else; where there is no `/proc`
        // (macOS) nothing is shown. `harness watch --once` reads twice, 0.5 seconds apart, to have a difference to show, so it takes that much longer.
        ("RESOURCES", Value::Bool(true)),
        // If true, the session table shows each Worker's task (`harness tasks`: the Issue its clone holds and the phase) in a column, the rows of the cloud Workers show theirs, and the watch tells the Organizer of the repository, once per phase, when the session of a task is gone
        // (for three minutes without a break) or when its Worker stays idle for `TASK_IDLE_MINUTES` without reporting. It never reassigns or restarts. A repository with no tasks has no column and no notice.
        ("TASKS", Value::Bool(true)),
        // How many minutes a Worker with a task that is not reported may stay idle before the watch tells the Organizer. 0 turns this notice off (the notice for a missing session stays).
        // The default is a guess to be confirmed: it is longer than the usual wait for an answer from the Organizer and far shorter than a stop nobody notices for half a day.
        ("TASK_IDLE_MINUTES", Value::Int(30)),
        // If true, the watch delivers the requests of `[schedule]` that the owner of the machine approved (`harness schedule approve`) to the Organizer of the repository at their times. The watch only
        // writes a message; it runs no command and no script. `harness watch --once` delivers nothing. With no request written in `[schedule]`, nothing is delivered whatever this says.
        ("SCHEDULE", Value::Bool(true)),
        // If true, the watch tells the Organizer of the repository it runs in, once, when the free space of the file system the resources read (the one the directory the watch was started in is on) falls under a tenth of the whole, which is
        // when the `MACHINE` row turns yellow. It tells again when the space has been back over the line and falls under it again, once an hour has passed since the last notice if the space is still under the line then (no more than one notice an hour). The watch remembers this in memory only, so a restart tells again if the
        // space is still low, and two watches on the machine tell twice. It only tells: nothing is deleted. It needs `resources`; with that off nothing is read and nothing is told. `harness watch --once` tells nothing.
        ("DISK", Value::Bool(true)),
        // If true, the watch reads GitHub about once a minute (conditional requests, with `gh`) for each repository that has an Organizer session on this machine and an origin on GitHub, and tells the Organizer
        // about new comments on Issues and pull requests, comments on lines, and reviews: what each one is, its number, the relation of its writer, and its address. Nothing that somebody wrote is in the message.
        // What an agent on this machine wrote is not told. `harness watch --once` asks nothing.
        ("GITHUB_COMMENTS", Value::Bool(true)),
        // If true, the watch writes the events log: each session's changes of state, the movements of the quota windows, and a sign that the writer is alive, as fields, in month files outside every clone
        // (`${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/events/`). `harness stats` totals them up. Only one watch on the machine writes at a time, and what it records follows that watch's own settings
        // (a watch that reads no quota writes no quota). Sessions whose process has another `HOME` (the tests' fakes, an isolated measurement) are not written.
        ("EVENTS", Value::Bool(true)),
        // How many days after a month ends its file is kept. The watch deletes a file whose whole month is older than this (the month the boundary falls in is kept whole). 90 is the user's decision.
        ("EVENTS_KEEP_DAYS", Value::Int(90)),
        // true if the screen draws the recent course of each quota window (12 columns at the end of its row, over the length its name gives: `5h` shows 5 hours, `7d` 7 days, anything else a day) and shows past waiting in the
        // sessions' activity bars, both read from the events log. false stops the columns, the past waiting, and the reading of the log (the sessions' bars are then what their record says). The columns are drawn only where the
        // row with them fits the terminal's width, and add no row. `--once --json` carries the same in `quotas[].windows[].trend`.
        ("TREND", Value::Bool(true)),
        // The quota section: the usage windows of Claude and Codex. It reads the credentials on disk, asks the usage endpoint at most once a minute (and prefers a cache
        // another program on the machine wrote), and asks `codex app-server`. Even when false, the quota is read if a window is to be opened below, because that decision
        // needs it.
        ("QUOTA", Value::Bool(true)),
        // Opening a closed five-hour window: sends one message (`claude -p --setting-sources user --model haiku hi`, `codex exec --skip-git-repo-check -m gpt-6-luna hi`, from an empty directory; it names the cheapest model, since all it does is open the window) when the window is found
        // closed. **Off by default: it spends a message of the plan, so only this setting turns it on.** `true` is both CLIs, whenever the window is closed. `harness watch
        // --once` never sends. `--quota-session` and `--quota-session-at` count only where no `quota_session*` key is written.
        ("QUOTA_SESSION", Value::Bool(false)),
        // The times (24-hour `HH:MM`, in the clock of the machine) to open a window at, for both CLIs. Naming times is asking for the session: the automatic mode goes
        // off, and between the listed times a closed window stays closed. A time already past when the watch starts is not made up.
        ("QUOTA_SESSION_AT", Value::List(Vec::new())),
        // The directory the message is sent from (relative to the repository root). Empty is an empty directory of this user's under the cache directory, named after the repository:
        // not a repository, so no project's instructions are read into a message whose only purpose is to exist.
        ("QUOTA_SESSION_CWD", Value::str("")),
        // One CLI's own setting. "" follows the setting above, "on" turns this CLI on (alone: it does not turn the other on), "off" turns it off. A key names only its
        // own CLI.
        ("QUOTA_SESSION_CLAUDE", Value::str("")),
        // The times for Claude only, replacing the times above for it (this alone turns Claude on). Cannot be written beside "off".
        ("QUOTA_SESSION_CLAUDE_AT", Value::List(Vec::new())),
        // The same two keys for Codex.
        ("QUOTA_SESSION_CODEX", Value::str("")),
        ("QUOTA_SESSION_CODEX_AT", Value::List(Vec::new())),
        // The branch the clone group watches and may merge into. `watch` does not pull on any other branch.
        ("PULL_BRANCH", Value::str("main")),
        // The remote branch, as "<remote>/<branch>". Empty means "origin/<pull_branch>".
        ("PULL_REMOTE", Value::str("")),
        // The roles (`AGENT_ROLE`: `organizer`, `worker`) whose sessions may be in the clone when it is pulled into. By default (empty) any agent session working in the clone
        // makes `watch` refuse the pull. With `["organizer"]`, the pull is allowed in a clone where every session is an Organizer, which does not implement the Workers' tasks.
        // A session whose role cannot be read (no `AGENT_ROLE`, as with one started by hand) is never allowed, whatever is written here. Writing `worker` is the user's responsibility:
        // the merge changes the files the Worker is editing. Uncommitted changes that the merge would overwrite still stop the pull.
        ("PULL_ALLOW_ROLES", Value::strs(&[])),
        // Paths that must never arrive from the remote, as "<prefix>=<reason>": anything this checkout is the one that writes. One incoming path under a prefix stops the pull.
        ("PULL_BLOCKED", Value::strs(&[])),
        // Paths (whole, not prefixes) that mean the dependencies moved, so `<package manager> install` runs and every server restarts. Empty means package.json and the lockfile.
        ("PULL_DEPENDENCY_PATHS", Value::strs(&[])),
        // Commands to run after a pull that brought something in, as [[watch.after_pull]] tables (label, command, args, run_on). Every one is tried, even after one failed.
        ("AFTER_PULL", Value::List(Vec::new())),
        // The dev servers, as [[watch.servers]] tables (id, script, label, build, pre_start, detached, restart_paths, ignore_paths; or start, stop, probe instead of script).
        ("SERVERS", Value::List(Vec::new())),
    ]
}

/// The language. The display language is decided by the environment
/// (`crates/agents-harness/src/i18n/language.rs`), and this value is used when the environment does not indicate a language
/// (→ src/agents_harness/docs/configuration.md#表示の言語).
fn language() -> Defaults {
    vec![
        // "ja" or "en". The language of the text that remains in the repository (the note in the template, and commit messages when `github` is not written), and of the delivered documents and role prompts, is also decided by
        // this value. The default is en.
        ("REPOSITORY", Value::str(crate::i18n::Lang::En.code())),
        // "ja" or "en", or empty. The language of the text that goes to GitHub: titles, bodies, comments and reviews of Issues and pull requests, commit messages (also the ones the harness writes, and the subject and body of a squash merge),
        // and the body of a Release. Documents, code comments, the messages between agents and the replies to the user are not covered. Read from this file only, not from the environment. Empty (the default), not written or not a
        // language: the language of the repository (`repository`), which is how this text was written before this key existed.
        ("GITHUB", Value::str("")),
        // "ja" or "en". The language the agents write the messages they send to each other in (`harness message send`, SendMessage, the summary and body of `harness tasks report`, the reason of
        // `harness tasks reject`), and the language of the text the harness itself puts into such a message (`harness tasks assign`, `report`, `reject`, the notices of the watch). Issues, commit messages, documents and the
        // replies to the user are not covered: they have their own keys or follow the language of the repository. It is read from this file only, not from the environment, so that the agents of one repository do not mix languages. The default is en.
        ("MESSAGE", Value::str(crate::i18n::Lang::En.code())),
        // "ja" or "en", or empty. The language the Organizer writes its replies to the user in: its answers, its reports to the user and its questions to the user (`crates/agents-harness/src/i18n/reply.rs`). Issues, commit messages, pull request
        // titles, bodies and comments, and documents are not replies: they follow `github` or the language of the repository. A session that has this role is told the value when it starts and after a compaction. Read from this file only, not from the
        // environment. Empty (the default), not written or not a language: the language of the repository (`repository`), which is how the replies were written before this key existed.
        ("ORGANIZER_REPLY", Value::str("")),
        // "ja" or "en", or empty. The same as `organizer_reply`, for the Worker.
        ("WORKER_REPLY", Value::str("")),
    ]
}

/// The conversations the hooks keep outside the clones, and `harness recall` searches (`crates/agents-harness/src/recall/`; → docs/decisions/recall.md#既定は保管し残す期間は-365-日).
fn recall() -> Defaults {
    vec![
        // If true, the hooks keep what a session said (the words of a person and of the agent, and the commands the agent typed; not the output of tools, nor its thinking) in a file outside the clone
        // (under XDG_STATE_HOME; ~/.local/state when unset: agents-harness/recall/), readable by the owner only, so that it can be searched after the host has deleted its own record (Claude deletes
        // records older than 30 days). It can hold a secret that was typed or pasted into a session; nothing is sent out, and no secret is looked for or removed. **On by default.** If false, nothing is kept (what was kept stays until it expires).
        ("ENABLED", Value::Bool(true)),
        // How many days after the last write of a session its file is kept. 0 keeps it for ever. The days are counted from the last item added, so a session that goes on keeps its older items past this number of days.
        ("KEEP_DAYS", Value::Int(365)),
    ]
}

/// The requests the watch delivers to the Organizer at fixed times (`crates/agents-harness/src/schedule/`; → docs/decisions/schedule.md#決まった時刻の依頼は承認した定義だけを-organizer-へ文として届ける).
fn schedule() -> Defaults {
    vec![
        // How many hours past its time a request may still be delivered. A round older than this is not delivered and is only recorded as missed. Only the newest due round of a request is ever a
        // candidate, so the rounds missed before it are never made up one by one. 0 delivers only a round that is not late.
        ("LATE_HOURS", Value::Int(12)),
        // The requests, as [[schedule.items]] tables. A table has `name` (letters, digits, `_` and `-`, up to 32), `message` (the text delivered; up to 4 KiB), and one of `at` ("HH:MM" in the clock of the machine;
        // with `days`, a list of "mon" to "sun", for the days it is delivered; every day when not written) or `every_hours` (1, 2, 3, 4, 6, 8 or 12: from 00:00 of the local day). The default is no request. **A request
        // is delivered only after the owner of the machine approves its definition on a terminal (`harness schedule approve`), and a changed request needs the approval again.** The text reaches the Organizer as a
        // message from `harness`, the text of the request that the owner approved, not an instruction of the user.
        ("ITEMS", Value::List(Vec::new())),
    ]
}

/// The commands that run at fixed moments of the work of the agents (`crates/agents-harness/src/phases/`; → docs/decisions/phases.md#決まった時点フェーズに回すコマンドを設定に書き確認なしで回す).
fn phase() -> Defaults {
    vec![
        // The commands that `harness workers add` runs after the Worker's clone is prepared and before its pane is opened, as [[phase.worker_add]] tables. A table has `command` (the program), and may have `label`
        // (what the messages call it; the command by default), `args` (a list of texts), `timeout_seconds` (1 to 3600; 600 by default; the command and its children are stopped when it passes) and `required`
        // (true stops the operation when the command fails; false by default, which warns and goes on). They run one by one in the order written, in the root of the Worker's clone, with the environment that `mise env`
        // resolves there and `HARNESS_PHASE*` variables. The default is no command. **They run without any confirmation, from the settings committed at HEAD of the Organizer's clone: read the [[phase.*]] of a
        // repository you do not trust before you use it.**
        ("WORKER_ADD", Value::List(Vec::new())),
        // The commands that `harness workers remove` runs after the pane is closed, as [[phase.worker_remove]] tables (the keys, the order, the directory and the confirmation are those of worker_add; the directory is
        // the clone that stays).
        ("WORKER_REMOVE", Value::List(Vec::new())),
        // The commands that `harness tasks accept` runs after the acceptance is recorded, as [[phase.task_accept]] tables (as worker_add; the directory is the clone of the Worker that had the task, and the commands run
        // only when the sessions in that clone are all idle).
        ("TASK_ACCEPT", Value::List(Vec::new())),
        // The commands that the start of a Claude session runs, as [[phase.session_start]] tables (as worker_add, from the settings committed at HEAD of the clone of the session itself, in that clone; `required` is not allowed, and
        // `timeout_seconds` is 1 to 300, 60 by default, because the session waits for them). A Codex session does not run them: the harness has no SessionStart hook for Codex.
        ("SESSION_START", Value::List(Vec::new())),
    ]
}

/// How the Workers and the Organizer hand the work over: the flow (a pull request, or a push to the default branch) and the way a pull request is merged (`crates/agents-harness/src/tasks/`; → docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ).
fn tasks() -> Defaults {
    vec![
        // "local" or "cloud". Where the checks of a Worker's pull request are run before the merge. "local": the Organizer runs them on this machine. "cloud": `harness cloud-check` has them run in a Claude Code cloud session
        // (`[node] install` when there is one, then PUSH_CHECK, then the commands named with --also) and reads the result from the pull request. It is read from the settings committed at HEAD of the Organizer's clone. The default is "local".
        ("PR_CHECKS", Value::str("local")),
        // "push" or "pr". The flow a Worker works in. "push": the Worker works on the default branch and pushes to it, and the Organizer reads the pushed commits. "pr": the Worker works on a branch, opens a pull request
        // whose body says `Fix #<issue>`, and the Organizer reviews it in the pull request and merges it. The flow is read from the settings committed at HEAD of the clone, and `harness tasks assign` writes the value it read into the task, so a
        // task keeps the flow it was assigned under. In "pr", `harness tasks assign` and `report` stop when a pull request cannot be made (the origin is not on GitHub, `gh` is missing or not logged in), and the guard denies a push
        // from a Worker's clone or a cloud session to the default branch. The default is "pr" (a repository that works in the push flow writes `flow = "push"`).
        ("FLOW", Value::str("pr")),
        // "squash" or "merge". How the Organizer merges a pull request when the flow is "pr": `gh pr merge --squash` (one commit per Issue on the default branch) or `--merge` (a merge commit). Read at assignment and written into the task, as the flow.
        // The default is "squash".
        ("MERGE_METHOD", Value::str("squash")),
        // The check a Worker runs before it pushes in the PR flow, as an argument list (no shell reads it): the program first. The session-start notice tells a Worker this check, and the role prompt says "the check the notice names".
        // It is read from the settings committed at HEAD of the clone, and is not written into the task. The default is `["harness", "check"]`; a repository that checks another way writes its own list.
        (
            "PUSH_CHECK",
            Value::List(vec![Value::str("harness"), Value::str("check")]),
        ),
    ]
}

/// The sections of the distributed settings → the default values of each section. The order is the order written in the
/// template (init) and the order the check looks at.
pub fn section_defaults() -> Vec<(&'static str, Defaults)> {
    vec![
        ("guard", guard()),
        ("advisory", advisory()),
        ("session", session()),
        ("git", git()),
        ("github", github()),
        ("node", node()),
        ("linters", linters()),
        ("coverage", coverage()),
        ("size", size()),
        ("docs", docs()),
        ("launch", launch()),
        ("harness", harness()),
        ("watch", watch()),
        ("recall", recall()),
        ("schedule", schedule()),
        ("phase", phase()),
        ("tasks", tasks()),
        ("language", language()),
    ]
}

/// The default values of one section. Empty for an unknown section.
pub fn defaults(section: &str) -> Defaults {
    section_defaults()
        .into_iter()
        .find(|(name, _)| *name == section)
        .map_or_default(|(_, defaults)| defaults)
}

/// The default value of that name in a section's defaults. None if the name is not there.
pub fn find<'a>(defaults: &'a Defaults, name: &str) -> Option<&'a Value> {
    defaults.iter().find(|(key, _)| *key == name).map(|(_, value)| value)
}

/// The default integer of that name in a section. 0 if the name is not there or is not an `Int`. A reading that puts an
/// out-of-range value back reads it from here, so that it holds no copy of the number.
pub fn int(section: &str, name: &str) -> i64 {
    match find(&defaults(section), name) {
        Some(Value::Int(number)) => *number,
        _ => 0,
    }
}
