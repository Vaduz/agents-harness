# Settings

This document defines how the values specific to a repository are given to the harness. The settings file that
`harness init` writes holds no repository-specific value. The harness works with nothing written, but the rules that
use those values do not apply.

# The settings file

- Repository-specific values are written only in `.config/agent-harness.toml`.
- The harness reads this file under the root of the target repository. It is read in one place,
  crates/agents-harness/src/config/mod.rs of agents-harness.
- The root is decided from the cwd and `CLAUDE_PROJECT_DIR`
  (→ [Where files are / Which repository a command acts on](./layout.md#which-repository-a-command-acts-on)).
  The place that decides it is `find_root` in crates/agents-harness/src/config/repo_root.rs.
- When the file is missing, cannot be read, or is broken as TOML, everything runs with the defaults and one line says so.
- A key whose value has the wrong type runs with its default, and the same line says so.
- A missing or broken file is never a reason to deny.
- Deleting the settings must not loosen the rules.

# Keys and defaults

The keys that can be written in `.config/agent-harness.toml`, their values when not written, and their meanings are
defined in `section_defaults` in crates/agents-harness/src/config/defaults.rs of agents-harness.

- In a derived repository, the commented lines of its own settings file show the keys and the defaults.
  `harness config get <section>.<key>` prints the value in effect.
- The list of keys and the defaults are copied neither into TOML nor into documents. With a copy, one of the two
  stays out of date.
- The hooks, the checkers, doctor and init read the same list.
- When a key written in the TOML is not in the list, doctor fails it as an "unknown key", so that a misspelled key
  does not stay without effect.
- The names inside a key whose value is a table (a table whose names you choose) are not treated as unknown keys.

# Editing the settings

Write the settings by editing the file by hand or with `harness config`. The usage is in `harness config -h`.

- `harness config` (no argument) works on a terminal and asks, one by one, about the keys often decided when the
  harness is introduced. For each key it shows the current value, the default and the meaning.
- The list of the keys it asks about is `ASKED` in crates/agents-harness/src/configure/keys.rs of agents-harness. It
  is not copied into this document.
- `harness config get <section>.<key>` prints the value in effect and whether it is written in the settings file or
  is the default.
- `harness config set <section>.<key> <value>` writes one key.
- A write replaces, adds or removes only the line of the given key. The other lines (comments, the order, the line
  endings) do not change.
- The lines that change are shown before the write. With `--check`, they are only shown and nothing is written.
- It reads the result back, and unless exactly the given key has changed, it stops and writes nothing.
- An unknown key, a value whose type differs from the default's, and a table key are not written: the reason is
  printed and it stops.
- A value equal to the value in effect is not written.
- Giving the default to a key that is not written adds no line. The line of `[language] repository` is the exception:
  it is added.
- Setting a written key to its default writes that value, so the given value stays when the default of the harness
  changes.
- In a clone that declined the settings unit `config`, setting a written key to its default removes the line, because
  doctor makes a line that holds the default a `defect` in such a clone.
- When standard input is not a terminal, `harness config` (no argument) asks nothing, prints the reason and stops. An
  agent uses `get` and `set`.
- When the settings file does not exist, `harness config` and `set` print the reason and stop; init is what places
  the file. `get` prints the default.

After writing, confirm with `harness doctor`.

# The distributed settings template

`.config/agent-harness.toml` is a file that the user writes. init places a file that has one line
`# key = <default>` for each key. The value of a line applies once its comment is removed.

- The only active line is the `repository` line of `[language]`. init writes the language of the repository in it.
- The settings seed (the contents that `harness template apply` applies) holds this line active too, so that the
  language of the documents and seeds of a created clone does not change when the default language of the harness
  changes.
- The values in the comments only show the defaults in the code (→ [Keys and defaults](#keys-and-defaults)).
- doctor checks that the commented lines match the defaults in the code. If they differed, removing a comment alone
  would change the behavior.
- When a key is in the code defaults and has no line (a key added by an upgrade), doctor shows the line to add as a
  note. The item stays `implemented`; it is made neither `defect` nor `partial`, so that an upgrade does not force you
  to edit the settings.
- For a table (such as `[docs.path_placeholders]`), the file that init places has only the commented section header.
  You write the contents.
- The settings seed declares, as real values in the tables, the names that the seed documents (such as
  `docs/harness/overview.md`) refer to, so that the document checks do not fail on the seed documents right after it
  is applied.
- A value that only the checks of the harness repository itself need is written neither in the distributed settings
  template nor in the seed.

A clone that has the settings unit `config` in `declined` of its seed record
(`.config/agent-harness-template.toml`) does not use the distributed settings template. In such a clone, doctor
behaves as follows.

- It does not check keys that have no line, tables that have no section header, or the values of commented lines. It
  shows no line to add and gives no `defect` for them.
- It gives `defect` (the invocation aspect is `fail`) only when a key written without the comment has the same value
  as the default in the code.
- The guidance names that key as `section.key`. Removing the line gives the default used when nothing is written.
- The `repository` line of `[language]` is not subject to this condition.

The judgment for the harness repository and for a clone that has not declined the settings unit is not changed by
this.

# The `[guard]` and `[advisory]` sections

- `[guard]` configures the side that stops operations: commands that cost money or cannot be undone, limit flags,
  paths that must not be discarded, and so on.
- The generic rules apply even when `[guard]` is empty (→
  [hooks.md / Repository values of the guard are in the settings](./hooks.md#repository-values-of-the-guard-are-in-the-settings)).
- `[advisory]` configures the side that does not stop operations: formatting, lint, the record of edited files, and
  notices.
- Formatting and lint start the argv written in the settings as it is. When a command is empty, that formatting or
  lint does not run.
- The record of edited files is kept whatever the settings are.

# Turning behaviour on and off

A repository that takes in the harness wants to change more than values. Rules can be turned on and off in the
settings, with the code of the rules left in place.

- On / off is written in the same `.config/agent-harness.toml` as the values. No other place for settings is added.
- A switch over a rule that existed before the key was added leaves the behavior as it was when nothing is written.
- A new rule that is on by default is the exception, today only `[git.pre_commit] key_check`, because a commit that
  holds an API key has to be stopped also in a repository that wrote no setting.
- So in a repository that wrote no setting, commits that add a line with the shape of an API key are stopped after an
  upgrade.
- Switches of functions are outside this rule. Their defaults are decided one by one and some are on, so an upgrade
  can bring a function that runs without a setting. Check the value in the list in
  [Keys and defaults](#keys-and-defaults) or with `harness config get <section>.<key>`.
- What can be switched is only whether a rule applies. No setting that changes how strict it is when it applies (such
  as turning deny into ask) is made, because the repository that takes in the harness cannot judge how severe an
  accident is.

# The `[recall]` section

`[recall]` configures the keeping of what sessions said. It is on by default and has two keys, `enabled` and
`keep_days`. When neither is written, the hooks keep what a session said.

- What is kept is the text of what a person and the agent said, and the commands the agent ran. The commands include
  Bash commands, the paths of edited files, and messages to other sessions.
- The output of tools and the agent's thinking are not kept.
- A long text is cut at 4000 bytes.
- It is stored outside the clone, in `${XDG_STATE_HOME:-~/.local/state}/agents-harness/recall/`, readable by the
  owner only.
- Nothing is sent off the machine. `harness recall` is the command that searches it.
- What is kept stays after the host has deleted its own record of the conversation. Claude deletes records older than
  30 days.
- The default of `keep_days` is 365, and 0 never deletes.
- The days are counted from the last item added to the session. In a session that keeps being added to, older items
  stay past the number of days.
- A secret that was typed or pasted (a token, for instance) can be in what is kept. It cannot be found and removed
  reliably, so it is not removed.
- A repository that does not want what was said to be kept writes `enabled = false`. What is already kept stays until
  `keep_days` has passed.

The reason the default is on is in agents-harness's decision record recall.

# The `[session]`, `[git]` and `[launch]` sections

`[session]` configures the session name.

- With `rename = false`, the harness does not name the session.
- `format` replaces four placeholders: `{root}`, `{id}`, `{task}` and `{role}`.
- When `format` has a placeholder that is not known, the session is named in the default form, so that a mistake in
  the settings does not leave a session without a name.
- `{role}` is the value of the environment variable `AGENT_ROLE`. The layout of `harness start` adds it to the
  command of each pane
  (→ [Starting and managing sessions / Session names and Remote Control](./sessions.md#session-names-and-remote-control)).
- A session that has a role is named in the `role_format` form. Without a role, or with an empty `role_format`, the
  `format` form is used.
- The key `role_env` was retired. It is ignored even when written, so you may delete it. The variable the role is
  read from is always `AGENT_ROLE`.

`[git]` turns 6 git rules on or off: staging everything, pathspec, force push, `--no-verify`, a push that deletes a
remote branch or mirrors, and a temporary index.

For the following two keys of `[launch]`, the behavior is described in
[Starting and managing sessions](./sessions.md#starting-and-managing-sessions).

- `worker_copy_files` is the list of files git does not track that are copied from the Organizer's clone to a
  Worker's clone when a Worker pane is opened or restarted. The paths are relative to the root of the clone.
- The default of `worker_copy_files` is `.env`, and an empty list copies nothing. A file whose destination git does
  not ignore is not copied (→
  [Starting and managing sessions / Files copied to Worker clones](./sessions.md#files-copied-to-worker-clones)).
- `web_port` is the port the ttyd started by `harness start --web` listens on. It listens on the loopback address
  `127.0.0.1` only, and the default is 7681.
- When several repositories use `--web`, change `web_port` for each repository (→
  [Starting and managing sessions / Using the session from a browser](./sessions.md#using-the-session-from-a-browser)).

# The `[git.pre_commit]` section

`[git.pre_commit]` configures the checks run before a commit. `steps` lists steps that each have an id and a cmd.
The runner does not depend on any language
(→ [doctor and checks / Checks before a commit](./checks.md#checks-before-a-commit)).

- The caller's `PYTHONPATH` does not reach the steps: the harness executable removes it from its environment when it
  starts, whether it is started through the bootstrap or directly.
- A check that needs `PYTHONPATH` sets it in its cmd (for example `PYTHONPATH=src pytest`).
- The steps receive the environment variables that git passed to the hook (`GIT_*` such as `GIT_INDEX_FILE`) as they
  are. With `git commit -- <path>` too, `git diff --cached` in a step reads what goes into that commit.
- The steps of the harness's own checks run with `GIT_*` removed.
- `key_check` (default true) checks whether an added line has the shape of an API key or a private key. Its
  exceptions are written in `key_check_allow`
  (→ [doctor and checks / Checking added lines for keys](./checks.md#checking-added-lines-for-keys)).
- `enabled = false` stops all the checks before a commit, the check for keys included.
- `key_check = false` stops only the check for keys.

# The `[github]` and `[node]` sections

`[node]` configures whether to run the Node tools, and the checks the repository runs (`[node.commands]`) (→
[Language guard and tools](./languages.md#language-guard-and-tools),
[Language guard and tools / Registering a command for a Node check](./languages.md#registering-a-command-for-a-node-check)).

`[github] workflows` chooses whether to use the CI workflow that the harness manages
(`.github/workflows/harness-checks.yml`).

- When true (the default), sync delivers this workflow.
- When false, sync does not deliver it, and the next sync deletes one that was delivered before. The item GH-token
  becomes `disabled`.
- The delivered workflow is for github.com. With another GitHub, such as GitHub Enterprise, set `workflows = false`
  and write your own workflow.
- The vulnerabilities of dependencies are watched not by a workflow but by the Dependabot alerts and security updates
  of the repository. The item GH reads their state with the GitHub API, and doctor does not change them.
- The keys `dependabot`, `audit_runner` and `audit_level` were retired. They are ignored even when written, so you may
  delete them.

For the step that installs the harness in CI (for example `.agents/harness/bin/bootstrap install`), pass the job's
token in the env of that step.

```yaml
env:
  MISE_GITHUB_TOKEN: ${{ github.token }}
```

- No secret has to be made.
- The github backend of mise fetches Release assets through the GitHub API. Requests without a token are limited to
  60 an hour per IP, and the runners GitHub provides share IPs, so the install can fail with 403.
- Write the token in the env of the installing step itself, because a jdx/mise-action in an earlier step does not
  necessarily pass a token on to later steps.
- Up to v5.1.0, jdx/mise-action by default writes the workflow's token to `MISE_GITHUB_TOKEN` for the later steps;
  from v5.1.1 it writes it only when `persist_github_token` is true (from the description of v5.1.1 in the Releases of
  jdx/mise-action).

The item GH-token of doctor checks whether the token is passed.

- For each job of a workflow, it finds the first step that installs the harness and checks whether the job's token or
  a secret reaches it.
- A step on a runner GitHub provides that gets no token is a `defect`.
- A step whose form cannot be read or confirmed is not counted, and the note says that it is not checked.
- When no step has a readable form, the item is `skipped`.
- Whether a secret exists and which permissions it has cannot be told from the local clone, so they are not checked.

# The `[docs]` section

`[docs]` is the settings that the document checks share (→ [Writing documents](./documentation.md#writing-documents)).
`enabled = false` stops `harness docs`, `markup`, `terms`, `claims` and `drift`.

- `require_anchor` requires a heading in links to `.md` files.
- `require_index_coverage` checks that the table of contents points to every heading directly under `roots`.
- `require_adr_qualifier` requires an external ADR to be written as `<repository name>'s ADR NNNN` (in Japanese,
  `<リポジトリ名> の ADR NNNN`).
- `path_extensions`, `code_extensions` and `identifier_source_extensions` give the extensions to scan.
- `allow_suffix_match` is false by default: a path is checked for an exact match relative to the repository root.
- `count_units` gives the unit words picked up as countable claims. It is empty by default.
- `markup_allow_symbols` gives characters that the symbol rule leaves out. It is for symbols that carry content, such
  as units. Unlike an exclusion by file, the other rules still apply to the file.
- Write `markup_allow_symbols` before the tables (`[docs.xxx]`). Written after them, it is read as a key of that
  table.

The `.md` files and directories that are not checked are listed in the exclusion tables.

- The exclusion tables are `[docs.exempt]`, `[docs.exempt_dirs]`, `[docs.claims_exempt]`,
  `[docs.claims_exempt_dirs]`, `[docs.markup_exempt]` and `[docs.markup_exempt_dirs]`.
- A `_dirs` table names a directory by a prefix that ends with `/`.
- List a directory whose contents increase and decrease every day in a `_dirs` table. When files are listed one by
  one, the added files are checked.
- `[docs.exempt]` and `[docs.exempt_dirs]` apply to both the check that references exist and the periodic review.
- The two `claims_exempt` tables apply only to the periodic review, and the two `markup_exempt` tables only to the
  markup check.

Names that need not exist are declared in the declaration tables.

- `[docs.path_placeholders]` declares paths that need not exist.
- `[docs.identifier_placeholders]` declares identifiers that need not be in the sources.
- `[docs.script_placeholders]` declares command names that need not be in `scripts` of `package.json`.
- In a repository without `package.json` at the root, the check that `script_placeholders` belongs to does not run.
- The delivered harness documents are not checked in a derived repository, so the names in them need not be declared
  (→ [doctor and checks / Git hooks and steps](./checks.md#git-hooks-and-steps)).
- An entry of an exclusion table or a declaration table cannot be added without a reason.

# The `[watch]` section

These are the settings read by `harness watch` (the dashboard) and by doctor's item T15 (the lag of the claude and
codex versions). How to use the dashboard is described in docs/dashboard.md of the harness. The keys and
their defaults are not copied here; see `watch` in `section_defaults`
([Keys and defaults](#keys-and-defaults)). What is placed here are
the decisions about how the keys are laid out, which cannot be seen by reading the keys alone.

- The machine group (sessions, quota, tools, services, ssh) is on by default. Even when `[watch]` is empty, only the
  machine group runs. No per-user settings file (under the home directory) is added, to keep the settings in one file
  (→ [The settings file](#the-settings-file)).
- The activity bar of a session follows the SESSION section and has no switch of its own. The only thing the settings
  carry is the length of one tick (`session_tick_minutes`, in minutes); the number of ticks follows the terminal's
  width, and the glyphs are fixed.
  - The history is built from the `timestamp` of the conversation record of each live session (Claude's jsonl,
    Codex's rollout). For Claude, it is the time that has a `user` or `assistant` line plus the spans of
    `turn_duration`; for Codex, it is from `task_started` to `task_complete` (or `turn_aborted`).
  - A tick is busy, idle, or none, and waiting is carried
    only by the last tick, and only when the STATUS of that session is waiting.
  - 0 and more than a day (1440 minutes) are read as the default, 20.
- The resources (the CPU, memory and load of the machine, and the CPU and memory of each session) are on by default, with one key, `resources`. The interval
  is not a key of its own; it is that of the sessions' reading (`--sample`).
  - The reading uses the `ps` table the sessions reader already holds each time, and reads `/proc/<pid>/stat` only of the processes below it.
  - Where there is no `/proc` (macOS), nothing is shown whatever the setting.
- The display of Workers' tasks (`harness tasks`) and the notices about them are on by default, with two keys, `tasks` and `task_idle_minutes`.
  - When `tasks` is true, the session table shows a column for the task (the Issue and the phase) only while some session has one, and the watch tells the Organizer of the repository, once per phase, when the session of a Worker that holds a task has been gone for three minutes without a break, and when the Worker has stayed idle for `task_idle_minutes` minutes without reporting. It never reassigns or restarts. A repository that does not use tasks sees neither the column nor the notices.
  - The default of `task_idle_minutes` is 30, and 0 turns off only the idle notice (the notice for a missing session stays). The idle time is counted from the later of two moments: when the session became idle, and when the phase of the task began (the assignment, or a rejection). It is not counted while the message that carries the task is still held. The reason for 30 and the intervals between a message and its reply that were measured are in the decision record tasks of agents-harness.
- The delivery of requests at fixed times is on by default, with one key, `schedule` of `[watch]`. The requests themselves are written in a separate section, `[schedule]` (`late_hours` and `items`), and the default is no request at all.
  - When `schedule` is true, the watch delivers, at their times and as messages to the Organizer of the repository, only the definitions among the requests of `[schedule]` that the owner of the machine approved with `harness schedule approve`. What is delivered is a text only; no command and no script is run. The text of a request is committed, so a request that is not approved and a request that was changed are not delivered (the place, the shape and the reasons are in the decision record schedule of agents-harness). `harness watch --once` delivers nothing.
  - The requests are written as an array of `[[schedule.items]]` tables. `late_hours` (default 12) is how many hours past its time a round may still be delivered; a round past it is only recorded as missed.
- The notice about the free space of the disk is on by default, with one key, `disk` of `[watch]`. There is no key for the line (a tenth of the whole).
  - When `disk` is true, the watch tells the Organizer of the repository, once and by a message, when the free space of the file system the resources read (the one the directory the watch was started in is on) falls under a tenth of the whole (the line at which the `MACHINE` row turns yellow). When the space has been back at the line or over it and falls under it again, it tells once an hour has passed since the last notice if the space is still under the line then (no more than one notice an hour). It only tells: nothing is deleted.
  - With the resources not read (`resources` false) the space is not read, so there is no notice either. `harness watch --once` tells nothing. The watch keeps only what it remembers in memory, so a restart tells again if the space is still low, and two watches on the machine tell twice.
- The events log (the structured record the watch writes) is on by default, with two keys, `events` and `events_keep_days`.
  - When `events` is true, the watch writes each session's changes of state, the movements of the quota windows and a sign that the writer is alive into month files outside every clone (the place, the shape and the reasons are in the decision record events of agents-harness). Only one watch on the machine writes at a time, and what it records follows the settings of the watch that is writing (a watch that reads no quota writes no quota). `harness watch --once` writes nothing.
  - The default of `events_keep_days` is 90, and the watch that is writing deletes a month file once that many days have passed since its month ended. How many and which were deleted is shown in the screen's events.
- The screen's trend (the recent course of each quota window, and the past waiting in the sessions' activity bars) is on by default, with one key, `trend`.
  - While `trend` is true, the screen draws a 12-column trend at the end of each quota window's row, and, in the past ticks of the sessions' activity bars, the waiting that the events log saw. Both only read the events log (`events` above) and write nothing. Setting it to false stops the columns, the past waiting, and the reading of the log.
  - The span shown is not a setting: it is the length the end of the window's name gives (`5h`, `7d`; a name that cannot be read is a day). How much is read, and how a stretch with no value is treated, are in agents-harness's decision record events.
- The clone group (pulling origin and restarting the dev servers) is off by default, and taking in origin (`pull`) and looking after the dev servers are decided separately. How to use it is in "Clone group" of docs/dashboard.md of the harness.
  - `pull` is the switch for taking in origin (fetch, merge, install, restarts, and afterPull), not the switch for
    looking after the dev servers. The servers written in the settings (`[[watch.servers]]`) and the servers of
    `--start` are subject to reading their state, the verbs, the access panes, and starting at startup, whatever
    `pull` is and whether or not an agent works in the clone.
  - Even when `pull` is on, `watch` refuses only the pull in a clone where an agent session of this machine is working.
  - What refuses the pull is chosen with `pull_allow_roles` (a list of roles; empty by default). The pull is allowed only when
    the role (`AGENT_ROLE`) of every session in the clone is exactly one of the listed ones. When it is empty, any agent
    session refuses it. A session whose role cannot be read refuses the pull whatever the list holds.
  - In an allowed clone, the refusal for an uncommitted change that overlaps the incoming paths and `pull_blocked` still apply as
    before.
- The keys of the clone group take two forms.
  - What holds one value or a list of strings is a flat key, not a table (`pull`, `pull_branch`, `pull_remote`,
    `pull_allow_roles`, `pull_blocked`, and `pull_dependency_paths`). An entry of `pull_blocked` is a `<prefix>=<reason>` string, and the
    part before the first `=` in the value is the prefix.
  - What holds fields is an array of tables (`[[watch.after_pull]]` and `[[watch.servers]]`). Lists of prefixes (`restart_paths` and
    `ignore_paths`) and lists of argv (`start`, `stop`, and `probe`) are written in place of predicates and closures.
- A mistyped entry of the clone group loses only that entry. The dashboard does not stop; the entry is left out and one
  line says why. This is the same rule as the sections of the machine group (tools and services).
  - A server row cannot have both `script` and `start`, and cannot have both `restart_paths` and `ignore_paths`. If
    neither of the latter is written, it is the same as an empty `ignore_paths`, and an unfamiliar path falls on the
    restarting side.
  - `id` becomes the name of a log file and a pid file, so it uses only alphanumerics and `.` `_` `-`, and does not
    begin with `.`. It cannot be repeated.
- The event log `watch.jsonl` is kept under `log_dir`. Point it at a place that git ignores.
- What to watch is written as a list of `<name>=<value>` strings. When empty, claude and codex (`tool_repos`; the value
  is the `<owner>/<repo>` whose releases are read) and the status pages of Claude and OpenAI (`service_pages`; the
  value is the final URL of the page, not of its summary) are watched. The API the newest release is read from is
  `github_api` (change it for a GitHub Enterprise server).
- Sending a message to open a quota window is off by default. It spends one message of the plan, so only the settings
  turn it on. The keys are laid out flat, not as a table.
  - `quota_session` and `quota_session_at` apply to both CLIs, and `quota_session_claude` and `quota_session_codex`
    override them per CLI (empty follows the key above; `on`; `off`. The key with `_at` added holds the times for that
    CLI alone).
  - A key names only its own CLI. Turning `claude` on does not turn `codex` on.
  - Writing times is asking for the message. The automatic mode goes off, and between the listed times a closed window
    stays closed.
  - The message names the cheapest model, since all it does is open the window: `--model haiku` for Claude and
    `-m gpt-6-luna` for Codex. It is not sent with the user's own `model` setting. There is no key to choose the model
    (that is a choice of value, not an on/off switch, and nothing calls for one).
  - The precedence between the keys of the settings and the flags is written in `harness watch -h`.
- A token is sent only to limited destinations.
  - The quota token is read from the credentials that the CLI wrote on the machine, and is sent only to the endpoint
    that issued it. It is not left in logs, events, or files.
  - For GitHub's releases/latest, the token of the environment variable `GITHUB_TOKEN`, or else of `gh auth token`, is
    put in a header only when a request is made. It is sent only to GitHub's own API and to an address of this machine
    (http on 127.0.0.1 and ::1), and not when another host is written in `github_api`. `github_api` is a setting of the
    repository itself, so if the destination of the token were left to the settings, a derived repository could write
    its own server and receive the token of whoever ran doctor.

# The `[phase]` section

`harness workers add`, `harness workers remove`, `harness tasks accept` and the start of a Claude session run the commands of `[[phase.<phase>]]` in the settings.
The keys and their defaults are not copied here; see `phase` in `section_defaults`, in [Keys and defaults](#keys-and-defaults).
Here are the decisions that reading the keys does not tell. The place, the form, the reasons and the measured values are in the decision record phases of agents-harness.

- There are four phases, and the default of each is no command (nothing runs).
  - `worker_add` runs when `workers add` has prepared the clone, before the pane is opened. The directory is the clone of the Worker that is added.
  - `worker_remove` runs when `workers remove` has closed the pane. The directory is the clone of the Worker that stays.
  - `task_accept` runs when `tasks accept` has recorded the acceptance. The directory is the clone of the Worker that had the task, and it runs only when every session in that clone is idle.
  - `session_start` runs last in the hook of the start of a Claude session (`session-start-tools`), in the clone of that session itself. Codex has no SessionStart hook wiring, so Codex does not run it.
  - There is none before `tasks assign` or `restart`.
- They run with no confirmation. The commands written in the settings run from the subcommands that the permission rules let through without confirmation (`harness workers` and `harness tasks`), and from the SessionStart hook. There is no approval. For a repository you do not trust, read `[[phase.*]]` before you use it (the user's decision). `harness phases list` shows what runs.
- Only the definitions of the settings committed at HEAD run; what is half written in the working tree does not. The three phases on the Organizer's side read HEAD of the Organizer's clone, and `session_start` reads HEAD of the clone of the session. A phase whose settings have a mistake says why and runs nothing.
- A row has `command`, and may have `label`, `args`, `timeout_seconds` and `required`. The form is that of `[[watch.after_pull]]` (`label`, `command`, `args`) with the limit and the handling of a failure added. No shell is used; `command` and `args` are started as they are. The environment is the one `mise env` resolves in that clone, and the variables `HARNESS_PHASE`, `HARNESS_PHASE_LABEL`, `HARNESS_PHASE_CLONE` and `HARNESS_PHASE_ORGANIZER_ROOT` (and, when known, `HARNESS_PHASE_WORKER` and `HARNESS_PHASE_ISSUE`).
- A failure warns and the operation goes on; only the failure of a row with `required = true` stops it (`worker_add` does not open the pane; `worker_remove` and `task_accept` are already done, so the exit code only becomes 1; it cannot be written for `session_start`). A command past its limit is stopped with its children.
- Nothing runs in a clone that has a running session. Two phases do not run in one clone at the same time. The whole output stays outside the clone, in `<state>/agents-harness/phases/<repository>/`, the newest 20.
- Whoever writes a long cleanup command makes sure that it does not break a clone that is running.

# The `[tasks]` section

The flow the Workers hand the work over in (a push to the default branch, or a pull request) and the way a pull request is merged are chosen in `[tasks]` of the settings.
The keys and their defaults are not copied here; see `tasks` in `section_defaults`, in [Keys and defaults](#keys-and-defaults).
What is here is what the keys do not say by themselves. Where it is, its shape, the reasons and what was measured are in the `tasks` record of agents-harness's decision records.

- There are two flows (→ [Working with multiple agents / Work flows](./multi-agent.md#work-flows)).
- The default is the PR flow. A repository that does not write `[tasks] flow` works in the PR flow. A repository that works in the push flow writes `flow = "push"` and commits it.
  A repository that does not use GitHub (its origin is not a GitHub repository) is stopped by `harness tasks assign` in the PR flow, with the reason, until it writes `flow = "push"`.
- The flow is read from the settings committed at HEAD of the clone (a value that is only in the working tree is not read). `harness tasks assign` writes the value it read into the record of the task, so a task keeps the flow it was assigned under. When the value the Worker's clone has committed differs from the record, `harness tasks brief` and `report` warn.
- In the PR flow, when a pull request cannot be made (the origin is not on GitHub, `gh` is missing, or it is not logged in), `harness tasks assign` and `report` stop with the reason. To work in the push flow, write `push` for `[tasks] flow`.
- In the PR flow the guard stops a push from a Worker's clone to the default branch. A push of a branch, a push of a tag and a push from the Organizer's clone are not stopped. The rule about force push is not changed. When a branch does not hold the tip of the default branch, merge the default branch into the branch and push (do not rebase and force push).
- The writes to GitHub (opening a pull request, a review comment, the merge, deleting a branch) are typed by a role itself with `gh`. The harness only reads from GitHub and writes nothing. The state of a review (approve, request changes) is not relied on; only the record of `harness tasks` holds the state of a task.
- `merge_method` (`squash` or `merge`) is the way the Organizer passes to `gh pr merge`. The subject and the body of the squash commit are the title and the body of the pull request that the Worker wrote, which the Organizer reads and states.
- `push_check` (a list of strings with the program first) is the check a Worker in the PR flow runs before a push. The value used when it is not written is the commented line of the delivered settings. It is read from the settings committed at HEAD of the clone and is not written into the record of the task. When the value cannot be read, the notice says why and sends the Worker to the Organizer.
- A session that has a role is told by the notice at the start of the session the flow of this repository and, in the PR flow, the check a Worker runs before a push. The role text says "the check the notice names" and does not copy the default value.

# Language settings

## The display language

The output of the harness (CLI descriptions and results, deny reasons, hook notices, and the text of doctor)
exists in Japanese and English. Messages that do not have a translation yet are shown in Japanese, so one output can
mix two languages.

The display language is the first one that is decided when the following are checked from the top. The
authoritative definition is crates/agents-harness/src/i18n/language.rs of agents-harness.

1. `AGENTS_HARNESS_LANG` (`ja` or `en`). A value that does not indicate a language is treated as absent, and
   the next one is checked.
2. The first non-empty one of `LC_ALL` → `LC_MESSAGES` → `LANG` (ja for `ja_JP.UTF-8`, en for `en_US.UTF-8`).
   `C`, `C.UTF-8`, `POSIX`, and unsupported languages mean "not specified", and the next step is taken without
   descending to the lower variables (the POSIX convention).
3. `[language] repository`.
4. The default in the code (en).

The notices of the bootstrap, which runs before the executable is started (it cannot start it, it cannot
build it, or it installed mise), are decided in the same order.

`[language] repository` also decides the language of the text that remains in the repository (commit messages
and the comments of the settings template) and of the delivered documents and role prompts.
This one is not changed by the environment. If it changed
with each person who runs the harness, languages would be mixed in the history and the documents of the same
repository. The default is en, so a repository that uses
Japanese writes `repository = "ja"`. If it is not written, doctor (C33) reports in a note that the default language is in effect.

A clone without the key is read in the default language (en). Even if the language delivered before (`language` in the version
pin file) differs from the default, `sync --to`, the automatic update, `sync`, `template apply`, `install`, and `init` go on
without stopping. A clone that was delivered in ja without writing the key is delivered again in en when sync is run. To keep
the current language, write that language in `repository` and then run sync. A clone newly created by init has `repository`
written into its settings by init.

There are currently 6 kinds of text that remain in the repository and are decided by this value: the commit message of the automatic update (in a clone
that writes `[language] github`, that language), the head comment of the settings
template that init writes, the head comment of the record left in the git-dir when the automatic update cannot
commit, the head comment of the version pin (.config/mise/conf.d/agents-harness.toml), the head comment of the
version pin file (.agents/harness/harness-pin.toml), and the head comment of the record of applying the template
(.config/agent-harness-template.toml). The key lines of the template and the files and the field names of the
record in the git-dir (`時刻:`, `バージョンアップ:`, `理由:`, `パス:`, `出力:`) are formats, so they do not change with the
language. This keeps records written by sessions with a different settings language readable. The notice of the
automatic update and the text of the reason field of the record are shown in the display language.

For the delivered documents, role prompts, skills, and package.fragment.json, the translation in the language of
this value is delivered if it exists, and otherwise the original, to the same destination.
sync writes the delivered language to `language` in the version pin file (.agents/harness/harness-pin.toml) (a
record without this line is read as delivered in ja). When this value is changed, `sync --check` shows a
difference until sync is run (doctor's T10), and doctor's C33 reports the difference between the delivered
language and the settings language as fail. Running sync fixes it. References to documents in the output
(references in messages and the setup instructions of doctor) also point to the headings of the documents in the
language of this value, not the display language, with paths that can be opened in that clone (in a derived
repository, the delivered location).

The seeds (README, AGENTS.md, the settings template, and other things placed only the first time) are also
applied from the translation in the language of this value if it exists, and otherwise from the original.
init decides the language of the repository in the order `--language` > the settings of
the target clone > the default in the code, uses the same language for the settings template, the delivered
files, and the seeds, and writes the `repository` line in the template. It does not rewrite existing settings,
so if `--language` differs from the language of the settings, it writes nothing and stops.

To change the language after creating the repository:

1. Rewrite this value.
2. Run sync (the delivered documents and role prompts change).
3. Check with `template apply --check`.
4. Run `template apply`.

Until the seeds are applied, the table of contents of the AGENTS.md seed (the headings of the previous language) does not reach the headings of the delivered documents, so the document check (doctor's C21) fails, and doctor's C33 counts the seeds that are still versions in the previous language and reports fail.

- Seeds that were not edited (still the version in the record of what was applied) are read as only outdated and
  change to the current version in the new language. The same holds in a clone without the record, if the file is
  still a past version in any language.
- For an edited seed, the version in the record is a version in another language, so no 3-way merge is applied;
  it is reported as "the version applied before is in another language", not written, and the current version
  in the new language is written under `tmp/`. Copy your changes into it and record it with
  `template apply --resolved <path>`, or align the unit with the current version with `--overwrite <unit>` and copy
  your changes from the saved copy. AGENTS.md (where the project name and sections are added) and the settings
  (where the `repository` line is rewritten) almost always fall here.

The environment is checked before the settings because the settings are shared within the repository and are
not the place to decide the display language for each viewer. Decisions, values, exit
codes, and the keys and values of doctor's `--json` do not change with the language.

## The language of text on GitHub

- `[language] github` — the language of the text written on GitHub (`ja` or `en`). It covers the titles, bodies, comments and reviews of
  Issues and pull requests, commit messages, and Release notes. Not written, empty, or a value that is not a language gives the language
  of the repository, and a value that is not a language fails doctor (C33). In a clone that writes it, the notice at the start of the
  session says the value, and the subject of the commit of the automatic update at session start is in that language too. Documents stay
  in the language of `[language] repository` even when it is written.

## The language of messages between agents

The messages the agents send to each other are written in the language of `[language] message` (`ja` or `en`; the default is `en`). They cover
the messages between an Organizer and a Worker, between the Organizers of different repositories, and the bodies of assignments, reports and
rejections. Issues, commit messages, documents, and the titles, bodies and comments of pull requests are not covered. Documents are written in the language of the repository
(`[language] repository`). The language of the replies to the user is a separate key (→ [The language of replies to the user](#the-language-of-replies-to-the-user)).

- It is a key separate from the display language (the language of the screen and of the CLI output that the user reads), and the display language does not change. Like
  `[language] repository`, the language of the messages is not changed by the environment and is decided by the settings alone. If the environment changed it, the language
  would differ between the agents of the same repository.
- The text an agent writes is told by the rule in the role text. The role text is a fixed text, so it says only "the configured language (the default is English)",
  and the value for this repository is told in one sentence by the notice at the start of the session, at the start of a session that has a role, after a compaction of the conversation, and in the new conversation after `/clear`. A session without a role, and
  Codex, which has no SessionStart wiring, read the rule in [Content and recipients](./multi-agent.md#content-and-recipients).
- The bodies the harness builds are also written in this language: the sentences that `harness tasks assign`, `report` and `reject` add, and the notices the watch sends to the Organizer
  (a Worker that is idle without reporting, a Worker whose session is gone, little free disk space, and the one line of a scheduled delivery) and the answer `harness` returns to the sender when an entry of Codex's outbox could not be delivered. The watch serves several repositories in one process, so
  the language of its notice is read from the settings of the repository the notice is about. The text of a request that the user wrote with `harness schedule` is not
  translated.
- What is output in English whatever the display language is: the one line typed into the pane as a notice (`[harness message] m-… arrived from …`) and the same line a woken Claude receives (hook message-wait).
  The standard output and standard error of the subcommands of `harness message` and `harness tasks` (the results, refusals and argument errors of `send`, `read` and `list`, and of `assign`, `reject`, `accept`, `withdraw`, `report`, `list` and `brief`,
  including the head lines of `read` and the table of `list`). The reader is an agent, and when the body is English (the default), a frame that is only Japanese would mix two languages on one screen. The keys and values of `--json` do not change with the language to begin with.
- What stays in the display language: the `--help` of these two subcommands (a usage document), the screen of `harness watch` and `harness sessions` (screens that people read), the output of hooks (except the notice line above), and
  the notice at the start of the session.
- A clone that writes in Japanese writes `message = "ja"`. Doctor (C33) checks that a value that is not a language fails, and says in a note that the default English applies when it is not written.

There is no function to translate a message that arrived. The receiver reads a message in another language as it is, and when it replies, it does not match the language that arrived but writes in the
language of the settings.

## The language of replies to the user

The replies that an Organizer and a Worker write to the user are written in the language of the key of their role, `[language] organizer_reply` or `[language] worker_reply` (`ja` or `en`).

- A reply is the text a session writes to the user in the conversation: its answers, its reports to the user and its questions to the user (including AskUserQuestion). What is not a reply:
  Issues and their comments, commit messages, and the titles, bodies and comments of pull requests (in the language of `[language] github`, or of the repository when it is not written), and documents and comments in code (in the language of the repository). The messages between agents are decided by `[language] message`. The output of a tool quoted inside a reply is not translated.
- Not written, empty, or a value that is not a language: the language of the repository (`[language] repository`). This is the same as how replies were written when the key did not exist, so a clone that writes nothing does not change its behavior.
  A value that is not a language fails doctor (C33) with the value as the reason (if the language of the repository silently applied, a mistyped value would be ignored with nothing said). As with the language of the messages, the environment does not change it and the settings alone decide.
- The value is told in one sentence by the notice at the start of the session, at the start of a session that has a role, after a compaction of the conversation, and in the new conversation after `/clear` (the value of the session's own role only). A session without a role, and Codex,
  which has no SessionStart wiring, read the rule in the role text and in this section.
- To make only the Organizer Japanese and the Worker English, write `organizer_reply = "ja"` and `worker_reply = "en"` while the language of the repository stays `en`.
