---
name: tmp-workspace
description: Rules for when temporary files need to be created (investigation, research, disposable scripts, intermediate data, and a temporary place for materials). Defines the naming of work directories under tmp/ at the project root (when to use the session id prefix and when to use the date form), how to tell whether the owner is alive so as not to interfere with the work of other sessions, that the checks exclude tmp/, the practice of tracking and pushing only what should be kept with git add -f, and the line for moving out of tmp/ what has been adopted for regular use.
---

# Temporary work area tmp

`tmp/` is a scratch area that agents may use freely. Use it for investigation, research, disposable scripts,
intermediate data, and as a temporary place for materials. The conventions of the main code (formatting, lint,
types, and tests) do not apply.

Do not place temporary files directly under the repository root or in `scripts/`. `scripts/` is the place for
operational code to be committed, not a place for disposable things. If what you create is disposable, always put
it under `tmp/`.

# The host's instruction names a scratchpad, but here tmp/ is used

Claude Code tells the session to put temporary files in `/tmp/claude-<uid>/<project>/<session-id>/scratchpad` (2.1.323, 2026-11-13). That place is outside the
repository, is not visible to the user, and is not shown by the owner check below. Working files (notes, drafts, disposable scripts, intermediate data) go to `tmp/` of this repository,
not to the place the host names (the SessionStart hook says the same at the start of a session, after the conversation has been compacted, and in the new conversation after `/clear`).
Content that has to be kept (decisions, reasons, procedures) is not left in `tmp/` either: write it in docs or an Issue.

The only exceptions are things that have a reason to live outside the repository. The isolated place for measuring the real Claude and Codex apart from the user's settings
(a HOME that holds authentication, and a socket that avoids a long path; the procedure in docs/host-measurement.md of agents-harness) may use a scratchpad or `/tmp`.

# One directory per task

Create `tmp/claude-<first 8 digits of the session id>-<task name>/` and write only inside it
(for example `tmp/claude-60ee2975-en-difficulty/`). Do not place files directly under `tmp/`.

- The `claude-` prefix matches the system scratch `/tmp/claude-<uid>/`.
  The presence of the prefix alone tells "a work directory created by an agent" apart from "materials placed by a
  person".
- In Claude Code, the session id is in the path of the scratch directory
  (`/tmp/claude-<uid>/<project>/<session-id>/scratchpad`). Take your own id from there.
- When the owner is not a single session, use `tmp/<YYYY-MM-DD>-<task name>/` (without `claude-`) for materials
  placed by a person by hand, for Codex and others, and for work that continues across several sessions.
  If an id were attached, it would look like the property of the last session that touched it, and other sessions
  could not touch it, thinking "it is not mine". "One directory per task" applies to both forms.
- A task name is always added because with only an id, the contents cannot be known and the directory cannot be
  deleted.
- `tmp/` belongs to that clone (with one agent per clone, it is naturally separated).
  Track and land only what you want to take back to main.

# Do not interfere with the work of other sessions

Do not write to, rename, or delete the directory of a live session
(`idle` is also live). In the exporting repository, an accident in which a directory that was in use was almost
renamed actually happened.

`src/agents_harness/bin/bootstrap tmp-owners` shows, for every directory in `tmp/`, the owner, whether it is alive,
`busy`/`idle`, and the last update (run it at the root of the repository; the `tmp/` it looks at is the one seen
from where it was run).
There are 3 bases for the decision, and any one alone gives wrong results:

- `~/.claude/sessions/<pid>.json` — holds `sessionId`, `status` (busy or idle), and `procStart`.
  This is the only mapping between PIDs and session ids (`cmdline` is only `claude`, it is not in the environment
  variables either, and the conversation log is not kept open, so the id cannot be found by looking at the process
  from outside).
- This JSON remains after the session dies (measured in the exporting repository: of 67, only 3 had live
  processes). Its existence is not evidence of being alive, so always check whether `/proc/<pid>` exists.
  Furthermore, PIDs are reused, so compare the starttime in `/proc/<pid>/stat` with `procStart`.
- The mtime of the conversation log `~/.claude/projects/<project>/<id>.jsonl` is "the last time it moved", not
  whether it is alive. A live session waiting for input (`idle`) looks dead.
  There was an actual case of misjudging "the mtime is 15 minutes old, so it must have finished".

The first 8 digits of session ids had 0 collisions in 77 sessions measured in the exporting repository, and
`find ~/.claude/projects -name '<8 digits>*.jsonl'` resolves them to the full id and the conversation log.

