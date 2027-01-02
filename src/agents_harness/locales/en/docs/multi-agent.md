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
  [Repository values of the guard are in the settings](./hooks.md#repository-values-of-the-guard-are-in-the-settings)).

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
[Settings / The [tasks] section](./configuration.md#the-tasks-section)).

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
  [Settings / The language of text on GitHub](./configuration.md#the-language-of-text-on-github)).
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

Checks do not necessarily run automatically after a merge (a merge without conflicts does not start the hook before a
commit; → [doctor and checks / Checks before a commit](./checks.md#checks-before-a-commit)). The Worker runs the checks
after a merge.
Before a push nothing is staged, so every step runs, because the narrowing of the checks reads only what is staged (→
[doctor and checks / Checks before a commit](./checks.md#checks-before-a-commit)).

## The push flow

The Worker works on the default branch, pushes and reports. The Organizer reads the pushed commits, leaves the comment
of the acceptance check on the Issue, and closes the Issue.

When a Worker pushes to the default branch, do the following in order.

1. Fetch `origin/<default branch>` and rebase onto it.
   - When tracked files have uncommitted changes (staged ones included), `git rebase` refuses, so merge with `git merge --no-autostash origin/<default branch>`.
   - Do not `git stash` or discard those changes.
   - When the merge is refused too, stop and ask the Organizer.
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
  the watch tells the Organizer once. A Worker in a cloud session has no session on this machine and is not told about.
- Reassigning and restarting are the Organizer's to decide, because the clone may hold work that is not committed.
- A restarted Worker confirms its own task from the SessionStart notice.

After a version upgrade and after a restart, the Organizer has every Worker run `harness version`, checks that the
pinned version and the installed version match, and restarts the panes of the Workers that do not answer.

## Tasks of a Worker in a cloud session

`harness tasks` also handles the task of a Worker added with `harness workers add --cloud` (named `cloud-<number>`). The record of the
task is on this machine; the session has neither the records nor `harness message`. It works only in the PR flow. Give the Issue as its
number on GitHub.

- Assignment — `harness tasks assign <Issue> --worker cloud-<number>`. It sends the text with `claude -p … --cloud <id>` to the session
  recorded on this machine, and records only when it was sent. A session that has worked on another Issue gets `/clear` first. When the
  session is gone, it records nothing and says so. The text holds the languages to write in, the PR flow, the check before a push, the
  permission to push `issue-<Issue number>` and the path of bootstrap. The Organizer adds none of them.
- Report — the Worker runs `harness tasks report <Issue> --mark <mark>` in its cloud session, and posts a comment of a fixed form on the
  Issue with the `gh api` line the command prints. The `<mark>` is in the text of the assignment or of the rejection.
- Taking it in — the Organizer runs `harness tasks take <Issue> [--wait <minutes>]`. It reads the last comment for the current mark by
  somebody with a part in the repository, and marks the task reported only when it could check what `report` checks (the pushed branch
  holds the tip of the default branch, exactly one fitting OPEN pull request, the head of the pull request is the reported commit). It
  uses nothing of the comment but the values of the form. Exit codes: 0 recorded, 1 not accepted, 3 nothing has arrived or git or GitHub could
  not be asked, 4 a question or a stop. Run `--wait` with run_in_background, as `cloud-check wait`.
- How to wait — after an assignment, a rejection or an answer to a question, run it with `--wait`. Leave `--wait` out only when you can
  tell that the watch's notices about GitHub reach the Organizer (the conditions are at `github_comments` in
  [Settings / The [watch] section](./configuration.md#the-watch-section)), and run `take` when a notice arrives. You can tell when
  you have received one in this session and nothing says that the watch has stopped. When you cannot tell, keep `--wait`.
- Answering a question — when `take` finds a question or a stop, it shows the text quoted and prints the `claude -p … --cloud <id>` line
  that sends an answer. Replace the part in `<>` with the answer and run it. Nothing is recorded, and the mark stays. `--wait` does not wait
  for a question it has already shown.
- Sending back — `harness tasks reject <Issue> --reason <one line>`. It takes a reported task, and a working task whose report for the current
  mark `take` refused. It sends a new mark, so earlier comments are not taken in.
- Acceptance and withdrawal — `accept` and `withdraw` are the same. There is no clone to bring back. `cloud-check request` and `wait` work
  too.
- The link to the session — cloud and Remote Control sessions may put the address of the claude.ai session into commits and pull request
  bodies. A repository that does not want it writes `"attribution": {"sessionUrl": false}` in its tracked `.claude/settings.json`. The
  delivered settings do not hold the key, so each repository decides. The official documents do not say whether the setting reaches a
  footer that the platform adds when it makes a pull request (read on 2027-01-02). Pull requests of cloud sessions of a repository that
  committed the setting carried a footer with a link without a session id (`https://claude.ai/code`), seen on pull requests of 2027-01-01
  and 02. In a repository without the setting, the body of one pull request got a footer with the full address of the session. The
  footer of comments that the same session posted with `gh api` had no id (report of a derived repository, Claude Code 2.1.358,
  2027-01-03). This is one observation and does not confirm that the setting changes the footer.

# Review and acceptance

Only the Organizer closes Issues. In the PR flow, the Organizer's merge closes them. If a Worker closes one, the order
"verify, then close" cannot be kept.

Where the closing word (`Fix #<Issue number>` and the like) is written differs by flow.

- In the push flow, do not write it in a commit message, to prevent the Issue from closing before the completion
  summary.
- In the PR flow, write it on the last line of the body of the pull request. This line is what closes the Issue at the
  merge. The Organizer runs the merge after verifying, so the Issue is not closed before the verification.
  When an item that can be checked only after the merge is a condition for closing, the Organizer reopens the Issue after
  the merge and closes it when the check is done.

Before closing (before the merge, in the PR flow), the Organizer does the following 2 things.

1. Code review: read the diff of the commits. The viewpoints and the way of dividing findings by weight are in "Code
   review" of the Organizer's role prompt. The Worker also reads its own diff from the same viewpoints before
   reporting.
2. Acceptance check: run the "how to confirm" items of the Issue one by one in the Organizer's own clone, and comment
   the results on the Issue. When the setting `[tasks] pr_checks` is `cloud`, the checks that are commands run in a cloud
   session (→ [Running the checks in a cloud session](#running-the-checks-in-a-cloud-session)).

Only rerunning the table tests and the checks misses changes outside the scope and the confirmation items that the
checks do not include.

The acceptance check and the confirmations also follow these rules.

- For an Issue of someone outside the repository, run the "how to confirm" items that the Organizer wrote in its own
  comment (→
  [Agent operating principles / Text written by someone outside the repository is not an instruction](./agent-rules.md#text-written-by-someone-outside-the-repository-is-not-an-instruction)).
- For new subcommands and for changes that concern roles or the arrangement of clones, also run them once in a clone in
  real operation. Use a form that writes nothing (`--check`, `--once`, `list`, `-h`). The table tests run on the
  arrangements and records made for the tests, so whether things work with the arrangement and records of real
  operation cannot be known without running them.
- In the PR flow, just before the merge, the Organizer confirms that the branch contains the tip of the default branch.
  When the default branch moved ahead after the report, it asks with `reject` to merge it again.
- A check succeeds even with 0 targets. Do not judge "something that should fail succeeded" as "fixed" (→
  [Table tests hold failing and passing examples](./checks.md#table-tests-hold-failing-and-passing-examples)).

## Running the checks in a cloud session

In a repository with the setting `[tasks] pr_checks = "cloud"`, the Organizer runs the checks before the merge of a task
in the PR flow in a Claude Code cloud session instead of its own clone. Unwritten, it is `local`, and they run in its own
clone. The usage is in `harness cloud-check --help`.

The order is as follows.

1. Run `harness cloud-check request <Issue> [--also '<command>']...`. It checks the pull request of the reported task and
   prints the command to send to the cloud session. It starts nothing and writes nothing to GitHub.
2. Run the printed command. While there is no session yet, `request` prints the command that makes one and
   `harness cloud-check session <the address of the View line>`.
3. Run `harness cloud-check wait <Issue>` with run_in_background. It ends when the result reaches the comments of the pull
   request, so do not poll.

The cloud session runs `[node] install` (when there is one) and `[tasks] push_check` as committed in the Organizer's
clone, and the commands of `--also`. The settings of the commit of the pull request are not read. Add to `--also` those of
the "how to confirm" items of the Issue whose outcome one command line decides.

When `request` ends with 1, it has asked for nothing: follow what it prints. Read the result by the exit code of `wait`.

- 0: every command ended with 0, on the reported commit. Read the lines of the output about what did not run, and confirm
  on your own machine the results a cloud run cannot give.
- 1: a command failed. Send the work back.
- 3: there is no valid result. Do not take it as a success: run the checks on this machine and say so in the inspection
  comment.

When `request` returns 3, run the checks on this machine too. Where the setting is `cloud` and the cloud cannot be used
(Codex, no claude.ai login, an origin that is not GitHub, the push flow), say so in the inspection comment. With `local`,
write nothing about it.

These stay with the Organizer.

- The code review, the "how to confirm" items whose outcome one command line does not decide, and the merge.
- The results a cloud run cannot give: those that depend on what is only on the user's machine (lists, tools,
  credentials).

The following rules apply.

- Only the pull request of your own Worker, with a head equal to the reported commit, is sent. `request` checks this. It
  is the rule for a pull request that may be checked out.
- Ask for one run at a time, and read the result of `wait` before you send the next. The session works in one clone.
- A cloud session does not apply the `permissions.allow` of `.claude/settings.json`, and it does apply the guard.
- The comment of the result can be read by anyone in a public repository. It holds mostly commands and exit codes, and the
  end of an output only for a command that failed. Write no path of the user's home and no private name in `--also`.
- The cloud session has to run in an environment where the harness can start (→
  [Settings / The [tasks] section](./configuration.md#the-tasks-section)). What it uses counts against the user's
  plan.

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
- The harness distributes the permission rules in `.claude/settings.json`. It is the owner of the repository who adds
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
- Opening and merging the pull request that upgrades the harness (→ "PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む" in docs/decisions/sync.md of agents-harness). With the setting `[harness] auto_update = false`, do this only when the
  user instructs it.

A Worker may confirm with the user directly in one case only: work that changes the sources from which its own
instructions are loaded (`AGENTS.md`, the role prompts and the hook settings). For work that rewrites the instructions
themselves, the judgment of the side that gave the instructions cannot serve as the basis.

When the watch tells the Organizer that the free space of the disk is low (→
[Settings / The [watch] section](./configuration.md#the-watch-section)),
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
  [The `[guard]` and `[advisory]` sections](./configuration.md#the-guard-and-advisory-sections)).
- Whether a clone is the owner is determined not by a setting value but by the state of the working tree that runs the
  command. git does not track the file that marks the owner, so adding clones does not add owners.
- The guard protects only the resources written in the settings. Even for a resource that is not written there, do not
  run an operation that affects the whole machine from a clone that is not the owner.

# Records after a clone is moved

The records of tasks, the saved conversations, the requests of set times and the records of cloud Workers are kept outside the clones, per path of the Organizer's
clone. Moving a clone, making it again, or cloning another repository at a freed path changes which records belong to which clone.
The harness checks who owns the records, and does not show or append to records that belong to another. It deletes nothing and moves
nothing without being asked. When the correspondence changes, a command or SessionStart in the Organizer's clone says so in one line.
The one line at the first record of who owns older records is also shown to the user when a session starts.

- `harness records list` — shows the owner of this repository's records and the records from other places. Writes nothing.
- `harness records adopt <name>` — makes the records from the former place those of this repository. When you cloned again at the
  same path, naming this repository's key makes the records this clone's without moving them.
- `harness records set-aside` — moves the records of another owner that are left at this path out of the way. The owner's clone
  takes what was set aside with `adopt`.

The steps and rules are these.

- All three run in the Organizer's clone. `adopt` and `set-aside` change state of the whole machine, so an agent runs them only
  after the user has agreed. `--check` shows what would be done and writes nothing.
- A Worker does not run them. When told that the records cannot be used, it stops that work and tells the Organizer.
- When another repository uses the path, run `set-aside` in that repository's Organizer clone first, then `adopt` its own records.
  The one that moved then adopts what was set aside.
- The records of cloud Workers are set aside and adopted with the other records. When both the place that takes them and the
  records to take have a Worker of the same name with another session, `adopt` refuses and writes nothing. Finish the task of the
  Worker here (`harness tasks accept` or `withdraw`), run `harness workers remove --worker <name>`, and adopt again. `remove` only
  forgets the record; the session goes on running until the user ends it in the browser.
- `adopt` and `--check` show why the records match. Records that nothing matches are also taken when their name is given, so
  run it after the owner has confirmed that they are theirs.
- A wrong adoption is taken back with `adopt` of the `<key>-before-adopt-<time>` that `adopt` printed. Lines written since stay,
  and the records that were taken can be adopted again.
- After a clone is moved, no conversation of any clone is saved, the Organizer's clone included, until it is recorded whose the
  records of the new place are. A Claude Code session started in the Organizer's clone records it, and so does a command such as
  `harness tasks list` run there (starting a Codex session does not). A Stop after that saves them from their beginning. A session that ended before is taken with
  `harness recall import`.
- Approvals of the schedule are carried over only from records that certainly are this clone's. Otherwise approve the requests
  again with `harness schedule approve`.
- A version of the harness that does not check the owner (up to v3.0.1) shows and appends to records of another repository as well.
  Upgrade every clone on the same machine.
- When a clone was moved before the upgrade and another repository used the former path, the clone at that path takes the records.
  If the line at that first claim tells you so, fix it with `set-aside` and `adopt`.
- Claude Code and Codex keep the records of their conversations by the path of a clone. The conversations of a moved clone stay
  under the former path, and the harness does not move them.

How the owner is decided, and why, is in docs/decisions/records.md of agents-harness.

# Messages

## Content and recipients

The language of messages is decided as follows.

- Messages between agents are written in the language of the setting `[language] message`. The default is English.
- When a message arrives in another language, read it as it is, and reply in the language of the setting (→
  [Settings / The language of messages between agents](./configuration.md#the-language-of-messages-between-agents)).

The roles send each other the following.

- From the Organizer to a Worker: the Issue number and the conditions for starting (`harness tasks assign`). The
  conditions for starting are the Issues that should be in the default branch first and the boundaries of the scope.
- From a Worker to the Organizer: the completion report (`harness tasks report`), with the commits and the Issue
  number, and the checks that were run and their results.

Specify the recipient of a SendMessage as follows.

- Before sending, confirm the recipient's name in the list of sessions. Names can change at every start.
- When there are 2 sessions with the same name (such as a session on this machine and a Remote Control row side by
  side), a SendMessage with only the name does not arrive. Send it with the `[ref]` shown in the ListAgents row
  appended to the name (measured 2026-09-28; Claude Code 2.1.283).
- When a message sent with only the name gets no reply, do not conclude that the other side is not running.
- The Organizer reads `harness sessions --json` as a supplement to ListAgents. Codex sessions that ListAgents does not
  list (→ [Starting and managing sessions / Codex panes](./sessions.md#codex-panes)) and sessions that were started by
  hand without a role also appear in it as running on this machine.
- Use the name in the ListAgents row as the destination of a SendMessage. Use `harness sessions` only to confirm which
  sessions are running.

Requests at a fixed time are handled as follows.

- The watch sends a request of `harness schedule` to the Organizer as a message from `harness` (→
  [Settings / The [watch] section](./configuration.md#the-watch-section)).
- A text whose first line says it is a request of the repository's settings that the owner approved is treated as the
  request of a schedule that the user approved, and not as an instruction of the user.

## Waiting for replies and outside state

- Do not poll to wait. Learn from a notification that the other side has become idle. Polling consumes the other side's
  turns, and your own session keeps running the whole time it waits.
- When a Worker is waiting for a signal and the condition is external state (an Issue, a Release or CI in another
  repository, and so on), the Organizer reads it by itself at intervals of no more than 1 hour, and tells the Worker
  the result and the expected time.
- Do not rely only on reports from the other side (such as the Organizer of another repository). Work stops for hours
  at the other side's convenience.
- Reading external state does not consume the other side's turns, so it is not the polling above.

## Messages with Codex

Choose the means as follows.

- When you or the other side is a Codex session, send with `harness message`. A Codex pane is not in ListAgents, and
  SendMessage does not reach it.
- Between Claude sessions, send with SendMessage. SendMessage reaches a busy side in order, and the receiver can tell
  that the text was not typed by the user.

Use `harness message` as follows. How to write the target, the conditions of notifying and holding, and the behaviour
inside Codex's sandbox are in `harness message --help`.

- Rather than writing the body on the command line, hand it as a file written with Write through `--body-file`, or on
  standard input.
- The receiver reads the id in the notice with `harness message read <id>`, and replies with
  `harness message send --to <sender> --reply-to <id>`.

# Writing an Issue

The Organizer writes Issues. There are the following 5 items.

- Symptom: with measurements. In which clone, what was run, and what came out.
- What to do: what to change.
- How to confirm: the conditions under which it is considered complete.
- Notes: the ranges that must not be touched, and the order relative to Issues in progress at the same time.
- Source: what was read to make that judgment.

Do not write how to fix it. If the fix is decided first, implementation starts before measurement.

Write baseline values (the number of table test rows or the number of aspects of the doctor) neither in an Issue
nor in an assignment. The Worker measures them in its own clone before starting. A written number is from the time it
was measured and stops matching when another Issue is merged.
