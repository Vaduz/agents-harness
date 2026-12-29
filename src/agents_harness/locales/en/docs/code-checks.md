# Code checks

Describes test coverage and code size, two of the checks of the code that run before a commit.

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
  [Language guard and tools / When the language is absent](./languages.md#when-the-language-is-absent)).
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

A derived repository writes a `bootstrap coverage` stage in `[git.pre_commit] steps` (it is in the example of the delivered `docs/harness/overview.md`). The runner before a commit
does not know languages, so if it is not written, nothing is measured. This stage's measurement also serves as the run of the tests, so another stage that
runs the same tests (such as `cargo test`) is not placed (it would run twice). CI gets a stage of `bootstrap coverage --install` that installs the tools
(it is in the delivered CI's example).

C34 of the diagnosis makes a clone without the tools `partial` and prints the install command (the exit code of the diagnosis is 1,
but the checks before a commit do not treat missing tools as a failure). The step that installs the tools is placed in the workflows of CI (without it,
the diagnosis would turn red with `partial` for lack of the tools).

## Lines that are counted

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

## Tools and runs of coverage

There are two tools. cargo-llvm-cov is declared in conf.d of mise (→
[Language guard and tools / Versions of CLI tools](./languages.md#versions-of-cli-tools)),
and the LLVM tools are the llvm-tools component of rustup, which is added to the toolchain of the clone.

- They are installed only in a clone that has the language, and only at the start of a session (→
  [Language guard and tools / Installing the tools](./languages.md#installing-the-tools)). With `[coverage] install = false`
  they are not installed. That they were installed, and that they could not be, are printed in one line.
- llvm-tools adds a component to a toolchain that is not the harness's own. What is added in a derived repository is the toolchain that `cargo` of that clone uses
  (the one mise manages if mise manages rust, otherwise the default of rustup). What is run is `rustup component add llvm-tools`, and the added
  component stays in the toolchain. By the user's decision (2026-10-23), the harness installs it instead of only printing.
- A missing tool is not a failure (→ [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)). It prints in one line that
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

The `check --harness` of the harness repository runs the Rust tests in one stage, which starts the test executables 8 at a time. The stage is
`rust-coverage`, under measurement (`harness coverage --always --parallel`), in a clone that has the tools, and `rust-test` in a clone without them and in a CI before
the tools are installed, so a machine that cannot measure still runs every test. No other stage runs the same tests (they would run twice). `rust-coverage` is the
only stage started with the git variables, and `rust-fmt` and `rust-clippy` are unchanged. `--parallel` is for the harness repository itself; the
`harness coverage` of a derived repository does not pass it. How the executables are run, and what was measured, is in agents-harness's docs/decisions/languages.md, under
"check --harness のテストは実行ファイルを 8 個ずつ同時に回す".

The arguments of the subcommand are `--always` (measure even when no line changed; when this step also serves as the run of the tests), `--strict`,
`--install`, `--parallel` (for the `check --harness` of the harness repository), and `--lcov <file>` (do not measure, and judge by the given report). The reasons and the rejected alternatives are in
"The test coverage is stopped before a commit by the share of changed lines, and the share of the whole and the previous value are not made conditions to stop"
and others in docs/decisions/languages.md of agents-harness.

# Code size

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
  [Language guard and tools / How a language is detected](./languages.md#how-a-language-is-detected)). If the language is absent it is not enabled and nothing is printed (→
  [Language guard and tools / When the language is absent](./languages.md#when-the-language-is-absent)).
- The language holds how it is measured, and hands the measured facts to the core in one form of JSON. Applying the limits and stopping is the core's, and does not depend on the language.
  - Rust: the size of a file is counted from its lines and needs no tool. The length and the arguments of a function are measured by the lints of `cargo clippy` (the clippy component of the toolchain), given the limits.
  - TypeScript: the bundled checker is run with bun, and measures from the syntax tree with the `typescript` package of the clone. Every item needs the checker.
- An exemption is written in `[size.exempt]` as a path and a reason. The only reason is that the file holds one semantic space and splitting it would only make files of one function or one type each.
  A row with an empty reason, and a row whose file is no longer over the limit, missing, or not counted, are stopped as rows that are not needed.
- It stops only when something is over its limit, when the exemption table has a row that is not needed, or when the measuring itself fails. Missing tools are not a failure
  (→ [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)). It prints in one line what was not measured and how to install, and lets it pass. The line starts with `— `.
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
