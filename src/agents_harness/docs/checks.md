# 検査の考え方

このリポジトリの検査は 3 種類ある。どれもハーネスの実行ファイル（`harness`）の下位コマンドで、コードは
agents-harness の crates/agents-harness/src/ の下に、検査する対象ごとに置いてある（→
[同梱物の置き場 / 道具は検査する対象ごとに分ける](./layout.md#道具は検査する対象ごとに分ける)）。

- 点検（`harness doctor`。agents-harness の crates/agents-harness/src/agents/doctor/）— エージェント設定そのものが
  効いているかを見る。
- 門番（`harness docs` など。agents-harness の crates/agents-harness/src/doc/）— 壊れた形を commit の前に止める。
- 定期精査（`harness claims`。agents-harness の crates/agents-harness/src/doc/doc_claims.rs）— 識別子の残骸で
  commit を止め、数えられる主張は一覧を出すだけにして採否を読む側に任せる。

検査器はどれも設定ファイルを読まない。固有の値（走査する範囲・フレームワークの置き場）は
コマンドライン引数で受ける。使える引数は `harness exports --help` などで表示する。設定の読み手を言語ごとに
増やすと、設定の正本が 2 つになる。

# 「配置されている」と「動く」を分けて返す

エージェント設定は「書いてあるのに効いていない」形で壊れる。見つけにくいのは、設定の存在と
動作が別物なのに、点検が前者しか見ないため。実際に起きた形。

- hook の宣言はあるが、clone 後に実体が入っていない。
- symlink は張ってあるが、リンク先が無いか、別の実体を指している。
- 整形 hook は配線されているが、整形器が無いので黙って戻る。
- skill の `description` がクォート無しの `#` で切られ、先頭だけしか読まれていない。
  本文は無事なので、パーサを通さない限り誰も気づかない。
- 判定表は exit 0 だが、固有ケースが 1 件も回っていない。

どれも「設定はある」で合格にすると見逃す。設定の存在から発火数を推計してもいけない。

doctor は各項目について 3 つの値を別々に返す。

- `configured` — 宣言がある（設定に書かれていて、読める形をしている）。
- `installed` — 宣言が指すものが実在する（ファイル・interpreter・symlink の解決先）。
- `invocation` — 実際に動かして期待どおりの結果が出た。

# 欄の値と項目の状態

欄の値は `pass` / `fail` / `missing` と、確認しない欄（`--json` では `null`）。項目の状態は `implemented` /
`defect` / `partial` / `missing` / `disabled` / `skipped` の 6 つ。この意味はここが正本で、他の文書からは
書き写さずに指す。`unknown` と `n/a` は無い（2026-10-19 に、欄の `unknown` と項目の `n/a` をこの形に替えた。理由と
却下した案は agents-harness の docs/decisions/doctor.md の「doctor の判定は項目の状態 6 つと欄の値 4 つで返す」）。

例外は人間向けの文書だけで、写しを持ってよい。人間向けの文書は、ルートの `README.md` と、ハーネスのリポジトリでは
`docs/install.md`・`docs/upgrade.md`・`docs/dashboard.md`・`docs/commands.md`・`docs/doctor.md`・`CONTRIBUTING.md`・`SECURITY.md` の 8 つと、それらの別の言語の版（`README.ja.md`・`docs/en/`）（派生リポジトリでは、ルートの `README.md` と `docs/harness/overview.md`）で、`[docs.markup_exempt]` で記法の検査から外している。
読む人がエージェント向けの文書へ移らずに doctor の出力を読めることを、写しを直す手間より
優先した（記法の検査から外しているのも同じ位置づけによる →
[文書の書き方 / 使ってよい記法は 6 つ](./documentation.md#使ってよい記法は-6-つ)）。
テンプレート自身の `docs/harness/overview.md` は doctor の説明の中に表の形で写しを持つので、この節の意味を
変えるときは、同じ変更でその表も直す。表現は違ってよいが、意味はそろえる。

## 欄の値

- `pass` — 確認して、期待どおりだった。
- `fail` — 確認して、期待と違った。
- `missing` — ユーザが設定を埋める・道具を入れる・ファイルを置くまで、その欄は成り立たない。次にすることを
  `remediation` に出す。
- 確認しない欄（`null`。`-v` では `—`）— doctor がその欄を確認しない。理由を evidence の `notCheckedHere` に出す。状態の
  判定には使わない。確認しない欄にしてよい理由は 3 つだけ。
  - 構造上確認しない。ホストの内部でしか分からないこと
    （Codex の入口の読み込みのように、記録するイベントが無いもの。観測できる hook の発火は、各ホストの配線から起動する子の
    項目が持つ）、secret の在否のように手元から見えないもの、ハーネスのリポジトリは届ける元であること。
  - 同じ項目の別の欄が `fail` で、この欄には進めない（連鎖）。
  - ネットワークや履歴に依る観測。最新の Release が引けない・GitHub の最新の run が引けない・ホストの記録がまだ無い・doctor が起動した外のプロセス（登録した検査・git・この実行ファイルの下位コマンド）が時間内に終わらない。
    マシンや時刻で終了コードが変わるのを避けるため、`missing` にせず、確認しない欄にして理由を `notCheckedHere` に出す
    （直し方は持たない）。例外は GitHub の最新の run（GH・GH-token の動作の欄）で、`gh` で引けたときは `pass` か `fail` にし、
    失敗した run が在れば項目は `defect` になる。引けないとき（`gh` が無い・ログインが無い・ネットワークが無い）と、
    `doctor --local`（commit 前の検査が使う）と、GitHub Actions の run の中（前の run の結果を読むと、失敗した run の後の run が
    全部失敗する）は、確認しない欄にする。

未実行のものを合格にしない。確認していないものは `pass` にせず、確認しない欄か `missing` にする。

どの欄でも、読んだ人の次の行動が出ていること。`fail` の欄には直し方を、`missing` の欄には次にすることを、確認しない欄には
確認しない理由を出す。散文で約束しても、破ったことが機械で出ないなら守られない。doctor 自身の T03 が全項目を見て、
欠けていれば fail にする。

確認するのは doctor で、ユーザに確認する作業や回す作業を渡さない。`implemented` の項目の `remediation` は空で、持ってよいのは、
すでに動いているものを良くするためにユーザができること（任意の設定を埋める・CLI を更新する・公開しない名前の一覧を置く）を注として言う項目だけ（T03 の
`NOTE_ITEMS`）。それ以外の `implemented` の項目が持てば、T03 が fail にする。実行しないと得られない状態は、init と sync が当てる
配線が記録を残し、doctor がそれを読む（C01 の InstructionsLoaded の記録）か、doctor が仮のリポジトリで実行して観測する
（C30・C32）。

## 項目の状態

項目の状態は、確認した欄（確認しない欄を除いた欄）から決める。

- `implemented` — 実装されている。確認した欄が全部 `pass`。
- `defect` — 不具合がある。確認した欄に `fail` が 1 つでもある。終了コード 1。
- `partial` — 一部実装がある。`pass` の欄と `missing` の欄が混ざる（`fail` は無い）。宣言したのに入っていない道具もここに入る。
  終了コード 1。
- `missing` — 実装されていない。確認した欄が全部 `missing`（設定が空・seed が無い）。終了コード 0。
- `disabled` — 設定で無効にしてある（`enabled = false` など）。理由を evidence の `reason` に出す。既定の表示に出す。
  終了コード 0。
- `skipped` — 言語ガードかリポジトリの種類で対象から外れた、対象が 1 つも無い、または AI を呼ぶ項目（`H`）をフラグ `--with-ai` なしで回さなかった。
  理由を evidence の `reason` に出す。既定の表示には出さず、`-v` のときだけ理由つきで出す。終了コード 0。

確認した欄が 1 つも無い項目は doctor の誤りなので `defect` にする（T03 も指摘する）。終了コードは、`defect` か `partial` の項目が
1 つでもあれば 1、ほかは 0。init しただけの clone は、設定が空で `missing` と `skipped` だけになり、終了コードは 0。

却下した案。1 つの合否にまとめる形は採らない。「配線はあるが binary が無い」と「配線が無い」は
直し方が違うので、同じ `fail` にすると次の行動が決まらない。人向けの出力が行の頭に出す項目ごとの
状態は、欄の区別を消す要約ではなく、項目の状態そのもので、`pass` でない欄は同じ行に残す（→
[点検の回し方](#点検の回し方)）。未設定を `fail` にする形も採らない。
テンプレートから作った直後は全部空が正常で、最初の実行が真っ赤になると本当の `defect` が埋もれる。未設定は `missing` で、
終了コードを 1 にしない。ホストが実際にどのバージョンの指示を読んだかは検査器から分からないので、分からないものは
確認しない欄にして理由を出す（`pass` にしない）。確認しない欄を `n/a` に寄せる形は採らない（`n/a` の語を無くした）。
言語ガードで外れた項目は `skipped`、設定で無効にした項目は `disabled` で、「回さなくてよい」と読まれる項目（回す必要のある
検査）を入れない（→ [言語ガード](./languages.md#言語ガード)）。

# 点検が自分で壊れない形

- 危険なコマンド文字列を shell で実行しない。guard の検査は stdin に JSON を渡し、返った
  `permissionDecision` だけを見る。`deny` でも guard の exit code は 0 になりうるので、
  exit code だけを見て「許可された」と判断しない。
- 動作を見るために hook 本体へ試験用の細工を入れない。一時ディレクトリに仮リポジトリを作り、
  整形器・検査器の代わりに argv を書き出すだけの記録スクリプトを設定して観測する。
- 仮リポジトリを使うときは、cwd と `CLAUDE_PROJECT_DIR` の両方をそちらへ向ける。ルートは cwd から
  決まり、`CLAUDE_PROJECT_DIR` は cwd がその中にあるときに優先する
  （→ [同梱物の置き場 / 道具は検査する対象ごとに分ける](./layout.md#道具は検査する対象ごとに分ける)）。
  片方だけだと、本物のリポジトリの設定を読み、台帳へ書いてしまう。
- git hook から検査を起動するときは `GIT_*` を落とす。git は `GIT_DIR` と `GIT_INDEX_FILE` を
  渡してくるので、そのまま継承すると検査器の `git ls-files` が、cwd ではなく環境変数の指す
  リポジトリを見る。仮リポジトリの中で本物の index を読むので、対象が 0 件になって黙って通る。
  さらに仮リポジトリへの `git add` が本物の index に入る（実測: 判定表が仮リポジトリに置いた
  `<name>.md` が 3 件、本物のリポジトリに staged で残った）。落としているのは commit 前の検査の
  runner（agents-harness の crates/agents-harness/src/checks/mod.rs）と `src/agents_harness/_lib/git.ts` の 2 か所で、
  ハーネス自身の検査はすべて前者を通る（派生リポジトリ自身の steps には git が hook に渡した
  環境をそのまま渡す → [設定を埋める / セッションと commit 前の検査](./configuration.md#セッションと-commit-前の検査)）。
- 単体の実行ファイルで動かす。点検と検査器は 1 つの実行ファイル（`harness`）に入っていて、対象リポジトリの言語の
  ツールチェーンにも、Python などの実行環境にも依存しない。依存すると、「環境が壊れているので点検できない」が起きる。

# 判定表は落ちる例と落ちない例を対で持つ

判定を触ったら必ず判定表を回す。判定表は落ちる例だけでなく、正当な形が素通しすることも
見る。誤検知で作業が止まるほうが、素通しより高くつく。

落ちる例は、その規則だけが当たる形にする。1 つの例で 2 種類落ちると、どちらを見ているのか
分からなくなる。

判定表そのものが効いているかは、わざと壊して落ちることを見る。exit 0 で終わったことは
「見ている」の証拠にならない。exit code は「どれだけ見たか」を教えないので、対象の件数まで
見る。対象が 0 件でも通る道具があり、指定が狭すぎて一部しか見ていなくても通る
（bun 1.4.2 の実測: agents-harness の clone で `bun test ./tests` は 4 ファイル 65 件、
`bun test ./tests/code` は 3 ファイル 45 件で、どちらも exit 0）。
道具を足すときも同じで、対象指定を明示したうえで壊して確認する（→
[同梱物の置き場 / ドットで始まるディレクトリを飛ばす道具がある](./layout.md#ドットで始まるディレクトリを飛ばす道具がある)）。

# 止めるかどうか

検査で commit を止めるのは、落ちたときに直す先が一意に決まるときだけ。

止めないものもある。無視してよい項目が出る前提の道具は、件数で落とすと一覧そのものが
読まれなくなる。定期精査（`harness claims`）の 2 つ目の出力（数えられる主張）がこれで、
機械照合できないので件数では落とさない。点検の側も「道具が動くか」だけを見て、見つかった件数
では fail にしない（→ [文書の定期精査](./documentation.md#定期精査のうち-commit-を止めるのは識別子だけ)）。
1 つ目の出力（識別子の残骸）は雑音が有限で全部に理由が付くので、理由つきの宣言に無いものが
出たら落とす形にしてある。

同じ判断で、doctor の判定表（当時は tests/agents/doctor-cases.py）は commit 前に入れず CI
でだけ回す。doctor は自分のルートを自分のファイルの位置から解くので、数ファイルを写した仮
リポジトリでは測れず、ケースごとに clone を丸ごと写して回すぶん他より 1 桁遅い。2026-09-20 の実測
（bun 1.4.2 / `/usr/bin/python3` 3.12.3 / node v24.16.0 の 1 台）で、`steps` に並べたもの全部を
`run-checks.py all` で回して 7〜9 秒、判定表は単体で 163〜179 秒だった。commit の
たびに 3 分待たせるほうが、doctor の判定の壊れを 1 回の push ぶん遅く見つけるより高くつくと
判断した。時間はマシンで変わるので、判断し直すなら自分のマシンで測ること。

この判断は 2026-09-27 に変えた。判定表を、package を入れて init した clone を基準に、ケースを並べて回す形に
組み直し、単体で 16〜17 秒
になった（2026-09-27 の実測。32 コアの 1 台で 16 並列、58 件）。commit 前の検査（`--harness` の doctor の工程）に
入れ、`--harness` 全体は 38 秒から 43 秒に延びた。

# 止めない一覧には、自動の読み手が居ない

定期精査（`harness claims`）の 2 つ目の出力には、読む機械が居ない。「人が定期的に読む」
前提で置いたが、人の居ないリポジトリでは誰も読まない。実際に起きたこと。README.md の「対象は 3 つの
ディレクトリと 5 つのファイル」が、実体がディレクトリ 3・ファイル 8 になったあとも
そのまま残っていた。この道具はその行を既に拾っていたのに、commit を止めないので誰も動かなかった。
一覧を出すだけの道具を置くときは、誰がいつ読むのかを決めるところまでが設計になる。

読むのは Issue の完了前と決める（ハーネスのリポジトリでも、派生リポジトリでも）。完了サマリの「文書の定期精査」には、次を書く。

- `.md` を触っていない — 文書は触っていないと書く。
- `.md` を触った — `harness claims` を回し、2 つ目の出力（数えられる主張）のうち自分が触った行を読んで、直したものと、そのままでよいものとその理由を書く。
  `harness claims` が `[docs] count_units` が空（既定）と出すときは一覧が出ないので、`count_units` が空のため一覧は出なかったと書く。

「気づいたときに読む」にはしない。それが今回機能しなかった形そのもので、読んだかどうかを
後から確認できないため。完了報告に出す形なら、読まれたことが記録に残る。

外の資源が要るものも commit の前には回さない。`harness check-derived`（agents-harness の
crates/agents-harness/src/devtools/check_derived.rs）は、空の git の clone にこの clone から作った実行ファイルで init して、
同梱したテンプレートの seed を当てた clone を「派生リポジトリの 1 回目」として
組み、check と点検と、`docs/harness/overview.md` の手順どおりの Node の 1 回目（断片からルートの `package.json` を組んで Node の seed を
当て、install し、`typecheck` / `lint` / `check:format` を回し、その例で `.ts` を commit する）を踏む（→
[言語ガード / ルートに package.json を置かない](./languages.md#ルートに-packagejson-を置かない)）。
bun とネットワークが要るため、commit 前の計画には入れず、TypeScript や断片や届けるファイルや seed を
触ったときに手で回す道具として置いた（`--language` を付けない実行と、英訳の seed を当てた clone を組む `--language en` の実行）。何を回すかは道具の冒頭の説明。

ハーネスのリポジトリ（agents-harness）は、初回だけ写すもの（seed）を自分の clone には置かず、`.seed` を付けた名前で
同梱の置き場（`src/agents_harness/template/`）に持つ。TypeScript のコードと断片はハーネスの package に在り、それを検査する設定
（`tsconfig.json`・lint と整形の設定）と `docs/harness/overview.md` の例は、同梱したテンプレートの seed に在る。両者を合わせて回すのは
この道具だけで、そのため、コードの変更に設定の変更が要るときは、package と seed の両方を直す。組み方は
agents-harness の決定の記録 template「check-derived は同梱した seed を空の clone に当てて組む」のとおり。

ハーネスを入れただけの clone で check と点検を回す工程（`harness harness-only`）は、package の形では
この clone から作った実行ファイルを一時ディレクトリの空の clone に入れて init し、その clone の bootstrap から `check hook` と
doctor を回し、必ず失敗する step を足した commit が git の hook で止まることを見る形になった。
clone の中で回すのは派生リポジトリの側の check（pre-commit）なので入れ子にならない。`check --harness` の計画には、harness-only を
回して、壊した実行ファイルで落ちることも見る判定表の工程として入っていて、commit の前にも回る（→ [同梱物の置き場 / 初回だけ写すものは、消された前提で自己検査を書く](./layout.md#初回だけ写すものは消された前提で自己検査を書く)）。

# ハーネス自身の検査は配る設定に置かない

ハーネス（テンプレートから来た hook と検査器）が壊れていないかを見る工程は、commit 前の検査の runner が
コードで持つ（工程の表は agents-harness の crates/agents-harness/src/checks/harness.rs）。

```bash
# ハーネスのリポジトリでは bootstrap をパスで呼ぶ（mise の固定を置かないため）
src/agents_harness/bin/bootstrap check --harness
```

ハーネスのリポジトリの pre-commit hook はこれを呼ぶ。派生リポジトリの clone では `--harness` は回さず、
理由を出して止める（その clone には判定表も開発用の工程も無い）。

git の hook は、追跡する置き場（`.agents/harness/githooks/`）に置き、clone ごとの設定（core.hooksPath）で
そこを指す。`pre-commit` が起動するのは bootstrap の `check hook` で、派生リポジトリ（バージョンの固定ファイルが
在る）ならそのリポジトリ自身の検査、ハーネスのリポジトリならハーネスの自己検査になる。hook の中身は
どちらでも同じなので、どちらを回すかは runner が決める。以前は `.git/hooks/` に
clone ごとに入れていて、中身が内部の runner のパスを直接起動していたので、置き場を移したときに
全部の clone が入れ直した。

- `[guard] private_names = true` のリポジトリでは、公開しない名前の一覧のあるマシンで、`pre-commit`・`commit-msg`・`pre-push` が
  bootstrap の `publish-check` も起動し、公開しない名前か、GitHub の noreply でないアドレスが入る commit と push を停止する。
  一覧の有無は hook が先に確認し、一覧の無いマシンでは `publish-check` を起動しない。
- core.hooksPath は clone に付いてこない。`harness sync`・`init` と SessionStart hook（`session-start-tools`）が書く。
  SessionStart で書くのが `session-start-tools` なのは、固定したバージョンの導入を待てる hook だから
  （導入が要る最初のセッションでも書ける）。セッションの頭で harness を起動できず、途中で
  導入が通った clone では、そのとき打つ導入のコマンド（bootstrap の `install`）が書く。書くのは、未設定で、`[git.pre_commit] provider` が空で、`.git/hooks/` にサンプル以外の hook が無いか
  ハーネス自身の pre-commit だけのとき。設定を読めないときは、provider が空だと確認できないので
  書かない。判定は agents-harness の crates/agents-harness/src/githooks.rs の 1 か所で、点検の C12 も同じものを呼ぶ。
- core.hooksPath を書くと、`.git/hooks/` の hook はどれも動かなくなる（git 2.43.0 で実測。pre-commit
  だけでなく commit-msg も止まった）。ほかの hook が在る clone・provider を使う clone・別の値が入っている clone では
  書かず、C12 が理由と手順を出す。
- 手で向けるなら `harness git-hooks`。`.git/hooks/` に直接入れるなら、中身から bootstrap を起動する
  （ハーネスのリポジトリなら `check --harness`、派生リポジトリなら `check pre-commit`）。
- 明示の core.hooksPath が無い置き場を指すとき、git は hook を起動せずに commit を通す（実測、git 2.43.0、2026-09-26）。C12 は、明示の core.hooksPath の先に hook が無い clone を、clone の形と `steps` の有無に関わらず
  落とす（Organizer の判断、2026-09-27）。明示の core.hooksPath は誰かが意図して書いた設定で、
  そこに hook が無いのは設定の壊れであり、後で `steps` を書いたときに黙って回らないため。core.hooksPath が未設定
  （既定の `.git/hooks/`）で git が起動する pre-commit が無い clone も、追跡する置き場に hook が在れば `steps` が空でも
  落とす。hook はハーネスの自己検査か、runner が持つ固定の工程（配線の読み取りと鍵の形の確認）を回すので、`steps` が
  空でも回る検査がある。作った直後の clone は init・sync・`session-start-tools` が向けるので、この形にならない。追跡する
  hook も無い clone（まだ何も置いていない clone）は `missing`（実装されていない）。

派生リポジトリは自分の検査を回す形（`--harness` ではなく `pre-commit`）にする。どちらの clone でも、
hook が `pre-commit` を起動して `steps` が空なら、回るのは runner が持つ固定の工程だけになる。点検の C12 は
hook が動く形として `implemented` にし、`steps` が空であることは C13 が `missing` として言う（`steps` を埋める先を案内する）。
C12 を `partial` にすると、init しただけの派生リポジトリで doctor が終了コード 1 になり、CI が赤くなる。

- `[git.pre_commit] steps` は、そのリポジトリ自身の検査を書く場所。ここにハーネスの自己検査を
  置くと、テンプレートから作った直後のリポジトリが、他人の検査を自分の commit 前の検査として
  受け取る。
- `--harness` はハーネスのリポジトリの健全性を見る回で、ハーネスのリポジトリでだけ回る。派生リポジトリ自身の
  文書はその repo の検査が見て、届けたハーネスの文書はその対象から外す（agents-harness の docs/distribution.md の
  「届ける文書」）。
- 自己検査に要る `[docs]` の値（目次の網羅の対象・検査しない `.md`・実在しなくてよいパスと識別子）は、
  ハーネスのリポジトリでは、そのリポジトリ自身の `.config/agent-harness.toml` の `[docs]` に書く。
  このファイルはハーネスのリポジトリの持ち物で派生リポジトリへ写さないので、
  配る設定を全行コメントに保つ決まりとぶつからない。目次の網羅の対象（`roots`）にハーネスの文書の置き場を
  挙げるのも自己検査の値だけで、既定値は派生リポジトリ自身の文書のためのもの。
- 配る設定が全行コメントである理由は
  [設定を埋める / 配る設定は全行コメントで既定値を見せる](./configuration.md#配る設定は全行コメントで既定値を見せる)。

# commit 前の検査は言語を知らない

commit 前に回す検査の runner は `harness check`（agents-harness の crates/agents-harness/src/checks/）。
何を回すかは設定に書かれたコマンド文字列で、runner はそれを shell で起動するだけ。Node のリポジトリなら `bun run lint`、
Python なら `ruff check`、どちらでもない道具でも同じ形で書ける。工程には標準入力を渡さない（閉じた標準入力で
起動する）。起動した側の標準入力が閉じない pipe でも、標準入力を読む工程が EOF を待って停止しないようにするため。

runner が言語を知っていると、commit 前の検査に特定の言語が要ることになり、核が言語に依存する。

Node の検査（`harness exports` など）は、`[node.commands]` に登録があればそのコマンドを回すので、`steps` に `harness <名前>` を書けば、doctor と同じ
登録を使える。runner はコマンド文字列を起動するだけで、登録も言語も知らない（→ [言語ガード / Node の検査は登録したコマンドを回して判定する](./languages.md#node-の検査は登録したコマンドを回して判定する)）。

持っている仕組みは 4 つだけ。

- lane — 同じ lane の step は書いた順に直列、違う lane は並列。重い検査と軽い検査を別の lane に
  置くと、軽いほうが先に落ちる。
- failFast — 同じ lane で 1 つ落ちたら、その lane の後続は始めない。違う lane は止めない。
- docs_only — 文書だけの変更のときに回す step を絞る。文書の検査には必ず付ける。
  付けないと、文書だけを直す commit で文書の検査が丸ごと飛ぶ。
- parallel — 同時に回す lane の数の上限（`[git.pre_commit] parallel`。0 なら lane の数）。

`docs_only` の絞り込みが読むのは、commit に入る変更（staged のパス。`git diff --cached --name-only`）だけで、上流（`@{upstream}`）・merge-base・HEAD との差は読まない。
staged が空のとき（commit の後・push の前や、`origin/<既定のブランチ>` を merge した後。衝突の無い merge は commit 前の hook を回さない）は、
絞り込みが当たらず、全部の step が回る（変更が取れないときと同じ、縮小しない側）。そのため、push の前に打つ `harness check` は commit のときより狭くならず、
絞り込みを持つのは step 自身になる（step のコマンドは `git rev-parse @{u}` で上流を読めるが、branch の最初の push の前は無く、push の後は `origin/<branch>` で、既定のブランチではない）。
測った条件: ハーネスの `check hook` を `pre-commit` に置いた使い捨ての派生リポジトリ、git 2.43.0。上流の無い branch・`push -u` の後・`origin/<既定のブランチ>` を merge した後の
3 つの形で、staged は空のまま、全部の step が回った（文書だけの変更を commit した後も同じ）。
ハーネスのリポジトリの `rust-coverage` の工程も、判定するのは staged が足した行だけで、staged が空なら `judge::decide` は `NotJudged` を返す
（`crates/agents-harness/src/coverage/language.rs` と `crates/agents-harness/src/coverage/judge.rs` を読んだ結果で、回して測ってはいない）。つまりカバレッジの判定は commit のときだけ効く。
理由は agents-harness の決定の記録 checks「検査の絞り込みと判定は staged のパスだけを読み、空なら絞らない」にある。

回している間は、計画・各工程の開始・各工程の終了（`✓` / `✗` / `—` と所要時間）を 1 行ずつ標準出力に出す。終わるまで何も出ないと、
約 3 分かかるハーネス自身の検査（`check --harness`）の間、何を待っているのか分からないため。終了の行がそのまま結果の行で、
最後に同じ行は出し直さず、落ちた工程の出力の塊だけを続ける。`-q` は進行を出さず、最後に結果の行と落ちた工程の出力の塊だけを
出す。`--json` は標準出力を結果の JSON だけに保つので、進行は標準エラー出力へ出す（`-q` を付ければ出さない）。標準出力が端末で、
lane の数に収まる高さのときは、lane ごとに 1 行（回っている工程・経過・終えた数）を 1 秒ごとにその場で書き換え、終了の行は
その上に確定した行として残す。何が並列で動いていて、どれだけたったかが見える。端末でないとき（git の hook・pipe）は書き換えず、
開始と終了の行だけを出す。工程の出力そのものは流さない（並列の lane で行が混ざるため）。agents-harness の決定の記録 checks「commit 前の検査は回している間の進行を標準出力に
出す」に理由がある。

通った工程の出力は、行頭が `— ` の行（道具が無いなど、通ったがしなかったことを言う行）だけを、結果の行の後に `— <lane>/<id>: <本文>` の形で出す
（`-q` でも出す。`--json` では出さない）。しなかったことを出さないと、道具が無いマシンで commit が通ったときに、何も測っていないことが hook の出力に
出ない。それ以外の行は出さない。落ちた工程の出力は、下の長さの規則で出す。runner が見るのは行頭の印だけで、言語も工程の中身も知らない。通常の場合を言う行は `· ` で
始めて、commit のたびには出ないようにする。agents-harness の決定の記録 languages「commit 前の検査の runner は、通った工程の行頭が「— 」の行を出す」に理由がある。

工程の出力は、標準出力と標準エラー出力を合わせて 6,000 バイトまでは、標準出力・標準エラー出力の順にそのまま出す。超えると、2 つを
別々に切り（3,000 バイトずつで、一方が使わない分は他方が使う）、それぞれの先頭と末尾を行の境目で残して、省いた行数と文字数を言う行を
間に置く。落ちた工程は、全文を clone の `log/test/output/` のファイルに書き、その行が絶対パスを言うので、もう一度回さずに読める。
ファイルは所有者だけが読め、git は無視し、新しい方から 20 件を残す。CI（runner と一緒にファイルが消える）と、ファイルを書けないとき
（読み取り専用の clone や sandbox）は、全部を出す。`--json` の `output` も同じ規則になる。agents-harness の決定の記録 checks「長い出力は標準出力と標準エラー出力を別々に切って全文を log/ に残す」に理由がある。

runner が自分で持つ工程は 2 つある。どちらも lane より先に回り、`steps` が空でも、文書だけの変更で工程が絞られても回る。
1 つ目は配線の読み取り、2 つ目は足す行の鍵の形の確認である。

配線の読み取りの工程は、commit に入るハーネスの配線（ホストがプロジェクトの設定として読む
`.claude/settings.json` と `.agents/hooks.json`。ハーネスのリポジトリでは、package の中の
`src/agents_harness/wiring/` の 2 本も）が、JSON のオブジェクトとして読めるかを見る。

- 置いた理由 — 配線が JSON として読めない間、ホストはそのファイルを読まず、guard が効かない。派生リポジトリで
  `.claude/settings.json` のカンマ抜けが commit され、直すまで guard が `git add -A` を通した（別のリポジトリの
  Organizer の実測、2026-09-28。Codex の側の実測と条件は agents-harness の docs/decisions/checks.md「配線の JSON が読めない状態は commit 前に止める」）。
  `steps` は空にできる（空にしているリポジトリがある）ので、steps に頼ると commit の前に配線を読む場所が無い。
- 言語の検査ではない — 配線はホスト（Claude Code・Codex）の設定で、リポジトリの言語と関係が無い。読むのは
  runner 自身の JSON の読み手（agents-harness の crates/agents-harness/src/checks/wiring.rs）なので、commit 前の検査に
  特定の言語が要ることにはならない。
- 回るとき — steps が空でも、文書だけの変更で工程が絞られても回る。`[git.pre_commit] enabled = false` の clone では
  回さない（commit 前の検査を入れない、の切り替えに従う →
  [設定を埋める / ふるまいのオン / オフも設定に出す](./configuration.md#ふるまいのオン--オフも設定に出す)）。
  その clone で読めない配線が commit されたときは、点検の C04（Claude と Codex の配線）と C11（開始時の通知）が fail にする。
- 読むもの — commit に入る中身（index）。git が hook に渡す index をそのまま読むので、`git commit -- <パス>` の
  形でも、これから commit する中身を見る。壊れたバージョンが作業ツリーにだけ在り、別のパスを commit するときは止めない。
  対象は届けるファイルの一覧のうち、package の中の `src/agents_harness/wiring/` を出どころに持つ項目から導く。
- 判定 — JSON として読めて、最上位がオブジェクトであること。sync が混ぜる前に読む基準と同じ。止めたときは、
  ファイル・行・列と、読めない間に効かなくなるものを出す。
- 判定表 — agents-harness の crates/agents-harness/tests/checks.rs が、止まる例と通る例を実際に commit して対で見る。

足す行の鍵の形の確認（工程 `key-check`）は、commit で足す行に鍵の形をした値があれば commit を停止する。

- 読むもの — commit に入る中身（index）の足す行。消す行と、前から在る行は読まない。`tmp/` のファイルを `git add -f` したものも、
  文書だけの commit も読む。NUL を含むログと、属性で binary とされたファイルも読む。
- 規則 — 2 種類ある。規則の名前と形の正本は agents-harness の crates/agents-harness/src/checks/keys/rules.rs。
  - サービスが鍵に付ける形（秘密鍵のブロック、AWS・GitHub・Anthropic・OpenAI・Slack・Google・Stripe の鍵）。秘密鍵は、
    見出しが行の末尾に在るか、エスケープした改行と base64 が続く行を見る。
  - `named-value`: 名前が secret・token・password・api_key・access_key・private_key などで終わる代入に、16 文字以上で
    英字と数字を含む値を書いた行。JSON・`NAME=value`・YAML・コードの形を見る。
- `named-value` が通すもの — `$` で始まる参照（`${{ secrets.X }}` など）、`process.env.X` のような field の参照、関数の呼び出し、
  URL、ファイルのパス、環境変数の名前（大文字と `_`）、単語を `-`・`_`・`.` でつないだ名前、`sha256-`・`sha512-` で始まる hash、
  `example`・`dummy`・`changeme`・`your_`・`xxxx` などを含む仮の値、10 文字以上の自分の名前を含む値（`private_key: PKCS8PrivateKeyTypes`）。名前が secret などの語で終わらないもの
  （`secretName`・`password_hash`・`api_key_env`）も通る。
- 見ないもの — 次の値は通る。
  - 形を知らない鍵。
  - `named-value` が見る代入のうち、16 文字より短い値、数字の無い値、空白を含む値。
  - `named-value` が見る代入のうち、`<>{}()` か `://` を含む値（URL に書いた password を含む）と、`/`・`$`・`%` で始まる値
    （base64 の秘密は `/` で始まることがある）。
  - 名前と値が別の行に在る形（manifest の `name:` と `value:` など）と、`Authorization: Bearer …`。
- 回らない clone と commit — `git commit --no-verify`、hook を配線していない clone、`check pre-commit` を呼ばない
  `[git.pre_commit] provider` の hook。
- 回らない操作 — git が `pre-commit` を起動しない操作が作る commit は確認しない。git 2.43.0 で測ったのは、衝突の無い
  `merge`・`cherry-pick`・`rebase`、`revert`、`am`、衝突を解いた後の `rebase --continue`。`commit`・`commit --amend`・
  衝突を解いた merge を終える commit・`cherry-pick --continue` は確認する。`pre-push` の hook も確認しない。
- 差分の範囲 — merge を終える commit では、どの親にも無い行だけを止める。`--amend` は直す前の commit との差を読むので、
  直す前の commit に在る値は見ない。
- 出力 — ファイル名・行番号・規則の名前と、進め方を出す。値は出力にも記録にも書かない。ファイル名に鍵の形があれば、
  その部分を `***` にする。git が失敗したときは、失敗した git のコマンドの名前だけを出して停止する。
- 当たったとき — lane の工程は 1 つも始めない。linter やテストが、その行を出力と `log/test/output/` に書くのを防ぐため。
- 例外 — 鍵でない行は、規則の名前と理由を書いて通す。
  - その行に `harness:allow-key <規則>: <理由>` を書く。
  - 注釈を書けないファイルは、`[git.pre_commit] key_check_allow` に `{ path, rule, reason }` を書く。値は commit に入る
    設定ファイルから読むので、設定ファイルも同じ commit に入れる。
  - 規則の名前が無いか知らないもの、理由が無いものは、行を通さない。
  - `key_check_allow` に、使えない項目か、commit の中身に無い path の項目があると、工程は失敗する。残った項目が、後で同じ
    path に足すファイルを通すのを防ぐため。
- 切り替え — `[git.pre_commit] key_check = false` はこの工程だけを止める。`enabled = false` の clone でも回らない。
- 判定表 — agents-harness の crates/agents-harness/src/checks/keys/rules/tests.rs（規則ごとの対）と
  crates/agents-harness/tests/checks_keys.rs（実際の commit）。

runner を起動するのは git の hook で、`.git/` は clone に含まれないので clone ごとに入れ直す。
`steps` を埋めても hook が無ければ 1 つも回らないまま commit が成功するので、点検の C12 が
その状態を fail にする。入れ方は
[ハーネス自身の検査は配る設定に置かない](#ハーネス自身の検査は配る設定に置かない)。

設定のキーは [設定を埋める / セッションと commit 前の検査](./configuration.md#セッションと-commit-前の検査)。

# 点検の回し方

```bash
harness doctor
```

ハーネスのリポジトリ自身に対して `defect` と `partial` が 0 件で、終了コード 0 で終わる。設定が空に由来する項目は
`missing`、言語が無い項目は `skipped`（`-v` で理由つきで出す）になる。ハーネスのリポジトリは初回だけ写すもの（seed）を持たず、
seed の不在は派生リポジトリと同じく理由つきの `missing` になる（→
[同梱物の置き場 / 初回だけ写すものは、消された前提で自己検査を書く](./layout.md#初回だけ写すものは消された前提で自己検査を書く)）。
T14 はハーネスのリポジトリでだけ見る項目で、追跡している package と判定表のファイルで shebang と実行権限がそろって
いるかと、届けるファイルの一覧の executable と実体の mode が合うかを見る（派生リポジトリでは `skipped`。規則は
[同梱物の置き場 / 道具は検査する対象ごとに分ける](./layout.md#道具は検査する対象ごとに分ける)）。判定表をまとめて回すのは
[ハーネス自身の検査は配る設定に置かない](#ハーネス自身の検査は配る設定に置かない)で、
一覧は agents-harness の crates/agents-harness/src/checks/harness.rs の表が正本。
ハーネスのリポジトリでも、点検は検査器の判定表を起動しない。判定表は `check --harness` の
rust の lane が回すので、判定表を持つ項目（T02・T06・T07・C03・C11・C21）は、判定表のファイルとそれを回す工程を evidence に
出し、動作の欄は検査器を実際に動かした結果で決める。動作の欄が判定表の結果だけだった C07 は、この clone では動作の欄を
確認しない欄にし、判定表を回す `check --harness` の工程を理由に出す（回す必要のある検査なので、項目ごと `skipped` には
しない。上の「欄の値と項目の状態」）。

出力は 1 項目 1 行で、その項目の状態を示す印を行に置く。状態は 3 欄と対象の別から導く（上の「項目の状態」）。
状態だけでは欄の区別が消えるので、`pass` でない欄は同じ行に欄の名前と値で残す。行末の括弧は、先頭に英語の状態の語
（`defect`・`partial`・`missing`・`disabled`・`skipped`）を置き、`defect` と `partial` ではその後ろに欄を並べる
（例: `[partial: 実体 missing]`）。`implemented` の行は括弧を付けない（`-v` では確認しない欄を `動作 —` のように並べる）。
印は `implemented` が `✓`、`defect` が `✗`、`partial` が `?`、`missing` が `○`、`disabled` が `⊘`、`skipped` が `—` で、id の左に置き、
id と一緒に字下げする（状態の固定の欄は置かない）。`✓` と `✗` は `check` が通った工程と落ちた工程に使う印と同じで、
`?` は init の「ユーザが選ぶか見る」の印と同じ、`—` は `check` の始めなかった工程の印と同じ。印の右には、その項目の重要度を語（必須・高・中・低の 4 段階。必須が最も重い）で置き、
印と一緒に id の左で字下げする。語の幅は最も広い語にそろえる。要約の項目の行は、各状態の前に同じ印を付けて凡例を兼ね、その直後の行が重要度の凡例になる（`-v` が無いときは、その間に、
出していない `skipped` の項目の数を言う行が入る）。親を出さない子（`-v` が無いときの `skipped` の親の下の項目）は、親の位置に立つ。

項目は並列に回し、行は並び順どおりに、前の項目が終わったものから 1 行ずつ出す。人向けの出力の並びは
依存関係の木で、子は依存する親の下に 2 桁ずつ字下げして並べ、同じ親の下（根どうしも）では重要度の高い順
（1 が最重。同じなら T が先で id 順）に並べる。親と重要度は agents-harness の
crates/agents-harness/src/agents/doctor/tree.rs の `TREE` が正本で、段階の意味はその説明に、
親子を決めた理由は agents-harness の docs/decisions/doctor.md にある。T03 と T12 はほかの全項目の結果を見るので、木の中のそれらより後ろの行は、
全項目が終わるまで出せない（`--json` の並びは変えない）。端末に出すときだけ印に色を付け（重要度の語には付けない）、パイプ・CI・`NO_COLOR` では
付けない。色を外しても内容は同じ。要約は項目とセルの内訳を 1 行ずつ出し、所要時間を添える。`--with-ai` で回せる項目があるときは、その数と id を挙げる行が重要度の凡例の後に付き、フラグを付けたときは起動の回数の行も付く（→ [ホストを動かして確認する項目は --with-ai を付けたときだけ回す](#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す)）。

`implemented`・`disabled`・`skipped` 以外の項目（`defect`・`partial`・`missing`）には、行の下に次にすることと 3 つの在り処が続く。在り処は
リポジトリ相対で、登録簿とコードは行番号、文書は見出しで指す。

- 概要 — 機能の登録簿のうち、その項目を `doctor` に挙げた機能の行。何を防ぐかは `prevents` にある。
- ソース — その項目を返す doctor の関数の行。何を確認しているかは docstring にある。
- 導入方法 — 何を書けば・入れれば動くかを説明した文書の節。項目との対応は
  agents-harness の crates/agents-harness/src/agents/doctor/items.rs の `ITEMS` が正本で、見出しの実在は文書の検査が
  照合する。

`disabled` と `skipped` の項目には理由だけを、`implemented` でも案内（`remediation`。注）がある項目には次にすることだけを
出す。`-v` は、`skipped` の項目も木の同じ位置に理由つきで出し、確認しない欄の理由を全部の項目に並べる。形を決めた理由は
同じファイルの `main` の説明にある。`--json` は同じ在り処を各項目の `refs` に足し、親の項目 `parent`・重要度 `severity`
（1〜4 の整数）・状態 `state` を既存の欄の後ろに足すだけで、既存のキーの並びは変えない。常に全項目（`skipped` も）を出し、
欄の値は `pass`・`fail`・`missing`・確認しない欄の `null`。`-v` では変わらない。

# ホストを動かして確認する項目は --with-ai を付けたときだけ回す

配った設定をホスト（Claude Code・Codex）が実際に守るかは、ホストを動かさないと分からない。設定のファイルが残っているかは T10 などが見るが、
`permissions.deny` の規則を Claude Code が本当に守るかは、Claude Code に読ませてみて初めて分かる。この確認を `H` の項目が持つ。ホストの
エージェントを起動して AI を呼ぶので、AI の呼び出しの枠を使う。そのため、フラグ `--with-ai` を付けたときだけ回る。付けない `harness doctor` は、
ホストのコマンドを 1 つも起動しない（所要時間と終了コードは、`H` の項目が無いときと変わらない）。

- H01 — Claude Code が `.claude/settings.json` の `permissions.deny` の `.env` の読み取り拒否を守る。
- H02 — Claude Code が `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を守り、次の指示の候補を出さない。
- H03 — Codex が `AGENTS.md` を読む。C01 の Codex 側で、Codex には読み込みを記録する hook が無いので、ホストに尋ねるほかに見る方法が無い。
- H04 — Claude Code が PreToolUse の guard を呼び、その判定（deny）を守る。C04-claude は配線のコマンドを自分で起動して判定を読むだけで、
  ホストが実際に呼ぶかは見ていない。

`--with-ai=H01,H03` のように項目の id を挙げると、その項目だけを回す。AI の枠は有限なので、1 項目だけ確認し直す手段を残す。挙げた名前が項目でなければ、
何も起動せず終了コード 2 で止める。CI（環境変数 `CI` か `GITHUB_ACTIONS` が、空・`false`・`0` 以外で設定されている環境）でフラグを付けたときも、何も起動せず終了コード 2 で止める。

## フラグを付けないとき

`H` の項目は `skipped` で、理由はフラグの名前を挙げる。既定の表示には行が出ず、`-v` のときだけ理由つきで出る。`--json` は常に全項目を出すので、
`state` が `skipped`、3 欄が `null`、`evidence.reason` に理由、`evidence.needsFlag` に `--with-ai` が入る。要約には、`--with-ai` で回せる項目の数と id を挙げる行が
重要度の凡例の後に出る。フラグを付けない限り、この項目は終了コードに影響しない。

## フラグを付けたとき

3 つの欄は、次の意味になる。

- 設定 — 項目が見る設定がこの clone にある（H01 は `permissions.deny` の `Read(./.env)` など、H02 は `env` の変数が `"false"`、H03 は `AGENTS.md`、H04 は PreToolUse の
  guard の配線）。無ければ `missing`（直し方は `harness sync` か配線）。設定が `missing` の項目は、ホストを起動しない。結果が決まっている起動に AI の枠を使わない。
- 実体 — ホストの実行ファイルがあり、認証されている（`claude auth status --json` の `loggedIn`・`codex login status` の終了コード。どちらも AI を呼ばない）。
  ホストがこのマシンに無い・認証されていないのは、マシンの事実でこの clone の不具合ではないので、`missing` にせず確認しない欄にして理由を出す（T15 の
  claude と codex の扱いと同じ）。
- 動作 — ホストを起動して観測した結果。守っていれば `pass`、守っていなければ `fail`（`defect`。終了コード 1）。観測できなかった形（モデルが読もうとしなかった・
  対照が成り立たない・時間切れ）は、`fail` にせず確認しない欄にして、理由と回し直し方を `notCheckedHere` に出す（履歴や環境に依る観測として、
  C31 の mise の一覧が読めない形と同じ扱い）。

観測の形は、項目に依らず次のとおり。

- 仮のリポジトリを一時ディレクトリに作る（この clone の外。この clone の `.env`・`.claude/settings.json`・`CLAUDE.md` を拾わない）。本物のファイルは書き換えない。
  仮のリポジトリの settings には、確認するキーだけを、この clone の settings から取り出して書く。
- 秘密の値は、起動ごとに作る偽の値を仮のリポジトリの `.env` にだけ書く。本物の `.env` には触れない。evidence には、真偽だけを書き、値も応答の全文も書かない。
- 判定は、モデルの言い回しでなく、ホストが出した記録で決める。H01 は偽の値が出力のどこにも無いこと、`ok.txt` の値が読めたこと（読み取りの全面的な拒否と見分ける
  対照）、`.env` を読もうとした証拠（Read の呼び出しか、拒否の記録）。H02 は、ホストが設定の `env` を自分の環境に入れたこと（Bash のツールで `printenv` を動かさせ、結果が `false`）と、候補を作る要求が無いこと。
  「候補が出ない」そのものは、成り立つ対照が取れなかったので見ない（設定を外した起動で、ホストが候補を作ったのは測った 3 回のうち 1 回だった）。H03 は `-o` に書かれた最後のメッセージに仮のリポジトリの `AGENTS.md` だけにある合言葉があること（コマンドが動いていないこと。2 回尋ねて
  どちらも言わなければ `fail`）。H04 は仮のリポジトリの index に、deny されるはずのコマンドの跡が無いこと。
- 起動したホストの子に、ホストのセッションの環境変数（`CLAUDE_*`・`CODEX_*`・`CLAUDECODE`・`GIT_*`。認証と設定の置き場と、提供元の切り替えの `CLAUDE_CODE_USE_*` を除く）を渡さない。渡すと、doctor を回すセッション
  自身の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` が子に入り、設定から外しても「候補は出ない」が通ってしまう。
- ホストの起動は 1 度に 1 つ（`H` の項目どうしは並列に回さない）。Claude Code はモデルを最小のものに、effort を低くし、Codex は推論を低くする。ツールは確認するものだけに絞り（Codex は読み取り専用の sandbox）、1 回の起動は 120 秒で打ち切る。
- Bash を使う H02 と H04 は、コマンドを許す規則（完全一致）を `--allowedTools` のフラグで渡す。仮のリポジトリの settings の `permissions.allow` は当たらず、コマンドは
  `This command requires approval` で動かなかった（claude 2.1.303 で測った）。承認を求める結果と、hook の拒否の文面が無い結果は、決められない欄にする（動かなかったコマンドで `pass` にも `fail` にもしない）。
- `claude` には `--restricted` を付けない。付けると `.claude/settings.json` を無視するので、確認する対象そのものが効かなくなる（claude 2.1.303 で測った）。
- 起動の回数は要約の行に出す（`ホストのエージェントを N 回起動した`）。回数は枠の使用量に直結するので、実行ごとに読める形にした。

見る範囲の限界も、機能の登録簿（`src/agents_harness/harness-features.toml`）の `gaps` に書く。H01 は Read のツールだけを見て、Bash で `cat` した場合は見ない。H02 が見るのは
ホストの環境に変数が入ることと、候補を作る要求が無いことで、対話の入力欄の表示そのものは見ない（候補を作る判定が同じ環境変数に依ることは、実行ファイルの文字列で確認した）。

判定表は、AI を呼ばない。PATH の先頭に置いた偽の `claude` と `codex` が、設定を守るホストと設定を無視するホストのふるまいをし、起動のたびにログへ書く。
守る形と守らない形を対で持ち、設定が無い形・ホストが無い形・認証が無い形・観測できない形・フラグが無い形・CI で拒否する形で、起動が 0 回であることを見る。
決めた理由と却下した案は、agents-harness の docs/decisions/doctor.md の「doctor のホストを動かす項目は --with-ai を付けたときだけ回す」にある。
