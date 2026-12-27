# Language guard

The core of the harness (the hooks, the guard, doctor, and the skills) does not depend on languages. It runs as a
single executable (`harness`) and assumes neither Node, bun, nor Python, because there is no guarantee that
toolchains are resolved on the PATH of the hooks. The only thing a derived repository is assumed to have is mise,
which the bootstrap uses to start the pinned version of agents-harness ("mise による配布と bootstrap" (distribution
through mise) in docs/package.md of agents-harness).

On the other hand, language-dependent tools (the Node / TypeScript checkers) are also bundled. If they were placed
as they are, doctor would be full of failures in a repository without that language, and the real `fail`s would be
buried.

So the language guard decides whether a tool may run.

# The decision is in one place

`enabled` and `runner` in crates/agents-harness/src/languages/node.rs of agents-harness are the authoritative source. doctor and the hooks call the
same function, so they never disagree.
`enabled("node", root)` returns whether it is allowed and the reason, and doctor shows the reason as it is in the
evidence (to show people why something is not a target).

- `[node] enabled = "auto"` (the default): decided by whether `package.json` exists at the root.
- `true` / `false`: fixed.
- `[node] runner = "auto"`: decides `bun` / `pnpm` / `yarn` / `npm` from the kind of lockfile.

Rejected alternatives. Writing "stay silent if absent" in each checker is not adopted. The decisions would be
scattered and disagree, and the combination "doctor says it is not a target, but the hook fails" would occur. In
fact, the formatting hook of the exporting repository was implemented to stay silent when the binary was missing,
and for that reason "wired but not working" could be found only through checks.

