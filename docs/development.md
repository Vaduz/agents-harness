# ハーネスの開発

ハーネス（このリポジトリ agents-harness）そのものを開発するときの手順と決まり。src/agents_harness/ の外の docs/ に在るので、
ハーネスを入れたリポジトリへは届かない。使う側の手順は [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)と
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にある。

# このリポジトリの配置

- `src/agents_harness/` — 派生リポジトリへ届けるファイルの元（bootstrap `src/agents_harness/bin/bootstrap`・ハーネスの文書・
  skill・役割文・git の hook・届けるファイルの一覧）と、実行ファイルが同梱するデータ、TypeScript の検査器（`code/`・`deps/`）を持つ。
  実行ファイルのコードは `crates/agents-harness/` に在る。
- `tests/` — TypeScript の単体テストと、その実行に使う設定。実行ファイルには入らない。判定表は `crates/agents-harness/tests/` に在る。
- `docs/` — このリポジトリ自身の文書。ユーザ向けの文書と、開発の手順（この文書）、package 化の設計（`docs/package.md`）、
  決定の記録（`docs/decisions/`）、ADR（`docs/adr/`）、まとまった作業の報告（`docs/reports/`）を置く。派生リポジトリへは届けない。
  報告は、作業の日付をファイル名の先頭に付け、その時点の実測を残すもので、後から書き換えない
  （例: [リファクタリングとテストの高速化の報告（2026-12-27）](./reports/2026-12-27-refactoring-and-test-speed.md#リファクタリングとテストの高速化の報告2026-12-27)）。
- `.config/` — このリポジトリ自身の設定。自己検査で使う文書の検査の値（`[docs]`）もここにある。

置き場ごとの中身と理由は
[同梱物の置き場 / 置き場ごとの中身](../src/agents_harness/docs/layout.md#置き場ごとの中身)にある。

このリポジトリでも、派生リポジトリと同じ hook と guard が動く。配線は `.claude/settings.json` と `.agents/hooks.json` に
あり、どちらもこのリポジトリの bootstrap を起動し、bootstrap が cargo の build した harness（`target/debug/harness`）を起動する。

ハーネスの道具は、このリポジトリでは bootstrap をパスで呼んで実行する。bootstrap の開発用の分岐が、cargo の build した harness を起動する。このリポジトリには mise の
バージョンの固定を置かないので、名前だけの `harness` は、このリポジトリの中でもユーザの端末に入れた
バージョンを起動する。

```bash
src/agents_harness/bin/bootstrap <下位コマンド>
```

下位コマンドの一覧は `--help` が出し、道具ごとの説明は `<下位コマンド> --help` が出す。

# 開発用の環境と自己検査

clone したら、harness を build してから git の hook を向ける（最初の `mise install` は toolchain を取るためにネットワークが要る）。
開発用の環境は mise の rust（.config/mise/conf.d/rust-dev.toml）だけである。

```bash
mise install
mise exec -- cargo build
src/agents_harness/bin/bootstrap git-hooks
```

工程の一覧は Rust の表（`crates/agents-harness/src/checks/harness.rs`）が持つ。1 行目と 2 行目は harness
（`target/debug/harness`）を作る。bootstrap
（`src/agents_harness/bin/bootstrap`）は、このリポジトリではこの harness を起動する。CLI の呼び出しとセッションの頭
（`hook session-start-tools`）では、Rust のソースや同梱するデータが実行ファイルより新しければ先に build し直すので、
ソースを直した後に手で build しなくてもよい。ほかの hook は build せず、そのときの実行ファイルを起動する（ソースを
直した直後の hook は古い実行ファイルで動く）。実行ファイルが無いと guard が止まるので、
`src/agents_harness/bin/bootstrap install` を実行する（guard はこのコマンドと `mise exec -- cargo build` を通す）。bootstrap が
build してから install を起動し、install は 3 行目と同じ条件で git の hook を向ける（セッションの頭で build が無く
向かなかった clone でも、そのセッションの commit が自己検査を通る。→ [docs/decisions/checks.md / ハーネスのリポジトリでは bootstrap install が build してから hooksPath を向ける](./decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける)）。手で `mise exec -- cargo build` を打ったときは向かない
ので、3 行目を打つ（doctor の C12 も同じ手順を出す）。3 行目は、追跡している hook（`src/agents_harness/githooks/`）を
core.hooksPath に向ける。この hook は、このリポジトリではハーネスの自己検査（`check --harness`）を起動する。

```bash
src/agents_harness/bin/bootstrap check --harness
```

Rust の判定表（`rust`）・文書の検査（`docs`）・`doctor`・`lint` の lane をまとめて実行する。
commit 前に hook が実行するのはこれ。lane ごとに何を実行するかは `check --harness --plan` で確認できる（計画はこの
出力が正本）。ハーネス自身の検査はコードの側（`crates/agents-harness/src/checks/harness.rs` の表）で定義していて、
設定ファイルには置いていない。文書の検査・`doctor`・`lint` の工程は、`check` を起動した実行ファイル自身の下位コマンドを
起動する。

root で動くマシン（クラウドのコンテナなど）では、書けないファイルとディレクトリを作るテストが落ちる。root はファイルの権限に
関わらず書けるからである。そのマシンでは、権限を無視する capability を外したシェルの中で実行する。`git commit` も、hook が同じ検査を
起動するので、同じ形で打つ。

```bash
capsh --drop=cap_dac_override,cap_dac_read_search -- -c 'src/agents_harness/bin/bootstrap check --harness'
```

`harness-only`（このリポジトリから作った実行ファイルを入れて init しただけのディレクトリで、check と doctor が通るかを
見る）と `doctor-cases`（点検の判定表）は、判定表（`crates/agents-harness/tests/harness_only.rs` と `crates/agents-harness/tests/doctor/`）が
`check --harness` の計画に入っていて、commit 前に実行する。

`check-derived` は、空の git の clone にこのリポジトリから作った実行ファイルで init して、同梱したテンプレートの seed を
当てた clone を、派生リポジトリの 1 回目として組み、check と doctor と、seed の docs/harness/overview.md の手順どおりの Node の 1 回目を
実行する（前はテンプレートの checkout から組んでいた。→ [docs/decisions/template.md / check-derived は同梱した seed を空の clone に当てて組む](./decisions/template.md#check-derived-は同梱した-seed-を空の-clone-に当てて組む)）。bun とネットワークが要るので commit 前には実行せず、
手元で ja の clone（引数なし）と en の clone（`--language en`。→ [docs/decisions/devtools.md / check-derived は言語ごとに空の clone を組んで確認する](./decisions/devtools.md#check-derived-は言語ごとに空の-clone-を組んで確認する)）で 1 回ずつ実行する。
実行する人と時期は、この節の下の、テストを実行する CI を置かない理由の段落に書く。詳しくは道具の README の「派生リポジトリで通るかを見る」。

TypeScript の検査器の判定表（`tests/` の下の `*.test.ts`）は、lint の lane の `ts-unit` の工程が実行する。依存は
`cd tests && bun install` で入れる（ネットワークが要る。入れ方と、ルートの `node_modules` を symlink にする理由は
[src/agents_harness/README.md / 単体テストの回し方](../src/agents_harness/README.md#単体テストの回し方)）。入れていない clone では、この工程は
回さずに 1 行出して通る（→ [docs/decisions/languages.md / TypeScript の判定表は tests/ に置き ts-unit の工程で回す](./decisions/languages.md#typescript-の判定表は-tests-に置き-ts-unit-の工程で回す)）。

doctor はこのリポジトリでも、ハーネスのリポジトリの形として点検する。`check --harness` の doctor の工程は、fail が
0 であることを commit 前に見る。どの機能をどの検査が守っているかの一覧は、`src/agents_harness/harness-features.toml`
と doctor の出力が正本。

harness の crate（[docs/package.md / Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）は `crates/agents-harness/` にあり、
ルートの `Cargo.toml` が workspace。toolchain（rust と 3 つの target・zig・cargo-zigbuild）は、このリポジトリだけの
mise の宣言 `.config/mise/conf.d/rust-dev.toml` が持ち、`mise install` で入る（rust は rustup ごと mise の既定の置き場
`~/.cargo` と `~/.rustup` に入る。シェルの設定ファイルは書かない）。build と判定表は cargo で実行する。

rust の宣言は、`check --harness` の rust-fmt と rust-clippy の工程が呼ぶ rustfmt と clippy を component として持つ
（`profile = "minimal"` に `components = "rustfmt,clippy,llvm-tools"` を足す形。llvm-tools は `harness coverage` が呼ぶ cargo-llvm-cov が使う。→ [docs/decisions/devtools.md / Rust の道具の component は mise の宣言に持たせ、CI の step に足さない](./decisions/devtools.md#rust-の道具の-component-は-mise-の宣言に持たせci-の-step-に足さない)）。書かないと、mise は rustup に設定された既定の
profile で toolchain を入れ、それが minimal のマシン（GitHub の runner）では rustfmt・clippy・llvm-tools が入らず、rust-fmt と rust-clippy の工程が落ちる。宣言を足す前に
component の無い toolchain が入ったマシンでも、次の `mise install` か `mise exec` が足りない component を入れる（mise 2026.8.10
で測った。toolchain は入れ直さず、rustup が 2 つだけを取る。ネットワークが要る）。component が揃った toolchain では
何も取らない。

```bash
mise install
mise exec -- cargo build
mise exec -- cargo test
```

cargo は mise が固定したバージョンで回す（`mise exec -- cargo ...`。`check --harness` と bootstrap はそうしている）。mise を通さない cargo は、rustup の既定の toolchain などの別のバージョンで回り、
build.rs の出力の置き場の形が違う。cargo 1.99.1 の `target/` では、build.rs の出力を読む `data` の単体テスト 2 件が落ちる（置き場の形の違いと理由は、[docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)の追補「cargo 1.100.0 の置き方」。落ちた文面は原因と `mise exec -- cargo test` を言う）。
rustup の toolchain の設定ファイル（rust-toolchain の名前のファイル）を置いて mise の外の rustup にも同じバージョンを選ばせる案は採らない。バージョンの写しが `.config/mise/conf.d/rust-dev.toml` の宣言と 2 か所になり、食い違うからである。

`cargo build` の実行ファイルは `target/debug/harness`（CLI の名前は harness。→ [docs/decisions/architecture.md / CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）](./decisions/architecture.md#cli-の名前は-harness-にするpackage-名confd-の名前は-agents-harness-のまま)）。判定表は `crates/agents-harness/tests/` にあり、
build した実行ファイルを起動して出力・終了コード・clone の変化で見る。共通の部品（閉じた mise と派生の clone の組み方）は
`crates/agents-harness/tests/common/mod.rs` にある。判定表が build した実行ファイルを置くときは、common の
`built::link_built`（ハードリンク。`ClosedMise::install` が使う）で置き、置いたファイルは書き込みのために開かず、時刻と権限も変えない
（build した実行ファイルと 1 つのファイルになる。変わっていれば、`Scratch` を捨てる時点でそのテストが落ちる）。ほかの実行ファイルを置くときは、自分のプロセスで書かずに common の
`copy_exec` か `write_exec`（単体テストでは `process::test_exec`）で子プロセスに書かせる（並んで走る別のテストの子が書き込みの
fd を受け継ぎ、そのファイルの exec が ETXTBSY で落ちる。理由の全文は `copy_exec` のコメント。→ [docs/decisions/devtools.md / 判定表が置く実行ファイルは子プロセスに書かせる](./decisions/devtools.md#判定表が置く実行ファイルは子プロセスに書かせる)）。
`check --harness` の rust の lane は、workspace の全部のテストを 1 つの工程で回し、テストの実行ファイルを 8 個ずつ同時に起動する
（工程は、計測の道具が在るマシンでは `rust-coverage`、無いマシンでは `rust-test`。→ [docs/decisions/languages.md / check --harness のテストは実行ファイルを 8 個ずつ同時に回す](./decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す)）。
判定表を足しても、工程の一覧は直さない。lane のテストの後の整形と clippy の工程は `cargo fmt --check`
（Rust のソースの整形。ルートの `rustfmt.toml`）と `cargo clippy --all-targets -- -D warnings`（warning も落とす）。clippy の既定ではない lint は
`crates/agents-harness/Cargo.toml` の `[lints.clippy]` に在る（一覧はそこが正本。→ [docs/decisions/checks.md / clippy の pedantic の 11 種類の lint は Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-の-11-種類の-lint-は-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の pedantic のうち件数の少ない 16 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数の少ない-16-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の pedantic のうち件数が 6〜20 件の 5 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数が-620-件の-5-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の cognitive_complexity は閾値 25 でテストを含めて Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-cognitive_complexity-は閾値-25-でテストを含めて-cargotoml-の-lintsclippy-に置く)）。
整形の違いが在れば落ちるので、commit の前に `mise exec -- cargo fmt` を実行する。mise が無いマシンでは、rust の lane は
実行していないと出して通る。

同梱したデータ（届けるファイルの元。正本は `src/agents_harness/` の下）の一覧は、`--help` の表に出ない開発用の
下位コマンドで確認する。パスと sha256 を `sha256sum` と同じ形で並べる。同梱するのは git が追跡しているファイルだけで、
build.rs は置き場のファイルの時刻に加えて git の index も cargo に回し直しの条件として渡す（前の build より前から在る
ファイルを git add しただけで同梱し直すため。→ [docs/decisions/devtools.md / 同梱ファイルの変更は git の index も見て build を回し直す](./decisions/devtools.md#同梱ファイルの変更は-git-の-index-も見て-build-を回し直す)）。bootstrap が build し直すかはファイルの時刻だけで決めるので、
git add だけをした直後に bootstrap 越しに起動する実行ファイルは、そのファイルを同梱していないことがある。同梱の中身を
読む下位コマンドを確認するときは、先に `mise exec -- cargo build` を打つ。

```bash
target/debug/harness __bundled
```

cargo も bootstrap も、build し直すかをファイルの時刻だけで決める。cargo は、入力の時刻が build.rs を起動した時刻（cargo が
OUT_DIR の隣に置く build.rs の出力のファイルの時刻）より新しいときだけ build.rs を回し直す（cargo 1.98.1 の実測。2026-10-04）。
bootstrap は、入力が実行ファイルより新しいときだけ build し直す。このため、時計が戻されるマシンでは、build.rs を起動した直後に
書いたファイルの時刻が build より前になり、どちらも書き直しを見落として同梱が古いまま残る（→ [docs/decisions/devtools.md / 生成物を書き直したら時刻が build より前に戻らないよう進める](./decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める)）。開発に使っている WSL2 の
マシン（kernel 6.6.87.2・clocksource は tsc）では、systemd-timesyncd が 32 秒ごとに時計を合わせ直し、そのたびに約 2.1 秒戻す
ことを 2026-10-04 に測った（その日の 20 時 22 分までの journal に、時計の変更が 1871 件、時計の戻りが 37 件）。build の直後に
同梱する置き場へ書く開発用の下位コマンド（`template-ledger` の台帳と、`translations` の対応表）は、書いたファイルの時刻が
build.rs を起動した時刻と実行ファイルの時刻の遅いほう以下なら、その 1 秒後に進める。それ以外の書き込みの直後に、同梱の中身を
読む判定表が作業ツリーと合わない中身で落ちたときは、書いたファイルを `touch` してから build し直す。

Release の資産（Linux と macOS の arch 別の実行ファイル）は、cargo-zigbuild で作る。build から tar.gz までは開発用の下位コマンド
`release-assets` が行い、Organizer が手元で回す（[バージョンと tag](#バージョンと-tag)）。
1 つの target だけを手で build するときは次の形。

```bash
mise exec -- cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.17
mise exec -- cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.17
```

Linux の資産は glibc への動的リンクで、`.2.17` が、zig が link する glibc のバージョン（glibc 2.17 以上の Linux で動く。release-assets は、できた実行ファイルが
それより新しいバージョンを要らないことも確認する）。cargo の出力は `target/<arch>-unknown-linux-gnu/release/harness` に出て、`.2.17` は付かない
（→ [docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。

cargo-zigbuild の build は、zig の linker が出す `warning: linker stderr: ignoring deprecated linker optimization setting '1'` を
cargo の警告として出す（zig 0.15.2・cargo-zigbuild 0.23.4・rust 1.98.1 で、2026-10-01 に測った）。警告が出ても build は
終了コード 0 で終わり、release-assets は止まらない。

このリポジトリには、テストを実行する CI の workflow を置かない。`.github/workflows/` に在るのは、Release の資産を展開して macOS で起動を確認する
smoke-macos.yml だけで、cargo のテストは実行しない。検査は commit 前の hook（`check --harness`）が手元で実行する。GitHub Actions の無料枠を使い切ったこと、
ユーザの判断（2026-10-24。「CI でテスト回したら一瞬でトークンなくなる」）、置かない理由と却下した案は
[docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)にある。
Issue を閉じる条件や tag の前の確認に、CI の結果を置かない。

CI で実行しなくなった `check-derived` は、次のとおり手元で実行する。ja と en の 2 回（`bootstrap check-derived` と
`bootstrap check-derived --language en`）で、どちらも終了コード 0 で終わることを見る。

- seed（`src/agents_harness/template/`）・init・sync・template の実装を変えた Worker は、完了報告の前に実行し、結果を報告に書く。
- Organizer は、バージョンの tag を打つ前に実行する。

`.github/dependabot.yml` は置かない。smoke-macos.yml は action を使わない（`uses` が無い）ので、更新する対象が無い。action を使う workflow を足すときは、
dependabot.yml も足す（→ [docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。

smoke-macos.yml の起動は、Release の公開（`release: published`）と、公開済みの Release の tag を渡す手動の起動（workflow_dispatch）。tag の push では起動しない。
手動の起動（`gh workflow run`）は、ユーザに確認してから行う。

# 実物の Claude と Codex を、ユーザの設定とは別の置き場で測る

restart・watch・sessions・message などの測定で、実物の Claude と Codex を起動するときは、ユーザの設定の置き場に触れない形で
起動する。tmux のサーバを分けるだけでは隔離にならない。サーバを分けても `~/.claude`・`~/.claude.json`・`~/.codex` は共有で、
測定用の Claude の `/model` が `~/.claude/settings.json` の `model` を書き換えた。guard と許可の規則は、tmux へ文字を送る
操作しか見えないので、この書き込みを判定できない。選んだ形の理由と、測った条件は
[docs/decisions/devtools.md / 実物のエージェントを測るときは HOME と CODEX_HOME と tmux のサーバを分ける](./decisions/devtools.md#実物のエージェントを測るときは-home-と-codex_home-と-tmux-のサーバを分ける)
にある。この手順は、ハーネスの開発の測定のためのもので、派生リポジトリには届けない。

隔離の中身は 4 つ。

- `HOME` を作業用のディレクトリに替える。`~/.claude` と `~/.claude.json` の両方がその下に作られる。`harness sessions` と
  `harness watch` も `HOME` の下を読むので、同じ環境で打てば隔離したセッションを読める。
  隔離したセッション（ユーザの token を渡す形でも）は、`HOME` が違うので、本物の `HOME` の読み手の `harness sessions` と dashboard には載らない。
  同じ隔離した環境で打つ読み手には載る（→ [docs/decisions/events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./decisions/events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。
- `CODEX_HOME` を作業用のディレクトリに替える。
- `CLAUDE_CONFIG_DIR` は渡さない（下の `iso` は `env -i` で外す）。渡すと、Claude の `sessions/`・`projects/`・`settings.json`・`.credentials.json` と、`~/.claude.json` に当たる設定のファイルは、`HOME` でなくそのディレクトリの下にできる
  （Claude Code 2.1.337 で測った、2026-12-05）。`harness sessions` などの読み手も、その変数に従う。
- `TMPDIR` を作業用のディレクトリ（`$ISO/tmp`）に替える。`harness message` の送り箱は `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/` にあり、
  `TMPDIR` が無いと、隔離した Codex が sandbox の中から打った件が、実運用のセッションと同じ `/tmp/agents-harness-<uid>/outbox/` の下に
  できる。置き場の消し方を間違えると、まだ届けていない実運用の件を消すおそれがある。絶対パスで渡す（相対パスは無いものと読まれ、`/tmp` に戻る）。
  tmux の socket は、107 バイトの上限があるので、`TMPDIR` とは別の短いディレクトリのままにする。
- tmux のサーバを分ける。`TMUX_TMPDIR` を短いディレクトリに向ければ、既定の名前のサーバがそこにできる。`harness sessions` も同じ
  `TMUX_TMPDIR` で、そのサーバのペインを読む。socket のパスが 107 バイトを超えると接続できない（`File name too long`）ので、
  scratchpad の下でなく短い `/tmp` の下に置く。

認証の形は 2 つある。本物のモデルの応答が要らない測定（hook・メッセージの配信・再起動・画面の表示など）は、認証を渡さず、
手元の代わりの API に向ける。本物の応答が要る測定だけ、下の
[本物の応答が要る測定は token を渡す](#本物の応答が要る測定は-token-を渡す)の形にする。

どちらの形も、始めは次の準備を打つ。認証のファイルは読まない。

```bash
ISO=/path/to/scratchpad/isolated               # HOME と CODEX_HOME を置く。測定の後に消す（リポジトリの外に置く理由が在る例外。tmp-workspace の skill。CLAUDE.md の読み込みを測るときは下の注）
SOCK=$(mktemp -d /tmp/isolated-tmux.XXXXXX)    # tmux の socket。短いパスに置く
ISO_SOCK="$SOCK/tmux-$(id -u)/default"         # TMUX_TMPDIR=$SOCK のとき、サーバの socket はここにできる。終わらせるときに -S で明示する
mkdir -p "$ISO/home" "$ISO/codex" "$ISO/tmp" "$ISO/work" && chmod 700 "$ISO"
git -C "$ISO/work" init -q                     # Codex の信頼の確認は git の clone でだけ出る

# 測定の前の、ユーザの設定の hash と、実運用の送り箱の一覧。後で同じになることを見る
BEFORE=$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)
OUTBOX_BEFORE=$(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)
```

測る対象がこの clone の build のときは、下の `harness` の代わりに `target/debug/harness` を絶対パスで打つ。`PATH` の `harness` は、
clone の外では、固定したバージョンの実行ファイルになる。

## 認証を渡さない形は代わりの API に向ける

CLI・hook・guard・ハーネスは本物で、モデルの応答だけが代わりのものになる。この形は Claude の分だけで、Codex は測っていない。
次の代わりの API は、どの要求にも固定の 1 文を返す。ツールの呼び出し（PreToolUse の hook）を測るときは、応答に `tool_use` を
返すように書き足す。

```bash
cat > "$ISO/api.py" <<'EOF'
import json, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

def events(model):
    message = {"id": "msg_1", "type": "message", "role": "assistant", "model": model, "content": [],
               "stop_reason": None, "usage": {"input_tokens": 1, "output_tokens": 1}}
    yield {"type": "message_start", "message": message}
    yield {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}
    yield {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "stand-in reply"}}
    yield {"type": "content_block_stop", "index": 0}
    yield {"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 2}}
    yield {"type": "message_stop"}

class Handler(BaseHTTPRequestHandler):
    def reply(self, kind, text):
        data = text.encode()
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    def do_GET(self):
        self.reply("application/json", "{}")

    do_HEAD = do_GET

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        model = body.get("model", "stand-in")
        if "count_tokens" in self.path:
            self.reply("application/json", json.dumps({"input_tokens": 1}))
        elif body.get("stream"):
            text = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events(model))
            self.reply("text/event-stream", text)
        else:
            message = next(events(model))["message"]
            message.update(content=[{"type": "text", "text": "stand-in reply"}], stop_reason="end_turn")
            self.reply("application/json", json.dumps(message))

server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
with open(sys.argv[1], "w") as port:
    port.write(str(server.server_address[1]))
server.serve_forever()
EOF
python3 -I "$ISO/api.py" "$ISO/port" > "$ISO/api.log" 2>&1 &
API_PID=$!
sleep 1

# 初回の確認（テーマ・フォルダの信頼）は、隔離した HOME の ~/.claude.json に先に書いて出さない
jq -n --arg work "$ISO/work" '{hasCompletedOnboarding: true, theme: "dark", projects: {($work): {hasTrustDialogAccepted: true}}}' \
  > "$ISO/home/.claude.json"

# 隔離した環境で打つ。env -i が要る。TMUX・AGENT_ROLE・CLAUDE_*・CODEX_* が測定のセッションに入るのを防ぐ。
# ANTHROPIC_AUTH_TOKEN は代わりの API 向けの意味の無い値で、ユーザの token ではない
iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$ISO/port")" ANTHROPIC_AUTH_TOKEN=stand-in \
  CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 "$@"; }

# 後の Bash の呼び出しのために、ここまでの値と iso を書き出す
{ typeset -p ISO SOCK ISO_SOCK BEFORE OUTBOX_BEFORE API_PID; typeset -f iso; } > "$ISO/env.sh"
```

claude は、scratchpad の下の `CLAUDE.md` を読み込まない（Claude Code 2.1.358、`--debug-file` のログに `not loading … scratchpad` と出る。
2026-12-26）。`CLAUDE.md` を読むかどうかを測るときは、`mktemp -d /tmp/<名前>.XXXXXX` で作った場所を `ISO` にし、測定の後に消す。

シェルの変数と関数は、エージェントの Bash の呼び出しをまたがない。後の呼び出しは、始めに `. <ISO の絶対パス>/env.sh` を打つ
（ISO の変数もまだ無いので、パスをそのまま書く）。上のブロックは打ち直さない。打ち直すと、tmux の socket と代わりの API が別の
ものになり、測定の前の hash は測定の後の値で取り直される。

`ANTHROPIC_BASE_URL` は `127.0.0.1` だけに向ける。起動の表示は `API Usage Billing` になり、入力を 1 つ送ると
`stand-in reply` が返る。隔離した `HOME` の `~/.claude.json` に上の 3 つの欄を書いておくと、初回の確認は出ない（Claude Code 2.1.358、2026-12-24）。

## 本物の応答が要る測定は token を渡す

この形の認証の段（`~/.claude/.credentials.json` から access token を読んで渡す）は、Claude Code の auto mode の確認が止める
（Worker のセッションで 2 回。2026-12-24）。止められたら、コマンドを言い換えたり分けたりせず、許可の規則や設定も足さずに、
Organizer（居ないときはユーザ）に知らせる。

認証は、更新できない形で渡す。写しの token が更新されると、もとの token が使えなくなる可能性がある。

- Claude は access token だけを環境変数 `CLAUDE_CODE_OAUTH_TOKEN` で渡す。refresh token を渡さないので更新できず、隔離した
  `HOME` に認証のファイルは作られない。access token の有効期間は数時間で、切れると応答しなくなる。測る前に残りを見る。
- Codex は `auth.json` の写しを作り、`refresh_token` を無効な値に替える。`refresh_token` の欄が無い写しでは、Codex は 401（`Missing bearer`）
  になった。無効な値を入れた写しでは応答し、更新は起きなかった。更新を試みても無効な値なので失敗し、もとの token には届かない。
  symlink は使わない。更新がファイルを置き換える書き方なら、もとのファイルが古い token のまま残る。

```bash
# 認証。1 行目は access token の残りの分。測定の長さより短ければ、ユーザのセッションが更新した後にやり直す
jq '((.claudeAiOauth.expiresAt / 1000 - now) / 60) | floor' ~/.claude/.credentials.json
ISO_TOKEN=$(jq -r .claudeAiOauth.accessToken ~/.claude/.credentials.json)
( umask 077; jq '.tokens.refresh_token = "unused"' ~/.codex/auth.json > "$ISO/codex/auth.json" )
AUTH_BEFORE=$(sha256sum ~/.codex/auth.json)

# 隔離した環境で打つ。env -i が要る。TMUX・AGENT_ROLE・CLAUDE_*・CODEX_* が測定のセッションに入るのを防ぐ
iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" CLAUDE_CODE_OAUTH_TOKEN="$ISO_TOKEN" "$@"; }
```

## 起動して読み、片付ける

起動は、ペインの根をシェルにして、シェルへ起動の行を打つ。エージェントをペインのコマンドにすると、ペインの根がセッション自身に
なり、自分のペインで再起動できない（停止するとペインが閉じる）。モデルは、起動の引数で一番安いものを指す。

```bash
iso tmux new-session -d -s m -x 180 -y 50 -c "$ISO/work" sh
iso tmux send-keys -t m 'claude --model haiku' Enter
iso tmux capture-pane -p -t m                  # 画面を読む
```

token を渡す形では、Codex も起動する。

```bash
iso tmux new-window -t m -n codex -c "$ISO/work" sh
iso tmux send-keys -t m:codex 'codex -m gpt-6-luna' Enter
iso tmux capture-pane -p -t m:codex
```

token を渡す形では、隔離した Claude は最初に確認を出す。テーマ・注意書き（Enter）、フォルダの信頼（`Down` の後に `Enter` で「Yes, I trust this folder」）の順。
Codex は git の clone で信頼の確認を出す（Enter）。確認に答えるのも `iso tmux send-keys` で、答えた記録は隔離した `HOME` と
`CODEX_HOME` に残る。

セッションの見え方は、隔離した環境で打って読む。`watch --once` は cwd の clone を読むので、`$ISO/work` で打つ。

```bash
iso harness sessions
( cd "$ISO/work" && iso harness watch --once --json )
```

終わったら、ユーザの設定が変わっていないことを見てから、片付ける。Codex は `CODEX_HOME` ごとに常駐の daemon
（`codex app-server --managed-daemon`）を起動し、tmux のサーバを終えても残る。`CODEX_HOME` の下に自分の写しの実行ファイル
（約 500 MB）を置くので、ディレクトリを消す前に daemon を終える。

```bash
[ "$BEFORE" = "$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)" ] && echo 同じ
[ -z "${AUTH_BEFORE:-}" ] || { [ "$AUTH_BEFORE" = "$(sha256sum ~/.codex/auth.json)" ] && echo 認証も同じ; }
diff <(echo "$OUTBOX_BEFORE") <(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)   # 実運用の送り箱。増えた行に、隔離した会話の識別子が無い
ls "$ISO/tmp/agents-harness-$(id -u)/outbox"                                    # 隔離した Codex の件は、こちらにある（Codex を起動していなければ無い）
grep -c "$ISO" ~/.claude.json ~/.codex/config.toml ~/.claude/history.jsonl ~/.codex/history.jsonl   # 全部 0
grep -rl "$ISO" ~/.codex/sessions | head -1                                                        # 何も出ない
iso tmux -S "$ISO_SOCK" list-sessions                                              # 届く先を見る。隔離した環境のセッション（m）だけが出る
iso tmux -S "$ISO_SOCK" kill-server
[ -z "${API_PID:-}" ] || kill "$API_PID"                                        # 代わりの API を終える
```

tmux のサーバを終わらせる `kill-server` と `kill-session` は、`-S` か `-L` で socket を明示した形でだけ打つ。明示の無い形は、`TMUX_TMPDIR` を
前に付けても `iso` を通しても、pane の中では `$TMUX` が勝ってユーザの tmux のサーバに届き、動いている全部のセッションが終わる（2026-11-15 に起きた）。
guard が止める（→ [hook は止める側と止めない側に分ける / guard は事故になりやすい形を止める仕組みで、境界ではない](../src/agents_harness/docs/hooks.md#guard-は事故になりやすい形を止める仕組みで境界ではない)。
決定の記録は [guard — 決定の記録 / guard は tmux のサーバとセッションを終わらせる形を、届く先が文字から言えるときだけ通す](./decisions/guard.md#guard-は-tmux-のサーバとセッションを終わらせる形を届く先が文字から言えるときだけ通す)）。
隔離した環境を複数作ったときは、環境ごとに自分の socket のパス（上の ISO_SOCK）で 1 つずつ終わらせる。`/tmp/isolated-tmux.*` のような glob で一括に終わらせる形は書かない
（ほかのセッションの環境も含むため）。

daemon は、パスを `^` で始めた pattern の `pkill` で終える。guard は `pkill` を他のコマンドと同じ Bash の呼び出しに入れることを
止めるので、単独の呼び出しで打つ。daemon が終わったことを `pgrep -f` で確認してから、置き場を消す。

```bash
pkill -f "^$ISO/codex/packages/"
```

```bash
rm -rf "$ISO" "$SOCK"
```

`~/.claude.json` の hash は比べない。動いている他のセッションが書き続けるので、測定と関係なく変わる。測定のディレクトリの行が
増えていないことを、上の `grep` で見る。

隔離で変わるふるまいがある。測定の結果をユーザの環境の結果として読まない。

- ユーザの `settings.json` の値（モデル・hook・plugin・MCP・許可の規則）は効かない。測る clone の `.claude/settings.json` は、
  cwd で決まるので効く。
- 初回の確認（テーマ・信頼）と、Claude の auto mode の案内が出る。
- Claude の認証が環境変数の token なので、`harness watch` の Claude の quota は `cannot read credentials` になる。Codex の
  quota は、隔離した `auth.json` で読める。
- 隔離したセッションは ListAgents に出ない。`harness message` の宛先にも出なかった（隔離したセッションの `harness sessions` の行に役割が無い）。
- `harness sessions` をユーザの環境で打つと、隔離したセッションの行が出る（`ps` がマシン全体を見るため）。Claude の行は記録が
  無く、ペインと役割が `-`。Codex の行はモデルが出る。置き場の列が隔離のディレクトリを指す。

## ホストの画面の標本を採り直す

ハーネスは、Claude Code と Codex が仕様として約束していない画面の文面とキーの順を読んで動く機能を持つ（フォルダの信頼の確認の見出し・
入力欄の判定・`/model` と `/effort` の画面と動かすキー・通知の行を打った後の確認）。ホストが更新されて画面が変わると、その機能は
止まる側に倒れて何もしない。画面の変わりを人の調査より先に知るため、読む所の単体テストは、実物の画面の標本を読む。決めた理由と、
作らないと決めた点検は
[docs/decisions/devtools.md / ホストの画面を読む所は、実物の画面の標本を使う単体テストで守り、ホストを起動して画面を読む点検は作らない](./decisions/devtools.md#ホストの画面を読む所は実物の画面の標本を使う単体テストで守りホストを起動して画面を読む点検は作らない)にある。

- 置き場は `crates/agents-harness/tests/host_screens/<claude|codex>/<ホストのバージョン>/<名前>.txt`。ファイルの先頭に `host:`（`Claude Code 2.1.332`・
  `codex-cli 0.171.0`）・`date:`（採った日）・`taken:`（採ったコマンドと条件）・`abridged:`（切った所・直した所。切らなければ書かない）・`note:` の行を書き、
  `--- screen ---` の行の次から、画面そのままを置く。判定表のために手で作った画面は標本ではなく、使うテストの中に置く。
- 標本とそのバージョンの一覧は、`find crates/agents-harness/tests/host_screens -name '*.txt' | sort`。ディレクトリ名が、採ったホストのバージョンで、
  先頭の `host:` の行と食い違うと、単体テスト（`host_screens` の試験）が落ちる。ホストが新しくなったときは、`claude --version` と
  `codex --version` を、ディレクトリ名と比べる。新しいホストと違うバージョンの標本が、採り直す候補になる。
- 標本を使うテストは、標本のパスで探す（`grep -rn 'screen("claude", "2.1.332", "model-picker")' crates/agents-harness/src`）。どのテストも読まない標本は、
  単体テストが落とす。
- 採り方は、上の隔離した環境でホストを起動し、読む側のコードと同じ flag で `tmux capture-pane` を打つ。信頼の確認・起動の表示は `-p`、入力欄の判定は `-e -p`、
  `/model` と `/effort` は `-p -J`。幅は 100 桁（狭いペインの形を採るときは幅を変え、名前と `note:` に幅を書く）。モデルを呼ばない操作だけで採る。
  入力欄へ打つ文は Enter を送らず、次の文を打つ前に画面を読んで、欄が空になったことを確認する（欄に残った文へ次の文が続き、Enter で 1 回分のモデルの呼び出しが走った）。
- 標本に、ユーザの名前・実在するパス・会話の中身・セッションの識別子を残さない。作業用のディレクトリは `/tmp/isolated/work` に替え、画面の上の起動の表示と前の発言は切って
  `abridged:` に書く。行末の空白は除く。名前とパスは、単体テスト（`host_screens` の試験）が見る。
- 採った後は、標本を使うテストを回す（標本のパスで探した所と、`src/agents_harness/bin/bootstrap check --harness`）。読みが落ちたときは、直す前に、
  画面の何（文面かキーの順）が変わったかを書き留める。標本を古いまま残すテストと、新しい標本を使うテストを対にして持つと、変わった所が分かる。
- 画面を読まずに、キーだけを送る所（`crates/agents-harness/src/stop/end.rs` が送るキー、`/clear` の後の新しい会話の id の待ち）には、標本が無い。ホストを新しくした後は、隔離した環境のペインで、
  `crates/agents-harness/src/stop/end.rs` の順にキーを送ってエージェントが終わることを見る。

# 公開してはいけない名前の一覧

非公開のリポジトリの名前などを、`${XDG_CONFIG_HOME:-~/.config}/agents-harness/private-names` に 1 行に 1 つ書く（`#` で始まる行は
注記）。リポジトリに置くと、防ぎたい名前そのものを公開するので、clone の外に置き、持ち主が足し引きする。照らし方は
`src/agents_harness/bin/bootstrap private-names -h`（→
[公開しない名前の一覧はリポジトリの外に置いて照らす](./decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす)）。

同じ一覧を、設定 `[guard] private_names = true` のリポジトリでは、GitHub へ送る文を確認する guard と、commit と push を確認する
git の hook も使う（→
[公開しない名前を含む gh の書き込みは実行の前に止める](./decisions/guard.md#公開しない名前を含む-gh-の書き込みは実行の前に止める)・
[公開しない名前とアドレスは commit の時と push の前に git の hook が止める](./decisions/checks.md#公開しない名前とアドレスは-commit-の時と-push-の前に-git-の-hook-が止める)）。

# バージョンアップする人がすることは PR の本文に書く

バージョンアップする人に何かを求める変更（操作が要る、ふるまいが変わって見える）の PR は、本文に `## After upgrading` の節を
持たせ、何が見えるかと何をするかを、GitHub に書く文の言語（このリポジトリは英語）で書く。変更を作った人が書き、PR のレビューで一緒に見る。merge の commit の本文は PR の本文なので、
Release の手順が前の tag からの commit の本文を集め、Release の本文に入れる（→ [バージョンと tag](#バージョンと-tag)）。`docs/upgrade.md`
には、バージョンごとの知らせを書かない（→ [docs/decisions/release.md / バージョンアップする人への知らせは Release の本文に置く](./decisions/release.md#バージョンアップする人への知らせは-release-の本文に置く)）。

# 派生リポジトリへ届ける

派生リポジトリは、使うバージョンを mise の設定（.config/mise/conf.d/agents-harness.toml）の 1 行に固定し、その
バージョンの agents-harness を mise で入れて使う。同じマシンのほかの clone は、mise が入れたものを使う。派生
リポジトリに置くもの（bootstrap・git の hook・ハーネスの文書・skill・役割文・配線など）の一覧の正本は
`src/agents_harness/harness-delivery.toml` で、考え方は
[docs/package.md / 派生リポジトリが持つもの](./package.md#派生リポジトリが持つもの)にある。

届ける道具は、どれも agents-harness の下位コマンド。ユーザが打つ手順（自動のバージョンアップ・`sync --to`・seed の更新・
CLI のバージョンアップ）は [docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にあり、ここには書かない。

- `init` — ハーネスをまだ入れていないリポジトリに入れる。実行ファイルに同梱したテンプレートの seed も当てる（`--no-template` で当てない）。
- `sync` — 届けたファイルと配線を、固定したバージョンに合わせる。`--to <tag>` を付けると、バージョンアップしてから
  合わせる。
- `template` — 実行ファイルに同梱したテンプレートの seed を、単位ごとに当てる（`template apply`。→ [docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）。
  書いたファイルと記録は、パスを名指しして自分で `git add` する（commit はしない）。
- `install` — 固定したバージョンを入れ、git の hook の置き場を向け、記録の在る clone には同梱した seed の更新を
  `template apply` と同じ判定で当てる（CI の中とクラウドのセッションでは当てない。→ [docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。当てたファイルと記録は、`template apply` と同じく自分でステージする（commit はしない）。

テンプレートの seed（派生リポジトリが初回に受け取り、そのあと自分で育てるもの）の正本は、`src/agents_harness/template/` に
同梱した中身で、各ファイルは派生リポジトリでのパスに `.seed` を付けた名前で置く。seed の訳は
`src/agents_harness/locales/<言語>/template/` の下に同じ名前で置く（→ [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。単位と、言語ごとにパスごとの過去のバージョンの blob の名前は
`src/agents_harness/harness-template.toml` が持つ（考え方は
[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)・
[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)・
[docs/package.md / 同梱した seed の形](./package.md#同梱した-seed-の形)）。seed か seed の訳を直したら、git add してから
開発用の下位コマンド `template-ledger` で台帳の `[history.<言語>]` を更新する。build.rs が同梱するのは git が追跡している
ファイルだけなので、git add の前に回すと、直したファイルを同梱に数えない。

```bash
git add -- src/agents_harness/template/README.md.seed
src/agents_harness/bin/bootstrap template-ledger
src/agents_harness/bin/bootstrap template-ledger --check
```

単位を足す・分けるときは、台帳の `[[unit]]` を手で直す（同梱したファイルは、ちょうど 1 つの単位に入る）。更新の回し忘れと
台帳の食い違いは、`check --harness` の docs の lane の template-ledger の工程と、rust の lane のテストの工程（実物の台帳を読む判定表）が
止める。template-ledger の工程は、seed のリンクが届けるファイルと seed の見出しに着くかも見るので、届ける文書の見出しを直して
seed の目次（`AGENTS.md.seed`）などのリンクが切れると、文書だけの commit でも止まる。そのときは seed のリンクを直し、
`template-ledger` で台帳を更新する。同じ工程は、seed の目次が届ける文書の見出しを網羅しているかも、ハーネスのリポジトリ
自身の目次の網羅と同じ決まりで見る（→ [docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)）。届ける文書に見出しを足したら、このリポジトリの `AGENTS.md` と一緒に、seed の
目次（原文と、訳の在る言語の訳）にも行を足す。

届けるファイルのうち文を持つもの（文書・役割文・skill・package.fragment.json）は全部、英語の訳を持つ（→ [docs/decisions/i18n.md / 文書の訳は対応表で原文の節と対にし、古さを検査で止める](./decisions/i18n.md#文書の訳は対応表で原文の節と対にし古さを検査で止める)）。
原文を直すときは、原文を直してから訳を直し、開発用の下位コマンド `translations` で対応表を書き直す。届ける置き場に `.md` を
足すときは、同じ commit で訳を置き、`translations <原文のパス>` で表に足す。決まりと手順は
[文書の書き方 / 訳は原文の節と対で持つ](../src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ)。訳と表の
食い違いは、`check --harness` の docs の lane の translations の工程が、文書だけの commit でも止める。

テンプレートの seed の訳（`src/agents_harness/locales/<言語>/template/` の下に同じ名前。→ [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）も同じ表に持つ。seed か
その訳を直したら、`translations` で表を書き直し、`git add` してから `template-ledger` で台帳のバージョンの列も更新する。seed の
訳が在る言語では、`template-ledger --check` がその言語の clone で seed のリンクと目次の網羅も見る。

```bash
src/agents_harness/bin/bootstrap translations
src/agents_harness/bin/bootstrap translations --check
```

CLI のほかの入れ方（mise の設定に書く形・uv tool）と、バージョンの固定の形は
[docs/package.md / バージョンの固定と導入](./package.md#バージョンの固定と導入)と
[docs/package.md / CLI の下位コマンド](./package.md#cli-の下位コマンド)にある。

# バージョンと tag

バージョンには `v<メジャー>.<マイナー>.<パッチ>` の名前を注釈付きの tag で付け、tag が package のバージョンになる。
どの commit にどの名前を付けるかの決まりは
[同梱物の置き場 / ハーネスの持ち物と派生リポジトリの持ち物](../src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物)
にある。このリポジトリは、ハーネスを分ける前のテンプレートのリポジトリの履歴をそのまま引き継いでいるので、分ける前のバージョンもこの履歴に
ある。v0.1.0 は写しの形の最後のバージョンで、v0.2.0 が package の形の最初のバージョン。

派生リポジトリはバージョンを mise の設定の 1 行に固定する
（[docs/package.md / バージョンの固定と導入](./package.md#バージョンの固定と導入)）。tag を打つ前に、このリポジトリで
次を実行し、全部が合っていることを確認してから打つ。

```bash
src/agents_harness/bin/bootstrap release-check v<メジャー>.<マイナー>.<パッチ>
```

名前の形、`crates/agents-harness/Cargo.toml` のバージョンがその名前と同じこと、その tag が手元にも origin にもまだ無いこと、
既存の tag より新しいバージョンであること、作業ツリーが clean で HEAD が origin の main に在ることを確認し、合わないものが
あれば理由を出して終了コード 1 で終わる。tag は打たない。

`release-check` の後、tag を打つ前に、実運用の clone の並びと実物の記録で確認する段を回す。判定表が通っていても、実運用の形では動かない
不具合が公開の後に見つかっている（v2.36.0: `harness tasks` が、実運用の clone の並びで、どの Worker も Worker と読めなかった。判定表は試験用に作った並びで
通っていた。v2.38.0: 発言の保管が、今の Codex の記録の形を読めなかった。判定表は前の形で通っていた。→
[docs/decisions/release.md / tag を打つ前に、実運用の clone の並びと実物の記録で新しい機能を動かす](./decisions/release.md#tag-を打つ前に実運用の-clone-の並びと実物の記録で新しい機能を動かす)）。
別の環境で試験を回す CI は無い（→ [docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)）ので、この段が公開の前の最後の実機の確認になる。
Organizer が、実運用の Organizer の clone で、tag を打つ commit から作った開発用の build（`cargo build` の `target/debug/harness`）を使って次を打つ。
打つのは書かない形（`--check`・`--once`・`list`・`-h`、読むだけの下位コマンド）だけで、担当の記録・メッセージ・設定は書き換えない。

1. `harness doctor` の T18 に注が無いこと（Claude Code と Codex が最後に書いた記録の形を、ハーネスの読み手が読めているか。
   [docs/decisions/doctor.md / T18 はホストの記録の形を読めなくなったことを注つきの pass で知らせる](./decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる)）。
   注があれば、読み手を直し、同じ commit で表の測ったバージョンと行の種類を更新してから打つ。
2. 前の tag から変わった下位コマンドを、書かない形で 1 回ずつ打つ。変わったものは `git diff <前の tag>..HEAD --stat -- crates/agents-harness/src docs/commands.md` で挙げる。
3. 実物の記録を読む機能（`recall`・`stats`・`watch`・`sessions` など）が変わっているときは、このマシンの実物の Claude と Codex の記録に当て、読めた数が 0 でないことを見る
   （例: `recall import --check` の記録を見た数とセッションの数、`stats` の集計、`watch --once` の台帳）。
4. 役割の判定が絡む下位コマンド（`tasks`・`message` など）は、Organizer の clone に加えて、Worker の clone からも 1 回打つ（例: Worker の clone で `tasks brief`、Organizer の clone で `tasks list`）。
5. clone の並びや `origin` の読み方が変わったときは、このマシンの派生リポジトリの並び（`origin` の書き方が混ざる・clone が多いもの）を読むだけで確認する
   （例: `recall import --check --json` の `clones`、`tasks list`）。派生リポジトリの clone と置き場には何も書かない。
   派生リポジトリが固定したバージョンが開発用の build と違うと、実行が bootstrap へ引き継がれ、新しい下位コマンドを知らない版が答える（実測: 固定が古い派生リポジトリで `tasks` が「知らない下位コマンド」になった）。
   開発用の build のまま答えさせるには、印の環境変数を付けて、開発用の build を絶対パスで打つ（`AGENTS_HARNESS_PINNED=1 <ハーネスの clone>/target/debug/harness tasks list`。
   印が付いた起動は引き継がれない。実測: 固定が v2.40.0 の派生リポジトリで、この形の `recall import --check --json` と `tasks list` が、開発用の build の答えを出した）。
   Worker の clone からも同じ形で打てる。

打ったコマンドと結果は、リリースの Issue かコメントに残す。合わない結果があれば、tag は打たない。

名前には semver の prerelease を付けてよい（`v1.0.0-rc.1` など。→ [docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。
そのときもバージョンは名前に揃える決まりで、新しさは semver の順で比べ、数の並びが同じなら prerelease の無いほうが新しい。ただし、公開の前の資産と導入の
確認に、prerelease のバージョンの commit を作る rc の tag は使わない。`Cargo.toml` のバージョンが prerelease の commit は、init が固定を拒む試験
（`check_derived`・`crates/agents-harness/tests/init_ignored.rs`・`usage_error_exit`）が落ち、commit 前の検査（`rust/rust-coverage`）を通らない（→ [docs/decisions/release.md / 公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](./decisions/release.md#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。

このリポジトリは immutable releases を有効にしているので、公開した Release は、試験用のものも含めて、tag を動かせず、資産を差し替えも削除もできない。Release は消せて、tag もその後で消せるが、同じ tag の名前は二度と使えない（→ [docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。

公開の前に資産と導入を確認するときは、試験用の Release を使う。Organizer の手順は次のとおり。`<probe>` は `probe-<Issue 番号>-<連番>`（`probe-762-1` など。`v` で始めない。1 度公開した名前は、消した後も使わず、連番を進める）、
`<sha>` は確認する commit（main の先頭）、`<repo>` は上の `gh repo view` の答え。バージョンの数字は進めず、`Cargo.toml` は今の版のままにする。

1. 確認する commit の clean な clone で、tag を打たずに資産を作る。名前の照合も tag の照合もしない（バージョンの答えは今の版のまま）。

```bash
src/agents_harness/bin/bootstrap release-assets <probe> --no-tag
```

2. prerelease の印を付けた Release を作り、3 つの tar.gz を付ける。`--target <sha>` で、Release を作るときに GitHub が tag をその commit に作る（手元で `git tag` は打たない）。
   Latest にしない。資産を付けた `gh release create` は、draft を作って資産を上げてから公開する（gh 2.103.0 のソース）。

```bash
gh release create <probe> --target <sha> --prerelease --latest=false --title <probe> --notes '' \
  target/release-assets/<probe>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-apple-darwin.tar.gz
```

3. 資産の digest を `.sha256` と照らす。公開する版の手順 5 は draft の Release を `.draft` で選ぶので、draft でない試験用の Release には使えない
   （`id` が空になる）。`.draft` の条件を外し、tag の名前だけで選ぶ。draft でない Release の資産には `.digest` が付く。1 つでも「不一致」が出たら、次へ進まない。
   この時点で Release は公開済みなので、資産は直せない。原因を直して、次の連番の名前で 1 からやり直す。

```bash
dir=target/release-assets/<probe>
id="$(gh api --paginate "repos/<repo>/releases" --jq '.[] | select(.tag_name == "<probe>") | .id')"
gh api "repos/<repo>/releases/$id/assets" --jq '.[] | "\(.name) \(.digest // "")"' |
  while read -r name digest; do
    want="$(cut -d' ' -f1 "$dir/$name.sha256")"
    if [ "${digest#sha256:}" = "$want" ]; then echo "一致: $name"; else echo "不一致: $name .sha256 $want・Release $digest" >&2; fi
  done
```

4. mise の置き場を `tmp/` の下に閉じて（`MISE_DATA_DIR`・`MISE_CACHE_DIR`・`MISE_STATE_DIR`・`MISE_CONFIG_DIR`）、tag を明示して入れる。入れた実行ファイルの
   起動（`--version` が今の版を答える）と、選ばれた資産の名前と、`GitHub artifact attestations verified` の行を見る。
   Release の attestation は、公開する版の手順 7 のコマンドを、`<tag>` を `<probe>` に読み替えて打って確認する。

```bash
mise install -v github:<repo>@<probe>
```

5. 確認した後に、Release と tag を消し、消えたことを確認する。消した名前は次の試験に使わない。

```bash
gh release delete <probe> --yes --cleanup-tag
gh release view <probe>
git ls-remote --tags origin '<probe>*'
```

見ること・見ないことは、Release の公開の手順と同じ（固定を書き換えて上げる経路は、prerelease では動かせないので、公開した直後に scratch の clone で 1 回たどる）。
結果は、リリースの Issue のコメントに残す。

保守の branch から打つ tag は、main ではなくその branch の clone で `release-check <tag> --branch <branch>` と回す。HEAD が origin のその branch に在ることを見て、新しさは同じ
`v<メジャー>.<マイナー>` の系列の tag とだけ比べる（→ [docs/decisions/release.md / リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない](./decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない)）。

tag を打つときは、同じ名前の GitHub Release も作る。Release に付ける資産（実行ファイルを束ねた Linux・macOS の
tar.gz。macOS は aarch64 だけで、x86_64 の macOS（Intel の Mac）の資産は付けない。→ [docs/decisions/release.md / Release の資産から x86_64 の macOS（Intel の Mac）向けを外す](./decisions/release.md#release-の資産から-x86_64-の-macosintel-の-mac向けを外す)）は、
Organizer が手元で作って付ける。GitHub Actions は資産を作らず、Release も作らない（→ [docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
Organizer の手順は次のとおり。以降の `<tag>` は `v<メジャー>.<マイナー>.<パッチ>`、`<repo>` は `gh repo view --json nameWithOwner --jq .nameWithOwner` の答え。

1. バージョンの数字を進める commit（`crates/agents-harness/Cargo.toml` と `Cargo.lock` の version、docs/install.md と docs/en/install.md のインストール例）を作って push する。インストール例を直したら `translations` を打ち、
   `docs/en/sections.toml` の差分も同じ commit に入れる。
2. `release-check` を回し、注釈付きの tag を打って push する。

```bash
src/agents_harness/bin/bootstrap release-check <tag>
git tag -a <tag> -m <tag>
git push origin <tag>
```

3. tag の commit を checkout した clean な clone で、3 つの資産を作る。

```bash
src/agents_harness/bin/bootstrap release-assets <tag>
```

4. draft の Release を作り、3 つの tar.gz を付ける（`.sha256` は付けない）。公開した後は tag と資産を変えられないので、直せるものは全部 draft の間に確認する。
   導入の確認は公開の後にしかできないので、資産の形・target・導入の経路を変えたバージョンは、先に上の試験用の Release で確認する。名前に prerelease の識別子が付く tag（`v1.0.0-rc.1` など）には `--prerelease` を付けて
   Latest にしない。付かない名前には付けない。同じ tag の draft が在れば先に `gh release delete <tag> --yes`（`--cleanup-tag` は付けない。tag を消さない）で消す。公開済みの Release が在れば、何も触らずに止める。
   公開したことのある tag の名前は、Release を消した後も使えない。

```bash
gh release create <tag> --verify-tag --draft --title <tag> --notes '' \
  target/release-assets/<tag>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-apple-darwin.tar.gz
```

5. upload した資産を、GitHub の API が持つ digest と `.sha256` で照らす。draft の資産に digest が付かないときは、API から資産のバイト列を読み戻して
   sha256 を求める。1 つでも「不一致」が出たら公開しない。

```bash
dir=target/release-assets/<tag>
id="$(gh api --paginate "repos/<repo>/releases" --jq '.[] | select(.tag_name == "<tag>" and .draft) | .id')"
gh api "repos/<repo>/releases/$id/assets" --jq '.[] | "\(.name) \(.id) \(.digest // "")"' |
  while read -r name asset_id digest; do
    want="$(cut -d' ' -f1 "$dir/$name.sha256")"
    got="${digest#sha256:}"
    [ -n "$got" ] || got="$(gh api -H 'Accept: application/octet-stream' "repos/<repo>/releases/assets/$asset_id" | sha256sum | cut -d' ' -f1)"
    if [ "$got" = "$want" ]; then echo "一致: $name"; else echo "不一致: $name .sha256 $want・Release $got" >&2; fi
  done
```

公開の前に不具合が見つかったとき、upload した資産だけが原因なら、draft を消して同じ tag のまま 4 からやり直す（公開していないので、tag の名前は使える）。
tag の commit か build に原因があるなら、直して新しいバージョンを 1 から出す。打って push した tag は消さず、動かさない。

6. draft の Release に notes を付けて公開する。notes は英語で書く（設定 `[language] github`）。「After upgrading」を書き、次のコマンドが集める、前の tag からの
   commit の本文の節を入れる。バージョンアップの前にすることがあるときは、「Before upgrading」にも書く。公開すると、リポジトリが公開になっていれば smoke-macos.yml が起動する（4 の途中の draft の作成と編集では起動しない）。

```bash
git log --reverse --format='=== %s%n%b' <前の tag>..<tag> |
  awk '/^=== / { title = $0; on = 0; next }
       /^Fix #|^Co-Authored-By:|^Claude-Session:|^🤖/ { on = 0 }
       /^## / { on = ($0 == "## After upgrading"); if (on) print title; next }
       on'
```

```bash
gh release edit <tag> --draft=false --latest --notes-file <notes のファイル>
```

7. 公開した Release の attestation と、導入を確認する。まず、Release の attestation を確認し、手順 3 で作った 3 つの資産がその Release の
   資産と同じであることを照らす。`gh release verify` が終了コード 0 で終わり、「不一致」が 1 つも出ないことを見る（`gh release verify-asset` は資産の中身が違うと、
   `gh release verify` は attestation の無い Release だと、終了コード 1 で終わる）。

```bash
gh release verify <tag> -R <repo>
for f in target/release-assets/<tag>/*.tar.gz; do gh release verify-asset <tag> "$f" -R <repo> || echo "不一致: $f" >&2; done
```

次に、Linux と macOS のマシンで、mise で入れて、バージョンの答えを確認する。

```bash
mise install -v github:Vaduz/agents-harness@<tag>
```

出力に `GitHub artifact attestations verified` が在り、入れた実行ファイルの `harness version` の答えが `<tag>` から v を除いたバージョンになることを見る。

公開の後に不具合が見つかったとき（この手順の失敗と、公開で起動する smoke-macos.yml の失敗を含む）は、次のとおりにする。

- 原因が一時的なもの（GitHub の API の失敗、runner の失敗）なら、この手順だけをやり直す。smoke-macos.yml は手動起動（workflow_dispatch）で同じ tag を渡す。
- 資産か tag の commit に原因があるなら、公開した Release の tag と資産は直さない。原因を直して、パッチ番号を進めた新しいバージョンを手順 1 から公開する。
  不具合の在る Release は、notes に不具合と代わりのバージョンを書く（`gh release edit <tag> --notes-file <file>`。title と notes は公開の後も直せる）。
- 不具合の在る Release は、消さないのが既定。消すとそのバージョンを固定したリポジトリが導入できなくなり、同じ tag の名前は使えないので、消すときは先にユーザに確認する。

8. Organizer のマシンの、マシン全体の mise の設定がハーネスのバージョンを固定しているなら、7 が通った後に、その固定を公開したバージョンに書き換える。
   ユーザに聞き直さない（ユーザの決定、2026-11-08）。prerelease の tag では書き換えない。派生リポジトリの固定は、そのリポジトリの Organizer が変える。
   こちらの Organizer は、公開したことをその Organizer に知らせる。

   リリースした版の実行ファイルを、ハーネスのリポジトリの中でそのまま動かすとき（Organizer が、公開した版の dashboard を `harness watch` で動かす場合など）は、
   印の環境変数を付けて打つ: `AGENTS_HARNESS_PINNED=1 harness watch`。ハーネスのリポジトリでは、名前で打った `harness` は、動いている実行ファイルが
   その clone の `target/` の下の build でなければ、`src/agents_harness/bin/bootstrap` へ引き継がれ、開発用の build で動く。印が付いた起動は引き継がれず、
   名前で引いた実行ファイルのまま動く（→ [docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)）。
   印は `harness` が自分の環境から外すので、起動した dashboard が開くセッションと子のプロセスには届かない。

名前に prerelease の識別子が付く tag（`v1.0.0-rc.1` など）の Release は、4 で `--prerelease` を付けて作る。公開するときは 6 の `--latest` を付けず、
`--prerelease` のまま公開して Latest にしない。付かない名前の tag（`v1.0.0` など）の Release には prerelease の印を付けない
（→ [docs/decisions/architecture.md / prerelease の tag のバージョンの数字は tag に揃え、rc の build は資産と導入の確認に限る](./decisions/architecture.md#prerelease-の-tag-のバージョンの数字は-tag-に揃えrc-の-build-は資産と導入の確認に限る)）。prerelease のバージョンは、tag を明示すれば
導入できる（`mise install github:Vaduz/agents-harness@<tag>`）が、固定には使えない（`sync --to`・init が拒む。→ [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。

公開した Release には、GitHub が release attestation を付ける（手順に付ける工程は無い）。mise の github の backend は、資産を取った後に
attestations を GitHub の API で引いて確認し、無ければ（404）通る。immutable releases を有効にする前に公開した Release（v2.56.0 まで）には無い。
build provenance（資産を作った workflow を示す attestation）は付けない。

release-assets は、作業ツリーが clean で、手元の tag の commit が HEAD と同じで、build の道具（zig と cargo-zigbuild。
`.config/mise/conf.d/rust-dev.toml` を `mise install` で入れる）を起動できることを確認してから、対象の target を
`mise exec -- cargo zigbuild --release --locked` で build する。`--target <target>` を付けると、指定した target だけ作る
（複数回指定できる。手順では絞らずに呼ぶ）。tar.gz（直下に harness（0755）と、LICENSE・THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html（0644）。aarch64 の Linux だけは GLIBC-START-SOURCE.txt（0644）も。所有者 0/0・時刻は tag の
commit の時刻）と、sha256sum の形の `.sha256` を、clone の target の下の release-assets/（tag の名前）/ に書く。ustar は Rust で書くので GNU tar は不要。
同じ実行ファイル・表示・commit の時刻・gzip から同じバイト列になる。実行ファイルが build の置き場に依らないよう、build には `RUSTFLAGS` の代わりに `CARGO_ENCODED_RUSTFLAGS` を渡し、書いた後に実行ファイルが clone と cargo の置き場のパスを持たないことを確認する（→ [docs/decisions/release.md / Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする](./decisions/release.md#release-の資産はbuild-の置き場cargo-の置き場macos-の-uuid-に依らず同じバイト列にする)）。`.sha256` は Release に付けず、upload の後に GitHub の API の資産の digest と
照らす。書いた後に中身と、このマシンの OS と arch の tar.gz を展開した harness の `--version` を確認し（このマシンの target を `--target` で
外したときは起動しない）。実行ファイルが `malloc` を動かすマシンの libc から取ること（Linux は `libc.so.6` に link し、`.dynsym` で `malloc` を読み込む。macOS は libSystem に link して `_malloc` を読み込む）も確認する。build の道具をバージョンアップした後に、静的リンクで自前の libc を持つ形や、`malloc` を定義して export する形になれば、この確認が止める。止めない形は決定の記録の限界に書いた（→ [docs/decisions/release.md / Release の資産に入る malloc を、作るたびに確認する](./decisions/release.md#release-の資産に入る-malloc-を作るたびに確認する)）。合わなければ書いた資産を消して終了コード 1 で終わる。tag を打たずに確認するときは
`release-assets <名前> --no-tag` で、HEAD から作り、バージョンは照らさない。tag も Release も作らない。設計は
[docs/package.md / Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の「Release の資産と Organizer の手順」。

第三者のライセンスの表示は、`crates/agents-harness/src/devtools/release_assets/licenses.toml` の一覧から作る。依存を足す・外す・バージョンを変えるか、
rust か zig の固定を変えると、単体テスト（`check --harness`）と `release-assets` の build の前の確認が落ちる。落ちた行のとおりに一覧を直す。crate がライセンスのファイルを持たないときは、
上流の文を `release_assets/license_texts/` に置き、`texts` と、取った URL と commit を `source` に書く（→ [docs/decisions/release.md / Release の資産に第三者のライセンスの表示を入れる](./decisions/release.md#release-の資産に第三者のライセンスの表示を入れる)）。

Linux の実行ファイルに入る glibc の部品を測り直す。zig をバージョンアップする、Rust をバージョンアップする（`[glibc]` の照合は zig のソースを読むもので、
toolchain が何を link するかは見ない）、glibc の下限を変える、または `release-assets` が `[glibc]` の違いで落ちたときに、
clone のルートで次を打ち、入る部品の一覧を出す（→ [docs/decisions/release.md / aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](./decisions/release.md#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)）。

```bash
dir=$PWD/tmp/<作業のディレクトリ>
mkdir -p "$dir"
for target in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do
  CARGO_ENCODED_RUSTFLAGS='-Clink-arg=-Wl,--print-map' mise exec -- \
    cargo zigbuild --release --locked -p agents-harness --target "$target.2.17" --target-dir "$dir/target" 2> "$dir/$target.map"
  echo "== $target"
  grep -oE '(Scrt1\.o|libc_nonshared\.a\([^)]*\)|libcompiler_rt\.a\([^)]*\)|libubsan_rt\.a\([^)]*\)):\([^)]*\)' "$dir/$target.map" \
    | sed -E 's#\(/[^)]*/#(#' | grep -v '\.debug' | sort -u
done
```

出た行から、次を確認する。

- `Scrt1.o` の `.text` は `start-2.33.S`（下限が 2.34 以上なら `start.S`）、`.note.ABI-tag` は `csu/abi-note.S`。`.rodata` で始まる行が出たら、`csu/init.c` が残っている。
- `libc_nonshared.a` の行の object の名前は、zig の `lib/libc/glibc/` の同じ名前の `.c`。compiler_rt と ubsan_rt の行が出たら、その部品が入るようになっている。
- 入るファイルの先頭のライセンスの文を読み、"unlimited permission to link" の文（行をまたぐ）が在るかを確認する。無いものが増えたら、表示とソースの対象を直す。

結果に合わせて決定の記録と `crates/agents-harness/src/devtools/release_assets/licenses.toml` を直す。`[glibc]` の 2 つの digest は、`release-assets <名前> --no-tag` の落ちた行が測った値を出す。

リリース時には [docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)のインストール例も（英語の
docs/en/install.md も同じ）、リリースするバージョンの指定に更新する。バージョンを明示すれば、公開から minimum_release_age（既定 24 時間）の間も
インストールできる。バージョンを省いた最新の解決と自動更新は、この待機期間に従う
（[docs/package.md / Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の実測 R-5）。

# 届ける workflow の action の SHA を上げる

ハーネスが届ける CI の workflow（`src/agents_harness/ci/harness-checks.yml` と、その訳 `src/agents_harness/locales/en/ci/harness-checks.yml`）は、
`uses:` の action を 40 桁の commit の SHA で固定し、行の後ろの注釈に取った tag を書く（`# v7.0.1`）。派生リポジトリの Dependabot は
この workflow を更新しない（version updates の seed を外した）ので、SHA はこのリポジトリの側で上げる。決定の理由は
[docs/decisions/delivery.md / ハーネスが届ける workflow の action は commit の SHA で固定し tag を注釈で添える](./decisions/delivery.md#ハーネスが届ける-workflow-の-action-は-commit-の-sha-で固定し-tag-を注釈で添える)にある。
SHA が tag 以外の形に戻っていないことは、`check --harness` のテストの工程の判定表 `crates/agents-harness/tests/ci_action_pins.rs` が止める。

見る時期は次の 3 つ。

- Organizer が tag を打つ前（[バージョンと tag](#バージョンと-tag) の `release-check` の前）。毎回見る。
- action の脆弱性の公表や、Release の通知を知ったとき。
- 届ける workflow に action を足す・外すとき。

手順は次のとおり。

1. 書いてある SHA と、注釈の tag が今指す commit が同じかを照らす。tag は付け替えられるので、同じでなければ、tag が動いている。
   annotated tag は、tag の object ではなく、`^{}` の行の commit の SHA を使う（lightweight tag は `^{}` の行が無く、無印の行が commit の SHA）。

```bash
git grep -h "uses: " -- src/agents_harness/ci | sed -E 's/.*uses: ([^@ ]+)@([0-9a-f]{40}) # (v[^ ]+).*/\1 \2 \3/' |
  while read -r action sha tag; do
    repo="$(echo "$action" | cut -d/ -f1,2)"
    now="$(git ls-remote "https://github.com/$repo" "refs/tags/$tag" "refs/tags/$tag^{}" | awk '{print $1}' | tail -n 1)"
    if [ "$now" = "$sha" ]; then echo "一致: $action $tag $sha"; else echo "不一致: $action $tag 書いた $sha・tag $now"; fi
  done
```

2. 上げるかを決める。action ごとに最新の Release の tag を引き、今の注釈の tag と比べる。新しければ Release のノートを読み、破壊的変更が無いかを見る。
   jdx/mise-action は、token の扱い（v5.1.1 から後の工程へ書き出さない）が doctor の GH-token の前提なので、ノートの token の項を読む。
   注釈には、動く major の tag（`v7`）ではなく、固定する版の tag（`v7.0.1`）を書く。major の tag は、後の版に付け替わる。

```bash
gh api repos/<owner>/<repo>/releases/latest --jq .tag_name
git ls-remote https://github.com/<owner>/<repo> "refs/tags/<tag>" "refs/tags/<tag>^{}"
```

3. 上げるときは、原文と訳の同じ行を、同じ SHA・同じ tag に書き換える。SHA は手で写さず、上の `git ls-remote` の出力から貼る。
   書いた SHA が commit の object かは `gh api repos/<owner>/<repo>/git/commits/<sha>` で確認する（commit でなければ 404）。
4. `mise exec -- cargo test --quiet --test ci_action_pins --test doctor` が通ることを確認する。判定表 `crates/agents-harness/tests/ci_action_pins.rs` は、形（40 桁の小文字の SHA と tag の注釈）と、
   訳が原文と同じ SHA・同じ tag であることを見る。SHA が tag の指す commit と同じかは見ないので、1 で照らす。
5. 上げた SHA は、次のバージョンの tag を打った後の派生リポジトリの `sync` が届ける。届く前の派生リポジトリは古い SHA のままで、動く中身は変わらない。

届ける workflow は、このリポジトリでは起動して確認しない（`gh workflow run` を打たない）。GitHub で起動した確認は、派生リポジトリで行う。

# 決定の記録の置き場と 1 件の形

Issue に書いた決定は、リポジトリを公開すると読めなくなる。コードのコメントと文書が Issue 番号で指していた決定は、
`docs/decisions/` の下の記録に移し、番号ではなく記録を指す。書き方の一般の規則は
[文書の書き方 / Issue 番号は書かず、決定の記録を指す](../src/agents_harness/docs/documentation.md#issue-番号は書かず決定の記録を指す)
にあり、ここにはハーネスのリポジトリ固有の置き場と形を書く。

- 置き場は `docs/decisions/<意味空間>.md`。意味空間ごとに 1 ファイルで、空間は crate の module と届ける文書の主題に
  合わせる。空間の一覧と 1 行の範囲は `docs/decisions/README.md` が持つ。空間を足すときは、README に 1 行足してから
  ファイルを置く。
- ADR（`docs/adr/`）との違い。ADR は大きな決定で、番号を採り、却下した案と確認方法まで書く。記録は Issue 1 本が
  持っていた決定の粒度で、見出しで引く。記録の決定が大きくなったら ADR に昇格させ、記録には ADR を指す 1 行だけを残す。
- 1 つの決定を 1 つの大見出し（`#`）にする。文書の規則は `##` を `#` の節の中だけで許すので、全件に `## 決定` のような
  同名の小見出しを置くと slug が重複する。ファイルの先頭の `#` は空間の題で、直後に範囲を 1 段落で書く。
- 見出しは、決定を言い切る句にする。実装の名前（関数名）ではなく決定の内容で付け、決定の内容が変わらない限り改名しない。見出しが消えると、
  コードからの参照の検査（doctor の C21）が落ちる。1 つの決定を複数の Issue が持っていたときは、1 つの見出しにまとめる。
- 効かなくなった決定は消す。一部だけが効かなくなった決定は、今も効く規則だけを残す形に書き直し、見出しも合わせて直す。
  見出しを直した・消したときは、その見出しを指す参照（C21 が見るコードからの参照・文書のリンク・AGENTS.md の目次）を同じ commit で直す。
- 見出しの下は 4 項目の list にする。表と太字は使えないので、項目の名前は行頭の文字列で書く。
  - 症状（実測）。何が起きていたか。測った値には、測った条件を添える（→
    [文書の書き方 / 外の道具のふるまいは測った条件を添える](../src/agents_harness/docs/documentation.md#外の道具のふるまいは測った条件を添える)）。
  - 決定。何を決めたか。
  - 理由と却下した案。却下した案を必ず書く（同じ案が再提案されたときに、読み返せば済むようにするため）。
  - 出どころ。決めた日付と、決めた人（ユーザ・Organizer・Worker）。Issue の番号と commit の hash は書かない。
    公開するときに履歴を書き換える可能性があり、番号と hash は公開後に読めない。
- 設定値と一覧は書き写さない。正本のファイルを指す（→
  [文書の書き方 / 設定値と一覧は文書に書き写さない](../src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)）。

記録の例（実在しない決定の形だけを示す）。

```markdown
# <決定を言い切る句>

- 症状（実測）: <何が起きていたか。<日付> の <道具のバージョン> での実測>
- 決定: <何を決めたか>
- 理由と却下した案: <なぜそうしたか>。却下した案: <案>（<却下した理由>）
- 出どころ: <日付>。<決めた人>
```

# Issue 番号を書かずに決定を指す

ハーネスのリポジトリでは、追跡済みのファイルに Issue 番号（`#` と数字の並び）を書かない。指す先は、書く場所で決まる。

- コードのコメント（Rust・TypeScript・shell・設定の注釈）は、リポジトリルート相対で
  `→ docs/decisions/<意味空間>.md#<見出し>` と書く。コードから文書を指す規則と同じで、行き先の実在は doctor の C21 が見る。
- `docs/` の文書は、決定の記録へのリンクにする。
- 届ける文書（`src/agents_harness/docs/`）・訳（`src/agents_harness/locales/`）・seed・役割文・bootstrap は、記録が
  派生リポジトリへ届かないので、リンクにしない。決定の内容を文で説明する。名指すときは
  `agents-harness の決定の記録 <意味空間>「<見出し>」` と書く（検査は追わないので、読み手が次に開く先に限る）。
- 他のリポジトリ（sample-repo など）の Issue は、番号を書かず、内容を 1 文で書く。番号が agents-harness の
  番号と重なるので、番号だけでは取り違える。
- commit のメッセージは履歴の一部で、書き換えない。メッセージの中の番号は直さない。

検査は開発用の下位コマンド `issue-refs`。追跡済みのファイルの、直前が英数字・`_`・`&` でない `#` に 1〜4 桁の数字が
続く形を一覧にし、1 件でもあれば終了コード 1 で止める。`--no-gate` は一覧だけを出す。`docs` と `claims` に足さなかったのは、
この 2 つが派生リポジトリにも届き、そこでは自分の Issue を指す `#` と数字が正当な書き方で、オン / オフの設定が要るため。
開発用の下位コマンドならハーネスのリポジトリでだけ回り、設定が要らない。除外の表（記法の例・判定表の期待値・引用）は、
パスと理由の組でコード（`crates/agents-harness/src/devtools/issue_refs.rs` の `EXCLUDED`）に持つ。設定にしない理由は、除外を広げる口を設定に置くと、
書き手が検査を黙らせる側に倒れやすいため。理由が空の行は単体テストが落とす。

check --harness の docs の lane は `issue-refs` をフラグなしで回す（lane の定義は `crates/agents-harness/src/checks/harness.rs`）。
参照の置き換えは終わっているので、新しい `#` と数字の混入は commit を止める。

# コードのコメントは英語だけで書く

コードのコメントは英語だけで書く。Rust（`//!`・`///`・`//`・行末）・TypeScript・設定（toml・`.gitignore` など）・workflow の
どれも同じ。開発する人だけが読む文も英語にする: TypeScript の試験の名前と失敗のときだけ出る文、Rust の表明が失敗したときの文
（表明の外で組み立てて失敗のときに出す文を含む）・`panic!` と `expect` の文・判定表の項の名前・試験を飛ばすときの知らせ。決定は
[docs/decisions/i18n.md / コードのコメントは英語だけで書く](./decisions/i18n.md#コードのコメントは英語だけで書く) にある。

`check --harness` の docs の lane の工程 `comment-language` が、追跡している Rust・TypeScript・toml・yaml のコメントと、Rust の
表明の類・`panic!` の類・`expect` の類の文の引数に日本語の文があると止める。文の引数の範囲は `comment-language -h` の出力にある。
引いた日本語は、バッククォートか引用符（`"…"`・`“…”`・`「…」`）で囲むと残せる。

この工程が見ないものは、書くときに守る。

- shell と `.gitignore` のコメント。
- 束縛を通して失敗の文になる文字列（判定表の項の名前と、表明の外で組み立てる文）と、試験を飛ばすときの知らせ。位置だけでは、試験の
  入力や期待値と分けられない。
- 文の引数の中で、ほかの呼び出し・配列・ブロックに渡す文字列と、比べる文字列。

コメントに日本語を書いてよいのは、次の 3 つ。

- 日本語の見出しへの参照（`docs/development.md#…` の形）。
- 説明のために引いた日本語の文字列（判定が読む語や、出力の文面など）。
- 言語ごとに届ける対の、日本語の側のファイル（`src/agents_harness/template/` の seed など）。設定の言語が日本語のリポジトリに
  届くもので、英語の版は `src/agents_harness/locales/en/` に在る。

次の日本語は、この決まりで変えない。`msg!` の原文（訳は `src/agents_harness/locales/` が持つ）・試験の入力と期待値（期待値と
比べる文は、失敗の文の形をしていても含む）・`tests/fixtures/` の試験のデータ・設定の値。試験の入力を `panic!` に渡すと上の検査が
止めるので、`std::panic::panic_any` のような文の引数でない形で渡す。

# 人向けの文書は日本語が原文で英語の訳を持つ

人向けの文書（→ [src/agents_harness/docs/documentation.md / 文書の書き方](../src/agents_harness/docs/documentation.md#文書の書き方)）は、
日本語を原文、英語を訳として持つ。決定は
[docs/decisions/i18n.md / 人向けの文書は日本語を原文にし英語の訳を対にする](./decisions/i18n.md#人向けの文書は日本語を原文にし英語の訳を対にする) にある。

- 置き場: リポジトリの入口は `README.md` が英語、`README.ja.md` が日本語。`docs/` の文書は日本語を今の場所に置き、英語を
  `docs/en/<同じ名前>.md` に置く。どの文書も、最初の節で反対の言語の文書を指す。
- 対を持つ文書の一覧の正本は、`crates/agents-harness/src/devtools/translations/human.rs` の `PAIRS`。英語の訳の無い文書は、
  英語の文書から日本語の文書を指し、日本語であることを書く。
- 直す手順: 日本語を直し、英語の同じ節を直して、`src/agents_harness/bin/bootstrap translations` を打ち、
  `docs/en/sections.toml` の差分を同じ commit に入れる。英語の節だけを直したときも打つ。
- 対を足す手順: `PAIRS` に 1 行足し、訳を置き（反対の言語へのリンクを両方の最初の節に書く）、この下位コマンドを打つ。
  訳した文書を指す、ほかの対の英語の側のリンクは訳へ向ける（打つと並ぶ）。`[docs.markup_exempt]` に理由つきで足し、
  このリポジトリの設定の `[docs] search_exclude` が英語の側を外していることを見る（`README.md` と `docs/en/`）。
- `translations --check`（`check --harness` の docs の lane）が commit を止める食い違いは、対の片方が無い・見出しの並びが違う・
  節が対応表の後に変わった・英語の側のリンクの行き先が違う（訳の在る文書は訳とその見出し、無ければ日本語）・反対の言語への
  リンクが無い・打つ・貼るコードブロック（`bash`・`sh`・`toml`・`yaml`・`json`。注釈は違ってよい）が違う・コードブロックに
  言語が無いか、決めた言語でない（出力や図には `text` か `mermaid` を付ける）。
- 生成する部分のある対は、`PAIRS` にその部分を宣言する（`Generated`。`crates/agents-harness/src/devtools/translations/human/generated.rs`）。対応表の
  hash は手で書いた部分だけを持ち、生成する部分の中身は生成の下位コマンドが両方の言語で照らす。
  - `docs/commands.md` は全体が生成物で、英語版は開発用の下位コマンドの節を持たない。`-h` を直したら `commands-doc --write` を打つ。
    下位コマンドを足した・消した（見出しが変わる）ときは、続けて `translations` を打つ。
  - `docs/doctor.md` は各項目の条件の行だけが生成物。条件を直したら `doctor-doc --write` を打つ。手で書いた文を直したときは、
    英語の同じ節も直して `translations` を打つ。
- 訳は意味で書き、日本語の語順をなぞらない。語は `src/agents_harness/locales/en/docs/` の英語に合わせる。

# ファイルとディレクトリは意味空間で分ける（階層的抽象化）

crate の module は意味空間で分けている（[docs/package.md / src/ の中の割り当て](./package.md#src-の中の割り当て)）。
ファイルとディレクトリの縮尺でも、同じ見方を当てる。各層は 1 つ上の層にとっての言語で、下の複雑さを隠した
単純な部品の集まりにする。module の縮尺の決まりは変えない。この節は、module の下のファイルをいつ・どう分けるかを決める。
出どころは別のリポジトリの規則（そのリポジトリの開発の文書の「階層的抽象化」と、その決定の記録）で、Rust に読み替えた。
決定と却下した案は
[docs/decisions/architecture.md / ファイルは 1 つの意味空間だけを持ち、意味空間が 2 つ以上で読み通せない大きさのときだけ親と子に分ける](./decisions/architecture.md#ファイルは-1-つの意味空間だけを持ち意味空間が-2-つ以上で読み通せない大きさのときだけ親と子に分ける)にある。

規則は 4 つの部分でできている。

1. 原則 — 1 ファイルに置くのは 1 つの意味空間だけ。意味空間は「同じ理由で、同じときに変わるもののまとまり」で、
   扱う対象・工程・変更の動機がそろっているかで見る。
2. 合図 — 分けるのは、意味空間が 2 つ以上あり、かつ 1 度に読み通せない大きさのときだけ。片方だけなら分けない。
   意味空間が 1 つの長いファイルは分けず、意味空間が 2 つあっても小さいファイルは分けない。分ける線は、誰が呼ぶかや
   処理の順ではなく、何が一緒に変わるかで引く。大きさの目安の値の正本は下位コマンド `size` の既定（`crates/agents-harness/src/config/defaults.rs`
   の `[size]`）、Rust の数え方の正本は `crates/agents-harness/src/size/rust/count.rs` で、check --harness の rust の lane が回す。目安を超えるファイルは止まる。
   意味空間が 1 つで分けないファイルだけが、理由つきの除外の表（`.config/agent-harness.toml` の `[size.exempt]`）で通る。
   大きさや分ける手間は除外の理由にならない。
3. 形 — 分け先は元の名前の下の `<名前>` と `<名前>/<意味空間>` にする。親は 1 つ上の層に向いた面で、
   まとまりの説明と共通部品だけを持ち、中身そのものは持たない。共通部品に上げてよいのは、2 つ以上の子から使うものか、
   まとまり全体に掛かる不変条件を守るものだけ。子が育ったら、その中でも 1 から 3 を同じように当てる。Rust では次のとおり読み替える。
   - 親は `<名前>.rs` か `<名前>/mod.rs`、子は `<名前>/<意味空間>.rs`。
   - 外へ出す面は、上の層が使う分だけにする。`pub(super)` などで狭め、1 つの子の中だけで効くものは公開しない。
   - 単体テストは、テストする関数のある子へ置く。
   - 再輸出だけの入口は作らない。親から `pub use` で子の名前を出し直さず、呼ぶ側が子を直接名指す。すでにある再輸出は、
     そのファイルを分けるときに、呼ぶ側を子の直接の指定に直して消す。
   - 子が親の共通部品を `super::` で読むことと、親が子を呼ぶことは、どちらもよい。子から親を参照させない規則は採らない。
4. 上限 — 1 関数、または 1 型ごとに 1 ファイルになるところまでは分けない。薄い単位を量産しても、面が増えるだけで
   隠す量は増えない。合図の 2 つがそろっていないのに分けない。

統合テスト（`crates/agents-harness/tests/`）の合図は、2 の「2 つ以上あり、かつ読み通せない大きさ」ではなく、テスト対象の数だけにする
（→ [docs/decisions/architecture.md / 統合テストは、テスト対象が 2 つ以上のときだけ対象ごとのファイルに分ける](./decisions/architecture.md#統合テストはテスト対象が-2-つ以上のときだけ対象ごとのファイルに分ける)）。
テスト対象が 1 つなら、長くても分けない。2 つ以上なら、大きさに関わらず対象ごとに分ける。分けるかどうかは次の手順で決める。

- テスト対象 — テスト関数が確認する src/ の単位。数え方は次のとおり。
  - 数える単位はテスト関数。1 つの関数は 1 つのファイルに置き、分けない。
  - 下位コマンド（hook の下位コマンドを含む）の振る舞いを確認する関数の対象は、その下位コマンド 1 つ。下位コマンドの中の src/ のファイル
    （検査ごとの子など）では数えない。
  - 点検（doctor）の項目を確認する関数の対象は、その項目を実装する src/ の 1 ファイル。1 つのファイルに複数の項目が入っているもの
    （`crates/agents-harness/src/agents/doctor/c/c09_c10.rs`）は、その組を 1 つの対象とする。
  - 1 つの場面で 2 つ以上の対象を一緒に確認する関数（共有の clone で C01〜C06 を回すもの、1 回のホストの起動で H01〜H04 を判定するものなど）は、
    その組を 1 つの対象とする。組ごとのファイルか親のファイルに残し、対象ごとに割らない。割ると、場面と assert の値が変わる。
    1 つの項目だけを確認する関数があれば、その項目のファイルへ分ける。
  - 道具は対象ではない。一時の clone を組む・偽の道具を置く・出力を読む、といった起動の補助は、対象に数えない。
- 対象の数 — ファイルの中の関数が指す対象の種類の数。1 なら分けない。2 以上なら、対象ごとのファイルに分ける。
- 形 — 親は元のパスのまま残す。子は `tests/<名前>/<対象>.rs` に置き、親から `#[path = "<名前>"] mod cases { mod <対象>; … }` で読む
  （`crates/agents-harness/tests/doctor.rs` が見本）。Cargo はテストの実行ファイルを親のファイルだけから作るので、実行ファイルの数も、
  リンクの時間も、`cargo test --test <名前>` の指定も変わらない。変わるのは、テストの完全な名前の頭に module の道が付くことだけで、
  関数の名前・assert の値・場面は変えない。子の名前は、対象の src/ のファイルの名前に合わせる。組（1 つの場面で複数の対象を確認する関数）を子に置くときは、組の対象がどれも src/ のファイルに当たるなら、そのファイルの名前を `_` でつなぐ（`crates/agents-harness/tests/doctor/c01_c06.rs`。src/ の `crates/agents-harness/src/agents/doctor/c/c09_c10.rs` と同じ形）。当たらないなら、組が確認する場面を表す名前にする（`crates/agents-harness/tests/translations/delivered_language.rs`）。
  - 親が持つのは、まとまりの説明（`//!`）と、2 つ以上の子から使う共通の道具だけ。共通の道具が多いときは、子の 1 つ
    `support`（`crates/agents-harness/tests/doctor/support.rs` が見本）にまとめてよい。1 つの子しか使わない道具は、その子へ置く。
  - 子は親の道具を `crate::` か `super::support` で読む。親から子の関数を再輸出しない。
- 道具だけのファイル（`tests/common/`・`tests/doc_tree/`・`tests/guard_table/`・`tests/title_table/` など、それ自体が実行ファイルにならず、
  テスト関数を持たないもの）にはテスト対象が無く、この手順を当てない。2 の意味空間の見方で、道具が別の理由で変わる 2 つ以上のまとまりに
  分かれるなら、そのときに分ける。
- 2 つ以上のテストの実行ファイルが使う道具は、`tests/common/` に 1 つだけ置く。大きく、使う実行ファイルが一部に限られる道具は、道具だけのディレクトリ
  （`tests/<名前>/mod.rs`）にして、使う実行ファイルだけが `mod <名前>;` で読む。ある実行ファイルのテストのディレクトリを、別の実行ファイルが
  `#[path]` で読まない。同じ道具の写しを、ファイルごとに持たない
  （→ [docs/decisions/architecture.md / 統合テストの共通の道具は tests/common/ か道具だけのディレクトリに 1 つだけ置き、別の実行ファイルのディレクトリを読まない](./decisions/architecture.md#統合テストの共通の道具は-testscommon-か道具だけのディレクトリに-1-つだけ置き別の実行ファイルのディレクトリを読まない)）。
