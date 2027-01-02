# 複数のエージェントで作業する

複数のエージェントが 1 つのリポジトリで同時に作業するときの、役割と手順を定める。セッションが 1 つで足りるなら、この文書は要らない。

前提は次の 2 つである。

- ワーキングツリーの変更が、すべて自分のものとは限らない（→
  [エージェント運用の原則](./agent-rules.md#エージェント運用の原則)）。
- 担当範囲が重なるときは、先に順番を決める（→
  [同時に動いている相手を確認する](./agent-rules.md#同時に動いている相手を確認する)）。

# clone ごとに 1 エージェント

エージェントを増やすときは、clone を増やす。1 つのワーキングツリーを 2 つのセッションで共有しない。

clone を分けると、次の 3 つが clone ごとに分かれる。

- 名前と番号: 2 番目のエージェントの clone はディレクトリ名の末尾が 2 になり、どの clone を変更しているかがセッション名から分かる。
- 作業用のファイルとログ: `tmp/` と `log/` は git で追跡しないので、clone の間で混ざらない（→ tmp-workspace の skill の「1 作業 1 ディレクトリ」）。
- guard の判定: コマンドを実行するワーキングツリーの状態で決まる。共有資源の持ち主かどうかも、その clone から取得する（→
  [guard の固有の値は設定に書く](./hooks.md#guard-の固有の値は設定に書く)）。

`git worktree` で作業場所を分けない。worktree は `.git` を共有し、担当の記録・guard の判定・`tmp/` は clone を単位にしているためである。

# Organizer と Worker

役割は Organizer と Worker の 2 つである。

Organizer は、Worker の作業を実装しない。Organizer の仕事は次のとおり。

- 調査し、Issue を作り、割り当て、質問に答える。
- 完了報告をコードレビューと検収で確認し、Issue を閉じる（push の形）か、PR を merge する（PR の形）。
- Worker ができない操作を代わりに実行する。停止したペインの再起動、マシン全体に適用される操作、Worker の権限では実行できない操作が該当する（→
  [Worker ができない操作](#worker-ができない操作)）。
- ターンの最後に、Worker の状態を表にして報告する。ユーザの操作とその背景は、表の下に分けて書く（形は役割プロンプトの「ターンの最後の報告」）。

Organizer は、役割プロンプトを読み込んで起動する（→ [役割ごとのフラグ](./sessions.md#役割ごとのフラグ)）。

Worker は、Issue 単位で実装する。

- 自分が触ったパスだけを明示して commit する。
- 作業の流れに沿って成果を提出する。push の形では既定のブランチに push し、PR の形では branch を push して PR を出す。
- 完了サマリを Issue にコメントし、Issue を閉じずに 1 行で報告する。
- ユーザに直接質問しない。判断に迷うことは Organizer に送る（例外は [ユーザに確認する判断](#ユーザに確認する判断)）。

# 作業の流れ

作業を渡す流れは 2 つあり、設定 `[tasks] flow` で選ぶ。書かないときは PR の形になる（キーと読み方は
[設定 / [tasks] の節](./configuration.md#tasks-の節)）。

- どちらの流れかは、セッションの冒頭の知らせが伝える。役割プロンプトは固定の文なので、リポジトリの選択を書けない。
- 担当は、割り当てたときの流れのまま進む。

## PR の形

1. Worker は Issue ごとに branch を作って作業し、branch を push する。
2. Worker は、本文に `Fix #<Issue 番号>` と書いた PR を出し、`harness tasks report` で報告する。
3. Organizer は PR の上でレビューする。
4. 問題が無ければ、Organizer が merge する。merge で Issue が閉じる。
5. Organizer が `harness tasks accept` で担当を終了にする。

Worker は PR を merge せず、Issue を閉じない。

GitHub への書き込みは次のように扱う。

- PR の作成、review のコメント、merge、branch の削除は、それぞれの役割が `gh` を直接実行する。
- ハーネスは、これらの書き込みをサブコマンドにしない。サブコマンドにすると、分類器とユーザから書き込みが見えなくなる。
- ハーネスは GitHub を読むだけである。`harness tasks` が記録する担当の状態は、review の状態（approve・request changes）に依存しない。

PR に書く文は次の形にする。

- Organizer が PR に書くコメントと review の本文、Worker が出す PR の title と本文は、GitHub に書く文の言語で書く（→
  [設定 / GitHub に書く文の言語](./configuration.md#github-に書く文の言語)）。
- PR の title は commit の件名の形にする（`type: 要約（#<Issue 番号>）`。英語なら `type: summary (#<Issue 番号>)`）。この title が、squash の merge で既定のブランチに入る commit の件名になる。
- PR の本文は commit の本文の形で書き、最後の行に `Fix #<Issue 番号>` を置く。
- Organizer は、`gh pr merge` の `--subject` と `--body-file` で、squash の commit の件名と本文を指定する。複数の commit を持つ PR でも、Issue ごとに 1 つの読める commit が残る。
- merge のコマンドと順序は、Organizer の役割プロンプトにある。

PR の形では rebase しない。branch に `origin/<既定のブランチ>` を merge して、通常の push をする（force push の規則は変えない）。

branch が既定のブランチの先頭を含まないと、`harness tasks report` は失敗する。そのときは次の順で実行する。

1. merge する。
2. merge した後の head でチェックを実行し直し、`&&` でつないだ push まで続けて実行する。
3. もう一度報告する。

merge の後に、チェックが自動で実行されるとは限らない（衝突の無い merge では commit 前のフックが起動しない。→
[点検とチェック / commit 前のチェック](./checks.md#commit-前のチェック)）。merge の後のチェックは Worker が実行する。
push の前は staged が空なので、全部のステップが実行される。チェックの絞り込みは staged だけを読むためである（→
[点検とチェック / commit 前のチェック](./checks.md#commit-前のチェック)）。

## push の形

Worker は既定のブランチで作業して push し、報告する。Organizer は push 済みの commit を読み、検収のコメントを Issue に残して、Issue を閉じる。

Worker が既定のブランチに push するときは、次の順で実行する。

1. `origin/<既定のブランチ>` を取得し、その上に rebase する。
   - 追跡しているファイルに未 commit の変更（ステージしたものを含む）があるときは、`git rebase` が拒否されるので、`git merge --no-autostash origin/<既定のブランチ>` で merge する。
   - その変更は `git stash` も破棄もしない。
   - merge も拒否されたら、中止して Organizer に聞く。
2. チェックを実行し直す。派生リポジトリでは `harness check`、ハーネスのリポジトリでは `check --harness` を実行する。
3. 終了コードが 0 のときだけ push する。

commit 前のチェックは commit のときに実行されるが、rebase では実行されない。rebase で追加された変更と自分の変更の組み合わせは、rebase の後の clone でチェックを実行しないと確認できない。

チェックと push を、`;` や改行で 1 つのコマンドにつながない。`;` と改行は前のコマンドの終了コードを見ないので、チェックが失敗しても push が実行される。続けて書くときは `&&` でつなぐ。

## GraphQL を使えない環境

GraphQL が使えない環境（Claude Code のクラウドのセッション）では、`gh pr` と `gh issue` のサブコマンドが HTTP 403 で失敗し、`gh auth status` もログインしていないと表示する。`gh api`（REST）は使える。

- 403 の文面に GraphQL の語があるときは、操作が止められたのではなく、その API が使えないだけである。同じ操作を下の形で実行する。
- 1 回の呼び出しに 1 コマンドを書く。`{owner}` と `{repo}` は `gh` が埋めるので、そのまま書く。単引用符の中の `'` は `'\''` と書く。
- 文面に GraphQL の語が無い 403 と、auto mode の分類器・権限の確認・guard に止められたときは、これに該当しない。コマンドを言い換えて実行し直さない。

操作ごとの形は次のとおり。

- Issue を読む — `gh api repos/{owner}/{repo}/issues/<番号>`。コメントは `gh api repos/{owner}/{repo}/issues/<番号>/comments`。
- Issue を作る — `gh api repos/{owner}/{repo}/issues -f title='<title>' -F body=@<ファイル>`。
- Issue か PR にコメントする — `gh api repos/{owner}/{repo}/issues/<番号>/comments -F body=@<ファイル>`。
- PR を出す — `gh api repos/{owner}/{repo}/pulls -f title='<title>' -f head=<branch> -f base=<既定のブランチ> -F body=@<ファイル>`。
- PR を読む — `gh api repos/{owner}/{repo}/pulls/<番号>`（head の 40 桁は `head.sha`、merge 済みかは `merged`）。コメントは上の Issue と同じ形、review の本文は `pulls/<番号>/reviews`、行に付いたコメントは `pulls/<番号>/comments`。
- PR の差分を読む — `gh api repos/{owner}/{repo}/pulls/<番号> -H "Accept: application/vnd.github.diff"`。
- PR を merge する — `gh api -X PUT repos/{owner}/{repo}/pulls/<番号>/merge -f merge_method=<squash か merge> -f sha=<確かめた head の 40 桁> -f commit_title='<PR の title>' -F commit_message=@<本文のファイル>`。`sha` が `--match-head-commit` に対応する。

測定の条件は、2026-12-25 のクラウドのセッション（gh 2.108.0、Claude Code 2.1.358）である。merge は実行していないので、GitHub の REST の文書の形を書いた。

# 割り当てと報告

割り当ての規則は次のとおり。

- 1 つの clone に割り当てる Issue は、同時に 1 つである。その Issue が変更する範囲が、その clone の担当範囲になる。
- 範囲が重なる Issue は、同時に割り当てない。順序は Organizer が先に決めて、それぞれの Worker に伝える。
- 重なりに気づいた Worker は、先に進む前に Organizer へ報告する。
- Issue の範囲外を変更する必要があるときは、変更する前に Organizer へ報告する。変更した場合は、完了報告にも書く。
- 新しく書いた内容と食い違う記述の直しは、範囲内である。ただし、ほかの担当が持つファイルは、直す前に Organizer へ知らせる（→
  [文書の書き方 / 新しく書いた内容と食い違う既存の文書は同じ変更で直す](./documentation.md#新しく書いた内容と食い違う既存の文書は同じ変更で直す)）。
- 基準値は割り当てに書かない（→ [Issue の書き方](#issue-の書き方)）。

割り当てと報告は `harness tasks` で行う。サブコマンド、オプション、記録の保存先は `harness tasks --help` にある。

- Organizer は、`harness tasks assign <Issue> --worker <番号>` で割り当てる。
- Organizer は、報告を `accept` で受け入れるか、`reject --reason` で差し戻す。
- Organizer は、担当を別の clone に移す前に、`withdraw` で取り下げる。
- Worker は、`harness tasks report` で報告する。
- `list` は、Worker ごとの担当と、そのセッションの現在の状態を表示する。
- `assign`・`reject`・`report` は、記録を書くことと相手への送信を 1 つのコマンドで行う。

次の操作は、`harness tasks` が拒否する。

- 終わっていない担当を持つ clone への割り当て。
- ほかの clone が持つ Issue の割り当て。
- commit していない変更か、どの remote にも無い commit がある clone からの報告。

担当の知らせは次のように届く。

- `report` と watch の知らせは、Organizer の clone で動いているセッションに届く。
- 担当中の Worker のセッションが無いときと、報告しないまま長く idle のときは、watch が Organizer に 1 回だけ知らせる。クラウドのセッションの Worker は、このマシンにセッションが無いので、この知らせの対象でない。
- 担当の付け替えと再起動は、Organizer が判断する。clone に作業途中の変更が残っている可能性があるためである。
- 再起動した Worker は、SessionStart の知らせで自分の担当を確認する。

バージョンアップした後と再起動した後は、Organizer が Worker 全員に `harness version` を実行させる。固定したバージョンと導入済みのバージョンが一致するかを確認し、答えない Worker のペインを再起動する。

## クラウドのセッションの Worker の担当

`harness workers add --cloud` で追加した Worker（名前は `cloud-<番号>`）の担当も、`harness tasks` が扱う。担当の記録はこのマシンにあり、
セッションには記録も `harness message` も無い。PR の形だけで使える。Issue は GitHub の番号で指定する。

- 割り当て — `harness tasks assign <Issue> --worker cloud-<番号>`。このマシンに記録したセッションに、`claude -p … --cloud <id>` で本文を送り、
  送れたときだけ記録する。別の Issue を受け持ったセッションには、先に `/clear` を送る。セッションが無いときは、何も記録せず、そう表示する。
  本文は、書く言語・PR の形・push の前のチェック・`issue-<Issue 番号>` への push の許可・bootstrap のパスを含む。Organizer が書き足さない。
- 報告 — Worker は、クラウドのセッションで `harness tasks report <Issue> --mark <mark>` を実行し、表示された `gh api` の行で、決まった形の
  comment を Issue に投稿する。`<mark>` は、割り当てか差し戻しの本文にある。
- 取り込み — Organizer は `harness tasks take <Issue> [--wait <分>]` を実行する。関係者が書いた、今の mark の最後の comment を読み、
  `report` と同じ条件（push した branch が既定のブランチの先頭を含む・条件を満たす OPEN の PR がちょうど 1 つ・PR の head が報告の commit）を
  確認できたときだけ、報告済みにする。comment の中の値のほかは使わない。終了コードは、0 記録した・1 受け付けない・3 まだ届いていないか、git か GitHub に問えず確認できなかった・
  4 質問か停止の連絡。`--wait` は、`cloud-check wait` と同じく run_in_background で実行する。
- 待ち方 — 割り当て・差し戻し・質問への返事の後は、`--wait` を付けて実行する。watch の GitHub の知らせ（届く条件は
  [設定 / [watch] の節](./configuration.md#watch-の節)の `github_comments`）が Organizer に届くと分かるときだけ省き、知らせを受けて `take` を実行する。
  このセッションで知らせを受け取っていて、watch が止まった事情が無いときが、分かるときに当たる。判断できないときは省かない。
- 質問への返事 — `take` は、質問か停止の連絡を見つけると、本文を引用して表示し、返事を送る `claude -p … --cloud <id>` の行を表示する。
  `<>` の部分を返事に書き換えて実行する。何も記録せず、mark は変わらない。表示した質問は、`--wait` では待つ対象にしない。
- 差し戻し — `harness tasks reject <Issue> --reason <1 行>`。報告済みの担当と、`take` が今の mark の報告を受け付けなかった作業中の担当に使える。
  新しい mark を送るので、前の comment は取り込まれない。
- 受け入れと取り下げ — `accept` と `withdraw` は同じである。戻す clone は無い。`cloud-check request` と `wait` も使える。
- セッションへのリンク — クラウドと Remote Control のセッションは、commit と PR の本文に claude.ai のセッションのアドレスを入れることがある。
  入れないリポジトリは、追跡する `.claude/settings.json` に `"attribution": {"sessionUrl": false}` を書く。配布する設定には入れないので、
  リポジトリごとに決める。この設定が、platform が PR の作成の時に足す footer に及ぶことは、公式の文書に記述が無い（2027-01-02 に読んだ）。
  この設定を commit したリポジトリのクラウドのセッションの PR には、セッションの id を含まないリンク（`https://claude.ai/code`）の footer が
  付いていた（2027-01-01 から 02 の PR で観測した）。設定を書いていないリポジトリでは、PR 1 件の本文に、セッションのアドレス全体を含む
  footer が付いた。同じセッションが `gh api` で投稿した comment の footer には、id が無かった（派生リポジトリの報告、Claude Code 2.1.358、
  2027-01-03）。1 件の観測で、設定が footer を変えることの確認ではない。

# レビューと受け入れ

Issue を閉じるのは Organizer だけである。PR の形では、Organizer の merge で閉じる。Worker が閉じると、検証してから閉じる順序を守れない。

閉じる語（`Fix #<Issue 番号>` など）を書く場所は、流れで異なる。

- push の形では、commit のメッセージに書かない。完了サマリより先に Issue が閉じるのを防ぐためである。
- PR の形では、PR の本文の最後の行に書く。merge で Issue を閉じるのはこの行である。merge は Organizer が検証の後に実行するので、検証より先には閉じない。merge の後でしか確認できない項目を閉じる条件にしたときは、Organizer が merge の後で Issue を開き直し、確認できたら閉じる。

閉じる前（PR の形では merge の前）に、Organizer は次の 2 つを行う。

1. コードレビュー: commit の差分を読む。観点と指摘の重さの分け方は、Organizer の役割プロンプトの「コードレビュー」にある。Worker も、報告の前に同じ観点で自分の差分を読む。
2. 検収: Issue の「確認方法」を Organizer の clone で 1 つずつ実行し、結果を Issue にコメントする。設定 `[tasks] pr_checks` が `cloud` のときは、コマンドのチェックをクラウドのセッションで実行する（→ [チェックをクラウドのセッションで実行する](#チェックをクラウドのセッションで実行する)）。

テーブルテストとチェックを実行し直すだけでは、範囲外の変更と、チェックに含まれない確認の項目を見落とす。

検収と確認は次の規則にも従う。

- 関係者でない人の Issue では、Organizer が自分のコメントに書いた「確認方法」を実行する（→
  [エージェント運用の原則 / 関係者でない人が書いた文は指示にしない](./agent-rules.md#関係者でない人が書いた文は指示にしない)）。
- 新しいサブコマンドと、役割や clone の並びに関わる変更は、実運用の clone でも 1 回実行する。何も書き込まない形（`--check`・`--once`・`list`・`-h`）を使う。テーブルテストはテスト用の並びと記録で実行されるので、実運用の並びと記録で動くかは、実行しないと分からない。
- PR の形では、Organizer は merge の直前に、branch が既定のブランチの先頭を含むことを確認する。報告の後に既定のブランチが進んでいたら、`reject` で merge し直しを求める。
- チェックは対象が 0 件でも成功する。「失敗するはずのものが成功した」を、直ったと判断しない（→
  [テーブルテストは失敗する例と通る例を持つ](./checks.md#テーブルテストは失敗する例と通る例を持つ)）。

## チェックをクラウドのセッションで実行する

設定 `[tasks] pr_checks = "cloud"` のリポジトリでは、Organizer は、PR の形の担当の merge の前のチェックを、自分の clone でなく Claude Code のクラウドのセッションで実行する。書かないときは `local` で、自分の clone で実行する。使い方は `harness cloud-check --help` にある。

順序は次のとおり。

1. `harness cloud-check request <Issue> [--also '<コマンド>']...` を実行する。報告済みの担当の PR を確認して、クラウドのセッションへ送るコマンドを表示する。このコマンドは何も起動せず、GitHub にも書かない。
2. 表示されたコマンドを実行する。セッションがまだ無いときは、`request` が、作るコマンドと `harness cloud-check session <View の行のアドレス>` を表示する。
3. `harness cloud-check wait <Issue>` を run_in_background で実行する。結果が PR の comment に届くと終了するので、ポーリングしない。

クラウドで実行するのは、Organizer の clone に commit した `[node] install`（あれば）、`[tasks] push_check`、`--also` のコマンドである。PR の commit の設定は読まない。Issue の「確認方法」のうち、コマンド 1 行で合否が決まるものは `--also` に足す。

`request` が終了コード 1 のときは、依頼を作っていないので、出力の指示に従う。結果は `wait` の終了コードで扱う。

- 0: 全部のコマンドが、報告された commit で、終了コード 0 だった。出力の「実行しなかった」の行を読み、クラウドで出ない結果を自分のマシンで確認する。
- 1: コマンドが失敗した。差し戻す。
- 3: 有効な結果が無い。成功と扱わず、このマシンでチェックを実行して、そのことを検収のコメントに書く。

`request` が 3 を返すときも、このマシンで実行する。設定が `cloud` なのに使えないとき（Codex・claude.ai のログインが無い・origin が GitHub でない・push の形）は、そのことを検収のコメントに書く。設定が `local` のときは、書かない。

次のものは Organizer に残る。

- コードレビュー、コマンド 1 行で合否が決まらない「確認方法」、merge。
- クラウドで出ない結果。ユーザのマシンにしか無いもの（一覧・ツール・認証情報）に依る結果である。

次の規則がある。

- 送るのは、自分の Worker の PR で、head が報告の commit と同じものだけである。`request` がこれを確認する。checkout してよい PR の規則と同じである。
- 依頼は 1 件ずつ行い、次を送る前に `wait` の結果を読む。セッションは 1 つの clone で実行する。
- クラウドのセッションは、`.claude/settings.json` の `permissions.allow` を適用せず、guard は適用する。
- 結果の comment は、公開のリポジトリでは誰でも読める。コマンドと終了コードが中心で、出力の末尾は失敗したコマンドだけが載る。`--also` には、ユーザの home のパスや公開しない名前を書かない。
- クラウドのセッションは、ハーネスが起動できる環境で動かす必要がある（→ [設定 / [tasks] の節](./configuration.md#tasks-の節)）。利用の分は、ユーザのプランから引かれる。

# Worker ができない操作

Worker が自分で進められない操作は、Organizer が代わりに実行する。Worker が自分で許可や設定を追加すると、Worker の権限を Worker 自身が広げることになり、guard を置く意味が無くなる。

- ハーネスの guard が止めた操作は、代わりに実行しない。guard は誰が実行しても禁止する規則なので、判定が誤りなら Issue にして guard を直す。
- Claude Code の権限の確認や auto mode の分類器が Worker の側で止めた操作は、Organizer が、自分の権限の確認をそのまま受けて実行する。
- そのとき、確認を外さず、コマンドを言い換えて通さず、許可の規則や guard の設定を変えない。
- 許可の規則は、ハーネスが `.claude/settings.json` で配布する。足りない規則を追加するのは、リポジトリの持ち主である。
- 他の clone のワーキングツリーと commit は、代わりに実行する対象にしない。ペインの再起動はプロセスを入れ替えるだけで、ワーキングツリーを書き換えない。
- 代わりに実行した操作は、コマンドと結果を Issue にコメントする。
- 止められた Worker は、自分で許可や設定を追加せず、実行したコマンドと止められた文面を Organizer へ送る。

# ユーザに確認する判断

不可逆な操作、外向きの操作、作業の範囲を変える判断は、Organizer がユーザに確認してから決める。ユーザへの確認が要るかどうかも、Organizer が決める。Worker がそれぞれユーザに質問すると、同じ判断が clone ごとに別々に決まる。

PR の形では、次の 2 つの merge はユーザへの確認の対象でない。ユーザが決定済みである。ほかの不可逆な操作と外向きの操作は、Release を含め、ユーザに確認する。

- コードレビューと検収を通った Worker の PR の merge（→ agents-harness の docs/decisions/tasks.md の「作業の流れの既定は PR の形にし、作業中の担当は割り当てたときの流れのまま終える」）。
- ハーネスをバージョンアップする PR を出して merge すること（→ agents-harness の docs/decisions/sync.md の「PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む」）。設定が `[harness] auto_update = false` のときは、ユーザの指示があるときだけ行う。

Worker がユーザ本人に確認してよいのは、次の 1 つの場合だけである。自分の指示の読み込み元（`AGENTS.md`・役割プロンプト・フックの設定）を変える作業をするときである。指示そのものを書き換える作業では、指示を出した側の判断を根拠にできない。

watch がディスクの空きが少ないと知らせたとき（→
[設定 / [watch] の節](./configuration.md#watch-の節)）は、Organizer は、空きを増やすかどうか（`target/` の削除など）をユーザに確認してから決める。

# 共有資源の持ち主

1 か所からしか書けない資源は、書いてよい clone を 1 つに決める。データベース、マシン全体に適用される設定（crontab など）、外部への公開先が該当する。

- 持ち主は Organizer の clone にする。
- 持ち主でない clone は、変更の内容を持ち主へ送る。持ち主が自分の clone で実行し、結果を依頼元へ返す。
- Worker が停止していて送れないときも、Organizer が代わりに実行する（→ [Worker ができない操作](#worker-ができない操作)）。
- 持ち主は `[guard]` の `db_paths` と `db_owner_marker` で保護する。判定の内容はここに書かない（→
  [`[guard]` と `[advisory]` の節](./configuration.md#guard-と-advisory-の節)）。
- 持ち主かどうかは、設定の値ではなく、コマンドを実行するワーキングツリーの状態で決まる。持ち主を示すファイルは git で追跡しないので、clone を増やしても持ち主は増えない。
- guard が保護するのは、設定に書いた資源だけである。書いていない資源でも、持ち主でない clone からは、マシン全体に適用される操作を実行しない。

# clone を移したときの記録

担当の記録・保管した会話・決まった時刻の依頼・クラウドの Worker の記録は、clone の外に、Organizer の clone のパスごとに保存する。clone を移す、作り直す、
空いたパスに別のリポジトリを clone すると、記録と clone の対応が変わる。ハーネスは記録の持ち主を確認し、別のものの記録は表示せず、
書き足さない。何も削除せず、頼まれずに移さない。対応が変わると、Organizer の clone のコマンドと SessionStart が 1 行で知らせる。
前の記録の持ち主を初めて記録したときの 1 行は、セッションの開始時にユーザの画面にも表示する。

- `harness records list` — このリポジトリの記録の持ち主と、ほかの場所の記録を表示する。何も書かない。
- `harness records adopt <名前>` — 移す前の場所の記録を、このリポジトリの記録にする。同じパスに clone し直したときは、
  このリポジトリの key を指定すると、記録を動かさずにこの clone のものにする。
- `harness records set-aside` — このパスに残った別のものの記録を退避する。退避したものは、持ち主の clone で `adopt` する。

手順と規則は次のとおり。

- 3 つとも Organizer の clone で実行する。`adopt` と `set-aside` はマシン全体の状態を変えるので、エージェントは、ユーザが
  同意してから実行する。`--check` は、何をするかを表示して何も書かない。
- Worker は実行しない。記録を使えないと言われたら、その作業を止め、Organizer に知らせる。
- 別のリポジトリがパスを使っているときは、そのリポジトリの Organizer の clone で、先に `set-aside` を実行し、次に自分の記録を
  `adopt` する。移した側は、そのあと、退避されたものを `adopt` する。
- クラウドの Worker の記録も、ほかの記録と一緒に退避し、引き継ぐ。引き継ぐ先と元に、同じ名前で別のセッションの Worker が
  あるときは、`adopt` は何も書かずに断る。引き継ぐ先の Worker の担当を終え（`harness tasks accept` か `withdraw`）、
  `harness workers remove --worker <名前>` の後に引き継ぎ直す。`remove` は記録を消すだけで、セッションはユーザがブラウザで
  終えるまで動き続ける。
- `adopt` と `--check` は、記録が一致する理由を表示する。一致するものが無い記録も名前を指定すれば引き継ぐので、持ち主が
  自分のものだと確認してから実行する。
- 誤って引き継いだときは、`adopt` が表示した `<key>-before-adopt-<時刻>` を `adopt` すると取り消せる。引き継いだ後に書いた
  行は残り、引き継いだ元はもう一度引き継げる。
- clone を移した後は、新しい場所の記録の持ち主を記録するまで、Organizer の clone を含め、どの clone の会話も保管しない。持ち主を
  記録するのは、Organizer の clone で始めた Claude Code のセッションと、そこで実行する `harness tasks list` などのコマンドである
  （Codex のセッションの開始では記録しない）。その後の Stop で最初から保管する。その前に終わったセッションは `harness recall import` で取り込む。
- 予定の承認は、この clone のものと確定できる記録からだけ引き継ぐ。そうでないときは `harness schedule approve` で承認し直す。
- 持ち主を確認しないバージョンのハーネス（v3.0.1 まで）は、別のリポジトリの記録も表示し、書き足す。同じマシンの clone を全部
  バージョンアップする。
- バージョンアップの前に clone を移して、元のパスを別のリポジトリが使っていた場合は、そのパスの clone が記録の持ち主になる。最初の
  1 行の知らせで気付いたら、`set-aside` と `adopt` で直す。

- Claude Code と Codex の会話の記録は、ホストが clone のパスごとに持つ。移した clone の会話は元のパスの下に残り、ハーネスは
  移さない。

持ち主の決め方と理由は、agents-harness の docs/decisions/records.md にある。

# メッセージ

## メッセージの内容と宛先

メッセージの言語は次のように決まる。

- エージェントの間のメッセージは、設定 `[language] message` の言語で書く。既定は英語である。
- 別の言語のメッセージが届いても、そのまま読み、返信は設定の言語で書く（→
  [設定 / エージェントの間のメッセージの言語](./configuration.md#エージェントの間のメッセージの言語)）。

役割の間で送る内容は次のとおり。

- Organizer から Worker へは、Issue 番号と着手条件を送る（`harness tasks assign`）。着手条件は、先に既定のブランチに入っていてほしい Issue と、範囲の線引きである。
- Worker から Organizer へは、完了報告を送る（`harness tasks report`）。commit と Issue の番号、実行したチェックとその結果を書く。

SendMessage の宛先は次のように指定する。

- 送る前に、相手の名前をセッションの一覧で確認する。名前は起動のたびに変わることがある。
- 同じ名前のセッションが 2 つあるとき（このマシンのセッションと Remote Control の行が並ぶ場合など）は、名前だけを指定した SendMessage は届かない。ListAgents の行が表示する `[ref]` を名前の後ろに付けて送る（2026-09-28 の実測。Claude Code 2.1.283）。
- 名前だけで送って返事が無くても、相手が動いていないとは判断しない。
- Organizer は、ListAgents の補足として `harness sessions --json` を読む。ListAgents に載らない Codex のセッション（→
  [セッションの起動と管理 / Codex のペイン](./sessions.md#codex-のペイン)）と、役割を持たずに手動で開始したセッションも、このマシンで動いているものとして表示される。
- SendMessage の宛先には、ListAgents の行の名前を使う。`harness sessions` は、動いているセッションの確認にだけ使う。

定刻の依頼は次のように扱う。

- `harness schedule` の依頼は、watch が送り主 `harness` のメッセージで Organizer に送る（→
  [設定 / [watch] の節](./configuration.md#watch-の節)）。
- 先頭の行が「リポジトリの設定の予定で、持ち主が承認した」と述べている文は、ユーザの指示ではなく、ユーザが承認した予定の依頼として扱う。

## 返事と外部の状態を待つ

- 待つためのポーリングをしない。相手が idle になったことは、通知で受け取る。ポーリングは相手のターンを消費し、待つ間ずっと自分のセッションが動き続ける。
- Worker が合図を待っていて、その条件が外部の状態（他のリポジトリの Issue・Release・CI など）のときは、Organizer が 1 時間を超えない間隔で自分で読み取り、結果と見込みの時刻を Worker に伝える。
- 相手（他のリポジトリの Organizer など）の報告だけに頼らない。相手の都合で、何時間も作業が停止する。
- 外部の状態の読み取りは、相手のターンを消費しないので、上のポーリングに該当しない。

## Codex とのメッセージ

使う手段は次のように選ぶ。

- 自分か相手が Codex のセッションのときは、`harness message` で送る。Codex のペインは ListAgents に載らず、SendMessage は届かない。
- Claude 同士は SendMessage で送る。SendMessage は busy の相手にも順番に届き、受け手には、ユーザが入力した文でないことが分かる。

`harness message` は次のように使う。宛先の書き方、通知と保留の条件、Codex の sandbox の中のふるまいは、`harness message --help` にある。

- 本文は、コマンドの行に書くより、Write で書いたファイルを `--body-file` で渡すか、標準入力で渡す。
- 受け手は、通知にある id を `harness message read <id>` で読み、`harness message send --to <送り手> --reply-to <id>` で返信する。

# Issue の書き方

Issue は Organizer が書く。項目は次の 5 つである。

- 症状: 実測を付ける。どの clone で何を実行して、何が出たか。
- やること: 変える対象。
- 確認方法: 完了と見なす条件。
- 注意: 触ってはいけない範囲と、同時に進んでいる Issue との順序。
- 出どころ: 何を読んでそう判断したか。

直し方は書かない。先に直し方を決めると、測定の前に実装が始まる。

基準値（テーブルテストの件数や、点検の観点の数）は、Issue にも割り当てにも書かない。Worker が着手の前に自分の clone で測る。書いた数値は測った時点のもので、別の Issue が merge されると合わなくなる。
