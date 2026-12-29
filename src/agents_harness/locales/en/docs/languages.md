# Language guard and tools

The core of the harness (the hooks, the guard, doctor, and the skills) does not depend on languages. It runs as a
single executable (`harness`) and assumes neither Node, bun, nor Python, because there is no guarantee that
toolchains are resolved on the PATH of the hooks. The only thing a derived repository is assumed to have is mise,
which the bootstrap uses to start the pinned version of agents-harness ("bootstrap" in
docs/distribution.md of agents-harness).

On the other hand, language-dependent tools (the Node / TypeScript checkers) are also bundled. If they were placed
as they are, doctor would be full of failures in a repository without that language, and the real `fail`s would be
buried.

So the language guard decides whether a tool may run.

# How a language is detected

doctor and the hooks use the same decision, so they never disagree.
doctor shows the reason of the decision as it is in the evidence (to show people why something is not a target).

- `[node] enabled = "auto"` (the default): decided by whether `package.json` exists at the root.
- `true` / `false`: fixed.
- `[node] runner = "auto"`: decides `bun` / `pnpm` / `yarn` / `npm` from the kind of lockfile.

# When the language is absent

- Hooks and scripts neither deny nor fail when the language is absent. They pass silently.
- doctor returns items excluded by the language guard as `skipped`, and items disabled in the settings as
  `disabled`. They are states separate from `missing` (not implemented; works once filled in). If they were mixed,
  "things that work once the settings are filled in" and "things unrelated to this repository" could not be read
  apart. `skipped` is not shown in the default display, and is shown with its reason only with `-v` (it is always
  in `--json`). The meanings of the states are in
  [The approach to checks / The values of the cells and the states of the items](./checks.md#the-values-of-the-cells-and-the-states-of-the-items).
- Item numbers are not removed from doctor. Items that are not targets are also kept with a reason as `skipped` or
  `disabled` (`--json` and `-v`). If they were removed, they could not be told apart from "checked and no problem".

# Registering a command for a Node check

Writing a name (exports, cycles, mocks, deps) in `[node] checks` runs that check with the bundled checker and no arguments. What differs
from repository to repository, such as the conventions of a framework (`GET` and `metadata` of Next.js), names looked up through a string,
and virtual modules that the bundler resolves, is adjusted on the side of the derived repository. The bundled checkers are not in the clone of
the derived repository and cannot be imported, so the adjustment is made in one of two ways.

- Pass flags to the bundled checker: `--roots`, `--next-dirs`, `--pages-functions-dir`, `--allow <path>:<name>=<reason>` (exports; it is refused if the
  reason is empty) and `--provided <name>` (deps). The list is in `harness <name> --help`.
- Run your own implementation.

Either way, register it in `[node.commands]` of `.config/agent-harness.toml` as check name → shell command. A registered name counts as run even
if it is not written in `[node] checks`. T04 fails on an empty value or an unknown name.

- `harness exports`, `cycles`, `mocks` and `deps` run the registered command if there is one (`/bin/sh -c`; the arguments the subcommand received are passed as
  positional parameters), and run the bundled checker if there is not. A registered command that calls `harness <name>` again does not start itself: while
  the environment variable `AGENTS_HARNESS_NODE_COMMAND` holds the name of the check, the registration of that name is not looked at and the bundled checker runs. The
  pre-commit `steps` use the same registration as doctor by writing `harness <name>` (the same command is not written in 2 places →
  [One settings file](./configuration.md#one-settings-file)). The pre-commit runner still does not know languages (→
  [The approach to checks / The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)).
- C16 to C19 of doctor actually run the registered command or the bundled checker and judge by the exit code. 0 is implemented (`implemented`), 127 is a
  missing command, bun or typescript (`missing`; `partial`), and anything else is a finding (`defect`). The result depends on the state of the code, so after a commit
  that produces a finding the exit code of doctor becomes 1. If the clone has no `node_modules`, it does not run and shows the command that installs the dependencies
  (`[node] install`, or `<runner> install` if empty) (`partial`). One check is cut off at 120 seconds, and a timeout is a cell that is not checked with a note (because the
  result changes with the load of the machine; the same as the mise timeouts of C08 and C31). The 4 checks run side by side. They run with standard input
  closed, without `GIT_*`, and with the declared version of bun at the head of PATH.
- They run only when the language guard is enabled. The harness repository has no package.json at its root, so it stays `skipped` and runs nothing.

# The package.json fragment

The scripts
and dependencies that a derived repository adds to its root `package.json` are copied from the fragment that the
harness delivers (package.fragment.json under .agents/harness/, the same place as the bootstrap). When the fragment
changes with a version upgrade, it appears in the list that sync shows before writing, so align your own
`package.json` at that time.
Only the scripts and the dependencies are copied, so the scripts in the fragment name the locations of the
settings (the lint and formatting settings under `.config/` and `tsconfig.json`) with arguments, and no other keys
are placed at the top level of the fragment.

# Write the locations of tools assuming that they will be deleted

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

# Linters by file extension

The language guard looks only at whether to run the Node tools, and nothing applied to repositories with `.sh` or
`.py`. So the linters for each extension are decided from the extensions of the tracked files.

- The trigger is the tracked files. If there are none, that linter is not enabled. Files enter the index at
  `git add`, so a newly added language takes effect from that point.
- There are 2 entry points: `active`, which looks at the whole repository (used by the checks before a commit and
  by doctor), and `group`, which divides a given set of paths (used by the Stop hook for the edits of that
  session). Both look up the same table (`LINTERS` in crates/agents-harness/src/languages/linters.rs of agents-harness).
- Tools are resolved through mise first, then through the PATH. If the PATH came first, declaring the tools to pin
  their versions would be meaningless (→
  [Versions of CLI tools](#versions-of-cli-tools)).
- Whether reinstallation is needed is decided only by whether the tool is in mise. If being on the PATH counted as
  "sufficient", tools preinstalled on the machine would run as they are, and the declared versions would not be
  used. On a machine without mise, there is no way to reinstall, so they run with the PATH
  versions as before.
- The same file can go to 2 linters. GitHub workflows are checked both for YAML syntax and for workflow semantics,
  so they are passed to both the syntax tool and the semantics tool.
- No off-the-shelf tool is applied to `.md`. The document checks are handled by the 4 tools `harness docs`,
  `markup`, `terms`, and `claims`, which check the conventions of this repository (markup, references, and identifiers).
- What is applied is the minimal set of the harness, and style rules are not applied. If checks failed on a style
  the repository did not choose, the whole tool would be turned off. A repository that wants to add its own rules
  lists them in `[git.pre_commit] steps` as its own checks.

# Versions of CLI tools

The harness does not have its own linters and only starts the commands written in the settings, so the versions
of the tools themselves have to be decided somewhere. They are decided in `src/agents_harness/harness-tools.toml`,
which the harness owns, and mise reads it from `.config/mise/conf.d/harness-tools.toml`. It is a file separate
from `.config/mise.toml`, which lists the tools that the repository uses. In a derived
repository, sync places it as a delivered file at the same path.

They are separated because their owners differ. If the harness's tools were mixed into the project's file, they
could not be maintained by updates of the harness. Conversely, if the project's tools were written in the
harness's file, they would be lost at the next update.

- The harness owns one file, not the whole `.config/mise/conf.d/` tree. If the whole clone were made to match,
  files added to the same location by the derived repository would be deleted at every update (→
  [Locations of bundled items / What the harness owns and what the derived repository owns](./layout.md#what-the-harness-owns-and-what-the-derived-repository-owns)).
- A derived repository that wants a different version does not edit the harness's file but writes the same tool
  on the project side. When it is in both, the project side wins (measured with mise 2026.8.10 on 2026-09-21).
- mise is required in a derived repository (because the bootstrap starts the pinned version of the harness
  through mise. "配布の方式" (how it is distributed) in docs/distribution.md of
  agents-harness). The declared linter tools are used if present, and if they are not installed, things pass
  silently (→ [When the language is absent](#when-the-language-is-absent)).
- doctor (C31 of `harness doctor`) checks whether the declared tools are visible from mise.
  doctor does not install them. Running `mise install` would mean that doctor changes the state of the machine.
  If mise is not found in a derived repository, it fails. For a
  declared tool that is not installed, the installed cell becomes `missing`, and the item becomes partly implemented
  (`partial`) with exit code 1 (→ [Machines without the tools](#machines-without-the-tools)).

# Versions of the tools a linter calls

Some linters call other tools from the PATH. Unless the called tools are taken care of too, pinning the versions is
only half effective. The table (`LINTERS` in crates/agents-harness/src/languages/linters.rs of agents-harness) holds the
tools to be called, and when running, the directories of the resolved tools are placed at the head of the PATH.

- Only the directories of the tools resolved on this side are placed in front. The mise shims are not added. If
  they were added, the project's tools would also become visible, and the environment of the checks started by the
  harness would change with that repository's settings.
- When a called tool cannot be resolved, it is not dropped silently. The linter runs, but not a single check of the
  called tool is in effect, so it is reported as "not run". The form is the same as when the linter itself does not
  run, and the same state can be read in `--json`. It does not fail (→
  [Machines without the tools](#machines-without-the-tools)).
- Called tools are also installed. Even if there is no file with the target extension, if the linter is enabled,
  the called tool is installed (even in a clone that has only workflows and no `.sh`, shellcheck is installed).

actionlint ends without looking at the contents of `run:` in workflows when shellcheck is not on the PATH (measured with actionlint 1.7.12 and shellcheck 0.11.0 on 2026-09-22).

# Installing the tools

When `[linters] install` is on (enabled by default), the tools of the enabled linters that are not installed are
installed at the start of a session.

- The installation names only the tools enabled by the decision. A bare `mise install` is not used. It would also
  install the tools written in the project's mise settings (tools that the repository installs for its own
  purposes).
- No version is passed. The version is decided by the declaration, and adding `@<version>` would override the
  project's own override of the harness's declaration.
- For tools whose backend needs another program, that program is also named and installed together. Otherwise only
  that one tool is not installed, and only the guidance keeps appearing.
- The decision is based only on whether the tools are in mise, so if all are present, mise is not started. This
  keeps the second and later session starts from waiting.
- The tool of a linter that becomes enabled during a session is installed when the next session starts.
- The hook that installs is separate from the hook that reports the state. That one is expected to finish within
  about ten seconds, while installation can take minutes. If they were in the same hook, things with different kinds
  of waiting time would share one timeout.
- The checks do not install. If tools were fetched just before a commit, whether the commit succeeds would depend
  on the state of the network. Installation happens only at the start of a session, in a CI step, and when a person
  runs it by hand.

# Machines without the tools

A tool not being installed is not a failure on any path. One line with the command to install it is printed, and
the check passes. A check blocks only when a linter returns findings.

If a missing tool were a failure, both commits and doctor would stop on a machine just after cloning, in CI, and on
machines where the tools cannot be installed. That is a matter of the environment ("the tools are not installed"),
not of the repository's code.

- Hooks only return one line and do not block (only the PreToolUse guard holds blocking decisions →
  [Hooks are divided into the blocking side and the non-blocking side](./hooks.md#the-authority-to-block-is-confined-to-one-place)).
- The checks before a commit skip linters whose tools are missing and end with exit 0.
- doctor makes the cell of a declared but uninstalled tool `missing` and shows the command to install it. The item
  becomes partly implemented (`partial`), and the exit code becomes 1. The exit code of doctor is not a decision
  that blocks a commit (the hook and the checks before a commit do not fail, as above), so the matter of the
  environment and the matter of the code are not mixed. However, a CI that looks at doctor by its exit code, and the
  self-check of the harness repository (the doctor stage of `check --harness`), fail on a machine where the tools
  are not installed. CI has a step that installs the tools (see below). `defect` (it has a defect) is used only for
  a broken declaration itself (a mismatch between the table and the mise declaration, or a misspelling in the
  settings).
- A CLI that a machine happens to have (claude and codex, which T15 of doctor looks at) is not a tool declared by the
  repository, so its absence does not make the item `partial` (that CLI is excluded from the targets and shown in a
  note).

Instead, what was run and what was skipped is always shown. Otherwise, in a clone without a single tool installed,
"it passed, so the checks passed" could be read, while in fact nothing was checked. For the same reason, CI has a
step that installs the tools. CI that does not install them passes without checking anything.

# Targeting directories that start with a dot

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
  path). With bun 1.4.4 and 1.5.0 it was also exit 1, and `./` was still needed (measured 2026-12-24).
- The flat config of eslint does not skip it. No change in the target specification is needed.
- prettier receives the list of targets from `git ls-files`, so it does not scan at all.
