# Language guard and tools

The core of the harness (the hooks, the guard, doctor, and the skills) does not depend on languages. It runs as a
single executable (`harness`) and assumes neither Node, bun, nor Python, because there is no guarantee that
toolchains are resolved on the PATH of the hooks.
The only thing a derived repository is assumed to have is mise. The bootstrap uses mise to start the pinned version of
agents-harness ("bootstrap" in docs/distribution.md of agents-harness).

The harness also bundles language-dependent tools (the Node / TypeScript checkers). The language guard decides
whether they may run. Without that decision, doctor would fail in a repository without that language, and the real
`fail`s would be buried.

# How a language is detected

doctor and the hooks use the same decision. doctor prints the reason of the decision as it is in the evidence, so that
people can read why something is not a target.

- `[node] enabled = "auto"` (the default) decides by whether `package.json` exists at the root.
- When `[node] enabled` is `true` or `false`, that value is fixed.
- `[node] runner = "auto"` decides `bun` / `pnpm` / `yarn` / `npm` from the kind of lockfile.

# When the language is absent

- When the language is absent, hooks and scripts neither deny nor fail. They pass without printing anything.
- doctor returns an item that the language guard excluded as `skipped`.
- doctor returns an item that the settings disabled as `disabled`.
- `skipped` and `disabled` are states separate from `missing` (not implemented; works once the settings are filled in).
  If they were the same state, "items that work once the settings are filled in" and "items unrelated to this
  repository" could not be told apart. The meanings of the states are in
  [doctor and checks / Aspects and item states of doctor](./checks.md#aspects-and-item-states-of-doctor).
- `skipped` is not in the default display. `-v` shows it with its reason, and `--json` always has it.
- An item that is not a target stays, with its reason, as `skipped` or `disabled`, and its item number is not removed
  from doctor (`--json` and `-v`). If it were removed, it could not be told apart from "checked and no problem".

# Registering a command for a Node check

Writing the name `exports`, `cycles`, `mocks` or `deps` in `[node] checks` runs the bundled checker with no arguments.

What differs from repository to repository, such as the conventions of a framework (`GET` and `metadata` of Next.js),
names referred to through a string, and virtual modules that the bundler resolves, is adjusted on the side of the
derived repository. The bundled checkers are not in the clone of the derived repository and cannot be imported, so
there are two ways to adjust.

- Pass flags to the bundled checker. The flags are in `harness <name> --help`.
- Run your own implementation.

Either way, register it in `[node.commands]` of `.config/agent-harness.toml` as a pair of the check name and a shell
command. How a registered command is run is in `harness <name> --help`.

- A registered name counts as a check that is run even if it is not written in `[node] checks`.
- T04 of doctor makes a registration with an empty value, and one with an unknown name, `fail`.
- Writing `harness <name>` in the `steps` before a commit uses the same registration as doctor, so the same command is
  not written in 2 places (→ [The settings file](./configuration.md#the-settings-file)). The runner before a commit
  does not know languages here either (→
  [doctor and checks / Checks before a commit](./checks.md#checks-before-a-commit)).

C16 to C19 of doctor actually run the registered command or the bundled checker and judge by the exit code.

- Exit code 0 means implemented (`implemented`).
- 127 means that the command, bun or typescript is missing. The aspect is `missing` and the item `partial`.
- Anything else means that there is a finding, and the item is `defect`. The result changes with the state of the
  code, so after a commit that produces a finding the exit code of doctor becomes 1.
- When the clone has no `node_modules`, the check is not run, and the command that installs the dependencies is printed
  (`[node] install`, or `<runner> install` if empty). The item is `partial`.
- One check times out at 120 seconds. A timeout makes the aspect not checked, with a note, because the result changes
  with the load of the machine (the mise timeouts of C08 and C31 are treated the same way).
- The 4 checks run side by side.
- They run with standard input closed, without `GIT_*`, and with the declared version of bun at the head of PATH.
- They run only when the language guard is enabled. The harness repository has no `package.json` at its root, so it
  stays `skipped` and runs nothing.

# The package.json fragment

A derived repository copies the scripts and dependencies that it adds to its root `package.json` from the fragment that
the harness distributes (package.fragment.json under .agents/harness/, the same place as the bootstrap).

- When the fragment changes with a version upgrade, it appears in the list that `sync` prints before writing. Align
  your own `package.json` at that time.
- Only the scripts and the dependencies are copied. So the scripts in the fragment give the locations of the settings
  files (the lint and formatting settings under `.config/`, and `tsconfig.json`) as arguments.
- No other keys are placed at the top level of the fragment.

# Linters by file extension

The language guard decides only whether to run the Node tools. The linter to run on files such as `.sh` and `.py` is
decided by the extensions of the tracked files.

- If there is even one tracked file with the extension, the linter is enabled. If there is none, it is not.
- A file enters the index at `git add`, so a newly added language takes effect from `git add`.
- There are 2 ways to decide the targets. `active` takes the whole repository, and the checks before a commit and
  doctor use it. `group` divides the given paths by linter, and the Stop hook uses it on the files edited in that
  session.
- Both refer to the same table (`LINTERS` in crates/agents-harness/src/languages/linters.rs of agents-harness).
- Tools are resolved through mise, then the PATH. If the PATH came first, the declared versions would not be used (→
  [Versions of CLI tools](#versions-of-cli-tools)).
- Whether to reinstall is decided only by whether the tool is in mise. If being on the PATH were enough, a tool that
  the machine already had would run, and the declared version would not be used.
- On a machine without mise nothing can be installed, so the version on the PATH runs.
- One file can be a target of 2 linters. A GitHub workflow is checked both for YAML syntax and for what the workflow
  says, so it is passed to both the syntax tool and the content tool.
- No off-the-shelf linter is applied to `.md`. Documents are checked by `harness docs`, `markup`, `terms` and `claims`,
  which check the conventions of this repository (markup, references and identifiers).
- What is applied is the minimal set of rules of the harness, and style rules are not applied, because a linter that
  fails on a style the repository did not choose gets turned off as a whole.
- A repository that adds its own rules lists them in `[git.pre_commit] steps` as its own checks.

# Versions of CLI tools

The harness bundles no linter and starts the one that mise installed (the one in PATH when there is none), so the versions of
the tools are decided by a declaration.

- The declaration of the tools the harness uses is in `.config/mise/conf.d/harness-tools.toml`, and mise reads it from
  there. `sync` distributes it to a derived repository at this path. In the harness repository, the path is a symlink to
  the declaration in the package.
- The tools that the repository uses are written in a separate file, `.config/mise.toml`, because the owners differ.
  Harness tools mixed into the project's file could not be maintained by updates of the harness. Project tools written
  in the harness's file would be lost at the next update.
- The harness manages this one file, not the whole `.config/mise/conf.d/`. If the whole directory were made to match,
  files that a derived repository added to it would be deleted at every update (→
  [Where files are / Files the harness manages and files you manage](./layout.md#files-the-harness-manages-and-files-you-manage)).
- A derived repository that wants a different version does not edit the harness's file but writes the same tool on the
  project side. For a tool in both, the project side applies (measured with mise 2026.8.10 on 2026-09-21).
- mise is required in a derived repository. The bootstrap starts the pinned version of the harness from mise ("配布の方式"
  (how it is distributed) in docs/distribution.md of agents-harness).
- The declared linter tools are used when present. What happens when they are absent is in
  [Machines without the tools](#machines-without-the-tools).
- C31 of `harness doctor` checks whether mise can see the declared tools.
- doctor does not install. Running `mise install` would mean that doctor changes the state of the machine.
- When mise is not found in a derived repository, doctor makes it `fail`.

# Versions of the tools a linter calls

Some linters call other tools from the PATH. Unless the called tools are at the declared versions too, the result of
the same linter differs from machine to machine.

- The called tools are in the table (`LINTERS` in crates/agents-harness/src/languages/linters.rs of agents-harness).
  When a linter runs, the directories of the resolved tools are placed at the head of the PATH.
- Only the directories of the tools that the harness resolved are placed at the head, and the mise shims are not added.
  If they were, the project's tools would be visible too, and the environment of the checks that the harness starts
  would change with that repository's settings.
- The linter runs even when a called tool cannot be resolved. Not a single check of the called tool runs, so it prints
  "not run".
- The form of this output is the same as when the linter itself does not run, and `--json` gives the same state. It
  does not fail (→ [Machines without the tools](#machines-without-the-tools)).
- Called tools are also installed. Even if there is no file with the target extension, the called tool is installed
  when the linter is enabled (a clone that has only workflows and no `.sh` also gets shellcheck).

actionlint ends without looking at the contents of `run:` in workflows when shellcheck is not on the PATH (measured
with actionlint 1.7.12 and shellcheck 0.11.0 on 2026-09-22).

# Installing the tools

When `[linters] install` is on (the default), the tools of the enabled linters that are not in mise are installed at
the start of a session.

- The tools to install are named. A `mise install` without options is not used, because it would also install the tools
  in the project's mise settings, which the repository uses for its own purposes.
- No version is given. With `@<version>`, a project's override of the harness's declaration would not apply. A cloud
  session (the environment variable `CLAUDE_CODE_REMOTE` is `true`) is the exception: the tools the harness declares are
  installed without reading the mise settings there, so the version the clone's settings ask for (an override included)
  is given, and the versions host is asked.
- For a tool whose backend needs another program, the name of that program is given too. Without it, that one tool is
  not installed and the guidance keeps appearing.
- The decision is only whether the tools are in mise, so when all of them are, `mise install` is not run. Second and
  later session starts do not wait.
- The tools of a linter that becomes enabled during a session are installed at the start of the next session.
- The hook that installs is separate from the hook that reports the state. The latter is expected to end within about
  a dozen or so seconds, while installing can take minutes, so in one hook they would share one timeout.
- The checks before a commit do not install. Installing just before a commit would make the success of the commit
  depend on the state of the network.
- Installation happens only at the start of a session, in a CI step, and by a manual run.

# Machines without the tools

When a tool is not installed, the distributed hooks and the checks before a commit for linters, coverage and code size do
not fail. They print the command that installs the tool, or what was not run. A linter stops a commit when it returns
findings and when its run fails (→ `harness lint -h`).
A failure would stop commits on a machine just after cloning, in CI, and on a machine where the tools cannot be
installed. That is the state of the environment, not a problem in the repository's code.

The treatment by path is as follows.

- Hooks: the Stop hook only returns one line saying that a tool is missing, and does not block. Only the PreToolUse
  guard holds blocking decisions (→
  [Blocking and advisory hooks](./hooks.md#only-the-pretooluse-guard-blocks)).
- `lint` before a commit: a linter whose tool is missing is not run, and it ends with exit code 0.
- `coverage` before a commit: it prints in one line that nothing was measured, with the command to install, and ends
  with exit code 0. With `--always`, the same line says that no test was run either. With `--strict` it fails.
- `size` before a commit: it prints in one line what was not measured, and ends with exit code 0 (→
  [Code checks / Code size](./code-checks.md#code-size)).
- `exports`, `cycles`, `mocks` and `deps`: these are exceptions and fail. `exports`, `cycles` and `mocks` end with exit
  code 127 without bun or typescript, and `deps` without bun. A repository that wrote them in `steps` has its commits
  stopped.
- doctor (`harness doctor`): for a declared tool that is not installed, it makes the installed aspect `missing` and
  prints the command to install it. The item becomes `partial` and the exit code 1. This exit code is not a decision to
  stop a commit. However, a CI that judges doctor by its exit code, and the self-check of the harness repository (the
  doctor step of `check --harness`), fail on a machine without the tools.
- `defect` of doctor: a tool that is only not installed is not `defect`. For tools, `defect` is used for a broken
  declaration itself (a mismatch between the table and the mise declaration, or a misspelling in the settings), when
  mise does not read the declaration file, for a derived repository without mise, and for a tool that fails when started.
- A CLI that a machine happens to have (claude and codex, which T15 of doctor looks at) is not a tool declared by the
  repository. Its absence does not make the item `partial`; the CLI is left out of the targets and shown in a note.
- CI: place a step that installs the tools. Without it, the linter steps pass without running the linters whose tool
  is missing. A step that judges doctor by its exit code fails only if the tool is still missing when doctor runs (mise can
  install it during the run). The coverage step is in
  [Code checks / Test coverage](./code-checks.md#test-coverage), and code size is in
  [Code checks / Code size](./code-checks.md#code-size).

What was run and what was skipped is always printed. Without that output, a pass in a clone without a single tool could
be read as "the checks passed", while in fact nothing was checked.

# Targeting directories that start with a dot

`.agents/` starts with a dot, so some scanning tools leave it out without printing anything.

- When you add a tool, specify the targets explicitly and confirm that it fails when something is broken on purpose.
- This does not apply to the harness repository, which keeps its TypeScript in `src/agents_harness/`. It applies when
  files in `.agents/` of a derived repository are included in a scan.

The measured results are as follows.

- TypeScript wildcards do not include it. With only `**/*.ts` in `include` of `tsconfig.json`, there are 0 targets.
  Specifying `.agents/**/*.ts` includes them.
- `bun test` does not include it either. `bun test .agents/…` ends with 0 targets (measured with bun 1.4.2: exit code 1
  and `N files were searched`).
- `bun test ./.agents/…` with `./` includes them, because bun reads an argument that starts with `.` as a filter, not a
  path.
- `./` is needed only for paths that start with a dot; `bun test src` and `bun test ./src` both include them.
- `bun <file>` does not need `./`. The argument is resolved as a path.
- With bun 1.4.4 and 1.5.0 it was also exit code 1, and `./` was still needed (measured 2026-12-24).
- The flat config of eslint includes it. No change to the target specification is needed.
- prettier receives the list of targets from `git ls-files`, so it does not scan by itself.
