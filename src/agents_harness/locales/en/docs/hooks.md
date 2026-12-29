# Blocking and advisory hooks

The things that agents are expected to observe are of two different kinds, and the hooks are divided in the same way.

- Things that are meaningless unless they are stopped before they run: putting another session's changes into a commit with
  `git add -A`, committing with a temporary index, and writing to the memory location of the agent. Once they have run, they cannot
  be undone, or undoing them costs a person's time.
- Things that do not need to be stopped but should be reported on the spot: formatting, checks on the edited part, the state of
  other sessions, and the session name. Stopping them would block the work, and carrying them over until the commit makes the diff
  large.

The two are kept apart because placing them in the same hook causes two failures: advisory processing stops the work, and a
decision that should block lets everything pass without saying anything because of a condition on the advisory side (no formatter,
or dependencies that are not installed).

# Only the PreToolUse guard blocks

- Among the agent's hooks, only the PreToolUse guard holds blocking decisions.
- The git hooks are separate: the checks before a commit and the check for names that must not be published stop commits and pushes.
- The PreToolUse hook of Codex does not handle `ask`, so under Codex the guard turns an `ask` decision into `deny`.
- When the refused command has two or more parts, the reason also says that none of them ran. For a confirmation of Claude, it says
  that none of them runs unless it is approved.
- The other hooks do not return `continue: false`. PostToolUse / UserPromptSubmit / SessionStart / Stop return advice only.
- The Stop hooks `message-wait` (Claude; set under StopFailure too) and `message-stop` (Codex) do not block anything either.
- `message-wait` ends with exit code 2 so that the hook that waited in the background wakes Claude. It is not a decision that blocks
  an operation or a commit.
