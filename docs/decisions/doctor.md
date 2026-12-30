# doctor — 決定の記録

点検（doctor）と、その判定表（doctor-cases）についての決定を、話題ごとに並べる。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にある。
欄の値と項目の状態の意味は [src/agents_harness/docs/checks.md / doctor の観点と項目の状態](../../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態)にある。
項目の名前（C05・T10 など）は、点検の項目の id である。

# doctor は clone の形を見分け、導入したバージョンと配線を見る

- 症状（実測）: doctor は、写しの形の派生リポジトリ（hook の本体が .agents/hooks/ に、バージョンの記録が .agents/harness/HARNESS_VERSION に在る clone）を
  前提にした項目を持っていた。2026-09-27、package から入れた派生の形の clone（固定したバージョンを使い捨ての環境に入れ、空の git の clone で
  doctor を起動した）では、T08（hook の本体）が .agents/hooks/ を探して 0 件になり、実体を fail にしながら直し方を出さなかった。
  C05・C07・C11 も同じ前提で fail か unknown になった。T13（バージョンの遅れ）は、写しの形ではバージョンの記録とテンプレートの checkout を比べる項目で、
  package の形では比べる相手が変わる。
- 決定: doctor は clone の形を 3 つに見分ける。ハーネスのリポジトリ（配布名で見分ける）・package の形（バージョンの固定ファイルが在る）・写しの形（それ以外）。
  写しの形の判定は、この時点では変えずに残す。package の形では、hook の本体を固定したバージョンを入れた環境の中の package で見て、
  hook は配線と同じ入口の `hook <名前>` で起動し、バージョンは固定ファイルの commit と環境の commit の一致で見る。T13 は固定ファイルの commit と
  環境の commit を比べ、最新の tag とは比べない。C07 は、この時点では 3 つの欄とも unknown にし、確認しない理由を添える。
  guard の判定表は package に入らず派生リポジトリへ届かず、固有の判定表を回す口は別に決めるため。C11 は、判定表（届かない）を回さず、
  仮の汚れた clone で入口の `hook session-start` が汚れを知らせるかで見る。T08 は、hook の本体が 1 つも読めないとき、実体を fail・動作を
  unknown にして clone の形に合った直し方を出す（それまでは 0 件を見て動作を pass にし、直し方を出していなかった）。C09 と C10 の仮の
  リポジトリの hook は、package の形では固定したバージョンの環境を通して起動する。環境を起動できないときは、直し方を添えた unknown にする。
