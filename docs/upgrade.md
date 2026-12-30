# バージョンアップ

[English](./en/upgrade.md#upgrading)

ハーネスを導入したリポジトリ（以下「入れたリポジトリ」）と、マシンにインストールした CLI を、新しいバージョンにする手順です。
導入の手順は [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)にあります。

バージョンアップするものは 3 つあり、それぞれ更新の方法が違います。

| 対象 | 変わるもの | 更新の方法 |
| --- | --- | --- |
| 入れたリポジトリで固定したバージョン | ハーネスのファイル（bootstrap・git のフック・ハーネスの文書・skill・役割ごとの指示文・フックの設定）と、バージョンの固定 | push の形では、Claude のセッションの開始時の自動のバージョンアップ。PR の形（既定）では、Organizer の Pull Request。どちらも `harness sync --to` を使います |
| seed | README・`AGENTS.md`・設定のテンプレートなど、入れたリポジトリが編集するファイル | `harness install` か `harness template apply` |
| マシンにインストールした CLI | リポジトリの外で起動する `harness`（リポジトリを用意するときの `harness init` など） | `mise use -g` |

# バージョンアップの前に読むもの

バージョンの名前は `v<メジャー>.<マイナー>.<パッチ>` です。パッチはチェックや文書の修正、マイナーは入れたリポジトリの更新の手順が変わる
バージョン、メジャーは `harness sync` だけでは受け取れず、入れたリポジトリで手作業が必要になるバージョンです。

バージョンアップする人がすること（何が変わって見えるか、何をするか）は、各 Release の本文（英語）の「After upgrading」にあります。
バージョンアップの前にすることがある Release には、「Before upgrading」もあります。一覧は
[Releases](https://github.com/Vaduz/agents-harness/releases) です。

複数のバージョンを一度にバージョンアップするときは、固定しているバージョンより後の Release の本文を、すべて読みます。
固定しているバージョンは `harness version` で確認します。

次のコマンドは、該当する Release の本文を古い順に表示します。`from` には、固定しているバージョンの tag を指定します。

```bash
from=v2.53.0
repo=Vaduz/agents-harness
{ echo "$from"; gh release list --repo "$repo" --exclude-drafts --exclude-pre-releases --limit 1000 --json tagName --jq '.[].tagName'; } |
  sort -uV | awk -v from="$from" 'after; $0 == from { after = 1 }' |
  while read -r tag; do
    echo "=== $tag"
    gh release view "$tag" --repo "$repo" --json body --jq .body
  done
```

Release の本文が `docs/upgrade.md` のセクションの名前を挙げているときは、その Release の tag の `docs/upgrade.md` を読みます。

# 入れたリポジトリをバージョンアップする

誰がバージョンアップするかは、作業の流れの設定 `[tasks] flow` で決まります。

- PR の形（既定） — Organizer が Pull Request で反映します。
- push の形（`[tasks] flow = "push"`） — Claude のセッションの開始時に、ハーネスが自動で行います。

PR の形の手順は次のとおりです。

1. Organizer が、担当を受け入れた後に新しい Release を確認します。
2. branch で `harness sync --to <tag>` を実行します。「次にすること」が `template apply` を挙げていれば実行し、commit します。
3. Pull Request を出して、自分で merge します。
4. Worker の clone は、次の担当の始めに既定のブランチを pull して、新しいバージョンを受け取ります。

Organizer を置かないリポジトリでは、持ち主が同じように Pull Request で反映します。
PR の形では、どの clone もセッションの開始時に何も書かず、commit もしません。新しい Release があることを知らせるだけです。

この形にした理由は
[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)
にあります。

## 自動のバージョンアップ

自動のバージョンアップがあるのは、push の形だけです。

Claude のセッションの開始時に、ハーネスが最新の Release にバージョンアップし、変わったファイルだけを commit します。push はしません。

最新の Release は、ユーザの mise の設定 `minimum_release_age` に従って選びます。
既定では、Release を作ってから 24 時間たつまで、自動ではバージョンアップしません。グローバルの設定でこの値を短くすると、その分だけ早くバージョンアップします。

バージョンアップするとフックの本体が変わります。バージョンアップを知らされたセッションは、次のコマンドで再起動します。

```bash
.agents/harness/bin/bootstrap restart --resume
```

セッションの中で名前だけで実行する `harness` は、セッションを開始した時点の古いバージョンのことがあります。そのため、固定したバージョンを起動する bootstrap を指定して実行します。

バージョンアップしない条件は
[自動のバージョンアップがされないとき](#自動のバージョンアップがされないとき)にあります。

## すぐバージョンアップする

PR の形では、先に branch を作り、commit を Pull Request で反映します。

1. tag を指定して sync を実行します。

   ```bash
   harness sync --to <tag>
   ```

2. 「次にすること」が seed の適用を挙げていれば、実行します。

   ```bash
   .agents/harness/bin/bootstrap template apply
   ```

3. ステージされた内容を確認します。

   ```bash
   git diff --cached
   ```

4. commit します。

seed がバージョンより古いと、seed のリンクが、名前の変わった見出しを指したまま残り、commit 前のチェックが失敗することがあります。

`--to` の後の tag を省くと、最新の Release になります。引数の詳細は [docs/commands.md / sync](./commands.md#sync) にあります。

sync は、配布した・書き換えた・削除したファイルを、パスを指定して `git add` でステージします。commit はしません。
ステージしたファイルの数は、出力の「次にすること」に出ます。
sync の前からステージしていた変更と、ステージしていない編集には触れません。次の場合は例外です。

- バージョンの固定と記録のファイル（.config/mise/conf.d/agents-harness.toml・.agents/harness/harness-pin.toml）に commit していない変更があると、それもステージします。
- `.claude/settings.json` のようにハーネスが一部のキーを更新するファイルは、sync が書き換えるとファイル全体がステージされ、そのファイルの手元の編集も含まれます。

エージェントが実行するときは、`git add` と `git commit` をそれぞれ単独のコマンドにします。
バージョンの固定のパスを `for` に渡したり、宛先が変数のリダイレクトを付けたりすると、固定を保護する guard が止めます。

## 自動のバージョンアップを止める

`.config/agent-harness.toml` に次の 2 行を書きます。

```toml
[harness]
auto_update = false
```

新しい Release があることは、引き続き知らせます。

PR の形では、もともと自動ではバージョンアップしません。この値を `false` にすると、Organizer はユーザの指示があるときだけ反映します。

# seed の更新を受け取る

seed はリポジトリが管理するファイルです。ハーネスをバージョンアップしても、seed は変わりません。セッションの開始時の自動のバージョンアップでも同じです。
seed がバージョンより古いときは、`sync` の「次にすること」と、自動のバージョンアップの commit の知らせが、次の手順を挙げます。
適用の記録が無いリポジトリには出ません。そのリポジトリでの 1 回目は [harness install で適用する](#harness-install-で適用する) にあります。
更新は、次の手順で受け取ります。

1. 単位ごとの結果を確認します。

   ```bash
   harness template apply --check
   ```

2. 適用します。

   ```bash
   harness template apply
   ```

3. `git diff --cached` で内容を確認して commit します。

編集した seed のマージ、不要な単位を断る方法、適用できなかったファイルの記録は、
[docs/commands.md / template](./commands.md#template)（`harness template -h` の出力）にあります。

設定の 2 ファイル（`.config/agent-harness.toml` と `.config/agent-harness-cases.toml`）は、テンプレートがコメントを直したキーにリポジトリが
値を書いていても、衝突になりません。`harness config set` が値の行を足した場所にテンプレートがコメントの行を足したときも衝突にならず、値の行が
コメントの行の上に置かれます。値を書いたキーの既定値か名前をテンプレートが直したときと、同じコメントを両方が直したとき、足した行の表か順が
決まらないとき（そこに自分のコメントも足したとき、テンプレートがキーも足したときなど）は、衝突のままです。
マージしたファイルは、同梱のバージョンの内容を git の object にも書きます。この内容が無いのは、書くようになる前のバージョンでマージしたリポジトリ、別の clone、`git gc` の後です。その場合は、
前に直ったコメントがもう一度直ると、衝突になることがあります。
記録にあるバージョンの内容をこの clone の git から読めないときは、より古いバージョンを基点にしてマージします。
このとき、削除した行が戻ることがあると表示するので、そのファイルの差分を確認してください。

適用した内容を commit する前に `git restore` で前の内容に戻すと、後で別の clone の `harness template apply` が、そのファイルを
「記録にあるバージョンより古いバージョンと一致する」と表示し、変えずにエラーにします。今の内容を残すなら `harness template apply --resolved <パス>`、
同梱のバージョンにするなら `--overwrite <単位>`、以後は適用しないなら `--decline <単位>` を実行します。

`harness template apply` は、書いたファイルと記録を、パスを指定して `git add` でステージします。commit はしません。

- ステージするのは、置いた・上書きした・マージしたファイル、`--resolved` で記録したファイル、書いた記録です。
- 適用できずにスキップしたファイルと、`tmp/` の下に出した結果は、ステージしません。
- apply の前からステージしていた変更と、ステージしていないほかの編集には触れません。マージしたファイルと `--resolved` で記録したファイルは、手元の編集も含めてステージします。
- `--check` は何もステージせず、ステージするパスを一覧に表示します。

## harness install で適用する

`harness install` は、固定したバージョンを mise でインストールし、そのバージョンに同梱した seed も適用します。
ステージの扱いは `harness template apply` と同じです。

次の場合、`harness install` は seed を適用しません。

- seed を適用した記録（`.config/agent-harness-template.toml`）が無いリポジトリ。
- CI の中（環境変数 `CI` か `GITHUB_ACTIONS` が `true` など）。
- Claude Code のクラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）。

記録が無いリポジトリでの 1 回目は、無い seed をすべて置きます。`harness install` はエージェントが確認なしに実行できるので、この 1 回目は人が行います。
`harness template apply --check` で確認します。全部を適用するなら `harness template apply` を実行します。
不要な単位があれば `harness template apply --decline <単位>` を実行します。ほかの単位は、その実行で適用されます。
`harness init` で seed を適用して作ったリポジトリ（`--no-template` を付けなかったもの）には、記録があります。

## 廃止された seed のコピー

バージョンによっては、seed をハーネスが管理するファイルに置き換えたり、廃止したりします。そのバージョンの sync は、以前に seed として置いたコピーを次のように扱います。

- 編集していないコピー（ハーネスが置いたままのもの）は削除します。
- 編集したコピーと、その seed の単位を断ったリポジトリのコピーは、残します。
- リポジトリが自分で作った同じ名前のファイルも、残します。

残したコピーは、sync の一覧の「前の seed のコピーで、編集してあるか、単位を断ってあるもの」に出ます。不要なら手動で削除します。

## tmux の配置

tmux の配置 `.agents/harness/tmuxp.yaml` はハーネスが管理するファイルで、バージョンアップのたびに新しい内容になります。
`.config/tmuxp.yaml` があると、`harness start` はそちらを読みます。

`.config/tmuxp.yaml` がハーネスの置いた seed のままなら、sync が削除します。
編集したコピーと、seed の tmuxp の単位を断ったリポジトリのコピーは残り、削除してよいことが「次にすること」に出ます。
ハーネスの配置に切り替えるときは、そのコピーを削除してから `harness start` を実行します。

自分の配置の起動の行が、バージョンアップで削除されたファイルのパスを指定しているときは、sync の「次にすること」に出ます。
自動のバージョンアップでは、成功の知らせの末尾に同じ内容が出ます。

# CLI をバージョンアップする

ユーザのターミナルで `mise use -g github:Vaduz/agents-harness@<バージョン>` を実行します。

変わるのは、リポジトリの外で起動する CLI だけです。リポジトリを用意するときの `harness init` が該当します。
リポジトリの中で起動するバージョンは変わりません。

新しいリポジトリを作るだけなら、先に CLI をバージョンアップする必要はありません。
`--version` を付けない `harness init` は、CLI が古くても、最新の Release を固定して、そのバージョンの seed を適用します。
固定するバージョンは `--version <tag>` で指定できます。

最新の Release が、起動している CLI より古く見えることがあります。公開から日が浅い Release を使わない設定（mise の `minimum_release_age`）で、新しい Release が除外される場合などです。
このとき `harness init` は、起動している CLI のバージョンを固定します。

# バージョンアップの後の確認

1. `harness version` で、固定したバージョンと、インストールされたバージョンを確認します。
2. `harness doctor` で、有効になっている項目と、なっていない項目を確認します。
3. 実行中のセッションを再起動します。指示文は起動時に読み込まれ、フックの設定の変更には再起動まで反映されないものがあるためです。

CLI（`claude`・`codex`）を更新した後に残る古いセッションは、`harness watch` が再起動します
（→ [docs/dashboard.md / 遅れたセッションの自動の再起動](./dashboard.md#遅れたセッションの自動の再起動)）。

## codex のフックを信頼し直す

sync で `.agents/hooks.json` が変わったときは、次に Codex を起動したときのフックの確認画面で、信頼し直します。
内容が変わると信頼のハッシュが一致しなくなり、Codex が確認を求めます。

信頼し直すまで、Codex は次の状態になります。

- guard が動きません。
- セッションの送り箱のメッセージが届きません。
- 保留したメッセージの通知を受け取りません。

# clone を複数使うとき

PR の形では、clone はバージョンアップの commit を作りません。Organizer の Pull Request が merge された後の既定のブランチを pull すると、固定が上がります。

push の形では、clone がそれぞれ commit を作ります。固定するバージョンは、origin の固定と同じか、それより新しいものです。
main は、rebase して pull します。自分の commit と同じ内容の commit が先に main にあると、git は自分の commit を省きます。

origin が先に固定を上げた clone は、バージョンアップせず、知らせるだけです。origin を pull すると、固定は origin の値になります。

新しいバージョンで追加された設定のキーは、すべての clone がそのバージョンになってから書きます。
前のバージョンの `harness doctor` は、知らないキーを T02 の `defect` にします。

# うまくいかないとき

## 自動のバージョンアップがされないとき

次の場合は、もともと自動ではバージョンアップしません。

- PR の形である（→ [入れたリポジトリをバージョンアップする](#入れたリポジトリをバージョンアップする)）。
- `auto_update = false` にしている（→ [自動のバージョンアップを止める](#自動のバージョンアップを止める)）。
- Release を作ってから、`minimum_release_age` の時間（既定は 24 時間）がたっていない（→ [自動のバージョンアップ](#自動のバージョンアップ)）。

push の形では、次の場合もバージョンアップせず、知らせるだけです。

- ハーネスが書き換えるファイル（配布したファイル・フックの設定・バージョンの固定）に、commit していない変更がある。
- merge や rebase の途中である。
- origin の既定のブランチの固定が、その clone の固定より新しい。
- 以前のセッションで、同じバージョンへの自動のバージョンアップが commit できなかった。

origin の固定が新しい場合は、知らせに従って `git pull --ff-only` を実行します。
ハーネスは、バージョンアップの直前に、origin の既定のブランチを `git fetch` して確認します。
この `git fetch` はターミナルで入力を求めず、20 秒でタイムアウトします。取得できないときは、手元の `origin/<branch>` を読みます。

## 自動のバージョンアップの commit ができないとき

commit 前のチェックが失敗したときや、時間の上限に達したときは、ハーネスがバージョンアップの変更をステージも含めて元に戻します。
clone はバージョンアップ前の状態になるので、`git pull` できます。

知らせには、失敗した内容、変更を戻したこと、手動で行う方法が出ます。理由の全文は `.git/agents-harness-auto-update.log` に残ります。
同じバージョンは、次のセッションの開始時には試しません。新しい Release が出ると、もう一度試します。

手動で行うときは、`harness sync --to <tag>` を実行し、「次にすること」が `template apply` を挙げていれば実行してから commit します。
commit 前のチェックが失敗するときは、表示された内容を直します。

戻し方が変わる場合が 2 つあります。

- バージョンアップの前から変更があったファイルは、ステージだけを戻し、ワーキングツリーは変えません。新しいバージョンが配布し始める場所に、自分のファイルがあった場合です。
- `.git/index.lock` があるなどの理由で戻せないときは、ステージしたまま残します。残ったファイルは知らせに出ます。原因を取り除いてから `.agents/harness/bin/bootstrap sync` を実行し、「次にすること」に従います。

## ステージに失敗したとき

`.git/index.lock` があるなどの理由で `git add` が失敗することがあります。
そのときは、`harness sync`・`harness template apply` の「次にすること」に出る `git add` の行を実行します。

## バージョンの固定のファイルが衝突したとき

バージョンの固定のファイル（.config/mise/conf.d/agents-harness.toml）に衝突のマーカー（`<<<<<<<`）が入っても、固定の行のバージョンが
マシンに入っていれば、guard は動き、`git rebase --abort`・`git rebase --skip`・`git merge --abort`・`git status` は実行できます。
使うのは最初の固定の行のバージョンです。rebase では rebase 先の側、merge では自分の側になります。

そのバージョンが入っていないと、これらのコマンドも guard が deny します。
[固定したバージョンが入っていないとき](#固定したバージョンが入っていないとき)のコマンドを実行すると、そのバージョンがインストールされ、
guard が起動します。固定のファイルに衝突のマーカーがある間、このコマンドは終了コード 1 で終わり、`core.hooksPath` の設定と seed の適用は
しません。衝突を解消した後に、もう一度実行します。

エージェントは固定のファイルを直接編集できません。
rebase の途中で、衝突した commit が自動のバージョンアップの commit なら、`git rebase --skip` でスキップすると、origin の固定が残ります。
それ以外の commit なら `git rebase --abort`、merge の途中なら `git merge --abort` を実行します。
cherry-pick・revert・`git am` の途中なら、それぞれの `--abort` を実行します。
この直し方は、セッションの開始時の知らせ、`harness doctor` の T13、次の `harness sync` と `harness init` の出力にも出ます。

衝突のマーカーがある間、`--to` の無い `harness sync` は、`--check` でも何も書かずステージもせずに終了コード 2 で終わります。
`harness init` は何も書かずに終了コード 1 で終わります。

マーカーが commit に入っているときのように、進行中の操作が無いときは、次のコマンドでファイルを書き直します。`<tag>` は、マーカーの間に
ある 2 つのバージョンのうち新しい方です。指定したバージョンがインストールされていなければ、mise がインストールします。

```sh
.agents/harness/bin/bootstrap sync --to <tag>
```

書き直したファイルはステージされるので、内容を確認して commit します。

## 配布した一覧のファイルが衝突したとき

前に配布した一覧のファイル（.agents/harness/harness-pin.toml）に衝突のマーカーが入ると、`--to` の無い `harness sync` は、`--check` でも
何も書かずステージもせずに終了コード 2 で終わり、直し方を表示します。`harness init` は終了コード 1 で終わります。rebase や merge の途中では、
固定のファイルと同じ直し方です。

進行中の操作が無いときは、次のコマンドで記録を書き直します。記録にはバージョンが無いので、`<tag>` は固定しているバージョンです。
固定のファイルにもマーカーがあるときは、[固定のファイルの直し方](#バージョンの固定のファイルが衝突したとき)の 1 回の実行で両方が直ります。

```sh
.agents/harness/bin/bootstrap sync --to <tag>
```

sync はこの一覧にあるファイルを削除するので、書き直した一覧には、衝突の両側にある項目だけを残します。片側だけの項目のファイルは、
ハーネスが置いたものか、後からリポジトリが自分のファイルにしたものかが分からないので、削除しません。残っているものは最後に一覧で表示し、
`sync` は今後も削除しません。リポジトリ自身のファイルでなければ、削除して commit します。

片側を TOML として読めないときは、何も書かずに終了コード 1 で終わります。.agents/harness/harness-pin.toml を削除してから同じコマンドを
実行すると、前に配布したファイルを削除せずに記録を書き直します。

固定しているバージョンがこの直し方に対応していないときは、`sync --to <対応しているバージョン>` を実行します。固定は変わりますが、
渡し直した先の `sync` が記録の衝突を表示して終了コード 2 で止まるので、同じコマンドをもう一度実行します。

## 固定したバージョンが入っていないとき

固定したバージョンがマシンに無い間、guard はツールの呼び出しを deny します。guard はインストールしません。
実行中のセッションで固定が変わったとき（`git pull` の直後など）は、次のツールの呼び出しがこの deny になります。

deny の理由に出るコマンドを単独で実行してから、止められた操作をやり直します。

```bash
.agents/harness/bin/bootstrap install
```

このコマンドの前後に `cd`・`&&`・`;`・パイプ・リダイレクト・環境変数の前置きを付けると、guard が止めます。
インストール先のディレクトリがあるのに `harness` が無いか実行できない場合も、同じコマンドでインストールし直します。

## 古い実行ファイルが PATH に残っている間

長く実行しているセッションは、起動したときの `PATH` を使い続けます。`mise activate` は、固定したバージョンのディレクトリを `PATH` の先頭に入れます。
そのため、バージョンアップの後も、そのセッションで名前 `harness` を実行すると、起動したときの古い実行ファイルが動きます。
フックは bootstrap を使うので、固定したバージョンで動きます。

名前で実行した実行ファイルが固定と違うことは、`harness version` の「起動している package」の行と、`harness doctor` の T17 で分かります。
`PATH` に残っている実行ファイルのバージョンは、`/proc/<pid>/environ` の `PATH` で確認できます。

新しいバージョンの `harness` は、名前で実行すると、その clone の bootstrap に同じ引数で引き継ぎ、そのことを 1 行で知らせます。

- bootstrap は `.agents/harness/bin/bootstrap` です。ハーネスのリポジトリでは `src/agents_harness/bin/bootstrap` です。
- 固定と同じバージョンなら引き継がず、何も変わりません。
- 引数の無い実行、`-` で始まる引数（`--version`・`--help` など）、`help`・`version`・`hook` は引き継ぎません。

引き継ぎの機能が無い古いバージョンが `PATH` に残っている場合は、次のどちらかを行います。配布済みの実行ファイルは変更できないためです。

- `.agents/harness/bin/bootstrap <サブコマンド>` の形で実行します。
- `.agents/harness/bin/bootstrap restart --resume` でセッションを再起動します。再起動後の `PATH` には、その時点の固定したバージョンが入ります。

引き継ぎの決定は
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)
にあります。

## 新しく起動した Worker のペインの PATH

ペインの `PATH` には、起動した時点で clone が固定しているバージョンの実行ファイルが入ります。
Worker の clone の固定が古いまま、次のコマンドでペインを開くと、後で固定を上げても、名前 `harness` は古い実行ファイルで動きます。

- `harness workers add`
- `harness workers open`
- `harness start`
- `harness restart --worker <番号> --new`
- ペインを再起動する `harness restart --worker <番号> --closed`

古い実行ファイルに `tasks` が無いと、割り当ての文にある `harness tasks report` が「知らない下位コマンド: tasks」で失敗します。

固定が v2.39.0 より古い clone があると、これらのコマンドはペインを開かずに終了します。v2.39.0 は、名前で実行したコマンドを引き継ぐ最初のバージョンです。

- `harness workers add`・`harness workers open`・`harness restart --worker <番号>` は、その clone のペインを開かず、clone・固定・直し方を表示します。`--check` も同じです。
- `harness start` は、tmux を起動せずに終了し、該当する clone・固定・直し方を表示します。`harness start --check` は、該当する clone を一覧に表示し、終了コード 1 で終わります。

`harness restart --resume` は、この条件では止まりません。

直すには、その clone で `git pull --ff-only` を実行して固定を上げ、もう一度コマンドを実行します。
実行するのは、その clone のセッションか人です。Organizer はほかの clone を変更しません。その clone に実行中の Worker がいれば、その Worker に実行させます。

固定が v2.39.0 以上の clone では、後で固定を上げても、名前で実行したコマンドは固定したバージョンに引き継がれます。

固定が古いまま開いたペインの `PATH` は、固定を上げても変わりません。そのペインでは bootstrap を指定して実行するか、固定を上げた後に再起動します。

Worker が `harness tasks report` を実行できず、`harness message` で報告すると、担当の記録が「作業中」のまま残ります。
この担当は、Organizer が `harness tasks withdraw` で終了します。`harness tasks accept` は、報告の無い担当を受け付けません。

この動きの決定は
[docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](./decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)
にあります。
