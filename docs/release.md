# Release の手順

ハーネス（このリポジトリ agents-harness）のバージョンを決めてから、公開した Release を確認するまでの手順と、不具合があったときの扱い。
ハーネスの開発のそのほかの手順は [docs/development.md / ハーネスの開発](./development.md#ハーネスの開発) にある。

# バージョンと tag

バージョンには `v<メジャー>.<マイナー>.<パッチ>` の名前を注釈付きの tag で付け、tag が package のバージョンになる。
どの commit にどの名前を付けるかの決まりは
[同梱物の置き場 / ハーネスの持ち物と派生リポジトリの持ち物](../src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物)
にある。tag はリリースする commit に打つ（派生リポジトリが受け取るのは tag を打ったバージョンだけのため）。

名前には semver の prerelease を付けてよい（`v1.0.0-rc.1` など。→ [docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。
そのときもバージョンは名前に揃える決まりで、新しさは semver の順で比べ、数の並びが同じなら prerelease の無いほうが新しい。ただし、公開の前の資産と導入の
確認に、prerelease のバージョンの commit を作る rc の tag は使わない。`Cargo.toml` のバージョンが prerelease の commit は、commit 前の検査を通らない（→ [docs/decisions/release.md / 公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](./decisions/release.md#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。

# tag の前のチェック

派生リポジトリはバージョンを mise の設定の 1 行に固定する
（[docs/distribution.md / バージョンの固定](./distribution.md#バージョンの固定)）。tag を打つ前に、このリポジトリで
次を実行し、全部が合っていることを確認してから打つ。

```bash
src/agents_harness/bin/bootstrap release-check v<メジャー>.<マイナー>.<パッチ>
```

名前の形、`crates/agents-harness/Cargo.toml` のバージョンがその名前と同じこと、その tag が手元にも origin にもまだ無いこと、
既存の tag より新しいバージョンであること、作業ツリーが clean で HEAD が origin の main に在ることを確認し、合わないものが
あれば理由を出して終了コード 1 で終わる。tag は打たない。

tag を打つ前には、次の 2 つも行う。`check-derived` を実行すること（[docs/development.md / 派生リポジトリの形での確認](./development.md#派生リポジトリの形での確認)）と、届ける workflow の action の SHA を確認すること（[docs/development.md / workflow の action の SHA を上げる](./development.md#workflow-の-action-の-sha-を上げる)）である。

`release-check` の後、tag を打つ前に、実運用の clone の並びと実物の記録で確認する段を回す。判定表が通っていても、実運用の形では動かない
不具合が公開の後に見つかっている（→
[docs/decisions/release.md / tag を打つ前に、実運用の clone の並びと実物の記録で新しい機能を動かす](./decisions/release.md#tag-を打つ前に実運用の-clone-の並びと実物の記録で新しい機能を動かす)）。
別の環境で試験を回す CI は無い（→ [docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)）ので、この段が公開の前の最後の実機の確認になる。
Organizer が、実運用の Organizer の clone で、tag を打つ commit から作った開発用の build（`cargo build` の `target/debug/harness`）を使って次を打つ。
打つのは書かない形（`--check`・`--once`・`list`・`-h`、読むだけの下位コマンド）だけで、担当の記録・メッセージ・設定は書き換えない。

1. `harness doctor` の T18 に注が無いこと（Claude Code と Codex が最後に書いた記録の形を、ハーネスの読み手が読めているか。
   [docs/decisions/doctor.md / T18 はホストの記録の形を読めなくなったことを注つきの pass で知らせる](./decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる)）。
   注があれば、読み手を直し、同じ commit で表の測ったバージョンと行の種類を更新してから打つ。
2. 前の tag から変わった下位コマンドを、書かない形で 1 回ずつ打つ。変わったものは `git diff <前の tag>..HEAD --stat -- crates/agents-harness/src docs/commands.md` で挙げる。
3. 実物の記録を読む機能（`recall`・`stats`・`watch`・`sessions` など）が変わっているときは、このマシンの実物の Claude と Codex の記録に当て、読めた数が 0 でないことを見る
   （例: `recall import --check` の記録を見た数とセッションの数、`stats` の集計、`watch --once` の台帳）。
4. 役割の判定が絡む下位コマンド（`tasks`・`message` など）は、Organizer の clone に加えて、Worker の clone からも 1 回打つ（例: Worker の clone で `tasks brief`、Organizer の clone で `tasks list`）。
5. clone の並びや `origin` の読み方が変わったときは、このマシンの派生リポジトリの並び（`origin` の書き方が混ざる・clone が多いもの）を読むだけで確認する
   （例: `recall import --check --json` の `clones`、`tasks list`）。派生リポジトリの clone と置き場には何も書かない。
   派生リポジトリが固定したバージョンが開発用の build と違うと、実行が bootstrap へ引き継がれ、新しい下位コマンドを知らない版が答える。
   開発用の build のまま答えさせるには、印の環境変数を付けて、開発用の build を絶対パスで打つ（`AGENTS_HARNESS_PINNED=1 <ハーネスの clone>/target/debug/harness tasks list`。
   印が付いた起動は引き継がれない）。
   Worker の clone からも同じ形で打てる。

打ったコマンドと結果は、リリースの Issue かコメントに残す。合わない結果があれば、tag は打たない。

保守の branch から打つ tag は、main ではなくその branch の clone で `release-check <tag> --branch <branch>` と回す。HEAD が origin のその branch に在ることを見て、新しさは同じ
`v<メジャー>.<マイナー>` の系列の tag とだけ比べる（→ [docs/decisions/release.md / リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない](./decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない)）。

# テスト用の Release

公開の前に資産と導入を確認するときは、試験用の Release を使う。Organizer の手順は次のとおり。`<probe>` は `probe-<Issue 番号>-<連番>`（`probe-762-1` など。`v` で始めない。1 度公開した名前は、消した後も使わず、連番を進める）、
`<sha>` は確認する commit（main の先頭）、`<repo>` は上の `gh repo view` の答え。バージョンの数字は進めず、`Cargo.toml` は今の版のままにする。

1. 確認する commit の clean な clone で、tag を打たずに資産を作る。名前の照合も tag の照合もしない（バージョンの答えは今の版のまま）。

```bash
src/agents_harness/bin/bootstrap release-assets <probe> --no-tag
```

2. prerelease の印を付けた Release を作り、3 つの tar.gz を付ける。`--target <sha>` で、Release を作るときに GitHub が tag をその commit に作る（手元で `git tag` は打たない）。
   Latest にしない。資産を付けた `gh release create` は、draft を作って資産を上げてから公開する（gh 2.103.0 のソース）。

```bash
gh release create <probe> --target <sha> --prerelease --latest=false --title <probe> --notes '' \
  target/release-assets/<probe>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-apple-darwin.tar.gz
```

3. 資産の digest を `.sha256` と照らす。公開する版の手順 5 は draft の Release を `.draft` で選ぶので、draft でない試験用の Release には使えない
   （`id` が空になる）。`.draft` の条件を外し、tag の名前だけで選ぶ。draft でない Release の資産には `.digest` が付く。1 つでも「不一致」が出たら、次へ進まない。
   この時点で Release は公開済みなので、資産は直せない。原因を直して、次の連番の名前で 1 からやり直す。

```bash
dir=target/release-assets/<probe>
id="$(gh api --paginate "repos/<repo>/releases" --jq '.[] | select(.tag_name == "<probe>") | .id')"
gh api "repos/<repo>/releases/$id/assets" --jq '.[] | "\(.name) \(.digest // "")"' |
  while read -r name digest; do
    want="$(cut -d' ' -f1 "$dir/$name.sha256")"
    if [ "${digest#sha256:}" = "$want" ]; then echo "一致: $name"; else echo "不一致: $name .sha256 $want・Release $digest" >&2; fi
  done
```

4. mise の置き場を `tmp/` の下に閉じて（`MISE_DATA_DIR`・`MISE_CACHE_DIR`・`MISE_STATE_DIR`・`MISE_CONFIG_DIR`）、tag を明示して入れる。入れた実行ファイルの
   起動（`--version` が今の版を答える）と、選ばれた資産の名前と、`GitHub artifact attestations verified` の行を見る。
   Release の attestation は、公開する版の手順 7 のコマンドを、`<tag>` を `<probe>` に読み替えて打って確認する。

```bash
mise install -v github:<repo>@<probe>
```

5. 確認した後に、Release と tag を消し、消えたことを確認する。消した名前は次の試験に使わない。

```bash
gh release delete <probe> --yes --cleanup-tag
gh release view <probe>
git ls-remote --tags origin '<probe>*'
```

見ること・見ないことは、Release の公開の手順と同じ（固定を書き換えて上げる経路は、prerelease では動かせないので、公開した直後に scratch の clone で 1 回たどる）。
結果は、リリースの Issue のコメントに残す。

# 公開する

このリポジトリは immutable releases を有効にしているので、公開した Release は、試験用のものも含めて、tag を動かせず、資産を差し替えも削除もできない。Release は消せて、tag もその後で消せるが、同じ tag の名前は二度と使えない（→ [docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。

tag を打つときは、同じ名前の GitHub Release も作る。Release に付ける資産（実行ファイルを束ねた Linux・macOS の
tar.gz。macOS は aarch64 だけで、x86_64 の macOS（Intel の Mac）の資産は付けない。→ [docs/decisions/release.md / Release の資産から x86_64 の macOS（Intel の Mac）向けを外す](./decisions/release.md#release-の資産から-x86_64-の-macosintel-の-mac向けを外す)）は、
Organizer が手元で作って付ける。GitHub Actions は資産を作らず、Release も作らない（→ [docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
Organizer の手順は次のとおり。以降の `<tag>` は `v<メジャー>.<マイナー>.<パッチ>`、`<repo>` は `gh repo view --json nameWithOwner --jq .nameWithOwner` の答え。

1. バージョンの数字を進める commit（`crates/agents-harness/Cargo.toml` と `Cargo.lock` の version、docs/install.md と docs/en/install.md のインストール例）を作って push する。インストール例を直したら `translations` を打ち、
   `docs/en/sections.toml` の差分も同じ commit に入れる。

リリース時には [docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)のインストール例も（英語の
docs/en/install.md も同じ）、リリースするバージョンの指定に更新する。バージョンを明示すれば、公開から minimum_release_age（既定 24 時間）の間も
インストールできる。バージョンを省いた最新の解決と自動更新は、この待機期間に従う
（[docs/distribution.md / バージョンアップ](./distribution.md#バージョンアップ)）。

2. `release-check` を回し、注釈付きの tag を打って push する。

```bash
src/agents_harness/bin/bootstrap release-check <tag>
git tag -a <tag> -m <tag>
git push origin <tag>
```

3. tag の commit を checkout した clean な clone で、3 つの資産を作る。

```bash
src/agents_harness/bin/bootstrap release-assets <tag>
```

4. draft の Release を作り、3 つの tar.gz を付ける（`.sha256` は付けない）。公開した後は tag と資産を変えられないので、直せるものは全部 draft の間に確認する。
   導入の確認は公開の後にしかできないので、資産の形・target・導入の経路を変えたバージョンは、先に上の試験用の Release で確認する。名前に prerelease の識別子が付く tag（`v1.0.0-rc.1` など）には `--prerelease` を付けて
   Latest にしない。付かない名前には付けない。同じ tag の draft が在れば先に `gh release delete <tag> --yes`（`--cleanup-tag` は付けない。tag を消さない）で消す。公開済みの Release が在れば、何も触らずに止める。
   公開したことのある tag の名前は、Release を消した後も使えない。

```bash
gh release create <tag> --verify-tag --draft --title <tag> --notes '' \
  target/release-assets/<tag>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-apple-darwin.tar.gz
```

5. upload した資産を、GitHub の API が持つ digest と `.sha256` で照らす。draft の資産に digest が付かないときは、API から資産のバイト列を読み戻して
   sha256 を求める。1 つでも「不一致」が出たら公開しない。

```bash
dir=target/release-assets/<tag>
id="$(gh api --paginate "repos/<repo>/releases" --jq '.[] | select(.tag_name == "<tag>" and .draft) | .id')"
gh api "repos/<repo>/releases/$id/assets" --jq '.[] | "\(.name) \(.id) \(.digest // "")"' |
  while read -r name asset_id digest; do
    want="$(cut -d' ' -f1 "$dir/$name.sha256")"
    got="${digest#sha256:}"
    [ -n "$got" ] || got="$(gh api -H 'Accept: application/octet-stream' "repos/<repo>/releases/assets/$asset_id" | sha256sum | cut -d' ' -f1)"
    if [ "$got" = "$want" ]; then echo "一致: $name"; else echo "不一致: $name .sha256 $want・Release $got" >&2; fi
  done
```

公開の前に不具合が見つかったときは、[不具合があったとき](#不具合があったとき)のとおりにする。

6. draft の Release に notes を付けて公開する。notes は英語で書く（設定 `[language] github`）。「After upgrading」を書き、次のコマンドが集める、前の tag からの
   commit の本文の節を入れる。バージョンアップの前にすることがあるときは、「Before upgrading」にも書く。公開すると、リポジトリが公開になっていれば smoke-macos.yml が起動する（4 の途中の draft の作成と編集では起動しない）。

```bash
git log --reverse --format='=== %s%n%b' <前の tag>..<tag> |
  awk '/^=== / { title = $0; on = 0; next }
       /^Fix #|^Co-Authored-By:|^Claude-Session:|^🤖/ { on = 0 }
       /^## / { on = ($0 == "## After upgrading"); if (on) print title; next }
       on'
```

```bash
gh release edit <tag> --draft=false --latest --notes-file <notes のファイル>
```

7. 公開した Release の attestation と、導入を確認する。まず、Release の attestation を確認し、手順 3 で作った 3 つの資産がその Release の
   資産と同じであることを照らす。`gh release verify` が終了コード 0 で終わり、「不一致」が 1 つも出ないことを見る（`gh release verify-asset` は資産の中身が違うと、
   `gh release verify` は attestation の無い Release だと、終了コード 1 で終わる）。

```bash
gh release verify <tag> -R <repo>
for f in target/release-assets/<tag>/*.tar.gz; do gh release verify-asset <tag> "$f" -R <repo> || echo "不一致: $f" >&2; done
```

次に、Linux と macOS のマシンで、mise で入れて、バージョンの答えを確認する。

```bash
mise install -v github:Vaduz/agents-harness@<tag>
```

出力に `GitHub artifact attestations verified` が在り、入れた実行ファイルの `harness version` の答えが `<tag>` から v を除いたバージョンになることを見る。

公開の後に不具合が見つかったときは、[不具合があったとき](#不具合があったとき)のとおりにする。

名前に prerelease の識別子が付く tag（`v1.0.0-rc.1` など）の Release は、4 で `--prerelease` を付けて作る。公開するときは 6 の `--latest` を付けず、
`--prerelease` のまま公開して Latest にしない。付かない名前の tag（`v1.0.0` など）の Release には prerelease の印を付けない
（→ [docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。prerelease のバージョンは、tag を明示すれば
導入できる（`mise install github:Vaduz/agents-harness@<tag>`）が、固定には使えない（`sync --to`・init が拒む。→ [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。

公開した Release には、GitHub が release attestation を付ける（手順に付ける工程は無い）。immutable releases を有効にする前に公開した Release（v2.56.0 まで）には無い。
build provenance（資産を作った workflow を示す attestation）は付けない。

# 不具合があったとき

公開の前に不具合が見つかったとき、upload した資産だけが原因なら、draft を消して同じ tag のまま[公開する](#公開する)の 4 からやり直す（公開していないので、tag の名前は使える）。
tag の commit か build に原因があるなら、直して新しいバージョンを[公開する](#公開する)の 1 から出す。打って push した tag は消さず、動かさない。

公開の後に不具合が見つかったとき（[公開する](#公開する)の手順 7 の失敗と、公開で起動する smoke-macos.yml の失敗を含む）は、次のとおりにする。

- 原因が一時的なもの（GitHub の API の失敗、runner の失敗）なら、手順 7 だけをやり直す。smoke-macos.yml は手動起動（workflow_dispatch）で同じ tag を渡す。
- 資産か tag の commit に原因があるなら、公開した Release の tag と資産は直さない。原因を直して、パッチ番号を進めた新しいバージョンを[公開する](#公開する)の手順 1 から公開する。
  不具合の在る Release は、notes に不具合と代わりのバージョンを書く（`gh release edit <tag> --notes-file <file>`。title と notes は公開の後も直せる）。
- 不具合の在る Release は、消さないのが既定。消すとそのバージョンを固定したリポジトリが導入できなくなり、同じ tag の名前は使えないので、消すときは先にユーザに確認する。

# 公開の後

8. Organizer のマシンの、マシン全体の mise の設定がハーネスのバージョンを固定しているなら、[公開する](#公開する)の 7 が通った後に、その固定を公開したバージョンに書き換える。
   ユーザに聞き直さない（→ [docs/decisions/release.md / Organizer のマシンの固定は公開の後にユーザに聞き直さずに書き換える](./decisions/release.md#organizer-のマシンの固定は公開の後にユーザに聞き直さずに書き換える)）。prerelease の tag では書き換えない。派生リポジトリの固定は、そのリポジトリの Organizer が変える。
   こちらの Organizer は、公開したことをその Organizer に知らせる。

   リリースした版の実行ファイルを、ハーネスのリポジトリの中でそのまま動かすとき（Organizer が、公開した版の dashboard を `harness watch` で動かす場合など）は、
   印の環境変数を付けて打つ: `AGENTS_HARNESS_PINNED=1 harness watch`。ハーネスのリポジトリでは、名前で打った `harness` は、動いている実行ファイルが
   その clone の `target/` の下の build でなければ、`src/agents_harness/bin/bootstrap` へ引き継がれ、開発用の build で動く。印が付いた起動は引き継がれず、
   名前で引いた実行ファイルのまま動く（→ [docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)）。
   印は `harness` が自分の環境から外すので、起動した dashboard が開くセッションと子のプロセスには届かない。

# Release のアセットをビルドする

Release の資産（Linux と macOS の arch 別の実行ファイル）は、cargo-zigbuild で作る。build から tar.gz までは開発用の下位コマンド
`release-assets` が行い、Organizer が手元で回す（[公開する](#公開する)）。
1 つの target だけを手で build するときは次の形。

```bash
mise exec -- cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.17
mise exec -- cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.17
```

Linux の資産は glibc への動的リンクで、`.2.17` が、zig が link する glibc のバージョン（glibc 2.17 以上の Linux で動く。release-assets は、できた実行ファイルが
それより新しいバージョンを要らないことも確認する）。cargo の出力は `target/<arch>-unknown-linux-gnu/release/harness` に出て、`.2.17` は付かない
（→ [docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。

cargo-zigbuild の build は、zig の linker が出す `warning: linker stderr: ignoring deprecated linker optimization setting '1'` を
cargo の警告として出す。警告が出ても build は
終了コード 0 で終わり、release-assets は止まらない（→ [docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。

release-assets は、作業ツリーが clean で、手元の tag の commit が HEAD と同じで、build の道具（zig と cargo-zigbuild。
`.config/mise/conf.d/rust-dev.toml` を `mise install` で入れる）を起動できることを確認してから、対象の target を
`mise exec -- cargo zigbuild --release --locked` で build する。`--target <target>` を付けると、指定した target だけ作る
（複数回指定できる。手順では絞らずに呼ぶ）。tar.gz（直下に harness（0755）と、LICENSE・THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html（0644）。aarch64 の Linux だけは GLIBC-START-SOURCE.txt（0644）も。所有者 0/0・時刻は tag の
commit の時刻）と、sha256sum の形の `.sha256` を、clone の target の下の release-assets/（tag の名前）/ に書く。
同じ実行ファイル・表示・commit の時刻・gzip から同じバイト列になる（→ [docs/decisions/release.md / Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする](./decisions/release.md#release-の資産はbuild-の置き場cargo-の置き場macos-の-uuid-に依らず同じバイト列にする)）。`.sha256` は Release に付けず、upload の後に GitHub の API の資産の digest と
照らす。書いた後に中身と、このマシンの OS と arch の tar.gz を展開した harness の `--version` を確認し（このマシンの target を `--target` で
外したときは起動しない）。`malloc` の取り先も確認する（→ [docs/decisions/release.md / Release の資産に入る malloc を、作るたびに確認する](./decisions/release.md#release-の資産に入る-malloc-を作るたびに確認する)）。合わなければ書いた資産を消して終了コード 1 で終わる。tag を打たずに確認するときは
`release-assets <名前> --no-tag` で、HEAD から作り、バージョンは照らさない。tag も Release も作らない。設計は下のとおり。

第三者のライセンスの表示は、`crates/agents-harness/src/devtools/release_assets/licenses.toml` の一覧から作る。依存を足す・外す・バージョンを変えるか、
rust か zig の固定を変えると、単体テスト（`check --harness`）と `release-assets` の build の前の確認が落ちる。落ちた行のとおりに一覧を直す。crate がライセンスのファイルを持たないときは、
上流の文を `release_assets/license_texts/` に置き、`texts` と、取った URL と commit を `source` に書く（→ [docs/decisions/release.md / Release の資産に第三者のライセンスの表示を入れる](./decisions/release.md#release-の資産に第三者のライセンスの表示を入れる)）。

- 決定 — 資産は「harness-（target の名前）.tar.gz」（直下に harness と、LICENSE・THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html。aarch64 の Linux は GLIBC-START-SOURCE.txt も。所有者 0/0。[docs/decisions/release.md / Release の資産に第三者のライセンスの表示を入れる](./decisions/release.md#release-の資産に第三者のライセンスの表示を入れる)）。Linux は glibc への動的リンク
  （x86_64・aarch64 の gnu。`GLIBC_VERSION` が固定したバージョン以上の glibc で動く。名前に glibc のバージョンは入れない）、macOS は apple-darwin を arch 別に作る。
  対象と glibc のバージョンは release-assets の TARGETS と GLIBC_VERSION が正本。musl の資産は置かない。glibc のバージョンを固定する理由と、
  失うもの（静的リンク・glibc の無い Linux・固定したバージョンより古い glibc）は、[docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)。
  universal2 は置かない（mise は arch ごとに選ぶ）。
- 決定 — release-check は Cargo.toml の version と tag の照合を行う。
- 決定 — release-check は semver の prerelease を付けた名前（`v1.0.0-rc.1`）を受ける。rc の tag でもバージョンは
  tag に揃え（Cargo.toml は 1.0.0-rc.1）、rc の build の `harness --version` が後の v1.0.0 の build と見分けられるようにする。
  既存の tag より新しいかは semver の順で比べ、数の並びが同じなら prerelease の無いほうが新しい。
- 手順 — バージョンの数字を進める（Cargo.toml）→ release-check → tag を打って push → Organizer が tag の commit の clean な clone で
  `release-assets <tag>` を回し（build と tar.gz と .sha256。下の決定）、3 つの tar.gz を draft の Release に付けて API の digest を
  .sha256 と照らす → notes を付けて公開する（`gh release edit <tag> --draft=false --notes-file <file>`。名前に prerelease の識別子が付く
  tag は prerelease のまま Latest にしない。付かない名前の tag は `--latest`）→ Linux と macOS のマシンで
  `mise install github:Vaduz/agents-harness@<tag>` と `version` を確認する。公開した後は tag と資産を変えられず、直すときは新しいバージョンを出す
  （release attestation の確認を含め、コマンドは docs/release.md の「公開する」にある）。
- 決定 — Release の資産の build と Release の作成は、GitHub Actions で行わない。Release の公開で起動する workflow
  （`.github/workflows/smoke-macos.yml`）は、公開した後のリポジトリでだけ、macos-15 で aarch64-apple-darwin の資産を展開して
  `version` と `doctor --json` を確認する。[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)。
- 決定 — 資産は開発用の下位コマンド `release-assets <tag>`（devtools。[docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）で作る。build の前に作業ツリーが
  clean で、手元の tag の commit が HEAD と同じで、build の道具（zig と cargo-zigbuild。.config/mise/conf.d/rust-dev.toml）を
  起動できることを見る。対象の target を `mise exec -- cargo zigbuild --release --locked` で build し、すべて build できてから、
  clone の target の下の release-assets/（tag の名前）/ に、tar.gz と、sha256sum の形の .sha256（Release には付けない手元の記録）を書く。
  ustar は Rust で書き、`gzip -n -9` で圧縮する（Rust の依存を足さず、GNU tar に依存しない）。書いた後に ustar の見出しを読んで、harness（0755）と表示のファイル（0644。aarch64 の Linux は 4 つ、ほかは 3 つ）だけ・所有者 0/0・
  時刻・中身を確認し、このマシンの OS と arch の tar.gz を展開した harness の `--version` を tag のバージョンと照らす。合わなければ書いた資産を消す。
  tag を打たずに確認するときは `release-assets <名前> --no-tag`（HEAD から作り、バージョンは照らさない）。tag が無いときに HEAD へ黙って
  切り替えない。手順の詳細は [docs/release.md / 公開する](#公開する)。
- 決定 — 公開の前の資産と導入の確認は、rc の tag でなく、バージョンを変えない試験用の Release で行う
  （→ [docs/decisions/release.md / 公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](./decisions/release.md#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。

# glibc のコンポーネントを測り直す

Linux の実行ファイルに入る glibc の部品を測り直す。zig をバージョンアップする、Rust をバージョンアップする（`[glibc]` の照合は zig のソースを読むもので、
toolchain が何を link するかは見ない）、glibc の下限を変える、または `release-assets` が `[glibc]` の違いで落ちたときに、
clone のルートで次を打ち、入る部品の一覧を出す（→ [docs/decisions/release.md / aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](./decisions/release.md#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)）。

```bash
dir=$PWD/tmp/<作業のディレクトリ>
mkdir -p "$dir"
for target in x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu; do
  CARGO_ENCODED_RUSTFLAGS='-Clink-arg=-Wl,--print-map' mise exec -- \
    cargo zigbuild --release --locked -p agents-harness --target "$target.2.17" --target-dir "$dir/target" 2> "$dir/$target.map"
  echo "== $target"
  grep -oE '(Scrt1\.o|libc_nonshared\.a\([^)]*\)|libcompiler_rt\.a\([^)]*\)|libubsan_rt\.a\([^)]*\)):\([^)]*\)' "$dir/$target.map" \
    | sed -E 's#\(/[^)]*/#(#' | grep -v '\.debug' | sort -u
done
```

出た行から、次を確認する。

- `Scrt1.o` の `.text` は `start-2.33.S`（下限が 2.34 以上なら `start.S`）、`.note.ABI-tag` は `csu/abi-note.S`。`.rodata` で始まる行が出たら、`csu/init.c` が残っている。
- `libc_nonshared.a` の行の object の名前は、zig の `lib/libc/glibc/` の同じ名前の `.c`。compiler_rt と ubsan_rt の行が出たら、その部品が入るようになっている。
- 入るファイルの先頭のライセンスの文を読み、"unlimited permission to link" の文（行をまたぐ）が在るかを確認する。無いものが増えたら、表示とソースの対象を直す。

結果に合わせて決定の記録と `crates/agents-harness/src/devtools/release_assets/licenses.toml` を直す。`[glibc]` の 2 つの digest は、`release-assets <名前> --no-tag` の落ちた行が測った値を出す。

# CI

このリポジトリには、テストを実行する CI の workflow を置かない。`.github/workflows/` に在るのは、Release の資産を展開して macOS で起動を確認する
smoke-macos.yml だけで、cargo のテストは実行しない。検査は commit 前の hook（`check --harness`）が手元で実行する。
置かない理由と却下した案は
[docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)にある。
Issue を閉じる条件や tag の前の確認に、CI の結果を置かない。

`.github/dependabot.yml` は置かない。smoke-macos.yml は action を使わない（`uses` が無い）ので、更新する対象が無い。action を使う workflow を足すときは、
dependabot.yml も足す（→ [docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。

smoke-macos.yml の起動は、Release の公開（`release: published`）と、公開済みの Release の tag を渡す手動の起動（workflow_dispatch）。tag の push では起動しない。
手動の起動（`gh workflow run`）は、ユーザに確認してから行う。

- 決定 — Rust のテストは CI で回さない。このリポジトリに検査の workflow を置かず、検査は commit 前の hook が手元で回す
  （[docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)）。
  Release の資産は手元で作り、tag の push で起動する workflow は置かない。GitHub Actions に残すのは、macOS の runner で
  Release の資産を展開して起動を確認する workflow だけである（下の「Release の資産と
  Organizer の手順」。[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。macOS の資産も cargo-zigbuild で作る。macOS の開発機でも同じ release-assets を使う。
