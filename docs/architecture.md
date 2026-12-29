# ハーネスの構造

# package の構成と名前

- 決定 — CLI の名前（バイナリの名前）は harness にする。crate の名前・conf.d の道具の名前（`github:Vaduz/agents-harness`）・
  GitHub のリポジトリの名前は agents-harness のまま変えない。

- 変えないもの — 設定ファイルの名前（`.config/agent-harness.toml`）・環境変数の接頭辞（`AGENT_<名前>` の形）・
  guard の抜け道（`AGENT_GUARD_OK`）。どれも派生リポジトリの持ち物か、ユーザが打つものの中に
  書かれていて、名前を変えると全部の派生リポジトリで書き換えが要る。

# ソースと同梱データのディレクトリ

- 決定 — ルートに Cargo の workspace（ルートの Cargo.toml）を置き、バイナリの crate は crates/agents-harness/ に置く。Cargo.lock は
  追跡し、target/ は ignore する。

- 決定 — 届けるデータ（文書・役割文・skill・配線・githooks・bootstrap・届ける一覧と道具の宣言の toml・package.fragment.json・
  TS の検査器）は、バイナリに同梱する（include_dir の crate）。正本は src/agents_harness/ の下に置き、Rust の build がそこを
  読む（2 つの写しを持たない）。

- 置き場を名指すコードは、crates/agents-harness/src/data.rs の `PACKAGE_DIR`・`PACKAGE_PREFIX` と、定数のパスを組む
  macro の 1 か所にまとめた。build.rs と bootstrap（sh）は crate の module を読めないので、同じ値を自分で持つ。文書への参照
  （コードから文書を指す名指しと、文面の参照の印）・書き換えない箇所の表（delivery/rewrite/keeps.rs の `KEEP_SECTIONS`・`KEEP_SPOTS`。文書の
  文面の記録で、置き場とずれると `stale_keeps` が空でなくなり、単体テストの `bundled_docs_rewrite_cleanly` が落ちる）・過去のパスの記録（githooks.rs の
  `PREVIOUS_ENTRY_MARKS`）は、まとめずにそのまま書く。

- 決定 1 — このリポジトリは src 型にする。package に入るもの（道具と hook・bootstrap・届ける文書・skill・
  役割文・git の hook・台帳の TOML・道具の宣言）は、全部 src/agents_harness/ の下の実体にする。ルート直下には
  package に入らないもの（このリポジトリ自身の文書 docs/・判定表 tests/・設定 .config/ など）
  だけを置く。当初の決定では入口を bin/、届けるものと台帳をルート直下に置く形だったが、ルートに package に
  入るものと入らないものが混ざり、何が package の中身かをルートの一覧から読めないので改めた（ユーザの
  指摘、2026-09-26）。

- crates/agents-harness/Cargo.toml — crate の名前（`agents-harness`）とバージョン。バージョンは Cargo.toml に
  固定で書き（git の tag から導く形は採らない）、tag の名前が `v` とバージョンをつないだものと一致するかを
  リリースの前に検査する（開発用の下位コマンド `release-check <tag>`。tag がまだ無いこと・
  作業ツリーが clean で HEAD が origin の main に在ることも見る。[docs/decisions/release.md / リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない](./decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない)）。
