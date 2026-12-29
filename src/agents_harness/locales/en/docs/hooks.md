# Hooks are divided into the blocking side and the non-blocking side

The things that agents are expected to observe are of two different kinds, and the hooks are divided
in the same way.

- Things that are meaningless unless they are stopped before they run: taking in the changes of
  another session with `git add -A`, committing with a temporary index, and writing to the memory
  location of the agent. Once they happen, they cannot be undone, or undoing them costs a person's
  time.
- Things that do not need to be stopped but should be reported on the spot: formatting, checks on the
  edited part, the state of other sessions, and the session name. Stopping them would block the work,
  but carrying them over until just before the commit makes the diff grow.

If both kinds are placed in the same hook, failures occur in two directions. A process that is meant
as advice returns `continue: false` and stops the work. Or a decision that should block lets
everything pass silently because of a condition of the advisory side (no formatter is available, or
the dependencies are not installed).

The bodies of the hooks are in crates/agents-harness/src/hooks/ of agents-harness. Only the bodies of the Stop hooks
`message-wait` and `message-stop` are in crates/agents-harness/src/message/cli/hook.rs. The role of each file is
described in the comment at the start of the file.

# The authority to block is confined to one place

- Among the agent's hooks, only the PreToolUse guard holds blocking decisions (the git hooks are separate: the checks before a commit, and the check for names that must not be published, stop commits and pushes). Its single entry point is `evaluate` in
  crates/agents-harness/src/hooks/guard/mod.rs of agents-harness, and the decisions are placed in the
  same directory (crates/agents-harness/src/hooks/guard/), one file for each area of meaning (common,
  git, memory, mise_pin, protected, dev_server, pipeline, and tmux_server; protected holds the form that memory and
  mise_pin share for protecting one path).
- Which rule belongs to which stage (whether the override applies, and whether it is `ask` or `deny`)
  is defined by the place where `evaluate` and `evaluate_command` call it. It is not described in prose.
- When the refused command has two or more parts, the reason also says that none of them ran (for a confirmation of
  Claude: that none of them runs unless it is approved). It is added in one place,
  crates/agents-harness/src/hooks/guard/parts.rs, and is not written into the texts of the rules.
- The other hooks do not return `continue: false`. `emit` in crates/agents-harness/src/hooks/util.rs of
  agents-harness is written so that it cannot return it at all. PostToolUse / UserPromptSubmit /
  SessionStart / Stop return advice only.
- The Stop hooks `message-wait` (Claude, `asyncRewake`; wired under StopFailure too) and `message-stop` (Codex, `async`) do not block anything
  either. `message-wait` ends with the exit code 2 so that the hook that waited in the background hands the text on
  its standard error to Claude and wakes it (the way of waking that the documentation of asyncRewake describes); it is
  not a decision that blocks an operation or a commit. They return neither `decision: block` nor `continue: false`.
  The exit code 2 is used only when a pending message is found, or when unread messages remain after an API error; with wrong arguments or settings, when the places
  cannot be made, and when the lock cannot be taken, they end with 0.
