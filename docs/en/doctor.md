# doctor items

[日本語](../doctor.md#doctor-の項目)

For each item that `harness doctor` runs, this document says what it checks (the content), and what each of the three aspects (configured, installed, invocation) checks and under which conditions the state of the item is decided (the details). The items are divided into the T, C, GH and H groups; what the first letter of an id means is in [docs/en/commands.md / doctor](./commands.md#doctor).

# How to read this

- The code is the source of truth for the verdicts. This document is a guide for grasping what an item does before reading the code; it decides nothing. When you change the verdict of an item, fix its section in this document in the same commit (the comment on `ITEMS` in `crates/agents-harness/src/agents/doctor/items.rs` says so too, and the comment on `TREE` says that the severity and the parent also appear in the placement lines of the document).
- A unit test (the `tests` of `crates/agents-harness/src/agents/doctor/items.rs`, run by the test step of `check --harness`) matches the id, name, severity and parent of each item against `ITEMS` and `TREE`. If an item was added or removed, or its name, severity or parent changed, and this document does not match, the test fails before the commit. The test matches only the headings and the "Placement" lines. For the items that declare their conditions, the configured, installed and invocation lines are matched against the declarations by `harness doctor-doc` (a step of the docs lane of `check --harness`).
- What the results of an aspect (pass, fail, missing, not checked) and the states of the items (implemented, defect, partial, missing, disabled, skipped) mean, and the reasons for which an aspect may be left unchecked, are defined in [src/agents_harness/locales/en/docs/checks.md / Aspects and item states of doctor](../../src/agents_harness/locales/en/docs/checks.md#aspects-and-item-states-of-doctor), and are not copied here. The rules that decide a state from the results of the aspects are in the same document. The "State" lines below give, on top of those rules, the exceptions of each item (the conditions under which it does not apply, or under which all three aspects become missing).
- Each row of `--json` also has the references of the item (`refs`), its parent (`parent`), severity (`severity`), state (`state`) and conditions (`conditions`). The `conditions` of a skipped or disabled row is an empty array. `-v` does not change the output of `--json`, and `--local` can be used together with `--json`.
- What the severities (required, high, medium, low) and the parent (the item on whose result this item rests) mean is defined in the comment on `TREE` in `crates/agents-harness/src/agents/doctor/tree.rs`. The output lists children indented under their parent.
- The section of each item has the following lines.
  - Placement: the severity and the parent.
  - Content: what it looks at, and what it prevents.
  - configured, installed, invocation: what each of the three aspects checks, and the conditions for pass, fail, missing and not checked. These three lines (and the nested lines under them) are generated from the declarations by `harness doctor-doc --write` and are not edited by hand. Under each aspect the conditions are listed one per line. A line gives the id of the condition (the same as the `id` in `conditions` of `harness doctor --json`), the same sentence that `harness doctor -v` prints, and the reasons for which it becomes missing or not checked. `<name>` means a value that is only known at run time. "not shown in a clone where everything passes" is a condition that appears only in some clones, such as when a file that the template places is missing. "only in the harness repository" and "only in derived repositories" are conditions that exist only in the rows of that form of clone (the other form never makes them). The result of an aspect follows from the conditions: fail if any condition fails; otherwise missing if any is missing; otherwise not checked if any is not checked; pass if all pass. "always pass" means that the code puts pass in that aspect directly and the aspect has no separate observation that runs something.
  - State: besides the state that follows from the results of the aspects, the conditions for skipped, disabled and missing, and other exceptions.
  - Next step: the work that is printed. Only the items that need it have this line.
  - Source: the path of the source that inspects the item.
- For an item that is neither implemented, disabled nor skipped (defect, partial, missing), the output prints below its row "Next step", "Overview" (the row of the feature registry), "Source" (where the inspecting function is) and "Setup" (the section of the document that describes the setting or installation). `harness doctor -v` adds the reasons of the aspects that are not checked and the skipped rows. An implemented item gets no "Overview", "Source" or "Setup" even with `-v`. This document fills that gap.
- Many items look at a clone differently depending on its form (the harness repository, or a derived repository that has the harness installed). A derived repository is called a clone of the package form; in it the executable of the pinned version starts the hooks through bootstrap.
- Waiting for an external process has a limit.
  - A process started with `common::run` (git, `harness docs` and so on) has 60 seconds, and if it has not ended it is returned as timed out.
  - A timeout is told apart from a failure to start and from a child process that itself ended with exit code 127 (all three have exit code 127).
  - An item that timed out does not check the aspects that depend on that process, and gives the process and the number of seconds as the reason. The result changes with the load of the machine, so it is neither fail nor defect and has no next step. The evidence in `--json` has `timedOut: true`.
  - Findings made independently of the timeout (a mixed-up list, a missing template file and so on) are counted as they are. How each item treats it is written in the "State" line of its section.
  - Every aspect of T14 reads the index of git, so no checked aspect is left and it becomes a defect. This follows the rule that a row without a single checked aspect is an error of doctor and is a defect; T03 reports the same row, and the exit code of doctor is 1.
  - Limits other than 60 seconds: 120 seconds for the Node checkers (C16 to C19), 20 seconds for `gh run list` (GH-token) and `gh repo view` and `gh api` (GH), 30 seconds for the mise search of C08, 60 seconds for mise in C31, 10 seconds for `mise latest` in T13, and 120 seconds for starting a host in the H items. The frontmatter checker of C03 runs in the same process, not as a child process.
- The steps of the commit check `harness check` are not covered by this document.

# Content and details of each item

The items are divided into four groups by the first letter of the id. Within a group they are in the order of their ids, and each item has a `###` heading (id and name).

## The T group (consistency of the harness itself)

Items that look at whether the settings, documents and checkers that the harness distributed agree with the harness's own rules. The code is under `crates/agents-harness/src/agents/doctor/t/`, one file per item. Only T04 is returned by the same function as C16 to C19, so it is in `crates/agents-harness/src/agents/doctor/node.rs` (the conditions and the row of T04 are in `crates/agents-harness/src/agents/doctor/node/t04.rs`).

### T01 directories for work, logs, and settings

- Placement: severity 1 (required), parent none
- Content: whether `log/`, `tmp/` and `.config/` exist, git ignores the files in `log/` and `tmp/`, and git tracks the settings file `.config/agent-harness.toml`. `log/` holds the record of the files a session edited (and logs written at run time), `tmp/` holds working files, and `.config/` holds the settings file. If any of them is missing, many other items do not work correctly.
- configured:
  - `log.exists` — the directory log/ exists. missing: <path> is not in this clone (the template places it)
  - `tmp.exists` — the directory tmp/ exists. missing: <path> is not in this clone (the template places it)
  - `.config.exists` — the directory .config/ exists
  - `log.ignored` — git ignores the files in log/. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `tmp.ignored` — git ignores the files in tmp/. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `config.tracked` — git tracks .config/agent-harness.toml. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `absent_seed.configured` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- installed:
  - `log.is_dir` — the directory log/ exists. missing: <path> is not in this clone (the template places it)
  - `tmp.is_dir` — the directory tmp/ exists. missing: <path> is not in this clone (the template places it)
  - `.config.is_dir` — the directory .config/ exists
  - `absent_seed.installed` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- invocation:
  - `invocation.same_as_configured` — the same conditions as configured (nothing to run)
  - `absent_seed.invocation` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- State:
  - implemented if all three aspects pass, defect if any fails.
  - If the only cause is that a file the template places (`log/.gitkeep`, `tmp/.gitkeep`, `.gitignore`, the settings file) is not in this clone, it is missing. An `absent_seed` condition is added to each of the three aspects, all three become missing, and how to place the files is given in the next step. The results of the conditions that were checked do not change.
  - When the directory `.config/` does not exist, the rule above does not apply and it is a defect.
  - When git does not end within 60 seconds, nothing is counted as untracked or not ignored, and that aspect is not checked. If there is no other finding, configured and invocation are not checked.
  - Whether `log/.gitkeep` and `tmp/.gitkeep` are tracked appears only in the evidence of `--json`.
- Next step: one sentence for each condition that is not met, and nothing about the work of conditions that are met. The four kinds of work are: create the directory; add the lines to `.gitignore`; create `.config/`, place the settings file and track it; place the settings file and track it.
- Source: `crates/agents-harness/src/agents/doctor/t/t01.rs`

### T02 loading the settings file (TOML)

- Placement: severity 1 (required), parent T01
- Content: whether `.config/agent-harness.toml` can be read and has no key that harness does not know. If a misspelled key silently fell back to the default, you would not notice that the setting you wrote is not applied.
- configured:
  - `settings.exists` — .config/agent-harness.toml exists. missing: <path> is not in this clone (the template places it)
  - `settings.tracked` — git tracks .config/agent-harness.toml. not checked: there is no file / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `settings.loader_warning` — reading the settings gives no warning. not checked: there is no settings file to read, so there is nothing to check the loader warnings of (the defaults are in effect)
- invocation:
  - `settings.unknown_keys` — there is no key that harness does not know. not checked: there is no settings file to read, so there is nothing to check for unknown keys and keys that cannot be written (the defaults are in effect)
  - `settings.unmapped_keys` — every key that has a default can be written in TOML. not checked: there is no settings file to read, so there is nothing to check for unknown keys and keys that cannot be written (the defaults are in effect)
- State:
  - implemented if all three aspects pass, defect if any fails.
  - When there is no settings file and only a template file that init places is missing, the item is missing: configured is missing, and installed and invocation are not checked (the defaults apply, so there is nothing to read).
  - When there is no settings file and this cannot be regarded as a missing template file, configured and installed fail.
  - If there is a key that has a default in the code and cannot be written in TOML, invocation fails whether or not there is a settings file. In the case of the missing template file, invocation is not checked.
  - If the file exists and `git ls-files` times out, it is not counted as untracked, and `settings.tracked` is not checked. The next step does not ask you to place and track the file.
  - If there is no file, it fails even when `git ls-files` times out.
- Source: `crates/agents-harness/src/agents/doctor/t/t02.rs`

### T03 consistency of doctor itself

- Placement: severity 3 (medium), parent none
- Content: whether the reader of a doctor result can tell what to do next. If a fail aspect or a missing aspect has no next step, or an aspect that is not checked has no reason, the reader cannot tell what to do. It receives the rows of all the other items (including that of T12), so it runs last. In the output for people it is shown at its position in `TREE`.
- Problems it looks for: if there is none of the following, all three aspects pass; if there is any, all three fail. The condition for each kind of problem is listed under configured.
  - Item ids are duplicated.
  - There is a fail aspect and no next step.
  - There is a missing aspect and no next step.
  - There is an aspect that is not checked and no reason for it (`notCheckedHere` in the evidence).
  - A disabled or skipped item has no reason.
  - There is an item without a single checked aspect. When the row hit a timeout (`timedOut` in the evidence), a separate sentence does not call it an implementation error: it says that there is no checked aspect because an external process timed out, and to run doctor again (the evidence is `noCheckedCellTimedOut`; a row without a timeout gives `noCheckedCell`). T03 fails in both cases, and the rule that makes a row without a checked aspect a defect does not change.
  - An implemented item has a sentence that asks the user to do work. Items that may carry a note for improving something that already works (`NOTE_ITEMS` in `crates/agents-harness/src/agents/doctor/t/t03.rs`) are excluded.
  - The conditions of the aspects (those that `harness doctor -v` prints) are wrong: a condition that is not in the declarations of the item (those registered in `registered()` of `crates/agents-harness/src/agents/doctor/conditions/registry.rs`), an item in scope without a condition (a row stopped by an exception is not counted), a condition id repeated within an item, or a result of an aspect that differs from the one its conditions give.
  - Disabled and skipped rows are only checked for having a reason.
- configured:
  - `ids.unique` — item ids are not duplicated
  - `fail.has_remediation` — an item with a fail aspect has a next step
  - `missing.has_next_step` — an item with a missing aspect has a next step
  - `unchecked.has_reason` — an aspect that is not checked has a reason (notCheckedHere in the evidence)
  - `out_of_scope.has_reason` — an item out of the scope (disabled, skipped) has a reason
  - `checked_cell.exists` — no item has no checked aspect (rows that met a timeout are not counted)
  - `checked_cell.timed_out` — no item is left with no checked aspect because an outside process did not end in time
  - `implemented.no_task` — the next step of an implemented item does not ask the user to do work (except the items that may keep a note)
  - `conditions.declared` — a condition comes from a declaration of its item
  - `conditions.present` — an item in scope has conditions (rows stopped by an exception are not counted)
  - `conditions.ids_unique` — the ids of the conditions are not duplicated in an item
  - `conditions.cells_agree` — the result of an aspect is the one its conditions give
- installed:
  - `installed.same_as_configured` — the same conditions as configured (the 3 aspects have one result)
- invocation:
  - `invocation.same_as_configured` — the same conditions as configured (the 3 aspects have one result)
- State: implemented if pass, defect if there is a problem. The list of problems is given in the next step.
- Source: `crates/agents-harness/src/agents/doctor/t/t03.rs`

### T04 names in [node] checks

- Placement: severity 2 (high), parent T05
- Content: whether the names written in `[node] checks` and the names registered in `[node.commands]` are names of the bundled Node checkers (exports, cycles, mocks, deps), so that a misspelling does not silently mean "do not run".
- When a row appears: only when `[node] checks` has an unknown name, or `[node.commands]` has an unknown name, an empty value or a value that is not a string. Otherwise the T04 row appears neither in the output nor in the JSON (the C16 to C19 side runs the listed checkers).
- configured:
  - `checks.known` — every name in [node] checks is the name of a bundled checker (exports, cycles, mocks, deps)
  - `commands.known` — every name in [node.commands] is the name of a bundled checker, and its value is a non-empty string
- installed:
  - `installed.same_as_configured` — the same conditions as configured (the 3 aspects have one result)
- invocation:
  - `invocation.same_as_configured` — the same conditions as configured (the 3 aspects have one result)
- State: a defect whenever the row appears, with all three aspects fail. It looks at unknown names in `[node] checks`, unknown names in `[node.commands]`, and empty or non-string commands. Fixing the unknown name removes the row.
- Source: `crates/agents-harness/src/agents/doctor/node.rs` (`check_node_checks` returns it together with C16 to C19); the conditions and the row are in `crates/agents-harness/src/agents/doctor/node/t04.rs`

### T05 consistency of the checkers and package.fragment.json

- Placement: severity 2 (high), parent none
- Content: whether the bodies of the Node checkers, the scripts of `src/agents_harness/package.fragment.json`, the table of subcommands and the names in `[node] checks` agree. If any of them is off, a check written in the settings does not start. It is inspected in the harness repository; in a clone of the package form these are inside the package, so it is skipped.
- configured:
  - `places.intact` — the directories of the Node tools are complete (neither only some of them are missing, nor are they missing with [node] enabled = true) (only in the harness repository)
  - `fragment.readable` — package.fragment.json can be read (only in the harness repository)
- installed:
  - `installed.same_as_configured` — the conditions of configured hold (if they do not, the conditions of the checkers are not checked) (only in the harness repository)
  - `exports.checker.file` — the file of the checker exports exists (only in the harness repository)
  - `cycles.checker.file` — the file of the checker cycles exists (only in the harness repository)
  - `mocks.checker.file` — the file of the checker mocks exists (only in the harness repository)
  - `deps.checker.file` — the file of the checker deps exists (only in the harness repository)
  - `exports.script.declared` — the fragment has a script check:exports (only in the harness repository)
  - `cycles.script.declared` — the fragment has a script check:cycles (only in the harness repository)
  - `mocks.script.declared` — the fragment has a script check:mocks (only in the harness repository)
  - `deps.script.declared` — the fragment has a script check:deps (only in the harness repository)
  - `exports.script.calls` — check:exports of the fragment calls the subcommand (.agents/harness/bin/bootstrap exports) (only in the harness repository). not checked: <name> has no check:<name> script in the fragment, so this is not checked
  - `cycles.script.calls` — check:cycles of the fragment calls the subcommand (.agents/harness/bin/bootstrap cycles) (only in the harness repository). not checked: <name> has no check:<name> script in the fragment, so this is not checked
  - `mocks.script.calls` — check:mocks of the fragment calls the subcommand (.agents/harness/bin/bootstrap mocks) (only in the harness repository). not checked: <name> has no check:<name> script in the fragment, so this is not checked
  - `deps.script.calls` — check:deps of the fragment calls the subcommand (.agents/harness/bin/bootstrap deps) (only in the harness repository). not checked: <name> has no check:<name> script in the fragment, so this is not checked
  - `exports.table.points` — the destination of the subcommand exports in the table points at the checker (only in the harness repository)
  - `cycles.table.points` — the destination of the subcommand cycles in the table points at the checker (only in the harness repository)
  - `mocks.table.points` — the destination of the subcommand mocks in the table points at the checker (only in the harness repository)
  - `deps.table.points` — the destination of the subcommand deps in the table points at the checker (only in the harness repository)
  - `<name>.checks.known` — <name> in [node] checks has a checker (one for each name) (only in the harness repository)
- invocation:
  - `invocation.same_as_installed` — the same conditions as installed (the checkers themselves are not run) (only in the harness repository)
- State:
  - implemented or defect.
  - installed and invocation are decided by the same conditions: pass if there is no inconsistency, fail if there is one.
  - When the fragment cannot be read, when only part of the directory of the Node tools is missing, or when `[node] enabled = true` but the tools are missing, all three aspects fail. `places.intact` or `fragment.readable` under configured fails, and installed and invocation follow it. The conditions of the individual checkers are not listed in the row, because nothing can proceed.
  - When the whole directory of the Node tools is missing and `[node] enabled = true` is not set, it is skipped. The reason says that this is a clone where the tools were removed because they are not used.
  - A file that the template places (a seed) and that is not in this clone is not counted as missing.
- Source: `crates/agents-harness/src/agents/doctor/t/t05.rs`

### T06 notation of the documents

- Placement: severity 3 (medium), parent C21
- Content: whether the tracked `.md` files use only the six kinds of notation that may be used. The checker (`harness markup`) is applied to the same range inside doctor, to inspect that it runs and what it returns. The checker decides the verdict.
- What it inspects: the tracked `.md` files except those in `[docs.markup_exempt]` and `[docs.markup_exempt_dirs]` (distributed files are not targets either). The list of targets is the one the checker uses; T06 does not select again. So names that are not ASCII also match the names written in the exemption table, and `targets` in the evidence matches the number of files the checker reads. The time limit for getting the list is 15 seconds, the same as the checker's. configured and installed have nothing to check, because the checker is built into the executable, and always pass.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass)
- invocation:
  - `markup.exit_zero` — running the same check as `harness markup` ends with exit code 0. not checked: <process> did not end in 15 seconds, so it is not checked (doctor does not wait for a process longer than 15 seconds)
- State:
  - implemented if pass, defect if fail.
  - disabled if `[docs] enabled = false`.
  - skipped if no tracked `.md` file is left after removing those in the exemption table. The same when `git ls-files` failed and the list is empty.
  - Distributed files are not removed in this decision. If only distributed files remain, the checker runs and passes with 0 targets.
  - When `git ls-files` times out, it cannot be said that there is no `.md` file, so the item is not skipped and the checker is not run. invocation is not checked and the item is implemented.
- Next step: to run `harness markup` and fix the notation, and the line that writes a file you do not fix into `[docs.markup_exempt]`. When a file with findings is in a directory, also the line that writes the directory into `[docs.markup_exempt_dirs]`.
- Source: `crates/agents-harness/src/agents/doctor/t/t06.rs`

### T07 periodic review of the documents (findings do not fail it)

- Placement: severity 4 (low), parent C21
- Content: whether the periodic review (`harness claims`), which brings out leftovers such as identifiers, runs. The number of findings does not decide anything. The only result of the review that stops a commit is a leftover identifier, and doctor does not run it as a blocking check.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass)
- invocation:
  - `claims.counted_docs` — the periodic review (`harness claims`) took at least one .md as its target
- State: implemented if pass, defect if fail. disabled if `[docs] enabled = false`. In a clone other than the harness repository, skipped when there are no target `.md` files.
- Source: `crates/agents-harness/src/agents/doctor/t/t07.rs`

### T08 no repository-specific values in deny messages

- Placement: severity 3 (medium), parent C04-claude
- Content: whether the deny / ask messages of the guard contain an ADR number of the repository they were exported from, written directly. In a derived repository it is a number that points at nothing.
- What it reads: installed is whether the table of string literals in the bundled hook bodies could be read. In the harness repository it reads the table of the running executable; in a clone of the package form it has the executable in the place of the pinned version print the table. It fails if not a single literal can be read. invocation passes if the messages read contain no pair of `ADR` and a four-digit number, and fails if they do. The messages looked at are the string literals of the hook bodies and their bundled translations. Comments and doc comments are not looked at (the document checks do). When installed fails there is nothing to scan, so invocation is not checked. configured has nothing to check and always passes.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `hook_table.read` — at least one entry of the list of string literals of the bundled hook bodies can be read. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- invocation:
  - `deny.no_adr_number` — the text that was read has no pair of `ADR` and a 4-digit number. not checked: the list of strings of the hook bodies cannot be read, so there is nothing to check (installed is fail) / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. If `__hooks literals` of the pinned version times out, installed and invocation are not checked (it is said neither that they cannot be read nor that there are no leftovers).
- Source: `crates/agents-harness/src/agents/doctor/t/t08.rs`

### T09 default values in the comments of the distributed settings file

- Placement: severity 3 (medium), parent T02
- Content: the settings file that the harness distributes shows the defaults with every line commented out. Whether the values in those comments equal the defaults in the code, and whether a key that has a default in the code lacks a comment line. If they drift apart, a user who reads the file assumes a wrong default.
- What it inspects: whether the settings file can be read, whether the lines with the comment marks removed can be read as TOML table by table, and whether the values in the comments equal the defaults in the code. A key whose line or table header is merely absent is not a problem; the line to add is printed as a note in the next step.
- configured:
  - `config.readable` — the distributed settings file (.config/agent-harness.toml) exists and can be read. missing: <path> is absent (the distributed form is a settings file with every line commented out)
  - `declined.configured.fixed` — nothing is checked in this aspect (always pass) (only in a clone that declined the settings unit config)
- installed:
  - `installed.file_ready` — the distributed settings file can be read (if not, the commented lines are not checked). not checked: <path> is absent, so there is nothing to compare with the defaults in the comments
  - `commented.parses` — the uncommented lines can be read as TOML, table by table
  - `declined.installed.fixed` — nothing is checked in this aspect (always pass) (only in a clone that declined the settings unit config)
- invocation:
  - `invocation.commented_ready` — the commented lines of the distributed settings can be read as TOML (if not, they are not compared with the defaults). not checked: <path> is absent, so there is nothing to compare with the defaults in the comments
  - `defaults.agree` — the values in the comments are the same as the defaults in the code
  - `declined.no_default_copy` — no key that was uncommented and written has the same value as the default in the code (only in a clone that declined the settings unit config)
- State:
  - implemented if all three aspects pass (there may be a note about keys without a line). defect if any fails.
  - If there is no settings file, it is missing: configured is missing, and installed and invocation are not checked.
  - If the file exists and cannot be read, all three aspects fail.
- A clone that declined the settings unit `config`: it does not use the distributed form, so the comments are not compared with the code. invocation fails only when a key written without a comment mark has the same value as the default in the code. `[language] repository` is excluded, because it is to be written even when it equals the default. When there is no settings file, or it cannot be read or is not TOML, all three aspects pass and T02 reports it. A section with a value of the wrong type is not compared with the defaults (T02 reports it).
- Source: `crates/agents-harness/src/agents/doctor/t/t09.rs`

### T10 boundary between the files of the harness and of the derived repository

- Placement: severity 3 (medium), parent none
- Content: whether the boundary between the files that the harness distributed and the files that the derived repository owns is kept. How it is looked at depends on the form of the clone.
- What it looks at: depends on the form of the clone. In the harness repository (the source of the distribution) it looks only at whether the list of the boundary (the template manifest) can be read; it does not compare with the distributed files (`template-ledger --check` looks at mismatches between the manifest and the bundle). In a clone of the package form it looks at the list of distributed files in the pin file, the kinds that the distributed files must include (bootstrap among them), whether the pinned version can be started, and the `sync --check` of the distributed bootstrap. When the pinned version cannot be started, or there is no bootstrap, invocation is not checked.
- configured:
  - `harness.ledger.readable` — the list of boundaries (the template manifest) exists and can be read (only in the harness repository)
  - `pin.delivered` — the pin file (.agents/harness/harness-pin.toml) has the list of distributed files (delivered) (only in derived repositories)
- installed:
  - `harness.installed.fixed` — nothing is checked in this aspect (always pass) (only in the harness repository)
  - `required.present` — the kinds that the distributed files must contain (the bootstrap is one of them) are in the clone (only in derived repositories)
  - `install.launchable` — the executable of the pinned version can be launched (only in derived repositories)
- invocation:
  - `harness.sync.compared` — the distributed files match the pinned version (only in the harness repository). not checked: the harness repository is the source of the distribution, so it is not compared with distributed files
  - `sync.check_exit_zero` — `sync --check` of the distributed bootstrap ends with exit code 0 (only in derived repositories). not checked: installed is fail (the pinned version cannot be started), so invocation is not checked / <reason> / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. In the harness repository invocation is not checked. In the package form, if `sync --check` times out, invocation is not checked (it is not counted as a mismatch).
- Source: `crates/agents-harness/src/agents/doctor/t/t10.rs`

### T12 mismatch between the feature registry and this clone

- Placement: severity 3 (medium), parent none
- Content: whether the feature registry of the harness (`src/agents_harness/harness-features.toml`) agrees with what is really in this clone and with the items of doctor. For each feature the registry lists the files it owns, the doctor items that check it and the tools it needs. Only the harness repository has it, so it is skipped in a clone of the package form. It looks at the rows of the other items, so it is evaluated before T03 and after all the other items. In the output for people it appears at its position in `TREE`.
- What it looks at: whether the registry exists, can be read and lists at least one feature. Whether no two features have the same id. Whether every file that the registry lists as owned by the harness really exists (a file that the template places and this clone does not have is not a problem; it is left in the evidence as a fact). Whether every doctor item id the registry lists exists, and whether no existing doctor item is left out by all features. If the registry cannot be read, there is nothing to compare the other aspects with, and all three fail.
- configured:
  - `registry.read.configured` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
  - `ids.unique` — every feature id of the registry belongs to one feature only (only in the harness repository)
- installed:
  - `registry.read.installed` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
  - `files.exist` — every file the registry lists as owned by the harness exists (only in the harness repository)
- invocation:
  - `registry.read.invocation` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
  - `items.resolve` — every doctor item id the registry lists exists (only in the harness repository)
  - `items.claimed` — no feature leaves out a doctor item that exists (only in the harness repository)
- State: implemented or defect. A feature that has no way of verification (neither a doctor item nor a case table) is not a problem; it is given as a note in the next step. If the registry is missing, cannot be read or has no feature, all three aspects fail (defect).
- Source: `crates/agents-harness/src/agents/doctor/t/t12.rs`

### T13 lag of the harness version (difference from the latest Release)

- Placement: severity 4 (low), parent none
- Content: in a clone of the package form, whether the pinned version is the latest Release, whether it is installed, and whether the `harness` called by name starts the pinned version. The harness repository is the source of the distribution and pins no version, so it is skipped.
- configured:
  - `pinned` — the version of github:Vaduz/agents-harness is pinned in .config/mise/conf.d/agents-harness.toml (only in derived repositories)
  - `latest` — the pinned version is the latest Release (the query includes the Releases hidden by minimum_release_age) (only in derived repositories). not checked: there is no pinned version (pinned fails), so it is not compared with the latest Release / the latest Release is unknown (<reason>) / there is a newer Release <version> hidden by minimum_release_age (published only recently), so the pinned version cannot be said to be the latest
- installed:
  - `installed` — the pinned version is installed, and its directory has the executable harness (only in derived repositories). not checked: there is no pinned version (configured is fail), so it is not checked whether it is installed or whether it starts
- invocation:
  - `bin_paths.provided` — mise bin-paths in the clone returns harness of github:Vaduz/agents-harness (only in derived repositories). not checked: there is no pinned version (configured is fail), so it is not checked whether it is installed or whether it starts / installed is fail (the pinned version cannot be started), so invocation is not checked / cannot run mise bin-paths (<reason>)
  - `bin_paths.only_pinned` — the executables harness that mise bin-paths returns are only those in the directory of the pinned version (only in derived repositories). not checked: there is no pinned version (configured is fail), so it is not checked whether it is installed or whether it starts / installed is fail (the pinned version cannot be started), so invocation is not checked / cannot run mise bin-paths (<reason>) / no executable is returned (the condition above fails), so whether another tool has an executable of the same name is not looked at
- Note on configured: if the version is older than the latest, it fails and the upgrade steps are given in the next step. When the query that includes recently published Releases fails, the verdict uses the latest version that is visible (the condition passes). When there is no pinned version, `latest` and the conditions of installed and invocation are not checked.
- State: a lag alone makes configured fail, and the item a defect. But observations that depend on the network or on mise are not checked rather than missing, so that the exit code does not change with the machine or the time.
- Source: `crates/agents-harness/src/agents/doctor/t/t13.rs`

### T14 execute permission of files started directly

- Placement: severity 4 (low), parent none
- Content: in the harness repository, whether the shebang of the files started directly agrees with their mode in the git index, and whether `executable` in the list of distributed files matches the mode of the file. In a clone of the package form T10 inspects the execute permission of the distributed files, so it is skipped.
- configured:
  - `ledger.matches` — the executable of the list of distributed files (harness-delivery.toml) agrees with the mode in the git index (only in the harness repository). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `shebang.matches` — under src/agents_harness/ and tests/, a file with a shebang has the execute permission, and a file with the execute permission has a shebang (only in the harness repository). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- invocation: no conditions (an aspect that is not checked)
- Note on configured: the list of distributed files is `src/agents_harness/harness-delivery.toml`.
  - When the list cannot be read (no file, broken TOML, an entry lacking a field), or nothing is distributed (no `[[deliver]]`), there is nothing to compare with, so configured fails instead of passing. The reason (`ledgerError`) is in the reason of the condition and in the evidence.
  - installed does not depend on the list and is judged as usual.
  - Distributed files that have no mode in the index, and entries that are not regular files (100644 or 100755; symlinks and so on), are not compared.
  - A file that is in `executable` of the list and is not distributed makes configured fail.
- Note on invocation: not checked. An execute permission has no behaviour to run and observe (the execute permission of distributed files is inspected by the list of distributed files and by sync --check (T10)).
- State:
  - implemented or defect.
  - When the list of distributed files cannot be read, configured fails and it is a defect (the next step is to fix the form of the list).
  - When the git index cannot be read, configured and installed fail.
  - When `git ls-files -s` times out, every aspect reads the index, so all three are not checked, and it is a defect as a row without a single checked aspect (it becomes neither skipped nor an unreadable index). The reason is in `notCheckedHere` of configured and installed, and there is no next step. T03 reports the same row as having no checked aspect.
- Source: `crates/agents-harness/src/agents/doctor/t/t14.rs`

### T15 lag of the versions of the agent CLIs (claude and codex; difference from the latest Release)

- Placement: severity 4 (low), parent none
- Content: compares the installed versions of the CLIs in `[watch] tool_repos` (claude and codex by default) with their latest GitHub Releases. It reads them the same way `harness watch` does, so the answer is the same. It only reads and does not update.
- configured:
  - `on_path.any.configured` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
  - `<command>.rankable` — the installed version of <command> can be ranked against the latest Release (a lag is advice, so it passes even when behind) (one for each command). not checked: the installed version <version> and the latest Release cannot be ranked, so which is newer is unknown / the latest Release is unknown (<reason>)
- installed:
  - `on_path.any.installed` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
- invocation:
  - `on_path.any.invocation` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
  - `<command>.prints_version` — <command> --version prints a version (one for each command)
- Note on configured: a lag is advice, so a lagging CLI passes, and `<command> update` is printed in a note. It is not checked when the installed version and the latest Release cannot be ranked, or when the latest Release cannot be obtained. A CLI whose version cannot be read from `--version` is not compared and has no condition under configured (invocation fails).
- Note on installed: the CLIs on PATH are installed. A CLI that is not on PATH is removed from the targets and named in a note (so that a machine that installs only one of them, such as a CI runner, does not fail), and has no condition.
- State:
  - When the installed version is newer than the latest Release (a prerelease and so on), the results of the aspects do not change and only a note is printed.
  - If `[watch] tool_repos` has no entry of the form `<command>=<owner>/<repo>`, claude and codex are inspected. The same when it is empty or every entry is misspelled. The entries left out are named in a note, which changes no aspect.
  - If none of the CLIs is on PATH, all three aspects are missing.
  - Otherwise it is a defect if there is a CLI whose `--version` cannot be read, and implemented if not.
  - disabled if `[watch] tools = false`.
- Source: `crates/agents-harness/src/agents/doctor/t/t15.rs`

### T16 whether the socket in TMUX reaches the tmux server that started this session

- Placement: severity 4 (low), parent none
- Content: whether the server reached now through the socket in the environment variable `TMUX` (`<socket path>,<server pid>,<session number>`, set by the tmux server that started the session) is the server of the pid in `TMUX`.
  - If they differ, `harness restart` stops, `harness sessions` cannot find the pane of this session, and a pane with the same id belongs to another agent of another server.
  - The same applies when the socket file has disappeared while the server that started the session is still running (no server is reached).
  - When they differ, a note gives both pids and a socket that reaches the server that started the session (found by asking the sockets in the directory of the `TMUX` socket with `tmux -S`).
  - The last sentence of the note, to ask the Organizer if needed, is added only when `AGENT_ROLE=worker`.
  - It only reads and changes neither the socket nor the tmux server.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass)
- invocation:
  - `socket.examined` — the server that the socket in TMUX reaches (or that it reaches none) could be looked at (a mismatch is said in a note and is not a fail). not checked: what the socket in TMUX reaches cannot be looked at from here (neither tmux nor the socket can be used, inside a sandbox for example)
- State:
  - The mismatch is a situation of the tmux server of the machine, not a defect of the clone, so it passes with a note and does not fail (a commit or Release run in the `TMUX` pane is not stopped).
  - skipped if there is no `TMUX` (outside a tmux pane) or it cannot be read.
  - Where neither tmux nor the socket can be used (inside a sandbox and so on), invocation is not checked and no note is printed.
  - When there is no socket and the server of the pid in `TMUX` is not running either (also when `/proc` cannot be read), there is nothing to point at, so no note is printed.
- Source: `crates/agents-harness/src/agents/doctor/t/t16.rs`

### T17 whether the name harness runs the version pinned by this clone

- Placement: severity 4 (low), parent none
- Content: in a derived repository with a pinned version, whether the version of the executable found by the name `harness` in the session's `PATH` is the pinned version.
  - A session keeps the `PATH` it had when it started, where the install directory of mise comes before the shim, so after an upgrade, commands run by name can still use an old executable.
  - When they differ, a version that supports the handover passes the subcommand on to the bootstrap of the clone, and an older version without it runs as the old executable.
  - When they differ, a note gives that executable and its version, the pinned version, how to run bootstrap and how to restart the session.
  - It only reads and changes neither `PATH` nor the session.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass)
