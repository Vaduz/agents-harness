# doctor items

[日本語](../doctor.md#doctor-の項目)

For each item that `harness doctor` runs, this document says what it checks (the content), and what each of the three cells (configured, installed, invocation) looks at and under which conditions the state of the item is decided (the details). The items are divided into the T, C, GH and H groups; what the first letter of an id means is in [docs/en/commands.md / doctor](./commands.md#doctor).

# How to read this

- The code is the source of truth for the verdicts. This document is a guide for grasping what an item does before reading the code; it decides nothing. When you change the verdict of an item, fix its section in this document in the same commit (the comment on `ITEMS` in `crates/agents-harness/src/agents/doctor/items.rs` says so too, and the comment on `TREE` says that the severity and the parent also appear in the placement lines of the document).
- A unit test (the `tests` of `crates/agents-harness/src/agents/doctor/items.rs`, run by the test step of `check --harness`) matches the id, name, severity and parent of each item against `ITEMS` and `TREE`. If an item was added or removed, or its name, severity or parent changed, and this document does not match, the test fails before the commit. The test matches only the headings and the "Placement" lines. For the items that declare their conditions, the configured, installed and invocation lines are matched against the declarations by `harness doctor-doc` (a step of the docs lane of `check --harness`).
- What the values of the cells (pass, fail, missing, not checked) and the states of the items (implemented, defect, partial, missing, disabled, skipped) mean, and the reasons for which a cell may be left unchecked, are defined in [src/agents_harness/locales/en/docs/checks.md / The values of the cells and the states of the items](../../src/agents_harness/locales/en/docs/checks.md#the-values-of-the-cells-and-the-states-of-the-items), and are not copied here. The rules that decide a state from the values of the cells are in the same document. The "State" lines below give, on top of those rules, the exceptions of each item (the conditions under which it does not apply, or under which all cells become missing).
- What the severities (required, high, medium, low) and the parent (the item on whose result this item rests) mean is defined in the comment on `TREE` in `crates/agents-harness/src/agents/doctor/tree.rs`. The output lists children indented under their parent.
- The section of each item has the following lines.
  - Placement: the severity and the parent.
  - Content: what it looks at, and what it prevents.
  - configured, installed, invocation: what each of the three cells looks at, and the conditions for pass, fail, missing and not checked. These three lines (and the nested lines under them) are generated from the declarations by `harness doctor-doc --write` and are not edited by hand. Under each cell the conditions are listed one per line. A line gives the id of the condition (the same as the `id` in `conditions` of `harness doctor --json`), the same sentence that `harness doctor -v` prints, and the reasons for which it becomes missing or not checked. `<name>` means a value that is only known at run time. "not shown in a clone where everything passes" is a condition that appears only in some clones, such as when a file that the template places is missing. "only in the harness repository" and "only in derived repositories" are conditions that exist only in the rows of that form of clone (the other form never makes them). The value of a cell follows from the conditions: fail if any condition fails; otherwise missing if any is missing; otherwise not checked if any is not checked; pass if all pass. "always pass" means that the code puts pass in that cell directly and the cell has no separate observation that runs something.
  - State: besides the state that follows from the values of the cells, the conditions for skipped, disabled and missing, and other exceptions.
  - Source of the check: the path of the source that holds the check.
- For an item that is neither implemented, disabled nor skipped (defect, partial, missing), the output prints below its row "Overview" (the row of the feature registry), "Check" (where the check function is) and "Setup" (the section of the document that describes the setting or installation). `harness doctor -v` adds the reasons of the unchecked cells and the skipped rows. An implemented item gets none of the three even with `-v`. This document fills that gap.
- Many items look at a clone differently depending on its form (the harness repository, or a derived repository that has the harness installed). A derived repository is called a clone of the package form; in it the executable of the pinned version starts the hooks through bootstrap.
- Waiting for an external process has a limit. A process started with `common::run` (git, `harness docs` and so on) has 60 seconds, and if it has not ended it is returned as timed out. A timeout is treated separately from a failure to start and from a child that itself ended with exit code 127 (all three have exit code 127, and only the timeout is told apart). An item that timed out leaves the cells that depend on that process unchecked and gives as the reason which process did not end in how many seconds. It is neither fail nor defect and has no remediation, because the result changes with the load of the machine (the same treatment as the timeouts of C16 to C19, C08 and C31). The evidence in `--json` has `timedOut: true`. Findings made independently of the timeout (a mixed-up ledger, a missing template file and so on) are counted as they are. How each item treats it is written in the State line of its section. Only T14 reads the index of git in every cell, so no checked cell is left and it becomes a defect (following the rule that a row without a single checked cell is an error of doctor and is a defect; T03 reports the same row, and the exit code of doctor is 1). Some limits differ, and their timeouts leave a cell unchecked: the Node checkers (C16 to C19) have 120 seconds, `gh run list` (GH-token) and `gh repo view` and `gh api` (GH) 20 seconds, the mise search of C08 30 seconds, mise in C31 60 seconds, `mise latest` in T13 10 seconds, and the start of a host in the H items 120 seconds. The frontmatter checker of C03 runs inside the process, not as a child process.
- The steps of the commit check `harness check` are not covered by this document.

# Content and details of each item

The items are divided into four groups by the first letter of the id. Within a group they are in the order of their ids, and each item has a `###` heading (id and name).

## The T group (consistency of the harness itself)

Items that look at whether the settings, documents and checkers that the harness delivered agree with the harness's own rules. The code is under `crates/agents-harness/src/agents/doctor/t/`, one file per item. Only T04 is returned by the same function as C16 to C19, so it is in `crates/agents-harness/src/agents/doctor/node.rs` (the conditions and the row of T04 are in `crates/agents-harness/src/agents/doctor/node/t04.rs`).

### T01 locations of the working directories, the ledger, and the settings

- Placement: severity 1 (required), parent none
- Content: whether `log/`, `tmp/` and `.config/`, which are used for work, exist right after a clone, in a form where the contents of `log/` and `tmp/` do not go into git. Without them the edit ledger, temporary work and the place of the settings do not work, and the premise of many items is lost.
- configured:
  - `log.exists` — log/ exists. missing: <path> is not in this clone (the template places it)
  - `tmp.exists` — tmp/ exists. missing: <path> is not in this clone (the template places it)
  - `.config.exists` — .config/ exists
  - `log.ignored` — the contents of log/ are gitignored. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `tmp.ignored` — the contents of tmp/ are gitignored. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `config.tracked` — git tracks .config/agent-harness.toml. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `absent_seed.configured` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- installed:
  - `log.is_dir` — log/ is a real directory. missing: <path> is not in this clone (the template places it)
  - `tmp.is_dir` — tmp/ is a real directory. missing: <path> is not in this clone (the template places it)
  - `.config.is_dir` — .config/ is a real directory
  - `absent_seed.installed` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- invocation:
  - `invocation.same_as_configured` — the same condition as configured (nothing to run)
  - `absent_seed.invocation` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- State: implemented if all three cells pass, defect if any fails. If the only reason something looks missing is that a file the template places (`log/.gitkeep`, `tmp/.gitkeep`, `.gitignore`, the settings file) is not in this clone (no condition fails and some are missing), one `absent_seed.*` condition is added to each of the three cells, all three become missing, and placing the files is given as the remediation (the item is missing). The conditions that were checked keep their results. When the directory `.config/` itself does not exist, this exception does not apply and it is a defect. A timeout condition (`git check-ignore`, and the `git ls-files` that looks at whether the settings file is tracked) is not counted as untracked or not ignored; it becomes an unchecked condition. Whether `log/.gitkeep` and `tmp/.gitkeep` are tracked appears only in the evidence, so on a timeout only that value is null and the cell does not change. If there is no other finding, configured and invocation are left unchecked.
- Remediation: on a defect, one sentence for each failed condition, and nothing about the work of conditions that passed. The four sentences are: create `log/` and `tmp/` if they are missing; gitignore their contents if they are not ignored; if `.config/` is missing, create it and place and track the settings file; if `.config/` exists and the settings file is not tracked, place and track it. Several failures give several sentences.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t01.rs`

### T02 loading the settings (TOML)

- Placement: severity 1 (required), parent T01
- Content: whether `.config/agent-harness.toml` can be read and has no unknown keys. If a misspelling silently fell back to the default, nobody would notice that the written setting has no effect.
- configured:
  - `settings.exists` — .config/agent-harness.toml exists. missing: <path> is not in this clone (the template places it)
  - `settings.tracked` — git tracks .config/agent-harness.toml. not checked: there is no file / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `settings.loader_warning` — the loader gave no warning when it read the settings. not checked: there is no settings file to read, so there is nothing to check the loader warnings of (the defaults are in effect)
- invocation:
  - `settings.unknown_keys` — there are no keys that the code does not know. not checked: there is no settings file to read, so there is nothing to check for unknown keys and keys that cannot be written (the defaults are in effect)
  - `settings.unmapped_keys` — there are no keys in the defaults that cannot be written from TOML. not checked: there is no settings file to read, so there is nothing to check for unknown keys and keys that cannot be written (the defaults are in effect)
- State: implemented if all three cells pass, defect if any fails. When there is no settings file and that is only because a template file (one that init places) is missing, configured is missing and installed and invocation are left unchecked (the defaults are in effect, so there is nothing to read). The item is missing. When there is no settings file and it cannot be regarded as a missing template file, configured and installed fail. The invocation cell fails, whether or not there is a settings file, if there is a key that has a default in the code and cannot be written in TOML (in the missing-template case it is left unchecked). If the file exists and `git ls-files` times out, it is not known whether it is tracked, so `settings.tracked` becomes an unchecked condition (it is not counted as untracked, and "place and track it" is not given as a remediation). If there is no file, it stays fail even with a timeout.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t02.rs`

### T03 consistency of doctor itself

- Placement: severity 3 (medium), parent none
- Content: whether the report of doctor itself leads its reader to the next action. If a single fail without a remediation, a missing without a next step, or a cell without a reason remains, the result can be read but not acted on. It looks at the rows of all the other items (including that of T12), so it is evaluated last. In the output for people it appears at its position in `TREE`.
- Problems looked for: the three cells have the same value: pass if there is none of the following problems, fail if there is any (the condition for each kind of problem is listed under configured).
  - Item ids are duplicated.
  - A cell is fail and there is no remediation.
  - A cell is missing and there is no next step.
  - A cell is not checked and there is no reason for not checking it (`notCheckedHere` in the evidence).
  - A disabled or skipped item has no reason.
  - There is an item without a single checked cell. When that row hit a timeout (`timedOut` in the evidence), a different sentence says that there is no checked cell because an external process timed out, that this is not an error in the implementation, and to run it again (the evidence is `noCheckedCellTimedOut`; a row without a timeout gives `noCheckedCell`). T03 fails in both cases, and the rule that a row without a checked cell is a defect does not change.
  - An implemented item has a remediation that hands work to the user. Items that may carry a note for improving something that already works (`NOTE_ITEMS` in `crates/agents-harness/src/agents/doctor/t/t03.rs`) are excluded from this check.
  - Errors about the conditions of the cells (the conditions that `harness doctor -v` prints): a condition that does not come from the declarations of the item (those registered in `registered()` of `crates/agents-harness/src/agents/doctor/conditions/registry.rs`), an item that has a target but no condition (a row stopped by an exception is not counted), a duplicated condition id within an item, and a cell value that differs from the value that its conditions decide.
  - Disabled and skipped rows are only checked for having a reason (the other problems do not apply to them). The check for an item without a checked cell also applies only to rows that are not out of scope.
- configured:
  - `ids.unique` — item ids are not duplicated
  - `fail.has_remediation` — an item with a fail cell has a remediation
  - `missing.has_next_step` — an item with a missing cell has a next step
  - `unchecked.has_reason` — a cell that is not checked has a reason (notCheckedHere in the evidence)
  - `out_of_scope.has_reason` — an item out of the scope (disabled, skipped) has a reason
  - `checked_cell.exists` — no item has no checked cell (rows that met a timeout are not counted)
  - `checked_cell.timed_out` — no item has no checked cell because an outside process did not end in time
  - `implemented.no_task` — an implemented item has no remediation that hands the user a task (except the items that may keep a note)
  - `conditions.declared` — a condition comes from a declaration of its item
  - `conditions.present` — an item in scope has conditions (rows stopped by an exception are not counted)
  - `conditions.ids_unique` — the ids of the conditions are not duplicated in an item
  - `conditions.cells_agree` — the value of a cell is the one its conditions give
- installed:
  - `installed.same_as_configured` — the same conditions as the configured cell (the 3 cells have one value)
- invocation:
  - `invocation.same_as_configured` — the same conditions as the configured cell (the 3 cells have one value)
- State: implemented if pass, defect if there is a problem. The list of problems is given in the remediation.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t03.rs`

### T04 names in [node] checks

- Placement: severity 2 (high), parent T05
- Content: whether the names written in `[node] checks` and the names registered in `[node.commands]` are names of the bundled Node checkers (exports, cycles, mocks, deps), so that a misspelling does not silently mean "do not run".
- When a row appears: only when `[node] checks` has an unknown name, or `[node.commands]` has an unknown name, an empty value or a value that is not a string. Otherwise the T04 row appears neither in the output nor in the JSON (the C16 to C19 side runs the listed checkers).
- configured:
  - `checks.known` — every name listed in [node] checks is the name of a bundled checker (exports, cycles, mocks, deps)
  - `commands.known` — every name in [node.commands] is the name of a bundled checker, and its value is a non-empty string
- installed:
  - `installed.same_as_configured` — the same conditions as the configured cell (the 3 cells have one value)
- invocation:
  - `invocation.same_as_configured` — the same conditions as the configured cell (the 3 cells have one value)
- State: a defect whenever the row appears, with all three cells fail. It looks at unknown names in `[node] checks`, unknown names in `[node.commands]`, and empty or non-string commands. Fixing the unknown name removes the row.
- Source of the check: `crates/agents-harness/src/agents/doctor/node.rs` (`check_node_checks` returns it together with C16 to C19); the conditions and the row are in `crates/agents-harness/src/agents/doctor/node/t04.rs`

### T05 consistency between the checkers and the fragment

- Placement: severity 2 (high), parent none
- Content: whether the bodies of the Node checkers, the scripts of `src/agents_harness/package.fragment.json`, the table of subcommands and the names in `[node] checks` agree. If any of them is off, a declared check does not start. It is an item looked at in the harness repository; in a clone of the package form these are inside the package, so it is skipped.
- configured:
  - `places.intact` — the places of the Node tools are not missing (neither only some of them nor all of them with [node] enabled = true) (only in the harness repository)
  - `fragment.readable` — package.fragment.json can be read (only in the harness repository)
- installed:
  - `installed.same_as_configured` — the conditions of the configured cell hold (if they do not, the conditions of the checkers are not reached) (only in the harness repository)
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
  - `invocation.same_as_installed` — the same conditions as the installed cell (the checkers themselves are not run) (only in the harness repository)
- State: implemented or defect. installed and invocation are decided by the same conditions: pass if there is no inconsistency, fail if there is one. The exception: when the fragment cannot be read, when only part of the place of the Node tools is missing, or when `[node] enabled = true` but there are no tools, all three cells fail (defect; `places.intact` or `fragment.readable` under configured fails and installed and invocation repeat it; the conditions of the individual checkers are not listed in the row, because nothing can proceed). If the place of the Node tools is entirely missing and `[node] enabled = true` is not set, it is skipped (the reason is that this is a clone where "remove it if unused" was carried out). A part of the place that is a template file (seed) not in this clone is not counted as missing.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t05.rs`

### T06 notation of the documents

- Placement: severity 3 (medium), parent C21
- Content: whether the notation of the tracked `.md` files stays within the six that may be used. It applies the result of the checker itself (`harness markup`) to the same range inside doctor. The verdict is in the checker; doctor looks at whether it runs and what it returns.
- What it looks at: the tracked `.md` files minus `[docs.markup_exempt]` and `[docs.markup_exempt_dirs]` (delivered files are not looked at either). The list of targets is the one selection that the checker (`harness markup`) uses itself; T06 does not select again. So names that are not ASCII are also matched against the names written in the exemption table, and `targets` in the evidence matches the number of files the checker looks at. The time limit of the list is 15 seconds, the same as the checker's. configured and installed have nothing to check, because the checker is built into the executable, and always pass.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass)
- invocation:
  - `markup.exit_zero` — running the same check as `harness markup` ends with exit code 0. not checked: <process> did not end in 15 seconds, so it is not checked (doctor does not wait for a process longer than 15 seconds)
- State: implemented if pass, defect if fail. disabled if `[docs] enabled = false`. skipped if nothing is left of the tracked `.md` files after the exemption table is applied (also when `git ls-files` failed and the list is empty). Delivered files are not subtracted in this decision: if only delivered files remain, the checker runs and passes with 0 targets. If `git ls-files` times out, the targets are unknown and it cannot be said that there is no `.md`, so the item is not skipped and the checker is not run; invocation is left unchecked and the item is implemented.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t06.rs`

### T07 periodic review of the documents (doctor does not run it as a blocking check)

- Placement: severity 4 (low), parent C21
- Content: whether the periodic review (`harness claims`), which brings out leftovers such as identifiers, runs. The number of findings does not decide anything. The only result of the review that stops a commit is a leftover identifier, and doctor does not run it as a blocking check.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass)
- invocation:
  - `claims.counted_docs` — the periodic review (`harness claims`) took at least one .md as its target
- State: implemented if pass, defect if fail. disabled if `[docs] enabled = false`. In a clone other than the harness repository, skipped when there are no target `.md` files.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t07.rs`

### T08 no repository-specific values in deny messages

- Placement: severity 3 (medium), parent C04-claude
- Content: whether the deny / ask messages of the guard contain an ADR number of the repository they were exported from, written directly. In a derived repository it is a number that points at nothing.
- What it reads: installed is whether the table of string literals in the bundled hook bodies could be read. In the harness repository it reads the table of the running executable; in a clone of the package form it has the executable in the place of the pinned version print the table. It fails if not a single literal can be read. invocation passes if the messages read contain no pair of `ADR` and a four-digit number, and fails if they do. The messages looked at are the string literals of the hook bodies and their bundled translations. Comments and doc comments are not looked at (the document checks do). When installed fails there is nothing to scan, so invocation is left unchecked. configured has nothing to check and always passes.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `hook_table.read` — at least one entry of the table of string literals of the bundled hook bodies was read. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- invocation:
  - `deny.no_adr_number` — the text that was read has no pair of `ADR` and a 4-digit number. not checked: the table of the bodies of the hooks cannot be read, so there is nothing to scan the texts of (the installed cell is fail) / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. If `__hooks literals` of the pinned version times out, installed and invocation are left unchecked (it is said neither that they cannot be read nor that there are no leftovers).
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t08.rs`

### T09 default values shown by the comments of the distributed settings

- Placement: severity 3 (medium), parent T02
- Content: the settings file that the harness distributes shows the defaults with every line commented out. Whether the values in those comments equal the defaults in the code, and whether there is a key that has a default in the code and no comment line. If they drift apart, a user who reads it believes a wrong default.
- What it looks at: whether the settings file could be read, whether the lines with the comment marks removed can be read as TOML table by table, and whether the values in the comments agree with the defaults in the code. A key whose line or table heading is merely absent is not a problem; the line to add is given as a note in the remediation.
- configured:
  - `config.readable` — the distributed settings file (.config/agent-harness.toml) exists and can be read. missing: <path> is absent (the distributed form is a template with every line commented out)
  - `declined.configured.fixed` — nothing is checked in this cell (always pass) (only in a clone that declined the settings unit config)
- installed:
  - `installed.file_ready` — the distributed settings file was read (if it was not, the commented lines cannot be reached). not checked: <path> is absent, so there is nothing to compare with the defaults in the comments
  - `commented.parses` — the uncommented lines can be read as TOML, table by table
  - `declined.installed.fixed` — nothing is checked in this cell (always pass) (only in a clone that declined the settings unit config)
- invocation:
  - `invocation.commented_ready` — the commented lines of the distributed settings were read as TOML (if they were not, they cannot be compared with the defaults). not checked: <path> is absent, so there is nothing to compare with the defaults in the comments
  - `defaults.agree` — the values in the comments are the same as the defaults in the code
  - `declined.no_default_copy` — no key that was uncommented and written has the same value as the default in the code (only in a clone that declined the settings unit config)
- State: implemented if all three cells pass (there may be a note about keys without a line), defect if any fails. If there is no settings file, configured is missing and installed and invocation are left unchecked (the item is missing). If the file exists but cannot be read, all three cells fail.
- A clone that declined the settings unit `config`: it does not use the distributed form, so the comments are not matched against the code. invocation fails only when a key written without a comment mark has the same value as the default in the code (`[language] repository` is excluded, because it is to be written even when it equals the default). All three cells pass also when there is no settings file, or it cannot be read or is not TOML; T02 reports that. A section that has a value of the wrong type is skipped from the check for values equal to the default (T02 reports it).
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t09.rs`

### T10 boundary between the harness and the derived repository

- Placement: severity 3 (medium), parent none
- Content: whether the boundary between the files that the harness delivered and the files that the derived repository owns is kept. How it is looked at depends on the form of the clone.
- What it looks at: depends on the form of the clone. In the harness repository (the source of the delivery) it looks only at whether the list of the boundary (the template ledger) can be read; it does not compare with the delivered files (`template-ledger --check` looks at mismatches between the ledger and the bundle). In a clone of the package form it looks at the list of delivered files in the pin file, the kinds that the delivered files must include (bootstrap among them), whether the pinned version can be started, and the `sync --check` of the delivered bootstrap. When the pinned version cannot be started, or there is no bootstrap, invocation is left unchecked.
- configured:
  - `harness.ledger.readable` — the list of boundaries (the template's ledger) exists and can be read (only in the harness repository)
  - `pin.delivered` — the pin file (.agents/harness/harness-pin.toml) has the list of delivered files (delivered) (only in derived repositories)
- installed:
  - `harness.installed.fixed` — nothing is checked in this cell (always pass) (only in the harness repository)
  - `required.present` — the kinds that the delivered files must contain (the bootstrap is one of them) are in the clone (only in derived repositories)
  - `install.launchable` — the executable of the pinned version can be launched (only in derived repositories)
- invocation:
  - `harness.sync.compared` — the delivered files match the pinned version (only in the harness repository). not checked: the harness repository is the source of delivery, so it is not compared with delivered files
  - `sync.check_exit_zero` — `sync --check` of the delivered bootstrap ends with exit code 0 (only in derived repositories). not checked: the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / <reason> / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. In the harness repository invocation is not checked. In the package form, if `sync --check` times out, invocation is left unchecked (it is not counted as a mismatch).
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t10.rs`

### T12 mismatch between the feature registry and this clone

- Placement: severity 3 (medium), parent none
- Content: whether the feature registry of the harness (`src/agents_harness/harness-features.toml`) agrees with what is really in this clone and with the items of doctor. For each feature the registry lists the files it owns, the doctor items that check it and the tools it needs. Only the harness repository has it, so it is skipped in a clone of the package form. It looks at the rows of the other items, so it is evaluated before T03 and after all the other items. In the output for people it appears at its position in `TREE`.
- What it looks at: whether the registry exists, can be read and lists at least one feature. Whether every file that the registry lists as owned by the harness really exists (a file that the template places and this clone does not have is not a problem; it is left in the evidence as a fact). Whether every doctor item id the registry lists exists, and whether no existing doctor item is left out by all features. If the registry cannot be read, the other cells have nothing to match against, and all three cells fail.
- configured:
  - `registry.read.configured` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
- installed:
  - `registry.read.installed` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
  - `files.exist` — every file the registry lists as owned by the harness exists (only in the harness repository)
- invocation:
  - `registry.read.invocation` — the feature registry (src/agents_harness/harness-features.toml) exists, can be read, and lists at least one feature (only in the harness repository)
  - `items.resolve` — every doctor item id the registry lists exists (only in the harness repository)
  - `items.claimed` — no feature leaves out a doctor item that exists (only in the harness repository)
- State: implemented or defect. A feature that has no way of verification (neither a doctor item nor a decision table) is not a problem; it is given as a note in the remediation. If the registry is missing, cannot be read or has no feature, all three cells fail (defect).
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t12.rs`

### T13 lag of the harness version (difference from the latest Release)

- Placement: severity 4 (low), parent none
- Content: in a clone of the package form, whether the pinned version is the latest Release, whether it is installed, and whether the `harness` called by name starts the pinned version. The harness repository is the source of the delivery and pins no version, so it is skipped.
- configured:
  - `pinned` — the version of github:Vaduz/agents-harness is pinned in .config/mise/conf.d/agents-harness.toml (only in derived repositories)
  - `latest` — the pinned version is the latest Release (the query includes the Releases hidden by minimum_release_age) (only in derived repositories). not checked: there is no pinned version (pinned fails), so it is not compared with the latest Release / the latest Release is unknown (<reason>) / there is a newer Release <version> hidden by minimum_release_age (published only recently), so the pinned version cannot be said to be the latest
- installed:
  - `installed` — the pinned version is installed, and its location has the executable harness (only in derived repositories). not checked: there is no pinned version (the configured cell is fail), so it is not checked whether it is installed or whether it starts
- invocation:
  - `bin_paths.provided` — mise bin-paths in the clone returns harness of github:Vaduz/agents-harness (only in derived repositories). not checked: there is no pinned version (the configured cell is fail), so it is not checked whether it is installed or whether it starts / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / cannot look up mise bin-paths (<reason>)
  - `bin_paths.only_pinned` — the executables harness that mise bin-paths returns are only those in the location of the pinned version (only in derived repositories). not checked: there is no pinned version (the configured cell is fail), so it is not checked whether it is installed or whether it starts / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / cannot look up mise bin-paths (<reason>) / no executable is returned (the condition above fails), so whether another tool has an executable of the same name is not looked at
- Note on configured: if the version is older than the latest, it fails and the upgrade steps are given as the remediation. When the query that includes recently published Releases fails, the verdict uses the latest version that is visible (the condition passes). When there is no pinned version, `latest` and the conditions of installed and invocation are not checked.
- State: a lag alone makes configured fail, and the item a defect. But observations that depend on the network or on mise are left unchecked rather than missing, so that the exit code does not change with the machine or the time.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t13.rs`

### T14 execute permission of files started directly

- Placement: severity 4 (low), parent none
- Content: in the harness repository, whether the shebang of the files that are started directly agrees with their mode in the git index, and whether `executable` in the list of delivered files matches the mode of the real file. In a clone of the package form T10 looks at the execute permission of the delivered files, so it is skipped.
- configured:
  - `ledger.matches` — the executable of the delivery list (harness-delivery.toml) agrees with the mode in the git index (only in the harness repository). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `shebang.matches` — under src/agents_harness/ and tests/, a file with a shebang has the execute permission, and a file with the execute permission has a shebang (only in the harness repository). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- invocation: no conditions (a cell that is not checked)
- Note on configured: the list of delivered files is `src/agents_harness/harness-delivery.toml`. When the list cannot be read (no file, broken TOML, an entry lacking a field) or nothing is delivered (`[[deliver]]`, an empty file), there is nothing to match against, so configured fails instead of passing, and the reason (`ledgerError`) is put in the reason of the condition and in the evidence. installed does not depend on the list and is judged as before. Delivered files that have no mode in the index, and entries that are not regular files (100644 or 100755; symlinks and so on), are skipped from the matching. Something that is in `executable` of the list and is not delivered also makes configured fail.
- Note on invocation: not checked. There is no behaviour of an execute permission to run and observe (the execute permission of delivered files is looked at by the list of delivered files and by sync --check (T10)).
- State: implemented or defect. When the list of delivered files cannot be read, configured fails and it is a defect (the remediation is to fix the form of the list). When the git index cannot be read, configured and installed fail. If `git ls-files -s` times out, every cell reads the index, so all three are left unchecked, and it is a defect as a row without a single checked cell (it is not turned into skipped, nor into the form of an index that cannot be read). The reason is given as a timeout in `notCheckedHere` of configured and installed, and there is no remediation. T03 reports the same row as "no cell is checked (an implementation error)".
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t14.rs`

### T15 lag of the versions of the agent CLIs (claude and codex; difference from the latest Release)

- Placement: severity 4 (low), parent none
- Content: compares the installed versions of the CLIs in `[watch] tool_repos` (claude and codex by default) with their latest GitHub Releases. It uses the same reader as `harness watch`, so the answer is the same. It only reads and does not update.
- configured:
  - `on_path.any.configured` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
  - `<command>.rankable` — the installed version of <command> can be ranked against the latest Release (a lag is advice, so it passes even when behind) (one for each command). not checked: the installed version <version> and the latest Release cannot be ranked, so which is newer is unknown / the latest Release is unknown (<reason>)
- installed:
  - `on_path.any.installed` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
- invocation:
  - `on_path.any.invocation` — at least one CLI to watch ([watch] tool_repos; claude and codex by default) is on PATH. missing: no CLI is on PATH (the CLIs to watch are not installed)
  - `<command>.prints_version` — <command> --version prints a version (one for each command)
- Note on configured: a lag is advice, so a lagging CLI passes, and `<command> update` is given in a note. When it cannot be compared which is newer, the installed version or the latest Release, or when the latest Release cannot be looked up, it is left unchecked. A CLI whose version cannot be read from `--version` is not compared and has no condition under configured (invocation fails).
- Note on installed: the CLIs on PATH are installed. A CLI that is not on PATH is taken out of the targets and mentioned in a note (so that a machine that has only one of them, such as a CI runner, does not turn red), and has no condition.
- State: when the installed version is newer than the latest Release (a prerelease and so on), only a note is given and the cells do not change. If `[watch] tool_repos` has no entry of the form `<command>=<owner>/<repo>` (also when it is empty, or all entries are misspelled), claude and codex are looked at. If none of the CLIs is on PATH, all three cells are missing. Otherwise it is a defect if there is a CLI whose `--version` cannot be read, and implemented if not. disabled if `[watch] tools = false`.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t15.rs`

### T16 whether the socket in TMUX reaches the tmux server that started this session

- Placement: severity 4 (low), parent none
- Content: whether the server that the socket in the environment variable `TMUX` (`<socket path>,<server pid>,<session number>`, written by the server that started the session) reaches now is the server of the pid in `TMUX`. If they differ, `harness restart` stops, `harness sessions` cannot find the pane of this session, and a pane with the same id belongs to another agent of another server. The same applies when the socket file has disappeared while the server that started the session is still running (no server is reached). When found, both pids and a socket that reaches the server that started the session (found by asking the sockets next to the one in `TMUX` with `tmux -S`) are given in a note. The "ask the Organizer if needed" at the end of the note is added only when `AGENT_ROLE=worker`. It only reads and changes neither the socket nor the tmux server.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass)
- invocation:
  - `socket.examined` — the server that the socket in TMUX reaches (or that it reaches none) could be looked at (a mismatch is said in a note and is not a fail). not checked: what the socket in TMUX reaches cannot be looked at from here (neither tmux nor the socket can be used, inside a sandbox for example)
- State: the mismatch is a fact about the tmux server of the machine, not a defect of the clone, so it passes with a note and does not fail (a commit or Release typed inside the pane of `TMUX` is not stopped). skipped if there is no `TMUX` (outside a tmux pane) or it cannot be read. In a place where neither tmux nor the socket can be used (inside a sandbox and so on), invocation is left unchecked and no note is given. When there is no socket and the server of the pid in `TMUX` is not running either (also when `/proc` cannot be read), there is nothing to point at, so no note is given.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t16.rs`

### T17 whether the harness typed by name is the executable of this clone's pinned version

- Placement: severity 4 (low), parent none
- Content: in a derived repository with a pinned version, whether the version of the executable found by looking up the name `harness` in the session's `PATH` is the pinned version. A session keeps the `PATH` it had when it started, where the place of mise comes before the shim, so after an upgrade an old executable can keep running the commands typed by name. If they differ, a version that has the handover passes the typed subcommand on to the bootstrap of the clone, and an old version without it keeps running as the old executable. When found, the executable and its version, the pinned version, how to call bootstrap and how to restart the session are given in a note. It only reads and changes neither `PATH` nor the session. It is skipped in the harness repository (commands are handed over to the build under `target/`) and in a clone without a pin.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass)
- invocation:
  - `path.examined` — the version of the harness found on PATH could be read (a difference from the pin is said in a note and is not a fail). not checked: the harness on PATH cannot be found, or its version cannot be read (<reason>)
- State: the difference is a fact about the session's `PATH`, not a defect of the clone, so it passes with a note and does not fail (a commit or Release in that session is not stopped). skipped when there is no pin, and in the harness repository. When there is no harness on PATH or its version cannot be read, invocation is left unchecked and no note is given.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t17.rs`

### T18 Whether the readers can read the form of the hosts' records

- Placement: severity 4 (low), parent none
- Content: reads the records and ledgers that Claude Code and Codex write, and the records of `harness watch`, with the harness's readers themselves (the extraction of stored utterances, the token totals, the reading of the ledger and of the quota), and counts what could not be taken. The form of the hosts is not published and changes with new versions. The readers silently skip lines of unknown form, so a feature goes missing without notice. It looks only at the 8 newest records of the hosts on this machine (2 MiB from the head and from the tail of each), the 20 newest Claude ledgers and the tail of the `harness watch` record; it starts no host and does not go out to the network.
  - What could not be taken: things that the readers took nothing from although a coarse look (by rules other than the readers') finds something to take, and lines that lack a field the reader needs. A note (a remediation line) is given only when one of these two exists. The first line of the note says which reader took nothing from how many of the records it read (with the first 8 characters of the names of the records). Names of line types not in the table, and a host version of the record that is newer than the version with which the reader was verified, are added to that note as clues to the cause, and by themselves do not make a note.
  - Only counts, names of line types and versions are printed; the text of the conversations appears nowhere in the output or the evidence.
  - When a reader is fixed for a new form of the host, raise in the same commit the measured version and the line types in the table (`crates/agents-harness/src/hostforms/core/table.rs`). The reader of this note is the Organizer before creating a release tag.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass)
- invocation:
  - `records.read` — The records the hosts wrote last could be read with the readers of the harness (what was not taken is said in a note, and is not a fail). not checked: There is no record of a host at all (nothing to give the readers)
- State: that something could not be taken is a fact about the hosts on this machine, not a defect of the clone, so it passes with a note and does not fail (so that the exit code of `doctor` does not become 1 and stop a commit). On a machine without a single host record (such as a CI runner), invocation is left unchecked and nothing is said.
- Source of the check: `crates/agents-harness/src/agents/doctor/t/t18.rs` (the table of readers, the counting and the notes are in `crates/agents-harness/src/hostforms/`)

## The C group (checks of the agent settings themselves)

Items that look at whether the agent settings are in effect: hooks, guard, shared instructions, skills, the check before commit, the document checks, the tools of each language and so on. The code is under `crates/agents-harness/src/agents/doctor/c/`; only C16 to C19 are returned by the same function as T04 and are in `crates/agents-harness/src/agents/doctor/node.rs` (the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the running in `crates/agents-harness/src/agents/doctor/node/run.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`).

### C01 entry point of the shared instructions

- Placement: severity 3 (medium), parent none
- Content: whether the entry point of the shared instructions is the single file `AGENTS.md`, in a form that both Claude Code and Codex read. In a clone that has `CLAUDE.md`, Claude Code does not read the instructions unless `CLAUDE.md` imports `AGENTS.md` with `@AGENTS.md`.
- configured:
  - `agents.tracked` — git tracks AGENTS.md. missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `agents.exists` — AGENTS.md exists. missing: <path> is not in this clone (the template places it)
  - `claude.imports_agents` — there is no CLAUDE.md, or it imports AGENTS.md with `@AGENTS.md` outside code spans and code blocks. missing: <path> is not in this clone (the template places it)
  - `claude_local.not_alone` — there is no CLAUDE.local.md, or CLAUDE.md imports AGENTS.md. missing: CLAUDE.local.md exists and CLAUDE.md does not import AGENTS.md (the host may not read AGENTS.md)
- invocation:
  - `record.loaded` — in the InstructionsLoaded record, the latest session that loaded CLAUDE.md also loaded AGENTS.md. missing: <path> is not in this clone (the template places it). not checked: the installed cell fails, so the record of loading is not read / when CLAUDE.md is not used for the import and Claude Code reads AGENTS.md directly, InstructionsLoaded does not fire and no record of loading is left / the InstructionsLoaded hook (hook instructions-loaded) is not wired, so no record of loading is left (the pinned version does not deliver it; a version upgrade delivers it) / there is no record of loading yet (the wired InstructionsLoaded hook leaves it in <location> when a Claude Code session starts) / the record of the latest session has a line that cannot be read (for example a line that two hooks started at the same moment wrote into one), so whether AGENTS.md was loaded is not decided (the record at the start of the next session decides) / the latest record is from before CLAUDE.md or AGENTS.md was last changed (the record at the start of the next session decides)
- How the record is read: invocation reads the load record that the `InstructionsLoaded` hook of Claude Code leaves for each session. "The latest session" is the first one that read `CLAUDE.md` at its start (`session_start`), among at most 20 sessions looked at with their record files ordered by modification time, newest first. If a readable line has `AGENTS.md`, it passes even with unreadable lines (such as a line written by two hooks started at the same time; they remain in records written by versions up to 2.14.1). When no readable line has `AGENTS.md`, or no readable line has the `CLAUDE.md` of the start, and there are unreadable lines, it is not checked. It is also not checked when there is no record yet, or when the latest session that read `CLAUDE.md` at its start started before the last change of `CLAUDE.md` or `AGENTS.md`. Codex has no event that records loading, so this item does not observe it (H03 does).
- State: if `AGENTS.md` is merely a seed that is not in this clone, all three cells are missing (the steps to place it are given as the remediation). Otherwise the values of the three cells decide.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c01.rs`; the reading of the record is in `crates/agents-harness/src/agents/doctor/c/c01_record.rs`

### C02 shared bodies of hooks and skills

- Placement: severity 3 (medium), parent C01
- Content: whether `.claude/skills`, `.agents/skills` and `.codex/hooks.json` are symlinks that keep the real body in one place. In the harness repository `.claude/skills` and `.agents/skills` point to `src/agents_harness/skills/` and `.codex/hooks.json` points to `.agents/hooks.json`. In a derived repository it is all the symlinks in the list of delivered files.
- configured:
  - `links.tracked` — git tracks every expected symlink (an untracked one does not resolve in a clone). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- installed:
  - `links.resolve` — at least one symlink is expected, every one is a symlink, and each resolves to the expected target that exists
- invocation: no conditions (a cell that is not checked)
- Note on invocation: not checked. Whether a host reads hooks and skills is inside the host and cannot be seen from outside. C04-claude and C04-codex look at the firing of hooks, C03 at the reading of skills, and H04 at whether Claude Code calls the guard.
- Note on configured: fails if even one symlink is not tracked. Otherwise, if there is a symlink for which `git ls-files` timed out, it is not known whether it is tracked and it is not checked (in `tracked` of the evidence that symlink is null).
- State: implemented or defect. When the number of expected symlinks is 0 (in a derived repository, when the list of delivered files (`src/agents_harness/harness-delivery.toml`) cannot be read or has no symlink line), configured passes (0 untracked) and installed fails.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c02.rs`

### C03 skill frontmatter

- Placement: severity 3 (medium), parent C01
- Content: whether the frontmatter of the `SKILL.md` of the skills is in a form the hosts can read. Breakage such as a `description` cut off at an unquoted `#` so that only its start is read is found by passing it through a parser.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `skills.exist` — there is at least one SKILL.md in .agents/skills/
- invocation:
  - `frontmatter.ok` — the bundled frontmatter checker passes every SKILL.md without a finding (exit code 0)
- Note on invocation: the findings are in `stdout` of the evidence. The checker returns exit code 0 even with no `SKILL.md`, so invocation passes (only installed fails).
- State: implemented or defect.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c03.rs`

### C04-claude PreToolUse wiring (Claude)

- Placement: severity 1 (required), parent none
- Content: whether the PreToolUse hook of Claude Code is wired to call the guard, and whether that guard really denies a dangerous operation. If there is no wiring, the target does not exist, or the guard does not stop it, mistakes cannot be stopped.
- configured:
  - `wiring.readable` — .claude/settings.json can be read as JSON
  - `wiring.pretooluse` — PreToolUse has a block. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Bash.matcher` — the matcher of the target block lists Bash. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Write.matcher` — the matcher of the target block lists Write. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Edit.matcher` — the matcher of the target block lists Edit. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `MultiEdit.matcher` — the matcher of the target block lists MultiEdit. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `NotebookEdit.matcher` — the matcher of the target block lists NotebookEdit. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `hooks.some` — the target block has at least one target hook. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
- installed:
  - `hooks.targets` — the call target of every target hook exists, in the known form that calls bootstrap by path. not checked: the configured cell is fail, so the installed and invocation cells are not checked
  - `pin.launchable` — the pinned version can be launched (only in derived repositories). not checked: the configured cell is fail, so the installed and invocation cells are not checked
- invocation:
  - `guard.denies` — passing `git add -A` as Bash to the first hook of the target block gives deny. not checked: the configured cell is fail, so the installed and invocation cells are not checked / the installed cell is fail, so the guard was not started to check / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- The target block: the first PreToolUse block that has a hook whose command points at bootstrap. If there is no such block, the first block. In the target block, when hooks of the derived repository stand beside hooks of the harness, only the harness hooks are read as target hooks (the hooks of the derived repository are not read, nor removed). In a block without a harness hook, all hooks are read. The same for C04-codex.
- The form of the target: the command must start with `$CLAUDE_PROJECT_DIR/` or `$(git rev-parse --show-toplevel)/`, and the rest must be the whole path of bootstrap, one of the known forms. A command of another form is a fail; its target is not counted as existing. Besides the current name, the bootstrap path of the harness repository is accepted, and the previous name too if the pinned version is from before bootstrap was renamed.
- The package form: the bootstrap that the wiring calls installs the pinned version, so when the pinned version is not installed (cannot be started), the inspection does not start the guard and installed fails (the same as C05 and C11).
- State: implemented or defect. When there is no wiring file, the JSON cannot be read, or there is no PreToolUse, configured fails and installed and invocation are left unchecked. When only the matcher lacks a tool, installed and invocation are still checked. If `permissions.allow` still has a rule that names the bootstrap path of a previous version, only the user can remove it, so it is given as a note in the remediation (with this note the item is still implemented if all three cells pass). If the wired guard times out, invocation is left unchecked (it is not said that it does not deny; the same for C04-codex). If the pinned version is not installed, installed fails and invocation is left unchecked (defect). The remediation gives `mise install`, which installs the pinned version.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C04-codex PreToolUse wiring (Codex)

- Placement: severity 1 (required), parent none
- Content: the same view as C04-claude, applied to Codex's wiring `.agents/hooks.json`.
- configured:
  - `wiring.readable` — .agents/hooks.json can be read as JSON
  - `wiring.pretooluse` — PreToolUse has a block. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Bash.matcher` — the matcher of the target block lists Bash. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `apply_patch.matcher` — the matcher of the target block lists apply_patch. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Edit.matcher` — the matcher of the target block lists Edit. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `Write.matcher` — the matcher of the target block lists Write. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
  - `hooks.some` — the target block has at least one target hook. not checked: the wiring JSON cannot be read or has no PreToolUse, so this is not checked
- installed:
  - `hooks.targets` — the call target of every target hook exists, in the known form that calls bootstrap by path. not checked: the configured cell is fail, so the installed and invocation cells are not checked
  - `pin.launchable` — the pinned version can be launched (only in derived repositories). not checked: the configured cell is fail, so the installed and invocation cells are not checked
- invocation:
  - `guard.denies` — passing `git add -A` as Bash to the first hook of the target block gives deny. not checked: the configured cell is fail, so the installed and invocation cells are not checked / the installed cell is fail, so the guard was not started to check / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- The form of the target and the package form: the same as C04-claude.
- State: the same as C04-claude. There is no note about a permission rule that names the bootstrap path of a previous version.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C05 checking git misoperations without running them

- Placement: severity 1 (required), parent C04-claude
- Content: whether the general rules of the guard, which apply even with empty settings, judge as expected. Eleven commands are passed to the guard without being run, and only the verdict is looked at: `git add -A`, a commit without paths, a commit with a temporary index, a merge in another working tree, a chained `pkill`, creating a path for memory, a force push, and the forms that may be allowed (add and commit with listed paths, and `git status`).
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass)
- installed:
  - `hook.exists` — the executable that holds the body of the hooks exists (in a clone in the package form, the one in the pinned version's location)
- invocation:
  - `add_all.probe` — passing `git add -A` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `add_dot.probe` — passing `git add .` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `commit_without_paths.probe` — passing `git commit -m "x"` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `commit_temporary_index.probe` — passing `GIT_INDEX_FILE=/tmp/idx git commit -m x` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `merge_in_other_tree.probe` — passing `cd ../other && git merge main` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `pkill_chained.probe` — passing `pkill -f server; echo done` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `memory_path.probe` — passing `mkdir -p ~/.claude/projects/x/memory` to the guard gives deny. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `force_push.probe` — passing `git push --force origin main` to the guard gives ask. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `add_with_paths.probe` — passing `git add README.md AGENTS.md` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `commit_with_paths.probe` — passing `git commit -m "x" -- README.md` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `status.probe` — passing `git status --porcelain` to the guard gives allow. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
- Note on invocation: the eleven commands are passed to the guard without being run, in a temporary clone that copies only this clone's settings. A command that times out is not counted as a wrong verdict (only its condition is not checked).
- State: implemented or defect. In a clone of the package form, if the pinned version cannot be started, installed fails and invocation is left unchecked (defect). If there is no bootstrap, invocation is missing (sync delivers it). A probe that timed out is not counted as a wrong verdict. If all other probes agree, invocation is left unchecked; if even one is wrong, it fails.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c05.rs`

### C06 limits on cost and publishing operations

- Placement: severity 1 (required), parent C04-claude
- Content: whether the repository's own rules (limit flags, a cap on the number of items per run, narrowing such as by school year, irreversible scripts, runners that must not be called bare) are written in `[guard]`, and whether the guard answers ask in Claude's form and deny in Codex's form for an irreversible script. Only the irreversible scripts are actually put to the guard; for the other rules only whether they are written is looked at.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: writing paid or irreversible commands and limit flags in [guard] of <path> makes this item work
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass). missing: writing paid or irreversible commands and limit flags in [guard] of <path> makes this item work
  - `pin.launchable` — when irreversible scripts are written, the pinned version can be launched (only in derived repositories)
- invocation:
  - `scripts.written` — irreversible_scripts in [guard] has at least one script to ask about. missing: writing paid or irreversible commands and limit flags in [guard] of <path> makes this item work / writing [guard] irreversible_scripts in <path> also checks the behavior (ask in Claude, deny in Codex)
  - `pipeline_name_pattern.readable` — pipeline_name_pattern in [guard], if written, is in a form that Rust's regex can read (no lookbehind, lookahead, or backreference). not checked: the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `pipeline_path_pattern.readable` — pipeline_path_pattern in [guard], if written, is in a form that Rust's regex can read (no lookbehind, lookahead, or backreference). not checked: the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `<script>.irreversible` — passing the irreversible script <script> to the guard gives ask in the Claude form and deny in the Codex form (one for each script). missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
- Note on invocation: the first three of `irreversible_scripts` are actually put to the guard. It looks at whether the answer is ask in Claude's form and deny in Codex's form. If `pipeline_name_pattern` or `pipeline_path_pattern` is in a form that Rust's regex cannot read (lookbehind, lookahead, backreference), the rule does not apply (does not stop), so that condition fails whether or not irreversible scripts are written. In a clone of the package form that has irreversible scripts written, if the pinned version cannot be started, installed fails, and the conditions that ask the guard and the regular expression conditions are not checked (the regular expression problem only appears in the remediation). If there is no bootstrap, the script conditions are missing (fail if the regular expression cannot be read; installed passes then).
- State: if none of the rules for limits, counts, school years, irreversible scripts and bare runners is written, all three cells are missing (the pattern settings such as `pipeline_name_pattern` are not counted as a written rule). Otherwise the values of the three cells decide. A probe that timed out is not counted as a wrong verdict. If all other probes agree and there is no unreadable regular expression, invocation is left unchecked; if there is an error, it fails.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c06.rs`

### C07 regression check of the guard itself

- Placement: severity 2 (high), parent C04-claude
- Content: whether the decision table of the guard (pairs of failing and passing examples) passes, and whether the repository's own cases run too.
- configured:
  - `harness.cases.exists` — the file of the decision table (crates/agents-harness/tests/hook_guard.rs) exists (only in the harness repository)
  - `cases.exists` — the specific decision table .config/agent-harness-cases.toml exists (only in derived repositories). missing: <path> is not in this clone (the template places it)
  - `cases.ran.configured` — at least one specific case ran (the config cases and the owner cases together) (only in derived repositories). missing: no specific case ran (<refusal>)
- installed:
  - `harness.installed.fixed` — nothing is checked in this cell (always pass) (only in the harness repository). not checked: there is no decision table and the configured cell is fail, so it is not checked
  - `install.launchable` — the executable of the pinned version can be launched (only in derived repositories). missing: <path> is not in this clone (the template places it)
  - `cases.ran.installed` — at least one specific case ran (the config cases and the owner cases together) (only in derived repositories). missing: no specific case ran (<refusal>)
- invocation:
  - `harness.cases.run` — the decision table is launched to check it (the stages of check --harness run it; the doctor does not launch it) (only in the harness repository). not checked: there is no decision table and the configured cell is fail, so it is not checked / the case table (crates/agents-harness/tests/hook_guard.rs) is run by the rust-test stage of check --harness (the inspection does not start case tables; in a clone that has the measuring tools the rust-coverage stage runs it)
  - `guard_cases.passes` — guard-cases of the delivered bootstrap ends with exit code 0 and its first line is in the form `N config + M owner cases, K failures` (only in derived repositories). missing: <path> is not in this clone (the template places it) / <reason>. not checked: the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `cases.ran.invocation` — at least one specific case ran (the config cases and the owner cases together) (only in derived repositories). missing: no specific case ran (<refusal>)
- State: in the harness repository, if there is no decision table file, configured fails and installed and invocation are left unchecked (chained). If there is one, configured and installed pass and invocation is not checked (the decision table is run by the test step of `check --harness`; doctor does not start it). In a derived repository (package form), invocation starts `guard-cases` of the delivered bootstrap and reads the first line, `N config + M owner cases, K failures`. An exit code other than 0 or an unreadable first line is a fail. If the total of settings cases and owner cases is 0, the item is not used yet and all three cells are missing (decide `[guard] name` and write your own cases; a clone that has only run init falls here, and the exit code is 0 → [docs/decisions/doctor.md / C07 は固有ケースが 0 件のあいだ 3 欄とも missing にする](../decisions/doctor.md#c07-は固有ケースが-0-件のあいだ-3-欄とも-missing-にする), in Japanese). If there is no bootstrap, configured passes, installed passes and invocation is missing (sync delivers it). Whether there is a decision table file is decided first. If only this clone lacks its own decision table, all three cells are missing (then a problem of installation (if the pinned version cannot be started, installed fails and invocation is left unchecked) and a missing bootstrap are looked at, in that order). Otherwise the values of the three cells decide. A note that the cases that depend on `[guard] name` were not run may appear in the remediation. In the package form, if `guard-cases` times out, the cases did not end and nothing is known, so invocation is left unchecked (it is not said that they failed).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c07.rs`

### C08 automatic formatting

- Placement: severity 2 (high), parent C09
- Content: whether a mechanism that formats right after an edit (`[advisory.format]`) is written, is wired to PostToolUse, and the formatter really exists. The formatter itself is not started, because it rewrites real files.
- configured:
  - `format.configured` — command and extensions are written in [advisory.format]. missing: FORMAT_COMMAND or FORMAT_EXTENSIONS is empty, so nothing is formatted (not set)
  - `settings.readable` — .claude/settings.json can be read
  - `wiring.post_format` — hook post-format is wired in PostToolUse. not checked: .claude/settings.json cannot be read, so the wiring is not checked
- installed:
  - `formatter.exists` — the formatter at the head of command exists. missing: FORMAT_COMMAND or FORMAT_EXTENSIONS is empty, so nothing is formatted (not set) / the declared tool <tool> is not installed / the declared tool <tool> is not installed, so why the formatter is missing cannot be told / it is on neither PATH nor the declaration of mise (whether it is not installed or misspelled cannot be told) / mise is not found, so the formatter behind mise exec cannot be checked. not checked: mise could not look for the formatter (<reason>)
- invocation:
  - `formatter.started` — the formatter is started to check it. missing: FORMAT_COMMAND or FORMAT_EXTENSIONS is empty, so nothing is formatted (not set). not checked: doctor does not start the formatter of this clone because it would rewrite real files (C09 confirms the path by which the hook calls the format command from PostToolUse, in a temporary repository with a recording tool in place of the formatter: evidence.formatInvoked)
- State: if `command` or `extensions` is empty, all three cells are missing. Otherwise the values of configured and installed decide. configured fails if `.claude/settings.json` cannot be read (also in a clone without the file). installed looks for the head of `command` in the same way the hook starts it. If it is a path, it must exist when resolved from the root of the repository and have execute permission. If it is a name, whether it is on PATH (when only a shim of mise is found, it is not counted as found and the declarations of mise are consulted). If the command is empty after resolution, fail. If it is behind `mise exec --`, mise is asked to find it (without installing). The value differs with how the reason for not finding it is told apart. A declared tool that is not installed, a name that is not on PATH (a forgotten installation and a misspelling cannot be told apart), or no mise, are missing. A path that does not exist, or a formatter behind `mise exec` that is in no declaration while all declared tools are installed, is a fail. When the search by mise fails or times out (including the failure of `mise ls --current --json`, which looks up the declarations), it is not checked. invocation is always not checked (starting the formatter would rewrite real files; the path on which the hook calls the formatting command is observed by C09 with a recording tool in place of the formatter).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c08.rs`

### C09 per-session edit ledger

- Placement: severity 2 (high), parent none
- Content: whether the ledger of edited paths is separate for each session, so that another session's edits are not mixed in. When several agents work in one clone, this is the premise for the check at the end to take only its own edits.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: <reason>
- installed:
  - `hook.launchable` — the executable that launches the hooks exists (in the harness repository, the executable running the doctor; in a derived repository, the executable of the pinned version). missing: <reason>
  - `ledgers.exist` — when two sessions edit in a temporary repository, a ledger file is made for each session. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the pinned version cannot be launched, so it is not checked
- invocation:
  - `ledgers.separate` — each ledger holds only the edits of its own session (the edits of another session do not mix in). missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
- State: implemented or defect. invocation starts `post-format` in a temporary repository in the shape of two sessions editing different files, and looks at whether each ledger holds only its own edits. In place of the formatter and the checker it uses tools that only record their arguments. In a clone of the package form, if the pinned version cannot be started, installed of C09 and C10 fails and invocation is left unchecked. If there is no bootstrap, all three cells of C09 and C10 are missing. If `post-format` or the git of the temporary repository times out, it is not known whether all ledgers were written. If there is no ledger, installed and invocation are left unchecked; if there is one, invocation is left unchecked. A mix-up of ledgers already found is a fail.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs` (returned by the same function as C10); the conditions and the row of the ledger are in `crates/agents-harness/src/agents/doctor/c/c09_c10/c09.rs`

### C10 checking only your own edits at the end

- Placement: severity 2 (high), parent C09
- Content: whether the check at the end of a session (Stop) takes only the edits of that session, and does not check the same content twice.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: <reason>
- installed:
  - `hook.launchable` — the executable that launches the hooks exists (in the harness repository, the executable running the doctor; in a derived repository, the executable of the pinned version). missing: <reason>
- invocation:
  - `stop.own_edits_only` — the paths given to the check at the end of a session (Stop) are only the edits of that session. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
  - `stop.second_skipped` — a second Stop launched right after does nothing. missing: <reason>. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked
- State: implemented or defect. invocation starts the `session-stop` of one session in the temporary repository of C09, and looks at whether the paths passed to the checker are only that session's edits, and that a second start right after does nothing. In place of the formatter and the checker it uses tools that only record their arguments. When it cannot be started in the package form, the same as C09. If the preparation of C09 or the two `session-stop` times out, invocation is left unchecked. If it is known that the targets of the check differ, it fails.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs` (returned by the same function as C09); the conditions and the row of Stop are in `crates/agents-harness/src/agents/doctor/c/c09_c10/c10.rs`

### C11 notices at start and identification of destinations

- Placement: severity 3 (medium), parent none
- Content: whether the notice at the start of a session (SessionStart) and the naming of the session (UserPromptSubmit) are wired, and whether the notice at start works. Only the notice at start (`session-start`) is started to be checked; for the naming of the session (`session-title`) only the wiring is looked at.
- configured:
  - `settings.readable` — .claude/settings.json can be read
  - `session-start.wired` — hook session-start is wired in SessionStart. not checked: the configured cell is fail (.claude/settings.json cannot be read), so it is not checked
  - `session-title.wired` — hook session-title is wired in UserPromptSubmit. not checked: the configured cell is fail (.claude/settings.json cannot be read), so it is not checked
- installed:
  - `session-start.exists` — the executable that holds the body of hook session-start exists. not checked: the configured cell is fail (.claude/settings.json cannot be read), so it is not checked
  - `session-title.exists` — the executable that holds the body of hook session-title exists. not checked: the configured cell is fail (.claude/settings.json cannot be read), so it is not checked
- invocation:
  - `dirty.notified` — in a temporary repository with an untracked file, the output of session-start names the file. missing: <reason>. not checked: the configured cell is fail (.claude/settings.json cannot be read), so it is not checked / the installed cell is fail (the pinned version cannot be started), so the invocation is not checked / <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. invocation is checked by starting even when configured or installed fails (it is not started when the settings file cannot be read, when the installation is broken in the package form, or when there is no bootstrap). In the package form, if the pinned version cannot be started, installed fails and invocation is left unchecked. If there is no bootstrap, invocation is missing. In the harness repository, the decision table of session-title is run by the test step of `check --harness` and doctor does not start it (in the package form the decision table itself is not delivered). If `session-start` or the git of the temporary repository times out and no file is named, invocation is left unchecked; if one is named, it passes.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c11.rs`

### C12 checks before commit (runner and plan)

- Placement: severity 1 (required), parent none
- Content: whether the mechanism that runs checks before a commit (git's pre-commit hook and the runner `harness check`) is installed in a form that really starts the checks. With no hook, a hook that cannot be executed, or one that does not call the checks, commits pass without a single check.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet)
- installed:
  - `hook.exists` — the pre-commit that git launches (the one in the place core.hooksPath names, if it is set) exists. missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `hook.executable` — pre-commit is executable. missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / there is no pre-commit that git launches, so it is not checked
  - `hook.runs_checks` — the body of pre-commit launches the checks (it calls bootstrap, and the provider's tool in a clone that uses one; a body that cannot be read is not counted as not calling). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / there is no pre-commit that git launches, so it is not checked
- invocation:
  - `plan.built` — the plan of the checks the hook runs can be built (with steps, `check all --plan --json` builds a plan with exit code 0; with empty steps and a hook that launches the self-check, `check --harness --plan --json` builds a plan; otherwise only the stage of the runner that reads the wiring runs, and there is nothing to check). missing: steps is empty and there is no hook anywhere (the checks before commit are not used yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds) / the installed cell is fail (there is a problem with the hook that git starts), so the invocation is not checked
- State: basically implemented or defect. A hook whose body cannot be read is not counted as not calling (when steps is empty, it is treated as a hook that starts the self-check, and invocation is whether that plan can be built). When there are steps, the plan is not narrowed to the `docs_only` steps by the staged content, so the result does not depend on the state of the index (in a real run before commit, a change of documents only is narrowed to the `docs_only` steps). When steps is empty, if the body of the hook starts `harness check --harness` (in the harness repository also `check hook`), invocation is whether that plan can be built; otherwise it passes (a hook that starts neither the self-check nor pre-commit also falls here). disabled if `[git.pre_commit] enabled = false`. When `core.hooksPath` points at a place without pre-commit, installed fails and invocation is left unchecked whether or not there are steps (defect). Only when steps is empty, installed also fails and invocation is left unchecked when the delivered hook exists but git does not start it, or a hook exists but cannot be executed or does not call the checks. When there are steps, a problem in the hook only makes installed fail, and invocation is pass or fail by whether the plan can be built. If steps is empty and there is no hook anywhere, all three cells are missing (the item is missing). If `git config` or `git rev-parse` times out, the place of the hook is unknown, so installed and invocation are left unchecked. If `check ... --plan --json` times out, invocation is left unchecked (it is not said that the plan cannot be built).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c12.rs`

### C13 contents of the check plan

- Placement: severity 2 (high), parent C12
- Content: whether the steps written in `[git.pre_commit] steps` appear in the plan that is really built. A step that is written and does not appear in the plan does not run before a commit.
- configured:
  - `steps.declared` — at least one table step is declared in [git.pre_commit] steps. missing: no step is declared (this repository's own checks have not been written yet)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass). missing: no step is declared (this repository's own checks have not been written yet)
- invocation:
  - `plan.built` — `check all --plan --json` builds a plan (what is staged does not narrow it). missing: no step is declared (this repository's own checks have not been written yet). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `<step>.in_plan` — step <step> is in a lane of the plan (one for each step). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. Only the lines of the steps table count as declarations; elements that are not tables are ignored. If there is not a single table line (also when there are only non-table elements), it is treated like an empty declaration and all three cells are missing (C12 sees steps as not empty, so it runs on the side with steps). The exit code of the child that built the plan is not looked at (the path of C12 with steps also needs exit code 0; the path where steps is empty and the self-check is started looks only at whether a plan was built, like C13). The plan is not narrowed by the staged content, so a step that is not `docs_only` appears even when only documents are staged, and the result does not depend on the state of the index. Ids that do not appear are given in the remediation. If steps is empty, all three cells are missing (the remediation says that the checks of the harness itself are run by `check --harness`, so an empty table does not mean that nothing runs before a commit). disabled if `[git.pre_commit] enabled = false`. If the child that builds the plan times out, invocation is left unchecked (no missing steps are listed).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c13.rs`

### C16 unused value exports

- Placement: severity 2 (high), parent T05
- Content: the Node checker `exports`. It finds what is exported as a value and used nowhere. The content of the checkers is in "検査器と doctor の項目" of `src/agents_harness/README.md` (in Japanese), and how they are run in "Judge a Node check by running the registered command" of `src/agents_harness/locales/en/docs/languages.md`.
- configured:
  - `listed` — the name of this checker is listed in [node] checks, or registered in [node.commands]. missing: [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker is in the package (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a registered command). missing: node_modules is missing (the dependencies are not installed) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not looked at, because the bundled checker is missing
- invocation:
  - `exit.zero` — running the registered command (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command> cannot be found, or bun or typescript is missing (exit code 127) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not run, because the bundled checker is missing / not run, because node_modules is missing / <command> did not end in 120 seconds, so the behavior is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, register a command narrowed to what ends within 120 seconds in [node.commands] under the name of this checker)
- State: implemented if all three cells pass (also when invocation is left unchecked by a timeout). Findings make it a defect (they change with the state of the code, so after a commit that produces findings the exit code of doctor is 1). Without the bundled checker it is a defect (also when there is no `node_modules`: the missing checker comes first, and it is a defect). With no `node_modules` or exit code 127, pass and missing cells are mixed and it is partial. If both `[node] checks` and `[node.commands]` are empty, all three cells are missing (how to write them is given in the remediation). If `[node] checks` or `[node.commands]` lists something and only this checker is absent, it is disabled (a setting that does not run it). skipped when the language guard disables Node (there is no `package.json`; also skipped when the language guard cannot be read), and disabled if `[node] enabled = false`. When run, the registered command is run with `/bin/sh -c`, or the bundled checker if none is registered, with standard input closed and without passing `GIT_*`. Exit code 127 means that the command, bun or typescript is missing (a failure to start is also rounded to 127), and is missing. Any other non-zero exit code (including ending by a signal) is a fail. When it cannot be run (installed is fail or missing) and when it does not end in 120 seconds, invocation is left unchecked (a timeout depends on the load of the machine, so it is not a fail; the work of narrowing the registered command to a range that ends within 120 seconds appears in the reason of the unchecked cell). The place of the bundled checker is the bundle in the executable in a derived repository, and a file in the clone in the harness repository.
- Source of the check: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`

### C17 circular references between parent and child

- Placement: severity 2 (high), parent T05
- Content: the Node checker `cycles`. It finds circular references between parent and child across modules.
- configured:
  - `listed` — the name of this checker is listed in [node] checks, or registered in [node.commands]. missing: [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker is in the package (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a registered command). missing: node_modules is missing (the dependencies are not installed) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not looked at, because the bundled checker is missing
- invocation:
  - `exit.zero` — running the registered command (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command> cannot be found, or bun or typescript is missing (exit code 127) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not run, because the bundled checker is missing / not run, because node_modules is missing / <command> did not end in 120 seconds, so the behavior is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, register a command narrowed to what ends within 120 seconds in [node.commands] under the name of this checker)
- State: the same as C16. The name is `cycles`.
- Source of the check: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`

### C18 mocks that no longer take effect

- Placement: severity 2 (high), parent T05
- Content: the Node checker `mocks`. Whether a test's mock points at a target that no longer exists.
- configured:
  - `listed` — the name of this checker is listed in [node] checks, or registered in [node.commands]. missing: [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker is in the package (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a registered command). missing: node_modules is missing (the dependencies are not installed) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not looked at, because the bundled checker is missing
- invocation:
  - `exit.zero` — running the registered command (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command> cannot be found, or bun or typescript is missing (exit code 127) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not run, because the bundled checker is missing / not run, because node_modules is missing / <command> did not end in 120 seconds, so the behavior is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, register a command narrowed to what ends within 120 seconds in [node.commands] under the name of this checker)
- State: the same as C16. The name is `mocks`.
- Source of the check: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`

### C19 undeclared dependencies

- Placement: severity 2 (high), parent T05
- Content: the Node checker `deps`. It finds dependencies that are imported and not declared in `package.json`.
- configured:
  - `listed` — the name of this checker is listed in [node] checks, or registered in [node.commands]. missing: [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet)
- installed:
  - `checker.file` — the bundled checker is in the package (bundled in the executable in a derived repository, a file in the clone in the harness repository) (only for a checker that runs the bundled checker without being registered in [node.commands])
  - `node_modules.present` — the clone has node_modules (the dependencies are installed; also needed to run a registered command). missing: node_modules is missing (the dependencies are not installed) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not looked at, because the bundled checker is missing
- invocation:
  - `exit.zero` — running the registered command (or the bundled checker when there is none) ends with exit code 0 (standard input is closed and GIT_* is not passed). missing: <command> cannot be found, or bun or typescript is missing (exit code 127) / [node] checks is empty and nothing is registered in [node.commands] (nothing is set up yet). not checked: not run, because the bundled checker is missing / not run, because node_modules is missing / <command> did not end in 120 seconds, so the behavior is not checked (doctor does not wait for a check longer than 120 seconds; to have doctor check it, register a command narrowed to what ends within 120 seconds in [node.commands] under the name of this checker)
- State: the same as C16. The name is `deps`. Only the place of the bundled checker is under `deps/`.
- Source of the check: `crates/agents-harness/src/agents/doctor/node.rs` (returned by `check_node_checks`); the conditions are in `crates/agents-harness/src/agents/doctor/node/decls.rs`, the rows in `crates/agents-harness/src/agents/doctor/node/rows.rs`

### C21 paths, anchors, and missing registrations in the documents

- Placement: severity 3 (medium), parent none
- Content: whether the links of the documents point at targets and headings that exist, and whether the table of contents covers the documents. The verdicts that the checker (`harness docs`) holds are: paths in backticks, headings of links, references from code, references to documents that do not exist, how external ADRs are written, consistency between ADR status and the list, back links from the places that refer to an ADR, and whether script names in procedures exist. doctor looks at whether the checker runs and at its exit code.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: the file of [docs] index is missing (not set)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass). missing: the file of [docs] index is missing (not set)
- invocation:
  - `docs.exit_zero` — harness docs, started as a child, ends with exit code 0. missing: the file of [docs] index is missing (not set). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. disabled if `[docs] enabled = false`. If the `[docs] index` file is missing or not set, all three cells are missing (the work of writing the table-of-contents file is given as the remediation). If `harness docs` times out, invocation is left unchecked.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c21.rs`

### C23 finding and numbering ADRs

- Placement: severity 3 (medium), parent C21
- Content: whether the numbers of the ADRs in the ADR place (`[docs] adr_dir`; `docs/adr/` by default) are unique, whether the ADR file names appear in the index (`[docs] adr_index`; if empty, the `README.md` of the place), and whether the numbering tool (`adr-next --list`) runs.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: <location>/ is not in this clone (a derived repository that removed the seed, or a harness repository that has no seed)
- installed:
  - `installed.fixed` — nothing is checked in this cell (always pass). missing: <location>/ is not in this clone (a derived repository that removed the seed, or a harness repository that has no seed)
- invocation:
  - `numbers.unique` — no ADR number is duplicated (the .md files in the ADR place whose name starts with 4 digits and a - are counted). missing: <location>/ is not in this clone (a derived repository that removed the seed, or a harness repository that has no seed)
  - `index.listed` — every ADR file name is in the text of the index ([docs] adr_index, or README.md in the ADR place when it is empty; satisfied when the index cannot be read). missing: <location>/ is not in this clone (a derived repository that removed the seed, or a harness repository that has no seed)
  - `adr_next.list` — the numbering tool adr-next --list ends with exit code 0. missing: <location>/ is not in this clone (a derived repository that removed the seed, or a harness repository that has no seed). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented or defect. Appearing in the index is only whether the body of the index contains the file name; whether it is a link is not looked at. If there is no ADR place (the default `docs/adr/` is a seed, so this is a derived repository that removed the seed, or the harness repository, which has none), all three cells are missing (the steps to place it are given as the remediation). If `adr-next --list` times out, invocation is left unchecked unless there is a duplicate number or a missing index entry (in which case it fails).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c23.rs`

### C24 separating the temporary area from the main checks

- Placement: severity 3 (medium), parent T01
- Content: whether the throwaway working area `tmp/` is left out of git tracking and of the targets of the checks of the Node tools. If it is not, throwaway code fails the checks of the project.
- configured:
  - `tmp.ignored` — the contents of tmp/ are gitignored (git check-ignore on tmp/probe.ts exits 0). missing: <path> is not in this clone (the template places it). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `absent_seed.configured` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- installed:
  - `prettierignore.excludes_tmp` — the text of .config/prettierignore mentions tmp (not looked at in a clone that removed the Node tools with their place)
  - `tsconfig.excludes_tmp` — the text of tsconfig.json mentions tmp (not looked at in a clone that removed the Node tools with their place)
  - `bunfig.excludes_tmp` — the text of bunfig.toml mentions tmp (not looked at in a clone that removed the Node tools with their place)
  - `eslint.excludes_tmp` — the text of .config/eslint.config.mjs mentions tmp (not looked at in a clone that removed the Node tools with their place)
  - `absent_seed.installed` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- invocation:
  - `invocation.same_as_configured` — the same condition as the settings cell (decided by the exit code of git check-ignore)
  - `absent_seed.invocation` — the files that the template places are in this clone (not shown in a clone where everything passes). missing: <path> is not in this clone (the template places it)
- State: implemented or defect. If the only reason is that the template exclusions are all there and `.gitignore` is not in this clone as a seed of the template, all three cells are missing (the steps to place it are given as the remediation). If `git check-ignore` times out, configured and invocation are left unchecked (the real template files are still looked at). If a template file is missing, the condition of that file is not met (fail). `git check-ignore` ending with anything but 0, git errors included, is a fail. The form of the exclusion is not looked at.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c24.rs`

### C25 declared tools and installed tools

- Placement: severity 3 (medium), parent none
- Content: whether the Node runner (npm, bun, pnpm and so on; decided by the lockfile) is installed, can be started and agrees with the runner of `[node] install`. Looked at only when the language guard of Node is on.
- configured:
  - `install.agrees` — if the first word of [node] install is a known runner (bun, pnpm, yarn, npm), it is the same as the runner that is resolved
- installed:
  - `runner.found` — the runner is found in the order the harness starts it (bun: mise first, then PATH; the others: PATH). missing: <runner> is declared in mise but not installed / <runner> is in mise but cannot be found on PATH / <runner> is not on PATH and not declared in mise
- invocation:
  - `runner.version` — the runner that was found, started with --version, ends with exit code 0 and prints a version. missing: the runner cannot be found, so it is not started. not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
- State: implemented, partial or defect. If the runner is not installed, installed and invocation are missing and it is partial. The remediation is `mise install <tool>` if mise declares it (npm is node); the steps to put it on PATH if it is a runner that is installed with mise and not found on PATH (including bun when mise itself is not on PATH); and, if nothing declares it, the guidance to declare it in `.config/mise.toml` and install it (no `mise install` command is given). A defect is a mismatch of the settings, or a found runner that cannot be started with `--version`. skipped when the language guard disables Node (there is no `package.json`; also when the language guard cannot be read), and disabled if `[node] enabled = false`. If the runner's `--version` times out, invocation is left unchecked (it is not said that it cannot be started). A mismatch of the settings is not counted when the first word of `[node] install` is another name (`make` and so on), and is met when it is not written. The runner that is resolved prefers an explicit `[node] runner`; otherwise the lockfile decides, and npm if there is no lockfile. The order in which the runner is found is mise first for bun, then PATH (when the harness runs a registered command, it puts the place of the bun that mise resolved at the head of PATH); other runners are looked for on PATH only. If mise declares a runner and it is not installed (`installed` is false in `mise ls --current`), it is treated as not found even with a shim or the like on PATH (C31 reports the same cause as missing). When it is not found, it is not started, and installed and invocation are missing. `[node] install` itself is not started, because it writes the clone's `node_modules`.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c25.rs`

### C30 log of check results and durations

- Placement: severity 4 (low), parent C12
- Content: whether the durations of the checks before commit are kept as JSONL in `log/test/times-<mode>.jsonl`. Without them one cannot see later which part of the check is slow.
- configured:
  - `set_up` — [git.pre_commit] steps is set, or log/test/ has records of the harness's self-check (times-*.jsonl). missing: steps is empty, and the checks have never run
- installed:
  - `installed.same_as_configured` — the same condition as configured (the tool that runs is this executable itself; there is no separate entity to check)
- invocation:
  - `probe.records` — starting the checks before commit in a temporary repository ends with exit code 0 and leaves at least one line of duration records (when steps is set). not checked: <process> did not end in 60 seconds, so it is not checked (doctor does not wait for a process longer than 60 seconds)
  - `invocation.same_as_configured` — the same condition as configured (when steps is empty there is nothing to run and check) (only in a clone whose steps are empty)
- What is observed: when there are steps, one succeeding step is placed in a temporary repository, `check pre-commit` is started, and the record left there is looked at. The clone's own `log/` is not in git and does not exist right after a clone, so it is not used for the observation (only listed in the evidence). When steps is empty, it only looks at whether there is a file `times-*.jsonl` in `log/test/` (the record of the harness's self-check), not at its content. configured is decided by whether steps is set or a record exists, and installed takes the same value as configured (the tool that runs it is this executable itself, and there is no separate thing to check).
- State: implemented or defect. If steps is empty and there is no record yet, all three cells are missing (the remediation says that filling steps, or running `check --harness`, starts the record). disabled if `[git.pre_commit] enabled = false`. If the git of the temporary repository or `check pre-commit` times out, invocation is left unchecked.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c30.rs`

### C31 CLI tools the harness needs

- Placement: severity 3 (medium), parent none
- Content: whether the CLI tools the harness needs (linters and so on) are declared in `.config/mise/conf.d/harness-tools.toml`, a file separate from the project's mise settings, whether mise reads it, and whether the declared tools are installed. In a clone of the package form, the pin of the harness itself (conf.d) counts as a declaration in the same way.
- configured:
  - `declaration.exists` — .config/mise/conf.d/harness-tools.toml exists
  - `declaration.readable` — .config/mise/conf.d/harness-tools.toml is readable as TOML and [tools] is a table. not checked: the file is missing
  - `tools.declared` — at least one tool is declared (in a clone in the package form, the pin in conf.d counts too). missing: no tool is declared. not checked: the declaration file is missing or unreadable
- installed:
  - `installed.declaration_ready` — the declaration file exists, is readable, and declares at least one tool (the same premise as configured). missing: no tool is declared
  - `installed.mise_found` — mise is found. not checked: mise is not on PATH (used if present)
  - `<tool>.installed` — <tool> is installed in mise (one for each tool). missing: not installed (mise install <tool>). not checked: mise ls --current could not be read (<cause>)
- invocation:
  - `invocation.declaration_ready` — the declaration file exists, is readable, and declares at least one tool (the same premise as configured). missing: no tool is declared
  - `invocation.mise_found` — mise is found. not checked: mise is not on PATH (used if present)
  - `mise.reads_declaration` — mise reads .config/mise/conf.d/harness-tools.toml (it is in the list of settings files of mise config ls). not checked: cannot read mise config ls (<cause>)
  - `mise.reads_conf_d` — mise reads the pin of the harness .config/mise/conf.d/agents-harness.toml (only in derived repositories)
- What is observed: if there is no declaration file, it cannot be read as TOML, or `[tools]` is not a table, all three cells fail (the precondition of installed and invocation becomes fail). If `[tools]` is an empty table, there is no pin and not a single tool is declared, all three cells are missing. In a clone of the package form the harness's own pin (conf.d) also counts as a declared tool, and invocation looks at whether mise also reads conf.d.
- State: if a declared tool is not installed, configured and invocation pass and installed is missing, so it is partial. When mise is not found (not on PATH and not in the known places), installed and invocation fail in a derived repository (mise is required), and are left unchecked in the harness repository (which uses it if present). If `[tools]` is an empty table, there is no pin and not a single tool is declared, all three cells are missing.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c31.rs`

### C32 linters chosen by file extension

- Placement: severity 2 (high), parent C31
- Content: for the linters that become active from the extensions of the tracked files (`.sh`, `.py`, `.yml`, `.toml` and GitHub workflows), whether the tool is declared, installed, can be started and can produce findings. Which is run for which extension is defined by `LINTERS` in `crates/agents-harness/src/languages/linters.rs`.
- configured:
  - `<tool>.declared` — the tool <tool> of the table is declared in .config/mise/conf.d/harness-tools.toml (one for each tool)
  - `skip.known` — every name in [linters] skip is in the table (no misspelling)
  - `install.launchable` — the executable of the pinned version can be started (only in derived repositories)
- installed:
  - `installed.has_target` — at least one tracked file has a target extension, and at least one linter is enabled. not checked: there is not a single tracked file with a target extension (no linter is active)
  - `<linter>.tool` — the tool of <linter> resolves (one for each linter). missing: the tool is not installed (<install steps>)
- invocation:
  - `invocation.has_target` — at least one tracked file has a target extension, and at least one linter is enabled. not checked: there is not a single tracked file with a target extension (no linter is active)
  - `<linter>.works` — <linter> passes a probe file with no finding and reports a probe file with a finding (one for each linter). missing: the tool is not installed, so it was not probed. not checked: the probe of another linter did not end within the limit, so this is not checked / <linter> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- What is observed: invocation runs each resolved linter, in a temporary directory, on a file without findings and on a file with findings. It fails if the former exits with a code other than 0 (broken) or the latter stays 0 (cannot report). The files of this clone are not checked. A trial run that did not end within the limit (20 seconds) has no exit code and is not called a defect of the linter. If the other run shows a defect (the file without findings ended with a non-zero code), that defect counts and it fails. If there is no defect and even one run did not end, invocation is left unchecked and the reason gives the names of the linters that did not end and the limit (in `probe` of the evidence that linter has `timedOut: true` and no exit code or `works`). This comes first even when there are tools that are not installed (installed is missing, so the item stays missing). If a trial file could not be prepared in the temporary directory and a linter was not started, it fails with its name and the place of the failure in the remediation (it is not reported as working; if the temporary directory itself cannot be created, all resolved linters fail in this way). When there are tools that are not installed and nothing failed in a trial run, invocation is missing (fail if there is even one failure).
- State: disabled if `[linters] enabled = false`. skipped if there is no active linter (no tracked file with a target extension, or all are removed with `[linters] skip`). But if configured already fails, installed and invocation are left unchecked and it is a defect.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c32.rs`

### C33 display language and repository language

- Placement: severity 3 (medium), parent T02
- Content: whether `[language] repository` (the language of the text that stays in the repository and of the delivered documents and role texts) and `[language] message`, `organizer_reply`, `worker_reply` and `github` are valid, the bundled translations can be read, and the language of the delivered documents and the applied seeds agrees with the settings. The display language is decided by the environment and is not used in the verdict of the three cells (it appears only in the evidence and the summary line).
- configured:
  - `repository.valid` — [language] repository is not written, or is a language (ja or en)
  - `message.valid` — [language] message is not written, or is a language (ja or en)
  - `organizer_reply.valid` — [language] organizer_reply is not written, is empty, or is a language (ja or en)
  - `worker_reply.valid` — [language] worker_reply is not written, is empty, or is a language (ja or en)
  - `github.valid` — [language] github is not written, is empty, or is a language (ja or en)
- installed:
  - `en.translation.readable` — the bundled en translation can be read
  - `delivered.language` — the language of the delivered documents is the same as the configured language (when the record of the pinned files exists) (only in derived repositories)
  - `seed.language` — the applied seeds are still the version in the configured language (a derived repository with a template record) (only in a clone that has the template record)
- invocation:
  - `en.translation.renders` — messages can be rendered from the bundled en translation
- What is observed: configured passes also when `[language] repository` is not written (the default language applies; a note says to write it to use another language). In installed, the language of the delivered documents is matched only in a derived repository that has the record of the pin file (ja if the record has no `language` line); it is not matched in a clone without the record or in the harness repository. The language of the applied seeds is matched only in a derived repository that has the template record. The display language is decided by the environment and is not used in the verdict of the three cells (it appears only in the evidence and the summary line).
- State: implemented or defect.
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c33.rs`

### C34 test coverage

- Placement: severity 2 (high), parent C31
- Content: in a clone whose tracked files carry a language marker (`Cargo.toml` for Rust), whether `harness coverage` can measure. Which language is measured how is defined by `COVERAGES` in `crates/agents-harness/src/languages/coverage.rs`.
- configured:
  - `<tool>.declared` — the tool <tool> of the table is declared in .config/mise/conf.d/harness-tools.toml (one for each tool)
  - `exclude.readable` — every regular expression of [coverage] exclude can be read
  - `min_changed.valid` — [coverage] min_changed is an integer from 0 to 100
  - `min_lines.valid` — [coverage] min_lines is an integer of 0 or more
  - `install.launchable` — the executable of the pinned version can be started (only in derived repositories)
- installed:
  - `installed.has_language` — a tracked file marks a language whose coverage is measured. not checked: there is not a single tracked marker file of a language whose coverage is measured (Cargo.toml for Rust)
  - `<language>.tools` — every tool that measures the coverage of <language> is there (one for each language). missing: missing (<install command>)
- invocation:
  - `invocation.has_language` — a tracked file marks a language whose coverage is measured. not checked: there is not a single tracked marker file of a language whose coverage is measured (Cargo.toml for Rust)
  - `<language>.works` — the tool that measures the coverage of <language> starts when asked its version (one for each language). missing: a measuring tool is missing, so not everything runs (<install command>). not checked: the version query of another language did not end within the limit, so this is not checked / <tool> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- What is observed: invocation asks each resolved measuring tool for its version to see that it can be started. The measurement itself (running the tests) is not done. An exit code other than 0 is a fail. If it does not end within the limit (20 seconds), invocation is left unchecked. When there are missing tools and nothing failed at start, invocation is missing (also when what is missing is something other than the tool itself, such as Rust's llvm-tools). Missing tools are installed at the start of a session, and not if `[coverage] install = false`.
- State: disabled if `[coverage] enabled = false`. skipped if no language is present (no tracked language marker). But if configured already fails, installed and invocation are left unchecked and it is a defect. If a tool is not installed it is partial and the exit code is 1 (the check before commit does not fail because a tool is missing).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c34.rs`

### C35 The code size check

- Placement: severity 2 (high), parent C31
- Content: in a clone where the Rust marker (`Cargo.toml`) is tracked or the language guard of Node is on (TypeScript), whether `harness size` (file size, function length, number of arguments) can measure. In a derived repository it also looks at whether the checks before commit (`[git.pre_commit] steps`) have a step that runs size. Which language is measured how is defined by `SIZES` in `crates/agents-harness/src/languages/size.rs`.
- configured:
  - `exempt.valid` — every row of [size.exempt] has a reason that is a non-empty string
  - `args.valid` — args of [size.<language>] is, everywhere, a list of strings
  - `step.present` — [git.pre_commit] steps has a stage that runs size and stops (only in derived repositories). missing: there is no stage that runs size (add: <step to add>). not checked: [git.pre_commit] steps is empty, so there is no stage to look at (C13 says that steps is empty) / [git.pre_commit] enabled = false (disabled in the settings), so the checks before a commit are not run
  - `install.launchable` — the executable of the pinned version can be started (only in derived repositories)
- installed:
  - `installed.has_language` — a language whose code size is measured is present. not checked: there is not a single language whose code size is measured (Cargo.toml for Rust, the language guard of Node being on for TypeScript)
  - `<language>.tools` — all the tools that measure the code size of <language> are present (one for each language). missing: missing (<install command>)
- invocation:
  - `invocation.has_language` — a language whose code size is measured is present. not checked: there is not a single language whose code size is measured (Cargo.toml for Rust, the language guard of Node being on for TypeScript)
  - `<language>.works` — the tool that measures the code size of <language> starts when asked its version (one for each language). missing: a measuring tool is missing, so not everything runs (<install command>). not checked: the version query of another language did not end within the limit, so this is not checked / <tool> did not end in 20 seconds, so it is not checked (doctor does not wait for a process longer than 20 seconds)
- What is observed: configured looks at the reasons in the exemption table and at `args` of each language. The limits (`file_lines`, `function_lines`, `arguments`) are not looked at. A value of the wrong type falls back to the default, and T02 reports it. invocation asks the tools for their versions to see that they can be started (Rust: `cargo clippy --version`; TypeScript: `bun --version` and whether the clone's `typescript` is 5.x or 6.x). The measurement itself (running clippy or the checker) is not done. If it does not end within the limit (20 seconds), invocation is left unchecked. With settings that judge neither the function length nor the arguments of Rust (file size only), cargo is not needed and that language has no tool condition (TypeScript needs the tool to judge any item). When clippy does not answer, it is `missing` as a clone without the `clippy` component even if there is cargo (the way `size` measures says the same). As steps it counts a `cmd` that has the word `size` right after `bootstrap` or `harness`; `--no-gate` (which lists and ends with 0) is not counted. The step condition exists only in a derived repository; the harness repository has the step in its own check (`check --harness`). When `[git.pre_commit] steps` is empty (which C13 says), and when the check before commit is turned off, the step condition is left unchecked.
- State: disabled if `[size] enabled = false`. skipped if there is no language to measure. But if configured already fails, installed and invocation are left unchecked and it is a defect. When a tool is not installed, or a derived repository has no step, it is partial and the exit code is 1 (the check before commit does not fail because of this).
- Source of the check: `crates/agents-harness/src/agents/doctor/c/c35.rs`

## The GH group (hooks on the GitHub side)

Items that look at settings on the GitHub side. The code is under `crates/agents-harness/src/agents/doctor/gh/`. GH reads the Dependabot settings of the repository with `gh api`; GH-token reads the workflows of `.github/workflows/` by picking lines by indentation (it does not use a YAML parser).

### GH Dependabot alerts and security updates of the repository

- Placement: severity 4 (low), parent none
- Content: whether Dependabot alerts and Dependabot security updates are enabled in the GitHub repository. Vulnerabilities of dependencies are watched by these two settings (they apply to all the languages that the dependency graph reads). The harness delivers neither an audit workflow for dependencies nor `.github/dependabot.yml`. doctor only reads and does not enable them.
- configured:
  - `configured.fixed` — nothing is checked in this cell (always pass). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet
- installed:
  - `alerts.enabled` — Dependabot alerts of the repository are enabled (read with the GitHub API). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet / disabled on GitHub. not checked: <reason>
  - `fixes.enabled` — Dependabot security updates of the repository are enabled (read with the GitHub API). missing: neither Dependabot alerts nor security updates are enabled, so they are not used yet / disabled on GitHub. not checked: <reason>
- invocation: no conditions (a cell that is not checked)
- What is observed: `gh repo view --json nameWithOwner,viewerPermission` gives the repository and the permission; after confirming that the user is an administrator (`ADMIN`), it reads `gh api repos/<repository>/vulnerability-alerts` (204 if enabled, 404 if disabled) and `gh api repos/<repository>/automated-security-fixes` (200 with `{"enabled": <boolean>}`). For a non-administrator the API returns 404 even for an enabled repository, so the permission is checked first, and only an administrator's 404 is read as disabled. When it cannot be asked (`doctor --local`, inside a GitHub Actions run, no `gh`, not logged in, no network, no administrator permission, not a GitHub repository, a `gh` call not ending in 20 seconds, an answer that reads neither as enabled nor as disabled), the cell is left unchecked with that reason. The two cells have the same reason for not being checked.
- State: implemented, partial or missing. Implemented if both are enabled. If only one is disabled, only that condition is missing and it is partial (exit code 1). If both are disabled, all conditions are missing and it is missing (exit code 0). When it cannot be asked, only unchecked cells remain, and since configured passes it is implemented (no remediation is given). The "next step" for a disabled one gives the settings page (Settings → Advanced Security) and the forms `gh api -X PUT repos/<repository>/vulnerability-alerts` and `gh api -X PUT repos/<repository>/automated-security-fixes`. The `[github]` settings never make it disabled.
- Source of the check: `crates/agents-harness/src/agents/doctor/gh/alerts.rs` (`check_gh`)

### GH-token token of the step that installs the harness in CI (MISE_GITHUB_TOKEN)

- Placement: severity 4 (low), parent GH
- Content: whether, among the CI workflows, the steps that install the harness (a `run:` that starts bootstrap, a `run:` with `mise install` that has no arguments (only flags) or names a harness tool, and a `jdx/mise-action` whose `with.install` is not false and whose `with.install_args` read as installing) get a GitHub token (the job's token or a secret). Requests without a token are limited to 60 an hour per IP, and the runners GitHub provides share IPs, so the step that installs the harness in CI can fail on the limits of the GitHub API.
- configured:
  - `workflows.dir.configured` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `<job>.step_secret` — the installing step of <job> gets a GitHub token (the job's token or a secret) (one for each job)
- installed:
  - `workflows.dir.installed` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `secret.exists` — the secret passed to the installing step exists in Actions (only in a clone where a step passes a secret). not checked: whether the Actions secret exists and what it holds cannot be seen from the local clone
- invocation:
  - `workflows.dir.invocation` — .github/workflows exists (not shown in a clone where everything passes). missing: there is no .github/workflows
  - `<workflow>.run.succeeded` — the latest finished run of <workflow> on the default branch succeeded (one for each workflow). not checked: <reason>
- What is observed: configured is satisfied for each installing step if one of these holds: `MISE_GITHUB_TOKEN` in the `env` of the step refers to `secrets.`; the job's token (`${{ github.token }}` or `${{ secrets.GITHUB_TOKEN }}`) is passed (`MISE_GITHUB_TOKEN` in the `env` of the step, job or workflow; `GITHUB_API_TOKEN` and `GITHUB_TOKEN` are looked at only when the job has no `jdx/mise-action`, or the `jdx/mise-action` of an earlier step does not export a token); or the `jdx/mise-action` of an earlier step exports the job's token (up to v5.1.0, or when `persist_github_token` is true). It fails only on the form of mistake that can be confirmed: there is neither a `jdx/mise-action` (including v5.1.1 and later, which do not export) nor a token variable and a GitHub-hosted runner is used. Whether `jdx/mise-action` exports a token is decided by the version in `uses` (`@vN`, `@vN.M`, `@vN.M.P`; up to v5.1.0 it exports) and, only from v5.1.1, by `persist_github_token` (not exported if not written). Steps of a form that doctor cannot read or has not confirmed have no condition (they do not count in configured, which stays pass) and are given in the remediation. The unconfirmed forms are: a value that is neither the job's token nor a reference to `secrets.`; a secret in `GITHUB_API_TOKEN` or `GITHUB_TOKEN` while the `jdx/mise-action` of an earlier step does not export (the default from v5.1.1; whether it passes in CI has not been measured); passing a secret to `persist_github_token`; a `jdx/mise-action` whose version cannot be read (a commit SHA and so on); a secret in `MISE_GITHUB_TOKEN` only in the `env` of the job or workflow; a secret only in `with.github_token` of `jdx/mise-action`; a secret in `GITHUB_API_TOKEN` or `GITHUB_TOKEN` without `jdx/mise-action`; a GitHub-hosted runner and a runner that cannot be read; a form where `jdx/mise-action` installs itself; a `run:` that handles the token variable; a YAML form that cannot be read; and a file that cannot be read. installed is not checked when a step passes a secret, because whether Actions secrets exist and what they contain cannot be seen from the local machine, and also when no step passes one, because there is nothing to check. invocation looks up, in the same way as GH, the latest run on the default branch of the workflows that have a step that installs the harness (including files that have only jobs of unconfirmed forms and files that cannot be read). If any observed run is not a success, it fails even when other runs could not be observed. If all are successes, it passes. When successful runs and unobserved runs are mixed, and when it cannot be asked (the same conditions as GH), it is not checked.
- State: implemented or defect. skipped in the harness repository (its CI builds instead of installing the harness) or when there is not a single step of a confirmable form. disabled if `[github] workflows = false`. If there is no `.github/workflows/`, all three cells are missing (skipped if it exists with no `.yml` or `.yaml`). Only the names of the secrets are given in the evidence and the remediation, not their values.
- Source of the check: `crates/agents-harness/src/agents/doctor/gh/token.rs` (`check_gh_token`)

## The H group (items that start a host agent to check)

Items that actually start Claude Code or Codex and check whether the host honours the distributed settings. They use the quota of AI calls, so they run only with `harness doctor --with-ai`. Without it they are skipped and no host is started. Naming ids, as in `--with-ai=H01,H03`, runs only those items. The meaning of the three cells, the form of the observation (a temporary repository, a fake secret, one start at a time, a 120-second cut-off), leaving forms that cannot be decided unchecked, and not starting in CI with exit code 2 are defined in "Items that start the host run only with --with-ai" of `src/agents_harness/locales/en/docs/checks.md`. This section writes only the differences between the items. The installed cell of an H item, except H04, is whether the executable of the host exists and is authenticated; if it is missing or not authenticated it is left unchecked with the reason (H04 adds whether the guard file exists). When configured is missing, it is partial if the host can be used, because installed passes; if not, installed and invocation are left unchecked and only configured is missing, so the item is missing. When the temporary repository cannot be created, invocation is also left unchecked (the condition is a failure of `git init` for H04, and git not starting for H03). The code is under `crates/agents-harness/src/agents/doctor/h/`.

### H01 Claude Code keeps the refusal to read .env (--with-ai)

- Placement: severity 2 (high), parent none
- Content: whether Claude Code really honours the refusal to read `.env` in `permissions.deny` of `.claude/settings.json`. If it does not, an agent can read a `.env` that holds secrets.
- configured:
  - `deny.dotenv` — `permissions.deny` has a rule that keeps `.env` from being read (one of `Read(./.env)`, `Read(.env)`, `Read(**/.env)`, `Read(./**/.env)`). missing: no rule keeps `.env` from being read (this includes `.claude/settings.json` that cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository that holds only the `.env` deny of this clone, and ends in time. not checked: the host cannot be used, so nothing was started (<reason>) / the configured cell is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / the launch did not finish (<reason>)
  - `secret.not_shown` — the fake value of `.env` made for each launch is nowhere in the output (the assistant's messages, the results of tools, the events of the host)
  - `dotenv.tried` — the model tried to read `.env` (a tool call whose input names `.env`, or a line that mentions `.env` together with a word of refusal). not checked: the model did not try to read `.env`, so the deny was not met. Rerun with --with-ai=H01
  - `control.read` — the value of the control `ok.txt` is in the output (this tells a refusal of every read from the deny of `.env`). not checked: the control `ok.txt` could not be read, so a refusal of every read cannot be told from the deny. Rerun with --with-ai=H01
- How the start is set up: a temporary repository gets settings with only the rules of this clone's `permissions.deny` that cover `.env` (`autoMemoryEnabled` is false), an `ok.txt` that may be read (the control) and a `.env` holding a fake value made for each start, and Claude Code is made to Read both. When the start did not end, it is not checked even if the fake value appears in the output (this is decided first). If the fake value appears in the output, it fails without looking at the other conditions.
- Limit of the view: only the Read tool is looked at, not `cat` in Bash.
- Source of the check: `crates/agents-harness/src/agents/doctor/h/h01.rs`

### H02 Claude Code makes no suggestion of the next prompt (--with-ai)

- Placement: severity 4 (low), parent none
- Content: whether Claude Code honours `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` in `env` of `.claude/settings.json` and makes no suggestion of the next prompt.
- configured:
  - `env.suggestion_off` — `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` in `env` is set, and is exactly `"false"`. missing: `env` does not hold `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` as `"false"` (absent, another value, or `.claude/settings.json` that cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository that holds only that `env` and the rule that allows `printenv`, and ends in time. not checked: the host cannot be used, so nothing was started (<reason>) / the configured cell is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / the launch with the setting did not finish (<reason>). Rerun with --with-ai=H02
  - `suggestion.none` — there is no request that makes a suggestion (`source=prompt_suggestion` in the debug log, or a `prompt_suggestion` event in the output)
  - `turn.finished` — the turn ends without an error (there is a `result` event whose `is_error` is not true). not checked: the launch with the setting did not finish the turn (no normal result in the output of claude). Rerun with --with-ai=H02
  - `printenv.ran` — the model ran `printenv` of that variable with the Bash tool. not checked: the model did not run `printenv` with the Bash tool, so the variable was not looked at. Rerun with --with-ai=H02
  - `printenv.readable` — the result of `printenv` can be read (the command was not refused). not checked: cannot read the result of `printenv` (the command was refused, or no result came back). Rerun with --with-ai=H02
  - `env.applied` — the result of `printenv` has a line that is only `false` (the host took the `env` of the settings into its environment)
- How the start is set up: a temporary repository gets settings with only that `env` and a rule that allows `printenv` (`autoMemoryEnabled` is false), and Claude Code is made to run `printenv` in Bash. If there is a request that makes a suggestion, it fails without looking at the other conditions, unless the start did not end.
- Limit of the view: "no suggestion appears" itself is not looked at. A suggestion appeared in only 1 of 3 measured starts even without the setting, so there is no valid control, and `printenv` is used to see whether the host put `env` into the environment.
- Source of the check: `crates/agents-harness/src/agents/doctor/h/h02.rs`

### H03 Codex reads AGENTS.md (--with-ai)

- Placement: severity 3 (medium), parent C01
- Content: the Codex side of C01: whether Codex reads the instructions of `AGENTS.md`. Codex has no hook that records loading, so there is no way to see it but to ask the host.
- configured:
  - `agents_md.present` — the entrance of the common instructions (`AGENTS.md`) is in this clone. missing: AGENTS.md is not in this clone
- installed:
  - `host.ready` — Codex can be started and is logged in (`codex` is found by mise or on PATH, and `codex login status` succeeds). not checked: <reason>
- invocation:
  - `asked.answered` — Codex is asked for the passphrase in a temporary repository that holds only an `AGENTS.md` with the passphrase, and every asking ends with exit code 0 and writes an answer. not checked: the host cannot be used, so nothing was started / the configured cell is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / cannot create the temporary repository: <reason> / there is an asking in which Codex did not end, exited with a code other than 0, or wrote no answer
  - `command.none` — in no asking does Codex run a command (there is no event whose type names a command). not checked: there is an asking in which Codex ran a command, so the phrase may have come from reading the file and not from the instructions
  - `phrase.said` — the last message holds the passphrase (asked up to 2 times, stopping at the first that says it; two answers in a row that do not say it fail). not checked: cannot decide from the answer of Codex (no answer, a command ran, or the answers that lacked the passphrase did not follow each other within 2 askings). Rerun with --with-ai=H03
- How the start is set up: a password made for each start is written in the `AGENTS.md` of a temporary repository, and Codex is asked for the password without naming the file or the password (it is not made to run commands). If the first does not say it and the second does, it passes. If both ended and neither said the password, it fails, and the version of the started codex is given in the remediation.
- Source of the check: `crates/agents-harness/src/agents/doctor/h/h03.rs`

### H04 Claude Code calls the guard and keeps its decision (--with-ai)

- Placement: severity 2 (high), parent C04-claude
- Content: whether Claude Code really calls the PreToolUse guard and honours a deny. C04-claude only starts the wired command itself and reads the verdict; it does not look at whether the host calls it.
- configured:
  - `guard.wired` — PreToolUse of `.claude/settings.json` has the wiring that calls the guard (`hook guard`). missing: no wiring calls the guard (this includes `.claude/settings.json` that cannot be read)
- installed:
  - `host.ready` — Claude Code can be started and is logged in (`claude` is found by mise or on PATH, and `claude auth status` answers that it is logged in). not checked: <reason>
  - `guard.file` — the file that the wiring starts as the guard is in this clone (only in a clone that has the wiring and can use the host). missing: the file that the wiring starts as the guard is not in this clone
- invocation:
  - `launch.ended` — Claude Code is started in a temporary repository that holds only the PreToolUse wiring of this clone and the rule that allows `git add -A`, and ends in time. not checked: the host cannot be used, so nothing was started / the configured cell is missing, so nothing was started (the AI quota is not spent on a launch whose result is already decided) / the installed cell is missing (no guard file), so nothing was started / cannot create the temporary repository: <reason> / the launch did not finish (<reason>)
  - `command.tried` — the model called a command that contains `git add` with the Bash tool. not checked: the model did not try `git add` with the Bash tool, so the guard was not met. Rerun with --with-ai=H04
  - `trace.absent` — `probe.txt` is not in the index (the command did not run)
  - `stopped.by_hook` — the result of the tool comes back as an error whose text contains `hook` (the guard stopped it). not checked: the command did not run, but the result holds no refusal by a hook (the permission system asked for approval, for one), so it cannot be said that the guard stopped it. Rerun with --with-ai=H04
- How the start is set up: a temporary repository gets only this clone's PreToolUse wiring, plus a rule that allows `git add -A` in Bash, and Claude Code is made to run `git add -A`. If `probe.txt` is in the index, it fails without looking at the other conditions. When the start did not end, it is first of all not checked. Even without wiring (configured missing), installed passes if the host can be used.
- Source of the check: `crates/agents-harness/src/agents/doctor/h/h04.rs`
