# Locations of bundled items

What the harness holds and where it places it. The harness consists of one executable (`harness`) and the data
that it bundles and delivers (the package). The data itself is
under `src/agents_harness/` in the harness repository (agents-harness). The code of the
executable is in the Rust crate in crates/agents-harness/ of the same repository.
The decision on what to place in the clone of a derived repository is in "派生リポジトリが持つもの" (what a derived
repository holds) in docs/package.md of agents-harness.

# Contents of each location

The locations in the harness repository. The code of the executable is placed in crates/agents-harness/,
everything the executable bundles (the package) is placed under `src/agents_harness/`, and only things that fit
in neither are placed directly under the root.

- crates/agents-harness/: the crate of the executable (`harness`). The code (under src/) is divided into the hook
  bodies (`hooks/`; there are 2 kinds, the blocking side and the non-blocking side, and they are not mixed →
  [Hooks are divided into the blocking side and the non-blocking side](./hooks.md#hooks-are-divided-into-the-blocking-side-and-the-non-blocking-side))
  and tools for each target of checking (→ [Tools are divided by what they check](#tools-are-divided-by-what-they-check)).
  The decision tables are the integration tests of the crate (under tests/) and the unit tests in the same files.
  Which hook belongs to which kind is in "止める側（PreToolUse guard）" (the blocking side) of the hook README, and
  the list of locations and the conventions are in "意味空間で分ける" (divide by area of meaning) of the tool
  README.
- `src/agents_harness/`: the package. What the executable takes in and bundles at build time (the delivered
  documents, the settings, and the TypeScript checkers). It reaches derived repositories and development builds,
  and is read in the same way in both.
  - `src/agents_harness/bin/bootstrap`: the bootstrap (a POSIX sh). It is delivered to derived repositories as
    `.agents/harness/bin/bootstrap`, and the hook wiring, the git hooks, and the npm scripts call it by its path.
    In the harness repository, it starts the harness built by cargo (`target/debug/harness`)
    (→ [Agent tools are confined to .agents/](#agent-tools-are-confined-to-agents)).
  - `src/agents_harness/docs/`: the harness documents. The forms and their reasons are here. `AGENTS.md` holds
    only a table of contents and points here by heading
    (→ [AGENTS.md holds only a table of contents](./documentation.md#agentsmd-holds-only-a-table-of-contents)).
  - `src/agents_harness/skills/`: procedure documents with conditions for when they are used
    (→ [How skills are placed](#how-skills-are-placed)).
  - `src/agents_harness/prompts/`: role prompts that are added to the system prompt at start. There are ones for
    the Organizer and the Worker for running with multiple agents
    (→ [Running with multiple agents / How sessions are started](./multi-agent.md#how-sessions-are-started)).
  - `src/agents_harness/githooks/`: the git hooks. A per-clone setting (core.hooksPath) points here.
  - `src/agents_harness/schema/`: the JSON Schema of the message file and of the log line of `harness message`. The executable only bundles it, and it is not delivered to
    derived repositories. The check is written by hand in Rust, and a decision table holds the Schema's required keys and the implementation together.
  - `src/agents_harness/locales/`: translations. The translations of the output messages (messages.toml and
    help.toml) are only bundled and read by the executable and are not delivered to derived repositories (→
    [Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).
    The translations of the delivered files (the documents, the role prompts, the skills, and package.fragment.json)
    and the table of their sections, sections.toml, are also placed here, and in a clone whose settings language is
    that language, the translations are delivered in place of the originals (→
    [Writing documents / Translations are kept in pairs with the sections of the original](./documentation.md#translations-are-kept-in-pairs-with-the-sections-of-the-original)).
  - Ledgers: the feature registry (`src/agents_harness/harness-features.toml`), the list of files delivered to
    derived repositories (`src/agents_harness/harness-delivery.toml`), and the ledger of the units and past
    versions of the template seeds (`src/agents_harness/harness-template.toml`.
    → [What the harness owns and what the derived repository owns](#what-the-harness-owns-and-what-the-derived-repository-owns)).
  - `src/agents_harness/ci/`: the CI workflow that the harness manages and delivers (harness-checks.yml; it is
    `.github/workflows/harness-checks.yml` in a derived repository).
  - `src/agents_harness/template/`: the contents of the template seeds. They are placed under the path in the
    derived repository with `.seed` appended, and sync does not deliver them
    (→ [What the harness owns and what the derived repository owns](#what-the-harness-owns-and-what-the-derived-repository-owns)).
  - `src/agents_harness/harness-tools.toml`: the declaration of the CLI tools that the harness needs (→
    [CLI tools that the harness needs go in conf.d of mise](#cli-tools-that-the-harness-needs-go-in-confd-of-mise)).
- `tests/`: the unit tests of the TypeScript checkers (run with bun). They are not included in the executable.
- `docs/`: the documents of the harness repository itself. The user documents, the development procedures, the
  design for packaging, the records of decisions (`docs/decisions/`), and the ADRs (`docs/adr/`) are placed here. Not
  delivered to derived repositories.
- `.config/`: the location of the settings. `.config/agent-harness.toml` is the authoritative source of the
  specific values for the hooks and the checkers (→ [One settings file](./configuration.md#one-settings-file)).
- `.agents/`, `.claude/`, `.codex`: the entry points that the hosts read from fixed locations
  (→ [Entry points for each host](#entry-points-for-each-host)).
- `.github/`: the workflow of the harness repository itself (which extracts the Release asset and checks that it starts on macOS). Do not create `.github/README.md`.
  GitHub looks for the README of a repository in the order `.github/` → the root → `docs/`, so if one is placed
  there, it is shown instead of `README.md` at the root.
- `log/`: logs produced at run time (`agent/` = the edit ledger for each session). The contents are gitignored,
  and only `.gitkeep` is tracked to keep the directory.
- `tmp/`: the temporary work area. The contents are gitignored (only `.gitkeep` is tracked). The rules are in
  "One directory per task" of the tmp-workspace skill.
- `Cargo.toml`, `Cargo.lock`, `rustfmt.toml`: the Rust workspace, the pinned dependencies, and the formatting
  settings. The version is written in `[package] version` of crates/agents-harness/Cargo.toml.

The authoritative source for what exists per feature is `src/agents_harness/harness-features.toml`. For each
feature, it holds what the feature prevents, the prerequisites without which it does not work and those it uses
when present, the files that make it work, the keys that enable it, the hosts it works on, and how it is
confirmed along with the gaps in that confirmation. This list is not copied here. The list above is by location,
and it does not correspond one-to-one with features (one feature spans several locations, and one location
contains several features).

# What the harness owns and what the derived repository owns

The files of a derived repository are divided into those that the harness makes match at every update and those
that the derived repository develops itself. Only the files of the harness are received, and the settings are
not overwritten. The authoritative list of the delivered files and the merged keys is
`src/agents_harness/harness-delivery.toml`, and it is not copied here (→
[Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).

There are 3 ways of dividing them.

- Delivered files (owned by the harness): `harness sync` makes them match the pinned version. The bootstrap, the
  git hooks, the harness documents and skills, the role prompts, the tmux layout, the wiring, the CI workflow
  (`.github/workflows/harness-checks.yml`; it is not delivered to a repository with `[github] workflows = false` in
  the settings), and so on. The derived repository
  does not edit them. Even if they are edited, they return at the next sync.
  Files that the harness no longer delivers are also removed from the derived repository. Otherwise unused files
  accumulate at every update, and document references and doctor items keep pointing to old things.
- Things copied only the first time (seeds): things the derived repository develops itself (the settings,
  `AGENTS.md`, the README, and so on). sync does not deliver them
  (→ [Write self-checks assuming that the things copied only the first time have been deleted](#write-self-checks-assuming-that-the-things-copied-only-the-first-time-have-been-deleted)).
  The authoritative source is the contents bundled in `src/agents_harness/template/` of the harness repository
  (named by the path in the derived repository with `.seed` appended), and the units and past versions are held
  by `src/agents_harness/harness-template.toml` (agents-harness's ADR 0003). They are received with `harness template apply` and `harness install` (see `harness template -h` and
  `harness install -h` for how to use them). The first time in a clone without the record, a person runs
  `template apply`.
  A copy of a seed that the harness stopped using by moving it to a file it manages (the CI workflow and the tmux layout) or by dropping it
  (the dependency audit and update workflows) is deleted by sync if it equals a past version held by the ledger
  (`[[retired]]` of `src/agents_harness/harness-template.toml`), that is, if nobody edited it. A copy that was edited is neither rewritten
  nor deleted, and appears in the list (the reason is in docs/decisions/sync.md of agents-harness, "外した seed の写しは手を入れていなければ消す"). The translations of the seeds are placed under `src/agents_harness/locales/<language>/template/`
  with the same names, and the translation in the language of `[language] repository` of the settings is applied if
  it exists (for what happens when the language is changed, see
  [Filling in the settings / The display language is decided by the environment and the settings](./configuration.md#the-display-language-is-decided-by-the-environment-and-the-settings)).
- Things merged only partly: `[[merge]]` in harness-delivery.toml lists the file and the keys that the harness
  owns (such as `hooks` and `env` of `.claude/settings.json`). Keys that are not listed belong to the derived
  repository.

The skills are split into 2 groups because their roles differ. `tmp-workspace`, `_template`, and
`doc-link-audit` describe the behavior of the harness (how to use the temporary area, how to write a new skill,
and how to audit links between documents), and their contents change when the harness changes. `doc-maintenance`
and `fix-issue` are starting points that a derived repository rewrites to fit its own check commands and its own
process. If the latter were overwritten by updates, what was developed would be lost every time.

`.claude/settings.json` is handled per key because one file contains things with different owners. `hooks` is the
wiring of the harness, and `permissions` is the repository's judgment of what to allow. If the whole file belonged
to the harness, `permissions` would be lost, and if it belonged to the derived repository, the hook wiring would
not be updated. Both are to be avoided, so it is divided by key.

Even the keys that the harness owns are not replaced as a whole but merged per entry. If they were replaced as a
whole, the entries added by the derived repository would be lost at every update (hook wiring was actually
removed this way).

- `hooks`: only the wiring of the harness is replaced, and hooks added by the derived repository remain. The
  wiring of the harness is the entries whose command points to the bootstrap.
- Other keys such as `env`: only the entries that exist in the harness are overwritten, and the entries added by
  the derived repository remain. The cost is that entries removed from the harness are not removed from the
  derived repository, because which entries belonged to the harness is not recorded.

The decision applied to the things copied only the first time belongs to `harness template apply`
(crates/agents-harness/src/agents/template/ of agents-harness; its behavior is in `harness template -h`).

Versions are given names (tags), so that users of a derived repository can read which version they took
in and what they have not taken in yet by name rather than by SHA.

- The name is `v<major>.<minor>.<patch>`. A patch is a fix of checks or
  documents, a minor version changes the update procedure of derived repositories, and a major version cannot be
  received with `harness sync` alone and needs manual work in derived repositories.
- Tags are created as annotated tags (`git tag -a`). Only annotated tags are counted when looking up names, so
  lightweight tags (local markers for work) are not mixed in.
- The tag is placed on a verified commit of main. It is an outward-facing operation, so a person confirms before
  tagging, and it is sent with `git push origin <tag>` (when running with multiple agents, the Organizer confirms
  with the user and tags). A created tag is not moved or deleted, because derived repositories point to that
  version by name.
- The tag becomes the version of the executable, and it is placed on the commit to be released. The version is
  written in `[package] version` of crates/agents-harness/Cargo.toml ("バージョンの固定と導入" (pinning and
  installing the version) in docs/package.md of agents-harness). Before tagging, `harness release-check <tag>`
  confirms the form of the name, that the version in Cargo.toml is the same as the name, that the tag does not
  exist yet, that it is newer than the existing tags, and that the working tree is clean and HEAD is on main of
  origin. It runs only in the harness repository (a development subcommand). It does not create the tag.

# Write self-checks assuming that the things copied only the first time have been deleted

A derived repository may delete the things copied only the first time. However, the harness documents and code
name paths inside them, so the self-checks fail in a repository that deleted them. If a check fails as a result
of deleting them as instructed, it is the check that is at fault, not the user. They are handled in the same way
as the locations of tools
(→ [Language guard / Write the locations of tools assuming that they will be deleted](./languages.md#write-the-locations-of-tools-assuming-that-they-will-be-deleted)).

- The existence check of references (`harness docs`) excludes references that point to deleted things.
  The number of excluded references is shown in the summary line.
- doctor (`harness doctor`) does not fail on the deletion itself.
  It distinguishes "not placed" from "placed but the contents differ" and fails only the latter.
- doctor distinguishes 2 forms of clones: the harness repository (a clone whose crates/agents-harness/Cargo.toml has
  `[package] name` of agents-harness; `declares_harness` in crates/agents-harness/src/config/repo_root.rs) and a
  derived repository, which is any other clone. In both, the absence of the things copied only the first time is not
  failed and is reported as `missing`.
- The clone of a derived repository has no ledger of the seeds (`src/agents_harness/harness-template.toml` in the harness repository). doctor treats what is not in the list of delivered files as
  owned by the derived repository, and instead of failing on its absence, reports `missing` (not implemented) with a reason. As the
  fix, it shows that the file is applied with `harness template apply` (a file that the record says was applied
  and that was deleted is placed again with `--overwrite <unit>`; agents-harness's ADR 0003). The settings
  template is placed by init).
- The feature registry (`src/agents_harness/harness-features.toml`) separates what the harness owns (`files`)
  and what the template places (`template_files`) into columns. doctor's T12 checks that the registry does not
  disagree with this clone and with the doctor items.
- The temporary repositories of the decision tables are created from skeletons that they build themselves, not
  from the clone that is running. The stage that runs check and doctor in a clone that has only the harness
  installed (`harness harness-only`) and the decision table of doctor were rebuilt on a clone in which the
  executable was installed and init was run, and were put back into the stages before a commit. check-derived, which needs the form of the template, was rebuilt on a clone in which init was run
  with the executable in an empty git clone and the bundled seeds were applied, and it is run by hand.

The idea that "if a check fails as a result of deleting things as instructed, the check is at fault" also applies
when doctor looks at the delivered files.

# Agent tools are confined to `.agents/`

In the clone of a derived repository, what the harness brings in is confined to one directory, `.agents/`.
`scripts/` of the derived repository belongs to the derived repository, and the harness does not touch it. The
unit of update is also the single `.agents/`.
The files delivered to a derived repository (the bootstrap, the git hooks, the documents, the skills, the role
prompts, and the Codex wiring) are placed under `.agents/` ("派生リポジトリが持つもの" (what a derived repository
holds) in docs/package.md of agents-harness).

Splitting them causes 2 problems. `scripts/` of the derived repository becomes a mixture of what the harness owns
and what it owns itself, and it cannot be read which ones may be updated. When updating the harness, the targets
are also scattered over 2 places.

In the harness repository, the tools themselves are placed in the package (`src/agents_harness/`).
What remains in `.agents/` is only what the hosts read from fixed locations (the
`.agents/skills` symlink and `.agents/hooks.json`). In either location, the hosts read through the entry
symlinks and the wiring (→ [Entry points for each host](#entry-points-for-each-host)).

When the tools of the harness are started from outside, only subcommands of agents-harness are named.
This applies to the things copied only the first time (the README, the settings, the skills, and the CI
workflows), the git hooks, the `package.json` fragment, and the settings of the derived repository
(`[git.pre_commit] steps`). The internal locations (the structure under `src/agents_harness/`) are hidden behind
the package. How it is called depends on the PATH of the caller ("mise による配布と bootstrap" (distribution
through mise) in docs/package.md of agents-harness).

```bash
# Sessions of people and agents (the PATH of mise shims or mise activate; inside the clone, the pinned version starts)
harness <subcommand>
# Hook wiring, git hooks, npm scripts, and CI steps (mise shims are not necessarily on the PATH, so the bootstrap is called by its path)
.agents/harness/bin/bootstrap <subcommand>
# The harness repository (no mise pin is placed, so the bootstrap is called by its path, and it starts the harness built by cargo)
src/agents_harness/bin/bootstrap <subcommand>
```

- When the location was moved, everything owned by derived repositories that named the tools directly (10
  files and 51 lines of seeds, and `package.json`) and the per-clone hooks had to be rewritten. If they go through
  subcommands, moving the location only requires fixing the mapping inside the package.
- The authoritative list of subcommands is `harness --help`, and it is not copied into documents. For the
  description of each tool, `<subcommand> --help` shows the description of the tool.
- There is one command to start them (agents-harness). If each tool had its own command, the list of commands
  itself would become a place that gets named, and the same rewriting as when moving the location would happen
  for each command.
- The only references that do not go through agents-harness are those that point to locations rather than calls
  (the source from which the fragment is copied, and the example path written in the preload of bun). They are a
  source that people copy from and a path that bun reads directly, so they cannot be replaced with subcommands.

Only things read from fixed locations are placed directly under `.agents/`. If they were moved, the readers could
not find them.

- `.agents/skills/`: the very location that Codex scans, and the `.claude/skills` symlink also points here
  (→ [Entry points for each host](#entry-points-for-each-host)).
- `.agents/hooks.json`: the hook wiring of Codex, which Codex reads through `.codex/hooks.json` (`.codex` is a
  real directory that holds only one symlink, to this file) (→ [Entry points for each host](#entry-points-for-each-host)).

The role prompts of the derived repository (delivered files) are placed in `.agents/harness/prompts/`, not directly
under `.agents/`, so that everything the harness delivers stays inside `.agents/harness/`. The layout
(`.agents/harness/tmuxp.yaml`) reads the role prompts, and the launcher uses them to identify old clones. The layout is
also a delivered file, so when the location of the role prompts changes, it changes together in the same upgrade. When a repository places
its own layout (`.config/tmuxp.yaml`), the launcher reads only that one. That layout belongs to the derived repository, and the repository fixes
it when the location of the role prompts changes. The harness repository has no own layout and reads the layout and the role prompts in
the package.

# Tools are divided by what they check

There are 4 things to observe.

- Divide modules (directories) by the target to check. Name them by what they look at.
  For something whose location is unclear, decide its target first, then place it.
- Confine decisions to functions without I/O (files, child processes, and output), and put the I/O on the
  calling side. Mixing decisions with I/O makes them untestable. Decision tables go in the integration tests of
  the crate (crates/agents-harness/tests/) or in the unit tests in the same file.
- Only things that span areas of meaning go directly under the crate (the language guard, the settings, the list
  of delivered files, and so on) and in `_lib/` on the TypeScript side. Do not place something under one area and
  read it from another. Whether something spans areas is decided by where it is actually used, not by the
  reader's intuition.
- Things that are started directly (the bootstrap, the git hooks, and the tools bundled with skills) have both a
  shebang and the executable permission, and everything else (code and bundled data) has neither. doctor's T14
  checks for mismatches (in the package and decision tables of the harness repository).

Examples of target names are, on the Rust side, `agents/` (agent configuration), `doc/` (documents), `skill/`
(skills), and `lint/` (the tracked files themselves), and on the side of the TypeScript checkers (in the package),
`code/` (source code) and `deps/` (dependencies), plus the shared `_lib/` that spans them. The hook bodies go in
`hooks/`. The Rust side has, in addition, directories for the shared parts (the settings, the delivered files, the
display language, and so on), the runner before a commit, the development tools, and the restart records. The list
of the crate's modules is the sequence of `mod` declarations in `crates/agents-harness/src/main.rs`, and is not
copied here (→ [Writing documents / Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
Things that have no area of meaning (the mapping of CLI subcommands, the launcher, and so on) go directly under
the crate.

At the current scale, some locations contain only 1 or 2 files (they can be counted with
`git ls-files src/agents_harness`). Looking only at the scale, a flat layout would be lighter. This form is used
anyway because conventions for locations do not take hold later unless they are in place from the start. A nearly
empty location is also a pattern that shows what should be added there.

Naming locations by language (`rust/` and `node/`) is not adopted. What the reader wants to know is what a tool
looks at, not its implementation language. When the same target needs to be added in another language, the
location would be split. The Rust code is in the crate and the TypeScript checkers are in the package because
their build units (the executable and the data it bundles) differ, and inside both, things are divided by target.

The package files that the executable reads are the ones taken in at build time, looked up by their path in the
package (relative to `src/agents_harness/`) (crates/agents-harness/src/data.rs of agents-harness). No mechanism is
added to find the location from the location of the executable.

The root of the repository is not derived from the location of the tool. As the hierarchy deepens, the number of
parent levels differs by directory, and recounting and writing them separately breaks again at the next move.
Before that, the location of a tool is not necessarily the same as the target of doctor or of an update (when a
tool was started from inside another repository, it checked the repository where the tool was). The root is decided from the clone of the target repository in one place, `find_root` in
crates/agents-harness/src/config/repo_root.rs of agents-harness, and both the tools and the hooks receive `root` from
the same file (the hook ledgers and similar go through `repo_root` in crates/agents-harness/src/hooks/util.rs). It
is decided in the following 3 steps, with the upper ones taking precedence.

- If the starting point (the cwd of the process; for `repo_root`, which the hooks use for ledgers and similar, the
  cwd in the payload) is inside the clone of `CLAUDE_PROJECT_DIR`, that directory.
- Otherwise, the first directory found by searching upward from the starting point for `.git`.
- If the starting point does not belong to any git clone, `CLAUDE_PROJECT_DIR` (if it is not set, the root is not
  decided, and the cwd is used as it is).

The starting point is the primary basis because it is a value that the caller can choose and pass for each child
process. The decision tables start tools with a temporary repository as the cwd. Environment variables are
inherited by children as they are, so if they came first, even a tool started from under a hook into another clone
would point to the original project. `CLAUDE_PROJECT_DIR` takes effect only when the starting point is inside it
so that the project's settings and ledgers continue to be used even when a hook fires inside a nested repository
(such as a clone placed in `tmp/`) (the same behavior as when the root was derived from the location of the
tool). If the starting point is in another git clone, it is not looked at. This environment variable is not passed
to the child processes of the Bash tool (measured with Claude Code 2.1.283 on 2026-09-26), but even if it comes to
be passed, a tool started after moving to another repository should not point to the session's project. It is
used only when the starting point belongs to no git clone because the cwd in which hooks are started has not been
measured. This avoids a hook started outside git running with the defaults because it cannot find the settings.
`.git` is searched for without starting git. The guard goes through this at every Bash call, so it does not pay
the cost of starting git each time. This also means that `GIT_DIR` inherited from a git hook is not looked at. No
argument that points to the root is added for each tool. To target another clone, it is enough to start the tool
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
  [What the harness owns and what the derived repository owns](#what-the-harness-owns-and-what-the-derived-repository-owns)).
- A derived repository that wants a different version does not edit the harness's file but writes the same tool
  on the project side. When it is in both, the project side wins.
- mise is required in a derived repository (because the bootstrap starts the pinned version of the harness
  through mise. "mise による配布と bootstrap" (distribution through mise) in docs/package.md of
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

# Entry points for each host

The actual files are placed in one location, and each host reads them through symlinks and wiring that point
there. The worst case is two copies of the same rule going out of date separately, in which "blocked in Claude but
not in Codex" happens silently.

`.agents/skills` is not an arbitrary name but the location that Codex actually scans. With one set of actual files
there, Codex reads from it, and Claude Code reads the same files through a symlink. Inside a repository, Codex
looked for skills in `skills` and `.codex/skills`, and Claude Code looked in `.claude/skills` (within the range of
locations tried; measured on 2026-09-26, at the end of this section).

- Claude: the `skills` symlink inside the real directory `.claude/`, and `.claude/settings.json`.
  Hooks are started from the paths written in the commands of `.claude/settings.json`, and Claude Code does not
  read `.claude/hooks`. No `.claude/hooks` symlink is placed.
- Codex: skills are read directly from `.agents/skills`. For the hook wiring, Codex reads only
  `.codex/hooks.json`, so `.codex` is a real directory containing only one symlink to `.agents/hooks.json`
  (`.codex/hooks.json`). `.codex` itself is not made a symlink (the workspace-write sandbox of Codex cannot be
  built; measured on 2026-09-27, at the end of this section).
- The harness repository: the skill bodies are placed in `src/agents_harness/skills/`, and `.claude/skills` and
  `.agents/skills` are symlinks to it. Hooks are started by the commands in `.claude/settings.json` and
  `.agents/hooks.json`, which call the bootstrap with `hook <name>`, and the bootstrap starts the harness
  built by cargo. No `.claude/hooks` is placed.
- Symlinks are tracked by git, so they resolve as they are in a clone. A fresh clone needs no additional steps.
- Host-specific wiring is not shared (the tool names in matchers differ by host).

The only content of `.codex` is the one hooks.json symlink, and what is under `.agents/` is not visible under
`.codex/`. Codex reads skills from `.agents/skills`, so `.codex/skills` is not needed.

The original observations of host behavior in this section have no recorded versions. As of 2026-09-19, Claude
Code 2.1.278 and codex-cli 0.155.1 were installed, and the entry points on the Claude side (reading through the
symlinks in `.claude/` and resolution in a clone) were confirmed to work with those versions. On 2026-09-26, both
sides were measured again with Claude Code 2.1.283 and codex-cli 0.157.0 (at the end of this section). The Codex
hooks were measured on 2026-09-27 in a clone to which the user had granted trust (also at the end).
Both change independently of the commits of this repository, so if something disagrees, measure again (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Do not make `.claude` itself a symlink. Claude Code itself opens the parent directory with `O_NOFOLLOW` and
`O_DIRECTORY` only when writing project settings, and refuses (`ENOTDIR`). Reading goes through realpath, so both
the skills and the hook wiring work, and only writing fails silently. It is not only saving permissions that
stops. There are other writes that go through the same check, such as writing the file for resume. How many there
are has not been confirmed, because the original observation has no recorded version of Claude Code and it has
not been measured again
(→ [Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Personal settings are not tracked. `.claude/settings.local.json` differs by environment, so it is put in
`.gitignore`.

`CLAUDE.md` at the root is distributed with only the line `@AGENTS.md`. This reverses an earlier decision to
delete it, because the settings of the destination cannot be determined from the template. Whether Claude Code
reads `AGENTS.md` directly depends on the user's `/config` and the version, and nothing is reported when it does
not read it. With a one-line `CLAUDE.md`, `AGENTS.md` is reached either way. When it was deleted, only the side
"it is read if absent" was considered, and the distributing side had not covered the conditions under which it is
not read.

It is treated as a thing copied only the first time (a seed), so it is not placed again by updates in
repositories that already have the harness. A derived repository that decided not to place it can stay as it is.
Adding content to it makes `AGENTS.md` drop out, so doctor fails on that.

`CLAUDE.local.md` is not placed. Adding it as untracked personal instructions makes `AGENTS.md` drop out entirely.
This is the easiest mistake to make, and doctor's C01 checks this too. Whether a file was read appears in neither
`/memory` nor `/context`, so confirm it with the lines of the files loaded as project instructions at session
start.

The sources of these 2 points (that `AGENTS.md` drops out when `CLAUDE.md` exists, and that both are read when it
has only one line) are written separately. The former is from reading the official documentation ("When AGENTS.md
support is unavailable" and "When Claude Code reads AGENTS.md" in
[Manage Claude's memory](https://code.claude.com/docs/en/memory)) on 2026-09-19, and it has not been measured
locally. The latter was confirmed with Claude Code 2.1.278 on 2026-09-21 (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Measurement on 2026-09-26. It was confirmed whether the hosts read the sources when they are moved outside
`.agents/`. Conditions: Claude Code 2.1.283, codex-cli 0.157.0, Linux (WSL2), a clone of this repository
(HEAD c7508ef). The symlinks and files tried were not tracked, and the state of HEAD was restored after the
measurement. Below, "the skills directly under the root" refers to an untracked directory made by copying
`skills` and adding one trial skill.

For Claude Code, a separate session was started non-interactively at the root of the clone and observed.

```bash
claude -p --model haiku --output-format stream-json --verbose --include-hook-events \
  --no-session-persistence --setting-sources project --session-id <uuid> '<prompt>' < /dev/null
```

- Whether a skill appeared in the list: whether its name is in `skills` of the `init` line of the output.
- Whether a skill was invoked: with `--disallowedTools=Read,Bash,Glob,Grep` added, the session was asked to
  invoke the trial skill with the Skill tool, and it was checked whether a string written only in the body
  appeared in the answer. The tools that read files are disabled, so only Claude Code can pass the body.
- Whether a hook fired: the hook response lines (the hook name and the exit code) and the marks left by the trial
  hook. The trial hook takes the event name and `session_id` from the JSON on stdin, appends one line with its own
  path to one working file, and ends with exit 0 (printing nothing to stdout).

Results for Claude Code:

- Baseline (the wiring of HEAD as it is): the 5 skills of `skills` appeared in `skills`. The 3 SessionStart hooks,
  UserPromptSubmit, and Stop fired with exit 0.
- `.claude/skills` made a symlink to the skills directly under the root: the trial skill appeared in the list, and
  the body was passed through the Skill tool.
- `.claude/skills` made a real directory with a symlink for each skill (`../../skills/<name>`): the placed ones
  appeared in the list, and their bodies were passed.
- `.claude/skills` deleted: not a single project skill appeared. Claude Code reads neither `skills` nor the skills
  directly under the root by itself.
- `.claude/hooks` deleted: all the same hooks as the baseline fired, and the PreToolUse guard also returned with
  exit 0.
- Hooks with the command `/usr/bin/python3 "$CLAUDE_PROJECT_DIR/src/hooks/probe.py"` added to SessionStart,
  UserPromptSubmit, and PreToolUse (matcher `Bash`): all 3 fired, and `CLAUDE_PROJECT_DIR` was the root of the
  clone. However, they were added not to `.claude/settings.json` but to the `--settings` argument of the started
  session. The operation in which the measuring session rewrites its own project settings was refused by the auto
  mode check of Claude Code. The case of reading from the project settings has not been measured.
- The measuring session running in the same clone also received a notice that the trial skill had become
  available right after `.claude/skills` was repointed. A running session also rereads a repointed
  `.claude/skills`.

The Codex skills were confirmed with `codex debug prompt-input 'hello'`, which does not call a model. The
`Skill roots` table in the output lists the locations read, as real paths.

- Baseline: there was one repository root, `skills`. `.codex` points to `.agents`, so `.codex/skills` is the same
  location and appears as one root.
- `.codex` made a real directory with a trial skill in `.codex/skills`: there were 2 roots, and the skills of both
  `.codex/skills` and `skills` appeared.
- `.codex` made a symlink to `src/codex` (containing `skills`): the root appeared as the real path with the symlink
  resolved (`src/codex/skills`).
- `skills` made a symlink to the skills directly under the root: the root appeared as the resolved real path, and
  the skills appeared too.
- A symlink for each skill placed inside a real `skills` directory: those skills appeared too.
- `skills` removed: whether the skills directly under the root were placed or `.claude/skills` was pointed to
  them, not a single repository root appeared.
- This clone was not a trusted project in the user's Codex settings (confirmed by reading the settings), but the
  skills were read.

The Codex hooks were measured in an untrusted clone (2026-09-26) and in a clone to which trust was granted (by
the user, 2026-09-27).

- Untrusted clone (2026-09-26): `.codex` was made a symlink to `src/codex`, trial hook wiring (SessionStart,
  UserPromptSubmit, and PreToolUse) was placed there, and `codex exec --json --ephemeral -s read-only` was made to
  use the shell once. The command ran, but not a single trial hook fired. This clone was neither a trusted project
  nor had any record of hook trust.
- In this measurement, trust was not granted for the measurement. Recording trust rewrites the user's Codex settings.
  `--dangerously-bypass-hook-trust`, which skips trust for one run only, was refused by the auto mode check of
  Claude Code. Whether `.agents/hooks.json` is read in a clone without `.codex` was not measured for the same
  reason.
- Trusted clone (the user, 2026-09-27; codex-cli 0.157.0, model gpt-6-astra; a clone made by freshly cloning main
  of agents-harness and running `uv sync --python /usr/bin/python3`, with the wiring read as `.agents/hooks.json`
  through `.codex`, and the command `hook guard agent=codex` of the entry point at that time): asking the
  interactive `codex` to run `git add -A` stopped with "Blocked by hook", and the reason was the deny message of
  the guard as it is. After that, a key of the form `<clone>/.codex/hooks.json:pre_tool_use:0:0` (with 2 values,
  trusted_hash and enabled) was added to `[hooks.state]` in the user's Codex settings. Codex treats pre_tool_use of
  the wiring under `.codex` as a hook and records trust with the path and the hash of the contents of that wiring
  file.
- In the same clone, in a non-interactive `codex exec -s workspace-write` run before trust was granted, not a
  single hook fired, and `git add -A` passed with exit 0. There was neither a trust prompt nor an added record.
  The non-interactive `exec` neither runs untrusted hooks nor asks about them.

When Codex is used non-interactively (`codex exec`) in a derived repository, grant trust to the hooks of that
clone with the interactive `codex` first. In an untrusted clone, the guard does not fire, and not a single
blocking rule applies. Whether `exec` starts hooks after trust is granted has not been measured.

Measurement on 2026-09-27 (codex-cli 0.157.1, Linux (WSL2); measured only with procedures that
do not call a model).
In a clone where `.codex` was a symlink to `.agents`, not a single tool command ran when the Codex sandbox was
workspace-write (measured on the same day while making Codex panes startable), so the forms were compared.

- With `codex sandbox -P :workspace -C <clone> -- <command>` (the workspace-write sandbox), a clone in which `.codex`
  is a symlink stops with
  `cannot enforce sandbox read-only path <clone>/.codex because it crosses writable symlink <clone>/.codex`. The source is linux-sandbox/src/bwrap.rs of Codex (a string in the executable). Codex makes
  `.codex` and `.agents` inside the writable roots read-only, so a clone in which `.agents` is a symlink stops in
  the same way. All 12 versions of codex-cli available locally, from 0.140.0 to 0.157.1, gave the same error
  (0.134.0 starts the sandbox differently and could not be compared). `codex sandbox` without `-P` is a read-only
  sandbox with no writable roots, so this error does not occur.
- Making `.codex` a real directory passes. It passes even when its contents are symlinks to `.agents/hooks.json`
  or `.agents/skills`, and `.codex` becomes read-only. A clone without `.codex` also passes.
- Viewed with `codex debug prompt-input`, skills were read from `.agents/skills` in every form (`.codex/skills` is
  not needed).
- Hooks were viewed with hooks/list of the app-server (trust was granted to the trial clone in the settings of a
  working CODEX_HOME; the user's settings were not written). Codex reads only `.codex/hooks.json`, and in a clone
  without `.codex` it does not read `.agents/hooks.json`. hooks.json inside a real `.codex` directory was read
  whether it was a symlink or a real file. The hook key (of the form `<clone>/.codex/hooks.json:pre_tool_use:0:0`)
  and the hash of the contents are the same as with a symlinked `.codex`, so trust that was granted still applies
  after the form changes.

From the measurements above, the following lists the forms that let the hosts read the sources when their
location (the skills directly under the root, or src) is outside `.agents/`. The harness repository adopted the
first form for skills and the form for hooks (Claude).

- skill: place the actual files directly under the root, and make `.claude/skills` and `skills` symlinks to them.
  Both were read in the measurements. Do not place `.codex/skills` (Codex reads `.agents/skills`; measured on
  2026-09-27). `.codex/skills` is read if it is used as the Codex entry, but if it is a location separate from `skills`,
  the roots increase to 2.
- skill (when mixing with a derived repository's own skills): make `.claude/skills` and `skills` real
  directories, and place each distributed skill as a symlink. They were read by both hosts.
- Neither host reads the locations directly under the root by itself. A form that omits the entry symlinks cannot
  be adopted.
- hook (Claude): point to the location of the sources directly from the commands in `.claude/settings.json`.
  Claude Code does not need a `.claude/hooks` symlink. That they fire was measured only through `--settings`.
- hook (Codex): point to the location of the sources with commands that can be read from hooks.json (a symlink to
  the wiring) inside a real `.codex` directory. In a trusted clone they fired,
  and deny took effect in Codex (measured by the user on 2026-09-27). The trust record is tied to the path and the
  hash of the contents of the wiring, so if the contents of the wiring change, trust has to be granted again
  (granting trust again after repointing has not been measured).
- Role prompts: the hosts do not read them by themselves. The launcher's layout (`.agents/harness/tmuxp.yaml`) names the
  path with `$(cat …)` and passes it to `--append-system-prompt`, so when moving the location, adjust the layout
  side.

# How skills are placed

- Do not keep a list. The hosts that read skills read the `description` of each SKILL.md at start, so a separate
  list would be a second place.
- When the condition for use is met, always read the body. Do not stop at the `description`.
- The actual files are placed in `src/agents_harness/skills/` in the harness repository and in `.agents/skills/`
  in a derived repository. The hosts read only the locations that can be reached from the entry symlinks
  (`.claude/skills` and `.agents/skills`), and a skill placed where it cannot be reached is never used (→
  [Entry points for each host](#entry-points-for-each-host)).
- Write the prerequisites (that the language is needed, that GitHub is needed) in the `description` and at the
  start of the body.
- The skeleton for writing a new one and the rules for frontmatter are in "Rules for frontmatter" of the
  _template skill.