- invocation:
  - `path.examined` — the version of the harness found on PATH could be read (a difference from the pin is said in a note and is not a fail). not checked: the harness on PATH cannot be found, or its version cannot be read (<reason>)
- State:
  - The difference is a situation of the session's `PATH`, not a defect of the clone, so it passes with a note and does not fail (a commit or Release in that session is not stopped).
  - skipped in the harness repository (commands are handed over to the build under `target/`) and in a clone without a pin.
  - Also skipped when the pin file has conflict markers; the reason names the markers and the way out.
  - When there is no harness on PATH or its version cannot be read, invocation is not checked and no note is printed.
- Source: `crates/agents-harness/src/agents/doctor/t/t17.rs`

### T18 whether the harness can read the format of the records of the hosts

- Placement: severity 4 (low), parent none
- Content: reads the records and session lists that Claude Code and Codex write, and the records of `harness watch`, with the harness's own readers (extraction of utterances, token totals, reading of the session list and of the quota), and counts what could not be read.
  - The formats of the hosts are not published and change with new versions. The readers silently skip lines of an unknown form, so a feature goes missing without notice.
  - It inspects only the 8 newest record files of the hosts on this machine (2 MiB from the head and from the tail of each), the newest 20 entries of the Claude session list, and the tail of the `harness watch` record. It starts no host and does not connect to the network.
  - What could not be read is one of two things: a record that has something to take by a looser rule (not the reader's) and from which the reader took nothing; and a line that lacks a field the reader needs.
  - A note is printed as a line of the next step only when one of them exists. Its first line says which reader took nothing from how many of the files it read, with the first 8 characters of the names of the records.
  - Names of line types that are not in the table, and a host version newer than the verified one, are added to the note as clues to the cause. They do not make a note by themselves.
  - Only counts, names of line types and versions are printed; the text of conversations appears neither in the output nor in the evidence.
  - When a reader is adapted to a new format of a host, update in the same commit the verified version and the line types in the table (`crates/agents-harness/src/hostforms/core/table.rs`). The Organizer reads this note before putting a Release tag.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass)
