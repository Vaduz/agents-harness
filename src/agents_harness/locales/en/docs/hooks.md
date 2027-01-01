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
- The guard records, outside the clones, a digest of the body of each `gh` write it lets through. The notice of watch about writing on GitHub reads it to leave out what agents on this machine wrote. The record is not part of a decision: when it cannot be written, nothing is denied and nothing is printed.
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
[The settings file](./configuration.md#the-settings-file)).

- Every default is empty, and the rules that use an empty value do not apply.
- When there are no settings, the defaults are used, so the guard keeps working.
- Decision messages also contain no repository-specific values (numbers or names). The reference added to a deny reason is taken
  from `[guard.docs]`; when it is not set, it is removed from the message together with its parentheses.

# Commands the guard does not stop

What the guard looks at is the words of a Bash command line and the destination paths of the tools that write files. The rule for
names that must not be published (with `[guard] private_names = true`) also reads the contents of a file that is passed to `gh` as
the body. The guard stops what matches
the forms of operations that have actually led to accidents. It is not a boundary that prevents malicious circumvention or rewriting
into another form, so a different way of writing passes.

The forms that are not blocked are the following.

- Forms wrapped in another command.
  - The inside of the arguments of `bash -c '<string>'`, `sh -c`, and `eval` is not read. `bash -c 'git add -A'` passes.
  - `capsh … -- -c '<string>'` passes too. `capsh` hands what follows `--` to bash, so it is the same as `bash -c`.
  - A body passed through standard input (`bash <<'EOF'`) is read as separate lines and blocked.
  - A command written after a wrapper command (`timeout 60`, `nice`, `setpriv … --`, `xargs` and the like) is read as if it were
    written alone and blocked.
  - `mise exec --`, a prefix (including `env -i`), and `git` written as a path are also read as if written alone.
  - The range of wrappers that are read and the reasons are in "guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む"
    of docs/decisions/guard.md in agents-harness.
- Running a script that was written. With `sh tmp/x.sh`, the `git add -A` inside the script is not seen.
- Arguments that reach `xargs` through standard input. `xargs git add -A` is blocked, but `echo . | xargs git add` passes.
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
  [Settings / The [phase] section](./configuration.md#the-phase-section)).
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

Put `AGENT_GUARD_OK=1` at the start of a command.

- Use it only when a person has been asked and has given permission.
- It remains on the command line, so it is not a bypass without notice.
- It lifts only the denials for which legitimate executions also exist.

A rule in this section that names a key of `[guard]` applies only when that key has a value (→
[Repository values of the guard are in the settings](#repository-values-of-the-guard-are-in-the-settings)).

It lifts the following.

- `git commit` without a pathspec, and `git commit --no-verify`. `--allow-empty` and changing only the message are legitimate
  executions, and so is a `--no-verify` that a person allowed.
- Operations that take the dev server away from its owner (`dev_owner_scripts`), and starting the dev server directly
  (`unmanaged_dev_scripts`).
- Operations that write the record of the DB owner (`db_owner_claiming_scripts`).
- The rules on the flags of pipeline commands, which are told apart by `pipeline_name_pattern` and
  `pipeline_path_pattern`: limits on the number of items (`max_items`), flags that redo work such as `--force`
  (`force_flags`), and flags that restrict a value (`grades_flag`).
- A `git push` to the default branch in the PR flow (`[tasks] flow = "pr"`) from the clone of a Worker or from a cloud
  session (the environment variable `CLAUDE_CODE_REMOTE` is `true`). A push that a person allowed is a legitimate execution.

Every other deny is not lifted even with a person's permission. They include the following.

- writing to the memory location
- writing to the version pin file
- a `pkill` put in the same Bash call as another command
- a `kill-server` / `kill-session` of tmux that can reach the user's server
- a temporary index
- a compound command that touches another working tree
- `git add -A`
- discarding the DB file (`db_paths`)
- a runner that does not go through mise (`bare_runners`)
- a `gh` write that holds a name that must not be published, and `git push --no-verify` (with `[guard] private_names = true`)

These operations are accidents even with permission, so the decision side does not let them be lifted. Not using memory is the
user's decision, so it is not lifted by machine (→
[Agent operating principles / Write knowledge in the repository, not in agent memory](./agent-rules.md#write-knowledge-in-the-repository-not-in-agent-memory)).
Rewriting the version pin file can make a `harness` call that passes without confirmation start a different tool.

For an `ask` decision, `AGENT_GUARD_OK=1` cannot be used; the confirmation prompt is itself the confirmation.

- Irreversible publication (a script named in `irreversible_scripts`) is `ask`.
- `git push --force`, a push that deletes a branch on the remote, and `git push --mirror` are also `ask`, and stay `ask` even with
  `AGENT_GUARD_OK=1`.
- A forced push to the default branch in the PR flow from the clone of a Worker or from a cloud session is `deny`, and becomes `ask` with
  `AGENT_GUARD_OK=1`.
- Under Codex these become `deny`.

# When the guard cannot start

When a derived repository cannot start the pinned version of agents-harness (mise is missing, or that version is not installed), the
guard itself cannot be started, so the bootstrap returns deny to PreToolUse instead. The decision of the bootstrap covers only
whether the harness can be started and 2 forms, and it does not copy the rules of the guard.

- The guard call does not install the pinned version.
  - A hook that is cut off by its timeout (10 seconds) does not block the tool call (confirmed with Claude Code 2.1.358 and Codex
    0.180.0). The bootstrap therefore denies without waiting for a download.
  - Run the command in the deny reason on its own, then repeat the blocked call.
- Only the following 2 things pass, and file writes are blocked.
  - The installation command shown in the deny reason (the `install` of the bootstrap). The forms with `./` in front and with an
    absolute path pass too. Forms joined with another command or given extra arguments are blocked.
  - Bash commands that start with `AGENT_GUARD_OK=1`.
- In this deny, `AGENT_GUARD_OK=1` lets the whole command pass.
  - Because the guard cannot be started, the rules that
    [Rules that `AGENT_GUARD_OK=1` lifts](#rules-that-agent_guard_ok1-lifts) describes as not lifted (such as `git add -A`) do not
    apply either.
  - Use it only on a machine where installation is not possible and a person has given permission, and try the installation first.
- A conflict marker in the version pin file (a rebase or merge stopped on the pin line) does not make this deny merely because mise
  cannot read the settings.
  - The bootstrap looks up the version read from the pin line without reading the settings. It reads the first pin line: in a
    rebase the side rebased onto, in a merge your own side.
  - When that version is installed, the guard starts and works by its rules. Rewriting the pin file stays blocked (including
    taking one side of the conflict with `git checkout` or `git restore`), and `git rebase --abort`, `git rebase --skip`,
    `git merge --abort`, and `git status` pass.
  - When it is not installed, the guard does not install it and this deny applies. Only the 2 things above pass, so these git
    commands are blocked too. After the installation command has run, the guard starts.
  - When the markers are in a commit and no operation is in progress, `.agents/harness/bin/bootstrap sync --to <tag>` writes the
    file anew (`<tag>` is the newer of the two between the markers). The started guard does not block this command.

# Your own guard table tests

Rows specific to a derived repository are written in the clone's own table tests (`.config/agent-harness-cases.toml`) and run with
`harness guard-cases`. How to write them, which rows run, and the exit codes are in `harness guard-cases -h`.

- Only the tables of that file are run; the common rows of the harness are not run in a derived repository.
- The tests of the harness repository confirm that the common rows are correct.
- doctor's C05 confirms that the generic rules are in effect through the bootstrap.
- For a rule that depends on facts of the working tree (whether the clone is the owner of the DB), add a row to `[[owner]]`
  when you want a test to hold what happens to a path specific to your repository.
- A clone that has only a file in the Python form (`.py`) is treated like a clone without the file, and nothing is run.

The table tests of the blocking side check not only deny but also that legitimate forms pass. Work stopped by a false positive costs
more than a missed block. The approach to table tests is described in
[Table tests hold failing and passing examples](./checks.md#table-tests-hold-failing-and-passing-examples).
