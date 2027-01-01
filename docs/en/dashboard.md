# dashboard (harness watch)

[日本語](../dashboard.md#dashboardharness-watch)

The dashboard shows, on one screen, the agent sessions running on this machine, the machine's resources, quotas, CLI versions, service status, and ssh-agent. The command that shows it is `harness watch`.

The dashboard does more than display. While it runs, it does the following on its own. Each link says how to turn it off.

- It sends notices and requests to the Organizer (→ [Notices and requests that watch sends](#notices-and-requests-that-watch-sends)).
- It updates an old `claude` or `codex`, and restarts sessions that run an old version (→ [Automatic restart of sessions that are behind](#automatic-restart-of-sessions-that-are-behind)).
- It sends requests to external APIs (→ [Outbound traffic](#outbound-traffic)).

Below is an example of the screen. The names, plans, and values are made up.

What `harness watch` prints is in English whatever the display language is (`AGENTS_HARNESS_LANG`, the locale variables, and the setting `[language]`): the screen, the list shown by `h`, the questions and results of the operations, the event log and `watch.jsonl`, `--once`, the lines printed without a terminal, and the messages about wrong arguments and settings. Only the description shown by `harness watch -h` is in the display language.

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

# How to use it

Run these inside a repository that has the harness.

- `harness watch`: shows the dashboard and keeps updating it.
- `harness watch --once`: prints the screen once and exits.
- `harness watch --once --json`: prints the data of the screen as JSON.
- `harness sessions`: shows only the list of sessions. With `--json`, it prints JSON.

If you use the tmux layout of `harness start` as the template provides it, `harness watch` is running in the second window.

The list of flags is in [docs/en/commands.md / watch](./commands.md#watch) and [docs/en/commands.md / sessions](./commands.md#sessions).

Write the settings in `[watch]` of `.config/agent-harness.toml`. The keys and their default values are written as comments in the template of the settings that `harness init` places (→ [src/agents_harness/locales/en/docs/configuration.md / The [watch] section](../../src/agents_harness/locales/en/docs/configuration.md#the-watch-section)).

# What you see

From the top, the screen shows ssh-agent, the machine, quotas, sessions, [cloud Workers](#rows-of-cloud-workers), service status, CLI versions, and the event log. When you turn on [clone groups](#clone-groups), a `REPO` line is added at the very top, and the rows of the dev servers below the machine. When the settings file cannot be read, the row that says why comes above all of them.

The screen follows the size of the terminal. What does not fit in the height is left out from the bottom. When the size cannot be read, as when the output is piped, it is treated as 30 rows high and 100 columns wide.

## Session rows

Each Claude and Codex session running on this machine has a row, with its pane, working directory, model, context tokens, state, and so on. A session whose process has a `HOME` different from yours is not shown. These are fake sessions of tests and isolated measurements. Sessions whose `HOME` cannot be read, and sessions without `HOME`, are shown.

Under each session is an activity bar that lays out what the session did in the order of time.

- The right end is now. One character is 20 minutes, which you can change with `[watch] session_tick_minutes` (minutes).
- `█` is time the session was running, `▁` is idle time, and `·` is time with no record.
- `▓` means waiting for input or approval. At the right end, it appears while the session is waiting now. At past positions, it appears if the watch's [event record](#event-records) saw the session waiting at least once in that time.
- The bar is built from the conversation record, so it appears right after `harness watch` starts and with `--once`.

The `CPU` and `MEM` columns are the total used by the agent and all processes under it, including shells, `cargo`, dev servers, and so on.

- 100% of CPU is one core. The first reading shows `-`.
- Shared pages of memory are counted more than once, so the total is an upper bound.
- A session with 100% CPU or more, or 2 GiB of memory or more, is shown in yellow.
- A Codex row counts only the processes under its terminal, because Codex commands run under a daemon for each `CODEX_HOME`. While the terminal that first started the daemon is running, its row also includes the work of the other terminals with the same `CODEX_HOME`. After that terminal ends, that work appears in no row. A CPU of 0% on a Codex row does not necessarily mean that no command is running.

The `TASK` column shows the Issue and the stage of the Worker's assignment (`harness tasks`), such as `#<Issue> working` or `#<Issue> reported`. When no session has an assignment, the column is not shown. `[watch] tasks = false` removes this column, the assignments in the [rows of cloud Workers](#rows-of-cloud-workers), and the [notices](#notices-and-requests-that-watch-sends) about assignments. When the records are no longer those of the clone at that path (a clone was moved, or another repository was cloned at a freed path), no assignment is shown, and neither the notices about assignments nor the requests at set times are sent (→ [docs/en/commands.md / records](./commands.md#records)).

## Rows of cloud Workers

A Worker added with `harness workers add --cloud` has no process on this machine, so it has no session row. Each one recorded on this machine is shown in the `CLOUD` section below the sessions.

```text
CLOUD    REPO    TASK         PR  FOR
cloud-1  myrepo  #N working   -   12m
cloud-2  myrepo  -            -     -
```

- A row shows the name, the repository (the directory name of the Organizer's clone), the Issue and the stage of the assignment, the number of the pull request in the record (`PR`), and how long the assignment has been in this stage (`FOR`). Without an unfinished assignment it shows `-`.
- Whether the session is busy or idle, its model, context, CPU, memory and activity cannot be known from this machine, so they are not shown. The id and the address of the session appear neither on the screen nor in `--once --json`.
- A row cannot be selected. There is no operation to restart it, stop it or move to its session, and it is not covered by the notices about sessions or by the record that `harness stats` reads.
- The cloud Workers of every repository recorded on this machine are shown, not only those of the repository `harness watch` was started in. When the records are no longer those of the clone at that path (a clone was moved or removed, or another repository was cloned at a freed path), they are not shown.
- A Worker that is not shown (one added with a version that did not have this section and never given an assignment) is shown once `harness tasks assign` gives it an assignment. When the records of a moved clone were taken over with a version in which `harness records adopt` did not handle the records of cloud Workers, those are still at the former place: find its name with `harness records list` and adopt it again with `harness records adopt <name>`.
- With `[watch] tasks = false`, only the name and the repository are shown. There is no setting that removes this section alone.
- With no record, the section is not drawn.
- `--once` shows the same. In `--once --json` they are in `cloudWorkers`, and with no record that key is absent. The assignment is in `task` of each entry: null when there is none, and absent with `tasks = false`.

## Machine

The `MACHINE` line shows four things.

- CPU: the share of all cores, and the number of cores in use.
- Load: the load averages over 1, 5, and 15 minutes.
- Memory: what programs are using. The page cache is not included.
- Disk: free space, total, and the share that is free.

The line turns yellow when CPU or memory use is 90% or more, or free disk space is under 10% of the total. When free disk space is low, a [notice](#notices-and-requests-that-watch-sends) is also sent.

- Only the file system that holds the directory of the clone where the watch started is read. If `TMPDIR` or the state directory is on another file system, it is not shown. When it cannot be read, only the disk part is left out.
- On WSL2 these are the values of the virtual machine and the virtual disk, so the drive on the Windows side can fill up first.
- The values are read from `/proc`. On an OS without `/proc` (macOS), neither this line nor the `CPU` and `MEM` columns are shown.
- `[watch] resources = false` turns it off.
- `--once` reads twice, 0.5 seconds apart, to compute a difference, so it takes that much longer. In `--once --json`, `resources` holds the raw values.

## quota, CLI and status

It shows the following.

- Quota: the usage and the reset time of each usage window of Claude and Codex.
- CLI versions: the installed versions of `claude` and `codex`, and the latest Release on GitHub.
- Service status: the status pages of Claude and OpenAI.
- ssh-agent: whether it holds a key.

At the end of each quota row, the recent trend is shown in 12 characters.

- The 8 levels from `▁` to `█` stand for 0 to 100%, and the right end is the current value.
- The period is the length at the end of the window name (`5h`, `7d`). A window whose name does not give it uses 24 hours.
- A span with no value is `·`, which is different from the `▁` of 0%.
- A row that does not fit the width of the terminal is shown without the trend.
- The trend is read from the [event record](#event-records). `[watch] trend = false` removes the trend and the past waiting in the activity bars.
- `--once` shows the same. In `--once --json` it is in `quotas[].windows[].trend`, and a span with no value is null.

## Event records

The watch keeps two kinds of records.

- Event log: what the pane at the bottom of the screen shows. It is saved in `watch.jsonl` under `[watch] log_dir` (`log/` by default), and at the next start up to 200 entries from the last 12 hours are put back on the screen.
- Event record for aggregation: it saves changes in session states (including starts and ends), changes in quota windows, and that the writing watch is alive. `harness stats` aggregates it into tables and HTML (→ [docs/en/commands.md / stats](./commands.md#stats)).

The event record for aggregation is handled as follows.

- It is saved outside the clone, in `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/events/<year>-<month>.jsonl`.
- Only one watch on the machine writes at a time. When that watch ends, another takes over.
- Sessions with a different `HOME` (fake sessions of tests, isolated measurements) are not recorded.
- A file whose whole month is older than `[watch] events_keep_days` (90 by default) days is deleted, and the number and names of the deleted files are shown in the event log.
- `[watch] events = false` turns it off. `--once` does not write.

# Notices and requests that watch sends

`harness watch` sends messages to the Organizer session of a repository about assignments, free disk space, requests at set times, and new writing on GitHub. The notices about assignments, the requests at set times, and the notices about GitHub are not limited to the repository where the watch started: each repository on the machine is covered, and each message goes to its own Organizer. All of them only send a message. They run no command, reassign nothing, restart nothing, and delete no file. `harness watch --once` sends none.

| Kind | When it is sent | How often | Setting that stops it (`[watch]`) |
|---|---|---|---|
| The session of an assignment is missing | The session of a Worker with an assignment has not been found for 3 minutes in a row (not a Worker in a cloud session) | Once for each stage of the assignment | `tasks = false` |
| A Worker with an assignment is idle | Idle for `task_idle_minutes` (30 by default) minutes without reporting | Once for each stage of the assignment | `task_idle_minutes = 0` or `tasks = false` |
| Low free disk space | Free space is under 10% of the total | At most one an hour | `disk = false` |
| Request at a set time | The time written in `[[schedule.items]]` | Once for each time | `schedule = false` |
| New writing on GitHub | A comment on an Issue or pull request, a comment on a line, or a review has been added (read about once a minute) | Once for each one (what one read finds is one message) | `github_comments = false` |

The idle time of a Worker with an assignment is counted from the later of two moments: when it became idle, and when the stage of the assignment began. While the message that carries the assignment is held, this notice is not sent.

The notice about free disk space works as follows.

- It goes to the Organizer of the repository of the clone where the watch started. The Organizer of another repository on the same disk does not receive it unless a watch is running in that repository.
- It states the free space, the total, the share, and the threshold. The sender is `harness`.
- After one notice, no other is sent until free space returns to 10% or more. If it falls again after that, and is still below when one hour has passed since the previous notice, it is sent.
- Whether it was sent is kept only in the memory of the watch. A restarted watch sends it again if free space is still low, and two watches on the same machine send two messages.
- With `[watch] resources = false`, the disk is not read, so there is no notice either.

The notice about writing on GitHub works as follows.

- It covers each repository that has an Organizer session on this machine and an origin on GitHub. Reading needs `gh` with a login.
- A repository whose Organizer clone is pinned to a version before v3.3.0 is not read: the guard of that version records nothing of what agents write. A repository without a pin (the harness repository) is read.
- A notice holds what each one is, the number of the Issue or pull request, the relation of the writer to the repository (`author_association`), and the address. It holds no body, no title and no name of the writer.
- What an agent on this machine wrote with `gh` is not told. The guard records a digest of the body of each `gh` command it lets through, outside the clones, and the watch compares with it. What is written in a browser or by a cloud session is told. A body the guard cannot read (made by a command substitution, or sent by a script) is told.
- The comment with the result of `harness cloud-check` is not told: `harness cloud-check wait` waits for it.
- What is there at the first read is not told. What was added while no watch was running is told at the next start, in one message.
- Notices that are only about people without a relation to the repository are at most 4 an hour. What is beyond goes into the next notice. One notice lists at most 20, and counts the rest.
- Without `gh`, without a login, or when GitHub refuses or cannot be reached, the event log says why once, and the next attempt keeps a distance (at most 15 minutes). The screen goes on.

Requests at set times work as follows (→ [docs/en/commands.md / schedule](./commands.md#schedule)).

- Only the text of the request is sent. While the Organizer is busy, the message is held and arrives later.
- The text of a request is committed to the repository, so only a definition that the owner of the machine approved by running `harness schedule approve` in a terminal is sent. A request whose text or time was changed is not sent until it is approved again.
- That a request is waiting for approval, and that one was sent, not sent, or could not be sent, is shown in the event log. The notice about waiting for approval appears once for each change of the definition.
- A request whose time passed while the watch was not running is sent, noted as late, if it is within `[schedule] late_hours` (12 by default) hours. Only the latest one is sent.
- `harness schedule list` shows the next time and the last time a request was sent.

# Keys and operations

In a terminal, you can run operations from the screen.

- Move the cursor with Tab and Shift-Tab.
- Press the character that the screen shows in parentheses, such as `(r)estart`, to run that operation at the cursor.
- Press `:` to type the name of an operation and run it.
- The up and down keys scroll the log pane. `Esc` clears the selection.
- `h` shows the list, and `q` quits. While an operation is running, the first `q` does not quit, and a second press does.

| Target | Operations |
|---|---|
| Session | `restart` (restart in the same pane and continue the conversation), `stop` |
| Service | `open` (open the status page in a browser) |
| CLI | `update` (install the new Release) |
| ssh-agent | `add` (run `ssh-add`; shown only when the agent holds no key) |
| Dev server | `start`, `stop`, `restart` (build, `pre_start`, stop, and start, in the same order as the restart after a pull) |
| Log pane | `focus` (enlarge to the whole screen; run it again to return) |

By default, `harness watch` does not ask at startup whether to add an ssh key. If you write `[watch] ssh_agent_ask = true`, it runs `ssh-add` once when ssh-agent holds no key. The same applies when the agent cannot be reached at startup and is later found to have no key.

- Outside a terminal and with `--once`, it does not ask.
- Ctrl-C while `ssh-add` is asking for a passphrase cancels only adding the key. The watch continues.
- The `add` operation works whatever this setting is.

# Operating the tmux session from a browser

Claude panes can be operated from claude.ai/code or a phone through Remote Control. Codex panes, the dashboard window, and tmux as a whole are normally operated from a terminal on that machine.

`harness start --web` adds a window `web` to the repository's tmux session. The window runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the session, so you can operate the whole of tmux from a browser.

```bash
harness start --web          # create the session if there is none, add the ttyd window and attach
harness start --web --check  # only print the window to add, how to install ttyd, the port and the start command
```

**There is no authentication.** Other users of the same machine who open the URL can operate every pane of the session. If you set up `tailscale serve` as below, the devices in your tailnet can do the same.

- ttyd listens only inside that machine (`127.0.0.1`).
- The port is `[launch] web_port` of the settings (7681 by default). If you use `--web` in several repositories, give each one its own port.
- If another process uses the port, the command prints the reason and exits. It does not touch that process.
- If the session already exists, the `web` window is added when it is missing.
- Closing the window or ending the session ends ttyd.
- Input from the browser is accepted. A WebSocket from another origin is refused.
- A client attached from a browser does not change the window size, so the display on your PC does not change.
- If ttyd is not installed, the harness installs the version it specifies with mise. It does not change a mise configuration file. Without mise, it prints how to install it and exits.

## Opening it from another device

To open it from a phone or another device, set up `tailscale serve` once on that machine. The harness does not set it up. Because ttyd listens only on `127.0.0.1`, you publish it to the devices in your tailnet (your Tailscale network) as a TCP forward that terminates TLS.

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # set it up (7681 is the value of web_port)
tailscale serve status                                                      # show the setting
tailscale serve reset                                                       # remove all settings
```

- Setting it up needs root: an ordinary user without `sudo` is refused. If you run `sudo tailscale set --operator=$USER` once, you can set it up without `sudo` from then on.
- With the `--tls-terminated-tcp` form above, ttyd's origin check has been measured to pass (Tailscale 1.104.4, 2026-11-03).
- After setting it up, open `https://<tailnet name of this machine>:8443/` in a browser on the other device. `tailscale status` shows the name.
- Do not use `tailscale funnel`, because it publishes to the internet outside your tailnet.

# Automatic restart of sessions that are behind

`harness watch` restarts sessions that run a version older than the installed CLI (`claude`, `codex`). These are the sessions left after a CLI is updated. The conversation continues. The feature is on by default.

The watch also updates the CLIs by default. When an installed CLI is older than the latest Release, it runs `claude update` or `codex update`. Each running watch does this once for each pair of the latest Release and the version before the update. `[watch] tools_auto_update = false` stops this.

## When a session is restarted

A session that meets all of the following is restarted.

- It belongs to the repository where the watch started (that clone and the neighboring Worker clones).
- It has been idle for 5 minutes or more.

Sessions that are busy or waiting are not restarted. Neither is a session with a background shell, monitor, or subagent running (state `shell` or `busy`).

The following sessions are not restarted, and the reason is shown in the event log. The same reason is shown once for a session.

- It is not running in a tmux pane where it can be restarted.
- The input box cannot be read from the screen.
- The input box has unfinished text.
- A message is held for the session.
- The session has no role and has startup flags that a restart would lose.
- The start command of the pane includes a line that starts `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`).

Restarting a pane of the last form would run the start command again without the environment variables of the role. The `restart` operation on the screen also refuses such a pane and shows the reason. Change the pane to start with an interactive shell in which you type the start command, and the watch restarts it at its next check (→ [src/agents_harness/locales/en/docs/sessions.md / Panes that cannot be restarted](../../src/agents_harness/locales/en/docs/sessions.md#panes-that-cannot-be-restarted)).

## What a restart changes

A restart works the same way as the `restart` operation on the screen.

- The conversation ID, the pane, and the startup flags stay the same.
- After the restart, the session runs the installed version. The `VER` column shows the version of the running process for both Claude and Codex.
- The same conversation is not restarted twice for the same installed version.
- A notify_when_idle reservation made in the old process is not delivered.

The installed version is read in the same way as for the CLI versions on the screen, at most every 10 minutes and right after the watch updates a CLI.

## How to stop it

Write `sessions_auto_restart = false` in `[watch]` of `.config/agent-harness.toml`. With `tools = false`, versions are not read, so nothing is restarted either. `harness watch --once` does not restart. A `harness watch` that is already running keeps its behavior until you start it again.

Apart from this feature, the Organizer runs `harness restart --worker <number> --closed` for a Worker whose assignment has ended. With the default setting (`worker_on_close = "auto"`), it starts the pane again when the CLI is old, and sends `/clear` when it is not. A Codex pane is started again (→ [src/agents_harness/locales/en/docs/sessions.md / A Worker after its assignment ends](../../src/agents_harness/locales/en/docs/sessions.md#a-worker-after-its-assignment-ends)).

# Clone groups

For the clone where the watch started, the dashboard shows the difference from origin, the time of the last pull, the state of the dev servers, and the access logs, and, if you set it up, pulls and restarts the servers. There are two features, each turned on separately.

- Pulling origin: off by default. `[watch] pull = true` turns it on.
- Managing dev servers: on when you write `[[watch.servers]]` or pass `--start`. It depends neither on the value of `pull` nor on whether an agent is working in that clone. Showing the state, the operations `start`, `stop`, and `restart`, the access log panes, and starting the servers at startup work the same way.

The keys you can write and their default values are written as comments in the template of the settings (→ [src/agents_harness/locales/en/docs/configuration.md / The [watch] section](../../src/agents_harness/locales/en/docs/configuration.md#the-watch-section)). A misspelling inside a row (such as `restart_pathes`) is reported by T02 of `harness doctor` in the form `watch.servers[2].restart_pathes`.

When a settings item is wrong, only that item is ignored, and the reason is shown in the event log. The dashboard keeps running. The same holds for the entries of `[watch] tool_repos` and `service_pages`.

When the settings file cannot be read or is not valid TOML, everything runs on the defaults. The dashboard says so in the event log and in a row at the top of the screen, which stays until the watch ends. The file is read once, at the start, so start `harness watch` again after correcting it. `--once` writes this reason on standard error before it runs and does not repeat it on the screen.

## When to turn pull on, and where to set it

A pull merges origin, so it rewrites the working tree of the clone. Turn it on in a clone used only for serving, which neither people nor agents edit. Merging automatically into a clone being edited changes the files being edited.

It does not pull in the following cases. The reason is shown in the event log.

- An agent session is working in this clone. The servers are managed in this case too.
- The list of sessions has not been read yet. It waits until it has been.
- The checkout is on a branch other than `pull_branch` (`main` by default), or on a detached HEAD.
- The incoming changes would overwrite uncommitted changes. The paths that would be overwritten are shown.
- A git operation is in progress in the clone (a merge, cherry-pick, revert, `git am`, a cherry-pick or revert of several commits, or files with remaining conflicts). When there are incoming commits, the name of the operation is shown once, and the pull resumes when you finish or abort it.
- An incoming path matches [`pull_blocked`](#blocked).

In a clone that has only an Organizer, you can allow the pull by writing `pull_allow_roles = ["organizer"]`. An Organizer does not implement a Worker's work, so a change to files being edited is unlikely.

- It pulls only when the role (`AGENT_ROLE`) of every session in the clone matches one of the roles you wrote. The reason for not pulling tells apart a session whose role is not listed from a session whose role cannot be read.
- If there is a session whose role cannot be read (no `AGENT_ROLE`, such as a session started by hand), it does not pull, whatever you wrote.
- You can also write `worker`, but then the person who wrote it is responsible for merges changing files that a Worker is editing.
- The conditions on uncommitted changes and `pull_blocked` still apply. A merge can change files that the Organizer is reading, so when the Organizer edits settings or documents, commit them before a pull.

The branch and the remote are decided as follows.

- The watch pulls, and does the rebuild below, only while the checkout is on `pull_branch`. The branch is checked every second while the watch runs. When it moves to another branch, both stop, and the `REPO` line disappears from the screen. The servers and the other parts continue. They resume when the checkout returns to `pull_branch`. A watch that was started on another branch also begins when the checkout switches to `pull_branch`.
- Just before a merge, the branch and HEAD are checked again. If HEAD has moved, no merge happens this time, and it checks again at once. A switch of branch between this check and the start of `git merge` cannot be prevented.
- To change the remote branch, write `<remote>/<branch>` in `pull_remote`. If you do not write it, it is the branch of origin with the same name as `pull_branch`.

## When a merge fails

The watch undoes only a merge it started itself, and shows the end of git's output. It does not touch a merge that someone else left in progress.

| Situation | What the watch does | What you do |
|---|---|---|
| A failure after the index was written (a conflict, a hook refusal, a failed commit signature) | Undoes it with `git merge --abort` | Read the output and fix the cause |
| A failure before the index is written (another git holds `index.lock`) | Clears only the in-progress state of the merge with `git merge --quit` | Read the output and fix the cause |
| After the failure, the index has changes that the merge did not write | Does nothing, and shows that `MERGE_HEAD` remains | Check `git status`, and run `git merge --quit` or `git merge --abort` |
| There is no `MERGE_HEAD` but the index has changed (a fast-forward could not update the branch) | Undoes nothing, and shows this | Check `git status` |

## The sequence of a pull

A pull goes in the following order. The fetch interval is 60 seconds, and `--interval <seconds>` changes it.

1. Fetch.
2. Decide what to do from the incoming paths.
3. Merge.
4. Install, only when dependencies changed.
5. Restart the servers concerned.
6. Run [afterPull](#afterpull).

- Whether dependencies changed is decided by whether a path written in `pull_dependency_paths` (compared as a whole path) arrived. If you do not write it, the paths are `package.json` and the lockfile. A pull that changed dependencies restarts all servers.
- The package manager is decided from the lockfile. It looks for bun.lock, bun.lockb, pnpm-lock.yaml, yarn.lock, and package-lock.json in this order, and uses the first one found. If there is none, it is npm. `packageManager` in `package.json` is not read.
- If install fails, the servers are not restarted, because keeping the old server running is better than restarting in a clone whose dependencies are incomplete.

## When HEAD advances outside a pull

When HEAD advances by a `git pull` by hand or a commit in that clone, nothing is incoming, so the sequence above does nothing. Instead, the watch saves the commit each server was built from in `<log_dir>/servers/<id>.built`. At the same interval as the fetch, it applies the restart rules of the server (`restart_paths`, `ignore_paths`) to the difference between that commit and the current HEAD. A server that matches is rebuilt and restarted, and the event log says which server is rebuilt for which path. The contents of the commits are compared, so a HEAD moved by a reset or revert is judged the same way.

It restarts when all of the following hold.

- `pull = true`, and `--no-restart` is not given.
- The checkout is on `pull_branch`.
- No agent is working in that clone. Whether a git operation is in progress is not checked.
- The server is `up`. A stopped server is not started.

Note the following.

- `pull_blocked` is not applied. If a path that cron or the like commits is not in `ignore_paths`, the server is rebuilt after every commit. Add paths that the build does not need to `ignore_paths`.
- Install and afterPull are not run.
- When a build fails, the old server stays, and the same build is not tried again until HEAD moves.
- A server run by a process outside the watch (the `OWNER` column says "outside the watch") is also rebuilt and restarted. The repository's start procedure then has to take over the port from that process.
- `<id>.built` is written when the watch builds and restarts, including by the `restart` operation on the screen. For a change that matches no rule, the build commit moves to HEAD. A server without the file takes HEAD as its build commit.
- If HEAD advanced while the watch was not running, the next watch handles it the same way at its first check. If the build commit is not in the repository, the server is rebuilt.
- `--once` and `--dry-run` only show what would be rebuilt, and write nothing.

## blocked

In `pull_blocked`, list strings of the form `<prefix>=<reason>`. A path that this checkout writes (a database file, something generated locally) arriving from origin means that somewhere else wrote it, so it is not overwritten automatically.

- If any incoming path is under a prefix, the whole pull stops, and the path and the reason are shown in the event log. Nothing is merged, installed, or restarted.
- An item without `=`, or with an empty reason, is ignored, and one line says so.

## afterPull

A command run after a merge brought something in. Use it for what the servers do not handle, such as rewriting a crontab or preparing a cache. In a `[[watch.after_pull]]` row, write `command`, and if needed `label` (the name in the event log), `args`, and `run_on`.

- If you write incoming paths in `run_on`, it runs only for a pull that brought a path matching one of them as a whole. Otherwise it runs on every pull.
- The commands run in the order written in the settings. The merge is already done and cannot be undone, so when one fails, the rest still run.
- They also run when install or a server restart fails.

## dev servers

One row of `[[watch.servers]]` is one server. It needs an `id`, and either `script`, or all three of `start`, `stop`, and `probe`. The `id` becomes part of file names (`<log_dir>/<id>.txt` and `<log_dir>/servers/<id>.pid`), so use only letters, digits, and `.` `_` `-`, and do not start it with `.`.

A `script` server is started with `<package manager> run <script>`. It is a child process of the watch, so it stops when the watch ends. This is the same for `q`, Ctrl-C, SIGINT, SIGTERM, and the SIGHUP of closing the terminal. You can add the following three.

- `build`: a script run on restart before anything is stopped. If it fails, the running server is not changed, and the failure is shown.
- `pre_start`: a script run at every start (also inside a restart). It runs before stopping, and if it fails the old server stays.
- `detached`: when `true`, the server keeps running after the watch ends. It writes its output straight to a file and saves its pid in `<log_dir>/servers/<id>.pid`. The next watch takes it over after confirming that the pid is still the process it started, so that a reused pid does not make it stop another process. When taking over, it does not run `pre_start`, and it says that the server's environment is that of the earlier watch.

A `detached` server that was started again outside the watch is not taken over. However, if a process of this user listens on the port that the server printed in its log, and its working directory is the root of the repository, the state is `up`, and the `OWNER` column shows `pid <number> (outside the watch)`. `stop` only shows that it is outside the watch, and `restart` leaves it to the repository's start procedure. When the log has no address, or on a system other than Linux, it is shown as `down`.

A server with `start`, `stop`, and `probe` is for servers that the harness does not start, such as with systemd or pm2. Write an array of arguments for each. `start` and `stop` are waited for until they finish, and `probe` is a command that returns exit code 0 while the server is running. All three are needed, and they cannot be written on a `script` row. Whether it is already running differs between repositories, so the watch does not start it at startup.

A restart goes in the order build, `pre_start`, stop, start. The steps that can fail finish while the old server is still running.

### Which changes restart a server

Write one of the following. You cannot write both.

- `restart_paths`: a list of path prefixes. The server restarts only when a path under them arrives (or, when HEAD advanced outside a pull, changed after the build). You can also write a whole file name.
- `ignore_paths`: a list of path prefixes. The server restarts for any other change. Test-only files (`*.test.ts`, `*.test.tsx`) and `.md` files at the root are excluded even when you do not write them.

If you write neither, it is the same as an empty `ignore_paths`. An unfamiliar path also restarts the server, so there may be an unnecessary build, but no restart is missed.

### The environment of the commands

The servers and the commands the watch runs (`build`, `pre_start`, install, afterPull) are run, every time, in the environment that `mise env` decides in that clone. It is not the `PATH` of the shell that started `harness watch`, so a restart after you change the clone's mise settings runs with the new versions.

- If mise is not on `PATH`, they run in the environment of the watch.
- If the clone has no mise settings, the global settings apply. This is the same environment as an interactive shell with `mise activate` in the same directory.
- A tool whose version differs from the environment the watch inherited is shown in the event log, in the form `node 24.22.1 → 26.12.1`. Values of environment variables are not shown.
- For a version that is in the settings but not installed, the warning of mise is shown, and only that tool runs with the version the watch inherited. Install it with `mise install`.
- If `mise env` fails or does not finish within 10 seconds, they run in the environment of the watch, and the reason is shown.
- The environment of a `detached` server that was taken over is that of the earlier watch that started it. Run `restart` to start it again with the current settings.

### Starting a server without settings

`--start <script>` starts an npm script as a server, and `--build <script>` names the script to run before restarting it (→ [docs/en/commands.md / watch](./commands.md#watch)).

### Access logs

The pane of each server shows the end of `<log_dir>/<id>.txt`. It shows lines of the form `GET /path 200 in 741ms`, and when there is none, it shows the end as it is so that startup and error lines are visible. The number of rows follows the height of the terminal. `--access <rows>` sets it, and 0 hides the panes.

## Examples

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

## Flags for checking

Use the following flags to see the result of a pull, or to leave out part of the work (→ [docs/en/commands.md / watch](./commands.md#watch)).

- `--dry-run` and `--once`: show what would happen without merging.
- `--no-restart`: still merges. It does not run the install, the server restarts, afterPull, or the rebuild that follow.

# Outbound traffic

The traffic sent out of the machine, and the limit on how often. A failure does not stop the screen and affects only that item.

| Traffic | When it is sent | Setting that stops it (`[watch]`) |
|---|---|---|
| `git fetch` of the clone | Only with `pull = true`, at the `--interval` (60 seconds by default) | `pull = false` (default) |
| Claude usage (`api.anthropic.com`) | At most once a minute | `quota = false` |
| Codex usage (the local `codex app-server`) | At most once a minute | `quota = false` |
| Status pages | At most once a minute | `services = false` |
| The latest Release on GitHub (`api.github.com`) | At most once every 10 minutes | `tools = false` |
| Comments and reviews of Issues and pull requests on GitHub (`gh api`, the host of origin) | At most once a minute for each repository with an Organizer | `github_comments = false` |
| CLI updates (`claude update`, `codex update`) | By each running watch, once for each pair of a Release and the version before the update | `tools_auto_update = false` |
| The send that opens a quota window | See below | Off by default |

- Even with `quota = false`, the quota is read if the send that opens a window is on, because the decision needs it.
- `git fetch` runs against `pull_remote` (when not written, `pull_branch` on origin) and updates only the remote-tracking refs. It does not change the working tree. It runs so that it cannot ask for authentication input (`GIT_TERMINAL_PROMPT=0`), so with a remote that needs input, the failure appears in the event log. `--once` runs it once too. Merge, install, and afterPull only run local commands, and the watch opens no connection.
- For Claude usage, no request is sent if there is a cache that the watch or another program on the machine wrote within the last 30 minutes. The cache is `<app name>-cache` in the temporary directory. It is not used unless it is your own directory, and the reason is shown once in the event log. If your own directory has write permission for group or other users, that permission is removed before use.
- Codex usage is obtained by starting `codex app-server` locally. The watch does not connect to the network.
- The result of getting the GitHub Release and the wait time are saved in one cache for each user (`agents-harness-<uid>/releases` in the temporary directory), shared with T15 of `harness doctor`.
- A CLI update only runs a local command, and the watch opens no connection. `--once` does not update.
- `gh` reads the comments and reviews with its own login. The lists are conditional requests (`If-None-Match`), so an unchanged list does not use the rate limit of GitHub. The reviews of a changed pull request are read each time. Where GitHub sends `X-Poll-Interval`, it is not read more often than that. `--once` does not read.

## The send that opens a quota window

When it finds a closed 5-hour window, or at each time you specified, it sends one message with whichever of the following two commands belongs to the CLI. The only purpose is to open the window, so the cheapest model is named.

- `claude -p --setting-sources user --model haiku hi`
- `codex exec --skip-git-repo-check -m gpt-6-luna hi`

The conditions of the send are as follows.

- It uses one message of your plan, so it is off by default.
- It is turned on by the keys of `[watch]` that start with `quota_session`, or, when you wrote none of them, by `--quota-session` and `--quota-session-at`.
- `--once` does not send.
- When what you specified for the send cannot be read, such as a mistyped time, `harness watch` shows the reason and does not start.
- For a CLI whose quota can be read and has no 5-hour window, nothing is sent by any method, because there is no window to open. Some plans have no 5-hour window. The line under the service says `session: off (no 5h window)`, and the reason is shown once in the event log.
- When the quota cannot be read, it does not conclude that there is no window. The automatic mode sends nothing, and the specified times are sent at those times.
- When the window is open at a specified time, nothing is sent. A time that has already passed when `harness watch` starts is not sent.
- The automatic mode sends again 10 minutes after a send fails. For a CLI that failed 3 times in a row, it sends nothing until it reads that a window is open. A send at a specified time is not repeated when it fails.
- The send runs in `[watch] quota_session_cwd`, or, when not written, `${XDG_CACHE_HOME:-~/.cache}/agents-harness/quota-session/<repository name>`. Unless it is your own directory that group and other users cannot write to (a symbolic link is not allowed), nothing is started, and the reason is shown in the event log.
- `claude` is given `--setting-sources user`, so it does not read the project settings, hooks, or `CLAUDE.md` of that directory and its parents.

## Handling of tokens

- The quota token is read from the credentials the CLI saved on the machine, and is sent only to the issuer's API. For Claude it is `~/.claude/.credentials.json`, or the file of the same name in the directory of `CLAUDE_CONFIG_DIR` when that is set. On macOS, when this file is missing or empty, it is the login keychain. The token is not left in the log, the events, or a file.
- When getting a GitHub Release, the token of the environment variable `GITHUB_TOKEN`, or `gh auth token` when it is not set, is put in the header if there is one, because the unauthenticated API allows 60 requests an hour. It is sent only to GitHub's API and to addresses of this machine. It is not sent when `[watch] github_api` names another host.
- The event record for aggregation is only written to a local file, and nothing is sent out. The quota values are those obtained above, so there are no extra requests.
