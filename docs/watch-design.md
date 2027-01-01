# watch と sessions の設計

`harness watch`（dashboard）と `harness sessions` の構造と、その構造にする理由を書く。`harness sessions` は、このマシンで動いている
エージェントのセッションを一覧にする。ソースは `crates/agents-harness/src/watch/` にある。

画面に表示するもの、操作、設定の使い方は [docs/dashboard.md / dashboard（harness watch）](./dashboard.md#dashboardharness-watch) にある。
`[watch]` のキーと既定値の定義は `crates/agents-harness/src/config/defaults.rs` の `watch` にある
（→ [src/agents_harness/docs/configuration.md / キーと既定値](../src/agents_harness/docs/configuration.md#キーと既定値)）。

# 範囲と構成

`watch` は Rust で書き、ハーネスの実行ファイルに含める。ハーネスが実行ファイルだけで動くようにするためである
（→ [docs/distribution.md / 配布の方式](./distribution.md#配布の方式)、
[docs/decisions/architecture.md / dashboard は harness の実行ファイルの中で動かし、セッションの読み手は 1 つにする](./decisions/architecture.md#dashboard-は-harness-の実行ファイルの中で動かしセッションの読み手は-1-つにする)）。

## 読み取る部分と操作する部分

`watch` は、値を読み取る部分と、何かを変える部分を分ける。この分け方により、`--once` は読み取る部分だけを実行して、何も操作せずに同じ画面を出せる。

- 読み手は、画面のセクションの値を読み取る thread である。一覧は `crates/agents-harness/src/watch/cli/readers.rs` の `all` にある。
- 設定で無効にしたセクションの読み手は作らない。
- 読み手は、セクション全体の値を 1 本の channel で画面のループに送る。
- 読み手がするのは読み取りだけである。読み取りに必要なプログラムは起動する。`ps`、`ss -x`、`codex app-server`、`git fetch` などが当たる。
- 読み手は、メッセージの送信、CLI の更新、merge、install、サーバの起動と再起動をしない。
- 読み手が書くものは [書き込みと --once](#書き込みと---once) にある。
- 画面のループは 1 つの thread で、`--sample` 秒ごとに回る。読み手の値を受け取って画面を描き、操作する処理を呼ぶ
  （`crates/agents-harness/src/watch/cli/run/live.rs` と `crates/agents-harness/src/watch/cli/run/screen_loop.rs`）。
- キーボードは別の thread で読む。
- 画面で実行した操作の実行先は、`crates/agents-harness/src/watch/cli/dispatch.rs` の `handler_for` が選ぶ。
- `--once` は、同じ読み手を 1 回ずつ順に実行して結果を出力し、操作する処理を呼ばない
  （`crates/agents-harness/src/watch/cli/run/once.rs`）。

## 書き込みと --once

`--once` は、送信、更新、merge、install、サーバの起動と再起動をしない。キャッシュと状態ファイルも書かず、ワーキングツリーと HOME を
変えない。ただし、次の 2 つは `--once` でもする。

- `detached` のサーバの pid ファイルが起動したプロセスを指していなければ、削除する。
- `pull = true` の clone では `git fetch` を実行し、remote-tracking の ref が更新される。

`--once` でない実行では、読み手は次の 3 つも書くことがある。読み手は HOME に書かない。

- 自分のキャッシュのファイル。
- `[watch] log_dir` の `servers/<id>.built`。サーバのビルド元の commit を持つ。`--dry-run` でも書かない。
- `[watch] log_dir` のアクセスログの状態ファイル。どこまで読んだかを持つ。

操作する処理の GitHub の書き込みの通知は、`${XDG_STATE_HOME:-~/.local/state}/agents-harness/github-news/` に、origin ごとの読んだ位置を
書き、除くのに使った guard の記録を消す。`--once` はこの処理を呼ばない。

## 操作する処理の順

画面のループは、操作する処理を `on_own` で次の順に呼ぶ。

1. CLI の更新
2. quota のウィンドウを開ける送信
3. clone のグループの merge、install、サーバの再起動
4. 遅れたセッションの自動の再起動
5. 担当についての通知
6. 決まった時刻の依頼の送信
7. ディスクの空きの通知
8. GitHub の書き込みの通知
9. 集計用のイベントの記録

1 から 4 の処理と、画面で実行した操作は、同時に 1 つだけ実行する。ほかが実行中のときは、後の回で実行する。5 から 7 の処理も、これらが
実行中のときは後の回で実行し、6 は 5 の、7 は 5 と 6 の終了も待つ。8 は GitHub の応答を待つので、ほかの処理を待たず、ほかの処理も 8 を待たない（自分が実行中のときだけ後の回にする）。

## 変更する場所

ソースの 3 つの層は [crate 内の配置とテーブルテスト](#crate-内の配置とテーブルテスト) にある。

- 画面のセクションの値と判定 — 型と判定は `crates/agents-harness/src/watch/core/`、読み取りは `crates/agents-harness/src/watch/io/`、
  画面の行は `crates/agents-harness/src/watch/core/view/`。読み手は `all` に登録する。
- キー — 入力の解析は `crates/agents-harness/src/watch/core/keys.rs`、キーに対する画面の状態の変化は
  `crates/agents-harness/src/watch/core/interaction.rs`。
- 画面で実行する操作 — `handler_for`。
- フラグ — `crates/agents-harness/src/watch/cli/args.rs`。
- 設定のキー — `crates/agents-harness/src/config/defaults.rs` の `watch`。
- 自動で実行する操作 — `on_own`。

## 対象の 2 つのグループ

画面が扱う対象は 2 つのグループに分け、設定と既定値を別にする。

- マシンのグループは、このマシンのエージェントに関するものである。項目は [docs/dashboard.md / 見えるもの](./dashboard.md#見えるもの) にある。
- マシンのグループは `[watch]` が空でも動く。ただし、quota のウィンドウを開ける送信は、このグループに含むが既定で無効である。
- clone のグループは、`watch` を起動した clone のリポジトリに関するものである。origin の pull と dev サーバが当たる。
  `pull = true` か、実行するサーバが 1 つ以上あるときに動く（→ [clone グループ](#clone-グループ)）。

## 出力の形とフラグ

- 出力先がターミナルのときは画面を描き直し、ターミナルでないときは行を追加して出力する。
- `--json` は `--once` と一緒にだけ渡せる。`--once --json` は、1 回分の画面のデータを JSON で出力する。
- JSON のうち機械が読む値は、言語で変えない。
- セクションの有効と無効は、フラグでなく設定で決める。フラグは、その回の実行だけを変えるものにする。セクションの有効と無効は、
  実行ごとでなくマシンごとに決まるためである。
- 動作に影響しないフラグは足さない。ユーザは、`--help` にあるフラグは適用されると判断するためである。
- 読めない引数があるときは、終了コード 2 で終了する（テストは `crates/agents-harness/tests/watch.rs` のテーブルテスト）。
- 設定は 1 ファイルなので、設定ファイルを指定するフラグは持たない
  （→ [src/agents_harness/docs/configuration.md / 設定ファイル](../src/agents_harness/docs/configuration.md#設定ファイル)）。

## harness sessions

`harness sessions [--json]` は、動いているエージェントのセッションの一覧だけを出力する。Organizer が ListAgents を補うために読む。

- 読み取りだけをする。項目は `harness sessions --help` にある。
- アクティビティバーと、CPU と MEM の値は読まない。
- `--json` の出力は、一覧を `sessions` キーに持つ object である。この形なら、一覧と並ぶキーを後で足しても、読む側が壊れない。
- ハーネスが配布する `permissions.allow` には `Bash(harness sessions:*)` を含め、`watch` を許可する規則は含めない。`watch` は
  merge、`claude -p`、`claude update` を実行することがある、ユーザがキーボードで操作するツールだからである
  （`crates/agents-harness/src/delivery/required.rs`）。

## イベントログと通知

- イベントログは、`[watch] log_dir` の `watch.jsonl` に、1 行に 1 つの JSON object を追記する
  （`crates/agents-harness/src/watch/io/watch_log_file.rs`）。
- 次の起動で画面に戻す件数と期間は [docs/dashboard.md / イベントの記録](./dashboard.md#イベントの記録) にある。
- 起動時にこのファイルを読むときは、新しい 5,000 行に切り詰める。
- 書き込みに失敗しても、`watch` は続ける。
- 開くと切り詰めでファイルが書き換わるので、`--once` はこのファイルを開かない。
- Organizer への通知は、メッセージを送るだけである。送る条件は
  [docs/dashboard.md / watch がする通知と依頼](./dashboard.md#watch-がする通知と依頼) に、理由は次の記録にある。
  - [docs/decisions/tasks.md / watch は担当のセッションが無いときと、報告しないまま idle が続くときに Organizer へ 1 回だけ知らせる](./decisions/tasks.md#watch-は担当のセッションが無いときと報告しないまま-idle-が続くときに-organizer-へ-1-回だけ知らせる)
  - [docs/decisions/architecture.md / watch はディスクの空きが少ないことを Organizer へ 1 回だけ知らせる](./decisions/architecture.md#watch-はディスクの空きが少ないことを-organizer-へ-1-回だけ知らせる)
  - [docs/decisions/schedule.md / 決まった時刻の依頼は承認した定義だけを Organizer へ文として届ける](./decisions/schedule.md#決まった時刻の依頼は承認した定義だけを-organizer-へ文として届ける)
  - [docs/decisions/github-news.md / watch は GitHub の新しいコメントと review を Organizer へ知らせ、このマシンのエージェントが書いた分は guard の記録で除く](./decisions/github-news.md#watch-は-github-の新しいコメントと-review-を-organizer-へ知らせこのマシンのエージェントが書いた分は-guard-の記録で除く)
- 集計用のイベントの記録は `crates/agents-harness/src/watch/cli/event_recorder.rs` が書く
  （→ [docs/decisions/events.md / watch は構造を持つイベントの記録を clone の外に月ごとのファイルで書く](./decisions/events.md#watch-は構造を持つイベントの記録を-clone-の外に月ごとのファイルで書く)）。
- quota の推移と、アクティビティバーの過去の待ちは、この記録から読む
  （→ [docs/decisions/events.md / watch の画面は、記録の最近の部分から、quota の推移とセッションの過去の待ちを、既存の行と棒の拡張として描く](./decisions/events.md#watch-の画面は記録の最近の部分からquota-の推移とセッションの過去の待ちを既存の行と棒の拡張として描く)）。

# 設定

設定は `.config/agent-harness.toml` の `[watch]` に書く。ユーザごとの設定ファイルは足さない。設定は、派生リポジトリが持つ 1 ファイルにする
（→ [docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)、
[src/agents_harness/docs/configuration.md / [watch] の節](../src/agents_harness/docs/configuration.md#watch-の節)）。

- 値は文字列、数値、真偽値と、その配列と表だけで、条件式や関数は書けない。Rust の実行ファイルは、設定に書かれた式を評価できないためである。
  文字列と配列の表なら、`harness doctor` の T02 がキーの綴りの誤りを行ごとに報告できる。
- タイムゾーンは、環境変数 `TZ` とマシンの設定から OS が決めるものを使い、設定のキーは持たない。
- clone のグループの項目に誤りがあるときは、その項目だけを無効にする（`crates/agents-harness/src/watch/cli/tree/settings/`）。`tool_repos` と
  `service_pages` の項目も同じである（`crates/agents-harness/src/watch/cli/machine.rs`）。除いた項目ごとに、起動時に 1 回、理由を
  イベントログに表示する。clone のグループに実行することが無いときも表示する。
- 設定ファイルが読めないか壊れているときは、イベントログに加えて、画面の一番上の行に終了まで理由を表示する
  （`crates/agents-harness/src/watch/cli/settings_notice.rs`）。`--once` は、実行の前に標準エラー出力へ出すので、画面には表示しない。
- 送信の時刻のキーと、CLI ごとの指定のキーの値が読めないときは、起動せず終了コード 2 で終了する
  （`crates/agents-harness/src/watch/cli/quota.rs`）。時刻の書き方の誤りを、その時刻より前に分かるようにするためである。

# clone グループ

clone のグループは既定で off にする。on にしても、エージェントが作業している clone では pull しない。origin を checkout に merge すると、
エージェントが編集している clone のワーキングツリーが変わる。これは、他の clone のワーキングツリーを変えないという原則と、Organizer の
git の操作に衝突する。

## pull を行う条件

- pull と、それに続く install、サーバの再起動、afterPull は、`pull = true` を書いた clone でだけ実行する。
- pull しない条件は [docs/dashboard.md / pull を on にする条件と設定場所](./dashboard.md#pull-を-on-にする条件と設定場所) にある。
- エージェントのセッションの一覧は、画面と同じ読み手から受け取る。このため、一覧の表示と、pull しない判定が食い違わない。
- エージェントがいる clone で pull を許可する役割を、設定で選べるようにする理由は、
  [docs/decisions/architecture.md / clone の群の pull を許す役割は設定で選び、既定は断る](./decisions/architecture.md#clone-の群の-pull-を許す役割は設定で選び既定は断る) にある。

## 読み取りと操作の分担

- `git fetch`、HEAD と遅れの読み取り、実行する内容の決定、サーバの状態とアクセスログの読み取りは、読み手がする
  （`crates/agents-harness/src/watch/cli/tree/observer.rs`）。`--once` もこの読み手を実行する。
- merge、install、サーバの再起動、afterPull、起動時のサーバの起動、ビルドのし直しは、画面のループが呼ぶ `TreeApply` がする
  （`crates/agents-harness/src/watch/cli/tree/apply.rs`）。処理は別の thread で実行し、画面のループは終了を待たない。
- `--once` は、届く commit の数と、merge するときにすることを出力して終了し、merge しない。
- 分担の理由は
  [docs/decisions/architecture.md / clone の群は fetch までを読み手が観察し、merge・install・再起動は loop が呼ぶ動かす側が持つ](./decisions/architecture.md#clone-の群は-fetch-までを読み手が観察しmergeinstall再起動は-loop-が呼ぶ動かす側が持つ) にある。
- merge を元に戻すのは、`watch` が始めた merge だけである（`crates/agents-harness/src/watch/io/git_merge.rs`。→
  [docs/decisions/architecture.md / watch が戻すのは自分が始めた merge だけで、他の操作の途中の clone には pull しない](./decisions/architecture.md#watch-が戻すのは自分が始めた-merge-だけで他の操作の途中の-clone-には-pull-しない)）。

## dev サーバ

- サーバの書き方、起動の形、再起動の条件は [docs/dashboard.md / dev サーバ](./dashboard.md#dev-サーバ) にある。
- パッケージマネージャーは lockfile から決める（`crates/agents-harness/src/watch/core/package_manager.rs`。順は
  [docs/dashboard.md / pull の流れ](./dashboard.md#pull-の流れ)）。順で決めるのは、npm から bun に移って package-lock.json を残したリポジトリのように、
  lockfile が複数ある clone が普通にあるためである。
- サーバとコマンドは、clone の mise の設定が決める環境で起動する（`crates/agents-harness/src/mise_env.rs`。→
  [docs/decisions/architecture.md / watch が起動するサーバとコマンドは、いま clone の設定から mise が解決する環境で起動し、解決できなかったこととバージョンの差はイベントログに出す](./decisions/architecture.md#watch-が起動するサーバとコマンドはいま-clone-の設定から-mise-が解決する環境で起動し解決できなかったこととバージョンの差はイベントログに出す)）。
- `detached` のサーバの pid ファイルは、指すプロセスが起動したプロセスでなくなっていれば、状態を読むときに削除する
  （`crates/agents-harness/src/watch/io/detached_server.rs`。→ [書き込みと --once](#書き込みと---once)）。

# セッションの読み取り

セッションを読み取る module は `crates/agents-harness/src/watch/io/sessions/` の 1 つにする。`~/.claude/sessions/<pid>.json` と
`/proc` を別々の場所で読むと、セッションが動いているかの判定が食い違うためである。

## 使う側

- `harness sessions`、画面、`harness tmp-owners`、`harness restart`、メッセージの中継などが、この module を使う。
- `tmp-owners` は、記録ごとの生死を `read_session_records` と `live_flags` で読む。記録を読めたかの判定と、Codex のセッションは、
  `tmp-clean` と同じく `SessionsReader` の一覧で読む（→ [docs/decisions/tmp-clean.md / 記録を読めないときは終了と判定せず何も削除しない](./decisions/tmp-clean.md#記録を読めないときは終了と判定せず何も削除しない)）。
- `restart` は、pid 1 つの記録を `read_session_record` で読み、生死を `live_flags` で読み、Codex の thread を `terminal_thread` で読む。
- Codex の thread の id は、子プロセスにだけ渡る変数にしか無い。別のペインからはこの module で読むので、`restart --worker N --resume` は
  Codex のペインにも使える。
- `restart` と `watch` の依存は、`restart` が `watch/io` を使う向きだけにする。`restart` を使う画面の操作は `watch/cli` の
  `session_actions` に置く
  （→ [docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）。
- `restart` は、`ps` の一覧と、プロセスの作業ディレクトリ、引数、環境変数を `crates/agents-harness/src/watch/io/processes.rs` で読む。

## Claude のセッションが動いているかの判定

次の 3 つを全部満たす記録を、動いているセッションとする。

1. 記録の pid に signal を送れる。
2. 記録の `procStart` が `/proc/<pid>/stat` の起動時刻と一致する。どちらかが無いときは、この確認をしない。
3. `ps` が出すその pid のコマンドが claude である。`ps` 全体が失敗したときは、この確認をしない。

## Codex のセッション

- ターミナルの `codex` のプロセス 1 つを 1 行にする。
- codex-cli 0.162.1 では、会話の記録（rollout）を開いているのはターミナルでなく `codex app-server` の daemon である。
- ターミナルと daemon は unix socket の接続の相手で対応付ける。`ss` が無いときは、プロセスの親子の関係で対応付ける。
- thread は、daemon が開いている rollout のうち、1 行目の `cwd` がターミナルの作業ディレクトリと一致するものから選ぶ。
- 同じディレクトリにターミナルか thread が複数あるときの選択は推測である。推測で選んだ thread は、再起動に使わない。別の会話を
  続けるより、再起動しない方がよいためである。
- 対応付けの理由は
  [docs/decisions/architecture.md / Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](./decisions/architecture.md#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ) にある。

## /proc が無い OS

macOS のように `/proc` が無い OS では、Codex の行と、記録の無い claude の行を出さない。画面は残りの行で動く。`harness restart` は、
動いているエージェントのフラグを読めないので止まる。

## CPU と MEM の値

セッションとマシンの使用量の読み方と理由は
[docs/decisions/architecture.md / watch はマシンの資源とセッションごとの CPU・メモリの使用量を出す](./decisions/architecture.md#watch-はマシンの資源とセッションごとの-cpuメモリの使用量を出す) にある。

## クラウドのセッションの Worker

クラウドのセッションの Worker は、このマシンにプロセスが無いので、セッションの読み手は扱わない。読み手は
`crates/agents-harness/src/watch/io/cloud_workers.rs` で、理由は
[docs/decisions/tasks.md / watch はクラウドの Worker をセッションと別の区画に出し、記録のファイル名と担当の記録だけを読む](./decisions/tasks.md#watch-はクラウドの-worker-をセッションと別の区画に出し記録のファイル名と担当の記録だけを読む)にある。

- 値はセッションの一覧とは別に持つ。再起動、停止、通知、集計用の記録、キーの対象はセッションの一覧から決まるので、クラウドの Worker はどの対象にもならない。
- 名前は記録のファイル名から読み、中身は読まない。
- 担当は、そのリポジトリの担当の記録を、セッションの読み手とは別の追い読みで読む。
- 記録がどの clone のものかの答えは 60 秒使い回す。

# セッションの再起動と停止

画面の `restart` は、`harness restart` と同じ `restart` の module で再起動する。仕組みが 2 つあると、ペインの記録と停止の順が
2 通りになるためである（→ [docs/decisions/restart.md / restart は tmux に渡して自分を再起動し、フラグは動いている argv を使い回す](./decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す)）。

## 画面の操作と harness restart の違い

- 画面の操作には、`harness restart` の「実行したのが Organizer でなければ止める」という規則を適用しない。画面の操作はユーザが
  キーボードで実行するもので、ペインでのユーザの指示は、その操作についてのユーザの判断だからである。
- `session_actions` は `restart::main` を呼ばないので、`harness restart` の規則は変わらない。
- 起動の行は、対象のセッションに合わせて選ぶ。`AGENT_ROLE` を持つセッションは、動いている argv のフラグをそのまま使う。持たないセッションは
  `claude --resume <id>` か `codex resume <id>` で起動する。
- restart の記録には、画面から再起動したことを書き、`restart --status` がそれを表示する。

## 自動の再起動

- 条件は [docs/dashboard.md / 再起動する条件](./dashboard.md#再起動する条件) にある。
- 判定は `crates/agents-harness/src/watch/core/sessions/auto_restart/`、実行は `crates/agents-harness/src/watch/cli/auto_restart/` にある。
- 同じ `restart` の module を使い、restart の記録の `by_role` は `watch` になる。
- 画面の操作と違い、再起動で失われるものが無いかを先に確認する。ユーザが指示していない再起動で、入力中の文などを失わないようにするためである
  （→ [docs/decisions/restart.md / watch は idle で遅れたセッションを会話を続けて再起動する](./decisions/restart.md#watch-は-idle-で遅れたセッションを会話を続けて再起動する)）。
- 再起動の直前に、セッションの一覧を読み直す。

## 停止

画面の `stop` は SIGTERM を送り、20 秒待つ。終了しないセッションは動いたままにし、SIGKILL は送らない。そのターミナルではユーザが
作業していることがあり、停止に失敗してセッションが残る方が、作業が失われるよりよいためである。

# アクティビティバー

バーの見方は [docs/dashboard.md / セッションの行](./dashboard.md#セッションの行) にある。形の理由は
[docs/decisions/architecture.md / watch の活動の棒は会話の記録から組み、目盛りは busy・idle・無しの 3 つにして、待ちは右端だけが言う](./decisions/architecture.md#watch-の活動の棒は会話の記録から組み目盛りは-busyidle無しの-3-つにして待ちは右端だけが言う) にある。

- 値は、動いているセッションの会話の記録から作る。Claude は jsonl、Codex は rollout である。
- 記録は、初めて読むときに全体を読み、以後は追記された分だけを読む。
- 値は `AgentSessionRow` に含めず、画面のデータの別の表に、pid をキーにして持つ。
- バーの長さはターミナルの幅で決め、quota のバーと同じにする（`crates/agents-harness/src/watch/core/view/layout.rs`）。
- `--once --json` は、各セッションに元の値を `activity` として出力する。

# quota と CLI のバージョン

## Claude の quota のキャッシュ

値は、一時ディレクトリの `<アプリ名>-cache` に置く。アプリ名は、ルートの `package.json` の `name` で、無ければルートのディレクトリ名である
（`crates/agents-harness/src/watch/io/quota/files.rs`）。ファイル名は、同じ値を読むほかのプログラムとの取り決めなので変えない。

- claude-quota.json — ほかのプログラムが書く。`watch` は読むだけである。
- next-watch-claude-quota.json — `watch` が取得した値を書く。どのプログラムが書いた値も読む。
- 書くときは、別の名前で全部を書いてから rename する。これで、読む側は書きかけのファイルを読まない。
- 2 つのうち新しい値を使う。値が新しければ、usage の endpoint にリクエストを送らない。新しいとみなす時間は
  [docs/dashboard.md / 外へ出る通信](./dashboard.md#外へ出る通信) にある。
- ディレクトリを使う条件は
  [docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う) にある。

## 429 と 403 の後の待ち

- usage の endpoint が 429 を返したら、`Retry-After` の時間だけ待つ。読めないときは 10 分待つ。
- GitHub の Release の取得が 403 か 429 で失敗したら、`x-ratelimit-reset` の時刻まで待つ。読めないときは `retry-after` の時間、それも
  読めないときは 30 分待つ。
- GitHub への待ちの期限は、ユーザごとのキャッシュに保存し、ほかのプロセスと共有する
  （`crates/agents-harness/src/watch/io/releases_cache.rs`）。
- ステータスページには、この待ちを設けない。失敗しても、通常の間隔で取得し直す。

## ウィンドウを開ける送信

送信の条件とコマンドは
[docs/dashboard.md / クォータのウィンドウを開ける送信](./dashboard.md#クォータのウィンドウを開ける送信) にある。

- プランのメッセージを使う費用の操作なので、既定で無効にし、ユーザが設定かフラグで指定したときだけ実行する。
- `quota_session` で始まるキーが 1 つでもあれば、フラグは無視する。このマシンが何をするかは設定が決め、フラグでは上書きしない。
- CLI ごとのキーは、その CLI だけを指定する。`claude` を有効にしても、`codex` は有効にならない。
- 送信に成功したウィンドウは開いたものとして覚え、同じウィンドウにもう一度は送らない
  （`crates/agents-harness/src/watch/core/quota/session.rs`）。
- 一番安いモデルを指定し、モデルは設定のキーにしない。理由は
  [docs/decisions/architecture.md / quota のウィンドウを開ける送信は、一番安いモデルを明示して送り、モデルは設定のキーにしない](./decisions/architecture.md#quota-のウィンドウを開ける送信は一番安いモデルを明示して送りモデルは設定のキーにしない) にある。
- 既定の実行場所と `--setting-sources user` の理由は
  [docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う) にある。

## CLI の自動の更新

- 試した組み合わせを `watch` のメモリに覚え、同じ組み合わせでは繰り返さない。組み合わせは、最新の Release と更新前のバージョンである
  （`crates/agents-harness/src/watch/core/tools.rs`）。これで、更新が成功と報告してもバージョンが変わらないときに、更新を繰り返さない。
- 更新前のバージョンも覚えるので、最新より前のバージョンまで上がったときは、もう一度実行する。

# 子プロセスと依存

## 子プロセスの起動

出力を集め、タイムアウトを設ける実行は、crate 直下の `process` の runner を使い、`watch` のための別の runner は作らない
（→ [docs/decisions/architecture.md / 子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本](./decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本)）。
ほかに、`crates/agents-harness/src/process/background.rs` の 3 つの起動を使う。

- `stream` — 出力を 1 行ずつ受け取る。CLI の更新、install、サーバとサーバのコマンド、afterPull、quota のウィンドウを開ける送信で使う。
  画面のループは終了を待たない。
- `interactive` — 標準入力と標準出力をパイプにする。Codex の quota の `codex app-server` との JSON-RPC の往復にだけ使う。runner と、
  ほかの 2 つの起動では、子の標準入力を閉じるか、一時ファイルで渡す（→
  [docs/decisions/architecture.md / 子の標準入力にはパイプでなく一時ファイルを開いて渡す](./decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す)、
  [docs/decisions/architecture.md / watch の対話の形だけは子の標準入力にパイプを使う](./decisions/architecture.md#watch-の対話の形だけは子の標準入力にパイプを使う)）。
- `spawn_detached` — 子を `setsid` で別のセッションにし、出力をログのファイルに向ける。`watch` が終了しても子は動き続ける。
  `detached` のサーバで使う。

## 依存 crate

直接の依存を足すには決定の記録が要る
（→ [docs/decisions/architecture.md / Rust の依存は serde_json と regex だけを足す](./decisions/architecture.md#rust-の依存は-serde_json-と-regex-だけを足す)）。
`watch` のための依存と理由は
[docs/decisions/architecture.md / watch の依存は libc と HTTPS の crate を足す](./decisions/architecture.md#watch-の依存は-libc-と-https-の-crate-を足す) にある。

- `libc` — 標準ライブラリに無い OS の呼び出しに使う。生死を調べる `kill(pid, 0)`、signal の送信、termios の raw mode、ターミナルの大きさの
  読み取り、`setsid`、`localtime_r` が当たる。
- `ureq` と `rustls` — quota の usage、ステータスページ、GitHub の Release の HTTPS に使う。`curl` を起動せず、プロセスの中で通信する。
  token をプロセスの引数とファイルに出さないためである。
- 証明書は `webpki-roots` で実行ファイルに含め、マシンの証明書の保存先に依存しない。
- ターミナルの crate は足さず、ESC のシーケンスを自分で読み書きする。扱うキーは
  `crates/agents-harness/src/watch/core/keys.rs` の `Key` にあるものだけで、ほかのキーのバイトは捨てる。
  対応しないキーのバイトが、入力した文字にならないようにするためである。

## 並列の処理

tokio などの非同期の runtime は使わず、標準ライブラリの thread と mpsc を使う。`git fetch` は読み手の thread で実行し、画面の描画と操作を
止めない。

# ターミナルと signal

- raw mode は入力の側にだけ設定し、出力の加工は残す。`\n` で行の先頭に戻るようにするためである（`crates/agents-harness/src/watch/io/terminal.rs`）。
- raw mode の間の Ctrl-C は、SIGINT でなくキーとして受け取る。`ssh-add` にターミナルを渡している間は別である。
- SIGPIPE は無視し、閉じた pipe への書き込みがエラーになるようにする。子プロセスは無視を受け継がない。

## 停止の signal

SIGINT、SIGTERM、SIGHUP を受けたら、フラグを設定し、画面のループがそれを読む。`watch` は後始末をしてから終了する。後始末は、停止の記録、
ターミナルの設定の復元、`detached` でない `script` のサーバへの SIGTERM の送信である。サーバの終了は待たない。これらのサーバは自分の
プロセスグループにあり、ターミナルの SIGHUP を受けないので、SIGHUP を既定の扱いのままにするとサーバが残る
（→ [docs/decisions/architecture.md / watch は停止の signal をフラグで受け、後始末をしてから終わる](./decisions/architecture.md#watch-は停止の-signal-をフラグで受け後始末をしてから終わる)）。

## ssh-add を実行している間

`ssh-add` にターミナルを渡している間は cooked mode にするので、Ctrl-C の SIGINT は `watch` にも届く。この間は SIGINT の handler を、届いたことを
記録するだけのものに替える（`with_interrupt_left_to_child`）。

- 子が SIGINT で終了したときは、ユーザが質問を取り消したものとして、`watch` を続ける。
- 子がそれ以外で終了したときは、SIGINT を外から `watch` にだけ送られたものとして、子の終了の後に停止のフラグを設定する。
- SIGTERM と SIGHUP の扱いは変えない。
- 画面の `add` と起動時の質問は、同じ `ssh_add` を使う。
- 理由は
  [docs/decisions/architecture.md / watch が ssh の鍵を尋ねている間の Ctrl-C は、鍵の追加だけをやめ、watch は止めない](./decisions/architecture.md#watch-が-ssh-の鍵を尋ねている間の-ctrl-c-は鍵の追加だけをやめwatch-は止めない) にある。

## 起動時に ssh のキーを追加するかの質問

- 設定と、尋ねない場合は [docs/dashboard.md / キーと操作](./dashboard.md#キーと操作) にある。
- 起動の前でなく、画面のループが ssh-agent の値を受け取ったときに尋ねる。これで、起動時に agent に接続できず、後で接続できた場合も尋ねる。
- 1 回の `watch` で 1 度だけ尋ね、画面の `add` と同じ処理を使う
  （→ [docs/decisions/architecture.md / watch が ssh の鍵を足すかの質問は設定で選び、既定は尋ねず、尋ねるときは画面の loop から 1 度だけ尋ねる](./decisions/architecture.md#watch-が-ssh-の鍵を足すかの質問は設定で選び既定は尋ねず尋ねるときは画面の-loop-から-1-度だけ尋ねる)）。

# crate 内の配置とテーブルテスト

## 3 つの層

`crates/agents-harness/src/watch/` は 3 つの層に分ける。`cli` は `io` と `core` を使い、`io` は `core` を使い、逆向きには使わない。この向きは、
層を持つすべての module の決まりで、`crates/agents-harness/src/layering.rs` の単体テストが守る。

- `core` — データの型、ログの形式、キー、画面の行、各セクションの判定。ファイル、network、時計、プロセスに触れない。
- `io` — ターミナル、ディスク、network、thread、子プロセス。
- `cli` — 引数、読み手の一覧、画面のループ、操作の実行先の選択。

module の循環は、共有する部分をどの module にも依存しない module に移して解消する
（→ [docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）。

## 文面と注釈

- watch の出力は、表示の言語に依らず英語である（→ [docs/decisions/i18n.md / harness watch の画面とイベントログは表示の言語に依らず英語にする](./decisions/i18n.md#harness-watch-の画面とイベントログは表示の言語に依らず英語にする)）。
- 画面の文字列とイベントの文面は `msg!` に書く
  （→ [docs/decisions/i18n.md / 文面は msg! の印と英語の訳の表で持ち、自己検査が欠けと古さを止める](./decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める)）。
- コメントの決まりは [docs/development.md / コードのコメントは英語だけで書く](./development.md#コードのコメントは英語だけで書く) にある。

## テスト

- `core` の判定はテーブルテストで確認する
  （→ [src/agents_harness/docs/checks.md / テーブルテストは失敗する例と通る例を持つ](../src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ)）。
- 実物の形式のサンプルは、テストの中の定数にする。`/proc/<pid>/stat` の行、`ps -A -o` の行、`~/.claude/sessions/<pid>.json` の記録、
  Codex の rollout の行が当たる。
- サンプルは crate の単体テストと `crates/agents-harness/tests/watch/` にある。
- プロセスを起動するテストは、偽の script を使う。

# 外へ出る通信

マシンの外へ出る通信には、頻度の上限を設ける。通信の一覧、上限、止める設定は
[docs/dashboard.md / 外へ出る通信](./dashboard.md#外へ出る通信) にある。

## 上限を実装している場所

- `git fetch` — 間隔は `--interval` で指定する。次に実行する時刻は `crates/agents-harness/src/watch/cli/tree/observer.rs` が決め、
  `crates/agents-harness/src/watch/cli/tree/tick.rs` が実行する。
- usage の取得 — 値は `crates/agents-harness/src/watch/core/quota/cache.rs` にあり、
  `crates/agents-harness/src/watch/io/quota/cards.rs` が適用する。
- ステータスページ — `crates/agents-harness/src/watch/io/service_status.rs` の `TTL_MS`。
- GitHub の Release — `crates/agents-harness/src/watch/io/tool_versions/mod.rs` の `TTL_MS`。
- CLI の更新 — 繰り返さない条件は `crates/agents-harness/src/watch/core/tools.rs` にあり、
  `crates/agents-harness/src/watch/cli/auto_update.rs` が実行する。
- GitHub のコメントと review の読み取り — 間隔と失敗の後の間隔は `crates/agents-harness/src/github_news/io/poll.rs` にある。どのリポジトリを読むかは
  `crates/agents-harness/src/watch/cli/github_news.rs` が決める。
- ウィンドウを開ける送信 — 再試行の値は `crates/agents-harness/src/watch/core/quota/session.rs`、指定した時刻の判定は
  `crates/agents-harness/src/watch/core/quota/schedule.rs` にあり、`crates/agents-harness/src/watch/cli/quota_session/` が送る。
- `--once` が送らないものは [書き込みと --once](#書き込みと---once) にある。

## token

token の扱いは [docs/dashboard.md / トークンの扱い](./dashboard.md#トークンの扱い) にある。

- 実装は `crates/agents-harness/src/watch/core/tools.rs` の `token_allowed`、`crates/agents-harness/src/watch/io/http.rs`、
  `crates/agents-harness/src/watch/core/quota/credentials.rs` にある。
- `[watch] github_api` はリポジトリ自身の設定なので、GitHub の token の送り先を限る。別のホストに送ると、派生リポジトリが自分のサーバを
  書いて、`harness doctor` を実行したユーザの token を受け取れる
  （→ [src/agents_harness/docs/configuration.md / [watch] の節](../src/agents_harness/docs/configuration.md#watch-の節)）。
