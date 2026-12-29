# 派生リポジトリへの配布

派生リポジトリがハーネスを受け取り、固定したバージョンを起動し、バージョンアップする仕組み。

# 配布の方式

ハーネスは mise で固定したバージョンを入れ、派生リポジトリに届けた sh の bootstrap から起動する。設計は
[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)。
配布の方式（github backend・実行ファイルの名前・Release の資産）は
[配布の方式](#配布の方式)、配線で混ぜるキーは
[.claude/settings.json でマージするキー](#claudesettingsjson-でマージするキー)、guard を起動できないときの扱いは
[フックの設定](#フックの設定)、tag と Release の決まりは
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
  リポジトリに `harness init` を打つ（`init -h`）。
- CI で取る形 — ハーネスを入れる工程の env に job の token を `MISE_GITHUB_TOKEN` として渡す。github の backend
  （v1.0.0 以降）は Release の資産を GitHub の API で取るため（→
  [docs/decisions/sync.md / CI でハーネスを入れる工程は job の token を渡し、secret を使わない](./decisions/sync.md#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)・
  [docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)・
  [設定を埋める / 言語と GitHub と文書](../src/agents_harness/docs/configuration.md#言語と-github-と文書)）。

ハーネスは Rust の実行ファイル（`harness`）で、ビルド済みのバイナリの形で動かす。配布は mise の github backend で、
派生リポジトリは mise で固定したバージョンを届けた bootstrap から起動する。配布の方式の決定は
[docs/decisions/architecture.md / ハーネスは Rust の実行ファイルで、配布は mise の github backend にする](./decisions/architecture.md#ハーネスは-rust-の実行ファイルで配布は-mise-の-github-backend-にする)。
配布の仕組みは [docs/distribution.md / 派生リポジトリへの配布](#派生リポジトリへの配布) にも書いてある。

- 決定 — 配布は mise の github backend（`github:Vaduz/agents-harness`）。GitHub の Release に置いたビルド済みのバイナリを
  mise が入れる。ubi backend は使わない（mise 2026.8.10 は ubi に「deprecated … Use the github backend instead … This will be
  removed in mise 2027.1.0」と出す。実測 R-1）。
- 決定 — 対象は linux（x86_64・aarch64 の gnu。glibc は、release-assets の `GLIBC_VERSION` が固定したバージョン以上）と macOS（aarch64 の apple-darwin）。Windows は対象にしない。x86_64 の macOS の
  資産は付けない。Linux の資産は musl の静的リンクから glibc への動的リンクへ替えた（[docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。

# バージョンの固定

- 決定 — 派生リポジトリのバージョンの固定は、mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の
  `[tools]` の 1 行（`"github:Vaduz/agents-harness" = "<tag>"`）に置く。届けるファイルではなく、init と `sync --to` が書く
  記録にする。書き形（tag の名前のまま、v 付き）はこの節の下にある。
- 人とセッションが `harness` を名前で呼んでも、clone の中では固定したバージョンで動く。
- バージョンの固定ファイル — .agents/harness/harness-pin.toml に残るのは `delivered`（前に届けた一覧）と `language`
  （届けた文書の言語）だけ。形の正本は `crates/agents-harness/src/pin/files.rs`。sync はほかのキーとコメントを残し、`delivered` の
  塊と `language` の行だけを書き換える。固定は tag だけで、commit の SHA や clone ごとの環境は持たない。同じマシンの clone は、
  mise がマシンごとに入れたバージョンを使う（ユーザの決定、2026-09-30）。
- ハーネスのリポジトリには、この 1 行を置かない（置くと、名前で呼ぶ `harness` が開発中の clone ではなく出したバージョンを起動する）。

- 決定 — conf.d の行は `"github:Vaduz/agents-harness" = "<tag>"`。bootstrap は道具の名前を `github:Vaduz/agents-harness` にし、
  `mise where` の置き場の直下の harness を exec する（github backend は tar.gz の直下をそのまま置く。実測 R-5）。mise の自動導入と
  止め方は、[docs/distribution.md / bootstrap](#bootstrap) のとおり。
- 決定 — conf.d に書く値は、tag の文字列のまま（`v1.0.0`）にする。mise は v の付いた値も付かない値も同じ Release に
  解き（先に v の付いた tag を引く）、置き場のディレクトリの名前と `mise current` の答えは v を外した形（1.0.0）になる。conf.d の
  固定と入ったバージョンを比べる判定（doctor の T13 など）は、頭の v を外して比べる（実測 R-8）。
  - 固定を書く口は 3 つ（セッションの開始時の自動のバージョンアップ・`sync --to`・init）で、どれも `pin::version::tag_form` で書き形をそろえる
    （数字で始まるバージョンの頭に v を足す。[docs/decisions/sync.md / conf.d の固定のバージョンは tag の名前（v 付き）にそろえて書く](./decisions/sync.md#confd-の固定のバージョンは-tag-の名前v-付きにそろえて書く)）。github backend の `mise latest` は v を外して答える
    （1.0.2。輸出元のリポジトリでの実測、2026-10-04）ので、そろえないと、自動のバージョンアップと tag を省いた `sync --to` が v の無い形を
    書き、tag を渡した `sync --to` と init は v 付き（v1.0.2）を書く。複数の clone のバージョンアップの commit が固定の 1 行だけ違い、
    rebase で落ちずに衝突した（同じ実測）。release-check は v の付いた tag しか作らないので、v を足しても別の Release を指さない。
  - そろえる箇所は `pin::mise::latest` の戻り・`pin::files::write_version`・`sync --to` の入口・init の使うバージョンの 4 つ。`sync --to` の `--check`
    と init の「変わらない」の判定も、そろえた形と今の固定の文字列を比べる。
  - 同じバージョンで書き形だけが違う固定（v1.0.2 と 1.0.2）は、自動のバージョンアップでは書き直さない。バージョンアップの commit が衝突するのは別々の clone が
    同じバージョンへバージョンアップするときだけなので、3 つの口が同じ形を書けば足り、次のバージョンへのバージョンアップで 1 度にそろう。`sync --to <同じバージョン>` と init は
    書き直す（`--check` は 1）。
- 決定 — prerelease のバージョン（頭の v と数の並びの直後に `-` が続くバージョン。v1.0.0-rc.1）は固定に使わない
  （[docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。mise は prerelease のバージョンを、install では頭の v を外した名前の置き場に入れるが、conf.d の値は v を残した名前の置き場に
  結び付けるので、届けた bootstrap のバージョンなしの `mise where` が入っていないと答え、harness を起動できない（実測 R-13）。
  - `sync --to <tag>`（`--check` でも）・init（`--version`・テンプレートの固定・今の固定のどこから来たバージョンでも）は、
    prerelease のバージョンを理由を出して 1 で拒み、何も書かず、mise も起動しない。conf.d を書く口（`pin::files::write_version`）も書かない。
    判定は `pin::version::prerelease_refusal` の 1 か所。自動のバージョンアップは、最新が prerelease ならバージョンアップしない。
  - release-check は prerelease の名前を受け続ける。prerelease のバージョンは tag を明示すれば導入できるが、固定には使えない。
    公開の前の資産と導入の確認には rc の tag を使わない（下の「Release の資産と Organizer の手順」）。
  - 判定表が手で置く置き場は、mise の install と同じく頭の v を外した名前にする（tests/common の `ClosedMise::place`）。
- 決定 — mise の集約先（mise-versions.jdx.dev）への問い合わせを止める（[docs/decisions/sync.md / mise の versions host への問い合わせを止め、private の名前を送らない](./decisions/sync.md#mise-の-versions-host-への問い合わせを止めprivate-の名前を送らない)）。新しい mise
  （2026.9.17）は、github backend の道具を入れる前に、リポジトリ名と tag をそこへ問い合わせる（実測 R-12）。派生リポジトリが private の道具を
  宣言していると、その名前が外へ出る。mise の設定
  use_versions_host を false にする形を 3 つ重ねる。どれも、効く範囲がほかで覆えない。
  - 届けた bootstrap が `MISE_USE_VERSIONS_HOST=false` を export する（`unset PYTHONPATH` と同じ行。行数は変えない）。bootstrap
    自身の mise where・install と、bootstrap が起動する harness とその子に効く。
  - harness は、process の頭で同じ変数を環境に置く（`pin::mise::keep_versions_host_off()`）。mise を起動する箇所ごとに付けず、全部の子に
    受け継がせる。ユーザのグローバルの CLI（mise の shim）から起動した init・`sync --to` は bootstrap を通らないため。
  - README の導入の手順で、ユーザのグローバルの設定（`mise settings set use_versions_host false`）を `mise use -g` の前に案内する。
    `mise use -g`・`mise upgrade` と、ユーザがリポジトリの中で手で打つ mise に効くのはこれだけで、ハーネスはユーザの設定を書かない。
  - 届ける道具の宣言（.config/mise/conf.d/harness-tools.toml）には `[settings]` を書かない。プロジェクトの設定ファイルに
    `[settings]` が在ると、mise はそのファイルの trust を求め、trust していない clone では mise where・mise ls が 1 で終わる
    （2026.8.10 と 2026.9.17。実測 R-12）。届けた bootstrap が harness を起動できなくなるため。届ける中身が [tools] だけで
    あることは判定表（crates/agents-harness/tests/lib_delivery.rs）が見る。バージョンの固定（agents-harness.toml）にも同じ理由で書かない。
  - ユーザの環境の値（true）も上書きする。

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
  export し、harness は process の頭で同じ変数を環境に置く（根拠と実測は[バージョンの固定](#バージョンの固定)）。

- bootstrap と harness の分担（[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)）

  - bootstrap が持つのは、上の「bootstrap」の 2〜5（mise を探す・ハーネスのリポジトリを見分ける・固定したバージョンを
    引いて起動する・入っていないときの `mise install` と入れられないときのふるまい）と、mise の導入だけ。
  - harness が持つ（入った後に動く）— `version` の答え（`version_lines()`）は `harness version` が持ち、conf.d の固定した
    バージョン・導入済みのバージョン（`mise where` の置き場の実行ファイルの答え）・起動している実行ファイルの 3 行で作る。ハーネスの
    リポジトリでは、開発用の build が crate の Cargo.toml の version と違うことの知らせも出す。`install` も harness が答える
    （conf.d のバージョンを入れ、置き場を出し、core.hooksPath を向け、同梱したテンプレートの seed を当てる →
    [seed](#seed)）。bootstrap も `install` を harness に渡す（[docs/decisions/sync.md / bootstrap の install も harness へ渡す](./decisions/sync.md#bootstrap-の-install-も-harness-へ渡す)）。
  - SessionStart の知らせ — bootstrap が入れてから harness を起動するので、harness の session-start
    の hook が持つのは 1 つだけ。起動している実行ファイルが、この clone の conf.d のバージョンの置き場の実行ファイルと違えば、restart
    で再起動するよう 1 行出す（古い PATH の shims から起動したときなど）。同時の導入は mise の置き場の錠に任せる。
    入れられないときの知らせは、bootstrap の 1 行だけ。
  - bootstrap にはバージョンの文字列を持たせない。
- クラウドのセッション（session-start-remote）の hook は mise を入れず、`[node] install` のコマンドを起動するだけで、mise の導入は
  bootstrap が行う。クラウドのセッションで bootstrap が mise の導入と固定したバージョンの取得を通せるかは、確認していない。

- ハーネスのリポジトリの開発用の分岐は、cargo が build した target/ の下の
  harness（無ければ cargo build を案内して止める）に切り替える（[docs/decisions/devtools.md / 開発用の分岐は build 済みの target/debug/harness を起動する](./decisions/devtools.md#開発用の分岐は-build-済みの-targetdebugharness-を起動する)）。

# サブコマンドの実行方法

- 決定 — `harness <サブコマンド>`（mise の shims か `mise activate` の PATH）。clone の中では固定したバージョンが起動する。
  役割文・README・案内の文面・doctor と sync の直し方の文言もこの形で書く。
- 決定 — permissions.allow の規則を `Bash(harness <サブコマンド>:*)` にする（載せる下位コマンドの一覧は
  src/agents_harness/wiring/claude-settings.json が正本。[docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
  bootstrap をパスで呼ぶ形（`Bash(.agents/harness/bin/bootstrap <サブコマンド>:*)`）も並べる（shims の無いセッションの呼び方）。
  このリポジトリの規則は `Bash(harness <サブコマンド>:*)` と、bootstrap のパスをこのリポジトリの置き場にした
  `Bash(src/agents_harness/bin/bootstrap <サブコマンド>:*)`（配線の照合の置き換えが 1 回で成り立つ形）。前の名前
  （`agents-harness`）の規則は、sync が名指しで取り下げる（下の決定）。
- Claude Code の auto mode の分類器がこれらの規則を通すかは、確認していない。
- 決定 — npm の scripts（package.fragment.json の `check:*`）と CI の工程は、hook と同じく bootstrap をパスで呼ぶ
  （Organizer の判断、2026-09-30）。どちらも CI と人の両方から起動し、PATH に mise の shims が在るとは限らないため。
- 注意 — Claude の Bash の PATH は、セッションを開始した時点の `mise activate` の結果で固まる（測った claude の PATH には、
  起動した clone の conf.d の道具の置き場が並んでいた）。セッションの途中で `sync --to` でバージョンアップしたら、restart で起動し
  直すか、bootstrap のパスで呼ぶ。

- 決定 — 人とセッションは `harness <サブコマンド>` で呼ぶ（mise の shims か `mise activate` の PATH）。permissions.allow の規則は
  `Bash(harness <サブコマンド>:*)` と、bootstrap をパスで呼ぶ形。
- 決定 — 前の名前の規則（`Bash(agents-harness <サブコマンド>:*)` の 11 個）は、sync が派生リポジトリの permissions.allow から
  名指しで取り下げる。一覧は delivery の module に持つ。混ぜるリストは和集合なので、配線から外しても残り、その名前が固定した
  バージョンを指さず、ユーザのグローバルの別の CLI を確認なしに通しうるため。消すのは今の配線がもう持たない規則だけで、ユーザが
  手で足したほかの規則は残す。取り下げは `sync --check` の差に数える。
- 分類器が permissions.allow の規則（`Bash(harness <サブコマンド>:*)`）を通すか（[docs/distribution.md / サブコマンドの実行方法](#サブコマンドの実行方法)）。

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
  - 必ず含む種類 — 上に挙げた種類は、一覧とは別に `crates/agents-harness/src/delivery/required.rs` が宣言する（[docs/decisions/delivery.md / 届けるファイルの一覧の欠けは、一覧とは別に宣言した必ず含む種類と照合して落とす](./decisions/delivery.md#届けるファイルの一覧の欠けは一覧とは別に宣言した必ず含む種類と照合して落とす)）。
    種類を変えるときは、宣言・一覧・この節を一緒に直す。
  - 照合は、宣言と clone を比べて欠けを返す関数で、一覧を読まない。派生リポジトリでは doctor の T10、このリポジトリでは harness-only がこれを回す。
- 道具が書く記録 — バージョンの固定（.config/mise/conf.d/agents-harness.toml の 1 行。init と `sync --to` が書く）と、
  バージョンの固定ファイル（.agents/harness/harness-pin.toml）の「前に届けた一覧」の欄（`delivered`）と「届けた文書の言語」の欄
  （`language`）。どちらも sync が書く。
  バージョンの固定ファイルの形と書き換え方は[バージョンの固定](#バージョンの固定)。

決めたこと。

- 届けるファイルは、導入したバージョンと完全に一致させる。実行権限も比べる（中身だけを比べる写し方では
  実行権限の変更が届かなかった）。書く前に一覧を出し、`--check` では 1 バイトも書かない（→
  [docs/decisions/sync.md / 届けるファイルは中身と実行権限の両方を同梱したバージョンに一致させる](./decisions/sync.md#届けるファイルは中身と実行権限の両方を同梱したバージョンに一致させる)）。
- 新しいバージョンで届けなくなったファイルは消す。消す対象は、バージョンの固定ファイルに記録した「前に届けた一覧」から
  引く。前のバージョンの届けるファイルの一覧は、派生リポジトリの手元に残らないため。
  - 記録が無い clone（初回）では何も消さない。記録に在っても、絶対パス・`..` を含むもの・`.git` の中は
    消さない。
  - 届ける置き場に在る、記録にも一覧にも無いファイルは消さずに並べる。
- 実行権限は一覧で宣言し、同梱したファイルの mode は使わない。
- symlink を張る場所に実体（ディレクトリかファイル）が在るとき、届けるファイルの親に symlink が挟まる
  ときは、書かずに知らせる。中身を消さないためと、clone の外へ書かないため。
- 設定の雛形（全行コメントの `.config/agent-harness.toml`）は、無いときだけ init が書く。中身はコードの
  既定値から作る（→
  [設定を埋める / 配る設定は全行コメントで既定値を見せる](../src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる)）。
  雛形のままの設定は、init が同じ実行で当てる seed の設定に置き換わる。`--no-template` のときと、`--version` か clone の固定の
  バージョンがいま起動しているバージョンと違うときは init が seed を当てないので、後の `template apply` で置き換わる
  （どちらも無く最新の Release のほうが新しいときは、init を渡し直した先の実行が当てる）（→
  [docs/decisions/template.md / init が置いた設定の雛形のままなら bootstrap がテンプレートの設定で置き換える](./decisions/template.md#init-が置いた設定の雛形のままなら-bootstrap-がテンプレートの設定で置き換える)）。節の一覧は
  点検（T02・T09）と init が同じ 1 か所（`crates/agents-harness/src/config/defaults.rs`）から読む。2 つが同じ一覧を読むことと、コメントの値が既定値と同じことは
  `crates/agents-harness/tests/lib_config.rs` と `crates/agents-harness/tests/agents_init.rs` が見る。
- 役割文は写す。配置（`.agents/harness/tmuxp.yaml`）がファイルのパスで読み、起動係（`harness start`）が役割文の
  有無で古い clone を見分けるのにも使う（→ [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)・
  [docs/decisions/delivery.md / 役割文はハーネスの置き場の下に届ける](./decisions/delivery.md#役割文はハーネスの置き場の下に届ける)）。

- 決定 — guard-cases の固有の判定表はデータの形（TOML）にする。
  - 置き場は `.config/agent-harness-cases.toml`（派生リポジトリの持ち物の seed。sync は上書きしない）。表は `[[config]]`
    （Claude の経路）・`[[codex]]`（`agent=codex`）・`[[owner]]`（持ち主の印の行）の 3 つ。
    config と codex の行は `expect`（allow・ask・deny）と `command`、owner の行は `expect`・`owner`（true・false・"other"）・
    `command`・`description` と省いてよい `config`（その行の仮リポジトリの設定。省けば最上位の `owner_config`）。
  - 文字列の中の `${guard.<キー>}` と `${guard.<キー>[<番号>]}` が、その clone の `[guard]` の値（既定値を含む）を引く。文字列は
    そのまま、配列は TOML の配列の書き方で埋める。文字どおりの `${` は `$${` と書く。知らないキーや範囲の外は「表の形が違う」で
    止める（1）。知らない表と行のキーも「表の形が違う」で止める（綴りの誤りが既定へ黙って落ちないため）。

# .claude/settings.json でマージするキー

- キー単位で混ぜるファイル — `.claude/settings.json` の hooks・env・autoMemoryEnabled・permissions.allow・
  permissions.deny（autoMemoryEnabled と permissions.deny を足した決定は [docs/decisions/delivery.md / autoMemoryEnabled と permissions.deny は配線で届け、seed にしない](./decisions/delivery.md#automemoryenabled-と-permissionsdeny-は配線で届けseed-にしない)、
  permissions.allow を足した決定は [docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。混ぜるキーの正本は一覧の `[[merge]]` の keys で、
  入れ子のキーは `.` でつないだパスで書く。混ぜる元は package のデータに置いた派生の形の配線
  （src/agents_harness/wiring/ の下。Codex の配線もここから届ける）。このリポジトリ自身の配線とは bootstrap の
  パスだけが違い、それ以外が一致することを判定表（`crates/agents-harness/tests/agents_sync.rs`）が見る。
  - 混ぜ方は値の形で決まる（`crates/agents-harness/src/agents/sync/merge.rs` の `merge_key()`）。hooks は項目単位で、ハーネスの項目だけを入れ替える。
    ハーネスの項目は、
    command が bootstrap か前のバージョンの bootstrap のパス（[フックの設定](#フックの設定)の名前の決定）を指すもの。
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
    11 個）で、sync が今の配線に無ければ名指しで取り下げる（[サブコマンドの実行方法](#サブコマンドの実行方法)）。
    bootstrap の改名の前のパスの規則（12 個）も、転送の sh を外した v1.3.0 から同じ形で取り下げる（`delivery::retired::RETIRED_ALLOW`）。
    どちらも、ハーネスが届けなくなったものを規則が指し続けると、後から
    そこに別のものが置かれたときに確認なしに通るため。
  - 前のパスを名指す許可の規則のうち、配線に無い形（手で足したもの）は sync が取り下げない（名指しは完全一致）。点検の
    C04-claude が evidence の `previousPathAllow` に並べて消すよう出し、欄は落とさない（Organizer の判断、2026-10-04）。
    派生リポジトリの持ち物で、点検は派生リポジトリの CI でも回るため。照合は `Bash(` の直後（`./` を除く）が前のパスで、その
    後が空白・`:`・`)` のどれかの形に限る。前のパスに拡張子が続く別のファイルの規則（以前の名前など）には当てない。
  - `.claude/settings.json` が無い clone では、sync が配線の混ぜるキーだけを持つファイルを作る。init した空の clone にも、
    これで混ぜるキーが揃う。
- 下位コマンドを通す permissions.allow の規則は、コマンドの文字列の前方一致なので、bootstrap を絶対パスで
  打った形には当たらない。bootstrap はリポジトリのルートからの相対の形で打つ（規則の形は[サブコマンドの実行方法](#サブコマンドの実行方法)）。
  - 載せるもの — 一覧の正本は src/agents_harness/wiring/claude-settings.json。最初に載せたのは、止められた操作とバージョンアップの下位コマンドと、読むだけの点検と検査（Organizer の判断、2026-09-28）。Worker の足し引きの workers は、`list` を含め、下位コマンド全体で 1 つの規則（ユーザの決定、2026-10-31）。install と sync が入れる package の
    取得元は、道具の名前で守る（[取得元の制限](#取得元の制限)）。install は
    テンプレートの seed も当てるが、フラグを持たず、記録の無い clone と CI の中とクラウドのセッションでは当てない（確認なしに通るので、seed を全部置く 1 回目と
    上書きは template を人が打つ形に残す。[seed](#seed)）。
  - 載せないもの — check と guard-cases（リポジトリの設定が名指すコマンドやコードを走らせるので、エージェントが
    設定に任意のコマンドを書いて確認なしに走らせられる。restart が `[launch]` を読み直さないのと同じ理由）・
    hook（配線からホストが起動するもので Bash からは要らない）・start・init・template・git-hooks（人が打つか
    広く書くもの）・ハーネスのリポジトリでだけ動くもの。git の操作の許可は載せない（分類器が止めた `git status`
    なども対象外）。

# 届ける文書

- 決定 — 写す。sync が docs/ のうち届けるものを、派生リポジトリの `.agents/harness/docs/` へ写す。
- 理由 — 派生リポジトリの `AGENTS.md` の目次は `.agents/harness/docs/` の下を見出しつきで指していて、
  置き場のパスを変えなければ目次を書き換えずに済む。
- 理由 — エージェントは目次のリンクを辿ってファイルを読む。リンク先がリポジトリの中の追跡ファイルなら、
  新しい clone でもクラウドでも、ネットワーク無しで読め、見出しの実在も文書の検査で見られる（→
  [docs/decisions/delivery.md / ハーネスの文書は派生リポジトリへ写して届ける](./decisions/delivery.md#ハーネスの文書は派生リポジトリへ写して届ける)・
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
  派生リポジトリの clone で開ける形へ書き換える。規則は `crates/agents-harness/src/delivery/rewrite/references.rs` の
  `rewrite()` の 1 か所に置く（→ [docs/decisions/delivery.md / 届ける .md の package 内のパスは届け先のパスに書き換える](./decisions/delivery.md#届ける-md-の-package-内のパスは届け先のパスに書き換える)）。
  - 書き換えるのは `.md` だけ。
  - 書き換えると誤った記述になる箇所は例外として書き換えない。このリポジトリ自身の置き場の説明・両方の clone を
    並べた記述・このリポジトリで測ったコマンド・このリポジトリだけの skill がこれに当たる。例外は
    （文書, 見出し）の節か（文書, 行の一部の文字列）の箇所で、一覧は `KEEP_SECTIONS` と `KEEP_SPOTS` が
    正本。判定表は、例外が文書に今も在ることと、書き換えた後に残る名指しが例外の中だけであることを見る。
    名指しを新しく足したら、書き換わる形にするか例外に足すかを決める。
- 決まり — 派生リポジトリ自身の文書の検査は、届けたファイルを対象から外す。届けた文書は module の名前と、
  例外として残したこのリポジトリのパスを名指すので、派生リポジトリの clone では照合できない。正しさはこのリポジトリの
  検査が持ち、派生リポジトリでは doctor が「導入したバージョンと同じ中身か」だけを見る。
  対象の決め方は [docs/decisions/docs-checks.md / 派生リポジトリの文書の検査は、届けたファイルを対象から外す](./decisions/docs-checks.md#派生リポジトリの文書の検査は届けたファイルを対象から外す)。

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
  （下の bootstrap の名前の決定）。
- Codex の配線（.agents/hooks.json）の中身が変わると、Codex は hook の command ごとの信頼の hash が合わず、起動時に
  review を求める。信頼し直さないと Codex では guard が動かない。sync は中身を書き換えたとき、
  「次にすること」に、codex を次に起動したら hook の review で信頼し直すことを出す。
- Codex の sandbox の中からは導入できないので、導入はセッションの頭の hook と人が行う。
- 決定 — hook の本体は全部 package の中に置き、配線はどれも bootstrap だけを名指す。クラウドの初期化も
  `hook session-start-remote` で起動する（本体は `crates/agents-harness/src/hooks/session_start_remote.rs`）。
- 決定 — bootstrap の名前は、CLI の名前（`harness`）と分けて `bootstrap` にする（`.agents/harness/bin/bootstrap`。ハーネスのリポジトリでは
  `src/agents_harness/bin/bootstrap`）（→
  [docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)・
  [docs/decisions/delivery.md / 改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）。
  - bootstrap を起動しているかは全体のパスで見る。`.git/hooks/pre-commit` がハーネス自身のものかの目印（githooks の
    `ENTRY_MARKS`。前のバージョンの pre-commit を写したものも自身のものと見なすため、前のパスの目印 `PREVIOUS_ENTRY_MARKS` も持つ）と、
    点検の C04 が配線の command を bootstrap の呼び出しと見なす条件がこれに当たる。末尾（`bin/harness`）で見ると、ユーザ
    自身の hook に当たって core.hooksPath を書き、その hook を動かなくしうる。
- 配線の JSON が読めない状態は、commit 前の検査が止める。形と理由は
  [検査の考え方 / commit 前の検査は言語を知らない](../src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない)と
  [docs/decisions/checks.md / 配線の JSON が読めない状態は commit 前に止める](./decisions/checks.md#配線の-json-が読めない状態は-commit-前に止める)。
- 決定 — guard を起動できないとき（mise が無い・固定したバージョンを入れられない）は止める（ユーザの判断、
  2026-09-26）。bootstrap が PreToolUse に deny を返し、理由に導入のコマンドを出す。通すのは 2 つだけ。
  - 導入のコマンド — bootstrap が deny の理由に出したものと同じ形の、bootstrap の `install` を起動する Bash のコマンド。
  - 先頭に `AGENT_GUARD_OK=1` を付けた Bash のコマンド（唯一の抜け道と同じ印。人に確認して許可が出たときだけ使う）。
    この deny は [hook は止める側と止めない側に分ける / 唯一の抜け道](../src/agents_harness/docs/hooks.md#唯一の抜け道)に
    例外として書いてある。
  - それ以外は、Bash も、guard の配線が受ける Write と Edit も止まる。止めない hook は 1 行出して通す。
- 理由 — 方針「設定を消せば規則が緩む形にしない」と同じ側に倒す（→
  [設定を埋める / 設定は 1 ファイル](../src/agents_harness/docs/configuration.md#設定は-1-ファイル)）。設定が無い・壊れている
  ときも guard は既定値で動き続け、汎用の規則は効いている。起動できないときに通す形にすると、固定したバージョンを
  消すか壊すだけで止める規則が 1 つも当たらなくなり、同じ方針が崩れる。
  代償と判定表の考え方は
  [docs/decisions/hooks.md / guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す](./decisions/hooks.md#guard-を起動できないときは-bootstrap-が-deny-を返し導入のコマンドだけを通す)。
- guard の deny の文面と SessionStart の案内には、導入のコマンドを単独で打つことを添える（→
  [docs/decisions/guard.md / deny の文面は導入のコマンドを単独で打つよう案内する](./decisions/guard.md#deny-の文面は導入のコマンドを単独で打つよう案内する)）。
- 決定 — 新しい clone の core.hooksPath を向ける SessionStart の hook は `session-start-tools` にする（Organizer の
  判断、2026-10-04。v1.2.0 から）。v1.1.0 までは `session-start` が向けていた。
  - 判定は crates/agents-harness/src/githooks.rs の 1 か所。`session-start-tools` の最初、自動のバージョンアップより前で向け、
    `session-start` は向けない（→ [docs/decisions/hooks.md / core.hooksPath は導入後の session-start-tools が書く](./decisions/hooks.md#corehookspath-は導入後の-session-start-tools-が書く)）。
- 決定 — セッションの途中で導入が通った clone では、bootstrap の `install` を harness の `install` に渡し、`install` が
  core.hooksPath を向ける（Organizer の判断、2026-10-04。v1.2.0 から）。
  - harness の `install` は、入っていることを確認した後で、`session-start-tools` と同じ判定（crates/agents-harness/src/githooks.rs の `ensure`）で向け、向けたら
    1 行出す。向けないときは黙る（理由と手順は C12 が出す）（→
    [docs/decisions/sync.md / bootstrap の install も harness へ渡す](./decisions/sync.md#bootstrap-の-install-も-harness-へ渡す)）。ハーネスのリポジトリは
    [docs/development.md / 開発用のビルドと bootstrap](./development.md#開発用のビルドと-bootstrap)。
- check の hook モード — 派生リポジトリなら pre-commit、ハーネスのリポジトリなら `--harness` を選ぶ。
  派生リポジトリかどうかは、バージョンの固定ファイル（.agents/harness/harness-pin.toml）の有無で見分ける。
  バージョンの固定ファイルで見分けないと、派生リポジトリの commit で、git の hook がその clone に無い判定表を回して落ちる。

# seed

テンプレートの seed（派生リポジトリが初回に受け取り、そのあと自分で育てるもの）の正本は、`src/agents_harness/template/` に
同梱した中身で、各ファイルは派生リポジトリでのパスに `.seed` を付けた名前で置く。seed の訳は
`src/agents_harness/locales/<言語>/template/` の下に同じ名前で置く（→ [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。単位と、言語ごとにパスごとの過去のバージョンの blob の名前は
`src/agents_harness/harness-template.toml` が持つ（考え方は
[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)・
[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)）。

単位ごとに当てる形は `template -h`（→ [docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）、`install` が当てる条件は
`install -h`（→ [docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。

seed の輸出元だったテンプレートのリポジトリ（この文書では「輸出元のリポジトリ」と書く）は archive され、今は使わない。

- 当てる言語は、対象の clone の設定の `[language] repository` で決まる（訳の在る seed は訳を、無い seed は原文を当てる）。
- seed の目次（AGENTS.md）は、届ける文書の見出しを網羅する（→ [docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)）。
- Node の lint と整形の設定の単位と、function-extraction の skill の単位は、当てる条件 node（言語ガードの判定）を持つ。Node の無い
  clone にはこれらを置かず、後で package.json を置いてテンプレートを当てると置かれる。
- 派生リポジトリ側の記録（当てた単位・断った単位・当てた時の blob の名前）は .config/agent-harness-template.toml に置く。
  書く経路は `template apply` と `install`。
- 新しいリポジトリにも既存のリポジトリにも `harness init` を打ち、同梱した seed も同じ実行の中で当たる（手順は
  [docs/install.md / 新しく作る](./install.md#新しく作る)・[docs/install.md / 既存のリポジトリに当てる](./install.md#既存のリポジトリに当てる)）。
- seed の更新は、記録の在る clone では `harness install` が当て、`harness template apply` でも受け取れる。記録の無い clone の
  扱いは [docs/upgrade.md / seed の更新を受け取る](./upgrade.md#seed-の更新を受け取る)。セッション開始時の自動のバージョンアップでは当てない。
- `install` は上書きのフラグを持たない。install は届ける permissions.allow の規則で確認なしに
  通り、規則は前方一致なので、install にフラグを足すとそのフラグも確認なしに通るため。
- `install` は、CI の中・クラウドのセッション・記録の無い clone では seed を書かない（条件と出力は `install -h`、理由は上の
  install の記録）。
- `template apply` と `install` は、単位ごとに順に当て、単位ごとに結果を出す。手を入れていない古い seed は今のバージョンで上書きし、
  手を入れた seed には 3 方向マージを当て、当てられなければ書かずに飛ばす。
- 記録のファイルの値は、そのファイルが取り込んだテンプレートのバージョンの blob の名前で、マージの結果の blob の名前は書かない。
  書くと、次の回に手元がそれと同じことを「古いだけ」と読み、派生リポジトリが入れた変更ごと上書きするため。
- 上書きのフラグ（`--overwrite <単位>`）は template apply だけが持つ（Organizer の判断、2026-10-04）。派生リポジトリの変更を
  消すので、届ける permissions.allow の規則で確認なしに通る形に置かない。届ける規則は `install` などを前方一致で通すが、
  `template` を通す規則は無い。

# バージョンアップ

- `sync --to Z` — Z が入っていなければ `mise install github:Vaduz/agents-harness@Z` で入れてから conf.d を Z に書き、Z の
  置き場の実行ファイルがいま起動している実行ファイルと違えば、その sync（`<置き場>/harness sync`）に渡し直す（Z の
  ファイルを Z のコードで届けるため）。同じかどうかは、バージョンの文字列ではなく、いま起動している実行ファイルと置き場の
  実行ファイルで比べる（`pin::exe::runs_from`）。入れられなければ何も書かない。入っているかは `mise where` の置き場の実行ファイルで見て、
  入っていれば `mise install` を呼ばない（github backend は、v の付いた固定に対して、入っていても取得に行くため。
  [バージョンの固定](#バージョンの固定)）。init も、固定したバージョンの置き場が違えば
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

- 派生リポジトリでバージョンアップした後は、Organizer が Worker 全員の再起動を確認する（→
  [複数エージェントで回す / 判断の落とし穴](../src/agents_harness/docs/multi-agent.md#判断の落とし穴)）。

- `--to` を付けない sync（`--check` を含む）は、いま起動しているバージョンが固定したバージョン（conf.d）と違えば、何も書かずに 2 で止める
  （形は Organizer の判断、2026-10-04。置き場の実行ファイルがいま起動しているバージョンを名乗るときは通す。→
  [docs/decisions/sync.md / 素の sync は固定したバージョンと違う実行ファイルでは何も書かず止める](./decisions/sync.md#素の-sync-は固定したバージョンと違う実行ファイルでは何も書かず止める)）。固定より新しい実行ファイル（ユーザの環境の harness や開発中の build）を
  派生の clone で直に打つと、固定は古いまま届けるファイルだけがそのバージョンの中身になり、固定したバージョンの bootstrap 越しの sync --check が
  差を出すため。

- 決定 — init・`sync --to`・install は、入っていれば mise install を呼ばない（[docs/decisions/sync.md / mise に置き場が在るときは mise install を呼ばない](./decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない)）。入っているかは、`mise where` が
  置き場を返し、その直下の harness を起動できるかで見る。github backend では、v の付いた固定に対して、入っている置き場（v を外した
  名前）が在っても mise install が取得に行き、ネットワークの無いマシンでは 1 で終わる（実測、mise 2026.8.10）。入っていない
  バージョンの `mise where` は、ネットワークの無い閉じた mise でもすぐ理由つきで 1 を返す（実測、lib_pin の組で全体 0.22 秒）。
- 決定 — 固定したバージョンの置き場は、`mise where` の置き場の harness の実在と、その `version` の答えで見る。守り B
  （`mise bin-paths` で harness を持つ道具が 1 つだけか）は、名前を harness にして続ける。