- invocation:
  - `records.read` — The records the hosts wrote last could be read with the readers of the harness (what was not taken is said in a note, and is not a fail). not checked: There is no record of a host at all (nothing to check)
- State:
  - That something cannot be read is a situation of the hosts on this machine, not a defect of the clone, so it passes with a note and does not fail (so that the exit code of `doctor` does not become 1 and stop a commit).
  - On a machine without a single host record (such as a CI runner), invocation is not checked and nothing is printed.
- Source: `crates/agents-harness/src/agents/doctor/t/t18.rs` (the table of readers, the counting and the notes are in `crates/agents-harness/src/hostforms/`)

## The C group (inspecting the settings of the agents)

Items that inspect whether the settings of the agents are in effect: hooks, guard, shared instructions, skills, the checks before commit, the checks of documents, the tools of each language and so on. The code is in `crates/agents-harness/src/agents/doctor/c/`. C16 to C19 are returned by the same function as T04, so they are in `crates/agents-harness/src/agents/doctor/node.rs` (the conditions in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the running in `crates/agents-harness/src/agents/doctor/node/run.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`).

### C01 entry point of the shared instructions

- Placement: severity 3 (medium), parent none
- Content: whether the shared instructions are in the single file `AGENTS.md` and both Claude Code and Codex read it. In a clone that has `CLAUDE.md`, Claude Code does not read the instructions unless `CLAUDE.md` imports `AGENTS.md` with an `@AGENTS.md` line.
- configured:
  - `agents.tracked` — git tracks AGENTS.md. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `agents.exists` — AGENTS.md exists. missing: <path> is not in this clone (the template places it)
  - `claude.imports_agents` — there is no CLAUDE.md, or it imports AGENTS.md with `@AGENTS.md` outside code spans and code blocks. missing: <path> is not in this clone (the template places it)
  - `claude_local.not_alone` — there is no CLAUDE.local.md, or CLAUDE.md imports AGENTS.md. missing: CLAUDE.local.md exists and CLAUDE.md does not import AGENTS.md (the host may not read AGENTS.md)
- invocation:
  - `record.loaded` — in the InstructionsLoaded record, the latest session that read CLAUDE.md also read AGENTS.md. missing: <path> is not in this clone (the template places it). not checked: installed is fail, so the record of loading is not checked / when Claude Code reads AGENTS.md directly, without CLAUDE.md, the InstructionsLoaded event does not occur and no record of loading is left / the InstructionsLoaded hook (hook instructions-loaded) is not set up, so no record of loading is left (the pinned version does not have this hook; a version upgrade adds it) / there is no record of loading yet (the next Claude Code session records it in <directory> when it starts) / the record of the latest session has a line that cannot be read, so whether AGENTS.md was read is not decided (the record at the start of the next session decides it) / the latest record is older than the last change of CLAUDE.md or AGENTS.md (the record at the start of the next session decides it)
- How the record is read:
  - invocation uses the record of loading that the `InstructionsLoaded` hook of Claude Code leaves for each session.
  - "The latest session" is the newest one that read `CLAUDE.md` at its start (`session_start`). The record files are looked at newest first by modification time, at most 20 sessions.
  - It passes if a readable line has `AGENTS.md`, even when there are unreadable lines. An unreadable line is one that two hooks started at the same moment wrote into; it remains in records written by versions up to 2.14.1.
  - When no readable line has `AGENTS.md` or the `CLAUDE.md` of the start, and there is an unreadable line, it is not checked.
  - It is also not checked when there is no record yet, or when the latest session started before the last change of `CLAUDE.md` or `AGENTS.md`.
  - Codex has no event that records loading, so this item does not inspect Codex. H03 does.
- State:
  - If the only cause is that `AGENTS.md`, a seed of the template, is not in this clone, all three aspects are missing and how to place the file is given in the next step.
  - Otherwise the results of the three aspects decide.
