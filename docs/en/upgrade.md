# Upgrading

[日本語](../upgrade.md#バージョンアップ)

This document collects the steps for bringing a repository that has the harness (called the "installed repository" below) and the CLI on your terminal to a new version.
For installing, see [docs/en/install.md / Installing the harness](./install.md#installing-the-harness).

Three things are upgraded, and each is updated in a different way.

| Target | What changes | How it is updated |
| --- | --- | --- |
| The version pinned in the installed repository | The harness files (bootstrap, git hooks, harness documents, skills, role prompts, wiring) and the version pin | In the push flow, the automatic upgrade at the start of a Claude session; in the Pull Request flow (the default), a Pull Request by the Organizer. Either way with `harness sync --to` |
| seed | Files the installed repository owns and edits, such as the README, `AGENTS.md` and the configuration template | `harness install` or `harness template apply` |
| The CLI on your terminal | The `harness` that runs outside a repository (`harness init` when you prepare a repository) | `mise use -g` |

# What to read before upgrading

What a person who upgrades has to do (what you will see and what to do) is written in the section "After upgrading" of each Release body.
A Release that needs something done before upgrading also has "Before upgrading". The list is in
[Releases](https://github.com/Vaduz/agents-harness/releases).
When you upgrade over several versions at once, read the body of every Release after the version you have pinned (`harness version`).
The following command prints them from the oldest. Set `from` to the tag of the version you have pinned.

```bash
from=v2.53.0
repo=Vaduz/agents-harness
{ echo "$from"; gh release list --repo "$repo" --exclude-drafts --exclude-pre-releases --limit 1000 --json tagName --jq '.[].tagName'; } |
  sort -uV | awk -v from="$from" 'after; $0 == from { after = 1 }' |
  while read -r tag; do
    echo "=== $tag"
    gh release view "$tag" --repo "$repo" --json body --jq .body
  done
```

When a Release body names a section of `docs/upgrade.md`, read `docs/upgrade.md` at the tag of that Release.

# Automatic upgrade

The form of the automatic upgrade depends on the setting `[tasks] flow`.

In the Pull Request flow (the default), no clone upgrades automatically at the start of a session. It only tells you that there is a new Release,
writes nothing and makes no commit. After accepting an assignment, the Organizer checks for a new Release, runs
`harness sync --to <tag>` on a branch, commits, opens a Pull Request and merges it. Worker clones receive it by taking in the default
branch at the start of their next assignment. In a repository without an Organizer, the owner brings it in by a Pull Request in the same way.
When `auto_update = false`, the Organizer takes it in only when the user asks.
(→ [docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](../decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む) (in Japanese))

From here on it is about the push flow (`[tasks] flow = "push"`).

At the start of a Claude session, the harness upgrades itself automatically to the latest Release and commits only the files that changed
(it does not push). A session that is told it has been upgraded restarts with `.agents/harness/bin/bootstrap restart --resume`,
because the bodies of the hooks change. A `harness` called by name may still be the version of the time the session started, so type the bootstrap form, which starts the pinned version.

- The latest is chosen according to your mise setting `minimum_release_age`. By default nothing is upgraded automatically until 24 hours
  have passed since the Release was made. If you shorten this value in your global settings, the automatic upgrade comes sooner by the same amount.
- When there are uncommitted changes in files the harness touches (delivered files, wiring, the version pin), or in the middle of a merge or
  rebase, it only tells you and does not upgrade.
- When the pin on origin's default branch is newer than the pin of that clone, it also only tells you and does not upgrade
  (it neither commits nor stages). Just before upgrading, it runs `git fetch` on origin's default branch and reads it (in a terminal it asks no
  questions and gives up after 20 seconds; if it cannot reach it, it reads the local `origin/<branch>`). If you follow what the message says to take in and run
  `git pull --ff-only`, the pin becomes origin's.
- When it could not commit (a check before the commit fails, or a limit is hit), it takes the upgrade's changes back, the staging included. The clone returns to its state before the upgrade and does not block `git pull`.
  The message says what failed, that it was taken back and how to upgrade by hand, and the full reason stays in `.git/agents-harness-auto-update.log`. The same version is not tried at the start of the next
  session; you are only told. It tries again when a new Release is out. To upgrade by hand, make the checks before a commit pass and then run `harness sync --to <tag>`.
  For files that had changes before the upgrade (when your own file sits where the new version newly delivers one), it leaves the working tree untouched and takes back only the staging.
  When it cannot take back (`.git/index.lock` exists, for example), it leaves them staged and the message names the files that remain.

# Upgrade at once

Name the tag with `harness sync --to <tag>` (the other arguments, such as the form without a tag, are in [docs/en/commands.md / sync](./commands.md#sync)). sync ends by staging the files it delivered, rewrote or deleted with `git add` by naming their paths (it does not commit,
and it does not touch changes that were staged before the sync or edits that are not staged). The "next steps" say the number of staged
files. Check the contents with `git diff --cached` and then commit. When staging fails (`.git/index.lock` exists, for example),
run the `git add` line shown in "next steps".
Run git add and commit each as a single command. Passing the path of the version pin to a `for` loop, or using a redirect whose target is a variable,
is stopped by the guard that protects the pin.

# Turning off the automatic upgrade

Write `[harness]` and `auto_update = false` in `.config/agent-harness.toml`. You are still told that there is a new Release.
In the Pull Request flow nothing is upgraded automatically anyway, so this value only decides whether the Organizer takes it in.

# When you use several clones

In the Pull Request flow, clones make no upgrade commit. They receive the pin by taking in the default branch after the Organizer's Pull Request is merged.

In the push flow, each clone makes a commit that raises its pin to the same pin as origin's, or to a newer one. main is taken in by rebase.
git drops your own commit that overlaps a commit of the same content that reached main first. A clone whose pin origin raised first (a clone that is behind)
does not upgrade, because origin's pin is newer; it only tells you. Taking origin in makes its pin origin's.

Even in a clone whose version pin file (placed in mise's conf.d) has conflict markers (`<<<<<<<`), the guard works
(`git rebase --abort`, `git rebase --skip`, `git merge --abort` and `git status` pass). Agents cannot fix the pin file directly, so
if the conflicting commit is an automatic upgrade commit, skip it with `git rebase --skip` and origin's pin remains. The notice at the start of a session and
item T13 of `harness doctor` say how to fix it.

Write a configuration key added by a new version after all clones have been upgraded to that version. `harness doctor` of an earlier version
reports a key it does not know as a defect of T02.

# Trust the Codex hooks again

When sync changed `.agents/hooks.json`, trust it again in the hook review the next time you start Codex. When the content changes,
Codex finds that the trust hash no longer matches and asks for a review, and if you do not trust it, the guard does not work in Codex. Until you trust it again, a Codex session does not deliver the messages in its outbox and receives no notices of held messages.

# Receiving seed updates

Seeds belong to the repository and do not change when you upgrade the harness (also not by the automatic upgrade at the start of a session).
Receive updates in one of the following ways.

- `harness install`: after installing the pinned version, applies the seeds bundled in that version.
- Look at the result of each unit with `harness template apply --check`, then run `harness template apply`.

After writing, `harness template apply` ends by staging the files it placed, overwrote or merged, the files recorded with `--resolved` and the record it wrote,
by naming their paths with `git add` (it does not commit, and it does not touch changes staged before the apply or edits
that are not staged. Files it skipped because they could not be applied, and results written under `tmp/`, are not staged). The "next steps"
say the number of staged files. Check the contents with `git diff --cached` and then commit. When staging fails
(`.git/index.lock` exists, for example), run the `git add` line shown in "next steps". `--check` stages nothing and lists the paths that
would be staged. Seeds that `harness install` applies are staged the same way (no commit).

How to apply (merging seeds you edited, declining units you do not need, recording files that could not be applied) is in
[docs/en/commands.md / template](./commands.md#template) (the output of `harness template -h`).

Depending on the version, a seed is dropped and replaced by a file the harness manages, or removed. The sync then deletes copies placed earlier as seeds that you have not edited
(still as the harness placed them). Copies you edited, files of the same name that the repository grew on its own, and copies in a repository that declined that seed's unit
are neither rewritten nor deleted; they appear in the sync list as "copies of earlier seeds that were edited or whose unit was declined". Delete them by hand if you do not need them.

Checking for vulnerable dependencies is left to the repository's settings (Dependabot alerts and security updates). `harness doctor`'s
GH items read from GitHub whether they are on (they only read and do not turn them on). A repository that does not want the managed workflow (`.github/workflows/harness-checks.yml`)
sets `[github] workflows = false` (the next sync deletes it).

`harness install` does not apply seeds in a repository without the record of applied seeds (.config/agent-harness-template.toml), in CI (the environment variable CI or
GITHUB_ACTIONS is true and so on) and in Claude Code cloud sessions (the environment variable CLAUDE_CODE_REMOTE is true). Agents can run `harness install` without confirmation, so the first run in a repository without the record (which places all
the missing seeds) is for a person: look with `harness template apply --check`, decline the units you do not need, and then run `harness template apply`.
A repository made with `harness init` has the record.

The tmux layout (`.agents/harness/tmuxp.yaml`) belongs to the harness and gets new content with each upgrade.
When `.config/tmuxp.yaml` exists, `harness start` reads that one. sync deletes a `.config/tmuxp.yaml` that the harness placed as a seed if you have not
edited it. Copies you edited, and copies in a repository that declined the unit of the tmuxp seed, are not deleted, and "next steps" says that you may delete them.
To switch to the layout of the harness, delete that copy and then run `harness start`.
When a start line of your own layout names the path of a file that an upgrade removed, sync says so in "next steps"
(the automatic upgrade shows the same item at the end of its success message).

# Upgrading the CLI

Run `mise use -g github:Vaduz/agents-harness@<version>` in your terminal. This upgrades the CLI that runs outside a repository
(`harness init` when you prepare a repository). The version that runs inside a repository does not change.

`harness init` without a version pins the latest Release and applies the seeds of that version even when this CLI is old.
A new repository gets the latest without upgrading the CLI first (`--version <tag>` also lets you choose the version to pin).
When the latest Release is older than the running CLI (for example, a new Release is hidden by a setting that does not use recently published Releases), it does not go down, and
pins the version of the running CLI.

# Automatic restart of sessions that are behind

`harness watch` restarts, keeping the conversation, sessions that keep running an old version after the CLI (`claude`, `codex`) was upgraded, once they
have been idle for 5 minutes. The targets are the sessions of the repository of that watch (that clone and the neighboring Worker clones),
both Claude and Codex. It is on by default.
A `harness watch` that is already running keeps behaving as the version it started with until you start it again.

- To stop it, set `sessions_auto_restart = false` in `[watch]` of `.config/agent-harness.toml`. `harness watch --once` does not restart.
- The restart skips, and writes the reason to the event log, a session whose input box has unfinished text, one with a held message, one without a role that has startup flags a restart would lose,
  one whose pane start command includes a line that starts `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`; a restart would run that command again without the role's environment variables), and
  one that is busy or waiting (including while a background shell, monitor or subagent is running).
  A session skipped for its start command is restarted at the next review once you change it to start the pane with an interactive shell and then type the start line
  (→ [src/agents_harness/locales/en/docs/multi-agent.md / How sessions are started](../../src/agents_harness/locales/en/docs/multi-agent.md#how-sessions-are-started)).
- Apart from this automatic restart, for a Worker whose assignment has ended, when the Organizer runs `harness restart --worker <number> --closed`, by default (`worker_on_close = "auto"`)
  the pane is rebuilt if that Worker's CLI version is behind the installed one (this renews the Remote Control session and sends the notification of the new session to your phone),
  and otherwise only the conversation is renewed with `/clear` (also `/clear` when it cannot be decided whether it is behind). The judgment of being behind is the same as the watch of this section. The delay is fixed at the end of the assignment, so
  a Worker that was behind is less likely to get one more restart from the watch after the assignment ends. To always use `/clear`, write `worker_on_close = "clear"` under
  `[harness]` in `.config/agent-harness.toml`, and `"restart"` to always rebuild, and commit (the key `restart_worker_on_close` is read too).
- After a restart, a notify_when_idle reservation in the old process is no longer delivered. The side that goes to look checks the start time without waiting for the notification
  (→ [src/agents_harness/locales/en/docs/multi-agent.md / Pitfalls in judgment](../../src/agents_harness/locales/en/docs/multi-agent.md#pitfalls-in-judgment)).

# While an old executable remains on PATH

A session that runs for a long time keeps the `PATH` of the time it started. `mise activate` puts the location of the pinned version at the front of `PATH`, so
after an upgrade, commands typed by the name `harness` inside that session run the old executable of the time it started
(hooks go through bootstrap, so they run the pinned version). You can see the version of the executable left on `PATH` in the `PATH` of `/proc/<pid>/environ`.

- A `harness` of a version that has the handover hands over to that clone's bootstrap (`.agents/harness/bin/bootstrap`; in the harness repository
  `src/agents_harness/bin/bootstrap`) with the same arguments even when called by name, and says in one line that it handed over. When it is the same as the pinned version, nothing changes.
  `version`, `hook`, `--version` and `--help` are not handed over
  (→ [docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](../decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ) (in Japanese)).
- While an old version without the handover remains on `PATH`, nothing is handed over, because the executables of versions already distributed cannot be changed.
  Type the form `.agents/harness/bin/bootstrap <subcommand>`, or restart the session (`.agents/harness/bin/bootstrap restart --resume`).
  After the restart, the `PATH` of the new session holds the pinned version of that time.
- The "running package" line of `harness version` and item T17 of `harness doctor` tell you that the executable run by name differs from the pinned one.

# PATH of a newly started Worker pane

A newly started pane also has on its `PATH` the executable of the version pinned by the clone at the time it started. If you open a pane with
`harness workers add`, `harness start` or `harness restart --worker <number> --new` while an existing Worker clone still has an old pin, the name
`harness` in that session runs the old executable even after the clone's pin is raised later. When the old executable has no `tasks`, the `harness tasks report` of the assignment message fails with an unknown subcommand error for `tasks`.

- For a clone whose pin is older than v2.39.0 (the first version that hands over commands typed by name), these three commands stop without opening a pane and name the clone, the pin and how to fix it.
  Run `git pull --ff-only` in that clone to advance the pin, then run the command again (`--check` stops the same way). The one to run it is the session of that clone or a person;
  the Organizer that ran the command does not advance other clones. If that clone has a running Worker, have that Worker run it. `harness restart --resume` is not stopped.
- Clones pinned at v2.39.0 or later behave as before. Even when the pin is raised later, commands typed by name are handed over to the pinned version (the section above).
- The `PATH` of a pane opened before it stopped does not change. As in the section above, type the bootstrap form, or restart after advancing the clone's pin.
- When an assignment record stays "working" (the Worker could not run `harness tasks report` and reported with `harness message`), the Organizer ends it with `harness tasks withdraw`.
  `harness tasks accept` refuses an assignment with no report.

(→ [docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](../decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする) (in Japanese))

# Checking after an upgrade

`harness version` shows the pinned version and the installed version, and `harness doctor` shows what takes effect and what does not.
Role prompts are read at startup, and some changes to the wiring do not take effect until a restart. Restart running sessions.
