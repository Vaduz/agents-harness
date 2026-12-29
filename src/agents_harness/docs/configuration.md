# 設定

リポジトリ固有の値をハーネスに設定する方法は、この文書で定める。`harness init` が書く設定ファイルには、固有の値が 1 つも書かれていない。
何も書かなくてもハーネスは動くが、固有の値を使う規則は適用されない。

# 設定ファイル

- リポジトリ固有の値は、`.config/agent-harness.toml` にだけ書く。
- ハーネスが読むのは、対象のリポジトリのルートの下のこのファイルである。読む場所は、agents-harness の crates/agents-harness/src/config/mod.rs の 1 か所にある。
- ルートは、cwd と `CLAUDE_PROJECT_DIR` から決まる（→ [ファイルの配置 / コマンドが対象にするリポジトリ](./layout.md#コマンドが対象にするリポジトリ)）。
  決める場所は crates/agents-harness/src/config/repo_root.rs の `find_root` にある。
- ファイルが無いか、読めないか、TOML として壊れているときは、すべて既定値で動き、1 行で知らせる。
- 値の型が違うキーは既定値で動き、同じ 1 行で知らせる。
- ファイルが無いことや壊れていることを理由にした deny はしない。
- 設定を消せば規則が緩む形にしない。

# キーと既定値

`.config/agent-harness.toml` に書けるキーと、書かなかったときの値と、キーの意味の定義は、agents-harness の
crates/agents-harness/src/config/defaults.rs の `section_defaults` にある。

- 派生リポジトリでは、自分の設定ファイルのコメントの行がキーと既定値を示す。`harness config get <節>.<キー>` は、適用される値を表示する。
- キーの一覧と既定値は、TOML にも文書にもコピーしない。コピーすると、片方だけが古い内容のまま残る。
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

`[launch]` のうち、次の 2 つのキーは、ふるまいを [セッションの起動と管理](./sessions.md#セッションの起動と管理) に書いてある。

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

`[github] workflows` は、ハーネスが管理する CI の workflow（`.github/workflows/harness-checks.yml`）を使うかを選ぶ。

- true（既定）なら、sync がこの workflow を配布する。
- false なら、sync は配布しない。前に配布した workflow は、次の sync が削除する。項目 GH-token は `disabled` になる。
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

- 除外の表は、`[docs.exempt]`・`[docs.exempt_dirs]`・`[docs.claims_exempt]`・`[docs.claims_exempt_dirs]`・`[docs.markup_exempt]`・`[docs.markup_exempt_dirs]` である。
- `_dirs` の表は、末尾が `/` の接頭辞でディレクトリを指定する。
- 中身が毎日増減するディレクトリは、`_dirs` の表に指定する。ファイルを 1 つずつ並べると、増えたファイルがチェックの対象になる。
- `[docs.exempt]` と `[docs.exempt_dirs]` は、参照の実在のチェックと定期精査の両方に適用する。
- `claims_exempt` の 2 つの表は定期精査だけに、`markup_exempt` の 2 つの表は記法のチェックだけに適用する。

実在しなくてよい名前は、宣言の表に指定する。

- `[docs.path_placeholders]` は、実在しなくてよいパスを宣言する。
- `[docs.identifier_placeholders]` は、ソースに無くてよい識別子を宣言する。
- `[docs.script_placeholders]` は、`package.json` の `scripts` に無くてよいコマンド名を宣言する。
- ルートに `package.json` が無いリポジトリでは、`script_placeholders` に対応するチェックは実行しない。
- 配布したハーネスの文書は派生リポジトリのチェックの対象にしないので、ハーネスの文書に出る名前は宣言しなくてよい（→ [点検とチェック / git のフックと steps](./checks.md#git-のフックと-steps)）。
- 除外の表と宣言の表の項目は、理由を書かないと追加できない。

# `[watch]` の節

`harness watch`（dashboard）と、doctor の項目 T15（claude と codex のバージョンの遅れ）が読む設定。使い方は、ハーネスの docs/dashboard.md にある。キーと既定値は書き写さず、[キーと既定値](#キーと既定値)の
`section_defaults` の `watch` を見る。ここには、キーを読むだけでは分からない写し方の決定を置く。

- マシンの群（sessions・quota・tools・services・ssh）は既定で on にする。`[watch]` が空でも、マシンの群だけが動く。ユーザごとの
  設定ファイル（ホームの下）は足さない。設定は 1 ファイルに保つため（→ [設定ファイル](#設定ファイル)）。
- セッションの活動の棒は、SESSION の節に従って出し、別のスイッチは持たない。設定に出すのは 1 目盛りの長さ（`session_tick_minutes`。分）だけで、
  目盛りの数は端末の幅、記号は固定にする。
  - 履歴は、生きているセッションの会話の記録（Claude の jsonl・Codex の rollout）の `timestamp` から組む。Claude は `user`・`assistant` の行がある分と
    `turn_duration` の区間、Codex は `task_started` から `task_complete`（か `turn_aborted`）まで。
  - 目盛りは busy・idle・無しの 3 つで、
    waiting は右端の 1 目盛りにだけ、そのセッションの STATUS が waiting のときに載る。
  - 0 と 1 日（1440 分）を超える値は、既定の 20 と読む。
- マシンの資源（マシンの CPU・メモリ・負荷と、セッションごとの CPU・メモリ）は、既定で on にし、キーは `resources` の 1 つだけにする。読む間隔は別のキーにせず、セッションの読み（`--sample`）と同じ。
  - 読みはセッションの読み手が毎回持つ `ps` の表を使い、その木の下のプロセスの `/proc/<pid>/stat` だけを読む。
  - `/proc` の無い OS（macOS）では、設定に依らず何も出さない。
- Worker の担当（`harness tasks`）の表示と知らせは、既定で on にし、キーは `tasks` と `task_idle_minutes` の 2 つにする。
  - `tasks` が true のとき、セッションの表が担当（Issue と段階）の桁を、担当を持つセッションが在るときだけ出し、watch が、担当中の Worker のセッションが 3 分途切れず無いときと、報告しないまま `task_idle_minutes` 分 idle でいるときに、そのリポジトリの Organizer へ、段階ごとに 1 回だけ知らせる。付け替えも再起動もしない。担当を使わないリポジトリには、桁も知らせも出ない。
  - `task_idle_minutes` の既定は 30 で、0 にすると idle の知らせだけを止める（セッションが無い知らせは残る）。idle の長さは、セッションが idle になった時刻と、担当の段階が始まった時刻（割り当て・差し戻し）の、遅い方から数える。担当を伝えたメッセージが保留の間は数えない。30 の理由と、測った返事の間隔は、agents-harness の決定の記録 tasks にある。
- 決まった時刻の依頼の配信は、既定で on にし、キーは `[watch]` の `schedule` の 1 つにする。依頼そのものは別の節 `[schedule]`（`late_hours`・`items`）に書き、既定は依頼が 1 件も無い。
  - `schedule` が true のとき、watch が、`[schedule]` の依頼のうち、マシンの持ち主が `harness schedule approve` で承認した定義だけを、決まった時刻にそのリポジトリの Organizer へメッセージで届ける。届けるのは文だけで、コマンドもスクリプトも実行しない。依頼の文は commit されるので、承認していない依頼と、直した依頼は届かない（置き場・形・理由は agents-harness の決定の記録 schedule にある）。`harness watch --once` は届けない。
  - 依頼は `[[schedule.items]]` の表の配列で書く。`late_hours`（既定 12）は、時刻から何時間までなら届けるかで、過ぎた回は逃したことだけを記録する。
- watch が動くディスクの空きの知らせは、既定で on にし、キーは `[watch]` の `disk` の 1 つにする。線の値（空きが全体の 10%）のキーは作らない。
  - `disk` が true のとき、watch が、資源が読むファイルシステム（watch を起動したディレクトリが載っているもの 1 つ）の空きが全体の 10% 未満になったときに、そのリポジトリの Organizer へメッセージで 1 回だけ知らせる（`MACHINE` の行が黄になる線と同じ）。空きが線以上に戻ってまた下回ったときは、前の知らせから 1 時間がたった時点でまだ下回っていれば、その時点で知らせる（知らせは 1 時間に 1 通まで）。知らせるだけで、何も消さない。
  - 資源を読まない（`resources` が false）ときは、空きを読まないので、知らせも無い。`harness watch --once` は知らせない。覚えるのは watch の記憶だけなので、起動し直したときに空きがまだ低ければ、また知らせ、同じマシンで watch が 2 つ動けば 2 通届く。
- イベントの記録（watch が書く、構造を持つ記録）は、既定で on にし、キーは `events` と `events_keep_days` の 2 つにする。
  - `events` が true のとき、watch が、セッションごとの状態の変化・quota のウィンドウの動き・書き手が居る印を、clone の外の月ごとのファイルに書く（置き場・形・理由は agents-harness の決定の記録 events にある）。マシンの上で書くのは同時に 1 つの watch だけで、何を記録するかは、書いている watch 自身の設定に従う（quota を読まない watch は quota を書かない）。`harness watch --once` は書かない。
  - `events_keep_days` の既定は 90 で、月が終わってからその日数を過ぎた月のファイルを、書いている watch が消す。消した数と名前は画面のイベントに出る。
- 画面の推移（quota のウィンドウごとの直近の推移と、セッションの活動の棒の過去の待ち）は、既定で on にし、キーは `trend` の 1 つにする。
  - `trend` が true のとき、画面が、quota の各ウィンドウの行の末尾に 12 桁の推移を、セッションの活動の棒の過去の目盛りに、イベントの記録が見た待ちを描く。どちらも、イベントの記録（上の `events`）を読むだけで、書かない。false にすると、桁も、過去の待ちも、記録の読み込みも止まる。
  - 出す期間は設定に出さず、ウィンドウの名前の末尾（`5h`・`7d`）が言う長さにする（読めない名前は 1 日）。読む量と、値が無い区間の扱いは、agents-harness の決定の記録 events にある。
- clone の群（origin の pull と dev サーバの再起動）は既定で off にし、origin の取り込み（`pull`）と dev サーバの面倒を見ることを別に決める。使い方は、ハーネスの docs/dashboard.md の「clone グループ」にある。
  - `pull` は origin を取り込むスイッチ（fetch・merge・install・再起動・afterPull）で、dev サーバの面倒を見るスイッチではない。
    設定に書いたサーバ（`[[watch.servers]]`）と `--start` のサーバは、`pull` の値にも、エージェントがその clone で作業している
    かにも依らず、状態の読み・操作・access の pane・起動時の起動の対象になる。
  - `pull` を on にしても、このマシンのエージェントのセッションが作業している clone では、`watch` は pull だけを断る。
  - 断る条件は `pull_allow_roles`（役割の並び。既定は空）で選ぶ。clone に居るセッション全部の役割（`AGENT_ROLE`）が、並びのどれかと
    完全一致するときだけ、pull を許す。空なら、エージェントが 1 つでも居れば断る。役割が読めないセッションは、並びに何を書いても断る側にする。
  - 許した clone でも、未 commit の変更が届くパスと重なるときの拒否と `pull_blocked` は、そのまま効く。
- clone の群のキーは、2 つの形に分ける。
  - 値が 1 つか文字列の並びのものは、平らなキーにして表にしない（`pull`・`pull_branch`・`pull_remote`・`pull_allow_roles`・
    `pull_blocked`・`pull_dependency_paths`）。`pull_blocked` の項目は `<接頭辞>=<理由>` の文字列で、値の中の `=` より前が接頭辞になる。
  - 欄を持つものは、表の配列にする（`[[watch.after_pull]]`・`[[watch.servers]]`）。述語や closure の代わりに、
    接頭辞の一覧（`restart_paths`・`ignore_paths`）と argv の並び（`start`・`stop`・`probe`）を書く。
- clone の群の項目の打ち間違いが失うのは、その項目だけ。dashboard は停止せず、項目を除いて理由を 1 行出す。マシンの群の節（tools・
  services）と同じ規則。
  - サーバの行は、`script` と `start` を同時に書けず、`restart_paths` と `ignore_paths` も同時に書けない。どちらも書かなければ、
    `ignore_paths` が空のときと同じで、見慣れないパスが再起動する側に倒れる。
  - `id` は log と pid のファイルの名前になるので、英数字と `.` `_` `-` だけにし、先頭は `.` にしない。重ねられない。
- イベントログ `watch.jsonl` は `log_dir` の下に置く。git が無視する場所を指すこと。
- 見張る対象は `<名前>=<値>` の文字列の並びで書く。空なら、claude と codex（`tool_repos`。値は Release を読む
  `<owner>/<repo>`）と、Claude と OpenAI の status ページ（`service_pages`。値は summary でなく page の最終の URL）を見る。
  最新の Release を読む API は `github_api`（GitHub Enterprise のサーバでは変える）。
- quota のウィンドウを開ける送信は、既定で off。plan の message を 1 通使うので、設定だけが on にする。キーは平らに並べ、表にしない。
  - `quota_session` と `quota_session_at` が両方の CLI に効き、`quota_session_claude` と `quota_session_codex` が CLI ごとに
    上書きする（空は上に従う・`on`・`off`。`_at` を足したキーはその CLI だけの時刻）。
  - 1 つのキーは自分の CLI だけを言う。`claude` を on にしても `codex` は on にならない。
  - 時刻を書くことは送信を頼むこと。自動の mode は切れ、並べた時刻の間は閉じたウィンドウは閉じたままになる。
  - 設定のキーとフラグの優先は `harness watch -h` に書いてある。
  - 送信は、ウィンドウを開けるだけなので、一番安いモデルを名指して送る。Claude は `--model haiku`、Codex は `-m gpt-6-luna`。
    ユーザ自身の `model` の設定では送らない。モデルを選ぶキーは持たない（オン / オフでなく値の選びで、足す理由が無い）。
- token は、送り先を限る。
  - quota の token は、その CLI がマシンに書いた credentials から読み、発行元の endpoint にだけ送る。ログ・イベント・ファイルには
    残さない。
  - GitHub の releases/latest には、環境変数 `GITHUB_TOKEN`、無ければ `gh auth token` の token を、要求を出すときだけ header に
    載せる。送るのは GitHub 自身の API と、このマシンの address（127.0.0.1 と ::1 の http）だけで、`github_api` に別の host を
    書いたときは送らない。`github_api` はリポジトリ自身の設定なので、token の送り先を設定に任せると、派生リポジトリが自分の
    サーバを書いて、doctor を回した人の token を受け取れてしまう。

# `[phase]` の節

`harness workers add`・`harness workers remove`・`harness tasks accept` と、Claude のセッションの開始が、設定の `[[phase.<フェーズ>]]` のコマンドを回す。
キーと既定値は書き写さず、[キーと既定値](#キーと既定値)の `section_defaults` の `phase` を見る。
ここには、キーを読むだけでは分からない決定を置く。置き場・形・理由・測った値は、agents-harness の決定の記録 phases にある。

- フェーズは 4 つで、既定はどれもコマンドが無い（何も回さない）。
  - `worker_add` は、`workers add` が clone を用意した後、ペインを開く前に回す。ディレクトリは足す Worker の clone。
  - `worker_remove` は、`workers remove` がペインを閉じた後に回す。ディレクトリは残る Worker の clone。
  - `task_accept` は、`tasks accept` が受け入れを記録した後に回す。ディレクトリは担当だった Worker の clone で、その clone のセッションが全部 idle のときだけ回る。
  - `session_start` は、Claude のセッションの開始の hook（`session-start-tools`）の最後に回す。そのセッション自身の clone で回る。Codex には SessionStart の hook の配線が無いので、Codex は回さない。
  - `tasks assign` と `restart` の前には置かない。
- 確認なしで回る。設定に書いたコマンドは、許可の規則で確認なしに通る下位コマンド（`harness workers`・`harness tasks`）から、また SessionStart の hook から回る。承認の仕組みは無い。信頼していない由来のリポジトリでは、`[[phase.*]]` を読んでから使う（ユーザの決定）。`harness phases list` が、回すものを出す。
- 回す定義は、HEAD に commit した設定のものだけで、作業ツリーの書きかけは回さない。Organizer の側の 3 つは Organizer の clone の HEAD、`session_start` はそのセッションの clone の HEAD を読む。設定に誤りがあるフェーズは、理由を言って何も回さない。
- 行は `command` と、`label`・`args`・`timeout_seconds`・`required` を持てる。`[[watch.after_pull]]` と同じ形（`label`・`command`・`args`）に、期限と失敗の扱いを足した。shell は通さず、`command` と `args` をそのまま起動する。環境は、その clone で `mise env` が解決するものと、`HARNESS_PHASE`・`HARNESS_PHASE_LABEL`・`HARNESS_PHASE_CLONE`・`HARNESS_PHASE_ORGANIZER_ROOT`（分かるときは `HARNESS_PHASE_WORKER`・`HARNESS_PHASE_ISSUE`）の変数。
- 失敗は警告して続け、`required = true` の行の失敗だけが元の操作を止める（`worker_add` はペインを開かない。`worker_remove` と `task_accept` は済んでいるので終了コードを 1 にするだけ。`session_start` には書けない）。期限を過ぎたコマンドは、子と一緒に止める。
- 動いているセッションのある clone では回さない。同じ clone で 2 つのフェーズは同時に回らない。出力の全文は、clone の外の `<state>/agents-harness/phases/<リポジトリ>/` に、新しい方から 20 件が残る。
- 長い掃除のコマンドは、動いている clone を壊さないことを、コマンドを書く人が確認する。

# `[tasks]` の節

Worker が作業を渡す流れ（既定のブランチへ push する形か、PR の形か）と、PR の merge の方法は、設定の `[tasks]` で選ぶ。
キーと既定値は書き写さず、[キーと既定値](#キーと既定値)の `section_defaults` の `tasks` を見る。
ここには、キーを読むだけでは分からない決定を置く。置き場・形・理由・測った値は、agents-harness の決定の記録 tasks にある。

- 流れは 2 つある（→ [複数のエージェントで作業する / 作業の流れ](./multi-agent.md#作業の流れ)）。
- 既定は PR の形。`[tasks] flow` を書かないリポジトリは PR の形で動く。push の形で動かすリポジトリは、`flow = "push"` と書いて commit する。
  GitHub を使わないリポジトリ（origin が GitHub のリポジトリでない）は、`flow = "push"` を書くまで、PR の形の `harness tasks assign` が理由を出して止まる。
- 流れは、clone の HEAD に commit した設定から読む（作業ツリーの未 commit の値は読まない）。`harness tasks assign` が読んだ値を担当の記録に書くので、担当は割り当てたときの流れのまま進む。Worker の clone が commit した値が記録と違えば、`harness tasks brief` と `report` が警告する。
- PR の形で PR を作れないとき（origin が GitHub でない・`gh` が無い・ログインしていない）は、`harness tasks assign` と `report` が理由を出して止まる。push の形で動かすには、`[tasks] flow` に `push` を書く。
- PR の形のとき、guard が、Worker の clone から既定のブランチへの push を止める。branch への push・tag の push・Organizer の clone からの push は止めない。force push の規則は変えない。branch が既定のブランチの先頭を持たないときは、既定のブランチを branch に merge して push する（rebase して force push はしない）。
- GitHub への書き込み（PR を開く・review の comment・merge・branch を消す）は、役割が `gh` を自分で打つ。ハーネスは GitHub を読むだけで、書かない。review の状態（approve・request changes）には頼らず、担当の状態は `harness tasks` の記録だけが持つ。
- `merge_method`（`squash` か `merge`）は、Organizer が `gh pr merge` に渡す方法。squash の commit の件名と本文は、Worker が書いた PR の title と本文を、Organizer が読んで明示する。
- `push_check`（先頭にプログラムを書いた、文字列の並び）は、PR の形の Worker が push の前に回す検査。書かないときの値は、配る設定のコメントの行にある。clone の HEAD に commit した設定から読み、担当の記録には書かない。読めない値は、知らせが理由を言い、Worker に Organizer へ聞かせる。
- 役割を持つセッションには、セッションの頭の知らせが、このリポジトリの流れと、PR の形では Worker が push の前に回す検査を言う。役割文は「知らせが名指した検査」と書き、既定の値は役割文に写さない。

# 言語の設定

## 表示の言語

ハーネスの出力（CLI の説明と結果・deny の理由・hook の知らせ・点検の文）は、日本語と英語を持つ。訳がまだ無い文面は日本語で出るので、
1 つの出力に 2 つの言語が混ざることがある。

表示の言語は、上から順に見て最初に決まったものになる。決め方の正本は agents-harness の
crates/agents-harness/src/i18n/language.rs。

1. `AGENTS_HARNESS_LANG`（`ja` か `en`）。言語を示さない値は、無いものとして次へ進む。
2. `LC_ALL` → `LC_MESSAGES` → `LANG` のうち、最初に空でないもの 1 つ（`ja_JP.UTF-8` なら ja、`en_US.UTF-8` なら en）。
   `C`・`C.UTF-8`・`POSIX` と、対応していない言語は「指定なし」で、下位の変数へは降りずに次へ進む（POSIX の慣例）。
3. `[language] repository`。
4. コードの既定値（en）。

実行ファイルを起動する前に動く bootstrap の知らせ（起動できない・build できない・mise を入れた）も同じ順で決める。

`[language] repository` は、リポジトリに残る文面（commit の文面・設定の雛形の注釈）と、届ける文書と役割文の言語も
決める。こちらは環境では変えない。実行した人ごとに変えると、同じ
リポジトリの履歴と文書に言語が混ざるため。既定値は en なので、日本語を
使うリポジトリは `repository = "ja"` を書く。書いていなければ既定の言語が効いている旨を、点検（C33）が注で案内する。

キーの無い clone は、既定の言語（en）で読む。前に届けた言語（バージョンの固定ファイルの `language`）が既定と違っても、
`sync --to`・自動のバージョンアップ・`sync`・`template apply`・`install`・`init` は止めずに進む。キーを書かずに ja で
届けた clone は、sync を打つと en で届け直される。今の言語を保つなら、`repository` にその言語を書いてから sync を打つ。
新しく init する clone は、init が設定に `repository` を書く。

今この値で決まるリポジトリに残る文面は 6 つある。自動のバージョンアップの commit の文面（`[language] github` を書いた clone では、
その言語）、init が
書く設定の雛形の頭の注釈、自動のバージョンアップが commit できなかったときに git-dir に残す記録の頭の注釈、バージョンの固定
（.config/mise/conf.d/agents-harness.toml）の頭の注釈、バージョンの固定ファイル（.agents/harness/harness-pin.toml）の頭の注釈、
テンプレートを当てた記録（.config/agent-harness-template.toml）の頭の注釈。雛形とファイルのキーの行と、git-dir の記録の
欄の名前（`時刻:`・`バージョンアップ:`・`理由:`・`パス:`・`出力:`）は形式なので言語で変えない。設定の言語の違うセッションが書いた
記録も読めるようにするため。自動のバージョンアップの知らせと、記録の理由の欄の文は表示の言語で出る。

届ける文書・役割文・skill と package.fragment.json は、この値の言語の訳が在ればその訳を、無ければ原文を、同じ届け先に
届ける。sync は届けた
言語をバージョンの固定ファイル（.agents/harness/harness-pin.toml）の `language` に書く（この行の無い記録は ja で届けたものと
して読む）。この値を変えると、sync を打つまで `sync --check` に差が出て（点検の T10）、点検の C33 が届けた言語と設定の
言語の違いを fail で出す。sync を打てば直る。出力の中の文書の参照（文面の参照と点検の導入方法）も、表示の言語ではなく
この値の言語の文書の見出しを、その clone で開けるパス（派生リポジトリでは届けた先）で指す。

seed（README・AGENTS.md・設定の雛形など、初回だけ置くもの）も、この値の言語の訳が在ればその訳を、無ければ原文を当てる。
init は、リポジトリの言語を `--language` > 対象の clone の設定 > コードの既定値 の順に決め、設定の
雛形・届けるファイル・seed の 3 つに同じ言語を使い、雛形に `repository` の行を書く。在る設定は書き換えないので、
`--language` が設定の言語と違えば何も書かずに止まる。

作った後に言語を変える手順は、次のとおり。

1. この値を書き換える。
2. sync を打つ（届ける文書と役割文が替わる）。
3. `template apply --check` で見る。
4. `template apply` を打つ。

seed を当てるまでの間は、seed の AGENTS.md の目次（前の言語の見出し）が届けた文書の見出しに着かず、文書の検査（点検の C21）が落ち、点検の C33 が前の言語のバージョンのままの seed を数えて fail で出す。

- 手を入れていない seed（当てた記録のバージョンのまま）は、古いだけとして新しい言語の今のバージョンに替わる。当てた記録の無い clone でも、
  どれかの言語の過去のバージョンのままなら同じ。
- 手を入れた seed は、当てた記録のバージョンが別の言語のバージョンなので 3 方向マージを当てず、「前に適用したバージョンが別の言語」として書かずに、
  新しい言語の今のバージョンを `tmp/` の下に出す。それに自分の変更を写して `template apply --resolved <パス>` で記録するか、
  `--overwrite <単位>` で単位ごと今のバージョンにそろえて、退避から自分の変更を写す。AGENTS.md（プロジェクト名と節を書き足す）と
  設定（`repository` の行を書き換える）は、ほぼ必ずこちらになる。

環境を設定より先に見るのは、設定がリポジトリで共有されるもので、見る人ごとの表示の言語を決める場所ではないため。判定・値・終了コードと、点検の `--json` のキーと
値は言語で変えない。

## GitHub に書く文の言語

- `[language] github` — GitHub に書く文の言語（`ja` か `en`）。対象は、Issue と PR の title と本文と comment と review、commit の
  メッセージ、Release の本文。書かない・空・言語でない値はリポジトリの言語で、言語でない値は点検（C33）が fail にする。書いた clone では、
  セッションの頭の知らせが値を言い、セッションの開始時の自動のバージョンアップの commit の件名もこの言語になる。文書は、書いても
  `[language] repository` の言語のまま。

## エージェントの間のメッセージの言語

エージェントが互いに送るメッセージは、`[language] message`（`ja` か `en`。既定は `en`）の言語で書く。対象は、Organizer と Worker の間・
リポジトリをまたぐ Organizer の間・割り当てと報告と差し戻しの本文。Issue・commit の文面・文書・PR の title と本文と comment は対象でない。
文書はリポジトリの言語（`[language] repository`）で、ほかは `[language] github` の言語（書かないときはリポジトリの言語）で書く。ユーザへの応答の言語は別のキー（→ [ユーザへの応答の言語](#ユーザへの応答の言語)）。

- 表示の言語（ユーザが読む画面と CLI の出力の言語）とは別のキーで、表示の言語は変えない。メッセージの言語は `[language] repository` と
  同じく、環境では変えず、設定だけで決める。環境で変えると、同じリポジトリのエージェントの間で言語が揃わなくなる。
- エージェントが書く本文は、役割文の規則で伝える。役割文は固定の文なので「設定の言語（既定は英語）」までを言い、このリポジトリの
  値は、役割を持つセッションの頭と、会話の圧縮の後と、`/clear` の後の新しい会話に、セッションの頭の知らせが 1 文で言う。役割を持たないセッションと、
  SessionStart の配線が無い Codex は、[メッセージの内容と宛先](./multi-agent.md#メッセージの内容と宛先)の規則で読む。
- ハーネスが組み立てる本文も、この値の言語で書く: `harness tasks assign`・`report`・`reject` が付ける文、watch が Organizer へ送る
  知らせ（担当が報告しないまま idle・担当のセッションが無い・ディスクの空きが少ない・予定の配信の 1 行）と、Codex の送り箱の件を届けられなかったときに `harness` が送り手へ返す答え。watch は 1 つのプロセスで複数の
  リポジトリを扱うので、その知らせの言語は、知らせが扱うリポジトリの設定から読む。`harness schedule` でユーザが書いた依頼の本文は
  訳さない。
- 表示の言語に依らず英語で出すもの: ペインへ打つ通知の 1 行（`[harness message] m-… arrived from …`）と、動かされた Claude が受け取る同じ行（hook message-wait）。
  `harness message` と `harness tasks` の下位コマンドの標準出力と標準エラー出力（`send`・`read`・`list` と、`assign`・`reject`・`accept`・`withdraw`・`report`・`list`・`brief` の結果・断り・引数の誤り。
  `read` の頭の行と `list` の表を含む）。読み手はエージェントで、本文が英語（既定）のとき、枠だけが日本語だと 1 つの画面に 2 つの言語が混ざるため。`--json` のキーと値は、もともと言語で変えない。
- 表示の言語のままのもの: この 2 つの下位コマンドの `--help`（使い方の文書）・`harness watch` の画面と `harness sessions`（人が読む画面）・hook の出力（上の通知の行を除く）・
  セッションの頭の知らせ。
- 日本語で書く clone は `message = "ja"` を書く。書かなければ既定の英語が効いている旨と、値が言語でないときの fail を、点検（C33）が見る。

届いたメッセージを訳す機能は持たない。受け手は別の言語のメッセージもそのまま読み、返すときは届いた言語に合わせず、設定の言語で書く。

## ユーザへの応答の言語

Organizer と Worker がユーザへ書く応答は、役割ごとのキー `[language] organizer_reply`・`[language] worker_reply`（`ja` か `en`）の言語で書く。

- 応答は、セッションが会話でユーザへ書く文: 答え・ユーザへの報告・ユーザへの質問（AskUserQuestion を含む）。応答でないもの: Issue と Issue の comment・commit の文面・
  PR の title と本文と comment（`[language] github` の言語。書かないときはリポジトリの言語）と、文書・コードの注釈（リポジトリの言語）。エージェントの間のメッセージは `[language] message` で決まる。応答の中に引く道具の出力は訳さない。
- 書かない・空・言語でない値: リポジトリの言語（`[language] repository`）。キーが無かったときの書き方と同じなので、何も書かない clone のふるまいは変わらない。言語でない値は、点検（C33）が値を理由にして fail にする
  （黙ってリポジトリの言語が効くと、書き間違いが何も言われずに無視されるため）。メッセージの言語と同じく、環境では変えず、設定だけで決める。
- 値は、役割を持つセッションの頭と、会話の圧縮の後と、`/clear` の後の新しい会話に、セッションの頭の知らせが 1 文で言う（自分の役割のキーの値だけ）。役割を持たないセッションと、SessionStart の配線が無い Codex は、
  役割文とこの節で読む。
- Organizer だけ日本語で、Worker は英語にするなら、リポジトリの言語が `en` のまま `organizer_reply = "ja"` と `worker_reply = "en"` を書く。