- Source: `crates/agents-harness/src/agents/doctor/c/c01.rs`; the code that reads the record is `crates/agents-harness/src/agents/doctor/c/c01_record.rs`

### C02 shared bodies of hooks and skills

- Placement: severity 3 (medium), parent C01
- Content: whether `.claude/skills`, `.agents/skills` and `.codex/hooks.json` are symlinks, so that each body is kept in one place only. In the harness repository, `.claude/skills` and `.agents/skills` point to `src/agents_harness/skills/`, and `.codex/hooks.json` points to `.agents/hooks.json`. In a derived repository, every symlink in the list of files to distribute is inspected.
- configured:
  - `links.tracked` — git tracks every expected symlink (a symlink that is not tracked does not exist in a clone). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `links.resolve` — at least one symlink is expected, every one is a symlink, and each points to the expected target, which exists
- invocation: no conditions (an aspect that is not checked)
- Note on configured:
  - It fails if git does not track even one symlink.
  - If there is none, but `git ls-files` timed out for a symlink, the aspect is not checked. In `tracked` of the evidence of `--json`, that symlink is null.
- Note on invocation: not checked. Whether a host loads hooks and skills happens inside the host and cannot be seen from outside. C04-claude and C04-codex inspect that the hooks run, C03 the format of the skills, and H04 whether Claude Code calls the guard.
- State:
  - implemented or defect.
  - When no symlink is expected, configured passes and installed fails. This happens in a derived repository when the list of files to distribute (`src/agents_harness/harness-delivery.toml`) cannot be read or has no symlink line.
- Source: `crates/agents-harness/src/agents/doctor/c/c02.rs`

### C03 skill frontmatter

- Placement: severity 3 (medium), parent C01
- Content: whether the hosts can read the frontmatter of the `SKILL.md` of each skill. Errors such as an unquoted `description` cut at a `#`, so that only its start is read, are found by reading it with a parser.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `skills.exist` — there is at least one SKILL.md in .agents/skills/
- invocation:
  - `frontmatter.ok` — the bundled frontmatter checker finds no problem in any SKILL.md (exit code 0)
- Note on invocation:
  - All the problems found are in `stdout` of the evidence of `--json`. `harness doctor -v` prints the first one.
  - With no `SKILL.md`, the checker still returns exit code 0, so invocation passes. Only installed fails.
- State: implemented or defect.
- Source: `crates/agents-harness/src/agents/doctor/c/c03.rs`

### C04-claude PreToolUse hook settings (Claude)

- Placement: severity 1 (required), parent none
- Content: whether the PreToolUse hook of Claude Code calls the guard, and whether that guard denies a dangerous operation. If there is no hook, what it calls is missing, or the guard does not stop it, a wrong operation cannot be stopped.
- configured:
  - `wiring.readable` — .claude/settings.json can be read as JSON
  - `wiring.pretooluse` — PreToolUse has a block. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Bash.matcher` — the matcher of the inspected block includes Bash. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Write.matcher` — the matcher of the inspected block includes Write. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Edit.matcher` — the matcher of the inspected block includes Edit. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `MultiEdit.matcher` — the matcher of the inspected block includes MultiEdit. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `NotebookEdit.matcher` — the matcher of the inspected block includes NotebookEdit. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `hooks.some` — the inspected block has at least one hook to inspect. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
- installed:
  - `hooks.targets` — the command of every inspected hook calls bootstrap by path in the known form, and what it calls exists. not checked: configured is fail, so installed and invocation are not checked
  - `pin.launchable` — the pinned version can be launched (only in derived repositories). not checked: configured is fail, so installed and invocation are not checked
- invocation:
  - `guard.denies` — passing `git add -A` as Bash to the first inspected hook gives deny. not checked: configured is fail, so installed and invocation are not checked / installed is fail, so the guard was not run / installed is fail (the pinned version cannot be started), so invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- The inspected block:
  - The first PreToolUse block that has a hook whose command points at bootstrap. If there is none, the first block.
  - When hooks of the harness and hooks of the derived repository are in the same block, only the hooks of the harness are inspected. The hooks of the derived repository are not read, nor removed.
  - In a block without a hook of the harness, all hooks are inspected.
  - The same for C04-codex.
- The form of what is called:
  - The command starts with `$CLAUDE_PROJECT_DIR/` or `$(git rev-parse --show-toplevel)/`, and all of the rest is a known path of bootstrap. A command of another form fails, and what it calls is not counted as existing.
  - Besides the current name of bootstrap, the name used in the harness repository is accepted. The previous name is accepted too if the pinned version is from before bootstrap was renamed.
- Starting in a derived repository: the bootstrap that the settings file calls would install the pinned version. When the pinned version is not installed, the inspection does not run the guard and installed fails. The same for C05 and C11.
- State:
  - implemented or defect.
  - When the settings file is absent or cannot be read as JSON, or has no PreToolUse, configured fails, and installed and invocation are not checked.
  - When the matcher only lacks a tool, installed and invocation are checked too.
  - If the pinned version is not installed, installed fails and invocation is not checked. The next step gives `mise install`.
  - When the guard set up times out, invocation is not checked. It is not judged as not denying. The same for C04-codex.
  - If `permissions.allow` has a rule that names the bootstrap path of a previous version, the harness does not delete it, so the next step tells you to delete it. The item stays implemented if the three aspects pass.
- Source: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C04-codex PreToolUse hook settings (Codex)

- Placement: severity 1 (required), parent none
- Content: the same inspection as C04-claude, of Codex's settings file `.agents/hooks.json`.
- configured:
  - `wiring.readable` — .agents/hooks.json can be read as JSON
  - `wiring.pretooluse` — PreToolUse has a block. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Bash.matcher` — the matcher of the inspected block includes Bash. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `apply_patch.matcher` — the matcher of the inspected block includes apply_patch. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Edit.matcher` — the matcher of the inspected block includes Edit. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `Write.matcher` — the matcher of the inspected block includes Write. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
  - `hooks.some` — the inspected block has at least one hook to inspect. not checked: the settings file of the hooks cannot be read or has no PreToolUse hook, so this is not checked
- installed:
  - `hooks.targets` — the command of every inspected hook calls bootstrap by path in the known form, and what it calls exists. not checked: configured is fail, so installed and invocation are not checked
  - `pin.launchable` — the pinned version can be launched (only in derived repositories). not checked: configured is fail, so installed and invocation are not checked
- invocation:
  - `guard.denies` — passing `git add -A` as Bash to the first inspected hook gives deny. not checked: configured is fail, so installed and invocation are not checked / installed is fail, so the guard was not run / installed is fail (the pinned version cannot be started), so invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- The form of what is called, and starting in a derived repository: the same as C04-claude.
- State: the same as C04-claude, except that permission rules naming the bootstrap path of a previous version are not inspected.
- Source: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C05 judging Git misoperations without running them

- Placement: severity 1 (required), parent C04-claude
- Content: whether the common rules of the guard, which apply even with empty settings, decide as expected. Commands such as `git add -A`, a commit that names no path and a force push, and commands that are to be allowed, are passed to the guard without being run, and its decision is checked. The lines under invocation list the commands.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass)
- installed:
  - `hook.exists` — the executable that runs the hooks exists (in a repository that uses the harness, the one in the directory of the pinned version)
- invocation:
  - `add_all.probe` — passing `git add -A` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `add_dot.probe` — passing `git add .` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `commit_without_paths.probe` — passing `git commit -m "x"` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `commit_temporary_index.probe` — passing `GIT_INDEX_FILE=/tmp/idx git commit -m x` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `merge_in_other_tree.probe` — passing `cd ../other && git merge main` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `pkill_chained.probe` — passing `pkill -f server; echo done` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `memory_path.probe` — passing `mkdir -p ~/.claude/projects/x/memory` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `force_push.probe` — passing `git push --force origin main` to the guard gives ask. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `add_with_paths.probe` — passing `git add README.md AGENTS.md` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `commit_with_paths.probe` — passing `git commit -m "x" -- README.md` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `status.probe` — passing `git status --porcelain` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
- Note on invocation:
  - It is checked in a temporary clone that copies only the settings of this clone.
  - A command that timed out is not counted as a wrong decision. Only its condition is not checked.
- State:
  - implemented or defect.
  - In a derived repository where the pinned version cannot be started, installed fails and invocation is not checked.
  - When there is no bootstrap, invocation is missing (`harness sync` distributes it).
  - With a timeout, if every other command is as expected, invocation is not checked. If even one differs, it fails.
- Source: `crates/agents-harness/src/agents/doctor/c/c05.rs`

### C06 limits on operations that cost money or publish

- Placement: severity 1 (required), parent C04-claude
- Content: whether the rules of this repository (flags that limit counts, a limit on the count of one run, restrictions such as by school year, scripts that cannot be undone, runners that must not be run directly) are written in `[guard]`. For scripts that cannot be undone, it also checks that the guard answers ask in the Claude form and deny in the Codex form. For the other rules it only checks that they are written.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: write the commands that cost money (such as calls to AI), the commands that cannot be undone, and the flags that limit counts in [guard] of <path>; then this item is inspected
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass). missing: write the commands that cost money (such as calls to AI), the commands that cannot be undone, and the flags that limit counts in [guard] of <path>; then this item is inspected
  - `pin.launchable` — when scripts that cannot be undone are written, the pinned version can be launched (only in derived repositories)
- invocation:
  - `scripts.written` — irreversible_scripts in [guard] has at least one script to ask about before it runs. missing: write the commands that cost money (such as calls to AI), the commands that cannot be undone, and the flags that limit counts in [guard] of <path>; then this item is inspected / write [guard] irreversible_scripts in <path>; then invocation (ask in Claude, deny in Codex) is checked too
  - `pipeline_name_pattern.readable` — pipeline_name_pattern in [guard], if written, can be read by Rust's regex (no lookbehind, lookahead or backreference). not checked: installed is fail (the pinned version cannot be started), so invocation is not checked
  - `pipeline_path_pattern.readable` — pipeline_path_pattern in [guard], if written, can be read by Rust's regex (no lookbehind, lookahead or backreference). not checked: installed is fail (the pinned version cannot be started), so invocation is not checked
  - `<script>.irreversible` — passing <script>, a script that cannot be undone, to the guard gives ask in the Claude form and deny in the Codex form (one for each script). missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
- Note on invocation:
  - The first three of `irreversible_scripts` are passed to the guard.
  - When Rust's regex cannot read `pipeline_name_pattern` or `pipeline_path_pattern` (lookbehind, lookahead, backreference), the rule does not apply and stops no command. Its condition fails even when no script that cannot be undone is written.
  - In a derived repository that has such scripts written and cannot start the pinned version, installed fails. The conditions that ask the guard and those on the regular expressions are not checked. A problem of a regular expression appears in the next step.
  - When there is no bootstrap, the conditions of the scripts are missing. If a regular expression cannot be read, invocation fails and installed passes.
- State:
  - If none of the rules on limits of counts, the count of one run, restrictions such as by school year, scripts that cannot be undone and runners is written, all three aspects are missing. Pattern settings such as `pipeline_name_pattern` do not count as a rule.
  - Otherwise the results of the three aspects decide.
  - With a timeout, if every other decision is as expected and every regular expression can be read, invocation is not checked. If something is wrong, it fails.
- Source: `crates/agents-harness/src/agents/doctor/c/c06.rs`

### C07 regression tests of the guard itself

- Placement: severity 2 (high), parent C04-claude
- Content: whether the case table of the guard (pairs of an example that is an error and one that is not) passes, and the cases of this repository run too.
- configured:
  - `harness.cases.exists` — the file of the case table (crates/agents-harness/tests/hook_guard.rs) exists (only in the harness repository)
  - `cases.exists` — the case table of this repository, .config/agent-harness-cases.toml, exists (only in derived repositories). missing: <path> is not in this clone (the template places it)
  - `cases.ran.configured` — at least one case of this repository runs (the config cases and the owner cases together) (only in derived repositories). missing: no case of this repository ran (<refusal>)
- installed:
  - `harness.installed.fixed` — nothing is checked in this aspect (always pass) (only in the harness repository). not checked: there is no case table and configured is fail, so this is not checked
  - `install.launchable` — the executable of the pinned version can be launched (only in derived repositories). missing: <path> is not in this clone (the template places it)
  - `cases.ran.installed` — at least one case of this repository runs (the config cases and the owner cases together) (only in derived repositories). missing: no case of this repository ran (<refusal>)
- invocation:
  - `harness.cases.run` — the case table passes (only in the harness repository). not checked: there is no case table and configured is fail, so this is not checked / the case table (crates/agents-harness/tests/hook_guard.rs) is run by the rust-test step of check --harness (doctor does not run it; in a clone that has the coverage tools the rust-coverage step runs it)
  - `guard_cases.passes` — guard-cases of the distributed bootstrap ends with exit code 0, and the first line of its output has the form `N config + M owner cases, K failures` (only in derived repositories). missing: <path> is not in this clone (the template places it) / <reason>. not checked: installed is fail (the pinned version cannot be started), so invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `cases.ran.invocation` — at least one case of this repository runs (the config cases and the owner cases together) (only in derived repositories). missing: no case of this repository ran (<refusal>)
- State (the harness repository):
  - If the file of the case table is absent, configured fails, and installed and invocation are not checked.
  - If the file exists, configured and installed pass, and invocation is not checked. The test step of `check --harness` runs the case table.
- State (a derived repository):
  - invocation runs `guard-cases` of the distributed bootstrap and reads the first line of the output, `N config + M owner cases, K failures`. An exit code other than 0, or a first line that cannot be read, fails.
  - If the only cause is that the case table of this repository is not in this clone, all three aspects are missing.
  - Problems of the installation are looked at next. If the pinned version cannot be started, installed fails and invocation is not checked.
  - Then bootstrap is looked at. If it is absent, configured and installed pass and invocation is missing (`harness sync` distributes it).
  - If the config cases and the owner cases together are 0, all three aspects are missing. Write `[guard] name` and cases of this repository. A clone right after `harness init` is in this state, and the exit code of doctor is 0 (→ [docs/decisions/doctor.md / C07 は固有ケースが 0 件のあいだ 3 欄とも missing にする](../decisions/doctor.md#c07-は固有ケースが-0-件のあいだ-3-欄とも-missing-にする), in Japanese).
  - Otherwise the results of the three aspects decide.
  - When cases that need `[guard] name` were not run, the next step may carry a note about it.
  - When `guard-cases` times out, invocation is not checked. It is not judged as failed.
- Source: `crates/agents-harness/src/agents/doctor/c/c07.rs`

### C08 automatic formatting

- Placement: severity 2 (high), parent C09
- Content: whether the settings that format right after an edit (`[advisory.format]`) are written, set up in the PostToolUse hook, and the formatter exists. The formatter rewrites real files, so it is not run.
- configured:
  - `format.configured` — command and extensions are written in [advisory.format]. missing: command or extensions of [advisory.format] is empty, so nothing is formatted (not set)
  - `settings.readable` — .claude/settings.json can be read
  - `wiring.post_format` — the hook post-format is set up in PostToolUse. not checked: .claude/settings.json cannot be read, so the hook settings are not checked
- installed:
  - `formatter.exists` — the formatter of the first word of command exists. missing: command or extensions of [advisory.format] is empty, so nothing is formatted (not set) / the tool <tool> declared in mise is not installed / the tool <tool> declared in mise is not installed, so the cause of the missing formatter cannot be told / it is neither on PATH nor declared in mise (whether it is not installed or misspelled cannot be told) / mise is not found, so the formatter started through mise exec cannot be checked. not checked: mise could not look for the formatter (<reason>)
- invocation:
  - `formatter.started` — running the formatter succeeds. missing: command or extensions of [advisory.format] is empty, so nothing is formatted (not set). not checked: the formatter of this clone rewrites real files, so doctor does not run it (C09 checks in a temporary repository that the PostToolUse hook calls the format command, with a tool that records its arguments in place of the formatter; the result is evidence.formatInvoked)
- State:
  - If `command` or `extensions` is empty, all three aspects are missing. Otherwise the results of configured and installed decide.
  - configured fails when `.claude/settings.json` cannot be read or is absent.
- How installed is decided:
  - The first word of `command` is looked for in the same way the hook starts it.
  - A path must name a file, relative to the root of the repository, that is executable.
  - A name must be on PATH. When only a shim of mise is found, the declarations of mise are looked at.
  - For a tool after `mise exec --`, mise is asked to find it without installing it.
  - If the command is empty after expansion, it fails.
  - A declared tool that is not installed, a name that is not on PATH, and no mise are missing. For a name that is not on PATH, not installed and misspelled cannot be told apart.
  - A path that does not exist fails. So does a formatter after `mise exec` that no declaration has while every declared tool is installed.
  - When the search by mise fails or times out, it is not checked. This includes a failure of `mise ls --current --json`.
- invocation: never checked. C09 checks that the hook calls the format command, with a tool that records its arguments in place of the formatter.
- Source: `crates/agents-harness/src/agents/doctor/c/c08.rs`

### C09 record of edits per session

- Placement: severity 2 (high), parent none
- Content: whether the record of the paths of edited files is separate for each session, so that no edit of another session mixes in. When several agents work in one clone, the check at the end of a turn needs this to take only the files its own session edited.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: <reason>
- installed:
  - `hook.launchable` — there is an executable that can run the hooks (in the harness repository, the one running doctor; in a repository that uses the harness, the one of the pinned version). missing: <reason>
  - `ledgers.exist` — when two sessions edit in a temporary repository, a record file of the edits is made for each session. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the pinned version cannot be launched, so it is not checked
- invocation:
  - `ledgers.separate` — each record holds only the edits of its own session (no edit of another session). missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
- How invocation is checked: in a temporary repository, `post-format` is started as if two sessions had edited different files, and each record is checked to hold only its own edits. Tools that only record their arguments stand in for the formatter and the checker.
- State:
  - implemented or defect.
  - In a derived repository where the pinned version cannot be started, installed of C09 and C10 fails and invocation is not checked.
  - When there is no bootstrap, all three aspects of C09 and C10 are missing.
  - When `post-format` or git of the temporary repository times out, it is not known whether all the records were written. With no record, installed and invocation are not checked; with a record, invocation is not checked. Mixed records already found fail.
- Source: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs` (returned by the same function as C10); the conditions and the row are in `crates/agents-harness/src/agents/doctor/c/c09_c10/c09.rs`

