# Upgrading

[日本語](../upgrade.md#バージョンアップ)

These are the steps to bring a repository with the harness (the "installed repository" below) and the CLI installed on your
machine to a new version. For installing, see
[docs/en/install.md / Installing the harness](./install.md#installing-the-harness).

Three things are upgraded, and each is updated in a different way.

| Target | What changes | How it is updated |
| --- | --- | --- |
| The version pinned in the installed repository | The harness files (bootstrap, git hooks, harness documents, skills, the prompts of each role, hook settings) and the version pin | In the push flow, the automatic upgrade at the start of a Claude session; in the Pull Request flow (the default), a Pull Request by the Organizer. Both use `harness sync --to` |
| Seeds | Files the installed repository edits, such as the README, `AGENTS.md` and the configuration template | `harness install` or `harness template apply` |
| The CLI installed on your machine | The `harness` that runs outside a repository (such as `harness init` when you prepare a repository) | `mise use -g` |

# What to read before upgrading

The name of a version is `v<major>.<minor>.<patch>`. A patch is a fix of checks or documents, a minor version changes
the update procedure of the repositories that have the harness, and a major version cannot be received with
`harness sync` alone and needs manual work in those repositories.

The section "After upgrading" of each Release body says what a person who upgrades has to do: what will look different and
what to do. A Release that needs something done before upgrading also has "Before upgrading". The list is in
[Releases](https://github.com/Vaduz/agents-harness/releases).

When you upgrade over several versions at once, read the body of every Release after the version you have pinned.
`harness version` shows the pinned version.

The following command shows the bodies of those Releases from the oldest. Set `from` to the tag of the version you have pinned.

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

Who upgrades is decided by the setting `[tasks] flow`, which selects the flow of work.

- Pull Request flow (the default): the Organizer brings the upgrade in with a Pull Request.
- Push flow (`[tasks] flow = "push"`): the harness upgrades itself at the start of a Claude session.

The steps in the Pull Request flow are as follows.

1. After accepting a task, the Organizer checks for a new Release.
2. It runs `harness sync --to <tag>` on a branch, runs `template apply` if "next steps" names it, and commits.
3. It opens a Pull Request and merges it.
4. Worker clones receive the new version by pulling the default branch at the start of their next task.

In a repository without an Organizer, the owner brings it in with a Pull Request in the same way.
In the Pull Request flow, no clone writes or commits anything at the start of a session. It only tells you that there is a new Release.

The reason for this form is in
[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](../decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)
(in Japanese).

## Automatic upgrade

Only the push flow has an automatic upgrade.

At the start of a Claude session, the harness upgrades to the latest Release and commits only the files that changed. It does not push.

The latest Release is chosen according to your mise setting `minimum_release_age`.
By default, nothing is upgraded automatically until 24 hours have passed since the Release was made. A shorter value in
your global settings makes the upgrade come sooner by the same amount.

Upgrading changes the bodies of the hooks. A session that is told it has been upgraded restarts with the following command.

```bash
.agents/harness/bin/bootstrap restart --resume
```

A `harness` run by name alone inside a session may still be the old version of the time the session started. For that reason,
run it by naming bootstrap, which starts the pinned version.

The conditions under which it does not upgrade are in
[When the automatic upgrade does not happen](#when-the-automatic-upgrade-does-not-happen).

## Upgrade at once

In the Pull Request flow, create a branch first and bring the commit in with a Pull Request.

1. Run sync with the tag.

   ```bash
   harness sync --to <tag>
   ```

2. If "next steps" says to apply the seeds, do it.

   ```bash
   .agents/harness/bin/bootstrap template apply
   ```

3. Check what was staged.

   ```bash
   git diff --cached
   ```

4. Commit.

Seeds that are older than the version can keep links to headings that were renamed, and the checks before the commit then fail.

When you omit the tag after `--to`, it goes to the latest Release. The arguments are described in [docs/en/commands.md / sync](./commands.md#sync).

sync stages the files it distributed, rewrote or deleted with `git add`, naming their paths. It does not commit.
"next steps" in the output says how many files were staged.
It does not touch changes that were staged before the sync or edits that are not staged. The following cases are exceptions.

- When the version pin and record files (.config/mise/conf.d/agents-harness.toml, .agents/harness/harness-pin.toml) have uncommitted changes, it stages them too.
- In a file where the harness updates some keys, such as `.claude/settings.json`, the whole file is staged when sync rewrites it, and your local edits in that file are included.

When an agent runs these, it runs `git add` and `git commit` as separate single commands.
The guard that protects the pin stops a command that passes the path of the version pin to `for` or adds a redirect whose target is a variable.

## Turning off the automatic upgrade

Write these two lines in `.config/agent-harness.toml`.

```toml
[harness]
auto_update = false
```

You are still told that there is a new Release.

In the Pull Request flow, nothing is upgraded automatically anyway. With `false`, the Organizer brings a Release in only
when the user asks.

# Receiving seed updates

Seeds are files the repository manages. They do not change when you upgrade the harness, including by the automatic upgrade at
the start of a session. Receive updates with these steps.
When the seeds are older than the version, "next steps" of `sync`, and the notice of an automatic upgrade that was committed,
name these steps. A repository without the record of applied seeds gets no such line; its first run is in
[Applying with harness install](#applying-with-harness-install).

1. Check the result of each unit.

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

The two settings files (`.config/agent-harness.toml` and `.config/agent-harness-cases.toml`) no longer conflict when the template
changes the comment of a key for which the repository wrote a value, or adds comment lines where `harness config set` added the line of
a value: the value stays above the comment. They still conflict when the template changes the default or the name of a key you wrote,
when both changed the same comment, and when the table or the order of added lines cannot be decided (such as when you also added a
comment of your own there, or the template also added a key).
For a merged file, the content of the bundled version is also written to a git object. A repository that merged before this was written, another clone and a clone after
`git gc` do not have it, so a second change of the same comment in a later version can conflict there.
When the content of the version in the record cannot be read from the git of this clone, an older version is the base of the merge.
The output then says that removed lines can come back, so check the diff of that file.

If you put the old content back with `git restore` before you commit what was applied, `harness template apply` in another clone later
reports that the file "equals an older version than the one in the record", leaves it unchanged and ends with an error. Run
`harness template apply --resolved <path>` to keep the current content, `--overwrite <unit>` to take the bundled version, or
`--decline <unit>` to stop applying the unit.

`harness template apply` stages the files and the record it wrote with `git add`, naming their paths. It does not commit.

- It stages the files it placed, overwrote or merged, the files recorded with `--resolved`, and the record it wrote.
- It does not stage files it skipped because they could not be applied, or results written under `tmp/`.
- It does not touch changes staged before the apply or other edits that are not staged. It stages merged files and files recorded with `--resolved` including your local edits.
- `--check` stages nothing and lists the paths that would be staged.

## Applying with harness install

`harness install` installs the pinned version with mise and also applies the seeds bundled in that version.
Staging works the same as with `harness template apply`.

`harness install` does not apply seeds in these cases.

- A repository without the record of applied seeds (`.config/agent-harness-template.toml`).
- In CI (the environment variable `CI` or `GITHUB_ACTIONS` is `true` and so on).
- In a Claude Code cloud session (the environment variable `CLAUDE_CODE_REMOTE` is `true`).

The first run in a repository without the record places all the missing seeds. Agents can run `harness install` without
confirmation, so a person does this first run.
Check with `harness template apply --check`. To apply everything, run `harness template apply`.
If you do not need a unit, run `harness template apply --decline <unit>`. That run applies the other units.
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

The tmux layout `.agents/harness/tmuxp.yaml` is a file the harness manages and gets new content with each upgrade.
When `.config/tmuxp.yaml` exists, `harness start` reads that one.

sync deletes a `.config/tmuxp.yaml` that is still the seed the harness placed.
Copies you edited, and copies in a repository that declined the unit of the tmuxp seed, stay. "next steps" says that
you may delete them.
To switch to the layout of the harness, delete that copy and then run `harness start`.

When a start line of your own layout names the path of a file that an upgrade deleted, sync says so in "next steps".
The automatic upgrade shows the same text at the end of its success message.

# Upgrading the CLI

Run `mise use -g github:Vaduz/agents-harness@<version>` in your terminal.

It changes only the CLI that runs outside a repository. `harness init` when you prepare a repository is such a case.
The version that runs inside a repository does not change.

To make a new repository, you do not have to upgrade the CLI first.
`harness init` without `--version` pins the latest Release and applies the seeds of that version even when the CLI is old.
`--version <tag>` sets the version to pin.

The latest Release can look older than the running CLI, for example when a setting that does not use recently published
Releases (mise's `minimum_release_age`) excludes a new Release.
In that case `harness init` pins the version of the running CLI.

# Checking after an upgrade

1. Check the pinned version and the installed version with `harness version`.
2. Check which items are in effect and which are not with `harness doctor`.
3. Restart running sessions. Prompts are read at startup, and some changes to the hook settings do not take effect until a restart.

`harness watch` restarts the old sessions that are left after you update a CLI (`claude`, `codex`)
(→ [docs/en/dashboard.md / Automatic restart of sessions that are behind](./dashboard.md#automatic-restart-of-sessions-that-are-behind)).

## Trust the Codex hooks again

When sync changed `.agents/hooks.json`, trust it again in the hook review the next time you start Codex.
When the content changes, the trust hash no longer matches and Codex asks for a review.

Until you trust it again, Codex is in this state.

- The guard does not work.
- The messages in the outbox of a session are not delivered.
- No notices of held messages are received.

# When you use several clones

In the Pull Request flow, clones make no upgrade commit. Their pin goes up when they pull the default branch after the
Organizer's Pull Request is merged.

In the push flow, each clone makes its own commit. The version it pins is the same as origin's pin or newer.
Pull main with rebase. When a commit with the same content as yours is already on main, git leaves your commit out.

A clone whose pin origin raised first does not upgrade; it only tells you. Pulling origin makes its pin origin's value.

Write a configuration key added by a new version after all clones are at that version.
`harness doctor` of an earlier version reports a key it does not know as a `defect` of T02.

# When something does not work

## When the automatic upgrade does not happen

Nothing is upgraded automatically in these cases.

- The repository uses the Pull Request flow (→ [Upgrading the installed repository](#upgrading-the-installed-repository)).
- You set `auto_update = false` (→ [Turning off the automatic upgrade](#turning-off-the-automatic-upgrade)).
- The time of `minimum_release_age` (24 hours by default) has not passed since the Release was made
  (→ [Automatic upgrade](#automatic-upgrade)).

In the push flow, the harness also only tells you and does not upgrade in these cases.

- A file the harness rewrites (distributed files, hook settings, the version pin) has uncommitted changes.
- A merge or rebase is in progress.
- The pin on origin's default branch is newer than the pin of that clone.
- In an earlier session, the automatic upgrade to the same version could not be committed.

When origin's pin is newer, take it in with the command that the message shows.
Just before upgrading, the harness runs `git fetch` on origin's default branch and checks it.
This `git fetch` does not ask for input in the terminal and times out after 20 seconds. If it cannot fetch, it reads the
local `origin/<branch>`.

## When the automatic upgrade cannot be committed

When a pre-commit check fails, or a time limit is reached, the harness reverts the changes of the upgrade, the staging included.
The clone is back in its state before the upgrade, so `git pull` works.

The message says what failed, that the changes were reverted, and how to upgrade by hand. The full reason stays in
`.git/agents-harness-auto-update.log`. The same version is not tried at the start of the next session. It is tried
again when a new Release is out.

To upgrade by hand, run `harness sync --to <tag>`, run `template apply` if "next steps" names it, and commit.
If the pre-commit checks fail, correct what they report.

The changes are reverted differently in two cases.

- For a file that had changes before the upgrade, only the staging is reverted and the working tree is not changed.
  This happens when your own file is where the new version starts to distribute one.
- When the changes cannot be reverted, for example because `.git/index.lock` exists, they stay staged. The message
  names the files that remain. Remove the cause, run `.agents/harness/bin/bootstrap sync` and follow its "next steps".

## When staging fails

`git add` can fail, for example because `.git/index.lock` exists.
In that case, run the `git add` line shown in "next steps" of `harness sync` or `harness template apply`.

## When the version pin file has conflict markers

When the version pin file (.config/mise/conf.d/agents-harness.toml) has conflict markers (`<<<<<<<`) and the version of the pin line
is installed on the machine, the guard still works, and `git rebase --abort`, `git rebase --skip`, `git merge --abort` and
`git status` can be run. The version used is that of the first pin line: in a rebase the side rebased onto, in a merge your own side.

When that version is not installed, the guard denies these commands too.
Running the command in [When the pinned version is not installed](#when-the-pinned-version-is-not-installed) installs that version,
and the guard starts. While the pin file has conflict markers, the command ends with exit code 1, and it does not set
`core.hooksPath` or apply seeds. Run it again after the conflict is resolved.

Agents cannot edit the pin file directly.
During a rebase, if the conflicting commit is an automatic upgrade commit, skip it with `git rebase --skip`, and origin's pin
remains. For any other commit run `git rebase --abort`, and during a merge run `git merge --abort`.
During a cherry-pick, a revert or `git am`, run its own `--abort`.
The notice at the start of a session, item T13 of `harness doctor`, and the output of `harness sync` and `harness init` also say
how to fix it.

While the file has conflict markers, `harness sync` without `--to` writes and stages nothing, with `--check` too, and ends with
exit code 2. `harness init` writes nothing and ends with exit code 1.

When no operation is in progress, as when the markers are already in a commit, write the file anew with the command below.
`<tag>` is the newer of the two versions between the markers. If that version is not installed, mise installs it.

```sh
.agents/harness/bin/bootstrap sync --to <tag>
```

The rewritten file is staged, so check it and commit.

## When the list of distributed files has conflict markers

When the list of files distributed before (.agents/harness/harness-pin.toml) has conflict markers, `harness sync` without `--to` writes and stages
nothing, with `--check` too, ends with exit code 2 and prints the way out. `harness init` ends with exit code 1. During a rebase or a merge, the
way out is the same as for the version pin file.

With no operation in progress, write the record anew with the following command. The record holds no version, so `<tag>` is the pinned version.
When the version pin file has markers too, one run of [its way out](#when-the-version-pin-file-has-conflict-markers) repairs both.

```sh
.agents/harness/bin/bootstrap sync --to <tag>
```

sync deletes files that are on this list, so the rewritten list keeps only the entries that are on both sides of the markers. The file of an entry
on one side only may be one the harness placed, or one the repository has since made its own, and it is not deleted. Those that are left are listed
at the end, and `sync` does not delete them later either. If they are not the repository's own, delete them and commit.

If a side cannot be read as TOML, nothing is written and the exit code is 1. Delete .agents/harness/harness-pin.toml and run the same command again:
it writes the record anew without deleting any file distributed before.

If the pinned version does not have this way out, run `sync --to <a version that has it>`. The pin changes, and the `sync` it hands over to prints
the conflict in the record and stops with exit code 2, so run the same command once more.

## When the pinned version is not installed

While the pinned version is missing from the machine, the guard denies tool calls. The guard does not install it.
When the pin changes inside a running session (for example, right after `git pull`), the next tool call gets this deny.

Run the command in the deny reason on its own, then repeat the blocked call.

```bash
.agents/harness/bin/bootstrap install
```

The guard stops this command when `cd`, `&&`, `;`, a pipe, a redirection or an environment variable is added to it.
When the install directory exists but `harness` in it is missing or cannot be run, the same command installs it again.

## While an old executable remains on PATH

A session that runs for a long time keeps the `PATH` of the time it started. `mise activate` puts the directory of the
pinned version at the front of `PATH`. So after an upgrade, running the name `harness` in that session still runs the old
executable of the time it started.
Hooks use bootstrap, so they run the pinned version.

The "running package" line of `harness version` and item T17 of `harness doctor` tell you that the executable run by name
differs from the pinned one. The `PATH` in `/proc/<pid>/environ` shows the version of the executable that is left on `PATH`.

A new version of `harness` run by name hands over to the bootstrap of that clone with the same arguments, and says so
in one line.

- The bootstrap is `.agents/harness/bin/bootstrap`. In the harness repository it is `src/agents_harness/bin/bootstrap`.
- When the version is the same as the pinned one, there is no handover and nothing changes.
- A run with no argument, an argument that starts with `-` (such as `--version` or `--help`), and `help`, `version` and `hook` are not handed over.

When an old version without the handover remains on `PATH`, do one of the following, because executables that were
already distributed cannot be changed.

- Run the form `.agents/harness/bin/bootstrap <subcommand>`.
- Restart the session with `.agents/harness/bin/bootstrap restart --resume`. The `PATH` after the restart holds the
  pinned version of that time.

The decision on the handover is in
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](../decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)
(in Japanese).

## PATH of a newly started Worker pane

The `PATH` of a pane holds the executable of the version that the clone pins at the time the pane starts.
If you open a pane with one of these commands while the pin of a Worker clone is old, the name `harness` runs the old
executable even after you raise the pin.

- `harness workers add`
- `harness workers open`
- `harness start`
- `harness restart --worker <number> --new`
- `harness restart --worker <number> --closed` that restarts the pane

When the old executable has no `tasks`, the `harness tasks report` in the assignment message fails with an unknown
subcommand error for `tasks`.

When a clone has a pin older than v2.39.0, these commands exit without opening a pane. v2.39.0 is the first version that hands over
commands run by name.

- `harness workers add`, `harness workers open` and `harness restart --worker <number>` open no pane for that clone, and show the clone, the pin and how to fix it. The same applies to `--check`.
- `harness start` exits without starting tmux, and shows the clones concerned, their pins and how to fix them. `harness start --check` lists the clones concerned and exits with code 1.

`harness restart --resume` is not stopped by this condition.

To fix it, run `git pull --ff-only` in that clone to raise the pin, and run the command again.
The session of that clone or a person runs it. The Organizer does not change other clones. If that clone has a running
Worker, have that Worker run it.

In a clone pinned at v2.39.0 or later, commands run by name are handed over to the pinned version even when you raise the pin later.

The `PATH` of a pane that was opened while the pin was old does not change when you raise the pin. In that pane, run it by
naming bootstrap, or restart after raising the pin.

When a Worker cannot run `harness tasks report` and reports with `harness message`, the task record stays "working".
The Organizer ends that task with `harness tasks withdraw`. `harness tasks accept` does not take a task with no report.

The decision on this behavior is in
[docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](../decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)
(in Japanese).
