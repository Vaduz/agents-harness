# dashboard（harness watch）

[English](./en/dashboard.md#dashboard-harness-watch)

次は `harness watch` の画面の例です。名前・プラン・値は架空です。セッションが多いと、一覧の分だけ画面が縦に長くなります。

```text
╭─ harness watch 2.54.1  10:00:00  稼働 1m ──────────────────────────────────────────────────────────────────────────╮
│ SSH      ssh-agent: 鍵が 1 本載っている                                                                            │
│ MACHINE  CPU 12%（16 コアのうち 1.9）  負荷 2.1 1.8 1.5  メモリ 9G / 32G（28%）                                    │
│          ディスク 空き 300G / 500G（60%）                                                                          │
│                                                                                                                    │
│ Claude  Pro                                                                                                        │
│   5h        20%  ████▊···················  13:00 に戻る（あと 3h）     ▁▁▁▁▂▂▃▃▂▂▃▃ 5h                             │
│   7d        40%  █████████▋··············  09:00 に戻る（あと 2d23h）  ▂▂▂▃▃▃▃▃▄▄▄▄ 7d  1m 前                      │
│ Codex   Plus                                                                                                       │
│   5h        10%  ██▍·····················  12:00 に戻る（あと 2h）     ▁▁▁▁▁▁▂▂▂▂▂▂ 5h                             │
│   7d         5%  █▎······················  09:00 に戻る（あと 4d23h）  ▁▁▁▁▁▁▁▁▁▁▁▁ 7d  10s 前                     │
│                                                                                                                    │
│ SESSION  CLONE            AGENT   STATUS  MODEL       CONTEXT  IDLE   CPU    MEM   TASK           VER              │
│   myrepo-organizer-0a1b2c3d                                                                                        │
│          myrepo           claude  idle    opus-5-6         80k     3m     0%  250M  -              2.1.358         │
│            ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁██▁██  8h                                                                            │
│   myrepo2-worker-4e5f6a7b                                                                                          │
│          myrepo2          claude  busy    sonnet-5-6      120k     1m    35%  400M  #N 作業中      2.1.358         │
│            ····················████  8h                                                                            │
│   myrepo3-worker-8c9d0e1f                                                                                          │
│          myrepo3          claude  idle    sonnet-5-6       60k    15m     0%  220M  #N 報告済み    2.1.358         │
│            ················▁▁▁▁██▁▁  8h                                                                            │
│                                                                                                                    │
│    SERVICE  Claude  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│             OpenAI  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│                                                                                                                    │
│ TOOL     claude 2.1.358 · codex 0.180.0                                                                            │
├─ イベントログ ─────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ 09:59:00 ◎ harness watch を始めた                                                                                  │
│ 09:59:30 ◆ セッション開始: myrepo2-worker-4e5f6a7b [myrepo2]                                                       │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab 選択 · 上下 scroll · (h)elp · (q)uit
```

このマシンで動いているエージェントのセッション（とマシンの資源）・quota・CLI のバージョン・サービスの status・ssh-agent を、1 枚の画面で見る道具です。
`harness watch` は、セッションの一覧を作る `harness sessions` と同じ読み手の上に画面を載せています。

## 使い方

`harness watch` と `harness sessions` は、ハーネスを入れたリポジトリの中で打ちます。画面で見るなら `harness watch`、ほかの道具から
読むなら `harness watch --once --json` と `harness sessions --json` です。tmux の配置（`harness start`）を雛形のまま使っていれば、3 つ目の
window で `harness watch` が動いています。

起動の形とフラグの一覧は、[docs/commands.md / watch](./commands.md#watch) と [docs/commands.md / sessions](./commands.md#sessions)
（`harness watch -h` と `harness sessions -h` の出力）にあります。節ごとの設定は `.config/agent-harness.toml` の
`[watch]` で、キーの意味は [src/agents_harness/docs/configuration.md / dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)と、
`harness init` が置く設定の雛形にあります。

## 見えるもの

- セッション — 生きている Claude と Codex のセッション。ペイン・作業ディレクトリ・モデル・文脈のトークン・状態。プロセスの `HOME` が打った人と違うもの（試験の偽物・隔離した測定。`HOME` を読めないものと、`HOME` が無いものは載せます）は載りません。各セッションの下に、
  活動の棒（1 目盛り 20 分。右端が「いま」で、目盛りごとに、その時間に動いていた・停止していた・記録が無い、を字で見分けられます。待っているときは、
  右端の 1 目盛りがそう出ます。過去の目盛りは、watch のイベントの記録（下の「構造を持つイベントの記録」）が、その間に 1 回でも待っていたと見ていれば、待ちとして出ます）。会話の記録から組むので、`harness watch` を起動した直後も `--once` も埋まります。1 目盛りの長さは
  `[watch] session_tick_minutes`（分）で変えられます。
  セッションの表の CPU と MEM の桁は、そのセッションのエージェントと、その下で動く全プロセス（ツールを動かすシェル・`cargo`・dev サーバなど）が使う CPU
  とメモリの合計です。CPU は 100% が 1 コア（`top` と同じ）で、2 回目の観察まで `-` です。1 コア以上（100% 以上）か 2 GiB 以上を使うセッションは黄で出ます。
  メモリは共有しているページを重複して数えるので、合計は上限です。
  Codex のセッションは、端末の木だけを数えます。Codex のコマンドは `CODEX_HOME` ごとの daemon の下で動き、daemon は最初に起動した端末の子孫なので、その端末が生きている間は、その端末の行に同じ `CODEX_HOME` の他の端末の分も入り、終わった後は、どの行にも入りません。Codex の行の CPU が 0% でも、コマンドが動いていないとは限りません。
  セッションの表の TASK の桁は、Worker の clone が持つ担当（`harness tasks`）で、`#<Issue> 作業中`・`#<Issue> 報告済み` のように Issue と段階を出します。担当を持つセッションが 1 つも無いときは、桁そのものが出ません。
  担当中の Worker のセッションが 3 分途切れず無いときと、報告しないまま `task_idle_minutes`（既定 30）分 idle でいるときは、watch がそのリポジトリの Organizer に、段階ごとに 1 回だけメッセージで知らせます。付け替えも再起動もしません。`[watch] tasks = false` で、桁も知らせも止まります。
- マシン — SSH の下の 1 行（`MACHINE`）に、CPU（全コアに対する割合と、コアで言った数）・負荷平均（1 分・5 分・15 分）・メモリ（プログラムが持つ量。page cache は数えません）・ディスクの空き（`ディスク 空き 639G / 1007G（63%）`のように、空きと全体と割合）。
  CPU かメモリが 90% 以上、またはディスクの空きが全体の 10% 未満で黄になります。ディスクは、watch を起動した clone のディレクトリが載っているファイルシステム 1 つだけで、`TMPDIR` や状態の置き場が別のファイルシステムにあっても、そちらは出しません。読めないときは、ディスクの部分だけが無くなります。
  ディスクの空きが全体の 10% 未満になると、行が黄になるだけでなく、watch が、動いているリポジトリ（watch を起動した clone のリポジトリ）の Organizer へ、送り主 `harness` のメッセージで 1 回だけ知らせます。事実（空き・全体・割合・線）だけを書き、何も消しません。知らせた後は、空きが線以上に戻るまで知らせず、戻ってまた下回ったときは、前の知らせから 1 時間がたった時点でまだ下回っていれば、その時点で知らせます（1 時間のうちは知らせません。知らせは 1 時間に 1 通までです）。知らせたかどうかは watch の記憶にだけあるので、watch を起動し直したときに空きがまだ低ければ、また知らせ、同じマシンで watch が 2 つ動いていれば 2 通届きます。同じディスクを使う別のリポジトリの Organizer は、そのリポジトリで watch を動かしていなければ、知らせを受けません。`[watch] disk = false` で知らせだけが止まります（`resources = false` ではディスクを読まないので、知らせもありません）。`--once` は知らせません。
  WSL2 では、これらは仮想マシンの値で、ディスクは仮想ディスクの値なので、Windows の側のドライブが先に埋まることがあります。読むのは `/proc` で、`/proc` の無い OS（macOS）では、セッションの桁も含めて何も出ません。
  `[watch] resources = false` で止まります。`--once` は差を出すため 0.5 秒空けて 2 回読むので、その分だけ長くかかります。`--json` の `resources` が元の値です。
- quota — Claude と Codex の使用量のウィンドウ。各ウィンドウの行の末尾に、直近の推移を 12 桁（`▁` から `█` の 8 段で 0〜100%）と、その期間（`5h`・`7d`）で出します。期間はウィンドウの名前の末尾が言う長さで、読めない名前は 24 時間です。最後の桁が今の値で、イベントの記録に値が無い区間（記録の始まりより前・書き手が居なかった間・戻った後で次の読みが無い間）は `·` で、0% の `▁` とは区別します。付けた行が端末の幅に収まらないときは、推移を出しません（行は増えません）。
  watch のイベントの記録（下の「構造を持つイベントの記録」）を読むだけで、`[watch] trend = false` で、推移も、セッションの棒の過去の待ちも、記録の読み込みも止まります。`--once` は同じものを出し、`--once --json` は `quotas[].windows[].trend`（値が無い区間は null）に持ちます。
- CLI のバージョン — 導入済みの `claude` と `codex` のバージョンと、GitHub の最新の Release。
- サービスの status — Claude と OpenAI の status ページ。
- ssh-agent — 鍵を持っているか。
- イベントログ — `[watch] log_dir` の下に残る記録。次の起動で、直近の分を画面に戻します。
- 構造を持つイベントの記録 — 画面に出す文とは別に、watch は、セッションの状態の変化（開始・終了を含む）・quota のウィンドウの動き・書き手が生きている印を、項目として書きます。
  置き場は clone の外の `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/events/<年>-<月>.jsonl`（月ごとのファイル）です。マシンの上で書くのは同時に 1 つの watch だけで、書いている watch が止まると、別の watch が引き継ぎます。
  プロセスの `HOME` が違うセッション（試験の偽物・隔離した測定）は書きません。月まるごとが `[watch] events_keep_days`（既定 90）日より古いファイルは watch が消し、消した数と名前を画面のイベントに出します。`[watch] events = false` で止まり、`--once` は書きません。
  この記録を集計して表と HTML のファイルに出すのが `harness stats` です（[docs/commands.md / stats](./commands.md#stats)）。
- 決まった時刻の依頼 — 設定の `[[schedule.items]]` に書いた依頼の文を、watch が、決まった時刻に、そのリポジトリの Organizer のセッションへメッセージで届けます（[docs/commands.md / schedule](./commands.md#schedule)）。
  届けるのは文だけで、コマンドもスクリプトも実行しません。依頼の文は commit されるので、マシンの持ち主が `harness schedule approve` を端末で打って承認した定義だけを届け、文や時刻を直した依頼は承認し直すまで届きません。
  承認を待つ依頼があることと、届けた・届けなかった・送れなかったことは、画面のイベントに 1 行で出ます（承認を待つ知らせは、定義が変わるたびに 1 回です）。欄は足していません。次の時刻と最後に届けた時刻は `harness schedule list` で見ます。
  Organizer が busy のときは、メッセージの保留に任せます。watch が止まっていた間の逃した回は、`[schedule] late_hours`（既定 12）時間以内なら最新の 1 回だけを、遅れたと添えて届けます。`[watch] schedule = false` で止まり、`--once` は届けません。
- clone の群 — origin との差（遅れている commit と、取り込むと何が起きるか）・最後に取り込んだ時刻・設定した dev サーバの状態と
  access の pane。dev サーバは設定か `--start` で書いたときだけ、origin の取り込みは `[watch] pull = true` のときだけ出ます。
  書き方は次の「clone の群」にあります。

## キーと操作

端末では、画面を読むだけでなく操作できます。Tab と Shift-Tab でカーソルを動かし、画面に `(r)estart` のように括って出る文字を
押すと、カーソルの先でその操作を実行します。`:` を押すと操作を最後まで打てます。`h` で一覧が出て、`q` で終わります。
操作が動いている間の `q` は、1 回だけ断ります。

- セッション — `restart`（ペインで再起動する）、`stop`。
- サービス — `open`（status ページをブラウザで開く）。
- CLI — `update`（その CLI の新しい Release を入れる）。
- ssh — `add`（`ssh-add` を実行する。agent が鍵を持っていないときだけ出ます）。
- dev サーバ — `start`・`stop`・`restart`。`restart` は取り込みの後の再起動と同じ順（build・pre_start・停止する・起動する）を踏みます。
- イベントログなどの pane — `focus`（枠いっぱいに広げ、もう一度で戻る）。

`harness watch` は、既定では起動時に ssh の鍵を足すかを尋ねません。`[watch]` の設定で尋ねる形を選ぶと、ssh-agent が鍵を持っていないとき、端末で 1 度だけ `ssh-add` を実行して尋ねます。
起動したときに agent に届かず、後から届いて鍵が無いと分かったときも尋ねます。端末でないときと `--once` は、設定にかかわらず尋ねません。上の `add` は、尋ねる形を選ばなくても使えます。
`ssh-add` が passphrase を尋ねている間の Ctrl-C は、鍵の追加だけをやめ、watch は続けます（上の `add` も同じです）。

## 遅れたセッションの自動の再起動

`harness watch` は、導入済みの CLI（`claude`・`codex`）より古いバージョンで動いているセッションを再起動します。会話は続きます。
CLI を新しくした後のセッションがこれに当たります。この機能は既定で有効です。

対象は、次の条件を全部満たすセッションです。

- その watch のリポジトリ（その clone と、隣の Worker の clone）のセッションである。
- idle の状態が 5 分以上続いている。

busy と waiting のセッションは対象にしません。背景の shell・monitor・subagent が動いているセッション（状態が `shell` か `busy`）も同じです。

次のセッションは再起動せず、理由をイベントログに出します。同じセッションの同じ理由は 1 度だけです。

- 再起動できる tmux のペインに居ない。
- 入力欄を画面から読めない。
- 入力欄に書きかけの文がある。
- 保留のメッセージがある。
- 役割が無く、再起動すると失う起動時のフラグがある。
- ペインの起動コマンドが、`claude` か `codex` を起動する行を含む（`zsh -ic "claude …; exec zsh"` の形）。

最後の形のペインは、再起動すると、起動コマンドが役割の環境変数なしで実行し直されます。dashboard の `restart` も、このペインは再起動せず、理由を出します。
ペインを対話シェルで起動し直して起動の行を打つ形にすると、次の見直しで再起動します
（→ [src/agents_harness/docs/multi-agent.md / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)）。

再起動の仕組みは、dashboard の `restart` と同じです。

- 会話の id・ペイン・起動時のフラグは変わりません。
- 再起動後は、導入済みと同じバージョンの実行ファイルで動きます。VER の欄には、Claude も Codex も、動いているプロセスのバージョンが出ます。
- 同じ会話を、同じ導入済みのバージョンで 2 度は再起動しません。
- 古いプロセスで予約した notify_when_idle の通知は届きません。

導入済みのバージョンは、CLI のバージョンの欄と同じ方法で読みます。読むのは `[watch] tools` が on のときだけで、最大 10 分おきと、watch が更新した直後です。
`tools` が false のときは、何も再起動しません。

止めるには、`.config/agent-harness.toml` の `[watch]` に `sessions_auto_restart = false` を書きます。`harness watch --once` は再起動しません。
すでに動いている `harness watch` は、起動し直すまで、起動した時のバージョンのふるまいのままです。

担当が終わった Worker には、この機能とは別に、Organizer が `harness restart --worker <番号> --closed` を打ちます。
既定の設定（`worker_on_close = "auto"`）では、CLI が遅れていればペインを建て直し、遅れていなければ `/clear` を送ります。Codex のペインは建て直します
（→ [src/agents_harness/docs/multi-agent.md / Organizer と Worker](../src/agents_harness/docs/multi-agent.md#organizer-と-worker)）。

## clone の群

リポジトリの clone を見る部分です。次の 2 つに分かれていて、スイッチも別です。

- origin の取り込み（pull） — 既定で off です。`.config/agent-harness.toml` の `[watch]` に `pull = true` を書くと on になります。
- dev サーバの面倒 — `[[watch.servers]]` を書くか、`--start` を渡すと動きます。`pull` の値にも、エージェントがその clone で作業して
  いるかにも依りません。サーバの状態を見ること・操作（`start`・`stop`・`restart`）・access の pane・起動時の起動は、どちらの
  場合も同じです。

キーと既定値は書き写しません。キーの正本は config の defaults（`section_defaults` の `watch`）で、配列の表の行が持てるキーは
`ROW_KEYS` です。設定ファイルを点検する doctor の項目 T02 は、行の中の綴り間違い（`restart_pathes` など）も
`watch.servers[2].restart_pathes` の形で報告します。写し方の決定は
[src/agents_harness/docs/configuration.md / dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)にあります。

### pull を on にする条件と置き場

pull は origin を merge するので、clone の作業ツリーを書き換えます。置き場は、配信用の別の checkout（人もエージェントも編集しない
clone）にします。エージェントが編集している clone に自動で merge すると、編集中のファイルが変わるためです。

- エージェントが作業している clone では、pull だけが断られます。このマシンのセッションの一覧に、作業ディレクトリがこの clone の中にある
  エージェントが居ると、pull を断って理由をイベントログに 1 度出します。セッションの一覧をまだ読み終えていないときも待ちます。
  サーバの面倒は、このときも見ます。
- 居るのが Organizer だけの clone では、`pull_allow_roles = ["organizer"]` と書くと pull を許せます。Organizer は Worker の作業を実装
  しないので、編集中のファイルが merge で変わる事故が起きにくいためです。clone に居るセッション全部の役割（`AGENT_ROLE`）が
  並びのどれかと一致するときだけ許し、書かない（既定の空）ときは、上のとおりエージェントが居れば断ります。
  - 役割が読めないセッションは、並びに何を書いても断ります。`AGENT_ROLE` を持たないセッション（手で開始した素のセッション）と、
    環境を読めないセッションです。Worker かもしれないセッションの編集中のファイルを、当て推量で変えないためです。断る理由は、
    並びに無い役割と、役割が読めないものを区別して出します。
  - `worker` を並びに書くことも妨げません。merge が Worker の編集中のファイルを変えるのは、書いた人の責任です。
  - 許した clone でも、下の未 commit の変更の拒否と `pull_blocked` は効きます。Organizer が `git show` や検収で読んでいる
    ファイルは merge で変わりうるので、Organizer が設定や文書を直すときは、commit してから pull が来るようにします。
- 見張る branch は `pull_branch` に書きます。checkout がこの branch に居る間だけ、pull と、下の build し直しが動きます。どの branch に居るかは、
  起動の時だけでなく、動いている間も毎秒確認します。別の branch や detached HEAD に移ると、pull と build し直しを止め、理由をイベントログに 1 度出して、
  dashboard の REPO の行を消します。サーバとほかの部分は続けます。見張る branch に戻ると（別の branch で起動した watch がこの branch に
  なったときも）、再開します。
  - merge の直前にも、branch と HEAD をもう一度確認します。確認した後に HEAD が動いていたら、その回は merge せず、すぐ確認し直します。
    直前の確認と `git merge` の開始の間に切り替えた場合は、防げません。
- リモートは `pull_remote` に `<remote>/<branch>` の形で書くと替えられます（書かなければ origin の同じ名前の branch です）。
- 未 commit の変更が、届くパスを上書きするときは、pull を断って、そのパスを出します。
- clone で git の操作が途中のとき（merge・cherry-pick・revert・`git am` の途中、cherry-pick や revert の連なりの途中、衝突の残るファイルがある）は、
  pull を断ります。届く commit があるときに、操作の名前を 1 度だけ出し、終えるか中止すれば再開します。
- merge が失敗したときは、watch が始めた merge だけを戻し、git の出力の末尾を出します。誰かが途中の merge には手を付けません。
  - merge が index を書いた後の失敗（衝突・hook の拒否・commit の署名の失敗）は、`git merge --abort` で戻します。
  - index を書く前の失敗（別の git が `index.lock` を持っている）は、`git merge --quit` で merge の途中の状態だけを消します。
  - 失敗の後に、merge が書くものでない変更が index にあるときは、何もせず、`MERGE_HEAD` が残ったことを出します。`git status` を確認して、
    手で `git merge --quit` か `git merge --abort` を打ちます。
  - `MERGE_HEAD` が無いのに index が変わっているとき（fast-forward で branch を更新できなかったとき）は、何も戻さず、そのことを出します。
    `git status` を確認します。
- 流れは、fetch → 届くパスから plan を作る → merge → 依存が動いたときだけ install → plan が名指したサーバを再起動する →
  afterPull です。fetch は一定の間隔で行います（間隔はフラグで決めます。上の「使い方」）。
- 手での `git pull` や、その clone での commit で HEAD が進んだときは、何も届かないので、上の plan は何も言いません。代わりに、
  サーバごとに「build の元の commit」を `<log_dir>/servers/<id>.built` に残し、fetch と同じ間隔で、その commit と今の HEAD の差
  （木の比べ。reset や revert でも同じに読めます）に、サーバの再起動の規則（`restart_paths`・`ignore_paths`）を当てます。
  当たったサーバは、checkout が見張る branch に居て、エージェントがその clone で作業していないときに（git の操作が途中かは確認しません）、build し直して再起動し、
  どのサーバをどのパスのために build し直すかをイベントログに出します。
  - 書くのは、watch が build して再起動したときだけです（dashboard で打った `restart` も同じです）。規則が関係ないと言う変更は、
    build を新しいのと同じに扱い、基準を HEAD に進めます。メモが無いサーバは、HEAD を基準にして、build し直しません。
  - `pull_blocked` は当てません。この clone 自身が commit したものは、届くはずのものでないためです。したがって、cron などが
    commit するパスが `ignore_paths` に入っていなければ、そのたびに build し直します。build に要らないパスは `ignore_paths` に足します。
  - install と afterPull は走らせません。上がっていないサーバは起動しません。build が失敗したら、古いサーバを残し、HEAD が動くまで
    同じ build は試しません。watch の管理外のプロセスが動かしているサーバ（OWNER に「watch の管理外」と出るもの）は、`up` なので、ほかと同じに
    build し直し、再起動します。再起動の起動は、リポジトリ自身の起動の手順が、管理外のプロセスから port を取る前提です。
  - watch が止まっている間に HEAD が動いたときも、次の watch が最初の観察で同じに扱います（detached のサーバのメモは watch より長生きします）。
    build の元の commit がリポジトリに無いときは、build し直します。
  - `pull = true` のときだけ動き、`--no-restart` では build し直しません。`--once` と `--dry-run` は、build し直すものを言うだけで、メモも書きません。
- 依存が動いたかは、`pull_dependency_paths` に書いたパス（全体で比べます）が届いたかで決めます。書かなければ、package.json と
  lockfile です。依存が動いた pull は、全部のサーバを再起動します。
- package manager は lockfile から決めます。探す順は bun.lock・bun.lockb・pnpm-lock.yaml・yarn.lock・package-lock.json で、
  最初に当たったものを使います。どれも無ければ npm です。corepack の `packageManager` は見ません。
- install が失敗したら、サーバは再起動しません。依存が入っていない clone でサーバを再起動するより、古いサーバを上げておく方が
  よいためです。

### blocked

`pull_blocked` に `<接頭辞>=<理由>` の文字列を並べます。この checkout が書き手であるパス（データベースの file・手元で作る
生成物）が origin から届くのは、別の場所がそれを書いたということで、黙って上書きしてよい変更ではありません。届くパスの
どれかが接頭辞の下にあれば、pull 全体を止め、そのパスと理由をイベントログに出します。merge も install も再起動もしません。
`=` が無い、または理由が空の項目は、除いて、その旨を 1 行で出します。

### afterPull

merge で何かが届いた後に走らせるコマンドです。サーバが扱わない、checkout の持ちもの（書き直す crontab・温める cache）のために
あります。`[[watch.after_pull]]` の行に `command` を書き、必要なら `label`（イベントログでの呼び名）・`args`・`run_on` を書きます。

- `run_on` に届くパスを書くと、その中のどれかと全体が一致するパスが届いた pull でだけ走ります。書かなければ毎回の pull で走ります。
- 設定に書いた順に走り、1 つが失敗しても残りを全部走らせます。merge はもう済んでいて取り消せないためです。
- install やサーバの再起動が失敗しても、afterPull は走らせます。

### dev サーバ

`[[watch.servers]]` の行 1 つが、サーバ 1 つです。`id` が要り、`script` か、`start`・`stop`・`probe` の 3 つのどちらかで書きます。
`id` は `<log_dir>/<id>.txt` と `<log_dir>/servers/<id>.pid` のファイル名になるので、英数字と `.` `_` `-` だけで、先頭は `.` にできません。

- npm script のサーバ — `script` に書いた名前を、`<package manager> run <script>` で起動します。ハーネスが子として起動するので、
  `harness watch` が終わると一緒に停止します（q・Ctrl-C のほか、SIGINT・SIGTERM、端末を閉じたときの SIGHUP で終わった場合も同じです）。次の 3 つを足せます。
  - `build` — 再起動で、何かを停止する前に走らせる script。失敗すれば、動いているサーバに触れず、その旨を出します。
  - `pre_start` — 起動の前に毎回走らせる script（再起動の中の起動も）。停止する前に走り、失敗すれば古いサーバを残します。
  - `detached` — true にすると、サーバが `harness watch` より長生きします。自分のセッションで起動し、出力はファイルに直接向け、
    pid を `<log_dir>/servers/<id>.pid` に残します。dashboard を閉じても落ちません。次の `harness watch` は、そのファイルの pid が
    起動したものと同じかを確認してから、そのプロセスを引き継ぎます（pid の再利用で他人のプロセスを停止しないためです）。引き継ぐ
    ときは、起動の準備（`pre_start`）はしません。
    watch の外で（リポジトリ自身の手順などで）起動し直したサーバは、引き継ぎません。pid ファイルが無くても、そのサーバが log に出した
    port を、このユーザのプロセスが listen していて、そのプロセスの作業ディレクトリがこのリポジトリのルートなら、行は `up` で、OWNER の欄が
    `pid <番号>（watch の管理外）` になります。表示だけで、`stop` は何も停止せず管理外だと言い、`restart` はリポジトリ自身の起動の手順に任せます。
    log に address が無いとき、Linux 以外のときは、`down` のままです。
- コマンドのサーバ — systemd や pm2 など、ハーネスが自分では起動しないサーバのために、`start`・`stop`・`probe` に argv の並びを
  書きます。`start` と `stop` は終わりまで走らせ、`probe` はサーバが上がっていれば 0 で終わる行です。3 つとも空でない並びで
  書きます。起動時に自動では起動しません。すでに動いているかは、リポジトリの事情だからです。`script` の行には書けません。
- 再起動の順は、build・pre_start・停止する・起動する、です。失敗する可能性のある build と pre_start は、古いサーバが配信を続けている間に終えます。
- 環境 — サーバと、watch が起動するコマンド（build・pre_start・install・afterPull）は、起動のたびに、その clone で `mise env` が解決する環境
  で起動します。`harness watch` を起動したシェルの PATH ではなく、いまの clone の mise の設定（`.config/mise.toml` など）が決めるバージョンで動くので、設定を変えた後の
  再起動は、新しいバージョンで動きます。
  - mise が PATH に無いマシンでは、watch の環境のままで、何も出しません。
  - clone に mise の設定が無いときは、グローバルの設定を重ねます。対話のシェルで `mise activate` した同じ場所と同じ環境です。
  - 起動するとき、watch が受け継いだ環境とバージョンが違う道具があれば、`node 24.22.1 → 26.12.1` の形でイベントログに 1 行出します。環境変数の値は出しません。
  - 設定で宣言したが入っていないバージョンは、mise の警告をイベントログに出し、その道具だけは watch が受け継いだバージョンのまま起動します（`mise install` で入れます）。
  - `mise env` が 10 秒で終わらないか失敗したときは、watch の環境のまま起動し、理由をイベントログに出します。サーバは止めません。
  - 引き継いだ detached のサーバの環境は、起動した前の watch のものです。引き継いだときにそう出します。いまの設定で起動し直すには、`restart` を使います。
- 何が届いたら再起動するかは、次のどちらか 1 つで書きます。両方は書けません。
  - `restart_paths` — 接頭辞の一覧。その下のパスが届いたとき（pull の外で HEAD が進んだときは、build の後に変わったとき）だけ再起動します。ファイル名全体でも通ります。
  - `ignore_paths` — 接頭辞の一覧。それ以外の全部で再起動します。テストだけのファイル（`*.test.ts`・`*.test.tsx`）と、ルートの
    `.md` は、書かなくても除きます。
  - どちらも書かなければ、`ignore_paths` が空のときと同じです。見慣れないパスが再起動する側に倒れるので、余計な build は
    起きても、見逃しは起きません。
- `--start <script>` と `--build <script>` — 設定を書かずに、npm script をサーバとして走らせる形があります（フラグの意味は
  [docs/commands.md / watch](./commands.md#watch)）。
- access の pane — サーバごとに、`<log_dir>/<id>.txt` の末尾を追って出します。`GET /path 200 in 741ms` の形の行を拾い、
  1 行も無いときは、起動と error の行が見えるよう、生の末尾を出します。行数はフラグで決めます（同じコメント）。
- 設定の項目に誤りがあると、その項目だけを除いて、理由をイベントログに出します。dashboard は停止しません。

### 例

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

### 確認するフラグ

pull で何が起きるかを merge もサーバの再起動もせずに確認するには、`--dry-run`・`--no-restart`・`--once` を使います。
それぞれのふるまいは、[docs/commands.md / watch](./commands.md#watch) にあります。

## ブラウザから tmux のセッションを操作する

Claude のペインは Remote Control で claude.ai/code やスマートフォンから操作できますが、Codex のペイン・dashboard（`watch` の window）・tmux 全体は、そのマシンのターミナルから操作します。
`harness start --web` は、そのリポジトリの tmux のセッションに、ttyd（ブラウザからターミナルを開くツール）を動かす window `web` を足します。ttyd はそのセッションに attach するので、ブラウザから tmux 全体を操作できます。

```bash
harness start --web          # セッションが無ければ作り、ttyd の window を足して attach する
harness start --web --check  # 足す window・ttyd のインストール方法・port・起動の行を表示するだけ
```

- セッションが既にあるときは、window `web` が無ければ足します。window を閉じるか、セッションを終了すると、ttyd も終了します。
- ttyd は、そのマシンの中（`127.0.0.1`）だけで待ち受けます。port は設定の `[launch]` の `web_port`（既定 7681）です。
- 複数のリポジトリで `--web` を使うときは、リポジトリごとに `web_port` を変えます。
- port を別のプロセスが使っていれば、理由を表示して終了し、そのプロセスは変更しません。
- **認証はありません。** 同じマシンのほかのユーザも、開けばセッションの全部のペインを操作できます。下の `tailscale serve` を設定すると、tailnet の中のデバイスでも同じ操作ができます。
- ブラウザからの入力を受け付け、別の origin からの WebSocket は拒否します。
- ブラウザから attach したクライアントは window の大きさを変えないので、スマートフォンから操作しても、PC の表示は変わりません。
- ttyd が無ければ、ハーネスが指定するバージョンを mise でインストールします。mise の設定ファイルは書きません。mise が無ければ、インストール方法を表示して終了します。

別のデバイス（スマートフォンなど）から開くには、そのマシンで `tailscale serve` を一度設定します。ハーネスは設定しません。ttyd は `127.0.0.1` だけで待ち受けるので、tailnet（Tailscale のネットワーク）の中のデバイスに、TLS を終端する TCP の転送として公開します。

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # 設定する（7681 は web_port の値）
tailscale serve status                                                      # 設定を表示する
tailscale serve reset                                                       # 設定を全部削除する
```

設定には root の権限が必要です。一般のユーザが `sudo` なしで実行すると拒否されます。一度だけ `sudo tailscale set --operator=$USER` を実行すると、以後は `sudo` なしで設定できます。上の `--tls-terminated-tcp` の形で、ttyd の origin の確認が通ることを測定しています（Tailscale 1.104.4、2026-11-03）。

設定したら、別のデバイスのブラウザで `https://<このマシンの tailnet の名前>:8443/` を開きます。tailnet の名前は `tailscale status` で確認します。`tailscale funnel` は tailnet の外のインターネットへ公開するので、使いません。

## 外へ出る通信

何がマシンの外に出るかと、その上限です。どれも、画面を止めずに、失敗は自分の節だけに留めます。

- clone の群の fetch — `[watch] pull = true` のときだけ、一定の間隔ごとに、`pull_remote`（書かなければ
  origin の `pull_branch`）へ `git fetch` を打ちます。書くのは remote-tracking の ref だけで、作業ツリーには触れません。認証の問いは
  出せない形（`GIT_TERMINAL_PROMPT=0`）で打つので、問いが要る remote では失敗がイベントログに残るだけです。`--once` も 1 回打ちます。
  merge と install と afterPull は、手元のコマンドを起動するだけで、watch は接続を開きません。
- Claude の使用量（`api.anthropic.com`）— 1 分に 1 回まで。マシンの上のほかのプログラムが書いた cache が新しければ、尋ねません。
  cache は temp の `<アプリ名>-cache` で、自分のディレクトリでなければ使わず、イベントログに 1 度だけ理由を出します（自分のディレクトリに
  group と他人の書き込みの権限があれば、外してから使います）。
  止めるのは `[watch] quota`。
- Codex の使用量 — 手元で `codex app-server` を起動して聞きます（ネットワークではありません）。1 分に 1 回まで。
- status ページ — 1 分に 1 回まで。止めるのは `[watch] services`。
- GitHub の最新の Release（`api.github.com`）— 10 分に 1 回まで。答えと待ちの期限は、ユーザごとに 1 つの cache（temp の
  `agents-harness-<uid>/releases`）に残り、doctor の T15 と共有します。止めるのは `[watch] tools`。
- CLI の更新（`claude update`・`codex update`）— 導入済みのバージョンが遅れているとき、Release ごとに 1 回。手元のコマンドを起動するだけで、
  watch は接続を開きません。止めるのは `[watch] tools_auto_update`。`--once` は入れません。
- quota のウィンドウを開ける送信 — 閉じた 5 時間のウィンドウを見つけたとき、または指定した時刻ごとに、message を 1 通送ります
  （`claude -p --setting-sources user --model haiku hi`・`codex exec --skip-git-repo-check -m gpt-6-luna hi`）。ウィンドウを開けるだけなので、どちらも一番安いモデルを名指して送ります。plan の message を 1 通使うので、既定で off です。on にするのは
  `[watch]` の `quota_session` で始まるキーだけで、`--once` は送りません。quota が読めて、その中に 5 時間のウィンドウが無い CLI
  （プランによっては 5 時間のウィンドウが無い）には、自動でも時刻指定でも送りません。開けるものが無く、message を使うだけだからです。
  そのとき service の行の下は `session: off（5h のウィンドウ無し）` になり、イベントログに 1 度だけ理由が出ます。quota が読めなかった
  ときは「無い」と決めず、自動は何も送らず、時刻指定は並べた時刻に送ります。
  送る場所は `[watch] quota_session_cwd`、書いていなければ `${XDG_CACHE_HOME:-~/.cache}/agents-harness/quota-session/<リポジトリ名>` です。
  自分のもので、group と他人が書けないディレクトリ（symbolic link は不可）でなければ、何も起動せず、理由をイベントログに出します。
  `claude` には `--setting-sources user` を渡すので、送る場所とその親のプロジェクトの設定・hook・CLAUDE.md は読みません。

token の扱いは、次のとおりです。

- quota の token は、その CLI がマシンに書いた credentials（Claude は `~/.claude/.credentials.json`、macOS でファイルが無いか空のときは login keychain）から読み、発行元の endpoint にだけ送ります。ログにも、イベントにも、
  ファイルにも残しません。
- GitHub の Release を尋ねるときは、環境変数 `GITHUB_TOKEN`（無ければ `gh auth token`）の token があれば header に載せます。
  未認証の API は 1 時間に 60 回までのためです。送るのは GitHub 自身の API と、このマシンの address だけで、`[watch] github_api` に別の host を書いたときは送りません。
- イベントの記録（`harness stats` の元）— 外へは何も送りません。手元のファイルに書くだけで、quota の値は上の読みの値を使い、問い合わせを増やしません。
