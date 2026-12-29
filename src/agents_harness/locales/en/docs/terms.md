# Terms and writing style

The source of the words used in replies to the user, messages to other agents, documents, commit messages, and Issue
comments. Read it before writing sentences. For how terms are decided, see
[Writing documents / Keep the source of the terms in terms.md](./documentation.md#keep-the-source-of-the-terms-in-termsmd).

# Writing style

Write in standard technical language, avoiding colloquial expressions and metaphors. For a word that is not in the
list, use a general technical term. Terms specific to a derived repository are held by the derived repository in its
own documents.

Follow these seven rules. Each example is a sentence before and after the change. The examples are Japanese, so they
are kept as they are in inline code.

- Use no metaphor and no personification for programs, checks, and documents. Say what happens.
  - `片方が腐る` → `片方だけが古い内容のまま残る`
  - `赤くしない` → `失敗にしない`
- Write no sentence that only judges, stresses, sums up, or announces.
  - `そこに価値がある。` → Delete the sentence, or say what happens.
- Use a contrast ("not A but B") only when the reader would otherwise take A.
  - `これは推測ではなく実測の値です。` → `この値は実測です。`
- State one thing in one sentence, and put the condition before the result.
  - `固定を上げます。ただし origin が新しいときは上げません。` → `origin の固定が新しくなければ、固定を上げます。`
- Do not nest parentheses. Do not put a condition that the reader needs inside parentheses.
  - `再起動します（idle（5 分以上）のセッションだけ）。` → `5 分以上 idle のセッションを再起動します。`
- Put one rule or one behavior in one list item.
  - `固定を上げ、失敗したら戻し、次の開始では試さない。` → Split it into three items.
- A document keeps the current rule or behavior, and one sentence of reason where the reader would act differently
  without it. Write rejected options, earlier forms, and records of measurements in the decision records. The
  conditions of a measurement that go with the behavior of an outside tool stay in the document (→
  [Writing documents / Attach the measurement conditions to the behavior of external tools](./documentation.md#attach-the-measurement-conditions-to-the-behavior-of-external-tools)).
  - `以前は表も使えたが、今は使わない。` → `表は使わない。`

# Terms

One entry is one word. The head of an entry is the word to use, and the lines below it are the meaning, the words
not used, the words also checked in derived repositories, and a note. Write a word that is not used as a phrase long
enough not to be contained in a word of another meaning. The words are Japanese, so the Japanese words are kept as
they are in inline code, and only the explanations are translated.

- `バージョン`
  - Meaning: The version of software. "A pinned version", "pinning a version", "a new version".
  - Not used: `固定した版`・`新しい版`・`版の固定`
  - Also checked in derived repositories: `無し`
  - Note: The words for a language ("Japanese edition", "English edition"), and for a kind of build ("release build") are kept.
- `バージョンアップ`
  - Meaning: Replacing the version of the harness with a new one. The noun is "バージョンアップ", and the verbs are "バージョンアップする" and "バージョンアップされる".
  - Not used: `版上げ`・`バージョンを上げ`・`バージョンの上げ`・`自動の上げ`
  - Also checked in derived repositories: `版上げ`
  - Note: Rewriting only the number of the version is written as "advancing the number of the version". The words of other meanings that contain 上げ, such as raising a threshold, are kept.
- `再起動`
  - Meaning: Ending the claude or codex of a running pane, or a server, and starting it again in the same conversation. `harness restart`.
  - Not used: `起こし直`・`起き直`
  - Also checked in derived repositories: `起こし直`・`起き直`
  - Note: Simply starting is written as "起動", not as a restart.
- `ウィンドウ`
  - Meaning: A division of quota usage, the width over which times are compared, and the range in which a file is read.
  - Not used: `窓が閉じ`・`窓を開け`・`quota の窓`・`誤差を見込んだ窓`
  - Also checked in derived repositories: `無し`
  - Note: Identifiers, key names, and file names are not changed.
- `イベントログ`
  - Meaning: The pane in which the dashboard of `harness watch` accumulates changes of state, lines of command output, arrivals of access, and so on in time order, and that record.
  - Not used: `出来事の記録`・`出来事の pane`・`出来事の log`
  - Also checked in derived repositories: `無し`
- `イベント`
  - Meaning: One line or one item of the event log.
  - Not used: `出来事`
  - Also checked in derived repositories: `無し`
  - Note: Things that were already called events, such as the event names of hooks and the events of `--json` in codex, are kept as they are.
- `担当`
  - Meaning: The one Issue that a Worker's clone holds, and how far it has come (working, reported, done). `harness tasks` records it.
  - Not used: `持ち場`・`アサイン`
  - Also checked in derived repositories: `無し`
  - Note: The name of the command `harness tasks` and the names in the record's Schema and keys are not changed. 「タスク」 used for a unit of work or a conversation (not the Issue that a Worker's clone holds) is outside this term.
- `発言の保管`
  - Meaning: What a hook copies of a session's words (the text of a person and of the agent, and the commands the agent typed) and keeps outside the clone. `harness recall` searches it. One item of it is a 「保管した件」.
  - Not used: `発言のログ`・`会話の履歴`
  - Also checked in derived repositories: `無し`
  - Note: What the host keeps of the same (Claude's `~/.claude/projects`, Codex's `~/.codex/sessions`) is called the 「会話の記録」, to tell it from this term. The name of the command `harness recall` and of the settings section `[recall]` are not changed.
- `起動`
  - Meaning: Starting a program such as harness, bootstrap, a hook, guard, a server, the claude or codex of a pane, or a checker.
  - Not used: `を起こす`・`で起こす`・`を起こし`・`で起こし`・`を起こせ`・`で起こせ`
  - Also checked in derived repositories: `無し`
  - Note: A use of "起こす" that does not mean running a program, such as `問題を起こす`, is kept.
- `開始`
  - Meaning: Beginning a session or a piece of work.
  - Not used: `新しく起こす`・`手で起こした`
  - Also checked in derived repositories: `無し`
- `停止`
  - Meaning: A server, a process, a pane, a session, or watch ending, or ending it. It also refers to waiting without making progress.
  - Not used: `サーバを止め`・`プロセスを止め`・`ペインを止め`・`セッションを止め`・`watch を止め`
  - Also checked in derived repositories: `無し`
  - Note: The sense in which guard, a check, a classifier, or a hook refuses an operation or a commit, and the sense in which a command gives a reason and ends with exit code 1 or 2, stay as "止める". When unsure, divide by whether the side that stops is something running, or the side that is stopped is an operation.
- `フラグ`
  - Meaning: An argument on a command line that starts with `--`.
  - Not used: `旗の組み方`・`旗を`・`旗は`・`旗が`
  - Also checked in derived repositories: `無し`
- `工程`
  - Meaning: A division of processing. A unit into which a function is divided, or one step of a check.
  - Not used: `段の関数`・`段の並び`・`段目`・`の段で止まる`
  - Also checked in derived repositories: `段の関数`
  - Note: The names of sections of a plan ("stage 1") and levels within the same sequence (lowering the level of effort by one) are written as "段階". The depth of a directory is written as "階層".
- `手順`
  - Meaning: Something done in order with numbers.
  - Not used: `手順の段`
  - Also checked in derived repositories: `無し`
- `キー`
  - Meaning: A key of the keyboard of the dashboard. "キーボード" is the same.
  - Not used: `鍵と動詞`・`鍵盤`
  - Also checked in derived repositories: `鍵と動詞`
  - Note: The key of ssh, and a value used to identify a cache or a row (key in English), stay as "鍵".
- `操作`
  - Meaning: What is executed by pressing a key in the dashboard (restart, stop, open, update, add, start, focus).
  - Not used: `キーと動詞`・`動詞の一覧`
  - Also checked in derived repositories: `無し`
  - Note: The "動詞" that refers to the name in `harness <name>`, and the grammatical words for transitive and intransitive verbs, are out of scope.
- `ユーザ`
  - Meaning: A person who uses the harness or an agent. The instruction of the user, the environment of the user, confirming with the user. It is written "ユーザ" without the long vowel mark.
  - Not used: `利用者`・`ユーザー`
  - Also checked in derived repositories: `無し`
  - Note: A derived repository may write the users of its own service or the notation of its UI with another word, so it is not checked there. Identifiers, key names, file names, and English sentences are not changed.
- `マシン`
  - Meaning: A PC. One computer on which the harness or an agent runs. This machine, another machine, once per machine, applies to the whole machine.
  - Not used: `同じ機械`・`その機械`・`この機械`・`別の機械`・`無い機械`・`在る機械`・`機械ごと`・`機械全体`・`機械の上`
  - Also checked in derived repositories: `無し`
  - Note: The automatic senses, "機械で止める" (blocked automatically), "機械が読む" (read by a program), "機械可読", "機械照合", and "機械的に", and "状態機械" (state machine) stay. A derived repository may write a physical machine in another context, so it is not checked there.
- `確認`
  - Meaning: To examine a fact or a state and learn that it holds. "確認する" (confirm), "確認できる" (can confirm), "確認させる" (have someone confirm), "確認方法" (how to confirm), and "確認しない欄" (the cell that is not confirmed).
  - Not used: `確かめ`
  - Also checked in derived repositories: `無し`
  - Note: Do not use any conjugated or noun form of `確かめ` (`確かめる`, `確かめない`, `確かめた`, `確かめられない`, `確かめ方`, and so on); write the "確認" form instead. `確かめない欄` is written "確認しない欄", and the Issue item name `確かめ方` is written "確認方法". A document that a derived repository owns (one that was placed once as a seed and then edited) cannot be fixed from the harness side, and its writer may use another word in its own documents, so it is not checked there. When the user's own words are quoted verbatim, `確かめ` may stay as it is.
- `記録が無い`
  - Meaning: The word `harness stats` uses for the time before the events log began. It means that there was no record then, not 0 and not "nothing happened".
  - Not used: `記録なし`・`データなし`
  - Also checked in derived repositories: `無し`
  - Note: The time the log began is shown in the table and in the HTML file.
- `観測していない`
  - Meaning: The word `harness stats` uses for the time in which the writer of the events log (the watch) was not there. It is counted as none of busy, waiting and idle.
  - Not used: `観測外`・`欠測`
  - Also checked in derived repositories: `無し`
  - Note: Tokens that cannot be read (no conversation record, or one that cannot be read) are "読めない", and Codex's waiting is "観測できない"; they are different from this word.
- `フェーズ`
  - Meaning: A division at fixed moments of the agents' work, at which the commands of the settings are run. There are four: `worker_add`, `worker_remove`, `task_accept` and `session_start`. The `[[phase.<phase>]]` of the settings and `harness phases`.
  - Not used: `フェイズ`, `局面`
  - Also checked in derived repositories: `無し`
  - Note: How far a Worker's task has gone (working, reported, done) is written "段階" and is a different thing from a phase.
- `PR の形`
  - Meaning: One of the two flows in which a Worker hands over work. The Worker works on a branch, opens a pull request whose body says `Fix #<Issue number>`, and the Organizer reviews it on the pull request and merges it. The setting is `[tasks] flow = "pr"` (the one used when it is not written).
  - Not used: `PR 方式`, `PR フロー`, `PR ベース`
  - Also checked in derived repositories: `PR 方式`・`PR フロー`
  - Note: The key `flow` of the settings and its value `pr` do not change.
- `push の形`
  - Meaning: The other of the two flows in which a Worker hands over work. The Worker works on the default branch and pushes to it, and the Organizer reads the pushed commits. The setting is `[tasks] flow = "push"`.
  - Not used: `push 方式`, `push フロー`, `trunk ベース`
  - Also checked in derived repositories: `push 方式`・`push フロー`
  - Note: The key `flow` of the settings and its value `push` do not change.
