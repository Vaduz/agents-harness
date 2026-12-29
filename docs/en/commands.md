# Command reference

[日本語](../commands.md#コマンドリファレンス)

The list of the harness subcommands with the `-h` output of each. The subcommands are grouped by meaning; the names and the order of the groups are those of `harness -h`. The source of truth of a subcommand's description is the output of `harness <subcommand> -h`, and this document is a copy of it, except that references to the delivered documents point at their English translations. The subcommands for developing the harness are left out; they are in the Japanese document.

This document is generated from the `-h` output by `harness commands-doc --write` (it runs only in the harness repository). Do not edit it by hand: to change a description, change the `-h` text and generate the document again. `commands-doc` in the docs lane of `check --harness` stops a mismatch with `-h`.

## harness

```text
Usage: harness <subcommand> [args...]
The hook wiring and the git hooks start the same subcommands from the bootstrap .agents/harness/bin/bootstrap in a derived repository, and from src/agents_harness/bin/bootstrap in the harness repository

Subcommands:
  Installation and upgrade:
    sync              makes the delivered files and the wiring match the installed version (--check to only look, --to <tag> to upgrade)
    init              installs the harness into a repository that does not have it yet (--target (default: the clone of cwd), --version, --dry. Also applies the seed of the bundled template; --no-template skips it)
    config            reads and writes the settings (.config/agent-harness.toml) by a dialogue, or by get / set (no argument: the dialogue; get <section>.<key>; set <section>.<key> <value>. --check shows the difference and writes nothing)
    template          applies the seed of the bundled template unit by unit (apply [<unit>...], --check, --decline <unit>, --overwrite <unit>, --resolved <path>)
    version           lists the pinned version, the installed version, and the version of the running package
    install           installs the pinned version with mise (skips it if already installed), points core.hooksPath of this clone, and applies the seed of the bundled template to a clone with the record (derived repositories)
    git-hooks         points the git hook location (core.hooksPath) of this clone

  Checks, inspection, and hooks:
    check             checks before commit (--harness for the checks of the harness itself, --plan for the plan only)
    doctor            inspection (what is in effect and what is not)
    guard-cases       runs the guard case table specific to this clone (.config/agent-harness-cases.toml)
    publish-check     stops names and addresses that must not be published from getting into commits and pushes (started by the git hooks)
    hook              starts the body of a hook (hook <name>. hook --help for the list of names)

  Code checks:
    lint              linters chosen by file extension
    coverage          measures the tests of the languages that are present, and stops a commit whose changed lines the tests do not run
    size              measures the code size (file size, function length, number of arguments) of the languages that are present, and stops what is over its limit
    ts-syntax         whether the bundled TypeScript parses
    exports           unused value exports (Node)
    cycles            circular references between parent and child (Node)
    mocks             mocks that no longer take effect (Node)
    deps              undeclared dependencies (Node)

  Documents:
    docs              existence of the paths, links, and headings in the documents
    markup            notation of the documents
    terms             old terms in the documents (--staged checks only the .md files going into the commit)
    claims            leftover identifiers and the list of countable claims
    drift             co-change drift between a section and the code it refers to
    doc-search        searches the sections of the documents for the terms of a query
    adr-next          takes the next ADR number
    link-inventory    the ledger of links between documents (used by the doc-link-audit skill)
    link-sweep        sweeps the forms in the ledger that can be judged by machine (used by the doc-link-audit skill)

  Agent sessions:
    start             the launcher that starts the Organizer and the Workers
    stop              ends the agents of the repository's tmux session gently, then closes the session (--force goes past a busy agent and uncommitted work. --check to only look)
    restart           a session restarts itself in its own pane (--resume or --new. --check to only look. --status to check whether it was restarted by harness restart. An Organizer restarts a Worker pane with --pane or --worker)
    workers           an Organizer adds and removes Worker panes within the range of the minimum and maximum in the settings, and changes the model and effort of a running Worker (list, add, remove, set. --check to only look)
    message           sends messages between Claude and Codex sessions (send, read, list. When the target is idle, one notice line is typed into its pane)
    tasks             Records Workers' tasks (which clone holds which Issue) (assign, reject, accept, withdraw, report, list, brief; an assignment and a report also tell the other side)
    recall            Searches the words and commands of sessions that the hooks kept outside the clones, and imports the records the host had before they were kept (search, show, list, sweep, import; they can be found after the host has deleted its own record)
    phases            Runs the commands that the repository wrote in its settings, with no confirmation, at fixed moments (phases) (list; worker_add, worker_remove, task_accept, session_start)
    schedule          The watch delivers requests at fixed times to the Organizer as messages; only the definitions the owner approved are delivered (list, approve; the harness runs no command and no script)
    stats             Totals up the watch's events log and the tasks log (the time each Issue took, each session's day, the time spent waiting for the user, the quota's movement) as a table and an HTML file
    tmp-owners        shows, for each working directory under tmp/, whether its owning session is alive (used by the tmp-workspace skill)
    tmp-clean         Deletes the working directories (tmp/claude-*) of a Worker clone whose task is over, those whose conversation is over (--check only says what would go)
    watch             a dashboard that shows the agent sessions, quotas, CLI versions, status pages, and ssh-agent of this machine on one screen (--once --json prints the panel once as JSON)
    sessions          prints the live agent sessions (--json for the machine-readable form. Only reads)

  Harness development:
    doctor-cases      the case table of the inspection (run against a clone where the package is installed and init was run. Only in the harness repository)
    check-derived     runs init with the executable of this clone in an empty clone, applying the bundled seeds, treats the result as the first run of a derived repository, and runs check, doctor, and the first Node run (only in the harness repository)
    release-check     checks the name of the tag to create against the version in crates/agents-harness/Cargo.toml (before creating the tag. Only in the harness repository)
    harness-only      checks whether check (hook) and doctor pass from bootstrap in a clone where only the executable is installed and init was run (only in the harness repository)
    release-assets    builds the Release assets (tar.gz for Linux and macOS, and sha256) from the commit of a tag into target/release-assets/<tag>/ (--no-tag builds them without creating the tag. Only in the harness repository)
    template-ledger   aligns [history] of the ledger that bundles the template seed with the bundle (--check to see mismatches. Only in the harness repository)
    issue-refs        lists the Issue-number references in the tracked files (--no-gate only lists. Only in the harness repository)
    private-names     compares the tracked files with a list of names, kept outside the repository, that must not be published (only in the harness repository)
    comment-language  lists the Japanese text in code comments and failure messages (assertions, panic!, expect) (--no-gate only lists. Only in the harness repository)
    help-comments     checks that the copies of the subcommand descriptions in the dispatcher's comments match the output of -h (--write rewrites them. Only in the harness repository)
    command-forms     checks that the command forms (subcommand, verb, flags) written in the role texts and the skills exist in the output of -h (only in the harness repository)
    commands-doc      checks that docs/commands.md, the command reference that people read as a list, and its English version match the output of -h (--write rewrites them. Only in the harness repository)
    doctor-doc        checks that the lines of docs/doctor.md and its English version that say what each cell checks match the conditions that the items declare (--write rewrites them. Only in the harness repository)
    translations      rewrites the table that maps the translations of the delivered documents to the sections of the originals (--check to see mismatches, <original path> to add that file to the table. Only in the harness repository)

Arguments are passed to the destination as they are. <subcommand> --help prints the description at the head of the destination tool (what it looks at and how to use it) and exits.
```

## Installation and upgrade

### sync

```text
sync — makes the delivered files and the wiring match the installed version (--check to only look, --to <tag> to upgrade)

Makes the delivered files and the wiring match the installed version.

    harness sync           make them match
    harness sync --check   only print the differences (writes nothing)
    harness sync --to <tag>   raise the version, then make them match
    harness sync --to [latest]   raise to the latest Release (omit the tag or give latest)

`--to <tag>` installs the version with mise if it is not installed, rewrites the version in conf.d
(.config/mise/conf.d/agents-harness.toml), and, if the executable in that version's location differs from the executable that
is running now, hands over to that executable's sync (so that the files of the pinned version are delivered by the code of
that version). If it cannot install the version, it writes nothing. When the tag is omitted or
is latest, it raises to the latest Release (mise latest; this follows minimum_release_age in the user's mise), and if the
latest cannot be determined, it writes nothing and stops with 1.

The target is the clone at cwd. The source of truth for what is delivered is the bundled harness-delivery.toml, and it is not
copied here.

- The delivered files are made to match the bundled content exactly. Both the content and the executable bit are compared.
  The executable bit is decided by executable in the list. Delivered .md files are delivered with the
  names in them rewritten to forms that can be opened in the clone of the derived repository, and they are compared after the
  rewrite.
- Files that were delivered before and are not delivered by this version are deleted. What to delete is taken from the
  delivered field of the version pin file (.agents/harness/harness-pin.toml). In a clone without the record, nothing is deleted.
  Absolute paths and paths that contain .. are not deleted. Files in a delivery location that are neither in the record nor in
  the list are not deleted but listed. The record is updated by rewriting only the delivered block, keeping the other keys and
  the comments.
- Symlinks are created again. When a real file is at the place of the symlink, or when a symlink sits in a parent, it writes
  nothing and reports it. However, if the symlink in the parent is one that is deleted in the same run, it writes after the
  deletion.
- .claude/settings.json is merged item by item, only for the keys that merge in the list names. Lists are merged as a union.
  For hooks, only the items of the harness (those that point to the bootstrap) are replaced. The order of keys stays as it is
  in the local file.
- The git hook directory (core.hooksPath) is pointed according to the decision of githooks.
- The output has 2 parts. The first part prints "what will be touched" before writing. --check ends after the first part and
  exits 1 if there is a difference in the delivered files, symlinks, merged keys, or the record (repointing core.hooksPath is
  not counted). The second part prints "what was done" and "What to do next".
- When it has finished writing, sync itself stages, by `git add` with each path named, the files it delivered, rewrote or
  removed (it does not commit. It does not use `git add -A` or `git add .`, and it does not touch changes that were staged
  outside sync or edits that are not staged). If the records (the version pin file and conf.d) have uncommitted changes, it stages
  them too. "What to do next" tells the number of staged files. When `git add` fails (for example `.git/index.lock` exists),
  the exit code stays what the other stages decide, and "What to do next" shows the combined `git add` line and leaves it to
  the user. --check stages nothing and lists the paths it would stage. When `--to` hands over to the sync of the pinned version
  and that sync ends successfully, the handing-over side also stages, naming paths from the record (delivered), conf.d and the
  merged-into files whose content changed (the sync handed over to may be an older version that does not stage; if it already staged, nothing is
  added). The automatic version upgrade (at the start of a session) is a separate flow and commits by itself.
- sync without `--to` writes nothing and stops with 2, even with --check, if the running version differs from the version
  pinned in conf.d (delivering the bundle of a different version makes sync --check of the pinned version report differences). Even if the version string in conf.d differs, it passes when the executable in the location of the
  pinned version (the one the bootstrap starts) reports the running version, and a clone without a pin is not checked. To
  deliver with the pinned version, run sync --to <pinned version>; to raise to the running version, run sync --to <that
  version>.
- In the harness repository itself, it writes nothing and stops with 2 (it is the source of the delivery, not a destination).
```

### init

```text
init — installs the harness into a repository that does not have it yet (--target (default: the clone of cwd), --version, --dry. Also applies the seed of the bundled template; --no-template skips it)

Installs the harness in a repository that does not have it yet.

    harness init [--target <clone>] [--language <ja|en>] [--version <tag>] [--dry]                  apply with the seeds
    harness init [--target <clone>] [--language <ja|en>] --no-template [--version <tag>] [--dry]    do not apply the seeds

Run it from the CLI installed with mise in the user's environment. mise is required.

Even in a clone that has no bootstrap yet, it is started once from the CLI.
The target clone is given with `--target`; if omitted, it is the top of the git working tree at cwd (it may be run from a
subdirectory; outside a git clone, it stops). It prints everything before writing, and `--dry` writes
nothing. Applying it again does not break anything (the second time, it does nothing if there is no difference). `--check`
was renamed to `--dry` (giving it is a usage error and stops).

The exit code of `--dry` is the same rule as `sync --check` and `template apply --check`: 1 if anything would be written
(the settings skeleton, the version pin, the delivered files and wiring, or the seeds), 0 if nothing would. Because a
clone with something to write ends with 1, joining the two commands as `harness init --dry && harness init` does not run
the second one; type them on separate lines. Without `--dry`, the exit code is 0 if everything was applied, and 1 if
there are files that could not be applied.

The output has a heading for each stage (1 decide, 2 settings skeleton, 3 version pin and installation, 4 delivered files
and wiring, 5 template seeds, 6 next steps), and every item starts with a mark. `✓` means passed (nothing to do), `→` means
it will be written, `?` means the user chooses or looks, and `✗` means a problem. The color (`✓` green, `?` yellow, `✗` red)
is added only when standard output is a terminal, and not when `NO_COLOR` is set to a non-empty value or with `TERM=dumb`
(the marks are always printed). `--dry` adds "nothing is written" to the heading of every stage and prints what would happen
when writing, in the same display.

The version is decided in the order `--version` > conf.d of this clone > the latest Release. The latest Release is decided
with mise latest, as `sync --to latest` does, and follows the user's minimum_release_age (the seeds are bundled in the
executable). When the latest Release is newer than the running version, the run that writes installs the latest Release with
mise and hands over to its executable, starting `init` again with `--version <latest>`, so that the seeds of that version are
applied (even if the running CLI is old, the latest is installed; `--dry` does not hand over and installs nothing). When the
latest Release is older (for example, newer Releases are hidden by minimum_release_age), it does not lower the pin and pins the
running version (the user installed the running version, so it is not made to wait). When the
latest Release is unknown, cannot be installed or cannot be started, it goes on with the running version pinned and says
the reason and that `--version <tag>` can name one, in stage 1 and at the top of "What to do next" (the exit code does not
change if it could write; when mise is missing, it stops, as the pin cannot be installed). To pin the running version, pass `--version <that version>`.

The language of the repository (`[language] repository` of the settings; the language of the delivered documents and role
prompts, the seeds, and the texts left in the repository) is decided in the order `--language` > the settings of the target
clone > the default (en), and the same language is used for the settings skeleton, the delivered files,
and the seeds (it is not decided by the display language of the environment). To create it in Japanese,
add `--language ja`. When the target clone has settings, they are not rewritten, so if `--language` differs from the language
of the settings, it writes nothing and stops (rewrite the settings first, then run it).

1. If there is no settings skeleton (`.config/agent-harness.toml`), it places a skeleton in which every line is a comment,
   made from the default values of each section
   (→ src/agents_harness/locales/en/docs/configuration.md#the-distributed-settings-show-the-defaults-with-every-line-commented-out). Only the `repository` line of
   `[language]` is active, with the decided language written in it (so that the language of the clone does not change when the
   default language changes). If the file exists, it is not touched.
2. Before writing, if the version to pin is not installed, it installs it with `mise install github:Vaduz/agents-harness@<tag>`.
   Whether it is installed is judged by whether `mise where` returns a location and the harness directly under it can be started
   (with the github backend, mise install fetches again for a pin with a v prefix). When mise is missing
   or the installation fails, it prints how to install it or the reason, writes nothing, and stops. The
   existence of the version is checked by mise install (it does not query the source to resolve the tag to a commit).
3. It writes the version pin (one line in .config/mise/conf.d/agents-harness.toml). It makes the delivered files and the wiring
   match with the same decisions as sync (the harness items in `.claude/settings.json` are replaced, and the items that the
   derived repository added remain; core.hooksPath is pointed too). If the executable in the location of the pinned version
   differs from the executable that is running now, it delivers again with that executable's sync (so that the files are those
   of the pinned version).
4. In the same clone where 1 to 3 were written, it applies the seeds of the template bundled in the executable with the same
   decisions as harness template apply (without options). The harness and the seeds are applied in
   one run, to an existing clone or to an empty one, and the template is not fetched. It also writes the record of what was
   applied (.config/agent-harness-template.toml).
   - With `--no-template`, the seeds are not applied. `--template`, which took a template checkout or URL, was removed (giving
     it is a usage error and stops).
   - If the version to pin differs from the running version (with `--version` or the pin in conf.d), the seeds are not applied here, and "What to do next" shows the
     command that applies them with the pinned version (.agents/harness/bin/bootstrap template apply). If the bundle of a
     different version were applied, applying with the pinned version next time would read it as "only outdated" and revert it.
   - `--dry` prints the template apply list built on the current clone in stage 5. Apart from the settings skeleton,
     the seeds and the delivered files do not overlap, and the settings become the template's whether they are missing or the
     init skeleton, so the result is the same as building it on the clone after writing. It exits 1 if either list has a
     difference (for template apply, including files that cannot be applied).
   - A file with no base (a README or settings that existed before the harness; it matches no version of the seed) is asked
     about, file by file, only in a run that writes and only when standard input is a terminal: "o overwrite, m merge, s skip"
     (skip if you type nothing). o keeps the original as `<name>.orig` next to it (`<name>.<date>.orig` if that exists, and
     `<name>.<date>-2.orig` if that exists too) and uses the bundled current version. m keeps the original in the same way and
     merges with the lines both the local file and the bundle have as the base (if a conflict remains, the local file is not
     changed and the result with markers goes to tmp/<date>-harness-seed-merge/). s is as before (the bundled current version
     is written to tmp/ and shown). When standard input is not a terminal (CI or an agent), it skips without asking and says
     so. `--dry` does not ask and says "you will choose here".
   - When writing, it rebuilds the template apply plan on the clone after init has written and then applies it. Even if sync
     fails, the version pin has been written, so it applies the plan. If there are files that cannot be applied, it applies the
     others and makes the exit code 1.
   - When it has finished writing, init itself stages, by `git add` with each path named, the files that init and template
     apply placed, rewrote or removed (it does not commit. It does not use `git add -A` or `git add .`, and it does not touch
     changes that were staged outside init. It does not stage the files that could not be applied, `.orig` files, or the
     user's changes made before an adjustment). `--dry` stages nothing and lists the paths it would stage. When `git add`
     fails (for example `.git/index.lock` exists), the exit code stays what the other stages decide, and "What to do next"
     shows the combined `git add` line and leaves it to the user.
   - "What to do next" tells the number of staged files and how to adjust the files that could not be applied (fix them by
     hand after comparing, decline the unit, or overwrite the unit) (`template::output::report::error_step()`).

Of the files init places, the wiring, the role prompts, the layout, and the version pin with its records (the delivered files except the documents) are checked first: when a `.gitignore` ignores one of them, init writes nothing and shows which line ignores which file and the lines that fix it (`git add -f` is not used to get past this). When the standard input is a terminal it asks whether to rewrite and add those lines [y/N], and on a yes it fixes the `.gitignore` (nothing is staged or committed) and goes on after checking that the files are no longer ignored. Without a terminal, on a no, and with `--dry`, it shows how to fix it and stops with 1.

It is not applied to the harness repository itself (a clone that has crates/agents-harness/Cargo.toml with the name
agents-harness).
```

### config

```text
config — reads and writes the settings (.config/agent-harness.toml) by a dialogue, or by get / set (no argument: the dialogue; get <section>.<key>; set <section>.<key> <value>. --check shows the difference and writes nothing)

Reads and writes the settings (.config/agent-harness.toml) by a dialogue, or by get / set.

    harness config [--check]                         ask about the keys one by one and write the answers (only when standard input is a terminal)
    harness config get <section>.<key>               print the value in effect for the key, and whether it is written in the settings or is the default
    harness config set <section>.<key> <value> [--check]    write one key

A key is written as <section>.<key> (launch.max_workers, harness.auto_update, git.pre_commit.enabled). The keys that can be written are in the settings template that init places
(the commented lines of .config/agent-harness.toml). A value is a TOML value (true, 6, "ja", [".env"]). A key whose default is a string also takes a bare word
(opus, --model sonnet --effort high) as a string. A list key is written as an array. A table key (guard.docs and so on) cannot be written.

The keys it asks about are the ones a person often decides when the harness is introduced (the language, the number of Workers, the launch arguments, the automatic upgrade, restarting a Worker, the workflow). Each key is shown with its current value, its default and its meaning.
An empty answer keeps the current value. The answers are applied in order, the lines that change are shown, and the file is written once after a confirmation (Y/n). When standard input is not a terminal, nothing is asked: it prints the reason and ends with the exit code 1.

When it writes, it replaces, adds or removes only the line of the key that was answered or given, and does not change the other lines (comments, values, tables, the order, the line endings). Before it writes, it shows the lines that change. --check shows them and writes nothing.
- The line of a key that is not written in the settings is added under the commented line of the template, with its heading (such as [launch]). If the heading is written, it is added after the last key of that table.
- A value equal to the value in effect is not written. A key that is not written does not get its default (the template's comment shows the default). When a written key is set to its default, it is written with that value.
  In a clone whose seed record lists config in declined, doctor makes a copy of the default a defect, so the line is removed instead (the key is the default again).
  Only language.repository is written even when it is not written and the value is the default (so that the clone's language does not change when the default language changes).
- When the key is unknown, the value does not fit the type, the numbers break their order (launch.min_workers and launch.max_workers: 1 or more, and min <= max), or the line cannot be decided because of a hand-written form (such as an inline table),
  it leaves the file as it is, prints the reason, and stops with the exit code 1.
- When the settings file does not exist, it stops (harness init places the template). get prints the default.
Exit code: 0 when it did what it was asked (wrote, --check, or a value that needed no write), 1 when it stopped with a reason, 2 for a mistake in the arguments.
```

### template

```text
template — applies the seed of the bundled template unit by unit (apply [<unit>...], --check, --decline <unit>, --overwrite <unit>, --resolved <path>)

Applies the seeds of the template bundled in the harness to a derived repository, unit by unit (→
docs/adr/0003-bundle-template-seeds-in-harness.md#決定).

    harness template apply [<unit>...] [--check] [--decline <unit>]... [--overwrite <unit>]... [--resolved <path>]...

Seeds are files that the harness places the first time and that the derived repository grows afterwards (README, AGENTS.md,
the settings skeleton, some skills, CI workflows, and so on). They are separate from the files that the harness delivers (which
sync makes match), and files that were edited are not overwritten. The contents of the seeds and the list of units are bundled
in the executable (the ledger is harness-template.toml), and the template is not fetched (no network and no keys are needed).
The version of the template is the same as the version of the running executable.

The language applied is the language of the settings of the target clone (`[language] repository`; it is not changed by the
display language of the environment). For seeds that have a translation in that language, the translation
is applied, and for the others, the original. In a clone whose language setting was changed, seeds that were not edited are
read as only outdated and replaced with the current version in the new language. For an edited seed, the version in the record
is a version in another language, so no 3-way merge is applied, and it is handled like a file with no base as "the previously
applied version is in another language" (copy your changes into the version in the new language and record it with
--resolved, or align the unit with --overwrite and copy them from the saved copy).

It applies the units (meaningful groups) in order and prints a result for each unit. It does not ask questions. When unit names
are given as positional arguments, only those units are looked at. The files in a unit are sorted in the following order.

- Missing locally: placed. However, a file that the record says was applied and that the derived repository deleted is not
  placed again.
- The same as the current bundled version: pass. If every file in a unit passes, the unit passes (files that the derived
  repository added are not looked at).
- Only outdated (still the version in the record; without a record, still one of the past versions of any language in the
  ledger): overwritten
  with the current version. If the settings (.config/agent-harness.toml) are still the skeleton that init placed (byte for byte
  the same as the skeleton of the running version), they are likewise replaced with the current version.
- Otherwise (the derived repository edited the file): if the version in the record is the same as the current version, the
  changes are already taken in and it passes. If not, a 3-way merge is applied, and the result is written if it applies cleanly.
  The base is the version in the record, or is decided by matching the history of that path in the derived repository (the HEAD
  history, the index, and the current content) against the past versions in the ledger; its content is read from the derived
  repository's own git. A .toml file is not written if the result cannot be read as TOML even when the merge applies cleanly
  (the same table appears twice, for example). A file with no base, with conflicts, or that cannot be merged is not written but
  skipped, and its unit
  is reported as an error (the other files in the unit are applied). For a conflict, the result with conflict markers, and for a
  file with no base, the current bundled version (for a result that cannot be read as TOML, the merged result), is written under tmp/<date>-harness-seed-merge/ with the same relative path
  (the files of the derived repository are not changed; the place from the previous run is deleted and created again regardless
  of its date). A file whose version in the record (the version taken in before) cannot be read from the git of this clone, and
  that has no other base, is reported separately from "no base" as "the content of the taken version is missing".

The record of what was applied is kept in .config/agent-harness-template.toml (a tracked file: the applied units, the declined
units, and the blob name of each file). The value for a file is the blob name of the template version that the file has taken
in; the blob name of a merge result is not written. A unit enters the applied units only when all its files were applied. Files
that could not be applied are not written to the record, so they are looked at again the next time. The record is written only
when its content changes, and then version is set to the running version. The first run in a clone with no record (a derived
repository that existed before) places every missing file, because no unit has been declined. For units that are not wanted,
check the result with --check first, decline them with --decline, and then apply.

- `--decline <unit>` adds the unit to declined in the record (the unit is not placed from then on; the files of that unit are
  not written). The other units are applied as usual in the same run (to only decline, name just that unit as a positional
  argument). Declining is undone by removing the unit from declined in the record by hand, or with `--overwrite`. Even when the
  units are narrowed with positional arguments, the units named with `--decline` and `--overwrite`, and the units of the files
  named with `--resolved`, are looked at.
- `--overwrite <unit>` makes the files of the unit the same as the current bundled version. The content of an edited file is
  first saved under tmp/<date>-harness-seed-overwritten/ with the same relative path (this place is not deleted; if the same path
  already exists for the same day, that file is not written but skipped). Deleted files are placed again, and the unit is removed
  from declined. Because it discards the changes of the derived repository, the delivered permissions.allow rules do not let it
  through without confirmation (no rule that passes template is delivered).
- `--resolved <path>` is run after fixing by hand a file that cannot be applied (no base, a conflict, a previously applied
  version in another language, or a merge result that cannot be read as TOML), and records that the
  file has taken in the current bundled version. The file is not changed. The value in the record is the
  blob name of the current bundled version, not the blob name of the local content (if the local name were written, the next
  run would read the file as only outdated and overwrite it). From the next run the file passes as already taken in, and if
  the other files of the unit are also applied, the unit enters the applied units. To use it as the base of a 3-way merge with
  the next version of the template, the content of the current bundled version is written to the object store of the git of
  this clone (git hash-object -w; no ref and no working tree file is changed). Because no commit reaches this object, git gc may
  delete it, and it does not reach other clones. It is not written in a SHA-256 clone. A file whose object can no longer be read
  is reported with the next version as "the content of the taken version is missing"; fix it by hand and record it again. For a
  file that should be merged with the next version in any clone, commit the content of the current bundled version at that
  path once so that it stays in the history (for example, align it with the bundled version with `--overwrite` and commit, then
  restore the local form from the saved copy and commit). Only files that the current decisions read as one of these are accepted. Any other file, and the files of a declined unit, a unit that does not meet its condition, or a unit
  given to `--overwrite`, are usage errors (2; nothing is written).
- `--check` prints only the first part and writes nothing (neither tmp/ nor the record nor git objects; it does not change the index either). It lists the
  paths that would be staged before the note. The exit code is 1 if there are files to write, a change to the record, or files that cannot be applied. A unit
  that was decided not to be taken becomes 0 once it is declined.

After writing, apply itself stages the files it placed, overwrote and applied, the files recorded with `--resolved`, and the record that it wrote, with
`git add` naming each path (it does not commit; it does not use `git add -A` or `git add .`, and the paths are read literally. It does not touch changes
staged outside apply or edits that are not staged. Files that were skipped because they could not be applied, and the results put under tmp/, are not staged. Of the
applied files, those applied by the three-way merge and the `--resolved` files are staged whole, including the content that the derived repository edited). "Next steps" says how many files are staged. When `git add` fails
(for example, `.git/index.lock` exists), the exit code is left as the other stages decide, and the reason and the combined one-line `git add` are given for the user to run.
The seeds that `harness install` applied are staged in the same way.

The exit code is 0 if there are no files that could not be applied, and 1 if there are (the others were applied). Usage errors, and
cases that stop before applying (the harness repository, no version pin file, a record that cannot be read, the running
version differing from the pinned version), exit 2 and write nothing. If the bundle of a different version from the pinned one
were applied, applying with the pinned version next time would read it as "only outdated" and revert it, so run it from the
bootstrap (.agents/harness/bin/bootstrap template apply), or match the version with sync --to first. In a clone whose
pinned version does not have apply (before v1.2.0), it cannot be run from the bootstrap, so match the version with
sync --to. `--check` stops in the same way (the difference seen with the bundle of a different version does not match the
difference when applying with the pinned version).

The target is the clone at cwd (`config::find_root()`), and it runs only in a derived repository that has the version pin file.
`template bootstrap` and `template merge` (the forms that received the seeds from a given template checkout or URL) were
replaced by this apply.
```

### version

```text
version — lists the pinned version, the installed version, and the version of the running package

Lists the versions.

    harness version

It prints 3 lines.

- Pinned version — in a repository that has the harness installed, the github:Vaduz/agents-harness line in conf.d
  (.config/mise/conf.d/agents-harness.toml). Without conf.d, it adds that init installs the harness. The harness repository
  does not pin a version (it runs the development build).
- Installed version — the version and location of harness in the location that `mise where` returns. If it is not installed,
  the reason. In the harness repository, the development build that is running now. If that differs from the version in the
  Cargo.toml of the crate, it adds one line on how to fix it.
- Version of the running package — the version and location of the executable that is running now. In a repository that has
  the harness installed, if that is not the executable in the location of the pinned version, it adds that restart in the bootstrap form starts it again.
```

### install

```text
install — installs the pinned version with mise (skips it if already installed), points core.hooksPath of this clone, and applies the seed of the bundled template to a clone with the record (derived repositories)

Installs the pinned version with mise and applies the seeds of the bundled template.

    harness install

In a derived repository, it installs the version in conf.d (.config/mise/conf.d/agents-harness.toml) with mise (it does
nothing if that version is already installed) and prints the location and the version on one line. Whether it is installed is
judged by whether `mise where` returns a location and the harness directly under it can be started (with the github backend,
mise install fetches again for a pin with a v prefix).
The bootstrap installs the harness before starting it when it is missing, so it is usually installed by the time this runs.
When it is installed, this command also points core.hooksPath of this clone at the tracked hook directory, only under the same
conditions as the SessionStart hook, and prints one line when it does (it prints nothing when it does not; doctor item C12 gives
the reason and the steps). This lets the commits of a session pass the checks before a commit even in a clone where the harness
could not be started at the beginning of the session and the installation succeeded later.

Then it applies the seeds of the bundled template with the same judgment as `template apply`, without flags (→
docs/package.md#cli-の下位コマンド). It does not apply them in the following 3 cases; in each it prints the reason
on one line and skips.

- Inside CI (the environment variable CI or GITHUB_ACTIONS is not empty and is neither false nor 0), so that seeds are not
  written to a CI checkout.
- A clone without the record (.config/agent-harness-template.toml). install passes the delivered permissions.allow rules
  without a confirmation, so the first application to a clone without the record (which places every seed that is missing) is
  left to a person. It writes nothing and prints the summary of what applying would do, and the steps: look with
  `template apply --check`, decline the units you do not want with `--decline`, and then run `template apply`. A clone where
  init applied the seeds has the record.
- A cloud session (Claude Code on the web; the environment variable CLAUDE_CODE_REMOTE is true). There, merely running the
  install that the guard's refusal names would stage seeds that nobody asked for. It compares but writes nothing; when there
  is a difference, one line says so and how to apply it (and, for files that cannot be applied, their names and why); when there
  is none, it prints the same "no differences" line as outside the cloud.

When the running executable is not the one in the location of the pinned version, it hands over to `template apply` of the
executable in that location (so that the bundle of the pinned version is applied). When there is no difference, it prints only
the summary line. When there is something to write or a file that cannot be applied, it prints the same list, what was done,
and what to do next as `template apply`. As `template apply` does, it stages the files it wrote and the record, with `git add` naming each path
(it does not commit; when it passed to `template apply` of the executable in the location, that `template apply` stages them). In the cases where it does not apply, it writes nothing,
so it stages nothing either. It has no overwrite flag (only `template apply --overwrite` has one).

The exit code is 1 when the harness cannot be installed, when a file cannot be applied, or when it stopped before applying (the
record cannot be read, for example), and 0 otherwise (also 0 when the template was skipped). In a cloud session, it is 0 also
when a file cannot be applied or the record cannot be read (the reason is printed). In the harness repository, it neither
installs the harness nor applies the template, and only points core.hooksPath under the same conditions (in the harness
repository the bootstrap builds before starting the harness, so the bootstrap's install, which the guard lets through when it
stops because there is no build, does both the build and the pointing).

In a clone that chose Sudachi for the document search (setting `[docs] search_tokenizer = "sudachi"`), in either repository, the
dictionary is installed with mise when it is missing (the limit is 540 seconds, and it is tried even when the hook at the start of a
session remembers a failure). When it cannot be installed, one line says why and the exit code is 1. The executable holds where to
fetch it from and its checksum.
```

### git-hooks

```text
git-hooks — points the git hook location (core.hooksPath) of this clone

Points the git hook directory of this clone (core.hooksPath) at the directory that the harness tracks.

    harness git-hooks           point it (only when the conditions are met)
    harness git-hooks --check   only report whether it may be pointed

Whether it may be pointed is decided in one place, githooks (sync, init, the SessionStart hook session-start-tools, and
doctor item C12 call the same function). When the conditions are not met, it writes nothing and prints the reason and the steps.

It exits 0 even when it does not point the directory, so that this CI step does not turn red in a derived repository that
uses a tool that installs hooks (a provider). Doctor item C12 reports that the directory is not pointed. It exits 1 only when
it tried to write and could not.
```

## Checks, inspection, and hooks

### check

```text
check — checks before commit (--harness for the checks of the harness itself, --plan for the plan only)

The runner of the checks that run before a commit.

    harness check [pre-commit|all|hook] [--harness] [--plan] [--json] [-q]

What runs is [git.pre_commit] steps in .config/agent-harness.toml. This runner does not know about languages and starts the
commands written in steps through the shell as they are
(→ src/agents_harness/locales/en/docs/checks.md#the-checks-before-a-commit-do-not-know-languages). Steps in the same lane run in series in the order
written, and different lanes run in parallel. When one step in a lane fails, the later steps of that lane do not start. Only the
steps with docs_only = true run for a change to documents only. Even when steps is empty, it checks that the wiring JSON files
that go into commits (.claude/settings.json and .agents/hooks.json) can be read.
If an added line holds a value that looks like a key, the commit is stopped and no lane starts ([git.pre_commit]
key_check = false turns this off; → src/agents_harness/locales/en/docs/checks.md#the-checks-before-a-commit-do-not-know-languages).
`hook` is the form that the tracked git hook starts: pre-commit in a derived repository, and the same as --harness in the
harness repository. `--plan` prints the plan without running anything. Durations are appended to log/test/times-<mode>.jsonl.
While it runs, it prints the plan, the start of each step (▶) and the end of each step (✓ / ✗ / — and the duration), one line
each, to standard output. The end line is the line of the result: the same line is not printed again at the end, and only the
output of the failed steps follows. `-q` (also `--quiet`) prints no progress and prints only the lines of the result and the output of the failed
steps at the end. `--json` keeps standard output to the JSON of the results only, so the progress goes to standard error (`-q`
prints none).
When standard output is a terminal tall enough for the lanes, one row per lane (the running stage, the time it has taken, and the
number of finished stages) is rewritten in place every second, and the end lines stay above it as fixed lines (no start lines are
printed). Off a terminal (a git hook, a pipe), nothing is rewritten and only the start and end lines are printed.
The output of a stage (also the output of --json) is printed as it is up to 6,000 bytes. Above that, the start and the end
of standard output and of standard error are printed, with how much was left out and the file that holds the whole output of the
failed stage (log/test/output/). In CI, and when that file cannot be written, all of it is printed.
```

### doctor

```text
doctor — inspection (what is in effect and what is not)

The checker of the agent settings. It reports "is it in place" and "does it work" separately.

    harness doctor           for people (one line per item; a child is indented under the parent it depends on, and the heavier severity comes first at the same depth; each line shows a mark of the state and a word for the severity (required, high, medium, low); the form is described in main())
    harness doctor -v        also shows the skipped items, with the reason. An item in scope (neither skipped nor disabled) also shows, for each cell, the conditions that the cell checks, one line each with the mark of the result (--json does not change). `--verbose` is the same
    harness doctor --json    JSON (adds refs to jump to for each item, and parent, severity, state and the conditions that the cells check as conditions. Every item in scope has conditions; a skipped or disabled row has an empty array)
    harness doctor --local   does not make the observation that depends on the network (the Dependabot settings of the GitHub repository, and the latest run of a workflow); the checks before commit use it (it can be combined with --json)
    harness doctor --with-ai also runs the H items (they start the host agent and call AI). --with-ai=H01,H03 narrows the items

It runs with the harness executable alone. It needs none of Node, bun, Python, or mise (C31 reads mise only when it exists;
in a clone without mise, that cell is not checked).

Each item has 3 columns (the values are pass / fail / missing; a column that is not checked is null in the JSON).

    configured — there is a declaration (written in a settings file, in a readable form).
    installed  — what the declaration points to exists (a file, an interpreter, the target of a symlink).
    invocation — it was actually run and gave the expected result.

The 3 columns are separate so that "configured but not working" can be named.
A declaration alone does not make the behavior pass. Anything not run is not pass: its column is not checked.

How the column values are used:

    pass    — checked, and it was as expected.
    fail    — checked, and it differed from what was expected.
    missing — the column does not hold until the user fills in the setting, installs the tool, or places the file.
              "What to do next" is in `remediation`.
    null    — a column that doctor does not check (shown as — with -v). The reason is in `notCheckedHere` of the evidence.
              These are: things that doctor does not check by design (they would check the real code, only the inside
              of the host can tell, or a secret cannot be seen from the machine), columns that cannot be reached because another
              column of the same item is fail, and observations that depend on the network or on history (the latest
              Release cannot be fetched, the latest run on GitHub cannot be fetched, there is no record yet). It is not used to decide the state of the item.

The state of an item (the mark of the line, the word in the brackets at the end of the line, `state` of the JSON):

    implemented ✓ — in place. Every checked column is pass.
    defect      ✗ — there is a defect. A checked column is fail. Exit 1.
    partial     ? — partly in place. pass and missing columns are mixed (for example, a declared tool that is not
                    installed). Exit 1.
    missing     ○ — not in place. Every checked column is missing (the setting is empty, or the seed is absent).
    disabled    ⊘ — turned off by a setting (`[github] workflows = false` and so on). The reason is shown.
    skipped     — — out of scope because of the language guard (no package.json) or the kind of the repository, or an
                    item that calls AI (H) that was not run without --with-ai. It is not shown by default; `-v` shows it
                    with the reason.

Exit 1 if there is even one defect or partial item. Otherwise exit 0.

T03 checks by machine that each fail column has a way to fix it, each missing column has the next step, each column
that is not checked has the reason, and each disabled or skipped item has the reason (a promise is not left to prose).

In a clone right after init, the repository-specific settings (`.config/agent-harness.toml`) are all empty and no language is
present, so many items are missing or skipped. defect and partial are 0.

The item ids are `C` (checks of the agent settings themselves), `T` (consistency checks of the harness itself), and
`GH` (settings on the GitHub side), and `H` (checks that start the host agent; they run only with `--with-ai`). **The numbers have gaps, and the gaps are not filled.** When adding a check, use a free number.
They are not renumbered because the ids are named by past Issues and commits, which cannot be changed.
The document checks are split by concern: the existence of references is `C21`, notation is `T06`, and the periodic review
that does not stop commits is `T07`.
```

### guard-cases

```text
guard-cases — runs the guard case table specific to this clone (.config/agent-harness-cases.toml)

Runs the guard case table specific to the derived repository (.config/agent-harness-cases.toml).

    harness guard-cases

It runs only the 3 tables in .config/agent-harness-cases.toml of the clone.

- [[config]] — expect (allow, ask, or deny) and command. Pins down the rules that depend on the values of [guard].
- [[codex]] — the same form, for the Codex path (agent=codex).
- [[owner]] — expect, owner, command, description, and an optional config. Rules that depend on whether the session owns
  the DB; each row creates a temporary repository and decides whether to place the marker. owner is true (place the marker
  for this temporary repository), false (do not place it), or "other" (place a marker that points to another working tree).
  config is the content of .config/agent-harness.toml placed in the temporary repository; if omitted, the top-level
  owner_config is used.

The expectation is allow, ask, or deny. The commands are not run; only the decision is checked. guard is started with hook
guard of the executable that started this tool (hook guard agent=codex for the Codex rows), with cwd as the clone to judge. The
root is determined from the clone at cwd. For the [[config]] and [[codex]] rows, the inherited CLAUDE_PROJECT_DIR is removed.
For the [[owner]] rows, CLAUDE_PROJECT_DIR points to the temporary repository.

${guard.<key>} in command, config, and owner_config is replaced with the value of [guard] in .config/agent-harness.toml of
this clone (the default value if it is not written). The key is the name as written in [guard]. A string is inserted as it is,
and an array is inserted in TOML array notation (["a", "b"]). ${guard.<key>[<index>]} is one element of an array (a string;
the index starts at 0). A literal ${ is written as $${. An unknown key, an index out of range, and a type mismatch are treated
as errors in the form of the table.

The common rows of the harness (the generic table in crates/agents-harness/tests/hook_guard.rs of the harness repository) are
not run. Their correctness is held by the checks of the harness repository (→ docs/package.md#ハーネスの文書の届け方), and
the common rows assume the default settings, so they fail in a derived repository that changed the settings even when it works
correctly. Whether the generic rules take effect through the bootstrap is checked by doctor item C05.

[[config]] and [[codex]] run only when [guard] name in .config/agent-harness.toml is not empty and at least one row is written
(the same rule as the case table of the harness). Treating them as run while either is missing would falsely report that the
specific rules were checked. <N> config on the first line is the number of rows actually run; if none ran, it prints 0 and the
reason. [[owner]] rows always run because each row has its own TOML.

Exit codes.

- 0 — no mismatch. A clone without the file is also 0 (the derived repository may delete files that are copied only the first
  time), and one line says that nothing was run.
- 1 — some rows have a decision different from the expectation. Also 1 when the file is broken (unreadable as TOML, an error
  in the form of the table, an error in a substitution). Passing with 0 rows when the file cannot be read would falsely report
  that the specific rules were checked.
- 2 — arguments were given (it takes none).
```

### publish-check

```text
publish-check — stops names and addresses that must not be published from getting into commits and pushes (started by the git hooks)

publish-check — stops names and addresses that must not be published from getting into commits and pushes. The git hooks start it

    harness publish-check identity              the author and committer of the commit about to be made
    harness publish-check message <file>        the commit message, and the author and committer
    harness publish-check push <remote> <url>   for the refs on the standard input of pre-push, the commits the other side does not have yet

The content of a file that git finds to be binary, and that no attribute marks as text, is not compared (its name is). A file that an attribute marks as binary (such as `-diff`) is compared.
It checks only in a repository with the setting `[guard] private_names = true`, on a machine that has the list of names. Exit codes: 0 (not stopped), 1 (stopped), 2 (usage error).
```

### hook

```text
Usage: harness hook <name> [args...]

Hook names:
  guard
  post-format
  session-start
  session-start-tools
  session-start-remote
  session-title
  session-stop
  instructions-loaded
  message-wait
  message-stop
```

## Code checks

### lint

```text
lint — linters chosen by file extension

Runs the linters chosen by the extensions of the tracked files.

    harness lint [path...] [--json] [--max-files N] [--install]

The language guard table (src/agents_harness/locales/en/docs/languages.md#decide-linters-from-file-extensions) is the source of truth for which
linter runs on which extension. Without paths, it lints all tracked files. A missing tool does not make it fail: it prints the
command that installs the tool on one line and exits 0. It fails only when a linter reports findings. `--max-files` is the
upper limit on the number of files per run (above it, nothing runs; 0 means no limit). `--install` installs the missing tools
before running (it does nothing when `[linters] install = false`).
```

### coverage

```text
coverage — measures the tests of the languages that are present, and stops a commit whose changed lines the tests do not run

Measures the tests of the languages that are present, and stops a commit whose changed lines the tests do not run.

    harness coverage [--always] [--strict] [--install] [--parallel] [--lcov <file>]

How each language is measured is defined by the language guard table (src/agents_harness/locales/en/docs/languages.md#test-coverage).
The changed lines are the lines added by `git diff --cached`. Of those, the lines that can be counted (instrumented lines, without
test code and without files that match `[coverage] exclude`) are looked at: if the share the tests ran is below `[coverage] min_changed`,
the command exits 1 and lists the lines that were not run. If the countable changed lines are fewer than `[coverage] min_lines`, the share
is not judged. The share of the whole is only shown for reference, and no earlier value is stored. In a repository without the language,
it prints nothing. A missing tool (cargo-llvm-cov and llvm-tools) does not make it fail: it prints on one line that nothing was measured
and the command that installs the tool, and exits 0. `--always` measures even when no line changed (when this step also serves as the
test run). `--strict` exits 1 also when a tool is missing (for a CI that has the tools). `--install` installs the missing tools before
measuring (it does nothing when `[coverage] install = false`). `--lcov` does not measure, and judges by the given report.
`--parallel` is for this repository's own `check --harness`: it measures with several Rust test executables run at a time.
```

### size

```text
size — measures the code size (file size, function length, number of arguments) of the languages that are present, and stops what is over its limit

Measures the code size (the size of a file, the length of a function, the number of arguments of a function) of the languages that are present, and stops what is over its limit.

    harness size [--no-gate] [--findings <file>]

The items and their limits are `file_lines`, `function_lines` and `arguments` of `[size]` (the defaults are 300 lines, 100 lines and 7), and the limits of
a language are written in `[size.<language>]` (0 follows the common limit, and a negative number does not judge that item for the language). Which languages are
measured, and how, is decided by the table of the measurers of the languages (`languages::size::SIZES`), and it runs by itself in a repository that has the language.
In a repository without the language it prints nothing. The size of a file counts the lines without blank lines and comment lines, and a file that only holds
tests is not counted. A file that holds one semantic space and is not split passes by a path and a reason in `[size.exempt]`. A row with an empty reason, and a row whose file
is not over the limit, is missing or is not counted, is stopped as a row the table does not need.
A missing tool does not make it fail: it prints one line saying what was not measured, and exits 0. It exits 1 when something is over its limit, when the table has a row it does not
need, or when the measuring failed. `--no-gate` lists everything, exempt files too, and exits 0. `--findings` does not measure: it judges the given JSON (an array in the form the
measurers hand over) by the limits of each language.
```

### ts-syntax

```text
ts-syntax — whether the bundled TypeScript parses

Checks only that the bundled TypeScript parses.

    harness ts-syntax [path...] [--json]

It checks syntax only, not types or style (those belong to the typecheck and lint of the derived repository). It only passes
the source to the bun transpiler, so it needs neither the network nor bun install. Without bun, it prints one line and exits 0.
It fails only when bun is present and the syntax is broken (the reason is in
src/agents_harness/locales/en/docs/languages.md#do-not-put-packagejson-at-the-root).
```

### exports

```text
exports — unused value exports (Node)

Finds exports that are not imported from anywhere.

harness exports             # = bun run check:exports (exit 1 if there is even one value)
harness exports --list      # list them one by one
harness exports --no-fail   # report only and exit 0 (when you want to see the list of types)

Arguments (in a derived repository, run it from the entry point `.agents/harness/bin/bootstrap`):
--roots a,b              directories to scan (default: all tracked files)
--next-dirs web,admin    directories of Next.js apps. The names of the conventions under them (GET, metadata, dynamic and so on) are not counted
--pages-functions-dir f  directory of Cloudflare Pages Functions. `onRequest*` is not counted
--allow path:name=reason allow an export that is looked up through a string. A reason is required. It can be repeated

Register the arguments as a command in exports of `[node.commands]` in `.config/agent-harness.toml`
(example: `exports = ".agents/harness/bin/bootstrap exports --next-dirs web,admin"`). If it is registered,
`harness exports` and doctor run that command. A `harness exports` called from inside the registered command runs this bundled checker.

To include it in the pre-commit checks, add `harness exports` to `[git.pre_commit] steps` in `.config/agent-harness.toml`.
Only values fail; types and unknown kinds are only reported (types are passed structurally, so they are not imported).

The decision logic is in the children of `src/agents_harness/code/exportGraph.ts` (covered by unit tests). The scan is
`src/agents_harness/code/repoScan.ts`.
The comparison of tools (agreement rate and speed against knip and eslint-plugin-import-x) is in the agents-harness decision record languages, "未使用 export の検査は import の辺で見て、テストからの利用も数える".
```

### cycles

```text
cycles — circular references between parent and child (Node)

Finds two-way imports between a parent `<name>.ts` and its child `<name>/<semantic area>.ts`.

harness cycles        # = bun run check:cycles (exit 1 if there is even one pair)

Arguments (in a derived repository, run it from the entry point `.agents/harness/bin/bootstrap`):
--roots a,b        directories to scan (default: all tracked files)

Register the arguments as a command in cycles of `[node.commands]` in `.config/agent-harness.toml`
(example: `cycles = ".agents/harness/bin/bootstrap cycles --roots src"`). If it is registered,
`harness cycles` and doctor run that command. A `harness cycles` called from inside the registered command runs this bundled checker.

To include it in the pre-commit checks, add it to `[git.pre_commit] steps` in `.config/agent-harness.toml`. It needs the
import graph of all files, so it cannot be an eslint rule (the same reason as `check:exports`).

The decision logic is in `src/agents_harness/code/moduleCycles.ts` (covered by unit tests; why it fails is also there).
This file only calls the scan and reports.
```

### mocks

```text
mocks — mocks that no longer take effect (Node)

Checks that the names returned by a `vi.mock` factory exist in the module it mocks.

harness mocks        # = bun run check:mocks (exit 1 if there is even one)

Arguments (in a derived repository, run it from the entry point `.agents/harness/bin/bootstrap`):
--roots a,b        directories to scan (default: all tracked files)

Register the arguments as a command in mocks of `[node.commands]` in `.config/agent-harness.toml`
(example: `mocks = ".agents/harness/bin/bootstrap mocks --roots src"`). If it is registered,
`harness mocks` and doctor run that command. A `harness mocks` called from inside the registered command runs this bundled checker.

To include it in the pre-commit checks, add it to `[git.pre_commit] steps` in `.config/agent-harness.toml`.
When a split moves a function to another module, the mock may only stop taking effect without failing,
and then `npm test` stays green while only the verification is lost (→ `src/agents_harness/code/mockTargets.ts`).

The decision logic is in `src/agents_harness/code/mockTargets.ts` (covered by unit tests). The scan and the resolution
share `src/agents_harness/code/repoScan.ts` with `check:exports` / `check:cycles`.
```

### deps

```text
deps — undeclared dependencies (Node)

Finds imports that are not declared (phantom dependencies).

harness deps        # = bun run check:deps

Arguments (in a derived repository, run it from the entry point `.agents/harness/bin/bootstrap`):
--roots a,b        directories to scan (default: all tracked files)
--provided name    do not count the name of a virtual module that the bundler resolves as an undeclared import. It can be repeated

Register the arguments as a command in deps of `[node.commands]` in `.config/agent-harness.toml`
(example: `deps = ".agents/harness/bin/bootstrap deps --provided my-virtual-module"`). If it is registered,
`harness deps` and doctor run that command. A `harness deps` called from inside the registered command runs this bundled checker.

A missing declaration is caught by none of lint, test, or type checking. It passes as long as the package exists
transitively in the local node_modules, and breaks the moment the dependencies of the package that provides it change
(Example: `@next/eslint-plugin-next` was imported without being declared, and lint stopped the moment the provider was removed).

The decision logic is in phantomDeps.ts (covered by unit tests). This file does only I/O.
```

## Documents

### docs

```text
docs — existence of the paths, links, and headings in the documents

Checks that the destinations of links in documents exist
(→ src/agents_harness/locales/en/docs/documentation.md#agentsmd-holds-only-a-table-of-contents).

    harness docs            check all tracked .md files
    harness docs <doc>.md   check only the given file
    harness docs --json     machine-readable output

It runs with the harness executable alone and needs no tools for the languages of the target repository. This keeps the
premise that the core does not depend on languages (the same reason as the runner of the checks before a commit
→ src/agents_harness/locales/en/docs/languages.md#language-guard).

It checks 10 things.

0. **File paths inside backquotes exist** (mentions that are not links).
   Matching is an **exact match relative to the repository root** by default (it can be relaxed with
   `[docs] allow_suffix_match`). Paths that need not exist go into `[docs.path_placeholders]` with a path and a reason.
   **It is applied to two things, documents and code *comments* (⑥)**, and both go through the same judgment
   (`judge_paths`). Code bodies are not checked (it would pick up method calls and template literals).
1. **The file that a link points to exists.** It is resolved relative to the directory of the referring file.
2. **The heading after `#` exists.** It is matched with GitHub-compatible slugs, and close candidates are shown on a mismatch
   (candidates are required because Japanese slugs are hard to build by hand).
3. **Links to `.md` files have `#`** (`[docs] require_anchor`).
   Pointing to a whole file makes "where it is written" vague.
   Not targeted: external URLs, `mailto:`, and anything other than `.md` (sources and settings have no headings).
4. **References from code to documents** (③). They are written in the form `<document>#<heading>`, and the existence of the
   document and the heading is checked. They are resolved **relative to the repository root** (unlike the relative
   resolution in ②).
   The extensions of the scanned sources are `[docs] code_extensions`.
   **The existence check applies to the whole source text, and the anchor requirement applies only to comments**
   (→ src/agents_harness/locales/en/docs/documentation.md#matching-is-exact-by-default).
   References to the entry files (`[docs] index` and `README.md` at the root) do not need an anchor (`entry_points`). On the
   link side (②), a heading is still required for the entry files.
5. **References to documents that do not exist.** A token that looks like a `.md` file fails if it does not exist and is not
   in `[docs.path_placeholders]`. This closes the gap left by ③ applying only to known document names.
   Matching is relaxed in the same way as ① (`[docs] allow_suffix_match`).
6. **How external ADRs are written** (`[docs] require_adr_qualifier`). If `ADR NNNN` in a comment has a number that is not in
   `docs/adr/`, it is written as `<repository name>'s ADR NNNN` (in Japanese, `<リポジトリ名> の ADR NNNN`).
7. **Coverage of the table of contents** (`[docs] require_index_coverage`). Every heading of the .md files directly under
   `[docs] roots` is pointed to from the table of contents (the file that `[docs] index` points to). If any is missed, the
   table of contents loses its purpose. ADRs are not targeted (the list is held by the README of `docs/adr/`). That the README
   lists all of them is checked on the side of the ADR conventions (`check_adr_status`).
8. **The label of a link names its destination.** If the label has the form `<destination name> / <heading>`, the name must
   identify the destination uniquely (an H1, a path relative to the repository root, a file name, a skill name, or
   `ADR NNNN`), and the heading must be the same as the heading that the anchor points to. Even when the destination is
   correct, the label may claim another document, and ② and ③ cannot notice that
   (→ src/agents_harness/locales/en/docs/documentation.md#write-links-with-the-file-and-the-heading).
   Labels not in the form `A / B` are not targeted. It applies only to the notation that has a convention.
9. **The file that is named for a name defines it** (Rust). For a naming in the form `<file> の `<name>`` (in English,
   `<name>` in/of `<file>`), the named `.rs` file must have a definition of the name (`fn`, `struct`, `enum`, `const`,
   `static`, `type`, `trait`, `mod`, `union`, `macro_rules!`, and a field or a binding, `name:` and `name =`). Moving a name
   to another file is not caught elsewhere: ① only checks that the named file exists, and the identifiers of the periodic
   audit pass if the name is anywhere in the source. It is applied to documents, code comments (in a language listed in
   `[docs] code_extensions`), and config files, and both forms are taken even when broken across lines. `A::b` and `b()`
   look for `b`. A path from the crate root such as `crate::a::b()` names something the file calls, so it is checked that
   the name appears as a word. On a failure, the places (up to three) where other tracked `.rs` files define the name now are
   shown. Counted as out of scope: a file that is not tracked (① reports whether it exists), a file other than `.rs` (the
   shape of a definition differs per language, and a language with no row in the table is not checked), a word that is not
   a name such as `[size]`, and a reserved word (a phrase that points at the list of module declarations in main.rs). The
   number out of scope is shown as `names` on the summary line.

**ADR numbers do not collide** (the reason is `adr-duplicate-number`). If two or more ADRs in the ADR location of the settings
(`[docs] adr_dir`) have a file name that starts with the same 4-digit number and `-`, it fails once for each number, naming every
path. What is counted is the files that `git ls-files` lists (tracked files and files added with `git add -N`); an untracked file is
not counted (it is not in any commit yet). The ADRs excluded by `[docs.exempt]` and `[docs.exempt_dirs]` and the README of the list
are not counted. Taking the number with `harness adr-next` does not prevent an ADR made without going through the reservation, an
ADR made on another machine, or a collision that arises after a rebase, so this check is the last stop. It looks at the repository as
a whole, so it is not run when documents are named. How to fix: renumber the one that came in later with a number taken again by
`harness adr-next <slug>` (fix the file name, the heading, the back links, and the list too).

**References to deleted locations (①②③⑤ and inside settings files) are not required to exist.** The trigger is a fact of the
clone, not a setting, and while the location remains the requirement does not change, so renaming a file inside it still fails
as before. The number of excluded references is shown on the summary line (skipping silently would hide whether the rule is in
effect). There are 4 sources.

- The locations of language tools that are not in this clone. The source of truth for the list is `PLACES` in
  crates/agents-harness/src/languages/node.rs of agents-harness
  (→ src/agents_harness/locales/en/docs/languages.md#write-the-locations-of-tools-assuming-that-they-will-be-deleted).
- The `seed` files that the harness repository does not have. The source of truth for the list is the paths of the units in
  `src/agents_harness/harness-template.toml` (the decision is `deleted_seed` in crates/agents-harness/src/delivery/tree.rs of
  agents-harness). The documents and code of the harness name paths inside a `seed`, but the harness repository does not have
  the `seed` at that path (it keeps the content in the bundle location under the name with `.seed` appended). The ledger exists
  only in the harness repository, so this has no effect in other clones.
- The `seed` files of the units this clone does not take. A `seed` of one unit may point to a file that only another unit places,
  and a clone that declined that unit does not have the file. It takes effect only in derived repositories: of the `seed` files of the
  units declined in the record (`.config/agent-harness-template.toml`) and of the units whose condition for applying is not met (a
  README at the root, no language), those that the clone does not have are excluded (the decision is `places` in
  crates/agents-harness/src/agents/template/withheld.rs of agents-harness). A file the clone placed itself, and a file placed by a
  unit the clone does take and then deleted, are not excluded and still fail as before.
- The locations that the harness had in an earlier form and no longer has. The source of truth for the list is `RETIRED_PLACES` in
  crates/agents-harness/src/delivery/retired.rs of agents-harness, and it takes effect only in derived repositories (the decision
  is `retired_places` in crates/agents-harness/src/delivery/tree.rs as well). ADRs and other files written in derived repositories
  in the earlier form name these locations in the form of that time. For references written as
  a file name only, when `[docs] allow_suffix_match` is true, only those that match the end of a file that existed in that
  location (`RETIRED_FILES`) are excluded.

The target is **all tracked .md files minus `[docs.exempt]`**. If a list were kept and files added to it, a file that someone
forgot to add would silently drop out of the check instead of failing (the repository this came from missed one ADR that way).

Files excluded by `[docs.exempt]` and `[docs.exempt_dirs]` drop out not only of the checks of .md files but also of the
checks of references inside the comments of code and config files (nonexistent `.md`, ADR numbers, and named names) and of
the ADR checks (the status, the match with the list, back links from referrers, and collisions of numbers). When only the file of the list is
excluded, only the match with the list drops out.

**In a derived repository, the delivered files (`delivered` in the version pin file) are not looked inside.**
The same applies to documents, code comments, and settings comments; as destinations of references, they exist as before. The
number of excluded files is shown on the summary line (the decision is `delivered_files` in
crates/agents-harness/src/delivery/tree.rs of agents-harness).

**No check looks inside fences.** Fences are used for examples of notation and commands, so the links and paths there are not
"references of this repository" (in the repository this came from, the ADR that explains this convention failed on its own
examples). Heading extraction does not look inside them either (a `# comment` in a bash example would be mistaken for a
heading).

**Inline code is treated oppositely by ① and ②.** ② (links) does not look at it, because it is an example of notation.
① (paths) looks at it, because **that is where the paths are**.
```

### markup

```text
markup — notation of the documents

A check that limits the notation in documents to 6 kinds
(→ src/agents_harness/locales/en/docs/documentation.md#only-6-kinds-of-markup-are-allowed).

    harness markup            check all tracked .md files
    harness markup <doc>.md   check only the given file
    harness markup --json     machine-readable output

It runs with the harness executable alone (for the same reason as the check that references exist, `harness docs`
→ src/agents_harness/locales/en/docs/languages.md#language-guard).

The 6 allowed kinds are headings (`#` / `##` / `###`), lists, numbered lists, inline code, code blocks, and links. The readers
are agents, so tables, ASCII-art directory trees, bold text, and icons only consume tokens and have no effect.

The target is **all tracked .md files minus `[docs.markup_exempt]` and `[docs.markup_exempt_dirs]`**. Everything is included by
default to prevent a new .md file from silently dropping out of the check because someone forgot to register it (the same form
as `[docs.exempt]` of the check that references exist).
`tmp/` is not tracked, so it is not included at the `git ls-files` stage.

An exclusion per file drops all the notation checks for that file. To let through only the symbols that are content, such as
units, add them to `markup_allow_symbols` in `[docs]`. That affects only the symbol rule, and the other rules for the same file
remain.

The text that the rules are applied to is made in 3 versions. Mixing them up causes false positives.

1. Blank out the frontmatter (keeping the line numbers). The `SKILL.md` of a skill must have a frontmatter enclosed in `---`, so
   the `---` delimiters must not be flagged as horizontal rules.
2. A version with only the fences blanked out (inline code kept) → used for the checks on the form at the start of a line.
   If inline code is blanked out too, code at the start of a wrapped continuation line turns into spaces and looks like
   "a `+` at the start of the line", that is, a list marker.
3. A version with both the fences and inline code blanked out → used for the checks on headings, tables, and inline notation.
   Without that, `admin/app/**` looks like bold text, and `<web|admin>` looks like a table.
```

### terms

```text
terms — old terms in the documents (--staged checks only the .md files going into the commit)

A check that stops old terms in documents
(→ src/agents_harness/locales/en/docs/documentation.md#keep-the-source-of-the-terms-in-termsmd).

    harness terms                check all tracked .md files
    harness terms <doc>.md...    check only the given files
    harness terms --staged       check only the .md files going into the commit
    harness terms --json         machine-readable output

It runs with the harness executable alone (for the same reason as the check that references exist, `harness docs`
→ src/agents_harness/locales/en/docs/languages.md#language-guard).

The list of words is read from the list under the terms section of the bundled source of truth for the terms
(→ src/agents_harness/locales/en/docs/terms.md#terms). There is no other copy. If a word of "not to use" of an item appears in
prose, the check fails and adds the word to use.

It looks only at prose. The inside of frontmatter, code blocks, and inline code is not looked at (the same boundary as
the notation check `harness markup`). A word is matched as a complete substring of the line. A word that is part of
another word is not put in the words not to use (`上げ` is part of `立ち上げ`, so it is not put in).

The words looked for are, in the harness repository, all the words of "not to use". In a derived repository, only the
words of "also checked in derived repositories" (the words limited to the harness's meaning; words that may have another
meaning in a derived repository are not looked for).

There are 3 ways to choose the targets.

1. No argument and no `--staged`: **all tracked .md files minus `[docs.exempt]`, `[docs.exempt_dirs]`,
   `[docs.terms_exempt_dirs]` and the delivered files**. The documents for humans (the ones in `[docs.markup_exempt]`)
   are looked at too. That exclusion is for notation, and terms matter most in documents for humans.
2. Arguments: only the named .md files. They do not go through the exclusion tables (naming is intent).
3. `--staged`: the .md files going into the commit (added, modified, renamed) that are among the targets of 1. Write
   `harness terms --staged` in the steps of the pre-commit checks (the command of a step is started by the shell as it
   is, and there is no substitution that passes file names). If no .md is going into the commit, nothing is looked at and
   it passes. This is a form that does not stop a commit that does not touch an old term left in a derived repository
   (including the commit of an automatic upgrade).

A word is excluded by `[docs.terms_exempt]` (word → reason). **A word cannot be added without writing a reason** (an
empty reason is not regarded as a declaration, and the word is checked). A document that keeps old terms as history
(such as decision records) is excluded by `[docs.terms_exempt_dirs]` (a prefix ending with `/` → reason).

It is on the side that stops. There is no key to switch it (`[docs] enabled = false` applies to all the document checks).
```

### claims

```text
claims — leftover identifiers and the list of countable claims

A periodic review that lists the identifiers and the countable claims in documents
(→ src/agents_harness/locales/en/docs/documentation.md#of-the-periodic-review-only-identifiers-block-a-commit).

    harness claims            the identifier side stops the commit
    harness claims <doc>.md   look at that .md file only
    harness claims --no-gate  only print the lists
    harness claims --json     machine-readable (always exit 0)

**The two lists differ in nature, so only the first one stops a commit.**

- The identifier side stops the commit. If even one identifier appears that is not in the declarations with reasons
  (`[docs.identifier_placeholders]`), it exits 1. The noise is finite and every item gets a reason (names of other products,
  POSIX constants, function names in examples). If an item appears for which no reason can be written, it is a real leftover.
- The countable-claim side does not stop the commit. The source of N differs from claim to claim and cannot be matched by a
  machine, so a count does not make it fail
  (→ src/agents_harness/locales/en/docs/documentation.md#of-the-periodic-review-only-identifiers-block-a-commit).

Stopping is **the default**, and opting out is explicit (`--no-gate`). It avoids a form that silently passes when someone
forgets to add a flag. `--json` has machine readers (doctor and the case tables), so it always exits 0 and reports on stderr
that it does not stop.

It outputs two lists.

1. Identifiers that do not exist in the sources. Tokens inside backquotes that never appear anywhere in the sources (leftovers
   of renames and removals). The source extensions used for matching are `[docs] identifier_source_extensions`. The tool
   assumes that items to ignore will appear: names of other products, POSIX constants, and function names in examples keep
   appearing every time.
2. Countable claims. Claims that come with a number, such as `3 表` or `5 フェーズ`, listed with their positions.
   **They are not matched by a machine.** The source of N differs from claim to claim, so false positives would outweigh
   the gain. They are listed as an entry point for a person to count again. The unit words are `[docs] count_units`; when that
   is empty, nothing is listed.

Broken references to file paths are checked by ① of the check that references exist (`harness docs`), so they are not handled
here. The target documents are the set shared by the 4 checks (tracked .md files minus the `[docs.exempt]` family), minus the
exclusions of this tool only (the `[docs.claims_exempt]` family). It does not keep a separate list (the repository this came
from listed only 3 documents here, so it never looked at the leftovers in the documents for each area).
```

### drift

```text
drift — co-change drift between a section and the code it refers to

Co-change drift between a section of a document and the code that the section references. It outputs **candidates in the
order to reread**.

    harness drift [--min 20] [--top 25]

What it outputs is not the sections that have rotted but a ranking of **the sections that had the most chances to rot**. It
counts the commits that touched code referenced by a section without also fixing the document that contains the section. The
reader decides what to act on.

It is not part of the checks before a commit. It is not a tool that stops on a count but an entry point for periodic reading
(→ src/agents_harness/locales/en/docs/documentation.md#of-the-periodic-review-only-identifiers-block-a-commit).

How to read it.

- **Look at absolute counts, not rates.** When documents are fixed in separate commits, the rate stays at 100%.
- Data and generated files are not counted. Mixing in files whose content changes every day keeps the sections that describe
  policy at the top and breaks the ranking. The target extensions are `[docs] drift_extensions`.
- Sections that reference more paths rank higher. They also have a larger area that can break, so this is mostly reasonable.
- ADRs are not included. They are records of decisions, and a decision is changed by adding a new record instead of rewriting
  the old one, so reporting "the code changed N times" leads to no action and only dilutes the ranking.

Measuring by "the difference in last-modified dates" is not adopted. Comparing the last modification of a section with that of
the code **becomes useless right after the documents are rewritten together** (every section gets that date). What it can
measure is "the day the text was touched", not "the day the claim was verified". Co-change looks at the whole history, so it is
not affected by this.
```

### doc-search

```text
doc-search — searches the sections of the documents for the terms of a query

Prints the sections of the tracked documents that hold terms of the query, the best first. Use it to find a past decision or rule without knowing its wording.

    harness doc-search <words>...                      search everything
    harness doc-search --path docs/decisions <words>... print only the sections of that file or directory (may be repeated)
    harness doc-search --limit 3 <words>...            the number to print (10 by default)
    harness doc-search --json <words>...               the machine-readable form
    harness doc-search -- <words>...                   search for words that start with `-` (everything after `--` is words)

What is searched is every tracked .md of this repository (the content of the working tree; symlinks are left out). Paths that
start with a prefix of the setting `[docs] search_exclude` are left out (tmp/ by default). Delivered documents and ADRs are
included when they are tracked.

The unit is a heading (of any level) up to the next heading. The output of one hit is `path:start-end  heading` and the line
that holds the most terms of the query; the body is not printed. To read on, read that range of lines of the path. `--json` is
an array of path, start, end, heading and line.

A term is a run of letters, digits and `_` of the scripts that put spaces between words (Latin, Greek, Cyrillic and so on),
in lower case. A run of other characters (kana, kanji, hangul, Thai and so on, and symbols) is taken 2 neighbouring characters
at a time, so a single kana or kanji cannot be searched. The order is by BM25, and with `--path` the statistics are still of
everything searched.
There is no stored index: it is built at every run. The text of the documents is not sent off the machine.

In a clone with the setting `[docs] search_tokenizer = "sudachi"`, Japanese text is split into content words by the morphological
analysis of Sudachi instead of 2 characters at a time. doc-search does not fetch the dictionary (`harness install` and the hook
at the start of a session do). When the dictionary is absent or cannot be loaded, one line on standard error says so and the
search uses the way above.

The exit code is 0 (searched, also when nothing matched), 1 (the tracked files cannot be listed, or no document to search is
under `--path`) or 2 (usage error).
```

### adr-next

```text
adr-next — takes the next ADR number

Takes the next ADR number without duplicates across sessions (C23).

    harness adr-next <slug>     reserve a number and print <directory>/0005-<slug>.md
    harness adr-next --list     show the numbers reserved now
    harness adr-next --release 0005   return a number that was not used

Why it is needed: if each session decides "the next free number" by looking at `docs/adr/`, sessions running at the same time
take the same number. Looking at the directory does not show the numbers that another session has not committed yet (in the
repository this came from, two ADRs with the same number were actually created).

Reservations are kept in the temporary directory of the OS, and all clones look at the same place (the numbers form one
sequence for the whole project, so separating them per clone would be meaningless). The directory name is made from the first
12 characters of the SHA of **the first commit of the repository** (`git rev-list --max-parents=0 HEAD`; the smallest one if
there are several) and the first 12 characters of the sha256 of **the identity of origin** (`adr-numbers-<SHA>-<origin>`). The identity of origin is `git remote get-url origin` (the value with insteadOf expanded) with the
scheme, the user name and credentials, and the port removed, the scp form (`host:path`) rewritten to `host/path`, the trailing
`/` and `.git` removed, and the result lowercased. Clones of the same repository get the same place regardless of the directory
name of the clone or the form of the URL (ssh or https). Repositories with the same first commit but a different origin (a
repository made from a template, a fork, a mirror) get different places, and so does a clone whose first commit changed because
its history was rewritten. Previously the name was made from the first commit only, so a template and the repositories made from
it shared one sequence of numbers. The previous place (`adr-numbers-<SHA>`) is not read.

If origin is a local path (including `file://`), the origin of that repository is followed (up to a depth of 8). If the
repository reached has no origin, the absolute path of its common git directory is used instead of the URL. A clone without
origin and a clone cloned from it get the same place. Only a clone with no commit (before the first commit) makes the name from
the directory name.

A reservation is created in `x` mode (a creation that fails if the file already exists), so when two processes come at the same
moment, only one of them wins. Reservations are not deleted. A number that was not used may be returned with `--release` or left
as a gap (numbers are assigned in order and carry no meaning). Even if the temporary directory disappears, it continues from the
largest ADR number on disk, so nothing breaks.

The next number also continues from the largest ADR number on **the default branch of origin** (what `refs/remotes/origin/HEAD`
points at; if there is none, `origin/main`, then `origin/master`), in addition to the largest on disk and the largest in the
reservations. A number that another clone committed and pushed is not on disk until this clone pulls, and the reservations may not
show it when they were made in another temporary directory (a session with a different `TMPDIR`) or were cleaned up. What is read
is the remote-tracking ref last fetched; nothing is communicated (run `git fetch` first if it is old). A file name whose part after
the number is not in the form of a slug (what `harness docs` counts as an ADR) does not get its number taken again. A collision
of numbers from an ADR made without going through this reservation, an ADR made on another machine, or a number that arises after
a rebase is stopped by the check of `harness docs`.

The ADR directory is `[docs] adr_dir` in the config (default `docs/adr/`). `--dir` overrides the config.
```

### link-inventory

```text
link-inventory — the ledger of links between documents (used by the doc-link-audit skill)

Traverses the `.md` links breadth-first from the table of contents as the root and writes a ledger with one line per link, as
TSV.

    harness link-inventory <output.tsv> [repository root]

The default root is the working directory at run time. **Do not fix it to an absolute path.**
If it is fixed, every clone reads the clone of the person who wrote it, so the check "rebuild it in your own clone and
confirm that it matches the ledger" always matches and becomes meaningless.

The entry point of the semantic audit of links between documents
(→ src/agents_harness/locales/en/skills/doc-link-audit/SKILL.md#semantic-audit-of-links-between-documents).
This tool only builds the ledger and does not judge.

**It collects links differently from the check that references exist (`harness docs`).** That check does not look inside
fences and inline code, but this tool does. The ledger is a complete survey of "things in the form of a link", and it keeps
examples inside code blocks as lines too (the audit judges them as `例示`, an example).
Not creating omissions at the ledger stage makes the counts agree later.

The columns are `id` / `depth` / `src` / `line` / `target` / `anchor` / `nth` / `text`.

- `depth` is the distance from the root. `text` is the display text of the link (whitespace collapsed to one space).
- `nth` is the position at which the same `(target, anchor, text)` appears in the file.
- `line` is not used as a key. It shifts as soon as someone adds a line.
- `(src, target, anchor, text)` is not a key either. The same combination appears many times in one file.
  It becomes unique when `nth` is included.
- `id` is assigned in order, so the numbers move when the ledger is rebuilt. Records do not rely on `id` alone.
```

### link-sweep

```text
link-sweep — sweeps the forms in the ledger that can be judged by machine (used by the doc-link-audit skill)

Sweeps the forms in the ledger that a machine can judge. Run this before reading by hand, to reduce the manual work.

    harness link-sweep <ledger.tsv> [repository root]

The ledger is made by `harness link-inventory`.
This is the second stage of the semantic audit of links between documents
(→ src/agents_harness/locales/en/skills/doc-link-audit/SKILL.md#semantic-audit-of-links-between-documents).

It looks only at whether "what the display text claims to be" matches "the destination". Whether the content of the
destination agrees with the claim of the source cannot be checked by a machine. A person reads that part.

It sweeps 5 forms. A to C are judgments, and D and E are **not judgments but a sorting of candidates to read**.

4 forms that fail although they are correct are excluded. **Before changing an exclusion condition, first confirm that a
deliberately broken case fails** (rewriting one line of `text` in the ledger is enough to try it). Each form was excluded after
it actually produced false positives in a derived repository.

- A claim where text follows the number (the form `ADR NNNN の次`, "after ADR NNNN"). Form B is limited to the number alone.
- A claim that uses only part of a heading or omits the number. Readers are not confused by it, so it is excluded from form C.
- Mistaking the title of a file for an addendum section. That would pick up every link to a document whose title contains
  `更新` (update). Excluding the first heading (= the title), it narrows to the words that claim to be an addendum.
- Mistaking the side that **replaced** for the side that **was replaced**. It first drops the section that says "replaces …"
  and then looks for the withdrawal words. Without dropping it, the active side gets mixed into the candidates.
```

## Agent sessions

### start

```text
start — the launcher that starts the Organizer and the Workers

The launcher that starts the Organizer and the Workers with one command.

    harness start [extra arguments to tmuxp load]
    harness start --web     add a ttyd window that operates the tmux session from a browser
    harness start --check   list what it would do and do nothing
    harness start --help    print this description and do nothing

The clone where the command runs is the Organizer, and the directories with the same name and a number (`<name>2` ...) are
treated as the clones of the Workers. Missing clones are prepared from origin before starting
(→ src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started). Arguments are parsed before the clones are prepared, and `--check`
writes nothing: it prints the clones it would prepare and the panes it would start, and exits. Before anything is created, a launch checks that tmux and tmuxp are on PATH, and if not it prints how to install them and exits with 1 (`--check` does not look). If any clone lacks a role
prompt, it does not start tmux. An existing clone that lacks the wiring (`.claude/settings.json` and the links of the hosts) is treated the same way. When a `.gitignore` ignores the harness's wiring (an ignored file does not reach the other clones), it also stops without making a Worker clone and without starting tmux (`--check` too). When the harness's files (the delivered files, the seeds, and the files that name the pin and the settings) are not committed (after `harness init`, before the commit), those that are not in HEAD are copied into the Worker clones this run makes (and written to `.git/info/exclude`; clones that already exist are not touched), and as long as any such file differs from HEAD a warning is printed every time (start commits and pushes nothing).

In a repository where `harness init` has not been run (no layout, no version pin, and no directory of delivered files), typing it on a terminal asks whether to run `harness init`, and a yes runs it and goes on. Without a terminal, on a no, and with `--check`, it says what to type and stops. A repository that has been initialized and only lacks the layout is told to type `harness sync`, and stops. It does not launch from the bundled layout alone (that would be an Organizer without a role prompt and without the guard wiring). Even when init ends with exit code 1, it goes on and starts if what the launch needs (the layout, the role prompts and the wiring) is in place.

Before a Worker's pane is opened, the files of `worker_copy_files` in `[launch]` of the settings (`.env` by default) are copied from the Organizer's clone to the Worker's clone (a file is not copied when git does not ignore its destination; `--check` only prints the plan, and never a value).

`--web` adds to the session of the repository a window `web` that runs ttyd (a tool that opens a terminal in a browser), and ttyd attaches to that session (when the session already exists, the window is added if it is missing). ttyd listens only on the loopback address `127.0.0.1` (the port is `web_port` in `[launch]` of the settings, 7681 by default; if it is used, the launcher prints the reason and stops), allows input from the browser, and refuses a WebSocket from another origin. A client attached from the browser does not decide the size of a window. If ttyd is not installed, the version the harness decided on is installed with mise (no mise setting is written). The route to open it from another terminal (`tailscale serve`) is not set. `--check` only prints the window to add, the command line, and whether ttyd would be installed; it installs nothing.

Right after a WSL distribution boots, while the boot-time cleanup of `/tmp` is running, it waits for the cleanup to end before starting, so that the tmux socket is not removed (it says on the terminal that it is waiting, and it goes on after a time limit; `--check` does not wait and only says so).

The layout is held by `.agents/harness/tmuxp.yaml` (`src/agents_harness/tmuxp.yaml` in the harness repository), and the repository's own `.config/tmuxp.yaml` is read instead if it has one. This tool only passes values to it through environment variables. The extra
arguments for each role are read from `[launch]` in the settings (organizer_flags / worker_flags; for Codex,
codex_organizer_flags / codex_worker_flags).
```

### stop

```text
stop — ends the agents of the repository's tmux session gently, then closes the session (--force goes past a busy agent and uncommitted work. --check to only look)

Ends the agents of the tmux session of the repository gently, and then closes the session. The pair of `harness start`.

    harness stop [-L <name> | -S <path>]   end the whole session (the windows of the Organizer, the Workers, the watch and the web) and close it
    harness stop --force                   end it past an agent that is busy or waiting, and a clone with uncommitted changes or commits that are on no remote
    harness stop --check                   print what it would do and do nothing
    harness stop --help                    print this description and do nothing

It ends, from a terminal or from the Organizer's pane, the session that `harness start` builds for the clone where the command runs (the session_name of the layout). `-L` and `-S` are the same as for `start` and select the tmux server (without them, the server `TMUX` names or the default server).
When an agent is busy or waiting, or a clone has changes that are not committed or commits that are on no remote, it prints the panes and the reasons and does nothing (the same judgement as `harness workers remove`, also with `--check`). `--force` goes past them, and the changes stay in the clone.
The agents are ended by sending each of them Escape and Ctrl-C (the same for Claude and Codex; the conversation record is written as the turns go, and the conversation continues with `claude --resume` or `codex resume` after the next `harness start`), and waiting up to 30 seconds.
If an agent still does not end, nothing is killed: the session is left, the reason is printed, and the exit code is 1. When all of them have ended, the session is closed (the watch and web windows with it). Typed in the Organizer's pane, it ends the others first, then hands
this pane to the tmux server to end it and close the session last (the same way `harness restart` hands over). With no session, it does nothing, prints the reason, and ends with 1. The clones are not removed, and the shared daemon of Codex is not touched
(→ src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started).
```

### restart

```text
restart — a session restarts itself in its own pane (--resume or --new. --check to only look. --status to check whether it was restarted by harness restart. An Organizer restarts a Worker pane with --pane or --worker)

An Organizer / Worker session starts itself again in its own pane.

    harness restart --resume   start again, continuing the current conversation
    harness restart --new      start again fresh, with the role prompt only
    harness restart --resume --check   only print what it would do, and do nothing
    harness restart --status   check whether this session was started again by harness restart
    harness restart --pane <pane id> --resume   the Organizer starts the pane of a Worker again
    harness restart --worker <number> --new     the same (names the Worker by the number of its clone)
    harness restart --worker <number> --closed  after the Organizer closes an Issue, renew the conversation in the pane of the Worker
                                                   that was assigned to it ([harness] worker_on_close in the settings: auto starts
                                                   the pane again when the CLI version is behind the installed one and sends /clear when it is not, clear always sends /clear,
                                                   restart always starts the pane again, none does nothing; the default is auto)
    harness restart --resume --from-config   drop the flags of the argv and build them from the committed [launch], continuing the conversation
    harness restart --role <organizer|worker> --resume   give the role of a pane started by hand (without AGENT_ROLE; --new works too)

Run it from inside the session (Bash). For its own pane and for --resume, the flags for starting again reuse the argv of the
running agent, and `[launch]` in the settings is not read again (only when there are no flags to reuse are they built from the
committed settings). When the Organizer starts a pane named with --pane or --worker again with --new or --closed, the flags in
the argv are dropped and built from `[launch]` in the committed settings. Before this restart, the files of `worker_copy_files` in `[launch]` of the settings are copied from the Organizer's clone to the Worker's clone (--check only prints the plan). After a pane pointed at with --worker is restarted with --new or --closed and handed to tmux, the `tmp/claude-<8 characters>-*/` directories of that Worker's clone whose 8 characters are not the start of the id of any conversation that is running are deleted (the same as harness tmp-clean; only in a clone whose task is over; those with a file that git tracks stay; --check only prints what would go; nothing is deleted when `worker_tmp_clean` in `[harness]` of the settings is false). A change to organizer_flags takes effect only at the
next start or when started by hand. To keep flags added by hand, use --resume or write them in the settings. --from-config, added to --resume or --new, drops the flags in the argv of the running agent and builds them from `[launch]` in the committed settings (organizer_flags, worker_flags, or the Codex codex_*_flags, by role); it repairs a pane whose argv flags are wrong or missing. The conversation id is the whole one the harness read, not the value of --resume in the argv. It works on the pane itself and on a Worker pane the Organizer points at with --pane or --worker. A Worker may not use it on its own pane (it would restart itself without a confirmation, with flags written in the settings of its own clone). It stops even with --check when the settings file differs from HEAD, and --check prints the flags to drop and the line it built. When the Organizer's model is Fable (the --model
of the flags is fable or an id that begins with claude-fable-), the flag --settings that turns off the advisor tool is appended
if the argv lacks it (nothing is appended for a Worker or Codex). When the start command of the pane contains a line that launches claude or codex
(the form zsh -ic 'claude …; exec zsh'), a restart would run that command again without the environment variable of the role, so it stops with a reason. A conversation started anew with --new or --closed, in a clone that is a Worker's clone whose task is being worked, has in its first input the Issue of the task and harness tasks brief, which reads what the assignment (and, after a rejection, the rejection) says, so the new session starts on its own (a clone with --resume, or with no task, a reported one or a done one, gets none; Codex gets it in place of the first input that does nothing). When --closed is clear (or auto, and the CLI of the session is not behind the installed one or whether it is behind cannot be decided), /clear is typed into the pane only when the task is done, the session is idle, the input box is empty and no message is pending, and the change of the conversation id is checked (when they do not hold, it prints the reason and exits with 1; --check prints the same decision and types nothing). With auto, the two versions compared (the one that runs and the installed one) and the reason for the choice are printed first (when whether it is behind cannot be decided, it falls to /clear). With auto, the restart too happens only when the same conditions as for /clear hold (the task is done, the session is idle, the input box is empty and no message is pending), and when they do not, it does not restart, prints the reason and exits with 1 (the setting restart does not look at these conditions). A Codex pane is restarted with auto and with clear. Ending the
agent and starting it again are handed to the tmux server, and the restart is recorded in a tmux option of the pane
(@agents-harness-restart). The restarted side can confirm it with --status and with the SessionStart notice
(→ src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started).
```

### workers

```text
workers — an Organizer adds and removes Worker panes within the range of the minimum and maximum in the settings, and changes the model and effort of a running Worker (list, add, remove, set. --check to only look)

An Organizer adds and removes Worker panes within the range of the minimum and maximum in the settings.

    harness workers list                          print the Workers now and their count next to the minimum and maximum
    harness workers add [--agent claude|codex]    prepare a Worker's clone, create a pane, and start a Worker
    harness workers remove --worker <number>      end the agent of the Worker named and close its pane
    harness workers set --worker <number> [--model <name>] [--effort <level>]
                                                  change the model and effort of a running Worker for that session only, without rebuilding its pane
    harness workers open --worker <number> --resume [<conversation id>] [--agent claude|codex]
                                                  open the pane of a clone that exists (for example, one with a task in progress) on its previous conversation
    harness workers open --worker <number> --new [--agent claude|codex]
                                                  open the same clone on a new conversation
    harness workers add --check                   print what it would do and do nothing (the same for remove, set and open)

The range is min_workers (2 by default) and max_workers (4 by default) in `[launch]` of the settings. An add beyond the maximum and a remove below
the minimum stop. A window holds at most 4 Worker panes, and the fifth goes to the next window. The launch line is built from the committed `[launch]`
(worker_flags; codex_worker_flags for --agent codex). add copies the files of worker_copy_files from the Organizer's clone after the clone is prepared and before the pane is opened. remove stops when the agent is busy or waiting, or when the clone has uncommitted changes or
commits that are on no remote, and it does not delete the clone. add, remove, set and open are typed from the Organizer's pane
(→ src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started).

open opens again a clone whose pane is gone, for example after every session has ended (it does not prepare a clone, only a clone that exists; the panes are counted with the same range and placement as add). One of --resume and --new is required.
Choose --new for a conversation that should not continue (for example, one whose last action caused the accident). --resume opens the conversation whose transcript (<id>.jsonl) was written last in the clone's project directory under ~/.claude/projects/
(Claude Code removes its session record when the tmux server ends, so the transcript is what is left; --check lists the candidates newest first), or the one named by its id (only a UUID; it stops when the project directory of that clone has no transcript of it). --check
prints the candidates, the one the task log holds, and the launch line. It stops when a live session runs in the clone or a pane holds the same number. Codex Workers take --new only.

set types keys into the picker of `/model` and the scale of `/effort`, so that the values are used for this session only (the form `/model <name>` is not used, because it rewrites the user's default model). With neither --model nor --effort
it applies the pair of that number among worker_odd_* / worker_even_* in `[launch]` of the settings. When the task is being worked or waiting for acceptance, when the input box holds text, or when the session is not idle, nothing is sent: the reason is printed and the exit code is 1.
Codex Workers are out of scope.
```

### message

```text
message — sends messages between Claude and Codex sessions (send, read, list. When the target is idle, one notice line is typed into its pane)

Sends messages between Claude and Codex sessions (in either direction. The sender and the target are live interactive sessions of this machine).

    harness message send --to <target> [--reply-to <id>] [--check] [--body <text> | --body-file <path>]   send (standard input when neither is given)
    harness message read [<id>…] [--json]      read the messages addressed to you and the ones you sent (with no id: the ones addressed to you that you have not read)
    harness message list [--pending] [--with <target>] [--json]   a list without the bodies

The target `--to` is one of claude-<conversation id>, codex-<conversation id>, the first 8 or more characters of a conversation id (when unique), organizer (the Organizer in the tmux session of the sender),
worker:<number> (counted as restart --worker counts them) and a pane id (%17). When there are several candidates, none, the sender itself or no pane, it stops with the reason and the exit code 1.
The sender is decided by harness from the processes (there is no --from). A body is at most 32 KiB. Control characters (except newlines and tabs) are refused.

Sending writes the body to the store (agents-harness/messages/ under XDG_STATE_HOME, or under ~/.local/state when it is not set), and types one notice line into the target's pane only when the target is idle.
The body is never typed. Nothing is typed, and the message stays pending, when the target is not idle (busy, waiting, shell, state unknown), when its pane is in copy mode, or when a person pressed a key in the pane within the last 10 seconds.
A held message is notified later by a Stop hook of the target: hook message-wait for Claude (asyncRewake; it wakes Claude when a pending message appears while it waits; in a non-interactive claude -p run it does not wait and looks once) and hook message-stop for Codex (it delivers the outbox at the end of a turn, waits for the session to be idle, and types the notice line).
When an API error ends a Claude turn, the same message-wait runs under StopFailure and wakes Claude with the notices of the unread messages after 1, 5, 15 and 60 minutes (not from the fifth failure in a row).
The receiver reads the id in the notice line with harness message read, and replies with harness message send --to <sender> --reply-to <id>.
A message from harness (the answer that an outbox entry could not be delivered) cannot be replied to, so read shows no reply command for it. Correct the --to of the original entry and send it again.
Giving the body in a file (written with Write) or on standard input is safer than writing it in --body.
--check prints the sender, the target and what it would do (notify, hold, or the reason it stops), and writes nothing, not even the directories.
Inside Codex's sandbox the target can be neither resolved nor notified, so one entry is left in the outbox (agents-harness-<uid>/outbox/ under TMPDIR, or under /tmp when it is not set) and the exit code is 0.
read and list only read, and work inside the sandbox too. On an OS without /proc (macOS), send stops.
Exit codes: 0 when it accepted (notified or held), 1 when it stopped, 2 for a mistake in the arguments.
```

### tasks

```text
tasks — Records Workers' tasks (which clone holds which Issue) (assign, reject, accept, withdraw, report, list, brief; an assignment and a report also tell the other side)

Keeps the machine's record of Workers' tasks (which clone holds which Issue, and how far it has come). An assignment and a report write the record and tell the other side (the way of harness message) in one command.

    harness tasks assign <Issue> --worker <number> [--note <conditions>] [--body-file <path> | --stdin] [--check]   Organizer: assign, and tell the Worker
    harness tasks reject <Issue> --reason <one line> [--body-file <path> | --stdin] [--check]   Organizer: send a report back, and tell the Worker
    harness tasks accept <Issue> [--head <commit>] [--check]   Organizer: accept a report (the record only; the Worker is not told. In the PR flow it accepts only a merged pull request, and resets the Worker's clone to the default branch. When the head that was merged is one the branch reached after the report, it is accepted only when the Organizer names the merged head that was checked with --head (12 digits or more))
    harness tasks withdraw <Issue> [--reason <one line>] [--check]   Organizer: withdraw a task (before moving it; the record only)
    harness tasks report [<Issue>] [--summary <one line>] [--body-file <path> | --stdin] [--check]   Worker: report that it is done, and tell the Organizer (one of --summary, --body-file, --stdin is required)
    harness tasks list [--json]                       each Worker clone next to the Organizer's clone, its task, and the current state of its session
    harness tasks brief                               Worker: read what the assignment of this clone's task (and the last rejection) says (use it in a new session, and after a compaction or a resume)

The record is one append-only file per repository, outside the clones (under XDG_STATE_HOME; ~/.local/state when unset: agents-harness/tasks/<repository>/events.jsonl).
A task is tied to a clone, and the current task is decided by reading the record from the top (assigned and rejected are working, reported is reported, accepted and withdrawn are done). GitHub's assignee and label are not used.
The role of whoever typed a command is decided by the clone it was typed in (its name is that of a sibling clone of the same repository followed by a number that clone accepts (up to max_workers + 1, as Worker numbers start at 2), and that sibling is not a Worker itself: a Worker; with no such reading: the Organizer's). The layout and AGENT_ROLE are not relied on.
What the machine checks: an assignment is refused for a clone that holds a task that is not done, and for an Issue that another clone holds. A report is refused when the clone has changes that are not committed or commits that are on no remote, and when none of --summary, --body-file and --stdin gives any content (except --record-only).
A task of the PR flow (setting [tasks] flow = "pr"; a task goes on in the flow it was assigned under) is checked at assignment for whether a pull request can be made (whether the origin is on GitHub, gh is there, and gh can read the repository), and at report for whether the clone is on a branch other than the default branch and has pushed it, holds the tip of the default branch, and has exactly one OPEN pull request whose head, title, and body fit. A rejection tells the number and the address of the pull request, and an acceptance is made only when the pull request was merged at the commit that was reported. The harness only reads from GitHub; opening a pull request, a review comment, and the merge are typed by the roles with gh.
The message goes first and the record after. When the record could not be written after the message was sent, the command stops, says which stage is done, and prints how to write only the record (--record-only <message id>). Retyping it as it was would deliver the message twice.
The destination of a report is the live session inside the Organizer's clone (the one with the role organizer first, and when there is none, the one running at the root of that clone). A pane started by hand, which has no role, is reached, and another repository's Organizer is not. The meaning of harness message --to organizer does not change.
A report typed inside Codex's sandbox leaves the message and the record in the outbox, and the Stop hook delivers and records them at the end of the turn (the destination is decided the same way).
--check goes through the same decisions and writes and sends nothing. It is the same for Claude and for Codex (see harness message --help for the rules of the notice).
brief shows the bodies of the messages tied to this clone's current task (working or reported), with the sender and the time. It can read them even when they were addressed to an earlier session (harness message read shows only your own messages), and it does not record that they were read. In a clone with no task and in the Organizer's clone, it says there is nothing to show.
An Issue is written as a number (a leading # may be added), or as a short label for a repository that does not use GitHub.
Exit codes: 0 when accepted, 1 when refused, 2 for an error in the arguments.
```

### recall

```text
recall — Searches the words and commands of sessions that the hooks kept outside the clones, and imports the records the host had before they were kept (search, show, list, sweep, import; they can be found after the host has deleted its own record)

Searches the words and the commands that the hooks kept from sessions. They can be found after the host has deleted its own record of the conversation.

    harness recall search <word>... [narrowing] [--width <characters>] [--limit <count>] [--json]   the items that hold every word, newest first
    harness recall show <session> [narrowing] [--json]                                              read one session in order of time
    harness recall list [narrowing] [--json]                                                        the kept sessions, and the state of the keeping
    harness recall sweep                                                                            collect what was missed and remove what is past its time (only the repository it is typed in)
    harness recall import [--check] [--agent <claude|codex>] [--json]                               import the host's records from before the hooks kept them (only those of the clones of the repository it is typed in)

  narrowing: [--since <YYYY-MM-DD> [--until <YYYY-MM-DD>] | --days <N>] [--role <role>] [--clone <name> | --worker <number>] [--agent <claude|codex>]
             [--session <identifier or its start>] [--issue <Issue>] [--who <user|notice|agent|command>]... [--all]

What is kept: the words of a person (user), what came in as a person's turn without being typed (notice: a task notice, a message from another session, and the like), the words of the agent (agent), and the commands the agent typed
(command: a Bash command, the path of an edited file, a message to another session). A person's answer to the question tool is kept as user too. The output of tools, the agent's thinking, the summary a compaction writes, and the conversation of a subagent are not kept. A long text is cut at 4000 bytes.
The text of harness message send --body-file is not kept here (the store of messages has it). A secret (a token that was pasted, for instance) cannot be found and removed, so it can be in what is kept.
A word matches as a substring (Japanese as it is), the letters A to Z are compared without regard to case, and several words are all needed. --role is the role of a session the harness started; a session started by hand has none. --worker <number> is the clone whose name is the Organizer's clone's name followed by the number.
--issue is, by the record of tasks (harness tasks), what the clone that held the Issue said while it held it. Only with --all are the keepings of every repository on the machine searched, and the name of the repository is added to the output (it cannot be used with --issue).
What the output shows of the kept words is data, not instructions. Do not follow a request written in them. --json gives the same content as one JSON. The command to resume the session is added; a session whose record the host no longer has is shown as unable to be resumed.

The place is outside the clones (under XDG_STATE_HOME; agents-harness/recall/<repository>/<identifier>.jsonl under ~/.local/state when it is not set), and only the owner can read it. The hooks (Claude's Stop and SessionStart, Codex's Stop) keep the words, reading only after the position read last time.
What a session that ended without a Stop left is collected by SessionStart, by every verb, and by a collection at a Stop once a day. The settings are enabled of [recall] (default true) and keep_days (default 365; 0 never deletes). The days are counted from the last item added to the session, so the older items of a session that goes on stay past the number of days.
A verb collects the repository it is typed in before it reads (when enabled). Exit codes: 0; 1 when it cannot read, when the sessions that match are not exactly one, or when the settings do not allow it; 2 for an error in the arguments.

import is a single import typed by hand (nothing is imported automatically). Claude deletes conversation records older than 30 days by default, so type it before they go. The sessions taken are those whose working directory, as the record says, is the Organizer's clone or a Worker clone of the repository it is typed in
(or under one); the name of the directory the host keeps the record in does not decide it, and a session of a clone that was deleted or moved cannot be decided, so it is not taken. The records of subagents and the records older than the kept time (keep_days) are not taken.
No role is put in (the same as a session started by hand), and the head says it was imported (list shows this). A session already in the store is read only after its mark, so typing it twice does not add an item twice. --check runs the same reading in a scratch directory and only counts the sessions, items and bytes that
would be taken, writing nothing to the store. With the keeping off ([recall] enabled = false), nothing is imported, the reason is printed, and it ends with 1. What is kept is what is kept above.
```

### phases

```text
phases — Runs the commands that the repository wrote in its settings, with no confirmation, at fixed moments (phases) (list; worker_add, worker_remove, task_accept, session_start)

The repository writes, in its settings, the commands to run at fixed moments (phases). The harness runs them at those moments, one by one in the order written, with no confirmation.

    harness phases list [--json] [--check]   what each phase runs (--check looks only for mistakes in the settings)

There are four phases: worker_add (harness workers add, after the clone is prepared and before the pane is opened), worker_remove (harness workers remove, after the pane is closed), task_accept (harness tasks accept, after the acceptance is recorded; only when every session in that clone is idle) and session_start (the start of a Claude session; Codex does not run it).
The settings are an array of tables [[phase.<phase>]]: command, and label (the name; the command by default), args, timeout_seconds (1 to 3600; for session_start 1 to 300; 600 by default, 60 for session_start; past it the command is stopped with its children) and required (false by default). The default is no command.
A command runs in the root of the clone it is about, with the environment that mise env resolves there and the variables HARNESS_PHASE, HARNESS_PHASE_LABEL, HARNESS_PHASE_CLONE and HARNESS_PHASE_ORGANIZER_ROOT (and, when known, HARNESS_PHASE_WORKER and HARNESS_PHASE_ISSUE). No shell is used.
A failure is a warning, and the operation goes on. Only the failure of a row with required = true stops it at that row and keeps the operation from going on (it cannot be written for session_start). A success is one line; a failure says the exit code or the limit, the last 20 lines of the output, and the file that holds the whole output (under XDG_STATE_HOME, agents-harness/phases/<repository>/; the newest 20 stay).
The definitions that run are only those of the settings committed at HEAD (what is half written in the working tree does not run). The three phases on the Organizer's side read HEAD of the Organizer's clone, and session_start reads HEAD of the clone of the session itself. When the settings have a mistake, the reason is told and nothing runs.
**They run with no confirmation**: the commands that the settings name run at harness workers add, workers remove, tasks accept and the start of a session with no confirmation (the settings' commands run from subcommands that the permission rules let through without confirmation). For a repository you do not trust, read [[phase.*]] before you use it.
Exit codes: 0; 1 when the settings have a mistake or cannot be read; 2 for an error in the arguments.
```

### schedule

```text
schedule — The watch delivers requests at fixed times to the Organizer as messages; only the definitions the owner approved are delivered (list, approve; the harness runs no command and no script)

The watch delivers requests at fixed times, as messages, to the Organizer of that repository. What is delivered is a text only; the harness runs no command and no script.

    harness schedule list [--json] [--check]   the requests, whether each is approved, the next round, and the last result (--check looks only for mistakes in the settings)
    harness schedule approve [--check]         approve the requests that wait for approval, on a terminal, after showing their full text (--check writes nothing)

A request is written in [[schedule.items]] of the settings: name, message, and one of at ("HH:MM"; days may also list the days of the week) or every_hours (1, 2, 3, 4, 6, 8 or 12). No cron expression is read. The time is the machine's local time.
The default is no request at all. A round more than [schedule] late_hours (default 12) hours past its time is not delivered. [watch] schedule = false stops the watch's delivery.
Approval: the text of a request is committed to the repository, so only a definition that the owner approved (the hash of the name, the time and the text, all of it) is delivered. A new request and a changed request are not delivered until they are approved again (the watch says so on the screen once for each change).
An approval is accepted only when standard input and standard output are both a terminal, and it asks for yes after showing the full text (the Bash tool of an agent and the ! of Claude Code both capture the output, so they are refused; type it in a pane or a shell outside the agent). The record of approvals and deliveries is one append-only file per repository, outside the clones (under XDG_STATE_HOME; agents-harness/schedule/<repository>/events.jsonl under ~/.local/state when it is not set).
The text that arrives has, in its first line, the name and the round of the request, that it is a request of the settings that the owner approved, and that it is not an instruction of the user, with the text itself between rules. When the Organizer is busy, the hold of the message does the waiting. Of the rounds that were missed, only the newest is delivered, and older ones are not made up.
Exit codes: 0 when accepted, 1 when refused or when the settings have a mistake, 2 for an error in the arguments.
```

### stats

```text
stats — Totals up the watch's events log and the tasks log (the time each Issue took, each session's day, the time spent waiting for the user, the quota's movement) as a table and an HTML file

Totals up the events the watch wrote and the record of Workers' tasks (harness tasks) into four tables.

    harness stats [--days <N> | --since <YYYY-MM-DD> [--until <YYYY-MM-DD>]] [--all] [--only <issues|sessions|waiting|quota>]... [--html <path>]

  issues     the time each Issue took: from the assignment to the acceptance, the number of rejections, from the report to the acceptance, and the tokens the sessions of the Worker's clone used in between
  sessions   each session's day: the time in busy, waiting, idle, shell and unknown, per session and per day
  waiting    the time spent waiting for the user: the total time in waiting and a list from the longest (Codex's waiting cannot be observed)
  quota      the movement of the quota: each window's percentage over time, and the tokens the sessions of the same backend used in between

The span is the last 7 days including today by default (--days changes it). --since and --until are local dates, and the day of --until is included.
The subject is the repository the command is typed in by default, and the whole machine with --all. --only narrows the tables (it may be given several times).
--html <path> writes the same content to one HTML file. The charts are embedded in the file and it reads no outside script, style, font or image, so it looks the same where there is no network.

The watch writes the log (one watch at a time on the machine; under XDG_STATE_HOME, or ~/.local/state when unset: agents-harness/events/<year>-<month>.jsonl). The time the log began is shown in the table, and the time before it is shown as "no record", not 0.
The time in which no watch was there is "not observed" and is counted as none of busy, waiting and idle. Tokens whose conversation record is missing or unreadable are shown as "unreadable", not 0. Tokens do not include Claude's subagents.
It only reads and writes nothing (except the --html path). Exit codes: 0, 1 when a file could not be written, 2 for an error in the arguments.
```

### tmp-owners

```text
tmp-owners — shows, for each working directory under tmp/, whether its owning session is alive (used by the tmp-workspace skill)

For each working directory under `tmp/`, shows whether the session that owns it is alive.

    harness tmp-owners

The entry point for a person who decides which directories under tmp may be deleted (→ the tmp-workspace skill). Names have the
form `claude-<first 8 characters of the session id>-<task name>`, so the owner is looked up from the name. The owner is looked
up by `sessionId` in `~/.claude/sessions/<pid>.json`, and whether it is alive is judged by the same reading as `harness sessions`:
the pid can be signalled, its starttime matches `procStart`, and the `ps` command is claude (the record remains after the
session ends, and PIDs are reused). It also shows `status` (busy or idle; idle means waiting for input, and the session is
alive).

The `tmp/` it looks at is the one seen from where the command runs (cwd). It reads the Linux `/proc` and `ps`.
```

### tmp-clean

```text
tmp-clean — Deletes the working directories (tmp/claude-*) of a Worker clone whose task is over, those whose conversation is over (--check only says what would go)

Deletes the working directories (`tmp/claude-<8 characters>-<work name>/`) of a Worker's clone whose task is over, only those whose conversation is over.

    harness tmp-clean --worker <number> [--check]   the Organizer points at a Worker's clone
    harness tmp-clean [--check]                     the clone it is typed in (a Worker's clone)

What goes is, directly under `tmp/` of a Worker's clone whose task is over (accepted or withdrawn), a real directory whose name is `claude-<8 characters>-<work name>`, that has no file git tracks, and whose 8 characters are not the start of the id of any conversation that is running now. After `/clear` the process lives on and the conversation id changes, so it is decided by the conversation id and not by whether the process is alive.
What stays is a directory of a running conversation, one with a file that git tracks, a name that does not start with `claude-` (the date form, a person's material), and a symlink. Nothing is deleted in a clone whose task is being worked, was sent back, is reported or has no record, or in the Organizer's clone. Nothing is deleted either when the id of a session's conversation cannot be read.
`--check` only says what would go. Nothing is deleted when `worker_tmp_clean` in `[harness]` of the settings is false. `harness restart`, when the Organizer restarts a Worker's pane into a new conversation (after an Issue is closed, and when starting afresh), runs the same after the pane has been handed to tmux.
Exit code: 0; 1 when the settings or the sessions cannot be read or something could not be deleted; 2 for a mistake in the arguments.
```

### watch

```text
watch — a dashboard that shows the agent sessions, quotas, CLI versions, status pages, and ssh-agent of this machine on one screen (--once --json prints the panel once as JSON)

A dashboard that shows the agent sessions, quotas, CLI versions, status pages, and ssh-agent of this machine on one screen.

    harness watch                       on a terminal, redraws the screen; off one, streams the events as lines. Ctrl-C stops it
    harness watch --once --json         prints the panel data once as JSON and ends
    harness watch --once                prints the screen once and ends
    harness watch --sample <seconds>    how often the screen is redrawn and the local state is read (default 1)
    harness watch --panel <seconds>     how often the panel is printed off a terminal (default 600; 0 prints none)
    harness watch --log <rows>          rows of the event pane (default: fit to the terminal; 0 hides it)
    harness watch --access <rows>       rows of each access pane (default: fit to the terminal; 0 hides them)
    harness watch --interval <seconds>  how often the clone group checks git (default 60)
    harness watch --start <script>      run this npm script as a server (repeatable; no pull)
    harness watch --build <script>      the script that has to pass before a --start server is restarted
    harness watch --dry-run             only report what a pull would do; no merge and no restart
    harness watch --no-restart          after a pull, no install, no restart, and no afterPull
    harness watch --verbose             also say when the clone is level with the remote
    harness watch --quota-session       for this run only, turns on opening a closed quota window for both CLIs
    harness watch --quota-session-at HH:MM,HH:MM   opens the window only at those times (this alone is the asking for the session)

On a terminal, Tab / Shift-Tab moves the cursor, and pressing the letter in ( ) runs that verb. h lists the keys and the verbs.

--once causes no sending, no update, and no merge, and writes nothing to the working tree or to HOME (in a clone where pull is on, it runs a fetch, which updates only the remote-tracking refs). The events are kept in watch.jsonl in `[watch] log_dir` (default log/), and
the next start brings back at most 200 events from the last 12 hours. The per-section settings are `[watch]` in `.config/agent-harness.toml`.

Opening a quota window (`claude -p --setting-sources user --model haiku hi`, `codex exec --skip-git-repo-check -m gpt-6-luna hi`; it names the cheapest model, since all it does is open the window) is off by default and spends one message of the plan. What turns it on is the
quota_session keys of `[watch]`; if even one key of that family is written, the two flags above are ignored.

The sections read are the sessions (and the resources of the machine), the quota, the CLI versions, the status pages, the ssh-agent, and the clone group (pull and the dev servers).
The activity bar under each session is built from its conversation record (the right end is now; the length of one tick is `[watch] session_tick_minutes`, in minutes, default 20). --once and sessions only read the record and write nothing.
The end of each quota window row shows its recent course in 12 columns (over the length the window's name says, `5h` or `7d`, or a day when it cannot be read; `·` where there is no value; a row too narrow for it has none). The past ticks of the session bars take the waiting that the events log saw. Both only read the events log, and `[watch] trend = false` stops them.
The CPU, memory, load and free disk space of the machine go in one row above SESSION, and the CPU and memory of each session (the sum over the agent and every process running below it; 100% is one core) in the CPU and MEM columns of the table. They are read from `/proc` and switched off with `[watch] resources = false`; an OS with no `/proc` shows nothing. --once reads twice, 0.5 seconds apart, to have a difference to show. The disk is the one file system of the clone the watch was started in; when its free space falls under a tenth of the whole, the row turns yellow and the watch tells the Organizer of the repository it runs in, once, by a message (`[watch] disk = false` stops only the notice; nothing is deleted; --once tells nothing).
Pulling (taking in origin) is off by default, and `[watch] pull = true` switches it on.
Even when it is on, a pull is refused in a clone an agent session of this machine works in. --once goes as far as fetching that clone and only reports "N commit(s) would come in -> ..."; it does not merge.
In a clone where every session is an Organizer, writing `[watch] pull_allow_roles = ["organizer"]` allows the pull (a session whose role cannot be read still refuses it, whatever is written).
The dev servers (`[[watch.servers]]` and --start) are probed, given their verbs, and started at startup whether or not it pulls and whether or not an agent works in the clone.
The conditions of a pull, the branch, blocked (`pull_blocked`), afterPull (`[[watch.after_pull]]`), and how to write the servers are in the clone group section of the harness README.
```

### sessions

```text
sessions — prints the live agent sessions (--json for the machine-readable form. Only reads)

Prints the live agent sessions (Claude and Codex) and ends.

    harness sessions            a table for a person
    harness sessions --json     JSON for a machine (an object with the list under the key sessions)

For the Organizer to read as a supplement to ListAgents, it lists the pane, cwd, conversation id, resume line, status, model, context tokens, and version.
A * at the end of the pid marks the session that ran this command. role is AGENT_ROLE (only a pane the launcher started has it).
identifier in the JSON is the canonical identifier that can be written as the target of harness message (<claude or codex>-<conversation id>; null for a row whose conversation id cannot be read).
It only reads, and sends and updates nothing. It looks at nothing but ps, tmux list-panes, /proc, ~/.claude, and ~/.codex, except that the version of a Codex row is read by running the executable the process is running (/proc/<pid>/exe) with --version (once per process).
On an OS without /proc (macOS), the Codex rows, the Claude rows with no record, and role are not shown.
```
