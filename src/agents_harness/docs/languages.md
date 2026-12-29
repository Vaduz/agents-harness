# 言語ガードとツール

ハーネスの核（hook・guard・点検・skill）は言語に依存しない。単体の実行ファイル（`harness`）で動き、
Node も bun も Python も前提にしない。ツールチェーンが hook の PATH で解決される保証が無いため。派生リポジトリで
前提にするのは、bootstrap が固定したバージョンの agents-harness を起動するための mise だけ（agents-harness の
docs/distribution.md の「bootstrap」）。

一方で、言語に依存する道具（Node / TypeScript の検査器）も同梱している。これをそのまま置くと、
その言語を持たないリポジトリで点検が真っ赤になり、本当の `fail` が埋もれる。

そこで、道具を動かしてよいかを言語ガードが決める。

# 言語の有無の判定

agents-harness の crates/agents-harness/src/languages/node.rs の `enabled` と `runner` が正本。点検も hook も同じ関数を呼ぶので、食い違うことはない。
`enabled("node", root)` は可否と理由を返し、点検はその理由をそのまま evidence に出す
（なぜ対象外なのかを人に見せる）。

- `[node] enabled = "auto"`（既定）— ルートの `package.json` の有無で決める。
- `true` / `false` — 固定する。
- `[node] runner = "auto"` — lockfile の種類で `bun` / `pnpm` / `yarn` / `npm` を決める。

却下した案。検査器ごとに「無ければ黙る」を書く形は採らない。判定が散らばって食い違い、
「点検は対象外と言い、hook は落ちる」という組み合わせが起きる。実際、輸出元の整形 hook は
binary が無いと黙る実装で、そのぶん「配線はあるが動いていない」を検査でしか見つけられなかった。

