# Starting and managing sessions

The commands in this document are written in the form `harness <subcommand>`. In the harness repository, read them
as the form that specifies the bootstrap by its path ("このリポジトリでのサブコマンドの実行" (running subcommands in this repository) in docs/development.md of agents-harness).

# Starting the sessions

Run `harness start` at the root of the Organizer's clone. With the layout as the template has it, the start goes like this.

1. The Organizer is started in the first window and the dashboard in the second.
2. In the third and later windows, as many Worker panes as `min_workers` in `[launch]` (2 in the template) are opened. The Worker panes are not written in the layout.

After the start, Workers are added and removed with `harness workers` (→ [The number of Workers](#the-number-of-workers)).

- The arguments, and `--check`, which checks without writing anything, are in `harness start -h`.
- Clones are created after the arguments are read. When the command stops on a wrong argument, no clone is added.
- Whether a clone that does not exist yet holds the role prompt is judged by the HEAD of origin (`--check` does the same).

## Preparing the clones

- The clone where the command is run is the Organizer, and the numbered siblings under the same parent directory (`<name>2` …) are the Worker clones.
- A Worker clone that does not exist is made from origin before starting.
- A clone that already exists is neither pulled nor made again. Only the files of [Files copied to Worker clones](#files-copied-to-worker-clones) are copied into existing clones too.

Right after `harness init`, the files it placed are staged and neither committed nor pushed. A Worker clone is made from origin, so as it is it has neither the role prompt nor the hook settings of the guard.

- `harness start` copies the harness files that are not in HEAD in the Organizer's clone (the list of distributed files, the seeds named in the seed record, and the files for the pin and the settings) to the same paths in the Worker clones that this run makes. A symbolic link stays a symbolic link.
- The copied paths are written to the clone's `.git/info/exclude`.
- This copy is not made into clones that already exist.
- `harness start` neither commits nor pushes.
- When any harness file differs from HEAD, a warning about the uncommitted files is printed every time, before tmux is started (`--check` does the same). Until you commit and push, origin and the clones that already exist do not have the files.

## When start stops

The list of conditions is in `harness start -h`. This section says how to fix them and who fixes them.

When there is a Worker clone without the role prompt:

- A clone at an old commit does not have `.agents/harness/prompts/worker.md`. Starting it as it is would leave `$(cat …)` in the layout empty, and that pane would become a Worker without a role prompt, so `harness start` stops without starting tmux.
- To fix it, run `git pull --ff-only` in that clone. `harness start` does not pull other clones.
- If origin does not have the role prompt yet, push from the Organizer's clone first.

When it is run in a repository where `harness init` has not been run (no layout, no version pin, and no directory of distributed files):

- It does not start from the bundled layout.
- Run from a terminal, it asks whether to run `harness init`, and a yes runs it and goes on.
- Without a terminal, on a no, and with `--check`, it says to run `harness init` and stops.
- When the repository has been initialized and only lacks the layout, it says to run `harness sync` and stops.
- Even when init ends with exit code 1, the start goes on if what it needs (the layout, the role prompts and the hook settings) is in place.

When `.gitignore` ignores the harness's hook settings (`.claude/settings.json`, the links of the hosts, and so on):

- An ignored file is not committed and does not reach the other clones. A Worker clone then runs without the hook of the guard and without the permission rules. `git status` does not list ignored files, so they are not in the copy of uncommitted files above either.
- Before writing anything, init shows which line ignores which file and the lines that fix it, and stops. On a terminal it asks whether it may rewrite and add them, and fixes them on a yes.
- While the files are ignored, `harness start` makes no Worker clone and stops without starting tmux (`--check` too).
- A line that excludes a directory (`.claude/`) is not affected by an exception line. Rewrite it to `.claude/*`, then add the exception lines.
- An existing Worker clone without the hook settings stops the start in the same way as one without the role prompt.

When the pinned version of an existing Worker clone is older than v2.39.0:

- `harness start` (before it starts tmux), `harness workers add`, `harness workers open` and a restart of a Worker's pane that the Organizer runs (except `--resume`) stop without opening a pane for that clone (`--check` too).
- To fix it, run `git pull --ff-only` in that clone, then run the command again.
- The one who runs `git pull` is the session of that clone or a person. The Organizer that ran the command does not advance another clone. If a Worker is running in that clone, have that Worker run it.

A Claude started in a new clone stops at the folder trust confirmation (heading `Trust this folder?`; `Quick safety check` in older versions of Claude Code) before its first input prompt.

- `harness workers add` (Claude), `harness workers open`, and the `restart --worker <number>` that an Organizer runs with `--new` or with a `--closed` that restarts the pane read the pane's screen for up to 45 seconds after starting.
- When it stopped at this confirmation, they print that with the pane id. When the banner `Claude Code v…` appears, they print that it passed. The exit code does not change.
- The harness does not answer the screen and does not write the trust. Claude Code records the trust.
- For a Worker clone that the harness made, the Organizer answers the screen after it has the user's approval. The procedure is in "Claude folder trust confirmation" of the Organizer's role prompt.
- The reason and the measured conditions are in docs/decisions/restart.md of agents-harness, "新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す".

## Files copied to Worker clones

Untracked settings files (such as `.env`) reach a Worker neither by a pull nor by creating a clone. So the harness copies them from the Organizer's clone to the same paths in the Worker's clone.

- They are copied when `harness start`, `harness workers add` and `harness workers open` open a pane, and when the Organizer restarts a pane with `harness restart --worker <number>` (`--new`, `--resume`, and a `--closed` that restarts the pane).
- The files copied are `worker_copy_files` in `[launch]` (a list of paths relative to the root of the clone; the default is the one entry `.env`; an empty list copies nothing).
- A line added to the Organizer's `.env` afterwards arrives the next time a pane is opened or restarted.
- When a Worker restarts its own pane, nothing is copied.
- The source is a regular file in the Organizer's clone. A symlink, a file below a symlinked directory, a path that points outside the clone, and a path with `..` are not copied. A file with no source is left alone.
- If git does not ignore the destination in that clone (`git check-ignore` does not answer that it is ignored), the file would get into a commit, so it is not copied and the reason is printed.
- If the destination differs in contents or mode, it is overwritten from the source. A line added only in the Worker's clone is lost. The mode follows the source.
- The output carries only the file name and whether it was copied, overwritten, left unchanged because it was the same, or not copied (with the reason). No value is printed.
- `--check` prints what it would copy in the same form and writes nothing. The destination in a clone that does not exist yet is judged after the clone is made.
- A Worker can use a copied value. The `permissions.deny` of the hook settings stops an agent from reading `.env` with Read, but the harness process makes this copy. Take an API key that you do not want to give a Worker off the list, or do not keep it in the Organizer's `.env`.

## Right after WSL boots

Right after a WSL distribution boots, `harness start` waits for the boot-time cleanup of `/tmp` (`systemd-tmpfiles-setup.service`) to end, up to a time limit, before it starts. The conditions are in `harness start -h`.

## Session names and Remote Control

- Remote Control of the agents that are started is enabled by the defaults of the start flags.
- A prefix for the Remote Control session name is added for each role. The default prefix is the hostname, so without it the Organizer and the Workers on one machine cannot be told apart by name.
- To turn it off, remove that argument from the values of `[launch]`. `harness start` adds no Remote Control argument.

This prefix applies only to the names on the Remote Control side and not to the names that `ListAgents` lists (the recipients of SendMessage).

- The recipient names are given by the session-title hook (crates/agents-harness/src/hooks/session_title.rs of agents-harness).
- The role is read from `AGENT_ROLE=<role>`, which the layout adds to the command of each pane.
- The form of the name is set by `role_format` of `[session]`. The default is `<working tree name>-<role>-<first 8 digits of session_id>`.

# The tmux layout

- The tmux layout is `.agents/harness/tmuxp.yaml`. It is a file that the harness manages and gets new contents at every upgrade (→ [Distributed files](./layout.md#distributed-files)). Do not edit it.
- The harness repository reads the layout inside the package directly.
- Directory names are not written in the layout. `harness start` passes them through environment variables.
- Only the Organizer window and the dashboard window are written in the layout. `harness start` builds the layout with `tmuxp load -d`, opens as many Workers as `min_workers` with the same processing as `harness workers add`, and then attaches. When run with `-d`, it does not attach.
- If a session with the same name already exists, no Worker is added and it hands over to tmuxp. With `--web`, the `web` window is added if it is missing.

## Your own layout

- A repository that manages its own layout places `.config/tmuxp.yaml`. If this file exists, `harness start` reads only this one and does not read the harness's layout (`--check` prints the path of the layout it reads).
- Adding a window and removing the dashboard are done in this own layout.
- Changes to the harness's layout are not reflected in an own layout, so the repository follows them.
- A copy that an earlier version placed as a seed is deleted by sync if it was not edited. An edited copy is kept. Delete it to switch to the harness's layout.
- The old form that writes Worker panes in an own layout (panes with `start_directory: ${AGENT_REPO_ROOT}2`) still works.
  - `harness start` prepares only the clones with the numbers the layout specifies and opens the written panes as they are. It does not apply `min_workers` and prints a one-line notice.
  - Once the Worker window is removed from the layout, it starts with `min_workers` Workers.
  - A Worker pane written in the layout counts as the Worker of that number when an agent runs in it and its cwd is a clone `<name><number>`. `harness workers` adds and removes from there.

Do not write relative paths in the layout. Measured with tmuxp 1.74.0 (libtmux 0.61.0, tmux 3.4), a relative start_directory of a pane
is resolved from the start_directory of the window, and if the window has none, loading fails. Environment
variables are expanded in any of session, window, and pane, and do not depend on where the command was run (→
[Writing documents / State the measurement conditions of external tools](./documentation.md#state-the-measurement-conditions-of-external-tools)).

## The dashboard window

- The `watch` window runs not an agent but the dashboard (`harness watch`). It shows the agent sessions, quota, CLI versions, status pages and ssh-agent of this machine on one screen.
- Its directory is the directory of the session (the Organizer's clone), and no arguments are written in the layout. The settings of each section of the screen are in `[watch]`.
- It starts no agent, so `AGENT_ROLE` is not attached and no role prompt is passed.
- To do without the dashboard, delete this window from [your own layout](#your-own-layout).
- The clone group (pull and dev servers) is off by default.
- In a clone where an agent is running, a pull is refused even if the settings turn it on.
- In a clone where only an Organizer is running, writing `[watch] pull_allow_roles = ["organizer"]` allows the pull. If there is a session whose role cannot be read, it is refused whatever is written.

## Using the session from a browser

`harness start --web` adds to the session a window `web` that runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the session, so the whole of tmux, including the Codex panes and the dashboard, can be operated from a browser. The conditions are in `harness start -h`.

- Closing the window or ending the session ends ttyd.
- ttyd uses neither credentials nor URL arguments. It listens only on `127.0.0.1`.
- When several repositories use `--web`, change `web_port` in `[launch]` for each repository.
- If another process uses the port, `harness start` prints the reason and stops, and it does nothing to that process.
- If ttyd has to be installed with mise and mise is absent, it prints how to install it and stops.
- Installing ttyd and checking the port happen before tmuxp runs. A stop there leaves no half-built session.
- The route to open it from another device (`tailscale serve`) is a setting of the machine. The steps are in "Operating the tmux session from a browser" in docs/en/dashboard.md of agents-harness.

# Start flags and models

## Flags for each role

- The role prompts are `src/agents_harness/prompts/organizer.md` and `src/agents_harness/prompts/worker.md`. Both are files that the harness manages and are added to the system prompt of each pane at start. They name only settings keys, so there are no values to rewrite for each repository.
- The arguments added when starting a pane are `organizer_flags` and `worker_flags` in `[launch]`. Things that change with the role, such as the model and the depth of thinking, go here and are not written in the layout.
- The defaults are defined in the code (→ [Keys and defaults](./configuration.md#keys-and-defaults)).
- `harness start` replaces `${AGENT_REPO_NAME}` in the values.

## The advisor of the Organizer

- When the Organizer's model is Fable (the `--model` of the flags is `fable` or an id that begins with `claude-fable-`), `harness start` and `harness restart` append `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'` to the end of the Organizer's claude flags, and that pane does not use the advisor. The only advisor a Fable main accepts is Fable, and when `advisorModel` in the user's settings points at Fable, the result is the combination of a Fable main and a Fable advisor.
- Nothing is appended to a Worker's flags.
- Nothing is appended when the flags carry a `--settings` of their own (a second `--settings` replaces the first). Write the same value in the `env` of that one.
- It applies from the next `harness start` and restart.

## Model and effort for each Worker

The model and effort of a claude Worker can be a different pair (profile) for the odd-numbered Workers and the even-numbered Workers. Codex Workers are not covered.

- The keys are `worker_odd_model`, `worker_odd_effort`, `worker_even_model` and `worker_even_effort` in `[launch]`. They are empty by default; if not written, `worker_flags` is used as it is.
- A profile carries a model and an effort only. No other flag can be specified per Worker.
- A written profile replaces the `--model` and `--effort` of `worker_flags` at the next start or restart by these: `harness start`, `harness workers add` and `open`, a restart of a Worker's pane that the Organizer runs (including `--resume`), and the automatic restart of `harness watch`.
- When a Worker restarts its own pane, the profile is not applied.
- The values applied are the ones committed in the Organizer's clone at that moment, not the ones the running process read when it started.
- With uncommitted changes in the settings, a restart that reuses the flags of the argv keeps the argv.

## Changing the model of a running Worker

The Organizer changes the model and effort of a running Worker with `harness workers set`, without restarting the pane. The arguments, the conditions that stop it and the exit codes are in `harness workers -h`.

- The changed values apply to that session only. The user's settings (`~/.claude/settings.json`) are not rewritten.
- Do not type `/model <name>` or `/effort <level>` into the pane. That rewrites the user's settings and changes the default of new sessions.
- When the pane is too small to read the screen, nothing is chosen, the screen is closed, and it prints the size of the pane and exits with 1. The Organizer enlarges the pane with `tmux resize-pane -Z -t <pane>`, runs the same command again, and restores it afterwards with the same `resize-pane`.
- When the screen cannot be confirmed closed, the exit code is 1 (also when `restart --closed` applies the values). Type nothing into that pane until its screen has been looked at and closed.
- The changed values go back to the profile of the settings at the next restart of the pane, `--resume` restart or `--closed`. When `--closed` sends `/clear`, the profile of the settings is applied after `/clear`.
- `harness workers list` shows which profile each Worker runs on, with the pair of the settings next to the values of the last request.
- The measured conditions and the reasons are in docs/decisions/restart.md of agents-harness, "Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ".

# The number of Workers

The Organizer decides the number of Workers with `harness workers` and runs only as many as are needed. `harness workers` handles only the clone and tmux operations; assigning and verifying Issues is done by the Organizer. The arguments and the conditions that stop it are in `harness workers -h`.

- The minimum is `min_workers` in `[launch]` and the maximum is `max_workers`. `add` stops when it would exceed the maximum, and `remove` when it would go below the minimum.
- `add` starts a Worker in the clone of the lowest free number from 2. A clone that does not exist is made from origin. A clone that already exists is neither pulled nor made again.
- A Codex Worker is added with `harness workers add --agent codex`. The Workers opened by `min_workers` are claude. The old form that writes it in the layout ([Codex panes](#codex-panes)) also works.
- The launch line of `add` is built from `worker_flags` of the committed `[launch]` (`codex_worker_flags` for `--agent codex`). The layout file is not read, so an allowed `add` cannot run an arbitrary command through a rewrite of the layout.
- `add` and `remove` stop in these cases (also with `--check`).
  - The side that ran it is not an Organizer. The output says that only an Organizer pane can run `add` and `remove` of `workers`.
  - The pid of the server in `TMUX` differs.
  - The agent of the side that ran it is not inside that pane.
  - The settings differ from HEAD.
- `list` can be run by a side that is not an Organizer.

Workers in cloud sessions:

- A Worker can also run in a cloud session of claude.ai. `[launch] max_cloud_workers` (0 by default) is the most of them; with 0 none is started and the output of `list` does not change. `min_workers` and `max_workers` count the Workers of this machine only, and neither kind counts toward the other.
- Add one with `harness workers add --cloud`. It starts one cloud session (model sonnet) and records it on this machine. The first message is a sentence the harness holds, which tells the session to read the role prompt and wait for an assignment. The name has the form `cloud-1`, apart from the numbers of the clones.
- `add --cloud` needs a claude.ai sign-in, an origin on GitHub and the PR flow (`[tasks] flow`). `--check` checks these, prints what it would do and the first message, and starts nothing.
- When `claude` fails or prints no View address, nothing is recorded, and the output of `claude` is printed.
- Remove one with `harness workers remove --worker cloud-1`. It only removes the record on this machine; the session goes on existing. No command was found that lists, archives or deletes sessions, so a person does that at the printed address in the browser.
- Their tasks are handled with the same `harness tasks` commands as those of the Workers of this machine (→ [Tasks of a Worker in a cloud session](./multi-agent.md#tasks-of-a-worker-in-a-cloud-session)). `remove` stops while the Worker has a task that is not finished. `list` also shows the task.
- `harness start` does not handle cloud Workers. The dashboard shows their names, repositories and assignments in a section apart from the session rows, and has no operation on them. `worker_add` and `worker_remove` of `[phase]` are not run, and neither is `task_accept` for a task of a cloud Worker.

Panes that count as Workers:

- Panes that carry the pane option `@agents-harness-worker`, which `add` and `start` set. A pane whose agent ended and left only a shell counts too.
- Among the panes without the option, panes in which an agent runs and whose cwd is a clone `<name><number>` next to the Organizer's clone.
- A pane with neither the option nor an agent does not count, even when the directory of its shell is a Worker clone.
- All the subcommands of `workers`, `restart --worker <number>`, `stop` and `start` use this way of counting.

`restart --worker <number>` stops in these cases.

- There is not exactly one pane of that number. It lists the pane ids, so specify one with `--pane`.
- The agent of a pane with the option works outside the Worker's clone. It prints where the agent works. Use `--pane` to restart it on purpose.

Placement of the panes:

- A window holds at most 4 Worker panes; from the fifth on, they go to the windows `workers-2` and later.
- After adding or removing, the panes of the window are arranged at equal widths again.

`remove` stops in these cases, so that work is not lost.

- The agent is busy or waiting.
- The state of a claude agent cannot be read.
- The clone has uncommitted changes.
- The clone has commits that are on no remote.

For a pane with no agent, and for a Codex agent whose state cannot be read, only the conditions of the clone apply. There is no `--force`.

- The harness cannot know whether a Worker still holds an Issue, so the Organizer checks.
- A Worker at the moment its Issue is closed has finished its report, is idle, and has the changes of its clone pushed, so it can be removed. Having been restarted is no reason to remove a Worker.
- When the Organizer closes an Issue, it runs `remove` if there is no Issue to hand over and the number is above the minimum, and `restart --worker N --closed` otherwise. It does not run both.
- The clone is not deleted. The working trees and commits of other clones are not rewritten either.

# Stopping the sessions

`harness stop` is the reverse of `harness start`: it ends the agents and then closes the whole tmux session of the repository. The arguments, the conditions that stop it and the steps of ending are in `harness stop -h`.

- It can be run from a terminal and from the Organizer's pane. It cannot be run from a Worker's pane.
- The conditions that stop it are the same judgment as `harness workers remove`. `--force` goes past these conditions. The changes stay in the clone.
- If an agent does not end, nothing is killed and the session is left.
- `/exit` is not used as the input that ends an agent, because it is joined to an unsent input and sent as one message.
- Clones are not deleted.

# Restarting a session

To restart a session (such as after upgrading the harness), the session itself runs `harness restart`. The modes and arguments are in `harness restart -h`.

The arguments of a restart of its own pane:

- Both `--new` and `--resume` reuse the flags in the argv of the running agent and do not read `[launch]` again (except in the two cases below). If they did, an agent could write a flag that removes permission prompts into the settings of its own clone and restart itself without confirmation.
- So a change to `organizer_flags` applies the next time it is started with `harness start`, the next time it is started by hand, and when it is restarted with `--from-config`.
- One case that reads it again is when `--from-config` is given (→ [Restarting with the flags of the settings](#restarting-with-the-flags-of-the-settings)).
- The other is a pane with no flag to reuse (one that the user started by hand without using the line of `harness start`). Only then are the flags built from the per-role flags of `[launch]`, the same as `harness start`, and `${AGENT_REPO_NAME}` is replaced with the name of the Organizer's clone.
  - The settings read are those of the clone that ran the command, and only when that file is the same as HEAD. With uncommitted changes, it stops with the reason even with `--check`, so that flags just written into the settings cannot be used to restart itself at once. When the settings are committed and then it is run, the changed flags stay in the history and go through the Organizer's review.
  - A pane started by hand has no `AGENT_ROLE`, so specify the role with `--role <organizer|worker>`. If both `--role` and `AGENT_ROLE` exist and disagree, it stops.

When a Worker clone whose task is being worked is restarted with a new conversation (`--new` and a `--closed` that restarts the pane, both on its own pane and when the Organizer runs it):

- A first input is passed as the last positional argument of the launch line, so that the new session starts on the work with no input. The sentence about the task that the SessionStart hook puts into the context does not start a turn by itself.
- The input is made from the record of the task. It names the clone and the Issue and has the session read what the assignment (and, after a rejection, the rejection) says with `harness tasks brief`. If it cannot be read, the session reads the Issue of the task.
- No message id, body of a message, condition to start or reason of a rejection is put into the input.
- `--resume` (the conversation continues) and a clone with no task, a reported one or a done one get none.
- Codex gets it in place of the first input that does nothing (docs/decisions/restart.md of agents-harness, "作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す").

When a session with no role runs in a tmux pane in a Worker's clone (or in an Organizer's clone with a Worker clone next to it):

- `hook session-start` shows how to repair it at the start of the session (`[advisory] role_notice` turns it off).
- In an Organizer clone, run `harness restart --role organizer --resume --from-config`.
- In a Worker clone, ask the Organizer to run `harness restart --worker <number> --resume --from-config`.
- Both continue the conversation. Tell the user and get their agreement before running it.
- Codex has no hook settings for SessionStart, so this notice does not reach it.

How the restart is carried out:

- Ending and starting are handed to the tmux server and done 2 seconds later.
- The role prompt is read by the shell that starts the agent again, so it has the new contents distributed by sync.
- Work running in the background (Monitor and background Bash) also stops.

## Restarting after an upgrade

- After a version upgrade, run it in the form `src/agents_harness/bin/bootstrap restart --resume`, because the executable from before the upgrade remains on the session's PATH. The bootstrap starts the version pinned in conf.d.
- When the `harness` run by name differs from the pinned version, it hands a subcommand (except `hook`, `version`, `--version` and `--help`) over to the bootstrap of that clone with the same arguments and writes one line to stderr.
- In the harness repository it hands over unless the running executable is a build under `target/` of that clone.
- When it cannot hand over, it goes on as it is. In a derived repository, `restart` and `workers` print the bootstrap form and stop if the version differs from the pinned one.
- While an old executable without the handover remains on PATH, nothing is handed over. Run it in the form above, or restart the session. T17 of the doctor says in a note that the `harness` on PATH differs from the pinned version.

## Restarting with the flags of the settings

A pane whose argv flags are wrong or missing (a mistake in a line typed by hand, or a shortened value) is repaired by adding `--from-config` to `--resume` or `--new`.

- The flags of the argv are not used; they are built from `[launch]` of the committed settings (`organizer_flags`, `worker_flags`, or the Codex `codex_*_flags`, by role).
- The conversation can be continued. The id of `--resume` is the whole id that the harness read, not the value in the argv.
- It can be used on its own pane and on a Worker pane that the Organizer specifies with `--pane` or `--worker`. A Worker cannot use it on its own pane.
- If the settings file differs from HEAD, it stops even with `--check`.
- `--check` prints the flags that are not used and the line that was built.
- For a pane started by hand, specify the role with `--role <organizer|worker>` (it can be combined with `--resume` and with `--new`).
- The behavior without `--from-config` does not change.

## Panes that cannot be restarted

- When the pane's start command has a line that starts `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`), it stops with the reason. A `respawn-pane` that specifies no command runs the pane's start command again, so a restart would start an agent without `AGENT_ROLE`, and the launch line typed afterwards would remain in that agent's input box.
  - Start the pane again as an interactive shell (`tmux respawn-pane -k -t <pane id> <shell>`) and run the launch line that `--check` prints.
  - A pane with no start command (the layout of `harness start`), a pane with only a shell, and a wrapper that ends in a shell (`env FOO=1 zsh`) can be restarted.
  - The measurement and the reason are in docs/decisions/restart.md of agents-harness, "起動コマンドにエージェントを起動する行を持つペインは再起動しない".
- In a pane without `TMUX_PANE`, it stops with the reason.
- Without `AGENT_ROLE` and without `--role`, it stops. When starting claude by hand, running the launch line that `--check` prints as it is gives the same form as `harness start`.
- `--resume` stops without the conversation id (`CLAUDE_CODE_SESSION_ID`; `CODEX_THREAD_ID` in a Codex pane).
- restart checks the server and the pane that the pane id in `TMUX_PANE` points to. It stops with the reason in these cases (on its own pane, `--pane`, `--worker` and `--closed`, also with `--check`).
  - The server reachable through the socket in `TMUX` is not the tmux server that started this session (the pid in the second field of `TMUX`).
  - tmux does not answer (including a tmux that cannot be reached, as in a Codex sandbox).
  - The agent found (Claude or Codex) is not under the shell of the `TMUX_PANE` pane, or the pane cannot be read.
- `restart --status` and the SessionStart notice also check the server and the pane. The SessionStart notice prints nothing when the check does not pass.
- To fix it, match `TMUX` to the socket of the server that started this session. The harness does not go on by naming a server with `-S` itself. Which server to point to is decided by the Organizer and the user. A Worker follows the instruction in the output and asks the Organizer.
- The check (T16), the SessionStart notice and `harness start` report the same mismatch even before restart is run. In `harness doctor` the item is a pass with a note and does not change the exit code, and `harness start` reports it and goes on.

## Confirming a restart

Responses during the 2 seconds before the restart may not remain in the conversation record. So restart records in that pane that it restarted (nothing is recorded with `--check` or when tmux did not accept the request).

- The record is attached only to that pane and disappears when the pane or the tmux server disappears.
- A session is judged to have been restarted only when the time at which the agent of this pane started matches the time of execution in the record and, with `--resume`, the conversation id equals the previous session id in the record.
- The restarted side confirms it in these two ways.
  - The SessionStart notice. Only when the judgment can be made, it contains one line saying that this session was restarted with harness restart --resume, with the time, the previous session id and the directory.
  - `harness restart --status`. It gives the same judgment at any time (0 if it can be judged, otherwise 1 with the reason). After the notice has dropped out of the conversation through compaction, and in a Codex session, which has no SessionStart notice, this is the only way. It can be run without a confirmation under the permission rule (`restart:*`) of [Subcommands that run without a confirmation](#subcommands-that-run-without-a-confirmation).
- A notify_when_idle subscription is attached to the old process and does not report the start of the new one. Confirm by the start time in ListAgents, both for a Worker that restarted itself and for a Worker that `harness watch` restarted (`[watch] sessions_auto_restart`).

# Restarting a Worker from the Organizer

When a Worker is stopped by the guard (which stops everything except `install` in a clone that cannot start the pinned version) or by the auto mode classifier and cannot run restart itself, the Organizer restarts that pane. Do not have the Worker's session add permissions or settings.

- The Organizer specifies the Worker's pane with `--worker` or `--pane` (how to specify it is in `harness restart -h`). When it specifies its own pane, it restarts itself.
- With `--worker N` the role of the target is worker, and it can be restarted even if the target has no `AGENT_ROLE` (even a pane started by hand). With `--pane <id>` the role is decided by the value of `--role` or the target's `AGENT_ROLE`, and if neither exists, it stops.
- Whether the side that ran it is an Organizer is judged only by the `AGENT_ROLE` of that side. An Organizer started by hand first restarts itself with `--role organizer`, then specifies a Worker.
- `--resume` reuses the flags that the target agent is running with. To a claude Worker, the profile of its number (→ [Model and effort for each Worker](#model-and-effort-for-each-worker)) is applied.
- For a pane with no flag to reuse, the flags are built, also with `--resume`, from the committed `[launch]` in the clone of the side that ran it (the Organizer).
- `--new` and `--closed` build the flags from `worker_flags` (`codex_worker_flags` for Codex) of `[launch]` in the clone of the side that ran it (the Organizer). A change to `worker_flags` applies at the restart after each task is completed.
  - The settings are read only when the file is the same as HEAD. Unreadable settings and values of the wrong type stop it instead of being replaced with the default.
  - The "Flags:" line of `--check` and of the output when it runs shows where the flags came from and the flags that are not used.
  - A Worker pane that the user started by hand with flags that are not in the settings is also switched to the flags of the settings. To keep flags added by hand, restart it with `--resume`, or write those flags in the settings.
- The settings read are those of the Organizer's clone, Workers do not rewrite other clones, and only a pane whose `AGENT_ROLE` is organizer can run it. So this does not become a way to write flags into the settings and restart oneself without confirmation.
- A Codex Worker pane can be targeted too.
- When the conversation id cannot be obtained (for Codex, including when another terminal is running in the same cwd), `--resume` stops and suggests `--new`.
- It stops with the reason in these cases, also with `--check`.
  - The side that ran it is not an Organizer.
  - The socket in that side's `TMUX` leads to a server other than the one that started that side. That side's agent is not inside its pane. tmux does not answer, so the state cannot be checked.
  - The target pane does not exist or is in another tmux session.
  - The target agent cannot be narrowed down to one. The target's role is not worker (including the Organizer's pane) or cannot be decided. The target's `TMUX_PANE` differs from the specified pane.
  - The target's directory is not a clone of the same repository, or has no role prompt.
  - The conversation id cannot be obtained for `--resume`.
  - The flags are built from `[launch]` and the settings have uncommitted changes.
- The side that ran it does not end, so the target pane is restarted without delay (0 seconds).
- The `--status` and the SessionStart notice of the restarted Worker say that it was restarted with harness restart --resume from the organizer's pane (pane id and session id).

# Opening a Worker pane again

After every session has ended, the pane of a Worker with a task in progress is opened again from the Organizer's pane with `harness workers open --worker <number> (--resume [<conversation id>] | --new)`. The arguments and the conditions that stop it are in `harness workers -h`.

- `open` only opens the pane of a clone that already exists. The number, the directory, the launch line and the check of the trust screen are the same processing as `add`.
- Whether to continue the conversation or start a new one is chosen by the one who runs it, with `--resume` or `--new`. There is no default. A conversation whose last action caused the accident is opened with `--new`.
- A Codex Worker takes only `--new`.
- When another repository used the path of the clone before, `--resume` without an id chooses only a conversation that the records
  of this repository name. When there is none, it opens nothing and lists the candidates
  (→ [Records after a clone is moved](./multi-agent.md#records-after-a-clone-is-moved)).

# A Worker after its assignment ends

After closing an Issue, the Organizer runs `harness restart --worker N --closed` for the pane of the Worker that was responsible for it. Sending work back happens before closing, so the conversation is kept until the Issue is closed. When work is sent back, it is better to have the context of the previous work.

- The settings read are those of the clone that ran the command, and only when that file is the same as HEAD. Uncommitted changes, unreadable settings and values of the wrong type are not replaced with the default; it stops even with `--check`.
- It also stops when it specifies its own pane and when the specified pane does not exist (the latter stops even with `none`).
- The flags for restarting the pane are built from `[launch]` of the side that ran it, the same as with `--new`. The pane started again is a Worker's, so the reason for not reading `[launch]` again for one's own pane ([Restarting a session](#restarting-a-session)) does not apply.
- Restarting the pane (`restart` and a Codex pane) changes the Worker's name (which includes the first 8 digits of the conversation id), and work running in the background (Monitor and background Bash) also stops.
- `/clear` does neither, since the same process goes on.
- A Worker at the time of closing has no work in progress. Send the next assignment after confirming the name with ListAgents.

## Clearing the conversation or restarting

What `--closed` does is decided by `worker_on_close` in `[harness]`. The values are `auto` (the default), `clear`, `restart` and `none`; what each does is in `harness restart -h`. It is restart that reads the settings and branches, so the Organizer runs the same command whatever the settings are.

- With `clear`, and with an `auto` that sends `/clear`, the same process goes on and only the conversation id is new.
- When the pane is restarted (`restart`, an `auto` that restarts the pane, and a Codex pane), the conditions that stop it are those of `--new`. When `auto` restarts a claude pane, the five conditions below are also required.
- The earlier key `restart_worker_on_close` is read only when `worker_on_close` is not written (true is `restart`, false is `none`).
- The default is defined in the code (→ [Keys and defaults](./configuration.md#keys-and-defaults)).

The judgment of `auto`:

- It judges a session "behind" only when the version the session was started with is older than the installed version that `<command> --version` returns (the same judgment as the automatic restart of `harness watch`).
- When either cannot be read, when the session is newer than the installed version, and when the order cannot be decided, it does not judge it behind and sends `/clear`.
- `--check` prints the two versions compared and the reason for the choice.

`/clear` is sent to a claude pane, and `auto` restarts the pane, only when all of the following hold.

- The task has ended (after `tasks accept` or `tasks withdraw`).
- The session is idle.
- There is no typed text in the input box.
- No message is pending for that session.
- The pane is not in copy mode, and no key was pressed in the last 10 seconds.

When they do not all hold, it sends nothing, does not restart, prints the reason and exits with 1. Run it again after the condition is fixed. The restart of `auto` has the same conditions so that, with the same value, the time at which it can be run does not change with the versions. The setting `restart` written explicitly does not look at these conditions.

After `/clear` is sent:

- It checks until the conversation id changes (up to 6 seconds).
- `harness sessions`, `harness message` and `harness tasks` read the new conversation in about 1 second.
- A message addressed to the earlier identifier is refused to the sender (it is not left pending).
- A `tmp/claude-<8 digits>-*/` that carries the earlier conversation id is treated as one whose owner has ended.

A Codex pane is restarted the same as with `--new`, with both `auto` and `clear`, without checking the conditions above (its version is not read). A Codex session whose CLI version is behind is also restarted by the automatic restart of `harness watch` (`[watch] sessions_auto_restart`).

## Removing working directories

The working directories (`tmp/claude-<8 characters>-*/`) of a Worker's clone whose task is over are removed with `harness tmp-clean --worker <number>` (`--check` only prints what would be removed).

- The directories removed are those whose 8 characters differ from the first 8 of the id of every conversation running now. After `/clear` the process stays alive and the conversation id changes, so it is judged by the conversation id and not by whether the process is alive.
- Only clones whose task is over (`tasks accept` or `tasks withdraw` is done) are covered. A clone whose task is being worked, was sent back, is reported or has no record is not cleaned, because the directories are used to recover after an abnormal end.
- A directory with a file that git tracks, a name that does not start with `claude-`, a symlink and the Organizer's clone are not deleted.
- When a conversation id or the records of the sessions cannot be read, nothing is deleted. The conditions under which the records count as unreadable are in `harness tmp-owners -h`.
- `[harness] worker_tmp_clean` set to false deletes nothing.
- `--new` and a pane-restarting `--closed` of `restart --worker <number>` run the same processing after the pane has been handed to tmux. A `--closed` that sends `/clear` runs it after the conversation id has changed.
- A directory made by a Codex session is deleted too when its id differs from every running one.
- The reasons and the measured conditions are in docs/decisions/tmp-clean.md of agents-harness, "担当が終わった Worker の作業用のディレクトリは破棄する".

# Upgrading at the start of a session

The PR flow (the default of `[tasks] flow`):

- No clone upgrades automatically at the start of a session. It only reports that a new Release exists and creates no commit.
- The Organizer checks after accepting a task, runs `sync --to <tag>` on a branch, opens a pull request and merges it itself (the steps are in the Organizer's role prompt).
- A Worker clone receives it with the `git pull --ff-only` at the start of its next task. A Worker does not run `sync --to`.
- The reason is in "PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む" (in the PR flow, no automatic upgrade at session start) in docs/decisions/sync.md of agents-harness.

The push flow:

- At the start of a Claude session, the version of the harness is upgraded automatically to the latest Release.
- The hook at the start of the session in each clone (`session-start-tools`) runs `sync --to <latest>` if the files that the harness rewrites have no uncommitted changes, and commits only the changed files (it does not push).
- When `[harness] auto_update` (default true) is false, the pin is not raised, and this is reported.
- The notice of no upgrade says that there is a new Release, why it was not applied, and what to do (`harness sync --to <latest>`
  or a pull).
- The notice of an upgrade shows the old and new versions and the commit. When the seeds are old, it also names `template apply` (the automatic upgrade does not write seeds).
- The session that upgraded is still running the `harness` of the earlier version, so it restarts itself with
  `src/agents_harness/bin/bootstrap restart --resume` as the notice says, and the Organizer confirms the restart of all Workers (→ [Confirming a restart](#confirming-a-restart); the reason for running it in this form is in [Restarting after an upgrade](#restarting-after-an-upgrade)).
- The commit goes through the checks before a commit, so in a repository whose checks take long, the start of the first session after a new Release waits for that long.
- The design is in "最新への自動のバージョンアップ" (automatic upgrade to the latest) in "バージョンアップ" (upgrading) in docs/distribution.md of agents-harness.

When it cannot commit:

- If it cannot commit, the upgrade is put back, including its staging, and the full reason is left in agents-harness-auto-update.log in the git-dir.
- The upgrade from the same pin to the same latest version is not tried automatically at the next session; it is only reported.
  It is tried again when the latest version or the pin is different.
- To upgrade by hand, run `harness sync --to <tag>`, run `template apply` if "next steps" names it, and then commit. If the checks before the commit fail, correct what they report.
- When it cannot be put back (for example, `.git/index.lock` exists), the files are left staged. At the start of the next session, if those files are still uncommitted, it reports it. After removing the cause, run `src/agents_harness/bin/bootstrap sync` and follow its "next steps".

When `harness start` starts all panes at the same time, each clone creates a separate upgrade commit with the same contents. They do not conflict on origin, because none is pushed, but the histories diverge, so `git merge --ff-only` and `git pull --ff-only` fail. In that case rebase onto the default branch. git drops your own commit that duplicates a commit with the same contents already in the default branch (confirmed with git 2.43.0).

# Subcommands that run without a confirmation

The auto mode classifier of Claude Code may stop a session from operating itself through tmux, or stop `install` and `sync --to`.

- The rules that allow the subcommands of agents-harness, including restart, are added by sync to `permissions.allow` of `.claude/settings.json`.
- A rule that a later version no longer distributes stays; sync does not remove it. The exceptions are the rules of the earlier
  names and of the earlier bootstrap path, which sync removes (→
  [Where files are / Files with merged keys](./layout.md#files-with-merged-keys)).
- The list of the allowed subcommands is defined in `src/agents_harness/wiring/claude-settings.json`, which is bundled with the harness.
- The rule for `harness workers` is one for the whole subcommand (`harness workers:*`). The reason is in docs/decisions/restart.md of agents-harness, "Worker の数は設定の最小と最大の範囲で harness workers が足し引きする".
- Subcommands that run commands or code specified by the repository's settings (check and guard-cases) are not in the list, because an agent could write an arbitrary command into the settings and run it without confirmation. Permissions for git operations are not included either.
- The rules are prefix matches on the command string, so run a command as `harness restart --resume`, or in the form that specifies the bootstrap by its path. After a version upgrade, use the latter.
  - Specify the bootstrap by the path relative to the root of the repository (`.agents/harness/bin/bootstrap restart --resume`). A form with an absolute path does not match the rules.
  - The rules of the harness repository are the same list with the path of the bootstrap set to the directory in this repository.
- Rules that were added by hand remain (sync merges them as a union).

# Codex panes

Codex panes can also be started. Of the measurements of Codex below, those that state no other condition were taken with codex-cli 0.157.1 and tmux 3.4 on 2026-09-27.

## Starting Codex

Start only Worker panes.

- The Organizer's role prompt finds the Workers with `ListAgents` and reads their start time there after an upgrade or a restart. Codex does not have `ListAgents`.
- A Codex Worker does not appear in the list of `ListAgents` (the session name hook does not run either), so instructions and reports are sent with `harness message` (→ [Working with multiple agents / Messages with Codex](./multi-agent.md#messages-with-codex)).
- The code does not stop a Codex Organizer, so whoever writes the layout observes the rule. If a layout has a Codex Organizer, `codex_organizer_flags` holds its arguments.

The line to write in the layout is `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <role prompt>)"`.

- `codex update` is run first. Without network access it fails, and since the two are joined with `&&`, codex is expected not to start (not measured).
- `AGENT_ROLE` is placed before the second codex. A prefix assignment of the shell applies to only one command.
- The role prompt is passed with `-c developer_instructions`. It is the settings key that corresponds to `--append-system-prompt` of claude.
- The arguments added for Codex are `codex_organizer_flags` and `codex_worker_flags` in `[launch]`, written separately from the claude flags. The default is empty, and the model and the sandbox follow the user's Codex settings.

The first prompt of Codex:

- A launch line for a new conversation that the harness builds (`harness workers add --agent codex`, `restart --new`, `--closed`, and a new start from the dashboard) passes a first prompt as the last positional argument. Its content is: use no tool, do nothing, and wait for the next instruction.
- Codex makes no rollout until its first turn and is not listed in `harness sessions`, so `harness message send` stops, saying that no live interactive session matches the target.
- Running the first turn makes the rollout, and after the turn the session is listed as idle. Being listed takes the time of the first turn (one model call) plus the time until the user or the Organizer answers the trust screens. If `message send` stops before the session is listed, wait a little and run it again.
- A line that continues a conversation (`resume <conversation id>`) passes no prompt because the rollout exists.
- A Codex pane line written in the layout is not a line that the harness builds, so it passes no prompt.
- The Workers that `harness start` opens for `min_workers` are Claude only.
- The reason is in docs/decisions/restart.md of agents-harness, "新しく始める Codex には最初のプロンプトを渡す".

## The trust screens of Codex

- A Codex hook does not run until the user trusts it for each clone. The trust is written in the user's Codex settings, and the harness does not write it.
- After an upgrade that changes `.agents/hooks.json`, Codex asks to trust again with "Hooks need review". Until it is trusted again, the Codex outbox is not delivered and the notices of held messages do not arrive. Only the notice that a `send` to an idle target types arrives.
- A Codex that starts a new conversation in a clone that is not trusted stops at two screens before the first prompt: the folder trust (`Trust this folder?`) and the hook trust (`Hooks need review`).
- `harness workers add --agent codex` and `open`, and the `restart --worker <number>` that an Organizer runs with `--new` or with a `--closed` that restarts the pane, read the pane's screen for up to 45 seconds after starting, and print which screen it stopped at, with the pane id and the name of the screen. When the first prompt ran, they print that it passed. The exit code does not change.
- The harness does not answer the screens and does not write the trust. For a Worker clone that the harness made, the Organizer answers the screens after it has the user's approval. The procedure is in "Codex trust screens" of the Organizer's role prompt.
- The reason and the measured conditions are in docs/decisions/restart.md of agents-harness, "新しく始める Codex が信頼の画面で止まったことを workers add と restart が出力に出す".

## Restarting Codex

- `harness restart` also works in a Codex pane. The first claude or codex found by following the parents is taken as the agent of that pane.
- The shared daemon also has the name "codex", so it stops if the codex found is not a descendant of this pane's shell.
- The flags are reused from the argv of codex, with the role prompt (`-c developer_instructions=…`), the resume selector and positional arguments removed. The launch line has the same form as in the layout, with `resume <conversation id>` appended when the conversation is continued. The record of the restart is written in the same way.
- It cannot be run from inside the Codex sandbox. Run from inside the sandbox, it stops with the reason. Run it outside the sandbox (ask for approval and run it outside).
- Codex has no SessionStart notice, so confirm whether it was restarted with `restart --status`.
