# セッションの起動と管理

この文書のコマンドは `harness <サブコマンド>` の形で書く。ハーネスのリポジトリでは、bootstrap をパスで指定して実行する形
（agents-harness の docs/development.md の「このリポジトリでのサブコマンドの実行」）と読み替える。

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

- `harness start`（tmux を起動する前）・`harness workers add`・`harness workers open`・Organizer が実行する Worker のペインの再起動（`--resume` を除く）は、その clone のペインを開かずに止まる（`--check` も）。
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

WSL のディストリビューションの起動直後は、起動時の `/tmp` の掃除（`systemd-tmpfiles-setup.service`）が終わるのを、`harness start` が上限の時間まで待ってから起動する。条件は `harness start -h` を参照。

## セッション名と Remote Control

- 起動するエージェントの Remote Control は、起動のフラグの既定で有効になる。
- 役割ごとに Remote Control のセッション名の prefix を付ける。prefix の既定は hostname なので、付けないと 1 台の上の Organizer と Worker を名前で区別できない。
- 無効にするには、`[launch]` の値からその引数を外す。`harness start` は、Remote Control の引数を追加しない。

この prefix は Remote Control の側の名前だけに適用され、`ListAgents` が並べる名前（SendMessage の宛先）には適用されない。

- 宛先の名前は session-title のフック（agents-harness の crates/agents-harness/src/hooks/session_title.rs）が付ける。
- 役割は、配置がペインのコマンドに付ける `AGENT_ROLE=<役割>` から読む。
- 名前の形は `[session]` の `role_format` で決まる。既定は `<ワーキングツリー名>-<役割>-<session_id の先頭 8 桁>`。

# tmux の配置

