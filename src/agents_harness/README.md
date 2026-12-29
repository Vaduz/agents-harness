# src/agents_harness — エージェントの道具

ハーネスの実行ファイル（`harness`）が build のときに取り込んで同梱するもの（package）の置き場（→
[同梱物の置き場 / 置き場ごとの中身](docs/layout.md#置き場ごとの中身)）。実行ファイルのコードはここには無く、
同じリポジトリの `crates/agents-harness/src/` に在る（Rust の crate）。派生リポジトリの `scripts/` は派生リポジトリの
持ち物で、ここは触らない。

# 意味空間で分ける

置き場は「何を見るか」で分ける（→ [同梱物の置き場 / 道具は検査する対象ごとに分ける](docs/layout.md#道具は検査する対象ごとに分ける)）。
Rust のコードも同じ考え方で分けてある（`crates/agents-harness/src/` の `agents/`・`doc/`・`skill/`・`lint/`・`hooks/` など。
module の一覧は `crates/agents-harness/src/main.rs` の `mod` の並びが正）。
ここに在るのは次のもの。

- `docs/`・`skills/`・`prompts/` — ハーネスの文書・skill・役割文。派生リポジトリへ届ける（一覧は
  `src/agents_harness/harness-delivery.toml`）。
- `bin/` — bootstrap（POSIX の sh）。派生リポジトリへ `.agents/harness/bin/` の下に届く。
- `githooks/` — git の hook。clone ごとの設定（core.hooksPath）でここを指す。
- `wiring/` — ホストの hook の配線。sync が派生リポジトリの設定に混ぜる。
- `template/` — テンプレートの seed の中身（派生リポジトリでのパスに `.seed` を付けた名前）。sync は届けない。
- `hooks/` — hook の README。hook の本体は `crates/agents-harness/src/hooks/` に在る。
- `code/`・`deps/` — Node / TypeScript の検査器（下の「Node / TypeScript の検査器」）。`_lib/` はその 2 つが共有する
  部品で、`src/agents_harness/_lib/git.ts`（git の起動）と `src/agents_harness/_lib/options.ts`（引数の解析）と
  `src/agents_harness/_lib/lang.ts`（表示の言語。実行ファイルが決めた言語を `AGENTS_HARNESS_LANG` で受け取る）。
- 台帳 — `src/agents_harness/harness-features.toml`（機能の登録簿）・`src/agents_harness/harness-delivery.toml`
  （届けるファイルの一覧）・`src/agents_harness/harness-template.toml`（テンプレートの seed の単位と過去のバージョンの台帳）・
  `src/agents_harness/harness-tools.toml`（ハーネスが要る CLI の道具の宣言）。
- `src/agents_harness/package.fragment.json` — 派生リポジトリのルートの `package.json` に足す断片。
- `locales/` — 訳（英語は `src/agents_harness/locales/en/` の下）。出力の文面の訳（言語ごとの messages.toml と、`--help` の
  説明の help.toml）と、節の対応表 sections.toml は、実行ファイルが同梱して読むだけで、派生リポジトリへは届けない。
  届ける文書・役割文・skill・package.fragment.json の訳と seed の訳も置き、設定の言語がその言語の clone では原文の代わりに届く。

git を起動するときは `src/agents_harness/_lib/git.ts` を通す。素の spawn は `GIT_*` を継承し、
git hook から走ると cwd ではなく環境変数の指すリポジトリを見る。

# Node / TypeScript の検査器

未使用の値 export・親子の循環参照・無効になった mock・宣言していない依存を見る
（`code/` と `deps/`）。実行ファイルの下位コマンド（`harness exports` など）が bun で起動する。
対象リポジトリに Node が無ければ動かない（→ [言語ガードとツール](docs/languages.md#言語ガードとツール)）。
言語ガードの判定は `crates/agents-harness/src/languages/node.rs` の 1 か所にあり、doctor も hook も同じ判定を使う。
対象外のときは doctor が `skipped`（`-v` で理由つきで出す）、設定で無効にしたときは `disabled` と報告し、どちらも終了コードを 1 にしない。

導入の手順（届けた断片 `src/agents_harness/package.fragment.json` の `scripts` と `devDependencies` を
ルートの package.json に足して install する）は、`harness init` が置く README（同梱した seed）にある。

# 検査器と doctor の項目

固有の値（層の名前・対象のディレクトリ）はコマンドライン引数へ逃がしてある。
検査器自身は設定ファイルを読まない（言語をまたぐ設定の読み手を 2 つ持たないため）。引数は、派生リポジトリが
`.config/agent-harness.toml` の `[node.commands]` にコマンドとして登録し、実行ファイルがそのコマンドを回す
（→ [言語ガードとツール / Node のチェックにコマンドを登録する](docs/languages.md#node-のチェックにコマンドを登録する)）。

- `src/agents_harness/code/check-exports.ts` — doctor の C16。判定は `src/agents_harness/code/exportGraph.ts`、走査は `src/agents_harness/code/repoScan.ts`。
- `src/agents_harness/code/check-cycles.ts` — doctor の C17。判定は `src/agents_harness/code/moduleCycles.ts`。
- `src/agents_harness/code/check-mocks.ts` — doctor の C18。判定は `src/agents_harness/code/mockTargets.ts`。
- `src/agents_harness/deps/check-deps.ts` — doctor の C19。判定は `src/agents_harness/deps/phantomDeps.ts`。

判定の純粋ロジックは同じディレクトリの `*.ts`、その単体テストは `tests/` の下の同じ並びの `*.test.ts`。

# 引数

```
--roots a,b 走査するディレクトリ（既定: 追跡ファイル全部）
--next-dirs web,admin Next.js のアプリの置き場（check-exports だけ）
--pages-functions-dir f Cloudflare Pages Functions の置き場（check-exports だけ）
--allow path:name=理由 文字列経由で引かれる export を許す。理由が要る。繰り返せる（check-exports だけ）
--provided name bundler が解決する仮想モジュール名を宣言漏れに数えない。繰り返せる（check-deps だけ）
--list 1 件ずつ並べる（check-exports だけ）
--no-fail 報告だけして exit 0（check-exports だけ）
```

`--next-dirs` / `--pages-functions-dir` の既定は空。渡さなければ、名前だけで決まる
フレームワークの規約（`generateStaticParams` / `onRequestGet` など）には当たらない。
輸出元は `web/` `admin/` `functions/` を決め打ちしていたが、その名前のディレクトリを持たない
リポジトリでは黙って何も起きず、気づけないため既定を空にした。

# 単体テストの回し方

単体テスト（`*.test.ts`）は package に入れず、リポジトリのルートの `tests/` の下に、`src/agents_harness/` と同じ並びで
置く。テストは `src/agents_harness/` の下の実体を相対パスで import する。テストを回すための `tests/package.json` と
`tests/bun.lock` もそこに在る。依存は次で入れる。

```bash
cd tests && bun install
```

`typescript` は型だけの依存ではなく、`src/agents_harness/code/repoScan.ts` / `src/agents_harness/code/exportGraph/scan.ts` / `src/agents_harness/code/mockTargets.ts` が
実行時にパーサとして使う。bun は import したファイルの位置から祖先の `node_modules` を探し、`bun test` は `NODE_PATH` を
読まないので、`tests/node_modules` の typescript はそのままでは引けない。そこで `tests/package.json` の `postinstall` が、
ルートの `node_modules` を `tests/node_modules` への symlink にする（ルートに本物の `node_modules` が在るときは触らない）。
symlink が無いと、4 ファイル中 2 ファイルが `Cannot find package 'typescript'` で読み込みに失敗する（bun 1.4.2 の実測）。

回すのは `check --harness` の `ts-unit` の工程で、`tests/node_modules` が無い clone では回さずに 1 行出して通る。手で回すときは、リポジトリのルートで次を打つ（置き場は明示する →
[検査の考え方 / 判定表は落ちる例と落ちない例を対で持つ](docs/checks.md#判定表は落ちる例と落ちない例を対で持つ)）。

```bash
bun test ./tests
```

`package.json` はルートには置かない。置くと `[node] enabled = "auto"` が常に true になり、
「言語非依存の核」という前提が崩れる。ルートの `node_modules` は言語ガードの目印ではないので、symlink が在っても
`[node] enabled = "auto"` は変わらない。

# 派生リポジトリで通るかを見る

```bash
src/agents_harness/bin/bootstrap check-derived
```

このリポジトリには、派生リポジトリに置く seed（README・設定・`tsconfig.json`・eslint の設定など）が、実行ファイルに
同梱する元（`src/agents_harness/template/` の `.seed` の名前のファイル）としてしか無い。ルートに `package.json` も
無いので、`lint` と `typecheck` と `check:format` はこの clone では走らない（→
[docs/development.md / TypeScript のテストと doctor](../../docs/development.md#typescript-のテストと-doctor)）。ハーネスの
変更が、seed を当てた派生リポジトリで通るかは、この clone だけでは見えない。

この道具は、その「派生リポジトリの 1 回目」をそのまま作って回す。一時ディレクトリに空の git の clone を
作り、閉じた mise のいま起動しているバージョンの置き場にこの clone から作った実行ファイルを置いて、その実行ファイルで init を打つ
（新しいリポジトリの作り方と同じ。届けるファイルと配線と、同梱した seed がこの clone のバージョンで当たる）。そのうえで次を見る。

- `sync --check`・`check hook`・`doctor` が通り、clone を汚さないこと。`.agents/*` を無視して届けた置き場だけを
  打ち消す派生の形でも同じこと。
- seed の README の手順どおりに、届けた断片（派生リポジトリの clone の .agents/harness/package.fragment.json）の `scripts` と
  `devDependencies` からルートの `package.json` を組み、`template apply` で Node の seed（当てる条件 node の単位）が
  置かれること。続けて `bun install` し、`lint`・`check:format` が通ること。
- `.tsx` を 1 本ずつ置き、違反の無い形（JSX の有無）は `typecheck` と `lint` が通り、型の誤りは `typecheck` が、層の規則の
  違反は `lint` が落とすこと（seed が `.ts` だけを見る形に戻ると、ここで落ちる）。
- README に書いてある `[git.pre_commit] steps` の例を、その README から読み取って設定に入れ、届けた git の hook で
  実際に `.ts` を commit できること。README が「自分の `.ts` を追加してから入れる」とする `typecheck` の工程も足して、
  もう 1 本 commit できること。例が派生リポジトリで詰まるならここで落ちる。例が見つからないときも落とす
  （節を動かしたときに黙って飛ばさないため）。

例のほうが腐るからで、実際に腐っていた。`bun test` の引数の罠は 2 度実測して文書に
残したのに、README の例は引数なしの `bun test` のままで、派生リポジトリが `.ts` を
1 つも commit できない状態が残っていた（テンプレートの README の例で、`bun test` が 0 件で exit 1 になった）。

`--keep` を付けると組んだ clone を残す。`--package-dir <dir>` を渡すと、この実行ファイルの代わりに `<dir>/harness` を
置き場に置く（変異を入れた実行ファイルで落ちるかを試す口。Node の 1 回目で当たる単位の名前も、置いた実行ファイルの
台帳で決まる）。テンプレートの checkout を渡す `--template` は、seed を同梱したバージョンで
外した（渡すと使い方の誤り）。Cargo.toml のバージョンが prerelease の間は、init がバージョンの固定を拒むので組めずに落ちる。

`--language <ja|en>` で、組む clone の言語（init の `--language` に渡す。英訳の seed が当たる）を選ぶ。既定は ja で、init の
既定に任せずに毎回明示して渡す。手元で ja と en の 2 回を回す。

次を触ったら回すこと。

- `src/agents_harness/` の下の TypeScript
- `src/agents_harness/package.fragment.json`
- 届けるファイルの一覧（`src/agents_harness/harness-delivery.toml`）と配線（`src/agents_harness/wiring/`）
- seed の `tsconfig.json`・`.config/eslint.config.mjs`・`.config/prettier.json`・`.config/prettierignore`・
  README の `[git.pre_commit] steps` の例（`src/agents_harness/template/` の下）と、台帳
  （`src/agents_harness/harness-template.toml`）の単位

bun・ネットワークが要るので commit の前には回さない（`check --harness` の計画に入れない）。このリポジトリには検査の CI を置かないので、
`--language` を付けない実行と `--language en` の実行を手元で打つ。打つ人と時期は
[docs/development.md / 派生リポジトリの形での確認](../../docs/development.md#派生リポジトリの形での確認)。
