# セッションの起動と管理

この文書のコマンドは `harness <サブコマンド>` の形で書く。ハーネスのリポジトリでは、bootstrap をパスで指定して実行する形
（[同梱物の置き場 / エージェントの道具は .agents/ に閉じる](./layout.md#エージェントの道具は-agents-に閉じる)の例の
3 つ目）と読み替える。

# セッションの起動

Organizer の clone のルートで `harness start` を実行する。配置がテンプレートのままなら、次のように起動する。

1. 1 つ目のウィンドウに Organizer、2 つ目のウィンドウに dashboard を起動する。
2. 3 つ目以降のウィンドウに、`[launch]` の `min_workers` の数（テンプレートでは 2）の Worker のペインを開く。Worker のペインは配置に書かない。

起動した後の Worker の追加と削除は `harness workers` で行う（→ [Worker の数](#worker-の数)）。

- 引数と、何も書かずに確認する `--check` は `harness start -h` を参照。
- clone は引数を読んだ後に作る。引数の誤りで止まるときは、clone は増えない。
- まだ無い clone が役割プロンプトを持つかは、origin の HEAD で判定する（`--check` も同じ）。

## clone の準備

- 実行した clone が Organizer で、同じ親ディレクトリの番号違い（`<名前>2` …）が Worker の clone である。
- 無い Worker の clone は、origin から作ってから起動する。
- 既にある clone は、pull も作り直しもしない。[Worker の clone へのファイルのコピー](#worker-の-clone-へのファイルのコピー)のファイルだけは、既にある clone にもコピーする。

`harness init` の直後は、置いたファイルが stage 済みで、commit も push もしていない。Worker の clone は origin から作るので、そのままでは役割プロンプトも guard のフックの設定も持たない。

- `harness start` は、Organizer の clone で HEAD に無いハーネスのファイル（配布したファイルの一覧・seed の記録に載る seed・固定と設定のファイル）を、この実行で作る Worker の clone の同じパスへコピーする。シンボリックリンクはリンクのままにする。
- コピーしたパスは、その clone の `.git/info/exclude` に書く。
- このコピーは、既にある clone にはしない。
- `harness start` は commit も push もしない。
- ハーネスのファイルが 1 つでも HEAD と違えば、毎回、tmux を起動する前に未 commit の警告を出す（`--check` も同じ）。commit して push するまで、origin と既にある clone にはそのファイルが無い。

## 起動を止める条件

条件の一覧は `harness start -h` にある。ここには、直し方と、誰が直すかを書く。

役割プロンプトの無い Worker の clone があるとき:

- 古い commit の clone は `.agents/harness/prompts/worker.md` を持たない。そのまま起動すると配置の `$(cat …)` が空になり、そのペインは役割プロンプトの無い Worker になるので、`harness start` は tmux を起動せずに止まる。
- 直すには、その clone で `git pull --ff-only` を実行する。`harness start` は他の clone を pull しない。
- origin にまだ役割プロンプトが無ければ、先に Organizer の clone から push する。

`harness init` をしていないリポジトリ（配置も、バージョンの固定も、配布したファイルのディレクトリも無い）で実行したとき:

- 同梱の配置では起動しない。
- ターミナルから実行したときは、`harness init` を実行するかを聞き、はいなら実行してから続ける。
- ターミナルでないとき、いいえのとき、`--check` のときは、`harness init` を案内して止まる。
- init 済みで配置だけが無ければ、`harness sync` を案内して止まる。
- init が終了コード 1 で終わっても、起動に必要なもの（配置・役割プロンプト・フックの設定）が揃っていれば、続けて起動する。

`.gitignore` がハーネスのフックの設定（`.claude/settings.json`・ホストのリンクなど）を無視しているとき:

- 無視されたファイルは commit されず、他の clone に配布されない。Worker の clone は、guard のフックも許可の規則も持たずに動く。`git status` は無視されたファイルを出さないので、上の未 commit のファイルのコピーにも入らない。
- init は、何かを書く前に、どの行がどのファイルを無視しているかと直す行を示して止まる。ターミナルでは、書き換えと追加をしてよいかを聞き、はいなら直す。
- `harness start` は、無視されている間は Worker の clone を作らず、tmux を起動せずに止まる（`--check` も）。
- ディレクトリを除外する行（`.claude/`）は、例外の行を足しても適用されない。`.claude/*` に書き換えてから例外の行を足す。
- 既にある Worker の clone がフックの設定を持たないときは、役割プロンプトを持たない clone と同じく止まる。

既にある Worker の clone の固定したバージョンが v2.39.0 より古いとき:

- `harness start`（tmux を起動する前）・`harness workers add`・`harness workers open`・Worker のペインの再起動（`--resume` を除く）は、その clone のペインを開かずに止まる（`--check` も）。
- 直すには、その clone で `git pull --ff-only` を実行して、もう一度コマンドを実行する。
- `git pull` を実行するのは、その clone のセッションか人である。コマンドを実行した Organizer は他の clone を進めない。その clone で Worker が動いていれば、その Worker に実行させる。

新しい clone で始める Claude は、最初の入力欄の前に、フォルダの信頼の確認（見出し `Trust this folder?`。以前のバージョンの Claude Code では `Quick safety check`）で止まる。

- `harness workers add`（Claude）・`harness workers open`・Organizer が実行する `restart --worker <番号>` の `--new` とペインを再起動する `--closed` は、起動の後にペインの画面を最大 45 秒読む。
- この確認で止まったときは、ペイン id と一緒に出力に出す。起動の表示 `Claude Code v…` が出たときは、通ったと出す。終了コードは変えない。
- ハーネスは画面に答えず、信頼も書かない。信頼は Claude Code が記録する。
- ハーネスが作った Worker の clone では、Organizer が、ユーザの承認を得てから画面に答える。手順は Organizer の役割プロンプトの「Claude のフォルダの信頼の確認」にある。
- 理由と測った条件は agents-harness の docs/decisions/restart.md の「新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す」にある。

## Worker の clone へのファイルのコピー

追跡しない設定のファイル（`.env` など）は、pull でも clone の作成でも Worker に届かない。そのためハーネスが、Organizer の clone から Worker の clone の同じパスへコピーする。

- コピーするのは、`harness start`・`harness workers add`・`harness workers open` がペインを開くときと、Organizer が `harness restart --worker <番号>` でペインを再起動するとき（`--new`・`--resume`・ペインを再起動する `--closed`）。
- コピーするファイルは `[launch]` の `worker_copy_files`（clone のルートからの相対パスのリスト。既定は `.env` の 1 つ。空のリストならコピーしない）。
- 後から Organizer の `.env` に足した行は、次にペインを開くか再起動するときに届く。
- Worker が自分のペインを再起動するときは、コピーしない。
- コピー元は Organizer の clone の通常のファイルである。symlink、symlink のディレクトリの下のファイル、clone の外を指すパス、`..` を含むパスはコピーしない。コピー元が無いファイルは何もしない。
- コピー先をその clone で git が無視していなければ（`git check-ignore` が無視と答えなければ）、commit に混ざるのでコピーせず、理由を出す。
- コピー先の内容か権限が違えば、コピー元で上書きする。Worker の clone だけで足した行は消える。権限はコピー元に合わせる。
- 出力に出るのは、ファイルの名前と、コピーした・上書きした・同じなので変えなかった・コピーしなかった（と理由）だけである。値は出さない。
- `--check` は、コピーする予定を同じ形で出して何も書かない。まだ無い clone のコピー先は、clone を作った後に判定する。
- コピーした値は Worker が使える。エージェントが `.env` を Read で読むことは、フックの設定の `permissions.deny` が止めるが、このコピーはハーネスのプロセスが行う。Worker に渡したくない API キーは、リストから外すか、Organizer の `.env` に置かない。

## WSL の起動直後

WSL のディストリビューションの起動直後は、起動時の `/tmp` の掃除（`systemd-tmpfiles-setup.service`）が終わるまで、`harness start` が起動を待つ。条件は `harness start -h` を参照。

## セッション名と Remote Control

- 起動するエージェントの Remote Control は、起動のフラグの既定で有効になる。
- 役割ごとに Remote Control のセッション名の prefix を付ける。prefix の既定は hostname なので、付けないと 1 台の上の Organizer と Worker を名前で区別できない。
- 無効にするには、`[launch]` の値からその引数を外す。`harness start` は、Remote Control の引数を追加しない。

この prefix は Remote Control の側の名前だけに適用され、`ListAgents` が並べる名前（SendMessage の宛先）には適用されない。

- 宛先の名前は session-title のフック（agents-harness の crates/agents-harness/src/hooks/session_title.rs）が付ける。
- 役割は、配置がペインのコマンドに付ける `AGENT_ROLE=<役割>` から読む。
- 名前の形は `[session]` の `role_format` で決まる。既定は `<ワーキングツリー名>-<役割>-<session_id の先頭 8 桁>`。

# tmux の配置

- tmux の配置は `.agents/harness/tmuxp.yaml`。ハーネスの持ち物で、バージョンアップのたびに新しい中身になる（→
  [ハーネスの持ち物と派生リポジトリの持ち物](./layout.md#ハーネスの持ち物と派生リポジトリの持ち物)）。編集しない。ハーネスの
  リポジトリでは package の中の配置を直接読む。ディレクトリ名は書かず、起動係が環境変数で渡す。Organizer と dashboard の
  window だけを書き、起動係は `tmuxp load -d` で配置を組み、`min_workers` の数の Worker を `harness workers add` と同じ部品で開いてから
  attach する（`-d` を付けて打ったときは attach しない）。同名のセッションが既に在るときは何も足さず、今までどおり tmuxp に渡す。

## 自前の配置

- 配置を自分で持ちたいリポジトリは、`.config/tmuxp.yaml` を置く。在れば起動係はそちらだけを読み、ハーネスの配置は読まない
  （`--check` は読む配置のパスを出す）。window を足す・dashboard を外すのは、この自前の配置で行う。ハーネスの配置の変更は
  自前の配置に届かないので、リポジトリが追う。以前のバージョンが seed として置いた写しは、手を入れていなければ sync が消す
  （手を入れた写しは残す。ハーネスの配置に替えるなら消す）。
- 自前の配置に Worker のペインを書く従来の形（`start_directory: ${AGENT_REPO_ROOT}2` のペイン）も
  動く。そのときは、配置が名指す番号の clone だけを用意して、書かれたペインをそのとおりに開き、`min_workers` は掛けない
  （1 行の案内を出す）。配置から Worker の window を外すと、`min_workers` の数で起動する。配置に書いた Worker のペインは、
  エージェントが動いていて、その cwd が `<名前><番号>` の clone なら、その番号で Worker と数えるので、`harness workers` は
  その続きから足し引きする。

配置に相対パスを書かない。tmuxp 1.74.0（libtmux 0.61.0・tmux 3.4）で測ると、pane の置き場を
相対で書いた場合は window の置き場から解決し、window にそれが無いと読み込みごと落ちる。環境変数は
session・window・pane のどこでも展開され、打った場所に依存しない（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

## dashboard のウィンドウ

- dashboard の window（`watch`）は、エージェントではなく dashboard（`harness watch`）を動かす。このマシンのエージェントの
  セッション・quota・CLI のバージョン・status ページ・ssh-agent を 1 枚の画面で見る。置き場は session の置き場（Organizer の
  clone）を継ぎ、引数は配置に書かない（節ごとの設定は `[watch]`）。エージェントを起動しないので、`AGENT_ROLE` は付けず、
  役割文も渡さない。使わないなら、配置からこの window を消せばよい。
- clone の群（pull と dev サーバ）は既定で off で、エージェントの clone では、設定で on にしてあっても拒む。居るのが Organizer だけの
  clone では、`[watch] pull_allow_roles = ["organizer"]` と書くと pull を許せる（役割が読めないセッションが居れば、書いても断る）。

## ブラウザからの操作

- `harness start --web` は、そのリポジトリの tmux のセッションに、ttyd（ブラウザから端末を開く道具）を動かす window `web` を足す。ttyd は
  そのセッションに attach し、ブラウザから Codex のペインや dashboard も含めて tmux 全体を操作できる。セッションが既に在るときも、window が無ければ足す
  （在れば足さない）。window を閉じる・セッションを終わらせると、ttyd も終わる。
  - ttyd は loopback の `127.0.0.1` だけで待ち受け、ブラウザからの入力を許し、別の origin からの WebSocket を拒否する。資格情報も URL の引数も使わない。
    ブラウザから attach したクライアントは window の大きさに関与しない（スマートフォンから操作しても、PC の側の表示を変えない）。別の端末から開く経路
    （`tailscale serve`）はハーネスが設定しない。マシン全体の設定で、手順は agents-harness の docs/dashboard.md の「ブラウザから tmux のセッションを操作する」にある。
  - port は `[launch]` の `web_port`（既定 7681）。複数のリポジトリで `--web` を使うときは、リポジトリごとに変える。port を別のプロセスが使っていれば、
    理由を出して止まり、そのプロセスには触らない。
  - `--web` を指定したときに、ハーネスが決めたバージョンの ttyd が入っているかを見て、
    入っていなければ mise で入れる（mise の設定ファイルは書かない）。mise が無ければ入れ方を出して止まる。
    入れることと port を試すのは tmuxp を動かす前なので、そこで止まってもできかけのセッションは残らない。
  - `--check` は、足す window・ttyd の入り方・port の状態・起動の行を出し、何も書かず、何も入れず、何も起動しない。`--web` を付けない `harness start` の
    ふるまいは変わらない。

# 起動のフラグとモデル

## 役割ごとのフラグ

- 役割文は `src/agents_harness/prompts/organizer.md` と `src/agents_harness/prompts/worker.md`。どちらもハーネスの持ち物で、
  ペインごとに起動時の system prompt へ足して使う。中で名指ししているのは設定のキーだけなので、
  リポジトリごとに書き換える値は無い。
- ペインで起動するときに足す引数は `[launch]` の `organizer_flags` と `worker_flags`。役割で変える
  もの（使うモデルや思考の深さ）はここに置き、配置にも起動係にも書かない。既定値はコードが正本
  （→ [キーの一覧はコードが正本](./configuration.md#キーの一覧はコードが正本)）。値の中の
  `${AGENT_REPO_NAME}` は起動係が入れる。

## Organizer の advisor

- Organizer のモデルが Fable（フラグの `--model` が `fable` か `claude-fable-` で始まる id）のとき、起動係と
  `harness restart` は、Organizer の claude のフラグの末尾に `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'`
  を足し、そのペインは advisor を使わない（Fable の main が受け付ける advisor は Fable だけで、ユーザの settings の
  `advisorModel` が Fable を指していると対になるため）。Worker のフラグは足さない。フラグが自分の
  `--settings` を持つときは足さない（2 つ目の `--settings` は 1 つ目を置き換える）ので、その `env` に同じ値を書く。
  効くのは次の `harness start` と再起動から。

## Worker ごとのモデルと effort

- Worker のモデルと effort は、番号が奇数の Worker と偶数の Worker で別の組（プロファイル）にできる。`[launch]` の `worker_odd_model`・`worker_odd_effort`・
  `worker_even_model`・`worker_even_effort`（既定は空で、書かなければ `worker_flags` のまま）。組が持つのはモデルと effort だけで、ほかのフラグは Worker ごとに足せない。
  書いた組は、`harness start`・`harness workers add`・`restart` の建て直しと `--resume`（`harness watch` の自動の再起動を含む）で、`worker_flags` の `--model` と `--effort` を置き換える。
  設定のプロファイルが正本で、再起動が当てる値は、その時点で Organizer の clone に commit されているもの（動いているプロセスが起動のときに読んだ設定ではない。未 commit の変更があるときは、`--resume` は argv のまま）。Worker が自分のペインを再起動する形は、argv を使い回して設定を読まない。claude の Worker だけで、Codex の Worker は対象の外。

## 動いている Worker のモデルを変える

- 動いている Worker のモデルと effort は、Organizer が `harness workers set --worker <番号> [--model <名前>] [--effort <段階>] [--check]` で、ペインを建て直さずに替える。値を省くと、設定のその番号の組を使う。
  選んだ値はこのセッションだけに使い、ユーザの設定（`~/.claude/settings.json`）は書き換えない。
  `/model <名前>` と `/effort <段階>` をペインへ打つ形は、ユーザの設定を書き換えて新しいセッションの既定を替えるので使わない。
  担当が作業中か報告済みのとき・
  入力欄に文が在るとき・idle でないときは送らず、理由を出して終了コード 1。ペインが小さくて画面を読めないときは、何も選ばずに画面を閉じ、ペインの大きさを言って終了コード 1（Organizer は `tmux resize-pane -Z -t <ペイン>` で
  広げて打ち直し、同じコマンドで戻す）。画面が閉じたと確認できない（開いたまま・開閉を読めない）ときは、`restart --closed` も終了コード 1。そのペインには、画面を見て閉じるまで何も打たない。この変更は一時のもので、次の建て直し・`--resume` の再起動・`--closed` で、設定のプロファイルに戻る。
  `restart --worker <番号> --closed` が `/clear` を送る形では、`/clear` が効いた後に、設定のプロファイルを当てる。どの Worker がどのプロファイルで動いているかは `harness workers list` が、
  設定の組と直近のリクエストの値を並べて出す。測った条件と理由は agents-harness の docs/decisions/restart.md の「Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ」。

# Worker の数

- Codex の Worker は、`harness workers add --agent codex` で足せる。配置に書く従来の形（下の Codex の説明）も、今までどおり動く。
  `min_workers` で開く Worker は claude。
- Organizer は、Worker の数を `harness workers` で決める。Worker が要るだけ起動して、要らない
  Worker を残さないため。受け持つのは clone と tmux の操作だけで、Issue の割り当てと検証は Organizer が行う。
  - `harness workers list` は、今の Worker と数を、`[launch]` の `min_workers`（最小。既定 2）と `max_workers`（最大。既定 4）と並べて出す。
    `add [--agent claude|codex]` は、次の番号（2 以上で最小の空き番号）の clone を無ければ origin から用意し（在れば触らない）、
    tmux のペインを作り、Worker を起動する。`remove --worker <番号>` は、そのエージェントを終わらせてペインを閉じる。`add` と `remove` は
    `--check` で、何も書かずにやることを出す。最大を超える `add` と、最小を割る `remove` は、理由を出して止まる。
  - Worker と数えるのは、`add` と `start` がペインに付けるオプション `@agents-harness-worker` を持つペイン（エージェントが終わって
    シェルだけが残ったものも数える）と、オプションを持たないペインのうち、エージェントが動いていて cwd が Organizer の clone の隣の
    `<名前><番号>` であるもの（オプションを付ける前の配置で起動したペイン）。オプションもエージェントも無いペインは、シェルの
    置き場が Worker の clone でも数えない（人が開いたシェル）。
  - この数え方は 1 つで、`workers` の全部の動詞・`restart --worker <番号>`・`stop`・`start` が同じものを通る。`restart --worker <番号>` は、その番号に当たるペインが 1 つでないときは、ペインの id を並べて止まり（`--pane` で指す）、
    印を持つペインのエージェントが Worker の clone の外で作業しているときも、作業の場所を言って止まる（意図して再起動するのは `--pane`）。
  - 1 つの window に置く Worker のペインは 4 つまで。5 つ目からは `workers-2` …の次の window に置く。足した後と減らした後は、
    window の中のペインを等幅に並べ直す。
  - 起動の行は、`restart --new` と同じく commit した設定の `[launch]` の `worker_flags`（`--agent codex` は `codex_worker_flags`）から組む。
    配置のファイルは読まないので、許可された `add` が、配置の書き換えで任意のコマンドを走らせることはない。止める条件は、restart が
    ほかのペインを再起動するときと同じ（打った側が Organizer・`TMUX` のサーバの pid・エージェントがペインの中に居る・設定が HEAD と同じ）で、
    `--check` でも止める。`list` は Organizer でなくてもよい。Organizer でない側が打ったときの文は、`workers` の `add` と `remove` を
    打てるのが Organizer のペインだけだと書く。
  - `remove` は、作業を失わないために止める: エージェントが busy か waiting・Claude のエージェントの状態を読めない・clone に commit
    していない変更がある・どの remote にも無い commit がある。エージェントの居ないペインと、状態を読めない Codex のエージェントには、
    clone の確認だけを掛ける。`--force` は無い。Worker がまだ Issue を持っているかは harness に分からないので、Organizer が見る:
    Issue を閉じた時点の Worker は、報告を終えて idle で、clone の変更も push 済みなので、そのまま減らせる（減らす理由は再起動したことではない）。閉じたときの Organizer は、渡す Issue が無く数が最小を超えていれば `remove` を、そうでなければ `restart --worker N --closed` を打ち、両方は打たない。
    clone は消さない（他の clone の作業ツリーと commit も書かない）。

# セッションの停止

- `harness stop` は、`harness start` の対で、そのリポジトリの tmux セッション全体（Organizer・Worker・dashboard・`--web` の window）を、エージェントを穏やかに終わらせてから閉じる。
  セッションは、配置の `session_name`（start が読むのと同じ）で探し、`TMUX` が指すサーバか、start と同じ `-L` / `-S` が選ぶサーバに在るもの。端末からも、Organizer のペインからも打てる
  （Worker のペインからは打てない）。clone は消さない。次の `harness start` の後に、会話は `claude --resume` か `codex resume` で続けられる。
  - 止めるのは `workers remove` と同じ判定で、`--check` でも止める: エージェントが busy か waiting・Claude のエージェントの状態を読めない・clone に commit していない変更がある・どの remote にも無い commit がある。
    該当するペインと理由を出して、何もしない。`--force` は越える（変更は clone に残る）。
  - 終わらせ方は、各エージェントに `Escape` と `Ctrl-C` を送り（Claude も Codex も同じ）、30 秒まで待つ。背景の作業がある Claude の終了の確認には `Enter`、Codex には `Escape` と `Ctrl-C` を再送する。
    `/exit` は打たない（送っていない入力に繋がって、1 つのメッセージとして送られるため）。それでも終わらないエージェントが居れば、何も kill せず、セッションを残して理由を出し、終了コード 1 で終わる。
    全部が終わったらセッションを閉じる（dashboard と web の window も閉じる）。セッションが無いときも、何もせずに理由を出して終了コード 1。
  - Organizer のペインから打ったときは、ほかを先に終わらせた後、このペインのエージェントを tmux サーバへ渡して終わらせ、最後にセッションを閉じる（restart と同じ渡し方）。
    この結果は会話の記録に残る。Codex の共有の daemon には触れない。

# セッションの再起動

- セッションを再起動するとき（ハーネスをバージョンアップした後など）は、そのセッションが自分で restart を
  打つ。フラグと動きは `harness restart -h`。
  - 自分のペインを再起動するフラグは、`--new` でも `--resume` でも、動いている claude の argv を使い回す（`--from-config` を付けたときを除く。下）。設定の
    `[launch]` は読み直さない。読み直すと、エージェントが自分の clone の設定に権限の確認を外すフラグなどを
    書き、確認なしに自分を再起動できるためである。このため
    `organizer_flags` の変更は、次に `harness start` で起動するときか、手で起動するときにだけ効く（Organizer は自分しか
    再起動できない）。
  - 担当が作業中の Worker の clone で新しい会話を始める再起動（`--new`・`--closed`。自分のペインでも、Organizer が打つときでも）は、
    起動の行の最後の位置引数に最初の入力を渡し、新しいセッションが入力なしで自分から着手する。SessionStart の hook が context に
    入れる担当の文だけでは、ターンが始まらないためである。入力は担当の記録から作り、clone の名前・Issue を言って、`harness tasks brief` で
    割り当て（差し戻しの後は差し戻しも）の内容を読ませる。メッセージの id・本文・着手条件・差し戻しの理由は入れない。読めなければ、担当の Issue を読む。`--resume`（会話が続く）と、担当が無い・報告済み・終了の clone には付けない。Codex は、何もしない最初の入力の
    代わりに渡す（agents-harness の docs/decisions/restart.md の「作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す」）。
  - 自分のペインと `--resume` での例外は、使い回すフラグが 1 つも無いペイン（ユーザが起動係の行を使わずに手で起動したもの）。そのときだけ、起動係と同じ `[launch]` の役割ごとのフラグで組み、`${AGENT_REPO_NAME}` は起動係と同じく Organizer の
    clone の名前で埋める。読むのは打った側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない
    変更があれば `--check` でも理由を出して止める（設定にフラグを書いてすぐ自分を再起動する形を止めるため）。残る形
    （設定を commit してから打つ）は、変えたフラグが履歴に残り、Organizer のレビューを通る。手で起動したペインには
    `AGENT_ROLE` が無いので、再起動する役割は `--role <organizer|worker>` で渡す。`--role` と `AGENT_ROLE` が両方あって
    食い違えば止める。
  - 役割の無いセッションが、tmux のペインの中の Worker の clone（と、Worker の clone を隣に持つ Organizer の clone）で動いているときは、`hook session-start` が、セッションの頭で
    直し方（Organizer の clone は `harness restart --role organizer --resume --from-config`、Worker の clone は Organizer に `harness restart --worker <番号> --resume --from-config` を打ってもらう。どちらも会話を続け、ユーザに伝えて了承を得てから）を示す（`[advisory] role_notice` で切れる。Codex には SessionStart の配線が無いので届かない）。
  - 終わらせることと起動し直すことは tmux サーバへ渡し、2 秒後に行う。役割文は起動し直すシェルが読むので、sync で届いた
    新しい役割文になる。背景で走っている作業（Monitor・背景の Bash）も一緒に止まる。

## バージョンアップの後の再起動

- バージョンアップの後の再起動は、`src/agents_harness/bin/bootstrap restart --resume` の形で打つ。名前で呼ぶ `harness`
  は、セッションを開始した時点の PATH が指す実行ファイルのままで、そのバージョンがバージョンアップの前のものだと、
  役割文などの置き場が違い、旧の置き場を探して止まる。bootstrap は conf.d の固定したバージョンを起動するので、
  PATH によらず新しいバージョンで動く。新しい `harness` は、固定したバージョンと違う実行ファイルで restart が打たれると、
  止めてこの形を出す。
- 新しい `harness` は、固定したバージョンと違う実行ファイルで下位コマンドが打たれると（`hook`・`version`・`--version`・`--help` を除く）、
  その clone の bootstrap へ同じ引数で引き継いで実行し、stderr に 1 行出す。ハーネスのリポジトリでは、動いている実行ファイルが
  その clone の `target/` の下の build でなければ、引き継ぐ。引き継ぎを持たない古い実行ファイルが PATH に残っている間は引き継がれないので、
  上の形で打つか、セッションを再起動する。点検の T17 が、PATH の `harness` が固定したバージョンと違うことを注に出す。

## 設定のフラグで再起動する

- 動いているエージェントの argv のフラグが誤っているか足りないペイン（手で打った行の誤りや、省略形の値）は、`--resume` か `--new` に
  `--from-config` を付けて直す。argv のフラグを捨て、commit した設定の `[launch]` から組む（役割に応じて `organizer_flags`・
  `worker_flags`・Codex の `codex_*_flags`）。会話は続け、`--resume` の id は argv の値でなく、ハーネスが読んだ全体を使う。
  自分のペインでも、Organizer が `--pane`・`--worker` で指した Worker のペインでも使える。Worker が自分のペインに打つことは止める。設定のファイルが HEAD と違えば `--check` でも止め、
  `--check` は捨てるフラグと組んだ行を出す。手で起動したペインは、`--role <organizer|worker>` で役割を渡す（`--resume` とも `--new` とも組める）。
  付けないときのふるまいは変わらない。

## 再起動できないペイン

- 手で claude を起動すると `AGENT_ROLE` が付かず、`--role` を付けない restart は止まる。手で起動するときは、restart の
  `--check` が出す起動の行をそのまま打つ（起動係と同じ形になり、以後の restart がそのまま使える）。
- ペインの起動コマンドが `claude` か `codex` を起動する行を含む（`zsh -ic "claude …; exec zsh"` の形）ペインは、restart が理由を出して止まる。
  コマンド無しの `respawn-pane` はペインの起動コマンドを実行し直すので、再起動すると `AGENT_ROLE` の無いエージェントが起動し、打ち込む起動の行がその入力欄に残るため。
  ペインを対話シェルで起動し直し（`tmux respawn-pane -k -t <ペイン id> <シェル>`）、`--check` が出す起動の行を打つ形にする。起動コマンドが無いペイン（起動係の配置）・素のシェル・
  シェルで終わる包み（`env FOO=1 zsh`）は、今までどおり再起動できる（測定と理由は agents-harness の docs/decisions/restart.md の「起動コマンドにエージェントを起動する行を持つペインは再起動しない」）。
- `AGENT_ROLE`・`TMUX_PANE`・`CLAUDE_CODE_SESSION_ID` のどれかが無いペインでは、理由を出して止める（codex のペインの会話の id は `CODEX_THREAD_ID`）。
- restart は、`TMUX_PANE` のペイン id が指すサーバとペインを確認し、通らなければ理由を出して止まる（自分のペイン・`--pane`・`--worker`・
  `--closed` の全部で、`--check` でも）。止めるのは次のとき。
  - `TMUX` のソケットが今届くサーバが、このセッションを起動した tmux サーバ（`TMUX` の第 2 欄の pid）と違う。tmux が答えないとき
    （Codex の sandbox のように tmux に届かない場合を含む）も止める。
  - 見つけたエージェント（Claude も Codex も）が、`TMUX_PANE` のペインのシェルの下に居ない。ペインを読めないときも止める。
- `restart --status` と SessionStart の知らせも同じ 2 つを確認する。SessionStart の知らせは、通らなければ黙る。
- 直す先は、`TMUX` をこのセッションを起動したサーバのソケットに合わせること。ハーネスは `-S` で読み替えて続けない
  （どのサーバを指すかは Organizer とユーザが決める）。Worker は、理由の「必要なら Organizer に頼む」に従って頼む。
- 点検（T16）、SessionStart の知らせ、`harness start` は、restart を打つ前にも、同じ食い違いを言う（点検は注つきの
  pass で、終了コードを変えない。`harness start` は知らせて続ける）。

## 再起動したことの確認

- 再起動するまでの 2 秒の間の応答は、会話の記録に残らないことがある。そこで restart は、再起動したことを
  そのペインに記録する（`--check` と、tmux が受け付けなかったときは書かない）。
  - 記録はそのペインだけに付き、ペインか tmux サーバが消えれば消える。
  - 名乗るのは、このペインのエージェントが起きた時刻が記録の打った時刻に合い、`--resume` なら会話の id が記録の前のセッション id と同じときだけ。
  - 再起動した側は 2 つの経路で読む。1 つは SessionStart の知らせで、名乗れるときだけ「このセッションは
    harness restart --resume で再起動された」に時刻・前のセッション id・置き場を添えた 1 行が入る。もう 1 つは
    `harness restart --status` で、同じ判定をいつでも出す（名乗れれば 0、名乗れなければ理由を出して 1）。コンパクションで
    知らせが会話から落ちた後や、SessionStart の知らせが無い Codex のセッションでは、`--status` が唯一の経路。
    [確認なしで実行できるサブコマンド](#確認なしで実行できるサブコマンド)の許可の規則（`restart:*`）で確認なしに通る。
- notify_when_idle の予約は古いプロセスに付き、新しいプロセスの起動を知らせないので、再起動した Worker は、自分で再起動した場合も `harness watch` が再起動した場合（`[watch] sessions_auto_restart`）も、ListAgents の起動時刻を自分で見に行って確認する。

# Organizer による Worker の再起動

- Organizer が Worker のペインを `--new` か `--closed` で再起動するときは（下）、argv のフラグを捨てて、打った側の
  clone の `[launch]` から組む。`worker_flags` の変更が、タスクの
  完了ごとの再起動で効く。読む設定は Organizer の clone のもので、Worker は他の clone を書かず、打った側は
  `AGENT_ROLE` が organizer のペインに限るので、設定にフラグを書いて自分を確認なしに再起動する形には当たらない。`--resume` は会話を続けるための再起動で、
  argv を使い回す。
- Worker が guard（固定したバージョンを起動できない clone で `install` 以外を止める）や auto mode の分類器に止められて、自分では restart を
  打てないときは、Organizer がそのペインを再起動する。Worker の
  セッションに許可や設定を足させない。Organizer は、フラグで Worker のペインを指して打つ（指し方は `harness restart -h`）。
  自分のペインを指したときは、今までどおり自分を再起動する。
  - 対象の役割は、`--worker N` なら worker に決まり、対象に `AGENT_ROLE` が無くても（手で起動したペインでも）
    再起動できる。`--pane <id>` なら `--role` の値か対象の `AGENT_ROLE` で、どちらも無ければ止める。
    打った側が Organizer かどうかは打った側の `AGENT_ROLE` だけで見るので、手で起動した Organizer は、先に
    `--role organizer` で自分を起動係の形に再起動してから Worker を指す。
  - フラグは、`--resume` なら相手のエージェントが動いているフラグを使い回し、`--new` と `--closed` なら打った側の clone の `[launch]` の
    役割ごとのフラグ（claude は `worker_flags`、codex は `codex_worker_flags`）から組む。読むのはそのファイルが HEAD と同じときだけで、
    読めない設定と型の合わない値も既定値に倒さずに止める。`--check` と実行時の出力の「フラグ:」の行は、フラグの出どころと、捨てた
    フラグを出す。ユーザが設定に無いフラグを手で付けて起動した Worker のペインも、`--new` と `--closed` では設定のフラグに置き換わる。
    手で付けたフラグを保つなら `--resume` で再起動するか、そのフラグを設定に書く。
  - 対象が codex の Worker のペインでも打てる。
  - 会話の id を引けないとき（codex では、同じ cwd で別の端末が動いているときを含む）は、`--resume` を止め、`--new` を案内する。
  - 次のときは止める。どれも `--check` でも止め、理由を出す。
    - 打った側が Organizer でない。
    - 打った側の `TMUX` のソケットの先が、打った側を起動したサーバと違う。打った側のエージェントが、打った側のペインの中に居ない。
      tmux が答えず状態を確認できない。
    - 対象のペインが無いか、別の tmux セッションに在る。
    - 対象のエージェントが 1 つに決まらない。対象の役割が worker でない（Organizer のペインを含む）か決まらない。TMUX_PANE が対象と違う。
    - 対象の置き場が同じリポジトリの clone でないか、役割文が無い。
    - `--resume` で会話の id を引けない。
    - `[launch]` から組むのに、設定に commit していない変更がある。
  - 打った側は終わらないので、遅らせずに（0 秒で）対象のペインを再起動する。再起動した Worker の `--status` と SessionStart の知らせは、
    「organizer のペイン（ペイン id・セッション id）から harness restart --resume で再起動された」と出す。

# Worker のペインを開き直す

- 全部のセッションが終わった後、担当の途中の Worker のペインは `harness workers open --worker <番号> (--resume [<会話の id>] | --new)` で開き直す（Organizer のペインから打つ）。
  `start` が開く数（`min_workers`）と、`workers add` が在る clone に触らないことは変わらず、`open` は在る clone のペインだけを開く別の下位コマンドで、数・置き場・起動の行・信頼の画面の見張りは `add` と同じ部品を使う。
  続けるか新しくするかは、打つ側が `--resume` か `--new` で選ぶ（既定は無い。最後の操作が事故の原因だった会話は `--new` で開く）。`--resume` が開く会話は、その clone の会話の記録のうち最後に書いたものである。`--check` は候補と、担当の記録が持つ会話との一致を出す。Codex の Worker は `--new` だけ。

# 担当が終わった Worker

- Organizer は Issue を閉じたら、担当していた Worker のペインに `harness restart --worker N --closed` を打つ。差し戻しは
  閉じる前に行うので、閉じるまでは会話を残す（差し戻したときに前の作業の文脈がある方がよい）。
  - 読むのは打った側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない変更・読めない設定・
    型の合わない値は、既定値に倒さずに `--check` でも止める。自分のペインを指したときと、指したペインが無いときも
    止める（後者は none でも止める）。設定を読むのは打った側の Organizer の clone で、起動し
    直すのは Worker のペインなので、restart が自分のペインで `[launch]` を読み直さない理由（上）には当たらない。
    フラグは `--new` と同じく `[launch]` から組む。
  - 再起動すると（`restart` と Codex のペイン）Worker の名前（会話の id の先頭 8 桁を含む）が変わり、背景の作業（Monitor・背景の Bash）も停止する。`/clear` は、同じプロセスが続くので、どちらも起きない。
    閉じた時点の Worker には進行中の作業が無い。次の割り当ては、ListAgents で名前を確認してから送る。

## 会話の切り替えと再起動

- `--closed` がすることは、設定の `[harness]` の `worker_on_close` が決める: `auto`（既定）は、セッションが動かしている CLI が導入済みのものより遅れていれば
  `--new` と同じ建て直し、遅れていなければ（遅れを決められないときも）`/clear` を送る（遅れの判定は、watch の「遅れたセッションの自動の再起動」と同じ）・`clear` は、いつもそのセッションへ `/clear` を送る
  （同じプロセスが続き、会話の id だけが新しくなる）・`restart` はいつも `--new` と同じ建て直し・`none` は何もしない。Codex のペインは `auto` でも `clear` でも建て直す。
  `--check` は、`auto` が比べた 2 つのバージョンと、どちらを選んだかの理由を出す。
  前のキー `restart_worker_on_close` は、`worker_on_close` が書かれていないときだけ読む（true は `restart`、false は `none`）。
  既定値はコードが正本（→ [キーの一覧はコードが正本](./configuration.md#キーの一覧はコードが正本)）。設定を読んで分岐するのは
  restart で、Organizer は設定によらず同じコマンドを打つ。
- `auto` が建て直す側を選んだときも、同じ条件（下の `/clear` の条件）を通す。合わなければ、再起動せずに理由を出して終了コード 1 で終わる（値が同じなら、バージョンによって打ってよい時点が変わらない）。
  `restart` を明示した設定は、この条件を見ない。
- `/clear` を送るのは、全部がそろったときだけ: 担当が終了している（`tasks accept` か `tasks withdraw` の後）・セッションが idle・入力欄に打った文が無い・
  そのセッション宛ての保留のメッセージが無い（ペインがコピーモードでなく、直近 10 秒にキーが押されていない）。合わなければ、送らずに理由を出して終了コード 1 で終わるので、
  条件が直ってから打ち直す。送った後は、会話の id が替わるまで（6 秒まで）確認し、`harness sessions`・`harness message`・`harness tasks` は約 1 秒で新しい会話を読む。
  前の identifier 宛てのメッセージは、送り手に断られる（保留にならない）。前の会話の id を冠した `tmp/claude-<8 桁>-*/` は、持ち主が終わったものとして読める。
- `auto` が「遅れている」と決めるのは、セッションを起動したときのバージョンが、`<コマンド> --version` の導入済みの
  バージョンより古いときだけ（`harness watch` の自動の再起動と同じ判定）。どちらかが読めない・導入済みより新しい・順位をつけられないときは
  遅れていると決めず、`/clear` を送る。
- Codex のペインは、`auto` のときも `clear` のときも `--new` と同じく建て直す（バージョンは読まない）。建て直しは、
  CLI のバージョンが遅れているセッションを `harness watch` が再起動する形（`[watch] sessions_auto_restart`）でも行われる。
- 再起動するとき（`restart`）は `--new` と同じで、止める条件も同じ。

## 作業用のディレクトリの削除

- 担当が終わった Worker の clone の作業用のディレクトリ（`tmp/claude-<8 桁>-*/`）は、`harness tmp-clean --worker <番号>`（`--check` は消すものを出すだけ）で消える。名前の 8 桁が、今動いているどの会話の id の先頭 8 桁とも
  違うものが消える（`/clear` の後は、プロセスが生きたまま会話の id が変わるので、プロセスの生死でなく会話の id で決める）。担当が終わった（`tasks accept`・`tasks withdraw` を済ませた）clone だけで、作業中・差し戻し・
  報告済み・記録が無い担当は、落ちた後の復旧に使うので消さない。git が追跡するファイルを含むもの・`claude-` で始まらない名前・symlink・Organizer の clone は消さない。会話の id を読めないときも消さない。
  `[harness] worker_tmp_clean` を false にすると消さない。`restart --worker <番号>` の `--closed` と `--new` も、ペインを tmux へ渡した後に同じ処理を回し、`--closed` の `clear` は、`/clear` で会話の id が替わった後に回す。Codex のセッションが作ったディレクトリも、会話の id が
  動いているどれとも違えば消える（理由と測った条件は agents-harness の docs/decisions/tmp-clean.md の「担当が終わった Worker の作業用のディレクトリは破棄する」）。

# セッションの開始時のバージョンアップ

- PR の形（設定 `[tasks] flow` の既定）では、どの clone も、セッションの開始時に自動ではバージョンアップしない。新しい Release があることを知らせるだけで、
  commit を作らない。Organizer が、担当を受け入れた後に確認し、branch で `sync --to <tag>` を打って PR を出し、自分で merge する（手順は Organizer の役割文）。
  Worker の clone は、次の担当の始めの `git pull --ff-only` で受け取る。Worker は `sync --to` を打たない。理由は agents-harness の docs/decisions/sync.md の
  「PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む」。
- push の形では、ハーネスのバージョンは、Claude のセッションの開始時に自動で最新の Release へバージョンアップされる。各 clone の
  セッションの頭の hook（`session-start-tools`）が、ハーネスが触るファイルに未 commit の変更が無ければ
  `sync --to <最新>` を起動し、変わったファイルだけを commit する（push はしない）。バージョンアップしたセッションは、知らせのとおり
  自分で `src/agents_harness/bin/bootstrap restart --resume` を打って再起動し、Organizer は全 Worker の再起動を確認する（→
  [再起動したことの確認](#再起動したことの確認)）。バージョンアップの後の再起動を bootstrap の形で打つ理由は、[バージョンアップの後の再起動](#バージョンアップの後の再起動)。設計は agents-harness の docs/distribution.md の「バージョンアップ」の
  「最新への自動のバージョンアップ」。
  - commit は commit 前の検査を通すので、検査の長いリポジトリでは、新しい Release の後の最初のセッションの開始がその分
    待つ。commit できなかったときは、バージョンアップをステージごと戻し、理由の全文を git-dir の中の
    agents-harness-auto-update.log に残す。同じバージョンは次のセッションで試さず、知らせるだけにする。新しい Release が出たら、また試す。手で上げるときは、
    commit 前の検査が通る形にしてから `harness sync --to <tag>` を打つ。戻せなかったとき（`.git/index.lock` が在るなど）は、ファイルをステージしたまま残し、
    次のセッションの開始時に、そのファイルがまだ未 commit なら知らせる。
  - 起動係が全ペインを同時に起動すると、各 clone が同じ中身のバージョンアップの
    commit を別々に作り、履歴が分かれるので `git merge --ff-only` と `git pull --ff-only` は止まる。main は rebase で取り込む
    （先に main に入った同じ中身の commit と重なる自分の commit は、git が落とす）。

# 確認なしで実行できるサブコマンド

- `harness workers` の規則は、`.claude/settings.json` の `permissions.allow` に、下位コマンド全体で 1 つ（`harness workers:*`）届く。
  理由は agents-harness の docs/decisions/restart.md の「Worker の数は設定の最小と最大の範囲で harness workers が足し引きする」。
- Claude Code の auto mode の分類器は、セッションが tmux で自分を操作することや、`install`・`sync --to`
  を止めることがある。restart を含む agents-harness の下位コマンドを通す規則は、
  `.claude/settings.json` の `permissions.allow` に sync の配線が届ける（一度届けた規則は後のバージョンで取り下げられない。改名前の名前の規則だけは、sync が名指しで取り下げる）。載せる下位コマンドの一覧の正本は配線（`src/agents_harness/wiring/claude-settings.json`）。
  リポジトリの設定が名指すコマンドやコードを走らせる下位コマンド（check・guard-cases）は、エージェントが設定に
  任意のコマンドを書いて確認なしに走らせられるので載せない。git の操作の許可も載せない。
  - 規則はコマンドの文字列の前方一致なので、`harness restart --resume` か、bootstrap をパスで呼ぶ形で打つ。
    バージョンアップの後は後者にする（上）。bootstrap をパスで呼ぶときは、リポジトリのルートからの相対の形
    （`.agents/harness/bin/bootstrap restart --resume`）で打つ。
    絶対パスで打った形には当たらない。ハーネスのリポジトリの規則は、bootstrap のパスをこのリポジトリの置き場にした
    同じ並び。
  - 手で足してあった規則はそのまま残る（sync は和集合で混ぜる）。

# Codex のペイン

Codex のペインも起動できる。以下の Codex の実測のうち、ほかに条件を書いていないものは、codex-cli 0.157.1・tmux 3.4・2026-09-27 のもの。

## Codex の起動

- 起動するのは Worker のペインだけにする。Organizer は `ListAgents` と SendMessage で割り当てと検証を回すが、
  Codex はどちらも持たず、`ListAgents` の一覧にも載らない（セッション名の hook も動かない）。Codex の Worker には
  指示も報告も SendMessage では届かないので、ユーザがペインで渡すか、Issue のコメントでやり取りする。
  コードでは止めず、配置を書く側が守る。
- 配置の行は `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <役割文>)"`。
  - 先に `codex update` を挟む。ネットワークに出られないときは
    失敗して、`&&` なので codex は起きないと見込む（測っていない）。
  - `AGENT_ROLE` は 2 つ目の codex の前に置く。シェルの前置きは 1 つのコマンドにだけ効く。
  - 役割文は `-c developer_instructions` で渡す。claude の `--append-system-prompt` に当たる設定のキーである。
- Codex に足す引数は `[launch]` の `codex_organizer_flags` と `codex_worker_flags`。claude とはフラグの体系が違うので
  混ぜない。既定は空で、モデルや sandbox はユーザの Codex の設定に任せる。
- ハーネスが組む新しく始める行（`harness workers add --agent codex`・`restart --new`・`--closed`・dashboard の新規）は、最後の位置引数に最初の
  プロンプトを渡す（ツールを使わず、何もせずに、次の指示を待つ、という内容）。Codex は最初のターンまで rollout を作らず、
  それまでは `harness sessions` に載らないので、`harness message send` は「当たる生きている対話のセッションが無い」で止まる。
  最初のターンを走らせると rollout ができ、ターンの後は idle で載る。起動してから載るまでは、最初のターンの長さ（モデルの
  呼び出し 1 回）と、信頼の確認の画面にユーザか Organizer が答えるまでの時間がかかる。載る前に `message send` が止まったら、少し待って
  打ち直す。続ける行（`resume <会話の id>`）は rollout が在るので渡さない。Claude の行は変わらない。配置に書いた Codex のペインの行（上の従来の形）は、ハーネスが組む行でないので、プロンプトを渡さない。
  `harness start` が `min_workers` の数だけ開く Worker は Claude だけである。理由は
  agents-harness の docs/decisions/restart.md の「新しく始める Codex には最初のプロンプトを渡す」。

## Codex の信頼の画面

- Codex の hook は、clone ごとにユーザが信頼を与えるまで動かない（信頼はユーザの Codex の設定に書かれ、ハーネスは
  書かない）。hook を足すバージョン（`message-stop`）へ上げると、Codex は「Hooks need review」と信頼し直しを求める。信頼し直すまで、
  Codex の送り箱は届かず、保留の通知は届かない（idle の宛先への `send` が打つ通知だけが届く）。
- 信頼されていない clone で新しく始める Codex は、最初のプロンプトの前に 2 つの画面で止まる: フォルダの信頼（`Trust this folder?`）と、
  続けて hook の信頼（`Hooks need review`）。`harness workers add --agent codex` と、Organizer が打つ `restart --worker <番号> --new`
  （`--closed` を含む）は、起動の後にペインの画面を最大 45 秒読み、どちらかの画面で止まったことをペイン id と画面の名前つきで出力に出す
  （最初のプロンプトが走ったときは、通ったと出す。終了コードは変えない）。ハーネスは画面に答えず、信頼も書かない。ハーネスが作った Worker の clone
  では、Organizer が、ユーザの承認を得てから画面に答える。手順は Organizer の役割文の「Codex の信頼の画面」。理由と測った条件は
  agents-harness の docs/decisions/restart.md の「新しく始める Codex が信頼の画面で止まったことを workers add と restart が出力に出す」。

## Codex の再起動

- `harness restart` も Codex のペインで動く。親を辿って最初に在る claude か codex を、そのペインのエージェントとする。
  - 共有の daemon も「codex」を名乗るので、見つけた codex がこのペインのシェルの子孫でなければ止める。
  - フラグは codex の argv から使い回し、役割文（`-c developer_instructions=…`）・resume の選び方・位置引数を外す。
    起動の行は配置と同じ形で、続けるときは後ろに `resume <会話の id>` を付ける。再起動したことの記録も同じく書く。
  - Codex の sandbox の中からは動かせない。restart は sandbox の中から打たれたら、
    sandbox の外で打つ（承認を求めて外で走らせる）よう理由を出して止める。
  - Codex には SessionStart の知らせが無いので、再起動したかは `restart --status` で確認する。