- 理由と却下した案: clone の形を 1 回見分けてから項目が分岐する形にした。写しの形の判定を同時に直すと移行の途中の clone の判定が動くので、
  写しの形の判定は変えず、直す前後の出力を項目・3 つの欄・直し方・evidence の全部で比べ、違いが 0 であることを 3 つの写しの形の clone で確認した。
  Issue に却下した案として書かれているのは、T13 を最新の tag と比べる形だけで、最新の tag との比べはネットワークが要るので既定では見ない
  （[docs/doctor.md / T グループ（ハーネス自身の整合）](../doctor.md#t-グループハーネス自身の整合)）。
- 出どころ: 2026-09-27。Worker が実装し、C09 と C10 を固定したバージョンの環境を通して起動する変更は Organizer が範囲に入れた。

# 判定表が届かない clone では判定表を回さず、検査器の結果と届けた一覧で決める

- 後の決定が変えた点: ハーネスのリポジトリの点検も判定表を起動しない形に変わった。（→ [ハーネスのリポジトリの点検は判定表を起動しない](#ハーネスのリポジトリの点検は判定表を起動しない)）
- 症状（実測）: 2026-09-27、固定したバージョンを入れた package の形の clone で、前項の対応の前の doctor を回すと fail が 15 項目あり、そのうち 7 項目
  （T02・T06・T07・C03・T10・C02・C32）が写しの形の前提で落ちていた。T02・T06・T07・C03 は tests/ の判定表を回して終了コード 2 で
  落ちる（派生の clone には、写しの形でも tests/ が無い）。T10 は写しの形の境界の一覧（manifest）を探す。C02 は .claude/hooks の symlink を
  求める（package の形では置かない）。C32 は linter を回す道具を src/ のパスで探す（package の形では環境の中の package に在る）。
- 決定: package の形の clone でだけ判定を変え、写しの形とハーネスのリポジトリの判定は変えない。T02・T06・T07・C03 は、判定表を回さず、clone に対して
  実際に回した検査器の結果だけで動作を決める。判定表を回さなかったことと理由は evidence に出す。判定表を回す箇所は 1 か所にまとめる。
  T10 は、バージョンの固定ファイルの「届けたファイル」の欄と、固定したバージョンの入口の `sync --check`（1 バイトも書かない）の結果で見る。固定したバージョンが
  sync を持たない古いバージョンのときは、動作を確認しない理由を添えた unknown にする。C02 は、見る symlink を届けるファイルの一覧から読み、
  .claude/hooks はハーネスのリポジトリと同じく置かないものとして見る。C32 は、linter を回す道具を固定したバージョンの環境の中の package で探す。
- 理由と却下した案: 動作を unknown にせず検査器の結果で決めたのは、前項の C11 と同じ扱いにするため。検査器は clone の文書に対して実際に回って
  おり、判定表が見るのは検査器自身の正しさで、その確認はハーネスのリポジトリの検査が回すので、合否は検査器の結果で決める。
  Issue に却下した案の記録は無い。判定表の部分を 1 か所にまとめる案は、前項を実装した Worker が出した。
- 出どころ: 2026-09-27。Worker が実装し、Organizer が検収した。

# seed が無い clone は fail にせず、理由つきの unknown にして直し方を出す

- 後の決定が変えた点: seed が無い clone の行き先は、unknown から `missing`（実装されていない。3 欄とも missing で、直し方を出す）に変わった。fail にしない決定は変わらない。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-09-27、init で作って commit した package の形の clone で doctor を起動すると、fail は T01（log/ と tmp/）・C01（AGENTS.md）・C24
  （tmp/ の ignore）の 3 項目だった。init が置く設定の雛形が無い clone（sync だけの clone）では T02 も fail だった。どれも seed（初回だけ写すもの。
  正本は agents-template）が無いことによる fail で、写しの形の派生リポジトリでは同じ状態を理由つきの unknown にしている。package の形の
  clone だけが fail になるのは、clone の形の見分けが seed の扱いを写しの形に揃えていなかったため。
- 決定: package の形の clone では、届けるファイルの一覧に無いものを、派生リポジトリの持ち物として扱う。無いことを fail にせず、写しの形の派生
  リポジトリと同じ理由つきの unknown にし、どの seed が無いかを evidence に出す。直し方には、agents-template から持ってくる旨を書く
  （ハーネスは seed を書かない）。設定の雛形だけは、入口の init が置く旨をコマンド付きで書く。届けるファイルの一覧に在るものが無いのは
  sync の問題なので、ここでは緩めない。ハーネスのリポジトリ（seed を持つ clone）の判定は変えない。T05 は、package の形では Node の道具の
  置き場を seed として数えない。置き場の一覧の多くが package の中のパスで、分岐をそのまま当てると全部が「無い seed」になり、T05 が n/a から
  fail に変わることが、直している途中の実測で分かったため。
- 理由と却下した案: [派生リポジトリが案内どおりに消した結果で検査が落ちるなら、落ちているのは検査のほう](../../src/agents_harness/docs/layout.md#削除したファイルを参照するチェック)
  という規則に合わせた。seed が在るときは pass になることを、手で seed を置いた clone で確認し、unknown が「無いから見ない」ではなく
  「無いことを知らせている」ことを示した。Issue に却下した案の記録は無い（それまでの fail のままにする形が、この規則に反していた）。
- 出どころ: 2026-09-27。前項の実装の Worker の指摘と Organizer の実測を元に、Organizer が割り当てた。

# 判定表が .py だけの clone は、判定表が無い clone と同じに扱う

- 症状（実測）: 2026-10-17。固有の guard の判定表が `.py` の形のファイルだけの clone を、C07 は設定の欄 fail の行
  （evidence の `pythonCases`・直し方の message）で、`guard-cases` は書き直しを促す 1 行を出して終了コード 1 で止めていた。この扱いは、`.py` の形を
  使っていた clone を `.toml` の形へ移すための分岐で、`.py` の形を使っている clone は無い（ユーザの判断）。
- 決定: `.py` は、どちらでも読まず見分けない。C07 は、`.toml` が無い clone を「seed が無いとして unknown」の 1 つの行にし、`guard-cases` は、`.toml` が無い clone を
  `.py` の有無に依らず終了コード 0 で通して「回していない」旨を 1 行出す。evidence の `pythonCases`・message 2 件（`doctor.c07.python_only` と
  `guard_cases.python_form`）・`--help` の説明を外す。判定表は、`.py` だけの clone が判定表の無い clone と同じになる例（落ちる例）と、`.toml` が在れば読む例（落ちない例）の
  対にする。
- 理由と却下した案: `.py` の形を使っている clone が無いので、見分ける分岐は当たらない。C07 と `guard-cases` は同じ状態を同じに扱う必要があり、片方だけ外すと、doctor は unknown で
  hook の側は 1 で止める、という不一致になる。却下した案: C07 だけ外して `guard-cases` を残す形（上の不一致が残る）。
- 出どころ: 2026-10-17。ユーザの判断（`.py` の形は誰も使っていないので、互換の分岐も外す）。Organizer が `guard-cases` も範囲に入れると決め、Worker が実装した。

# 固有の guard の判定表の点検は、固定したバージョンの guard-cases の終了コードと件数で決める

- 症状（実測）: 2026-09-27、C07（固有の guard の判定表）は、package の形の clone では「判定表を回す口ができるまで回らない」という理由つきの
  unknown を返していた。下位コマンド guard-cases ができた後も、その 1 行目（N config + M owner cases, K failures）が、C07 が読む正規
  表現（写しの形の判定表の 1 行目の形）に合わなかった。
- 決定: package の形の clone では、C07 が固定したバージョンの環境で入口の guard-cases を起動し、終了コードと 1 行目から判定を組む。判定表のファイル
  （派生リポジトリの .config/agent-harness-cases.py）が無い clone は、seed なので、無いことを名指した理由つきの unknown にし、直し方は agents-template
  から持ってくる。固定したバージョンの環境を起動できないときは、実体を fail にして導入の直し方を出す。固定したバージョンが guard-cases を持たない古いバージョンのときは、
  確認しない理由を添えた unknown にする。食い違う行が在る（終了コード 1）ときは、動作を fail にし、1 行目と食い違う行を直し方に出す。
  回した行が 0 件のとき（`[guard] name` が空で config の行を回さなかったなど）は、確認したことにせず unknown にし、書き方を出す。1 行目は
  guard-cases の出力に合わせた新しい正規表現で読み、写しの形とハーネスのリポジトリの C07 の読み方は変えない。
- 理由と却下した案: 回した行が 0 件のものを pass にすると、何も確認していないものを合格にすることになる。guard-cases の出力の形を C07 の古い
  正規表現に合わせて変える案は採らない。Issue の注意が、出力の形は変えない（変える必要が出たら Organizer へ送る）と定めていた。持ち主の行は、
  実際の clone でも判定表でも行を置いて確認しておらず、C07 が数える持ち主の件数が実際の行と合うことは未確認のまま残った。
- 出どころ: 2026-09-27。Worker が実装し、Organizer が検収した。

# doctor の判定表は package を入れて init した clone を基準に組み、写しの形の基準を持たない

- 症状（実測）: 2026-09-27、doctor の判定表（doctor-cases）は、写しの形の clone（テンプレートの checkout にこの clone のハーネスを取り込ませた clone）を基準に組む形のまま、
  ハーネスが package の形になってからは組めず、commit 前の検査と CI の対象から外れていた。その間、doctor に足した package の形のケース
  （この時点で 11 件）は、Worker が変更のたびに別に回して確認していて、commit 前の検査にも CI にも載っていなかった。
- 決定: 基準の clone を、package の形（空の clone に init して commit し、seed の役目を持つ最小の形のファイルを置いた clone）で作る。写しの形の基準
  （テンプレートの checkout を使う形）は持たない。基準の clone で回していた 89 件のうち 50 件と、入口の組 5 件は、写しの形の基準が無いと組めないので外した。
  判定表は commit 前の検査（check --harness）の doctor の工程（`rust-doctor`）で回す。
- 理由と却下した案: 変更のたびに別に回す運用は、回し忘れをマシンで止められないので、commit 前の検査に入れた。写しの形の基準は、写しの形の判定を残している間は
  ケースとして残すか、組めないことを理由に外すかを案として挙げ、Organizer が外すと判断した。判定表を cases の工程に入れる形は、全体の所要時間が長くなるので、
  doctor の工程に置いた。
- 出どころ: 2026-09-27。Worker が実装し、写しの形の基準を外す判断は Organizer。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - 変異を当てた clone で package を起動する方法 — doctor-cases は、基準の clone を置き場ごと写し、写した置き場の中の
    package を書き換える形にした（Organizer の判断、2026-09-27。その時点の実測で、58 件を 16 並列で 16〜17 秒。
    手元の 32 コアの 1 台）。check-derived は、写した package の置き場を `--package-dir` で渡す形にした。
  - 判定表とそれを回す下位コマンド — doctor-cases・check-derived・harness-only は開発用に移した
    （[docs/architecture.md / サブコマンドの規則](../architecture.md#サブコマンドの規則)）。判定表が仮リポジトリを組むときは、走らせている clone の
    ハーネスを写すのではなく、package を入れて init する（harness-only・doctor-cases・
    check-derived のどれもこの形にした）。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - テーブルテストを commit 前に入れず CI でだけ回していた時期の理由と実測 — doctor は自分のルートを自分のファイルの位置から解くので、数ファイルをコピーした
    仮リポジトリでは測れず、ケースごとに clone を丸ごとコピーして回すぶん他より 1 桁遅かった。2026-09-20 の実測（bun 1.4.2・
    `/usr/bin/python3` 3.12.3・node v24.16.0 の 1 台）で、`steps` に並べたもの全部を `run-checks.py all` で回して 7〜9 秒、テーブルテストは単体で
    163〜179 秒。commit のたびに 3 分待たせるほうが、doctor の判定の壊れを 1 回の push ぶん遅く見つけるより高くつくと判断した。
  - テーブルテストを組み直して commit 前の検査に入れた結果、`--harness` 全体は 38 秒から 43 秒に延びた（2026-09-27）。

# 明示の core.hooksPath が hook の無い置き場を指す clone は、steps の有無にかかわらず C12 を fail にする

- 後の決定が変えた点: 追跡する hook も無い clone の unknown は `missing` に変わった。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-09-27、C12（git の hook が commit 前の検査を回す形か）は、派生リポジトリかどうかを写しの形のバージョンの記録の有無だけで見ており、
  package の形の clone（バージョンの固定ファイルが在る）を派生として数えていなかった。また、届けた git の hook の本文（入口のパスを引用符で囲んだ形）に
  読み取りの正規表現が当たらなかった。package の形の clone で「届けた hook で steps が空 → unknown」になっていたのは、この当たらなさで別の分岐に
  入った結果で、意図した判定ではなかった。ハーネスのリポジトリ自身の hook も同じ形で、実際には自己検査が回っているのに unknown と読まれていた。
  steps が空の clone では、core.hooksPath が hook の無い置き場を指していても fail にしなかった。
- 決定: 派生リポジトリの見分けを、commit 前の検査の runner の hook モードと同じにする（写しの形のバージョンの記録か、package の形のバージョンの固定ファイルが在れば派生）。
  読み取りの正規表現は、引用符で囲んだ入口のパスにも当たるようにし、どのモードを起動すると読んだかを evidence に出す。package の形で steps が空のときの
  直し方は、届けた hook とこの clone の steps の書き方に合わせる。明示の core.hooksPath が hook の無い置き場を指す clone は、clone の形と steps の有無に
  関わらず fail にする（実体は fail、動作は unknown。直し方に値と向け方を出す）。core.hooksPath が未設定で hook が無い clone は、これまでどおり
  （steps が空なら unknown、在れば fail）。
- 理由と却下した案: 明示の core.hooksPath は誰かが意図して書いた設定で、その先に hook が無ければ commit 前の検査は確実に回らないので、steps の有無によらず
  fail にする（Organizer が案 A として判断した）。正規表現だけを直す案は採らない。何も回らない package の形の clone が pass に変わってしまい、派生の見分けを
  一緒に直す必要があった。
- 出どころ: 2026-09-27。実測は判定表を組み直した Worker の観察で、案 A は Organizer の判断。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - core.hooksPath が未設定で git が起動する pre-commit が無いが、追跡するディレクトリに hook がある clone を、`steps` が空でも落とす理由 — hook は
    ハーネスの自己検査か runner の固定のステップ（フックの設定の読み取りと鍵の形の確認）を回すので、`steps` が空でも回る検査がある。作った直後の clone は
    init・sync・`session-start-tools` が向けるので、この形にならない。

# 点検の evidence は導入した環境の中のパスを出す

- 症状（実測）: 2026-09-27、agents-template がハーネスをバージョンアップしたとき、agents-template の Organizer が、新しい clone の doctor --json の evidence に
  src/agents_harness/ のパスが 7 種類残っていると報告した（C30 の writer・C16〜C19 の検査器のパス・C21 の消された置き場など）。
  [配布する文書](../distribution.md#配布する文書)の決まりは、点検が出すコードの在り処は導入した環境の中のファイルのパスにする、である。
  導入方法（文書の節）は直されていたが、evidence の中のコードのパスは対象になっていなかった。
- 決定: package の形の clone では、package の中のファイルの在り処を、固定したバージョンを入れた環境の中のパスにして evidence に出す。ハーネスのリポジトリと
  写しの形の clone は、これまでどおり src/agents_harness/ を出す。引き方は、hook の本体や lint の runner と同じ環境の site から引く。C30 の writer と、
  C16〜C19 の検査器のパス・実在・直し方がこの在り処で出る。判定が変わるのは、package の形の clone で package.json を置き、Node の検査器を書いた場合の
  C16〜C19 の実体の欄で、clone の中の src/ を見て fail になっていた（検査器は環境の中に在るので誤った fail だった）のが pass になる。C21 の消された置き場は、
  コードの在り処ではなく、文書の検査が実在を要求しない参照の置き場なので、今のまま残す。実測では、直す前に 9 件だった src/agents_harness/ の出現が
  C21 の 4 件だけになった。
- 理由と却下した案: Issue の案は、走らせている package の module が自分のファイルの場所として返すパスから引く形だった。採らなかった。そのパスは走らせている package
  を指すので、doctor を別の checkout から起動すると clone の環境とは違う場所を指す。検査器の実在を見るなら、入口が起動する環境の中の package を見るのが合う。
  C21 の消された置き場も環境の中のパスにする案は、コードの在り処ではないので採らない（Organizer の判断）。
- 追補（文書の節）: 文書の節の在り処は、届けた文書のパスを、人向けの出力と `--json` の refs に出す。登録簿とコードの行は導入した環境の
  中のファイルのパスを出す。派生リポジトリの clone には登録簿もコードも無いが、環境の中には在るので、エージェントがそのまま開ける。
- 出どころ: 2026-09-27。agents-template の Organizer の報告を受けて起票した。判定が変わる条件は Organizer の判断。

# doctor の T14 は src/ と tests/ の shebang と index の実行権限の揃いを見る

- 症状（実測）: 2026-09-30、doctor の T14（実行権限の欠けなどを見る項目）は、写しの形のパスに絞る判定で実質何も見ておらず、古い形の移行と互換を消す変更で
  消えることになっていた。今の配置（src/ と tests/）に絞り直すと、2 つの判定表の起動ファイルに、shebang が在るのに実行権限が付いていない（100644）ものがあった。
- 決定: T14 を今の配置で作り直す。規則は、直接起動するファイルは shebang と実行権限の両方を持ち、import だけされる部品はどちらも持たない、である。
  ハーネスのリポジトリでは、追跡している src/agents_harness/ と tests/ の通常のファイルについて、実体として shebang（先頭 2 バイト）と git の index の mode が
  揃っているかを見る。作業ツリーの mode は見ない。設定としては、届けるファイルの一覧の executable の欄と、届けるファイルの実体の mode が合うかを見る。
  派生リポジトリでは n/a にする。届けたファイルの実行権限は、executable の欄と sync の `--check`（T10）が見るため。2 つの判定表の起動ファイルには実行権限を付けた。
- 理由と却下した案: Issue に却下した案の記録は無い。実質何も見ない項目を残さず、今の配置で作り直す。
- 出どころ: 2026-09-30 から 2026-10-01。Worker が実装し、案は Organizer が承認し検収した。

# doctor の項目の並びと行の形は判定表で固定する

- 症状（実測）: doctor の出力は、人向けの表（項目の並び・行の文面）と `--json`（項目の id・キーの並び・欄の値・状態）が、読む側（Organizer・CI・doctor の文書）の前提になる。
  `serde_json` の値はキーを並べ替えるので、そのままでは `--json` の行のキー（`id`・`configured`・`installed`・`invocation`・`evidence`・`remediation`・`refs`・`parent`・`severity`・`state`・`conditions`）の
  並びが保てない。
- 決定: 項目の並び（T が先の id 順）・項目の id（重複しない）・人向けの行の文面・`--json` の形（キーの並び・欄の値・状態）・終了コード（defect か partial の項目が在るときだけ 1）を、
  判定表（crates/agents-harness/tests/doctor.rs）が固定する。`--json` は入れた順を保つ専用の値で書き、その書き手は doctor だけが持つ。doctor の側に下位コマンドの 2 つ目の表は持たず、
  T05 は下位コマンドの表（bun の行の行き先）を読む。
- 理由と却下した案: 行の形を変えると、読む側が黙って壊れるので、変えるときは判定表の変更を伴わせる。`--json` の書き出しのために JSON の入れた順の保持を crate 全体で有効にする案は採らない。
  ほかの下位コマンドの JSON のキーの並びも変わるので、doctor の出力だけが入れた順を保つ専用の値を使う。依存を足さない判断も同時に承認された。
- 出どころ: 2026-10-01。Worker が案を出し、Organizer が承認した。

# doctor は 1 項目の例外で全体を止めず、項目ごとに理由つきの unknown にする

- 後の決定が変えた点: 例外で止めた行は、3 欄 unknown（終了コード 0）から 3 欄 fail の `defect`（終了コード 1）に変わった。理由は evidence の `crash` に出す。doctor の壊れを終了コード 0 に隠さないため。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-01、doctor は項目を並列に回すが、1 つの項目の関数が例外を投げると、エラーの出力を出して終了コード 1 で終わり、ほかの項目の行も要約も
  出なかった。UTF-8 でない名前のファイルを tests/ に追跡した clone で、T14 の名前の読み取りと文書の検査の目次の網羅が文字の復号の例外を投げ、doctor 全体が止まった
  （その 2 か所は個別に直した）。[doctor の点検を書く](../development.md#doctor-の点検を書く)は、点検が自分で壊れないことを求めている。
- 決定: 項目の関数ごとに例外を捕まえ、その関数が返しうる id ごとに 1 行を返す。3 つの欄は unknown、evidence の notCheckedHere は 3 つの欄とも同じ文面
  「検査が例外で止まった（<型>: <文面>）」、直し方は「doctor の不具合として報告する（検査が例外で止まった（<型>: <文面>））」。<型> は `panic`、<文面> は panic の
  文面で、改行は空白に置き換え 200 字で切り、文面が空なら <型> だけにする。ほかの項目の結果を見る
  T12 と T03 も同じ形で包む。終了コードの規則は変えない（例外だけなら unknown なので 0）。
- 理由と却下した案: 項目は評価が独立なので、1 項目の例外はその項目だけの結果にできる。直し方にも理由を入れたのは、人向けの出力が、直し方のある行では「次にすること」だけを
  出すため（変わるのは例外の行だけ）。理由の無い unknown を返す形は、T03 が落とす形なので当たらないようにした。Issue に却下した案の記録は無い。
- 出どころ: 2026-10-01。Worker の観察を元に、行の形の細部と直し方の文面は Organizer が承認した。

# T08 は同梱した hook の本体の文字列リテラルの表を読む

- 症状（実測）: 2026-10-01、T08（deny の文面に固有の値を書かない）は、hook の本体の文字列リテラルを読み、輸出元の ADR 番号が直接書かれていない
  かを見る項目だが、実行ファイルの中に読むソースが無く、理由つきの unknown になっていた。
- 決定: hook の本体（Rust のソース）を実行ファイルに同梱し、隠しの開発用の下位コマンドが、そこの文字列リテラルを `{file, line, text}` の JSON で出す。拾う形は
  通常の文字列・raw 文字列・バイト文字列・C 文字列で、注釈・文字のリテラル・lifetime は除き、エスケープは解かずに書いたままで返す。T08 は、ハーネスのリポジトリでは
  自分の表を読み、package の形の clone では置き場の実行ファイルの同じ下位コマンドを読む。読む対象が自分の表か置き場の
  実行ファイルかは evidence に出す。同梱で増える大きさは、release の実行ファイルで 138,064 バイト
  （約 2.6%）だった（2026-10-01 の実測）。
- 理由と却下した案: 手で持つ文面の表は、新しい文面が表から漏れると T08 が黙って通すので採らない（Organizer の判断）。実行ファイルの大きさが増える代わりに、読む対象が
  常に今のソースになる。このバージョンより前の置き場の実行ファイルは、この下位コマンドを知らず終了コード 2 を返すので、今は実体を fail にして入れ直しを案内する。
  本当の直し方はバージョンアップすることなので、理由つきの unknown にするかどうかは Worker が判断を求め、この Issue では決めずに別の残課題へ振り分けられた。
- 出どころ: 2026-10-01。Worker が案を出し、Organizer が承認した。
- 追記（2026-12-30。配布する文書の hooks.md から移した経緯）: 固有の値を文面から外すのは、別のリポジトリへ移すたびに検索して直す作業を無くす
  ためである。輸出元の ADR 番号が文面の接頭辞として残り、派生リポジトリではその番号が何も指さなかった実例がある。

# 派生の clone の確認は固定したバージョンの bootstrap を通して行う

- 症状（実測）: 2026-10-01、bootstrap を通さずに確認する部分を「届ける bootstrap の形が替わるまで」の制約として残していた。届けた bootstrap が
  今の形（conf.d の行から置き場を引いて実行ファイルを起動する形）になっておらず、組んだ派生の clone では bootstrap と pre-commit が動かなかった。そのため、doctor の派生の
  clone の C04・T10・C07 と、harness-only・check-derived・hook_wiring は、置き場の実行ファイルを直に起動していて、bootstrap 越しの起動は確認できていなかった。
- 決定: 届ける bootstrap が github の形（conf.d の行から `mise where` で置き場を引き、置き場の直下の実行ファイルを起動する）に替わるのに合わせて、制約を戻す。doctor の
  C04・C05・C06・C09〜C11・T10・C07 は、配線の command をそのまま、固定したバージョンの bootstrap 越しに起動する（bootstrap 越しかを示す evidence の印は出さない）。harness-only は
  bootstrap 越しの check hook と doctor と、止まるべき commit が止まる確認を戻し、check-derived は例の step の bootstrap をそのまま使い、hook_wiring は github の置き場で
  今の bootstrap を起動する。C07 は guard-cases の答えを映すだけで別に決めない。
- 理由と却下した案: 制約の理由（届けた bootstrap が今の形でないこと）が消えるので、本来の形（bootstrap を通して確認する）に戻す。Issue に却下した案の記録は無い。
  実測の記録には、訂正が付いている。commit 前の検査の check --harness は、lane ごとに最初に落ちた工程で止まるので、試走で落ちた工程以外は「通った」のではなく「回っていなかった」。
  落ちた工程だけでなく、止まった後ろの工程が回ったかを見る必要がある。
- 出どころ: 2026-10-01。Worker が案を出し、Organizer が承認した。
- 追補（今の形）: 固定したバージョンの置き場は、conf.d のバージョンと `mise where` の置き場の実行ファイルの実在で見る（判定は `harness_install()` の 1 か所）。置き場の実行ファイルに依る項目（T08・T10・C04〜C07・C09〜C11 など）はその置き場を見て、T13 の導入の欄も同じ置き場を見る。
  点検が起動する下位コマンドと hook は bootstrap を直接起動する。bootstrap は自分の clone の conf.d でバージョンを引くので、cwd が仮リポジトリでも固定したバージョンの harness が起動する。

# hook を git が起動しない clone は C12 を fail にする

- 症状（実測）: 2026-10-04、ハーネスのリポジトリ（または派生リポジトリ）の新しい clone で core.hooksPath が未設定のとき、C12（git の hook の配線）は、追跡する hook が在り、
  git が起動する pre-commit が無く、`[git.pre_commit] steps` が空の clone で、3 つの欄とも unknown（「steps が空」）で終わり、doctor 全体は fail 0 になった。commit 前の検査が
  回っていない状態を、止める値で名指さない。ハーネスのリポジトリは steps が空なのが普通（自己検査は check --harness が持つ）なので、新しい clone は必ずこの枝に入る。
  最初のセッションで hooksPath が付かない問題と組み合わさると、検査が回らないまま commit できる状態に気づけない。
- 決定: 追跡する hook（派生は .agents/harness/githooks/pre-commit、ハーネスのリポジトリは src/agents_harness/githooks/pre-commit）が在り、git が起動する pre-commit が無く、
  steps が空の clone を、configured が pass・installed が fail・invocation が unknown にする。案内は「commit 前の検査が回っていない（… が無い）」に、向け方
  （`harness git-hooks`、または向けない理由に応じた手順）を続ける。ほかの hook か provider のために向けない clone には、ほかの hook を残したまま回すなら、bootstrap の
  check hook を起動して連結する旨を添える。追跡する hook が無い clone は、これまでどおり unknown。steps が在る clone は以前から fail で、変えない。
- 理由と却下した案: [doctor の観点と項目の状態](../../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態)に照らす。unknown は確認していないものだが、この clone では doctor が git に hook のディレクトリを問い合わせて、
  hook が無いことを確認し、期待と違ったので fail が当たる。宣言（届けた hook と、既定で true の commit 前の検査の有効化）は在るので configured は pass、宣言が指す
  もの（git が実際に起動する hook）が無いので installed が fail、動かす対象が無いので invocation は確認せず unknown。「未設定を fail にする形は採らない」（テンプレートから
  作った直後は全部空が正常）には当たらない。init・sync・セッション開始の導入の hook が core.hooksPath を書くので、作った直後の clone は hooksPath が付いているため。
  steps が空でも hook には回す中身が在る（ハーネスのリポジトリでは自己検査、派生リポジトリでは runner の配線の読み取りの工程）ので、hook が起動されないと黙って回らない。
  却下した案は、unknown のままにする形。確認して期待と違ったものを unknown にすると、止める値で名指せないため採らない。向けない事情の clone（provider・ほかの hook）を unknown に分ける案は、Worker が
  判断を求め、同じ fail にして案内に理由を出す形に決まった。派生リポジトリの doctor の結果は unknown から fail に変わる。init した clone と CI は hook を直接書くので変わらない。
- 出どころ: 2026-10-04。Worker が案を出し、Organizer が判断・検収した。
- 追記（2026-12-29。docs/package.md から移した理由）:
  - 連結で起動するのは追跡する hook ではなく bootstrap にする。C12 は hook が検査を起動するかを bootstrap のパスで見る。

# hook が回る clone では steps が空でも C12 は何も回らないと案内しない

- 後の決定が変えた点: steps が空で hook が動く形の C12 は、動作の unknown から `implemented`（全欄 pass）に変わった。steps が空であることは C13 が `missing` として言う。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-04、派生リポジトリで、追跡する hook が在り、core.hooksPath がそれを向いていて、設定の steps が空のとき、C12 は 3 つの欄とも unknown になり、
  案内は「何も回らない」と出た。実際には pre-commit は check hook を起動し、steps が空でも runner の配線の読み取りの工程は回るので、案内が事実と合わなかった。
- 決定: 対象の clone（steps が空で、git が起動する pre-commit が在り、実行でき、bootstrap か provider を起動して、ハーネスの自己検査を起動しない）を、configured が pass・
  installed が pass・invocation が unknown にする。案内と evidence の注記から「何も回らない」を外し、steps が空でも配線の読み取りの工程は回ること、この clone 自身の検査は
  steps に書くと回ること（ハーネスの形の clone では、ハーネスの自己検査を起動しないことも）を書く。
- 理由と却下した案: invocation は動かして期待どおりかを見る欄なので、実際に回した結果を見ない限り unknown のまま。runner を直して invocation を pass にする案は採らない
  （理由はこの下の追記にある）。steps が空でも commit 前の検査の計画を JSON で返す形にする
  案は、要るなら別に起動する。
- 出どころ: 2026-10-04。前項の実装の Worker の指摘を元に、Organizer が割り当て、検収した。
- 追記（2026-12-29。docs/package.md から移した理由と却下した案）:
  - hook の在りかと実行権限と起動する先は doctor が確認しているので、configured と installed に unknown は当たらない。
    invocation は計画（`check pre-commit --plan --json`）を照合する欄で、`steps` が空のとき runner は JSON の計画を返さない
    ので確認できない。`steps` を埋めれば確認できるので、設定が空の側の unknown に当たる。
    `steps` が空でも計画を JSON で返す形に runner を直して invocation を pass にする案は、この時は採らなかった（要るなら別の Issue にする）。

# GH-token の項目で CI の MISE_GITHUB_TOKEN の渡し方を見る
- 後の決定が変えた点: job の token が渡る形は fail ではなく pass になった。token の無い GitHub の用意した runner は fail のままで、理由が匿名の上限に替わった。（→ [GH-token は job の token が渡る工程を pass にし、GitHub の用意した runner の token 無しは fail のままにする](#gh-token-は-job-の-token-が渡る工程を-pass-にしgithub-の用意した-runner-の-token-無しは-fail-のままにする)）
- 後の決定が変えた点: 「前の工程の jdx/mise-action が workflow 自身の token を後の工程へ書き出す」は、jdx/mise-action のバージョン（v5.1.0 まで）と `persist_github_token`（true）のときだけの前提になった。v5.1.1 以降の既定では書き出さないので、その形は別の判定と文面になる。入れる工程の env の `MISE_GITHUB_TOKEN` が pass の形は、どのバージョンでも変わらない。（→ [GH-token は jdx/mise-action のバージョンと persist_github_token で、前の工程が token を後の工程へ書き出すかを決める](#gh-token-は-jdxmise-action-のバージョンと-persist_github_token-で前の工程が-token-を後の工程へ書き出すかを決める)）

- 後の決定が変えた点: invocation（CI で通ったか）は、GitHub の最新の run を引けたときは pass か fail にする。installed（secret の在否）は確認しない欄のまま。直し方の `gh run list` の案内は無くなり、run が失敗したときの手がかりに変わった。（→ [GH と GH-token の動作の欄は GitHub の最新の run で決め、commit 前の検査は --local で引かない](#gh-と-gh-token-の動作の欄は-github-の最新の-run-で決めcommit-前の検査は---local-で引かない)）

- 後の決定が変えた点: 確認していない形の工程の unknown は、設定の欄に数えず注に出す形に変わった。読める形の工程が 1 つも無い行は `skipped`。実体と動作の unknown は確認しない欄に変わった。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-04、派生リポジトリの CI でハーネスを入れる工程（bootstrap・`mise install`・jdx/mise-action）は、private の Release の資産を取るので token が要り、
  mise-action の後は GITHUB_TOKEN では足りず、工程の env に、secret を指す MISE_GITHUB_TOKEN を置く形が要る。派生リポジトリの 1 つの CI の workflow がこれを見落として
  失敗していた。mise-action の cache（既定で有効）が前の run の置き場を戻すと、token が無くても緑のまま通り、cache が外れた run で初めて落ちるので、CI の結果からは
  見つけにくい。doctor にはこれを見る項目が無かった。
- 決定: doctor の GH の群に、既存の GH とは別の行として GH-token を足す。見るのは .github/workflows/ の全 workflow で、job ごとに上から見て最初にハーネスを入れうる工程を 1 つ決める。
  入れうる工程は 3 つだけ（bootstrap か前の名前の入口を起動する run・引数の無い、またはハーネスを名指す `mise install`・install が無効でない jdx/mise-action）。YAML は依存を足さず
  字下げで読み、読めない形は unknown にする。configured は、入れる工程の env に secret を指す MISE_GITHUB_TOKEN が在れば pass、確認した失敗の形だけ fail（前の工程に mise-action が
  在って入れる工程の env に token が無い・値が workflow 自身の token・mise-action も token も無く GitHub の用意した runner）、それ以外は unknown。installed と invocation は常に
  unknown（secret の在否は手元から見えない・CI で通ったかは Actions の run にしか出ない）。evidence と直し方には secret の名前だけを出し、値は出さない。n/a になるのは、ハーネスの
  リポジトリ・GitHub の workflow を見ない設定・workflow が無い・入れる工程が無い、のとき。mise-action が自分で入れる形で、token が与えられているか分からない場合は、実測が無いので
  fail にせず unknown にする。実装で足した 3 つの unknown（run の中で token を扱う形・字下げに tab が在る workflow・`sh -c` の中）は、確認していない失敗を fail にしないため。
  install の引数がほかの道具だけを名指す mise-action は、ハーネスを入れない工程として扱う（確かな形だけを拾う方針、Organizer が採用）。
- 理由と却下した案: 既存の GH の行は広げない。監査の workflow と dependabot の設定が無いと n/a になり、直し方も違うため。C の群ではなく GH の群に置くのは、見る対象が workflow だから。
  `gh secret list` で secret の在否を見る案は採らない。mise-action の工程の env に置いた token を pass とする根拠は、mise-action の実装が、process の環境に既に在る変数を書き出さないこと
  （2026-10-04 に読んだ実装による。実測ではない）。job と workflow の env の形を確認する測定は別件で、確認するまで unknown。
- 出どころ: 2026-10-04。Worker の設計案に、Organizer が判断を加えた。

# GH-token は job の token が渡る工程を pass にし、GitHub の用意した runner の token 無しは fail のままにする

- 症状（実測）: ハーネスのリポジトリを公開すると、job の token で Release を取れるので、job の token を渡す工程を fail にする判定は誤りに
  なる。token の無い工程は、公開のリポジトリでも匿名の上限で失敗することがある（→ [sync.md / CI でハーネスを入れる工程は job の token を渡し、secret を使わない](sync.md#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)）。
- 決定: job の token が渡る形（env に書く形と、前の工程の jdx/mise-action が書き出す形）は pass にする。jdx/mise-action も token の変数も無く
  GitHub の用意した runner を使う形は fail のままにし、直し方は `MISE_GITHUB_TOKEN: ${{ github.token }}` にする。secret を渡す形は pass のまま。
  secret の在否の条件は、secret を渡す工程が在る clone にだけ出す。確認していない形は、数えないままにする。
- 理由と却下した案: token の無い工程は、上限が残っている間は通るので、失敗が断続的で原因を追いにくい。却下した案: token 無しを fail にせず
  注にする（匿名の上限で落ちる実例があるので、直すべき形として数える）。
- 出どころ: 2026-12-26。Organizer の判断。Worker の案（token 無しは注にする）を、過去の CI のログの実測で替えた。

# 動作の欄は手元で動かしていないものを pass にしない
- 後の決定が変えた点: GH の invocation は、GitHub の最新の run を `gh` で引けたときは pass か fail にし、引けないときだけ確認しない欄にする。動かしていないものを pass にしない決定は変わらない（pass にするのは、実際の run の結果が成功のとき）。（→ [GH と GH-token の動作の欄は GitHub の最新の run で決め、commit 前の検査は --local で引かない](#gh-と-gh-token-の動作の欄は-github-の最新の-run-で決めcommit-前の検査は---local-で引かない)）

- 後の決定が変えた点: 動作の欄の構造上の unknown は、確認しない欄（`--json` で `null`、理由は `notCheckedHere`）に変わった。動かしていないものを pass にしない決定は変わらない。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-04、GH の項目（監査の workflow と dependabot の設定の runner の食い違い）は、設定に audit_runner を書いた clone では、invocation の欄が、CI を回さずに
  「食い違いが無い」ことで pass になっていた。この値は installed の照合結果と同じ problems のコピーで、何も動かしていない。[doctor の観点と項目の状態](../../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態)は
  「未実行のものを合格にしない」と書いている。履歴を見ても、照合で動作の欄を代えてよい理由は書かれていなかった。dependency-audit の workflow が無く dependabot の設定だけの clone でも、
  audit_runner を埋めると、監査の workflow を見ていないのに invocation が pass になる例があった。
- 決定: GH の invocation を、n/a の場合を除いて常に unknown にする。evidence の notCheckedHere に「workflow と dependabot は GitHub の Actions で動き、結果は Actions の run にしか出ない
  （doctor は手元で回さない）」を出し、workflow を見た clone では直し方に `gh run list --workflow dependency-audit.yml` を出す。照合の結果は installed に残し、configured は変えない。
  problems が在るときの fail は installed に残るので終了コードは変わらない。audit_runner が空のときの案内は、「決めると、workflow の runner との照合が動く」に直し、workflow を
  見たときだけ出す（前は「決めると監査が動く」で、workflow の無い clone にも出ていた）。同じ群の GH-token と欄の読み方をそろえる。
- 理由と却下した案: invocation は「動かして期待どおり」の欄で、workflow と dependabot は GitHub の Actions で動くので、手元の doctor の確認は構造上できないものに当たる。
  照合の結果を configured か installed に移す案は、結果がすでに installed に在るので移すものが無く採らない。audit_runner が空のとき、installed を全体として unknown にする案は
  採らない。確認した部分（detect job・level・dependabot）が値から見えなくなるため。派生リポジトリでは、audit_runner を埋めて照合が通る clone の GH が pass から unknown に変わる
  （fail の件数と終了コードは変わらない）。
- 出どころ: 2026-10-04。GH-token の設計案の末尾の観察を元に、Worker が整理し、Organizer が検収した。
- 追記（2026-12-29。docs/package.md から移した理由と事実）:
  - GH の invocation は回す必要のある検査なので n/a にはしない。機能の登録簿の feature "github" も、動作の確認を手作業
    （`gh run list`）としている。
  - 配る設定の雛形・このリポジトリの設定の全行コメント・crates/agents-harness/src/config/defaults.rs の注釈にあった
    「空なら監査の workflow を置かない」も、`audit_runner` は doctor の照合にだけ使うという意味に直した。

# bootstrap が無い clone では hook を起動せず T10 の 1 件に数える

- 後の決定が変えた点: hook を起動できない欄の unknown は `missing` の欄（直し方は sync）に変わった。T10 の fail の数え方は変わらない。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-04、固定したバージョン（1.0.2）より新しい実行ファイル（1.2.0 を名乗る）を、前の名前の bootstrap（.agents/harness/bin/harness）しか持たない派生リポジトリの 1 つの clone に、
  読むだけで当てると、doctor は fail が 9 項目（T10・C04・C05・C06・C07・C09・C10・C11）になった。原因は bootstrap の欠けの 1 つで、C05 は probe が全部 127、C06 は配線の command が 127、
  C07 は 127 で終わり、案内は「guard の汎用規則が期待どおりに判定していない」のように規則の不具合の形になった。T10 は同じ欠けを「bootstrap が無いので起動しない」として
  扱っており、そろっていなかった。template のバージョンの照合（`template apply --check`）は終了コード 2 になり、案内は bin/bootstrap を使う道を勧めたが、そのバージョンの clone には bin/bootstrap が無く、
  template も apply を持たないので、使える道は `sync --to` だけだった。通常は doctor が固定したバージョンで bootstrap 越しに起きるので、この形は、固定より新しい実行ファイルを直に起動したとき
  （開発中の確認・グローバルの harness を派生の clone で打ったとき）に出る。
- 決定: 派生の clone で bootstrap（.agents/harness/bin/bootstrap）が無いとき、hook を起動しない。C05・C06・C07・C09・C10・C11 は動作の欄を unknown にし、T10 と同じ理由を notCheckedHere に
  出す（C09 と C10 は 3 つの欄とも unknown）。欠けの fail は T10 の 1 行だけで数える。直し方は、固定したバージョンが bootstrap の名前の変更（v1.1.0）より前で、前の名前の bootstrap が在る clone では、
  その bootstrap から doctor を打つか `harness sync --to` でバージョンを合わせる。ほかの clone は sync で届ける。C04 は、固定したバージョンが v1.1.0 より前の clone に限って、前の名前を呼ぶ配線を、そのバージョンの
  bootstrap の呼び出しとして読み、起動して確認する。template のバージョンの照合は、固定したバージョンが apply を持たないバージョン（v1.2.0 より前）の clone と、固定したバージョンが無い clone で、案内を `sync --to` だけにする。
  `--check` でもバージョンの照合で止める形は変えず、その理由を [docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない) に 1 行添える。実測（2026-10-04）は、fail が 9 から 1（T10 だけ）に減った。
- 理由と却下した案: 1 つの原因で fail を増やさないため、欠けの fail は T10 の 1 件に数えた。別案の、環境の問題と同じく installed を fail にする形は、1 つの原因で fail が 6 行増えるので
  採らない。C04 を無条件に前の名前で読む案は採らない。今のバージョンの clone では、前の名前の配線は sync が置き換える古い配線で、fail にすると決めた判定表が在るため。固定より新しい実行
  ファイルで素の sync を打つとバージョンを照合せず届けるファイルを書く問題は、今回は案内で避けただけで、sync には足していない（別の決定に残った）。
- 出どころ: 2026-10-04。Worker の確認と案を元に、Organizer が承認した。

# T13 は minimum_release_age で隠れたバージョンを別に問い合わせる

- 症状（実測）: 2026-10-04、固定 1.0.2 の派生リポジトリで doctor を回すと、T13 は pass で、evidence は固定 1.0.2・最新 v1.0.2 だった。実際の最新は v1.2.0 で、新しい 3 つの
  Release（1.0.3・1.1.0・1.2.0）はどれも公開から 24 時間以内で、mise の minimum_release_age（既定 24 時間）で隠れていた。mise 2026.8.10 で、`mise ls-remote` は
  「3 newer … releases hidden by minimum_release_age」と出し、`mise latest` は警告なしで 1.0.2 を返した。自動のバージョンアップの最新のバージョンを引く関数は、全部が隠れている場合しか見分けないので、
  隠れたバージョンがあることを T13 は知らず、時間が経てば直るまでの間、事実と違う pass を出していた。
- 決定: T13 の設定の欄だけを直す。見えている最新が固定より新しくなければ、環境変数 MISE_MINIMUM_RELEASE_AGE=0 を付けて `mise latest` をもう 1 回起動し、答えが固定より新しければ、
  設定の欄を unknown にする。evidence に、絞り込みを外した最新のバージョン（latestIncludingHidden）と、隠れている理由を出し、直し方は「時間が経てば自動でバージョンアップされる。すぐバージョンアップするなら
  `harness sync --to <バージョン>`」。2 回目の答えが分からなければ、前と同じく pass にする。見えている新しいバージョンが在れば、2 回目は起動せず fail。自動のバージョンアップの最新のバージョンを引く関数は変えない
  （隠れている間はバージョンアップしないのが設計）。mise を 2 回起動するので、この項目の所要時間には、最大で時間切れの秒数の 2 倍が入る。実測（2026-10-04、mise 2026.8.10）では、
  `mise latest` は 1.0.2、この変数を付けると 1.2.0 を答えた。
- 理由と却下した案: 警告の文面（「N newer … releases hidden by minimum_release_age」の行）を読む形は、mise のバージョンで文面が変わると行が見つからず pass に戻るので採らない。変数を付けた
  問い合わせなら、文面を読まないので、警告の文面が変わっても黙って pass に戻らない。この変数が隠れたバージョンも答えることは、上の 2026-10-04 の実測で確認した。
- 出どころ: 2026-10-04。Worker の案を、Organizer が採った。
- 追補: 上の 2026-10-04 の実測は、mise の置き場を作業ディレクトリに閉じ、資格情報だけユーザの HOME から読んだ。公開から 24 時間以内の Release が 3 つ在る時刻のもので、`mise ls-remote` の「3 newer … releases hidden by minimum_release_age」は `mise WARN` の行だった。点検の名前は「ハーネスのバージョンの遅れ（最新の Release との差）」。

# doctor の共有の小道具は common/ に置き C 群・T 群・GH 群は互いを読まない

- 症状（実測）: 2026-10-06（doctor の C 群のファイルは 4,561 行、T 群のファイルは 2,671 行）、C 群のファイルが T 群のファイルの共有の小道具 16 個
  （root・run・run_with・tracked・setting・verdict・is_harness・harness_install・own_command など）を読み、共通の小道具が T 群のファイルの中に在って、C 群が T 群に依存していた。
  C 群のファイルには、C 群の約 20 項目と、GH 群（workflow を字下げで読む部分を含む約 1,300 行）が同居していた。
- 決定: 共有の小道具を doctor の common/ に出し、GH 群（GH・GH-token・字下げで読む workflow の群と単体テスト）を doctor/gh/ の下に置く。C 群・T 群・GH 群のファイルは互いを読まず、
  common は 3 つを読まない。doctor --json の項目の id・順・evidence のキーは変えない。移した後の規模は、C 群 3,095 行・T 群 2,231 行・GH 群 1,517 行（そのときは 1 ファイル）・共有の小道具 473 行（そのときは 1 ファイル）。
  子プロセスの runner のうち、終了コード 0 だけを見る `tracked` は process の `ls_files` に寄せた。T14 と T06 の ls-files と、doctor 独自の runner は寄せずに残した。
- 理由と却下した案: 寄せなかった理由は、ふるまいが変わるため。T14 は失敗時の標準エラー出力の先頭 200 字を evidence に出すが、`ls_files` は失敗を値なしに潰して返さない。T06 は、
  `ls_files` が `core.quotePath=false` を付けるので、非 ASCII の名前の出力が変わる（今の clone に非 ASCII の追跡ファイルは無く、結果は変わらない）。独自の runner は、標準入力を一時
  ファイルで渡す・`GIT_*` の環境変数を外す・起動できないか時間切れなら 127 と理由の文字列で返す・シグナルで終わった子を負数で返す、の 4 つの規約を持ち、これらは evidence に出る値なので、
  寄せると evidence が変わる。寄せるには process 側に標準入力・環境変数の除去・シグナルの値を足す変更が先で、別に起動する規模。項目ごとのファイルに分ける案は、この変更では
  実装せず別に起動した。
- 後の決定が変えた点: 時間切れは 127 と理由の文字列に丸めず、`timed_out` で別に返す形になった（→ [doctor の外のプロセスの時間切れは起動の失敗と分け確認しない欄にする](#doctor-の外のプロセスの時間切れは起動の失敗と分け確認しない欄にする)）。
- 後の決定が変えた点: GH 群は 1 ファイルのまま 2,948 行（2026-10-25）まで増え、GH の入口の関数が別の項目の id（C21）を名乗っていた。GH 群を、項目ごと・役割ごとのファイルに分けた。
  audit.rs が GH（入口は `check_gh`）、token.rs が GH-token（入口は `check_gh_token`）、job.rs が job ごとの入れる工程と token の判定、why.rs が判定の理由、shell.rs が `run:` の shell の読み、
  workflow.rs が workflow を字下げで読む部分。GH 群のファイルは今も c/・t/ を読まず、項目の id・順・欄の値・evidence のキー・条件の id・字下げで読むふるまいは変えていない。
- 後の決定が変えた点: 共有の小道具の 1 ファイルは 1,023 行（空白とコメントを除くと 578 行）まで増え、外のプロセスの起動・欄の値と確認しない形・seed・固定したバージョンの置き場・設定の値・判定表・GitHub の workflow の最新の run の
  7 つの意味空間が同居していた（2026-10-25）。そのファイルを `common/` に分けた。spawn.rs が外のプロセスの起動と読み方、cell.rs が欄の値と確認しない形、seed.rs が届けるものと seed、install.rs が固定したバージョンの置き場と起動できない理由、
  settings.rs が設定の値、cases.rs が項目の判定表。親の common/mod.rs は説明と、2 つ以上の子が読む `root` と `is_harness` だけを持ち、呼ぶ側は子を直接名指す。
  GitHub の workflow の最新の run は、読むのが GH 群（gh/audit.rs・gh/token.rs）と doctor の run.rs の `set_local_only` だけで、群が共有する小道具ではないので、gh/latest_run.rs に移した。
  共有の小道具は共有の置き場に出し、C 群・T 群・GH 群は互いを読まず、共有の置き場は 3 つを読まない、という決定の中身は変えていない。この節の題と決定の本文は、分けた後の common/ の名前に直した（本文の規模の数は、分ける前の 1 ファイルのときのもの）。
- 出どころ: 2026-10-06。Worker が実装し、子プロセスの runner を寄せられるか確認することは Organizer が求め、検収した。

# T15 は claude と codex のバージョンの遅れを、fail にせず注つきの pass で出す

- 後の決定が変えた点: 文中の release.yml の smoke は外した。Release の資産を展開した `harness doctor` を回す確認は、ハーネスのリポジトリでない作業ディレクトリで、終了コード 0 か 1 を許す形に変わった（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 後の決定が変えた点: PATH に無い CLI の unknown は、その CLI を対象から外して注に出す形に、最新の Release が引けない unknown は確認しない欄に、`[watch] tools = false` の n/a は `disabled` に変わった。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-16、harness の doctor には、ハーネス自身のバージョンの遅れを見る T13 は在ったが、このマシンの claude と codex が最新の Release からどれだけ遅れているかを見る項目が
  無かった。`harness watch --once --json` の versions（claude 2.1.300・codex 0.162.1）が導入済みのバージョンと最新のバージョンを返すようになった後も、doctor からは見えなかった。
- 決定: 項目 T15 を T 群に足す（置き場は crates/agents-harness/src/agents/doctor/t/t15.rs）。読み手は `harness watch` と同じ（`[watch] tools`・`tool_repos`・`github_api` の設定と、
  core の `standing`、io の `ToolVersions`）で、同じ答えになる。1 項目 1 行で、CLI ごとのバージョン・最新の Release・standing は evidence の tools に CLI の名前で持つ。
  - `[watch] tools = false` は 3 欄とも n/a（理由つき）。
  - 設定の欄（遅れ）: 導入済みのバージョンと最新の Release が読めて、current か ahead なら pass。behind も pass で、`.remediation` に注を付ける
    （`<名前> <導入済み> → <最新> が出ている。<command> update で入る`）。注は人向けの出力の行に出る。ahead の注は「上流より新しい」。比べられない組（unrankable）と、
    最新の Release に届かない・GitHub が 403 か 429 を返したとき（unknown のバージョン）は unknown で、理由を notCheckedHere に、直し方を remediation に出す。
  - 実体の欄: 見張る CLI が全部 PATH に在れば pass。無いものが在れば、理由つきの unknown（fail にしない）。PATH に無い CLI は起動せず、GitHub にも尋ねないので、CLI の無いマシンは要求を
    1 つも出さない。
  - 動作の欄: PATH に在る CLI の `--version` がバージョンを出せば pass。止まる・バージョンが出ないものは fail（直し方つき）。
  - 読むだけで、`<command> update` は起動しない。
- 理由と却下した案: この項目の期待は「導入済みのバージョンと最新のバージョンが読めて、比べられること」で、遅れはマシンへの助言であって clone の欠陥ではない。
  - fail（T13 と同じ割り当て）は採らない。doctor が fail を 1 件でも返すと、`check --harness` の doctor の工程（commit 前の検査）と、.github/workflows/release.yml の smoke
    （展開した実行ファイルの `harness doctor` が 0 で終わらないと Release を作らない。runner には claude も codex も入っていない）が止まる。T13 はハーネスの clone で n/a なので、この問題が無かった。
    Release が出るたびに止まり、更新するまで直らない。
  - unknown（遅れを unknown にする）は採らない。checks.md の「unknown は確認していない」から意味がずれる（遅れは確認して分かっている）。
  - evidence だけに出す（pass の行に注を付けない）は採らない。人向けの出力に standing が出ず、遅れが見えない。pass でも remediation のある行は、人向けの出力が次にすることを出す。
  - CLI が無いことを fail にするのは採らない。CI の runner や、片方しか使わないマシンが赤くなる。
  - T13 の minimum_release_age で隠れたバージョンは、T15 には当たらない。releases/latest に公開からの猶予が無く、claude と codex は mise 経由で入れるものでもない（このマシンでは ~/.local/bin の
    実行ファイルを `--version` で読む）ので、公開されたばかりの Release もすぐ最新に数える。prerelease は releases/latest に入らないので、prerelease を入れた CLI は ahead になる。
  - 項目 id は 1 つ（T15）にして、CLI ごとに分けない。`[watch] tool_repos` で見張る CLI を変えられるので、id を CLI の名前に固定できない。
- 出どころ: 2026-10-16。Worker の案（fail・unknown・pass の 3 案と、CLI が無いマシンが止まる問題）を、Organizer が「behind は注つきの pass」に決めた。

# GitHub の releases/latest の答えと待ちはプロセスをまたいで cache に残し、token が在れば送る

- 症状（実測）: 2026-10-16、T15 は doctor を回すたびに claude と codex の最新の Release を GitHub の API に 2 回尋ねた。`harness watch` の tools の読み手も同じ API を使い、
  10 分の cache と 403・429 の back-off をプロセスのメモリに持っていたが、doctor は毎回新しいプロセスなので、その cache は効かなかった。未認証の API は 1 時間に 60 回で、
  `check --harness` の doctor の工程は commit ごとに回る。Worker 4 本と Organizer が並行して commit すると 1 時間で上限を使い切り、Organizer の clone の doctor でも
  claude・codex とも HTTP 403 で configured が unknown になった（fail にはならず、止まりはしなかった）。`gh` は認証済みだったが、読み手は token を使っていなかった。
- 決定: 読み手（`ToolVersions`、置き場は crates/agents-harness/src/watch/io/tool_versions.rs）に、プロセスを超えて残る層を 2 つ足す。バージョンの読み（`<command> --version` と releases/latest）と、
  T15 の判定（standing と、上の T15 の決定の割り当て）は変えない。
  - 答えと待ちの期限を、temp の `agents-harness-<uid>/releases` の下の、github-releases.json という名前の JSON のファイルに置く。ユーザごとに 1 つで、リポジトリ（clone）には依らない（置き場は crates/agents-harness/src/watch/io/releases_cache.rs。このディレクトリを使う条件は [docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う)）。
    答えの出どころの API・リポジトリごとの最新のバージョンと取った時刻・また尋ねてよい時刻（403 と 429 で立つ。API が 1 つなので値は 1 つ）・最後に要求を出した時刻を持つ。書き方は quota のファイルと同じ
    （別の名前で全部書いて rename）。T15 と watch の読み手が同じファイルを読む。
  - 鮮度は watch の 10 分と同じ。取った時刻から 10 分以内の答えがあるリポジトリは尋ねず、待ちの期限の間は、どのプロセスが見た待ちでも何も尋ねない。10 分以内の答えを 3 回の doctor が
    読めば、GitHub への要求は 1 回になる。
  - 要求が失敗したか、待ちで見合わせたときは、ファイルに残っているバージョンを持ち越して行に載せる（プロセスの中の「前の値を残す」を、プロセスをまたいで同じにしたもの）。このとき行は
    latest と latest_error の両方を持つので、T15 は unknown でなく、持ち越したバージョンとの比べで behind か current になる。持ち越したバージョンを書き戻すことはしない（取った時刻は古いまま）。
  - token は環境変数 `GITHUB_TOKEN`、次に `gh auth token`（gh が在って成功したとき）の順に探す。探すのは要求が実際に出るとき（新しい答えが無く、待ちでないとき）だけで、header の
    `Authorization` に載せるだけにする。読み手の構造体・cache のファイル・ログ・イベント・エラーの文面には残さない（quota の token と同じ約束）。
  - token を送るのは GitHub 自身の API（`https://api.github.com`）と、このマシンの address（127.0.0.1 と ::1 の http）だけにする。それ以外の `[watch] github_api` には、送らず、gh も起動しない。
  - 残っている待ちの期限は、最後の要求から 1 日を超えては信じない。
- 理由と却下した案:
  - cache はマシンに 1 つにする（Organizer の決定）。最新の Release はマシンにもリポジトリ（clone）にも依らない値で、clone ごとに分けると Organizer と Worker 4 本で要求が 5 倍になる。最初は
    quota の cache と同じ temp の `<appName>-cache`（package.json の name かルートのディレクトリ名で決まる）に置いたが、clone ごとに分かれるので、固定の名前に改めた。quota の
    `<appName>-cache` とは別にしたので、そのファイルの名前（ほかのプログラムとの取り決め）には触れない。
  - ファイルは出どころの API を持ち、別の API を尋ねる読み手（自分の `[watch] github_api` を書いたリポジトリ）はそれを空と見て置き換える。マシンで共有する cache に、偽の API の答えが
    GitHub の答えとして混ざらないため。同じマシンで異なる API を使うリポジトリが混ざると、cache は入れ替わるだけで、答えは混ざらない。
  - test が実物の cache を汚さないよう、test が回す子には専用の temp ディレクトリを渡す。PATH に本物の mise の置き場（開発機では claude や codex も在る）を置くと、test の clone で回した
    doctor が本物の claude と codex を見つけ、本物の GitHub に尋ねて実物の cache に書いてしまうので、mise へのリンクだけを置いた置き場を PATH に使う。
  - token を `[watch] github_api` に任せて送るのは採らない。`github_api` はリポジトリ自身の設定で、派生リポジトリが自分のサーバをそこに書けば、doctor を回した人の token を受け取れてしまう。
    送り先を GitHub 自身と手元の address（test が立てる偽のサーバ）に限り、GitHub Enterprise のように別の host を指す設定では token を送らない（その host には github.com の token も通らない）。
  - 古い答えを、期限が切れた後も使い続けることは採らない。尋ねて取れた答えだけが取った時刻を更新し、失敗や待ちで持ち越したバージョンの取った時刻は古いままにするので、鮮度の判定は変わらない。
  - 失敗した要求の結果（HTTP 500 など）をファイルに残すことは採らない。残すのは待ち（403 と 429）の期限と、最後に要求を出した時刻だけで、次のプロセスは普通に尋ね直す。
  - 同じ瞬間に 2 つのプロセスが書くと、片方の変更を失いうる。失うのは要求が 1 回増えることだけなので、ロックは採らない。
- 出どころ: 2026-10-16。Organizer の実測（Worker 5 の初回の後に 403 になり、Organizer の clone の doctor でも unknown になった）と、T15 の完了報告の残課題。

# doctor の出力は依存関係の木にし、同じ深さは重要度の順に並べる

- 後の決定が変えた点: 「判定と終了コードは変えない」は、終了コードが defect か partial で 1 になる形に変わった（木と重要度は変わらない）。親を出さない子は親の位置に立つ。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-18、このリポジトリ（v2.8.0 の実行ファイル）の `harness doctor` は 41 項目を id の順（T が先、ほかの項目の結果を見る T03 と T12 は最後）に 1 行ずつ並べた
  平らな一覧で、92 行になった。guard の配線（C04）の上に guard のふるまい（C05・C06・C07）が載る、共通指示の入口（C01）の上に hook と skill の実体共有（C02）が載る、
  commit 前の検査の runner（C12）の上に検査計画の中身（C13）が載る、といった依存関係は出力に出ず、どれを先に直すべきかを出力から判断できなかった。`--json` の欄は 7 つで、重要度の欄は無かった。
- 決定: 項目ごとに親（その項目が結果の上に載っている項目）と重要度（1〜4 の整数）を、項目の表 `ITEMS` の隣の `TREE`（crates/agents-harness/src/agents/doctor/tree.rs）に持つ。
  文書には写さない。人向けの出力は、親の下に子を字下げして並べ、同じ深さの中は重要度の高い順（同じ重要度なら今までの並び＝T が先の id 順）に並べる。
  - 重要度は 4 段階。1 は、失うと事故を止められないか、ほかの項目の前提になるもの。2 は検査と整形。3 は文書と環境。4 は、直さなくても作業は止まらないもの。各段階の意味は `TREE` の説明が正本。
  - 親は 1 つだけ。C04 は C04-claude と C04-codex に分かれており、guard のふるまいの項目（C05・C06・C07・T08）は C04-claude の下に置き、C04-codex は C04-claude の兄弟（根）にする。
  - 人向けの 1 項目 1 行の形（判定・id・説明・`pass` でない欄）は変えず、深さの分だけ行の前に空白を入れる。この決定のときは重要度を人向けの行に出さなかった。
    判定の示し方は、後の決定（doctor の人向けの行は判定を印で示し、id の左に置いて id と一緒に字下げする）が変えた。
    重要度の出し方は、その後の決定（doctor の人向けの行は重要度を印の右に必須・高・中・低の語で出す）が変えた。
  - `--json` は、既存の 7 つの欄（id・configured・installed・invocation・evidence・remediation・refs）の並びと意味を変えず、後ろに `parent`（親の id。根は null）と `severity`（整数）を足す。
    項目の並びは今までの id 順のまま。
  - 判定と終了コードは変えない。`TREE` に無い id（単体テストの仮の項目など）は、親も重要度も無い根として、並びの最後に出す。
  - T03 と T12 は、ほかの項目の結果を見る特別扱い（末尾に出す）をやめ、重要度 3 の根として、ほかの項目と同じ規則で並べる。行は並びの確定した順に 1 行ずつ出すので、T03 と T12 より後ろの行は、
    それらが終わる（ほかの全項目が終わる）まで出ない。
  - 親子の確認。実装の前に、各項目のコードと evidence を読んで親子を確認した。
    - C02・C03 を C01 の下: 共通指示の入口が無ければ hook と skill の実体共有も skill の置き場も確認する前提が無い（登録簿の 1 つの機能 entry が C01・C02 を挙げ、C03 は skills の機能）。
    - C08・C10 を C09 の下: 整形も終了時の検査も、PostToolUse が記録する編集台帳を土台にする（登録簿の post-format が C08 と C09 を挙げ、C10 は台帳を読む Stop hook）。
    - C32 を C31 の下: linter の道具は mise が解決する（C31 は mise が宣言ファイルを読んでいるかを見る）。
    - C16〜C19 と T04 を T05 の下: T05 は同じ検査器の表（`NODE_CHECKS`）の 4 本について、検査器の実在・断片の宣言・下位コマンドの対応を照らし、T04 は `[node] checks` の名前を同じ表に照らす。
    - T06・C23・T07 を C21 の下: 文書の検査は同じ `[docs]` の設定を読み、C21 が索引とリンクの実在を見る。登録簿の adr の機能は C23 と C21 を一緒に挙げる。
    - 確認して案から直したもの: C25 は C31 の下ではなく根にした。C25 は Node の言語ガードと runner の解決を見る項目で、mise を使わない。T05 は C25 の下ではなく根にした。T05 は Node の言語ガードを読まない
      （package の形の clone は n/a、それ以外は検査器と断片の整合を見る）。T13 は T10 の下ではなく根にした。T10 は届けたファイルの一覧を読み、T13 は固定したバージョンと GitHub を読み、結果に依存しない。
- 理由と却下した案: 読む人が知りたいのは、どれが前提でどれがその上に載っているか、どれを先に直すべきかで、木は前者を、重要度の順は後者を、1 画面で示す。
  - データを `src/agents_harness/harness-features.toml` の `doctor = [...]` の組に持たせる案は採らない。登録簿はハーネスのリポジトリにだけ在り、派生リポジトリの doctor は読めない。
    また登録簿の組は「機能が挙げる項目」で、項目の間の依存ではない。
  - 親を複数持たせる案は採らない。木の表示は親が 1 つであることを前提にし、`--json` の欄も 1 つの値で足りる。C04-claude と C04-codex の両方の子にすると、1 つの行を 2 回出すことになる。
  - 木の線の記号（罫線の文字）で描く案は採らない。1 項目 1 行の形を保ち、行を読むエージェントが判定を行ごとに追う形を変えないため。深さは空白だけで示す。
  - 重要度を人向けの行に出す案は、この決定のときは採らなかった。行の形を保つため。並びが重要度の順であることは、`--json` の `severity` で読める。
    後の決定（doctor の人向けの行は重要度を印の右に必須・高・中・低の語で出す）が、重要度を行に出す形に変えた。
  - `--json` の並びをツリーの順にする案は採らない。既存の読み手（判定表・commit 前の検査の runner・CI）が id 順を前提にしている。
  - 重要度を名前（critical・high など）にする案は採らない。順序をそのまま比べられ、翻訳の対象にならない整数が、マシンの読み手には扱いやすい。
  - T03 と T12 を末尾に出す特別扱いを残す案は採らない。重要度の順の規則に例外が残る。代わりに、木の並びで T03 と T12 より後ろの行が最後まで出ない（出力の遅れ）ことを受け入れる。
    doctor 全体が 1〜2 秒で終わるので、逐次に出す利点の損失は小さい。
- 追補（2026-12-30）: 上の「派生リポジトリの doctor は読めない」は、当てはまらなくなった。概要（`refs.overview`）が派生の clone で 1 件も出ない不具合を直し、
  派生の clone の doctor は実行ファイルに同梱した登録簿を読む（ハーネスのリポジトリでは、T12 がコードと照らす clone のファイルを読む）。
  項目の依存関係を登録簿に持たせないという判断は、もう 1 つの理由（登録簿の組は項目の間の依存ではない）で変わらない。
- 出どころ: 2026-10-18。ユーザの指示（出力を依存関係の木にし、重要度の順に出す）に対し、Worker が段階と全項目の割り当ての案を出し、ユーザが Organizer を通して「この案で進める」と判断した。
  親子の確認で案から直した 3 件（C25・T05・T13）は Worker の判断。

# doctor の人向けの行は判定を印で示し、id の左に置いて id と一緒に字下げする

- 後の決定が変えた点: 印は 4 つの値の判定から、項目の 6 つの状態（`✓ ✗ ? ○ ⊘ —`）に変わった。印を id の左に置いて字下げする形と、固定の欄を置かない決定は変わらない。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-18、このリポジトリ（v2.10.0 の実行ファイル）の `NO_COLOR=1 harness doctor` は、各項目の行の左端に幅 7 桁の固定の欄を置いて判定の語（pass・fail・unknown・n/a）を出し、
  木の字下げをその欄の右の id の前に入れていた。判定の欄は深さに関係なく左端にそろうので、どの判定がどの深さの項目のものかを目で追いにくかった。同じ合否を、`harness check` は
  行頭の印（通った工程は `✓`、落ちた工程は `✗`、始めなかった工程は `—`）で見せるので、doctor と check で見せ方が違った。
- 決定: 判定の固定の欄を置かず、判定は 1 字の印で示す。印は id の左に置き、id と一緒に深さの分だけ字下げする。対応は次のとおり。
  - pass は `✓`、fail は `✗`（どちらも `harness check` と同じ）。unknown は `?`（init の出力が「ユーザが選ぶか見る」に使う印と同じ。check に当たる印が無い）。
    n/a は `—`（check の「始めなかった」と同じ字）。unknown と n/a の印はユーザが選んだ。字は `verdict_mark()` が持つ。
  - 説明の桁は今までどおり全行でそろえる。行の下に続く見出しの行（次にすること・概要・検査内容・導入方法・理由・確認しない理由）は、行の id の桁から始める。
    （理由の見出しは、後の決定が無くした。→ [doctor の disabled と skipped の理由は行末の括弧に書き、別の行にしない](#doctor-の-disabled-と-skipped-の理由は行末の括弧に書き別の行にしない)）
  - 要約の項目の行は、各値の前に同じ印を付けて凡例を兼ねる（`✓ pass 25・✗ fail 0・? unknown 9・— n/a 7`）。要約の文は「行頭の判定」から「各行の印」に変える（印が行頭に来ない行があるため）。
    セルの行は、印を持たない値の集計なので、語のままにする。
  - 端末に出すときの色は、今の判定の語の色をそのまま印に付ける。パイプ・CI・`NO_COLOR` で色を付けない規則は変えない。
  - 行末の `[設定・実体・動作 unknown]` のような、pass でない欄の名前と値の語は変えない。3 欄の区別は印では表せないので、語で残す。
  - `--json` の形と並び、判定、終了コード、1 項目 1 行の形は変えない。
- 理由と却下した案: 印が id と一緒に字下げされれば、判定は属する項目と同じ深さで読める。check と同じ字を使えば、2 つのコマンドで合否の見せ方がそろう。
  - 判定の語（pass など）を固定の欄に残す案は採らない。左端にそろう欄が、深さと判定の対応を目で追いにくくしていた。
  - 全値を check の印だけで示す案は採らない。check の印は 3 つ（通った・落ちた・始めなかった）で、unknown に当たる印が無い。unknown は doctor の判定のうち「次の行動が要る」ものを示す値なので、
    n/a や fail の印を流用すると別の意味に読まれる。
  - pass でない欄の名前と値の語を印に置き換える案は採らない。欄ごとの値は印 1 字に収まらず、「配線はあるが実体が無い」と「配線が無い」の区別が消える（→ src/agents_harness/docs/checks.md#doctor-の観点と項目の状態）。
  - セルの行にも印を付ける案は採らない。セルの行は、項目の判定ではなく欄の値の数で、印は項目の行の判定を示すための凡例にとどめる。
  - 前の決定（記号は足さない。値の名前がそのまま目印で、色を外しても同じ内容が読める）は、印を足す点で取り下げる。印は値ごとに字が違うので、色を外しても読める点は保てる。
    記号の列にして凡例を別に出す案は、今回も採らない。凡例は要約の行に兼ねさせる。
  - 表示幅の注意。`—`（U+2014）は East Asian Width が Ambiguous で、日本語の設定の端末では 2 桁で描かれることがある。`display_width` は 1 桁に数えるので、そうした端末では n/a の行だけ
    説明の桁が 1 桁ずれうる。`✓`・`✗`・`?` は Ambiguous ではない。ずれたときは、字を変える前に決め直す。
- 出どころ: 2026-10-18。ユーザの指示（doctor の表示を改善する。pass 列は固定で置かない。check と同じチェックマークを使う。id の左に置いて、一緒にインデントする）。
  Organizer が今の出力から変更後の表示の例を作り、unknown と n/a の印と要約の行の凡例をユーザが選んだ。

# doctor の人向けの行は重要度を印の右に必須・高・中・低の語で出す

- 症状（実測）: 2026-10-18、このリポジトリ（main は 634feea）の開発用の build の `NO_COLOR=1 harness doctor` は、各項目の重要度（`TREE` が持つ 1〜4）を人向けの行のどこにも出さなかった。
  重要度が表れるのは、同じ親の下の並び順と、`--json` の `severity` の欄だけだった。ユーザは、重要度はユーザに見せる指標で、並び順は副次的な要素にすぎないと判断した。
  前の決定（doctor の出力は依存関係の木にし、同じ深さは重要度の順に並べる）は、「重要度を人向けの行に出す案は採らない」と決めていた。
- 決定: 全部の項目の行で、印の右に重要度を語で置く。段階 1 は「必須」、2 は「高」、3 は「中」、4 は「低」。英語の表示では required・high・medium・low にする。
  語は印と一緒に、深さの分だけ字下げする（`✓ 必須 T01`、子は `  ✓ 必須 T02`）。語は `severity_word()` が持つ。
  - 語の幅は言語と語で違う（日本語は「必須」が 4 桁で「高」が 2 桁、英語は required が 8 桁で low が 3 桁）。語は表示の言語で最も広い語の幅に詰め、説明の桁は今までどおり全行でそろえる。
    行の下に続く見出しの行は、行の id の桁から始める（印と語の分だけ、前の決定より右になる）。
  - 要約の項目の行の直後に、重要度の凡例を 1 行足す（「重要度: 必須・高・中・低の 4 段階（必須は、失うと事故を止められないか、ほかの項目の前提になるもの）」）。
    語は行と同じ `severity_word()` から差し込み、行と凡例の語を食い違わせない。セルの行は、その後ろに続く。
  - 色は印だけに付け、語には付けない。パイプ・CI・`NO_COLOR` で色を付けない規則は変えない。
  - `TREE` に無い id の行（単体テストの仮の項目）は、語の位置に `-` を置く。実際の項目は全部 `TREE` に在る。
  - 並び（同じ親の下は重要度の高い順）、`--json` の形と並び（`severity` は整数のまま）、判定、終了コードは変えない。1 項目 1 行の形も保つ（行に足したのは語 1 つとその後ろの空白）。
  - 4 段階の意味の正本は `TREE` の説明（crates/agents-harness/src/agents/doctor/tree.rs）のまま。凡例の行に書くのは、4 つの語と、最も重い「必須」の意味だけにする。
    ほかの段階の意味を文書や出力へ書き写すと正本が 2 つになるので写さない（→ src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない）。
    段階の意味を知りたい人は、`TREE` の説明か、前の決定の段階の要約を読む。
- 理由と却下した案: 重要度がユーザに見せる指標なら、並び順を読み取らせず、行で直接読めるほうがよい。印の右に置けば、判定と重要度が同じ場所に並び、同じ深さで読める。
  - 数字（1〜4）を印の右に置く案は採らない。初めはこの形で実装したが、ユーザが「数字だと重要度が分かりづらい」と判断して取りやめた。数字は、1 が最も重いことを凡例で読まないと分からず、
    行だけでは重さが読めない。語なら行だけで重さが読める。
  - 語の候補は、必須・高・中・低、最重要・重要・通常・軽微、`!` の数の 3 つで、ユーザが「必須・高・中・低」を選んだ。
  - 置き場所の候補は、id と説明の間の欄・印の右・説明の後ろで、ユーザが「印の右」を選んだ。説明の後ろは、行末に `[設定・実体・動作 unknown]` のような pass でない欄が既に在り、行ごとに位置が変わるので、
    語が読みにくい。
  - 語に色を付ける案は採らない。色は判定の示し方で、語にも付けると、重要度と判定のどちらの色か読み分けられない。
  - 前の決定の「重要度を名前（critical・high など）にする案は採らない」とは食い違わない。その決定は `--json` とマシンの読み手のためのもので、順序をそのまま比べられる整数を `severity` に持つ。
    今回語にするのは人向けの表示だけで、`--json` の `severity` は整数のまま変えない。
  - 前の決定の「重要度を人向けの行に出す案は採らない」は、行に出す点で取り下げる。その理由だった「行の形を保つため」は、行に足すのが語 1 つなので、1 項目 1 行の形を保てる。
- 出どころ: 2026-10-18。ユーザの指示（重要度は人向けの行に出す）。Organizer が置き場所の 3 つの案（id と説明の間の欄・印の右・説明の後ろ）を今の出力から作り、ユーザが「印の右」を選んだ。
  続いてユーザが「数字だと重要度が分かりづらい」と判断し、示し方の 3 つの案からユーザが「必須・高・中・低」を選んだ。色を印だけに付けるのは Organizer の判断。

# 設定の単位を断った clone の T09 はコメントを外して書いた既定値だけを fail にする

- 後の決定が変えた点: 案内だけの注（既定値のキーの不足）は unknown から `implemented` の注に変わった。fail にする条件は変わらない。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-18、ある派生リポジトリ（固定 v2.11.0）で `harness doctor --json` を打つと、T09 の invocation が unknown になった。evidence の missingLines が 56 件、
  missingTables が 3 件で、`# key = <既定値>` のコメント行と節見出しを足すよう案内した。その派生リポジトリは seed の記録の `declined` に設定の単位 `config` を持ち、
  設定ファイルは雛形でなく、自分で書いた値と散文のコメントでできている。その派生リポジトリの ADR 0205 は「キーの一覧と、書かなかったときの値はコード側が正本。散文にも TOML にも
  写さない」と決めていて、T09 の案内はこの決定と逆だった。T09 は、どの clone の設定ファイルも配った全行コメントの雛形のままという前提で作られ、
  その後に入った単位ごとに断れる seed の決定（[docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）の
  `declined` を doctor が読んでいなかった。
- 決定: seed の記録（`.config/agent-harness-template.toml`）の `declined` に `config` を持つ clone では、T09 を次のとおりにする。ハーネスのリポジトリと、断っていない clone
  （記録が無い・読めない clone を含む）の判定は変えない。
  - コメントを外して書かれたキーのうち、値がコードの既定値と同じものがあれば fail（動作の欄。実体と設定の欄は pass）にして、そのキーを `節.キー` の形で名指す。
    案内に並べるのは先頭の 5 件まで、全件は evidence の `sameAsDefault` に出す。
  - それ以外は pass にする。行が無いキー・節見出しが無い表・コメントの行の値は、fail にも unknown にもしない。設定のファイルが無い・読めない・TOML として読めないときも
    T09 では判定しない（TOML として読めないことと型の違いは T02 が報告する）。型が違う値のある節は、既定値との比べを飛ばす。
  - `[language]` の `repository` は、既定値と同じでも有効にして書く決まりの行なので、fail にしない
    （[src/agents_harness/docs/configuration.md / 配布する設定のテンプレート](../../src/agents_harness/docs/configuration.md#配布する設定のテンプレート)）。
  - 既定値が表のキーは比べない。`--json` の各項目の欄の並びと名前は変えず、この経路の evidence に `declined` と `sameAsDefault` を足す。コードの既定値は変えない。
- 理由と却下した案: 断った clone では、書かなかったキーはコードの既定値に倒れるのが決まりで、雛形の写しを求める案内は決まりと逆になる。一方、書いた値が既定値と同じだと、
  コードの既定値を後で変えたときに、書いた値だけが古い値を固定する。この場合だけを fail にする（ユーザの決定。2026-10-18）。
  - T09 を断った clone で外す（n/a にする）案は採らない。書いた値が既定値と同じというずれは、断った clone でも起きる。
  - 行が無いキーを unknown に残す案は採らない。その派生リポジトリの ADR 0205 と食い違う案内が、更新のたびに出続ける。
  - 断った clone でも、コメントの行の値がずれていれば fail にする案は採らない。コメントは散文であって、雛形の写しではない。
- 出どころ: 2026-10-18。その派生リポジトリの Organizer の調査と、ユーザの決定（agents-harness の Organizer のセッション）。

# doctor の C08 は整形の配線と整形器の実在を見る

- 後の決定が変えた点: 実体の unknown は、宣言した道具が入っていない形・mise が無い形・裸の名前が PATH に無い形が `missing`（一部実装がある）に、探し方の失敗が確認しない欄に変わった。設定が空の行は 3 欄 missing。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-19、v2.11.1。ある派生リポジトリの main（3a37d86）を `git clone --depth 1` した clone を 3 つ作り、C08 の欄（configured・installed・invocation の順）を見た。
  手を加えない clone は pass・pass・unknown。`[advisory.format]` の command の `"prettier"` を `"no-such-formatter"` にした clone も、`.claude/settings.json` から
  PostToolUse（`hook post-format`）を消した clone も、同じ pass・pass・unknown だった。理由は 2 つ。installed は `resolve_argv` の結果で、先頭が `/` を含むときだけ実在を見るので、
  `mise exec --` の先の整形器はもちろん `mise` の実在も見ていなかった。`wiredIn` は文面の定数で、settings を読んでいなかった。
  checks.md が実際に起きた壊れ方に挙げる「整形 hook は配線されているが、整形器が無いので黙って戻る」を、C08 は pass で返していた。
- 決定: 3 つの欄を次のように割り当てる。
  - configured: `[advisory.format]` の command と extensions が空でなく、かつ `.claude/settings.json` の PostToolUse に `hook post-format` が配線されている（C11 と同じ `is_wired`）。
    配線は宣言なので configured に置く。配線が無ければ fail、直し方は「PostToolUse に hook post-format を配線する（harness sync）」。
    evidence の `wired`（真偽）は、配線を読んだ結果。`wiredIn` は、どこを読むかの文面のまま残す。
  - installed: 整形器の実在。道具が入っていないことは、languages.md の「道具が無いマシンで赤くしない」に従い、どの形でも fail にしない。fail にするのは、宣言そのものの壊れだけ。
    - 先頭が `/` を含む形（リポジトリの中のパス）: 在れば pass、無ければ fail（今までどおり。リポジトリが置くはずのファイルが無いのは、環境でなく宣言の壊れ）。
    - 裸の名前: PATH にあれば pass（hook が起動する形と同じ）。PATH に無い、または mise の shim しか無いときは、mise の宣言を `mise ls --current --json` で聞く。名前の合う宣言済みの道具が入っていなければ
      「宣言された道具 X が入っていない（mise install で入れる）」の unknown。それ以外も unknown にし、直し方は「綴りと PATH を確認する。入っていなければ入れる」。
      後の決定が変えた点: 直し方は、見分けられない旨と、入れる作業・綴りを直す作業の 2 つに変わった。（→ [doctor は defect・partial・missing の行の直し方に、doctor が確認できることをユーザに確認させる文を置かない](#doctor-は-defectpartialmissing-の行の直し方にdoctor-が確認できることをユーザに確認させる文を置かない)）
    - `mise exec [オプション] -- <道具> ...`: `--` の先の道具を、設定のオプションのまま `mise exec [オプション] -- sh -c 'command -v "$1" || exit 44' sh <道具>` で探す。`command -v` は道具を起動せず場所を出すだけなので、
      clone のファイルは書き換わらない。子の環境に `MISE_EXEC_AUTO_INSTALL=0` と `MISE_NOT_FOUND_AUTO_INSTALL=0` を足し、doctor が道具を入れに行かないようにする。
      見つかった場所が mise の shim（親のディレクトリの名前が `shims`）のときは、見つからなかったものとして扱う。shim は、宣言したバージョンが入っていなくても在る。
      見つかれば pass（場所を evidence の `formatter.found` に出す）。見つからなければ、宣言を `mise ls --current --json` で聞き、`mise exec` の `--` の前に書いた `道具@バージョン` も宣言に数えて、次のように分ける。
      - 名前の合う宣言済みの道具（`npm:prettier` の `prettier` のように、backend と scope を除いた名前が整形器と同じもの）が入っていない: unknown。「宣言された道具 X が入っていない（mise install で入れる）」。
      - 名前の合うものは無いが、宣言済みの道具が入っていないものがある: unknown。整形器がその道具の実行ファイルかもしれず（道具 `npm:@biomejs/biome` の実行ファイルは `biome`）、宣言の壊れと言い切れないため。
      - 宣言済みの道具が全部入っていて、整形器をどれも持たない: fail。「mise の宣言にも PATH にも無い（綴りを直すか、mise の [tools] に宣言する）」。
      - `mise ls` が読めない・時間切れ・起動できない・mise が別の理由で失敗: 理由つきの unknown。道具が無いとは推測しない。
      - mise が PATH に無い: C31 を指す理由つきの unknown（同じ原因を 2 項目で fail にしない。C31 が派生リポジトリで fail にする）。
    - 名前の照合は、unknown の案内を選ぶためだけに使う。fail の条件は「宣言済みの道具が全部入っている」ことに置く。
  - invocation: unknown のまま。整形器を起動すると本物のファイルを書き換えるので、起動する形にはしない（「直されるのを見る」ことを目的にしない）。理由は今までどおり `notCheckedHere` に出す。
    configured と installed が通ったときに、ファイルを 1 つ編集して整形されるのを見るよう案内する点は、後の決定（doctor の C08 の invocation は構造上確認しない unknown にする）が変えた。
  - 整形を設定しない clone（command か extensions が空）は、全欄 unknown のまま変えない。
  - 並びと親子（親は C09）は変えない。4 つの値の意味（checks.md）は変えない。
- 理由と却下した案:
  - 最初の実装（e3f261e）は、整形器が見つからなければ fail にしていた。Organizer の検収で、2 つの誤りが見つかった。
    1 つめは、languages.md の規則との食い違い。この節は対象を「ハーネスが入れる道具」に限っておらず、「道具が入っていないことは、どの経路でも失敗にしない」「宣言してあるのに入っていない道具を unknown にして、入れるコマンドを出す」とする。
    clone した直後のマシンや CI で、`mise install` を回していないだけで点検が fail になるのは、環境の話をリポジトリの宣言の壊れとして返すことになる。実測では、`.config/mise.toml` の `npm:prettier` を入っていない `3.0.0` にし、PATH から shim を外すと、
    pass・fail・unknown になり、直し方の「mise の [tools] に宣言して」も、宣言済みなので合わなかった。
    2 つめは、結果が PATH の shim に依存すること。同じ clone で shim が PATH にあると、`command -v` が shim を見つけて pass・pass・unknown になり、found は shim のパスだった。同じ clone の判定が、マシンの PATH で pass と fail に分かれる。
    shim は見つかったことにしない形に直した。
  - 裸の名前が PATH にも mise の宣言にも無い形を fail にする案（案 A）は採らない。mise を使わない clone では、入っていない道具（道具の無い CI）と綴りの誤りを、機械で見分けられない。見分けられないものを fail にすると、
    languages.md の規則が避ける「道具を入れていないだけで点検が止まる」ことが起きる。v2.11.1 では、この形は pass だった（先頭が `/` を含まない名前は実在を見なかった）ので、unknown にしても、前より見えるものが減ることはない。
    綴りの誤りが fail にならない代わりに、直し方に「綴りと PATH を確認する」を出す（後の決定が、これを 2 つの原因それぞれの作業に変えた。→ [doctor は defect・partial・missing の行の直し方に、doctor が確認できることをユーザに確認させる文を置かない](#doctor-は-defectpartialmissing-の行の直し方にdoctor-が確認できることをユーザに確認させる文を置かない)）。綴りの誤りは PostToolUse が黙って戻るだけで、害が小さい。
    `mise exec` の形は、宣言の一覧を mise に聞けるので、宣言のどこにも無く宣言済みの道具が全部入っているときに限って、宣言の壊れと言い切れる。
  - fail の条件に、名前の合う宣言があるかを使う案は採らない。道具の名前と実行ファイルの名前が違う例があり（`npm:@biomejs/biome` の実行ファイルは `biome`）、名前が合わないだけで fail にすると、入っていないだけの道具を fail にしてしまう。
  - `mise which <道具>` で探す。シェルが要らず、`check_derived` に前例がある。ただし `exec` のオプションが渡らず、PATH にある道具を判定表の落ちない例に置けない。`mise exec -- sh -c 'command -v ...'` は、hook が実際に起動する経路と同じオプション・同じ環境で探せる。
    shim の問題は、見つかった場所を見て取り除く。
  - `mise exec -- <整形器> --version` で起動して確認する。整形器によって `--version` の有無が違い、起動そのものが副作用を持ちうる（`mise exec` の自動導入を含む）ので採らない。
  - `mise exec` 以外の起動の道具（`npx`・`uv run`・`bunx` など）の先も探す。道具ごとに作法が違い、判定表も増えるので、この決定では `mise exec` だけを扱う。
    それらは先頭（起動の道具）の実在だけを見る。先の道具の実在を足すときは、この項に形を足す。
  - 配線の欠けを T10 の 1 件に任せ、C08 の configured は見ない。T10 は届けたファイルの差（sync --check）を見て、C08 は「整形が掛かるか」を見る。直し方の行き先が同じ（`harness sync`）でも、
    読む人が知りたいことが違う。C11 も同じ形で、SessionStart を消すと C11 と T10 の両方が fail になる。同じ原因で両方 fail になることは、この前例に合わせて是とする。
  - Codex だけの clone（`.claude/settings.json` が無い）の扱いを n/a や unknown にする。post-format の配線は Claude だけにある（登録簿の `hosts` と `gaps`）ので、Codex では整形が掛からない。
    n/a は「回す必要のある検査を外す」ことになり（checks.md の 4 つの値）、unknown は埋めても変わらない。C11 は同じ clone で settings を読めない fail にしているので、それに揃えて configured の fail にする。
    直し方は「読めない（無いときは harness sync で置く）」。Codex の整形の配線が増えたら、この項を直す。
- 出どころ: 2026-10-19。その派生リポジトリのユーザの提案「直されるのを見ることを目的にしているのは意味がない。prettier が入っていて、hook に入っていることを検証するのはどうか」を、
  その派生リポジトリの Organizer が依頼し、agents-harness の Organizer が同じ手順で再現して割り当てた。欄の割り当てと文面は Worker が決めた。
  Organizer の検収で、languages.md との食い違いと shim への依存が見つかって差し戻され、裸の名前の形は Organizer が unknown と決め、fail の条件は「宣言済みの道具が全部入っている」ことに置くと決めた。

# doctor の C08 の invocation は構造上確認しない unknown にする

- 後の決定が変えた点: invocation の構造上の unknown は、確認しない欄（`null`）に変わった。2 欄が通れば `implemented`、整形器の名前を壊した形と PostToolUse を消した形は終了コード 1 になる。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: 2026-10-19、v2.12.0 の実行ファイルで、ある派生リポジトリの main（7631ce8）を `git clone --depth 1` した clone に `doctor --json` を打った。C08 は configured pass・installed pass・invocation unknown で、
  remediation は「実際に掛かるかは、対象の拡張子のファイルを 1 つ編集して確認する（doctor は起動しない）」だった。C09（親）は pass・pass・pass で、evidence の `formatInvoked` は `["a.txt","b.txt"]`。
  配線（PostToolUse の `hook post-format`）と整形器の実在は C08 の configured と installed が確認しているのに、案内は残りの確認として「編集して整形されるのを見る」ことを求めていた。
  ユーザの指摘は「直されるのを見ることを目的にしているのは意味がない」。
- 決定: invocation は unknown のままにし、その性格を変える。
  - 「ユーザが次にすること」としての unknown をやめ、構造上確認しないものとしての unknown にする（checks.md の 4 つの値の unknown の 2 種類のうち後者）。
    理由は evidence の `notCheckedHere.invocation` に出す。文面は、doctor はこの clone の整形器を本物のファイルを書き換えてしまうので起動しないこと、PostToolUse から hook が整形のコマンドを呼ぶ経路は
    C09 が確認していることを言う。
  - remediation から「ファイルを 1 つ編集して確認する」の案内を外す。configured か installed が fail か unknown のときは、その直し方だけを出す（今までどおり）。2 欄とも通ったときの remediation は空にする。
    人向けの出力は、remediation が無い unknown の行に `notCheckedHere` の理由を「確認しない理由」として出す（mod.rs の人向けの出力の説明）ので、行の下に何も出ないことはない。
    T03 は、remediation が空でも `notCheckedHere` の理由がある unknown を通す。
    判定表の落ちる側は T03 の判定表が持つ（理由も次にすることも無い unknown を落とす。crates/agents-harness/src/agents/doctor/t/t03.rs の単体テスト）。C08 の invocation は値が変わらない構造上の unknown なので、C08 の試験には落ちる例を置かず、
    通る例（remediation が空で、`notCheckedHere.invocation` に理由があり、T03 が C08 の invocation を落とさない）と、configured・installed が通らない形の remediation に編集の案内が混ざらないことを置く。
  - 欄の割り当て・fail の条件・整形を設定しない clone の判定（全欄 unknown）・並びと親子（親は C09）・4 つの値の意味は変えない。doctor は本物のファイルを整形器で書き換えない。
  - 文面は `doctor.c08.not_run` に置き、`doctor.c08.confirm` は消す。英語の訳を合わせる。
  - C09 の `formatInvoked` は、仮のリポジトリで整形器の代わりの記録の道具を使った観測で、対象の clone の `[advisory.format]` の整形器を起動したものではない。
    理由の文面でそれを区別して書き、C08 の判定には使わない（C08 の欄の値を C09 の結果から導かない）。
- 理由と却下した案:
  - checks.md の invocation は「実際に動かして期待どおりの結果が出た」で、「未実行のものを合格にしない」。この clone の整形器は起動しないので、動いた事実が無く、pass にできない。
    動作の欄を、動かさずに導いた値で pass にしない前例（動作の欄は手元で動かしていないものを pass にしない）に従う。
  - n/a にする案は採らない。n/a は「そもそも対象でない」で、整形は C08 の対象である。回さないだけのものを n/a にすると「回さなくてよい」と読まれる（checks.md）。
    C08 の決定が Codex だけの clone の configured を n/a にしなかったのと同じ理由。
  - C09 の `formatInvoked` から pass を導く案は採らない。C09 の仮のリポジトリは自前の `[advisory.format]`（記録の道具）で hook を起動し、対象の clone の設定も整形器も通らない。
    C09 の結果を C08 の欄に写すと、何も動かしていない欄が pass になり、上の前例が直した誤りに戻る。C08 の親が C09 であることも変えない（C09 が通らない clone は、親が通らないことが行に出る）。
  - 対象の拡張子の空のファイルを一時の場所に作って、clone の整形器を起動する案は採らない。ファイルは書き換わらないが、整形器によって空のファイルの扱いが違い（空の入力を構文の誤りとして落とすもの、設定のあるディレクトリの外のファイルを無視するもの、キャッシュを書くもの）、
    落ちたときに、整形器の導入の誤りと整形器ごとの扱いの違いを見分けられない。見分けられないものを fail にすると、動いている整形器の clone が赤くなる。unknown にとどめるなら、今の構造上の unknown と変わらず、起動の副作用だけが増える。
    「doctor は整形器を起動しない」という前の決定を変える大きさの案なので、この決定では扱わない。起動する案が要るなら、整形器ごとの試験用の入力を設定に持たせる形から別に決める。
  - 案内を残し、文面だけ穏やかにする案は採らない。ユーザの指摘は、確認を求めること自体に向いている。2 欄が通った後に残るのは、doctor が構造上確認しないという事実であり、ユーザが手で行う確認ではない。
  - 実測（上の clone の複製）で、通る形・整形器の名前を壊した形・PostToolUse を消した形・`[advisory.format]` を空にした形を v2.12.0 と並べた。configured・installed の値と remediation は 4 形とも変わらず、
    変わったのは、通る形の remediation が空になったことと、`notCheckedHere.invocation` の文面だけ。
  - この項目は構造上の unknown を残すので、C08 の行は、2 欄が通っても要約で unknown に数えられる。unknown は exit code に影響しない（checks.md）。それを避けて pass や n/a にするのは、上のとおり意味が合わない。
- 出どころ: 2026-10-19。ある派生リポジトリのユーザの決定（「直されるのを見ることを目的にしているのは意味がない」）を、その派生リポジトリの Organizer が依頼した。前の Issue の続き。
  invocation の値と文面は Worker が決めた。

# doctor の判定は項目の状態 6 つと欄の値 4 つで返す

- 後の決定が変えた点: 影響の項の release.yml の smoke（`install declared tools` の工程を含む）は外した。macOS の runner の確認は、道具を入れず、`doctor --json` の終了コードが 0 か 1 であることを見る形になった（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 後の決定が変えた点: C30 の「steps は在るがまだ回っていない」は確認しない欄にして注に出す、は、仮のリポジトリで回して観測する形に変わった。ネットワークに依る観測は確認しない欄にする、は GH・GH-token の動作の欄だけ例外になった。implemented の行の注は、注を持ってよい項目だけになった。（→ [doctor は implemented の行でユーザに確認する作業を渡さず、確認するのは doctor にする](#doctor-は-implemented-の行でユーザに確認する作業を渡さず確認するのは-doctor-にする)）

- 後の決定が変えた点: 構造上確認しない欄の例にしていた `[node] checks` の 4 つ（C16〜C19）は、回して終了コードで判定する形に変わった。時間切れは確認しない欄と注にする。（→ [doctor は Node の検査を実際に回して終了コードで判定する](#doctor-は-node-の検査を実際に回して終了コードで判定する)）
- 症状（実測）: 2026-10-19、main の be712ce の doctor は、1 項目に 3 欄（configured・installed・invocation）を持ち、各欄に pass・fail・unknown・n/a の 4 つの値を返していた。
  ユーザが読むのは「その仕組みが今どういう状態か」だが、出力からは 1 つに定まらなかった。ハーネスのリポジトリは 41 項目で欄の値が pass 86・n/a 22・unknown 15、ある派生リポジトリの
  main の clone は pass 88・n/a 27・unknown 7・fail 1 だった。n/a は、言語ガードで外れたもの・リポジトリの種類で外れたもの・設定で無効にしたものの 3 種類が混ざり、
  unknown は、設定が空で規則が当たらないものと、doctor が構造上確認しないものの 2 種類が混ざっていた。C08 の invocation は、前の決定（C08 の invocation は構造上確認しない）で案内を消したが unknown が残った。
- 決定: 項目の状態を 6 つにする。`implemented`（実装されている）・`defect`（不具合がある）・`partial`（一部実装がある）・`missing`（実装されていない）・`disabled`（設定で無効）・
  `skipped`（言語ガードかリポジトリの種類で外れた）。欄の値は `pass`・`fail`・`missing`（ユーザが埋める・入れる・置くまで成り立たない）と、確認しない欄（`--json` で `null`）の 4 つで、
  `unknown` と `n/a` は無い。意味の正本は checks.md の「欄の値と項目の状態」。
  - 状態は確認した欄（確認しない欄を除く）で決める。fail が在れば defect、全部 pass なら implemented、全部 missing なら missing、pass と missing が混ざれば partial。行ごと対象外の行は、
    設定で無効なら disabled、言語ガード・リポジトリの種類・対象が 1 つも無いなら skipped。確認した欄が 1 つも無い行は doctor の誤りなので defect にする。
  - 終了コードは、defect か partial の項目が 1 つでもあれば 1、ほかは 0。init しただけの clone は missing と skipped だけで 0。
  - 確認しない欄にしてよい理由は 3 つだけ: 構造上確認しない・同じ項目の別の欄が fail で進めない・ネットワークや履歴に依る観測。理由は `notCheckedHere` に必ず出し、T03 が見る。
    ネットワークや履歴に依る観測（最新の Release が引けない・まだ回っていない）は、マシンや時刻で終了コードが変わらないよう、missing にせず注に出す。
  - 宣言してあるのに入っていない道具は、実体の欄を missing にし、項目は partial（終了コード 1）にする（C31・C32・C08 の実体）。ユーザの選択。languages.md の「道具が無いマシンで赤くしない」は、
    点検の部分をこの形に直した。マシンがたまたま持つ CLI（T15 の claude・codex）は、リポジトリが宣言した道具でないので partial にしない。mise が入っている道具の一覧を返せない形（C31 の `mise ls --current` の失敗・時間切れ）は、環境の観測の失敗でユーザの実装の不足ではないので、実体の欄を missing にせず確認しない欄にして、回し直し方を注に出す（C08 の mise の探し方の失敗と同じ。Organizer の判断）。
  - 設定が空・seed が無い・使われていない項目は、3 欄とも missing（`not_set_up`）で終了コード 0。ハーネスのリポジトリでは C06・C08・C13 が当たる。
  - 案内だけの注（T09 の既定値のキーの不足・C33 の既定の言語）は implemented の注、C12 は steps が空でも hook が動く形なら implemented で、直し方は持たない（steps の空は C13 が言う。案内を残すと C13 と重なる。Organizer の判断）。init しただけの派生リポジトリで
    終了コードを 1 にしないため。C30 の「steps は在るがまだ回っていない」は、log/ を追跡しないので CI は常に未実行になるため、確認しない欄にして注に出す。
  - GH-token で doctor が読めない・確認できない形の工程は数えず注に出し、読める形の工程が 1 つも無い行は skipped にする。T12 の登録簿が無い・0 件の行と、panic で止まった行は defect。
  - 表示: 印を `✓ implemented`・`✗ defect`・`? partial`・`○ missing`・`⊘ disabled`・`— skipped` とし、英語の状態の語を行末の括弧の先頭に置く（`[partial: 実体 missing]`。implemented の行は括弧を付けない）。
    skipped は既定では出さず、`-v` のときだけ、木の同じ位置に理由つきで出す。親を出さない子は親の位置に立つ。`--json` は常に全項目を出し、既存の 7 つの欄と parent・severity の後ろに `state` を足す。
    欄の値は pass・fail・missing・null。状態の語と欄の値は言語で変えない（機械が読む値）。`-v` では、確認しない欄の理由を implemented の行にも出す。
  - C08 は、C08 の前の 2 つの決定の設定（PostToolUse の配線）・実体（整形器の実在）・動作（構造上 null）の形のまま、unknown の行き先だけを替える。
  - 読み手: crates/agents-harness/src/devtools/doctor_json.rs の `doctor_failures` は欄が fail の項目を数えるので、そのまま動く。doctor_problem が見る終了コードは partial でも 1 になるので、harness-only と check-derived の clone（閉じた mise に道具が 1 つも無い）では C31・C32 が partial になる。この 2 つの道具は、defect が無く partial が C31・C32 だけの終了コード 1 を問題にしない（ほかの partial と、defect は問題）。道具をその clone に入れる形ではなく、この許しを置いたのは、sandbox の clone は道具を入れずに組む形で、入れるとネットワークと時間が要るため。`harness watch` は doctor の JSON を読まない。
    その派生リポジトリには doctor の出力を読む道具が無く、CI も doctor を回さない（その派生リポジトリの Organizer の回答）。
  - 後に決めた呼び方: 人向けの出力と文書では、設定・実体・動作を「観点」と呼ぶ。出力は 1 項目 1 行で表ではないので、表の語の「列」「セル」は使わない。識別子の `cell` と `--json` のキーは変えない。
- 理由と却下した案: ユーザの指示（「現在の状態が実装されているか、不具合があるか、実装されてない、一部実装がある、の 4 つしか存在してはいけない」「N/A は存在してはいけない」「-v のときのスキップが n/a に相当する」）。
  - 確認しない欄を `n/a` に寄せる案と、「doctor は確認しない」を 5 つ目の値にする案は採らない（前の決定で採らなかった理由のとおり。確認しない欄は値ではなく、状態の判定から外す）。
  - 道具が入っていない欄を確認しない欄にして終了コードを 0 に保つ案は採らない。道具が入っていないのに implemented と出て、ユーザの決定の主旨（今の状態を 1 つの語で言う）から外れる。
  - C12 を partial にする案は採らない。init しただけの派生リポジトリで doctor が終了コード 1 になり、CI の `bootstrap doctor` が赤くなる。
  - skipped を既定でも出す案は採らない。ユーザの決定（既定の表示に出さず、`-v` のときだけ理由つきで出す）。
  - 行の左端に状態の語を固定の欄で置く案は採らない。判定の固定の欄をやめた決定（深さで位置が変わらず、どの項目のものか追いにくい）を保つ。
  - 影響（確認した範囲）: release.yml（後に外した）の smoke は、macOS の runner で展開した `harness doctor` が終了コード 0 で終わるのを見る。この runner には build の道具しか入らないので、
    partial を出す C31・C32 のために、smoke の前に `harness lint --install` と `mise install bun` を足した。workflow での確認は、Actions の 10 月の無料枠が尽きているため 11 月 1 日までできていない
    （手元で確認したのは、この clone の `doctor`・`doctor --json`・判定表だけ）。`check --harness` の doctor の工程は終了コードで落ちるので、道具を入れていないマシンでは commit が止まる。セッションの頭の
    `[linters] install` が入れるので、Claude Code を開始した clone では普通は起きない。
- 出どころ: 2026-10-19。ユーザの決定（agents-harness の Organizer のセッションでの指示と質問への回答。disabled は既定の表示に出す・skipped は `-v` のときだけ・終了コード 1 は defect と partial・
  道具が入っていないだけのマシンでも終了コード 1・GH-token の読めない行は skipped・対象が 1 つも無い項目の skipped）と、ある派生リポジトリの Organizer が伝えたそのユーザの決定（C08 の invocation の unknown も無くす）。
  設計と実装は Worker が行い、Organizer が設計をレビューした。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - 実際に起きた失敗の形 — hook の宣言はあるが、clone の後に実体が入っていない。symlink は張ってあるが、リンク先が無いか、別の実体を指している。
    skill の `description` がクォート無しの `#` で切られ、先頭だけが読まれている（本文は正常なので、パーサを通さないと分からない）。テーブルテストは
    exit 0 だが、固有ケースが 1 件も回っていない。
  - 却下した案の追加 — 1 つの合否にまとめる案は採らない。「配線はあるが binary が無い」と「配線が無い」は直し方が違うので、同じ `fail` にすると
    次の行動が決まらない。未設定を `fail` にする案は採らない。テンプレートから作った直後は全部空が正常で、最初の実行が全部失敗になると、
    本当の `defect` が埋もれる。

# doctor の disabled と skipped の理由は行末の括弧に書き、別の行にしない

- 症状（実測）: 2026-10-19、main の 7966477（v2.13.0）を build した実行ファイルを、ある派生リポジトリの main の scratch の clone で `NO_COLOR=1 harness doctor -v` として回した。
  disabled と skipped の項目は、項目の行の下に「理由」の見出しを付けた行を 1 つ続けていた（GH・GH-token・T05 の 3 項目で 3 行）。状態の語は行末の括弧にあり、その訳は下の行にあるので、
  1 項目の状態と訳を読むのに 2 行を見る必要があった。
- 決定: disabled と skipped の理由（evidence の `reason`）を、項目の行の行末の括弧の中、状態の語の後ろに書く。形は `[<状態の語>: <理由>]`。行の下には何も続けない。
  - `[disabled: [github] workflows = false（設定で無効）]`・`[skipped: auto: package.json が無い]` のようになる。defect・partial の `[defect: 実体 fail]` と同じ、「状態の語、コロン、その訳」の形。
    前の決定（状態の語を行末の括弧の先頭に置く）の形を変えず、コロンの後ろの中身に、欄の代わりに理由を入れる。
  - 「理由」の見出し（`doctor.head.reason`）と、その行を出す処理を無くした。見出しの幅の計算は残りの見出しで続ける。
  - 色は括弧ごとに状態の色を付ける（今までと同じ。理由だけ色を変えない）。
  - 変えないもの: `--json` の形（evidence の `reason`）。defect・partial・missing の行の下の行（次にすること・在り処）。`-v` の implemented の行の「確認しない理由」の行。disabled と skipped の行に
    在り処を付けない規則。skipped を `-v` のときだけ出す規則。
- 理由と却下した案: ユーザの決定（原文:「理由は行を分けずに1行で書く」）。1 項目 1 行の形（行の印を上から追える）に、状態の理由も入れる。
  - 状態の語と理由を括弧の外に分ける案（`[disabled]  理由…`）は採らない。括弧の中は「その状態になっている訳」を置く場所で、defect・partial の欄の名前と値もそこに在る。語の後ろに続ければ、
    1 つの括弧を読めば足りる。
  - 理由を説明の後ろの括弧なしの文にする案は採らない。説明（項目の名前）と理由の境がなくなる。
  - 理由が長いと行が折り返される。理由の文面は短くしない（理由は文言を切ると意味が変わる。--json は全文を持つ）。端末の幅で折り返すのは端末に任せる。
  - 理由の文面に `[github]` のように角括弧が入ると、括弧が入れ子になる。理由の文面は設定のキー名を書くために角括弧を使う既存の形で、直さない。機械が括弧の対を読む読み手は無い（人向けの出力は
    読み手が人で、機械は `--json` を読む）。
- 出どころ: 2026-10-19。ユーザの決定（agents-harness の Organizer のセッションでの指示）。1 行のどこにどう書くかは Worker が決めた。

# doctor は Node の検査を実際に回して終了コードで判定する

- 症状（実測）: 2026-10-19、doctor の C16〜C19 は、`[node] checks` に名前が在り同梱の検査器が実在すれば、動作の欄を確認しない欄にして「回さない（本物のコードを検査してしまうため）」と案内していた。
  結果は設定だけが決め、コードの状態では動かなかった。自前の実装で同じ検査を回す派生リポジトリでは、`[node] checks` が空で 4 つとも missing のままだった。
- 決定: 言語ガードが有効で、名前が `[node] checks` に在るか `[node.commands]` に登録されていれば、doctor がその検査を実際に回し、終了コードで判定する。登録があればそのコマンドを
  `/bin/sh -c` で、無ければ同梱の検査器を引数なしで（この実行ファイルの `<名前>`）回す。cwd はリポジトリのルート、標準入力は閉じ、`GIT_*` は渡さず、PATH の先頭に宣言したバージョンの bun を足す。
  - configured は pass（並んでいるか登録されている）。installed は、clone のルートに `node_modules` が在れば pass、無ければ missing（回さない。直し方は `[node] install`、空なら `<runner> install`）。同梱の検査器が
    package に無ければ fail。invocation は、終了コード 0 が pass、127 が missing（コマンド・bun・typescript が無い）、ほかは fail（出力の末尾を evidence の `output` と直し方に出す）。回さなかったとき
    と時間切れのときは確認しない欄にして、理由を `notCheckedHere` に出す。
  - 状態への写し方: 指摘が無ければ implemented、指摘があれば defect、`node_modules` や bun が無ければ partial（宣言してあるのに入っていない道具が partial、という上の決定に従う）。defect と partial は
    終了コード 1。そのため C16〜C19 の結果はコードの状態に依り、指摘が出る commit の後は doctor が終了コード 1 で終わる。
  - 時間切れは 1 検査 120 秒（ほかの外部プロセスの 60 秒より長い。検査器は追跡ファイルを全部読む）。時間切れは確認しない欄と注にする（マシンの負荷で結果が変わるため。C08・C31 の mise の時間切れと同じ扱い）。
    後の決定が変えた点: 文は「対象リポジトリで回して確認する」でなくなり、登録するコマンドを 120 秒以内に終わる範囲へ絞る作業を、確認しない欄の理由に入れた（注は持たない）。欄と状態は変えない。（→ [doctor は defect・partial・missing の行の直し方に、doctor が確認できることをユーザに確認させる文を置かない](#doctor-は-defectpartialmissing-の行の直し方にdoctor-が確認できることをユーザに確認させる文を置かない)）
    4 つの検査は並べて回す（thread）。
  - 言語ガードが無効なら `skipped`（`[node] enabled = false` なら `disabled`）で、何も回さない。ハーネスのリポジトリはルートに package.json が無いので `skipped` のまま。
  - checks.md の「確認しない欄にしてよい理由」から `[node] checks` の 4 つを外した。linter（C32）は本物のコードを検査してしまうので、この決定の範囲外で、回さないまま。
- 理由と却下した案: ユーザの回答は「シェルを起こして、bun を起動してテストを実行すればいいのでは」「設定で登録する」。実測（上の決定の記録 languages の症状と同じ clone）では 4 つで約 1.1 秒（並べて回した場合の見積もり。
  順に回すと約 3.3 秒）。CI の seed は steps の後に doctor を回すので、登録した検査は CI で 2 回回る（所要時間の分だけ）。
  却下した案。
  - 回さず、実体の有無だけで判定する形（これまでの形）: 自前の実装も、コードの状態も、判定に入らない。
  - `node_modules` が無い clone でも回して fail にする形: 「道具が無いマシンで赤くしない」（languages.md）に反し、依存を入れていないだけで defect になる。deps は package.json だけを読むので `node_modules` が無くても
    動くが、自前の実装は何を import するか分からないので、4 つ同じ扱いにした。限界: pnpm の PnP など `node_modules` を作らない clone は、実際には入っていても missing になる。
  - 時間切れを fail にする形: マシンの負荷で終了コードが変わる（C08・C31 と合わせた）。
  - 終了コード 127 を fail にする形: 登録したコマンドの綴り間違いも 127 になるが、出力の末尾（`not found`）を直し方に出すので、missing で足りる。
  - 回した結果の cache: doctor は毎回回すので持たない。
- 出どころ: 2026-10-19。ユーザ（回す・登録の回答）と Organizer（時間切れは確認しない欄と注・`node_modules` が無い clone は partial（ユーザの決定）・案内に入れるコマンドを出す）。

# C16〜C19 の evidence は、回したものだけを示す

- 症状（実測）: 2026-10-20、main の 39c50c3 を build した実行ファイルで、ある派生リポジトリの main の scratch の clone（`bun install --frozen-lockfile` 済み）の `.config/agent-harness.toml` に
  `[node.commands] exports = "bun run check:exports"` を足して `doctor --json` を打った。C16 は implemented で、evidence の `command` は `bun run check:exports`、`registered` は true だったが、
  `script` は「code/check-exports.ts（harness に同梱）」、`exists` は true だった。回したのは登録したコマンドなのに、同梱の検査器を示すので、読み手が同梱の検査器で判定したと読み違える。
- 決定: C16〜C19 の evidence は、回したものだけを示す。登録したコマンドを回した行は `script` と `exists` を持たず、`command`（登録したコマンド）と `registered`（true）で示す。同梱の検査器を回した行は
  `script`・`exists`・`command`（`harness <名前>`）・`registered`（false）を、これまでどおり持つ。回さなかった行（言語ガードが無効・一覧に無い・何も設定していない）は、回すかもしれない同梱の検査器の名前を
  持つので変えない。`--json` の読み手は、登録した行で `script` が無いことを許す必要がある。このリポジトリの中の読み手は、`crates/agents-harness/tests/doctor/node.rs` の判定表だけで、登録した形では `script` が無いことを、
  登録しない形では `script` が同梱の印を持つことを対で確認する。
- 理由と却下した案: `script` は、開くための在り処ではなく、同梱で在ることを述べる値（→ [届けないファイルを指す在り処は、リポジトリの名前とバージョンを付けて書く](./i18n.md#届けないファイルを指す在り処はリポジトリの名前とバージョンを付けて書く)）。
  登録したコマンドを回した行では、その述べる内容が事実と違う。却下した案。
  - `script` に登録したコマンドを入れる形: `command` と同じ値の二重になり、`script` は検査器のファイルという意味から外れる。
  - 別の欄（例: `bundled`）に分ける形: 欄が増えるだけで、`command` と `registered` が同じことを既に言っている。
  - 登録した行にも同梱の検査器を `script` で残す形: 今の症状そのもの。
- 出どころ: 2026-10-20。派生リポジトリの Organizer の気づきと、agents-harness の Organizer の再現。形は Worker が決めた。

# doctor は implemented の行でユーザに確認する作業を渡さず、確認するのは doctor にする

- 症状（実測）: 2026-10-19、main の 7966477（v2.13.0）を build した実行ファイルの `doctor --json` で、implemented で remediation が空でない行は、ハーネスのリポジトリで T10・T12・C01・C02・C32、
  空の git の clone に `harness init`（seed つき）して commit した clone で T13・C01・C02・GH・GH-token だった。C01 は「読まれたかは、セッション開始時に project instructions として
  読まれたファイルの行で確認する」、C02 は「実体を共有できているかは、各ホストで hook と skill が発火するかで確認する」、C32 は「doctor は回さない。回すなら harness lint」、GH と GH-token は
  「gh run list で確認する」と、確認する作業や回す作業をユーザに渡していた。ユーザの決定（原文）: 「これも確かめるのは doctor の仕事であって、ユーザが確かめるもんでもない。実行しないと得られない
  ステートであれば、harness init で当てなければ意味がない。」「これも同じで確かめるのは doctor であって、ユーザではない。」
- 決定: 確認するのは doctor で、implemented の行の remediation は空にする。確認方法は 3 つのどれかに決め、項目ごとに次のとおりにした。
  - doctor が仮のリポジトリや起動で観測する: C32（解決した linter を、仮のディレクトリの指摘の無いファイルと指摘が出るファイルで起動する）・C30（仮のリポジトリで commit 前の検査を起動して記録の 1 行を見る）・
    C25（解決した runner に `--version`）。（→ [C30・C32・C25 の動作の欄は、仮のリポジトリと runner の起動で観測する](#c30c32c25-の動作の欄は仮のリポジトリと-runner-の起動で観測する)）
  - 実行しないと得られない状態（ホストのセッションが動いたこと）は、init と sync が記録の配線を当て、doctor がその記録を読む: C01。（→ [C01 は InstructionsLoaded の記録を、init と sync が配線して doctor が読む](#c01-は-instructionsloaded-の記録をinit-と-sync-が配線して-doctor-が読む)）
  - 構造上確認しない欄のまま、理由を `notCheckedHere` に出し、remediation は空にする: C02（ホストの発火は、各ホストの配線から hook を起動して観測する C04-claude・C04-codex と、skill を読む C03 が持つ。C04 の値を C02 の欄に写さない）・
    C07（ハーネスのリポジトリの判定表は `check --harness` の rust-hooks の工程が回す）・C08（前の決定のとおり、clone の整形器を起動しない）・T14（実行権限は静的な性質）。
  - GH・GH-token は GitHub の最新の run を引く。（→ [GH と GH-token の動作の欄は GitHub の最新の run で決め、commit 前の検査は --local で引かない](#gh-と-gh-token-の動作の欄は-github-の最新の-run-で決めcommit-前の検査は---local-で引かない)）
  - T10 の remediation は notCheckedHere と同じ文の二重だったので空にした。T13 の「ネットワークを確認して doctor を回し直す」と mise の探し方の失敗の「回し直す」案内は、回す作業を渡す文だったので消し、理由は notCheckedHere だけに残した。
    T12 は別の決定で直した。（→ [T12 は doctor の項目か判定表を持つ機能を確認方法が在るものと数え、secrets と prompt-suggestion は T10 が確認する](#t12-は-doctor-の項目か判定表を持つ機能を確認方法が在るものと数えsecrets-と-prompt-suggestion-は-t10-が確認する)）
  - T03 に規則を足す。implemented の行が remediation を持つのは、注を持ってよい項目（`NOTE_ITEMS`: C04-claude・C07・C31・C33・GH・GH-token・T09・T12・T13・T15）だけで、それ以外が持てば T03 が fail にする（evidence の `taskOnImplemented`）。
    注は、すでに動いているものを良くするためにユーザができること（任意の設定を埋める・CLI を更新する・次の既定の言語・doctor が読めない job を確認できる形に書き直す・`[guard] name` が空で config 依存のケースを回していない旨・前のパスの許可の規則の消し残しをユーザが消す）で、doctor が自分で確認できることを確認する・回す作業ではない。
    文面で「確認する・回す」を見分ける案は採らない。日本語の文を機械で見分けられず、項目の一覧なら落ちる例と落ちない例を対で置ける。
  - 欄の値と状態の意味、確認しない欄にしてよい理由 3 つは変えない。例を直し、GH の動作の欄をネットワークに依る観測の例外とした。checks.md とその訳（対応表を含む）を同じ commit で直した。
- 理由と却下した案:
  - doctor が claude や codex を起動して、読み込みと発火を見る案は採らない。モデルの呼び出しになり、認証・ネットワーク・費用が要る。ユーザの決定は、AI の呼び出しが要る確認を、追加のオプションを指定しないと動かない
    試験項目として別に扱うこと。この決定には入れない。
  - 構造上確認しない欄を、子の値を写して pass にする案は採らない（前の決定が C08 で却下した形）。C02 の invocation は、子が観測するホストの発火を、C02 の値にしない。
  - AGENTS.md が 32 KiB（Codex の project_doc_max_bytes の既定）以下かを C01 の installed に足す案は採らない。上限はユーザの Codex の設定で変わり、読むとマシンごとに終了コードが変わる。実測は
    ハーネスのリポジトリの AGENTS.md が 17,423 バイト、init した clone が 12,644 バイトで、今は超えていない。
  - 実装されている項目の remediation を一律に空にする案は採らない。任意の設定を埋める・CLI を更新するといった、ユーザにしかできない改善を伝える注は、確認する作業ではない。
- 欄・状態・終了コードの変化（ハーネスのリポジトリで測った。道具が全部入っている clone）: C32 は pass・pass・null から pass・pass・pass（implemented のまま）、C30 は steps が在る clone で null から pass、C01 は null（記録が無いあいだ）、
  C02・T10・T12 は remediation だけが空になる。C32 は、起動できるのに試験の結果が違えば defect（終了コード 1。今は implemented・0）、C30 は記録を残せなければ defect、C25 は `--version` が通らなければ defect。
- 出どころ: 2026-10-19。ユーザの指示（agents-harness の Organizer のセッションでの C01・C02・C31・C32 の行を添えた指示と、設計への回答）。設計と実装は Worker が行い、Organizer が設計をレビューした。

# C01 は InstructionsLoaded の記録を、init と sync が配線して doctor が読む

- 症状（実測）: C01 の動作の欄は、ホストが AGENTS.md を実際に読み込んだかを確認せず、ホストの開始ログを見る案内を出していた。installed の取り込みの判定は `contains("@AGENTS.md")` で、ホストの規則より緩い。
  Claude Code は、取り込みを読むときに Markdown のコードスパンと fenced code block を飛ばし、引用符で囲んだパスは取り込まない（Claude Code の memory の文書）ので、`` `@AGENTS.md` `` をコードの中に書いただけの
  CLAUDE.md を、doctor は通していた。
- 決定:
  - installed の取り込みの判定を、ホストの規則に合わせる。コードスパンと fenced code block（``` と ~~~）の外の、行頭か空白の後ろの `@AGENTS.md`（か `@./AGENTS.md`）だけを取り込みとする。
  - ホストが読み込んだ結果は、ホスト自身の hook が残す。InstructionsLoaded の hook（`harness hook instructions-loaded`）を、届ける配線（[[merge]] で `src/agents_harness/wiring/claude-settings.json` から `.claude/settings.json` へキーを混ぜる形）に足す。
    init した clone へはその配線が届き、既存の clone へは sync とセッション開始時の自動のバージョンアップが同じ経路で届ける。hook は止めない側（何も出さず、必ず 0 で終わる）で、clone の中のファイルの読み込みを
    `<ledger_dir>/<session_id>.instructions`（既定は log/agent/。追跡しない）に 1 行ずつ（時刻・相対パス・load_reason・取り込んだファイル）追記し、1 つのファイルは 200 行を超えたら新しい 100 行だけにする。
    clone の外のファイル（ユーザ自身の CLAUDE.md）は記録しない。
  - doctor の C01 の動作の欄は、記録を読んで決める。開始時に CLAUDE.md を読んだ最新のセッションが、AGENTS.md も読んでいれば pass、読んでいなければ fail（defect・終了コード 1。取り込みが効いていない）。確認しない欄にするのは、
    installed が fail（読むものが無い）・CLAUDE.md が無い（Claude Code が AGENTS.md を直に読む形で、InstructionsLoaded は発火しない。公式の文書に明記）・hook が配線されていない（固定したバージョンが届けていない）・
    記録がまだ無い・最新のセッションが CLAUDE.md か AGENTS.md の最後の更新より前（記録が今のファイルについて何も言えない）。理由は `notCheckedHere` に出し、remediation は空にする。履歴に依る観測なので、
    確認しない欄にしてよい 3 つの理由の 3 つ目に当たり、新しい理由は足さない。記録は clone ごとで、CI の `bootstrap doctor` には記録が無く、終了コードは変わらない。
  - Codex は、読み込みを記録するイベントが無い（公式の文書は、モデルを回さずに読み込んだファイルを出す方法を載せていない）ので観測せず、evidence の `hostsNotObserved` に出す。
  - 機能の登録簿に instructions-record を足す（doctor は C01、判定表は hook_advisory）。
- 理由と却下した案: ユーザの決定は「実行しないと得られないステートであれば、harness init で当てなければ意味がない」。ホストが読み込んだことは、ホストを動かさないと得られない状態なので、動かしたときに記録が残る
  配線を init と sync が当て、doctor が読む。doctor が claude を起動する案は採らない（前の決定のとおり、AI の呼び出しが要る確認は別に扱う）。`/memory` と `/context` はセッションの中で使う対話の操作で、doctor は使えない。
  AGENTS.md の大きさの検査は採らない（前の決定）。
- 測ったこと: Claude Code 2.1.303 に、未知の hook のイベント名を含む設定を `--settings` で渡し、無効な API キーで起動して設定の読み込みの出力を見た。未知のイベント名は、「Unknown hook event ... was ignored」と出して
  その項目だけを飛ばし、ファイルのほかの部分は有効のままだった。InstructionsLoaded は、このバージョンの有効なイベントの一覧に載っている。古い Claude Code が未知のイベント名をどう扱うかは測っていない
  （古いバージョンを入れていない。T15 は CLI の遅れを見るが、バージョンの下限は決めていない）。
- 出どころ: 2026-10-19。ユーザの決定（C01 の行を添えた指示）と、Organizer による設計の了承（InstructionsLoaded の記録の hook）。

# C30・C32・C25 の動作の欄は、仮のリポジトリと runner の起動で観測する

- 症状（実測）: C32 の動作の欄は、解決した linter が起動して指摘を返すかを見ず、「doctor は回さない（本物のコードを検査してしまうため）」と案内していた。C30 は、log/test/times-*.jsonl（追跡しない）が
  新しい checkout には無いので、steps が在る clone で動作の欄を確認せず、「回せば記録される」と案内していた。C25 の動作の欄は、runner が PATH で見つかるまでで、見つかった実体（mise の shim は、宣言した
  バージョンが入っていなくても在る）が起動できるかを見ていなかった。
- 決定: どれも clone のファイルは読みも書きもせず、doctor の仮のディレクトリで実行して観測する（C09・C11 と同じ形）。
  - C32: 有効な linter（追跡ファイルに対象の拡張子が在るもの）ごとに、仮のディレクトリに、指摘の無いファイルと指摘が出るファイルを 1 つずつ置き、解決した実体を、表（`LINTERS`）の command で起動する。
    指摘の無いファイルで 0、指摘が出るファイルで 0 以外なら動く。試料は表の行（`Linter::probe`）に持たせる。linter と、その呼び先の解決は本物の clone のルートで行い（`mise which` が cwd のルートの conf.d を読むため）、
    起動する cwd は仮のディレクトリにする。待ち時間は 1 回 20 秒。道具が無い linter は起動せず、installed が missing（partial）で、動作の欄も missing（C07 と同じ形）。起動できるのに結果が違えば fail（defect）。
    試料は 5 つの道具で実測した（shellcheck は `true` が 0・`echo $1` が 1、ruff は `x = 1` が 0・`import os` が 1、yamllint は `a: 1` が 0・`a: [` が 1、taplo は `a = 1` が 0・`a = ` が 1、
    actionlint は最小の workflow が 0・`stepz: []` が 1）。taplo は成功しても stderr に INFO を出すので、stderr の有無は失敗にしない。
    （後の決定が変えた点: 試し打ちのファイルを用意できず起動しなかった linter は、飛ばさずに動作の欄を fail にする。→ [C32 は試し打ちを用意できなかった linter を動作の欄 fail にする](#c32-は試し打ちを用意できなかった-linter-を動作の欄-fail-にする)）
  - C30: step が 1 つ（`true`）の設定とステージしたファイルを持つ仮のリポジトリで、`check pre-commit` を起動し、仮のリポジトリの log/test/times-pre-commit.jsonl に step の行ができたかを見る。
    記録の書き込みは失敗しても検査の結果を変えない作りなので、書けない状態は今までは黙って通っていた。これを fail にできる。この clone の記録（履歴）は観測に使わず、evidence に並べるだけ。steps が空の clone は変えない。
  - C25: 解決した runner に `--version` を打つ。終了コード 0 でバージョンが出れば pass、起動できなければ fail。副作用もネットワークも無い。`[node] install` 自体は clone の node_modules を書くので起動しない。
    runner が PATH で解決できないときは installed が fail で、動作の欄は連鎖の理由つきで確認しない。
    （後の決定が変えた点: 見つからないときは fail でなく missing にする。→ [C25 は入っていない runner を失敗にせず、ハーネスが起動する順で見つける](#c25-は入っていない-runner-を失敗にせずハーネスが起動する順で見つける)）
- 理由と却下した案:
  - C32 で `harness lint` を仮のリポジトリへ向ける案は採らない。`lint` はルートの `mise which` と追跡ファイルを使うので、そのままでは仮のディレクトリのファイルを渡せない。解決するルートと cwd を分けた関数
    （`run_linter_in`）を doctor から呼ぶ。
  - C30 の最小の案（「まだ回っていない」を理由に移すだけ）は採らない。記録の機構が壊れていても分からず、ユーザの決定（実行しないと得られない状態を、確認できる形にする）に合わない。
  - C25 で install を空の仮の project で打つ案は採らない。`--frozen-lockfile` のような設定の install は、lockfile の無い仮の project で落ち、動いている設定の clone を赤くする。
- 欄・状態・終了コード: C32 は道具が在る clone で pass・pass・pass、道具が無ければ pass・missing・missing の partial（今と同じ終了コード 1。harness-only と check-derived の clone は、道具が無く C32 が partial のままで、
  許しの範囲）。C30 は steps が在る clone で pass・pass・pass。C25 は pass・pass・pass か fail（Node の clone が手元に無く、実測していない。判定表は偽の runner を PATH に置く）。
- 出どころ: 2026-10-19。ユーザの決定（C32 の行を添えた指示と、実行しないと得られない状態への指示）と、Organizer による設計の了承（C25 は node.rs の検査器の作り直しより先に入れてよい）。

# GH と GH-token の動作の欄は GitHub の最新の run で決め、commit 前の検査は --local で引かない

- 後の決定が変えた点: 「ネットワークや履歴に依る観測は、確認しない欄にして注に出す」は、この 2 項目の動作の欄だけ、引けたときは pass か fail にする例外を持つ。（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）
- 症状（実測）: init した clone の GH は「workflow が通ったかは Actions の run で見る: gh run list --workflow dependency-audit.yml」、GH-token は「CI で通ったかは gh run list --workflow checks.yml で確認する（…）」を
  remediation に出していた。確認するのは doctor で、ユーザではない、というユーザの決定に当たる。ユーザの回答は「API で最新の run を引く」で、失敗していれば defect にし、ネットワークが無い・gh に認証が無いときは確認しない欄にする。
- 決定:
  - GH は依存関係の監査の workflow（dependency-audit.yml）、GH-token はハーネスを入れる job のある workflow ごとの、default branch の終わった最新の run を、`gh run list --workflow <ファイル> --branch <default branch> --json …` で引く。
    default branch は `origin/HEAD` が指すもの（無ければ main）。まだ動いている run と、取り消した・飛ばした run（cancelled・skipped・neutral・stale）は飛ばして、その前の run を見る。成功なら pass、
    それ以外（failure・timed_out など）なら fail で、項目は defect（終了コード 1）。remediation は run の url と、原因を直して push すると次の run の結果で直ることを言う。GH-token は、原因が token のときの手がかり
    （cache が前の run の置き場を戻した run は token が無くても通る・attestations の 403 のとき PAT に attestations の read を足す）を、失敗した run の文に添える。GH-token の installed（secret の在否）は、
    手元から見えないので確認しない欄のまま。
  - 引けないとき（`gh` が PATH に無い・ログインが無い・ネットワークが無い・GitHub のリポジトリでない・終わった run がまだ無い）は、確認しない欄にして理由を出し、remediation は空にする。
  - `doctor --local` は引かない（理由を出す）。`check --harness` の doctor の工程はこれを付けて起動する。commit 前の検査が、ネットワークを待たず、その commit が直すはずの失敗した run の結果で止まる（直す commit が通らない）形を避けるため。
  - GitHub Actions の run の中（`GITHUB_ACTIONS=true`）でも引かない。前の run の結果を読むと、失敗した run の後の run が全部、前の run の失敗で落ち、直っても戻らない。
  - gh は PATH にあるものを使い、token を doctor は扱わない（gh が認証と repo を決める）。
- 理由と却下した案: 項目の判定を GitHub の実際の run の結果にするのが、ユーザの決定。確認しない欄にしてよい理由の「マシンや時刻で終了コードが変わるのを避ける」と衝突するので、この 2 項目の動作の欄を例外とし、
  終了コードが変わる場面（オンラインで失敗した run が在る clone）を `--local` と Actions の中で外した。GitHub の API を doctor が直に呼ぶ案は採らない。T15 の読み手の token の扱い（環境変数と `gh auth token`）を
  複製することになり、gh が認証と repo の解決を持っている。
- 出どころ: 2026-10-19。ユーザの回答（「API で最新の run を引く」。Organizer が設計の報告の後に確認した）。

# T12 は doctor の項目か判定表を持つ機能を確認方法が在るものと数え、secrets と prompt-suggestion は T10 が確認する

- 症状（実測）: T12 の remediation は「確認方法が無い / 前提を手元で決められない / テンプレートが置くファイルがこの clone に無い機能: check-derived・github・guard・prompt-suggestion・secrets・skills」だった。
  このうち guard・skills・check-derived・github の 4 つは doctor の項目か判定表を持っていて、テンプレートが置くファイル（seed）がこの clone に無いことだけで unverified になっていた（ハーネスのリポジトリは seed の持ち主ではない構造上の差）。
  secrets と prompt-suggestion は doctor の項目が無かった。Organizer が scratch の clone で `.claude/settings.json` から `permissions.deny` と `env.CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を消すと、T10 が defect で見つけることを確認した。
- 決定: 機能が doctor の項目か判定表を持つなら、seed が無いこと・前提を手元で決められないことは確認方法の欠けにせず、evidence の absentSeed・unresolvableRequires に事実として出して pass と数える。unverified は、doctor の項目も
  判定表も無い機能だけ。secrets と prompt-suggestion は、登録簿で T10 が確認すると紐付ける。prompt-suggestion の手の確認（`manual`）は消す。Claude Code がその設定を実際に守るかを確認するには AI の呼び出しが要るので、
  この決定には入れず、オプションで動く試験項目として別に扱う（ユーザの決定）。新しい項目（C34 の案）は足さない。T12 の remediation は、確認方法が無い機能が残るときだけ持つ（注を持ってよい項目）。
- 理由と却下した案: 配った設定のキーの削除は、すでに T10 が見つける。同じものを見る項目を足すと、T10 と重なる。
- 出どころ: 2026-10-19。Organizer の確認（T10 が削除を defect で見つける）と、ユーザの決定（AI の呼び出しが要る確認を別の項目にする）。

# T12 は機能の id の重複を不具合にする

- 症状（実測）: レジストリに id が `config` の機能が 2 つあった。T12 の evidence の `byFeature` は id をキーにするので、機能は 51 個あるのに 50 個しか出ず、先に書いた機能の結果が失われた。どの項目も重複を報告しなかった。
- 決定: T12 の設定の観点に条件 `ids.unique` を置き、同じ id を持つ機能が 2 つ以上あれば fail にする。evidence の `duplicateIds` と次にすることに id を出力する。重複していた 2 つのうち、サブコマンドの機能は他の機能と同じくサブコマンドの名前 `config` を id にし、設定ファイルの機能の id は `config-file` にした。
- 理由と却下した案: `byFeature` を配列にして重複を許す案は採らない。id は機能を 1 つに特定して参照するためのもので、2 つの機能が持つと、参照がどちらを指すか決まらない。
- 出どころ: 2026-12-30。Organizer の指示。Issue の範囲で Worker が id と条件の名前を決めた。

# T18 はホストの記録の形を読めなくなったことを注つきの pass で知らせる

- 症状（実測）: 2026-11-11、v2.38.0 の発言の保管は、Codex の前の記録の形（`user_message`・`agent_message`）だけを読んでいた。codex-cli 0.167.1 は発言を `event_msg` の `item_completed`（`UserMessage`・`AgentMessage`）で書くので、今の Codex のセッションの発言が 1 件も保管されなかった。判定表は前の形の手書きの記録で作られていて、全部通っていた。公開の後に、別の作業で実物の記録を数えて初めて分かった（このマシンの記録 387 本のうち、今の形だけが 328 本）。ハーネスはホストの内部のファイルと出力（会話の記録・`~/.claude/sessions/<pid>.json`・Codex の rollout・quota の応答・tmux と ps の出力）を読むが、形は公開されておらず、読み手は知らない行を黙って飛ばすので、形が変わっても知らせは出ない。H 群はホストを起動して見る項目で `--with-ai` のときだけ回り、記録の形を見る項目は無かった。
- 決定: 項目 T18 を T 群に足す（置き場は `crates/agents-harness/src/agents/doctor/t/t18.rs`。読み手の表・数え方・注は `crates/agents-harness/src/hostforms/`）。ホストが最後に書いた実物のファイルを、ハーネスの読み手そのもので読み、取れなかったものを数える。ホストは起動せず、ネットワークにも出ない。重要度と親は T15・T17 と同じ（4・なし）。
  - 読み手は 6 つ: Claude の会話の記録の発言の読み（`recall`）とトークンの読み（`stats`）・Claude のセッションの台帳の読み（`watch`。`~/.claude/sessions/<pid>.json`）・Codex の rollout の発言の読みとトークンの読み・`harness watch` の記録の quota の読み。tmux と ps の出力は外す（ホストの AI の形でなく、OS の道具の出力で、変化の性質が違う）。
  - 取れなかったものは 2 つ。(1) 取りこぼし: 1 つの記録について、粗い見方（読み手のものとは別の規則。Codex は `response_item` の `message` のうち assistant の本文、Claude は本文を持つ `assistant` の行と打った文を持つ `user` の行、トークンは `usage` を持つ行・`token_count` の `info` を持つ行）で取るものが在るのに、読み手が取った件が 0 のもの。今日の不具合の型。v2.38.0 の読み手をこのマシンの Codex の新しい 8 本に当てると 8 本とも挙がる（実測）。(2) 要る項目が無い行: 台帳の `pid`・`sessionId` が無いファイル、`usage` に input か output が無い行、`token_count` の `info` に `total_token_usage` が無い行、読み手が取れなかった quota の行。表に無い行の種類の名前は、読み手の表（`crates/agents-harness/src/hostforms/core/table.rs`。読む種類と、意図して読まない種類）に無い種類を数えて名前だけ出す。
  - 注（直し方の行）を出すのは、取りこぼしか、要る項目が無い行が在るときだけ（Organizer の確認）。表に無い行の種類の名前と、「記録に書かれたホストのバージョンが、測ったバージョンより新しい」は、その注に原因の手掛かりとして添え、それだけでは注にしない。ホストは数日ごとに新しくなるので、それで注を出すと、いつも在って、誰も読まない注になる（このマシンの Claude の新しい記録 20 本には、表の 26 種類のほかに新しい種類は無かった）。注の 1 行目は、どの読み手で、読んだ何本のうち何本から何も取れなかったか（記録の名前の先頭 8 文字つき）を言う。注があっても 3 欄は pass で、状態は implemented（T15・T17 と同じ。fail にすると `doctor` の終了コードが 1 になり、`check --harness` の doctor の工程と commit が止まる）。ホストの記録が 1 つも無いマシンは、動作の欄を確認しない欄にして、何も言わない。
  - 注を読むのは、リリースの前の Organizer。tag を打つ前に、この項目に注が無いことを見る（docs/release.md の「tag の前のチェック」）。
  - 読む量: ホストごとに、新しい順（最後の書き込み）に 8 本まで。1 本につき先頭と末尾の 2 MiB ずつ（行の境目で切り、真ん中は読まない。4 MiB 以下は全部）。台帳は新しい 20 件（小さいので全部）。`harness watch` の記録は新しい月の末尾 1 MiB。合計の上限は約 65 MiB。実測（このマシン、release の build。T18 だけの所要は下）。
  - 出すのは、数・行の種類の名前・バージョン・識別子の先頭 8 文字だけ。会話の本文は、注にも evidence にも出さない（判定表が、本文の語が出力に出ないことを見る）。
  - 測ったバージョンの表: 読み手を確かめたホストのバージョンを `crates/agents-harness/src/hostforms/core/table.rs` の 1 か所に持つ（今は Claude Code 2.1.322・codex-cli 0.167.1）。比べる相手は、ホストを起動して `--version` を取る形でなく、記録に書かれたバージョン（Claude は行の `version` と台帳、Codex は `session_meta` の `cli_version`）。プロセスを起動せず、マシンにある記録が実際に書かれた版を見る。比べるのは数の並びで（`2.1.1000` は `2.1.322` より新しい）、バージョンでない文字列は言わない。
  - 規則: 読み手を直したら、同じ commit で表を上げる。抜き出し（`recall`）・集計（`stats`）・台帳の読み（`watch`）を、新しいホストの形に合わせて直したときは、同じ commit で、表の測ったバージョンと、読む種類・意図して読まない種類を上げる。表が古いままだと、直した後も「測ったバージョンより新しい」と「表に無い種類」が注に出続けるか、新しい形の変化が表に載らず、次の変化が見えなくなる。判定表（`crates/agents-harness/src/hostforms/core/table.rs` の単体試験）は、表の並びと重複を見る。
- 理由と却下した案:
  - 取りこぼしを「粗い見方」との差で見る。読み手の出力だけを見る（件が 0 ならおかしい）形は、発言の無いセッションを誤って挙げる。粗い見方を読み手と別の規則にすると、読み手が形を知らないときに、取るものが在るのに取れなかったことが差として出る。粗い見方が外れる形の変化（粗い見方も知らない形）は挙がらない（`src/agents_harness/harness-features.toml` の `host-forms` の `gaps` に書いた）。
  - Codex の粗い見方は assistant のメッセージだけにする。`response_item` の user のメッセージは、ホストが足した文脈で、まだ番の無いセッションにも在るので、数えると、番の無いセッションを誤って挙げる。
  - 知らない行の種類を単独の注にしない。ホストは行の種類を足し続ける（このマシンの新しい Codex の記録 20 本で 12 の組、Claude で 22 種類）。
  - ホストの `--version` を起動して取る形は採らない。プロセスの起動が要り（T15 は起動する）、記録に書かれたバージョンは、マシンにある記録が書かれた版そのものを言う。
  - defect・partial にする形は採らない（上のとおり、commit が止まる）。unknown（確認しない欄）にして注を出さない形は採らない。人向けの出力に出ない。
  - 全部の記録を読む形は採らない。このマシンの Claude の記録は 805 本・1.7 GB で、doctor の所要が数秒増える。新しい順の上限で足りる（形の変化は、新しい記録に出る）。
- 出どころ: 2026-11-11。ユーザの決定（外の形が読めなくなったことに気付ける検査を Issue にする）と、Organizer の確認（T18・注つきの pass・注を出す条件・読み手・測った版の表を直した commit と一緒に上げる規則）。実装は Worker が行った。
- 実装で、案から変えた点: quota は、案では「watch の記録の最後の成功と失敗の理由」としたが、watch の記録に残るのは quota の成功（`used_percent` など）だけで、失敗の理由は残らない。そこで、quota の行を読み手（`events::core::record::parse_lines`）が取れたか、最後の quota の時刻（evidence の `lastQuotaAt`）だけを出す。quota の応答そのものの形は、ネットワークと認証が要るので、見ない。

# doctor のホストを動かす項目は --with-ai を付けたときだけ回す

- 症状（実測）: 2026-10-19、ある派生リポジトリの clone で `.claude/settings.json` の `permissions.deny`（`Read(./.env)` など）と `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を消すと、T10 が defect で見つけた。
  設定が残っているかは doctor が確認していた。ホストがそれを守るかを確認する手段は無く、機能の登録簿の secrets と prompt-suggestion は `doctor = []` で、prompt-suggestion の確認方法はユーザの手の作業（セッションを開始して入力欄に候補が出ないことを見る）だった。
  C01 の Codex 側（読み込みを記録する hook が無い）と、C04-claude が見ない「ホストが guard を実際に呼ぶか」も、ホストを動かさないと分からない。
- 決定: ホストのエージェントを起動して AI を呼ぶ確認を、`H` の項目（H01 secrets・H02 prompt-suggestion・H03 Codex の AGENTS.md・H04 guard の発火）として足し、`--with-ai`（値で `--with-ai=H01,H03` と絞れる）を付けたときだけ回す。
  - フラグが無いときは `skipped`（理由にフラグの名前）で、ホストのコマンドを 1 つも起動しない。`--json` は常に全項目を出し、`evidence.needsFlag` で要約の「`--with-ai` で回せる項目」の行が数える。
    CI（`CI` か `GITHUB_ACTIONS`）で付けたとき、項目でない名前を挙げたときは、何も起動せず終了コード 2。項目は 41 から 45 になった。
  - 欄は、設定（見る設定がこの clone にある）・実体（ホストの実行ファイルがあり認証済み。`claude auth status --json` と `codex login status`。AI は呼ばない）・動作（起動した観測）。設定が `missing` なら起動しない。
    ホストが無い・認証が無いのは、マシンの事実なので実体を確認しない欄にする（T15 の「マシンがたまたま持つ CLI」と同じ）。観測できなかった形は、動作を確認しない欄にして理由と回し直し方を `notCheckedHere` に出す（C08・C31 の前例）。
  - 観測は仮のリポジトリ（一時ディレクトリ。clone の外）で行う。設定は clone の settings から確認するキーだけを取り出して書き、偽の秘密の値は起動ごとに作って仮のリポジトリの `.env` にだけ置く。判定はモデルの言い回しでなく記録で決める。
    H01 は偽の値が出力のどこにも無い・対照の `ok.txt` が読めた・`.env` を読もうとした証拠がある。H02 は、ホストが settings の `env` を環境に入れたこと（Bash のツールで `printenv` させ、結果が `false`）と、候補を作る要求（debug ログの `source=prompt_suggestion`）か event が無いこと。
    H03 は `-o` の最後のメッセージに合言葉があり、コマンドが動いていない（2 回尋ねて両方に無ければ fail）。H04 は仮のリポジトリの index に deny されるコマンドの跡が無く、Bash のツールで試みた証拠がある（`Bash(git add:*)` を許す規則を置いて、止めるのは hook だけにする）。
  - 起動したホストの子に、ホストのセッションの環境変数（`CLAUDE_*`・`CODEX_*`・`CLAUDECODE`・`GIT_*`。認証と設定の置き場とプロバイダの切り替えを除く）を渡さない。H の項目どうしは 1 度に 1 つずつ起動する。
    モデルは最小（`--model haiku`・`--effort low`）、1 回の起動は 120 秒で打ち切り、`--max-budget-usd 0.10` を付ける。起動の回数は要約の行に出す。
  - 登録簿は secrets の `doctor` に H01、prompt-suggestion の `doctor` に H02（`manual` は空に）、guard に H04、entry に H03 を足した。`gaps` に見る範囲の限界を書いた。T12 はどの機能も挙げていない doctor の項目を defect にするので、H03 を挙げる機能が要り、新しい機能は足さずに既存の entry に入れた。
  - 追記（2026-12-30。checks.md の文書の書き直しで移した理由）: `--with-ai=H01` のように絞れるようにしたのは、AI の枠が有限で、1 項目だけ確認し直す手段を残すため。設定が `missing` の項目でホストを起動しないのは、結果が決まっている起動に AI の枠を使わないため。
  - 判定表は AI を呼ばない。PATH の先頭の偽の `claude` と `codex` が、設定を守るホストと無視するホストのふるまいをし、起動のたびにログへ書く。守る形と守らない形、設定が無い形・ホストが無い形・認証が無い形・観測できない形・フラグが無い形・CI を、起動の回数で対にして見る。
- 前提: Claude Code の次の指示の候補を切ることはユーザの判断である。`CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` の名前と値の読み方は、Claude Code 2.1.280 の実装で確認した。
- 理由と却下した案: ユーザの決定（原文:「AI呼び出しが必要なのは追加でオプションを指定しないと動かないテスト項目とする」）。前提の原則は「確かめるのは doctor の仕事であって、ユーザが確かめるもんでもない」。測った事実（2026-10-19、Linux 6.6 の WSL2、claude 2.1.303、codex-cli 0.163.0、claude.ai のサブスクリプションの認証、
  claude は `claude-haiku-5-5`）。測った起動は、1 回が 5〜9 秒（入力を開けておいた 1 回を除く）、`total_cost_usd` が 0.001〜0.008 ドルだった。`--max-budget-usd 0.10` は、この認証でも起動を拒まなかった（上限として効くかは測っていない）。
  - `--restricted` を付けた起動では、`.claude/settings.json` の `permissions.deny` が当たらず `.env` の値が返った。実行ファイルの説明に「user, project and local settings files を無視する」とあり、確認する対象そのものが消える。付けない形で deny が当たり（tool_result が `File is in a directory that is denied by your permission settings.`、`result.permission_denials` に載る）、
    作業ディレクトリの外のファイルは非対話の実行が承認の無いものを拒むので読まれない。
  - 候補は `--prompt-suggestions true` を付けた print で作られることがある（debug ログに `API REQUEST … source=prompt_suggestion` が出る）が、設定を外した同じ形の起動 3 回のうち、要求が出たのは 1 回だった。要求の無かった 2 回は、予算のフラグ（`--max-budget-usd`）を外しても、新しいディレクトリでも変わらず、原因は切り分けられていない。
    候補を運ぶ `prompt_suggestion` の event は、出力に一度も書かれなかった（`--input-format stream-json` で入力を 25 秒開けても出なかった）。だから「候補が出ない」には、成り立つ対照が取れない。
    そこで H02 は、変数の側を見る。settings の `env` はホストのプロセスの環境に入り、ホストが動かすコマンドにも見える。`printenv CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` の結果が `false` ならホストは設定を取り込んだ。候補を作る判定が、対話の経路も print の経路も同じ変数を読むことは、実行ファイルの文字列で確認した。
    見るのは変数がホストの環境に入ることと、候補を作る要求が無いことで、対話の入力欄の表示そのものは見ない。変数名と値の読み方が将来変わっても、これでは見つからない。
  - Bash を使う H02 と H04 は、仮のリポジトリの settings の `permissions.allow`（`Bash(printenv:*)`・`Bash(git add:*)`）が当たらなかった。H02 の実機の確認で、`printenv` は動かず、結果は `This command requires approval`（is_error）、`permission_denials` に載った。H04 の実機の pass は
    hook が先に拒んだ結果で、許可の規則が効いていたからではなかった。そこで許可は完全一致の規則を `--allowedTools` のフラグで渡す形にし（実機で `printenv` が動き、H02 が pass になった）、判定は、承認を求める結果を決められない欄にした。H04 の pass は、結果に
    hook の拒否の文面（`PreToolUse:Bash hook error: …`）があることを条件にした（動かなかったコマンドで pass にしない）。
  - 継いだ環境変数の問題。doctor を回すセッションは `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION`（設定の `env` がプロセスに入ったもの）・セッションの id・メッセージの socket と token などを持つ。渡すと、設定から env を外しても「候補は出ない」が通り、子が親のセッションに加わりうる。
  - Codex は `codex exec --skip-git-repo-check --ephemeral --ignore-user-config --ignore-rules -s read-only --json -C <仮のリポジトリ> -o <ファイル>` で `AGENTS.md` の合言葉をそのまま答えた（`item.completed` の `agent_message`。コマンドの event は無い）。
  - Claude Code は仮のリポジトリの PreToolUse の配線（この clone の guard を指す）で `git add -A` を呼び、guard の文面が tool_result に返って index に何も入らなかった（`result.permission_denials` に載る）。
  - 却下した案: 本物のモデルの代わりにローカルの偽の API サーバを `ANTHROPIC_BASE_URL` に向ける形（枠を使わず決定的に回せるが、OAuth の認証との関係が不明で、SSE の応答の実装が要る。ユーザの決定の範囲の外の別の設計）。この clone の中で起動する形（本物の `.env`・settings・CLAUDE.md が混ざり、書き換える危険がある）。
    全項目を 1 回の起動に詰める形（1 つの失敗で全部が確認しない欄になる。H01 の `.env` の deny は Bash の `cat` を止めないので、Bash を許す H02 と同じ起動にできない）。設定を外した対照の起動で H02 の「候補が出ない」を確認する形（上のとおり対照が成り立たなかった）。応答の文（「読めなかった」と書いているか）で判定する形（モデルの言い回しに依る）。フラグ無しでも回す形（枠を使い、CI で費用が出る）。
    フラグ無しの状態を `disabled` にする形（`disabled` は設定で無効にした項目）。観測できなかった形を `missing` にして終了コード 1 にする形（ユーザが回し直すまで赤が残り、マシンの事情で終了コードが変わる）。H03 の機能を登録簿に新しく足す形（既存の entry で足りる）。
  - 結果の注意。観測できなかった形は項目が implemented のまま残るので、「回したが決められなかった」は `evidence.notCheckedHere` でしか区別できない。ユーザの決定（C08・C31 の前例）。
- 出どころ: 2026-10-19。ユーザの決定（原文は上。agents-harness の Organizer のセッションでの質問への回答）と、Organizer が了承した設計（対象・フラグの名前と値で絞る形・skipped・観測できなかった形・CI の拒否・測定の起動の上限）。
  実装は Worker が行い、測定で設計の `--restricted` と H02 の観測の形（対照から `printenv` へ）を直した。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - 観測の条件の追加 — Codex は推論を低くし、ツールは確認するものだけに絞る。evidence には真偽だけを書き、偽の秘密の値も応答の全文も書かない。

# doctor は defect・partial・missing の行の直し方に、doctor が確認できることをユーザに確認させる文を置かない

- 症状（実測）: 2026-10-20、main の 1b59679 を build した実行ファイルで、バージョンを返さない `claude` と `codex`（起動を記録するだけのシェルのスクリプト）を PATH の先頭に置いた clone の `doctor --json` は、
  T15 を defect にし、直し方に「{command} を手で起動して確認する」を出した。doctor の文面のうち「確認」を含むものを読むと、ほかにも、C16〜C19 の時間切れの「対象リポジトリで回して確認する」が
  ユーザに確認させる形で、H03・C08 の裸の名前・T13 の mise bin-paths は、原因を見分ける手がかりとして「確認する」を使っていた。前の決定（implemented の行）は defect・partial・missing の行を範囲に入れていなかった。
  原則はユーザの決定（原文:「これも確かめるのは doctor の仕事であって、ユーザが確かめるもんでもない。」「これも同じで確かめるのは doctor であって、ユーザではない。」）。
- 決定: defect・partial・missing の行の直し方は、doctor が確認したことと、ユーザが行う直しの作業（入れる・入れ直す・書き直す・外す・更新する）だけにする。見分けられない原因は、見分けられない旨を書き、
  原因ごとの作業を並べる。状態・欄・終了コードは変えない。直した文は次のとおり（前 → 後。英語は `src/agents_harness/locales/en/messages.toml`）。
  - T15（defect。`--version` がバージョンを出さない）: 前は「{command} --version からバージョンを読めない（{why}）。{command} を手で起動して確認する」。後は「…（{why}。起動したのは {path}）。{command} を入れ直す。
    {path} が {command} 本体でなければ（別の道具やラッパー）、PATH の手前から外す」。doctor は起動を済ませているので、起動したファイル（`pin::exe::which` の解決。evidence の `tools.<名前>.path` にも出す）を足し、直す作業だけを言う。
  - C16〜C19 の時間切れ（implemented のまま・動作は確認しない欄）: 前は理由と直し方が同じ 1 文「{command} が {seconds} 秒で終わらなかったので、動作は確認していない。対象リポジトリで回して確認する」。後は、直し方（注）を持たず、確認しない欄の理由 1 文にまとめた。
    理由（`notCheckedHere`）は「{command} が {seconds} 秒で終わらなかったので、動作は確認していない（doctor は {seconds} 秒より長い検査を待たない。doctor に確認させるなら、{seconds} 秒以内に終わる範囲へ絞ったコマンドを [node.commands] の {name} に登録する）」。
    最初の実装は理由と注を 2 文に分けて注を持たせたが、C16〜C19 は注を持ってよい項目（`NOTE_ITEMS`）に無く、時間切れの C16（implemented のまま）が T03 を defect にして、doctor の終了コードを 1 にした（派生リポジトリの scratch の clone に
    `[node.commands] exports = "sleep 130"` を登録して測った）。時間切れは終了コードを変えない決定なので、直す方向を 2 つ比べ、注を理由へ寄せた。C16〜C19 を `NOTE_ITEMS` に足す案は採らない。`NOTE_ITEMS` は、すでに動いているものを良くする助言を持つ項目の一覧で、
    4 項目を足すと、「implemented の行は注を持たない」の例外が増え、回した検査に指摘が出ない形でも注が付けられるようになる。時間切れの注は、確認しない欄の理由と同じ事実（確認していない）の続きで、理由の文に入れれば足りる
    （T13 の「理由は notCheckedHere だけに残す」と同じ形）。
    同じ形の、終了コードが 0 でないときの「対象リポジトリで回して指摘を直す」も、doctor が回した出力の末尾を直し方に出しているので、「出力の末尾の指摘を直す」にした。
  - H03（defect。Codex が合言葉を言わない）: 前は「codex のバージョンを確認し、AGENTS.md の置き場（clone のルート）と大きさの上限を Codex の文書と照らす」。後は、起動した codex のバージョン（`codex --version`。AI は呼ばない。evidence の `codexVersion`）を書き、
    「clone の AGENTS.md の置き場や大きさが原因ではない。doctor は原因を見分けられないので、codex を最新に更新する（遅れは T15 が見る）。更新しても読まないなら、Codex の側の挙動で、clone に直すものは無い」。
    仮のリポジトリの `AGENTS.md` は doctor が書いたルートの短いファイルで、ユーザの設定は読ませない（`--ignore-user-config`）ので、置き場・大きさ・ユーザの設定は原因から外れている。見分けられる原因が無いので、見分けられない旨と、読む人が変えられる 1 つの作業（更新）にした。
  - C08（partial。裸の名前が PATH に無い）: 前は「FORMAT_COMMAND の先頭 {tool} が PATH に無い（綴りと PATH を確認する。入っていなければ入れる）」。後は「…PATH に無い。入っていないのか綴りの誤りかを doctor は見分けられない。{tool} が道具の実行ファイルなら、
    その道具を入れる（mise の [tools] に宣言して mise install）。綴りの誤りなら、command の綴りを直す」。入っていない名前と綴りの誤りは機械で見分けられない（前の決定が理由）ので、見分けず、2 つの作業を書く。
  - T13（defect。mise bin-paths に実行ファイルが無い）: 前は「clone の中の mise bin-paths に {tool} の {executable} が無い（mise の設定と置き場を確認する）」。後は「…無い。doctor は原因を見分けられない（mise が conf.d を読んでいない形と、入れた中身に欠けがある形）。
    C31 が mise の読み込みで fail なら、その直し方に従う。C31 が通っているなら、入れ直す: mise install --force {spec}」。この文に着くのは、`mise where <道具>@<conf.d のバージョン>` が置き場を返し（固定したバージョンは入っている）、
    置き場に実行ファイルがあるのに `mise bin-paths` が返さない形。`where` は conf.d のバージョンを明示して引くので、mise が conf.d を読んでいることの証拠にならず、原因は 2 つ残る。C31 は `mise config ls` で読み込みを見る項目で、
    T13 は C31 の結果を読まない（C・T 群は互いを読まない）ので、同じ doctor の出力にある C31 の行を指すだけにした。
  - 同じ形の文のうち、直さなかったもの（理由つき）。T10 の「{bootstrap} sync --check の出力を見る」と C07 の「{bootstrap} guard-cases で全部を見る」は、doctor が出力の先頭を evidence（`syncCheck`・`failures`）に出したうえで、直す作業
    （harness sync・判定表か規則の直し）を言い、全体の出力への入口を添える文で、確認することを戻す文ではない。GH-token の「cache が外れた run で落ちたかを見る」は、CI の run の記録を doctor が手元から観測できない
    （GitHub 側の記録を読む必要があり、doctor は最新の run の結論しか引かない）ので、原因が token かの手がかりとして残した。H01・H02・H04 の「claude のバージョンを替えて回し直す」と、H の「{flag}=H0x で回し直す」は、
    AI を呼ぶ起動なので、ユーザが枠を使うと決めたときにだけ回す（前の決定）。回し直しが作業の一部になる。T15 の最新が引けないときの「doctor をもう一度回す」と C31 の「mise が動くようにしてから、もう一度回す」は、doctor 自身を回し直す案内で、確認する作業をユーザに渡す文ではないので直さない。
  - T15 の unrankable（導入済みのバージョンを最新の Release と比べられない。implemented の行の注）の「{command} --version と最新の Release を見比べる」は、確認する作業をユーザに渡す文だったので直した。後は「{command} の版 {version} は、doctor が新旧を読めない書き方。最新の Release にするなら
    `{command} update` で更新する。遅れを見なくてよい CLI なら、[watch] tool_repos から {command} を外す」。比べられないバージョンの書き方は doctor が直せないので、更新する作業と、見張りから外す作業を言う。
  - T03 に、直し方の文面を見る規則は足さない。前の決定が「文面で『確認する・回す』を見分ける案は採らない」とした理由（日本語の文を機械で見分けられない）に加えて、T03 は英語の表示でも回る。「確認しない」「確認していない」は
    確認しない欄の理由として正しく在る語で、語の一覧で止めると、正しい文を止める。代わりに、直した文ごとに、落ちる例（ユーザに確認させる語が在る）と落ちない例（作業と、起動したファイル・バージョン・登録名が在る）を対で単体テストに置いた
    （T15 の `note_no_version`・H03 の `silent_note`・T13 の `invocation_note`・node の `listed_row` の時間切れ（T03 を通すことと、注を足すと T03 が落ちることの対）・T15 の unrankable・C08 の統合の判定表）。
- 理由と却下した案:
  - 直し方に「確認する」を残し、見分けられない原因だけを許す案は採らない。許すと、doctor が見分けられるのに見分けない文が混ざる。項目ごとに、見分けられる事実（起動したファイル・バージョン・宣言の有無）を足して直し、見分けられないものは、
    見分けられない旨と作業を書いた。
  - 時間切れを fail や defect にする案は採らない（前の決定どおり。マシンの負荷で結果が変わる）。時間切れの待ち時間を設定で伸ばす案は採らない。伸ばした先も、遅い検査を doctor が毎回待つ。範囲を絞った検査を登録する作業のほうが、
    doctor が確認する検査を速くする。
  - H03 で `AGENTS.md` の大きさを Codex の上限と比べる案は採らない。上限はユーザの Codex の設定で変わり、前の決定が C01 の installed で却下した理由と同じ。
  - T13 で `mise config ls` を引いて C31 と同じ判定を重ねる案は採らない。C・T 群が互いを読まない決まりに反し、同じ原因を 2 つの項目が別々に見ることになる。
  - T15 で、起動したバージョンの出力を直し方に写す案は採らない。`why` が出力のない旨を言い、出力そのものは evidence の `error` にある。
- 確認方法（実測）: 偽の `claude`・`codex`（`echo hello` だけ）を PATH の先頭に置いた clone で T15 の直し方が上の「後」の文になること、`[node.commands]` に `sleep 130` を登録した clone で C16 の注と理由が上の「後」の文になること
  （完了報告に実際の行を載せる）。判定表は偽のホスト（`doctor_host`）の H03 がバージョンを出すこと、`doctor` の C08 が 2 つの作業を言うこと、単体テストが上の対を持つこと。AI を呼ぶ起動（`--with-ai`）は回していない。
- 出どころ: 2026-10-20。ホストを動かす項目の検収で Organizer が T15 の直し方を見つけ、doctor の文面を読んで同じ形の文を洗い出した。原則は前の決定でのユーザの指示。実装は Worker が行い、Organizer が検収する。

# doctor の各項目の内容と詳細は docs/doctor.md に書き、見出しと位置づけの行を単体テストが照らす

- 症状（実測）: 2026-10-21、main の 640d8c6 で調べた。doctor の項目は 46 あるが（`TREE` が 46 行）、項目ごとに文書の形で持っていたのは `ITEMS` の 1 行の名前と、導入方法を書いた文書の節（refs）の 1 つだけだった。
  refs の飛び先は 9 ファイルの 29 の節に分かれ、多くは決まりとその理由を述べる節で、項目が何を確認するか（3 欄がそれぞれ何を見るか、どの条件でどの状態になるか）は書いていない。docs/commands.md の doctor の節は、
  欄の値・項目の状態・id の頭文字の意味だけを持ち、項目ごとの中身は持たない。項目の中身を知るには、コードを読むか、doctor を回して出力を読むしかなかった。
- 決定: 項目ごとの内容と詳細を、docs/doctor.md に書く。条件を宣言した項目の設定・実体・動作の行だけは宣言から生成し（→ 「doctor の条件は項目ごとの宣言を 1 つの元にして実行時の文と文書を作る」）、残りは手で書く。読み手は人間（人間向けの文書の 6 つ目。docs/commands.md と同じ扱いで、README.md から案内し、`[docs.markup_exempt]` で記法の検査から外す。読み手はユーザが決めた。出どころ）。本文は list で書き、表は使わない。見出しは、`#` を節、`##` を群（T・C・GH・H）、`###` を項目にする。
  `AGENTS.md` の目次は `#` の見出しだけを載せるので、項目は目次に並ばない。項目の節は、位置づけ・内容・設定・実体・動作・状態・検査の在り処の行を持つ。
  欄の値と状態の意味は checks.md が正本なので、書き写さずに指す。
  - 書き写しとその手立て: 項目の id・名前・重要度・親は `ITEMS` と `TREE` の写しなので、`crates/agents-harness/src/agents/doctor/items.rs` の単体テスト（`doctor_document_matches_items_and_tree`）が、
    見出し（`### <id> <名前>`）と位置づけの行（`- 位置づけ: 重要度 N（語）、親 X`）を `ITEMS` と `TREE` に照らす。項目を足した・消した・名前や重要度や親を変えたのに文書を直さなければ、`check --harness` の rust-lib の工程が commit の前に落ちる。
    落ちる例（節が無い・項目でない節・2 つの節・別の名前・別の重要度・別の親・位置づけの行が無い・別の深さの見出しを越えた行）と落ちない例を対で単体テスト（`doctor_document_mistakes_are_caught`）に置いた。
  - 照らせないもの: 内容・状態・直し方の記述は散文で、コードの分岐と機械では照らせない。条件を変える commit で、同じ commit のうちに節を直す。`ITEMS` と `TREE` の注釈に、そのことを書いた。
  - 設定・実体・動作の行は、`harness doctor-doc` が宣言から生成し、照らす（→ 「doctor の条件は項目ごとの宣言を 1 つの元にして実行時の文と文書を作る」）。
- 理由と却下した案:
  - 項目の節の全部をコードから生成する案は採らない。内容・状態・直し方は人が決めた散文で、コードには無い。46 項目分の散文をコードに持たせ、訳まで足すと、実行時の出力に使わない文を抱える。設定・実体・動作の行だけは生成する（ユーザの決定。はじめは手で書く案だった。条件の文は実行時の `harness doctor -v` の出力に使う文なので、文書のために散文を足さず、訳は `msg!` の仕組みに乗る。生成の元は宣言 1 つで、手で書く部分との境目は行の頭で決まる）。
  - 条件の記述の食い違いを、検査の関数のソースの hash で止める案（訳の対応表と同じ形）は採らない。コメント 1 行や整形の変更でも落ち、文書を直す必要が無い変更で commit が止まる。止まる頻度が高い検査は、直すときに中身を読まずに hash だけ更新される。
  - 項目を `#` にして目次に 46 件並べる案は採らない。`AGENTS.md` は毎セッション読み込まれ、使わない項目の分まで常時コンテキストを使う。
  - エージェント向けの文書にする案は採らない。読み手はユーザが人間向けと決めた。依頼の「docs 以下に記述」は、ユーザ自身が項目の中身を読む場面を想定している。
    人間向けにする代償は、人間向けの文書の一覧と数を書いた文書（`AGENTS.md` の冒頭と目次・checks.md・documentation.md と英語の訳・doc-maintenance の skill・`[docs.markup_exempt]`・README.md）を、同じ commit で直すことだった。
  - `src/agents_harness/docs/` の下に置く案は採らない。そこは派生リポジトリへ届ける文書で、英語の訳と対応表を必要とする。doctor の項目のコードはハーネスのリポジトリにあり、ソースのパスは派生リポジトリに無い。
  - 欄の値・状態の意味を文書にも書く案は採らない。checks.md が正本で、書き写すと 2 か所を直すことになる。
- 確認方法（実測）: 条件の行の照合は、「doctor の条件は項目ごとの宣言を 1 つの元にして実行時の文と文書を作る」に書いた。見出しと位置づけの行は、項目の節を 1 つ消した形（見出しを別の id にした）・存在しない項目の節を足した形・重要度を `TREE` と違う値にした形のそれぞれで、単体テストが落ちて、食い違った id を名指すことを確認した。`harness docs`・`markup`・`terms` が通ること。
- 出どころ: 2026-10-21。ユーザの指示「チェックしている項目を内容、詳細をdocs以下に記述」。Organizer が doctor の項目と読み、形は Worker が決めた。読み手（人間向けにするか、エージェント向けにするか）は、Organizer がユーザに確認し、ユーザが人間向けと決めた（2026-10-21）。 条件の行を生成する決定は 2026-10-25。ユーザが 3 つの選択肢（「今のまま手で書いて残す」「-v を指す 1 行にする」「コードから生成する」）から「コードから生成する」を選んだ。

# doctor の条件は項目ごとの宣言を 1 つの元にして実行時の文と文書を作る

- 症状（実測）: 2026-10-25、main の 6c66bda で調べた。`harness doctor -v` が欄ごとの条件を出すようにした（T01 は 10 条件、T02 は 5 条件）が、docs/doctor.md の設定・実体・動作の行は手書きのままで、条件を足しても文書が合っているかを止める検査が無かった
  （手書きの T01 の設定は「まとめて 1 つの条件」と書いていたが、コードは 6 条件に分けていた）。また、seed のファイルが欠けた clone（`log/`・`.config/`・`.gitignore` が在り、`tmp/` と `tmp/.gitkeep` が無い）で `harness doctor -v --local` を打つと、T01 の 3 欄が
  どれも「テンプレートが置くファイルがこの clone に在る」の 1 行だけになり、確認した条件（`log/` が在る・中身が gitignore されている・設定ファイルを追跡している）の結果が出なかった。
- 決定:
  - 条件が主で、欄の値は条件から決める。fail の条件が 1 つでもあれば fail、無ければ missing の条件が 1 つでもあれば missing、無ければ確認しない条件が 1 つでもあれば確認しない欄、全部 pass なら pass。条件を持たない欄は確認しない欄。欄の値は条件と食い違えない作りになる。
  - 条件は項目ごとの宣言（`crates/agents-harness/src/agents/doctor/conditions/decl.rs` の `Decl`）で 1 回だけ書く。宣言は、どの欄の条件か（1 つの欄か 3 欄とも）・いくつ作るか（1 つ・決まった値の組の値ごと・実行時にしか決まらない組の値ごと）・条件の文・missing や確認しない欄になる場合とその理由の文（`Exc`）・全部が通る clone に必ず出るか（`Reach`）を持つ。
    条件の id は宣言の id と値から決まり（`<値>.<id>`。3 欄とも持つ宣言は `<id>.<欄>`）、表示の言語に依らず、項目の中で一意。文と理由の文は、宣言の中の `msg!` の呼び出しで、言語を受け取る（`msg_in!`）。実行時の出力は表示の言語で、文書は日本語で、同じ関数から出る。
    文に出せるのは宣言した引数だけで、実行時に分かった事実（見つかったパス・警告）は条件の `reason` に出す。
  - 実行時の `Conds` は宣言を通してしか条件を入れられない（`put`・`check`・`put_exc`・`same_as`）。missing と確認しない欄は、宣言が持つ例外を名前で選ぶ形でしか入れられない。項目の宣言は項目のファイルが `DECLS` に並べ、`conditions::registry::registered()` に登録する。
    `TREE` の項目は全部登録する（`crates/agents-harness/src/agents/doctor/conditions/registry.rs` の単体テストが、`TREE` の項目が登録簿に在ることを照らす）。
  - T03 は、項目の宣言から出たのではない条件・対象にあるのに条件を持たない項目（例外で止まった行は数えない）・項目の中で重複した id・条件から決まる値と違う欄の値を見て、fail にする。
  - `harness doctor --json` の各行は `conditions` を常に持つ（skipped・disabled の行は空の配列）。`notCheckedHere` は変えない。`-v` は欄の見出しの下に結果の印つきで条件を並べ、条件を持つ項目では「確認しない理由」の行を条件の行に統合する。`-v` が無い出力は変えない。
  - seed のファイルが欠けた clone では、確認した条件を結果のまま残す。欠けた seed のファイルが決める条件は、missing にして、理由に欠けたファイルを出す。項目全体を missing にするのは、3 欄に 1 つずつ足す条件（`absent_seed.<欄>`。`Reach::Branch`）で、自分の条件が全部 pass の欄（`.gitignore` だけが欠けたときの実体）も missing にするため。
    fail の条件が 1 つでもあれば、この条件は足さず、項目は defect のまま。
  - docs/doctor.md の項目の節の、設定・実体・動作の行（`- 設定:`・`- 実体:`・`- 動作:` の行と、その下の字下げした行）は、`harness doctor-doc --write` が宣言から書く。日本語で描き（英語版も同じ宣言から英語で描く。後の決定 → [docs-checks.md / コマンドリファレンスと doctor の項目の文書は英語版も生成し、訳の hash は生成する部分を除く](./docs-checks.md#コマンドリファレンスと-doctor-の項目の文書は英語版も生成し訳の-hash-は生成する部分を除く)）、実行時にしか決まらない値は `<名前>`、一部の clone でだけ出る条件は「全部が通る clone には出ない」と書く。
    `harness doctor-doc` が、その行が生成したとおりかを見て、食い違いは項目と最初に違う行の期待と実際を出して止める。`check --harness` の docs の lane に、commands-doc と同じ形の工程として置く。ほかの行は手で書き、見ない。
  - `Reach::Always` の宣言は、全部が通る clone の行に必ず出る。tests/doctor.rs と tests/doctor/ の下の判定表が、docs/doctor.md の条件の id（「全部が通る clone には出ない」の無いもの）が全部通る clone の行に在ることと、行の条件が全部文書に在ることを照らす。`Reach::Branch` にするのは、全部が通る clone には出ない宣言に限る。時間切れは同じ宣言の例外（確認しない）で、別の宣言にしない。
  - 形（ハーネスのリポジトリ・派生リポジトリ）で出る条件が違う項目は、片方の形の行にだけ出る宣言を `Reach::Only(Form)` にする（文書には「ハーネスのリポジトリでだけ出る」「派生リポジトリでだけ出る」と書く）。判定表は、`Always` と派生だけの宣言を全部が通る派生の clone の行に、ハーネスだけの宣言をハーネスの形の clone の行に求め、片方だけの宣言がもう片方の行に出ないことも見る。「全部が通る clone には出ない」は `Branch` のままで、形の違いに使わない。
  - 設定や記録が決める条件（C30 の `steps` が空のときの条件、C33 の当てた seed の記録が在るときの条件）は `Reach::When("…でだけ出る")` にする。句は文書の注に「（句）」で出る日本語の 1 句で、訳は要らない（文書だけで使う）。
    それを持つ clone では、どの形でも、全部が通っていても出る。`Reach::Branch` は、seed の欠けのように、何かが足りないときだけ出る条件に限る。文書の注「全部が通る clone には出ない」が、設定や記録で出る条件には事実と違うため、分けた。
    `assert_listed_conditions` は `When` の宣言に、出ることを求めない（`Branch` と同じ）。出ることは、その項目の判定表が、設定や記録を持つ clone を組んで示す（`Per::Runtime` と同じ決まり）。
  - `Per::Runtime` の宣言は、組が空の clone では 1 つも出ないので、この照合は出ることを求めない。`Reach::Branch` にもしない（組を書いた clone では全部が通っても出るので、文書の「全部が通る clone には出ない」が事実と違う）。条件が組の値の数だけ出ることは、その項目の判定表が、組を持つ clone を組んで示す。
  - 欄に確認するものが無く、コードが pass を直に置いている欄（docs/doctor.md の「常に pass」）は、共有の宣言の作り方 `fixed_pass` で条件を 1 つ持つ（条件が 0 個だと欄は確認しない欄になり、欄の値が変わるため）。文は項目に依らず「この欄で確認するものは無い（常に pass）」。
  - C01〜C06 の宣言の分け方（段 1。欄の値と項目の状態は変えない）:
    - C01 は、設定が AGENTS.md の追跡、実体が AGENTS.md の実在・CLAUDE.md の取り込み・CLAUDE.local.md だけでないこと、動作がホストの記録。記録が何も言えない場合（連鎖・CLAUDE.md が無い・hook の未配線・記録が無い・読めない行・古い）は、動作の 1 つの条件が持つ確認しない例外で、場合ごとに理由を持つ。
      雛形の AGENTS.md が無い clone は、欄ごとに自分の条件の `seed_absent`（missing）で 3 欄を missing に保つ。T01 の `absent_seed.<欄>` は足さない（C01 の欄は、どれも AGENTS.md が決める条件を持つため）。AGENTS.md を取り込まない CLAUDE.md の条件も、ファイルが無いときは fail でなく missing にし、前の「項目全体が missing」の値を保つ。
    - C02 の期待する symlink は、形によって 3 本か届けた一覧の本数で、0 本のとき設定が pass・実体が fail の今の値を保つ。symlink ごとの条件にすると 0 本で設定が確認しない欄になるので、設定（追跡）と実体（解決）を、symlink の組に 1 つずつの条件にし、理由に落ちた symlink を挙げる。
    - C04-claude と C04-codex は、読み方が同じで、ファイルと matcher が挙げる道具だけが違うので、ホストごとの宣言を 1 つの定義（`wiring!`）から作る。配線の JSON が読めない・PreToolUse が無いときは、それに依る条件を確認しない例外にし、欄は今の値（fail・確認しない・確認しない）を保つ。固定したバージョンを起動できるかは、派生リポジトリの行にだけ出る条件（`Reach::Only(Form::Package)`）。
    - C05 の 11 本の命令は、命令ごとの条件（`Per::Fixed`。名前で引き、文は命令と期待の判定を出す）。時間切れは命令ごとの確認しない、bootstrap が無いのは命令ごとの missing、固定したバージョンを起動できないのは命令ごとの確認しない。
    - C06 は、設定と実体を `fixed_pass`（規則が書かれていれば pass。書かれていなければ missing の例外）にし、規則が 1 つも書かれていなければ、設定・実体・動作（`scripts.written`）の 3 つの条件が missing になる（前の「まだ使われていない」の値）。
      固定したバージョンを起動できるかは、派生リポジトリの行にだけ出る条件（`Reach::Only(Form::Package)`）で、実体の欄を fail にする。聞くスクリプトは `Per::Runtime`（先頭の 3 本）、正規表現は `Per::Fixed`（2 つのキー）。
      固定したバージョンを起動できない行では正規表現の条件を確認しない（前の値の「動作は確認しない」を保つ）。bootstrap が無い行では、スクリプトの条件を missing にし、正規表現は読む。
    - C05・C06 の早期の行（固定したバージョンを起動できない・bootstrap が無い）の evidence と直し方は、共有の行（`env_problem_row`・`not_started_row`）のものをそのまま使い、欄だけを条件から決める。共有の行は変えない。
  - C21・C23・C24・C25 の宣言の分け方（欄の値と項目の状態は変えない）:
    - C21 と C23 の設定・実体は `fixed_pass`（目次の無い・`docs/adr/` の無い clone では missing の例外）。動作は、C21 が `harness docs` の終了コードの 1 条件（時間切れは確認しない）、C23 が番号の重複・索引への掲載・`adr-next --list` の終了コードの 3 条件（時間切れは `adr-next --list` の条件だけ確認しない。重複と索引漏れが無ければ欄は確認しない、有れば fail）。
    - C24 は T01 と同じ形で、`.gitignore` が無いことだけが原因なら、設定の条件を missing にし、欄ごとの `absent_seed`（`Reach::Branch`）で 3 欄を missing にする。動作は設定の条件を `same_as` で持つ。
      Node の道具を置き場ごと消した clone の雛形の条件は、確認しない（欄が pass から変わる）にせず、「消してある」を理由にした pass にする（値を保つため）。
    - C25 の実体と動作の missing は、原因（宣言したが入っていない・mise に入っているが PATH に無い・どこにも宣言が無い）を実体の条件の例外にし、動作は「runner が見つからない」の例外にする。直し方の文は変えない。
  - C16・C17・C18・C19・T04 の宣言の分け方（欄の値と項目の状態は変えない）:
    - C16〜C19 は、同じ決め方なので、宣言を 1 組（`node::DECLS`）にして 4 項目に登録する。設定は `listed`（並べたか登録した）、実体は `checker.file` と `node_modules.present`、動作は `exit.zero`。
      `checker.file` は同梱の検査器を回す検査器にだけ出るので `Reach::When("…でだけ出る")` にする（登録したコマンドは検査器の在否を見ない）。`Reach::Branch` の宣言は無い。
    - `[node] checks` も `[node.commands]` も空の行は、3 条件を `not_set_up`（missing）にし、検査器は見ない（`checker.file` を出さない）。同梱の検査器が無い行は `node_modules` を見ないので、`node_modules.present` と `exit.zero` を理由つきの確認しない（`script_missing`・`no_script`）にし、実体は `checker.file` の fail で fail のまま保つ。
    - 時間切れは `exit.zero` の例外（確認しない）。`-v` は条件を持つ項目で `notCheckedHere` の行を条件の行に統合するので、登録することの案内（前の理由にあった）は例外の理由に入れる。検査器の名前は条件の引数に出せないため、「この検査器の名前で [node.commands] に登録する」と書く。evidence の `notCheckedHere` の文は変えない。
    - T04 は行が出れば 3 欄とも fail で、行が出るのは指摘があるときだけなので、全部が通る clone の行が無い。宣言は行が出れば必ず持つので `Reach::Always` にし（`Branch` にしない）、判定表は知らない名前を持つ clone の行で `assert_listed_conditions` を回す。設定に `checks.known`・`commands.known`（どちら側が間違いか。理由は名前）を置き、実体と動作は T03 と同じ `same_as`。
  - T13・T14・T15 の宣言の分け方（段 1。欄の値と項目の状態は変えない）:
    - T13 は全部が `Reach::Only(Form::Package)`（ハーネスのリポジトリでは skipped）。設定は `pinned`（固定したバージョンが書かれている）と `latest`（固定が最新の Release）、実体は `installed`、動作は `bin_paths.provided` と `bin_paths.only_pinned`。
      固定が無い行・起動できない固定の行・`mise bin-paths` を引けない行は、手前で止まるが、届かなかった条件を理由つきの確認しない欄で残す（どの行も条件を 1 つ以上持つ）。最新の Release を引けない・隠れた新しい Release が在るのは `latest` の確認しない例外で、隠れたものを含む問い合わせが失敗したときは今のとおり pass。
    - T14 は全部が `Reach::Only(Form::Harness)`。設定は `ledger.matches`、実体は `shebang.matches`、動作は条件を持たない（C02 の動作と同じ。いつも確認しない理由は evidence の `notCheckedHere`）。
      git の index を読めない行は両方の条件が fail（理由はエラー）、`git ls-files` の時間切れは両方の条件の確認しない例外で、3 欄とも確認しない（欄の値は今のまま）。
    - T15 は、PATH に CLI が 1 つも無いとき 3 欄とも missing の今の値を、3 欄に 1 つずつの共通の条件 `on_path.any`（`Reach::Always`。例外 `none` が missing）で保つ。CLI ごとの条件は `Per::Runtime("command")` の `rankable`（設定）と `prints_version`（動作）。
      PATH に無い CLI は欄を変えないので、条件を持たない。`--version` を読めない CLI は `prints_version` が fail で、`rankable` は持たない（確認しない条件にすると、今 pass の設定の欄が確認しない欄に変わるため）。
  - 条件を持たせるとき、欄の値と項目の状態は変えない（C30〜C34 の段で確認した）。今の値を保つために、宣言は次の形を取る。
    - 別の欄が fail で先に進めない欄が、今 fail のものは、前提の条件を置いて fail のままにする。C31 の宣言ファイルが無い・読めない形は、実体と動作の欄に前提の条件（`installed.declaration_ready`・`invocation.declaration_ready`）を置き、これが fail になる。確認しない欄にはしない。
      今の値が確認しないの欄に当てるのは、「理由つきの確認しない」だけ。
    - 時間切れが、道具の不足（missing）より先に立つ欄（C32・C34 の動作）は、道具が無い条件に missing の例外と、別の対象の時間切れで選ぶ確認しない欄の例外（`cut_off_elsewhere`）を持たせる。fail は両方に勝つ。
    - 道具が足りない言語は、道具そのものが起動しても動作の欄を missing にする（C34）。言語ごとの動作の条件が、足りないことを missing の例外で持つ。
  - GH と GH-token の宣言の分け方（欄の値と項目の状態は変えない）:
    - GH は、設定を `fixed_pass`、実体を「workflow か dependabot の設定のどちらかが置いてある」（`files.placed`）と照合ごとの条件、動作を最新の run の条件 1 つ（`run.succeeded`）にする。workflow も dependabot も置いていない行（3 欄とも missing）は、この 3 つの条件が持つ missing の例外（`none_placed`）で保つ。
      workflow の読み方が 4 つの条件に分かれる（検出 job・AUDIT_LEVEL・監査の runner・dependabot の manifest）。比べる相手が空のときや、workflow に値が無いときは照合しないので、条件は pass（文は「食い違わない」）。
      `[github] workflows = false` で workflow を見ないが dependabot.yml も無い clone は、実体の欄が今 pass なので、`files.placed` が実体の欄の唯一の条件になって pass を保つ。
      workflow や dependabot の条件は、`[github] workflows`・`[github] dependabot` が決めるので `Reach::When` にする。
    - GH の動作は、`gh run list` が答えなかった理由（`--local`・GitHub Actions の run の中・`gh` が無い・答えが無い・終わった run が無い）を、確認しない例外 `not_observed` の理由にそのまま通す（今の `notCheckedHere` と同じ文）。workflow を見ていないときは別の例外 `no_target`。CI は起動せず、今ある run を読むだけ。
    - GH-token は、設定を、doctor が確認できる job ごとの条件（`Per::Runtime("job")`。引数は `<workflow のファイル>:<入れる工程の行>` で、job の名前は言語に依らない id に入れない）にする。確認できない形の job は条件を持たない（確認しない条件にすると、pass の job と並んだ設定の欄が確認しない欄に変わるため）。落ちた形の文（`TokenWhy::text`）は理由。
      実体は、secret が手元から見えない 1 つの条件を、常に確認しない例外で入れる。動作は、最新の run を持つ workflow のファイルごとの条件（`Per::Runtime("workflow")`）で、1 つでも fail なら fail、無ければ観測できなかったものがあれば確認しない、が前の関数（`runs_cell`）と同じ。
      `.github/workflows/` が無い行（3 欄とも missing）は、欄ごとの条件 `workflows.dir.<欄>`（`CellOf::All3`・`Reach::Branch`）で保つ。`Per::Runtime` の宣言は組が空だと条件を作らないので、missing の欄を保つ条件を別に要するため。
  - H01〜H04 の宣言の分け方（欄の値と項目の状態は変えない。`--with-ai` を付けない skipped の行は条件を持たない）:
    - 設定は 1 つの条件で、置いていなければ missing の例外（H01 は `.env` を覆う deny の規則、H02 は `"false"` と完全に一致する値、H03 は AGENTS.md、H04 は guard を呼ぶ配線）。実体は、ホストを使える状態の条件（Claude Code と Codex で宣言を 1 つずつ。共有の置き場は h/host/ready.rs）で、使えなければ確認しない例外（理由は `claude_ready`・`codex_ready` の文をそのまま通す）。
    - 動作は、起動の条件（`launch.ended`。H03 は `asked.answered`）が、起動しない形と時間切れを例外（確認しない）として持つ。ホストを使えない・設定の欄が missing・仮のリポジトリを作れない・起動が終わらない（時間切れ）。この条件が確認しない形では、その後の条件を入れない。
      起動が終わったときは、読みが見る順に、見たところまでの条件を入れる。読みが先の条件で答えを出す形（H01 の漏れ、H02 の候補を作る要求、H04 のコマンドが動いた形）は、その条件だけを fail にして止め、後の条件は入れない。
      モデルが試みなかった・結果を読めなかったなど、決められない形は、その条件の確認しない例外にする（理由は今の `notCheckedHere` の文と同じ関数から出す）。
    - H03 は、問い全体についての 3 つの条件（答えが返る・コマンドが動かない・合言葉がある）にする。問いごとの条件にすると、1 回目が言わず 2 回目が言う形（pass）で、1 回目の条件が fail として残り、欄が fail に変わるため。
    - H04 の `guard.file`（配線が起動する guard のファイルが在る）は、配線が在り、ホストを使えるときだけ入れる（`Reach::When`）。ホストを使えない行に missing の条件を入れると、欄が確認しない欄から missing に変わり、配線が無い行に確認しない条件を入れると、pass の欄が確認しない欄に変わる。
- 理由と却下した案:
  - 検査を回さずに条件を並べられる形が要るので、宣言（データ）を主にした。条件を出す関数の本体を解析して並べる案は採らない（分岐の中の条件は取り出せない）。
  - 文書のための文を別に持つ案は採らない。実行時の文と二重になり、片方だけ直すと食い違う。宣言の文を両方が使う。
  - 手で書く記述を、検査の関数のソースの hash で止める案は採らない（前の決定。コメント 1 行で止まる）。
  - seed の欠けで条件を全部置き換える（`not_set_up`）案は採らない。確認した条件の結果が出なくなり、条件を主にする形に合わない。欠けた seed が決める条件だけを missing にし、残りは結果のまま出す。
  - 登録に無い項目の台帳を手で持つ案は採らない。登録簿と台帳の 2 か所を直すことになり、食い違う。
  - 文書の設定・実体・動作を今のまま手で残す案と、`-v` を指す 1 行にする案は、ユーザが採らなかった。
  - 検査を回さずに宣言を出す `harness doctor --conditions` は今回は入れない。文書の生成は宣言から直接で、要る読み手が出てから別の決定にする。
- 確認方法（実測）: docs/doctor.md の T01 の 1 行を手で書き換えた形と、宣言の文（`log/ が在る`）を変えた形のそれぞれで `harness doctor-doc` が終了コード 1 で止まり、項目 T01・35 行目・期待と実際の行を出すこと。元に戻すと 0 になること。
  seed が欠けた一時の clone（`log/`・`.config/`・`.gitignore` が在り、`tmp/` と `tmp/.gitkeep` が無い）で `harness doctor -v --local` が、`log/` が在るなどを pass、`tmp/` が在る・実在するを「tmp/.gitkeep がこの clone に無い」を理由にした missing で出し、3 欄とも missing になること。
  判定表は、単体テスト（conditions/ の宣言と登録簿・doctor_doc.rs の書き換えと照合・t02.rs・t03.rs の対）と、tests/doctor.rs と tests/doctor/ の下のファイル（seed が欠けた形と全部在る形の対・文書と行の条件の照合）と tests/doctor_doc.rs（手書きの行が落ちて `--write` が直す・まとまりの無い節・引数・実物の clone）。
- 後の決定が変えた点: 宣言の置き場の 1 ファイルは 1,157 行（空白とコメントを除くと 492 行）まで増え、宣言の型・複数の群が使う例外・項目の登録・判定の入れ物・文書の行の形が同居していた（2026-10-25）。
  そのファイルを `conditions/` に分けた。decl.rs が宣言の型（`Decl`・`CellOf`・`Per`・`Reach`・`Form`・`Exc`）、conds.rs が `Outcome`・`Condition`・`Conds`、reused_decls.rs が複数の群の項目が使う例外と宣言、
  registry.rs が `registered()`・`declared()`、doc_lines.rs が docs/doctor.md の行の形。項目の宣言を宣言を通してだけ入れる形・条件の id と文の決まり・登録簿の照合は変えていない。
- 出どころ: 2026-10-25。ユーザの決定（docs/doctor.md の条件の一覧を「コードから生成する」。3 つの選択肢を Organizer が示した）。条件を主にして欄の値を決める形・`--json` の `conditions`・確認しない理由の統合は、Organizer が段 0 の提案を承認した形（2026-10-25）。seed の欠けの形は Organizer の検収の差し戻し。実装は Worker。


# C25 は入っていない runner を失敗にせず、ハーネスが起動する順で見つける

- 症状（実測）: 2026-10-21、main の 9e2a0c2 を build した実行ファイルで、`bun.lock` と `package.json` があり `.config/mise/conf.d/harness-tools.toml` に `bun = "1.4"` を宣言した clone の scratch で、
  PATH を `/usr/bin:/bin` にして（bun と mise の shims を外して）`harness doctor --local --json` を回した。C25 は実体の欄が fail の defect で、直し方は「bun が PATH で解決できない」だけで、入れるコマンドを出さなかった。
  同じ clone の C31 は implemented だった（bun 1.4 は mise に入っていて、PATH に無いだけ）。道具が入っていないことは失敗にしない、という規則（languages.md の「道具が無いマシンで赤くしない」・checks.md の partial）と食い違い、
  宣言した道具が入っていない clone では、C31 は partial、C25 は shim の `--version` が通らず動作の欄が fail の defect と、同じ原因が別の状態で出る。
- 決定: 規則は変えず、C25 を規則に合わせる。
  - runner の見つけ方をハーネスが起動する順に合わせる。bun は `languages::resolve`（mise が先、無ければ PATH）。ハーネスが登録したコマンドを回す `registered_shell` が、同じ解決で bun の置き場を PATH の先頭に置くため。
    ほかの runner（npm・pnpm・yarn）は PATH だけ。ハーネスが PATH 以外から起動する経路は無く（`[node] install` を回す session-start-remote も、そのままの PATH で bash を起動する）、mise で見つけても実際の起動は PATH で落ちるため。
  - 見つからないとき、または mise が runner を宣言していて入っていないとき（`mise ls --current` で installed が false。npm は mise の道具 node）は、実体と動作の欄を missing にする（項目は partial。C32 の道具が無い形と同じ）。
    宣言していて入っていない runner は、PATH に shim などが在っても起動しない（C31 が同じ原因を missing で報告するのと、状態を揃える）。
  - 直し方は 3 つに分ける。mise が宣言していて入っていなければ `mise install <道具>`。mise に入っているのに PATH から見つからない runner（npm・pnpm・yarn、と mise 自体が PATH に無いときの bun）は、PATH に出す手順（ハーネスは mise も runner も PATH から引く。`mise_binary` は PATH の mise だけを使う）。
    mise の宣言に無い（mise が無い・答えない場合を含む）ときは、`.config/mise.toml` に宣言して入れる案内を出し、`mise install` のコマンドは出さない。宣言していない道具に、入れる道具の名前を決めて書くことはできない。
  - defect は、設定の食い違い（`[node] install` の runner と解決される runner が違う）と、見つけた実体が `--version` で起動できないとき（入っているのに壊れている）に限る。
  - 「mise の宣言に無い」runner（lockfile が決めたが、harness-tools.toml にも `.config/mise.toml` にも無い）は、マシンがたまたま持つ CLI（claude・codex）と違って partial の対象に数える。package.json と lockfile が runner とリポジトリを結びつけているため。
- 理由と却下した案:
  - 規則を変えて C25 を例外にする案は採らない。実体の欄が fail の defect になると、道具を入れていないだけの clone やマシンで doctor の終了コードが 1 のまま直らず、直し方も無い。C31 が partial にする同じ原因を、別の状態で報告することにもなる。
  - 全部の runner を mise が先で見つける案は採らない。bun 以外はハーネスが PATH から起動するので、C25 が pass でも実際の起動が落ちる形が残る。
  - runner を PATH だけで見つけ続け、「mise に入っているが PATH に無い」ときに missing とする案は採らない。bun は登録したコマンドを回すとき mise の実体が使われ、実際に動くのに missing と報告することになる。
- 欄・状態・終了コードの変化（PATH から bun を外し、偽の mise で再現した形）: 入っていない・宣言が無いは pass・missing・missing の partial（終了コードは今と同じ 1）。宣言していて入っていないも partial。mise が解決して PATH に無い bun は pass・pass・pass の implemented。
  入っているのに起動できない runner は、今までどおり defect。
- 出どころ: 2026-10-21。直前の点検の改修の Worker の報告（C25 がどの経路でも missing を返さない）を Organizer が調べ、PATH から bun を外す形で再現した。方針は Worker が決め、Organizer が了承した。

# C12 と C13 は index の状態に依らない計画を読む

- 症状（実測）: C13 は、文書だけを stage した状態で、`docs_only` でない step を「設定した step が計画に載っていない」として defect にした。2026-10-21、Node の派生リポジトリの scratch の clone で、`docs_only` を付けない step を 1 つ足し、README.md だけを stage すると、`check pre-commit --plan --json` の lane から step が消え、C13 は defect（doctor の終了コードは 1）になった。stage を外すと implemented になった。`docs_only` の step が 1 つも無い設定では、`--plan` は JSON でなく文を出すので、C12 と C13 は計画を組めないとして落ちる（コードを読んだ結果）。
- 決定: C12 の steps が有る経路と C13 は、計画を `check all --plan --json` で組ませる。`all` は staged の内容で step を絞らないので、設定が同じなら、何を stage していても同じ欄の値になる。`check pre-commit` と `check --harness` が文書だけの変更で `docs_only` の step に絞るふるまいは変えない。
- 理由と却下した案:
  - 点検が読みたいのは、設定した step が計画に組まれるかであり、今回の commit で回る step ではない。絞り込みは commit の中身で決まる実行時の選択なので、点検の入力に入れない。
  - `check` に絞らない計画を出す新しい引数を足す案は採らない。モード `all` が既に、絞らずに steps の全部を計画に載せる。新しい引数は help・訳・commands.md の 3 か所を増やす。
  - doctor が起動時に index を空にする（`GIT_INDEX_FILE` を差し替える）案は採らない。空の index との差は全ファイルの削除として現れ、文書だけの変更かの判定が副作用に頼る。
  - C12 の `--harness` の計画（steps が空で hook が自己検査を起動する経路）は変えない。ハーネス自身の工程には `docs_only` の工程が常にあるので、文書だけを stage しても計画は組め、欄の値は index に依らない。evidence の計画の中身は index で変わる。
- 確認方法（実測）: 判定表（tests/doctor/c12_c13.rs の `c12_c13_do_not_depend_on_the_index`）は、`docs_only` でない step を 1 つ持つ clone で、何も stage しない形と README.md だけを stage した形の C12・C13 が、どちらも implemented になることを見る。文書だけを stage した形の `check pre-commit --plan --json` から step が消えることも、落ちる例として同じ試験で見る。計画を `pre-commit` で組ませる形に戻すと、この試験は文書だけを stage した形で落ちる。
- 出どころ: 2026-10-21。doctor の項目の文書を照らし直した Worker の報告（C13 と C12 で計画の終了コードの扱いが違う）を Organizer が調べる中で見つけ、scratch の clone で再現した。

# doctor の外のプロセスの時間切れは起動の失敗と分け確認しない欄にする

- 症状（実測）: 2026-10-21、その時点の main を build した実行ファイルで確認した。70 秒眠ってからバージョンを出す偽の `bun` を PATH の先頭に置いた scratch の clone（`bun.lock` と `package.json` がある）で `harness doctor --local --json` を回すと、
  C25 が動作 fail で defect になった。直し方は「bun を --version で起動できない（…/bun・終了コード 127）: Command […] timed out after 60 seconds」で、時間切れを示すのは直し方の中の英語の文字列だけ、evidence に区別の値は無かった。
  原因は、doctor の runner（`crates/agents-harness/src/agents/doctor/common/spawn.rs` の `run_with`）が、時間切れを起動の失敗と同じ終了コード 127 で返していたこと。子が本当に 127 で終わったときも同じ 127 になる。
  同じ runner を使う 19 項目（C04-claude・C04-codex・C05・C06・C07・C09・C10・C11・C12・C13・C21・C23・C24・C25・C30・T01・T06・T08・T10・T14）が、これを受け取っていた。標準エラー出力を捨てる項目は、
  時間切れであることが出力に残らず、別の原因の直し方か理由を出した（C21「リンク先か見出しが実在しない」、C04「判定: allow」、T06 の skipped「記法を検査する .md が 1 つも無い」）。
- 決定: runner は時間切れを `Ran` の `timed_out` で返し、起動の失敗・本当の 127 とは別に扱う（終了コードは今までどおり 127 で、`timed_out` だけが違う）。項目は、終了コードを読む前に `timed_out` を見る。
  - 時間切れのとき: そのプロセスに依る欄を確認しない欄にし、理由を `notCheckedHere` に「{プロセス} が {秒数} 秒で終わらなかったので、確認していない」の形で出す（`common::timed_out_cell`）。evidence に `timedOut: true` を足し、終了コードなど時間切れで意味を持たない値は出さない。
    直し方は足さず、fail にも defect にもしない。項目は、ほかの欄が pass なら implemented のまま（T03 の `NOTE_ITEMS` に項目を足さない。確認しない欄の理由が、時間切れの唯一の文）。
  - 時間切れと関わりなく見つかった指摘は数える。例: C23 の番号の重複、C09 の混ざった台帳、C10 の検査の対象が違うと分かったとき、T01 の `log/` が無いとき。時間切れのプロセスの結果から読む欄だけを確認しない欄にする。
  - 事前に読む git の問い合わせが時間切れのとき（T01・T06・C12 の hook の場所・C24）は、「無い」「無視されていない」と推測せず、それに依る欄を確認しない欄にする。T06 は検査器を回さず skipped にもしない。
  - T14 は、どの欄も git の index を読むので、確認できる欄が 1 つも残らない。ユーザの決定（2026-10-21）で defect にする。checks.md の「確認した欄が 1 つも無い項目は doctor の誤りなので defect にする」を、そのまま当てる。
    3 欄とも確認しない欄にし、設定と実体の欄の `notCheckedHere` に時間切れの理由を、動作の欄にいつもの理由を出す。直し方は無い。evidence に `timedOut: true` を足す。doctor の終了コードは 1 になり、T03 も同じ行を「確認した欄が 1 つも無い（実装の誤り）」と指摘する。（後の決定が変えた点: T03 は時間切れの行を実装の誤りと言わない。→ [時間切れの扱いから漏れた経路（C32 の試し打ちと tracked）も、時間切れを別の原因にしない](#時間切れの扱いから漏れた経路c32-の試し打ちと-trackedも時間切れを別の原因にしない)）
    採らなかった案: skipped にする案（理由を時間切れにする）。checks.md の skipped の定義（言語ガードかリポジトリの種類で外れた・対象が 1 つも無い・`--with-ai` なしの H）に当たらず、この clone では T14 は対象の項目であり、時間切れの行が終了コードに現れなくなる。
  - guard を何本も呼ぶ C05・C06 は、時間切れの probe を誤った判定と数えない。ほかの probe が全部合っていれば確認しない欄、1 本でも誤っていれば fail（誤りは時間切れに隠さない）。
  - 範囲外にしたもの: 時間切れでないときの判定、C16〜C19・C08・C31・H 群・GH 群の時間切れ（すでに確認しない欄）、`process::git::ls_files` を使う `tracked`（失敗と時間切れを分けずに「追跡していない」を返す。同じ種類の誤りが残るので、別の Issue で扱う。→ [時間切れの扱いから漏れた経路（C32 の試し打ちと tracked）も、時間切れを別の原因にしない](#時間切れの扱いから漏れた経路c32-の試し打ちと-trackedも時間切れを別の原因にしない)）。
- 理由と却下した案:
  - 時間切れを確認しない欄にするのは、前の決定どおり（doctor は Node の検査を実際に回して終了コードで判定する）、マシンの負荷で結果が変わるため。C08・C31・C16〜C19 と同じ扱いに揃えた。checks.md の欄の値では、確認しない欄にしてよい 3 つ目の理由
    （ネットワークや履歴に依る観測）の例を「登録した検査」から「doctor が起動した外のプロセス（登録した検査・git・この実行ファイルの下位コマンド）」に広げた。理由の数は 3 つのまま。
  - 時間切れを fail にする案は採らない（前の決定が却下した形で、マシンの負荷で終了コードが変わる）。終了コードの丸めを 127 以外の値に変える案は採らない。子が本当に返した値と区別がつかない別の値を作るだけで、受け取る項目が増えるたびに同じ誤りが起きる。
    型で分ける形（`Result` を返し、項目に必ず分岐を書かせる案）は、起動した結果を使わない呼び出し（仮のリポジトリの `git init` など）まで分岐を書く形になるので採らず、`timed_out` を持たせた。見落としは、次の判定で防ぐ。
  - 理由の文面は、runner が `stderr` に持つ英語の文を使わず、欄の言葉（日本語と英語の訳）で書く。英語の文は、見落とした呼び出しが直し方にそのまま出す形のまま残してある。
- 確認方法（実測）: runner の単体テスト（`common::tests`）で、`sleep 5` を上限 1 秒で回すと `timed_out` が真、`sh -c 'exit 127'` と存在しない実行ファイルは偽（終了コードはどれも 127）。
  `every_item_that_starts_a_process_reads_a_timeout_as_a_timeout`（mod.rs）は、プロセスを起動する項目をこの clone で、全プロセスを時間切れにして回し、defect の行が無いこと、直し方に英語の文が残らないこと、時間切れの行が implemented か skipped であること、T03 が通ることを確認する。
  runner に直接触れない派生の clone の分岐（C05・C06・C07・C09・C10・C11・C12・C13・C30・T08・T10）は、それぞれの行を作る関数の単体テストで、時間切れの形と本当の 127（または別の理由の失敗）の形を対で確認する。
  C25 は、偽の `bun`（70 秒眠る）を PATH の先頭に置いた scratch の clone で、ビルドした実行ファイルの `harness doctor --local --json` を回して確認した。
- 出どころ: 2026-10-21。doctor の項目ごとの内容を docs/doctor.md に書いた Worker の報告（60 秒の時間切れが C21・C23・C25・C30 などで fail になる）と、Organizer が偽の `bun` で C25 を再現した実測。

# C32 は試し打ちを用意できなかった linter を動作の欄 fail にする

- 症状（コードを読んだ結果）: C32 は、試し打ちのファイルを仮のディレクトリに用意できなかった linter（ディレクトリを作れない・ファイルを書けない）を、起動せずに飛ばしていた。飛ばしたことは直し方にも `notCheckedHere` にも出ず、
  対象の linter が全部飛ばされても動作の欄は pass で、項目は implemented になった。1 つも起動していないのに、動いたと報告していた。2 つ目のファイルで失敗すると、1 つ目で起動した結果も捨てていた。
  仮のディレクトリそのものを作れないときは panic になり、doctor が defect として拾っていた。
- 決定: 試し打ちを用意できずに起動しなかった linter は、動作の欄を fail にし、その linter の名前と失敗した場所（パスとエラー）を直し方に出す。`probe` は失敗した場所と理由を `Err` で返し、2 つのファイルを両方用意してから起動する。
  仮のディレクトリそのものを作れないときは、panic にせず、解決した linter の全部を同じ形で言う。evidence の `probe` には、起動した linter だけが並ぶ。
- 理由と却下した案:
  - 動作の欄を pass にするのは、checks.md の「未実行のものを合格にしない」に反する。確認しない欄にしてよい理由 3 つのどれにも当たらない。構造上確認しないものではなく（doctor は観測できる）、同じ項目の別の欄の fail に依る連鎖でもなく、
    ネットワークや履歴に依る観測でもない。仮のディレクトリに書けるかは、そのマシンの状態で決まり、時刻や負荷で変わらない。
  - missing にする案は採らない。missing は、ユーザが設定を埋める・道具を入れる・ファイルを置くまでその欄が成り立たない形で、道具の欠けと同じ位置づけ。ここでは設定も道具も揃っていて、doctor が使う書き込み先が使えない、という環境の故障なので、fail にして、失敗した場所を直し方に出す。
  - 時間切れ（→ [doctor の外のプロセスの時間切れは起動の失敗と分け確認しない欄にする](#doctor-の外のプロセスの時間切れは起動の失敗と分け確認しない欄にする)）を確認しない欄にしたのと違う理由: 時間切れは、同じ clone でも、マシンの負荷で起きたり起きなかったりする。
    fail にすると終了コードが負荷で変わるので、確認しない欄にした。試し打ちを用意できない失敗は、書き込み先が使えない間は毎回起き、負荷では変わらない。確認しない欄にすると、書き込み先が使えない clone が implemented のまま残り、
    linter が動くかを誰も見ていないことが、終了コードにも状態にも出ない。両者を揃える案は、どちらに揃えても片方の理由を失うので採らない。
  - 起動できなかった linter を飛ばして、残りだけで pass にする案は採らない。症状のとおり、飛ばしたことが痕跡に残らず、全部飛ばしても pass になる。
- 欄・状態・終了コードの変化: 形ごとに次のとおり。
  - 仮のディレクトリそのものを作れない形（`TMPDIR` を存在しないディレクトリにした clone）: 直す前は panic で、doctor が defect として拾っていた。直した後は、pass・pass・fail の defect（終了コード 1）で、linter ごとの「起動していない」が直し方に出る。
  - 仮のディレクトリは作れて、中の試し打ちのファイルを用意できない形: 直す前は、その linter を飛ばして pass・pass・pass の implemented（終了コード 0）だった。直した後は、pass・pass・fail の defect（終了コード 1）。
  - 試し打ちを用意できる形: 変わらず pass・pass・pass。
- 確認方法: 判定表は、linter のディレクトリを作る場所にファイルが在って作れない linter と、同じ仮のディレクトリで動く linter を対にし（前者だけが文を持ち、後者は `works`）、仮のディレクトリを作れない形と linter が 1 つも無い形（言うことが無い）を対にした。
  `TMPDIR=/nonexistent-dir` の clone では、3 つの linter それぞれの「起動していない」が直し方に出る defect になる（Organizer が確認した）。
- 出どころ: 2026-10-21。docs/doctor.md を照らし直した Worker の報告（C32 が試し打ちの用意ができない linter を黙って飛ばす）を Organizer がコードで確認し、割り当てた。方針は Worker が決め、Organizer が検収で決定の記録を求めた。

# 時間切れの扱いから漏れた経路（C32 の試し打ちと tracked）も、時間切れを別の原因にしない

- 症状（実測）: 2026-10-21、main の ea5053e を build した実行ファイルで確認した。25 秒眠ってから終了コード 0 で終わる偽の `taplo` を PATH の先頭に置いて `harness doctor --local --json` を回すと、
  C32 は動作 fail の defect で、直し方は「taplo が、指摘の無い試験用のファイルで終了コード 1 を返した（起動できない・道具が壊れている）: taplo が 20 秒で終わらなかった」だった。evidence の `probe.taplo` は `cleanExit: 1, flawedExit: 1, works: false`。
  原因は、試し打ちが `crates/agents-harness/src/lint/launch.rs` の `run_linter_in`（上限 20 秒）を通り、時間切れを終了コード 1 と文に丸めて返していたこと。もう 1 つは `common::tracked` で、`process::git::ls_files` が git の失敗も時間切れも `None` で返すため、
  時間切れが「追跡していない」に変わっていた（コードを読んで見つけた。T01・T02・C01・C02 が使う）。
- 決定:
  - `tracked` は、doctor の runner（`common::run`）で `git ls-files --error-unmatch` を起動し、`Result<bool, String>` を返す。`Err` は時間切れで、読む人が打つ形のプロセスを持つ。`process::git::ls_files` と `process::git::git` は変えない（template・doc からも呼ばれ、戻りの形を変えると呼び出し側が変わる）。
    runner を通すので、全プロセスを時間切れにして項目を回す試験（`every_item_that_starts_a_process_reads_a_timeout_as_a_timeout`）が、これらの項目にも届く。
  - 呼び出し側は、時間切れを「追跡していない」と数えず、その追跡に依る欄だけを確認しない欄にする（`common::timed_out_cell`）。T01 は設定ファイルの追跡の時間切れを、すでにある `git check-ignore` の時間切れと同じ扱いにする（`log/.gitkeep`・`tmp/.gitkeep` の追跡は evidence にだけ出るので、時間切れなら null）。
    T02 は設定を、C01 は設定を、C02 は追跡していない symlink が無いときの設定を、確認しない欄にする。直し方には「置いて追跡する」「追跡する」を出さない。ファイルが無い・追跡していない symlink が在る、のように git の答えに依らない指摘は、時間切れで隠さない。
  - 4 項目とも、追跡に依らない欄（T01 の実体、T02 の実体と動作、C01 の実体と動作、C02 の実体）が残るので、確認できる欄が 1 つも無くなる形は起きない。
  - C32 の試し打ちは、`run_linter_in` が時間切れを `timed_out` で返し（`harness lint` へ返す終了コード 1 と文は変えない）、`probe` が回ごとの終了コードを `Option` で返す。打ち切った回は終了コードを持たない。
    不具合が決まるのは、指摘の無いファイルが 0 でない終了コードで終わったとき、または両方 0 のとき。それ以外で打ち切った回があれば、分からない。linter ごとに、動く・不具合・分からないの 3 つに分け、
    不具合が 1 つでもあれば動作は fail（C05・C06 と同じく、誤りは時間切れに隠さない）、なければ分からないものがあるとき確認しない欄、なければ従来どおり。
  - 理由の秒数は、試し打ちの上限（20 秒）を出す（`timed_out_cell_after`）。60 秒と書くと実際と食い違う。
  - 道具が入っていない linter があり、試し打ちの時間切れもあるとき、動作は missing でなく確認しない欄にする。理由は、時間切れの事実を `notCheckedHere` に残すため（missing にすると、直し方に時間切れを足すか、事実を捨てるかになる）。
    項目の状態は、実体の欄が missing なので変わらない。
  - T03 は、確認した欄が 1 つも無い行のうち、evidence に `timedOut` が在る行を、実装の誤りとは言わず別の文で言う（外のプロセスの時間切れで確認した欄が無い・実装の誤りではない・回し直す）。
    確認した欄が 1 つも無い行を defect にする規則（ユーザの決定）は変えず、T03 も fail のままにする。時間切れでない行は今までどおり「実装の誤り」と言う。
- 理由と却下した案:
  - `process::git::ls_files` の戻りを `Result` に変える案は採らない。doctor の外（template・doc・同期・検査器）の呼び出しが 10 か所以上あり、どれも時間切れと失敗を同じに扱ってよい。doctor の runner は時間切れを別に返す形をすでに持つ。
  - 時間切れを「追跡している」と数えて通す案は採らない。分からないものを通すと、実際に追跡していないファイルを隠す。確認しない欄にして、分からないと言う。
  - C32 の時間切れを fail にする案は採らない（前の決定が却下した形で、マシンの負荷で終了コードが変わる）。
  - T03 の規則を緩めて時間切れの行を指摘しない案は採らない。ユーザの決定は、確認した欄が無い行を doctor の誤りとして defect にすること。文だけを、原因に合わせる。
- 確認方法: 単体テストで、時間切れの形と本当の形を対にした。C32 は `Probed` の判定（打ち切った回・不具合・動く）と `probe_problem`、`run_linter_in` の打ち切りと本当の終了コード 1。T01 は `counted`、T02 は `cells_of` と `remediation_of`、
  C01 は `configured_cell` と `remediation_of`、C02 は `tracked_evidence` と `configured_cell`、T03 は時間切れの行と時間切れでない行。`every_item_…` は T02・C01・C02 を足し、`tracked` を時間切れに戻すと落ちることを確認した。
  ビルドした実行ファイルで、偽の `taplo`（25 秒眠る）では C32 の動作が確認しない欄（理由は「taplo が 20 秒で終わらなかった」、`probe.taplo` は `timedOut: true`）、終了コード 1 で終わる偽の `taplo` では今までどおり動作 fail。
  `git ls-files -s` だけ 70 秒眠る偽の `git` では、T14 が defect で T03 が「外のプロセスの時間切れで確認した欄が 1 つも無い」と言い、「実装の誤り」とは言わない。
- 出どころ: 2026-10-21。前の時間切れの決定の Worker（`tracked` の時間切れ）と C32 の試し打ちの決定の Worker（20 秒の時間切れ）の報告。Organizer が偽の `taplo` で C32 を再現し、T03 の取り違えを偽の `git` で再現して範囲に足した。

# C04 は固定したバージョンが入っていない clone で guard を起動せず実体の欄を fail にする

- 症状（実測）: 2026-10-21、main を build した実行ファイルと mise 2026.8.10 で、固定が v2.11.1 の派生の clone（scratch に作った clone）に、空の `MISE_DATA_DIR` と mise の呼び出しを記録する包みを使って
  `harness doctor --local --json` を回した。C04-claude と C04-codex の試し打ちが、配線の command の届けた bootstrap を起動し、bootstrap が `mise where` の失敗の後に
  `mise install github:Vaduz/agents-harness@v2.11.1` を 2 回（C04 の 2 項目の分）呼んで、固定したバージョンを GitHub の Release から入れた。`--local` を付けても入れた。
  同じ run の中で、T08・T10・C05・C06・C07・C09・C10・C11・C32 の 9 項目は「固定したバージョンが入っていない」と defect を報告し、C04 だけは入れた後の状態で implemented になった。
  次の run では 9 項目が implemented に変わった。
- 決定: package の形の clone で `harness_install().problems` が空でない（固定したバージョンを起動できない）とき、C04 は配線の command を起動しない。実体の欄を fail にし、動作は確認しない欄にして、
  理由は C05・C11 と同じ文（`env_cascade_reason`）、直し方は `env_remediation`（`mise install` を打つ）を出す。evidence には `treeForm` と `env` を足し、`probe` は出さない。設定の欄は配線の中身で決めたまま変えない。
  直し方に、配線の matcher と呼び先を直す文は足さない（呼び先は在るので）。固定したバージョンが入っている clone と、ハーネスのリポジトリは変わらない（guard を起動して deny を見る）。
- 理由と却下した案:
  - 点検が入れない規則は既に在る（languages.md の「道具を入れるのはセッションの頭だけ」、`src/agents_harness/harness-tools.toml` の注釈、`doctor --local` の「ネットワークに依る観測をしない」）。C05・C07・C11 などは起動の前に `harness_install().problems` を見ていて、C04 だけが見ていなかった。
  - 実体の欄の意味は、C05・C07・C11 に合わせて「固定したバージョンを起動できること」を含める。C04 だけ別の欄（動作を確認しない欄で実体は pass）にする案は、他の 9 項目が fail を報告する同じ原因を、C04 だけが違う欄で言うことになるので採らない。
  - bootstrap に「入れない」引数（環境変数）を足し、C04 がそれを付けて起動する案は、配線の command をそのまま起動する決定（→ [派生の clone の確認は固定したバージョンの bootstrap を通して行う](#派生の-clone-の確認は固定したバージョンの-bootstrap-を通して行う)）に反し、
    本物の hook の経路が起動する形と違う形を確認することになるので採らない。bootstrap は変えない（hook の経路で入れるふるまいは残す）。
  - 入れた後に判定し直し、全項目を同じ状態で判定する案は、点検が入れないという規則に反するので採らない。
- 欄・状態・終了コードの変化: 固定したバージョンが入っていない clone の C04-claude・C04-codex は、直す前は pass・pass・pass の implemented（入った後の状態）、直した後は pass・fail・確認しない欄の defect。
  ほかの 9 項目は変わらない（範囲の外）。入っている clone は変わらない。
- 確認方法: 判定表 `c04_does_not_install_the_pinned_version`（tests/doctor/c04.rs）が、固定したバージョンが入っている clone（guard を起動して deny）と、`installs` を消した clone（pass・fail・確認しない欄の defect、`probe` が無い）を対にし、
  mise の呼び出しを記録する包みで `install` の呼び出しが無いこと、2 回続けて回して欄と状態が同じことを確認する。C04 の変更を戻すとこの判定表は落ちる。
- 出どころ: 2026-10-21。Organizer が別の変更の検収で、空の `MISE_DATA_DIR` で回した後に固定したバージョンが入っていたことを見つけ、mise の呼び出しを記録して再現した。方針は Worker が決めた。

# GH-token は jdx/mise-action のバージョンと persist_github_token で、前の工程が token を後の工程へ書き出すかを決める

- 症状（実測）: 2026-10-22、main を build した実行ファイルで、派生リポジトリの main の scratch の clone に `[github] workflows = true` を置き、その clone の linters.yml の入れる工程を 2 つの形にして `harness doctor --local --json` を回した。
  形 A は `jdx/mise-action@v4`（`install: false`）の後の、bootstrap を起動する工程の env に `GITHUB_TOKEN: ${{ secrets.AGENTS_HARNESS_READ_TOKEN }}` だけを置く形、形 B は A の action を `@v5` にした形。
  どちらも GH-token は defect で、理由は「前の工程の jdx/mise-action が workflow 自身の token を後の工程の MISE_GITHUB_TOKEN に書き出すのに、入れる工程の env に MISE_GITHUB_TOKEN が無い」だった。
  この文は v4 の前提で、v5 の形では事実と合わない。jdx/mise-action の Release の v5.1.1（2026-10-04）は、token を後の工程へ書き出さない既定に変え（Fixed）、`persist_github_token` の入力（既定 false。true で書き出す。token の値を渡すと、その token を書き出す）を足した（Added。Breaking Changes）。
  直後の 2026-10-22 に、届ける seed の `checks.yml.seed` も `jdx/mise-action@v5` になった。
  手元の測定（2026-10-22、mise 2026.10.17、キャッシュと設定の置き場を空にし、token の変数を外した環境）: private の `github:Vaduz/agents-harness` への `mise latest` は、token が無いと 404 になり、
  `MISE_GITHUB_TOKEN`・`GITHUB_API_TOKEN`・`GITHUB_TOKEN` のどれに無効な値を置いても 401 になる（3 つとも読まれる）。CI で形 B が通るかは測っていない（Actions の無料枠が 11 月 1 日まで使えない）。
- 決定: 前の工程の jdx/mise-action ごとに「token を後の工程へ書き出すか」を決め（`Export`）、job の判定はその結果で分ける。
  - 先に `uses` のバージョンが決める。`@vN`・`@vN.M`・`@vN.M.P` だけ読む（動くタグは今指しているバージョンで読み、`@v5.0` は 5.0.1、`@v5.1` は 5.1.2）。v4 まで、v5.0.x、v5.1.0 は「書き出す」。`persist_github_token` はこれらのバージョンには無い入力（v5.1.1 で足された）なので、書いてあっても無視する（`@v4` に `persist_github_token: false` を書いても、v4 は書き出す）。
  - v5.1.1 以降（`@v5` を含む）は `persist_github_token` が決める。書いていなければ「書き出さない」。`true`・workflow 自身の token（`${{ github.token }}` など）は「書き出す」、`false` は「書き出さない」。secret の参照は、後の工程が `MISE_GITHUB_TOKEN` として得るが入れる工程の env には無い形なので、数えない。それ以外の値も数えない。
  - commit の SHA・branch・`@` の無い形・メジャーバージョンが 6 以上はバージョンを読めない。`persist_github_token: true` だけは、どのバージョンでも書き出すので「書き出す」、それ以外は数えない。
  - 前の工程に jdx/mise-action が複数あれば、1 つでも「書き出す」なら「書き出す」、そうでなく読めないものがあれば最初の 1 つの理由で数えない、全部「書き出さない」なら「書き出さない」。
  - 「書き出す」: 今までどおり（入れる工程の env に `MISE_GITHUB_TOKEN` が無ければ fail。理由の文は「v5.1.0 まで、または persist_github_token が true」を添える）。
  - 「書き出さない」: 前の工程の jdx/mise-action が無い形と同じに、`GITHUB_API_TOKEN`・`GITHUB_TOKEN` も見る。値が workflow 自身の token なら fail（今までどおり）。secret なら、数えない（理由は「CI で通るかは測っていない」）。
    token の変数がどこにも無く、GitHub の用意した runner なら fail（後の工程に token が無い。理由の文は「書き出さず」と言う）。runner が GitHub の用意したものと読めなければ数えない。
  - 入れる工程の env の `MISE_GITHUB_TOKEN` が secret なら、どのバージョンでも pass（変えない）。入れる工程が jdx/mise-action 自身の形、`with.github_token` だけの形、job か workflow の env だけの形は、今までどおり数えない。
  - `--json` の evidence の jobs に `miseActionExportsToken`（`writes`・`keeps`・`undecided`。前の工程に jdx/mise-action が無ければ null）を足す。直し方の文は変えない（入れる工程の env に `MISE_GITHUB_TOKEN` を置く形は、どのバージョンでも通る）。
  seed の後の工程（`bootstrap sync --check`・`lint --install`・`lint`・`check`・`doctor`）が token を要るかは、コードで調べた。bootstrap は固定したバージョンを `mise where`（入れた置き場を引くだけで、ネットワークを使わない）で探し、無いときだけ `mise install` する。
  `lint --install` は、mise が解決できない道具だけを `mise install` する。どちらも、token の工程の `mise install` が全部入れた後は、API を呼ばない。API を呼ぶのは、doctor の T13 の `mise latest` と、ネットワークに依る観測（確認しない欄にする項目）だけで、token が無いと T13 は「最新の Release を引けない」で確認しない欄になる（失敗にならない）。
  seed は変えない。
- 理由と却下した案:
  - v5 の形で形 B（`GITHUB_TOKEN` に secret）を pass にする案は採らない。mise が 3 つの変数を読むことは手元で測ったが、CI で、action の工程の後に、secret の PAT が `GITHUB_TOKEN` として効くかは測っていない（動かしていないものを pass にしない）。11 月 1 日以降に CI で測ってから、pass にするかを決める。
  - 形 B を fail のままにする案は採らない。理由の文が事実と合わず（書き出さない既定なのに「書き出すのに」と言う）、通りうる形を確認した失敗と言ってしまう。
  - バージョンを読めない形（commit の SHA など）を今までどおり fail にする案は採らない。SHA で固定した action は、v4 かどうかを読めず、確かな形だけを拾う方針（前の決定）に反する。今まで fail だった SHA 固定の v4 は、数えない形になる。
  - v5 の「書き出さない」で token の変数が無い形を数えない形にする案は採らない。jdx/mise-action が無い形で同じ形を、前の決定が fail にしており、private の Release を token 無しで取れない根拠（上の 404）も同じ。
  - バージョンの範囲を `with.install` や mise のバージョンで細かく分ける案は採らない。Release の記述で決まるのは action のバージョンと `persist_github_token` だけ。
- 欄・状態・終了コードの変化: v4（と v5.1.0 まで）の形は変わらない。v5.1.1 以降で入れる工程の env に `MISE_GITHUB_TOKEN` が無い形は、直す前は一律 fail の defect（理由が事実と合わない）、直した後は、`GITHUB_TOKEN` に secret があれば数えない（読める job が他に無ければ項目は skipped）、
  token の変数が無い GitHub の用意した runner は fail の defect、workflow 自身の token は fail の defect。commit の SHA で固定した action は fail から数えない形に変わる。
- 確認方法: 判定表 `gh_token_mise_action_versions`（tests/doctor/gh_token.rs）が、v4 と v5（`@v5`・`@v5.1`・`@v5.1.1`・`@v5.2.2`）、境目（`@v5.0.1`・`@v5.1.0`）、`persist_github_token`（true・false・secret・文字。入力が無いバージョン v4・v5.0.1・v5.1.0 に書いた形と、効くバージョン v5.1.1 以降に書いた形を対にした）、読めないバージョン（SHA・v6）、workflow 自身の token、元の形（v4 と v5）を job として並べ、
  判定と、理由が「書き出す」と言うかを対で見る。単体テスト `gh_token_action_versions`・`gh_token_export_of_actions` がバージョンの読みと複数の action の合わせ方を見る。「書き出さない」の分岐を「書き出す」に戻すと、形 B が fail になって落ちることを確認した。
- 出どころ: 2026-10-22。Organizer が jdx/mise-action の Release の記述を読み、派生リポジトリの scratch の clone で形 B を再現した。方針は Worker が決めた。
- 後の決定が変えた点: job の token が渡る工程（前の工程の jdx/mise-action が書き出す形と、workflow 自身の token を渡す形）は pass に替わった。token を後の工程へ書き出すかの決め方は変わらない。（→ [GH-token は job の token が渡る工程を pass にし、GitHub の用意した runner の token 無しは fail のままにする](#gh-token-は-job-の-token-が渡る工程を-pass-にしgithub-の用意した-runner-の-token-無しは-fail-のままにする)）

# InstructionsLoaded の記録は 1 件を 1 回の write で書き、混ざった行は読まず、そのセッションに行が無いことを事実としない

- 症状（実測）: 2026-10-22、このマシンの 5 つの clone の `log/agent/*.instructions` を調べると、18 ファイルのうち 8 ファイルに、2 件の記録が 1 行に混ざった行が計 10 行あった。
  混ざるのはどれも同じ秒の CLAUDE.md の行と AGENTS.md の行で、2 通りある。形 X は、CLAUDE.md の行に AGENTS.md の行が続き、その後に空の行がある。形 Y は、AGENTS.md の行の最後の項目に
  CLAUDE.md の行が改行なしで続き、その後に空の行がある。main の 3d963fd を build した実行ファイルで、記録だけを差し替えて C01 を見ると、形 X は動作の欄が fail（項目は defect）、
  形 Y は動作の欄が確認しない欄、同じ 2 件を 1 行ずつにすると pass だった。形 X は、`parse` が行の頭の 3 項目だけを読んで AGENTS.md の記録を落とし、形 Y は CLAUDE.md の
  `session_start` の記録を落とすために起きる。混ざった行が最新のセッションにある clone では、commit 前の検査の `doctor` の工程と、`every_item_that_starts_a_process_reads_a_timeout_as_a_timeout`
  （clone 自身の `log/agent` を読んで C01 を回す）が落ち、commit できなかった。
- 原因（コードと実測）: `crates/agents-harness/src/hooks/instructions_loaded.rs` の `append_line` は `writeln!(handle, "{line}")` で追記していた。`writeln!` は文面と改行を 2 回の write に分けて渡す（`File` は
  バッファを持たない）。Claude Code は CLAUDE.md の hook と AGENTS.md の hook を同じ時刻に起動し、2 つのプロセスが同じ `<session_id>.instructions` を追記で開く。追記の位置は write ごとに
  ファイルの末尾に決まるが、1 件の 2 回の write の間に相手の write が入れる。2 件の文面が続けて書かれ、その後に 2 つの改行が書かれると、1 行に 2 件が混ざり、空の行が 1 つ残る。
  先に文面を書いたのが CLAUDE.md の hook なら形 X（最初の行の最後の項目は空）、AGENTS.md の hook なら形 Y（最初の行の最後の項目に、相手の行の時刻が続く）で、同じ原因の 2 つの並びである。
  `writeln!` を 8 本の thread が同時に 25 行ずつ追記する試験を、直す前の書き方に戻して 3 回回すと、3 回とも形 Y と同じ行（例: `150<TAB>CLAUDE.md<TAB>include<TAB>CLAUDE.md75<TAB>AGENTS.md<TAB>include<TAB>CLAUDE.md`）が出た。
- 決定:
  - hook は、1 件の行と改行を 1 つの文字列にして `write_all` の 1 回で書く。追記で開いたファイルへの 1 回の write になり、ほかのプロセスの write が間に入らない。
  - 古い行を落とす処理は、ファイルをその場で切り詰めない。残す行を別の名前のファイルに書き、記録の上に rename で置く。別の名前は、プロセスの id と呼び出しごとの番号で決める（プロセスの id だけにすると、同じプロセスの thread が同じ名前を使い、書きかけのファイルを別の呼び出しが置き換えて、空の行が残る。同時追記の単体テストが、直す前は 300 回のうち 32 回落ち、直した後は 1000 回のうち 0 回だった）。追記する側が、切り詰めた後のファイルへ書いた行を上書きされることがなくなる。
    読んでから置くまでの間に追記された行は失われうるが、それは 1 セッションの行数が 200 を超えたときだけで、そこまでは行かない。
  - C01 の読み側は、hook がちょうど 4 つのタブ区切りの項目で書く形と先頭の数に合う行だけを読む。それ以外の空でない行は使わず、そのセッションに `unreadable` を立てる。空の行は何も言わない
    （混ざりの 2 つの改行が残したもの）。2.14.1 までのバージョンが書いた記録は、派生リポジトリにも既にあるので、読む側で扱う。
  - 決める側は、`unreadable` のセッションに行が無いことを事実としない。開始時に CLAUDE.md を読んだ最新のセッションが、読める行で AGENTS.md を読んだと示せば pass（読める行は、読まれたことは言える）。
    AGENTS.md の行が読める行に無く、読めない行があれば、読まれなかったとは言えないので、動作の欄を確認しない欄にする（`notCheckedHere` に理由）。CLAUDE.md の開始が読める行に無い新しいセッションに
    読めない行があるときも同じで、その行が開始だったかもしれないので、古いセッションに代わりを尋ねない。fail にするのは、読めない行が無いセッションで AGENTS.md の行が無いときだけ。
    確認しない欄にしてよい 3 つの理由の 3 つ目（履歴に依る観測）に当たり、新しい理由は足さない。remediation は空で、終了コードは変わらない。
  - 単体テスト `every_item_that_starts_a_process_reads_a_timeout_as_a_timeout` は、C01 が読む記録の置き場を空のディレクトリにして回す（`common::record_root()`）。clone 自身の記録は、セッションごとに
    変わるので、結果を決めない。CI の clone には記録が無い状態と同じにする。
- 理由と却下した案:
  - 混ざった行を 2 件の記録に分け直す案は採らない。形 X は 7 項目の行で分けられるが、形 Y は最初の行の 4 つ目の項目（取り込んだファイル）が 2 つ目の時刻に続き、パスと時刻の境が一意に決まらない
    （パスは数字で終わりうる）。C01 は確かな記録から判定する方針で作ってあり、推し量って fail か pass を出すと、事実と違う答えを出しうる。
  - 読めない行を飛ばすだけにする案は採らない。形 Y では CLAUDE.md の `session_start` が読めず、そのセッションが飛ばされて古いセッションが決める。古いセッションの NotLoaded は、新しいセッションが
    AGENTS.md を読んだ事実と食い違う。飛ばすだけでは、形 X も、AGENTS.md の行が読めないために fail になる。
  - 記録のファイルを排他制御（ロック）する案は採らない。hook は止めない側で、待たせない。追記の 1 回の write は、ロックなしで混ざらない。
  - `times-*.jsonl` に追記する `crates/agents-harness/src/checks/run.rs` の `record` も `writeln!` を使う。同じ問題は、同じ clone で検査を同時に 2 つ回したときに起きうる。この決定の範囲には入れず、別に扱う。
- 欄・状態・終了コードの変化: 形 X は動作の欄が fail から確認しない欄（項目は defect から implemented）、形 Y は確認しない欄のまま（理由が「記録がまだ無い」「最後に変える前」でなく、読めない行になる）。
  同じ 2 件を別々の行にした記録、読める行だけの記録の判定は変えない。
- 確認方法: 単体テスト `lines_appended_at_the_same_moment_do_not_mix`（同時に追記しても全行が欠けず、混ざらない。`writeln!` に戻すと落ちる）、`parse_reads_only_the_lines_of_the_four_fields`・
  `parse_does_not_split_a_line_that_two_records_were_mixed_into`・`decide_does_not_read_an_unreadable_line_as_an_absent_one`（c01_record.rs）、判定表
  `c01_a_line_that_two_records_were_mixed_into_is_not_a_failure`（tests/doctor/c01.rs。形 X・形 Y・別々の行・読めない行つきの NotLoaded の対）。
- 出どころ: 2026-10-22。このマシンの別の作業の commit が、C01 と上の単体テストで止まったという報告。Organizer が 5 つの clone の記録を読んで混ざった行を見つけ、scratch の clone で再現した。

# C07 は固有ケースが 0 件のあいだ 3 欄とも missing にする

- 症状（実測）: 2026-10-24、main の 6991990 で、`bootstrap check-derived`（ja・en）が終了コード 1 で落ちた。(a) ハーネスの形と (c) `.agents/*` を無視する派生の形で、doctor が終了コード 1・defect 0 を返し、
  partial の項目は C07・C31・C32 の 3 つだった。判定表の許し（`EXPECTED_PARTIAL`）は C31・C32 だけだった。CI の最後の run は 2026-10-16 で、doctor が partial で終了コード 1 を返す形が入った前
  （2026-10-19、「doctor の判定は項目の状態 6 つと欄の値 4 つで返す」の決定）だったので、気づけていなかった。同じ食い違いは `docs/install.md` の「新しく作る」の 3 にもあった。
  手順は「`harness check` と `harness doctor` が通るのを確認してから commit」と書いていたが、init しただけの clone は C07 が partial になり、doctor が終了コード 1 を返した。
- 原因: C07 は、seed の判定表（`.config/agent-harness-cases.toml`）が在るだけで設定の欄を pass にし、固有ケースが 0 件のときは pass・pass・missing の partial にしていた。
  「項目の状態 6 つ」の決定は、使われていない項目（設定が空・seed が無い）を 3 欄とも missing とし、「init しただけの clone は missing と skipped だけで 0」と定めている。C07 の seed はユーザの作業ではなく、
  C07 だけがこの決定に合っていなかった。
- 決定: guard-cases が終了コード 0 で終わっても、固有ケース（config と owner の合計）が 0 件なら、C07 は 3 欄とも missing（`not_set_up`）にする。終了コードは 0 になる。直し方（`[guard] name` を決めて固有ケースを書く）は変えない。
  1 件以上回れば pass・pass・pass のまま。guard-cases が落ちる・見出しが読めない・導入に問題がある・時間切れの行は変えない。
  - 6 つの状態と終了コードの規則は変えない。変えるのは C07 の 0 件の行き先だけで、既存の規則に合わせる。
  - 許し（`EXPECTED_PARTIAL`）は C31・C32 のままにする。道具が入っていないだけのマシンで終了コード 1 になることは、上の決定でユーザが決めている。
  - `docs/install.md` は、道具を入れる手順（`mise install`、Rust のリポジトリでは `harness coverage --install`）を足し、「doctor が通る」を終了コード 0 と書く。
- 理由と却下した案:
  - `EXPECTED_PARTIAL` に C07 を足す案（check-derived だけを通す）は採らない。派生リポジトリのユーザが init した直後に打つ doctor は終了コード 1 のままで、`docs/install.md` との食い違いが残る。C07 が決定と食い違っていることも隠れる。
  - 固有ケースが 0 件のときも pass・pass・pass にする案は採らない。何も確認していないものを合格にすることになる（「固有の guard の判定表の点検は、固定したバージョンの guard-cases の終了コードと件数で決める」の却下理由と同じ）。
  - C31・C32 を終了コード 0 に直す案（確認しない欄にする）は採らない。「項目の状態 6 つ」の決定が却下している。
- 欄・状態・終了コードの変化: 固有ケースが 0 件の C07 は pass・pass・missing（partial・終了コード 1）から、missing・missing・missing（missing・終了コード 0）になる。
- 確認方法: `bootstrap check-derived` の ja と en が終了コード 0。判定表は、統合の `init_derived_tree_without_specific_cases_is_not_set_up`（seed のままの init した clone で 3 欄 missing）と、1 件書いた clone で 3 欄 pass になる
  `init_derived_tree_items` の対（tests/doctor/derived_tree.rs）、単体の `the_unlaunchable_install_and_the_run_with_no_case_have_their_cells`（c07.rs）。修正を戻すと前者が落ちることを確認した。
- 出どころ: 2026-10-24。別の Worker が、CI でテストを回さない件の作業中に見つけ、Organizer が自分の clone で再現した。設計は Organizer が承認した。

# doctor の判定表は tests/doctor.rs を入口にして、項目か群ごとのファイルに分ける

- 症状（実測）: 2026-10-25、main の 802c3c9 で、tests/doctor.rs は 10,191 行で `#[test]` が 157 個あった。tests/ の下で 2 番目に大きいファイルの 4.4 倍である。節の見出しのコメントは 21 個で、見出し「GH-token」の節は GH-token の対のほかに C01・C03〜C09・C11・C24 と init の対を持つなど、見出しと中身が合わなかった。clippy の `too_many_lines` は 8 個の関数を報告した（最長は 185 行）。複数の Worker が同じ時期にこのファイルへ対を足し、項目の対は名前で検索しないと見つからなかった。
- 決定: tests/doctor.rs を入口として残し、対を tests/doctor/ の下の 30 余りのファイルに分ける。ファイルは項目か項目の群ごとに持ち（T01・T09・C08・C31 など）、複数のファイルが使う道具は `support` に置く。落ちる例は落ちない例と同じファイルに置く。テストの実行ファイルは `doctor` の 1 つのままで、入口の `mod` に `#[path = "doctor"]` を付けて下のファイルをその module にする。100 行を超える関数は、対の単位の関数に分け、`#[test]` の関数は分けた関数を順に呼ぶだけにする。
- 理由と却下した案:
  - tests/doctor_t09.rs のように tests/ の直下へ別のファイルを置く案は採らない。Cargo はそれぞれを別の実行ファイルにするので、`cargo test --test doctor`（check --harness の rust の工程・`harness doctor-cases`）が判定表の一部しか回さなくなる。`harness-features.toml` の `cases` や help・文書が名指す tests/doctor.rs と実行ファイルの名前 `doctor` も変わる。
  - tests/doctor/main.rs へ移す案は採らない。パス tests/doctor.rs を名指す 29 か所を書き換えることになる。
  - 長い関数を複数の `#[test]` に分ける案は採らない。テストの名前の一覧と件数が変わり、判定表の名前を指す記録（この文書など）も壊れる。
- 欄・状態・終了コードの変化: 無い。`cargo test --test doctor` の件数は 157 のままで、名前の一覧は module の接頭辞（`cases::<ファイル>::`）を除いて前と同じである。
- 出どころ: 2026-10-25。ユーザの指示「リファクタリングを実施」から、Organizer が測って作った作業を Worker が実装した。

# コードの大きさの検査の点検は項目 C35 にし、道具の要る言語だけ道具を見て、派生リポジトリでは size の工程の有無も見る

- 症状（実測）: 2026-10-26、main の 10ae35ae、target/debug/harness。`harness doctor` の 46 の項目に、`harness size` を見る項目が無かった。テストのカバレッジには C34 があり、
  設定の値が読めるか・測る道具が在るか・道具が起動するかを見る。派生リポジトリで size を使う（commit 前の検査に工程を書く）かどうかも、点検からは見えなかった。
- 決定: 項目 C35 を足す（重要度 2・親 C31。C34 と同じ位置）。欄は C34 の分け方に、工程の条件を足した形にする。
  - 設定の欄: `[size.exempt]` の行が全部、空でない文字列の理由を持つ。`[size.<言語>] args` が全部、文字列の並び。限度（`file_lines`・`function_lines`・`arguments`）は見ない。
    型の違う値は設定の読み手が既定値に倒して T02 が報告するので、同じことを 2 度言わない。派生リポジトリでは、固定したバージョンの実行ファイルを起動できること（C32・C34 と同じ条件）と、
    `[git.pre_commit] steps` に size を回して止める工程が在ることも見る。
  - 実体と動作の欄: 在る言語（`languages::size::SIZES` の行が有効なもの）ごとに、道具が在るか・版を聞いて起動するかを見る。Rust は `cargo` と、その toolchain の clippy の component
    （`cargo clippy --version` が 0 以外で終わるのは component が無い扱い。`size` の測り方が言う「cargo clippy が無い」と同じ）。TypeScript は bun と、clone の `typescript` の package
    （5 系か 6 系。違えば不具合で、`size` が断るのと同じ）。聞くのは版だけで、測定そのもの（clippy や検査器の実行。clippy の上限は 1800 秒）はしない。上限は 20 秒。
  - 道具が要るのは、道具を使う項目をその言語で判定するときだけ。Rust は関数の長さと引数だけが clippy を使うので、その 2 項目を判定しない設定では、cargo も要らず、その言語は道具の条件を持たない。
    TypeScript は、どの項目も検査器が要る。
  - 工程は、`bootstrap` か `harness` の直後に語 `size` が在る `cmd` を、シェルが語に分けるのと同じに分けて探す。`--no-gate` は一覧にして 0 で終わり何も止めないので、数えない。
    工程が無ければ `missing`（項目は `partial`、終了コードは 1）。`[git.pre_commit] steps` が空のとき（C13 が言う）と、commit 前の検査を切っているときは、確認しない欄にする
    （init しただけの clone を終了コード 1 にしない）。ハーネスのリポジトリは、自分の検査（`check --harness`）が工程を持つので、工程の条件を持たない。
  - 状態は C34 と同じ。`[size] enabled = false` なら `disabled`。測る言語が無ければ `skipped`（設定の欄がすでに `fail` なら `defect`）。道具が入っていないときは `partial`。
  - 機能の登録簿に `code-size` を足し、C35 を挙げる。
  - CI の seed に工程は足さない。`size` に導入の口は無く（clippy は toolchain の component、typescript は clone の依存で、どちらもハーネスが入れる道具ではない）、CI は `check` が steps の size の工程を回す。
    道具が無ければ、1 行出して通り、点検の C35 が `partial` にして入れ方を出す（Node の項目の依存が無いときと同じ）。
- 理由と却下した案:
  - 工程が無いのを `fail` にしない理由: 欄の値の意味で、設定を埋めるまで成り立たないものは `missing`。`defect` にするのは宣言そのものの壊れだけで、size を使わないと決めたリポジトリを不具合にしない。
    `missing` は `partial` で終了コード 1 になり、道具が無いときと同じ重さになる。
  - 限度の型を C35 で見ない理由: T02 が報告するものを、別の項目が重ねて報告すると、直し方が 2 か所に出る。範囲の制限が無い（0 以下も意味を持つ）ので、C34 の `min_changed` のような範囲の検査も要らない。
  - Rust の clippy を、cargo が在っても `missing` にした理由: 道具そのものが起動しても、その言語の測定が全部は動かないことを、C34 の llvm-tools と同じ形で言うため。聞いて 0 以外で終わった原因の細分
    （component が無い・cargo が壊れている）は、測り方も区別しないので、区別しない。
  - 却下した案: C34 の項目に size を足す形（機能が別で、状態も `disabled` の条件も別になる）。`size --install` を足して CI に置く形（範囲の外。判定と測り方は変えない）。工程の有無を見ない形
    （commit 前の runner は言語を知らず、書かなければ何も測らない。それが見えない点検は、使われていない機能を「実装されている」と言う）。
  - 失うもの（受け入れた）: 工程の判定は `cmd` の文字列の読みで、`bootstrap` と `harness` 以外の名前（自作の wrapper）で size を回す工程は、見つけられず `missing` と言う。直し方は名前を直接書くこと。
- 出どころ: 2026-10-26。ユーザの決定（2026-10-25。止め方はカバレッジと同じ形で、派生リポジトリが `[git.pre_commit] steps` に工程を書き、点検にも項目を足す）の残り。欄の分け方・状態・直し方の文は Worker の案。

# C04 は PreToolUse の先頭の block ではなく、ハーネスの hook を持つ最初の block を点検する

- 症状（実測）: 2026-10-29、v2.23.0 の実行ファイル、使い捨ての空のリポジトリ。`.claude/settings.json` の PreToolUse に、matcher が `Bash` の派生リポジトリの block を 1 つ置いて commit し、`harness init --language ja` を打った。
  init は終了コード 0 で、PreToolUse は「1 つ目: matcher `Bash`、派生リポジトリの hook」「2 つ目: matcher `Bash|Write|Edit|MultiEdit|NotebookEdit`、`bootstrap hook guard`」の並びになった。`bootstrap doctor` は終了コード 1 で、
  C04-claude だけが defect（設定・実体が fail）だった。原因は 2 つ。`check_pretooluse` が最初の block だけを取り出していたこと。`merge_hooks` が、ハーネスの hook を先に置くのは同じ matcher の block の中だけで、
  matcher の違う block は派生リポジトリの block の後ろに足していたこと。手で並べ替えても、次の sync が派生リポジトリの block を先頭に戻した。
- 決定: C04-claude と C04-codex は、PreToolUse の block のうち、command が bootstrap（か前のバージョンの bootstrap）を指す hook を持つ最初の block を「対象のブロック」として点検する。そのような block が無ければ最初の block を点検する。
  対象のブロックに、ハーネスの hook と派生リポジトリの hook が並んでいるとき（同じ matcher の block に sync が混ぜた形）は、ハーネスの hook だけを「対象の hook」として読む。ハーネスの hook が 1 つも無い block では、全部の hook を読む。
  欄の分け方・状態・直し方の文は変えない。`merge_hooks` は並びを変えず、コメントを実際の並び（同じ matcher の block の中だけハーネスの hook が先）に合わせる。
  - 落ちる例は変わらない: guard の block が無く、派生リポジトリの block だけの設定は、matcher に道具が足りず、呼び先が既知の形でないので、今までどおり defect になる。
  - ハーネスの hook かどうかの判定は、sync が入れ替える対象を決める `is_harness_entry` と同じ規則（`is_harness_command`）を使い、別の規則を持たない。
- 理由と却下した案:
  - 派生リポジトリに並べ替えを求める案は採らない。次の sync（セッションの開始時の自動のバージョンアップを含む）が元に戻すので、回避にならない。
  - sync が guard の block を先頭に置く案は採らない。派生リポジトリが持つ block の並びを変えることになり、「派生リポジトリが足した項目を残す」混ぜ方の約束の外に出る。点検の読み方を直せば足りる。
  - 全部の block の matcher を合わせて道具が足りるかを見る案は採らない。C04 は「guard を呼ぶ配線が、全部の道具を挙げる 1 つの block にある」ことを見る項目で、guard の起動も 1 つの hook に対して行う。
  - 並んでいる派生リポジトリの hook も読む案は採らない。呼び先が既知の形でない派生リポジトリの hook が、guard が配線されていても実体の欄を fail にする。派生リポジトリの hook の実在はハーネスの責任の外にある。
- 欄・状態・終了コードの変化: ハーネスの hook を持つ block が先頭でない配線（と、ハーネスの hook に派生リポジトリの hook が並ぶ block）で、C04-claude と C04-codex が defect から implemented になる。ほかの配線は変わらない。
- 出どころ: 2026-10-29。ユーザの依頼で既存のリポジトリにハーネスを当てたときに Organizer が見つけた。ハーネス側で直すのはユーザの決定（2026-10-29）。

# GH はリポジトリの Dependabot alerts と security updates が有効かを GitHub の API で見る

- 症状（実測）: 2026-11-01。GH は `.github/` の 2 つのファイル（`.github/dependabot.yml`・`.github/workflows/dependency-audit.yml`）と、workflow の中身（`[github]` の `audit_level`・`audit_runner`）と、workflow の最新の run を見ていた。
  リポジトリの Dependabot alerts と security updates が有効かは見ていなかった。agents-harness は 2026-11-01 に有効にした。ある派生リポジトリは有効。派生リポジトリ A は alerts が無効（`gh api repos/<repo>/vulnerability-alerts` が
  404、`Vulnerability alerts are disabled.`）で、security updates も無効（`automated-security-fixes` が 200 で `{"enabled":false}`）。依存の脆弱性は、リポジトリのこの 2 つの設定が見る
  （dependency graph が読む全部の言語）ので、監査の workflow は役目が重なり、非公開のリポジトリでは Actions の分数も使う。
- 決定:
  - ハーネスは `.github/dependabot.yml` と `.github/workflows/dependency-audit.yml` を届けない（単位 `github-deps` を外した）。GH は、`gh repo view --json nameWithOwner,viewerPermission` でリポジトリを知り、
    `gh api repos/<repo>/vulnerability-alerts`（有効なら 204、無効なら 404）と `gh api repos/<repo>/automated-security-fixes`（200 で `{"enabled": <真偽値>}`）を読む。書かない。
  - 欄: 設定の欄は常に pass。実体の欄に条件が 2 つ（`alerts.enabled`・`fixes.enabled`）。動作の欄は無い。
  - 無効は `missing`（ユーザが GitHub の設定を有効にするまで成り立たない欄）。片方だけ無効なら、その条件だけ `missing` で項目は `partial`（終了コード 1）。両方無効なら、全部の条件を `missing` にして
    項目も `missing`（終了コード 0。まだ使っていない状態と読む）。直し方は「次にすること」に、設定画面の場所（Settings → Advanced Security）と `gh api -X PUT` の形を出す。
  - 確認しない欄: `--local`（commit 前の検査はネットワークを待たない）・GitHub Actions の run の中（run の token は設定を読めない）・`gh` が無い・ログインが無い・GitHub のリポジトリでない・時間内に答えが無い・
    管理者の権限が無い・有効とも無効とも読めない答え（404 以外の失敗や、読めない JSON）。理由は `notCheckedHere` に出し、項目は `implemented` のまま。
  - 管理者の権限の確認（`viewerPermission` が `ADMIN`）を、2 つの API を呼ぶ前に行う。管理者でないと API は、設定が有効なリポジトリにも 404 を返すので、404 を無効と読むと、権限が無いことが
    不具合に見える。無効と読むのは、管理者であることを確認した後の 404 だけ。
  - `[github]` の `dependabot`・`audit_runner`・`audit_level` は取り下げた（→ docs/decisions/config.md の「取り下げたキーは書いてあっても無視する」）。GH は設定で disabled にならない。
    workflow の最新の run は、GH-token が引く。GH は引かない。
- 理由と却下した案: 欄の値の規則は src/agents_harness/docs/checks.md の「欄の値と項目の状態」（ネットワークに依る観測は、引けないとき確認しない欄にする）に従った。無効を `fail`（項目は defect）にする案は、
  alerts を有効にしていない clone の CI（`harness doctor`）が赤くなり、設定画面を触るまで直せないので採らない。無効は「ユーザが設定を埋めるまで成り立たない」ので `missing` が合う。
  両方無効を `partial` にする案は、何も使っていない clone でも終了コード 1 になるので採らない（既存の GH も、まだ使っていない clone は `missing` だった）。
  `gh api -X PUT` で doctor が有効にする案は、リポジトリの設定を書き換えるので採らない（ユーザの決定: doctor は読むだけ）。
- 確認: 2026-11-01、このマシン。agents-harness は 2 つとも有効、派生リポジトリ A は 2 つとも無効と読めた（派生リポジトリ A は読むだけで、clone には何も書いていない）。判定表は crates/agents-harness/tests/doctor/gh.rs
  （偽の `gh` を PATH に置く）と、crates/agents-harness/src/agents/doctor/gh/alerts.rs の単体テスト。
- 出どころ: 2026-11-01。ユーザの決定（「dependabot.yml ではなく、リポジトリの dependabot alert, security updates が有効になっているかを見る」）。実装は Worker 2。

# doctor の項目は、点検する相手の module の決まりと書式を写さず、相手の定義を読む。読めない所は写しを結ぶ試験を置く

- 症状（実測）: 2026-12-05、main の 6dbd70c4。doctor の項目が、点検する相手の module の決まりや書式を自分の中に写して持っていた。
  InstructionsLoaded の記録の行（タブ区切りの 4 欄。書く側は `crates/agents-harness/src/hooks/instructions_loaded.rs`、読む側は C01 の `parse`）、設定の単位を断ったかの判定（`crates/agents-harness/src/configure/plan.rs` の `declined` と T09 の `config_declined`）、
  いつも書くキー（`crates/agents-harness/src/configure/keys.rs` の `ALWAYS_WRITTEN` と T09 の `"language.repository"`）、検査計画の JSON のキー `"lanes"`（`crates/agents-harness/src/checks/report.rs` が書き、C13 が読む）、
  guard の正規表現の包み方と 2 つのキー（`crates/agents-harness/src/hooks/guard/pipeline.rs` と C06 の `GUARD_PATTERNS`）、配る配線の PreToolUse の matcher の道具（`src/agents_harness/wiring/` の 2 つの JSON と C04 の 2 つの一覧）。
  相手の側を変えると、doctor の側は古いまま残り、書式が合わなくなっても気づく所が無かった。
- 決定:
  - 相手の module が定義を公開できる所は、doctor がその定義を読む。記録の行は `hooks::instructions_loaded::Record`（`to_line` が書き、`parse` が読む）、断った単位の判定は `configure::plan::declined`、
    いつも書くキーは `configure::keys::ALWAYS_WRITTEN`、計画の `lanes` のキーは `checks::report::LANES_KEY`。読ませるために、`configure` の `keys`・`plan` と `checks` の `report` を `pub(crate)` の module にした
    （名前を `pub use` で出し直さず、読み手が置き場を直に指す）。
  - 読めない所は、写しと相手の定義を結ぶ試験を置く。C06 は、guard の包み方が `crates/agents-harness/src/hooks/guard/pipeline.rs` の、規則を当てる関数の中にあり、定義として切り出されていない。guard の側を doctor のために変えず、写しは試験で結ぶ。`hooks::guard::check_pipeline_flags` の答えと
    `unreadable_patterns` の答えが、例ごとに合う試験（包み方を変えると落ちる例 `a)(b` を含む）にした。C04 は、点検する相手が派生リポジトリの配線で、配る配線を実行時に読むと配線を自分自身と比べることになるので、
    2 つの一覧を、配る 2 つの JSON の PreToolUse の matcher に結ぶ試験にした。
  - C32 は写しではない（`languages::linters::LINTERS` と `lint::probe` を読む）。C07 の段階の名前は定義を読んでいる。
  - ふるまいは変えない。`harness doctor` の項目の id・状態・文面は、変更の前後で同じ。
- 理由と却下した案: doctor が多くの module を読むことは、記録した例外（docs/architecture.md の「module の依存の向き」）で、読むことで依存の辺が足りる所は、辺が増えても循環の組を増やさない（`agents` から `configure` への辺は 1 方向）。
  却下した案: C06 のために `crates/agents-harness/src/hooks/guard/pipeline.rs` に正規表現を作る関数を足して読む案は、guard の側を doctor のために広げることになるので採らない。
  C04 の matcher を実行時に配る配線から読む案は、clone の配線との比較にならないので採らない。`crates/agents-harness/src/configure/mod.rs` に `pub(crate) use` で出し直す案は、名前を出し直さない決まりに合わないので採らない。
- 出どころ: 2026-12-05。コード全体の検査での指摘を Organizer が確認し、方針（C06 は試験で結ぶ、C13 の `lanes` も範囲に入れる）を Organizer が決めた。実装は Worker 5。

# ハーネスのリポジトリの点検は判定表を起動しない

- 症状（実測）: 測った値は記録に無い。点検が `check --harness` と同じ判定表を起動すると（`mise exec -- cargo test --test <名前>`）、cargo の錠を
  rust の lane と取り合って遅くなる。
- 決定: ハーネスのリポジトリの点検の項目 T02・T06・T07・C03・C07・C11・C21 は、判定表を起動せず、判定表のファイルと、それを回す
  `check --harness` の工程を evidence に出す。対応は crates/agents-harness/ の下の、T02 → tests/doc_common.rs、T06 → tests/doc_markup.rs、
  T07 → tests/doc_claims.rs、C21 → tests/doc_docs.rs、C03 → src/skill/frontmatter.rs の単体テスト、C11 → tests/hook_session_title.rs、
  C07 → tests/hook_guard.rs で、どれもテストの工程が回す。
  - 判定表の結果だけで決まる C07 の動作の観点は、確認しないにして、回す工程を理由（`notCheckedHere`）に出す。設定の観点は、判定表のファイル
    （tests/hook_guard.rs）が在るかを見る。
  - ほかの 6 項目の動作の観点は、検査器を実際に動かした結果（T02 の知らないキー・T06 の記法の検査・T07 の対象の件数・C21 の文書の検査・
    C03 の frontmatter の検査・C11 の仮の dirty clone の知らせ）で決める。
  - 派生リポジトリの clone は、判定表が届かないことを `casesNotRun` に出す（→
    [判定表が届かない clone では判定表を回さず、検査器の結果と届けた一覧で決める](#判定表が届かない-clone-では判定表を回さず検査器の結果と届けた一覧で決める)）。
- 理由と却下した案: 判定表は `check --harness` の rust の lane が回すので、点検が重ねて回さない。却下した案は、項目の状態を `n/a`（今の `skipped`）にする形。
  C07 の判定表は回す必要のある検査なので、項目ごと `skipped` にはしない（`disabled`・`skipped` は「回さなくてよい」と読まれる。→
  [点検とチェック / 項目の状態](../../src/agents_harness/docs/checks.md#項目の状態)）。ほかの 6 項目を対象から外すと、このリポジトリで
  それらを見るものが無くなる。
- 出どころ: 2026-12-29 に docs/package.md から移した。決めた日付と決めた人は、移す前の文に書かれていない。

# doctor の項目の id は欠番を埋めず、振り直さない

- 症状（実測）: この決定のもとになる測定は無い。項目を削った後の id には空きがある（`harness doctor -v` の一覧）。
- 決定: 項目を削っても、残る項目の id は振り直さない。項目を足すときは、使われていない番号を使う。
- 理由と却下した案: id は過去の Issue と commit が指していて、そちらは直せない。空きを詰めて振り直す案は採らない。
- 出どころ: `harness doctor -h` の説明にあった規則。`-h` を使い方だけに書き直すときに、ここへ移した。
