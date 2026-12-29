# Release の手順

ハーネス（このリポジトリ agents-harness）のバージョンを決めてから、公開した Release を確認するまでの手順と、不具合があったときの扱い。
ハーネスの開発のそのほかの手順は [docs/development.md / ハーネスの開発](./development.md#ハーネスの開発) にある。

ステップは Organizer が行う。ほかの人が行うステップは、そこに書く。

次の順に進める。手順の番号は、この文書を通した番号である。

1. [バージョンと tag](#バージョンと-tag) の決まりに沿って、バージョンを決める。
2. 公開するバージョンがアセットの形・target・導入の経路を変えるときは、先に [テスト用の Release](#テスト用の-release) で確認する。
3. [公開する](#公開する) の手順 1 から 7 を行う。手順 2 の中で [tag の前のチェック](#tag-の前のチェック) を行う。その中の
   [workflow の action の SHA を確認する](#workflow-の-action-の-sha-を確認する) だけは、手順 1 の前に行う。
4. [公開の後](#公開の後) の手順 8 を行う。

どこかで不具合が見つかったら、次のステップへ進まず、[不具合があったとき](#不具合があったとき) に従う。

ユーザの確認が要るのは、次の操作である。

- Release の公開。テスト用の Release も含めて、毎回承認を得る（[ユーザの承認を得る](#ユーザの承認を得る)、
  [テスト用の Release の公開の承認を得る](#テスト用の-release-の公開の承認を得る)）。
- GitHub Actions の workflow の手動起動（`gh workflow run`）。
- 不具合のある公開済みの Release の削除（[テスト用の Release を消す](#テスト用の-release-を消す) は、確認なしで行う）。

この文書のコマンドで使う置き換えの語は次のとおり。

- `<tag>` — 公開する tag の名前（`v<メジャー>.<マイナー>.<パッチ>`）。
- `<バージョン>` — `<tag>` から `v` を除いたもの。
- `<前の tag>` — 1 つ前のバージョンの tag。`<tag>` を作る前は `git describe --tags --abbrev=0 --match 'v*' HEAD`、作った後は
  `git describe --tags --abbrev=0 --match 'v*' '<tag>^'` の出力。
- `<repo>` — `gh repo view --json nameWithOwner --jq .nameWithOwner` の出力。

# バージョンと tag

バージョンには `v<メジャー>.<マイナー>.<パッチ>` の名前を注釈付きの tag で付け、tag がパッケージのバージョンになる。
名前があると、派生リポジトリのユーザは、どのバージョンをマージしたか、何をまだマージしていないかを、SHA でなく名前で確認できる。
3 つの数字の意味は [docs/upgrade.md / バージョンアップの前に読むもの](./upgrade.md#バージョンアップの前に読むもの) にある。派生リポジトリが
受け取るのは tag を作ったバージョンだけなので、tag はリリースする commit に作る。

- tag は注釈付き（`git tag -a`）で作る。名前を参照するときは注釈付きの tag だけを数えるので、軽量の tag（手元の作業用のマーカー）は
  数えない。
- tag は、確認を終えた main の commit に作る。外部へ公開する操作なので、人が確認してから作り、`git push origin <tag>` で送る。複数の
  エージェントで作業するときは、Organizer がユーザに確認して作る。
- 作った tag は動かさず、削除しない。派生リポジトリが名前でそのバージョンを参照するためである。

## 公開した Release は直せない

このリポジトリは GitHub の immutable releases を有効にしている（→
[docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。
公開した Release には、テスト用のものも含めて、次のことが適用される。

- tag は動かせない。
- アセットは差し替えも削除もできない。
- title と notes は直せる。
- Release は消せて、tag もその後で消せる。

## 使えなくなる tag の名前

- 公開した Release の tag の名前は、Release と tag を消した後も二度と使えない。
- push したバージョンの tag は、Release を公開する前でも、消さず、動かさない。アップロードしたアセットだけが原因のやり直しでは、draft だけを
  作り直し、tag はそのまま使う（→ [公開の前の不具合](#公開の前の不具合)）。
- テスト用の Release の tag（`probe-` で始まる名前）は、確認の後に消す。消した名前は使わず、次は連番を進める。

## prerelease の名前

名前には semver の prerelease を付けてよい（`v1.0.0-rc.1` など。→
[docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。
prerelease の名前には、次の決まりが適用される。

- `Cargo.toml` のバージョンも、名前に揃える。
- 新しさは semver の順で比べる。数の並びが同じなら、prerelease の無いほうが新しい。
- 公開の前のアセットと導入の確認には使わず、[テスト用の Release](#テスト用の-release) を使う。`Cargo.toml` のバージョンが prerelease の commit は、
  commit 前のチェックを通らない（→
  [docs/decisions/release.md / 公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](./decisions/release.md#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。
- Release は `--prerelease` を付けて作り、公開するときも `--latest` を付けず、Latest にしない。
- 導入は tag を指定すればできる（`mise install github:Vaduz/agents-harness@<tag>`）。固定には使えない。`sync --to` と `init` が拒む（→
  [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。
- [手順 8](#手順-8-organizer-のマシンの固定を書き換える) では固定を書き換えない。

prerelease の識別子が付かない名前（`v1.0.0` など）の Release には、`--prerelease` を付けない。

# tag の前のチェック

[手順 2](#手順-2-tag-を作って-push-する) の中で、tag を作る commit について、次の順に行う。最初の SHA の確認だけは、手順 1 の前に行う。別の環境でテストを実行する CI は無いので
（→ [CI](#ci)）、ここが公開の前の最後の確認になる。1 つでも合わないときは、tag を作らない。
直して tag を作る commit が変わったら、[派生リポジトリの形で確認する](#派生リポジトリの形で確認する) からやり直す。

## workflow の action の SHA を確認する

配布する workflow の action の SHA を確認する（→
[docs/development.md / workflow の action の SHA を上げる](./development.md#workflow-の-action-の-sha-を上げる)）。
このチェックは [手順 1](#手順-1-バージョンの数字を進める) の前に行う。SHA を上げる commit は、手順 1 の commit より前に main に入れる。

## 派生リポジトリの形で確認する

`check-derived` を ja と en で実行し、どちらも終了コード 0 になることを確認する（→
[docs/development.md / 派生リポジトリの形での確認](./development.md#派生リポジトリの形での確認)）。

## release-check を実行する

```bash
src/agents_harness/bin/bootstrap release-check <tag>
```

全部の行が `✓` で、終了コード 0 になることを確認する。終了コード 1 のときは、`✗` の行の理由を直して、もう一度実行する。
確認する項目は `release-check -h` に書かれている。`release-check` は tag を作らない。

保守の branch から tag を作るときは、その branch の clone で `release-check <tag> --branch <branch>` を実行する（→
[docs/decisions/release.md / リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない](./decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない)）。

## 実運用の clone と実物の記録で確認する

テーブルテストが通っていても、実運用の形では動かない不具合が、公開の後に見つかっている。そのため、実運用の clone の並びと、
実物の記録で確認する（→
[docs/decisions/release.md / tag を打つ前に、実運用の clone の並びと実物の記録で新しい機能を動かす](./decisions/release.md#tag-を打つ前に実運用の-clone-の並びと実物の記録で新しい機能を動かす)）。

始める前に、次の決まりを読む。

- 実行するのは書き込まない形だけにする（`--check`・`--once`・`list`・`-h`、読むだけのサブコマンド）。担当の記録・メッセージ・設定は書き換えない。
- 派生リポジトリの clone とディレクトリには、何も書かない。
- 実運用の Organizer の clone で、tag を作る commit から開発用のビルドを作り、それを実行する。

```bash
mise exec -- cargo build
```

- 開発用のビルドを別の clone（派生リポジトリの clone、Worker の clone）で実行するときは、`AGENTS_HARNESS_PINNED=1` を付け、
  開発用のビルドを絶対パスで指定する。付けないと、その clone の bootstrap へ引き継がれ、新しいサブコマンドを持たないバージョンが答えることがある。

```bash
AGENTS_HARNESS_PINNED=1 <ハーネスの clone>/target/debug/harness tasks list
```

確認するのは次の 5 つ。

1. `target/debug/harness doctor` の T18 に注が無い（ハーネスが、Claude Code と Codex が最後に書いた記録を読めている。→
   [docs/decisions/doctor.md / T18 はホストの記録の形を読めなくなったことを注つきの pass で知らせる](./decisions/doctor.md#t18-はホストの記録の形を読めなくなったことを注つきの-pass-で知らせる)）。
   注があれば、記録を読むコードを直し、同じ commit で `crates/agents-harness/src/hostforms/core/table.rs` の測ったバージョンと行の種類を更新する。
2. 前の tag から変わったサブコマンドを、書き込まない形で 1 回ずつ実行する。変わったものは
   `git diff <前の tag>..HEAD --stat -- crates/agents-harness/src docs/commands.md` で挙げる。
3. 実物の記録を読む機能（`recall`・`stats`・`watch`・`sessions` など）が変わっているときは、このマシンの実物の Claude と Codex の記録を読ませ、
   読めた数が 0 でないことを確認する（例: `recall import --check` が出す記録とセッションの数、`stats` の集計、`watch --once` のセッションの一覧）。
4. 役割の判定が関わるサブコマンド（`tasks`・`message` など）が変わっているときは、Organizer の clone に加えて、Worker の clone からも 1 回実行する
   （例: Worker の clone で `tasks brief`、Organizer の clone で `tasks list`）。
5. clone の並びや `origin` の読み方が変わったときは、このマシンの派生リポジトリの並び（`origin` の書き方が混ざる並び、clone が多い並び）を確認する
   （例: `recall import --check --json` の `clones`、`tasks list`）。

実行したコマンドと結果は、リリースの Issue かコメントに残す。

## ユーザの承認を得る

Release は、ユーザの承認を得てから公開する。承認は Release ごとに得る。公開になる最初の操作は tag の push なので、tag を作る前に得る。
アセットを作る操作（`release-assets`）には承認が要らない（→
[docs/decisions/release.md / Release は、テスト用の Release を含めて、ユーザの承認を得てから公開する](./decisions/release.md#release-はテスト用の-release-を含めてユーザの承認を得てから公開する)）。

# テスト用の Release

公開の前にアセットと導入を確認するときに使う。導入は Release を公開した後にしか確認できないので、アセットの形・target・導入の経路を変える
バージョンは、必ず先にこれを行う。行うのは [手順 1](#手順-1-バージョンの数字を進める) の前で、バージョンの数字は進めず、`Cargo.toml` は今のままにする。

テスト用の Release で確認できないのは、次の 2 つ。

- 公開するバージョンの数字（バージョンの commit と `release-check` の比較）。
- 固定を前のバージョンから上げる経路（→ [固定を上げる経路](#固定を上げる経路)）。

このセクションの置き換えの語は次のとおり。

- `<probe>` — `probe-<Issue 番号>-<連番>`（`probe-762-1` など）。`v` で始めない。smoke-macos.yml はこの形の名前でテスト用の Release を見分け、
  `v<バージョン>` でもこの形でもない名前は失敗させる。
- `<sha>` — 確認する commit（main の先頭）。

## テスト用のアセットを作る

`<sha>` を checkout した、変更の無い clone で実行する。

```bash
src/agents_harness/bin/bootstrap release-assets <probe> --no-tag
```

終了コード 0 で、`target/release-assets/<probe>/` に 3 つの tar.gz と `.sha256` ができる。バージョンの答えは今のバージョンのままになる。
終了コード 1 のときは、出た理由を直して、もう一度実行する。

## テスト用の Release の公開の承認を得る

テスト用の Release も公開され、tag の名前は使えなくなる。次のステップの `gh release create` を実行する前に、`<probe>` の Release を公開する
承認をユーザに得る。アセットを作る操作には承認が要らない（→
[docs/decisions/release.md / Release は、テスト用の Release を含めて、ユーザの承認を得てから公開する](./decisions/release.md#release-はテスト用の-release-を含めてユーザの承認を得てから公開する)）。

## テスト用の Release を作る

このコマンドは Release をすぐに公開するので、アセットは後から直せない。tag は、`--target` の commit に GitHub が作る。手元で `git tag` を実行しない。
アセットを付けた `gh release create` は、draft を作り、アセットをアップロードしてから公開する（gh 2.103.0 のソース）。
公開すると smoke-macos.yml が起動する。

```bash
gh release create <probe> --target <sha> --prerelease --latest=false --title <probe> --notes '' \
  target/release-assets/<probe>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<probe>/harness-aarch64-apple-darwin.tar.gz
```

Release の URL が出れば、次へ進む。失敗したときは、`gh release view <probe>` で Release ができたかを確認する。できていれば
[テスト用の Release を消す](#テスト用の-release-を消す) で消し、次の連番の名前でアセットを作るところからやり直す。

## テスト用のアセットの digest を確認する

公開済みの Release は draft でないので、[手順 5](#手順-5-draft-のアセットの-digest-を確認する) の `.draft` で選ぶコマンドは使えない（`id` が空になる）。
tag の名前だけで選ぶ。draft でない Release のアセットには `.digest` が付く。

```bash
dir=target/release-assets/<probe>
id="$(gh api --paginate "repos/<repo>/releases" --jq '.[] | select(.tag_name == "<probe>") | .id')"
gh api "repos/<repo>/releases/$id/assets" --jq '.[] | "\(.name) \(.digest // "")"' |
  while read -r name digest; do
    want="$(cut -d' ' -f1 "$dir/$name.sha256")"
    if [ "${digest#sha256:}" = "$want" ]; then echo "一致: $name"; else echo "不一致: $name .sha256 $want・Release $digest" >&2; fi
  done
```

`一致` の行が 3 つ出れば、次へ進む。3 つに足りないときと `不一致` があるときは、次へ進まない。原因を直して、次の連番の名前でアセットを作るところから
やり直す。

## テスト用の Release から導入する

mise のディレクトリを `tmp/` の下に分けて、tag を指定して導入する。

```bash
d="$PWD/tmp/<作業のディレクトリ>/mise"
export MISE_DATA_DIR="$d/data" MISE_CACHE_DIR="$d/cache" MISE_STATE_DIR="$d/state" MISE_CONFIG_DIR="$d/config"
mise install -v github:<repo>@<probe>
"$(mise where github:<repo>@<probe>)/harness" --version
```

次の 3 つを確認する。

- 出力に `GitHub artifact attestations verified` がある。
- 選ばれたアセットの名前が、このマシンの OS と arch のものである。
- `--version` の答えが、今のバージョンである。

合わないときは、原因を直して、次の連番の名前でアセットを作るところからやり直す。

Release の attestation は、[attestation を確認する](#attestation-を確認する) のコマンドの `<tag>` を `<probe>` に置き換えて確認する。

## テスト用の Release の macOS の結果を読む

smoke-macos.yml の run が、終了コード 0（成功）で終わることを確認する。テスト用の Release はバージョンを変えないので、`version` のステップは
tag の名前と比較せず、`harness version` の答えに何らかのバージョンがあることだけを確認する。後の `doctor` のステップも実行される。

```bash
gh run list --workflow smoke-macos.yml --event release --limit 1 --json databaseId,headBranch,status,conclusion
gh run watch <run の databaseId> --exit-status
gh run view <run の databaseId> --log
```

`headBranch` が `<probe>` の run を読み、ログに `running package: agents-harness <今のバージョン>` があることも確認する。run が失敗したときと、
この行が無いときは、原因を調べる。原因が一時的なもの（GitHub の API の失敗、ランナーの失敗）のときは、ユーザに確認してから、同じ `<probe>` で手動起動し、
成功することを確認する。原因がアセットか `<sha>` の commit にあるときは、直した後に次の連番の名前でアセットを作るところからやり直す。

```bash
gh workflow run smoke-macos.yml -f tag=<probe>
```

## テスト用の Release を消す

run がアセットをダウンロードする前に消すと、macOS の確認ができない。run が終わってから消す。

```bash
gh release delete <probe> --yes --cleanup-tag
gh release view <probe>
git ls-remote --tags origin '<probe>*'
```

`gh release view` が `release not found`（終了コード 1）で、`git ls-remote` が何も出さなければ、消えている。どちらかが残るときは、ユーザに報告する。
immutable の Release に対する `--cleanup-tag` は確認していない（→
[docs/decisions/release.md / GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](./decisions/release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。

結果は、リリースの Issue のコメントに残す。

# 公開する

tag を作るときは、同じ名前の GitHub Release も作る。アセット（実行ファイルを含む Linux と macOS の tar.gz）は、Organizer がローカルで作って付ける。
GitHub Actions はアセットも Release も作らない（→
[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
macOS のアセットは aarch64 だけで、x86_64 の macOS（Intel の Mac）のアセットは付けない（→
[docs/decisions/release.md / Release の資産から x86_64 の macOS（Intel の Mac）向けを外す](./decisions/release.md#release-の資産から-x86_64-の-macosintel-の-mac向けを外す)）。

## 手順 1: バージョンの数字を進める

Organizer が、自分の clone で commit して、main に直接 push する。Worker は行わない。guard が、Worker の clone から既定のブランチへの
push を止める。

次の決まりを守る。

- この commit には、バージョンの数字を進める変更だけを入れる。
- tag はこの commit に作る。この commit と tag の間に、pull request を merge しない。
- tag の前のチェックが失敗して直しが要るときは、直しだけを、通常の流れ（pull request とレビュー）で main に入れる。tag は、直しを含む main の先頭に作る。
  tag をまだ作っていないので、バージョンの数字は変えない。新しい番号が要るのは、tag を push した後だけである。

次の順に行う。

1. `crates/agents-harness/Cargo.toml` の version を `<バージョン>` にし、`mise exec -- cargo build` で `Cargo.lock` を更新する。
2. `docs/install.md` と `docs/en/install.md` の
   [ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる) の例を、`<バージョン>` の指定にする。文の中の `v` 付きの名前と、コマンドの中の
   バージョンの両方を直す。
3. `src/agents_harness/bin/bootstrap translations` を実行し、`docs/en/sections.toml` の差分も同じ commit に入れる。
4. 直した 5 つのファイルをパスで指定して commit し、push する。commit 前のチェックが通らなければ、直してから commit する。

## 手順 2: tag を作って push する

[tag の前のチェック](#tag-の前のチェック) が全部合い、[ユーザの承認を得る](#ユーザの承認を得る) の承認を得てから行う。直前にもう一度 `release-check` を実行する。

```bash
src/agents_harness/bin/bootstrap release-check <tag>
```

終了コードが 0 でなければ、tag を作らない。0 のときだけ、次を実行する。

```bash
git tag -a <tag> -m <tag> &&
git push origin <tag>
```

`git push` の出力に `[new tag]` が出れば、次へ進む。

## 手順 3: アセットを作る

tag の commit を checkout した、変更の無い clone で実行する。

```bash
src/agents_harness/bin/bootstrap release-assets <tag>
```

終了コード 0 で、`target/release-assets/<tag>/` に 3 つの tar.gz と `.sha256` ができる。終了コード 1 のときは、出た理由を読む。

- 原因がこのマシンにあるとき（変更のある clone、起動できないツールなど）は、直して、もう一度実行する。ツールは `mise install` で入る（→
  [docs/development.md / clone を準備する](./development.md#clone-を準備する)）。
- 原因が tag の commit かビルドにあるときは、[公開の前の不具合](#公開の前の不具合) に従う。

## 手順 4: draft の Release を作る

公開した後は tag とアセットを変えられないので、直せるものは全部 draft の間に確認する。

先に、同じ tag の Release があるかを確認する。

```bash
gh release view <tag> --json isDraft --jq .isDraft
```

- `release not found` のときは、次のコマンドへ進む。
- `true`（draft がある）のときは、`gh release delete <tag> --yes` で消してから進む。`--cleanup-tag` は付けない（tag を消さない）。
- `false`（公開済み）のときは、何も変えずに止め、ユーザに報告する。

次のコマンドで draft を作り、3 つの tar.gz を付ける。`.sha256` は付けない。
[prerelease の名前](#prerelease-の名前) のときは、`--prerelease --latest=false` を足す。

```bash
gh release create <tag> --verify-tag --draft --title <tag> --notes '' \
  target/release-assets/<tag>/harness-x86_64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-unknown-linux-gnu.tar.gz \
  target/release-assets/<tag>/harness-aarch64-apple-darwin.tar.gz
```

draft の URL が出れば、次へ進む。`--verify-tag` は、tag が origin に無いと失敗する。そのときは手順 2 の push を確認する。

## 手順 5: draft のアセットの digest を確認する

アップロードしたアセットを、GitHub の API が持つ digest と `.sha256` で比較する。draft のアセットに digest が付かないときは、API からアセットのバイト列を
読み戻して sha256 を求める。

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

`一致` の行が 3 つ出れば、次へ進む。3 つに足りないときと `不一致` があるときは公開せず、[公開の前の不具合](#公開の前の不具合) に従う。

## 手順 6: notes を付けて公開する

notes は英語で書く（設定 `[language] github`）。次の節を入れる。

- 「After upgrading」— 下のコマンドが、前の tag からの commit の本文から集める節を入れる。
- 「Before upgrading」— バージョンアップの前にすることがあるときに書く。

```bash
prev="$(git describe --tags --abbrev=0 --match 'v*' '<tag>^')"
git log --reverse --format='=== %s%n%b' "$prev..<tag>" |
  awk '/^=== / { title = $0; on = 0; next }
       /^Fix #|^Co-Authored-By:|^Claude-Session:|^🤖/ { on = 0 }
       /^## / { on = ($0 == "## After upgrading"); if (on) print title; next }
       on'
```

何も出なければ、「After upgrading」の節を持つ commit は無い。

次のコマンドで公開する。[prerelease の名前](#prerelease-の名前) のときは、`--latest` を付けない。公開すると smoke-macos.yml が起動する
（リポジトリが公開のとき。draft の作成と編集では起動しない）。

```bash
gh release edit <tag> --draft=false --latest --notes-file <notes のファイル>
```

Release の URL が出れば、次へ進む。失敗したときは、`gh release view <tag> --json isDraft --jq .isDraft` で公開されたかを確認する。
`true` なら draft のままなので、原因を直してもう一度実行する。

## 手順 7: 公開した Release を確認する

次の確認が全部通ってから、[手順 8](#手順-8-organizer-のマシンの固定を書き換える) へ進み、派生リポジトリの Organizer に知らせる。
失敗があるときは、[公開の後の不具合](#公開の後の不具合) に従う。macOS のマシンでの導入の確認だけは、実施できなくても手順 8 へ進む（→
[mise で導入する](#mise-で導入する)）。

### attestation を確認する

公開した Release には、GitHub が release attestation を付ける（付けるステップは無い）。immutable releases を有効にする前に公開した
Release（v2.56.0 まで）には無い。build provenance（アセットを作った workflow を示す attestation）は付けない。

手順 3 で作った 3 つのアセットが、Release のアセットと同じであることも確認する。

```bash
gh release verify <tag> -R <repo>
for f in target/release-assets/<tag>/*.tar.gz; do gh release verify-asset <tag> "$f" -R <repo> || echo "不一致: $f" >&2; done
```

`gh release verify` が終了コード 0 で終わり、`不一致` が 1 つも出なければよい。`gh release verify` は attestation の無い Release で、
`gh release verify-asset` は中身の違うアセットで、終了コード 1 になる。

### mise で導入する

Linux と macOS のマシンで実行する。macOS での起動は smoke-macos.yml が確認するので、macOS のマシンでの確認は、mise で導入できることを見る
ためのものである。macOS のマシンが使えないときは、ユーザに依頼する。実施できなかったときは、リリースの報告にそう書く。この確認が無くても、
公開したバージョンはそのままにする。

```bash
mise install -v github:Vaduz/agents-harness@<tag>
"$(mise where github:Vaduz/agents-harness@<tag>)/harness" version
```

出力に `GitHub artifact attestations verified` があり、`harness version` の最後の行のバージョンが `<バージョン>` であることを確認する。

### smoke-macos の結果を確認する

```bash
gh run list --workflow smoke-macos.yml --event release --limit 1 --json databaseId,headBranch,status,conclusion
gh run watch <run の databaseId> --exit-status
```

`headBranch` が `<tag>` の run が、終了コード 0（成功）で終わることを確認する。

### 固定を上げる経路

[テスト用の Release](#テスト用の-release) で確認したバージョンは、派生リポジトリに知らせる前に、固定を前のバージョンから公開したバージョンに上げる
経路を、使い捨ての clone で 1 回実行する。前のバージョンを固定した使い捨てのリポジトリで `sync --to <tag>` を実行し、終了コード 0 になることを
確認する。この経路は、prerelease のバージョンが固定に使えないので、公開の前には確認できない。

# 不具合があったとき

## 公開の前の不具合

- tag を作る前に見つかった不具合（[tag の前のチェック](#tag-の前のチェック) の失敗など）は、直しを通常の流れで main に入れる。
  バージョンの数字は変えない（→ [手順 1](#手順-1-バージョンの数字を進める)）。
- 原因がアップロードしたアセットだけのときは、draft を消して、同じ tag のまま [手順 4](#手順-4-draft-の-release-を作る) からやり直す。公開していないので、
  tag の名前は使える。
- 原因が tag の commit かビルドにあるときは、直して、新しいバージョンを [手順 1](#手順-1-バージョンの数字を進める) から公開する。push した tag は
  残す（→ [使えなくなる tag の名前](#使えなくなる-tag-の名前)）。

## 公開の後の不具合

[手順 7](#手順-7-公開した-release-を確認する) の失敗と、公開で起動した smoke-macos.yml の失敗は、ここで扱う。テスト用の Release の失敗は、
[テスト用の Release の macOS の結果を読む](#テスト用の-release-の-macos-の結果を読む) に従う。

- 原因が一時的なもの（GitHub の API の失敗、ランナーの失敗）のときは、手順 7 だけをやり直す。smoke-macos.yml の手動起動は、ユーザに確認してから、
  同じ tag を渡して実行し、成功することを確認する。

```bash
gh workflow run smoke-macos.yml -f tag=<tag>
```

- 原因がアセットか tag の commit にあるときは、公開した Release の tag とアセットは直さない。原因を直して、パッチ番号を進めた新しいバージョンを
  [手順 1](#手順-1-バージョンの数字を進める) から公開する。
- 不具合のある Release の notes には、不具合と代わりのバージョンを書く。

```bash
gh release edit <tag> --notes-file <notes のファイル>
```

- 不具合のある Release は、消さないのが既定である。消すと、そのバージョンを固定したリポジトリが導入できなくなり、同じ tag の名前は使えない。
  消すときは、先にユーザに確認する。

# 公開の後

## 手順 8: Organizer のマシンの固定を書き換える

Organizer のマシンの、マシン全体の mise の設定がハーネスのバージョンを固定しているときは、[手順 7](#手順-7-公開した-release-を確認する) が通った後に、
公開したバージョンに書き換える。ユーザに聞き直さない（→
[docs/decisions/release.md / Organizer のマシンの固定は公開の後にユーザに聞き直さずに書き換える](./decisions/release.md#organizer-のマシンの固定は公開の後にユーザに聞き直さずに書き換える)）。
[prerelease の名前](#prerelease-の名前) のときは書き換えない。

```bash
mise use -g github:Vaduz/agents-harness@<バージョン>
mise ls --global github:Vaduz/agents-harness
```

`mise ls` が `<バージョン>` を出せばよい。違うバージョンが出るときは、出力の設定ファイルのパスを読み、固定の行を確認する。

派生リポジトリの固定は、そのリポジトリの Organizer が変える。こちらの Organizer は、公開したことをその Organizer に知らせる。

## 公開したバージョンをこのリポジトリで実行する

公開したバージョンの実行ファイルをハーネスのリポジトリの中で動かすとき（Organizer が公開したバージョンの dashboard を `harness watch` で動かす
場合など）は、`AGENTS_HARNESS_PINNED=1` を付ける。

```bash
AGENTS_HARNESS_PINNED=1 harness watch
```

ハーネスのリポジトリでは、名前で実行した `harness` は、その clone の `target/` の下のビルドでなければ、`src/agents_harness/bin/bootstrap` へ
引き継がれ、開発用のビルドが動く。`AGENTS_HARNESS_PINNED=1` を付けた起動は引き継がれない（→
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)）。
`harness` はこの環境変数を自分の環境から削除するので、起動した dashboard が開くセッションと子のプロセスには渡らない。

# Release のアセットをビルドする

Release のアセット（Linux と macOS の arch ごとの実行ファイル）は、開発用のサブコマンド `release-assets` が cargo-zigbuild でビルドして tar.gz にする。
作るファイル・確認する項目・終了コードは `release-assets -h` に書かれている。Organizer がローカルで実行する。macOS の開発機でも同じコマンドを使う。
手順では `--target` で絞らずに実行する。

対象の target と glibc のバージョンの定義は、release-assets の `TARGETS` と `GLIBC_VERSION` にある。Linux のアセットは glibc への動的リンクで、
glibc 2.17 以上の Linux で動く（→
[docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。

## 1 つの target を手動でビルドする

```bash
mise exec -- cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.17
mise exec -- cargo zigbuild --release --target aarch64-unknown-linux-gnu.2.17
```

`.2.17` は zig がリンクする glibc のバージョンで、cargo の出力のディレクトリ（`target/<arch>-unknown-linux-gnu/release/`）には付かない。

## ビルドが出す警告

macOS の SDK が無いマシンでは、`aarch64-apple-darwin` のビルドが、MacOSX.sdk が見つからないという警告（`xcrun` の実行の失敗）を出す。
zig 0.17.1・cargo-zigbuild 0.25.1 の Linux のマシンで確認した。警告が出ても、ビルドは終了コード 0 で終わり、`release-assets` は止まらない（→
[docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）。

## 第三者のライセンスの一覧を直す

第三者のライセンスの表示は、`crates/agents-harness/src/devtools/release_assets/licenses.toml` の一覧から作る。依存を追加する・外す・バージョンを
変えるか、Rust か zig の固定を変えると、単体テスト（`check --harness`）と `release-assets` のビルドの前の確認が失敗する（→
[docs/decisions/release.md / Release の資産に第三者のライセンスの表示を入れる](./decisions/release.md#release-の資産に第三者のライセンスの表示を入れる)）。

- 失敗した行のとおりに一覧を直す。
- crate がライセンスのファイルを持たないときは、上流の文を同じディレクトリの `license_texts/` に置き、一覧の `texts` に書く。取った URL と commit は
  `source` に書く。

# glibc のコンポーネントを測り直す

Linux の実行ファイルに入る glibc のコンポーネントを測り直す（→
[docs/decisions/release.md / aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](./decisions/release.md#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)）。
次のどれかのときに行う。

- zig をバージョンアップする。
- Rust をバージョンアップする（`[glibc]` の比較は zig のソースを読むもので、ツールチェーンが何をリンクするかは見ない）。
- glibc の下限を変える。
- `release-assets` が `[glibc]` の違いで失敗した。

clone のルートで次を実行する。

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

target ごとに、入るコンポーネントの行が出る。何も出ないときは、ビルドが失敗していないかを `.map` のファイルで確認する。出た行から、次を確認する。

- `Scrt1.o` の `.text` は `start-2.33.S`（下限が 2.34 以上なら `start.S`）、`.note.ABI-tag` は `csu/abi-note.S`。`.rodata` で始まる行が出たら、
  `csu/init.c` が残っている。
- `libc_nonshared.a` の行の object の名前は、zig の `lib/libc/glibc/` の同じ名前の `.c`。compiler_rt と ubsan_rt の行が出たら、そのコンポーネントが
  入るようになっている。
- 入るファイルの先頭のライセンスの文を読み、"unlimited permission to link" の文（行をまたぐ）があるかを確認する。無いものが増えたら、表示とソースの
  対象を直す。

結果に合わせて、決定の記録と `crates/agents-harness/src/devtools/release_assets/licenses.toml` を直す。`[glibc]` の 2 つの digest の測った値は、
`release-assets <名前> --no-tag` の失敗した行が出す。

# CI

このリポジトリには、テストを実行する CI の workflow を置かない。`.github/workflows/` にあるのは smoke-macos.yml だけで、Release のアセットを展開して
macOS で起動を確認する。cargo のテストは実行しない。テストは commit 前のフック（`check --harness`）がローカルで実行する（→
[docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)）。
Issue を閉じる条件や tag の前の確認に、CI の結果を使わない。

smoke-macos.yml は、次の 2 つで起動する。tag の push では起動しない。リポジトリが非公開の間は、ジョブは実行されない。

- Release の公開（`release: published`）。prerelease の公開でも起動する。
- 公開済みの Release の tag を渡す手動起動（workflow_dispatch）。ユーザに確認してから実行する。

`.github/dependabot.yml` は置かない。smoke-macos.yml は action を使わない（`uses` が無い）ので、更新する対象が無い。action を使う workflow を
追加するときは、`.github/dependabot.yml` も追加する（→
[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