- src/ — package の同梱データと TypeScript の検査器。実行ファイルのコード（hook・guard・点検・検査器・同期の道具）は
  crates/agents-harness/ に在る。crates の中の分け方は
  [道具は検査する対象ごとに分ける](../src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける)の意味空間に従う。
  割り当ては [crate の module の配置](#crate-の-module-の配置)。TypeScript の検査器は src/ に置き、実行ファイルにデータとして
  同梱する。
- src/agents_harness/ の下のデータ — package に入る道具以外のもの（置き場ごとの一覧は
  [crate の module の配置](#crate-の-module-の配置)）。bootstrap 1 本（bin/bootstrap。bin/harness から改名した。中身は
  [docs/distribution.md / bootstrap](./distribution.md#bootstrap)。hook の配線・git の hook・
  npm の scripts が名指すのはこちら）・ハーネスの文書（docs/）・skill と役割文
  （skills/・prompts/）・git の hook（githooks/）・台帳の TOML・道具の宣言（harness-tools.toml）。
- tests/ — TypeScript の単体テスト。実行ファイルには入れない。判定表は crates/agents-harness/tests/ に在る。まとめて回す計画は
  `check --harness` の工程の表（crates/agents-harness/src/checks/harness.rs）が持つ（[サブコマンドの規則](./architecture.md#サブコマンドの規則)の
  開発用の下位コマンド）。
  - ハーネスの文書は派生リポジトリへ届ける（[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）。
  - skill と役割文は、派生リポジトリへ届けるものと、このリポジトリだけのもの（fix-issue と doc-maintenance）が
    同居するので、届けるものは台帳で名指す。
  - 台帳は機能の登録簿（`src/agents_harness/harness-features.toml`）と、派生リポジトリへ届けるものの
    一覧（`src/agents_harness/harness-delivery.toml`）と、テンプレートの seed の単位と過去のバージョンの台帳
    （`src/agents_harness/harness-template.toml`。harness-manifest.toml の seed の一覧を置き換えた）。
  - 道具の宣言（`src/agents_harness/harness-tools.toml`）は派生リポジトリへも届ける。このリポジトリの mise が
    読む置き場 `.config/mise/conf.d/harness-tools.toml` は、その実体への symlink（mise 2026.8.10 が symlink
    越しに読むことを `mise ls --current` で確認した、2026-09-26）。
- docs/ — このリポジトリ自身の決定（この文書）。届けない
  （[docs/development.md / 決定の記録の保存先と 1 件の形式](./development.md#決定の記録の保存先と-1-件の形式)）。package の外なので同梱されない。
- `.config/agent-harness.toml` — このリポジトリ自身の設定。自己検査の値（文書の検査の `[docs]`）もここに
  書く（以前は別のファイルに分けて .config/ に置いていた）。届けないので package の外に在り、
  tmuxp の配置・mise と同じ .config/ に並ぶ。
- ルートに package.json を置かない決まりは変わらない（→
  [言語ガード / ルートに package.json を置かない](../src/agents_harness/docs/languages.md#ルートに-packagejson-を置かない)）。
  TypeScript の単体テストを回す package.json は tests/ の側に置く。

同梱するデータ（bootstrap・届ける文書・skill と役割文・git の hook・台帳の TOML・道具の宣言）は、src/agents_harness/ の下に
実体として置き、build.rs が実行ファイルへ写す（[docs/decisions/architecture.md / 同梱は追跡ファイルだけを build.rs で写す](./decisions/architecture.md#同梱は追跡ファイルだけを-buildrs-で写す)）。
package の外（docs/・tests/・.config/ の下の自己検査の設定）は同梱されない。

- 直接起動するファイル（bin/ の bootstrap・git の hook）は shebang と実行権限を持つ。TypeScript の
  検査器は cli が bun に渡して起動するので、持たない。この決まりを機械で見る点検は今は無い
  （作り直しは別の Issue で扱う）。

package の同梱データの置き場（[ソースと同梱データのディレクトリ](#ソースと同梱データのディレクトリ)）。実体を src/agents_harness/ の下に置き、
実行ファイルが build 時に写して同梱する。

- src/agents_harness/bin/bootstrap — bootstrap。sync が派生リポジトリへ届ける元。
- src/agents_harness/docs/ — ハーネスの文書。このリポジトリ自身の決定（docs/）は入れない。
- src/agents_harness/skills/ — skill。このリポジトリだけの skill も同梱され、どれを届けるかは台帳が決める。
- src/agents_harness/prompts/ — 役割文。
- src/agents_harness/githooks/ — git の hook。
- src/agents_harness/harness-features.toml — 機能の登録簿。点検が在り処を引く。
- src/agents_harness/harness-delivery.toml — 派生リポジトリへ届けるファイルの一覧と、キー単位で混ぜる配線
  （[docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)）。
- src/agents_harness/wiring/ — 派生の形の配線（Claude と Codex）。sync が混ぜる元。
- src/agents_harness/harness-template.toml — テンプレートの seed の単位と、言語ごとにパスごとの過去のバージョンの blob の名前
  （`[history.<言語>]`。[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)。harness-manifest.toml の seed の一覧を置き換えた。言語ごとにした決定は [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。文書の検査と点検が、
  このリポジトリが持たない seed を見分けるためにも読む。
- src/agents_harness/template/ — テンプレートの seed の中身。派生リポジトリでのパスに .seed を付けた名前で置く。seed の訳は
  src/agents_harness/locales/<言語>/template/ の下に同じ名前で置く。
- src/agents_harness/harness-tools.toml — ハーネスが要る CLI の道具の宣言。このリポジトリの mise は
  `.config/mise/conf.d/harness-tools.toml`（この実体への symlink）から読む。注釈が英語の写し
  src/agents_harness/locales/en/harness-tools.toml は、英語の派生リポジトリへ届ける。
- src/agents_harness/locales/ — 出力の文面の訳（言語ごとの messages.toml と、`--help` の説明の help.toml。英語は
  `src/agents_harness/locales/en/` の下）。実行ファイルが同梱して読むだけで、派生リポジトリへは届けない（→
  [設定を埋める / 表示の言語は環境と設定で決める](../src/agents_harness/docs/configuration.md#表示の言語は環境と設定で決める)）。
  届けるファイルの訳（文書・役割文・skill・package.fragment.json・CI の workflow・tmuxp.yaml・harness-tools.toml・git の hook。
  原文と同じ相対パス）と、その節の対応表 sections.toml も
  同じ置き場に置く。訳は、設定の言語が
  その言語の clone で、原文の代わりに原文の届け先へ届く（→
  [文書の書き方 / 訳は原文の節と対で持つ](../src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ)）。

- 2 本の README（hook と道具）はコードの隣に置く。ハーネスの文書からのリンクは docs/ の中だけにする
  決まり（[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）なので、文書からは名前で名指す。

- 機能の登録簿（`src/agents_harness/harness-features.toml`）— 残す。
  - `files` — 機能を成すこのリポジトリのソースのパス（src/・docs/・tests/ など）。
  - `template_files` — 機能が使う、テンプレートが置くファイル。
  - 点検の T12 は、登録簿とこの clone・doctor の項目の食い違いを見る。見る中身の正本は `crates/agents-harness/src/agents/doctor/t/t12.rs` の `check_t12()` の説明。

- `src/agents_harness/` — 派生リポジトリへ届けるファイルの元（bootstrap `src/agents_harness/bin/bootstrap`・ハーネスの文書・
  skill・役割文・git の hook・届けるファイルの一覧）と、実行ファイルが同梱するデータ、TypeScript の検査器（`code/`・`deps/`）を持つ。
  実行ファイルのコードは `crates/agents-harness/` に在る。
- `tests/` — TypeScript の単体テストと、その実行に使う設定。実行ファイルには入らない。判定表は `crates/agents-harness/tests/` に在る。
- `docs/` — このリポジトリ自身の文書。ユーザ向けの文書と、開発の手順（この文書）、package 化の設計（`docs/package.md`）、ハーネスの構造（`docs/architecture.md`）、配布の仕組み（`docs/distribution.md`）、`harness watch` の設計（`docs/watch-design.md`）、
  決定の記録（`docs/decisions/`）、ADR（`docs/adr/`）、まとまった作業の報告（`docs/reports/`）を置く。派生リポジトリへは届けない。
- `.config/` — このリポジトリ自身の設定。自己検査で使う文書の検査の値（`[docs]`）もここにある。

置き場ごとの中身と理由は
[同梱物の置き場 / 置き場ごとの中身](../src/agents_harness/docs/layout.md#置き場ごとの中身)にある。

# crate の module の配置

実行ファイルのコードは `crates/agents-harness/` に在る。module の割り当ては、`crates/agents-harness/src/main.rs` の `mod` の並びと
各 module の冒頭のコメントを正とし、ここには module の一覧を写さない。写すと module を動かす変更のたびに
2 か所を直すことになり、片方が黙って腐る（→
[文書の書き方 / 設定値と一覧は文書に書き写さない](../src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)）。

- 読み手が `cli` だけの module のうち、`tmp_owners` は `skill/` の下に移した（tmp-workspace の skill が名指す道具で、
  skill に同梱していた道具の移し先なので、読み手の意味空間は skill）。`dev` と `node_checks` は crate の直下に残した。
  `dev` は config・pin・delivery・githooks・languages の答えを出す隠しの下位コマンドで、読み手は 1 つの意味空間ではなく
  全部の共有部品の判定表（`tests/lib_*.rs`）。`node_checks` は package 側の TypeScript の検査器（`code`・`deps`）を bun で起動する
  crate 側の起動係で、移す先の `code/` は crate に無い（検査器は package 側に残る）。1 本のために意味空間の
  ディレクトリを足すのは構造の決定なので、小さい整理の範囲では採らなかった。

決めたこと。

- 共有部品（crate の直下）に入れるのは、2 つ以上の意味空間から読まれるものだけ（→
  [同梱物の置き場 / 道具は検査する対象ごとに分ける](../src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける)）。
  例として、設定（`crates/agents-harness/src/config/mod.rs`）は hook とほぼ全部の道具が、git の hook の判定
  （`crates/agents-harness/src/githooks.rs`）は SessionStart の hook と agents の道具（sync・git-hooks・点検）が読む。
  TypeScript の `_lib`（`src/agents_harness/_lib/`）は code と deps が読む。

# module の依存の向き

判断に迷ったもの。

- 点検（doctor）は guard・hookutil を読む。点検は、ほかの意味空間の既定値や判定を
  読んで確認するのが仕事なので、読まれる側を共有部品に動かさず、点検の側の例外として扱う。共有部品の
  基準（2 つ以上の意味空間から読まれるもの）に点検の参照を数えると、hook の本体まで共有部品に入る。
  例外の範囲は guard・hookutil に限らず「点検は、ほかの意味空間の答えを読む側」である。doctor
  （`crates/agents-harness/src/agents/doctor/`）は、b4341e8 の時点で、言語ガード（`languages`）・git の hook の判定（`githooks`）・
  `skill::frontmatter`・`doc` の `common`・`check_markup`・`doc_claims`・`delivery`・`cli::COMMANDS`・`hooks::literals`・
  `i18n::switch` なども読む。読む先の一覧は doctor の `use crate::` が正で、ここには写さない。
- hookutil は hook と点検だけが読むので、上の例外により hooks に置く。
- `msg!` 由来の module の循環は、循環を解く決定（[docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）では解かずに残す。残るのは `config` と `i18n` の循環（config が `msg!` で文面を作り、
  i18n が設定の言語を読む）と `delivery` と `i18n` の循環。後者の i18n 側の辺は crates/agents-harness/src/i18n/refs.rs の

# TypeScript のチェッカー

- 決定 — TS の検査器（exports・cycles・mocks・deps・size）は、起動するときに同梱の .ts（code/・deps/ と、それらが import する
  _lib/ の .ts）を、バイナリのバージョンごとの cache の置き場（環境変数 XDG_CACHE_HOME の置き場、無ければ HOME の下の .cache の下の
  agents-harness/<バージョン>/）に書き出し、`bun <書き出した入口> <引数>` を exec する（[docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。
  - 中身が違うファイルだけを書き直す（開発用の build はバージョンが同じでも中身が変わる）。一時ファイルから rename するので、並んで
    起動しても壊れない。
  - bun は宣言したバージョン（mise）を先に見て PATH に落とす。無ければ入れ方を出して 127。`--help` は bun を要らず、
    一行説明と、`crates/agents-harness/src/node_checks/help.rs` が持つ検査器の説明を出す。
  - clone のルートの node_modules を `NODE_PATH` の先頭に足して渡す（→ [docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。
  - bun は `--no-install` で起動し、typescript を import する検査器（exports・cycles・mocks・size）は起動する前に typescript のバージョンを見る（[docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。
  - 入口から相対の import をたどった先が全部同梱されていることは、crate の単体テスト（src/node_checks.rs）が見る。doctor の
    C16〜C19 は、検査を実際に回して終了コードで判定する（→ [docs/decisions/doctor.md / doctor は Node の検査を実際に回して終了コードで判定する](./decisions/doctor.md#doctor-は-node-の検査を実際に回して終了コードで判定する)）。

- TypeScript の検査器は src/ の下に置き、実行ファイルにデータとして同梱する。単体テスト（`*.test.ts`）と、
  それを回す package.json・bun.lock は tests/ に置く。テストは src/ の下の実体を相対パスで import する。

# サブコマンドの規則

下位コマンドの一覧の正本は `harness --help`（`crates/agents-harness/src/cli.rs` の `COMMANDS`）で、各下位コマンドの使い方・引数・何をするかの正本は `<下位コマンド> -h` の出力である。その写しは
[crates/agents-harness/src/cli.rs](../crates/agents-harness/src/cli.rs) のディスパッチャー（`ported()`）の、下位コマンドごとの行の上のコメントに英語の出力で置き、`help-comments` が
出力との一致を見る（開発用の下位コマンドは `-h` を訳さないので写しを置かない）（→ [docs/decisions/docs-checks.md / 下位コマンドの説明の正本は -h であり、コードのディスパッチャーのコメントに写す](./decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す)）。
人が一覧で読む形は [docs/commands.md / コマンドリファレンス](./commands.md#コマンドリファレンス)で、`commands-doc` が `-h` の出力から生成し、食い違いを止める
（→ [docs/decisions/docs-checks.md / 人が一覧で読むコマンドリファレンスは -h から生成し、食い違いは commands-doc が止める](./decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める)）。

- 使い方の誤り（知らないフラグ・足りない引数・読めない値の形）— 下位コマンドを問わず、何も実行せず何も書かずに終了コード 2 で止める（`start` だけは引数を `tmuxp load` に渡すので例外）。
  1 は指摘・失敗・書き損じと、`sync --check`・`init --dry`・`template apply --check` の「書くものが在る」に使うので、終了コードで区別できる。
  引数が指すものがハーネスの外に無いか使えないとき（init の `--target` の clone が無い、など）は、対象の誤りとして 1 を返す。
  受け付けるフラグの一覧は `crates/agents-harness/src/args/accepted.rs` の 1 つの表に置き、単体テストが `-h` の載せるフラグと照らす（同梱の TypeScript の検査器 4 本の一覧だけは
  `node_checks::flags` にあり、`src/agents_harness/_lib/options.ts` と照らす）。下位コマンドの表の全部が知らないフラグで 2 で止まることは `crates/agents-harness/tests/unknown_flag_all.rs` が見る。決めた理由と却下した案は
  [docs/decisions/architecture.md / 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める](./decisions/architecture.md#読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード-2-で止める)・
  [docs/decisions/architecture.md / 受け付けるフラグの一覧は 1 つの表に置き、-h が載せるフラグと照らす](./decisions/architecture.md#受け付けるフラグの一覧は-1-つの表に置き-h-が載せるフラグと照らす)・
  [docs/decisions/architecture.md / 使い方の誤りの終了コードは 2 にそろえる](./decisions/architecture.md#使い方の誤りの終了コードは-2-にそろえる)・
  [docs/decisions/architecture.md / 全部の下位コマンドの使い方の誤りは 1 つの判定表で 2 を見る](./decisions/architecture.md#全部の下位コマンドの使い方の誤りは-1-つの判定表で-2-を見る)。
- 開発用の下位コマンドは、ハーネスのリポジトリでだけ回す。一覧はユーザ向けの下位コマンドと 1 つに保ち（起動するコマンドは 1 つ
  という決まりを崩さない）、ハーネスのリポジトリの clone でなければ「このリポジトリでだけ回す」と出して
  終わる。見分けは crates/agents-harness/Cargo.toml の `[package] name` で行い、
  package の置き場からは探さない（→ [docs/decisions/devtools.md / 開発用の下位コマンドは、ハーネスのリポジトリでだけ回す](./decisions/devtools.md#開発用の下位コマンドはハーネスのリポジトリでだけ回す)）。
- 決定 — 標準出力が先に閉じた（`| head`）ときは、SIGPIPE を既定の扱いに戻して黙って終わる。Rust の println は既定で
  「failed printing to stdout: Broken pipe」で panic する。

下位コマンドと起動する module の対応は `crates/agents-harness/src/cli.rs` が持つ。

# 入出力の規則

- CLI の界面は、下位コマンドの名前・フラグ・標準出力と標準エラー出力の文面・終了コードである。hook の入出力は、stdin の JSON・
  stdout の JSON・終了コードである。判定表は実行ファイルを外から見る形（黒箱）で書く。
- 決定 — hook の stdin の JSON と doctor の C04・C11 が読む配線は、serde_json で読めなければ pyjson の読み手で読み直す
  （[docs/decisions/guard.md / hook の入力は serde_json で読めなければ pyjson の読み手で読み直す](./decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す)）。
  読み手は pyjson の `serde_value::loads_value` の 1 か所で、serde_json で読めればその値、読めなければ pyjson の読み手で読み直して
  serde_json の値に変える。
- 読めない payload を判定せずに通す契約は変えない（空の stdin・UTF-8 でないバイト列・BOM は通し、object でない JSON は 1 で終わる）。

# ファイルとディレクトリは意味空間で分ける（階層的抽象化）

crate の module は意味空間で分けている（[docs/architecture.md / crate の module の配置](#crate-の-module-の配置)）。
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