- tmux の配置は `.agents/harness/tmuxp.yaml` である。ハーネスが管理するファイルで、バージョンアップのたびに新しい内容になる（→ [配布するファイル](./layout.md#配布するファイル)）。編集しない。
- ハーネスのリポジトリでは、package の中の配置を直接読む。
- 配置にはディレクトリ名を書かない。`harness start` が環境変数で渡す。
- 配置に書くのは Organizer と dashboard のウィンドウだけである。`harness start` は `tmuxp load -d` で配置を組み、`min_workers` の数の Worker を `harness workers add` と同じ処理で開いてから attach する。`-d` を付けて実行したときは attach しない。
- 同名のセッションが既にあれば、Worker を追加せず、tmuxp に渡す。`--web` を付けていて `web` のウィンドウが無ければ追加する。

## 自前の配置

- 配置を自分で管理するリポジトリは、`.config/tmuxp.yaml` を置く。このファイルがあれば、`harness start` はこちらだけを読み、ハーネスの配置は読まない（`--check` は読む配置のパスを出す）。
- ウィンドウの追加と dashboard の削除は、この自前の配置で行う。
- ハーネスの配置の変更は自前の配置に反映されないので、リポジトリが追う。
- 以前のバージョンが seed として置いたコピーは、編集していなければ sync が削除する。編集したコピーは残す。ハーネスの配置に替えるときは削除する。
- 自前の配置に Worker のペインを書く従来の形（`start_directory: ${AGENT_REPO_ROOT}2` のペイン）も動く。
  - `harness start` は、配置が指定する番号の clone だけを用意し、書かれたペインをそのとおりに開く。`min_workers` は適用せず、1 行の案内を出す。
  - 配置から Worker のウィンドウを削除すると、`min_workers` の数で起動する。
  - 配置に書いた Worker のペインは、エージェントが動いていて、cwd が `<名前><番号>` の clone なら、その番号の Worker と数える。`harness workers` はその続きから追加と削除をする。

配置に相対パスを書かない。tmuxp 1.74.0（libtmux 0.61.0・tmux 3.4）で測ると、ペインの start_directory を相対パスで書いた場合はウィンドウの start_directory から解決し、ウィンドウにそれが無ければ読み込みが失敗する。環境変数は session・window・pane のどこでも展開され、実行した場所に依存しない（→
[文書の書き方 / 外部ツールのふるまいには測定の条件を書く](./documentation.md#外部ツールのふるまいには測定の条件を書く)）。

## dashboard のウィンドウ

- `watch` のウィンドウは、エージェントではなく dashboard（`harness watch`）を動かす。このマシンのエージェントのセッション・quota・CLI のバージョン・status ページ・ssh-agent を 1 つの画面に表示する。
- ディレクトリはセッションのディレクトリ（Organizer の clone）で、引数は配置に書かない。画面のセクションごとの設定は `[watch]` にある。
- エージェントを起動しないので、`AGENT_ROLE` を付けず、役割プロンプトも渡さない。
- dashboard を使わないときは、[自前の配置](#自前の配置)からこのウィンドウを削除する。
- clone グループ（pull と dev サーバ）は既定で無効である。
- エージェントが動いている clone では、設定で有効にしても pull を拒否する。
- 動いているのが Organizer だけの clone では、`[watch] pull_allow_roles = ["organizer"]` を書くと pull を許可できる。役割を読めないセッションがあれば、書いても拒否する。

## ブラウザからの操作

`harness start --web` は、セッションに ttyd（ブラウザからターミナルを開くツール）のウィンドウ `web` を追加する。ttyd はそのセッションに attach するので、ブラウザから Codex のペインや dashboard を含む tmux の全体を操作できる。条件は `harness start -h` を参照。

- ウィンドウを閉じるか、セッションを終了すると、ttyd も終了する。
- ttyd は資格情報も URL の引数も使わない。待ち受けは `127.0.0.1` だけである。
- 複数のリポジトリで `--web` を使うときは、`[launch]` の `web_port` をリポジトリごとに変える。
- ポートを別のプロセスが使っていれば、`harness start` は理由を出して止まり、そのプロセスには何もしない。
- ttyd を mise でインストールする必要があるのに mise が無ければ、インストールの方法を出して止まる。
- ttyd のインストールとポートの確認は tmuxp を実行する前に行う。そこで止まっても、途中まで作ったセッションは残らない。
- 別のデバイスから開く経路（`tailscale serve`）は、マシン全体の設定である。手順は agents-harness の docs/dashboard.md の「ブラウザから tmux のセッションを操作する」にある。

# 起動のフラグとモデル

## 役割ごとのフラグ

- 役割プロンプトは `src/agents_harness/prompts/organizer.md` と `src/agents_harness/prompts/worker.md` である。どちらもハーネスが管理するファイルで、ペインごとに起動時の system prompt に追加する。指定しているのは設定のキーだけなので、リポジトリごとに書き換える値は無い。
- ペインの起動に追加する引数は `[launch]` の `organizer_flags` と `worker_flags` である。モデルや思考の深さのように役割で変えるものはここに書き、配置には書かない。
- 既定値の定義はコードにある（→ [キーと既定値](./configuration.md#キーと既定値)）。
- 値の中の `${AGENT_REPO_NAME}` は `harness start` が置き換える。

## Organizer の advisor

- Organizer のモデルが Fable（フラグの `--model` が `fable` か、`claude-fable-` で始まる id）のときは、`harness start` と `harness restart` が、Organizer の claude のフラグの末尾に `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'` を追加し、そのペインは advisor を使わない。Fable の main が受け付ける advisor は Fable だけで、ユーザの settings の `advisorModel` が Fable を指していると、Fable の main と Fable の advisor の組み合わせになるためである。
- Worker のフラグには追加しない。
- フラグが自分の `--settings` を持つときは追加しない（2 つ目の `--settings` は 1 つ目を置き換える）。その `--settings` の `env` に同じ値を書く。
- 次の `harness start` と再起動から適用される。

## Worker ごとのモデルと effort

claude の Worker のモデルと effort は、番号が奇数の Worker と偶数の Worker で別のペア（プロファイル）にできる。Codex の Worker は対象でない。

- キーは `[launch]` の `worker_odd_model`・`worker_odd_effort`・`worker_even_model`・`worker_even_effort`。既定は空で、書かなければ `worker_flags` のままになる。
- プロファイルが持つのはモデルと effort だけである。ほかのフラグは Worker ごとに指定できない。
- プロファイルを書くと、次の起動と再起動で、`worker_flags` の `--model` と `--effort` を置き換える: `harness start`、`harness workers add` と `open`、Organizer が実行する Worker のペインの再起動（`--resume` を含む）、`harness watch` の自動の再起動。
- Worker が自分のペインを再起動するときは、プロファイルを適用しない。
- 適用する値は、その時点で Organizer の clone に commit されている値である。動いているプロセスが起動のときに読んだ値ではない。
- 設定に commit していない変更があるとき、argv のフラグを使い回す再起動は argv のままにする。

## 動いている Worker のモデルを変える

動いている Worker のモデルと effort は、Organizer が `harness workers set` で、ペインを再起動せずに変える。引数、止まる条件、終了コードは `harness workers -h` を参照。

- 変えた値は、そのセッションだけに適用される。ユーザの設定（`~/.claude/settings.json`）は書き換えない。
- `/model <名前>` と `/effort <段階>` をペインに入力しない。ユーザの設定を書き換えて、新しいセッションの既定が変わる。
- ペインが小さくて画面を読めないときは、何も選ばずに画面を閉じ、ペインの大きさを出して終了コード 1 で終わる。Organizer は `tmux resize-pane -Z -t <ペイン>` で広げて同じコマンドをもう一度実行し、終わったら同じ `resize-pane` で戻す。
- 画面が閉じたと確認できないときは（`restart --closed` が適用するときも）終了コード 1 で終わる。画面を見て閉じるまで、そのペインには何も入力しない。
- 変えた値は、次のペインの再起動、`--resume` の再起動、`--closed` で、設定のプロファイルに戻る。`--closed` が `/clear` を送るときは、`/clear` の後に設定のプロファイルを適用する。
- 各 Worker がどのプロファイルで動いているかは、`harness workers list` が、設定のペアと直近のリクエストの値を並べて表示する。
- 測った条件と理由は agents-harness の docs/decisions/restart.md の「Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ」にある。

# Worker の数

Organizer が `harness workers` で Worker の数を決め、必要な数だけを起動する。`harness workers` が扱うのは clone と tmux の操作だけで、Issue の割り当てと検証は Organizer が行う。引数と止まる条件は `harness workers -h` を参照。

- 最小は `[launch]` の `min_workers`、最大は `max_workers`。`add` は最大を超えるとき、`remove` は最小を下回るときに止まる。
- `add` は、2 以上で最小の空き番号の clone に Worker を起動する。clone が無ければ origin から作る。既にある clone は pull も作り直しもしない。
- Codex の Worker は `harness workers add --agent codex` で追加する。`min_workers` で開く Worker は claude である。配置に書く従来の形（[Codex のペイン](#codex-のペイン)）も動く。
- `add` の起動の行は、commit した設定の `[launch]` の `worker_flags`（`--agent codex` は `codex_worker_flags`）から作る。配置のファイルは読まないので、許可された `add` が、配置の書き換えで任意のコマンドを実行することはない。
- `add` と `remove` は、次のときに止まる（`--check` でも）。
  - 実行した側が Organizer でない。出力には、`workers` の `add` と `remove` を実行できるのは Organizer のペインだけだと出る。
  - `TMUX` のサーバの pid が違う。
  - 実行した側のエージェントがそのペインの中に居ない。
  - 設定が HEAD と違う。
- `list` は、Organizer でなくても実行できる。

クラウドのセッションの Worker:

- Worker は、claude.ai のクラウドのセッションでも動かせる。数の上限は `[launch]` の `max_cloud_workers`（既定 0）で、0 のときは 1 つも起動せず、`list` の出力も変わらない。`min_workers` と `max_workers` はこのマシンの Worker だけを数え、クラウドの Worker とは互いに数に入れない。
- 追加は `harness workers add --cloud`。クラウドのセッションを 1 つ起動し（model は sonnet）、このマシンに記録する。最初の文はハーネスが持つ文で、役割プロンプトを読んで割り当てを待つように指示する。名前は `cloud-1` の形で、clone の番号とは別である。
- `add --cloud` が要るのは、claude.ai のログイン・GitHub の origin・PR の形（`[tasks] flow`）である。`--check` は、条件を確認して、何をするかと最初の文を表示するだけで、起動しない。
- `claude` が失敗したとき、View のアドレスを出さなかったときは、記録せず、`claude` の出力を表示する。
- 削除は `harness workers remove --worker cloud-1`。このマシンの記録を消すだけで、セッションは残る。セッションの一覧・archive・削除のコマンドは見つかっていないので、人が表示されたアドレスをブラウザで開いて行う。
- `harness tasks` の割り当て・差し戻し・受け入れ、dashboard の行、`harness start` は、クラウドの Worker を扱わない。`[phase]` の `worker_add` と `worker_remove` は実行しない。

クラウドのセッションの Worker:

- Worker は、claude.ai のクラウドのセッションでも動かせる。数の上限は `[launch]` の `max_cloud_workers`（既定 0）で、0 のときは 1 つも起動せず、`list` の出力も変わらない。`min_workers` と `max_workers` はこのマシンの Worker だけを数え、クラウドの Worker とは互いに数に入れない。
- 追加は `harness workers add --cloud`。クラウドのセッションを 1 つ起動し（model は sonnet）、このマシンに記録する。最初の文はハーネスが持つ文で、役割プロンプトを読んで割り当てを待つように指示する。名前は `cloud-1` の形で、clone の番号とは別である。
- `add --cloud` が要るのは、claude.ai のログイン・GitHub の origin・PR の形（`[tasks] flow`）である。`--check` は、条件を確認して、何をするかと最初の文を表示するだけで、起動しない。
- `claude` が失敗したとき、View のアドレスを出さなかったときは、記録せず、`claude` の出力を表示する。
- 削除は `harness workers remove --worker cloud-1`。このマシンの記録を消すだけで、セッションは残る。セッションの一覧・archive・削除のコマンドは見つかっていないので、人が表示されたアドレスをブラウザで開いて行う。
- `harness tasks` の割り当て・差し戻し・受け入れ、dashboard の行、`harness start` は、クラウドの Worker を扱わない。`[phase]` の `worker_add` と `worker_remove` は実行しない。

Worker と数えるペイン:

- `add` と `start` が付けるペインのオプション `@agents-harness-worker` を持つペイン。エージェントが終了してシェルだけが残ったペインも数える。
- オプションの無いペインのうち、エージェントが動いていて、cwd が Organizer の clone の隣の `<名前><番号>` であるペイン。
- オプションもエージェントも無いペインは、シェルのディレクトリが Worker の clone でも数えない。
- `workers` の全部のサブコマンド、`restart --worker <番号>`、`stop`、`start` は、この数え方を使う。

`restart --worker <番号>` は、次のときに止まる。

- その番号のペインが 1 つでない。ペインの id を並べて出すので、`--pane` で指定する。
- オプションを持つペインのエージェントが、Worker の clone の外で作業している。作業している場所を出す。意図して再起動するときは `--pane` を使う。

ペインの配置:

- 1 つのウィンドウに置く Worker のペインは 4 つまでで、5 つ目からは `workers-2` 以降のウィンドウに置く。
- 追加と削除の後は、ウィンドウの中のペインを同じ幅に並べ直す。

`remove` は、作業を失わないように、次のときに止まる。

- エージェントが busy か waiting。
- claude のエージェントの状態を読めない。
- clone に commit していない変更がある。
- clone に、どの remote にも無い commit がある。

エージェントの無いペインと、状態を読めない Codex のエージェントには、clone の条件だけを適用する。`--force` は無い。

- Worker がまだ Issue を持っているかは、ハーネスには分からないので、Organizer が確認する。
- Issue を閉じた時点の Worker は、報告を終えて idle で、clone の変更も push 済みなので、削除できる。再起動した Worker であることは、削除する理由にならない。
- Organizer は、Issue を閉じたときに、渡す Issue が無く、数が最小を超えていれば `remove` を実行し、そうでなければ `restart --worker N --closed` を実行する。両方は実行しない。
- clone は削除しない。他の clone のワーキングツリーと commit も書き換えない。

# セッションの停止

`harness stop` は `harness start` の逆の操作で、エージェントを終了させてから、そのリポジトリの tmux のセッション全体を閉じる。引数、止まる条件、終了の手順は `harness stop -h` を参照。

- 実行できるのは、ターミナルと Organizer のペインである。Worker のペインからは実行できない。
- 止まる条件は `harness workers remove` と同じ判定である。`--force` はこの条件を越える。変更は clone に残る。
- 終了しないエージェントがあれば、何も kill せず、セッションを残す。
- 終了の入力に `/exit` は使わない。送っていない入力に繋がって、1 つのメッセージとして送られるためである。
- clone は削除しない。

# セッションの再起動

セッションを再起動するとき（ハーネスをバージョンアップした後など）は、そのセッション自身が `harness restart` を実行する。モードと引数は `harness restart -h` を参照。

自分のペインの再起動の引数:

- `--new` も `--resume` も、動いているエージェントの argv のフラグを使い回し、`[launch]` を読み直さない（下の 2 つの場合を除く）。読み直すと、エージェントが自分の clone の設定に権限の確認を外すフラグを書いて、確認なしに自分を再起動できるためである。
- そのため `organizer_flags` の変更が適用されるのは、次に `harness start` で起動するとき、手動で起動するとき、`--from-config` を付けて再起動するときである。
- 読み直す場合の 1 つは `--from-config` を付けたとき（→ [設定のフラグで再起動する](#設定のフラグで再起動する)）。
- もう 1 つは、使い回すフラグが 1 つも無いペイン（ユーザが `harness start` の行を使わずに手動で起動したもの）である。そのときだけ、`harness start` と同じ `[launch]` の役割ごとのフラグから作り、`${AGENT_REPO_NAME}` は Organizer の clone の名前で置き換える。
  - 読むのは実行した側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない変更があれば、`--check` でも理由を出して止まる。設定にフラグを書いてすぐに自分を再起動できないようにするためである。設定を commit してから実行すれば、変えたフラグは履歴に残り、Organizer のレビューを通る。
  - 手動で起動したペインには `AGENT_ROLE` が無いので、役割を `--role <organizer|worker>` で指定する。`--role` と `AGENT_ROLE` の両方があって食い違えば止まる。

担当が作業中の Worker の clone を新しい会話で再起動するとき（`--new` とペインを再起動する `--closed`。自分のペインでも、Organizer が実行するときでも）:

- 起動の行の最後の位置引数に最初の入力を渡し、新しいセッションが入力なしで着手するようにする。SessionStart のフックが context に入れる担当の文だけでは、ターンが始まらないためである。
- 入力は担当の記録から作る。clone の名前と Issue を言い、割り当て（差し戻しの後は差し戻しも）の内容を `harness tasks brief` で読ませる。内容を読めないときは、担当の Issue を読む。
- 入力に、メッセージの id・本文・着手条件・差し戻しの理由は入れない。
- `--resume`（会話が続く）と、担当が無いか報告済みか終了の clone には付けない。
- Codex には、何もしない最初の入力の代わりに渡す（agents-harness の docs/decisions/restart.md の「作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す」）。

役割の無いセッションが、tmux のペインの中の Worker の clone（か、隣に Worker の clone を持つ Organizer の clone）で動いているとき:

- `hook session-start` が、セッションの開始時に直し方を表示する（`[advisory] role_notice` で無効にできる）。
- Organizer の clone では `harness restart --role organizer --resume --from-config` を実行する。
- Worker の clone では、Organizer に `harness restart --worker <番号> --resume --from-config` を実行してもらう。
- どちらも会話を続ける。ユーザに伝えて了承を得てから実行する。
- Codex には SessionStart のフックの設定が無いので、この知らせは届かない。

再起動の実行:

- 終了と起動は tmux サーバに任せ、2 秒後に行う。
- 役割プロンプトは、起動し直すシェルが読むので、sync で届いた新しい内容になる。
- バックグラウンドで実行中の処理（Monitor・バックグラウンドの Bash）も停止する。

## バージョンアップの後の再起動

- バージョンアップの後は、`src/agents_harness/bin/bootstrap restart --resume` の形で実行する。セッションの PATH に、バージョンアップの前の実行ファイルが残るためである。bootstrap は conf.d の固定したバージョンを起動する。
- 名前で実行した `harness` が固定したバージョンと違えば、サブコマンド（`hook`・`version`・`--version`・`--help` を除く）を同じ引数でその clone の bootstrap に引き継ぎ、stderr に 1 行出す。
- ハーネスのリポジトリでは、動いている実行ファイルがその clone の `target/` の下のビルドでなければ引き継ぐ。
- 引き継げないときは、そのまま続ける。派生リポジトリの `restart` と `workers` は、固定したバージョンと違えば、bootstrap の形を出して止まる。
- 引き継ぎの無い古い実行ファイルが PATH に残っている間は、引き継がれない。上の形で実行するか、セッションを再起動する。点検の T17 が、PATH の `harness` が固定したバージョンと違うことを注に出す。

## 設定のフラグで再起動する

動いているエージェントの argv のフラグが誤っているか足りないペイン（手動で入力した行の誤りや、省略形の値）は、`--resume` か `--new` に `--from-config` を付けて直す。

- argv のフラグを使わず、commit した設定の `[launch]`（役割に応じて `organizer_flags`・`worker_flags`・Codex の `codex_*_flags`）から作る。
- 会話は続けられる。`--resume` の id は、argv の値ではなく、ハーネスが読んだ id の全体を使う。
- 自分のペインと、Organizer が `--pane` か `--worker` で指定した Worker のペインに使える。Worker は自分のペインに使えない。
- 設定のファイルが HEAD と違えば、`--check` でも止まる。
- `--check` は、使わないフラグと、作った行を出す。
- 手動で起動したペインは、`--role <organizer|worker>` で役割を指定する（`--resume` とも `--new` とも併用できる）。
- `--from-config` を付けないときのふるまいは変わらない。

## 再起動できないペイン

- ペインの起動コマンドに `claude` か `codex` を起動する行がある（`zsh -ic "claude …; exec zsh"` の形）ときは、理由を出して止まる。コマンドを指定しない `respawn-pane` はペインの起動コマンドをもう一度実行するので、再起動すると `AGENT_ROLE` の無いエージェントが起動し、入力した起動の行がその入力欄に残るためである。
  - ペインを対話シェルで起動し直し（`tmux respawn-pane -k -t <ペイン id> <シェル>`）、`--check` が出す起動の行を実行する。
  - 起動コマンドが無いペイン（`harness start` の配置）、シェルだけのペイン、シェルで終わるラッパー（`env FOO=1 zsh`）は再起動できる。
  - 測定と理由は agents-harness の docs/decisions/restart.md の「起動コマンドにエージェントを起動する行を持つペインは再起動しない」にある。
- `TMUX_PANE` が無いペインでは、理由を出して止まる。
- `AGENT_ROLE` が無く、`--role` も指定しないときは、止まる。手動で claude を起動するときは、`--check` が出す起動の行をそのまま実行すると、`harness start` と同じ形になる。
- `--resume` は、会話の id（`CLAUDE_CODE_SESSION_ID`。Codex のペインは `CODEX_THREAD_ID`）が無いと止まる。
- restart は、`TMUX_PANE` のペイン id が指すサーバとペインを確認する。次のときは理由を出して止まる（自分のペイン・`--pane`・`--worker`・`--closed` の全部で、`--check` でも）。
  - `TMUX` のソケットで接続できるサーバが、このセッションを起動した tmux サーバ（`TMUX` の 2 番目のフィールドの pid）と違う。
  - tmux が答えない（Codex の sandbox のように tmux に接続できない場合を含む）。
  - 見つけたエージェント（Claude も Codex も）が、`TMUX_PANE` のペインのシェルの下に居ないか、ペインを読めない。
- `restart --status` と SessionStart の知らせも、サーバとペインの 2 つを確認する。SessionStart の知らせは、確認に通らなければ何も出さない。
- 直すには、`TMUX` をこのセッションを起動したサーバのソケットに合わせる。ハーネスは、`-S` でサーバを指定し直して続けることはしない。どのサーバを指すかは Organizer とユーザが決める。Worker は、出力の指示に従って Organizer に頼む。
- 点検（T16）、SessionStart の知らせ、`harness start` は、restart を実行する前にも、同じ食い違いを知らせる。点検は注つきの pass で終了コードを変えず、`harness start` は知らせて続ける。

## 再起動したことの確認

再起動するまでの 2 秒の間の応答は、会話の記録に残らないことがある。そのため restart は、再起動したことをそのペインに記録する（`--check` のときと、tmux が受け付けなかったときは書かない）。

- 記録はそのペインだけに付き、ペインか tmux サーバが消えると消える。
- セッションが再起動されたと判定するのは、このペインのエージェントが起動した時刻が記録の実行時刻に合い、`--resume` なら会話の id が記録の前のセッション id と同じときだけである。
- 再起動された側は、次の 2 つで確認する。
  - SessionStart の知らせ。判定できるときだけ、「このセッションは harness restart --resume で再起動された」に時刻・前のセッション id・ディレクトリを添えた 1 行が入る。
  - `harness restart --status`。同じ判定をいつでも出す（判定できれば 0、できなければ理由を出して 1）。コンパクションで知らせが会話から消えた後と、SessionStart の知らせが無い Codex のセッションでは、これだけで確認する。[確認なしで実行できるサブコマンド](#確認なしで実行できるサブコマンド)の許可の規則（`restart:*`）で、確認なしに実行できる。
- notify_when_idle の予約は古いプロセスに付き、新しいプロセスの起動を知らせない。自分で再起動した Worker も、`harness watch` が再起動した Worker（`[watch] sessions_auto_restart`）も、ListAgents の起動時刻を見て確認する。

# Organizer による Worker の再起動

Worker が guard（固定したバージョンを起動できない clone で `install` 以外を止める）や auto mode の分類器に止められて、自分で restart を実行できないときは、Organizer がそのペインを再起動する。Worker のセッションに許可や設定を追加させない。

- Organizer は、`--worker` か `--pane` で Worker のペインを指定する（指定の方法は `harness restart -h`）。自分のペインを指定したときは、自分を再起動する。
- 対象の役割は、`--worker N` なら worker に決まり、対象に `AGENT_ROLE` が無くても（手動で起動したペインでも）再起動できる。`--pane <id>` では `--role` の値か対象の `AGENT_ROLE` で決まり、どちらも無ければ止まる。
- 実行した側が Organizer かは、実行した側の `AGENT_ROLE` だけで判定する。手動で起動した Organizer は、先に `--role organizer` で自分を再起動してから Worker を指定する。
- `--resume` は、対象のエージェントが動いているフラグを使い回す。claude の Worker には、番号のプロファイル（→ [Worker ごとのモデルと effort](#worker-ごとのモデルと-effort)）を適用する。
- 使い回すフラグが 1 つも無いペインは、`--resume` でも、実行した側（Organizer）の clone の commit した `[launch]` から作る。
- `--new` と `--closed` は、実行した側（Organizer）の clone の `[launch]` の `worker_flags`（Codex は `codex_worker_flags`）から作る。`worker_flags` の変更は、タスクの完了ごとの再起動で適用される。
  - 読むのは設定のファイルが HEAD と同じときだけである。読めない設定と型の合わない値は、既定値にせず止まる。
  - `--check` と実行時の出力の「フラグ:」の行は、フラグの出どころと、使わないフラグを出す。
  - ユーザが設定に無いフラグを手動で付けて起動した Worker のペインも、設定のフラグに置き換わる。手動で付けたフラグを残すには、`--resume` で再起動するか、そのフラグを設定に書く。
- 読む設定は Organizer の clone のもので、Worker は他の clone を書き換えず、実行できるのは `AGENT_ROLE` が organizer のペインだけである。そのため、設定にフラグを書いて自分を確認なしに再起動する形にはならない。
- Codex の Worker のペインも対象にできる。
- 会話の id を取得できないとき（Codex では、同じ cwd で別のターミナルが動いている場合を含む）は、`--resume` は止まり、`--new` を案内する。
- 次のときは、`--check` でも理由を出して止まる。
  - 実行した側が Organizer でない。
  - 実行した側の `TMUX` のソケットの先が、実行した側を起動したサーバと違う。実行した側のエージェントが、そのペインの中に居ない。tmux が答えず状態を確認できない。
  - 対象のペインが無いか、別の tmux セッションにある。
  - 対象のエージェントが 1 つに決まらない。対象の役割が worker でない（Organizer のペインを含む）か、決まらない。対象の `TMUX_PANE` が指定したペインと違う。
  - 対象のディレクトリが同じリポジトリの clone でないか、役割プロンプトが無い。
  - `--resume` で会話の id を取得できない。
  - `[launch]` から作るのに、設定に commit していない変更がある。
- 実行した側は終了しないので、対象のペインは遅らせずに（0 秒で）再起動する。
- 再起動した Worker の `--status` と SessionStart の知らせは、「organizer のペイン（ペイン id・セッション id）から harness restart --resume で再起動された」と出す。

# Worker のペインを開き直す

全部のセッションが終了した後、担当の途中の Worker のペインは、Organizer のペインから `harness workers open --worker <番号> (--resume [<会話の id>] | --new)` で開き直す。引数と止まる条件は `harness workers -h` を参照。

- `open` は、既にある clone のペインだけを開く。数、ディレクトリ、起動の行、信頼の画面の確認は `add` と同じ処理である。
- 会話を続けるか新しくするかは、実行する側が `--resume` か `--new` で選ぶ。既定は無い。最後の操作が事故の原因だった会話は `--new` で開く。
- Codex の Worker は `--new` だけである。
- clone のパスを前に別のリポジトリが使っていたとき、id を指定しない `--resume` は、このリポジトリの記録にある会話だけを選ぶ。
  無いときは開かずに候補を並べる（→ [clone を移したときの記録](./multi-agent.md#clone-を移したときの記録)）。

# 担当が終わった Worker

Organizer は、Issue を閉じたら、担当していた Worker のペインに `harness restart --worker N --closed` を実行する。差し戻しは閉じる前に行うので、閉じるまでは会話を残す。差し戻したときは、前の作業の文脈がある方がよい。

- 読むのは実行した側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない変更、読めない設定、型の合わない値は、既定値にせず、`--check` でも止まる。
- 自分のペインを指定したときと、指定したペインが無いときも止まる（後者は `none` でも止まる）。
- ペインを再起動するときのフラグは、`--new` と同じく実行した側の `[launch]` から作る。起動し直すのは Worker のペインなので、自分のペインで `[launch]` を読み直さない理由（[セッションの再起動](#セッションの再起動)）には当たらない。
- ペインを再起動すると（`restart` と Codex のペイン）、Worker の名前（会話の id の先頭 8 桁を含む）が変わり、バックグラウンドで実行中の処理（Monitor・バックグラウンドの Bash）も停止する。
- `/clear` は同じプロセスが続くので、どちらも起きない。
- 閉じた時点の Worker には進行中の作業が無い。次の割り当ては、ListAgents で名前を確認してから送る。

## 会話の切り替えと再起動

`--closed` の動作は、`[harness]` の `worker_on_close` が決める。値は `auto`（既定）・`clear`・`restart`・`none` で、それぞれの動作は `harness restart -h` を参照。設定を読んで分岐するのは restart なので、Organizer は設定によらず同じコマンドを実行する。

- `clear` と `/clear` を送る `auto` では、同じプロセスが続き、会話の id だけが新しくなる。
- ペインを再起動するとき（`restart`、ペインを再起動する `auto`、Codex のペイン）の止まる条件は、`--new` と同じである。`auto` で claude のペインを再起動するときは、下の 5 つの条件も要る。
- 以前のキー `restart_worker_on_close` は、`worker_on_close` が書かれていないときだけ読む（true は `restart`、false は `none`）。
- 既定値の定義はコードにある（→ [キーと既定値](./configuration.md#キーと既定値)）。

`auto` の判定:

- 「遅れている」と判定するのは、セッションを起動したときのバージョンが、`<コマンド> --version` が返すインストール済みのバージョンより古いときだけである（`harness watch` の自動の再起動と同じ判定）。
- どちらかを読めないとき、インストール済みより新しいとき、順序を決められないときは、遅れていると判定せず、`/clear` を送る。
- `--check` は、比べた 2 つのバージョンと、選んだ理由を出す。

claude のペインに `/clear` を送るのと、`auto` でペインを再起動するのは、次が全部そろったときだけである。

- 担当が終了している（`tasks accept` か `tasks withdraw` の後）。
- セッションが idle。
- 入力欄に入力した文字が無い。
- そのセッション宛ての保留のメッセージが無い。
- ペインがコピーモードでなく、直近 10 秒にキーが押されていない。

そろわなければ、何も送らず、再起動もせず、理由を出して終了コード 1 で終わる。条件が直ってから、もう一度実行する。値が同じならバージョンによって実行できる時点が変わらないように、`auto` の再起動にも同じ条件を適用する。`restart` を明示した設定は、この条件を見ない。

`/clear` を送った後:

- 会話の id が変わるまで（6 秒まで）確認する。
- `harness sessions`・`harness message`・`harness tasks` は、約 1 秒で新しい会話を読む。
- 前の identifier 宛てのメッセージは、送り手に断られる（保留にならない）。
- 前の会話の id を含む `tmp/claude-<8 桁>-*/` は、持ち主が終了したものとして扱う。

Codex のペインは、`auto` でも `clear` でも、上の条件を確認せずに、`--new` と同じくペインを再起動する（バージョンは読まない）。CLI のバージョンが遅れた Codex のセッションは、`harness watch` の自動の再起動（`[watch] sessions_auto_restart`）でも再起動される。

## 作業用のディレクトリの削除

担当が終わった Worker の clone の作業用のディレクトリ（`tmp/claude-<8 桁>-*/`）は、`harness tmp-clean --worker <番号>` で削除する（`--check` は削除するものを出すだけ）。

- 削除するのは、名前の 8 桁が、今動いているどの会話の id の先頭 8 桁とも違うディレクトリである。`/clear` の後はプロセスが生きたまま会話の id が変わるので、プロセスの生死ではなく会話の id で判定する。
- 対象は、担当が終了した（`tasks accept` か `tasks withdraw` を済ませた）clone だけである。担当が作業中・差し戻し・報告済みの clone と、担当の記録が無い clone は、異常終了の後の復旧に使うので削除しない。
- git が追跡するファイルを含むディレクトリ、`claude-` で始まらない名前、symlink、Organizer の clone は削除しない。
- 会話の id か、セッションの記録を読めないときは、何も削除しない。記録を読めないと判定する条件は、`harness tmp-owners -h` にある。
- `[harness] worker_tmp_clean` を false にすると削除しない。
- `restart --worker <番号>` の `--new` とペインを再起動する `--closed` は、ペインを tmux に渡した後に同じ処理を実行する。`/clear` を送る `--closed` は、会話の id が変わった後に実行する。
- Codex のセッションが作ったディレクトリも、会話の id が動いているどれとも違えば削除する。
- 理由と測った条件は agents-harness の docs/decisions/tmp-clean.md の「担当が終わった Worker の作業用のディレクトリは破棄する」にある。

# セッションの開始時のバージョンアップ

PR の形（`[tasks] flow` の既定）:

- どの clone も、セッションの開始時に自動ではバージョンアップしない。新しい Release があることを知らせるだけで、commit を作らない。
- Organizer が、担当を受け入れた後に確認し、branch で `sync --to <tag>` を実行して PR を出し、自分で merge する（手順は Organizer の役割プロンプト）。
- Worker の clone は、次の担当の始めの `git pull --ff-only` で受け取る。Worker は `sync --to` を実行しない。
- 理由は agents-harness の docs/decisions/sync.md の「PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む」にある。

push の形:

- Claude のセッションの開始時に、ハーネスのバージョンが最新の Release へ自動でバージョンアップされる。
- 各 clone のセッションの開始時のフック（`session-start-tools`）は、ハーネスが書き換えるファイルに未 commit の変更が無ければ、`sync --to <最新>` を実行し、変わったファイルだけを commit する（push はしない）。
- `[harness] auto_update`（既定 true）が false なら、固定を上げずに知らせる。
- 上げないときの知らせは、新しい Release があること、上げない理由、すること（`harness sync --to <最新>`・pull）を示す。
- 上げたときの知らせは、新旧のバージョンと commit を示す。seed が古いときは `template apply` も挙げる（自動のバージョンアップは seed を書かない）。
- バージョンアップしたセッションは、前のバージョンの `harness` で動いているので、知らせのとおりに自分で `src/agents_harness/bin/bootstrap restart --resume` を実行し、Organizer は全部の Worker の再起動を確認する（→ [再起動したことの確認](#再起動したことの確認)。この形で実行する理由は [バージョンアップの後の再起動](#バージョンアップの後の再起動)）。
- commit は commit 前のチェックを通すので、チェックに時間のかかるリポジトリでは、新しい Release の後の最初のセッションの開始がその分待つ。
- 設計は agents-harness の docs/distribution.md の「バージョンアップ」の「最新への自動のバージョンアップ」にある。

commit できないとき:

- commit できなければ、バージョンアップをステージを含めて元に戻し、理由の全文を git-dir の agents-harness-auto-update.log に残す。
- 同じ固定から同じ最新へのバージョンアップは、次のセッションでは自動で試さず、知らせるだけにする。別の最新か別の固定になれば、また試す。
- 手動でバージョンアップするときは、`harness sync --to <tag>` を実行し、「次にすること」が `template apply` を挙げていれば実行してから commit する。commit 前のチェックが失敗するときは、表示された内容を直す。
- 元に戻せないとき（`.git/index.lock` があるなど）は、ファイルをステージしたまま残す。次のセッションの開始時に、そのファイルがまだ未 commit なら知らせる。原因を取り除いたら、`src/agents_harness/bin/bootstrap sync` を実行して「次にすること」に従う。

`harness start` が全部のペインを同時に起動すると、各 clone が同じ内容のバージョンアップの commit を別々に作る。push しないので origin では競合しないが、履歴が分かれるので `git merge --ff-only` と `git pull --ff-only` は失敗する。そのときは既定のブランチに rebase する。先に既定のブランチに入った同じ内容の commit と重なる自分の commit は、git が取り除く（git 2.43.0 で確認）。

# 確認なしで実行できるサブコマンド

Claude Code の auto mode の分類器は、セッションが tmux で自分を操作することや、`install` と `sync --to` を止めることがある。

- restart を含む agents-harness のサブコマンドを許可する規則は、sync が `.claude/settings.json` の `permissions.allow` に追加する。
- 後のバージョンが配布をやめた規則は、sync が削除せず残る。改名前の名前と以前の bootstrap のパスの規則だけは、sync が削除する（→
  [ファイルの配置 / 一部のキーをマージするファイル](./layout.md#一部のキーをマージするファイル)）。
- 許可するサブコマンドの一覧の定義は、ハーネスに同梱した `src/agents_harness/wiring/claude-settings.json` にある。
- `harness workers` の規則は、サブコマンド全体で 1 つ（`harness workers:*`）である。理由は agents-harness の docs/decisions/restart.md の「Worker の数は設定の最小と最大の範囲で harness workers が足し引きする」にある。
- リポジトリの設定が指定するコマンドやコードを実行するサブコマンド（check・guard-cases）は、一覧に含めない。エージェントが設定に任意のコマンドを書いて、確認なしに実行できるためである。git の操作の許可も含めない。
- 規則はコマンドの文字列の前方一致なので、`harness restart --resume` か、bootstrap をパスで指定する形で実行する。バージョンアップの後は後者にする。
  - bootstrap はリポジトリのルートからの相対パス（`.agents/harness/bin/bootstrap restart --resume`）で指定する。絶対パスで指定した形は規則にマッチしない。
  - ハーネスのリポジトリの規則は、bootstrap のパスをこのリポジトリのディレクトリにした同じ一覧である。
- 手動で追加してあった規則は残る（sync は和集合でマージする）。

# Codex のペイン

Codex のペインも起動できる。以下の Codex の実測のうち、ほかに条件を書いていないものは、codex-cli 0.157.1・tmux 3.4・2026-09-27 のものである。

## Codex の起動

起動するのは Worker のペインだけにする。

- Organizer の役割プロンプトは、Worker を `ListAgents` で探し、バージョンアップや再起動の後は起動時刻を `ListAgents` で読む。Codex は `ListAgents` を持たない。
- Codex の Worker は `ListAgents` の一覧に載らないので（セッション名のフックも動かない）、指示と報告は `harness message` で送る（→ [複数のエージェントで作業する / Codex とのメッセージ](./multi-agent.md#codex-とのメッセージ)）。
- コードは Codex の Organizer を止めないので、配置を書く側が守る。配置が Codex の Organizer を持つ場合の引数は `codex_organizer_flags` に書く。

配置に書く行は `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <役割プロンプト>)"` である。

- `codex update` を先に実行する。ネットワークに接続できないときは失敗し、`&&` でつないでいるので codex は起動しないと見込む（測っていない）。
- `AGENT_ROLE` は 2 つ目の codex の前に置く。シェルの前置きは 1 つのコマンドにだけ適用される。
- 役割プロンプトは `-c developer_instructions` で渡す。claude の `--append-system-prompt` に相当する設定のキーである。
- Codex に追加する引数は `[launch]` の `codex_organizer_flags` と `codex_worker_flags` で、claude のフラグとは別に書く。既定は空で、モデルと sandbox はユーザの Codex の設定に従う。

Codex の最初のプロンプト:

- ハーネスが作る新しい会話の起動の行（`harness workers add --agent codex`・`restart --new`・`--closed`・dashboard の新規）は、最後の位置引数に最初のプロンプトを渡す。内容は、ツールを使わず、何もせずに、次の指示を待つ、である。
- Codex は最初のターンまで rollout を作らず、`harness sessions` に載らないので、`harness message send` は、宛先に合う動いている対話のセッションが無いと出して止まる。
- 最初のターンを実行すると rollout ができ、ターンの後は idle で載る。載るまでには、最初のターンの時間（モデルの呼び出し 1 回）と、信頼の画面にユーザか Organizer が答えるまでの時間がかかる。載る前に `message send` が止まったら、少し待ってもう一度実行する。
- 会話を続ける行（`resume <会話の id>`）は、rollout があるので渡さない。
- 配置に書いた Codex のペインの行は、ハーネスが作る行でないので、プロンプトを渡さない。
- `harness start` が `min_workers` の数だけ開く Worker は Claude だけである。
- 理由は agents-harness の docs/decisions/restart.md の「新しく始める Codex には最初のプロンプトを渡す」にある。

## Codex の信頼の画面

- Codex のフックは、clone ごとにユーザが信頼するまで動かない。信頼はユーザの Codex の設定に書かれ、ハーネスは書かない。
- `.agents/hooks.json` が変わるバージョンアップの後は、Codex は「Hooks need review」と信頼し直しを求める。信頼し直すまで、Codex の送り箱は届かず、保留の通知も届かない。届くのは、idle の宛先への `send` が入力する通知だけである。
- 信頼されていない clone で新しい会話を始める Codex は、最初のプロンプトの前に 2 つの画面で止まる。フォルダの信頼（`Trust this folder?`）と、フックの信頼（`Hooks need review`）である。
- `harness workers add --agent codex` と `open`、Organizer が実行する `restart --worker <番号>` の `--new` とペインを再起動する `--closed` は、起動の後にペインの画面を最大 45 秒読み、どちらかの画面で止まったことをペイン id と画面の名前と一緒に出力に出す。最初のプロンプトが実行されたときは、通ったと出す。終了コードは変えない。
- ハーネスは画面に答えず、信頼も書かない。ハーネスが作った Worker の clone では、Organizer が、ユーザの承認を得てから画面に答える。手順は Organizer の役割プロンプトの「Codex の信頼の画面」にある。
- 理由と測った条件は agents-harness の docs/decisions/restart.md の「新しく始める Codex が信頼の画面で止まったことを workers add と restart が出力に出す」にある。

## Codex の再起動

- `harness restart` は Codex のペインでも動く。親を辿って最初に見つかる claude か codex を、そのペインのエージェントとする。
- 共有の daemon も「codex」の名前を持つので、見つけた codex がこのペインのシェルの子孫でなければ止まる。
- フラグは codex の argv から使い回し、役割プロンプト（`-c developer_instructions=…`）、resume の指定、位置引数を外す。起動の行は配置と同じ形で、会話を続けるときは後ろに `resume <会話の id>` を付ける。再起動の記録も同じように書く。
- Codex の sandbox の中からは実行できない。sandbox の中で実行すると、理由を出して止まる。sandbox の外で実行する（承認を求めて外で実行する）。
- Codex には SessionStart の知らせが無いので、再起動されたかは `restart --status` で確認する。
