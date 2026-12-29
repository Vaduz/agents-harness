# Code checks

Describes test coverage and code size, two of the checks of the code that run before a commit.

# Test coverage

Even when processes without enough tests increased, nothing showed it in the checks before a commit, in the diagnosis, or in CI. So
`harness coverage` measures the tests of the languages that are present, and stops a commit whose changed lines the tests do not run
(crates/agents-harness/src/coverage/ of agents-harness).
The only language for now is Rust, measured with cargo-llvm-cov. The report is read in the lcov format, so another language adds a row
to the table (`COVERAGES` in crates/agents-harness/src/languages/coverage.rs of agents-harness) and a command that measures.

- The trigger is a tracked file. If there is not a single tracked file with a name in `markers` of the table (Cargo.toml for Rust), the
  language is not enabled and nothing is printed (if the language is absent, pass silently. →
  [Language guard and tools / When the language is absent](./languages.md#when-the-language-is-absent)).
- The only condition that stops is the share of changed lines. Of the lines the commit adds (the added lines of `git diff --cached`), the
  instrumented ones are counted, and the commit is stopped if the share the tests ran is below `[coverage] min_changed` (80 by default). The lines
  that were not run are listed as file:line, and the place to fix is decided as "add a test that runs that line", which fits
  [The approach to checks / Whether to block](./checks.md#whether-to-block). If the countable changed lines are fewer than `[coverage] min_lines`
  (10 by default), the share is not judged (in a small commit, one line that is not run moves the share a lot). The share of the whole is only
  printed as one line for reference, and is used neither for the decision nor for storing.
- How the changed lines are read. It reads `git diff --cached`, so this step is started in the environment of the git hook. The checks of a
  derived repository are. A file whose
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
  that are not run inside the share. The
  way of leaving them out is an approximation that relies on the shape rustfmt makes: if the item after `#[cfg(test)]` does not end with `;`,
  the lines up to the next line that starts with `}` at the same indentation as the first line of the item are left out. If the end is not
  found, it is not left out and the place is printed. A file that its parent declares with `#[cfg(test)] mod name;`, and a file
  under the `tests/` of a package (beside a `Cargo.toml`), are also left out whatever their names (a file declared with a plain `mod name;` is
  measured as code, even when it is named `testing`). The size check and the check of references to documents use the same way of telling.
- Generated code. Write regular expressions that match paths in `[coverage] exclude`. A regular expression that cannot be read stops the command
  instead of being ignored.

There is one promise for not losing the coverage data of child processes. When a test starts `harness` with an emptied environment,
`LLVM_PROFILE_FILE`, which cargo-llvm-cov sets, does not reach the child, and the child's data is written to the child's working directory and disappears with the temporary
clone. Lines that were run are counted as not run. When the tests of a derived repository start
a child with an emptied environment, pass `LLVM_PROFILE_FILE` again.

## Tools and runs of coverage

There are two tools. cargo-llvm-cov is declared in conf.d of mise (→
[Language guard and tools / Versions of CLI tools](./languages.md#versions-of-cli-tools)),
and the LLVM tools are the llvm-tools component of rustup, which is added to the toolchain of the clone.

- They are installed only in a clone that has the language, and only at the start of a session (→
  [Language guard and tools / Installing the tools](./languages.md#installing-the-tools)). With `[coverage] install = false`
  they are not installed. That they were installed, and that they could not be, are printed in one line.
- llvm-tools adds a component to a toolchain that is not the harness's own. What is added in a derived repository is the toolchain that `cargo` of that clone uses
  (the one mise manages if mise manages rust, otherwise the default of rustup). What is run is `rustup component add llvm-tools`, and the added
  component stays in the toolchain.
- A missing tool is not a failure (→ [Language guard and tools / Machines without the tools](./languages.md#machines-without-the-tools)). It prints in one line that
  nothing was measured and the command that installs the tool, and lets the commit pass. It never prints "passed". The line begins with `— `, and the runner of
  the checks before a commit prints that line even for a stage that passed (→ [The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)),
  so it appears in the output of the hook at the commit. The two lines for the normal cases, no changed line and too few changed lines to judge, begin with `· `, and the runner does not print them.
  A CI that has the tools makes a missing tool a failure too with `harness coverage --strict`.
- The measurement is `cargo llvm-cov --workspace --no-fail-fast --lcov`, and it also serves as the run of the tests. The build directory for measuring
  (target/llvm-cov-target) is made for each clone. The build has no debug information, to make it smaller. If the caller specified `CARGO_PROFILE_DEV_DEBUG`, that is followed.
- When a measurement ends (whether it passed, failed or timed out; not when it could not be started), `cargo llvm-cov clean --profraw-only` removes the raw
  measurement files (`.profraw`) of that run. Only the `.profraw` files are removed; the merged data and the build stay (the next run is not slower).
  When the removal fails, it is not said and the verdict does not change (the tool removes them at the start of the next run). Judging a report given with `--lcov` starts no measurement, so nothing is removed either.
- Before measuring, the executables of old builds of the workspace's targets are removed, and the number removed is printed on a line that begins with `· ` (when it cannot find out or cannot remove, nothing is done and the verdict is as it was).

The arguments of the subcommand are `--always` (measure even when no line changed; when this step also serves as the run of the tests), `--strict`,
`--install`, and `--lcov <file>` (do not measure, and judge by the given report). The reasons and the rejected alternatives are in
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
