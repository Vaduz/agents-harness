# 派生リポジトリへの配布

派生リポジトリがハーネスを受け取り、固定したバージョンを起動し、バージョンアップする仕組み。

# 配布の方式

ハーネスは mise で固定したバージョンを入れ、派生リポジトリに届けた sh の bootstrap から起動する。設計は
[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)。
配布の方式（github backend・実行ファイルの名前・Release の資産）は
[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)、配線で混ぜるキーと guard を起動できないときの扱いは
[hook の配線](./package.md#hook-の配線)、tag と Release の決まりは
[docs/release.md / バージョンと tag](./release.md#バージョンと-tag)、CLI の入れ方は
[docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)に書く。

- 決定 — 人の操作もエージェントのセッションも `harness <サブコマンド>` を呼ぶ。実装は全部 harness（Rust の実行ファイル）に置き、
  派生リポジトリに届けるのは、固定したバージョンの harness を mise から引いて起動するだけの bootstrap
  （`.agents/harness/bin/bootstrap`。POSIX の sh）にする（ユーザの決定、2026-09-30）。導入は mise の github backend
  （`github:Vaduz/agents-harness`）。
- 決定 — 派生リポジトリでは mise を必須にする（ユーザの決定、2026-09-30）。bootstrap は sh と mise だけで動き、mise が
  無ければ bootstrap が入れる（下の「bootstrap」）。harness は単体の実行ファイルで、Node や bun などの実行環境を前提にしない。
- 決定 — CLI（`harness`）をユーザの環境に入れる手段の正は、mise の github の backend にする（手順は
  [docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)）。入れた CLI で、ハーネスをまだ入れていない
  リポジトリに `harness init` を打つ（[CLI の下位コマンド](./package.md#cli-の下位コマンド)の init）。
- CI で取る形 — github の backend（v1.0.0 以降）は Release の資産を GitHub の API で取り、token の無い呼び出しは IP ごとに 1 時間
  60 回までなので、ハーネスを入れる工程の env に job の token を `MISE_GITHUB_TOKEN` として渡す。公開した Release には release attestation が付き、
  mise はそれも同じ API で引いて確認する（→
  [docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)・
  [docs/decisions/sync.md / CI でハーネスを入れる工程は job の token を渡し、secret を使わない](./decisions/sync.md#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)・
  [設定を埋める / 言語と GitHub と文書](../src/agents_harness/docs/configuration.md#言語と-github-と文書)）。

# バージョンの固定

- 決定 — 派生リポジトリのバージョンの固定は、mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の
  `[tools]` の 1 行（`"github:Vaduz/agents-harness" = "<tag>"`）に置く。届けるファイルではなく、init と `sync --to` が書く
  記録にする。書き形（tag の名前のまま、v 付き）は [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の「bootstrap と conf.d」。
- 人とセッションが `harness` を名前で呼んでも、clone の中では固定したバージョンで動く。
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
  （CI での渡し方は[配布の方式](#配布の方式)の「CI で取る形」）。
- 決定 — conf.d の書き換えへの守りを 2 つ置く。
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
     `target/debug/harness` を exec する（古さと build の扱いは[開発の手順](./development.md#開発用のビルドと-bootstrap)）。
  4. 派生リポジトリでは、conf.d の固定の 1 行（init と sync が書く形）からバージョンを読み、
     `mise where github:Vaduz/agents-harness@<バージョン>` で固定したバージョンの置き場を引き、`<置き場>/harness "$@"` を
     exec する（バージョンを明示する理由は下の、`mise where` と `mise install` に conf.d のバージョンを明示する決定。固定の
     1 行が読めなければバージョンを付けない）。`mise exec` は使わない。
  5. 固定したバージョンが入っていない（`mise where` が 1 を返す）ときは、4 と同じバージョンで
     `mise install github:Vaduz/agents-harness@<バージョン>` を起動してから 4 に戻る。入れられない（ネットワークが無い・mise が
     無い）ときは、`hook guard` には deny を返し（通すのは導入のコマンドと先頭の `AGENT_GUARD_OK=1` だけ。stdin の JSON は
     grep で見る）、ほかの hook には 1 行知らせて 0、CLI には導入のコマンドを出して 1 で終わる。
  6. 4 と 5 が全部失敗し、固定の 1 行からバージョンを読めたときに限り、`MISE_NO_CONFIG=1` を付けて 4 と 5 をもう一度行う（変数は mise を
     起動する副シェルの中だけで、渡す先の harness には届かない）。conf.d に衝突の印が在ると、mise は設定を TOML として読めず、バージョンを
     明示しても失敗するため（[docs/decisions/sync.md / 固定のファイルに衝突の印が在っても bootstrap は固定したバージョンを起動し、guard は止める規則のまま動く](./decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く)）。
- 決定 — bootstrap は `MISE_OFFLINE` を付けない。ネットワークの無いマシンの `mise install` は、付けなくても待たずに 1 で
  終わる。`MISE_OFFLINE=1` は判定表の側だけで使い、data の installs に置いた実行ファイルを mise に取得させずに
  引かせる（置き場が在れば `mise where` は 0 を返す）。
- 決定 — mise が PATH にも決まった 3 つの置き場にも無ければ、bootstrap が公式の導入（`curl -fsSL https://mise.run | sh`）で
  `${MISE_INSTALL_PATH:-~/.local/bin/mise}` に入れてから 4 に進む（ユーザの決定、2026-09-30）。
  - 入れるのは CLI と `hook session-start-tools`（timeout 600 秒）だけ。guard（timeout 10 秒）とほかの短い hook では入れず、
    止める側に倒す（guard は deny で、導入のコマンド `install` だけを通す。`install` は CLI なので入れる）。導入は
    ダウンロードを待つので、guard の中で待つと timeout を超えうる。超えると hook が打ち切られ、止める側が外れる。
  - 導入の出力は標準エラー出力へ流す（hook の標準出力は JSON の通り道）。`MISE_INSTALL_HELP=0` でシェルの設定の案内を
    省き、入れたことを 1 行知らせる。公式の導入は、選んだバージョンの checksum を確認してから置き、シェルの設定ファイルは書き
    換えない（2026-09-30 に台本を読んで確認した）。
  - curl が無い・導入に失敗したときは、止める。Codex の sandbox ではネットワークが無いので、同じく止まる。
- bootstrap の文面（起動できないときの知らせ・guard の deny・mise を入れた知らせ）の言語は、実行ファイルを起動できない
  ので、bootstrap 自身が決める。順は、環境変数 `AGENTS_HARNESS_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG`（最初の空でない
  ものだけ）→ 設定の `[language] repository`（init が書く形の 1 行を sed で読む）→ 既定の en。設定を読まないと、ja の clone
  でこの知らせだけが英語になる。
- SessionStart の知らせ（入れている最中か、入れられないか）と、`version` の答えは bootstrap に持たない。どちらも harness の
  hook と CLI の側で扱う（bootstrap が入れた後に動く）。
- `mise exec` を通さず、`mise where` で引いて直接起動する。guard は道具を使うたびに起動し、timeout は
  10 秒しかない。導入はセッションの頭の hook が先に行うので、guard が入れに行くのは、それより先に guard が起動した
  場合だけ。
- 決定 — `mise where` と `mise install` に conf.d の固定したバージョンを明示する（[docs/decisions/sync.md / bootstrap は conf.d の固定のバージョンを mise where に渡す](./decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す)）。
  - バージョンを明示した where は toolset を解かない。
  - install にも同じバージョンを付ける。
  - harness の側も同じ形にする。
    `pin::mise::where_place` と `pin::mise::install` は、バージョンを渡されなければ conf.d のバージョンを明示する。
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
  - SessionStart の知らせ — bootstrap が入れてから harness を起動するので、harness の session-start
    の hook が持つのは 1 つだけ。起動している実行ファイルが、この clone の conf.d のバージョンの置き場の実行ファイルと違えば、restart
    で再起動するよう 1 行出す（古い PATH の shims から起動したときなど）。同時の導入は mise の置き場の錠に任せる。
    入れられないときの知らせは、bootstrap の 1 行だけ。
  - bootstrap にはバージョンの文字列を持たせない。
- クラウドのセッション（session-start-remote）の hook は mise を入れず、`[node] install` のコマンドを起動するだけで、mise の導入は
  bootstrap が行う。クラウドのセッションで bootstrap が mise の導入と固定したバージョンの取得を通せるかは、確認していない。

# サブコマンドの実行方法

- 決定 — `harness <サブコマンド>`（mise の shims か `mise activate` の PATH）。clone の中では固定したバージョンが起動する。
  役割文・README・案内の文面・doctor と sync の直し方の文言もこの形で書く。
- 決定 — permissions.allow の規則を `Bash(harness <サブコマンド>:*)` にする（載せる下位コマンドの一覧は
  src/agents_harness/wiring/claude-settings.json が正本。[docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
  bootstrap をパスで呼ぶ形（`Bash(.agents/harness/bin/bootstrap <サブコマンド>:*)`）も並べる（shims の無いセッションの呼び方）。
  このリポジトリの規則は `Bash(harness <サブコマンド>:*)` と、bootstrap のパスをこのリポジトリの置き場にした
  `Bash(src/agents_harness/bin/bootstrap <サブコマンド>:*)`（配線の照合の置き換えが 1 回で成り立つ形）。前の名前
  （`agents-harness`）の規則は、sync が名指しで取り下げる（[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）。
- Claude Code の auto mode の分類器がこれらの規則を通すかは、確認していない。
- 決定 — npm の scripts（package.fragment.json の `check:*`）と CI の工程は、hook と同じく bootstrap をパスで呼ぶ
  （Organizer の判断、2026-09-30）。どちらも CI と人の両方から起動し、PATH に mise の shims が在るとは限らないため。
- 注意 — Claude の Bash の PATH は、セッションを開始した時点の `mise activate` の結果で固まる（測った claude の PATH には、
  起動した clone の conf.d の道具の置き場が並んでいた）。セッションの途中で `sync --to` でバージョンアップしたら、restart で起動し
  直すか、bootstrap のパスで呼ぶ。

# 派生リポジトリが持つもの

派生リポジトリのファイルは次のように分かれる。境界の線は「ホスト・git・tmuxp・派生リポジトリ自身の
ファイルが、決まったパスで読むものは写す。実行ファイルに同梱して届くものは写さない」。

- 派生リポジトリの持ち物（ハーネスは書かない）— `.config/agent-harness.toml`・`AGENTS.md`・README・
  `CLAUDE.md`・CI の workflow・`.gitignore`・派生リポジトリが育てる skill
  （fix-issue・doc-maintenance など）・lint と整形の設定・package.json。seed で、正本はハーネスの
  src/agents_harness/template/ に同梱している（輸出元のリポジトリは archive 済み）。
- 届けるファイル（init と sync が書き、派生リポジトリは編集しない）— bootstrap
  （`.agents/harness/bin/bootstrap`）・git の hook
  （`.agents/harness/githooks/pre-commit`）・ハーネスの文書（`.agents/harness/docs/`）・ハーネスの skill（一覧が名指す 3 つ）・役割文
  （`.agents/harness/prompts/`）・Codex の配線（`.agents/hooks.json`）・
  `.config/mise/conf.d/harness-tools.toml`・Node の断片（`.agents/harness/` の下の package.fragment.json）・
  ホストの入口の symlink（`.claude/skills` と、実ディレクトリの `.codex` の中の `.codex/hooks.json`）。
  どれも追跡して commit する。一覧の正本は package の中の `src/agents_harness/harness-delivery.toml`
  （[docs/decisions/delivery.md / 届けるファイルの一覧は package の中の 1 つのデータを正本にし、sync が派生の clone に一致させる](./decisions/delivery.md#届けるファイルの一覧は-package-の中の-1-つのデータを正本にしsync-が派生の-clone-に一致させる)）で、package の中の実体と派生
  リポジトリの clone のパス、実行権限を 1 か所で持つ。
  - 必ず含む種類（Organizer の判断、2026-09-27）— 上に挙げた種類は、一覧とは別に
    `crates/agents-harness/src/delivery/required.rs` が宣言する。一覧を正本にして一覧を守ると、一覧から外したものは
    「届けるものが減った」としか映らず、init した clone の check と doctor が落ちないまま役割文や git の hook が
    無くなった（harness-only の実測）。宣言の根拠は一覧ではなく、決まったパスで読まれるもの（bootstrap・Codex の配線・
    道具の宣言・Node の断片）、package の中の置き場の中身（文書・役割文・git の hook は中のファイルが全部届くこと）、
    名指し（skill の 3 つ・ホストの入口の symlink・混ぜる配線のキー。リストのキーは、配線のハーネスの項目が
    全部在ること）。種類を変えるときは、宣言・一覧・
    この節を一緒に直す。
  - 照合は、宣言と clone を比べて欠けを返す関数で、一覧を読まない。派生リポジトリでは doctor の
    T10 がこれを「実体」の欄で見て、欠けがあれば fail にする。このリポジトリでは harness-only が、
    init した clone に対してこれを回し、あわせて core.hooksPath の先に bootstrap を起動する hook が在ることと、必ず失敗する
    step を足した設定で commit が止まることを見る（git の hook の置き場に hook が無いと、git は hook を起動せずに
    commit を通すため）。届けたものを 1 種類ずつ消した clone で、その種類を理由に落ちることは
    `crates/agents-harness/tests/harness_only.rs` が見る。
- 道具が書く記録 — バージョンの固定（.config/mise/conf.d/agents-harness.toml の 1 行。init と `sync --to` が書く）と、
  バージョンの固定ファイル（.agents/harness/harness-pin.toml）の「前に届けた一覧」の欄（`delivered`）と「届けた文書の言語」の欄
  （`language`）。どちらも sync が書く。
  バージョンの固定ファイルの形の正本は `crates/agents-harness/src/pin/files.rs`。sync はほかのキーとコメントを残し、`delivered` の
  塊と `language` の行だけを書き換える（[docs/distribution.md / バージョンの固定](#バージョンの固定)）。

決めたこと。

- 届けるファイルは、導入したバージョンと完全に一致させる。実行権限も比べる（中身だけを比べる写し方では
  実行権限の変更が届かなかった）。書く前に一覧を出し、`--check` では 1 バイトも書かない。
  - `--check` の終了コードは、届けたファイル・symlink・混ぜるキー・記録の差だけで決める。core.hooksPath の
    向け直しは表示するが数えない（Organizer の判断、2026-09-27）。core.hooksPath は clone ごとの git の
    設定で clone に含まれないので、数えると新しい clone と CI の checkout では `--check` と、それを見る点検の
    T10 が常に落ちる。向いているかは点検の C12 が見る。書く側の sync は今までどおり向ける。
- 新しいバージョンで届けなくなったファイルは消す。消す対象は、バージョンの固定ファイルに記録した「前に届けた一覧」から
  引く。前のバージョンの届けるファイルの一覧は、派生リポジトリの手元に残らないため。
  - 記録が無い clone（初回）では何も消さない。記録に在っても、絶対パス・`..` を含むもの・`.git` の中は
    消さない。
  - 届ける置き場に在る、記録にも一覧にも無いファイルは消さずに並べる。派生リポジトリが置いたもの
    かもしれず、記録から引くという決まりの外にあるため（Organizer の判断、2026-09-27）。
- 実行権限は一覧で宣言し、同梱したファイルの mode は使わない。実行ファイルへ同梱するとファイルの
  mode は保たれないため。宣言がこのリポジトリの git の mode と食い違わないことは判定表が見る。
- symlink を張る場所に実体（ディレクトリかファイル）が在るとき、届けるファイルの親に symlink が挟まる
  ときは、書かずに知らせる。中身を消さないためと、clone の外へ書かないため。
- 届けるファイルは追跡する。ホストは起動した時点で決まった場所から読むので、導入より前に在る
  必要がある（新しい clone・クラウドのコンテナ）。
- 設定の雛形（全行コメントの `.config/agent-harness.toml`）は、無いときだけ init が書く。中身はコードの
  既定値から作る（→
  [設定を埋める / 配る設定は全行コメントで既定値を見せる](../src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる)）。
  輸出元のリポジトリから作ったリポジトリには既に在るので書かない。init が書くようにした（[docs/decisions/template.md / init は新しい clone の初期化と写しの形からの移行を行い、書く前に一覧を出して --check では書かない](./decisions/template.md#init-は新しい-clone-の初期化と写しの形からの移行を行い書く前に一覧を出して---check-では書かない)）。空の clone を init して
  から template bootstrap で seed を受け取るときは、雛形のまま（bootstrap を起動した package の雛形と byte 単位で
  同じ）なら、bootstrap が手元に無いのと同じに扱ってテンプレートの設定で置き換える（Organizer の判断、
  2026-09-27）。1 字でも編集してあれば置き換えない。init と bootstrap を起動した package のバージョンが違って雛形が
  一致しないときも置き換えず、テンプレートのどのバージョンとも一致しないので「当てない」に倒れる。節の一覧は
  点検（T02・T09）と init が同じ 1 か所（`crates/agents-harness/src/config/defaults.rs`）から読む。2 つが同じ一覧を読むことと、コメントの値が既定値と同じことは
  `crates/agents-harness/tests/lib_config.rs` と `crates/agents-harness/tests/agents_init.rs` が見る。
- 役割文は写す。配置（`.agents/harness/tmuxp.yaml`）がファイルのパスで読み、起動係（`harness start`）が役割文の
  有無で古い clone を見分けるのにも使う（→ [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)）。
- 却下した案 — 役割文を CLI（`prompt` のような下位コマンド）で出して写さない案。配置のペインの
  コマンドが bootstrap を起動することになり、package を起動できない clone では役割文が空のまま立ち上がる。今の「役割文の
  無い clone では tmux を起動しない」と同じ見張りを、別の形で作り直すことになる。

# .claude/settings.json でマージするキー

- キー単位で混ぜるファイル — `.claude/settings.json` の hooks・env・autoMemoryEnabled・permissions.allow・
  permissions.deny（[hook の配線](./package.md#hook-の配線)。autoMemoryEnabled と permissions.deny を足した決定は [docs/decisions/delivery.md / autoMemoryEnabled と permissions.deny は配線で届け、seed にしない](./decisions/delivery.md#automemoryenabled-と-permissionsdeny-は配線で届けseed-にしない)、
  permissions.allow を足した決定は [docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。混ぜるキーの正本は一覧の `[[merge]]` の keys で、
  入れ子のキーは `.` でつないだパスで書く。混ぜる元は package のデータに置いた派生の形の配線
  （src/agents_harness/wiring/ の下。Codex の配線もここから届ける）。このリポジトリ自身の配線とは bootstrap の
  パスだけが違い、それ以外が一致することを判定表（`crates/agents-harness/tests/agents_sync.rs`）が見る。
  - 混ぜ方は値の形で決まる（`crates/agents-harness/src/agents/sync/merge.rs` の `merge_key()`）。hooks は項目単位で、ハーネスの項目だけを入れ替える。
    表（env）は 1 階層だけ混ぜ、同じキーはハーネスの値にする。リスト（permissions.allow・permissions.deny）は
    和集合で、派生リポジトリの項目（手で足した規則を含む）をその順のまま残し、ハーネスの項目のうち無いものを
    後ろに足す。それ以外（autoMemoryEnabled）はハーネスの値にする。
  - autoMemoryEnabled はバージョンごとに false に戻る。派生リポジトリが true にしても、次の sync がハーネスの値で
    書き戻し、`--check` はそれを差に数える。
  - 触らないもの — permissions のほかのキー（ask など）と、一覧に無い settings.json のキー
    （statusLine など）。派生リポジトリが足した allow と deny の項目も残る。
  - 限界 — ハーネスが後のバージョンで permissions.allow・permissions.deny から外した項目は、派生リポジトリに残る。
    和集合は派生リポジトリの項目とハーネスが前に届けた項目を見分けないため。外した項目を消すには、派生
    リポジトリで手で消す。例外は、前の名前の規則（`Bash(agents-harness <サブコマンド>:*)` の
    11 個）で、sync が今の配線に無ければ名指しで取り下げる（[Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）。
    bootstrap の改名の前のパスの規則（12 個）も、転送の sh を外した v1.3.0 から同じ形で取り下げる（[hook の配線](./package.md#hook-の配線)）。
  - `.claude/settings.json` が無い clone では、sync が配線の混ぜるキーだけを持つファイルを作る。init した空の clone にも、
    これで混ぜるキーが揃う。

# 届ける文書

- 決定 — 写す。sync が docs/ のうち届けるものを、派生リポジトリの `.agents/harness/docs/` へ写す。
- 理由 — 派生リポジトリの `AGENTS.md` の目次は `.agents/harness/docs/` の下を見出しつきで指していて、
  置き場のパスを変えなければ目次を書き換えずに済む。
- 理由 — エージェントは目次のリンクを辿ってファイルを読む。リンク先がリポジトリの中の追跡ファイルなら、
  新しい clone でもクラウドでも、ネットワーク無しで読め、見出しの実在も文書の検査で見られる（→
  [文書の書き方 / リンクはファイルと見出し込みで書く](../src/agents_harness/docs/documentation.md#リンクはファイルと見出し込みで書く)）。
- 決まり — docs/ の文書からのリンクは docs/ の中だけにする。skill・hook の README・道具の README へは
  リンクせず、名前で名指す。このリポジトリ（src/agents_harness/docs/）と派生リポジトリ
  （`.agents/harness/` の下）で、docs/ の外への相対パスが一致しないため。
- 決まり — 文書の中で下位コマンドを名指すときは `harness <下位コマンド>` の形で書き、bootstrap のパスは
  コードブロックの例の中だけに書く。bootstrap のパスは、このリポジトリ（bin/ の下）と派生リポジトリ
  （`.agents/harness/bin/bootstrap`）で違い、インラインコードのパスは文書の検査が実在を照合するため。
- 決まり — 点検が人向けの出力と `--json` の refs に出す在り処は、
  文書の節は届けた文書のパスを、登録簿とコードの行は導入した環境の中のファイルのパスを出す。派生
  リポジトリの clone には登録簿もコードも無いが、環境の中には在るので、エージェントがそのまま開ける。
- 決まり — 届ける `.md`（文書・役割文・skill）の中の名指し（`src/agents_harness/…`）は、sync が届けるときに
  派生リポジトリの clone で開ける形へ書き換える（ユーザの判断、2026-09-27）。このリポジトリの文書は
  そのまま検査する。規則は `crates/agents-harness/src/delivery/rewrite/references.rs` の `rewrite()` の 1 か所に置き、判定表は
  同じファイルの単体テストが持つ。init も sync を通るので同じ規則になる。
  - 書き換え先は手で持たず、届けるファイルの一覧と package の中身から導く。届けるものは一覧の from → to、
    届けない package のファイルとディレクトリ（package の根を含む）は `agents_harness/<package の中のパス>`。
  - 書き換えるのは `.md` だけ。bootstrap・git の hook・道具・配線・断片の中身は変えない。動作に関わりうるうえ、
    bootstrap と git の hook の注釈は両方の clone を並べて説明していて、書き換えると誤りになる。派生リポジトリの clone に
    `src/agents_harness/` が残るのは、この `.md` 以外のファイルの注釈と、下の例外だけになる。
  - 書き換えると誤った記述になる箇所は例外として書き換えない。このリポジトリ自身の置き場の説明・両方の clone を
    並べた記述・このリポジトリで測ったコマンド・このリポジトリだけの skill がこれに当たる。例外は
    （文書, 見出し）の節か（文書, 行の一部の文字列）の箇所で、一覧は `KEEP_SECTIONS` と `KEEP_SPOTS` が
    正本。判定表は、例外が文書に今も在ることと、書き換えた後に残る名指しが例外の中だけであることを見る。
    名指しを新しく足したら、書き換わる形にするか例外に足すかを決める。
  - インラインコードとフェンスの中の名指しも書き換える。名指しはほぼインラインコードで書かれ、フェンスの中は
    bootstrap のコマンドの例なので、派生リポジトリの clone では派生リポジトリの bootstrap を示すのが正しい。Markdown のリンクの
    相対パスは、届けた先で同じファイルを指すように書き直す（届ける置き場の並びが package の中と違うため）。
    インラインコードとフェンスの中のリンクの形は例なので触らない。届けるものを指さないリンクは判定表で落とす。
  - sync は書き換えた後の中身と比べ、その中身を書く。doctor の T10 は固定したバージョンの `sync --check` を起動するので、
    同じ比べ方になる。
- 決まり — 派生リポジトリ自身の文書の検査は、届けたファイルを対象から外す。届けた文書は module の名前と、
  例外として残したこのリポジトリのパスを名指すので、派生リポジトリの clone では照合できない。正しさはこのリポジトリの
  検査が持ち、派生リポジトリでは doctor が「導入したバージョンと同じ中身か」だけを見る。
  - 決定（Organizer の判断、2026-09-27）— 外すのは、バージョンの固定ファイルの `delivered` に載っている
    届けたファイルの全部（文書・skill・役割文・bootstrap・道具の宣言）。どれもこのリポジトリの置き場を名指し、
    正しさはこのリポジトリの検査が持つ。派生リポジトリの持ち物（`AGENTS.md`・README・派生リポジトリが
    育てる skill・設定）は今までどおり検査する。
  - 外すのは検査の対象（どのファイルの中を見るか）だけで、参照先としては今までどおり実在する。派生
    リポジトリの目次が届けた文書の見出しを指すリンクは、その見出しの実在まで見る。目次の網羅
    （`[docs] roots`）の形は変えない（既定の roots は派生リポジトリ自身の docs/ で、届けた文書を含まない）。
  - 一覧は固定ファイルから読み、置き場の形からは推し量らない。届けていないファイルを同じ置き場に足せば、
    派生リポジトリの持ち物として検査する。固定ファイルの無い clone（このリポジトリ）では何も外さない。
  - `harness` の docs・markup・terms・claims・drift が、doc/ の共有部分の同じ判定（`delivered_files()`）を通し、
    外した件数を要約行に出す。doctor の C21 は docs と同じ検査器を起動するので、同じ範囲になる。doctor の T07 は、
    外した結果として定期精査の対象が 0 件になった派生リポジトリの clone（seed を置いていない clone）では、fail ではなく
    n/a にする（T06 と同じ形）。ハーネスのリポジトリの 0 件は fail。
- 却下した案 — package に同梱して CLI で引く案（目次からは下位コマンドを名指す）。読むたびにコマンドを
  1 回打つことになり、目次のリンクの実在も見出しの実在も検査で見られない。
- 却下した案 — リンク先を GitHub の URL（tag で固定）に変える案。読むのにネットワークが要る。

# フックの設定

- 決定 — Claude（`.claude/settings.json`）・Codex（`.agents/hooks.json`）・git の pre-commit は、bootstrap をパスで呼ぶ
  （`"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap" hook guard`・`"$(git rev-parse --show-toplevel)/.agents/harness/bin/bootstrap"
  hook guard agent=codex`・githooks の `exec "$(dirname "$0")/../bin/bootstrap" check hook`）。`harness` を名前では呼ばない。
  hook の PATH は起動する側しだいで、mise の shims や activate の PATH を持つとは限らないため。
- git の hook は bootstrap を自分の位置からの相対で起動する（githooks/ から見て ../bin/bootstrap）。このリポジトリの
  src/agents_harness/ の下の bin/ と githooks/ と、派生リポジトリの `.agents/harness/` の下の 2 つは同じ相対の並びなので、
  同じ hook のファイルがどちらでも bootstrap に届く。
- 前のバージョンの bootstrap のパス（`.agents/harness/bin/harness`）を呼ぶ配線の項目は、sync がハーネスの項目として今のパスの
  項目に入れ替える。そのパスの許可の規則（12 個）は名指しで取り下げる。見分ける目印（`PREVIOUS_ENTRIES`・
  `PREVIOUS_ENTRY_MARKS`・`RETIRED_ALLOW`）は、v1.1.0 より前の clone から直接バージョンアップする sync のために今も持つ
  （[hook の配線](./package.md#hook-の配線)の bootstrap の名前の決定）。
- Codex の配線（.agents/hooks.json）の中身が変わると、Codex は hook の command ごとの信頼の hash が合わず、起動時に
  review を求める。信頼し直さないと Codex では guard が動かない。sync は中身を書き換えたとき、
  「次にすること」に、codex を次に起動したら hook の review で信頼し直すことを出す。
- Codex の sandbox の中からは導入できないので、導入はセッションの頭の hook と人が行う。

# seed

テンプレートの seed（派生リポジトリが初回に受け取り、そのあと自分で育てるもの）の正本は、`src/agents_harness/template/` に
同梱した中身で、各ファイルは派生リポジトリでのパスに `.seed` を付けた名前で置く。seed の訳は
`src/agents_harness/locales/<言語>/template/` の下に同じ名前で置く（→ [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。単位と、言語ごとにパスごとの過去のバージョンの blob の名前は
`src/agents_harness/harness-template.toml` が持つ（考え方は
[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)・
[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)）。

単位ごとに当てる形は `template -h`（→ [docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）、`install` が当てる条件は
`install -h`（→ [docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。

- この節は [ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)（ユーザの判断、2026-10-04）の形で
  書く。seed はハーネスに同梱する。seed の輸出元だったテンプレートのリポジトリは、最後の push（2026-10-04）の後に archive され、今は使わない（このリポジトリの
  文書では「輸出元のリポジトリ」と書く）。
- 決定 — seed の正本を agents-harness に移し、src/agents_harness/template/ に、派生リポジトリでのパスに .seed を付けた名前で
  同梱する（[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)。名前の形は Organizer の判断、2026-10-04）。そのままの名前で置くと、入れ子の
  .gitignore・CLAUDE.md・AGENTS.md がこのリポジトリに効き、このリポジトリの文書の検査と linter がテンプレートのファイルを
  検査する。名前の付け外しは crates/agents-harness/src/delivery/template_ledger.rs の 1 か所が持ち、build.rs は名前のまま
  同梱する。取り込んだのは輸出元のリポジトリの main の 561adee（v1.1.0 にバージョンアップし、README と CI の bootstrap の名指しを直した後。
  Organizer の判断、2026-10-04）の時点で、取り込んだ直後の中身はその時点と byte 単位で同じだった。以後、seed はこのリポジトリだけで直す
  （手順は [docs/development.md / seed と訳を直す](./development.md#seed-と訳を直す)）。
  - 取り込みの後に 1 か所だけ直した。.github/workflows/checks.yml の seed のコメントが、実測の出どころとして輸出元の
    リポジトリの名前を書いていて、このリポジトリの commit 前の検査（当時の origin の工程）が止めたため、出どころを
    「agents-harness の実測」に言い換えた。台帳の [history.ja]（取り込んだ当時は [history]）は、取り込んだ時点のバージョンを
    そのパスの列の 2 番目に持つ。
  - 単位と、パスごとの過去のバージョンの blob の名前は、台帳（`src/agents_harness/harness-template.toml`）に持つ。単位の分け方は
    台帳が正本。過去のバージョンは輸出元のリポジトリの main の、取り込んだ時点までの履歴から作った（Organizer の判断、2026-10-04）。
  - テンプレートの seed を言語ごとに持つ決定（[docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）で、過去のバージョンの列を言語ごとの表（`[history.<言語>]`）に分けた。単位は言語に依らず 1 組で、原文（ja）の表は同梱の
    全部を、訳の言語の表は訳の在るパスだけを持つ。派生リポジトリ側の記録の形は変えない（記録の blob がどの言語の表に在るかで、
    どの言語で当てたかが分かるため。記録にキーを足すと、前のバージョンの実行ファイルが記録を読めなくなる）。同じ決定で、
    `template-ledger --check` が seed のリンク（Markdown の seed のリンクと、それ以外の seed の注釈の中の見出し付きの名指し）が、
    空の clone に init を打った直後の clone で届けるファイルと seed の見出しに着くかを、原文の言語と seed の訳を持つ言語ごとに見るように
    した。届ける文書の見出しを直すと seed の目次が切れるが、それを commit の前に見る検査が無かった（派生リポジトリの clone の
    doctor の C21 と、commit の前には回さない check-derived だけが見ていた）ため。
  - 後に、同じ clone で seed の目次（AGENTS.md）が届ける文書の見出しを網羅しているかも見るようにした（[docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)。Organizer の判断、
    2026-10-04）。決まりはハーネスのリポジトリ自身の目次の網羅と同じで、目次は `[docs] index` の既定、置き場は届ける文書の
    置き場、深さは `[docs] index_heading_depth` の既定を使う。v1.2.0 で届ける文書に足した見出し 2 つが seed の目次に無いまま
    配られた（輸出元のリポジトリの Organizer の報告）。派生リポジトリの C21 は、配る設定の `[docs] roots` が既定のままなので
    届けた文書の置き場を網羅の対象に持たず、この欠けを見ない。seed の `docs/` 直下は、その C21 が見るので対象に入れない。
  - 同じ決定の 2 本目で、テンプレートを当てる言語を、対象の clone の設定の `[language] repository` にした（訳の在る seed は訳を、
    無い seed は原文を当てる）。init は言語を `--language` > 対象の clone の設定 > 既定 の順に決め、設定の雛形・届けるファイル・
    seed に同じ言語を渡す（前は届ける言語を cwd の clone の設定から読んでいたので、`--target` で別の clone に打つと食い違った）。
    init が置く雛形と設定の seed は `[language] repository` の行だけを有効にする（作ったときにリポジトリの言語を決め、
    既定の言語が en に替わった後も、作った clone の言語を変えないため）。言語を替えた clone では、手を入れていない seed は古いだけとして
    新しい言語のバージョンに替わり（記録の無い clone では、どの言語の過去のバージョンも古いだけと読む）、手を入れた seed は 3 方向マージを
    当てずに「前に当てたバージョンが別の言語」として出す（当てる言語の古いバージョンが派生リポジトリの履歴に残っていると、それを基点に
    取り込み済みと読んでしまうため）。.toml の seed は、3 方向マージがきれいに当たっても結果が TOML として読めなければ
    書かない（派生リポジトリが別の場所に書いた `[language]` と、テンプレートが足した `[language]` が並ぶなど）。
  - Node の lint と整形の設定の単位と、function-extraction の skill の単位は、当てる条件 node（言語ガードの判定）を持つ
    （Organizer の判断、2026-10-04）。テンプレートを当てる判定から、Node の無い clone にはこれらを置かない（輸出元のリポジトリの
    seed だった頃は、どの clone にも置いていた）。後で package.json を置いてテンプレートを当てると置かれる。
  - 派生リポジトリ側の記録（当てた単位・断った単位・当てた時の blob の名前）は .config/agent-harness-template.toml に置く
    （Organizer の判断、2026-10-04）。読み書きの部品は seed の同梱と同時に置き、書く経路は template apply（
    [CLI の下位コマンド](./package.md#cli-の下位コマンド)の template の項）と、install（同じく install の項）。
- 決定 — 新しいリポジトリは、空の git の clone に `harness init` を打って作る。同梱した seed も同じ実行の中で当たり、記録が
  できる（[docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）。"Use this template" の入口は ADR 0003 で無くした（輸出元のリポジトリは archive 済みで、そのテンプレートリポジトリの設定は使わない）。
- 決定 — 既存のリポジトリにも、その中で `harness init`（先に `--check`）を打つ。テンプレートの checkout か URL を渡す
  `--template` は外した。バージョンは `--version` > 対象の clone の conf.d > いま起動しているバージョン の順に決める。
  当てられなかった前からあるファイルは、手で整えて `template apply --resolved <パス>` で記録する（[docs/decisions/template.md / template apply --resolved は同梱の今のバージョンを記録する](./decisions/template.md#template-apply---resolved-は同梱の今のバージョンを記録する)）か、その単位を
  `template apply --decline` で断る。手で整えただけでは基点が無いままなので、記録するまでエラーが続く。
- 決定 — seed の更新は、記録の在る clone では `harness install` が当て（[docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）、`harness template apply` でも受け取れる。記録の
  無い clone（記録を置く前に作った派生リポジトリ）は、人が `template apply --check` で見て、要らない単位を断って
  から `template apply` を打つ。install が記録の無い clone に当てない理由は [CLI の下位コマンド](./package.md#cli-の下位コマンド)の install の項。
  セッション開始時の自動のバージョンアップでは当てない（ADR 0003。Organizer の判断）。
- 決定 — 輸出元のリポジトリは、見本の派生リポジトリとして残し、自動のバージョンアップとテンプレートの適用が実際に回る試験台にする
  と決めていた（ADR 0003。Organizer の判断）。後にユーザが archive した（2026-10-04）ので、見本と試験台の役目は無くなった。seed の
  編集は agents-harness だけで行う。
- 決定 — check-derived は、同梱した seed を空の clone に当てて組む形に替え、deploy key と輸出元のリポジトリの
  checkout への依存を外した（ADR 0003。[docs/decisions/template.md / check-derived は同梱した seed を空の clone に当てて組む](./decisions/template.md#check-derived-は同梱した-seed-を空の-clone-に当てて組む)）。空の git の clone に、いま起動しているバージョンの置き場に置いたこの clone の実行ファイルで
  init を打ち（init は固定するバージョンがいま起動しているバージョンと同じときだけ seed を当てる）、Node の seed は package.json を置いた後の
  `template apply` で当てる（seed の README の手順と同じ順）。`--template` は外し、渡すと使い方の誤りにした（Organizer の判断、
  2026-10-04）。
  - 同梱した seed の CI（.github/workflows/checks.yml）から、固定したバージョンの agents-harness を deploy key で checkout して
    `check-derived --template` にその clone を渡す工程を外した。ADR 0003 の 3 つ目の「テンプレートであることを前提にした工程」に
    当たり、`--template` を外すと、新しいバージョンに固定した派生リポジトリで使い方の誤りになるため（Organizer の判断、2026-10-04）。
    手を入れていない派生リポジトリの checks.yml は、install か template apply で「古いだけ」として置き換わる。
  - 「前のパスの派生リポジトリに `sync --to` を当てる」確認（[docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)）は、check-derived が前のパスの clone を組まなくなったので、
    閉じた mise で回る判定表（crates/agents-harness/tests/agents_sync.rs の `to_moves_a_tree_at_the_previous_path_to_bootstrap`）
    に移した（Organizer の判断、2026-10-04）。転送の sh を外す確認（[docs/decisions/delivery.md / 改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）も、同じファイルの
    `to_removes_the_forwarder_at_the_previous_path` に置いた。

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
- doctor が固定したバージョンについて見る内容は [docs/doctor.md / T 群（ハーネス自身の整合）](./doctor.md#t-群ハーネス自身の整合) の T13 にある。

- 最新への自動のバージョンアップ（[docs/decisions/sync.md / バージョンはセッションの開始時に最新の Release へ自動でバージョンアップし、届いたファイルだけを commit する](./decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する)）

  下の形は push の形（`[tasks] flow = "push"`）だけにする。PR の形（既定）では、どの clone もセッションの開始時に
  バージョンアップせず、知らせるだけにし、新しい Release は Organizer が PR で取り込む
  （[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）。
  - 最新の解き方 — `pin::mise::latest()` の 1 か所に置き、`mise latest github:Vaduz/agents-harness` を 10 秒の上限で起動する。mise が
    無い・終了コードが 0 でない・出力が空・時間切れのときは「分からない」として何もしない（ネットワーク・資格情報・レート
    制限の失敗はこのどれかになる）。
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
      そちらにする。
    - 新しい Release の後の最初のセッションの開始は、commit 前の検査の分だけ待つ。
    - commit は新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに SIGTERM を送り、猶予の間に終わら
      なければ SIGKILL を送る。SIGKILL で
      停止したときは、打ち切る直前に開いた index.lock と同じファイル（開いたものと今のパスの device と inode が同じ）と、停止した
      git の pid の名前の一時の index（`next-index-<pid>.lock`）だけを消す。ほかのプロセスの lock は触らない。
    - 打ち切る直前の index.lock は、消すかを決めるまで開いたまま持つ。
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
  - バージョンアップする sync の停止方法（[docs/decisions/sync.md / 自動のバージョンアップの打ち切りは子のプロセスグループごと停止する](./decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する)）
    - バージョンアップする `sync --to` も commit と同じく新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに
      SIGTERM を送り、猶予の間に終わらなければ SIGKILL を送る。
  - 知らせ — バージョンアップしたときは、モデルへ「ハーネスを <新> にバージョンアップして commit した（<旧> から。commit <短い SHA>。push はしていない）。
    `.agents/harness/bin/bootstrap restart --resume` で再起動する。Organizer は全 Worker の再起動を確認する」を渡す。この hook はバージョンアップする前のバージョンの
    harness で動いているので、新しいバージョンで動くには再起動が要る。バージョンアップしないときは、新しい Release・バージョンアップしない理由・
    `harness sync --to <最新>` を知らせる。
  - 同じマシンの複数の clone — 起動係が Organizer と Worker を同時に起動すると、各 clone のセッションの頭の hook が同時にバージョンアップする。
    - mise の導入は、mise の置き場の錠に任せる。
    - commit — 各 clone が同じ中身の commit を別々に作る。push はしないので origin では競合しない。main を取り込むときに
      rebase すれば、先に main に入った同じ中身の commit と重なる自分の commit は git が落とす。
      `git merge --ff-only` と `git pull --ff-only` は、履歴が分かれているので止まる。
  - doctor の T13 は、固定と最新の Release の差を見る（[docs/doctor.md / T 群（ハーネス自身の整合）](./doctor.md#t-群ハーネス自身の整合)）。
  - 設定 — `[harness] auto_update`（既定 true。キーの正本は `crates/agents-harness/src/config/defaults.rs`。流れごとの意味はそのコメント）。オフでも知らせは出す。
  - 判定表 — 最新は、閉じた mise の PATH の先頭に置いた包み（`mise latest` にだけ決めたバージョンで答え、ほかは本物の mise に
    渡す sh）で模擬する（tests/common の `ClosedMise::fake_latest`）。自動のバージョンアップは
    `crates/agents-harness/tests/agents_auto_update.rs`、`sync --to` の省略は `crates/agents-harness/tests/agents_sync.rs`、T13 は `crates/agents-harness/tests/doctor.rs` が見る。

- 決まり — 派生リポジトリでバージョンアップした後（sync の `--to` の後）は、Organizer が Worker 全員の再起動を
  確認する。各 Worker に `harness version` を打たせ、答えが返るかと、固定したバージョンと導入済みの
  バージョンが合っているかを見て、答えない Worker のペインは
  Organizer が肩代わりとして再起動する（ユーザの決定、2026-09-28 →
  [複数エージェントで回す / Organizer と Worker](../src/agents_harness/docs/multi-agent.md#organizer-と-worker)）。
  バージョンアップするたびに再起動するのは、package と役割文が変わるため。輸出元のリポジトリの Worker が、起動し
  直し待ちのまま 3 回のバージョンアップを越えて停止していた。
