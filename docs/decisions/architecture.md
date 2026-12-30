# architecture — 決定の記録

package 化の全体の形・ロードマップ・配置・Rust の実行ファイルの形・CLI の名前についての決定を、話題ごとに並べる。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にある。
今の形の説明は [docs/architecture.md / ハーネスの構造](../architecture.md#ハーネスの構造)にあり、
この記録は、その形に至った決定と、却下した案を残す。

# ハーネスは package としてバージョンを固定して配り、派生は設定・skill・役割文・配線だけを持つ

[ADR 候補]

- 症状（実測）: 2026-09-26 に、agents-template からハーネスの持ち物を切り出した。これでこのリポジトリはハーネスそのものを開発する
  リポジトリになったが、ソースの置き場は派生リポジトリへ写す形（.agents/harness/ の下）のままで、通常のアプリケーションとして
  管理できなかった。同日の実測は次のとおり。追跡ファイル 119 本。
  ルートを自分のファイルの位置から探すコードが 27 ファイル。
  .agents/harness という文字列がコードに 684 か所、文書に 250 か所。このリポジトリ自身の hook と skill の配線（Claude・Codex の設定と
  symlink）は、すべて .agents/ を指していた。リポジトリは private で、手元は Python 3.12.3・mise 2026.8.10・uv 0.12.15。
- 決定: 次の 4 つを、段階を分けて行う。
  - このリポジトリのソースの置き場は src 型にする（入口・道具と hook・文書・判定表を分ける）。
  - 派生リポジトリはファイルの写しではなく、この package をバージョンを固定して導入して使う。派生リポジトリが持つのは設定・skill・
    役割文・hook の配線だけで、写す道具と移行の仕組みは役目を終える。
  - このリポジトリ自身の hook と skill の配線は、ソースの置き場を直接指す。書き出した写しは追跡しない。
  - agents-template がハーネスを写す形で更新する計画は、新しい形ができるまで止める。
  段階は、1 設計と下調べ、2 package 化、3 派生リポジトリの受け取り方（init・sync・hook・version の下位コマンド、バージョンの固定ファイル、
  届けるファイルの一覧、写しの形からの移行、doctor が導入したバージョンと配線を見る形）、4 配る（tag と配布の手順・既存の派生リポジトリの
  移行）。各段階の個別の Issue は、前の段階の結果を見てから切る。決定後に、ユーザが次を足した。
  - package に入るものはすべて src/agents_harness/ の下の実体に置く（決定の訂正。2026-09-26。理由は下の「却下した案」）。
  - 段階 3 に template 系の下位コマンド（agents-template の checkout を渡して行う初回の bootstrap と、seed の 3 方向マージ）を含める。
    agents-template の Organizer の要件による（2026-09-26）。agents-template 自身は package を取り込む派生の 1 つになり、ハーネスの
    ファイルを clone に持たない。
  - guard を起動できないときは止める。private から取れないときの逃げ道は、段階 3 で実測してから決める（2026-09-26）。
  - 派生の形の判定表を回す CI の 3 工程は、移動の後から段階 3 で wheel と init の形に戻すまでの空白を認める（2026-09-26）。
- 理由と却下した案: 理由は症状に書いたとおり、置き場が派生へ写す形のままでは、通常のアプリケーションとして管理できないこと。
  却下した案は次のとおり。
  - package に入るものの実体をルート直下に置き、src/agents_harness/ からは symlink で取り込む形。ルート直下に、package に入るものと
    入らないものが混ざり、何が package の中身かをルートの一覧から読めない（ユーザの指摘による訂正）。
  - この決定のうち配布の手段は、のちに [配布は mise 経由にし、派生には sh の bootstrap だけを届ける](#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)
    と [ハーネスは Rust の実行ファイルで、配布は mise の github backend にする](#ハーネスは-rust-の実行ファイルで配布は-mise-の-github-backend-にする)
    で置き換わった。派生リポジトリがバージョンを固定した配布物だけを持つという方針は、そのまま残っている。
- 出どころ: 2026-09-26 のユーザの指示と上の実測。各段階の完了を受けて、2026-10-04 にユーザの判断で閉じた。
- 追記（2026-12-30。配布する文書の layout.md から移した理由）: ハーネスが配布するファイルを `.agents/` の下にまとめないと、2 つの問題がある。派生
  リポジトリの `scripts/` がハーネスの管理するファイルと派生リポジトリ自身のファイルの混在になり、どれを更新してよいのかが分からない。ハーネスを
  更新するときも、対象が 2 か所に分かれる。

# リポジトリのルートは対象の clone から 1 か所で決める

- 症状（実測）: 道具と hook は、リポジトリのルートを自分のファイルの位置から引いていた。package として導入するとモジュールの位置は
  対象リポジトリの外になり、対象を見つけられない。2026-09-26 の実測では、.agents を名前で探して上へ辿るコードが 27 ファイルにあり、
  設定を読む module は親ディレクトリを 2 階層数えてルートを決めていた。別のリポジトリを cwd にして、この checkout の入口で doctor を
  回すと、点検の evidence のルートが cwd のリポジトリではなく道具の在るリポジトリになった。
- 決定: ルートは 1 つの関数だけが決め、対象リポジトリの clone から引く。優先は次の順。
  - 起点（プロセスの cwd。hook では payload の cwd）が、ホストが渡す CLAUDE_PROJECT_DIR の clone の中にあれば、そのディレクトリ。
  - それ以外は、起点から上へ .git を探して最初に見つかったディレクトリ（git は起動せず、GIT_DIR も見ない）。
  - 起点がどの git の clone にも属さなければ CLAUDE_PROJECT_DIR。それも無ければ cwd。
  --target のような引数は足さない。別の clone を対象にするときは、その clone を cwd にして起動する。コードの置き場を探す .agents の探索は、
  import のためだけに残し、package 化の段階で import ごと置き換える（Organizer の読み替え）。
- 理由と却下した案: cwd は起動する側が子プロセスごとに渡し直せるが、環境変数は子へそのまま受け継がれる。CLAUDE_PROJECT_DIR を起点の
  中だけで効かせると、入れ子のリポジトリの中で hook が起きても、プロジェクトの設定を使い続ける。却下した案は、対象を指定する
  引数を足す形。呼び出しごとに引数を渡し忘れる余地が増えるため、cwd で決める形にした。ルートを自分のファイルの位置から引く形は、
  package として導入できないので採らない。Claude Code が hook を起動するときの cwd は測っておらず、git の外で起動された場合は
  3 番目で CLAUDE_PROJECT_DIR に倒す。
- 出どころ: 2026-09-26。Worker が決め、Organizer が確認方法を読み替えた。
- 追記（2026-12-30。配布する文書の layout.md から移した理由と実測）:
  - 起点（cwd）を第一の根拠にするのは、起動する側が子プロセスごとに選んで渡せる値だからである。テストは仮のリポジトリを cwd にしてツールを起動する。
    環境変数は子へそのまま受け継がれるので、`CLAUDE_PROJECT_DIR` を先にすると、フックから別の clone へ起動したツールまで元のプロジェクトを指す。
    入れ子のリポジトリ（`tmp/` の下の clone など）の中でフックが起動しても、プロジェクトの設定と一覧を使い続ける。
  - `CLAUDE_PROJECT_DIR` は Bash ツールの子プロセスには渡らない（Claude Code 2.1.283、2026-09-26）。渡るようになっても、別のリポジトリへ移って起動
    したツールがセッションのプロジェクトを指さないようにする。
  - 起点がどの git の clone にも属さないときに限って `CLAUDE_PROJECT_DIR` を使うのは、フックがどの cwd で起動されるかを測っていないためである。
    git の外で起動されたフックが、設定を見つけられずに既定値で動くことを避ける。
  - `.git` を git の起動なしで検索するのは、guard が Bash の呼び出しのたびにここを通るためである。
  - ツールのファイルの位置からルートを決めると、階層が深くなるにつれて親ディレクトリの数がディレクトリごとに変わり、数え直して書き分けても、
    次の移動でまた壊れる。

# ソースは .agents/ の外の src 型に置く

- 症状（実測）: ハーネスのソースは派生リポジトリへ写す形の置き場（.agents/hooks/ と .agents/harness/）にあり、このリポジトリを通常の
  アプリケーションとして扱えなかった。2026-09-26 の実測では、.agents/ の下を名指す行が 1203 行あり（ソースの置き場 1022・派生側の
  界面 169・散文 12）、移動で書き換わるのは 1022 行。.agents を名前で探すファイルが
  27 本。このリポジトリ自身の配線は、Claude の設定の hook の command 7 項目・Codex の設定・tmuxp・git の hook が、すべて
  .agents/ の下を指していた。CI の 3 工程（写しの形の clone を組んで回すもの）は、移動の後には clone を組めない。doctor の項目のうち、
  派生の形の事実を見るものは、移動の後にこの clone で fail になる。
- 決定: hook・道具・判定表・文書・台帳を .agents/ の外の src 型の配置へ移す。.agents の探索は無くす。
  このリポジトリ自身の配線は、入口に
  hook <名前> を付けた command にし、skill の symlink は skills への 1 本にし、.claude/hooks は置かない。doctor に
  「ハーネスのリポジトリ」の見方を足し、派生の形の事実を見る項目がこの clone で fail にならない形にする（何を n/a・unknown にしたかは
  理由つき）。CI から派生の形の 3 工程を外す。移動の間は、動いているセッションが停止しないように、古い配線が起動する先に薄い転送
  ファイルを追跡したまま残し、全セッションが新しい配線で起動し直したあとに、転送ファイルと、その判定表を消した。細部の決定は次のとおり。
  - 入口に、リンクの棚卸しと掃きの下位コマンドを足す（skill を入口だけを名指す形に直すのは、移動のあとに別に行う）。
- 理由と却下した案: 理由は、ソースが写す形の置き場にあると、このリポジトリを通常のアプリケーションとして扱えないこと（上位の決定による）。実測（2026-09-26）: Claude Code 2.1.283 は、プロジェクトの設定から読んだ入口の command で
  SessionStart・UserPromptSubmit・PreToolUse の guard（git add -A を deny）・Stop を起動し、skill が 5 本一覧に出た。codex-cli 0.157.0 は
  skill の根が実パスの 1 つになり 5 本出た。git 2.43.0 では、相対の core.hooksPath の hook の $0 は githooks/pre-commit で、cwd は
  作業ツリーの最上位だった。却下した案は、ルート直下の実体と symlink 8 本で取り込む配置で、このあとユーザの指摘で改めた
  （次の記録）。
- 出どころ: 2026-09-26。ユーザの判断（派生側の置き場も変える・CI の空白と全セッションの再起動を認める）と、Organizer の着手前の決定。
  2026-10-04 に Organizer が閉じた。
- 追補: git 2.43.0 では、相対の core.hooksPath の hook をサブディレクトリから commit して起動しても、`$0` は hook の置き場からの相対の形で、cwd は作業ツリーの最上位だった（2026-09-26）。

# package に入るものは src/agents_harness/ の下の実体に置き、ルート直下は package 外だけにする

- 症状（実測）: 直前の移動の配置は、package に入るデータ（入口・文書・skill・役割文・git の hook・台帳・mise の道具の宣言）の実体を
  ルート直下に置き、src/agents_harness/ からは symlink 8 本で取り込んでいた。ルート直下に、package に入るものと入らないもの
  （.github/・.agents/・tests/・README）が混ざり、何が package の中身かをルートの一覧から読めなかった（ユーザの指摘、
  2026-09-26）。
- 決定: package に入るものはすべて src/agents_harness/ の下に実体として置き、symlink は無くす。ルート直下には、package に含まれない
  もの（.github/・.agents/・tests/・README・このリポジトリ自身の文書と自己検査の設定）だけを置く。このリポジトリの
  mise が読む置き場の道具の宣言は、package の中の実体への symlink 1 本にする。自己検査の設定は .config に置き、のちに
  .config/agent-harness.toml の docs の節へ統合した。このリポジトリ自身の決定は docs/decisions/ に置く（決定の当時は docs/package.md）。ルートの入口は、
  移行期間の転送 1 本だけを残した。core.hooksPath が移す前のどの置き場を指していても、git-hooks と SessionStart が新しい置き場へ
  向け直す。
- 理由と却下した案: package に入るものと入らないものをルートの一覧で分けると、何が package の中身かが一覧から読める。確認した結果
  （2026-09-26）: find src -type l が空。mise 2026.8.10 の mise ls --current が、symlink 越しにハーネスの道具 7 つ
  （actionlint・bun・ruff・shellcheck・taplo・uv・yamllint）を出した。git 2.43.0 では、hook の $0 が src/agents_harness/githooks/pre-commit
  になった。却下した案は、直前のルート直下 + symlink の形で、上の症状のとおり。
- 出どころ: 2026-09-26。ユーザの指摘による決定 1 の訂正（Organizer が承認）。2026-10-04 に Organizer が閉じた。
- 追記（2026-12-29。docs/package.md から移した事実）:
  - クラウドの初期化（hooks/session_start_remote.sh）は、package に移したときは `.sh` のまま置いた。移動と
    書き直しを同じ commit の列に混ぜないため。今の本体は `crates/agents-harness/src/hooks/session_start_remote.rs`。クラウドのセッションで mise を入れる形は
    [docs/distribution.md / bootstrap](../distribution.md#bootstrap)。
- 追記（2026-12-29。docs/package.md から移した実測）:
  - 道具の宣言の symlink（`.config/mise/conf.d/harness-tools.toml`）を mise 2026.8.10 が越しに読むことを `mise ls --current` で確認した（2026-09-26）。
- 追記（2026-12-30。配布する文書の layout.md から移した経緯）: ツールのディレクトリを移したとき、ツールを直接指定していた派生リポジトリのファイル
  （seed の 10 ファイル・51 行と `package.json`）と、clone ごとのフックを全部書き換えることになった。サブコマンドで指定していれば、ディレクトリを
  移しても package の中の対応表を直すだけで済む。

# 配布は mise 経由にし、派生には sh の bootstrap だけを届ける

[ADR 候補]

- 症状（実測）: 派生リポジトリに届く入口は 587 行の Python のスクリプトで、バージョンの固定ファイルの読み取り・環境の導入とバージョンの照合・取得元の
  制限・guard の代替の deny・SessionStart の知らせの待ち・開発用の環境の起動方法などを持っていた。hook の配線・git の pre-commit・
  役割文・permissions.allow の規則・README の手順は、すべてこの入口を /usr/bin/python3 経由で名指していた。一方、ユーザの端末には
  mise で CLI が入るが、リポジトリの中で打つと固定したバージョンではなく、端末の CLI のバージョンで動いた。2026-09-30 の実測（mise 2026.8.10・
  uv 0.12.15・git 2.43.0・codex-cli 0.158.0。置き場は作業ディレクトリに閉じた）: mise exec は 177 ミリ秒、mise where と直接の起動は
  42 ミリ秒。conf.d のバージョンの固定は、trust の無い clone の中で効いた。git の pre-commit は PATH を絞っても動き、Claude の hook の環境でも
  動いた。Codex の sandbox は、read-only と workspace-write のどちらでも、入っていれば動き、入っていないと dns error になった。
- 決定: 人も、エージェントのセッションも、CLI の名前で下位コマンドを呼ぶ。派生リポジトリには、POSIX sh の bootstrap（30 行前後。
  行数の上限を判定表が見る）だけを届ける。bootstrap の役目は、mise を探す・ハーネスのリポジトリでは開発用の分岐を起動する・
  mise where で置き場を引いて exec する・入っていなければ mise install を起動する、の 4 つで、入れられないときは止める（guard には
  deny を返し、導入のコマンドと先頭の AGENT_GUARD_OK=1 だけを通す。ほかの hook には 1 行知らせて 0、CLI には導入のコマンドを出して 1。
  導入のコマンドの照合は、閉じの引用符までの値の全体で行い、続けた && や ; は deny）。SessionStart の知らせの待ちと version の答えは、
  bootstrap でなく package の側に持つ。バージョンの固定は、conf.d の 1 行に置く。commit の SHA による固定はやめて tag だけにし、派生
  リポジトリで mise を必須にする。hook の配線は bootstrap をパスで呼ぶ。許可の規則は、配線と一緒に届ける。conf.d の守りは 2 つ置く。
  1 つは、conf.d のバージョンの固定ファイルへの書き込みを guard が止める（守り A。書くのは init と sync だけ）。もう 1 つは、道具が
  1 つだけであることを doctor が見る（守り B）。守り A の判定は、そのパスが現れる区切りのうち、宛先がそのパスのリダイレクト・
  宛先が変数のリダイレクト・sed -i・読むだけのコマンド以外・削除と、git の rm・mv・checkout・restore を止め、AGENT_GUARD_OK=1 でも
  外れない側に置く。Write・Edit は書き込み先、apply_patch は追加・更新・移動・削除のヘッダを見る。許可の規則は、CLI の名前で呼ぶ形と
  bootstrap をパスで呼ぶ形の 2 つを 11 個ずつ持ち、前の形の規則の取り下げの一覧を delivery に置く（sync が読んで取り下げる）。判定表は、
  作業ディレクトリに閉じた mise と bootstrap で組む。MISE_OFFLINE は bootstrap に付けず、判定表の側だけで付ける。
  入口のバージョンの定数は bootstrap に移さない。sync と init の「次にすること」には、git add と commit を、それぞれ単独のコマンドで打つ旨を足す。
  Codex の hook の配線が変わると、Codex は次の起動で hook の review を求めるので、その旨も sync が知らせる。
- 理由と却下した案: 派生リポジトリに届けるものを、導入のフックだけにする（ユーザの決定）。実測した止まり方は、
  conf.d のパスを持つ区切りで、宛先が変数のリダイレクト・for・bash -c・xargs を使う形で、単独の git add と git commit・&& や ; で
  分けた区切り・ファイル名宛てのリダイレクトは通る。agents-template の Organizer が、検査の出力のファイル流しと commit を 1 つの
  コマンドにまとめて止まった事例では、&& だけでは再現せず、止まる形が含まれていたと見ている。MISE_OFFLINE を bootstrap に付けない
  理由は、ネットワークの無いマシンで付けると uv が 10.4 秒待つため（付けなければ 35 ミリ秒で 1 を返す）。bootstrap 経由の guard は 1 回
  52 ミリ秒。Codex の実測（2026-09-30）: workspace-write の sandbox で、信頼した hook が git add -A の
  --dry-run を止めた。却下した案と限界は次のとおり。バージョンの固定を conf.d でなく、今の固定ファイルに残して bootstrap が読む形は
  採らなかった。守り A は、1 つの区切りの中にパスの全体が現れる形だけを見るので、パスを区切りをまたいで書く形と、ディレクトリを
  宛先にする形は止められない。その分は守り B の doctor が後から見る、として受け入れた。
- 出どころ: 2026-09-30。ユーザの決定と承認（Organizer の条件: bootstrap は導入のフックと exec だけ・conf.d の守りは A と B の両方・
  未決の整理・「バージョン」を「バージョン」に）。設計は Worker の案で、実測を添えた。2026-10-04 に Organizer が閉じた。
- 追補（バージョンの選ばれ方）: mise の本来のバージョンの選び方で、clone の中（下の階層を含む）では固定したバージョン、clone の外ではユーザのグローバルのバージョンが選ばれる。固定は tag を明示するので、mise の
  minimum_release_age の絞り込みは効かない。ハーネスのリポジトリに固定の 1 行を置かないのは、置くと、名前で呼ぶ `harness` が開発中の clone ではなく出したバージョンを起動するため。
  - 実測（2026-10-23、mise 2026.10.17、WSL2。設定・data・cache・state・HOME を作業ディレクトリに閉じ、`MISE_OFFLINE=1`）: 置き場 0.2.8 と 0.2.11（それぞれ `echo` するだけの偽の `harness`。道具の置き場に mise の backend の記録（隠しファイル）を置いた）を installs に置き、
    グローバルの設定に `"github:Vaduz/agents-harness" = "v0.2.11"`、clone の conf.d（`[tools]` だけの別名のファイル）に `"v0.2.8"` を書いた。trust していない clone の中では、clone のルートでも下の階層でも、バージョンなしの
    `mise where`・`mise current`・`mise exec -- harness` がどれも 0.2.8、clone の外は 0.2.11 だった。shims はこの回は測っていない（2026-09-30 の mise 2026.8.10 では、同じ配置で shims も clone の中が固定したバージョン、外がグローバルのバージョンだった。当時の道具の名前は別の backend のもの）。
- 追補（conf.d の守りが答える脅威）: 名前で呼ぶ `harness` は、mise の shims の上で、その名前の実行ファイルを持つ道具を選ぶ。エージェントが conf.d に同じ名前の実行ファイルを持つ別の道具を足すと、permissions.allow で確認なしに通る
  `harness <サブコマンド>` がその道具を起動しうる。守り A の guard と、守り B の doctor はこれに対するもの。
- 追補（`MISE_OFFLINE` を付けないこと、harness を配布する形での実測）: 2026-10-23、mise 2026.10.17、WSL2。`unshare -rn` でネットワークを外し、`MISE_OFFLINE` を付けずに、設定・data・cache・state を作業ディレクトリに閉じ、
  `MISE_USE_VERSIONS_HOST=false` を付けた mise で `mise install github:Vaduz/agents-harness@v9.9.9` を 3 回起動した。どれも 0.02 秒以内に dns error で 1 を返した。
- 追補（`mise exec` を使わないこと、同じ形での実測）: 2026-10-23、mise 2026.10.17、WSL2。設定・data・cache・state を作業ディレクトリに閉じ、`MISE_OFFLINE=1`。置き場に v0.2.8 を置いた clone で、
  `mise where github:Vaduz/agents-harness@v0.2.8` は 10 回で合計 75 ミリ秒（1 回あたり約 7.5 ミリ秒）、`mise exec -- harness` は 10 回で合計 1.38 秒（約 138 ミリ秒）だった。入っていないバージョンの `mise where` は 8 ミリ秒で 1 を返し、`mise exec` は導入に進んだ（オフラインなので失敗した）。
- 追補（hook を起動する環境の実測）: 2026-09-30、Ubuntu 24.04.4（WSL2）・mise 2026.8.10・git 2.43.0・codex-cli 0.158.0（Codex の配線の確認は 0.159.1）。mise の置き場（設定・data・cache・state）は全部 tmp/ の下の作業ディレクトリに閉じ、ユーザの global の設定と data には触らなかった。
  bootstrap に見立てた sh（mise を探し、`mise where` で引いて exec する）は、今の道具とは別の名前（当時の配布の道具）で `mise where` を引いた。測ったのは hook を起動する環境（PATH と sandbox）で、道具の backend には依らない。
  - git の pre-commit: 今の環境からの commit でも、PATH=/usr/lib/git-core:/usr/bin:/bin の環境からの commit でも、bootstrap の形が固定したバージョンを起動した（後者は `~/.local/bin/mise` で見つけた）。git が渡す GIT_INDEX_FILE は mise の動きに影響しなかった。
  - Claude Code の hook: 動いている claude の環境変数（PATH に `~/.local/bin` が在る）で起動すると、bootstrap の形が動いた。
  - Codex: ユーザが信頼を与えた agents-harness の clone で、使い捨ての tmux サーバから sandbox の read-only と workspace-write で起動し、道具のコマンドの環境へ mise の置き場を `-c shell_environment_policy.set.…` で渡した（モデルの発言は計 4 回。最初の 2 回は置き場が届かなかったもの）。
    固定したバージョンが入っていれば、どちらの sandbox でも bootstrap の形（41 ミリ秒）・`mise where`・`mise exec`・conf.d のバージョンの読み取りが動いた（mise の data は読むだけで足りる）。
    入っていないと、mise はバージョンを問い合わせようとして、sandbox がネットワークを止めるので dns error で 1 を返した。Codex の道具のコマンドの環境は、ペインのシェルの環境ではなく共有の daemon の環境で、ペインで渡した MISE_*_DIR は届かなかった（`-c shell_environment_policy.set.…` で渡すと届いた）。
  - Codex の配線の確認（codex-cli 0.159.1）: このリポジトリの Codex の配線を bootstrap をパスで呼ぶ形にした後、使い捨ての tmux サーバから workspace-write の sandbox で codex を起動した。起動時に「Hooks need review / 1 hook is new or changed」が出た（配線の中身が変わると、ユーザの設定の hook の信頼の hash が合わなくなる。
    「Continue without trusting」では hook が動かない）。Review からこの hook だけを信頼し、モデルに `git add -A --dry-run` を 1 回だけ打たせると、「Blocked by hook」で guard の deny の理由が出た（bootstrap の開発用の分岐から guard が起動した。モデルの発言は 1 回）。
- 追補（bootstrap と harness の分担）: bootstrap にバージョンの文字列を持たせない（2026-09-30）のは、bootstrap は sync が中身で一致させる届けるファイルで、バージョンの文字列で追う必要が無いため。doctor は届けた bootstrap と同梱の bootstrap の中身が一致することを見て、release-check は Cargo.toml の version と tag を照合する。
  SessionStart の知らせは、Organizer が 2026-09-30 に、起動している実行ファイルと固定の置き場が違うときの 1 行だけと決めた。同時の導入は mise の置き場の錠に任せるが、github backend の同時の導入は測っていない。
- 追補（2026-12-29。Organizer の判断）: 上の「MISE_OFFLINE は bootstrap に付けず」に例外を 1 つ置く。`hook guard` がバージョンを付けて呼ぶ
  `mise where` にだけ `MISE_OFFLINE=1` を付ける（固定の tag の `v` を外すことと、比べた状態は
  [guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す](./hooks.md#guard-を起動できないときは-bootstrap-が-deny-を返し導入のコマンドだけを通す)）。
  入っていないバージョンの `mise where` は、応答の無いネットワーク（接続を受けて応答しないプロキシ、data が空の隔離した mise、mise 2026.10.17）で
  1 回 6.0 秒かかり（`MISE_NO_CONFIG=1` でも同じ）、2 回引く guard は timeout の 10 秒を超えて打ち切られ、呼び出しが通っていた。変数を付けると
  9 ミリ秒で「入っていない」と答えた。上の理由（ネットワークの無いマシンで付けると 10.4 秒待つ）は当時の backend の導入の測定で、guard は
  インストールしないので、この引き方には当たらない。
- 追記（2026-12-29。docs/distribution.md から移した事実）: npm の scripts（package.fragment.json の `check:*`）と CI の工程も、hook と同じく
  bootstrap をパスで呼ぶのは、Organizer の判断（2026-09-30）である。

# ハーネスのリポジトリでは bootstrap の開発用の分岐を打つ（mise の env で PATH に足す案は採らない）

- 症状（実測）: 人もセッションも CLI の名前で下位コマンドを呼ぶ形では、ハーネスのリポジトリで開発用の環境の実行
  ファイルを PATH に足す方法が必要だった。mise 2026.8.10（このマシン・作業ディレクトリに閉じた置き場。2026-09-30）で、env の節を持つ
  設定は trust を要した。trust の無い clone では、同じ clone の道具の節の道具も、ユーザの global の道具も PATH に入らず、lint が警告なしに
  飛んだ。mise exec は、非 TTY で trust されていない設定に当たると、確認なしに trust の記録を書いた。
- 決定: ハーネスのリポジトリの中でセッションと人が打つのは、bootstrap の開発用の分岐（このリポジトリのソースの bin の bootstrap に
  下位コマンドを付ける形）にする。permissions.allow は、このリポジトリも配線と同じ形で、パスだけを置き換える。あわせて、役割文・
  ハーネスの文書・README・CI の名指しを CLI の名前の形に書き換え、見出しを「バージョンの固定と導入」に改める（「バージョン」の語は
  「バージョン」に、「入口」の語は派生では bootstrap、CLI では CLI に読み替える）。ハーネスのリポジトリでの読み替えのパスは、届ける
  ときに書き換わって誤った文になるので、layout.md の例の 1 か所だけに書き、書き換えの例外の一覧で外す。
- 理由と却下した案: 却下した案は、mise の env で開発用の実行ファイルの置き場を PATH に足す形。上の実測のとおり、trust の副作用で
  道具が黙って外れる。permissions.allow を、開発用の環境の実行ファイルを名指す形にする案は、配線の照合（置き換え 1 回）と合わないため
  採らず、先に置いた形のままにした（Organizer の判断）。
- 出どころ: 2026-09-30。Worker が実装し、役割文の書き換えは Organizer の承認した案。Organizer が検収した。
- 追補（実測の条件と内訳。2026-09-30、mise 2026.8.10、WSL2、作業ディレクトリの外のスクラッチのディレクトリ）: 却下した案は、このリポジトリの .config/mise/conf.d/ に開発用の設定を置き、mise の `[env]` の `_.path` で開発用の実行ファイルの置き場を PATH の先頭に足すもの。
  `[env]` のファイルと `[tools]` だけのファイルを conf.d に並べると、trust する前は `mise env`・`mise hook-env`・`mise which`・`mise ls --current` が「not trusted」で非 0 になり、`mise hook-env` は PATH を 1 つも足さなかった。`[env]` のファイルを外すと、`[tools]` だけのファイルは trust なしで読まれた。
  非 TTY の `mise exec` が書いた trust の記録は、ユーザの状態の置き場の trusted-configs である。

# ハーネスは Rust の実行ファイルで、配布は mise の github backend にする

[ADR 候補]

- 症状（実測）: ユーザは、ハーネスを Rust の実行ファイルにして mac と linux で動くようにする決定をした（2026-10-01）。配布と build の
  実測（2026-10-01。Ubuntu 24.04・mise 2026.8.10）は次のとおり。
  - mise の ubi backend は非推奨の警告を出し、2027.1.0 で消える。github backend は同じ一覧と資格情報の扱いを持つ。
  - private の Release の一覧は、GITHUB_TOKEN か gh の設定のどちらか一方で取れる（無ければ 404）。資産は API の endpoint へ切り替えて
    取り、照合は GitHub の API の digest で行う（checksums.txt は使わない）。置き場は installs の下の道具名と tag の名前のディレクトリの
    直下に、実行ファイルが 1 つ展開される（bin/ は挟まらない）。mise where と exec は 20 ミリ秒。
  - tag を明示すれば、24 時間以内の prerelease でも入る（2.2 秒。mise は v を付けた tag、付けない tag の順に Release を引く）。一覧には prerelease が
    出ず、24 時間以内の Release は minimum_release_age で隠れる。
  - 試験用の crate を、cargo-zigbuild で linux（musl・gnu）と apple-darwin（aarch64・x86_64・universal2）に build できた（15〜24 秒）。
    aarch64-apple-darwin は ad-hoc の署名が付く。起動は 0.74 ミリ秒。出力の先の head が先に終わると、Broken pipe の panic が出る。
  - mise の rust は 10 秒、zig と cargo-zigbuild は 18 秒で入る。変更の無い cargo build は、直接起動して 23 ミリ秒、mise exec 経由で
    192 ミリ秒。
  - v の付いた tag（v0.0.0-probe の形）: conf.d にはどちらの形でも入る。置き場の名前と mise current の答えは v を外した形になるので、
    比べるときは頭の v を外す。
  - GitHub Actions の無料枠は月 2,000 分で、macOS の runner は 10 倍で数える。
- 決定: 次の形にする（ユーザの承認、2026-10-01）。
  - crates/ の workspace に Rust の crate を置き、Rust の toolchain・zig・cargo-zigbuild は、開発用の mise の宣言から入れる。
  - 配布は mise の github backend にする。conf.d の行は github の道具の名前に tag を書く形で、bootstrap はその置き場の直下の
    実行ファイルを exec する。
  - 届けるデータはバイナリに同梱する。判定表は Rust の統合テストで、バイナリを起動して出力・終了コード・clone の変化を見る。
  - 標準出力が先に閉じたときの SIGPIPE を既定に戻し、黙って終わる。
  - Release の資産と作り方の手順を決める。
- 理由と却下した案: 却下した案は次のとおり。配布の backend として ubi を使う案は、上の実測のとおり非推奨のため採らず、github backend に
  した（ユーザに報告）。mac のバイナリを CI で tag ごとに作る案は、macOS の runner が無料枠を 10 倍で数えるため採らず、Linux からの
  クロスビルドか、ユーザの mac での作成を候補にした。
- 出どころ: 2026-10-01。ユーザの決定と、設計の承認（Organizer の判断で ubi を github に替え、ユーザに報告）。2026-10-04 に Organizer が閉じた。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  2026-10-01。Ubuntu 24.04.4（WSL2）・mise 2026.8.10・rust 1.98.1（mise の rust）・zig 0.15.2・cargo-zigbuild 0.23.4・curl 8.5.0。mise の
  設定・data・cache・state と CARGO_HOME・RUSTUP_HOME は、全部 tmp/ の下の作業ディレクトリに閉じ、ユーザの mise・cargo・`~/.local/bin`
  には触らなかった。試験用の Release（tag probe-121。prerelease・Latest にしない。実測の後に消した）を Organizer が置いた。
  - 根拠 — 試験用の crate で、include_dir・toml・serde_json・regex の crate と子プロセスが、全部の target で build でき、
    linux で動いた。
  - `mise install ubi:Vaduz/agents-harness@v0.3.2` が ubi の非推奨の警告（mise 2026.8.10。「deprecated … Use the github backend
    instead … This will be removed in mise 2027.1.0」）を出した。`github:Vaduz/agents-harness` は同じ一覧と
    資格情報の扱いで、警告を出さなかった。private の Release の一覧は、GITHUB_TOKEN か HOME の gh の設定（hosts.yml）のどちらか
    一方で取れ、どちらも無いと 404。
  - 試験用の crate（include_dir・toml 0.9・serde_json・regex・子プロセスの git）を、cargo-zigbuild で x86_64・aarch64 の
    linux-musl、x86_64-linux-gnu.2.17、aarch64・x86_64・universal2 の apple-darwin に build できた（1 つ 15〜24 秒。strip と lto で
    1.7〜2.1MB）。musl は静的リンク。git を起動しない起動は 0.74 ミリ秒。`| head` で Broken pipe の panic が出た。
  - mise の rust の宣言（バージョン 1.98.1 と targets）で、rustup ごと 10 秒で入り、targets も足された。zig と cargo-zigbuild
    （公開の Release のバイナリ）は 18 秒。
  - probe-121 の 4 つの資産のうち、linux-x64 では mise が x86_64-unknown-linux-musl の資産を選んだ。tag の
    明示で 2.2 秒で入った。private なので、ブラウザの URL ではなく API の資産の endpoint から取った。置き場は
    installs の下の github-vaduz-agents-harness/probe-121/agents-harness（bin/ は挟まらない。当時のバイナリの名前）。
  - 試験用の crate で、変更の無い cargo build を 10 回打った平均。cargo を直接起動して 23 ミリ秒、mise exec 経由で 192 ミリ秒。
  - v の付いた試験用の tag（v0.0.0-probe121。prerelease・Latest にしない。実測の後に消した）を Organizer が置いた。
    conf.d に `"v0.0.0-probe121"` を書いた clone でも `"0.0.0-probe121"` を書いた clone でも、mise は `releases/tags/v0.0.0-probe121` を引いて入れ、
    置き場の名前は installs の下の github-vaduz-agents-harness/0.0.0-probe121（隣に 0・0.0・latest の symlink）、`mise current` の答えは
    0.0.0-probe121 だった。ls-remote には出なかった（prerelease）。
  - 根拠 — tag の明示（conf.d の固定でも）なら、公開から 24 時間以内でも prerelease でも入る。一覧（ls-remote）には
    prerelease は出ず、24 時間以内の Release は minimum_release_age で隠れる。clone の中の `mise where`（バージョン無し）が固定の置き場を
    返し、where と exec は 10 回の平均で 20 ミリ秒。照合は GitHub の API の資産の digest（sha256）で、checksums.txt は使わない。
  - 根拠 — Linux から cargo-zigbuild で linux-musl の 2 つも apple-darwin の 2 つも build できた（1 つ 15〜24 秒）。
    aarch64-apple-darwin には ad-hoc の署名が付く（minos 13.0）。mac で起きるかは macOS の開発機で release-assets の実行確認と mise の導入確認を行う。

# 同梱は追跡ファイルだけを build.rs で写す

- 症状（実測）: Rust の crate は無く（2026-10-01 時点）、骨組みを 1 本入れる必要があった。閉じた mise で置き場を手で作るとき、
  置き場に .mise.backend.toml が無いと、ネットワークに出ない mise は、v の付いた固定を v を外した名前の置き場に結び付けなかった。
  本物の導入では mise がこのファイルを書く。
- 決定: workspace（ルートの Cargo.toml。resolver 3）と crate（edition 2024）を置き、Cargo.lock は追跡し、行の幅は rustfmt.toml で
  決める。build.rs が git ls-files の追跡ファイルだけを出力ディレクトリに写し、それを同梱の読み手が読む。同梱した一覧は、隠しの
  開発用の下位コマンドが、パスと sha256 を sha256sum と同じ形で出す（--help には出さない）。判定表の共通の部品は、閉じた mise と
  派生の clone の組み方を持つ。check --harness に Rust の lane を足す。
  release-check は crate のバージョンも tag と照合する。開発用の mise の宣言は、rust・zig・cargo-zigbuild の tools だけで、env の節を
  持たない。
- 理由と却下した案: 追跡ファイルだけを写すのは、未追跡のファイルが同梱に混ざらないようにするため。sha256 は、依存を増やさないため crate の
  中に持ち、sha256sum との一致を判定表が見る。確認した結果（2026-10-01）: 4 つの target を cargo-zigbuild で 13〜16 秒、0.9〜1.0MB で
  build できた。却下した案は、sha256 の crate を依存に足す形（依存を最小にする方針）。
- 出どころ: 2026-10-01。Worker が Organizer の承認した構成の案で実装し、Organizer が検収した。

# Rust の依存は serde_json と regex だけを足す

- 症状（実測）: 標準ライブラリに無い JSON の読み書きと正規表現が要った。regex crate は後読みを持たない。読み込んだ TOML のエラーの文面は、
  toml crate のものになる。子の出力は、UTF-8 として読み、読めないバイトは置き換える。さらに、閉じた mise（2026-10-01、mise 2026.8.10・
  github backend）で、installs の下に手で置いた置き場に対して、conf.d の固定が v 付きだと、mise where は置き場を返すが、mise install は
  入っていないとみなして取得に行く。固定が v 無しなら mise install は 0 で終わる。
- 決定: 直接の依存は serde_json と regex の 2 つだけを足す（include_dir と toml に続けて）。serde_json は、隠しの下位コマンドの出力
  （キーを並べ替えた JSON）・delivery の照合で読む設定・conf.d と設定の雛形の引用・hook の入出力に使う。regex は、届ける .md の
  名指しの書き換え・端末の色付けを落とす処理・バージョンの数の並びに使う。後読みは、前の 1 バイトを調べる形に書く。
  子プロセスの部品は、起動できない場合と時間切れの場合を分けて返す形にする。派生の clone を使う確認は、既定の組に入れず、判定表が組む。
- 理由と却下した案: 標準ライブラリで書けないものだけを足し、理由を Issue のコメントに残す。間接の依存は、全 target の build を
  確認した crate の組から入るものに限る。TOML の読み誤りの位置は、`(at line L, column C)` の形で
  後ろに付ける。却下した案は、依存を増やさずに JSON と正規表現を手で書く形（誤りの余地が大きい）。
- 出どころ: 2026-10-01。Worker が理由を書き、Organizer が検収した。
- 後の決定: dashboard（`harness watch`）のために libc と ureq（rustls の組。2026-12-24 からは rustls も直接の依存）を足した。理由は
  [watch の依存は libc と HTTPS の crate を足す](#watch-の依存は-libc-と-https-の-crate-を足す)。文書の検索（`harness doc-search`）の
  形態素解析のために sudachi を足した。理由は
  [search.md / Sudachi は公式のリポジトリの rev を固定した git の依存にする](./search.md#sudachi-は公式のリポジトリの-rev-を固定した-git-の依存にする)。
- 足さなかった依存: 設定を書く `harness config` のために `toml_edit` を足す案は採らなかった。理由は
  [config.md / harness config は設定を対話と get / set で書き、聞くキーはコードの 1 か所に置く](./config.md#harness-config-は設定を対話と-get--set-で書き聞くキーはコードの-1-か所に置く)。

# CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）

- 症状（実測）: バイナリの名前は、骨組みの段階では package の名前と同じ agents-harness だった。ユーザが、CLI の名前を短くする
  決定をした（2026-10-01）。
- 決定: バイナリの名前を harness にする。package 名・conf.d の道具の名前（github の agents-harness）・リポジトリの名前は変えない。
  bootstrap が exec する名前・Release の資産の名前（ターゲット名つきの tar.gz）・人とセッションの呼び方・許可の規則は harness に
  する。使い方の 1 行目は「使い方: harness …」にし、version と --version に出す package の名前は agents-harness のままにする。
- 理由と却下した案: Issue に、名前を替える理由は書かれていない（ユーザの決定）。却下した案は、記録に無い。
- 出どころ: 2026-10-01。ユーザの決定。Organizer が検収した。
- 追記（2026-12-29。docs/package.md から移した理由と却下した案）:
  - 理由 — package の名前は取得元の git の URL にも出るので、リポジトリ名とそろえると 1 つの名前で引ける。
  - 却下した案 — 単数形（agent-harness）にそろえる案。リポジトリ名と package の名前がずれ、取得元の URL と
    package の名前の 2 つを覚えることになる。

# prerelease の tag のバージョンの数字は tag に揃え、rc の build は資産と導入の確認に限る

[ADR 候補]

- 症状（実測）: rc の tag（v1.0.0-rc.1 の prerelease。mise 2026.8.10 と 2026.9.17、2026-10-01）の確認で、資産の導入は通ったが、
  届いた bootstrap が入った実行ファイルを起動できなかった。mise は、v の付いた prerelease の固定を、mise install が作る置き場（v を
  外した名前）と結び付けないためだった。prerelease でない Release（v1.0.0）では、置き場が v を外した名前になり、バージョンなしの
  mise where で引け、同じ件は起きなかった。
- 決定: release-check は semver の prerelease の形（-rc.N）を受け、バージョンの数字を tag に揃え、新しさは semver の順で比べる。
  prerelease の tag（rc）は、資産と導入の確認に限り、固定には使わない（→
  [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。
- 理由と却下した案: rc の tag のバージョンの数字を tag に揃えるのは、rc の build と、のちの prerelease でない Release の build が、
  同じバージョンを名乗らないようにするため。rc の確認のあとに挙がった道は、(a) bootstrap が conf.d のバージョンを読んでバージョンつきの形で引く、
  (b) prerelease の固定を v を外して書く、(c) prerelease を固定に使わず、rc は資産の確認に限る、(d) mise の上流に報告する、の 4 つで、
  (c) を採った（Organizer の判断）。
- 出どころ: 2026-10-01。Worker の案を Organizer が承認した。

# JSON の読み書きは pyjson の 1 か所に持つ

- 症状（実測）: Python の json の形（キーの並びを保つ読み書き・Python の等号と同じ比べ・str(err) と同じ文面の読み誤り）で JSON を読み書きする
  書き手が 2 つあった（2026-10-01）。1 つは hook・doctor・checks が使う pyjson で、もう 1 つは sync が設定を混ぜるときに、ユーザの
  キーの並びを保つために持つ読み書きだった。さらに、doctor の中に、並びを保つ 3 つ目の読み手があった。
- 決定: sync の JSON の読み書きを pyjson に寄せ、専用の module を消す。pyjson に、並びを保つ読み手・Python の等号と同じ比べ・null を
  無いと読む関数・64 ビットの外の整数・Python の str(err) と同じ文面の読み誤りを足す。出力のバイト列は変えない。のちに、doctor に
  残る 3 つ目の読み手も pyjson に寄せられる、と記録した。
- 理由と却下した案: JSON の書き手を 1 か所にすると、片方だけが Python の json の形とずれることがない。確認した結果（2026-10-01）: 19 の入力
  （ユーザのキーの並び・unicode・浮動小数・大きな整数・入れ子・重なるキー・壊れた JSON・BOM・空など）で、変更の前後の出力と書いた設定が
  152 ファイルとも一致した。読み手を差し替えたので、\uXXXX の直後で閉じない文字列の誤りの文面が Python の json と同じになった（乱数の入力
  45,702 件を Python の json と比べ、食い違い（2 つの比べで 252 件と 217 件）が全部この形で、変更の後は 0 件）。却下した案は、記録に無い。
  残った差（浮動小数の最短の形が 240 万件中 786 件で違う・配列の中の NaN の等号・対の無い surrogate・4,300 桁を超える整数）は、別の候補として
  残した。
- 出どころ: 2026-10-01。Organizer の判断（JSON の書き手は pyjson の 1 か所）を Worker が実装し、Organizer が検収した。

# 文書と出力の下位コマンドの名指しは harness <下位コマンド> の形にする

- 症状（実測）: CLI の名前を harness にした（上の記録）後も、届ける文書・役割文・skill・README・出力の文面は、CLI を前の名前で
  名指していた。名指しが実際の名前とずれると、読み手は存在しない名前を打つ。
- 決定: 届ける文書・hook の README・skill の文面・役割文・README・docs の説明の、決まりを述べる行・出力の文面（doctor の直し方・init と
  template の「次にすること」・自動のバージョンアップの知らせ・guard の deny の文面・restart の使い方と案内・設定の雛形の頭のコメントなど）の、
  下位コマンドの名指しは harness <下位コマンド> の形にする。名前の名指し（package・配布名・リポジトリ名・mise の道具の名前・conf.d のファイル名・
  tmux の記録のキー・crate のパス）は残す。README の CLI の入れ方は、github の道具の名前の形にする。
- 理由と却下した案: 名指しの形を 1 つに決めておくと、文書と出力が同じ名前で揃う。役割文の書き換えは、ユーザの決定の範囲で、
  Worker の許可で停止する場合は Organizer が書くことにした。
- 出どころ: 2026-10-01。Worker が書き換えの一覧を作り、Organizer が承認した（ユーザの決定に基づく）。

# 子の標準入力にはパイプでなく一時ファイルを開いて渡す

- 症状（実測）: harness は、出力の先の head が先に終わっても黙って終わるように、SIGPIPE を既定の扱い（受けるとプロセスごと終わる）に戻している。そのため、子が
  標準入力を読まずに終わった後にパイプへ書くと、書き込みは EPIPE として返らず、親が SIGPIPE で黙って終わった。2026-10-01 の再現:
  lint の ts-syntax は、追跡した .ts が 3,000 本の clone で、読まずに 0 で終わる偽の bun を置くと、3 回とも終了コード 141 で何も
  出さずに終わった（要約を出して 0 で終わるべき）。doctor は、読まずに終わる偽の子を配線に置くと、50 回に 1 回、終了コード 141 で要約を
  出さずに終わった。判定表の側（統合テストの共通部品）でも、子が先に終わると、書き込みが Broken pipe で落ちて揺れた（12 件中 11 件が
  通り、1 件が落ちる。並列の負荷の下で 2 回続けて落ちたこともある。単独では 5 回とも通った）。さらに ts-syntax は、bun の出力を終わった後に
  まとめて読むので、パイプの容量 64KB を超えると timeout まで停止しうる（200,000 バイトを出す偽の bun で 20 秒の打ち切りまで停止した）。
- 決定: 本体で子の標準入力にパイプで書いていた 3 か所（doctor の子の起動し・文書の検査の git check-ignore --stdin・ts-syntax）は、内容を
  一時ファイルに書いて開き、すぐ unlink して標準入力にする共通の部品に寄せる（guard-cases が先に使っていた形）。判定表の側は、書き込みを
  別のスレッドで行い、子の出力を読みながら終わりを待ち、書き込みが EPIPE になったときだけ落とさない部品に 6 か所を寄せる。ts-syntax は、
  標準出力と標準エラー出力を読むスレッドを立て、読みながら待つ形にする。
- 理由と却下した案: 親が子へ書かなければ、子が読んでも読まなくても、SIGPIPE も EPIPE も起きない。却下した案は、書き込みの EPIPE を受け流す
  形（unsafe が要る）。標準入力を閉じる・引き継ぐ箇所は、親から書かないので変えない。確認した結果（2026-10-01）: 同じ仮の clone で 50 回回して、
  直す前は 1 回 141 で要約なし、直した後は 0 回。判定表の側は、パイプの容量より大きい 1 MiB を書くと、素の書き込みは毎回 Broken pipe で
  落ち、部品は子の終了コードと出力を返す。
- 出どころ: 2026-10-01。判定表の側は観察を受けて Worker が直し、doctor の本体は Worker の再現と案を Organizer が承認した。

# 届けるデータの置き場は移さず、定数を 1 か所にする

- 症状（実測）: 届けるデータの置き場 src/agents_harness/ の名前は Python の package の形の名残で、crate は crates/agents-harness/ に
  ある。設計案（2026-10-04）の実測は次のとおり。名指しが 145 ファイル・1,080 箇所に及ぶ。2026-09-26 以降の main の 274 commit のうち
  188 が src/agents_harness/ に触れていて、開いている branch が多い。移す時点の危険は 3 つある。(1) bootstrap の root の求め方が置き場の
  深さに依存する（このリポジトリの置き場も、派生リポジトリの置き場も 3 階層で、同じファイルで両方に着く）。(2) PATH から起動する release 版
  （global の 1.1.0）が旧パスを固定で持ち、移した clone で役割文と登録簿を見つけられない。(3) 動いているセッションの hook の command と、
  各 clone の core.hooksPath が旧パスを指す。置き場を持つ定数は 11 か所に分かれていた（doctor・checks・i18n・githooks・rewrite など）。
- 決定: 今は移さない（保留）。再開の条件は、開いている branch が少なく、続けて release を打てるとき。移す先は crates/agents-harness/data/
  を推す。1 本の Issue で、git mv から、旧パスの転送の sh・githooks の旧パスの一覧への追加まで同時に入れ、直後に release して global を
  バージョンアップする。置き場を持つ定数と直書きは、crate の中の 1 module（data）の定数と、パスを組む macro の 1 か所にまとめる。まとめなかったもの
  （理由つき）: 過去に書いたパスの記録（githooks の過去の入口の目印。置き場を移しても変わらない値）・書き換えの例外の表の文書の欄
  （文書の文面そのものの記録で、ずれると単体テストが落ちる）・書き換えの論理名（派生リポジトリの文面を変えないため）・build.rs と
  bootstrap（crate の module を読めないので、同じ値を自分で持つ）・文書への参照と msg! や --help の文面と単体テストの期待値。
  ADR は書かない（決定 1 を改めないため）。
- 理由と却下した案: 得られるものは名前の整合にほぼ限られる。移す先の候補を比べた結果は、A: crates/agents-harness/data/（推す。crate の
  中に閉じ、data.rs や同梱の名前と揃う。代償は bootstrap が 4 階層の深さになること）、B: crates/ の下に crate でないディレクトリ
  （3 階層を保つが、crate に閉じず、crates/ に crate でないものが並ぶ）、C: ルート直下（bootstrap の変更が要り、crate にも閉じないので推さない）、
  D: 移さない（採用）。移す場合に要る手当ては、バージョンの対策（移した直後に release して global をバージョンアップするか、1 バージョンだけ新旧両方のパスを
  試す fallback）、ディレクトリ単位の履歴（git mv だけの commit と書き換えを分けると中間が検査を通らない）、外へ出る相対リンクの 1 階層の
  増加。移す場合は ADR が要る（決定 1 とパッケージのデータの置き場を改めるため）。移さない場合も、同じ提案が再び出たときに読み返せるよう、
  却下の理由と再開の条件を記録に残す。確認した結果（2026-10-04）: 読むだけの 26 コマンドの出力が、変更の前後で byte 一致した。
- 出どころ: 2026-10-04。Worker の設計案と Organizer の判断（今は移さない）。Organizer が検収して閉じた。
- 追記（2026-12-29。docs/package.md から移した理由と再開の条件）:
    - 移して得られるもの — 名前がそろい、Rust のコードを持たないルートの src/ が無くなる。crate の中に置けば build.rs が crate の外を
      読まなくなるが、crate は publish = false で配布は GitHub の Release なので、crate の中に閉じることの実利は小さい。
    - 移さない理由 — 移す時点に次の 3 つの危険があり、どれにも専用の手当てが要る。加えて、名指しが多く（2026-10-04 の main 8fcd664
      で、`git grep -l src/agents_harness` が 145 ファイル、`git grep -o src/agents_harness` が 1,080 箇所）、開いている branch の
      全部で rebase の衝突を起動する。
      1. bootstrap はルートを自分の位置から 3 階層上として求める。このリポジトリの src/agents_harness/bin/ と派生リポジトリの
         .agents/harness/bin/ がどちらも 3 階層なので、同じファイルで両方に着く。届けたファイルは同梱と一致するかを doctor の T10 が
         見るので、2 つの変種は持てない。crates/agents-harness/data/ では 4 階層になり、ルートの求め方を変える必要がある。
      2. このリポジトリで PATH から起動する harness はユーザの mise の global のバージョンで、役割文・機能の登録簿・台帳・git の hook の
         置き場のパスをそのバージョンのコードに持つ。移した後のバージョンを release して global をバージョンアップするまで、そのバージョンの restart と start が役割文を
         見つけられず、doctor が登録簿を読めない。
      3. 動いているセッションの hook の配線（.claude/settings.json と .agents/hooks.json の command）と、clone ごとの
         core.hooksPath が今の置き場を指す。pull した後、セッションが配線を読み直すまで hook を起動できず、guard が止めずに通る
         おそれがある（セッションが配線を読み直す時機と、無い置き場を指す core.hooksPath での git のふるまいは測っていない）。
    - 再開の条件 — 開いている branch が少なく、続けて release を打てるとき。移す先は crates/agents-harness/data/ にする（data.rs と
      OUT_DIR/data に名前がそろい、名指しの頭が crate のソースの名指し crates/agents-harness/src/… と重ならない）。1 本の Issue で、
      git mv・名指しの置換・build.rs・bootstrap のルートの求め方・symlink・配線・githooks.rs の `PREVIOUS_HOOKS_DIRS` への今の
      置き場の追加・今の bootstrap のパスに 1 バージョンだけ残す転送の sh（bootstrap の名前を替えたときの前例。[docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)）を同時に入れ、直後に release して global をバージョンアップする。
      届けない同梱物を届けた文書の中で名指す頭（delivery/rewrite/references.rs の `PACKAGE_NAME`）は論理名として残し、派生リポジトリの文面を変えない。

# 子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本

- 症状（実測）: 構造の調査（基点は 2026-10-06 の直前の main）で、pin の module が冒頭に書く「バージョンの固定と置き場」と別に、汎用の
  子プロセスの runner（実行結果の型・実行・環境つきの実行・グループの実行・強制終了・最後の行の取り出し）を持っていて、それを読む
  ファイルが 27 あった。mise と無関係な git の起動も pin を通っていた。一時ディレクトリの作り方が 5 つあり、1 つが agents の template の
  下にあるため、devtools と data のテストが agents の内部に依存していた。git を起動する包みが 13 か所、ls-files の呼び出しが 12 か所に散り、
  timeout が呼び先ごとに違った（5 秒・15 秒・120 秒）。
- 決定: 子プロセスの runner 一式を crate 直下の process に移し、pin は conf.d・mise・置き場だけにする。一時ディレクトリは crate 直下の
  tempdir の TempDir 1 つにする（置き場の探索は別の関数なので残す）。TempDir に、置き場を正規の形に直す関数と、drop で消さずに path を
  返す関数（--keep 用）を足す。git を起動する包みは process の git（cwd 指定）と git_in（-C）、ls-files は ls_files の 1 本にし、timeout は
  呼び先ごとの値を引数で渡す。ふるまいの差を、意図したものとして受け入れた: ls_files は quotePath を無効にして呼ぶ。追跡ファイル一覧の
  読みを -z に替えたので、ASCII でない名前は引用符付きの形でなくそのままの形になる。TempDir は mode 0700 で作る。作れなければ
  panic する（TMPDIR が書けないときだけ）。
- 理由と却下した案: 読み手の意味空間で置き場を決める設計（→
  [docs/architecture.md / crate の module の配置](../architecture.md#crate-の-module-の配置)）に、runner を合わせた。却下した案（Organizer の判断で、この決定に含めなかったもの）は、
  次のとおり。doctor 独自の runner（timeout が無く、T14 が stderr を evidence に使う）が呼ぶ ls-files の 3 か所は、ふるまいが変わるので
  寄せない（T06 は後で寄せた。下の追記）。バイト列を返す template の git の runner は、process の結果の型が stdout を String で持つので、寄せるにはバイト列バージョンが要り、
  優先度の低い候補として残す。stdio の扱いが違う直接の Command の起動は替えない。統合テストの別 crate の部品は対象外。
- 追記（2026-11-03。doctor の T06 を寄せた）: 残した 3 か所のうち T06 は、寄せないことが成り立たなくなったので寄せた。残るのは T14 と
  `crates/agents-harness/src/agents/doctor/common/spawn.rs` の追跡ファイルの一覧で、ここでは変えない。見直した理由は 3 つ。(1) 「timeout が無い」は今は成り立たない。
  doctor の runner は時間切れを持ち、T06 は `timed_out` を読む行を持っていた。(2) T06 は記法の検査の対象を、検査の側（`doc` の
  `tracked_markdown` と除外の照合）とは別に、`git ls-files` を自分で打って選び直していた。この 2 つの選び方は、`core.quotePath` の有無で
  ASCII でない名前の形が違う（git での実測、2026-11-03: 打った一覧では、ASCII でない名前が引用符と 8 進数のエスケープの形で届き、`core.quotePath=false` を付けるとそのままの形で届く）。
  除外の表に ASCII でない名前を書くと検査の側では外れるが、T06 の一覧は引用符つきの形なので一致せず、evidence の対象の数が検査の見る件数と食い違った。(3) 呼び先ごとに秒数が違うことは、このエントリが解く問題そのものだった。T06 が 60 秒で取れた一覧を検査の側が 15 秒で
  取れずに空にする食い違いもあり得た。決定: 対象を選ぶ関数を検査の側（記法の検査）に 1 つ出し、検査と T06 の両方がそれを読む。T06 は
  自分で選び直さない。一覧の上限は共有の 15 秒になる（T06 の一覧の時間切れは 60 秒から 15 秒に変わる。検査の側が同じ一覧を同じ秒数で
  取るので、T06 と検査が同じ秒数で同じ対象を見る）。時間切れを確認しない欄にして、「対象が無い」とは読まない規則（→
  [docs/doctor.md / T06 文書の記法](../doctor.md#t06-文書の記法)）は守る。共有の一覧は時間切れと
  git の失敗をどちらも空にするので、時間切れを区別する版を 3 層（子プロセスの git の包み・追跡ファイルの分け・文書の道具の一覧）に足した。
  既存の呼び手の経路は変えない。却下した案: 時間切れも git の失敗と同じく skipped にする案。時間切れを「.md が無い」と読まない規則を
  変えることになるため採らなかった。
- 出どころ: 2026-10-06。構造調査の報告を元にした Issue を Worker が実装し、Organizer が検収した。T06 の見直しは 2026-11-03 にユーザが決め、
  Worker が実装した。

# Python の標準 library のふるまいをまねる再現は 1 か所ずつにする

- 症状（実測）: Python の repr の再現が 3 つあり、答えが違った。doctor の再現は、制御文字（0x20 未満と 0x7f）だけをエスケープし、Python は C1 制御
  文字と U+200B もエスケープする（repr('\x85') は '\x85'。python3 で確認した）。posixpath の dirname・normpath・join が 2 組あり、先頭が // の
  パスで答えが違った（Python は dirname("//a") が //、一方の組は空文字）。shell_quote は pyshlex::quote と同一だった。skill の
  frontmatter が doctor の内部の関数を読み、doctor が skill を読むので循環していた。
- 決定: Python の標準 library のふるまいをまねる文字列化（repr・OS エラーの文面・str）は crate 直下の pytext の 1 か所に置き、元は Python に合う側の pyjson の
  repr にする。posixpath の 3 関数は crate 直下の pypath に 1 本で置き、元は Python に合う側にする。shell_quote は消して pyshlex::quote を
  呼ぶ。Python の標準 library のふるまいをまねる再現は、JSON の読み書きは pyjson、str・repr・OS エラーの文面は pytext、シェルの引用は pyshlex、
  dirname・normpath・join は pypath の 1 か所ずつにし、同じ再現を別の場所に写さない。答えが変わる箇所（前 → 後）は、doctor の repr で
  C1 制御文字と U+200B が生の文字から Python と同じエスケープになる、delivery の dirname で // a が空文字から // になる（届ける .md が
  先頭 // のパスを持つことは実際には無く、出力は変わらない）。
- 理由と却下した案: 仕様をまねる再現が複数あると、片方だけが仕様（Python の標準 library の答え）とずれる。判定表は、python3 の答えを期待値にした対（C1・U+200B・0x7f・U+00A0・
  U+2028・絵文字、先頭 //・///・空）で一致を見る。却下した案は、統合しなかったものとして残した: 設定値の repr と doctor の repr は、Python の
  型の見立て（list と tuple・frozenset）が別なので統合しない。pyjson の printable（isprintable の近似）は、Unicode の表を持たないため範囲外。
- 出どころ: 2026-10-06。Worker が実装し、Organizer が検収した（期待値を Organizer の python3 の答えと照合）。

# module の循環は共有部品を葉の置き場へ出して解く

- 症状（実測）: 構造の調査（2026-10-06）で、module の循環が 4 組あった。delivery と agents の template（台帳の blob の読みが agents の
  template を読み、template が delivery の台帳を読む）、i18n と hook の字句解析（字句解析 5 関数は hook に固有ではない）、見出しの slug の
  規則が 1 つの検査器の内部に在り、i18n・devtools が読んでいたこと、既定の言語の切り替え（i18n の下の判定）が pin を読み、pin が
  i18n を読む循環。
- 決定: blob は crate 直下に出す。字句解析の 6 関数と単体テストは i18n の下に移す（読み手は i18n の scan と hook の表だけで、hook は元から
  i18n を読むため）。見出しの slug の規則（6 関数）は doc の slug に移す（doc の common は冒頭で判定を置かないと書いているため）。
  言語の切り替えは agents の sync の下に移し（読み手が全部 agents のため）、pin の実行ファイル名の定数は、葉の module の data に移して、
  pin と i18n の両方がそこを読む形にする（process は子を起動する意味で、名前の定数の置き場にならないため）。msg! の描画を通る delivery と
  i18n、config と i18n の循環は、1 方向の意味（文面の描画が台帳を読み、台帳と書き換えが訳の置き場の規則を読む）なので、解かずに残す
  （残る辺と解くのに要る形は、この下の追記にある）。
- 理由と却下した案: 共有部品を葉の置き場に出すと、辺の向きが 1 方向になる。確認した結果（2026-10-06）: crates の全 .rs から use の辺（単体
  テストの中を除く）を集め、4 組のうち 3 組は消えたことを辺の集計で示した。残る組は delivery と i18n・config と i18n・agents と cli・
  agents と hooks。却下した案は、delivery と i18n を完全に解くために、i18n が delivery を読まない形（描画側へ台帳の引き方を渡す、
  seed かどうかの判定を delivery 側へ寄せる）にする案で、msg! の描画の経路を変える設計変更になるため採らなかった。
- 追記（2026-10-16。restart と watch/io）: 共有部品を葉へ出す形のほかに、読み手を上の層へ移す形でも解ける。restart と watch/io の循環は、
  restart を読む唯一の読み手だった session_actions を watch/io から watch/cli（組み立ての層）へ移して、restart → watch/io の 1 方向にした。
  葉へ出す形を採らなかったのは、session_actions が使うフラグの組み立て（flags_for など）が設定と起動係を読み、葉に出す部品が増えすぎるため。
  読み手が 1 つだけで、その読み手が組み立ての層に置けるときは、移すほうが小さい。
- 出どころ: 2026-10-06。Worker が実装し、Organizer が検収した（残る循環を未決に記録する判断を含む）。
- 追記（2026-12-29。docs/package.md から移した残る循環の辺）:
  - `delivery` と `i18n` の循環の i18n 側の辺は crates/agents-harness/src/i18n/refs.rs の
    `crate::delivery::list::ledger()`・`crate::delivery::rewrite::references::moved` と、crates/agents-harness/src/i18n/sections.rs の
    `crate::delivery::template_ledger::derived_path`、delivery 側の辺は crates/agents-harness/src/delivery/ の list.rs・rewrite/references.rs・
    rewrite/keeps.rs・template_ledger.rs の `use crate::i18n::{Lang, sections}`（その下の ledger.rs・problems.rs・record.rs も `Lang` を読む）。どちらも意味は 1 方向で、
    文面の描画（`msg!`）が文書の参照 `{ref:…}` を届け先のパスに写すために台帳を読み、台帳と書き換えは訳の置き場の規則を読む。
    完全に解くには i18n が delivery を読まない形（描画側へ台帳の引き方を渡す、seed かどうかの判定を delivery 側へ寄せる、
    など）が要り、`msg!` の描画の経路を変える設計変更になる。必要になったときに Issue を切る。

# module の間の依存は、数え方を決めて測り直し、後続の候補に分ける

- 症状（実測）: 2026-10-06 の調査（上の決定）の後に `message`・`tasks`・`workers`・`schedule`・`phases` などが増えた。測り直す手順が残っておらず、辺の集計の script も持っていなかった。向きを機械で見る検査は `crates/agents-harness/src/watch/mod.rs` の単体テストだけで、`watch` の下のファイルしか見ない。
- 数え方（2026-11-27、main の 9a20781f）: script はリポジトリに置かない（追跡する Python のファイルを持たない）。測ったときの script は、この調査の Issue のコメントに全文を残した。手順は次のとおりで、これだけで再現できる。対象は `crates/agents-harness/src/` の `.rs` で、module はトップレベルの名前（ディレクトリか `.rs` 1 本。バイナリの入口の `main` は除く）。`crate::` の後ろの名前が module でないもの（crate の直下で定義するマクロ `msg`・`msg_in`、文字列の中の語 `here`・`a`）は辺に入れず、数だけ別に出す。マクロの辺を、置き場の module `i18n` への依存として足した数（`--macros`）も出す。辺は「module A の下のファイルが `crate::X` を読む（X は A と別）」。各ファイルは、最初の `#[cfg(test)]` の行から後ろ・名前が `tests`・`test_`・`testing`・`fixtures` で始まるファイル・コメント行を数えない。2 つの方式で数える: `use` だけ（`use crate::X` と `use crate::{X.., Y..}` の最初の段の名前。`pub use` も含む）と、それに途中の `crate::X::` の書き方（`use` でない行）も足した方式（`--paths`。`use` だけの辺を含む）。互いに向きの違う辺を持つ A と B の対（A から B への辺も B から A への辺も在る）を循環の組、有向グラフの強連結成分（Tarjan）のうち 2 module 以上のものを循環の塊とする。2026-10-06 の調査の script は残っていない。この数え方は、決定の記録の文面（`use` の辺・単体テストの中を除く・module の組）と、そのとき残った組 delivery と i18n が途中の書き方（`crate::delivery::list::ledger()` など）でしか読み合っていないことから、`--paths` が近いと読んだ。`use` だけの数と `--paths` の数の両方を残す。
- 結果: `use` だけで 50 module・283 組（1175 か所）・循環の組 14・強連結成分は 30 module の 1 つ。`--paths` で 52 module・363 組（1703 か所）・循環の組 24・強連結成分は 36 module の 1 つ。マクロを `i18n` への依存として足すと、`use` だけで 51 module・308 組・循環の組 16・成分 35、`--paths` で 52 module・385 組・循環の組 27・成分 40 になる（`i18n` を読む module が `msg!` で `i18n` に依存するため。`msg!` 由来の循環は、上の決定が扱う）。2026-10-06 に残っていた組のうち、delivery と i18n・config と i18n・agents と hooks・cli と i18n は残る（`--paths`）。agents と cli は、`use` だけでは無く、`--paths` では在る。新しい組は、セッションの運用の module（message・tasks・restart・workers・start・recall・phases）と `watch` との間に集まる: message と tasks（3 本と 39 本）・message と watch（9 と 21）・restart と watch（17 と 6）・tasks と watch（4 と 17）・restart と workers（5 と 14）・start と workers（11 と 2）・message と recall（1 と 15）・schedule と watch・events と watch・phases と tasks ほか。
- 数え方の確認（2026-11-27）: 最初の `#[cfg(test)]` で切ると、その後ろの本体のコードを落とす。test の module だけを飛ばす数え方と比べると、`use` だけでは 1175 から 1180 か所（3 ファイル）に増えるだけで、組も循環の組も変わらない。`--paths` では 1703 から 1735 か所（4 ファイル）に増え、組が 363 から 366（agents と sha256・agents と stdin_file・i18n と node_checks が増える）、循環の組が 24 から 25（i18n と node_checks）になる。2026-10-06 と並べるための既定は、切る数え方のままにし、差はここに残す。
- `watch` の層ごとの向き（2026-11-27。途中の `crate::watch::<層>` の書き方だけで数えた）: restart と watch の循環は、2026-10-16 の追記のとおり、層を分けると 1 方向に近い。events・message・restart・schedule・tasks が読むのは `watch` の `core`（events 2・message 8・restart 6・schedule 4・tasks 4）と `io`（message 1・restart 11・schedule 1）で、`watch` が上の 5 module を読むのは大半が `cli`（events 7・message 20・restart 5・schedule 4・tasks 14）。1 方向でない辺は、`watch/core` から events（2）・message（1）・restart（1）・tasks（3）を読むものと、events から `watch/cli` を読む 1 本（`crates/agents-harness/src/events/core/timeline.rs` 21 行）。後者は下の「層に合わない 2 本」。前者は、`core` が別の module を読む辺で、今の向きの検査は見ない。
- 分け方: 組と共有部品を、何の知識が境界を越えるか・どこまで越えるか・その部分が今後も変わる見込みか、の 3 つで読んだ。変わりやすさは、ユーザが 2026-11-27 に確認した見立て（高い: セッションの運用と役割文・Claude Code と Codex の非公開の面、中: watch と配布、低: 検査の道具・設定の読み・訳の仕組み・tmux / gh / mise の包み）を使った。
  - 既存の決まり（共有部品は crate の直下・読み手を上の層へ）で直す（後続の候補にする）:
    - `watch` の下の時刻の換算 `watch::core::iso` を、agents・events・message・recall・schedule・stats・tasks の 7 module（32 ファイル）が読む。越える知識は暦と時刻の換算で、別の module へ越え、変わる見込みは低い。`terminal::utc_offset_minutes`（checks・recall・schedule・stats）・`core::text_width`（checks・stats）・`io::processes`（restart・skill・stop・workers の 10 ファイル）・`io::file_window`（hostforms・workers）も同じ形で、dashboard に固有でない。（`watch::core::iso` と時差の読みは、2026-12-06 に crate 直下へ出した。→ [時刻と暦の部品は crate 直下に置く](#時刻と暦の部品は-crate-直下に置く)。`core::text_width`・`io::processes`・`io::file_window` は、この整理に入れていない）
    - 層に合わない 2 本: `crates/agents-harness/src/schedule/core/zone.rs` 26 行が `watch::io::terminal` を呼び、`crates/agents-harness/src/events/core/timeline.rs` 21 行が `watch::cli::event_recorder::ALIVE_EVERY_MS` を読む。越える知識は時差の読みと書き手の生存の間隔で、前者は上の決まりの共有部品に、後者は events の側の定数に置ける。（2026-11-27 直した。下の「module の層の向きは全 module の単体テストが見る」。3 本目の `crates/agents-harness/src/message/io/relay.rs` の、io の層から cli の層への辺も同じ決定で直した）
    - 状態の置き場 `dirs.store.with_file_name("<名前>")`: events・phases・recall・schedule・tasks（`crates/agents-harness/src/events/io/store.rs` 26 行・`crates/agents-harness/src/phases/io/log.rs` 29 行・`crates/agents-harness/src/recall/io/place.rs` 17 行・`crates/agents-harness/src/schedule/io/store.rs` 26 行・`crates/agents-harness/src/tasks/io/store.rs` 28 行）が、状態のディレクトリの兄弟であることを各自で知る。越える知識は状態のディレクトリの配置の規則で、別の module へ越え、module が増えるたびに写される。（後続で、この規則は `crates/agents-harness/src/message/io/dirs.rs` の `Dirs::beside` の 1 か所にした。tasks と schedule の記録の読み書きは `crates/agents-harness/src/repo_log.rs` の 1 つの型にし、1 行 1 件の JSON を読む形は `crates/agents-harness/src/jsonl.rs` にまとめた）
  - 決まりが無く判断が要る（後続の候補にする）:
    - セッションの状態の語彙 `"idle"`: `crates/agents-harness/src/message/core/notify.rs` 63 行・`crates/agents-harness/src/message/io/type_in.rs` 56 行・`crates/agents-harness/src/phases/core/guard.rs` 119 行・`crates/agents-harness/src/tasks/cli/list.rs` 36 行・`crates/agents-harness/src/tasks/core/alert.rs` 91 行・`crates/agents-harness/src/watch/core/sessions/auto_restart/mod.rs` 67 行が文字列で比べる。越える知識は Claude Code と Codex の非公開の面の状態名で、別の module へ越え、変わりやすい側に当たる。後続で型にした（→ [セッションの状態は型で持ち、Organizer のセッションを選ぶ規則は 1 つにする](#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする)）。
    - 生きているセッションの読み `watch::io::sessions`（message・phases・restart・skill・stop・tmp_clean・workers の 7 module・10 ファイル）。同じく非公開の面（セッションのファイルの形）を、dashboard の module が持ち、別の module が読む。
    - 役割の決め方 3 通り: `AGENT_ROLE` のリテラルが `crates/agents-harness/src/config/defaults.rs`・`crates/agents-harness/src/recall/io/hook.rs`・`crates/agents-harness/src/restart/other/target.rs`・`crates/agents-harness/src/restart/own.rs`・`crates/agents-harness/src/restart/route.rs`・`restart::server`（今は `crates/agents-harness/src/tmux_server.rs`）・`restart::tmux`（今は `crates/agents-harness/src/tmux_server.rs` と `crates/agents-harness/src/process/tmux.rs`）・`crates/agents-harness/src/stop.rs`・`crates/agents-harness/src/watch/io/processes.rs`・`crates/agents-harness/src/workers/mod.rs` の 10 ファイル、設定 `[session] role_env` を読むのは `crates/agents-harness/src/hooks/flow_note.rs`・`crates/agents-harness/src/hooks/message_note.rs`・`crates/agents-harness/src/hooks/session_role.rs`（と `crates/agents-harness/src/hooks/session_title.rs`）、clone の並びは `crates/agents-harness/src/worker_clone.rs`。（その後、環境変数の名前は 1 つの定数 `role::ENV` にし、設定 `[session] role_env` は除いた。→ [役割を読む環境変数の名前は 1 つの定数にし、設定 `[session] role_env` は除く](./config.md#役割を読む環境変数の名前は-1-つの定数にし設定-session-role_env-は除く)）
    - （後続で 1 つにした。→ [セッションの状態は型で持ち、Organizer のセッションを選ぶ規則は 1 つにする](#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする)）Organizer の選び方 2 通り。1 つ目は clone で選ぶ規則（`crates/agents-harness/src/tasks/core/organizer.rs` の candidates（測った時点の名前。今の置き場は後続の記録）: 渡した clone の中で役割 organizer のもの、無ければその clone のルートで動くもの）で、choose（27・41 行。曖昧なら理由つきで止まる）を `crates/agents-harness/src/message/io/deliver.rs` 30 行と `crates/agents-harness/src/tasks/cli/report.rs` 18 行が使い、candidates の先頭を `crates/agents-harness/src/watch/cli/disk_alert.rs` 150 行・`crates/agents-harness/src/watch/cli/schedule_delivery.rs` 196 行・`crates/agents-harness/src/watch/cli/task_alerts.rs` 207 行が使う（曖昧でも止まらない）。2 つ目は tmux のセッションで選ぶ規則（`crates/agents-harness/src/message/core/target.rs` 126 行の `candidates` の `Query::Organizer`: 役割 organizer で、送り手と同じ tmux セッション）で、`--to organizer` が使う。clone で選ぶ規則と tmux のセッションで選ぶ規則は、答えが食い違い得る。名前の読み 2 通り: `crates/agents-harness/src/launch_flags.rs` 80 行 `organizer_root` と `crates/agents-harness/src/message/io/peers.rs` 87 行 `worker_clone_in`。
    - 「claude と codex」の並び: `crates/agents-harness/src/restart/record.rs` 57 行・`crates/agents-harness/src/restart/start_command.rs` 24 行・`crates/agents-harness/src/workers/add.rs` 36 行・`crates/agents-harness/src/recall/cli/args.rs` 129・208 行（調査の対象に足す）。
    - `crates/agents-harness/src/tasks/io/outbox.rs` が `<id>.task.json` を `message` の送り箱に書き、message 側が読み飛ばすことに頼る（上の組 message と tasks の越える知識）。
  - 理由が在ってそのままにする: `config` と `i18n`・`delivery` と `i18n`（上の決定のとおり、意味が 1 方向で、直すには `msg!` の描画の経路を変える）。doctor（`agents/doctor/`）が読み手の側に回って多くの module を読む形（`docs/architecture.md` の「module の依存の向き」の例外）。
- 向きの検査: 今の単体テスト（`crates/agents-harness/src/watch/mod.rs`）を、すべての module の `core` が `crate::*::io`・`crate::*::cli` を読まないかを見る形にひろげる案。今の違反は上の 2 本だけなので、2 本を直した後に足せば、緑のまま足せる。循環の組の数を検査にする案は採らない（強連結成分が 30 module あり、今足すと落ちる。数は、script で測り直す記録に留める）。（2026-11-27 足した。下の「module の層の向きは全 module の単体テストが見る」）
- 理由と却下した案: この Issue では、コードを動かさず、候補を一覧にした。後続の Issue の優先度は、変わりやすい側（セッションの状態の語彙・役割の決め方・生きているセッションの読み）を先に置くのがよい。却下した案は、組の数をそのまま検査に入れる案（今の数が 30 module の塊で、数の増減が設計の良し悪しを表さない）。
- 出どころ: 2026-11-27。Worker が測り、Organizer のレビュー（コード・注釈・文書を読んだ結果）で足した候補のうち、Worker が自分で確かめたものだけを書いた。確かめていないもの（次の 3 つ）は書いていない: ペインへ打つ操作の module の数、生きているセッションの照合の 6 か所、「配線が読める」の規則の `crates/agents-harness/src/checks/wiring.rs` と `crates/agents-harness/src/agents/sync/merge.rs` の側。
- 追記（2026-12-29。docs/package.md から移した理由と却下した案）:
  - 点検は、ほかの意味空間の既定値や判定を読んで確認するのが仕事なので、読まれる側を共有部品に動かさず、点検の側の例外として扱う。
    共有部品の基準（2 つ以上の意味空間から読まれるもの）に点検の参照を数えると、hook の本体まで共有部品に入る。
    例外の範囲は guard・hookutil に限らない。
  - hookutil は hook と点検だけが読むので、この例外により hooks に置く。

# module の層の向きは全 module の単体テストが見る

- 症状（実測）: 2026-11-27（main の 174c347e）。`core` のディレクトリを持つ module は 10 個で、層の向き（`core` は `io` と `cli` を呼ばず、`io` は `cli` を呼ばない）を見る単体テストは `watch` の下のファイルだけを読んでいた。`watch` の外に違反が 3 本あった: `crates/agents-harness/src/schedule/core/zone.rs` が `watch::io::terminal` を呼び、`crates/agents-harness/src/events/core/timeline.rs` が `watch::cli::event_recorder::ALIVE_EVERY_MS` を読み、`crates/agents-harness/src/message/io/relay.rs` が `message::cli::settings` を読んでいた。
- 決定: 層の向きの試験を `crates/agents-harness/src/layering.rs` に移し、`src/` の直下で `core` か `io` のディレクトリを持つ全ディレクトリを読む。module の名前の一覧は持たないので、後から足した module も検査される。`core` は、自分の module のも別の module のも `io`・`cli` を読まず、プロセスの外に触れる語（一覧は `crates/agents-harness/src/layering.rs` の `CORE_FORBIDDEN`）も持たない。`io` は `cli` を読まない。`io` が別の module の `io` を読むのは許す。読む印は `crate::<module>::<層>` の path の 2 つ目の segment と `super::super::<層>`（`use crate::{message::io::dirs}` の波括弧の組も読む）で、名前は segment 全体で照合する（`client` や `cli_args` は `cli` ではない）。文字列とコメントは `crate::rustlex` で飛ばし、最初の `#[cfg(test)]` の後ろは読まない（2026-12-06 に、本体が同じファイルにある最初のテストの module の後ろは読まない、に変えた。下の「検査の道具と開発用の道具の写しは、読む所を 1 つにして残りはそこを読む」）。
- 3 本の直し方（2026-11-27）: 書き手の生存の間隔 `ALIVE_EVERY_MS` は、書き手の lifetime を知っている events の `core::timeline` に移し、書き手の `watch::cli::event_recorder` が読む（向きが `watch` の `cli` から events の `core` への 1 方向になる）。時差の読み `utc_offset_minutes` は `watch::io::terminal` に残したまま、それを呼ぶ `Machine`（`Zone` の本物）を `schedule` の `core` から `schedule::io::zone` へ移した（越える知識を共有部品として葉へ出すのでなく、読み手を上の層へ移す形で、上の「module の循環は共有部品を葉の置き場へ出して解く」の 2026-10-16 の追記と同じ）。`message::cli::settings`（設定の保持の数を読む）は `message::io::settings` に移した（設定のファイルを読むので `io`）。
- 理由と却下した案: `io` が別の module の `io` を読むのは、module が、別の module がマシンに対してすること（置き場・lock・セッションの読み）の上に積む形で、層の向きとは別の話（module の間の依存は上の決定で測る）。この検査は層の向きだけを見る。却下した案は、循環の組・強連結成分の数を検査にする案で、強連結成分が 30 module あり今足すと落ちる。数は、script で測り直す記録に留める（上の決定のとおり）。`utc_offset_minutes` を crate 直下へ出す案は、この決定では採らない: 読み手が `schedule` の外にも在り（checks・recall・stats・watch）、`watch` の一般的な部品を出す整理として別に扱う（上の候補）。
- 確認（2026-11-27）: 3 本を元に戻すと、`core` の 2 本は `every_core_reads_neither_io_nor_cli_and_nothing_outside_the_process` が、`io` の 1 本は `every_io_does_not_read_cli` が落ちることを、1 本ずつ戻して確かめた。判定表は `crates/agents-harness/src/layering.rs` の単体テストで、`core` が別の module の `io`・`cli` を読む・波括弧の組・`super::super` を落とし、`core` が `core` を読む・層の名前で始まるだけの名前・文字列とコメントと doc コメントの中の名前・`#[cfg(test)]` の後ろを落とさない対と、`io` が `cli` を読むのを落とし、`io` が別の module の `io` を読むのを落とさない対を持つ。
- 出どころ: 2026-11-27。module の間の依存の測り直しの後続の候補（向きの検査・層に合わない行）を、ユーザの決定で進めた。

# 固定のパスのリテラルは定数 1 か所にし、ハーネス自身の定数は判定が参照してよい

- 症状（実測）: 構造の調査（2026-10-06）で、固定のパスのリテラルが複数あった。設定ファイルのパスが 6 か所、固有の判定表のファイルのパスが
  重複、conf.d の固定ファイルのパスが pin と guard の mise_pin の正規表現の中に 2 か所。届けた・退役した置き場の判定の 7 関数が、判定を
  置かないと冒頭に書く doc の common にあった。agents の template の出力が、1 行の包みの時刻の関数を restart から読んでいた。止めない側の
  hook の util が、止める側の内部の汎用関数 items を読んでいた。crate 直下の 3 つの module は、読み手が cli だけだった。
- 決定: 各リテラルは、設定ファイルは config の定数、固有の判定表は guard_cases の定数、conf.d は pin の定数の 1 か所ずつにし、
  mise_pin の正規表現は pin の定数から組む（regex の escape を通して、区切りは変えない）。届けた・退役した置き場の判定の 7 関数は delivery の
  tree へ移す。template の出力は clock の関数を直接呼ぶ。items は Value の method にし、止めない側が止める側の内部を読まない形にする。
  tmp_owners は、tmp-workspace の skill が名指す道具なので skill の下に移す。dev は共有部品の判定表が読み、node_checks は package 側の
  TypeScript の検査器を起動するので、ディレクトリを足すのは構造の決定になるため、crate 直下に残し、理由をこの記録の追記に書く。hooks.md に、ハーネス自身が決める定数は判定が参照してよい旨の 1 項（と訳）を足す。DB の持ち主の判定を dev_server へ寄せる件は、
  判定から I/O を外す別の決定（guard の記録に在る）で済んだので、この記録では扱わない。
- 理由と却下した案: guard の判定は固有の値を持たず、そのまま持っていける（→
  [src/agents_harness/docs/hooks.md / guard の固有の値は設定に書く](../../src/agents_harness/docs/hooks.md#guard-の固有の値は設定に書く)）
  が、固定のパスは、リポジトリ固有の値（スクリプト名など）ではなくハーネス自身が決める値で、guard も pin と同じ crate にある。
  却下した案は、リテラルを残し、正規表現が conf.d の固定のパスに一致することを単体テストで見る形（重複が残る）。確認した結果
  （2026-10-06）: conf.d への書き込みを deny する行と別のパスを通す行の対が guard の判定表に既にあり、同じ正規表現で回る。残るリテラルは
  単体テストの中とユーザに見える文面だけ。
- 出どころ: 2026-10-06。Worker が実装し、正規表現を定数から組む案は Organizer が決めた。Organizer が検収した。
- 追記（2026-12-29。docs/package.md から移した理由）:
  - `tmp_owners` は、skill に同梱していた道具の移し先なので、読み手の意味空間は skill。
  - `dev` は config・pin・delivery・githooks・languages の答えを出す隠しの下位コマンドで、読み手は 1 つの意味空間ではなく
    全部の共有部品の判定表（`tests/lib_*.rs`）。`node_checks` は package 側の TypeScript の検査器（`code`・`deps`）を bun で起動する
    crate 側の起動係で、移す先の `code/` は crate に無い（検査器は package 側に残る）。1 本のために意味空間の
    ディレクトリを足すのは構造の決定なので、小さい整理の範囲では採らなかった。

# dashboard は harness の実行ファイルの中で動かし、セッションの読み手は 1 つにする

- 症状（実測）: `harness watch` の dashboard は、1 つの画面でそのマシンのエージェントのセッション（Claude・Codex）・quota のウィンドウ・CLI のバージョン・status
  ページ・ssh-agent・dev サーバを見て、再起動する端末の画面である。ハーネスの restart は
  同じ `~/.claude/sessions/<pid>.json` と `/proc` を 3 か所で別々に読み、codex の会話の id は引けないとしていたが、codex が開いている
  rollout の 1 行目から thread の id を読めば引ける。また、pid の再利用で、死んだセッションが数か月生きて見えた（測った条件は
  記録に残っていない）。セッションの生死の判定の 3 工程（[セッションの読み取り](../watch-design.md#セッションの読み取り)）は、この実測から来ている。
- 決定: dashboard はハーネスの Rust の実行ファイルの中で動かし（ユーザの決定、2026-10-16。設計は
  [docs/watch-design.md / watch と sessions の設計](../watch-design.md#watch-と-sessions-の設計)）、bun などの別の実行時を足さない。
  設定は `.config/agent-harness.toml` の `[watch]` に置く。clone の群（pull と dev サーバ）は既定で off にし、エージェントの clone
  では拒む（merge が、エージェントの編集中のファイルを変えるため）。セッションの再起動はハーネスの restart の仕組みに寄せ、起動の行だけを
  出どころで選ぶ。セッションの読み手は `watch::io::sessions` の 1 つにし、`harness sessions`・`harness restart`・`harness tmp-owners` がその上に乗る。
- 理由と却下した案: dashboard の機能の多くがエージェントの運用（セッションの一覧と再起動・quota・CLI のバージョン）で、ハーネスの関心と
  重なり、読み手を 1 つにすると restart と tmp-owners の判定が強くなる。却下した案: TypeScript の
  dashboard をそのまま同梱して bun で起動する（派生リポジトリに bun が無いマシンで動かず、実行ファイルだけで動く前提を壊し、言語ガードの前提とも
  食い違う）。ハーネスの外の dashboard を隣の window で動かすだけの構成は、
  2026-10-16 に根拠が薄いとしてユーザが退けた。
- 出どころ: 2026-10-16。ユーザの決定。設計は Organizer が書き、ユーザが同じ日に承認した（HTTPS はプロセスの中の crate、clone の群も
  範囲に入れる）。

# watch の依存は libc と HTTPS の crate を足す

- 症状（実測）: 直接の依存は include_dir・toml・serde_json・regex の 4 つで、watch に要る 2 つが標準ライブラリにも既存の依存にも無い。1 つは
  OS の呼び出し（生死の signal・termios の raw mode・端末の大きさ・setsid・タイムゾーンの差）。crate は process.rs・clock.rs で `kill` と
  `localtime_r` を手で `extern "C"` に宣言しているが、termios と winsize は構造体の配置が OS ごとに違い、手で書くと linux の musl と macOS の
  両方を合わせる誤りの余地が大きい。もう 1 つは HTTPS（quota の usage・statuspage の summary・GitHub の releases/latest）。決め手は OAuth の
  token の扱いで、watch は「token はログにもイベントにもファイルにも残らない」と約束している（→ [docs/dashboard.md / 外へ出る通信](../dashboard.md#外へ出る通信)）。`curl` を子で起動すると、token を argv に書けば
  `ps` に見え、標準入力で渡せば上の一時ファイルの決定でディスクに書くので、どちらも約束を破る。
- 決定: `libc`（0.2）と `ureq`（3。`default-features = false`、feature は `rustls` だけ）を足す（ユーザの決定、2026-10-16。HTTPS はプロセスの中の
  crate。build の実測が門）。TLS は rustls、暗号は ring、信頼する証明書は webpki-roots（実行ファイルに同梱）。aws-lc・openssl・マシンの証明書の置き場には
  依らない（`cargo tree` に出ないことを見た）。→ 2026-12-24 に ureq の feature の組を替えた。下の「追記（2026-12-24）」。
  process.rs の `kill` の手書きの宣言は `libc::kill` に替える（clock.rs の `localtime_r` は、この決定の
  範囲外なので触らない。→ 2026-12-06 に `crates/agents-harness/src/clock.rs` も `libc::localtime_r` を呼ぶ形にした。[時刻と暦の部品は crate 直下に置く](#時刻と暦の部品は-crate-直下に置く)）。
- 理由と却下した案: 門は「4 つの target（x86_64 と aarch64 の linux musl・x86_64 と aarch64 の apple-darwin）を cargo-zigbuild で build でき、
  動く TLS の接続ができること」。実測（2026-10-16、WSL2 x86_64、rust 1.98.1、zig 0.15.2、cargo-zigbuild 0.23.4）: 実 crate を `--release` で build して
  x86_64-musl 75 秒・aarch64-musl 77 秒・aarch64-apple-darwin 78 秒・x86_64-apple-darwin 74 秒。darwin は zig の linker が「SDK is needed by the linker」と
  警告するが、Finished で終わる（release の資産は macOS の runner で作る）。測った時点の実 crate は HTTPS の caller が無く link で除かれるので、同じ feature の
  探針の crate（`ureq::get` を呼ぶ）でも 4 target を build し、x86_64-musl の実行ファイルが api.anthropic.com と TLS の接続を張って HTTP 404 を受けた。
  実行ファイルの大きさは、探針で呼び出しの有無の差が strip と lto ありで +1.73MB（x86_64-musl）。却下した案: `curl` を子で起動する案 2（上の約束を
  守るには token を `--config` でパイプから渡すしかなく、curl の無いマシンでは quota・services・tools の行を落とす。案 1 が build できたので採らない）、termios を手で
  宣言する案（OS ごとの構造体の配置の誤り）、端末の crate（crossterm など。読む鍵が少なく、ESC の列は手で書ける）、tokio（thread と mpsc で足りる）。
  - git の fetch を画面の loop から外すのは、同期の fetch が画面を約 2 秒止めたため（取り込む前の
    TypeScript の実装での実測、2026-08-21）。
- 出どころ: 2026-10-16。ユーザの決定（HTTPS はプロセスの中の crate）と、Worker の build の実測。
- 追記（2026-12-24）: ureq 3.6.0 は、feature `rustls` の暗号の実装を aws-lc-rs に替えた。ring に留めるため、次の形にする。
  - ureq の feature は `rustls-no-provider` と `rustls-webpki-roots`。`rustls`（0.23.48 以上、`default-features = false`、feature は `ring`）を直接の依存に足す。
    rustls を読むのは io の層だけなので、層の向きの試験（`crates/agents-harness/src/layering.rs`）で、core の層が読めない語に `rustls::` を足した。
  - provider は `crates/agents-harness/src/watch/io/http.rs` が agent ごとに `TlsConfig` で渡す。`CryptoProvider::install_default()` でプロセス全体に設定しないのは、要求より先に
    実行される箇所が要り、`get` を直接呼ぶ試験がそれを通らないため。provider が無いと、ureq は TCP がつながった後の handshake で panic する（閉じた port への
    要求では出ない）。渡す API は `unversioned_` で ureq の semver の外だが、替われば build が失敗する。
  - rustls 0.23.48 は `rustls::crypto::ring::default_provider()` を非推奨にした（理由は post-quantum の鍵交換が無いこと）。ring の provider を作る部品は
    非公開のものがあり、この関数を避けて組み立てられないので、呼ぶ関数 1 つに `#[expect(deprecated)]` を付ける。
  - 同じ 0.23.48 で、鍵交換の既定の順は P-384 が X25519 より先になった。0.23.49 の client は、最も優先する群の key share を送る。順は rustls の既定のままにし、
    並べ替えない。
  - ring を見直すとき: rustls がこの関数を除くとき、または通信する相手が ring の持つ鍵交換の群を受け付けなくなるとき。aws-lc に替えるのは、ユーザの決定を
    替える判断である。
  - 実測（2026-12-24、WSL2 x86_64、rust 1.100.0）: `cargo tree --target all -e normal,build` は `ring` を含み、aws-lc・cmake・openssl を含まない。
    `http::get` で、`badssl.com` の期限切れ・名前違い・自己署名・信頼しない root と、手元の私設 CA の証明書は失敗し、正しい証明書は 200。
  - 上の門の確認（2026-12-24、zig 0.17.1、cargo-zigbuild 0.24.1）: `release-assets` の 3 つの target が build できた。展開した x86_64 の Linux の資産の
    `watch --once` で、実物の HTTPS の要求が通った。aarch64 の Linux と macOS の資産は起動していない。実行ファイルは上げる前より、x86_64 の Linux で
    23,376 バイト、aarch64 の Linux で 32,264 バイト、aarch64 の macOS で 33,024 バイト大きい。
  - 却下した案: ureq を 3.5 に留める（以降の修正を受け取れない）、aws-lc-rs に替える（上の決定に反し、依存に `aws-lc-rs`・`aws-lc-sys`・`cmake` の crate が入る）。

# watch の対話の形だけは子の標準入力にパイプを使う

- 症状（実測）: Codex の quota は `codex app-server` に JSON-RPC を改行区切りで書き、答えを読み、また書く往復で取る。[子の標準入力には
  パイプでなく一時ファイルを開いて渡す](#子の標準入力にはパイプでなく一時ファイルを開いて渡す)の決定は、1 回で書き切る入力のためのもので、答えを
  読んでから次を書く往復には合わない（一時ファイルは、子が読み進めた先に後から書き足す形にならない）。
- 決定: process の runner の対話の形（`crates/agents-harness/src/process/background.rs` の `interactive`）だけは、標準入力と標準出力をパイプにする。例外はこの 1 形に限り、ほかの形（`run`・`run_group`・
  流す形・離す形）は標準入力を閉じるか一時ファイルで渡す。パイプへの書き込みが SIGPIPE でプロセスを終わらせる問題（上の決定の症状）は、
  `harness watch` が起動時に SIGPIPE を無視して EPIPE を返させることで避ける。子は無視を受け継がない（標準ライブラリが起動する子で既定に戻す）。
  標準エラー出力は捨てる。
- 理由と却下した案: 往復の相手は、書いたことへの答えを待つ長く動く子で、`watch` だけがこの形を使う。短い下位コマンドは SIGPIPE の既定の扱い
  （`| head` で黙って終わる）を保ったままにする。却下した案: 往復を 1 回ごとの子の起動に分ける（app-server は起動に時間が掛かり、初期化の往復も
  毎回やり直しになる）、名前付きパイプ（pipe と同じ SIGPIPE の問題が残り、置き場が要る）。判定表は、パイプで渡っていること（`/proc/self/fd/0` が
  `pipe:`）と、終わった子への書き込みが EPIPE として返ることを見る。
- 出どころ: 2026-10-16。設計（[docs/watch-design.md / 子プロセスと依存](../watch-design.md#子プロセスと依存)）の例外の決定を、Worker が実装で記録した。

# clone の群は fetch までを読み手が観察し、merge・install・再起動は loop が呼ぶ動かす側が持つ

- 症状（実測）: `harness watch --once` は「送信も更新も
  merge も起動せず、何も書かない」と約束し、読み手の契約（`ReaderSpec` の注）は、読み手が起動してよいのを読むための道具（git の fetch を含む）に
  限る。clone の群の仕事を読み手に入れると、`--once` が merge するか、契約に例外を作るか、のどちらかになる。
- 決定: clone の群を 2 つに分ける。観察の読み手（`crates/agents-harness/src/watch/cli/tree/observer.rs`。`readers::all` に入る）は fetch し、HEAD・遅れ・plan・拒否を読んで
  `TreeSnapshot` を返す。`--once` は`N commit(s) would come in → <plan>` の報告で終わり、merge しない。動かす側（`crates/agents-harness/src/watch/cli/tree/apply.rs` の
  `TreeApply`）は、画面の loop が `AutoUpdate` と同じ形（`pass(panel, now_ms, busy)` と `is_running`）で呼び、観察が残した `Pending` を、観察が
  読んだ commit の sha で merge し、install・サーバの再起動・afterPull を worker の thread で走らせる。`--dry-run` は動かす側が動かず、
  報告だけにする。`TreeSnapshot` と `WatchPanel` に `incoming`（届くものの view）を加算で足す。エージェントの clone の拒否は動かす側が持ち、
  panel のセッションの一覧に cwd がこの clone（かその下）のエージェントが居れば pull を断り、一覧をまだ読んでいなければ pull を待つ（読む前は clear と見なさない）。断るのは pull（merge）だけで、設定に書いたサーバと `--start` のサーバは、pull の値にもエージェントが居るかにも依らず、probe・動詞・access の pane・起動時の起動の対象になる（pull は origin を取り込むスイッチで、dev サーバの面倒を見るスイッチではない。作業ツリーを書くのは merge だけ）。
- 理由と却下した案: 読み手の契約に例外を作らないことと、子が同時に 1 つという `busy` の持ち主を loop の 1 つにすることが理由。却下した案: 動かす側を
  `--once` でない回にだけ足す別の `ReaderSpec` にする（読み手が動く例外になり、`busy` の持ち主が 2 つになる）、`--once` で merge する（約束と
  `--help` の文面を変える）、`remote` の ref を merge する（観察した plan と別のものを merge しうるので、観察が読んだ sha を merge する）。
  `pull` を dev サーバの操作に掛けないのは、dashboard が dev サーバを再起動する形が、もともとエージェントが編集する clone のためのもので、
  作業ツリーを書くのは merge だけだから。
  セッションの一覧が無い OS では、読み手が空の一覧を返すので、待ちは続かない。
- 出どころ: 2026-10-16。Organizer の判断（実装の着手前の相談）と、Worker の実装。

# clone の群の設定は平らな pull_* のキーと表の配列で持ち、配列の行のキーも T02 が見る

- 症状（実測）: `[watch] pull` は bool で、TOML は `pull = true` と `[watch.pull]` を同じ file に置けない。`config::audit` の走査は配列の中を見ないので、
  `[[watch.servers]]` の行の中の綴り間違い（`restart_pathes`）は T02 を黙って通った。
- 決定: pull の下位は平らなキー（`pull_branch`・`pull_remote`・`pull_blocked`・`pull_dependency_paths`）にし、`after_pull` と `servers` は表の配列
  （`[[watch.after_pull]]`・`[[watch.servers]]`）にする。サーバの行は `script`（npm script。package manager は lockfile から、起動するたびに決める）か、
  `start`・`stop`・`probe`（argv の並び。ハーネスが起動しないサーバ）のどちらか一方を持つ。`config::audit` に、配列の行が持てるキーの表（`ROW_KEYS`）を
  足し、行の中の知らないキーは `watch.servers[N].キー`（N は 1 から）で指摘する。打ち間違えた行は、設定の読みで除き、1 行で理由を言う（行が失うのは
  その行で、dashboard ではない）。
- 理由と却下した案: `[watch]` の既存の平らな形（`tools`・`tool_repos`）に合わせる。却下した案: `pull` を表にする（既存の bool の名前を変える）、
  設定に述語や closure を書かせる（設定は TOML で、Rust は評価できない）。行のキーの表は `audit` の 1 か所に持ち、他の節には効かない。
- 出どころ: 2026-10-16。Organizer の承認（実装の着手前の相談）と、Worker の実装。


# clone の群の pull を許す役割は設定で選び、既定は断る

- 症状（実測）: clone の群の pull は、このマシンのエージェントのセッションが作業している clone では、役割に依らず断る。ある派生リポジトリの運用の形
  （その ADR「実行側の clone は dev watch で origin の main を取り込む」、2026-08-19。Organizer の clone が DB の持ち主で、admin と公開 web を動かし、`dev:watch` の pull で Worker の commit を取り込む）
  とは両立しない。そこでは Organizer のセッションがその clone に居るが、Organizer は Worker の作業を実装しないので、編集中のファイルが merge で
  変わる事故は起きにくい。そのユーザは、`harness watch` では pull が断られるため、当面 pull を off にして運用する決定をした。
- 決定（ユーザ、2026-10-16）: 「その clone に居るセッションが Organizer だけなら pull を許す」を選べるようにする。形は `[watch] pull_allow_roles`
  （役割 `AGENT_ROLE` の文字列の並び。既定は空）。clone に居るセッション全部の役割が並びのどれかと完全一致するときだけ許す。空なら今の形
  （エージェントが 1 つでも居れば断る）のまま。この派生リポジトリが書くのは `["organizer"]`。
  - 役割の並びに一般化した理由: ユーザの決定の文面は Organizer だけだが、ハーネスが知る役割は organizer と worker の 2 つで、どれを許すかは
    リポジトリの運用の事情になる。真偽のキー（`pull_when_only_organizer` のような）にすると、次の運用の形のたびにキーを足すことになる。並びなら
    キーは 1 つで、文言も「許す役割」と読める。`worker` を書けることは妨げず、そのとき merge が Worker の編集中のファイルを変えるのは書いたユーザの
    責任とし、文書に明記する。
  - 役割が読めないセッションは、並びに何を書いても断る。`AGENT_ROLE` を持たない手で開始したセッションや、環境を読めないセッションは、Worker かもしれず、
    当て推量で許すと、編集中のファイルを merge で変える。セッションの行の `role`（プロセスの `AGENT_ROLE`。起動係が起動したペインだけが持つ）が
    None のものがこれに当たる。起動係が起動した Codex のペインは `AGENT_ROLE` を持つので、並びに書けば許される。
  - 断る理由は、並びを書いたときだけ文面を替え、断った原因のセッション（並びに無い役割・役割が読めないもの）だけを、役割つきで並べる。役割が読めない
    ものは「役割が読めない」と出し、並びに無い役割と区別できる。並びが空のときの文面は変えない。
  - 判定は純粋な関数（`crates/agents-harness/src/watch/core/tree_state.rs` の `occupancy`）に許す役割を渡す形にし、判定表に許す例と断る例を対で置く。
    許した clone でも、未 commit の変更が届くパスと重なるときの拒否（dirty）と `pull_blocked` は、merge の前の判定として、そのまま効く。
- 理由と却下した案: その運用の形（実行側の clone で origin の取り込みを自動にし、Worker の commit を取り込む）を保つため。却下した案: 配信用の別の
  checkout を作らせる（そのユーザは作らない決定をした）、Organizer の clone でだけ許す固定の規則にする（役割を設定で選べず、既定を変える）、
  役割が読めないセッションを許す側に倒す（Worker かもしれないセッションの編集中の clone に merge する）。
- 出どころ: 2026-10-16。その派生リポジトリの Organizer からの要望と、agents-harness の Organizer のセッションでのユーザの決定。先の決定は
  [dashboard は harness の実行ファイルの中で動かし、セッションの読み手は 1 つにする](#dashboard-は-harness-の実行ファイルの中で動かしセッションの読み手は-1-つにする)の「clone の群は既定で off にし、エージェントの clone では拒む」。


# watch は、サーバの build に入っていない変更を、build の元の commit と HEAD の差で見つけ、pull の外で HEAD が動いても build し直す

- 症状（実測）: サーバを build し直して再起動するかは、watch が fetch して merge する commit の届くパスだけから決まっていた。2026-11-24 に、ある派生リポジトリの
  Organizer の clone（harness 2.49.1。`pull = true`・`pull_allow_roles = ["organizer"]`。admin は `build`・`detached = true`・`ignore_paths` 付き）の
  `git reflog --date=iso` と `log/watch.jsonl` を読んだ。4 日間（2026-11-21〜24）で、watch の取り込みが 33 回、手での pull が 11 回、clone での commit が
  20 回あった。手での pull で HEAD が先に進むと、watch の次の fetch は遅れが 0 で、進んだ分は plan に入らない。`ignore_paths` の外のパス
  （admin の画面の部品の file など）を変える手での pull が 3 回（11-22・11-23・11-24）あり、どれも admin は build し直されず、
  古い build が動き続けた。watch は、それを dashboard にもイベントログにも出さなかった。うち 2 回は、ユーザが手で admin を再起動した（`log/watch.jsonl` の「サーバ admin は down」の行が、その時刻に残る）。
- 決定: 動いているサーバの build に入っていない変更を、HEAD がどの道で動いたかに依らず、build し直して再起動する。
  - サーバごとに、build の元の commit を `<log_dir>/servers/<id>.built` に残す（`crates/agents-harness/src/watch/io/built_mark.rs`）。書くのは、build し直す道が通る
    `lifecycle::restart` だけで、build と準備が成功した後に、build の前に読んだ HEAD を書く（build の間にされた commit を変更に数える）。失敗は、メモも古いサーバも
    そのままにし、その HEAD では試し直さない。
  - 観察は、pull が on のとき、fetch の前（fetch が失敗しても見える）に、メモと HEAD の木の差（`git diff --name-only --no-renames <メモ> HEAD`）のパスに、サーバの
    再起動の規則（`restart_paths`・`ignore_paths`）を当てる（`crates/agents-harness/src/watch/core/plan.rs` の `unbuilt_servers`）。当たった、上がっているサーバを、
    動かす側への手がかりとして残す。動かす側は、pull の関門のうち 3 つ（設定が on・その時点で checkout が見張る branch に居る・エージェントがその clone で作業していない）を通り、待っている pull が
    あればそれを先にし、もう 1 度尋ねてから、`lifecycle::restart` で build し直す。イベントログに、どのサーバを、どのパスのために build し直すかを 1 回出す。
  - 規則が関係ないと言うサーバのメモは、HEAD まで進める。メモが無いサーバ（バージョンアップの直後・初めて見るサーバ）は、HEAD を基準にし、build し直さない。
    メモの commit がリポジトリに無いとき（回収・履歴の書き換え）は、build し直す。
  - 規則だけが決める。`pull_blocked` は、リモートから届いてはならないパスの規則で、この clone 自身が commit したものには当てない。pull の plan（`plan_from_incoming`）と
    その判定表は、そのまま残す。install と afterPull は走らせない（何も届いておらず、それらは merge が持ってきたものに応える）。上がっていないサーバは、起動しない。
  - watch が止まっている間に HEAD が動いた場合も、範囲に入れる。detached のサーバのメモは watch より長生きするので、次の watch が最初の観察で見つける。
  - 派生リポジトリの cron が clone で commit するデータの commit（`data(db)` の形）は、そのパスが `ignore_paths` に入っていなければ、規則どおり build し直しの対象になる。ハーネスは
    リポジトリ固有のパスを持たない。build に要らないパスは、そのリポジトリが `ignore_paths` に足す。
- 理由と却下した案: 知りたいのは「サーバの build に入っているか」で、HEAD の来歴ではない。build の元の commit を持てば、手での pull・clone での commit・watch の merge・
  止まっている間の動きが、同じ 1 つの比較になる。却下した案: reflog を読んで watch の取り込みと手での pull を見分ける（reflog は期限で消え、
  見分けても build に入ったかは言えない）、watch のメモリに HEAD を持つ（detached のサーバは watch より長生きし、次の watch は何も知らない）、
  知らせるだけにする（実測では、ユーザが気づいて手で直すまで古い build が動いた。何が build を要するかは規則が決めていて、人の判断を挟む理由が無い）、
  HEAD の動きに `plan_from_incoming` を当てる（`pull_blocked` に当たって黙って空の plan になり、実測の clone で何も起きない。また、cron の commit が `db/` の
  blocked に当たる）、watch の merge の直後に基準を HEAD まで進める（手での pull の後に watch の merge が続くと、先の変更が基準の下に隠れる。実測の 11-24 の形）、
  `pull = false` の clone でも build し直す（その clone は、origin の取り込みも自動の再起動もしない設定で、サーバの build は人が持つ）。
- 出どころ: 2026-11-24。Organizer の依頼（扱い方と検出の仕方は Worker が決める）。決めたのは Worker。

# watch の pull と build し直しは、checkout が見張る branch に居る間だけ動き、戻れば再開する

- 症状（実測）: branch を確認するのは watch の起動の時だけで、起動した後に checkout が別の branch や detached HEAD へ移っても、pull はそこへリモートの
  branch を merge した（v2.53.1 のソースを読み、移った後の watch を回す試験が直す前のコードで落ちることを確認した）。Organizer の役割文は、
  レビューで PR の head を detached HEAD にし、バージョンアップの取り込みで別の branch に commit するので、移動は通常の運用で起きる。
- 決定:
  - 観察は、pull が on のとき、読むたび（毎秒）に checkout の branch を確認する。見張る branch でなければ、fetch せず、動かす側へ残した pull と
    build し直しの手がかりを捨て、REPO の行を出さず、理由を切り替わりごとに 1 度出す。見張る branch に戻れば再開し、次の間隔を待たずに git を確認する。
    起動の時に別の branch だった watch も、同じ規則で、見張る branch になれば pull する。
  - 動かす側は、`git merge` の直前（`git_gate` の中）に、見張る branch に居ることと、HEAD が plan を読んだ commit のままであることをもう一度確認する。
    build し直しは、動く前に branch を確認する。HEAD が動いていた回は merge せず、1 度そう言って、次の読みで判定し直す。
  - 直前の確認と `git merge` の開始の間の切り替えは残る。git に「HEAD がこれのときだけ merge する」指定が無いためで、窓は狭くなるが閉じない。
  - 毎秒の `git rev-parse --abbrev-ref HEAD` の費用は、1 回あたり実時間 1.2〜1.4 ms・CPU 時間 1.1〜1.2 ms（1,000 回を 3 度、git 2.43.0・
    WSL2 の Linux 6.6.87.2・32 CPU・このハーネスのリポジトリ。2026-12-23）。1 core の 0.1% 程度なので、git のまま読む。
- 理由と却下した案: 戻ったら再開する。レビューのたびに移って戻るので、止めたままにすると、そのたびに watch の再起動が要り、止まっていることを
  知らせるものも無い。戻った後も、エージェントの在席・未 commit の変更・`pull_blocked` の判定は効く。却下した案: 1 度移ったら起動し直すまで止める
  （上の理由）、fetch の間隔でだけ確認する（切り替えの後、最大で間隔の長さの間、REPO の行が checkout と違う branch を出す）、`.git/HEAD` を自分で
  読む（worktree と reftable の形を読み分けることになり、上の実測の費用に見合わない）、merge の直前の確認だけにする（build し直しと表示が残る）。
- 出どころ: 2026-12-23。Organizer の依頼。扱い方は Worker の案を Organizer が承認した。

# watch が戻すのは自分が始めた merge だけで、他の操作の途中の clone には pull しない

- 症状（実測）: pull は、`git merge` が失敗すると、理由を問わず `git merge --abort` を打っていた。使い捨てのリポジトリで、git 2.43.0、2026-12-23 に測った。
  - merge の途中（衝突が残る・直して add した・`--no-commit`）の clone では、`git merge` は終了コード 128 で開始せず、続く `--abort` がその途中の内容を消した。
  - cherry-pick・rebase・`stash pop` の衝突では 128 で、`--abort` は「戻す merge が無い」で何もしない。
  - 直して add しただけの revert では、`git merge` は終了コード 2（手元の変更が上書きされる）で断り、それでも `REVERT_HEAD` が消えた。試すだけで状態が失われる。
  - 停止した `git am` と、複数の commit の cherry-pick の commit の間では、`git merge` は成功して、操作の途中に commit が入った。
  - watch 自身の merge の衝突と、`pre-merge-commit`・`commit-msg`・`prepare-commit-msg` の hook の拒否は終了コード 1 で、`MERGE_HEAD` が残り、`--abort` で戻る。
  - 終了コード 128 は、開始しないときだけでなく、merge を書いた後で commit できないときにも返る。署名の失敗（`commit.gpgsign = true`、`gpg.program = /bin/false`）と、
    `refs/heads/<branch>.lock` が在るときは、`MERGE_HEAD` と stage 済みの届いた内容が残る。後者の `--abort` は、全部戻して終了コード 1 を返す。`reference-transaction` の
    hook が拒むと、`--abort` も 128 で、`MERGE_HEAD` が残る。
  - fast-forward で ref の更新に失敗する（同じ lock、または同じ hook）と、128 で、`MERGE_HEAD` は無く、届いた内容が stage されたまま HEAD は進まない。直す前の
    `--abort` も「戻す merge が無い」で、同じ状態が残っていた。
  - 別の git が `index.lock` を持つときは、履歴が分かれていると終了コード 1 で `MERGE_HEAD` が書かれ、index は書かれない。`--abort` は lock を取れず、
    lock が空いた後に `--abort` を打つと、その間に相手が stage した内容が消えた。`--quit` は lock があっても `MERGE_HEAD` だけを消した。
- 決定:
  - 戻すのは、次の全部が成り立つときだけ。`git merge` の前に `MERGE_HEAD` が無い。終了コードが 1 か 128（または時間切れ）。`MERGE_HEAD` が依頼した commit。
  - そのうえで、merge の前後の index（`git ls-files -s`）を比べる。同じなら `--quit`。ただし 128 では何もしない（git が開始していないことがあり、その `MERGE_HEAD` は
    他の人のものである）。違うパスが全部この merge の書くもの（衝突が残っている、または届くパスで、相手の中身を持つか clone も変えていた）なら `--abort`。
    ただし 128 では、衝突の残る項目があれば何もしない（自分の merge の衝突は 1 で終わる）。どれでもなければ何もせず、`MERGE_HEAD` が残ったことを出す。
  - 戻せたかは、`--abort`・`--quit` の終了コードでなく、後の状態（`MERGE_HEAD` が無く、index が前と同じ）で判定する。
  - `MERGE_HEAD` の無い状態で index が前と違うときは、何もせず、前と同じとは確認できないことを出す。「index は書き換わっていない」と出すのは、前後が同じときだけ。
  - `--abort` の再試行はしない。
  - merge・cherry-pick・revert・`git am` の途中、cherry-pick と revert の連なりの途中、衝突の残るファイルがある clone には pull しない。観察と、merge の
    直前の両方で確認する。状態のファイルは `git rev-parse --git-path` で尋ね、linked worktree でも読めるようにする。rebase は HEAD が detached に
    なるので、branch の確認が止める。
  - サーバの build し直しには、この確認を付けない。build し直しは index・HEAD・操作の状態を書かないので、何も失われない。途中の内容で build することは
    ありうる（失敗した build は古いサーバを残す）。
  - 残る窓。どれも、他の git の操作が、ミリ秒の単位でここに重なる場合である。
    - 直前の確認と `git merge` の開始の間に始まった操作。途中の merge は 128 で守られる（下の 3 つ目の場合を除く）が、`git am` と cherry-pick の連なりには commit が入り、
      直し終えた revert は状態が消える。
    - `index.lock` で失敗した直後に、相手が同じ commit の merge を終えると、こちらのものと区別できず、`--abort` が戻す。
    - index を読んでから `git merge` の開始までに、相手が同じ commit の `git merge --no-commit` を衝突なしで終えると、こちらは 128 で、index の変化は
      この merge の書くものと区別できず、`--abort` が戻す。
    - index を読んでから `--abort` を打つまでに stage されたものは、消える。clone と remote の両方が変えたパスは、中身を確認しないので、
      失敗と index の読みの間に stage されたものも、同じに扱う。
  - clone が名前を変えたファイルを remote が変えた場合などは、書くパスが届くパスの外になり、戻さずに残す（消さない側）。
  - 自分の merge でも、結果が HEAD と同じ内容で commit に失敗して 128 になると、index が変わらないので戻さず、`MERGE_HEAD` が残ったことを出す。
  - fast-forward の ref の更新の失敗で stage されたまま残る内容は、戻さない。戻す手掛かりの `MERGE_HEAD` が無く、人が `git status` で確認する。
- 理由と却下した案: 消えるのは手で直した内容で、取り戻せない。判別できないときに残すのは、人が確認すれば済むため。却下した案: `--abort` を打たない
  （watch 自身の衝突が clone に残り、サーバが衝突の印を含むファイルを読む）、`MERGE_HEAD` が依頼した commit かだけで判定する（同じ remote の commit を
  人が merge していると区別できない）、128 では常に残す（署名する clone で署名が失敗するたびに、人が始めていない merge が残り、pull が止まる。
  直す前は戻っていた）、git の出力の文面で判定する（文面は版と locale で変わる）、`git merge-tree` で結果を先に作って比べる
  （git 2.38 より古いと使えない）、lock の失敗の後に `--abort` を繰り返す（上の実測のとおり、相手の stage した内容を消す）。
- 出どころ: 2026-12-23。Organizer の依頼。扱い方は Worker の案を Organizer が承認し、再試行をせず `--quit` を使うことは Organizer が測って指定した。
  merge を書いた後の失敗が 128 になることは、PR のレビューで Organizer が測って指摘した。

# Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ

- 症状（実測）: codex-cli 0.162.1・tmux 3.4・iproute2 6.1.0・Linux（WSL2）の使い捨ての tmux サーバと、auth.json だけを symlink した隔離した `CODEX_HOME` で測った（2026-10-16）。
  - 端末の `codex` は rollout を開かない。開くのは `codex app-server --listen unix:// --managed-daemon` の daemon で、`CODEX_HOME` ごとに 1 つ動く。最初の端末がそれを子として起動し、2 つ目の端末は自分の daemon を起動せず、同じ daemon に unix socket（端末ごとに 1 本の接続）で繋ぐ。daemon は、起動した端末が終わっても残る（init の子になる）。
  - 端末が終わると、daemon の接続は直ちに閉じるが、daemon がその thread の rollout を開き続けるのは 50 秒ほどだった（5 秒ごとに数え、50 秒で 0 になった）。この間にその thread を `codex resume` で開くと「この会話は別のアプリで開かれている」と出て、`r` の再試行を待つ。再試行して再起動した端末は、rollout を自分で開いていた（daemon への接続は無かった）。
  - 変える前の読み手は `codex` と名乗る全部のプロセスを行にしたので、行の pid が daemon になり、端末の無い thread の行が 50 秒ほど残り、停止は daemon に SIGTERM を送った。daemon を停止すると、同じ `CODEX_HOME` の全部の端末が巻き込まれる。端末への SIGTERM は 1 秒で端末を終わらせ、daemon は残った。
  - `/proc/net/unix` は socket 自身の inode を持つが、相手の inode は持たない。相手を出すのは `ss`（sock_diag）だけで、`-p` 付きの `ss -xp` は socket 160 個で 6 ms だった（この節の最初の測定）。端末の socket の相手の inode を持つのが daemon だった。
- 決定:
  - 行・停止・再起動の対象は端末の `codex`（`codex` の次の語が `app-server` でないもの）。daemon は行にしない。端末が終わった thread は、daemon が持ち続けていても行にしない。
  - 端末と daemon は unix socket の相手の pid で結ぶ。相手の inode は `ss -x`、socket の持ち主は端末と daemon の pid の `/proc/<pid>/fd`（`socket:[inode]`）から読み、inode で結ぶ（読み方は下の「読み方の変更」）。`ss` を起動するのは、端末と daemon が両方動いているときの観察だけ。`ss` が無い・失敗したときは、端末の下で起動された daemon を使う（これまでの形）。Linux だけで、ほかの OS では今の形。
  - thread は、結んだ daemon（と端末自身）が開いている人の thread のうち、rollout の `cwd` が端末の cwd と同じものを選ぶ。1 つの端末と 1 つの thread だけがその場所を分けるなら確かで、そうでなければ当て推量にして、1 つの thread を高々 1 つの端末に配る。当て推量の thread は行には出すが、再起動の `--resume` には使わない。端末自身が rollout を開いている形は、場所を見ずに確かとする。
  - 行の形（`AgentSessionRow`）は変えない。
- 理由と却下した案: 端末が終わった thread に停止や再起動の相手は居ないので、行に残す理由が無い。却下した案: 端末の無い thread を注つきで出す（行の形に欄を足す変更になり、停止する相手も居ない）。daemon の thread の一覧を JSON-RPC で聞く（観察ごとにプロセスを往復する。rollout を開いているプロセスが同じ答えを持つ）。コマンド行の `resume <id>` を根拠の主にする（`/new` や picker で端末の中で変わる）ので、当て推量の同点を決めるときにだけ使う。同じ cwd の端末が複数のときは行を落とす（生きている端末が一覧から消える）。
  - 限界（測った）: 同じ cwd で動く端末が複数あると、どの thread がどの端末のかは外から見分けられない。会話をまだ始めていない端末と、始めた端末が同じ cwd にあると、始めていない端末に thread が付くことがある。
- 読み方の変更（2026-11-13）: `ss -xp` をやめ、`ss -x` と、端末と daemon の pid だけの `/proc/<pid>/fd` で、同じ表を作る。
  - 症状（実測、iproute2 6.1.0・Linux（WSL2）・32 コア・プロセス 168・`ss` の出力 276 行、2026-11-13）: `ss -xp` は、負荷なしで 0.90〜0.94 秒（sys が 0.8〜0.9 秒。kernel が全プロセスの fd を数える）、CPU を使う loop を 32 本回すと 1.21〜1.98 秒、そのうえで `ss -xp` を 8 本並行させると 1.33〜7.18 秒（中央 4.18 秒）かかった。期限は 3 秒なので、並行すると期限切れで `None` になった（48 回とも終了コードは 0）。`ss -x`（`-p` なし）は 0.00 秒だった。
  - 影響: `None` のとき、端末の繋ぎ先 daemon は、端末の下で起動されたものだけになる。daemon が端末の下に無い配置（共有の daemon）では、その端末の行は thread を出せず `Nothing` になり、`restart` の継続も使えない（誤った thread は出さない）。次の観察（既定 1 秒）で戻る。端末と daemon が動いている間、watch は毎秒これを呼ぶ。
  - 決定: `ss -x`（socket の inode と相手の inode）と、`codex` の端末・daemon の pid の `/proc/<pid>/fd`（`socket:[inode]`）を inode で結ぶ。表は、聞いた pid の間のものだけを持つ（端末の daemon と、daemon の端末。使い道はこれだけ）。1 つの socket を複数の pid が持つ形（fork で継いだ fd）は、持つ全部の pid に相手を、相手に全部の pid を返す。自分自身は自分の相手にならない。読めない `/proc/<pid>/fd`（別のユーザ・終わったプロセス）はその pid を飛ばし、全体は `None` にしない。`ss` が無い・失敗・`/proc` が無い（macOS）は `None`（これまでどおり）。`ss -x` にも期限（3 秒）を残す。
  - 確認（2026-11-13、開発用の build、実運用の tmux のセッションには触らない）: 前の読み（`ss -xp`）と新しい読みを、同じ pid の一覧（このプロセス・socket pair の相手を持つ子・fork で継いだ fd を持つ子・使い捨ての tmux サーバ・このマシンの実物の `claude`・`codex`・`tmux` のプロセス。20 pid）に絞って取り、表が一致することを見た（8 件。前の読みを一時の試験に残して比べ、試験は戻した）。単体の表は `crates/agents-harness/src/watch/core/unix_sockets.rs`（実物の行・複数の pid が持つ socket・読めない行・一覧に無い pid・`socket:[…]` の読み）。
  - 限界: 表は、聞いた pid の間のものだけ。`ss -xp` の全プロセス版の表は、今は作らない（使う所が無い）。別のユーザのプロセスの `/proc/<pid>/fd` は読めず、その socket の持ち主として現れない（`ss -xp` も、見える範囲のものだけを出していた）。
- 出どころ: 2026-10-16。Organizer の指示（実物の確認で見つけた 3 つの問題）と、Worker の実測。読み方の変更は 2026-11-13、watch の試験 1 件が負荷の高いマシンで落ちた報告から。Worker の実測。

# quota のウィンドウを開ける送信は、一番安いモデルを明示して送り、モデルは設定のキーにしない

- 症状（実測）: `harness watch` が quota のウィンドウを開けるために送る message（Claude は `claude -p hi`、Codex は `codex exec --skip-git-repo-check hi`）は、モデルを指定しなかったので、ユーザ自身の設定の `model` で送られた。
  - claude 2.1.301（2026-10-16、空のディレクトリ、`--output-format json` の `modelUsage` と `total_cost_usd`）: 同じ入力 2・出力 14 トークンの `claude -p hi` が `claude-opus-5-5` で 0.0942 USD、`claude -p hi --model haiku` が `claude-haiku-5-5` で 0.0030 USD（約 31 分の 1）。
  - Codex は、このマシンの Codex の設定ファイルの `model`（`gpt-6-sol`）で送られた。`codex exec` は `-m, --model <MODEL>` を持つ（codex-cli 0.162.1）。
  - ウィンドウを開ける送信の目的は、閉じた 5 時間のウィンドウを開けることで、返事の質は要らない。
- 決定（ユーザの指示、2026-10-16）:
  - Claude は `--model haiku` を付けて送る。送る argv は `claude -p --setting-sources user --model haiku hi`（`--setting-sources user` は
    「temp の下の置き場は、持ち主とディレクトリの形を確認してから使う」の決定）。
  - Codex は `-m gpt-6-luna` を付けて送る。送る argv は `codex exec --skip-git-repo-check -m gpt-6-luna hi`。モデルの選びはユーザの決定（2026-10-16）。
  - 文面（README・配る設定の雛形・`harness watch --help`・configuration.md・log の文）は、モデルを名指す送信の形に揃える。
- Claude を別名 `haiku` で送る理由: 別名は CLI のバージョンごとの既定の Haiku に解決される（Haiku 5.5 は 2.1.293 以降）。固定のモデルの id で書くと、その id が CLI から消えたときに送信が失敗し続ける。別名なら、バージョンアップするたびに、そのバージョンの一番安い Claude に付いていく。
- Codex の候補の選び方: `codex debug models`（codex-cli 0.162.1、2026-10-16）が返すモデルのうち、公開（`visibility` が `list`）のものから一番安いものを選んだ。公開のものは `gpt-6.1-sol`・`gpt-6-astra`・`gpt-6-sol`・`gpt-6-luna`・`gpt-5.6-sol`・`gpt-5.6-terra`・`gpt-5.6-luna`。
  - 料金の出どころは第三者の集計と報道で、2026-10-16 に読んだ。OpenAI 自身の料金表は取得していない。`gpt-6-luna` は入力 0.10 USD・出力 0.50 USD（100 万トークンあたり）、`gpt-5.6-luna` は入力 0.20 USD・出力 1.20 USD で、複数の出どころが一致した（cloudzero.com の料金一覧、venturebeat.com の GPT-6 の発表記事、layer3labs.io の GPT-6 Luna の料金の解説）。Sol は 2/10 USD 前後、Astra は 10/50 USD 前後で、いずれも Luna より高い。
  - `gpt-reserve`（「Fast and affordable agentic coding model」）は、`visibility` が `hide` で、料金を確認できた出どころが無いので、候補から外した。公開されていないモデルは、ユーザの plan で使える保証も、名前が続く保証もない。
  - Claude の別名と違い、Codex には「一番安いもの」を指す別名が無いので、モデルの id で書く。
  - 実測（codex-cli 0.162.1、2026-10-16、空のディレクトリ）: `codex exec --skip-git-repo-check -m gpt-6-luna hi` は終了コード 0 で、標準エラーの見出しに `model: gpt-6-luna` と出て、応答が返った（2,356 トークン）。`--json` のイベント（`turn.completed` の usage）にはモデル名が出ないので、モデル名は見出しで確認した。
- モデルを設定のキーにしない理由: 設定に出す対象は規則を当てるかどうか（オン / オフ）で（→ [src/agents_harness/docs/configuration.md / ふるまいのオンとオフ](../../src/agents_harness/docs/configuration.md#ふるまいのオンとオフ)）、モデルの選びは値の選びで、その原則の範囲にない。ウィンドウを開けるという目的は一番安いモデルで足り、ユーザが別のモデルを選ぶ理由が見当たらない。キーを足すと、キーの一覧・テンプレート・T02 の綴りの検査・訳が増え、モデルの名前をユーザに預けることにもなる。
  - Claude は別名で足りるので、モデルの名前が古くなる問題は起きない。Codex は id で書くので、`gpt-6-luna` が CLI から消えれば送信が失敗する。失敗は、10 分おきの再試行を 3 回で諦め、理由をイベントログに出す（既存の形）ので、気づける。そのときはバージョンアップして直す。
  - 見直す条件: ユーザが別のモデルで送りたいと言ったとき、または `gpt-6-luna` が消えてバージョンアップするのが間に合わないとき。キーは `quota_session_claude_model` と `quota_session_codex_model` の 2 つで足せる。
- ウィンドウを開ける送信を watcher 自身のものと見分ける判定は、argv が変わっても効く。Claude の `-p` を見る判定（`is_interactive_claude_command`）は、`-p` が引数のどこにあっても対話のセッションに数えず、モデルのフラグが付いても変わらない。判定表に、モデルのフラグが付く送信の argv（数えない）と、印字のフラグが無くモデルのフラグだけの argv（数える）を対で足した。
- 理由と却下した案: 高いモデルの料金を、ウィンドウを開けるだけの 1 通に払い続けないため。却下した案: Claude を固定のモデルの id で送る（上の理由）、ユーザの `model` に任せる（現状）、モデルを設定のキーにする（上の理由）、Codex の `gpt-reserve` で送る（上の理由）。
- 確認していないこと: 安いモデルで送った message も、同じ 5 時間のウィンドウを開けるか。ウィンドウが閉じている時刻に送って、quota の節のウィンドウの reset の時刻が出るかで確認する。

# quota に 5 時間のウィンドウが無い CLI には、自動でも時刻指定でも、ウィンドウを開ける送信をしない

- 症状（実測）: Claude の quota に 5 時間のウィンドウが無い plan で、`[watch] quota_session = true` の watch が、約 5 時間おきに `claude -p --model haiku hi` を送り続けた。
  - 2026-11-01 に、この機能を on にした clone の `log/watch.jsonl`（ハーネス 2.26.0）を派生リポジトリの Organizer が読んだ。2026-10-31T15:10Z・20:10Z・2026-11-01T01:10Z に、「quota セッションが閉じている（quota に 5h のウィンドウが無い）」の行があり、それより前の行は「5h のウィンドウは 0 分前に戻った」の形だった。
  - 同じ日の 13:24 JST に取得したマシンの共有の cache（Claude の card）には、`7d` と `Fable 7d` の 2 つのウィンドウだけがあり、`5h` が無かった。ユーザの説明では、プランの改名に伴う仕様の変更で、Claude の 5 時間のウィンドウそのものが無くなった。Codex の quota は同じ日も 5 時間のウィンドウを返していた。
  - 原因は、card が読めて 5 時間のウィンドウだけが無い形を、判定が「閉じている」の 1 形（`Missing`）に数えていたこと。5 時間のウィンドウが無い plan では、送っても開けるものが無く、plan の message を使うだけで、次の読みも同じ形だった。
  - 時刻指定の経路は、判定の関数を通らずに、ウィンドウが読めないとき「開いていない」として並べた時刻に送っていたので、同じ形で並べた時刻ごとに送る。
- 決定:
  - card について、5 時間のウィンドウの状態を 3 つに分ける（`SessionWindow`）。`Unread`（card が無い・どのウィンドウも読めなかった）、`Absent`（読めて、ウィンドウがあり、5 時間という名前のものが無い）、`Present`（判断の元）。
  - `Unread` は今までどおり、自動は何も決めず（分からないときの答えは no）、時刻指定は並べた時刻に送る（時刻指定は指示で、間違えたときの費用は message 1 通、飛ばしたときの費用はその日のウィンドウ）。
  - `Absent` は、自動も時刻指定も送らない。開けるものが無いことが分かっているので、「分からない」ではなく「無い」と読む。判定の「閉じている」の形から `Missing` を外す。
  - 理由が読めるように、service の行の下を `session: off（5h のウィンドウ無し）` にし（入っていない CLI の `未導入` と同じ作りで、`未導入` を先に言う）、イベントログに 1 度だけ理由を出す。5 時間のウィンドウがまた現れたあとでまた無くなれば、もう 1 度出す。
  - 両方の CLI に同じ規則を当てる。Codex の card に 5 時間のウィンドウがあれば、従来どおり送る。Codex が週のウィンドウだけを返す形があれば、同じ規則で送らない。
  - `quota_session_claude = "off"` で止める設定は変えない。新しい設定のキーは足さない。
- 理由と却下した案: 開けるものが無い送信は、plan の message を使うだけで何も得ない。却下した案: 5 時間のウィンドウが無いことを設定で選ばせる（機械が読める事実から決まるので、ユーザに預ける理由が無い）。`Absent` のとき時刻指定だけ送る（時刻指定は、開けられるウィンドウがあることを前提にした指示で、ウィンドウの無い plan では送っても何も開かない）。ウィンドウが無いときに、週のウィンドウのような別のウィンドウで代える（開ける意味のあるウィンドウは 5 時間のものだけで、別の名前を 5 時間と読むと、間違った送信が起きる）。
  - 残る限界: Claude の使用量の応答の `five_hour` が、使用率（`utilization`）を読めない形のときも、5 時間のウィンドウは card に載らず `Absent` になる。送らない側に倒れる形で、5 時間のウィンドウのある plan で一時的にこの形が返ると、その間は閉じたウィンドウを開けない。次に正しく読めれば元に戻る。応答から `five_hour` の使用率だけが欠ける形が実際に起きるかは測っていない。
  - 確認方法: 判定表（`7d` と `Fable 7d` だけの card は送らない・読めない card は決めない・`5h` が使い切り・戻り時刻なし・まだ始まっていない形は送る・Codex は変わらない）と、偽の CLI を起動する session の表（自動と時刻指定のどちらも起動せず、「閉じている」の行が無く、理由が 1 度だけ出る）。実際の `claude -p` と `codex exec` は打っていない。
- 出どころ: 2026-11-01。派生リポジトリの Organizer の報告、マシンの共有の cache の読み取り、ユーザの説明（5 時間のウィンドウが無くなった）。決定は Worker が行い、Organizer が検収する。

# watch の活動の棒は会話の記録から組み、目盛りは busy・idle・無しの 3 つにして、待ちは右端だけが言う

- 症状（実測）: `harness watch` の SESSION の節は各セッションの「いま」（STATUS・IDLE）だけを出し、数時間の動きの形は読めなかった。材料は CLI 自身が書く会話の記録にある。測った条件は、Claude Code 2.1.283〜2.1.301・codex-cli 0.162.1、2026-10-16、このマシン（Linux・WSL2）で、記録を全行読んで測った。
  - Claude の記録（`~/.claude/projects/<slug>/<sessionId>.jsonl`）は、行ごとに `timestamp` と `type` を持つ。Organizer のセッションの記録（10.3 MB・timestamp のある 3,556 行・57.6 時間）では、`system` で `subtype` が `turn_duration` の行（`durationMs` を持つ。timestamp がターンの終わり）が 119 件で、合計 2.58 時間だった。`turn_duration` の区間の外に `assistant` の `tool_use` が 115 行・`user` の `tool_result` が 66 行あった（中断したターンなど）。逆に、道具を 1 つ長く走らせたターンは、その間に行を書かない。5 分を超える行の間隔は 32 件で、直前の行は 24 件が `turn_duration`、直後の行は 24 件が `queue-operation`。
  - 承認待ちを言う行は、どちらの記録にも無かった。Claude の `permission-mode` の行はモードの記録で、待ちの印ではない。`tool_use` から `tool_result` までの間隔は、ユーザがまだ答えていないときと、道具が走っているときで同じ形になる。`~/.claude/sessions/<pid>.json` の `status`（busy・idle・waiting・shell）は「いま」だけを持つ。
  - Codex の rollout（`~/.codex/sessions/<YYYY>/<MM>/<DD>/rollout-*.jsonl`）は、`event_msg` の payload の `type` が `task_started` から `task_complete` までを 1 ターンとして並べる。このマシンの rollout 全体（246 ファイル）で、`task_started` は 1,588 件、`task_complete` は 1,575 件で、差の 13 件は、終わらずに次のターンが始まったものか、中断（`event_msg` の `turn_aborted`。6 ファイルに 10 件）。
  - 読む費用（Rust・release build・2026-10-16）: 最大の記録を先頭から全部読んで 1 回目が、Claude の 47.5 MB で 83 ミリ秒、Codex の 90.5 MB で 106 ミリ秒。伸びていない記録を 2 回目に見る費用は 16 マイクロ秒。
- 決定（出どころはユーザの指示と決定、2026-10-16）:
  - 履歴は会話の記録から組む。watch を起動した直後も `--once` も埋まり、watch を再起動しても消えない。対象は生きているセッションの記録だけ（このマシンの記録は 1.4 GB あり、全部は読まない）。
  - 「動いていた」の読みは、Claude は `user` か `assistant` の行がある分と、`turn_duration` の区間の和。Codex は `task_started` から `task_complete`（か `turn_aborted`）まで。終わっていないターンは「いま」まで続いているとし、次の `task_started` に切られたもの（プロセスが死んだ）は、その直前の行で終わる。
  - 目盛りの値は busy・idle・無しの 3 つ。無しは、記録の最初の行より前の目盛りと、記録の無いセッションの全部の目盛り。waiting は履歴の目盛りに持たせない。右端（いま）の 1 目盛りにだけ、そのセッションの STATUS が waiting のとき waiting を載せ、ほかの status は記録の値を上書きしない（Organizer の承認、2026-10-16）。記録に承認待ちの印が無いので、履歴の側で waiting を言うと推測になる。
  - 目盛りは、エポックからの時刻を 1 目盛りの長さで割った境で切る。時間が進んでも目盛りは場所を変えず、右端は、いまの目盛りのうち過ぎた部分。行の時刻は、その分の中に広げて数える。
  - 読み方は、初見だけ先頭から全部、以後は前回の続きから読む。鍵は大きさで、完結した行（改行で終わるもの）だけを取り込み、書いている途中の行は次の観察に残す。短くなった記録は先頭から読み直す。`harness sessions` と、行を読み直して動かす動詞は、棒を on にしないので、記録を全部は読まない。
  - 棒は `AgentSessionRow` に入れず、行の脇の表（pid が鍵）に持つ。`apply_section` は行の等価でイベントを作るので、目盛りごとに変わる値を行に持たせるとイベントがあふれる。行の形は変えない（→ [Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ)の「行の形は変えない」と同じ立場）。
  - 目盛りの数は端末の幅で決め（quota の棒の長さと同じ）、キーにするのは 1 目盛りの長さ（分）の `[watch] session_tick_minutes` だけ。0 と 1 日を超える値は既定の 20 と読む。オン / オフは SESSION の節に従い、別のスイッチは足さない。記号・目盛りの数はキーにしない。
  - `--json` の各セッションに、棒の元の値を足す（`activity` の `tickSeconds` と `ticks`。値は busy・idle・none）。記録のままの値で、最後の目盛りを status で上書きしない。`harness sessions` の JSON は変えない。
  - 行の読みは、JSON の最上位の member の区切りだけを見る走査（`members`）で行い、読む欄は `type`・`subtype`・`timestamp`・`durationMs`・`payload` の `type` に限る。返答や道具の出力を持つ行の中身は組まずに飛ばす。`serde` の derive を足さないのは、依存を足すのは標準ライブラリと既存の依存に無いものだけという形を保つため（→ [Rust の依存は serde_json と regex だけを足す](#rust-の依存は-serde_json-と-regex-だけを足す)）。
- 理由と却下した案: 却下した案は次のとおり。
  - watcher が毎秒の status を積んで履歴にする: 起動した直後と `--once` で空になり、再起動すると消える。
  - 履歴を新しいファイルに残す: `watch --once` と `sessions` はファイルを書かない（判定表の中心の主張）。
  - 履歴を `AgentSessionRow` に入れる: 上の理由。
  - 行の timestamp だけで埋める、または `turn_duration` だけで埋める: 前者は長い道具の実行を取りこぼし、後者は中断したターンを取りこぼす（上の実測）。
  - 記録の末尾だけを読む: 数時間の棒に足りない。
  - 履歴の目盛りに waiting を持たせる: 記録に印が無く、推測になる。
- 見直す条件: 履歴に waiting を出す形（watcher が status を観察して蓄積する。起動した後の分だけが埋まる）は、この決定では扱っていない。記録に承認待ちを示す行が現れたとき、またはユーザが履歴の waiting を求めたときに見直す。目盛りの記号や数をキーにする要望が出たときは、1 目盛りの長さの 1 つで足りるかを見直す。
- 確認していないこと: Codex で承認を待つ間に `event_msg` が出るか（このマシンの rollout では見分けられなかった）。`task_started` から続く、終わっていないターンを持ったまま死んだプロセスの記録は、生きているセッションの記録だけを読むので、棒に出ない。

# watch はマシンの資源とセッションごとの CPU・メモリの使用量を出す

- 症状: `harness watch` はセッション・quota・CLI のバージョン・status・ssh-agent を出すが、マシンの CPU・メモリと、セッションごとの使用量を出さなかった。このマシンでは Claude Code のセッションが 10 本以上同時に動き、各セッションの下で `cargo`・`rustc`・テスト・dev サーバなどの子プロセスが走る。どのセッションが多く使っているかは、`top` を別に開いて pid をセッションの行に引き当てないと分からなかった。
  - 測った条件: Linux（WSL2）・32 コア・47 GiB・tmux 3.4・2026-11-08、`ps -A` が 228〜234 プロセスを返す状態で、生きているセッションは 13 本。`harness watch --once --json` の各セッションは、エージェントと子孫を合わせて 1〜22 プロセスを持った（最大のものが 1.4 GB を常駐）。
  - 読む費用（release build・同じ状態・6 回の観察）: セッションの読み手が毎回走らせる `ps -A` が 21.0〜21.4 ミリ秒。そのプロセスの木から、セッション 13 本の下のプロセスだけを `/proc/<pid>/stat` で読み、`/proc/stat`・`/proc/meminfo`・`/proc/loadavg` を読む合計が 0.56〜0.86 ミリ秒。`harness watch --once --json` の全体は、`resources = false` の clone で 1.40〜1.58 秒（5 回。中央値 1.48 秒）、既定（on）で 1.87〜2.50 秒（5 回。中央値 1.97 秒。2.50 秒の 1 回は、マシンの負荷が高いときの外れ値）。差は中央値で約 0.5 秒で、2 回目の観察の前に空ける 0.5 秒の定数にほぼ等しい（release build・同じ状態・隔離しない実際のセッション 13 本を読む）。
  - `ps -o pcpu` は起動からの平均で、いまの使用量ではない（procps の定義: 使った CPU 時間 / 経過時間）。いまの使用量は `/proc/<pid>/stat` の時間の、2 回の観察の差から取る。
  - 標本の間に終わる子の取りこぼし。ルートのシェルが、`sh -c` の busy な子を次々に起動して回収する形（`cargo` の下の `rustc` と同じ形）を 8 回の 1 秒の窓で測った（2026-11-08）。生きているプロセスの `utime + stime` の差だけでは 0〜1%、回収した子の `cutime + cstime` を足した差では 98〜102% だった（子は 1 コアを使っている）。
- 決定（出どころは Worker の設計、Organizer の了承、2026-11-08）:
  - 節。`Section::Resources` を足し、`WatchPanel` の `resources` に持つ（マシンの使用量と、pid を鍵にしたセッションごとの使用量）。`AgentSessionRow` の欄にはしない: 行は等価でイベントを作るので、観察のたびに変わる値を入れるとイベントがあふれる（→ [watch の活動の棒は会話の記録から組み、目盛りは busy・idle・無しの 3 つにして、待ちは右端だけが言う](#watch-の活動の棒は会話の記録から組み目盛りは-busyidle無しの-3-つにして待ちは右端だけが言う)の「棒は行に入れず、行の脇の表に持つ」と同じ立場）。端末でない出力が新しい panel を出す条件（`panel_key`）には入れない: 毎回変わるため。
  - 読み方。セッションの読み手が、行を作った後、毎回持つ `ps` の表（pid・ppid）から各セッションの木を作り、その木のプロセスの `/proc/<pid>/stat` だけを読む。マシン上の全プロセスは走査しない。読み手は増やさず、間隔は `--sample`（既定 1 秒）と同じ。純粋な集計は `crates/agents-harness/src/watch/core/sessions/resources.rs`、`/proc` を読むのは `crates/agents-harness/src/watch/io/sessions/resources.rs`。読みは、画面の loop でなく、セッションの読み手の thread で走る。
  - 帰属。セッションの使用量は、そのセッションのプロセスと、その下の全プロセス。入れ子のセッション（エージェントが起動したエージェント）は自分の根で、外側のセッションの木から外す（二重に数えない）。どのセッションの下にもないプロセスは、マシン全体の合計にだけ数える。読めなかったプロセス（終わった・他のユーザのもの）は外し、読めた数を `processes` に出す。
  - CPU。木のプロセスの `utime + stime + cutime + cstime`（clock tick）の合計の、2 回の観察の間の差を、観察の間の時間で割る。単位は 100% が 1 コア（`top` と同じ）。`cutime` と `cstime` を足すのは、回収した子が使った分を親の合計に入れ、標本の間に終わった子を落とさないため（上の実測）。tick の単位とページの大きさは `sysconf` から取る。観察の間の時間は、`/proc` を読むときに単調な時計（`Instant`）で測る（セッションの読み手が取る壁時計の時刻は、会話の記録を読む前のもので、最初の読みが数百ミリ秒かかると、差を割る時間がずれる）。最初の観察と、根の `starttime` が前と違う（pid が再利用された）観察と、根を読めない観察は、CPU を持たない（`-`、JSON は null）。合計が減った（時間ごと木を出た子孫がある）ときは 0 とし、負にしない。
  - マシンの CPU は `/proc/stat` の `cpu` 行の差（idle と iowait を busy に数えない）で、全コアに対する割合。コアの数を添える。負荷は `/proc/loadavg`、メモリは `/proc/meminfo` の `MemTotal` と `MemAvailable`（プログラムが持つ量は、全体から `MemAvailable` を引いたもの。page cache は数えない）。ディスクは、この時点では出さなかった（セッションの木に帰属できず、依頼の本題でもないため）。後で足した（→ [watch はマシンのディスクの空きを MACHINE の行の末尾に出す](#watch-はマシンのディスクの空きを-machine-の行の末尾に出す)）。WSL2 では、これらは仮想マシンの値。
  - メモリ。木のプロセスの常駐メモリ（`stat` の `rss` × ページの大きさ）の合計。共有しているページを、それを map するプロセスごとに数えるので、合計は上限になる。
  - 見せ方。マシンの 1 行（`MACHINE`）を SSH の行の下に置く。CPU は全コアに対する割合と、コアで言った数（32 コアのうち 11.8）、負荷平均、メモリ。CPU かメモリが 90% 以上で黄。セッションごとの値は、セッションの表に `CPU` と `MEM` の 2 つの桁を足す（行は増やさない）。1 コア以上（100% 以上）か 2 GiB 以上を使うセッションの、その桁を黄にする。色は例外だけに付ける。資源を読んでいないとき（設定で off か `/proc` が無い）は、1 行も 2 つの桁も描かない。`--json` は `resources`（`machine` と、pid を鍵にした `sessions`。CPU は小数 1 桁）を出す。
  - 設定。`[watch] resources`（真偽値、既定 true）の 1 つ。間隔は別のキーにしない。しきい値（90%・100%・2 GiB）はキーにしない。
  - `--once`。差を出すため 0.5 秒空けて 2 回読み、2 回目の観察を出す（`--once` が約 0.5 秒伸びる）。`resources = false` のときは、空けずに 1 回だけ。
  - `/proc` の無い OS（macOS）。読まず、節も桁も描かない（`resources` は null）。限界として記録する。`ps` の `%cpu` と `rss` を使う代替は、このマシンで確かめられないので入れない。
  - Codex。端末（`codex`）のプロセスの木だけを数える。Codex は `CODEX_HOME` ごとに 1 つの `codex app-server` の daemon を持ち、ツールのコマンドはその daemon の下で動く（→ [Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ)）。daemon の親は、最初にそれを起動した端末で、その端末が終わると daemon は孤児を引き取るプロセス（ユーザの実際の daemon では ppid が 1407 で、端末ではなかった）の子になる。このため、帰属は次の限界を持つ。
    - daemon を起動した端末が生きている間は、その端末のセッションに、daemon 自身の CPU と、同じ `CODEX_HOME` を使う他の端末のコマンドの分も数えられる。
    - その端末が終わった後は、Codex のコマンドはどのセッションの木にも入らず、マシン全体の合計にだけ数えられる。
    - したがって、Codex のセッションの CPU が 0% でも、そのセッションがコマンドを走らせていないとは限らない。
    - 測定（隔離した `CODEX_HOME`、codex-cli 0.167.0、2026-11-08 19:22）: 端末が daemon を起動した状態で、`timeout` → `sh` → `codex-linux-sandbox` → `bwrap` → `codex` → `codex`（daemon）→ 端末 `codex` の親子の鎖で busy ループが動き、`watch --once --json` の Codex の行は、daemon と sandbox の子を含む 17 プロセスと 200.1% を出した。この時点で busy ループは、続けて頼んだ分も含め 2 本まで走っていた可能性があり、値の大きさは確かめていない。確かめたのは、この鎖と、プロセスが端末の行に入ること。
- 理由と却下した案:
  - `ps -o pcpu` を使う: 起動からの平均で、いま動いているセッションを見分けられない。
  - 生きているプロセスの `utime + stime` の差だけを足す: 標本の間に終わる子（`rustc`・テスト）を落とす（上の実測。0〜1% と 98〜102%）。
  - 専用の読み手で `/proc` の全プロセスを走査する: 228〜234 ファイルを毎回読み、親子の木をもう一度作る。セッションの読み手が `ps` の木を持っているので、その下だけ読めば 13 セッション・約 70 プロセスで済む（0.56〜0.86 ミリ秒）。
  - 使用量を `AgentSessionRow` の欄にする: 上の理由（イベントがあふれる）。
  - 使用量の多い順にセッションを並べ替える: 並び（busy が先）は、カーソルの位置と `restart` の対象を決めるので、観察のたびに変わる値で並べ替えると行が動く。多いものは色で見分ける。
  - メモリを PSS（`smaps_rollup`）で数える: 共有を正しく割るが、プロセスごとに大きいファイルを読み、他のユーザのプロセスは読めない。毎秒の観察には重い。
  - 別のスイッチ（間隔・しきい値）をキーにする: キーを増やす理由になる要望がまだない。
- 見直す条件: macOS で使いたい要望が出たとき（`ps` の `%cpu` と `rss` で代替できるかを、実機で測って決める）。セッションの並べ替えや、しきい値を変えたい要望が出たとき。セッションが 100 本を超えるなど、読みの費用が見えるようになったとき。
- 確認していないこと:
  - macOS（`/proc` が無いので何も出さない動きは、判定表で確かめた。実機は無い）。
  - Codex の端末が 2 つ以上同じ `CODEX_HOME` を使うとき、と、daemon を起動した端末が終わった後の帰属。どちらも、上の ppid の観察と、daemon が端末より長く生きるという既存の決定から導いたもので、この機能では測っていない。
  - 実物の `cargo build`。同じ形（親が、短命な子を次々に起動して回収する）をシェルで測った。
  - コンテナの cgroup の制限（メモリの上限）。`MemAvailable` はホストの値で、cgroup の上限は見ない。
  - 子孫が木を出て daemon になった場合（親が終わって ppid が 1 になる）。そのプロセスは数えず、`cutime` もその親には入らないので、使用量は落ちる。
- 判定表の確認: `crates/agents-harness/src/watch/core/sessions/resources.rs` の純粋な集計を 3 か所変えると、それぞれ 1 件の試験が落ちる（回収した子の `cutime`・`cstime` を `stat` の読みから外す → `stat` の行の試験、入れ子のセッションを外側にも数える → 入れ子の試験、再利用された根を見分けない → CPU の差の試験）。変えて確かめたのはこの 3 か所で、ほかは確かめていない。
- 実物の測定（隔離した環境、Claude Code 2.1.319・`--model haiku`、2026-11-08）: 隔離した Claude を 2 本（`work` と `work2`）起動し、隔離した環境で `harness watch` を起動した。`work` に `sh burn.sh`（45 秒の間、busy ループを 1 本と、短命な busy の子を次々に起動するループを 1 本走らせる）を Bash ツールで走らせ、19:15:34〜19:16:19 に走った。19:16:01 の dashboard は `work` を STATUS busy・CPU 202%・MEM 253M、`work2` を idle・0%・225M と出した。同じ時刻の `watch --once --json` は `work` が 203.7%（7 プロセス・266 MB）、`work2` が 0%。終わった後の 19:17:46 は `work` が 0%・253M に戻った。ユーザの設定の hash は前後で同じで、測定のディレクトリの行は `~/.claude.json` などに増えず、ログインは有効のまま。
- 追記（2026-12-30。configuration.md の文書の書き直しで移した）:
  - 読みの費用の実測 — セッション 13 本・約 70 プロセスで 1 回 0.6〜0.9 ミリ秒で、`ps` の 21 ミリ秒より小さい。止める必要があるのは、`/proc` を
    読むこと自体でなく、画面の桁を使いたくない場合に限る。

# watch が起動するサーバとコマンドは、いま clone の設定から mise が解決する環境で起動し、解決できなかったこととバージョンの差はイベントログに出す

- 症状（実測）: `harness watch` が起動するサーバとコマンドは、watch のプロセスの環境変数（PATH を含む）をそのまま受け継いだ。シェルの `mise activate` は `installs/<道具>/<バージョン>/bin` を PATH に入れ、watch はそれを起動したときのまま持つ。clone の mise の設定で道具のバージョンを変えても、その後に watch が起動・再起動したサーバは変える前のバージョンで動き、画面にも `watch.jsonl` にも出なかった。
  - 依頼元（Node の clone）の実測（harness 2.14.1・WSL）。watch を 2026-10-19 に `mise activate` をする zsh から起動した（PATH に `node/lts/bin`、当時の設定は `node = "lts"` で 24.22.1）。2026-10-22 に設定を `node = "26"` に変え、watch が detached のサーバを再起動した。再起動したサーバの `/proc/<pid>/environ` の PATH は `node/lts/bin` のままで、`node --version` は v24.22.1。build と deploy も 3 回とも Node 24 で動いた。mise の shims を通す cron と各 clone では v26.12.1 に解決された。
  - このマシンでの再現（main 8418569・target/debug/harness・2026-10-23）。仮のリポジトリの `.config/mise.toml` を `node = "24.22.1"` にして、`tmux -L` の別のサーバの `mise activate zsh` の zsh から watch を起動した。設定を `node = "26.12.1"` に変えて dashboard で restart しても、npm script のサーバは PATH も実行ファイルも log も 24.22.1 のままだった。
  - 直した後（同じ手順・同じマシン・mise 2026.10.17）。設定を変えて dashboard で restart すると、npm script のサーバ（pid 3077391）も detached のサーバ（pid 3086976）も、PATH の `installs/node/` は `26.12.1/bin` だけ、実行ファイルは `node/26.12.1/bin/node`、log は `node v26.12.1`。`watch.jsonl` に `node 24.22.1 → 26.12.1` の差の行が出た。
  - `mise env -J` の測定（mise 2026.10.17）。受け継いだ PATH にある別のバージョンのディレクトリ（`installs/node/24.22.1/bin`・`installs/node/lts/bin`）を外し、設定のバージョンを足す。`__MISE_*` の変数を持つ環境でも、持たない環境（`env -i`）でも同じ。未信頼の設定でも終了コード 0 で、設定のバージョンが入った。`node = "lts"`・`"latest"`・`"26"` は、network を外した環境（`unshare -rn`）でも同じ出力が 0.09〜0.17 秒で返った。宣言したが入っていないバージョン（`node = "99.0.0"`）は、終了コード 0 で stderr に `mise WARN  missing: node@99.0.0` を書き、PATH からは古い node のディレクトリが外れ、新しいものも入らない。このとき PATH に残る mise の shims の `node` は、起動のたびに入れようとして 404 で失敗した。
- 決定:
  - サーバ（npm script・detached・コマンド）と、watch が起動するコマンド（build・pre_start・install・afterPull）は、起動のたびに、その clone のルートで `mise env -J` を回し、返った変数を、受け継いだ環境の上に重ねて起動する（`env_clear` はしない）。実装は `crates/agents-harness/src/mise_env.rs` の 1 か所で、3 つの起動の箇所はそれぞれ 1 回呼ぶ。`crates/agents-harness/src/process.rs` と `crates/agents-harness/src/process/` には置かない（ハーネスが起動する検査の runner と共有していて、下の線引きが別のため）。
  - 線引き。ハーネスが起動する検査（linter とその呼び先）は、mise の shims を PATH に足さず、リポジトリの設定で検査の環境を変えない（→ [呼び先の道具も宣言したバージョンにする](../../src/agents_harness/docs/languages.md#linter-が呼ぶツールのバージョン)）。watch が起動するサーバとコマンドは派生リポジトリ自身のプロセスで、そのリポジトリの mise の設定が効くのが正しい向きなので、設定から解決した環境を重ねる。どちらも shims は足さない（mise が返す PATH の実体のディレクトリだけを使う）。
  - 環境の値は、画面にも `watch.jsonl` にも出さない（mise の `[env]` は token などを返しうる）。出すのは、次の 3 つだけ。
    - `installs/<道具>/<バージョン>` の差。受け継いだ PATH と重ねた PATH を比べ、別名（`lts`・`26`）は symlink の先に直して比べる。差が無ければ出さない（`node 24.22.1 → 26.12.1`）。
    - mise が stderr に書いた行。
    - 解決できなかったときの理由の 1 行。
  - 時間の上限は 10 秒で、`tool_versions` の `--version` の読みと同じ。過ぎたとき、`mise env` が失敗したとき、出力が JSON の object でないときは、起動を止めず、受け継いだ環境で起動し、解決しなかったことと理由を警告として出す。サーバを止める判断は、設定の誤りと、一時的な mise の不調を区別できないので、しない。
  - 宣言したが入っていない道具（mise が `missing: <道具>@<バージョン>` を書いたもの）は、受け継いだ PATH の、その道具のディレクトリを前に戻して起動し、警告に出す。戻さないと PATH に残る shims が、起動のたびに入れようとして失敗する。設定から外れただけの道具（mise が何も言わないもの）は戻さない。求められているのは設定のほうで、差の行が「→ なし」と言う。
  - mise が PATH に無いマシンは、何も変えず、何も出さない。clone に mise の設定が無いときは、特別扱いせず、`mise env` が返すもの（グローバルの設定）を重ねる。対話のシェルで `mise activate` した同じ場所と同じ環境になる。これは、これまでの動き（watch を起動したシェルの環境）からの変更で、docs/dashboard.md の「dev サーバ」に書く。
  - 引き継いだ detached のサーバは、起動した前の watch の環境のまま引き継ぎ、引き継いだときに「環境は、起動した watch のもの。restart すると、いまの mise の設定から解決し直す」を出す（mise が PATH に在るときだけ）。`/proc/<pid>/environ` を読んで食い違いを調べる形は採らない。
- 理由と却下した案: サーバの環境を、watch を起動したシェルでなく、いまの設定で決めるのが、依頼元の望む動きで、`mise env` の PATH が別のバージョンのディレクトリを外すので、古いバージョンが前に残らない。却下した案は次のとおり。
  - 差を知らせるだけで、環境は変えない: 依頼元が望む動きの 2 つのうち、できる側（環境を解決する）を採ったため。
  - `mise exec -- <コマンド>` で包む: 起動する argv が変わり、pid の追跡・停止・引き継ぎ（pid と起動時刻で照合する）の前提が変わる。環境だけを重ねれば、argv は変わらない。
  - mise の shims を PATH に足す: 検査の決定と同じ理由（実体のディレクトリだけにする）と、shims が呼び出しごとに設定を読んで入れようとするため。
  - 引き継いだ detached のサーバを、環境が違うので止めて起動し直す: 動いているサーバを、ユーザが頼まずに止めることになる。
  - 解決できないときにサーバを止める: 上の理由。
- 見直す条件: mise が `missing:` の行の形を変えたとき（名指さない行は何も戻さない側に倒れ、差の行が「→ なし」と言う）。引き継いだ detached のサーバの食い違いを、起動の都度でなく常に出す要望が出たとき。
- 確認していないこと: macOS の mise。`mise env -J` の出力と `missing:` の行は Linux でだけ測った。
- 出どころ: 2026-10-23。依頼元の報告を受けた Organizer の依頼（形は Worker が決める）と、Worker の決定。線引き（languages の決定とは食い違わない）は Organizer が同意した。

# ファイルは 1 つの意味空間だけを持ち、意味空間が 2 つ以上で読み通せない大きさのときだけ親と子に分ける

- 症状（実測）: crate の module の縮尺では意味空間で分けているが（docs/package.md の「src/ の中の割り当て」）、ファイルとディレクトリの縮尺には
  いつ・どう分けるかの規則が無く、ファイルを分けるたびに形をその場で決めていた。2026-10-25 の main、`crates/agents-harness/src/` の下の 315 ファイルで測った。
  数は、テストの mod（`#[cfg(test)]` の次の行が mod のもの）より前の、空白と `//` で始まる行を除いた行。
  - 大きさ: 目安を超えるファイルが 74、400 行を超えるファイルが 47。
  - 再輸出: `pub use`・`pub(crate) use`・`pub(super) use` の行が 63。多いのは `crates/agents-harness/src/agents/doctor/c/mod.rs` の 21 行、
    `crates/agents-harness/src/agents/doctor/t/mod.rs` の 13 行、`crates/agents-harness/src/agents/doctor/mod.rs` の 10 行で、doctor の mod.rs を分けたときに、
    呼ぶ側を書き換えずに済ませるために残した形である。
  - 分け方の決め方: doctor の mod.rs・init・guard_cases を分けたときに、親に残すもの・子の名前・単体テストの置き場を、それぞれの作業の中で決めていた。
    共通の規則を名指す文書は無かった。
- 決定: 次の規則を、docs/architecture.md の「ファイルとディレクトリは意味空間で分ける（階層的抽象化）」に書く。出どころは別のリポジトリの規則（そのリポジトリの開発の文書の「階層的抽象化」と、その決定の記録）である。
  - 原則は 1 ファイル 1 意味空間。合図は、意味空間が 2 つ以上あり、かつ 1 度に読み通せない大きさのときだけ分けること。形は `<名前>` と `<名前>/<意味空間>` で、
    親は説明と共通部品だけを持ち、再輸出だけの入口は作らない。上限は、1 関数または 1 型ごとに 1 ファイルまでは分けないこと。
  - 大きさの目安の値の正本は下位コマンド `size` の既定（`crates/agents-harness/src/config/defaults.rs` の `[size]`。このリポジトリの値は
    `.config/agent-harness.toml`）で、Rust の数え方の正本は `crates/agents-harness/src/size/rust/count.rs`。この記録は値を持たず、そこを指す
    （値を 2 か所に持たないため）。数え方の考え方は、単体テストを数えないこと。
  - 大きさを機械で止める工程は、目安を超えるファイルの分割が済んだ後に、別の作業で足した。分けないと決めたファイルは、理由つきの除外の表
    （設定 `[size.exempt]`。このリポジトリでは `.config/agent-harness.toml`）で通す。理由は「ファイルが意味空間を 1 つだけ持つ」ことに限り、理由の無い行は工程が止める。
    表の行は、ファイルが目安を超えていない・無い・数えない（テストだけ）、のどれかになったら工程が止める（→ docs/decisions/checks.md#コードの大きさの検査は言語に依らない下位コマンド-size-にし限度は-size-の節に置く）。
  - 数え方の直し: 工程を足す前の数え方は、`#[cfg(test)]` の次の行が `mod` のもの（外のファイルを読む宣言 `mod x;` を含む）より前を数えていた。宣言の後ろの本体まで
    落とすので、`crates/agents-harness/src/i18n/mod.rs` のように宣言が先頭近くにあるファイルが、本来より小さく数えられた。直した数え方は、本体を持つ mod（`mod x {`。`pub` などの公開範囲の語は問わない）から後を
    数えず、外のファイルの宣言（`mod x;`）の 2 行は飛ばして数え続ける。値は変えない。
  - テストだけのファイル（`#[cfg(test)]` を付けた `mod x;` が指すファイルと、その下のディレクトリ）は数えない。
  - Rust への読み替えは docs/development.md に書く。別のリポジトリの規則のうち、親が子を組み立てるときは共有する部品を子へ置き、子から親を参照させない、は採らない。
  - 規則の正本はこのリポジトリの開発の文書だけに置き、派生リポジトリへ届けるハーネスの文書（src/agents_harness/docs/）には入れない。
  - module の縮尺の決まり（docs/architecture.md の「crate の module の配置」）は変えない。既にある再輸出は、そのファイルを分けるときに消し、この決定では一斉に直さない。
- 理由と却下した案: 一般には stratified design（SICP の階層的抽象化）と呼ぶ考えで、原則は凝集度（Common Closure Principle）、合図は Parnas の情報隠蔽、形は Ousterhout の deep module、
  上限は Ousterhout の classitis に当たる。ファイルが 2 種類以上を抱えると、似た処理の重複が 1 度に目に入らず、それぞれが中途半端な量のまま育つ。
  - 合図を 2 つそろえる: 行数だけを見ると、意味空間が 1 つの長いファイル（判定表など）まで分けることになる。意味空間の数だけを見ると、小さいファイルまで分けることになる。どちらも読みやすさが下がる。
  - 1 ファイル 1 関数（却下）: ファイルの数だけが増え、隠す量は増えないので、抽象度が上がらない（classitis）。
  - 「誰が呼ぶか」で分ける（却下）: 呼ぶ側は後から変わるので、置き場が揺れる。読みにくさの原因は、呼ぶ側ではなく、何種類が同居しているかである。
  - 値: 別のリポジトリは 200 行である。このリポジトリの値は、ユーザの決定（値は工程が持つ）。同じ測り方で、200 行を超えるファイルは 126、目安を超えるファイルは 74、400 行を超えるファイルは 47（2026-10-25）。
  - 子から親を参照させない規則を採らない: 別のリポジトリがこの規則を置いた理由は、ESM の循環参照が、子のトップレベルで親の値を読んだときだけ実行時に壊れ、型の検査にも lint にも出ないことだった。
    Rust の module の相互参照は compile 時に解決され、実行時にだけ壊れる形が無いので、この理由が当たらない。子が親の共通部品を `super::` で読む形は Rust の通常の書き方でもある。
    この不採用は、決定「module の循環は共有部品を葉の置き場へ出して解く」とは食い違わない。あちらは、別の意味空間の module 同士（delivery と agents の template など）の循環を 1 方向にする決定で、
    こちらは、1 つのまとまりの中の親と子の参照を許す決定である。
  - 大きさを止める工程を今足す（却下）: 74 のファイルが超えている状態で足すと、触るファイルのたびに commit が止まる。除外の表が先にでき、除外を広げる口になる。分割が済んでから足す。
  - 出どころのリポジトリの名前と ADR の番号を書かない: 検査 origin は、輸出元のリポジトリの名前が追跡するファイルに戻っていないかを見て、書くと commit を止める。検査 foreign-adr は、リポジトリ名の付かない ADR の番号を「このリポジトリに無い」として止める。リポジトリ名を付ける形（「外部の ADR はリポジトリ名を付けて書く」）は origin に止められて書けないので、名前も番号も書かず、「別のリポジトリ」と書く。この決定は、外部の ADR の書き方の決まりから外れる。出どころを辿る手がかりは、ユーザの指示の日付（下の出どころ）と、別のリポジトリに同名の節があることだけである。
  - 規則を届けるハーネスの文書（src/agents_harness/docs/）に置く（却下）: この規則はハーネスの crate の構造に当たり、派生リポジトリのコードには当たらない。
- 出どころ: 2026-10-25。置き場・目安の値・機械の工程の時期・進め方はユーザの決定。Rust への読み替え（子から親を参照させない規則を採らないことを含む）は Organizer の判断。工程を足したときの数え方の直し（外のファイルの宣言を飛ばして数え続けること）は、数え方を単体テストを数えない意図に合わせる Organizer の判断で、値は変えていない。

# 統合テストは、テスト対象が 2 つ以上のときだけ対象ごとのファイルに分ける

- 症状（実測）: 統合テスト（`crates/agents-harness/tests/`）の 92 ファイル、計 46947 行で測った（2026-10-26 の main、行数は空白・コメントを含む全行）。
  - 大きさ: 300 行を超えるファイルが 48、1000 行を超えるファイルが 11（最大は `crates/agents-harness/tests/restart.rs` の 2642 行、次いで `crates/agents-harness/tests/agents_sync.rs`・`crates/agents-harness/tests/doc_docs.rs`・`crates/agents-harness/tests/bootstrap.rs`・`crates/agents-harness/tests/agents_init.rs`・`crates/agents-harness/tests/watch.rs`）。
  - 1 つのファイルが複数の対象を抱えている: `crates/agents-harness/tests/hook_advisory.rs` は止めない側の 6 つの hook（post-format・session-stop・session-start ほか）を並べ、
    `crates/agents-harness/tests/watch.rs` は `watch` と `sessions` の 2 つの下位コマンドを並べている。どちらも、節の見出しとコメントで対象を読み分けている。
  - 既に分けた見本: `crates/agents-harness/tests/doctor.rs` は項目か項目の群ごとに 33 のファイルへ分けている。このときも、規則は無く、その場で決めた。
- 決定: 「ファイルとディレクトリは意味空間で分ける（階層的抽象化）」の節に、統合テストの分け方を足す（docs/architecture.md）。
  - 合図は、大きさでなくテスト対象の数にする。テスト対象が 1 つなら長くても分けず、2 つ以上なら大きさに関わらず対象ごとに分ける。
  - テスト対象は、テスト関数が確認する src/ の単位。下位コマンド（hook の下位コマンドを含む）はその下位コマンド 1 つ、点検の項目はその項目を実装する src/ の 1 ファイル
    （1 ファイルに入っている項目の組は 1 つの対象）。数える単位はテスト関数で、1 つの関数は分けない。
    1 つの場面で 2 つ以上の対象を一緒に確認する関数は、その組を 1 つの対象とし、対象ごとに割らない。一時 clone を組む補助のような道具は対象に数えない。
  - 形は `crates/agents-harness/tests/doctor.rs` と同じ。親のパスは残し、子を `tests/<名前>/<対象>.rs` に置いて `#[path = "<名前>"] mod cases { … }` で読む。
    実行ファイルは親のファイルだけから作るので、数・リンクの時間・`cargo test --test <名前>` は変わらず、テストの完全な名前の頭に module の道が付くだけである。
  - 道具だけのファイル（`tests/common/` など、テスト関数を持たないもの）には、この手順を当てない。
- 理由と却下した案: ユーザは、分ける線を「テスト対象のファイルが一つであれば分けなくていい。テスト対象が二つ以上を対象にしてる場合はそこで分割」と決めた。src/ の
  規則（意味空間が 2 つ以上あり、かつ読み通せない大きさ）と違い、大きさを合図に使わないのは、テストの大きさが判定表の行の数で決まり、対象の数とは別に増えるため。
  行の数で分けると、1 つの対象の判定表（落ちる例と落ちない例の対）を途中で切ることになる。
  - 下位コマンドの中の src/ のファイルまで降りて数える（却下）: たとえば `harness docs` の指摘は paths・code・links・adr などの別のファイルが出すが、判定表は 1 つの下位コマンドの出力を
    1 つの clone から回して見る。ファイルまで降りると、1 つの関数が複数のファイルを通す場面が増え、対象の数が判断になる。下位コマンドを単位にすれば、数えるのに src/ を読まずに済む。
    この結果、1 つの下位コマンドだけを確認する長いファイル（`crates/agents-harness/tests/doc_docs.rs`・`crates/agents-harness/tests/restart.rs` など）は分けない。
  - 対象を src/ の module（ディレクトリ）の単位で数える（却下）: `src/hooks/` は 1 つの module だが、hook の下位コマンドは別の理由で変わる。module で数えると `crates/agents-harness/tests/hook_advisory.rs` が 1 つの対象になり、分けられない。
  - 場面を共有する関数を対象ごとに割る（却下）: 共有の clone で複数の項目を回す関数を割ると、場面と assert の値が変わる。組を 1 つの対象にする。
  - テスト関数も分ける（却下）: 1 つの関数を対象ごとに切ると、確認する中身が変わる。関数の単位で止めるのは、規則の上限（1 関数・1 型ごとに 1 ファイルまでは分けない）と同じ考えである。
  - 分けた子を別の実行ファイルにする（却下）: tests/ の直下に置くと実行ファイルが増え、リンクの時間が増える。`crates/agents-harness/tests/doctor.rs` の形なら、実行ファイルは増えない。
  - 道具だけのファイルを対象の数で分ける（却下）: 道具にはテスト対象が無い。分けるなら、src/ と同じ意味空間の見方（別の理由で変わるか）で決める。
- 出どころ: 2026-10-26。ユーザの決定「テスト対象のファイルが一つであれば分けなくていい。テスト対象が二つ以上を対象にしてる場合はそこで分割」。テスト対象の定義（下位コマンドと点検の項目を単位にし、
  場面を共有する組は 1 つの対象にする）は Organizer の決定。`crates/agents-harness/tests/doctor.rs` の形を使うことと、テスト関数を数える単位にすることは、Organizer の指示を受けた Worker の判断。

# 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める

- 症状（実測）: 2026-10-26、v2.18.0 の実行ファイルで、読むだけの下位コマンド 24 本に `--bogus-flag` を渡すと、doctor・lint・ts-syntax・exports・cycles・mocks・
  deps・docs・markup・terms・claims・drift・tmp-owners の 13 本は、フラグを黙って無視し、フラグが無いときと同じ動きで終了コード 0 で終わった（docs・terms・claims・drift は
  出力のバイト列も同じ）。`doctor --jsno` は JSON でない人向けの出力を出し、`terms --stagd` は staged の .md でなく全部の文書を見て「44 docs, 0 problems」を出した。
  残りの 11 本は使い方の誤りで止まり、終了コードは 1 と 2 に分かれていた。
- 決定: 13 本は、`-` で始まり、その下位コマンドが読まない引数を、何も実行せず何も書かずに止める。終了コードは 2。標準エラーに、知らない引数と使い方の見方
  （`harness <下位コマンド> --help`）を表示の言語で 1 行出す。`-` で始まらない引数（パスなど）の扱いは、この決定では変えない（後の決定で変えた → 余分な引数と、読み取れない指定ファイルは、通したことにしない）。値を取るフラグの値は、`-` で始まっていても
  （`--top -5` など）フラグとは読まない。読むフラグの一覧は下位コマンドごとに、引数を読む場所の隣に置く（TypeScript の 4 本は `crates/agents-harness/src/node_checks/flags.rs` の `accepted` で、
  `src/agents_harness/_lib/options.ts` が読むフラグとの一致を単体テストが見る）。`[node.commands]` に登録したコマンドはユーザのものなので、引数を見ずにそのまま渡す。
  この決定の時点では、使い方の誤りの終了コードを、ほかの下位コマンドへそろえる変更はしなかった。そろえたのは後の決定
  （→ 使い方の誤りの終了コードは 2 にそろえる）。
- 理由と却下した案: 13 本のうち doctor（`--with-ai` の誤り。→ docs/decisions/doctor.md）と terms（引数と `--staged` の併用。→ docs/decisions/docs-checks.md）は、すでに 2 で止める決まりがある。
  残りの 11 本は 1 を「指摘がある」の意味で返すので、知らないフラグを 1 にすると指摘と区別できない。同じ読むだけの size・guard-cases・sessions・release-check も 2 で止める。
  1 は指摘、2 は使い方の誤り、と分ける。却下した案: 下位コマンドの表（`crates/agents-harness/src/cli.rs`）に受けるフラグを持たせて一括で止める形（フラグを読む場所と一覧が離れ、片方にだけ足したフラグが
  黙って止まる。読む場所の隣に置けば、足すときに一緒に目に入る）。知らないフラグを警告だけで通す形（打ち間違いを、意図した形で回っていないと気付けない症状が残る）。
- 出どころ: 2026-10-26。ユーザの決定（Release してから 10 回目の調査）による調査を受けた Organizer の判断（終了コードは 2 にそろえる）。

# watch が ssh の鍵を足すかの質問は設定で選び、既定は尋ねず、尋ねるときは画面の loop から 1 度だけ尋ねる

- 症状（実測）: `harness watch` は、起動時に 1 度だけ、ssh-agent へ鍵を足すかを尋ねていた（`ssh-add` に端末を渡す）。尋ねるのは、標準入力が端末で、`[watch]` の `ssh_agent` が on で、
  `ssh-add -l` が agent に届いて鍵が 0 本（終了コード 1）だったときだけで、起動時に agent に届かない（終了コード 2）と尋ねず、その後に agent が起動しても尋ねなかった。
  尋ねる処理とその条件は、コードのコメントにしか書かれていなかった。2026-10-27、PC の再起動の後、固定した v2.16.0 の `harness watch` は、tmux のサーバ（00:10:43）の後、
  systemd のユーザの ssh-agent.service（00:11:02）より前の 00:10:46 に起動した。起動時は `SSH_AUTH_SOCK` のソケットがまだ無く、`ssh-add -l` は
  `Error connecting to agent: No such file or directory` で終了コード 2 になった。watch は尋ねず、ユーザが別の端末で `ssh-add` を打つまで、git の fetch と push が
  `Permission denied (publickey)` で失敗し続けた。
- 決定（ユーザの決定、2026-10-27）:
  - 質問をするかは `[watch]` の `ssh_agent_ask` で選ぶ。既定は false で、尋ねない（前は、条件を満たせば必ず尋ねていた）。
  - true にすると、鍵が 0 本と分かったときは、必ず尋ねる。起動時に agent に届かず、後から届いて鍵が 0 本と分かったときも尋ねる。
  - 尋ねるのは 1 回の watch で 1 度まで。端末でないとき（標準入力か標準出力が端末でない）と `--once` は、設定にかかわらず尋ねない。`ssh_agent` が false なら ssh を読まないので、尋ねない。
  - 質問は、画面の loop が ssh の card を受け取ったときに出す。画面から打てる `add` の操作と同じ道（busy の規則・イベントログ・端末の受け渡し）で走らせ、尋ねる前に `Mark::Prompt` の行を出す。
    ほかの操作が動いているときは尋ねず、尋ねたことにも数えない。次の card（1 分に 1 回）で尋ねる。
  - ssh の行の `add`（画面から鍵を足す操作）は、設定にかかわらず残す。
- 前の「起動時に 1 度だけ尋ねる」の理由（コードのコメントにだけあった）: watch はマシンの持ち主が起動するので、その瞬間は端末の前に人が居る。そこで 1 度だけ尋ね、二度と尋ねなければ、
  何時間も放置された画面が、答える人の居ない質問で止まることは無い。断っても失うものは無い（panel は鍵が無いと言い続け、画面からいつでも足せる）。この理由のうち「1 度だけ」は残す。
  「起動の瞬間に尋ねる」は、起動時に agent に届かない場合を取りこぼすので捨てた。
- 理由と却下した案: 既定を false にするのは、ユーザの決定による（尋ねる質問が画面の始まりに入るので、必要なリポジトリだけが選ぶ形にする）。必ず尋ねたいリポジトリは、設定で true にする。
  却下した案: 起動前の質問（起動時の読みで 0 本だったときだけ尋ねる）を残し、loop の質問を足して 2 つの道を持つ形（`asked` の旗を 2 か所が共有し、端末を渡す道も 2 つになって、
  「1 度まで」が崩れやすい。後から届く agent には loop の道が要るので、起動前の道を捨てた）。質問を 2 度以上出す形（答える人の居ない画面を止める危険が戻る。必要になったら、
  決める前に Organizer に相談する）。設定を回数や間隔で持つ形（1 度までと決めたので、値が 1 つしか要らない）。
- ふるまいの変化: 質問が出る時点は、起動前（最初の枠を描く前）から、最初の枠を描いた後で、ssh の読み手の最初の読みが届いたときになった。前は起動前の読みを panel に送らずに捨てていたので、
  端末のとき ssh の行は約 1 分後の 2 回目の読みまで出なかったが、今は最初の読みが panel に載る。
- 出どころ: 2026-10-27。ユーザの決定（既定は尋ねない。別のリポジトリでは必ず尋ねたいので、設定で選べるようにする）。原因の調査は Organizer。

# watch が ssh の鍵を尋ねている間の Ctrl-C は、鍵の追加だけをやめ、watch は止めない

- 症状（実測）: `harness watch` が `ssh-add` に端末を渡して passphrase を尋ねている間に Ctrl-C を押すと、`ssh-add` が取り消されるだけでなく、watch も止まった。質問の文は
  「Ctrl-C でやめる」と案内していた。条件は 2026-10-27・main 338fb195・`target/debug/harness watch`・`[watch]` の `ssh_agent_ask = true`・`tools_auto_update = false`・鍵の無い試しの ssh-agent・
  `tmux -L` の別のサーバ。質問が出た後に C-c を送ると、4 秒後に watch のプロセスは無く、イベントログの取り消しと停止は同じ時刻だった。
- 原因: 端末を `ssh-add` に返している間は cooked mode で、Ctrl-C は SIGINT としてフォアグラウンドのプロセスグループ全体に届く。watch もその 1 つで、SIGINT を停止の合図として
  受ける（`terminal::install_stop_signals`）ので、`ssh-add` と同じ SIGINT で停止の旗が立った。raw mode の間は Ctrl-C がキー（0x03）として届くので、起きなかった。
- 決定:
  - `ssh-add` を走らせている間だけ、SIGINT の handler を「届いたことを記録するだけ」のものに替え、終わったら元に戻す（`terminal::with_interrupt_left_to_child`）。`ssh-add` は
    捕まえている signal が `exec` で既定に戻るので、Ctrl-C で終わることは変わらない。設定による質問と画面の `add` は同じ `tool_actions::ssh_add` を通るので、この 1 か所で両方に効く。
  - 子が SIGINT で終わったときは、人が質問を取り消しただけとして、watch を続ける。取り消しは今までどおりイベントログに残る（「取り消した（signal 2）」）。
  - 子が走っている間に SIGINT が届き、子がそれ以外で終わったとき（成功・終了コード 1 など）は、SIGINT は外から watch のプロセスだけに送られたものと読み、子が終わった後に停止の旗を立てる。
    外からの SIGINT を失わないため。
  - 質問の外の止め方は変えない: raw mode の Ctrl-C のキーと `q`、外からの SIGINT・SIGTERM、端末を閉じたときの SIGHUP。SIGTERM と SIGHUP は質問の間も変えない。
- 測った結果（同じ条件、`harness watch` を `tmux -L` の別のサーバと自前の ssh-agent で起動）: 設定による質問と画面の `add` の質問のどちらも、C-c を送ると取り消しが記録され、watch は動き続け、
  続けてキー（`h`・Tab・`a`）が効いた。質問の外では、C-c のキーでも、プロセスへの SIGINT でも止まった。質問の間にプロセスだけへ SIGINT を送ると、質問が終わるまで続き、終わった後に止まった。
- 限界: 質問の間の外からの SIGINT は、質問が終わるまで効かない（`ssh-add` は watch が待っている間、人の答えを待つため）。人が Ctrl-C を押した時刻と外からの SIGINT が同じ質問の間に重なると、
  Ctrl-C の SIGINT と区別できず、取り消しとして扱う。
- 却下した案: 質問の間は SIGINT を無視する（SIG_IGN）形（無視は子に引き継がれ、`ssh-add` が Ctrl-C で終わらなくなる）。`ssh-add` を別のプロセスグループで起動する形（端末のフォアグラウンドを
  渡す処理が要り、`/dev/tty` を読む `ssh-add` との受け渡しが増える）。
- 出どころ: 2026-10-27。直前の ssh の質問の変更を試した Worker の報告（試しで C-c を送ると tmux のサーバが終わった）を受け、Organizer が測った。

# check と git-hooks は知らないフラグを何も実行せず終了コード 2 で止める

- 症状（実測）: 2026-10-27、v2.19.0 の実行ファイルで、読むだけではない下位コマンドに `--bogus-flag` を渡すと、check と git-hooks だけが、フラグを黙って無視して終了コード 0 で終わった。
  `check --harnes`（`--harness` の打ち間違い）は、自己検査を回さず、`[git.pre_commit]` の steps（空）の形だけを回して 0 で終わり、自己検査が通ったと読める。`check --plna` は配線の JSON の工程を回して 0、
  `git-hooks --bogus-flag` は何も向けずに 0 だった。ほかの下位コマンド（sync・init・template・install など）は、使い方の誤りで止まった。
- 決定: check は `--harness`・`--plan`・`--json`・`-q`・`--quiet`、git-hooks は `--check` だけを読み、`-` で始まるそれ以外の引数を、何も実行せず何も書かずに終了コード 2 で止める。文は
  「知らない引数: <引数>（使い方は harness <下位コマンド> --help）」で、表示の言語に従う（読むだけの 13 本と同じ `args::refuse_args`）。モードでない語と 2 つ目のモードも止める（→ 余分な引数と、読み取れない指定ファイルは、通したことにしない）。
  止めるのは入口（`checks::main`・`agents::git_hooks::main`）の最初で、モードの選択・設定の読み・配線の工程より前。
- 理由と却下した案: 終了コードは 2 にする。check は、すでに使い方の誤り（ハーネスのリポジトリでない所での `--harness`）を 2 で止める決まりがあり、1 は「落ちた工程がある」を返す。
  git-hooks は 1 を「書こうとして書けなかった」に使う。どちらも 1 にすると、知らないフラグが、検査の失敗や書き損じと区別できない。git の hook・hook の配線・bootstrap・CI の workflow・seed・skill・点検が渡すフラグ
  （`check hook`・`check --harness`・`check pre-commit --plan --json`・`check all --plan --json`・`check --harness --plan --json`・`git-hooks`）は、全部この一覧に入る。却下した案: 知らないフラグを警告だけで通す形
  （`check --harnes` が自己検査を回さない症状が残る）。`doctor-cases`（引数を Rust のテストの実行器に渡して 101 で終わる）と start（tmux のセッションを起動する）は範囲の外にした。
- 出どころ: 2026-10-27。ユーザの決定（Release して 11 回目の調査）による調査を受けた Organizer の判断。

# 受け付けるフラグの一覧は 1 つの表に置き、-h が載せるフラグと照らす

- 症状（実測）: 2026-10-27、v2.20.0 の実行ファイルで、知らないフラグで止める 15 本（doctor・lint・ts-syntax・exports・cycles・mocks・deps・docs・markup・terms・claims・drift・tmp-owners・check・git-hooks）の
  受け付けるフラグと `-h` が載せるフラグを照らすと、`check --quiet` と `doctor --verbose` が、受け付けるのに `-h` に載っていなかった（短い形の `-q`・`-v` は載っていた）。受け付けるフラグの一覧は各下位コマンドの
  呼び出しにリテラルで置いてあり、`-h` と照らす検査は無かった（Bun の 4 本だけは `src/agents_harness/_lib/options.ts` と照らす単体テストがあった）。
- 決定: 受け付けるフラグの一覧は `args::accepted::of` の 1 つの表に置き、`args::refuse_args(名前, 引数)` がそこから読む（同梱の TypeScript の検査器 4 本の一覧は今までどおり
  `node_checks::flags` にある）。単体テスト（`args::accepted` の `the_flags_each_subcommand_accepts_are_the_flags_its_help_shows`）が、15 本それぞれで、受け付けるフラグと `-h` が載せるフラグの差を、
  「受け付けるだけ」と「載せるだけ」に分けて出し、どちらかが 1 つでもあれば落ちる。短い形と長い形は別のフラグとして数え、両方が `-h` に載っていなければならない。`=` で終わる前方一致の項目
  （`--with-ai=`）は `=` を外したフラグで数える。`-h` と `--help` は説明を求める旗なので数えない。`-h` から拾うのは、`-` か `--` で始まり、行頭・空白・括弧・バッククォートの後にある語。
- 直し方: `check --quiet` と `doctor --verbose` は、呼び出し側（hook・CI・seed・skill・点検）に使う所が無いが、`-q`（`--quiet`）の決定の記録があり、`-v` と同じ読みなので、受け付けるのをやめず、
  `-h` に「`--quiet` も同じ」「`--verbose` も同じ」を足した。`-h` の変更に合わせて、`help-comments --write`・`commands-doc --write`・`locales/en/help.toml` の訳と source の値を直した。
- 却下した案: 一覧を各モジュールの定数にして散らす形（表に載せ忘れた下位コマンドを見つける所が無い）。`-h` の側から受け付けるフラグを読む形（`-h` は人向けの文で、書式の行と散文が混ざる）。
- 出どころ: 2026-10-27。ユーザの決定（Release して 12 回目）による調査を受けた Organizer の Issue。

# 使い方の誤りの終了コードは 2 にそろえる

- 症状（実測）: 2026-10-27、v2.20.0 の実行ファイル（ハーネスのリポジトリの main の `target/debug/harness`）で、使い方の誤り（知らないフラグ・足りない引数など）の終了コードが、
  下位コマンドによって 1 と 2 に分かれていた。sync・init・template・install・adr-next・version・link-inventory・link-sweep・check-derived・harness-only の 10 本は 1、
  ほかの下位コマンド（読むだけの 13 本と、check・git-hooks など）は 2。`sync --check`・`init --dry`・`template apply --check` の 1 は「書くものが在る」の意味でもあるので、
  終了コードだけでは、使い方の誤りとその指摘を区別できなかった。どの 10 本も、使い方の誤りでは何も書かなかった。
- 決定: 10 本の使い方の誤りの終了コードを 2 にそろえる。何も実行せず何も書かずに止めることと、出力の文は変えない。使い方の誤りに数えるのは、知らないフラグ・足りない引数・読めない値
  （init の `--language`、`--package-dir` の値の欠け、adr-next の `--release` の整数でない値と kebab-case でない slug）・`template apply` で台帳に無い単位と同梱に無い `--resolved` のパス・
  断った単位などのファイルへの `--resolved`・`--check` を改名した `--dry` を求める init の `--check`。使い方の誤りの基準は、引数の形の誤り（知らないフラグ・足りない引数・値の欠け・読めない値の形）は 2、引数が指すものが無いか使えないときは対象の誤りとして 1、とする。線引きは、値が、ハーネス自身が持つ閉じた集合（言語・同梱の台帳の単位・同梱のパス）に無いときは値の形の誤りとして 2、値が指す、ハーネスの外のもの（clone・ファイル・台帳のファイル・固定）が無いか使えないときは対象の誤りとして 1（init の `--target` の clone が無い・最上位でない・git の外の 3 つの場面は 1 のまま。読めない台帳・固定の無い install を 1 にしているのと同じ扱い）。使い方の誤り以外の 1（`--check`・`--dry` の「書くものが在る」、検査の失敗、書き損じ、
  読めない台帳、固定の無い install、予約の失敗）は変えない。`template apply` の計画は、使い方の誤りと読めない失敗を型で分けて返し（`PlanError`）、`ready` だけが終了コードに写す。
  hook の配線・git の hook・bootstrap・CI の workflow・seed・skill・自動のバージョンアップ（`sync --to <最新>`。0 以外の終了コードを失敗として読む）・install から `template apply` への渡しは、
  この 10 本の 1 を使い方の誤りとして読んでいないので、合わせる箇所は無い。`doctor-cases`（引数を Rust のテストの実行器に渡して 101 で終わる）は範囲の外にした。
- 理由と却下した案: 1 は指摘・失敗・書き損じ、2 は使い方の誤り、と下位コマンドをまたいで分けると、終了コードを読む道具（script・CI・自動のバージョンアップ）が、1 を「中身を見るべき結果」、2 を
  「打ち方を直すべき誤り」と読める。読むだけの 13 本、check・git-hooks（→ 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める、
  check と git-hooks は知らないフラグを何も実行せず終了コード 2 で止める）が先に 2 にそろえ、残りの 10 本を同じにした。template と init を 1 と決めていた記録
  （→ docs/decisions/template.md）の「使い方の誤りで終了コード 1」は、この決定で 2 に書き換えた。却下した案: sync・init・template だけを 1 のままにする形
  （`--check`・`--dry` の 1 と使い方の誤りが区別できない症状が残る）。10 本の知らないフラグを新たに止める形（adr-next・link-inventory・link-sweep が読み飛ばすフラグは、この決定では扱わない。
  後の決定で止めた → 余分な引数と、読み取れない指定ファイルは、通したことにしない）。
- 出どころ: 2026-10-27。ユーザの決定（Release して 12 回目の調査の中で「2 にそろえる」）。Organizer が 10 本の終了コードを測った。

# 全部の下位コマンドの使い方の誤りは 1 つの判定表で 2 を見る

- 症状（実測）: 2026-10-27、v2.21.0 の実行ファイルで、知らないフラグ `--bogus-flag` を渡すと、`doctor-cases` が引数を Rust のテストの実行器に渡し、`error: Unrecognized option: 'bogus-flag'` を出して 101 で終わった。
  ほかの下位コマンドは、`start`（引数を `tmuxp load` に渡す）を除いて、何も書かずに終了コード 2 で止まっていた。下位コマンドごとの判定表はあったが、下位コマンドの表（`cli::COMMANDS`）の全部を並べて見るものが無く、
  表に下位コマンドを足したときや、引数の読みを変えて知らないフラグが黙って通る形になったときに、気付く検査が無かった。
- 決定: `doctor-cases` は、`-` で始まる引数（絞り込みでない引数）を、`args::accepted` の一覧（フラグを読まない行）で、何も回さず 2 で止める。テストの名前の絞り込みは今までどおり `cargo test` に渡す。
  全部の下位コマンドの判定表（`crates/agents-harness/tests/unknown_flag_all.rs`）を足す。下位コマンドの一覧は、組んだ実行ファイルの隠しの下位コマンド `__commands` から読み、表の全部に 1 行ずつ在ることを見る
  （足して行を足さない下位コマンドと、行だけ残った下位コマンドと、2 行ある下位コマンドが落ちる）。2 で止めない下位コマンドは、理由つきの例外の行に書く（`start` だけ。引数を `tmuxp load` に渡し、
  起動すると tmux のセッションを起動するので、判定表も起動しない）。ほかの下位コマンドは、`--bogus-flag` で、終了コード 2・標準出力は空・標準エラー出力は空でない、を見る。
  フラグが黙って通ると下位コマンドが走るので、判定表は、ハーネスのリポジトリの印だけを置いた一時の clone で、環境を空にし、PATH を git だけにして起動する（mise・cargo・tmux・bun が無く、TMUX もトークンも無いので、
  check-derived・release-assets・restart などは走り続けても自分で失敗して何かを出す）。`release-assets` は、フラグを tag の名前として読んで断るので、build の前に 2 で止まる。
- 理由と却下した案: 下位コマンドごとの判定表は、その下位コマンドを足した人しか見ないので、全部を一度に見る場所が要る。表の一覧を判定表に書き写す形は、足して書き写さなければ黙って抜けるので、
  実行ファイルから読んで照らす形にした。標準エラー出力にフラグの名前が載ることまでは見ない（下位コマンドによって、使い方だけを出す文面と、フラグを名指す文面が既にあり、文面を変えるのはこの決定の範囲の外）。
  却下した案: `doctor-cases` を `--` の後ろの絞り込みだけに限る形（今の使い方の `[<テストの名前の絞り込み>...]` を変える）。`start` も引数を検べる形（tmuxp の引数を持つので、`start` の作りを変える）。
- 出どころ: 2026-10-27。ユーザの決定（Release して 13 回目の調査）。Organizer が `doctor-cases` と `start` 以外が 2 で止まることを測った。

# Rust のソースの字句（文字列・文字・コメントの境界）の読みは crate 直下の rustlex 1 か所に置く

- 症状（実測）: 2026-11-03、HEAD 5a32a32e で、Rust のソースの文字列・文字のリテラル・コメントの境界を読む処理が 2 つあった。1 つは `crates/agents-harness/src/i18n/lexer.rs`（hook の文字列の表と、`crates/agents-harness/src/i18n/scan.rs` の文面の印の走査が使う。全文を 1 つの文字の列として読む）、もう 1 つは `crates/agents-harness/src/doc/check_docs/code/rust.rs`（文書の参照の検査が使う。1 行ずつ読んで状態を持ち越す）。同じことを読むのに、答えが違う箇所が 2 つあった。
  - 文字列の接頭辞: `crates/agents-harness/src/i18n/lexer.rs` は `b`・`c`・`r` と組（`br`・`cr`）を読むが、`crates/agents-harness/src/doc/check_docs/code/rust.rs` の raw 文字列の始まりを見る関数は `r` と `br` だけを raw 文字列の始まりと見た。`let a = cr#"a"b // y"#; // real` を読ませると、`crates/agents-harness/src/doc/check_docs/code/rust.rs` は中の `"` で文字列が終わったと読み、中の `//`（桁 16）をコメントの始まりに数えて、本物のコメント（桁 24）を出さなかった（変更前の `rust_comment_starts` で測った）。`cr` の文字列を本体のコードで使うのは判定表だけで、検査の結果には出ていなかった）。
  - 文字のリテラルの閉じていない escape（`'\u{41` など）と、行末の `'` の次の行の頭の `'`: `crates/agents-harness/src/i18n/lexer.rs` の文字のリテラルを飛ばす関数は改行を飛ばして行の数えを 1 つ落とし、`crates/agents-harness/src/doc/check_docs/code/rust.rs` は行の終わりで止めた。
- 決定: 字句を読む処理は、crate 直下の `rustlex`（読み手が i18n・hook・doc の 3 つの意味空間にまたがる葉の module）に 1 か所だけ置く。ここが決めるのは、字句の始まりと終わりだけ（コメント・文字のリテラルと lifetime・文字列。`lexeme_at` が 1 つ読んで、行をまたぐ字句の改行を呼び出し側の数えに足す）。使う側の目的の処理は、使う側に残す。
  - `crates/agents-harness/src/i18n/lexer.rs`: 文字列の中身を (頭の行, 中身) で集める（`string_literals`）。
  - `crates/agents-harness/src/i18n/scan.rs`: 文面の印の呼び出しと差し込みの引数を読む。
  - `crates/agents-harness/src/doc/check_docs/code/rust.rs`: コメントの始まる桁（`rust_comment_starts`）と、テストだけの項目の範囲（`without_unit_tests`。どこからどこまでがテストかの判定は変えていない）。1 行ずつの状態の持ち越しをやめ、全文を読んで行と桁を数える。
  - 答えが違った箇所は、Rust の文法に合う側に揃えた。`cr` は raw 文字列の接頭辞として読む（`c` の次の `r` を raw の `r` と見る）。文字のリテラルは行をまたがず、改行は文字のリテラルの一部にならない。閉じていない escape は行の終わりで止め、改行は呼び出し側が数える。
- 確認した結果（2026-11-03）: 変更前の 2 つの読み（`crates/agents-harness/src/i18n/lexer.rs` の `string_literals` と `crates/agents-harness/src/doc/check_docs/code/rust.rs` の `rust_comment_starts`・`without_unit_tests`）を、`cr` と文字のリテラルの 2 点だけ直した形と並べ、リポジトリの全 .rs（753 ファイル。tmp/ を除く）と、文字列・コメント・文字・括弧・属性の断片をつないだ乱数入力 60 万件（`cr` を含む 30 万件と含まない 30 万件）で比べた。直した形と新しい読みは全件で一致した。変更前の 2 つの読みとの比較では、リポジトリの 753 ファイルに差は無く、乱数入力の差は `cr` を含む入力と、閉じない escape・行末の `'` を含む入力だけだった。
- 理由と却下した案: 字句の対応（接頭辞・入れ子のコメント・escape）を足す・直すたびに 2 か所を直す形は、片方だけが残って答えが分かれる（`cr` がその例）。「1 行ずつ読む」と「全文を読む」の違いは、呼び出し側が行と桁をどう数えるかの違いで、字句の定義の違いではない。
  - `crates/agents-harness/src/doc/check_docs/code/rust.rs` の 1 行ずつの状態機械を共有部品にして、`crates/agents-harness/src/i18n/lexer.rs` を合わせる（却下）: 文字列の中身を取り出す側（`crates/agents-harness/src/i18n/lexer.rs`・`crates/agents-harness/src/i18n/scan.rs`）が全文の位置を使うので、状態を行ごとに持ち越す形に合わせると、中身の取り出しと行の数えを作り直すことになる。全文を読む側に揃えれば、`crates/agents-harness/src/doc/check_docs/code/rust.rs` が行と桁を数えるだけで済む。
  - `crates/agents-harness/src/i18n/lexer.rs` に置いたまま `doc` から読む（却下）: `doc` が `i18n` の中身を読むことになり、「module の循環は共有部品を葉の置き場へ出して解く」の決定と逆向きの辺を足す。読み手が 3 つの意味空間にまたがるので、葉として crate 直下に置いた。
- 出どころ: 2026-11-03。Organizer が Codex に頼んだリファクタリングの調査の指摘を、Organizer がコードを読んで確認し、Worker が実装した。

# tmux を起動する包みは process の tmux に 1 本

- 症状（実測）: 2026-11-03 に読んだ。tmux を起動する包みが 5 つあり、待ちの上限が 2 秒・3 秒・上限なし（再起動の列と Worker の管理の呼び出し）・10 秒（dashboard の再起動の列）に分かれ、サーバの指定は `Vec<String>` と `Option<PathBuf>` の 2 つの持ち方、失敗の文面は 3 組あった。再起動の列を渡す処理が CLI と dashboard に 1 つずつ、`pane_pid` の読みが 2 つ（`String` と `i64`）あった。上限の無い呼び出しは、tmux のサーバが答えないとそこで止まり、`workers::trust` の 45 秒の見張りも 1 回の読みが返らなければその時間で終わらなかった。
- 決定: tmux を起動する包みは、crate 直下の process の tmux の `Tmux` に 1 本にする。サーバの指定（`-L` / `-S`）と待ちの上限（`Tmux::new(seconds)` で呼ぶ側が用途ごとに渡す）を持ち、結果を成功・0 でない終了（`Refused`。シグナルで終わったときは code が None）・起動できない（`Spawn`）・答えない（`Timeout`）に分けて返す。子の標準入力は閉じる（`process::timed::run` を通す）。再起動の列は `send` の 1 つで、CLI も dashboard も同じ上限（10 秒）と同じ文面で扱う。列は `run-shell -b` なので、上限で打ち切った後も tmux の側で走り続けることがあり、その文面は失敗と言わずに、走り続けている場合があることと `harness restart --status` を言う。`pane_pid` は `Tmux::pane_pid`（`i64`）の 1 つで、`server_pid` も同じ場所に置く。上限が無かった呼び出しにも上限を置き、再起動の列は 10 秒（dashboard と同じ）にした。問いの上限は、用途ごとの名前で同じ場所に置く（→ [tmux が答えないことは無いことと分ける](#tmux-が答えないことは無いことと分ける)）。attach は端末を取ってプロセスを置き換えるので包みに入れない。
- 理由と却下した案: git の包みを process に 1 本にした決定（→ [子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本](#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本)）と同じで、呼び先ごとの値は呼ぶ側が渡し、起動・打ち切り・失敗の分け方を 1 か所で持つ。変わるふるまいは、出力の前後の空白をどの呼び出しでも除く（message の問いは除いていなかったが、行と空白区切りで読むので結果は同じ）ことと、失敗の文面を `tmux.*` の 5 つの文に寄せたこと（サブコマンドの名前をどの文面にも付ける）。
- 出どころ: 2026-11-03。Organizer がリファクタリングの調査で包みが 5 つあることを見つけ、Worker が実装した。

# tmux が答えないことは無いことと分ける

- 症状（実測）: 2026-12-27、直す前のコードで、PATH の先頭に置いた代わりの tmux が、名指した 1 つの呼び出しだけを遅らせて本物へ渡す形にし、専用の tmux サーバと偽のエージェントに対して測った。問いの時間切れを「ペイン・セッション・サーバが無い」と読んでいたので、文面だけでなく、することが変わった。
  - `restart --worker 3 --closed` で `display-message` を 4 秒遅らせると、20 回のうち 20 回が「対象のペイン %1 が無い」で断った。遅れの無いときは、入力欄の下書きを理由に断る。
  - ペインの起動のコマンドの読みを遅らせると、エージェントを起動するコマンドで開いたペインの保護が働かず、ペインを再起動して、起動の行が新しいエージェントの入力欄に残った。
  - `list-clients` を遅らせると、人がキーを押した直後の保留が働かず、通知の行と Enter が入力欄へ入った。
  - 送り箱を届けるときの `list-panes` を遅らせると、宛先が見つからないと答えて項目を消した。本文は残らなかった。
  - `stop -S` で `#{pid}` の問いを 7 秒遅らせると、打った側のペインをほかと同じに扱い、そのペインを先に止めて、コマンドが途中で終わった。
  - 動いているセッションへの `start -d -y` で `has-session` を 7 秒遅らせると、各 clone に 2 つ目の Worker を開いた。
- 決定:
  - 問い（`Tmux::ask` と、それを使う読み）は、答え（在る・無い）と、答えが無いこと（`Unanswered`）を型で分ける。「無い」と読むのは、tmux が無いことを言う断り（`can't find …`・`no such …`・`no server running on …` など。tmux 3.4 の文を専用のサーバで測った）と、tmux が入っていないときだけである。時間切れ・起動の失敗・ほかの断りは `Unanswered` にする。
  - 答えが要る操作は、答えが無ければ行わない。`start` は clone の用意の前に止まり、`restart` は再起動せず、`stop` は断り、通知は保留し、送り箱の項目は残す。まだ何も行っていない所の理由は、何もしていないことと、もう一度実行できることを言う。
  - 送り箱の項目は、次に届ける機会（ターンの終わり）まで残し、項目ごとに 1 回だけ、送り手へ `harness` からのメッセージで知らせる。回数と期限では打ち切らない。
  - `send-keys` を打ち切ったときと、打った後の画面を読めなかったときは、打てたかどうかは分からないと言い、そのメッセージは打ち直さない。状態は notified にし（未読のまま）、理由は log に残す。送り手への表示は、保留とは言わない（打ったのが先の保留のメッセージで、今送ったものが保留に残るときは、保留と言う）。
  - 待ちの上限は、process の tmux に用途ごとの名前で置く（値はコードが正本）。1 回だけ打つコマンドと `async` の hook は長く待ち、知らせるだけの hook と点検は短く待つ。watch は短い上限のまま、答えが無ければ前に読んだ一覧を持ち続け、自動の再起動はしない。
  - 上限を決めたときの実測（2026-12-27、tmux 3.4）: 3 つの clone で `check --harness` を同時に回して負荷の平均が 135 まで上がる間、専用の tmux サーバへ 0.5 秒おきに問うた 742 回は、中央値 0.009 秒、99 パーセンタイル 0.41 秒、最大 0.88 秒だった。最初に失敗が起きた回は負荷の平均が 250 まで上がっていたが、その回の応答の時間は測っていない。
- 理由と却下した案: 型で分けると、呼び出し元が増えても、コンパイラが答えの無い場合の扱いを求める。却下した案は次のとおり。
  - 待ちを延ばすだけにする: 延ばした上限を超えると同じ誤りが起きる。
  - 返す型は `Option` のままにして、呼び出し元が注意する: 呼び出し元を足すたびに同じ誤りが起こせる。
  - 送り箱のために hook の中で繰り返し問う: 届ける機会はターンの終わりにすでにある。
  - 打ち切った通知を打ち直す: 1 回目の行が入力欄に残っていれば、2 回目の行が続けて入る。
  - メッセージの状態に「分からない」を足す: 前のバージョンが読めない値になる。
- 限界: 送り箱の項目は、そのセッションのターンがもう無ければ、一時ディレクトリが片づけられるまで残る。共有の daemon の後ろの Codex から打つ `workers add`・`workers remove` は、同じ型を通るが、遅れを注入しての確認はしていない。
- 出どころ: 2026-12-27。Worker が遅れを注入して測り、Organizer が型と扱いを決めた。

# テストだけを持つ Rust のファイルの見分け方は、親の宣言を読む crate 直下の rusttests 1 か所に置く

- 症状（実測）: 2026-11-03、HEAD 5a32a32e で、「このファイルはテストのコードだけを持つ」の見分け方が 3 つの検査で違った。大きさの検査（`crates/agents-harness/src/size/rust/`）は、親の `#[cfg(test)] mod 名前;` の宣言と、package の `tests/` の下で決めた。カバレッジ（`crates/agents-harness/src/coverage/scope.rs`）は、名前が `tests` の `.rs` と、パスの中の `tests` ディレクトリだけを外した。文書の参照の検査（`crates/agents-harness/src/doc/check_docs/code/scan.rs`）は、名前の形（`test_*`・`*_test`・`tests/` の下の `.rs` など）で外した。追跡している `.rs` 754 ファイルのうち、3 つの答えが違ったのは 21 ファイル（`#[cfg(test)] mod 名前;` が指すファイルは `tests` のほかに、`testing`・`test_support`・`fixtures`・`fixture`・`probe`・`audit`・`test_scripts`・`test_exec`）。
- 決定: 「親の宣言から分かる、テストだけの Rust のファイル」を求める処理を、crate 直下の `rusttests`（`TestFiles::holds_only_tests`）に 1 か所だけ置き、3 つの検査が使う。
  - 決めるのは 2 つだけ。(1) 親が `#[cfg(test)]` を付けた `mod 名前;` で宣言するファイル（その名前の `.rs`、または、その名前のディレクトリの下）。親は、子のディレクトリにある module の根のファイル（`mod`・`main`・`lib` という名前の `.rs`）と、ディレクトリと同じ名前の隣の `.rs` から探し、子から読む。(2) `Cargo.toml` の隣の `tests/` の下。ファイルの名前は決めない。`testing` という名前のファイルを `mod testing;` とだけ宣言していれば、コードである。
  - 検査ごとの設定（`[coverage] exclude`・`[size.exempt]`・`[docs]` の除外）と、大きさの数え方（`crates/agents-harness/src/size/rust/count.rs`）は、それぞれの検査に残す。`#[cfg(test)]` の次の行の読み（`test_mods`）だけを `rusttests` から共有する。
  - Rust でないファイルは宣言する親が無いので、名前で決める。文書の参照の検査の `test_*`・`*_test`・`*.test.*`・`*-cases.py` は、Rust でないファイルにだけ当てる。カバレッジは Rust だけを測るので、`tests` ディレクトリの名前の規則は持たない。
  - 親の宣言を読むので、`Cargo.toml` と親のファイルは、追跡の一覧ではなくディスクから読む。
- 変わった結果（2026-11-03）:
  - 大きさの検査: 数えるファイルの集合は変わらない（754 ファイルの答えが前と後で同じ）。限度を超えるファイルは前後とも 28 件（除外 28）。
  - カバレッジ: 測る対象から外れたのは 13 ファイル（`crates/agents-harness/src/agents/doctor/conditions/probe.rs`・`crates/agents-harness/src/agents/doctor/fixtures.rs`・`crates/agents-harness/src/agents/sync/auto/fixture.rs`・`crates/agents-harness/src/agents/template/output/test_support.rs`・`crates/agents-harness/src/agents/template/plan/test_support.rs`・`crates/agents-harness/src/i18n/audit.rs`・`crates/agents-harness/src/process/test_exec.rs`・`crates/agents-harness/src/start/fixtures.rs`・`crates/agents-harness/src/test_support.rs`・`crates/agents-harness/src/watch/cli/quota_session/testing.rs`・`crates/agents-harness/src/watch/cli/tree/testing.rs`・`crates/agents-harness/src/watch/core/sessions/codex/testing.rs`・`crates/agents-harness/src/watch/io/test_scripts.rs`）。測る対象に入ったファイルは無い。全体の割合は、同じ木で 95.705%（54728/57184）から 95.628%（53483/55928）になった。変更の前の HEAD 3d51e340 は 95.646%（54659/57147）。
  - 文書の参照の検査: 走査から外れたのは 16 ファイル（`crates/agents-harness/src/agents/doctor/c/c35/tests.rs`・`crates/agents-harness/src/agents/doctor/conditions/probe.rs`・`crates/agents-harness/src/agents/doctor/fixtures.rs`・`crates/agents-harness/src/agents/sync/auto/fixture.rs`・`crates/agents-harness/src/configure/ask/tests.rs`・`crates/agents-harness/src/configure/edit/tests.rs`・`crates/agents-harness/src/configure/plan/tests.rs`・`crates/agents-harness/src/configure/run/tests.rs`・`crates/agents-harness/src/i18n/audit.rs`・`crates/agents-harness/src/size/tools/tests.rs`・`crates/agents-harness/src/start/fixtures.rs`・`crates/agents-harness/src/watch/cli/quota_session/testing.rs`・`crates/agents-harness/src/watch/cli/tree/testing.rs`・`crates/agents-harness/src/watch/cli/tree/tests.rs`・`crates/agents-harness/src/watch/core/sessions/codex/testing.rs`・`crates/agents-harness/src/workers/files/tests.rs`）。走査に入ったファイルは無い。
- 理由と却下した案: テストの補助を別のファイルへ移すだけで、検査ごとに対象が変わった。カバレッジはテストの補助の行を製品のコードの行として測りえた。
  - 名前の形（`testing`・`fixtures` など）を 1 つの一覧にして 3 つの検査で共有する（却下）: 一覧に無い名前の補助が、また検査ごとに違う扱いになる。名前だけで製品のコードを外す危険もある。親の宣言は、コンパイラが「テストのときだけ読む」と決めたものと同じなので、名前を足す作業が要らない。
  - 追跡ファイルの一覧から全ファイルを先に読んで置き場を作る（却下）: カバレッジには追跡の一覧が無く、文書の参照の検査は `[docs.exempt]` で外した親を一覧から落とす。子から親を探す形なら、どの検査も、問うたファイルの分だけ読む。
- 出どころ: 2026-11-03。Organizer が Codex に頼んだリファクタリングの調査の指摘（3 件目）を、Organizer がコードを読んで確認し、Worker が実装した。

# Worker の clone のディレクトリを決める規則は crate 直下に 1 本

- 症状（実測）: 2026-11-03 に読んだ。Worker の clone のディレクトリは「Organizer の clone の隣の `<名前><番号>`」と決まっているが、この規則を組む処理が 6 か所にあった。`message send` の `worker_clone_of`・`worker_clone_in`、`restart --worker` の対象の解決、`start` の `worker_clones` と `added_clones`、Worker の管理の `workers add`（clone を作る行）、ペインの印から clone を決める `workers::panes`。ディレクトリ名の取り方も `repo_name` と、各所が自分で読む `file_name()` に分かれていた。message の io の層（`deliver`）が cli の層（`send`）の関数を読み、`message list` も `send` の関数を使っていた。`repo_root::resolve` を通すのは `message send` と `restart --worker` だけで、`start` と `workers add` は通さなかった。`restart --worker` の値は数字の列のまま持ち、`02` は `<名前>02` を指したが、`message send --to worker:02` は 2 と読んで `<名前>2` を指した。
- 決定: 規則は crate 直下の `worker_clone` に 1 本にする。`clone_path`（親・名前・番号からのパス）・`clone_dir`（Organizer の clone からの、規則が書いたままのパス）・`clone_resolved`（同じパスのシンボリックリンクを解いた形）・`clone_number`（ディレクトリから番号を読む逆向き）・`repo_name`・`clones_parent` を置き、6 か所はこれを使う。message の io の層の `worker_clone_in`（`worker:<番号>` の問いから clone を引く）は `message/io/peers` に置き、`deliver`・`send`・`list` が同じものを読む。
  - 解くかどうかの違いは意図したもので、残す: clone を作る・その中で何かを起動する側（`start`・`workers add`）は書いたままの形、プロセスが返すディレクトリ（いつも実体のパス）と照らす側（`message send`・`restart --worker`）は解いた形を使う。Organizer の clone のルートは既に解いてあるので、`<名前><番号>` がシンボリックリンクでない限り 2 つの形は同じ。
  - `start` の配置が名指す番号は、配置の文字列を読んだままの数字で持つ（`${AGENT_REPO_ROOT}02` は `<名前>02` を名指す）。`clone_path` は番号として出せるものを受ける。
  - `restart --worker` の値は `message send --to worker:<番号>` と同じ読み（1 以上の整数）にし、`02` は 2 と読む。`0` と `u32` に収まらない数は、形の誤りとして引数の段階で止める（これまでは該当するペインが 0 個という誤りで止まっていた）。
- 理由と却下した案: 規則を変える（番号の書き方・置き場など）とき、5 か所以上を同じように直さないと、`message send --to worker:<番号>`・`restart --worker`・`start`・`workers` が、違うディレクトリを同じ Worker と読む。clone を決める規則と、send の引数・表示・終了コードは、変わる理由が違うので、io の層が cli の層を読む形をやめた。
  - message の core に置く（却下）: core はファイルを読まない層で、`resolve` はファイルシステムを読む。
  - 解く・解かないを 1 つに揃える（却下）: `start` の `added_clones` は、まだ無い clone を `git clone` の先として渡す。シンボリックリンクの Worker の clone では、解くと表示と作成の先が変わる。照合する側は、プロセスの cwd が実体で返るので、解かないと一致しない。
- 出どころ: 2026-11-03。Organizer がリファクタリングの調査で 5 か所を見つけ、Worker が実装した（`workers add` の 1 行は 6 か所目として Worker が見つけた）。
- 追記（2026-12-05。規則の外に残っていた 2 か所を寄せた）: コード全体の検査で、規則を自分で持つ 2 か所が見つかった。
  - 症状（コードと単体テストの期待の値を読んだもの。名前が数字で終わる Organizer の clone で再起動を打った実測は無い）: `crates/agents-harness/src/launch_flags.rs` の `organizer_root` は、Worker の clone の名前の末尾の数字を全部外して Organizer の clone とした。Organizer の clone が `app1`・Worker が `app12` のとき、答えは `app` になり、`app1` ではない。読み手は、自分のペインの再起動（`crates/agents-harness/src/restart/own.rs`）と、遅れたセッションの自動の再起動（`crates/agents-harness/src/watch/cli/session_actions.rs`）で、答えは `${AGENT_REPO_*}` に入れる置き場と、commit した `[launch]` のプロファイルを読む置き場になる。`crates/agents-harness/src/recall/cli/read.rs` は、`--worker` の番号が指す clone の名前を `format!` で自分で組んでいた。
  - 決定: `organizer_root` は、Worker の clone なら `clone_place::here_of`（もとは `tasks::io::here`）（隣の clone から `worker_clone::readings` で決める）の Organizer の clone を返し、Worker と読めない clone と役割が Organizer のときは、渡された clone のままにする。`recall` は `worker_clone::clone_dir_name`（`clone_dir` の最後の部分）を読む。数字の付け外しでディレクトリ名を組む・戻すコードは、`crates/agents-harness/src/worker_clone.rs` の外に無い。
  - 変わるふるまい: 名前が数字で終わる Organizer の clone（`app1` と Worker `app12`）の答えが `app` から `app1` に変わる。もう 1 つ、Worker と読めない clone（隣に、その番号を認める Organizer の clone が無い）は、名前の末尾の数字を外した名前でなく、その clone 自身を返す。単体テストの判定表は、この 2 つと、変わらない 3 つ（数字で終わらない Organizer・素の隣の Worker・役割が Organizer）を対で持つ。

# watch はマシンのディスクの空きを MACHINE の行の末尾に出す

- 症状（実測、2026-11-11、このマシン）: `/` の空きが 1007 GB のうち 4.8 GB まで減り、試験が `No space left on device` で落ちるまで、誰も気付かなかった。原因は、複数の clone の `target/` の合計（約 780 GB）だった。`MACHINE` の行は CPU・負荷・メモリを出し、ディスクは出していなかった（→ [watch はマシンの資源とセッションごとの CPU・メモリの使用量を出す](#watch-はマシンの資源とセッションごとの-cpuメモリの使用量を出す)の「ディスクは、この時点では出さなかった」）。
- 決定（ユーザの決定、2026-11-12）:
  - 場所。`MACHINE` の行の末尾（メモリの後ろ）に、`ディスク 空き 639G / 1007G（63%）` の形で足す。行は増やさない。大きさの書き方は、メモリの部分と同じ `format_bytes`。メモリの部分は「持つ量 / 全体」なので、隣り合う 2 つを取り違えないよう、ディスクの部分は語に「空き」を入れて、空きであることを文で言う。
  - 対象は 1 つ。watch を起動したディレクトリ（clone）が載っているファイルシステムだけを読む。`TMPDIR` や `XDG_STATE_HOME` が別のファイルシステムにあっても、そちらは出さない。
  - 読み方。`libc::statvfs`（依存は足さない）。空き = `f_bavail` × `f_frsize`（`df` の Avail と同じ。root のために取ってある分を含む `f_bfree` は使わない）、全体 = `f_blocks` × `f_frsize`。資源の読みと同じ読み手・同じ間隔（`--sample`）で読み、別のキーも別の間隔も作らない。読む場所は読み手が持ち、試験から渡せる（`ResourceReader::with_disk_path`）。
  - 色。空きが全体の 10% 未満のとき、行を黄にする（CPU とメモリの「90% 以上で黄」の裏返し）。絶対値の線は作らない。小さいディスクでも大きいディスクでも、同じ割合で同じに扱うため。
  - 設定。キーは足さない。`[watch] resources` が off なら、ディスクの部分も出ない。`--json` の `resources.machine` に `diskFreeBytes`・`diskTotalBytes` を足す（読めなければ null）。
  - 読めないとき。`statvfs` が失敗するか、全体の大きさが 0 のときは、ディスクの部分だけを省く。CPU・負荷・メモリの部分と、行の色は、そのまま。
- 限界:
  - 出すのは 1 つのファイルシステムだけ。clone と `TMPDIR`・状態の置き場が別のファイルシステムにあるマシンでは、後ろの 2 つが埋まっても、この行は言わない。
  - WSL2 では、出るのは仮想ディスクの値で、Windows の側のドライブが先に埋まることがある（仮想ディスクの空きが十分でも、書けなくなる）。
  - `/proc` の無い OS（macOS）は、`MACHINE` の行そのものが出ないので、ディスクの部分も出ない。
  - 行を黄にするだけでは、画面を見ないエージェントは気付けない。Organizer への知らせは、後で足した（→ [watch はディスクの空きが少ないことを Organizer へ 1 回だけ知らせる](#watch-はディスクの空きが少ないことを-organizer-へ-1-回だけ知らせる)）。イベントの記録にも `harness stats` にも空きを残さない。要るかは、ユーザに聞いてから別に決める。
  - 幅 80 桁の端末では、行が枠の幅を超えて折り返される（ディスクを足す前から、行は 82 桁で、80 桁では折り返されていた）。折り返しは、幅に収まる範囲の最後の項目の区切り（空白 2 つ以上の並び）で切り、区切りの空白は前の行の末尾にも次の行の頭にも残さない（`wrap_display`）。数字と単位は分かれない。区切りが字下げの位置より前にしか無い行と、区切りの無い行（セッションの題・path）は、これまでどおり文字の幅で切る。直す前は文字の幅だけで切り、メモリの `47G` が `47` と `G` に分かれていた（下の実測）。
- 確認（Linux・WSL2・32 コア・2026-11-12、開発用の build、実運用の tmux のセッションと watch の pane には触らない）:
  - `df -B1 <clone>` の `1B-blocks` 1081101176832・`Available` 682120437760（`watch --once` の前）／682119987200（後）。`watch --once --json` の `resources.machine` は `diskTotalBytes` 1081101176832・`diskFreeBytes` 682121392128 で、全体は一致し、空きは `df` の 2 つの値と 1 MB 以内で一致した（空きは、書き込みで変わる値）。`watch --once` の行は `ディスク 空き 635G / 1007G（63%）` で、682120437760 は 635.3 GiB・1081101176832 は 1006.9 GiB。
  - 端末の幅を 80 桁・100 桁に設定した疑似端末で `watch --once` を打った。100 桁では `ディスク` の後で折り返し、2 行目は `空き 635G / 1007G（63%）`。80 桁では `メモリ 9.1G / 47` の後で折り返し、2 行目は `G（19%）  ディスク 空き 635G / 1007G（63%）`。どちらも 2 行目の頭は、`MACHINE` の後ろの桁に揃う。
  - 折り返しを項目の区切りで切る形に直した後（同じ条件、2026-11-12）: 80 桁では、1 行目が `CPU 1%（32 コアのうち 0.2）  負荷 10.7 14.3 16.4`、2 行目が `メモリ 6.3G / 47G（13%）  ディスク 空き 623G / 1007G（62%）`。100 桁では、1 行目が `…  メモリ 6.4G / 47G（14%）`、2 行目が `ディスク 空き 623G / 1007G（62%）`。どちらも数字と単位が分かれず、2 行目の頭は `MACHINE` の後ろの桁に揃う。
  - 判定表: 空きが全体の 10% 未満（99/1000）で黄・10% 以上（100/1000）で薄い（CPU とメモリは 90% 未満）。`statvfs` が失敗する場所（無いパス）ではディスクだけが無く、コア・メモリは残る。在る場所では出る。

# watch はディスクの空きが少ないことを Organizer へ 1 回だけ知らせる

- 症状: `MACHINE` の行は、空きが全体の 10% 未満で黄になるが、知らせるのは画面の色だけ。エージェント（Organizer と Worker）は watch の画面を見ないので、空きが減っても、検査や build が `No space left on device` で落ちるまで気付けない（実測、2026-11-11: `/` の空きが 1007 GB のうち 4.8 GB まで減って、試験が落ちた）。
- 決定（ユーザの決定、2026-11-12）:
  - 誰が・誰へ。`harness watch` が、watch を起動したディレクトリのリポジトリ（隣の clone で分け、Worker の clone なら Organizer の clone へ寄せる）の Organizer の生きているセッションへ、送り主 `harness` のメッセージで送る。送る道は担当の知らせ・予定の配信と同じ（`harness message` の `relay`。Organizer が busy なら message の層が保留にする）。宛先の決め方は担当の報告と同じ（`tasks::core::organizer::candidates`）。そのリポジトリのセッションが無ければ、送らず、覚えもせず、次の観察でまた試す。`--once` は知らせない。
  - いつ。`MACHINE` の行を黄にする線と同じ線（`DiskUse::is_low`。空きが全体の 10% 未満）を使う。線を下回っているのを最初に見たとき（watch の起動の直後を含む）に 1 回知らせる。知らせた後は、空きが線以上に戻るまで知らせない。知らせは 1 時間に 1 通までにする。戻った後にまた下回ったときは、前の知らせから 1 時間がたった時点でまだ下回っていれば、その時点で知らせる。1 時間のうちは知らせず、何も覚えない（1 時間がたつ前に線以上に戻れば、何も知らせない。低いままのディスクが、次に戻るまで知らされないことは無い）。空きを読めなかった観察は、何も変えない。
  - 覚え方。watch のプロセスの記憶だけで、ファイルには書かない（`watch::core::disk_alert::Alarm`。状態は「今の下回りを済ませたか」と「前の知らせの時刻」の 2 つ）。知らせの決定は、空きと時刻を引数に取る純粋な関数で、判定表が値を渡す。
  - 文面。事実だけ: どのディレクトリが載っているファイルシステムか・空き・全体・割合・線（10%）と、ハーネスは何も消さないこと。何を消すかも、コマンドも書かない。受け取った Organizer が、読んだ文はデータとして扱い、空きを増やすかを、ユーザに確認してから決める（ハーネスは `target/` を消す仕組みを持たない）。
  - 設定。`[watch] disk`（真偽値、既定 true）の 1 つ。`[watch] resources` が off なら空きを読まないので、知らせも無い。線の値と 1 時間の間隔はキーにしない。
  - 画面。知らせを送ったことを、担当の知らせと同じ形で、画面のイベントの欄に 1 行（`Mark::Info`）出す。送信が失敗したときは `Mark::Warn` で言い、やり直さない（担当の知らせと同じ。失敗を観察のたびに言い続けない）。イベントの記録（`events/`）と `harness stats` には足さない。
- 理由と却下した案:
  - ファイルで 1 回だけを保証する（予定の配信の形）: 予定の配信は、同じ回を 2 回届けないことが約束で、記録がその根拠になる。空きの知らせは、同じ状態を 2 度知らされても害が小さく、記録を足すと、clone の外の置き場とその持ち主を増やす。限界として書いて、記憶だけにした。
  - 空きが低い間、一定の間隔で繰り返し知らせる: Organizer の会話に同じ文が積み上がる。線に戻るまで 1 回にして、1 時間の間隔は、線の近くで上下するディスクの繰り返しを、1 時間に 1 通までに抑えるためだけに置く。1 時間未満で戻ってまた下回った状態を「済んだこと」にして、後から知らせない形は、低いままのディスクが次に線へ戻るまで 1 通も知らされない（0:00 に知らせ・0:20 に戻り・0:40 にまた下回って、そのまま低いと、空きが無くなるまで気付けない）ので、採らなかった。
  - 絶対値の線（空きが何 GB 未満）: ディスクの大きさで意味が変わる。色の線と同じ相対の線にして、画面の黄と知らせが同じ時に変わるようにした。
  - 知らせた後に自動で消す（`target/` の掃除など）: ハーネスは何も消さない。消す対象は clone の持ち主の判断で、ユーザに確認してから決める。
- 限界:
  - 知らせを受けるのは、watch を起動した clone のリポジトリの Organizer だけ。同じディスクを使う別のリポジトリの Organizer は、そのリポジトリで watch を動かしていなければ、知らせを受けない。
  - 同じマシンで watch が 2 つ動くと、2 通届く。watch を起動し直したときに空きがまだ低ければ、また 1 通届く。
  - 見るのは 1 つのファイルシステムだけ（→ [watch はマシンのディスクの空きを MACHINE の行の末尾に出す](#watch-はマシンのディスクの空きを-machine-の行の末尾に出す)の限界）。
  - 送信が失敗した知らせは、やり直さない。画面に警告が出るだけで、その下回りの間は、Organizer に届かない。
- 確認（Linux・WSL2・32 コア・2026-11-12、開発用の build）:
  - 判定表（`watch::core::disk_alert`・`watch::cli::disk_alert`）: 空き 9% は知らせる・10% は知らせない／下回ったままの 2 回目は知らせない／戻って 30 分後に下回ると、その時点では知らせず、そのまま低く、前の知らせから 1 時間たった観察で知らせる（1 時間たつ前に線以上に戻れば知らせない）／セッションが無いと送らず・覚えず、現れた次の観察で 1 通／空きを読めない観察は何も変えない／送信の失敗は警告で、やり直さない。
  - 実物。実行ファイルは偽の空きを受け取る手（環境変数・設定）を持たず、watch は実際の空きを読むので、`crates/agents-harness/tests/disk_alert.rs` が、空きを本当に小さくする。`unshare -rm`（権限なしの mount namespace）の中で、Organizer の clone の中のディレクトリに 2 MiB の tmpfs を載せ、1900 KiB を書いて空きを 10% 未満にし、そのディレクトリを作業ディレクトリにして実物の `harness watch` を起動する。宛先は、使い捨ての tmux サーバと偽の Claude（役割 organizer）で、`HOME`・`XDG_STATE_HOME`・`TMPDIR` は場面のもの。結果: 送り主 `harness` のメッセージが 1 通だけ届き（10 秒待っても 2 通目は無い）、本文は「ディスクの空きが少ない」と「何も消さない」を含む。同じ手順で 100 KiB しか書かない対では、12 秒待っても何も届かない。対の「低い」側を 100 KiB にして回すと、試験が落ちることを確かめた。namespace の外は何も変わらない。mount namespace が使えない環境では、試験は何も確かめずに通る（理由を標準エラー出力に出す）。
  - 空きが線以上のこのマシン（`/` の 628G / 1007G）で、使い捨ての `HOME`・状態・一時の置き場を持つ疑似端末に、開発用の build の `harness watch` を 25 秒動かした。画面の `MACHINE` の行は `ディスク 空き 628G / 1007G（62%）` を出し、「ディスクの空きの知らせ」の行は 0 件で、使い捨ての状態の下にメッセージの置き場は作られなかった。実運用の tmux のセッションと watch の pane には触っていない。

# gh を起動するときは session のバスの自動起動を止める

- 症状（実測、2026-11-13）: `crates/agents-harness/tests/disk_alert.rs` の試験が、回るたびに、session の `dbus-daemon`（`dbus-daemon --syslog --fork --print-pid 4 --print-address 6 --session`。親は init）を 2 個ずつ残した。このマシンで 153 個になり、それぞれが inotify のインスタンスを 1 つ持ち、ユーザごとの上限（`fs.inotify.max_user_instances` = 128）を使い切って、同じマシンの派生リポジトリの commit 前の検査が `Too many open files (os error 24)` で落ちた。
- 原因（実測）: 試験の watch が `gh auth token`（`GITHUB_TOKEN` が無いときの、リリースを調べる要求の token）を起動し、その `gh` が keyring を D-Bus で読もうとして、環境にバスの名指し（`DBUS_SESSION_BUS_ADDRESS` も、`XDG_RUNTIME_DIR` の `bus` の socket も）が無いので、自分で `dbus-launch --autolaunch` を起動する。daemon は `gh` のプロセスの木から外れ、`gh` が終わっても残る。実測は、試験の環境の印（`TMPDIR` に置いた一意な置き場）を持つプロセスを、10 ミリ秒ごとに読んで年表にしたもの（watch の起動の 0.76 秒後に `gh auth token`（pid 3512940）が現れ、0.81 秒後にその子の `dbus-launch`、直後に `dbus-daemon`。ほかの道具（`ssh-add -l`・`claude --version`・`codex --version`・`tmux`・`ps`・`ss`・`git`）は、同じ環境で単独に打っても増やさない）。`watch --once` は token を取る要求を出さないので増やさず、`watch` も、session のバスが在る環境（実運用）では増やさない。条件は、`gh` が token を探す環境にバスの名指しが無いこと（試験・ssh の先・cron）。`harness doctor` の GH 群も `gh` を起動するので、同じ条件で同じことが起きうる。
- 決定:
  - `gh` を起動するときは、環境にバスの名指しが無い（`DBUS_SESSION_BUS_ADDRESS` が空で、`$XDG_RUNTIME_DIR/bus` も無い）場合に限り、何も待ち受けていないアドレス（`unix:path=/nonexistent/agents-harness-no-session-bus`）を `DBUS_SESSION_BUS_ADDRESS` に渡す。keyring の読みはすぐ失敗し、`gh` は自分の設定のファイルの token へ進む。session のバスが在る環境では何も変えず、keyring に token を置く運用は変わらない。判定は `crates/agents-harness/src/process/gh.rs`（`would_autolaunch` の判定表）で、watch の token（`crates/agents-harness/src/watch/io/tool_versions/latest.rs`）と、doctor の GH 群の 2 か所（`crates/agents-harness/src/agents/doctor/gh/alerts.rs`・`crates/agents-harness/src/agents/doctor/gh/latest_run.rs`）の `gh` の起動が、同じ関数を通る。
  - 試験の置き場（`Scratch`）が終わるとき、環境がその置き場を名指す `dbus-daemon` が残っていれば、その場面を落とす（`crates/agents-harness/tests/common/mod.rs` の `leftover_dbus`。プロセスの名前で探し、読めるのはこのユーザのプロセスだけ）。漏れが、作った試験で見つかる。検査自身の判定表は `crates/agents-harness/tests/scratch_leftovers.rs`（名前が `dbus-daemon` で置き場を名指すものは見つかり、別の名前・別の置き場のものは見つからない）。
  - 却下した案: 試験だけに `DBUS_SESSION_BUS_ADDRESS` を渡す（本体は、バスの無い環境で `watch` を動かすたびに daemon を残し続ける）。pid の namespace を分けて試験の終わりに全部を終わらせる（`unshare` の中に `tmux` の世界を置く形で、本体の漏れは直らない）。`gh` を呼ばない（token が無いと GitHub の上限が 1 時間に 60 回になる）。
- 測った数字（2026-11-13、このマシン）: 数え方は、試験の前後の `pgrep -f -- '--syslog --fork --print-pid 4 --print-address 6 --session'` の pid の集合の差のうち、環境が試験の `TMPDIR`（`/tmp/lk684`。短い一意な置き場）を持つもの（ほかの clone の試験が同時に回っても混ざらない）。直す前は、`disk_alert` を 1 回回すと 2 個（2 回とも）。直した後は、3 回とも 0 個。`cargo test --locked` の全体を 1 回回して、増えたのは 0 個（3154 件が通り、失敗は 0 件）。直しを外すと、`disk_alert` の試験が、置き場の検査（`場面が session の dbus-daemon を残した`）で落ちることを確かめた。
- 限界: 検査は、置き場の終わりに残っているものを見るので、試験が終わった後に起きる漏れは見つからない。ユーザのセッションの `dbus-daemon`（`--session --address=systemd:`）と system のものは、環境が置き場を名指さないので対象外。今残っている `dbus-daemon` は、止めていない（Organizer が、ユーザに確認してから扱う）。`gh` 以外のプログラムが同じ条件で `dbus-launch` を起こす場合は、置き場の検査が、その試験で見つける。
- 出どころ: 2026-11-13。派生リポジトリの Organizer が、commit 前の検査が落ちた原因を調べて知らせた。Worker の測定と実装。

# watch の管理外のプロセスが、detached のサーバの port で応答しているときは、`up` と出し、持ち主を管理外と添える

- 症状（実測、2026-11-24、派生リポジトリの Organizer の clone、harness v2.49.1）: detached の npm script のサーバ（admin）の状態は、pid ファイルが名指すプロセスが、watch の起動したものとして生きているかだけで決まる。リポジトリ自身の手順（`dev:restart`）が、watch の外でそのサーバを起動し直すと、pid ファイルは古いものとして消され、同じ port（127.0.0.1:4321）で bun（pid 2120435、`next start admin`、作業ディレクトリはその clone）が応答していても、行は `down`、イベントログには「サーバ admin は down」が残った。その clone の `log/admin.txt` には、以前の起動の `- Local: …:4321` の行が残っていた（末尾は request の行）。
- 決定（担当の線引き。ユーザの決定ではない）:
  - 養子にしない・signal を送らない・メモに書かない。冒頭の決定（`crates/agents-harness/src/watch/io/detached_server.rs`）は崩さない。pid だけでなく、port の持ち主と作業ディレクトリを照らしても、「その停止が指すプロセス」だとは証明できない（`bun cli/dev/admin-start.ts` の子の `next start` は、`script` の名前とコマンド行が一致しない）ので、signal を送る形・引き継ぐ形は採らない。
  - 表示だけを変える。メモが自分のものを名指さないとき、次の全部が成り立つ場合に限り、行を `up` にして、持ち主の欄を `pid <番号>（watch の管理外）` にする（`DetachedServer::unmanaged`）: ① このサーバが自分の log に出した address の port がある（log の末尾 64 KiB、無ければ 4 MiB を 30 秒に 1 回まで読み、読めたものは覚える）、② その port を、このユーザのプロセスが listen している（`/proc/net/tcp`・`tcp6` の LISTEN の inode と `/proc/<pid>/fd`。`crates/agents-harness/src/watch/io/listeners.rs`）、③ そのプロセスの作業ディレクトリが、このリポジトリのルート（`/proc/<pid>/cwd`）。URL は log の address。稼働時間は出さない（起動時刻を、watch は知らない）。
  - 表示の語は `up` のまま、持ち主の欄で区別する。欄を足す・状態の語を足す（`ServerState` に変種を足す）と、dashboard の表・JSON・操作の対象（`up` なら restart・stop、`down` なら start）・build し直しの判定（`up` のサーバだけ）・イベントの文面が全部、新しい語を扱う必要が出る。管理外のものが応答しているのは `up` の事実で、「停止している」と読める表示（`down`）だけが誤りなので、持ち主の欄で足りる。
  - 操作。`stop` は、メモが無く管理外のプロセスが居るとき、警告を 1 行出して（`{id} は watch の管理外のプロセス（pid …）が動かしている。watch は停止しない`）、何も停止せず成功を返す。`restart` はそのまま起動に進む（リポジトリ自身の起動の script が、管理外のものを止めてから起動する形、派生リポジトリの `admin:start` を壊さないため）。`start` は、`up` の行に対しては何も変わらない（メモが無いので起動する）。
  - build し直し（`drift`）は、`up` のサーバだけを対象にするので、管理外のプロセスが動いているサーバも、HEAD が動けば build し直し・再起動の対象になる。再起動は、リポジトリ自身の起動の script が管理外のものを引き取る前提で、これまでの watch の外の起動の後（`down` を `up` に戻す起動し直し）と同じ結果になる。
- イベントと費用（再審査の指摘への答え、2026-11-24）:
  - イベント。`server_events` は状態が変わったときだけ書く。外での起動し直しの間に読みがあれば「サーバ `<id>` は down」と「サーバ `<id>` が up」の 2 行が出る（watch の外のプロセスが port を取るまでの間は、本当に何も応答していない）。間に読みが無ければ、`up` から `up` で何も出ない。持ち主が変わっても言わない。これを意図した読みにする: 状態は変わっておらず、違いは OWNER の欄に出る。持ち主の変化を言う行は足さない（毎秒の読みに、状態でない比較を足すことになり、`down` の行が出なくなった今、足す理由が小さい）。判定表は `an_outside_restart_shows_as_events_only_where_the_state_was_seen_to_change`（`crates/agents-harness/src/watch/io/detached_server.rs`）。
  - 費用。行は 1 秒に 1 回読む。`/proc/<pid>/fd` の全部の歩きは、このマシンの fd 35,062 個（`ls /proc/*/fd 2>/dev/null | wc -l`）で 68 ms（`cargo test -p agents-harness listeners::tests::cost_of_the_walk -- --ignored --nocapture`）。socket の表 2 つの読みは 2.7 ms、1 つのプロセスの fd だけの確認は 32 µs。だから、毎秒読むのは socket の表だけにし、listening socket の inode が前の読みと同じで、見つけたプロセスがまだそれを持つあいだは、歩きを繰り返さない（`Holder`）。見つからなかったという答えも、inode が同じなら覚える。歩きをやり直すのは、inode が変わったときと、見つけたプロセスが持たなくなったときだけ。
- build し直し。`drift` は `up` のサーバだけを build し直すので、管理外のプロセスが動かすサーバも、HEAD が動けば build し直す。pull の道（`crates/agents-harness/src/watch/cli/tree/apply.rs` は状態を見ずに `plan.restart` を再起動する）と合わせた。判定表は `a_server_run_by_a_process_outside_the_watch_is_rebuilt_when_a_change_that_matters_arrives`（効くパス・文書だけの変更の対）。
- 範囲: detached の npm script のサーバだけ。detached でない npm script のサーバ（子として起動し、watch が終われば止まる）は、管理外のプロセスが同じ port で動いていると、起動が port の取り合いで失敗する形で、`down` と読める表示にはならない（起動の失敗として出る）ので、触らない。コマンドのサーバは `probe` が状態を決めるので、そもそも起きない。
- 却下した案:
  - 管理外のプロセスを養子にして、メモに書く: 冒頭の決定に反する。pid・port・作業ディレクトリは「それが `script` の起動したもの」を証明せず、同じ port を別のものが握っても通る。
  - `ServerState` に `unmanaged` を足す: 上の理由で表示の変更が広がる。
  - 全部のプロセスのコマンド行を `script` の名前と照らす: `script` の名前（`admin:start`）と、実際のプロセス（`next start admin -p 4321`）は一致しない。
  - port を設定のキーにする: 設定で書くのは重複で、log に出た address が既に在る。
- 限界:
  - log に address が無い（一度も出していない・4 MiB の外）サーバは検出できず、従来どおり `down`。
  - port が log の address と違う port で動く管理外のものは検出できない。
  - Linux だけ（`/proc`）。ほかのOSでは従来どおり `down`。
  - 同じ作業ディレクトリの別のプロセス（人が起動した別の dev サーバ）が、その port を握ると、そのプロセスの pid が出る。管理外と添えるのはそのため。
- 確認（2026-11-24）: 判定表（`crates/agents-harness/src/watch/io/detached_server.rs`・`crates/agents-harness/src/watch/io/listeners.rs`）に、管理外のものが port を握る場合は `up` で持ち主に管理外と添え、`stop` は停止しない（警告を出し、プロセスは生きたまま）こと、と、対で、log の port を誰も握っていない・握るのは別の作業ディレクトリ・log が無い、の 3 つの例が `down` のままであることを持つ。watch が起動したものが動く例・何も動いていない例は、既存の判定表。
- 出どころ: 2026-11-24。派生リポジトリの Organizer の報告を、agents-harness の Organizer が Issue にした。Worker の線引きと実装。

# セッションの状態は型で持ち、Organizer のセッションを選ぶ規則は 1 つにする

- 症状（実測）: 2026-11-27、main の 174c347e で測った。セッションの状態は文字列（`Peer` と `AgentSessionRow` の `status: String` など）で持ち、`"idle"` との比較が試験の外の 6 か所（`crates/agents-harness/src/message/core/notify.rs`・`crates/agents-harness/src/message/io/type_in.rs`・`crates/agents-harness/src/phases/core/guard.rs`・`crates/agents-harness/src/tasks/cli/list.rs`・`crates/agents-harness/src/tasks/core/alert.rs`・`crates/agents-harness/src/watch/core/sessions/auto_restart/mod.rs`）に在った。`busy`・`waiting`・`shell`・読めない `?` も、`crates/agents-harness/src/workers/remove.rs`・`crates/agents-harness/src/watch/core/view/session_block.rs`・`crates/agents-harness/src/watch/core/watch_events.rs`・`crates/agents-harness/src/watch/core/sessions/claude.rs` などが文字列で比べていた。語を 1 つ変えると、6 か所以上を探して直す必要があり、直し漏れは compile も試験も通った。
- 決定（状態の型）: 状態は crate 直下の `session_status` の `Status`（`Busy`・`Idle`・`Waiting`・`Shell`・`Unreadable`・`NoRecord`・`Other(語)`）で持ち、比べる所はこの値で比べる。
  - ホストの記録の語を値にする所は `Status::from_host` の 1 か所で、値を語に戻す所は `Status::as_str` の 1 か所。Claude の記録は `from_host` を通り、Codex の会話の末尾の読みは `Busy`・`Idle`・`Unreadable` を直接作る。
  - 知らない語は `Other(語)` に、読んだまま持つ。idle でないので、idle を待つものは待ち続ける。並びの順は最後、表示の色は付けない。今まで文字列のまま比べて「それ以外」に落ちていた扱いと同じ。
  - 外へ出る語（`harness sessions`・`--json`・dashboard・止める文・イベントの記録）は、今までの文字列のまま。イベントの記録の `State`（保存する語彙。`unknown` を持つ）は残し、`State::of_row` が `Status` から作る（`Unreadable`・`NoRecord`・`Other` は `Unknown`）。
  - ハーネス自身の語 `no record`（`ps` だけから作った行）は `Other` の文字列でなく `NoRecord` の値にした。
- 決定（Organizer のセッションを選ぶ規則）: Organizer のセッションを選ぶのは `crates/agents-harness/src/message/core/organizer.rs` の `choose` の 1 つにし、`harness tasks report`・送り箱の届け・watch の 3 つの知らせ・`harness message send --to organizer` の全部がこれを呼ぶ。
  - 止める場合は 1 つ（`crates/agents-harness/src/message/core/pick.rs` の `pick`）: 候補が無い・複数・自分・ペインが無い。`--to` の Organizer でない名前も、同じ `pick` を通る。文は呼ぶ側のもので、既存のキーのまま。
  - 違うのは次の 2 つだけで、どちらも呼ぶ側が引数で言う。探す範囲（`Scope`）は、`report`・送り箱・watch が Organizer の clone の中、`--to organizer` が送り手の tmux セッションの中。複数のときの扱い（`Many`）は、`report`・送り箱・`--to organizer` が止めて並べ、watch の知らせが先頭を取る。ペインを求めるか（`Pane`）は、`report`・送り箱・`--to organizer` が求め、watch の知らせは求めない。
  - 置き場は `message` の core で、`pick` の隣。規則が要るのは `Peer` と経路だけで、`tasks` も `watch` も `message` を読むので、`message` と `tasks` の間の読み合いを増やさない。`OUTBOX_TO`（送り箱の宛先の名前）は `tasks` に残す。
  - 範囲を残す理由と、複数のときに watch が先頭を取る理由は、[docs/decisions/tasks.md / report の宛先と watch の知らせの宛先は、Organizer の clone の中のセッションで決める](./tasks.md#report-の宛先と-watch-の知らせの宛先はorganizer-の-clone-の中のセッションで決める)のとおり。watch がペインを求めない理由は、`relay` が先にメッセージを保留として置き場に書き、ペインの分からないセッションには Stop の hook が届けるため（[docs/decisions/message.md / 保留の通知は Claude の asyncRewake と Codex の Stop の hook で届ける](./message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける)）。
  - 今までから変わる経路は watch の 3 つの知らせだけで、変わるのは画面に言うことだけ。候補が複数のときは、前から取るのは今までどおりで、選んだことを画面へ 1 回言う（`crates/agents-harness/src/watch/cli/organizer.rs`。watch が動く間は 1 つの理由につき 1 回）。候補が無いとき・ペインの分からない候補のときは、今までどおり（無ければ黙り、ペインが無くても送る）。`harness tasks report`・送り箱・`--to organizer` の結果と文は変えない。
- 理由と却下した案: ホストの状態名は Claude Code と Codex が仕様として約束していない面で、変わる側に当たる。型にする目的は比べる所を 1 か所に集めることで、読み方そのものは変えない。
  - 知らない語を `Unreadable`（`?`）や `Unknown` に丸める（却下）: dashboard と `harness sessions` に出る語が変わる。外に出る語は変えない決まり。
  - 状態を `events::core::record::State` で持つ（却下）: 保存する語彙で、`?` と知らない語を区別しない（どちらも `unknown`）。表示では区別して出している。
  - 共有部品を `watch` の下に置く（却下）: message・tasks・phases・workers・stop・restart・events が読むので、`watch` の層を読む向きが増える。共有部品は crate の直下に置く決まりに従った。
  - 範囲も 1 つにする（却下）: `--to organizer` を clone で探す形にすると、別のリポジトリの役割付きの Organizer へ送る使い方が変わる（tasks.md の記録の却下した案）。呼ぶ側が範囲を言う形にし、選ぶ規則だけを 1 つにした。
  - watch も複数で止める（却下）: 知らせを 1 回だけ送る前提（tasks.md の記録）に反し、止めると届かないまま残る。先頭を取り、取ったことを言う形にした。
  - watch もペインの分からない候補を断る（却下）: 今は届いている知らせ（保留として書かれ、hook が届ける）が届かなくなる。ペインを求めるかは呼ぶ側が言う形にした。
  - 止める場合を各経路で持つ（却下）: 3 通りの規則が食い違った元の形。止め方は `pick` の 1 つにした。
- 確認: 判定表の置き場は tasks.md の記録の確認（2026-11-27）にある。
- 出どころ: 2026-11-27。Worker が実装し、案は Organizer が確認した（watch の複数のときの扱いは、記録の理由を残す形に Organizer が直した）。ユーザの決定（「A,Bは進めて」）による。

# watch は tick ごとの仕事を、元の値が変わるまで覚える

- 症状（実測、2026-12-05、このマシン）: 動いている `harness watch` が、止まることなく毎秒 36〜39 個以上の子プロセスを起動していた（10 秒間、5 ミリ秒ごとに `/proc/<pid>/task/*/children` を読んだ下限。コマンドを読めたものの大半は `git -C <clone> config --get remote.origin.url`）。出どころは、セッションの行ごと・tick ごとに clone の場所を決める `here_of` が、その clone と隣の clone ごとに git を起動し、設定を読んでいたこと。ほかに、増え続けるファイルを tick ごとに頭から全部読み直していた: 担当の記録（`events.jsonl`。刈らない）、`~/.claude/sessions/*.json`（生きているセッションの分かどうかに依らない）、メッセージの置き場（再起動を保留しているセッションごとに 60 秒ごと）、予定の記録（10 秒ごと）。読む量が、ファイルの大きさと、変わっていない clone の数に比例して増え、使うほど悪くなり、プロセスが一時的に持つ量の最大も上げていた。
  - 測った条件（Linux・WSL2・debug build・読むだけの測定。切り離した HOME と状態の置き場に、同じリポジトリの 9 個の clone と、`claude` の名で動く 8 個の `sleep` を置いた置き場で、`harness watch --sample 1` を 20 秒測った。マシンの実際のセッションも `ps` に見える）: 子プロセスの起動は、直す前が毎秒 44〜75 個以上（git 185〜205 個）、直した後が毎秒 2.4〜2.5 個以上（`ps`・`tmux` だけ）。セッションの読み手の thread が読むバイトは、担当の記録が 2,000 行のとき毎秒 3.57MB から 1.11MB、記録が 40,000 行（8MB）のとき毎秒 5.06MB から 1.27MB。直した後は、記録の大きさに依らない（残りは、セッションの木の `/proc` の読み）。watch 自身の CPU 時間（20 秒＋立ち上げ 8 秒）は、記録が 2,000 行のとき 205 tick から 125 tick、40,000 行のとき 409 tick から 158 tick。`watch --once --json` の担当の欄とセッションの行は、直す前と直した後で同じ。
- 決定:
  - 仕事の量を、変わっていないものに比例させない。値ごとに、何を見て変わりを知るか（元の値の変わり）と、変わってから表示に出るまでの遅れを決める。watch の外のコマンド（guard・`harness tasks`・hook・`harness message`・`harness sessions` など）は、読み方を変えない: `here_of`・`TaskLog::read`・`Store::pending_for`・`read_session_records` は、今までのまま、その場で全部読む。覚えるのは watch だけで、覚えは watch の読み手が持つ。
  - clone の場所（`here_of` の答え）: clone のルートごとに 60 秒覚える（`tasks::io::watch` の `PLACE_TTL`）。60 秒は単調な時計（`Instant`）で測る（壁時計を戻しても、答えは長く残らない）。git が一時的に失敗した答え（`origin` を読めず、無いと同じに見える）も、`here_of` が失敗と無いを返し分けないので、60 秒覚える: 見分けるには `here_of` の戻り値を変える必要があり、guard と `harness tasks` の結果に触れるため、しない。その間、その clone の行が担当を出さないことがあるだけで、1 分後に決め直す。clone を作る・消す・`origin` を書き換える・`[launch] max_workers` を変える、のどれも、表に出るまで最大 60 秒かかる。clone の役割は、1 秒ごとの事実でなく、人が clone を作るときに変わるので、1 分の遅れは足りる。`harness tasks` などは、その場で決めるので遅れない。
  - 担当の記録・予定の記録（追記だけで、刈らない）: ファイルごとに、行から畳んだ状態（`tasks::core::state::fold_into`・`schedule::core::state::fold_into`。記録全部の `fold` と同じ結果）と、読んだ位置（device・inode・バイト位置）を持ち（`follow`。行は持たない）、見るたびに `stat` を 1 回して、大きくなっていれば、足された行だけを、最後の行末まで読む。小さくなった・inode が変わった・消えた記録は、頭から読み直す。畳み直さない。足された行は、次の tick（表は 1 秒。担当の知らせは 15 秒。予定の事前の確認は 10 秒）に出る。書き終わっていない最後の行は、行末が書かれるまで読まない。見えない場合は、offset 以上の長さのまま行う書き換えと、消して作り直して inode を使い回した記録で、ハーネスはどちらも行わない（手で編集したときだけ）。UTF-8 でないバイトを持つ記録は、全体の `read_to_string` が失敗して空になるのと同じに、空の状態を返す（予定の、動作の前の確認と lock の下の読みは、同じく空と読んで一致する）。
  - 予定の記録の、動作の前の読みだけを、追って読む行に替える。動作ごとの、lock の下の読み直しは、そのまま全部読む（`schedule::io::deliver::run_from`）ので、古い事前の読みは、動作を 1 pass 遅らせることはあっても、2 回行わせない。
  - セッションの記録（`~/.claude/sessions/*.json`）: watch の読み手だけが通す（`SessionsReader::with_record_cache`。`harness message` や hook の読み手は、今までどおり毎回読む）。ファイルごとに、解いた記録を、`stamp::Stamp`（更新時刻・変更時刻・大きさ・inode と、読んだ時刻）と一緒に持つ。更新時刻が読みの 2 秒未満前のファイルは、時計の 1 目盛りの中の、同じ大きさの書き換えを見落とさないよう、信用せず次の回に読み直す（git が index と同じくらい新しい項目を扱うのと同じ）。ディレクトリは毎 tick 並べて `stat` し、組が変わったファイルだけを読んで解く。読めなかったファイルは覚えず、次の回にまた読む（記録でないと覚えるのは、読めて、記録でなかったときだけ）。消えたファイルは捨て、記録にならなかったファイルも、記録にならないと覚える。新しい・変わった・消えた記録は、次の tick に出る。
  - メッセージの置き場（保留の数）: ファイルごとに、数えるのに要るもの（宛先と、保留で読まれていないか）を、`Stamp` と一緒に持ち（`watch::io::pending_index`）、変わったファイルだけを読む。メッセージのファイルは、丸ごと書いて rename で差し替える（`write_private`）ので、変わったメッセージは、inode の違うファイルになる。読めなかったファイルは覚えず、次の回にまた読む（数が低いままになると、再起動の保留の判定が外れるため）。次に数える回（再起動を保留しているセッションごとに 60 秒）に出る。
  - 覚えを持つ上限: 予定の配信が覚える clone の表は、今の回にセッションが作業しているルートの分だけ（居なくなったルートは回の終わりに捨て、居るルートは捨てないので、git は聞き直さない）、場所はセッションが作業している clone の分、記録は担当のあるリポジトリの分（記録の状態は、clone ごとの担当の map で、記録の大きさには比例しない。刈らない記録の行を持ち続けない）、セッションの記録とメッセージの索引はディレクトリにあるファイルの分（消えたファイルは次の回に捨てる）。担当の知らせと予定の follower は、記録を持たなくなったリポジトリの分を、次の回に捨てる。セッションの記録の読みは、`ps` の表にない pid の記録も、`<pid>.json` を毎 tick 1 つずつ `stat` する（生きているかの判定が記録を要するため）。
  - 短い寿命のスレッドで動く watch のコードは、static の正規表現（`LazyLock<Regex>`・`OnceLock<Regex>`）を使わない。正規表現のキャッシュは、使ったスレッドごとに作られ、プロセスが終わるまで残り、新しいスレッドから使うたびに増えうる（regex-automata 0.4.18 で、1 つの正規表現につき stack 8 つ。道具のバージョンを読む正規表現は、10 分ごとの新しいスレッド 4 つから使われ、4 時間で 1.03MB になった）。今これに当たるのは、`crates/agents-harness/src/watch/core/tools.rs` の `parse_tool_version`（手の走査 `find_version`。数字は ASCII のみ）と、予定の配信の pass が新しい clone を分類するときに通る `crates/agents-harness/src/launch_layout.rs` の `worker_numbers`（手の走査 `worker_refs`）の 2 か所。長く生きるスレッドから使う正規表現（アクセスの行・dev サーバの出力・codex の設定）は、この規則の外。この規則を機械で見る検査は無い。
- 理由と却下した案: 値ごとに、遅れを許せる長さが違う。記録は追記だけなので、`stat` 1 回で変わりを正しく知れ、遅れを許さずに済む。clone の場所は、変わりを知るために git を起動する（`origin`）のが費用の元なので、時間で決めた。却下した案:
  - 場所を、`.git/config`・設定のファイル・隣のディレクトリの更新時刻で見張って、変わったときだけ決め直す: 見るものが多く（隣の clone ごとの `.git/config`・設定・配置・親ディレクトリ）、worktree と `.git` がファイルの clone で見るものが変わるので、見落としが起きる。見落とすと、clone の役割を誤って出す。1 分の遅れのほうが、読みやすく安全。
  - `here_of` 自身に覚えを持たせる: guard と `harness tasks` も使い、誤った答えが誰が push してよいかを変える。watch の外の結果は変えない（ユーザの条件）。
  - 記録を 1 本の長い寿命のハンドルで読み続ける（`tail -f` の形）: 差し替え・縮みを見分けられない。inode と大きさで見分ける形にした。
  - メッセージの置き場を、ディレクトリの更新時刻だけで見張る: ファイルの書き直し（rename）でも更新されるが、何が変わったかが分からず、結局全部読む。ファイルごとの組を持てば、変わった分だけを読める。
  - 速さのために間隔を延ばす（tick を 1 秒から延ばす）: 画面が遅くなり、仕事の量は大きさに比例したまま。
- 出どころ: 2026-12-05。ユーザの依頼（メモリの調査の中で見つかった、tick ごとの仕事の量を減らす）、Organizer の棚卸しと条件（watch の外の呼び出しの結果を変えない・局所の変更）、Worker の設計と測定。

# /proc の stat の切り方は 1 か所

- 症状（実測、main 6dbd70c4）: `/proc/<pid>/stat` の 1 行を切る所が 4 つ在った。起動時刻（`crates/agents-harness/src/watch/core/ps.rs`）・名前と親（同）・使用量（`crates/agents-harness/src/watch/core/sessions/resources.rs`）・hook を起動したセッションの起動時刻（`crates/agents-harness/src/message/io/waiter.rs`）。waiter だけが最後の `)` で、ほかは最後の `") "` で切っていた。読む所も 3 つ（`crates/agents-harness/src/watch/io/processes.rs`・`crates/agents-harness/src/watch/io/sessions/resources.rs`・waiter）に分かれ、`comm` が UTF-8 でないときの扱いが違った（processes の名前と親だけがバイト列で読んでいた）。
- 決定: crate 直下に `procstat` を置く。切る関数 `split_comm`（最後の `") "` で、名前と後ろに分ける）と、それを通る 3 つの読み（`parse_proc_start_ticks`・`parse_proc_name_and_parent`・`parse_proc_use`）は文を受け取るだけの純粋な関数で、`watch/core` が呼ぶ。2026-12-24 に、終了の途中かを読む `parse_proc_ending` を足して 4 つになった（→ [events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。機械から読むのは `procstat::read` だけで、UTF-8 でない `comm` は置き換えて読む。読み手は `watch` と `message` の 2 つの意味空間なので、crate の直下に置く。
- ふるまいの差（意図したもの）: waiter の切りが、最後の `)` から最後の `") "` に変わる。カーネルが出す行では同じで、`)` の後ろに空白が無い壊れた行では、推測した値でなく None（名前と親は空の名前と 0。`17 (init)` の名前は `init` だったものが空になる）になる。UTF-8 でない `comm` のプロセスの起動時刻と使用量は、読めずに None になっていたものが、読めるようになる。
- 理由と却下した案: 切る所を 1 つにしないと、`comm` に `") "` を含むプロセスで読み手ごとに別の欄を読む。`watch::io::processes`（`ps`・`/proc`・`kill`）は同じ主題だが、`restart`・`workers`・`skill`・`stop` を含む 5 つの module の 20 ファイルが読み、動かすと読み手の import がその全部で変わる。構造の組み替えとして別に扱うので、この決定では動かさない（別の候補）。動かすときは `procstat` の名前を変えずに、同じ主題として並べる。`crates/agents-harness/src/watch/io/processes.rs` に parser を置いたままにする案（却下）: `core` から呼べず、`message` が `watch::io` を読む向きが増える。
- 確認: 名前に空白・入れ子の括弧・`") "` を含む行を 3 つの読みが同じに切る判定表（`procstat` の `the_three_readers_cut_a_name_with_spaces_and_parentheses_at_the_same_place`）。
- 出どころ: 2026-12-05 のコード全体の検査。

# 子の出力を流す loop は process に、出力の上限は watch に置く

- 症状（実測、main 6dbd70c4）: 子の出力を行ごとに流す所が 3 つ在り、同じ値の定数（上限 200 行の `MAX_OUTPUT_LINES`・止めるまでの猶予 2 秒の `STOP_GRACE`）を 1 つずつ持った。loop は 2 つ（`crates/agents-harness/src/watch/io/stream_command.rs`・`crates/agents-harness/src/watch/io/tool_actions.rs`）で、同じ形（行を取る・終わりを見る・最後の行を取る・時間切れで止める）を書いていた。残る 1 つ（`crates/agents-harness/src/watch/cli/quota_session/send.rs`）は画面の 1 回ごとに呼ばれ、loop を持たない。行の掃除（`clean_output_line`）を通すのは `stream_command` と `crates/agents-harness/src/watch/io/script_server.rs` だけで、`tool_actions` と `send` は通さない。
- 決定: loop は `process::background::Streaming::follow`、猶予は `process::background::STOP_GRACE` に 1 つずつ置く。上限と数え方（`MAX_OUTPUT_LINES`・`OutputTally::admit`）は dashboard の決まりなので `crates/agents-harness/src/watch/core/output_cap.rs` に置き、3 つの呼び手が使う。行の掃除は、今までどおり呼び手が選ぶ（`stream_command` だけが通す）。
- 理由と却下した案: 時間切れで止めた後に、最後の行を取るか。`stream_command` は取り、`tool_actions` は取らない。`follow` は取らず、取りたい呼び手が自分で取る（ふるまいを変えない）。上限も `process` に置く案（却下）: 上限は何をイベントにするかの決まりで、runner は watch 以外の呼び手を持ちうる。掃除も `follow` に入れる案（却下）: 掃除の有無で `<cli> update` と quota の出力の見え方が変わる。掃除を 3 つに揃えるかは別の問いとして残す。
- 確認: 既存の単体テスト（名前と期待の値は変えない）と、`OutputTally` の上限の判定表。
- 出どころ: 2026-12-05 のコード全体の検査。

# mise の環境の解決は crate 直下に置く

- 症状（実測、main 6dbd70c4）: `phases`（工程コマンドの実行）が、dashboard の module の `watch::io::mise_env` と、その引数の型 `Emit`・`Mark` を読んでいた。
- 決定: 解決（`mise env` を回し、環境を `Command` に重ねる）を crate 直下の `mise_env` に移し、言うことは `Level`（警告か step か）と文で返す。`crates/agents-harness/src/watch/io/mise_env.rs` は、それをイベントの印と調子にする薄い層だけを持つ。`phases` は標準エラー出力の 1 行にする。文面の id は `watch.mise_env.` の接頭辞のまま。
- 理由と却下した案: `process` の下に置く案（却下）: `mise_env` は `pin` を読み、`pin` は `process` を読むので、`process` から `pin` へ向かう辺が増え、循環が増える。読み手は `watch` と `phases` の 2 つの意味空間なので、crate 直下に独立して置く。`phases` はなお `watch::io::sessions::SessionsReader` を読む（セッションの読みは `watch` の下に残す決定、2026-11-27）。
- 出どころ: 2026-12-05 のコード全体の検査。
- 追記: mise がツールを解決する経路の実測（mise 2026.8.10・2026-09-21）。`.config/mise.toml` と conf.d の両方にツールを書くと、`mise config ls` に
  両方のファイルが並び、`mise ls --current` は両方のツールを出す。プロジェクト側の設定が無い clone でも、conf.d だけでツールは解決する。
  プロジェクトの設定をリポジトリのルートに置く形と併用しても同じで、サブディレクトリから起動しても解決する。同じツールを両方に書くと、
  `.config/mise.toml` 側のバージョンが `mise ls --current` に出る。`mise trust --show` が untrusted のディレクトリでも、ここに挙げた経路では
  ツールが解決した。

# 検査の道具と開発用の道具の写しは、読む所を 1 つにして残りはそこを読む

- 症状（実測、main c4858460）: 検査の道具と開発用の道具に、同じ決まりの写しと、置き場の合わない部品が 6 か所あった。
  - 届けるファイルの一覧（`src/agents_harness/harness-delivery.toml`）を、`delivery::list`（`parse_ledger`・`ledger`）と、配線の検査（`crates/agents-harness/src/checks/wiring.rs` の `targets`）が、別々に TOML として読んでいた。
  - 層の向きの試験（`crates/agents-harness/src/layering.rs`）は、ファイルを最初の `#[cfg(test)]` の手前までしか読まなかった。`core`・`io` の下で `#[cfg(test)]` を持つファイル 191 本のうち、最初の `#[cfg(test)]` が本体の別のファイルを宣言するもの（`mod 名前;`）は 10 本、`use`・`fn`・`struct`・フィールドなどの項目に付いたものは 18 本（残りの 163 本は、本体が同じファイルにあるテストの module）で、その 28 本は後ろのコードを読まなかった（`crates/agents-harness/src/message/core/record.rs` は 14 行目の `#[cfg(test)] use crate::msg;` の後ろ 128 行）。ファイルの中のテストの module を見分ける読みは、大きさの検査と `rusttests` が `rusttests::test_mods` で共有し、層の向きの試験だけが文字列の検索で別に持っていた。
  - `-h` の出力を取る部品（`help_exe`・`help_output`・`help_outputs`・`output_lines`）が `crates/agents-harness/src/devtools/help_comments.rs` にあり、`commands_doc`・`command_forms` が `help_comments` を読んでいた。
  - Rust の見分け方（目印の `Cargo.toml` と拡張子 `.rs`）が、カバレッジの表（`languages::coverage::COVERAGES`）・大きさの表（`languages::size::SIZES`）・マニフェストのディレクトリの探索（`crates/agents-harness/src/size/rust/mod.rs`）に 1 つずつ書いてあった。
  - Markdown のコードの囲みを閉じる読み: `doc::check_markup::blank::blank_fences` が `doc::slug::fence_step` と同じ読みを写していた。
- 決定:
  - 配線の検査の `targets` は、`delivery::list::ledger()` が返す一覧を読む。deliver の行、続けて merge の行の順は変えない。
  - 層の向きの試験は、`rusttests::test_mods` が見つける、本体が同じファイルにある最初のテストの module の手前までを読む。`#[cfg(test)] mod 名前;` の後ろと、項目に付いた `#[cfg(test)]` の後ろは読む。
  - `-h` の出力を取る 4 つの部品は、`crates/agents-harness/src/devtools/help_output.rs` に置き、`help_comments`・`commands_doc`・`command_forms` がそこを読む。`closed_clone`・`doctor_json`・`release_rows` と同じく、入口が互いの本体を読まない形にする。
  - Rust の目印と拡張子は、`languages::RUST_MARKERS`・`languages::RUST_EXTENSIONS` に 1 か所だけ置き、カバレッジの表・大きさの表・マニフェストのディレクトリの探索が読む。`LINTERS`（拡張子から linter を決める）と `languages::node::MARKERS`（Node の言語ガード）は別の事実なので、そのままにする。
  - `blank_fences` は `fence_step` を呼ぶ。
- 答えが変わるもの（2 つ）:
  - 層の向きの試験は、ファイル 28 本（`core` 11・`io` 17）の約 1,600 行を新しく読む。新しく読んだ行に、層の向きの違反は無かった（`core`・`io` の全ファイルの結果を、前後で出して確かめた）。
  - 壊れた同梱の一覧（キーの無い行を持つもの）では、配線の検査が、今までその行を飛ばして続けていたのを、一覧が読めないものとして `delivery.ledger_unreadable` の文面で止める。同梱の一覧は他の検査でも読むので、配る版では起きない。配線の検査だけが持っていた文面（`check.wiring.ledger_unreadable`）と英語の訳は無くなった。
- 理由と却下した案:
  - 層の向きの試験を、項目に付いた `#[cfg(test)]` の項目 1 つだけを除く形にする案（却下）: 新しく読んだ行に違反が無く、今は要らない。項目の終わりを読む部品は、文書の参照の検査（`doc::check_docs::code::rust::without_unit_tests`）とカバレッジ（`coverage::scope::rust_test_ranges`）に別々にあり、`test_mods` には無い。足すかは別に決める。
  - `crates/agents-harness/src/node_checks.rs` を 4 つ（同梱の `.ts` の書き出し・`-h` の文・TypeScript のバージョンの確認・bun か登録したコマンドの起動）に分ける案（見送り）: 数える行は 283 で限度（300）の下にあり、「ファイルは 1 つの意味空間だけを持ち、意味空間が 2 つ以上で読み通せない大きさのときだけ親と子に分ける」の決まりは分けるよう求めない。
  - Markdown のコードの囲みを読む他の 3 か所（`doc::check_terms::list`・`devtools::command_forms::spans`・`delivery::rewrite::markup`）を `fence_step` に寄せる案（見送り）: 読み方が違い、寄せると答えが変わる入力がある。`check_terms::list` は囲みの開閉を記号を区別せず切り替えるので、バッククォートの囲みの中の `~~~` で閉じたと見る。`command_forms::spans` は行頭が 3 つのバッククォートの行だけを囲みと見て、`~~~` の囲みを読まない。`rewrite::markup` は字下げ 3 つまでを囲みと見て、開いた個数以上の記号で閉じる。見出しの正規表現 4 つ（`doc::slug`・`doc::check_markup::heading`・`doc::check_terms::list`・`delivery::rewrite::markup`）も、末尾の読み方が違う。
  - `test_mods` が見ない 2 つの形（`#[cfg(test)] mod 名前 {` が 1 行・`#[cfg(test)]` と `mod` の間に別の属性）は、`git ls-files '*.rs'` の中に 0 ファイルで、今は直さない。層の向きの試験もこの 2 つの形を見ないが、読む側（多く読む）に誤る。
- 確認（2026-12-06）: 層の向きの判定表に、`#[cfg(test)] mod 名前;`・`pub mod 名前;`・項目に付いた `#[cfg(test)]` の後ろの `core` から `io` を読む行を落とす例と、同じ行がテストの module の中に在るときと、ファイルの宣言のあとにテストの module が続くときを落とさない例の対を足した。切る位置を元の文字列の検索に戻すと、対の落ちる側が落ちることを確かめた。module の間の依存（変更の前は、取り込んだ main の 1973e7ba）は、`--paths` を付けない数え方が 57 module・306 組・循環の組 15 から 57 module・307 組・循環の組 15 に、`--paths` を付けた数え方が 59 module・390 組・循環の組 24 から 59 module・391 組・循環の組 24 になった。増えた 1 組は `layering` から `rusttests` で、向きは一方だけ。

# 別の clone の設定の値は `config::other` の 1 つの読みを通る

- 症状（実測、main 6dbd70c4）: 別の clone の `.config/agent-harness.toml` を、`config` を通らずに自分で読んで TOML に直す所が 6 つ在った（`crates/agents-harness/src/i18n/language.rs` の `written_repository_in` と `written_message_in`・`crates/agents-harness/src/i18n/language.rs` の `written_in`（測った時点では `crates/agents-harness/src/i18n/reply.rs` に在った）・`crates/agents-harness/src/clone_place.rs` の `max_workers_of`・`crates/agents-harness/src/githooks.rs` の `provider`・`crates/agents-harness/src/delivery/tree.rs` の `setting_on`（測った時点では `crates/agents-harness/src/agents/sync/plan/diff.rs` に在った））。置き場・節と鍵の読み方・壊れたファイルの扱いが変わると、`config` のほかに 6 か所を直すことになった。
- 決定: 5 つ（`provider` 以外）は、`config::other::written_key_at(root, 節, 鍵)` を通す。答えは、ファイルが無い・読めない・TOML でない・節が表でない・鍵が無いのどれでも None で、値の型を絞る（文字列・整数・真偽値）のは呼び手に残す。`provider` は、壊れたファイルと「何も書いていない」を分ける必要があるので、`config::other::section_at` を通す。HEAD の設定を読む 2 つ（`config::committed::section_values` と `config::other::section_at_head`）は同じ規則でなく（commit の無いリポジトリ・リポジトリでないディレクトリの答えが違う）、この決定では触らない。
- ふるまいの差（意図した 1 つ）: `provider` は、設定のパスがディレクトリのとき、以前は `Some("")`（道具なし）で、今は `None`（確認できない）。呼び手の C12 は空と None を同じ判定にし、`dev` はその状態の出力だけが変わる。ほかの答えは変えない。
- 理由と却下した案: `provider` も `written_key_at` に通す案（却下）: 壊れたファイルが「道具なし」と読まれ、書くと `.git/hooks/` の hook が動かなくなる。HEAD を読む 2 つを 1 つに揃える案（却下）: 3 つの場合の答えが変わる（別に扱う）。
- 確認: `written_key_at` と `provider` の、落ちる例（ファイルの代わりのディレクトリ・UTF-8 でない・壊れた TOML・表でない節・鍵が無い）と落ちない例の対の単体テスト。module の間の依存の数は、前後で 58 module・385 組・循環の組 24 のまま。
- 出どころ: 2026-12-05 のコード全体の検査。

# ホストのホームを答える所と Codex の記録の先頭行を読む所は 1 か所ずつにする

- 症状（実測、main 092ca6f3）: Claude Code と Codex が自分のファイル（記録・台帳・設定・credentials）を置く所（ホーム）を決める所が、読み手ごとに在った。環境変数 `CLAUDE_CONFIG_DIR` を読む読み手が 2 つ（`crates/agents-harness/src/stats/io/transcripts.rs` と `crates/agents-harness/src/workers/set/user_settings.rs`）、読まない読み手が 6 つ（`crates/agents-harness/src/watch/io/sessions/mod.rs`・`crates/agents-harness/src/skill/tmp_owners.rs`・`crates/agents-harness/src/workers/open_source.rs`・`crates/agents-harness/src/message/io/waiter.rs`・`crates/agents-harness/src/watch/io/quota/sources.rs`・`crates/agents-harness/src/restart/other/conversation.rs`）で、`HOME` が空か無いときの答えも違った（読まない読み手のうち 5 つは作業ディレクトリからの相対の `.claude`、`watch` と `user_settings` は無し）。Codex の側（`CODEX_HOME`）は 3 か所（`crates/agents-harness/src/stats/io/transcripts.rs`・`crates/agents-harness/src/watch/io/sessions/mod.rs`・`crates/agents-harness/src/launch_line.rs` の sh の行）が全部従っていた。同じ環境変数の下で、公開済みの v2.51.2 の `harness sessions` は設定していない場合と同じ 10 個のセッションを読み、`harness stats` は空のディレクトリを読んだ。Codex の記録の 1 行目（`session_meta`）を読む所も 3 つ（`crates/agents-harness/src/watch/core/sessions/codex/rollout.rs` の `parse_codex_session_meta`・`crates/agents-harness/src/recall/core/codex.rs` の `codex_meta`・`crates/agents-harness/src/recall/io/hosts.rs` の自前の読み）に分かれ、id の取り方（`id` か `session_id` か）と subagent の見分け方が違った。
- 実物の Claude Code の測定（Claude Code 2.1.337・Linux・2026-12-05）: `HOME` と `CLAUDE_CONFIG_DIR` を別のディレクトリにして起動すると、`sessions/<pid>.json`・`projects/`・`settings.json`（`/model sonnet` を打つと書かれる）・ホスト自身の設定のファイル（`~/.claude.json` に当たるもの）・`history.jsonl` は `CLAUDE_CONFIG_DIR` の下にでき、`$HOME/.claude` は作られなかった。`$HOME` の下に書かれたのは `.cache/claude`・`.config`・`.local` だけだった。`.credentials.json` は、`$CLAUDE_CONFIG_DIR` と `$HOME/.claude` の両方に置いた囮のファイルの atime で測り（ext4 の relatime・strace は使えない）、変数があれば `$CLAUDE_CONFIG_DIR` のほうだけを、変数が無ければ `$HOME/.claude` のほうだけを開いた。macOS の keychain は測っていない。同じ環境で、公開済みの `harness sessions`（`$HOME/.claude` を読む）は、生きているその Claude を「記録なし」と出した。
- 決定: ホームを答える所を、crate 直下の `host_homes` に 1 つ置く。規則は、設定していない・空の変数は与えていないものとし（`CLAUDE_CONFIG_DIR`・`CODEX_HOME`・`HOME` のどれも）、Claude のホームは「`CLAUDE_CONFIG_DIR`、無ければ `HOME/.claude`」、Codex のホームは「`CODEX_HOME`、無ければ `HOME/.codex`」。上書きも `HOME` も無ければホームは無く、読み手は何も読まない（作業ディレクトリからの相対のパスには落とさない）。値はそのまま使う（`~` を展開せず、相対の値は相対のまま）。純粋な関数 `homes_in` が変数の値を受け取り、`from_env` だけが環境を読むので、試験はプロセスの環境を読まない。ホストの記録・台帳・設定・credentials を読む 8 か所は、すべてこの答えを使う（`Transcripts::of_this_user` を通る `stats`・`recall` の取り込みと hook・doctor の T18・`crates/agents-harness/src/workers/set/running.rs` を含む）。呼べない所は 1 つで、`restart` のペインのシェルで動く `sh` の行（Codex のホームの引き方 `${CODEX_HOME:-$HOME/.codex}` が `host_homes::CODEX_HOME_SH`）。規則と式を、`sh` を空の環境で回す試験が結ぶ。違う行は 1 つで、`CODEX_HOME` が無く `HOME` が空か無いとき、規則は無しで、`sh` は `/.codex` と言う。どちらもそこに読むファイルを見つけない。これ以外のコードが、ホームを動かす 2 つの変数の名前や、`HOME` を読むファイルの `.claude`・`.codex` の名前を持たないことを、`host_homes` の走査の試験が見る（許すのは、起動した子に引き継ぐ変数の一覧と、`codex --version` に専用の `CODEX_HOME` を渡す子だけ）。
- 決定: Codex の 1 行目を読む所を、`crates/agents-harness/src/watch/core/sessions/codex/rollout.rs` の `parse_codex_session_meta` の 1 つにする（セッションの読み手は `watch` の下に残す決定、2026-11-27 のとおり）。`recall` の `codex_meta` は消し、`crates/agents-harness/src/recall/io/collect.rs` と `crates/agents-harness/src/recall/io/hosts.rs` がこれを呼ぶ。id は `id`、無ければ `session_id`（どちらも空の文字列は id でない）。`session_meta` でない行は読まない。subagent の見分け方は 1 つで、`thread_source` が `subagent`・`parent_thread_id` が在る（null でも空の文字列でもない。数や object も在るものと数える）・`source` が `subagent` の欄を持つ、のどれか。`originator` が `codex_exec` であることは subagent の信号に入れず、一覧に入れるかの `is_interactive_codex_session` だけが見る。分岐の元 `forked_from_id` は同じ読み手が持つ。行の取り方の窓は、読む所ごとに違う（`watch` は 256 KiB の次に 4 MiB の 2 段、`crates/agents-harness/src/recall/io/collect.rs` は 256 KiB、`crates/agents-harness/src/recall/io/hosts.rs` は先頭の 4 MiB）。窓は 1 つにせず、そのままにする。ローカルの 503 本の 1 行目の最長は 22,538 バイトで、どの窓にも収まる。
- ふるまいの差（意図したもの）:
  - `CLAUDE_CONFIG_DIR` を設定した環境で、`harness sessions`・`harness watch`（セッションの読みと quota の credentials）・`workers open`・`restart`・`message` の待ち・`tmp-owners` が、設定した先を読む。今までは `$HOME/.claude` を読んでいた。`stats`・`recall`・`workers set`・doctor の T18 は今までも設定した先を読む。設定していない・空の環境では、どの読み手も変わらない。
  - `HOME` が空か無く、上書きも無い環境で、`stats`・`tmp-owners`・`workers open`・`message` の待ち・`restart`・quota の credentials のファイル（`HOME` が空のとき）が読んでいた作業ディレクトリからの相対の `.claude`（`.codex`）を、読まなくなる（`watch` と `workers set` は今までも読まない）。
  - Codex の 1 行目: `session_id` だけを持つ記録を、`crates/agents-harness/src/recall/io/hosts.rs` が一覧に入れる（今までは飛ばした）。`session_meta` でない 1 行目は、`payload.id` が在っても `crates/agents-harness/src/recall/io/hosts.rs` が一覧に入れなくなる。`cwd` が空の文字列の記録の cwd は、`crates/agents-harness/src/recall/io/hosts.rs` では none になる（今は空の文字列）。`source` が `subagent` の欄を持つだけの記録を、`watch` が subagent と読み、一覧から外す。`thread_source` が `subagent` なだけの記録を、`recall` が subagent と読み、取り込まない。`parent_thread_id` が空の文字列の記録を、`recall` が subagent と読まなくなる。ローカルの 503 本には、これらの入力を持つ記録が 0 本で、どの記録も答えが変わらない。変わる向きは、`parent_thread_id` が空の文字列の行を除いて、subagent と読む側だけ。
- 文面が実際と合わなくなる所（今回は変えない）: 既定の場所を言う文面が、`CLAUDE_CONFIG_DIR` を設定した環境では実際と合わない。`crates/agents-harness/src/workers/previous.rs` の「記録が `~/.claude/projects/` の下に無い」という誤りの文、`crates/agents-harness/src/watch/core/quota/credentials.rs` の `CredentialSource::name`（credentials を探した場所として出す）、`workers` と `sessions` の help の `~/.claude`、`tmp-owners` の help の `~/.claude/sessions`。help の文は `docs/commands.md` に出る生成物なので、決まりと一緒には変えない。
- 理由と却下した案: 読み手が 6 つの意味空間（`stats`・`workers`・`watch`・`skill`・`message`・`restart`）に在り、`procstat`・`mise_env`・`worker_clone` と同じ形なので、crate の直下に置く。`watch` の下に置く案（却下）: モジュールの間の辺は増えないが、`message`・`restart` など `watch` と相互に読み合う module がさらに 1 つ `watch` を読む形になり、ホストの置き場の問いがダッシュボードの module の答えになる。`stats` の下（`Transcripts` の今の場所）に置く案（却下）: `message` と `stats`・`stats` と `watch` が相互に読み合う対が増え、24 の相互の対が 26 になる。`launch` に置く案（却下）: 起動の引数の組み立てで、意味空間が違う。ホームが無いとき相対のパスに落とす案（却下）: 作業ディレクトリの `.claude`（リポジトリの設定）を会話の記録と取り違える。1 行目の読みを新しい crate 直下の module に移す案（却下）: セッションの読み手を `watch` に置く決定のとおり、純粋な読みは `watch/core` に在り、`recall` が読む向きは既存の辺（`recall` から `watch`）の中に収まる。記録のディレクトリをたどるコード（年月日の木と `rollout-*.jsonl` の名前の照合）を 1 つにする案は、今回採らない（`fn subdirs` が 3 つ、名前の照合が 4 か所、残る）。セッションの読み手を `watch` の外へ移すことも、2026-11-27 の決定のまま行わない。
- 確認: 試験用の置き場で全部の読み手が置き換えた先を読み、変数を設定しないときは `HOME` の下を読む対（`host_homes` の `homes_in` の判定表・`harness sessions` と `tmp-owners` の統合の試験・`stats` の `Transcripts`・`workers open`・`restart`・waiter・quota のファイル・`workers set` の設定の単体の試験）。1 行目の読みは、規則の行ごとに標本を 1 つ持つ判定表（`crates/agents-harness/src/watch/core/sessions/codex/rollout.rs`）と、`recall` の側で答えが変わる行の試験（`crates/agents-harness/src/recall/io/hosts.rs`）。`CLAUDE_CONFIG_DIR` と `CODEX_HOME` を設定したシェルで回した試験が、設定した先を読まないことは、見張りのディレクトリを指して全部の試験を回し、アクセス時刻が変わらないことで見た（この変更の前は、`recall` の hook の単体の試験が `projects/` を読んでいた。直したのは、読む置き場を受け取る形にした `recall` の hook と、読むホームを持たない読み手を使う `message` の配達の単体の試験、2 つの変数を外す統合の試験の起動の補助）。子に `HOME` を渡す統合の試験が、2 つの変数を外すか環境を空にするかのどちらかをしていることは、`crates/agents-harness/tests/host_homes.rs` の走査の試験が見る。
- 出どころ: 2026-12-05。ユーザが案 A（ホームを答える所と 1 行目を読む所を 1 か所ずつにする）を選び、Organizer が置き場・規則・文面の扱いを決めた。

# 「セッションがこの clone の中で作業しているか」の規則は 1 本にし、clone のセッションの読みは watch のセッションの読みの隣に置く
- 症状（実測、main 5af8d2b1）: 作業ディレクトリが clone の中かを決める規則が 3 通りの書き方で在った。`phases::core::guard::in_clone` と `watch::core::tree_state::within` は同じ本体の文字列比較（末尾の `/` を外して、同じか `<root>/` で始まるか）、`message::core::target::Peer::works_in` は `Path::starts_with`。`crates/agents-harness/src/watch/cli/task_alerts.rs` と `crates/agents-harness/src/message/core/organizer.rs` は `Path::starts_with` を自分で書いていた。「clone の生きているセッション」を読む所も、`phases::io::sessions::seen_in` と `tmp_clean::io::owners::seen_now` の 2 つで、どちらも同じ読み・同じリンクの解き方を持ち、`seen_now` は `phases` の module の中の判定を読んでいた。
- 決定（規則）: crate 直下の `worker_clone::inside(cwd, clone)`（`Path::starts_with`、ファイルシステムには触れない）を、規則の唯一の所にする。`in_clone`・`within` は消し、`Peer::works_in` はこれを呼ぶ。`worker_clone` は「clone がどこか」と、その逆の問い（ディレクトリがどの clone か）を持つ所なので、同じ意味空間に置く。
- 決定（読み）: `watch::io::sessions::in_clone::read_in(clone)` が、セッションの読み手を 1 回読み、両側のリンクを解いて（解けないパスは書かれたまま）規則を当て、マシンの全部の行に「中か」の印を付けて返す。`phases::io::sessions::seen_in` は印が付いた行を `Seen` に写し、`tmp_clean` は同じ行を自分の `Seen` に写す。`Seen` の型は module ごとに持つ（入力の用途が違う）。`tmp_clean` から `phases` を読む組は無くなる。セッションの読み手を `watch` の外へ作り直さない（2026-11-27 の決定のまま）。読む module が増えるのでなく、既に `watch::io::sessions` を読む `phases`・`tmp_clean` が、その隣の関数を読む。
- 決定（残す読み）: `tasks::io::reset` は `phases::core::guard::{Guard, judge}` と `seen_in` を読み続ける。clone の戻しは、フェーズ（`task_accept`）と同じく「clone のセッションが全部 idle のときだけ」動く guard の 1 つで、その判定をフェーズと同じ 1 つとして読むため。`tasks` が工程の module を読む組は、フェーズのコマンドを回す所で既に在る。
- 変わった答え（意図したもの）: 作業ディレクトリが、clone と比べるパスの途中に `//` か `/./` を含む（`/w//app/x`・`/w/./app` を clone `/w/app` に対して）とき、`in_clone`・`within` は「中ではない」、今の規則は「中」と答える。`/proc` と `canonicalize` はこの形を返さないので、実際に起こるのは手で渡した値と記録の文字列だけ。拒む側（pull の guard・フェーズの guard）では、「中」が安全側。ほかの入力（`<root>`・`<root>/sub`・`<root>2`・末尾の `/`・相対パス・`/`）は、3 通りの書き方で同じ答えだった。空の clone のパス（`""`）は、`Path::starts_with` ではどの cwd も中（絶対も相対も）で、文字列の書き方では絶対パスだけが中、相対パスは外だった。渡す呼び手は居ない（全部が実在の clone のパスを渡す）ので、特別扱いは置かない。判定表（`worker_clone` の `a_directory_is_inside_a_clone_…`）に、全部の行を持つ。
- 残した所: `crates/agents-harness/src/restart/other/target.rs` と `crates/agents-harness/src/stop/members.rs` は、セッションの記録のディレクトリでなく、プロセスが返すディレクトリを、`restart` と `stop` の入口で `Path::starts_with` により手で比べている。この変更では、そのまま残した。

# 届ける側の記録の書き換えを子に分け、文字列の repr と計画の差の判定と途中の git の操作を 1 か所ずつにする

- 症状（実測、main 1973e7ba）: `crates/agents-harness/src/agents/sync/apply.rs`（380 行）が、記録の文面の書き換え（`rewrite_record`・`rewrite_language`）と、計画のファイルへの適用（`apply`・`report_applied`）の 2 つの意味空間を持っていた。`crates/agents-harness/src/agents/sync/errors.rs` の `toml_repr` が、文字列の Python の `repr` を `pytext::py_repr_str` とは別に持っていた。`crates/agents-harness/src/agents/init/plan/delivery.rs` の `same_item` が、`Plan::has_diff()` と同じ「差が在るか」の判定を自分で組み直していた（`write_groups` の一覧と `hooks_path`・`record_changed`・`language_changed`・`blocked`）。`crates/agents-harness/src/agents/sync/auto.rs` が `touched::in_progress` を `pub(crate) use` で外へ出し、`crates/agents-harness/src/workers/remove.rs` が sync の中の部品として読んでいた。この関数が答えるのは、sync が進行中かでなく、git の merge・rebase・cherry-pick・revert・bisect が clone で途中かである。
- 決定: `crates/agents-harness/src/agents/sync/apply.rs` は `apply`・`report_applied`・ファイルを書く部品を持ち、記録の文面の書き換えは子の `crates/agents-harness/src/agents/sync/apply/record.rs`（親が呼ぶ 2 関数だけを親に見せる）が持つ。呼び手の経路と文面は変えない。`toml_repr` は、文字列と表の鍵を `pytext::py_repr_str` に通す。整数・真偽値・日時・配列と表の歩きは `crates/agents-harness/src/agents/sync/errors.rs` に残す（値を歩く処理で、2 つ目の再現でない）。float は自分の枝（`{:?}`）のまま残す: `pyjson::dump::float_repr` は JSON の書き方（`NaN`・`Infinity`）で `repr` でなく、同じ規則でない。`same_item` は計画だけを受け取り `plan.has_diff()` を読む。途中の git の操作（`IN_PROGRESS` と `in_progress` を `OPERATIONS` と `operations_in_progress` に）と、`git_path` は、git が clone について答える部品として `process::git` に置く。sync の `auto` の再輸出は消す。
- ふるまいの差（意図したもの）: `toml_repr` が答えを変えるのは、`delivered` の中の入れ子の配列・表の文字列だけで、すでに壊れた記録に限る。前 → 後: `'` を含み `"` を含まない文字列の中のバックスラッシュ（`["a\b'"]` の `"a\b'"` が `"a\\b'"` に）。改行・CR・タブ（`'x<改行>y'` が `'x\ny'` に）。表示できない文字（`'<U+0001>'` が `'\x01'` に）。float・整数・真偽値の答えは変えない。`same_item` は、実際の計画（`overwrite_items` と `merge_items` が計画と 1 対 1）では答えが同じで、計画に由来しない一覧を渡す単体テストの入力だけが変わる。
- 理由と却下した案: float を `float_repr` に通す案（却下）: `1e16` が `1e+16` に、`inf` が `Infinity` に変わり、`repr` でなく JSON の書き方になる。途中の git の操作を `agents/sync` の下の別の module に置く案（却下）: git の事実を sync の下に置く形が残る。`crates/agents-harness/src/workers/remove.rs` の読みを残して再輸出を足す案（却下）: 再輸出が消えない。
- 確認: `toml_values_read_like_python_str`（変えない）と、新しい答えと変えない答えの対（`nested_strings_are_escaped_as_python_repr_and_floats_keep_their_branch`）。計画の欄ごとに `same_item(..).is_some() == !plan.has_diff()` を見る単体テスト。module の間の依存の数（`use` だけ・`--paths`・`--macros`）は、前 57 module・306 組・循環の組 15・390 組・循環の組 24・331 組・循環の組 17、後 57 module・306 組・循環の組 15・389 組・循環の組 24・331 組・循環の組 17。
- 出どころ: 2026-12-05 のコード全体の検査。

# 記録の無い claude の対話の判定は、引数が読めるところでは引数で決め、text は最初の test と読めないときの代わりにする

- 症状（実測、2026-12-06）: 記録（`sessions/<pid>.json`）の無い `claude` のプロセスが対話のセッションかを、`ps` のコマンド行の text を空白で区切った語で決めていた。印字のフラグ（`-p`・`--print`・`--print=`）が語のどこかに在れば 1 回で終わるコマンドと読むので、`--append-system-prompt` の値（Organizer の役割文は `tmux capture-pane -p` を持つ）の中の語 `-p` を印字のフラグと読み、記録の無い Organizer のプロセスが一覧にも dashboard にも載らなかった。tool の pattern・prompt の引数も同じ形で語を持つ。
- 決定: 判定を 3 段にする。
  - text が最初の test で、語の `Vec` を作らない 1 回の走査（今までと同じ費用）。`claude` でない・既知の下位コマンドが最初の引数なら否、印字の語がどこにも無ければ是。この答えは今までと同じで正確。印字の語が在るときだけ「text では決まらない」と答える。
  - 決まらないプロセスだけ、呼び手（`io`）がそのプロセスの引数を `/proc/<pid>/cmdline` から読み、純粋な関数が引数で決める。印字のフラグは、引数が `-p`・`--print` である、または `--print=` で始まるもの。役割文・tool の pattern・prompt は 1 つの引数なので、中の語は読まない。
  - 引数を読めない（`/proc` が無い macOS・間にプロセスが終わった）ときは、text で決める。`--append-system-prompt`・`--system-prompt` より前の印字の語はフラグ、その後ろは値の語として読む。
- 限界: `/proc` が無いマシンでは、system prompt のオプションの後ろに印字のフラグを置いた 1 回で終わるコマンドが、セッションと読まれる。watcher 自身が送る形（`claude -p --setting-sources user --model haiku <文>`）は、印字のフラグが前に在るので、どのマシンでも 1 回で終わるコマンドと読まれる。
- 理由と却下した案: `ps` は引数を空白でつなぐので、区切りは text の時点で失われ、text だけでは値の中の語とフラグを見分けられない。区切りは `/proc/<pid>/cmdline` にだけ在る。text だけで決める案（却下）: `--append-system-prompt <text> -p` を誤り、tool の pattern や prompt の中の語は直らない。全プロセスの引数を毎回読む案（却下）: サンプルごとに全プロセスで走る判定に、ファイルの読みを足す。読むのは、記録が無く text に印字の語が在る `claude` のプロセスだけにした。
- 確認: 判定表は text（決まる・決まらない）・引数（役割文・tool の pattern・prompt の中の語が是、同じ命令で印字のフラグが独立した引数なら否）・代わり（印字の語の位置）の 3 つ。実機は、`CLAUDE_CONFIG_DIR` を空のディレクトリにして `harness sessions --json` を `origin/main` と変更後で比べ、Organizer の 2 プロセスだけが `no record` で増えた。
- 出どころ: 2026-12-06 の検収の測定。Organizer の判断による。

# 統合テストの共通の道具は tests/common/ か道具だけのディレクトリに 1 つだけ置き、別の実行ファイルのディレクトリを読まない

- 症状（実測）: ハーネスのリポジトリに見える作業用の置き場を作る `harness_repo` が、統合テストの 6 ファイルに 1 つずつ在った（核は全部同じ。違うのは足すファイルだけ）。`crates/agents-harness/tests/tasks.rs` と `crates/agents-harness/tests/disk_alert.rs` は、別の実行ファイルのテストのディレクトリ（`message` と `tasks`）を `#[path]` で読んでいた。`crates/agents-harness/tests/phases.rs` は `phases` と hook の `session-start-tools` の 2 つの対象を持っていた。点検の子のうち 3 つが、兄弟の子の道具（行を作る関数・定数・偽の GitHub のサーバなど）を読んでいた。conf.d の固定したバージョンを読む関数が、2 ファイルに同じ形で在った。
- 決定:
  - 2 つ以上のファイルが使う道具は、`tests/common/` に 1 つだけ置く（`harness_repo` は、`non_harness_clone` の隣）。各ファイルは、自分に固有の足し分（足すファイル・自分の期待の値を作る関数）だけを持つ。
  - 大きく、使う実行ファイルが一部に限られる道具（偽のエージェントと世界、Organizer の clone の組み立て）は、`tests/<名前>/mod.rs` の道具だけのディレクトリにし、使う実行ファイルだけが `mod <名前>;` で読む。70 余りの実行ファイルが読む `common` には入れない（使わない実行ファイルにも、コンパイルされる未使用のコードが増えるため）。
  - 別の実行ファイルのテストのディレクトリを `#[path]` で読まない。2 つの実行ファイルが同じ道具を読むなら、上の形に出す。
  - 点検の子が兄弟の子の道具を読むときは、2 つ以上の子が使う道具（と、その道具が呼ぶもの）を、親の `support` に出す。兄弟の子に在って 1 つの子しか使わない道具は、使う子に移す。
  - 1 つのファイルが 2 つ以上のテスト対象を持つときは、対象ごとの子に分ける。子の名前は、対象の src/ のファイルの名前に合わせる。2 つ以上の子が使う道具は親に、1 つの子しか使わない道具はその子に置く。
- 変わった答え: 無い。`harness_repo` の 6 つの写しは、同じ入力（置き場の場所・ブランチ名・manifest の中身）で同じ状態を作る。違いは、足すファイルと、`git add` を 1 回で行うか 2 回で行うかだけで、できる index は同じ。固定したバージョンを読む関数は、2 つの写しが同じ本文だった。
- 残した所: 固定したバージョンを読む関数のうち、読めないときに落とすものは、呼び手が落ちることを前提にしているので、空を返す共通の読みには寄せない。固定したバージョンの文を書く関数は、出力が違うので寄せない。

# 統合テストの tmux の場・見張りの試験・固定を書く道具は共通に 1 つだけ置き、親が持つテストは子へ移す

- 症状（実測、main 91cefbcf）: tmux の使い捨てのサーバを自分のソケットで動かす場面（`Scene`）が `crates/agents-harness/tests/stop.rs`・`crates/agents-harness/tests/workers.rs`・`crates/agents-harness/tests/workers_open.rs` に 1 つずつ在り、環境の組み方・ペインの下の模擬の pid の探し方・セッションの記録の起動時刻の読み・origin と clone の用意・サーバの停止が 3 本で同じだった。`crates/agents-harness/tests/start/web.rs` にも同じ名前の `Scene` が在るが、別の形（既定のソケット・見張りなし・PATH は偽物の置き場だけ）だった。判定表が途中で終わったときの片付けの試験（`crates/agents-harness/tests/stop.rs` の `leftovers_after_kill` と、`restart` の判定表の同名の試験）は、別のプロセスで動かす代わりの起動・待ち・停止・残りの数え直しが 2 本で同じ形だった。conf.d に固定を書く 2 行の文が 9 か所、固定を読んで無ければ落ちる読みが 2 か所に在った。`crates/agents-harness/tests/restart.rs` は `restart` と `tmp-clean` の 2 つの対象を、`crates/agents-harness/tests/watch.rs` は 33 個のテストを親に持ち、`crates/agents-harness/tests/watch.rs` は `#[path]` で src の `crates/agents-harness/src/iso.rs` を読んでいた（読むと、src の単体テスト 8 本が `watch` の実行ファイルにも入る）。
- 決定:
  - 自分のソケットで動かす場は、`crates/agents-harness/tests/common/scene.rs` の `SceneCore`（一時ディレクトリ・PATH・見張りの命綱・場のコマンドの環境・サーバの読み・ペインの下の模擬の pid の探し方・停止）に核を置く。各ファイルは自分の `Scene` を持ち、核を 1 つ持って `Deref` で読む。欄（`org`・`worker`）・模擬・配置・セッションの開き方・`harness` への頼み方は各ファイルに残す。環境に 1 つ足す変数（`crates/agents-harness/tests/workers.rs` が足す、選択画面の模擬を有効にするもの）は `SceneCore::new` に渡し、場のコマンドの全部（tmux を含む）に付く。
  - `crates/agents-harness/tests/start/web.rs` の `Scene` は核を取らず、環境の土台の `scene::isolated`（PATH・HOME・`TMUX_TMPDIR` だけ）を読む。核を取ると、`SHELL`・`MOCK_DIR`・`GIT_CONFIG_*`・言語の変数が付き、この判定表が動く環境が変わるため。
  - 見張りの試験の共通部分は、`crates/agents-harness/tests/common/watchdog.rs` の `spawn_stand_in`・`wait_stand_in`・`settle`・`assert_cleaned_by_watchdog`・`RESIDUE_WAIT`・`exact_name` に置く。代わりの試験が何を開くか・何を置き場を持つと数えるか（`crates/agents-harness/tests/stop.rs` は `ps` の argv、`crates/agents-harness/tests/restart.rs` は `/proc` の argv と HOME）・落ちる例で何が残るべきか・どう停止するかは、ファイルに残す。代わりは `--exact` と名前で起動するので、名前は `exact_name(module_path!(), …)` で組み、子の module に動かしても探す名前が合う。
  - conf.d に固定を書く文は、試験が入力として書くものを `common::pin_line` 1 つにする。製品が書いたものを比べる assert は自分の文字列を持つ（期待が、場面を作る道具と同じ道具から出ないように）。`crates/agents-harness/tests/bootstrap.rs` の `pin_line` は、頭のコメントを持ち、値を TOML のまま受け取るので、別のまま残し、理由をその場所に書いた。固定を読んで無ければ落ちる読みは `common::pinned_version_strict` 1 つ（無ければ空を返す `common::pinned_version` とは答えが違うので、寄せない）。
  - テスト対象が 2 つの `crates/agents-harness/tests/restart.rs` は、`crates/agents-harness/tests/restart/` の `restart`・`tmp_clean` の 2 つの子と、両方が使う道具の `support` に分ける。33 個のテストを親に持つ `crates/agents-harness/tests/watch.rs` は、`crates/agents-harness/tests/watch/` の `watch`・`sessions`（既存）・`watch_sessions`（`watch` と `sessions` を 1 つの場面で確認する 4 つ）と `support` に分ける。親はまとまりの説明と `mod` だけを持つ。
  - `crates/agents-harness/tests/watch.rs` は src のファイルを `#[path]` で読まず、時刻の文字列は `common::iso_at`（標準ライブラリだけの、独立した写し）で作る。写しにした理由は、製品の換算をそのまま読む試験は、製品が何をしても製品と食い違わないため。結ぶ試験は `the_test_side_time_form_is_the_one_date_gives`（`date` コマンドと、エポック・うるう日・年末・ミリ秒つきの時刻で比べる）。
- 変わった答え: 無い。テストの名前は、`crates/agents-harness/tests/restart.rs` の 53 と `crates/agents-harness/tests/watch.rs` の 34 が、子の module の道（`cases::restart::`・`cases::tmp_clean::`・`cases::watch::`・`cases::watch_sessions::`）を頭に持つ形になった。関数の名前・assert の値・場面は変えていない。`watch` の実行ファイルから、src の単体テスト 8 本（`iso_clock::tests::*`）が消えた。同じ 8 本は crate の単体テスト（`iso::tests::*`）に在り、そちらで回る。足したテストは 1 本（`the_test_side_time_form_is_the_one_date_gives`）。
- 残した所: `holders`（`crates/agents-harness/tests/stop.rs` と `crates/agents-harness/tests/restart.rs` で数え方が違う）は寄せない。数え方を揃えると、判定表が数えるものが変わる。`crates/agents-harness/tests/workers.rs` と `crates/agents-harness/tests/workers_open.rs` の `Scene` の `start`・`harness`・`ask` の組は、頼む相手と待ち方が違うので寄せていない。`crates/agents-harness/tests/lib_pin.rs` の固定の文は、文面そのものを確かめる assert なので、`common::pin_line` に寄せない。
- 確認: 実装の前後の `cargo test -- --list` を比べ、`crates/agents-harness/tests/restart.rs` と `crates/agents-harness/tests/watch.rs` の名前が module の道の頭だけで変わり、ほかの実行ファイルの名前が変わらないことを確かめた。`common::iso_at` を 1 秒ずらすと、`the_test_side_time_form_is_the_one_date_gives` だけが落ちる（`watch` の棒の試験は 20 分の目盛りなので、1 秒のずれでは落ちない）。
- 出どころ: 2026-12-06。統合テストの写しと分け方の残り。Organizer が数を測り、Worker が核の範囲と、`crates/agents-harness/tests/start/web.rs` を核の外に残す理由を決めた（Organizer の確認つき）。

# 役割の語は crate 直下の role に 1 か所で書く

- 症状（実測、main 68daceb2 と 4c187953）: 役割の語（`organizer`・`worker`）を値として書いた所が、試験の外で 13〜14 ファイルに在った。定数と型が 2 か所、リテラルが 11 ファイル。全部が同じ 2 語を書いていて食い違いは無かったが、語を結ぶもの（読む 1 つの定義、食い違うと落ちる試験）は無かった。`stop`・`workers`・`watch` は、語を比べるためだけに `restart::role` を読んでいた。
- 決定: 2 語と全部の並びを、crate 直下の `role`（`crates/agents-harness/src/role.rs`）に定数 `ORGANIZER`・`WORKER`・`ALL` として 1 か所で書く。`role` は他の module を読まない（純粋な値だけなので、`core` の層も読める）。セッションの役割の値として語を使う所（役割と比べる・役割から枠・役割文のパス・設定のキーを選ぶ・記録の役割の欄に書く）は、この定数を読む。`restart::role` の `BY_ROLE`（ほかのペインを再起動できる役割）・`TARGET_ROLE`（再起動される役割）・`ROLES` は、再起動の中での意味を持つ名前なので残し、値を `role` から取る。
  - 形を変えないもの: 出力の文字、JSON のキー、設定のキー（`organizer_reply` など）、役割文のファイル名の値、担当の記録の欄の値。比べる語は、今までと同じ綴りだけを役割と読む（大文字や複数形は読まない）。
  - 語から組むものは、定義を読む: 役割文のパス（`prompts/<役割>.md`。パスを組む `role_rel` と、検査が読む役割文の並びの両方）・担当の記録の役割の欄・ペインを起動する行。役割文のファイル名は、役割の語から組まれるので、別の語彙ではない。
  - 綴りが同じだけの別の語彙は、定義を読まずに残す。残すのは、JSON のキーとしての `worker`（Worker の番号）、設定のキー（`organizer_reply` など）、`harness message send --to` の引数の文法（`organizer`・`worker:<番号>`。ユーザが打つ語で、役割の値が変わっても打つ語は変わらない）、役割ではない値（担当の記録の `Role::Harness` の `harness`）。
- 理由と却下した案: 役割の語は、起動係の行・役割文のファイル名・名乗り・再起動・メッセージの宛先・担当の記録のすべての読み手が共有する値で、2 語のどちらかが変わるときに十数か所を直さないと、片方だけが古い語を持つ。綴りの違いは compile で見つからない。意味空間を持たない値で、`restart`・`tasks`・`message`・`hooks`・`start`・`launch`・`i18n` が読むので、crate 直下の module にする。他の module を読まない形にしたのは、互いに読む組を増やさないため。
  - `restart::role` に置いて他が読む（却下）: `stop`・`workers`・`watch`・`message`・`tasks` が、語のためだけに `restart` を読む組が増える。
  - 今の形を残し、語が食い違うと落ちる試験を足す（却下）: 試験が探すのは `"worker"` のような普通の語で、JSON のキーの `"worker"` と区別するために、読む場所の一覧を試験に持つことになり、その一覧が写しになる。
  - 担当の記録の `Role` の文字列を、定義を読まずに残す（却下）: 記録の役割の欄は、起動係の行に書く語と同じ語で、`tasks/core` が読むのは純粋な `role` だけなので、層の向きを変えずに読める。記録の JSON Schema が挙げる役割の語は、既存の試験が `Role` の文字列と照らす。
- 測った数（module の間の依存、「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方）: 変更の前（main 3e4b1d3f）は、`use` だけが 57 module・307 組・循環の組 15・成分 31 module、`--paths` が 59 module・389 組・循環の組 24・成分 37 module。後は、`use` だけが 58 module・318 組・循環の組 15・成分 31 module、`--paths` が 60 module・400 組・循環の組 24・成分 37 module。増えたのは `role` を読む組だけで、消えた組は無い（`stop`・`workers`・`watch` は、語以外のものを `restart` から読む）。
- 確認: 定義の語と、定義に無い語（大文字・複数形・空）で、役割から枠・応答の言語のキー・Organizer のセッションの選び方・担当の記録の役割の読みが答えを出す対の単体テスト（`role`・`launch`・`i18n`・`message`・`tasks` の `mod tests`）。
- 出どころ: 2026-12-06。コード全体の検査の追記。役割の語を結ぶものが無いことを Organizer が見つけ、Worker が置き場と切り替える範囲を決めた。

# エージェントのプロセスと tmux の部品は crate 直下に置く

- 症状（実測、main f41fcb54）: `restart` の中に、`restart` 以外の module が読む部品が在った。`restart::agent`（このペインのエージェント。`message`・`stop`・`workers` が読む）・`restart::tmux`（ペインの問い合わせと、同じサーバかの確認。`stop`・`workers`）・`restart::server`（`TMUX` のサーバの読み。`stop`・`start`・点検の T16・SessionStart の hook）・`restart::caller` と `shown`（打った側の確認。`stop`・`workers`）・`restart::other::target` の `process_table`・`pane_agents`（`stop`・`stop::members`・`workers::panes`）と `git_out`・`first_commits`・`is_same_repository`（`watch`）。`crates/agents-harness/src/restart/record.rs` は、再起動の記録と、どのプロセスがエージェントかの見分け（`AGENTS`・`base_name`・`agent_of`・`find_agent`・`parent_pid`・`process_started_boot`。`message::io::me` が `AGENTS` を読む）の 2 つの意味空間を 1 ファイルに持っていた。同じ決まりの写しも在った: 数字だけの文字列の判定が 3 つ（`restart::tmux::digits`・`restart::server` の `digits`・`process::tmux` の `is_number`）、「git の作業ツリーの最上位」の読みが 3 か所（`restart::other::target`・`watch::cli::session_actions`・`watch::cli::auto_restart`）、`AGENT_ROLE` の読みが 4 か所（`caller::role`・`server::current_role`・`tmux::require_same_server`・`restart::own`）、「cwd が clone の中か」を `starts_with` で手で比べる所が 2 か所（`restart::other::target`・`stop::members`。規則は `worker_clone::inside`）。
- 決定（ふるまいと文面と message の id は変えない。置き場と `use` と、写しの 1 本化だけ）:
  - `agent_process`（crate 直下）: どの OS のプロセスがエージェントか。`AGENTS`・`base_name`・`agent_of`・`find_agent`・`parent_pid`・`process_started_boot`（`crates/agents-harness/src/restart/record.rs` から）・`process_table`・`pane_agents`（`restart::other::target` から）・`descends`（`restart::agent` から）。読むのは `watch::io::processes` だけ。`crates/agents-harness/src/restart/record.rs` は再起動の記録だけを持つ。
  - `own_agent`（crate 直下）: `harness restart` などの上で動いているこのペインのエージェント（`restart::agent` の移し先。`own_agent`・`find_running`・`current_pane`・`require_in_pane`・`check_codex`・`check_in_pane`・`session_env`・`sandbox_hint`・`with_hint`・環境変数の読み `env`）。`restart` の中の経路（自分のペイン・ほかのペイン・`--status`）は、これを読む。
  - `pane_caller`（crate 直下）: ほかのペインに働きかけるコマンドを打った側（`restart::caller` の移し先。`from_pane`・`require_organizer`）と、無い値の語（`shown`・`absent`）。Organizer の確認は `crate::role`（`restart::role` ではない）を読む。ペインのエージェントを見つけることと、誰が打てるかの判定は別の主題なので、`own_agent` には入れない。
  - `tmux_server`（crate 直下）: セッションを起動した tmux のサーバと、`TMUX` のソケットが今もそこへ届くか（`restart::server` の移し先）。`check_server`・`require_same_server`・`require_tmux`（`restart::tmux` から）も、ここに置く。`hooks::guard::tmux_server` と末尾の名前が同じだが、別の主題（guard の判定）で、読み手が別。
  - ペインの問い合わせ（`here`・`query`・`pane_ref`・`tmux_session`）と数字だけの判定（`is_number`）は `process::tmux` へ、`git_out`・`toplevel`・`first_commits`・`is_same_repository` は `process::git` へ移す。どちらも、その子プロセスの包みの隣にある問い合わせ。`require_tmux` は `pin::exe::which` を呼ぶので、`process` に置くと `process` と `pin` が互いに読む組になる。`tmux_server` に置いた。
  - 「git の作業ツリーの最上位」は、`config::repo_root` の関数で答えを 1 つにはできなかった（`find_root_from` は `CLAUDE_PROJECT_DIR` に従い、`.git` を名前で探す。ここで要るのは別のプロセスの cwd についての git 自身の答え）。`process::git::toplevel` を 1 つ足し、3 か所がこれを読む（待ちは `git_out` の 10 秒のまま。`git_path` は 60 秒待つ）。
  - `AGENT_ROLE` の読みは `tmux_server::current_role` の 1 つ（UTF-8 でない値は置き換えて読む）。読む名前は `role::ENV`（`AGENT_ROLE`。設定 `[session] role_env` は除いた。→ [役割を読む環境変数の名前は 1 つの定数にし、設定 `[session] role_env` は除く](./config.md#役割を読む環境変数の名前は-1-つの定数にし設定-session-role_env-は除く)）。`stop` の読みは、前の決定（呼び手の確認と計画の組み立ては 1 か所に置く）ですでに置き換えて読む形にしてある。
  - `restart::other::target` の `--worker` の確認と `stop::members::organizer_clone` の「clone の中か」は、`worker_clone::inside` を読む。どちらも両側のリンクを解いた後に `starts_with` で比べていたので、答えは変わらない。
  - 層の向きの試験（`crates/agents-harness/src/layering.rs`）に、`core` が読んではならない crate 直下の module の一覧 `MACHINE_ROOTS`（`agent_process`・`own_agent`・`pane_caller`・`tmux_server`と、時刻と暦の部品の決定で足した `clock`と、起動の行とフラグの決定（→ [起動の行とフラグ・clone の用意・作業を持っているかの判定は crate 直下に置く](#起動の行とフラグclone-の用意作業を持っているかの判定は-crate-直下に置く)）で足した `launch_line`・`launch_flags`・`clone_prepare`・`unsaved_work`。プロセス・この道具の環境・tmux・時計とタイムゾーンを読む）を 1 つの一覧にした。`clock` だけを見る分岐は持たず、一覧を読む。落ちる例（直接・波括弧の組・別の module の名前）と落ちない例（名前が似ているだけのもの・文字列・コメント・テストの module の中）を対で持つ。
- 残した所（理由）:
  - `AGENTS` の並び `["claude", "codex"]` は、`crates/agents-harness/src/restart/start_command.rs` にもう 1 つある。ホストごとの知識を 1 か所に集める作り直しは、ユーザが 2026-11-27 にしないと決めた（コード全体の検査（2026-12-05）の記録に残っている）。この並びを 1 本にするのは、その作り直しの一部なので、`AGENTS` はそのまま移し、`launch` の定数からは組み直さない。
  - `restart::role`（`ROLES`・`BY_ROLE`・`TARGET_ROLE`）は、`restart` の外の読み手が無い（語は「役割の語は crate 直下の role に 1 か所で書く」の決定で `role` に移った）。`restart::assemble`（読み手は `watch::cli::session_actions` だけ）・再起動の記録（`SessionStart` の hook だけ）・`restart::pinned`（`workers` だけ）・`restart::start_command::launches_agent`（`watch::core::sessions::auto_restart::gates` だけ）・`doc::adr_next::location` の最初の commit の読みは、読み手が 1 つで、動かさない。
  - `workers::panes`（`stop`・`start`・`restart::other::target` が読む）は、list-panes の読みの写しとあわせて別の Issue で扱う。
  - プロセスを読む `watch::io::processes` は `watch` の下に残る。新しい 4 つの module は、これと `watch::io::sessions::codex`・`watch::core::sessions::codex::invocation` を読む（`agent_process` が 1、`own_agent` が 3 か所）。`watch` の側がこの 4 つを読む形ではないので、互いに読む組は増えない。読む部品を `watch` の外へ出すのは別の候補。
- 理由と却下した案: 2 つ以上の module が読む部品は、読み手の上の層の module に置くより、読み手に共通の置き場に置く（`docs/architecture.md`「crate の module の配置」）。`restart` の中に置くと、`message`・`stop`・`workers`・`start`・点検・hook が、プロセスやペインの読みのためだけに `restart` を読む組が増える。
  - `own_agent` と `pane_caller` を 1 つにする案（却下）: エージェントを見つける手順と、誰が打てるかの判定は別の主題で、前者は `message` も読み、後者は `stop`・`workers`・`restart` が読む。
  - `require_tmux` と `check_server` を `process::tmux` に置く案（却下）: `pin` を読む（`pin` は `process` を読む）ので、`process` と `pin` が互いに読む組になる。`process::tmux` に移したのは、`pin` を読まない問い合わせだけ。
  - `AGENT_ROLE` の読みを `pane_caller` に置く案（却下）: `tmux_server` が `pane_caller` を読み返すか、役割を引数で渡す形になる。`tmux_server` が持つ `current_role` に寄せた（`pane_caller` が `tmux_server` を読む 1 方向のまま）。
- 測った数（module の間の依存、「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方）: 変更の前（時刻と暦の部品の変更を入れた main 28c1c53d）は、`use` だけが 60 module・327 組・参照 1257・循環の組 13、`--paths` が 62 module・410 組・参照 1799・循環の組 22。後は、`use` だけが 64 module・352 組・参照 1283・循環の組 12、`--paths` が 66 module・435 組・参照 1822・循環の組 21。増えた module は 4 つ、組は新しい module の読み手と読む先。互いに読む組は増えず、`message` と `restart`（use と paths の両方で 4 本と 6〜7 本）の組が消えた。向き: `message` → `restart` は 4 → 0、`stop` → `restart` は use 4・paths 8 → 0、`workers` → `restart` は 11 → 6（paths 12 → 7）、`watch` → `restart` は 5 → 3、`restart` → `watch` は 16 → 12。`tasks` → `workers`（1）と `restart` → `start`（2）は変えていない（読み手の部品は別の Issue）。
- 変わった答え: `tmux_server::current_role`（点検の T16 と SessionStart の知らせ・`harness start` が読む）は、UTF-8 でない `AGENT_ROLE` を空として読んでいたのが、置き換えて読む。ほかの答えと文面は変わらない。
- 確認: 単体テストは、移した関数と一緒に移し、名前の最後の 1 つを変えていない（移す前後の `cargo test -- --list` で、名前の最後の 1 つが 1 つも減らないことを確かめた）。層の向きの試験に上の対を足した。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の追記。Organizer が読み手の数で確かめ、Worker が置き場を決めた（Organizer の確認つき）。

# 時刻と暦の部品は crate 直下に置く

- 症状（実測、main の c547e7e8。module の間の依存は「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方で、`use` だけと `--paths` の順に書く）: 時刻と暦の部品が dashboard の module（`watch`）の下に在り、`watch` でない module が読んでいた。`watch::core::iso`（時刻の文字列とミリ秒の換算）を `watch` の外の 7 module（agents・events・message・recall・schedule・stats・tasks）が読み、`watch::io::terminal::utc_offset_minutes`（時差の読み）を recall・schedule・stats の 3 module（4 ファイル）が読んでいた。写しも在った: `localtime_r` の呼び出しが 2 つ（`crates/agents-harness/src/clock.rs` は自前の `extern "C"` と `Tm`、`crates/agents-harness/src/watch/io/terminal.rs` は `libc` 経由）、1 日のミリ秒 `DAY_MS` が 4 つ（recall の `core::plan`・stats の `core::report`・events の `io::tail` と `core::months`）と、製品のコードの中の同じ値の数字 5 か所、ローカルの時刻を分まで書く関数が 2 つ（`stats::core::fmt::local_time` と `recall::cli::out::local`）、期間のフラグ `--days`・`--since`・`--until` の読みと決まりが 2 つ（`stats::cli::args` と `recall::cli::args`。recall は `stats::cli` の `Period` と `span_of` を読んでいた）。module の数: 57 module・307 組・参照 1227・循環の組 15・強連結成分 31 module（`use` だけ）、59 module・391 組・参照 1763・循環の組 24・強連結成分 37 module（`--paths`）。
- 決定: 3 つの置き場に分ける。
  - `iso`（crate 直下。`watch::core::iso` を移した）: 純粋な暦の計算。ミリ秒と ISO の時刻の換算・暦の日付・1 日のミリ秒 `DAY_MS`・ローカルの日の始まり `day_start`・オフセットのローカルの時刻を分まで書く `local_minute`。呼び手が渡す値だけを使い、crate の何も読まない。
  - `clock`（crate 直下。今までどおり 1 ファイル）: マシンを読む部分。システムの時刻・起動からの時間・地方時の書式 `local`・時差の読み `utc_offset_minutes`（`watch::io::terminal` から移した）。`localtime_r` は `libc::localtime_r` の 1 か所の呼び出し（`local_tm`）で、自前の `extern "C"` と `Tm` は消した。`NULL` のときの答え（`local` は秒の数を文字にして返し、`utc_offset_minutes` は 0）、`/ 1_000`、`tm_gmtoff / 60` の 0 へ向かう切り捨ては、今までのまま。
  - `period`（crate 直下）: 期間のフラグの意味。`Period`・`Span`・日付の検査 `date`・日数の検査 `days`・3 つのフラグを 1 つの期間か 1 つの誤りにする `from_flags`・`span_of`。`iso` だけを読む。誤りの文面は持たず、どの誤りかだけを `Conflict` で言う。stats と recall は自分の `msg!`（`stats.*`・`recall.*`）で文面を付ける（英語の文面が 2 つで違うので、1 つの id にすると片方のコマンドの英語が変わる）。
- 決まり: `core` のファイルは `crate::clock` を読まない（`crates/agents-harness/src/layering.rs` の `MACHINE_ROOTS` に `clock` が入っていて、これが見る。`core` が読んではならない crate 直下の module の一覧は 1 つで、→ [エージェントのプロセスと tmux の部品は crate 直下に置く](#エージェントのプロセスと-tmux-の部品は-crate-直下に置く)）。`core` が読んでよいのは、マシンを読まない `iso` と `period`（と、後で足した `markdown` と `git_status`）。`clock` は、システムの時計とプロセスのタイムゾーンを読むので、`io` と `cli` が読む。`iso` と `period` は `core` と同じ規則（`io`・`cli`・`crate::clock`・プロセスの外に触れる語を読まない）に従い、`core` のディレクトリを持たないので、`crates/agents-harness/src/layering.rs` が名前（`PURE_ROOT_FILES`）で読む。
- 理由と却下した案: 共有の部品を、2 つ以上の意味空間から読まれるので crate の直下に置く、という既存の決まり（`docs/architecture.md`「crate の module の配置」）を使った。時刻の換算を `clock` の子（`clock` の下の `iso`）にする案は採らない: `core` の約 27 ファイルが `crate::clock::…` を読む形になり、純粋な読みとマシンの時計の読みが、読み手にも層の向きの試験にも区別できなくなる。`iso` を `clock` から分けると、試験の 1 つの規則（`core` は `crate::clock` を読まない）でその分けが保てる。`localtime_r` の宣言は、`libc` の決定（2026-10-16）が、手で書く構造体の配置は musl と macOS の両方を合わせる誤りの余地が大きいとした側に揃えた。`stats::cli::args::Period` を recall が読む形（recall から stats の `cli` への辺）は、`period` に出して消した。`recall::cli::out::local` は、文字の読みと「読めなければそのまま出す」を自分で持ち、書式は `iso::local_minute` を呼ぶ。
- ふるまいは変えない: 換算の結果・時差の読み・フラグの受け方と文面（id と日本語と英語）は今のまま。同じ入力で答えが違った写しは無かった（`DAY_MS` の 4 つは同じ値で、公開の範囲だけが違った。`--days` の検査は stats が `u32` で読んで範囲を見て、recall が `u64` で読んで範囲を見てから `u32` にするので、受ける入力は同じ。ローカルの時刻の書式 2 つの `[..16]` と `.chars().take(16)` は、ASCII の文字列で同じ）。
- module の数の変化（測り直し。main の f41fcb54 を土台にして、この変更を足した前後）: 58 module・318 組・参照 1244・循環の組 15・強連結成分 31 module から、60 module・327 組・参照 1257・循環の組 13・強連結成分 31 module（`use` だけ）。58 から 60 は `iso` と `period`。`--paths` は、60 module・400 組・参照 1784・循環の組 24・強連結成分 37 module から、62 module・410 組・参照 1799・循環の組 22・強連結成分 37 module。消えた組は `events -> watch` と `schedule -> watch`（どちらも `watch` と互いに読み合う組だったので、循環の組が 2 つ減った）。増えた組は `agents`・`events`・`message`・`recall`・`schedule`・`stats`・`tasks`・`watch`・`period` から `iso`、`recall`・`stats` から `period`（`--paths` ではこれに `layering` から `clock`: `crates/agents-harness/src/layering.rs` の本体の文字列 `"crate::clock"` を数えた）。`iso` と `period` は何も読み返さない（`period` は `iso` だけ）ので、組を増やして循環の組になるものは無い。
- 確認（2026-12-06）: `harness` の単体テスト・統合テストが全部通る（移した試験は名前を変えず、`clock::tests`・`iso::tests`・`period::tests` に移っただけ）。足した試験: `iso::tests` の `local_minute`（正と負のオフセット・時間で割り切れないオフセット・日の境・エポックより前）と `day_start`、`recall::cli::out` の読めない時刻、`period::tests` の `date`・`days`・`from_flags`。`iso` と `period` を `core` の規則に従わせる試験（`the_pure_root_files_read_nothing_of_the_machine`。時計・ファイル・環境・`io` を読む例が落ち、2 つのファイルと純粋な計算が通る。`period` に `crate::clock` の読みを足すと落ちることを確かめた）。`layering` の判定表に、`core` が `crate::clock` を読む例（落ちる）と、`crate::iso`・名前が `clock` で始まるだけの名前・文字列・コメント・単体テストの中（落ちない）を足した。
- 出どころ: 2026-12-05 のコード全体の検査と、2026-11-27 の調査（候補 6）。Organizer が置き場（`clock` の子にしない・`iso` と `period` を新しい module にする・`libc` の呼び出しに 1 本化する）を決めた。

# 起動の行とフラグ・clone の用意・作業を持っているかの判定は crate 直下に置く

- 症状（実測、main 37466e7e。module の間の依存は「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方で、`use` だけと `--paths` の順に書く）: `restart`・`workers`・`start` の中に、ほかの module が読む部品が在った。`restart::flags`（起動のフラグの出どころと、起動の行の形）は `restart` の外の 7 ファイルが読み（`crates/agents-harness/src/start/exec.rs`・`crates/agents-harness/src/workers/add.rs`・`crates/agents-harness/src/workers/open.rs`・`crates/agents-harness/src/workers/mod.rs`・`crates/agents-harness/src/workers/set.rs`・`crates/agents-harness/src/phases/cli/list.rs`・`crates/agents-harness/src/watch/cli/session_actions.rs`）、`start::clones` の役割文のパス `role_rel` は `start` の外の 5 ファイルが、clone の用意 `origin_url`・`prepare` は `crates/agents-harness/src/workers/add.rs` が読み、`workers::remove` の「このペイン・clone は作業を持っているか」の判定は `crates/agents-harness/src/stop/members.rs` と `crates/agents-harness/src/tasks/cli/report.rs` が読んでいた。同じ決まりの写しも在った: 「最初の入力は新しい会話にだけ付ける」の選び方が、`restart::assemble::line` と `crates/agents-harness/src/workers/open.rs` の 2 つ（同じふるまい。`crates/agents-harness/src/workers/open.rs` は、続ける会話の id が在れば最初の入力を読まず、無ければ読む）。互いに読む組は、`restart <-> start`・`start <-> workers`・`tasks <-> workers` が、これらの読みで生まれていた。数: 64 module・352 組・参照 1283・互いに読む組 12（`use` だけ）、66 module・435 組・参照 1822・互いに読む組 21（`--paths`）。
- 決定（ふるまいと文面と message の id は変えない。置き場と `use` と、選び方の 1 本化だけ）:
  - `launch_line`（crate 直下）: エージェントごとのコマンド行の形。起動の行（`launch_line`）と、動いている argv から使い回すフラグ（`agent_args`・`reused_from_argv`）。`restart::flags::command_line` を試験ごと移した。「最初の入力は新しい会話にだけ付ける」の選び方は `for_clone` の 1 つ（`restart::assemble::line` を移した）で、ペインの再起動の 3 経路（自分のペイン・Organizer が再起動するほかのペイン・dashboard と watch）と `workers open` が通る。`launch_line_with` はこの module の中だけが呼ぶ。続ける会話の id は、`crates/agents-harness/src/workers/previous.rs` の `is_conversation_id` を通るので空にならず、`workers open` の `Some(id)` と `for_clone` の空でない `session` は同じ側に入る。`workers add` と `start` は最初の入力を持たない行（`launch_line`）を呼ぶ。
  - `launch_flags`（crate 直下）: フラグの出どころ（argv の使い回しか、`[launch]` から組むか）・止める理由・Organizer の clone の決め方。`restart::flags::source` と、`restart::flags` の説明の文を移した。`launch_line` を読み、`launch_line` は読み返さない（`flags_for` が `reused_from_argv` を呼ぶ向きの 1 方向）。2 つを分けた理由は、一緒に変わるものと読み手が違うこと: `launch_line` は各エージェントのコマンド行が変わるときに変わり、`start` と `workers add` は行だけを読む。`launch_flags` は出どころの規則（基準・commit の確認・プロファイル・advisor の規則）が変わるときに変わり、`workers`・`watch`・`restart` が読む。
  - `config::committed::config_changed`: 「設定のファイルが HEAD と違うか」。同じファイルの HEAD の値を読む `launch_values` の隣に置いた。`workers`・`phases`・`restart`・`launch_flags` が読む。文面の id（`restart.config_*`）は変えない。
  - `launch::role_rel`: 役割文のパス。`harness_dir` の隣（`role_rel` はその値に `/prompts/<役割>.md` を足すだけ）。
  - `clone_prepare`（crate 直下）: Worker の clone を origin から作ること（`origin_url`・`prepare`）。`start` と `workers add` が読む。コードは移しただけで、`std::process::Command` で起動する（待ちの上限を付けない）形のまま。`process::git` の包みに替えると待ちの上限が付いてふるまいが変わる。`prepare` は進行の文（`start.preparing`）を出すので、git の包みの `process::git` には置かない。
  - `unsaved_work`（crate 直下）: 作業を持っているかの判定。エージェントの状態（`Held`・`state_hold`）と clone の状態（`Unsaved`・`clone_hold`・`clone_state`）。`workers remove`・`stop`・`tasks report` が同じ判定を取る。それぞれが言う文（`workers::remove::judge_status`・`judge_clone`）は各自に残す。
  - 層の向きの試験（`crates/agents-harness/src/layering.rs`）の `MACHINE_ROOTS`（`core` が読んではならない crate 直下の module の 1 つの一覧）に、`launch_line`・`launch_flags`・`clone_prepare`・`unsaved_work` を足した。`launch_line` は `for_clone` が `tasks::io::watch::first_prompt`（後続で `tasks::io::clone_task` へ移した）を読む（ほかに読むのは `agent_process::base_name` だけ。Codex の待ちは、定数の文字列を組むだけで環境を読まない）。落ちる例（直接・波括弧の組・別の名前）と落ちない例（名前が似ているだけのもの・文字列・コメント・テストの module の中）を、新しい名前で足した。
- 残した所（理由）:
  - 使い回す argv の部分（`Basis::ArgvFirst`・`agent_args`・`reused_flags`・`codex_reused_flags`・`reused_from_argv`）は、`restart` だけが使うが、`flags_for` が `reused_from_argv` を呼ぶので、`launch_line` に置いたままにした。切り分けるには `flags_for` の形を変える必要があり、「置き場と `use` だけ」の範囲を超える。後続の候補。
  - `launch::environ()` と `launch::base_env` は環境を読むが、`launch` は `MACHINE_ROOTS` に入っていない（`crates/agents-harness/src/message/core/ids.rs` が `launch::{CLAUDE, CODEX}` の定数を読むため）。記録だけで、直さない。
  - `AGENTS` の並び `["claude", "codex"]` の写しは、前の決定（エージェントのプロセスと tmux の部品）と同じ理由で触らない。
- 理由と却下した案: 2 つ以上の module が読む部品は、読み手に共通の置き場に置く（`docs/architecture.md`「crate の module の配置」）。
  - `launch/` の子（`launch::line`・`launch::flags`）にする案（却下）: 層の向きの試験は、`crate::` の後ろの最初の名前だけを見る（`paths_after`）。`launch` の下に置くと、`core` が `use crate::launch;` と書いて `launch::flags::…` を呼んでも `crate::` の path でないので見えない。`launch` 自身は、`crates/agents-harness/src/message/core/ids.rs` が定数を読むので一覧に入れられない。crate 直下の名前なら、`use` の行で見える。
  - 使い回す argv の部分を `restart` に残す案（却下）: 上のとおり `flags_for` が呼ぶ。
  - `process::git` に `origin_url`・`prepare` を置く案（却下）: 上のとおり。
  - `unsaved_work` を `session_status` と `process::git` に分ける案（却下）: 読み手は 3 つとも両方を読む（`stop`・`tasks report`・`workers remove`）。主題は「作業を持っているか」の 1 つ。
- 測った数（変更の前は上。後）: `use` だけが 68 module・373 組・参照 1296・互いに読む組 9、`--paths` が 70 module・457 組・参照 1834・互いに読む組 18。増えた module は 4 つ。互いに読む組は新しく増えず、`restart <-> start`・`start <-> workers`・`tasks <-> workers` が消えた（`--paths` も同じ 3 組）。向き（前 → 後。`use` だけ／`--paths`）: `restart` → `start` 2／2 → 0／0、`start` → `restart` 1／1 → 0／0、`workers` → `start` 2／2 → 0／0、`tasks` → `workers` 1／1 → 0／0、`workers` → `restart` 6／7 → 1／1、`stop` → `workers` 3／3 → 2／2、`watch` → `restart` 3／3 → 2／2、`watch` → `start` 1／1 → 0／0、`phases` → `restart` 0／1 → 0／0。新しい module が読む module（`--paths`）: `launch_line` → `agent_process`・`host_homes`・`launch`・`pyshlex`・`pytext`・`tasks`、`launch_flags` → `config`・`launch`・`launch_line`・`pyshlex`・`role`・`tasks`、`clone_prepare` → `pytext`、`unsaved_work` → `launch`・`process`・`session_status`。`tasks`・`workers`・`restart`・`start`・`stop`・`config`・`launch` は、この 4 つを読み返す module を持たない（`tasks` が読むのは `unsaved_work` だけで、`unsaved_work` は `tasks` を読まない）。
- 確認: 単体テストは、移した関数と一緒に移し、名前の最後の 1 つを変えていない（移す前後の `cargo test -- --list` で 3476 件 → 3477 件。足したのは `the_first_input_of_a_clone_goes_only_to_a_new_conversation` の 1 件）。`for_clone` の選び方は、試験のための継ぎ目（`line_with_first`。最初の入力を関数で渡す）を通して、続ける会話では最初の入力を問わず、新しい会話では 1 回問い、答えが無ければ最初の入力の無い行になることを、Claude と Codex の両方で見る。ふるまいは変えていない。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の追記。前の決定（エージェントのプロセスと tmux の部品）の残りの半分。Organizer が置き場の名前と、使い回す argv の部分を分けないことを確認した。

# 「どの clone で打たれたか」を決める部品は crate 直下に置く

- 症状（実測、main f7dd1489。module の間の依存は「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方）: 「このコマンドがどの clone で打たれたか」（Organizer の clone か Worker の clone か・リポジトリを表す鍵）を決める部品が `tasks` の中（`tasks::io::here`・`tasks::core::place`・`tasks::core::origin`）に在り、`tasks` の外の 9 module（`recall`・`hooks`・`phases`・`schedule`・`tmp_clean`・`watch`・`message`・`stats`・`workers`）が読んでいた。中身は clone の並びの知識で、担当の記録の知識ではない。
- 決定（ふるまいと文面と message の id は変えない。置き場と `use` だけ。移したコードは、可視性・`use`・doc comment の path を除いて 1 行ずつ同じ）:
  - `worker_clone`（crate 直下。純粋）: `Place`・`classify`・`repo_key`（`tasks::core::place` から）と、remote の URL を比べる形 `comparable`・`host`（`tasks::core::origin` から。`tasks::core::flow` も `host` を読む）を足した。試験は一緒に移した。`crates/agents-harness/src/worker_clone.rs` を層の向きの試験の `PURE_ROOT_FILES` に足し、`core` が読んでよい純粋な部品として保つ（`tmp_clean::core` と `watch::core` が `Place` を読む）。
  - `clone_place`（crate 直下。マシンを読む）: `Here`・`here`・`here_of`（`tasks::io::here` から）。隣の clone の `origin`（`process::git`）・隣の clone の設定の `[launch] max_workers`・配置のファイル・親のディレクトリの一覧を読む。層の向きの試験の `MACHINE_ROOTS` に足した（`core` は読まず、答えを引数で受け取る）。名前を `here` にしなかったのは、`here` が局所の変数名として広く使われ、依存を数える script が module でない名前として外す語だから。
  - `tasks::core::forms`（`tasks::core::place` を名前を変えた）: `parse_issue`・`one_line`。コマンドが受ける値の形で、担当の知識として `tasks` に残す。
- 残した所（後続の候補）: `clone_place` は `start::layout::{layout_rel, worker_numbers}`（隣の clone の古い配置の読み）を読む。前は `tasks` から `start` への読みだった辺が、`clone_place` から `start` への辺に替わっただけで、この決定では直さない（直した記録は「配置のパスと Worker の番号の読みは crate 直下に置く」）。
- 理由と却下した案: 2 つ以上の意味空間が読む部品は crate の直下に置く（`docs/architecture.md`「crate の module の配置」）。
  - 全部を `worker_clone` に入れる案（却下）: git・設定・ディレクトリの一覧を読む部分が入ると、`worker_clone` がマシンを読む module になり、`Place` を読む `tmp_clean::core` が層の向きの試験に落ちる。純粋な部分とマシンを読む部分は、層の向きの規則が分ける。
  - `comparable` を `clone_place` に入れる案（却下）: 純粋な URL の形で、マシンを読む module に入れると純粋な読み手が読めなくなる。
- 測った数（`use` だけ、`--paths`、`--macros`、両方の順。前は main f7dd1489、後はこの変更）: 69 module・378 組・参照 1304・互いに読む組 9 から 70・393・1312・8。71・463・1846・18 から 72・479・1859・18。70・410・1784・11 から 71・425・1792・10。両方を付けた形は、71・493・2359・21 から 72・509・2372・21。増えた module は `clone_place` の 1 つ。`tasks` を読む module は、`use` だけで 11 module・48 参照から 9 module・27 参照になり、`phases`・`schedule` は `tasks` を読まなくなった。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の指摘。Organizer が置き場（`worker_clone` と新しい `clone_place` への分割・`comparable` を純粋な側に置く・`place` を `forms` と名付け直す）を決めた。

# git の起動と GIT_* を外す規則は process::git の 1 か所に置く

- 症状（実測、main db616f8c。数え方は、試験と fixture のファイルを除き、各ファイルの最初の `#[cfg(test)]` の `mod` から後ろを除いた）: `Command::new("git")` を持つファイルが `process` の外に 14 あり、ほかに、git を `Path::new("git")` で `process::timed` に渡すファイルが 3、git を argv の先頭に書いて doctor の runner か devtools の runner に渡すファイルが 15 あった。時間切れを持たない素の `.output()` / `.status()` が 8 か所（`start::uncommitted` 2・`devtools::release_rows`・`workers::files`・`agents::guard_cases::launch`・`checks::wiring`・`agents::doctor::h::h03`・`h04`）。`GIT_*` を外す処理は、接頭辞 `GIT_` で全部を外すものが 8 か所（`watch::io::git`・`agents::doctor::node::run`・`coverage::measure`・`size::rust::clippy`・`checks::launch`・`devtools::closed_clone`・`agents::doctor::common::spawn`・`agents::doctor::h::host::launch`）と、3 つの名前（`GIT_DIR`・`GIT_INDEX_FILE`・`GIT_WORK_TREE`）だけを外すものが 2 か所（`h03`・`h04`）あり、外す変数の一覧が所によって違った。`devtools::check_derived` は、作業用のディレクトリを `tempdir` を通さず、mode の指定も drop での削除も無く作っていた。
- 決定: `process::git` が、git の環境変数の規則（`is_git_variable`: 名前が `GIT_` で始まる。`GITHUB_*` は含まない）、除く操作（`remove_git_variables`。名前の一覧を渡す `remove_git_variables_among` は試験のため）、`Command::new("git")` を書く唯一の場所（`command`: 環境を引き継ぐ。`command_clean`: `GIT_*` を除く）、`GIT_*` を除いて時間切れを持つ起動（`git_clean`）を持つ。`GIT_*` を外す所は全部これを読む（10 か所。`h03`・`h04` も接頭辞の規則になった）。包みの `git`・`git_in` は、今までどおり `GIT_*` を引き継ぐ（派生リポジトリの commit 前の検査は、hook が渡す `GIT_INDEX_FILE` で index を読む）。起動を次の 4 つに分けた。
  - 包みを通す（時間切れを足す）: `start::uncommitted` の 2 か所 20 秒（答えない git は、読めない git と同じに、HEAD と違うものも追跡していないものも無いとする）、`devtools::release_rows` 60 秒（`ls-remote` が network に問うので長くする。答えなければ失敗で出力なし）、`workers::files` の `check-ignore` 20 秒（答えなければ `None`）、`agents::guard_cases::launch` の `git init` 10 秒（最善を尽くすだけ）、`h03`・`h04` は `git_clean` で 30 秒（`h03` は起動できないときと同じ止まり方、`h04` は読めない答え）。
  - 包みの組み立て `command` を通し、自分の runner で走らせる: `agents::template::git` と `merge3`（バイト列）・`checks::wiring`（blob をバイト列で読む。hook の `GIT_INDEX_FILE` を引き継ぐ。20 秒を足し、答えなければ「index から読めない」に `Command timed out after 20 seconds` を添える）・`agents::sync::auto::commit`（プロセスグループ）・`agents::sync::auto::origin` の `fetch`（プロセスグループ・`GIT_TERMINAL_PROMPT=0`）・`watch::io::git`（出力の上限 64 MiB・プロセスグループ・60・120・300 秒・`command_clean`。除いた後に `GIT_TERMINAL_PROMPT=0` を足す）。
  - 例外（`command` を通し、理由を書く）: `clone_prepare`（`git clone` の進み具合を端末へ出し、時間切れを持たない。`origin_url` も移す前のまま）、`ignored`（標準入力が、出力を読む間に thread が書く pipe）。
  - 例外（runner が任意のプログラムの argv を取り、`git` は引数）: doctor の runner（`agents::doctor::common::spawn`）と devtools の runner（`devtools::closed_clone`）。理由は 2 つの runner に 1 回ずつ書く。
  - `devtools::check_derived` の作業用ディレクトリは `TempDir`（mode 0700・drop で消える・`--keep` は `keep`）にした。
- 変わるふるまい（意図したもの）: 時間切れが付いた起動は、答えない git で、今までは待ち続け、今は上の失敗の答えを返す（上の秒数）。`h03`・`h04` は、`GIT_CONFIG_GLOBAL` のような変数があっても全部除く（今までは 3 つだけ）。ユーザがそれを設定していると、仮のリポジトリはそれを使わなくなる。`check-derived` の作業用ディレクトリの mode は 0700 になり、名前の綴りが変わった。ほかは変えていない（`watch::io::git` の子の環境・上限・文面は同じ。`Spawn` の失敗の文面も同じ）。
- 理由と却下した案: 子プロセスの runner・一時ディレクトリ・git の包みを crate 直下に 1 本にした決定（→ [子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本](#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本)）の、残りの起動と、その決定が例外に挙げたものの現況。`GIT_*` の規則は、環境を読む起動が増えるたびに写されていたので、規則と除く操作を、git を知る場所に置く。
  - 包みの `git`・`git_in` が既定で `GIT_*` を除く案（却下）: `checks::wiring` と派生リポジトリの検査の `git diff --cached` は、hook の `GIT_INDEX_FILE` を読む。除くとその index でなく、リポジトリの index を読む。
  - 例外の起動も包み（`git_in`）に寄せる案（却下）: `git clone` の進み具合は端末へ出すもので、時間切れを足すと大きな clone が途中で切れる。`check-ignore --stdin` は標準入力を閉じる runner では動かない。
  - doctor と devtools の runner の `git` の呼び出しを包みへ寄せる案（却下）: doctor の runner は上限・`timed_out`・標準エラー出力の証拠を持ち、devtools の runner は閉じた環境と混ぜた出力を返す。`git` の呼び出し 15 か所は、runner の形に合わせて書いてある。寄せるなら runner の側を替える別の仕事。
  - `git status --porcelain` の行の読みを 1 か所にする仕事は、この記録に含めない（別の Issue）。
- 測った数（module の間の依存。「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方。変更の前は main db616f8c。後）: `use` だけが 68 module・373 組・参照 1298・互いに読む組 9 から、68 module・375 組・参照 1306・互いに読む組 9。`--paths` が 70 module・457 組・参照 1836・互いに読む組 18 から、70 module・459 組・参照 1851・互いに読む組 18。増えた組は `clone_prepare` → `process` と `ignored` → `process` の 2 つ（`--paths` も同じ）。`process` が読むのは `pytext` だけで変わらず、互いに読む組は増えない。
- 確認: 既存の単体テストと判定表の名前と期待の値を変えていない（`watch::io::git` の試験は、`GIT_DIR` を除く部品を `scrub` から `remove_git_variables_among` に替えただけで、期待は同じ。`start::uncommitted` の試験は `Command` の import を足した）。足した試験は 2 件（`is_git_variable` の判定表と、`command_clean` が除いた変数を `command` が除かないこと）。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の指摘を、Organizer が確かめて Issue にし、Worker が実装した。例外の線引きは、Organizer が計画を確かめて決めた。

# git status --porcelain の行の形を読む決まりは git_status の 1 か所に置く

- 症状（実測、main 3171aa17。数え方は、試験の中を除き、最初の `#[cfg(test)]` の `mod` から後ろを除いた）: `git status --porcelain` の行（`XY パス`・3 文字を飛ばす・`-z` と改行・名前の変更）を読む所が 7 か所あった。`agents::sync::stage`（改行の形）・`agents::sync::auto::touched`（`-z`）・`hooks::session_start`（`-z`）・`start::uncommitted` の 2 か所（`-z`。`A` と `??`）・`watch::core::git_output` の `parse_porcelain`（改行の形と ` -> `）・`workers::remove` の `unmerged_paths`（改行の形。衝突の 2 文字の印）。列の読みは、`chars().skip(3)`・`split_at(3)`・`strip_prefix("?? ")`・`get(3..)` と所ごとに書き方が違い、名前の変更の扱いも違った。`-z` の形の名前の変更は、`XY 新` の次に、状態の列を持たない元のパスだけの記録が続く（`R  new.txt\0old.txt\0`。git 2.x で測った）。`touched` と `session_start` は、その記録を 1 件として読み、頭の 3 文字を落としていた（元のパスの頭の 3 文字が無い値になる）。`touched` はその値を「触ったパス」に入れ、`session_start` は 1 つの名前の変更を 2 件に数えた。包みの外の git の起動も 3 か所残っていた（`doc::common::git_input`・`doc::adr_next::location` の `git_in`・`config::committed::config_changed`）。
- 決定: 行の形を読む決まりは、crate 直下の純粋なファイル `git_status` の 1 か所に置く。読み手は `parse_nul`（`-z`）と `parse_lines`（改行）で、どちらも同じ列の読み（3 文字を飛ばす。4 文字に満たない記録は落とす）で、`Entry`（2 つの列・パス・名前の変更とコピーの元のパス）を返す。`-z` は、名前の変更かコピーの次の記録を元のパスに取る。改行の形は ` -> ` で割る（名前の変更かコピーの印がある行だけ。引用符に包まれた名前の中の矢印は割らない）。引用符は外さない（git が出したままのパス）。`Entry` が `is_untracked`・`is_added`・`is_unmerged` と、触るパス全部を返す `paths` を持ち、列の読みを呼び手に写させない。`git_status` は `core` が読むので、`PURE_ROOT_FILES` に入れて、`core` と同じ規則（`io`・`cli`・マシンを読む module・プロセスの外に触れる語を読まない）に従わせる。`watch::core::git_output::parse_porcelain` は名前・戻りの型・試験を残し、`parse_lines` を読む（その後 `-z` の形を読むように替えた → [git status の未追跡の表示と diff の名前は、git の設定と名前の文字で変わらない形で読む](#git-status-の未追跡の表示と-diff-の名前はgit-の設定と名前の文字で変わらない形で読む)）。
  - 呼び手の読み: `touched` は両方のパス（名前の変更は、新しい側と元の側を、どちらも触ったパスにする）、`session_start` は新しい側だけ（1 件に 1 つ）、`stage` は両方のパス、`start::uncommitted` と `workers::remove` は今までの答え。
  - 包みの外の起動 3 か所: `config::committed` は、失敗の理由（起動の失敗と時間切れ）を残す `process::git::git_in_run`（`git_in` はこれを `ok()` にしたもの。10 秒。時間切れの文面は変えない）。`doc::adr_next::location` は、環境変数を足せる `process::git::git_with_env`（30 秒。答えなければ `None`。後に、別のリポジトリを読むので `GIT_*` を除く `git_clean_with_env` に替えた → [adr-next が origin の置き場を読む git は、環境の GIT_* を引き継がない](./docs-checks.md#adr-next-が-origin-の置き場を読む-git-は環境の-git_-を引き継がない)）。`doc::common::git_input` は、標準入力を一時ファイルから渡す自分の runner のまま、`Command::new("git")` を `process::git::command()` にした（15 秒は呼び手が渡す）。`hooks::session_start` の起動は、先の決定で既に包みを通っている。`location` 以外の 2 か所は、引き継ぐ `GIT_*` は今までどおり（包みの `git`・`git_in` と同じ）。
- 変わるふるまい（意図したもの）: `-z` の名前の変更の元のパスが、頭を 3 文字落とした値でなく、元のパスそのものになる。`touched` の戻りは、名前の変更をステージしたときに、新しい側と、頭を落とした元のパスの 2 件から、新しい側と元のパスの 2 件になる（試験では、README の名前を変えると、変更前は 2 件目が README の頭を落とした値だった）。`session_start` の汚れた変更の数は、名前の変更 1 件が 2 から 1 になる。`stage::uncommitted_records`（改行の形）は、名前の変更を 2 つのパスとして読む（以前は `旧 -> 新` の 1 つの文字列で、パスを後ろから 3 文字目まで飛ばして trim していた。trim は外した）。返す記録が変わるのは、固定ファイルから conf.d の記録への名前の変更をステージしたときだけ（以前は固定ファイルだけ、以後は両方。記録のパス指定の下では、記録の外のパスとの名前の変更は `A` か `D` になり、変わらない）。`parse_lines` は、名前の変更でない行の ` -> ` で割らない（以前の `parse_porcelain` は割った。git は、空白を含む名前を引用符に包むので、`"q -> r"` は `r"` と読まれていた）。ほかは変えていない。
- 理由と却下した案: 列の読みと名前の変更の読みを 1 か所に置かないと、`-z` の元の記録のような、形の知識の取りこぼしが所ごとに起きる（実際に 2 か所で起きていた）。
  - `process::git` に置く案（却下）: `git_status` は何も起動しない純粋な読みで、`core` が読む。子プロセスを起動する module に置くと、`core` が読めない（`core` はマシンを読む module を読まない決定）。
  - `watch::core::git_output` に置く案（却下）: 読み手が `agents`・`hooks`・`start`・`workers` にあり、別の module が `watch` の `core` を読む形になる。共有の部品は crate の直下に置く既存の決まりを使った。
  - `stage` と `watch::cli::tree::tick` を `-z` に替える案（今回は採らない。後に替えた → [git status の未追跡の表示と diff の名前は、git の設定と名前の文字で変わらない形で読む](#git-status-の未追跡の表示と-diff-の名前はgit-の設定と名前の文字で変わらない形で読む)）: 改行の形は、引用符に包まれた名前（空白・ASCII の外のバイトを含む名前）を引用符つきのまま返す。`stage` が見る `conf.d` の下に、そのような名前が在れば見落とす。今までと同じ答えにするため、git の引数は変えなかった。
  - 改行の形の読みを廃し、`-z` だけにする案（却下）: `parse_porcelain` の試験と、`stage`・`tick`・`remove` が受け取る文字列の形が変わる。
- 測った数（module の間の依存。`use crate::` だけ、最初の `#[cfg(test)]` の `mod` から後ろを除く、簡易の数え方。変更の前は main 3171aa17）: 74 module・390 組・参照 1364・互いに読む組 9 から、75 module・394 組・参照 1368・互いに読む組 9。増えた組は `agents`・`hooks`・`start`・`workers` から `git_status` の 4 つ（`watch` は `crate::git_status::` の経路で読むので、`use` の数えには入らない。`--paths` なら 5 組）。`git_status` は何も読み返さず、互いに読む組は増えない。
- 確認: `git_status` の判定表（改行の形と `-z` の形で、名前の変更・コピー・空白を含むパス・`??`・`A`・衝突の 6 種・短い記録・引用符に包まれた矢印、落ちる例と落ちない例の対）。`touched` の名前の変更の試験（変更前の読みに戻すと、元のパスが頭を落とした値になって落ちることを確かめた）。`session_start` の汚れたパスの試験。`layering` の `PURE_ROOT_FILES` が `git_status` を `core` の規則で見る。既存の試験の名前と期待の値は変えていない。
- 出どころ: 2026-12-06。git の起動を包みに集める作業の計画で、Worker が数えた残りを、Organizer が別の Issue にした。

# git status の未追跡の表示と diff の名前は、git の設定と名前の文字で変わらない形で読む

- 症状（git 2.43.0、2026-12-27）:
  - `diff.ignoreSubmodules=all` があると、submodule の中の変更が `git status` に出ない。
  - `status.showUntrackedFiles=no` があると、追跡していないファイルだけを持つ clone で `git status --porcelain` が何も出さない。`workers remove`・`stop`・`tasks report` の判定、`tasks accept` の後の clone の戻し、watch の pull の可否、セッションの頭の知らせ、`release check` の作業ツリーの項目、固定の記録の列挙が、この出力を読んでいた。
  - watch は、pull で来る名前と、server を組み立てた commit からの差分の名前を、`-z` の無い `git diff --name-only` で読んでいた。ASCII の外のバイトを含む名前は引用符に包まれて来るので、`ignore_paths` などのパスの指定に一致せず、無視するはずの変更で server を再起動した。
- 決定:
  - 作業が残っているかを読む `git status` の引数は、`git_status` の `STATUS`（`-c status.showUntrackedFiles=normal` と `-c diff.ignoreSubmodules=none`。どちらも git の既定と同じ）と `STATUS_ALL`（前者が `all`。パスを照らす読み手である watch の pull と固定の記録が使う）の 2 つに置く。
  - watch が `git diff` と `git status` から読む名前は、`-z` の形で読む。
- 理由と却下した案:
  - `--untracked-files=normal` を付ける案（却下）: submodule に届かない。設定が `no` のとき、submodule の中の追跡していないファイルは、このフラグを付けても出ない。`-c` の設定は submodule を読む子の git にも届く（測った）。
  - 全部の読み手を `all` にする案（却下）: 新しいディレクトリの中のファイルを 1 件ずつ出すので、既定の設定でも、セッションの頭の知らせと `release check` の件数が変わる。
  - `--ignore-submodules=none` を付ける案（却下）: `.gitmodules` の `ignore=` も上書きし、今は通っている clone が止まる。`-c diff.ignoreSubmodules=none` では `ignore=` は効いたままになる（測った）。
  - `diff` の側だけを `-z` にする案（却下）: watch の pull の可否は `status` の名前と `diff` の名前を照らす。片方だけ引用符を外すと、今は一致している ASCII の外の名前が一致しなくなる。
- 変わるふるまい: 既定の git の設定では、`remove`・`stop`・`report`・clone の戻しが止める clone は変わらない。watch の pull は、追跡していない新しいディレクトリの中のファイルが、来るパスと重なるとき、git の拒否を待たずに自分で見送る。
- 出どころ: 2026-12-27。diff の読み手を直した担当の報告で Worker が提案し、Organizer が別の Issue にした。`diff.ignoreSubmodules` は Worker が実装の途中で見つけ、Organizer が範囲に足した。

# git の diff の出力は git_diff の 1 か所で読み、ユーザの git の設定で形が変わらない引数を付ける

- 症状（実測、git 2.43.0、2026-12-27）: `harness coverage` は `+++ b/<path>` の見出しだけを受け付けていた。
  `diff.noprefix`・`diff.mnemonicPrefix`、または行を減らす textconv があると、変えた行が 0 行になり、判定せずに終了コード 0 で
  通った。変えた行の範囲は hunk の見出しから数えていたので、`diff.interHunkContext` が足す変えていない行も数え、
  `++ ` で始まる追加の行は見出しと読んで、そのファイルの後ろの hunk を失っていた。`diff.renames=false` は移動した
  ファイルの全部の行を追加にした。`log.showRoot=false` は、テンプレートの台帳が読む履歴から最初の commit の blob を落とした。`log.showSignature` は `git log --format` の出力に署名の確認の行を混ぜ、
  `publish-check` はそれを commit が足すファイルの名前と読んで、問題の無い push を止めた。
- 決定: unified diff を読むのは crate 直下の純粋な `git_diff` の 1 か所にする。形を固定する引数（`git_diff::FORM`）を
  持ち、hunk の終わりは見出しの行数で決め、足す行は本文の `+` の行で数える。`coverage` はさらに、移動の検出を固定し、
  属性で binary とされたソースも text として読む。`git log` の形式を読む所は `--no-show-signature` を付け、
  履歴の blob を読む所は `log.showRoot=true` を付ける。
- 理由と却下した案: 読み手が 2 つあると、片方だけが直る。却下した案: `--default-prefix`（新しい git にしか無く、
  古い git では `git diff` が失敗し、coverage は判定せずに終了コード 0 になる）、hunk の見出しの範囲で数える形のまま
  `-U0` と引数だけを足す案（`GIT_DIFF_OPTS` が context を足すと、変えていない行を数える）、`--no-relative`（知らない git は
  失敗する。`-c diff.relative=false` は、知らない git が無視する）。
- 出どころ: 2026-12-27。症状の報告と直す範囲は Organizer、引数と読み方は Worker。

# dashboard の選択の鍵は、組む所と照らす所が 1 つの型を読む

- 症状（実測）: 2026-12-06（main の b16891cd）。dashboard の選択の鍵（`server:<名前>`・`session:<pid>`・`service:<名前>`・`tool:<名前>`・`pane:<名前>`・`ssh:agent`）を、組む所が 7 か所（`crates/agents-harness/src/watch/core/targets.rs` の 6 つの `*_target`・`crates/agents-harness/src/watch/core/interaction.rs` の `toggle_focus`）、照らす所が 6 か所（`crates/agents-harness/src/watch/core/view/` の `crates/agents-harness/src/watch/core/view/blocks.rs`・`crates/agents-harness/src/watch/core/view/session_block.rs`・`crates/agents-harness/src/watch/core/view/services.rs`・`crates/agents-harness/src/watch/core/view/lines.rs` の 2 か所・`crates/agents-harness/src/watch/core/view/panes.rs`）あり、それぞれが文字列をその場で組んでいた（`ssh:agent` だけ定数 `SSH_TARGET_KEY`）。接頭辞を片方だけ変えると、compile も試験も通ったまま、カーソルが出なくなる。
- 決定: 鍵の形を `crates/agents-harness/src/watch/core/target_key.rs` の列挙型 `TargetKey` に 1 か所で書く。組む側は `to_key()`、照らす側は `is_selected(選択中の鍵)` を呼び、`gutter` は `TargetKey` を受け取る。`SSH_TARGET_KEY` は消した。鍵から識別子の部分を取り出す規則（最初の `:` の後ろ）も `id_of_key` に 1 か所で書き、`action_label`（`crates/agents-harness/src/watch/core/verbs.rs`）が呼ぶ。鍵の文字列・画面の文面・順は変えていない。
- 理由と却下した案: `view` は `crates/agents-harness/src/watch/core/targets.rs` を読めない（同じファイルが `view::pane_names_of` を読むので、`view` と `targets` が互いに読む形になる）。そのため、どちらにも読まれる葉のファイルに置いた。却下した案は、`crates/agents-harness/src/watch/core/targets.rs` に関数を置いて `view` が読む案（上の理由で循環する）。
- 確認: 単体テストの `each_kind_builds_its_documented_form`（kind ごとの形が文字列と同じ）と `only_the_key_of_the_same_kind_and_id_is_selected`（同じ kind・同じ id のときだけ選択中。別の id・別の kind・選択なしは落ちる）。既存の単体テストは変えていない。`harness watch --once` の出力は、変更の前後で時刻・CPU などの実測値の行だけが違う。module の間の依存の数は、前後で同じ（`use` だけが 69 module・377 組・参照 1302・互いに読む組 9、`--paths` が 71 module・461 組・参照 1840・互いに読む組 18。`watch` の中の変更）。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の指摘。Organizer が grep で調べ、Worker が server・pane・ssh の 3 つの種類も同じ形であることを足した。

# `--version` の出力からバージョンを読む規則は 1 つにし、Codex の process の読みもそれを通す

- 症状（実測）: 2026-12-06（main の daa99c54）。`--version` の出力からバージョンを取り出す読みが 2 つあり、決まりが違った。道具のバージョンの欄の `parse_tool_version`（`crates/agents-harness/src/watch/core/tools.rs`）は、最初に現れる数字・ドット・数字の並び（後ろに `-` か `+` の続きがあればそれも）を返す。セッションの一覧の Codex の process のバージョンの `running_version`（`crates/agents-harness/src/watch/core/sessions/codex/version.rs`）は、空白で切った語のうち、数字で始まる最後の語を返した。`codex-cli 0.174.0` と `codex-cli 0.156.0-alpha.7` では答えが同じで、`codex-cli 0.166.0 (build 4)` では前者が `0.166.0`、後者が `4)` を返した。後者の値は「遅れている」の判定（自動の再起動の候補）に使うので、出力の形が変わると、片方だけが誤ったバージョンを読む。
- 決定: 読む規則は `parse_tool_version` の 1 つにする。`running_version` は残し（Codex の行のバージョンが rollout でなく `--version` から来る理由を書く場所と、呼び先 `watch/io` を変えないため）、本体は `parse_tool_version` を呼ぶだけにした。規則は文字列の走査だけで、どちらも `watch/core` の中なので、層の向きの検査の対象は変わらない。Codex の側で答えが変わるのは、後ろに語がある出力（`codex-cli 0.166.0 (build 4)` は `4)` から `0.166.0`）・先頭に `v` が付く出力（`v0.166.0` は、以前は読めず、今は `0.166.0`）・数字だけの出力（`7` は、以前は `7` と読み、今は読めない）。読めないときの行のバージョンは無しで、「遅れている」の判定は、以前の読めない出力と同じく、遅れていないと扱う。
- 理由と却下した案: 2 つを残す理由は見つからなかった。却下した案は、数字で始まる最後の語に揃える案: tag（`rust-v0.148.0`）と `2.1.236 (Claude Code)` の形を読めず、道具の欄の読みは、置き換えた正規表現と全文字列で照合する試験で固めてある。
- 確認: 同じ出力を 2 つの読みに通して答えが同じことを、今の形・先行リリース・後ろに語がある形・`v` 付きを落ちない例に、何も出ない・バージョンが無い・数字だけを落ちる例に、対で持つ（`the_session_reader_and_the_tool_row_read_a_version_output_the_same_way`）。既存の試験の名前と期待の値は変えていない。
- 出どころ: 2026-12-06。別の Issue の計画で Worker が見つけ、Organizer がコードと実物の出力で確認した。

# 配置のパスと Worker の番号の読みは crate 直下に置く

- 症状（実測、main 2e9c01ca。`git grep -n 'start::layout'` で数えた）: `harness start` の配置（tmuxp の設定）を読む部品が `crates/agents-harness/src/start/layout.rs` にあり、`start` の外の 2 つの module が `start` を経て読んでいた。`crates/agents-harness/src/clone_place.rs` は配置のパス（`layout_rel`）と、配置が名指す Worker の番号（`worker_numbers`。`${AGENT_REPO_ROOT}<番号>` を数える）を読み、`crates/agents-harness/src/agents/sync/next.rs` は自前の配置のパス（`OWN_REL`）を読む。配置のパスと Worker の番号は `start` だけの知識ではなく、clone の並びと sync も読むので、2 つ以上の意味空間が読む部品は crate 直下に置く規則（`docs/architecture.md`「crate の module の配置」）と合わなかった。
- 決定（ふるまいと文面と message の id は変えない。置き場と `use` だけ。移したコードは、可視性・`use`・doc comment の path を除いて 1 行ずつ同じ）:
  - `launch_layout`（crate 直下。マシンを読む）: `OWN_REL`・`layout_rel`・`WORKER_REF`・`worker_refs`・`worker_numbers`。`layout_rel` が `is_file` でファイルシステムを読むので、層の向きの試験の `MACHINE_ROOTS` に挙げる。`worker_numbers` は文面だけで決まる純粋な関数のまま。数える `${AGENT_REPO_ROOT}` を埋めるのは `launch::expand`、`layout_rel` が呼ぶのは `launch::harness_dir` なので、`launch` の隣に置く。
  - `start::layout` に残す: `session_name`・`panes`・`read_layout` など、`harness start` だけが使う読み（ペインと window と session の名前、UTF-8 の検査）。
  - 読み手は、`clone_place`・`agents::sync::next`・`start`（`crates/agents-harness/src/start.rs`・`crates/agents-harness/src/start/clones.rs`・`crates/agents-harness/src/start/layout.rs`）が `launch_layout` を読む。`start` の外で `start::layout` を読むものは無くなった。
- 理由と却下した案: 2 つ以上の意味空間が読む部品は crate の直下に置く（`docs/architecture.md`「crate の module の配置」）。
  - `launch` に足す案（却下）: `launch` は、エージェントの引数を組む形・値の展開・advisor の規則という、起動のしかたが変わるときに一緒に変わる 3 つを持つ。配置のパスと番号の読みは、配置の書き方が変わるときに変わるので別の主題で、`launch_flags`・`launch_line` を `launch` から分けたのと同じ理由で分ける。
  - `start` に残して理由を書く案（却下）: `clone_place` と `agents::sync` の 2 つが `start` の中の部品を読む形は、前に `tasks` から `start` への辺を `clone_place` から `start` への辺へ移しただけの形と同じで、解消にならない。
- 測った数（`use` だけ、`--paths` の順。数え方は「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の `use` だけと `--paths` で、script は残していない。前は main 2e9c01ca）: 73 module・406 辺・399 組・互いに読む組 7 から 74 module・409 辺・402 組・互いに読む組 7。75 module・495 辺・477 組・互いに読む組 18 から 76 module・498 辺・481 組・互いに読む組 17。消えた辺は `agents` から `start`・`clone_place` から `start`、足した辺は `agents`・`clone_place`・`start` から `launch_layout`、`launch_layout` から `launch`・`pytext`。互いに読む組は増えない（`launch`・`pytext` は `launch_layout` を読まない）。
- 確認: 移した単体テスト `worker_numbers_come_from_the_layout` は名前も表の値も変えていない。足したのは `the_layout_is_the_repositorys_own_if_it_has_one_and_otherwise_the_harnesss` 1 件で、自前の配置が在る・無いを、派生リポジトリとハーネスのリポジトリのそれぞれで対にして持つ（今まで `layout_rel` 自身の単体テストは無かった）。層の向きの試験は `launch_layout` を `MACHINE_ROOTS` に含めて通る。`docs/commands.md` に差分は無い。
- 出どころ: 2026-12-06。「どの clone で打たれたか」を決める部品を crate 直下へ移した変更の後続の候補として、Worker が挙げ、Organizer が数えた。置き場（`launch_layout` と `MACHINE_ROOTS` への追加）は Organizer が決めた。

# 大きさの検査の除外の理由は、ファイルの中身を言い、c08 の `mise exec` の探し方は子に分ける

- 症状（実測、main の 6dbd70c4 と 69a403c0 で読み直した）: `[size.exempt]` の 3 行の理由「doctor の 1 つの項目の宣言と判定だけで、一緒に変わる」が、ファイルの中身と合わなかった。`crates/agents-harness/src/agents/doctor/c/c08.rs` は、項目の宣言と判定のほかに、`mise exec` の行から道具を求めて宣言と照らす部品（`mise_exec_tool`・`parse_declared`・`exec_specs`・`explain_absence`・`declared_tools`・`is_shim`・`find_through_mise` ほか。数える行で 176）を持っていた。`crates/agents-harness/src/agents/doctor/gh/workflow.rs` は workflow を字下げで読む部品だけで、`crates/agents-harness/src/agents/doctor/gh/job.rs` は GH-token の項目の job ごとの判定だけだった（どちらも宣言を持たない）。
- 決定（ふるまい・文面・message の id は変えない）:
  - `crates/agents-harness/src/agents/doctor/c/c08/exec.rs` に、上の `mise exec` の探し方（意味空間は「`mise exec` の行から道具を探して、mise の宣言と照らす」）を移した。読むのは C08 だけ（C25 と C31 は `crates/agents-harness/src/agents/doctor/c/mise.rs` で mise を読み、この部品を使わない）なので、共有の置き場は作らない。`Why` と `Found`（`installed` の欄の結果の型）は、宣言と判定も読むので `crates/agents-harness/src/agents/doctor/c/c08.rs` に残し、`crates/agents-harness/src/agents/doctor/c/c08/exec.rs` が親から読む。`crates/agents-harness/src/agents/doctor/c/c08/exec.rs` の外へ出す入口は `mise_exec_tool`・`is_shim`・`find_through_mise` と、裸の名前の入口 `explain_bare`（`Declared` を外へ出さないための薄い包み）。
  - `crates/agents-harness/src/agents/doctor/c/c08.rs` は、移したあとも数える行が 300 を超える（365）ので、除外の行は残した。残る中身は、欄の宣言・例外・理由の文・整形器の探し方の入口・`check_c08` で、どれも項目の宣言と判定なので、理由はそのまま合う。理由の文の関数は、項目の判定を言う文なので子へ分けない（行数に合わせた分割はしない）。
  - `crates/agents-harness/src/agents/doctor/gh/workflow.rs` と `crates/agents-harness/src/agents/doctor/gh/job.rs` は、意味空間が 1 つなので分けず、理由を中身に合わせた（「workflow を字下げで読む 1 つの読み取りで、一緒に変わる」「GH-token の項目の job ごとの判定 1 つで、一緒に変わる」）。
  - `crates/agents-harness/src/watch/cli/screen.rs`（`Screen` の 1 つの型とその実装）は、中身が理由と合うので変えない。`crates/agents-harness/src/agents/doctor/c/c35.rs` は除外の行を持たず（数える行が限度の下で、中身は `c35/` の `decls`・`step`・`tests` に分けてある）、直すものは無い。
- 測った数（module の間の依存、「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」の数え方。測り直しの調査のコメントに残した script）: 変更の前後で、`use` だけが 71 module・399 組・循環の組 8、`--paths` が 73 module・486 組・循環の組 18 のまま。参照は `use` だけで 1324 から 1326、`--paths` で 1879 から 1881（そのファイルが `crate::` を読む行が、`crates/agents-harness/src/agents/doctor/c/c08.rs` のテストを数えない切り方の外に出たため）。
- 確認: 単体テスト 8 本は、移した関数と一緒に `crates/agents-harness/src/agents/doctor/c/c08/exec.rs` へ移り、名前と期待の値を変えていない。`harness doctor` の出力（`--json` と `-v`）は、変更の前後で、C08 の「検査内容」の行番号（`check_c08` の位置。`c08.rs:697` から `c08.rs:421`）のほかは同じ（GH-token は、このリポジトリでは skipped）。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）で、Organizer が理由と中身の食い違いを見つけた。

# 残っていた固定のパスのリテラルを 1 つの定数に寄せる

- 症状（実測、main 8d9f17b1）: 「固定のパスのリテラルは定数 1 か所にし、ハーネス自身の定数は判定が参照してよい」の決定の後にも、`".claude/settings.json"` のリテラルが 試験の外に 12 か所（`crates/agents-harness/src/agents/doctor/c/{c01,c04,c08,c11}.rs`・`crates/agents-harness/src/agents/doctor/h/{h01,h02,h04}.rs`・`crates/agents-harness/src/agents/doctor/h/host/launch.rs`・`crates/agents-harness/src/checks/wiring.rs`・`crates/agents-harness/src/delivery/required.rs`・`crates/agents-harness/src/start/fixtures.rs`・`crates/agents-harness/src/start/uncommitted.rs`）、定数が `claude::WIRING.file` と `crates/agents-harness/src/agents/doctor/c/c08.rs` の SETTINGS_REL（定数） の 2 つ在った。`crates/agents-harness/src/start/uncommitted.rs` の `FIXED` は 4 つのパスをリテラルで持ち、うち 3 つは `pin::PATH`・`pin::CONF_D`・`record::RECORD` が在った。実行ファイルの名前の定数が `data::EXECUTABLE` と `crates/agents-harness/src/devtools/release_assets.rs` の別の定数の 2 つ在った。
- 決定: `.claude/settings.json` は `delivery::required::CLAUDE_SETTINGS`（配線の定義 `CLAUDE_WIRING`・`MERGED` と同じ場所）の 1 か所にし、`claude::WIRING.file`（`wiring!` の `$file` は expr にした）・`MERGED`・C01・C04・C08・C11・H01〜H04・`crates/agents-harness/src/checks/wiring.rs`・`start` が読む。SETTINGS_REL（定数） は除いた。`FIXED` は `pin::PATH`・`record::RECORD`・`pin::CONF_D`・`CLAUDE_SETTINGS` から組む。release_assets は定義を持たず、`data::EXECUTABLE` を別名で読む（定義は 1 つ）。
- 試験の規則: 配るパスの値そのものを確かめる試験は、リテラルを残す。定数を読む試験は、定数の値が変わっても落ちないため。値を確かめず、ファイルを置くだけの補助（`crates/agents-harness/src/start/fixtures.rs`・H01/H02 の仮のリポジトリを作る関数）は定数を読む。リテラルを残す試験のファイル: `crates/agents-harness/src/agents/sync/auto/update.rs`・`crates/agents-harness/src/agents/doctor/h/{h01,h02}.rs` の試験（読み戻して比べる行）・`crates/agents-harness/src/checks/wiring.rs` の試験・`crates/agents-harness/src/ignored/tests.rs`・`crates/agents-harness/src/start/uncommitted/tests.rs`・`crates/agents-harness/src/start/wiring/tests.rs`・`crates/agents-harness/src/start/uninitialized.rs`（試験だけがリテラルを持つ）・`crates/agents-harness/src/devtools/release_assets/archive.rs` の試験（アーカイブの中の名前 `harness`）。
- 確認: ふるまいを変えない。定数の値は置き換えたリテラルと同じで、試験の名前と期待の値は変えていない。module の間の依存の数（数え方は「module の間の依存は、数え方を決めて測り直し、後続の候補に分ける」。script は 736 のコメント）は、変更の前後で、`use` だけが 73 module・406 組・循環の組 7 のまま（参照は 1337 から 1346）、`--paths` が 75 module・495 組・循環の組 18 のまま（参照は 1894 から 1907）。
- 出どころ: 2026-12-06。コード全体の検査（2026-12-05）の指摘を、Organizer が grep で確かめた。

# temp の下の置き場は、持ち主とディレクトリの形を確認してから使う

- 症状（実測、main 3c42720d、自分だけの TMPDIR に symbolic link を置いて再現。2026-12-26）: 名前が予測できる temp のディレクトリを、持ち主も形も
  確認せずに使う所があった。`harness size` は、`agents-harness-size-<hash>` の場所の link の先の clippy の設定のファイルを上書きし、`harness doctor` は、
  `agents-harness-cache` の場所の link の先の releases の cache のファイルを上書きした。temp は全部のユーザが共有するので、別のユーザが先にディレクトリや
  link を作れる。quota のウィンドウを開ける送信は、temp の下のリポジトリ名のディレクトリでエージェントを起動した。
  - claude 2.1.358、`-p`、HOME を分けた隔離、認証なし（代わりの API）、フォルダの信頼の記録なし: cwd の `.claude/settings.json` の
    SessionStart・UserPromptSubmit・Stop の hook が、確認なしで動いた。親のディレクトリの `.claude/settings.json` の hook は動かなかった。
    cwd と親の `CLAUDE.md` は、両方とも要求に入った。`--setting-sources user` を付けると、cwd の hook は動かず、cwd と親の `CLAUDE.md` は
    どちらも入らなかった。ユーザの設定の hook と、ユーザの `CLAUDE.md`（HOME の下）は効き、ユーザの設定が別の `model` を指していても、
    `--model haiku` の要求は Haiku の名前で送られた。
  - scratchpad の下の `CLAUDE.md` は、claude が読み込まない（debug のログで確認）ので、この測定は scratchpad の外で行った。
  - Codex は測っていない。
- 決定:
  - ハーネスだけが作る置き場は、`<TMPDIR か /tmp>/agents-harness-<uid>/` の下に置き、根と中の両方が、ディレクトリ自身で、自分のもので、
    mode 0700 のときだけ使う（`crates/agents-harness/src/private_dir.rs`。message の置き場の確認を共有の部品にした）。releases の cache は
    使えなければ読まず書かず続け、size の設定は、その実行だけの一時ディレクトリに替えて続ける。
  - ほかのプログラムや前のバージョンと共有する置き場（quota の `<アプリ名>-cache`、adr-next の予約の置き場）は、パスを変えず、ディレクトリ自身で、
    自分のもので、group と他人が書けないときだけ使う。自分のものに group か他人の書き込みの権限があれば、外してから使う（umask 002 の環境で、
    前のバージョンやほかのプログラムが 0775 で作るため）。中のファイルは、自分の普通のファイルだけを読む。quota は使えなければ数値をプロセスの中だけに
    持って続け、理由を watch のイベントに 1 度出す。adr-next は、理由を出して止める。
  - quota のウィンドウを開ける送信の場所の既定は、`${XDG_CACHE_HOME:-~/.cache}/agents-harness/quota-session/<アプリ名>` にする。書いた場所も既定の
    場所も、ディレクトリ自身で、自分のもので、group と他人が書けないときだけ起動し、権限は変えない。`claude` には `--setting-sources user` を渡す。
- 理由と却下した案: 持ち主と権限の確認は、ほかのユーザがディレクトリを先に作る形と、書ける形の両方を断る。名前に uid を入れるのは、同じマシンの
  2 人目のユーザが、1 人目のディレクトリのせいで cache を使えなくなることを避けるため。前のバージョンの `agents-harness-cache` と
  `agents-harness-size-*` は、読まず、消さない。却下した案: 送信の場所を temp の下の 0700 のディレクトリにする（temp ディレクトリの直下の
  `CLAUDE.md` は別のユーザが置ける）。0775 の quota のディレクトリを使わないだけにする（攻撃が無いのに、警告が出続け、数値の共有が止まる）。quota の cache を
  `~/.cache` へ移す（同じファイルを読むほかのプログラムとの取り決めが切れる）。
- 限界: `doctor --with-ai` は temp の下の一時ディレクトリで claude を起動し、cwd の設定を使うので `--setting-sources user` を付けない。
  temp ディレクトリの直下に `CLAUDE.md` が在れば読まれる。人が起動する確認で、まれなので変えない。送信の場所の親の権限は確認しない（自分の HOME の下が前提）。
  quota のウィンドウを開ける送信の Codex が、親のディレクトリの指示を読むかは、確認していない。このフラグを付けた送信で 5 時間のウィンドウが開くことは、認証が要るので確認していない。
- 出どころ: 2026-12-26。公開前の洗い出し（Organizer）と、Worker の実測。

# watch は停止の signal をフラグで受け、後始末をしてから終わる

- 症状（実測）: tmux の別のサーバ・WSL2 x86_64・debug build で、npm script のサーバと detached のサーバを持つ仮のリポジトリで
  watch を起動し、tmux のサーバを終わらせた。4 秒後、npm script のサーバは居らず、detached のサーバは動いたまま、`watch.jsonl` に
  停止の記録が残った。SIGTERM・SIGINT・q でも、同じく npm script のサーバが停止し、detached のサーバが残り、停止の記録が残った。
- 決定: SIGINT・SIGTERM・SIGHUP は、その場でプロセスを終わらせず、loop が読むフラグを立てる。3 つの signal で watch が停止を記録して
  終わり、起動した npm script のサーバが残らないことは、`crates/agents-harness/tests/watch/watch.rs` が確認する。
- 理由と却下した案: 停止したことの記録・端末の復元・起動した npm script のサーバへの signal を先に済ませるため。サーバは自分の
  プロセスグループに居て、端末から SIGHUP を受けないので、SIGHUP を既定の扱いのままにすると、端末を閉じたときにサーバが残る。
  却下した案は、記録に無い。
- 出どころ: 測った日と決めた日、決めた人は、記録に残っていない。

# 余分な引数と、読み取れない指定ファイルは、通したことにしない

- 症状（実測）: 2026-12-30、v2.56.0 の後の main の実行ファイルで、サブコマンドが使わない引数を足すと、check・doctor・drift・tmp-owners・adr-next・link-inventory・link-sweep・
  同梱の TypeScript のチェッカー・`help` の動詞は、引数を無視して、足さないときと同じ動きをした（`check zz` はモード `zz` を回して 0、`adr-next <slug> zz` は番号を予約した）。
  git-hooks の `check`（`--check` の打ち間違い）は、`core.hooksPath` を書いて 0 だった。存在しないファイルを指定すると、terms・claims・markup は `1 docs, 0 problems` などで 0、lint は `no linter to run` で 0、bun の無いマシンの ts-syntax も 0 だった。
  パスを打ち間違えると、チェックが通ったと読める。
- 決定: サブコマンドが使わない引数は、使い方の誤りとして、何も実行せず終了コード 2 で止める。受け付けるフラグの表（`args::accepted::of`）の行に、受け付ける引数の数を足し、
  `args::refuse_args` がフラグと引数の両方を見る。check は、`pre-commit`・`all`・`hook`・`harness` でない語も止める（リポジトリはモードを足せない）。
  指定したパスを読み取れないとき（無い・ディレクトリ）は、通さず終了コード 1 にする（本文を持たないパスは除く → 下の「本文を持たないパス」）。terms・claims・markup は docs と同じ `[unreadable]` の指摘にする。claims は、`--no-gate` と
  `--json` でも 1 にする（どちらも指摘を失敗にしないためのもので、読んでいないファイルは指摘ではない）。lint と ts-syntax は、読み取れないパスを出して、何も実行しない。
  ファイルを指定しないときの対象と、`--staged` の対象は変えない。`[node.commands]` に登録したコマンドに渡す引数は見ないが、その中で呼ぶ同梱のチェッカーは止めるので、
  設定から来た引数であることを 2 行目に出す。
- 止めないもの: `hook <名前>` の後ろの引数（フックの設定が呼び、hook の終了コード 2 はツールの呼び出しを止める）。`-h`・`--help`・`--version` の後ろの引数（説明かバージョンを出す）。
  `start`（tmuxp に渡す）・`doctor-cases`（テストの名前の絞り込み）・doc-search と recall search（検索の語）・`message read`（id）。同梱のチェッカーの `--roots` に指定した、
  無いディレクトリは、そのままにする。`[node.commands]` の登録は、clone に無いディレクトリを並べることがあり、doctor もそれを実行するので、止めると、今通っている派生リポジトリが失敗し始める。
- 理由と却下した案: 引数の誤りは 2、指定した対象が無いのは 1、という今の分け方に合わせる（→ 使い方の誤りの終了コードは 2 にそろえる）。却下した案: 警告だけで通す形（終了コードを読む
  hook と CI は気付かない）。lint で読み取れないパスを除いて残りを実行する形（実行した結果の 0 と区別できるのは終了コードだけで、途中の出力は通ったと読める）。消したファイルを git の
  index で見分けて通す形（パスを渡す呼び出しは、hook もハーネスの seed も、存在するファイルだけを渡していた。打ち間違いと区別する条件が増える）。
- 本文を持たないパス: lint・ts-syntax・docs・terms・claims・markup は、ディレクトリを指すシンボリックリンクとサブモジュールを指定されたとき、読まずに除き、指摘にしない
  （2026-12-30）。ハーネスは `.claude/skills` をディレクトリを指すシンボリックリンクとして配り、派生リポジトリは追跡するので、`git ls-files` の出力を渡す呼び出しは、
  これを指定する。上の「パスを渡す呼び出しは、存在するファイルだけを渡していた」は、この呼び出しを数えていなかった。どちらもそのパス自体は
  本文を持たない（リポジトリの中のリンク先で追跡しているファイルは、`git ls-files` がそのパスで出す。サブモジュールの中身はそのリポジトリがチェックする）。除いた後に対象が
  残らなくても、追跡ファイルの全部へは広げない。サブモジュールは、ディスク上は実体のディレクトリなので、index の mode 160000 で見分ける。上の却下した「消したファイルを
  index で見分ける」と違い、`git ls-files` が出すパスを渡す呼び出しがあり、git に聞くのはディレクトリを指定されたときだけである。
  リンク先の無いシンボリックリンクは、追跡していても終了コード 1 のままにする。何かを読むためのリンクで、読んでいないことに変わりがない。実体のディレクトリと
  無いパスも 1 のままにする（打ち間違いを通さないという目的は変えない）。
- 出どころ: 2026-12-30。Organizer の Issue と、Worker の一覧への Organizer の回答。

# チェックする対象でディレクトリを分け、実装の言語では分けない

- 症状（実測）: ツールのディレクトリの中には、ファイルが 1〜2 本だけのものがある（`git ls-files src/agents_harness` で数える）。
- 決定: チェックする対象ごとにディレクトリを分ける。ファイルが少なくても平置きにしない。`rust/` と `node/` のように実装の言語で名前を付ける
  形は採らない。Rust のコードがクレートに、TypeScript のチェッカーが package にあるのは、build の単位（実行ファイルと、それが同梱するデータ）
  が違うためで、どちらの中も対象で分ける。
- 理由と却下した案: ディレクトリの決まりは、最初からその形になっていないと後から適用されない。ファイルがほとんど無いディレクトリは、そこに何を追加
  するかを示す。平置きは、ファイル数だけを見れば簡単だが採らない。言語で分ける案は、読み手が知りたいのは何を確認するツールかで、実装の言語ではない
  ため却下した。同じ対象を別の言語で追加すると、ディレクトリが分かれる。
- 出どころ: 配布する文書の layout.md の「道具は検査する対象ごとに分ける」から移した（2026-12-30）。
