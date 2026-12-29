# ハーネスの開発

ハーネス（このリポジトリ agents-harness）そのものを開発するときの手順と決まり。src/agents_harness/ の外の docs/ に在るので、
ハーネスを入れたリポジトリへは届かない。使う側の手順は [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)と
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にある。
実物の Claude と Codex を、ユーザの設定と分けて測る手順は [docs/host-measurement.md / 実物の Claude と Codex を測る](./host-measurement.md#実物の-claude-と-codex-を測る)にある。
Release を作る手順は [docs/release.md / Release の手順](./release.md#release-の手順) にある。
派生リポジトリがハーネスを受け取って起動する仕組みは [docs/distribution.md / 派生リポジトリへの配布](./distribution.md#派生リポジトリへの配布) にある。

# このリポジトリのフックの設定

このリポジトリでも、派生リポジトリと同じ hook と guard が動く。配線は `.claude/settings.json` と `.agents/hooks.json` に
あり、どちらもこのリポジトリの bootstrap を起動し、bootstrap が cargo の build した harness（`target/debug/harness`）を起動する。

ハーネスの道具は、このリポジトリでは bootstrap をパスで呼んで実行する。bootstrap の開発用の分岐が、cargo の build した harness を起動する。このリポジトリには mise の
バージョンの固定を置かないので、名前だけの `harness` は、このリポジトリの中でもユーザの端末に入れた
バージョンを起動する。

```bash
src/agents_harness/bin/bootstrap <下位コマンド>
```

下位コマンドの一覧は `--help` が出し、道具ごとの説明は `<下位コマンド> --help` が出す。

- このリポジトリ自身の配線 — 決定 3 のとおりソースを直接指す。形はホストが symlink と command 越しに読む形の実測（Claude Code 2.1.283・
  codex-cli 0.157.0、2026-09-26。条件と結果は
  [同梱物の置き場 / ホストごとの入口](../src/agents_harness/docs/layout.md#ホストごとの入口)）に合わせて決める。
  - 決定 — skill の実体は package の中（src/agents_harness/skills/）に置き、`.claude/skills` と
    `.agents/skills` をそこへの symlink にする。どちらのホストもルート直下の置き場を自分では読まないので、入口の
    symlink は省けない。2 本とも実測で読まれた。Codex は `.agents/skills` を直接読むので、`.codex/skills` は要らない
    （下の `.codex` の決定の実測）。
  - 決定（Organizer の判断、2026-09-27）— `.codex` は実ディレクトリにし、中に `.agents/hooks.json` への symlink の
    `.codex/hooks.json` を 1 本だけ置く。それまでは `.codex` を `.agents` への symlink にしていたが、その形では
    Codex の sandbox が workspace-write（ユーザの Codex の設定の既定）のとき、道具のコマンドが 1 つも走らなかった。
    - 実測（codex-cli 0.157.1・Linux（WSL2）、2026-09-27。モデルを呼ばない手順だけで測った）— 条件と結果は
      [同梱物の置き場 / ホストごとの入口](../src/agents_harness/docs/layout.md#ホストごとの入口)。要点は 3 つ。
      - workspace-write の sandbox（`codex sandbox -P :workspace`）は、書ける根の中の `.codex` と `.agents` を読み取り
        専用にする。そのどちらかが symlink だと「cannot enforce sandbox read-only path … because it crosses writable
        symlink …」で組めない（出どころは Codex の linux-sandbox/src/bwrap.rs）。手元の codex-cli 0.140.0 から 0.157.1
        までの 12 バージョンが同じだった。
      - 実ディレクトリの `.codex` は、中身が symlink でも組める。
      - Codex が hook の配線として読むのは `.codex/hooks.json` だけで（app-server の hooks/list）、`.agents/hooks.json` は
        直接読まない。key と中身のハッシュは symlink の `.codex` のときと同じなので、与えた信頼はそのまま当たる。
    - 変えないもの — Codex の配線の実体は今までどおり `.agents/hooks.json`（届けるファイル）。変わるのは `.codex` の形だけ。
    - 却下した案 — `.codex/hooks.json` を実ファイルとして届け、`.agents/hooks.json` を届けるのをやめる案。symlink が
      1 本減るが、Codex の配線の置き場を変えることになり、直す範囲が広い。今のまま sandbox の種類を文書で縛る案は、
      Codex の既定の sandbox で guard も道具も走らないので採らない。
  - 決定 — Claude の hook は `.claude/settings.json` の command から package の中の bootstrap
    （src/agents_harness/bin/bootstrap）に `hook <名前>` を付けて
    起動し、bootstrap は cargo が build した harness（target/debug/harness）を起動する。`.claude/hooks` の symlink は置かない（Claude Code は読まず、
    hook は command のパスから起動される）。
  - 決定 — Codex の hook の配線は `.agents/hooks.json`（`.codex/hooks.json` の symlink 越しに読まれる）に置き、
    command は Claude と同じく bin/ の bootstrap を起動する。
  - 実測（Claude Code 2.1.283・codex-cli 0.157.0、2026-09-26。この配線を持つ新しい clone で
    `uv sync --python /usr/bin/python3` の後に測った）— Claude は、プロジェクトの設定（`--setting-sources project`）
    から読んだ当時の入口の command で、SessionStart の 3 本・UserPromptSubmit・PreToolUse の guard（`git add -A` を
    deny）・Stop が起き、skill は 5 本が一覧に出た。観察の仕方は [docs/decisions/hooks.md / ホストは symlink と command 越しにソースを読む（実測）](./decisions/hooks.md#ホストは-symlink-と-command-越しにソースを読む実測) の実測と同じ（非対話のセッションの `init` の
    行と hook の応答の行）。Codex は、モデルを呼ばない `codex debug prompt-input` で、skill の根が
    skills/ の実パスの 1 つになり、5 本が出た（`.agents/skills` と `.codex/skills` は同じ実体を指す）。
    実体を package の中へ移した後も、同じ観察で hook が全部起き、skill が 5 本出た。Codex の skill の根は
    src/agents_harness/skills の実パスの 1 つになった（2026-09-26、同じバージョン）。
  - 実測（ユーザ、2026-09-27。codex-cli 0.157.0・model gpt-6-astra。agents-harness の main を新しく clone して
    `uv sync --python /usr/bin/python3` した clone で、配線は `.agents/hooks.json` を `.codex` 越しに読む形、command は
    当時の入口の `hook guard agent=codex`）— 対話の `codex` に `git add -A` を頼むと「Blocked by hook」で止まり、理由は
    guard の deny の文面そのままだった。その後、ユーザの Codex の設定（ホームディレクトリの .codex/config.toml）の
    `[hooks.state]` に、この clone の `.codex/hooks.json:pre_tool_use:0:0` のキー（値は trusted_hash と enabled の 2 つ）が
    増えた。
    その前に同じ clone で回した非対話の `codex exec -s workspace-write` では、hook は 1 つも起きず `git add -A` は
    exit 0 で通り、信頼の問い合わせも記録の追加も無かった。
  - 決着 — 信頼を与えた clone では、この配線で guard が起き、deny が Codex に効く。Codex は hook の
    信頼を配線ファイルのパスと内容のハッシュで記録するので、配線の中身が変われば信頼し直すことになる。
    非対話の `exec` は信頼の無い hook を問い合わせずに走らせないので、信頼を与えていない clone で Codex を
    非対話で使うと guard は効かない。信頼を与えた後の `exec` が hook を起動するかは測っていない。

# 環境

clone したら、harness を build してから git の hook を向ける（最初の `mise install` は toolchain を取るためにネットワークが要る）。
開発用の環境は mise の rust（.config/mise/conf.d/rust-dev.toml）だけである。

```bash
mise install
mise exec -- cargo build
src/agents_harness/bin/bootstrap git-hooks
```

harness の crate（[docs/package.md / Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）は `crates/agents-harness/` にあり、
ルートの `Cargo.toml` が workspace。toolchain（rust と 3 つの target・zig・cargo-zigbuild）は、このリポジトリだけの
mise の宣言 `.config/mise/conf.d/rust-dev.toml` が持ち、`mise install` で入る（rust は rustup ごと mise の既定の置き場
`~/.cargo` と `~/.rustup` に入る。シェルの設定ファイルは書かない）。build と判定表は cargo で実行する。

rust の宣言は、`check --harness` の rust-fmt と rust-clippy の工程が呼ぶ rustfmt と clippy を component として持つ
（`profile = "minimal"` に `components = "rustfmt,clippy,llvm-tools"` を足す形。llvm-tools は `harness coverage` が呼ぶ cargo-llvm-cov が使う。→ [docs/decisions/devtools.md / Rust の道具の component は mise の宣言に持たせ、CI の step に足さない](./decisions/devtools.md#rust-の道具の-component-は-mise-の宣言に持たせci-の-step-に足さない)）。

```bash
mise install
mise exec -- cargo build
mise exec -- cargo test
```

cargo は mise が固定したバージョンで回す（`mise exec -- cargo ...`。`check --harness` と bootstrap はそうしている）。mise を通さない cargo は、rustup の既定の toolchain などの別のバージョンで回り、
build.rs の出力の置き場の形が違う（置き場の形の違いと理由は、[docs/decisions/release.md / Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする](./decisions/release.md#release-の資産はbuild-の置き場cargo-の置き場macos-の-uuid-に依らず同じバイト列にする)の追補「cargo 1.100.0 の置き方」）。

# 開発用のビルドと bootstrap

工程の一覧は Rust の表（`crates/agents-harness/src/checks/harness.rs`）が持つ。「環境」の `mise install` と `mise exec -- cargo build` は harness
（`target/debug/harness`）を作る。bootstrap
（`src/agents_harness/bin/bootstrap`）は、このリポジトリではこの harness を起動する。CLI の呼び出しとセッションの頭
（`hook session-start-tools`）では、Rust のソースや同梱するデータが実行ファイルより新しければ先に build し直すので、
ソースを直した後に手で build しなくてもよい。ほかの hook は build せず、そのときの実行ファイルを起動する（ソースを
直した直後の hook は古い実行ファイルで動く）。実行ファイルが無いと guard が止まるので、
`src/agents_harness/bin/bootstrap install` を実行する（guard はこのコマンドと `mise exec -- cargo build` を通す）。bootstrap が
build してから install を起動し、install は `bootstrap git-hooks` と同じ条件で git の hook を向ける（セッションの頭で build が無く
向かなかった clone でも、そのセッションの commit が自己検査を通る。→ [docs/decisions/checks.md / ハーネスのリポジトリでは bootstrap install が build してから hooksPath を向ける](./decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける)）。手で `mise exec -- cargo build` を打ったときは向かない
ので、`src/agents_harness/bin/bootstrap git-hooks` を打つ（doctor の C12 も同じ手順を出す）。`git-hooks` は、追跡している hook（`src/agents_harness/githooks/`）を
core.hooksPath に向ける。この hook は、このリポジトリではハーネスの自己検査（`check --harness`）を起動する。

同梱したデータ（届けるファイルの元。正本は `src/agents_harness/` の下）の一覧は、`--help` の表に出ない開発用の
下位コマンドで確認する。パスと sha256 を `sha256sum` と同じ形で並べる。同梱するのは git が追跡しているファイルだけである（→ [docs/decisions/devtools.md / 同梱ファイルの変更は git の index も見て build を回し直す](./decisions/devtools.md#同梱ファイルの変更は-git-の-index-も見て-build-を回し直す)）。bootstrap が build し直すかはファイルの時刻だけで決めるので、
git add だけをした直後に bootstrap 越しに起動する実行ファイルは、そのファイルを同梱していないことがある。同梱の中身を
読む下位コマンドを確認するときは、先に `mise exec -- cargo build` を打つ。

```bash
target/debug/harness __bundled
```

cargo も bootstrap も、build し直すかをファイルの時刻だけで決める。このため、時計が戻されるマシンでは、build.rs を起動した直後に
書いたファイルの時刻が build より前になり、どちらも書き直しを見落として同梱が古いまま残る（→ [docs/decisions/devtools.md / 生成物を書き直したら時刻が build より前に戻らないよう進める](./decisions/devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める)）。build の直後に
同梱する置き場へ書く開発用の下位コマンド（`template-ledger` の台帳と、`translations` の対応表）は、書いたファイルの時刻が
build.rs を起動した時刻と実行ファイルの時刻の遅いほう以下なら、その 1 秒後に進める。それ以外の書き込みの直後に、同梱の中身を
読む判定表が作業ツリーと合わない中身で落ちたときは、書いたファイルを `touch` してから build し直す。

bootstrap の開発用の分岐（このリポジトリ）の決定は次のとおり。

- 決定 — cargo が build した `target/debug/harness`。bootstrap の開発用の分岐が起動するので、git の hook と配線は
  派生リポジトリと同じファイル（パスが違うだけ）を使う。自己検査は `src/agents_harness/bin/bootstrap check --harness`。
  工程の一覧は Rust の表が持つ。
- 決定 — 古い実行ファイルを起動しない形。hook のたびに cargo build は挟まない。CLI の呼び出し（git の
  pre-commit の `check hook` を含む）と `hook session-start-tools`（セッションの頭。timeout 600 秒）でだけ、build の入力（crates/・
  src/agents_harness/・Cargo.toml・Cargo.lock の通常のファイル）に実行ファイルより新しいものが在るか、
  実行ファイルが無ければ、clone で `mise exec -- cargo build --quiet` を起動してから exec する。build の間は git の環境変数
  （GIT_DIR・GIT_INDEX_FILE・GIT_WORK_TREE）を外す（pre-commit の一時 index を build.rs の `git ls-files` に読ませない）。ほかの hook
  （guard の timeout は 10 秒）は build せず、古くても今の実行ファイルを起動する。build が失敗したら、CLI は直し方を出して 1 で
  終わり（commit も止まる）、session-start-tools は知らせて今の実行ファイルで続ける。実行ファイルが無い hook は止める側に倒し、
  guard は導入のコマンド（`src/agents_harness/bin/bootstrap install`）と `mise exec -- cargo build` と `cargo build` と
  先頭の `AGENT_GUARD_OK=1` だけを通す。toolchain は rust の lane と同じ mise の宣言（`.config/mise/conf.d/rust-dev.toml`）。
  mise が無いか build が失敗したときの直し方は、`bootstrap install`（build してから core.hooksPath を向ける）。
- 決定 — このリポジトリの中では、人とセッションも bootstrap をパスで呼び、`src/agents_harness/bin/bootstrap <サブコマンド>` を
  打つ（Organizer の判断、2026-09-30）。bootstrap の開発用の分岐が cargo の build した harness を起動する。mise の固定を置かないので、名前だけの `harness` は clone の中でもユーザの
  グローバルのバージョンを起動する（入れていなければ見つからない）。役割文と届ける文書は派生リポジトリの形（`harness`）で書き、
  このリポジトリでの読み替えは
  [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)に書く。

- 決定 — ハーネスのリポジトリでも、build が無く止まったときの導入のコマンドを bootstrap の `install` にし、`install` が
  core.hooksPath を向ける（Organizer の判断、2026-10-04。v1.3.0 の見込み）。
  - 起きたこと — 新しい clone の最初のセッションで build できない（mise が無い・cargo build が失敗する）と、
    `session-start-tools` は 1 行出して 0 で終わり、core.hooksPath は向かない。その後セッションの途中で
    `mise exec -- cargo build` が通っても、向ける処理（`session-start-tools` の最初と `install`）はそのセッションでは走らず、
    ハーネスのリポジトリの `install` は向けもしなかった（上の、セッションの途中で導入が通った clone の決定の残課題）。doctor は C12 を fail にするが、git の hook が無いので
    そのセッションの commit は自己検査を通らずに成立する。
  - 形 — bootstrap の開発用の分岐の直し方（build が失敗したときと、起動できないときの CLI・guard の deny・ほかの hook の文面）を
    `src/agents_harness/bin/bootstrap install`（clone のルートからの絶対パス）にし、guard が通す形に、そのルート相対・`./` 付き・
    絶対パスの 3 形を足す。文書が案内する `mise exec -- cargo build` と `cargo build` は残す。bootstrap は CLI の呼び出し
    （`install` を含む）で、実行ファイルが無いか古ければ先に build するので、`install` を 1 回打てば build と向ける操作が両方
    済む。harness の `install` は、ハーネスのリポジトリでは導入とテンプレートを今と同じく行わず、`githooks::ensure` だけを
    呼ぶ（上の決定の派生リポジトリの形と同じ経路で、判定は crates/agents-harness/src/githooks.rs の 1 か所のまま）。
    `permissions.allow` には `src/agents_harness/bin/bootstrap install` の規則が既にあり、足さない。手で
    `mise exec -- cargo build` を打った場合はこの経路に乗らないので、doctor の C12 の案内が受け皿になる。C12 の案内は、
    ハーネスのリポジトリの形でも派生リポジトリの形でも、名前だけの harness ではなくその clone の bootstrap のパス
    （`githooks::entry`）で組む（同じ関数の Skip の枝の `steps_for` にそろえる。ハーネスのリポジトリでは、名前だけの harness は
    この clone の build ではなくユーザの端末に入れたバージョンを起動する）。bootstrap の文面が変わるので、バージョンはマイナーにする。
  - 却下した案 — bootstrap の sh が自分の build の直後に向ける案。bootstrap を通る build（CLI と `session-start-tools`）しか
    拾えず、guard と文書が案内する手打ちの cargo build を拾えない。また判定を sh に写すか、`git-hooks` の出力を sh で振り分ける
    ことになり、判定が 2 か所になる。
  - 判定表 — crates/agents-harness/tests/bootstrap.rs。実行ファイルの無いハーネスのリポジトリの形の clone で、bootstrap の
    `install` が build してから core.hooksPath を向ける例と、`.git/hooks` にほかの hook が在る clone で向けない例（外すと同じ clone で
    向く）の対。止まったときに guard が導入のコマンドの 3 形と cargo build の 2 形を通し、後ろに別のコマンドを続けた形は止める
    組。C12 の案内の値は crates/agents-harness/tests/doctor.rs が両方の形で見る。
  - 実測（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）— origin/main の deffd0b の新しい clone を作った。
    HOME を空のディレクトリにし、PATH を /usr/bin と /bin だけにして `session-start-tools` を起動すると、build できない旨と
    直し方を出して 0 で終わり、core.hooksPath は付かなかった。前の形では、その後に `mise exec -- cargo build` が通っても
    core.hooksPath は付かず、`install` は導入しない旨の 1 行だけを出して 0 で終わり、doctor は fail 1（C12）だった。この変更を
    当てた同じ clone では、mise の無い環境の guard が `git status` と `src/agents_harness/bin/bootstrap install && git add -A` を
    deny にし、導入のコマンドの 3 形と cargo build の 2 形を通した。実行ファイルを消してから mise の在る環境で
    `src/agents_harness/bin/bootstrap install` を打つと、build してから core.hooksPath を `src/agents_harness/githooks` に向けて
    1.5 秒で 0 で終わり（依存の build は target に残した状態）、doctor は fail 0 になった。2 回目の `install` は build も向け直しも
    しなかった。

# commit 前のチェック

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

TypeScript の検査器の判定表（`tests/` の下の `*.test.ts`）は、lint の lane の `ts-unit` の工程が実行する。依存は
`cd tests && bun install` で入れる（ネットワークが要る。入れ方と、ルートの `node_modules` を symlink にする理由は
[src/agents_harness/README.md / 単体テストの回し方](../src/agents_harness/README.md#単体テストの回し方)）。入れていない clone では、この工程は
回さずに 1 行出して通る（→ [docs/decisions/languages.md / TypeScript の判定表は tests/ に置き ts-unit の工程で回す](./decisions/languages.md#typescript-の判定表は-tests-に置き-ts-unit-の工程で回す)）。

doctor はこのリポジトリでも、ハーネスのリポジトリの形として点検する。`check --harness` の doctor の工程は、fail が
0 であることを commit 前に見る。どの機能をどの検査が守っているかの一覧は、`src/agents_harness/harness-features.toml`
と doctor の出力が正本。

`cargo build` の実行ファイルは `target/debug/harness`（CLI の名前は harness。→ [docs/decisions/architecture.md / CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）](./decisions/architecture.md#cli-の名前は-harness-にするpackage-名confd-の名前は-agents-harness-のまま)）。判定表は `crates/agents-harness/tests/` にあり、
build した実行ファイルを起動して出力・終了コード・clone の変化で見る。共通の部品（閉じた mise と派生の clone の組み方）は
`crates/agents-harness/tests/common/mod.rs` にある。判定表が build した実行ファイルを置くときは、common の
`built::link_built`（ハードリンク。`ClosedMise::install` が使う）で置き、置いたファイルは書き込みのために開かず、時刻と権限も変えない。ほかの実行ファイルを置くときは、自分のプロセスで書かずに common の
`copy_exec` か `write_exec`（単体テストでは `process::test_exec`）で子プロセスに書かせる（理由の全文は `copy_exec` のコメント。→ [docs/decisions/devtools.md / 判定表が置く実行ファイルは子プロセスに書かせる](./decisions/devtools.md#判定表が置く実行ファイルは子プロセスに書かせる)）。
`check --harness` の rust の lane は、workspace の全部のテストを 1 つの工程で回し、テストの実行ファイルを 8 個ずつ同時に起動する
（工程は、計測の道具が在るマシンでは `rust-coverage`、無いマシンでは `rust-test`。→ [docs/decisions/languages.md / check --harness のテストは実行ファイルを 8 個ずつ同時に回す](./decisions/languages.md#check---harness-のテストは実行ファイルを-8-個ずつ同時に回す)）。
判定表を足しても、工程の一覧は直さない。lane のテストの後の整形と clippy の工程は `cargo fmt --check`
（Rust のソースの整形。ルートの `rustfmt.toml`）と `cargo clippy --all-targets -- -D warnings`（warning も落とす）。clippy の既定ではない lint は
`crates/agents-harness/Cargo.toml` の `[lints.clippy]` に在る（一覧はそこが正本。→ [docs/decisions/checks.md / clippy の pedantic の 11 種類の lint は Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-の-11-種類の-lint-は-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の pedantic のうち件数の少ない 16 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数の少ない-16-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の pedantic のうち件数が 6〜20 件の 5 種類の lint も Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-pedantic-のうち件数が-620-件の-5-種類の-lint-も-cargotoml-の-lintsclippy-に置く)・[docs/decisions/checks.md / clippy の cognitive_complexity は閾値 25 でテストを含めて Cargo.toml の [lints.clippy] に置く](./decisions/checks.md#clippy-の-cognitive_complexity-は閾値-25-でテストを含めて-cargotoml-の-lintsclippy-に置く)）。
整形の違いが在れば落ちるので、commit の前に `mise exec -- cargo fmt` を実行する。mise が無いマシンでは、rust の lane は
実行していないと出して通る。

このリポジトリの CI ではテストを実行しない（→ [docs/release.md / CI](./release.md#ci)）。

# 派生リポジトリの形での確認

`check-derived` は、空の git の clone にこのリポジトリから作った実行ファイルで init して、同梱したテンプレートの seed を
当てた clone を、派生リポジトリの 1 回目として組み、check と doctor と、seed の docs/harness/overview.md の手順どおりの Node の 1 回目を
実行する（→ [docs/decisions/template.md / check-derived は同梱した seed を空の clone に当てて組む](./decisions/template.md#check-derived-は同梱した-seed-を空の-clone-に当てて組む)）。bun とネットワークが要るので commit 前には実行せず、
手元で ja の clone（引数なし）と en の clone（`--language en`。→ [docs/decisions/devtools.md / check-derived は言語ごとに空の clone を組んで確認する](./decisions/devtools.md#check-derived-は言語ごとに空の-clone-を組んで確認する)）で 1 回ずつ実行する。
実行する人と時期は、下に書く。詳しくは道具の README の「派生リポジトリで通るかを見る」。

`check-derived` は、次のとおり手元で実行する。ja と en の 2 回（`bootstrap check-derived` と
`bootstrap check-derived --language en`）で、どちらも終了コード 0 で終わることを見る。

- seed（`src/agents_harness/template/`）・init・sync・template の実装を変えた Worker は、完了報告の前に実行し、結果を報告に書く。
- Organizer は、バージョンの tag を打つ前に実行する。

# seed と訳を直す

seed の置き場と単位は [docs/distribution.md / seed](./distribution.md#seed)、ユーザが打つ手順は
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にある。

seed か seed の訳を直したら、git add してから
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

# workflow の action の SHA を上げる

ハーネスが届ける CI の workflow（`src/agents_harness/ci/harness-checks.yml` と、その訳 `src/agents_harness/locales/en/ci/harness-checks.yml`）は、
`uses:` の action を 40 桁の commit の SHA で固定し、行の後ろの注釈に取った tag を書く（`# v7.0.1`）。派生リポジトリの Dependabot は
この workflow を更新しない（version updates の seed を外した）ので、SHA はこのリポジトリの側で上げる。決定の理由は
[docs/decisions/delivery.md / ハーネスが届ける workflow の action は commit の SHA で固定し tag を注釈で添える](./decisions/delivery.md#ハーネスが届ける-workflow-の-action-は-commit-の-sha-で固定し-tag-を注釈で添える)にある。
SHA が tag 以外の形に戻っていないことは、`check --harness` のテストの工程の判定表 `crates/agents-harness/tests/ci_action_pins.rs` が止める。

見る時期は次の 3 つ。

- Organizer が tag を打つ前（[docs/release.md / tag の前のチェック](./release.md#tag-の前のチェック) の `release-check` の前）。毎回見る。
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

# バージョンアップする人がすることは PR の本文に書く

バージョンアップする人に何かを求める変更（操作が要る、ふるまいが変わって見える）の PR は、本文に `## After upgrading` の節を
持たせ、何が見えるかと何をするかを、GitHub に書く文の言語（このリポジトリは英語）で書く。変更を作った人が書き、PR のレビューで一緒に見る。merge の commit の本文は PR の本文なので、
Release の手順が前の tag からの commit の本文を集め、Release の本文に入れる（→ [docs/release.md / 公開する](./release.md#公開する)）。`docs/upgrade.md`
には、バージョンごとの知らせを書かない（→ [docs/decisions/release.md / バージョンアップする人への知らせは Release の本文に置く](./decisions/release.md#バージョンアップする人への知らせは-release-の本文に置く)）。

# 公開してはいけない名前の一覧

非公開のリポジトリの名前などを、`${XDG_CONFIG_HOME:-~/.config}/agents-harness/private-names` に 1 行に 1 つ書く（`#` で始まる行は
注記）。リポジトリに置くと、防ぎたい名前そのものを公開するので、clone の外に置き、持ち主が足し引きする。照らし方は
`src/agents_harness/bin/bootstrap private-names -h`（→
[公開しない名前の一覧はリポジトリの外に置いて照らす](./decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす)）。

同じ一覧を、設定 `[guard] private_names = true` のリポジトリでは、GitHub へ送る文を確認する guard と、commit と push を確認する
git の hook も使う（→
[公開しない名前を含む gh の書き込みは実行の前に止める](./decisions/guard.md#公開しない名前を含む-gh-の書き込みは実行の前に止める)・
[公開しない名前とアドレスは commit の時と push の前に git の hook が止める](./decisions/checks.md#公開しない名前とアドレスは-commit-の時と-push-の前に-git-の-hook-が止める)）。

# 決定の記録の保存先と 1 件の形式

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
続く形を一覧にし、1 件でもあれば終了コード 1 で止める。`--no-gate` は一覧だけを出す。除外の表（記法の例・判定表の期待値・引用）は、
パスと理由の組でコード（`crates/agents-harness/src/devtools/issue_refs.rs` の `EXCLUDED`）に持つ。理由が空の行は単体テストが落とす。
`docs` と `claims` に足さずに開発用の下位コマンドにした理由と、除外をコードに持つ理由は
[docs/decisions/docs-checks.md / Issue 番号の検査は開発用の下位コマンドにし、除外の一覧はコードに持つ](./decisions/docs-checks.md#issue-番号の検査は開発用の下位コマンドにし除外の一覧はコードに持つ)にある。

check --harness の docs の lane は `issue-refs` をフラグなしで回す（lane の定義は `crates/agents-harness/src/checks/harness.rs`）。
新しい `#` と数字の混入は commit を止める。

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

# このリポジトリの配置

- `src/agents_harness/` — 派生リポジトリへ届けるファイルの元（bootstrap `src/agents_harness/bin/bootstrap`・ハーネスの文書・
  skill・役割文・git の hook・届けるファイルの一覧）と、実行ファイルが同梱するデータ、TypeScript の検査器（`code/`・`deps/`）を持つ。
  実行ファイルのコードは `crates/agents-harness/` に在る。
- `tests/` — TypeScript の単体テストと、その実行に使う設定。実行ファイルには入らない。判定表は `crates/agents-harness/tests/` に在る。
- `docs/` — このリポジトリ自身の文書。ユーザ向けの文書と、開発の手順（この文書）、package 化の設計（`docs/package.md`）、配布の仕組み（`docs/distribution.md`）、
  決定の記録（`docs/decisions/`）、ADR（`docs/adr/`）、まとまった作業の報告（`docs/reports/`）を置く。派生リポジトリへは届けない。
  報告は、作業の日付をファイル名の先頭に付け、その時点の実測を残すもので、後から書き換えない
  （例: [リファクタリングとテストの高速化の報告（2026-12-27）](./reports/2026-12-27-refactoring-and-test-speed.md#リファクタリングとテストの高速化の報告2026-12-27)）。
- `.config/` — このリポジトリ自身の設定。自己検査で使う文書の検査の値（`[docs]`）もここにある。

置き場ごとの中身と理由は
[同梱物の置き場 / 置き場ごとの中身](../src/agents_harness/docs/layout.md#置き場ごとの中身)にある。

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