環境変数で切る形も採らない。セッションごとに違いうるので、点検の結果が「誰がどう実行したか」で
変わる。設定は 1 か所という決定とも矛盾する（→
[設定は 1 ファイル](./configuration.md#設定は-1-ファイル)）。

# 言語が無いとき

- hook とスクリプトは、言語が無ければ deny も fail もしない。黙って通す。
- 点検は言語ガードで外れた項目を `skipped` で返し、設定で無効にした項目を `disabled` で返す。`missing`（実装されていない・
  埋めれば動く）とは別の状態にする。混ぜると、「設定を埋めれば動くもの」と「このリポジトリには関係ないもの」が
  読み分けられなくなる。`skipped` は既定の表示に出さず、`-v` のときだけ理由つきで出す（`--json` には常に出る）。状態の意味は
  [検査の考え方 / 欄の値と項目の状態](./checks.md#欄の値と項目の状態)。
- 点検から項目の番号を消さない。対象外の項目も、`skipped` か `disabled` として理由つきで残す（`--json` と `-v`）。
  消すと「見たが問題なし」と見分けが付かない。

# Node のチェックにコマンドを登録する

`[node] checks` に名前（exports・cycles・mocks・deps）を書くと、その検査を同梱の検査器で、引数なしで回す。フレームワークの規約
（Next.js の `GET`・`metadata` など）・文字列経由で引かれる名前・bundler が解決する仮想モジュールのように、リポジトリごとに
違うものは、派生リポジトリの側で調整する。同梱の検査器は派生リポジトリの clone に無く、import もできないので、調整は次の
どちらかで行う。

- 同梱の検査器にフラグを渡す。`--roots`・`--next-dirs`・`--pages-functions-dir`・`--allow <パス>:<名前>=<理由>`（exports。理由が
  空なら拒否する）・`--provided <名前>`（deps）。一覧は `harness <名前> --help`。
- 自前の実装を回す。

どちらも、`.config/agent-harness.toml` の `[node.commands]` に、検査の名前 → シェルのコマンドとして登録する。登録した名前は
`[node] checks` に書かなくても、回していると数える。値が空・知らない名前は T04 が fail にする。

- `harness exports`・`cycles`・`mocks`・`deps` は、登録があればそのコマンドを回し（`/bin/sh -c`。下位コマンドが受けた引数は位置引数で
  渡す）、無ければ同梱の検査器を回す。登録したコマンドが `harness <名前>` を呼び直しても、自分自身は起動しない。環境変数
  `AGENTS_HARNESS_NODE_COMMAND` に検査の名前が入っている間は、その名前の登録を見ず、同梱の検査器を回す。commit 前の `steps` は
  `harness <名前>` を書けば、doctor と同じ登録を使う（同じコマンドを 2 か所に書かない。→
  [設定は 1 ファイル](./configuration.md#設定は-1-ファイル)）。commit 前の runner が言語を知らないことは変わらない（→
  [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）。
- doctor の C16〜C19 は、登録したコマンドか同梱の検査器を実際に回し、終了コードで判定する。0 は実装されている（`implemented`）、127 は
  コマンド・bun・typescript が無い（`missing`。`partial`）、ほかは指摘がある（`defect`）。結果がコードの状態に依るので、指摘が出る commit の
  後は doctor の終了コードが 1 になる。clone に `node_modules` が無いときは回さず、依存を入れるコマンド（`[node] install`、空なら
  `<runner> install`）を出す（`partial`）。1 つの検査は 120 秒で打ち切り、時間切れは確認しない欄と注にする（マシンの負荷で
  結果が変わるため。C08・C31 の mise の時間切れと同じ）。4 つの検査は並べて回す。回すときは標準入力を閉じ、`GIT_*` を渡さず、
  PATH の先頭に宣言したバージョンの bun を足す。
- 回すのは言語ガードが有効なときだけ。ハーネスのリポジトリはルートに package.json が無いので `skipped` のまま、何も回さない。

却下した案は、agents-harness の docs/decisions/languages.md の「派生リポジトリの Node の検査はコマンドを登録して回し、同梱の検査器はフラグで調整する」にある。

# package.json の断片

`[node] enabled = "auto"` はルートの `package.json` の有無で決めるので、テンプレート自身の
ルートには置けない。置くと常に true になり、「言語非依存の核」という前提が崩れる。

検査器の単体テストを回すための `package.json` は、ハーネスのリポジトリの `tests/` に置いてある。
ルートではないので言語ガードには影響しない。派生リポジトリには届かない。派生リポジトリがルートの
`package.json` に足す scripts と依存は、ハーネスが届ける断片（bootstrap と同じ .agents/harness/ の下の
package.fragment.json）から写す。バージョンアップして断片が変わると、sync の書く前の一覧に出るので、そのときに自分の `package.json` を合わせる。
写すのは scripts と依存だけなので、断片の scripts は設定の置き場（lint と整形の `.config/` の下の設定と
`tsconfig.json`）を引数で名指し、断片の最上位にほかのキーを置かない。最上位の `"prettier"` で整形の設定を
指していたときは、それが写されず、派生リポジトリの `check:format` が既定の整形で落ちた。

代償として、`typecheck` / `lint` / `check:format` はテンプレート自身では一度も走らない。
同梱の `.ts` が壊れていても、派生リポジトリが `bun install` するまで誰も気づかない。
塞ぎ方を 2 つに分けてある。

- 構文だけを見る工程（`harness ts-syntax`。agents-harness の crates/agents-harness/src/lint/ts_syntax.rs）は
  commit 前に回す。bun の transpiler に本文を渡すだけで、`bun install` もネットワークも要らない。
  bun が無ければ 1 行出して通す。
- 型・様式・整形と、docs/harness/overview.md の例まで見る工程（`harness check-derived`。agents-harness の
  crates/agents-harness/src/devtools/check_derived.rs）は手元で回す。`bun install` とネットワークが要るので
  commit 前には入れない。

分けたのは、commit を止める側にネットワークを要求しないため。構文の壊れは派生リポジトリの
全員が止まるので commit 前に止め、様式の腐りは push の後に気づけばよい（2026-09-27 の実測。
`/** … */` の中の glob でコメントが閉じ、派生リポジトリの pre-commit が SyntaxError で
落ちて取り込みが戻された）。

# 道具の置き場は消される前提で書く

言語の道具の置き場は、派生リポジトリの clone には無いことがある。検査器は package の中に在って派生リポジトリの clone に
置かず、Node の設定（lint と整形の設定・`tsconfig.json` など）はテンプレートの seed で、その言語を使わない
派生リポジトリは置かない。置き場の一覧は agents-harness の crates/agents-harness/src/languages/node.rs の `PLACES` が
正本で、文書には書き写さない。

文書はその置き場を名指しして説明している。置き場が無い clone にも参照だけが残るので、実在を要求すると、
その clone で参照の実在検査が赤くなる。置かないと決めた結果として検査が落ちるなら、落ちているのはユーザではなく
検査のほう。

- 参照の実在検査（`harness docs`）は、消された置き場を指す参照を
  対象外にする。対象外にした件数は要約行に出す（黙って飛ばすと、効いているのか参照が
  無いのかが読めない）。
- 引き金は設定ではなく clone の事実にする。言語ガードの値で判定してはいけない。ハーネスのリポジトリは
  ルートに `package.json` を置かない（→ [package.json の断片](#packagejson-の断片)）ので
  ガードは無効に倒れるが、道具は全部在る。設定で判定すると、在る道具を「無いもの」として
  扱い、検査器を改名しても文書の検査が黙るようになる。
- 置き場が残っているなら要求は変わらない。ディレクトリはそのままで中のファイルを改名した
  場合は、いままでどおり落ちる。消えるのは置き場ごと消したときだけ。
- 点検も同じ事実を見る。置き場が全部在れば今までどおり、全部無ければその項目を `skipped`、
  一部だけ無ければ `defect` にする（消し残しと消し過ぎは、点検が見つけるべき壊れ方）。
  `[node] enabled = true` と書いてあるのに置き場が無い、という食い違いも `defect` にする。

参照の実在検査が「消された置き場」として扱うものは、この節の道具の置き場を含めて 4 つある。どれも上の
3 つの約束（clone の事実で決める・件数を要約行に出す・置き場が残っていれば今までどおり要求する）に従う。

- 言語の道具の置き場。一覧の正本は agents-harness の crates/agents-harness/src/languages/node.rs の `PLACES`。
- ハーネスのリポジトリが持たない seed。一覧の正本は `src/agents_harness/harness-template.toml` の単位の `paths`（判定は
  agents-harness の crates/agents-harness/src/delivery/tree.rs の `deleted_seed`）。
- この clone が取らない単位の seed。別の単位の seed（AGENTS.md など）は、その単位だけが置くファイルを指すことがあり、単位を断った
  clone にはそのファイルが無いので、実在を要求しない。効くのは派生リポジトリだけで、記録（`.config/agent-harness-template.toml`）で
  断った単位と、当てる条件に合わない単位（ルートに README が在る・言語が無い）の seed のうち、clone に無いものを外す
  （判定は agents-harness の crates/agents-harness/src/agents/template/withheld.rs の `places`）。clone が自分で置いたファイルと、
  取っている単位が置いて clone が消したファイルは外さず、今までどおり落とす。決めた理由は agents-harness の
  docs/decisions/docs-checks.md の「取らない単位の seed を指す参照は文書の検査で実在を要求しない」にある。
- ハーネスが前の形で持っていて、今は無い置き場。派生リポジトリの ADR などが当時の形として名指すので、
  実在を要求しない。一覧の正本は agents-harness の crates/agents-harness/src/delivery/retired.rs の `RETIRED_PLACES` で、
  固定して持つ。効くのは派生リポジトリだけ（バージョンの固定ファイルが在り、ハーネスのリポジトリでない clone。
  判定は同じく crates/agents-harness/src/delivery/tree.rs の `retired_places`）。
  - ファイル名だけで書いた参照（`[docs] allow_suffix_match` の末尾一致）は、消えた置き場の中に在った
    ファイル（`RETIRED_FILES`）の末尾に一致するものだけを外す。ディレクトリの接頭辞だけでは、ファイル名だけの
    参照がその置き場を指すのかを決められない。そこに無かった名前は今までどおり落ちる。

# 拡張子ごとの linter

言語ガードが見るのは Node の道具を動かすかどうかだけで、`.sh` や `.py` を持つリポジトリには
何も当たらなかった。そこで、追跡ファイルの拡張子からその拡張子の linter を決める。

- 表（拡張子と置き場 → 道具とコマンド）は agents-harness の crates/agents-harness/src/languages/linters.rs の `LINTERS` が
  正本。
  文書にも配る設定にも書き写さない（→
  [文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。
- 引き金は追跡ファイル。1 件も無ければその linter は有効にならない。`git add` した時点で
  index に入るので、新しく足した言語はその時点から有効になる。
- 入口は 2 つある。リポジトリ全体を見る `active`（commit 前の検査と点検が使う）と、
  渡したパスの集合を分ける `group`（Stop hook が、そのセッションの編集分に使う）。
  判定はどちらも同じ表を引く。
- 道具の実体は mise を先に、次に PATH で解決する。PATH を先に見ると、バージョンを固定するために
  宣言している意味が無くなる（→
  [CLI のツールのバージョン](#cli-のツールのバージョン)）。
- 入れ直しが要るかは、mise に在るかだけで決める。PATH に在ることを「足りている」と数えると、
  マシンに最初から入っている道具がそのまま走り、宣言したバージョンにならない。実測（2026-09-22・
  派生リポジトリの CI）: GitHub の runner には shellcheck と yamllint が最初から入っていて、
  その 2 つだけが PATH のバージョンで走り、残りは宣言したバージョンで走った。手元と CI で出どころが割れ、
  バージョンで指摘が変わる道具では結果も割れる。mise が無いマシンでは入れ直しようが無いので、
  いままでどおり PATH のバージョンで回る。
- 同じファイルが 2 つの linter に入ることがある。GitHub の workflow は YAML の記法と
  workflow の意味の両方を見るので、記法の道具と意味の道具の両方に渡す。
- `.md` には既製の道具を当てない。文書の検査は `harness docs`・`markup`・`terms`・`claims` の 4 本が持っていて、
  そちらはこのリポジトリの約束（記法・参照・識別子）を見る。
- 当てるのはハーネスの最小の集合で、様式は当てない。そのリポジトリが選んでいない様式で
  赤くすると、道具ごと切られる。自分の規則を足したいリポジトリは、自分の検査として
  `[git.pre_commit] steps` に並べる。

測った条件を添える（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。
次はテンプレート自身の追跡ファイルに対する 2026-09-21 の実測。

- shellcheck 0.11.0・taplo 0.10.0・actionlint 1.7.12 は、既定のままで指摘 0 件。
- ruff 0.16.8 は既定のままだと 141 件で、そのほとんどが様式の指摘だった。最小の集合
  （`--select E4,E7,E9,F`）に絞ると 5 件になり、それは本物の指摘だった（別の Issue で直した）。
- yamllint 1.38.0 は既定のままだと行長と文書開始で落ちる。`-d relaxed` では警告だけになり
  exit 0 で終わる。

道具が作業ツリーに何を残すかも測った（2026-09-22・`git init` した仮リポジトリで
`core.excludesFile` を無効にした状態）。残すのは ruff だけで、`--no-cache` を外して手で打つと
`.ruff_cache/` ができる。ただし ruff はそのとき中に自分の `.gitignore`（中身は `*`）を書くので、
`git status` は汚れない（`git status --ignored` の側には出る）。ほかの 4 つは何も残さない。
配る `.gitignore` に `.ruff_cache/` の行を置いていないのはこのため。

# CLI のツールのバージョン

ハーネスは linter を自前で持たず、設定に書かれたコマンドを起動するだけなので、道具そのもののバージョンは
どこかで決めておく必要がある。決める場所はハーネスの持ち物の `src/agents_harness/harness-tools.toml` で、
mise はそれを `.config/mise/conf.d/harness-tools.toml` から読む。そのリポジトリが使う道具を書く
`.config/mise.toml` とは別のファイルにする。ハーネスのリポジトリの `.config/mise/conf.d/harness-tools.toml` は
package の中の実体への symlink（mise 2026.8.10 が symlink 越しに読むことを `mise ls --current` で
確認した。2026-09-26）。派生リポジトリには、sync が同じパスへ届けるファイルとして置く。ハーネスのリポジトリには、注釈だけを
英語にした写しが訳の置き場 `src/agents_harness/locales/en/` にもあり、道具のバージョンを変えるときは両方を直す。

分けるのは持ち主が違うため。ハーネスの道具をプロジェクトのファイルに混ぜると、ハーネスの更新で
保守できない。逆にプロジェクトの道具をハーネスのファイルに書くと、次の更新で消える。

- ハーネスが持つのはファイル 1 本で、`.config/mise/conf.d/` を clone ごとは持たない。clone ごと
  一致させると、派生リポジトリが同じ置き場に足したファイルを更新のたびに消すことになる（→
  [同梱物の置き場 / ハーネスの持ち物と派生リポジトリの持ち物](./layout.md#ハーネスの持ち物と派生リポジトリの持ち物)）。
- バージョンを変えたい派生リポジトリは、ハーネスのファイルを編集せず、同じ道具をプロジェクト側に書く。
  両方に在るときはプロジェクト側が勝つ。
- 派生リポジトリでは mise が必須（bootstrap が固定したバージョンの harness を mise から起動するため。
  agents-harness の docs/distribution.md の「配布の方式」）。宣言した linter の道具は、在れば使う側で、
  入っていなければ黙って通す（→
  [言語が無いとき](#言語が無いとき)）。
- 宣言した道具が mise から見えているかは点検（`harness doctor` の C31）が見る。
  点検は導入しない。`mise install` を走らせると、点検がマシンの状態を変えることになる。
  派生リポジトリで mise が見つからなければ fail にする。ハーネスのリポジトリで mise が無ければ、この項目の
  実体と動作は確認しない欄になる（mise は在れば使う側）。宣言したのに入っていない道具は、実体の欄が `missing` になり、
  項目は一部実装がある（`partial`）で終了コード 1 になる（→ [ツールが無いマシン](#ツールが無いマシン)）。

外の道具のふるまいなので、測った条件を添える（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。
次は mise 2026.8.10・2026-09-21 の実測。

- `.config/mise.toml` と conf.d の両方に道具を書くと、`mise config ls` に両方のファイルが並び、
  `mise ls --current` は両方の道具を出す。
- プロジェクト側の設定が無い clone でも、conf.d だけで道具は解決する。プロジェクトの設定を
  リポジトリのルートに置く形と混ぜても同じで、サブディレクトリから起動しても解決する。
- 同じ道具を両方に書くと、`.config/mise.toml` の側のバージョンが `mise ls --current` に出る。
- `mise trust --show` が untrusted のディレクトリでも、ここに挙げた経路では道具が解決した。

# linter が呼ぶツールのバージョン

linter の中には、別の道具を PATH から呼ぶものがある。呼び先まで面倒を見ないと、バージョンを固定した
意味が半分になる。呼ぶ相手は表（agents-harness の crates/agents-harness/src/languages/linters.rs の `LINTERS`）が持ち、回すときに
解決した実体のディレクトリを PATH の先頭に置く。

- 前に置くのは、こちらで解決した実体のディレクトリだけ。mise の shims は足さない。足すと
  プロジェクトの道具まで見えて、ハーネスが起動する検査の環境がそのリポジトリの設定で変わる。
- 呼び先が解決できないときは黙って外さない。その linter は回るが呼び先の検査は 1 件も効いて
  いないので、「回していない」として出す。形は linter 自身が回らないときと同じで、`--json` でも
  同じ状態が読める。落としはしない（→
  [ツールが無いマシン](#ツールが無いマシン)）。
- 呼び先は導入の対象にも入る。対象の拡張子のファイルが 1 つも無くても、その linter が有効なら
  呼び先の道具を入れる（workflow だけを持つ clone で `.sh` が 1 つも無くても、shellcheck は入れる）。

実測（actionlint 1.7.12・shellcheck 0.11.0・2026-09-22・`run:` に閉じていない引用符を書いた
workflow を 1 つ置いて）: PATH に shellcheck が在ると actionlint は
`shellcheck reported issue in this script` を返し、無いと出力 0 件で終わる。つまり呼び先が
無いマシンでは、workflow の `run:` の中身が誰にも見られないまま通る。同じ clone で、宣言したバージョンを
PATH の先頭に置くと、PATH に shellcheck が無くても指摘が出る。

# ツールのインストール

`[linters] install`（既定は有効）のとき、セッションの頭で、有効な linter の道具のうち
入っていないものを入れる。

- 入れるのは判定で有効になった道具だけを名前で挙げた形にする。素の `mise install` は使わない。
  使うと、プロジェクトの mise 設定に書かれた道具（そのリポジトリが自分の用途で入れているもの）
  まで入れることになる。
- バージョンは渡さない。バージョンを決めるのは宣言の側で、`@<バージョン>` を付けると、プロジェクトがハーネスの宣言を
  上書きしている場合にそれを踏み潰す。
- backend に実体が要る道具は、その実体も名前に挙げて一緒に入れる。挙げないとその 1 本だけが
  入らず、案内だけが出続ける。実測（2026-09-22・派生リポジトリの CI）: yamllint の backend が
  要る実体の無いマシンで、yamllint だけが入らず PATH のバージョンで走った。
- mise に在るかだけで判定するので、全部在れば mise を起動しない。2 回目以降のセッション開始で
  待たされないため。
- 入れる hook は、状態を出す hook と分ける。あちらは十数秒で終わる前提で、導入は分単位に
  なりうる。同じ hook に置くと、待ち時間の性格が違うものが 1 つの timeout を共有する。
- 検査の側は入れない。commit の直前に道具を取りに行くと、ネットワークの状態で commit の
  可否が変わる。入れるのはセッションの頭と、CI の工程と、人が手で打つときだけ。

# ツールが無いマシン

道具が入っていないことは、どの経路でも失敗にしない。入れるコマンドを 1 行出して通す。
止めるのは linter が指摘を返したときだけ。

入っていないことを失敗にすると、clone した直後のマシン・CI・道具を入れられないマシンで、
commit も点検も止まる。それは「道具を入れていない」という環境の話であって、
そのリポジトリのコードの話ではない。

- hook は 1 行返すだけで止めない（止める判定を持つのは PreToolUse の guard だけ →
  [hook は止める側と止めない側に分ける](./hooks.md#止める権限は-1-か所に閉じる)）。
- commit 前の検査は、道具が無い linter を飛ばして exit 0 で終わる。
- 点検は、宣言してあるのに入っていない道具の欄を `missing` にして、入れるコマンドを出す。項目は一部実装がある（`partial`）に
  なり、終了コードは 1 になる。点検の終了コードは commit を止める判定ではない（hook と commit 前の検査は上のとおり落とさない）
  ので、環境の話とコードの話は混ざらない。ただし、点検を終了コードで見る CI と、ハーネスのリポジトリの自己検査（`check --harness` の
  doctor の工程）は、道具を入れていないマシンで落ちる。CI には道具を入れる工程を置く（下のとおり）。`defect`（不具合がある）に
  するのは宣言そのものの壊れ（表と mise の宣言の食い違い・設定の綴り間違い）だけ。
- マシンがたまたま持つ CLI（点検の T15 が見る claude・codex）は、リポジトリが宣言した道具ではないので、入っていなくても
  `partial` にしない（その CLI を対象から外して注に出す）。

代わりに、何を回して何を飛ばしたかを必ず出す。出さないと、道具が 1 つも入っていない clone で
「緑だから検査が通った」と読める。実際には 1 件も見ていない。同じ理由で、CI には道具を
入れる工程を置く。入れない CI は、緑のまま何も検査しない。

# ドットで始まるディレクトリを対象にする

`.agents/` はドットで始まるので、走査する道具によっては黙って対象から外れる。道具を足す
ときは対象指定を明示し、わざと壊して落ちることを確認する。ハーネスのリポジトリの TypeScript は
`src/agents_harness/` に在るのでこの clone では当たらない。派生リポジトリには `.agents/` が在り、そこに置く
ファイルを走査の対象に入れるときに当たる。実測した結果。

- TypeScript の wildcard は飛ばす。`tsconfig.json` の `include` が `**/*.ts` だけでは 0 件になる。
  `.agents/**/*.ts` を明示して当たる。
- `bun test` も飛ばす。`bun test .agents/…` と書くと 0 件で終わる（bun 1.4.2 の実測: exit 1 と
  `N files were searched`）。`./` を付けて `bun test ./.agents/…` と書くと拾う。bun は先頭が
  `.` のものをパスではなくフィルタとして読むため。`./` が要るのはドットで始まるパスのときだけで、
  `bun test src` と `bun test ./src` はどちらも拾う。`bun <ファイル>` のほうは `./` が要らない
  （パスとして解決する）。実測にはバージョンを添えること。ここは以前 exit 0 と記録してあったが、
  bun 1.4.2 では exit 1 で、バージョンによって変わる。bun 1.4.4 と 1.5.0 でも、exit 1 と `./` が要ることは同じだった（2026-12-24 の実測）。
- eslint の flat config は飛ばさない。対象指定の変更は要らない。
- prettier は対象の一覧を `git ls-files` から受け取る形なので、走査そのものをしない。

この罠は説明を増やしても防げなかった。3 か所に書いてあってなお、テンプレートの `docs/harness/overview.md` の
`[git.pre_commit] steps` の例が派生リポジトリで詰まる形のまま残っていた。
`harness check-derived` が `docs/harness/overview.md` のコードブロックを読み取り、組んだ派生の 1 回目で届けた hook を
使って実際に commit するところまで機械で見る（手元で回す。→
[検査の考え方 / 止めるかどうか](./checks.md#止めるかどうか)）。

# 別の言語を足すとき

その言語の道具を、検査する対象のディレクトリへ置く（→
[同梱物の置き場 / 道具は検査する対象ごとに分ける](./layout.md#道具は検査する対象ごとに分ける)）。
そのうえで agents-harness の crates/agents-harness/src/languages/node.rs の `MARKERS` に、その言語が在ることを示す目印を足す。

言語ごとに別のハーネスを持つ形は採らない。核は言語に依らず同じで、そこが本体。
ハーネスを分けると核の修正を何本にも写すことになり、「2 つの写しが別々に腐る」という、
このハーネスが解こうとしている問題そのものになる。

# 言語ガードの確認方法

- 言語の無い clone（`package.json` が無い）で `harness doctor` が終了コード 0（`defect` も `partial` も無い）で
  終わり、Node の項目が `skipped` になる。理由が evidence に出て、`-v` で表示される。
- `package.json` と `node_modules` を足して `[node] checks` を埋めた仮リポジトリで、同じ項目が検査の終了コードで決まる（0 なら `implemented`）。
  `node_modules` が無ければ `partial` で、依存を入れるコマンドが出る。
- `[node] checks` と `[node.commands]` に知らない名前を書くと点検が fail にする（綴り間違いを黙って無視しない）。
- 拡張子から決まる linter の判定は agents-harness の crates/agents-harness/tests/lib_languages.rs が固定する。
  仮リポジトリにその拡張子のファイルを置いて、有効になる linter が期待どおりか（空の clone では 1 つも有効に
  ならないか）を見る。道具が入っているかには依らせない。
- 道具が無いマシンでは、`harness lint`（agents-harness の crates/agents-harness/src/lint/）が飛ばした linter と
  入れるコマンドを並べて exit 0 で終わる。
