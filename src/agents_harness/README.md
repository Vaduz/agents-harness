# src/agents_harness — 同梱するファイル

ハーネスの実行ファイル（`harness`）が同梱するもの（package）の実体を置くディレクトリ。実行ファイルのコードは
`crates/agents-harness/` にある。派生リポジトリの `scripts/` は派生リポジトリが管理するファイルで、ハーネスは変更しない。

- ディレクトリごとの中身: [docs/architecture.md / ソースと同梱データのディレクトリ](../../docs/architecture.md#ソースと同梱データのディレクトリ)。
- TypeScript のチェッカーのテスト: [docs/development.md / TypeScript のテストと doctor](../../docs/development.md#typescript-のテストと-doctor)。
- 派生リポジトリの形での確認: [docs/development.md / 派生リポジトリの形での確認](../../docs/development.md#派生リポジトリの形での確認)。
- TypeScript のチェッカーから git を起動するときは、`src/agents_harness/_lib/git.ts` を使う。
