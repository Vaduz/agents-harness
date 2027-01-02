# Installing the harness

[日本語](../install.md#ハーネスのインストール)

These are the steps to start using the harness in your own repository. The features of the harness are introduced in
[README.md / agents-harness](../../README.md#agents-harness). For upgrading after installation, see
[docs/en/upgrade.md / Upgrading](./upgrade.md#upgrading).

You can install the harness into an empty repository or an existing one. In both cases, you first install the harness CLI
and then run `harness init` inside the repository. Below, a repository with the harness installed is called the "installed repository".

# Files placed in an installed repository

The harness places two kinds of files in the installed repository.

| Kind | What it contains | Distribution and updates |
| --- | --- | --- |
| Harness files | bootstrap, git hooks, harness documents, skills, the prompts of each role, hook settings and so on | The installed repository pins a version, and `harness init` and `harness sync` place the files of that version. Your edits to them are reverted by the next sync |
| Seeds | Files placed once at the start that your repository then edits (README, `AGENTS.md`, configuration template and so on) | Bundled in the harness executable. `harness init` places them the first time, and you receive updates with `harness install` or `harness template apply`. A file you have edited is not overwritten |

What is blocked and what runs automatically in an installed repository is explained in `docs/harness/overview.md`, which `harness init` places.
The documents on design and reasons that agents read are placed in `.agents/harness/docs/` and are linked from the table of contents of `AGENTS.md`.

# The files and their roles after init

When you run `harness init` in an empty repository, the following files are placed (`.git` is left out). With `--language ja` the paths are the same; only the language of the documents and seeds changes.
`.claude/skills` and `.codex/hooks.json` are symlinks.

```text
.
├── .agents/
│   ├── harness/
│   │   ├── bin/bootstrap
│   │   ├── docs/                 (the harness documents that agents read)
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
│   └── mise/conf.d/
│       ├── agents-harness.toml
│       └── harness-tools.toml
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

- harness: files the harness distributes. `harness sync` (including automatic upgrades) updates them to the content of the pinned version. Your edits are reverted by the next sync.
- seed: files placed once at the start that your repository then edits. Updates do not overwrite what you edited.
- written by init: files that `harness init` writes to record the state of that repository. After that, only harness commands update them.

| Path | Role | Owner |
| --- | --- | --- |
| `.agents/harness/bin/bootstrap` | The only entry point called by the git hook, CI and the hook settings of Claude Code and Codex. It starts the pinned version of `harness` and passes it the subcommand | harness |
| `.agents/harness/docs/` | The documents on the design and reasons of the harness that agents read. The table of contents of `AGENTS.md` links to their headings. terms.md defines the terms and writing style, and the prompts and the writing-style section of `AGENTS.md` refer to it | harness |
| `.agents/harness/githooks/pre-commit` | When `core.hooksPath` points to this directory, git runs it before a commit. It starts bootstrap, which runs the repository's pre-commit checks | harness |
| .agents/harness/githooks/commit-msg, pre-push, names-list | In a repository with `[guard] private_names = true`, on a machine that has the list of names that must not be published, they check the commit message and the commits being pushed. names-list is the file that tells whether there is a list, and the other two and `pre-commit` read it | harness |
| .agents/harness/package.fragment.json | A fragment of the scripts that run the Node checkers. A repository that uses Node copies it by hand into the root `package.json` | harness |
| .agents/harness/harness-pin.toml | The list of files the last sync distributed and the language of the distributed documents. The next sync reads it to delete files it no longer distributes | written by init |
| `.agents/hooks.json` | The hook settings of Codex. Codex reads them from the symlink `.codex/hooks.json` | harness |
| `.agents/harness/prompts/` | The prompts of the Organizer and Workers. The tmux layout (`.agents/harness/tmuxp.yaml`) names them as the files passed to the agents it starts | harness |
| `.agents/harness/tmuxp.yaml` | The tmux layout of the Organizer and the dashboard. `harness start` reads it. `harness start` opens as many Worker panes as `[launch] min_workers` in the configuration says. If the repository has `.config/tmuxp.yaml`, that one is read | harness |
| `.agents/skills/_template/`, `doc-link-audit/`, `tmp-workspace/` | A skill template, the audit of links between documents, and the skill on where to put temporary files. Agents read them when needed | harness |
| `.agents/skills/doc-maintenance/`, `fix-issue/` | Skills for writing and fixing documents and for fixing an Issue. The installed repository edits them to fit its own checks and steps | seed |
| `.claude/settings.json` | The hook settings of Claude Code. The guard before execution, formatting right after an edit, and the processing at the start of a session and at the end of a turn are started through bootstrap. Sync updates only the keys the harness manages (`hooks`, `env`, `autoMemoryEnabled`, `permissions.allow`, `permissions.deny`) and does not change other keys. These settings turn off Claude Code's automatic memory and the suggestion of the next prompt. They also add permission rules that allow some `harness` subcommands to run and deny reading secret files such as `.env` | harness |
| `.claude/skills`, `.codex/hooks.json` | Symlinks that let Claude Code and Codex read the contents of `.agents/` | harness |
| `.config/agent-harness.toml` | The settings where you write values specific to this repository. The hooks, the checkers and the `harness` commands read it. All lines except `repository` of `[language]` are comments that show the defaults. You can write it with `harness config` | seed |
| `.config/agent-harness-cases.toml` | The guard table tests specific to this repository. `harness guard-cases` reads them | seed |
| `.config/agent-harness-template.toml` | The record of which seeds were placed at which version and which were declined. `harness install` and `harness template apply` read it to decide whether to update | written by init |
| .config/mise/conf.d/agents-harness.toml | The pin of the harness version. mise decides from it which version of `harness` to start in this repository | written by init |
| `.config/mise/conf.d/harness-tools.toml` | The declaration of the CLI tools the harness needs (linters and so on). Tools your project uses go in another file, `.config/mise.toml` | harness |
| `.github/workflows/harness-checks.yml` | The CI checks. It is started by hand, and through bootstrap it checks that the distributed files match the version, runs the pre-commit checks and runs doctor. The harness manages its contents and the versions of the actions it uses, and sync updates it. It is at a different path from files an earlier version placed as seeds (such as `.github/workflows/checks.yml`) and from your own CI, so it does not overwrite them. If you do not want it, set `[github] workflows = false` in the configuration (the next sync deletes it) | harness |
| `docs/adr/` | The directory for records (ADRs) of the decisions this repository made itself, with two records placed at the start | seed |
| `docs/harness/overview.md` | The explanation of the harness for its users. `README.md` links to it. It is a unit separate from the README (harness-docs), so it is placed even in a repository that has a README | seed |
| `docs/directories.md` | A list of which definition is where. The installed repository fills it in | seed |
| `log/.gitkeep`, `tmp/.gitkeep` | Keep the directories for logs and temporary files in git while empty. `.gitignore` ignores their contents | seed |
| `.gitignore` | Keeps the contents of `log/` and `tmp/`, `node_modules/`, secret files such as `.env`, `.claude/settings.local.json`, `*.orig` and so on out of git | seed |
| `AGENTS.md` | The entry point of the common instructions that agents (Claude, Codex and others) read every session. It holds no instructions, only a table of contents of headings in `.agents/harness/docs/` | seed |
| `CLAUDE.md` | A single line, `@AGENTS.md`, that makes Claude read `AGENTS.md` | seed |
| `LICENSE` | The text of a Proprietary license (the owner keeps all rights and grants none). It is not placed in a repository that has an entry at the root whose name starts with a license file name (such as `LICENSE`). The file names are defined in `skip_if_present` of the license unit in the bundled `src/agents_harness/harness-template.toml`. Replace it with your own license | seed |
| `README.md` | A README for people. It is only three lines: a heading with the project name and a link to `docs/harness/`. The heading takes the name of the `origin` repository (or of the directory when there is no `origin`). It is not placed in a repository that has an entry at the root whose name starts with a README file name (such as `README.md`), and updates after placement do not change it. The file names are defined in `skip_if_present` of the readme unit in the same file. A README placed by an earlier version is not made shorter | seed |

When you run `harness init` in a repository that has a `package.json`, the seeds for Node are also placed
(`.agents/skills/function-extraction/SKILL.md`, `.config/eslint.config.mjs`, `.config/prettier.json`, `.config/prettierignore`,
`tsconfig.json`, `bunfig.toml`; all of them are seeds).

The files to be placed are defined in the code. Harness files are in `src/agents_harness/harness-delivery.toml` and
`crates/agents-harness/src/delivery/list.rs`, and seeds are in `src/agents_harness/harness-template.toml` and
`src/agents_harness/template/`. The files placed can change between versions, so check what you currently have in
.agents/harness/harness-pin.toml and `.config/agent-harness-template.toml`.

# Requirements and supported environments

The supported environments are as follows.

- Linux (x86_64, aarch64): the executable is dynamically linked to glibc and runs on Linux with glibc 2.17 or later. It does not run on Linux without glibc, such as Alpine. Linux on WSL2 is included.
- macOS: Apple Silicon (aarch64) only. It does not run on Intel Macs. Features that read Linux's `/proc` are not available. Sending with `harness message` and showing Codex sessions are such features ([docs/en/commands.md / message](./commands.md#message), [docs/en/commands.md / sessions](./commands.md#sessions)).
- Windows: not supported.

What you need to install first depends on the features you use.

- Always: git and [mise](https://mise.jdx.dev/getting-started.html).
- `harness start` (starting several agents): tmux (install it with your OS package manager) and [tmuxp](https://tmuxp.git-pull.com/installation/) (`mise use -g uv pipx:tmuxp`). The CLIs of the agents you start (Claude Code, Codex) are also needed. When tmux or tmuxp is not on PATH, it creates nothing, exits and shows how to install it.
- The default Pull Request flow (`harness tasks`): a GitHub origin and a logged-in `gh`. Without either, you cannot assign or report tasks. A repository that uses the push flow says so with `[tasks] flow` in the configuration.

On a machine where mise is neither on PATH nor in its default install location, when a command or a hook at the start of a session
starts `.agents/harness/bin/bootstrap` of an installed repository, it downloads and runs mise's official install script (`https://mise.run`).
The guard hook before execution does not run it. To install mise by a method of your own choosing, install it first.

# Install the harness CLI

You install it once per machine. The example below specifies v3.3.1. With a version specified, you can also install a
Release that is less than 24 hours old. No credentials are needed.

First, in mise's settings, turn off the feature that makes mise send requests to mise-versions.jdx.dev. Recent mise versions
send the repository name and version to that server before installing a tool hosted on GitHub. For the mise that the harness
starts, the harness passes the same setting as an environment variable. The setting below applies to the mise you run
yourself (`mise use -g`, `mise upgrade` and so on).
Sessions of Claude Code on the web are the exception. The harness cannot be fetched from the GitHub API there, so the
names and versions of the public tools the harness declares (the harness itself, linters and so on), and no others, are
sent to that server (see
[docs/distribution.md / クラウドのセッション](../distribution.md#クラウドのセッション), in Japanese). In such a session the
harness writes the setting below itself, so you do not run it. Because of that, a plain `mise install` in the shell of the
session cannot install the tools that use the GitHub API. Setting `MISE_USE_VERSIONS_HOST=true` in the environment
variables of the environment makes them install, but then the mise of that shell sends the server the name of every tool
the repository declares, private ones included. To send the name of one public tool only, run
`MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <tool>@<version>`. With the default network
settings of a cloud environment the harness cannot start: set the network access to Full, or allow the hosts listed in
that section.

```bash
mise settings set use_versions_host false
mise use -g github:Vaduz/agents-harness@3.3.1
```

GitHub API requests without a token are limited to 60 an hour per IP. When other users or processes on the same IP have used up
the limit and the install fails with 403 (rate limit), log in with GitHub CLI, configure mise to use that credential, and run
the commands above again.

```bash
gh auth login --hostname github.com
mise settings set github.credential_command 'gh auth token --hostname github.com'
```

# Create a new repository

1. Create an empty repository and clone it, or run `git init` in an empty directory.
2. In that directory, check what would be written and then run `harness init`.

   ```bash
   harness init --dry
   harness init
   ```

   - Run the two lines separately. `--dry` writes nothing and exits with code 1 when there is something to write and 0 when there is none. In an empty repository 1 is normal, so if you chain them with `&&`, the second one does not run.
   - A run without `--dry` exits with code 0 when everything could be applied, and with 1 when some files could not be applied.
   - The language of the documents, seeds and texts left in the repository is English unless you give `--language`. For Japanese, add `--language ja` to both runs. The language is written in `[language] repository` in the configuration and does not change when the harness's default language changes later.
   - Without `--version`, it pins the latest Release and applies the seeds of that version. This is the same when the CLI you installed is old. To choose the version to pin, add `--version <tag>`.
   - When the latest Release cannot be looked up (for example without network access), it continues by pinning the version of the CLI you ran, and says so at the top of "next steps".
   - Without mise, it writes nothing and exits.

   The arguments and how other cases are handled are in [docs/en/commands.md / init](./commands.md#init) (the output of `harness init -h`).

3. `init` stages the files it placed and rewrote with `git add`, naming their paths. It does not commit.
   "next steps" in the output says how many files were staged. Check the contents with `git diff --cached`.
   When staging fails (for example because `.git/index.lock` exists), run the `git add` line shown in "next steps".
4. Write the configuration. When you run `harness config` in a terminal, it asks one at a time about the keys usually decided at
   installation (language, number of Workers, launch arguments, automatic upgrades, Worker restarts, GitHub workflows and so on).
   - For each key it shows the current value, the default and the meaning. If you enter nothing, the current value stays.
   - It shows the lines that will change and asks for confirmation (Y/n) before writing. Only the lines of the keys you answered are written; other lines do not change.
   - For a single key, read it with `harness config get <section>.<key>` and write it with `harness config set <section>.<key> <value>`. With `--check` it only shows the lines that would change and writes nothing.
   - You can also edit `.config/agent-harness.toml` directly. Write only the lines of the values you use.
   - Guard rules whose targets differ from repository to repository (the confirmation before posting, publishing and deploying scripts, the protection of database files and so on) do not apply until you write values under `[guard]` in the same file. The questions of `harness config` do not include them.

   Usage is in [docs/en/commands.md / config](./commands.md#config) (the output of `harness config -h`).

5. Install the declared tools (→ [Install the tools](#install-the-tools)).
6. Commit after you confirm that `harness check` and `harness doctor` exit with code 0. What you wrote with `harness config` and
   files you edited by hand are not staged, so run `git add` before you commit.
   In a repository that has only just been initialized, items you do not use yet, such as the repository's own guard table tests (C07),
   show `missing`. `missing` does not make the exit code 1.
7. Start a Claude Code session in that directory.

# Apply to an existing repository

1. Inside the repository, check what would be written and then run it. The exit codes, the language (`--language ja` for Japanese)
   and the version to pin are the same as in step 2 of [Create a new repository](#create-a-new-repository).

   ```bash
   harness init --dry
   harness init
   ```

   In these cases `init` writes nothing and exits with code 1.

   - `.gitignore` ignores files the harness places, such as the hook settings or prompts. It shows which line ignores which file and how to fix it. When run from a terminal, it asks whether it may fix those lines.
   - There is a configuration (`.config/agent-harness.toml`) and `--language` differs from its language.

2. A file that matches no version of a seed (such as an `AGENTS.md` or `.gitignore` you already had) cannot be applied as it is.
   - When run from a terminal, it asks for each file whether to overwrite, merge or skip. When overwrite or merge rewrites a file, the original is kept next to it as `<name>.orig`.
   - Without a terminal (CI, agents), it skips without asking.
   - A skipped file, and a file whose merge conflicted, is not changed. A file to compare with is written to `…-harness-seed-merge/` under `tmp/`, and `init` exits with code 1. The other files are applied.
   - A README and a LICENSE you already had are left as they are, without asking.

   The choices are described in [docs/en/commands.md / init](./commands.md#init).

3. `init` stages the files it placed and rewrote with `git add`, naming their paths. It does not commit.
   It does not touch changes you had staged before `init`. When `.claude/settings.json` has uncommitted edits,
   those edits are included when `init` adds the hook settings and stages the file.
4. Depending on the files you already had, `harness doctor` exits with code 1. Handle the cases that apply by hand.
   - If you keep your own `.gitignore` (skipped, conflicted, or its unit declined) and it does not ignore the contents of `log/` and `tmp/`, add the four lines `log/*`, `!log/.gitkeep`, `tmp/*` and `!tmp/.gitkeep`.
   - If your own documents do not follow the harness's rules for documents (C21 and T06 of doctor), "next steps" of `init` shows the number of findings, how to fix them and how to stop the check.
     `init` does not stop any check on its own. To see this later, read "Next step" of C21 and T06 in `harness doctor`.
     While findings remain, CI fails, because the CI workflow the harness places runs `harness doctor` too.
5. Do one of the following with the files that could not be applied. "next steps" shows the same steps.
   - Fix the file by hand and then record it with `harness template apply --resolved <path>`. Fixing it alone leaves no common base with the template, so the error continues until you record it.
   - Decline the unit with `harness template apply --decline <unit>`.

   `harness template apply` stages the files and the record it wrote, and the files recorded with `--resolved`, with `git add`, naming their paths. It does not commit.
6. Write the configuration. The steps are the same as step 4 of [Create a new repository](#create-a-new-repository).
7. Install the declared tools (→ [Install the tools](#install-the-tools)).
8. Confirm that `harness check` and `harness doctor` exit with code 0.
9. What you wrote with `harness config` and files you edited by hand may not be staged. Check with `git status`, run `git add`, and then commit.

# Install the tools

The harness declares CLI tools such as linters in `.config/mise/conf.d/harness-tools.toml`. Right after `init`, the declared
tools may not be installed. mise installs are shared on a machine, so they can be used if another repository installed the
same version. `harness doctor` shows items whose tools are missing as `partial` and exits with code 1. These are C31 and C32,
and C34 in a Rust repository.

The tools are also installed at the start of a Claude Code session (→
[src/agents_harness/locales/en/docs/languages.md / Installing the tools](../../src/agents_harness/locales/en/docs/languages.md#installing-the-tools)).
To get `harness doctor` to pass right after `init`, install them with the following commands.

- `mise install`: installs all the tools in the mise settings that apply to that directory. Besides the tools the harness declares
  (C31, C32), it installs the tools your repository wrote in its mise settings. To install only the tools the harness declares,
  run the `mise install <tool>` shown in "Next step" of C31 by `harness doctor`.
- `harness coverage --install`: in a Rust repository, installs the coverage tool (C34). In a repository without Rust,
  C34 is `skipped` and you do not need to install anything.

If `partial` remains after installing, follow "Next step" of `harness doctor`.

# Check after installation

Run `harness <subcommand>` inside the installed repository. Inside a repository, mise starts the version pinned in that repository.

- `harness version`: checks the pinned version and the installed version.
- `harness doctor`: checks which items are in effect and which are not, to find version mismatches and missing configuration.
  It exits with code 1 if at least one item is `defect` or `partial`, and with 0 otherwise. `missing` (not used yet) is 0.

For later updates see [docs/en/upgrade.md / Upgrading](./upgrade.md#upgrading),
and for the dashboard that shows the state of the agents on screen see [docs/en/dashboard.md / dashboard (harness watch)](./dashboard.md#dashboard-harness-watch).