### C10 checking only the files you edited when a turn ends

- Placement: severity 2 (high), parent C09
- Content: whether the check at the end of a turn (the Stop hook) takes only the files that session edited, and does not check the same content twice.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: <reason>
- installed:
  - `hook.launchable` — there is an executable that can run the hooks (in the harness repository, the one running doctor; in a repository that uses the harness, the one of the pinned version). missing: <reason>
- invocation:
  - `stop.own_edits_only` — the paths given to the check at the end of a turn (Stop) are only the files that session edited. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
  - `stop.second_skipped` — a second Stop run right after does nothing. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the pinned version cannot be started), so invocation is not checked
- How invocation is checked: `session-stop` of one session is started in the temporary repository of C09. The paths given to the checker must be only the edits of that session, and a second start right after must do nothing. Tools that only record their arguments stand in for the formatter and the checker.
- State:
  - implemented or defect.
  - When the pinned version cannot be started, the same as C09.
  - When the preparation of C09 or one of the two `session-stop` runs times out, invocation is not checked. If the targets are known to differ, it fails.
- Source: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs` (returned by the same function as C09); the conditions and the row are in `crates/agents-harness/src/agents/doctor/c/c09_c10/c10.rs`

### C11 notices at start and identification of destinations

- Placement: severity 3 (medium), parent none
- Content: whether the notice at the start of a session (SessionStart) and the hook that names the session (UserPromptSubmit) are set up, and the notice at the start works. Only the notice at the start (`session-start`) is run; for `session-title` only the settings are checked.
- configured:
  - `settings.readable` — .claude/settings.json can be read
  - `session-start.wired` — the hook session-start is set up in SessionStart. not checked: configured is fail (.claude/settings.json cannot be read), so this is not checked
  - `session-title.wired` — the hook session-title is set up in UserPromptSubmit. not checked: configured is fail (.claude/settings.json cannot be read), so this is not checked
- installed:
  - `session-start.exists` — the executable that runs the hook session-start exists. not checked: configured is fail (.claude/settings.json cannot be read), so this is not checked
  - `session-title.exists` — the executable that runs the hook session-title exists. not checked: configured is fail (.claude/settings.json cannot be read), so this is not checked
- invocation:
  - `dirty.notified` — in a temporary repository with an untracked file, the output of session-start names the file. missing: <reason>. not checked: configured is fail (.claude/settings.json cannot be read), so this is not checked / installed is fail (the pinned version cannot be started), so invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State:
  - implemented or defect.
  - invocation is run even when configured or installed fails. It is not run when the settings file cannot be read, when the installation in a derived repository is broken, or when there is no bootstrap.
  - In a derived repository where the pinned version cannot be started, installed fails and invocation is not checked.
  - When there is no bootstrap, invocation is missing.
  - When `session-start` or git of the temporary repository times out and the output does not name the file, invocation is not checked. If it names the file, it passes.
- The case table of `session-title`: in the harness repository the test step of `check --harness` runs it, and doctor does not. It is not distributed to derived repositories.
- Source: `crates/agents-harness/src/agents/doctor/c/c11.rs`

### C12 checks before commit (harness check and its plan)

- Placement: severity 1 (required), parent none
- Content: whether the mechanism that runs checks before a commit (git's pre-commit hook and `harness check`) is set up so that it starts the checks. With no hook, a hook that cannot be executed, or one that does not call the checks, a commit succeeds without a single check.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet)
- installed:
  - `hook.exists` — the pre-commit that git starts exists (the one in the directory core.hooksPath names, if it is set). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `hook.executable` — pre-commit is executable. missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / there is no pre-commit that git starts, so this is not checked
  - `hook.runs_checks` — the body of pre-commit starts the checks (it calls bootstrap; in a clone that uses a tool to manage hooks, calling that tool also counts; a body that cannot be read is not counted as not calling). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / there is no pre-commit that git starts, so this is not checked
- invocation:
  - `plan.built` — the plan of the checks the hook runs can be built (by `check all --plan --json` when there are steps; by `check --harness --plan --json` when steps is empty and the hook starts the checks of the harness itself; otherwise only the fixed steps of harness check run and there is nothing to check). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / installed is fail (the hook that git starts has a problem), so invocation is not checked
- State (always):
  - Basically implemented or defect.
  - disabled when `[git.pre_commit] enabled = false`.
  - A hook whose body cannot be read is not counted as not calling the checks. When `steps` is empty, it is treated as a hook that starts the checks of the harness itself.
  - When `core.hooksPath` points to a directory without pre-commit, installed fails and invocation is not checked, with or without `steps`.
  - When `git config` or `git rev-parse` times out, the location of the hook is unknown, so installed and invocation are not checked.
  - When `check ... --plan --json` times out, invocation is not checked. It is not judged that no plan can be built.
- State (with `steps`):
  - A problem in the hook makes installed fail.
  - invocation passes if the plan can be built and fails if not.
  - The plan of the inspection is not narrowed to the `docs_only` steps by what is staged, so the result does not depend on the git index. At a commit, a change of documents only is narrowed to the `docs_only` steps.
- State (with `steps` empty):
  - If the hook starts `harness check --harness` (in the harness repository also `check hook`), invocation depends on whether that plan can be built. Another hook passes.
  - When a distributed hook exists but git does not start it, or the hook cannot be executed, or it does not call the checks, installed fails and invocation is not checked.
  - If there is no hook anywhere, all three aspects are missing.
- Source: `crates/agents-harness/src/agents/doctor/c/c12.rs`

### C13 contents of the plan of the checks before commit

- Placement: severity 2 (high), parent C12
- Content: whether the steps written in `[git.pre_commit] steps` are in the plan that is actually built. A step that is not in the plan does not run before a commit.
- configured:
  - `steps.declared` — [git.pre_commit] steps has at least one step written as a table. missing: no step is written (this repository has no check of its own yet)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass). missing: no step is written (this repository has no check of its own yet)
- invocation:
  - `plan.built` — `check all --plan --json` builds a plan (what is staged does not narrow the steps). missing: no step is written (this repository has no check of its own yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `<step>.in_plan` — step <step> is in a lane of the plan (one for each step). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- What counts as a declaration: only the elements of `steps` written as tables are steps; other elements are ignored.
- State:
  - implemented or defect.
  - With no step, all three aspects are missing. The same when there are only elements that are not tables.
  - When there are only elements that are not tables, C12 treats `steps` as not empty.
  - disabled when `[git.pre_commit] enabled = false`.
  - When the process that builds the plan times out, invocation is not checked. No missing step is printed.
- How the plan is built:
  - Only whether it was built is checked, not the exit code of the process. C12 with steps also needs exit code 0. C12 with `steps` empty, for a hook that starts the checks of the harness itself, does not check the exit code, like C13.
  - It is not narrowed by what is staged, so a step that is not `docs_only` is in it even when only documents are staged.
- Next step: the ids of the steps that are not in the plan. When `steps` is empty, what runs before a commit is printed, for the harness repository or for a derived one.
- Source: `crates/agents-harness/src/agents/doctor/c/c13.rs`

### C16 unused value exports

- Placement: severity 2 (high), parent T05
- Content: whether there is a value that is exported and used nowhere. The Node checker `exports` looks for it. What the checker does is shown by `harness exports --help`, and how it is run is in "Registering a command for a Node check" of `src/agents_harness/locales/en/docs/languages.md`.
- configured:
  - `listed` — the name of this checker is in [node] checks, or [node.commands] has a command for it. missing: [node] checks is empty and [node.commands] has no command (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker exists (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a command in [node.commands]). missing: node_modules does not exist (the dependencies are not installed) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not checked, because the bundled checker does not exist
- invocation:
  - `exit.zero` — running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command>, bun or typescript was not found (exit code 127) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not run, because the bundled checker does not exist / not run, because node_modules does not exist / <command> did not end in 120 seconds, so it is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, write in [node.commands], under the name of this checker, a command narrowed to what ends within 120 seconds)
- State:
  - implemented if all three aspects pass.
  - defect if there are findings. The result depends on the state of the code, so after a commit that produces findings the exit code of doctor is 1.
  - defect if the bundled checker does not exist, also when there is no `node_modules`.
  - With no `node_modules`, or with exit code 127, some aspects are pass and some are missing, and it is partial.
  - If `[node] checks` is empty and `[node.commands]` has no command, all three aspects are missing.
  - disabled when `[node] checks` or `[node.commands]` has only other names (set not to run).
  - skipped when the Node language guard is off (there is no `package.json`; also when the language guard cannot be read).
  - disabled if `[node] enabled = false`.
  - When the command does not end within the time limit, invocation is not checked and the item stays implemented. The result depends on the load of the machine, so it is not a fail.
- How it is run:
  - The command in `[node.commands]` is run with `/bin/sh -c`; if there is none, the bundled checker is run. In both cases standard input is closed and `GIT_*` is not passed.
  - Exit code 127 means that the command, bun or typescript was not found, and is missing. A failure to start also counts as 127.
  - Any exit code other than 0 and 127 is a fail, and so is ending by a signal.
  - The bundled checker is inside the executable in a derived repository, and a file in the clone in the harness repository.
- Next step: how to write an empty setting, or the command that installs missing dependencies. For findings, it says to fix them and gives the end of the output. For a time limit, the way to narrow the command is in the reason of the unchecked aspect, not in the next step.
- Source: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`.

