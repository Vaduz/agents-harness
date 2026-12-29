# ハーネスの構造

# package の構成と名前

- 決定 — CLI の名前（バイナリの名前）は harness にする。crate の名前・conf.d の道具の名前（`github:Vaduz/agents-harness`）・
  GitHub のリポジトリの名前は agents-harness のまま変えない。

# ソースと同梱データのディレクトリ

- 決定 — ルートに Cargo の workspace（ルートの Cargo.toml）を置き、バイナリの crate は crates/agents-harness/ に置く。Cargo.lock は
  追跡し、target/ は ignore する。

- 実装の module は crates/agents-harness/src/ の下にあり、判定表は crates/agents-harness/tests/ の統合テストと、crate の
  単体テストである。module の割り当ては [src/ の中の割り当て](./package.md#src-の中の割り当て) にある。
- TypeScript の検査器（code/・deps/）は TS のまま bun で起動する（下の「データの同梱」）。

- 決定 — 届けるデータ（文書・役割文・skill・配線・githooks・bootstrap・届ける一覧と道具の宣言の toml・package.fragment.json・
  TS の検査器）は、バイナリに同梱する（include_dir の crate）。正本は src/agents_harness/ の下に置き、Rust の build がそこを
  読む（2 つの写しを持たない）。

- 置き場を名指すコードは、crates/agents-harness/src/data.rs の `PACKAGE_DIR`・`PACKAGE_PREFIX` と、定数のパスを組む
  macro の 1 か所にまとめた。build.rs と bootstrap（sh）は crate の module を読めないので、同じ値を自分で持つ。文書への参照
  （コードから文書を指す名指しと、文面の参照の印）・書き換えない箇所の表（delivery/rewrite/keeps.rs の `KEEP_SECTIONS`・`KEEP_SPOTS`。文書の
  文面の記録で、置き場とずれると `stale_keeps` が空でなくなり、単体テストの `bundled_docs_rewrite_cleanly` が落ちる）・過去のパスの記録（githooks.rs の
  `PREVIOUS_ENTRY_MARKS`）は、まとめずにそのまま書く。

# TypeScript のチェッカー

- 決定 — TS の検査器（exports・cycles・mocks・deps・size）は、起動するときに同梱の .ts（code/・deps/ と、それらが import する
  _lib/ の .ts）を、バイナリのバージョンごとの cache の置き場（環境変数 XDG_CACHE_HOME の置き場、無ければ HOME の下の .cache の下の
  agents-harness/<バージョン>/）に書き出し、`bun <書き出した入口> <引数>` を exec する（[docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。
  - 中身が違うファイルだけを書き直す（開発用の build はバージョンが同じでも中身が変わる）。一時ファイルから rename するので、並んで
    起動しても壊れない。
  - bun は宣言したバージョン（mise）を先に見て PATH に落とす。無ければ入れ方を出して 127。`--help` は bun を要らず、
    一行説明と、`crates/agents-harness/src/node_checks/help.rs` が持つ検査器の説明を出す。
  - clone のルートの node_modules を `NODE_PATH` の先頭に足して渡す（実測 R-14）。
  - bun は `--no-install` で起動し、typescript を import する検査器（exports・cycles・mocks・size）は起動する前に typescript のバージョンを見る（実測 R-15。[docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。
  - 入口から相対の import をたどった先が全部同梱されていることは、crate の単体テスト（src/node_checks.rs）が見る。doctor の
    C16〜C19 は、検査を実際に回して終了コードで判定する（→ [docs/decisions/doctor.md / doctor は Node の検査を実際に回して終了コードで判定する](./decisions/doctor.md#doctor-は-node-の検査を実際に回して終了コードで判定する)）。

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
  「failed printing to stdout: Broken pipe」で panic する（実測 R-2）。

# 入出力の規則

- CLI の界面は、下位コマンドの名前・フラグ・標準出力と標準エラー出力の文面・終了コードである。hook の入出力は、stdin の JSON・
  stdout の JSON・終了コードである。判定表は実行ファイルを外から見る形（黒箱）で書く。
- 決定 — hook の stdin の JSON と doctor の C04・C11 が読む配線は、serde_json で読めなければ pyjson の読み手で読み直す
  （[docs/decisions/guard.md / hook の入力は serde_json で読めなければ pyjson の読み手で読み直す](./decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す)）。
  読み手は pyjson の `serde_value::loads_value` の 1 か所で、serde_json で読めればその値、読めなければ pyjson の読み手で読み直して
  serde_json の値に変える。
  - 理由 — serde_json は対の無い surrogate の escape（`\ud800`）・NaN・Infinity・`1e400` を拒む。serde_json だけで読み、読めなければ
    判定せずに通すと、command の末尾や別の欄にそれを含む payload で `git add -A` が通る。Node 24 の JSON.stringify は対の無い
    surrogate をこの escape で書く。
  - 読み方 — 対の無い surrogate は U+FFFD にする（deny の理由がその区切りを写すときだけ、`\ud800` と文面が違う）。数は
    serde_json が自分で読んだときと同じ値にし（`-0` だけは整数の 0）、serde_json が持てない数（NaN・±Infinity・f64 の範囲の外）は
    文字列にする。null にすると、真の値が偽になる（`tool_name` が NaN の payload を Bash 以外のツールとして通すが、null なら
    Bash として判定する）。
  - 入れ子の深さ — pyjson の読み手は再帰で読むので、深さの上限を 1,000 にした（sync・check・doctor の読み手にも効く）。上限が
    無いと、debug の build・8 MB のスタックで深さ 10,000 の入れ子を読むと異常終了した（5,000 は読めた）。
  - 変えないもの — 読めない payload を判定せずに通す契約（空の stdin・UTF-8 でないバイト列・BOM は通し、object でない JSON は
    1 で終わる）。
  - 却下した案 — 読めない payload を deny にする案。判定の module の外に止める判定が増え（→
    [hook は止める側と止めない側に分ける / 止める権限は 1 か所に閉じる](../src/agents_harness/docs/hooks.md#止める権限は-1-か所に閉じる)）、
    対の無い surrogate を含むだけの無害なコマンドや空の stdin でも止まり、理由に代わりのコマンドを書けない。
  - 判定表 — crates/agents-harness/tests/hook_guard.rs の `raw_payload_rows`（payload を文字列のまま stdin に渡す。行は
    tests/guard_table の `RAW`）と、pyjson の `serde_value`・`load` の単体テスト（読み方・深さの上限の対）。
