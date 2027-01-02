# ハーネスの開発

ハーネス（このリポジトリ agents-harness）を開発するときの手順と決まり。この文書は `src/agents_harness/` の外の `docs/` にあるので、
ハーネスを入れたリポジトリへは配布しない。

- ハーネスを使う側の手順: [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)と
  [docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)。
- 実物の Claude と Codex を、ユーザの設定と分けて測る手順:
  [docs/host-measurement.md / 実物の Claude と Codex を測る](./host-measurement.md#実物の-claude-と-codex-を測る)。
- Release を作る手順: [docs/release.md / Release の手順](./release.md#release-の手順)。
- 派生リポジトリがハーネスを受け取って起動する仕組み:
  [docs/distribution.md / 派生リポジトリへの配布](./distribution.md#派生リポジトリへの配布)。

# このリポジトリのフックの設定

このリポジトリでも、派生リポジトリと同じフックと guard が動く。設定は `.claude/settings.json`（Claude）と `.agents/hooks.json`（Codex）に
ある。どちらも `src/agents_harness/bin/bootstrap` を起動し、bootstrap は cargo がビルドした `target/debug/harness` を起動する。

## クラウドのセッションで入れる OS のパッケージ

クラウドのセッションのコンテナには `ss`（iproute2）が無いことがあり、無いと watch の `ss` を使うテストが実行されない。
設定 `.config/agent-harness.toml` の `[[phase.session_start]]`（→
[設定 / [phase] の節](../src/agents_harness/docs/configuration.md#phase-の節)）が `.config/cloud-packages.sh` を実行し、`ss` が無ければ
`apt-get` で iproute2 を入れる。

- クラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）でなければ、何もしない。`ss` があるときも何もしない。
- 失敗すると、セッションの開始の警告に理由が出る。クラウドのセッションでは、エージェントの文脈にも、失敗の 1 行目とこの行の
  コマンドが入る。`[phase] session_start` はツールの準備の後に実行されるので、それらには影響しない。
- clone にほかのセッションがあるときと、フックの時間を使い切ったときは実行されず、警告が 1 行出る。クラウドでないマシンでも同じである。
- 出力の全文は、`[phase]` の記録のファイルに残る。
- この設定はこのリポジトリのもので、派生リポジトリへ配布しない。派生リポジトリには `ss` を使うテストが無い。
- `[node] install` には書かない。その値は、`node_modules` を入れるコマンドとして人にも表示し、`harness cloud-check` も実行する。
- `.claude/settings.json` の hooks にも足さない。このリポジトリの hooks は配布する配線と同じであることを、テストが確認する。
- `harness cloud-check` の手順にも足せない。root は `dac_override` を外すと `apt-get update` が
  `/var/lib/apt/lists/partial/` を読めずに失敗する（Ubuntu 24.04、apt 2.8.4、クラウドのセッション、2027-01-02 に確認）。
- `[phase] session_start` はセッションの開始と再開で実行される。この設定を足す前から動いているコンテナには `ss` が入らないので、
  `harness cloud-check` が使うセッションがそうであれば、`harness cloud-check session --forget` の後に依頼し直す。

## クラウドのセッションで入れるテストの依存

クラウドのセッションのコンテナには `tests/node_modules` が無く、無いと `check --harness` の `ts-unit` が TypeScript のテストを
実行しない。`[[phase.session_start]]` の `cloud-test-deps` の行が `.config/cloud-test-deps.sh` を実行し、`tests/node_modules` が無ければ
`[node] install` のコマンドを実行する。

- クラウドのセッションでなければ、何もしない。`tests/node_modules` があるときも何もしない。
- コマンドは、スクリプトが設定の `[node] install` を読んで実行するので、書く場所は 1 つである。読めないときは失敗する。
- 失敗するか打ち切られたインストールは `tests/node_modules` の一部を残すことがあるので、git ディレクトリの
  `cloud-test-deps.unfinished` が残っている間は、次の開始と再開でもう一度実行する。
- 失敗したとき・実行されないときの扱いと、出力の記録は、上の [クラウドのセッションで入れる OS のパッケージ](#クラウドのセッションで入れる-os-のパッケージ)
  と同じである。この行は iproute2 の行の後に実行し、片方の失敗はもう片方に影響しない。
- `hook session-start-remote` は `[node] install` を実行しない。このリポジトリはルートに `package.json` が無く、Node を
  使わないと判定するためである。`[node] enabled = true` にする案は、doctor の項目と Node のチェックの対象が変わるので採らない。
- `harness cloud-check` の `[node] install` は残す。PR が `tests/package.json` か lockfile を変えることがあるためである。

## このリポジトリでのサブコマンドの実行

このリポジトリでは、人もセッションも、サブコマンドを bootstrap のパスで実行する。

```bash
src/agents_harness/bin/bootstrap <サブコマンド>
```

- サブコマンドの一覧は `--help`、各サブコマンドの説明は `<サブコマンド> --help` で表示する。
- 名前だけの `harness` は使わない。このリポジトリには mise のバージョンの固定が無いので、ユーザがグローバルに入れたバージョンが起動する。入れていなければ
  見つからない。
- 役割プロンプトと配布する文書は、派生リポジトリの形（`harness`）で書く。このリポジトリでの読み替えは
  [セッションの起動と管理](../src/agents_harness/docs/sessions.md#セッションの起動と管理)にある。
- 決定は
  [docs/decisions/architecture.md / ハーネスのリポジトリでは bootstrap の開発用の分岐を打つ（mise の env で PATH に足す案は採らない）](./decisions/architecture.md#ハーネスのリポジトリでは-bootstrap-の開発用の分岐を打つmise-の-env-で-path-に足す案は採らない)。

## フックの設定ファイルと symlink

設定と skill は、package の中の実体を直接参照する。このリポジトリの symlink の指す先は次のとおり。

- skill の実体は `src/agents_harness/skills/`。`.claude/skills` と `.agents/skills` をそこへの symlink にする。どちらのホストもルートの
  直下の `skills/` を読まないので、symlink は省けない。
- `.codex` は実ディレクトリにし、中には `.agents/hooks.json` への symlink の `.codex/hooks.json` だけを置く。

ホストが何を読むか、symlink の形の理由、Codex の信頼は
[ファイルの配置 / ホストが読むファイル](../src/agents_harness/docs/layout.md#ホストが読むファイル)にある。このリポジトリで測った条件と結果は次の決定にある。

- [docs/decisions/hooks.md / ホストは symlink と command 越しにソースを読む（実測）](./decisions/hooks.md#ホストは-symlink-と-command-越しにソースを読む実測)
- [docs/decisions/hooks.md / Codex の hook の配線は .codex を実ディレクトリにし hooks.json だけ symlink にする](./decisions/hooks.md#codex-の-hook-の配線は-codex-を実ディレクトリにし-hooksjson-だけ-symlink-にする)
- [docs/decisions/hooks.md / Codex は信頼を与えた clone でだけ配線の hook を起動する](./decisions/hooks.md#codex-は信頼を与えた-clone-でだけ配線の-hook-を起動する)

# 環境

## clone を準備する

最初の `mise install` はツールを取得するので、ネットワークが必要になる。

1. ツールを入れる。
2. ハーネスをビルドする。
3. git のフックを向ける。
4. TypeScript の単体テストの依存を入れる。

```bash
mise install
mise exec -- cargo build
src/agents_harness/bin/bootstrap git-hooks
cd tests && bun install
```

4 の `bun install` は、ネットワークが必要になる。ルートに `node_modules` の symlink ができる理由は
[TypeScript のテストと doctor](#typescript-のテストと-doctor)にある。

## 開発用のツールのバージョン

- このリポジトリの mise のツールの宣言は、次の 2 つのファイル。
  - `.config/mise/conf.d/rust-dev.toml` — rust（3 つの target を含む）・zig・cargo-zigbuild・tmuxp。このリポジトリだけで使う。
    tmuxp は、ペインを実際に起動するテストが呼ぶ。
  - `.config/mise/conf.d/harness-tools.toml` — ハーネスが使う CLI ツール（bun など）。
- rust は rustup ごと、mise の既定のディレクトリ `~/.cargo` と `~/.rustup` に入る。シェルの設定ファイルは書き換えない。
- `.config/mise/conf.d/rust-dev.toml` には `[env]` を書かない。`[tools]` だけなら `mise trust` が不要になる。
- rust の宣言は `profile = "minimal"` にし、component の `rustfmt`・`clippy`・`llvm-tools` を書く。`llvm-tools` は `harness coverage` が使う（→
  [docs/decisions/devtools.md / Rust の道具の component は mise の宣言に持たせ、CI の step に足さない](./decisions/devtools.md#rust-の道具の-component-は-mise-の宣言に持たせci-の-step-に足さない)）。
- Rust の edition は 2024。
- cargo は `mise exec -- cargo ...` で実行する。`check --harness` と bootstrap も同じ形で実行する。mise を通さない cargo は別のバージョンに
  なることがあり、`crates/agents-harness/build.rs` の出力の場所が変わる（→
  [docs/decisions/release.md / Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする](./decisions/release.md#release-の資産はbuild-の置き場cargo-の置き場macos-の-uuid-に依らず同じバイト列にする)の追補
  「cargo 1.100.0 の置き方」）。

# 開発用のビルドと bootstrap

このリポジトリでは、bootstrap が `target/debug/harness` を起動する。git のフックとホストのフックの設定は、派生リポジトリと同じファイルを使う。違うのは
パスだけ。決定は
[docs/decisions/devtools.md / 開発用の分岐は build 済みの target/debug/harness を起動する](./decisions/devtools.md#開発用の分岐は-build-済みの-targetdebugharness-を起動する)。

## bootstrap がビルドする時点

bootstrap は、次のサブコマンドを起動する前にだけ、必要ならビルドする。

- CLI の呼び出し。git の pre-commit の `check hook` も含む。
- フックの `hook session-start-tools`（セッションの開始時。タイムアウトは 600 秒）。

ビルドするのは、実行ファイルが無いときと、次のファイルが実行ファイルより新しいとき。ソースを直した後に手動でビルドする必要は無い。

- `crates/`・`src/agents_harness/` の下の通常のファイル。
- `Cargo.toml`・`Cargo.lock`。

クラウドのセッションでは、ビルドの前に、mise が無ければインストールし、宣言したツールをインストールする（→
[docs/distribution.md / クラウドのセッション](./distribution.md#クラウドのセッション)）。このリポジトリのツールは、そこに挙げた host の
ほかに、`https://sh.rustup.rs`（rust）と `ziglang.org` かその mirror（zig。mirror は実行のたびに変わる）にも接続する（mise 2026.12.22 で確認）。
ネットワークの設定は Full にする。

ほかのフックはビルドせず、今ある実行ファイルを起動する。ソースを直した直後のフックは、古い実行ファイルで動く。guard のタイムアウトは 10 秒。

ビルドは次のように実行する。

- コマンドは `mise exec -- cargo build --quiet`。
- ツールチェーンは、`rust` のレーンと同じ mise の宣言を使う。
- git の環境変数 `GIT_DIR`・`GIT_INDEX_FILE`・`GIT_WORK_TREE` は外す。pre-commit の一時的な index を、`crates/agents-harness/build.rs` の
  `git ls-files` に読ませないためである。

## ハーネスをビルドできないとき

mise が無いか、cargo build が失敗すると、bootstrap は直し方を出力する。直し方は `src/agents_harness/bin/bootstrap install`。

- CLI の呼び出しは、終了コード 1 で終わる。commit も止まる。
- `hook session-start-tools` は、知らせを出して、今ある実行ファイルで続ける。

実行ファイルが無いときは、次のようになる。

- guard は、次のコマンド以外を止める。
  - `src/agents_harness/bin/bootstrap install`。`./` を付けた形と、clone のルートからの絶対パスの形も通す。
  - `mise exec -- cargo build` と `cargo build`。
  - 先頭に `AGENT_GUARD_OK=1` を付けたコマンド。
- ほかのフックは、1 行の知らせを出して、終了コード 0 で終わる。

## git のフック

`git-hooks` は、git で追跡する `src/agents_harness/githooks/` を `core.hooksPath` に設定する。このリポジトリの git のフックは、ハーネス自身の
チェック（`check --harness`）を実行する。

- `src/agents_harness/bin/bootstrap install` は、ビルドしてから、`git-hooks` と同じ条件で `core.hooksPath` を設定する（→
  [docs/decisions/checks.md / ハーネスのリポジトリでは bootstrap install が build してから hooksPath を向ける](./decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける)）。
- `mise exec -- cargo build` を手動で実行した場合は、`core.hooksPath` は設定されない。`src/agents_harness/bin/bootstrap git-hooks` を実行する。点検の
  C12 も同じ手順を出力する。

## 同梱したデータを確認する

同梱するのは、git が追跡するファイルだけである（→
[docs/decisions/devtools.md / 同梱ファイルの変更は git の index も見て build を回し直す](./decisions/devtools.md#同梱ファイルの変更は-git-の-index-も見て-build-を回し直す)）。
bootstrap はビルドし直すかをファイルの時刻だけで決めるので、`git add` しただけの直後の実行ファイルには、そのファイルが入っていないことがある。

1. ビルドする。
2. 開発用のサブコマンド `__bundled` で、同梱したファイルのパスと sha256 の一覧を `sha256sum` と同じ形で表示する。このサブコマンドは `--help` の
   一覧に表示されない。

```bash
mise exec -- cargo build
target/debug/harness __bundled
```

## 時刻が戻るマシン

cargo も bootstrap も、ビルドし直すかをファイルの時刻だけで決める。時刻が戻されるマシンでは、`crates/agents-harness/build.rs` の起動の直後に書いたファイルがビルドより
古い時刻になり、同梱が古いまま残る（→
[docs/decisions/devtools.md / 生成物を書き直したら時刻が build より前に戻らないよう進める](./decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める)）。

- ビルドの直後に同梱するディレクトリへ書く開発用のサブコマンド（`template-ledger` と `translations`）は、書いたファイルの時刻が
  「`crates/agents-harness/build.rs` を起動した時刻と実行ファイルの時刻の遅いほう」以下なら、その 1 秒後に進める。
- それ以外の書き込みの直後に、同梱の内容を読むテーブルテストがワーキングツリーと合わずに失敗したら、書いたファイルを `touch` してビルドし直す。

# commit 前のチェック

```bash
src/agents_harness/bin/bootstrap check --harness
```

commit 前の git のフックも、このコマンドを実行する。`rust`・`docs`・`doctor`・`lint` の 4 つのレーンを実行する。

- 変更が文書（`.md` と `.txt`）だけの commit では、`docs` のレーンだけを実行し、`rust`・`doctor`・`lint` のレーンは実行しない。

- 各レーンが何を実行するかは、`check --harness --plan` で表示する。
- `check --harness` は、ハーネス（テンプレートから来たフックとチェッカー）が壊れていないかを確認するステップを実行する。ステップは、
  設定ファイルではなく `crates/agents-harness/src/checks/harness.rs` の表に定義する。ハーネスのリポジトリでは mise の固定を置かないので
  bootstrap をパスで呼ぶ。派生リポジトリの clone にはテーブルテストも開発用のステップも無いので、`--harness` は理由を出して終わる。
- `docs`・`doctor`・`lint` のレーンのステップは、`check` を起動した実行ファイル自身のサブコマンドを起動する。`ts-unit` だけは bun を起動する。
- 自身のチェックに必要な `[docs]` の値（目次の網羅の対象・チェックしない `.md`・実在しなくてよいパスと識別子）は、このリポジトリ自身の
  `.config/agent-harness.toml` の `[docs]` に書く。このファイルは派生リポジトリへ写さないので、配布する設定を全行コメントに保つ決まりと
  矛盾しない。目次の網羅の対象（`roots`）にハーネスの文書のディレクトリを挙げるのも自身のチェックの値だけで、既定値は派生リポジトリ自身の
  文書のためのもの。
- フックの設定の読み取りのステップは `crates/agents-harness/tests/checks.rs` が、止まる例と通る例を実際に commit して対で確認する。
  追加した行の API キーと秘密鍵のチェックは `crates/agents-harness/src/checks/keys/rules/tests.rs`（規則ごとの対）と
  `crates/agents-harness/tests/checks_keys.rs`（実際の commit）が確認する。
- このリポジトリの設定の `[[phase.*]]` の掃除の行は、`profraw` の削除・`cargo clean -p`・`cargo build` の順にする。`cargo clean -p` は
  `target/debug/harness` も消し、build し直すまでその clone のフックが起動できないので、`cargo build` で戻す。

## Rust のコードを直す

1. `crates/` のコードを直す。
2. フォーマットする。
3. 直した内容のテストを実行する。`<名前>` は `crates/agents-harness/tests/` のファイルの名前。
4. 変更を `git add` する。変えた行のカバレッジは、`git diff --cached` の行で判定される。
5. `check --harness` を実行する。

```bash
mise exec -- cargo fmt
mise exec -- cargo test --quiet --test <名前>
git add -- <直したパス>
src/agents_harness/bin/bootstrap check --harness
```

## Rust のレーンが実行するもの

- ワークスペースのすべてのテストを、1 つのステップで実行する。テストの実行ファイルは 8 個ずつ同時に起動する（→
  [docs/decisions/languages.md / check --harness のテストは実行ファイルを 8 個ずつ同時に回す](./decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す)）。
  テストを追加しても、ステップの表は直さない。
  - カバレッジの計測ツールがあるマシンでは `rust-coverage` のステップになり、テストを通っていない変えた行があると commit を止める（→
    [コードのチェック / テストのカバレッジ](../src/agents_harness/docs/code-checks.md#テストのカバレッジ)）。
  - 計測ツールが無いマシンでは `rust-test` のステップになり、テストは実行して、変えた行を判定していないことを 1 行出力する。
  - 文書の節の名前を書いた文（`<文書> の「節の名前」`、英語は `"name" of <document>`）は、`crates/agents-harness/src/section_names.rs` のテストが、
    その文書に節があることを確認する。文書だけの commit ではこのテストは実行されず、push の前の `check --harness` で実行される（→
    [docs/decisions/docs-checks.md / 文書の節の名前を挙げる文は、その節があることを単体テストで確認する](./decisions/docs-checks.md#文書の節の名前を挙げる文はその節があることを単体テストで確認する)）。
- ツールやマシンの条件が足りないテストは、失敗にせず、何もせずに通る（一部の場合だけを省くテストもある）。そのテストがあるときは、
  テストのステップが、足りないものごとに 1 行を、ステップが通っても出力する。終了コードは変わらない。
  - `<ツール> が無いので実行していないテスト: N 件（…）` — ツールが無い。括弧の中は、テストの実行ファイルごとの件数。ツールを入れると行が消える。
  - `この環境では作れないので実行していないテスト（<理由>）: N 件（…）` — ツールは揃っていて、その場合の状況をこのマシンでは作れない
    （例: mise が bootstrap の探す固定の場所にある）。
  - テストの名前と、テストごとの理由は、`mise exec -- cargo test --workspace --no-fail-fast -- --nocapture 2>&1 | grep ': not run because'` で出力する。
    1 つの実行ファイルだけなら `--test <名前>` を付ける。
  - テストを省くときは、自分で出力せず、`crates/agents-harness/src/not_run.rs` の `tool`・`case`・`have` を呼ぶ（テストは
    `common::not_run`、`src/` の単体テストは `crate::not_run`）。自分で出力すると `crates/agents-harness/tests/not_run_lines.rs` が失敗する。
    何も出力せずに戻るテストは、このテストでは見つからない。
- `rust-fmt` — `cargo fmt --check`。フォーマットの設定はルートの `rustfmt.toml`。違いがあればエラーになるので、commit の前に
  `mise exec -- cargo fmt` を実行する。
- `rust-clippy` — `cargo clippy --all-targets --quiet -- -D warnings`。警告もエラーにする。
  - clippy の既定ではない lint は、`crates/agents-harness/Cargo.toml` の `[lints.clippy]` にある。決定の記録:
    [docs/decisions/checks.md / clippy の pedantic の 11 種類の lint は Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-の-11-種類の-lint-は-cargotoml-の-lintsclippy-に置く)・
    [docs/decisions/checks.md / clippy の pedantic のうち件数の少ない 16 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数の少ない-16-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・
    [docs/decisions/checks.md / clippy の pedantic のうち件数が 6〜20 件の 5 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数が-620-件の-5-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・
    [docs/decisions/checks.md / clippy の cognitive_complexity は閾値 25 でテストを含めて Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-cognitive_complexity-は閾値-25-でテストを含めて-cargotoml-の-lintsclippy-に置く)。
- `size` — コードの大きさを測る（→
  [docs/architecture.md / ファイルとディレクトリは意味空間で分ける（階層的抽象化）](./architecture.md#ファイルとディレクトリは意味空間で分ける階層的抽象化)）。

`rust-coverage` は、git の変数を渡して起動する唯一のステップである。変えた行を `git diff --cached` で読むためで、変数を渡さないと
`.git/index` を読み、`git commit -- <パス>` が作る一時的な index（commit する内容）を読まない。`harness coverage` の `--parallel` は、この
リポジトリの `check --harness` のためのもので、派生リポジトリは指定しない。

mise が無いマシンでは、`rust` のレーンは実行していないことを出力し、エラーにしない。

ツールが無くて実行しないステップと、テストを省くステップは、行頭が `— ` の行でそれを出力する。終了コードが 0 でも、この行は
`check --harness` の最後の一覧と、`harness cloud-check` の結果に出る（→
[点検とチェック / 実行中と失敗の出力](../src/agents_harness/docs/checks.md#実行中と失敗の出力)）。ステップを追加するときも、同じ形で出力する。

## Rust のテスト

- テストは `crates/agents-harness/tests/` にある。ビルドした実行ファイルを起動し、出力、終了コード、clone の変化を確認する。
- ハーネスを入れただけのディレクトリで check と doctor が通ることは `crates/agents-harness/tests/harness_only.rs` が、点検の項目は
  `crates/agents-harness/tests/doctor/` のテストが確認する。どちらも `check --harness` のテストのステップで実行する。同じ内容は、サブコマンドの
  `harness-only` と `doctor-cases` で単独でも実行できる。
- テストで子プロセスの環境を空にする（`env_clear()`）ときは、直後に `common::profile_env()` を渡す。渡さないと、子プロセスのカバレッジの
  計測データが失われる。`profile_env()` が無い `env_clear()` は `crates/agents-harness/tests/env_clear.rs` が失敗させる。
- テストは「閉じた mise」を使う。これは、ユーザの mise の設定とインストール先を使わず、ネットワークにも接続しない、テスト用の mise である。
  `MISE_*_DIR` と `MISE_OFFLINE=1` で作る。
- 閉じた mise と派生の clone を作る共通の関数は `crates/agents-harness/tests/common/mod.rs` にある。
- 閉じた mise の実行ファイルは、installs の下の `github-vaduz-agents-harness` の、tag の名前から
  先頭の `v` を除いた名前のディレクトリの直下に `harness` として置く。
- テストが実行ファイルを置くときは、次の関数を使う。
  - ビルドした実行ファイル: `built::link_built`（ハードリンク。`ClosedMise::install` が使う）。置いたファイルは書き込み用に開かず、時刻と権限も
    変えない。
  - それ以外の実行ファイル: `copy_exec` か `write_exec`（単体テストでは `process::test_exec`）。自分のプロセスで書かず、子プロセスに書かせる。
    理由は `copy_exec` のコメントにある（→
    [docs/decisions/devtools.md / 判定表が置く実行ファイルは子プロセスに書かせる](./decisions/devtools.md#判定表が置く実行ファイルは子プロセスに書かせる)）。

- 実行ファイルを起動するテストは、`AGENTS_HARNESS_LANG` で言語を固定する（日本語の文面を比較する）。`LC_ALL=C` で固定しないのは、子の git
  などの文面まで変えるため。git・mise・cargo など、ハーネスの外のツールの文面はユーザの locale のままにする。ハーネスが自分の出力を読む開発用の
  ツール（`harness-only`・`check-derived`）は、人向けの行ではなく点検の `--json` を読む。

guard とフックのテーブルテストは、次のコマンドで実行する。

```bash
mise exec -- cargo test --test hook_guard
mise exec -- cargo test --test hook_session_title
mise exec -- cargo test --test hook_advisory
mise exec -- cargo test --test bootstrap
```

- 拒否しない側のフックのテーブルテストも同じ場所にある（`hook_advisory`）。session-stop の行は、チェックに渡す対象（gitignore 済みの作業領域を
  渡さないこと）と、本物の失敗で通知することを確認する。通知を減らす変更をするときは、通知する側の確認と対で書く。
- ワーキングツリーの事実で分かれる規則（DB の持ち主の clone かどうか）は、テストを実行するワーキングツリーでは固定できない（実行する clone によって期待値が
  変わる）。`crates/agents-harness/tests/guard_table/mod.rs` の `OWNER` は、行ごとに仮のリポジトリを作り、持ち主のマーカーを置くか置かないかを指定する。
- bootstrap が返す deny の判定の形は、bootstrap の冒頭の説明が定義する。拒否する例と通す例は `crates/agents-harness/tests/bootstrap.rs` が対で持つ。

## guard の文面

- guard の deny と ask の文面には、固有の値（番号や名前）を書かない（→
  [src/agents_harness/docs/hooks.md / guard の固有の値は設定に書く](../src/agents_harness/docs/hooks.md#guard-の固有の値は設定に書く)）。
- doctor の T08 は、実行ファイルに同梱したフックの本体（`crates/agents-harness/src/hooks/` の `.rs`）の文字列リテラルを読み、`ADR` と 4 桁の番号が
  入っていたら fail にする。コメントは除く（派生リポジトリでは、固定したバージョンの実行ファイルが持つ表を読む）。コメントは
  [文書のチェック](../src/agents_harness/docs/documentation.md#外部の-adr-はリポジトリ名を付けて書く)が別に確認する。
- フックの文面の英語の訳（実行ファイルに同梱した訳のうち、フックの本体の文面のキーのもの）も、同じ表に入れて読む。訳の側に古い文面が残っても
  見つけるためである。
- テーブルテストは判定（deny / ask / allow）だけを比較し、文面は比較しない。文面を比較すると、文言を直すたびにテストが失敗し、文面を固定しておく
  意味が無くなる。

## TypeScript のテストと doctor

- このリポジトリはルートに `package.json` を置かないので、同梱の `.ts` の `typecheck`・`lint`・`check:format` はここでは実行されない。
  `lint` のレーンの `ts-syntax` のステップ（`crates/agents-harness/src/lint/ts_syntax.rs`）が、commit の前に構文だけを確認する。bun の
  transpiler に本文を渡すだけなので、`bun install` もネットワークも要らず、bun が無ければ 1 行を出力して通る。型・様式・整形は
  [派生リポジトリの形での確認](#派生リポジトリの形での確認) の `check-derived` が確認する。

- TypeScript のチェッカーのテスト（`tests/` の下の `*.test.ts`）は、`lint` のレーンの `ts-unit` のステップが実行する。依存を入れていない clone と
  bun が無いマシンでは、実行せず 1 行を出力して通る（→
  [docs/decisions/languages.md / TypeScript の判定表は tests/ に置き ts-unit の工程で回す](./decisions/languages.md#typescript-の判定表は-tests-に置き-ts-unit-の工程で回す)）。
- テストは `tests/` の下に、`src/agents_harness/` と同じ相対パスで置き、`src/agents_harness/` の下の実体を相対パスで import する。
- 手動では、リポジトリのルートで `bun test ./tests` を実行する。
- 依存は `cd tests && bun install` で入れる。`tests/package.json` の `postinstall` が、ルートの `node_modules` を `tests/node_modules` への
  symlink にする。ルートに symlink でない `node_modules` があるときは変えない。
  - チェッカーは実行時に `typescript` を import し、bun は import するファイルの祖先の `node_modules` を検索する。`bun test` は `NODE_PATH` を
    読まないので、この symlink が無いと、`typescript` を import するテストが読み込みに失敗する（bun 1.4.2）。
  - ルートの `node_modules` は言語ガードの判定に使わないので、symlink があっても `[node] enabled = "auto"` の結果は変わらない。
- `doctor` のレーンは、このリポジトリをハーネスのリポジトリの形として点検し（`doctor --local`）、fail が 0 であることを確認する。どの機能をどの
  チェックが確認するかの一覧は、`src/agents_harness/harness-features.toml` と doctor の出力にある。

- ハーネスのリポジトリ自身の `harness doctor` は、`defect` と `partial` が 0 件で、終了コード 0 で終わる。ハーネスのリポジトリは seed を
  持たず、seed の不在は派生リポジトリと同じく理由つきの `missing` になる（→
  [ファイルの配置 / 削除したファイルを参照するチェック](../src/agents_harness/docs/layout.md#削除したファイルを参照するチェック)）。
- T14 はハーネスのリポジトリでだけ確認する項目で、追跡している package とテーブルテストのファイルの shebang と実行権限と、配布するファイルの一覧の
  `executable` と実体の mode の一致を確認する（派生リポジトリでは `skipped`。規則は
  [docs/architecture.md / crate の module の配置](./architecture.md#crate-の-module-の配置)）。
- ハーネスのリポジトリでも、doctor はチェッカーのテーブルテストを起動しない。テーブルテストは `check --harness` の rust のレーンが実行するので、テーブルテストを持つ
  項目（T02・T06・T07・C03・C11・C21）は、テーブルテストのファイルとそれを実行するステップを evidence に出し、動作の観点はチェッカーを実際に動かした
  結果で決める。動作の観点がテーブルテストの結果だけだった C07 は、この clone では確認しない観点にし、テーブルテストを実行するステップを理由に出す（実行する
  必要のあるチェックなので、項目ごと `skipped` にはしない →
  [点検とチェック / doctor の観点と項目の状態](../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態)）。
- `harness doctor --with-ai` の項目のテーブルテストは、AI を呼ばない。PATH の先頭に置いた偽の `claude` と `codex` が、設定を守るホストと無視するホストの
  ふるまいをし、起動のたびにログへ書く。守る形と守らない形を対で持ち、設定が無い形・ホストが無い形・認証が無い形・観測できない形・フラグが
  無い形・CI で拒否する形では、起動が 0 回であることを確認する。

## doctor の点検を書く

- 出力の形（`disabled`・`skipped` と `-v` の扱い、`--json` の `refs`）を決めた理由は、`crates/agents-harness/src/agents/doctor/mod.rs` の
  `main` の説明にある。
- 危険なコマンド文字列を shell で実行しない。guard のテストは標準入力に JSON を渡し、返った `permissionDecision` だけを読む。`deny` でも guard の
  終了コードは 0 になりうるので、終了コードだけで「許可された」と判断しない。
- 動作を確認するためにフックの本体へテスト用の処理を追加しない。一時ディレクトリに仮のリポジトリを作り、フォーマッターやチェッカーの代わりに
  argv を書き出すだけの記録スクリプトを設定して観測する。
- 仮のリポジトリを使うときは、cwd と `CLAUDE_PROJECT_DIR` の両方をそちらへ向ける。ルートは cwd から決まり、`CLAUDE_PROJECT_DIR` は cwd が
  その中にあるときに優先する（→
  [ファイルの配置 / コマンドが対象にするリポジトリ](../src/agents_harness/docs/layout.md#コマンドが対象にするリポジトリ)）。片方だけだと、
  本物のリポジトリの設定を読み、記録ファイルへ書く。
- git のフックからチェックを起動するときは `GIT_*` を取り除く。git は `GIT_DIR` と `GIT_INDEX_FILE` を渡すので、引き継ぐとチェッカーの
  `git ls-files` は cwd でなく環境変数の指すリポジトリを読み、仮のリポジトリの中では対象が 0 件になって通る。取り除くのは commit 前のチェックの
  runner（`crates/agents-harness/src/checks/mod.rs`）と `src/agents_harness/_lib/git.ts` の 2 か所で、ハーネス自身のチェックはすべて前者を通る。
  派生リポジトリ自身の steps には、git がフックに渡した環境を引き継ぐ。
- 点検とチェッカーは 1 つの実行ファイル（`harness`）に入れ、対象リポジトリの言語のツールチェーンや Python などの実行環境に依存させない。
  依存すると、環境が壊れているときに点検できない。

## 設定に節を追加する

設定ファイル（`.config/agent-harness.toml`）に節かキーを追加するときは、次の変更を同じ commit に入れる。

1. `crates/agents-harness/src/config/defaults.rs` の `section_defaults`。点検の「harness が知らないキーが無い」の判定もここを読む。キーが入れ子の
   節は、`crates/agents-harness/src/config/paths.rs` の対応表にも追加する。
2. 設定のテンプレートの seed（`src/agents_harness/template/.config/agent-harness.toml.seed`。全行がコメント）。
3. 英訳（`src/agents_harness/locales/en/`）。
4. テンプレートは seed なので、[seed を直す](#seed-を直す)の手順でマニフェストを更新する。更新していないと `template-ledger --check` が commit を止める。
5. このリポジトリの `.config/agent-harness.toml`。英語の seed のコメントをコピーし、このリポジトリの値についてのコメントは `# Here: ` で始める（→
   [docs/decisions/config.md / このリポジトリの設定は英語の seed のコメントの写しを持ちテストで結ぶ](./decisions/config.md#このリポジトリの設定は英語の-seed-のコメントの写しを持ちテストで結ぶ)）。
   seed のコメントを直したときも同じ。

コードの既定値のキーは、日本語と英語の両方のテンプレートの seed に、そのキーの表のコメントの行（表のキーは節の見出し）を持つ。
無いと、`rust` のレーンのテスト（`crates/agents-harness/src/config/commented.rs`）が、言語とキーを示して commit を止める。このリポジトリの設定の
コメントの違いと行の抜けは、`crates/agents-harness/src/config/repo_settings.rs` のテストが止める。このテストと点検の T09 は
同じ読み取りの処理を使う。キーを意図してテンプレートに書かないときは、同じファイルの `LEFT_OUT` にキーと理由を書く。要らなくなった
`LEFT_OUT` の行は、同じテストが止める。

## 言語を追加する

言語ごとに別のハーネスは作らない（→
[docs/decisions/languages.md / 言語ごとに別のハーネスを作らない](./decisions/languages.md#言語ごとに別のハーネスを作らない)）。

1. その言語のツールを、チェックする対象のディレクトリに置く（→
   [docs/architecture.md / crate の module の配置](./architecture.md#crate-の-module-の配置)）。
2. `crates/agents-harness/src/languages/node.rs` の `MARKERS` に、その言語があることを示すマーカーを追加する。

## root で実行するマシンと CI

- root で動くマシン（クラウドのコンテナなど）では、書けないファイルとディレクトリを作るテストが失敗する。root はファイルの権限に関わらず
  書けるためである。そのマシンでは、権限を無視する capability を外してコマンドを実行する。
- `git commit` も git のフックが同じチェックを実行するので、同じ形で実行する。
- 下の 1 行の `--` までを、チェックと `git commit` のそれぞれの前に書く。外れるのは直後の 1 つのコマンドだけで、`&&` の後ろには及ばない。
- コマンドは引用符で 1 つの文字列にせず、語のまま書く。guard は後ろの語を、単独で書いたときと同じに読むためである。
- `setpriv` は util-linux のもので、Ubuntu と Debian のコンテナに入っている。Alpine の BusyBox の `setpriv` には `--bounding-set` が無い
  （2027-01-02、`ubuntu:24.04`・`debian:bookworm-slim`・`alpine:3.20` のコンテナでの実測）。

```bash
setpriv --bounding-set=-dac_override,-dac_read_search --inh-caps=-dac_override,-dac_read_search -- src/agents_harness/bin/bootstrap check --harness
```

このリポジトリの CI ではテストを実行しない（→ [docs/release.md / CI](./release.md#ci)）。

## このリポジトリの PR をクラウドのセッションで確認する

このリポジトリは `[tasks] pr_checks = "cloud"` である。手順は
[複数のエージェントで作業する / チェックをクラウドのセッションで実行する](../src/agents_harness/docs/multi-agent.md#チェックをクラウドのセッションで実行する)にある。
このリポジトリの確認の項目は次のようにする。

- `check-derived` は、`--also 'src/agents_harness/bin/bootstrap check-derived'` と
  `--also 'src/agents_harness/bin/bootstrap check-derived --language en'` で足す。
- 公開してはいけない名前の一覧との比較は、一覧がユーザのマシンにしか無いので、クラウドでは行われない。Organizer が、PR の head を checkout して
  `src/agents_harness/bin/bootstrap private-names` を実行する。
- `ss` を使うテストは、`ss` が無いコンテナでは実行されず、出力の「実行しなかった」の行に出る（コンテナには開始時に `ss` を入れる。→
  [クラウドのセッションで入れる OS のパッケージ](#クラウドのセッションで入れる-os-のパッケージ)）。この行が出て、PR が watch のソケットの
  相手の読み取りを変えるときは、このマシンで実行する。
- runner は、既定のブランチから build した `harness cloud-check run` である。runner 自体を変える PR の確認では、runner は変更前のものである。

# 派生リポジトリの形での確認

`check-derived` は、空の git の clone にこのリポジトリの実行ファイルで `init` を実行し、同梱の seed を適用した clone を、派生リポジトリの
最初の状態として作る。その clone で check、doctor と、seed の `docs/harness/overview.md` の手順の Node の初回を実行する（→
[docs/decisions/template.md / check-derived は同梱した seed を空の clone に当てて組む](./decisions/template.md#check-derived-は同梱した-seed-を空の-clone-に当てて組む)）。

bun とネットワークが必要なので、commit 前には実行しない。ja と en の 2 回を手動で実行し、どちらも終了コード 0 で終わることを確認する（→
[docs/decisions/devtools.md / check-derived は言語ごとに空の clone を組んで確認する](./decisions/devtools.md#check-derived-は言語ごとに空の-clone-を組んで確認する)）。

```bash
src/agents_harness/bin/bootstrap check-derived
src/agents_harness/bin/bootstrap check-derived --language en
```

実行する人と時期:

- 次のどれかを変えた Worker は、完了報告の前に実行し、結果を報告に書く。
  - seed（`src/agents_harness/template/`）と、seed の単位の一覧（`src/agents_harness/harness-template.toml`）。
  - `init`・`sync`・`template` の実装。
  - `src/agents_harness/` の下の TypeScript。
  - `src/agents_harness/package.fragment.json`。
  - 配布するファイルの一覧（`src/agents_harness/harness-delivery.toml`）と、フックの設定（`src/agents_harness/wiring/`）。
- Organizer は、バージョンの tag を作成する前に実行する。

コマンドが何を確認するかとオプションは、`check-derived -h` で表示する。

- `--package-dir <dir>` は、このコマンド自体が失敗を検出できるかを確認するためのオプションである。変異を入れた実行ファイルを置いて実行し、
  失敗することを確認する。node を条件にする単位は、置いた実行ファイルが同梱する seed の一覧で決まる。
- seed の `docs/harness/overview.md` に `[git.pre_commit] steps` の例が見つからないときは、確認を飛ばさずに失敗にする。節を動かしたときに、
  例の確認が気付かれずに無くならないためである。

- このリポジトリは seed を自分の clone に置かず、`.seed` を付けた名前で同梱のディレクトリ（`src/agents_harness/template/`）に持つ。
  TypeScript のコードと断片はハーネスの package にあり、それをチェックする設定（`tsconfig.json`・lint と整形の設定）と
  `docs/harness/overview.md` の例は seed にある。両方を合わせて実行するのは `check-derived` だけなので、コードの変更に設定の変更が必要なときは、
  package と seed の両方を直す。
- ハーネスを入れただけの clone で check と doctor が通ることを確認する `harness harness-only` は、この clone から作った実行ファイルを一時
  ディレクトリの空の clone に入れて init し、その clone の bootstrap から `check hook` と doctor を実行し、必ず失敗する step を足した commit が
  git のフックで止まることも確認する。実行するのは派生リポジトリの側の check（pre-commit）なので、入れ子にならない。`check --harness` の
  計画には、壊した実行ファイルで失敗することも確認するテーブルテストのステップとして入っている。

## 言語ガードの確認

- 言語が無い clone（`package.json` が無い）で、`harness doctor` が終了コード 0（`defect` も `partial` も無い）で終わり、Node の項目が
  `skipped` になる。理由が evidence に記録され、`-v` で表示される。
- `package.json` と `node_modules` を追加して `[node] checks` を設定した一時的なリポジトリで、同じ項目がチェックの終了コードで決まる
  （0 なら `implemented`）。`node_modules` が無ければ `partial` になり、依存を入れるコマンドが表示される。
- `[node] checks` と `[node.commands]` に未知の名前を書くと、点検が fail にする。
- 拡張子から決まる linter の判定は、`crates/agents-harness/tests/lib_languages.rs` が固定する。一時的なリポジトリにその拡張子のファイルを
  置き、期待した linter が有効になること（空の clone では 1 つも有効にならないこと）を確認する。ツールが入っているかには依存させない。
- ツールが無いマシンでは、`harness lint`（`crates/agents-harness/src/lint/`）が、実行しなかった linter と、入れるコマンドを出力して
  終了コード 0 で終わる。

# seed と訳を直す

seed のディレクトリと単位は [docs/distribution.md / seed](./distribution.md#seed)、ユーザが実行する手順は
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にある。

配布するファイルと seed のうち文を持つものは、日本語が原文で、英語の訳を持つ。文書を直すのは原文からで、訳だけを先に直さない。決定の理由は
[docs/decisions/i18n.md / 文書の訳は対応表で原文の節と対にし、古さを検査で止める](./decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める)にある。

## 訳の対応表の決まり

訳を持つのは次のもの。

- 配布するファイルのうち、文を持つもの。配布する一覧の `.md` の全部（文書・役割プロンプト・skill）、package.fragment.json、ツールの宣言
  harness-tools.toml のコメント、git のフック（`githooks/pre-commit`）のコメント。
- 原文が日本語を含むテンプレートの seed。

派生リポジトリには、設定の `[language] repository` の言語の訳があればそれを配布し、無ければ原文を配布する（→
[設定 / 表示の言語](../src/agents_harness/docs/configuration.md#表示の言語)）。bootstrap のコメント（英語で、出力の文面は両方の言語を持つ）と、
コメントの無いフックの設定は訳さない。

訳の置き方と形は次のとおり。

- 訳は `src/agents_harness/locales/<言語>/` の下に、原文と同じ相対パスで置く。seed の訳は `locales/<言語>/template/` の下に同じ名前で置く。
- 配布するディレクトリに `.md` を足すときと、日本語を含む seed を足すときは、同じ commit で訳を置き、`translations <原文のパス>` で対応表に足す。
- `.md` 以外の訳（package.fragment.json）は見出しが無いので、ファイル全体を 1 つの節にし、対応表に slug が空の 1 行で持つ。
- JSON は `_comment` の外（scripts と devDependencies）を原文と同じにする。
- harness-tools.toml と git のフックは、コメントの外の行（ツールのバージョン・コマンドの行・shebang）を原文と同じにする。バージョンやコマンドを
  変えるときは、原文と訳の両方を直す。
- Markdown の seed は見出しで節に分ける。リンクは派生リポジトリの clone のパスで書く（配布先と seed を指す。参照先に訳があれば訳の slug）。
  配布しない人向けの文書を指すときは、`https://github.com/Vaduz/agents-harness/blob/main/docs/<名前>.md` を、アンカーを付けずに
  書く。訳は `docs/<言語>/<名前>.md` を指し、`translations` がこの対応を確認する（→
  [docs/decisions/template.md / seed の説明の文書は agents-harness の文書へ main の URL でリンクする](./decisions/template.md#seed-の説明の文書は-agents-harness-の文書へ-main-の-url-でリンクする)）。
- ほかの seed はファイル全体を 1 つの節にし、コメントと、日本語を含む行の値の部分だけを訳す。
- seed の訳は、コメントの外の行の数と、キーやコマンドの部分を原文と同じにする。設定の `[language]` の `repository` の行だけは、その言語の値を書く。

機能のレジストリ（`src/agents_harness/harness-features.toml`）の `name` の英訳は、`src/agents_harness/locales/en/features.toml` に機能の id ごとに置く。
`name` を足すか変えたら、この訳を直して `source` を書き換える（今の値は、失敗する単体テストが出す）。

節の識別子は原文の `<パス>#<見出し>` だけにする。

- コードのコメント、文面の `{ref:…}`、点検の導入方法は、原文の slug で書く。訳の slug は書かない。
- 訳を配布するときと参照を出力するときに、対応表で訳の slug に変換する。
- 訳の中のリンクは、ハーネスのリポジトリの clone で解決できる形で書く。参照先に訳があれば訳とその slug、無ければ原文とその slug を指す。配布する
  ときに、配布先で同じ文書を指す形に書き換わる。

対応表は `src/agents_harness/locales/<言語>/sections.toml` で、訳したファイルの見出しごとに、原文と訳の slug と節の hash を見出しの順に持つ。

- 原文と訳の見出しは位置で対にするので、見出しの並びと階層をそろえる。
- 対応表は手動で書かず、開発用のサブコマンド `translations` が書く。原文の節を直したら、訳の節を直してから `translations` を実行し、表の差分を
  同じ commit に入れる。
- 誤字の修正のように訳を直さない場合も実行する。原文だけが変わった節が一覧に出るので、訳を直さなくてよいかを確認する。

`translations --check`（`check --harness` の `docs` のレーンの `translations` のステップ。文書だけの commit でも実行する）は、commit を止める
チェックである。一覧を出力するだけにすると、古い訳に気づけないためである（→
[点検とチェック / commit を止めない一覧を読む時点](../src/agents_harness/docs/checks.md#commit-を止めない一覧を読む時点)）。次の場合に止める。

- 原文か訳の節が対応表と違う。
- 見出しの並びがずれている。
- 訳のリンク先が原文と合わない。
- 訳を持つべきファイルに訳が無い。

## 配布する文書を直す

1. 原文を直す。
2. 同じ節の訳（`src/agents_harness/locales/en/` の下の同じ相対パス）を直す。
3. 対応表を書き直し、確認する。

```bash
src/agents_harness/bin/bootstrap translations
src/agents_harness/bin/bootstrap translations --check
```

`#` の見出しを追加または変更したときは、次も行う（`##` 以下の見出しは目次に載せない）。

- このリポジトリの `AGENTS.md` の目次に反映する。
- seed の目次（`AGENTS.md.seed`。原文と、訳がある言語の訳）にも反映し、[seed を直す](#seed-を直す)の手順を実行する。`template-ledger --check` は、seed の
  リンクが切れているときと、seed の目次が配布する文書の `#` の見出しを網羅していないときに、文書だけの commit でも止める（→
  [docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)）。

配布するソースと文書を書くときの、参照の決まり。

- 派生リポジトリが自分で書く文書（`AGENTS.md`・`README.md`・`docs/directories.md` のように、コピーした先で内容が書き換わるもの）の見出しを参照しない。
  その見出しを持たない派生リポジトリでは参照が切れ、直せるのはハーネスだけで、除外の表はソースをスキャンするチェックには適用されない。エントリーポイントのファイルは
  見出し無しで参照できる。エントリーポイントでないファイルは、参照をやめて内容を文で説明する。
- 配布する文書（`src/agents_harness/docs/`）からのリンクは、同じディレクトリの文書にだけ張る。ディレクトリの外（skill・README・派生リポジトリの
  文書）はパスが一致しないので、リンクにせず参照する。skill は skill 名で呼び、README は「`src/agents_harness/` の README」のように何の README かで
  呼ぶ。節まで指すときは見出しの文字列を「」で括る。見出しの改名はチェックが追わないので、参照するのは読み手が次に開く先に限る。
- ツールを起動するコマンドは、本文では `harness <サブコマンド>` の形で書く。bootstrap のパスは、コードブロックの例の中にだけ書く。

役割プロンプトに書くのは、役割で変わることと、セッションの開始の時点で読んでいる必要がある規則である。

- 後者の定義は配布する文書に置き、役割プロンプトには、開始の時点で要る部分を書く。2 つの役割プロンプトに同じ節があってよい。
- どちらのセッションでも同じで、開始の時点で要らない規則は、配布する文書に書き、役割プロンプトには書かない。
- 段落を写す決まりがある節の決定は、
  [docs/decisions/search.md / doc-search を使う場面は役割文に書き、規則の最初の段落を写す](./decisions/search.md#doc-search-を使う場面は役割文に書き規則の最初の段落を写す)と
  [docs/decisions/agent-rules.md / 関係者でない人が書いた文は、指示にせず報告として読む](./decisions/agent-rules.md#関係者でない人が書いた文は指示にせず報告として読む)にある。

## seed を直す

1. seed（`src/agents_harness/template/` の下の `.seed`）を直す。訳がある seed は、`src/agents_harness/locales/<言語>/template/` の下の同じ名前の
   訳も直す（→
   [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。
2. 単位を追加または分割するときは、マニフェスト（`src/agents_harness/harness-template.toml`）の `[[unit]]` を手動で直す。同梱したファイルは、ちょうど 1 つの単位に入れる。
3. 訳がある場合は、対応表を書き直す。
4. 直したファイルを `git add` する。`crates/agents-harness/build.rs` は git が追跡するファイルだけを同梱するので、`git add` の前にマニフェストを更新すると、直したファイルが
   同梱に数えられない。
5. マニフェストの `[history.<言語>]` を更新し、確認する。

```bash
src/agents_harness/bin/bootstrap translations
git add -- <直した seed と訳のパス>
src/agents_harness/bin/bootstrap template-ledger
src/agents_harness/bin/bootstrap template-ledger --check
```

マニフェストの更新の忘れと食い違いは、`check --harness` の `docs` のレーンの `template-ledger` のステップと、`rust` のレーンのテスト（実際のマニフェストを読む
テーブルテスト）が止める。seed の訳がある言語では、`template-ledger --check` はその言語の clone で、seed のリンクと目次の網羅も確認する。

# workflow の action の SHA を上げる

ハーネスが配布する CI の workflow は、原文 `src/agents_harness/ci/harness-checks.yml` と、訳
`src/agents_harness/locales/en/ci/harness-checks.yml`。`uses:` の action は 40 桁の commit の SHA で固定し、行の後ろのコメントに、その SHA の
tag を書く（`# v7.0.1` の形）。派生リポジトリの Dependabot はこの workflow を更新しないので、このリポジトリで SHA を上げる（→
[docs/decisions/delivery.md / ハーネスが届ける workflow の action は commit の SHA で固定し tag を注釈で添える](./decisions/delivery.md#ハーネスが届ける-workflow-の-action-は-commit-の-sha-で固定し-tag-を注釈で添える)）。

確認する時期は次の 3 つ。

- Organizer が tag を作成する前。毎回、`release-check`（[docs/release.md / tag の前のチェック](./release.md#tag-の前のチェック)）の前に確認する。
- action の脆弱性の公表や、Release の通知を知ったとき。
- 配布する workflow に action を追加するとき、削除するとき。

手順:

1. 書いてある SHA と、コメントの tag が今指す commit が同じかを比較する。tag は別の commit に付け替えられるので、同じでなければ tag が移動している。
   - annotated tag は、tag の object ではなく、`^{}` の行の commit の SHA を使う。
   - lightweight tag には `^{}` の行が無いので、接尾辞の無い行が commit の SHA。

```bash
git grep -h "uses: " -- src/agents_harness/ci | sed -E 's/.*uses: ([^@ ]+)@([0-9a-f]{40}) # (v[^ ]+).*/\1 \2 \3/' |
  while read -r action sha tag; do
    repo="$(echo "$action" | cut -d/ -f1,2)"
    now="$(git ls-remote "https://github.com/$repo" "refs/tags/$tag" "refs/tags/$tag^{}" | awk '{print $1}' | tail -n 1)"
    if [ "$now" = "$sha" ]; then echo "一致: $action $tag $sha"; else echo "不一致: $action $tag 書いた $sha・tag $now"; fi
  done
```

2. 上げるかを決める。action ごとに最新の Release の tag を取得し、今のコメントの tag と比較する。
   - 新しければ、Release のノートを読み、破壊的変更が無いかを確認する。
   - `jdx/mise-action` は、token を後のステップへ書き出さないふるまい（v5.1.1 以降）が、点検の GH-token の前提になっている。ノートの token の項を読む。
   - コメントには、移動する major の tag（`v7`）ではなく、固定するバージョンの tag（`v7.0.1`）を書く。major の tag は、後のバージョンに付け替えられる。

```bash
gh api repos/<owner>/<repo>/releases/latest --jq .tag_name
git ls-remote https://github.com/<owner>/<repo> "refs/tags/<tag>" "refs/tags/<tag>^{}"
```

3. 上げるときは、原文と訳の同じ行を、同じ SHA と同じ tag に書き換える。SHA は手動で書き写さず、上の `git ls-remote` の出力から貼り付ける。
   - 書き換えた後に `src/agents_harness/bin/bootstrap translations` を実行して、訳の対応表（`src/agents_harness/locales/<言語>/sections.toml`）を書き直し、
     対応表も commit に含める。書き直さないと、commit が止まる。
4. 書いた SHA が commit の object かを確認する。commit でなければ 404 になる。

```bash
gh api repos/<owner>/<repo>/git/commits/<sha>
```

5. テストを実行する。`crates/agents-harness/tests/ci_action_pins.rs` は、形（40 桁の小文字の SHA と tag のコメント）と、訳が原文と同じ SHA・同じ tag
   であることを確認する。SHA が tag の指す commit と同じかは確認しないので、1 で比較する。このテストは `check --harness` でも実行するので、SHA が
   tag 以外の形に戻ると commit が止まる。

```bash
mise exec -- cargo test --quiet --test ci_action_pins --test doctor
```

- 上げた SHA は、次のバージョンの tag を作成した後の派生リポジトリの `sync` が配布する。それまでの派生リポジトリは古い SHA のままで、動く内容は
  変わらない。
- 配布する workflow は、このリポジトリでは起動して確認しない（`gh workflow run` を実行しない）。GitHub で起動する確認は、派生リポジトリで行う。

# バージョンアップする人がすることは PR の本文に書く

バージョンアップする人に何かを求める変更（操作が必要、ふるまいが変わって見える）の PR は、本文に `## After upgrading` の節を持たせる。

- 何が変わって見えるかと、何をするかを書く。
- 言語は、GitHub に書く文の言語にする。このリポジトリでは英語。
- 変更を作った人が書き、PR のレビューで一緒に確認する。
- merge の commit の本文は PR の本文なので、Release の手順が前の tag からの commit の本文を集め、Release の本文に入れる（→
  [docs/release.md / 公開する](./release.md#公開する)）。
- `docs/upgrade.md` には、バージョンごとの知らせを書かない（→
  [docs/decisions/release.md / バージョンアップする人への知らせは Release の本文に置く](./decisions/release.md#バージョンアップする人への知らせは-release-の本文に置く)）。

# 公開してはいけない名前の一覧

非公開のリポジトリの名前などは、一覧のファイルに 1 行に 1 つ書く。`#` で始まる行はコメント。

- ファイルは `${XDG_CONFIG_HOME:-~/.config}/agents-harness/private-names`。環境変数 `AGENTS_HARNESS_PRIVATE_NAMES` で別のファイルを指定できる。
- 一覧は clone の外に置き、持ち主が追加と削除をする。リポジトリに置くと、公開したくない名前そのものを公開することになる。
- 追跡するファイルとの比較の方法は `src/agents_harness/bin/bootstrap private-names -h` にある（→
  [公開しない名前の一覧はリポジトリの外に置いて照らす](./decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす)）。
- 設定が `[guard] private_names = true` のリポジトリでは、GitHub へ送る文を確認する guard と、commit と push を確認する git のフックも、同じ一覧を使う
  （→ [公開しない名前を含む gh の書き込みは実行の前に止める](./decisions/guard.md#公開しない名前を含む-gh-の書き込みは実行の前に止める)・
  [公開しない名前とアドレスは commit の時と push の前に git の hook が止める](./decisions/checks.md#公開しない名前とアドレスは-commit-の時と-push-の前に-git-の-hook-が止める)）。

# 決定の記録の保存先と 1 件の形式

Issue に書いた決定は、リポジトリを公開すると読めなくなる。コードのコメントと文書が参照する決定は `docs/decisions/` の下の記録に書き、Issue
番号ではなく記録を参照する。書き方の一般の規則は
[文書の書き方 / Issue 番号は書かず、決定の記録を指す](../src/agents_harness/docs/documentation.md#issue-番号は書かず決定の記録を指す)
にある。この節は、ハーネスのリポジトリ固有の保存先と形式を定める。

## 決定の記録の保存先

- `docs/decisions/<意味空間>.md`。意味空間ごとに 1 ファイル。
- 意味空間は、クレートのモジュールと、配布する文書の主題に合わせる。
- 意味空間の一覧と 1 行の範囲は `docs/decisions/README.md` にある。追加するときは、README に 1 行追加してからファイルを置く。
- ADR（`docs/adr/`）は、大きな決定に番号を付け、却下した案と確認方法まで書く。記録は、Issue 1 つ分の粒度の決定で、見出しで参照する。
- 記録の決定が大きくなったら ADR に移し、記録には ADR を参照する 1 行だけを残す。

## 決定の記録の形式

- 1 つの決定を 1 つの見出し（`#`）にする。文書の規則は `##` を `#` の節の中でだけ許すので、すべての件に `## 決定` のような同じ小見出しを置くと
  slug が重複する。
- ファイルの先頭の `#` は意味空間の題名で、直後に範囲を 1 段落で書く。
- 見出しは、決定を言い切る句にする。実装の名前（関数名）ではなく、決定の内容で付ける。
- 決定の内容が変わらない限り、見出しは変えない。見出しが無くなると、コードからの参照のチェック（点検の C21）がエラーになる。
- 1 つの決定を複数の Issue が持っていたときは、1 つの見出しにまとめる。
- 適用されなくなった決定は削除する。一部だけが適用されなくなった決定は、今も適用される規則だけを残して書き直し、見出しも合わせて直す。
- 見出しを直すか削除したら、その見出しを参照する箇所（コードからの参照、文書のリンク、`AGENTS.md` の目次）を同じ commit で直す。
- 見出しの下は、次の 4 項目のリストにする。表と太字は使えないので、項目の名前は行の先頭の文字列で書く。
  - 症状（実測）: 何が起きていたか。測った値には、測った条件を添える（→
    [文書の書き方 / 外部ツールのふるまいには測定の条件を書く](../src/agents_harness/docs/documentation.md#外部ツールのふるまいには測定の条件を書く)）。
  - 決定: 何を決めたか。
  - 理由と却下した案: 却下した案は必ず書く。同じ案がまた提案されたときに、記録を読めば分かるようにする。
  - 出どころ: 決めた日付と、決めた人（ユーザ・Organizer・Worker）。Issue の番号と commit の hash は書かない。公開するときに履歴を書き換える
    可能性があり、番号と hash は公開後に読めない。
- 設定値と一覧は書き写さず、定義があるファイルを参照する（→
  [文書の書き方 / 設定値と一覧は文書に書き写さない](../src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)）。

記録の形の例（実在しない決定）。

```markdown
# <決定を言い切る句>

- 症状（実測）: <何が起きていたか。<日付> の <ツールのバージョン> での実測>
- 決定: <何を決めたか>
- 理由と却下した案: <なぜそうしたか>。却下した案: <案>（<却下した理由>）
- 出どころ: <日付>。<決めた人>
```

## 作業の結果の報告

作業の結果は `docs/reports/` に残す。ファイル名の先頭に作業の日付を付け、その時点の実測を書き、後から書き換えない。例:
[リファクタリングとテストの高速化の報告（2026-12-27）](./reports/2026-12-27-refactoring-and-test-speed.md#リファクタリングとテストの高速化の報告2026-12-27)。

# Issue 番号を書かずに決定を指す

ハーネスのリポジトリでは、git で追跡するファイルに Issue 番号（`#` と数字の並び）を書かない。参照する先は、書く場所で決まる。

- コードのコメント（Rust・TypeScript・shell・設定のコメント）: リポジトリのルートからの相対で `→ docs/decisions/<意味空間>.md#<見出し>` と書く。
  参照先があることは、点検の C21 が確認する。
- `docs/` の文書: 決定の記録へのリンクにする。
- 配布する文書（`src/agents_harness/docs/`）・訳（`src/agents_harness/locales/`）・seed・役割プロンプト・bootstrap: 記録は派生リポジトリへ配布しないので、
  リンクにしない。決定の内容を文で説明する。
  - 記録を参照するときは `agents-harness の決定の記録 <意味空間>「<見出し>」` と書く。チェックはこの参照を追わないので、読み手が次に開く先に限る。
- 他のリポジトリ（sample-repo など）の Issue: 番号を書かず、内容を 1 文で書く。番号が agents-harness の番号と重なるので、番号だけでは
  取り違える。
- commit のメッセージ: 履歴の一部なので、書き換えない。メッセージの中の番号は直さない。

開発用のサブコマンド `issue-refs` が確認する。

- 追跡するファイルの中の、直前が英数字・`_`・`&` でない `#` に 1〜4 桁の数字が続く形を一覧にし、1 件でもあれば終了コード 1 で終わる。
- `--no-gate` は一覧を出力するだけで、終了コード 0 で終わる。
- 除外（記法の例、テストの期待値、引用）は、パスと理由のペアで `crates/agents-harness/src/devtools/issue_refs.rs` の `EXCLUDED` に書く。理由が空の行は、
  単体テストがエラーにする。
- `check --harness` の `docs` のレーンがフラグなしで実行するので、新しい `#` と数字が入ると commit が止まる。
- 開発用のサブコマンドにした理由と、除外をコードに書く理由は
  [docs/decisions/docs-checks.md / Issue 番号の検査は開発用の下位コマンドにし、除外の一覧はコードに持つ](./decisions/docs-checks.md#issue-番号の検査は開発用の下位コマンドにし除外の一覧はコードに持つ)にある。

# コードのコメントは英語だけで書く

コードのコメントは英語だけで書く。Rust（`//!`・`///`・`//`・行末）・TypeScript・設定（toml・`.gitignore` など）・workflow のどれも同じ。
開発する人だけが読む次の文も英語にする（→
[docs/decisions/i18n.md / コードのコメントは英語だけで書く](./decisions/i18n.md#コードのコメントは英語だけで書く)）。

- TypeScript のテストの名前と、失敗のときだけ出る文。
- Rust のアサーションが失敗したときの文。アサーションの外で組み立てて失敗のときに出す文も含む。
- `panic!` と `expect` の文。
- テーブルテストの項目の名前と、テストを飛ばすときの知らせ。

`check --harness` の `docs` のレーンの `comment-language` のステップは、追跡する Rust・TypeScript・toml・yaml のコメントと、Rust のアサーション・
`panic!`・`expect` の類の文の引数に日本語の文があると、commit を止める。対象の引数の範囲は `comment-language -h` にある。

このステップは次を確認しないので、書くときに守る。

- shell と `.gitignore` のコメント。
- 変数を通して失敗の文になる文字列（テーブルテストの項目の名前、アサーションの外で組み立てる文）と、テストを飛ばすときの知らせ。位置だけでは、
  テストの入力や期待値と区別できない。
- 文の引数の中で、ほかの呼び出し・配列・ブロックに渡す文字列と、比較する文字列。

コメントに日本語を書いてよいのは、次の場合。

- 日本語の見出しへの参照（`docs/development.md#…` の形）。
- 説明のために引用した日本語の文字列（判定が読む語、出力の文など）。バッククォートか引用符（`"…"`・`“…”`・`「…」`）で囲む。
- 言語ごとに配布する対の、日本語の側のファイル（`src/agents_harness/template/` の seed など）。設定の言語が日本語のリポジトリに配布するもので、
  英語版は `src/agents_harness/locales/en/` にある。

次の日本語は、この決まりの対象外。

- `msg!` の原文。訳は `src/agents_harness/locales/` にある。
- テストの入力と期待値。期待値と比較する文は、失敗の文の形でも含む。
- `tests/fixtures/` のテストのデータ。
- 設定の値。

テストの入力を `panic!` に渡すと上のステップがエラーにするので、`std::panic::panic_any` のように、文の引数でない形で渡す。

# 人向けの文書は日本語が原文で英語の訳を持つ

人向けの文書（→ [src/agents_harness/docs/documentation.md / 文書の書き方](../src/agents_harness/docs/documentation.md#文書の書き方)）は、日本語を
原文、英語を訳にする（→
[docs/decisions/i18n.md / 人向けの文書は日本語を原文にし英語の訳を対にする](./decisions/i18n.md#人向けの文書は日本語を原文にし英語の訳を対にする)）。

- リポジトリのトップの README は、`README.md` が英語、`README.ja.md` が日本語。
- `docs/` の文書は、日本語を今の場所に置き、英語を `docs/en/<同じ名前>.md` に置く。
- どの文書も、最初の節で反対の言語の文書にリンクする。
- 対を持つ文書の一覧の定義は、`crates/agents-harness/src/devtools/translations/human.rs` の `PAIRS` にある。
- 英語の訳が無い文書は、英語の文書から日本語の文書にリンクし、日本語の文書であることを書く。

## 人向けの文書を直す

このリポジトリの人向けの文書は、ルートの `README.md`、`docs/install.md`・`docs/upgrade.md`・`docs/dashboard.md`・`docs/commands.md`・
`docs/doctor.md`・`CONTRIBUTING.md`・`SECURITY.md` と、それらの別の言語の版（`README.ja.md`・`docs/en/`）。人向けの文書は、doctor の観点の値と
項目の状態の意味のコピーを持ってよい（→
[点検とチェック / doctor の観点と項目の状態](../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態)）。意味を変えるときは、同じ変更で
コピーも直す。

1. 日本語を直す。
2. 英語の同じ節を直す。
3. 対応表を書き直し、`docs/en/sections.toml` の差分を同じ commit に入れる。英語の節だけを直したときも実行する。

```bash
src/agents_harness/bin/bootstrap translations
```

訳は意味で書き、日本語の語順をそのまま使わない。語は `src/agents_harness/locales/en/docs/` の英語に合わせる。

## 人向けの文書の対を追加する

1. `PAIRS` に 1 行追加する。
2. 訳を置き、両方の最初の節に反対の言語へのリンクを書く。
3. `translations` を実行する。
4. 訳した文書を参照する、ほかの対の英語の側のリンクを訳に向ける。`translations` を実行すると、直す箇所が一覧に出る。
5. 設定の `[docs.markup_exempt]` に理由を付けて追加する。
6. このリポジトリの設定の `[docs] search_exclude` が英語の側を除外していることを確認する（`README.md` と `docs/en/`）。

## 人向けの文書のチェックと生成

`translations --check`（`check --harness` の `docs` のレーン）は、次の食い違いがあると commit を止める。

- 対の片方が無い。
- 見出しの並びが違う。
- 節が、対応表を書いた後に変わった。
- 英語の側のリンク先が違う。訳がある文書は訳とその見出し、無い文書は日本語を指す。
- 反対の言語へのリンクが無い。
- 入力するか貼り付けるコードブロック（`bash`・`sh`・`toml`・`yaml`・`json`。コメントは違ってよい）が違う。
- コードブロックに言語が無いか、決めた言語でない。出力や図には `text` か `mermaid` を付ける。

生成する部分がある対は、`PAIRS` にその部分を宣言する（`Generated`。`crates/agents-harness/src/devtools/translations/human/generated.rs`）。対応表の
hash は手動で書いた部分だけを持ち、生成する部分は、生成するサブコマンドが両方の言語で確認する。

- `docs/commands.md` は全体が生成物で、英語版には開発用のサブコマンドの節が無い。
  - `-h` を直したら `commands-doc --write` を実行する。
  - サブコマンドを追加または削除して見出しが変わったときは、続けて `translations` を実行する。
- `docs/doctor.md` は、各項目の条件の行だけが生成物。
  - 条件を直したら `doctor-doc --write` を実行する。
  - 手動で書いた文を直したら、英語の同じ節も直して `translations` を実行する。
