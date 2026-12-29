# ハーネスの構造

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