- Rules that cannot be blocked (rules that do not take the form of a command) are kept in
  [Agent operating principles](./agent-rules.md#agent-operating-principles). A SessionStart hook reports the state at the start.

# Repository values of the guard are in the settings

What counts as "paid" and what counts as "irreversible" differs from repository to repository, so
repository-specific values are not held in the decision code and are written in the settings (→
[One settings file](./configuration.md#one-settings-file)).

- Every default is empty, and the rules that use an empty value do not apply.
- When there are no settings, the defaults are used, so the guard keeps working.
- Decision messages also contain no repository-specific values (numbers or names). The reference added to a deny reason is taken
  from `[guard.docs]`; when it is not set, it is removed from the message together with its parentheses.

# Commands the guard does not stop

What the guard looks at is the words of a Bash command line and the destination paths of the tools that write files. The rule for
names that must not be published also reads the contents of a file that is passed to `gh` as the body. The guard stops what matches
the forms of operations that have actually led to accidents. It is not a boundary that prevents malicious circumvention or rewriting
into another form, so a different way of writing passes.

The forms that are not blocked are the following 4.

- Forms wrapped in another command.
  - The inside of the arguments of `bash -c '<string>'`, `sh -c`, and `eval` is not read. `bash -c 'git add -A'` passes.
  - A body passed through standard input (`bash <<'EOF'`) is read as separate lines and blocked.
  - A command written after a wrapper command (`timeout 60`, `nice`, `xargs` and the like) is read as if it were written alone and
    blocked.
  - `mise exec --`, a prefix (including `env -i`), and `git` written as a path are also read as if written alone.
  - The range of wrappers that are read and the reasons are in "guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む"
    of docs/decisions/guard.md in agents-harness.
- Running a script that was written. With `sh tmp/x.sh`, the `git add -A` inside the script is not seen.
- Deciding the target of a tmux `kill-server` / `kill-session` from the environment. The guard does not read environment variables.
  - Not stopped: a `-L <name>` with the same name as one the user's server was started with, the path of a socket kept in a variable
    (`-S "$ISO_SOCK"`), and text inside `bash -c`.
  - Stopped: a form with neither `-S` nor `-L` (including one prefixed with `TMUX_TMPDIR=<dir>` and one passed through a wrapper
    such as `iso`).
  - Also stopped: the values `-L default`, an empty value, a path directly under `/tmp/tmux-<uid>/`, and a value that writes the
    variable `$TMUX`.
- Tools the guard does not see.
  - What the hook settings pass to the guard is only Bash, Write, Edit, MultiEdit, and NotebookEdit in Claude, and only Bash,
    apply_patch, Edit, and Write in Codex.
  - It does not apply to other tools, or to operations that do not go through the host (commands a person runs, other processes).

The commands written in the settings run without going through the guard.

- `harness workers add`, `harness workers remove`, `harness tasks accept`, and the start of a session run the commands of
  `[[phase.<phase>]]` in the settings without confirmation (→
  [Filling in the settings / The commands to run at fixed moments are written in [phase]](./configuration.md#the-commands-to-run-at-fixed-moments-are-written-in-phase)).
  The commands of the settings run from subcommands that the permission rules let through without confirmation.
- The check before a commit and `[[watch.after_pull]]` also run commands of the settings.
- For a repository whose origin you do not trust, read these settings before you use it.
- The flags of `[launch]` (a flag that skips permission confirmations can be committed) and a tmux layout the repository provides,
  `.config/tmuxp.yaml` (it can hold commands that start in panes), take effect when `harness start` is run. In such a repository,
  read them before running it.

# Reading env files

The protection of `.env` is not a rule of the guard. What stops it is the 5 Read rules in `permissions.deny` of the hook settings file
of Claude (`.claude/settings.json`), and they apply only to Claude's Read tool. They cover `.env`, `.envrc`, and `.env.local` at the
root, and `.env.local` and `.env.*.local` in lower directories.

- Forms that pass: reading with Bash (`cat .env`). A `.env` in a lower directory is not in the rules. The hook settings of Codex
  have no corresponding rule.
- What H01 of doctor (`--with-ai`) confirms is also only whether Claude's Read rules are observed, and it does not look
  at the forms above that pass.
- When deciding where to put values that the agent must not read, assume this range.

# Rules that `AGENT_GUARD_OK=1` lifts

`AGENT_GUARD_OK=1` placed at the start of a command.
Use it only when a person has been asked and has given permission. It remains visible on the command
line, so it does not count as a silent bypass.

It lifts only the denials for which legitimate executions also exist. These are the following.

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
[Agent operating principles / Write knowledge in the repository, not in agent memory](./agent-rules.md#write-knowledge-in-the-repository-not-in-agent-memory). For the pinned
version, rewriting it can make a `harness` call that passes without confirmation start a
different tool).

Irreversible publication is `ask`, so it is outside the scope of the override, and the prompt itself
serves as the confirmation. `git push --force` falls under the same decision, so it remains `ask`
even with `AGENT_GUARD_OK=1`.

# When the guard cannot start

When a derived repository cannot start the pinned version of agents-harness
(mise is missing or that version is not installed), the guard itself cannot be started, so the bootstrap returns
deny to PreToolUse instead. The decision of the bootstrap covers only whether the
harness can be started and 2 forms, and it does not copy the rules of the guard.

- The guard call does not install the pinned version. A hook that is cut off by its timeout (10
  seconds) does not block the tool call (measured with Claude Code 2.1.358 and Codex 0.180.0), so the
  bootstrap denies without waiting for a download. Run the command in the deny reason on its own, then
  repeat the blocked call.
- Only 2 things pass: the installation command shown in the deny reason (the `install` of the
  bootstrap; forms joined with another command or given extra arguments are blocked), and Bash
  commands that start with `AGENT_GUARD_OK=1`. File writes are blocked.
- In this deny, `AGENT_GUARD_OK=1` lets the whole command pass. Because the guard cannot be started,
  the rules that
  [Rules that `AGENT_GUARD_OK=1` lifts](#rules-that-agent_guard_ok1-lifts) describes as not lifted (such as `git add -A`) do not apply either. Use it only on a
  machine where installation is not possible and a person has given permission, and try the
  installation first.
- A conflict mark in the version pin file (a rebase or merge stopped on the pin line) does not by itself
  make this deny, even though mise cannot read the settings. After the usual way has failed, the bootstrap
  looks up the version read from the pin line without reading the settings, so the guard starts and
  works by its rules when that version is installed (when it is not, the guard does not install it and
  this deny applies). The pin file stays blocked from rewriting (including taking one side of
  the conflict with `git checkout` or `git restore`), and `git rebase --abort`, `git rebase --skip`, and
  `git merge --abort` pass.

# Your own guard table tests

Rows specific to a derived repository are written in the clone's own decision table and run with
`harness guard-cases` (to run them before commit, list it in `[git.pre_commit] steps`). The clone's own
decision table is `.config/agent-harness-cases.toml` (a data format in which `${guard.<key>}` refers to
a setting value). In a clone that has only the Python module form (`.py`) read as a
module, it stops with 1, in the same way as for a broken file.
Only the 3 tables of that file are run, and the common rows of the harness
are not run in a derived repository. The correctness of the common rows is held by the
checks of the harness repository, and whether the generic rules are in effect through the bootstrap is
checked by doctor C05.

To fix a path that is specific to your repository for a rule that depends on facts of the working tree
(whether the clone is the owner of the DB), add a row to `[[owner]]` in the clone's own decision table.

The decision tables of the blocking side check not only deny but also that legitimate forms pass.
Work stopped by a false positive costs more than a command that is let through. The approach to
decision tables is described in
[Decision tables hold failing and passing examples in pairs](./checks.md#decision-tables-hold-failing-and-passing-examples-in-pairs).
