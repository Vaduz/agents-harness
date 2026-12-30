# ハーネスの構造

# package の構成と名前

- CLI の名前（バイナリの名前）は `harness`（→
  [docs/decisions/architecture.md / CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）](./decisions/architecture.md#cli-の名前は-harness-にするpackage-名confd-の名前は-agents-harness-のまま)）。
- クレートの名前、GitHub のリポジトリの名前は `agents-harness`。mise の conf.d に書くツールの名前は `github:Vaduz/agents-harness`。
- 次の名前は変えない。派生リポジトリが管理するファイルか、ユーザが入力するコマンドに書かれているので、変えるとすべての派生リポジトリで
  書き換えが必要になる。
  - 設定ファイルの名前 `.config/agent-harness.toml`。
  - 環境変数の接頭辞。環境変数の名前は `AGENT_<名前>` の形。
  - guard の回避手段 `AGENT_GUARD_OK`。

# ソースと同梱データのディレクトリ

このリポジトリのディレクトリごとの中身は次のとおり。これはディレクトリの単位の一覧で、機能とは 1 対 1 に対応しない。1 つの機能が複数の
ディレクトリにまたがり、1 つのディレクトリに複数の機能がある。機能の単位の定義は `src/agents_harness/harness-features.toml` にある。

## ルートのディレクトリ

- ルートの `Cargo.toml` が Cargo の workspace。`Cargo.lock` は git で追跡し、`target/` は ignore する。`rustfmt.toml` は `cargo fmt` の
  設定。
- `crates/agents-harness/` — 実行ファイルのクレート。
  - `crates/agents-harness/Cargo.toml` がクレートの名前（`agents-harness`）とバージョンを持つ。バージョンは固定の値で書く。
  - tag の名前とバージョンが一致することは、Release の前に `release-check <tag>` で確認する（→
    [docs/release.md / tag の前のチェック](./release.md#tag-の前のチェック)）。
  - クレートの中の分け方は [crate の module の配置](#crate-の-module-の配置) にある。
- `src/agents_harness/` — package に入るものの実体。派生リポジトリへ配布するファイル、実行ファイルが同梱するデータ、TypeScript のチェッカー。
- `tests/` — TypeScript の単体テストと、その `package.json`・`bun.lock`。
  - 実行ファイルには入れない。
  - テストは `src/` の下の実体を相対パスで import する。
  - ルートに `package.json` は置かない。`[node] enabled = "auto"` はルートの `package.json` の有無で決めるので、置くと常に有効になり、
    言語に依存しない中核という前提が成り立たなくなる。`tests/package.json` はルートではないので、言語ガードに影響しない。
  - `check --harness` の `ts-unit` のステップが実行する。
  - Rust のテストは `crates/agents-harness/tests/` にある。
- `docs/` — このリポジトリ自身の文書。派生リポジトリへは配布せず、同梱もしない。
  - ユーザ向けの文書。
  - 開発の手順（`docs/development.md`）、ハーネスの構造（この文書）、配布の仕組み（`docs/distribution.md`）、`harness watch` の設計
    （`docs/watch-design.md`）。
  - 決定の記録（`docs/decisions/`。→
    [docs/development.md / 決定の記録の保存先と 1 件の形式](./development.md#決定の記録の保存先と-1-件の形式)）、ADR（`docs/adr/`）、
    まとまった作業の報告（`docs/reports/`）。
- `.config/` — このリポジトリ自身の設定と、mise のツールの宣言。同梱しない。`.config/agent-harness.toml` には、ハーネス自身のチェックの値
  （文書のチェックの `[docs]` など）も書く。
- `.agents/`・`.claude/`・`.codex/` — このリポジトリ自身のフックの設定と、skill への symlink（→
  [docs/development.md / このリポジトリのフックの設定](./development.md#このリポジトリのフックの設定)）。
- `.github/` — Issue のテンプレートと、macOS で起動を確認する workflow（→ [docs/release.md / CI](./release.md#ci)）。
  - `.github/README.md` は作らない。GitHub はリポジトリの README を `.github/` → ルート → `docs/` の順に検索するので、ルートの
    `README.md` の代わりに表示される。
- `log/`・`tmp/` — 実行中のログと作業用のファイルのディレクトリ。git で追跡するのは `.gitkeep` だけ。

## src/agents_harness/ の中

package に入るもの（コマンドとフック・bootstrap・配布する文書・skill・役割プロンプト・git のフック・TOML の一覧・ツールの宣言）の実体は、
`src/agents_harness/` の下に置く。ルートの直下には、package に入らないものだけを置く。

- `src/agents_harness/bin/` — bootstrap（`src/agents_harness/bin/bootstrap`）。フックの設定・git のフック・npm の scripts はこのファイルを起動する。
  `sync` が派生リポジトリへ配布する。中身は [docs/distribution.md / bootstrap](./distribution.md#bootstrap)。
- `src/agents_harness/docs/` — 派生リポジトリへ配布するハーネスの文書（→ [docs/distribution.md / 配布する文書](./distribution.md#配布する文書)）。
  このリポジトリ自身の決定は入れない。
- `src/agents_harness/skills/` — skill。すべて同梱する。このリポジトリだけで使う skill（fix-issue と doc-maintenance）も含む。どの skill を
  配布するかは配布の一覧で決まる。
- `src/agents_harness/prompts/` — 役割プロンプト。
- `src/agents_harness/githooks/` — git のフック。
- `src/agents_harness/wiring/` — 派生リポジトリのフックの設定（Claude と Codex）。`sync` がこの内容を派生リポジトリの設定にマージする。
- `src/agents_harness/template/` — テンプレートの seed。派生リポジトリでのパスに `.seed` を付けた名前で置く。訳は
  `src/agents_harness/locales/<言語>/template/` の下に同じ名前で置く。
- `src/agents_harness/ci/` — ハーネスが管理し、派生リポジトリへ配布する CI の workflow。
- `src/agents_harness/code/`・`src/agents_harness/deps/` — TypeScript のチェッカー。`src/agents_harness/_lib/` は 2 つに共通の関数。実行ファイルが
  データとして同梱する（→ [TypeScript のチェッカー](#typescript-のチェッカー)）。
- `src/agents_harness/schema/` — 記録（message・task・watch のイベント）の JSON Schema。同梱しない。
- `src/agents_harness/locales/` — 訳。実行ファイルが同梱する。
  - 出力の文の訳と `--help` の説明の訳。英語は `src/agents_harness/locales/en/messages.toml` と `src/agents_harness/locales/en/help.toml`。この 2 つは
    派生リポジトリへ配布しない（→
    [設定 / 表示の言語](../src/agents_harness/docs/configuration.md#表示の言語)）。
  - 機能のレジストリの名前の英訳は `src/agents_harness/locales/en/features.toml`。これも配布しない。
  - 配布するファイルの訳（文書・役割プロンプト・skill・Node の設定の一部・CI の workflow・tmux の配置・ツールの宣言・git のフック）は、
    原文と同じ相対パスで置く。節の対応表は `src/agents_harness/locales/en/sections.toml`。
  - 設定の言語の訳がある clone には、原文の代わりに訳を、原文の配布先に置く（→
    [docs/development.md / 訳の対応表の決まり](./development.md#訳の対応表の決まり)）。
- `src/agents_harness/harness-features.toml` — 機能のレジストリ。点検がここから機能のファイルを取得する。
  - `files` — 機能を構成する、このリポジトリのソースのパス（`src/`・`docs/`・`tests/` など）。
  - `template_files` — 機能が使う、テンプレートが置くファイル。
  - 1 つの機能について、何を防ぐか、前提、ファイル、有効化のキー、対象のホスト、確認方法、欠けを持つ。
  - 欠け（`gaps`）は、機能が対象にしないことと、どの確認も見ないことである。
  - 点検の T12 は、レジストリと、この clone と doctor の項目との食い違いを調べる。調べる内容は
    `crates/agents-harness/src/agents/doctor/t/t12.rs` の `check_t12()` の説明にある。
- `src/agents_harness/harness-delivery.toml` — 派生リポジトリへ配布するファイルの一覧と、キー単位でマージする設定（→
  [docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)）。
- `src/agents_harness/harness-template.toml` — テンプレートの seed の単位と、言語ごとの、パスごとの過去のバージョンの blob の名前
  （`[history.<言語>]`）。文書のチェックと点検も、このリポジトリに無い seed を見分けるために読む。決定は
  [docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)と
  [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)。
- `src/agents_harness/harness-tools.toml` — ハーネスに必要な CLI ツールの宣言。
  - このリポジトリの mise は、`.config/mise/conf.d/harness-tools.toml`（このファイルへの symlink）から読む。
  - コメントが英語の `src/agents_harness/locales/en/harness-tools.toml` は、英語の派生リポジトリへ配布する。ツールのバージョンを変えるときは、
    両方を直す。
  - このリポジトリに mise が無いマシンでは、点検の C31 は実体と動作を確認しない観点にする（mise はあれば使う側）。
- `src/agents_harness/package.fragment.json`・`src/agents_harness/tmuxp.yaml` — 派生リポジトリへ配布する Node の設定の一部と、tmux の配置。
  - このリポジトリは自分の配置（`.config/tmuxp.yaml`）を持たない。package の配置と役割プロンプトを読む。
- 直接実行するファイルの shebang と実行権限の決まりは [crate の module の配置](#crate-の-module-の配置) にある。
- README は `src/agents_harness/` に 1 つだけ置く。配布する文書は、配布する文書の
  外へリンクしないので、README は名前で参照する（→ [docs/distribution.md / 配布する文書](./distribution.md#配布する文書)）。

## 実行ファイルへの同梱のしかた

- 実行ファイルは、配布するデータ（文書・役割プロンプト・skill・フックの設定・git のフック・bootstrap・配布の一覧とツールの宣言の TOML・
  Node の設定の一部・TypeScript のチェッカーなど）を include_dir のクレートで同梱する。
- 同梱するデータの定義は `src/agents_harness/` にある。ビルドはそこを読むので、コピーを別に持たない。
- 実行ファイルは、同梱したファイルを package の中のパス（`src/agents_harness/` からの相対パス）で読む（`crates/agents-harness/src/data.rs`）。
  実行ファイルの位置からディレクトリを検索する処理は持たない。
- `crates/agents-harness/build.rs` は、git が追跡するファイルだけを実行ファイルに入れる（→
  [docs/decisions/architecture.md / 同梱は追跡ファイルだけを build.rs で写す](./decisions/architecture.md#同梱は追跡ファイルだけを-buildrs-で写す)）。
  `docs/`・`tests/`・`.config/` のハーネス自身の設定は同梱しない。
- `src/agents_harness` のディレクトリをコードに書くときは、`crates/agents-harness/src/data.rs` の `PACKAGE_DIR`・`PACKAGE_PREFIX` と、定数のパスを
  組み立てる `package_dir!` マクロを使う。
- 次の場所は、このパスを直接書く。
  - `crates/agents-harness/build.rs` と bootstrap（sh）。クレートのモジュールを読めないので、同じ値をそれぞれが持つ。
  - コードから文書を参照するパスと、出力の文の中の参照の書式。
  - 書き換えない箇所の表（`crates/agents-harness/src/delivery/rewrite/keeps.rs` の `KEEP_SECTIONS`・`KEEP_SPOTS`）。配布する文書の文面を
    記録した表なので、ディレクトリと合わなくなると `stale_keeps` が空でなくなり、単体テスト `bundled_docs_rewrite_cleanly` が失敗する。
  - 過去のパスの記録（`crates/agents-harness/src/githooks.rs` の `PREVIOUS_ENTRY_MARKS`）。

# crate の module の配置

実行ファイルのコードは `crates/agents-harness/` にある。モジュールの割り当ての定義は、`crates/agents-harness/src/main.rs` の `mod` の並びと、
各モジュールの冒頭のコメントにある。モジュールの一覧はこの文書に書き写さない（→
[文書の書き方 / 設定値と一覧は文書に書き写さない](../src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)）。

- チェックする対象ごとにモジュール（ディレクトリ）を分け、名前は何を確認するかで付ける。ディレクトリに迷うものは、対象を先に決めてから置く。
- 判定は I/O（ファイル・子プロセス・出力）を持たない関数に閉じ、I/O は呼ぶ側に置く。判定に I/O があるとテストできない。テストは
  `crates/agents-harness/tests/` か、同じファイルの単体テストに置く。
- 共通の関数をクレートの直下（TypeScript の側は `_lib/`）に置くのは、2 つ以上の意味空間が使うときだけ。片方の下に置いて他方から読まない。
  2 つ以上が使うかは、実際の呼び出し元で決める。
- 直接実行するファイル（bootstrap・git のフック・skill に同梱したツール）は shebang と実行権限の両方を持ち、それ以外（コードと同梱のデータ）は
  どちらも持たない。食い違いは点検の T14 が確認する（このリポジトリの package とテストが対象）。
- 意味空間を持たないモジュール（CLI のサブコマンドの対応表や起動の処理など）は、クレートの直下に置く。
- 対象の名前の例は、Rust の側が `agents/`（エージェントの設定）・`doc/`（文書）・`skill/`・`lint/`（追跡ファイルそのもの）、
  TypeScript の側が `code/`（ソースコード）・`deps/`（依存）。フックの本体は `hooks/` に置く。
- Python の標準ライブラリのふるまいを仕様としてまねる実装は、次の 1 か所ずつに置く。別の場所にコピーすると、片方だけが仕様と合わなくなる。
  - JSON の読み書き: `pyjson`。
  - `str()`・`repr()` の文字列の形: `pytext`。
  - シェルの引用: `pyshlex`。
  - `dirname`・`normpath`・`join`・`suffix`・`parts`・`parents`: `pypath`。

言語に関する判定と表の定義は次の場所にある。配布する文書と、配布する設定には書き写さない。

- 言語の有無と runner の判定: `crates/agents-harness/src/languages/node.rs` の `enabled` と `runner`。点検とフックは同じ関数を呼ぶ。
  `enabled("node", root)` は可否と理由を返し、点検は理由を evidence に出す。
- 拡張子ごとの linter の表（拡張子とディレクトリ → ツールとコマンド）: `crates/agents-harness/src/languages/linters.rs` の `LINTERS`。
- カバレッジの測り方の表: `crates/agents-harness/src/languages/coverage.rs` の `COVERAGES`。
- コードの大きさの数え方: Rust は `crates/agents-harness/src/size/rust/count.rs`、TypeScript は `src/agents_harness/code/sizeMeasure.ts`。

`config` は設定ファイルをプロセスごとに 1 回だけ読む。複数のスレッドから同時に呼んでも、どのスレッドも読み終えた設定を受け取る
（`crates/agents-harness/src/config/load.rs`）。

- 設定の値は、読み手（`crates/agents-harness/src/config/coerce.rs`）で既定値の型へ戻す（配列は並び（`List`）か集合（`Set`）、表は表（`Table`）、
  数は整数か小数）。TOML の配列には並びと集合の区別が無いので、戻すのは 1 か所にする。
- ふるまいのオン / オフは、判定の文面と規則のコードを変えず、分岐だけを呼び出し側に置く。規則そのものの差分が無いままになる。
- 表の配列の行のキーも点検の T02 が確認する。T02 のスキャンは配列の中を読まないので、行のキーは `config` の `ROW_KEYS` に別に持つ。これが行のキーの
  定義で、`watch` の読み手も同じ一覧で行を読むので、点検と読み手が食い違わない。綴りの誤りは `watch.servers[2].restart_pathes` の形
  （番号は 1 から）で報告する。
- 表示の言語のうち、bootstrap の sh の知らせは `[language] repository` を、init が書く形の 1 行（`[language]` の節の `repository = "ja"` か
  `"en"`）だけを sed で読み、読めない形なら既定の en にする。読まないと、ja の clone で起動できないときの知らせと guard の deny の文面だけが
  英語になる。TypeScript のチェッカーは `repository` を読まない。実行ファイルのサブコマンドから起動するときは、決めた言語を
  `AGENTS_HARNESS_LANG` で渡すので、直接起動したときだけ環境と既定値で決まる。
- `harness message` と `harness tasks` のサブコマンドは、出力の前に表示の言語を英語に固定する（環境と設定の表示の言語は変えない）。

- 記法のチェックの規則の名前の定義は `crates/agents-harness/src/doc/check_markup.rs` の `RULES`、判定の本体は同じ名前のディレクトリ
  `crates/agents-harness/src/doc/check_markup/`。
- 文書のチェックの 4 つ（`docs`・`markup`・`terms`・`claims`）は、設定の読み方と対象の文書の集合を `crates/agents-harness/src/doc/common.rs` で共有し、
  判定は共有しない。判定を共有すると、1 つの直しで 4 つの結果が変わる。

# module の依存の向き

- 点検（doctor）は、ほかの意味空間の結果を読む側になる。読まれる側を共通の関数へ移さず、点検の側を例外として扱う（→
  [docs/decisions/architecture.md / module の間の依存は、数え方を決めて測り直し、後続の候補に分ける](./decisions/architecture.md#module-の間の依存は数え方を決めて測り直し後続の候補に分ける)）。
  doctor が読むモジュールは、doctor の `use crate::` の行で分かる。
- フックの共通の関数（`crates/agents-harness/src/hooks/util.rs`）を使うのはフックと点検だけなので、上の例外により `hooks` に置く。
- `msg!` が原因のモジュールの循環のうち、次の 2 つは残す。ほかの循環の解き方は
  [docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)にある。
  - `config` と `i18n`。`config` は `msg!` で文を作り、`i18n` は設定の言語を読む。
  - `delivery` と `i18n`。

# TypeScript のチェッカー

同梱する TypeScript のチェッカーは exports・cycles・mocks・deps・size の 5 つで、bun で実行する。

- 実行するときに、同梱の `.ts`（`code/`・`deps/` と、そこから import する `_lib/`）を、実行ファイルのバージョンごとのキャッシュの
  ディレクトリに書き出す。ディレクトリは `$XDG_CACHE_HOME/agents-harness/<バージョン>/`。`XDG_CACHE_HOME` が無ければ
  `~/.cache/agents-harness/<バージョン>/`（→
  [docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。
- 内容が違うファイルだけを書き直す。開発用のビルドは、バージョンが同じでも内容が変わる。
- 一時ファイルに書いてから rename するので、同時に実行してもファイルは壊れない。
- bun は、mise で宣言したバージョンを先に探し、無ければ PATH で探す。
- clone のルートの `node_modules` を `NODE_PATH` の先頭に追加して渡す。
- bun は `--no-install` を付けて起動する。
- typescript を import するチェッカー（exports・cycles・mocks・size）は、bun を起動する前に typescript のバージョンを確認する（→
  [docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。
- エントリーポイントの `.ts` から相対パスの import をたどった先がすべて同梱されていることは、クレートの単体テスト
  （`crates/agents-harness/src/node_checks.rs`）が確認する。

exports・cycles・mocks・deps は、それぞれ同じ名前のサブコマンドで、bun を `exec` する。

- bun が無ければ、インストールの方法を出して終了コード 127 で終わる。
- `--help` は bun が無くても動き、1 行の説明と、`crates/agents-harness/src/node_checks/help.rs` にあるチェッカーの説明を出す。
- 点検の C16〜C19 は、チェックを実際に実行し、終了コードで判定する（→
  [docs/decisions/doctor.md / doctor は Node の検査を実際に回して終了コードで判定する](./decisions/doctor.md#doctor-は-node-の検査を実際に回して終了コードで判定する)）。

size は Rust のサブコマンドで、TypeScript のファイルがあるときに `src/agents_harness/code/check-size.ts` を子プロセスとして実行する。bun か typescript が
無ければ、測っていないことを 1 行出し、エラーにしない。

同梱の TypeScript のチェッカーは、どれも設定ファイルを読まない。固有の値（スキャンする範囲・フレームワークのディレクトリ）は
コマンドライン引数で受ける（引数は `harness exports --help` などで表示する）。設定の読み手を言語ごとに増やすと、設定の定義が 2 つに
なる。文書のチェックのサブコマンドは設定の `[docs]` を読む。

# サブコマンドの規則

## サブコマンドの一覧と説明の定義

- サブコマンドの一覧の定義は、`crates/agents-harness/src/cli.rs` の `COMMANDS` にある。`harness --help` で表示される。
- 各サブコマンドの使い方・引数・何をするかの定義は、`<サブコマンド> -h` の出力にある。
- 実行するコマンドは `harness` の 1 つにする。ツールごとにコマンドを置くと、コマンドの一覧そのものが参照される場所になり、ディレクトリを移すときの
  書き換えがコマンドの数だけ必要になる。
- `crates/agents-harness/src/cli.rs` の `ported()` は、サブコマンドの名前から実装を取得する関数。各行の上のコメントに、`-h` の出力の英語版の
  コピーを置く。一致は `help-comments` が確認する。開発用のサブコマンドは `-h` を訳さないので、コピーを置かない（→
  [docs/decisions/docs-checks.md / 下位コマンドの説明の正本は -h であり、コードのディスパッチャーのコメントに写す](./decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す)）。
- 一覧で読むための [docs/commands.md / コマンドリファレンス](./commands.md#コマンドリファレンス)は、`commands-doc` が `-h` の出力から生成する。
  食い違いは `commands-doc` がエラーにする（→
  [docs/decisions/docs-checks.md / 人が一覧で読むコマンドリファレンスは -h から生成し、食い違いは commands-doc が止める](./decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める)）。

## サブコマンドを追加する

1. `crates/agents-harness/src/cli.rs` の `COMMANDS` に行を追加し、`ported()` に実装を登録する。
2. `-h` の説明を書き、出力の文の英訳を `src/agents_harness/locales/en/help.toml` と `src/agents_harness/locales/en/messages.toml` に追加する。開発用の
   サブコマンドの `-h` の説明は訳さない。訳を追加するとテストが失敗する。
3. フラグを読むサブコマンドは、[使い方の誤りと終了コード](#使い方の誤りと終了コード)のとおりにする。
4. `crates/agents-harness/tests/unknown_flag_all.rs` の 2 つの表に行を追加する。行の無いサブコマンドがあると、このテストが失敗する。
5. 次のコマンドで、コメントのコピーとコマンドリファレンスを書き直し、対応表を更新する。開発用のサブコマンドにはコメントのコピーが無い。

```bash
src/agents_harness/bin/bootstrap help-comments --write
src/agents_harness/bin/bootstrap commands-doc --write
src/agents_harness/bin/bootstrap translations
```

6. [docs/development.md / commit 前のチェック](./development.md#commit-前のチェック)を実行する。

## 使い方の誤りと終了コード

- 知らないフラグ、引数の不足、余分な引数、読めない形の値は、使い方の誤りになる。何も実行せず、何も書かずに、終了コード 2 で終わる。
- `start` は引数を `tmuxp load` に渡し、`hook <名前>` は後ろの引数を見ない。
- パスを引数に取るサブコマンドは、指定されたパスを読み取れないとき、終了コード 1 で終わる。
- 終了コード 1 は、指摘、失敗、書き込みの失敗と、`sync --check`・`init --dry`・`template apply --check` の「書くものがある」に使う。
- 引数が指す対象がハーネスの外に無いか使えないときは、対象の誤りとして終了コード 1 を返す。例: `init` の `--target` の clone が無い。
- 読み取りか実行だけを行うサブコマンドが受け付けるフラグと引数の数は、`crates/agents-harness/src/args/accepted.rs` の表に書く。同じファイルの単体テストが、
  表と `-h` に載るフラグを比較する。サブコマンドを表に追加するときは、テストの `NAMES` にも追加する。
- 同梱の TypeScript のチェッカー 4 つ（exports・cycles・mocks・deps）のフラグは `node_checks::flags` にあり、単体テストが
  `src/agents_harness/_lib/options.ts` と比較する。
- すべてのサブコマンドが知らないフラグで終了コード 2 を返すこと、余分な引数と存在しないパスを通さないことは、`crates/agents-harness/tests/unknown_flag_all.rs` の
  2 つの表が確認する。
- 決定の記録:
  [docs/decisions/architecture.md / 余分な引数と、読み取れない指定ファイルは、通したことにしない](./decisions/architecture.md#余分な引数と読み取れない指定ファイルは通したことにしない)・
  [docs/decisions/architecture.md / 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める](./decisions/architecture.md#読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード-2-で止める)・
  [docs/decisions/architecture.md / 受け付けるフラグの一覧は 1 つの表に置き、-h が載せるフラグと照らす](./decisions/architecture.md#受け付けるフラグの一覧は-1-つの表に置き-h-が載せるフラグと照らす)・
  [docs/decisions/architecture.md / 使い方の誤りの終了コードは 2 にそろえる](./decisions/architecture.md#使い方の誤りの終了コードは-2-にそろえる)・
  [docs/decisions/architecture.md / 全部の下位コマンドの使い方の誤りは 1 つの判定表で 2 を見る](./decisions/architecture.md#全部の下位コマンドの使い方の誤りは-1-つの判定表で-2-を見る)。

## 開発用のサブコマンド

- 開発用のサブコマンドは、ハーネスのリポジトリの clone でだけ実行できる。ほかの場所では、このリポジトリでだけ実行できることを出して終わる。
- 一覧は、ユーザ向けのサブコマンドと同じ 1 つにする。実行するコマンドは `harness` の 1 つにする。
- ハーネスのリポジトリかどうかは、`crates/agents-harness/Cargo.toml` の `[package] name` で判定する（
  `crates/agents-harness/src/config/repo_root.rs` の `declares_harness`）。点検もこの判定で、ハーネスのリポジトリと派生リポジトリを区別する。
  package のディレクトリからは判定しない（→
  [docs/decisions/devtools.md / 開発用の下位コマンドは、ハーネスのリポジトリでだけ回す](./decisions/devtools.md#開発用の下位コマンドはハーネスのリポジトリでだけ回す)）。

## doctor の項目の規則

- チェックするのは doctor で、ユーザに確認する作業や実行する作業を渡さない。`implemented` の項目の `remediation` は空で、注を持ってよい項目は
  T03 の `NOTE_ITEMS` に書く。それ以外の `implemented` の項目が持てば、T03 が fail にする。実行しないと得られない状態は、init と sync が
  適用するフックの設定が記録を残して doctor が読む（C01 の InstructionsLoaded の記録）か、doctor が仮のリポジトリで実行して観測する（C30・C32）。
- どの観点でも次の行動を出す（`fail` は直し方、`missing` は次にすること、確認しない観点は理由）。doctor の T03 が全項目を確認し、
  欠けていれば fail にする。
- 親と重要度の定義は `crates/agents-harness/src/agents/doctor/tree.rs` の `TREE`、段階の意味はその説明、親子を決めた理由は
  `docs/decisions/doctor.md` にある。T03 と T12 はほかの全項目の結果を読むので、ツリーでそれらより後ろの行は、全項目が終わるまで出力できない
  （`--json` の並びは変えない）。

## guard の判定のコード

- フックの本体は `crates/agents-harness/src/hooks/` にある。Stop の `message-wait` と `message-stop` の本体だけは
  `crates/agents-harness/src/message/cli/hook.rs` にある。各ファイルの役割は、ファイルの冒頭のコメントにある。
- guard のエントリーポイントは `crates/agents-harness/src/hooks/guard/mod.rs` の `evaluate` の 1 本で、判定は同じディレクトリの下の、意味空間ごとの
  モジュールに置く。複数の判定が共有する形もモジュールに分ける（例: メモリの保存先とバージョンの固定が共有する、1 つのパスを守る判定は
  `protected`）。
- どの規則がどのステップか（`AGENT_GUARD_OK=1` で外れるか、`ask` か `deny` か）は、`evaluate` と `evaluate_command` の呼び出し位置で定義する。
  文章に書き写さない。`AGENT_GUARD_OK=1` の定数は `crates/agents-harness/src/hooks/guard/mod.rs` の `OVERRIDE_TOKEN`。
- 拒否したコマンドが 2 つ以上の部分を持つときの「どの部分も実行されていない」は、`crates/agents-harness/src/hooks/guard/parts.rs` の 1 か所で足す。規則ごとの文面には
  書かない。
- 実行するコマンドの読みは、`crates/agents-harness/src/hooks/guard/common.rs` の `peel` の 1 か所にする。tmux のサーバとセッションを終了させる形の判定は、
  `crates/agents-harness/src/hooks/guard/tmux_server.rs` の冒頭の説明が定義する。
- 判定のコードは、スクリプト名、パス、リポジトリ名を持たない。固有の値は `crates/agents-harness/src/hooks/guard/common.rs` の `Guard::cfg` 経由でだけ読む。
- ハーネス自身が決める定数（バージョンの固定のディレクトリ `pin::CONF_D` のように、派生リポジトリによって変わらない値）は、判定が参照してよい。
  リテラルを判定の中にもう 1 つ書かず、定数の定義を 1 か所にする。
- 設定のキーの一覧と、書かなかったときの値は、`crates/agents-harness/src/config/defaults.rs` が定義する（拒否する側は `guard`、拒否しない側は
  `advisory`）。文書には書き写さない。
- guard 以外のフックは `continue: false` を返さない。`crates/agents-harness/src/hooks/util.rs` の `emit` は、返せない形にしてある。
- guard が拒否しないコマンドの形は、テーブルテストが「拒否しない」と決めた行（`crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC`）で
  持つ。guard がその形の中を読むようになると、行が失敗するので気付ける。

## 標準出力が先に閉じたとき

`head` に渡したときのように標準出力が先に閉じたら、何も出さずに終了する。そのために、起動時に SIGPIPE を既定の扱いに戻している。戻さないと、
Rust の `println!` が「Broken pipe」で panic する。

# 入出力の規則

- CLI のインターフェースは、サブコマンドの名前、フラグ、標準出力と標準エラー出力の文、終了コード。
- フックの入出力は、標準入力の JSON、標準出力の JSON、終了コード。
- テストは、実行ファイルを外から実行して確認する形（ブラックボックス）で書く。
- フックの標準入力の JSON と、doctor の C04・C11 が読むフックの設定は、`pyjson` の `serde_value::loads_value` で読む。`serde_json` で読めれば
  その値を使い、読めなければ `pyjson` の読み手で読み直して `serde_json` の値に変換する（→
  [docs/decisions/guard.md / hook の入力は serde_json で読めなければ pyjson の読み手で読み直す](./decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す)）。
- guard は、読めない入力を判定せずに通す。この仕様は変えない。
  - 空の標準入力、UTF-8 でないバイト列、BOM の付いた入力は通す。
  - JSON の object でない入力は、終了コード 1 で終わる。

# ファイルとディレクトリは意味空間で分ける（階層的抽象化）

クレートのモジュールは意味空間で分ける（[crate の module の配置](#crate-の-module-の配置)）。ファイルとディレクトリも同じ考え方で分ける。
各層は、1 つ上の層に対して、下の複雑さを隠した単純な要素の集まりにする。モジュールの分け方の決まりはそのままで、この節は、モジュールの下の
ファイルをいつ、どう分けるかを決める。決定と却下した案は
[docs/decisions/architecture.md / ファイルは 1 つの意味空間だけを持ち、意味空間が 2 つ以上で読み通せない大きさのときだけ親と子に分ける](./decisions/architecture.md#ファイルは-1-つの意味空間だけを持ち意味空間が-2-つ以上で読み通せない大きさのときだけ親と子に分ける)にある。

規則は、原則・合図・形・上限の 4 つ。

## ファイルを分ける原則と合図

1. 原則 — 1 つのファイルには、1 つの意味空間だけを置く。
   - 意味空間は、同じ理由で、同じときに変わるもののまとまり。
   - 扱う対象、処理のステップ、変更の動機がそろっているかで判断する。
2. 合図 — 次の 2 つがそろったときだけ分ける。
   - 意味空間が 2 つ以上ある。
   - 1 度に読み通せない大きさである。

片方だけのときは分けない。

- 意味空間が 1 つのファイルは、長くても分けない。
- 意味空間が 2 つあっても、小さいファイルは分けない。
- 分ける境界は、何が一緒に変わるかで決める。誰が呼ぶかや、処理の順では決めない。

大きさの目安:

- 値の定義は、サブコマンド `size` の既定値（`crates/agents-harness/src/config/defaults.rs` の `[size]`）にある。
- Rust の行の数え方の定義は、`crates/agents-harness/src/size/rust/count.rs` にある。
- `check --harness` の rust の lane の size のステップが測る。目安を超えるファイルはエラーになる。
- 目安を超えても通るのは、意味空間が 1 つなので分けないファイルだけ。`.config/agent-harness.toml` の `[size.exempt]` に、理由を付けて書く。
- 大きさや、分ける手間は、除外の理由にならない。

## ファイルを分ける形と上限

3. 形 — 分けた先は、元の名前の `<名前>` と `<名前>/<意味空間>` にする。
   - 親は、1 つ上の層に向けたインターフェース。まとまりの説明と共通の関数だけを持ち、中身は持たない。
   - 親に移してよい共通の関数は、次のどちらかに当たるものだけ。
     - 2 つ以上の子が使う。
     - まとまり全体に関わる不変条件を守る。
   - 子が大きくなったら、子の中にも 1〜3 の規則を同じように適用する。
4. 上限 — 1 関数ごと、または 1 型ごとに 1 ファイルにするほど細かくは分けない。小さいファイルを増やしても、インターフェースが増えるだけで、隠せる量は
   増えない。合図の 2 つがそろっていないファイルは分けない。

Rust では、形を次のようにする。

- 親は `<名前>.rs` か `<名前>/mod.rs`、子は `<名前>/<意味空間>.rs`。
- 外へ公開するのは、上の層が使うものだけにする。`pub(super)` などで範囲を狭め、1 つの子の中だけで使うものは公開しない。
- 単体テストは、テストする関数がある子に置く。
- 再エクスポートだけのモジュールは作らない。親は子の名前を `pub use` で公開し直さず、呼ぶ側が子を直接指定する。
- すでにある再エクスポートは、そのファイルを分けるときに、呼ぶ側を子の直接の指定に直してから削除する。
- 子が親の共通の関数を `super::` で使うことと、親が子を呼ぶことは、どちらもしてよい。

## 統合テストの分け方

統合テスト（`crates/agents-harness/tests/`）の合図は、テスト対象の数だけにする。上の合図の「読み通せない大きさ」は使わない（→
[docs/decisions/architecture.md / 統合テストは、テスト対象が 2 つ以上のときだけ対象ごとのファイルに分ける](./decisions/architecture.md#統合テストはテスト対象が-2-つ以上のときだけ対象ごとのファイルに分ける)）。

- ファイルの中の関数が指すテスト対象の種類が 1 つなら、長くても分けない。
- 2 つ以上なら、大きさに関わらず、対象ごとのファイルに分ける。

テスト対象は、テスト関数が確認する `src/` の単位。次のように数える。

- 数える単位はテスト関数。1 つの関数は 1 つのファイルに置き、分割しない。
- サブコマンド（フックのサブコマンドを含む）のふるまいを確認する関数の対象は、そのサブコマンド 1 つ。サブコマンドの中の `src/` のファイル
  （チェックごとの子など）の単位では数えない。
- 点検（doctor）の項目を確認する関数の対象は、その項目を実装する `src/` の 1 ファイル。複数の項目が入ったファイル
  （`crates/agents-harness/src/agents/doctor/c/c09_c10.rs`）は、その項目のグループを 1 つの対象にする。
- 1 つの場面で 2 つ以上の対象をまとめて確認する関数は、その組み合わせを 1 つの対象にする。例: 共有の clone で C01〜C06 を実行する関数、ホストを 1 回
  起動して H01〜H04 を判定する関数。
  - 組み合わせごとのファイルか親のファイルに残し、対象ごとに分割しない。分割すると、場面と assert の値が変わる。
  - 1 つの項目だけを確認する関数があれば、その項目のファイルに移す。
- テストの補助（一時の clone を作る、偽のツールを置く、出力を読むなど）は、対象に数えない。

分けたときの形:

- 親は元のパスのままにする。
- 子は `tests/<名前>/<対象>.rs` に置き、親から `#[path = "<名前>"] mod cases { mod <対象>; … }` で読み込む。
  `crates/agents-harness/tests/doctor.rs` がこの形になっている。
- Cargo は親のファイルだけからテストの実行ファイルを作る。実行ファイルの数、リンクの時間、`cargo test --test <名前>` の指定は変わらない。
  テストの完全な名前の先頭にモジュールのパスが付くだけで、関数の名前、assert の値、場面は変えない。
- 子の名前は、対象の `src/` のファイルの名前に合わせる。
- 組み合わせを子に置くときは、組み合わせの対象がすべて `src/` のファイルに当たれば、ファイルの名前を `_` でつなぐ。例:
  `crates/agents-harness/tests/doctor/c01_c06.rs`。
- 当たらないものがあれば、その組み合わせが確認する場面を表す名前にする。例: `crates/agents-harness/tests/translations/delivered_language.rs`。
- 親が持つのは、まとまりの説明（`//!`）と、2 つ以上の子が使う共通の関数だけ。
- 共通の関数が多いときは、`support` という子にまとめてよい。例: `crates/agents-harness/tests/doctor/support.rs`。
- 1 つの子だけが使う関数は、その子に置く。
- 子は親の関数を `crate::` か `super::support` で参照する。親は子の関数を再エクスポートしない。

## テストの共通の関数

- 補助の関数だけのファイル（`tests/common/`・`tests/doc_tree/`・`tests/guard_table/`・`tests/title_table/` など。実行ファイルにならず、テスト関数が
  無いもの）にはテスト対象が無いので、上の数え方を適用しない。別の理由で変わる 2 つ以上のまとまりがあるときに分ける。
- 2 つ以上のテストの実行ファイルが使う関数は、`tests/common/` に 1 つだけ置く。
- 大きく、一部の実行ファイルだけが使う関数は、補助の関数だけのディレクトリ（`tests/<名前>/mod.rs`）に置き、使う実行ファイルだけが
  `mod <名前>;` で読み込む。
- 別の実行ファイルのテストのディレクトリを `#[path]` で読み込まない。
- 同じ関数のコピーを、ファイルごとに持たない。
- 決定は
  [docs/decisions/architecture.md / 統合テストの共通の道具は tests/common/ か道具だけのディレクトリに 1 つだけ置き、別の実行ファイルのディレクトリを読まない](./decisions/architecture.md#統合テストの共通の道具は-testscommon-か道具だけのディレクトリに-1-つだけ置き別の実行ファイルのディレクトリを読まない)。
