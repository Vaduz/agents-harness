# Upgrading

[日本語](../upgrade.md#バージョンアップ)

This document gives the steps for upgrading a repository that has the harness (the "installed repository" below) and
the CLI on your terminal. For installing, see
[docs/en/install.md / Installing the harness](./install.md#installing-the-harness).

Three things are upgraded, and each is updated in a different way.

| Target | What changes | How it is updated |
| --- | --- | --- |
| The version pinned in the installed repository | The harness files (bootstrap, git hooks, harness documents, skills, role prompts, wiring) and the version pin | In the push flow, the automatic upgrade at the start of a Claude session; in the Pull Request flow (the default), a Pull Request by the Organizer. Either way with `harness sync --to` |
| seed | Files the installed repository owns and edits, such as the README, `AGENTS.md`, and the configuration template | `harness install` or `harness template apply` |
| The CLI on your terminal | The `harness` that runs outside a repository (`harness init` when you prepare a repository) | `mise use -g` |

# What to read before upgrading

The section "After upgrading" of each Release body says what a person who upgrades has to do: what you will see and
what to do. A Release that needs something done before upgrading also has "Before upgrading". The list is in
[Releases](https://github.com/Vaduz/agents-harness/releases).

When you upgrade over several versions at once, read the body of every Release after the version you have pinned.
`harness version` shows the pinned version.

The following command prints those bodies from the oldest. Set `from` to the tag of the version you have pinned.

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

# Upgrading the installed repository

Who upgrades depends on the setting `[tasks] flow`, which selects the flow of work.

- Pull Request flow (the default): the Organizer takes the upgrade in with a Pull Request.
- Push flow (`[tasks] flow = "push"`): the harness upgrades itself at the start of a Claude session.

In the Pull Request flow, the upgrade is taken in as follows.

1. After accepting an assignment, the Organizer checks for a new Release.
2. It runs `harness sync --to <tag>` on a branch and commits.
3. It opens a Pull Request and merges it.
4. Worker clones receive the upgrade by taking in the default branch at the start of their next assignment.

In a repository without an Organizer, the owner takes it in with a Pull Request in the same way.
At the start of a session, a clone only tells you that there is a new Release. It writes nothing and makes no commit.

The reason for this form is in
[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](../decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)
(in Japanese).

## Automatic upgrade

Only the push flow has an automatic upgrade.

At the start of a Claude session, the harness upgrades itself to the latest Release and commits only the files that
changed. It does not push.

The latest Release is chosen according to your mise setting `minimum_release_age`.
By default, nothing is upgraded automatically until 24 hours have passed since the Release was made. A shorter value in
your global settings makes the upgrade come sooner by the same amount.

A session that is told it has been upgraded restarts with the following command, because the bodies of the hooks
change.

```bash
.agents/harness/bin/bootstrap restart --resume
```

A `harness` called by name may still be the old version of the time the session started. For that reason, type the
bootstrap form, which starts the pinned version.

The conditions under which it does not upgrade are in
[When the automatic upgrade does not happen](#when-the-automatic-upgrade-does-not-happen).

## Upgrade at once

In the Pull Request flow, create a branch first and bring the commit in with a Pull Request.

1. Run sync with the tag.

   ```bash
   harness sync --to <tag>
   ```

2. Check what was staged.

   ```bash
   git diff --cached
   ```

3. Commit.

The other arguments, such as the form without a tag, are in [docs/en/commands.md / sync](./commands.md#sync).

sync stages the files it delivered, rewrote, or deleted with `git add`, naming their paths. It does not commit.
It does not touch changes that were staged before the sync or edits that are not staged. The "next steps" in its output
say the number of staged files.

When an agent runs these, it runs `git add` and `git commit` as single commands each.
The guard that protects the pin stops a `for` loop that receives the path of the version pin, and a redirect whose
target is a variable.

## Turning off the automatic upgrade

Write these two lines in `.config/agent-harness.toml`.

```toml
[harness]
auto_update = false
```

You are still told that there is a new Release.

In the Pull Request flow, nothing is upgraded automatically anyway. With `false`, the Organizer takes a Release in only
when the user asks.

# Receiving seed updates

Seeds belong to the repository. They do not change when you upgrade the harness, including by the automatic upgrade at
the start of a session. Receive updates with these steps.

1. Look at the result of each unit.

   ```bash
   harness template apply --check
   ```

2. Apply.

   ```bash
   harness template apply
   ```

3. Check the contents with `git diff --cached` and commit.

How to merge seeds you edited, decline units you do not need, and record files that could not be applied is in
[docs/en/commands.md / template](./commands.md#template) (the output of `harness template -h`).

`harness template apply` stages the files and the record it wrote with `git add`, naming their paths. It does not
commit.

- It stages the files it placed, overwrote, or merged, the files recorded with `--resolved`, and the record it wrote.
- It does not stage files it skipped because they could not be applied, or results written under `tmp/`.
- It does not touch changes staged before the apply or edits that are not staged.
- `--check` stages nothing and lists the paths that would be staged.

## Applying with harness install

`harness install` installs the pinned version, applies the seeds bundled in that version, and stages them in the same
way.

`harness install` does not apply seeds in these cases.

- A repository without the record of applied seeds (`.config/agent-harness-template.toml`).
- In CI (the environment variable `CI` or `GITHUB_ACTIONS` is `true` and so on).
- In a Claude Code cloud session (the environment variable `CLAUDE_CODE_REMOTE` is `true`).

The first run in a repository without the record places all the missing seeds, so a person does it. Agents can run
`harness install` without confirmation.

Look with `harness template apply --check`, decline the units you do not need, and then run `harness template apply`.
A repository made by `harness init` with its seeds applied (without `--no-template`) has the record.

## Copies of dropped seeds

A version may replace a seed with a file that the harness manages, or drop it. The sync of that version treats the
copies placed earlier as seeds as follows.

- It deletes copies you have not edited (still as the harness placed them).
- It keeps copies you edited, and copies in a repository that declined the unit of that seed.
- It also keeps a file of the same name that the repository made on its own.

The kept copies appear in the sync list as "copies of earlier seeds that were edited or whose unit was declined".
Delete them by hand if you do not need them.

## The tmux layout

The tmux layout `.agents/harness/tmuxp.yaml` belongs to the harness and gets new content with each upgrade.
When `.config/tmuxp.yaml` exists, `harness start` reads that one.

sync deletes a `.config/tmuxp.yaml` that is still the seed the harness placed.
Copies you edited, and copies in a repository that declined the unit of the tmuxp seed, stay. "next steps" says that
you may delete them.

To switch to the layout of the harness, delete that copy and then run `harness start`.

When a start line of your own layout names the path of a file that an upgrade removed, sync says so in "next steps".
The automatic upgrade shows the same text at the end of its success message.

# Upgrading the CLI

Run `mise use -g github:Vaduz/agents-harness@<version>` in your terminal.

It changes only the CLI that runs outside a repository, such as `harness init` when you prepare a repository.
The version that runs inside a repository does not change.

To make a new repository, you do not have to upgrade the CLI first.
`harness init` without a version pins the latest Release and applies the seeds of that version even when the CLI is
old. `--version <tag>` sets the version to pin.

The latest Release can be older than the running CLI, for example when a setting that does not use recently published
Releases hides a new Release. In that case `harness init` pins the version of the running CLI.

# Checking after an upgrade

1. Check the pinned version and the installed version with `harness version`.
2. Check which items are in effect and which are not with `harness doctor`.
3. Restart running sessions. Role prompts are read at startup, and some changes to the wiring do not take effect until
   a restart.

`harness watch` restarts the old sessions that are left after you upgrade a CLI (`claude`, `codex`)
(→ [docs/en/dashboard.md / Automatic restart of sessions that are behind](./dashboard.md#automatic-restart-of-sessions-that-are-behind)).

## Trust the Codex hooks again

When sync changed `.agents/hooks.json`, trust it again in the hook review the next time you start Codex.
When the content changes, the trust hash no longer matches and Codex asks for a review.

Until you trust it again, Codex is in this state.

- The guard does not work.
- The messages in the outbox of a session are not delivered.
- No notices of held messages are received.

# When you use several clones

In the Pull Request flow, clones make no upgrade commit. Their pin goes up when they take in the default branch after
the Organizer's Pull Request is merged.

In the push flow, each clone makes its own commit. The version it pins is the same as origin's pin or newer.
main is taken in by rebase. git drops your own commit that has the same content as a commit that reached main first.

A clone whose pin origin raised first does not upgrade; it only tells you. Taking origin in makes its pin origin's.

Write a configuration key added by a new version after all clones are at that version.
`harness doctor` of an earlier version reports a key it does not know as a defect of T02.

# When something does not work

## When the automatic upgrade does not happen

Nothing is upgraded automatically in these cases.

- The repository uses the Pull Request flow (→ [Upgrading the installed repository](#upgrading-the-installed-repository)).
- You set `auto_update = false` (→ [Turning off the automatic upgrade](#turning-off-the-automatic-upgrade)).
- The time of `minimum_release_age` (24 hours by default) has not passed since the Release was made
  (→ [Automatic upgrade](#automatic-upgrade)).

In the push flow, the harness also only tells you and does not upgrade in these cases.

- A file the harness touches (delivered files, wiring, the version pin) has uncommitted changes.
- A merge or rebase is in progress.
- The pin on origin's default branch is newer than the pin of that clone.
- In an earlier session, the automatic upgrade to the same version could not be committed.

When origin's pin is newer, run `git pull --ff-only` as the message says.
Just before upgrading, the harness runs `git fetch` on origin's default branch and checks it.

This `git fetch` asks no questions in a terminal and gives up after 20 seconds. If it cannot reach origin, it reads the
local `origin/<branch>`.

## When the automatic upgrade cannot be committed

When a check before the commit fails, or a time limit is reached, the harness takes the changes of the upgrade back,
the staging included. The clone is back in its state before the upgrade, so `git pull` works.

The message says what failed, that the changes were taken back, and how to upgrade by hand. The full reason stays in
`.git/agents-harness-auto-update.log`. The same version is not tried at the start of the next session. It is tried
again when a new Release is out.

To upgrade by hand, make the checks before a commit pass and then run `harness sync --to <tag>`.

The changes are taken back differently in two cases.

- For a file that had changes before the upgrade, only the staging is taken back and the working tree is not changed.
  This happens when your own file is where the new version starts to deliver one.
- When the changes cannot be taken back, for example because `.git/index.lock` exists, they stay staged. The message
  names the files that remain.

## When staging fails

`git add` can fail, for example because `.git/index.lock` exists.
In that case, run the `git add` line shown in "next steps" of `harness sync` or `harness template apply`.

## When the version pin file has conflict markers

Even when the version pin file (placed in mise's conf.d) has conflict markers (`<<<<<<<`), the guard works.
`git rebase --abort`, `git rebase --skip`, `git merge --abort`, and `git status` can be run.

Agents cannot fix the pin file directly.
If the conflicting commit is an automatic upgrade commit, skip it with `git rebase --skip`, and origin's pin remains.
The notice at the start of a session and item T13 of `harness doctor` also say how to fix it.

## While an old executable remains on PATH

A session that runs for a long time keeps the `PATH` of the time it started. `mise activate` puts the location of the
pinned version at the front of `PATH`. So after an upgrade, the name `harness` typed in that session still runs the old
executable.

Hooks go through bootstrap, so they run the pinned version.

The "running package" line of `harness version` and item T17 of `harness doctor` tell you that the executable run by
name differs from the pinned one. The `PATH` in `/proc/<pid>/environ` shows the version of the executable that is left
on `PATH`.

A new version of `harness` run by name hands over to the bootstrap of that clone with the same arguments, and says so
in one line.

- The bootstrap is `.agents/harness/bin/bootstrap`. In the harness repository it is `src/agents_harness/bin/bootstrap`.
- When the version is the same as the pinned one, there is no handover and nothing changes.
- `version`, `hook`, `--version`, and `--help` are not handed over.

When an old version without the handover remains on `PATH`, do one of the following, because executables that were
already distributed cannot be changed.

- Type the form `.agents/harness/bin/bootstrap <subcommand>`.
- Restart the session with `.agents/harness/bin/bootstrap restart --resume`. The `PATH` after the restart holds the
  pinned version of that time.

The decision on the handover is in
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](../decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)
(in Japanese).

## PATH of a newly started Worker pane

The `PATH` of a pane holds the executable of the version that the clone pins at the time the pane starts.
If you open a pane with one of these commands while the pin of a Worker clone is old, the name `harness` runs the old
executable even after the pin is raised.

- `harness workers add`
- `harness start`
- `harness restart --worker <number> --new`

When the old executable has no `tasks`, the `harness tasks report` in the assignment message fails with an unknown
subcommand error for `tasks`.

For a clone whose pin is older than v2.39.0, these three commands open no pane. v2.39.0 is the first version that hands
over commands typed by name.

The command ends with the clone, the pin, and how to fix it. The same applies to
`--check`.
`harness restart --resume` is not stopped by this condition.

To fix it, run `git pull --ff-only` in that clone to raise the pin, and run the command again.
The session of that clone or a person runs it. The Organizer does not change other clones. If that clone has a running
Worker, have that Worker run it.

In a clone pinned at v2.39.0 or later, commands typed by name are handed over to the pinned version even when the pin
is raised later.

The `PATH` of a pane that was opened while the pin was old does not change when the pin is raised. In that pane, type
the bootstrap form, or restart after raising the pin.

An assignment record can stay "working". This happens when the Worker could not run `harness tasks report` and reported
with `harness message`. The Organizer ends the assignment with `harness tasks withdraw`.
`harness tasks accept` does not take an assignment with no report.

The decision on this behavior is in
[docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](../decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)
(in Japanese).
