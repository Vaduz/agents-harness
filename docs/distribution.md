# 派生リポジトリへの配布

派生リポジトリがハーネスを受け取り、固定したバージョンを起動し、バージョンアップする仕組み。

# 配布の方式

ハーネスは mise で固定したバージョンを入れ、派生リポジトリに届けた sh の bootstrap から起動する。設計は
[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)
（ユーザの承認、2026-09-30）。配布の方式（github backend・実行ファイルの名前・Release の資産）は
[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)、配線で混ぜるキーと guard を起動できないときの扱いは
[hook の配線](./package.md#hook-の配線)、tag と Release の決まりと CLI の入れ方は[バージョンの固定と導入](./package.md#バージョンの固定と導入)に書く。

- 決定 — 人の操作もエージェントのセッションも `harness <サブコマンド>` を呼ぶ。実装は全部 harness（Rust の実行ファイル）に置き、
  派生リポジトリに届けるのは、固定したバージョンの harness を mise から引いて起動するだけの bootstrap
  （`.agents/harness/bin/bootstrap`。POSIX の sh）にする（ユーザの決定、2026-09-30）。導入は mise の github backend
  （`github:Vaduz/agents-harness`）。
- 決定 — 派生リポジトリでは mise を必須にする（ユーザの決定、2026-09-30）。bootstrap は sh と mise だけで動き、mise が
  無ければ bootstrap が入れる（下の「bootstrap」）。harness は単体の実行ファイルで、Node や bun などの実行環境を前提にしない。

# バージョンの固定

- 決定 — 派生リポジトリのバージョンの固定は、mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の
  `[tools]` の 1 行（`"github:Vaduz/agents-harness" = "<tag>"`）に置く。届けるファイルではなく、init と `sync --to` が書く
  記録にする。書き形（tag の名前のまま、v 付き）は [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の「bootstrap と conf.d」。
- 根拠 — mise の本来のバージョンの選び方で、clone の中（下の階層を含む）では固定したバージョン、clone の外ではユーザの
  グローバルのバージョンが選ばれる（実測 1）。人とセッションが `harness` を名前で呼んでも、clone の中では固定した
  バージョンで動く。バージョンは tag を明示するので、mise の minimum_release_age の絞り込みは効かない（実測 R-5）。
- バージョンの固定ファイル — .agents/harness/harness-pin.toml に残るのは `delivered`（前に届けた一覧）と `language`
  （届けた文書の言語）だけ。形の正本は `crates/agents-harness/src/pin/files.rs`。sync はほかのキーとコメントを残し、`delivered` の
  塊と `language` の行だけを書き換える。固定は tag だけで、commit の SHA や clone ごとの環境は持たない。同じマシンの clone は、
  mise がマシンごとに入れたバージョンを使う（ユーザの決定、2026-09-30）。
- ハーネスのリポジトリには、この 1 行を置かない（置くと、名前で呼ぶ `harness` が開発中の clone ではなく出したバージョンを起動する）。

# 取得元の制限

- 決定 — 取得元は道具の名前で守る。bootstrap と harness は `github:Vaduz/agents-harness` の名前を固定で持ち、conf.d から
  はバージョンだけを読む（`mise where github:Vaduz/agents-harness@<バージョン>` は、そのバージョンの置き場を返す）。
  conf.d に取得元を書く形は持たない。
- 取得は GitHub の API を HTTPS で呼んで Release の資産を取る。token の無い呼び出しは IP ごとの上限を受ける
  （CI での渡し方は[バージョンの固定と導入](./package.md#バージョンの固定と導入)の「CI で取る形」）。
- 決定 — conf.d の書き換えへの守りを 2 つ置く。名前で呼ぶ `harness` は、mise の shims の上で、その名前の実行ファイル
  を持つ道具を選ぶ。エージェントが conf.d に同じ名前の実行ファイルを持つ別の道具を足すと、permissions.allow で確認
  なしに通る `harness <サブコマンド>` がその道具を起動しうるため。
  - A — guard が .config/mise/conf.d/agents-harness.toml への書き込みを止める。書くのは init と sync だけ（harness のコードが
    直接書くので、guard を通らない）。消す・動かす操作と、git の rm・mv・checkout・restore も止める（消すと固定が無くなる）。
    `AGENT_GUARD_OK=1` でも外れない。見るのは、1 つの区切りにパスの全体が現れる形だけ（メモリの判定と同じ設計）。
    区切りをまたいで書く形（cd でその置き場へ移ってからファイル名で書く）と、ディレクトリを宛先にする形（cp の宛先を
    conf.d の置き場にする）は止めない。それらで書き換えられた固定は、B が後から見る。実装は
    `crates/agents-harness/src/hooks/guard/mise_pin.rs`。
  - B — doctor の T13 が、`harness` という実行ファイルを持つ道具が `github:Vaduz/agents-harness` の 1 つだけであることを
    `mise bin-paths` で見る。

# bootstrap

- 決定 — bootstrap は、固定したバージョンの harness を引いて exec するだけにする（入っていなければ入れる）。目安は
  30 行前後で、行数の上限（40 行）は判定表が見る。持つのは次だけ。
  1. 呼び出し元の PYTHONPATH を外し、`MISE_USE_VERSIONS_HOST=false` を export する（下の、PYTHONPATH と集約先の決定）。
  2. mise を探す。PATH に無ければ `~/.local/bin/mise`・`/usr/local/bin/mise`・`/usr/bin/mise` を順に見る。
  3. ハーネスのリポジトリ（crates/agents-harness/Cargo.toml に `name = "agents-harness"` の行が在る）なら、cargo が build した
     `target/debug/harness` を exec する（古さと build の扱いは[開発の手順](./development.md#開発用の環境と自己検査)）。
  4. 派生リポジトリでは、conf.d の固定の 1 行（init と sync が書く形）からバージョンを読み、
     `mise where github:Vaduz/agents-harness@<バージョン>` で固定したバージョンの置き場を引き、`<置き場>/harness "$@"` を
     exec する（バージョンを明示する理由は下の、`mise where` と `mise install` に conf.d のバージョンを明示する決定。固定の
     1 行が読めなければバージョンを付けない）。`mise exec` は使わない（根拠は実測 2）。
  5. 固定したバージョンが入っていない（`mise where` が 1 を返す）ときは、4 と同じバージョンで
     `mise install github:Vaduz/agents-harness@<バージョン>` を起動してから 4 に戻る。入れられない（ネットワークが無い・mise が
     無い）ときは、`hook guard` には deny を返し（通すのは導入のコマンドと先頭の `AGENT_GUARD_OK=1` だけ。stdin の JSON は
     grep で見る）、ほかの hook には 1 行知らせて 0、CLI には導入のコマンドを出して 1 で終わる。
  6. 4 と 5 が全部失敗し、固定の 1 行からバージョンを読めたときに限り、`MISE_NO_CONFIG=1` を付けて 4 と 5 をもう一度行う（変数は mise を
     起動する副シェルの中だけで、渡す先の harness には届かない）。conf.d に衝突の印が在ると、mise は設定を TOML として読めず、バージョンを
     明示しても失敗するため（[docs/decisions/sync.md / 固定のファイルに衝突の印が在っても bootstrap は固定したバージョンを起動し、guard は止める規則のまま動く](./decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く)）。
- 決定 — bootstrap は `MISE_OFFLINE` を付けない。ネットワークの無いマシンの `mise install` は、付けなくても待たずに 1 で
  終わる（下の実測）。`MISE_OFFLINE=1` は判定表の側だけで使い、data の installs に置いた実行ファイルを mise に取得させずに
  引かせる（置き場が在れば `mise where` は 0 を返す）。
  - 実測（2026-10-23。mise 2026.10.17・WSL2）— `unshare -rn` でネットワークを外し、`MISE_OFFLINE` を付けずに、設定・data・
    cache・state を作業ディレクトリに閉じ、`MISE_USE_VERSIONS_HOST=false` を付けた mise で
    `mise install github:Vaduz/agents-harness@v9.9.9` を 3 回起動した。どれも
    0.02 秒以内に dns error で 1 を返した。
- 決定 — mise が PATH にも決まった 3 つの置き場にも無ければ、bootstrap が公式の導入（`curl -fsSL https://mise.run | sh`）で
  `${MISE_INSTALL_PATH:-~/.local/bin/mise}` に入れてから 4 に進む（ユーザの決定、2026-09-30）。
  - 入れるのは CLI と `hook session-start-tools`（timeout 600 秒）だけ。guard（timeout 10 秒）とほかの短い hook では入れず、
    止める側に倒す（guard は deny で、導入のコマンド `install` だけを通す。`install` は CLI なので入れる）。導入は
    ダウンロードを待つので、guard の中で待つと timeout を超えうる。超えると hook が打ち切られ、止める側が外れる。
  - 導入の出力は標準エラー出力へ流す（hook の標準出力は JSON の通り道）。`MISE_INSTALL_HELP=0` でシェルの設定の案内を
    省き、入れたことを 1 行知らせる。公式の導入は、選んだバージョンの checksum を確認してから置き、シェルの設定ファイルは書き
    換えない（2026-09-30 に台本を読んで確認した）。
  - curl が無い・導入に失敗したときは、止める。Codex の sandbox ではネットワークが無いので、同じく止まる。
  - 実測（2026-09-30。curl 8.5.0。入ったのは mise 2026.9.16）— HOME と mise の置き場を作業ディレクトリに閉じ、PATH を
    `/usr/bin:/bin` にした派生リポジトリの clone で `version` を打つと、2.6 秒で入れてから答えた。2 回目は入れずに 0.1 秒。
- bootstrap の文面（起動できないときの知らせ・guard の deny・mise を入れた知らせ）の言語は、実行ファイルを起動できない
  ので、bootstrap 自身が決める。順は、環境変数 `AGENTS_HARNESS_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG`（最初の空でない
  ものだけ）→ 設定の `[language] repository`（init が書く形の 1 行を sed で読む）→ 既定の en。設定を読まないと、ja の clone
  でこの知らせだけが英語になる。
- SessionStart の知らせ（入れている最中か、入れられないか）と、`version` の答えは bootstrap に持たない。どちらも harness の
  hook と CLI の側で扱う（bootstrap が入れた後に動く）。
- 根拠（実測 2）— `mise exec` を通さず、`mise where` で引いて直接起動する。guard は道具を使うたびに起動し、timeout は
  10 秒しかない。実測（2026-10-23。mise 2026.10.17・WSL2。設定・data・cache・state を作業ディレクトリに閉じ、MISE_OFFLINE=1。
  置き場に v0.2.8 を置いた clone）— `mise where github:Vaduz/agents-harness@v0.2.8` は 10 回で合計 75 ミリ秒（1 回あたり約
  7.5 ミリ秒）、`mise exec -- harness` は 10 回で合計 1.38 秒（約 138 ミリ秒）だった。入っていないバージョンの
  `mise where` は 8 ミリ秒で 1 を返し、`mise exec` は導入に進んだ（オフラインなので失敗した）。bootstrap と `mise where` を含めた
  guard の時間は実測 R-9。導入はセッションの頭の hook が先に行うので、guard が入れに行くのは、それより先に guard が起動した
  場合だけ。
- 決定 — `mise where` と `mise install` に conf.d の固定したバージョンを明示する（Organizer の判断、2026-10-04。v1.2.0 から）。
  バージョンなしの `mise where github:Vaduz/agents-harness` は、その clone の toolset 全体（`.config/mise.toml` と conf.d）のバージョンを解く。宣言した
  道具がそのマシンに入っていなくてバージョンが完全な固定でない（latest・lts・前方一致）と、mise はバージョンを解きに外へ出る。guard は道具を
  使うたびに起動するので毎回の遅れになり、外の応答が遅いと timeout（10 秒）を超える。バージョンを明示した where は toolset を解かない。
  - 読むのは init と sync が書く形（`"github:Vaduz/agents-harness" = "<バージョン>"` の 1 行）の最初の 1 行だけで、値は引用符・
    バックスラッシュ・空白を含まないものに限る。conf.d が無い・別の書き形（表・配列）ならバージョンを付けない。読みは
    sed だけで行う。
  - バージョンの値は v を外さずに渡す。mise は `@v1.1.0` も `@1.1.0` も、v を外した名前の置き場に結び付ける（実測 R-8 と下の実測）。
    prerelease のバージョンは、conf.d の値と同じく結び付かない（固定に使えないこと（[docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）は変わらない）。
  - install にも同じバージョンを付ける。where だけに付けると、入っていないときの install がバージョンなしで toolset を解き、プロジェクトの
    設定が同じ道具の別のバージョンを書いた clone では、そのバージョンを入れて、where が見つけられない。
  - ふるまいの変わる点 — プロジェクトの `.config/mise.toml` が同じ道具の別のバージョンを書いた clone では、バージョンなしの where はそのバージョンを
    返す（harness-tools.toml の注釈にある優先の順による。この決定では測っていない）。バージョンを明示した後は conf.d のバージョンを起動する。harness の `pin::files::read_version` と doctor の守り B が conf.d を固定の正本と
    しているのに合わせる。
  - harness の側も同じ形にする（Organizer の判断、2026-10-04。session-start（timeout 15 秒）も同じ遅れを持つため）。
    `pin::mise::where_place` と `pin::mise::install` は、バージョンを渡されなければ conf.d のバージョンを明示する（session-start の固定したバージョンの
    知らせ・version・install・doctor の T13 の系統が使う）。読む値は `pin::files::read_version` の答え（表と配列の形も読む。同じバージョンに
    解かれる）で、空か、空白・引用符・バックスラッシュを含む値ならバージョンを付けない。bootstrap と同じバージョンを見るので、上の
    ふるまいの変わる点の clone でも、`install` が入れるバージョンと bootstrap が起動するバージョンが分かれない。判定表は
    `crates/agents-harness/tests/lib_pin.rs`（偽の mise の呼ばれ方と、外への要求を数えるだけのプロキシ）。
  - 打ち切られたときの mise（未実測）— Claude Code 2.1.289 の実行ファイルに同梱のコードを読んだ結論。command hook は Linux と
    macOS では新しいプロセスグループで起動され、timeout になると、ps で数えた子孫とプロセスグループに SIGTERM を送り、
    1.5 秒後に残っていれば SIGKILL を送る。bootstrap は自分のグループを作らないので、`$(where)` の mise も止められる。
    実際に打ち切らせての確認はしていない（Organizer の判断で実測しない）。Codex の打ち切り方は調べていない。
  - 根拠（実測、2026-10-04、このマシン（WSL2・32 コア））— 前の調査（Worker 3。mise 2026.8.10・2026.9.17・2026.10.0。
    mise の置き場を環境変数で scratch に向けた）:
    - ある派生リポジトリの `.config/mise.toml`（conda backend の道具 4 本を latest で持ち、ほかに jq・node lts・npm の道具・
      uv・llama.cpp など）を輸出元のリポジトリの clone に足し、プロジェクトの道具が入っていない clone で、bootstrap 越しの guard（20 回の
      中央値）は 163・205・190 ms（mise の 3 バージョンの順）。毎回の遅れは conda backend の道具で、入っていないものが 1 つでも
      あると、`mise where` のたびに conda.anaconda.org へ 2 接続して確認し直す（cache が温まっていても同じ）。conda を除いた
      12 本の clone は 15.8 ms。完全な固定の conda の道具は接続 0。入っている道具は latest でも外へ出ず、全部入っている clone の
      guard は 16〜18 ms。
    - 実際のネットワークで、同じ clone の guard 10 回に 30.1 秒・20.2 秒・7.6〜7.8 秒（3 回）・3.4 秒が出た。conda の HTTP は
      `mise where` の 3 秒の打ち切りに従わない。cache が空の初回は 4.6〜7.3 秒。
    - `MISE_USE_VERSIONS_HOST` の true と false で、接続先も回数も同じだった（mise-versions.jdx.dev への接続は 0）。
    - `mise where github:Vaduz/agents-harness@1.1.0`（`@v1.1.0` も同じ）は、conda の 4 本の clone でも 9.2 ms・接続 0。
  - 根拠（実測、2026-10-04、mise 2026.8.10）— 外への要求は、接続を記録してすぐ閉じるローカルのプロキシか閉じた port で
    止め、マシンの外へは出していない。
    - 上と同じ形の clone（輸出元のリポジトリ 561adee の clone に同じ `.config/mise.toml`。ハーネスと harness-tools の道具
      だけが入っている）で、guard の 20 回の中央値は、バージョンを明示する前の bootstrap が 3027 ms（1 回あたり約 15 接続）、明示した後が
      16.1 ms・接続 0。conda の 4 本だけの clone では、22.6 ms（約 6 接続）から 15.8 ms・接続 0。
    - 置き場 `0.0.0` と、道具の置き場の backend の記録（mise が入れるときに置く .mise.backend.toml）がある閉じた mise で、
      `@v0.0.0` と `@0.0.0` は、`MISE_OFFLINE` の有無に関わらずその置き場を返した（9〜12 ms・要求 0）。backend の記録の無い
      置き場には、`@v0.0.0` は結び付かなかった（conf.d の v の付いた値をバージョンなしで解くときと同じ条件）。入っていないバージョンを明示した where は、`releases/tags/<tag>` を 1 回引いて 1 で終わった。
      置き場 `1.0.0-rc.1` に、`@v1.0.0-rc.1` は結び付かず、`@1.0.0-rc.1` は結び付いた。
    - 判定表は `crates/agents-harness/tests/bootstrap.rs`（偽の mise の組でバージョンの付け方と読めない形、本物の mise の組で外へ
      出ないこと）。
- 決定 — 呼び出し元の PYTHONPATH を外す（Organizer の判断、2026-09-27）。bootstrap は PYTHONPATH を外してから起動し、
  自動のバージョンアップの sync と渡し直す sync を起動するときも外す。実行ファイルも main の頭で自分の環境から外すので、
  bootstrap を通さない直接起動（`harness <下位コマンド>`）でも同じである。harness が起動する子と孫にも届かないので、派生
  リポジトリの `[git.pre_commit] steps` にも呼び出し元の PYTHONPATH は届かない（要る検査はコマンドの側に書く。
  [docs/decisions/sync.md / 起動する package から呼び出し元の PYTHONPATH を外す](./decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す)）。
  ハーネスのリポジトリの経路も同じく外す。cwd にハーネスの名前のディレクトリが在っても、固定したバージョンが起動する
  ことは判定表が確認する。
- 決定 — mise の集約先（mise-versions.jdx.dev）への問い合わせを止める。bootstrap は `MISE_USE_VERSIONS_HOST=false` を
  export し、harness は process の頭で同じ変数を環境に置く（根拠と実測は [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の「bootstrap と conf.d」）。

- bootstrap と harness の分担（[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)）

  - bootstrap が持つのは、上の「bootstrap」の 2〜5（mise を探す・ハーネスのリポジトリを見分ける・固定したバージョンを
    引いて起動する・入っていないときの `mise install` と入れられないときのふるまい）と、mise の導入だけ。
  - harness が持つ（入った後に動く）— `version` の答え（`version_lines()`）は `harness version` が持ち、conf.d の固定した
    バージョン・導入済みのバージョン（`mise where` の置き場の実行ファイルの答え）・起動している実行ファイルの 3 行で作る。ハーネスの
    リポジトリでは、開発用の build が crate の Cargo.toml の version と違うことの知らせも出す。`install` も harness が答える
    （conf.d のバージョンを入れ、置き場を出し、core.hooksPath を向け、同梱したテンプレートの seed を当てる →
    [CLI の下位コマンド](./package.md#cli-の下位コマンド)の install の項）。bootstrap も `install` を harness に渡す（[docs/decisions/sync.md / bootstrap の install も harness へ渡す](./decisions/sync.md#bootstrap-の-install-も-harness-へ渡す)）。
  - SessionStart の知らせ（Organizer の判断、2026-09-30）— bootstrap が入れてから harness を起動するので、harness の session-start
    の hook が持つのは 1 つだけ。起動している実行ファイルが、この clone の conf.d のバージョンの置き場の実行ファイルと違えば、restart
    で再起動するよう 1 行出す（古い PATH の shims から起動したときなど）。同時の導入は mise の置き場の錠に任せる（github backend の
    同時の導入は測っていない）。入れられないときの知らせは、bootstrap の 1 行だけ。
  - bootstrap にはバージョンの文字列を持たせない（決定、2026-09-30）。bootstrap は sync が中身で一致させる届けるファイル
    なので、バージョンの文字列で追う必要が無い。doctor は届けた bootstrap と同梱の bootstrap の中身が一致することを見る。
    release-check は Cargo.toml の version と tag を照合する。

# サブコマンドの実行方法

- 決定 — `harness <サブコマンド>`（mise の shims か `mise activate` の PATH）。clone の中では固定したバージョンが起動する
  （実測 1）。役割文・README・案内の文面・doctor と sync の直し方の文言もこの形で書く。
- 決定 — permissions.allow の規則を `Bash(harness <サブコマンド>:*)` にする（載せる下位コマンドの一覧は
  src/agents_harness/wiring/claude-settings.json が正本。[docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
  bootstrap をパスで呼ぶ形（`Bash(.agents/harness/bin/bootstrap <サブコマンド>:*)`）も並べる（shims の無いセッションの呼び方）。
  このリポジトリの規則は `Bash(harness <サブコマンド>:*)` と、bootstrap のパスをこのリポジトリの置き場にした
  `Bash(src/agents_harness/bin/bootstrap <サブコマンド>:*)`（配線の照合の置き換えが 1 回で成り立つ形）。前の名前
  （`agents-harness`）の規則は、sync が名指しで取り下げる（[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）。
- 決定 — npm の scripts（package.fragment.json の `check:*`）と CI の工程は、hook と同じく bootstrap をパスで呼ぶ
  （Organizer の判断、2026-09-30）。どちらも CI と人の両方から起動し、PATH に mise の shims が在るとは限らないため。
- 注意 — Claude の Bash の PATH は、セッションを開始した時点の `mise activate` の結果で固まる（測った claude の PATH には、
  起動した clone の conf.d の道具の置き場が並んでいた）。セッションの途中で `sync --to` でバージョンアップしたら、restart で起動し
  直すか、bootstrap のパスで呼ぶ。

# フックの設定

- 決定 — Claude（`.claude/settings.json`）・Codex（`.agents/hooks.json`）・git の pre-commit は、bootstrap をパスで呼ぶ
  （`"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap" hook guard`・`"$(git rev-parse --show-toplevel)/.agents/harness/bin/bootstrap"
  hook guard agent=codex`・githooks の `exec "$(dirname "$0")/../bin/bootstrap" check hook`）。`harness` を名前では呼ばない。
  hook の PATH は起動する側しだいで、mise の shims や activate の PATH を持つとは限らないため。
- git の hook は bootstrap を自分の位置からの相対で起動する（githooks/ から見て ../bin/bootstrap）。このリポジトリの
  src/agents_harness/ の下の bin/ と githooks/ と、派生リポジトリの `.agents/harness/` の下の 2 つは同じ相対の並びなので、
  同じ hook のファイルがどちらでも bootstrap に届く。git が hook を起動するときの `$0` は、core.hooksPath が相対なら
  サブディレクトリから commit しても hook の置き場からの相対の形で、cwd は作業ツリーの最上位だった（実測。
  git 2.43.0、2026-09-26）。
- 前のバージョンの bootstrap のパス（`.agents/harness/bin/harness`）を呼ぶ配線の項目は、sync がハーネスの項目として今のパスの
  項目に入れ替える。そのパスの許可の規則（12 個）は名指しで取り下げる。見分ける目印（`PREVIOUS_ENTRIES`・
  `PREVIOUS_ENTRY_MARKS`・`RETIRED_ALLOW`）は、v1.1.0 より前の clone から直接バージョンアップする sync のために今も持つ
  （[hook の配線](./package.md#hook-の配線)の bootstrap の名前の決定）。
- Codex の配線（.agents/hooks.json）の中身が変わると、Codex は hook の command ごとの信頼の hash が合わず、起動時に
  review を求める。信頼し直さないと Codex では guard が動かない（下の実測 4）。sync は中身を書き換えたとき、
  「次にすること」に、codex を次に起動したら hook の review で信頼し直すことを出す。
- 根拠（実測 3）—
  - git の pre-commit: 今の環境からの commit でも、PATH=/usr/lib/git-core:/usr/bin:/bin の環境からの commit でも、bootstrap の
    形が固定したバージョンを起動した（後者は `~/.local/bin/mise` で見つけた）。git が渡す GIT_INDEX_FILE は mise の動きに
    影響しなかった。
  - Claude Code の hook: 動いている claude の環境変数（PATH に `~/.local/bin` が在る）で起動すると、bootstrap の形が動いた。
  - Codex: 道具のコマンドは、sandbox の read-only でも workspace-write でも、固定したバージョンが入っていれば、bootstrap の
    形（41 ミリ秒）・`mise where`・`mise exec`・conf.d のバージョンの読み取りが動いた（mise の data は読むだけで足りる）。
    入っていないと、mise はバージョンを問い合わせようとして、sandbox がネットワークを止めるので dns error で 1 を返した。
    Codex の sandbox の中からは導入できないので、導入はセッションの頭の hook と人が行う。Codex の道具のコマンドの環境は、
    ペインのシェルの環境ではなく共有の daemon の環境で、ペインで渡した MISE_*_DIR は届かなかった
    （`-c shell_environment_policy.set.…` で渡すと届いた）。

# バージョンアップ

- `sync --to Z` — Z が入っていなければ `mise install github:Vaduz/agents-harness@Z` で入れてから conf.d を Z に書き、Z の
  置き場の実行ファイルがいま起動している実行ファイルと違えば、その sync（`<置き場>/harness sync`）に渡し直す（Z の
  ファイルを Z のコードで届けるため）。同じかどうかは、バージョンの文字列ではなく、いま起動している実行ファイルと置き場の
  実行ファイルで比べる（`pin::exe::runs_from`）。入れられなければ何も書かない。入っているかは `mise where` の置き場の実行ファイルで見て、
  入っていれば `mise install` を呼ばない（github backend は、v の付いた固定に対して、入っていても取得に行くため。
  [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の「bootstrap と conf.d」）。init も、固定したバージョンの置き場が違えば
  同じく渡し直す（Organizer の判断、2026-09-30）。
- init — 書く前に入れ、conf.d を書く。取得元は道具の名前で決まるので、取得元への問い合わせはしない。バージョンの既定は、
  `--version`、対象の clone の conf.d、最新の Release（分からない・起動しているバージョンより古ければ、いま起動しているバージョン）の順。
- doctor — 固定したバージョンの置き場は、conf.d のバージョンと `mise where` の置き場の実行ファイルの実在で見る（判定は
  `harness_install()` の 1 か所）。置き場の実行ファイルに依る項目（T08・T10・C04〜C07・C09〜C11 など）は、その置き場を見る。
  T13 の導入の欄は同じ置き場、C31（道具の宣言）は harness も宣言した道具に含める（派生リポジトリでは mise が必須なので、mise が
  見つからなければ fail）。上の守り B は T13 の動作。点検が起動する下位コマンドと hook（T10 の `sync --check` など）は、
  bootstrap を直接起動する（bootstrap は自分の clone の conf.d でバージョンを引くので、cwd が仮リポジトリでも固定した
  バージョンの harness が起動する）。
- 判定表 — bootstrap の判定表（`crates/agents-harness/tests/bootstrap.rs`）が、mise の探し方・開発用の分岐・入っていないときの
  ふるまい・PYTHONPATH を外すこと・行数の上限を見る。doctor・sync・init・harness-only の判定表は、bootstrap と作業ディレクトリに
  閉じた mise（`crates/agents-harness/tests/common` の `ClosedMise`）で clone を組む。閉じた mise の環境変数が揃わなければ
  判定表は始まらない。

- 最新への自動のバージョンアップ（[docs/decisions/sync.md / バージョンはセッションの開始時に最新の Release へ自動でバージョンアップし、届いたファイルだけを commit する](./decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する)）

  ユーザの決定（2026-09-30）: バージョンは常に最新の Release を使い、セッションの開始時に自動でバージョンアップして commit まで行う。
  下の形は Organizer の承認（2026-09-30）による。
  ユーザの決定（2026-12-07）: 下の形は push の形（`[tasks] flow = "push"`）だけにする。PR の形（既定）では、どの clone もセッションの開始時に
  バージョンアップせず、知らせるだけにし、新しい Release は Organizer が PR で取り込む
  （[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）。
  - 最新の解き方 — `pin::mise::latest()` の 1 か所に置き、`mise latest github:Vaduz/agents-harness` を 10 秒の上限で起動する。mise が
    無い・終了コードが 0 でない・出力が空・時間切れのときは「分からない」として何もしない（ネットワーク・資格情報・レート
    制限の失敗はこのどれかになる）。Release の一覧を読む資格情報は実測 R-1。
  - minimum_release_age — ユーザの mise の設定に従い、ハーネスは自分で解かない。既定（24 時間）では、Release を作ってから
    24 時間たつまで自動ではバージョンアップされない。すぐバージョンアップするときは `harness sync --to <tag>` で tag を明示する（明示した tag には
    絞り込みが効かない）。ユーザが global の設定の `minimum_release_age` を短くすれば、自動のバージョンアップもその分早まる。
  - 新しいかどうか — tag の先頭の数字の並び（`v` を除いた `1.2.3` の形）を数として比べ、最新が固定より新しいときだけバージョンアップする。
    固定のほうが新しい clone（`sync --to` で先にバージョンアップした clone）は下げない。数として読めない tag は比べず、バージョンアップしない。
    最新が prerelease のときもバージョンアップしない（固定に使えない）。
  - `sync --to` — tag を省くか `latest` にすると、最新を解いてからバージョンアップする。分からなければ理由を出し、何も書かずに 1 で終わる。
  - 起動する場所 — Claude の `hook session-start-tools`（timeout 600 秒）の最初。core.hooksPath を向ける処理の後で、linter の導入より
    前に行う。linter の導入は残りの時間の中で行う。Codex の配線にはこの hook が無いので、Codex のセッションでは自動ではバージョンアップされない。
    ハーネスのリポジトリ、固定ファイル（.agents/harness/harness-pin.toml）が無い clone、conf.d に固定したバージョンが無い clone では何もしない。
  - 手順
    1. 前のセッションの記録（下の「commit できなかった理由の記録」）が在り、そのパスがまだ未 commit なら、バージョンアップせずに前の記録を知らせる。
    2. 最新が分からないか、固定より新しくなければ、何も出さない。
    3. 流れが PR の形か、読めなければ、バージョンアップせずに知らせて終わる（手順 4 から先は push の形だけ）。
       `[harness] auto_update = false` なら、バージョンアップせずに知らせる。
    4. git の操作の途中（git-dir に MERGE_HEAD・rebase-merge・rebase-apply・CHERRY_PICK_HEAD・REVERT_HEAD・BISECT_LOG のどれかが
       在る）なら、バージョンアップせずに知らせる。
    5. origin の既定の branch（`refs/remotes/origin/HEAD` が指すもの。無ければ今の branch の upstream が origin のもの）を 20 秒の上限で `git fetch` し
       （端末では問い合わせない。失敗したら手元の `origin/<branch>` を読む）、その固定が、この clone の固定より新しければ、バージョンアップせず、commit も
       ステージもせずに、「origin に新しい固定が在る。取り込むこと」を知らせる。origin・その固定が読めないときは、今までどおり進む。
       手順 2 で最新が固定より新しいと分かった後にだけ行うので、新しい Release が無いセッションの開始は fetch を待たない。
       （[docs/decisions/sync.md / 自動のバージョンアップは origin の固定がこの clone の固定より新しければ上げず、取り込むことを知らせる](./decisions/sync.md#自動のバージョンアップは-origin-の固定がこの-clone-の固定より新しければ上げず取り込むことを知らせる)）
    6. ハーネスが触るパスに未 commit の変更（staged・unstaged・追跡していない新しいファイル）が在れば、バージョンアップせずに知らせる。
       ハーネスが触るパスは、前に届けた一覧（固定ファイルの delivered）・混ぜる配線（届け物の台帳の merge の宛先）・固定
       ファイル・conf.d。ほかのファイルの変更は見ず、commit にも入れない。
    7. いま起動している実行ファイルで `sync --to <最新>` を別のプロセスとして起動する（hook の標準出力を汚さないため。PYTHONPATH は
       外す）。終了コードが 0 でなければ、最後の行を添えて知らせる。上限に当たったら、その下のプロセスごと停止して知らせる
       （下の「バージョンアップする sync の停止方法」）。
    8. ハーネスが触るパス（バージョンアップする前と後の和）のうち変わったものだけを `git add -- <パス>` し、`git commit -m <文面> -- <パス>`
       で commit する。push はしない。
  - commit の文面 — `chore: ハーネスを <新> にバージョンアップする（<旧> から。セッションの開始時の自動のバージョンアップ）`。
    リポジトリに残る文面なので、設定の `[language] repository` の言語で書く。
  - commit は clone の git の hook（commit 前の検査）を通す。落ちたら、バージョンアップをステージごと戻し、理由を知らせる（戻せなかったときは、ステージしたまま残して知らせる。
    [docs/decisions/sync.md / 自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない](./decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない)）。
  - commit の上限と停止方法（Organizer の判断、2026-10-04。[docs/decisions/sync.md / 自動のバージョンアップの commit の上限は hook の予算の残りにし、停止した理由を記録する](./decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する)）
    - 上限は固定の秒数にせず、hook の予算の残りにする。予算は session-start-tools の `HOOK_BUDGET` から導入の最小の秒数を
      引いた締め切りで、バージョンアップする sync と commit がこの中で終わる。commit の上限は、締め切りまでの残りから止めるための猶予
      （`STOP_GRACE`、10 秒）を引いたもの（`run_limit`）。バージョンアップする sync の上限は 300 秒で、`run_limit` がそれより短ければ
      そちらにする。固定の秒数にすると、commit 前の検査が約 250 秒かかる派生リポジトリ（この決定のときの
      実測）で、バージョンアップするたびに上限に当たる。
    - 新しい Release の後の最初のセッションの開始は、commit 前の検査の分だけ待つ。commit を hook から切り離して裏で回す形は
      採らない（裏の commit が index.lock を持つ間、再起動したセッション自身の git add・commit が落ちるため）。
    - commit は新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに SIGTERM を送り、猶予の間に終わら
      なければ SIGKILL を送る。git だけを SIGKILL すると、index.lock と、commit 前の hook とその下の検査のプロセスが
      残る（git 2.43.0 の実測。プロセスグループへの SIGTERM では、git が lock を消して終わり、子も残らない）。SIGKILL で
      停止したときは、打ち切る直前に開いた index.lock と同じファイル（開いたものと今のパスの device と inode が同じ）と、停止した
      git の pid の名前の一時の index（`next-index-<pid>.lock`）だけを消す。ほかのプロセスの lock は触らない。
    - 打ち切る直前の index.lock は、消すかを決めるまで開いたまま持つ。起動元が SIGTERM を無視していると git は
      SIGTERM で lock を消した後も SIGKILL まで終わらず、その間に別のプロセスが作った lock は空いた inode を再び取りうる
      （git 2.43.0・ext4 の実測）。
    - 知らせは `commit が <秒数> 秒（上限）で終わらなかった` とし、理由が「不明」にならないようにする。
  - commit できなかった理由の記録 — 理由と、git の出力の全文（commit 前の検査の出力を含む）を、git-dir の中の
    agents-harness-auto-update.log（`git rev-parse --git-path` で引く）に上書きで残す。知らせには理由と記録の置き場を
    載せる。作業ツリーの外なので clone を汚さず、clone ごとに 1 つになる。
    - commit できたときは記録を消す。
    - 次のセッションの開始時の自動のバージョンアップは、最新を問い合わせる前に記録を見る。記録に挙げたパスがまだ未 commit なら、バージョンアップせずに
      前の記録（バージョンアップ・時刻・理由）を知らせる。どれも clean なら（手で commit した後など）、記録を消して先へ進む。見ないと、作業
      ツリーの conf.d がすでに新しいバージョンを指すので、次のセッションは「最新が固定より新しくない」で黙り、ステージが残っている
      ことを知らせない。
    - バージョンアップを戻したときは、記録に「戻した: はい」の欄を足す（パスは clean なので、上の「clean なら消す」の対象にしない）。最新が分かった後で、記録の「バージョンアップ:」が
      今回の `<固定> → <最新>` と同じなら、上げず、知らせるだけにする（origin を fetch する前に見る）。別の最新・別の固定はまた試し、commit できたら記録を消す。
    - doctor の項目には足さない（知らせる時は次のセッションの頭で足りる。Organizer の判断）。
  - バージョンアップする sync の停止方法（Organizer の判断、2026-10-04。[docs/decisions/sync.md / 自動のバージョンアップの打ち切りは子のプロセスグループごと停止する](./decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する)）
    - バージョンアップする `sync --to` も commit と同じく新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに
      SIGTERM を送り、猶予の間に終わらなければ SIGKILL を送る。子だけを停止すると、その下の mise install と、
      渡し直した新しいバージョンの sync が残りうる（子だけを停止すると孫が残ることは、判定表の sh の孫で確認した）。渡し直した
      sync が残れば、自動のバージョンアップが知らせを返した後に、始まったセッションの作業と並んで clone を書き換えうる。
    - mise install を途中で停止したときの置き場（mise 2026.8.10 の実測。mise の置き場を overlay で覆い、取得を途中で停止した）
      - mise は SIGTERM を扱わず、SIGTERM でも SIGKILL でも数 ms で終わる。残るものはどちらも同じで、cache の
        `<道具>/<バージョン>/incomplete`（入れている途中の印）、data の downloads の取得途中のファイル
        （`.<取得するファイル>.mise-part` と `.<取得するファイル>.mise-part.json`）、空の installs の `<バージョン>` のディレクトリ。
      - 印は取得の前に作られ、展開で実行ファイルが最後の大きさになった後に消える。印がある間、`mise where` は not installed
        を返すので、`pin::mise::ensure_installed` は途中までの置き場を「入っている」とみなさず、mise install で入れ直す。入れ直しは
        印と取得途中のファイルを消す。
    - clone への影響 — mise install の途中で停止したときは、conf.d を書く前なので clone は clean のままで、次のセッションがもう一度
      バージョンアップする。渡し直した sync の途中で停止したときは、conf.d と届けるファイルの一部が書き換わったまま残り、次のセッションは
      「ハーネスが触るファイルに未 commit の変更が在る」としてバージョンアップせずに知らせる。
    - lock — 渡し直した sync は `git config core.hooksPath` で `.git/config.lock` を取る。SIGTERM なら git は lock を消して
      終わる（commit の index.lock で測った git の lockfile の仕組みと同じ。config.lock そのものは測っていない）。SIGKILL に
      至るのは猶予の中で終わらないときだけなので、commit のような lock の片付けは足さず、SIGKILL で停止したことを知らせに書く。
    - 知らせは `sync --to が <秒数> 秒（上限）で終わらなかった` とし、停止する前の最後の出力（どこまで進んだかが分かる）と、
      停止した範囲（sync --to とその下の mise install・渡し直した新しいバージョンの sync）を添える。
    - バージョンアップする sync の打ち切りは、commit できなかったときの記録には残さない。
  - 知らせ — バージョンアップしたときは、モデルへ「ハーネスを <新> にバージョンアップして commit した（<旧> から。commit <短い SHA>。push はしていない）。
    `.agents/harness/bin/bootstrap restart --resume` で再起動する。Organizer は全 Worker の再起動を確認する」を渡す。この hook はバージョンアップする前のバージョンの
    harness で動いているので、新しいバージョンで動くには再起動が要る。バージョンアップしないときは、新しい Release・バージョンアップしない理由・
    `harness sync --to <最新>` を知らせる。
  - 同じマシンの複数の clone — 起動係が Organizer と Worker を同時に起動すると、各 clone のセッションの頭の hook が同時にバージョンアップする。
    - mise の導入は、mise の置き場の錠に任せる（github backend では測っていない）。
    - commit — 各 clone が同じ中身の commit を別々に作る。push はしないので origin では競合しない。main を取り込むときに
      rebase すれば、先に main に入った同じ中身の commit と重なる自分の commit は git が落とす（git 2.43.0 で、2 つの clone に
      同じ 1 行の変更の commit を作者を変えて作り、片方を push してからもう片方で rebase して確認した。「skipped
      cherry-picks」の案内が出る）。`git merge --ff-only` と `git pull --ff-only` は、履歴が分かれているので止まる。
  - doctor の T13 — 設定の欄は、conf.d が無ければ fail、最新が分からなければ unknown、固定が最新より古ければ fail
    （`harness sync --to` を出す）、それ以外は pass。導入の欄（`mise where`）と起動方法の欄（守り B）は今までどおり。
    点検の名前は「ハーネスのバージョンの遅れ（最新の Release との差）」。
    - minimum_release_age で隠れたバージョン（Organizer の判断、2026-10-04。[docs/decisions/doctor.md / T13 は minimum_release_age で隠れたバージョンを別に問い合わせる](./decisions/doctor.md#t13-は-minimum_release_age-で隠れたバージョンを別に問い合わせる)）— `mise latest` は公開から minimum_release_age の
      間の Release を答えないので、隠れている間は古い固定が最新に見える。固定が最新に見えるときは、
      環境変数 `MISE_MINIMUM_RELEASE_AGE=0` を付けた `mise latest` をもう 1 回起動し（`pin::mise::latest_including_hidden`）、
      答えが固定より新しければ設定の欄を unknown にして、evidence に隠れたバージョン（`latestIncludingHidden`）と理由を、直し方に
      「時間が経てば自動でバージョンアップされる。すぐバージョンアップするなら sync --to <バージョン>」を出す。2 回目が分からなければ
      見えている最新で pass にする。`mise ls-remote` の警告（「N newer … releases hidden by minimum_release_age」）の文面は読まない（mise の
      バージョンで文面が変わると、黙って pass に戻るため）。自動のバージョンアップ（`pin::mise::latest`）は変えない（隠れている間は
      バージョンアップしない設計）。mise を 2 回起動するので、T13 の所要時間には最大で `pin::mise::LATEST_TIMEOUT` 秒の 2 倍が入る。
    - 実測（2026-10-04。mise 2026.8.10。mise の置き場を作業ディレクトリに閉じ、資格情報だけユーザの HOME から読んだ）—
      公開から 24 時間以内の Release が 3 つ在る時刻に、`mise latest` は 1.0.2、`MISE_MINIMUM_RELEASE_AGE=0` を付けた
      `mise latest` は 1.2.0 を答えた。`mise ls-remote` は「3 newer github:Vaduz/agents-harness releases hidden by
      minimum_release_age」を `mise WARN` の行で出した。
  - 設定 — `[harness] auto_update`（既定 true。キーの正本は `crates/agents-harness/src/config/defaults.rs`。流れごとの意味はそのコメント）。オフでも知らせは出す。
  - 判定表 — 最新は、閉じた mise の PATH の先頭に置いた包み（`mise latest` にだけ決めたバージョンで答え、ほかは本物の mise に
    渡す sh）で模擬する（tests/common の `ClosedMise::fake_latest`）。自動のバージョンアップは
    `crates/agents-harness/tests/agents_auto_update.rs`、`sync --to` の省略は `crates/agents-harness/tests/agents_sync.rs`、T13 は `crates/agents-harness/tests/doctor.rs` が見る。
  - 実測（2026-09-30。mise 2026.8.10・このマシン（WSL2））— 判定表の閉じた mise（MISE_OFFLINE=1）の `mise latest` は、0 で終わり
    何も出さなかった（0.01 秒）。出力が空のときも「分からない」とするのはこのため。

- 未決（実装の Issue で測る）

  - 分類器が `Bash(harness <サブコマンド>:*)` を通すか。Claude Code の auto mode のセッションで、届けた規則を持つ派生
    リポジトリを使って測る（[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の未決と同じ項目）。
  - クラウドのセッションの取得。クラウドのセッション（session-start-remote）で、bootstrap が mise の導入と固定したバージョンの
    取得を通せるか。session-start-remote の hook は mise を入れず、`[node] install` のコマンドを起動するだけで、mise の導入は
    bootstrap が行う。ネットワークと GitHub の呼び出しの上限の中で取れるかは測っていない。CI での渡し方は
    [バージョンの固定と導入](./package.md#バージョンの固定と導入)の「CI で取る形」。

- 実測の条件

  実測 3 と実測 4 は、2026-09-30 の Ubuntu 24.04.4（WSL2）・mise 2026.8.10・git 2.43.0・codex-cli 0.158.0（実測 4 は 0.159.1）。mise の置き場
  （設定・data・cache・state）は全部 tmp/ の下の作業ディレクトリに閉じ、ユーザの global の設定と data には触らなかった。
  bootstrap に見立てた sh は、今の道具とは別の名前（当時の配布の道具）で `mise where` を引いた。測ったのは hook を起動する
  環境（PATH と sandbox）で、道具の backend には依らない。実測 1 と実測 2 は 2026-10-23 の mise 2026.10.17（WSL2）で、設定・data・cache・state・HOME を
  作業ディレクトリに閉じ、`MISE_OFFLINE=1` で測った。

  - 実測 1（2026-10-23）— 置き場 0.2.8 と 0.2.11（それぞれ `echo` するだけの偽の `harness`。道具の置き場に mise の backend の記録（隠しファイル）を
    置いた）を installs に置き、グローバルの設定に `"github:Vaduz/agents-harness" = "v0.2.11"`、clone の conf.d（`[tools]` だけの
    別名のファイル）に `"v0.2.8"` を書いた。trust していない clone の中では、clone のルートでも下の階層でも、バージョンなしの
    `mise where`・`mise current`・`mise exec -- harness` がどれも 0.2.8、clone の外は 0.2.11 だった。shims は今回は測っていない
    （2026-09-30 の mise 2026.8.10 では、同じ配置で shims も clone の中が固定したバージョン、外がグローバルのバージョンだった。
    当時の道具の名前は別の backend のもの）。
  - 実測 2 — 上の「bootstrap」の根拠に書いた。
  - 実測 3 — git の hook と Claude の hook は、bootstrap に見立てた sh（mise を探し、`mise where` で引いて exec する）で測った。
    Codex は、ユーザが信頼を与えた agents-harness の clone で、使い捨ての tmux サーバから sandbox の read-only と workspace-write
    で起動し、道具のコマンドの環境へ mise の置き場を `-c shell_environment_policy.set.…` で渡した（モデルの発言は計 4 回。
    最初の 2 回は置き場が届かなかったもの）。
  - 実測 4（codex-cli 0.159.1）— このリポジトリの Codex の配線を bootstrap をパスで呼ぶ形にした後、使い捨ての tmux サーバから
    workspace-write の sandbox で codex を起動した。起動時に「Hooks need review / 1 hook is new or changed」が出た（配線の中身が
    変わると、ユーザの設定の hook の信頼の hash が合わなくなる。「Continue without trusting」では hook が動かない）。Review から
    この hook だけを信頼し、モデルに `git add -A --dry-run` を 1 回だけ打たせると、「Blocked by hook」で guard の deny の理由が
    出た（bootstrap の開発用の分岐から guard が起動した。モデルの発言は 1 回）。
