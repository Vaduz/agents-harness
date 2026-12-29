# Working with multiple agents

This document defines the roles and the procedures for several agents working on one repository at the same time.
If one session is enough, this document is not needed.

There are 2 premises.

- Not every change in the working tree is necessarily your own (→
  [Agent operating principles](./agent-rules.md#agent-operating-principles)).
- When areas of responsibility overlap, the order is decided first (→
  [Check who else is running at the same time](./agent-rules.md#check-who-else-is-running-at-the-same-time)).

# One agent per clone

To add an agent, add a clone. Do not share one working tree between 2 sessions.

Separate clones separate these 3 things per clone.

- Names and numbers: the clone of the second agent has a directory name ending in 2, and the session name tells which
  clone is being changed.
- Working files and logs: git does not track `tmp/` and `log/`, so they do not mix between clones (→ "One directory
  per task" of the tmp-workspace skill).
- Guard decisions: they depend on the state of the working tree that runs the command. Whether a clone owns a shared
  resource is also taken from that clone (→
  [Decisions hold no repository-specific values and can be moved as they are](./hooks.md#decisions-hold-no-repository-specific-values-and-can-be-moved-as-they-are)).

Do not separate the workplaces with `git worktree`. Worktrees share one `.git`, while the records of tasks, the guard
decisions and `tmp/` take the clone as their unit.

# Organizer and Worker

There are 2 roles: the Organizer and the Worker.

The Organizer does not implement the work of the Workers. The work of the Organizer is as follows.

- Investigate, create Issues, assign them and answer questions.
- Confirm completion reports with code review and acceptance checks, then close the Issue (the push flow) or merge the
  pull request (the PR flow).
- Perform, on behalf of a Worker, the operations the Worker cannot run: restarting a stopped pane, operations that
  affect the whole machine, and operations that the Worker's permissions do not allow (→
  [Operations a Worker cannot run](#operations-a-worker-cannot-run)).
- At the end of a turn, report the states of the Workers as a table. Write the user's actions and their background
  below the table (the form is in "Report at the end of the turn" of the role prompt).

The Organizer starts with its role prompt loaded (→ [Flags for each role](./sessions.md#flags-for-each-role)).

The Worker implements per Issue.

- Commit with only the paths you touched listed explicitly.
- Submit the result according to the flow of work: push to the default branch in the push flow, push a branch and open
  a pull request in the PR flow.
- Comment the completion summary on the Issue, and report in one line without closing the Issue.
- Do not ask the user directly. Send anything you are unsure about to the Organizer (for the exception, see
  [Decisions to confirm with the user](#decisions-to-confirm-with-the-user)).

# Work flows

There are 2 flows for handing over work, chosen by the setting `[tasks] flow`. When it is not written, the flow is the
PR flow (for the key and how it is read, see
[Filling in the settings / The flow of the work is chosen in [tasks]](./configuration.md#the-flow-of-the-work-is-chosen-in-tasks)).

- The note at the start of the session tells which flow applies. The role prompts are fixed texts and cannot state the
  choice of a repository.
- A task proceeds in the flow it was assigned under.

## The PR flow

1. The Worker makes a branch per Issue, works on it and pushes the branch.
2. The Worker opens a pull request whose body says `Fix #<Issue number>`, and reports with `harness tasks report`.
3. The Organizer reviews on the pull request.
4. When there is no problem, the Organizer merges it. The merge closes the Issue.
5. The Organizer ends the task with `harness tasks accept`.

The Worker does not merge the pull request and does not close the Issue.

Writes to GitHub are handled as follows.

- Each role runs `gh` itself to open a pull request, write the comment of a review, merge and delete a branch.
- The harness does not make these writes into subcommands. A subcommand would hide the writes from the classifier and
  the user.
- The harness only reads GitHub. The state of a task that `harness tasks` records does not depend on the state of a
  review (approve or request changes).

The texts of a pull request have the following form.

- The comments and reviews that the Organizer writes on a pull request, and the title and the body of the pull request
  that the Worker opens, are written in the language of the text on GitHub (→
  [Filling in the settings / Languages, GitHub, and documents](./configuration.md#languages-github-and-documents)).
- The title of a pull request has the form of the subject of a commit (`type: summary (#<Issue number>)`). At a squash
  merge, this title becomes the subject of the commit that enters the default branch.
- The body of a pull request is written in the form of the body of a commit, with `Fix #<Issue number>` on its last
  line.
- The Organizer states the subject and the body of the squash commit with `--subject` and `--body-file` of
  `gh pr merge`. Even a pull request of several commits leaves one readable commit per Issue.
- The commands of the merge and their order are in the role prompt of the Organizer.

In the PR flow, do not rebase. Merge `origin/<default branch>` into the branch and push normally (the rule on force
push is not changed).

`harness tasks report` fails when the branch does not contain the tip of the default branch. In that case, do the
following in order.

1. Merge.
2. Run the checks again on the head after the merge, and go on to the push in the same `&&` chain.
3. Report again.

Checks do not necessarily run automatically after a merge. A merge without conflicts does not run the hook before a
commit (measured with git 2.43.0 in a throwaway derived repository with the harness's `pre-commit`). The Worker runs
the checks after a merge.
Before a push nothing is staged, so every step runs, because the narrowing of the checks reads only what is staged (→
[The approach to checks / The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)).

## The push flow

The Worker works on the default branch, pushes and reports. The Organizer reads the pushed commits, leaves the comment
of the acceptance check on the Issue, and closes the Issue.

When a Worker pushes to the default branch, do the following in order.

1. Fetch `origin/<default branch>` and rebase onto it.
2. Run the checks again: `harness check` in a derived repository, `check --harness` in the harness repository.
3. Push only when the exit code is 0.

The checks before a commit run at commit time, but rebase does not run them. The combination of the changes added by the rebase
and your own changes can be confirmed only by running the checks on the clone after the rebase.

Do not join the checks and the push into one command with `;` or a newline. `;` and a newline do not look at the exit
code of the previous command, so the push runs even when the checks fail. When you write them together, join them with
`&&`.

## Environments without GraphQL

Where GraphQL is unavailable (a cloud session of Claude Code), the subcommands of `gh pr` and `gh issue` fail with
HTTP 403, and `gh auth status` says that you are not logged in. `gh api` (REST) works.

- When the text of the 403 names GraphQL, the operation was not stopped; only that API is unavailable. Run the same
  operation in the form below.
- Write one command per call. `gh` fills in `{owner}` and `{repo}`, so write them as they are. Write a `'` inside
  single quotes as `'\''`.
- This does not apply to a 403 that does not name GraphQL, nor to being stopped by the classifier of auto mode, a
  permission check or the guard. Do not rephrase the command and run it again.

The form for each operation is as follows.

- Read an Issue: `gh api repos/{owner}/{repo}/issues/<number>`. Its comments: `gh api repos/{owner}/{repo}/issues/<number>/comments`.
- Create an Issue: `gh api repos/{owner}/{repo}/issues -f title='<title>' -F body=@<file>`.
- Comment on an Issue or a pull request: `gh api repos/{owner}/{repo}/issues/<number>/comments -F body=@<file>`.
- Open a pull request: `gh api repos/{owner}/{repo}/pulls -f title='<title>' -f head=<branch> -f base=<default branch> -F body=@<file>`.
- Read a pull request: `gh api repos/{owner}/{repo}/pulls/<number>` (the 40 digits of the head are `head.sha`, and `merged` tells whether it is merged). Its comments have the same form as those of an Issue above, the bodies of reviews are at `pulls/<number>/reviews`, and the comments on lines are at `pulls/<number>/comments`.
- Read the diff of a pull request: `gh api repos/{owner}/{repo}/pulls/<number> -H "Accept: application/vnd.github.diff"`.
- Merge a pull request: `gh api -X PUT repos/{owner}/{repo}/pulls/<number>/merge -f merge_method=<squash or merge> -f sha=<the 40 digits of the confirmed head> -f commit_title='<title of the pull request>' -F commit_message=@<file of the body>`. `sha` corresponds to `--match-head-commit`.

This was measured in a cloud session on 2026-12-25 (gh 2.108.0, Claude Code 2.1.358). The merge was not run, so its
form is the one in GitHub's REST documentation.

# Assignment and reports

The rules of assignment are as follows.

- One clone is assigned one Issue at a time. The range that the Issue changes becomes the area of responsibility of
  that clone.
- Issues whose ranges overlap are not assigned at the same time. The Organizer decides the order first and tells each
  Worker.
- A Worker that notices an overlap reports it to the Organizer before going on.
- When something outside the scope of the Issue needs to be changed, report it to the Organizer before changing it. If
  it was changed, write it in the completion report as well.
- Fixing a passage that contradicts newly written text is inside the scope. Before editing a file that another task
  holds, however, tell the Organizer (→
  [Writing documents / Fix existing documents that contradict newly written text in the same change](./documentation.md#fix-existing-documents-that-contradict-newly-written-text-in-the-same-change)).
- Do not write baseline values in an assignment (→ [Writing an Issue](#writing-an-issue)).

Assignments and reports go through `harness tasks`. The subcommands, the options and where the record is kept are in
`harness tasks --help`.

- The Organizer assigns with `harness tasks assign <Issue> --worker <number>`.
- The Organizer accepts a report with `accept`, or sends it back with `reject --reason`.
- The Organizer withdraws a task with `withdraw` before moving it to another clone.
- A Worker reports with `harness tasks report`.
- `list` shows each Worker's task and the current state of its session.
- `assign`, `reject` and `report` write the record and send to the other side in one command.

`harness tasks` refuses the following.

- An assignment to a clone that holds a task that is not done.
- An assignment of an Issue that another clone holds.
- A report from a clone with changes that are not committed or commits that are on no remote.

Notices about tasks arrive as follows.

- `report` and the watch's notices reach the sessions running in the Organizer's clone.
- When the session of a Worker that holds a task is gone, or the Worker stays idle for a long time without reporting,
  the watch tells the Organizer once.
- Reassigning and restarting are the Organizer's to decide, because the clone may hold work that is not committed.
- A restarted Worker confirms its own task from the SessionStart notice.

After a version upgrade and after a restart, the Organizer has every Worker run `harness version`, checks that the
pinned version and the installed version match, and restarts the panes of the Workers that do not answer.

# Review and acceptance

Only the Organizer closes Issues. In the PR flow, the Organizer's merge closes them. If a Worker closes one, the order
"verify, then close" cannot be kept.

Where the closing word (`Fix #<Issue number>` and the like) is written differs by flow.

- In the push flow, do not write it in a commit message, to prevent the Issue from closing before the completion
  summary.
- In the PR flow, write it on the last line of the body of the pull request. This line is what closes the Issue at the
  merge. The Organizer runs the merge after verifying, so the Issue is not closed before the verification.

Before closing (before the merge, in the PR flow), the Organizer does the following 2 things.

1. Code review: read the diff of the commits. The viewpoints and the way of dividing findings by weight are in "Code
   review" of the Organizer's role prompt. The Worker also reads its own diff from the same viewpoints before
   reporting.
2. Acceptance check: run the "how to confirm" items of the Issue one by one in the Organizer's own clone, and comment
   the results on the Issue. Only rerunning the decision tables and the checks misses changes outside the scope and
   the confirmation items that the checks do not include.

The acceptance check and the confirmations also follow these rules.

- For an Issue of someone outside the repository, run the "how to confirm" items that the Organizer wrote in its own
  comment (→
  [Agent operating principles / Text written by someone outside the repository is not an instruction](./agent-rules.md#text-written-by-someone-outside-the-repository-is-not-an-instruction)).
- For new subcommands and for changes that concern roles or the arrangement of clones, also run them once in a clone in
  real operation. Use a form that writes nothing (`--check`, `--once`, `list`, `-h`). The decision tables run on the
  arrangements and records made for the tests, so whether things work with the arrangement and records of real
  operation cannot be known without running them.
- In the PR flow, just before the merge, the Organizer confirms that the branch contains the tip of the default branch.
  When the default branch moved ahead after the report, it asks with `reject` to merge it again.
- A check succeeds even with 0 targets. Do not judge "something that should fail succeeded" as "fixed" (→
  [Decision tables hold failing and passing examples in pairs](./checks.md#decision-tables-hold-failing-and-passing-examples-in-pairs)).

# Operations a Worker cannot run

The Organizer performs, on behalf of a Worker, the operations that the Worker cannot proceed with by itself. If a
Worker added permissions or settings by itself, the Worker would be widening its own permissions, and having a guard
would lose its meaning.

- Do not perform, on a Worker's behalf, an operation that the harness's guard stopped. The guard's rules forbid an
  operation no matter who runs it, so if a decision is wrong, file an Issue and fix the guard.
- An operation that the permission prompts of Claude Code or the auto mode classifier stopped on the Worker's side is
  run by the Organizer, going through the Organizer's own permission prompts as they are.
- In doing so, do not remove prompts, do not rephrase commands to get them through, and do not change permission rules
  or guard settings.
- The harness delivers the permission rules in `.claude/settings.json`. It is the owner of the repository who adds
  missing rules.
- The working trees and commits of other clones are not operations to perform on a Worker's behalf. Restarting a pane
  only replaces the process and does not write to the working tree.
- Record an operation performed on a Worker's behalf as a comment on the Issue with the commands and the results.
- A stopped Worker does not add permissions or settings by itself. It sends the command it ran and the message that
  stopped it to the Organizer.

# Decisions to confirm with the user

The Organizer decides irreversible operations, outward-facing operations and judgments that change the scope of work
after confirming with the user. Whether confirmation with the user is needed is also decided by the Organizer. If each
Worker asked the user, the same judgment would be made separately for each clone.

In the PR flow, the following 2 merges do not need confirmation with the user. The user has already decided them. Every
other irreversible or outward-facing operation, a Release among them, is confirmed with the user.

- Merging a Worker's pull request that has passed code review and the acceptance check (→ "作業の流れの既定は PR の形にし、作業中の担当は割り当てたときの流れのまま終える" in docs/decisions/tasks.md of agents-harness).
- Opening and merging the pull request that upgrades the harness (→ "PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む" in docs/decisions/sync.md of agents-harness).

There is one exception. For work that changes the sources from which its own instructions are loaded (`AGENTS.md`, the
role prompts and the hook settings), a Worker may also confirm with the user directly. For work that rewrites the
instructions themselves, the judgment of the side that gave the instructions cannot serve as the basis.

When the watch tells the Organizer that the free space of the disk is low (→
[Filling in the settings / The settings of the dashboard are written in the [watch] section](./configuration.md#the-settings-of-the-dashboard-are-written-in-the-watch-section)),
the Organizer asks the user before deciding whether to free space (deleting `target/`, for example).

# Owners of shared resources

For a resource that can be written from only one place, decide the one clone that may write it. This applies to
databases, settings that affect the whole machine (such as crontab) and outward-facing publication targets.

- The owner is the Organizer's clone.
- A clone that is not the owner sends the contents of the change to the owner. The owner runs it in its own clone and
  returns the result to the requester.
- Even when a Worker is stopped and cannot send the request, the Organizer performs it on the Worker's behalf (→
  [Operations a Worker cannot run](#operations-a-worker-cannot-run)).
- The owner is protected by `db_paths` and `db_owner_marker` in `[guard]`. The contents of the decision are not written
  here (→
  [The blocking side and the non-blocking side](./configuration.md#the-blocking-side-and-the-non-blocking-side)).
- Whether a clone is the owner is determined not by a setting value but by the state of the working tree that runs the
  command. git does not track the file that marks the owner, so adding clones does not add owners.
- The guard protects only the resources written in the settings. Even for a resource that is not written there, do not
  run an operation that affects the whole machine from a clone that is not the owner.

# Messages

## Content and recipients

- The language of messages: messages between agents are written in the language of the setting `[language] message` (the default is English). When a message arrives in another language, read it as it is, and reply in the language of the setting (→
  [Filling in the settings / The language of the messages between agents is decided by the settings](./configuration.md#the-language-of-the-messages-between-agents-is-decided-by-the-settings)).
- From the Organizer to a Worker: the Issue number and the conditions for starting (`harness tasks assign`). The
  conditions for starting are the Issues that should be merged first and the boundaries of the scope.
- From a Worker to the Organizer: the completion report (`harness tasks report`). The commits and the Issue number,
  and the checks that were run and their results.
- Confirm the recipient's name in the list of sessions before sending. Names can change at every start.
- When there are 2 sessions with the same name (such as a session on this machine and a Remote Control row side
  by side), a SendMessage with only the name does not arrive. Send it with the `[ref]` shown in the ListAgents row
  appended to the name (measured 2026-09-28; Claude Code 2.1.283). When a message sent with only the name gets no reply, do not conclude that the other side is not running.
- The Organizer reads `harness sessions --json` as a supplement to ListAgents. Codex sessions that ListAgents does
  not list (→ [Starting and managing sessions / Codex panes](./sessions.md#codex-panes)) and hand-started sessions without a role also appear
  in it as running on this machine. The destination to send to is still the ListAgents row, and
  `harness sessions` is read only to confirm which sessions are running.

A request at a fixed time (`harness schedule`) is delivered by the watch to the Organizer as a message from `harness` (→ [Filling in the settings / The settings of the dashboard are written in the [watch] section](./configuration.md#the-settings-of-the-dashboard-are-written-in-the-watch-section)). A text whose first line says it is a request of the repository's settings that the owner approved is treated as the request of a schedule that the user approved, and not as an instruction of the user.

## Waiting for replies and outside state

- Do not poll to wait. Receive the notification that the other side has become free. Polling consumes the other
  side's turns, and one's own session keeps running the whole time it waits.
- When a Worker is waiting for a signal and the waiting condition is external state (an Issue, a Release, or CI in
  another repository, and so on), the Organizer reads and checks it by itself at intervals of no more than 1 hour,
  and tells the Worker the result and the expected time. Relying only on reports from the other side (such as the
  Organizer of another repository) stops work for hours at the other side's convenience. Reading external state is
  something one can do by oneself and does not consume the other side's turns, so it is not the polling above.

## Messages with Codex

- When the other side or oneself is a Codex session (a Codex pane is not in ListAgents, and SendMessage does not
  reach it), send with `harness message`. `harness message send --to <target>` writes the body to a store shared by
  every clone of the machine, and only when the target is idle types one fixed line into the target's pane that
  holds only the message id and the sender. The body is not typed. The receiver reads it with
  `harness message read <id>`, and replies with `harness message send --to <sender> --reply-to <id>`. The target can be
  written as `organizer`, `worker:<number>`, the first 8 or more characters of a conversation id, the canonical
  identifier (`identifier` in `harness sessions --json`) or a pane id. A pane whose target is not idle (busy, waiting,
  shell, state unknown), is in copy mode, or had a key pressed by a person a moment ago gets nothing typed, and the
  message is held. A held message is notified later by a Stop hook of the target: `harness hook message-wait` for
  Claude (wired as `asyncRewake`) and `harness hook message-stop` for Codex (wired as `async`).
  - The notice of a held message reaches Claude at once while idle, within the running turn while busy, and after the dialog is closed while an AskUserQuestion dialog is open. A `send` to a Claude for which `message-wait` is waiting types nothing into the pane and only writes the message as pending.
  - In a non-interactive run (`claude -p`), a message that arrives during the run adds a turn and can change the text output.
  - For Codex, at the end of a turn `message-stop` delivers the session's own outbox and types the notice line for what is pending for it into its own pane.
  Rather than writing the body on the command line, hand it as a file written with Write through `--body-file`, or on
  standard input. Between Claude sessions keep using SendMessage as before (it reaches a busy side in order, and shows
  the receiver that the text is not the user's). Inside Codex's sandbox the target can be neither resolved nor
  notified, so `send` leaves one entry in the outbox and ends. For usage, see `harness message --help`.

# Writing an Issue

The Organizer writes Issues. There are the following 5 items.

- Symptom: with measurements. In which clone, what was run, and what came out.
- What to do: what to change.
- How to confirm: the conditions under which it is considered complete.
- Notes: the ranges that must not be touched, and the order relative to Issues in progress at the same time.
- Source: what was read to make that judgment.

Do not write how to fix it. If the fix is decided first, implementation starts before measurement.

Write baseline values (the number of decision table rows or the number of aspects of the doctor) neither in an Issue
nor in an assignment. The Worker measures them in its own clone before starting. A written number is from the time it
was measured and stops matching when another Issue is merged.
