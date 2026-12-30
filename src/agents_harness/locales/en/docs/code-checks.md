# Code checks

Describes test coverage and code size, two of the checks of the code that run before a commit.

# Test coverage

`harness coverage` measures the test coverage of the languages in the repository, and stops a commit whose changed
lines are not tested enough. What it judges, its options and its exit codes are in `harness coverage -h`.

- The only language for now is Rust, measured with cargo-llvm-cov.
- The table of languages is `COVERAGES` in crates/agents-harness/src/languages/coverage.rs of agents-harness. The report
  is read in the lcov format, so another language adds a row to the table and a command that measures.
- If there is not a single tracked file with a name in `markers` of the table (`Cargo.toml` for Rust), the language is
  not enabled and nothing is printed (→
  [Language guard and tools / When the language is absent](./languages.md#when-the-language-is-absent)).
- The only condition that stops is the share of the changed lines that the tests ran. Write its minimum in
  `[coverage] min_changed`, and the smallest number of lines at which the share is judged in `[coverage] min_lines`.
  In a small commit one line that is not run moves the share a lot, hence the minimum number of lines.
- The changed lines are read from `git diff --cached`. Started from the git hook at a commit, it reads the index of the
  commit being made. The checks before a commit of a derived repository start it this way. Run by hand, it judges the
  staged changes.
- A file whose index and working tree differ has line numbers that do not match the code that the tests ran, so it is
  left out of the judgment, and that is said.
- `GIT_*` is not passed to the child process that runs the measurement, because the tests start git.

A derived repository sets up the following.

- Write a `bootstrap coverage --always` stage in `[git.pre_commit] steps`. An example is in the distributed
  docs/harness/overview.md. The runner before a commit does not know languages, so nothing is measured unless it is
  written.
- This stage's measurement also serves as the run of the tests, so do not add another stage that runs the same tests
  (such as `cargo test`). They would run twice.
- `--always` is there because without it no test runs for a commit that adds no `.rs` line, or in CI, where nothing is
  staged. With it, every commit that is not documents only (`.md` and `.txt`) runs the tests under measurement.
- A repository that runs its tests in another stage does not add `--always`.
- With `[coverage] enabled = false` the stage runs no test, so such a repository places a test stage of its own.
- A commit that changes only `.md` or `.txt` files that a test reads skips this stage. CI, which runs every stage,
  catches it.
- Place a `bootstrap coverage --install` stage in CI, which installs the tools. An example is in the distributed CI
  workflow.
- Without that stage, the coverage stage passes without running a test. C34 of doctor is `partial` only if a tool is
  still missing when doctor runs. When mise installs cargo-llvm-cov during the run, CI passes although no test ran.
  `--strict` makes the stage itself fail.

C34 of doctor prints a note, without changing the exit code, for a repository that has the stage without `--always`
and no stage that runs `cargo test` or `cargo nextest`. It also makes a clone without the tools `partial` and prints
the install command (→
[Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)).

## Lines that are counted

What is counted is the lines in the target of the measurement, without test code and generated code.

Test code is left out as follows.

- `tests/`, `examples/`, `benches/` and the dependencies are left out by cargo-llvm-cov.
- `#[cfg(test)]` items inside a source file are left out by the harness. If they were not, the lines of added tests,
  being run, would make the lines of the program that are not run harder to see in the share.
- The way of leaving them out is an approximation that assumes the formatting of rustfmt. If the item after
  `#[cfg(test)]` does not end with `;`, the lines up to the next line that starts with `}` at the same indentation as
  the first line of the item are left out.
- If the end is not found, it is not left out and the place is printed.
- A file that its parent declares with `#[cfg(test)] mod name;`, and a file under the `tests/` of a package (beside a
  `Cargo.toml`), are left out whatever their names.
- A file declared with a plain `mod name;` is measured as code, even when it is named `testing`.
- The checks of code size and of references to documents use the same way of telling.

Generated code is left out by writing regular expressions that match paths in `[coverage] exclude`. A regular
expression that cannot be read stops the command instead of being ignored.

To keep the coverage data of the child processes that tests start, observe the following.

- When a test starts `harness` with an emptied environment, `LLVM_PROFILE_FILE`, which cargo-llvm-cov sets, does not
  reach the child. The child's data is written to the child's working directory and deleted with the temporary clone,
  and lines that were run are counted as not run.
- When the tests of a derived repository start a child with an emptied environment, pass `LLVM_PROFILE_FILE` again.

## Tools and runs of coverage

There are two tools. cargo-llvm-cov is declared in conf.d of mise (→
[Language guard and tools / Versions of CLI tools](./languages.md#versions-of-cli-tools)). The LLVM tools are the
llvm-tools component of rustup, added to the toolchain of the clone.

- They are installed automatically only at the start of a session, and only in a clone that has the language (→
  [Language guard and tools / Installing the tools](./languages.md#installing-the-tools)).
- With `[coverage] install = false` they are not installed.
- That they were installed, and that they could not be, are printed in one line.
- llvm-tools adds a component to a toolchain that the harness does not manage. In a derived repository it is added to
  the toolchain that `cargo` of that clone uses (the one mise manages if mise manages rust, otherwise the default of
  rustup). It is added with `rustup component add llvm-tools`, and the added component stays in the toolchain.
- When the tools are missing, it does not print "passed" (→
  [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)).
- A line saying that something was not measured begins with `— `. The runner of the checks before a commit prints this
  line even for a stage that passed (→
  [Output while running and on failure](./checks.md#output-while-running-and-on-failure)), so
  it appears in the output of the hook at the commit.
- The lines for no changed line, and for too few changed lines to judge, begin with `· `, and the runner does not print
  them.
- A CI that installed the tools makes a missing tool a failure too with `harness coverage --strict`.

The measurement and the cleanup are as follows.

- The measurement is `cargo llvm-cov --workspace --no-fail-fast --lcov`, and it also serves as the run of the tests.
- The build directory for measuring (`target/llvm-cov-target`) is made for each clone.
- The build has no debug information, to make it smaller. If the caller specified `CARGO_PROFILE_DEV_DEBUG`, that is
  followed.
- Before measuring, the executables of the workspace's targets are removed, and the number removed is printed on a line
  that begins with `· `. Executables of old builds that remain do not match the line numbers of the current source.
  When it cannot find them out or cannot remove them, nothing is done and the verdict is as it was.
- When a measurement ends (whether it passed, failed or timed out; not when it could not be started),
  `cargo llvm-cov clean --profraw-only` removes the `.profraw` files of that run.
- Only the `.profraw` files are removed. The merged data and the build stay, so the next run is not slower.
- When the removal fails, it is not said and the verdict does not change. cargo-llvm-cov removes them at the start of
  the next run.
- Judging a report given with `--lcov` starts no measurement, so nothing is removed either.

The reasons and the rejected alternatives are in
"テストのカバレッジは変えた行の割合で commit の前に止め、全体の割合と前の値は止める条件にしない" (the test coverage is stopped before a commit by the
share of changed lines, and the share of the whole and the previous value are not made conditions to stop) and others in
docs/decisions/languages.md of agents-harness.

# Code size

`harness size` measures the code size of the languages in the repository, and stops what is over its limit. What it
measures, its options and its exit codes are in `harness size -h`.

- The table of languages is `SIZES` in crates/agents-harness/src/languages/size.rs of agents-harness, and it is not
  copied into documents (→
  [Writing documents / Do not copy setting values and lists
  into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
- The languages for now are Rust and TypeScript, and another language adds a row to the table and a measurer.
- The default limits and the meaning of the keys are defined in `size()` of
  crates/agents-harness/src/config/defaults.rs of agents-harness. Write the common limits in `[size]` and the limits of
  a language in `[size.<language>]`.
- The `presence` of the table decides when a language is enabled: a tracked `Cargo.toml` for Rust, and the language
  guard of Node for TypeScript (→
  [Language guard and tools / How a language is detected](./languages.md#how-a-language-is-detected)). If the language
  is absent, nothing is printed (→
  [Language guard and tools / When the language is absent](./languages.md#when-the-language-is-absent)).
- Each language holds how it is measured, and hands the measured facts to the core in one form of JSON. Applying the
  limits is the core's, and does not depend on the language.
- The lines of a Rust file are only counted, and need no tool. The length and the number of arguments of a function are
  measured by the lints of `cargo clippy` (the clippy component of the toolchain), given the limits.
- TypeScript is measured by running the bundled checker with bun, from the syntax tree of the `typescript` package of
  the clone. Every item needs the checker.
- Write a file to exempt from the limits in `[size.exempt]` as a path and a reason. The only reason is that the file
  holds one semantic space and splitting it would only make files of one function or one type each.
- A row with an empty reason, and a row whose file is not over the limit, is missing, or is not counted, is stopped as a
  row that is not needed.
- It stops when something is over its limit, when the exemption table has a row that is not needed, or when the
  measuring itself fails.
- A missing tool is not a failure. What was not measured and how to install are printed in one line that begins with
  `— ` (→ [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)). Rust
  judges the lines of a file even without clippy. TypeScript, without bun or without `typescript`, prints in one line
  that nothing was measured.

A derived repository sets up the following.

- Write a `bootstrap size` stage in `[git.pre_commit] steps`. An example is in the distributed docs/harness/overview.md.
  The runner before a commit does not know languages, so nothing is measured unless it is written.
- Put stages that use cargo in the same lane and run them one after the other. The example of the distributed
  docs/harness/overview.md puts it in the same lane as `coverage`.
- CI gets no install stage for code size. The `check` of CI runs the size stage in `steps`, and if the tools are
  missing, it prints one line and passes. C35 of doctor prints how to install.

C35 of doctor checks whether the stage is written and whether the tools are there and start.

- A clone without the tools, and a clone that has a language and no stage, are `partial`. The command that installs, or
  the stage to add, is printed.
- How doctor and the checks before a commit differ is in
  [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools).
- A clone whose `[git.pre_commit] steps` is empty does not have the stage checked. C13 says that it is empty.