Turning it off with environment variables is not adopted either. They can differ for each session, so the result
of doctor would change depending on who ran it and how. It would also contradict the decision that settings are in
one place (→ [One settings file](./configuration.md#one-settings-file)).

# If the language is absent, pass silently

- Hooks and scripts neither deny nor fail when the language is absent. They pass silently.
- doctor returns items excluded by the language guard as `skipped`, and items disabled in the settings as
  `disabled`. They are states separate from `missing` (not implemented; works once filled in). If they were mixed,
  "things that work once the settings are filled in" and "things unrelated to this repository" could not be read
  apart. `skipped` is not shown in the default display, and is shown with its reason only with `-v` (it is always
  in `--json`). The meanings of the states are in
  [The approach to checks / The values of the cells and the states of the items](./checks.md#the-values-of-the-cells-and-the-states-of-the-items).
- Item numbers are not removed from doctor. Items that are not targets are also kept with a reason as `skipped` or
  `disabled` (`--json` and `-v`). If they were removed, they could not be told apart from "checked and no problem".

# Judge a Node check by running the registered command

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

The rejected alternatives are in "派生リポジトリの Node の検査はコマンドを登録して回し、同梱の検査器はフラグで調整する" in docs/decisions/languages.md of agents-harness.

# Do not put package.json at the root

`[node] enabled = "auto"` is decided by whether `package.json` exists at the root, so it cannot be placed at the
root of the template itself. If it were placed there, the value would always be true, and the premise of "a
language-independent core" would break.

The `package.json` for running the unit tests of the checkers is placed in `tests/` of the harness repository. It
is not at the root, so it does not affect the language guard. It does not reach derived repositories. The scripts
and dependencies that a derived repository adds to its root `package.json` are copied from the fragment that the
harness delivers (package.fragment.json under .agents/harness/, the same place as the bootstrap). When the fragment
changes with a version upgrade, it appears in the list that sync shows before writing, so align your own
`package.json` at that time.
Only the scripts and the dependencies are copied, so the scripts in the fragment name the locations of the
settings (the lint and formatting settings under `.config/` and `tsconfig.json`) with arguments, and no other keys
are placed at the top level of the fragment. When the formatting settings were pointed to with a top-level
`"prettier"`, it was not copied, and `check:format` in a derived repository failed with the default formatting.

As a cost, `typecheck` / `lint` / `check:format` never run in the template itself.
Even if a bundled `.ts` is broken, nobody notices until a derived repository runs `bun install`.
The gap is closed in 2 ways.

- The stage that checks only the syntax (`harness ts-syntax`, crates/agents-harness/src/lint/ts_syntax.rs of
  agents-harness) runs before a commit. It only passes the text to the transpiler of bun and needs neither
  `bun install` nor the network. If bun is missing, it prints one line and passes.
- The stage that checks types, style, formatting, and even the examples of `docs/harness/overview.md` (`harness check-derived`,
  crates/agents-harness/src/devtools/check_derived.rs of agents-harness) is run by hand. It needs `bun install` and the
  network, so it is not added before a commit.

They are separated so that the blocking side does not require the network. A syntax break stops everyone in derived
repositories, so it is stopped before a commit, while style degradation can be noticed after the push (measured on
2026-09-27: a glob inside `/** … */` closed the comment, the pre-commit of a derived repository failed with a SyntaxError,
and the update was reverted).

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
  (→ [Do not put package.json at the root](#do-not-put-packagejson-at-the-root)), so the guard falls to disabled,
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

# Decide linters from file extensions

The language guard looks only at whether to run the Node tools, and nothing applied to repositories with `.sh` or
`.py`. So the linters for each extension are decided from the extensions of the tracked files.

- The authoritative table (extensions and locations → tools and commands) is `LINTERS` in
  crates/agents-harness/src/languages/linters.rs of agents-harness.
  It is copied neither into documents nor into the distributed settings (→
  [Writing documents / Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
- The trigger is the tracked files. If there are none, that linter is not enabled. Files enter the index at
  `git add`, so a newly added language takes effect from that point.
- There are 2 entry points: `active`, which looks at the whole repository (used by the checks before a commit and
  by doctor), and `group`, which divides a given set of paths (used by the Stop hook for the edits of that
  session). Both look up the same table.
- Tools are resolved through mise first, then through the PATH. If the PATH came first, declaring the tools to pin
  their versions would be meaningless (→
  [Locations of bundled items / CLI tools that the harness needs go in conf.d of mise](./layout.md#cli-tools-that-the-harness-needs-go-in-confd-of-mise)).
- Whether reinstallation is needed is decided only by whether the tool is in mise. If being on the PATH counted as
  "sufficient", tools preinstalled on the machine would run as they are, and the declared versions would not be
  used. Measured (2026-09-22, the CI of a derived repository): the GitHub runner had shellcheck and yamllint
  preinstalled, and only those 2 ran with the PATH versions while the rest ran with the declared versions. The
  sources diverged between local machines and CI, and for tools whose findings change with the version, the
  results diverged too. On a machine without mise, there is no way to reinstall, so they run with the PATH
  versions as before.
- The same file can go to 2 linters. GitHub workflows are checked both for YAML syntax and for workflow semantics,
  so they are passed to both the syntax tool and the semantics tool.
- No off-the-shelf tool is applied to `.md`. The document checks are handled by the 4 tools `harness docs`,
  `markup`, `terms`, and `claims`, which check the conventions of this repository (markup, references, and identifiers).
- What is applied is the minimal set of the harness, and style rules are not applied. If checks failed on a style
  the repository did not choose, the whole tool would be turned off. A repository that wants to add its own rules
  lists them in `[git.pre_commit] steps` as its own checks.

The measurement conditions are attached (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).
The following was measured on 2026-09-21 against the tracked files of the template itself.

- shellcheck 0.11.0, taplo 0.10.0, and actionlint 1.7.12 reported 0 findings with the defaults.
- ruff 0.16.8 reported 141 findings with the defaults, most of them about style. Narrowed to the minimal set
  (`--select E4,E7,E9,F`), there were 5, and they were real findings (fixed in another Issue).
- yamllint 1.38.0 fails on line length and document start with the defaults. With `-d relaxed`, there are only
  warnings, and it ends with exit 0.

What the tools leave in the working tree was also measured (2026-09-22, in a temporary repository created with
`git init`, with `core.excludesFile` disabled). Only ruff leaves something: when run by hand without
`--no-cache`, it creates `.ruff_cache/`. However, ruff then writes its own `.gitignore` (containing `*`) inside
it, so `git status` stays clean (it appears in `git status --ignored`). The other 4 leave nothing.
This is why the distributed `.gitignore` has no `.ruff_cache/` line.

# Tools that are called also use the declared versions

Some linters call other tools from the PATH. Unless the called tools are taken care of too, pinning the versions is
only half effective. The table (`LINTERS` in crates/agents-harness/src/languages/linters.rs of agents-harness) holds the
tools to be called, and when running, the directories of the resolved tools are placed at the head of the PATH.

- Only the directories of the tools resolved on this side are placed in front. The mise shims are not added. If
  they were added, the project's tools would also become visible, and the environment of the checks started by the
  harness would change with that repository's settings.
- When a called tool cannot be resolved, it is not dropped silently. The linter runs, but not a single check of the
  called tool is in effect, so it is reported as "not run". The form is the same as when the linter itself does not
  run, and the same state can be read in `--json`. It does not fail (→
  [Do not fail on machines without the tools](#do-not-fail-on-machines-without-the-tools)).
- Called tools are also installed. Even if there is no file with the target extension, if the linter is enabled,
  the called tool is installed (even in a clone that has only workflows and no `.sh`, shellcheck is installed).

Measured (actionlint 1.7.12, shellcheck 0.11.0, 2026-09-22, with one workflow that has an unclosed quote in
`run:`): with shellcheck on the PATH, actionlint returns
`shellcheck reported issue in this script`, and without it, it ends with no output. That is, on a machine without
the called tool, the contents of `run:` in workflows pass without anyone looking at them. In the same clone, placing
the declared version at the head of the PATH produces the finding even when shellcheck is not on the PATH.

# Do not fail on machines without the tools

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

# Tools are installed only at the start of a session

When `[linters] install` is on (enabled by default), the tools of the enabled linters that are not installed are
installed at the start of a session.

- The installation names only the tools enabled by the decision. A bare `mise install` is not used. It would also
  install the tools written in the project's mise settings (tools that the repository installs for its own
  purposes).
- No version is passed. The version is decided by the declaration, and adding `@<version>` would override the
  project's own override of the harness's declaration.
- For tools whose backend needs another program, that program is also named and installed together. Otherwise only
  that one tool is not installed, and only the guidance keeps appearing. Measured (2026-09-22, the CI of a derived
  repository): on a machine without the program that the backend of yamllint needs, only yamllint was not
  installed, and it ran with the PATH version.
- The decision is based only on whether the tools are in mise, so if all are present, mise is not started. This
  keeps the second and later session starts from waiting.
- The hook that installs is separate from the hook that reports the state. That one is expected to finish within
  about ten seconds, while installation can take minutes. If they were in the same hook, things with different kinds
  of waiting time would share one timeout.
- The checks do not install. If tools were fetched just before a commit, whether the commit succeeds would depend
  on the state of the network. Installation happens only at the start of a session, in a CI step, and when a person
  runs it by hand.

# When adding another language

Place the tools for that language in the directory for what they check (→
[Locations of bundled items / Tools are divided by what they check](./layout.md#tools-are-divided-by-what-they-check)).
Then add a marker that indicates the presence of that language to `MARKERS` in
crates/agents-harness/src/languages/node.rs of agents-harness.

Having a separate harness for each language is not adopted. The core is the same regardless of language, and it is
the main body. Splitting the harness would mean copying fixes of the core into several copies, which is exactly the
problem this harness tries to solve: "two copies going out of date separately".

# Test coverage

Even when processes without enough tests increased, nothing showed it in the checks before a commit, in the diagnosis, or in CI. So
`harness coverage` measures the tests of the languages that are present, and stops a commit whose changed lines the tests do not run
(crates/agents-harness/src/coverage/ of agents-harness). The table of how each language is measured has its source of truth in `COVERAGES`
of crates/agents-harness/src/languages/coverage.rs of agents-harness, and is not copied into documents
(→ [Writing documents / Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
The only language for now is Rust, measured with cargo-llvm-cov. The report is read in the lcov format, so another language adds a row
to the table and a command that measures.

- The trigger is a tracked file. If there is not a single tracked file with a name in `markers` of the table (Cargo.toml for Rust), the
  language is not enabled and nothing is printed (if the language is absent, pass silently. →
  [If the language is absent, pass silently](#if-the-language-is-absent-pass-silently)).
- The only condition that stops is the share of changed lines. Of the lines the commit adds (the added lines of `git diff --cached`), the
  instrumented ones are counted, and the commit is stopped if the share the tests ran is below `[coverage] min_changed` (80 by default). The lines
  that were not run are listed as file:line, and the place to fix is decided as "add a test that runs that line", which fits
  [The approach to checks / Whether to block](./checks.md#whether-to-block). If the countable changed lines are fewer than `[coverage] min_lines`
  (10 by default), the share is not judged (in a small commit, one line that is not run moves the share a lot). The share of the whole is only
  printed as one line for reference, and is used neither for the decision nor for storing.
- Rejected alternatives. A fixed value for the share of the whole: this repository is at 94.1% and a derived repository may be at 40%, so any
  value either never bites or stops every commit, and the place to fix is not decided either. Stopping when it falls below the previous value:
  the place to keep the previous value cannot be decided (in a tracked file, several Workers rewrite it at every commit and conflict; if it is
  not tracked, it differs from clone to clone). It also falls when tests are deleted or when it is measured in an environment that cannot measure,
  and the place to fix is not decided either.
- Measured values (this repository, 2026-10-23, without `#[cfg(test)]`): 94.1% for the whole. Of the 1087 lines the last 40 commits added to
  `.rs`, 94.1% were run (92.3% of 234 lines for the last 20 commits). These are totals over a range, not per commit.
- How the changed lines are read. It reads `git diff --cached`, so this step is started in the environment of the git hook. The checks of a
  derived repository are. A stage of the harness itself runs with `GIT_*` dropped, so only this stage does not drop them (`git_env`).
  Dropping them reads `.git/index` and does not see the temporary index that `git commit -- <path>` makes (what is committed). A file whose
  index and working tree differ has line numbers that do not match what the tests ran, so it is left out of the decision, and that is said.
  `GIT_*` is not passed to the child that runs the measurement (because the tests start git).

What is counted is the target of the measurement without test code and generated code.

- Test code. `tests/`, `examples/`, `benches/` and the dependencies are left out by cargo-llvm-cov. `#[cfg(test)]` items inside a source file
  are not left out, so the harness leaves them out. If it did not, the lines of added tests, being run, would hide the lines of the program
  that are not run inside the share (for this repository, the whole is 95.94% without leaving them out and 94.11% with leaving them out). The
  way of leaving them out is an approximation that relies on the shape rustfmt makes: if the item after `#[cfg(test)]` does not end with `;`,
  the lines up to the next line that starts with `}` at the same indentation as the first line of the item are left out. If the end is not
  found, it is not left out and the place is printed. A file that its parent declares with `#[cfg(test)] mod name;`, and a file
  under the `tests/` of a package (beside a `Cargo.toml`), are also left out whatever their names (a file declared with a plain `mod name;` is
  measured as code, even when it is named `testing`). The size check and the check of references to documents use the same way of telling.
- Generated code. Write regular expressions that match paths in `[coverage] exclude`. A regular expression that cannot be read stops the command
  instead of being ignored.

There is one promise for not losing the coverage data of child processes. When a test starts `harness` with an emptied environment,
`LLVM_PROFILE_FILE`, which cargo-llvm-cov sets, does not reach the child, and the child's data is written to the child's working directory and disappears with the temporary
clone. Lines that were run are counted as not run (measured, 2026-10-23: 74.7% where the whole of this repository is 94.1%). So the decision
tables of the harness repository pass `common::profile_env()` right after `env_clear()` (nothing is passed when the variable is not set).
A bare `env_clear()` is stopped by crates/agents-harness/tests/env_clear.rs of agents-harness. When the tests of a derived repository start
a child with an emptied environment, pass `LLVM_PROFILE_FILE` again in the same way. Lines that still cannot be counted are in the path started
through the bootstrap (it starts an ordinary build that is not instrumented) and in the children that the harness itself starts with an emptied environment. Lines that run only in constant evaluation (a `const fn` called at compile time) do not run at run time, so they appear among the lines that were not run.

There are two tools. cargo-llvm-cov is declared in conf.d of mise (→
[Locations of bundled items / CLI tools that the harness needs go in conf.d of mise](./layout.md#cli-tools-that-the-harness-needs-go-in-confd-of-mise)),
and the LLVM tools are the llvm-tools component of rustup, which is added to the toolchain of the clone.

- They are installed only in a clone that has the language, and only at the start of a session (→
  [Tools are installed only at the start of a session](#tools-are-installed-only-at-the-start-of-a-session)). With `[coverage] install = false`
  they are not installed. That they were installed, and that they could not be, are printed in one line.
- llvm-tools adds a component to a toolchain that is not the harness's own. What is added in a derived repository is the toolchain that `cargo` of that clone uses
  (the one mise manages if mise manages rust, otherwise the default of rustup). What is run is `rustup component add llvm-tools`, and the added
  component stays in the toolchain. By the user's decision (2026-10-23), the harness installs it instead of only printing.
- A missing tool is not a failure (→ [Do not fail on machines without the tools](#do-not-fail-on-machines-without-the-tools)). It prints in one line that
  nothing was measured and the command that installs the tool, and lets the commit pass. It never prints "passed". The line begins with `— `, and the runner of
  the checks before a commit prints that line even for a stage that passed (→ [The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)),
  so it appears in the output of the hook at the commit. The two lines for the normal cases, no changed line and too few changed lines to judge, begin with `· `, and the runner does not print them.
  A CI that has the tools makes a missing tool a failure too with `harness coverage --strict`.
- The measurement is `cargo llvm-cov --workspace --no-fail-fast --lcov`, and it also serves as the run of the tests. The build directory for measuring
  (target/llvm-cov-target) is made for each clone. The build has no debug information, to make it smaller (measured, 2026-10-23: 5.9 GB became
  4.6 GB). If the caller specified `CARGO_PROFILE_DEV_DEBUG`, that is followed.
- When a measurement ends (whether it passed, failed or timed out; not when it could not be started), `cargo llvm-cov clean --profraw-only` removes the raw
  measurement files (`.profraw`) of that run. The tool writes one for each process that ran a test and keeps them after the report is written, until the start of the next run, so left alone
  about 10,000 files and 9 GB remain in each clone (measured in this repository). Only the `.profraw` files are removed; the merged data and the build stay (the next run is not slower).
  When the removal fails, it is not said and the verdict does not change (the tool removes them at the start of the next run). Judging a report given with `--lcov` starts no measurement, so nothing is removed either.
  The reasons and the rejected alternatives are in agents-harness's docs/decisions/languages.md, under "カバレッジの測定が終われば、その実行の計測の生ファイル（.profraw）を消す".
- Before measuring, the executables of old builds of the workspace's targets are removed (those named like a package or a target that `cargo metadata --no-deps` lists, and only
  under the directories where the tool looks for executables; third-party crates and build scripts are not removed). The tool builds the report from every executable under its build directory
  whose name is a workspace target followed by a hash, and does not check that it belongs to the current build. Cargo 1.100.0 puts executables in `build/<package>/<hash>/out`, and the executables that an earlier
  cargo put in `debug/deps` stay. The `cargo clean --package` that the tool runs before measuring does not touch `debug/deps` either (in a small crate, an executable placed in `deps` under the name of the current hash
  was still there after measuring). An old executable is never run, but it carries the line numbers
  of the source it was built from, so those lines appear in the report as lines that did not run, and a changed line of today's source that lands on a comment or a blank is counted as a line the tests did not run, and the commit stops.
  The tool removes and rebuilds the current ones in the same run (measured with cargo 1.100.0 and cargo-llvm-cov 0.9.1), so removing them adds no build. The number removed is printed on a line that begins with `· `.
  When it cannot find out or cannot remove, nothing is done and the verdict is as it was.
  The reasons and the rejected alternatives are in agents-harness's docs/decisions/languages.md, under "カバレッジの測定は、測る前に、workspace の target の古い build の実行ファイルを消す".

A derived repository writes a `bootstrap coverage` stage in `[git.pre_commit] steps` (it is in the example of the delivered `docs/harness/overview.md`). The runner before a commit
does not know languages, so if it is not written, nothing is measured. This stage's measurement also serves as the run of the tests, so another stage that
runs the same tests (such as `cargo test`) is not placed (it would run twice). CI gets a stage of `bootstrap coverage --install` that installs the tools
(it is in the delivered CI's example).

The `check --harness` of the harness repository runs the Rust tests in one stage, which starts the test executables 8 at a time. The stage is
`rust-coverage`, under measurement (`harness coverage --always --parallel`), in a clone that has the tools, and `rust-test` in a clone without them and in a CI before
the tools are installed, so a machine that cannot measure still runs every test. No other stage runs the same tests (they would run twice). `rust-coverage` is the
only stage started with the git variables, and `rust-fmt` and `rust-clippy` are unchanged. `--parallel` is for the harness repository itself; the
`harness coverage` of a derived repository does not pass it. How the executables are run, and what was measured, is in agents-harness's docs/decisions/languages.md, under
"check --harness のテストは実行ファイルを 8 個ずつ同時に回す".
C34 of the diagnosis makes a clone without the tools `partial` and prints the install command (the exit code of the diagnosis is 1,
but the checks before a commit do not treat missing tools as a failure). The step that installs the tools is placed in the workflows of CI (without it,
the diagnosis would turn red with `partial` for lack of the tools).

The arguments of the subcommand are `--always` (measure even when no line changed; when this step also serves as the run of the tests), `--strict`,
`--install`, `--parallel` (for the `check --harness` of the harness repository), and `--lcov <file>` (do not measure, and judge by the given report). The reasons and the rejected alternatives are in
"The test coverage is stopped before a commit by the share of changed lines, and the share of the whole and the previous value are not made conditions to stop"
and others in docs/decisions/languages.md of agents-harness.

# Code size check

Even when files that are too large, functions that are too long and argument lists that are too long increased, nothing showed it in the checks before
a commit, in the diagnosis, or in CI. So `harness size` measures the code size of the languages that are present, and stops what is over its limit
(crates/agents-harness/src/size/ of agents-harness). The table of the languages has its source of truth in `SIZES` of
crates/agents-harness/src/languages/size.rs of agents-harness, and is not copied into documents
(→ [Writing documents / Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
The languages for now are Rust and TypeScript, and another language adds a row to the table and a measurer.

- There are 3 items: the size of a file, the length of a function, and the number of arguments of a function. The default limits and the meaning of the
  keys have their source of truth in `size()` of crates/agents-harness/src/config/defaults.rs of agents-harness, and the settings are written in `[size]` (the
  common limits) and `[size.<language>]` (the limits of a language. 0 follows the common limit, and a negative number does not judge that item for the language).
  How to count is held by the measurer of each language: for Rust, crates/agents-harness/src/size/rust/count.rs of agents-harness has the source of truth, and for
  TypeScript, src/agents_harness/code/sizeMeasure.ts of agents-harness. Neither counts a blank line or a comment line.
- The trigger is the `presence` of the table. For Rust it is a tracked `Cargo.toml`, and for TypeScript it is the language guard of Node (→
  [The decision is in one place](#the-decision-is-in-one-place)). If the language is absent it is not enabled and nothing is printed (→
  [If the language is absent, pass silently](#if-the-language-is-absent-pass-silently)).
- The language holds how it is measured, and hands the measured facts to the core in one form of JSON. Applying the limits and stopping is the core's, and does not depend on the language.
  - Rust: the size of a file is counted from its lines and needs no tool. The length and the arguments of a function are measured by the lints of `cargo clippy` (the clippy component of the toolchain), given the limits.
  - TypeScript: the bundled checker is run with bun, and measures from the syntax tree with the `typescript` package of the clone. Every item needs the checker.
- An exemption is written in `[size.exempt]` as a path and a reason. The only reason is that the file holds one semantic space and splitting it would only make files of one function or one type each.
  A row with an empty reason, and a row whose file is no longer over the limit, missing, or not counted, are stopped as rows that are not needed.
- It stops only when something is over its limit, when the exemption table has a row that is not needed, or when the measuring itself fails. Missing tools are not a failure
  (→ [Do not fail on machines without the tools](#do-not-fail-on-machines-without-the-tools)). It prints in one line what was not measured and how to install, and lets it pass. The line starts with `— `.
  Rust judges the size of a file even without clippy. TypeScript, without bun or without `typescript`, prints one line saying that nothing was measured and passes.

A derived repository writes a `bootstrap size` stage in `[git.pre_commit] steps` (it is in the example of the delivered `docs/harness/overview.md`). The runner before a commit
does not know languages, so if it is not written, nothing is measured. Stages that use cargo are put in the same lane and run one after the other (the example of the delivered `docs/harness/overview.md` puts it in the
same lane as `coverage`). C35 of the diagnosis looks at whether the stage is written and whether the tools are there and start. A clone without the tools, and a clone that has a language and no stage, are `partial`
and C35 prints the install command or the stage to add (the exit code of the diagnosis is 1, but the checks before a commit do not treat missing tools as a failure). A clone whose `[git.pre_commit] steps` is empty
does not have the stage checked (C13 says that it is empty).

CI gets no stage that installs the tools. `size` has no way to install: clippy is a component of the toolchain and `typescript` is a dependency of the clone, and neither is a tool the harness installs
(`coverage --install` exists because the harness declares the tools of the coverage and installs them). The `check` of CI runs the size stage written in `steps`. If the tools are missing it prints one line and passes,
and C35 of the diagnosis prints how to install. The reasons and the rejected alternatives are in "コードの大きさの検査は言語に依らない下位コマンド size にし限度は size の節に置く" of docs/decisions/checks.md and
"コードの大きさの検査の点検は項目 C35 にし、道具の要る言語だけ道具を見て、派生リポジトリでは size の工程の有無も見る" of docs/decisions/doctor.md of agents-harness.

# How to confirm the language guard

- In a clone without the language (no `package.json`), `harness doctor` ends with exit code 0 (no `defect` and no
  `partial`), and the Node items become `skipped`. The reason appears in the evidence and is shown with `-v`.
- In a temporary repository with `package.json` and `node_modules` added and `[node] checks` filled in, the same items are decided by the exit code of the check
  (`implemented` for 0). Without `node_modules` they are `partial`, and the command that installs the dependencies is shown.
- Writing an unknown name in `[node] checks` or `[node.commands]` makes doctor fail (misspellings are not silently ignored).
- The decision of linters from extensions is fixed by crates/agents-harness/tests/lib_languages.rs of
  agents-harness. It places files with the extension in a temporary repository and checks that the enabled linters
  are as expected (and that none is enabled in an empty clone). It does not depend on whether the tools are
  installed.
- On a machine without the tools, `harness lint` (crates/agents-harness/src/lint/ of agents-harness) lists the
  skipped linters and the commands to install them, and ends with exit 0.
