# delivery — 届けるファイルの一覧・書き換え・取り下げの一覧

ハーネスが派生リポジトリへ届けるファイルの決定の記録。届ける一覧の持ち方、一覧の欠けを見つける照合、届けるファイルの
中身の書き換え、配線で届ける許可の規則、前の名前・前の置き場・前の bootstrap のパスを取り下げる扱いを置く。
sync の動作とバージョンの固定は sync、seed の当て方は template の記録にある（空間の一覧は docs/decisions/README.md）。

# 届けるファイルの一覧は package の中の 1 つのデータを正本にし、sync が派生の clone に一致させる

- 症状（実測）: package の形では、派生リポジトリはファイルの写しではなく、導入したバージョンの package から届くファイルを受け取る
  設計だったが、届けるファイルの一覧も、それを clone に一致させる下位コマンドも無かった。2026-09-27 の実測では、入口の
  `--help` に sync が無く、当時の manifest の `owned` は写しの形のパスで書かれていて、この clone のどのファイルにも一致しなかった。
- 決定: 届けるファイルの一覧を package の中の 1 つのデータ（正本は `src/agents_harness/harness-delivery.toml`）にし、
  package の中の実体と派生の clone のパス・実行権限・symlink・キー単位で混ぜるファイルを 1 か所で宣言する。sync はこの一覧に
  clone を一致させる。
  - `--check` は 1 バイトも書かずに、足す・変える・消す・実行権限の差を一覧に出す。
  - 消すのは、派生リポジトリの .agents/harness/harness-pin.toml の `delivered`（前に届けた一覧）にあって、今の一覧に
    無いパスだけ。絶対パス・`..`・`.git` の中は消さない。記録の無い clone では何も消さない。
  - 書けないもの（symlink を張る場所に実体がある・届けるファイルの親に symlink が挟まる）は、書かずに知らせ、`--check`
    の差に数える。中身を消さないことと、clone の外へ書かないことを守るため。
  - 届ける置き場にある、届けていないファイルは、消さずに並べる。差には数えない。
  - 配線（`.claude/settings.json` の hooks など）は、ハーネスの項目だけを入れ替え、派生リポジトリが足した項目とほかの
    キーは残す。
  - ハーネスのリポジトリ自身では何も書かずに止める。
- 理由と却下した案: 一覧を 1 か所に宣言すると、sync・点検・同梱した中身の確認が同じ正本を読める。却下した案: 写す元の
  checkout を渡して写す従来の update（package の形では役目が無くなる）。届けていないファイルも消す形は採らず、人が置いた
  ファイルを黙って消さない形にした。
- 確認した結果（2026-09-27）: 空の git の clone で `sync --check` を回すと、前後で `.git` の中を含む全ファイルの sha1 が一致し、
  1 バイトも書かなかった。`sync` の後の `sync --check` は 0 で終わった。判定表に変異を 5 つ入れると（`--check` でも書く・
  実行権限を比べない・記録から消さない・`..` も消す・写しの形の項目を見分けない）、どれも判定表が落ちた。
- 追補（実行権限を一覧で宣言する理由）: 実行ファイルへ同梱するとファイルの mode は保たれないので、同梱したファイルの mode は使わない。
  宣言がこのリポジトリの git の mode と食い違わないことは判定表が見る。
- 追補（記録にも一覧にも無いファイル）: 派生リポジトリが置いたものかもしれず、前に届けた一覧から消す対象を引くという決まりの外にあるため、
  消さずに並べる（Organizer の判断、2026-09-27）。
- 出どころ: 2026-09-27。Organizer が案を了承し、Worker が実装した。
- 追記（2026-12-30。配布する文書の layout.md から移した事実）: `.claude/settings.json` をファイル単位で扱う案は却下した。ハーネスが管理する
  ファイルにすると派生リポジトリの `permissions` が消え、派生リポジトリが管理するファイルにするとフックの設定が更新されない。ハーネスが管理する
  キーも丸ごとは差し替えない。丸ごと差し替えた時期に、派生リポジトリが追加したフックが実際に削除された。


# ハーネスの文書は派生リポジトリへ写して届ける

- 症状（実測）: この決定の元になった症状と測定は記録されていない。
- 決定: sync が、このリポジトリの docs/ のうち届けるものを、派生リポジトリの `.agents/harness/docs/` へ写す。
- 理由と却下した案: 派生リポジトリの `AGENTS.md` の目次は `.agents/harness/docs/` の下を見出しつきで指していて、置き場のパスを
  変えなければ目次を書き換えずに済む。エージェントは目次のリンクを辿ってファイルを読むので、リンク先がリポジトリの中の追跡ファイルなら、
  新しい clone でもクラウドでも、ネットワーク無しで読め、見出しの実在も文書の検査で見られる。却下した案: package に同梱して CLI で引く
  案（目次からは下位コマンドを名指す。読むたびにコマンドを 1 回打つことになり、目次のリンクの実在も見出しの実在も検査で見られない）。
  リンク先を GitHub の URL（tag で固定）に変える案（読むのにネットワークが要る）。
- 出どころ: 決めた日付と決めた人は記録されていない。

# 届けるファイルの一覧の欠けは、一覧とは別に宣言した必ず含む種類と照合して落とす

- 症状（実測）: 2026-09-27 の実測で、届けるファイルの一覧から git の hook・役割文・文書・skill を外しても、wheel を入れて
  init した clone の `check` と `doctor` は落ちず、harness-only も通った。doctor の T10 が同じ一覧を正本として見るので、
  一覧の欠けは「届けるものが減った」としか映らなかった。git の hook を外すと、init が向けた core.hooksPath は hook の無い
  置き場を指し、git は hook を起動せずに commit を通す（git 2.43.0）。派生リポジトリで commit 前の検査が黙って止まる形で、
  harness-only はこれを見つけられなかった。
- 決定: 一覧とは別に、必ず含む種類を宣言して照合する。正本は `crates/agents-harness/src/delivery/required.rs` の `FILES`・
  `TREES`・`SKILLS`・`LINKS`・`MERGED`。照合は一覧を読まず、clone に無い種類を返す。
  - 決まったパスで読まれるもの（入口・Codex の配線・道具の宣言・Node の断片）は、そのパスに在ること。
  - package の中の置き場（文書・役割文・git の hook）は、中身が全部届くこと。根拠は一覧ではなく package の中身。
  - skill・ホストの入口の symlink・混ぜる配線は名指しで宣言する。
  - harness-only は、init した clone で、core.hooksPath の先に入口を起動する実行権限つきの pre-commit が在るかと、その clone の
    設定に必ず失敗する step を足して commit すると git の hook に止められるかを見る。
  - doctor の T10 は、package の形の clone で同じ照合を実体の欄で見る。
  - 判定表は、一覧から 1 種類ずつ外した変異で落ちる例と、手を入れない一覧で通る例を対で持つ。
