# Filling in the settings

This is the authoritative description of how to fill in the values specific to a repository. Right after a
repository is created from the template, all specific values are empty. Nothing breaks while they are empty,
but the rules that use those values do not apply.

# One settings file

Repository-specific values exist only in `.config/agent-harness.toml`. They are also read in only one place
(crates/agents-harness/src/config/mod.rs of agents-harness), which reads the settings file under the root of the
target repository. The root is not determined by the location of the reader but by `find_root` in
crates/agents-harness/src/config/repo_root.rs, from the cwd and `CLAUDE_PROJECT_DIR`
(→ [Locations of bundled items / Tools are divided by what they check](./layout.md#tools-are-divided-by-what-they-check)).

When the settings were code, there were two locations, and the settings file was also code (an import could
have side effects). TOML was chosen for 3 reasons.

- Settings do not contain code. Reading settings and executing code are kept separate.
- It is language-independent and can be read by other scripts. When a tool other than the hooks needs to read
  the same values, it can read TOML.
- Everything is visible in one file. With two locations, one has to think every time about what goes where.

Rejected alternatives. JSON cannot hold comments. The job of this file is to be distributed empty while
explaining the meaning of each key, so it cannot work as a template without comments. For YAML, at the time of
the decision (when the harness was a Python package), the standard library had no reader for it, which
conflicted with the policy of running the package with the standard library only. After the harness moved to
an executable, TOML is kept so that distributed settings do not have to be rewritten.

When the file is missing or broken, the harness runs with the defaults and reports it in one line.
It does not deny. It does not take a form in which deleting the settings loosens the rules.

# The code is the authoritative list of keys

The authoritative source for the keys that can be written in `.config/agent-harness.toml` and for their values
when they are not written is `section_defaults` in crates/agents-harness/src/config/defaults.rs of
agents-harness. The meaning of each key is also written there. It is copied neither into TOML nor into
documents. Once it is copied, two places have to be fixed, and one of them silently goes out of date.

All sections (`[guard]` / `[advisory]` / `[session]` / `[git]` / `[github]` / `[node]` / `[linters]` / `[coverage]` / `[size]` / `[docs]` /
`[launch]` / `[harness]` / `[watch]` / `[language]`) are listed in one table, because each section has more than one
reader. The hooks and the checkers read their own sections, doctor looks at all sections to find unknown keys,
and init writes the settings template in the same order. If each section had its own location, only one of the
readers would see a newly added section.

doctor fails a key that is in the TOML but not in the defaults, as an "unknown key". Silently falling back to
the default on a misspelling results in "written but has no effect". It does not descend into keys whose
default is a table (tables whose names the user chooses freely).

Types are converted back to the type of the default (array → sequence (`List`) or set (`Set`), table → table
(`Table`), number → integer or float). TOML arrays do not distinguish sequences from sets, so the one place that converts
them is in the reader (crates/agents-harness/src/config/coerce.rs of agents-harness).

To fill them in, edit the file by hand or use `harness config`. `harness config` (no argument) works on a terminal and asks, one by one, only about the keys
a person often decides when the harness is introduced, each with its current value, its default and its meaning. The keys it asks about are in one place in the code
(`ASKED` in crates/agents-harness/src/configure/keys.rs of agents-harness) and are not copied into this document. `harness config get <section>.<key>` prints the value in effect and whether it is
written in the settings or is the default, and `harness config set <section>.<key> <value>` writes one key.

- Every way of writing replaces, adds or removes only the line of the key that was answered or given, and does not change the other lines (comments, the order, the line endings). It shows the lines that
  change before it writes, and `--check` only shows them. The editing is done by an editor of our own that reads lines; it reads the result back with `toml` and, unless only that key has changed,
  stops and writes nothing (no crate for editing TOML is added).
- An unknown key, a value that would return to the type of the default, and a table key are not written; the reason is printed and it stops.
- A value equal to the value in effect is not written, and neither is the default for a key that is not written (the template's comment shows the default, and in a clone that declined the settings unit `config`, doctor
  makes a copy of the default a `defect`). When a written key is set to its default, it is written with that value (so the intention stays when the default changes), but in a clone that declined `config` the line is removed. Only `repository` of `[language]` is written even when it is not written and the value is the default.
- When standard input is not a terminal (where an agent or CI runs it), the dialogue asks nothing and stops with the reason. An agent uses `get` and `set`.
- When the settings file does not exist, it stops (init places the template). The usage is in `harness config -h`.

After filling them in, confirm with `harness doctor`.

# The distributed settings show the defaults with every line commented out

`.config/agent-harness.toml` is a file that the user writes. What init places is a skeleton in
which every line is a comment. Each key has one line `# key = <default>`, and when the comment is removed, the
behavior follows that value.

- The authoritative source of the defaults is the code
  (→ [The code is the authoritative list of keys](#the-code-is-the-authoritative-list-of-keys)). The distributed
  file only shows the same values as comments and is not where the values come from.
- doctor checks that the commented-out lines match the defaults in the code. If they differed, "just removing
  the comment changes the behavior", and the template would state something false.
- For a key that is in the code defaults but has no line (one added by an update), the line to add is shown (as a
  note; the item stays `implemented`). It is made neither `defect` nor `partial` (users should not have to touch the
  settings at every update).
- For tables (such as `[docs.path_placeholders]`), the skeleton places only the commented section header. The user
  writes the contents. The settings seed (the contents that `harness template apply` applies) holds, as real values in
  the tables, declarations of the names mentioned by the documents of the seeds (such as `docs/harness/overview.md`), so that the
  document checks do not fail on the seed documents right after they are applied.
- Values that only the checks of the harness repository itself need are not placed in this file (→
  [The approach to checks / The checks of the harness itself are not placed in the distributed settings](./checks.md#the-checks-of-the-harness-itself-are-not-placed-in-the-distributed-settings)).
- The only line that is active in the skeleton is the one `repository` line of `[language]`: init makes this line
  active and writes the language of the repository in it, and the settings seed also holds it active. The language
  of the repository is a value decided when the repository is created, so that the language of the documents and
  seeds of a created clone does not change even when the default language of the harness changes.
- A clone that has the settings unit (`config`) in `declined` of its seed record (`.config/agent-harness-template.toml`)
  does not use the distributed template. A key that is not written falls back to the default value in the code, so
  the check does not look at keys that have no line, tables that have no section header, or the values of commented
  lines (it gives neither guidance nor `defect`). It makes `defect` (the operation cell is `fail`) in only one case: a key that was uncommented and
  written has the same value as the default in the code. The guidance names that key as `section.key`; deleting the
  line gives the default value used when nothing is written. The `repository` line of `[language]` is the exception
  above, so it is not counted. The judgment does not change for the harness repository and for a clone that has not
  declined the settings unit.

Rejected alternatives. Distributing real settings with the defaults written in is not adopted. Template updates
could no longer overwrite this file, and the values written by the user could not be told apart from the
distributed values. Distributing an empty file is not adopted either. Users would have to read the code to learn
what can be written.

# The blocking side and the non-blocking side

- `[guard]`: the blocking side. Paid or irreversible commands, limit flags, paths that must not be discarded,
  and so on. The generic rules work even when it is empty (→
  [hooks.md / Decisions hold no repository-specific values and can be moved as they are](./hooks.md#decisions-hold-no-repository-specific-values-and-can-be-moved-as-they-are)).
- `[advisory]`: the non-blocking side (formatting, checks, ledgers, and notifications). Both formatting and
  checks start the argv in the settings as it is. When it is empty, nothing is done.

The tables are separate so that either one alone can be taken to another repository.

# Behavior on / off also goes in the settings

What the destination of a port wants to change is not only values: not naming sessions, not requiring a
pathspec for `git commit`, not installing the checks before a commit, or not using GitHub.

If these were achieved by deleting the rule code, every template update that is taken in would conflict with
the local deletions. On the other hand, if there were no way to turn them off, adopting the template would
require modifying the source.

- On / off goes into the same `.config/agent-harness.toml` as the values (no new location for settings).
- The default is "the same as now". If nothing is written in the settings, not a single bit changes.
  The exception is `[git.pre_commit] key_check`, which is on by default, because a commit that holds a key has to be
  stopped also in a repository that wrote no setting. After an upgrade, a repository that wrote no setting has its
  commits stopped when they add a line with the shape of a key.
- The decision messages and the rule code are not changed. Only an on / off branch is added, and the branch is
  placed on the calling side. This keeps the rules themselves without any diff.
- What can be turned off is whether a rule applies, not how strict it is when it applies. No setting such as
  "downgrade deny to ask" is provided. The severity of an accident cannot be judged at the destination of a
  port.

Rejected alternatives. Turning rules off with environment variables is not adopted. They can differ for each
session, so the result of doctor would change depending on who ran it and how. Reading the settings inside the
rule functions is not adopted either. It puts a diff into the rule code and requires a merge at every update.
Making the default off and having users enable only what they need is not adopted either. Rules that stop
accidents should be in effect by default without anyone having to notice.

The keeping of what sessions said (`[recall]`) is on by default. It has two keys, `enabled` and `keep_days`, and
when neither is written the hooks keep what a session said.

- What is kept is the text of what a person and the agent said, and the commands the agent typed (a Bash command,
  the path of an edited file, a message to another session). The output of tools and the agent's thinking are not
  kept. A long text is cut at 4000 bytes.
- The place is outside the clone (under `XDG_STATE_HOME`; `agents-harness/recall/` under `~/.local/state` when it
  is not set), and only the owner can read it. Nothing is sent out. `harness recall` searches it.
- What is kept stays after the host has deleted its own record of the conversation (Claude deletes records older
  than 30 days). The default of `keep_days` is 365, and 0 never deletes. The days are counted from the last item
  added to the session, so the older items of a session that goes on stay past the number of days.
- A secret that was typed or pasted (a token, for instance) can be in what was said. Finding and removing it
  cannot be done reliably, so it is not done. A repository that does not want it kept sets `enabled = false` (what
  was kept stays until `keep_days` has passed).
- The reason the default is on, and the other defaults that were considered, are in agents-harness's decision
  record recall.

# Sessions and the checks before a commit

- `[session]`: the session name. With `rename = false`, the session is not named. `format` fills in only 4
  placeholders: `{root}` / `{id}` / `{task}` / `{role}`. If an unknown placeholder is written, it falls back to
  the default form and still names the session (a session left unnamed because of a mistake in the settings is
  worse). `{role}` is the value of the environment variable `AGENT_ROLE`, and the layout of the
  launcher adds it to the command of each pane
  (→ [Starting and managing sessions / Session names and Remote Control](./sessions.md#session-names-and-remote-control)). When there is a role, the session is
  named in the `role_format` form; otherwise `format` is used as it is. Turning rules off with environment
  variables is not adopted (the rejected alternative above), but the name is an address rather than a rule, and
  the role is decided for each pane at every start, so only this value is read from the environment. The retired key `role_env` (the name of the variable the role is read from; it is now always `AGENT_ROLE`) is ignored even when written (you may delete it).
- `[git]`: on / off of the 6 git rules (staging everything, pathspec, force push, `--no-verify`, a push that deletes a remote branch or mirrors, and a temporary index).
- `worker_copy_files` in `[launch]`: the list of untracked files copied from the Organizer's clone to a Worker's clone when a Worker pane is opened or restarted (relative to the
  root of the clone; the default is `.env`, and an empty list copies nothing). A file whose destination git does not ignore is not copied. The behavior is in
  [Starting and managing sessions / Files copied to Worker clones](./sessions.md#files-copied-to-worker-clones).
- `web_port` in `[launch]`: the port that `harness start --web` makes ttyd listen on (the loopback address `127.0.0.1` only; 7681 by default). When several repositories use `--web`,
  change it for each repository. The behavior is in [Starting and managing sessions / Using the session from a browser](./sessions.md#using-the-session-from-a-browser).
- `[git.pre_commit]`: the checks run before a commit. `steps` lists ids and cmds. The runner does not know
  languages
  (→ [The approach to checks / The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)).
  The executable removes the caller's PYTHONPATH from its environment when it starts, whether or not it is started
  through the bootstrap, so PYTHONPATH does not reach the steps either. Write checks that need PYTHONPATH on the cmd side (for example
  `PYTHONPATH=src pytest`).
  The steps receive the environment that git passed to the hook (`GIT_*` such as `GIT_INDEX_FILE`) as it is, so
  even in the form `git commit -- <path>`, `git diff --cached` in a step reads the contents that go into that
  commit (the stages of the checks of the harness itself run with `GIT_*` removed →
  [The approach to checks / A form in which doctor does not break itself](./checks.md#a-form-in-which-doctor-does-not-break-itself)).
  - `key_check` (default true) decides whether the added lines are checked for the shape of a key.
    `key_check_allow` holds its exceptions (→
    [The approach to checks / The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)).
  - `enabled = false` stops all the checks before a commit, the check for keys included. `key_check = false` stops
    only the check for keys.

# Languages, GitHub, and documents

- `[node]`: whether to run the Node tools, and the checks the repository runs (`[node.commands]`) (→ [Language guard and tools](./languages.md#language-guard-and-tools),
  [Language guard and tools / Registering a command for a Node check](./languages.md#registering-a-command-for-a-node-check)).
- `[language] github` — the language of the text written on GitHub (`ja` or `en`). It covers the titles, bodies, comments and reviews of
  Issues and pull requests, commit messages, and Release notes. Not written, empty, or a value that is not a language gives the language
  of the repository, and a value that is not a language fails doctor (C33). In a clone that writes it, the notice at the start of the
  session says the value, and the subject of the commit of the automatic update at session start is in that language too. Documents stay
  in the language of `[language] repository` even when it is written.
- `[github]`: whether to use the CI workflow (`workflows`). When true (the default), sync delivers the CI workflow
  that the harness manages (`.github/workflows/harness-checks.yml`). When false, sync does not deliver it (and the next sync
  deletes it if it was delivered before), and the item GH-token becomes `disabled` (the reason is in docs/decisions/sync.md of agents-harness, "管理下の workflow は [github] workflows で断る").
  The vulnerabilities of the dependencies are watched not by a workflow but by Dependabot alerts and security updates
  of the repository (the item GH reads them with the GitHub API; doctor never writes them). The retired keys
  `dependabot`, `audit_runner` and `audit_level` are ignored even when written (you may delete them).
  - For the step that installs the harness in CI (the bootstrap step that installs the pinned version, for
    example `.agents/harness/bin/bootstrap install`), pass the job's token in the env of that step as
    `MISE_GITHUB_TOKEN: ${{ github.token }}`. No secret has to be made. The github backend of mise fetches Release
    assets through the GitHub API, and requests without a token are limited to 60 an hour per IP, so on the
    runners GitHub provides, which share IPs, the install can fail with 403 because other users used up the limit.
  - It goes in the env of the step because a jdx/mise-action in an earlier step does not necessarily pass a token
    on to later steps. Up to v5.1.0, jdx/mise-action by default writes the workflow's own token to
    `MISE_GITHUB_TOKEN` for the later steps; from v5.1.1 it does not by default (it does when
    `persist_github_token` is true; from the description of v5.1.1 in the Release of jdx/mise-action).
  - The delivered workflow is for github.com. With another GitHub (GitHub Enterprise and the like), set
    `workflows = false` and write your own.
  - doctor's GH-token checks this form. For each job of a workflow, it finds the first step that installs the
    harness and checks whether the job's token or a secret reaches that step. A step on a runner GitHub provides
    that gets no token is a defect. A step whose form cannot be read or confirmed is not counted, and the fact that
    it is not checked is shown in the note (if no step has a readable form, the item is `skipped`). Whether a
    passed secret exists and which permissions it has cannot be seen from the local clone, so they are not checked.
- `[docs]`: the settings shared by the 4 document checks (→ [Writing documents](./documentation.md#writing-documents)).
  `enabled = false` stops the 5 commands `harness docs`, `markup`, `terms`, `claims` and `drift`.
  - `require_anchor`: requires a heading in links to `.md` files.
  - `require_index_coverage`: checks that the table of contents does not miss any heading directly under
    `roots`.
  - `require_adr_qualifier`: makes external ADRs be written as `<repository name>'s ADR NNNN` (in Japanese,
    `<リポジトリ名> の ADR NNNN`).
  - `path_extensions` / `code_extensions` / `identifier_source_extensions`: the extensions to scan.
  - `allow_suffix_match`: false by default (exact match relative to the repository root).
  - `count_units`: the unit words picked up as countable claims. Empty by default.
  - `markup_allow_symbols`: characters excluded only from the symbol rule. A way out so that symbols that are
    content rather than decoration, such as units, are not rejected. Unlike an exclusion per file, the other
    rules for that file remain.
    Place it before the tables (`[docs.xxx]`). If it is placed after them, it is read as a key of that table.
  - Exclusion tables: `[docs.exempt]` / `[docs.exempt_dirs]` / `[docs.claims_exempt]` /
    `[docs.claims_exempt_dirs]` / `[docs.markup_exempt]` / `[docs.markup_exempt_dirs]`.
    They list the .md files and directories that are not checked, and directories are matched as prefixes that
    end with `/`. For a location whose contents increase and decrease every day, if files keep being listed one
    by one, the added ones silently enter the checks.
    The name shows the range of the exclusion. The ones without a prefix are shared (both the existence check of
    references and the periodic review), the `[docs.claims_exempt]` family covers only the periodic review, and
    the `[docs.markup_exempt]` family covers only markup.
  - Declaration tables: `[docs.path_placeholders]` / `[docs.identifier_placeholders]` /
    `[docs.script_placeholders]`. Paths that need not exist, identifiers that need not be in the sources, and
    command names that need not be in `scripts` of `package.json`. The last one is inside the language guard,
    and when there is no `package.json` at the root, that check does not run at all. The delivered harness
    documents are excluded from the checks of a derived repository, so the names mentioned by the harness
    documents do not need to be written here
    (→ [The approach to checks / The checks of the harness itself are not placed in the distributed settings](./checks.md#the-checks-of-the-harness-itself-are-not-placed-in-the-distributed-settings)).
  - Neither kind of table accepts an entry without a reason.

# The settings of the dashboard are written in the [watch] section

These are the settings read by `harness watch` (the dashboard) and by doctor's item T15 (the lag of the claude and
codex versions). How to use the dashboard is described in the dashboard section of the harness README. The keys and
their defaults are not copied here; see `watch` in `section_defaults`
([The code is the authoritative list of keys](#the-code-is-the-authoritative-list-of-keys)). What is placed here are
the decisions about how the keys are laid out, which cannot be seen by reading the keys alone.

- The machine group (sessions, quota, tools, services, ssh) is on by default. Even when `[watch]` is empty, only the
  machine group runs. No per-user settings file (under the home directory) is added, to keep the settings in one file
  (→ [One settings file](#one-settings-file)).
- The activity bar of a session follows the SESSION section and has no switch of its own. The only thing the settings
  carry is the length of one tick (`session_tick_minutes`, in minutes); the number of ticks follows the terminal's
  width, and the glyphs are fixed.
  - The history is built from the `timestamp` of the conversation record of each live session (Claude's jsonl,
    Codex's rollout). For Claude, it is the time that has a `user` or `assistant` line plus the spans of
    `turn_duration`; for Codex, it is from `task_started` to `task_complete` (or `turn_aborted`).
  - The records have no line that says the session was waiting for an approval. In Claude's, the gap from a `tool_use`
    to its `tool_result` looks the same for an approval not yet answered and for a command that is still running
    (conditions measured: Claude Code 2.1.283 to 2.1.301 and codex-cli 0.162.1, 2026-10-16, the records of this
    machine, among them one of 57.6 hours and 3,556 lines). So a tick is busy, idle, or none, and waiting is carried
    only by the last tick, and only when the STATUS of that session is waiting.
  - 0 and more than a day (1440 minutes) are read as the default, 20.
- The resources (the CPU, memory and load of the machine, and the CPU and memory of each session) are on by default, with one key, `resources`. The interval
  is not a key of its own; it is that of the sessions' reading (`--sample`).
  - The reading uses the `ps` table the sessions reader already holds each time, and reads `/proc/<pid>/stat` only of the processes below it. The cost measured
    is 0.6 to 0.9 milliseconds per look for 13 sessions and about 70 processes, against 21 milliseconds for `ps`. So the only reason to switch it off is not
    wanting the columns on the screen, not the cost of reading `/proc`.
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
  - The span shown is not a setting: it is the length the end of the window's name gives (`5h`, `7d`; a name that cannot be read is a day). Windows move at different speeds, and one value would draw the 7d row flat. How much is read, and how a stretch with no value is treated, are in agents-harness's decision record events.
- The clone group (pulling origin and restarting the dev servers) is off by default, and taking in origin (`pull`) and looking after the dev servers are decided separately.
  - `pull` is the switch for taking in origin (fetch, merge, install, restarts, and afterPull), not the switch for
    looking after the dev servers. The servers written in the settings (`[[watch.servers]]`) and the servers of
    `--start` are subject to reading their state, the verbs, the access panes, and starting at startup, whatever
    `pull` is and whether or not an agent works in the clone. The dashboard restarting a dev server is a form meant
    for a clone that an agent edits, because only the merge writes the working tree.
  - Even when `pull` is on, `watch` refuses only the pull in a clone where an agent session of this machine is working.
    The place meant for it is a separate checkout for serving (a clone that neither people nor agents edit).
  - What refuses the pull is chosen with `pull_allow_roles` (a list of roles; empty by default). The pull is allowed only when
    the role (`AGENT_ROLE`) of every session in the clone is exactly one of the listed ones. When it is empty, any agent
    session refuses it (the form so far). An Organizer does not implement the Workers' tasks, so a merge into a clone with only
    an Organizer is unlikely to change a file that is being edited. Writing `["organizer"]` lets that clone pull.
  - A session whose role cannot be read refuses the pull whatever the list holds. That is a session without `AGENT_ROLE` (a plain
    session started by hand) and a session whose environment cannot be read. The reason is not to change, on a guess, the files
    a possible Worker is editing by a merge. A Codex pane that the launcher started has `AGENT_ROLE`, which shows as the `role` of
    the session row, so writing it in the list allows it. The reason for the refusal tells a role that is not in the list from a
    role that cannot be read.
  - Writing `worker` in the list is not prevented. A merge changing the files a Worker is editing is then the responsibility of
    the user who wrote it.
  - In an allowed clone, the refusal for an uncommitted change that overlaps the incoming paths and `pull_blocked` still apply as
    before. While an Organizer has uncommitted changes, the pull is stopped for the overlapping paths, which protects them.
- The keys of the clone group take two forms.
  - What holds one value or a list of strings is a flat key, not a table (`pull`, `pull_branch`, `pull_remote`,
    `pull_allow_roles`, `pull_blocked`, and `pull_dependency_paths`). An entry of `pull_blocked` is a `<prefix>=<reason>` string, and the
    part before the first `=` in the value is the prefix.
  - What holds fields is an array of tables (`[[watch.after_pull]]` and `[[watch.servers]]`). Lists of prefixes (`restart_paths` and
    `ignore_paths`) and lists of argv (`start`, `stop`, and `probe`) are written in place of predicates and closures.
- T02 also looks at the keys in the rows of an array of tables. The walk of T02 does not look inside an array, so the
  keys of a row are kept separately in `ROW_KEYS` of config. This is the authoritative list of the keys of a row, and
  the reader of `watch` reads a row with the same list, so the check and the reader cannot disagree. A misspelling is
  reported in the form `watch.servers[2].restart_pathes` (the number counts from 1).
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
    (that is a choice of value, not an on/off switch, and nothing calls for one). Claude's is written as an alias
    because the alias resolves to the default Haiku of each CLI version, so the model id does not go stale. Codex has
    no alias, so its model is written as an id.
  - The precedence between the keys of the settings and the flags is written in `harness watch -h`.
- A token is sent only to limited destinations.
  - The quota token is read from the credentials that the CLI wrote on the machine, and is sent only to the endpoint
    that issued it. It is not left in logs, events, or files.
  - For GitHub's releases/latest, the token of the environment variable `GITHUB_TOKEN`, or else of `gh auth token`, is
    put in a header only when a request is made. It is sent only to GitHub's own API and to an address of this machine
    (http on 127.0.0.1 and ::1), and not when another host is written in `github_api`. `github_api` is a setting of the
    repository itself, so if the destination of the token were left to the settings, a derived repository could write
    its own server and receive the token of whoever ran doctor.

# The commands to run at fixed moments are written in [phase]

`harness workers add`, `harness workers remove`, `harness tasks accept` and the start of a Claude session run the commands of `[[phase.<phase>]]` in the settings.
The keys and their defaults are not copied here; see `phase` in `section_defaults`, in [The code is the authoritative list of keys](#the-code-is-the-authoritative-list-of-keys).
Here are the decisions that reading the keys does not tell. The place, the form, the reasons and the measured values are in the decision record phases of agents-harness.

- There are four phases, and the default of each is no command (nothing runs).
  - `worker_add` runs when `workers add` has prepared the clone, before the pane is opened. The directory is the clone of the Worker that is added.
  - `worker_remove` runs when `workers remove` has closed the pane. The directory is the clone of the Worker that stays.
  - `task_accept` runs when `tasks accept` has recorded the acceptance. The directory is the clone of the Worker that had the task, and it runs only when every session in that clone is idle.
  - `session_start` runs last in the hook of the start of a Claude session (`session-start-tools`), in the clone of that session itself. Codex has no SessionStart hook wiring, so Codex does not run it.
  - There is none before `tasks assign` or `restart`, because another process would then write a clone that has a running session.
- They run with no confirmation. The commands written in the settings run from the subcommands that the permission rules let through without confirmation (`harness workers` and `harness tasks`), and from the SessionStart hook. There is no approval. For a repository you do not trust, read `[[phase.*]]` before you use it (the user's decision). `harness phases list` shows what runs.
- Only the definitions of the settings committed at HEAD run; what is half written in the working tree does not. The three phases on the Organizer's side read HEAD of the Organizer's clone, and `session_start` reads HEAD of the clone of the session. A phase whose settings have a mistake says why and runs nothing.
- A row has `command`, and may have `label`, `args`, `timeout_seconds` and `required`. The form is that of `[[watch.after_pull]]` (`label`, `command`, `args`) with the limit and the handling of a failure added. No shell is used; `command` and `args` are started as they are. The environment is the one `mise env` resolves in that clone, and the variables `HARNESS_PHASE`, `HARNESS_PHASE_LABEL`, `HARNESS_PHASE_CLONE` and `HARNESS_PHASE_ORGANIZER_ROOT` (and, when known, `HARNESS_PHASE_WORKER` and `HARNESS_PHASE_ISSUE`).
- A failure warns and the operation goes on; only the failure of a row with `required = true` stops it (`worker_add` does not open the pane; `worker_remove` and `task_accept` are already done, so the exit code only becomes 1; it cannot be written for `session_start`). A command past its limit is stopped with its children.
- Nothing runs in a clone that has a running session. Two phases do not run in one clone at the same time. The whole output stays outside the clone, in `<state>/agents-harness/phases/<repository>/`, the newest 20.
- Whoever writes a long cleanup command makes sure that it does not break a clone that is running. The cleanup rows of this repository (deleting `profraw`, `cargo clean -p` and `cargo build`) end with `cargo build`, because `cargo clean -p` also deletes `target/debug/harness`, and the hooks of that clone cannot start until it is built again.

# The flow of the work is chosen in [tasks]

The flow the Workers hand the work over in (a push to the default branch, or a pull request) and the way a pull request is merged are chosen in `[tasks]` of the settings.
The keys and their defaults are not copied here; see `tasks` in `section_defaults`, in [the code is the authoritative list of keys](#the-code-is-the-authoritative-list-of-keys).
What is here is what the keys do not say by themselves. Where it is, its shape, the reasons and what was measured are in the `tasks` record of agents-harness's decision records.

- There are two flows. In the push flow the Worker works on the default branch and pushes to it, and the Organizer reads the pushed commits. In the PR flow the Worker works on a branch and opens a pull request whose body says `Fix #<Issue number>`, and the Organizer reviews it on the pull request and merges it.
- The default is the PR flow. A repository that does not write `[tasks] flow` works in the PR flow. A repository that works in the push flow writes `flow = "push"` and commits it.
  A repository that does not use GitHub (its origin is not a GitHub repository) is stopped by `harness tasks assign` in the PR flow, with the reason, until it writes `flow = "push"`.
- The flow is read from the settings committed at HEAD of the clone (a value that is only in the working tree is not read). `harness tasks assign` writes the value it read into the record of the task, so a task keeps the flow it was assigned under. When the value the Worker's clone has committed differs from the record, `harness tasks brief` and `report` warn.
- In the PR flow, when a pull request cannot be made (the origin is not on GitHub, `gh` is missing, or it is not logged in), `harness tasks assign` and `report` stop with the reason. To work in the push flow, write `push` for `[tasks] flow`.
- In the PR flow the guard stops a push from a Worker's clone to the default branch. A push of a branch, a push of a tag and a push from the Organizer's clone are not stopped. The rule about force push is not changed. When a branch does not hold the tip of the default branch, merge the default branch into the branch and push (do not rebase and force push).
- The writes to GitHub (opening a pull request, a review comment, the merge, deleting a branch) are typed by a role itself with `gh`. The harness only reads from GitHub and writes nothing. The state of a review (approve, request changes) is not relied on; only the record of `harness tasks` holds the state of a task.
- `merge_method` (`squash` or `merge`) is the way the Organizer passes to `gh pr merge`. The subject and the body of the squash commit are the title and the body of the pull request that the Worker wrote, which the Organizer reads and states.
- `push_check` (a list of strings with the program first) is the check a Worker in the PR flow runs before a push. The value used when it is not written is the commented line of the delivered settings. It is read from the settings committed at HEAD of the clone and is not written into the record of the task. When the value cannot be read, the notice says why and sends the Worker to the Organizer.
- A session that has a role is told by the notice at the start of the session the flow of this repository and, in the PR flow, the check a Worker runs before a push. The role text says "the check the notice names" and does not copy the default value.

# The display language is decided by the environment and the settings

The output of the harness (CLI descriptions and results, deny reasons, hook notices, and the text of doctor)
exists in Japanese and English. The original is Japanese, and English is a translation (messages.toml in
src/agents_harness/locales/en/ of agents-harness, and help.toml, which holds the descriptions of
`<subcommand> --help`. They are not delivered to derived repositories but bundled in the executable). Messages
that do not have a translation yet are shown in Japanese, so during the transition one output can mix two
languages. The `--help` descriptions of the development subcommands, which run only in the harness repository,
are not translated.

The display language is the first one that is decided when the following are checked from the top. The
authoritative definition is crates/agents-harness/src/i18n/language.rs of agents-harness.

1. `AGENTS_HARNESS_LANG` (`ja` or `en`). A value that does not indicate a language is treated as absent, and
   the next one is checked.
2. The first non-empty one of `LC_ALL` → `LC_MESSAGES` → `LANG` (ja for `ja_JP.UTF-8`, en for `en_US.UTF-8`).
   `C`, `C.UTF-8`, `POSIX`, and unsupported languages mean "not specified", and the next step is taken without
   descending to the lower variables (the POSIX convention).
3. `[language] repository`.
4. The default in the code (en).

The notices of the bootstrap sh, which runs before the executable is started (it cannot start it, it cannot
build it, or it installed mise), are decided in the same order. For 3, it reads with sed only the one line in the
form that init writes (`repository = "ja"` or `"en"` in the `[language]` section), and if it cannot read it in
that form, 4 is used. The default is en, so without reading it, only the notice when the harness cannot be
started and the text of guard's deny would be in English in a ja clone, which would differ from the language of
the executable. The TypeScript checkers do not read 3. When they are started
from a subcommand of the executable, the executable passes the language it decided, including 3, through 1, so
they decide by 1, 2 and 4 only when they are started directly.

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
automatic update and the text of the reason field of the record are shown in the display language. init writes
the template into a clone without settings, so its head comment is in the language that init decides (the next
paragraph). The head comment of a file is drawn in the language at the time it is written, so after the
language is changed, the comment of an existing file stays in the previous language until the file is written
again (the version pin when init or sync --to writes it, the version pin file only when sync creates it, and the
record of the template when template apply rewrites the record).

For the delivered documents, role prompts, skills, and package.fragment.json, the translation in the language of
this value is delivered if it exists, and otherwise the original, to the same destination (the rules for the location of
translations and for the table are in
[Writing documents / Translations are kept in pairs with the sections of the original](./documentation.md#translations-are-kept-in-pairs-with-the-sections-of-the-original)).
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

To change the language after creating the repository, rewrite this value and run sync (the delivered documents
and role prompts change), then check with `template apply --check` and run `template apply`. Until the seeds are
applied, the table of contents of the AGENTS.md seed (the headings of the previous language) does not reach the
headings of the delivered documents, so the document check (doctor's C21) fails, and doctor's C33 counts the
seeds that are still versions in the previous language and reports fail.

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
not the place to decide the display language for each viewer. "Turning rules off with environment variables is
not adopted" in [Behavior on / off also goes in the settings](#behavior-on--off-also-goes-in-the-settings) is a
rule about how rules apply, and the display language does not change how rules apply. Decisions, values, exit
codes, and the keys and values of doctor's `--json` do not change with the language. This is the same treatment
as reading `{role}` of `[session]` from the environment.

`AGENTS_HARNESS_LANG` exists to fix the language when the decision tables start the executable (the decision
tables compare Japanese messages). `LC_ALL=C` is not used for this because it would also change the messages of
child processes such as git. The messages of tools outside the harness, such as git, mise, and cargo, stay in the
user's locale. The development tools in which the harness reads its own output (harness-only and check-derived)
read doctor's `--json`, not the lines meant for people.

# The language of the messages between agents is decided by the settings

The messages the agents send to each other are written in the language of `[language] message` (`ja` or `en`; the default is `en`). They cover
the messages between an Organizer and a Worker, between the Organizers of different repositories, and the bodies of assignments, reports and
rejections. Issues, commit messages, documents, and the titles, bodies and comments of pull requests are not covered. Documents are written in the language of the repository
(`[language] repository`). The language of the replies to the user is a separate key (→ [The language of the replies to the user is chosen per role by the settings](#the-language-of-the-replies-to-the-user-is-chosen-per-role-by-the-settings)).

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
  including the head lines of `read` and the table of `list`). The reader is an agent, and when the body is English (the default), a frame that is only Japanese would mix two languages on one screen.
  In the implementation, these two subcommands fix the display language to English before they print (the display language decided by the environment and the settings is not changed). The keys and values of `--json` do not change with the language to begin with.
- What stays in the display language: the `--help` of these two subcommands (a usage document), the screen of `harness watch` and `harness sessions` (screens that people read), the output of hooks (except the notice line above), and
  the notice at the start of the session.
- A clone that writes in Japanese writes `message = "ja"`. Doctor (C33) checks that a value that is not a language fails, and says in a note that the default English applies when it is not written.

There is no function to translate a message that arrived. The receiver reads a message in another language as it is, and when it replies, it does not match the language that arrived but writes in the
language of the settings.

# The language of the replies to the user is chosen per role by the settings

The replies that an Organizer and a Worker write to the user are written in the language of the key of their role, `[language] organizer_reply` or `[language] worker_reply` (`ja` or `en`).

- A reply is the text a session writes to the user in the conversation: its answers, its reports to the user and its questions to the user (including AskUserQuestion). What is not a reply:
  Issues and their comments, commit messages, and the titles, bodies and comments of pull requests (in the language of `[language] github`, or of the repository when it is not written), and documents and comments in code (in the language of the repository). The messages between agents are decided by `[language] message`. The output of a tool quoted inside a reply is not translated.
- Not written, empty, or a value that is not a language: the language of the repository (`[language] repository`). This is the same as how replies were written when the key did not exist, so a clone that writes nothing does not change its behavior.
  A value that is not a language fails doctor (C33) with the value as the reason (if the language of the repository silently applied, a mistyped value would be ignored with nothing said). As with the language of the messages, the environment does not change it and the settings alone decide.
- The value is told in one sentence by the notice at the start of the session, at the start of a session that has a role, after a compaction of the conversation, and in the new conversation after `/clear` (the value of the session's own role only). A session without a role, and Codex,
  which has no SessionStart wiring, read the rule in the role text and in this section.
- To make only the Organizer Japanese and the Worker English, write `organizer_reply = "ja"` and `worker_reply = "en"` while the language of the repository stays `en`.
