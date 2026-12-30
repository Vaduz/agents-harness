---
name: tmp-workspace
description: Read when creating temporary files (investigation, research, disposable scripts, intermediate data, materials), when checking who owns a working directory under tmp/, when tracking a file of tmp/ with git or ending its tracking, when adding a check or a tool and excluding tmp/ from it, or when a script in tmp/ has come into regular use.
---

# Temporary work area tmp

`tmp/` is a directory for temporary work that agents may use freely. Use it for investigation, research, disposable scripts,
intermediate data, and the temporary storage of materials. The conventions of the main code (formatting, lint, types, and tests)
do not apply.

- Do not put temporary files directly under the repository root or in `scripts/`. `scripts/` is the directory for operational code
  that is committed.
- Always put disposable things under `tmp/`.

# The host names a scratchpad, but here tmp/ is used

Claude Code tells the session to put temporary files in a scratchpad outside the repository (2.1.323, 2026-11-13). The user cannot
see the scratchpad, and `harness tmp-owners` does not show it.

- Put working files (notes, drafts, disposable scripts, intermediate data) in `tmp/` of this repository, not where the host says.
- Do not leave content that has to be kept (decisions, reasons, procedures) only in `tmp/`: write it in docs or an Issue.
- The only exceptions are things that have a reason to live outside the repository. When measuring the real Claude and Codex in
  directories apart from the user's settings (a HOME that holds authentication data, and a socket that avoids a long path; the
  procedure in docs/host-measurement.md of agents-harness), you may use a scratchpad or `/tmp`.

# One directory per task

Create `tmp/claude-<first 8 characters of the session id>-<task name>/` and write only inside it
(for example `tmp/claude-60ee2975-en-difficulty/`). Do not put files directly under `tmp/`.

- In Claude Code, the first 8 characters of your own session id are in the notice of the SessionStart hook. Without the notice,
  read the environment variable `CLAUDE_CODE_SESSION_ID` (2.1.358, 2026-12-30).
- The presence of the `claude-` prefix tells a directory that an agent created from materials that a person put there.
- Always give a task name. With only an id, the contents cannot be known and the directory cannot be deleted.
- When the owner is not a single session, leave out `claude-` and use `tmp/<YYYY-MM-DD>-<task name>/`. With an id, the
  directory would look like that of the last session that touched it, and other sessions could not touch it. This applies in the
  following cases.
  - Materials that a person puts there by hand
  - Work of Codex and others
  - Work that continues across several sessions
- "One directory per task" is the same for both forms of the name.
- `tmp/` is separate for each clone (one agent per clone). Track, and bring into main, only what you want to keep there.

# Do not change the working directories of other sessions

Do not write to, rename, or delete the directory of a live session. A session that is waiting for input (`idle`) is also live.

Before renaming or deleting a directory, check its owner by these steps.

1. Run the following command at the root of the repository. It looks at `tmp/` of the directory where it runs.

   ```bash
   src/agents_harness/bin/bootstrap tmp-owners
   ```

2. If your own session has a directory, confirm that it is shown as alive. If it is shown as dead or unknown, delete
   nothing.
3. Judge from this output whether the target directory is alive. Do not delete a directory shown as unknown. How to read
   the output is in `harness tmp-owners -h`.

Do not decide whether a session is alive from any of the following alone.

- Do not take "dead" with "(no record)" as proof that the session has ended. A session started under another `HOME` cannot be
  read, and is shown this way.
- Do not take an old time of the last change as proof that the session has ended. It is the time the conversation file was last
  written, so it gets old for a session that is waiting for input.
- Do not take a record file in `~/.claude/sessions/` as proof that the session is alive. The record of a session that has ended
  remains too.

The conversation file of an owner can be found with `find ~/.claude/projects -name '<8 characters>*.jsonl'`
(Claude Code 2.1.278, 2026-09-19).

# Exclude tmp from the checks

Whenever you add a check or a tool (formatting, lint, type checking, document checks, and so on) to this repository, add a setting
that excludes `tmp/**` from it. If you forget, disposable code makes the checks of the main code fail.

