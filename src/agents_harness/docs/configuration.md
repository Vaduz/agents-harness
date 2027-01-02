# 設定

リポジトリ固有の値をハーネスに設定する方法は、この文書で定める。`harness init` が書く設定ファイルには、固有の値が 1 つも書かれていない。
何も書かなくてもハーネスは動くが、固有の値を使う規則は適用されない。

# 設定ファイル

- リポジトリ固有の値は、`.config/agent-harness.toml` にだけ書く。
- ハーネスが読むのは、対象のリポジトリのルートの下のこのファイルである。読む場所は、agents-harness の crates/agents-harness/src/config/mod.rs の 1 か所にある。
- ルートは、cwd と `CLAUDE_PROJECT_DIR` から決まる（→ [ファイルの配置 / コマンドが対象にするリポジトリ](./layout.md#コマンドが対象にするリポジトリ)）。
  決める場所は crates/agents-harness/src/config/repo_root.rs の `find_root` にある。
- ファイルが無いか、読めないか、TOML として壊れているときは、すべて既定値で動き、1 行で知らせる。
- ファイルがあって読めないか壊れているときは、サブコマンドも、実行の前に標準エラー出力へこの 1 行を出す。
  `doctor`（項目 T02）、`start` と `publish-check`（止めて理由を出す）は、自分の出力で知らせる。ファイルが無いときは、サブコマンドの
  実行の前には出さない。
- 値の型が違うキーは既定値で動き、フックと `start` の同じ 1 行と、`doctor` で知らせる。サブコマンドが実行の前に出す行には入らない。
- ファイルが無いことや壊れていることを理由にした deny はしない。
- 設定を消せば規則が緩む形にしない。

# キーと既定値

`.config/agent-harness.toml` に書けるキーと、書かなかったときの値と、キーの意味の定義は、agents-harness の
crates/agents-harness/src/config/defaults.rs の `section_defaults` にある。

- 派生リポジトリでは、自分の設定ファイルのコメントの行がキーと既定値を示す。`harness config get <節>.<キー>` は、適用される値を表示する。
- キーの一覧は、TOML にも文書にもコピーしない。コピーすると、片方だけが古い内容のまま残る。この文書が既定値を書くのは、キーを書くかを決めるのに要る場合だけである。
- フック・チェッカー・点検・init は、同じ一覧を読む。
- TOML に書いたキーが一覧に無ければ、点検はそのキーを「知らないキー」として fail にする。綴りを誤ったキーが、適用されないまま残らないようにするためである。
- 値が表のキー（名前を自由に付ける表）の中の名前は、知らないキーとして扱わない。

# 設定の編集

設定は、ファイルを手動で編集するか、`harness config` で書く。使い方は `harness config -h` にある。

- `harness config`（引数なし）は、ターミナルで、導入のときによく決めるキーを 1 つずつ聞く。キーごとに、現在の値・既定値・意味を表示する。
- 聞くキーの一覧は、agents-harness の crates/agents-harness/src/configure/keys.rs の `ASKED` にある。この文書にはコピーしない。
- `harness config get <節>.<キー>` は、適用される値と、それが設定ファイルに書かれた値か既定値かを表示する。
- `harness config set <節>.<キー> <値>` は、1 つのキーを書く。
- 書くときは、指定したキーの行だけを置き換える・追加する・削除する。ほかの行（コメント・並び・改行）は変えない。
- 書く前に、変わる行を表示する。`--check` を付けると、表示だけをして書かない。
- 書いた結果を読み戻して、指定したキーだけが変わった状態でなければ、何も書かずに止める。
- 知らないキー、型が既定値と違う値、表のキーは、書かずに理由を表示して止める。
- 適用される値と同じ値は書かない。
- 書かれていないキーに既定値を指定しても、行は追加しない。ただし `[language] repository` の行は追加する。
- 書かれているキーを既定値にするときは、その値を書く。ハーネスの既定値が変わっても、指定した値が残る。
- 設定の単位 `config` を断った clone では、書かれているキーを既定値にすると、行を削除する。この clone では、既定値を書いた行を点検が `defect` にするためである。
- 標準入力がターミナルでないときの `harness config`（引数なし）は、何も聞かず、理由を表示して止まる。エージェントは `get` と `set` を使う。
- 設定ファイルが無いとき、`harness config` と `set` は理由を表示して止まる。ファイルを置くのは init である。`get` は既定値を表示する。

書いた後は `harness doctor` で確認する。

# 配布する設定のテンプレート

`.config/agent-harness.toml` は、ユーザが書くファイルである。init は、キーごとに `# key = <既定値>` の 1 行を持つファイルを置く。コメントを外した行の値が適用される。

- 有効な行は、`[language]` の `repository` の 1 行だけである。init はこの行にリポジトリの言語を書く。
- 設定の seed（`harness template apply` が適用する内容）も、この行を有効にして持つ。ハーネスの既定の言語が変わっても、作った clone の文書と seed の言語を変えないためである。
- コメントの値は、コードの既定値を示すだけである（→ [キーと既定値](#キーと既定値)）。
- コメントの行がコードの既定値と一致することは、点検がチェックする。違うと、コメントを外しただけで動作が変わる。
- コードの既定値にあって行が無いキー（バージョンアップで増えたキー）があると、点検は追加する行を注で表示する。項目は `implemented` のままで、`defect` にも `partial` にもしない。バージョンアップのたびに設定を編集させないためである。
- 表（`[docs.path_placeholders]` など）は、init が置くファイルには節見出しのコメントだけがある。中身はユーザが書く。
- 設定の seed は、seed の文書（`docs/harness/overview.md` など）が参照する名前を、表に実際の値で宣言する。適用した直後に、文書のチェックが seed の文書をエラーにしないためである。
- ハーネスのリポジトリ自身のチェックにだけ要る値は、配布する設定のテンプレートと seed に書かない。

seed の適用の記録（`.config/agent-harness-template.toml`）の `declined` に設定の単位 `config` がある clone は、配布する設定のテンプレートを使わない。
この clone の点検は、次のように変わる。

- 行が無いキー、節見出しが無い表、コメントの行の値は確認しない。追加する行の案内も `defect` も出さない。
- コメントを外して書いたキーの値がコードの既定値と同じときだけ、`defect`（動作の観点が `fail`）にする。
- その案内は、キーを `節.キー` で指定する。行を削除すると、書かないときの既定値になる。
- `[language]` の `repository` は、この条件の対象にしない。

ハーネスのリポジトリと、設定の単位を断っていない clone の判定は、この変更を受けない。

# `[guard]` と `[advisory]` の節

- `[guard]` は、操作を止める側の設定である。費用がかかるコマンドや元に戻せないコマンド、上限のフラグ、破棄してはいけないパスなどを指定する。
- `[guard]` が空でも、汎用の規則は適用される（→
  [hooks.md / guard の固有の値は設定に書く](./hooks.md#guard-の固有の値は設定に書く)）。
- `[advisory]` は、操作を止めない側の設定である。整形、lint、編集したファイルの記録、知らせを扱う。
- 整形と lint は、設定に書いた argv をそのまま起動する。コマンドが空なら、整形も lint もしない。
- 編集したファイルの記録は、設定に依らず行う。

# ふるまいのオンとオフ

ハーネスを入れたリポジトリで変えたいのは、値だけではない。規則のコードを残したまま、設定で規則をオン / オフできるようにする。

- オン / オフは、値と同じ `.config/agent-harness.toml` に書く。設定の保存先は増やさない。
- キーを追加する前からある規則のオン / オフは、何も書かなければ、ふるまいが変わらない。
- 新しく追加する規則が既定で on になるのは例外で、今は `[git.pre_commit] key_check` だけである。API キーを含む commit は、設定を書いていないリポジトリでも止める必要があるためである。
- そのため、設定を書いていないリポジトリは、バージョンアップの後、API キーの形の行を追加する commit が止まる。
- 機能のオン / オフは、この規則の対象でない。既定は機能ごとに決め、on の機能もあるので、バージョンアップの後、設定を書かなくても動く機能が増えることがある。値は [キーと既定値](#キーと既定値) の一覧か `harness config get <節>.<キー>` で確認する。
- 切り替えられるのは、規則を適用するかどうかだけである。適用したときの厳しさを変える設定（deny を ask にするなど）は作らない。事故の重さは、ハーネスを入れたリポジトリの側では判断できないためである。

# `[recall]` の節

`[recall]` は、セッションの発言の保管を設定する。既定は on で、キーは `enabled` と `keep_days` の 2 つである。どちらも書かなければ、フックが発言を保管する。

- 保管するのは、人とエージェントの発言の本文と、エージェントが実行したコマンドである。コマンドには、Bash のコマンド、編集したファイルのパス、ほかのセッションへのメッセージを含む。
- ツールの出力と思考の過程は保管しない。
- 長い文は 4000 バイトで切る。
- 保存先は、clone の外の `${XDG_STATE_HOME:-~/.local/state}/agents-harness/recall/` で、所有者だけが読める。
- マシンの外には送らない。検索するコマンドは `harness recall` である。
- 保管した発言は、ホストが元の会話の記録を削除した後も残る。Claude は 30 日より古い記録を削除する。
- `keep_days` の既定は 365 で、0 にすると削除しない。
- 日数は、セッションに最後に追記した時点から数える。追記が続くセッションでは、日数を過ぎた古い件も残る。
- 入力したり貼り付けたりした秘密の値（token など）は、保管した発言に含まれることがある。確実に見分けて削除することはできないので、削除しない。
- 発言を保管したくないリポジトリは、`enabled = false` を書く。保管済みの発言は、`keep_days` が過ぎるまで残る。
- `keep_days` で削除するのは、コマンドやフックを実行したリポジトリの保管だけである。`harness records set-aside` で退避した記録
  （保存先の隣の `set-aside/`）と、clone を移して残った前の場所の記録は、日数を過ぎても残る。削除するときは、そのディレクトリを
  削除する（→ [clone を移したときの記録](./multi-agent.md#clone-を移したときの記録)）。

既定を on にした理由は、agents-harness の決定の記録 recall にある。

# `[session]`・`[git]`・`[launch]` の節

`[session]` は、セッション名を設定する。

- `rename = false` なら、ハーネスはセッション名を付けない。
- `format` で置き換える項目は、`{root}`・`{id}`・`{task}`・`{role}` の 4 つである。
- `format` に知らない項目があると、既定の形で名前を付ける。設定の誤りで、セッションに名前が無い状態にしないためである。
- `{role}` は、環境変数 `AGENT_ROLE` の値である。`harness start` の配置が、ペインのコマンドに付ける（→
  [セッションの起動と管理 / セッション名と Remote Control](./sessions.md#セッション名と-remote-control)）。
- 役割があるセッションの名前は `role_format` の形にする。役割が無いか、`role_format` が空なら、`format` の形にする。
- キー `role_env` は廃止した。書いてあっても無視するので、削除してよい。役割を読む環境変数は、常に `AGENT_ROLE` である。

`[git]` は、git の 6 つの規則をオン / オフする。対象は、全部のステージ、pathspec、force push、`--no-verify`、remote の branch を削除する push と mirror、一時 index である。

`[launch]` のうち、起動の引数とモデルのキーは [セッションの起動と管理 / 起動のフラグとモデル](./sessions.md#起動のフラグとモデル)に、Worker の
数のキーは [Worker の数](./sessions.md#worker-の数)にある。次の 2 つのキーは、ここで説明する。

- `worker_copy_files` は、Worker のペインを開くときと再起動するときに、Organizer の clone から Worker の clone にコピーする、git が追跡しないファイルの一覧である。パスは clone のルートからの相対で書く。
- `worker_copy_files` の既定は `.env` で、空の一覧にするとコピーしない。コピー先を git が無視していないファイルは、コピーしない（→
  [セッションの起動と管理 / Worker の clone へのファイルのコピー](./sessions.md#worker-の-clone-へのファイルのコピー)）。
- `web_port` は、`harness start --web` が起動する ttyd の待ち受けポートである。待ち受けるのは loopback の `127.0.0.1` だけで、既定は 7681 である。
- 複数のリポジトリで `--web` を使うときは、`web_port` をリポジトリごとに変える（→
  [セッションの起動と管理 / ブラウザからの操作](./sessions.md#ブラウザからの操作)）。

# `[git.pre_commit]` の節

`[git.pre_commit]` は、commit 前に実行するチェックを設定する。`steps` に、id と cmd を持つステップを並べる。実行する側は、言語に依存しない（→
[点検とチェック / commit 前のチェック](./checks.md#commit-前のチェック)）。

- ステップには、呼び出し元の `PYTHONPATH` が渡らない。ハーネスの実行ファイルが、起動した時点で環境から削除するためである。bootstrap から起動しても、直接起動しても同じである。
- `PYTHONPATH` が要るチェックは、cmd に書く（例: `PYTHONPATH=src pytest`）。
- ステップには、git がフックに渡した環境変数（`GIT_INDEX_FILE` などの `GIT_*`）がそのまま渡る。`git commit -- <パス>` の場合も、ステップの `git diff --cached` は、その commit に入る内容を読む。
- ハーネス自身のチェックのステップは、`GIT_*` を削除して実行する。
- `key_check`（既定は true）は、追加する行が API キーや秘密鍵の形かを確認する。例外は `key_check_allow` に書く（→
  [点検とチェック / 追加した行の API キーと秘密鍵の確認](./checks.md#追加した行の-api-キーと秘密鍵の確認)）。
- `enabled = false` は、キーの確認を含めて、commit 前のチェックを全部止める。
- `key_check = false` は、キーの確認だけを止める。

# `[github]` と `[node]` の節

`[node]` は、Node のツールを実行するかと、リポジトリが実行するチェック（`[node.commands]`）を設定する（→
[言語ガードとツール](./languages.md#言語ガードとツール)・
[言語ガードとツール / Node のチェックにコマンドを登録する](./languages.md#node-のチェックにコマンドを登録する)）。

クラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）では、`[node] install` のコマンドの中で、GitHub の API を使う mise の
ツール（`bun`、`github:` のツールなど）をインストールできない。ハーネスは versions host を無効にした環境でコマンドを実行し、
クラウドのセッションの GitHub の API は、セッションに付けたリポジトリにしか応答しないためである。対処は 2 つあり、どちらも
リポジトリをセッションに付けなくてよい。

- ツールの名前を mise-versions.jdx.dev に送ることを受け入れて、コマンドの中で `MISE_USE_VERSIONS_HOST=true mise install <ツール>` と
  書く。private のものを含め、リポジトリが宣言するすべてのツールの名前を送る。1 つの公開のツールの名前だけを送るときは、
  `MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <ツール>@<バージョン>` と書く。クラウドの環境の環境変数に
  `MISE_USE_VERSIONS_HOST=true` を設定しても、ハーネスが `false` に上書きするので、このコマンドには届かない。
- GitHub から取得しないツールを使う。

クラウドのセッションのエージェントのシェルでは、`mise exec -- <コマンド>` が失敗することがある。`mise exec` は宣言があって
インストールされていないツールを先にインストールし、GitHub から取得するツールを完全なバージョン（`1.0.0`）で宣言していると、
そのインストールが失敗する。`push_check`・フォーマッタ・linter のコマンドと、MCP サーバを起動するコマンドに `mise exec` を書くときは、
`mise exec <ツール> -- <コマンド>` の形にするか、`MISE_EXEC_AUTO_INSTALL=false` を付ける。

- MCP サーバは、セッションの開始のフックがツールをインストールするより前に起動することがある。cache から復元したコンテナで、
  `mise exec -- <サーバ>` が、無かった別の宣言のツールを先にインストールしようとして 403 で終了し、そのセッションの間は使えなかった
  （派生リポジトリの接続のログ。Claude Code 2.1.358、2027-01-03）。
- mise がまだ無いコンテナでは、`mise` のコマンドが見つからないので、この 2 つの形では解決しない。

`[node] install` のコマンドが `CLAUDE_ENV_FILE` に書いた行は、クラウドのセッションのエージェントのシェルで、各コマンドの前に実行される
（ホストの機能。Claude Code 2.1.358 で 2027-01-03 に確認）。PATH や環境変数を足すときは、このファイルに書く。次に依ってよい。

- コマンドを実行するのは、クラウドのセッションの開始（`startup` と `resume`）のフックである。
- `/clear` の後の会話にも、開始時に書いた行が反映される。コマンドは実行し直さず、書いた行をそのまま戻すので、行の中の値は開始時の
  ものである。会話の圧縮の後は、シェルの環境が残る。
- コマンドが失敗しても、失敗の前に書いた行は反映される。`/clear` の後の会話には、開始の時点で終わっていなかったことと、手動で
  実行するコマンドが伝えられる。

次の形で書く。

- コマンドに渡すファイルは、開始のたびに空の専用のファイルである。前に書いた行をこのファイルから読まない。使うのは、コマンドが終わる
  までに書いた行である。
- `resume` の後は、前の開始の行と新しい行の両方が実行されることがある。2 回実行しても同じ結果になる行を書く。
- エージェントのシェルに `CLAUDE_ENV_FILE` は無い。手動で実行しても失敗しないように、`"${CLAUDE_ENV_FILE:-/dev/null}"` に追記する。
  手動の実行で書いた行は、後のコマンドに反映されない。
- 書いた行の記録は、`/clear` の後に戻すために、clone の git ディレクトリに持ち主だけが読める形で残る。

`[[phase.session_start]]` の行が `CLAUDE_ENV_FILE` に書いた行は、`/clear` の後の会話には反映されない。クラウドのセッションでもこのマシンの
セッションでも同じである（→ [`[phase]` の節](#phase-の節)）。

`[github] workflows` は、ハーネスが管理する CI の workflow（`.github/workflows/harness-checks.yml`）を使うかを選ぶ。

- true（既定）なら、sync がこの workflow を配布する。
- false なら、sync は配布しない。前に配布した workflow は、次の sync が削除する。項目 GH-token は `disabled` になる。`harness docs` は、
  その workflow を指す参照をチェックしない（→ [ファイルの配置 / 削除したファイルを参照するチェック](./layout.md#削除したファイルを参照するチェック)）。
- 配布する workflow は github.com 向けである。GitHub Enterprise などのほかの GitHub を使うなら、`workflows = false` にして、workflow を自分で書く。
- 依存の脆弱性は、workflow でなく、リポジトリの Dependabot alerts と security updates が確認する。項目 GH がその状態を GitHub の API で読み、doctor は変更しない。
- キー `dependabot`・`audit_runner`・`audit_level` は廃止した。書いてあっても無視するので、削除してよい。

CI でハーネスを入れるステップ（例: `.agents/harness/bin/bootstrap install`）には、そのステップの env で job の token を渡す。

```yaml
env:
  MISE_GITHUB_TOKEN: ${{ github.token }}
```

- secret は作らなくてよい。
- mise の github の backend は、Release のアセットを GitHub の API で取得する。token の無いリクエストは IP ごとに 1 時間 60 回までで、GitHub が用意した runner は IP を共有するので、403 で失敗することがある。
- token は、ハーネスを入れるステップ自身の env に書く。前のステップの jdx/mise-action が、後のステップに token を渡すとは限らないためである。
- jdx/mise-action は、v5.1.0 までは workflow の token を後のステップの `MISE_GITHUB_TOKEN` に既定で書き出し、v5.1.1 からは `persist_github_token` が true のときだけ書き出す（jdx/mise-action の v5.1.1 の Release の記述）。

doctor の項目 GH-token は、token が渡っているかを確認する。

- workflow の job ごとに、ハーネスを入れる最初のステップを探し、job の token か secret が渡るかを確認する。
- GitHub が用意した runner で token が渡らないステップは、`defect` にする。
- 読めない形や確認できない形のステップは数えず、確認しないことを注に表示する。
- 読める形のステップが 1 つも無ければ、`skipped` にする。
- secret が存在するかと、その権限は、手元から分からないので確認しない。

# `[docs]` の節

`[docs]` は、文書のチェックが共有する設定である（→ [文書の書き方](./documentation.md#文書の書き方)）。
`enabled = false` は、`harness docs`・`markup`・`terms`・`claims`・`drift` を止める。

- `require_anchor` は、`.md` へのリンクに見出しを要求する。
- `require_index_coverage` は、目次が `roots` 直下の見出しを漏らさず指しているかを確認する。
- `require_adr_qualifier` は、外部の ADR を `<リポジトリ名> の ADR NNNN`（英語では `<リポジトリ名>'s ADR NNNN`）と書くことを要求する。
- `path_extensions`・`code_extensions`・`identifier_source_extensions` は、スキャンする拡張子を指定する。
- `allow_suffix_match` の既定は false で、パスは、リポジトリのルートからの相対で完全一致するかを確認する。
- `count_units` は、数えられる主張として拾う単位の語を指定する。既定は空である。
- `markup_allow_symbols` は、記号の規則の対象から外す文字を指定する。単位のように内容を表す記号を書くための設定である。ファイル単位の除外と違って、そのファイルのほかの規則は適用される。
- `markup_allow_symbols` は、表（`[docs.xxx]`）より前に書く。後に書くと、その表のキーとして読まれる。

チェックしない `.md` とディレクトリは、除外の表に指定する。

- 除外の表は、`[docs.exempt]`・`[docs.exempt_dirs]`・`[docs.claims_exempt]`・`[docs.claims_exempt_dirs]`・`[docs.markup_exempt]`・`[docs.markup_exempt_dirs]`・`[docs.terms_exempt_dirs]` である。
- `_dirs` の表は、末尾が `/` の接頭辞でディレクトリを指定する。
- 中身が毎日増減するディレクトリは、`_dirs` の表に指定する。ファイルを 1 つずつ並べると、増えたファイルがチェックの対象になる。
- `[docs.exempt]` と `[docs.exempt_dirs]` は、参照の実在のチェックと定期精査の両方に適用する。
- `claims_exempt` の 2 つの表は定期精査だけに、`markup_exempt` の 2 つの表は記法のチェックだけに適用する。
- `[docs.terms_exempt_dirs]` は用語のチェックだけに適用する。`harness terms <パス>` で指定した文書には適用しない。
- `[docs.terms_exempt]` は、ディレクトリでなく、用語のチェックが探さない語を指定する。

実在しなくてよい名前は、宣言の表に指定する。

- `[docs.path_placeholders]` は、実在しなくてよいパスを宣言する。
- `[docs.identifier_placeholders]` は、ソースに無くてよい識別子を宣言する。
- `[docs.script_placeholders]` は、`package.json` の `scripts` に無くてよいコマンド名を宣言する。
- ルートに `package.json` が無いリポジトリでは、`script_placeholders` に対応するチェックは実行しない。
- 配布したハーネスの文書は派生リポジトリのチェックの対象にしないので、ハーネスの文書に出る名前は宣言しなくてよい（→ [点検とチェック / git のフックと steps](./checks.md#git-のフックと-steps)）。
- 除外の表と宣言の表の項目は、理由を書かないと追加できない。理由が空（空白だけを含む）の項目は適用せず、その表を使うコマンドが
  表と項目を 1 行で示す。`[docs.terms_exempt]` も同じである。

# `[watch]` の節

`[watch]` は、`harness watch`（dashboard）と、doctor の項目 T15（claude と codex のバージョンの遅れ）が読む設定である。使い方は `harness watch -h` と、agents-harness の docs/dashboard.md にある。キーと既定値は、[キーと既定値](#キーと既定値) の一覧にある。

マシンの状態の表示と、CLI の更新は、`[watch]` に何も書かなくても動く。

- マシンのグループ（sessions・quota・tools・services・ssh）は、既定で on である。clone グループは off である。
- ユーザごとの設定ファイル（ホームの下）は読まない。設定は 1 ファイルに保つためである（→ [設定ファイル](#設定ファイル)）。
- `tools_auto_update` は既定で on である。インストール済みの CLI が最新の Release より古いと、watch が `claude update` か `codex update` を実行する。
- `sessions_auto_restart` は既定で on である。watch を起動したリポジトリの idle のセッションが、インストール済みの CLI より古いバージョンで動いていると、watch が再起動する。
- `tools = false` のときは、バージョンを読まないので、CLI の更新もセッションの再起動もしない。
- `harness watch --once` は、画面を 1 回出力して終了する。メッセージの送信（依頼・担当とディスクと GitHub の通知・quota のウィンドウを開ける送信）、CLI の更新、セッションの再起動、merge、サーバの起動をせず、イベントも記録しない。

セッションの活動のバーは、sessions の表示と一緒に出る。

- バーだけを切り替えるキーは無い。
- 設定できるのは、1 目盛りの長さ `session_tick_minutes`（分）だけである。目盛りの数はターミナルの幅で決まり、記号は固定である。
- `session_tick_minutes` が 0 か、1440（1 日）を超える値なら、既定の 20 として読む。

`resources` は、マシンの CPU・メモリ・負荷と、セッションごとの CPU・メモリの表示を切り替える。

- 既定は on である。
- 読む間隔のキーは無い。セッションの読み取り（`--sample`）と同じ間隔で読む。
- `/proc` の無い OS（macOS）では、設定に依らず何も表示しない。

`tasks` と `task_idle_minutes` は、Worker の担当（`harness tasks`）の表示と通知を設定する。

- `tasks` は既定で on である。
- `tasks` が true なら、担当を持つセッションがあるときに、セッションの表に担当（Issue と段階）の列を表示する。
- `tasks` が true なら、クラウドの Worker の区画にも担当（Issue と段階、PR の番号、その段階の時間）を表示する。false なら、区画は名前とリポジトリだけになる。
- `tasks` が true なら、担当中の Worker のセッションが 3 分続けて無いときに、watch がそのリポジトリの Organizer に通知する。
- `tasks` が true なら、担当中の Worker が、報告しないまま `task_idle_minutes` 分 idle でいるときにも通知する。
- 通知は、担当の段階ごとに 1 回である。担当の付け替えも、セッションの再起動もしない。
- 担当を使わないリポジトリには、列も通知も出ない。
- `task_idle_minutes` の既定は 30 で、負の値は 30 として読む。0 にすると idle の通知だけを止め、セッションが無いときの通知は残る。
- idle の時間は、idle になった時刻と、担当の段階が始まった時刻（割り当てか差し戻し）の、遅い方から数える。担当を伝えたメッセージが保留の間は数えない。
- 30 の理由と、測った返事の間隔は、agents-harness の決定の記録 tasks にある。

`schedule` は、決まった時刻の依頼の送信を切り替える。依頼そのものは `[schedule]` の節に書く。

- `schedule` は既定で on である。依頼は、書かなければ 1 件も無い。
- 依頼は `[[schedule.items]]` の表の配列で書く。
- `schedule` が true なら、watch は、マシンの持ち主が `harness schedule approve` で承認した定義の依頼だけを、指定した時刻に、そのリポジトリの Organizer へメッセージで送る。
- 承認していない依頼と、承認の後に変えた依頼は送らない。依頼の定義は commit で変わるためである。
- 送るのは依頼の文だけで、コマンドもスクリプトも実行しない。
- `late_hours`（既定 12）は、指定した時刻から何時間後まで送るかである。過ぎた回は、送らなかったことだけを記録する。
- 承認の保存先・形式・理由は、agents-harness の決定の記録 schedule にある。

`disk` は、ディスクの空きの通知を切り替える。

- 既定は on である。
- 対象は、watch を起動したディレクトリがあるファイルシステム 1 つである。
- 空きが全体の 10% 未満になると、watch がそのリポジトリの Organizer にメッセージで通知する。`MACHINE` の行が黄色になる値と同じで、値を変えるキーは無い。
- 通知は、下回ったときに 1 回である。空きが 10% 以上に戻ってまた下回った場合も、通知は 1 時間に 1 通までである。
- 通知するだけで、何も削除しない。
- `resources = false` のときは空きを読まないので、通知も無い。

`github_comments` は、GitHub の書き込みの通知を切り替える。

- 既定は on である。
- on のときは、watch が、このマシンに Organizer のセッションがあり origin が GitHub のリポジトリを、約 1 分ごとに `gh` で読み、Issue と PR の新しいコメントと review を Organizer へ通知する。
  Organizer の clone が固定したバージョンが v3.3.0 より前のリポジトリは読まない（その版の guard は、エージェントが書いた文を記録しない）。
- 通知に、GitHub に人が書いた文は入らない。このマシンのエージェントが書いた分は通知しない。
- off のときは、GitHub へ何も尋ねない。値は、watch を起動したリポジトリの設定を使う。

`events` と `events_keep_days` は、watch が書くイベントの記録を設定する。

- `events` は既定で on である。
- `events` が true なら、watch が、セッションの状態の変化と quota のウィンドウの値の動きを、clone の外の月ごとのファイルに記録する。
- 1 台のマシンで記録を書くのは、同時に 1 つの watch だけである。何を記録するかは、書いている watch の設定に従う。quota を読まない watch が書くと、quota は記録されない。
- 月が終わってから `events_keep_days`（既定 90）日を過ぎた月のファイルは、記録を書いている watch が削除する。1 より小さい値は 90 として読む。
- 記録の保存先・形式・理由は、agents-harness の決定の記録 events にある。

`trend` は、画面の推移の表示を切り替える。

- 既定は on である。
- `trend` が true なら、quota の各ウィンドウの行の末尾に直近の推移を、活動のバーの過去の目盛りに待ちを表示する。
- 表示はイベントの記録を読むだけで、書かない。記録を書くかは `events` が決める。
- `trend` が false なら、推移の列と、過去の待ちの表示と、記録の読み込みが止まる。
- 表示する期間を指定するキーは無い。期間は、ウィンドウの名前の末尾（`5h`・`7d`）の長さで、名前から読めないときは 1 日である。

clone グループは、origin の pull と dev サーバの起動・停止を扱う。使い方は、agents-harness の docs/dashboard.md の「clone グループ」にある。

- clone グループは、既定で off である。origin の pull と dev サーバの管理は、別々に指定する。
- `pull` は、origin の変更の適用（fetch・merge・依存の install・サーバの再起動・`after_pull`）を切り替える。dev サーバの管理は切り替えない。
- `[[watch.servers]]` に書いたサーバと `--start` のサーバは、`pull` の値にも、その clone でエージェントが作業しているかにも依らず、状態の読み取り・操作・access のペイン・起動時の起動の対象である。
- `pull` が on でも、このマシンのエージェントのセッションが作業している clone では、pull だけを断る。
- `pull_allow_roles`（役割の一覧。既定は空）を書くと、clone にいる全部のセッションの役割（`AGENT_ROLE`）が一覧のどれかと完全一致するときだけ、pull を許可する。
- `pull_allow_roles` が空なら、エージェントが 1 つでもいれば断る。
- 役割を読み取れないセッションがいれば、一覧の内容に依らず断る。
- pull を許可した clone でも、未 commit の変更が pull で変わるパスと重なるときは断る。`pull_blocked` も適用する。

clone グループのキーは、値の形で書き方が違う。

- 値が 1 つか文字列の配列のキーは、`[watch]` の直下に書く（`pull`・`pull_branch`・`pull_remote`・`pull_allow_roles`・`pull_blocked`・`pull_dependency_paths`）。
- `pull_blocked` の項目は `<接頭辞>=<理由>` の文字列で、最初の `=` より前が接頭辞である。接頭辞と理由の両方が要る。
- フィールドを持つ項目は、表の配列で書く（`[[watch.after_pull]]`・`[[watch.servers]]`）。条件は接頭辞の配列（`restart_paths`・`ignore_paths`）で、コマンドは argv の配列（`start`・`stop`・`probe`）で書く。

clone グループの項目と、`tool_repos`・`service_pages` の項目に誤りがあると、dashboard は停止せず、その項目だけを除いて、除いた項目ごとに理由を 1 行表示する。
`pull` の値には関係しない。サーバの項目には、次の規則がある。

- `script` か `start` のどちらか一方を書く。
- `start` を書くサーバは、`start`・`stop`・`probe` の 3 つを、空でない配列で書く。`build`・`pre_start`・`detached` は書けない。
- `script` を書くサーバには、`stop` と `probe` を書けない。
- `restart_paths` と `ignore_paths` は、同時に書けない。
- `restart_paths` と `ignore_paths` のどちらも書かなければ、`ignore_paths` が空のときと同じで、`*.test.ts`・`*.test.tsx` のファイルと、ルート直下の `.md` を除く、すべての変更で再起動する。
- `id` は log と pid のファイル名になる。英数字と `.` `_` `-` だけにし、先頭を `.` にしない。
- 同じ `id` は 2 つ書けない。

イベントログと監視の対象は、次のキーで指定する。

- イベントログ `watch.jsonl` は、`log_dir` の下に置く。`log_dir` は、git が無視する場所を指定する。
- `tool_repos` と `service_pages` は、`<名前>=<値>` の文字列の配列である。この形でない項目は除く。`tool_repos` の除いた項目は、`doctor` の T15 も表示する。
  `tools`・`services` が false のときは、そのキーを読まず、何も表示しない。
- 有効な項目が 1 つも無いときは、空の配列と同じである。
- `tool_repos` が空なら、claude と codex を監視する。値は、Release を読む `<owner>/<repo>` である。
- `service_pages` が空なら、Claude と OpenAI の status ページを監視する。値は summary の URL でなく、ページの最終の URL である。
- `github_api` は、最新の Release を読む API である。GitHub Enterprise のサーバでは変える。

`quota_session` で始まるキーは、quota のウィンドウを開ける送信を設定する。

- 送信は、既定で off である。plan の message を 1 通使うので、設定かフラグで指定したときだけ送る。
- キーは `[watch]` の直下に書き、表にしない。
- `quota_session` と `quota_session_at` は、両方の CLI に適用する。
- `quota_session_claude` と `quota_session_codex` は、CLI ごとに上書きする。値は、空（両方の CLI の指定に従う）・`on`・`off` である。
- `quota_session_claude_at` と `quota_session_codex_at` は、その CLI だけの時刻である。
- CLI ごとのキーは、その CLI だけに適用する。`quota_session_claude = "on"` を書いても、codex の送信は on にならない。
- `quota_session = true` は、ウィンドウが閉じるたびに送る。
- 時刻を書くと、送信が有効になる。閉じるたびの送信はしなくなり、指定した時刻と時刻の間は、閉じたウィンドウは閉じたままである。
- CLI ごとのキーに `off` を書いて、同じ CLI の `_at` に時刻を書くと、起動はエラーになる（終了コード 2）。空・`on`・`off` 以外の値を書いたときも同じである。
- 設定のキーとフラグの優先順位は、`harness watch -h` にある。
- 送信には、最も安いモデルを指定する。Claude は `--model haiku`、Codex は `-m gpt-6-luna` である。
- ユーザの `model` の設定は使わない。モデルを選ぶキーは無い。

token は、送り先を限る。

- quota の token は、その CLI がマシンに保存した credentials から読み、発行元の endpoint にだけ送る。ログ・イベント・ファイルには残さない。
- GitHub の releases/latest のリクエストには、環境変数 `GITHUB_TOKEN`、無ければ `gh auth token` の token を付ける。
- GitHub の token を送るのは、`https://api.github.com` と、このマシン（`127.0.0.1` と `::1` の http）だけである。`github_api` に別のホストを指定したときは送らない。
- 送り先を限るのは、派生リポジトリが `github_api` に自分のサーバを指定して、doctor を実行した人の token を受け取れないようにするためである。

# `[phase]` の節

`[phase]` は、決まった操作の後やセッションの開始時に実行するコマンドを設定する。コマンドは `[[phase.<フェーズ>]]` の行に書く。実行するのは、`harness workers add`・`harness workers remove`・`harness tasks accept` と、Claude のセッションの開始のフックである。
キーと既定値は [キーと既定値](#キーと既定値) の一覧にあり、使い方は `harness phases -h` にある。保存先・形式・理由・測った値は、agents-harness の決定の記録 phases にある。

- フェーズは 4 つで、どれも既定ではコマンドが無い。
- `worker_add` は、`workers add` が clone を用意した後、ペインを開く前に、追加する Worker の clone で実行する。
- `worker_remove` は、`workers remove` がペインを閉じた後に、外した Worker の clone で実行する。clone はディスクに残る。
- クラウドのセッションの Worker（`workers add --cloud` と、その `remove`）は、このマシンに clone が無いので、`worker_add` と `worker_remove` を実行しない。その担当の `task_accept` も実行しない。
- `task_accept` は、`tasks accept` が受け入れを記録した後に、担当だった Worker の clone で実行する。
- `session_start` は、Claude のセッションの開始のフック（`session-start-tools`）の最後に、そのセッションの clone で実行する。Codex には SessionStart のフックの設定が無いので、実行しない。
- `tasks assign` と `restart` の前のフェーズは無い。
- `session_start` のコマンドが `CLAUDE_ENV_FILE` に書いた行は、`/clear` の後の会話には反映されない。クラウドのセッションで `/clear` の後も
  必要な環境は、`[node] install` に書く（→ [`[github]` と `[node]` の節](#github-と-node-の節)）。

実行する条件は、フェーズごとに決まる。

- `worker_add` は、clone にセッションがあると実行しない。
- `task_accept` は、clone のセッションが全部 idle のときだけ実行する。
- `session_start` は、clone にほかのセッションがあると実行しない。
- `worker_remove` には、セッションの条件が無い。
- 同じ clone で、2 つのフェーズは同時に実行しない。

設定に書いたコマンドは、確認なしで実行される。

- コマンドは、許可の規則で確認なしに通るサブコマンド（`harness workers`・`harness tasks`）と、SessionStart のフックから実行される。承認の仕組みは無い。
- 信頼していない由来のリポジトリでは、`[[phase.*]]` を読んでから使う。
- `harness phases list` は、実行する定義を表示する。
- 実行するのは、HEAD に commit した設定の定義だけである。ワーキングツリーの未 commit の定義は実行しない。
- `worker_add`・`worker_remove`・`task_accept` は Organizer の clone の HEAD を、`session_start` はそのセッションの clone の HEAD を読む。
- `[phase]` のどこかに誤りがあると、実行しようとしたフェーズは何も実行せず、理由を表示する。

行には、次の規則がある。

- `command` は必須で、`label`・`args`・`timeout_seconds`・`required` を書ける。
- shell を通さず、`command` と `args` をそのまま起動する。
- 環境には、その clone で `mise env` が解決する変数と、`HARNESS_PHASE`・`HARNESS_PHASE_LABEL`・`HARNESS_PHASE_CLONE`・`HARNESS_PHASE_ORGANIZER_ROOT` がある。分かるときは、`HARNESS_PHASE_WORKER`・`HARNESS_PHASE_ISSUE` もある。
- `timeout_seconds` の範囲と既定値は、`harness phases -h` にある。
- 期限を過ぎたコマンドは、子プロセスと一緒に停止する。
- 行が失敗すると、警告して次の行を実行する。
- `required = true` の行が失敗すると、後の行を実行せず、元の操作を止める。`worker_add` はペインを開かない。`worker_remove` と `task_accept` は操作が済んでいるので、終了コードを 1 にする。
- `session_start` には `required` を書けない。
- 出力の全文は、clone の外の `<state>/agents-harness/phases/<リポジトリ>/` に、新しい方から 20 件が残る。
- 時間のかかる掃除のコマンドは、動いている clone を壊さないことを、コマンドを書く人が確認する。

# `[tasks]` の節

`[tasks]` は、Worker が作業を渡す流れと、PR の merge の方法と、Worker が push の前に実行するチェックを設定する。流れは、既定のブランチへ push する形と、PR の形の 2 つである（→ [複数のエージェントで作業する / 作業の流れ](./multi-agent.md#作業の流れ)）。
キーと既定値は [キーと既定値](#キーと既定値) の一覧にある。保存先・形式・理由・測った値は、agents-harness の決定の記録 tasks にある。

- `flow` は `pr` か `push` で、既定は `pr` である。`flow` を書かないリポジトリは、PR の形で動く。
- push の形にするリポジトリは、`flow = "push"` を書いて commit する。
- PR の形で PR を作れないとき（origin が GitHub のリポジトリでない・`gh` が無い・ログインしていない）は、`harness tasks assign` と `report` が理由を表示して止まる。GitHub を使わないリポジトリは、`flow = "push"` を書くまで割り当てができない。
- 流れは、clone の HEAD に commit した設定から読む。ワーキングツリーの未 commit の値は読まない。
- `harness tasks assign` は読んだ流れを担当の記録に書く。担当は、割り当てたときの流れのまま進む。
- Worker の clone が commit した値が記録と違うと、`harness tasks brief` と `report` が警告する。
- `flow` と `merge_method` に知らない値を書くと、エラーになる。
- PR の形では、guard が、Worker の clone とクラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）から既定のブランチへの push を止める。
- クラウドのセッションで止めるのは、`.config/agent-harness.toml` を HEAD に commit した clone だけである。
- branch への push・tag の push・クラウドでないセッションの Organizer の clone からの push は止めない。force push の規則は変わらない。
- `merge_method` は `squash` か `merge` で、既定は `squash` である。Organizer が `gh pr merge` に指定する。
- `push_check` は、PR の形の Worker が push の前に実行するチェックである。先頭をプログラム名にした文字列の配列で書く。書かないときの値は、設定ファイルのコメントの行にある。
- `push_check` は、clone の HEAD に commit した設定から読み、担当の記録には書かない。
- `pr_checks` は、merge の前の PR のチェックを実行する場所で、`local` か `cloud` である。既定は `local`。`cloud` のときは、Organizer が `harness cloud-check` を使う（→ [複数のエージェントで作業する / チェックをクラウドのセッションで実行する](./multi-agent.md#チェックをクラウドのセッションで実行する)）。値は Organizer の clone の HEAD に commit した設定から読む。
- `pr_checks = "cloud"` のときは、クラウドのセッションでハーネスが起動できる環境が要る。新しいコンテナに無い依存のインストールは、`[node] install` に書く。`cloud-check` は、commit を checkout した後、`push_check` の前にこれを実行する。
- `push_check` の値が読み取れないときは、セッションの頭の知らせ（クラウドの Worker には割り当ての本文）が理由を伝え、Worker に Organizer へ確認させる。
- 役割のあるセッションには、セッションの頭の知らせが、このリポジトリの流れと、PR の形では Worker が push の前に実行するチェックを伝える。役割プロンプトはこの知らせを参照し、既定の値を書かない。

# 言語の設定

## 表示の言語

ハーネスの出力（CLI の説明と結果・deny の理由・フックの知らせ・点検の文）は、日本語と英語を持つ。訳がまだ無い文面は日本語で表示されるので、1 つの出力に 2 つの言語が混ざることがある。
`harness message`・`harness tasks`・`harness watch` の出力は、表示の言語に依らず英語である（範囲は [エージェントの間のメッセージの言語](#エージェントの間のメッセージの言語)）。

表示の言語は、次の順で最初に決まった値である。決め方の定義は、agents-harness の crates/agents-harness/src/i18n/language.rs にある。

1. `AGENTS_HARNESS_LANG`（`ja` か `en`。`ja_JP.UTF-8` のような形も読む）。言語を示さない値は、無いものとして次へ進む。
2. `LC_ALL`・`LC_MESSAGES`・`LANG` のうち、この順で最初に空でないもの 1 つ（`ja_JP.UTF-8` なら ja、`en_US.UTF-8` なら en）。
   `C`・`C.UTF-8`・`POSIX` と、対応していない言語は「指定なし」で、後の変数を見ずに次へ進む（POSIX の慣例）。
3. `[language] repository`。
4. コードの既定値（en）。

- 実行ファイルを起動する前に動く bootstrap の知らせ（起動できない・build できない・mise を入れた）も、同じ順で決める。
- 環境を設定より先に見るのは、設定がリポジトリで共有され、見る人ごとの表示の言語を決める場所でないためである。
- 判定・値・終了コードと、点検の `--json` のキーと値は、言語で変えない。

`[language] repository` は、リポジトリに残る文面と、配布する文書・役割プロンプトの言語も決める。

- この言語は、環境では変えない。実行した人ごとに変えると、同じリポジトリの履歴と文書に言語が混ざるためである。
- 既定は en である。日本語を使うリポジトリは `repository = "ja"` を書く。
- 書いていなければ、既定の言語が適用されていることを、点検の C33 が注で表示する。
- キーの無い clone は、en で読む。
- バージョンの固定ファイルの `language`（前に配布した言語）が既定と違っても、`sync --to`・自動のバージョンアップ・`sync`・`template apply`・`install`・`init` は止まらない。
- キーを書かずに ja で配布した clone は、sync を実行すると en に置き換わる。今の言語を保つには、`repository` にその言語を書いてから sync を実行する。
- 新しく init する clone には、init が設定に `repository` を書く。

この値で言語が決まる、リポジトリに残る文面は 6 つある。

- 自動のバージョンアップの commit の文面。`[language] github` を書いた clone では、その言語になる。
- init が書く設定ファイルの冒頭のコメント。
- 自動のバージョンアップが commit できなかったときに git-dir に残す記録の冒頭のコメント。
- バージョンの固定（.config/mise/conf.d/agents-harness.toml）の冒頭のコメント。
- バージョンの固定ファイル（.agents/harness/harness-pin.toml）の冒頭のコメント。
- テンプレートを適用した記録（.config/agent-harness-template.toml）の冒頭のコメント。

設定ファイルとこれらのファイルのキーの行と、git-dir の記録のフィールド名（`時刻:`・`バージョンアップ:`・`理由:`・`パス:`・`出力:`）は形式なので、言語で変えない。言語の設定が違うセッションが書いた記録も読めるようにするためである。
自動のバージョンアップの知らせと、記録の理由のフィールドの文は、表示の言語で出力する。

配布する文書・役割プロンプト・skill と package.fragment.json は、この値で決まる。

- この値の言語の訳があれば訳を、無ければ原文を、同じ配布先に配布する。
- sync は、配布した言語をバージョンの固定ファイル（.agents/harness/harness-pin.toml）の `language` に書く。この行が無い記録は、ja で配布したものとして読む。
- この値を変えると、sync を実行するまで `sync --check` に差分が出て（点検の T10）、点検の C33 が、配布した言語と設定の言語の違いを fail にする。sync を実行すると直る。
- 出力の中の文書の参照（文面の参照と点検の導入方法）は、表示の言語でなく、この値の言語の文書の見出しを指す。パスは、その clone で開けるパス（派生リポジトリでは配布先）である。

seed（README・AGENTS.md・設定の seed など、初回だけ置くもの）も、この値で決まる。

- この値の言語の訳があれば訳を、無ければ原文を適用する。
- init は、リポジトリの言語を `--language`、対象の clone の設定、コードの既定値の順に決める。設定ファイル・配布するファイル・seed の 3 つに同じ言語を使い、設定ファイルに `repository` の行を書く。
- init は、既にある設定ファイルを書き換えない。`--language` が設定の言語と違えば、何も書かずに止まる。

作った後に言語を変える手順は、次のとおり。

1. この値を書き換える。
2. sync を実行する（配布する文書と役割プロンプトが置き換わる）。
3. `template apply --check` で確認する。
4. `template apply` を実行する。

seed を適用するまでの間は、seed の AGENTS.md の目次（前の言語の見出し）のリンク先が配布した文書に無いので、文書のチェック（点検の C21）が失敗する。点検の C33 は、前の言語のバージョンのままの seed を数えて fail にする。

`template apply` は、言語を変えた後の seed を次のように扱う。

- 適用した記録のバージョンのままの seed は、古いだけのものとして、新しい言語の今のバージョンに置き換える。適用した記録の無い clone でも、どれかの言語の過去のバージョンのままなら同じである。
- 手を加えた seed は、適用した記録のバージョンが別の言語のバージョンなので、3 方向マージをしない。「前に適用したバージョンが別の言語」として書き換えずに、新しい言語の今のバージョンを `tmp/` の下に出力する。
- 手を加えた seed は、出力されたファイルに自分の変更をコピーして `template apply --resolved <パス>` で記録するか、`--overwrite <単位>` で単位ごと今のバージョンにして、退避したファイルから自分の変更をコピーする。
- AGENTS.md（プロジェクト名と節を追記する）と設定ファイル（`repository` の行を書き換える）は、ほぼ必ず手を加えた seed になる。

## GitHub に書く文の言語

- `[language] github` は、GitHub に書く文の言語（`ja` か `en`）である。
- 対象は、Issue と PR の title・本文・comment・review、commit のメッセージ、Release の本文である。
- 書かない・空・言語でない値のときは、リポジトリの言語になる。言語でない値は、点検の C33 が fail にする。
- 値を書いた clone では、セッションの頭の知らせが値を伝える。セッションの開始時の自動のバージョンアップの commit の件名も、この言語になる。
- 文書は、値を書いても `[language] repository` の言語のままである。

## エージェントの間のメッセージの言語

エージェントが互いに送るメッセージは、`[language] message`（`ja` か `en`。既定は `en`）の言語で書く。

- 対象は、Organizer と Worker の間、リポジトリをまたぐ Organizer の間のメッセージと、割り当て・報告・差し戻しの本文である。
- Issue・commit の文面・文書・PR の title と本文と comment は対象でない。文書はリポジトリの言語（`[language] repository`）で、ほかは `[language] github` の言語（書かないときはリポジトリの言語）で書く。
- ユーザへの応答の言語は、別のキーで決める（→ [ユーザへの応答の言語](#ユーザへの応答の言語)）。
- 表示の言語（ユーザが読む画面と CLI の出力の言語）とは別のキーで、このキーは表示の言語を変えない。
- `[language] repository` と同じく、環境では変えず、設定だけで決める。環境で変えると、同じリポジトリのエージェントの間で言語が揃わなくなるためである。
- エージェントが書く本文の言語は、役割プロンプトの規則で伝える。役割プロンプトは固定の文なので、「設定の言語（既定は英語）」とまで書く。
- このリポジトリの値は、役割のあるセッションの開始時・会話の圧縮の後・`/clear` の後の新しい会話で、セッションの頭の知らせが 1 文で伝える。
- 役割の無いセッションと、SessionStart のフックの設定が無い Codex は、[メッセージの内容と宛先](./multi-agent.md#メッセージの内容と宛先) の規則を読む。
- 日本語で書く clone は `message = "ja"` を書く。点検の C33 は、書かなければ既定の英語が適用されていることを表示し、値が言語でなければ fail にする。
- 届いたメッセージを翻訳する機能は無い。受け手は別の言語のメッセージもそのまま読み、返すときは届いた言語に合わせず、設定の言語で書く。

ハーネスが組み立てる本文も、この値の言語で書く。

- 対象は、`harness tasks assign`・`report`・`reject` が付ける文、watch が Organizer へ送る通知（担当が報告しないまま idle・担当のセッションが無い・ディスクの空きが少ない・予定の配信の 1 行）、Codex の送り箱のメッセージを送れなかったときに `harness` が送り手へ返す答えである。
- watch は 1 つのプロセスで複数のリポジトリを扱うので、通知の言語は、通知の対象のリポジトリの設定から読む。
- `harness schedule` でユーザが書いた依頼の本文は、翻訳しない。

表示の言語に依らず、次のものは英語で出す。

- ペインへ入力する通知の 1 行（`[harness message] m-… arrived from …`）と、通知で再開した Claude が受け取る同じ行（フック message-wait）。
- `harness message` と `harness tasks` のサブコマンドの標準出力と標準エラー出力（`send`・`read`・`list` と、`assign`・`reject`・`accept`・`withdraw`・`report`・`list`・`brief` の結果・断り・引数の誤り。`read` の冒頭の行と `list` の表を含む）。
- これらを読むのはエージェントで、本文が英語（既定）のときに周りの文だけが日本語だと、1 つの画面に 2 つの言語が混ざるためである。`--json` のキーと値は、もともと言語で変えない。
- `harness watch` の出力（画面・`h` の一覧・操作の問いと結果・イベントログと `watch.jsonl`・`--once`・ターミナルでないときの行・引数と設定の誤り）と、その前に出る bootstrap への引き継ぎの知らせ。pull の merge で動く git のフックの中の `harness` も英語で出す。`AGENTS_HARNESS_LANG`・ロケールの変数・`[language]` のどれでも変わらない。watch が起動するエージェント・サーバ・コマンドが受け取る環境は変えない（上の merge を除く）。

次のものは、表示の言語のままである。

- `harness message`・`harness tasks`・`harness watch` の `--help`。
- `harness sessions`。
- 上の通知の行を除くフックの出力と、セッションの頭の知らせ。

## ユーザへの応答の言語

Organizer と Worker がユーザへ書く応答は、役割ごとのキー `[language] organizer_reply`・`[language] worker_reply`（`ja` か `en`）の言語で書く。

- 応答は、セッションが会話でユーザへ書く文である。答え・ユーザへの報告・ユーザへの質問（AskUserQuestion を含む）がこれである。
- Issue と Issue の comment・commit の文面・PR の title と本文と comment は、応答でない。`[language] github` の言語（書かないときはリポジトリの言語）で書く。
- 文書とコードのコメントも応答でなく、リポジトリの言語で書く。
- エージェントの間のメッセージの言語は、`[language] message` で決まる。
- 応答に引用するツールの出力は、翻訳しない。
- 書かない・空・言語でない値のときは、リポジトリの言語（`[language] repository`）になる。何も書かない clone のふるまいは、キーが無かったときと変わらない。
- 言語でない値は、点検の C33 が値を示して fail にする。何も表示せずリポジトリの言語にすると、書き誤りに気付けないためである。
- メッセージの言語と同じく、環境では変えず、設定だけで決める。
- 値は、役割のあるセッションの開始時・会話の圧縮の後・`/clear` の後の新しい会話で、セッションの頭の知らせが 1 文で伝える。伝えるのは、自分の役割のキーの値だけである。
- 役割の無いセッションと、SessionStart のフックの設定が無い Codex は、役割プロンプトとこの節を読む。
- Organizer だけ日本語にして Worker は英語にするなら、リポジトリの言語を `en` のままにして、`organizer_reply = "ja"` と `worker_reply = "en"` を書く。
