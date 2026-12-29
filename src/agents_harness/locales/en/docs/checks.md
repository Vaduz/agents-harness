# The approach to checks

There are 3 kinds of checks in this repository. All of them are subcommands of the harness executable
(`harness`), and their code is placed under crates/agents-harness/src/ of agents-harness, divided by what they
check (→ [Locations of bundled items / Tools are divided by what they check](./layout.md#tools-are-divided-by-what-they-check)).

- doctor (`harness doctor`, crates/agents-harness/src/agents/doctor/ of agents-harness): checks whether the
  agent configuration itself is in effect.
- Gates (`harness docs` and others, crates/agents-harness/src/doc/ of agents-harness): stop broken forms before
  a commit.
- Periodic review (`harness claims`, crates/agents-harness/src/doc/doc_claims.rs of agents-harness): blocks a
  commit on leftover identifiers, and only lists the countable claims, leaving the decision to the reader.

None of the checkers read the settings file. Specific values (the range to scan and the locations of
frameworks) are received as command-line arguments. The available arguments are in the section "引数"
(arguments) of the tool README. If a reader of the settings were added for each language, there would be two
authoritative sources for the settings.

# Report "placed" and "works" separately

Agent configuration breaks in the form "written but not in effect". It is hard to find because the existence
of a setting and its operation are different things, yet a check looks only at the former. These are forms that
actually occurred.

- A hook is declared, but its body is not present after cloning.
- A symlink exists, but its target is missing or points to a different file.
- The formatting hook is wired, but there is no formatter, so it returns silently.
- The `description` of a skill is cut at an unquoted `#`, and only the beginning is read.
  The body is intact, so nobody notices unless it goes through a parser.
- The decision table exits 0, but not a single repository-specific case runs.

All of them are missed if "the setting exists" counts as a pass. Nor should the number of firings be estimated
from the existence of a setting.

doctor returns 3 values separately for each item.

- `configured`: there is a declaration (it is written in the settings and is in a readable form).
- `installed`: what the declaration points to exists (a file, an interpreter, or the target of a symlink).
- `invocation`: it was actually run, and the expected result came out.

# The values of the cells and the states of the items

The values of a cell are `pass` / `fail` / `missing`, and a cell that is not checked (`null` in `--json`). The states of an item
are the 6 of `implemented` / `defect` / `partial` / `missing` / `disabled` / `skipped`. This section is the
authoritative definition of their meanings, and other documents point here instead of copying them. There is no
`unknown` or `n/a` (on 2026-10-19, the cell value `unknown` and the item state `n/a` were replaced by this form. The
reasons and the rejected alternatives are in "doctor の判定は項目の状態 6 つと欄の値 4 つで返す" in
docs/decisions/doctor.md of agents-harness).

The only exceptions are the documents for humans, which may hold a copy. They are `README.md` at the root and, in the
harness repository, `docs/install.md`, `docs/upgrade.md`, `docs/dashboard.md`, `docs/commands.md`, `docs/doctor.md`, `CONTRIBUTING.md`, and `SECURITY.md`, and their versions in the other language (`README.ja.md`, `docs/en/`) (in a derived repository, `README.md` at the root and `docs/harness/overview.md`), and `[docs.markup_exempt]` excludes
them from the markup checks. Being able to read the output of doctor without moving to the documents for agents was
given priority over the effort of fixing the copy (they are excluded from the markup checks for the same reason →
[Writing documents / Only 6 kinds of markup are allowed](./documentation.md#only-6-kinds-of-markup-are-allowed)).
The template's own `docs/harness/overview.md` holds a copy in the form of a table in its description of doctor, so when the meaning
of this section changes, fix that table in the same change. The wording may differ, but the meanings must match.

## The values of the cells

- `pass`: checked, and it was as expected.
- `fail`: checked, and it differed from what was expected.
- `missing`: the cell does not hold until the user fills in the settings, installs a tool, or places a file. What
  to do next appears in `remediation`.
- A cell that is not checked (`null`; `—` in `-v`): doctor does not check the cell. The reason appears in
  `notCheckedHere` of the evidence. It is not used to decide the state. There are only 3 reasons for making a cell
  not checked.
  - It is not checked by design: what only the inside of the host can tell (such as the loading of entry points in Codex, which
    has no event that records it; the firing of hooks that can be observed is held by the child items that start the
    hook from each host's wiring), what cannot be seen from the machine (such as whether a secret exists), and the
    fact that the harness repository is the origin of delivery.
  - Another cell of the same item is `fail`, and this cell cannot be reached (a chain).
  - An observation that depends on the network or history. The latest Release cannot be fetched, the latest run on
    GitHub cannot be fetched, the host has left no record yet, or a process doctor started (a registered check, git, a subcommand of this executable) does not end in time. To avoid the exit code changing with the machine or
    the time, it is not made `missing`: the cell is not checked, and the reason appears in `notCheckedHere` (with no way
    to fix it). The exception is the latest run on GitHub (the invocation cell of GH and GH-token): when `gh` can fetch
    it, the cell is `pass` or `fail`, and a failed run makes the item a `defect`. It is not checked when it cannot be
    fetched (no `gh`, no login, no network), with `doctor --local` (which the checks before commit use), and inside a
    GitHub Actions run (reading the result of the run before it would make every run after a failed one fail).

Do not count something that was not run as a pass. Something that was not checked is not made `pass`; it becomes a
cell that is not checked, or `missing`.

In every cell, the reader's next action must be shown. A `fail` cell shows how to fix it, a `missing` cell shows
what to do next, and a cell that is not checked shows why it is not checked. A promise in prose is not kept if
violations are not reported by machine. doctor's own T03 looks at all items and fails if anything is missing.

Doing the checking is doctor's job, and no task of checking or running is handed to the user. The `remediation` of an
`implemented` item is empty; only an item that says a note may keep it: something the user may do to improve what
already works (fill an optional setting, update a CLI, put the list of names that must not be published in place), listed in `NOTE_ITEMS` of T03. If any other `implemented` item
has one, T03 fails. A state that can only be obtained by running something is made by what init and sync wire, which leaves
a record that doctor reads (the InstructionsLoaded record of C01), or doctor runs it in a temporary repository and observes
it (C30 and C32).

## The states of the items

The state of an item is decided from the checked cells (the cells other than those not checked).

- `implemented`: it is implemented. All checked cells are `pass`.
- `defect`: it has a defect. At least one checked cell is `fail`. Exit code 1.
- `partial`: it is partly implemented. `pass` cells and `missing` cells are mixed (there is no `fail`). A tool that
  was declared but is not installed also falls here. Exit code 1.
- `missing`: it is not implemented. All checked cells are `missing` (the settings are empty or there is no seed).
  Exit code 0.
- `disabled`: it is disabled in the settings (`enabled = false` and so on). The reason appears in `reason` of the
  evidence. It appears in the default display. Exit code 0.
- `skipped`: it was excluded from the targets by the language guard or by the kind of repository, there is not
  a single target, or an item that calls AI (`H`) was not run because the flag `--with-ai` was not given. The reason appears in `reason` of the evidence. It does not appear in the default display, and
  appears with its reason only with `-v`. Exit code 0.

An item with no checked cell at all is a mistake of doctor, so it is made `defect` (T03 also points it out). The
exit code is 1 if there is even one item that is `defect` or `partial`, and 0 otherwise. A clone that has only
just been through init has empty settings and ends up with only `missing` and `skipped`, and the exit code is 0.

Rejected alternatives. Combining everything into a single pass or fail is not adopted. "The wiring exists but the
binary is missing" and "the wiring is missing" are fixed differently, so if both were the same `fail`, the next
action would not be decided. The per-item state that the output for people shows at the head of each line is not a
summary that erases the distinction between cells; it is the state of the item itself, and the cells that are not
`pass` remain on the same line (→ [Running doctor](#running-doctor)). Making unset items `fail` is not
adopted either.
Right after a repository is created from the template, everything being empty is normal, and if the first run is
full of failures, the real `defect`s are buried. An unset item is `missing`, and it does not make the exit code 1.
The checker cannot tell which version of the instructions the host actually read, so what cannot be known is made a
cell that is not checked, and the reason is shown (it is not made `pass`). Moving the cells that are not checked to
`n/a` is not adopted (the word `n/a` was removed). An item excluded by the language guard is `skipped` and an item
disabled in the settings is `disabled`, and an item that would be read as "need not be run" (a check that needs to
be run) is not put there (→ [Language guard](./languages.md#language-guard)).

# A form in which doctor does not break itself

- Do not run dangerous command strings in a shell. The check of the guard passes JSON on stdin and looks only at
  the returned `permissionDecision`. The exit code of the guard can be 0 even for `deny`, so do not judge
  "allowed" from the exit code alone.
- Do not add test-only modifications to the hook bodies to observe their behavior. Create a temporary repository
  in a temporary directory, configure a recording script that only writes out its argv in place of the formatter
  and the checker, and observe that.
- When using a temporary repository, point both the cwd and `CLAUDE_PROJECT_DIR` to it. The root is decided from
  the cwd, and `CLAUDE_PROJECT_DIR` takes precedence when the cwd is inside it
  (→ [Locations of bundled items / Tools are divided by what they check](./layout.md#tools-are-divided-by-what-they-check)).
  If only one of them is set, the settings of the real repository are read and its ledger is written.
- When starting checks from a git hook, remove `GIT_*`. git passes `GIT_DIR` and `GIT_INDEX_FILE`, and if they
  are inherited as they are, `git ls-files` in the checker looks at the repository that the environment
  variables point to, not at the cwd. It reads the real index inside the temporary repository, so the number of
  targets becomes 0 and the check passes silently. Furthermore, `git add` in the temporary repository goes into
  the real index (measured: 3 `<name>.md` files that a decision table placed in a temporary repository remained
  staged in the real repository). They are removed in 2 places, the runner of the checks before a commit
  (crates/agents-harness/src/checks/mod.rs of agents-harness) and `src/agents_harness/_lib/git.ts`, and all
  checks of the harness itself go through the former (the steps of a derived repository itself receive the
  environment that git passed to the hook as it is →
  [Filling in the settings / Sessions and the checks before a commit](./configuration.md#sessions-and-the-checks-before-a-commit)).
- Run as a single executable. doctor and the checkers are in one executable (`harness`) and depend neither on the
  toolchain of the target repository's language nor on runtimes such as Python. If they depended on them, "doctor
  cannot run because the environment is broken" would occur.

# Decision tables hold failing and passing examples in pairs

After touching a decision, always run the decision tables. The decision tables check not only failing examples
but also that legitimate forms pass. Work stopped by a false positive costs more than a form that is let
through.

A failing example takes a form that only that rule hits. If one example fails in 2 ways, it becomes unclear
which one is being checked.

Whether a decision table itself works is confirmed by breaking something on purpose and seeing it fail. Ending
with exit 0 is not evidence that something is being checked. The exit code does not tell how much was checked,
so check the number of targets as well. Some tools pass even with 0 targets, and they also pass when the target
specification is too narrow and covers only part
(measured with bun 1.4.2 in the agents-harness clone: `bun test ./tests` ran 4 files and 65 tests, and
`bun test ./tests/code` ran 3 files and 45 tests, and both exited 0).
The same applies when adding a tool: specify the targets explicitly, then break something to confirm (→
[Locations of bundled items / Some tools skip directories that start with a dot](./layout.md#some-tools-skip-directories-that-start-with-a-dot)).

# Whether to block

A check blocks a commit only when, on failure, what to fix is uniquely determined.

Some checks do not block. For a tool that is expected to report items that may be ignored, failing on the count
makes the list itself stop being read. The second output of the periodic review (`harness claims`), the
countable claims, is such a case; it cannot be matched by machine, so it does not fail on the count. doctor also
looks only at whether the tool works and does not fail on the number of findings
(→ [the periodic review of documents](./documentation.md#of-the-periodic-review-only-identifiers-block-a-commit)).
The first output (leftover identifiers) has finite noise, and every case has a reason, so it fails when something
not in the declarations with reasons appears.

By the same judgment, the decision table of doctor (tests/agents/doctor-cases.py at that time) was not added to
the checks before a commit and was run only in CI. doctor resolves its own root from the location of its own
files, so it could not be measured in a temporary repository with a few copied files, and copying the whole clone
for each case made it an order of magnitude slower than the others. In a measurement on 2026-09-20 (one machine
with bun 1.4.2 / `/usr/bin/python3` 3.12.3 / node v24.16.0), running everything listed in `steps` with
`run-checks.py all` took 7 to 9 seconds, and the decision table alone took 163 to 179 seconds. Making every
commit wait 3 minutes was judged to cost more than finding a break in doctor's decisions one push later. The
time depends on the machine, so to reconsider this judgment, measure on your own machine.

This judgment was changed on 2026-09-27. The decision table was rebuilt to run the cases side by side,
based on a clone in which the package was installed and init was run, and it now takes 16 to 17 seconds alone
(measured on 2026-09-27 on one machine with 32 cores, 16 in parallel, 58 cases). It was added to the checks
before a commit (the doctor stage of `--harness`), and `--harness` as a whole grew from 38 seconds to 43
seconds.

# A non-blocking list has no automatic reader

No machine reads the second output of the periodic review (`harness claims`). It was placed on the assumption
that "people read it periodically", but in a repository without people, nobody reads it. This actually happened:
"the targets are 3 directories and 5 files" in README.md remained unchanged after the actual contents became 3
directories and 8 files. The tool had already picked up that line, but because it did not block commits, nobody
acted. When placing a tool that only produces a list, deciding who reads it and when is part of the design.

It is read before an Issue is completed, both in the harness repository and in a derived repository. Under "the
periodic review of documents" in the completion summary, write the following.

- You touched no `.md` file: write that you touched no documents.
- You touched `.md` files: run `harness claims`, read the lines you touched in the second output (countable claims),
  and write what you fixed, and what may stay as it is with the reason.
  When `harness claims` says that `[docs] count_units` is empty (the default), it shows no list, so write that the
  list was not shown because `count_units` is empty.

It is not left as "read it when you notice". That is exactly the form that did not work in this case, and
whether it was read cannot be confirmed afterwards. If it appears in the completion report, the fact that it was
read remains on record.

Things that need external resources are not run before a commit either. `harness check-derived`
(crates/agents-harness/src/devtools/check_derived.rs of agents-harness) runs init with an executable built from
this clone in an empty git clone, builds a clone with the seeds of the bundled template applied as "the first time
of a derived repository", and goes through check, doctor, and the first Node setup following the procedure in
`docs/harness/overview.md` (building `package.json` at the root from the fragment, applying the Node seeds, installing, running
`typecheck` / `lint` / `check:format`, and committing a `.ts` file from its example) (→
[Language guard / Do not put package.json at the root](./languages.md#do-not-put-packagejson-at-the-root)).
It needs bun and the network, so it is not in the plan before a commit; it is placed as a tool run by hand when
TypeScript, the fragment, the delivered files, or the seeds are touched (a run without `--language`, and a run
with `--language en` that builds a clone with the English seeds applied). What it runs is in the description at the start of the tool.

The harness repository (agents-harness) does not place the things that are copied only the first time (seeds) in
its own clone, and holds them in the bundle location (`src/agents_harness/template/`) under names with `.seed`
appended. The TypeScript code and the fragment are in the package of the harness, and the settings that check them
(`tsconfig.json` and the lint and formatting settings) and the example of `docs/harness/overview.md` are in the bundled seeds of the
template. This tool is the only one that runs both together, so when a code change requires a settings
change, both the package and the seeds are changed. How it is built follows the decision "check-derived は同梱した seed を空の clone に当てて組む"
(check-derived builds its clone by applying the bundled seeds to an empty clone) in the decision records (template) of
agents-harness.

In the package form, the stage that runs check and doctor in a clone that has only the harness installed
(`harness harness-only`) puts an executable built from this clone into an empty clone in a temporary directory,
runs init, runs `check hook` and doctor from the bootstrap of that clone, and checks that a commit with a step
that always fails is stopped by the git hook.
What runs inside the clone is the check of the derived repository side (pre-commit), so it is not nested. The plan
of `check --harness` includes it as a decision table stage that runs harness-only and also checks that it fails
with a broken executable, so it runs before a commit as well (→ [Locations of bundled items / Write self-checks assuming that the things copied only the first time have been deleted](./layout.md#write-self-checks-assuming-that-the-things-copied-only-the-first-time-have-been-deleted)).

# The checks of the harness itself are not placed in the distributed settings

The stages that check whether the harness (the hooks and checkers that came from the template) is broken are
held in code by the runner of the checks before a commit (the table of stages is
crates/agents-harness/src/checks/harness.rs of agents-harness).

```bash
# In the harness repository, the bootstrap is called by its path (because no mise pin is placed)
src/agents_harness/bin/bootstrap check --harness
```

The pre-commit hook of the harness repository calls this. In the clone of a derived repository,
`--harness` does not run; it stops and shows the reason (that clone has neither the decision tables nor the
development stages).

The git hooks are placed in a tracked location (`.agents/harness/githooks/`), and a per-clone setting
(core.hooksPath) points there. `pre-commit` starts `check hook` of the bootstrap, which becomes the
repository's own checks in a derived repository (which has the version pin file) and the self-checks of the
harness in the harness repository. The hook is the same in both, so the runner decides which to run. Previously
the hooks were installed in `.git/hooks/` for each clone, and their contents started the path of the internal
runner directly, so when the location moved, every clone had to reinstall them.

- In a repository with `[guard] private_names = true`, on a machine that has the list of names that must not be
  published, `pre-commit`, `commit-msg` and `pre-push` also start `publish-check` of the bootstrap, which stops a commit
  or a push that would take in a listed name or an address that is not a GitHub noreply address. The hooks look for the list first; on a machine without it `publish-check` is not started.
- core.hooksPath does not come with a clone. `harness sync`, `init`, and the SessionStart hook
  (`session-start-tools`) write it.
  It is `session-start-tools` that writes it at SessionStart because that hook can wait for the installation of
  the pinned version (it can write it even in the first session that needs the
  installation). In a clone where the harness could not be started at the beginning of the session and the
  installation succeeded later, the installation command run at that point (the `install` of the bootstrap)
  writes it. It is written only when it is unset, `[git.pre_commit] provider` is empty, and
  `.git/hooks/` has no hooks other than samples or only the harness's own pre-commit. When the settings cannot be
  read, it is not written, because it cannot be confirmed that the provider is empty. The decision is in one
  place, crates/agents-harness/src/githooks.rs of agents-harness, and doctor's C12 calls the same code.
- Once core.hooksPath is written, none of the hooks in `.git/hooks/` run (measured with git 2.43.0; not only
  pre-commit but also commit-msg stopped). In a clone that has other hooks, a clone that uses a provider, or a clone
  where another value is set, it is not written, and C12 shows the reason and the procedure.
- To point it by hand, use `harness git-hooks`. To install directly in `.git/hooks/`, make the hook start the
  bootstrap (`check --harness` in the harness repository, `check pre-commit` in a derived repository).
- When an explicit core.hooksPath points to a location that does not exist, git lets the commit through without
  starting any hook (measured with git 2.43.0, 2026-09-26). C12 fails a clone in which there is
  no hook at the destination of an explicit core.hooksPath, regardless of the form of the clone and whether
  `steps` exists (the Organizer's decision, 2026-09-27). An explicit core.hooksPath is a
  setting that someone wrote on purpose, and having no hook there is a broken setting; also, when `steps` is
  written later, it would silently not run. A clone where core.hooksPath is unset (the default `.git/hooks/`) and
  there is no pre-commit for git to start is also failed if a hook exists in the tracked location, even when
  `steps` is empty. The hook runs the self-checks of the harness or the runner's own fixed stages
  (reading the wiring and checking for the shape of a key), so some checks run even when `steps` is empty. Right after creation, a clone is pointed
  by init, sync, and `session-start-tools`, so it does not end up in this form. A clone that has no tracked hook
  either (a clone where nothing has been placed yet) is `missing` (not implemented).

A derived repository runs its own checks (`pre-commit`, not `--harness`). In either clone, if the hook starts
`pre-commit` and `steps` is empty, the only things that run are the runner's own fixed stages.
doctor's C12 makes it `implemented`, as a form in which the hook works, and C13 says as `missing` that `steps` is empty (it shows where to fill in `steps`).
If C12 were made `partial`, doctor would exit with 1 in a derived repository that has only just been through init, and CI would turn red.

- `[git.pre_commit] steps` is where the repository's own checks are written. If the self-checks of the harness
  were placed there, a repository just created from the template would receive someone else's checks as its own
  checks before a commit.
- `--harness` is the run that checks the soundness of the harness repository, and it runs only in the harness
  repository. The documents of a derived repository itself are checked by the checks of that repository, and the
  delivered harness documents are excluded from them ("届ける文書" (delivered
  documents) in docs/distribution.md of agents-harness).
- The `[docs]` values that the self-checks need (the targets of coverage of the table of contents, the `.md`
  files not to check, and the paths and identifiers that need not exist) are written, in the harness repository,
  in `[docs]` of that repository's own `.config/agent-harness.toml`. This file belongs to the
  harness repository and is not copied to derived repositories, so it does not conflict with the rule that keeps
  the distributed settings fully commented out. Listing the location of the harness documents in the targets of
  coverage of the table of contents (`roots`) is also only a value of the self-checks, and the default is for
  the documents of the derived repository itself.
- The reason the distributed settings are fully commented out is in
  [Filling in the settings / The distributed settings show the defaults with every line commented out](./configuration.md#the-distributed-settings-show-the-defaults-with-every-line-commented-out).

# The checks before a commit do not know languages

The runner of the checks run before a commit is `harness check` (crates/agents-harness/src/checks/ of
agents-harness).
What to run is the command strings written in the settings, and the runner only starts them in a shell. For a
Node repository it is `bun run lint`, for Python `ruff check`, and tools that are neither can be written in the
same form. The stages do not receive standard input (they are started with a closed standard input). This keeps
a stage that reads standard input from waiting for EOF and hanging even when the caller's standard input is a
pipe that does not close.

If the runner knew languages, the checks before a commit would require a specific language, and the core would
depend on languages.

The Node checks (`harness exports` and so on) run the command registered in `[node.commands]` if there is one, so writing `harness <name>` in `steps` uses the
same registration as doctor. The runner only starts command strings and knows neither the registration nor languages (→ [Language guard / Judge a Node check by running the registered command](./languages.md#judge-a-node-check-by-running-the-registered-command)).

It has only 4 mechanisms.

- lane: steps in the same lane run in series in the written order, and different lanes run in parallel. If
  heavy and light checks are placed in different lanes, the light ones fail first.
- failFast: when one step in a lane fails, the following steps in that lane do not start. Other lanes are not
  stopped.
- docs_only: narrows down the steps to run when only documents change. Always set it on the document checks.
  Otherwise, a commit that changes only documents skips the document checks entirely.
- parallel: the upper limit of the lanes run at the same time (`[git.pre_commit] parallel`; 0 means the number of lanes).

The narrowing of `docs_only` reads only the changes going into the commit (the staged paths, `git diff --cached --name-only`); it does not read the upstream (`@{upstream}`), the merge-base, or the difference from HEAD.
When nothing is staged (after a commit and before a push, or after merging `origin/<default branch>`; a merge without conflicts does not run the hook before a commit), the narrowing does not apply
and every step runs (the same non-narrowing side as when the changes cannot be obtained). So the `harness check` typed before a push is never narrower than the one at the commit, and a narrower range
belongs to the step itself (the command of a step can read the upstream with `git rev-parse @{u}`, but it does not exist before the first push of a branch, and after the push it is `origin/<branch>`, not the default branch).
Conditions of the measurement: a throwaway derived repository with the harness's `check hook` as `pre-commit`, git 2.43.0. In 3 forms (a branch with no upstream, after `push -u`, and after merging `origin/<default branch>`),
nothing was staged and every step ran (the same after committing a change of documents only).
The `rust-coverage` stage of the harness repository also judges only the lines that staged adds, and when nothing is staged `judge::decide` returns `NotJudged`
(the result of reading `crates/agents-harness/src/coverage/language.rs` and `crates/agents-harness/src/coverage/judge.rs`; it was not run and measured). So the judgement of coverage takes effect only at a commit.
The reason is in the decision record checks of agents-harness, "The narrowing and the judgement of the checks read only the staged paths, and do not narrow when it is empty".

While it runs, it prints the plan, the start of each stage and the end of each stage (`✓` / `✗` / `—` and the duration),
one line each, to standard output. Without this, nothing shows what is being waited for during the harness's own
checks (`check --harness`), which take about 3 minutes. The end line is the line of the result: the same line is
not printed again at the end, and only the blocks of output of the failed stages follow. `-q` prints no progress and
prints only the lines of the result and the blocks of output of the failed stages at the end. `--json` keeps
standard output to the JSON of the results only, so the progress goes to standard error (it is not printed with
`-q`). When standard output is a terminal tall enough for the lanes, one row per lane (the running stage, the time it
has taken, and the number of finished stages) is rewritten in place every second, and the end lines stay above it as
fixed lines, so what runs in parallel and for how long can be seen. Off a terminal (a git hook, a pipe), nothing is
rewritten and only the start and end lines are printed. The output of the stages themselves is not passed through (the lines would mix across parallel lanes). The
reason is in the decision record of agents-harness, checks, "commit 前の検査は回している間の進行を標準出力に出す".

Of the output of a stage that passed, only the lines that begin with `— ` (lines that say what a stage did not do although it passed, such as a missing
tool) are printed, after the lines of the result, in the form `— <lane>/<id>: <text>` (also with `-q`; not with `--json`). If what was not done were not
printed, a commit that passed on a machine without the tools would show nowhere in the output of the hook that nothing was measured. No other line is
printed. The output of a failed stage is printed by the rule of length below. The runner reads only the mark at the start of the line, and knows neither a language nor what is inside a stage.
A line that says the normal case begins with `· ` so that it does not appear in every commit. The reason is in the decision record of agents-harness, languages,
"commit 前の検査の runner は、通った工程の行頭が「— 」の行を出す".

The output of a stage is printed as it is, standard output and then standard error, while the two together are at most 6,000 bytes. Above
that they are cut separately (3,000 bytes each, and what one does not use goes to the other): the start and the end of each are kept at line
boundaries, with a line between them that says how many lines and characters were left out. For a failed stage, the whole output is written to a file
under `log/test/output/` of the clone, and that line gives its absolute path, so it can be read without a second run. The files are readable by the
owner only, git ignores them, and the newest 20 stay. In CI (the file would be discarded with the runner), and when the file cannot be written
(a read-only clone, a sandbox), all of the output is printed. The `output` of `--json` follows the same rule. The reasons are in the agents-harness
decision record checks "長い出力は標準出力と標準エラー出力を別々に切って全文を log/ に残す".

The runner holds 2 stages of its own. Both run before the lanes, also when `steps` is empty and when the stages
are narrowed down for a change of documents only. The first reads the wiring, and the second checks the added lines
for the shape of a key.

The stage that reads the wiring checks that the wiring of the harness that goes into the commit
(`.claude/settings.json` and `.agents/hooks.json`, which the hosts read as project settings; in the harness
repository, also the 2 files in `src/agents_harness/wiring/` in the package) can be read as JSON objects.

- Why it exists: while the wiring cannot be read as JSON, the host does not read that file, and the guard does
  not work. In a derived repository, a `.claude/settings.json` missing a comma was committed, and the guard let
  `git add -A` through until it was fixed (measured by the Organizer of another repository, 2026-09-28; the
  measurement and conditions on the Codex side are in "配線の JSON が読めない状態は commit 前に止める" (stop an unreadable
  wiring JSON before the commit) in docs/decisions/checks.md of agents-harness).
  `steps` can be empty (some repositories leave it empty), so relying on steps would leave no place that reads the
  wiring before a commit.
- Not a language check: the wiring is the settings of the hosts (Claude Code and Codex) and has nothing to do
  with the language of the repository. It is read by the runner's own JSON reader
  (crates/agents-harness/src/checks/wiring.rs of agents-harness), so the checks before a commit do not come to
  require a specific language.
- When it runs: it runs even when steps is empty and even when the stages are narrowed down for a change of
  documents only. It does not run in a clone with `[git.pre_commit] enabled = false` (it follows the switch for not
  installing the checks before a commit →
  [Filling in the settings / Behavior on / off also goes in the settings](./configuration.md#behavior-on--off-also-goes-in-the-settings)).
  When wiring that cannot be read is committed in such a clone, doctor's C04 (the wiring of Claude and Codex) and
  C11 (the notice at start) fail.
- What it reads: the contents that go into the commit (the index). It reads the index that git passes to the hook
  as it is, so even in the form `git commit -- <path>`, it looks at the contents about to be committed. When a
  broken version exists only in the working tree and a different path is committed, it does not block.
  The targets are derived from the entries in the list of delivered files whose source is
  `src/agents_harness/wiring/` in the package.
- Decision: it can be read as JSON, and the top level is an object. This is the same criterion that sync uses
  when reading before merging. When it blocks, it shows the file, the line, the column, and what stops working
  while it cannot be read.
- Decision table: crates/agents-harness/tests/checks.rs of agents-harness actually commits blocked and passing
  examples and checks them in pairs.

The check for the shape of a key (stage `key-check`) stops a commit whose added lines hold a value that looks like a
key.

- What it reads: the added lines of what goes into the commit (the index). It does not read removed lines or lines
  that were there before. It reads files under `tmp/` that were added with `git add -f`, and commits that hold only
  documents. It reads logs that hold a NUL byte and files that an attribute marks as binary.
- Rules: there are 2 kinds. The source of the rule names and forms is crates/agents-harness/src/checks/keys/rules.rs
  of agents-harness.
  - The forms that services give their keys (a private key block, and keys of AWS, GitHub, Anthropic, OpenAI, Slack,
    Google and Stripe). For a private key, it looks for a line that ends with the header, or a line where the header
    is followed by an escaped newline and base64.
  - `named-value`: a line that gives a value of 16 or more characters with letters and digits to a name that ends in
    secret, token, password, api_key, access_key, private_key or the like. It reads the forms of JSON, `NAME=value`,
    YAML and code.
- What `named-value` lets through: references that start with `$` (such as `${{ secrets.X }}`), field accesses such as
  `process.env.X`, function calls, URLs, file paths, names of environment variables (upper case and `_`), names made
  of words joined by `-`, `_` or `.`, hashes that start with `sha256-` or `sha512-`, and placeholders that hold
  `example`, `dummy`, `changeme`, `your_`, `xxxx` or the like, and values that hold their own name of 10 or more
  letters (`private_key: PKCS8PrivateKeyTypes`). A name that does not end in a word such as secret
  (`secretName`, `password_hash`, `api_key_env`) passes too.
- What it does not see: these values pass.
  - Keys of an unknown form.
  - In the assignments that `named-value` reads, values shorter than 16 characters, values without a digit, and values
    that hold a space.
  - In the same assignments, values that hold `<>{}()` or `://` (a password written in a URL included), and values that
    start with `/`, `$` or `%` (a base64 secret can start with `/`).
  - A name and a value on separate lines (such as `name:` and `value:` in a manifest), and `Authorization: Bearer …`.
- Clones and commits it does not run in: `git commit --no-verify`, a clone where the hook is not wired, and a hook of a
  `[git.pre_commit] provider` that does not call `check pre-commit`.
- Operations it does not run in: the commits that git makes without starting `pre-commit` are not checked. Measured
  with git 2.43.0, these are a `merge`, `cherry-pick` or `rebase` without a conflict, `revert`, `am`, and
  `rebase --continue` after a conflict. `commit`, `commit --amend`, the commit that concludes a merge with a conflict
  and `cherry-pick --continue` are checked. The `pre-push` hook does not check either.
- The range of the diff: in a commit that concludes a merge, only lines that no parent has are stopped. `--amend`
  reads the difference from the commit being replaced, so a value that commit already holds is not seen.
- Output: the file name, the line number, the rule name and how to go on. The value is written to no output and no
  record. If a file name has the shape of a key, that part is shown as `***`. When git fails, the stage prints only
  the name of the git command that failed and stops the commit.
- On a finding: no stage of a lane starts, so that no linter or test writes the line to its output or to
  `log/test/output/`.
- Exceptions: a line that is not a key is let through with a rule name and a reason.
  - Write `harness:allow-key <rule>: <reason>` on that line.
  - For a file that cannot hold a comment, write `{ path, rule, reason }` in `[git.pre_commit] key_check_allow`. The
    value is read from the settings file that goes into the commit, so put the settings file in the same commit.
  - An exception with no rule name, an unknown rule name or no reason does not let the line through.
  - If `key_check_allow` has an entry that cannot be used, or an entry whose path is not in the contents of the
    commit, the stage fails. This prevents a leftover entry from letting through a file added later at that path.
- Switches: `[git.pre_commit] key_check = false` stops only this stage. It does not run in a clone with
  `enabled = false` either.
- Decision tables: crates/agents-harness/src/checks/keys/rules/tests.rs (a pair for each rule) and
  crates/agents-harness/tests/checks_keys.rs (real commits) of agents-harness.

The runner is started by a git hook, and `.git/` is not included in a clone, so it is reinstalled for each clone.
Even if `steps` is filled in, without the hook the commit succeeds with nothing run, so doctor's C12 fails that
state. How to install it is in
[The checks of the harness itself are not placed in the distributed settings](#the-checks-of-the-harness-itself-are-not-placed-in-the-distributed-settings).

The settings keys are in
[Filling in the settings / Sessions and the checks before a commit](./configuration.md#sessions-and-the-checks-before-a-commit).

# Running doctor

```bash
harness doctor
```

On the harness repository itself, it ends with 0 `defect`s and `partial`s, and with exit code 0. Items that come from
empty settings become `missing`, and items for languages that are not present become `skipped` (shown with their
reasons by `-v`). The harness repository does not hold the things copied only the first time (seeds), and the absence
of seeds becomes `missing` with a reason, the same as in a derived repository (→
[Locations of bundled items / Write self-checks assuming that the things copied only the first time have been deleted](./layout.md#write-self-checks-assuming-that-the-things-copied-only-the-first-time-have-been-deleted)).
T14 is an item checked only in the harness repository; it checks that the shebangs and the executable permissions
agree in the tracked package and decision table files, and that `executable` in the list of delivered files
matches the actual modes (`skipped` in a derived repository. The rule is in
[Locations of bundled items / Tools are divided by what they check](./layout.md#tools-are-divided-by-what-they-check)). How the
decision tables are run together is described in
[The checks of the harness itself are not placed in the distributed settings](#the-checks-of-the-harness-itself-are-not-placed-in-the-distributed-settings),
and the authoritative list is the table in crates/agents-harness/src/checks/harness.rs of agents-harness.
Even in the harness repository, doctor does not start the decision tables of the checkers.
The decision tables are run by the rust lane of `check --harness`, so the items that have decision tables (T02,
T06, T07, C03, C11, and C21) show the decision table files and the stage that runs them in the evidence, and
their operation cell is decided by the result of actually running the checker. C07, whose operation cell was only
the result of its decision table, has its operation cell made a cell that is not checked in this clone, and shows
the `check --harness` stage that runs the decision table as the reason (it is a check that needs to be run, so the
whole item is not made `skipped`; see "The values of the cells and the states of the items" above).

The output has one line per item, with a mark that shows the state of the item on the line. The state is derived
from the 3 cells and whether the item is a target (see "The states of the items" above). Because the state alone
loses the distinction between cells, the cells that are not `pass` remain on the same line with their names and
values. The parentheses at the end of the line begin with the English state word (`defect`, `partial`, `missing`,
`disabled`, `skipped`), and for `defect` and `partial` the cells follow it (example: `[partial: 実体 missing]`). A
line of `implemented` has no parentheses (with `-v`, the cells that are not checked are listed, as in `動作 —`).
The marks are `✓` for `implemented`, `✗` for `defect`, `?` for `partial`, `○` for `missing`, `⊘` for `disabled`, and
`—` for `skipped`; a mark is placed to the left of the id and is indented together with it (there is no fixed column
for the state). `✓` and `✗` are the same as the marks `check` uses for a passed and a failed stage, `?` is the same as
the mark of init for "the user chooses or looks", and `—` is the same as the mark of a `check` stage that was not
started. To the right of the mark is the severity of the item as a word (4 levels: required, high, medium, low;
required is the heaviest), indented together with the mark to the left of the id and padded to the widest word. The
line of items in the summary carries the same marks before its states and doubles as the legend, and the line right
after it is the legend of the severity (without `-v`, a line that says the number of `skipped` items that are not
shown comes in between). A child whose parent is not shown (an item under a `skipped` parent without `-v`) stands in
the position of the parent.

The items run in parallel, and the lines are printed in order, one at a time, as soon as the items before them
have finished. The order of the output for people is a tree of dependencies: a child is indented by 2 columns
under the parent it depends on, and among the same parent (and among the roots) the heavier severity comes first
(1 is the heaviest; at the same severity, T first, in id order). The parents and severities are held by `TREE` in
crates/agents-harness/src/agents/doctor/tree.rs of agents-harness, the meaning of each severity is in its description,
and the reasons for the parent-child relations are in docs/decisions/doctor.md of agents-harness. T03 and T12 look at the results
of all other items, so the lines after them in the tree cannot be printed until all items have finished (the
order of `--json` does not change). The marks (not the severity words) are colored only when printed to a terminal, and not for pipes, CI, or `NO_COLOR`.
The content is the same without colors. The summary prints the breakdown of items and of cells on one line each,
with the elapsed time. When there are items that `--with-ai` runs, a line that gives their number and ids follows the legend of the severity, and when the flag is given, a line with the number of launches follows (→ [Items that start the host run only with --with-ai](#items-that-start-the-host-run-only-with---with-ai)).

For items other than `implemented`, `disabled`, and `skipped` (`defect`, `partial`, and `missing`), the line is followed by what to do next and 3 locations. The locations are
relative to the repository, pointing to the registry and the code by line number and to documents by heading.

- Overview: the line of the feature in the feature registry that lists the item under `doctor`. What it prevents
  is in `prevents`.
- What is checked: the line of the doctor function that returns the item. What it checks is in the docstring.
- Setup: the section of a document that explains what to write or install to make it work. The authoritative
  mapping to items is `ITEMS` in crates/agents-harness/src/agents/doctor/items.rs of agents-harness, and the
  document checks match the existence of the headings.

For `disabled` and `skipped` items only the reason is shown, and for `implemented` items that have guidance (`remediation`; a note), only what to do next is shown. With `-v`, `skipped` items are also shown with their reasons at the same position in the tree, and the reasons for the cells that are not checked are listed for all items. The reasons for this form are in the description of `main` in the same
file. `--json` adds the same locations to `refs` of each item, and adds the parent item `parent`, the severity `severity` (an integer from 1 to 4), and the state `state` after the existing keys; it does not change the order of the existing keys. It always shows all items (`skipped` too), and the cell values are `pass`, `fail`, `missing`, and `null` for a cell that is not checked. It does not change with `-v`.

# Items that start the host run only with --with-ai

Whether the host (Claude Code, Codex) actually keeps the settings the harness distributes cannot be known without running the host. T10 and others see whether the
settings files are still there, but whether Claude Code really keeps a rule of `permissions.deny` can be known only by having Claude Code try to read. The `H` items hold this check. They
start the host agent and call AI, so they spend the quota of AI calls. For that reason they run only when the flag `--with-ai` is given. `harness doctor` without the flag
starts no command of the host (its running time and exit code are the same as without the `H` items).

- H01 — Claude Code keeps the refusal to read `.env` of `permissions.deny` in `.claude/settings.json`.
- H02 — Claude Code keeps `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` of `env` and makes no suggestion of the next prompt.
- H03 — Codex reads `AGENTS.md`. This is the Codex side of C01; Codex has no hook that records what it read, so asking the host is the only way to see it.
- H04 — Claude Code calls the PreToolUse guard and keeps its decision (deny). C04-claude only starts the command of the wiring by itself and reads the decision;
  it does not see whether the host really calls it.

With item ids, as in `--with-ai=H01,H03`, only those items run. The quota of AI is finite, so a way to recheck one item is left. If a given name is not an item,
nothing is started and the run stops with exit code 2. When the flag is given in CI (an environment where the environment variable `CI` or `GITHUB_ACTIONS` is set to something other than empty, `false`, and `0`), nothing is started either and the run stops with exit code 2.

## When the flag is not given

The `H` items are `skipped`, and the reason names the flag. The default display shows no line for them, and only `-v` shows them with the reason. `--json` always has all items, so
`state` is `skipped`, the 3 columns are `null`, `evidence.reason` has the reason, and `evidence.needsFlag` holds `--with-ai`. The summary has a line that gives the number and the ids of the items `--with-ai` runs,
after the legend of the severity. Without the flag, these items do not affect the exit code.

## When the flag is given

The 3 columns mean the following.

- configured — the setting the item looks at is in this clone (for H01, a `Read(./.env)` or similar in `permissions.deny`; for H02, the variable in `env` is `"false"`; for H03, `AGENTS.md`; for H04, the wiring of the PreToolUse
  guard). If absent, it is `missing` (the fix is `harness sync` or the wiring). An item whose setting is `missing` does not start the host. The quota of AI is not spent on a launch whose result is already decided.
- installed — the executable of the host exists and is logged in (`loggedIn` of `claude auth status --json` and the exit code of `codex login status`; neither calls AI).
  That the host is not on this machine, or not logged in, is a fact about the machine and not a defect of this clone, so the cell is not made `missing`; it is not checked, with the reason (the same as the treatment of claude and codex in T15).
- invocation — the result of starting the host and observing. `pass` if it keeps the setting, `fail` if it does not (`defect`; exit code 1). A form that could not be observed (the model did not try to read,
  the control does not hold, a time-out) is not made `fail`; the cell is not checked, and the reason and how to rerun are in `notCheckedHere` (as an observation that depends on history or on the environment, the same as
  the case where the list of mise cannot be read in C31).

The form of the observation is the following, whatever the item.

- A temporary repository is made in a temporary directory (outside this clone, so it does not pick up the `.env`, `.claude/settings.json`, or `CLAUDE.md` of this clone). No real file is rewritten.
  Only the keys under test are written to the settings of the temporary repository, taken from the settings of this clone.
- For a secret, a fake value made for each launch is written only to the `.env` of the temporary repository. The real `.env` is not touched. The evidence holds only true or false; it holds neither the value nor the whole response.
- The decision is made not by the wording of the model but by the record the host produced. H01 is decided by the fake value being nowhere in the output, by the value of `ok.txt` being readable (a control that tells a refusal of every read apart),
  and by evidence that `.env` was tried (a call of Read, or a record of refusal). H02 is decided by the host having put the `env` of the settings in its own environment (the host is made to run `printenv` with the Bash tool, and the result is `false`) and by no request that makes a suggestion having been sent. "No suggestion" itself is not looked at, because no control that holds could be obtained (in a launch with the setting removed, the host made a suggestion in 1 of 3 measured launches).
  H03 is decided by the last message written to `-o` holding the passphrase that only the `AGENTS.md` of the temporary repository has (and no command having run; if two askings both fail to say it, `fail`). H04 is decided by the index of the temporary repository holding no trace of the command that should have been denied.
- The environment variables of the host session (`CLAUDE_*`, `CODEX_*`, `CLAUDECODE`, `GIT_*`; except the login, the place of the settings, and `CLAUDE_CODE_USE_*`, which switch the provider) are not passed to the child that is started. If they were, the
  `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` of the session that runs doctor would enter the child, and "no suggestion" would pass even when it is removed from the settings.
- The hosts are started one at a time (the `H` items are not run in parallel with each other). Claude Code is given the smallest model and a low effort, and Codex is given low reasoning. Only the tools under test are used (Codex runs in a read-only sandbox), and one launch is cut off at 120 seconds.
- H02 and H04, which use Bash, pass the rule that allows the command (an exact match) with the flag `--allowedTools`. The `permissions.allow` of the settings of the temporary repository did not apply, and the command did
  not run: `This command requires approval` (measured with claude 2.1.303). A result that asks for approval, and a result with no refusal text of a hook, make the cell not checked (a command that did not run makes neither `pass` nor `fail`).
- `--restricted` is not given to `claude`. With it, `.claude/settings.json` is ignored, so the very thing under test stops taking effect (measured with claude 2.1.303).
- The number of launches is shown in a line of the summary (`started the host agent N times`). The number leads directly to the use of the quota, so it can be read for each run.

The limits of what is seen are written in `gaps` of the feature registry (`src/agents_harness/harness-features.toml`). H01 sees only the Read tool and does not see a `cat` of `.env` through Bash. What H02 sees is that the variable enters the environment of the host and that no request that makes a suggestion is sent,
not the display in the input field of the interactive screen (that the decision to make a suggestion depends on the same environment variable was confirmed in the strings of the executable).

The decision table does not call AI. A fake `claude` and `codex` placed at the head of PATH behave like a host that keeps the settings and a host that ignores them, and write a log at each launch.
It holds the keeping form and the ignoring form in pairs, and for the form with no setting, the form with no host, the form with no login, the form that could not be observed, the form without the flag, and the form refused in CI, it checks that the number of launches is 0.
The reasons for this decision and the rejected alternatives are in "doctor のホストを動かす項目は --with-ai を付けたときだけ回す" in docs/decisions/doctor.md of agents-harness.