The contents of `~/.claude/` and the behavior of Claude Code above were measured with Claude Code 2.1.278
(2026-09-19). Updates of Claude Code can change the locations of files and the names of keys, so if
`src/agents_harness/bin/bootstrap tmp-owners` starts returning only "unknown", measure this again (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](../../docs/documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

This tool reads `/proc` of Linux and `~/.claude/` of Claude Code. In an environment without either, everything
becomes "unknown" (saying that it does not know is better than giving false information).

# Exclude tmp from the checks

Explicitly exclude `tmp/**` from the targets of each check. This template excludes only 2 by default:

- `tmp/*` in `.gitignore` — the contents are not tracked (only `tmp/.gitkeep` is tracked, so that the directory
  exists right after cloning).
- The non-blocking hooks — both formatting (PostToolUse) and checks (Stop) skip gitignored paths
  (crates/agents-harness/src/hooks/post_format.rs / crates/agents-harness/src/hooks/session_stop.rs of agents-harness).

Whenever you add formatting, lint, type checking, or document checks to this repository, add the exclusion of
`tmp/` each time. If you forget to add the exclusion, the checks of the main code start failing because of
disposable code.

The one check that is not excluded is the check for the shape of a key before a commit: it also reads the files of
`tmp/` that were added with `git add -f`.

Formatting, lint, types and tests do not read the contents of `tmp/`, so do not copy them into the main code as they are.

The blocking side has a similar treatment. If the root of the work area is written in `[guard] scratch_dirs` of
`.config/agent-harness.toml`, segments whose write destinations all fall inside it are excluded from the decision
that stops writes to the memory location of agents. A form in which a memory path only appears as a string in the
command, as in an audit quote, while the destination is the work area, passes.
If `scratch_dirs` is empty, the relaxation does not apply (it stops as soon as a memory path appears).

To use this relaxation, write the destination as a literal path. With a variable (`> $OUT`), where it writes cannot
be read, so the relaxation does not apply, and it stops as before.

# Track only what you want to keep

- The default is gitignore; use `git add -f` only for what you want to keep. When losing the work midway would be a
  problem, you may explicitly track it with `git add -f tmp/<work directory>/<file>` and push it.
  It is ignored by default to keep `git status` from being filled with scratch
  (if the visual check of the index stops working, the practice of explicit staging breaks down).
  The prohibition of `git add -A` / `git add .` also applies here (the guard stops them).
- Read the contents of a file before you track it. The output of a command, a log or a dump of a config can hold
  the values of environment variables (such as API keys) as they are (for example, Playwright's `--reporter=json`
  prints `webServer.env` of the config). The check before a commit stops a commit whose added lines hold a value that
  looks like a key, in files under `tmp/` too. It works by shape, so a value of an unknown form passes (→
  [The approach to checks / The checks before a commit do not know languages](../../docs/checks.md#the-checks-before-a-commit-do-not-know-languages)).
  A value that was pushed cannot be taken back, so replace a key that has left the machine.
- gitignore does not apply to a file once it is tracked. After that it keeps appearing in `git status` as an
  ordinary tracked file, so when it is no longer needed, wind it down with
  `git rm -r --cached tmp/<work directory>` (keeping the record) or
  `git rm -r tmp/<work directory>` (deleting).
- When untracking, move the work directory out of the repository temporarily before committing.
  Even if you run `git commit -- tmp/<work directory>` after `git rm -r --cached tmp/<work directory>`, a commit
  with a path takes the contents of the working tree, not the index, so if the files remain locally and are
  gitignored, it is judged as "no change" and results in `nothing added to commit`.
  `git commit` without a pathspec is stopped by the guard, so do it in the order: move out →
  `git commit -- tmp/<work directory>` → move back.
- Do not track large binaries (images, zip files, and so on of several MB). The repository would grow permanently.
  Keep them only locally.

# The working directories of a Worker are deleted when its task is over

The `tmp/claude-<8 characters>-*/` directories of a Worker's clone are deleted after the task is over, when the Organizer runs `harness tmp-clean --worker <number>` (or `restart --closed` or `--new` on the Worker's pane): those whose
8 characters are not the start of the id of any conversation that is running now (after `/clear` the conversation id changes, so the directories of the old conversation go). They are not deleted while the task is being worked or after it was sent back:
a restart after a crash carries on by reading `tmp/claude-*` of this clone. What would hurt to lose is written in an Issue or in docs before the task is over, or tracked with `git add -f` (a directory with a file that git tracks is not deleted). The date form
(`tmp/<YYYY-MM-DD>-<task name>/`) and names that do not start with `claude-` are not deleted. The `tmp/` of the Organizer's clone is not deleted automatically.

# Move out of tmp what has been adopted

When a disposable script is promoted to regular operation, move it to `scripts/` or the main code; only there does
it become a target of formatting, lint, and tests. Do not keep using it regularly while it stays in `tmp/`.
