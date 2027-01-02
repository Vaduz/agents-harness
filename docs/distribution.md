# 派生リポジトリへの配布

派生リポジトリがハーネスを受け取り、固定したバージョンを起動し、バージョンアップする仕組み。

## 1 つのバージョンが使われるまで

1. Release の手順が、tag を付けた commit から実行ファイルをビルドし、GitHub の Release に置く（→
   [docs/release.md / バージョンと tag](./release.md#バージョンと-tag)・
   [docs/release.md / Release のアセットをビルドする](./release.md#release-のアセットをビルドする)）。
2. `harness init` か `harness sync --to` が、その tag を派生リポジトリの mise の設定に書く。これがバージョンの固定である（→
   [バージョンの固定](#バージョンの固定)）。
3. 固定したバージョンがマシンに無ければ、mise が Release からダウンロードしてインストールする。同じマシンの clone は、インストールした
   1 つを共有する。
4. ホストのフックと git のフックは bootstrap を起動し、bootstrap が固定したバージョンの実行ファイルを起動する（→ [bootstrap](#bootstrap)）。
   人とエージェントは `harness` を名前で実行する（→ [サブコマンドの実行方法](#サブコマンドの実行方法)）。
5. `sync` が、そのバージョンに同梱したファイルを clone に書く。派生リポジトリはそれを commit する（→
   [派生リポジトリが持つもの](#派生リポジトリが持つもの)）。
6. 新しい Release が出ると、セッションの開始時のフックが、push の形ではバージョンアップし、PR の形では知らせる（→
   [バージョンアップ](#バージョンアップ)）。

# 配布の方式

ハーネスの本体は Rust の単体の実行ファイル `harness` で、mise の github backend（`github:Vaduz/agents-harness`）が GitHub の
Release から取得する（→
[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)・
[docs/decisions/architecture.md / ハーネスは Rust の実行ファイルで、配布は mise の github backend にする](./decisions/architecture.md#ハーネスは-rust-の実行ファイルで配布は-mise-の-github-backend-にする)・
[docs/architecture.md / package の構成と名前](./architecture.md#package-の構成と名前)）。

- 派生リポジトリに `harness` の実行ファイルは commit しない。clone に置くのは、固定したバージョンを起動する sh の bootstrap
  （`.agents/harness/bin/bootstrap`）と、そのバージョンに同梱したファイルである。
- 派生リポジトリでは mise が必須である。無ければ bootstrap がインストールする（→ [bootstrap](#bootstrap) の
  [mise の導入](#mise-の導入)）。
- ハーネスの起動に Node と bun は要らない。TypeScript のチェッカーは bun で実行する（→
  [docs/architecture.md / TypeScript のチェッカー](./architecture.md#typescript-のチェッカー)）。
- ユーザの環境の CLI も mise の github backend でインストールする（→
  [docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)）。ハーネスをまだ入れていないリポジトリでは、
  その CLI で `harness init` を実行する。

## CI でハーネスを入れる

- ハーネスをインストールするステップの env に、job の token を `MISE_GITHUB_TOKEN` として渡す。github backend は Release の
  アセットを GitHub の API で取得し、token の無いリクエストは IP ごとの上限を受ける。
- secret は追加しない（→
  [docs/decisions/sync.md / CI でハーネスを入れる工程は job の token を渡し、secret を使わない](./decisions/sync.md#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)・
  [docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)・
  [設定 / [github] と [node] の節](../src/agents_harness/docs/configuration.md#github-と-node-の節)）。

## 対象の環境

- Linux は x86_64 と aarch64 の gnu が対象で、glibc は release-assets の `GLIBC_VERSION` 以上が要る（→
  [docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。
- macOS は aarch64 の apple-darwin が対象である。
- Windows と x86_64 の macOS 向けの Release のアセットは無い。

# バージョンの固定

派生リポジトリのバージョンの固定は、mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の `[tools]` の 1 行
（`"github:Vaduz/agents-harness" = "<tag>"`）にある（→
[docs/decisions/sync.md / バージョンの固定は conf.d の 1 行で持ち、mise where で置き場を引く](./decisions/sync.md#バージョンの固定は-confd-の-1-行で持ちmise-where-で置き場を引く)）。

- この行は `init` と `sync --to`（自動のバージョンアップを含む）が書く。同梱したファイルと一致させる対象ではない。
- 固定は tag だけで持つ。commit の SHA と、clone ごとの環境は持たない。
- ハーネスのリポジトリには、この行を置かない。置くと、名前で実行する `harness` が、開発中の clone ではなく公開した
  バージョンを起動する。

## 固定の値の書き方

- 値は tag の名前のまま（`v1.0.0`）で書く。固定とインストールしたバージョンを比較するときは、先頭の `v` を外して比較する（→
  [docs/decisions/sync.md / conf.d の固定のバージョンは tag の名前（v 付き）にそろえて書く](./decisions/sync.md#confd-の固定のバージョンは-tag-の名前v-付きにそろえて書く)）。
- prerelease のバージョン（`v1.0.0-rc.1`）は固定できない。`sync --to`（`--check` を付けても）と `init` は、理由を出して終了コード 1 で
  終わり、何も書かない（→
  [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。

## 固定ファイルの記録

`.agents/harness/harness-pin.toml` は、ファイル名は pin だが、バージョンは持たない。持つのは次の 2 つで、形の定義は
`crates/agents-harness/src/pin/files.rs` にある。

- `delivered` — 前回配布したファイルの一覧。
- `language` — 配布した文書の言語。

`sync` はこの 2 つだけを書き換え、ほかのキーとコメントは残す。

# 取得元の制限

取得元はツールの名前で決まる。bootstrap と `harness` は `github:Vaduz/agents-harness` を固定で持ち、`conf.d` からはバージョンだけを
読む。`conf.d` に取得元を書く形は無い。固定ファイルに別のツールが書かれないように、次の 2 つで守る。

- guard は、.config/mise/conf.d/agents-harness.toml への書き込み・削除・移動と、git の `rm`・`mv`・`checkout`・`restore` を止める。
  - このファイルを書く `init` と `sync` は、ハーネスのコードが直接書くので、guard を通らない。
  - `AGENT_GUARD_OK=1` を付けても止める。
  - guard が見るのは、コマンドの 1 つの区切りにパスの全体がある形だけである。`cd` でディレクトリを移ってからファイル名で書く形と、
    コピー先に `conf.d` のディレクトリを指定する形は止めない。
  - 実装は `crates/agents-harness/src/hooks/guard/mise_pin.rs` にある。
- `harness doctor` の T13 は、`harness` という名前の実行ファイルを持つツールが `github:Vaduz/agents-harness` だけであることを、
  `mise bin-paths` で確認する（→ [docs/doctor.md / T グループ（ハーネス自身の整合）](./doctor.md#t-グループハーネス自身の整合)）。

# bootstrap

bootstrap は、固定したバージョンの `harness` を起動する POSIX の sh である。派生リポジトリでは
`.agents/harness/bin/bootstrap`、ハーネスのリポジトリでは `src/agents_harness/bin/bootstrap` にある。短く保つ（行数の上限は
`crates/agents-harness/tests/bootstrap.rs` が持つ）。名前を `harness` と分ける理由は
[docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)。

## 起動の順

1. 呼び出し元の `PYTHONPATH` を外し、`MISE_USE_VERSIONS_HOST=false` を export する（→
   [呼び出し元の環境変数](#呼び出し元の環境変数)）。
2. mise を探す。PATH に無ければ、`~/.local/bin/mise`・`/usr/local/bin/mise`・`/usr/bin/mise` の順に見る。
3. ハーネスのリポジトリ（`crates/agents-harness/Cargo.toml` に `name = "agents-harness"` の行がある）では、
   `target/debug/harness` を使い、手順 7 に進む。ビルドする条件は
   [docs/development.md / 開発用のビルドと bootstrap](./development.md#開発用のビルドと-bootstrap)。
4. 派生リポジトリで mise が無く、条件が合えば、mise をインストールする（→ [mise の導入](#mise-の導入)）。クラウドのセッションの
   ハーネスのリポジトリでも、ビルドの前にインストールする（→ [クラウドのセッション](#クラウドのセッション)）。クラウドの
   セッションでは、続けて mise のグローバルの設定で versions host を無効にする（→ [エージェントのシェルの mise](#エージェントのシェルの-mise)）。
5. `conf.d` の固定の行からバージョンを読み、`mise where github:Vaduz/agents-harness@<バージョン>` でインストール先の
   ディレクトリを取得する（→ [バージョンを明示して取得する](#バージョンを明示して取得する)）。
6. 取得に失敗すれば、同じバージョンで `mise install` を実行し、`mise where` をやり直す。これも失敗し、固定の行からバージョンを
   読めていれば、手順 5 と 6 を mise の設定を読まずにもう一度行う（→
   [衝突のマーカーがある固定ファイル](#衝突のマーカーがある固定ファイル)）。呼び出しが `hook guard` のときは、どちらの場合も
   `mise install` を実行せず、`mise where` だけを行う（→ [起動できないときの guard](#起動できないときの-guard)）。呼び出しが
   `install` で、ディレクトリはあるがその中の `harness` が無いか実行できないときは、`mise install --force` でインストールし直す。
7. 呼び出しが `hook message-*` で、実行ファイルがそのフックを持たなければ、何もせず終了コード 0 で終わる。これらのフックは終了
   コード 2 でエージェントの次のターンを始めるので、知らないフックの名前に 2 を返すバージョンには渡さない。
8. 実行ファイルを実行できれば、`AGENTS_HARNESS_PINNED=1` を付けて exec する。この変数があると、起動した `harness` は
   bootstrap へもう一度引き継がない。
9. 実行できなければ、次の[起動できないとき](#起動できないとき)の扱いをする。

`<ディレクトリ>/harness` は直接起動し、`mise exec` は使わない。`mise exec` は呼び出しごとの時間が長く、固定したバージョンが
無ければインストールに進むためである（mise 2026.10.17 で確認）。

## 起動できないとき

起動できない原因は次のどれかである。

- mise が無く、インストールしなかったか、インストールできなかった。
- 固定したバージョンがマシンに無く、`mise install` が失敗した（ネットワークが無い・GitHub のリクエストの上限に達した・その tag が
  無い）。
- 固定の行からバージョンを読めず、mise も clone の設定からバージョンを決められない。
- 固定したバージョンがマシンに無く、呼び出しが `hook guard` である。guard はインストールしない。
- インストール先のディレクトリはあるが、その中の `harness` が無いか、実行できない。mise はこのディレクトリをインストール済みと
  数えるので、`bootstrap install` だけが `mise install --force` でインストールし直す。ほかの呼び出しはディレクトリに触れない。

`mise install` が失敗した理由は mise が標準エラー出力に出す。その後の扱いは呼び出しごとに違う。

- `hook guard` — PreToolUse に deny を返して終了コード 0 で終わる。deny の理由の内容と、通すコマンドは
  [止めるフックと止めないフック / guard を起動できないとき](../src/agents_harness/docs/hooks.md#guard-を起動できないとき)にある。通すコマンドには、
  何も出さずに終了コード 0 で終わる。ハーネスのリポジトリで通すコマンドは
  [docs/development.md / ハーネスをビルドできないとき](./development.md#ハーネスをビルドできないとき)にある。
- ほかのフック — 理由と、導入のコマンドを単独で実行することを 1 行、標準エラー出力に出して、終了コード 0 で終わる。
- それ以外（ターミナルのコマンド・git のフック・npm の scripts・CI のステップ） — 同じ 1 行を出して、終了コード 1 で終わる。
  - git の pre-commit は commit を止める。
  - commit-msg と pre-push は、公開しない名前の一覧があるマシンでだけ bootstrap を起動する。一覧の無いマシンでは、push は
    止まらない。

guard を止める側にする理由は、固定したバージョンを消すか壊すだけで、止める規則がすべて適用されなくなることを防ぐためである（→
[設定 / 設定ファイル](../src/agents_harness/docs/configuration.md#設定ファイル)・
[docs/decisions/hooks.md / guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す](./decisions/hooks.md#guard-を起動できないときは-bootstrap-が-deny-を返し導入のコマンドだけを通す)）。

ハーネスのリポジトリでは、ビルドに失敗したときのふるまいが加わる。

- CLI は、古い実行ファイルが残っていても、直し方を出して終了コード 1 で終わる。
- フックは、古い実行ファイルがあればそれで続け、無ければ上の扱いになる。

## mise の導入

bootstrap が mise をインストールするのは、次の 3 つがそろうときだけである。

- mise が、PATH にも[起動の順](#起動の順)の 3 つのパスにも無い。
- 呼び出しが CLI か `hook session-start-tools`（timeout 600 秒）である。
- `curl` がある。

インストールは公式のインストーラ（`curl -fsSL https://mise.run | MISE_INSTALL_HELP=0 sh`）で行う。インストール先は
`${MISE_INSTALL_PATH:-~/.local/bin/mise}` である。インストーラの出力は標準エラー出力に流し（フックの標準出力は JSON を返すのに使う）、
インストールしたことを 1 行出す。`curl` が無いかインストールに失敗すれば、[起動できないとき](#起動できないとき)の扱いになる。
Codex の sandbox にはネットワークが無いので、そこでも同じになる。

guard とほかの短いフックは mise をインストールしない。固定したバージョンの `mise install` は、mise があれば `hook guard` を除く
どの呼び出しでも行う。通常は、セッションの開始時の `session-start-tools` が先にインストールする。

クラウドのセッションのフック（`session-start-remote`）は mise をインストールせず、`[node] install` のコマンドを実行する。

## クラウドのセッション

Claude Code on the web のセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）では、api.github.com はセッションに付けた
リポジトリにしか応答せず、公開のリポジトリも 403 になる（Claude Code 2.1.358、mise 2026.12.22、2027-01-01 に確認）。
`MISE_USE_VERSIONS_HOST=false` の mise は GitHub からツールを取得できないので、次のインストールだけは mise の versions host に
問い合わせる（`true`。→
[docs/decisions/sync.md / クラウドのセッションではハーネスが宣言した名前だけを versions host に問い合わせる](./decisions/sync.md#クラウドのセッションではハーネスが宣言した名前だけを-versions-host-に問い合わせる)）。
クラウドでないセッションのふるまいは変わらない。

- bootstrap の、固定したバージョンの `mise install`。固定の行からバージョンを読めないときは問い合わせない。
- `harness` の、バージョンを付けたハーネスのインストール（`harness install`・`sync --to`）。
- `hook session-start-tools` の、linter とカバレッジのツールのインストール。対象は実行ファイルに同梱した `src/agents_harness/harness-tools.toml` に
  ある名前だけで、バージョンは clone の mise の設定が求めるもの（無ければ同梱の値）を指定する。ほかの名前は、問い合わせない
  別の `mise install` でインストールする。

どれも `MISE_NO_CONFIG=1` を付け、ツールをバージョン付きで指定する。mise はインストールの後に設定のツール全体のバージョンを
解決するので、設定を読ませると、リポジトリだけが宣言した名前も versions host に送るためである（mise 2026.12.22 で確認）。
attestation の確認は省かない。

ハーネスのリポジトリの bootstrap は、ビルドの前に、追跡する 2 つの宣言（`.config/mise/conf.d/harness-tools.toml` と
`.config/mise/conf.d/rust-dev.toml`）のツールを、versions host に問い合わせる 1 回の `mise install` でインストールする。このリポジトリは
公開なので、2 つのファイルの名前は公開の名前である。mise にはこの 2 つだけを読ませる（`MISE_OVERRIDE_CONFIG_FILENAMES`・
存在しないパスを指す `MISE_GLOBAL_CONFIG_FILE` と `MISE_SYSTEM_CONFIG_DIR`・空の `MISE_ENV`・clone の親を指す
`MISE_CEILING_PATHS`）。`rust` は component と target の指定を
持つので、名前を並べる形でなくファイルを読ませる。`rust` のバージョンの一覧は、versions host を使わないと api.github.com から
取得するので、クラウドではインストールできない（mise 2026.12.22 で確認）。この扱いはハーネスのリポジトリだけのもので、派生
リポジトリの同じ名前のファイルは問い合わせない。

`mise latest` は問い合わせないので、`Vaduz/agents-harness` を付けていないセッションでは最新の Release が分からず、自動の
バージョンアップは行われない。

`session-start`（timeout 15 秒）と `session-start-remote` は、mise のインストールもビルドも待てない。クラウドのセッションでは、
bootstrap が 2 つのフックの開始時に clone の git ディレクトリ（linked worktree では、その worktree のもの）に印のファイルを置き、
`harness` を起動する直前に消す。クラウドでないセッションは何も書かない。`hook session-start-tools` は、開始時に `harness` を
起動できなかったときだけ印を読み、インストールの後に次のように行って印を消す。

- `session-start-remote` の印があれば、`[node] install` を hook の残り時間の中で実行する。実行していないか、終わらないか、
  失敗したときは、1 行で知らせて、手動で実行するコマンドを出す。
- `session-start` の印があれば、`session-start` の内容を自分の出力に加える。

クラウドのセッションは見ている人がいないので、開始時に準備できなかった分は、人への知らせ（`systemMessage`）に加えて、エージェントの
文脈（`additionalContext`）にも入れる（→
[docs/decisions/hooks.md / クラウドのセッションの開始で準備できなかった分はエージェントにも伝える](./decisions/hooks.md#クラウドのセッションの開始で準備できなかった分はエージェントにも伝える)）。

- `[node] install` は、`session-start-remote` が実行しても `session-start-tools` が実行しても、同じ 1 行（理由と、手動で実行する
  コマンド）を出す。`session-start-remote` は、フックの timeout（600 秒）より短い 570 秒から bootstrap がかけた秒数を引いた時間で
  打ち切り、コマンドが失敗しても終了コード 0 で終わる。
- `[node] install` には、`CLAUDE_ENV_FILE` として専用のファイルを渡し、内容をフックの環境ファイルに追記して、結果と一緒に記録する。
  `/clear` の後の会話は環境ファイルが空になるので、`session-start` が記録の行を追記し、開始の時点で終わっていなかったときは知らせる。
  コマンドは実行し直さない。`[[phase.session_start]]` の行が書いた環境は戻さない（→
  [docs/decisions/hooks.md / クラウドの /clear の後はセッションの開始で [node] install が書いた環境を戻す](./decisions/hooks.md#クラウドの-clear-の後はセッションの開始で-node-install-が書いた環境を戻す)）。
- `session-start-tools` は、linter とカバレッジのツールと文書の検索の辞書の失敗の行と、`[[phase.session_start]]` の警告の 1 行目を
  入れる。失敗した行には、そのコマンドを手動で実行するコマンドとして付ける。コマンドの出力は入れない。
- うまくいった開始は、文脈に何も加えない。クラウドでないセッションの出力は変わらない。
- `harness` を起動できないときは、bootstrap が標準エラー出力に 1 行を出すだけで、文脈には入らない。エージェントは、guard の deny で
  知る。

開始時に `harness` を起動できた場合（cache されたコンテナなど）は、残った印を読まないので、同じ内容は 2 回出ない。bootstrap は
自分がかけた秒数も渡し、`session-start-tools` と `session-start-remote` は自分の時間の予算から引く。クラウドのセッションでは、bootstrap は mise のある
ディレクトリを `harness` の PATH の後ろに加える。

クラウドの環境のネットワークの設定は、次の host を許可する必要がある。既定の許可の一覧（Limited で package manager を許可した形）には
どれも無い（公式の文書 https://code.claude.com/docs/en/cloud-environments.md の domain の一覧を 2027-01-01 に確認）。起動できないときの
知らせと guard の deny は、この 5 つの host の名前を出す。

- `mise.run` と `mise.jdx.dev` — mise のインストール。
- `mise-versions.jdx.dev` — versions host。
- `tuf-repo.github.com` — ハーネスの attestation の確認。
- `tuf-repo-cdn.sigstore.dev` — linter のツールの attestation の確認。拒むと、linter のインストールが失敗する。

linter のツールのインストールが失敗するか時間内に終わらないときの知らせも、クラウドのセッションでは、この 5 つの host の名前と、
新しいセッションを開始することを出し、`mise install` のコマンドは出さない。失敗の原因がネットワークの設定にあるときは、手動の
コマンドも同じ host に接続できずに失敗するためである。

1 つずつ拒む proxy の下で、mise 2026.12.22 で確認した（`mise.run` と `mise-versions.jdx.dev` は、取得元そのものなので拒んでいない）。

クラウドのセッションはリポジトリを単独で clone するので、clone の並びからは Worker の clone と判定されない。流れが PR の形の
リポジトリでは、guard が、クラウドのセッションから既定のブランチへの push を止める。対象は、設定ファイルを HEAD に commit した
clone である（→
[docs/decisions/guard.md / クラウドのセッションからの既定のブランチへの push も、流れが PR の形なら止める](./decisions/guard.md#クラウドのセッションからの既定のブランチへの-push-も流れが-pr-の形なら止める)）。

### エージェントのシェルの mise

エージェントが自分のシェルで起動する mise も、versions host に問い合わせない。mise の既定は問い合わせる側（`true`）なので、
bootstrap がクラウドのセッションの mise のグローバルの設定に `use_versions_host = false` を書く（→
[docs/decisions/sync.md / クラウドのセッションでは mise のグローバルの設定で versions host を無効にする](./decisions/sync.md#クラウドのセッションでは-mise-のグローバルの設定で-versions-host-を無効にする)）。

- 書くのは、CLI と `hook session-start-tools` の呼び出しで、mise を見つけるかインストールした直後、どのインストールよりも前である。
- グローバルの設定ファイルか、`/` で実行した `mise settings ls` に `use_versions_host` の値があれば、書かない。ユーザか環境の setup script が書いた値は残る。
- 書けないときは、標準エラー出力に 1 行出して、呼び出しを続ける。
- 上に挙げたインストールは `MISE_USE_VERSIONS_HOST=true` を付けるので、この設定より優先される。
- 値が書かれた後の呼び出しは、mise のグローバルの設定ファイル（`config.toml`）にキーがあることを読むだけで、mise を起動しない。
  キーがほかの設定ファイルにあるときは、`mise settings ls` を実行する。`bootstrap version` の所要時間の中央値は、この処理が無い形で
  31.3 ミリ秒、毎回 `mise settings ls` を実行する形で 36.2 ミリ秒、ファイルを先に読む形で 31.7 ミリ秒だった（mise 2026.12.22、WSL2、
  各 30 回、2027-01-01。クラウドのセッションでは `bootstrap version` を測っていない。`mise settings ls` 1 回は 7〜9 ミリ秒だった）。guard などの timeout が短いフックでは読まない。
- クラウドでないセッションでは書かない。

このため、クラウドのセッションのエージェントのシェルでは、GitHub の API を使うツールを素の `mise install` でインストールできない。
api.github.com を拒む proxy の下で確認した結果は次のとおりである（mise 2026.12.22、2027-01-01。実際のクラウドのセッションで
確認したのは、このうち `shellcheck` の失敗だけである）。

- 失敗した — `shellcheck`・`ruff`・`taplo`・`actionlint`・`uv`（aqua backend）、`github:` backend、`bun`、`python`、`rust`。
  `yamllint` は `uv` が無いので失敗した。
- 成功した — `node`・`go`・`zig`・`npm:prettier`。

`[node] install` のコマンド（`hook session-start-remote` が実行する）と、`harness` が起動するほかのコマンドは、versions host が
`false` の環境を受け継ぐ。新しいコンテナの `[node] install` が GitHub から取得するツールを mise でインストールすると失敗するのは、
この設定を書く前も同じである。環境変数の `MISE_USE_VERSIONS_HOST` は、bootstrap が `false` に上書きするので、`[node] install` には
届かない。対処は 2 つあり、どちらもリポジトリをセッションに付けなくてよい（→
[src/agents_harness/docs/configuration.md](../src/agents_harness/docs/configuration.md#github-と-node-の節)）。

- 名前を送ることを受け入れて、コマンドの中で `MISE_USE_VERSIONS_HOST=true` を付ける。
- GitHub から取得しないツールを使う。

実際のクラウドのセッションでは、次を確認した（Claude Code 2.1.358、mise 2026.12.22、2027-01-01。このリポジトリと、架空の
`github:` のツールを宣言した使い捨てのリポジトリ）。

- エージェントのシェルで `MISE_USE_VERSIONS_HOST` は未設定、`mise settings get use_versions_host` は `false` だった。
- 手で実行した `mise install shellcheck@0.10`・`mise install`・`mise exec -- true`・`mise outdated` は、versions host への要求が 0 件だった。
  `MISE_USE_VERSIONS_HOST=true` を付けた対照では、架空の名前を送った。
- `MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install shellcheck@0.10` はインストールでき、架空の名前を送らなかった。
  `bootstrap lint` が出したコマンドは guard を通り、`uv` と `yamllint` をインストールした。
- 素の `mise install` の `shellcheck` は、api.github.com の 403 で失敗した。
- このリポジトリの `mise exec -- bun install`（`tests` で実行）・`check --harness`・`check-derived` は 0 で終わった。

名前を versions host に送ることを受け入れる人は、クラウドの環境の環境変数に `MISE_USE_VERSIONS_HOST=true` を設定する。変数は設定
ファイルより優先されるので、エージェントのシェルの mise は、リポジトリが宣言するツール全体の名前を送る。ハーネスが起動する mise は
`false` のままである。1 つの公開のツールの名前だけを送るときは、`MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <ツール>@<バージョン>`
を実行する。

次の場合は、名前が送られる。

- エージェントが自分で mise をインストールし、その後 bootstrap の CLI を呼んでいないとき。
- リポジトリの mise の設定に `use_versions_host = true` があるとき。グローバルの設定より優先される（mise 2026.12.22 で確認）。

### `mise exec` が失敗するとき

`mise exec -- <コマンド>` は、宣言があってインストールされていないツールを先にインストールする。GitHub から取得するツールを完全な
バージョン（`1.0.0`）で宣言しているリポジトリでは、このインストールが失敗し、`mise exec` は 1 で終わる。接頭辞（`1.5`）で宣言して
バージョンを解決できないツールは、警告だけで、コマンドは実行される（上と同じ実際のクラウドのセッションで確認）。`push_check`・
フォーマッタ・linter のコマンドに `mise exec` を書いたリポジトリに当たる。対処は 2 つある。どちらも終了コード 0 だった。

- 使うツールを指定する（`mise exec ruff -- ruff --version`）。
- `MISE_EXEC_AUTO_INSTALL=false` を付ける（`MISE_EXEC_AUTO_INSTALL=false mise exec -- ruff --version`）。

ハーネスはこの設定を書かない。

### ハーネスが出すインストールのコマンド

クラウドのセッションでハーネスが出すインストールのコマンド（lint の出力・Stop のフック・`doctor`・カバレッジとコードの大きさの
案内・bun の案内）は、次の形になる。クラウドでないセッションの文は変わらない。

- ハーネスが宣言するツール — `MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <ツール>@<バージョン>`。
- それ以外のツール — `mise install <ツール>` と、失敗することがあるという注記。GitHub の API を使うツールは、名前を送らずにインストールできる形が無い。
- ハーネス自身 — `.agents/harness/bin/bootstrap install`。

## バージョンを明示して取得する

bootstrap は、`mise where` と `mise install` の両方に `conf.d` のバージョンを付ける（→
[docs/decisions/sync.md / bootstrap は conf.d の固定のバージョンを mise where に渡す](./decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す)）。
バージョンの無い `mise where` は、mise の設定にあるツール全体のバージョンを解決する。インストールしていないツールがあるとネット
ワークに出ることがあり、guard の timeout の 10 秒を超えることがある（mise 2026.8.10〜2026.10.0 で確認）。

- bootstrap が読むのは、`init` と `sync` が書く 1 行の形だけである。
- `hook guard` の `mise where` は、`MISE_OFFLINE=1` を付け、固定の tag の先頭の `v` を外して呼ぶ。入っていないバージョンの `mise where` は、
  付けないと GitHub にバージョンの一覧をリクエストし、応答の無いネットワークでは約 6 秒待つので、2 回呼ぶ guard が timeout の 10 秒を超える。
  `v` を外すのは、mise の backend の記録が無いディレクトリを、オフラインでは `v` の付いた指定で解けないためである（mise 2026.10.17 で確認）。
- ほかの形（表や配列）と、固定の行が無い場合は、バージョンを付けずに `mise where` と `mise install` を呼ぶ。
- 固定の行が無い clone では、インストール済みのバージョンがあればそれを起動し、無ければ最新をインストールしようとする
  （mise 2026.10.17 で確認）。
- `{ version = … }` の表の形は、mise がその clone の設定を trust していなければ、バージョンの無い `mise where` が失敗する
  （mise 2026.10.17 で、ネットワークの無い状態で確認）。
- `harness` の `mise where` と `mise install`（`pin::mise`）も、バージョンを渡されなければ `conf.d` のバージョンを付ける。こちらは
  表と配列の形も読む。

## 衝突のマーカーがある固定ファイル

`conf.d` に git の衝突のマーカーがあると、mise は設定を TOML として読めず、バージョンを明示しても失敗する（mise 2026.10.17 で
確認）。そこで bootstrap は、通常の呼び出しがすべて失敗し、固定の行からバージョンを読めたときに限り、`MISE_NO_CONFIG=1` を付けて
`mise where` と `mise install` をやり直す（→
[docs/decisions/sync.md / 固定のファイルに衝突の印が在っても bootstrap は固定したバージョンを起動し、guard は止める規則のまま動く](./decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く)）。

- 変数は mise を起動する副シェルの中だけに付け、起動する `harness` には引き継がない。
- guard はこの形でもインストールしない。固定の行のバージョンが入っていなければ deny になる。
- この形で起動した `install` は、入っているバージョンと直し方を出力し、`core.hooksPath` の設定と seed の適用をせずに 1 で終わる。
  `template apply` は何も書かずに 2 で終わる。
- `--to` の無い `sync` は、`--check` でも何も書かずステージもせずに 2 で終わる。`init` は何も書かずに 1 で終わる。
  `sync --to <tag>` は固定ファイルを書き直す。実行ファイルが起動する `mise where` と `mise install` も、bootstrap と同じ条件で
  `MISE_NO_CONFIG=1` を付けてやり直す（→
  [docs/decisions/sync.md / 固定のファイルに衝突の印が在る clone では、素の sync と init は何も書かず止まる](./decisions/sync.md#固定のファイルに衝突の印が在る-clone-では素の-sync-と-init-は何も書かず止まる)）。
- 直し方の文は、進行中の操作（rebase・merge など）の戻し方を示し、進行中の操作が無ければ `sync --to <tag>` を示す。
- 固定ファイルの記録（`.agents/harness/harness-pin.toml`）に衝突の印があるときも、素の `sync` と `init` は同じに止まる。
  `sync --to <tag>` は、衝突の両側にある項目だけで記録を書き直す（→
  [docs/decisions/sync.md / 衝突の印が在る記録は sync --to が両側にある項目で書き直し、片側だけの項目は消さずに名指しする](./decisions/sync.md#衝突の印が在る記録は-sync---to-が両側にある項目で書き直し片側だけの項目は消さずに名指しする)）。
- エージェントが実行できるコマンドは
  [止めるフックと止めないフック / guard を起動できないとき](../src/agents_harness/docs/hooks.md#guard-を起動できないとき)、直し方は
  [docs/upgrade.md / バージョンの固定のファイルが衝突したとき](./upgrade.md#バージョンの固定のファイルが衝突したとき)にある。

## 呼び出し元の環境変数

- `PYTHONPATH` は外す。`harness` も起動の最初に自分の環境から外し、自動のバージョンアップと引き継ぎで起動する `sync` にも渡さない。
  `harness` が起動する子のプロセスにも渡らないので、`[git.pre_commit] steps` のコマンドが `PYTHONPATH` を必要とする場合は、コマンドの
  側で設定する（→
  [docs/decisions/sync.md / 起動する package から呼び出し元の PYTHONPATH を外す](./decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す)）。
- `MISE_USE_VERSIONS_HOST=false` を bootstrap と `harness` が設定し、mise の versions host（mise-versions.jdx.dev）にツールの名前を
  送らない（→
  [docs/decisions/sync.md / mise の versions host への問い合わせを止め、private の名前を送らない](./decisions/sync.md#mise-の-versions-host-への問い合わせを止めprivate-の名前を送らない)）。
  - クラウドのセッションでは、ハーネスが宣言した名前のインストールだけを `true` にする（→
    [クラウドのセッション](#クラウドのセッション)）。
  - 配布する `.config/mise/conf.d/` のファイルと固定ファイルには `[settings]` を書かない。書くと mise がそのファイルの trust を
    求め、trust していない clone で起動できなくなる（mise 2026.8.10 と 2026.9.17 で確認）。
  - ユーザが手動で実行する mise には、[docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)の
    グローバルの設定が適用される。クラウドのセッションでは、同じ設定を bootstrap が書く（→
    [クラウドのセッション](#クラウドのセッション)）。
- `MISE_OFFLINE=1` は、`hook guard` がバージョンを付けて呼ぶ `mise where` にだけ付ける（→
  [バージョンを明示して取得する](#バージョンを明示して取得する)）。起動する `harness` には引き継がず、ほかの呼び出しと `mise install` には
  付けない。付けなくても、ネットワークの無いマシンの `mise install` は待たずに失敗する（mise 2026.10.17 で確認）。

## 文面の言語

bootstrap の文面（起動できないときの知らせ・guard の deny・mise をインストールした知らせ・ビルドできないときの知らせ）の言語は、
実行ファイルを起動できないので bootstrap の sh が決める。順は実行ファイルと同じである（→
[設定 / 表示の言語](../src/agents_harness/docs/configuration.md#表示の言語)）。違うのは設定の読み方だけである。

- `[language] repository` は、`init` が書く 1 行の形（`[language]` の節の `repository = "ja"` か `"en"`）だけを `sed` で読み、
  読めない形なら既定の `en` にする。
- この読み取りをしないと、`ja` の clone で、起動できないときの知らせと guard の deny の文面だけが英語になる。

## bootstrap と harness の分担

- bootstrap が持つのは、mise を探してインストールすること、ハーネスのリポジトリを見分けること、固定したバージョンを起動する
  こと、起動できないときの扱いである。バージョンの文字列は持たない。
- `harness version` は、固定したバージョン・インストール済みのバージョン・起動している実行ファイルの 3 行を出す。ハーネスの
  リポジトリでは、開発用のビルドが `Cargo.toml` の version と違うことも知らせる。
- `harness install` は、固定したバージョンをインストールし、`core.hooksPath` を向け、seed を適用する（→ `install -h`・
  [seed](#seed)）。bootstrap も `install` を `harness` に渡す（→
  [docs/decisions/sync.md / bootstrap の install も harness へ渡す](./decisions/sync.md#bootstrap-の-install-も-harness-へ渡す)）。
- 派生リポジトリのセッションの開始時のフックは、起動している実行ファイルが固定したバージョンのものでなければ、再起動を促す 1 行を出す。

# サブコマンドの実行方法

人とエージェントは `harness <サブコマンド>` を実行する。役割プロンプト・README・案内の文面・doctor と sync が示す直し方も、この形で書く。
mise の shims か `mise activate` の PATH があれば、clone の中では固定したバージョンが起動する。

## 古い実行ファイルからの引き継ぎ

セッションは開始した時点の PATH を持ち続けるので、バージョンアップした後は、名前で実行した `harness` が古い実行ファイルになる
ことがある。`harness` は、clone が求める実行ファイルと自分が違えば、標準エラー出力に知らせて、同じ引数でその clone の bootstrap
に引き継ぐ（→
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)）。

- 派生リポジトリでは、固定と違うバージョンのときに引き継ぐ。
- ハーネスのリポジトリでは、実行ファイルが `target/` の下に無いときに引き継ぐ。
- 引数なし・`-` で始まる引数・`help`・`version`・`hook`・`__bundled` は引き継がない。
- 引き継ぎの無いバージョン（`crates/agents-harness/src/pin/launch_gate.rs` の `HANDOVER_SINCE` より前）を固定した clone には、
  Worker のペインを開くコマンドがペインを開かない（→
  [セッションの起動と管理 / 起動を止める条件](../src/agents_harness/docs/sessions.md#起動を止める条件)）。

## bootstrap をパスで呼ぶもの

ホストのフック・git のフック・package.fragment.json の npm の scripts・CI のステップは、bootstrap をパスで呼ぶ。起動する側の PATH に mise の
shims があるとは限らないためである。フックが実行するコマンドは[フックの設定](#フックの設定)にある。

確認なしに実行できるコマンドの規則は[.claude/settings.json でマージするキー](#claudesettingsjson-でマージするキー)の
[permissions.allow に入れる規則](#permissionsallow-に入れる規則)にある。

# 派生リポジトリが持つもの

派生リポジトリのファイルは、派生リポジトリが管理するファイル、ハーネスが配布するファイル、ハーネスが書く記録に分かれる。配布
するかどうかは次で決める。ホスト・git・tmuxp・派生リポジトリ自身のファイルが決まったパスで読むものは配布する。実行ファイルに
同梱したまま使えるものは配布しない（→
[docs/decisions/architecture.md / ハーネスは package としてバージョンを固定して配り、派生は設定・skill・役割文・配線だけを持つ](./decisions/architecture.md#ハーネスは-package-としてバージョンを固定して配り派生は設定skill役割文配線だけを持つ)）。

## 派生リポジトリが管理するファイル

`.config/agent-harness.toml`・`AGENTS.md`・README・`CLAUDE.md`・`.gitignore`・lint と整形の設定・package.json・派生リポジトリが
育てる skill などである。初回に seed か `init` のテンプレートとして受け取るものがあり、`sync` はどれも書かない（→ [seed](#seed)）。

`.claude/settings.json` は派生リポジトリと共有し、`sync` がキー単位でマージする（→
[.claude/settings.json でマージするキー](#claudesettingsjson-でマージするキー)）。

## 配布するファイル

一覧の定義は `src/agents_harness/harness-delivery.toml` にある（→
[docs/decisions/delivery.md / 届けるファイルの一覧は package の中の 1 つのデータを正本にし、sync が派生の clone に一致させる](./decisions/delivery.md#届けるファイルの一覧は-package-の中の-1-つのデータを正本にしsync-が派生の-clone-に一致させる)）。
同梱したファイルと clone のパス、実行権限、symlink、マージするキー、設定で配布を切り替えるファイルを持つ。`init` と `sync` が書き、
派生リポジトリは編集せずに追跡して commit する。

- 一覧に欠けが無いことは、一覧とは別に `crates/agents-harness/src/delivery/required.rs` が宣言する必ず含む種類と比較して確認する
  （→ [docs/decisions/delivery.md / 届けるファイルの一覧の欠けは、一覧とは別に宣言した必ず含む種類と照合して落とす](./decisions/delivery.md#届けるファイルの一覧の欠けは一覧とは別に宣言した必ず含む種類と照合して落とす)）。
  派生リポジトリでは doctor の T10、このリポジトリでは harness-only が実行する。
- CI の workflow と役割プロンプトを配布する条件と理由は
  [ファイルの配置 / 配布するファイル](../src/agents_harness/docs/layout.md#配布するファイル)にある（決定は
  [docs/decisions/delivery.md / 役割文はハーネスの置き場の下に届ける](./decisions/delivery.md#役割文はハーネスの置き場の下に届ける)）。
- .agents/harness/package.fragment.json は、派生リポジトリが自分の package.json にコピーする元である。
  - 内容が変わると `sync` の一覧に出るので、派生リポジトリは自分の package.json を合わせる（→
    [docs/decisions/delivery.md / Node の断片は届けるファイルとして .agents/harness/ に置く](./decisions/delivery.md#node-の断片は届けるファイルとして-agentsharness-に置く)）。
  - その devDependencies の typescript は、ハーネスのチェッカー（exports・cycles・mocks・size）も `NODE_PATH` で派生リポジトリの
    node_modules から読み込む。チェッカーは typescript の 5 系と
    6 系で動く（→
    [docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。

## sync が書くときと消すとき

オプションと終了コードは `sync -h` にある。

- 配布するファイルは、中身と実行権限の両方を、同梱したバージョンに一致させる。実行権限は一覧の `executable` で決め、同梱した
  ファイルの mode は使わない（→
  [docs/decisions/sync.md / 届けるファイルは中身と実行権限の両方を同梱したバージョンに一致させる](./decisions/sync.md#届けるファイルは中身と実行権限の両方を同梱したバージョンに一致させる)）。
- 書く前に、変更する一覧を出す。`--check` は何も書かない。
- 前回配布して今回は配布しないファイルは消す。対象は固定ファイルの `delivered` から取得する。前のバージョンの一覧は派生
  リポジトリに残らないためである。
  - 絶対パス・`..` を含むパス・`.git` の中は消さない。
  - 配布先のディレクトリにある、記録にも一覧にも無いファイルは消さずに一覧に出す。
- 廃止した seed のコピーは、手を入れていなければ、`delivered` に無くても消す。手を入れたコピーと、断った単位のコピーは、消さずに
  知らせる。
- symlink を張る場所に実体があるとき、または配布するファイルの親に symlink があるときは、書かずに知らせる。中身を消さず、clone の
  外に書かないためである。親の symlink が同じ回に削除するものなら、削除した後に書く。
- 書き終えたら、書いたファイルと消したファイルを `git add` でステージする。commit はしない。

## ハーネスが書く記録

- バージョンの固定（→ [バージョンの固定](#バージョンの固定)）。
- 固定ファイルの `delivered` と `language`（→ [固定ファイルの記録](#固定ファイルの記録)）。
- seed を適用した記録 `.config/agent-harness-template.toml`（→ [seed](#seed)）。

# .claude/settings.json でマージするキー

`.claude/settings.json` は派生リポジトリと共有するファイルで、`sync` はキー単位でマージする。

- マージするキーの定義は、一覧の `[[merge]]` の `keys` にある。入れ子のキーは `.` でつなぐ（→
  [docs/decisions/delivery.md / autoMemoryEnabled と permissions.deny は配線で届け、seed にしない](./decisions/delivery.md#automemoryenabled-と-permissionsdeny-は配線で届けseed-にしない)・
  [docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
- マージ元は `src/agents_harness/wiring/` の派生リポジトリ用のファイルである（Codex の設定もここから配布する）。このリポジトリ
  自身の設定とは bootstrap のパスだけが違い、`crates/agents-harness/tests/agents_sync.rs` が確認する。
- `.claude/settings.json` が無い clone では、`sync` がマージするキーだけを持つファイルを作る。

## マージのしかた

方法は値の形で決まる（`crates/agents-harness/src/agents/sync/merge.rs` の `merge_key()`）。

- `hooks` は項目単位でマージし、ハーネスの項目だけを入れ替える。ハーネスの項目は、command が bootstrap を指すものである。前の
  バージョンの bootstrap のパス（`.agents/harness/bin/harness`）を指す項目も、今のパスの項目に入れ替える。
- env は 1 階層だけマージし、同じキーはハーネスの値にする。
- permissions.allow と permissions.deny は和集合にする。派生リポジトリの項目はその順で残し、無いハーネスの項目を後ろに足す。
- それ以外（autoMemoryEnabled）はハーネスの値にする。派生リポジトリが true にしても次の `sync` で false に戻り、`--check` はそれを
  差に数える。
- 一覧に無いキーと、permissions のほかのキー（ask など）は変えない。

配布をやめた項目の扱いは
[ファイルの配置 / 一部のキーをマージするファイル](../src/agents_harness/docs/layout.md#一部のキーをマージするファイル)にある。和集合が残すのは、派生
リポジトリが追加した項目とハーネスが配布した項目を区別しないためである。

## sync が取り下げる規則

`permissions.allow` の規則のうち、前の名前 `agents-harness` の規則と、前の bootstrap のパスの規則は、今配布する設定に無ければ `sync` が完全一致で消し、
`--check` はそれを差に数える。一覧の定義は `delivery::retired::RETIRED_ALLOW` にある。配布しなくなったものを許可する規則が残ると、
後で同じ場所に置かれた別のものが確認なしに実行されるためである（→
[docs/decisions/delivery.md / 改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）。

前のパスを指定する規則のうち、手動で追加したものは `sync` が消さない。

- doctor の C04-claude が evidence の `previousPathAllow` に並べて削除を案内し、失敗にはしない。doctor は派生リポジトリの CI でも
  実行するので、手動で追加した行で CI が止まらないようにするためである。
- マッチするのは、`Bash(` の直後（`./` を除く）が前のパスで、その後が空白・`:`・`)` のどれかの規則だけである。

## permissions.allow に入れる規則

サブコマンドを確認なしに実行できる規則を配布する。`Bash(harness <サブコマンド>:*)` の形と、bootstrap をパスで呼ぶ
`Bash(.agents/harness/bin/bootstrap <サブコマンド>:*)` の形があり、このリポジトリでは後者のパスが
`src/agents_harness/bin/bootstrap` になる。どのサブコマンドがどの形を持つかの定義は `src/agents_harness/wiring/claude-settings.json`
にある。

- 規則とコマンドを照合する方法と、確認なしで実行できる呼び方は
  [セッションの起動と管理 / 確認なしで実行できるサブコマンド](../src/agents_harness/docs/sessions.md#確認なしで実行できるサブコマンド)にある。
- 次は入れない。
  - `check` と `guard-cases`。理由は、上のリンク先にある。
  - git の操作。
  - `hook`。ホストが起動するもので、Bash から実行する必要がない。
  - `start`・`init`・`template`・`git-hooks`。人が実行するか、広い範囲を書く。
  - ハーネスのリポジトリでだけ動くもの。
- `install` は入れる。`install` は seed も適用するので、書かない条件を持つ（→ [seed](#seed)）。`install` と `sync` がインストールするものの取得元は、
  [取得元の制限](#取得元の制限)で守る。
- Claude Code の auto mode の分類器がこれらの規則を通すかは、確認していない。

# 配布する文書

`sync` は、`src/agents_harness/docs/` の文書を派生リポジトリの `.agents/harness/docs/` に配布する。

## コピーする理由と言語

- 派生リポジトリの `AGENTS.md` の目次は、`.agents/harness/docs/` の下の見出しを指す。追跡するファイルなので、新しい clone でも
  クラウドでもネットワーク無しで読め、見出しの有無を文書のチェックで確認できる（→
  [docs/decisions/delivery.md / ハーネスの文書は派生リポジトリへ写して届ける](./decisions/delivery.md#ハーネスの文書は派生リポジトリへ写して届ける)・
  [文書の書き方 / リンクはファイルと見出し込みで書く](../src/agents_harness/docs/documentation.md#リンクはファイルと見出し込みで書く)）。
- 設定の `[language] repository` の言語の訳があれば訳を、無ければ原文を配布する。

## 配布する文書を書くときの規則

- リンクは `docs/` の中だけにする。skill と README は名前で指す。`docs/` の外への相対パスは、この
  リポジトリと派生リポジトリで一致しないためである。
- サブコマンドは `harness <サブコマンド>` の形で書き、bootstrap のパスはコードブロックの例の中だけに書く。パスは 2 つの
  リポジトリで違い、インラインコードのパスは文書のチェックが実在を確認する。
- doctor の参照先は、文書の節なら配布した文書のパスになる。配布しないもの（機能のレジストリと Rust のコード）は、
  `<owner>/<name>@v<version>:<path>` の形になる（→
  [docs/decisions/i18n.md / 届けないファイルを指す在り処は、リポジトリの名前とバージョンを付けて書く](./decisions/i18n.md#届けないファイルを指す在り処はリポジトリの名前とバージョンを付けて書く)）。

## パスとリンクの書き換え

配布する `.md`（文書・役割プロンプト・skill）の中の `src/agents_harness/…` のパスとリンクは、`sync` が派生リポジトリの clone で開ける形に
書き換える。規則は `crates/agents-harness/src/delivery/rewrite/references.rs` の `rewrite()` にある（→
[docs/decisions/delivery.md / 届ける .md の package 内のパスは届け先のパスに書き換える](./decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える)）。

- 書き換えるのは `.md` だけである。
- 書き換えると記述が誤りになる箇所は書き換えない。このリポジトリのディレクトリの説明、2 つのリポジトリを並べた記述、この
  リポジトリで測ったコマンド、このリポジトリだけの skill がこれに当たる。
- 例外の一覧の定義は、`crates/agents-harness/src/delivery/rewrite/keeps.rs` の `KEEP_SECTIONS`（文書と見出し）と
  `KEEP_SPOTS`（文書と行の一部）にある。テストは、例外が文書に今もあることと、書き換えた後に残るパスが例外の中だけであることを
  確認する。パスを新しく書いたら、書き換わる形にするか、例外に足すかを決める。

## 派生リポジトリの文書のチェック

派生リポジトリの文書のチェックは、配布したファイルを対象から外す。配布した文書は module の名前と、例外として残したこのリポジトリの
パスを含むので、派生リポジトリでは確認できないためである。文書の正しさはこのリポジトリのチェックが確認し、派生リポジトリでは
doctor が、インストールしたバージョンと同じ中身かを確認する（→
[docs/decisions/docs-checks.md / 派生リポジトリの文書の検査は、届けたファイルを対象から外す](./decisions/docs-checks.md#派生リポジトリの文書の検査は届けたファイルを対象から外す)）。

# フックの設定

Claude の `.claude/settings.json`、Codex の `.agents/hooks.json`、git のフック（`.agents/harness/githooks/`）は、どれも bootstrap を
パスで呼び、`harness` を名前では呼ばない（理由は
[bootstrap をパスで呼ぶもの](#bootstrap-をパスで呼ぶもの)）。

## フックが実行するコマンド

- Claude — `"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap" hook guard` など。
- Codex — `"$(git rev-parse --show-toplevel)/.agents/harness/bin/bootstrap" hook guard agent=codex` など。
- git のフック（pre-commit・commit-msg・pre-push） — 自分の位置からの相対パス（`../bin/bootstrap`）で呼ぶ。このリポジトリの
  `src/agents_harness/` と派生リポジトリの `.agents/harness/` は、`bin/` と `githooks/` が同じ並びなので、同じファイルがどちらでも
  動く。

フックの本体はすべて実行ファイルの中にある。クラウドのセッションの初期化も `hook session-start-remote` で起動する。設定の JSON が
読めない状態は、commit 前のチェックが止める（→
[点検とチェック / フックの設定の読み取り](../src/agents_harness/docs/checks.md#フックの設定の読み取り)・
[docs/decisions/checks.md / 配線の JSON が読めない状態は commit 前に止める](./decisions/checks.md#配線の-json-が読めない状態は-commit-前に止める)）。

## 起動できないときの guard

`harness` を起動できないとき、guard は止める側になり、導入のコマンドと `AGENT_GUARD_OK=1` で始まるコマンドだけを通す（→
[起動できないとき](#起動できないとき)）。

guard は固定したバージョンをインストールしない。guard の timeout は 10 秒で、timeout で打ち切られたフックはツールの呼び出しを
止めない（Claude Code 2.1.358 と Codex 0.180.0 で確認）。インストールはダウンロードを待つので、10 秒を超えることがある（応答の
無いネットワークでは 1 回の `mise install` が約 170 秒で失敗した。mise 2026.10.17 で確認）。インストールは `session-start-tools`・
ほかのフック・CLI・`install` が行う。セッションの途中で固定が変わったときは、次のツールの呼び出しが deny になり、理由に出る
コマンドを単独で実行すると直る（→
[docs/decisions/hooks.md / guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す](./decisions/hooks.md#guard-を起動できないときは-bootstrap-が-deny-を返し導入のコマンドだけを通す)）。
guard がバージョンを付けて呼ぶ `mise where` は、ネットワークにリクエストを送らない（→
[バージョンを明示して取得する](#バージョンを明示して取得する)）。10 秒を超える原因として、固定の行を読めない clone のバージョンを付けない
`mise where` と、ほかの理由で応答しない mise が残る。

## core.hooksPath を向ける

git のフックは、clone の `core.hooksPath` がハーネスの git のフックのディレクトリを指すと実行される。判定は
`crates/agents-harness/src/githooks.rs` にある。

- 向けるのは、次のすべてが当てはまるときだけである。`core.hooksPath` を書くと `.git/hooks/` のフックに何が起きるかは
  [点検とチェック / git のフックと steps](../src/agents_harness/docs/checks.md#git-のフックと-steps)にある。
  - `core.hooksPath` が未設定である（ハーネスが以前に書いた値は書き直す）。
  - 設定の `[git.pre_commit] provider` が空である（設定が読めなければ向けない）。
  - `.git/hooks/` に、`*.sample` とハーネス自身の pre-commit のほかのフックが無い。
- ハーネス自身の pre-commit かは、bootstrap のパス全体を呼んでいるかで判定する。末尾の名前だけで判定すると、ユーザ自身の git のフックに
  一致して、そのフックを動かなくしうる。
- 新しい clone では、`session-start-tools` が最初（自動のバージョンアップの前）に向ける。`session-start` は向けない（timeout が短く、
  導入を待てない。→
  [docs/decisions/hooks.md / core.hooksPath は導入後の session-start-tools が書く](./decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く)）。
- セッションの途中でインストールできた clone では、`install` が向ける。`sync`・`init`・`git-hooks` も同じ判定で向ける。
- 向いていない理由と手順は、doctor の C12 が出す。

## Codex のフック

- Codex のフックの設定にあるのは、guard と、メッセージを届ける `message-stop` だけである。編集直後の整形と編集の記録、ターンの終わりのチェック、セッションの開始時の処理は、Codex のセッションでは実行されない。
- `.agents/hooks.json` の内容が変わると、Codex はフックの信頼の hash が合わず、次の起動で review を求める。信頼し直すまで guard は
  動かない。`sync` は、内容を書き換えたときに「次にすること」で知らせる（→
  [docs/upgrade.md / codex のフックを信頼し直す](./upgrade.md#codex-のフックを信頼し直す)）。
- Codex の sandbox の中ではインストールできないので、Claude のセッションの開始時のフックか人がインストールする。

## commit 前のチェックの選び方

git の pre-commit は `check hook` を実行する。`.agents/harness/harness-pin.toml` があれば派生リポジトリの pre-commit のチェックを、
無ければハーネスのリポジトリの `--harness` のチェックを選ぶ。派生リポジトリで後者を選ぶと、その clone に無いテストを実行して
失敗するためである。

# seed

テンプレートの seed は、派生リポジトリが初回に受け取り、その後は自分で管理するファイルである。定義は
`src/agents_harness/template/` に同梱した中身にあり、ファイルの名前は派生リポジトリでのパスに `.seed` を付けたものである（→
[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)・
[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)）。

- 訳は `src/agents_harness/locales/<言語>/template/` の下に同じ名前で置く。
- 単位（まとめて適用するファイルのグループ）と、言語ごと・パスごとの過去のバージョンの blob の名前は、
  `src/agents_harness/harness-template.toml` にある。
- seed の `AGENTS.md` の目次は、配布する文書の `#` の見出しを網羅する（→
  [docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)）。

## 適用のしかた

単位ごとに順に適用し、単位ごとに結果を出す（→ `template -h`・
[docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）。

- 適用する言語は、対象の clone の設定の `[language] repository` で決まる。訳の無い seed は原文を適用する（→
  [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。
- 手を入れていない古い seed は、今のバージョンで上書きする。
- 手を入れた seed は 3 方向マージする。マージできなければ、書かずにエラーにする。設定の 2 ファイルは、衝突したら見出しとキーごとの
  マージを試す（→
  [docs/decisions/template.md / 設定ファイルの衝突は見出しとキーごとのマージで解く](./decisions/template.md#設定ファイルの衝突は見出しとキーごとのマージで解く)）。
- 記録にあるバージョンを基点にできないときは、テンプレートの過去のバージョンと同じファイルを書かずにエラーにする。手を入れた seed は別の基点で
  マージして、そのことを表示する（→
  [docs/decisions/template.md / 記録より古いバージョンを基点にしてテンプレートの過去のバージョンと同じファイルをマージしない](./decisions/template.md#記録より古いバージョンを基点にしてテンプレートの過去のバージョンと同じファイルをマージしない)）。
- 断った単位と、適用した後に派生リポジトリが消したファイルは、置き直さない。
- Node の lint と整形の設定の単位と、function-extraction の skill の単位は、条件 node を持つ。package.json の無い clone には
  置かず、後で package.json を置いて適用すると置く。
- 記録 `.config/agent-harness-template.toml` には、適用した単位・断った単位・ファイルごとに適用したバージョンの blob の名前を
  書く。マージの結果の blob の名前は書かない。書くと、次の回に手元が同じことを「編集していない古いバージョン」と読み、派生リポジトリが加えた変更ごと
  上書きする。

## seed を適用するコマンド

- `init` は、同じ実行の中で seed を適用する（手順は
  [docs/install.md / 新しく作る](./install.md#新しく作る)・
  [docs/install.md / 既存のリポジトリに適用する](./install.md#既存のリポジトリに適用する)）。`--no-template` のときと、固定する
  バージョンが起動しているバージョンと違うときは適用しない。最新の Release を固定するために引き継ぐ場合は、引き継ぎ先の
  `init` が適用する。
- `install` は、記録のある clone で seed の更新を適用する。CI の中・クラウドのセッション・記録の無い clone では書かない（条件と
  出力は `install -h`、理由は
  [docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。
- `template apply` は手動で実行する。記録の無い clone の扱いは
  [docs/upgrade.md / seed の更新を受け取る](./upgrade.md#seed-の更新を受け取る)。
- セッションの開始時の自動のバージョンアップでは適用しない。

## 上書きのフラグ

上書きのフラグ `--overwrite <単位>` は `template apply` だけが持つ。派生リポジトリの変更を消すので、確認なしに実行できる形には
しない。`install` は配布する permissions.allow の規則で確認なしに実行でき、規則は前方一致なので、`install` にフラグを足すと
そのフラグも確認なしに通る。`template` を許可する規則は配布しない。

## init が書く設定のテンプレート

設定の `.config/agent-harness.toml` は、無いときだけ `init` が全行コメントのテンプレートを書く。中身はコードの既定値から作る（→
[設定 / 配布する設定のテンプレート](../src/agents_harness/docs/configuration.md#配布する設定のテンプレート)）。

- テンプレートのままの設定は、`init` が同じ実行で適用する seed の設定に置き換わる。`init` が seed を適用しないときは、後の
  `template apply` で置き換わる（→
  [docs/decisions/template.md / init が置いた設定の雛形のままなら bootstrap がテンプレートの設定で置き換える](./decisions/template.md#init-が置いた設定の雛形のままなら-bootstrap-がテンプレートの設定で置き換える)）。
- 節の一覧は、点検の T02・T09 と `init` が `crates/agents-harness/src/config/defaults.rs` の 1 か所から読む。2 つが同じ一覧を読む
  ことと、コメントの値が既定値と同じことは、`crates/agents-harness/tests/lib_config.rs` と
  `crates/agents-harness/tests/agents_init.rs` が確認する。

# バージョンアップ

固定を上げるのは、`sync --to`（手動か自動）と `init` である。新しい Release が出たときの流れは、派生リポジトリの作業の流れ
（`[tasks] flow`）で違う。ユーザの手順は [docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にある。

## sync --to で固定を上げる

1. tag を省くか `latest` にすると、最新の Release を `mise latest` で取得する。分からなければ、理由を出して終了コード 1 で終わり、
   何も書かない。
2. そのバージョンがインストールされていなければ `mise install` する。失敗すれば何も書かない。インストール先の `harness` を実行
   できれば、`mise install` は呼ばない（`init` と `install` も同じ）。ディレクトリはあるがその中の `harness` が無いか実行できないときは、
   `mise install --force` でインストールし直す。github backend は、`v` の付いた固定に対して、インストール済みでも取得しに行く（mise 2026.8.10 で確認。→
   [docs/decisions/sync.md / mise に置き場が在るときは mise install を呼ばない](./decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない)）。
3. `conf.d` をそのバージョンに書き換える。
4. そのバージョンの実行ファイルが起動している実行ファイルと違えば、そのバージョンの `sync` に引き継ぐ。そのバージョンのファイルを、
   そのバージョンのコードで配布するためである。違うかどうかは、バージョンの文字列ではなく実行ファイルの場所で判定する。

## init が固定するバージョン

1. `init` は、`--version`、対象の clone の `conf.d`、最新の Release の順にバージョンを決める。最新が分からないか、起動している
   バージョンより古ければ、起動しているバージョンにする。
2. 最新の Release を固定する場合で、起動しているバージョンより新しければ、何も出力せず書かないうちに、そのバージョンをインストール
   して、そのバージョンの `init` に引き継ぐ。インストールか引き継ぎができなければ、起動しているバージョンを固定し、理由を出す（→
   [docs/decisions/sync.md / バージョンを省いた init は最新の Release を固定し、その版の seed を当てる](./decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる)）。
3. 引き継がないときは、固定するバージョンがインストールされていなければインストールしてから、`conf.d` を書き、ファイルを配布する。
   固定するバージョンが起動しているバージョンと違えば、そのバージョンの `sync` で配布し直す。

doctor の T13 は、固定と最新の Release の差を含めて固定を確認する（→
[docs/doctor.md / T グループ（ハーネス自身の整合）](./doctor.md#t-グループハーネス自身の整合)）。

## --to を付けない sync

起動しているバージョンが固定したバージョンと違えば、`--check` を付けても何も書かずに終了コード 2 で終わる（→
[docs/decisions/sync.md / 素の sync は固定したバージョンと違う実行ファイルでは何も書かず止める](./decisions/sync.md#素の-sync-は固定したバージョンと違う実行ファイルでは何も書かず止める)）。
固定より新しい実行ファイル（ユーザの環境の `harness` や開発中のビルド）で直接実行すると、固定は古いまま配布するファイルだけが
新しくなり、固定したバージョンの `sync --check` が差を出すためである。

- 固定したバージョンのディレクトリの実行ファイルが起動しているバージョンを返すなら、通す。
- 固定の無い clone は比較しない。

## 最新への自動のバージョンアップ

セッションの開始時の `hook session-start-tools` が、`core.hooksPath` を向けた後、linter のインストールの前に行う（→
[docs/decisions/sync.md / バージョンはセッションの開始時に最新の Release へ自動でバージョンアップし、届いたファイルだけを commit する](./decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する)）。

- セッションから見たふるまい（上げる条件・`auto_update`・知らせ・戻したときの扱い・複数の clone）は
  [セッションの起動と管理 / セッションの開始時のバージョンアップ](../src/agents_harness/docs/sessions.md#セッションの開始時のバージョンアップ)にある。この節は、フックの
  手順、公開から間もない Release の扱い、commit できなかったときの処理、時間の上限を持つ。
- 固定を上げるのは push の形（`[tasks] flow = "push"`）だけである（→
  [docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）。
- Codex の設定には SessionStart のフックが無いので、Codex のセッションでは行わない。
- ハーネスのリポジトリ、固定ファイル（`.agents/harness/harness-pin.toml`）の無い clone、`conf.d` に固定の無い clone では、何も
  しない。
- 同じマシンの複数の clone が同時にバージョンアップするとき、mise のインストールの排他は mise の lock に任せる（github backend では
  確認していない）。

### 手順

1. `conf.d` に衝突のマーカーがあれば、直し方を知らせて終わる。
2. 前のセッションで commit できなかった記録があり、そのパスがまだ未 commit なら、その記録を知らせて終わる。
3. `mise latest github:Vaduz/agents-harness`（10 秒の上限）で最新を取得する。取得できなければ何も出さずに終わる。取得できないのは、
   mise が無い・終了コードが 0 でない・出力が空・タイムアウトのどれかである。ネットワーク・資格情報・
   リクエストの上限の失敗は、このどれかになる。
4. 最新が固定より新しくなければ、何も出さずに終わる。比較は tag の数字の並びを数として行う。固定の方が新しい clone は下げない。
   数として読めない tag と、prerelease の最新は、固定しない。
5. 流れが PR の形なら、origin の既定の branch を fetch し、そこの固定が新しければ pull するように知らせ、そうでなければ PR で
   バージョンアップすることを知らせて終わる。流れが読めなければ、そのことを知らせて終わる。
6. push の形で `auto_update` が true で、git の操作の途中でなければ、次の 2 つを確認する。
   - 同じ固定から同じ最新へのバージョンアップが、前回 commit できずに戻されていれば、知らせて終わる。
   - origin の固定がこの clone の固定より新しければ、固定を上げず、pull するように知らせて終わる（→
     [docs/decisions/sync.md / 自動のバージョンアップは origin の固定がこの clone の固定より新しければ上げず、取り込むことを知らせる](./decisions/sync.md#自動のバージョンアップは-origin-の固定がこの-clone-の固定より新しければ上げず取り込むことを知らせる)）。
     origin か、その固定を読めないときは進む。fetch は 20 秒の上限で、ターミナルで入力を求めない。失敗すれば手元の
     `origin/<branch>` を読む。
7. `[harness] auto_update`（定義は `crates/agents-harness/src/config/defaults.rs`）が false か、git の操作の途中（merge・rebase・
   cherry-pick・revert・bisect）なら、知らせて終わる。
8. ハーネスが触るパスに未 commit の変更（staged・unstaged・追跡していないファイル）があれば、知らせて終わる。ハーネスが触るパスは、
   固定ファイルの `delivered`、マージする設定ファイル、固定ファイル、`conf.d` である。ほかのファイルの変更は見ず、commit にも
   入れない。
9. 起動している実行ファイルで `sync --to <最新>` を別のプロセスとして実行する。失敗するか上限に達したら、最後の出力を添えて
   知らせて終わる。このとき、`sync` が書いた変更は戻さず、ワーキングツリーに残る。戻すのは、後の `git add` か commit が失敗した
   ときだけである。
10. 変わったパスだけを `git add` し、パスを指定して commit する。push はしない。commit のメッセージの言語は、`[language] github`
    を書いていればその言語、無ければ `[language] repository` である。
11. 9 の `sync` の出力の「次にすること」が seed の適用を挙げていれば、commit できた知らせに、その手順の 1 文を足す。seed は書かない（→
    [docs/decisions/sync.md / seed が古いときは次にすることと自動のバージョンアップの知らせが template apply を挙げる](./decisions/sync.md#seed-が古いときは次にすることと自動のバージョンアップの知らせが-template-apply-を挙げる)）。

### 公開から間もない Release

最新の取得は、ユーザの mise の `minimum_release_age` に従う。既定（24 時間）では、Release を作ってから 24 時間たつまで自動では
バージョンアップしない。すぐ上げるには `harness sync --to <tag>` で tag を指定する（指定した tag には適用されない）。ユーザの
グローバルの設定で `minimum_release_age` を短くすると、自動のバージョンアップもその分早くなる。

### commit できなかったとき

commit は clone の git のフック（commit 前のチェック）を通す。

- 失敗すれば、バージョンアップをステージごと戻し、理由を知らせる。戻せなければ、ステージしたまま残して知らせる（→
  [docs/decisions/sync.md / 自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない](./decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない)）。
- 理由と git の出力の全文は、git-dir の中の `agents-harness-auto-update.log` に上書きで残す。ワーキングツリーの外なので clone の
  変更にならず、clone ごとに 1 つになる。
- 知らせは、失敗の理由が seed の古さかどうかを分けず、どちらでも通る手順を言う。
- 次に自動で試す条件と、手動で行う手順は、[src/agents_harness/docs/sessions.md / セッションの開始時のバージョンアップ](../src/agents_harness/docs/sessions.md#セッションの開始時のバージョンアップ)の
  「commit できないとき」にある。
- 戻せずに残ったステージは、次のセッションの開始時に記録から知らせる。パスがすべて commit されていれば、記録を消して先へ進む。
- commit できれば記録を消す。

### 時間の上限

`sync --to` と commit は、`session-start-tools` の timeout の中で終わるように上限を持つ。linter のインストールの時間を残す（→
[docs/decisions/sync.md / 自動のバージョンアップの commit の上限は hook の予算の残りにし、停止した理由を記録する](./decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する)・
[docs/decisions/sync.md / 自動のバージョンアップの打ち切りは子のプロセスグループごと停止する](./decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する)）。

- 新しい Release の後の最初のセッションの開始は、commit 前のチェックの時間だけ待つ。
- 上限に達したら、プロセスグループに SIGTERM を送り、終わらなければ SIGKILL を送る。
- SIGKILL で止めたときは、止めた git の `index.lock` と一時の index だけを消す。ほかのプロセスの lock は消さない（→
  [docs/decisions/sync.md / 自動のバージョンアップの打ち切りは自分の git の lock だけを消す](./decisions/sync.md#自動のバージョンアップの打ち切りは自分の-git-の-lock-だけを消す)）。
