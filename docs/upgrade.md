# バージョンアップ

[English](./en/upgrade.md#upgrading)

ハーネスを入れたリポジトリ（以下「入れたリポジトリ」）と、端末の CLI を新しいバージョンにする手順をまとめます。
入れ方は [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)にあります。

バージョンアップの対象は 3 つで、更新の仕方がそれぞれ違います。

| 対象 | 何が変わるか | 更新の仕方 |
| --- | --- | --- |
| 入れたリポジトリで固定したバージョン | ハーネスのファイル（bootstrap・git の hook・ハーネスの文書・skill・役割文・配線）とバージョンの固定 | push の形では Claude のセッションの開始時の自動のバージョンアップ、PR の形（既定）では Organizer の PR。どちらでも `harness sync --to` |
| seed | README・`AGENTS.md`・設定の雛形など、入れたリポジトリが育てるファイル | `harness install` か `harness template apply` |
| 端末の CLI | リポジトリの外で起動する `harness`（リポジトリを用意するときの `harness init`） | `mise use -g` |

# バージョンアップの前に読むもの

バージョンアップする人がすること（何が見えるか・何をするか）は、各 Release の本文（英語）の「After upgrading」にあります。
バージョンアップの前にすることがある Release は、「Before upgrading」にも書きます。一覧は
[Releases](https://github.com/Vaduz/agents-harness/releases) です。

複数のバージョンをまとめて上げるときは、固定しているバージョンより後の Release の本文を全部読みます。
固定しているバージョンは `harness version` で確認します。

次のコマンドは、その本文を古い順に出します。`from` は、固定しているバージョンの tag にします。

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

Release の本文が `docs/upgrade.md` の節の名前を挙げているときは、その Release の tag の `docs/upgrade.md` を読みます。

# 入れたリポジトリをバージョンアップする

誰がバージョンアップするかは、作業の流れの設定 `[tasks] flow` で変わります。

- PR の形（既定） — Organizer が Pull Request で取り込みます。
- push の形（`[tasks] flow = "push"`） — Claude のセッションの開始時に、ハーネスが自動で行います。

PR の形では、次の順に取り込みます。

1. Organizer が、担当を受け入れた後に新しい Release を確認します。
2. branch で `harness sync --to <tag>` を打って commit します。
3. Pull Request を出して、自分で merge します。
4. Worker の clone は、次の担当の始めに既定のブランチを取り込んで受け取ります。

Organizer を置かないリポジトリでは、持ち主が同じように Pull Request で取り込みます。
どの clone も、セッションの開始時には、新しい Release があることを知らせるだけです。何も書かず、commit もしません。

この形にした理由は
[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)
にあります。

## 自動のバージョンアップ

自動のバージョンアップがあるのは、push の形だけです。

Claude のセッションの開始時に、ハーネスが最新の Release へバージョンアップし、変わったファイルだけを commit します。push はしません。

最新の Release は、ユーザの mise の設定 `minimum_release_age` に従って選びます。
既定では、Release を作ってから 24 時間たつまで、自動ではバージョンアップしません。global の設定でこの値を短くすると、その分早まります。

バージョンアップしたと知らせを受けたセッションは、hook の本体が変わるので、次のコマンドで再起動します。

```bash
.agents/harness/bin/bootstrap restart --resume
```

名前で呼ぶ `harness` は、セッションを開始した時点の古いバージョンのことがあります。そのため、固定したバージョンを起動する bootstrap の形で打ちます。

バージョンアップしない条件は
[自動のバージョンアップがされないとき](#自動のバージョンアップがされないとき)にあります。

## すぐバージョンアップする

PR の形では、branch を作ってから行い、commit を Pull Request で入れます。

1. tag を指定して sync を打ちます。

   ```bash
   harness sync --to <tag>
   ```

2. ステージされた内容を確認します。

   ```bash
   git diff --cached
   ```

3. commit します。

tag を省く形などの引数は、[docs/commands.md / sync](./commands.md#sync) にあります。

sync は、届けた・書き換えた・消したファイルを、パスを指定して `git add` でステージします。commit はしません。
sync の前からステージしていた変更と、ステージしていない編集には触れません。ステージしたファイルの数は、出力の「次にすること」に出ます。

エージェントが打つときは、`git add` と `git commit` をそれぞれ単独のコマンドにします。
バージョンの固定のパスを `for` に渡す形や、宛先が変数のリダイレクトを付ける形は、固定を守る guard が止めます。

## 自動のバージョンアップを止める

`.config/agent-harness.toml` に次の 2 行を書きます。

```toml
[harness]
auto_update = false
```

新しい Release があることは、引き続き知らせます。

PR の形では、もともと自動ではバージョンアップしません。この値を `false` にすると、Organizer はユーザの指示があるときだけ取り込みます。

# seed の更新を受け取る

seed はリポジトリの持ち物です。ハーネスをバージョンアップしても、seed は変わりません。セッションの開始時の自動のバージョンアップでも同じです。
更新は、次の手順で受け取ります。

1. 単位ごとの結果を確認します。

   ```bash
   harness template apply --check
   ```

2. 当てます。

   ```bash
   harness template apply
   ```

3. `git diff --cached` で内容を確認して commit します。

手を入れた seed のマージ、要らない単位を断る方法、当てられなかったファイルの記録は、
[docs/commands.md / template](./commands.md#template)（`harness template -h` の出力）にあります。

`harness template apply` は、書いたファイルと記録を、パスを指定して `git add` でステージします。commit はしません。

- ステージするのは、置いた・上書きした・当てたファイル、`--resolved` で記録したファイル、書いた記録です。
- 当てられずに飛ばしたファイルと、`tmp/` の下に出した結果は、ステージしません。
- apply の前からステージしていた変更と、ステージしていない編集には触れません。
- `--check` は何もステージせず、ステージするパスを一覧に出します。

## harness install で当てる

固定したバージョンを入れるときに `harness install` を打つと、そのバージョンに同梱した seed も当て、同じようにステージします。

次の場合、`harness install` は seed を当てません。

- seed を当てた記録（`.config/agent-harness-template.toml`）が無いリポジトリ。
- CI の中（環境変数 `CI` か `GITHUB_ACTIONS` が `true` など）。
- Claude Code のクラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）。

記録が無いリポジトリの 1 回目は、無い seed を全部置くので、人が行います。`harness install` は、エージェントが確認なしに打てるためです。
`harness template apply --check` で確認し、要らない単位を断ってから `harness template apply` を打ちます。
`harness init` で seed を当てて作ったリポジトリ（`--no-template` を付けないもの）には、記録があります。

## 廃止された seed の写し

バージョンによっては、seed を、ハーネスが管理するファイルに替えたり、廃止したりします。そのときの sync は、前に seed として置いた写しを次のように扱います。

- 手を入れていない写し（ハーネスが置いたままのもの）は消します。
- 手を入れた写しと、その seed の単位を断ったリポジトリの写しは、残します。
- リポジトリが自分で作った同じ名前のファイルも、残します。

残した写しは、sync の一覧の「前の seed の写しで、手を入れてあるか、単位を断ってあるもの」に出ます。要らなければ手で消します。

## tmux の配置

tmux の配置 `.agents/harness/tmuxp.yaml` はハーネスの持ち物で、バージョンアップのたびに新しい内容になります。
`.config/tmuxp.yaml` があると、`harness start` はそちらを読みます。

`.config/tmuxp.yaml` がハーネスの置いた seed のままなら、sync が消します。
手を入れた写しと、seed の tmuxp の単位を断っているリポジトリの写しは残り、消してよいことが「次にすること」に出ます。
ハーネスの配置に替えるときは、その写しを消してから `harness start` を打ちます。

自分の配置の起動の行が、バージョンアップで消えたファイルのパスを指定しているときは、sync の「次にすること」に出ます。
自動のバージョンアップでは、成功の知らせの末尾に同じ内容が出ます。

# CLI をバージョンアップする

ユーザの端末で `mise use -g github:Vaduz/agents-harness@<バージョン>` を打ちます。

変わるのは、リポジトリの外で起動する CLI だけです。リポジトリを用意するときの `harness init` がこれに当たります。
リポジトリの中で起動するバージョンは変わりません。

新しいリポジトリを作るだけなら、CLI を先にバージョンアップする必要はありません。
バージョンを省いた `harness init` は、CLI が古くても、最新の Release を固定して、そのバージョンの seed を当てます。
固定するバージョンは `--version <tag>` で指定できます。

最新の Release が、起動している CLI より古いことがあります。公開から日が浅い Release を使わない設定で、新しい Release が隠れている場合などです。
このとき `harness init` は、起動している CLI のバージョンを固定します。

# バージョンアップの後の確認

1. `harness version` で、固定したバージョンと入ったバージョンを確認します。
2. `harness doctor` で、有効になっている項目と、なっていない項目を確認します。
3. 動いているセッションを再起動します。役割文は起動の時に読み込み、配線の変更には再起動まで反映されないものがあるためです。

CLI（`claude`・`codex`）を新しくした後の古いセッションは、`harness watch` が再起動します
（→ [docs/dashboard.md / 遅れたセッションの自動の再起動](./dashboard.md#遅れたセッションの自動の再起動)）。

## codex の hook を信頼し直す

sync で `.agents/hooks.json` が変わったときは、次に codex を起動したときの hook の review で、信頼し直します。
内容が変わると信頼の hash が合わなくなり、Codex が review を求めます。

信頼し直すまで、Codex では次の状態になります。

- guard が動きません。
- セッションの送り箱のメッセージが届きません。
- 保留したメッセージの通知を受け取りません。

# clone を複数使うとき

PR の形では、clone はバージョンアップの commit を作りません。Organizer の Pull Request が merge された後の既定のブランチを取り込むと、固定が上がります。

push の形では、clone がそれぞれ commit を作ります。固定するバージョンは、origin の固定と同じか、それより新しいものです。
main は rebase で取り込みます。先に main に入った commit と同じ内容の自分の commit は、git が落とします。

origin が先に固定を上げた clone は、バージョンアップせず、知らせるだけです。origin を取り込むと、固定は origin のものになります。

新しいバージョンで追加された設定のキーは、全部の clone がそのバージョンになってから書きます。
前のバージョンの `harness doctor` は、知らないキーを T02 の defect にします。

# うまくいかないとき

## 自動のバージョンアップがされないとき

次の場合は、もともと自動ではバージョンアップしません。

- PR の形である（→ [入れたリポジトリをバージョンアップする](#入れたリポジトリをバージョンアップする)）。
- `auto_update = false` にしている（→ [自動のバージョンアップを止める](#自動のバージョンアップを止める)）。
- Release を作ってから、`minimum_release_age` の時間（既定は 24 時間）がたっていない（→ [自動のバージョンアップ](#自動のバージョンアップ)）。

push の形では、次の場合もバージョンアップせず、知らせるだけにします。

- ハーネスが触るファイル（届けたファイル・配線・バージョンの固定）に、未 commit の変更がある。
- merge や rebase の途中である。
- origin の既定の branch の固定が、その clone の固定より新しい。
- 前のセッションで、同じバージョンへの自動のバージョンアップが commit できなかった。

origin の固定が新しい場合は、知らせに従って `git pull --ff-only` を打ちます。
ハーネスは、バージョンアップの直前に origin の既定の branch を `git fetch` して確認します。
この `git fetch` は端末で問い合わせをせず、20 秒で打ち切ります。届かないときは、手元の `origin/<branch>` を読みます。

## 自動のバージョンアップの commit ができないとき

commit 前の検査が失敗したときや、時間の上限に達したときは、ハーネスがバージョンアップの変更をステージごと戻します。
clone はバージョンアップ前の状態になるので、`git pull` できます。

知らせには、失敗した内容・変更を戻したこと・手で行う方法が出ます。理由の全文は `.git/agents-harness-auto-update.log` に残ります。
同じバージョンは、次のセッションの開始時には試しません。新しい Release が出ると、また試します。

手で行うときは、commit 前の検査が通る状態にしてから、`harness sync --to <tag>` を打ちます。

戻し方が変わる場合が 2 つあります。

- バージョンアップの前から変更があったファイルは、ステージだけを戻し、作業ツリーは変えません。新しいバージョンが届け始める場所に、自分のファイルがあった場合です。
- `.git/index.lock` があるなどの理由で戻せないときは、ステージしたまま残します。残ったファイルは知らせに出ます。

## ステージに失敗したとき

`.git/index.lock` があるなどの理由で `git add` に失敗することがあります。
そのときは、`harness sync`・`harness template apply` の「次にすること」に出る `git add` の行を打ちます。

## バージョンの固定のファイルが衝突したとき

バージョンの固定のファイル（mise の conf.d に置いたもの）に衝突の印（`<<<<<<<`）が入っても、guard は動きます。
`git rebase --abort`・`git rebase --skip`・`git merge --abort`・`git status` は実行できます。

固定のファイルは、エージェントが直接直すことができません。
衝突した commit が自動のバージョンアップの commit なら、`git rebase --skip` で飛ばすと、origin の固定が残ります。
この直し方は、セッションの頭の知らせと `harness doctor` の T13 にも出ます。

## 古い実行ファイルが PATH に残っている間

長く動いているセッションは、起動した時の `PATH` を使い続けます。`mise activate` は、固定したバージョンの置き場を `PATH` の先頭に入れます。
そのため、バージョンアップの後も、そのセッションで名前 `harness` を打つと、起動した時の古い実行ファイルが動きます。
hook は bootstrap を通るので、固定したバージョンで動きます。

`harness version` の「起動している package」の行と `harness doctor` の T17 は、名前で打つ実行ファイルが固定と違うことを知らせます。
`PATH` に残っている実行ファイルのバージョンは、`/proc/<pid>/environ` の `PATH` で確認できます。

新しいバージョンの `harness` は、名前で打つと、その clone の bootstrap へ同じ引数で引き継ぎ、そのことを 1 行で知らせます。

- bootstrap は `.agents/harness/bin/bootstrap` です。ハーネスのリポジトリでは `src/agents_harness/bin/bootstrap` です。
- 固定と同じバージョンなら、引き継ぎはなく、何も変わりません。
- `version`・`hook`・`--version`・`--help` は引き継ぎません。

引き継ぎ機能の無い古いバージョンが `PATH` に残っている場合は、次のどちらかを行います。配布済みの実行ファイルは変更できないためです。

- `.agents/harness/bin/bootstrap <下位コマンド>` の形で打ちます。
- `.agents/harness/bin/bootstrap restart --resume` でセッションを再起動します。再起動後の `PATH` には、その時の固定したバージョンが入ります。

引き継ぎの決定は
[docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)
にあります。

## 新しく起動した Worker のペインの PATH

ペインの `PATH` には、起動した時点で clone が固定しているバージョンの実行ファイルが入ります。
Worker の clone の固定が古いまま、次のコマンドでペインを開くと、固定を後で上げても、名前 `harness` は古い実行ファイルで動きます。

- `harness workers add`
- `harness start`
- `harness restart --worker <番号> --new`

古い実行ファイルに `tasks` が無いと、割り当ての文にある `harness tasks report` が「知らない下位コマンド: tasks」で失敗します。

固定が v2.39.0 より古い clone には、この 3 つのコマンドはペインを開きません。v2.39.0 は、名前で打ったコマンドを引き継ぐ最初のバージョンです。
コマンドは、clone・固定・直し方を出して終わります。`--check` も同じです。`harness restart --resume` は、この条件では止まりません。

直すには、その clone で `git pull --ff-only` を打って固定を上げ、もう一度コマンドを打ちます。
打つのは、その clone のセッションか人です。Organizer はほかの clone を変更しません。その clone に動いている Worker がいれば、その Worker に打たせます。

固定が v2.39.0 以上の clone では、固定を後で上げても、名前で打ったコマンドは固定したバージョンへ引き継がれます。

固定が古いまま開いてしまったペインの `PATH` は、固定を上げても変わりません。そのペインでは bootstrap の形で打つか、固定を上げた後に再起動します。

担当の記録が「作業中」のまま残ることがあります。Worker が `harness tasks report` を打てず、`harness message` で報告した場合です。
この担当は、Organizer が `harness tasks withdraw` で終えます。`harness tasks accept` は、報告の無い担当を受け付けません。

この動きの決定は
[docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](./decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)
にあります。
