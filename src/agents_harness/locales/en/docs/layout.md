# Where files are

This document describes the files that the harness manages and where they are stored. The harness consists of one executable (`harness`)
and the data that it bundles and distributes (the package).
The decision on what to place in the clone of a derived repository is in "派生リポジトリが持つもの" (what a derived
repository holds) in docs/distribution.md of agents-harness.

# Files the harness manages and files you manage

The files distributed to a derived repository (the bootstrap, the git hooks, the documents, the skills, the role
prompts, and the hook settings of Codex) are placed under `.agents/` ("派生リポジトリが持つもの" (what a derived repository
holds) in docs/distribution.md of agents-harness).

- The files of the harness are gathered in one directory, `.agents/`, and that is also the unit of update.
- A file that a host or a tool reads from a fixed path is placed at that path (`.claude/`, `.codex/`, `.config/mise/conf.d/`,
  `.github/workflows/`).
- `scripts/` of the derived repository belongs to the derived repository, and the harness does not change it.

The following directories exist in every repository.

- `.config/`: the directory of the settings. The repository-specific values of the hooks and the checkers are defined in
  `.config/agent-harness.toml` (→ [The settings file](./configuration.md#the-settings-file)).
- `.agents/`, `.claude/`, `.codex`: the entry points that the hosts read from fixed locations
  (→ [Files each host reads](#files-each-host-reads)).
- `log/`: logs written at run time (`agent/` holds the record of the edits of each session). The contents are gitignored,
  and only `.gitkeep` is tracked to keep the directory.
- `tmp/`: the directory for temporary work. The contents are gitignored, and only `.gitkeep` is tracked. The rules are in
  "One directory per task" of the tmp-workspace skill.

The files of a derived repository are divided into those that the harness makes match at every update and those
that the derived repository goes on editing itself.

- A derived repository receives only the files of the harness, and its settings are not overwritten.
- The list of the distributed files and the merged keys is defined in `src/agents_harness/harness-delivery.toml`, which is bundled
  with the harness. It is not copied here (→
  [Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).

There are 3 ways of dividing them.

## Distributed files

- `harness sync` makes the distributed files match the pinned version.
- The distributed files are the bootstrap, the git hooks, the documents and skills of the harness, the role prompts, the tmux
  layout, the hook settings of the hosts, the CI workflow, and so on.
- The CI workflow (`.github/workflows/harness-checks.yml`) is not distributed to a repository with `[github] workflows = false` in
  the settings, and where it has been distributed, the next `harness sync` removes it.
- A derived repository does not edit the distributed files. If they are edited, they return at the next sync.
- sync also removes from a derived repository the files that the harness no longer distributes. If they stayed, unused files would
  accumulate, and document references and doctor items would keep pointing to old files.

The skills are split into 2 groups by role.

- `tmp-workspace`, `_template`, and `doc-link-audit` describe the behavior of the harness, so their contents change when the
  harness changes.
- `doc-maintenance` and `fix-issue` are starting points that a derived repository rewrites to fit its own way of working, so
  updates do not overwrite them.

The role prompts of a derived repository are distributed files and are in `.agents/harness/prompts/`.

- The tmux layout (`.agents/harness/tmuxp.yaml`) reads the role prompts, and `harness start` also uses them to identify old clones.
- The layout is a distributed file too, so when the directory of the role prompts changes, the layout changes in the same upgrade.
- When a repository places its own layout (`.config/tmuxp.yaml`), `harness start` reads only that one.
- Its own layout belongs to the derived repository, and the repository fixes it when the directory of the role prompts changes.

## Seeds

- A seed is a file that is copied only the first time and that the derived repository goes on editing (the settings, `AGENTS.md`,
  the README, and so on).
- sync does not distribute seeds (→ [Checks and deleted files](#checks-and-deleted-files)).
- The contents of the seeds are in `src/agents_harness/template/`, which is bundled with the harness. A file there is named by the path in
  the derived repository with `.seed` appended.
- The units that are applied together and the past versions are held by `src/agents_harness/harness-template.toml`, which is bundled
  with the harness.
- Seeds are received with `harness template apply` and `harness install` (→ `harness template -h`, `harness install -h`).
- In a clone that has no record of applying, `harness install` does not apply seeds, so a person runs `harness template apply` the
  first time.
- The language of the translation that is applied follows `[language] repository` of the settings (for what happens when the language is
  changed, see
  [Settings / The display language](./configuration.md#the-display-language)).
- A copy of a seed that is no longer distributed is deleted by sync if it was not edited, and is left unchanged and listed if it was edited
  (→ `harness sync -h`).

## Files with merged keys

- `[[merge]]` of `src/agents_harness/harness-delivery.toml`, which is bundled with the harness, lists a file and the keys that the harness
  manages in it (such as `hooks` and `env` of `.claude/settings.json`).
- A key that is not listed is managed by the derived repository.

`.claude/settings.json` is handled per key because one file, and even one key, holds entries of the harness next to entries of
the derived repository. For example, `permissions.allow` holds the rules that the harness distributes and the rules that the
repository allows.

Even a key that the harness manages is not replaced as a whole but merged per entry. If it were replaced as a whole, the entries added
by the derived repository would be lost at every update.

- `hooks`: only the hooks of the harness are replaced, and hooks added by the derived repository remain. A hook of the harness is an
  entry whose command points to the bootstrap.
- `env`: only the entries that exist in the harness are overwritten, and the entries added by the derived repository remain.
- `permissions.allow` and `permissions.deny`: the entries of the harness are added, and the entries of the derived repository remain.
- `autoMemoryEnabled`: set to the value of the harness.
- An entry that the harness later removes from `env`, `permissions.allow`, or `permissions.deny` remains in the derived repository,
  because which entries belonged to the harness is not recorded. Remove it by hand.
- The permission rules of the earlier names and of the earlier bootstrap path are an exception: sync removes them ("sync が取り下げる規則" (the rules that sync withdraws)
  in docs/distribution.md of agents-harness).

# Checks and deleted files

A derived repository may delete seeds, and some things are not placed in the clone at all, such as the directories of language tools.
The documents and code of the harness refer to paths inside them. If a check fails as a result of deleting them as instructed, or of
not placing them, it is the check that is wrong, not the user. `harness docs` and `harness doctor` treat what is missing as follows.

`harness docs` (the check that references exist) does the following.

- References that point to the 5 kinds of things below that the clone does not have are excluded.
- The number of excluded references is shown in the summary line. Without it, one could not tell whether the check works or
  there are no references.
- Whether to exclude is decided by whether the clone has the file. Do not decide by the value of the language guard. Only the fifth
  kind below also requires that a setting keeps the file from being distributed.
  - The harness repository does not place `package.json` at the root (→ "ルートのディレクトリ" (the root directory) in
    docs/architecture.md of agents-harness), so the language guard is disabled there, but all the tools exist.
  - Deciding by the setting would treat existing tools as absent, and the document checks would report nothing even when a
    checker is renamed.

The 5 kinds that are excluded are the following.

- The directories of language tools.
  - The list is defined in `PLACES` in crates/agents-harness/src/languages/node.rs of agents-harness. It is not copied into documents.
  - The checkers are in the package and are not placed in the clone of a derived repository.
  - The Node settings (the lint and formatting settings, `tsconfig.json`, and so on) are seeds of the template, and a derived
    repository that does not use the language does not place them.
  - When the directory remains and a file inside it is renamed, the check fails. A reference is excluded only when the whole
    directory is deleted.
- Seeds that the harness repository does not hold, and seeds removed from the list of seeds.
  - The list of the former is defined in `paths` of the units in `src/agents_harness/harness-template.toml`, which is bundled with
    the harness (the decision is
    `deleted_seed` in crates/agents-harness/src/delivery/tree.rs of agents-harness).
  - The latter are excluded in the clone of a derived repository too.
- Seeds of the units this clone does not take (derived repositories only).
  - A seed of one unit (such as `AGENTS.md`) may point to a file that only another unit places, and a clone that declined that
    unit does not have the file.
  - Of the seeds of the units declined in the record (`.config/agent-harness-template.toml`) and of the units whose condition for
    applying is not met (a README at the root, no language), those that the clone does not have are excluded (the decision is
    `places` in crates/agents-harness/src/agents/template/withheld.rs of agents-harness).
  - A file the clone placed itself, and a file placed by a unit the clone does take and then deleted, are not excluded, and the
    check fails when they are missing.
  - The reason is in "取らない単位の seed を指す参照は文書の検査で実在を要求しない" (a reference to a seed of a unit that is not taken
    does not require existence) in docs/decisions/docs-checks.md of agents-harness.
- Directories that the harness had in an earlier layout and no longer has (derived repositories only: clones that have the version
  pin file and are not the harness repository).
  - The ADRs and other files of derived repositories refer to them as the layout of that time, so their existence is not required.
  - The list is defined in `RETIRED_PLACES` in crates/agents-harness/src/delivery/retired.rs of agents-harness (the decision is
    `retired_places` in crates/agents-harness/src/delivery/tree.rs).
  - A reference written with only a file name (suffix matching with `[docs] allow_suffix_match`) is excluded only when it matches
    the end of a file that existed in the removed directory (`RETIRED_FILES`). A directory prefix alone cannot decide whether a
    reference by file name points to that directory.
  - A name that was not there makes the check fail.
- Files that a setting keeps from being distributed (derived repositories only).
  - A clone with `[github] workflows = false` does not receive the CI workflow, but a seeded document names its path.
  - The list is defined by `[[switch]]` in `src/agents_harness/harness-delivery.toml`, which is bundled with the harness (the
    decision is `switched_off_places` in crates/agents-harness/src/delivery/tree.rs of agents-harness).
  - Only the path of that file is excluded, not its parent directory. A reference with a mistyped name, and a reference to
    another workflow, make the check fail.
  - The reason is in "設定で配布しないファイルを指す参照は文書の検査で実在を要求しない" (a reference to a file that a setting keeps
    from being distributed does not require existence) in docs/decisions/docs-checks.md of agents-harness.

`harness doctor` does the following.

- Deleting a seed is not itself a failure. "Not placed" is told apart from "placed but the contents differ", and only the latter
  fails.
- In both the harness repository and a derived repository, a missing seed is reported as `missing`.
- The clone of a derived repository has no list of the seeds (`src/agents_harness/harness-template.toml`). doctor treats what is not in
  the list of distributed files as belonging to the derived repository, and reports `missing` (not implemented) with a reason when
  it does not exist.
- As the fix, it shows that the file is applied with `harness template apply`. A file that the record says was applied and that was
  deleted is placed again with `--overwrite <unit>` (agents-harness's ADR 0003). The settings file is placed by `harness init`.
- The same principle applies when doctor looks at the distributed files: the result of an operation done as instructed is not a
  failure.
- The directories of language tools are handled as follows.
  - If all of them exist, they are checked as usual.
  - If none exist, the item is `skipped`.
  - If only some are missing, it is `defect`. Deleting too little or too much is a kind of breakage that doctor should find.
  - It is also `defect` when `[node] enabled = true` is written but the directories do not exist.

# How to call the subcommands

When a tool of the harness is started from outside, only a subcommand of agents-harness is named.

- This applies to the seeds (the README, the settings, the skills, and the CI workflows), the git hooks, the `package.json`
  fragment, and the settings of the derived repository (`[git.pre_commit] steps`).
- The internal structure (under `src/agents_harness/`) is hidden inside the package.
- How it is called depends on the PATH of the caller ("サブコマンドの実行方法" (how to run subcommands) in docs/distribution.md
  of agents-harness).

```bash
# Sessions of people and agents (the PATH of mise shims or mise activate; inside the clone, the pinned version starts)
harness <subcommand>
# Hook settings, git hooks, npm scripts, and CI steps (mise shims are not necessarily on the PATH, so the bootstrap is called by its path)
.agents/harness/bin/bootstrap <subcommand>
```

- `harness --help` shows the list of subcommands, and `<subcommand> --help` shows the description of each command. They are not
  copied into documents.
- The only references that do not name a subcommand are those that point to a location rather than call something (the source from
  which the fragment is copied, and the example path written in the preload of bun). They are a source that people copy from and a
  path that bun reads directly, so they cannot be replaced with a subcommand.

# Which repository a command acts on

The root of the target repository is decided from the target clone in one place, `find_root` in
crates/agents-harness/src/config/repo_root.rs of agents-harness.

- Both the tools and the hooks receive `root` from the same file. The record of edits of the hooks and similar go through
  `repo_root` in crates/agents-harness/src/hooks/util.rs.
- The starting point is the cwd of the process. For `repo_root`, which the hooks use for the record of edits and similar, the
  starting point is the cwd in the payload.

It is decided in the following 3 steps, with the upper ones taking precedence.

- If the starting point is inside the clone of `CLAUDE_PROJECT_DIR`, that directory.
- Otherwise, the first directory found by searching upward from the starting point for `.git`.
- If the starting point does not belong to any git clone, `CLAUDE_PROJECT_DIR`. If that is not set either, the root is not decided,
  and the cwd is used as it is.

No argument that names the root is added for each tool.

- To target another clone, start the command with that clone as the cwd.
- `--target` of `init` names the clone to which the harness is applied, and is separate from this.

# Files each host reads

The actual files are placed in one location, and each host reads them through symlinks and hook settings that point there.
With two copies of the same rule, only one of them would become old, and a state of "blocked in Claude but not in Codex" would arise
without any notice. The behavior of the hosts changes independently of the commits of this repository, so if a description and the
actual behavior differ, measure again (→
[Writing documents / State the measurement conditions of external tools](./documentation.md#state-the-measurement-conditions-of-external-tools)).

Only things read from fixed locations are placed directly under `.agents/`. If they were moved, the readers could not find them.

- `.agents/skills/`: the location that Codex scans, and the `.claude/skills` symlink also points here
  (→ [How skills are read](#how-skills-are-read)).
- `.agents/hooks.json`: the hook settings of Codex, which Codex reads through `.codex/hooks.json`. `.codex` is a real directory that
  holds only one symlink, to this file (→ [How hook settings are read](#how-hook-settings-are-read)).
- Role prompts: the hosts do not read them by themselves. The tmux layout (`.agents/harness/tmuxp.yaml`) names the path with
  `$(cat …)` and passes it to `--append-system-prompt`, so when the directory is moved, fix the layout too.

## How skills are read

`.agents/skills` is the location that Codex actually scans. With one set of actual files there, Codex reads from it, and Claude Code
reads the same files through a symlink.

- Inside a repository, Codex looks for skills in `.agents/skills` and `.codex/skills`, and Claude Code looks in `.claude/skills`
  (within the range of locations tried; Claude Code 2.1.283 and codex-cli 0.157.0, measured on 2026-09-26).
- Claude: reads through the `skills` symlink inside the real directory `.claude/`.
- Codex: reads `.agents/skills` directly.
- Symlinks are tracked by git, so they resolve as they are in a clone. A fresh clone needs no additional steps.

Do not make `.claude` itself a symlink.

- Claude Code refuses to write the project settings (`ENOTDIR`).
- Reading works, so the skills and the hooks stay in effect, and only writing fails without showing anything.
- The writes that fail include saving permissions and writing the file for resume.
- How many writes are affected has not been confirmed. The version of Claude Code that was observed was not recorded, and it has
  not been measured again (→
  [Writing documents / State the measurement conditions of external tools](./documentation.md#state-the-measurement-conditions-of-external-tools)).

Personal settings are not tracked. `.claude/settings.local.json` differs by environment, so it is put in `.gitignore`.

## How hook settings are read

- Claude: `.claude/settings.json`. Hooks are started from the paths written in the commands of this file. Claude Code does not read
  `.claude/hooks`, so no `.claude/hooks` symlink is placed.
- Codex: it reads only `.codex/hooks.json` as its hook settings. `.codex` is a real directory, and only one symlink to
  `.agents/hooks.json` (`.codex/hooks.json`) is placed inside it.
- Do not make `.codex` itself a symlink. The workspace-write sandbox of Codex cannot be built, so not a single command can run
  (codex-cli 0.157.1, measured on 2026-09-27).
- Host-specific hook settings are not shared, because the tool names in matchers differ by host.

The only content of `.codex` is the one hooks.json symlink, and what is under `.agents/` is not visible under `.codex/`. Codex reads
skills from `.agents/skills`, so `.codex/skills` is not needed.

Codex starts the hooks only in a clone to which trust has been granted.

- Codex records the trust of a hook by the path and a hash of the contents of the settings file. When the contents change, grant
  trust again.
- The non-interactive `codex exec` skips an untrusted hook without asking.
- When Codex is used non-interactively (`codex exec`) in a derived repository, grant trust to the hooks of that clone with the
  interactive `codex` first.
- In an untrusted clone the guard does not start, and not a single blocking rule applies.
- Whether `exec` starts hooks after trust is granted has not been measured (codex-cli 0.157.0, measured on 2026-09-27).

## CLAUDE.md and AGENTS.md

`CLAUDE.md` at the root is distributed with only the line `@AGENTS.md`, so that `AGENTS.md` is read whether or not Claude Code reads
`AGENTS.md` directly.

- `CLAUDE.md` is a seed, so updates do not place it again in repositories that already have the harness. A derived repository that
  decided not to place it can stay as it is.
- When there is a `CLAUDE.md` that does not load `AGENTS.md` with an `@AGENTS.md` line, `AGENTS.md` is not read, so doctor fails on
  that.
- `CLAUDE.local.md` is not placed. Adding it as untracked personal instructions can make all of `AGENTS.md` go unread.
- doctor's C01 also points out a `CLAUDE.local.md` in a clone whose `CLAUDE.md` does not load `AGENTS.md`.
- Whether a file was read appears in neither `/memory` nor `/context`, so confirm it with the lines of the files loaded as project
  instructions at session start.

That `AGENTS.md` is not read when `CLAUDE.md` exists, and that both are read when it has only one line, come from different sources.

- The former is from reading the official documentation ("When AGENTS.md support is unavailable" and "When Claude Code reads
  AGENTS.md" in [Manage Claude's memory](https://code.claude.com/docs/en/memory)) on 2026-09-19, and it has not been measured
  locally.
- The latter was confirmed with Claude Code 2.1.278 on 2026-09-21 (→
  [Writing documents / State the measurement conditions of external tools](./documentation.md#state-the-measurement-conditions-of-external-tools)).

# Writing and placing skills

- Do not make a list of skills. The hosts that read skills read the `description` of each SKILL.md at start, so a separate list
  would be a second place.
- When the condition for use is met, always read the body. Do not stop at the `description`.
- The actual files are placed in `src/agents_harness/skills/` in the harness repository and in `.agents/skills/`
  in a derived repository.
- The hosts read only the locations that can be reached from the entry-point symlinks (`.claude/skills` and `.agents/skills`). A skill
  placed where it cannot be reached is never used (→ [Files each host reads](#files-each-host-reads)).
- Write the prerequisites (that the language is needed, that GitHub is needed) in the `description` and at the start of the body.
- The template for writing a new one and the rules for frontmatter are in "Rules for frontmatter" of the _template skill.