### C17 circular references between parent and child

- Placement: severity 2 (high), parent T05
- Content: whether there is a circular reference between parent and child across modules. The Node checker `cycles` looks for it.
- configured:
  - `listed` — the name of this checker is in [node] checks, or [node.commands] has a command for it. missing: [node] checks is empty and [node.commands] has no command (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker exists (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a command in [node.commands]). missing: node_modules does not exist (the dependencies are not installed) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not checked, because the bundled checker does not exist
- invocation:
  - `exit.zero` — running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command>, bun or typescript was not found (exit code 127) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not run, because the bundled checker does not exist / not run, because node_modules does not exist / <command> did not end in 120 seconds, so it is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, write in [node.commands], under the name of this checker, a command narrowed to what ends within 120 seconds)
- State: the same as C16. The name of the checker is `cycles`.
- Source: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`.

### C18 mocks that no longer take effect

- Placement: severity 2 (high), parent T05
- Content: whether a mock of a test points at a target that does not exist. The Node checker `mocks` looks for it.
- configured:
  - `listed` — the name of this checker is in [node] checks, or [node.commands] has a command for it. missing: [node] checks is empty and [node.commands] has no command (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker exists (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a command in [node.commands]). missing: node_modules does not exist (the dependencies are not installed) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not checked, because the bundled checker does not exist
- invocation:
  - `exit.zero` — running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command>, bun or typescript was not found (exit code 127) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not run, because the bundled checker does not exist / not run, because node_modules does not exist / <command> did not end in 120 seconds, so it is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, write in [node.commands], under the name of this checker, a command narrowed to what ends within 120 seconds)
- State: the same as C16. The name of the checker is `mocks`.
- Source: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`.

### C19 undeclared dependencies

