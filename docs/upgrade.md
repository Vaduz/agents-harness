# バージョンアップ

[English](./en/upgrade.md#upgrading)

ハーネスを入れたリポジトリ（以下「入れたリポジトリ」）と、端末の CLI を新しいバージョンにする手順をまとめます。
入れ方は [docs/install.md / ハーネスのインストール](./install.md#ハーネスのインストール)にあります。

バージョンアップの対象は 3 つで、更新の仕方がそれぞれ違います。

| 対象 | 何が変わるか | 更新の仕方 |
| --- | --- | --- |
| 入れたリポジトリで固定したバージョン | ハーネスのファイル（bootstrap・git の hook・ハーネスの文書・skill・役割文・配線）とバージョンの固定 | push の形では Claude のセッションの開始時の自動のバージョンアップ、PR の形（既定）では Organizer の PR。どちらでも `harness sync --to` |
| seed | README・`AGENTS.md`・設定の雛形など、入れたリポジトリが育てるファイル | `harness install` か `harness template apply` |
| 端末の CLI | リポジトリの外で起きる `harness`（リポジトリを用意するときの `harness init`） | `mise use -g` |

# バージョンアップの前に読むもの

バージョンアップする人がすること（何が見えるか・何をするか）は、各 Release の本文（英語）の「After upgrading」にあります。
バージョンアップの前にすることがある Release は、「Before upgrading」にも書きます。一覧は
[Releases](https://github.com/Vaduz/agents-harness/releases) です。
複数のバージョンをまとめて上げるときは、固定しているバージョン（`harness version`）より後の Release の本文を全部読みます。
次のコマンドは、それを古い順に出します。`from` を、固定しているバージョンの tag にします。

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

# 自動のバージョンアップ

自動のバージョンアップの形は、設定 `[tasks] flow` で変わります。

PR の形（既定）では、どの clone も、セッションの開始時に自動ではバージョンアップしません。新しい Release があることを
知らせるだけで、何も書かず、commit もしません。Organizer が、担当を受け入れた後に新しい Release を確認し、branch で
`harness sync --to <tag>` を打って commit し、PR を出して自分で merge します。Worker の clone は、次の担当の始めに既定の
ブランチを取り込んで受け取ります。Organizer を置かないリポジトリでは、持ち主が同じように PR で取り込みます。
`auto_update = false` のときは、Organizer はユーザの指示があるときだけ取り込みます。
（→ [docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）

ここから下は、push の形（`[tasks] flow = "push"`）です。

Claude のセッションの開始時に、ハーネスが最新の Release へ自動でバージョンアップし、変わったファイルだけを
commit します（push はしません）。バージョンアップしたと知らせを受けたセッションは、`.agents/harness/bin/bootstrap restart --resume` で再起動します。
hook の本体が変わるためです。名前で呼ぶ `harness` は、セッションを開始した時点の古いバージョンのままのことがあるので、固定したバージョンを起動する bootstrap の形で打ちます。

- 最新は、ユーザの mise の設定 `minimum_release_age` に従って選びます。既定では、Release を作ってから 24 時間たつまで
  自動ではバージョンアップされません。ユーザが global の設定でこの値を短くすれば、自動のバージョンアップもその分早まります。
- ハーネスが触るファイル（届けたファイル・配線・バージョンの固定）に未 commit の変更が在るときと、merge や rebase の
  途中では、バージョンアップせずに知らせるだけにします。
- origin の既定の branch の固定が、その clone の固定より新しいときも、バージョンアップせずに知らせるだけにします
  （commit もステージもしません）。上げる直前に、origin の既定の branch を `git fetch` してから読みます（端末では
  問い合わせず、20 秒で打ち切ります。届かなければ、手元の `origin/<branch>` を読みます）。知らせの「取り込むこと」に従って
  `git pull --ff-only` を打つと、固定は origin のものになります。
- commit できなかったとき（commit 前の検査が落ちる・上限に当たる）は、バージョンアップした変更を、ステージごと戻します。clone は上げる前の状態になり、`git pull` を
  止めません。知らせが、何が落ちたか・戻したこと・手で上げる方法を言い、理由の全文は `.git/agents-harness-auto-update.log` に残ります。同じバージョンは、次のセッションの
  開始では試さず、知らせるだけにします。新しい Release が出ると、また試します。手で上げるときは、commit 前の検査が通る形にしてから、`harness sync --to <tag>` を打ちます。
  上げる前から変更が在ったファイル（新しいバージョンが新しく届ける場所に、自分のファイルを置いていたとき）は、作業ツリーに触れず、ステージだけを戻します。
  戻せなかったとき（`.git/index.lock` が在るなど）は、ステージしたまま残し、知らせが残ったファイルを言います。

# すぐバージョンアップする

`harness sync --to <tag>` で tag を明示します（tag を省いた形などの引数は、[docs/commands.md / sync](./commands.md#sync) にあります）。sync は、届けた・書き換えた・消したファイルを、パスを名指して `git add` でステージして終わります（commit はしません。
sync の前からステージしていた変更と、ステージしていない編集には触れません）。「次にすること」が、ステージしたファイルの数を
言います。`git diff --cached` で中身を確認してから commit します。ステージに失敗したとき（`.git/index.lock` が在るなど）は、
「次にすること」に出る `git add` の行を打ちます。
git add と commit は、それぞれ単独のコマンドで打ちます。バージョンの固定のパスを for などに渡したり、宛先が変数のリダイレクトを
付けたりすると、固定を守る guard が止めるためです。

# 自動のバージョンアップを止める

`.config/agent-harness.toml` に `[harness]` と `auto_update = false` を書きます。新しい Release があることは、引き続き知らせます。
PR の形では、もともと自動ではバージョンアップしないので、この値は Organizer が取り込むかどうかだけを決めます。

# clone を複数使うとき

PR の形では、clone はバージョンアップの commit を作りません。固定は、Organizer の PR が merge された後の既定のブランチを取り込んで受け取ります。

push の形では、それぞれの clone が、origin の固定と同じか、origin の固定より新しい固定へ上げる commit を作ります。main は rebase で取り込みます。
先に main に入った同じ中身の commit と重なる自分の commit は、git が落とします。固定を origin が先に上げた clone（遅れた clone）は、
origin の固定のほうが新しいので上げず、知らせるだけです。origin を取り込めば、固定は origin のものになります。

バージョンの固定のファイル（mise の conf.d に置いたもの）に衝突の印（`<<<<<<<`）が入った clone でも、guard は動きます
（`git rebase --abort`・`git rebase --skip`・`git merge --abort`・`git status` は通ります）。固定のファイルはエージェントが直接直せないので、
衝突した commit が自動のバージョンアップの commit なら `git rebase --skip` で飛ばすと、origin の固定が残ります。セッションの頭の知らせと
`harness doctor` の T13 が、この直し方を言います。

新しいバージョンで足された設定のキーは、全部の clone がそのバージョンへ上がった後に書きます。前のバージョンの `harness doctor` は、
知らないキーを T02 の defect にします。

# codex の hook を信頼し直す

sync で `.agents/hooks.json` が変わったときは、codex を次に起動したら hook の review で信頼し直します。中身が変わると
Codex は信頼の hash が合わず review を求め、信頼しないと Codex では guard が動きません。信頼し直すまで、Codex のセッションは送り箱の
メッセージを届けず、保留したメッセージの通知も受け取りません。

# seed の更新を受け取る

seed はリポジトリの持ち物で、ハーネスをバージョンアップしても（セッションの開始時の自動のバージョンアップでも）変わりません。
更新は次のどちらかで受け取ります。

- `harness install` — 固定したバージョンを入れた後に、そのバージョンに同梱した seed を当てます。
- `harness template apply --check` で単位ごとの結果を見てから、`harness template apply` を打ちます。

`harness template apply` は、書き終えた後に、置いた・上書きした・当てたファイル、`--resolved` で記録したファイル、書いた記録を、
パスを名指して `git add` でステージして終わります（commit はしません。apply の前からステージしていた変更と、ステージして
いない編集には触れません。当てられずに飛ばしたファイルと、`tmp/` の下に出した結果はステージしません）。「次にすること」が、
ステージしたファイルの数を言います。`git diff --cached` で中身を確認してから commit します。ステージに失敗したとき
（`.git/index.lock` が在るなど）は、「次にすること」に出る `git add` の行を打ちます。`--check` は何もステージせず、ステージする
パスを一覧に出します。`harness install` が当てた seed も、同じようにステージされます（commit はしません）。

当て方（手を入れた seed のマージ、要らない単位を断る、当てられなかったファイルを記録する）は、
[docs/commands.md / template](./commands.md#template)（`harness template -h` の出力）にあります。

バージョンによっては、seed をやめて、ハーネスが管理するファイルに替えたり、なくしたりします。そのときの sync は、前に seed として
置かれた写しのうち、手を入れていないもの（ハーネスが置いたままのもの）を消します。手を入れた写しと、リポジトリが自前で育てた同じ名前の
ファイルと、その seed の単位を断ったリポジトリの写しは、書き換えも削除もせず、sync の一覧の「前の seed の写しで、手を入れてあるか、単位を断ってあるもの」に出します。要らなければ手で消します。

依存の脆弱性の確認は、リポジトリの設定（Dependabot alerts と security updates）に任せます。有効かどうかは `harness doctor` の
GH が GitHub から読みます（読むだけで、有効にはしません）。管理下の workflow（`.github/workflows/harness-checks.yml`）を置きたくない
リポジトリは、設定の `[github] workflows = false` にします（次の sync が消します）。

`harness install` は、seed を当てた記録（.config/agent-harness-template.toml）が無いリポジトリと、CI の中（環境変数 CI か
GITHUB_ACTIONS が true など）と、Claude Code のクラウドのセッション（環境変数 CLAUDE_CODE_REMOTE が true）では当てません。`harness install` はエージェントが確認なしに打てるので、記録が無いリポジトリの 1 回目（無い
seed を全部置きます）は、人が `harness template apply --check` で見て、要らない単位を断ってから `harness template apply`
を打ちます。`harness init` で作ったリポジトリには記録があります。

tmux の配置（`.agents/harness/tmuxp.yaml`）はハーネスの持ち物で、バージョンアップのたびに新しい中身になります。
`.config/tmuxp.yaml` があると、`harness start` はそちらを読みます。ハーネスが seed として置いた `.config/tmuxp.yaml` は、手を入れて
いなければ sync が消します。手を入れた写しと、seed の tmuxp の単位を断っているリポジトリの写しは消さず、「次にすること」に消してよい
旨を出します。ハーネスの配置に替えるときは、その写しを消してから `harness start` を打ちます。
自前の配置の起動の行が、バージョンアップで消えたファイルのパスを名指しているときは、sync が「次にすること」にその旨を出します
（自動のバージョンアップでは、成功の知らせの末尾に同じ項を出します）。

# CLI をバージョンアップする

ユーザの端末で `mise use -g github:Vaduz/agents-harness@<バージョン>` を打ちます。リポジトリの外で起きる CLI（リポジトリを用意するときの
`harness init`）を新しいバージョンにするためです。リポジトリの中で起きるバージョンは変わりません。

バージョンを省いた `harness init` は、この CLI が古くても、最新の Release を固定してその版の seed を当てます。
CLI を先にバージョンアップしなくても、新しいリポジトリは最新で入ります（`--version <tag>` で固定するバージョンを決めることもできます）。
最新の Release のほうが起動している CLI より古いとき（公開から日が浅い Release を使わない設定で、新しい Release が隠れているなど）は、下げずに、
起動している CLI のバージョンを固定します。

# 遅れたセッションの自動の再起動

`harness watch` は、CLI（`claude`・`codex`）を新しくした後も古いバージョンで動き続けているセッションを、5 分 idle が続いた時点で、
会話を続けて自分で再起動します。対象は、その watch のリポジトリ（その clone と、隣の Worker の clone）のセッションで、
Claude と Codex の両方です。既定で有効です。
すでに動いている `harness watch` は、起動し直すまで、起動した時のバージョンのふるまいのままです。

- 止めるのは `.config/agent-harness.toml` の `[watch]` の `sessions_auto_restart = false`。`harness watch --once` は再起動しません。
- 再起動は、入力欄に書きかけの文があるセッション、保留のメッセージがあるセッション、役割が無く再起動で失う起動時のフラグがあるセッション、
  ペインの起動コマンドが `claude` か `codex` を起動する行を含むセッション（`zsh -ic "claude …; exec zsh"` の形。再起動すると、そのコマンドが役割の環境変数なしで実行し直されます）、
  busy・waiting の（背景の shell・monitor・subagent が動いている間を含む）セッションを見送り、理由をイベントログに出します。
  起動コマンドの見送りは、ペインを対話シェルで起動し直して起動の行を打つ形にすると、次の見直しで再起動します
  （→ [src/agents_harness/docs/multi-agent.md / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)）。
- 担当が終わった Worker は、この自動の再起動とは別に、Organizer が `harness restart --worker <番号> --closed` を打つと、既定（`worker_on_close = "auto"`）では、
  その Worker の CLI のバージョンが導入済みより遅れていればペインを建て直し（Remote Control のセッションを新しくして、スマートフォンへ新しいセッションの通知を送る）、
  遅れていなければ `/clear` で会話だけを新しくします（遅れているかを決められないときも `/clear`）。遅れの判定は、この節の watch と同じです。担当の終わりに遅れを直すので、
  遅れた Worker が、担当の終わりの後に、もう 1 回、watch の再起動を受けることは起きにくくなります。いつも `/clear` にするには、`.config/agent-harness.toml` の
  `[harness]` に `worker_on_close = "clear"` を、いつも建て直すには `"restart"` を書いて commit します（キー `restart_worker_on_close` も読みます）。
- 再起動すると、古いプロセスの中の、notify_when_idle の予約は届かなくなります。見に行く側が、通知を待たずに起動時刻を見ます
  （→ [src/agents_harness/docs/multi-agent.md / 判断の落とし穴](../src/agents_harness/docs/multi-agent.md#判断の落とし穴)）。

# 古い実行ファイルが PATH に残っている間

長く動いているセッションは、起動した時の `PATH` を持ち続けます。`mise activate` は固定のバージョンの置き場を `PATH` の先頭に入れるので、
バージョンアップの後も、そのセッションの中で名前 `harness` で打つコマンドは、起動した時の古い実行ファイルで動きます
（hook は bootstrap を通るので、固定のバージョンで動きます）。`PATH` に残っている実行ファイルのバージョンは、`/proc/<pid>/environ` の `PATH` で見られます。

- 引き継ぎを持つバージョンの `harness` は、名前で打っても、その clone の bootstrap（`.agents/harness/bin/bootstrap`。ハーネスのリポジトリでは
  `src/agents_harness/bin/bootstrap`）へ同じ引数で引き継いで実行し、引き継いだことを 1 行で知らせます。固定のバージョンと同じなら、何も変わりません。
  `version`・`hook`・`--version`・`--help` は引き継ぎません
  （→ [docs/decisions/sync.md / 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./decisions/sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)）。
- 引き継ぎを持たない古いバージョンが `PATH` に残っている間は、引き継がれません。既に配ったバージョンの実行ファイルは変えられないためです。
  `.agents/harness/bin/bootstrap <下位コマンド>` の形で打つか、セッションを再起動します（`.agents/harness/bin/bootstrap restart --resume`）。
  再起動すると、新しいセッションの `PATH` は、その時の固定のバージョンになります。
- `harness version` の「起動している package」の行と、`harness doctor` の T17 が、名前で打つ実行ファイルが固定と違うことを知らせます。

# 新しく起動した Worker のペインの PATH

新しく起動したペインも、起動した時点の clone の固定したバージョンの実行ファイルを `PATH` に持ちます。前から在る Worker の clone の固定が古いまま
`harness workers add`・`harness start`・`harness restart --worker <番号> --new` でペインを開くと、clone の固定が後で上がっても、そのセッションの
名前 `harness` は古い実行ファイルで動きます。古い実行ファイルが `tasks` を持たないと、割り当ての文の `harness tasks report` が「知らない下位コマンド: tasks」で落ちます。

- 固定が v2.39.0（名前で打ったコマンドを引き継ぐ最初のバージョン）より古い clone には、この 3 つのコマンドがペインを開かずに止まり、clone と固定と直し方を言います。
  その clone で `git pull --ff-only` を打って固定を進めてから、もう 1 度打ちます（`--check` も同じに止まります）。打つのはその clone のセッションか人で、
  命令を打った Organizer は他の clone を進めません。その clone に動いている Worker が居れば、その Worker に打たせます。`harness restart --resume` は止めません。
- 固定が v2.39.0 以上の clone は、今までと同じです。固定が後で上がっても、名前で打ったコマンドは固定のバージョンへ引き継がれます（前の節）。
- 止まる前に開いたペインの `PATH` は変わりません。前の節のとおり、bootstrap の形で打つか、clone の固定を進めた後に再起動します。
- 担当の記録が「作業中」のまま残ったとき（Worker が `harness tasks report` を打てず、`harness message` で報告したとき）は、Organizer が `harness tasks withdraw` で終えます。
  `harness tasks accept` は、報告の無い担当を断ります。

（→ [docs/decisions/sync.md / 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](./decisions/sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)）

# バージョンアップの後の確認

`harness version` で固定したバージョンと入ったバージョンを、`harness doctor` で効いているものと効いていないものを見ます。
役割文は起動の時に読み、配線の変更には起動し直すまで効かないものがあります。動いているセッションは、再起動してください。
