# agents-harness

[日本語](./README.ja.md#agents-harness)

AI Agent Fleet Framework

agents-harness is a framework for running several AI coding agents, such as Claude Code and Codex, on one Git repository at the same time. It also works with a single agent.

It comes as one executable, `harness`, and each repository pins the version it uses.

# The problem it solves

Agents make far more changes, far faster, than people do. Especially when several of them work in parallel, these problems become more likely:

- An operation that cannot be undone, such as a force push or a publication, runs without anyone confirming it.
- One agent's unfinished change ends up in another agent's commit.
- The quality of the code is uneven.
- Nobody notices that a setting stopped working, or that a document no longer matches the code.

# What it does

## Block dangerous operations before they run

The guard, a PreToolUse hook of Claude Code and Codex, checks each command and file write of an agent before it runs. It covers the forms of operations that have led to real accidents.

These are the main rules that apply as installed:

- It blocks `git add -A` and `git add .`, which stage everything, and `git commit` without a pathspec, so that another session's changes do not get into the commit.
- It asks a person to confirm `git push --force` and a push that deletes a remote branch.
- It blocks `pkill` on the same command line as other commands.
- In the Pull Request flow (the default), it blocks a `git push` to the default branch from a Worker's clone and from a cloud session. A push from the Organizer's clone on your machine is not blocked.

The targets of the next rules differ from repository to repository, so they apply once you write values under `[guard]` in the settings file `.config/agent-harness.toml`. Until then, nothing is stopped by them.

- It asks a person to confirm running, with `npm run` or the like, a script named in `irreversible_scripts` (posting, publishing, deploying and so on).
- It blocks discarding changes to a database file listed in `db_paths` with `git checkout` or `git restore`.
- It blocks running a command listed in `bare_runners` (such as `npm` or `bunx`) without mise.

Codex has no confirmation screen, so there an operation that asks for confirmation is blocked. The other keys of `[guard]` are in [The `[guard]` and `[advisory]` sections](./src/agents_harness/locales/en/docs/configuration.md#the-guard-and-advisory-sections).

The guard reduces accidents. It cannot stop a deliberate way around it. These are not stopped:

- A command inside a string passed to `bash -c '...'` or `eval`
- A command inside a script the agent wrote
- Arguments that reach `xargs` through standard input, as in `echo . | xargs git add`
- Operations through a tool the guard does not cover

A command written after `timeout` or `xargs` is judged like the bare command.

Claude Code's Read tool cannot read secret files such as `.env` (`.env`, `.envrc` and `.env.local` at the root, and `.env.local` and `.env.*.local` in lower directories). The guard does not do this: `permissions.deny` in Claude Code's settings does. It does not deny `cat .env` through Bash, or a `.env` in a lower directory. Codex has no rule that protects `.env`. Decide where to keep secrets with this in mind.

Some blocked operations also have legitimate uses, such as `git commit` without a pathspec. When a person has checked such an operation and allowed it, run it with `AGENT_GUARD_OK=1` in front of the command. It stays in the command, so you can see later that the permission was used. Others, such as `git add -A`, stay blocked even with it.

Details: [src/agents_harness/locales/en/docs/hooks.md / Commands the guard does not stop](./src/agents_harness/locales/en/docs/hooks.md#commands-the-guard-does-not-stop).

## Format and lint automatically

Hooks of Claude Code run these by themselves, without stopping the agent's work. They do not run in Codex sessions.

- A file is formatted right after it is edited.
- Each time the agent finishes a response, only the files its session edited are checked. Other sessions' edits are left alone.
- When a session starts, the agent is told how many other sessions are running on the machine and what is not committed.
- Shell, Python, YAML, TOML and GitHub workflow files are checked with a linter chosen by the file extension. Missing tools are installed with mise.

Details: [src/agents_harness/locales/en/docs/hooks.md / Blocking and advisory hooks](./src/agents_harness/locales/en/docs/hooks.md#blocking-and-advisory-hooks).

## Check before each commit

A git pre-commit hook runs `harness check`, and a failure stops the commit.

- A line you add that holds a value shaped like an API key or a private key is an error. This is on by default.
- Tests, linters and other commands run if you list them in `[git.pre_commit] steps` of `.config/agent-harness.toml`. None is listed by default.
- A commit of only `.md` and `.txt` files runs only the steps marked `docs_only = true`.
- As steps you can also check test coverage (the share of changed lines that the tests run), code size in Rust and TypeScript, and, for Node / TypeScript, unused exports, circular imports, mocks that no longer take effect and undeclared dependencies.

Details: [docs/en/commands.md / check](./docs/en/commands.md#check).

## Inspect whether the configuration works

`harness doctor` inspects hooks, settings and checkers item by item. It looks at whether the files are there and also whether they work. It exits with code 1 when an item is `defect`, or `partial` (only partly in place, which includes a tool that the settings declare and that is not installed). An item with nothing set up (`missing`) does not change the exit code.

Details: [docs/en/doctor.md / doctor items](./docs/en/doctor.md#doctor-items).

## Find where documents and code disagree

The document checkers look for links and paths that do not exist, gaps in the table of contents, markup that breaks the rules and identifiers that are not in the code. They also check the numbers and the list of decision records (ADRs). The `AGENTS.md` that `harness init` places holds only a table of contents, so agents read the sections they need. `harness doc-search <word>` searches past decisions and rules.

Details: [docs/en/commands.md / Documents](./docs/en/commands.md#documents).

## Share work among several agents

Each agent gets its own clone, and there are two roles.

- The Organizer creates Issues, assigns them to Workers, and reviews and merges their Pull Requests.
- A Worker implements the Issue it is assigned.

`harness start` prepares the Workers' clones and starts each agent with the instructions for its role in a tmux session. The Organizer can add and remove Workers with `harness workers`.

The GitHub origin holds main, Issues and Pull Requests. Agents do not share a working tree, and every clone gets the same guard, hooks, doctor and documents.

```mermaid
flowchart TB
  origin["GitHub (origin)<br/>main, Issues, Pull Requests"]
  subgraph machine["Your machine"]
    c1["clone: myrepo<br/>Organizer (claude)"]
    c2["clone: myrepo2<br/>Worker 2 (claude or codex)"]
    c3["clone: myrepo3<br/>Worker 3 (claude or codex)"]
  end
  subgraph cloud["claude.ai cloud (only if you set it up)"]
    c4["cloud session<br/>Worker cloud-1 (claude)"]
  end
  hn["What the harness puts in each clone<br/>guard, hooks<br/>doctor, documents"]
  c1 <-->|"create Issues<br/>review and merge PRs"| origin
  c2 <-->|"push branches<br/>open PRs"| origin
  c3 <-->|"push branches<br/>open PRs"| origin
  c4 <-->|"push branches<br/>open PRs"| origin
  hn -.-> machine
  hn -.-> cloud
```

You talk to the Organizer. A Worker's question also goes to the Organizer, who decides whether you need to be asked.

```mermaid
sequenceDiagram
  actor U as You
  participant O as Organizer
  participant G as GitHub
  participant W as Worker
  U->>O: give an instruction
  O->>G: create an Issue
  O->>W: assign it by its Issue number
  W->>G: push a branch and open a Pull Request
  W->>O: report completion (or ask when unsure)
  O->>G: review and merge (the Issue closes)
  O->>U: report (and confirm if needed)
  Note over U,W: you do not deal with Workers directly
```

This is the default, the Pull Request flow. You can also choose to have Workers push to the default branch.

Details: [src/agents_harness/locales/en/docs/multi-agent.md / Work flows](./src/agents_harness/locales/en/docs/multi-agent.md#work-flows).

## Run Workers and checks in cloud sessions

When a repository that uses the harness is opened in a Claude Code cloud session (claude.ai), the harness starts without any harness setting. It installs the pinned version and the linters, and runs `[node] install` if the settings have it. It cannot start with the default network settings of a cloud environment, though, so you need to change them ([docs/en/install.md / Install the harness CLI](./docs/en/install.md#install-the-harness-cli)).

The next two are off until you set them. Only that Worker, or those checks, run in the cloud. The Organizer and tmux stay on your machine.

- Checks of Pull Requests: with `[tasks] pr_checks = "cloud"`, the Organizer uses `harness cloud-check` to have the checks before a merge run in a cloud session. The Organizer has to be Claude Code. Code review and the merge stay with the Organizer. The result is a comment on the Pull Request, so anyone can read it in a public repository ([Running the checks in a cloud session](./src/agents_harness/locales/en/docs/multi-agent.md#running-the-checks-in-a-cloud-session)).
- Workers: with `[launch] max_cloud_workers` (0 by default) set to 1 or more, `harness workers add --cloud` adds a Worker in a cloud session (model sonnet). `harness tasks` handles its assignments, and its reports and questions arrive as comments on the Issue ([The number of Workers](./src/agents_harness/locales/en/docs/sessions.md#the-number-of-workers)).

Both need a claude.ai sign-in, a GitHub origin and the Pull Request flow, and use your plan.

## Operate tmux from a browser

You can operate Claude panes from claude.ai/code or a phone through Remote Control. With `harness start --web` you can operate the whole tmux session from a browser, Codex panes and the dashboard included.

**There is no authentication.** It listens only inside the machine (`127.0.0.1`), but other users of that machine can operate it. If you publish it with `tailscale serve`, devices in your tailnet can too.

Details: [docs/en/dashboard.md / Operating the tmux session from a browser](./docs/en/dashboard.md#operating-the-tmux-session-from-a-browser).

## See everything on one screen

`harness watch` shows the agent sessions on this machine, usage quotas, CLI versions, service status and ssh-agent on one screen. So you notice before a quota runs out. You can also restart panes and development servers from the screen.

Workers in cloud sessions are listed in a section of their own, with name, repository and assignment. For each repository that has an Organizer session on this machine, the dashboard also tells the Organizer about new comments and reviews on GitHub Issues and Pull Requests. This notice is on by default; `[watch] github_comments = false` turns it off.

This is an example of the screen. The names, plans and values are made up, and part of the event log is left out. The screen and the event log are in English whatever the display language is.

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
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab select · up/down scroll · (h)elp · (q)uit
```

Details: [docs/en/dashboard.md / dashboard (harness watch)](./docs/en/dashboard.md#dashboard-harness-watch).

## Receive new versions

A repository that uses the harness pins its version. When a new Release is out, you are told at the start of a Claude session.

- In the default Pull Request flow, nothing is rewritten at session start. The Organizer (or you, in a repository without one) upgrades on a branch and brings it in with a Pull Request.
- In the push flow, the harness upgrades by itself and commits only the files that changed.
- For files your repository edits after they are placed (seeds), such as `AGENTS.md` and the configuration file, you can merge a new version's changes and keep your own.

Details: [docs/en/upgrade.md / Upgrading](./docs/en/upgrade.md#upgrading).

## Search what was said in past sessions

Hooks keep what was said in sessions and the commands that ran. You can search them with `harness recall`, even after Claude has deleted its old conversation records.

```bash
harness recall search tmux --role worker --since 2026-11-01   # items that contain all words, newest first
harness recall show claude-0a1b2c3d                           # one session in time order
harness recall list                                           # the kept sessions and the state of the store
```

- **It keeps them by default.** This covers sessions you started yourself, not only the ones the harness started.
- **What is kept** is what you and the agents said, task notifications and messages from other sessions, the commands the agents ran, the paths of files they edited and the messages they sent to other sessions. Tool output and reasoning are not kept.
- **The store is outside the clone** (`agents-harness/recall/` under `XDG_STATE_HOME`, or `~/.local/state` when it is not set), and only the owner can read it. Nothing is sent out.
- **A session is kept for 365 days after its last addition.** In `[recall]` of `.config/agent-harness.toml`, change `keep_days`, or turn it off with `enabled = false`. Records set aside with `harness records set-aside` (`agents-harness/set-aside/`) and the records left at the former place of a moved clone are not removed after this time. Delete their directory when you do not need them.
- **Secrets you typed or pasted (such as tokens) can be kept as they are**, because they cannot be reliably recognized and removed. Turn it off in a repository where you do not want this.
- **Conversation records from before the harness can be imported with `harness recall import`.** With `--check` it shows the counts and writes nothing. Run it before Claude deletes the records.

Details: [docs/en/commands.md / recall](./docs/en/commands.md#recall).

# Getting started

It runs on Linux with glibc (WSL2 included) and on macOS on Apple Silicon, not on Intel Macs or Windows. Some features are not available on macOS. No runtime such as Node or Python is needed.

What you need depends on what you use ([docs/en/install.md / Requirements and supported environments](./docs/en/install.md#requirements-and-supported-environments)).

- Always: git and [mise](https://mise.jdx.dev/getting-started.html).
- To start several agents: tmux, tmuxp and the CLIs you start (Claude Code, Codex).
- To share work through Pull Requests: a GitHub origin and a logged-in `gh`.

Steps:

1. Install the harness CLI ([docs/en/install.md / Install the harness CLI](./docs/en/install.md#install-the-harness-cli)).
2. In a Git repository, empty or existing, run `harness init`. Documents and instructions are in English; add `--language ja` for Japanese. Run it with `--dry` first to see the files it will place.
3. Install the tools the harness uses with `mise install`. In a Rust repository, also run `harness coverage --install` ([docs/en/install.md / Install the tools](./docs/en/install.md#install-the-tools)).
4. Check with `harness doctor` that the configuration works.
5. Commit the files that `harness init` staged.
6. Start your agents. For one agent, start Claude Code in the repository. For several, push the commit and run `harness start`. Read the next section first.

Details: [docs/en/install.md / Installing the harness](./docs/en/install.md#installing-the-harness).

# What it changes, and what it does by default

- `harness init` adds hooks and permission rules to Claude Code's settings (`.claude/settings.json`) and turns auto memory off. It also changes git's `core.hooksPath`. In a repository without a license, it places a `LICENSE` that grants no rights ([The files and their roles after init](./docs/en/install.md#the-files-and-their-roles-after-init)).
- `harness start` launches Claude with arguments for the model, the effort and Remote Control (operation from claude.ai). This affects your usage ([Flags for each role](./src/agents_harness/locales/en/docs/sessions.md#flags-for-each-role)).
- `harness start` makes two Worker clones in sibling directories and copies `.env` to them, when git ignores it ([The `[session]`, `[git]` and `[launch]` sections](./src/agents_harness/locales/en/docs/configuration.md#the-session-git-and-launch-sections)).
- The dashboard that `harness start` opens sends Claude Code's authentication token to `api.anthropic.com` to read your usage. When the dashboard and `harness doctor` get the latest Release from `api.github.com`, they attach a GitHub token (`GITHUB_TOKEN`, or `gh auth token`) ([Outbound traffic](./docs/en/dashboard.md#outbound-traffic)).
- The dashboard reads with `gh`, about once a minute, the comments and reviews on Issues and pull requests of each repository that has an Organizer, and tells the Organizer what is new ([Notices and requests that watch sends](./docs/en/dashboard.md#notices-and-requests-that-watch-sends)).
- The dashboard updates an old `claude` or `codex`, and restarts sessions of this repository that run an old version and have been idle for 5 minutes ([Automatic restart of sessions that are behind](./docs/en/dashboard.md#automatic-restart-of-sessions-that-are-behind)).
- In a session of a cloud environment whose network settings you have changed, the harness starts without any harness setting, and sends the names and versions of the public tools that the harness declares to `mise-versions.jdx.dev` ([Run Workers and checks in cloud sessions](#run-workers-and-checks-in-cloud-sessions)).
- What is said in sessions and the commands that run are kept outside the clone ([Search what was said in past sessions](#search-what-was-said-in-past-sessions)).
- On a machine without mise, the harness's start script downloads and runs mise's official install script ([Requirements and supported environments](./docs/en/install.md#requirements-and-supported-environments)).

# Documents

- [docs/en/install.md / Installing the harness](./docs/en/install.md#installing-the-harness): install the CLI, add the harness to a new or existing repository, and check the result.
- [docs/en/upgrade.md / Upgrading](./docs/en/upgrade.md#upgrading): automatic and manual upgrades, seed updates, and upgrading the CLI.
- [docs/en/dashboard.md / dashboard (harness watch)](./docs/en/dashboard.md#dashboard-harness-watch): the screen and its operations, operation from a browser, and outbound traffic.
- [docs/en/commands.md / Command reference](./docs/en/commands.md#command-reference): the subcommands and the `-h` output of each.
- [docs/en/doctor.md / doctor items](./docs/en/doctor.md#doctor-items): what `harness doctor` inspects.
- [docs/development.md / ハーネスの開発](./docs/development.md#ハーネスの開発) (in Japanese): for people who develop the harness.

Apart from the documents listed here and under "When something goes wrong", the documents are mainly for agents to read.

# When something goes wrong

Report bugs, make proposals and ask questions in [GitHub Issues](https://github.com/Vaduz/agents-harness/issues), choosing a template. For now, Pull Requests from people who are not collaborators are not accepted ([CONTRIBUTING.md / Contributing](./CONTRIBUTING.md#contributing)). Do not report a vulnerability in an Issue; report it privately ([SECURITY.md / Reporting a vulnerability](./SECURITY.md#reporting-a-vulnerability)).
