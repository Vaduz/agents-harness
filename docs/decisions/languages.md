# languages — 言語ガード・lint・TypeScript の道具・node の決定

TypeScript の検査器（exports・cycles・mocks・deps）を bun で起動する形と、その判定表を回す場所、派生リポジトリの Node の
手順（断片の scripts と pre-commit の例）に関する決定を残す。TypeScript の検査器は、別のリポジトリで足した検査の形を
受け継いでいるので、受け継ぎ元の決定も、ハーネスの決定に関わる内容だけを 1 文で含める。言語ガードの規則の本文は
`src/agents_harness/docs/languages.md` にあり、ここには、なぜそう決めたかだけを書く。

# 引数なしの bun test は .agents/ を走査せず 0 件で終わるので、./ を付けた絞り込みで確認する

- 症状（実測）: 2026-09-19、agents-template で scripts/ を .agents/ の下へ移したとき、ドットで始まるディレクトリを
  飛ばす道具があることを 4 つの道具で測った。bun 1.4.2 で、引数なしの bun test は .agents/ を走査せず、先頭が . の
  引数は置き場ではなく絞り込みとして読まれる。同じ clone で、./ を付けた指定は 65 件通り、付けない指定は 0 件で終わった（終了コードは、移動の作業の記録では 0、同じ日の bun 1.4.2 の再測定では 1）。
  TypeScript の対象が 18 件から 0 件に落ちる形も測った。eslint と prettier はそのままで拾え、型検査の対象指定と
  bun test には明示が要った。同じ日に、README の `[git.pre_commit]` の例の unit の行（引数なしの bun test）が、
  README どおりに作った派生リポジトリで 0 件・終了コード 1 になり、.ts を 1 つも commit できないことが分かった。
  この罠は、移動の作業での実測、移動後の確認、README の例と 3 度目だった。
- 決定: README の例は、README どおりに作った直後の派生リポジトリで commit できる形にする。unit の step は、例の中で
  コメントアウトし、罠（引数なしの bun test は .agents/ を見ないこと、.agents/ の下を指すときは ./ が要ること）を
  その場に書く。罠を文書だけで持たず、README の例を派生リポジトリに写して実際に commit する工程を check-derived に
  足し、例が動かなければ落ちる形にする。検査の対象指定を直したときは、道具ごとに、わざと壊して落ちることと、実行された
  件数が移動前と同じことを見る（対象が 0 件でも終了コードは 0 になりうるため）。
- 理由と却下した案: 罠の実測は文書に残してあったのに、例のほうは直っていなかった。読む人の注意に頼ると 4 度目が起きる。
  却下した案: 例を bun test に ./.agents/scripts を付けた形にする案（同梱の検査器のテストを派生リポジトリの commit のたびに
  回すことになり、派生リポジトリ自身のテストが壊れても緑のまま通る。同梱のテストは check-derived が見るので重複する）。
  例から unit の行を完全に消す案（lane の見本が例から消えるため、コメントアウトにした）。
- 出どころ: 2026-09-19。ユーザ（scripts/ の移動を決めた）。例の直し方は Worker が選び、Organizer が確認した。

# 断片の scripts は設定の置き場を引数で名指す

- 症状（実測）: 2026-09-27、agents-template の clone にハーネスの実行ファイル（当時は wheel）を入れて init した clone で README の
  Node の手順を踏むと、派生リポジトリの check:format が終了コード 123 で落ちた。README の手順は、断片のうち scripts と
  devDependencies だけを package.json へ写すので、断片の最上位の prettier の指定（設定の置き場）が届かず、既定の整形で
  派生リポジトリの eslint の設定ファイルが「違う」と出た。format と check:format の 2 つの scripts に設定の置き場を
  足すと通ることを、写しで確認した。
- 決定: `src/agents_harness/package.fragment.json` の format と check:format の scripts に、整形の設定の置き場を
  `--config` で名指す。最上位の prettier の指定は外す。断片は scripts と devDependencies だけが派生に写るので、設定の
  置き場は scripts の引数（`-c`・`--config`・`-p`）で名指す。判定表に、断片が scripts と devDependencies だけで足りる形かを
  見る対を置く。落ちる例は 3 つで、check:format から `--config` を外す・最上位に prettier を足す・lint の設定を置き場の外に
  向ける。
- 理由と却下した案: 断片の最上位のキーは派生リポジトリへ届かないので、そこに置いた設定は派生リポジトリでは効かない。
  届く場所（scripts）に置く。却下した案: 最上位の prettier の指定を残す形（写す手順が scripts と devDependencies に
  限られるので届かない）。
- 出どころ: 2026-09-27。Organizer（Worker の実測を受けて起票し、検証して閉じた）。
- 追記（2026-12-30。`src/agents_harness/package.fragment.json` の `_comment` から移した経緯）: 断片の `devDependencies` は、同梱の `.ts` とそのテストが派生リポジトリの clone にあった頃の宣言を引き継いでいる。

# TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する

- 症状（実測）: 2026-10-01、最初のバージョン（v1.0.0）の exports・cycles・mocks・deps の下位コマンドは実装が無く、
  終了コード 2 で終わった。設計（TypeScript の検査器は TypeScript のまま bun で起動し、.ts をバージョンごとの cache の置き場に
  書き出して bun に渡す）が実装されていなかった。検査器が import する _lib の 2 本（git・options）も同梱の一覧に無かった。
  clone の外の置き場から起動すると、bun 1.4.2（このマシンの WSL2）は「Cannot find package 'typescript'」で 1 になり、
  `NODE_PATH` に clone のルートの node_modules を付けると解けた。TypeScript の別のリポジトリは自前の写しを使っていて、この
  欠けには当たらなかった。
