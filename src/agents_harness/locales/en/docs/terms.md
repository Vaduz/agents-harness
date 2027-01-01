# Terms and writing style

This file defines the words used in replies to the user, messages to other agents, documents, the messages of commands,
commit messages, and Issue comments. Read it before writing sentences. For how terms are decided, see
[Writing documents / Terms are defined in terms.md](./documentation.md#terms-are-defined-in-termsmd).

# Writing style

Write in standard technical language, avoiding colloquial expressions and metaphors. For a word that is not in this
file, use a general technical term. Terms specific to a derived repository are held by the derived repository in its
own documents.

- Write a term that is widely used in software development in katakana or in English, and do not paraphrase it with a native Japanese or Sino-Japanese word.
- Choose the word that a reader of technical books usually sees.
- In a Japanese sentence, write an English word that has a common katakana form in katakana: `list` → リスト, `pane` → ペイン,
  `build` → ビルド, `cache` → キャッシュ, `log` → ログ.
- The words of git (commit, push, pull, branch, merge, rebase), names of commands, and identifiers stay in English.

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
  [Writing documents / State the measurement conditions of external tools](./documentation.md#state-the-measurement-conditions-of-external-tools)).
  - `以前は表も使えたが、今は使わない。` → `表は使わない。`

In the list below, do not use the word at the head of an item; use the word after the arrow. Do not replace words
mechanically. One word often has several meanings, so choose the word that fits the sentence, and rewrite the sentence
if needed. `harness terms` reads only the entries under "Terms", not the words of this list.

Words for tests and checks.

- `検査`, `試験` → テスト (test), チェック (check)
  - What runs code to see whether it behaves as expected is a test: `crate の単体の検査` → `crate の単体テスト`.
  - Anything else is a check: `commit 前の検査` → `commit 前のチェック`, and `検査器` → `チェッカー`.
  - What `harness doctor` does is written 「点検」.
- `判定表` → テーブルテスト
  - `guard の判定表を回す` → `guard のテーブルテストを実行する`
- `門`, `関門`, `門番` → ゲート, チェック, 条件
- `落ちる`, `落とす` → 失敗する, エラーにする
  - A test or a command that does not succeed is 「失敗する」.
  - A check that reports a problem it found as a failure is 「エラーにする」: `docs のチェックが落とす` → `docs のチェックがエラーにする`.
  - Not letting an operation or a commit through is 「止める」.
  - A process that ends unintentionally 「異常終了する」.
- `照合` → 比較する, マッチする
  - To see whether two values are the same is 「比較する」, and to see whether something fits a pattern is 「マッチする」.
- `突き合わせ` → 比較する

Words for commands and running them.

- `打つ`, `回す` (a command) → 実行する
  - `harness check を回す` → `harness check を実行する`. Typing characters or keys into a pane is 「送る」 or 「入力する」.
- `起こす`, `立てる` (a program) → 起動する
- `当てる` (seeds, settings) → 適用する
- `手で` → 手動で
- `素の` → プレーンな, オプションなしの
- `下位コマンド` → サブコマンド
- `効く` → 適用される, 有効になる
  - A value of a setting is 「適用される」, and a feature is 「有効になる」.
- `時間切れ` → タイムアウト

Words for divisions of processing and for structure.

- `工程` → ステップ
- `段` → ステップ, ステージ, セクション
  - One division of processing is a ステップ, a division of a pipeline is a ステージ, and an area of a screen is a セクション.
- `部品` → コンポーネント, 共通の関数
  - For a module, the name of the module can be written instead.
- `枠組み` → フレームワーク
- `雛形` → テンプレート
- `組` → 組み合わせ, ペア, グループ
  - Two that make one are a pair, a collection of several is a group, and an assortment of elements is a combination.
- `群` → グループ

Words for files and data.

- `置き場` → ディレクトリ, 保存先
  - A place where files are put is a ディレクトリ, and where data is kept is a 保存先.
- `作業ツリー`, `木` → ワーキングツリー, ツリー
- `持ち物` → 管理するファイル
- `台帳` → マニフェスト, 一覧
  - A list of files with their hashes is a マニフェスト (manifest), and a list that a person keeps is 「一覧」.
- `登録簿` → レジストリ
- `索引` → インデックス
- `控え`, `写し` → キャッシュ, スナップショット, コピー
  - What is kept to be reused is a cache, the state at one time is a snapshot, and a duplicate is a copy.
- `標本` → サンプル
- `正本` → a sentence of the form 「定義は〜にあります」
  - `設定値の正本は harness-template.toml` → `設定値の定義は harness-template.toml にある`
- `腐る`, `腐り` → 古くなる

Words for reading and referring.

- `取り込む` → `merge する`, `pull する`, マージする
  - A git operation is `merge する` or `pull する`; settings and data are マージする.
  - To read records from outside and keep them is 「インポートする」, and to read the content of a file is 「読み込む」.
- `引く` → 取得する, 参照する, 検索する
  - To read a value is 取得する, to read a document is 参照する, and to look for words is 検索する.
- `走査` → スキャン
- `問い合わせ` → クエリ, リクエスト
  - The condition of a search is a query, and a call to an API is a request.
- `名指し` → 指定する, 参照する, 挙げる
  - Deciding and pointing at a target is 「指定する」, showing where to read is 「参照する」, and only mentioning a name is 「挙げる」.

Words for screens and display.

- `端末` → ターミナル, デバイス
  - The program or screen in which commands run is 「ターミナル」, and a phone or another computer is 「デバイス」.
- `入口` → エントリーポイント, リンク, メニュー
  - In a program it is an entry point; on a screen, a link or a menu.
- `欄` → フィールド, 列, 入力欄
  - An item of data is a field, a vertical series of a table is a column, and where the user types is an input field.
- `面` → 画面, ページ, 背景
- `枠` → スロット, ボーダー, フレーム
  - A number that can be assigned is slots, a line is a border, and an area is a frame.
- `目印` → マーカー
- `印` → マーカー, フラグ, 属性
  - What tells things apart by eye is a marker, a true or false value is a flag, and a value attached to data is an attribute.
- `字下げ` → インデント

Words for the harness and agents.

- `届ける` → 配布する
  - Putting a file of the harness into a clone is 「配布する」: `届けたファイル` → `配布したファイル`.
- `配線` → フックの設定, or the name of the settings file
  - When the reader needs to know which file it is, write its name, such as `.claude/settings.json`.
- `hook` as a word in a Japanese sentence → フック
  - Names of commands, keys, file names, event names, and quotations of what another program prints stay in English, such as `harness hook` and `core.hooksPath`.
  - Where the sentence does not say which hook it is, write 「git のフック」 or 「ホストのフック」.
- `道具` → ツール
- `役割文` → 役割プロンプト ("role prompt" in English)
- `抜け道` → 回避手段
- `鍵` → キー, API キー
  - `公開鍵` (public key) and `秘密鍵` (private key) are used as they are.
- `LLM` → AI
  - Identifiers in code do not change.

# Terms

Follow the entries below in addition to the words of the list under "Writing style".
One entry is one word. The head of an entry is the word to use, and the lines below it are the meaning, the words
not used, the words also checked in derived repositories, and a note. Write a word that is not used as a phrase long
enough not to be contained in a word of another meaning. The words are Japanese, so the Japanese words are kept as
they are in inline code, and only the explanations are translated. When no word is also checked in derived repositories, that
line holds `無し` ("none").

- `バージョン`
  - Meaning: The version of software. "A pinned version", "pinning a version", "a new version".
  - Not used: `固定した版`・`新しい版`・`版の固定`
  - Also checked in derived repositories: `無し`
  - Note: The words for a language, `日本語版` and `英語版` (Japanese edition, English edition), and for a kind of build, `リリース版`
    (release build), are kept.
- `バージョンアップ`
  - Meaning: Replacing the version of the harness with a new one. The noun is "バージョンアップ", and the verbs are "バージョンアップする" and "バージョンアップされる".
  - Not used: `版上げ`・`バージョンを上げ`・`バージョンの上げ`・`自動の上げ`
  - Also checked in derived repositories: `版上げ`
  - Note: Rewriting only the number of the version is written as `バージョンの数字を進める` (advancing the number of the version). A
    `上げ` of another meaning is kept, such as `立ち上げ`, `取り上げ` and `閾値を上げる` (raising a threshold).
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
  - Meaning: What a hook copies of a session's words (the text of a person and of the agent, and the commands the agent ran) and keeps outside the clone. `harness recall` searches it. One item of it is a 「保管した件」.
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
  - Meaning: An argument on a command line that starts with `--`. A value that is true or false ("flag" in English) is also written with this word.
  - Not used: `旗の組み方`・`旗を`・`旗は`・`旗が`
  - Also checked in derived repositories: `無し`
- `ステップ`
  - Meaning: A division of processing. A unit into which a function is divided, or one step of `harness check`.
  - Not used: `段の関数`・`段の並び`・`段目`・`の段で止まる`
  - Also checked in derived repositories: `段の関数`
  - Note: `工程` is not used. The names of sections of a plan ("stage 1") and levels within the same sequence (lowering the level of effort by one) are written as "段階". The depth of a directory is written as "階層".
- `手順`
  - Meaning: Something done in order with numbers.
  - Not used: `手順の段`
  - Also checked in derived repositories: `無し`
- `キー`
  - Meaning: "key" in English: a key of the keyboard of the dashboard, an ssh key, and a value that identifies a cache or a row. "キーボード" is the same.
  - Not used: `鍵と動詞`・`鍵盤`
  - Also checked in derived repositories: `鍵と動詞`
  - Note: `公開鍵` and `秘密鍵` are the usual terms and are used as they are. `鍵` alone is not used.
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
  - Note: The automatic senses, "機械で止める" (blocked automatically), "機械が読む" (read by a program), "機械可読", and "機械的に", and "状態機械" (state machine) stay. A derived repository may write a physical machine in another context, so it is not checked there.
- `確認`
  - Meaning: To examine a fact or a state and learn that it holds. "確認する" (confirm), "確認できる" (can confirm), "確認させる" (have someone confirm), "確認方法" (how to confirm), and "確認しない観点" (the aspect that is not checked).
  - Not used: `確かめ`
  - Also checked in derived repositories: `無し`
  - Note: Do not use any conjugated or noun form of `確かめ` (`確かめる`, `確かめない`, `確かめた`, `確かめられない`, `確かめ方`, and so on); write the "確認" form instead. `確かめない欄` is written `確認しない観点` (the words `harness doctor` prints), and the Issue item name `確かめ方` is written "確認方法". A document that a derived repository owns (one that was placed once as a seed and then edited) cannot be fixed from the harness side, and its writer may use another word in its own documents, so it is not checked there. When the user's own words are quoted verbatim, `確かめ` may stay as it is.
- `観点`
  - Meaning: Each of configured, installed and invocation when `harness doctor` inspects one item. Each aspect has a result (pass, fail, missing, or not checked). In English, `aspect`.
  - Not used: `点検の列`・`点検のマス`
  - Also checked in derived repositories: `無し`
  - Note: `cell` in identifiers and code comments does not change.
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
  - Meaning: A fixed moment in the agents' work at which the commands of the settings are run. There are four: `worker_add`, `worker_remove`, `task_accept` and `session_start`. The `[[phase.<phase>]]` of the settings and `harness phases`.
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
- `記録の持ち主`
  - Meaning: The Organizer's clone that the records kept outside the clones (tasks, saved conversations, requests of set times, cloud Workers) belong to. The harness writes it in `agents-harness/repos/<key>.json` (the claim).
  - Not used: `記録の所有者`
  - Also checked in derived repositories: `無し`
- `記録を引き継ぐ`
  - Meaning: To make the records of a former place, or records that were set aside, the records of this clone, with `harness records adopt`.
  - Not used: `記録を引き取`, `記録を取り戻`
  - Also checked in derived repositories: `無し`
- `記録を退避する`
  - Meaning: To move the records under a key into `set-aside/` with `harness records set-aside`, so that they are not used. Nothing is deleted.
  - Not used: `記録を脇に`, `記録を隔離`
  - Also checked in derived repositories: `無し`
