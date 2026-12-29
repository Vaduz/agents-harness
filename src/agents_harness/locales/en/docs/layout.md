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
  `.config/agent-harness.toml` (→ [One settings file](./configuration.md#one-settings-file)).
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
  the settings.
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
  [Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).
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
  because which entries belonged to the harness is not recorded.
- The permission rules of earlier names are an exception: sync removes them ("sync が取り下げる規則" (the rules that sync withdraws)
  in docs/distribution.md of agents-harness).

# Checks and deleted files

A derived repository may delete the things copied only the first time. However, the harness documents and code
name paths inside them, so the self-checks fail in a repository that deleted them. If a check fails as a result
of deleting them as instructed, it is the check that is at fault, not the user. They are handled in the same way
as the locations of tools, described later in this section.

- The existence check of references (`harness docs`) excludes references that point to deleted things.
  The number of excluded references is shown in the summary line.
- doctor (`harness doctor`) does not fail on the deletion itself.
  It distinguishes "not placed" from "placed but the contents differ" and fails only the latter.
- In both the harness repository and a derived repository, doctor does not fail on the absence of the things copied
  only the first time and reports it as `missing`.
- The clone of a derived repository has no ledger of the seeds (`src/agents_harness/harness-template.toml` in the harness repository). doctor treats what is not in the list of delivered files as
  owned by the derived repository, and instead of failing on its absence, reports `missing` (not implemented) with a reason. As the
  fix, it shows that the file is applied with `harness template apply` (a file that the record says was applied
  and that was deleted is placed again with `--overwrite <unit>`; agents-harness's ADR 0003). The settings
  template is placed by init).

The idea that "if a check fails as a result of deleting things as instructed, the check is at fault" also applies
when doctor looks at the delivered files.

The locations of language tools may not exist in the clone of a derived repository. The checkers are in the package
and are not placed in the clone of a derived repository, and the Node settings (the lint and formatting settings,
`tsconfig.json`, and so on) are seeds of the template that a derived repository not using that language does not
place. The authoritative list of the locations is `PLACES` in crates/agents-harness/src/languages/node.rs of
agents-harness, and it is not copied into documents.

Documents name those locations in their explanations. Only the references remain in a clone without the locations,
so if their existence were required, the existence check of references would fail in that clone. If a check fails
as a result of deciding not to place them, it is the check that is at fault, not the user.

- The existence check of references (`harness docs`) excludes references that point to deleted locations. The
  number of excluded references is shown in the summary line (if they were skipped silently, it could not be read
  whether the check works or there are no references).
- The trigger is a fact of the clone, not a setting. Do not decide with the value of the language guard. The harness
  repository does not place `package.json` at the root
  (→ "ルートのディレクトリ" (the root directory) in docs/architecture.md of agents-harness), so the guard falls to disabled,
  but all the tools exist. Deciding by the setting would treat existing tools as absent, and the document checks
  would stay silent even when a checker is renamed.
- If the location remains, the requirement does not change. If a file inside is renamed while the directory
  remains, it fails as before. The requirement disappears only when the whole location is deleted.
- doctor looks at the same facts. If all the locations exist, it behaves as before; if none exist, the item is
  `skipped`; if only some are missing, it is `defect` (deleting too little or too much is a kind of breakage that
  doctor should find). A mismatch in which `[node] enabled = true` is written but the locations do not exist is
  also `defect`.

The existence check of references treats 4 kinds of things as "deleted locations", including the tool locations in
this section. All of them follow the 3 promises above (decide by the facts of the clone, show the count in the
summary line, and keep requiring existence as before if the location remains).

- The locations of language tools. The authoritative list is `PLACES` in crates/agents-harness/src/languages/node.rs of
  agents-harness.
- Seeds that the harness repository does not hold. The authoritative list is `paths` of the units in
  `src/agents_harness/harness-template.toml` (the decision is `deleted_seed` in
  crates/agents-harness/src/delivery/tree.rs of agents-harness).
- Seeds of the units this clone does not take. A seed of one unit (such as AGENTS.md) may point to a file that only another
  unit places, and a clone that declined that unit does not have the file, so its existence is not required. It applies
  only to derived repositories: of the seeds of the units declined in the record (`.config/agent-harness-template.toml`) and
  of the units whose condition for applying is not met (a README at the root, no language), those that the clone does not
  have are excluded (the decision is `places` in crates/agents-harness/src/agents/template/withheld.rs of agents-harness). A
  file the clone placed itself, and a file placed by a unit the clone does take and then deleted, are not excluded and still
  fail as before. The reason is in "A reference to a seed of a unit that is not taken does not require existence in the
  document check" in docs/decisions/docs-checks.md of agents-harness.
- The locations that the harness had in an earlier form and no longer has. The ADRs and other files of derived
  repositories name them as the form of that time, so their existence is not required. The authoritative list is
  `RETIRED_PLACES` in crates/agents-harness/src/delivery/retired.rs of agents-harness, kept fixed. It
  applies only to derived repositories (clones that have the version pin file and are not the harness repository;
  the decision is `retired_places` in the same crates/agents-harness/src/delivery/tree.rs).
  - For references written with only a file name (suffix matching with `[docs] allow_suffix_match`), only those that
    match the end of a file that existed in the removed location (`RETIRED_FILES`) are excluded. A
    directory prefix alone cannot decide whether a reference by file name points to that location. Names that were
    not there fail as before.

# How to call the subcommands

When the tools of the harness are started from outside, only subcommands of agents-harness are named.
This applies to the things copied only the first time (the README, the settings, the skills, and the CI
workflows), the git hooks, the `package.json` fragment, and the settings of the derived repository
(`[git.pre_commit] steps`). The internal locations (the structure under `src/agents_harness/`) are hidden behind
the package. How it is called depends on the PATH of the caller ("サブコマンドの実行方法" (how to run
subcommands) in docs/distribution.md of agents-harness).

```bash
# Sessions of people and agents (the PATH of mise shims or mise activate; inside the clone, the pinned version starts)
harness <subcommand>
# Hook wiring, git hooks, npm scripts, and CI steps (mise shims are not necessarily on the PATH, so the bootstrap is called by its path)
.agents/harness/bin/bootstrap <subcommand>
```

- The authoritative list of subcommands is `harness --help`, and the description of each command is shown by
  `<subcommand> --help`. It is not copied into documents.
- The only references that do not go through agents-harness are those that point to locations rather than calls
  (the source from which the fragment is copied, and the example path written in the preload of bun). They are a
  source that people copy from and a path that bun reads directly, so they cannot be replaced with subcommands.

# Which repository a command acts on

The root is decided from the clone of the target repository in one place, `find_root` in
crates/agents-harness/src/config/repo_root.rs of agents-harness, and both the tools and the hooks receive `root` from
the same file (the hook ledgers and similar go through `repo_root` in crates/agents-harness/src/hooks/util.rs). It
is decided in the following 3 steps, with the upper ones taking precedence.

- If the starting point (the cwd of the process; for `repo_root`, which the hooks use for ledgers and similar, the
  cwd in the payload) is inside the clone of `CLAUDE_PROJECT_DIR`, that directory.
- Otherwise, the first directory found by searching upward from the starting point for `.git`.
- If the starting point does not belong to any git clone, `CLAUDE_PROJECT_DIR` (if it is not set, the root is not
  decided, and the cwd is used as it is).

No argument that points to the root is added for each tool. To target another clone, it is enough to start the tool
with that clone as the cwd (`--target` of init is for passing the clone to which the harness is applied, and is
separate from this).

# Files each host reads

The actual files are placed in one location, and each host reads them through symlinks and wiring that point
there, because two copies of the same rule go out of date separately, and "blocked in Claude but not in Codex"
happens silently. The behavior of the hosts changes independently of the commits of this repository, so if
something disagrees, measure again (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Only things read from fixed locations are placed directly under `.agents/`. If they were moved, the readers could
not find them.

- `.agents/skills/`: the very location that Codex scans, and the `.claude/skills` symlink also points here
  (→ [How skills are read](#how-skills-are-read)).
- `.agents/hooks.json`: the hook wiring of Codex, which Codex reads through `.codex/hooks.json` (`.codex` is a
  real directory that holds only one symlink, to this file) (→ [How hook settings are read](#how-hook-settings-are-read)).
- Role prompts: the hosts do not read them by themselves. The launcher's layout (`.agents/harness/tmuxp.yaml`) names the
  path with `$(cat …)` and passes it to `--append-system-prompt`, so when moving the location, adjust the layout
  side.

## How skills are read

`.agents/skills` is not an arbitrary name but the location that Codex actually scans. With one set of actual files
there, Codex reads from it, and Claude Code reads the same files through a symlink. Inside a repository, Codex
looks for skills in `.agents/skills` and `.codex/skills`, and Claude Code looks in `.claude/skills` (within the range
of locations tried; Claude Code 2.1.283 and codex-cli 0.157.0, measured on 2026-09-26).

- Claude: the `skills` symlink inside the real directory `.claude/`.
- Codex: skills are read directly from `.agents/skills`.
- Symlinks are tracked by git, so they resolve as they are in a clone. A fresh clone needs no additional steps.

Do not make `.claude` itself a symlink. Claude Code itself opens the parent directory with `O_NOFOLLOW` and
`O_DIRECTORY` only when writing project settings, and refuses (`ENOTDIR`). Reading goes through realpath, so both
the skills and the hook wiring work, and only writing fails silently. It is not only saving permissions that
stops. There are other writes that go through the same check, such as writing the file for resume. How many there
are has not been confirmed, because the original observation has no recorded version of Claude Code and it has
not been measured again
(→ [Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Personal settings are not tracked. `.claude/settings.local.json` differs by environment, so it is put in
`.gitignore`.

## How hook settings are read

- Claude: `.claude/settings.json`.
  Hooks are started from the paths written in the commands of `.claude/settings.json`, and Claude Code does not
  read `.claude/hooks`. No `.claude/hooks` symlink is placed.
- Codex: for the hook wiring, Codex reads only
  `.codex/hooks.json`, so `.codex` is a real directory containing only one symlink to `.agents/hooks.json`
  (`.codex/hooks.json`). `.codex` itself is not made a symlink (the workspace-write sandbox of Codex cannot be
  built; codex-cli 0.157.1, measured on 2026-09-27).
- Host-specific wiring is not shared (the tool names in matchers differ by host).

The only content of `.codex` is the one hooks.json symlink, and what is under `.agents/` is not visible under
`.codex/`. Codex reads skills from `.agents/skills`, so `.codex/skills` is not needed.

Codex starts the wired hooks only in a clone to which trust has been granted.
When Codex is used non-interactively (`codex exec`) in a derived repository, grant trust to the hooks of that
clone with the interactive `codex` first. In an untrusted clone, the guard does not fire, and not a single
blocking rule applies. Whether `exec` starts hooks after trust is granted has not been measured (codex-cli 0.157.0,
measured on 2026-09-27).

## CLAUDE.md and AGENTS.md

`CLAUDE.md` at the root is distributed with only the line `@AGENTS.md`, so that `AGENTS.md` is reached whether or not
Claude Code reads `AGENTS.md` directly.

It is treated as a thing copied only the first time (a seed), so it is not placed again by updates in
repositories that already have the harness. A derived repository that decided not to place it can stay as it is.
Adding content to it makes `AGENTS.md` drop out, so doctor fails on that.

`CLAUDE.local.md` is not placed. Adding it as untracked personal instructions makes `AGENTS.md` drop out entirely.
This too is checked by doctor's C01. Whether a file was read appears in neither
`/memory` nor `/context`, so confirm it with the lines of the files loaded as project instructions at session
start.

The sources of these 2 points (that `AGENTS.md` drops out when `CLAUDE.md` exists, and that both are read when it
has only one line) are written separately. The former is from reading the official documentation ("When AGENTS.md
support is unavailable" and "When Claude Code reads AGENTS.md" in
[Manage Claude's memory](https://code.claude.com/docs/en/memory)) on 2026-09-19, and it has not been measured
locally. The latter was confirmed with Claude Code 2.1.278 on 2026-09-21 (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

# Writing and placing skills

- Do not keep a list. The hosts that read skills read the `description` of each SKILL.md at start, so a separate
  list would be a second place.
- When the condition for use is met, always read the body. Do not stop at the `description`.
- The actual files are placed in `src/agents_harness/skills/` in the harness repository and in `.agents/skills/`
  in a derived repository. The hosts read only the locations that can be reached from the entry symlinks
  (`.claude/skills` and `.agents/skills`), and a skill placed where it cannot be reached is never used (→
  [Files each host reads](#files-each-host-reads)).
- Write the prerequisites (that the language is needed, that GitHub is needed) in the `description` and at the
  start of the body.
- The skeleton for writing a new one and the rules for frontmatter are in "Rules for frontmatter" of the
  _template skill.
