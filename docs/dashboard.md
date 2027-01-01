# dashboard（harness watch）

[English](./en/dashboard.md#dashboard-harness-watch)

このマシンで動いているエージェントのセッション、マシンの資源、クォータ、CLI のバージョン、サービスのステータス、ssh-agent を、1 つの画面に表示します。この画面をダッシュボードと呼び、`harness watch` コマンドで表示します。

ダッシュボードは表示するだけではありません。動いている間は、次のことを自分で行います。止め方は、それぞれのリンク先にあります。

- Organizer への通知と依頼の送信（→ [watch がする通知と依頼](#watch-がする通知と依頼)）。
- 古い `claude` と `codex` の更新と、古いバージョンで動いているセッションの再起動（→ [遅れたセッションの自動の再起動](#遅れたセッションの自動の再起動)）。
- 外部の API へのリクエスト（→ [外へ出る通信](#外へ出る通信)）。

次は画面の例です。名前、プラン、値は架空です。

`harness watch` が出力する文は、表示の言語（`AGENTS_HARNESS_LANG`・ロケールの変数・設定 `[language]`）に依らず英語です。画面、`h` の一覧、操作の問いと結果、イベントログと `watch.jsonl`、`--once`、ターミナルでないときの行、引数と設定の誤りがこれに当たります。`harness watch -h` の説明だけは表示の言語です。

```text
╭─ harness watch 2.54.1  10:00:00  up 1m ────────────────────────────────────────────────────────────────────────────╮
│ SSH      ssh-agent: 1 key(s) loaded                                                                                │
│ MACHINE  CPU 12% (1.9 of 16 cores)  load 2.1 1.8 1.5  memory 9G / 32G (28%)                                        │
│          disk free 300G / 500G (60%)                                                                               │
│                                                                                                                    │
│ Claude  Pro                                                                                                        │
│   5h        20%  ████▊···················  resets 13:00 (in 3h)         ▁▁▁▁▂▂▃▃▂▂▃▃ 5h                            │
│   7d        40%  █████████▋··············  resets 09:00 (in 2d23h)      ▂▂▂▃▃▃▃▃▄▄▄▄ 7d  1m ago                    │
│ Codex   Plus                                                                                                       │
│   5h        10%  ██▍·····················  resets 12:00 (in 2h)         ▁▁▁▁▁▁▂▂▂▂▂▂ 5h                            │
│   7d         5%  █▎······················  resets 09:00 (in 4d23h)      ▁▁▁▁▁▁▁▁▁▁▁▁ 7d  10s ago                   │
│                                                                                                                    │
│ SESSION  CLONE            AGENT   STATUS  MODEL       CONTEXT  IDLE   CPU    MEM   TASK           VER              │
│   myrepo-organizer-0a1b2c3d                                                                                        │
│          myrepo           claude  idle    opus-5-6         80k     3m     0%  250M  -              2.1.358         │
│            ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁██▁██  8h                                                                            │
│   myrepo2-worker-4e5f6a7b                                                                                          │
│          myrepo2          claude  busy    sonnet-5-6      120k     1m    35%  400M  #N working     2.1.358         │
│            ····················████  8h                                                                            │
│   myrepo3-worker-8c9d0e1f                                                                                          │
│          myrepo3          claude  idle    sonnet-5-6       60k    15m     0%  220M  #N reported    2.1.358         │
│            ················▁▁▁▁██▁▁  8h                                                                            │
│                                                                                                                    │
│    SERVICE  Claude  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│             OpenAI  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│                                                                                                                    │
│ TOOL     claude 2.1.358 · codex 0.180.0                                                                            │
├─ event log ────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ 09:59:00 ◎ harness watch started                                                                                   │
│ 09:59:30 ◆ session started: myrepo2-worker-4e5f6a7b [myrepo2]                                                      │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab select · up/down scroll · (h)elp · (q)uit
```

# 使い方

ハーネスを入れたリポジトリの中で実行します。

- `harness watch` — ダッシュボードを表示し、更新し続けます。
- `harness watch --once` — 画面を 1 回だけ出力して終了します。
- `harness watch --once --json` — 画面のデータを JSON で出力します。
- `harness sessions` — セッションの一覧だけを表示します。`--json` を付けると JSON で出力します。

`harness start` の tmux の配置をテンプレートのまま使っていれば、2 つ目の window で `harness watch` が動いています。

フラグの一覧は [docs/commands.md / watch](./commands.md#watch) と [docs/commands.md / sessions](./commands.md#sessions) にあります。

設定は `.config/agent-harness.toml` の `[watch]` に書きます。キーと既定値は、`harness init` が置く設定のテンプレートにコメントで書いてあります（→ [src/agents_harness/docs/configuration.md / [watch] の節](../src/agents_harness/docs/configuration.md#watch-の節)）。

# 見えるもの

画面は上から、ssh-agent、マシン、クォータ、セッション、[クラウドの Worker](#クラウドの-worker-の行)、サービスのステータス、CLI のバージョン、イベントログの順です。[clone グループ](#clone-グループ)を有効にすると、`REPO` の行が一番上に、開発サーバの行がマシンの下に加わります。設定ファイルが読めないときは、その理由の行がどの行よりも上に出ます。

画面はターミナルの大きさに合わせます。高さに収まらない部分は、下から省きます。出力をパイプに渡したときのように大きさを取得できないときは、高さ 30 行、幅 100 列として扱います。

## セッションの行

このマシンで動いている Claude と Codex のセッションを 1 つずつ表示します。表示するのは、ペイン、作業ディレクトリ、モデル、コンテキストのトークン、状態などです。プロセスの `HOME` があなたの `HOME` と違うセッションは表示しません。テスト用の偽のセッションや、隔離した測定がこれに当たります。`HOME` を読めないセッションと、`HOME` が無いセッションは表示します。

各セッションの下には、そのセッションの動きを時刻順に並べたアクティビティバーがあります。

- 右端が現在です。1 文字は 20 分で、`[watch] session_tick_minutes`（分）で変えられます。
- `█` は動いていた時間、`▁` は idle の時間、`·` は記録が無い時間です。
- `▓` は入力や承認を待っていることを示します。右端には、現在待っているときに出ます。過去の位置には、watch の[イベントの記録](#イベントの記録)が、その時間に 1 回でも待ちを観測していれば出ます。
- バーは会話の記録から作るので、`harness watch` を起動した直後と `--once` でも表示されます。

`CPU` と `MEM` の列は、エージェントと、その下で動く全プロセスの使用量の合計です。シェル、`cargo`、開発サーバなども含みます。

- CPU は 100% が 1 コアです。1 回目の読み取りでは `-` を表示します。
- メモリは、共有しているページを重複して数えるので、合計は上限の値です。
- CPU が 100% 以上、またはメモリが 2 GiB 以上のセッションは黄色で表示します。
- Codex の行は、ターミナルの下のプロセスだけを数えます。Codex のコマンドは `CODEX_HOME` ごとの daemon の下で動くためです。daemon を最初に起動したターミナルが動いている間は、同じ `CODEX_HOME` の他のターミナルの分も、そのターミナルの行に含まれます。そのターミナルが終了した後は、どの行にも含まれません。Codex の行の CPU が 0% でも、コマンドが動いていないとは限りません。

`TASK` の列は、Worker の担当（`harness tasks`）の Issue と段階を、`#<Issue> working` や `#<Issue> reported` のように表示します。担当を持つセッションが 1 つも無いときは、列を表示しません。`[watch] tasks = false` で、この列と、[クラウドの Worker の行](#クラウドの-worker-の行)の担当と、担当についての[通知](#watch-がする通知と依頼)がなくなります。clone を移す、空いたパスに別のリポジトリを clone するなどで、記録の持ち主がそのパスの clone でなくなったときは、担当を表示せず、担当の通知と決まった時刻の依頼も送りません（→ [docs/commands.md / records](./commands.md#records)）。

## クラウドの Worker の行

`harness workers add --cloud` で追加した Worker は、このマシンにプロセスが無いので、セッションの行には出ません。このマシンに記録がある Worker は、セッションの下の `CLOUD` の区画に 1 つずつ表示します。

```text
CLOUD    REPO    TASK         PR  FOR
cloud-1  myrepo  #N working   -   12m
cloud-2  myrepo  -            -     -
```

- 表示するのは、名前、リポジトリ（Organizer の clone のディレクトリ名）、担当の Issue と段階、記録にある PR の番号（`PR`）、その段階になってからの時間（`FOR`）です。終わっていない担当が無ければ `-` です。
- セッションが動いているか idle か、モデル、コンテキスト、CPU、メモリ、動きは、このマシンから分からないので表示しません。セッションの id とアドレスは、画面にも `--once --json` にも出しません。
- 行は選択できません。再起動、停止、セッションへの移動の操作は無く、セッションについての通知と、`harness stats` が読む記録の対象にもなりません。
- `harness watch` を起動したリポジトリに限らず、このマシンに記録がある全部のリポジトリの分を表示します。clone を移す、削除する、空いたパスに別のリポジトリを clone するなどで、記録の持ち主がそのパスの clone でなくなったときは、表示しません。
- 表示されない Worker（この区画が無かった版で追加して担当を一度も割り当てていないもの）は、`harness tasks assign` で担当を割り当てると表示します。`harness records adopt` がクラウドの Worker の記録を扱わなかった版で移した clone の記録を引き継いだときは、記録が前の場所に残っているので、`harness records list` で前の場所の名前を確認し、もう一度 `harness records adopt <名前>` で引き継ぐと表示します。
- `[watch] tasks = false` では、名前とリポジトリだけを表示します。この区画だけを消す設定はありません。
- 記録が 1 つも無ければ、区画は出ません。
- `--once` も同じものを表示します。`--once --json` では `cloudWorkers` にあります。記録が 1 つも無ければ、このキーはありません。担当は各要素の `task` にあり、担当が無ければ null で、`tasks = false` では `task` のキーがありません。

## マシン

`MACHINE` の行は、次の 4 つを表示します。

- CPU — 全コアに対する割合と、使っているコアの数。
- 負荷 — 1 分、5 分、15 分のロードアベレージ。
- メモリ — プログラムが使っている量。ページキャッシュは含めません。
- ディスク — 空き、全体、空きの割合。

CPU かメモリの使用率が 90% 以上のとき、またはディスクの空きが全体の 10% 未満のときは、行を黄色で表示します。ディスクの空きが少ないときは、[通知](#watch-がする通知と依頼)も送ります。

- ディスクは、watch を起動した clone のディレクトリがあるファイルシステムだけを読みます。`TMPDIR` や状態の保存先が別のファイルシステムにあっても、表示しません。読めないときは、ディスクの部分だけを省きます。
- WSL2 では仮想マシンと仮想ディスクの値なので、Windows の側のドライブが先に埋まることがあります。
- 値は `/proc` から読みます。`/proc` が無い OS（macOS）では、この行も `CPU` と `MEM` の列も表示しません。
- `[watch] resources = false` で無効にできます。
- `--once` は差を計算するために 0.5 秒の間隔で 2 回読むので、その分だけ時間がかかります。`--once --json` では `resources` に元の値があります。

## quota と CLI と status

次の項目を表示します。

- クォータ — Claude と Codex の使用量のウィンドウごとに、使用率とリセットの時刻。
- CLI のバージョン — インストール済みの `claude` と `codex` のバージョンと、GitHub の最新の Release。
- サービスのステータス — Claude と OpenAI のステータスページ。
- ssh-agent — キーを持っているかどうか。

クォータの各行の末尾には、直近の推移を 12 文字で表示します。

- `▁` から `█` までの 8 段階で 0〜100% を示し、右端が現在の値です。
- 期間はウィンドウの名前の末尾（`5h`、`7d`）の長さです。名前から読み取れないウィンドウは 24 時間です。
- 値が無い区間は `·` です。0% の `▁` とは別です。
- ターミナルの幅に収まらない行では、推移を省きます。
- 推移は[イベントの記録](#イベントの記録)から読みます。`[watch] trend = false` で、推移と、アクティビティバーの過去の待ちの表示がなくなります。
- `--once` も同じものを表示します。`--once --json` では `quotas[].windows[].trend` にあり、値が無い区間は null です。

## イベントの記録

watch は 2 種類の記録を残します。

- イベントログ — 画面の下のペインに表示する内容です。`[watch] log_dir`（既定 `log/`）の `watch.jsonl` に保存し、次に起動したときに、12 時間以内の最大 200 件を画面に戻します。
- 集計用のイベントの記録 — セッションの状態の変化（開始と終了を含む）、クォータのウィンドウの変化、記録している watch が動いていることを保存します。`harness stats` が表と HTML に集計します（→ [docs/commands.md / stats](./commands.md#stats)）。

集計用のイベントの記録は、次のように扱います。

- 保存先は clone の外の `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/events/<年>-<月>.jsonl` です。
- 同時に書く watch は、マシンに 1 つだけです。その watch が終了すると、別の watch が引き継ぎます。
- `HOME` が違うセッション（テスト用の偽のセッション、隔離した測定）は記録しません。
- 月の全体が `[watch] events_keep_days`（既定 90）日より古いファイルは削除し、削除した数と名前をイベントログに表示します。
- `[watch] events = false` で無効にできます。`--once` は書きません。

# watch がする通知と依頼

`harness watch` は、担当の状況、ディスクの空き、決まった時刻の依頼、GitHub の新しい書き込みを、リポジトリの Organizer のセッションにメッセージで送ります。担当の通知、決まった時刻の依頼、GitHub の書き込みの通知は、watch を起動したリポジトリに限らず、マシンの上のリポジトリごとに、それぞれの Organizer に送ります。どれもメッセージを送るだけで、コマンドの実行、担当の付け替え、再起動、ファイルの削除はしません。`harness watch --once` は送りません。

| 種類 | 送るとき | 回数 | 止める設定（`[watch]`） |
|---|---|---|---|
| 担当のセッションが無い | 担当中の Worker のセッションが、3 分続けて見つからない（クラウドのセッションの Worker は対象でない） | 担当の段階ごとに 1 回 | `tasks = false` |
| 担当の Worker が idle | 報告しないまま `task_idle_minutes`（既定 30）分 idle | 担当の段階ごとに 1 回 | `task_idle_minutes = 0` か `tasks = false` |
| ディスクの空きが少ない | 空きが全体の 10% 未満 | 1 時間に 1 通まで | `disk = false` |
| 決まった時刻の依頼 | `[[schedule.items]]` に書いた時刻 | 時刻ごとに 1 回 | `schedule = false` |
| GitHub の新しい書き込み | Issue と PR のコメント、PR の行へのコメント、review が増えたとき（約 1 分ごとに読む） | 書き込みごとに 1 回（1 回の読み取りの分は 1 通） | `github_comments = false` |

担当の Worker の idle の時間は、idle になった時と、担当の段階が始まった時の、遅い方から数えます。担当を伝えるメッセージが保留の間は、この通知を送りません。

ディスクの空きの通知は、次のように動きます。

- 送り先は、watch を起動した clone のリポジトリの Organizer です。同じディスクを使う別のリポジトリの Organizer には、そのリポジトリで watch を動かしていなければ届きません。
- 送るのは、空き、全体、割合、基準の値です。送り主は `harness` です。
- 1 回送った後は、空きが 10% 以上に戻るまで送りません。戻った後にまた下回り、前の通知から 1 時間たった時点でも下回っていれば、送ります。
- 送ったかどうかは watch のメモリにだけあります。watch を起動し直したときに空きが少なければ、また送ります。同じマシンで watch を 2 つ動かすと、2 通届きます。
- `[watch] resources = false` のときはディスクを読まないので、通知もありません。

GitHub の書き込みの通知は、次のように動きます。

- 対象は、このマシンに Organizer のセッションがあり、origin が GitHub のリポジトリです。読むには、ログイン済みの `gh` が要ります。
- Organizer の clone が固定したバージョンが v3.3.0 より前のリポジトリは読みません。その版の guard はエージェントが書いた文を記録しないためです。固定の無いリポジトリ（ハーネスのリポジトリ）は読みます。
- 通知に入るのは、種類、Issue か PR の番号、書き手とリポジトリの関係（`author_association`）、アドレスです。本文、title、書き手の名前は入りません。
- このマシンのエージェントが `gh` で書いた分は通知しません。guard が、通した `gh` のコマンドの本文の digest を clone の外に記録し、watch がそれと比べます。ブラウザで書いた分と、クラウドのセッションが書いた分は通知します。guard が読めない本文（コマンドの置換で作る文、script が送る文）は通知します。
- `harness cloud-check` の結果のコメントは通知しません。`harness cloud-check wait` が待ちます。
- 最初に読んだときにあるものは通知しません。watch を動かしていない間に増えた分は、次に起動したときに 1 通で通知します。
- 関係者でない人の書き込みだけの通知は、1 時間に 4 通までです。超えた分は、次の通知に入れます。1 通に並べるのは 20 件までで、残りは件数を書きます。
- `gh` が無い、ログインしていない、GitHub が拒む・届かないときは、理由をイベントログに 1 回表示し、間隔を空けて（最大 15 分）もう一度試します。画面は止まりません。

決まった時刻の依頼は、次のように動きます（→ [docs/commands.md / schedule](./commands.md#schedule)）。

- 送るのは依頼の文だけです。Organizer が busy のときは、メッセージは保留され、後で届きます。
- 依頼の文はリポジトリに commit されるので、マシンの持ち主がターミナルで `harness schedule approve` を実行して承認した定義だけを送ります。文や時刻を直した依頼は、承認し直すまで送りません。
- 承認を待つ依頼があること、送ったこと、送らなかったこと、送れなかったことは、イベントログに表示します。承認を待つ表示は、定義が変わるたびに 1 回です。
- watch が動いていない間に過ぎた依頼は、`[schedule] late_hours`（既定 12）時間以内なら、最新の 1 回だけを、遅れたことを添えて送ります。
- 次に送る時刻と、最後に送った時刻は、`harness schedule list` で確認できます。

# キーと操作

ターミナルでは、画面から操作を実行できます。

- Tab と Shift-Tab でカーソルを動かします。
- 画面に `(r)estart` のように表示される、括弧の中の文字を押すと、カーソルの位置でその操作を実行します。
- `:` を押すと、操作の名前を入力して実行できます。
- 上下のキーで、ログのペインをスクロールします。`Esc` で選択を解除します。
- `h` で一覧を表示し、`q` で終了します。操作の実行中は、1 回目の `q` では終了せず、もう一度押すと終了します。

| 対象 | 操作 |
|---|---|
| セッション | `restart`（同じペインで会話を続けて再起動する）、`stop` |
| サービス | `open`（ステータスページをブラウザで開く） |
| CLI | `update`（新しい Release をインストールする） |
| ssh-agent | `add`（`ssh-add` を実行する。agent にキーが無いときだけ表示する） |
| 開発サーバ | `start`、`stop`、`restart`（pull の後の再起動と同じ順で、ビルド、`pre_start`、停止、起動を行う） |
| ログのペイン | `focus`（画面全体に広げる。もう一度実行すると戻る） |

`harness watch` は、既定では起動時に ssh のキーを追加するかを尋ねません。`[watch] ssh_agent_ask = true` を書くと、ssh-agent にキーが無いときに、`ssh-add` を 1 回だけ実行します。起動時に agent に接続できず、後で接続できてキーが無いと分かったときも同じです。

- ターミナルでないときと `--once` では尋ねません。
- `ssh-add` がパスフレーズを尋ねている間の Ctrl-C は、キーの追加だけを中止します。watch は動き続けます。
- `add` の操作は、この設定に関係なく使えます。

# ブラウザから tmux のセッションを操作する

Claude のペインは、Remote Control で claude.ai/code やスマートフォンから操作できます。Codex のペイン、ダッシュボードの window、tmux の全体は、通常はそのマシンのターミナルから操作します。

`harness start --web` は、リポジトリの tmux のセッションに、window `web` を追加します。この window は ttyd（ブラウザからターミナルを開くツール）を実行します。ttyd はそのセッションにアタッチするので、ブラウザから tmux の全体を操作できます。

```bash
harness start --web          # セッションが無ければ作り、ttyd の window を追加してアタッチする
harness start --web --check  # 追加する window、ttyd のインストール方法、ポート、起動コマンドを表示するだけ
```

**認証はありません。** 同じマシンのほかのユーザも、URL を開けばセッションの全部のペインを操作できます。下の `tailscale serve` を設定すると、tailnet の中のデバイスからも同じ操作ができます。

- ttyd は、そのマシンの中（`127.0.0.1`）だけで待ち受けます。
- ポートは設定の `[launch] web_port`（既定 7681）です。複数のリポジトリで `--web` を使うときは、リポジトリごとに変えます。
- ポートを別のプロセスが使っていれば、理由を表示して終了します。そのプロセスは変更しません。
- セッションが既にあるときは、window `web` が無ければ追加します。
- window を閉じるか、セッションを終了すると、ttyd も終了します。
- ブラウザからの入力を受け付けます。別のオリジンからの WebSocket は拒否します。
- ブラウザからアタッチしたクライアントは window の大きさを変えないので、PC の表示は変わりません。
- ttyd が無ければ、ハーネスが指定するバージョンを mise でインストールします。mise の設定ファイルは変更しません。mise が無ければ、インストール方法を表示して終了します。

## 別のデバイスから開く

スマートフォンなどから開くには、そのマシンで `tailscale serve` を 1 回設定します。ハーネスは設定しません。ttyd は `127.0.0.1` だけで待ち受けるので、TLS を終端する TCP の転送として、tailnet（Tailscale のネットワーク）の中のデバイスに公開します。

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # 設定する（7681 は web_port の値）
tailscale serve status                                                      # 設定を表示する
tailscale serve reset                                                       # 設定を全部削除する
```

- 設定には root の権限が必要で、一般のユーザが `sudo` なしで実行すると拒否されます。`sudo tailscale set --operator=$USER` を 1 回実行すると、以後は `sudo` なしで設定できます。
- 上の `--tls-terminated-tcp` の形で、ttyd のオリジンの確認が通ることを測定しています（Tailscale 1.104.4、2026-11-03）。
- 設定したら、別のデバイスのブラウザで `https://<このマシンの tailnet の名前>:8443/` を開きます。名前は `tailscale status` で確認します。
- `tailscale funnel` は tailnet の外のインターネットへ公開するので、使いません。

# 遅れたセッションの自動の再起動

`harness watch` は、インストール済みの CLI（`claude`、`codex`）より古いバージョンで動いているセッションを再起動します。CLI を更新した後のセッションがこれに当たります。会話は続きます。この機能は既定で有効です。

CLI の更新も、既定で watch が行います。インストール済みの CLI が最新の Release より古いと、`claude update` や `codex update` を実行します。起動している watch ごとに、最新の Release と更新前のバージョンの組み合わせにつき 1 回です。`[watch] tools_auto_update = false` で止まります。

## 再起動する条件

次の条件を全部満たすセッションを再起動します。

- watch を起動したリポジトリ（その clone と、隣の Worker の clone）のセッションである。
- idle の状態が 5 分以上続いている。

busy と waiting のセッションは再起動しません。バックグラウンドの shell、monitor、subagent が動いているセッション（状態が `shell` か `busy`）も再起動しません。

次のセッションは再起動せず、理由をイベントログに表示します。同じセッションの同じ理由は、1 回だけ表示します。

- 再起動できる tmux のペインで動いていない。
- 入力欄を画面から読み取れない。
- 入力欄に入力中の文がある。
- 保留中のメッセージがある。
- 役割が無く、再起動すると失われる起動時のフラグがある。
- ペインの起動コマンドに、`claude` か `codex` を起動する行が含まれる（`zsh -ic "claude …; exec zsh"` の形）。

最後の形のペインを再起動すると、起動コマンドが役割の環境変数なしでもう一度実行されます。画面の `restart` の操作も、このペインは再起動せず、理由を表示します。ペインを対話シェルで起動し直して、そこで起動のコマンドを入力する形にすると、watch が次の確認で再起動します（→ [src/agents_harness/docs/sessions.md / 再起動できないペイン](../src/agents_harness/docs/sessions.md#再起動できないペイン)）。

## 再起動で変わるもの

再起動の方法は、画面の `restart` の操作と同じです。

- 会話の ID、ペイン、起動時のフラグは変わりません。
- 再起動の後は、インストール済みのバージョンで動きます。`VER` の列は、Claude も Codex も、動いているプロセスのバージョンです。
- 同じ会話を、同じインストール済みのバージョンで 2 回は再起動しません。
- 古いプロセスで予約した notify_when_idle の通知は届きません。

インストール済みのバージョンは、CLI のバージョンの表示と同じ方法で、最大 10 分ごとと、watch が更新した直後に読みます。

## 止め方

`.config/agent-harness.toml` の `[watch]` に `sessions_auto_restart = false` を書きます。`tools = false` のときも、バージョンを読まないので再起動しません。`harness watch --once` は再起動しません。すでに動いている `harness watch` の動作は、起動し直すまで変わりません。

担当が終わった Worker には、この機能とは別に、Organizer が `harness restart --worker <番号> --closed` を実行します。既定の設定（`worker_on_close = "auto"`）では、CLI が古ければペインを起動し直し、古くなければ `/clear` を送ります。Codex のペインは起動し直します（→ [src/agents_harness/docs/sessions.md / 担当が終わった Worker](../src/agents_harness/docs/sessions.md#担当が終わった-worker)）。

# clone グループ

watch を起動した clone について、origin との差、最後に pull した時刻、開発サーバの状態とアクセスログを表示し、設定すれば pull とサーバの再起動を行います。2 つの機能があり、それぞれ別に有効にします。

- origin の pull — 既定で無効です。`[watch] pull = true` で有効になります。
- 開発サーバの管理 — `[[watch.servers]]` を書くか、`--start` を渡すと有効になります。`pull` の値にも、エージェントがその clone で作業しているかにも関係しません。状態の表示、`start`・`stop`・`restart` の操作、アクセスログのペイン、起動時の起動は、同じように動きます。

書けるキーと既定値は、設定のテンプレートにコメントで書いてあります（→ [src/agents_harness/docs/configuration.md / [watch] の節](../src/agents_harness/docs/configuration.md#watch-の節)）。行の中の綴りの誤り（`restart_pathes` など）は、`harness doctor` の T02 が `watch.servers[2].restart_pathes` の形で報告します。

設定の項目に誤りがあると、その項目だけを無視して、理由をイベントログに表示します。ダッシュボードは動き続けます。これは `[watch] tool_repos` と `service_pages` の項目も同じです。

設定ファイルが読めないか TOML として壊れているときは、すべて既定値で動きます。そのことを、イベントログと、画面の一番上の行に表示します。行は watch を終了するまで残ります。設定ファイルは起動時に 1 回だけ読むので、ファイルを直したら `harness watch` を起動し直してください。`--once` は、この理由を実行の前に標準エラー出力へ出し、画面には表示しません。

## pull を on にする条件と設定場所

pull は origin を merge するので、clone のワーキングツリーを書き換えます。人もエージェントも編集しない、配信専用の clone で有効にしてください。編集中の clone に自動で merge すると、編集中のファイルが変わります。

次のときは pull しません。理由はイベントログに表示します。

- この clone で作業しているエージェントのセッションがある。このときも、サーバの管理は行います。
- セッションの一覧をまだ読み終えていない。読み終えるまで待ちます。
- checkout が、`pull_branch`（既定 `main`）以外の branch か detached HEAD にある。
- 届く変更が、未 commit の変更を上書きする。上書きされるパスを表示します。
- clone で git の操作が途中である（merge、cherry-pick、revert、`git am`、複数の commit の cherry-pick や revert、衝突が残るファイル）。届く commit があるときに操作の名前を 1 回表示し、操作を終えるか中止すると再開します。
- 届くパスが [`pull_blocked`](#blocked) に当たる。

Organizer だけがいる clone では、`pull_allow_roles = ["organizer"]` を書くと pull できます。Organizer は Worker の作業を実装しないので、編集中のファイルが変わる事故が起こりにくいためです。

- clone にいる全部のセッションの役割（`AGENT_ROLE`）が、書いた役割のどれかと一致するときだけ pull します。pull しないときの理由は、書いていない役割のセッションと、役割を読み取れないセッションを区別して表示します。
- 役割を読み取れないセッション（`AGENT_ROLE` が無い、手動で起動したセッションなど）があれば、何を書いても pull しません。
- `worker` を書くこともできますが、merge で Worker の編集中のファイルが変わることは、書いた人の責任です。
- 未 commit の変更と `pull_blocked` の条件は、この設定の後も適用されます。Organizer が読んでいるファイルは merge で変わることがあるので、Organizer が設定や文書を直すときは、pull の前に commit してください。

branch と remote は次のように決まります。

- watch は、checkout が `pull_branch` にある間だけ、pull と、下のビルドのし直しを行います。branch は動いている間も毎秒確認します。別の branch に移ると両方を止め、画面の `REPO` の行を消します。サーバとほかの表示は続きます。`pull_branch` に戻ると再開します。別の branch で起動した watch も、`pull_branch` に切り替わると同じように開始します。
- merge の直前にも、branch と HEAD を確認します。HEAD が動いていれば、その回は merge せず、すぐに確認し直します。この確認と `git merge` の開始の間に branch を切り替えた場合は、防げません。
- remote の branch を変えるには、`pull_remote` に `<remote>/<branch>` の形で書きます。書かなければ、origin の `pull_branch` と同じ名前の branch です。

## merge が失敗したとき

watch は、自分が始めた merge だけを元に戻し、git の出力の末尾を表示します。ほかの人が始めた途中の merge は変更しません。

| 状況 | watch がすること | ユーザがすること |
|---|---|---|
| index を書いた後の失敗（衝突、フックの拒否、commit の署名の失敗） | `git merge --abort` で戻す | 出力を見て原因を直す |
| index を書く前の失敗（別の git が `index.lock` を持っている） | `git merge --quit` で merge の途中の状態だけを消す | 出力を見て原因を直す |
| 失敗の後に、merge が書いたものでない変更が index にある | 何もせず、`MERGE_HEAD` が残ったことを表示する | `git status` を確認して、`git merge --quit` か `git merge --abort` を実行する |
| `MERGE_HEAD` が無いのに index が変わっている（fast-forward で branch を更新できなかった） | 何も戻さず、そのことを表示する | `git status` を確認する |

## pull の流れ

pull は次の順に進みます。fetch の間隔は 60 秒で、`--interval <秒>` で変えられます。

1. fetch する。
2. 届くパスから、することを決める。
3. merge する。
4. 依存が変わったときだけ install する。
5. 対象のサーバを再起動する。
6. [afterPull](#afterpull) を実行する。

- 依存が変わったかは、`pull_dependency_paths` に書いたパス（パス全体で比較する）が届いたかで決めます。書かなければ、`package.json` と lockfile です。依存が変わった pull は、全部のサーバを再起動します。
- パッケージマネージャーは lockfile から決めます。bun.lock、bun.lockb、pnpm-lock.yaml、yarn.lock、package-lock.json の順に探し、最初に見つかったものを使います。どれも無ければ npm です。`package.json` の `packageManager` は読みません。
- install が失敗したら、サーバを再起動しません。依存がそろわない clone で再起動するより、古いサーバを動かし続ける方がよいためです。

## pull の外で HEAD が進んだとき

手動の `git pull` や、その clone での commit で HEAD が進むと、届く変更が無いので、上の流れは何もしません。その代わりに、watch はサーバごとのビルド元の commit を `<log_dir>/servers/<id>.built` に保存します。fetch と同じ間隔で、その commit と今の HEAD の差にサーバの再起動の規則（`restart_paths`、`ignore_paths`）を適用します。当てはまるサーバは、ビルドし直して再起動し、どのサーバをどのパスのためにビルドし直すかをイベントログに表示します。commit の中身を比べるので、reset や revert で HEAD が動いた場合も同じように判定します。

再起動するのは、次の条件を全部満たすときです。

- `pull = true` で、`--no-restart` を付けていない。
- checkout が `pull_branch` にある。
- その clone で作業しているエージェントがいない。git の操作が途中かは確認しません。
- サーバが `up` である。停止しているサーバは起動しません。

次の点に注意してください。

- `pull_blocked` は適用しません。cron などが commit するパスが `ignore_paths` に無ければ、commit のたびにビルドし直します。ビルドに必要ないパスは `ignore_paths` に追加してください。
- install と afterPull は実行しません。
- ビルドが失敗したら、古いサーバを残し、HEAD が動くまで同じビルドは試しません。
- 管理外のプロセス（`OWNER` の列が「outside the watch」）が動かしているサーバも、ビルドし直して再起動します。このとき、リポジトリの起動の手順が、管理外のプロセスからポートを引き継ぐ必要があります。
- `<id>.built` は、watch がビルドして再起動したときに書きます。画面の `restart` の操作も同じです。規則に当てはまらない変更のときは、ビルド元を HEAD に進めます。ファイルが無いサーバは、HEAD をビルド元にします。
- watch が動いていない間に HEAD が進んだ場合も、次の watch の最初の確認で同じように処理します。ビルド元の commit がリポジトリに無ければ、ビルドし直します。
- `--once` と `--dry-run` は、ビルドし直すものを表示するだけで、何も書きません。

## blocked

`pull_blocked` に `<接頭辞>=<理由>` の文字列を並べます。この checkout が書くパス（データベースのファイル、手元で作る生成物）が origin から届くのは、別の場所がそれを書いたということなので、自動で上書きしないためです。

- 届くパスが 1 つでも接頭辞の下にあれば、pull の全体を止め、パスと理由をイベントログに表示します。merge、install、再起動はしません。
- `=` が無い項目と、理由が空の項目は無視し、そのことを 1 行で表示します。

## afterPull

merge で何かが届いた後に実行するコマンドです。crontab の書き直しやキャッシュの準備のように、サーバが扱わない処理に使います。`[[watch.after_pull]]` の行に `command` を書き、必要なら `label`（イベントログの名前）、`args`、`run_on` を書きます。

- `run_on` に届くパスを書くと、そのどれかとパス全体が一致するパスが届いた pull でだけ実行します。書かなければ、pull のたびに実行します。
- 設定に書いた順に実行します。merge はもう終わっていて取り消せないので、1 つが失敗しても残りを実行します。
- install やサーバの再起動が失敗しても実行します。

## dev サーバ

`[[watch.servers]]` の 1 行が 1 つのサーバです。`id` が必要で、`script` か、`start`・`stop`・`probe` の 3 つのどちらかを書きます。`id` はファイル名（`<log_dir>/<id>.txt` と `<log_dir>/servers/<id>.pid`）になるので、英数字と `.` `_` `-` だけを使い、先頭は `.` にできません。

`script` のサーバは、`<package manager> run <script>` で起動します。watch の子プロセスなので、watch が終了すると停止します。`q`、Ctrl-C、SIGINT、SIGTERM、ターミナルを閉じたときの SIGHUP のどれでも同じです。次の 3 つを追加できます。

- `build` — 再起動のとき、何かを停止する前に実行する script。失敗すると、動いているサーバを変更せず、失敗を表示します。
- `pre_start` — 起動のたびに（再起動の中でも）実行する script。停止する前に実行し、失敗すると古いサーバを残します。
- `detached` — `true` にすると、watch が終了してもサーバは動き続けます。出力はファイルに直接書き、pid を `<log_dir>/servers/<id>.pid` に保存します。次の watch は、pid が起動したプロセスのままであることを確認して引き継ぎます。再利用された pid の別のプロセスを停止しないためです。引き継ぐときは `pre_start` を実行しません。サーバの環境が前の watch のものであることを表示します。

watch の外で起動し直した `detached` のサーバは引き継ぎません。ただし、サーバがログに出力したポートを、このユーザのプロセスが待ち受けていて、その作業ディレクトリがリポジトリのルートなら、状態は `up`、`OWNER` の列は `pid <番号> (outside the watch)` と表示します。`stop` は管理外であることを表示するだけで、`restart` はリポジトリの起動の手順に任せます。ログにアドレスが無いときと、Linux 以外では `down` と表示します。

`start`・`stop`・`probe` のサーバは、systemd や pm2 のように、ハーネスが起動しないサーバに使います。それぞれ、引数の配列を書きます。`start` と `stop` は終了まで待ち、`probe` はサーバが動いていれば終了コード 0 を返すコマンドです。3 つとも必要で、`script` の行には書けません。すでに動いているかはリポジトリによって違うので、watch の起動時には自動で起動しません。

再起動は、ビルド、`pre_start`、停止、起動の順です。失敗する可能性のある処理は、古いサーバが動いている間に終えます。

### どの変更で再起動するか

次のどちらかを書きます。両方は書けません。

- `restart_paths` — パスの接頭辞の一覧。その下のパスが届いたとき（pull の外で HEAD が進んだときは、ビルドの後に変わったとき）だけ再起動します。ファイル名の全体も書けます。
- `ignore_paths` — パスの接頭辞の一覧。これ以外の変更で再起動します。テストだけのファイル（`*.test.ts`、`*.test.tsx`）と、ルートの `.md` は、書かなくても除きます。

どちらも書かなければ、`ignore_paths` が空のときと同じです。想定していないパスでも再起動するので、不要なビルドが起こることはあっても、再起動の漏れは起こりません。

### コマンドの環境

サーバと、watch が実行するコマンド（`build`、`pre_start`、install、afterPull）は、毎回、その clone で `mise env` が決める環境で実行します。`harness watch` を起動したシェルの `PATH` ではないので、clone の mise の設定を変えた後の再起動は、新しいバージョンで動きます。

- mise が `PATH` に無ければ、watch の環境で実行します。
- clone に mise の設定が無ければ、グローバルの設定を適用します。同じディレクトリで `mise activate` した対話シェルと同じ環境です。
- watch が受け継いだ環境とバージョンが違うツールは、`node 24.22.1 → 26.12.1` の形でイベントログに表示します。環境変数の値は表示しません。
- 設定にあるがインストールしていないバージョンは、mise の警告を表示し、そのツールだけは watch が受け継いだバージョンで実行します。`mise install` でインストールしてください。
- `mise env` が失敗するか 10 秒で終わらなければ、watch の環境で実行し、理由を表示します。
- 引き継いだ `detached` のサーバの環境は、起動した前の watch のものです。今の設定で起動し直すには `restart` を実行します。

### サーバを設定せずに起動する

`--start <script>` は npm script をサーバとして起動し、`--build <script>` はその再起動の前に実行する script を指定します（→ [docs/commands.md / watch](./commands.md#watch)）。

### アクセスログ

サーバごとのペインに、`<log_dir>/<id>.txt` の末尾を表示します。`GET /path 200 in 741ms` の形の行を表示し、1 行も無いときは、起動やエラーの行が見えるように、末尾をそのまま表示します。行数はターミナルの高さに合わせます。`--access <行>` で指定でき、0 で非表示にします。

## 例

```toml
[watch]
pull = true
pull_blocked = ["data/=written by this checkout"]  # 理由の文の例（この checkout が書くデータ）

[[watch.after_pull]]
label = "crontab"
command = "make"
args = ["crontab"]
run_on = ["crontab.txt"]

[[watch.servers]]
id = "web"
script = "start"
build = "build"
detached = true
restart_paths = ["src/", "package.json"]

[[watch.servers]]
id = "worker"
start = ["systemctl", "--user", "start", "worker"]
stop = ["systemctl", "--user", "stop", "worker"]
probe = ["systemctl", "--user", "is-active", "--quiet", "worker"]
```

## 確認するフラグ

pull の結果を確認したり、一部の処理を省いたりするには、次のフラグを使います（→ [docs/commands.md / watch](./commands.md#watch)）。

- `--dry-run` と `--once` — merge せず、何が起こるかを表示します。
- `--no-restart` — merge は行います。その後の install、サーバの再起動、afterPull と、ビルドのし直しは行いません。

# 外へ出る通信

マシンの外に送る通信と、その頻度の上限です。失敗しても画面は止まらず、影響はその項目だけです。

| 通信 | 送るとき | 止める設定（`[watch]`） |
|---|---|---|
| clone の `git fetch` | `pull = true` のときだけ、`--interval` の間隔（既定 60 秒） | `pull = false`（既定） |
| Claude の使用量（`api.anthropic.com`） | 1 分に 1 回まで | `quota = false` |
| Codex の使用量（手元の `codex app-server`） | 1 分に 1 回まで | `quota = false` |
| ステータスページ | 1 分に 1 回まで | `services = false` |
| GitHub の最新の Release（`api.github.com`） | 10 分に 1 回まで | `tools = false` |
| GitHub の Issue と PR のコメントと review（`gh api`、origin のホスト） | Organizer のあるリポジトリごとに 1 分に 1 回まで | `github_comments = false` |
| CLI の更新（`claude update`、`codex update`） | 起動している watch ごとに、Release と更新前のバージョンの組み合わせにつき 1 回 | `tools_auto_update = false` |
| クォータのウィンドウを開ける送信 | 下を参照 | 既定で無効 |

- `quota = false` でも、ウィンドウを開ける送信を有効にしていれば、判断に必要なのでクォータを読みます。
- `git fetch` は `pull_remote`（書かなければ origin の `pull_branch`）に実行し、remote-tracking の ref だけを更新します。ワーキングツリーは変更しません。認証の入力を求めない形（`GIT_TERMINAL_PROMPT=0`）で実行するので、認証の入力が必要な remote では失敗がイベントログに出ます。`--once` も 1 回実行します。merge、install、afterPull は手元のコマンドを実行するだけで、watch は接続を開きません。
- Claude の使用量は、watch かマシンのほかのプログラムが 30 分以内に書いたキャッシュがあれば、リクエストを送りません。キャッシュは一時ディレクトリの `<アプリ名>-cache` です。自分のディレクトリでなければ使わず、理由をイベントログに 1 回表示します。自分のディレクトリに group とほかのユーザの書き込みの権限があれば、外してから使います。
- Codex の使用量は、手元で `codex app-server` を起動して取得します。watch はネットワークに接続しません。
- GitHub の Release の取得結果と待ち時間は、ユーザごとに 1 つのキャッシュ（一時ディレクトリの `agents-harness-<uid>/releases`）に保存し、`harness doctor` の T15 と共有します。
- CLI の更新は手元のコマンドを実行するだけで、watch は接続を開きません。`--once` は更新しません。
- コメントと review の読み取りは `gh` が自分の認証で行います。一覧は条件付きの request（`If-None-Match`）なので、変わっていなければ GitHub の上限を使いません。変わった PR の review は、その都度読みます。`X-Poll-Interval` があれば、それより短い間隔で読みません。`--once` は読みません。

## クォータのウィンドウを開ける送信

閉じた 5 時間のウィンドウを見つけたとき、または指定した時刻ごとに、次の 2 つのコマンドのうち対象の CLI のもので、メッセージを 1 通送ります。ウィンドウを開けることだけが目的なので、一番安いモデルを指定しています。

- `claude -p --setting-sources user --model haiku hi`
- `codex exec --skip-git-repo-check -m gpt-6-luna hi`

送信の条件は次のとおりです。

- プランのメッセージを 1 通使うので、既定で無効です。
- 有効にするのは、`[watch]` の `quota_session` で始まるキー、または、それらを 1 つも書いていないときの `--quota-session` と `--quota-session-at` です。
- `--once` は送りません。
- 送信の指定が読めないとき（時刻の書き方の誤りなど）は、`harness watch` は理由を表示して起動しません。
- クォータを読めて、その中に 5 時間のウィンドウが無い CLI には、どの方法でも送りません。開けるウィンドウが無いためです。プランによっては、5 時間のウィンドウがありません。サービスの行の下は `session: off (no 5h window)` になり、理由をイベントログに 1 回表示します。
- クォータを読めないときは、ウィンドウが無いとは判断しません。自動の方式は何も送らず、時刻の指定は指定した時刻に送ります。
- 指定した時刻にウィンドウが開いていれば、送りません。`harness watch` を起動した時点で過ぎている時刻には、送りません。
- 自動の方式は、送信が失敗すると 10 分後にもう一度送ります。3 回続けて失敗した CLI には、ウィンドウが開いたと読み取るまで送りません。時刻の指定の方式は、失敗しても送り直しません。
- 送信は `[watch] quota_session_cwd` で実行します。書かなければ `${XDG_CACHE_HOME:-~/.cache}/agents-harness/quota-session/<リポジトリ名>` です。自分のディレクトリで、group とほかのユーザが書き込めないものでなければ（symbolic link は不可）、何も起動せず、理由をイベントログに表示します。
- `claude` には `--setting-sources user` を渡すので、そのディレクトリと親ディレクトリのプロジェクトの設定、フック、`CLAUDE.md` は読みません。

## トークンの扱い

- クォータのトークンは、CLI がマシンに保存した認証情報から読み、発行元の API にだけ送ります。Claude は `~/.claude/.credentials.json` で、`CLAUDE_CONFIG_DIR` を設定しているときは、そのディレクトリの中の同じ名前のファイルです。macOS でこのファイルが無いか空のときは、login keychain です。トークンは、ログ、イベント、ファイルに残しません。
- GitHub の Release を取得するときは、環境変数 `GITHUB_TOKEN`、無ければ `gh auth token` のトークンがあれば、ヘッダーに付けます。認証なしの API は 1 時間に 60 回までのためです。送り先は GitHub の API と、このマシンのアドレスだけです。`[watch] github_api` に別のホストを書いたときは送りません。
- 集計用のイベントの記録は、手元のファイルに書くだけで、外へ何も送りません。クォータの値は上で取得した値を使い、リクエストは増えません。
