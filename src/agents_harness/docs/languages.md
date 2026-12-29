# 言語ガード

ハーネスの核（hook・guard・点検・skill）は言語に依存しない。単体の実行ファイル（`harness`）で動き、
Node も bun も Python も前提にしない。ツールチェーンが hook の PATH で解決される保証が無いため。派生リポジトリで
前提にするのは、bootstrap が固定したバージョンの agents-harness を起動するための mise だけ（agents-harness の
docs/distribution.md の「bootstrap」）。

一方で、言語に依存する道具（Node / TypeScript の検査器）も同梱している。これをそのまま置くと、
その言語を持たないリポジトリで点検が真っ赤になり、本当の `fail` が埋もれる。

そこで、道具を動かしてよいかを言語ガードが決める。

# 判定は 1 か所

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

# 言語が無ければ黙って通す

- hook とスクリプトは、言語が無ければ deny も fail もしない。黙って通す。
- 点検は言語ガードで外れた項目を `skipped` で返し、設定で無効にした項目を `disabled` で返す。`missing`（実装されていない・
  埋めれば動く）とは別の状態にする。混ぜると、「設定を埋めれば動くもの」と「このリポジトリには関係ないもの」が
  読み分けられなくなる。`skipped` は既定の表示に出さず、`-v` のときだけ理由つきで出す（`--json` には常に出る）。状態の意味は
  [検査の考え方 / 欄の値と項目の状態](./checks.md#欄の値と項目の状態)。
- 点検から項目の番号を消さない。対象外の項目も、`skipped` か `disabled` として理由つきで残す（`--json` と `-v`）。
  消すと「見たが問題なし」と見分けが付かない。

# Node の検査は登録したコマンドを回して判定する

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

# ルートに package.json を置かない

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
  ルートに `package.json` を置かない（→ [ルートに package.json を置かない](#ルートに-packagejson-を置かない)）ので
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

# 拡張子から linter を決める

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
  [ファイルの配置 / ハーネスが要る CLI の道具は mise の conf.d に置く](./layout.md#ハーネスが要る-cli-の道具は-mise-の-confd-に置く)）。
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

# 呼び先の道具も宣言したバージョンにする

linter の中には、別の道具を PATH から呼ぶものがある。呼び先まで面倒を見ないと、バージョンを固定した
意味が半分になる。呼ぶ相手は表（agents-harness の crates/agents-harness/src/languages/linters.rs の `LINTERS`）が持ち、回すときに
解決した実体のディレクトリを PATH の先頭に置く。

- 前に置くのは、こちらで解決した実体のディレクトリだけ。mise の shims は足さない。足すと
  プロジェクトの道具まで見えて、ハーネスが起動する検査の環境がそのリポジトリの設定で変わる。
- 呼び先が解決できないときは黙って外さない。その linter は回るが呼び先の検査は 1 件も効いて
  いないので、「回していない」として出す。形は linter 自身が回らないときと同じで、`--json` でも
  同じ状態が読める。落としはしない（→
  [道具が無いマシンで赤くしない](#道具が無いマシンで赤くしない)）。
- 呼び先は導入の対象にも入る。対象の拡張子のファイルが 1 つも無くても、その linter が有効なら
  呼び先の道具を入れる（workflow だけを持つ clone で `.sh` が 1 つも無くても、shellcheck は入れる）。

実測（actionlint 1.7.12・shellcheck 0.11.0・2026-09-22・`run:` に閉じていない引用符を書いた
workflow を 1 つ置いて）: PATH に shellcheck が在ると actionlint は
`shellcheck reported issue in this script` を返し、無いと出力 0 件で終わる。つまり呼び先が
無いマシンでは、workflow の `run:` の中身が誰にも見られないまま通る。同じ clone で、宣言したバージョンを
PATH の先頭に置くと、PATH に shellcheck が無くても指摘が出る。

# 道具が無いマシンで赤くしない

道具が入っていないことは、どの経路でも失敗にしない。入れるコマンドを 1 行出して通す。
止めるのは linter が指摘を返したときだけ。

入っていないことを失敗にすると、clone した直後のマシン・CI・道具を入れられないマシンで、
commit も点検も止まる。それは「道具を入れていない」という環境の話であって、
そのリポジトリのコードの話ではない。

- hook は 1 行返すだけで止めない（止める判定を持つのは PreToolUse の guard だけ →
  [止めるフックと止めないフック](./hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ)）。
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

# 道具を入れるのはセッションの頭だけ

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

# 別の言語を足すとき

その言語の道具を、検査する対象のディレクトリへ置く（→
agents-harness の docs/architecture.md の「crate の module の配置」）。
そのうえで agents-harness の crates/agents-harness/src/languages/node.rs の `MARKERS` に、その言語が在ることを示す目印を足す。

言語ごとに別のハーネスを持つ形は採らない。核は言語に依らず同じで、そこが本体。
ハーネスを分けると核の修正を何本にも写すことになり、「2 つの写しが別々に腐る」という、
このハーネスが解こうとしている問題そのものになる。

# テストのカバレッジ

テストが足りない処理が増えても、commit 前の検査にも点検にも CI にも出なかった。そこで、在る言語のテストを測り、
変えた行をテストが通っていない commit を `harness coverage` が止める（agents-harness の crates/agents-harness/src/coverage/）。
言語ごとの測り方の表は agents-harness の crates/agents-harness/src/languages/coverage.rs の `COVERAGES` が正本で、文書には書き写さない
（→ [文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。いまの言語は Rust だけで、
cargo-llvm-cov で測る。レポートは lcov の形式で読むので、別の言語は表に行を足し、測るコマンドを足す。

- 引き金は追跡ファイル。表の `markers` に挙げた名前（Rust なら Cargo.toml）の追跡ファイルが 1 件も無ければ、その言語は
  有効にならず、何も出さない（言語が無ければ黙って通す。→ [言語が無ければ黙って通す](#言語が無ければ黙って通す)）。
- 止める条件は、変えた行の割合だけ。commit が足した行（`git diff --cached` の追加行）のうち、計測された行を数え、
  テストが通った行の割合が `[coverage] min_changed`（既定 80）未満なら止める。通っていない行を file:line で並べ、
  直す先を「その行を通すテストを足す」に決められるので、[検査の考え方 / 止めるかどうか](./checks.md#止めるかどうか)に合う。
  数えられる変えた行が `[coverage] min_lines`（既定 10）に満たなければ、割合を判定しない（小さな commit では、通っていない
  1 行で割合が大きく動く）。全体の割合は参考に 1 行出すだけで、判定にも保存にも使わない。
- 却下した案。全体の割合の固定値は、このリポジトリが 94.1% で派生リポジトリが 40% かもしれず、どの値でも効かないか、
  全部の commit を止める。直す先も決まらない。前の値より下がったら止める形は、前の値を置く場所が決まらない（追跡する
  ファイルに書くと、複数の Worker が commit のたびに書き換えて衝突する。追跡しないと clone ごとに食い違う）。
  テストを消した・計測できない環境で測っただけでも下がり、直す先も決まらない。
- 測った値（このリポジトリ、2026-10-23、`#[cfg(test)]` を除く）: 全体 94.1%。直近 40 commit の `.rs` の追加行
  1087 行のうち 94.1% が通っていた（直近 20 commit は 234 行のうち 92.3%）。commit ごとではなく範囲の合計。
- 変えた行の読み方。`git diff --cached` を読むので、この工程は git の hook の環境で起動する。派生リポジトリの検査は
  そうなる。ハーネス自身の工程は `GIT_*` を落として回るので、この工程だけ落とさない（`git_env`）。落とすと `.git/index` を読み、
  `git commit -- <パス>` が作る一時 index（commit するもの）を見ない。index と作業ツリーが違うファイルは、行番号が
  テストの走らせたものと合わないので、判定から外してそう言う。測定を走らせる子には `GIT_*` を渡さない（テストが git を起動するため）。

数える範囲は、測定の対象のうち、テストのコードと生成したコードを除いたもの。

- テストのコード。`tests/`・`examples/`・`benches/` と依存は cargo-llvm-cov が除く。ソースの中の `#[cfg(test)]` の項目は
  除かれないので、ハーネスが除く。除かないと、足したテストの行が通るので、通っていない本体の行を割合の中に隠す
  （このリポジトリの全体は、除かないと 95.94%、除くと 94.11%）。除き方は rustfmt が作る形に頼った近似で、`#[cfg(test)]` の次の項目が
  `;` で終わらなければ、その項目の最初の行と同じ字下げで `}` から始まる次の行までを除く。終わりが見つからなければ除かず、その
  場所を出す。親が `#[cfg(test)]` を付けた `mod 名前;` で宣言するファイルと、package（`Cargo.toml` の隣）の `tests/` の下のファイルも、
  名前を問わず除く（`mod 名前;` とだけ宣言するファイルは、名前が `testing` でもコードとして測る）。大きさと文書の参照の検査も、同じ見分け方を使う。
- 生成したコード。`[coverage] exclude` に、パスに当てる正規表現を書く。読めない正規表現は、無視せずに止める。

子のプロセスの計測データを失わないための約束が 1 つある。テストが環境を空にして `harness` を起動すると、cargo-llvm-cov が
設定する `LLVM_PROFILE_FILE` が子に届かず、子の計測データが子の作業ディレクトリに書かれて仮の clone と一緒に消える。
通っているはずの行が通っていないと数えられる（実測、2026-10-23: このリポジトリの全体が 94.1% のところ 74.7%）。そこで、
ハーネスのリポジトリの判定表は、`env_clear()` の直後に `common::profile_env()` を渡す（変数が無いときは何も渡さない）。
素の `env_clear()` は agents-harness の crates/agents-harness/tests/env_clear.rs が止める。派生リポジトリのテストが
環境を空にして子を起動するときは、同じように `LLVM_PROFILE_FILE` を渡し直す。それでも数えられない行は、
bootstrap 越しに起動する経路（計測していない通常の build を起動する）と、ハーネス本体が環境を空にして起動する子の中にある。
定数の評価（`const fn` をコンパイル時に呼ぶ）でしか実行されない行は、実行時には通らないので、通っていない行に出る。

道具は 2 つ。cargo-llvm-cov は mise の conf.d に宣言し（→
[ファイルの配置 / ハーネスが要る CLI の道具は mise の conf.d に置く](./layout.md#ハーネスが要る-cli-の道具は-mise-の-confd-に置く)）、
LLVM の道具は rustup の component の llvm-tools で、その clone の toolchain に足す。

- 入れるのは、在る言語の clone だけで、セッションの頭だけ（→ [道具を入れるのはセッションの頭だけ](#道具を入れるのはセッションの頭だけ)）。
  `[coverage] install = false` なら入れない。入れたことと入れられなかったことは 1 行で出す。
- llvm-tools はハーネスの持ち物ではない toolchain に component を足す。派生リポジトリで足されるのは、その clone の
  `cargo` が使う toolchain（mise が rust を管理していればそれ、無ければ rustup の既定）。足すのは `rustup component add llvm-tools` で、
  足した component は toolchain の中に残る。ユーザの判断（2026-10-23）で、表示だけにせず、ハーネスが入れる。
- 道具が無いことは失敗にしない（→ [道具が無いマシンで赤くしない](#道具が無いマシンで赤くしない)）。測っていないことと
  入れるコマンドを 1 行出して通す。「通った」とは出さない。その行は行頭を `— ` にしてあり、commit 前の検査の runner は、通った工程でもこの行を出す
  （→ [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）ので、commit のときの hook の出力に出る。
  変えた行が無い・変えた行が少なくて判定しない、の通常の 2 行は `· ` で始め、runner は出さない。道具を入れた CI は、`harness coverage --strict` で道具が無いことも失敗にする。
- 測定は `cargo llvm-cov --workspace --no-fail-fast --lcov` で、テストの実行を兼ねる。計測用の build の置き場
  （target/llvm-cov-target）は clone ごとに作られる。debug 情報を付けない build にして小さくする（実測、2026-10-23: 5.9 GB
  が 4.6 GB）。呼び出し側が `CARGO_PROFILE_DEV_DEBUG` を指定していれば、それに従う。
- 測定が終われば（通っても・落ちても・時間切れでも。起動できなかったときを除く）、`cargo llvm-cov clean --profraw-only` で、その実行の計測の
  生ファイル（`.profraw`）を消す。道具はテストを回したプロセスごとに 1 つを書き、レポートを書いた後も次の実行の頭まで残すので、そのままでは
  clone ごとに約 1 万個・約 9 GB が残る（このリポジトリで実測）。消すのは `.profraw` だけで、集計したデータと build は残る（次の実行は遅くならない）。
  消せなくても言わず、判定も変えない（次の実行の頭で道具が消す）。`--lcov` で渡したレポートの判定は測定を起動しないので、消しもしない。
  理由と却下した案は、agents-harness の docs/decisions/languages.md の「カバレッジの測定が終われば、その実行の計測の生ファイル（.profraw）を消す」にある。
- 測る前に、workspace の target の古い build の実行ファイルを消す（`cargo metadata --no-deps` が言う package と target の名前で、道具が実行ファイルを
  探す置き場の下だけ。外部の crate と build script は消さない）。道具は、置き場の下にある workspace の target の名前にハッシュが付いた実行ファイル全部から
  レポートを作り、今の build のものかを確認しない。cargo 1.100.0 は実行ファイルを `build/<package>/<ハッシュ>/out` に置き、それより前の cargo が
  `debug/deps` に置いた実行ファイルは、消さずに残る。道具が測る前に回す `cargo clean --package` も `debug/deps` には触れない（小さい crate で、今のハッシュと同じ名前の
  実行ファイルを `deps` に置いて測っても残った）。古い実行ファイルは走らないが、作ったときのソースの行番号を持つので、
  その行が「通っていない行」としてレポートに載り、今のソースのコメントや空行に当たる変えた行が、テストの通らない行として数えられて commit が止まる。
  今の分は同じ実行の中で道具が消して build し直す（cargo 1.100.0・cargo-llvm-cov 0.9.1 で測った）ので、消しても build は増えない。消した数は `· ` の行で出す。
  調べられない・消せないときは何もせず、判定は今までと同じ。
  理由と却下した案は、agents-harness の docs/decisions/languages.md の「カバレッジの測定は、測る前に、workspace の target の古い build の実行ファイルを消す」にある。

派生リポジトリは、`[git.pre_commit] steps` に `bootstrap coverage` の工程を書く（届ける docs/harness/overview.md の例にある）。commit 前の runner は言語を
知らないので、書かなければ何も測らない。この工程は測定そのものがテストの実行を兼ねるので、同じテストを回す別の工程（`cargo test` など）は
置かない（二重に回る）。CI には、道具を入れる `bootstrap coverage --install` の工程を置く（届ける CI の例にある）。

ハーネスのリポジトリの `check --harness` は、Rust のテストを 1 つの工程で回し、テストの実行ファイルを 8 個ずつ同時に起動する。
工程は、道具が在る clone では計測つきの `rust-coverage`（`harness coverage --always --parallel`）、道具が無い clone と、道具を入れる前の CI では
`rust-test` で、測れないマシンでもテストは全部回る。同じテストを回す工程は別に置かない（二重に回る）。`rust-coverage` は
git の変数を渡して起動する唯一の工程で、`rust-fmt` と `rust-clippy` は変わらない。`--parallel` はハーネスのリポジトリ自身のためのもので、派生リポジトリの
`harness coverage` は付けない。回し方と実測は agents-harness の docs/decisions/languages.md の「check --harness のテストは実行ファイルを 8 個ずつ同時に回す」にある。
点検の C34 は、道具が入っていない clone を `partial` にして入れるコマンドを出す（点検の終了コードは 1 になるが、commit 前の検査は
道具が無いことを失敗にしない）。道具を入れる工程は CI の workflow に置く（置かないと、道具が無いまま `partial` で赤くなる）。

下位コマンドの引数は `--always`（変えた行が無くても測る。この工程がテストの実行を兼ねるとき）・`--strict`・`--install`・
`--parallel`（ハーネスのリポジトリの `check --harness` 用）・
`--lcov <ファイル>`（測らず、渡したレポートで判定する）。決めた理由と却下した案は agents-harness の
docs/decisions/languages.md の「テストのカバレッジは変えた行の割合で commit の前に止め、全体の割合と前の値は止める条件にしない」などにある。

# コードの大きさの検査

ファイルが大きすぎる・関数が長すぎる・引数が多すぎるコードが増えても、commit 前の検査にも点検にも CI にも出なかった。そこで、
在る言語のコードの大きさを `harness size` が測り、限度を超えるものを止める（agents-harness の crates/agents-harness/src/size/）。
言語ごとの表は agents-harness の crates/agents-harness/src/languages/size.rs の `SIZES` が正本で、文書には書き写さない
（→ [文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。いまの言語は Rust と
TypeScript で、別の言語は表に行を足し、測り方を足す。

- 項目は 3 つ。ファイルの大きさ・関数の長さ・関数の引数の数。限度の既定と、キーの意味は agents-harness の
  crates/agents-harness/src/config/defaults.rs の `size()` が正本で、設定は `[size]`（共通の限度）と `[size.<言語>]`（言語ごとの限度。
  0 は共通の限度に従い、負の数はその言語でその項目を判定しない）に書く。数え方は言語ごとに測り方が持ち、Rust は
  agents-harness の crates/agents-harness/src/size/rust/count.rs、TypeScript は agents-harness の src/agents_harness/code/sizeMeasure.ts が正本。
  どちらも、空白の行とコメントの行は数えない。
- 引き金は表の `presence`。Rust は `Cargo.toml` の追跡ファイルで、TypeScript は Node の言語ガード（→
  [判定は 1 か所](#判定は-1-か所)）。その言語が無ければ有効にならず、何も出さない（→ [言語が無ければ黙って通す](#言語が無ければ黙って通す)）。
- 測り方は言語が持ち、測った事実を 1 つの JSON の形で核に渡す。限度に当てて止めるのは核で、言語に依らない。
  - Rust: ファイルの大きさは行を数えるだけで、道具が要らない。関数の長さと引数は `cargo clippy`（toolchain の clippy の component）の lint に、限度を渡して測る。
  - TypeScript: 同梱の検査器を bun で回し、clone の `typescript` の package で構文木から測る。どの項目も検査器が要る。
- 除外は `[size.exempt]` にパスと理由を書く。理由は、ファイルが意味空間を 1 つだけ持ち、分けても 1 関数・1 型ごとのファイルができるだけ、の場合に限る。
  理由が空の行と、ファイルがもう限度を超えていない・無い・数えない行は、要らない行として止める。
- 止めるのは、限度を超えたものがあるとき・除外の表に要らない行があるとき・測定そのものが落ちたときだけ。道具が無いことは失敗にしない
  （→ [道具が無いマシンで赤くしない](#道具が無いマシンで赤くしない)）。測っていないものと入れ方を 1 行出して通す。その行は行頭を `— ` にする。
  Rust は clippy が無くてもファイルの大きさを判定する。TypeScript は bun か `typescript` が無ければ、何も測っていないと言う 1 行を出して通る。

派生リポジトリは、`[git.pre_commit] steps` に `bootstrap size` の工程を書く（届ける docs/harness/overview.md の例にある）。commit 前の runner は言語を
知らないので、書かなければ何も測らない。cargo を使う工程どうしは、同じ lane に置いて直列に回す（届ける docs/harness/overview.md の例は、`coverage` と同じ lane にしている）。
点検の C35 が、工程が書かれているか・道具が在って起動するかを見る。道具が入っていない clone と、言語が在るのに工程が無い clone は `partial` になり、
入れるコマンドか足す工程を出す（点検の終了コードは 1 になるが、commit 前の検査は道具が無いことを失敗にしない）。`[git.pre_commit] steps` が空の clone は、
工程を確認しない（空なことは C13 が言う）。

CI に、道具を入れる工程は置かない。`size` に導入の口は無く、clippy は toolchain の component、`typescript` は clone の依存で、どちらもハーネスが入れる道具ではない
（`coverage --install` は、カバレッジの道具をハーネスが宣言して入れるので在る）。CI の `check` は、`steps` に書いた size の工程を回す。道具が無ければ 1 行出して通り、
点検の C35 が入れ方を出す。決めた理由と却下した案は agents-harness の docs/decisions/checks.md の
「コードの大きさの検査は言語に依らない下位コマンド size にし限度は size の節に置く」と、docs/decisions/doctor.md の
「コードの大きさの検査の点検は項目 C35 にし、道具の要る言語だけ道具を見て、派生リポジトリでは size の工程の有無も見る」にある。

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