The following exclude it from the start.

- `tmp/*` in `.gitignore`. Only `tmp/.gitkeep` is tracked, so the directory exists right after cloning.
- The formatting (PostToolUse) and the check (Stop) of the hooks that do not stop operations. They skip gitignored paths.
- The settings of ESLint, Prettier, TypeScript and Bun tests that the seeds of the harness place.

A file of `tmp/` that is tracked with `git add -f` is not treated as a gitignored path.

- The formatting and Stop hooks process it.
- A `.md` file is checked by the document checks such as `harness docs`.
- The check for API keys and private keys before a commit does not exclude `tmp/` either. It reads the files of `tmp/` that enter a commit
  through `git add -f`.

The code in `tmp/` has not been checked, so do not copy it into the main code as it is.

The guard also has a treatment of the work area.

- Write the name of the directory of the work area in `[guard] scratch_dirs` of `.config/agent-harness.toml` (a name directly under
  the repository root, for example `["tmp"]`).
- A command segment whose write destinations are all inside the work area is excluded from the decision that stops writes to the
  memory location of agents. A form in which a memory path only appears as a string in the command, as in an audit quote, while the
  destination is the work area, passes.
- If `scratch_dirs` is empty, nothing is excluded (the command stops as soon as a memory path appears).
- Write the destination directly after the redirect (`>`, `>>` and so on) as a relative path such as `tmp/…`. A path with a variable
  (`> $OUT`), an absolute path, `~`, or `..` stops as before.

# Track only what you want to keep

`tmp/` is gitignored. Track only what you want to keep, with `git add -f`. A file whose loss midway would be a problem may be
tracked and pushed.

```bash
git add -f tmp/<work directory>/<file>
```

- It is ignored by default because, when `git status` fills with working files, the paths that were staged can no longer be checked
  by eye.
- Do not use `git add -A` or `git add .` (the guard stops them).
- Read the contents of a file before you track it. The output of a command, a log or a dump of a config can hold the values of
  environment variables (such as API keys) as they are.
- The check before a commit stops a commit whose added lines hold a value shaped like an API key or a private key. It judges by
  shape, so a value of an unknown shape passes (→
  [doctor and checks / Checking added lines for keys](../../docs/checks.md#checking-added-lines-for-keys)).
- A value that was pushed cannot be taken back, so replace a key that has left the machine.
- Do not track large binaries (images, zip files and so on of several MB); keep them only locally. Tracking them makes the
  repository permanently larger.

gitignore does not apply to a tracked file, so end the tracking when it is no longer needed.

To keep the files locally and only end the tracking, follow these steps. The place to set them aside is a path outside the
repository that does not exist yet.

1. `git rm -r --cached tmp/<work directory>`
2. `mv tmp/<work directory> <place to set aside>`
3. `git commit -m '<message>' -- tmp/<work directory>`
4. `mv <place to set aside> tmp/<work directory>`

The files are set aside in step 2 for these reasons.

- A `git commit` with a path takes the contents of the working tree, not the index. If the files remain, it sees no change and
  cannot commit.
- The guard stops a `git commit` without a path.

To delete the files too, follow these steps.

1. `git rm -r tmp/<work directory>`
2. `git commit -m '<message>' -- tmp/<work directory>`

# The working directories of a Worker are deleted when its task is over

The `tmp/claude-<8 characters>-*/` directories of a Worker's clone are deleted after the task is over.

- Before the task is over, write in an Issue or in docs what it would hurt to lose, or track it with `git add -f`. A directory that
  holds a file tracked by git is not deleted.
- The command that deletes them is `harness tmp-clean`, and what it deletes and under what conditions are in `harness tmp-clean -h`.
- What happens while the task is being worked, and to the Organizer's clone, is in
  [Agent operating principles / Put working files in tmp/ of the repository](../../docs/agent-rules.md#put-working-files-in-tmp-of-the-repository).

# Move a script in regular use out of tmp/

When a disposable script has come into regular use, move it to `scripts/` or the main code. There it is covered by formatting, lint,
and tests. Do not keep using it regularly while it stays in `tmp/`.
