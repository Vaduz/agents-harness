# agents-harness

[日本語](./README.ja.md#agents-harness)

AI Agent Fleet Framework

agents-harness is a framework for running several AI agents, such as Claude Code and Codex, on one repository at the same time.

Agents make far more changes, far faster, than people do. When several of them work in parallel, you are more likely to see irreversible operations, one agent's work mixed into another's, uneven quality, and configuration that stopped working without anyone noticing. agents-harness judges each operation of an agent before it runs and blocks the dangerous ones, formats and checks automatically on every edit and commit, and inspects whether your configuration actually takes effect and whether your documents still match the code. It gives your agents separate roles, one to coordinate and others to implement, and takes work from assignment to verification through a fixed flow. You can see the state of everything on one screen, and you are told at the start of a session when a new version of the harness is out.

All of this comes in one executable, `harness`. You install it with its version pinned per repository.

# What it does

The list starts with preventing accidents by a single agent, then moves on to keeping quality, inspecting state, scaling to several agents, and running it over time.

## 1. Block dangerous operations before they run

A PreToolUse guard judges each command and file write before it runs. What it blocks are the forms of operations that have led to real accidents.

- `git add -A` and `git add .`, which stage everything, and `git commit` without a pathspec. Changes of another session are not swept in.
- `git push --force`, and operations that cannot be undone later, such as posting, publishing and deploying. These ask a person for confirmation.
- Discarding a database file, `pkill` in the same command line as other commands, and bare `npm` or `bunx`.
- Reading secret `.env` files with Claude Code's Read tool (`.env`, `.envrc` and `.env.local` at the root, and `.env.local` and `.env.*.local` in lower directories). The guard does not do this; `permissions.deny` in Claude Code's settings does.

The guard blocks the forms that tend to cause accidents. It is not a boundary against deliberate evasion. It does not see a command inside a string handed to another shell (`bash -c '...'`, `eval`), the contents of a script the agent wrote and runs, arguments that reach `xargs` through standard input (`echo . | xargs git add`), or tools the guard does not watch. A command written after a wrapper such as `timeout` or `xargs` is judged like a bare command. `cat .env` run through Bash and a `.env` in a lower directory are not stopped either, and Codex has no rule that blocks `.env`. Decide where to keep your secrets with this scope in mind (→ [src/agents_harness/locales/en/docs/hooks.md / The guard stops forms that tend to cause accidents; it is not a boundary](./src/agents_harness/locales/en/docs/hooks.md#the-guard-stops-forms-that-tend-to-cause-accidents-it-is-not-a-boundary)).

Only when a person has checked a command and allowed it, run it with `AGENT_GUARD_OK=1`. It stays on the command line, so it is not a silent bypass.

## 2. Format, lint and notify automatically

Hooks that run right after an edit and at the start and end of a session never stop the work. They only format, check and notify.

- Right after an edit, the file is formatted and its path is recorded in a per-session ledger.
- At the end of a session, only the files that session edited, as recorded in the ledger, are checked. Other sessions' edits are not pulled in.
- At the start of a session, you are told how many other sessions are running on the same machine and whether the working tree has uncommitted changes.
- The linter for shell, Python, YAML, TOML and GitHub workflow files is chosen by extension and run. Missing tools are installed with mise.

## 3. Check before commit

`harness check` runs the checks you configured before a commit. For a commit that changes only Markdown, it narrows them to the document checks. It records how long each step took, so you can find slow ones later.

- It measures test coverage and blocks the commit when the share of changed lines that tests ran is below the minimum.
- It measures code size in Rust and TypeScript (file size, function length, number of arguments) and blocks what is over the limit. Exclusions are written in the configuration with a reason.
- For Node / TypeScript, the bundled checkers find unused exports, circular imports, mocks that no longer take effect, and undeclared dependencies.

## 4. Inspect whether the configuration takes effect

`harness doctor` inspects, separately, whether the wiring, settings, hooks and checkers are *in place* and whether they *work*. Each item gets one of these states: implemented, defect (something is wrong), partial (partly implemented), missing (not implemented), disabled (turned off in the configuration) or skipped (not applicable). The exit code is 1 when there is a defect or partial item. Broken wiring does not pass silently. With `--json`, other tools can read the result. With `-v`, it prints the conditions each aspect of an item checks, one per line, with the result of each. What each item does is in [docs/en/doctor.md](./docs/en/doctor.md#doctor-items).

## 5. Keep documents from going stale

The document checkers look for links whose target does not exist, headings, gaps in the table of contents, markup, and identifiers that no longer exist. `AGENTS.md`, which agents read, stays a table of contents only, and each entry jumps straight to the section that holds the text. Numbering and listing of decision records (ADRs) are checked too. You can look up past decisions and rules with `harness doc-search <word>`. It returns the sections of tracked documents, in order of how well they match the query, with their location and heading. For Japanese documents you can also choose morphological analysis (Sudachi) in the configuration (→ [docs/en/commands.md / doc-search](./docs/en/commands.md#doc-search)).

## 6. Run one repository with several agents

You keep one agent per clone, split into the Organizer, which creates Issues and reviews Pull Requests, and Workers, which implement them. `harness start` prepares the clones and the tmux layout and starts each agent with its role prompt. After you upgrade the harness or close an Issue, `harness restart` restarts the pane.

The Organizer can list, add and remove Worker panes with `list`, `add` and `remove` of `harness workers`, within the minimum and maximum you set (→ [docs/en/commands.md / workers](./docs/en/commands.md#workers)). Untracked configuration files named in `worker_copy_files` of `[launch]` (by default `.env`) are copied from the Organizer's clone to a Worker's clone when the Organizer opens or restarts that Worker's pane. A file is not copied when git does not ignore its destination (→ [src/agents_harness/locales/en/docs/configuration.md / Sessions and the checks before a commit](./src/agents_harness/locales/en/docs/configuration.md#sessions-and-the-checks-before-a-commit)).

The GitHub origin holds main, Issues and Pull Requests. On your machine, each agent has its own clone, and no two agents share a working tree. The harness delivers the same guard, hooks, doctor and documents to every clone.

```mermaid
flowchart TB
  origin["GitHub (origin)<br/>main, Issues, Pull Requests"]
  subgraph machine["Your machine"]
    c1["clone: myrepo<br/>Organizer (claude)"]
    c2["clone: myrepo2<br/>Worker 2 (claude or codex)"]
    c3["clone: myrepo3<br/>Worker 3 (claude or codex)"]
  end
  hn["What the harness delivers to each clone<br/>guard, hooks<br/>doctor, documents"]
  c1 <-->|"create Issues<br/>review and merge PRs"| origin
  c2 <-->|"push branches<br/>open PRs"| origin
  c3 <-->|"push branches<br/>open PRs"| origin
  hn -.-> machine
```

You talk only to the Organizer. The Organizer creates Issues and assigns them to Workers, reviews and merges each Worker's Pull Request, and then reports to you. When a Worker is unsure, its question also goes to the Organizer, who decides whether you need to be asked.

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
  Note over U,W: you never deal with a Worker directly
```

This is the default flow (the Pull Request form). You can also choose a form in which Workers push straight to the default branch (→ [src/agents_harness/locales/en/docs/configuration.md / The flow of the work is chosen in [tasks]](./src/agents_harness/locales/en/docs/configuration.md#the-flow-of-the-work-is-chosen-in-tasks)).

### Operating the tmux session from a browser

Claude panes can be operated from claude.ai/code or a phone through Remote Control, but Codex panes, the dashboard (the `watch` window) and tmux as a whole can be operated only from a terminal on that machine. `harness start --web` adds to the repository's tmux session a window `web` that runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the session, so you can operate the whole of tmux from a browser.

```bash
harness start --web          # create the session if there is none, add the ttyd window and attach
harness start --web --check  # only print the window to add, how to get ttyd, the port and the start line
```

- If the session already exists, the `web` window is added when it is missing (not when it is there). Closing the window or ending the session ends ttyd.
- ttyd listens only inside that machine (`127.0.0.1`). The port is `web_port` in `[launch]` of the configuration (7681 by default). If you use `--web` in several repositories, change it for each one. If another process uses the port, the command prints the reason and stops without touching that process.
- There is no authentication. ttyd listens only inside the machine, but other users of the same machine who open it can also operate every pane of the session. Setting up `tailscale serve` as below gives the same access to the devices in your tailnet.
- Input from the browser is allowed, and a WebSocket from another origin is refused. A client attached from a browser does not affect the window size, so operating from a phone does not change the display on your PC.
- If ttyd is not installed, the harness installs the version it has decided on with mise (it does not write a mise configuration file). Without mise, it prints how to install it and stops.

To open it from another device (such as a phone), set up `tailscale serve` once on that machine. The harness does not set it up. Because ttyd listens only on `127.0.0.1`, you publish it to the devices in your tailnet (your Tailscale network) as a TCP forward that terminates TLS.

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # set it up (7681 is the value of web_port)
tailscale serve status                                                      # show the setting
tailscale serve reset                                                       # remove all settings
```

Setting it up needs root. On a machine with Tailscale 1.104.4, `tailscale serve --bg --https=8443 http://127.0.0.1:7681` run by an ordinary user exited with code 1 and "Access denied: serve config denied", and nothing was set (2026-11-03). The example above is the form run with `sudo`. If you run `sudo tailscale set --operator=$USER` once, you can set it up without `sudo` from then on.

The `--tls-terminated-tcp` form above was measured with Tailscale 1.104.4 (2026-11-03). After setting it up, `https://<tailnet name>:8443/` returned 200, and a WebSocket to ttyd (`/ws`) was accepted with 101 when its Origin was `https://<tailnet name>:8443`. A connection whose Origin had no port, another origin, or no Origin was closed without a response. Whether ttyd's origin check passes with the `--https=8443 http://127.0.0.1:7681` form has not been measured.

After setting it up, open `https://<tailnet name of this machine>:8443/` in a browser on the other device. `tailscale status` shows the tailnet name. Do not use `tailscale funnel`, because it publishes to the internet outside your tailnet.

## 7. See the state on one screen

`harness watch` shows the agent sessions running on this machine, usage quotas, CLI versions, service status and ssh-agent on one screen. You notice before you use up a quota, and you can restart panes and dev servers from the screen.

Below is an example of the `harness watch` screen. The names, plans and values are made up, and part of the event log is omitted. The text is what the English display shows.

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

The whole display and how to use it are in [docs/en/dashboard.md / dashboard (harness watch)](./docs/en/dashboard.md#dashboard-harness-watch).

## 8. Receive new versions

A repository that uses the harness pins its version in one line. When a new Release is out, you are told at the start of a Claude session. With the default Pull Request flow you are only told, and nothing is rewritten. The Organizer (or the owner, in a repository without one) takes it in on a branch and brings it in with a Pull Request. In a repository that uses the push flow, the harness upgrades itself and commits only the files that changed. For seed files, which your repository owns and edits, such as the README, `AGENTS.md` and the configuration template, you can receive the changes of a new version with a three-way merge that keeps your edits. The steps are in [docs/en/upgrade.md / Upgrading](./docs/en/upgrade.md#upgrading).

## 9. Find what was said in past sessions

Hooks keep what was said in agent sessions, and the commands the agents typed, outside the clone. Claude deletes conversation records older than 30 days, but the kept copy stays, so you can later find "what did we say then, and what did we run?" with `harness recall`.

```bash
harness recall search tmux --role worker --since 2026-11-01   # items that contain all words, newest first
harness recall show claude-0a1b2c3d                           # one session in time order
harness recall list                                           # the kept sessions and the state of the store
```

- **It keeps them by default.** What is kept is the text of what people and agents said, and the commands the agents typed. Tool output and reasoning are not kept. Long text is cut at 4000 bytes. Not only sessions the harness started but also sessions you started by hand, with no role, are included.
- **The store is outside the clone** (`agents-harness/recall/` under `XDG_STATE_HOME`), and only the owner can read it. Nothing is sent outside.
- **Items are kept for 365 days** (counted from the last addition). In `[recall]` of `.config/agent-harness.toml`, you can change `keep_days` or turn it off with `enabled = false`.
- **Secrets you typed or pasted (such as tokens) can end up in it as they are.** They cannot be reliably told apart and removed, so this is not attempted. Turn it off for a repository where you do not want this.
- **Older conversation records can be imported once, by hand.** `harness recall import --check` only counts the sessions and items that would be imported (it writes nothing), and `harness recall import` imports them. It covers the records of sessions that ran in clones of the repository you run it in, so run it before Claude deletes them. Records older than the retention period are not imported. Running it twice does not add the same item again.
- Filtering (by period, role, clone, Issue, agent and speaker) and `--all`, which includes other repositories, are in [docs/en/commands.md / recall](./docs/en/commands.md#recall).

# Getting started

The harness is distributed as one executable, `harness`, with the data it delivers bundled in it. It needs no runtime such as Node or Python. It runs on glibc Linux (including WSL2) and on macOS on Apple Silicon. It does not run on Intel Macs or Windows. Some features are not available on macOS.

You need the following (details in [docs/en/install.md / Requirements and supported environments](./docs/en/install.md#requirements-and-supported-environments)).

- Always: [mise](https://mise.jdx.dev/getting-started.html).
- To start several agents (`harness start`): tmux, tmuxp, and the CLIs you start (Claude Code, Codex).
- To hand off work with the default Pull Request flow: a GitHub origin and a logged-in `gh`.

1. Install the harness CLI ([docs/en/install.md / Install the harness CLI](./docs/en/install.md#install-the-harness-cli)).
2. In an empty or existing repository, run `harness init`.
3. Check with `harness doctor` that the configuration takes effect.

```bash
harness init
harness doctor
```

The commands and cautions are in [docs/en/install.md / Installing the harness](./docs/en/install.md#installing-the-harness), and the files placed by `harness init` and what they do are in [docs/en/install.md / The files and their roles after init](./docs/en/install.md#the-files-and-their-roles-after-init). The display language can be English or Japanese.

# Defaults you should know

- The arguments of the Claude that `harness start` launches set the model, effort and Remote Control (operation from claude.ai). This affects your usage ([How sessions are started](./src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started)).
- The dashboard that `harness start` opens sends Claude Code's authentication token to `api.anthropic.com` to read your usage. When the dashboard and `harness doctor` ask `api.github.com` for the latest Release, they attach a GitHub token (`GITHUB_TOKEN`, or `gh auth token` when it is not set) ([docs/en/dashboard.md / Outbound traffic](./docs/en/dashboard.md#outbound-traffic)).
- The dashboard updates an old `claude` or `codex`, and restarts idle sessions of this repository that run an old version ([docs/en/dashboard.md / Keys and operations](./docs/en/dashboard.md#keys-and-operations)).
- `harness start` creates several Worker clones in sibling directories and copies `.env` to them ([Sessions and the checks before a commit](./src/agents_harness/locales/en/docs/configuration.md#sessions-and-the-checks-before-a-commit)).
- `harness init` changes Claude Code's settings, and places a `LICENSE` that grants no rights in a repository that has no license ([The files and their roles after init](./docs/en/install.md#the-files-and-their-roles-after-init)).
- On a machine without mise, the harness entry point downloads and runs mise's official install script ([Requirements and supported environments](./docs/en/install.md#requirements-and-supported-environments)).

# When something goes wrong

Report bugs, make proposals and ask questions in [GitHub Issues](https://github.com/Vaduz/agents-harness/issues), choosing a template. For the time being, Pull Requests from people who are not collaborators are not accepted (→ [CONTRIBUTING.md / Contributing](./CONTRIBUTING.md#contributing)). Do not report a vulnerability in an Issue; report it privately (→ [SECURITY.md / Reporting a vulnerability](./SECURITY.md#reporting-a-vulnerability)).

# Documents

- [docs/en/install.md / Installing the harness](./docs/en/install.md#installing-the-harness): install the CLI, create a new repository, apply it to an existing one, install the tools, and check the result.
- [docs/en/upgrade.md / Upgrading](./docs/en/upgrade.md#upgrading): what to read before upgrading, automatic upgrades, upgrading at once, updating seeds, and upgrading the CLI.
- [docs/en/dashboard.md / dashboard (harness watch)](./docs/en/dashboard.md#dashboard-harness-watch): usage, what you see, keys and operations, groups of clones, and outbound traffic.
- [docs/en/commands.md / Command reference](./docs/en/commands.md#command-reference): the list of harness subcommands and the `-h` output of each (a generated document).
- [docs/en/doctor.md / doctor items](./docs/en/doctor.md#doctor-items): what each item run by `harness doctor` does, what its three aspects check and the conditions for each state.
- [docs/development.md / ハーネスの開発](./docs/development.md#ハーネスの開発) (in Japanese): steps for people who develop the harness itself.

Apart from the documents listed here and under "When something goes wrong", the documents are written on the assumption that agents read them.

# License

Apache-2.0 ([LICENSE](./LICENSE)). The archive of each Release contains the license (LICENSE) and the notices of the bundled third-party components (THIRD-PARTY-LICENSES.txt and RUST-STD-COPYRIGHT.html).
