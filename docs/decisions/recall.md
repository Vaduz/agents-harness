# セッションの発言の保管と harness recall の決定

hook がセッションの発言と打ったコマンドを clone の外に保管し、`harness recall` で探す形に関する決定を置く。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、使い方は
[docs/commands.md / recall](../commands.md#recall)と
[README.ja.md / 過去のセッションの発言を検索する](../../README.ja.md#過去のセッションの発言を検索する)にある。設定のキーは
[src/agents_harness/docs/configuration.md / [recall] の節](../../src/agents_harness/docs/configuration.md#recall-の節)にある。
担当の記録（`harness tasks`）の形は
[docs/decisions/tasks.md / Worker の担当は clone ごとの追記だけの記録から読み、機械で見る](./tasks.md#worker-の担当は-clone-ごとの追記だけの記録から読み機械で見る)にある。

# 発言の保管は clone の外にセッションごとの追記だけのファイルで持つ

- 症状（実測、2026-11-11、このマシン）: 過去のセッションで何を話し、何を打ったかを、後から探す道が無い。会話の記録はホストが書くが、Claude は 30 日より古いものを消す
  （`~/.claude/projects` は 2.79 GB・主な記録 805 本で、最も古いものは 2026-10-12。`~/.claude/settings.json` に `cleanupPeriodDays` は無い）。Codex は消さない
  （`~/.codex/sessions` は 379 MB・386 本）。どの会話がどの clone・役割・Issue の作業だったかは、会話の記録からは分からない。担当の記録とイベントの記録は、
  会話の識別子を持つが、発言の中身は持たない。
- 決定:
  - 置き場は `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/recall/<リポジトリ>/<識別子>.jsonl`（メッセージの `messages/`・担当の `tasks/`・イベントの `events/` の隣。clone の外。ディレクトリは 0700、ファイルは 0600）。
    - `<リポジトリ>` は担当の記録と同じ鍵（`worker_clone::repo_key`: Organizer の clone の名前と、その実体のパスの hash）。Worker の clone のセッションは、Organizer の clone から決めた鍵の下に入るので、Organizer から打った既定の検索に出る。
      Organizer の clone とも Worker の clone とも読めないディレクトリ（git の clone でない）のセッションは保管しない。git の clone で、Organizer と読めるものは、自分のルートの鍵になる。
    - `<識別子>` は `harness sessions --json` の identifier と同じ形（`claude-<会話の id>`・`codex-<会話の id>`）。
    - 1 行は JSON で、`k` が種類を言う: `head`（セッションごとに 1 回。`ident`・`agent`・`session_id`・`clone`・`cwd`・`role`・`pane`・`host_path`・`parent`）、`say`（保管した件。`t` ホストの時刻・`w` 話し手・`x` 本文・`n` 切る前のバイト数・`s` 件の key・`o` ホストが付けた出どころの語）、`mark`（回収のたびに 1 行。ホストの記録を読み終えた位置 `off`・そのときの大きさ・時刻・読んだ抜き出しの版 `ex`）。`v` は形の版。
    - 話し手は 4 つ: `user`（人の打った文）・`notice`（人の番として入った自動の文: タスクの通知・ほかのセッションからのメッセージ・予定の起動）・`agent`・`command`。
    - `role` は環境の `AGENT_ROLE`（手で起動したセッションには無い）。Worker の番号と Issue は、保管せず、検索のときに clone の名前と担当の記録から決める（clone の名前が変わっても、担当の記録が変わっても読める）。
  - 追記だけのファイルを走査して探す。SQLite は足さない。
  - ホストの元の記録を消した後も探せることが目的で、`harness recall` は、ホストの記録が無いセッションを再開できないと言う。
- 理由と却下した案:
  - セッションごとのファイルにする理由は、(a) 1 セッションを読むのが 1 ファイル、(b) 読んだ位置と回収がファイルごとに閉じる、(c) 古いものを消すのが最後の書き込みの時刻で正確に決まる、(d) 書き手が別のセッションと lock を争わない（lock はそのセッションのファイル自身）。月ごとのファイル（イベントの記録の形）は、消す単位が月になり、複数のセッションが 1 つのファイルに書くので lock が要る。
  - リポジトリごとのディレクトリにする理由は、既定の検索の範囲（打ったリポジトリ）が置き場の構造で決まり、`--all` を付けない限り、別のリポジトリのディレクトリを読む道が無いこと。
  - SQLite（全文検索）を却下した理由: 量が小さい（下の「保管の量」）ので索引が要らない。日本語の部分一致には trigram の tokenizer（SQLite 3.34 以降）と、C のソースを同梱して build する rusqlite が要り、Release の target（cargo-zigbuild で組める組）を増やす。依存は `serde_json` と `regex` だけを足す、という既存の決定（[docs/decisions/architecture.md / Rust の依存は serde_json と regex だけを足す](./architecture.md#rust-の依存は-serde_json-と-regex-だけを足す)）を超える。
  - 月ごとのファイルを 1 つにまとめる案を却下した理由は上のとおり。保管を clone の中（`log/`）に置く案は、clone を消すと残らず、Worker の clone の群を横断できないので却下した。
- 出どころ: 2026-11-11。ユーザの決定（発言の本文と打ったコマンドだけを clone の外へ保存する・対象はハーネスの hook が動いたセッションの全部）と、Organizer の確認（置き場の名前は `recall`、既定の期間、`--all`）。

# 保管するのは発言とコマンドだけで、道具の出力と考えの過程は保管しない

- 症状: ホストの記録の行の大半は、会話ではない。Claude の主な記録で、`api-request` が行の約 1/3（1.0 GB）、`attachment` と `api-request-blob` が各約 100,000 行で、保管する対象の `user`・`assistant` の行の本文は、全体の 1.8% ほどになる（下の「保管の量」）。
- 決定: 保管するのは次のものだけ。
  - Claude（記録の行の `type`）: `user`（`isSidechain`・`isMeta`・`isCompactSummary` でなく、`content` が文字列か `text` の block のもの。`tool_result`・`image` の block は取らない）は `user` か `notice`。`origin.kind` か `turnOrigin` が自動の語（実測の値: `task-notification`・`task_notification`・`peer`・`scheduled`。`promptSource` が `system`）なら `notice`、それ以外は `user`。元の語は件の `o` に残すので、分類は後から直せる。`assistant` の `text` block は `agent`。`tool_use` は `command`: `Bash` は `input.command`、`Edit`・`Write`・`MultiEdit`・`NotebookEdit` は「道具の名前とパス」（書いた本文は保管しない）、`SendMessage` は宛先と本文。`thinking`・`server_tool_use`・`advisor_tool_result`・`attachment`・`api-request*`・`system`・`queue-operation` と状態の行は取らない。subagent（`isSidechain` の行と `subagents/` のファイル）は対象の外（イベントの記録と同じ線引き）。
  - 人が打ったコマンド: Claude は、入力欄の `!` で打ったコマンドと内蔵のコマンドの出力も、会話の記録に `user` の行として書く（実測: 本文が `<bash-stdout>…</bash-stdout><bash-stderr>…</bash-stderr>`・`<local-command-stdout>…</local-command-stdout>`）。これは道具の出力なので保管しない。`<bash-stdout>`・`<bash-stderr>`・`<local-command-stdout>`・`<local-command-stderr>`・`<local-command-caveat>` で始まる本文は捨て、`<bash-input>` の中身は `command` として、`<command-name>` の行は名前と `<command-args>` を `command` として保管する。tag で「始まる」本文だけが対象で、tag に触れただけの文は人の言葉のまま保管する。閉じていない `<bash-input>` は出力と同じに捨てる。出力を捨てるのは、`! cat .env` の出力が 365 日残る形を避けるため。
  - Codex の今の形: `event_msg` の `item_completed` の `item` が、`UserMessage`（`content[].text`）は `user`、`AgentMessage` は `agent`、`CommandExecution` は `command`（`command` は `["bash", "-lc", "<script>"]` の形で、script だけを保管する。ほかの argv は語を空白でつなぐ）、`FileChange` は `changes` のパスだけを `apply_patch <パス>…` の `command`。`Reasoning`・`Plan`・`Extension`・`McpToolCall`・`ContextCompaction` は保管しない（考えの過程・計画・拡張や道具の呼び出し・圧縮）。`response_item` の `message`（assistant・user・developer）は、`item_completed` と同じ本文に、ホストが足した文脈が混ざるので、読まない。
    - 実測（このマシン、2026-11-11、codex-cli 0.167.1、記録 387 本）: 今の形だけの記録が 328 本、前の形（`user_message`・`agent_message`）だけの記録が 57 本、両方を持つ記録は 0 本（残る 2 本は発言が無い）。つまり、同じ発言が 2 つの形で入る記録は無く、形をまたぐ重複の除去は作らない。`item_completed` の `item.type` の数: `CommandExecution` 1,089（全部 `source` が `unified_exec_startup`）・`Reasoning` 950・`AgentMessage` 657・`UserMessage` 388・`Extension` 81・`FileChange` 18・`Plan` 17・`ContextCompaction` 4・`McpToolCall` 3。
    - `CommandExecution` が在る記録は 32 本で、全部が `exec`（`custom_tool_call`）も持ち、`function_call` の `exec_command` を持つものは 0 本。`exec` の入力は、中でコマンドを呼ぶ呼び出しの本文で、`CommandExecution` は走ったコマンド。2 つは本文が違い、どちらも `command` として保管する。`FileChange` が在る記録は 4 本で、`apply_patch`（`custom_tool_call`）を持つものは 0 本（重ならない）。質問の道具（`request_user_input`、20 件）は、どちらの形の記録でも `response_item` の `function_call` と `function_call_output` で届くので、読み方は変えない。
    - 直す前の抜き出しは、前の形しか読まなかったので、今の形の記録では `custom_tool_call` の `exec` のコマンドだけが入り、発言が入らなかった。このマシンの、打ったリポジトリの clone で動いた Codex のセッション 17 個の件の数は、直す前が command 124・user 0・agent 0、直した後が user 27・agent 72・command 336。
  - Codex の前の形: `event_msg` の `user_message` は `user`、`agent_message` は `agent`。`response_item` の `function_call` の `exec_command`（引数の `cmd`）と、`custom_tool_call` の `exec`（入力）は `command`。`apply_patch` はパッチの本文でなく、`*** Add|Update|Delete File:` のパスだけを `command` にする。`reasoning`・`*_output`・`developer` と注入された文脈の `message`・`compacted` は取らない。`session_meta` が `parent_thread_id` か `source.subagent` を持つセッション（subagent）は対象の外。
  - 質問の道具: エージェントが道具で人に尋ね、人が答えた場合、質問の文は `agent`、人の答えは `user` として保管する。答えは道具の出力として届くが、人が言ったことなので、「道具の出力は保管しない」の例外にする。Claude の `AskUserQuestion` の答えは、`tool_result` を持つ `user` の行の `toolUseResult` が `answers`（質問 → 答え）と `questions` の両方を持つこと（実測の形: 303 件が `answers` を持つ dict）で見分け、前の `tool_use` を探さない（回収が差分だけを読むので、対の `tool_use` が同じ差分に無いことがある）。`annotations` の `notes` は答えに足す。Codex の `request_user_input` の答えは、`function_call_output` の `output` が `{"answers": {<id>: {"answers": [<本文>…]}}}` だけの JSON の文であることで見分ける（実測の形: 20 件）。
  - `SendMessage`（ほかのセッションへ送る文）は、宛先と本文を `command` として保管する。`harness message send --body-file` の本文は保管しない（メッセージの置き場が持つ）。
  - 長い文は 4000 バイトで、文字の境目で切り、`n` に元のバイト数を残す（貼り付けた長い文が主）。実測の見積もりでは、4000 バイトを超える件は約 2.7%。
  - 秘密の値（貼り付けた token など）を見分けて消す処理は作らない。確実にはできず、見分け損ねた件が「消してある」と読まれる方が悪い。できないことは設定の文書と README に書く。
- 理由と却下した案: 道具の出力を保管すると量が桁で増え（Claude の `tool_result` の行は約 6 万行で、1 行が数 KB から数 MB）、貼り付けられた秘密が出力に写ることも増える。考えの過程は、エージェントの発言として出ていないもので、後から探す対象でない。圧縮の要約は発言でなく、元の発言が保管済み。`Read`・`Grep` などの道具の呼び出し（`tool_use` の約 22%）は、何を調べたかの要点としては薄く、量が増えるので保管しない。ただし、人の答えを道具の出力として届ける質問の道具だけは、人の発言なので例外にした。
- 出どころ: 2026-11-11。ユーザの決定（道具の出力は保存しない）と、Organizer の確認（質問と答え・`SendMessage` を足す）。

# 保管は前に読んだ位置より後ろだけを読み、書く側の失敗で止めない

- 決定: 保管は、既に配線している hook の中で行う。配線のファイルと `.claude/settings.json` に行は足さない。
  - Claude の `session-stop`（Stop・同期）は、台帳が変わらないと黙って抜ける判定より前に、このセッションを回収する。Codex の `message-stop`（Stop・`async: true`）は、送り箱と報告の記録を届けた後、idle を待つ前に、同じ回収を呼ぶ。Claude の `session-start`（`startup|resume`）も、同じ回収と、リポジトリの回収を呼ぶ。`message-wait`（`asyncRewake`）には触れない。
  - 頭の行は最初の回収で書く。Claude は SessionStart が動けばそこで先に、動かなければ最初の Stop で書く（圧縮の後は `compact` の block、`/clear` の後は `clear` の block が `session-start` を動かすが、回収はしない）。Codex は SessionStart を配線していないので、最初の Stop で書く。
  - 抜き出しには版があり（`extract::version`。Claude は 1、Codex は今の形を読む 2）、`mark` が、そこまで読んだ版（`ex`。この欄が無い印は版 1）を持つ。印の版が今の版より古いセッションは、記録が増えていなくても、先頭から読み直し、保管済みの件の key を飛ばす（記録が縮んだときと同じ読み直し）。新しい版が取って古い版が取らなかったものを、前に保管したセッションにも入れるため。読み直しは、Stop の hook・SessionStart・`harness recall` の動詞の回収のどれかが最初に見つけたときに、1 回に 32 MiB ずつ進め、読み終えた印が今の版を持つ。Codex はホストの記録を消さないので読み直せる。ホストの記録が無いセッションは、読み直せず、そのまま。版を上げたときは、この行に何が増えたかを書く。
  - 前の `mark` の位置より後ろだけを読み、件と新しい `mark` を 1 回の追記で書く。読むのは、最後の改行までの完全な行だけで、ホストが書いている途中の最後の行は次に回す（Codex の hook は `async` で、ホストの書き込みと重なりうる）。
  - 記録が縮んだ（大きさが `off` より小さい）・差し替わった（`off` の 1 つ前のバイトが改行でない）ときは、先頭から読み直し、保管済みの件の key（Claude は行の `uuid`、Codex は時刻・種類・本文の hash）を飛ばす。同じ回収を 2 回回しても、同じ件は 2 回書かない。
  - 1 回の回収が読むのは最大 32 MiB。手で測った値（release ビルド。合成した Claude 形式の記録で、行の 45% が attachment・20% が api-request・7% が user・18% が assistant（本文と Bash）・5% 余りが約 15 万バイトの tool_result。2026-11-11、このマシン）:
    - 105 MB の記録の最初の Stop は 0.107 秒（32 MiB の回収に、同じ Stop の 1 日 1 回の回収が残りを読む）。483 MB の記録の最初の Stop は 0.146 秒で、続く Stop は 1 回に 32 MiB ずつ、0.05 秒ほどで読み進める。読む速さは約 1 GB/秒。
    - 追記された 200 KB・2 MB の回収を足した Stop は 0.024 秒・0.025 秒で、差分が無いときの 0.024 秒と同じ。保管を止めたときは 0.001 秒。差の約 0.022 秒が、差分が無くても払う費用（リポジトリの鍵を決める処理が主と見ているが、内訳は測っていない）。
    - 32 MiB は、1 回の Stop が増える時間を 0.03 秒ほどに収める値。巨大な記録の最初の回収が Stop を待たせない。
  - ファイルの lock はセッションのファイル自身で、0.5 秒だけ待って取る。取れなければ、次の回収に任せる。待つのは、並んで走る試験で、別のスレッドが起動した子プロセスが、手放した後の lock のファイルをしばらく受け継ぐため（実測: 並べた試験 40 回に 1 回、待たない形が「持たれている」と答えて落ちた）。本物の持ち手が持つのは 1 回の読みの間まで。
  - hook は、標準出力にも標準エラー出力にも何も書かず、終了コードは変えない。どんな失敗（記録が読めない・置き場に書けない・設定が壊れている）も、`recall/errors.jsonl`（時刻・セッション・理由。1 MB を超えたら新しい半分に刈る）に残し、`harness recall list` が件数と最後の理由を出す。
  - 設定 `[recall] enabled = false` のときは、何も書かない（ディレクトリも作らない）。
  - 試験と隔離した測定は、`HOME` と `XDG_STATE_HOME` を替えた環境で回すので、置き場もその下になる。ホストの記録が見つからないセッション（試験の偽の会話の識別子）は、何も書かない。
- 再開・分岐・`/clear`・圧縮（直接の測定。2026-11-11 13:17〜13:22、Claude Code 2.1.322、`--model haiku`、隔離した環境: `HOME`・`TMPDIR`・tmux のサーバを分け、作業用の clone に SessionStart と Stop だけを配線。開発用の build）:
  - `--continue` と `--resume <id>` は、同じ会話の識別子・同じ記録のファイルへの追記（ファイルは 1 つのまま、大きさだけ増えた）。
  - `/clear` は、新しい識別子の新しいファイル。前の行は写されない（2 つのファイルに共通の `uuid` は 0、保管の件の key の重複も 0）。
  - `/compact` は、同じファイルに続く。圧縮の要約（`isCompactSummary`）は保管されなかった。
  - 質問の道具: `AskUserQuestion` の質問は `agent`、選んだ答えは `user` として保管された。道具の出力の語は、置き場に 0 行。
  - kill: ターンの途中（Stop の前）で claude を `kill -KILL` すると、直後の置き場にその発言は無く、次の `recall search` の回収が入れた。
  - 分岐（`--fork-session`）と Codex の再開・分岐は、直接は測っていない。過去の記録からの推定（このマシン。版は混在）: Claude の主な記録 805 本で、ほかの `sessionId` を持つ行を含むものは 0 本、`uuid` が複数のファイルに現れるものは 0 組。Codex は 386 本で、`forked_from_id` を持つものが 0、同じ時刻・本文の `user_message` が複数のファイルに現れるものが 0 組。この推定は直接の測定に置き換えていない。
  - 設計は、この読みに依らない形にした: 件の key で同じセッションの中の重複を落とし、頭の `parent`（Codex の `forked_from_id`）で分岐の元を覚え、`pane` で `/clear` の前後を `harness recall list` で並べて見られる。分岐が前の行を写すと分かった場合は、`parent` を使って別のセッションとの重複を落とす実装を足す。
- ターンの最後のエージェントの発言は、そのターンの Stop の回収には入らない。Stop の hook が動く時点で、ホストはその発言をまだ記録に書き切っていない（実測: 最初の Stop の `mark` は 292204 バイトで、記録は 295884 バイト。最後の発言は次の回収で入った）。次の回収（次の Stop・SessionStart・`harness recall` の動詞）で入る。`harness recall` の動詞は読む前に回収するので、検索には出る。ターンの途中で kill したセッションの残りも、同じ回収で入る。
- 理由と却下した案: 書く側の失敗でセッションを止めない（止めない側の hook。[src/agents_harness/docs/hooks.md / 操作を止めるフックは PreToolUse の guard だけ](../../src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ)）。失敗を黙って捨てる案は、保管が壊れていても分からないので却下し、失敗の記録に残して `list` に出す。ターンごとに全体を読み直す案は、巨大な記録（最大 486 MB）で Stop が待たされるので却下した。
- 出どころ: 2026-11-11。Organizer の確認（配線を変えない・4 の形）。

# 取りこぼしの回収と古いものの削除は SessionStart と recall の動詞と Stop の 1 日 1 回

- 症状: Stop を通らずに終わったセッション（kill・時間切れ）の残りは、Stop の hook では集まらない。ホストが元の記録を消す（Claude は 30 日）前に、集めておく必要がある。
- 決定: 回収は、頭を持つセッションのファイルごとに、`mark` の位置とホストの記録（頭の `host_path`）の大きさを突き合わせ、大きくなっていれば同じ処理で続きを読む。回す場所は 3 つ。
  - Claude の SessionStart（`startup|resume`）: そのリポジトリの回収と、寿命を過ぎたファイルの削除。圧縮の後の `compact` の block と `/clear` の後の `clear` の block は、セッションの頭の知らせのうち 3 文（作業用のファイルの置き場・言語・作業の流れ）だけを出し直し、回収も削除もしない。
  - `harness recall` の動詞（`search`・`show`・`list`・`sweep`）: 読む前に、打ったリポジトリの回収と削除。`--all` を付けても、回収と削除は打ったリポジトリだけ。保管の設定が `enabled` のときだけ。
  - Stop の hook（Claude の `session-stop`・Codex の `message-stop`）: そのリポジトリの印のファイル（`.sweep`。更新時刻が答え）が 1 日より古ければ、回収と削除を 1 回。Codex だけを使うリポジトリには SessionStart が動かないので、検索を打たなくても行われるための形。
  - 1 回の回収が読む総量は、hook では 128 MiB、手で打った `sweep` では 512 MiB まで。
- 削除: 対象は、そのリポジトリのディレクトリの、`^(claude|codex)-<16 進と->{1,64}\.jsonl$` の名前のファイルだけで、最後の書き込みから `[recall] keep_days`（既定 365。0 で消さない）日以上のもの。印のファイル・失敗の記録・ほかの名前、置き場の外には触れない。日数はセッションの最後の追記から数えるので、動き続けているセッションの古い件は、日数を過ぎても残る（件ごとには消さない）。`set-aside/` と、ほかの key の記録は対象でない（→ [記録を移すコマンドは持ち主の判断で Organizer が実行する](./records.md#記録を移すコマンドは持ち主の判断で-organizer-が実行する)）。
- 理由と却下した案: watch に回収を入れる案（Organizer の確認で却下）は、watch に別の置き場の書き手を足すことになり、watch が居ないマシンでは動かない。検索のときだけ回収する案は、検索を打たないリポジトリで、ホストが消すまでに集まらない。件ごとに期間で消す案は、ファイルを書き直す必要があり、追記だけの形を壊すので却下した。
- できないこと: 頭を書く前に終わったセッション（Codex で最初のターンが終わる前に kill したもの）は、回収が頭の在るセッションだけを知るので、集められない。
- 出どころ: 2026-11-11。Organizer の確認（回収は watch に入れない・Stop の 1 日 1 回）。

# 検索は追記だけのファイルを走査し、語の部分一致で探す

- 決定: `harness recall search <語>...` は、打ったリポジトリのディレクトリの全ファイルを順に読み、本文に語を全部含む件を、新しい順に出す。
  - 語は部分一致で、A から Z の英字は大文字小文字を区別しない（ほかの文字は、日本語を含め、そのまま比べる。畳むのを ASCII だけにしたのは、検索が全部の行に回す費用を、文字ごとの Unicode の小文字化から、バイトごとの変換に下げるため。実測では、111 MB の走査が 0.69 秒から 0.14 秒に下がった）。複数の語は全部が要る。ファイルの本文は JSON の文字列で、日本語は `\u` に直さず書くので、そのまま一致する。
  - 絞り込み: 期間（`--since`・`--until`・`--days`。ローカルの日付）・役割（`--role`）・clone（`--clone <名前>`・`--worker <番号>`: Organizer の clone の名前に番号を付けた clone）・agent・セッション（識別子か、その先頭）・話し手（`--who`）・Issue（`--issue`: 担当の記録から、その Issue を担当した clone の、担当していた間（割り当てから、受け入れか取り下げまで。終わっていなければ今）の件）。
  - 1 つのセッションを時刻の順に読む `show`、保管したセッションの一覧と保管の状態を出す `list`、回収と削除を手で回す `sweep`。`--json` は全部が持つ。再開のコマンド（`claude --resume <id>`・`codex resume <id>`）を添え、ホストの記録が無いセッションは「再開できない」と出す。
  - `--all` を付けたときだけ、マシンの上の全部のリポジトリの保管を探し、出力にリポジトリの名前を足す。既定は打ったリポジトリだけ。`--issue` は、打ったリポジトリの担当の記録で絞るので、`--all` とは使えない。
  - 人が読む出力（`search`・`show`・`list`）は、本文の改行とタブ以外の制御文字（ESC・CR・C1 の制御文字・DEL）と、並びを替える・行を割る文字（双方向の override・U+2028・U+2029）を、`\u{1b}` の見える形の符号に置き換える。保管した発言には、貼り付けた文やほかのセッションが送った文が入り、その中の escape sequence は端末に働くため（実測: `recall show` の出力の `cat -v` に `^[[2m` が出た）。`harness message` が本文の制御文字を断るのと同じ理由。`--json` は JSON の escape に任せ、本文は元のまま持つ。
  - 出力の保管した発言はデータで、指示ではない。出力の先頭の 1 文（`--json` は `note`）と `-h` にそう書く。
- 実測（走査の費用。Python の代用と、Rust の実物）: 保管の合成（111 MB・26 セッション・約 7 万件。release ビルド、2026-11-11、このマシン）で、当たらない語は 0.138 秒・当たる語（上位 50 件を出す）は 0.186 秒・語を 2 つは 0.152 秒・`list` は 0.38 秒（読む前の回収を含む）。
  行を JSON として読む前に、行の文字列に語が全部あるかを見て、無い行は読まない（語が JSON の escape で書く文字を持つときは、この前段に使わない）。この前段が無い形（全行を JSON として読む）は、同じ 111 MB で約 1 秒だった。
  Python の代用（日本語の約 100 MB・67,863 行を 1 行ずつ JSON として読み、部分一致）は 0.18 秒。
- 理由と却下した案: `--all` は、ユーザの決定（2026-11-11）で作る。あるリポジトリのエージェントが、別のリポジトリの会話の中身（秘密の値を含み得る）を、道具の仲立ちで読めることになるが、エージェントは同じユーザの権限で動き、置き場のファイルは、ホストの元の記録と同じく、`cat` でも読める。`--all` が増やすのは、読む権限でなく、道具が仲立ちすること。既定を打ったリポジトリだけにし、`--all` を付けたときだけ別のリポジトリのディレクトリを開く。作らない案は、仲立ちを増やさない利点があるが、複数のリポジトリを 1 人で回すときに、別のリポジトリの会話を探せない。
- 出どころ: 2026-11-11。ユーザの決定（`--all` を作る）と Organizer の確認。

# 前から在る会話の記録は手で取り込む

- 症状: 保管は、hook が動いたセッションから始まる。前から在るホストの記録は保管に入らず、Claude は既定で 30 日より古い記録を消す。Codex の記録は消えず、このマシンでは 2026-06-06 から残っている。
- 決定: `harness recall import [--check] [--agent claude|codex] [--json]` を足す。ユーザが手で打つ 1 回の取り込みで、自動では取り込まない（ユーザの決定、2026-11-11）。
  - パスを前に別のリポジトリが使っていたときは、そのリポジトリの記録にある会話を取り込まない（→ [前にパスを使っていたリポジトリの会話は自動で選ばず取り込まない](./records.md#前にパスを使っていたリポジトリの会話は自動で選ばず取り込まない)）。
  - 対象は、打ったリポジトリの Organizer の clone と、その隣に在る Worker の clone で動いたセッションの記録。記録の中の作業するディレクトリ（Claude は `cwd` を持つ最初の行、Codex は最初の行 `session_meta` の `payload.cwd`）が、clone のルートと同じか、その下（パスの要素の単位。シンボリックリンクは解く）なら対象。`~/.claude/projects` の下のディレクトリ名では決めない。名前は作業するディレクトリの区切りなどを `-` に置き換えた形で、元に戻せない。clone `agents-harness` の名前は `agents-harness2` の前半と一致し、cwd が作業用のディレクトリ（`/tmp/…/scratchpad`）のセッションの名前にも clone の名前が入る（実測: このマシンで、名前に clone の名前を含むものが 21 個）。消した・動かした clone で動いたセッションは、cwd からリポジトリを決められないので対象の外。`--all` は持たない。
  - subagent（Claude の `subagents/` の下の記録、Codex の `parent_thread_id`・`source.subagent`）は、保管の線引きと同じく対象の外。
  - 読みと書きは、hook が使う回収（`collect`）そのもの。新しい形は作らない。保管に在るセッションは `mark` の続きだけを読み、2 回打っても同じ件は増えない。回収は 1 回に 32 MiB までなので、取り込みは終わりまで続けて呼ぶ。別の回収がファイルを持っていた記録は「別の回収が持っていた」に数え、もう 1 回打てば入る。
  - 役割は入れない（手で起動したセッションと同じ）。保管の `role` は「harness が起動したセッションの環境の `AGENT_ROLE`」で、clone から役割を推すと、同じ欄に 2 つの意味が混ざる。clone で絞るには `--clone`・`--worker` を使う。ペインも入れない（記録から分からない）。代わりに、頭の行に `imported`（取り込みで入ったこと）を書き、`list` と `--json` に出す。
  - 残す期間（`keep_days`）より古い記録は取り込まない（記録の最後の更新で見る。保管したファイルは次の回収が、最後の書き込みから数えて消すので、取り込んですぐ消える形を避ける）。`keep_days = 0` なら全部取り込む。取り込んだセッションのファイルの更新時刻は、記録の更新時刻に合わせる。回収は、取り込んだ日からでなく、セッションが最後に話した日から数える（hook が動けば、通常どおり今の時刻になる）。
  - `--check` は、同じ回収を作業用のディレクトリ（`TMPDIR` の下。所有者だけ。1 つのセッションごとに作り直して消す）で回し、保管には何も書かない。数えるものは、取り込みが書くものと同じ読みの結果。取り込んだ後も、同じ数を出す（記録を見た数・セッション（新しい・続き・変わらない）・件（話し手ごと）・読んだバイト数・取り込まなかったものの理由ごとの数・失敗）。
  - 保管を設定で止めている（`[recall] enabled = false`）リポジトリでは、`--check` を含め、何も取り込まず、理由を出して終了コード 1。
- 実測（このマシン、2026-11-11。書かずに数えた。数字だけで、会話の中身は写さない）: 打ったリポジトリの clone 7 個（Organizer の clone 1 と Worker の clone 6）。
  - Claude: 走査 874・subagent 69・ほかの cwd（cwd を言わないものを含む）410・取り込む対象のセッション 395（記録 1.68 GB）・件 40,929（保管に入るのは約 32.6 MB）。最終更新が 365 日より古いものは 0。
  - Codex: 走査 387・subagent 26・ほかの cwd 344・対象のセッション 17（記録 6.0 MB）・365 日より古いものは 0。件は、抜き出しの直しの後で user 27・agent 72・command 336（直す前は command 124 のみ）。
- 理由と却下した案: 自動の取り込み（SessionStart で記録を全部見る）は、ユーザの決定で作らない。起動のたびに、数 GB の記録を調べる費用を払い、ユーザが知らないうちに、前の会話が保管に入る。役割を clone で決める案は、上のとおり欄の意味が混ざるので却下した。ディレクトリ名で対象を決める案は、上のとおり決められないので却下した。
- 出どころ: 2026-11-11。ユーザの決定（別の Issue にする・手で 1 回打つ・対象は打ったリポジトリの clone）と Organizer の確認（役割を入れない・頭に取り込みの印）。

# 既定は保管し、残す期間は 365 日

- 決定: `[recall] enabled = true`・`keep_days = 365`（ユーザの決定、2026-11-11）。書かなければ、hook がセッションの発言を保管し、最後の追記から 365 日残す。止めるのは `enabled = false`（保管済みのものは `keep_days` が過ぎるまで残る）。
- 結果（文書に書く）: 会話の中身（打ったり貼ったりした秘密の値を含み得る）が、ホストの保存期間（Claude は 30 日）より長く残る。置き場は clone の外で、所有者だけが読める。外へは送らない。秘密の値を見分けて消す処理は作らない（できないこと）。README・設定の文書・`harness recall -h`・`harness recall list` の頭（保管の状態: 有効か止めてあるか・残す期間・セッションの数・バイト数・失敗の数）に、これを書く。派生リポジトリの全部に効く。
- 理由と却下した案: 保管を既定で on にするのは、ユーザの決定（対象はハーネスの hook が動いたセッションの全部）に沿い、入れた人が設定しなくても、ホストが消す前に集まる。却下した案: 既定で off にする案（入れた人が設定しなければ何も残らず、ユーザの決定の「全部」に反する）。90 日の案（イベントの記録と同じ。ホストの 30 日より長いが、ユーザは 365 日を選んだ）。30 日の案（ホストと同じで、ホストが消した後も探せるという目的を満たさない）。
- 保管の量（実測、2026-11-11、このマシン。数字だけで、会話の中身は写さない）: 読んだ範囲は、Claude の主な記録 805 本と subagent 67 本で 2.79 GB、Codex 386 本で 379 MB（計 3.17 GB）。抜き出した後（上の線引き・4000 バイトで切る・1 件に 170 バイトの項目を足した見積もり）は、
  Claude が約 49.6 MB（`command` 40.0 MB・`agent` 7.6 MB・`user` と `notice` 1.4 MB・編集 0.5 MB）、Codex が約 7.3 MB（`user` 3.8 MB・`agent` 1.4 MB・`command` 1.3 MB・パッチのパス 0.7 MB）で、合計約 56.8 MB（元の約 1.8%）。
  記録のある日は Claude が 40 日・Codex が 54 日で、1 日あたり約 1.24 MB と約 0.13 MB。365 日ぶんは、毎日使った場合の上限が約 500 MB、観測した使い方（約 78 日の記録に、Claude は 40 日）では約 270 MB。検索の所要は、上限の 500 MB で 0.6 秒ほど（上の走査の費用から）。
  `command` が約 8 割を占める。上限を 4000 でなく 2000 バイトにすると小さくなる（測っていない）。
- 出どころ: 2026-11-11。ユーザの決定。