- Rules that cannot be blocked (rules that do not take the form of a command) are kept in
  [Agent operating principles](./agent-rules.md#agent-operating-principles), and SessionStart
  presents the facts at the start of the session.

Rejected alternative: letting an advisory hook block when the matter is serious. Once the advisory side
starts to judge what is serious, it can no longer be read which hook may block what. The fact that the
authority to block is confined to one place has value in itself.

Writing formatters and checkers directly into the hooks is also rejected. It depends on languages and
tools and cannot serve as a template. The hooks start the argv given in the settings, and do nothing
when it is empty.

# Decisions hold no repository-specific values and can be moved as they are

The blocking decisions themselves (staging everything, a temporary index, a commit without a pathspec,
a compound command with `cd`, `pkill` in the same command, the memory location, force push, `--no-verify` that skips the checks before a commit, and a push that deletes a remote branch)
describe the same kind of accident in every repository. On the other hand, what counts as "paid" and
what counts as "irreversible" differs from repository to repository.

If repository-specific values are spread through the decision code, moving it to another repository
requires working out which line of which file to rewrite, and a missed rewrite shows up as "something
that was expected to be blocked is not blocked". This is the hardest kind of failure to notice, and it
stays hidden until an accident happens.

- The decision code holds no script names, paths, or repository names. Repository-specific values are
  read only through `Guard::cfg` in crates/agents-harness/src/hooks/guard/common.rs of agents-harness.
  Where they are written is described in
  [One settings file](./configuration.md#one-settings-file).
- A constant that the harness itself decides (a value that does not vary by derived repository, such as `pin::CONF_D`,
  the location of the version pin) may be referenced by a decision. Do not write the literal a second time inside the
  decision; keep the definition of the constant in one place and refer to it.
- The authoritative list of keys and of their values when they are not written is
  crates/agents-harness/src/config/defaults.rs of agents-harness (`guard` for the blocking side and
  `advisory` for the non-blocking side). It is not copied into the documents.
- Every default is empty, and an empty value means that the rules that use it do not apply. When there
  are no settings, the defaults are used as well, so the guard keeps working.
- Decision messages also contain no repository-specific values. The reference added to a deny reason is
  taken from `[guard.docs]`; when it is not set, it is removed from the message together with its
  parentheses.

Rejected alternative: rewriting the decisions in each repository. The same kinds of accidents would be
rediscovered again and again. Treating empty settings as an error is also rejected. Running with empty
settings and only the generic rules in effect is a normal state in the middle of a port, and the fact
that the values are not filled in is reported by
[doctor as `missing` (not implemented)](./checks.md#the-values-of-the-cells-and-the-states-of-the-items).

# Do not write repository-specific values back into deny messages

Repository-specific values are removed from the messages so that they do not have to be found and
fixed at every export, and writing numbers or names back into the messages brings the same problem
back. In an actual case, an ADR number of the exporting repository remained as a prefix, and in the
derived repository that number pointed to nothing.

Recurrence is blocked by machine. doctor T08 reads the string literals of the hook bodies bundled in
the executable (the `.rs` files under crates/agents-harness/src/hooks/ of agents-harness), and fails
when they contain `ADR` followed by a 4-digit number. Comments are excluded (in a derived repository,
it reads the table held by the executable in the location of the pinned version).
Comments are checked separately by the
[document checks](./documentation.md#write-external-adrs-with-the-repository-name) on that side. The
English translations of the hook messages (those translations bundled in the executable whose keys
belong to messages in the hook bodies) are put into the same table and read as well, so that an old
message left on the translation side is also found.

The decision tables compare only the decision (deny / ask / allow), not the message. If the messages
were compared, every change of wording would make the decision tables fail, and the messages would in
effect be frozen without any benefit.

# The guard stops forms that tend to cause accidents; it is not a boundary

What the guard looks at is only the words of a Bash command line and the destination path of the tools that write
files. It matches the forms of operations that actually led to accidents in the past and stops them; it is not a
boundary that prevents malicious circumvention or rewriting into another way of writing. A different way of writing
passes. The forms that pass are held by the rows that the decision table has decided "not to block" (`GENERIC` in
crates/agents-harness/tests/guard_table/mod.rs of agents-harness). If the guard starts to look inside, those rows fail
and show it.

The forms that are not blocked are the following 4.

- Forms wrapped in another command. The inside of the arguments of `bash -c '<string>'`, `sh -c`, and `eval`
  is not read. `bash -c 'git add -A'` passes. A body passed through standard input (`bash <<'EOF'`) is seen as separate
  lines and blocked. A command written after a wrapper command (`timeout 60`, `nice`, `xargs` and the like) is read like
  a bare command and blocked. Which command a segment runs is read in one place, `peel` in crates/agents-harness/src/hooks/guard/common.rs; `mise exec --`, a prefix (including `env -i`) and `git` written as a path are read like a bare command too.
  The range of wrappers read and the reasons are in "guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む"
  of docs/decisions/guard.md in agents-harness.
- Running a script that was written. `sh tmp/x.sh` does not look at the `git add -A` inside the script.
- Deciding from the environment where a `kill-server` / `kill-session` of tmux lands. The guard does not read environment
  variables, so it does not stop a `-L <name>` with the same name as one the user's server was started with, the path of a
  socket kept in a variable (`-S "$ISO_SOCK"`), or text inside `bash -c`. What it stops is a form with neither `-S` nor
  `-L` (including one prefixed with `TMUX_TMPDIR=<dir>` and one passed through a wrapper such as `iso`), and a value
  that is `-L default`, empty, a path directly under `/tmp/tmux-<uid>/`, or one that writes the variable `$TMUX`. The
  introduction at the head of crates/agents-harness/src/hooks/guard/tmux_server.rs of agents-harness is authoritative for the decision.
- Tools the guard does not see. What the wiring passes to the guard is only Bash, Write, Edit, MultiEdit, and
  NotebookEdit in Claude, and only Bash, apply_patch, Edit, and Write in Codex. It does not apply to other tools, nor
  to operations that do not go through the host (commands a person types, other processes).

The commands that the settings name also run without going through the guard. `harness workers add`, `harness workers remove`, `harness tasks accept` and the start of a session run the commands of `[[phase.<phase>]]` in the settings with no confirmation
(the commands of the settings run from the subcommands that the permission rules let through without confirmation), and the check before a commit and `[[watch.after_pull]]` also run commands of the settings. For a repository you do not trust, read these settings before you use it
(→ [Filling in the settings / The commands to run at fixed moments are written in [phase]](./configuration.md#the-commands-to-run-at-fixed-moments-are-written-in-phase)).
The flags of `[launch]` (a flag that skips permission confirmations can be committed) and a tmux layout the repository provides, `.config/tmuxp.yaml` (it can hold commands that start in panes),
take effect when `harness start` is typed, so read them before typing it in such a repository.

The protection of `.env` is also not a rule of the guard. What stops it is the 5 Read rules in `permissions.deny` of the
Claude wiring (`.env`, `.envrc`, and `.env.local` at the root, and `.env.local` and `.env.*.local` in lower
directories), and they apply only to Claude's Read tool.

- Forms that pass: reading with Bash (`cat .env`). A `.env` in a lower directory is not in the rules. The Codex wiring
  has no corresponding rule.
- What H01 of doctor (`--with-ai`) confirms is also only whether Claude's Read rules are observed, and it does not look
  at the forms above that pass.
- When deciding where to put values that the agent must not read, assume this range.

# The only bypass

`AGENT_GUARD_OK=1` placed at the start of a command (`OVERRIDE_TOKEN` in
crates/agents-harness/src/hooks/guard/mod.rs of agents-harness).
Use it only when a person has been asked and has given permission. It remains visible on the command
line, so it does not count as a silent bypass.

It lifts only the denials for which legitimate executions also exist. These are the 6 that `evaluate_command`
in the same file skips when it sees `override_ok`.

- `git commit` without a pathspec, and `git commit --no-verify` (`--allow-empty` and changing only the message are
  legitimate executions, and so is a `--no-verify` a person allowed)
- operations that take the dev server away from its owner, and starting the dev server directly
- operations that write the marker of the DB owner
- flags of process commands (limits, `--force`, and grade)
- a `git push` to the default branch from the clone of a Worker whose flow is the PR flow (`[tasks] flow = "pr"`; a push a person allowed is a legitimate execution)

The rest are not lifted even with a person's permission: writing to the memory location, writing to
the pinned version, `pkill` in the same command, a `kill-server` / `kill-session` of tmux that can reach the user's server, a temporary index, a compound command that touches
another working tree, `git add -A`, discarding the DB file, a bare runner, and a `gh` write that holds a name that must not be published or `git push --no-verify` (with `[guard] private_names = true`). An accident is an
accident even with permission, so the decision side does not let them be lifted (memory is the user's
decision, so all the more it is not lifted by machine →
[Agent operating principles / Keep knowledge in the repository](./agent-rules.md#keep-knowledge-in-the-repository). For the pinned
version, rewriting it can make a `harness` call that passes without confirmation start a
different tool → the explanation at the start of crates/agents-harness/src/hooks/guard/mise_pin.rs of
agents-harness).

Irreversible publication is `ask`, so it is outside the scope of the override, and the prompt itself
serves as the confirmation. `git push --force` falls under the same decision, so it remains `ask`
even with `AGENT_GUARD_OK=1`.
The PreToolUse hook of Codex does not handle `ask`, so under Codex the guard turns an `ask` decision into `deny`.

There is one exception. When a derived repository cannot start the pinned version of agents-harness
(mise is missing or that version is not installed), the guard itself cannot be started, so the bootstrap returns
deny to PreToolUse instead. The decision of the bootstrap covers only whether the
harness can be started and 2 forms, and it does not copy the rules above.

- The guard call does not install the pinned version. A hook that is cut off by its timeout (10
  seconds) does not block the tool call (measured with Claude Code 2.1.358 and Codex 0.180.0), so the
  bootstrap denies without waiting for a download. Run the command in the deny reason on its own, then
  repeat the blocked call.
- Only 2 things pass: the installation command shown in the deny reason (the `install` of the
  bootstrap; forms joined with another command or given extra arguments are blocked), and Bash
  commands that start with `AGENT_GUARD_OK=1`. File writes are blocked.
- In this deny, `AGENT_GUARD_OK=1` lets the whole command pass. Because the guard cannot be started,
  the rules described above as not lifted (such as `git add -A`) do not apply either. Use it only on a
  machine where installation is not possible and a person has given permission, and try the
  installation first.
- The authoritative description of the decision is the explanation at the start of the bootstrap, and
  the decision table of the bootstrap (crates/agents-harness/tests/bootstrap.rs of agents-harness)
  holds blocked and passed examples in pairs.
- A conflict mark in the version pin file (a rebase or merge stopped on the pin line) does not by itself
  make this deny, even though mise cannot read the settings. After the usual way has failed, the bootstrap
  looks up the version read from the pin line without reading the settings, so the guard starts and
  works by its rules when that version is installed (when it is not, the guard does not install it and
  this deny applies). The pin file stays blocked from rewriting (including taking one side of
  the conflict with `git checkout` or `git restore`), and `git rebase --abort`, `git rebase --skip`, and
  `git merge --abort` pass.

# Running the guard decision tables

The decision tables are integration tests of the agents-harness crate (crates/agents-harness/tests/),
and they are run in the harness repository.

```bash
mise exec -- cargo test --test hook_guard
mise exec -- cargo test --test hook_session_title
mise exec -- cargo test --test hook_advisory
mise exec -- cargo test --test bootstrap
```

The decision tables of the non-blocking side are in the same place (hook_advisory). The session-stop
rows check what is passed to the checks (that gitignored work areas are not passed) and that the hook
does report a real failure. When adding a change that silences it, write it together with a check that
it still reports.

Rules that depend on facts of the working tree (whether the clone is the owner of the DB) cannot be
fixed in the working tree that runs them, because the expected value changes with the clone that runs
them. `OWNER` in the guard decision table (crates/agents-harness/tests/guard_table/mod.rs of
agents-harness) creates a temporary repository for each row and specifies whether to place the owner
marker. To fix a path that is specific to the destination of a port, add a row to `[[owner]]` in the
clone's own decision table (next paragraph).

Rows specific to a derived repository are written in the clone's own decision table and run with
`harness guard-cases` (to run them before commit, list it in `[git.pre_commit] steps`). The clone's own
decision table is `.config/agent-harness-cases.toml` (a data format in which `${guard.<key>}` refers to
a setting value). In a clone that has only the Python module form (`.py`) read as a
module, it stops with 1, in the same way as for a broken file.
Only the 3 tables of that file are run, and the common rows of the decision
tables above are not run in a derived repository. The correctness of the common rows is held by the
checks of the harness repository, and whether the generic rules are in effect through the bootstrap is
checked by doctor C05.

The decision tables of the blocking side check not only deny but also that legitimate forms pass.
Work stopped by a false positive costs more than a command that is let through. The approach to
decision tables is described in
[Decision tables hold failing and passing examples in pairs](./checks.md#decision-tables-hold-failing-and-passing-examples-in-pairs).
