# Where files are

What the harness holds and where it places it. The harness consists of one executable (`harness`) and the data
that it bundles and delivers (the package).
The decision on what to place in the clone of a derived repository is in "派生リポジトリが持つもの" (what a derived
repository holds) in docs/distribution.md of agents-harness.

# Files the harness manages and files you manage

In the clone of a derived repository, what the harness brings in is confined to one directory, `.agents/`.
`scripts/` of the derived repository belongs to the derived repository, and the harness does not touch it. The
unit of update is also the single `.agents/`.
The files delivered to a derived repository (the bootstrap, the git hooks, the documents, the skills, the role
prompts, and the Codex wiring) are placed under `.agents/` ("派生リポジトリが持つもの" (what a derived repository
holds) in docs/distribution.md of agents-harness).

The following locations exist in every repository.

- `.config/`: the location of the settings. `.config/agent-harness.toml` is the authoritative source of the
  specific values for the hooks and the checkers (→ [One settings file](./configuration.md#one-settings-file)).
- `.agents/`, `.claude/`, `.codex`: the entry points that the hosts read from fixed locations
  (→ [Files each host reads](#files-each-host-reads)).
- `log/`: logs produced at run time (`agent/` = the edit ledger for each session). The contents are gitignored,
  and only `.gitkeep` is tracked to keep the directory.
- `tmp/`: the temporary work area. The contents are gitignored (only `.gitkeep` is tracked). The rules are in
  "One directory per task" of the tmp-workspace skill.

The files of a derived repository are divided into those that the harness makes match at every update and those
that the derived repository develops itself. Only the files of the harness are received, and the settings are
not overwritten. The authoritative list of the delivered files and the merged keys is
`src/agents_harness/harness-delivery.toml`, and it is not copied here (→
[Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).

There are 3 ways of dividing them.

## Distributed files

- Delivered files (owned by the harness): `harness sync` makes them match the pinned version. The bootstrap, the
  git hooks, the harness documents and skills, the role prompts, the tmux layout, the wiring, the CI workflow
  (`.github/workflows/harness-checks.yml`; it is not delivered to a repository with `[github] workflows = false` in
  the settings), and so on. The derived repository
  does not edit them. Even if they are edited, they return at the next sync.
  Files that the harness no longer delivers are also removed from the derived repository. Otherwise unused files
  accumulate at every update, and document references and doctor items keep pointing to old things.

The skills are split into 2 groups by role. `tmp-workspace`, `_template`, and `doc-link-audit` describe the behavior
of the harness, so their contents change when the harness changes, while `doc-maintenance` and `fix-issue` are
starting points that a derived repository rewrites to fit its own process, so updates do not overwrite them.

The role prompts of the derived repository (delivered files) are placed in `.agents/harness/prompts/`. The layout
(`.agents/harness/tmuxp.yaml`) reads the role prompts, and the launcher uses them to identify old clones. The layout is
also a delivered file, so when the location of the role prompts changes, it changes together in the same upgrade. When a
repository places its own layout (`.config/tmuxp.yaml`), the launcher reads only that one. That layout belongs to the
derived repository, and the repository fixes it when the location of the role prompts changes.

## Seeds

- Things copied only the first time (seeds): things the derived repository develops itself (the settings,
  `AGENTS.md`, the README, and so on). sync does not deliver them
  (→ [Checks and deleted files](#checks-and-deleted-files)).
  The authoritative source is the contents bundled in `src/agents_harness/template/` of the harness repository
  (named by the path in the derived repository with `.seed` appended), and the units and past versions are held
  by `src/agents_harness/harness-template.toml`. They are received with `harness template apply` and
  `harness install` (see `harness template -h` and `harness install -h` for how to use them). The first time in a
  clone without the record, a person runs `template apply`.
  A copy of a seed that the harness stopped using by moving it to a file it manages (the CI workflow and the tmux layout) or by dropping it
  (the dependency audit and update workflows) is deleted by sync if it equals a past version held by the ledger
  (`[[retired]]` of `src/agents_harness/harness-template.toml`), that is, if nobody edited it. A copy that was edited is neither rewritten
  nor deleted, and appears in the list. The translations of the seeds are placed under `src/agents_harness/locales/<language>/template/`
  with the same names, and the translation in the language of `[language] repository` of the settings is applied if
  it exists (for what happens when the language is changed, see
  [Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).

The decision applied to the things copied only the first time belongs to `harness template apply`
(crates/agents-harness/src/agents/template/ of agents-harness; its behavior is in `harness template -h`).

## Files with merged keys

- Things merged only partly: `[[merge]]` in harness-delivery.toml lists the file and the keys that the harness
  owns (such as `hooks` and `env` of `.claude/settings.json`). Keys that are not listed belong to the derived
  repository.

`.claude/settings.json` is handled per key because one file contains things with different owners: `hooks` is the
wiring of the harness, while `permissions` holds what that repository allows.

Even the keys that the harness owns are not replaced as a whole but merged per entry. If they were replaced as a
whole, the entries added by the derived repository would be lost at every update.

- `hooks`: only the wiring of the harness is replaced, and hooks added by the derived repository remain. The
  wiring of the harness is the entries whose command points to the bootstrap.
- Other keys such as `env`: only the entries that exist in the harness are overwritten, and the entries added by
  the derived repository remain. The cost is that entries removed from the harness are not removed from the
  derived repository, because which entries belonged to the harness is not recorded.

# Checks and deleted files

A derived repository may delete the things copied only the first time. However, the harness documents and code
name paths inside them, so the self-checks fail in a repository that deleted them. If a check fails as a result
of deleting them as instructed, it is the check that is at fault, not the user. They are handled in the same way
as the locations of tools
(→ [Language guard / Write the locations of tools assuming that they will be deleted](./languages.md#write-the-locations-of-tools-assuming-that-they-will-be-deleted)).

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

# CLI tools that the harness needs go in conf.d of mise

The harness does not have its own linters and only starts the commands written in the settings, so the versions
of the tools themselves have to be decided somewhere. They are decided in `src/agents_harness/harness-tools.toml`,
which the harness owns, and mise reads it from `.config/mise/conf.d/harness-tools.toml`. It is a file separate
from `.config/mise.toml`, which lists the tools that the repository uses. In the harness repository,
`.config/mise/conf.d/harness-tools.toml` is a symlink to the file in the package (confirmed with
`mise ls --current` that mise 2026.8.10 reads through the symlink, 2026-09-26). In a derived
repository, sync places it as a delivered file at the same path. The harness repository also has a copy that differs
only in having English comments, in the translation location `src/agents_harness/locales/en/`; a tool version is
changed in both.

They are separated because their owners differ. If the harness's tools were mixed into the project's file, they
could not be maintained by updates of the harness. Conversely, if the project's tools were written in the
harness's file, they would be lost at the next update.

- The harness owns one file, not the whole `.config/mise/conf.d/` tree. If the whole clone were made to match,
  files added to the same location by the derived repository would be deleted at every update (→
  [Files the harness manages and files you manage](#files-the-harness-manages-and-files-you-manage)).
- A derived repository that wants a different version does not edit the harness's file but writes the same tool
  on the project side. When it is in both, the project side wins.
- mise is required in a derived repository (because the bootstrap starts the pinned version of the harness
  through mise. "配布の方式" (how it is distributed) in docs/distribution.md of
  agents-harness). The declared linter tools are used if present, and if they are not installed, things pass
  silently (→ [Language guard / If the language is absent, pass silently](./languages.md#if-the-language-is-absent-pass-silently)).
- doctor (C31 of `harness doctor`) checks whether the declared tools are visible from mise.
  doctor does not install them. Running `mise install` would mean that doctor changes the state of the machine.
  If mise is not found in a derived repository, it fails. If mise is missing in the harness repository, the
  installed and invocation cells of this item become cells that are not checked (mise is used if it is there). For a
  declared tool that is not installed, the installed cell becomes `missing`, and the item becomes partly implemented
  (`partial`) with exit code 1 (→ [Language guard / Do not fail on machines without the tools](./languages.md#do-not-fail-on-machines-without-the-tools)).

This is the behavior of an external tool, so the measurement conditions are attached (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).
The following was measured with mise 2026.8.10 on 2026-09-21.

- When tools are written in both `.config/mise.toml` and conf.d, `mise config ls` lists both files, and
  `mise ls --current` shows the tools of both.
- Even in a clone without project-side settings, the tools are resolved with conf.d alone. The same holds when it
  is mixed with project settings placed at the root of the repository, and they are resolved even when started
  from a subdirectory.
- When the same tool is written in both, the version on the `.config/mise.toml` side appears in
  `mise ls --current`.
- Even in a directory where `mise trust --show` reports untrusted, the tools were resolved through the paths
  listed here.

# Some tools skip directories that start with a dot

`.agents/` starts with a dot, so some scanning tools silently exclude it. When adding a tool, specify the targets
explicitly and confirm that it fails when something is broken on purpose. The TypeScript of the harness repository
is in `src/agents_harness/`, so this does not apply in this clone. A derived repository has `.agents/`, and it
applies when files placed there are included in the scan. The measured results:

- TypeScript wildcards skip it. With only `**/*.ts` in `include` of `tsconfig.json`, there are 0 targets.
  Specifying `.agents/**/*.ts` explicitly picks them up.
- `bun test` skips it too. Writing `bun test .agents/…` ends with 0 targets (measured with bun 1.4.2: exit 1 and
  `N files were searched`). Writing `bun test ./.agents/…` with `./` picks them up, because bun reads arguments
  that start with `.` as filters rather than paths. `./` is needed only for paths that start with a dot;
  `bun test src` and `bun test ./src` both pick them up. `bun <file>` does not need `./` (it is resolved as a
  path). Attach the version to measurements. This was previously recorded as exit 0, but with bun 1.4.2 it is
  exit 1, and it changes with the version. With bun 1.4.4 and 1.5.0 it was also exit 1, and `./` was still needed (measured 2026-12-24).
- The flat config of eslint does not skip it. No change in the target specification is needed.
- prettier receives the list of targets from `git ls-files`, so it does not scan at all.

This pitfall could not be prevented by adding explanations. Even though it was written in 3 places, the example of
`[git.pre_commit] steps` in the template `docs/harness/overview.md` remained in a form that gets stuck in a derived repository.
`harness check-derived` reads the code blocks of `docs/harness/overview.md` and checks by machine, in the first time of the built
derived repository, up to actually committing with the delivered hook (run by hand. →
[The approach to checks / Whether to block](./checks.md#whether-to-block)).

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