- 決定: 同梱した .ts（入口と _lib の 2 本）を、`XDG_CACHE_HOME`（無ければ HOME の .cache）の下の agents-harness/<バージョン>/ に書き出す。
  中身が違うファイルだけを一時ファイルから rename で書き直す。mise が宣言したバージョンの bun で起動し、bun が無いときは入れ方を
  出して 127 で止める。--help は bun なしで答える。`NODE_PATH` の先頭に clone のルートの node_modules を足して渡す。
  doctor の C16 から C19 の判定は変えない（後の決定が、doctor が C16〜C19 を回して判定する形に変えた。→ [doctor は Node の検査を実際に回して終了コードで判定する](./doctor.md#doctor-は-node-の検査を実際に回して終了コードで判定する)）。
- 理由と却下した案: package の中から起動した検査器は、派生リポジトリの typescript を引けない。`NODE_PATH` はその直しで、
  Organizer が承認した。判定表は、bun が無いマシン・偽の bun・本物の bun の 3 組を置く。
  typescript を import する 3 つを本物の typescript で回す組は、ネットワークが要るので入れなかった（手での確認が根拠）。
  却下した案: 検査器を `NODE_PATH` を足さない形で起動する案（typescript を引けない不具合が残る）。
- 出どころ: 2026-10-01。Organizer（Worker の案を承認した）。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - TS の検査器と node_modules（2026-10-01、このマシンの WSL2。bun 1.4.2）。typescript を node_modules に入れた
    仮の Node の clone（bun の導入の cache は一時ディレクトリに向けた）で、検査器の .ts（code・deps・_lib）を clone の外の置き場から起動すると、
    exports は「Cannot find package 'typescript'」で 1 になった。同じ置き場から
    `NODE_PATH=<clone>/node_modules` を付けて起動すると解けて、1 件の未使用の export を正しく出した。clone の node_modules/.cache の下に
    置いても解けた。deps は typescript を import しないので、どの置き場からも動いた。
- 追記（2026-12-29。docs/package.md から移した事実）:
  - Node の道具を消す手順 — TypeScript の検査器は package に入り、派生リポジトリの clone には無いので、派生リポジトリが
    消すものは無い。README の `git rm` の手順と、それを見る点検は役目を終えた。動かすかどうかは言語ガードが決める。

# TypeScript の判定表は tests/ に置き ts-unit の工程で回す

- 症状（実測）: 2026-10-04（bun 1.4.2・WSL2）、ハーネスの TypeScript の検査器の判定表 4 本（65 件）は、検査器を src/ へ
  分けた移動以来、4 本とも読み込みに失敗していた。import が隣のファイルを指したままで、cd tests && bun test は
  「Cannot find module」で 0 pass・4 fail・終了コード 1 だった。相対パスを直すだけでは、typescript を import する 3 本から
  見た祖先に node_modules が無く、bun test は `NODE_PATH` を読まない（bun 1.3.14 から 1.4.2 で同じ。ファイルを直接起動する
  bun は読む）ため解決できなかった。CI にも commit 前の検査にも bun test の工程が無く、落ちていることが表に出ていなかった。
  判定表の中身は腐っておらず、ルートの node_modules を tests/node_modules への symlink にして回すと 65 pass・0 fail だった。
- 決定: 判定表は tests/ に残し、import を src/ の実体への相対パスに直す。ルートの node_modules を tests/node_modules への
  symlink にする処理を tests/package.json の postinstall に置く（ルートに本物の node_modules があるときは触らない）。
  .gitignore の node_modules/ を node_modules に直す（git 2.43.0 で、末尾に / があると symlink が追跡前の表示に出ることを
  測った）。check --harness の lint の lane に ts-unit の工程を足し、tests/node_modules が無い clone では「回していない」を
  1 行出して 0 で終わる。
- 理由と却下した案: 判定表を tests/ に置き、src/ の実体を相対パスで import する決定は既にあり、コードがそれに従って
  いなかった。ルートに package.json を置かない（言語ガードの目印は package.json だけ）ので、symlink で解く。
  この工程は 65 件が回ったときも、依存が無くて回さなかったときも同じ表示になるので、検証する clone では先に bun install を
  打つ。却下した案: 判定表を src/ の隣へ戻す案（既存の決定を覆し、同梱から *.test.ts を外す手当てと package.json の置き場の
  決め直しが要る）。tests/bunfig.toml の preload で解決を差し替える案（実測で効かなかった）。工程を CI にだけ置く案（CI を起動する
  まで落ちたことが分からず、install 済みの clone で commit のたびに回る形のほうが早く気づける）。
- 出どころ: 2026-10-04。Organizer（Worker の案を承認し、検収した）。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - 対象の件数の実測（bun 1.4.2、agents-harness の clone）— `bun test ./tests` は 4 ファイル 65 件、`bun test ./tests/code` は 3 ファイル
    45 件で、どちらも exit 0。指定が狭くても通ることを示す。

# typescript を要る検査器は bun を起動する前にバージョンを見る

- 症状（実測）: 2026-10-04（bun 1.4.2・WSL2）、派生リポジトリの clone に typescript が無いと、検査器は祖先に node_modules の無い
  cache の置き場から起動され、bun の自動の導入が registry の最新の typescript（7.0.2。2026-07-08 公開）を取った。7 系の
  npm package は JavaScript の API（createSourceFile など）を持たないので、検査器は TypeError で終了コード 1 になり、
  「typescript を入れる」という案内は出なかった。clone の typescript が 7 系のときも同じだった。5.9.3 と 6.0.3 の clone では
  exports・cycles・mocks の 3 つが動いた。deps は typescript を import しないので影響しない。自動の導入は、ユーザの bun の
  cache に書く。
- 決定: exports・cycles・mocks の 3 つは、bun を起動する前に、bun と同じ順（書き出した入口の祖先の node_modules、次に
  `NODE_PATH`）で typescript の package.json を探してバージョンを見る。無いときは入れ方を出して 127、5 系か 6 系でないときは見つけた
  場所とバージョンを出して 1 で止め、どちらも bun を起動しない。4 つとも `--no-install` を付けて bun を起動し、食い違った形でも
  registry の最新を取らず、ユーザの bun の cache に書かない。断片の typescript の範囲は ^5.0.0 のままにする。
- 理由と却下した案: 終了コードを 127 にするのは、同じ下位コマンドで bun が無いときの 127 と揃えるため。言語ガードの
  「道具が無いマシンで赤くしない」（入っていないことを失敗にしない）とは対立するが、この下位コマンドはユーザが自分で
  入れた検査から起動されるので、止める側を採った（Organizer の判断）。範囲を広げない理由は、6 系で check-derived を回して
  いないため。広げるときは、typescript-eslint の peer（6.1.0 未満）に合わせた範囲にし、先に 6 系で確認する。
  却下した案: 確認だけを置く形（食い違ったときに自動の導入が働き、TypeError に戻る）。`--no-install` だけを置く形（7 系の clone の
  TypeError と、無いときの案内が出ない）。検査器の側で typescript を動的に import してバージョンを見る形（3 本の import を書き換え、
  判定表の import にも響く）。
- 出どころ: 2026-10-04。Organizer（Worker の案に対して判断した）。
- 補足（2026-11-17。上の 2026-10-04 の記録は直さず、読み方だけを足す）: 上の「3 つ」は、2026-10-04 に測った時点の
  exports・cycles・mocks を指す。コード（`crates/agents-harness/src/node_checks.rs` の `NEEDS_TYPESCRIPT`）が
  typescript を要るとして扱う検査器は、これに size を加えた 4 つで、今の `docs/architecture.md` も 4 つと書く。size も、
  bun を起動する前にバージョンを見る対象である。範囲を広げない理由と、7 系への対応の決定は、次の記録にある。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - clone に typescript が無い・7 系のときの TS の検査器（2026-10-04、このマシンの WSL2。bun 1.4.2。debug の build の
    1.1.0。HOME・XDG_CACHE_HOME・BUN_INSTALL_CACHE_DIR を一時ディレクトリに向け、registry に届く形）。
    - clone に node_modules が無いと、exports は bun の自動の導入で typescript 7.0.2（registry の latest。2026-07-08 公開）を
      BUN_INSTALL_CACHE_DIR に入れ、code/repoScan.ts の「TypeError: ts.parseConfigFileTextToJson is not a function」で 1 になった。
    - 同じ入口を `bun --no-install` で起動すると「Cannot find package 'typescript'」で 1 になり、cache に何も書かなかった。
    - clone の node_modules に 5.9.3 か 6.0.3 を入れると exports・cycles・mocks の 3 つとも動き、7.0.2 では 3 つとも TypeError で 1 になった。
      7.0.2 の package の入口（package.json の exports の `.` は lib/version.cjs）は createSourceFile と parseConfigFileTextToJson を
      持たない（5.9.3 と 6.0.3 は持つ）。
    - typescript を引く順は、書き出した入口の祖先の node_modules（その下に 7.0.2 を置くと、NODE_PATH の 5.9.3 より先に引いた）、
      次に NODE_PATH の先頭からだった。
    - typescript-eslint の latest（8.71.0）の peerDependencies の typescript は `>=4.8.4 <6.1.0` だった。

# typescript 7 系へは対応せず、7 系で動くようになるまで今のままにする

- 症状（実測）: 2026-11-17（bun 1.4.4・node 26.12.1・WSL2）に調べた。
  - 7 系の package: `npm view typescript dist-tags` は latest が 7.0.2（2026-07-08 公開）、beta が 7.1.0-beta（2026-10-20）。
    6 系の最後は 6.0.3（2026-04-16）で 6.1 は無く、5 系の最後は 5.9.3。7.0.2 の `exports["."]` は `version` と
    `versionMajorMinor` の 2 つだけを出し、bun でも node でも `createSourceFile` は `undefined` だった。7.1.0-beta も同じで、
    7.0.2 に在った `unstable/` の接頭辞が外れ、7.0.2 の呼び方は動かなかった（呼び方の直し方は測っていない）。
    `unstable/sync` は bun で `TypeError` になり node で動き、`unstable/async` は両方で動いた。7.0 の公式の記事は
    「it does not ship with an API」「We expect TypeScript 7.1 to ship with a new (and different) API」と言い、
    7.1 beta の記事は API の安定度を書かず、正式版を「a Release Candidate in about a month from now, followed by a final release shortly thereafter」
    （日付なし）と言う。5 系・6 系の保守の方針は、どちらの記事にも無く、読めていない。
  - ハーネスの側: 判定表（`tests/`）を複製に写して typescript だけ替えて回すと、6.0.3 で 113 通過・0 失敗（5.9.3 と同じ数）、
    7.0.2 で 60 通過・53 失敗（`ts.ScriptTarget.Latest` などが `undefined`）だった。7.0.2 の clone で exports・cycles・mocks・size は
    案内を出して終了コード 1 で止まり、deps は 0 だった。6.0.3 の clone では 4 つとも動いた。`check-derived` は 6 系で回していない。
  - 派生リポジトリの実運用の裏付け: このマシンで同梱の検査器が 6.0.3 で動いている実例は、同梱の size だけを commit 前の検査で
    使う 1 つの派生リポジトリだけである。同梱の exports・cycles・mocks が 6 系で動くことの裏付けは、上の複製の実測だけで、
    派生リポジトリの実運用ではない。保守を終えている 1 つの派生リポジトリは、ユーザの指示で調査の対象から外した。
- 決定: 今のままにする。届ける断片の typescript の範囲（`^5.0.0`）・検査器が動く系列（5 系と 6 系）・7 系の clone でのふるまい
  （案内を出して終了コード 1）は変えない。見直す条件は、ユーザの言葉のとおり「7 系でちゃんと動くようになるまで」で、
  版の数字や日付に置き換えない。上の 7 系の状態は、この決定をした時点の実測であり、見直す条件ではない。
- 理由と却下した案: ユーザが決めた原文は「A / 7系でちゃんと動くようになるまで。」で、理由の文は無い。却下した案と、
  却下した時点の状態は次のとおり（却下は、決定が今のままにすることの結果である）。
  - 範囲を 6 系まで広げる案（B。断片を `^5.0.0 || ^6.0.0` などにする）: コードの変更は要らず、6.0.3 で判定表が通ることを測っていた。
    測っていなかったのは、`check-derived` を 6 系で回すこと・公式の 5 系と 6 系の保守の方針・届ける断片の範囲を変えたときの
    既存の派生リポジトリの `package.json` の扱い。
  - 検査器が `@typescript/typescript6`（6.0 の JS API を再出力する package）を import する案（C1）: 検査器 4 本の import だけを
    替えた複製を 7.0.2 の clone で回すと、4 つとも動き、ハーネス自身のリポジトリでは 5.9.3 の出力と差が無かった。
    測っていなかったのは、判定表をこの package で回すこと・`check-derived`・Windows・この package の長期の保守
    （6.0.2 で更新が止まる見込みかは読めていない）。
  - 検査器を 7 系の API で書き直す案（C2）: 7.0.2 の `unstable/async` で構文木は引けたが、検査器が要る範囲の API は試していない。
    7.0.2 と 7.1.0-beta で呼び方が変わっており、7.1 の RC と正式版でさらに変わる可能性がある。書き直しの量は 4 本と `_lib` に近く、
    5・6 系と 7 系を 1 つの断片で通すと旧 API と新 API の 2 系統になる。
- 出どころ: 2026-11-17。ユーザ（4 つの案を示した調査を読んで決めた）。

# 未使用 export の検査は import の辺で見て、テストからの利用も数える

- 症状（実測）: 別のリポジトリで、2026-07 に「自ファイルの中でしか使わない値の export を外す」案を出したが、洗い出しに使った
  単語 grep（宣言以外の参照がファイル外に無いこと）は、たまたま export したままのものと、共有語彙として意図して export して
  いるものを区別できず、対象のうち管理画面の側は全部後者だったので取り下げた。2026-09-06 の自前の走査は、外から import
  されていない export を 601 件（値 201・型 355・種別不明 45）数えた。道具の比較（ESLint 10.8.1・TypeScript 6.0・1386 ファイル）
  では、knip 6.34 は型を報告せず（74 件、自前は 348 件）、entry の書き方で結果が 282 件と 531 件に振れた。eslint-plugin-import-x
  4.17 は ESLint 10 で、削除済みの内部 API に依存して何もせず（違反 0 件に見える）、動く環境でも 161 秒・4.2 GB だった。
  自前は 1.37 秒・247 MB で、追加の依存が無い。
- 決定: export は他のファイルから import されていることを規則にし、テストからの import もユーザに数える。値の違反をゲートにし、
  型はゲートに入れない（Deps や props の型は、呼び手がオブジェクトを構造的に渡すので import されない）。値か型かが構文だけでは
  決まらない再エクスポートは、種別不明として別に数える。TypeScript の別のリポジトリで足した検査の形（import の辺を数える自前の
  走査）を、ハーネスの TypeScript の検査器 exports（`src/agents_harness/code/check-exports.ts` と
  `src/agents_harness/code/exportGraph.ts`）が受け継いだ。
- 理由と却下した案: 単語の出現で照合すると同名の別のシンボルに倒れるが、import の辺で照合すればそうならない。テスト専用の
  export を残す決定とも両立する。却下した案: 自ファイル内でしか使わない値の export を一括で外す案（共有語彙と見分けられない）。
  型の export を外す案（useCase の契約を示す役割がある）。knip と eslint-plugin-import-x を採る案（上の実測のとおり、
  型を報告しない・ESLint 10 で動かない）。
- 出どころ: 2026-07-27（取り下げ）と 2026-09-06（検査）。別のリポジトリの Worker（Issue の推奨案に沿った）。

# 宣言漏れの import は設定ファイルも走査して検査する

- 症状（実測）: 2026-07-27、別のリポジトリで、使われていない devDependency（eslint-config-next）を外した直後に lint が起動
  しなくなった（Cannot find package）。lint の設定ファイルが import するパッケージ（@next/eslint-plugin-next）は package.json に
  宣言が無く、外したパッケージの依存として偶然入っていただけだった。参照の機械照合では見えず、worktree の node_modules を
  共有せずに独立して install し、パッケージが不在の状態で lint と build を回して見つかった。npm ci を使う環境では、この
  修正の前は lint が壊れうる状態だった。
- 決定: 設定ファイルが import するパッケージも、package.json に直接の依存として宣言する。宣言漏れの走査の対象に、設定ファイルも
  含める。ハーネスの deps の検査器（`src/agents_harness/deps/check-deps.ts`）は、.ts・.tsx に加えて .mjs・.js も走査する。
- 理由と却下した案: 宣言漏れは lint にも test にも型検査にも出ず、ローカルの node_modules に偶然あるかぎり通る。設定ファイルが
  import する側は、利用側のソースと同じく壊れ方が静かなので、同じ規則で見る。却下した案: 未使用の判定だけで外して終える形
  （起票時の想定。外した瞬間に壊れて初めて気づく）。
- 出どころ: 2026-07-27。別のリポジトリの Worker。

# 宣言漏れの import（phantom dependency）を検査する

- 症状（実測）: 2026-07-27、別のリポジトリで全ソースを走査すると、package.json に宣言の無いまま import されているパッケージが
  あった（MUI の system 層。web の 8 ファイルが、別のパッケージの依存として偶然入っていたものを import していた）。同じ形
  （設定ファイルの import の宣言漏れ）で lint が壊れた直後で、これを検出する検査が無かった。
- 決定: package.json に宣言の無い import を、commit 前の常時のゲートで検査する。宣言を外した状態で走らせると、設定ファイルの
  宣言漏れ（lint が壊れた形そのもの）を、壊れる前に検出することを実測し、判定表に再現の例を入れた。実行は 0.2 秒で、
  lint・型検査・文書の検査と同じ工程で並走する。対象外は、相対パス・tsconfig のエイリアス・Node の組み込みと、bundler や
  runner が解決する仮想モジュールの表（`src/agents_harness/deps/phantomDeps.ts`。Next.js が vendor して alias する
  `server-only` と `client-only` など）。仮想モジュールが増えたら、この表に足す。TypeScript の別のリポジトリで足した検査の
  形を、ハーネスの deps の検査器が受け継いだ。
- 理由と却下した案: 宣言漏れは lint でも test でも型検査でも検出できない。`server-only` は npm パッケージとして install
  されておらず、宣言しても alias が優先されるので、宣言せず除外する。静的な走査なので、動的 import の変数指定と、設定ファイル
  の中の文字列で指すプラグイン名は拾えない。却下した案: 宣言されているのに使われていない方向を見る検査（peer 依存や
  CLI 経由の利用で誤検出が多い）。
- 出どころ: 2026-07-27。別のリポジトリの Worker。

# 宣言漏れの検査はコードの位置だけを読み、取りこぼし側に倒す

- 症状（実測）: 2026-07-27、別のリポジトリで、走査系のスクリプトに、行が import で始まるかを文字列で判定する式を書いたところ、宣言漏れの
  検査が、文字列リテラルの中身を import 文と読み、実在しない「モジュール名」（コードの断片）を宣言漏れとして報告して
  commit の常時のゲートを止めた。エラーの文面が実在しないモジュール名を出すので、原因が読み取れなかった。
- 決定: 指定子の抽出を、全文の正規表現から、コードの位置だけを読む小さな走査に替える。行コメント・ブロックコメント・
  テンプレートリテラル・正規表現リテラルの中身は読み飛ばし、文字列リテラルは、直前が from・import・require の括弧のときだけ
  指定子として数える。メソッド呼び出しの from は拾わない。複数行の import は従来どおり拾い、動的 import も拾えるようになった。
  コメントの中の型だけの import は対象外になる。誤検出で commit を止めるより、取りこぼしを選ぶ。ハーネスの deps の検査器
  （`src/agents_harness/deps/phantomDeps.ts`）が同じ走査を受け継いでいる。
- 理由と却下した案: 旧実装と新実装を全 590 ファイルで突き合わせると、差が出たのは検査器自身の 2 ファイルだけで、いずれも旧実装が
  ゴミを出していた側だった。実在する import の取りこぼしは 0 件。AST ではなく文字の走査なので、限界がある（直前の文字から
  正規表現リテラルかを決める経験則で外れる形、キーワードと文字列の間にコメントを挟む書き方、テンプレートの中の require）。
  その限界は取りこぼし側に倒れる。却下した案: Issue の提案のうち、抽出を行頭の import・export 文だけに限る形（コードの位置だけを読む走査にして、複数行の import を従来どおり拾い、動的 import も拾えるようにした）。
- 出どころ: 2026-07-27。別のリポジトリの Worker。

# 未使用 export は 0 件を保ち、許可表に理由を書く（baseline 表は作らない）

- 症状（実測）: 2026-09-06 から 07、別のリポジトリで、未使用 export の検査を入れた時点で値の違反が 201 件残っており、そのまま
  落ちる形にすると全 commit が止まるので、報告だけの検査として置いていた。「検査はあるが誰も見ない」状態で、似た道具が 2 つ
  並んでいた。
- 決定: 値の違反を 0 件に掃除し、検査を commit 前の静的解析の工程に載せる。既定は落ちる形で、報告だけ見たいときは
  `--no-fail`。文字列経由で引かれる名前だけを、理由を付けた許可表に足す（現状は空）。baseline 表は作らない。型はゲートに
  入れない。掃除は、自ファイルの中でしか使わない export から export を落とす機械的な変更で行い、export を外した結果、未使用
  変数の lint が本物の dead code を 12 件拾った。旧来の単語照合の道具は、上位互換の検査ができたので削除した。ハーネスの
  `src/agents_harness/code/check-exports.ts` は同じ形（許可表は空で、baseline 表を作らない注記を持つ）を受け継いでいる。
- 理由と却下した案: baseline 表は、既存の違反を許したまま残す恒久的な瘤になる。許可表は、機械が辺を見られない名前だけを
  入れる。却下した案: baseline 表で既存の 201 件を許す形（上のとおり）。報告だけの検査のままにする形（誰も見ない）。
  型の違反までゲートに入れる形（構造的に渡る型は import されない）。
- 出どころ: 2026-09-06。別のリポジトリの Worker（Issue の解法に沿った）。

# 親が子を組み立てながら子が親の部品を引く両向きの import を検査で止める

- 症状（実測）: 2026-09-07、別のリポジトリで、ファイルを `<名前>/<意味空間>` の子へ分けた結果、.tsx の親が子を組み立てながら
  子が親の共通部品を引く両向きの import が、Issue の数え方で 11 組、型だけの import を含めると 14 組できていた。今は動く。
  ESM の循環は、子がモジュール評価時（トップレベル）に親の値を読んだときだけ TDZ で実行時に落ち、tsc では見えない。
  止める仕組みが無かった。層で見ても、下の層が上の層を import する向きだった。
- 決定: 親と子の両方が使う共通部品は、親ではなく子へ出し、親は下向きにしか import しない。親が子を組み立てているのに子も
  親を引いている、辺が両向きにある組だけを検査で落とす。子が親を引くだけで、親が語彙だけを持ち子を引かない形は通す。
  型だけの import の辺も数える。見るのは親子だけで、兄弟どうしやもっと長い循環は対象外とし、判定表に境界を書く。
  ハーネスの cycles の検査器（`src/agents_harness/code/moduleCycles.ts` と `src/agents_harness/code/check-cycles.ts`）が、
  走査を exports と共有して同じ判定を受け継いでいる。
- 理由と却下した案: 一方向で落とす実装にすると、語彙だけを持つ親（子が親の型を引く形）が全部赤くなり、既存の形と矛盾する。
  型だけの import を除外すると、`import { type X }` と `import type { X }` の書き分けで判定が変わり、規則が守りにくくなる。
  走査を exports と共有すれば、解決規則を 2 か所に持たない。却下した案: 循環を許すと決めて規則を散文に置く案（機械で見られない。
  子のトップレベルで親の値を読まない規則は、散文では守れない）。eslint-plugin-import-x の no-cycle を入れる案（新しい依存が要り、
  他のゲートと同じ import グラフを使えない）。
- 出どころ: 2026-09-07。別のリポジトリの Worker（Issue の推奨の案 1 に沿った）。

# mock の factory が返す名前は相手に実在するか検査する

- 症状（実測）: 2026-09-07、別のリポジトリで、`<名前>.ts` を `<名前>/<意味空間>.ts` に分けて関数が別のモジュールへ移ると、
  テストの mock がモジュールのパスで効くため外れる形を 2 回踏んだ。1 回目は、本体が移し先から直接引くようになったので mock が
  当たらず、黙って本物が走り、rollback のテストが失敗を注入しないまま通った。2 回目は、まるごと差し替えていた関数が移った
  時点で本物が docker を叩き、3 件落ちた。1 回目は単体テストが緑のまま検証が抜けるので危ない。
- 決定: mock の factory が返すキーが、解決先のモジュールの export に在るかを見る検査を置く。相手に無いキーは、かつて在った
  関数が移ったか消えたかで、その mock はもう何も差し替えていない。見つけたら落とす。返すキーが静的に決まらない形
  （importOriginal を取る形・スプレッドを含む factory・計算されたキー・factory を渡さない mock）は対象外にする。走査と
  解決は exports・cycles と共有する。ハーネスの `src/agents_harness/code/mockTargets.ts` と
  `src/agents_harness/code/check-mocks.ts` が同じ判定を受け継いでいる。対象外の形は機械が止められないので、関数を別の
  モジュールへ移したら、その旧パスを mock しているテストを grep で探し、mock の対象を移し先へ分けて、factory が返す名前の
  実在を目で見る手順を、テストの文書に書く。
- 理由と却下した案: 実測は、mock が 8 か所のうち静的に読める 7 か所で緑になり、名前を 1 つ改名すると名指しで落ちた。
  黙って本物が走った 1 回目の形はまさに importOriginal を取る形で、この検査では止まらないので、手順で補う。却下した案: 逆向き
  （相手には在るが mock が差し替え忘れている名前）を落とす案（正当な部分的な mock の誤検出になる）。スプレッドを展開して
  キーを解決する案（importOriginal の戻りを静的に追う費用が、得られる検出に見合わない）。
- 出どころ: 2026-09-07。別のリポジトリの Worker（Issue の解法の 1 と 2 の両方）。

# 派生リポジトリの Node の検査はコマンドを登録して回し、同梱の検査器はフラグで調整する

- 症状（実測）: 2026-10-19、ある派生リポジトリの main（3a37d86）を `git clone --depth 1` して `bun install --frozen-lockfile` した scratch の clone で、main の 7966477（v2.13.0）の
  build の同梱の検査器を回した（追跡ファイル 4,246・bun 1.4.3）。`harness exports` は値の export 150 件で終了コード 1。そのうち 149 件は Next.js が名前で読む規約の export
  （`dynamic` 59・`POST` 31・`GET` 25・`metadata` 11・`generateStaticParams` 11・`generateMetadata` 10・`onRequestGet` 2）で、どれも他のファイルから import されないのが正しい。案内は「check-exports.ts の
  ALLOW に足す」だったが、そのファイルは実行ファイルに同梱され、派生リポジトリの clone には無い。同梱の exports は `--next-dirs` と `--pages-functions-dir` を持ち、
  `--next-dirs web,admin` で値 2、さらに `--pages-functions-dir web/functions` で値 0・終了コード 0 になった。ただし、フラグを書く場所が無く、`--help` にも出なかった。deps の
  除外（`BUNDLER_PROVIDED`）と exports の ALLOW は、フラグでも渡せなかった。cycles・mocks・deps は指摘 0 件・終了コード 0。同じ clone の doctor は C16〜C19 が 4 つとも missing だった。
  その派生リポジトリは同じ 4 つの検査を自前のスクリプトで回していて（同梱との差は 33〜76 行）、doctor は自前の実装を見ない。同梱の検査器を回す所要時間は、exports 1.03 秒・cycles 0.99 秒・mocks 1.12 秒・deps 0.12 秒。
- 決定: リポジトリが回す検査を、`.config/agent-harness.toml` の `[node.commands]`（検査の名前 → シェルのコマンド）に登録する。名前は exports・cycles・mocks・deps。登録した名前は `[node] checks` に
  書かなくても回していると数える。`harness exports` など 4 つは、登録があればそのコマンドを `/bin/sh -c` で回し（受けた引数は位置引数で渡す）、無ければ同梱の検査器を回す。登録したコマンドが
  `harness <名前>` を呼び直しても自分を起動し直さないよう、登録したコマンドが回っている間は環境変数 `AGENTS_HARNESS_NODE_COMMAND` に検査の名前を持たせ、その名前の登録は見ない。commit 前の
  `steps` は `harness <名前>` を書けば、doctor と同じ登録を使う。同梱の検査器は、調整のために `--allow <パス>:<名前>=<理由>`（exports。理由が空なら拒否する。baseline 表を作らない）と
  `--provided <名前>`（deps）を足し、`--help` と案内（exports と deps の失敗の文面）をこの登録に書くコマンドの形に直す。値が空・知らない名前は T04 が fail にする。doctor が登録を回して判定する形は
  doctor の決定の記録の「doctor は Node の検査を実際に回して終了コードで判定する」にある。
- 理由と却下した案: ユーザの回答は「node import ができないのに、プロジェクトに対して node の実装を書けないのはハーネスの実装の問題」で、形は「シェルを起こして、bun を起動してテストを実行すればいいのでは」、
  派生リポジトリがどう知らせるかは「設定で登録する」。登録は設定の 1 か所にし、`steps` と doctor が同じ登録を使う（同じコマンドを 2 か所に書かない。Organizer の判断）。
  却下した案。
  - 設定の値をフラグに翻訳して bun に渡す案（`roots`・`exports_next_dirs`・`deps_provided` など）: ユーザの回答の形では、フラグをコマンドに書けば足りる。
  - 同梱の部品を派生リポジトリから import できるようにする案。clone へ届ける形は、「検査器は package の中に在って派生リポジトリの clone に置かない」（layout.md）に反し、写しのずれへ戻る。cache の書き出し先の
    パスや symlink から import する形は、パスにバージョンが入り、新しい clone と CI では harness が動くまで無い。npm に公開する形は、新しい配布の経路と release の手順を増やす。
  - 派生リポジトリの .ts を同梱の検査器が動的に import する拡張モジュールの案: 契約（引数の形とバージョン間の互換）を持ち続ける費用が要り、実測で要った調整は、規約の置き場・許可表・除外名というデータだった。
    コードで調整したい要求が出たら、登録と両立する形で足せる。
  - `[node] checks` の要素を `{ name, cmd }` の表にする案: `checks` を文字列の並びとして読む箇所（doctor の `wanted_checks`・`unknown_names`、T05、設定の型）が壊れる。別のキーに分けた。
  - `[node.exports]` のような検査ごとの入れ子の表に調整の値を置く案: 設定の点検は表の中へ降りないので、綴り間違いが黙って効かなくなる。
  - package.json の `scripts` の文字列から自前の実装を推測する案: シェルの文字列の解析は壊れやすい（T05 の解析は、ハーネス自身が書いた断片を読むので成り立つ）。
  - `--allow` を足さず、許可表が要るリポジトリに自前の実装を書かせる案: 同梱の部品を import できないので、検査器を丸ごと写すことになり、その派生リポジトリの今の形（写しがずれていく）に戻る。
- 出どころ: 2026-10-19。ユーザ（原文と、形・登録の回答）と Organizer（steps と登録を 1 か所にする・`--allow` と `--provided` を足す）。

# テストのカバレッジは変えた行の割合で commit の前に止め、全体の割合と前の値は止める条件にしない

- 症状（実測）: ハーネスは、テストのカバレッジを測らなかった。テストが足りない処理が増えても、commit 前の検査・点検・CI のどれにも
  出なかった。cargo-llvm-cov 0.9.1 でこのリポジトリを測ると（WSL2 x86_64・32 コア、2026-10-23）、`#[cfg(test)]` を除いて全体 94.11%
  （45,524 行のうち 42,844 行）。直近 40 commit の `.rs` の追加行は 1087 行で、94.1% が通っていた（直近 20 commit は 234 行のうち 92.3%）。
- 決定: `harness coverage` が、commit が足した行（`git diff --cached`）のうち計測された行の、テストが通った割合を見て、
  `[coverage] min_changed`（既定 80）未満なら止める。数えられる変えた行が `[coverage] min_lines`（既定 10）に満たなければ判定しない。
  全体の割合は参考に出すだけで、前の値は保存しない。止める場所は commit の前。最初の言語は Rust で、ほかの言語は表の行と測る
  コマンドで足す。
- 理由と却下した案: 止めるのは、落ちたときに直す先が一意に決まるときだけ（→ [点検とチェック / commit を止める条件](../../src/agents_harness/docs/checks.md#commit-を止める条件)）。
  変えた行の割合は、直す先が通っていない行そのもので、前の値を置く場所が要らない。却下した案: 全体の割合の固定値
  （派生リポジトリごとに水準が違い、どの値でも効かないか全部の commit を止める。直す先も決まらない）、前より下がったら止める形
  （前の値の置き場が決まらない。追跡するファイルは複数の Worker が commit のたびに書き換えて衝突し、追跡しない値は clone ごとに食い違う。
  テストを消した・環境が違うだけでも下がる）、CI で前より下がったら止める形（Organizer が勧めたが、ユーザが commit の前を選んだ）。
- 出どころ: 2026-10-23。ユーザ（止める場所は commit の前・最初の言語は Rust・変えた行の割合・既定の 80% と 10 行）。案と実測は Worker が出し、Organizer がユーザに確認した。
- 追記: `#[cfg(test)]` の項目を除かないと、このリポジトリの全体は 95.94%、除くと 94.11%（2026-10-23 の実測）。

# カバレッジの測定は、環境を空にする判定表が計測データの変数を渡し直して、子のプロセスの分を数える

- 症状（実測）: 判定表の 17 ファイルは、環境を空にしてから `harness` を起動する。そのままでは cargo-llvm-cov が設定する
  `LLVM_PROFILE_FILE` が子に届かず、子の計測データが子の作業ディレクトリの既定の名前（`default_%m_%p.profraw`）で
  仮の clone に書かれて消える。全体が 74.7%（`#[cfg(test)]` を除く）と出て、子を起動して確認する処理（guard の pipeline.rs など）が
  低く出た。作業ツリーに書かれた `.profraw` を「何かを書いた」と見て落ちる判定表が 35 件あり、clone の直下に 116 個残った（Organizer の
  測定、2026-10-23）。
- 決定: 判定表の `env_clear()` の直後に、`common::profile_env()` を渡す（`LLVM_PROFILE_FILE` が設定されているときだけ、それを渡す。
  設定が無いときは何も渡さない）。素の `env_clear()` は、tests/env_clear.rs が止める。実測（18 ファイル・41 か所、同日）: 失敗 0 件・clone に残る
  `.profraw` 0 個・全体 94.11%。
- 理由と却下した案: 通常の `cargo test` に影響が無く、変えるのは判定表の 1 行ずつで、本体を変えない。却下した案: 計測した `harness` の前に
  `LLVM_PROFILE_FILE` を渡し直す sh のスクリプトを挟む案（`current_exe` が挟んだ先を返して 9 件が落ちる）、既定のファイル名を強い記号
  `__llvm_profile_filename` で与える案（rustc が同じ記号を定義していて、リンクが `duplicate symbol` で通らない）、`cfg(coverage)` で
  本体に計測データの置き場を埋め込む案（測定のためだけに本体と unsafe を触る）。数えられないままの分: ハーネス本体が環境を空にして
  起動する子 5 か所（devtools/closed_clone・start・session_actions・watch/io/git・checks/mod）と、bootstrap 越しの経路。
- 出どころ: 2026-10-23。Worker が選び、Organizer が確認した。
- 追記: 定数の評価（`const fn` をコンパイル時に呼ぶ）でしか実行されない行も、実行時には通らないので、通っていない行になる。

# カバレッジの道具は在る言語の clone にだけ、セッションの頭に入れ、llvm-tools はその clone の toolchain に足す

- 症状（実測）: cargo-llvm-cov 0.9.1 は mise の `github:taiki-e/cargo-llvm-cov` で入り、LLVM の道具（llvm-profdata・llvm-cov）は
  rustup の component の llvm-tools で、toolchain の中に入る（2026-10-23。1.99.1 の toolchain で、component が無いと cargo-llvm-cov は動かない）。
  component は mise の宣言（conf.d）に書けない。派生リポジトリの toolchain はハーネスの持ち物ではない。
- 決定: cargo-llvm-cov を配る conf.d に宣言する。在る言語（追跡した Cargo.toml）の clone だけに、セッションの頭で入れる。
  llvm-tools は、ハーネスが `rustup component add llvm-tools` で、その clone の `cargo` が使う toolchain に足す。どちらも
  `[coverage] install = false` で止められる。入れたことと入れられなかったことは 1 行で出す。道具が無い・入れられないマシンでは、
  測っていないことと入れるコマンドを 1 行出して通す（`--strict` を付けた CI だけ落とす）。このリポジトリは、conf.d の rust の
  components にも llvm-tools を宣言する。
- 理由と却下した案: 「道具が無いマシンで赤くしない」と「道具を入れるのはセッションの頭だけ」に合わせる。却下した案: 入れずに表示だけにする案
  （ユーザの判断で却下。道具が入らないまま、止めたい guard が効かない clone が残る）、commit の直前に入れる案（ネットワークの状態で commit の
  可否が変わる）。派生リポジトリの toolchain に component を足すことになる点は、ユーザが了承した。
- 出どころ: 2026-10-23。ユーザ（表示だけでなくハーネスが入れる）。

# check --harness は、計測の道具が在る clone では、Rust のテストの 9 工程を計測つきの 1 工程に置き換える

- 症状（実測）: 2026-10-23、32 コアで、ほかのセッションが動いている状態。`check --harness`（clean な tree）が 165.5 秒で、rust の lane のテスト 9 工程の合計が約 169 秒
  （rust-lib が約 70 秒）。ほかの lane は 1.5 秒以下で並行して終わる。計測つきの 1 回の実行（`cargo llvm-cov --workspace --no-fail-fast`）は 124〜135 秒
  （ソースを触った後も同じ）。テストの 9 工程を残して計測の工程を足すと、約 +130 秒になる。
- 決定: 計測の道具が在る clone（`[coverage] enabled` で、cargo-llvm-cov と llvm-tools が在り、mise が在る）では、`check --harness` の rust の lane の
  テストの 9 工程を、`harness coverage --always` を回す 1 工程 `rust-coverage` に置き換える。`rust-fmt` と `rust-clippy` は残す。道具が無い clone では 9 工程のまま。
  置き換えた工程は git の変数を渡して起動する（変えた行を `git diff --cached` で読むため）。実測（同日）: 置き換えた後の全体は約 130 秒（`rust-coverage` が 125.5 秒）。
- 理由と却下した案: テストを 2 度回さない。道具が無いマシンでテストが回らなくならない。却下した案: 計測の工程を足す案（約 +130 秒）、9 工程のそれぞれを
  `cargo llvm-cov --no-report` に替えて最後に集める案（工程の id と点検の案内が変わらないが、最初に計測データを消す工程と最後に集める工程が要り、工程が増える）、
  道具が無い clone でも計測の工程を回して落とす案（「道具が無いマシンで赤くしない」に反する）。副作用: 点検の項目が案内する「check --harness の
  rust-doc の工程」などの名前は、計測の道具が在る clone では `rust-coverage` の中で回る（案内の文面に足した）。
- 出どころ: 2026-10-23。ユーザ（道具が在る clone では計測つきの 1 工程に置き換える）。
- 追補（2026-12-27）: テストの工程は、道具の有無に依らず 1 つになった（下の「check --harness のテストは実行ファイルを 8 個ずつ同時に回す」）。


# カバレッジの測定が終われば、その実行の計測の生ファイル（.profraw）を消す

- 症状（実測）: 2026-11-13、WSL2・32 コア、cargo-llvm-cov 0.9.1。道具は、テストを回したプロセスごとに `target/llvm-cov-target/*.profraw` を 1 つ書き、
  レポートを書いた後も消さず、次の実行の頭で消す（更新日を 2000 年にした `.profraw` を置いて次の実行を回すと、頭で消えていた）。
  `check --harness` の `rust-coverage` を 1 回回した後、この clone には `.profraw` が 10256 個・8.9 GB 残り、置き場全体は 11 GB だった。
  動いている clone が 3 つなら、使い終えた生ファイルだけで常に約 28 GB を持つ。積み上がりはしない（次の実行の頭で消える）ので、
  次の実行が判定を誤ることはない。
- 決定: 測定の実行が終わったら（通っても・落ちても・時間切れでも。起動できなかったときは除く）、`cargo llvm-cov clean --profraw-only` を 1 回回す。
  消すのは置き場の `.profraw` だけで、集計したデータ（`.profdata`）と build の成果物は残る（次の実行は遅くならない）。消せなくても言わず、
  判定も変えない（次の実行の頭で道具が消す）。`--lcov` で渡したレポートの判定と、道具が無いときは、測定を起動しないので何もしない。
  1 万個を消すのに 1.7 秒（同じ条件）。派生リポジトリの `harness coverage` も同じ経路なので、同じに消す（今の言語は Rust だけ）。
- 途中で打ち切られたとき: ハーネス自身が殺されたときは、生ファイルが残る。次の実行の頭で道具が消すので、判定は誤らない（上の確認）。
- 同じ clone で測定が 2 つ同時に回るとき: 道具が置き場・集計データ・生ファイルを共有するので、もともと互いに独立ではない。小さい crate で 2 つを
  3 秒ずらして回すと、どちらも終わり、レポートの行数も同じだった。掃除は、もう一方がテストを終えてからレポートを作るまでの間に当たれば、
  その分を消す（測っていない。道具の次の実行の頭が、書き終えた分を消すのと同じ形の窓）。同時の実行を排他にするのは、この決定の範囲に入れていない。
- 理由と却下した案: 置き場は道具が環境変数と設定から決める（`CARGO_LLVM_COV_TARGET_DIR` など）ので、消すのも道具自身の `clean` にする。
  却下した案: ハーネスが `target/llvm-cov-target/*.profraw` を直接消す案（置き場が変わると外れ、別の置き場の生ファイルを消す）、`clean --workspace`
  （build も消え、次の実行が遅くなる。`--profraw-only` とは併用できず、警告が出る）、今のまま次の実行の頭に任せる案（終わった後の約 9 GB が、
  次の実行まで clone ごとに残る）。
- 出どころ: 2026-11-13。ユーザ（Issue にして直す）。測定と実装は Worker。
- 追記: 計測用の build は debug 情報を付けずに小さくする。2026-10-23 の実測で、5.9 GB が 4.6 GB になった。

# カバレッジの測定は、測る前に、workspace の target の古い build の実行ファイルを消す

- 症状（実測）: 2026-11-24、WSL2・32 コア、cargo 1.100.0・cargo-llvm-cov 0.9.1。ある Worker の clone で、`harness coverage` が「変えた行 22/54（40.7%）が下限 80% に満たない」で commit を止め、
  挙がった行の 29 行がコメント・空行・struct の欄だった。その clone の lcov は、同じファイルに 4 つの crate hash の記録を持ち、2 つが今のソースの行、2 つが古いソースの行を指していた。
  置き場（`target/llvm-cov-target/debug/deps/`）には実行ファイルが 73 個あり、72 個が 2026-11-16 の日付だった。Organizer の clone にも同じ形で 72 個（2026-11-17）が残っていた。
- 原因（cargo-llvm-cov 0.9.1 の `object_files` を読み、小さい crate で再現した）: 道具は、置き場の `debug` の下（`incremental`・`.fingerprint`・`fingerprint` と build script の出力先を除く）を歩き、
  名前が `^(lib)?(workspace の package と target の名前)(-<16 進>)?$` の実行ファイルを全部 `-object` に渡す。今の build のものかは確認しない。cargo 1.100.0 は実行ファイルを
  `build/<package>/<ハッシュ>/out` に置き、それより前の cargo が `debug/deps` に置いたものは残る（このリポジトリは 2026-11-17 に toolchain を rust 1.100.0 に上げた）。道具が測る前に回す
  `cargo clean --package` は `debug/deps` に触れない（小さい crate で、今のハッシュと同じ名前の実行ファイルを `deps` に置いて測っても残った）。古いハッシュの `build/<package>/<ハッシュ>` は、
  同じ測定の中の `cargo clean --package` で消えた（同じ crate で確認）。古い実行ファイルは走らないので数は 0 で、その行番号が今のソースのコメントに当たる。
  `cargo llvm-cov clean --workspace` を打っても置き場のファイルは減らなかった（Worker の報告）。lcov の側からは区別できない: 新しい build だけでも、lib の単体テストの実行ファイルは数が 0 の
  別の crate hash を持つ（小さい crate の最初の測定）ので、「数が全部 0 の hash は古い」という見分け方は今の build を落とす。
- 再現（このリポジトリ）: この clone の測定で作った実行ファイル 73 個を `target/llvm-cov-target/debug/deps/` に写し、`CARGO_PROFILE_DEV_DEBUG=1`（ハッシュが変わる）で測り直すと、
  `crates/agents-harness/src/coverage/measure.rs` に足したコメント 48 行のうち 17 行が「変えた行 0/17（0.0%）」で commit を止めた（修正前の実行ファイル）。
  別の clone の実行ファイルを写しただけでは再現しない（レポートの中のパスが別の clone のものになり、別のファイルとして数えられる）。
- 決定: `harness coverage` は、測る前に、workspace の target の実行ファイルを全部消す。置き場は道具と同じ決め方で求める（`CARGO_LLVM_COV_TARGET_DIR`・`CARGO_LLVM_COV_BUILD_DIR`、無ければ
  `cargo metadata --no-deps` の `target_directory`・`build_directory` の下の `llvm-cov-target`）。名前は同じ `cargo metadata` の package と target の名前（build script の target は除く）。
  外部の crate と build script のファイルは消さない。cargo の普段の build の置き場（`target/debug`）は、道具の置き場でない限り触れない。消した数があれば `· ` の行で出す。
  `cargo metadata` が読めない・消せないときは何もせず、判定は今までと同じ。
- 理由: 道具は、測る前に `cargo clean --package` で workspace の今の build を消して build し直す（小さい crate で、古いハッシュの `build/<package>/<ハッシュ>` が測定の後に無いことと、
  このリポジトリの clone の実行ファイルの日付が全部測った日であることで確認した）。workspace の target の実行ファイルを測る前に消しても、build は増えない。
  外部の crate の成果物は消さないので、「測定の後は `.profraw` だけを消し、build は残す」決定（上の「カバレッジの測定が終われば、その実行の計測の生ファイル（.profraw）を消す」）は変わらない。
  `cargo metadata` は 0.012 秒（直接起動）で、置き場の走査は 575 ファイル（Worker の報告）。置き場をハーネスが決めて消す点は、`.profraw` を直接消す案を却下した理由と同じ危うさがあるが、
  実行ファイルには、道具が「ここを探す」という同じ規則（`Workspace::new` と `object_files`）を写すほかに、消す手段が無い（道具に古い実行ファイルだけを消す命令が無い）。
- 却下した案: lcov から古い記録を除く案（行の記録に crate hash が無い。上の理由で、数が 0 の hash は新しい build にも在る）、判定で数が 0 の行のうちコメントらしい行を数えない案
  （言語を知る必要があり、本物の通っていない行を隠す）、`cargo llvm-cov clean --workspace` や置き場を丸ごと消す案（効かない、または次の実行が全部の build からになる）、
  `debug/deps` が在れば丸ごと消す案（`deps` が在るかどうかは、動かす cargo の形を示さない。`deps` を今使っている古い cargo の clone では、外部の crate の成果物まで毎回消して全部 build し直させる）、
  toolchain ごとに置き場の名前を変える案（古い置き場が clone ごとに 5 GB 前後ずつ残る）、`--no-report` で測って古さを更新日で判定してから `report` する案（`--no-report` は `cargo clean` を省くので更新日が
  今の実行を表さず、実行が 2 つに分かれる）。上流の cargo-llvm-cov は 0.9.2（2026-11-20）の更新履歴にこの件の修正が無い（0.9.2 では測っていない）。
- 限界: `cargo clean --package` が古い cargo の `debug/deps` をハッシュ違いまで消すかは測っていない（古い cargo の clone は、消されなければ同じ形で止まりうるので、この決定が守る）。
  置き場の決め方を写しているので、道具が決め方を変えると、消す先が外れて今までの動きに戻る（誤って別の場所を消すことは、`<置き場>/debug` の下で workspace の名前の実行ファイルだけに限るので無い）。
- 出どころ: 2026-11-24。Worker の報告（別の変更の commit が止まった）と Organizer の clone の置き場の確認。実装と測定は Worker。

# check --harness の工程に Rust のテストの対象を全部入れて、抜けを単体テストで止める

- 症状（実測）: 当時の CI（検査の workflow。後に外した → docs/decisions/release.md の「このリポジトリの CI ではテストを実行せず、検査の workflow を置かない」）は、「rust test」の工程（`cargo test --locked`）の後に `check --harness` を回していた。計測の道具を入れた CI では、
  `check --harness` の `rust-coverage` が同じテストをもう 1 度回すので、テストが 2 回回っていた。外す前に確認すると、`tests/` の統合テストのうち `child_env`・
  `commands_doc`・`doctor_host`・`lint_run` の 4 本は、`check --harness` のテストの 9 工程のどれも `--test` で名指しておらず、回していたのは CI の「rust test」の
  工程だけだった（計測の工程は workspace 全体を回すので、道具が在る clone では回る。道具が無い clone の commit 前の検査では回っていなかった）。4 本の実行は約 3 秒。
- 決定: 4 本を、主題に合う既存の工程に足す（`commands_doc` は rust-devtools、`doctor_host` は rust-doctor、`lint_run` と `child_env` は rust-checks）。道具が在れば `rust-coverage` が 1 回、
  無ければ 9 工程が回り、どちらでも `tests/` の統合テストは全部回る。工程は 9 のまま増えない。
- 抜けを止める判定: 単体テスト `every_integration_test_target_is_in_a_test_stage`（crates/agents-harness/src/checks/harness.rs）が、`tests/` の直下の `*.rs` を数え（下のディレクトリは、ファイルから `mod` で読む共有の部品で、対象ではない）、テストの工程のどれにも `--test <名前>` が無いものがあれば落ちる。判定は関数 `unnamed_test_targets` に切り出し、名指されていない対象が出る例と出ない例を
  対で持つ（前方一致では名指しと数えない）。工程の一覧を手で書いているために起きた抜けなので、一覧を直す人ではなく、足し忘れる側を検査で止める。
- 却下した案: 別の工程（当時の CI の「rust test」）を残して `rust-coverage` を外す案（道具が在る clone と CI でふるまいが分かれる）。4 本だけを別の工程にする案（commit 前の検査で回らない抜けが残る）。
- 出どころ: 2026-10-23。Organizer（二重に回さない・抜けを検査で止める）。
- 追補（2026-12-27）: テストの工程が 1 つになり、この単体テストと関数は外した（下の「check --harness のテストは実行ファイルを 8 個ずつ同時に回す」）。

# check --harness のテストは実行ファイルを 8 個ずつ同時に回す

- 症状（実測）: 2026-12-27、WSL2・32 コア、ほかのセッションが動いている状態（load 40〜170）。`cargo test` はテストの実行ファイル（82 個）を 1 個ずつ順に回し、
  テストの多くは子プロセスや時間を待つので、大半のコアが空く。main 4afbb0d8 で、計測つきの工程が 255 秒と 266 秒、build 済みの計測なしのテストの実行が 229 秒だった。
- 決定: `check --harness` の Rust のテストは 1 工程にする。cargo にはテストの実行ファイルの build と、何をどの環境で起動するかの指示だけをさせ、実行ファイルは
  ハーネスが 8 個ずつ同時に起動して、それぞれを `--test-threads=8` で回す。数は固定で、負荷を見て変えず、設定のキーも置かない。
  工程は、計測の道具が在る clone では `rust-coverage`（`harness coverage --always --parallel`）、無い clone では `rust-test`（`harness __test-run`）で、mise が無いマシンは
  今までどおり回していないと出して通す。`--parallel` はこのリポジトリの `check --harness` のためのもので、付けない `harness coverage` のふるまいと判定は変えない。
  派生リポジトリが回すものは変わらず、入れる道具も無い。
- 一覧と環境の決め方: 実行ファイルの一覧は cargo のメッセージ（`--message-format=json-render-diagnostics`）から取り、`target/` を走査しない。作業ディレクトリと
  環境は、cargo の設定 `target.'cfg(all())'.runner` に自分（隠しの `__test-record`）を指定し、cargo が起動に使うものを記録する。`cargo test` からの起動と直接の起動では、
  `CARGO_*`・`CARGO_BIN_EXE_*`・build.rs の `rustc-env`・`LD_LIBRARY_PATH`・`SSL_CERT_*` などが違うので、ハーネスが組み立てない。一覧と記録の集合が一致しなければ落とす。
  計測は、`cargo llvm-cov show-env` の環境で `cargo test` を回し、`cargo llvm-cov report` でレポートを作る（0.9.1 の `cargo llvm-cov` は `--config` を受け付けず、
  `--no-report` は `--message-format` を受け付けない）。置き場と、始める前の `clean --workspace` は、1 コマンドの形と同じにする。
- 失敗と打ち切り: テストの失敗、シグナルで終わった実行ファイル、起動できない実行ファイル、build の失敗は、0 以外で終わる。落ちた実行ファイルの出力は全部を
  出して、ほかの出力と混ぜない。通ったものは 1 行。落ちても残りは全部回し、最後に落ちた実行ファイルとテストの名前を並べる（`check` は長い出力の先頭と末尾だけを出すため）。
  SIGINT・SIGTERM・SIGHUP、出力の読み手が居なくなったとき（SIGPIPE）、時間の上限（テストは 1800 秒、`cargo llvm-cov` の各手順は 600 秒）では、回っているプロセスのグループを止めて終わる。
- 順: 前回の実行ファイルごとの時間を target の下のファイルに置き、長いものから始める。無い・読めない・実行ファイルの集合が違うときは名前の順にする。
  順のファイルは、何を回すかを変えない。
- 実測（同日）: 計測つきの 1 clone の試作は、8 個ずつで 90 秒と 237 秒（うち `report` が 133 秒）、20 個ずつで 93 秒と 84 秒。実装した形の計測つきの工程は、テストが全部通った回で 81 秒（load 46）・78 秒（load 58、commit 前の検査の中）・138 秒（load 63）。
  同じ作業ツリーで今までの 1 コマンドの形は 217 秒（load 39）で、全体の割合はどちらも 95.2% だった。
- 受け入れの実測（同日、WSL2・32 コア）: `check --harness` の全体を、clone ごとに同時に起動した。秒は `check` 全体の時間、load は 1 分間の平均である。
  - 1 つの clone を 5 回: 全部通った。全体は 86〜88 秒、テストの工程は 68〜69 秒（build が 28〜29 秒、テストが 32 秒、report が 8 秒。内訳は、実行器が一時ディレクトリに置くファイルの時刻から分けた）。load は 1〜28。
  - 2 つの clone を 3 回（`check` は 6 回）: 全部通った。全体は 112〜120 秒、工程は 93〜99 秒。load は最大 123。
  - 3 つの clone を 3 回ずつ 3 組（`check` は 27 回）: 24 回通った。通った回の全体は 149〜195 秒、工程は 129〜171 秒。load は最大 274。
  - 1 つと 2 つの clone の回と、3 つの clone の 1 組目は、ほかのセッションを止めて始めた。2 組目と 3 組目は、ほかのセッションが動く状態で回した。
- 受け入れで落ちたテスト（3 件。どれも別のテストで、3 つの clone の回）:
  - `a_server_stops_showing_as_up_when_the_outside_process_lets_go_of_the_port`: テストの競合。閉じた待ち受けの fd の写しを、別のテストのスレッドが fork した子が exec まで持つので、port の待ち受けが残った。待ち受けを `shutdown` してから閉じる形に直した。
  - `on_a_terminal_the_region_is_rewritten_and_off_a_terminal_no_escape_sequence_is_written`: テストの競合。何秒の行が描かれるかは負荷で変わるのに、1 秒の行を求めていた。秒を求めない形に直した。その分、この表は、工程の開始と終了が無い間の描き直しを確認しない。2026-12-27 追記: 端末の回の工程が目印のファイルを待ち、表が、工程の開始と終了が無い間の描き直し（時間の欄だけが違う同じ行）を見てからそのファイルを書く形にして、描き直しの確認を戻した。秒の値は求めないので、負荷に依らない。
  - `closed_with_auto_restarts_a_session_behind_only_through_the_gate_of_clear`: 製品の上限。`restart` が「対象のペイン %2 が無い」で断った。このときの製品は、tmux への問い合わせを 2 秒で打ち切り、時間切れを「ペインが無い」と読んでいたので、それが原因と読んでいる（再現はしていない）。テストにも実行器にも属さないので、別に直した（→ [docs/decisions/architecture.md / tmux が答えないことは無いことと分ける](architecture.md#tmux-が答えないことは無いことと分ける)）。
- 理由と却下した案: 変えるのは実行ファイルを回す順だけで、テストのファイルは直さず、1 つの実行ファイルが 1 プロセスのままにする。却下した案は次のとおり。
  cargo-nextest は、道具を 1 つ足し、テスト 1 本ごとにプロセスを起動して 64 本を同時に回し、計測つきでは 120〜131 秒でこの形より遅い。
  統合テストを 1 個の実行ファイルにまとめる案は、107 個のテストのファイルを直し、テスト 1 本を触った後の build が 1〜1.5 秒から 6〜8 秒になる（計測つきは 104〜117 秒）。
  20 個ずつは、1 clone で 3〜15 秒速いだけで、複数の clone が同時に回すマシンではコア数より十分に少ない数にする。負荷に合わせて数を変える案は、
  clone を同時に始めると、どれも空いていると見て同じ数で始める。
- 限界:
  - doc test のある target は回せない。cargo は doc test も runner に渡し、記録するだけでは実行せずに通るので、一覧と一致しないとして落とす（このリポジトリの
    crate は binary だけで、doc test は無い）。cargo の設定に `target.<triple>.runner` がある clone も、記録が取れず同じく落ちる。
  - SIGKILL は受け取れない。テストの実行ファイルは自分のプロセスグループで起動するので、呼び出し元のグループごと SIGKILL で止めると残る。ハーネス自身の
    実行器は、先に SIGTERM を送る。
  - 3 つの clone が同時に回すと、時間に依る上限や待ちを持つテストが落ちる回がある（上の「受け入れで落ちたテスト」）。同時に回す数の上限をマシンで共有する形は採らない。4 つ以上の clone を同時に回す形は測っていない。
  - 下限は、最も長い 1 本のテスト（約 31 秒）と、build と `report` の時間になる。
- 以前の決定との関係: 上の 9 工程はこの 1 工程になり、工程の一覧の抜けを調べる単体テストは、実行の時の集合の照合に代わった。以前の記録に書いた工程の id
  （`rust-lib`・`rust-doctor`・`rust-devtools` など）は当時のもので、今はこの 1 工程が回す。
- 出どころ: 2026-12-27。Organizer（回し方と数）。測定と実装は Worker。
- 追補（2027-01-01）: 道具などが足りずに省いたテストは、`cargo test` では通ったと数えられ、`eprintln!` の行は libtest が捨てるので、
  `check --harness` は何も言わなかった。実行器が、実行ファイルごとに記録のファイル名を環境変数 `AGENTS_HARNESS_NOT_RUN` で渡し、
  テストの補助の関数（`crates/agents-harness/src/not_run.rs`）がそこへ書き、実行器が足りないものごとに 1 行を出力する。`cargo test` と
  `cargo llvm-cov` の起動の引数は変えない。道具が無い場合と、道具は揃っていて状況を作れない場合の両方を出力し、終了コードは変えない。
  却下した案: 出力の文を読み取る案（通ったテストの出力は残らず、`--show-output` と文の照合は、文を直すと外れる）。

# commit 前の検査の runner は、通った工程の行頭が「— 」の行を出し、通常の場合を言う行は「· 」にする

- 症状（実測）: ユーザの判断（2026-10-23）は、道具が入れられないマシンでは、測っていないことを出して通す。`harness coverage` は道具が無いとき
  `— rust: カバレッジは測っていない（…）。入れる: …` を出して 0 で終わる。ところが runner（crates/agents-harness/src/checks/report.rs の `report`）は、結果の行のほかには
  落ちた工程の出力しか出さないので、通った coverage の工程のこの行は git の hook の出力に出なかった。同じ形の行を出す lint（`lint.tool_missing` など）と
  ts-syntax（bun が無い・起動できない）も、commit のときには見えなかった。
- 決定: runner は、通った工程（落ちた工程と始めなかった工程を除く）の出力のうち、行頭が `— `（em ダッシュと空白）の行だけを、結果の行の後に
  `— <lane>/<id>: <本文>` の形で出す。`-q` でも出す。`--json` では出さない（行は今までどおり出力を持つ）。落ちた工程は出力を出す（長いときの形は checks「長い出力は標準出力と標準エラー出力を別々に切って全文を log/ に残す」）。runner が見るのは行頭の印だけで、
  言語も工程の中身も知らない（→ [点検とチェック / commit 前のチェック](../../src/agents_harness/docs/checks.md#commit-前のチェック)）。lint と ts-syntax の `— ` の行も、同じ規則で出る。
  `harness coverage` の通常の場合を言う 2 行（変えた行の無い言語の `nothing_changed`・変えた行が少なくて判定しない `not_judged`）は、行頭を `· ` に替える。
  残る `— ` は、道具が無い・git の差分を読めない・index と作業ツリーが違うファイルを外した・`#[cfg(test)]` の終わりが見つからない、の 4 種類で、どれもユーザが知るべきこと。
- 実測（2026-10-23）: 道具が無い派生リポジトリ（Cargo.toml と .rs を追跡し、MISE_DATA_DIR と HOME を空にした）で `.rs` を変える `git commit -- <パス>` を打つと、
  hook の出力の末尾に `— rust/coverage: rust: …測っていない…入れる: …` が出る。道具が在るこのリポジトリの `check --harness` は、行を足さない。
- 却下した案: 印を変えずに通った工程の `— ` の行を全部出す案（`nothing_changed` が、`.rs` を触らない commit の全部に出る）。runner に coverage の道具が無いときだけを
  組み込む案（commit 前の検査は言語を知らない、に反する）。出力に行数の上限を付ける案（出るのは異常のときだけで、上限が要らない）。
- 出どころ: 2026-10-23。ユーザ（測っていないことを出して通す）、Organizer（ふるまいを合わせる側。案 A）。

# TypeScript の大きさは同梱の検査器が構文木から測る

- 症状（実測）: 2026-10-25、別のリポジトリ（追跡する `.ts`・`.tsx` が 2,304、`.mts`・`.cts` は無い）で、コードの大きさ（ファイルの大きさ・
  関数の長さ・引数の数）を測る道具が TypeScript には無かった。行を数える正規表現では、複数行のテンプレート文字列の中の空行や `//` で始まる行を
  コードとして数えるべきか落とすべきか、JSX の本文の `//` がコメントか、が決まらない（その写しの 161 ファイルで、正規表現の数えと構文木の数えが違った）。
- 決定: 大きさは、同梱の検査器 `src/agents_harness/code/check-size.ts`（判定は `src/agents_harness/code/sizeMeasure.ts`）が typescript の公開の API（`createSourceFile` と `getChildren`）で
  構文木を読んで測り、言語に依らない核へ JSON の配列で渡す。数え方は次のとおり。
  - 行は、構文木の葉（記号を含む）が 1 つでも載る行を数える。空白とコメントだけの行は葉が載らないので数えない。複数行の文字列の中の空行は葉に含まれるので数える。
    JSX の本文は前後の空白を除いて葉とみなす。
  - テストのファイルは、何も出さない。テストのファイルは、拡張子の前が `.test` か `.spec` のもの、と、`tests/`・`test/`・`__tests__/`・`e2e/` の下である。
    `test/` と `__tests__/` は、実測した写しには無かったが、Node の慣習の置き場なので、置き場の違いで限度を逃れないように足した。
    `e2e/` は、Playwright の慣習の置き場で、設定・fixture・helper という spec でないファイルもテストを支えるだけなので、Rust の `tests/`（`tests/common` などの補助を含む）と
    同じ役割として数えない。名前の途中に test を含むだけの
    ファイル（testing という名前など）と、test という名前だけのファイル、名前に e2e を含むだけのファイルは含めない。
  - ファイルは `.ts`・`.tsx`・`.mts`・`.cts` を数え、型宣言のファイルと `tmp/`（`git add -f` で追跡される一時の作業場）を数えない。`.mts`・`.cts` は、
    exports と cycles が読む範囲より広いが、同じ言語の本体のファイルだから足した。
  - 関数は、宣言・メソッド・コンストラクタ・get / set・関数式・アロー関数で、本体のあるものだけ。長さは Rust の clippy の `too_many_lines` と同じ数え方で、
    本体の外側の `{` と `}` の間（式の本体のアロー関数は式）の数える行である。シグネチャの行と、`{` `}` だけの行は含めず、`{` `}` と同じ行のコードは含める。
    入れ子の関数の行は外側にも数える。両言語で限度の値が同じ意味になるようにした。
  - 引数は、パラメータの数。型のためだけの疑似パラメータ `this` は数えない。分割代入は 1 つ。
  - 関数の名前は、宣言の名前、メソッドは `クラス名.メソッド名`、代入先のある関数式とアロー関数はその名前（変数・プロパティ・クラスのフィールド・代入式の左辺）、
    `export default` は `default`、引数に渡すなど代入先のない関数は `<anonymous>`。
  - 言語の表の行は、TypeScript が在るかどうかを、目印の追跡ファイルではなく Node の言語ガード（`languages::node::enabled`）に従わせる
    （表の `presence` が `Node`）。判定を 1 か所に閉じる決まり（`src/agents_harness/docs/languages.md` の「判定は 1 か所」）に従い、ほかの Node の検査と食い違わないためである。
    `[node] enabled` が `false` なら測らず、`true` なら測り、`auto`（既定）ならルートの `package.json` の有無で決める。ハーネスのリポジトリは `tests/package.json` だけを持ち、
    ルートに無いので、`auto` では測らない。測るファイルの拡張子は `.ts`・`.tsx`・`.mts`・`.cts`。
    核（`crates/agents-harness/src/size/typescript.rs`）は、`node_checks::capture` で検査器を終わりまで回して標準出力を読む。
    bun か typescript が無いマシンでは、どの項目も検査器が要るので、測っていないと言う 1 行を出して通す。検査器が落ちる・出力が JSON でないときは、検査を止める。
    核の側の決定は docs/decisions/checks.md#コードの大きさの検査は言語に依らない下位コマンド-size-にし限度は-size-の節に置く にある。
  - 出力は標準出力の JSON の配列 1 つだけで、診断は標準エラー。測れたら件数に依らず終了コードは 0 で、限度を超えたかを決めるのは核である。
    ファイルの大きさは数えるファイルの全部を出し、関数の長さと引数の数は、フラグ `--function-lines` と `--arguments` を渡されたときだけ、その値を超えたものに絞る。
    フラグが無い・整数でないときは絞らず全部出す（核が絞り直すので、取りこぼす側に倒れない）。
- 理由と却下した案: 構文を読む道具を自分で書くより、検査器が既に typescript を読んでいるので、同じ公開の API だけを使えば、バージョンが変わっても壊れにくい。
  clippy に数え方を合わせたのは、Rust と TypeScript で同じ限度の値が同じ長さを指すため。テストのファイルを測らないのは、Rust の考え方（テストを数えない）に合わせるため。
  却下した案: 目印の追跡ファイル `tsconfig.json` で有効にする案（Node の言語ガードと食い違い、`[node] enabled` の設定が効かない）。行の正規表現で数える案（上の実測のとおり、文字列とコメントの区別を誤る）。tsc の言語サービスやプログラム全体を作る案（型の解決は要らず、遅くなる）。
  シグネチャの行を含める案（Rust の側と限度の意味が揃わない）。
- 出どころ: 2026-10-25。ユーザ（TypeScript を最初の対応にし、同梱の検査器で測る。既定の限度は 300 行・100 行・7 つ）、Worker（数え方の細部。関数の長さは Organizer が Rust 側の定義を確認して合わせた）。

# 届ける道具の固定は shellcheck 0.12・uv 0.14・bun 1.5 にする

- 症状（実測）: 2026-12-24、固定（shellcheck 0.11・uv 0.13・bun 1.4）より新しいマイナーが在った。上げる前に、新しいバージョンを並べて入れて比べた（WSL2・mise 2026.10.17）。
  - shellcheck 0.11.0 と 0.12.0: このリポジトリの追跡ファイルに `.sh` は無く、actionlint 1.7.12 に各バージョンを呼ばせた workflow の指摘はどちらも 0 件だった。1 つの派生リポジトリの `.sh`（553 本）では、SC2337 と SC2336 が新しく出て、SC2030・SC2031 の一部が出なくなった。
  - bun 1.4.4 と 1.5.0: 次は両方で同じ結果だった。祖先の node_modules を `NODE_PATH` より先に引く。`--no-install` は registry から取らない（付けないと取る）。`bun test` は、当たるファイルが 0 件なら終了コード 1、`.agents/…` はフィルタとして読み `./.agents/…` は拾い、
    `bun test` は `NODE_PATH` の package を引かない。同梱の検査器（deps・exports・cycles・mocks・大きさ）の出力は、上の派生リポジトリで同じだった。判定表（`tests/`）はどちらも 113 通過・0 失敗。`process.versions.node` は 26.12.1。
  - uv 0.14.0: 分けた `MISE_DATA_DIR` と `UV_CACHE_DIR` で yamllint 1.38.0 が入り（venv の `pyvenv.cfg` が `uv = 0.14.0`）、`.yml` に当てて動いた。
- 決定: 3 つとも上げる。
- 理由と却下した案: 新しい指摘は、派生リポジトリの commit を止めうるが、直せる指摘で件数が少ない。却下した案は shellcheck を 0.11 に留める案。
- 出どころ: 2026-12-24。ユーザがバージョンアップを指示し、Worker が測った。

# 断片の eslint は 10 系にし、eslint の設定の seed は 9 系と共通のままにする

- 症状（実測）: 2026-12-26、断片の `eslint` は `^9.0.0` で、最新は 10 系だった。9 系に留める理由の記録は無かった。
  使い捨てのリポジトリ（WSL2・bun 1.5.0・Node 26.12.1）に断片と seed を当て、eslint 9.39.5 と 10.17.0 で比べた。seed が止める形
  （層をまたぐ import の浅い経路と深い経路・`../` の import）を含む指摘は、ファイル・行・規則・文面が同じだった。
  `--print-config` の差は、無効（0）の `no-unused-vars` の既定の引数だけだった。
  違反の無い形では、両方とも lint が終了コード 0 だった。`tsconfig.json` の `include` に `**/*.tsx` を足して `.tsx` を
  当てた場合も、指摘は同じで、JSX で使った部品はどちらも未使用にならなかった。
- 決定: 断片の `eslint` を `^10.0.0` にする。seed（`.config/eslint.config.mjs`）は変えない。eslint 10 が要る Node の範囲と、
  古い Node では 9 系に留めることを、断片の `_comment` に書く。
- 理由と却下した案: seed は typescript-eslint の設定だけを広げ、`eslint:recommended` を広げないので、10 系で増えた規則は
  当たらない。設定ファイルは lint の script が `-c` で名指すので、10 系の設定ファイルの探し方の変更も当たらない。既に 9 系で
  使う派生リポジトリでは、sync が届けた断片を「上書きする」に挙げる。ルートの `package.json` と seed は変わらず、
  `package.json` の `eslint` が `^9` のままでも doctor は何も出さない。9 系のままでも、変えていない seed で動く。断片に
  合わせて 10 系にする場合は、対応する Node が要り、install し直して、自分で足した規則を含めて lint を回す。
  しなければならない操作は無いので、docs/upgrade.md には書かない。
- 出どころ: 2026-12-26。ユーザがバージョンアップを承認し、Worker が測った。

# 断片の @types/node は使う側の Node の major に合わせ、既定は 24 系にする

- 症状（実測）: 2026-12-26、断片の `@types/node` は `^24.0.0` で、最新は 26 系だった。どの系列にするかの決まりは
  無かった。ハーネスが派生リポジトリへ届けるもので Node のバージョンを宣言するものは無い（道具の宣言にあるのは bun
  だけ）ので、数字を導く元が無い。
- 決定: 「`@types/node` は、そのリポジトリを動かす Node の major に合わせる。断片の数字は既定にすぎない」を断片の
  `_comment` に書き、既定は `^24.0.0` のままにする。
- 理由と却下した案: 実行する Node より新しい型は、そこに無い API を呼ぶコードが typecheck を通り、実行して初めて
  失敗する。古い型は typecheck で失敗し、直しは 1 行で済む。却下した案は、最新の LTS の `^26.0.0` にする案（24 系と
  22 系の利用者が、型検査で気づけなくなる）。
- 既定を動かす時期: Node 24 の保守の期限（2028-04-30）が来たとき、または断片の `vitest` か `eslint` が Node 24 を
  受け付けなくなったとき。2026-12-26 に確かめた値は次のとおり。期限は GitHub の nodejs/Release が公開するリリースの日程による
  （22 系は 2027-04-30、24 系は 2028-04-30、26 系は 2029-04-30）。npm の registry では、vitest 5 が Node に
  `^22.12.0 || ^24.0.0 || >=26.0.0`、`@types/node` に `^22.0.0 || >=24.0.0` を求め、eslint 10 が Node に
  `^20.19.0 || ^22.13.0 || >=24` を求めていた。
- 出どころ: 2026-12-26。Worker が案を出し、Organizer が決めた。

# TypeScript の設定の seed は .tsx も対象にし、jsx は preserve にする

- 症状（実測）: 2026-12-26、配る seed を使い捨てのリポジトリに当てた（typescript 5.9.3・typescript-eslint 8.77.0・eslint 10.17.0・
  @types/react 19）。`tsconfig.json` の `include` が `**/*.ts` だけなので、どこからも import されない `.tsx` の型の誤りは `typecheck` が
  終了コード 0 で通した。eslint の設定は `**/*.tsx` を対象にするので、`.tsx` が在ると `was not found by the project service` で lint が
  落ちた。層の境界の規則は `<layer-a>/**/*.ts` だけに当たった。
- 決定:
  - `include` に `**/*.tsx` と `.agents/**/*.tsx` を足し、`compilerOptions` の最初のキーに `"jsx": "preserve"` を置く。層の規則の `files` に
    `<layer-a>/**/*.tsx` を足す。
  - `.tsx` の通る例と落ちる例の対は `check-derived` が持つ。JSX の例は、JSX のライブラリを入れず、例の中で `JSX` の名前空間を宣言する。
  - `.mts`・`.cts` は seed の対象に足さない。
- 理由と却下した案:
  - `jsx` を書かない案は、React の型が入っていても、違反の無い JSX が `TS17004` で落ちる。`react-jsx` は `react/jsx-runtime` を要り、
    無いと `TS2875` で落ちる。`preserve` はランタイムを指定せず、seed は `noEmit` なので出力に影響しない。`preserve` でも、React の型が
    在れば、無い属性と無い要素は型の誤りになった。vitest 5 と bun 1.5 は、`preserve` の tsconfig で JSX を含むテストとファイルを実行できた。
  - `jsx` を最初のキーに置くのは、自分で `jsx` を書いた派生リポジトリで、3 方向マージの結果が自分の値を後ろに持つようにするため。
    2 行になると後ろの値が効き、tsc と eslint は終了コード 0 で警告を出さなかった。同じ位置に書いていた場合は衝突する。
    `jsx` の行の挿し込み位置と行の並べ替え・削除を 1969 通り作って `git merge-file` に通し、衝突しない結果で seed の値が後ろに来る
    形は無かった（日本語と英語の seed の両方）。
- 出どころ: 2026-12-26。Worker の案と実測に対して Organizer が判断した。

# 親子の循環参照の検査は ESLint のルールにせず下位コマンドで行う

- 症状: この理由は `cycles -h` にだけ書いてあった。
- 決定: `harness cycles` は、ESLint のルールではなく、`exports` と同じスキャンを使う下位コマンドとして実行する。
- 理由と却下した案: 親子の両向きの import を見るには、全ファイルの import のグラフが要る。却下した案: ESLint のルールにする形。
- 出どころ: 2026-12-29 の `-h` の書き直しで移した。

# 言語の有無の判定は 1 つの関数に閉じ、設定ファイルで決める

- 症状（実測）: 輸出元の整形のフックは、実行ファイルが無いと何も出さずに終わる実装だった。そのため、「配線はあるが動いていない」状態は、
  点検でしか見つけられなかった。
- 決定: 言語の有無は 1 つの関数で判定し、点検とフックが同じ判定を使う。切り替えは設定ファイルの `[node]` で行う。
- 理由と却下した案: 却下した案は次の 2 つ。チェッカーごとに「無ければ何もしない」を書く案は、判定が分散して食い違い、「点検は対象外と
  言い、フックは失敗する」組み合わせが起きる。環境変数で切り替える案は、セッションごとに値が違いうるので、点検の結果が実行した人と
  方法で変わり、設定を 1 か所にする決定とも矛盾する。
- 出どころ: 2026-12-30 に配布する文書（languages.md）から移した。決めた日は記録に無い。

# 同梱の TypeScript は構文のチェックを commit の前に、型と様式と整形のチェックを手元で実行する

- 症状（実測）: ハーネスのリポジトリでは `typecheck`・`lint`・`check:format` が一度も実行されず、同梱の `.ts` が壊れていても、派生
  リポジトリが `bun install` するまで分からない。2026-09-27、`/** … */` の中の glob でコメントが閉じ、派生リポジトリの pre-commit が
  SyntaxError で失敗して、取り込みが戻された。
- 決定: 構文だけを見る `harness ts-syntax` は commit の前に実行する。型・様式・整形と、docs/harness/overview.md の例まで確認する
  `harness check-derived` は手元で実行する。
- 理由と却下した案: commit を止める側にネットワークを要求しない（`check-derived` は `bun install` とネットワークが要る）。構文の誤りは
  派生リポジトリの全員の作業が止まるので commit の前に止め、様式の劣化は push の後に気づけばよい。
- 出どころ: 2026-12-30 に配布する文書（languages.md）から移した。

# 拡張子の linter は最小の集合で実行し、様式のチェックは当てない

- 症状（実測）: 2026-09-21、テンプレート自身の追跡ファイルに対する測定。
  - shellcheck 0.11.0・taplo 0.10.0・actionlint 1.7.12 は、既定の設定で指摘 0 件。
  - ruff 0.16.8 は既定の設定で 141 件で、そのほとんどが様式の指摘だった。最小の集合（`--select E4,E7,E9,F`）では 5 件で、実際の誤りだった。
  - yamllint 1.38.0 は既定の設定では行の長さと文書の開始で失敗する。`-d relaxed` では警告だけになり、終了コード 0 で終わる。
  - それまで言語ガードは Node のツールを実行するかだけを判定し、`.sh` や `.py` を持つリポジトリには linter が適用されなかった。
  - 2026-09-22、`git init` した一時的なリポジトリ（`core.excludesFile` は無効）で、ツールが作業ツリーに残すものを測った。残すのは ruff だけで、
    `--no-cache` を付けずに実行すると `.ruff_cache/` ができる。ruff はその中に内容が `*` の `.gitignore` を書くので、`git status` には
    出ない（`git status --ignored` には出る）。ほかの 4 つは何も残さない。
- 決定: ハーネスの最小の集合で実行し、様式は当てない。配布する `.gitignore` に `.ruff_cache/` の行は置かない。
- 理由と却下した案: そのリポジトリが選んでいない様式で失敗させると、ツールごと無効にされる。
- 出どころ: 2026-12-30 に配布する文書（languages.md）から移した。

# linter のツールは mise にあるかで判定して入れ、呼び先も宣言したバージョンにする

- 症状（実測）: いずれも 2026-09-22。
  - ある派生リポジトリの CI で、GitHub の runner に最初から入っていた shellcheck と yamllint だけが PATH のバージョンで実行され、ほかは
    宣言したバージョンで実行された。手元と CI で使うバージョンが分かれ、バージョンで指摘が変わるツールでは結果も分かれる。
  - yamllint の backend に必要な実体が無いマシンで、yamllint だけが入らず、PATH のバージョンで実行された。
  - actionlint 1.7.12・shellcheck 0.11.0 で、`run:` に閉じていない引用符を書いた workflow を 1 つ置いた。PATH に shellcheck があると
    `shellcheck reported issue in this script` を返し、無いと出力 0 件で終わった。同じ clone で、宣言したバージョンを PATH の先頭に置くと、
    PATH に shellcheck が無くても指摘が出た。
- 決定: 入れ直すかは mise にあるかだけで判定する。backend に必要な実体も名前を挙げて入れる。呼び先のツールは、解決した実体の
  ディレクトリを PATH の先頭に置く。
- 理由と却下した案: PATH にあることを「足りている」と数えると、宣言したバージョンにならない。
- 出どころ: 2026-12-30 に配布する文書（languages.md）から移した。

# 言語ごとに別のハーネスを作らない

- 症状: 言語に依存するツールを同梱するので、言語を追加する方法を決める必要がある。
- 決定: 言語のツールをチェックする対象のディレクトリに置き、`crates/agents-harness/src/languages/node.rs` の `MARKERS` に目印を追加する。
- 理由と却下した案: 却下した案: 言語ごとに別のハーネスを持つ形。核は言語に依らず同じで、そこがハーネスの本体である。ハーネスを分けると
  核の修正を何本にも写すことになり、「2 つの写しが別々に古くなる」という、このハーネスが解こうとしている問題になる。
- 出どころ: 2026-12-30 に配布する文書（languages.md）から移した。

# 配布するツールのバージョンはマイナーまで固定し、yamllint が使う uv も宣言する

- 症状（実測）: linter はバージョンで指摘が変わる。0.x は互換の約束が無く、ruff はバージョンアップで既定の規則が増えることがある。固定しないと、コードを変えていない commit が別のマシンで失敗する。yamllint は mise の pipx backend で入り、uv を使う。uv の無いクラウドのコンテナで、派生リポジトリがインストールできなかった。`mise ls --current` などのバージョンの解決はレジストリにリクエストすることがあるので、ツールを宣言した clone の点検はネットワークに接続することがある。
- 決定: `src/agents_harness/harness-tools.toml` のバージョンは、1.x のツールも含めてマイナーまで固定する。uv も宣言する。固定を変えるときは、新しいバージョンで一度実行してから変える。どの拡張子でどのツールを実行するかは、このファイルに書かない（定義は `crates/agents-harness/src/languages/linters.rs` の `LINTERS`）。
- 理由と却下した案: 0.x は互換の約束が無いのでマイナーの固定が要り、1.x のツールも同じ細かさにそろえる。却下した案の記録は残っていない。
- 出どころ: 決めた日と人の記録は残っていない。2026-12-30 に、Worker が `src/agents_harness/harness-tools.toml` のコメントから移した。

# 同梱の exports の --next-dirs と --pages-functions-dir の既定は空にする

- 症状（実測）: 移植元のリポジトリのチェッカーは `web/`・`admin/`・`functions/` のディレクトリ名を固定の値で持っていた。その名前のディレクトリを持たないリポジトリでは、何も起きず、ユーザが気付けなかった。測った日は残っていない。
- 決定: `--next-dirs` と `--pages-functions-dir` の既定は空にする。渡さなければ、名前だけで決まるフレームワークの規約（`generateStaticParams`・`onRequestGet` など）は適用しない。
- 理由と却下した案: ディレクトリ名はリポジトリごとに違う。却下した案は、固定の名前を既定に持つ形（上の症状）。
- 出どころ: 決めた日と人の記録は残っていない。2026-12-30 に、Worker が `src/agents_harness/README.md` から移した。

# steps の例の coverage は --always を付け、テストの実行を兼ねる

- 症状（実測）: 配る `[git.pre_commit] steps` の例は `bootstrap coverage` で、測定がテストの実行を兼ねるので別のテストのステップは置かない、と書いていた。
  `--always` が無いと、`git diff --cached` が `.rs` の行を足さないとき、`harness coverage` は何も起動せずに 0 で終わる。唯一のテストが落ちる crate
  （build 8c88b35、cargo 1.101.0、cargo-llvm-cov 0.9.1、WSL2、2026-12-30）で、何も stage していない tree（`CI=true`）・`Cargo.toml` だけの commit・
  行を削るだけの commit・テストが読むファイルだけの commit が、すべて通った。出る行は `· ` で始まるので runner は出さない。
- 決定: 例を `coverage --always` にする。道具が無いときは 0 で終わるまま、`--always` を付けた実行の行は、テストも実行していないことを言う。
  `[coverage] enabled = false` のステップはテストを実行しない（文書に書く）。C34 は、派生リポジトリの steps に `--always` の無い `coverage` のステップがあり、
  `cargo test` か `cargo nextest`（`--no-run` を除く）を実行するステップが無いとき、注を出す。状態と終了コードは変えない。
- 実測（同じ条件）: 上の 4 つの場合は、どれも落ちた（終了コード 1）。テストが通る場合は、何も stage していない tree・テスト付きの関数を 12 個足す commit・`.yml` だけの commit の 3 つを測り、どれも 0。`.yml` だけの commit は 0.2 秒から 2.8 秒になった
  （測定を 1 回回す。測る前に古い実行ファイルを消すので、link もし直す）。このリポジトリの測定 1 回は 124〜135 秒（上の「check --harness は、
  計測の道具が在る clone では、Rust のテストの 9 工程を計測つきの 1 工程に置き換える」）。文書だけの commit は、どの形も変わらない
  （ステップに `docs_only` が無い）。`.md`・`.txt` のファイルをテストが読む場合は、その commit では省かれ、CI が検出する。
- 道具が無い場合の CI（実測、同じ日、mise 2026.10.17）: cargo-llvm-cov を除いた mise のデータの置き場と、shim を除いた PATH で、`harness init` した
  clone を回した。mise の自動インストールを許すと、`check` はテストを 1 件も実行せずに 0 で終わり、実行の途中で mise が cargo-llvm-cov を
  インストールして、後の点検の C34 は `implemented` になった。`MISE_OFFLINE=1` と自動インストールの無効化を付けると、C34 は `partial` で、点検は
  終了コード 1 になった。このため、「ツールをインストールするステップが無ければ CI が失敗する」とは文書に書かない。ステップ自体を失敗させる
  のは `--strict` である。
- 理由と却下した案:
  - `coverage` が測る条件を広げる案（削った行と `Cargo.toml`・`Cargo.lock` でも測り、何も stage していなければ測る。shell の代わりの script で実測）:
    テストが読むファイルだけの commit が通る。結果を変えうるファイルは名前で列挙できない。利点は、既存のリポジトリがバージョンアップだけで直ること。
  - `coverage` は変えず、`cargo test` のステップを足す案: `.rs` の行を足す commit でテストが 2 回、別の build の置き場で回る。例は Rust の無いリポジトリにも
    届くので、ステップに `[ ! -f Cargo.toml ] ||` が要る。利点は、道具が無いマシンでもテストが回ること。
  - `coverage` の既定を変えて、stage したものが文書だけのとき以外は常に測る案: 誰も選んでいないのに既存の commit の費用が変わり、テストのステップを持つ
    リポジトリは 2 回回る。
  - 道具が無いときに `--always` が `cargo test` に切り替える案: 道具が無ければ 1 行出して通すという約束（→ src/agents_harness/docs/languages.md の
    「ツールが無いマシン」）と食い違い、同じコマンドがマシンによって違うものを起動する。ステップで失敗にしたい CI は `--strict` がある。
  - C34 を `partial` にする案: 別のステップ（`make test` など）がテストを実行しているかは doctor には分からず、バージョンアップの後の CI が赤くなる。
- 出どころ: 2026-12-30。Worker が比べ、Organizer が選んだ。