- 理由と却下した案: 一覧を守る検査が一覧そのものを正本にすると、対象が 0 件でも検査は緑になる。却下した案: 一覧を正本の
  まま検査する形（欠けが「届けるものが減った」としか映らない）。
- 確認した結果（2026-09-27）: 一覧から種類を 1 つずつ外した package で、harness-only はどれも落ちた。git の hook を外した
  ときは、「hook の無い置き場を core.hooksPath が指す」と「止まるべき commit が止まらなかった」の理由も出た。照合を常に
  空を返す形に変えると、判定表の 5 件が落ち、git の hook は hook の確認で別に落ちた。
- 限界: 宣言そのものから種類を外すと、この検査には見えない。宣言・一覧・設計の節を一緒に直す約束で扱う。
- 追補（混ぜる配線のリストのキー）: 混ぜる配線の名指しでは、リストのキーは、配線のハーネスの項目が全部在ることを見る。
- 追補（種類ごとの落ちる例）: 届けたものを 1 種類ずつ消した clone で、その種類を理由に落ちることは `crates/agents-harness/tests/harness_only.rs` が見る。
- 出どころ: 2026-09-27。Organizer が案を了承し、Worker が実装した。

# Node の断片は届けるファイルとして .agents/harness/ に置く

- 症状（実測）: 派生リポジトリのルートの package.json に足す Node の検査器の scripts の断片が、package の中にだけあり、
  v0.2.0 で init した clone には無かった（2026-09-27）。派生リポジトリの README の Node の手順が名指せる置き場が、clone に無かった。
- 決定: 断片を届けるファイルの一覧に入れ、派生リポジトリの .agents/harness/package.fragment.json（入口と同じ置き場）に
  置く。必ず含む種類にも足す。断片の `_comment` が書く合図の語は、sync が差を並べる見出しの語（「上書きする」）に合わせ、
  語の一致は判定表が見る。
- 理由と却下した案: 決まったパスで名指すものは写す、という設計に沿う。バージョンアップして中身が変わると、sync の書く前の一覧に
  出るので、派生リポジトリは自分の package.json を合わせられる。環境もネットワークも無しで開ける。却下した案: 断片を出す
  下位コマンドを足し、README がそれを名指す形（バージョンで変わったことがどこにも出ない）。代償: Node を使わない派生リポジトリにも
  1 本届く（言語で出し分けない）。
- 出どころ: 2026-09-27。agents-template の README の Node の手順が名指せる置き場を求めた報告を受け、Organizer が了承し、
  Worker が実装した。
- 追記（2026-12-29。docs/package.md から移した理由）:
  - 言語で出し分けないのは、sync の判定が clone ごとに変わる形を持ち込まないため。届けるファイルはバージョンと一致させる決まりである。

# autoMemoryEnabled と permissions.deny は配線で届け、seed にしない

- 症状（実測）: package の形の派生リポジトリには、`.claude/settings.json` に hooks と env しか置かれず、
  `autoMemoryEnabled: false` と、`.env` 系の Read を止める `permissions.deny` が届かなかった（agents-template の Organizer
  の報告、2026-09-27、v0.2.0）。`autoMemoryEnabled` は、guard の memory の規則が依る設定である。
- 決定: 2 つのキーをハーネスの配線（`src/agents_harness/wiring/claude-settings.json`）に入れ、混ぜるキーに足す。seed には
  しない。sync の混ぜ方は次のとおり。
  - キーは `.` でつないだ入れ子のパスで書ける。
  - リストは和集合にする。派生リポジトリの項目をその順のまま残し、ハーネスの項目のうち無いものを後ろに足す。
  - 表は 1 階層だけ混ぜ、ほかはハーネスの値にする。
  - `autoMemoryEnabled` は、派生リポジトリが true にしても次の sync で false に戻る。`--check` はこれを差に数える。
  - permissions のほかのキー（allow など）と、一覧に無いキーには触らない。
  - `.claude/settings.json` が無い clone では、sync がファイルを作る。
