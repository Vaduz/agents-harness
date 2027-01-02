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
- When the file is there and cannot be read or is broken, the subcommands also write that line to standard error before
  they run. `doctor` (item T02), and `start` and `publish-check` (which stop and print the reason), say it in their own output.
  Nothing is written before a subcommand for a missing file.
- A key whose value has the wrong type runs with its default. The same line of the hooks and of `start`, and `doctor`,
  say so. The line that the subcommands write before they run does not include it.
- A missing or broken file is never a reason to deny.
- Deleting the settings must not loosen the rules.

# Keys and defaults

The keys that can be written in `.config/agent-harness.toml`, their values when not written, and their meanings are
defined in `section_defaults` in crates/agents-harness/src/config/defaults.rs of agents-harness.

- In a derived repository, the commented lines of its own settings file show the keys and the defaults.
  `harness config get <section>.<key>` prints the value in effect.
- The list of keys is copied neither into TOML nor into documents. With a copy, one of the two stays out of date.
  This document writes a default only where it is needed to decide whether to write the key.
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
- Switches of features are outside this rule. Their defaults are decided one by one and some are on, so an upgrade
  can bring a feature that runs without a setting. Check the value in the list in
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
- `keep_days` removes only from the store of the repository where a command or a hook runs. Records set aside with
  `harness records set-aside` (in `set-aside/` beside the store) and the records left at the former place of a moved clone
  stay past the number of days. Delete their directory to remove them
  (→ [Records after a clone is moved](./multi-agent.md#records-after-a-clone-is-moved)).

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

Of `[launch]`, the keys of the start arguments and the models are in
[Starting and managing sessions / Start flags and models](./sessions.md#start-flags-and-models), and the keys of the number of
Workers are in [The number of Workers](./sessions.md#the-number-of-workers). The following two keys are described here.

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

In a cloud session (the environment variable `CLAUDE_CODE_REMOTE` is `true`), the command of `[node] install` cannot install
a mise tool that uses the GitHub API (`bun`, a `github:` tool and so on). The harness runs the command with the versions
host off, and the GitHub API of a cloud session answers only for the repositories attached to the session. There are two
ways out, and neither needs a repository attached to the session.

- Accept that tool names are sent to mise-versions.jdx.dev, and write `MISE_USE_VERSIONS_HOST=true mise install <tool>` in
  the command. It sends the name of every tool the repository declares, private ones included. To send the name of one
  public tool only, write `MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <tool>@<version>`. Setting
  `MISE_USE_VERSIONS_HOST=true` in the environment variables of the cloud environment does not reach this command,
  because the harness overrides it with `false`.
- Use a tool that does not come from GitHub.

In the shell of the agent of a cloud session, `mise exec -- <command>` can fail. `mise exec` first installs what is declared
and not installed, and that install fails for a tool from GitHub declared by its full version (`1.0.0`). Where you write
`mise exec` in `push_check`, in a formatter or linter command, or in a command that starts an MCP server, write it as
`mise exec <tool> -- <command>`, or add `MISE_EXEC_AUTO_INSTALL=false`.

- An MCP server can start before the hooks of the session start have installed the tools. In a container restored from a
  cache, `mise exec -- <server>` first tried to install another declared tool that was missing, ended with a 403, and the
  server was unavailable for the whole session (connection log of a derived repository, Claude Code 2.1.358, 2027-01-03).
- In a container that does not have mise yet, the `mise` command is not found, which these two forms do not solve.

Each Bash command of the agent of a cloud session first runs the lines that the `[node] install` command wrote to
`CLAUDE_ENV_FILE` (a feature of the host; confirmed with Claude Code 2.1.358 on 2027-01-03). Write to this file to add to
the PATH or to set environment variables. You can rely on the following.

- The hooks of the start of a cloud session (`startup` and `resume`) run the command.
- The conversation after `/clear` gets the lines written at the start too. The command is not run again and the lines are
  given back as they were written, so the values in them are those of the start. After a compaction of the conversation the
  environment of the shell stays.
- When the command fails, the lines written before the failure still apply. The conversation after `/clear` is told that
  the command had not completed when the session started, with the command to run by hand.

Write the command in this form.

- The file given to the command is a file of its own that is empty at every start. Do not read earlier lines from it. What
  is used is what has been written when the command ends.
- After `resume`, both the lines of the earlier start and the new ones can run. Write lines that give the same result when
  they run twice.
- The shell of the agent has no `CLAUDE_ENV_FILE`. So that a run by hand does not fail, append to
  `"${CLAUDE_ENV_FILE:-/dev/null}"`. The lines of a run by hand do not reach later commands.
- A record of the lines stays in the git directory of the clone, readable by its owner only, to give them back after
  `/clear`.

Lines that a `[[phase.session_start]]` row writes to `CLAUDE_ENV_FILE` do not reach the conversation after `/clear`, in a
cloud session or on this machine (→ [The `[phase]` section](#the-phase-section)).

`[github] workflows` chooses whether to use the CI workflow that the harness manages
(`.github/workflows/harness-checks.yml`).

- When true (the default), sync distributes this workflow.
- When false, sync does not distribute it, and the next sync deletes one that was distributed before. The item GH-token
  becomes `disabled`. `harness docs` does not check references to that workflow (→
  [Where files are / Checks and deleted files](./layout.md#checks-and-deleted-files)).
- The distributed workflow is for github.com. With another GitHub, such as GitHub Enterprise, set `workflows = false`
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
  `[docs.claims_exempt_dirs]`, `[docs.markup_exempt]`, `[docs.markup_exempt_dirs]` and
  `[docs.terms_exempt_dirs]`.
- A `_dirs` table names a directory by a prefix that ends with `/`.
- List a directory whose contents increase and decrease every day in a `_dirs` table. When files are listed one by
  one, the added files are checked.
- `[docs.exempt]` and `[docs.exempt_dirs]` apply to both the check that references exist and the periodic review.
- The two `claims_exempt` tables apply only to the periodic review, and the two `markup_exempt` tables only to the
  markup check.
- `[docs.terms_exempt_dirs]` applies only to the terminology check. It does not apply to a document given by
  `harness terms <path>`.
- `[docs.terms_exempt]` names words, not directories, that the terminology check does not look for.

Names that need not exist are declared in the declaration tables.

- `[docs.path_placeholders]` declares paths that need not exist.
- `[docs.identifier_placeholders]` declares identifiers that need not be in the sources.
- `[docs.script_placeholders]` declares command names that need not be in `scripts` of `package.json`.
- In a repository without `package.json` at the root, the check that `script_placeholders` belongs to does not run.
- The distributed harness documents are not checked in a derived repository, so the names in them need not be declared
  (→ [doctor and checks / Git hooks and steps](./checks.md#git-hooks-and-steps)).
- An entry of an exclusion table or a declaration table cannot be added without a reason. An entry whose reason is empty (or
  only spaces) does not apply, and the command that uses the table names the table and the entry in one line. The same holds for
  `[docs.terms_exempt]`.

# The `[watch]` section

`[watch]` is the settings read by `harness watch` (the dashboard) and by the doctor item T15 (how far the versions of
claude and codex are behind). The usage is in `harness watch -h` and in docs/en/dashboard.md of agents-harness. The keys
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
- `harness watch --once` prints the screen once and exits. It sends no messages (requests, the notices about assignments,
  disk space and GitHub, the send that opens a quota window), updates no CLI, restarts no session, merges nothing, starts no
  server and records no events.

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
- When `tasks` is true, the section of cloud Workers shows their assignments too (Issue and phase, the number of the
  pull request, and the time in the phase). When false, the section has only the names and the repositories.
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
- One notice is sent when the space falls below. Also when it returns to 10% or more and falls again, at most one
  notice is sent per hour.
- It only notifies and deletes nothing.
- With `resources = false`, the free space is not read, so there is no notice.

`github_comments` switches the notice about writing on GitHub.

- It is on by default.
- When on, watch reads with `gh`, about once a minute, each repository that has an Organizer session on this machine and an origin on GitHub, and tells the Organizer about new comments and reviews on Issues and pull requests.
  A repository whose Organizer clone is pinned to a version before v3.3.0 is not read (the guard of that version records nothing of what agents write).
- The notice holds no text that somebody wrote on GitHub. What agents on this machine wrote is not told.
- When off, GitHub is asked nothing. The value is the one of the repository watch was started in.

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

The clone group covers the pull from origin and the starting and stopping of dev servers. The usage is in "Clone
groups" of docs/en/dashboard.md of agents-harness.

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

When an entry of the clone group, of `tool_repos` or of `service_pages` is wrong, the dashboard does not stop: it
leaves out only that entry and shows one line with the reason for each entry it left out, whatever `pull` says. A
server entry has the following rules.

- Write either `script` or `start`.
- A server with `start` needs `start`, `stop` and `probe`, each as an array that is not empty. It cannot have
  `build`, `pre_start` or `detached`.
- A server with `script` cannot have `stop` or `probe`.
- `restart_paths` and `ignore_paths` cannot both be written.
- When neither `restart_paths` nor `ignore_paths` is written, it is the same as an empty `ignore_paths`: every change
  other than to `*.test.ts` and `*.test.tsx` files and to `.md` files directly in the root restarts the server.
- `id` becomes the name of the log and pid files. Use only letters, digits, `.`, `_` and `-`, and do not start with
  `.`.
- The same `id` cannot be written twice.

The event log and the things watched are given by the following keys.

- The event log `watch.jsonl` is placed under `log_dir`. Point `log_dir` to a place git ignores.
- `tool_repos` and `service_pages` are arrays of `<name>=<value>` strings. An entry that is not in this form is left
  out. T15 of `doctor` also shows the entries left out of `tool_repos`. When `tools` or `services` is false, its key
  is not read and nothing is shown.
- When no valid entry remains, it is the same as an empty array.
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

`[phase]` configures the commands run after certain operations or at the start of a session. A command is written in
a `[[phase.<phase>]]` row. They are run by `harness workers add`, `harness workers remove`, `harness tasks accept` and
the session start hook of Claude.
The keys and defaults are in the list in [Keys and defaults](#keys-and-defaults), and the usage is in
`harness phases -h`. Where things are stored, their form, the reasons and the measured values are in agents-harness's
decision record phases.

- There are four phases, and by default none has a command.
- `worker_add` runs after `workers add` has prepared the clone and before it opens the pane, in the clone of the
  Worker being added.
- `worker_remove` runs after `workers remove` has closed the pane, in the clone of the removed Worker. The clone
  stays on disk.
- A Worker in a cloud session (`workers add --cloud` and its `remove`) has no clone on this machine, so `worker_add` and
  `worker_remove` are not run. `task_accept` of its task is not run either.
- `task_accept` runs after `tasks accept` has recorded the acceptance, in the clone of the Worker that had the
  assignment.
- `session_start` runs at the end of the session start hook of Claude (`session-start-tools`), in the clone of that
  session. Codex does not run it, because it has no SessionStart hook set up.
- There is no phase before `tasks assign` or `restart`.
- Lines that a `session_start` command writes to `CLAUDE_ENV_FILE` do not reach the conversation after `/clear`. Write the
  environment that a cloud session needs after `/clear` in `[node] install` (→
  [The `[github]` and `[node]` sections](#the-github-and-node-sections)).

The condition for running is set for each phase.

- `worker_add` does not run when the clone has a session.
- `task_accept` runs only when all sessions of the clone are idle.
- `session_start` does not run when the clone has another session.
- `worker_remove` has no condition about sessions.
- Two phases do not run in the same clone at the same time.

The commands written in the settings run without confirmation.

- They are run from subcommands that the permission rules let through without confirmation (`harness workers`,
  `harness tasks`) and from the SessionStart hook. There is no approval step.
- In a repository of an origin you do not trust, read `[[phase.*]]` before using it.
- `harness phases list` shows the definitions that will run.
- Only the definitions in the settings committed at HEAD run. Uncommitted definitions in the working tree do not run.
- `worker_add`, `worker_remove` and `task_accept` read the HEAD of the Organizer's clone, and `session_start` reads
  the HEAD of the clone of that session.
- When there is a mistake anywhere in `[phase]`, the phase about to run runs nothing, and the reason is shown.

A row has the following rules.

- `command` is required, and `label`, `args`, `timeout_seconds` and `required` can be written.
- No shell is used: `command` and `args` are started as they are.
- The environment has the variables that `mise env` resolves in that clone, and `HARNESS_PHASE`,
  `HARNESS_PHASE_LABEL`, `HARNESS_PHASE_CLONE` and `HARNESS_PHASE_ORGANIZER_ROOT`. When known, it also has
  `HARNESS_PHASE_WORKER` and `HARNESS_PHASE_ISSUE`.
- The range and default of `timeout_seconds` are in `harness phases -h`.
- A command past its limit is stopped together with its child processes.
- When a row fails, a warning is shown and the next row runs.
- When a row with `required = true` fails, the later rows do not run and the operation is stopped.
  `worker_add` does not open the pane. `worker_remove` and `task_accept` have already done their operation, so they
  set the exit code to 1.
- `required` cannot be written for `session_start`.
- The full output is kept outside the clone, in `<state>/agents-harness/phases/<repository>/`, the newest 20.
- For a long cleanup command, the person who writes it makes sure that it does not break a running clone.

# The `[tasks]` section

`[tasks]` configures the flow by which a Worker hands over work, the way a PR is merged, and the check a Worker runs
before a push. There are two flows: pushing to the default branch, and the PR flow (→
[Working with multiple agents / Work flows](./multi-agent.md#work-flows)).
The keys and defaults are in the list in [Keys and defaults](#keys-and-defaults). Where things are stored, their form,
the reasons and the measured values are in agents-harness's decision record tasks.

- `flow` is `pr` or `push`, and the default is `pr`. A repository that does not write `flow` works in the PR flow.
- A repository that uses the push flow writes `flow = "push"` and commits it.
- When a PR cannot be made in the PR flow (origin is not a GitHub repository, `gh` is missing, or you are not logged
  in), `harness tasks assign` and `report` show the reason and stop. A repository that does not use GitHub cannot
  assign work until it writes `flow = "push"`.
- The flow is read from the settings committed at the HEAD of the clone. Uncommitted values in the working tree are
  not read.
- `harness tasks assign` writes the flow it read into the record of the assignment. The assignment goes on in the flow
  it was assigned with.
- When the value committed in the Worker's clone differs from the record, `harness tasks brief` and `report` warn.
- An unknown value in `flow` or `merge_method` is an error.
- In the PR flow, the guard stops a push to the default branch from a Worker's clone and from a cloud session (the
  environment variable `CLAUDE_CODE_REMOTE` is `true`).
- In a cloud session it covers only a clone that has `.config/agent-harness.toml` committed at HEAD.
- It does not stop a push to a branch, a push of a tag, or a push from the Organizer's clone outside a cloud session. The force push rule does
  not change.
- `merge_method` is `squash` or `merge`, and the default is `squash`. The Organizer passes it to `gh pr merge`.
- `push_check` is the check a Worker in the PR flow runs before a push. It is an array of strings whose first is the
  program name. The value used when it is not written is in the commented line of the settings file.
- `push_check` is read from the settings committed at the HEAD of the clone, and is not written into the record of the
  assignment.
- `pr_checks` is where the checks of a pull request are run before the merge, `local` or `cloud`. The default is `local`.
  With `cloud`, the Organizer uses `harness cloud-check` (→
  [Working with multiple agents / Running the checks in a cloud session](./multi-agent.md#running-the-checks-in-a-cloud-session)).
  The value is read from the settings committed at the HEAD of the Organizer's clone.
- `pr_checks = "cloud"` needs an environment where the harness can start in a cloud session. Write in `[node] install` the
  installation of what a new container lacks; `cloud-check` runs it after it has checked out the commit and before
  `push_check`.
- When the value of `push_check` cannot be read, the session start notice (for a cloud Worker, the text of the
  assignment) tells the reason and has the Worker ask the Organizer.
- A session with a role is told by the session start notice the flow of this repository and, in the PR flow, the check
  a Worker runs before a push. The role prompts refer to that notice and do not write the default value.

# Language settings

## The display language

The harness's output (the descriptions and results of the CLI, the reasons for a deny, hook notices and the text of
doctor) has Japanese and English. Text not yet translated is shown in Japanese, so one output can mix two languages.
What `harness message`, `harness tasks` and `harness watch` print is in English whatever the display language is (for
the range, see [The language of messages between agents](#the-language-of-messages-between-agents)).

The display language is the first value decided in the following order. The decision is defined in
crates/agents-harness/src/i18n/language.rs of agents-harness.

1. `AGENTS_HARNESS_LANG` (`ja` or `en`; a form such as `ja_JP.UTF-8` is read too). A value that names no language is treated as
   absent, and the next is used.
2. The first one that is not empty of `LC_ALL`, `LC_MESSAGES` and `LANG`, in this order (`ja_JP.UTF-8` gives ja,
   `en_US.UTF-8` gives en). `C`, `C.UTF-8`, `POSIX` and unsupported languages mean "not specified": the later
   variables are not looked at and the next step is used (the POSIX convention).
3. `[language] repository`.
4. The default in the code (en).

- The bootstrap's notices, which run before the executable starts (cannot start, cannot build, installed mise), are
  decided in the same order.
- The environment is looked at before the settings because the settings are shared by the repository and are not where
  the display language of each viewer is decided.
- Judgments, values, exit codes, and the keys and values of doctor's `--json` do not change with the language.

`[language] repository` also decides the language of the text that stays in the repository, and of the distributed
documents and role prompts.

- This language is not changed by the environment, because changing it by the person who runs would mix languages in
  the history and documents of one repository.
- The default is en. A repository that uses Japanese writes `repository = "ja"`.
- When it is not written, doctor's C33 shows in a note that the default language applies.
- A clone without the key is read as en.
- Even when the `language` of the version pin file (the language distributed before) differs from the default,
  `sync --to`, automatic upgrades, `sync`, `template apply`, `install` and `init` do not stop.
- A clone that had ja distributed without writing the key is replaced with en when sync runs. To keep the current
  language, write that language in `repository` before running sync.
- For a newly initialized clone, init writes `repository` in the settings.

There are six texts that stay in the repository whose language this value decides.

- The message of an automatic upgrade commit. In a clone that writes `[language] github`, it is in that language.
- The comment at the head of the settings file that init writes.
- The comment at the head of the record left in the git-dir when an automatic upgrade could not commit.
- The comment at the head of the version pin (.config/mise/conf.d/agents-harness.toml).
- The comment at the head of the version pin file (.agents/harness/harness-pin.toml).
- The comment at the head of the record of applied templates (.config/agent-harness-template.toml).

The key lines of the settings file and of these files, and the field names of the git-dir record (`時刻:`,
`バージョンアップ:`, `理由:`, `パス:`, `出力:`), are a format, so they do not change with the language, so that a record
written by a session with another language setting can still be read.
The notices of automatic upgrades and the text of the reason field of the record are output in the display language.

The distributed documents, role prompts, skills and package.fragment.json are decided by this value.

- When there is a translation in the language of this value it is distributed, otherwise the original, to the same
  destination.
- sync writes the distributed language in `language` of the version pin file (.agents/harness/harness-pin.toml). A
  record without this line is read as distributed in ja.
- When this value changes, `sync --check` shows a difference until sync runs (doctor's T10), and doctor's C33 fails
  the difference between the distributed language and the language of the settings. Running sync fixes it.
- References to documents in output (references in messages and doctor's installation guidance) point to the headings
  of the documents in the language of this value, not of the display language. The path is one that can be opened in
  that clone (in a derived repository, the destination of distribution).

Seeds (README, AGENTS.md, the settings seed and others placed only the first time) are also decided by this value.

- When there is a translation in the language of this value it is applied, otherwise the original.
- init decides the language of the repository in the order `--language`, the settings of the target clone, the default
  in the code. It uses the same language for the settings file, the distributed files and the seeds, and writes the
  `repository` line in the settings file.
- init does not rewrite a settings file that exists. When `--language` differs from the language of the settings, it
  stops and writes nothing.

To change the language after the repository is made, do the following.

1. Rewrite this value.
2. Run sync (the distributed documents and role prompts are replaced).
3. Check with `template apply --check`.
4. Run `template apply`.

Until the seeds are applied, the targets of the links in the table of contents of the seed AGENTS.md (headings of the
previous language) are not in the distributed documents, so the document check (doctor's C21) fails. Doctor's C33
counts the seeds still at a version of the previous language and fails.

`template apply` treats seeds after a change of language as follows.

- A seed still at the version of the applied record is treated as merely old and replaced with the current version of
  the new language. In a clone without an applied record, the same holds when the seed is still at a past version of
  some language.
- A seed that was edited is not three-way merged, because the version in the applied record is of another language. It
  is not rewritten, as "the version applied before is in another language", and the current version of the new
  language is output under `tmp/`.
- For an edited seed, copy your changes into the output file and record it with `template apply --resolved <path>`, or
  make the whole unit the current version with `--overwrite <unit>` and copy your changes from the backup file.
- AGENTS.md (the project name and sections are added to it) and the settings file (the `repository` line is rewritten)
  are almost always edited seeds.

## The language of text on GitHub

- `[language] github` is the language of the text written on GitHub (`ja` or `en`).
- It covers the titles, bodies, comments and reviews of Issues and PRs, commit messages, and the bodies of Releases.
- When it is not written, empty or not a language, the language of the repository is used. A value that is not a
  language is failed by doctor's C33.
- In a clone that writes the value, the session start notice tells it. The subject of the automatic upgrade commit at
  the start of a session is in this language too.
- Documents stay in the language of `[language] repository` even when the value is written.

## The language of messages between agents

The messages agents send to each other are written in the language of `[language] message` (`ja` or `en`, default
`en`).

- It covers the messages between the Organizer and Workers and between Organizers across repositories, and the bodies
  of assignments, reports and rejections.
- Issues, commit messages, documents, and PR titles, bodies and comments are not covered. Documents are written in the
  language of the repository (`[language] repository`), and the others in the language of `[language] github` (the
  language of the repository when not written).
- The language of replies to the user is decided by another key (→
  [The language of replies to the user](#the-language-of-replies-to-the-user)).
- It is a key separate from the display language (of the screens the user reads and of the CLI output), and it does not
  change the display language.
- Like `[language] repository`, it is decided only by the settings and not by the environment, because with the
  environment the agents of one repository would not share a language.
- The language of what agents write is told by the rules of the role prompts. The role prompts are fixed text, so they
  only say "the configured language (English by default)".
- The value of this repository is told in one sentence by the session start notice to a session with a role, at the
  start of the session, after the conversation is compacted, and in the new conversation after `/clear`.
- A session without a role, and Codex, which has no SessionStart hook set up, read the rules in
  [Content and recipients](./multi-agent.md#content-and-recipients).
- A clone that writes in Japanese writes `message = "ja"`. Doctor's C33 shows that the default English applies when it
  is not written, and fails a value that is not a language.
- There is no feature that translates a received message. The receiver reads a message in another language as it is,
  and replies in the configured language rather than in the language received.

The bodies that the harness composes are also in the language of this value.

- They are the text that `harness tasks assign`, `report` and `reject` add, the notices watch sends to the Organizer
  (an assignment idle without a report, a missing session of an assignment, little free disk space, the one line of a
  scheduled delivery), and the answer `harness` returns to the sender when it could not send a message of the Codex
  outbox.
- One process of watch handles several repositories, so the language of a notice is read from the settings of the
  repository the notice is about.
- The body of a request the user wrote with `harness schedule` is not translated.

The following are output in English whatever the display language is.

- The one notification line typed into a pane (`[harness message] m-… arrived from …`), and the same line that a woken
  Claude receives (the hook message-wait).
- The standard output and standard error of the subcommands of `harness message` and `harness tasks` (the results,
  refusals and argument errors of `send`, `read`, `list`, and `assign`, `reject`, `accept`, `withdraw`, `report`,
  `list`, `brief`, including the first line of `read` and the table of `list`).
- The reader of these is an agent, and with only the surrounding text in Japanese while the body is in English (the
  default), one screen would mix two languages. The keys and values of `--json` do not change with the language anyway.
- What `harness watch` prints (the screen, the list shown by `h`, the questions and results of the operations, the event
  log and `watch.jsonl`, `--once`, the lines printed without a terminal, and the messages about wrong arguments and
  settings), and the notice of the handover to the bootstrap that comes before it. A `harness` run by a git hook of the
  merge of a pull speaks English too. Neither `AGENTS_HARNESS_LANG`, the locale variables nor `[language]` changes this.
  The environment that the agents, servers and commands started by watch receive does not change (apart from that merge).

The following stay in the display language.

- `--help` of `harness message`, `harness tasks` and `harness watch`.
- `harness sessions`.
- Hook output other than the notification line above, and the session start notice.

## The language of replies to the user

The replies that the Organizer and Workers write to the user are written in the language of the per-role keys
`[language] organizer_reply` and `[language] worker_reply` (`ja` or `en`).

- A reply is text a session writes to the user in the conversation: answers, reports to the user and questions to the
  user (including AskUserQuestion).
- Issues and Issue comments, commit messages, and PR titles, bodies and comments are not replies. They are written in
  the language of `[language] github` (the language of the repository when not written).
- Documents and code comments are not replies either, and are written in the language of the repository.
- The language of messages between agents is decided by `[language] message`.
- Tool output quoted in a reply is not translated.
- When it is not written, empty or not a language, the language of the repository (`[language] repository`) is used. A
  clone that writes nothing behaves as before the keys existed.
- A value that is not a language is failed by doctor's C33, which shows the value, because a silent fallback to the
  language of the repository would leave a misspelling unnoticed.
- Like the message language, it is decided only by the settings and not by the environment.
- The value is told in one sentence by the session start notice to a session with a role, at the start of the session,
  after the conversation is compacted, and in the new conversation after `/clear`. Only the value of the key of its own
  role is told.
- A session without a role, and Codex, which has no SessionStart hook set up, read the role prompt and this section.
- For Japanese for the Organizer only and English for Workers, keep the language of the repository `en` and write
  `organizer_reply = "ja"` and `worker_reply = "en"`.
