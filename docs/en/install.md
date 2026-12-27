# Installing the harness

[日本語](../install.md#ハーネスのインストール)

These are the steps to start using the harness in your own repository. For an introduction to what the harness does, see
[README.md / agents-harness](../../README.md#agents-harness); for upgrading after installation,
[docs/en/upgrade.md / Upgrading](./upgrade.md#upgrading).

A repository with the harness installed (called the "installed repository" below) is prepared by applying the harness to an empty repository or an existing one.
In both cases, you first install the harness CLI and then run `harness init` inside the repository.

# Files placed in an installed repository

The harness places two kinds of files in the installed repository.

| Kind | What it holds | How it reaches the installed repository |
| --- | --- | --- |
| Harness files | bootstrap, git hooks, harness documents, skills, role prompts, wiring and so on | The installed repository pins a version, and `harness init` and `harness sync` place the files of that version. Your edits to them are reverted by the next sync |
| Template seeds | Files placed once that your repository then owns and edits (README, `AGENTS.md`, configuration template and so on) | Bundled in the harness executable. `harness init` places them the first time, and you receive updates with `harness install` or `harness template apply`. A file you have edited is not overwritten |

In a repository with the harness, a guard blocks dangerous operations before a command runs, non-blocking hooks format, lint and notify,
a runner runs the checks before a commit, and doctor inspects the whole setup. The explanation for people is in `docs/harness/overview.md`,
which `harness init` places (a bundled seed), under "What the machine blocks", "What the machine reports and runs automatically", "What runs before a commit and in CI", "What is left to AI" and "Settings".
The design and reasons that agents read are in the documents the harness delivers (under .agents/harness/docs/ in the installed repository),
and you can follow them from the table of contents of the installed repository's `AGENTS.md`.

# The files and their roles after init

When you run `harness init` in an empty repository, the following files are placed (`.git` is left out). With `--language ja` the placed paths are the same; only the language of the documents and seeds changes.
`.claude/skills` and `.codex/hooks.json` are symlinks.

```text
.
├── .agents/
│   ├── harness/
│   │   ├── bin/bootstrap
│   │   ├── docs/                 (9 files: agent-rules.md, checks.md, configuration.md, documentation.md, hooks.md,
│   │   │                          languages.md, layout.md, multi-agent.md, terms.md)
│   │   ├── githooks/            (pre-commit, commit-msg, pre-push, names-list)
│   │   ├── harness-pin.toml
│   │   ├── package.fragment.json
│   │   ├── prompts/              (organizer.md, worker.md)
│   │   └── tmuxp.yaml
│   ├── hooks.json
│   └── skills/
│       ├── _template/SKILL.md
│       ├── doc-link-audit/SKILL.md
│       ├── doc-maintenance/SKILL.md
│       ├── fix-issue/SKILL.md
│       └── tmp-workspace/SKILL.md
├── .claude/
│   ├── settings.json
│   └── skills                    → ../.agents/skills
├── .codex/
│   └── hooks.json                → ../.agents/hooks.json
├── .config/
│   ├── agent-harness-cases.toml
│   ├── agent-harness-template.toml
│   ├── agent-harness.toml
│   ├── mise/conf.d/
│   │   ├── agents-harness.toml
│   │   └── harness-tools.toml
├── .github/
│   └── workflows/
│       └── harness-checks.yml
├── docs/
│   ├── adr/                      (0001-agents-md-points-to-harness-headings.md,
│   │                              0002-permissions-live-in-the-project.md, README.md)
│   ├── harness/
│   │   └── overview.md
│   └── directories.md
├── log/.gitkeep
├── tmp/.gitkeep
├── .gitignore
├── AGENTS.md
├── CLAUDE.md
├── LICENSE
└── README.md
```

The owner column of the table is one of these three.

- harness: files the harness delivers. `harness sync` (including automatic upgrades) updates them to the pinned version. Your edits are reverted by the next sync.
- seed: files that are only placed the first time and that your repository then owns and edits. Updates do not overwrite what you changed.
- written by init: files that `harness init` writes to record the state of that repository. After that, only harness commands update them.

| Path | Role | Owner |
| --- | --- | --- |
| `.agents/harness/bin/bootstrap` | The only entry point named by the git hook, CI and the Claude Code and Codex wiring. It starts the pinned version of `harness` and passes on to the hook, check and inspection subcommands | harness |
| `.agents/harness/docs/` | The documents about the harness's design and reasons that agents read. The table of contents of `AGENTS.md` points at their headings. terms.md is the source of truth for terms and writing style, and the role prompts and the writing-style section of `AGENTS.md` point to it | harness |
| `.agents/harness/githooks/pre-commit` | When `core.hooksPath` points to this directory, git runs it before a commit. It only starts bootstrap, and the repository's pre-commit checks run | harness |
| .agents/harness/githooks/commit-msg, pre-push, names-list | In a repository with `[guard] private_names = true`, on a machine that has the list of names that must not be published, they check the commit message and the commits being pushed. names-list tells whether there is a list, and the other two and `pre-commit` read it | harness |
| .agents/harness/package.fragment.json | A fragment of the scripts that run the Node checkers. A repository that uses Node copies it by hand into the root `package.json` | harness |
| .agents/harness/harness-pin.toml | The list of files the last sync delivered and the language of the delivered documents. The next sync reads it to delete files it no longer delivers | written by init |
| `.agents/hooks.json` | The wiring of Codex hooks. It is read through the symlink `.codex/hooks.json` | harness |
| `.agents/harness/prompts/` | The role prompts of the Organizer and Workers. The tmux layout (`.agents/harness/tmuxp.yaml`) reads them as the file paths passed to the agents it starts | harness |
| `.agents/harness/tmuxp.yaml` | The tmux layout of the Organizer and the dashboard. `harness start` reads it, and the launcher opens as many Workers as `min_workers` in the configuration says. If a repository places its own `.config/tmuxp.yaml`, that one is read | harness |
| `.agents/skills/_template/`, `doc-link-audit/`, `tmp-workspace/` | A skill template, the audit of links between documents, and the skill on where to put temporary files. Agents read them when needed | harness |
| `.agents/skills/doc-maintenance/`, `fix-issue/` | Skills for writing and fixing documents and for fixing an Issue. The installed repository grows them to fit its own checks and steps | seed |
| `.claude/settings.json` | The wiring of Claude Code. The pre-execution guard, formatting right after an edit, and the processing at session start and end are started through bootstrap. Sync updates only the keys the harness owns (`hooks`, `env`, `autoMemoryEnabled`, `permissions.allow`, `permissions.deny`); the other keys belong to the installed repository. This wiring turns off Claude Code's automatic memory and the suggestion of the next prompt, and adds permission rules (allow running `harness` subcommands, deny reading `.env` files) | harness |
| `.claude/skills`, `.codex/hooks.json` | Symlinks that let Claude Code and Codex read the contents of `.agents/`, which they cannot read by themselves | harness |
| `.config/agent-harness.toml` | The settings where you write values specific to this repository. Only the hooks and checkers read it, and every line is a comment showing the default. You can write it with `harness config` | seed |
| `.config/agent-harness-cases.toml` | The guard decision table specific to this repository. `harness guard-cases` reads it | seed |
| `.config/agent-harness-template.toml` | The record of which seeds were placed at which version and which were declined. `harness install` and `harness template apply` read it to decide whether to update | written by init |
| .config/mise/conf.d/agents-harness.toml | The pin of the harness version. mise decides from it which version of `harness` to start in this repository | written by init |
| `.config/mise/conf.d/harness-tools.toml` | The declaration of the CLI tools the harness needs (linters and so on). Tools your project uses go in another file, `.config/mise.toml` | harness |
| `.github/workflows/harness-checks.yml` | The CI checks. It is started by hand, and through bootstrap it runs the sync comparison, the pre-commit checks and doctor. The harness manages its contents and the versions of the actions it uses, and sync updates it. It is at a different path from files an earlier version placed as seeds, such as `.github/workflows/checks.yml`, so it does not overwrite your repository's own CI. A repository that does not want it sets `[github] workflows = false` in the configuration (the next sync removes it) | harness |
| `docs/adr/` | The place for records (ADRs) of the decisions this repository made itself, with two records placed at the start | seed |
| `docs/harness/overview.md` | The explanation of the harness for people. It explains what the machine blocks, what runs automatically and the configuration. `README.md` leads to it. It is a unit separate from the README (harness-docs), so it is placed even in a repository that already has a README | seed |
| `docs/directories.md` | A map of what has its source of truth where. The installed repository fills it in | seed |
| `log/.gitkeep`, `tmp/.gitkeep` | Keep the places for logs and temporary files as empty directories. `.gitignore` keeps their contents out of git | seed |
| `.gitignore` | Keeps the contents of `log/` and `tmp/`, `node_modules/`, `.claude/settings.local.json`, `*.orig` and so on out of git | seed |
| `AGENTS.md` | The entry point of common instructions that agents (Claude, Codex and others) read every session. It holds no instructions, only a table of contents pointing at headings in `.agents/harness/docs/` | seed |
| `CLAUDE.md` | A single line, `@AGENTS.md`, that makes Claude read `AGENTS.md` | seed |
| `LICENSE` | The text of a Proprietary license (the owner keeps all rights and grants none). It is not placed in a repository that has an entry at the root whose name starts with a license file name (such as `LICENSE`; the source of truth is `skip_if_present` of the license unit in the bundled ledger `src/agents_harness/harness-template.toml`). Replace it with your own license | seed |
| `README.md` | A README for people. It is only three lines: a heading with the project name and a link to `docs/harness/`. The heading takes the name of the `origin` repository (or of the directory when there is no `origin`) at the time of placement. It is not placed in a repository that has an entry at the root whose name starts with a README name (such as `README.md`; the source of truth is `skip_if_present` of the readme unit in the bundled ledger `src/agents_harness/harness-template.toml`), and later updates do not touch it. A README placed by an earlier version is not made shorter | seed |

When you run `harness init` in a repository that has a `package.json`, the seeds for Node are added to the list above
(`.agents/skills/function-extraction/SKILL.md`, `.config/eslint.config.mjs`, `.config/prettier.json`, `.config/prettierignore`,
`tsconfig.json`, `bunfig.toml`; all of them owned as seeds).

This list is not the source of truth for what the harness places. The source of truth is the lists in the code: for harness files,
`src/agents_harness/harness-delivery.toml` and `crates/agents-harness/src/delivery/list.rs`; for seeds,
`src/agents_harness/harness-template.toml` and `src/agents_harness/template/`. The files placed can change as the version advances,
so check what you currently have in .agents/harness/harness-pin.toml and
`.config/agent-harness-template.toml`.

# Requirements and supported environments

The supported environments are as follows.

- Linux (x86_64, aarch64): the executable is dynamically linked to glibc and runs on Linux with glibc 2.17 or later. It does not run on Linux without glibc, such as Alpine. Linux on WSL2 counts here.
- macOS: Apple Silicon (aarch64) only. It does not run on Intel Macs. Features that read Linux's `/proc`, such as sending with `harness message` and the rows of Codex sessions, are not available ([docs/en/commands.md / message](./commands.md#message), [docs/en/commands.md / sessions](./commands.md#sessions)).
- Windows: not supported.

What you need to install first depends on the features you use.

- Always: git and [mise](https://mise.jdx.dev/getting-started.html).
- `harness start` (starting several agents): tmux (install it with your OS package manager) and [tmuxp](https://tmuxp.git-pull.com/installation/) (`mise use -g uv pipx:tmuxp`). The CLIs of the agents you start (Claude Code, Codex) are also needed. When tmux or tmuxp is not on PATH, it creates nothing, stops and prints how to install it.
- The default Pull Request flow (`harness tasks`): a GitHub origin and a logged-in `gh`. Without them, assigning and reporting tasks stop. A repository that uses the push flow chooses it with `[tasks] flow` in the configuration.

On a machine where mise is neither on PATH nor in its usual place, when the entry point of a repository with the harness
(`.agents/harness/bin/bootstrap`) is started by a command or by a hook at session start, it downloads and runs mise's official
install script (`https://mise.run`); the pre-execution guard hook does not run it. If you want to install mise by a method of your own choosing, install it first.

# Install the harness CLI

This is done once per machine, and the example below specifies v2.56.0. Because the version is given explicitly, you can install it even within 24 hours of its release.
No credentials are needed. First, turn off mise's query to the aggregator (mise-versions.jdx.dev) in mise's settings. Recent mise versions send the repository name and version
there before installing a github tool. For the mise that the harness starts, the harness passes the same setting as an environment variable.
This setting takes effect for any other mise (`mise use -g`, `mise upgrade`, or mise you type by hand in a repository).

```bash
mise settings set use_versions_host false
mise use -g github:Vaduz/agents-harness@2.56.0
```

GitHub API requests without a token are limited to 60 an hour per IP. When other people or processes on the same IP have used up the limit
and the install fails with 403 (rate limit), log in with GitHub CLI, configure mise to take that credential, and run the commands above
again.

```bash
gh auth login --hostname github.com
mise settings set github.credential_command 'gh auth token --hostname github.com'
```

# Create a new repository

1. Create an empty repository and clone it, or run `git init` in an empty directory.
2. In that directory, first print what would be written, then apply it. What is placed and the arguments are in
   [docs/en/commands.md / init](./commands.md#init) (the output of `harness init -h`).
   The language of the delivered documents, seeds and texts left in the repository is English unless you give `--language`. To create it
   in Japanese, add `--language ja` to both the `--dry` run and the applying run. The language is written in `repository` of `[language]` in the configuration,
   and it does not change when the harness's default language changes later.
   Without `--version`, `harness init` pins the latest Release and applies the seeds of that version. This is the same when the CLI you start outside a repository is old
   (the writing run installs the latest Release with mise and hands over to that executable; `--dry` installs nothing). When your settings do not use
   recently published Releases (mise's `minimum_release_age`) and the latest Release therefore looks older than the CLI you are running, it does not lower the pin but pins
   the version of the CLI you are running. When the latest Release cannot be looked up
   (for example without network access), it continues pinning the version of the CLI you are running, and puts an item saying so at the top of "next steps".
   Without mise, continuing could not install the pinned version, so it stops as before.
   To decide the version to pin yourself, add `--version <tag>`.

   ```bash
   harness init --dry
   harness init
   ```

   `harness init --dry` exits with code 1 when there is something to write and 0 when there is none (the same
   rule as `harness sync --check`). In an empty repository there is something to write, so exiting with 1 is normal. Run the two lines separately.
   If you chain them as `harness init --dry && harness init`, the second one does not run.

3. init ends by staging the files it placed and rewrote with `git add`, naming each path (it does not commit).
   "next steps" in the output says how many files were staged. Check the contents with `git diff --cached`. When staging fails
   (for example because `.git/index.lock` exists), run the `git add` line shown in "next steps".
4. Write the configuration. Every line of `.config/agent-harness.toml` is a comment, and you can write just the values you use by hand, but for the values people usually decide at installation (language, number of Workers,
   launch arguments, automatic upgrades, Worker restarts, GitHub workflows), run `harness config` in a terminal and it asks about them one at a time and writes them.
   For each key it shows the current value, the default and the meaning; an empty answer leaves it as it is, and for an answer it shows the line that will change and asks for confirmation (Y/n) before writing.
   Only the lines of the keys you answered are written; other lines do not change. For a single key, read it with `harness config get <section>.<key>` and
   write it with `harness config set <section>.<key> <value>` (with `--check` it only prints the line that would change). Usage is in
   [docs/en/commands.md / config](./commands.md#config) (the output of `harness config -h`).
5. Install the declared tools. If a tool is not installed, `harness doctor` marks C31 and C32 (and C34 too in a Rust repository) as
   `partial` and returns exit code 1. The steps are in "Install the tools".
6. Commit after you confirm that `harness check` and `harness doctor` pass. `harness doctor` passes when it ends with exit code 0.
   In a repository that has only just been initialized, items you do not use yet, such as the repository's own guard decision table (C07),
   show `missing`, but the exit code is 0.
7. Then start a Claude Code session in that directory.

# Apply to an existing repository

1. Inside the repository, first print what would be written, then apply it. What is applied and how the language is decided (`--language ja` for Japanese) are
   the same as in step 2 of "Create a new repository".

   ```bash
   harness init --dry
   harness init
   ```

   The exit code of `harness init --dry` is 1 when there is something to write and 0 when there is none (see step 2 of "Create a new repository").
   Run the two lines separately and do not chain them with `&&`.

2. For a file that matches no version of a seed, such as a README you already had, running `harness init` from a terminal
   asks how to handle each file. The choices, and what happens without a terminal (CI, agents), are in
   [docs/en/commands.md / init](./commands.md#init).
3. init ends by staging the files it placed and rewrote with `git add`, naming each path (it does not commit,
   and it does not touch changes you had staged before init). Following "next steps" in the output, either fix by hand the existing files that could not be applied
   (such as ones you skipped) and record them with `harness template apply --resolved <path>`, or decline that unit with
   `harness template apply --decline <unit>`. `harness template apply` stages, naming each path, the files it wrote and its record, and the files recorded with `--resolved`
   (it does not commit). Check what was applied before recording it. Fixing them by hand alone leaves no common base with the template,
   so the error continues until you record them.
4. Write the configuration. The steps are the same as step 4 of "Create a new repository": run `harness config` in a terminal.
5. Install the declared tools. The steps are in "Install the tools".
6. Commit after you confirm that `harness check` and `harness doctor` pass (`harness doctor` ends with exit code 0).

# Install the tools

The harness declares CLI tools such as linters in `.config/mise/conf.d/harness-tools.toml`. Right after init, some declared tools
may not be installed (mise installs are shared on a machine, so they are there if another repository installed the same version).
`harness doctor` marks items whose tools are missing as `partial` and returns exit code 1.
They are also installed at the start of a Claude Code session (→ [src/agents_harness/locales/en/docs/languages.md / Tools are installed only at the start of a session](../../src/agents_harness/locales/en/docs/languages.md#tools-are-installed-only-at-the-start-of-a-session)),
but to get doctor to pass right after init, install them by hand.

- `mise install`: installs all the tools required by the mise settings in effect in that directory. Besides the tools the harness declares
  (C31, C32), it installs the tools your repository has written in its own mise settings. To install only the tools the harness declares,
  run the `mise install <tool>` shown in the fix for C31 by `harness doctor`.
- `harness coverage --install`: in a Rust repository, installs the coverage tool (C34). In a repository without Rust,
  C34 is `skipped` and you do not need to install anything.

If `partial` remains after installing, follow the fix on the `harness doctor` line.

# Check after installation

Run `harness <subcommand>` inside the repository with the harness. Inside a repository, mise starts the version pinned
in that repository.

- `harness version`: shows the pinned version and the installed version.
- `harness doctor`: shows what takes effect and what does not, to find version mismatches and missing configuration.
  The exit code is 1 if at least one item is `defect` or `partial`, and 0 otherwise. `missing` (not used yet) is 0.

For later updates see [docs/en/upgrade.md / Upgrading](./upgrade.md#upgrading),
and for the tool that shows the state on screen see [docs/en/dashboard.md / dashboard (harness watch)](./dashboard.md#dashboard-harness-watch).
