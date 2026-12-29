# Running with multiple agents

The form for running one repository with multiple agents at the same time. If one session is enough, this
document is not needed.

There are 2 premises: the working tree does not belong to the agent (→
[Agent operating principles](./agent-rules.md#agent-operating-principles)), and if areas of responsibility
overlap, the order is decided first (→
[Check who else is running at the same time](./agent-rules.md#check-who-else-is-running-at-the-same-time)).

# One agent per clone

To add an agent, add a clone. Do not share one working tree between 2 sessions.

- Names and numbers match. The clone of the second agent has a directory name ending in 2, and which clone a
  session is touching can be read from the session name.
- The temporary work area and the ledgers are separated per clone. `tmp/` and `log/` are untracked, so once the
  clones are separated, they do not mix (→ "One directory per task" of the tmp-workspace skill).
- The decisions of the blocking side are determined by the facts of the working tree that runs them. Whether a
  clone owns a shared resource is also taken from that clone, so once the clones are separated, the decisions are
  separated too (→
  [Decisions hold no repository-specific values and can be moved as they are](./hooks.md#decisions-hold-no-repository-specific-values-and-can-be-moved-as-they-are)).

Separating with worktrees is not adopted. The working trees are separate, but there is one `.git`, so branches
and refs are shared. In the push flow (the flow in which the work is done on the default branch and pushed), the same branch cannot be checked out in 2 places, which does not fit the form in which
everyone works on the default branch and only the order of pushes is contended. In the PR flow (the flow in which a branch is made per Issue and a pull request is opened), the work is divided into branches, so the checkout is not contended,
but the records of the tasks, the decisions of the blocking side, and `tmp/` and `log/` take the clone as their unit (the 3 above), so the form of separating by clones stays the same.

# Organizer and Worker

There are 2 roles.

- Organizer: does not implement the work of the Workers. It investigates, creates Issues, assigns them, answers
  questions, and confirms completion reports with code review and acceptance checks before closing them (the push flow) or merging them (the PR flow). It
  performs, on behalf of the Workers, what they cannot do (restarting a stopped pane, operations that affect the
  whole machine, and operations that do not pass with the Worker's permissions). It starts with its role prompt
  loaded (→ [How sessions are started](#how-sessions-are-started)). At the end of the turn it reports the states of the Workers as a table, and the user's actions and their background below the table (the form is in "Report at the end of the turn" of the role prompt).
- Worker: implements per Issue. It commits with only the touched paths listed explicitly, delivers according to the flow of work (a push to the default branch in the push flow, a push of a branch and a pull request in the PR flow),
  comments the completion summary on the Issue, and reports in one line without closing it. It does not ask the
  user directly, and sends anything it is unsure about to the Organizer.

There are 2 flows for handing over work, chosen by `[tasks] flow` of the settings (the PR flow when it is not written; for the keys and how they are read, see
[Filling in the settings / The flow of the work is chosen in [tasks]](./configuration.md#the-flow-of-the-work-is-chosen-in-tasks)).
The role prompts are fixed texts and cannot say which one the repository chose, so the note at the start of the session says it. A task proceeds in the flow it was assigned under.

- The PR flow: the Worker makes a branch per Issue and works on it, pushes the branch, opens a pull request whose body says `Fix #<Issue number>`, and reports with `harness tasks report`.
  The Organizer reviews on the pull request and merges it when there is no problem. The merge closes the Issue, and `harness tasks accept` ends the task. The Worker does not merge the pull request and does not close the Issue.
- The push flow: the Worker works on the default branch, pushes, and reports. The Organizer reads the pushed commits, leaves the comment of the acceptance check on the Issue, and closes it itself.

In the PR flow, the writes to GitHub (opening a pull request, the comment of a review, the merge, deleting a branch) are typed by the roles themselves with `gh`. They are not wrapped in a subcommand of the harness
(it would hide the writes from the classifier and the user). The harness only reads GitHub, and the record of `harness tasks` (the state of a task) does not rely on the state of a review (approve or request changes).
The comments and reviews that the Organizer writes on a pull request, and the title and the body of the pull request that the Worker opens, are written in the language of the text on GitHub (`[language] github`, or the language of the repository when it is not written; as for the comments on an Issue; the bodies of `harness message` stay in the language of `[language] message`).
The title of a pull request has the form of the subject of a commit (`type: summary (#<Issue number>)`), and it becomes the subject of the commit that enters the default branch at a squash merge. The body is written in the form of the body of a commit, with `Fix #<Issue number>` on its last line.
The Organizer states the subject and the body of the squash commit with `--subject` and `--body-file` of `gh pr merge`, so even a pull request of several commits leaves one readable commit per Issue.
The procedure of the Organizer's merge (the commands and their order) is in the role prompt of the Organizer.

Where GraphQL is refused (a cloud session of Claude Code), the subcommands of `gh pr` and `gh issue` fail with HTTP 403, and `gh auth status` says that you are not logged in. `gh api` (REST) passes.
When the text of the 403 names GraphQL, the operation was not stopped; only that API is unavailable. Type the same operation in the form below (one command per call; `gh` fills in `{owner}` and `{repo}`, so write them as they are; write a `'` inside single quotes as `'\''`).
This does not apply to a 403 that does not name GraphQL, nor to being stopped by the classifier of auto mode, a permission check or the guard. Do not rephrase those and type them again.

- Read an Issue: `gh api repos/{owner}/{repo}/issues/<number>`. Its comments: `gh api repos/{owner}/{repo}/issues/<number>/comments`.
- Create an Issue: `gh api repos/{owner}/{repo}/issues -f title='<title>' -F body=@<file>`.
- Comment on an Issue or a pull request: `gh api repos/{owner}/{repo}/issues/<number>/comments -F body=@<file>`.
- Open a pull request: `gh api repos/{owner}/{repo}/pulls -f title='<title>' -f head=<branch> -f base=<default branch> -F body=@<file>`.
- Read a pull request: `gh api repos/{owner}/{repo}/pulls/<number>` (the 40 digits of the head are `head.sha`, and `merged` tells whether it is merged). Its comments have the same form as those of an Issue above, the bodies of reviews are at `pulls/<number>/reviews`, and the comments on lines are at `pulls/<number>/comments`.
- Read the diff of a pull request: `gh api repos/{owner}/{repo}/pulls/<number> -H "Accept: application/vnd.github.diff"`.
- Merge a pull request: `gh api -X PUT repos/{owner}/{repo}/pulls/<number>/merge -f merge_method=<squash or merge> -f sha=<the 40 digits of the confirmed head> -f commit_title='<title of the pull request>' -F commit_message=@<file of the body>`. `sha` corresponds to `--match-head-commit`.

This was measured in a cloud session on 2026-12-25 (gh 2.108.0, Claude Code 2.1.358). Only the merge was not typed; its form is the one in GitHub's REST documentation.

In the push flow, when a Worker pushes to main, it brings in origin/main and rebases, runs the checks again (`harness check` in a
derived repository, `check --harness` in the harness repository), and pushes only when the exit code is 0. The
checks before a commit run at commit time, but rebase does not run them, so the combination of the changes brought
in and its own changes can be confirmed only by running them on the clone after the rebase. Do not write the checks
and the push in one command joined by `;` or a newline. `;` and a newline do not look at the exit code of the
previous command, so the push runs even after the checks fail (a push was made while the
checks after a rebase were failing, and the checks of main kept failing until a fix came in). If they are
written together, join them with `&&`.
In the PR flow, do not rebase; merge `origin/<default branch>` into the branch and push normally (the rule on force push is not changed).
`harness tasks report` refuses when the branch does not have the tip of the default branch, so when it refuses, merge, run the checks again on the head after the merge, push in the same `&&` chain, and report again.
Checks do not necessarily run automatically after a merge (measured with git 2.43.0 in a throwaway derived repository with the harness's `pre-commit`). A merge without conflicts does not run the hook before a commit.
A merge that you finish with `git commit` after resolving conflicts runs `pre-commit`, and what is staged is the incoming changes and the resolution. A fast-forward merge runs neither
(git has `pre-merge-commit`, which runs after a merge without conflicts, but the harness does not deliver it: it would overlap with the checks the Worker types, what is staged is only the incoming changes, and it does not run for a fast-forward or with `--no-verify`).
So the Worker types the checks after a merge. What they run is every step before a push when nothing is staged, because the narrowing of the checks reads only what is staged
(→ [The approach to checks / The checks before a commit do not know languages](./checks.md#the-checks-before-a-commit-do-not-know-languages)).
The Organizer looks at the same just before the merge, and when the default branch moved ahead after the report, asks with `reject` to merge it again.

Only the Organizer closes Issues (in the PR flow, the Organizer's merge closes it). If a Worker closes one, the order "verify, then close" cannot be kept from the
Worker's side (Workers used to close Issues and the Organizer verified them afterwards; when a
discrepancy was found, the closed Issue had to be reopened). Where the closing word (`Fix #<Issue number>` and the like) is written differs by flow. In the push flow, it is not written in a commit message
(to prevent the Issue from closing before the completion summary). In the PR flow, it is written on the last line of the body of the pull request (this one line is what closes the Issue at the merge, and the Organizer types the merge after verifying, so the Issue is never closed first).

There are 2 stages of confirmation before closing (before the merge, in the PR flow). In code review, the Organizer reads whether the diff of the
commits matches the scope of the Issue, the design decisions, the pairs in the decision tables, and the document
updates, and also whether it makes copies of the same rule in 2 places and, if so, whether something ties them (the viewpoints and the way of dividing findings by weight are in "Code review" of the Organizer's role prompt;
the Worker reads its own diff from the same viewpoints before reporting). In the acceptance check, the Organizer runs the "how to confirm" items of the Issue one by one in its own
clone and leaves the results as a comment on the Issue. Only rerunning the decision tables and the checks misses
changes outside the scope and the confirmation items that are not covered by checks.

For new subcommands and for changes that concern roles or the arrangement of clones, the Organizer also runs them once
in a clone in real operation, in a form that writes nothing (`--check`, `--once`, `list`, `-h`), in the acceptance check.
The decision tables pass on the arrangements and the record forms made for the tests, so whether things work in the
arrangement of real operation cannot be known without running them.

The Organizer performs, on behalf of a Worker, what the Worker cannot proceed with by itself (the user's decision,
2026-09-28). If a Worker added permissions or settings by itself, the Worker would be widening its own
permissions, and having a blocking side would lose its meaning. Therefore 3 lines are drawn.

- Operations stopped by the harness's guard are not performed on the Worker's behalf. The guard's rules forbid an
  operation no matter who runs it, so if a decision is wrong, file an Issue and fix the guard.
- Operations stopped on the Worker's side by the permission prompts of Claude Code or by the auto mode classifier
  are performed by the Organizer, going through the Organizer's own permission prompts as they are. Removing
  prompts, rephrasing commands to get them through, and changing permission rules or guard settings are not done.
  Permission rules are delivered by the harness through the wiring, and it is the owner of the repository who
  adds missing rules.
- The working trees and commits of other clones are not subject to this. Restarting a pane only replaces the
  process and does not write to the working tree.

What was performed on a Worker's behalf is recorded as a comment on the Issue with the commands and the results.
This started when a Worker of another repository was stopped by the guard, could not run restart, and remained
waiting for a restart through 3 version upgrades. The Worker could not move by itself, and the Organizer did not
act on its behalf because of the rules "do not implement" and "do not touch other panes".

There are 3 rules for assignments.

- One Issue per clone. Do not hand over 2 at the same time. The range that the Issue touches becomes the area of
  responsibility of that clone.
- Issues whose ranges overlap are not assigned at the same time. The Organizer decides the order first and tells
  each Worker. A Worker that notices an overlap reports it to the Organizer before proceeding.
- When something outside the scope of the Issue needs to be changed, report it to the Organizer before changing
  it. If it was changed, write it in the completion report as well. Fixing a passage that contradicts newly written text is inside the scope, but tell the Organizer before editing a file that another task holds
  (→ [Writing documents / Fix existing documents that contradict newly written text in the same change](./documentation.md#fix-existing-documents-that-contradict-newly-written-text-in-the-same-change)).

Assignments and reports go through `harness tasks`. Which clone holds which Issue, and how far it has come (working, reported, done), is kept by the machine in an append-only record outside the clones (`agents-harness/tasks/<repository>/events.jsonl` under `XDG_STATE_HOME`), and is decided by reading the record from the top. The Organizer assigns with `harness tasks assign <Issue> --worker <number>`, accepts a report with `accept` or sends it back with `reject --reason`, and withdraws a task with `withdraw` before moving it to another clone. A Worker reports with `harness tasks report`. `list` shows each Worker's task and the current state of its session.
`assign`, `reject` and `report` write the record and tell the other side (the way of `harness message`) in one command, and the machine refuses: an assignment to a clone that holds an Issue that is not done (one Issue per clone), an assignment of an Issue that another clone holds, and a report from a clone with changes that are not committed or commits that are on no remote. When the message was sent but the record could not be written, the command stops and says which stage is done and how to write only the record (retyping it as it was would deliver the message twice). The role of whoever typed it is decided by the clone it was typed in and the clones next to it, not by `AGENT_ROLE` or the layout (a clone is a Worker when its name is that of a sibling clone of the same repository followed by a number up to that clone's `max_workers` + 1 (Worker numbers start at 2), and that sibling is not a Worker itself). A `report` that a Codex Worker types inside the sandbox is recorded through the outbox.
The destination of `report` and of the watch's notices is the live session inside the Organizer's clone (the one with the role `organizer` first, and when there is none, the one running at the root of that clone). A pane started by hand, which has no role, is reached, and another repository's Organizer is not (`harness message --to organizer` keeps its meaning).
When the session of a Worker that holds a task is gone, or the Worker stays idle for a long time without reporting, the watch tells the Organizer once. Reassigning and restarting are the Organizer's to decide (the clone may hold work that is not committed). A restarted Worker learns its own task from the SessionStart notice. The reason is in the decision record tasks of agents-harness, "A Worker's task is read from an append-only record per clone and checked by the machine".
When the free space of the disk is low (under a tenth of the whole on the file system of the clone the watch was started in), the watch tells the Organizer of that repository once, as a message from `harness`. It states only the facts (the free space, the whole, the share, and the line), and the harness deletes nothing. Whether to free space (clearing `target/`, for example) is for the Organizer to decide after asking the user. Another repository that uses the same disk is not told. The reason is in the decision record architecture of agents-harness, "The watch tells the Organizer, once, that the free space of the disk is low".
A request at a fixed time (`harness schedule`) is delivered by the watch to the Organizer as a message from `harness`, only for a definition among the `[[schedule.items]]` of the settings that the owner of the machine approved. A text whose first line says it is a request of the repository's settings that the owner approved is treated as the request of a schedule that the user approved, and not as an instruction of the user. Of the rounds that were missed, only the newest is delivered. The reason is in the decision record schedule of agents-harness, "A request at a fixed time is delivered to the Organizer as a text, only for a definition that was approved".

Irreversible operations, outward-facing operations, and judgments that change the scope of work are decided by
the Organizer after confirming with a person. If each Worker asked a person, the same judgment would be made
separately for each clone. Whether confirmation with the user is needed is also decided by the Organizer.

There is only one exception. For work that changes the sources from which its own instructions are loaded
(`AGENTS.md`, the role prompts, and the hook wiring), a Worker may also confirm with the user directly. For work
that rewrites the instructions themselves, the judgment of the side that gave the instructions cannot serve as
the basis.

# Decide one owner for each shared resource

For things that can be written from only one place, decide the one clone that may write them. This applies to
databases, settings that affect the whole machine (such as crontab), and outward-facing publication targets.

- The owner is protected by `db_paths` and `db_owner_marker` in `[guard]`. The contents of the decision are not
  written here
  (→ [The blocking side and the non-blocking side](./configuration.md#the-blocking-side-and-the-non-blocking-side)).
- Whether a clone is the owner is determined not by a setting value but by the facts of the working tree that
  runs. The marker file is not tracked, so adding clones does not add owners.
- A clone that is not the owner sends the contents of the change to the owner. The owner runs it in its own clone
  and returns the result to the requester.
- The owner is the Organizer's clone (the same as in the role prompts). Even when a Worker is stopped and cannot
  send the request, the Organizer performs it on the Worker's behalf (→ [Organizer and Worker](#organizer-and-worker)).

# The flow of messages

- The language of messages — the messages between agents (between an Organizer and a Worker, between the Organizers of different repositories, and the bodies of assignments,
  reports and rejections) are written in the language of the setting `[language] message` (the default is English). They cover the body of `harness message send`,
  SendMessage, the summary and body of `harness tasks report`, and the reason and body of `harness tasks reject`; Issues, commit messages, documents, and the titles, bodies and comments of pull requests
  are not covered. Documents are written in the language of the repository, and the rest in the language of `[language] github` (that of the repository when it is not written) (the language of the replies to the user is the separate setting `[language] organizer_reply` or `[language] worker_reply`). When a message arrives in another language, read it as it is, and when you reply, do not match the language it arrived
  in; write in the language of the setting. The bodies the harness builds (the sentences that `harness tasks assign`, `report` and `reject` add, and the notices of the watch) are in the same
  language. The notice line and the output of `harness message` and `harness tasks` are in English whatever the display language is. A session that has a Claude role is told the value by the notice at the start of the session, and Codex, which has no SessionStart wiring, reads it in the role text and in this section
  (→ [Filling in the settings / The language of the messages between agents is decided by the settings](./configuration.md#the-language-of-the-messages-between-agents-is-decided-by-the-settings)).
- From the Organizer to a Worker: the Issue number and the conditions for starting (`harness tasks assign`). The
  conditions for starting are the Issues that should be merged first and the boundaries of the scope.
- From a Worker to the Organizer: the completion report (`harness tasks report`). The commits and the Issue number,
  and the checks that were run and their results.
- Confirm the recipient's name in the list of sessions before sending. Names can change at every start.
- When there are 2 sessions with the same name (such as a session on this machine and a Remote Control row side
  by side), a SendMessage with only the name does not arrive. Send it with the `[ref]` shown in the ListAgents row
  appended to the name (measured by a Worker of another repository, 2026-09-28; Claude Code on that machine was
  2.1.283).
- Do not poll to wait. Receive the notification that the other side has become free. Polling consumes the other
  side's turns, and one's own session keeps running the whole time it waits.
- When a Worker is waiting for a signal and the waiting condition is external state (an Issue, a Release, or CI in
  another repository, and so on), the Organizer reads and checks it by itself at intervals of no more than 1 hour,
  and tells the Worker the result and the expected time. Relying only on reports from the other side (such as the
  Organizer of another repository) stops work for hours at the other side's convenience (2
  Workers waited for hours for the report of a fix to an Issue in a derived repository). Reading external state is
  something one can do by oneself and does not consume the other side's turns, so it is not the polling above.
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
  - `message-wait` starts at the end of every turn, and only one waits for each session (it holds the target's
    `waiters/<identifier>.lock`; when it cannot take it, it ends with 0 and prints nothing). When a pending message
    appears, it prints the notice line (one line each when there are several) on the standard error and ends with the
    exit code 2, which wakes Claude. While Claude is idle it arrives at once, while busy it arrives within the running
    turn, and while an AskUserQuestion dialog is open it arrives after the dialog is closed. A `send` to a Claude that
    has a waiting hook types nothing into the pane and only writes the message as pending. The wait is limited to 8
    hours; after that the hook ends, and from then on a `send` types into the pane of an idle target, as when no hook
    is waiting.
    The wiring's `timeout` is longer than this limit (Claude Code cuts a hook that has no `timeout` at 600 seconds;
    measured on Claude Code 2.1.317, 2026-11-03).
  - When an API error ends a turn, Claude Code runs the StopFailure hooks instead of the Stop hooks. `message-wait` is
    wired there too. In that case it does not become a waiter: it waits a delay (1, 5, 15 and 60 minutes, by the number
    of failures in a row), then prints the notice lines for the messages to this session that have not been read (the
    pending ones, and the ones notified but never read) and ends with the exit code 2. While the session is busy or
    waiting, the wake is put off. Nothing is scheduled from the fifth failure in a row, and a turn that ends normally
    (Stop) starts the count again. It holds no waiter lock while it sleeps, so a `send` to the idle target types into the
    pane. Turns that the user interrupted, and API errors in Codex, are not covered.
  - A non-interactive run (`claude -p`, or a start whose standard input is piped) does not exit until the hook ends, so
    `message-wait` does not wait there. After a turn that ended normally it looks for pending messages once, and after
    StopFailure it does nothing. A message that arrived during the run wakes it, which adds a turn and can change its
    text output. A session started with `--input-format stream-json` or `--sdk-url` (Remote Control), and one that cannot be told to be non-interactive
    (including macOS, which has no `/proc`), waits as before.
  - `message-stop` delivers the session's own outbox at the end of a turn, then waits for its own session to become
    idle (up to 10 minutes) and types the notice line for what is pending for it into its own pane. An entry that a
    `send` inside Codex's sandbox left has its `--to` resolved and is written to the store at this time. An entry whose
    target cannot be decided is answered with a message from the sender `harness` that returns the reason to the
    sender.
  - Neither blocks anything (→ [Hooks are divided into the blocking side and the non-blocking side / The authority to block is confined to one place](./hooks.md#the-authority-to-block-is-confined-to-one-place)).
  Rather than writing the body on the command line, hand it as a file written with Write through `--body-file`, or on
  standard input. Between Claude sessions keep using SendMessage as before (it reaches a busy side in order, and shows
  the receiver that the text is not the user's). Inside Codex's sandbox the target can be neither resolved nor
  notified, so `send` leaves one entry in the outbox and ends. For usage, see `harness message --help`; for the
  reason for the decisions, the decision record of agents-harness, message, "Claude と Codex のメッセージは harness が中継し、通知の 1 行だけをペインへ打つ".

Baseline values (the number of decision table rows or the number of doctor cells) are not handed over. The Worker
measures them in its own clone before starting. A handed-over number is from the time it was measured and becomes
outdated when another Issue is merged.

# How to write an Issue

The Organizer writes them. There are 5 items.

- Symptom: with measurements. In which clone, what was run, and what came out.
- What to do: what to change.
- How to confirm: the conditions under which it is considered complete.
- Notes: the ranges that must not be touched, and the order relative to Issues running at the same time.
- Source: what was read to make that judgment.

How to fix it and baseline values are not written. If the fix is decided first, implementation starts before
measurement.

# Pitfalls in judgment

These actually happened in derived repositories.

- Running an operation that affects the whole machine from a clone that is not the owner. The blocking side
  protects only the resources written in the settings, and anything not written passes through.
- Closing an Issue without verifying the completion report (in the PR flow, merging without verifying it). The side that closes it (the Organizer) reads the
  diff (code review) and runs the confirmation steps of the Issue in its own clone (acceptance check) before
  closing (in the PR flow, before merging).
- A Worker stays stopped and nobody notices. After a version upgrade and after a restart, the Organizer has every
  Worker run `harness version`, checks that the pinned version and the installed version match, and restarts the panes
  of the Workers that do not answer.
- A stopped Worker adds permissions or settings by itself to proceed. Instead, it sends the fact that it stopped
  (the command it ran and the message that stopped it) to the Organizer and leaves it to the Organizer to act on
  its behalf.
- Waiting for a notification to confirm that a restarted Worker came back. A notify_when_idle subscription is
  attached to the old process, so the start of the new process is not notified (in a measurement in another
  repository, the confirmation of an upgrade was delayed by about 54 minutes).
  Check the start time in ListAgents yourself. The same holds when `harness watch` restarts a session that is behind
  while it is idle (`[watch] sessions_auto_restart`): the subscription no longer arrives.
- Sending with only the name when there are 2 sessions with the same name. It does not arrive, and the lack of a
  reply is mistaken for "not running". Send it with the `[ref]`.
- Reading "something that should fail passed" as "fixed". A check passes even with 0 targets (→
  [Decision tables hold failing and passing examples in pairs](./checks.md#decision-tables-hold-failing-and-passing-examples-in-pairs)).

# How sessions are started

The commands in this section are written in the form `harness <subcommand>`. In the harness repository, read them
as the form that calls the bootstrap by its path (the third example in
[Locations of bundled items / Agent tools are confined to .agents/](./layout.md#agent-tools-are-confined-to-agents)). This is
because no mise pin is placed there, and the development branch of the bootstrap starts the harness built by
cargo ("開発用のビルドと bootstrap" (the development build and the bootstrap) in docs/development.md, and
"bootstrap" in docs/distribution.md of agents-harness).

Running `harness start` at the root of the Organizer's clone opens 2 windows with the template's layout. The first is the Organizer and the
second is the dashboard. The Worker panes are not written in the layout. After building the layout, the launcher opens as many Worker panes as
`min_workers` in `[launch]` (2 in the template), in the third and later windows. Adding and removing after the start is done with `harness workers` (below).

- The launcher derives the names from the place where it was run. That clone is the Organizer, and the numbered
  siblings under the same parent (`<name>2` …) are the Worker clones. Missing ones are prepared from origin before
  starting. Existing ones are not touched.
- If an existing clone is outdated (at a commit without `.agents/harness/prompts/worker.md`), `$(cat …)` in the layout
  becomes empty, and that pane becomes a Worker without a role prompt. When the launcher finds this, it stops
  without starting tmux. The fix is `git pull --ff-only` in that clone (the launcher does not write to the working
  trees of other clones). If origin does not have the role prompts yet, push from the Organizer's clone first. A
  one-line warning is not enough. The launcher hands the screen to tmux right after, so the user would see that
  line only after all panes have started (→ [Whether to block](./checks.md#whether-to-block)).
- Before anything is created, the launcher checks that tmux and tmuxp are on PATH, and if not it prints how to
  install them and stops (the checking form does not look).
- The arguments, and the form that checks the preparation and the start without writing anything, are in
  `harness start -h`. Clones are created only after the arguments are parsed, so just passing a flag does not add
  clones. A clone that does not exist yet is judged by whether the HEAD of origin holds the role prompt (the checking form does the same).
- Right after `harness init`, the files it placed are staged and neither committed nor pushed. A Worker clone is made from origin, so as it is
  it has neither the role prompt nor the guard wiring. The launcher copies the harness files that are not in HEAD in the Organizer's clone (the delivered
  list, the seeds named in the seed record, and the files for the pin and the settings) to the same paths in the Worker clones this run made (a symlink
  stays a symlink), and writes those paths to the clone's `.git/info/exclude`. Because they are in the exclude, the clone's `git status` does not
  show them, and the `git pull --ff-only` typed in that clone after the Organizer has committed and pushed replaces the files without a stop (left untracked,
  the pull stops, and staged, it stops when the content differs; measured). A path that the copied seed `.gitignore` brings back into view with a `!` line (`log/.gitkeep`) would beat the exclude and stop the pull, so it is taken back instead of kept. Clones that already exist are not given anything. The launcher commits and pushes nothing.
- When any harness file differs from HEAD, the launcher prints a warning about the uncommitted files every time, before it starts tmux (`--check` does the same).
  Until you commit and push, origin and the clones that already exist do not have the files.
- In a repository where `harness init` has not been run (no layout, no version pin, and no directory of delivered files), the launcher does not
  start from the bundled layout, because that alone would be an Organizer without a role prompt and without the guard wiring. Typed on a terminal,
  it asks whether to run `harness init`, and a yes runs it and goes on. Without a terminal, on a no, and with `--check`, it says what to type
  (`harness init`) and stops. When the repository has been initialized and only lacks the layout, it says `harness sync` and stops.
- When a `.gitignore` ignores the harness's wiring (`.claude/settings.json`, the links of the hosts, and so on), that file is neither committed nor given to the other clones, and a Worker clone
  runs without the hook of the guard and without the permission rules (`git status` does not list an ignored file either, so it is not in the copy above). Before writing anything, init shows which line
  ignores which file and the lines that fix it, and stops (on a terminal it asks whether to rewrite and add them, and fixes them on a yes). The launcher also makes no Worker clone and does not start
  tmux while the wiring is ignored (`--check` too). A line that excludes a directory (`.claude/`) is not helped by an exception line, so it is rewritten to `.claude/*` first and the exception lines
  follow. Even when init ends with exit code 1, the launcher goes on and starts if what the launch needs (the layout, the role prompts and the wiring) is in place. An existing Worker clone without the
  wiring stops the launch in the same way as one without the role prompt.
- When the pinned version of an existing Worker clone is older than v2.39.0 (the first version that hands a `harness` typed by name over to the clone's bootstrap), the `PATH` of its pane keeps the old version
  of that moment, and even after the clone's pin is raised, the commands it is told to type (`harness tasks report`) run on the old executable and fail. `harness start` (before it starts tmux),
  `harness workers add` and `harness restart --worker <number> --new` stop without opening a pane for such a clone (`--check` too). Fix it by typing `git pull --ff-only` in that clone and then typing the
  command again. The one who types it is the session of that clone or a person; the Organizer that typed the command does not advance another clone (it has a running Worker in that clone type it). `--resume` is not stopped.
- When a Worker's pane is opened or restarted (`harness start`, `harness workers add`, and the `--new`, `--closed` and `--resume` of the `harness restart --worker <number>`
  an Organizer runs), the Organizer's untracked settings files (such as `.env`) are copied to the same paths in the Worker's clone. Git does not track them, so neither a pull nor creating a clone delivers them to a Worker. The files are listed in
  `worker_copy_files` in `[launch]` (paths relative to the root of the clone; the default is the one entry `.env`; an empty list copies nothing). A line added
  to the Organizer's `.env` afterwards arrives the next time a pane is opened or restarted.
  - The source is a regular file in the Organizer's clone. A symlink, a file below a symlinked directory, a path that points outside the clone, and a path with `..` are not copied. A file with no source is left alone.
  - The destination is the same path in the Worker's clone. If git does not ignore it in that clone (`git check-ignore` does not answer that it is ignored), it would get into a commit, so it is not copied and the reason is printed.
    If the destination has other contents or another mode, it is overwritten from the source (a line added only in the Worker's clone is lost). The mode follows the source.
  - The output carries only the file name and whether it was copied, overwritten, left alone because it was the same, or not copied (with the reason); never a value. `--check` prints what it would copy in the same form and writes nothing.
    The destination in a clone that does not exist yet is judged after the clone is prepared.
  - A Worker restarting its own pane does not copy (it cannot decide the Organizer's clone from its own name). The files arrive with an Organizer's restart and at launch.
  - A copied value can be used by the Worker. The `permissions.deny` of the wiring stops an agent from reading `.env` with Read, but the harness process does this copy.
    Take a key you do not want to give a Worker off the list, or do not keep it in the Organizer's `.env`. The reason is in docs/decisions/restart.md of agents-harness, in
    "Worker の clone へ Organizer の追跡しない設定のファイルを写す".
- Right after a WSL distribution boots, while the boot-time cleanup of `/tmp` (`systemd-tmpfiles-setup.service`) is running, the launcher waits
  for it to end before starting. The cleanup removes the tmux socket, which would make a session that is being built unreachable. It says on the terminal that it is waiting, and after a time limit
  it gives up and goes on with the launch. `--check` does not wait, and prints one line when a launch would. Outside WSL, when it is not right after boot, and when the state cannot
  be read, nothing changes. The reason and the measured conditions are in docs/decisions/restart.md of agents-harness, in "WSL の起動直後の start は /tmp の掃除の終わりを待つ".
- `harness start --web` adds to the repository's tmux session a window `web` that runs ttyd (a tool that opens a terminal in a browser). ttyd attaches to the
  session, so the whole of tmux, including the Codex panes and the dashboard, can be operated from a browser. When the session already exists, the window is added if it is missing
  (it is not added if it is there). Closing the window or ending the session ends ttyd.
  - ttyd listens only on the loopback address `127.0.0.1`, accepts input from the browser, and refuses a WebSocket from another origin. It uses neither credentials nor URL arguments.
    A client attached from the browser does not decide the size of a window (operating from a phone does not change the display on the PC). The route to open it from another terminal
    (`tailscale serve`) is not set by the harness. It is a setting of the machine, and the steps are in "Operating the tmux session from a browser" in docs/en/dashboard.md of agents-harness.
  - The port is `web_port` in `[launch]` (7681 by default). When several repositories use `--web`, change it for each repository. If another process uses the port,
    the launcher prints the reason and stops, and it does not touch that process.
  - ttyd is not among the tools the harness declares (`.config/mise/conf.d/harness-tools.toml`). When `--web` is given, the launcher looks at whether the version the harness decided on is installed, and installs it with mise
    if it is not (no mise setting file is written). If mise is absent, it prints how to install it and stops. The install and the test of the port come before tmuxp runs,
    so a stop leaves no half-built session.
  - `--check` prints the window to add, how ttyd would be made available, the state of the port, and the command line, and writes nothing, installs nothing, and starts nothing. A `harness start` without `--web`
    behaves as before. The reasons and the measured conditions are in "harness start --web adds a ttyd window" in docs/decisions/restart.md of agents-harness.
- `harness stop` is the pair of `harness start`: it closes the whole tmux session of the repository (the Organizer, the Workers, the dashboard, and the `--web` window) after ending the agents gently.
  The session is found by the `session_name` of the layout (as start reads it), on the server `TMUX` names or the one that the same `-L` / `-S` as start select. It can be typed from a terminal or from the Organizer's pane
  (not from a Worker's pane). Clones are not removed. After the next `harness start`, the conversations continue with `claude --resume` or `codex resume`.
  - What stops it is the judgement of `workers remove`, and it stops even with `--check`: an agent that is busy or waiting, a Claude agent whose state cannot be read, a clone with changes that are not committed, and a clone with commits that are on no remote.
    It prints the panes concerned and the reasons, and does nothing. `--force` goes past them (the changes stay in the clone).
  - The agents are ended by sending each of them `Escape` and `Ctrl-C` (the same for Claude and Codex) and waiting up to 30 seconds. A Claude agent with work in the background is sent `Enter` for its confirmation of the exit, and a Codex agent
    `Escape` and `Ctrl-C` again. `/exit` is not typed (it is joined to an unsent input and sent as one message). If an agent still does not end, nothing is killed: the session is left, the reason is printed, and the exit code is 1.
    When all of them have ended, the session is closed (the dashboard and web windows with it). With no session, it also does nothing, prints the reason, and ends with 1.
  - Typed in the Organizer's pane, it ends the others first, then hands the ending of this pane's agent to the tmux server, which closes the session last (the same way `restart` hands over).
    The result of the command stays in the conversation record. The shared daemon of Codex is not touched. The measured conditions and the reasons are in "harness stop ends the agents gently and then closes the tmux session"
    in docs/decisions/restart.md of agents-harness.
- The tmux layout is `.agents/harness/tmuxp.yaml`. It belongs to the harness and becomes the new contents at every upgrade
  (→ [What the harness owns and what the derived repository owns](./layout.md#what-the-harness-owns-and-what-the-derived-repository-owns)).
  Do not edit it. The harness repository reads the layout inside the package directly. Directory names are not written there; the launcher passes
  them through environment variables. It writes only the Organizer window and the dashboard window; the launcher builds the layout with
  `tmuxp load -d`, opens as many Workers as `min_workers` with the same part as `harness workers add`, and then attaches (when typed with `-d`,
  it does not attach). If a session with the same name already exists, it adds nothing and hands over to tmuxp as before.
  - A repository that wants its own layout places `.config/tmuxp.yaml`. If it exists, the launcher reads only that one and does not read the
    harness's layout (`--check` prints the path of the layout it reads). Adding a window or removing the dashboard is done in this own layout.
    Changes to the harness's layout do not reach an own layout, so the repository follows them. A copy that an earlier version placed as a seed
    is deleted by sync if it was not edited (an edited copy is kept; delete it to switch to the harness's layout).
  - The old form that writes Worker panes in an own layout (panes with `start_directory: ${AGENT_REPO_ROOT}2`; the templates up to v2.25.1
    wrote 4) still works. Then the launcher prepares only the clones with the numbers the layout names, opens the written panes as
    they are, does not apply `min_workers`, and prints a one-line notice. Once the Worker window is removed from the layout, it starts
    with `min_workers` Workers. A Worker pane written in the layout is counted as a Worker by the number of the clone it works in when an
    agent runs in it and the agent's cwd is a clone `<name><number>`, so `harness workers` continues from it when adding and removing.
  - After every session has ended, the pane of a Worker with a task in progress is opened again with `harness workers open --worker <number> (--resume [<conversation id>] | --new)` (typed from the Organizer's pane).
    The number `start` opens (`min_workers`) and the rule that `workers add` does not touch an existing clone do not change: `open` is a separate subcommand that only opens the pane of a clone that exists, and it uses the same parts as `add` for the number, the placement, the launch line and the watch of the trust screen.
    The one who types it chooses to continue or to start anew with `--resume` or `--new` (there is no default; a conversation whose last action caused the accident is opened with `--new`). The conversation `--resume` opens is the one whose transcript (`<id>.jsonl`) was written last in the clone's project directory
    (`~/.claude/projects/<the cwd with its symbols as ->/`), not the one named by the session record (`~/.claude/sessions/<pid>.json`), because Claude Code removes that record by itself both when the tmux server is ended and on `/exit`. `--check` prints the candidates and whether one matches the conversation the task log holds. A Codex Worker takes `--new` only.
    → docs/decisions/restart.md of agents-harness, "after every session has ended, a Worker with a task in progress is opened again on its previous conversation".
  - A Codex Worker can be added with `harness workers add --agent codex`. The old form that writes it in the layout (the explanation of
    Codex below) also works as before. The Workers opened by `min_workers` are claude.
  - A Claude started in a newly prepared clone stops at the folder trust confirmation (heading `Trust this folder?`; `Quick safety check` in
    older versions of Claude Code) before its first input prompt. `harness workers add` (Claude) and `--new` and `--closed` of `restart --worker <number>` that an Organizer runs read the pane's
    screen for up to 45 seconds after starting, and print, with the pane id, that it stopped at this confirmation (when the banner
    `Claude Code v…` appears, they print that it passed; the exit code does not change). The harness does not answer the screen and does
    not write the trust (Claude Code itself records it). For a Worker clone that the harness made, the Organizer answers the screen after it has the user's
    approval (the user's decision, 2026-11-08; 2026-11-03 allowed answering without approval). The procedure is "Claude folder trust confirmation" in the Organizer's role prompt. The reason and the
    measured conditions are in docs/decisions/restart.md of agents-harness, "新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す".
- The dashboard window (`watch`) runs not an agent but the dashboard (`harness watch`). It shows the agent sessions,
  quota, CLI versions, status pages and ssh-agent of this machine on one screen. Its directory is inherited from the
  session's (the Organizer's clone), and no arguments are written in the layout (the settings of each section are
  `[watch]`). It starts no agent, so `AGENT_ROLE` is not attached and no role prompt is passed. If you do not use
  it, delete this window from the layout.
  - The Organizer reads `harness sessions --json` as a supplement to ListAgents. Codex sessions that ListAgents does
    not list (the explanation of Codex lower in this section) and hand-started sessions without a role also appear
    in it as running on this machine. The destination to send to is still the ListAgents row, and
    `harness sessions` is read only to confirm which sessions are running.
  - The clone group (pull and dev servers) is off by default, and in an agent's clone it is refused even if the
    settings turn it on. In a clone where only an Organizer is running, writing `[watch] pull_allow_roles = ["organizer"]`
    allows the pull (a session whose role cannot be read still refuses it, whatever is written).
- The role prompts are `src/agents_harness/prompts/organizer.md` and `src/agents_harness/prompts/worker.md`. Both
  are owned by the harness and are added to the system prompt of each pane at start. They name only settings keys,
  so there are no values to rewrite for each repository.
- The role prompts contain only what changes with the role. Rules that are the same for both sessions are in
  `AGENTS.md` (writing them in the role prompts would put the same rule in 2 places).
- The arguments added when starting a pane are `organizer_flags` and `worker_flags` in `[launch]`. Things that
  change with the role (the model to use and the depth of thinking) go here and are written neither in the layout
  nor in the launcher. The defaults are defined authoritatively in the code
  (→ [The code is the authoritative list of keys](./configuration.md#the-code-is-the-authoritative-list-of-keys)).
  The launcher fills in `${AGENT_REPO_NAME}` in the values.
- When the Organizer's model is Fable (the `--model` of the flags is `fable` or an id that begins with `claude-fable-`), the launcher and
  `harness restart` append `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'` to the end of the Organizer's claude flags,
  and that pane does not use the advisor (the only advisor a Fable main accepts is Fable, and when `advisorModel` in the user's settings points
  at Fable the two become a pair; the user's decision). Nothing is appended to a Worker's flags. Nothing is appended when the flags carry
  a `--settings` of their own (a second `--settings` replaces the first), so write the same value in the `env` of that one.
  It takes effect from the next `harness start` and restart.
- The model and effort of a Worker can be a different pair (profile) for the odd-numbered Workers and the even-numbered Workers. They are `worker_odd_model`, `worker_odd_effort`,
  `worker_even_model` and `worker_even_effort` in `[launch]` (empty by default; if not written, `worker_flags` is used as it is). A pair carries a model and an effort only, and no other flag can be added per Worker.
  A written pair replaces the `--model` and `--effort` of `worker_flags` in `harness start`, `harness workers add`, the rebuilds of `restart` and `--resume` (the automatic restart of `harness watch` included).
  The profile in the settings is the source of truth, and the values a restart applies are the ones committed in the Organizer's clone at that moment (not the settings the running process loaded when it started; with uncommitted changes `--resume` keeps the argv). A Worker restarting its own pane reuses its argv and does not read the settings. claude Workers only; Codex Workers are out of scope.
- The Organizer changes the model and effort of a running Worker without rebuilding its pane with `harness workers set --worker <number> [--model <name>] [--effort <level>] [--check]`. Without values it uses the pair of that number in the settings.
  `/model <name>` and `/effort <level>` are not typed, because they rewrite the user's settings (`~/.claude/settings.json`); the picker and the slider are operated so that the choice is used for this session only (`s`). Nothing is sent
  while the task is being worked or reported, while the input box holds text, or while the session is not idle: the reason is printed and the exit code is 1. When the pane is too small to read the screen, nothing is chosen, the screen is closed, and the size of the pane is named with exit code 1 (the Organizer enlarges the pane with
  `tmux resize-pane -Z -t <pane>`, types the command again, and restores it with the same command). When the screen cannot be confirmed closed (it stayed open, or whether it is open cannot be read), `restart --closed` also exits with 1. Nothing is typed into that pane until its screen has been looked at and closed. The change is temporary: the next rebuild, `--resume` restart or `--closed`
  puts the profile of the settings back. When `restart --worker <number> --closed` sends `/clear`, the profile of the settings is applied after `/clear` took effect. `harness workers list` shows which Worker runs on which profile,
  with the pair of the settings and the values of the last request. The measured conditions and the reasons are in docs/decisions/restart.md of agents-harness, "Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ".
- In the PR flow (the default of the setting `[tasks] flow`), no clone upgrades automatically at the start of a session. It only reports that a new Release exists and
  creates no commit. The Organizer checks after accepting a task, runs `sync --to <tag>` on a branch, opens a pull request and merges it itself (the steps are in the Organizer's role text).
  A Worker clone receives it with the `git pull --ff-only` at the start of its next task. A Worker does not type `sync --to`. The reason is in "PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む"
  (in the PR flow, no automatic upgrade at session start) in docs/decisions/sync.md of agents-harness.
- In the push flow, the version of the harness is raised automatically to the latest Release at the start of a Claude session. The hook at the start of the session in each clone (`session-start-tools`) runs
  `sync --to <latest>` if the files that the harness touches have no uncommitted changes, and commits only the
  changed files (it does not push). The session that raised the version restarts itself with
  `src/agents_harness/bin/bootstrap restart --resume` as the notice says, and the Organizer confirms that all Workers have come back (→
  [Pitfalls in judgment](#pitfalls-in-judgment)). The reason for typing the restart after a version upgrade in the bootstrap form is in the next item. The design is "最新への自動のバージョンアップ" (automatic upgrade to the
  latest) in "バージョンアップ" (upgrading) in docs/distribution.md of agents-harness.
  - The commit goes through the checks before a commit, so in a repository with long checks, the start of the first
    session after a new Release waits for that long. When it cannot commit, the upgrade is put back with its staging
    (the clone returns to the state before the upgrade, so a Worker's `git pull` is not stopped), and the full reason is left in
    agents-harness-auto-update.log in the git-dir. The same version is not tried at the start of the next session; it is only reported.
    A new Release is tried again. To upgrade by hand, first make the checks before the commit pass, and then run `harness sync --to <tag>`.
    When it cannot be put back (for example a `.git/index.lock` exists), the files are left staged, and at the start of the next session,
    if those files are still uncommitted, it reports it.
  - When the launcher starts all panes at the same time, each clone creates an upgrade commit with the same
    contents separately. main is taken in with rebase. git drops one's own commit that duplicates a commit with
    the same contents already merged into main. The version written in the pin is aligned to the form of the
    Release tag name (with v) in all of the automatic update, `sync --to`, and init, so the contents are the same
    no matter which clone raises it. `git merge --ff-only` and `git pull --ff-only` stop
    because the histories have diverged.
- To restart a session (such as after upgrading the harness), the session runs restart itself. The flags
  and the behavior are in `harness restart -h`.
  - Type the restart after a version upgrade in the form `src/agents_harness/bin/bootstrap restart --resume`. A `harness` called by
    name stays the executable that PATH pointed to when the session started, and if its version is the one from before the
    upgrade, the location of the role prompts and other files differs and it looks for the old location and stops (measured in another
    repository, 2026-10-18: 3 of 4 Workers pointed directly at the location of an older version that mise had installed
    when the session started). The bootstrap launches the version pinned in conf.d, so it runs the new version
    regardless of PATH. When restart is run with an executable that differs from the pinned version, a new `harness`
    stops and shows this form ("固定したバージョンと違う harness の restart は止めて bootstrap の形を案内する" in
    docs/decisions/restart.md of agents-harness).
  - When a subcommand is typed with an executable that differs from the pinned version (except `hook`, `version`, `--version` and `--help`), a new
    `harness` hands it over to the bootstrap of that clone with the same arguments and writes one line to stderr. In the harness repository it hands over
    unless the running executable is a build under `target/` of that clone. An old executable that does not have the handover and stays on PATH does not hand over, so
    type it in the form above, or restart the session. T17 of the doctor says in a note that the `harness` on PATH differs from the pinned version
    ("名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ" in docs/decisions/sync.md of agents-harness).
  - The flags for restarting its own pane reuse the argv of the running claude, with both `--new` and `--resume` (except when `--from-config` is given; below).
    `[launch]` in the settings is not reread. restart passes without confirmation under the permission rule below,
    so if it reread the settings, an agent could write arbitrary flags into the settings of its own clone (such as
    a flag that removes permission prompts) and restart itself without confirmation. For this reason, changes to
    `organizer_flags` take effect only the next time it is started with `harness start` or by hand (the
    Organizer can restart only itself).
  - A restart that starts a new conversation in a Worker clone whose task is being worked (`--new` and `--closed`, on its own pane or typed by the Organizer) passes a first input as the last
    positional argument of the launch line, so the new session starts on its own with no input. The sentence that the SessionStart hook puts into the context does not start a turn, and the
    assignment message had already been read by the previous session (measured, 2026-11-11: a Worker that typed `restart --new` after an assignment waited for input for about two and a half hours). The input is made from the
    record of the task and names the clone and the Issue, and has the session read what the assignment (and, after a rejection, the rejection) says with `harness tasks brief`. No message id, body of a message, condition to start or reason of a rejection is put in (a new conversation has another conversation id, so it cannot read
    the assignment message that was addressed to the earlier one with `harness message read`; `brief` reads the messages the record of the task names). If the messages cannot be read, it reads the Issue of the task. `--resume` (the conversation continues) and a clone with no task, a reported one or a done one get none. Codex
    gets it in place of the first input that does nothing (docs/decisions/restart.md of agents-harness, "作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す").
  - When the Organizer restarts a Worker's pane with `--new` or `--closed` (below), the flags in the argv are
    dropped and built from `[launch]` of the caller's clone (the Organizer's decision,
    2026-10-05). Changes to `worker_flags` take effect at the restart after each task is completed. The settings
    read are those of the Organizer's clone; Workers do not write other clones, and the caller is limited to a pane
    whose `AGENT_ROLE` is organizer, so the form above does not arise. `--resume` is a restart that continues the
    conversation, and reuses the argv.
  - The exception for its own pane and for `--resume` is a pane with no flags to reuse (one that the user started
    by hand without using the launcher's line). Only then is the command built with the per-role flags of `[launch]`, the same as
    the launcher, and `${AGENT_REPO_NAME}` is filled with the name of the Organizer's clone, the same as the
    launcher. It reads the settings of the clone that ran the command, and only when that file is the same as HEAD.
    If there are uncommitted changes, it stops with the reason even with `--check` (to stop the form in which flags
    are written into the settings and the agent immediately restarts itself). The remaining form (committing the
    settings, then running it) leaves the changed flags in the history and goes through the Organizer's review. A
    pane started by hand has no `AGENT_ROLE`, so the role to restart with is passed with
    `--role <organizer|worker>`. If both `--role` and `AGENT_ROLE` exist and disagree, it stops.
  - A pane whose argv flags are wrong or missing (a mistake in a line typed by hand, or a shortened value) is repaired by adding
    `--from-config` to `--resume` or `--new`. It drops the flags in the argv and builds them from `[launch]` in the committed settings
    (`organizer_flags`, `worker_flags`, or the Codex `codex_*_flags`, by role). The conversation continues, and the id of `--resume` is the whole id the
    harness read, not the value in the argv. It works on its own pane and on the Worker pane the Organizer points at with `--pane` or `--worker`.
    A Worker may not use it on its own pane (it would restart itself without confirmation, with flags written in the settings of its own clone). If the settings file differs from HEAD it stops
    even with `--check`, and `--check` prints the flags it drops and the line it builds. A pane started by hand passes its role with `--role <organizer|worker>` (it combines with `--resume` and with `--new`).
    Without the flag the behavior does not change (the reason and the measured conditions are in docs/decisions/restart.md of agents-harness,
    "restart はフラグの誤ったペインを設定から組み直せる（--from-config）").
  - When claude is started by hand, `AGENT_ROLE` is not set, and restart without `--role` stops. When starting by
    hand, type the start line printed by `--check` of restart as it is (it takes the same form as the launcher's,
    and later restarts can use it as it is).
    When a session with no role runs in a tmux pane, in a Worker's clone (or in an Organizer's clone with a Worker clone next to it), `hook session-start` shows
    the way to repair it at the start of the session (`harness restart --role organizer --resume --from-config` in an Organizer clone, and in a Worker clone asking the Organizer to run `harness restart --worker <number> --resume --from-config`; both continue the conversation, and the session tells the user and waits for their agreement first) (`[advisory] role_notice` turns it off; Codex has no SessionStart wiring, so it is not reached).
  - A pane whose start command contains a line that launches `claude` or `codex` (the form `zsh -ic "claude …; exec zsh"`) is stopped by restart with a reason.
    A `respawn-pane` without a command runs the pane's start command again, so a restart would start an agent without `AGENT_ROLE` and the start line it types would be left in that agent's input box.
    Start the pane again as an interactive shell (`tmux respawn-pane -k -t <pane id> <shell>`) and type the start line printed by `--check`. A pane with no start command (the launcher's layout), a bare shell, and a
    wrapper that ends in a shell (`env FOO=1 zsh`) can still be restarted as before (the measurement and the reason are in agents-harness's docs/decisions/restart.md, "起動コマンドにエージェントを起動する行を持つペインは再起動しない").
  - `AGENT_REPO_*` in the environment of the tmux server is not read. It is overwritten with the values of the
    repository started last on the same server. The only values that can be trusted per process are `AGENT_ROLE`,
    `TMUX_PANE`, and `CLAUDE_CODE_SESSION_ID` (measured in another repository, 2026-09-27). In a pane that lacks any of
    them, it stops with the reason. `TMUX` is the value set by the tmux server that started the process, so its
    second field (the pid of that server) is trusted as the server that started this session, and it is used for the
    check in the next item. The socket path (the first field) is not trusted: it points to another server when another
    server creates a socket at the same path, so the check asks which server's pid the socket in the first field
    reaches now and compares it with the second field.
  - restart checks the server and the pane that the pane id in `TMUX_PANE` points to. A
    pane id is unique only within a tmux server, so when the socket in `TMUX` reaches another server, the same id is
    a pane of another agent (possibly of another repository), and that pane would be restarted (measured in
    agents-harness, 2026-10-27, tmux 3.4: after a PC restart, the owner of the default socket was swapped). There are two
    checks. Both are made on every path (its own pane, `--pane`, `--worker`, `--closed`), also with `--check`, and
    when they stop it, they show the reason.
    - It stops when the pid of the server in the second field of `TMUX` differs from the pid of the server that the
      socket reaches now. The reason shows both pids and the socket path. It is made before the agent is looked for.
      When `TMUX` has no pid field, or tmux
      says that there is no server, this check passes and the next check looks at it. When tmux does not answer (a
      timeout, or a refusal that does not say the thing is absent, including a tmux that cannot be reached as in a
      Codex sandbox), it stops here.
    - It stops when the agent found (Claude or Codex) is not under the shell of the `TMUX_PANE` pane (the shell itself
      included). It is made after the agent is found. It also stops when the pane cannot be read (including when there
      is no server behind the socket; the server check passes in that case, so it stops here).
    - `restart --status` and the SessionStart notice make the same two checks. The SessionStart notice stays silent
      when they do not pass.
    - The fix is to match `TMUX` to the socket of the server that started this session. The harness does not read it
      as `-S` and continue (which server to point to is decided by the Organizer and the user). A Worker follows the
      reason's "ask the Organizer if needed" and asks.
    - The check (T16), the SessionStart notice, and `harness start` report the same mismatch even before restart is
      typed (the check is a pass with a note and does not change the exit code; `harness start` reports and
      continues). The reasons are in docs/decisions/restart.md of agents-harness, "restart は TMUX のソケットの先のペインに
      自分のエージェントが居ることを確認してから再起動する" and "tmux のサーバの食い違いは点検と SessionStart と start が知らせる".
  - restart is a child of claude, so it ends together with claude. Ending and restarting are handed to the tmux
    server and done 2 seconds later (so that the result of this tool remains in the conversation record). The tmux
    server ends the pane's shell and claude, starts a new interactive shell, and types in the start line in the
    same way as the layout. `$(cat …)` of the role prompt is evaluated by that shell, so it picks up the new role
    prompt delivered by sync. Work running in the background (Monitor and background Bash) also stops.
  - Passing the start line directly to a shell is not adopted. A non-interactive shell does not read the user's
    rc, and claude may not be on its PATH. `#` in the string passed to tmux is written as `##`. tmux expands it as
    a format, and `#S` in a flag value would be replaced with the session name (measured with tmux 3.4).
  - Responses during the 2 seconds before the restart may not remain in the conversation record. In an actual
    case, a restarted session could not trace from the conversation that it had run restart itself, and read it as
    "I did not run it" (measured by the Organizer of another repository, 2026-09-27; 3 Workers, both times). Therefore
    restart records the fact that it restarted in a tmux user option of that pane (`@agents-harness-restart`).
    - The record is written at the head of the delayed sequence passed to tmux, right before the pane is
      restarted. It is not written with `--check` or when tmux did not accept the request. The values are the
      mode, the time it was run, the previous session id, the pid of the previous claude, the location, and the
      role.
    - The record is attached only to that pane and disappears when the pane or the tmux server disappears. It
      writes no file, so it touches neither the work area (tmp/) nor the whole machine. With tmux 3.4, it was
      confirmed that it remains on the same pane after the pane is restarted.
    - The restarted side reads it through 2 paths. One is the SessionStart notice, which, only when the session
      can identify itself, contains one line saying that this session was restarted with harness restart
      --resume, with the time, the previous session id, and the location. The other is `harness restart --status`,
      which gives the same decision at any time (0 if it can identify itself, otherwise 1 with the reason). After
      the notice has dropped out of the conversation through compaction, or in a Codex session, which has no
      SessionStart notice, `--status` is the only path.
      It passes without confirmation under the permission rule above (`restart:*`).
    - It identifies itself only when the time this pane's claude started is between 0.5 seconds before the time
      recorded as run and "the delay in seconds + 60 seconds" after it, and, for `--resume`, when the conversation
      id is the same as the previous session id in the record. This prevents a pane that the user restarted by hand
      after an old record from identifying itself by mistake. The record is not deleted when read; it is
      overwritten by the next restart.
      - The comparison is between clocks measured from boot. The record holds the
        CLOCK_BOOTTIME seconds at the time it was run (`requested_boot`), and the start time of the agent uses
        starttime in `/proc/<pid>/stat` (ticks since boot) without converting it to wall-clock time. Both values
        are fixed at the time of running and the time of starting, so running `--status` later does not change the
        decision. A record that remains after the machine is rebooted has a smaller time since boot, so it falls
        outside the window and is not used to identify. A record without `requested_boot` is not read, as a broken
        record.
      - The conversion to wall-clock time (the current time − `/proc/uptime` + starttime) drifts over time on WSL2.
        In a measurement by a Worker of this repository (2026-09-28, Linux 6.6.87.2-microsoft-standard-WSL2), the
        converted time of a claude started 2 days earlier was 1 hour 26 minutes earlier than the actual start
        (startedAt in `~/.claude/sessions/<pid>.json` and the mtime of `/proc/<pid>`). Even for restarted processes
        on the same day on the same machine, it was 5 minutes 15 seconds and 8 minutes 24 seconds earlier in
        measurements by the Organizer of another derived repository, and 1089 seconds earlier in a measurement by
        the Organizer of agents-harness, and the width differed by process. Right after the restart they identified
        themselves, so the drift grows over time. The starttime at the time of starting matched CLOCK_BOOTTIME
        within the 10 ms resolution, so it is the conversion side that drifts.
        While the comparison used the conversion, the SessionStart notice right after the restart identified
        itself, and `--status` after some time could not.
      - The window starts 0.5 seconds before the time it was run to allow for the resolution of /proc (10 ms for
        both). A Worker that the Organizer restarts with a delay of 0 seconds starts right after the command is run
        (in the measurement of 2026-09-27, 5 out of 40 times appeared to start before the command by the amount of the
        resolution).
    - The SessionStart notice is created inside a hook of the non-blocking side, so outside a tmux pane it does not
      call tmux. Inside a pane, it calls tmux only for the queries that check the server and the pane (above) and the
      query that reads the record. When the checks do not pass, or the record cannot be read, is broken, or cannot be
      used to identify, the record's notice prints nothing. A server mismatch is shown as a separate line from the
      record's notice.
  - When a Worker is stopped by the guard (which stops everything except `install` in a clone that cannot start the
    pinned version) or by the auto mode classifier and cannot run restart itself, the Organizer restarts that pane
    (the user's decision, 2026-09-28). The Worker's session is not made to add permissions or
    settings. The Organizer runs it with flags that point to the Worker's pane (how to point is in `harness restart -h`).
    When it points to its own pane, it restarts itself as before.
    - With `--worker N`, the target's role is worker, and it can be restarted even if the target has no
      `AGENT_ROLE` (even a pane started by hand). With `--pane <id>`, the role is the value of `--role` or the
      target's `AGENT_ROLE`, and if neither exists, it stops. Whether the caller is the Organizer is checked
      only with the caller's `AGENT_ROLE`, so an Organizer started by hand first restarts itself into the
      launcher's form with `--role organizer`, then points to a Worker.
    - The target agent is searched for among the descendants of the pane's shell (the environment of the tmux
      server is not read). The role and TMUX_PANE are taken from `/proc/<pid>/environ` of that process, the flags
      from its cmdline, and the location from the git root of its cwd. The role prompt is resolved with the
      target's location as the root, and `$(cat …)` in the start line is evaluated by the target pane's shell with
      the target's location as the cwd.
    - With `--resume`, the flags are reused from the target's cmdline; with `--new` and `--closed`, they are built
      from the per-role flags of `[launch]` of the caller's clone (`worker_flags` for claude, `codex_worker_flags`
      for codex). The conditions for reading and stopping are the same as for a pane with no flags to reuse
      (only when that file is the same as HEAD); in addition, unreadable settings and values of the wrong type are
      not replaced with the default and stop it, the same as `[harness]` for `--closed`. The "Flags:" line of `--check` and of the output when it runs shows
      where the flags came from and the dropped flags of the cmdline. A Worker pane that the user started by hand
      with flags not in the settings is also switched to the flags of the settings with `--new` and `--closed`. To
      keep flags added by hand, restart it with `--resume`, or write those flags in the settings. Everything other
      than the flags (the conversation id, the role prompt, and where the Remote Control name comes from) does not
      change.
    - The conversation id of claude is taken from `sessionId` in `~/.claude/sessions/<pid>.json`. The Worker's
      environment has no `CLAUDE_CODE_SESSION_ID` (a variable passed only to children). It is read by the same reader as
      `harness sessions`, and used only when that session is alive (the pid can be signalled, `procStart` in the same
      file (the start time ticks in `/proc/<pid>/stat`) is the same as that of the target process, and the `ps` command
      is claude) and `tmux` (`<session name>:<window id>.<pane id>`) is the same as the target pane (measured with
      Claude Code 2.1.283, 2026-09-28; the file also has `cwd` and `sessionId`). If it cannot be taken, `--resume`
      stops and `--new` is suggested.
    - If the target is a codex Worker pane, it is restarted with the same way of finding and the same flags
      as in the way Codex panes are started (below). The conversation id of codex (the thread id) is not taken from an environment variable but from the
      first line (`session_meta`) of the rollout (`~/.codex/sessions/…/rollout-*.jsonl`) of the thread the target's codex terminal is talking to, by the same reader as
      `harness sessions` (with codex-cli 0.162.1, the rollout is opened not by the terminal but by the `codex app-server` daemon shared by the whole `CODEX_HOME`, which the terminal is joined to by the peer of its unix socket). It is used only when exactly one thread has the same `cwd` in its rollout as the cwd of the
      target process and no other terminal could be talking to it; if it cannot be taken (including when another terminal runs in the same cwd), `--resume`
      stops and `--new` is suggested. A second `--resume` after a restart is read the same way and goes through.
    - It stops when the caller is not the Organizer, the socket in the caller's `TMUX` reaches a server other than the
      one that started the caller, the caller's agent is not inside the caller's pane (when there is no server behind the socket, it stops here), tmux does not
      answer so the state cannot be checked (a timeout, or a refusal that does not say the thing is absent), the target pane does not exist
      or is in another tmux session,
      the agent cannot be narrowed down to one, the target's role is not worker (including the Organizer's pane)
      or cannot be determined, TMUX_PANE differs from the target, the target's location is not a clone of the same
      repository (distinguished by the first git commit), the target's location has no role prompt, the
      conversation id cannot be taken for `--resume`, or the settings have uncommitted changes when building from
      `[launch]`. In all cases it stops even with `--check` and shows the reason. The caller's server and agent
      are checked in the caller's pane before the target is looked for, as in the item above.
    - The caller does not end, so the target pane is restarted without delay (0 seconds). Who ran it (`by_pane`,
      `by_role`, `by_session`) is added to the record. The `--status` and the SessionStart notice of the restarted
      Worker say that it was restarted with harness restart --resume from the organizer's pane (pane id and
      session id). The `by_*` fields are optional, because when the version is upgraded, the new SessionStart reads
      records written by the old restart.
  - After closing an Issue, the Organizer runs `harness restart --worker N --closed` for the pane of the Worker that was responsible for it
    (the user's decision, 2026-10-04). This keeps the
    conversation of the previous task from being carried into the next task. Sending work back happens before
    closing, so the conversation is kept until the Issue is closed (when work is sent back, it is better to have
    the context of the previous work).
    - What `--closed` does is decided by `worker_on_close` in `[harness]` of the settings: `auto` (the default) starts the pane again the same as `--new` when the CLI the session runs is behind the installed one,
      and sends `/clear` when it is not (also when whether it is behind cannot be decided; the judgment of "behind" is the same as that of the watcher's "automatic restart of a behind session". This puts the restart into the one made at the end of the task;
      the user's decision, 2026-11-13), `clear` always sends `/clear` to that session
      (the same process goes on and only the conversation id is new. Starting the pane again makes the Remote Control session new and sends
      a notice of a new session to the user's phone, so it is done only to fix a version that is behind; the user's decision, 2026-11-13), `restart` always starts the pane again the same as `--new`, and `none` does nothing.
      `--check` prints the two versions that `auto` compared and the reason for its choice.
      The earlier key `restart_worker_on_close` is read only when `worker_on_close` is not written (true is `restart`, false is `none`).
      The default is defined authoritatively in the code
      8 characters are not the start of the id of any conversation that is running now (after `/clear` the process lives on and the conversation id changes, so it is decided by the id and not by whether the process is alive).
      Only in a clone whose task is over (`tasks accept` or `tasks withdraw` is done): a task that is being worked, was sent back, is reported or has no record is the one a restart after a crash recovers from these directories, so
      they stay. A directory with a file that git tracks, a name that does not start with `claude-`, a symlink and the Organizer's clone are not deleted, and nothing is deleted when a conversation id cannot be read.
      `[harness] worker_tmp_clean = false` keeps them. `restart --worker <number>` with `--closed` or `--new` runs the same after the pane has been handed to tmux. A directory made by a Codex session is deleted too when its
      id is none of the running ones (the reasons and the conditions measured are in docs/decisions/tmp-clean.md of agents-harness, "The working directories of a Worker whose task is over are deleted").
    - If `restart_worker_on_close` in `[harness]` of the settings is false, `--closed` does nothing. The default is
      defined authoritatively in the code
      (→ [The code is the authoritative list of keys](./configuration.md#the-code-is-the-authoritative-list-of-keys)).
      It is restart that reads the settings and branches, and the Organizer runs the same command regardless of
      the settings. If the branch were written in the role prompt, no check could be built to stop the Organizer
      from misreading it.
    - When `auto` chooses to start the pane again, it goes through the same conditions (the conditions for `/clear` below). When something does not hold, it does not start the pane again, prints the reason and exits with 1 (with the same value, when it may be typed does not depend on the versions).
      The setting `restart` written does not look at these conditions.
    - `/clear` is sent only when everything holds: the task has ended (after `tasks accept` or `tasks withdraw`), the session is idle, there is no typed text in the input box, and
      no message is pending for that session (and the pane is not in copy mode and no key was pressed in the last 10 seconds). When something does not hold, it sends nothing, prints the reason and exits with 1, so run it again
      when that is fixed. After sending, it checks until the conversation id changes (up to 6 seconds), and `harness sessions`, `harness message` and `harness tasks` read the new conversation in about 1 second.
      A message addressed to the earlier identifier is refused to the sender (it is not left pending). A `tmp/claude-<8 digits>-*/` named with the earlier conversation id reads as belonging to something that has ended.
      The reason and the measured conditions (what happened with typed text, a permission dialog and a background shell) are in "担当が終わった Worker のペインは /clear で会話を替え建て直しは遅れたバージョンのときに限る" in docs/decisions/restart.md of agents-harness. The reason `auto` was made to read the lateness and choose is in "担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る" in the same file.
    - `auto` decides that a session is "behind" only when the version in the session's record (the one it started with) is exactly older, as numbers, than the installed version of `<command> --version`
      (the judgment of the automatic restart of `harness watch` is used as it is). When either cannot be read, the session runs a newer version than the installed one, or they cannot be ranked, it is not decided to be behind, and `/clear` is sent.
    - A Codex pane is started again the same as `--new` with `auto` and with `clear` (Codex's `/new` takes two steps and the conversation identifier changes late, so it is not sent; its version is not read). Starting again is also done by
      `harness watch` for a session whose CLI version is behind (`[watch] sessions_auto_restart`).
    - The restart (`restart`) is the same as `--new`, and the conditions for stopping are also the same.
    - When a conversation is made new (`--closed` with `restart` and with `clear`, and `--new`), the `tmp/claude-<8 characters>-*/` directories of that Worker's clone whose owner session has
      ended are deleted (a restart does it after the pane has been handed to tmux; `/clear` does it after the conversation id changed, counting the ones named with the earlier conversation id as those of an owner that has ended).
      Only in a clone whose task is over (`tasks accept` or `tasks withdraw` is done): the task that is being worked or was sent back is the one a restart after a crash recovers from these directories, so
      they stay. A directory with a file that git tracks, one of a live session, one whose owner is unknown, a name that does not start with `claude-`, and the Organizer's clone are not deleted. `--check` only says what would go.
      `[harness] restart_worker_tmp_clean = false` keeps them. Nothing is deleted where `worker_on_close` is `none` and nothing is done to the pane. A directory made by a Codex session is not deleted, since its owner cannot be
      looked up (the reasons and the conditions measured are in docs/decisions/tmp-clean.md of agents-harness, "The working directories of a Worker whose task is over are cleared when its pane is restarted").
    - It reads the settings of the clone that ran the command, and only when that file is the same as HEAD.
      Uncommitted changes, unreadable settings, and values of the wrong type are not replaced with the default; it
      stops even with `--check`. It also stops when it points to its own pane and when the pane it points to does
      not exist (the latter stops even when the setting is none). The settings are read from
      the clone of the calling Organizer, and the pane restarted is a Worker's, so the reason restart does not
      reread `[launch]` for its own pane (above) does not apply. The flags are built from `[launch]`, the same as
      with `--new`.
    - Restarting (`restart` and a Codex pane) changes the Worker's name (which includes the first 8 digits of the conversation id), and
      background work (Monitor and background Bash) also stops. `/clear` does neither, since the same process goes on. At the time of closing, the Worker has no work in
      progress. Send the next assignment after confirming the name with ListAgents.
  - The Organizer decides the number of Workers with `harness workers` (the user's instruction, 2026-10-31). This is so that exactly the
    Workers that are needed run, and unneeded ones are not left. It handles only clones and tmux; assigning and verifying Issues is done by the Organizer.
    - `harness workers list` prints the Workers now and their count next to `min_workers` (the minimum; 2 by default) and `max_workers`
      (the maximum; 4 by default) of `[launch]`. `add [--agent claude|codex]` prepares the clone of the next number (the lowest free number
      from 2) from origin if it does not exist (an existing one is not touched), creates a tmux pane, and starts a Worker. `remove --worker <number>`
      ends its agent and closes the pane. `add` and `remove` print what they would do without writing anything with `--check`. An `add` beyond the
      maximum and a `remove` below the minimum stop with the reason.
    - A pane counts as a Worker if it carries the pane option `@agents-harness-worker`, which `add` and `start` set (a pane whose agent ended and
      left only a shell counts too), or, among the panes without the option, if an agent runs in it and its cwd is a clone `<name><number>`
      next to the Organizer's clone (a pane started by a layout of before the option). A pane with neither the option nor an agent does not count,
      even when its shell is in a Worker clone (a shell that a person opened).
    - There is one such way of counting, and every verb of `workers`, `restart --worker <number>`, `stop` and `start` go through it. When the panes that match the number of `restart --worker <number>` are not exactly one, it stops and lists the pane ids
      (point at one with `--pane`); it also stops, saying where the agent works, when the agent of a marked pane works outside the Worker's clone (`--pane` is how to restart it on purpose).
    - A window holds at most 4 Worker panes. The fifth goes to the next window, `workers-2` and so on. After adding or removing, the panes of the
      window are arranged at equal widths again.
    - The launch line is built, as with `restart --new`, from `worker_flags` of the committed `[launch]` (`codex_worker_flags` for `--agent codex`).
      The layout file is not read, so an allowed `add` cannot run an arbitrary command by a rewrite of the layout. The stops are the same as when
      restart restarts another pane (the side that typed it is an Organizer, the server pid in `TMUX`, the agent is in the pane, the config is
      the same as HEAD), and they stop even with `--check`. `list` need not be typed by an Organizer. When a side that is not an Organizer types them, the sentence
      says that only an Organizer pane can type `add` and `remove` of `workers`.
    - `remove` stops so as not to lose work: the agent is busy or waiting; the state of a Claude agent cannot be read; the clone has uncommitted
      changes; the clone has commits that are on no remote. For a pane with no agent, and for a Codex agent whose state cannot be read, only the
      check of the clone applies. There is no `--force`. Whether a Worker still holds an Issue is unknown to the harness, so the Organizer looks: a Worker
      at the moment its Issue is closed has finished its report, is idle, and has its clone pushed, so it can be removed as it is (the reason is not that it was restarted). At that moment the Organizer
      types `remove` if there is no Issue to hand over and the number is above the minimum, and `restart --worker N --closed` otherwise, never both.
      The clone is not deleted (nor are the working trees and commits of other clones written).
    - One rule for the whole subcommand (`harness workers:*`) reaches `permissions.allow` of `.claude/settings.json` (the user's decision,
      2026-10-31). The reason is in "Worker の数は設定の最小と最大の範囲で harness workers が足し引きする" of docs/decisions/restart.md of agents-harness.
  - The auto mode classifier of Claude Code may stop a session from operating itself through tmux, or stop
    `install` and `sync --to` (measured in another repository, 2026-09-27 to 28). The rules that let the subcommands
    of agents-harness, including restart, pass are delivered by the wiring of sync into `permissions.allow` of
    `.claude/settings.json` (the user's decision, 2026-09-28. It is understood that rules once
    delivered cannot be withdrawn in later versions. As an exception, sync withdraws by name the rules with the
    names before the rename). The authoritative list of the subcommands included is
    the wiring (`src/agents_harness/wiring/claude-settings.json`).
    Subcommands that run commands or code named by the repository's settings (check and guard-cases) are not
    included, because an agent could write arbitrary commands into the settings and run them without
    confirmation. Permissions for git operations are not included either.
    - The rules are prefix matches on the command string, so run it in the form `harness restart --resume`, or
      by calling the bootstrap by its path (the latter after a version upgrade; see above). When calling the bootstrap by its path, use the form relative to the root of the repository
      (`.agents/harness/bin/bootstrap restart --resume`). A form with an absolute path does not match. The rules
      of the harness repository are the same list with the bootstrap path set to the location in this
      repository.
    - Rules added by hand remain as they are (sync merges them as a union).

By default, Remote Control is enabled for the agents that are started, so that the state of the sessions can be
seen and instructions can be sent from another terminal. If whether it is enabled were left to the user's
environment settings, it would be silently disabled on another machine created from the template, and the same
procedure would not do the same thing. A prefix for the Remote Control session name is also added for each role.
The default prefix is the hostname, so without it, the Organizer and the Workers on one machine could not be told
apart by name. To turn it off, remove that argument from the values of `[launch]`. The form of the values is in
the settings, and the launcher adds nothing.

This prefix applies only to the names on the Remote Control side and not to the names that `ListAgents` lists (the
recipients of SendMessage). The recipient names are given by the session-title hook
(crates/agents-harness/src/hooks/session_title.rs of agents-harness), and the role is read from
`AGENT_ROLE=<role>`, which the layout adds to the command of each pane (`role_format` of
`[session]`; by default `<working tree name>-<role>-<first 8 digits of session_id>`). It is not put in the
environment of the tmux server. In a pane opened on a server that is already running, it would be empty (the same
reason the launcher fills in `${AGENT_REPO_NAME}` itself).

Do not write relative paths in the layout. Measured with tmuxp 1.74.0 (libtmux 0.61.0, tmux 3.4), a relative pane
location is resolved from the window location, and if the window has none, loading fails entirely. Environment
variables are expanded in any of session, window, and pane, and do not depend on where the command was run (→
[Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).

Codex panes can also be started (the user's decision and the Organizer's judgment,
2026-09-27). The conditions of the measurements below are codex-cli 0.157.1, tmux 3.4, 2026-09-27, with codex
started on a clone of agents-harness in a disposable tmux server.

- Only Worker panes are started. The Organizer runs assignments and verification with `ListAgents` and
  SendMessage, but Codex has neither and does not appear in the list of `ListAgents` (the session name hook does
  not run either). Neither instructions nor reports reach a Codex Worker through SendMessage, so the user passes
  them in the pane, or they are exchanged through Issue comments.
  This is not stopped in code; the side that writes the layout observes it.
- The line in the layout is
  `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <role prompt>)"`.
  - `codex update` is placed first (the user's decision). Even with the latest version, it reinstalled and ended
    with exit code 0, with no interactive confirmation (internally, it fetches a non-interactive installer from the
    network and runs it). Without network access it is expected to fail, and because of `&&`, codex would not
    start (not measured).
  - `AGENT_ROLE` is placed before the second codex. A prefix assignment in the shell applies to only one command.
  - The role prompt is passed with `-c developer_instructions`. It is the settings key that corresponds to
    `--append-system-prompt` of claude; when asked about its role before using any tool, it answered as written in
    the role prompt, that it is a Worker and sends questions to the Organizer. The value of `-c` becomes a raw
    string if it cannot be read as TOML, and the role prompt starts with `# ` (a comment in TOML), so it is passed
    as a raw string. A positional argument is sent as a user message and increases at every resume, so it is not
    used. `AGENTS.md` cannot be divided by role.
- The arguments added for Codex are `codex_organizer_flags` and `codex_worker_flags` in `[launch]`. The flag system
  differs from claude's, so they are not mixed. The default is empty, and the model and the sandbox are left to the
  user's Codex settings.
- `--no-daemon` (the flag not to use the shared app-server daemon) is not added. codex uses the shared daemon by
  default, and the environment of the running daemon process had no `TMUX_PANE` and `AGENT_ROLE`. Even so,
  `TMUX_PANE`, `TMUX`, and `AGENT_ROLE` of the pane's codex reached the tool commands both with and without the
  daemon (both in the read-only sandbox and outside the sandbox). The conversation id is passed in
  `CODEX_THREAD_ID` (`CODEX_SESSION_ID` has the same value).
- Codex hooks do not run until the user grants trust for each clone (trust is written in the user's Codex
  settings, and the harness does not write it). When the version is raised to one that adds a hook (`message-stop`), Codex asks to trust again with "Hooks need review". Until the user trusts again, the Codex outbox is not delivered and the notices of held messages do not arrive (only the notice that a `send` to an idle target types arrives). In a trusted clone, when codex with `--no-daemon -s read-only` was
  asked to run `git add -A`, PreToolUse of the guard stopped it.
- A Codex that starts as a new session in a clone that has not been trusted stops at two screens before the first prompt: the folder trust (`Trust this folder?`),
  and then the hook trust (`Hooks need review`). After starting, `harness workers add --agent codex` and the `restart --worker <number> --new` that an Organizer runs
  (including `--closed`) read the pane's screen for up to 45 seconds, and print which screen it stopped at, with the pane id and the screen's name
  (when the first prompt ran, they print that it passed; the exit code does not change). The harness does not answer the screens and does not write the trust. For a Worker clone
  that the harness made, the Organizer answers the screens after it has the user's approval (the user's decision, 2026-11-08; 2026-11-03 allowed answering without approval). The procedure is "Codex trust screens" in the Organizer's role prompt.
  The reason and the measured conditions are in docs/decisions/restart.md of agents-harness, "A new Codex that stopped at a trust screen is reported in the output of workers add and restart".
- `harness restart` also works in Codex panes. The first claude or codex found by following the parents is taken
  as the agent of that pane.
  - The shared daemon also calls itself "codex", so if the codex found is not a descendant of this pane's shell, it
    stops.
  - The flags are reused from the argv of codex, with the role prompt (`-c developer_instructions=…`), the choice
    of resume, and positional arguments removed. The start line has the same form as in the layout, with
    `resume <conversation id>` appended when continuing. The record of the restart is written in the same way.
  - A start line for a new Codex that the harness builds (`harness workers add --agent codex`, `restart --new`, `--closed`, and a new start from the dashboard) passes a
    first prompt as the last positional argument (its content: do not use any tool, do nothing, and wait for the next instruction).
    Codex makes no rollout until its first turn and is not listed in `harness sessions` until then, so `harness message send`
    stops with "no live interactive session matches". Running the first turn makes the rollout, and after the turn the session is
    listed as idle. The time from start to being listed is the length of the first turn (one model call) plus the time until the
    user or the Organizer answers the trust screens. If `message send` stops before the session is listed, wait a little and send
    again. A line that continues (`resume <conversation id>`) passes no prompt because the rollout exists. Claude's lines do not
    change. A Codex pane written in the layout (the legacy form above) is not a line the harness builds, so it passes no prompt, and the Workers
    that `harness start` opens for `min_workers` are Claude only. The reason is in docs/decisions/restart.md of agents-harness, "新しく始める Codex には最初のプロンプトを渡す".
  - It cannot be run from inside the Codex sandbox. Inside the read-only sandbox, the process namespace is
    separate, the only ancestor is `sh`, and the tmux socket could not be reached ("Operation not permitted").
    Outside the sandbox (`-s danger-full-access`), the ancestors were sh, the pane's codex, and the pane's shell,
    and tmux was reachable. When restart is run from inside the sandbox, it stops with the reason, saying to run it
    outside the sandbox (to ask for approval and run it outside).
  - Codex has no SessionStart notice, so whether it came back is confirmed with `restart --status`.
