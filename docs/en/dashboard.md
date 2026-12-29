# dashboard (harness watch)

[日本語](../dashboard.md#dashboardharness-watch)

Below is an example of the `harness watch` screen. The names, plans and values are made up. With many sessions, the screen grows taller by the length of the list.

```text
╭─ harness watch 2.54.1  10:00:00  up 1m ────────────────────────────────────────────────────────────────────────────╮
│ SSH      ssh-agent: 1 key(s) loaded                                                                                │
│ MACHINE  CPU 12% (1.9 of 16 cores)  load 2.1 1.8 1.5  memory 9G / 32G (28%)                                        │
│          disk free 300G / 500G (60%)                                                                               │
│                                                                                                                    │
│ Claude  Pro                                                                                                        │
│   5h        20%  ████▊···················  resets 13:00 (in 3h)         ▁▁▁▁▂▂▃▃▂▂▃▃ 5h                            │
│   7d        40%  █████████▋··············  resets 09:00 (in 2d23h)      ▂▂▂▃▃▃▃▃▄▄▄▄ 7d  1m ago                    │
│ Codex   Plus                                                                                                       │
│   5h        10%  ██▍·····················  resets 12:00 (in 2h)         ▁▁▁▁▁▁▂▂▂▂▂▂ 5h                            │
│   7d         5%  █▎······················  resets 09:00 (in 4d23h)      ▁▁▁▁▁▁▁▁▁▁▁▁ 7d  10s ago                   │
│                                                                                                                    │
│ SESSION  CLONE            AGENT   STATUS  MODEL       CONTEXT  IDLE   CPU    MEM   TASK           VER              │
│   myrepo-organizer-0a1b2c3d                                                                                        │
│          myrepo           claude  idle    opus-5-6         80k     3m     0%  250M  -              2.1.358         │
│            ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁██▁██  8h                                                                            │
│   myrepo2-worker-4e5f6a7b                                                                                          │
│          myrepo2          claude  busy    sonnet-5-6      120k     1m    35%  400M  #N working     2.1.358         │
│            ····················████  8h                                                                            │
│   myrepo3-worker-8c9d0e1f                                                                                          │
│          myrepo3          claude  idle    sonnet-5-6       60k    15m     0%  220M  #N reported    2.1.358         │
│            ················▁▁▁▁██▁▁  8h                                                                            │
│                                                                                                                    │
│    SERVICE  Claude  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│             OpenAI  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│                                                                                                                    │
│ TOOL     claude 2.1.358 · codex 0.180.0                                                                            │
├─ event log ────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ 09:59:00 ◎ harness watch started                                                                                   │
│ 09:59:30 ◆ session started: myrepo2-worker-4e5f6a7b [myrepo2]                                                      │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab select · up/down scroll · (h)elp · (q)uit
```

This tool shows, on one screen, the agent sessions running on this machine (and the machine's resources), quotas, CLI versions, service status and ssh-agent.
`harness watch` puts a screen on top of the same reader that `harness sessions` uses to list sessions.

## How to use it

Run `harness watch` and `harness sessions` inside a repository that has the harness. Use `harness watch` to see the screen, and `harness watch --once --json` or
`harness sessions --json` to read the data from another tool. If you use the tmux layout (`harness start`) as the template provides it, `harness watch` is running in the third
window.

The forms of starting and the list of flags are in [docs/en/commands.md / watch](./commands.md#watch) and [docs/en/commands.md / sessions](./commands.md#sessions)
(the output of `harness watch -h` and `harness sessions -h`). The settings for each part are in `[watch]` of `.config/agent-harness.toml`, and the meanings of the keys are in
[src/agents_harness/locales/en/docs/configuration.md / The settings of the dashboard are written in the [watch] section](../../src/agents_harness/locales/en/docs/configuration.md#the-settings-of-the-dashboard-are-written-in-the-watch-section) and
in the template of the settings that `harness init` places.

## What you see

- Sessions: the live Claude and Codex sessions, with pane, working directory, model, context tokens and state. A session whose process has a `HOME` different from yours (a fake in a test, or an isolated measurement; those whose `HOME` cannot be read and those without `HOME` are listed) is not shown. Under each session is
  an activity bar (one cell is 20 minutes; the right end is "now", and each cell shows by its character whether the session was running, stopped or had no record during that time. When the session is waiting,
  the rightmost cell shows that. A past cell shows waiting if the event record of the watch (see "the structured event record" below) saw the session waiting at least once in that time). The bar is built from the conversation record, so it is filled right after `harness watch` starts and with `--once`. You can change the length of a cell
  with `[watch] session_tick_minutes` (minutes).
  The CPU and MEM columns of the session table are the total CPU and memory used by the agent of the session and all processes under it (shells that run tools, `cargo`, dev servers and so on). 100% of CPU is one core (as in `top`), and it is `-` until the second observation. A session using one core or more (100% or more) or 2 GiB or more is shown in yellow.
  Shared pages of memory are counted more than once, so the total is an upper bound.
  For a Codex session, only the process tree of the terminal is counted. Codex commands run under a daemon for each `CODEX_HOME`, and the daemon is a descendant of the terminal that started it first. While that terminal is alive, its row also includes the work of the other terminals with the same `CODEX_HOME`, and after it ends, that work appears in no row. A CPU of 0% on a Codex row does not necessarily mean that no command is running.
  The TASK column of the session table is the assignment held by the Worker's clone (`harness tasks`), and shows the Issue and its stage, such as `#<Issue> working` or `#<Issue> reported`. When no session has an assignment, the column itself is not shown.
  When a Worker session with an assignment has been missing for 3 minutes without a break, or has stayed idle without reporting for `task_idle_minutes` (30 by default), the watch tells the Organizer of the repository by a message, once for each stage. It does not reassign or restart anything. `[watch] tasks = false` turns off both the column and the message.
- Machine: the line under SSH (`MACHINE`) shows CPU (the share of all cores, and the number of cores it amounts to), load average (1, 5 and 15 minutes), memory (what programs hold; the page cache is not counted) and free disk space (such as `disk free 639G / 1007G (63%)`, the free space, the total and the share).
  It turns yellow when CPU or memory is 90% or more, or free disk space is under 10% of the total. Only one disk is read, the file system that holds the directory of the clone where the watch started. If `TMPDIR` or the state directory is on another file system, it is not shown. When it cannot be read, only the disk part is missing.
  When free disk space falls under 10% of the total, the line turns yellow and, in addition, the watch tells the Organizer of the running repository (the repository of the clone where the watch started) once, with a message from the sender `harness`. The message states only the facts (free space, total, share and the threshold) and deletes nothing. After that it does not tell again until free space returns to the threshold or above. If it returns and falls again, the watch tells again if it is still below when one hour has passed since the previous message (it does not tell within that hour, so there is at most one message an hour). Whether it has told is kept only in the memory of the watch, so a restarted watch tells again if free space is still low, and two watches on the same machine send two messages. The Organizer of another repository on the same disk receives nothing unless a watch is running in that repository. `[watch] disk = false` turns off only the message (with `resources = false` the disk is not read, so there is no message either). `--once` does not send it.
  On WSL2 these are the values of the virtual machine, and the disk is the virtual disk, so the drive on the Windows side can fill up first. The values are read from `/proc`, so on an OS without `/proc` (macOS), nothing is shown, the columns of the sessions included.
  `[watch] resources = false` turns it off. `--once` reads twice, 0.5 seconds apart, to get a difference, so it takes that much longer. `resources` in `--json` holds the raw values.
- quota: the usage windows of Claude and Codex. At the end of each window's row, the recent trend is shown in 12 characters (8 levels from `▁` to `█` for 0 to 100%), followed by its period (`5h`, `7d`). The period is the length that the end of the window name states, and 24 hours for a name that cannot be read. The last character is the current value. A span with no value in the event record (before the record began, while there was no writer, or after a reset until the next reading) is shown as `·`, which is distinct from the `▁` of 0%. When the row with the trend does not fit the width of the terminal, the trend is not shown (no row is added).
  It only reads the event record of the watch (see "the structured event record" below). `[watch] trend = false` stops the trend, the past waiting in the session bars, and the reading of the record. `--once` shows the same, and `--once --json` holds it in `quotas[].windows[].trend` (a span with no value is null).
- CLI versions: the installed versions of `claude` and `codex` and the latest Release on GitHub.
- Service status: the status pages of Claude and OpenAI.
- ssh-agent: whether it holds a key.
- Event log: the record kept under `[watch] log_dir`. At the next start, the recent part is put back on the screen.
- The structured event record: apart from the text shown on the screen, the watch writes changes in session states (including starts and ends), movements of quota windows and marks that the writer is alive, as fields.
  It is placed outside the clone, in `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/events/<year>-<month>.jsonl` (one file a month). Only one watch on the machine writes at a time, and when that watch stops, another takes over.
  Sessions whose process has a different `HOME` (fakes in tests, isolated measurements) are not written. The watch deletes a file when the whole month is older than `[watch] events_keep_days` (90 by default) days, and shows the number and names of the deleted files in the events on the screen. `[watch] events = false` turns it off, and `--once` does not write.
  `harness stats` aggregates this record into tables and an HTML file ([docs/en/commands.md / stats](./commands.md#stats)).
- Requests at set times: the watch delivers the text of a request written in `[[schedule.items]]` of the settings, at the set time, as a message to the Organizer session of the repository ([docs/en/commands.md / schedule](./commands.md#schedule)).
  Only the text is delivered; no command or script is run. The text of a request is committed, so only a definition that the owner of the machine approved by running `harness schedule approve` in a terminal is delivered, and a request whose text or time was changed is not delivered until it is approved again.
  That a request is waiting for approval, and whether one was delivered, not delivered or could not be sent, appears as one line in the events on the screen (the notice that it waits for approval appears once for each change of the definition). No column is added. `harness schedule list` shows the next time and the last delivery time.
  While the Organizer is busy, the holding of messages takes care of it. Of the runs missed while the watch was stopped, only the latest one is delivered, noted as late, if it is within `[schedule] late_hours` (12 by default) hours. `[watch] schedule = false` turns it off, and `--once` does not deliver.
- Groups of clones: the difference from origin (the commits the clone is behind and what will happen if they are taken in), the time of the last take-in, the state of the dev servers you configured, and
  the access panes. The dev servers appear only when you wrote them in the settings or with `--start`, and taking in origin only with `[watch] pull = true`.
  How to write them is in "Groups of clones" below.

## Keys and operations

In a terminal, you can operate the screen as well as read it. Move the cursor with Tab and Shift-Tab, and press the character that the screen shows in parentheses, such as `(r)estart`,
to run that operation at the cursor. Press `:` to type an operation in full. `h` shows the list and `q` quits.
While an operation is running, `q` is refused once.

- Sessions: `restart` (restart in the pane), `stop`.
- Services: `open` (open the status page in a browser).
- CLI: `update` (install the new Release of that CLI).
- ssh: `add` (run `ssh-add`; shown only when the agent holds no key).
- Dev servers: `start`, `stop`, `restart`. `restart` follows the same order as the restart after a take-in (build, pre_start, stop, start).
- Panes such as the event log: `focus` (enlarge to the whole frame, and return with another press).

By default, `harness watch` does not ask at startup whether to add an ssh key. If you choose the asking form in `[watch]`, then when ssh-agent holds no key, it runs `ssh-add` once in the terminal to ask.
It also asks when the agent cannot be reached at startup and is later found to have no key. Outside a terminal and with `--once`, it does not ask whatever the settings. The `add` above works even if you did not choose the asking form.
Ctrl-C while `ssh-add` is asking for a passphrase only cancels adding the key, and the watch continues (the same for the `add` above).

## Automatic restart of sessions that are behind

`harness watch` restarts sessions that run a version older than the installed CLI (`claude`, `codex`). The conversation
continues. This covers the sessions that are left after you upgrade a CLI. The feature is on by default.

A session is a target when all of the following hold.

- It belongs to the repository of that watch (that clone and the neighboring Worker clones).
- It has been idle for 5 minutes or more.

Sessions that are busy or waiting are not targets. The same applies to a session with a background shell, monitor, or
subagent running (state `shell` or `busy`).

The following sessions are not restarted, and the reason is written to the event log. The same reason is written once
for a session.

- It is not in a tmux pane where it can be restarted.
- The input box cannot be read from the screen.
- The input box has unfinished text.
- A message is held for the session.
- The session has no role and has startup flags that a restart would lose.
- The start command of the pane includes a line that starts `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`).

In a pane of the last form, a restart would run the start command again without the environment variables of the role.
`restart` of the dashboard also refuses such a pane and shows the reason.

Once you change it to start the pane with an
interactive shell and then type the start line, the watch restarts it at its next review
(→ [src/agents_harness/locales/en/docs/multi-agent.md / How sessions are started](../../src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started)).

The restart uses the same mechanism as `restart` of the dashboard.

- The conversation id, the pane, and the startup flags stay the same.
- After the restart, the session runs the executable of the installed version. The VER column shows the version of the
  running process for both Claude and Codex.
- The same conversation is not restarted twice for the same installed version.
- A notify_when_idle reservation made in the old process is not delivered.

The installed version is read in the same way as in the CLI versions section. It is read only when `[watch] tools` is
on, at most every 10 minutes and right after the watch updates a CLI. When `tools` is false, nothing is restarted.

To stop the feature, write `sessions_auto_restart = false` in `[watch]` of `.config/agent-harness.toml`.
`harness watch --once` does not restart. A `harness watch` that is already running keeps behaving as the version it
started with until you start it again.

Apart from this feature, the Organizer runs `harness restart --worker <number> --closed` for a Worker whose assignment
has ended. With the default setting (`worker_on_close = "auto"`), it rebuilds the pane when the CLI is behind and sends
`/clear` when it is not. A Codex pane is rebuilt
(→ [src/agents_harness/locales/en/docs/multi-agent.md / Organizer and Worker](../../src/agents_harness/locales/en/docs/multi-agent.md#organizer-and-worker)).

## Groups of clones

This is the part that looks at clones of the repository. It is split into two, with separate switches.

- Taking in origin (pull): off by default. It is on when you write `pull = true` in `[watch]` of `.config/agent-harness.toml`.
- Looking after dev servers: it runs when you write `[[watch.servers]]` or pass `--start`. It depends neither on the value of `pull` nor on whether an agent is working in that
  clone. Seeing the state of the servers, the operations (`start`, `stop`, `restart`), the access panes and starting them at startup are the same in either
  case.

The keys and default values are not copied here. The source of truth for the keys is the config defaults (`watch` of `section_defaults`), and the keys a row of an array table can have are
`ROW_KEYS`. The doctor item T02, which inspects the settings file, also reports misspellings inside a row (such as `restart_pathes`)
in the form `watch.servers[2].restart_pathes`. The decision on how the settings are written is in
[src/agents_harness/locales/en/docs/configuration.md / The settings of the dashboard are written in the [watch] section](../../src/agents_harness/locales/en/docs/configuration.md#the-settings-of-the-dashboard-are-written-in-the-watch-section).

### When to turn pull on, and where

pull merges origin, so it rewrites the working tree of the clone. The place for it is a separate checkout for serving (a clone that neither people nor agents edit).
If it merges automatically into a clone that an agent is editing, the files being edited change.

- In a clone where an agent is working, only the pull is refused. When the list of sessions on this machine has an agent whose working directory is inside this clone,
  the pull is refused and the reason is written once to the event log. It also waits while the list of sessions has not been read yet.
  The servers are looked after in this case too.
- In a clone that has only an Organizer, you can allow the pull by writing `pull_allow_roles = ["organizer"]`. An Organizer does not implement a Worker's work,
  so a merge is unlikely to change files being edited. The pull is allowed only when the role (`AGENT_ROLE`) of every session in the clone
  matches one of the list. When it is not written (empty by default), the pull is refused as above whenever an agent is there.
  - When a session's role cannot be read, the pull is refused whatever the list says. These are a session without `AGENT_ROLE` (a plain session started by hand) and
    a session whose environment cannot be read. This avoids changing, on a guess, files that a session that may be a Worker is editing. The reason for the refusal distinguishes
    a role that is not in the list from a role that cannot be read.
  - Writing `worker` in the list is not prevented. The person who writes it is responsible for merges changing files that a Worker is editing.
  - In an allowed clone, the refusal for uncommitted changes below and `pull_blocked` still apply. A merge can change files that the Organizer is reading with `git show` or in an acceptance check,
    so when the Organizer edits settings or documents, it commits them before a pull arrives.
- Write the branch to watch in `pull_branch`. The pull and the rebuild below run only while the checkout is on this branch. Which branch it is on is checked
  every second while the watch runs, not only at startup. On another branch or a detached HEAD, the pull and the rebuild stop, the reason is written once to the event log, and
  the REPO line of the dashboard disappears. The servers and the other parts continue. When the checkout returns to the watched branch (also when a watch started on another branch comes to
  this branch), they resume.
  - Just before a merge, the branch and HEAD are checked once more. If HEAD has moved since the check, no merge happens this time and it checks again at once.
    A switch between that last check and the start of `git merge` cannot be prevented.
- To change the remote, write `<remote>/<branch>` in `pull_remote` (when it is not written, the branch of the same name on origin).
- When an uncommitted change would be overwritten by an incoming path, the pull is refused and the path is shown.
- While a git operation is in progress in the clone (a merge, cherry-pick, revert or `git am`, a sequence of cherry-picks or reverts, or files with remaining conflicts),
  the pull is refused. When there are incoming commits, the name of the operation is shown once, and the pull resumes when you finish or abort it.
- When a merge fails, only the merge the watch started is undone, and the end of git's output is shown. A merge that someone else left in progress is not touched.
  - A failure after the merge wrote the index (a conflict, a hook refusal, a failed commit signature) is undone with `git merge --abort`.
  - A failure before the index is written (another git holds `index.lock`) clears only the in-progress state of the merge with `git merge --quit`.
  - When, after a failure, the index has changes that the merge would not write, nothing is done and it reports that `MERGE_HEAD` remains. Check with `git status`
    and run `git merge --quit` or `git merge --abort` by hand.
  - When there is no `MERGE_HEAD` but the index has changed (a fast-forward could not update the branch), nothing is undone and this is reported.
    Check with `git status`.
- The sequence is: fetch, make a plan from the incoming paths, merge, install only when dependencies moved, restart the servers the plan names, then
  afterPull. The fetch runs at a fixed interval (set by a flag; see "How to use it" above).
- When HEAD advances by a `git pull` by hand or a commit in that clone, nothing is incoming, so the plan above says nothing. Instead,
  for each server the "commit the build came from" is kept in `<log_dir>/servers/<id>.built`, and at the same interval as the fetch, the restart rules of the server
  (`restart_paths`, `ignore_paths`) are applied to the difference between that commit and the current HEAD (a comparison of trees, so a reset or revert reads the same way).
  A server that matches is rebuilt and restarted while the checkout is on the watched branch and no agent is working in that clone (whether a git operation is in progress is not checked),
  and the event log says which server is rebuilt for which path.
  - The note (`<id>.built`) is written only when the watch built and restarted (the same for a `restart` typed on the dashboard). A change that the rules call unrelated
    leaves the build treated as up to date, and the base moves to HEAD. A server without a note takes HEAD as its base and is not rebuilt.
  - `pull_blocked` is not applied, because what this clone itself committed is not something that was supposed to arrive. So if a path that cron or the like
    commits is not in `ignore_paths`, it is rebuilt each time. Add paths that the build does not need to `ignore_paths`.
  - install and afterPull are not run. A server that is not up is not started. When a build fails, the old server stays, and the same build is not tried until HEAD moves.
    A server run by a process outside the watch (OWNER shows "outside the watch") is `up`, so it is rebuilt and restarted like the others.
    The start of the restart assumes that the repository's own start procedure takes the port from the process outside the watch.
  - When HEAD moved while the watch was stopped, the next watch treats it the same way at its first observation (the notes of detached servers live longer than the watch).
    When the commit the build came from is not in the repository, it is rebuilt.
  - This runs only when `pull = true`, and with `--no-restart` nothing is rebuilt. `--once` and `--dry-run` only say what would be rebuilt and do not write the notes.
- Whether dependencies moved is decided by whether a path written in `pull_dependency_paths` (compared as a whole) arrived. When it is not written, package.json and
  the lockfile. A pull that moved dependencies restarts all servers.
- The package manager is decided from the lockfile. The search order is bun.lock, bun.lockb, pnpm-lock.yaml, yarn.lock, package-lock.json, and
  the first found is used. If there is none, npm. `packageManager` of corepack is not read.
- When install fails, the server is not restarted, because keeping the old server up is better than restarting it in a clone whose dependencies are
  not installed.

### blocked

In `pull_blocked`, list strings of the form `<prefix>=<reason>`. When a path that this checkout writes (a database file, something generated
locally) arrives from origin, it means that somewhere else wrote it, and it is not a change that may be overwritten silently. If any incoming
path is under a prefix, the whole pull stops, and the path and the reason are written to the event log. Nothing is merged, installed or restarted.
An item without `=` or with an empty reason is dropped, with one line saying so.

### afterPull

A command run after a merge brought something in. It is for things the checkout owns that the servers do not handle (a crontab to rewrite, a cache to warm).
In a `[[watch.after_pull]]` row, write `command`, and if needed `label` (the name in the event log), `args` and `run_on`.

- When you write incoming paths in `run_on`, it runs only for a pull that brought a path matching one of them as a whole. Otherwise it runs on every pull.
- The commands run in the order written in the settings, and even when one fails, all the rest run, because the merge is already done and cannot be undone.
- afterPull runs even when install or a server restart fails.

### dev servers

One row of `[[watch.servers]]` is one server. It needs an `id` and is written either with `script` or with the three of `start`, `stop` and `probe`.
The `id` becomes part of the file names `<log_dir>/<id>.txt` and `<log_dir>/servers/<id>.pid`, so it may contain only letters, digits and `.` `_` `-`, and cannot start with `.`.

- A server from an npm script: the name written in `script` is started with `<package manager> run <script>`. The harness starts it as its child, so it
  stops together with `harness watch` (the same when the watch ends by q or Ctrl-C, by SIGINT or SIGTERM, or by the SIGHUP of closing the terminal). You can add these three.
  - `build`: a script run on restart before anything is stopped. If it fails, the running server is not touched and this is reported.
  - `pre_start`: a script run before every start (also the start inside a restart). It runs before stopping, and if it fails the old server stays.
  - `detached`: when true, the server lives longer than `harness watch`. It starts in its own session, sends its output straight to a file and
    leaves its pid in `<log_dir>/servers/<id>.pid`. Closing the dashboard does not bring it down. The next `harness watch` takes over the process after confirming that the pid in that file
    is still the one it started (so that a reused pid does not make it stop someone else's process). When it takes over,
    it does not do the preparation for starting (`pre_start`).
    A server restarted outside the watch (by the repository's own procedure, for example) is not taken over. Even without a pid file, when a process of this user listens on
    the port that the server printed in its log, and the working directory of that process is the root of this repository, the row is `up` and the OWNER column shows
    `pid <number> (outside the watch)`. This is for display only: `stop` stops nothing and says it is outside the watch, and `restart` leaves it to the repository's own start procedure.
    When the log has no address, or on a system other than Linux, it stays `down`.
- A server from commands: for servers that the harness does not start itself, such as systemd or pm2, write argv arrays in `start`, `stop` and `probe`.
  `start` and `stop` are run to completion, and `probe` is a line that exits 0 when the server is up. All three must be non-empty
  arrays. It is not started automatically at startup, because whether it is already running depends on the repository. You cannot write these on a `script` row.
- The order of a restart is build, pre_start, stop, start. build and pre_start, which can fail, finish while the old server is still serving.
- Environment: the servers and the commands the watch starts (build, pre_start, install, afterPull) are started, each time, with the environment that `mise env` resolves in that clone.
  They run with the versions that the current mise settings of the clone (`.config/mise.toml` and so on) decide, not the PATH of the shell that started `harness watch`, so a restart
  after a change of settings runs with the new versions.
  - On a machine without mise on PATH, the environment of the watch is used as it is, with no message.
  - When the clone has no mise settings, the global settings are applied on top. This is the same environment as in an interactive shell with `mise activate` in the same place.
  - When starting them, if a tool has a version different from the environment the watch inherited, one line such as `node 24.22.1 → 26.12.1` appears in the event log. Values of environment variables are not shown.
  - For a version declared in the settings but not installed, the warning of mise appears in the event log, and only that tool starts with the version the watch inherited (install it with `mise install`).
  - When `mise env` does not finish within 10 seconds or fails, the server is started with the environment of the watch, and the reason appears in the event log. The server is not stopped.
  - The environment of a detached server taken over is that of the previous watch that started it, and this is said when it takes over. To restart it with the current settings, use `restart`.
- Write what triggers a restart with one of the following. You cannot write both.
  - `restart_paths`: a list of prefixes. The server restarts only when a path under them arrives (or, when HEAD advanced outside a pull, changed after the build). A whole file name also works.
  - `ignore_paths`: a list of prefixes. The server restarts for everything else. Test-only files (`*.test.ts`, `*.test.tsx`) and `.md` files at the root
    are excluded even when not written.
  - When neither is written, it is the same as an empty `ignore_paths`. An unfamiliar path leans to restarting, so there may be an unnecessary build
    but nothing is missed.
- `--start <script>` and `--build <script>`: a form that runs an npm script as a server without writing settings (the meanings of the flags are in
  [docs/en/commands.md / watch](./commands.md#watch)).
- Access panes: for each server, the end of `<log_dir>/<id>.txt` is followed and shown. Lines of the form `GET /path 200 in 741ms` are picked up,
  and when there is none, the raw end is shown so that startup and error lines are visible. The number of lines is set by a flag (in the same output).
- When a settings item is wrong, only that item is dropped and the reason appears in the event log. The dashboard does not stop.

### Examples

```toml
[watch]
pull = true
pull_blocked = ["data/=written by this checkout"]  # an example of a reason

[[watch.after_pull]]
label = "crontab"
command = "make"
args = ["crontab"]
run_on = ["crontab.txt"]

[[watch.servers]]
id = "web"
script = "start"
build = "build"
detached = true
restart_paths = ["src/", "package.json"]

[[watch.servers]]
id = "worker"
start = ["systemctl", "--user", "start", "worker"]
stop = ["systemctl", "--user", "stop", "worker"]
probe = ["systemctl", "--user", "is-active", "--quiet", "worker"]
```

### Flags for checking

To see what a pull would do without merging or restarting servers, use `--dry-run`, `--no-restart` and `--once`.
How each behaves is in [docs/en/commands.md / watch](./commands.md#watch).

## Operating the tmux session from a browser

Claude panes can be operated from claude.ai/code or a phone through Remote Control, but Codex panes, the dashboard (the `watch` window) and tmux as a whole are operated from a terminal on that machine.
`harness start --web` adds to the repository's tmux session a window `web` that runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the session, so you can operate the whole of tmux from a browser.

```bash
harness start --web          # create the session if there is none, add the ttyd window and attach
harness start --web --check  # only print the window to add, how to install ttyd, the port and the start line
```

- If the session already exists, the `web` window is added when it is missing. Closing the window or ending the session ends ttyd.
- ttyd listens only inside that machine (`127.0.0.1`). The port is `web_port` in `[launch]` of the configuration (7681 by default).
- If you use `--web` in several repositories, give each one its own `web_port`.
- If another process uses the port, the command prints the reason and exits without touching that process.
- **There is no authentication.** Other users of the same machine who open it can operate every pane of the session. Setting up `tailscale serve` as below gives the same access to the devices in your tailnet.
- Input from the browser is accepted, and a WebSocket from another origin is refused.
- A client attached from a browser does not change the window size, so operating from a phone does not change the display on your PC.
- If ttyd is not installed, the harness installs the version it specifies with mise. It does not write a mise configuration file. Without mise, it prints how to install it and exits.

To open it from another device (such as a phone), set up `tailscale serve` once on that machine. The harness does not set it up. Because ttyd listens only on `127.0.0.1`, you publish it to the devices in your tailnet (your Tailscale network) as a TCP forward that terminates TLS.

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # set it up (7681 is the value of web_port)
tailscale serve status                                                      # show the setting
tailscale serve reset                                                       # remove all settings
```

Setting it up needs root: an ordinary user without `sudo` is refused. If you run `sudo tailscale set --operator=$USER` once, you can set it up without `sudo` from then on. With the `--tls-terminated-tcp` form above, ttyd's origin check has been measured to pass (Tailscale 1.104.4, 2026-11-03).

After setting it up, open `https://<tailnet name of this machine>:8443/` in a browser on the other device. `tailscale status` shows the tailnet name. Do not use `tailscale funnel`, because it publishes to the internet outside your tailnet.

## Outbound traffic

What leaves the machine, and its limits. None of these stops the screen, and a failure stays within its own part.

- The fetch of the groups of clones: only when `[watch] pull = true`, at a fixed interval, `git fetch` is run against `pull_remote` (when not written,
  `pull_branch` on origin). It writes only the remote-tracking refs and does not touch the working tree. It is run so that no authentication prompt can appear
  (`GIT_TERMINAL_PROMPT=0`), so with a remote that needs one, only the failure stays in the event log. `--once` runs it once too.
  merge, install and afterPull only start local commands, and the watch opens no connection.
- Claude usage (`api.anthropic.com`): at most once a minute. If another program on the machine wrote a recent cache, it does not ask.
  The cache is `<app name>-cache` under temp. It is used only if it is your own directory, and otherwise the reason is written once to the event log (if your own directory has
  write permission for group or others, it is removed before use).
  `[watch] quota` turns it off.
- Codex usage: it starts `codex app-server` locally and asks it (no network). At most once a minute.
- Status pages: at most once a minute. `[watch] services` turns it off.
- The latest Release on GitHub (`api.github.com`): at most once every 10 minutes. The answer and the wait deadline are kept in one cache for each user (`agents-harness-<uid>/releases`
  under temp), shared with doctor's T15. `[watch] tools` turns it off.
- CLI updates (`claude update`, `codex update`): once per Release, when the installed version is behind. It only starts local commands, and
  the watch opens no connection. `[watch] tools_auto_update` turns it off. `--once` does not install.
- The send that opens a quota window: when it finds a closed 5-hour window, or at each time you specified, it sends one message
  (`claude -p --setting-sources user --model haiku hi`, `codex exec --skip-git-repo-check -m gpt-6-luna hi`). It only opens a window, so both name the cheapest model. It uses one message of the plan, so it is off by default. Only the keys of `[watch]`
  that start with `quota_session` turn it on, and `--once` does not send. For a CLI whose quota can be read and has no 5-hour window
  (some plans have none), nothing is sent, automatically or at set times, because there is nothing to open and a message would only be used up.
  Then the line under the service shows `session: off (no 5h window)`, and the reason appears once in the event log. When the quota cannot be read,
  it does not decide that there is no window: the automatic mode sends nothing, and the set times are sent at the times listed.
  The send runs in `[watch] quota_session_cwd`, or, when not written, `${XDG_CACHE_HOME:-~/.cache}/agents-harness/quota-session/<repository name>`.
  Unless it is your own directory that group and others cannot write to (a symbolic link is not allowed), nothing is started and the reason appears in the event log.
  `claude` is given `--setting-sources user`, so the project settings, hooks and CLAUDE.md of the place of sending and its parents are not read.

Tokens are handled as follows.

- The quota token is read from the credentials the CLI wrote on the machine (for Claude, `~/.claude/.credentials.json`, or the login keychain on macOS when the file is missing or empty), and is sent only to the issuer's endpoint. It is not left in the log, the events
  or a file.
- When asking for a GitHub Release, the token of the environment variable `GITHUB_TOKEN` (or `gh auth token` when it is not set) is put in the header if there is one,
  because the unauthenticated API allows only 60 requests an hour. It is sent only to GitHub's own API and to addresses of this machine, and not when `[watch] github_api` names another host.
- The event record (the source of `harness stats`): nothing is sent outside. It is only written to a local file, and the quota values are those of the readings above, so no extra requests are made.
