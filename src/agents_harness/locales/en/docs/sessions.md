# Starting and managing sessions

The commands in this document are written in the form `harness <subcommand>`. In the harness repository, read them
as the form that calls the bootstrap by its path (the third example in
[Locations of bundled items / Agent tools are confined to .agents/](./layout.md#agent-tools-are-confined-to-agents)).

# Starting the sessions

Running `harness start` at the root of the Organizer's clone opens 2 windows with the template's layout. The first is the Organizer and the
second is the dashboard. The Worker panes are not written in the layout. After building the layout, the launcher opens as many Worker panes as
`min_workers` in `[launch]` (2 in the template), in the third and later windows. Adding and removing after the start is done with `harness workers` (below).

- The arguments, and the form that checks the preparation and the start without writing anything, are in
  `harness start -h`. Clones are created only after the arguments are parsed, so just passing a flag does not add
  clones. A clone that does not exist yet is judged by whether the HEAD of origin holds the role prompt (the checking form does the same).

## Preparing the clones

- The launcher derives the names from the place where it was run. That clone is the Organizer, and the numbered
  siblings under the same parent (`<name>2` …) are the Worker clones. Missing ones are prepared from origin before
  starting. Existing ones are not touched.
- Right after `harness init`, the files it placed are staged and neither committed nor pushed. A Worker clone is made from origin, so as it is
  it has neither the role prompt nor the guard wiring. The launcher copies the harness files that are not in HEAD in the Organizer's clone (the delivered
  list, the seeds named in the seed record, and the files for the pin and the settings) to the same paths in the Worker clones this run made (a symlink
  stays a symlink), and writes those paths to the clone's `.git/info/exclude`.  Clones that already exist are not given anything. The launcher commits and pushes nothing.
- When any harness file differs from HEAD, the launcher prints a warning about the uncommitted files every time, before it starts tmux (`--check` does the same).
  Until you commit and push, origin and the clones that already exist do not have the files.

## When start stops

- If an existing clone is outdated (at a commit without `.agents/harness/prompts/worker.md`), `$(cat …)` in the layout
  becomes empty, and that pane becomes a Worker without a role prompt. When the launcher finds this, it stops
  without starting tmux. The fix is `git pull --ff-only` in that clone (the launcher does not write to the working
  trees of other clones). If origin does not have the role prompts yet, push from the Organizer's clone first.
- Before anything is created, the launcher checks that tmux and tmuxp are on PATH, and if not it prints how to
  install them and stops (the checking form does not look).
- In a repository where `harness init` has not been run (no layout, no version pin, and no directory of delivered files), the launcher does not
  start from the bundled layout. Typed on a terminal,
  it asks whether to run `harness init`, and a yes runs it and goes on. Without a terminal, on a no, and with `--check`, it says what to type
  (`harness init`) and stops. When the repository has been initialized and only lacks the layout, it says `harness sync` and stops.
- When a `.gitignore` ignores the harness's wiring (`.claude/settings.json`, the links of the hosts, and so on), that file is neither committed nor given to the other clones, and a Worker clone
  runs without the hook of the guard and without the permission rules (`git status` does not list an ignored file either, so it is not in the copy above). Before writing anything, init shows which line
  ignores which file and the lines that fix it, and stops (on a terminal it asks whether to rewrite and add them, and fixes them on a yes). The launcher also makes no Worker clone and does not start
  tmux while the wiring is ignored (`--check` too). A line that excludes a directory (`.claude/`) is not helped by an exception line, so it is rewritten to `.claude/*` first and the exception lines
  follow. Even when init ends with exit code 1, the launcher goes on and starts if what the launch needs (the layout, the role prompts and the wiring) is in place. An existing Worker clone without the
  wiring stops the launch in the same way as one without the role prompt.
- When the pinned version of an existing Worker clone is older than v2.39.0, `harness start` (before it starts tmux), `harness workers add` and
  `harness restart --worker <number> --new` stop without opening a pane for that clone (`--check` too; `--resume` is not stopped).
  Fix it by typing `git pull --ff-only` in that clone and then typing the command again. The one who types it is the session of that clone or a person; the Organizer that typed the command does not advance another clone (it has a running Worker in that clone type it).
- A Claude started in a newly prepared clone stops at the folder trust confirmation (heading `Trust this folder?`; `Quick safety check` in
  older versions of Claude Code) before its first input prompt. `harness workers add` (Claude) and `--new` and `--closed` of `restart --worker <number>` that an Organizer runs read the pane's
  screen for up to 45 seconds after starting, and print, with the pane id, that it stopped at this confirmation (when the banner
  `Claude Code v…` appears, they print that it passed; the exit code does not change). The harness does not answer the screen and does
  not write the trust (Claude Code itself records it). For a Worker clone that the harness made, the Organizer answers the screen after it has the user's
  approval . The procedure is "Claude folder trust confirmation" in the Organizer's role prompt. The reason and the
  measured conditions are in docs/decisions/restart.md of agents-harness, "新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す".

## Files copied to Worker clones

- When a Worker's pane is opened or restarted (`harness start`, `harness workers add`, and the `--new`, `--closed` and `--resume` of the `harness restart --worker <number>`
  an Organizer runs), the Organizer's untracked settings files (such as `.env`) are copied to the same paths in the Worker's clone. Git does not track them, so neither a pull nor creating a clone delivers them to a Worker. The files are listed in
  `worker_copy_files` in `[launch]` (paths relative to the root of the clone; the default is the one entry `.env`; an empty list copies nothing). A line added
  to the Organizer's `.env` afterwards arrives the next time a pane is opened or restarted.
  - The source is a regular file in the Organizer's clone. A symlink, a file below a symlinked directory, a path that points outside the clone, and a path with `..` are not copied. A file with no source is left alone.
  - The destination is the same path in the Worker's clone. If git does not ignore it in that clone (`git check-ignore` does not answer that it is ignored), it would get into a commit, so it is not copied and the reason is printed.
    If the destination has other contents or another mode, it is overwritten from the source (a line added only in the Worker's clone is lost). The mode follows the source.
  - The output carries only the file name and whether it was copied, overwritten, left alone because it was the same, or not copied (with the reason); never a value. `--check` prints what it would copy in the same form and writes nothing.
    The destination in a clone that does not exist yet is judged after the clone is prepared.
  - A Worker restarting its own pane does not copy (it cannot decide the Organizer's clone from its own name). The files arrive with an Organizer's restart and at launch.
  - A copied value can be used by the Worker. The `permissions.deny` of the wiring stops an agent from reading `.env` with Read, but the harness process does this copy.
    Take a key you do not want to give a Worker off the list, or do not keep it in the Organizer's `.env`.

## Right after WSL boots

- Right after a WSL distribution boots, while the boot-time cleanup of `/tmp` (`systemd-tmpfiles-setup.service`) is running, the launcher waits
  for it to end before starting (it says on the terminal that it is waiting, and after a time limit it gives up and goes on with the launch).
  `--check` does not wait, and prints one line when a launch would. Outside WSL, when it is not right after boot, and when the state cannot be read, nothing changes.

## Session names and Remote Control

By default, Remote Control is enabled for the agents that are started. A prefix for the Remote Control session name is also added for each role.
The default prefix is the hostname, so without it, the Organizer and the Workers on one machine could not be told
apart by name. To turn it off, remove that argument from the values of `[launch]`. The form of the values is in
the settings, and the launcher adds nothing.

This prefix applies only to the names on the Remote Control side and not to the names that `ListAgents` lists (the
recipients of SendMessage). The recipient names are given by the session-title hook
(crates/agents-harness/src/hooks/session_title.rs of agents-harness), and the role is read from
`AGENT_ROLE=<role>`, which the layout adds to the command of each pane (`role_format` of
`[session]`; by default `<working tree name>-<role>-<first 8 digits of session_id>`).

# The tmux layout

- The tmux layout is `.agents/harness/tmuxp.yaml`. It belongs to the harness and becomes the new contents at every upgrade
  (→ [What the harness owns and what the derived repository owns](./layout.md#what-the-harness-owns-and-what-the-derived-repository-owns)).
  Do not edit it. The harness repository reads the layout inside the package directly. Directory names are not written there; the launcher passes
  them through environment variables. It writes only the Organizer window and the dashboard window; the launcher builds the layout with
  `tmuxp load -d`, opens as many Workers as `min_workers` with the same part as `harness workers add`, and then attaches (when typed with `-d`,
  it does not attach). If a session with the same name already exists, it adds nothing and hands over to tmuxp as before.

## Your own layout

- A repository that wants its own layout places `.config/tmuxp.yaml`. If it exists, the launcher reads only that one and does not read the
  harness's layout (`--check` prints the path of the layout it reads). Adding a window or removing the dashboard is done in this own layout.
  Changes to the harness's layout do not reach an own layout, so the repository follows them. A copy that an earlier version placed as a seed
  is deleted by sync if it was not edited (an edited copy is kept; delete it to switch to the harness's layout).
- The old form that writes Worker panes in an own layout (panes with `start_directory: ${AGENT_REPO_ROOT}2`) still works. Then the launcher prepares only the clones with the numbers the layout names, opens the written panes as
  they are, does not apply `min_workers`, and prints a one-line notice. Once the Worker window is removed from the layout, it starts
  with `min_workers` Workers. A Worker pane written in the layout is counted as a Worker by the number of the clone it works in when an
  agent runs in it and the agent's cwd is a clone `<name><number>`, so `harness workers` continues from it when adding and removing.

Do not write relative paths in the layout. Measured with tmuxp 1.74.0 (libtmux 0.61.0, tmux 3.4), a relative pane
location is resolved from the window location, and if the window has none, loading fails entirely. Environment
variables are expanded in any of session, window, and pane, and do not depend on where the command was run (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

## The dashboard window

- The dashboard window (`watch`) runs not an agent but the dashboard (`harness watch`). It shows the agent sessions,
  quota, CLI versions, status pages and ssh-agent of this machine on one screen. Its directory is inherited from the
  session's (the Organizer's clone), and no arguments are written in the layout (the settings of each section are
  `[watch]`). It starts no agent, so `AGENT_ROLE` is not attached and no role prompt is passed. If you do not use
  it, delete this window from the layout.
- The clone group (pull and dev servers) is off by default, and in an agent's clone it is refused even if the
  settings turn it on. In a clone where only an Organizer is running, writing `[watch] pull_allow_roles = ["organizer"]`
  allows the pull (a session whose role cannot be read still refuses it, whatever is written).

## Using the session from a browser

- `harness start --web` adds to the repository's tmux session a window `web` that runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the
  session, so the whole of tmux, including the Codex panes and the dashboard, can be operated from a browser. When the session already exists, the window is added if it is missing
  (it is not added if it is there). Closing the window or ending the session ends ttyd.
  - ttyd listens only on the loopback address `127.0.0.1`, accepts input from the browser, and refuses a WebSocket from another origin. It uses neither credentials nor URL arguments.
    A client attached from the browser does not decide the size of a window (operating from a phone does not change the display on the PC). The route to open it from another terminal
    (`tailscale serve`) is not set by the harness. It is a setting of the machine, and the steps are in "Operating the tmux session from a browser" in docs/en/dashboard.md of agents-harness.
  - The port is `web_port` in `[launch]` (7681 by default). When several repositories use `--web`, change it for each repository. If another process uses the port,
    the launcher prints the reason and stops, and it does not touch that process.
  - When `--web` is given, the launcher looks at whether the version of ttyd the harness decided on is installed, and installs it with mise
    if it is not (no mise setting file is written). If mise is absent, it prints how to install it and stops.
    Installing it and trying the port happen before tmuxp runs, so a stop there leaves no half-built session.
  - `--check` prints the window to add, how ttyd would be made available, the state of the port, and the command line, and writes nothing, installs nothing, and starts nothing. A `harness start` without `--web`
    behaves as before.

# Start flags and models

## Flags for each role

- The role prompts are `src/agents_harness/prompts/organizer.md` and `src/agents_harness/prompts/worker.md`. Both
  are owned by the harness and are added to the system prompt of each pane at start. They name only settings keys,
  so there are no values to rewrite for each repository.
- The arguments added when starting a pane are `organizer_flags` and `worker_flags` in `[launch]`. Things that
  change with the role (the model to use and the depth of thinking) go here and are written neither in the layout
  nor in the launcher. The defaults are defined authoritatively in the code
  (→ [The code is the authoritative list of keys](./configuration.md#the-code-is-the-authoritative-list-of-keys)).
  The launcher fills in `${AGENT_REPO_NAME}` in the values.

## The advisor of the Organizer

- When the Organizer's model is Fable (the `--model` of the flags is `fable` or an id that begins with `claude-fable-`), the launcher and
  `harness restart` append `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'` to the end of the Organizer's claude flags,
  and that pane does not use the advisor (the only advisor a Fable main accepts is Fable, and when `advisorModel` in the user's settings points
  at Fable the two become a pair). Nothing is appended to a Worker's flags. Nothing is appended when the flags carry
  a `--settings` of their own (a second `--settings` replaces the first), so write the same value in the `env` of that one.
  It takes effect from the next `harness start` and restart.

## Model and effort for each Worker

- The model and effort of a Worker can be a different pair (profile) for the odd-numbered Workers and the even-numbered Workers. They are `worker_odd_model`, `worker_odd_effort`,
  `worker_even_model` and `worker_even_effort` in `[launch]` (empty by default; if not written, `worker_flags` is used as it is). A pair carries a model and an effort only, and no other flag can be added per Worker.
  A written pair replaces the `--model` and `--effort` of `worker_flags` in `harness start`, `harness workers add`, the rebuilds of `restart` and `--resume` (the automatic restart of `harness watch` included).
  The profile in the settings is the source of truth, and the values a restart applies are the ones committed in the Organizer's clone at that moment (not the settings the running process loaded when it started; with uncommitted changes `--resume` keeps the argv). A Worker restarting its own pane reuses its argv and does not read the settings. claude Workers only; Codex Workers are out of scope.

## Changing the model of a running Worker

- The Organizer changes the model and effort of a running Worker without rebuilding its pane with `harness workers set --worker <number> [--model <name>] [--effort <level>] [--check]`. Without values it uses the pair of that number in the settings.
  The chosen values are used for this session only; the user's settings (`~/.claude/settings.json`) are not rewritten. Nothing is sent
  Do not type `/model <name>` or `/effort <level>` into the pane instead: that rewrites the user's settings and changes the default of new sessions.
  while the task is being worked or reported, while the input box holds text, or while the session is not idle: the reason is printed and the exit code is 1. When the pane is too small to read the screen, nothing is chosen, the screen is closed, and the size of the pane is named with exit code 1 (the Organizer enlarges the pane with
  `tmux resize-pane -Z -t <pane>`, types the command again, and restores it with the same command). When the screen cannot be confirmed closed (it stayed open, or whether it is open cannot be read), `restart --closed` also exits with 1. Nothing is typed into that pane until its screen has been looked at and closed. The change is temporary: the next rebuild, `--resume` restart or `--closed`
  puts the profile of the settings back. When `restart --worker <number> --closed` sends `/clear`, the profile of the settings is applied after `/clear` took effect. `harness workers list` shows which Worker runs on which profile,
  with the pair of the settings and the values of the last request. The measured conditions and the reasons are in docs/decisions/restart.md of agents-harness, "Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ".

# The number of Workers

- A Codex Worker can be added with `harness workers add --agent codex`. The old form that writes it in the layout (the explanation of
  Codex below) also works as before. The Workers opened by `min_workers` are claude.
- The Organizer decides the number of Workers with `harness workers` . This is so that exactly the
  Workers that are needed run, and unneeded ones are not left. It handles only clones and tmux; assigning and verifying Issues is done by the Organizer.
  - `harness workers list` prints the Workers now and their count next to `min_workers` (the minimum; 2 by default) and `max_workers`
    (the maximum; 4 by default) of `[launch]`. `add [--agent claude|codex]` prepares the clone of the next number (the lowest free number
    from 2) from origin if it does not exist (an existing one is not touched), creates a tmux pane, and starts a Worker. `remove --worker <number>`
    ends its agent and closes the pane. `add` and `remove` print what they would do without writing anything with `--check`. An `add` beyond the
    maximum and a `remove` below the minimum stop with the reason.
  - A pane counts as a Worker if it carries the pane option `@agents-harness-worker`, which `add` and `start` set (a pane whose agent ended and
    left only a shell counts too), or, among the panes without the option, if an agent runs in it and its cwd is a clone `<name><number>`
    next to the Organizer's clone (a pane started by a layout of before the option). A pane with neither the option nor an agent does not count,
    even when its shell is in a Worker clone (a shell that a person opened).
  - There is one such way of counting, and every verb of `workers`, `restart --worker <number>`, `stop` and `start` go through it. When the panes that match the number of `restart --worker <number>` are not exactly one, it stops and lists the pane ids
    (point at one with `--pane`); it also stops, saying where the agent works, when the agent of a marked pane works outside the Worker's clone (`--pane` is how to restart it on purpose).
  - A window holds at most 4 Worker panes. The fifth goes to the next window, `workers-2` and so on. After adding or removing, the panes of the
    window are arranged at equal widths again.
  - The launch line is built, as with `restart --new`, from `worker_flags` of the committed `[launch]` (`codex_worker_flags` for `--agent codex`).
    The layout file is not read, so an allowed `add` cannot run an arbitrary command by a rewrite of the layout. The stops are the same as when
    restart restarts another pane (the side that typed it is an Organizer, the server pid in `TMUX`, the agent is in the pane, the config is
    the same as HEAD), and they stop even with `--check`. `list` need not be typed by an Organizer. When a side that is not an Organizer types them, the sentence
    says that only an Organizer pane can type `add` and `remove` of `workers`.
  - `remove` stops so as not to lose work: the agent is busy or waiting; the state of a Claude agent cannot be read; the clone has uncommitted
    changes; the clone has commits that are on no remote. For a pane with no agent, and for a Codex agent whose state cannot be read, only the
    check of the clone applies. There is no `--force`. Whether a Worker still holds an Issue is unknown to the harness, so the Organizer looks: a Worker
    at the moment its Issue is closed has finished its report, is idle, and has its clone pushed, so it can be removed as it is (the reason is not that it was restarted). At that moment the Organizer
    types `remove` if there is no Issue to hand over and the number is above the minimum, and `restart --worker N --closed` otherwise, never both.
    The clone is not deleted (nor are the working trees and commits of other clones written).

# Stopping the sessions

- `harness stop` is the pair of `harness start`: it closes the whole tmux session of the repository (the Organizer, the Workers, the dashboard, and the `--web` window) after ending the agents gently.
  The session is found by the `session_name` of the layout (as start reads it), on the server `TMUX` names or the one that the same `-L` / `-S` as start select. It can be typed from a terminal or from the Organizer's pane
  (not from a Worker's pane). Clones are not removed. After the next `harness start`, the conversations continue with `claude --resume` or `codex resume`.
  - What stops it is the judgement of `workers remove`, and it stops even with `--check`: an agent that is busy or waiting, a Claude agent whose state cannot be read, a clone with changes that are not committed, and a clone with commits that are on no remote.
    It prints the panes concerned and the reasons, and does nothing. `--force` goes past them (the changes stay in the clone).
  - The agents are ended by sending each of them `Escape` and `Ctrl-C` (the same for Claude and Codex) and waiting up to 30 seconds. A Claude agent with work in the background is sent `Enter` for its confirmation of the exit, and a Codex agent
    `Escape` and `Ctrl-C` again. `/exit` is not typed (it is joined to an unsent input and sent as one message). If an agent still does not end, nothing is killed: the session is left, the reason is printed, and the exit code is 1.
    When all of them have ended, the session is closed (the dashboard and web windows with it). With no session, it also does nothing, prints the reason, and ends with 1.
  - Typed in the Organizer's pane, it ends the others first, then hands the ending of this pane's agent to the tmux server, which closes the session last (the same way `restart` hands over).
    The result of the command stays in the conversation record. The shared daemon of Codex is not touched.

# Restarting a session

- To restart a session (such as after upgrading the harness), the session runs restart itself. The flags
  and the behavior are in `harness restart -h`.
  - The flags for restarting its own pane reuse the argv of the running claude, with both `--new` and `--resume` (except when `--from-config` is given; below).
    `[launch]` in the settings is not reread. If it were, an agent could write flags such as one that removes permission prompts into the
    settings of its own clone and restart itself without confirmation. For this reason, changes to
    `organizer_flags` take effect only the next time it is started with `harness start` or by hand (the
    Organizer can restart only itself).

  - A restart that starts a new conversation in a Worker clone whose task is being worked (`--new` and `--closed`, on its own pane or typed by the Organizer) passes a first input as the last
    positional argument of the launch line, so the new session starts on its own with no input. The sentence that the SessionStart hook puts into the context does not start a turn. The input is made from the
    record of the task and names the clone and the Issue, and has the session read what the assignment (and, after a rejection, the rejection) says with `harness tasks brief`. No message id, body of a message, condition to start or reason of a rejection is put in . If the messages cannot be read, it reads the Issue of the task. `--resume` (the conversation continues) and a clone with no task, a reported one or a done one get none. Codex
    gets it in place of the first input that does nothing (docs/decisions/restart.md of agents-harness, "作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す").

  - The exception for its own pane and for `--resume` is a pane with no flags to reuse (one that the user started
    by hand without using the launcher's line). Only then is the command built with the per-role flags of `[launch]`, the same as
    the launcher, and `${AGENT_REPO_NAME}` is filled with the name of the Organizer's clone, the same as the
    launcher. It reads the settings of the clone that ran the command, and only when that file is the same as HEAD.
    If there are uncommitted changes, it stops with the reason even with `--check` (to stop the form in which flags
    are written into the settings and the agent immediately restarts itself). The remaining form (committing the
    settings, then running it) leaves the changed flags in the history and goes through the Organizer's review. A
    pane started by hand has no `AGENT_ROLE`, so the role to restart with is passed with
    `--role <organizer|worker>`. If both `--role` and `AGENT_ROLE` exist and disagree, it stops.

  - When a session with no role runs in a tmux pane, in a Worker's clone (or in an Organizer's clone with a Worker clone next to it), `hook session-start` shows
  the way to repair it at the start of the session (`harness restart --role organizer --resume --from-config` in an Organizer clone, and in a Worker clone asking the Organizer to run `harness restart --worker <number> --resume --from-config`; both continue the conversation, and the session tells the user and waits for their agreement first) (`[advisory] role_notice` turns it off; Codex has no SessionStart wiring, so it is not reached).

  - Ending and restarting are handed to the tmux server and done 2 seconds later. The role prompt is read by the shell that starts the agent
    again, so it is the new role prompt delivered by sync. Work running in the background (Monitor and background Bash) also stops.

## Restarting after an upgrade

- Type the restart after a version upgrade in the form `src/agents_harness/bin/bootstrap restart --resume`. A `harness` called by
  name stays the executable that PATH pointed to when the session started, and if its version is the one from before the
  upgrade, the location of the role prompts and other files differs and it looks for the old location and stops . The bootstrap launches the version pinned in conf.d, so it runs the new version
  regardless of PATH. When restart is run with an executable that differs from the pinned version, a new `harness`
  stops and shows this form .
- When a subcommand is typed with an executable that differs from the pinned version (except `hook`, `version`, `--version` and `--help`), a new
  `harness` hands it over to the bootstrap of that clone with the same arguments and writes one line to stderr. In the harness repository it hands over
  unless the running executable is a build under `target/` of that clone. An old executable that does not have the handover and stays on PATH does not hand over, so
  type it in the form above, or restart the session. T17 of the doctor says in a note that the `harness` on PATH differs from the pinned version
  .

## Restarting with the flags of the settings

- A pane whose argv flags are wrong or missing (a mistake in a line typed by hand, or a shortened value) is repaired by adding
  `--from-config` to `--resume` or `--new`. It drops the flags in the argv and builds them from `[launch]` in the committed settings
  (`organizer_flags`, `worker_flags`, or the Codex `codex_*_flags`, by role). The conversation continues, and the id of `--resume` is the whole id the
  harness read, not the value in the argv. It works on its own pane and on the Worker pane the Organizer points at with `--pane` or `--worker`.
  A Worker may not use it on its own pane . If the settings file differs from HEAD it stops
  even with `--check`, and `--check` prints the flags it drops and the line it builds. A pane started by hand passes its role with `--role <organizer|worker>` (it combines with `--resume` and with `--new`).
  Without the flag the behavior does not change .

## Panes that cannot be restarted

- When claude is started by hand, `AGENT_ROLE` is not set, and restart without `--role` stops. When starting by
  hand, type the start line printed by `--check` of restart as it is (it takes the same form as the launcher's,
  and later restarts can use it as it is).
- A pane whose start command contains a line that launches `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`) is stopped by restart with a reason.
  A `respawn-pane` without a command runs the pane's start command again, so a restart would start an agent without `AGENT_ROLE` and the start line it types would be left in that agent's input box.
  Start the pane again as an interactive shell (`tmux respawn-pane -k -t <pane id> <shell>`) and type the start line printed by `--check`. A pane with no start command (the launcher's layout), a bare shell, and a
  wrapper that ends in a shell (`env FOO=1 zsh`) can still be restarted as before (the measurement and the reason are in agents-harness's docs/decisions/restart.md, "起動コマンドにエージェントを起動する行を持つペインは再起動しない").
- In a pane that lacks any of `AGENT_ROLE`, `TMUX_PANE` and `CLAUDE_CODE_SESSION_ID`, it stops with the reason (in a codex pane the conversation id is `CODEX_THREAD_ID`).
- restart checks the server and the pane that the pane id in `TMUX_PANE` points to, and stops with the reason when a check fails (on its own
  pane, `--pane`, `--worker` and `--closed`, also with `--check`). It stops in these cases.
  - The server that the socket in `TMUX` reaches now is not the tmux server that started this session (the pid in the second field of `TMUX`).
    It also stops when tmux does not answer (including a tmux that cannot be reached, as in a Codex sandbox).
  - The agent found (Claude or Codex) is not under the shell of the `TMUX_PANE` pane. It also stops when the pane cannot be read.
  - `restart --status` and the SessionStart notice make the same two checks. The SessionStart notice stays silent when they do not pass.
  - The fix is to match `TMUX` to the socket of the server that started this session. The harness does not read it
    as `-S` and continue (which server to point to is decided by the Organizer and the user). A Worker follows the
    reason's "ask the Organizer if needed" and asks.
  - The check (T16), the SessionStart notice, and `harness start` report the same mismatch even before restart is
    typed (the check is a pass with a note and does not change the exit code; `harness start` reports and
    continues).

## Confirming a restart

- Responses during the 2 seconds before the restart may not remain in the conversation record. Therefore restart records
  in that pane that it restarted (it is not recorded with `--check` or when tmux did not accept the request).
  - The record is attached only to that pane and disappears when the pane or the tmux server disappears.
  - A session identifies itself only when the start time of the agent in this pane matches the time in the record and, with `--resume`, the conversation id equals the previous session id in the record.
  - The restarted side reads it through 2 paths. One is the SessionStart notice, which, only when the session
    can identify itself, contains one line saying that this session was restarted with harness restart
    --resume, with the time, the previous session id, and the location. The other is `harness restart --status`,
    which gives the same decision at any time (0 if it can identify itself, otherwise 1 with the reason). After
    the notice has dropped out of the conversation through compaction, or in a Codex session, which has no
    SessionStart notice, `--status` is the only path.
    It passes without confirmation under the permission rule above (`restart:*`).

# Restarting a Worker from the Organizer

- When the Organizer restarts a Worker's pane with `--new` or `--closed` (below), the flags in the argv are
  dropped and built from `[launch]` of the caller's clone . Changes to `worker_flags` take effect at the restart after each task is completed. The settings
  read are those of the Organizer's clone; Workers do not write other clones, and the caller is limited to a pane
  whose `AGENT_ROLE` is organizer, so the form above does not arise. `--resume` is a restart that continues the
  conversation, and reuses the argv.
- When a Worker is stopped by the guard (which stops everything except `install` in a clone that cannot start the
  pinned version) or by the auto mode classifier and cannot run restart itself, the Organizer restarts that pane
  . The Worker's session is not made to add permissions or
  settings. The Organizer runs it with flags that point to the Worker's pane (how to point is in `harness restart -h`).
  When it points to its own pane, it restarts itself as before.
  - With `--worker N`, the target's role is worker, and it can be restarted even if the target has no
    `AGENT_ROLE` (even a pane started by hand). With `--pane <id>`, the role is the value of `--role` or the
    target's `AGENT_ROLE`, and if neither exists, it stops. Whether the caller is the Organizer is checked
    only with the caller's `AGENT_ROLE`, so an Organizer started by hand first restarts itself into the
    launcher's form with `--role organizer`, then points to a Worker.
  - With `--resume`, the flags the target agent is running with are reused; with `--new` and `--closed`, they are built from the per-role flags of
    `[launch]` of the caller's clone (`worker_flags` for claude, `codex_worker_flags` for codex). That file is read only when it is the same as
    HEAD, and unreadable settings and values of the wrong type stop it rather than being replaced with the default. The "Flags:" line of
    `--check` and of the output when it runs shows where the flags came from and the flags that were dropped. A Worker pane that the user
    started by hand with flags not in the settings is also switched to the flags of the settings with `--new` and `--closed`. To keep flags
    added by hand, restart it with `--resume`, or write those flags in the settings.
  - A codex Worker pane can be targeted too.
  - When the conversation id cannot be taken (for codex, including when another terminal runs in the same cwd), `--resume` stops and `--new`
    is suggested.
  - It stops in these cases. In all of them it stops even with `--check` and shows the reason.
    - The caller is not the Organizer.
    - The socket in the caller's `TMUX` reaches a server other than the one that started the caller, the caller's agent is not inside the
      caller's pane, or tmux does not answer so the state cannot be checked.
    - The target pane does not exist or is in another tmux session.
    - The target agent cannot be narrowed down to one, the target's role is not worker (including the Organizer's pane) or cannot be
      determined, or TMUX_PANE differs from the target.
    - The target's location is not a clone of the same repository, or has no role prompt.
    - The conversation id cannot be taken for `--resume`.
    - The settings have uncommitted changes when building from `[launch]`.
  - The caller does not end, so the target pane is restarted without delay (0 seconds). The `--status` and the SessionStart notice of the
    restarted Worker say that it was restarted with harness restart --resume from the organizer's pane (pane id and session id).

# Opening a Worker pane again

- After every session has ended, the pane of a Worker with a task in progress is opened again with `harness workers open --worker <number> (--resume [<conversation id>] | --new)` (typed from the Organizer's pane).
  The number `start` opens (`min_workers`) and the rule that `workers add` does not touch an existing clone do not change: `open` is a separate subcommand that only opens the pane of a clone that exists, and it uses the same parts as `add` for the number, the placement, the launch line and the watch of the trust screen.
  The one who types it chooses to continue or to start anew with `--resume` or `--new` (there is no default; a conversation whose last action caused the accident is opened with `--new`). The conversation `--resume` opens is the one whose transcript was written last in the clone. `--check` prints the candidates and whether one matches the conversation the task log holds. A Codex Worker takes `--new` only.

# A Worker after its assignment ends

- After closing an Issue, the Organizer runs `harness restart --worker N --closed` for the pane of the Worker that was responsible for it
  . Sending work back happens before
  closing, so the conversation is kept until the Issue is closed (when work is sent back, it is better to have
  the context of the previous work).
  - It reads the settings of the clone that ran the command, and only when that file is the same as HEAD.
    Uncommitted changes, unreadable settings, and values of the wrong type are not replaced with the default; it
    stops even with `--check`. It also stops when it points to its own pane and when the pane it points to does
    not exist (the latter stops even when the setting is none). The settings are read from
    the clone of the calling Organizer, and the pane restarted is a Worker's, so the reason restart does not
    reread `[launch]` for its own pane (above) does not apply. The flags are built from `[launch]`, the same as
    with `--new`.
  - Restarting (`restart` and a Codex pane) changes the Worker's name (which includes the first 8 digits of the conversation id), and
    background work (Monitor and background Bash) also stops. `/clear` does neither, since the same process goes on. At the time of closing, the Worker has no work in
    progress. Send the next assignment after confirming the name with ListAgents.

## Clearing the conversation or restarting

- What `--closed` does is decided by `worker_on_close` in `[harness]` of the settings: `auto` (the default) starts the pane again the same as `--new` when the CLI the session runs is behind the installed one,
  and sends `/clear` when it is not (also when whether it is behind cannot be decided; the judgment of "behind" is the same as that of the watcher's "automatic restart of a behind session"), `clear` always sends `/clear` to that session
  (the same process goes on and only the conversation id is new), `restart` always starts the pane again the same as `--new`, and `none` does nothing.
  `--check` prints the two versions that `auto` compared and the reason for its choice.
  The earlier key `restart_worker_on_close` is read only when `worker_on_close` is not written (true is `restart`, false is `none`).
  The default is defined authoritatively in the code
- If `restart_worker_on_close` in `[harness]` of the settings is false, `--closed` does nothing. The default is
  defined authoritatively in the code
  (→ [The code is the authoritative list of keys](./configuration.md#the-code-is-the-authoritative-list-of-keys)).
  It is restart that reads the settings and branches, and the Organizer runs the same command regardless of
  the settings.
- When `auto` chooses to start the pane again, it goes through the same conditions (the conditions for `/clear` below). When something does not hold, it does not start the pane again, prints the reason and exits with 1 (with the same value, when it may be typed does not depend on the versions).
  The setting `restart` written does not look at these conditions.
- `/clear` is sent only when everything holds: the task has ended (after `tasks accept` or `tasks withdraw`), the session is idle, there is no typed text in the input box, and
  no message is pending for that session (and the pane is not in copy mode and no key was pressed in the last 10 seconds). When something does not hold, it sends nothing, prints the reason and exits with 1, so run it again
  when that is fixed. After sending, it checks until the conversation id changes (up to 6 seconds), and `harness sessions`, `harness message` and `harness tasks` read the new conversation in about 1 second.
  A message addressed to the earlier identifier is refused to the sender (it is not left pending). A `tmp/claude-<8 digits>-*/` named with the earlier conversation id reads as belonging to something that has ended.

- `auto` decides that a session is "behind" only when the version the session was started with is older than the installed version of `<command> --version`
  (the same judgment as the automatic restart of `harness watch`). When either cannot be read, the session runs a newer version than the
  installed one, or they cannot be ranked, it is not decided to be behind, and `/clear` is sent.
- A Codex pane is started again the same as `--new` with `auto` and with `clear`  (its version is not read). Starting again is also done by
  `harness watch` for a session whose CLI version is behind (`[watch] sessions_auto_restart`).
- The restart (`restart`) is the same as `--new`, and the conditions for stopping are also the same.

## Removing working directories

  8 characters are not the start of the id of any conversation that is running now (after `/clear` the process lives on and the conversation id changes, so it is decided by the id and not by whether the process is alive).
  Only in a clone whose task is over (`tasks accept` or `tasks withdraw` is done): a task that is being worked, was sent back, is reported or has no record is the one a restart after a crash recovers from these directories, so
  they stay. A directory with a file that git tracks, a name that does not start with `claude-`, a symlink and the Organizer's clone are not deleted, and nothing is deleted when a conversation id cannot be read.
  `[harness] worker_tmp_clean = false` keeps them. `restart --worker <number>` with `--closed` or `--new` runs the same after the pane has been handed to tmux. A directory made by a Codex session is deleted too when its
  id is none of the running ones (the reasons and the conditions measured are in docs/decisions/tmp-clean.md of agents-harness, "The working directories of a Worker whose task is over are deleted").
- When a conversation is made new (`--closed` with `restart` and with `clear`, and `--new`), the `tmp/claude-<8 characters>-*/` directories of that Worker's clone whose owner session has
  ended are deleted (a restart does it after the pane has been handed to tmux; `/clear` does it after the conversation id changed, counting the ones named with the earlier conversation id as those of an owner that has ended).
  Only in a clone whose task is over (`tasks accept` or `tasks withdraw` is done): the task that is being worked or was sent back is the one a restart after a crash recovers from these directories, so
  they stay. A directory with a file that git tracks, one of a live session, one whose owner is unknown, a name that does not start with `claude-`, and the Organizer's clone are not deleted. `--check` only says what would go.
  `[harness] restart_worker_tmp_clean = false` keeps them. Nothing is deleted where `worker_on_close` is `none` and nothing is done to the pane. A directory made by a Codex session is not deleted, since its owner cannot be
  looked up (the reasons and the conditions measured are in docs/decisions/tmp-clean.md of agents-harness, "The working directories of a Worker whose task is over are cleared when its pane is restarted").

# Upgrading at the start of a session

- In the PR flow (the default of the setting `[tasks] flow`), no clone upgrades automatically at the start of a session. It only reports that a new Release exists and
  creates no commit. The Organizer checks after accepting a task, runs `sync --to <tag>` on a branch, opens a pull request and merges it itself (the steps are in the Organizer's role text).
  A Worker clone receives it with the `git pull --ff-only` at the start of its next task. A Worker does not type `sync --to`. The reason is in "PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む"
  (in the PR flow, no automatic upgrade at session start) in docs/decisions/sync.md of agents-harness.
- In the push flow, the version of the harness is raised automatically to the latest Release at the start of a Claude session. The hook at the start of the session in each clone (`session-start-tools`) runs
  `sync --to <latest>` if the files that the harness touches have no uncommitted changes, and commits only the
  changed files (it does not push). The session that raised the version restarts itself with
  `src/agents_harness/bin/bootstrap restart --resume` as the notice says, and the Organizer confirms that all Workers have come back (→
  [Pitfalls in judgment](./multi-agent.md#pitfalls-in-judgment)). The reason for typing the restart after a version upgrade in the bootstrap form is in the next item. The design is "最新への自動のバージョンアップ" (automatic upgrade to the
  latest) in "バージョンアップ" (upgrading) in docs/distribution.md of agents-harness.
  - The commit goes through the checks before a commit, so in a repository with long checks, the start of the first
    session after a new Release waits for that long. When it cannot commit, the upgrade is put back with its staging
    , and the full reason is left in
    agents-harness-auto-update.log in the git-dir. The same version is not tried at the start of the next session; it is only reported.
    A new Release is tried again. To upgrade by hand, first make the checks before the commit pass, and then run `harness sync --to <tag>`.
    When it cannot be put back (for example a `.git/index.lock` exists), the files are left staged, and at the start of the next session,
    if those files are still uncommitted, it reports it.

  - When the launcher starts all panes at the same time, each clone creates an upgrade commit with the same
    contents separately, and `git merge --ff-only` and `git pull --ff-only` stop because the histories have diverged. main is taken in with rebase
    (git drops one's own commit that duplicates a commit with the same contents already merged into main).

# Subcommands that run without a confirmation

- One rule for the whole subcommand (`harness workers:*`) reaches `permissions.allow` of `.claude/settings.json` . The reason is in "Worker の数は設定の最小と最大の範囲で harness workers が足し引きする" of docs/decisions/restart.md of agents-harness.
- The auto mode classifier of Claude Code may stop a session from operating itself through tmux, or stop
  `install` and `sync --to` . The rules that let the subcommands
  of agents-harness, including restart, pass are delivered by the wiring of sync into `permissions.allow` of
  `.claude/settings.json`  (rules once delivered cannot be withdrawn in later versions; only the rules with the names before the rename are withdrawn by name by sync). The authoritative list of the subcommands included is
  the wiring (`src/agents_harness/wiring/claude-settings.json`).
  Subcommands that run commands or code named by the repository's settings (check and guard-cases) are not
  included, because an agent could write arbitrary commands into the settings and run them without
  confirmation. Permissions for git operations are not included either.
  - The rules are prefix matches on the command string, so run it in the form `harness restart --resume`, or
    by calling the bootstrap by its path (the latter after a version upgrade; see above). When calling the bootstrap by its path, use the form relative to the root of the repository
    (`.agents/harness/bin/bootstrap restart --resume`). A form with an absolute path does not match. The rules
    of the harness repository are the same list with the bootstrap path set to the location in this
    repository.
  - Rules added by hand remain as they are (sync merges them as a union).

# Codex panes

Codex panes can also be started. The behavior of Codex described below was measured with codex-cli 0.157.1 and tmux 3.4 on 2026-09-27.

## Starting Codex

- Only Worker panes are started. The Organizer runs assignments and verification with `ListAgents` and
  SendMessage, but Codex has neither and does not appear in the list of `ListAgents` (the session name hook does
  not run either). Neither instructions nor reports reach a Codex Worker through SendMessage, so the user passes
  them in the pane, or they are exchanged through Issue comments.
  This is not stopped in code; the side that writes the layout observes it.
- The line in the layout is
  `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <role prompt>)"`.
  - `codex update` is placed first . Without network access it is expected to fail, and because of `&&`, codex would not
    start (not measured).
  - `AGENT_ROLE` is placed before the second codex. A prefix assignment in the shell applies to only one command.
  - The role prompt is passed with `-c developer_instructions`. It is the settings key that corresponds to
    `--append-system-prompt` of claude.
- The arguments added for Codex are `codex_organizer_flags` and `codex_worker_flags` in `[launch]`. The flag system
  differs from claude's, so they are not mixed. The default is empty, and the model and the sandbox are left to the
  user's Codex settings.

- A start line for a new Codex that the harness builds (`harness workers add --agent codex`, `restart --new`, `--closed`, and a new start from the dashboard) passes a
  first prompt as the last positional argument (its content: do not use any tool, do nothing, and wait for the next instruction).
  Codex makes no rollout until its first turn and is not listed in `harness sessions` until then, so `harness message send`
  stops with "no live interactive session matches". Running the first turn makes the rollout, and after the turn the session is
  listed as idle. The time from start to being listed is the length of the first turn (one model call) plus the time until the
  user or the Organizer answers the trust screens. If `message send` stops before the session is listed, wait a little and send
  again. A line that continues (`resume <conversation id>`) passes no prompt because the rollout exists. Claude's lines do not
  change. A Codex pane written in the layout (the legacy form above) is not a line the harness builds, so it passes no prompt, and the Workers
  that `harness start` opens for `min_workers` are Claude only. The reason is in docs/decisions/restart.md of agents-harness, "新しく始める Codex には最初のプロンプトを渡す".

## The trust screens of Codex

- Codex hooks do not run until the user grants trust for each clone (trust is written in the user's Codex
  settings, and the harness does not write it). When the version is raised to one that adds a hook (`message-stop`), Codex asks to trust again with "Hooks need review". Until the user trusts again, the Codex outbox is not delivered and the notices of held messages do not arrive (only the notice that a `send` to an idle target types arrives).
- A Codex that starts as a new session in a clone that has not been trusted stops at two screens before the first prompt: the folder trust (`Trust this folder?`),
  and then the hook trust (`Hooks need review`). After starting, `harness workers add --agent codex` and the `restart --worker <number> --new` that an Organizer runs
  (including `--closed`) read the pane's screen for up to 45 seconds, and print which screen it stopped at, with the pane id and the screen's name
  (when the first prompt ran, they print that it passed; the exit code does not change). The harness does not answer the screens and does not write the trust. For a Worker clone
  that the harness made, the Organizer answers the screens after it has the user's approval . The procedure is "Codex trust screens" in the Organizer's role prompt.
  The reason and the measured conditions are in docs/decisions/restart.md of agents-harness, "A new Codex that stopped at a trust screen is reported in the output of workers add and restart".

## Restarting Codex

- `harness restart` also works in Codex panes. The first claude or codex found by following the parents is taken
  as the agent of that pane.
  - The shared daemon also calls itself "codex", so if the codex found is not a descendant of this pane's shell, it
    stops.
  - The flags are reused from the argv of codex, with the role prompt (`-c developer_instructions=…`), the choice
    of resume, and positional arguments removed. The start line has the same form as in the layout, with
    `resume <conversation id>` appended when continuing. The record of the restart is written in the same way.
  - It cannot be run from inside the Codex sandbox.  When restart is run from inside the sandbox, it stops with the reason, saying to run it
    outside the sandbox (to ask for approval and run it outside).

  - Codex has no SessionStart notice, so whether it came back is confirmed with `restart --status`.
