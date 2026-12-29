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

- Write a `bootstrap coverage` stage in `[git.pre_commit] steps`. An example is in the delivered
  docs/harness/overview.md. The runner before a commit does not know languages, so nothing is measured unless it is
  written.
- This stage's measurement also serves as the run of the tests, so do not add another stage that runs the same tests
  (such as `cargo test`). They would run twice. Without `--always`, a commit that adds no `.rs` line runs no test.
- Place a `bootstrap coverage --install` stage in CI, which installs the tools. An example is in the delivered CI
  workflow. Without it, doctor becomes `partial` and CI fails.

C34 of doctor makes a clone without the tools `partial` and prints the install command (→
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
  [The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)), so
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
"The test coverage is stopped before a commit by the share of changed lines, and the share of the whole and the previous value are not made conditions to stop"
and others in docs/decisions/languages.md of agents-harness.

# Code size

`harness size` measures the code size of the languages that are present, and stops what is over its limit
(crates/agents-harness/src/size/ of agents-harness). The table of the languages has its source of truth in `SIZES` of
crates/agents-harness/src/languages/size.rs of agents-harness, and is not copied into documents
(→ [Writing documents / Do not copy setting values and lists into documents](./documentation.md#do-not-copy-setting-values-and-lists-into-documents)).
The languages for now are Rust and TypeScript, and another language adds a row to the table and a measurer.

- There are 3 items: the size of a file, the length of a function, and the number of arguments of a function. The default limits and the meaning of the
  keys have their source of truth in `size()` of crates/agents-harness/src/config/defaults.rs of agents-harness, and the settings are written in `[size]` (the
  common limits) and `[size.<language>]` (the limits of a language. 0 follows the common limit, and a negative number does not judge that item for the language).
  In every language, a blank line and a comment line are not counted.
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

CI gets no stage that installs the tools, and the `check` of CI runs the size stage written in `steps` (if the tools are missing, it prints one line and passes, and C35 of the diagnosis prints how to install).
