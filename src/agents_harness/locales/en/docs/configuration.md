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

`[watch]` is the settings read by `harness watch` (the dashboard) and by the doctor item T15 (how far the versions of
claude and codex are behind). The usage is in `harness watch -h` and in docs/dashboard.md of agents-harness. The keys
and defaults are in the list in [Keys and defaults](#keys-and-defaults).

The display of the state of the machine and the update of the CLIs work with nothing written in `[watch]`.

- The machine group (sessions, quota, tools, services, ssh) is on by default. The clone group is off.
- No per-user settings file (under the home directory) is read, so that the settings stay in one file
  (→ [The settings file](#the-settings-file)).
- `tools_auto_update` is on by default. When an installed CLI is older than the latest Release, watch runs
  `claude update` or `codex update`.
- `sessions_auto_restart` is on by default. When an idle session of the repository that watch was started in runs a
  version older than the installed CLI, watch restarts it.
- With `tools = false`, no version is read, so no CLI is updated and no session is restarted.
- `harness watch --once` sends no requests, gives no disk notice and records no events.

The activity bar of a session appears together with the sessions display.

- There is no key that switches the bar alone.
- The only thing that can be set is the length of one tick, `session_tick_minutes` (minutes). The number of ticks
  follows the width of the terminal, and the symbols are fixed.
- A `session_tick_minutes` of 0, or larger than 1440 (one day), is read as the default 20.

`resources` switches the display of the CPU, memory and load of the machine, and the CPU and memory of each session.

- It is on by default.
- There is no key for the reading interval. It is read at the same interval as the sessions (`--sample`).
- On an OS without `/proc` (macOS), nothing is shown whatever the setting.

`tasks` and `task_idle_minutes` configure the display and notices of the Worker assignments (`harness tasks`).

- `tasks` is on by default.
- When `tasks` is true and a session has an assignment, the session table shows the assignment column (Issue and
  phase).
- When `tasks` is true and the session of a Worker with an assignment is missing for 3 minutes in a row, watch
  notifies the Organizer of that repository.
- When `tasks` is true, watch also notifies when a Worker with an assignment stays idle for `task_idle_minutes`
  minutes without reporting.
- A notice is sent once per phase of an assignment. Nothing is reassigned and no session is restarted.
- A repository that does not use assignments gets neither the column nor the notices.
- The default of `task_idle_minutes` is 30, and a negative value is read as 30. With 0, only the idle notice stops;
  the notice for a missing session remains.
- The idle time is counted from the later of the time the session became idle and the time the phase of the
  assignment began (assignment or rejection). It is not counted while the message that told the assignment is held.
- The reason for 30, and the measured reply intervals, are in agents-harness's decision record tasks.

`schedule` switches the sending of requests at set times. The requests themselves are written in the `[schedule]`
section.

- `schedule` is on by default. There is no request unless one is written.
- Requests are written as the array of tables `[[schedule.items]]`.
- When `schedule` is true, watch sends, at the set time, to the Organizer of that repository as a message, only the
  requests whose definition the owner of the machine approved with `harness schedule approve`.
- A request that was not approved, or was changed after approval, is not sent, because the definition of a request
  changes by commit.
- Only the text of the request is sent. No command or script is run.
- `late_hours` (default 12) is how many hours after the set time a request is still sent. For a run past that, only
  the fact that it was not sent is recorded.
- Where the approvals are stored, their form and the reasons are in agents-harness's decision record schedule.

`disk` switches the notice about free disk space.

- It is on by default.
- It covers one filesystem, the one that holds the directory watch was started in.
- When the free space is below 10% of the whole, watch notifies the Organizer of that repository with a message. It
  is the value at which the `MACHINE` line turns yellow, and there is no key to change it.
- At most one notice is sent per hour.
- It only notifies and deletes nothing.
- With `resources = false`, the free space is not read, so there is no notice.

`events` and `events_keep_days` configure the event record that watch writes.

- `events` is on by default.
- When `events` is true, watch records the changes of state of sessions and the movement of the quota windows in
  monthly files outside the clone.
- On one machine only one watch at a time writes the record. What is recorded follows the settings of the watch that
  writes. When a watch that does not read quota writes, quota is not recorded.
- The watch that writes deletes the file of a month once more than `events_keep_days` (default 90) days have passed
  since the month ended. A value below 1 is read as 90.
- Where the record is stored, its form and the reasons are in agents-harness's decision record events.

`trend` switches the display of trends on the screen.

- It is on by default.
- When `trend` is true, the recent trend is shown at the end of the line of each quota window, and the waits on the
  past ticks of the activity bar.
- The display only reads the event record and does not write it. Whether the record is written is decided by
  `events`.
- When `trend` is false, the trend columns, the display of past waits and the reading of the record stop.
- There is no key for the period shown. The period is the length given by the end of the window name (`5h`, `7d`), or
  one day when the name gives none.

The clone group covers the pull from origin and the starting and stopping of dev servers. The usage is in "clone
group" of docs/dashboard.md of agents-harness.

- The clone group is off by default. The pull from origin and the handling of dev servers are specified separately.
- `pull` switches the applying of the changes of origin (fetch, merge, install of dependencies, restart of servers,
  `after_pull`). It does not switch the handling of dev servers.
- The servers written in `[[watch.servers]]` and the `--start` server are subject to the reading of their state, the
  operations, the access pane and the start at launch, whatever the value of `pull` and whether or not an agent is
  working in the clone.
- Even with `pull` on, only the pull is refused in a clone in which an agent session of this machine is working.
- With `pull_allow_roles` written (a list of roles, empty by default), the pull is allowed only when the role
  (`AGENT_ROLE`) of every session in the clone matches one of the list exactly.
- When `pull_allow_roles` is empty, the pull is refused if even one agent is there.
- When a session whose role cannot be read is there, the pull is refused whatever the list holds.
- In a clone where the pull is allowed, it is still refused when uncommitted changes overlap the paths the pull would
  change, and `pull_blocked` applies too.

How a key of the clone group is written depends on the form of its value.

- A key whose value is one value or an array of strings is written directly under `[watch]` (`pull`, `pull_branch`,
  `pull_remote`, `pull_allow_roles`, `pull_blocked`, `pull_dependency_paths`).
- An entry of `pull_blocked` is a string `<prefix>=<reason>`, where the part before the first `=` is the prefix. Both
  the prefix and the reason are needed.
- An entry that has fields is written as an array of tables (`[[watch.after_pull]]`, `[[watch.servers]]`). Conditions
  are written as arrays of prefixes (`restart_paths`, `ignore_paths`), and commands as argv arrays (`start`, `stop`,
  `probe`).

When an entry of the clone group is wrong, the dashboard does not stop: it leaves out only that entry and shows one
line with the reason. The lists of tools and services behave the same way. A server entry has the following rules.

- Write either `script` or `start`.
- A server with `start` needs `start`, `stop` and `probe`, each as an array that is not empty. It cannot have
  `build`, `pre_start` or `detached`.
- A server with `script` cannot have `stop` or `probe`.
- `restart_paths` and `ignore_paths` cannot both be written.
- When neither `restart_paths` nor `ignore_paths` is written, it is the same as an empty `ignore_paths`: every change
  other than to test files and root documents restarts the server.
- `id` becomes the name of the log and pid files. Use only letters, digits, `.`, `_` and `-`, and do not start with
  `.`.
- The same `id` cannot be written twice.

The event log and the things watched are given by the following keys.

- The event log `watch.jsonl` is placed under `log_dir`. Point `log_dir` to a place git ignores.
- `tool_repos` and `service_pages` are arrays of `<name>=<value>` strings.
- When `tool_repos` is empty, claude and codex are watched. The value is the `<owner>/<repo>` whose Releases are
  read.
- When `service_pages` is empty, the status pages of Claude and OpenAI are watched. The value is not the URL of the
  summary but the final URL of the page.
- `github_api` is the API from which the latest Release is read. Change it for a GitHub Enterprise server.

The keys that begin with `quota_session` configure the send that opens a quota window.

- The send is off by default. It uses one message of the plan, so it is sent only when a setting or a flag asks for
  it.
- The keys are written directly under `[watch]`, not in a table.
- `quota_session` and `quota_session_at` apply to both CLIs.
- `quota_session_claude` and `quota_session_codex` override them for each CLI. The values are empty (follow the
  setting for both CLIs), `on` and `off`.
- `quota_session_claude_at` and `quota_session_codex_at` are the times for that CLI only.
- A key for one CLI applies to that CLI only. Writing `quota_session_claude = "on"` does not turn on the send of
  codex.
- With `quota_session = true`, a send is made each time a window is closed.
- Writing times enables the send. The send on each closing stops, and between the given times a closed window stays
  closed.
- Writing `off` in the key of a CLI and times in the `_at` key of the same CLI makes the start an error (exit code 2). So
  does any value other than empty, `on` and `off`.
- The priority between the setting keys and the flags is in `harness watch -h`.
- The send names the cheapest model: `--model haiku` for Claude and `-m gpt-6-luna` for Codex.
- The user's own `model` setting is not used. There is no key to choose the model.

Where tokens are sent is limited.

- The quota token is read from the credentials that the CLI saved on the machine, and is sent only to the endpoint of
  its issuer. It is left in no log, event or file.
- A request for releases/latest of GitHub carries the token of the environment variable `GITHUB_TOKEN`, or else that
  of `gh auth token`.
- The GitHub token is sent only to `https://api.github.com` and to this machine (http to `127.0.0.1` and `::1`). It
  is not sent when `github_api` names another host.
- The destinations are limited so that a derived repository cannot name its own server in `github_api` and receive
  the token of the person who runs doctor.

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