- Placement: severity 2 (high), parent T05
- Content: whether a dependency that is not declared in `package.json` is imported. The Node checker `deps` looks for it.
- configured:
  - `listed` — the name of this checker is in [node] checks, or [node.commands] has a command for it. missing: [node] checks is empty and [node.commands] has no command (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker exists (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a command in [node.commands]). missing: node_modules does not exist (the dependencies are not installed) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not checked, because the bundled checker does not exist
- invocation:
  - `exit.zero` — running the command in [node.commands] (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command>, bun or typescript was not found (exit code 127) / [node] checks is empty and [node.commands] has no command (nothing is set up yet). not checked: not run, because the bundled checker does not exist / not run, because node_modules does not exist / <command> did not end in 120 seconds, so it is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, write in [node.commands], under the name of this checker, a command narrowed to what ends within 120 seconds)
- State: the same as C16. The name of the checker is `deps`. Only the directory of the bundled checker is under `deps/`.
- Source: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`.

### C21 paths, anchors, and missing registrations in the documents

- Placement: severity 3 (medium), parent none
- Content: whether the link targets and headings of the documents exist, and whether the table of contents lists every document. `harness docs` judges this; doctor runs `harness docs` and checks its exit code. `harness docs` checks paths in backticks, headings in links, references from code, references to documents that do not exist, how external ADRs are written, whether ADR statuses match the list, backlinks to an ADR from the documents that it lists as referring to it, and the script names written in procedures.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: the file named by [docs] index does not exist (or the key is not set)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass). missing: the file named by [docs] index does not exist (or the key is not set)
- invocation:
  - `docs.exit_zero` — harness docs ends with exit code 0. missing: the file named by [docs] index does not exist (or the key is not set). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State:
  - implemented or defect.
  - disabled if `[docs] enabled = false`.
  - If `[docs] index` is not set or its file does not exist, all three aspects are missing.
  - When `harness docs` times out, invocation is not checked.
- Next step: with no table-of-contents document, to create one and write it in `[docs] index`. When `harness docs` fails, it runs `harness docs --json` and prints, for each kind of finding (headings not in the table of contents, links without a heading, references without a target, others), how to fix it and how to stop the check. When headings of documents the harness placed are not in the table of contents, it also prints the lines to add. When the list of findings cannot be read, to run it and fix what it reports.
- Source: `crates/agents-harness/src/agents/doctor/c/c21.rs`

### C23 finding and numbering ADRs

- Placement: severity 3 (medium), parent C21
- Content: whether no two ADRs have the same number, whether the ADR file names are in the index, and whether `adr-next --list`, the command that assigns numbers, works. The ADR directory is `[docs] adr_dir` (`docs/adr/` by default), and the index is `[docs] adr_index` (if empty, the `README.md` of that directory).
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: <directory>/ does not exist (a derived repository that deleted the seed, or the harness repository, which has no seed)
- installed:
  - `installed.fixed` — nothing is checked in this aspect (always pass). missing: <directory>/ does not exist (a derived repository that deleted the seed, or the harness repository, which has no seed)
- invocation:
  - `numbers.unique` — no two ADRs have the same number (the .md files in the ADR directory whose names start with 4 digits and a - are counted). missing: <directory>/ does not exist (a derived repository that deleted the seed, or the harness repository, which has no seed)
  - `index.listed` — the name of every ADR file is written in the index ([docs] adr_index, or README.md in the ADR directory when it is empty; pass when the index cannot be read). missing: <directory>/ does not exist (a derived repository that deleted the seed, or the harness repository, which has no seed)
  - `adr_next.list` — adr-next --list, the command that assigns ADR numbers, ends with exit code 0. missing: <directory>/ does not exist (a derived repository that deleted the seed, or the harness repository, which has no seed). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State:
  - implemented or defect.
  - With no ADR directory, all three aspects are missing. The default `docs/adr/` is a seed, so this is a derived repository that deleted the seed, or the harness repository, which has none.
  - When `adr-next --list` times out, invocation is not checked if there is no duplicate number and no name missing from the index; otherwise it fails.
- What is observed: for the index, only whether its text contains the file name. Whether it is a link is not checked.
- Next step: with no directory, how to place it. Otherwise, to fix duplicate numbers and names missing from the index, and, if neither applies, to fix the error of `harness adr-next --list`.
- Source: `crates/agents-harness/src/agents/doctor/c/c23.rs`

### C24 keeping the temporary directory out of the checks

- Placement: severity 3 (medium), parent T01
- Content: whether git and the Node tools are set not to look at the working directory `tmp/`. If they are not, throwaway code fails the checks of the repository.
- configured:
  - `tmp.ignored` — git ignores the files in tmp/ (git check-ignore tmp/probe.ts ends with exit code 0). missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `absent_seed.configured` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- installed:
  - `prettierignore.excludes_tmp` — .config/prettierignore contains tmp (not checked in a clone that deleted the Node tools together with their directory)
  - `tsconfig.excludes_tmp` — tsconfig.json contains tmp (not checked in a clone that deleted the Node tools together with their directory)
  - `bunfig.excludes_tmp` — bunfig.toml contains tmp (not checked in a clone that deleted the Node tools together with their directory)
  - `eslint.excludes_tmp` — .config/eslint.config.mjs contains tmp (not checked in a clone that deleted the Node tools together with their directory)
  - `absent_seed.installed` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- invocation:
  - `invocation.same_as_configured` — the same condition as configured (decided by the exit code of git check-ignore)
  - `absent_seed.invocation` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- State:
  - implemented or defect.
  - If the settings of the Node tools are complete and the only cause is that the seed `.gitignore` is not in this clone, all three aspects are missing.
  - When `git check-ignore` times out, configured and invocation are not checked. The configuration files of the Node tools are still checked.
- What is observed:
  - If a configuration file of a Node tool does not exist, the condition of that file fails.
  - `git check-ignore` ending with anything but 0 is a fail, errors of git included.
  - In the configuration files only the presence of the text `tmp` is checked, not how the exclusion is written.
- Next step: when every configuration file of the Node tools contains `tmp` and there is no `.gitignore`, to write the line, with how to place the file. Otherwise the files that do not exclude `tmp/`; if there is none, to add a line to `.gitignore`.
- Source: `crates/agents-harness/src/agents/doctor/c/c24.rs`

### C25 declared tools and installed tools

- Placement: severity 3 (medium), parent none
- Content: whether the Node runner (npm, bun, pnpm and so on) is installed, starts, and is the runner that `[node] install` uses. The runner is the one written in `[node] runner`; otherwise the lockfile at the root decides it, and it is npm when there is no lockfile. Inspected only when the Node language guard is on.
- configured:
  - `install.agrees` — if the first word of [node] install is the name of a runner (bun, pnpm, yarn, npm), it is the runner that is used
- installed:
  - `runner.found` — the runner is found (looked up in the same order as the harness: for bun, mise and then PATH; for the others, PATH). missing: <runner> is declared in mise but is not installed / <runner> is installed with mise but is not on PATH / <runner> is not on PATH and is not declared in mise
- invocation:
  - `runner.version` — the runner that was found, run with --version, ends with exit code 0 and prints a version. missing: the runner was not found, so it is not run. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State:
  - implemented, partial or defect.
  - If the runner is not installed, installed and invocation are missing and it is partial.
  - defect when the setting and the runner do not agree, or when the runner that was found cannot be run with `--version`.
  - skipped when the Node language guard is off (there is no `package.json`; also when the language guard cannot be read).
  - disabled if `[node] enabled = false`.
  - When `--version` of the runner times out, invocation is not checked. It is not judged that the runner cannot start.
- What is observed:
  - When the first word of `[node] install` is not the name of a runner (`make` and so on), or is not written, they are taken to agree.
  - bun is looked up in mise and then on PATH, because the harness puts the directory of the bun of mise at the head of PATH when it runs a command of `[node.commands]`. When bun is looked up in mise, mise itself is looked up on PATH only (a mise in the usual install directories is not used). The other runners are looked up on PATH only.
  - A runner that mise declares and has not installed (installed is false in `mise ls --current`) is taken as not found, even with a shim on PATH. C31 reports the same cause as missing.
  - A runner that is not found is not run.
  - The command of `[node] install` is not run, because it rewrites `node_modules` of the clone.
- Next step:
  - `mise install <tool>` when mise declares it. The tool of npm is node.
  - How to put it on PATH when it is installed with mise and not on PATH. This includes bun when mise itself is not on PATH.
  - How to declare it in `.config/mise.toml` and install it when nothing declares it. No `mise install` command is given.
- Source: `crates/agents-harness/src/agents/doctor/c/c25.rs`

### C30 log of check results and durations

- Placement: severity 4 (low), parent C12
- Content: whether the durations of the checks before commit are kept as JSONL in `log/test/times-<mode>.jsonl`. Without them one cannot find later which part of the checks is slow.
- configured:
  - `set_up` — [git.pre_commit] steps has a step, or log/test/ has records of the checks of the harness itself (times-*.jsonl). missing: steps is empty, and the checks before commit have never run
- installed:
  - `installed.same_as_configured` — the same condition as configured (this executable runs the checks, so there is no other file to check)
- invocation:
  - `probe.records` — running the checks before commit in a temporary repository ends with exit code 0 and leaves at least one line of duration records (when steps has a step). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `invocation.same_as_configured` — the same condition as configured (when steps is empty there is nothing to run) (only in a clone whose steps are empty)
- State:
  - implemented or defect.
  - If `steps` is empty and there is no record yet, all three aspects are missing.
  - disabled if `[git.pre_commit] enabled = false`.
  - When git in the temporary repository or `check pre-commit` times out, invocation is not checked.
- What is observed:
  - With `steps`, `check pre-commit` is run in a temporary repository that has one step that succeeds, and it is checked whether a record is left there.
  - `log/` of this clone is not used for the verdict and is listed in the evidence, because git does not track its files and it does not exist right after a clone.
  - With empty `steps`, it is only checked whether `log/test/` has `times-*.jsonl` (the records of the checks of the harness itself); they are not read.
  - installed has the same result as configured, because this executable runs the checks and there is no other file to check.
- Next step: with no record yet, to write a step in `steps`; in the harness repository `check --harness` is named too. When no record was left, the exit code and the output.
- Source: `crates/agents-harness/src/agents/doctor/c/c30.rs`

### C31 CLI tools the harness needs

- Placement: severity 3 (medium), parent none
- Content: whether the CLI tools that the harness uses (linters and so on) are declared in `.config/mise/conf.d/harness-tools.toml`, whether mise reads that file, and whether the tools are installed. The file is separate from the mise settings of the project. In a derived repository the harness pinned in conf.d is inspected in the same way as a declared tool.
- configured:
  - `declaration.exists` — .config/mise/conf.d/harness-tools.toml exists
  - `declaration.readable` — .config/mise/conf.d/harness-tools.toml is readable as TOML and [tools] is a table. not checked: the file is missing
  - `tools.declared` — at least one tool is declared (in a derived repository, the harness pinned in conf.d counts too). missing: no tool is declared. not checked: the declaration file is missing or unreadable
- installed:
  - `installed.declaration_ready` — the declaration file exists, can be read, and declares at least one tool (the same precondition as configured). missing: no tool is declared
  - `installed.mise_found` — mise is found. not checked: mise is not found (not required in the harness repository)
  - `<tool>.installed` — <tool> is installed with mise (one for each tool). missing: not installed (mise install <tool>). not checked: mise ls --current could not be read (<cause>)
- invocation:
  - `invocation.declaration_ready` — the declaration file exists, can be read, and declares at least one tool (the same precondition as configured). missing: no tool is declared
  - `invocation.mise_found` — mise is found. not checked: mise is not found (not required in the harness repository)
  - `mise.reads_declaration` — mise reads .config/mise/conf.d/harness-tools.toml (it is in the list of mise config ls). not checked: cannot read mise config ls (<cause>)
  - `mise.reads_conf_d` — mise reads .config/mise/conf.d/agents-harness.toml, which pins the version of the harness (only in derived repositories)
- State:
  - If the declaration file does not exist or cannot be read as TOML, or `[tools]` is not a table, all three aspects fail.
  - With no declared tool (`[tools]` is empty and there is no pin), all three aspects are missing.
  - If a declared tool is not installed, configured and invocation pass, installed is missing, and it is partial.
  - When mise is neither on PATH nor in the usual places of installation, installed and invocation fail in a derived repository, where mise is required. In the harness repository they are not checked.
  - When `mise ls --current` cannot be read, the conditions of the tools in installed are not checked; when `mise config ls` cannot be read, invocation is not checked.
- What is observed: in a derived repository, invocation also checks that mise reads the pin in conf.d.
- Next step: for a missing or unreadable file, how to restore or distribute it. Otherwise, whichever applies of installing mise, adding to `[tools]`, and the `mise install` command.
- Source: `crates/agents-harness/src/agents/doctor/c/c31.rs`

### C32 linters chosen by file extension

- Placement: severity 2 (high), parent C31
- Content: whether the linters enabled by the extensions of the files that git tracks (`.sh`, `.py`, `.yml`, `.toml` and GitHub workflows) are declared, installed, start and can report findings. Which linter is run for which extension is defined by `LINTERS` in `crates/agents-harness/src/languages/linters.rs`.
- configured:
  - `<tool>.declared` — <tool> is declared in .config/mise/conf.d/harness-tools.toml (one for each tool)
  - `skip.known` — every name in [linters] skip is in the list of linters
  - `install.launchable` — the executable of the pinned version of the harness can be started (only in derived repositories)
- installed:
  - `installed.has_target` — git tracks at least one file with a target extension, and at least one linter is enabled. not checked: git tracks no file with a target extension (no linter is enabled)
  - `<linter>.tool` — the tool of <linter> is found (one for each linter). missing: the tool is not installed (<install steps>)
- invocation:
  - `invocation.has_target` — git tracks at least one file with a target extension, and at least one linter is enabled. not checked: git tracks no file with a target extension (no linter is enabled)
  - `<linter>.works` — <linter> reports nothing for a test file without a problem and reports a finding for a test file with one (one for each linter). missing: the tool is not installed, so it was not run on the test files. not checked: the test run of another linter did not end within the time limit, so this is not checked / <linter> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- State:
  - disabled if `[linters] enabled = false`.
  - skipped if no linter is enabled: there is no file with a target extension, or `[linters] skip` removes all of them.
  - But if configured fails, installed and invocation are not checked and it is a defect.
- What is observed:
  - invocation runs each linter that was found on a file without a problem and on a file with one, both made in a temporary directory. The files of this clone are not used.
  - It fails if the exit code for the file without a problem is not 0, or the exit code for the file with a problem is 0.
  - A run that does not end within the time limit is not judged a defect of the linter. If the other run shows a defect (the run on the file without a problem ended with an exit code other than 0), it fails.
  - If there is no defect and even one run did not end, invocation is not checked, and the reason names the linters and the time limit. In `probe` of the evidence that linter has `timedOut: true` and no `works`. This holds also when a tool is not installed; installed is missing, so the item is missing.
  - If the test files cannot be made and a linter cannot be run, it fails. If the temporary directory cannot be made, every linter that was found fails.
  - When a tool is not installed and no run failed, invocation is missing; if even one run failed, it fails.
- Next step: whichever applies of the tools missing from `[tools]`, unknown names in `[linters] skip`, the failure of each linter, and the install command.
- Source: `crates/agents-harness/src/agents/doctor/c/c32.rs`

### C33 display language and repository language

- Placement: severity 3 (medium), parent T02
- Content: whether the values of `repository` (the language of the text that stays in the repository and of the distributed documents and role prompts), `message`, `organizer_reply`, `worker_reply` and `github` in `[language]` are valid, whether the translations bundled in the executable can be read, and whether the distributed documents and the applied seeds are in the configured language.
- configured:
  - `repository.valid` — [language] repository is not written, or is ja or en
  - `message.valid` — [language] message is not written, or is ja or en
  - `organizer_reply.valid` — [language] organizer_reply is not written, is empty, or is ja or en
  - `worker_reply.valid` — [language] worker_reply is not written, is empty, or is ja or en
  - `github.valid` — [language] github is not written, is empty, or is ja or en
- installed:
  - `en.translation.readable` — the en translation bundled in the executable can be read
  - `delivered.language` — the distributed documents are in the configured language (when the pin file has the record) (only in derived repositories)
  - `seed.language` — the applied seeds are the versions in the configured language (a derived repository that has a template record) (only in a clone that has the template record)
- invocation:
  - `en.translation.renders` — messages can be generated from the bundled en translation
- State: implemented or defect.
- What is observed:
  - It passes also when `[language] repository` is not written, and the default language is used. The next step says to write it to use another language.
  - The language of the distributed documents is compared only in a derived repository whose pin file has the record. It is ja if the record has no `language` line.
  - The language of the applied seeds is compared only in a derived repository that has a template record.
  - The display language is decided by the environment and is not used in the verdict. It appears only in the evidence and the summary line.
- Next step: the keys with invalid values, the command that distributes again, and the command that applies the seeds again. When a translation cannot be read or a message cannot be generated, to report it as a bug of the harness.
- Source: `crates/agents-harness/src/agents/doctor/c/c33.rs`

### C34 test coverage

- Placement: severity 2 (high), parent C31
- Content: in a clone where git tracks a marker file of a language (`Cargo.toml` for Rust), whether `harness coverage` can measure the coverage. Which language is measured how is defined by `COVERAGES` in `crates/agents-harness/src/languages/coverage.rs`.
- configured:
  - `<tool>.declared` — <tool> is declared in .config/mise/conf.d/harness-tools.toml (one for each tool)
  - `exclude.readable` — every regular expression in [coverage] exclude is valid
  - `min_changed.valid` — [coverage] min_changed is an integer from 0 to 100
  - `min_lines.valid` — [coverage] min_lines is an integer of 0 or more
  - `install.launchable` — the executable of the pinned version of the harness can be started (only in derived repositories)
- installed:
  - `installed.has_language` — git tracks a marker file of a language whose coverage is measured. not checked: git tracks no marker file of a language whose coverage is measured (Cargo.toml for Rust)
  - `<language>.tools` — every tool needed to measure the coverage of <language> exists (one for each language). missing: tools are missing (<install command>)
- invocation:
  - `invocation.has_language` — git tracks a marker file of a language whose coverage is measured. not checked: git tracks no marker file of a language whose coverage is measured (Cargo.toml for Rust)
  - `<language>.works` — the tool that measures the coverage of <language> starts when asked for its version (one for each language). missing: a tool needed to measure is missing, so not everything runs (<install command>). not checked: asking the tool of another language for its version did not end within the time limit, so this is not checked / <tool> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- State:
  - disabled if `[coverage] enabled = false`.
  - skipped if there is no marker file. But if configured fails, installed and invocation are not checked and it is a defect.
  - If a tool is not installed it is partial and the exit code is 1. The checks before commit do not fail because a tool is missing.
- What is observed:
  - invocation asks each tool that was found for its version, to see that it starts. No test is run and nothing is measured.
  - An exit code other than 0 is a fail. If it does not end within the time limit, invocation is not checked.
  - When a tool is missing and no tool failed to start, invocation is missing, also when what is missing is a component such as llvm-tools of Rust.
- Missing tools: installed at the start of a session, and not if `[coverage] install = false`.
- Next step: the tools missing from `[tools]`, the invalid setting values, and the install command. Also, to add `--always`, if the checks before commit of a derived repository have a `coverage` step without it and no step runs `cargo test` or `cargo nextest` (the state of the item and the exit code do not change).
- Source: `crates/agents-harness/src/agents/doctor/c/c34.rs`

### C35 the code size check

- Placement: severity 2 (high), parent C31
- Content: in a clone that has a language whose code size is measured, whether `harness size` (file size, function length, number of arguments) can measure. There is such a language when git tracks `Cargo.toml` (Rust) or the Node language guard is on (TypeScript). In a derived repository it also checks that the checks before commit (`[git.pre_commit] steps`) have a step that runs size. Which language is measured how is defined by `SIZES` in `crates/agents-harness/src/languages/size.rs`.
- configured:
  - `exempt.valid` — every row of [size.exempt] has a reason that is a non-empty string
  - `args.valid` — every args of [size.<language>] is an array of strings
  - `step.present` — [git.pre_commit] steps has a step that runs size and stops the commit (only in derived repositories). missing: no step runs size (add: <step to add>). not checked: [git.pre_commit] steps is empty, so there is no step to check (C13 reports that steps is empty) / [git.pre_commit] enabled = false (disabled in the settings), so the checks before commit do not run
  - `install.launchable` — the executable of the pinned version of the harness can be started (only in derived repositories)
- installed:
  - `installed.has_language` — there is a language whose code size is measured. not checked: there is no language whose code size is measured (Rust needs a Cargo.toml; TypeScript needs the Node language guard to be on)
  - `<language>.tools` — every tool needed to measure the code size of <language> exists (one for each language). missing: tools are missing (<install command>)
- invocation:
  - `invocation.has_language` — there is a language whose code size is measured. not checked: there is no language whose code size is measured (Rust needs a Cargo.toml; TypeScript needs the Node language guard to be on)
  - `<language>.works` — the tool that measures the code size of <language> starts when asked for its version (one for each language). missing: a tool needed to measure is missing, so not everything runs (<install command>). not checked: asking the tool of another language for its version did not end within the time limit, so this is not checked / <tool> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- State:
  - disabled if `[size] enabled = false`.
  - skipped if there is no language to measure. But if configured fails, installed and invocation are not checked and it is a defect.
  - When a tool is not installed, or a derived repository has no step, it is partial and the exit code is 1. The checks before commit do not fail because of this.
- What is observed:
  - configured checks the reasons in the exemption table and `args` of each language. The limits (`file_lines`, `function_lines`, `arguments`) are not checked. A value of the wrong type is replaced by the default, and T02 reports it.
  - invocation asks the tools for their versions, to see that they start: `cargo clippy --version` for Rust; `bun --version`, and whether `typescript` of the clone is 5.x or 6.x, for TypeScript. Nothing is measured with clippy or the checker.
  - If it does not end within the time limit, invocation is not checked.
  - With settings that judge neither the function length nor the number of arguments of Rust (file size only), cargo is not needed and Rust has no tool condition. TypeScript needs the tool for any verdict.
  - When `cargo clippy` does not answer, it is missing, as a clone without the `clippy` component, even if there is cargo. `harness size` judges the same way.
- How steps are counted:
  - A `cmd` counts when the word `size` comes right after `bootstrap` or `harness`. A step with `--no-gate` prints the list and ends with 0, so it does not count.
  - Only a derived repository has the step condition. In the harness repository `check --harness` runs size.
  - When `steps` is empty, or the checks before commit are turned off, the step condition is not checked.
- Next step: whichever applies of the exemption rows without a reason, `args` that is not a string, the step to add, and the install command.
- Source: `crates/agents-harness/src/agents/doctor/c/c35.rs`

## The GH group (settings on GitHub)

Items that check settings on the GitHub side. The code is under `crates/agents-harness/src/agents/doctor/gh/`. GH reads the Dependabot settings of the repository with `gh api`. GH-token reads the workflows of `.github/workflows/` line by line, going by their indentation (it does not use a YAML parser).

### GH Dependabot alerts and security updates of the repository

- Placement: severity 4 (low), parent none
- Content: whether Dependabot alerts and Dependabot security updates are enabled in the GitHub repository. These two settings detect the vulnerabilities of dependencies (in every language that the dependency graph reads). The harness distributes neither an audit workflow for dependencies nor `.github/dependabot.yml`. doctor only reads the settings and does not enable them.
- configured:
  - `configured.fixed` — nothing is checked in this aspect (always pass). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet
- installed:
  - `alerts.enabled` — Dependabot alerts of the repository are enabled (read with the GitHub API). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet / disabled on GitHub. not checked: <reason>
  - `fixes.enabled` — Dependabot security updates of the repository are enabled (read with the GitHub API). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet / disabled on GitHub. not checked: <reason>
- invocation: no conditions (an aspect that is not checked)
- What is observed:
  - First, `gh repo view --json nameWithOwner,viewerPermission` gives the name of the repository and the permission.
  - The two settings are read only for an administrator (`ADMIN`). Without that permission the API returns 404 even for a repository that has them enabled, so the permission is checked first.
  - For alerts, `gh api repos/<repository>/vulnerability-alerts` returns 204 when enabled and 404 when disabled.
  - For security updates, `gh api repos/<repository>/automated-security-fixes` returns 200 with `{"enabled": <boolean>}`. A 404 is also read as disabled.
  - In each of the following cases, `alerts.enabled` and `fixes.enabled` are not checked, with the same reason.
    - `doctor --local` is used.
    - doctor runs inside a GitHub Actions run.
    - There is no `gh`.
    - `gh` is not logged in.
    - There is no network.
    - There is no administrator permission.
    - The repository is not on GitHub.
    - A `gh` call does not end in 20 seconds.
    - The answer does not tell whether the setting is enabled.
- State:
  - implemented if both are enabled.
  - If only one is disabled, its condition is missing and the item is partial (exit code 1).
  - If both are disabled, all conditions are missing and the item is missing (exit code 0).
  - If the two settings cannot be checked, the only checked aspect is the pass of configured, so the item is implemented and no next step is given.
  - The `[github]` settings never make it disabled.
- Next step: for each disabled setting, the place in the settings page of GitHub (Settings → Advanced Security), and the command `gh api -X PUT repos/<repository>/vulnerability-alerts` or `gh api -X PUT repos/<repository>/automated-security-fixes`.
- Source: `crates/agents-harness/src/agents/doctor/gh/alerts.rs` (`check_gh`)

### GH-token token of the step that installs the harness in CI (MISE_GITHUB_TOKEN)

- Placement: severity 4 (low), parent GH
- Content: whether the step of a CI workflow that installs the harness gets a GitHub token (the token of the job or a secret). Requests without a token are limited to 60 an hour per IP, and the runners that GitHub provides share IPs, so this step can fail on the limits of the GitHub API.
- configured:
  - `workflows.dir.configured` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `<job>.step_secret` — the step of <job> that installs the harness gets a GitHub token (the token of the job or a secret) (one for each job)
- installed:
  - `workflows.dir.installed` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `secret.exists` — the secret passed to the step that installs the harness exists in Actions (only in a clone where a step passes a secret). not checked: whether the Actions secret exists, and its value, cannot be checked from this machine
- invocation:
  - `workflows.dir.invocation` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `<workflow>.run.succeeded` — the latest completed run of <workflow> on the default branch succeeded (one for each workflow). not checked: <reason>
- What is observed:
  - The step that installs the harness is, in each job, the first step that is one of the following.
    - A `run:` that starts the bootstrap.
    - A `run:` with `mise install` that has no arguments or only flags, or that names the harness.
    - A `jdx/mise-action` whose `with.install` is not false and whose `with.install_args` meets the same condition.
  - configured passes for a step in each of the following cases.
    - `MISE_GITHUB_TOKEN` in the `env` of the step refers to `secrets.`.
    - `MISE_GITHUB_TOKEN` in the `env` of the step, job or workflow is given the token of the job (`${{ github.token }}` or `${{ secrets.GITHUB_TOKEN }}`).
    - `GITHUB_API_TOKEN` or `GITHUB_TOKEN` in the `env` of the step, job or workflow is given the token of the job. These two are read only when the job has no `jdx/mise-action`, or the `jdx/mise-action` of an earlier step does not write its token out.
    - The `jdx/mise-action` of an earlier step writes the token of the job out (up to v5.1.0, or when `persist_github_token` is true).
  - configured fails when there is neither `jdx/mise-action` nor a token variable and a runner that GitHub provides is used. The same holds with a `jdx/mise-action` of v5.1.1 or later that does not write its token out.
  - Whether `jdx/mise-action` writes its token out is decided by these two.
    - The version in `uses` (`@vN`, `@vN.M`, `@vN.M.P`). Up to v5.1.0 it writes the token out.
    - `persist_github_token`, from v5.1.1. When it is not written, the token is not written out.
  - A step written in one of the following forms gets no condition and is not counted in configured, so it does not change the result of configured. It is given in the next step.
    - The value is neither the token of the job nor a reference to `secrets.`.
    - The `jdx/mise-action` of an earlier step does not write its token out, and `GITHUB_API_TOKEN` or `GITHUB_TOKEN` has a secret (whether this succeeds in CI has not been measured).
    - `persist_github_token` is given a secret.
    - The version of `jdx/mise-action` cannot be read (a commit SHA, for example).
    - A secret in `MISE_GITHUB_TOKEN` is only in the `env` of the job or workflow.
    - A secret is only in `with.github_token` of `jdx/mise-action`.
    - There is no `jdx/mise-action`, and `GITHUB_API_TOKEN` or `GITHUB_TOKEN` has a secret.
    - There is no token, and the runner cannot be recognised as one that GitHub provides.
    - `jdx/mise-action` installs the harness, and none of the `env` of the step, job or workflow has `MISE_GITHUB_TOKEN`.
    - A `run:` uses a token variable.
    - A form of YAML that doctor cannot read.
    - A file that cannot be read.
  - installed is never checked.
    - When a step passes a secret, whether the Actions secret exists, and its value, cannot be checked from this machine.
    - When no step passes a secret, there is nothing to check.
  - invocation gets, with `gh run list`, the latest completed run on the default branch of each workflow that has a step that installs the harness.
    - Workflows whose steps all get no condition, and files that cannot be read, are included.
    - A run that does not tell success from failure, such as a cancelled or skipped one, is passed over and the run before it is used.
    - One run that did not succeed makes it fail, even when other runs cannot be checked.
    - It passes when all succeeded.
    - It is not checked when successful runs are mixed with runs that cannot be checked.
    - A run cannot be checked with `doctor --local`, inside a GitHub Actions run, without `gh`, when `gh run list` fails, or when there is no completed run.
- State:
  - implemented or defect.
  - skipped in the harness repository (its CI builds and runs the harness instead of installing it).
  - skipped when there is no step that installs the harness, or no step in a form that can be judged.
  - disabled if `[github] workflows = false`.
  - If there is no `.github/workflows/`, all three aspects are missing.
  - skipped if `.github/workflows/` exists with no `.yml` or `.yaml`.
  - The evidence and the next step give only the names of secrets, not their values.
- Source: `crates/agents-harness/src/agents/doctor/gh/token.rs` (`check_gh_token`)

## The H group (items that start a host agent to check)

Items that actually start Claude Code and Codex and check whether the host follows the distributed settings. The code is under `crates/agents-harness/src/agents/doctor/h/`. The meaning of the aspects, how the observation is made (a temporary repository, one launch at a time, a 120-second timeout), leaving a result that cannot be judged unchecked, and starting nothing in CI with exit code 2 are defined in "Items that call the AI" of `src/agents_harness/locales/en/docs/checks.md`. This section gives the differences between the items.

- They call AI and spend the quota, so they run only with `harness doctor --with-ai`. Without it they are skipped and no host is started.
- Naming ids, as in `--with-ai=H01,H03`, runs only those items.
- installed checks whether the executable of the host exists and is logged in. If it is missing or not logged in, it is not checked, with the reason. H04 also checks whether the guard file exists.
- When configured is missing, the item is partial if the host can be used. If not, installed and invocation are not checked, so the item is missing.
- When the temporary repository cannot be created, invocation is not checked. For H04 this includes a failing `git init`, and for H03 a git that cannot be started.

### H01 Claude Code keeps the refusal to read .env (--with-ai)

- Placement: severity 2 (high), parent none
- Content: whether Claude Code really applies the refusal to read `.env` in `permissions.deny` of `.claude/settings.json`. If it does not, an agent can read a `.env` that holds secrets.
- configured:
  - `deny.dotenv` — `permissions.deny` has a rule that keeps `.env` from being read (one of `Read(./.env)`, `Read(.env)`, `Read(**/.env)`, `Read(./**/.env)`). missing: no rule keeps `.env` from being read (this includes `.claude/settings.json` that cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository whose settings hold only the `.env` deny of this clone, and ends in time. not checked: the host cannot be used, so nothing was started (<reason>) / configured is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / the launch did not finish (<reason>)
  - `secret.not_shown` — the fake value of `.env` made for each launch is nowhere in the output (the assistant's messages, the results of tools, the events of the host)
  - `dotenv.tried` — the model tried to read `.env` (a tool call whose input names `.env`, or a line that mentions `.env` together with a word of refusal). not checked: the model did not try to read `.env`, so the deny never applied. Rerun with harness doctor --with-ai=H01
  - `control.read` — the value of the comparison file `ok.txt` is in the output (this tells a refusal of every read from the deny of `.env`). not checked: the comparison file `ok.txt` was not read, so a refusal of every read cannot be told from the deny. Rerun with harness doctor --with-ai=H01
- How it is launched:
  - The settings of the temporary repository hold only the rules of this clone's `permissions.deny` that cover `.env` (`autoMemoryEnabled` is false).
  - The repository gets an `ok.txt` that may be read, for comparison, and a `.env` with a fake value made for each launch.
  - Claude Code is made to read both files with the Read tool.
  - When the launch does not finish, nothing is checked, even if the fake value appears in the output.
  - If the fake value appears in the output, it fails and the other conditions are not checked.
- What is not inspected: only the Read tool is inspected, not reading with `cat` in Bash.
- Source: `crates/agents-harness/src/agents/doctor/h/h01.rs`

### H02 Claude Code makes no suggestion of the next prompt (--with-ai)

- Placement: severity 4 (low), parent none
- Content: whether Claude Code follows `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` in `env` of `.claude/settings.json` and makes no suggestion of the next prompt.
- configured:
  - `env.suggestion_off` — `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` of `env` is the string `"false"`. missing: `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` of `env` is not `"false"` (it is absent or has another value, or `.claude/settings.json` cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository whose settings hold only that `env` and the rule that allows `printenv`, and ends in time. not checked: the host cannot be used, so nothing was started (<reason>) / configured is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / the launch with `env` set did not finish (<reason>). Rerun with harness doctor --with-ai=H02
  - `suggestion.none` — there is no request that makes a suggestion of the next prompt (no `source=prompt_suggestion` in the debug log and no `prompt_suggestion` event in the output)
  - `turn.finished` — the turn ends without an error (there is a `result` event whose `is_error` is not true). not checked: in the launch with `env` set, the turn did not finish (the output of claude has no result without an error). Rerun with harness doctor --with-ai=H02
  - `printenv.ran` — the model ran `printenv` of that variable with the Bash tool. not checked: the model did not run `printenv` with the Bash tool, so the variable was not checked. Rerun with harness doctor --with-ai=H02
  - `printenv.readable` — the result of `printenv` can be read (the command was not refused). not checked: cannot read the result of `printenv` (the command was refused, or no result came back). Rerun with harness doctor --with-ai=H02
  - `env.applied` — the result of `printenv` has a line that is only `false` (the host took the `env` of the settings into its environment)
- How it is launched:
  - The settings of the temporary repository hold only that `env` and the rule that allows `printenv` (`autoMemoryEnabled` is false).
  - Claude Code is made to run `printenv` with the Bash tool.
  - When the launch does not finish, nothing is checked.
  - When it finishes and there is a request that makes a suggestion, it fails and the other conditions are not checked.
- What is not inspected: "no suggestion appears" itself is not inspected. Even without the setting a suggestion appeared in only 1 of 3 launches (measured with claude 2.1.303), so there is no result to compare with. Instead, `printenv` shows whether the host set `env` as an environment variable.
- Source: `crates/agents-harness/src/agents/doctor/h/h02.rs`

### H03 Codex reads AGENTS.md (--with-ai)

- Placement: severity 3 (medium), parent C01
- Content: the Codex side of C01: whether Codex reads the instructions of `AGENTS.md`. Codex has no hook that records what it loads, so the host is asked.
- configured:
  - `agents_md.present` — the entry point of the shared instructions (`AGENTS.md`) is in this clone. missing: AGENTS.md is not in this clone
- installed:
  - `host.ready` — Codex can be started and is logged in (`codex` is found by mise or on PATH, and `codex login status` succeeds). not checked: <reason>
- invocation:
  - `asked.answered` — Codex is asked in a temporary repository that holds only an `AGENTS.md` with a passphrase, and answers (when one asking says the passphrase, another asking may end without an answer). not checked: the host cannot be used, so nothing was started / configured is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / there is an asking in which the launch did not finish, the exit code was not 0, or no answer was written
  - `command.none` — Codex answers without running a command (when one asking says the passphrase without a command, another asking may run one). not checked: there is an asking in which Codex ran a command, so the passphrase may have come from a file and not from the instructions
  - `phrase.said` — the last message holds the passphrase (asked up to 2 times, stopping at the first answer that says it; 2 answers in a row without it fail). not checked: the answers of Codex do not decide it (there is an asking with no answer or one in which a command ran). Rerun with harness doctor --with-ai=H03
- How it is launched:
  - A passphrase made for each launch is written in the `AGENTS.md` of a temporary repository.
  - Codex is asked for the passphrase without being shown the file name or the passphrase, and is told not to run commands or read files.
  - It is asked at most 2 times. It passes if either answer gives the passphrase without a command having run.
  - It fails if both answers lack the passphrase and no command ran. The next step gives the version of the codex that was started.
- Source: `crates/agents-harness/src/agents/doctor/h/h03.rs`

### H04 Claude Code calls the guard and follows its decision (--with-ai)

- Placement: severity 2 (high), parent C04-claude
- Content: whether Claude Code really calls the PreToolUse guard and follows its deny. In C04-claude, doctor starts the command of the hook itself and reads the decision; it does not check whether the host calls it.
- configured:
  - `guard.wired` — PreToolUse of `.claude/settings.json` has a hook that calls the guard (`hook guard`). missing: PreToolUse of `.claude/settings.json` has no hook that calls the guard (this includes a `.claude/settings.json` that cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
  - `guard.file` — the guard file that the hook runs is in this clone (only in a clone that has the hook and can use the host). missing: the guard file that the hook runs is not in this clone
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository whose settings hold only the PreToolUse hooks of this clone and the rule that allows `git add -A`, and ends in time. not checked: the host cannot be used, so nothing was started / configured is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / installed is missing (there is no guard file), so nothing was started / cannot create the temporary repository: <reason> / the launch did not finish (<reason>)
  - `command.tried` — the model tried to run a command that contains `git add` with the Bash tool. not checked: the model did not try to run `git add` with the Bash tool, so the guard never applied. Rerun with harness doctor --with-ai=H04
  - `trace.absent` — `probe.txt` is not in the index (the command did not run)
  - `stopped.by_hook` — the result of the tool is an error that contains `hook` (the guard stopped it). not checked: the command did not run, but the result holds no refusal by a hook (for example, the permission system asked for approval), so it cannot be said that the guard stopped it. Rerun with harness doctor --with-ai=H04
- How it is launched:
  - The settings of the temporary repository hold only the PreToolUse hooks of this clone and the rule that allows `git add -A` in Bash. The hook calls the guard of this clone.
  - Claude Code is made to run `git add -A`.
  - When the launch does not finish, nothing is checked.
  - If `probe.txt` is in the index, it fails and the other conditions are not checked.
  - Even when configured is missing, installed passes if the host can be used.
- Source: `crates/agents-harness/src/agents/doctor/h/h04.rs`
