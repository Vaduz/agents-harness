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
  loaded (→ [Flags for each role](./sessions.md#flags-for-each-role)). At the end of the turn it reports the states of the Workers as a table, and the user's actions and their background below the table (the form is in "Report at the end of the turn" of the role prompt).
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
- The Organizer reads `harness sessions --json` as a supplement to ListAgents. Codex sessions that ListAgents does
  not list (→ [Starting and managing sessions / Codex panes](./sessions.md#codex-panes)) and hand-started sessions without a role also appear
  in it as running on this machine. The destination to send to is still the ListAgents row, and
  `harness sessions` is read only to confirm which sessions are running.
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