- 理由と却下した案: `autoMemoryEnabled` は guard の規則が依る値なので、ハーネスの持ち物と見る。却下した案: seed にして
  `.claude/settings.json` を置く形（同じファイルで、seed のファイル単位の 3 方向マージと sync のキー単位の混ぜ方が重なり、
  hooks と env をどちらが書くかが曖昧になる）。限界: ハーネスが後のバージョンで `permissions.deny` から外した項目は、リストが
  和集合なので派生リポジトリに残る。取り下げが要る規則は、のちに名指しで取り下げる仕組みを作った（
  [入口の下位コマンドを通す permissions.allow は配線で届ける](./delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
- 確認した結果（2026-09-27）: 空の git の clone で sync すると、`.claude/settings.json` に hooks・env・`autoMemoryEnabled`・
  permissions が揃った。`autoMemoryEnabled` を true にする・deny の先頭に自分の項目を足す・allow を足す・別のキーを足す、
  の 4 つの変更の後の `--check` は `autoMemoryEnabled` を差に出して 1 で終わり、sync の後は false に戻って自分の項目は
  残り、`--check` は 0 になった。
- 補足: `permissions.deny` は輸出元のリポジトリが配る方針（`.env` 系の Read を止める）で、ハーネスのコードは読まない。配線が
  hooks と env しか持たなかった間は、init と sync をした派生リポジトリにこの 2 つが届かなかった。
- 出どころ: 2026-09-27。Organizer の判断に沿って Worker が実装した。

# 届ける .md の package 内のパスは届け先のパスに書き換える

- 症状（実測）: 届ける文書・役割文・skill が、このリポジトリの置き場（`src/agents_harness/…`）をパスで名指していて、
  派生リポジトリの clone にそのパスは無かった。2026-09-27 に v0.2.1 を sync した agents-template で、役割文 worker.md が
  運用文書の場所を `src/agents_harness/docs/multi-agent.md` と書いていて、派生リポジトリの Worker が開けなかった。同じ形の
  名指しが、届けた文書にも 30 件を超えて在った。
- 決定: sync が届けるとき（init も sync を通る）、届ける `.md` の中の名指しとリンクを、届け先で開ける形へ書き換える。
  - 書き換え先は手で持たず、届けるファイルの一覧と package の中身から導く。届けるものは一覧の from から to へ、届けない
    package のファイルは `agents_harness/<パス>` にする。
  - Markdown のリンクの相対パスは、届け先で同じファイルを指すように書き直す。インラインコードとフェンスの中のリンクの
    形は例（書式の説明）なので触らない。
  - 書き換えるのは `.md` だけ。bootstrap・git の hook・道具・配線・断片の中身は変えない。
  - 書き換えると誤った記述になる箇所は、例外として残す。正本は `crates/agents-harness/src/delivery/rewrite/keeps.rs` の
    `KEEP_SECTIONS` と `KEEP_SPOTS`。例外のキーは、package の中のパスではなく、このリポジトリの置き場のパスで書く。
    文書の検査が、コードの中の文字列のパスをリポジトリのルートから照合するため。
- 理由と却下した案: 書き換えると、このリポジトリの文書はそのまま検査でき、派生リポジトリの clone では開けるパスになる。
  却下した案: 文書の側を、両方の clone で成り立つ名指し（文書の名前と見出し・下位コマンド・module の名前）に書き直し、パスを
  書かない形。今のまま残し、読み手が AGENTS.md の目次から辿る形。
- 確認した結果（2026-09-27）: wheel から作った clone で、`.md` に残る `src/agents_harness/` は例外の中だけだった。`.md` 以外に
  残る名指しは、両方の clone を並べて説明する注釈とコードの docstring で、書き換えない。worker.md が指す文書は、その clone で
  開けた。効き始めるのは、この規則を含むバージョンへ sync したときからで、そのとき名指しを含む文書が一度だけ「上書きする」に出る。
- 追補（インラインコードとフェンス）: 名指しはほぼインラインコードで書かれ、フェンスの中は bootstrap のコマンドの例なので、派生
  リポジトリの clone では派生リポジトリの bootstrap を示すのが正しい。そのため、どちらの中の名指しも書き換える。届けるものを指さない
  リンクは判定表で落とす。
- 追補（`.md` だけを書き換える理由と比べ方）: ほかのファイルは中身が動作に関わりうるうえ、bootstrap と git の hook の注釈は両方の clone を
  並べて説明していて、書き換えると誤りになる。sync は書き換えた後の中身と比べてその中身を書くので、固定したバージョンの `sync --check` を
  起動する doctor の T10 も同じ比べ方になる。
- 出どころ: 2026-09-27。ユーザの判断で、書き換える形に決めた。例外の規則は Organizer が了承し、Worker が実装した。

# 入口の下位コマンドを通す permissions.allow は配線で届ける

[ADR 候補]

- 症状（実測）: 派生リポジトリの Worker のセッションが、Claude Code の auto mode の分類器に止められて動けなくなった
  （agents-template の Organizer の一覧、2026-09-27〜28、Claude Code 2.1.283）。止められたのは、入口の `install`・
  `sync --to`・`.claude/settings.json` の commit・`.codex` が変わった作業ツリーでの `git status` など。agents-template の
  Worker の 1 人は、入口の `install` が止められて環境を入れられず、環境が無いときは `install` 以外を deny する guard の
  fallback と合わさって、3 回のバージョンアップの間、再起動待ちのまま停止した。原因は guard ではない。同じバージョンで、絶対パスの単独形で
  打った Worker だけが 2 回拒否され、相対パスの単独形で打った 3 人の Worker は通った。因果は不明。
- 決定: 入口の下位コマンドを通す `permissions.allow` の規則を、配線で届ける。deny と同じ混ぜ方（和集合）にする。
  - 載せる下位コマンドの正本は `crates/agents-harness/src/delivery/required.rs` の `ALLOW_SUBCOMMANDS`。載せないものは、
    設定が名指すコマンドやコードを走らせるもの（check・guard-cases）、hook・start・init・template・git-hooks・adr-next・
    link 系、ハーネスのリポジトリでだけ動くもの、git の操作の許可。
  - 規則は前方一致なので、入口は、リポジトリのルートからの相対パスの形で打つ（絶対パスで打つ形には当たらない）。
  - ハーネスのリポジトリ自身の `.claude/settings.json` も同じ形にした。自分のセッションの権限の設定なので、書く前に
    ユーザ本人へ確認した。
  - あわせて、固定ファイルの取得元が正規の取得元（Vaduz/agents-harness の git+ssh と git+https）でないとき、入口は
    `install` と `sync` を拒む形にした。`sync --check` は書かず package も取りに行かないので拒まない。取得元を変えるのは、
    ユーザが `AGENT_GUARD_OK=1` を先頭に付けた形でだけ。この拒否は後に、取得元を道具の名前で守る形に置き換わり、役目を
    終えた。
- 理由と却下した案: 分類器による停止の再発を防ぐため。restart の記録に書いた「許可の規則は sync で届けず、持ち主が手で
  足す」という当時の決定を改める。当時の理由は、sync がリストを和集合で混ぜるので、一度届けた許可を後のバージョンで取り下げ
  られないことだった。ユーザは、取り下げられない点を承知のうえで、この形に決めた。却下した案: 許可を届けず手で足す形
  （停止が再発した）。check と guard-cases を載せる案（設定が名指すコマンドを確認なしに通す）。代償: 一度届けた規則は、
  和集合のままでは取り下げられない。この代償に対しては、のちに名指しで取り下げる例外を足した（
  [改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）。
- 確認した結果（2026-09-28）: 作業ツリーの package で sync した派生リポジトリの clone で、`permissions.allow` に届ける規則が
  全部並び、手で足してあった規則は残った。規則を 1 行消すと、doctor の T10 が fail になった。固定ファイルの取得元を別の
  リポジトリに書き換えると、`install` と `sync --to` が理由を出して終了コード 1 で拒んだ。
- 追記: 読むだけの点検と検査（doctor・docs・markup・claims・drift・lint・ts-syntax）を載せるのは Organizer の判断（2026-09-28）。
  Worker の足し引きの workers は、`list` を含め下位コマンド全体で 1 つの規則にする（ユーザの決定、2026-10-31）。
- 出どころ: 2026-09-28。ユーザの決定。載せる下位コマンドの一覧と取得元の制限は、Organizer の承認とユーザの決定を経た。
- 追記（2026-12-29。docs/package.md から移した理由）: 前の名前（`agents-harness`）の規則を sync が名指しで取り下げるのは、混ぜるリストが
  和集合なので配線から外しても残り、その名前が固定したバージョンを指さず、ユーザのグローバルの別の CLI を確認なしに通しうるため。

# 届ける bootstrap の名前は CLI と分けて bootstrap にする

- 症状（実測）: 届ける bootstrap のパスの末尾の名前 `harness` が、CLI の名前 `harness`（mise で入り、ユーザが端末で打つ側）と
  同じで紛らわしかった。agents-template のユーザが、この紛らわしさを起票した（2026-10-02）。派生リポジトリ側だけで改名
  すると、`sync --check` と doctor の hook の配線の項目が落ちるので、改名の本体はこのリポジトリで行う。コードは bootstrap
  を部分文字列（`bin/harness`）で照合していたので、`harness` で始まる名前にすると、旧パスが新パスの接頭辞になり、旧パスの
  残りと新パスを部分一致で見分けられない。
- 決定: 名前は `bootstrap` にする（`.agents/harness/bin/bootstrap`。ハーネスのリポジトリでは
  `src/agents_harness/bin/bootstrap`）。移行は 2 工程にする。
  - 改名のバージョン（マイナーバージョン）では、旧パスに、新パスへ exec するだけの短い sh を届け、旧パスの allow の規則も残す。
  - 次のマイナーバージョンで、転送の sh と旧パスの allow の規則を外す（[改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）。
  - hook の配線には取り下げの仕組みが無かったので、前の bootstrap のパスの一覧（`githooks::PREVIOUS_ENTRIES`）を持ち、sync が
    旧パスの hook の項目も入れ替える。転送の sh が在る間も、hook の配線は新パスだけにして、二重に起動しない。
  - 照合は、末尾や部分ではなく全体のパスで見る。doctor の C04 は、hook の command が bootstrap の呼び出しかを完全一致で
    見る。
  - 旧パスの allow の規則の取り下げは、配線で届けた規則は取り下げられないという決定の例外として扱う。理由は、届けなく
    なったパスを通す規則が残ると、後からそのパスに別のファイルが置かれたときに確認なしに通るため。前の名前の規則を
    取り下げた先例と同じ種類である。
  - 届ける配線が変わるので、バージョンはマイナーにする。
- 理由と却下した案: 呼び名とファイル名がそろう。README・CI のコメント・文書が、このファイルを既に「bootstrap」と呼んで
  いたため。却下した案: `run`（一般的すぎ、mise の `mise run` と語が重なり、文書の呼び名とファイル名が別の語になる）、
  `entry`（ユーザ向けの呼び名と食い違い、何をするかが名前から読み取りにくい）。一度に切り替える形（改名のバージョンで旧パスと
  allow を消す形）は採らなかった。agents-template と別の派生リポジトリでは、package.json と CI が旧パスを呼んでいて、セッション
  開始時の自動のバージョンアップが旧パスを消すと、直す前の commit 前の検査が落ちるため。
- 確認した結果（2026-10-04）: agents-template の clone（固定 v1.0.3）に、旧パスの bootstrap から `sync --to` で改名のバージョンを
  当てると、新しい bootstrap と転送の sh が並んで置かれ、`.claude/settings.json` の旧パスの hook 7 本は新パスの 7 本に
  入れ替わって二重にならなかった。新パス越しの `version` と `doctor`（fail 0）が答えた。
- 限界: 動いているセッションが、settings.json の書き換えの後に hook の配線を読み直すかは測っていない。転送の sh が在る間は、
  どちらでも動くので、このバージョンでは測らなかった。
- 全体のパスで見る理由: bootstrap を起動しているかの判定は、`.git/hooks/pre-commit` がハーネス自身のものかの目印
  （githooks の `ENTRY_MARKS`。前のバージョンの pre-commit を写したものも自身のものと見なすため、前のパスの目印
  `PREVIOUS_ENTRY_MARKS` も持つ）と、doctor の C04 が配線の command を bootstrap の呼び出しと見なす条件がこれに当たる。
  末尾（`bin/harness`）で見ると、ユーザ自身の hook に当たって core.hooksPath を書き、その hook を動かなくしうる。
- 前のパスの hook の項目を見分けないと、派生リポジトリの項目として残り、新しい項目と並んで二重に起きる。
- 出どころ: 2026-10-04。ユーザに確認したうえで Organizer が決め、Worker が実装した。名前の候補と影響は別の Worker が
  並べた。

# 取り下げる置き場と名前の一覧は v0.1.0 の形で固定して残す

- 症状（実測）: 別の派生リポジトリの文書が、sync が取り下げる前の置き場（`.agents/hooks/` など）を当時の形として名指している。
  2026-09-30 の実測で、`.agents/hooks/` を名指す行がその派生リポジトリに 90 行あった。古い clone の作業ツリーには、git が
  無視する `__pycache__` のディレクトリも残る（2026-10-04 の実測で、このリポジトリの clone に 8 つ）。
- 決定: 取り下げる置き場と名前の一覧は、v0.1.0 の形で固定して残し、判定を変えない。一覧の説明に、残す理由を書く。
  - `RETIRED_FILES` は、v0.1.0 のファイル名（`.py` と `.sh` を含む）を持つ。ファイル名だけの参照を末尾一致で見つけるためで、
    その名前のファイルを届けなくなった後も消さない。
  - 作業ツリーに残る `__pycache__` と `.pyc` を拾わない除外も残す。外してよいのは、どの clone にも残りが無いと言えるように
    なったとき。
- 理由と却下した案: 派生リポジトリの文書などが前の置き場の名前を当時の形として名指していて、外すと実在の検査が落ちるため残す。
  却下した案: 一覧を外す形（その派生リポジトリの文書の検査が落ちる）。
- 出どころ: 2026-10-04。ユーザの指示（2026-10-02）を受けて、Organizer が決め、Worker が実装した。

# 改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる

- 症状（実測）: 改名のバージョンで届けた、旧パスの転送の sh と旧パスの allow の規則は、派生リポジトリの package.json・CI・README が
  旧パスを呼ぶ間の経過措置だった。外すまでは、届けなくなるパスを通す規則と、同じ役目のファイルが 2 つある状態が続く。
  着手は、agents-template と別の派生リポジトリが改名のバージョンへバージョンアップし、旧パスの名指しを直した後にした。
- 決定: 次のマイナーバージョン（v1.3.0）で、転送の sh の配布を止め、旧パスの allow の規則を配線と自身の `.claude/settings.json`
  から外し、`delivery::retired::RETIRED_ALLOW` に足す。
  - 旧パスのファイルは、sync が、固定ファイルの `delivered` の記録から「前に配布して、このバージョンでは配布しないもの」として消す。
    新しい仕組みは足さない。改名のバージョンより前の clone から直接バージョンアップするときは、前の名前の bootstrap 本体が同じ経路で消える。
  - `RETIRED_ALLOW` には、旧パスの規則を文字列のまま並べる。今の `ALLOW_SUBCOMMANDS` からは組まない。前に届けた規則の
    記録として固定するため。sync は、今の配線が持たない規則だけを、完全一致で消す。
  - 残すものは、旧パスの hook の項目を入れ替える `githooks::PREVIOUS_ENTRIES`（改名のバージョンより前の clone から直接バージョンアップする場合の
    ため）と、`.git/hooks/` に写した前のバージョンの hook を自身のものと見なす `PREVIOUS_ENTRY_MARKS`。
  - doctor の C04-claude は、旧パスを名指す許可の規則を evidence の `previousPathAllow` に並べ、見つかれば手で消すよう
    案内する。新しい項目は足さない。fail にもしない。doctor は派生リポジトリの CI でも回るので、fail にすると、派生
    リポジトリが手で足した行で CI が止まるため。照合は、`Bash(` の直後が旧パスで、その後が空白・`:`・`)` のいずれかの
    形に限る。旧パス以外の入口を名指す行のような別の形には当てない。
  - 動いているセッションが、sync による `.claude/settings.json` の書き換えの後に hook の配線を読み直すかは、実測しない
    （Organizer の判断、2026-10-04）。理由は、v1.1.0 から hook の配線は今のパスだけを起動するので、転送の sh を外して影響を
    受けるのは、hook の配線を前のパスのまま持つセッション（v1.0.x の clone で始まり、同じセッションの中でバージョンアップした
    もの）だけであること。転送の sh を残した v1.1.0 と v1.2.0 の間に、そのセッションは自動のバージョンアップが出す再起動
    （restart --resume）を経ている。
- 理由と却下した案: 届けなくなったパスを通す規則が残ると、後からそのパスに別のファイルが置かれたときに確認なしに通る。
  却下した案: 旧パスの許可を並べる項目を新しい id にする案（項目・訳・README の表・判定表が増え、実際に当たる量が小さい）。
  見送る案。ユーザが足した旧パスの行は完全一致の取り下げでは消えないので、`previousPathAllow` で知らせる形にした。
- 確認した結果（2026-10-05）: 改名のバージョンの形の clone（新旧 2 つの bootstrap と 3 種類の規則が並ぶ clone）に `sync --to` を当てる判定表で、
  転送の sh と旧パスの規則が消え、ユーザの規則が残り、消したパスが git add の行に並ぶことを確認した。`RETIRED_ALLOW` の
  項目を外した写しでは、この判定表の 2 本が「旧パスの規則が残った」で落ちた。
- 転送の sh が在る間のふるまい: 固定したバージョンを起動できないときの guard も、前のパスで打った導入のコマンドを通した
  （bootstrap の `forms`。前のパスで呼ぶ許可の規則とふるまいをそろえるため）。この 3 形と、点検の C12 が前のパスを起動する
  hook を検査を起動するものと数える扱いは、転送の sh と一緒に v1.3.0 で外した。v1.2.0 が取り外しを含まずに出たので、
  転送の sh と旧パスの規則 12 個は v1.1.0 と v1.2.0 の 2 バージョンに在った（Organizer の判断、2026-10-04）。
- 出どころ: 2026-10-04 に、改名の決定の移行の形（2 工程）に沿って Organizer が決めた。2026-10-05 に Worker が実装し、
  Organizer が検収した。

# 役割文はハーネスの置き場の下に届ける

- 症状（実測）: ハーネスが届ける役割文（organizer.md・worker.md）は、派生リポジトリの `.agents/prompts/` に置かれた。ほかの届けるもの
  （bootstrap・文書・git の hook・固定ファイル・package.fragment.json）は `.agents/harness/` の下にあり、役割文だけが外にあった
  （main 89cc55e、2026-10-17 の実測）。`.agents/prompts` を指す箇所は 23 ファイル 79 行で、届け先の正本は `delivery::required::TREES` と
  harness-delivery.toml、起動の行が役割文を読む場所は restart・start・watch の再起動・`check_derived` と、seed の
  `.config/tmuxp.yaml`（ja と en）の 6 行だった。
- 決定: 役割文の届け先を `.agents/harness/prompts/` にし、旧の `.agents/prompts/` を `RETIRED_PLACES` に足す。
  - 起動の行が読む場所（`launch::role_rel`・`launch_line` の呼び出し・start・watch の再起動・`check_derived`）と、seed の
    `.config/tmuxp.yaml`（ja と en）の起動の行を、新しい置き場にする。ハーネスのリポジトリでの置き場 `src/agents_harness/prompts/` と、
    ハーネスのリポジトリの起動の行は変えない。
  - 旧の置き場のファイルは、sync が固定ファイルの `delivered` の記録から「前に配布して、このバージョンでは配布しないもの」として
    消す。新しい仕組みは足さない。`RETIRED_PLACES` への追加は、派生リポジトリの文書が旧の置き場を名指していても文書の検査が
    実在を求めないためのもので、消すのは `delivered` の記録である。
  - seed の `.config/tmuxp.yaml` は派生リポジトリが育てる持ち物なので、自動では変わらない。バージョンアップの後に
    `harness template apply --check` で 3 方向マージの差を見て当てる（docs/upgrade.md に 1 文足した）。sync が旧の置き場を消した後、
    tmuxp.yaml を当てる前に `harness start` を打つと、起動の行が読む役割文が無い。`harness start` は、役割文を持たない clone が
    あれば tmux を起動せずに止める。
  - doctor には tmuxp.yaml が指す役割文の置き場を見る項目が無く、既存の C の項目のどれにも、その照合に当たる判定が無い。この食い違いを
    見る項目は足さない（範囲の外。提案として Organizer に送った）。
  - 届けるファイルの数は変わらない（init が置くファイルは 43 個）。
- 理由と却下した案: ハーネスが届けるものを 1 つのディレクトリ（`.agents/harness/`）に閉じるため。`.agents/` の直下に置くのは、ホストが決まった
  場所から読むもの（skills・hooks.json）だけに揃う。役割文はホストが読まず、配置の `$(cat …)` が読むので、直下に置く理由が無かった。
- 確認した結果（2026-10-17）: `cargo test -p agents-harness` が全部通った（41 の実行ファイルの結果が全部 ok）。v2.6.0 の形の使い捨ての clone
  （v2.6.0 で init したもの）に、変えた後の実行ファイルの `sync --check` を当てると、旧の `.agents/prompts/` の 2 本を消し、
  `.agents/harness/prompts/` の 2 本を新しく置く計画が出た（上書きは文書の 2 本）。`sync` の後は `.agents/prompts/` のディレクトリごと無く、
  `.agents/harness/prompts/` に 2 本が在り、続く `sync --check` は 0 で終わった。clone のファイルは 43 個で、docs/install.md のツリーと
  過不足が無かった。
- 限界: `harness init` は、固定するバージョン（v2.6.0）の置き場の実行ファイルがいま起動している実行ファイルと違えば、その実行ファイルの
  sync で届け直す。変えた後の実行ファイルを v2.6.0 と名乗らせても、init の届け直しは入っている v2.6.0 が行うので、init が役割文を新しい
  置き場に置くことは、次のバージョンを入れるまで実測できない。
- 追補（役割文は CLI で出さずに写す）: 却下した案は、役割文を CLI（`prompt` のような下位コマンド）で出して写さない形。配置のペインの
  コマンドが bootstrap を起動することになり、package を起動できない clone では役割文が空のまま立ち上がる。今の「役割文の無い clone では
  tmux を起動しない」と同じ見張りを、別の形で作り直すことになる。
- 出どころ: 2026-10-17。ユーザの指示（agents-harness の Organizer のセッション。「prompts は harness ディレクトリ以下に移動」）。

# ハーネスが届ける workflow の action は commit の SHA で固定し tag を注釈で添える

- 症状（実測）: 2026-11-01、v2.27.0 の `src/agents_harness/ci/harness-checks.yml`（と訳）は、`actions/checkout@v7` と `jdx/mise-action@v5` と、tag で action を指していた。
  tag は後から別の commit を指すように付け替えられるので、届けた workflow が動かす中身が、ハーネスで確認したものから変わりうる。派生リポジトリ B の PR で、
  そのリポジトリのエージェントが指摘した（派生リポジトリ B の workflow は、どれも action を完全な SHA で固定している）。v2.27.0 で Dependabot の version updates の seed を外したので、
  届けた workflow の action を上げる経路は、このリポジトリの側にしか無い。
  `git ls-remote https://github.com/actions/checkout refs/tags/v7` は `3d3c42e5…`、`jdx/mise-action` の `refs/tags/v5` は `6612f0ef…`（2026-11-01）。
  どちらも、`^{}` の行が無い lightweight tag で、同じ SHA が `v7.0.1`・`v5.2.5` の tag にも付いていた。`gh api repos/<owner>/<repo>/git/commits/<sha>` が 200 で返り、commit の object だった。
  この 2 つは、それぞれの最新の Release（`releases/latest`）の tag でもあった。
- 決定: 届ける workflow の `uses:` は、40 桁の小文字の commit の SHA で書き、行の後ろに、取った tag を `# v7.0.1` の形で添える。
  - 注釈には、動く major の tag（`v7`）ではなく、固定した版の tag を書く。major の tag は後の版に付け替わるので、注釈が SHA と食い違う。固定した版は、今の major の tag が指す版（`v7.0.1`・`v5.2.5`）。
    動く中身は、tag で指していたときと同じ commit のまま変わらない。
  - annotated tag は、tag の object ではなく、指す commit の SHA を使う（`git ls-remote` の `^{}` の行）。
  - 原文と訳（`locales/<言語>/ci/`）は、同じ行を同じ SHA・同じ tag にする。
  - 検査は `check --harness` の rust-lib の工程の判定表 `crates/agents-harness/tests/ci_action_pins.rs`。`src/agents_harness/ci/` と `src/agents_harness/locales/<言語>/ci/` の `uses:` の行を走査する。
    tag・branch・短い SHA・大文字や 41 桁の SHA・`@` の無い形・tag の注釈の無い SHA は止め、ローカルの action（`./`）とコメントの行は通す。判定表は、通す例と止める例を対で持つ。
    原文と訳の `uses:` が同じであることも見る。SHA が注釈の tag の指す commit と同じかは、ネットワークが要るので見ない。
  - SHA を上げる手順は `docs/development.md` に書く。手順は下位コマンドにしない。
- 理由と却下した案: 検査の置き場を判定表にしたのは、走査する対象がコミットされた 2 つのファイルだけで、`check --harness` の rust-lib の工程が commit 前に回すため。
  既存の tests/ を走査する判定表（`crates/agents-harness/tests/env_clear.rs`）と同じ形で、`--help` の表・訳・コマンドの文書に増える面が無い。
  却下した案:
  - 開発用の下位コマンドにして docs の lane に置く案。検査の対象が workflow の 1 つの行の形で、下位コマンドの説明（ja と en）・ディスパッチャーのコメントの写し・コマンドリファレンスの生成が増える割に、得るものが無い。
  - `template-ledger --check` に足す案。台帳は seed の同梱を照合する検査で、CI の workflow は seed ではなく、`delivery` の一覧が届けるファイル。意味が違う。
  - 注釈に major の tag（`v7`）を書く案。major の tag は付け替わるので、SHA と注釈の組が時間とともに食い違い、上げる手順の「注釈の tag が今指す commit と照らす」が成り立たない。
  - SHA を上げる手順を下位コマンドにする案。上げるのは 1 回のリリースの前に 2 つの action で、`git ls-remote` と `gh api` の 2 行で足りる。action のリリースノートを読んで決める手順で、機械に任せられない部分が残る。
    action が増えて手順が重くなったときに、下位コマンドにする。
  - Dependabot で SHA と注釈を上げさせる案。version updates の seed は v2.27.0 で外した（依存の更新は派生リポジトリが持つ）。ハーネスが届ける workflow は派生リポジトリの Dependabot が書き換えても次の sync で戻る。
  - GitHub Actions の lockfile（`.github/workflows/actions.lock`）で固定する案。調べた事実は gh-actions-lock v0.4.0 と GitHub の文書（2026-11-02 時点）。
    - lockfile は 1 つのリポジトリに 1 ファイルで、そのリポジトリの workflow を持つ。生成は GitHub の gh の拡張 `github/gh-actions-lock`（`gh actions-lock`）。文書は、lock に入れた workflow について
      「Every action dependency the workflow uses must be present in the lockfile.」と書く。`uses:` を SHA で書いたまま lock に入れる形も有効で、拡張のリポジトリ自身の lock に、SHA を鍵にして `ref: 'v6.4.0'` を持つ項目がある。
    - ハーネスが届ける 2 つの action（`actions/checkout`・`jdx/mise-action`）は、どちらも `runs.using: node24` で、内部で別の action を使わない。lock の利点のうち、内部で使う action まで固定する部分は、今は効かない。
    - 退けた理由は、lock を派生リポジトリの持ち物にすると、自動のバージョンアップで sync が `.github/workflows/harness-checks.yml` の SHA を書き換えたときに、lock が古いまま残り、その workflow の実行が拒否されること。
      lock を直すには gh の拡張・ネットワーク・認証が要るので、自動のバージョンアップの中では追随できない。SHA だけなら、sync が書き換える `.github/workflows/harness-checks.yml` の中で固定が完結し、追随する。
    - 今の SHA の固定のままにし、actions.lock は入れない。内部で別の action を使う action を届けるようになったときは、この判断を見直す根拠になる。
- 残る制約: 項目 GH-token は、`jdx/mise-action` の `uses` のバージョンを `@vN` の形から読み、commit の SHA は「バージョンを読めない」として扱う（→ [GH-token は jdx/mise-action のバージョンと persist_github_token で、前の工程が token を後の工程へ書き出すかを決める](./doctor.md#gh-token-は-jdxmise-action-のバージョンと-persist_github_token-で前の工程が-token-を後の工程へ書き出すかを決める)）。
  ハーネスが届ける workflow は、入れる工程の env に `MISE_GITHUB_TOKEN`（secret）を置く形なので、バージョンに依らず pass で、判定表（`tests/doctor`）は SHA の形でも通る。
  SHA で固定した派生リポジトリ自前の workflow は、注釈の tag を読まないので、書き出すかを判定できず「数えない」になる。注釈を読む変更は、この決定の範囲の外（提案として Organizer に送る）。
- 残る制約（actions.lock）: 派生リポジトリが自分で `gh actions-lock` をリポジトリ全体に打って lock を作ると、`.github/workflows/harness-checks.yml` も lock に入る。次にハーネスが SHA を上げ、sync がそのファイルを書き換えると、
  lock が古いまま残り、その派生リポジトリの CI が落ちる。2026-11-02 時点では、どの派生リポジトリ（実測は 4 つ）も `.github/workflows/actions.lock` を持っていない
  （`gh api repos/<repo>/contents/.github/workflows/actions.lock` が 404）。この衝突を防ぐ検査は足していない。
- 出どころ: 2026-11-01。ユーザが決めた（「commit sha にしていいよ」）。検査の置き場と手順の形は Worker が決めた。
  2026-11-02。ユーザが、workflow の action の固定を actions.lock に変えられないかを求めた（Organizer のセッション）。調べた後にユーザが退けた
  （「lockを派生リポの持ち物にしたら更新が追随できなくならないか」「shaだけであれば追随が効くよね」「じゃあshaだけにする」）。

# 届ける workflow の jdx/mise-action は v5.9.0 に上げる

- 症状（実測）: 2026-12-23、届ける workflow の `jdx/mise-action` は v5.5.0 で、最新の Release は v5.6.2 だった。間の Release には、破壊的変更がある。
  届ける workflow は、この action に `version` を渡さず `install: false` だけを渡し、入れる工程の env に `MISE_GITHUB_TOKEN` を自分で置く。
- 決定: v5.9.0 に上げる（2027-01-01。根拠は下の 2027-01-01 の追記）。その前は v5.8.0（2026-12-30）と v5.7.0（2026-12-24）で、先に v5.6.2 に上げた（2026-12-23）ときの破壊的変更は、次のとおり判断した。根拠は、v5.5.0 から v5.6.2 の action の source の差と、ハーネスの init で作った試験用の派生リポジトリで
  mise 2026.12.15（linux-x64）を手元で実行した結果（分けた HOME、道具は未導入、token 無し。2026-12-23）。
  - `version` を指定しない実行で mise 2025.11.11 より前を断る: 当たらない。指定しないときに選ぶのは最新の側の Release で、cache に古い mise が在れば、断らずに更新する（source）。
  - `mise env` の失敗で工程が落ちる: ハーネスが置くファイルだけなら当たらない。`env --json`・`env --redacted --json`・`env --paths` は、ネットワークを切っても、
    GitHub の rate limit の 403 でも、終了コード 0 で警告を出すだけだった。`[env]` の壊れた設定では `--json` と `--dotenv` の両方が 1 で、v5.5.0 でも工程は落ちていた。
  - 値を書き出すための `mise env` に action の token を渡さない: 派生リポジトリで 1 つだけ、新しく落ちうる形がある。届ける workflow は派生リポジトリ自身の mise の設定も読むので、
    その `[env]` が `{{ env.MISE_GITHUB_TOKEN }}` を既定値なしで読むと、工程が落ちる（`mise env --json` は、値を仮に置くと 0、置かないと 1）。
  - GitHub Enterprise Server の token の扱いと、self-hosted の runner の項: 当たらない。届ける workflow は github.com の `ubuntu-latest` で動く前提。
  - doctor の GH-token の前提（action は既定で token を後の工程へ書き出さない）は変わらない。`persist_github_token` の既定は false のまま（source）。
- 理由と却下した案: `version` を指定しない使い方に当たる修正がある（署名の無い Release の一覧から古い mise を選ばせない・cache から戻した mise の確認・書き出す値を伏せる）。
  action の側は、最新の Release だけを支援すると書いている。却下した案は v5.5.0 に留める案（上の修正が入らず、当たる破壊的変更が上の 1 形だけ）。
- 残る制約: GitHub の runner での実行はしていない（届ける workflow は `workflow_dispatch` だけで起動し、上の判断はどれも実行の結果に依らない）。
- 追記（2026-12-24。v5.7.0 に上げる）: v5.6.2 と v5.7.0 の tag を比べた。action の定義ファイルと source は変わらず、本体の `package.json` の依存の変更は packslip 1.11.5 から 1.12.0 だけで、足されたのは別の action（upgrade。届ける workflow は使わない）である。
  配る bundle の差に、action 自身の処理（`run`・`setupMise`・`setEnvVars`・`exportMiseEnvironment`）と `persist_github_token` を読む箇所は含まれず、`install: false` の分岐も同じである。
  差は同梱した依存の更新である。token の扱いに関わる undici の 3 か所は読んだ。redirect 先の origin を正規化して比べ、別の origin なら認証の header を落として TLS の servername も引き継がない。proxy の agent は呼び出し側の header を写してから使い、環境変数の proxy の経路にも TLS の設定を当てる。
  packslip・sigstore・brace-expansion ほかの依存の差は読んでおらず、判断していない。
- 追記（2026-12-30。v5.8.0 に上げる）: v5.7.0 と v5.8.0（間の版は v5.7.1）を比べた。根拠は、action のリリースノート（以下「ノート」）、2 つの tag の source と配る bundle（以下「source」）、
  このマシンで実行した `git`・`gh api` と比較のスクリプト（以下「実行」）。取得した action のコードは実行していない。GitHub の runner でも起動していない。
  - 公開された security advisory は無い（実行。`gh api repos/jdx/mise-action/security-advisories` が 0 件）。
  - 本体の source の変更は、action の repository の index.ts・install-args.ts・uncached-tools.ts（新設）の 3 つで、action の定義ファイルの変更は `install_args` の説明文だけである。入力の既定値は変わらない（source）。
  - token: `persist_github_token` の既定は false のままで、token を扱う source（github-token.ts・env-export.ts）は変わらない。bundle でも、`setupGitHubToken`・`takeActionTokens`・`setEnvVars`・`exportMiseEnvironment` は
    同じで、`persist_github_token` と `MISE_GITHUB_TOKEN` を含む行も同じである。後の工程が受け取るものは変わらない（source と実行）。
  - 終了時の警告（v5.7.1 で追加。後の工程が入れた tool が cache に無いことを知らせる。ノート）は、届ける workflow では出ない。比較の元になる tool の一覧を記録するのは `install` が true の分岐の中だけで、
    記録が無ければ終了時の処理は何も出さない。届ける workflow は `install: false` を渡す（source。bundle の `run` でも同じ）。そのため `cache: false` などの指定は足さない。
  - 同じ分岐の中に cache の保存もあるので、届ける workflow の action は、v5.7.0 でも v5.8.0 でも mise の cache を保存しない。復元は試みる（source）。所要時間は測っていない。
  - install の flag を cache の鍵に含める変更（v5.7.1。ノート）は、`install_args` を渡さない届ける workflow の鍵を変えない（source）。
  - ノートの v5.8.0 の変更と、v5.7.1 の残りの 1 件（`upgrade` の token）は、別の action（`upgrade`）のもので、届ける workflow は使わない（ノート）。`upgrade/`・README・その repository の CI の差は読んでいない。
  - bundle: 作る道具の rollup が 4 から 5 に上がった（`package.json`。source）。`src/` の関数のうち中身が変わったのは `run`・`post`・`processCacheKeyTemplate` だけで、ほかは関数の追加である（実行。名前の接尾辞を除いて比べた）。
  - 同梱した依存でバージョンが変わったのは、packslip 1.12.0→1.12.1・fast-xml-parser 5.12.1→5.12.2・fast-xml-builder 1.3.2→1.3.4・ip-address 10.7.7→10.7.8・is-unsafe 2.0.3→2.0.4・lru-cache 11.6.0→11.6.6 で、
    undici・`@actions/*` は変わらない（実行。2 つの tag の `dist/licenses.txt` の比較）。
    この一覧は、`@tufjs/models` の下の別の minimatch を載せない。lockfile では、その minimatch が 11.0.15→11.0.22、依存の `@isaacs/nonrecursive-glob-match` が 1.1.4→1.1.10 で、
    後者は一覧と source map からは名前が無くなった（source と実行）。
  - 依存の中身: fast-xml-builder・ip-address・is-unsafe の差は読んだ（XML の書き出し、IPv6 の分類と port の検査、危険な文字列の判定の修正）。packslip と fast-xml-parser は、source map が持つ module の中身が同じだった（実行）。
    lru-cache（minify 済みの 1 行）と、`@tufjs/models` の下の minimatch（bundle では minify 版に置き換わった）と `@isaacs/nonrecursive-glob-match` の差は読んでおらず、判断していない。rollup の更新による bundle の構成の差も、全体は読んでいない。
  - 上げる理由: action の側が支援するのは最新の Release だけである（source。v5.8.0 の `SECURITY.md`）。届ける workflow の入力では、読んだ範囲で、token の扱いと cache の保存は変わらず、新しく失敗する経路は無かった（source）。
    却下した案は v5.7.0 に留める案。差の大部分は届ける workflow が使わない `upgrade` のものだが、留めると支援されない版のままになる。
- 追記（2027-01-01。v5.9.0 に上げる）: v5.8.0 と v5.9.0 を比べた。根拠は、action のリリースノート（以下「ノート」）、2 つの tag の source と配る bundle（以下「source」）、
  このマシンで実行した `git`・`gh api`・比較のスクリプト・`mise`（以下「実行」）。取得した action のコードは実行していない。GitHub の runner でも起動していない。
  v5.9.0 の公開（2026-12-31 12:59 UTC）から 1 日が経過した後に push した。
  - 公開された security advisory は無い（実行。`gh api repos/jdx/mise-action/security-advisories` が 0 件）。
  - 本体の source の変更は、action の repository の index.ts・download-retry.ts・min-version.ts の 3 つで、action の定義ファイルの変更は入力 `min_version` の説明文だけである。入力の既定値は変わらない（source）。
  - token: `persist_github_token` の既定は false のままで、bundle の `setupGitHubToken`・`takeActionTokens`・`setEnvVars`・`exportMiseEnvironment` は同じで、
    `persist_github_token` と `MISE_GITHUB_TOKEN` を含む行も同じである。後の工程が受け取るものは変わらない（source と実行）。
  - log の伏せ字: 復元した cache のディレクトリ名が、`mise ls` の出力を通じて、伏せる指定の値を log に出させることができた。v5.9.0 は `mise ls` の出力を保護する。
    `mise ls` は `install` が false でも実行するので、この修正は届ける workflow にも当たる。悪用には、その job が復元する cache への書き込みが要る（ノートと source）。
    cache の復元の出力は v5.8.0 でも保護していた。保存の出力の保護は v5.9.0 で足され、届ける workflow には、次の項の保存をする場合にだけ当たる（source）。
  - cache の保存: 上の 2026-12-30 の追記の「届ける workflow の action は、v5.7.0 でも v5.8.0 でも mise の cache を保存しない」は誤りである。保存しないのは、
    `install` の分岐の中で保存する mise の data ディレクトリ全体の cache と、`cache_tasks`（既定は false）の task の cache である。mise の本体の cache は、
    `install` の分岐の外にある `setupMise` が保存し、`cache` と `cache_save` の既定は true である。これは v5.7.0・v5.8.0・v5.9.0 のどれも同じである（source）。
    届ける workflow がこの保存をするのは、cache から戻した mise を入れ直したときである。対象は、版の下限（2025.11.11。v5.9.0 では設定の `min_version` も）より古い mise と、
    版の記録が無く検証に失敗した mise である。そのような cache は、同じリポジトリの別の workflow が保存したものに限られるので、まれである。上げる判断は変わらない。
  - 403: mise の取得が HTTP 403 を受けると、最大 5 回再試行する。恒久的な 403（github.com を遮る proxy など）では、失敗までに約 1 分かかる（ノートと source）。
  - `min_version`: action は、mise を入れる前に、作業ディレクトリから workspace までの mise の設定（`conf.d` と include されるファイルは読まない）の `min_version` を読み、
    入力より新しければそれを使う（source）。ハーネスは `min_version` をどのファイルにも書かない（実行。この repository の検索）。
    派生リポジトリの設定に `min_version` が無ければ、入れる mise の選び方は変わらない。読めないファイルと版でない値は飛ばす（source）。
    ある場合は、`minimum_release_age`（既定 24 時間）より新しい版も入る。届ける workflow は `workflow_dispatch` だけで起動し、読むのはそのリポジトリの ref の設定なので、これは退ける理由にしていない。
    存在しない版を指すと、mise の取得で失敗する。v5.8.0 でも、入れた mise が `min_version` を満たさないと `mise ls` が終了コード 1 になり（実行。mise 2026.10.17）、
    action は 0 以外で失敗するので（source）、同じ step が失敗していた。
    action が読むファイル名の 28 通り（7 つの名前と、接尾辞なし・`.local`・`MISE_ENV` の 2 つ）のうち、mise が読まないのは、`.config/mise` の下の `mise.<MISE_ENV>` の 2 つだけだった（実行。mise 2026.10.17）。
    届ける workflow は `MISE_ENV` を指定しない。
  - 依存: 増えたのは smol-toml 1.9.1 だけである（source。`dist/licenses.txt` と、action の repository の lockfile の差）。source map に内容がある依存の module は、smol-toml の 7 つが増えただけで、ほかは変わらない（実行）。
    action 自身の `src/` の内容は source map に無いので、bundle を top-level の宣言ごとに分け、名前の接尾辞を除いて比べた。差は、上の 3 ファイルの変更・smol-toml・コメントで説明できる（実行）。
  - smol-toml: bundle に入る parser の source を読んだ。ファイル・ネットワーク・プロセス・`eval` を使わず、`__proto__` の key で prototype を書き換えず、入れ子は 1000 段までである（source）。
    読んだのは source map が持つ内容で、bundle の宣言と一致することを比べた（実行）。
    公開された npm の advisory は 4 件で、どれも 1.8.0 以下が対象である（実行）。npm の配布物との照合はしていない。
  - 読んでいない差: `upgrade/`・README・CHANGELOG・action の repository の CI とテスト。
  - 上げる理由: action の側が支援するのは最新の Release だけである（source。v5.9.0 の `SECURITY.md`）。読んだ範囲で、token の扱いは変わらず、
    届ける workflow の入力では、v5.8.0 で成功していた実行が失敗する経路は無かった。log の伏せ字の修正と 403 の再試行は、届ける workflow に当たる。
    却下した案は v5.8.0 に留める案。上の 2 つの修正が入らず、支援されない版になる。
- 出どころ: 2026-12-23。Worker が判断し、Organizer が確認した。2026-12-24・2026-12-30・2027-01-01 の追記は Worker が確認した。
