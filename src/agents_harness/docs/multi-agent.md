# 複数エージェントで回す

1 つのリポジトリを複数のエージェントで同時に回すときの形。セッションが 1 つで足りるなら
この文書は要らない。

前提は 2 つある。作業ツリーはエージェントのものではないこと（→
[エージェント運用の原則](./agent-rules.md#エージェント運用の原則)）と、担当範囲が重なるなら
先に順番を決めること（→
[同時に動いている相手を確認する](./agent-rules.md#同時に動いている相手を確認する)）。

# clone ごとに 1 エージェント

エージェントを増やすときは clone を増やす。1 つの作業ツリーを 2 つのセッションで共有しない。

- 名前と番号が一致する。2 番目のエージェントの clone はディレクトリ名の末尾が 2 になり、
  セッション名からどの clone を触っているかが読める。
- 一時作業領域と台帳が clone ごとに分かれる。`tmp/` と `log/` は追跡しない実体なので、clone を分けた
  時点で混ざらない（→ tmp-workspace の skill の「1 作業 1 ディレクトリ」）。
- 止める側の判定が、走らせている作業ツリーの事実で決まる。共有資源の持ち主かどうかもその clone から
  引くので、clone を分けた時点で判定も分かれる（→
  [guard の固有の値は設定に書く](./hooks.md#guard-の固有の値は設定に書く)）。

worktree で分ける形は採らない。作業ツリーは分かれるが `.git` が 1 つなので、ブランチと ref を
共有する。push の形（既定のブランチで作業して push する流れ）では、同じブランチを 2 か所で checkout できないため、
全員が既定のブランチで作業して push の順番だけを取り合う形と噛み合わない。PR の形（Issue ごとに branch を切って PR を出す流れ）では、
作業が branch に分かれるので checkout は取り合わないが、担当の記録・止める側の判定・`tmp/` と `log/` が clone を単位にしている（上の 3 つ）ので、
同じく clone を分ける形のままにする。

# Organizer と Worker

役割を 2 つに分ける。

- Organizer — Worker の作業は実装しない。調べる・Issue を作る・割り当てる・質問に答える・完了報告を
  コードレビューと検収で確認して、閉じる（push の形）か merge する（PR の形）。Worker ができないこと（停止したペインの再起動・マシン全体に
  効く操作・Worker の権限では通らない操作）は肩代わりして実行する。役割文を読み込んで起動する（→
  [役割ごとのフラグ](./sessions.md#役割ごとのフラグ)）。ターンの最後には、Worker の状態を表で、ユーザの操作とその背景を表の下に分けて報告する（形は役割文の「ターンの最後の報告」）。
- Worker — Issue 単位で実装する。触ったパスだけを明示して commit し、作業の流れに沿って届け（push の形は既定のブランチへの push、PR の形は branch の push と PR）、
  完了サマリを Issue にコメントし、閉じずに 1 行で報告する。ユーザへ直接聞かず、判断に迷うことは Organizer へ送る。

作業を渡す流れは 2 つあり、設定の `[tasks] flow` で選ぶ（書かなければ PR の形。キーと読み方は
[設定を埋める / 作業の流れは [tasks] で選ぶ](./configuration.md#作業の流れは-tasks-で選ぶ)）。
役割文は固定の文で、リポジトリがどちらを選んだかを言えないので、セッションの頭の知らせが言う。担当は、割り当てたときの流れのまま進む。

- PR の形 — Worker は Issue ごとに branch を切って作業し、branch を push して、本文に `Fix #<Issue 番号>` と書いた PR を出し、`harness tasks report` で報告する。
  Organizer は PR の上でレビューし、問題が無ければ merge する。merge で Issue が閉じ、`harness tasks accept` が担当を終える。Worker は PR を merge せず、Issue を閉じない。
- push の形 — Worker は既定のブランチで作業して push し、報告する。Organizer は push 済みの commit を読み、検収のコメントを Issue に残して、自分で閉じる。

PR の形の GitHub への書き込み（PR を開く・review の comment・merge・branch を消す）は、役割が `gh` を自分で打つ。ハーネスの下位コマンドには包まない
（分類器とユーザから、書き込みが見えなくなるため）。ハーネスは GitHub を読むだけで、`harness tasks` の記録（担当の状態）は review の状態（approve・request changes）に頼らない。
Organizer が PR の上で書く comment と review の本文、Worker が出す PR の title と本文は、GitHub に書く文の言語（`[language] github`。書かないときはリポジトリの言語）で書く（Issue のコメントと同じ。`harness message` の本文は `[language] message` の言語のまま）。
PR の title は commit の件名の形（`type: 要約（#<Issue 番号>）`。英語なら `type: summary (#<Issue 番号>)`）で、squash の merge で既定のブランチに入る commit の件名になる。本文は commit の本文の形で書き、最後の行に `Fix #<Issue 番号>` を置く。
squash の commit の件名と本文は、Organizer が `gh pr merge` の `--subject` と `--body-file` で明示するので、複数 commit の PR でも、Issue ごとに 1 つの読める commit が残る。
Organizer の merge の手順（コマンドと順序）は、Organizer の役割文にある。

GraphQL を断られる環境（Claude Code のクラウドのセッション）では、`gh pr` と `gh issue` の下位コマンドが HTTP 403 で落ち、`gh auth status` もログインしていないと言う。`gh api`（REST）は通る。
403 の文面が GraphQL を名指すときは、操作を止められたのではなく、その API が使えないだけなので、同じ操作を次の形で打つ（1 回の呼び出しに 1 コマンド。`{owner}` と `{repo}` は `gh` が埋めるので、そのまま書く。単引用符の中の `'` は `'\''` と書く）。
GraphQL を名指さない 403 と、auto mode の分類器・権限の確認・guard に止められたときは、これに当たらない。言い換えて打ち直さない。

- Issue を読む — `gh api repos/{owner}/{repo}/issues/<番号>`。コメントは `gh api repos/{owner}/{repo}/issues/<番号>/comments`。
- Issue を作る — `gh api repos/{owner}/{repo}/issues -f title='<title>' -F body=@<ファイル>`。
- Issue か PR にコメントする — `gh api repos/{owner}/{repo}/issues/<番号>/comments -F body=@<ファイル>`。
- PR を出す — `gh api repos/{owner}/{repo}/pulls -f title='<title>' -f head=<branch> -f base=<既定のブランチ> -F body=@<ファイル>`。
- PR を読む — `gh api repos/{owner}/{repo}/pulls/<番号>`（head の 40 桁は `head.sha`、merge 済みかは `merged`）。コメントは上の Issue と同じ形、review の本文は `pulls/<番号>/reviews`、行に付いたコメントは `pulls/<番号>/comments`。
- PR の差分を読む — `gh api repos/{owner}/{repo}/pulls/<番号> -H "Accept: application/vnd.github.diff"`。
- PR を merge する — `gh api -X PUT repos/{owner}/{repo}/pulls/<番号>/merge -f merge_method=<squash か merge> -f sha=<確かめた head の 40 桁> -f commit_title='<PR の title>' -F commit_message=@<本文のファイル>`。`sha` が `--match-head-commit` に当たる。

測った条件は、2026-12-25 のクラウドのセッション（gh 2.108.0、Claude Code 2.1.358）。merge だけは打っておらず、GitHub の REST の文書の形を書いた。

push の形で Worker が main に push するときは、origin/main を取り込んで rebase し、検査（派生リポジトリでは `harness check`、
ハーネスのリポジトリでは `check --harness`）を回し直し、終了コードが 0 のときだけ push する。commit 前の検査は commit の
ときに走るが、rebase は検査を回さないので、取り込んだ変更と自分の変更の組み合わせは、rebase の後の clone で回さないと
確認できない。検査と push を `;` や改行で続けて 1 つのコマンドに書かない。`;` と改行は前のコマンドの終了コードを
見ないので、落ちた検査の後でも push が走る（rebase の後の検査が落ちたまま push され、直しが入るまで
main の検査が落ちていた）。続けて書くなら `&&` でつなぐ。
PR の形では、rebase せず、branch に `origin/<既定のブランチ>` を merge して普通に push する（force push の規則は変えない）。
`harness tasks report` が、branch が既定のブランチの先頭を持つことを見て断るので、断られたら merge して、取り込んだ後の head で検査を回し直し、`&&` でつないだ push まで続けて打ち、もう一度報告する。
merge の後に自動で検査が回るとは限らない（git 2.43.0 で、ハーネスの `pre-commit` を置いた使い捨ての派生リポジトリで測った）。衝突の無い merge は、commit 前の hook を回さない。
衝突を解いて `git commit` で終えた merge は、`pre-commit` を回し、staged は取り込んだ変更と解いた分になる。fast-forward の merge は、どちらも回さない
（git には衝突の無い merge の後に回る `pre-merge-commit` があるが、ハーネスは届けない。Worker が打つ検査と重なり、staged は取り込んだ変更だけで、fast-forward と `--no-verify` では回らないため）。
だから merge の後の検査は Worker が打つ。何を回すかは、検査の絞り込みが staged だけを読むので、staged が空の push の前では全部の step になる
（→ [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）。
Organizer は merge の直前に同じことを見て、報告の後に既定のブランチが進んでいたら、`reject` で merge し直しを求める。

Issue を閉じるのは Organizer だけ（PR の形では、Organizer の merge が閉じる）。Worker が閉じると、「検証してから閉じる」という順序を Worker の側から
守れない（以前は Worker が閉じ、Organizer が後から検証していた。差が出ると閉じた Issue を
開け直すことになる）。閉じる語（`Fix #<Issue 番号>` など）を書く場所は、流れで違う。push の形では、commit のメッセージに書かない
（完了サマリより先に Issue が閉じるのを防ぐ）。PR の形では、PR の本文の最後の行に書く（merge で Issue を閉じるのがこの 1 行で、merge は検証の後に Organizer が打つので、先に閉じることが起きない）。

閉じる前の確認（PR の形では、merge の前の確認）は 2 つある。コードレビューでは、その commit の差分が Issue の範囲・設計の決定・判定表の
対・文書の更新と合うかに加えて、同じ決まりの写しを 2 か所に作っていないか、作ったなら結ぶものが在るかを読む（観点と指摘の重さの分け方は、Organizer の役割文の「コードレビュー」にある。
Worker は、報告の前に同じ観点で自分の差分を読む）。検収では、Issue の「確認方法」を Organizer の clone で 1 つずつ実行し、結果を
Issue にコメントで残す。判定表と検査を回し直すだけだと、範囲の外の変更と、確認方法のうち検査に載って
いない項目を見落とす。

新しい下位コマンドと、役割・clone の並びに関わる変更は、検収で、実運用の clone でも書かない形（`--check`・`--once`・`list`・`-h`）で
1 回打つ。判定表は、試験用に作った並びと記録の形で通るので、実運用の並びと実物の記録で動くかは、打たないと分からない。

Worker が自分では進められないことは、Organizer が肩代わりして実行する（ユーザの決定、2026-09-28）。
Worker が自分で許可や設定を足すと、Worker の権限を Worker 自身が広げることになり、止める側を置いた意味が
なくなる。そのため線引きを 3 つ置く。

- ハーネスの guard が止めた操作は肩代わりしない。guard は誰が打っても禁止の規則なので、判定が誤りなら
  Issue にして guard を直す。
- Claude Code の権限の確認や auto mode の分類器が Worker の側で止めた操作は、Organizer の権限の確認をその
  まま受けて実行する。確認を外す・言い換えて通す・許可の規則や guard の設定を変える、はしない。許可の規則は
  ハーネスが配線で届け、足りない規則を足すのはリポジトリの持ち主である。
- 他の clone の作業ツリーと commit は、肩代わりの対象にしない。ペインの再起動はプロセスを入れ替える
  だけで、作業ツリーは書かない。

肩代わりしたことは、コマンドと結果を Issue にコメントで残す。きっかけは、別のリポジトリの Worker が guard に
止められて restart を打てず、3 回のバージョンアップのあいだ再起動待ちのまま停止していたこと。Worker は自分では
動けず、Organizer は「実装しない・他のペインに触らない」の決まりから肩代わりしなかった。

割り当ての形は 3 つ。

- 1 つの clone に 1 つの Issue。同時に 2 本渡さない。その Issue が触る範囲が、その clone の
  担当範囲になる。
- 範囲が重なる Issue は同時に出さない。順序は Organizer が先に決めて、それぞれに伝える。
  重なりに気づいた Worker は、進める前に Organizer へ報告する。
- Issue の範囲外に手を入れる必要が出たら、入れる前に Organizer へ報告する。入れた場合は完了
  報告にも書く。新しく書いた内容と食い違う記述の直しは範囲の内だが、ほかの担当が持つファイルなら直す前に Organizer へ知らせる
  （→ [文書の書き方 / 新しく書いた内容と食い違う既存の文書は同じ変更で直す](./documentation.md#新しく書いた内容と食い違う既存の文書は同じ変更で直す)）。

割り当てと報告は `harness tasks` で行う。どの clone がどの Issue を持ち、今どの段階か（作業中・報告済み・終了）を、機械が、clone の外の追記だけの記録（`XDG_STATE_HOME` の下の
`agents-harness/tasks/<リポジトリ>/events.jsonl`）に持ち、記録を頭から読んで決める。Organizer が `harness tasks assign <Issue> --worker <番号>` で割り当て、報告を `accept` で受け入れるか `reject --reason` で差し戻し、
担当を付け替える前に `withdraw` で取り下げる。Worker が `harness tasks report` で報告する。`list` は、Worker ごとの担当とセッションの今の状態を出す。
`assign`・`reject`・`report` は、記録を書くことと相手へ伝えること（`harness message` の道）を 1 つのコマンドで行い、機械が次を断る: 終わっていない担当を持つ clone への割り当て（1 つの clone に 1 つの Issue）・
ほかの clone が持つ Issue への割り当て・commit していない変更かどの remote にも無い commit が在る clone の報告。伝えた後に記録を書けなかったときは、どの段まで済んだかと、記録だけを足す打ち方を出して止まる
（そのまま打ち直すと二重に届く）。打った側の役割は、`AGENT_ROLE` でも配置でもなく、打った clone と隣の clone で決める（同じリポジトリの隣の clone に、その clone の `max_workers` + 1 以下の番号（Worker の番号は 2 から数える）を付けた名前で、その隣の clone が Worker でなければ Worker）。Codex の Worker が sandbox の中から打つ `report` は、送り箱を通って記録される。
`report` と watch の知らせの宛先は、Organizer の clone の中の生きているセッション（役割 `organizer` のセッションが先、無ければその clone のルートで動くもの）で、役割を持たない手で起動したペインにも届き、別のリポジトリの Organizer には届かない（`harness message --to organizer` の意味は変わらない）。
担当中の Worker のセッションが無いとき、報告しないまま長く idle でいるときは、watch が Organizer に 1 回だけ知らせる。付け替えと再起動は Organizer が判断する（clone に作業途中の変更が残っているかもしれないため）。
再起動した Worker は、SessionStart の知らせで自分の担当を知る。理由は agents-harness の決定の記録 tasks「Worker の担当は clone ごとの追記だけの記録から読み、機械で見る」。
ディスクの空きが少ないとき（watch を起動した clone のファイルシステムの空きが全体の 10% 未満）は、watch が、そのリポジトリの Organizer に、送り主 `harness` のメッセージで 1 回だけ知らせる。事実（空き・全体・割合・線）だけを言い、ハーネスは何も消さない。空きを増やすかどうか（`target/` の掃除など）は、Organizer が、ユーザに確認してから決める。同じディスクを使う別のリポジトリには届かない。理由は agents-harness の決定の記録 architecture「watch はディスクの空きが少ないことを Organizer へ 1 回だけ知らせる」。
決まった時刻の依頼（`harness schedule`）は、watch が、設定の `[[schedule.items]]` のうち、マシンの持ち主が承認した定義だけを、送り主 `harness` のメッセージで Organizer に届ける。頭の 1 行が「リポジトリの設定の予定で、持ち主が承認した」と言う文は、ユーザの指示ではなく、ユーザが承認した予定の依頼として扱う。逃した回は最新の 1 回だけが届く。理由は agents-harness の決定の記録 schedule「決まった時刻の依頼は承認した定義だけを Organizer へ文として届ける」。

不可逆な操作・外向きの操作と、作業の範囲を変える判断は、Organizer が人に確認してから決める。
Worker がそれぞれ人に聞く形にすると、同じ判断が clone ごとに別々に決まる。ユーザへの確認が要るか
どうかも Organizer が決める。

例外は 1 つだけ置く。自分の指示の読み込み元（`AGENTS.md`・役割文・hook の配線）を変える作業では、
Worker もユーザ本人に確認してよい。指示そのものを書き換える作業では、指示を出した側の判断が
根拠にならない。

# 共有資源には持ち主を 1 つ決める

1 か所からしか書けないものは、書いてよい clone を 1 つ決める。データベース、マシン全体に効く設定
（crontab など）、外向きの公開先が該当する。

- 持ち主は `[guard]` の `db_paths` と `db_owner_marker` で守る。判定の中身はここには書かない
  （→ [止める側と止めない側](./configuration.md#止める側と止めない側)）。
- 持ち主かどうかは設定の値ではなく、走らせている作業ツリーの事実で決まる。印のファイルは追跡
  しないので、clone を増やしても持ち主は増えない。
- 持ち主でない clone は、変更の内容を持ち主へ送る。持ち主が自分の clone で実行して、結果を依頼元へ
  返す。
- 持ち主は Organizer の clone にする（役割文と同じ）。Worker が停止していて送れないときも、Organizer が
  肩代わりとして実行する（→ [Organizer と Worker](#organizer-と-worker)）。

# メッセージの流れ

- メッセージの言語 — エージェントの間のメッセージ（Organizer と Worker の間・リポジトリをまたぐ Organizer の間・割り当てと報告と
  差し戻しの本文）は、設定 `[language] message` の言語（既定は英語）で書く。`harness message send` の本文・SendMessage・
  `harness tasks report` の要約と本文・`harness tasks reject` の理由と本文が対象で、Issue・commit・文書・PR の title と本文と comment は対象でない。
  文書はリポジトリの言語で書き、ほかは `[language] github` の言語（書かないときはリポジトリの言語）で書く（ユーザへの応答の言語は別の設定 `[language] organizer_reply`・`[language] worker_reply`）。別の言語のメッセージが届いても、そのまま読み、返すときは届いた言語に合わせず、設定の言語で書く。ハーネスが
  組み立てる本文（`harness tasks assign`・`report`・`reject` が付ける文と、watch の知らせ）も同じ言語になる。通知の 1 行と、`harness message`・`harness tasks` の出力は、
  表示の言語に依らず英語で出る。Claude の役割を持つセッションには
  セッションの頭の知らせが値を言い、SessionStart の配線が無い Codex は、役割文とこの節で読む
  （→ [設定を埋める / エージェントの間のメッセージの言語は設定で決める](./configuration.md#エージェントの間のメッセージの言語は設定で決める)）。
- Organizer から Worker へ — Issue 番号と着手条件（`harness tasks assign`）。着手条件は、先に入っていてほしい Issue と、
  範囲の線引き。
- Worker から Organizer へ — 完了報告（`harness tasks report`）。commit と Issue の番号、回した検査とその結果。
- 相手の名前はセッションの一覧で確認してから送る。名前は起動のたびに変わりうる。
- 同じ名前のセッションが 2 つあるとき（このマシンのセッションと Remote Control の行が並ぶなど）は、名前
  だけの SendMessage は届かない。ListAgents の行が示す `[ref]` を名前の後ろに付けて送る（別のリポジトリの
  Worker の実測、2026-09-28。このマシンの Claude Code は 2.1.283）。
- Organizer は、ListAgents の補いに `harness sessions --json` を読む。ListAgents に載らない Codex のセッション（→
  [セッションの起動と管理 / Codex のペイン](./sessions.md#codex-のペイン)）や、役割の付かない手で開始したセッションも、このマシンで動いているものとして並ぶ。宛先に使うのは
  これまでどおり ListAgents の行で、`harness sessions` は動いているセッションを確認するために読むだけにする。
- 待つためのポーリングをしない。相手が空いたことは通知で受け取る。ポーリングは相手のターンを
  消費するうえ、待っている間ずっと自分のセッションが動き続ける。
- Worker が合図を待っていて、待ち条件が外部の状態（他のリポジトリの Issue・Release・CI など）なら、Organizer が
  1 時間を超えない間隔で自分で読み取って確認、結果と見込みの時刻を Worker に伝える。相手（他のリポジトリの
  Organizer など）の報告だけに頼ると、相手の都合で何時間も停止する（Worker 2 本が、派生リポジトリの
  Issue の直しの報告を何時間も待った）。外部の状態の読み取りは自分でできて、相手のターンを消費しないので、上の
  ポーリングには当たらない。
- 相手か自分が Codex のセッションのとき（Codex のペインは ListAgents に載らず、SendMessage は届かない）は、
  `harness message` で送る。`harness message send --to <宛先>` が本文を、マシンの全 clone で共有する置き場に書き、宛先が
  idle のときだけ、宛先のペインへ、メッセージの id と送り手だけを含む決まった 1 行を打つ。本文は打たない。受け手は
  その id を `harness message read <id>` で読み、返信は `harness message send --to <送り手> --reply-to <id>` で送る。
  宛先は `organizer`・`worker:<番号>`・会話の id の先頭 8 桁以上・正規の識別子（`harness sessions --json` の
  `identifier`）・ペイン id で書ける。宛先が idle でない（busy・waiting・shell・状態が分からない）・コピーモード・人が
  直近にキーを押したペインは、何も打たずにメッセージを保留にする。保留したメッセージは、宛先の Stop の hook が後で通知する:
  Claude には `harness hook message-wait`（配線は `asyncRewake`）、Codex には `harness hook message-stop`（配線は `async`）。
  - `message-wait` はターンの終わりごとに始まり、セッションごとに 1 つだけが待つ（宛先の `waiters/<識別子>.lock` を持つ。取れなければ
    何も出さずに 0 で終わる）。保留が現れると、通知の 1 行（複数なら 1 行ずつ）を標準エラー出力に出して終了コード 2 で終わり、
    Claude を動かす。idle の間はその場で、busy の間は進行中のターンの中で届き、AskUserQuestion のダイアログを開いている間は閉じた後に届く。
    待つ hook が居る Claude への `send` は、ペインに何も打たず、保留だけを書く。待つ上限は 8 時間で、過ぎると hook が終わり、
    以後は待つ hook の居ない場合と同じに、idle の宛先のペインへ打つ。
    配線の `timeout` は、この上限より長く取る（Claude Code は、`timeout` の無い hook を 600 秒で打ち切る。Claude Code 2.1.317・2026-11-03 の測定）。
  - ターンが API の失敗で終わると、Claude Code は Stop の代わりに StopFailure の hook を走らせる。`message-wait` はそこにも
    配線してあり、このときは待ち手にならず、間隔（続いた失敗の回数ごとに 1 分・5 分・15 分・1 時間）を待ってから、自分宛てで
    読んでいないメッセージ（保留と、通知したが読まれていないもの）の通知の行を出して終了コード 2 で終わる。セッションが busy か
    waiting の間は、動かすのを待つ。続けて 5 回目の失敗からは何も予定せず、ふつうに終わったターン（Stop）が回数を数え直す。
    眠る間は待ち手の lock を持たないので、idle の宛先への `send` はペインへ打つ。ユーザが中断したターンと、Codex の API の失敗は、
    この対象でない。
  - 非対話の実行（`claude -p` と、標準入力をパイプで渡した起動）は hook が終わるまで終了しないので、`message-wait` は待たない。
    ふつうに終わったターンの後は保留を 1 回だけ探し、StopFailure の後は何もしない。実行の間に届いたメッセージは実行を動かすので、
    ターンが 1 つ増え、テキストの出力が変わることがある。`--input-format stream-json` か `--sdk-url`（Remote Control）で起動したセッションと、非対話と判定できない
    セッション（`/proc` の無い macOS を含む）は、今までどおり待つ。
  - `message-stop` はターンの終わりに、自分の送り箱を届けてから、自分のセッションが idle になるのを待って（上限 10 分）、自分宛ての
    保留の通知の 1 行を自分のペインへ打つ。Codex の sandbox の中の `send` が残した件は、このとき `--to` を解決して置き場に書かれる。
    宛先を決められない件は、送り主 `harness` のメッセージで理由を送り手に返す。
  - どちらも何も止めない（→ [止めるフックと止めないフック / 操作を止めるフックは PreToolUse の guard だけ](./hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ)）。
  本文はコマンド行に書くより、Write で書いたファイルを `--body-file` で渡すか、標準入力で渡す。Claude 同士は今までどおり
  SendMessage を使う（busy の相手にも順番に届き、受け手にユーザの文でないことを示すため）。Codex の sandbox の中では、
  宛先を解決も通知もできないので、`send` は送り箱に 1 件残して終わる。使い方は `harness message --help`、決定の理由は
  agents-harness の決定の記録 message「Claude と Codex のメッセージは harness が中継し、通知の 1 行だけをペインへ打つ」。

基準値（判定表の件数や点検のセル数）は渡さない。着手前に Worker が自分の clone で測る。渡した
数字は測った時点のもので、別の Issue が入った時点でずれる。

# Issue の書き方

Organizer が書く。項目は 5 つ。

- 症状 — 実測を添える。どの clone で何を回して何が出たか。
- やること — 変える対象。
- 確認方法 — 完了と見なす条件。
- 注意 — 触ってはいけない範囲と、同時に走っている Issue との順序。
- 出どころ — 何を読んでそう判断したか。

直し方と基準値は書かない。先に直し方を決めると、測る前に実装が始まる。

# 判断の落とし穴

派生リポジトリで実際に起きたもの。

- 持ち主でない clone から、マシン全体に効く操作を叩く。止める側が守るのは設定に書いた資源だけで、
  書いていないものは素通りする。
- 完了報告を検証せずに Issue を閉じる（PR の形では、検証せずに merge する）。閉じる側（Organizer）が、差分を読み（コードレビュー）、Issue の
  確認方法を自分の clone で実行してから（検収）閉じる（PR の形では merge する）。
- Worker が停止したまま、誰も気づかない。バージョンアップした後と再起動した後は、Organizer が Worker 全員に
  `harness version` を打たせ、固定したバージョンと導入済みのバージョンが合っているかを見て、答えない Worker のペインを再起動する。
- 止められた Worker が、自分で許可や設定を足して先へ進む。停止した事実（打ったコマンドと止められた文面）を
  Organizer へ送り、肩代わりに任せる。
- 再起動した Worker の再起動を、通知を待って確認する。notify_when_idle の予約は古いプロセスに付くので、
  新しいプロセスの起動は知らせてこない（別のリポジトリの実測で、バージョンアップの確認が約 54 分遅れた）。
  ListAgents の起動時刻を自分で見に行く。`harness watch` が遅れたセッションを idle のときに再起動する場合
  （`[watch] sessions_auto_restart`）も同じで、予約は届かなくなる。
- 同じ名前のセッションが 2 つあるのに、名前だけで送る。届かないうえ、返事が無いことを「動いていない」と
  取り違える。`[ref]` を付けて送る。
- 「落ちているはずのものが通った」を、直ったと読む。対象が 0 件でも検査は緑になる（→
  [判定表は落ちる例と落ちない例を対で持つ](./checks.md#判定表は落ちる例と落ちない例を対で持つ)）。
