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
  [判定は固有の値を持たず、そのまま持っていける](./hooks.md#判定は固有の値を持たずそのまま持っていける)）。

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
  [起動の形](#起動の形)）。ターンの最後には、Worker の状態を表で、ユーザの操作とその背景を表の下に分けて報告する（形は役割文の「ターンの最後の報告」）。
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
  - どちらも何も止めない（→ [hook は止める側と止めない側に分ける / 止める権限は 1 か所に閉じる](./hooks.md#止める権限は-1-か所に閉じる)）。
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

# 起動の形

この節のコマンドは `harness <下位コマンド>` の形で書く。ハーネスのリポジトリでは、bootstrap をパスで呼ぶ形
（[同梱物の置き場 / エージェントの道具は .agents/ に閉じる](./layout.md#エージェントの道具は-agents-に閉じる)の例の
3 つ目）と読み替える。mise の固定を置かないためで、bootstrap の開発用の分岐が cargo の build した harness を
起動する（agents-harness の docs/development.md の「開発用のビルドと bootstrap」と docs/distribution.md の「bootstrap」）。

Organizer の clone のルートで `harness start` を打つと、雛形のままの配置では window が 2 つ立ち上がる。1 つ目が Organizer、
2 つ目が dashboard。Worker のペインは配置に書かず、起動係が `[launch]` の `min_workers` の数だけ、配置を組んだ後に、
3 つ目以降の window に開く（雛形では 2 面）。足し引きは起動した後に `harness workers` で行う（下）。

- 起動係が打った場所から名前を導く。その clone が Organizer で、同じ親の下の番号違い
  （`<名前>2` …）が Worker の clone。無ければ origin から用意してから立ち上げる。既に在れば触らない。
- 既に在る clone が古いまま（`.agents/harness/prompts/worker.md` を持たない commit）だと、配置の
  `$(cat …)` が空になり、そのペインは役割文なしの Worker になる。起動係はこれを見つけたら
  tmux を起動せずに止める。直すのはその clone で `git pull --ff-only`（起動係は他の clone の
  作業ツリーを書かない）。origin がまだ役割文を持っていないなら、先に Organizer の clone から
  push する。1 行の警告では足りない。起動係は直後に tmux へ画面を渡すので、ユーザがその行を
  見るのは全ペインが起動し終えた後になる（→
  [止めるかどうか](./checks.md#止めるかどうか)）。
- 起動係は、何かを作る前に、tmux と tmuxp が PATH に在るかを見て、無ければ入れ方を出して止まる（確認する形は見ない）。
- 引数と、何も書かずに用意と起動を確認する形は `harness start -h`。clone を作るのは引数を解いたあとで、
  フラグを打っただけで clone が増えない。まだ無い clone は、origin の HEAD が役割文を持つかで見る（確認する形も同じ）。
- `harness init` の直後は、置いたファイルが stage 済みで、commit も push もしていない。Worker の clone は origin から作るので、そのままでは
  役割文も guard の配線も持たない。起動係は、Organizer の clone で HEAD に無いハーネスのファイル（届けた一覧・seed の記録に載る
  seed・固定と設定のファイル）を、この回に作った Worker の clone の同じパスへ写し（シンボリックリンクはリンクのまま）、そのパスを
  clone の `.git/info/exclude` に書く。exclude に書くので、clone の `git status` には出ず、Organizer が commit して push した後に
  その clone で打つ `git pull --ff-only` は、止まらずにファイルを置き換える（追跡していないファイルのままだと pull が止まり、
  stage すると中身が違うときに止まる。実測）。写した seed の `.gitignore` が `!` の行で再び見える形にするパス（`log/.gitkeep`）は、exclude に勝って pull を止めるので、写さずに取り戻す。既に在る clone には写さない。起動係は commit も push もしない。
- ハーネスのファイルが 1 つでも HEAD と違うときは、起動係が毎回、tmux を起動する前に未 commit の警告を出す（`--check` も同じ）。
  commit して push するまで、origin と既に在る clone にはそのファイルが無い。
- `harness init` を打っていないリポジトリ（配置も、バージョンの固定も、届けたファイルの置き場も無い）では、起動係は同梱の
  配置では起動しない。同梱の配置だけでは、役割文と guard の配線の無い Organizer になるため。端末から打ったときは、
  `harness init` を実行するかを聞き、はいなら実行してから続ける。端末でないとき・いいえ・`--check` のときは、打つもの
  （`harness init`）を言って止まる。init 済みで配置だけが無いときは、`harness sync` を言って止まる。
- `.gitignore` がハーネスの配線（`.claude/settings.json`・ホストの入口のリンクなど）を無視していると、そのファイルは commit も他の clone への
  配布もされず、Worker の clone は guard の hook も許可の規則も持たずに動く（`git status` も無視されたファイルを出さないので、上の写しにも入らない）。
  init は、何かを書く前に、どの行がどのファイルを無視しているかと直す行を示して止まる（端末なら、書き換え・足してよいかを聞き、はいなら直す）。起動係も、
  配線が無視されている間は Worker の clone を作らず、tmux を起動せずに止まる（`--check` も）。ディレクトリを除外する行（`.claude/`）は、例外の行を足しても効かないので、
  `.claude/*` に書き換えてから例外の行を足す。init が終了コード 1 で終わっても、起動に要るもの（配置・役割文・配線）が揃っていれば、起動係は続けて立ち上げる。
  既に在る Worker の clone が配線を持たないときは、役割文を持たない clone と同じに止まる。
- 既に在る Worker の clone の固定したバージョンが v2.39.0（名前で打った `harness` を clone の bootstrap へ引き継ぐ最初のバージョン）より古いと、そのペインの `PATH` は
  起動の時点の古いバージョンのまま残り、clone の固定が上がった後も、案内されたコマンド（`harness tasks report`）が古い実行ファイルで動いて落ちる。
  `harness start`（tmux を起動する前）・`harness workers add`・`harness restart --worker <番号> --new` は、そういう clone ではペインを開かずに止める（`--check` も）。
  直すのはその clone で `git pull --ff-only` を打ち、もう 1 度打つこと。打つのはその clone のセッションか人で、命令を打った Organizer は他の clone を進めない（動いている Worker が居れば、その Worker に打たせる）。`--resume` は止めない。
- Worker のペインを開く・再起動するとき（`harness start`・`harness workers add`・Organizer が打つ
  `harness restart --worker <番号>` の `--new`・`--closed`・`--resume`）、Organizer の clone の追跡しない設定のファイル
  （`.env` など）を、Worker の clone の同じパスへ写す。git で追跡しないので、pull でも clone の作成でも Worker に届かないためである。写すファイルは
  `[launch]` の `worker_copy_files`（clone のルートからの相対のパスの一覧。既定は `.env` の 1 つ。空の一覧にすると写さない）。後から
  Organizer の `.env` に足した行は、次にペインを開く・再起動するときに届く。
  - 写し元は Organizer の clone の通常のファイル。symlink と、symlink のディレクトリの下のファイル、clone の外を指すパス、`..` を含むパスは写さない。写し元が無いファイルは何もしない。
  - 写し先は Worker の clone の同じパス。その clone で git が無視していなければ（`git check-ignore` が無視と答えなければ）、commit に混ざるので写さず、理由を出す。
    写し先に違う中身か権限があれば、写し元で上書きする（Worker の clone だけで足した行は消える）。権限は写し元に合わせる。
  - 出力に出るのは、ファイルの名前と、写した・上書きした・同じなので触らなかった・写さなかった（と理由）だけで、値は出さない。`--check` は、写す予定を同じ形で出して何も書かない。
    まだ無い clone の写し先は、用意した後に判定する。
  - Worker が自分のペインを再起動するときは写さない（自分の名前から Organizer の clone を決められないため）。届くのは、Organizer の再起動と、起動の時である。
  - 写した値は Worker から使える。エージェントが `.env` を Read で読むことは配線の `permissions.deny` が止めるが、この写しはハーネスのプロセスが行う。
    Worker に渡したくない鍵は、一覧から外すか、Organizer の `.env` に置かない。理由は agents-harness の docs/decisions/restart.md の
    「Worker の clone へ Organizer の追跡しない設定のファイルを写す」。
- WSL のディストリビューションの起動直後に、起動時の `/tmp` の掃除（`systemd-tmpfiles-setup.service`）が動いているときは、起動係は終わりを待ってから
  起動する。掃除は tmux のソケットを消し、組んでいる途中のセッションに届かなくなるためである。待っていることを起動した端末に出し、上限の時間で打ち切って起動を続ける。
  `--check` は待たず、待つ状態のときにそう 1 行出す。WSL でないとき・起動直後でないとき・状態を読めないときは、何も変わらない。理由と測った条件は agents-harness の
  docs/decisions/restart.md の「WSL の起動直後の start は /tmp の掃除の終わりを待つ」。
- `harness start --web` は、そのリポジトリの tmux のセッションに、ttyd（ブラウザから端末を開く道具）を動かす window `web` を足す。ttyd は
  そのセッションに attach し、ブラウザから Codex のペインや dashboard も含めて tmux 全体を操作できる。セッションが既に在るときも、window が無ければ足す
  （在れば足さない）。window を閉じる・セッションを終わらせると、ttyd も終わる。
  - ttyd は loopback の `127.0.0.1` だけで待ち受け、ブラウザからの入力を許し、別の origin からの WebSocket を拒否する。資格情報も URL の引数も使わない。
    ブラウザから attach したクライアントは window の大きさに関与しない（スマートフォンから操作しても、PC の側の表示を変えない）。別の端末から開く経路
    （`tailscale serve`）はハーネスが設定しない。マシン全体の設定で、手順は agents-harness の docs/dashboard.md の「ブラウザから tmux のセッションを操作する」にある。
  - port は `[launch]` の `web_port`（既定 7681）。複数のリポジトリで `--web` を使うときは、リポジトリごとに変える。port を別のプロセスが使っていれば、
    理由を出して止まり、そのプロセスには触らない。
  - ttyd は、ハーネスが宣言する道具（`.config/mise/conf.d/harness-tools.toml`）には入れない。`--web` を指定したときに、ハーネスが決めたバージョンが入っているかを見て、
    入っていなければ mise で入れる（mise の設定ファイルは書かない）。mise が無ければ入れ方を出して止まる。入れる・port を試すのは、tmuxp を動かす前
    なので、止まってもできかけのセッションは残らない。
  - `--check` は、足す window・ttyd の入り方・port の状態・起動の行を出し、何も書かず、何も入れず、何も起動しない。`--web` を付けない `harness start` の
    ふるまいは変わらない。理由と測った条件は agents-harness の docs/decisions/restart.md の「harness start --web は ttyd の window を足す」。
- `harness stop` は、`harness start` の対で、そのリポジトリの tmux セッション全体（Organizer・Worker・dashboard・`--web` の window）を、エージェントを穏やかに終わらせてから閉じる。
  セッションは、配置の `session_name`（start が読むのと同じ）で探し、`TMUX` が指すサーバか、start と同じ `-L` / `-S` が選ぶサーバに在るもの。端末からも、Organizer のペインからも打てる
  （Worker のペインからは打てない）。clone は消さない。次の `harness start` の後に、会話は `claude --resume` か `codex resume` で続けられる。
  - 止めるのは `workers remove` と同じ判定で、`--check` でも止める: エージェントが busy か waiting・Claude のエージェントの状態を読めない・clone に commit していない変更がある・どの remote にも無い commit がある。
    該当するペインと理由を出して、何もしない。`--force` は越える（変更は clone に残る）。
  - 終わらせ方は、各エージェントに `Escape` と `Ctrl-C` を送り（Claude も Codex も同じ）、30 秒まで待つ。背景の作業がある Claude の終了の確認には `Enter`、Codex には `Escape` と `Ctrl-C` を再送する。
    `/exit` は打たない（送っていない入力に繋がって、1 つのメッセージとして送られるため）。それでも終わらないエージェントが居れば、何も kill せず、セッションを残して理由を出し、終了コード 1 で終わる。
    全部が終わったらセッションを閉じる（dashboard と web の window も閉じる）。セッションが無いときも、何もせずに理由を出して終了コード 1。
  - Organizer のペインから打ったときは、ほかを先に終わらせた後、このペインのエージェントを tmux サーバへ渡して終わらせ、最後にセッションを閉じる（restart と同じ渡し方）。
    この結果は会話の記録に残る。Codex の共有の daemon には触れない。測った条件と理由は agents-harness の docs/decisions/restart.md の
    「harness stop はエージェントを穏やかに終わらせてから tmux のセッションを閉じる」。
- tmux の配置は `.agents/harness/tmuxp.yaml`。ハーネスの持ち物で、バージョンアップのたびに新しい中身になる（→
  [ハーネスの持ち物と派生リポジトリの持ち物](./layout.md#ハーネスの持ち物と派生リポジトリの持ち物)）。編集しない。ハーネスの
  リポジトリでは package の中の配置を直接読む。ディレクトリ名は書かず、起動係が環境変数で渡す。Organizer と dashboard の
  window だけを書き、起動係は `tmuxp load -d` で配置を組み、`min_workers` の数の Worker を `harness workers add` と同じ部品で開いてから
  attach する（`-d` を付けて打ったときは attach しない）。同名のセッションが既に在るときは何も足さず、今までどおり tmuxp に渡す。
  - 配置を自分で持ちたいリポジトリは、`.config/tmuxp.yaml` を置く。在れば起動係はそちらだけを読み、ハーネスの配置は読まない
    （`--check` は読む配置のパスを出す）。window を足す・dashboard を外すのは、この自前の配置で行う。ハーネスの配置の変更は
    自前の配置に届かないので、リポジトリが追う。以前のバージョンが seed として置いた写しは、手を入れていなければ sync が消す
    （手を入れた写しは残す。ハーネスの配置に替えるなら消す）。
  - 自前の配置に Worker のペインを書く従来の形（`start_directory: ${AGENT_REPO_ROOT}2` のペイン。v2.25.1 までの雛形は 4 面を書いていた）も
    動く。そのときは、配置が名指す番号の clone だけを用意して、書かれたペインをそのとおりに開き、`min_workers` は掛けない
    （1 行の案内を出す）。配置から Worker の window を外すと、`min_workers` の数で起動する。配置に書いた Worker のペインは、
    エージェントが動いていて、その cwd が `<名前><番号>` の clone なら、その番号で Worker と数えるので、`harness workers` は
    その続きから足し引きする。
  - 全部のセッションが終わった後、担当の途中の Worker のペインは `harness workers open --worker <番号> (--resume [<会話の id>] | --new)` で開き直す（Organizer のペインから打つ）。
    `start` が開く数（`min_workers`）と、`workers add` が在る clone に触らないことは変わらず、`open` は在る clone のペインだけを開く別の下位コマンドで、数・置き場・起動の行・信頼の画面の見張りは `add` と同じ部品を使う。
    続けるか新しくするかは、打つ側が `--resume` か `--new` で選ぶ（既定は無い。最後の操作が事故の原因だった会話は `--new` で開く）。`--resume` が開く会話は、clone の project のディレクトリ
    （`~/.claude/projects/<cwd の記号を - にした名前>/`）の会話の記録（`<id>.jsonl`）のうち最後に書いたもので、セッションの記録（`~/.claude/sessions/<pid>.json`）ではない
    （tmux のサーバを終わらせたときも `/exit` のときも、Claude Code が自分で消すため）。`--check` は候補と、担当の記録が持つ会話との一致を出す。Codex の Worker は `--new` だけ。
    → agents-harness の docs/decisions/restart.md の「全部のセッションが終わった後に担当の途中の Worker を前の会話のまま開き直す」。
  - Codex の Worker は、`harness workers add --agent codex` で足せる。配置に書く従来の形（下の Codex の説明）も、今までどおり動く。
    `min_workers` で開く Worker は claude。
  - 新しく用意した clone で始める Claude は、最初の入力欄の前にフォルダの信頼の確認（見出し `Trust this folder?`。以前の版の Claude Code では `Quick safety check`）で止まる。
    `harness workers add`（Claude）と、Organizer が打つ `restart --worker <番号>` の `--new`・`--closed` は、起動の後にペインの画面を最大 45 秒読み、
    この確認で止まったことをペイン id つきで出力に出す（起動の表示 `Claude Code v…` が出たときは、通ったと出す。終了コードは変えない）。
    ハーネスは画面に答えず、信頼も書かない（信頼は Claude Code 自身が記録する）。ハーネスが作った Worker の clone では、Organizer が、ユーザの承認を得てから
    画面に答える（ユーザの決定、2026-11-08。2026-11-03 は承認なしで答えてよいとした）。手順は Organizer の役割文の「Claude のフォルダの信頼の確認」。理由と測った条件は
    agents-harness の docs/decisions/restart.md の「新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す」。
- dashboard の window（`watch`）は、エージェントではなく dashboard（`harness watch`）を動かす。このマシンのエージェントの
  セッション・quota・CLI のバージョン・status ページ・ssh-agent を 1 枚の画面で見る。置き場は session の置き場（Organizer の
  clone）を継ぎ、引数は配置に書かない（節ごとの設定は `[watch]`）。エージェントを起動しないので、`AGENT_ROLE` は付けず、
  役割文も渡さない。使わないなら、配置からこの window を消せばよい。
  - Organizer は、ListAgents の補いに `harness sessions --json` を読む。ListAgents に載らない Codex のセッション（この節の下の
    Codex の説明）や、役割の付かない手で開始したセッションも、このマシンで動いているものとして並ぶ。宛先に使うのは
    これまでどおり ListAgents の行で、`harness sessions` は動いているセッションを確認するために読むだけにする。
  - clone の群（pull と dev サーバ）は既定で off で、エージェントの clone では、設定で on にしてあっても拒む。居るのが Organizer だけの
    clone では、`[watch] pull_allow_roles = ["organizer"]` と書くと pull を許せる（役割が読めないセッションが居れば、書いても断る）。
- 役割文は `src/agents_harness/prompts/organizer.md` と `src/agents_harness/prompts/worker.md`。どちらもハーネスの持ち物で、
  ペインごとに起動時の system prompt へ足して使う。中で名指ししているのは設定のキーだけなので、
  リポジトリごとに書き換える値は無い。
- 役割文には役割で変わることだけを書く。どちらのセッションでも同じ規則は `AGENTS.md` の側にある
  （書くと同じ規則が 2 か所に載る）。
- ペインで起動するときに足す引数は `[launch]` の `organizer_flags` と `worker_flags`。役割で変える
  もの（使うモデルや思考の深さ）はここに置き、配置にも起動係にも書かない。既定値はコードが正本
  （→ [キーの一覧はコードが正本](./configuration.md#キーの一覧はコードが正本)）。値の中の
  `${AGENT_REPO_NAME}` は起動係が入れる。
- Organizer のモデルが Fable（フラグの `--model` が `fable` か `claude-fable-` で始まる id）のとき、起動係と
  `harness restart` は、Organizer の claude のフラグの末尾に `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'`
  を足し、そのペインは advisor を使わない（Fable の main が受け付ける advisor は Fable だけで、ユーザの settings の
  `advisorModel` が Fable を指していると対になるため。ユーザの決定）。Worker のフラグは足さない。フラグが自分の
  `--settings` を持つときは足さない（2 つ目の `--settings` は 1 つ目を置き換える）ので、その `env` に同じ値を書く。
  効くのは次の `harness start` と再起動から。
- Worker のモデルと effort は、番号が奇数の Worker と偶数の Worker で別の組（プロファイル）にできる。`[launch]` の `worker_odd_model`・`worker_odd_effort`・
  `worker_even_model`・`worker_even_effort`（既定は空で、書かなければ `worker_flags` のまま）。組が持つのはモデルと effort だけで、ほかのフラグは Worker ごとに足せない。
  書いた組は、`harness start`・`harness workers add`・`restart` の建て直しと `--resume`（`harness watch` の自動の再起動を含む）で、`worker_flags` の `--model` と `--effort` を置き換える。
  設定のプロファイルが正本で、再起動が当てる値は、その時点で Organizer の clone に commit されているもの（動いているプロセスが起動のときに読んだ設定ではない。未 commit の変更があるときは、`--resume` は argv のまま）。Worker が自分のペインを再起動する形は、argv を使い回して設定を読まない。claude の Worker だけで、Codex の Worker は対象の外。
- 動いている Worker のモデルと effort は、Organizer が `harness workers set --worker <番号> [--model <名前>] [--effort <段階>] [--check]` で、ペインを建て直さずに替える。値を省くと、設定のその番号の組を使う。
  `/model <名前>` と `/effort <段階>` は、ユーザの設定（`~/.claude/settings.json`）を書き換えるので打たず、選択画面と目盛りを、このセッションだけに使う形（`s`）で操作する。担当が作業中か報告済みのとき・
  入力欄に文が在るとき・idle でないときは送らず、理由を出して終了コード 1。ペインが小さくて画面を読めないときは、何も選ばずに画面を閉じ、ペインの大きさを言って終了コード 1（Organizer は `tmux resize-pane -Z -t <ペイン>` で
  広げて打ち直し、同じコマンドで戻す）。画面が閉じたと確認できない（開いたまま・開閉を読めない）ときは、`restart --closed` も終了コード 1。そのペインには、画面を見て閉じるまで何も打たない。この変更は一時のもので、次の建て直し・`--resume` の再起動・`--closed` で、設定のプロファイルに戻る。
  `restart --worker <番号> --closed` が `/clear` を送る形では、`/clear` が効いた後に、設定のプロファイルを当てる。どの Worker がどのプロファイルで動いているかは `harness workers list` が、
  設定の組と直近のリクエストの値を並べて出す。測った条件と理由は agents-harness の docs/decisions/restart.md の「Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ」。
- PR の形（設定 `[tasks] flow` の既定）では、どの clone も、セッションの開始時に自動ではバージョンアップしない。新しい Release があることを知らせるだけで、
  commit を作らない。Organizer が、担当を受け入れた後に確認し、branch で `sync --to <tag>` を打って PR を出し、自分で merge する（手順は Organizer の役割文）。
  Worker の clone は、次の担当の始めの `git pull --ff-only` で受け取る。Worker は `sync --to` を打たない。理由は agents-harness の docs/decisions/sync.md の
  「PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む」。
- push の形では、ハーネスのバージョンは、Claude のセッションの開始時に自動で最新の Release へバージョンアップされる。各 clone の
  セッションの頭の hook（`session-start-tools`）が、ハーネスが触るファイルに未 commit の変更が無ければ
  `sync --to <最新>` を起動し、変わったファイルだけを commit する（push はしない）。バージョンアップしたセッションは、知らせのとおり
  自分で `src/agents_harness/bin/bootstrap restart --resume` を打って再起動し、Organizer は全 Worker の再起動を確認する（→
  [判断の落とし穴](#判断の落とし穴)）。バージョンアップの後の再起動を bootstrap の形で打つ理由は、次の項目。設計は agents-harness の docs/distribution.md の「バージョンアップ」の
  「最新への自動のバージョンアップ」。
  - commit は commit 前の検査を通すので、検査の長いリポジトリでは、新しい Release の後の最初のセッションの開始がその分
    待つ。commit できなかったときは、バージョンアップをステージごと戻し（clone は上げる前の状態に戻るので、Worker の `git pull` を止めない）、理由の全文を git-dir の中の
    agents-harness-auto-update.log に残す。同じバージョンは次のセッションで試さず、知らせるだけにする。新しい Release が出たら、また試す。手で上げるときは、
    commit 前の検査が通る形にしてから `harness sync --to <tag>` を打つ。戻せなかったとき（`.git/index.lock` が在るなど）は、ファイルをステージしたまま残し、
    次のセッションの開始時に、そのファイルがまだ未 commit なら知らせる。
  - 起動係が全ペインを同時に起動すると、各 clone が同じ中身のバージョンアップの commit を別々に作る。main は rebase で取り込む。
    先に main に入った同じ中身の commit と重なる自分の commit は、git が落とす。固定に書くバージョンは、自動のバージョンアップ・`sync --to`・
    init のどれでも Release の tag の名前の形（v 付き）にそろえるので、どの clone でバージョンアップしても同じ中身になる。`git merge --ff-only` と
    `git pull --ff-only` は、履歴が分かれているので止まる。
- セッションを再起動するとき（ハーネスをバージョンアップした後など）は、そのセッションが自分で restart を
  打つ。フラグと動きは `harness restart -h`。
  - バージョンアップの後の再起動は、`src/agents_harness/bin/bootstrap restart --resume` の形で打つ。名前で呼ぶ `harness`
    は、セッションを開始した時点の PATH が指す実行ファイルのままで、そのバージョンがバージョンアップの前のものだと、
    役割文などの置き場が違い、旧の置き場を探して止まる（別のリポジトリでの実測、2026-10-18。4 つの Worker のうち 3 つが、セッションの
    開始時に mise が入れた旧のバージョンの置き場を直接指していた）。bootstrap は conf.d の固定したバージョンを起動するので、
    PATH によらず新しいバージョンで動く。新しい `harness` は、固定したバージョンと違う実行ファイルで restart が打たれると、
    止めてこの形を出す（agents-harness の docs/decisions/restart.md の「固定したバージョンと違う harness の restart は止めて bootstrap の形を案内する」）。
  - 新しい `harness` は、固定したバージョンと違う実行ファイルで下位コマンドが打たれると（`hook`・`version`・`--version`・`--help` を除く）、
    その clone の bootstrap へ同じ引数で引き継いで実行し、stderr に 1 行出す。ハーネスのリポジトリでは、動いている実行ファイルが
    その clone の `target/` の下の build でなければ、引き継ぐ。引き継ぎを持たない古い実行ファイルが PATH に残っている間は引き継がれないので、
    上の形で打つか、セッションを再起動する。点検の T17 が、PATH の `harness` が固定したバージョンと違うことを注に出す
    （agents-harness の docs/decisions/sync.md の「名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ」）。
  - 自分のペインを再起動するフラグは、`--new` でも `--resume` でも、動いている claude の argv を使い回す（`--from-config` を付けたときを除く。下）。設定の
    `[launch]` は読み直さない。restart は下の許可の規則で確認なしに通すので、読み直す形だと、エージェントが自分の
    clone の設定に任意のフラグ（権限の確認を外すフラグなど）を書き、確認なしに自分を再起動できる。このため
    `organizer_flags` の変更は、次に `harness start` で起動するときか、手で起動するときにだけ効く（Organizer は自分しか
    再起動できない）。
  - 担当が作業中の Worker の clone で新しい会話を始める再起動（`--new`・`--closed`。自分のペインでも、Organizer が打つときでも）は、
    起動の行の最後の位置引数に最初の入力を渡し、新しいセッションが入力なしで自分から着手する。SessionStart の hook が context に
    入れる担当の文だけでは、ターンは始まらず、割り当てのメッセージは前のセッションが読み済みだったため（実測、2026-11-11: 割り当ての後に
    `restart --new` を打った Worker が、約 2 時間半、入力を待った）。入力は担当の記録から作り、clone の名前・Issue を言って、`harness tasks brief` で
    割り当て（差し戻しの後は差し戻しも）の内容を読ませる。メッセージの id・本文・着手条件・差し戻しの理由は入れない（新しい会話は会話の識別子が変わり、
    前の会話宛ての割り当てのメッセージを `harness message read` で読めない。`brief` は担当の記録が名指すメッセージを読む）。読めなければ、担当の Issue を読む。`--resume`（会話が続く）と、担当が無い・報告済み・終了の clone には付けない。Codex は、何もしない最初の入力の
    代わりに渡す（agents-harness の docs/decisions/restart.md の「作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す」）。
  - Organizer が Worker のペインを `--new` か `--closed` で再起動するときは（下）、argv のフラグを捨てて、打った側の
    clone の `[launch]` から組む（Organizer の判断、2026-10-05）。`worker_flags` の変更が、タスクの
    完了ごとの再起動で効く。読む設定は Organizer の clone のもので、Worker は他の clone を書かず、打った側は
    `AGENT_ROLE` が organizer のペインに限るので、上の形には当たらない。`--resume` は会話を続けるための再起動で、
    argv を使い回す。
  - 自分のペインと `--resume` での例外は、使い回すフラグが 1 つも無いペイン（ユーザが起動係の行を使わずに手で起動したもの）。そのときだけ、起動係と同じ `[launch]` の役割ごとのフラグで組み、`${AGENT_REPO_NAME}` は起動係と同じく Organizer の
    clone の名前で埋める。読むのは打った側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない
    変更があれば `--check` でも理由を出して止める（設定にフラグを書いてすぐ自分を再起動する形を止めるため）。残る形
    （設定を commit してから打つ）は、変えたフラグが履歴に残り、Organizer のレビューを通る。手で起動したペインには
    `AGENT_ROLE` が無いので、再起動する役割は `--role <organizer|worker>` で渡す。`--role` と `AGENT_ROLE` が両方あって
    食い違えば止める。
  - 動いているエージェントの argv のフラグが誤っているか足りないペイン（手で打った行の誤りや、省略形の値）は、`--resume` か `--new` に
    `--from-config` を付けて直す。argv のフラグを捨て、commit した設定の `[launch]` から組む（役割に応じて `organizer_flags`・
    `worker_flags`・Codex の `codex_*_flags`）。会話は続け、`--resume` の id は argv の値でなく、ハーネスが読んだ全体を使う。
    自分のペインでも、Organizer が `--pane`・`--worker` で指した Worker のペインでも使える。Worker が自分のペインに打つことは止める
    （自分の clone の設定に書いたフラグで、確認なしに自分を再起動する形になるため）。設定のファイルが HEAD と違えば `--check` でも止め、
    `--check` は捨てるフラグと組んだ行を出す。手で起動したペインは、`--role <organizer|worker>` で役割を渡す（`--resume` とも `--new` とも組める）。
    付けないときのふるまいは変わらない（理由と測った条件は agents-harness の docs/decisions/restart.md の
    「restart はフラグの誤ったペインを設定から組み直せる（--from-config）」）。
  - 手で claude を起動すると `AGENT_ROLE` が付かず、`--role` を付けない restart は止まる。手で起動するときは、restart の
    `--check` が出す起動の行をそのまま打つ（起動係と同じ形になり、以後の restart がそのまま使える）。
    役割の無いセッションが、tmux のペインの中の Worker の clone（と、Worker の clone を隣に持つ Organizer の clone）で動いているときは、`hook session-start` が、セッションの頭で
    直し方（Organizer の clone は `harness restart --role organizer --resume --from-config`、Worker の clone は Organizer に `harness restart --worker <番号> --resume --from-config` を打ってもらう。どちらも会話を続け、ユーザに伝えて了承を得てから）を示す（`[advisory] role_notice` で切れる。Codex には SessionStart の配線が無いので届かない）。
  - ペインの起動コマンドが `claude` か `codex` を起動する行を含む（`zsh -ic "claude …; exec zsh"` の形）ペインは、restart が理由を出して止まる。
    コマンド無しの `respawn-pane` はペインの起動コマンドを実行し直すので、再起動すると `AGENT_ROLE` の無いエージェントが起動し、打ち込む起動の行がその入力欄に残るため。
    ペインを対話シェルで起動し直し（`tmux respawn-pane -k -t <ペイン id> <シェル>`）、`--check` が出す起動の行を打つ形にする。起動コマンドが無いペイン（起動係の配置）・素のシェル・
    シェルで終わる包み（`env FOO=1 zsh`）は、今までどおり再起動できる（測定と理由は agents-harness の docs/decisions/restart.md の「起動コマンドにエージェントを起動する行を持つペインは再起動しない」）。
  - tmux サーバの環境の `AGENT_REPO_*` は読まない。同じサーバで最後に起動したリポジトリの値に上書き
    されている。プロセスごとに信用できるのは `AGENT_ROLE`・`TMUX_PANE`・`CLAUDE_CODE_SESSION_ID` だけ
    （別のリポジトリでの実測、2026-09-27）。どれかが無いペインでは、理由を出して止める。`TMUX` は、その
    プロセスを起動した tmux サーバが付けた値なので、第 2 欄（そのサーバの pid）を、このセッションを起動したサーバとして
    信用し、次の項目の確認に使う。ソケットのパス（第 1 欄）は信用しない。別のサーバが同じパスにソケットを作ると、
    別のサーバを指すので、確認は第 1 欄のソケットが今届くサーバの pid を問い、第 2 欄と照らす。
  - restart は、`TMUX_PANE` のペイン id が指すサーバとペインを確認する。ペイン id は
    tmux のサーバごとにしか一意でないので、`TMUX` のソケットの先が別のサーバだと、同じ id が別のエージェント（別の
    リポジトリのものでありうる）のペインになり、そこを再起動してしまう（agents-harness の実測、2026-10-27、tmux 3.4。PC の
    再起動の後、既定のソケットの持ち主が入れ替わった）。確認は 2 つで、どちらも自分のペイン・`--pane`・`--worker`・
    `--closed` の全部で、`--check` でも行い、止めるときは理由を出す。
    - `TMUX` の第 2 欄のサーバの pid と、そのソケットが今届くサーバの pid が違えば止める。理由に両方の pid と
      ソケットのパスを出す。エージェントを探す前に行う。`TMUX` に pid の欄が無いときと、サーバが
      無いと tmux が言うときは、この確認を通し、次の確認が見る。tmux が答えないとき（時間切れと、無いことを言わない断り。Codex の
      sandbox のように tmux に届かない場合を含む）は、ここで止める。
    - 見つけたエージェント（Claude も Codex も）が、`TMUX_PANE` のペインのシェルの下（シェル自身を含む）に居なければ
      止める。見つけた後に行う。ペインを読めないとき（ソケットの先にサーバが無い場合を含む。サーバの確認は通るので、
      こちらで止まる）も止める。
    - `restart --status` と SessionStart の知らせも同じ 2 つを確認する。SessionStart の知らせは、通らなければ黙る。
    - 直す先は、`TMUX` をこのセッションを起動したサーバのソケットに合わせること。ハーネスは `-S` で読み替えて続けない
      （どのサーバを指すかは Organizer とユーザが決める）。Worker は、理由の「必要なら Organizer に頼む」に従って頼む。
    - 点検（T16）、SessionStart の知らせ、`harness start` は、restart を打つ前にも、同じ食い違いを言う（点検は注つきの
      pass で、終了コードを変えない。`harness start` は知らせて続ける）。理由は agents-harness の docs/decisions/restart.md の
      「restart は TMUX のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する」と
      「tmux のサーバの食い違いは点検と SessionStart と start が知らせる」。
  - restart は claude の子なので、claude と一緒に終わる。終わらせることと再起動することは tmux サーバへ
    渡し、2 秒後に行う（この道具の結果を会話の記録に残すため）。tmux サーバはペインのシェルと claude を
    終わらせて新しい対話シェルを起動し、配置と同じく起動の行を打ち込む。役割文の `$(cat …)` はそのシェルが
    評価するので、sync で届いた新しい役割文を拾う。背景で走っている作業（Monitor・背景の Bash）も一緒に
    止まる。
  - 起動の行をシェルへ直接渡す形は採らない。非対話のシェルはユーザの rc を読まず、PATH に claude が無い
    ことがある。tmux へ渡す文字列の `#` は `##` にする。tmux が書式として展開し、フラグの値の `#S` がセッション
    名に置き換わる（tmux 3.4 で実測）。
  - 再起動するまでの 2 秒の間の応答は、会話の記録に残らないことがある。再起動したセッションが、自分が
    restart を打ったことを会話から辿れず、「自分では打っていない」と読んだ実例がある（別のリポジトリの
    Organizer の実測、2026-09-27。Worker 3 本が 2 回とも）。そこで restart は、再起動したことをそのペインの
    tmux のユーザのオプション（`@agents-harness-restart`）に記録する。
    - 記録は tmux へ渡す遅らせた列の先頭で、ペインを再起動する直前に書く。`--check` と、tmux が受け付けなかった
      ときは書かれない。値はモード・打った時刻・前のセッション id・前の claude の pid・置き場・役割。
    - 記録はそのペインだけに付き、ペインか tmux サーバが消えれば消える。ファイルを書かないので、作業領域（tmp/）
      にもマシン全体にも触れない。tmux 3.4 で、ペインを再起動した後も同じペインに残ることを確認した。
    - 再起動した側は 2 つの経路で読む。1 つは SessionStart の知らせで、名乗れるときだけ「このセッションは
      harness restart --resume で再起動された」に時刻・前のセッション id・置き場を添えた 1 行が入る。もう 1 つは
      `harness restart --status` で、同じ判定をいつでも出す（名乗れれば 0、名乗れなければ理由を出して 1）。コンパクションで
      知らせが会話から落ちた後や、SessionStart の知らせが無い Codex のセッションでは、`--status` が唯一の経路。
      上の許可の規則（`restart:*`）で確認なしに通る。
    - 名乗るのは、このペインの claude の起きた時刻が、記録の打った時刻の 0.5 秒前から「遅らせた秒数＋60 秒」後
      までの間に在り、`--resume` なら会話の id が記録の前のセッション id と同じときだけ。古い記録の後にユーザが手で
      再起動したペインで、誤って名乗らないため。記録は読んでも消さず、次の restart で上書きする。
      - 比べるのは起動からの時計どうし。記録に、打った時点の CLOCK_BOOTTIME の秒
        （`requested_boot`）を持ち、エージェントの起きた時刻は `/proc/<pid>/stat` の starttime（起動からの tick）を
        壁時計に換算せずに使う。どちらの値も打った時点と起きた時点で固まるので、後で `--status` を打っても判定は
        変わらない。マシンを再起動した後に残った記録は、起動からの時計が小さくなるのでウィンドウの外として名乗らない。
        `requested_boot` を持たない記録は、壊れた記録として読まない。
      - 壁時計への換算（今の時刻 − `/proc/uptime` ＋ starttime）は、WSL2 で時間とともにずれる。このリポジトリの
        Worker の実測（2026-09-28、Linux 6.6.87.2-microsoft-standard-WSL2）では、2 日前に起きた claude の換算が
        実際の起動（`~/.claude/sessions/<pid>.json` の startedAt と `/proc/<pid>` の mtime）より 1 時間 26 分早かった。
        同じ日・同じマシンの再起動したプロセスでも、別の派生リポジトリの Organizer の実測で 5 分 15 秒と 8 分 24 秒、
        agents-harness の Organizer の実測で 1089 秒早く、幅はプロセスごとに違った。再起動した直後は名乗っていたので、
        ずれは時間とともに広がる。起動した時点の starttime は CLOCK_BOOTTIME と 10 ms の刻みの中で一致したので、ずれる
        のは換算の側。
        換算で比べていた間は、再起動した直後の SessionStart の知らせは名乗り、時間が経ってからの `--status` は
        名乗れなかった。
      - 打った時刻の 0.5 秒前からを入れるのは、/proc の刻み（どちらも 10 ms）の分。Organizer が 0 秒で再起動した
        Worker は、打った直後に起きる（2026-09-27 の実測では、40 回のうち 5 回が刻みの分だけ打つより前に見えた）。
    - SessionStart の知らせは止めない側の hook の中で作るので、tmux のペインの外なら tmux を呼ばない。ペインの中で
      呼ぶのは、サーバとペインを確認する問い合わせ（上）と、記録を読む問い合わせだけにする。確認が通らない・読めない・
      壊れている・名乗れないときは、記録の知らせは何も出さない。サーバの食い違いは、記録の知らせとは別の 1 行として並べる。
  - Worker が guard（固定したバージョンを起動できない clone で `install` 以外を止める）や auto mode の分類器に止められて、自分では restart を
    打てないときは、Organizer がそのペインを再起動する（ユーザの決定、2026-09-28）。Worker の
    セッションに許可や設定を足させない。Organizer は、フラグで Worker のペインを指して打つ（指し方は `harness restart -h`）。
    自分のペインを指したときは、今までどおり自分を再起動する。
    - 対象の役割は、`--worker N` なら worker に決まり、対象に `AGENT_ROLE` が無くても（手で起動したペインでも）
      再起動できる。`--pane <id>` なら `--role` の値か対象の `AGENT_ROLE` で、どちらも無ければ止める。
      打った側が Organizer かどうかは打った側の `AGENT_ROLE` だけで見るので、手で起動した Organizer は、先に
      `--role organizer` で自分を起動係の形に再起動してから Worker を指す。
    - 相手のエージェントは、ペインのシェルの子孫から探す（tmux サーバの環境は読まない）。役割と TMUX_PANE はその
      プロセスの `/proc/<pid>/environ`、フラグは cmdline、置き場は cwd の git のルートから引く。
    - フラグは、`--resume` なら相手の cmdline から使い回し、`--new` と `--closed` なら打った側の clone の `[launch]` の
      役割ごとのフラグ（claude は `worker_flags`、codex は `codex_worker_flags`）から組む。読む条件と止める条件は、
      使い回すフラグが無いペインと同じ（そのファイルが HEAD と同じとき）で、ほかに、読めない設定と型の合わない値も
      `--closed` の `[harness]` と同じく既定値に倒さずに止める。`--check` と実行時の出力の「フラグ:」の行は、フラグの
      出どころと、捨てた cmdline のフラグを出す。ユーザが設定に無いフラグを手で付けて起動した Worker のペインも、`--new` と
      `--closed` では設定のフラグに置き換わる。手で付けたフラグを保つなら `--resume` で再起動するか、そのフラグを設定に書く。
      フラグのほか（会話の id・役割文・Remote Control の名前の由来）は変わらない。役割文は対象の置き場を
      根に解き、起動の行の `$(cat …)` は対象のペインのシェルが対象の置き場を cwd として評価する。
    - claude の会話の id は `~/.claude/sessions/<pid>.json` の `sessionId` から引く。Worker の環境には
      `CLAUDE_CODE_SESSION_ID` が無い（子にだけ渡る変数）。読むのは `harness sessions` と同じ読み手で、そのセッションが
      生きている（pid に signal できる・同じファイルの `procStart`（`/proc/<pid>/stat` の起動時刻の tick）が相手の
      プロセスと同じ・`ps` のコマンドが claude）うえに、`tmux`（`<セッション名>:<window id>.<pane id>`）が相手のペインと
      同じときだけ使う（Claude Code 2.1.283 の実測、2026-09-28。ファイルには `cwd` と `sessionId` も在る）。引けなければ
      `--resume` を止め、`--new` を案内する。
    - 対象が codex の Worker のペインなら、下の Codex のペインを起動する形と同じ見つけ方とフラグで再起動する。codex の会話の id（thread の id）は
      環境の変数でなく、端末の codex が話している thread の rollout（`~/.codex/sessions/…/rollout-*.jsonl`）の
      1 行目の `session_meta` から引く（`harness sessions` と同じ読み手。codex-cli 0.162.1 では、rollout を開くのは端末でなく、`CODEX_HOME` ごとに
      共有される `codex app-server` の daemon で、端末とは unix socket の相手で結ぶ）。rollout の `cwd` が相手のプロセスの cwd と同じ thread が
      ちょうど 1 つで、ほかの端末が話しているかもしれないものでないときだけ使い、引けなければ（同じ cwd で別の端末が動いているときを含む）
      `--resume` を止めて `--new` を案内する。再起動した後の 2 回目の `--resume` も同じ読み方で通る。
    - 止めるのは、打った側が Organizer でない・打った側の `TMUX` のソケットの先が、打った側を起動したサーバと違う・
      打った側のエージェントが、打った側のペインの中に居ない（ソケットの先にサーバが無いときは、こちらで止まる）・tmux が答えず状態を確認できない（時間切れと、無いことを言わない断り）・対象のペインが無いか別の tmux セッションに在る・エージェントが
      1 つに決まらない・対象の役割が worker でない（Organizer のペインを含む）か決まらない・TMUX_PANE が対象と
      違う・対象の置き場が同じリポジトリの clone でない（git の最初の commit で見分ける）・対象の置き場に役割文が
      無い・`--resume` で会話の id を引けない・`[launch]` から組むのに設定に commit していない変更がある、とき。
      どれも `--check` でも止め、理由を出す。打った側のサーバとエージェントの 2 つは、上の項目のとおり、対象を探す前に打った側のペインで確認する。
    - 打った側は終わらないので、遅らせずに（0 秒で）対象のペインを再起動する。記録には誰が打ったか（`by_pane`・
      `by_role`・`by_session`）を足す。再起動した Worker の `--status` と SessionStart の知らせは、「organizer の
      ペイン（ペイン id・セッション id）から harness restart --resume で再起動された」と出す。`by_*` は無くてもよい欄に
      してある。バージョンアップするときは古い restart が書いた記録を新しい SessionStart が読むため。
  - Organizer は Issue を閉じたら、担当していた Worker のペインに `harness restart --worker N --closed` を打つ
    （ユーザの決定、2026-10-04）。前のタスクの会話を次のタスクに持ち込まないため。差し戻しは
    閉じる前に行うので、閉じるまでは会話を残す（差し戻したときに前の作業の文脈がある方がよい）。
    - `--closed` がすることは、設定の `[harness]` の `worker_on_close` が決める: `auto`（既定）は、セッションが動かしている CLI が導入済みのものより遅れていれば
      `--new` と同じ建て直し、遅れていなければ（遅れを決められないときも）`/clear` を送る（遅れの判定は、watch の「遅れたセッションの自動の再起動」と同じ。建て直しを、担当の終わりの 1 回にまとめるため。
      ユーザの決定、2026-11-13）・`clear` は、いつもそのセッションへ `/clear` を送る
      （同じプロセスが続き、会話の id だけが新しくなる。ペインの建て直しは、Remote Control のセッションを新しくして、ユーザのスマートフォンへ
      新しいセッションの通知を送るので、遅れを直すときだけにする。ユーザの決定、2026-11-13）・`restart` はいつも `--new` と同じ建て直し・`none` は何もしない。Codex のペインは `auto` でも `clear` でも建て直す。
      `--check` は、`auto` が比べた 2 つのバージョンと、どちらを選んだかの理由を出す。
      前のキー `restart_worker_on_close` は、`worker_on_close` が書かれていないときだけ読む（true は `restart`、false は `none`）。
      既定値はコードが正本（→ [キーの一覧はコードが正本](./configuration.md#キーの一覧はコードが正本)）。設定を読んで分岐するのは
      restart で、Organizer は設定によらず同じコマンドを打つ。分岐を役割文に書くと、Organizer の読み違えを止める検査を
      作れないため。
    - `auto` が建て直す側を選んだときも、同じ条件（下の `/clear` の条件）を通す。合わなければ、再起動せずに理由を出して終了コード 1 で終わる（値が同じなら、バージョンによって打ってよい時点が変わらない）。
      `restart` を明示した設定は、この条件を見ない。
    - `/clear` を送るのは、全部がそろったときだけ: 担当が終了している（`tasks accept` か `tasks withdraw` の後）・セッションが idle・入力欄に打った文が無い・
      そのセッション宛ての保留のメッセージが無い（ペインがコピーモードでなく、直近 10 秒にキーが押されていない）。合わなければ、送らずに理由を出して終了コード 1 で終わるので、
      条件が直ってから打ち直す。送った後は、会話の id が替わるまで（6 秒まで）確認し、`harness sessions`・`harness message`・`harness tasks` は約 1 秒で新しい会話を読む。
      前の identifier 宛てのメッセージは、送り手に断られる（保留にならない）。前の会話の id を冠した `tmp/claude-<8 桁>-*/` は、持ち主が終わったものとして読める。
      理由と測った条件（書きかけの文・許可の確認の画面・バックグラウンドの shell で何が起きたか）は agents-harness の docs/decisions/restart.md の
      「担当が終わった Worker のペインは /clear で会話を替え建て直しは遅れたバージョンのときに限る」。`auto` が遅れを読んで選ぶ形に改めた理由は、同じファイルの
      「担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る」。
    - `auto` が「遅れている」と決めるのは、セッションの記録のバージョン（起動したときのもの）が、`<コマンド> --version` の導入済みのバージョンより、数としてちょうど古いときだけ
      （`harness watch` の自動の再起動と同じ判定を、そのまま使う）。どちらかが読めない・導入済みより新しい・順位をつけられないときは遅れていると決めず、`/clear` を送る。
    - Codex のペインは、`auto` のときも `clear` のときも `--new` と同じく建て直す（Codex の `/new` は 2 段の操作で、会話の識別子の切り替わりが遅れるため、送らない。バージョンは読まない）。建て直しは、
      CLI のバージョンが遅れているセッションを `harness watch` が再起動する形（`[watch] sessions_auto_restart`）でも行われる。
    - 再起動するとき（`restart`）は `--new` と同じで、止める条件も同じ。
    - 担当が終わった Worker の clone の作業用のディレクトリ（`tmp/claude-<8 桁>-*/`）は、`harness tmp-clean --worker <番号>`（`--check` は消すものを出すだけ）で消える。名前の 8 桁が、今動いているどの会話の id の先頭 8 桁とも
      違うものが消える（`/clear` の後は、プロセスが生きたまま会話の id が変わるので、プロセスの生死でなく会話の id で決める）。担当が終わった（`tasks accept`・`tasks withdraw` を済ませた）clone だけで、作業中・差し戻し・
      報告済み・記録が無い担当は、落ちた後の復旧に使うので消さない。git が追跡するファイルを含むもの・`claude-` で始まらない名前・symlink・Organizer の clone は消さない。会話の id を読めないときも消さない。
      `[harness] worker_tmp_clean` を false にすると消さない。`restart --worker <番号>` の `--closed` と `--new` も、ペインを tmux へ渡した後に同じ処理を回し、`--closed` の `clear` は、`/clear` で会話の id が替わった後に回す。Codex のセッションが作ったディレクトリも、会話の id が
      動いているどれとも違えば消える（理由と測った条件は agents-harness の docs/decisions/tmp-clean.md の「担当が終わった Worker の作業用のディレクトリは破棄する」）。
    - 読むのは打った側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない変更・読めない設定・
      型の合わない値は、既定値に倒さずに `--check` でも止める。自分のペインを指したときと、指したペインが無いときも
      止める（後者は none でも止める）。設定を読むのは打った側の Organizer の clone で、起動し
      直すのは Worker のペインなので、restart が自分のペインで `[launch]` を読み直さない理由（上）には当たらない。
      フラグは `--new` と同じく `[launch]` から組む。
    - 再起動すると（`restart` と Codex のペイン）Worker の名前（会話の id の先頭 8 桁を含む）が変わり、背景の作業（Monitor・背景の Bash）も停止する。`/clear` は、同じプロセスが続くので、どちらも起きない。
      閉じた時点の Worker には進行中の作業が無い。次の割り当ては、ListAgents で名前を確認してから送る。
  - Organizer は、Worker の数を `harness workers` で決める（ユーザの指示、2026-10-31）。Worker が要るだけ起動して、要らない
    Worker を残さないため。受け持つのは clone と tmux の操作だけで、Issue の割り当てと検証は Organizer が行う。
    - `harness workers list` は、今の Worker と数を、`[launch]` の `min_workers`（最小。既定 2）と `max_workers`（最大。既定 4）と並べて出す。
      `add [--agent claude|codex]` は、次の番号（2 以上で最小の空き番号）の clone を無ければ origin から用意し（在れば触らない）、
      tmux のペインを作り、Worker を起動する。`remove --worker <番号>` は、そのエージェントを終わらせてペインを閉じる。`add` と `remove` は
      `--check` で、何も書かずにやることを出す。最大を超える `add` と、最小を割る `remove` は、理由を出して止まる。
    - Worker と数えるのは、`add` と `start` がペインに付けるオプション `@agents-harness-worker` を持つペイン（エージェントが終わって
      シェルだけが残ったものも数える）と、オプションを持たないペインのうち、エージェントが動いていて cwd が Organizer の clone の隣の
      `<名前><番号>` であるもの（オプションを付ける前の配置で起動したペイン）。オプションもエージェントも無いペインは、シェルの
      置き場が Worker の clone でも数えない（人が開いたシェル）。
    - この数え方は 1 つで、`workers` の全部の動詞・`restart --worker <番号>`・`stop`・`start` が同じものを通る。`restart --worker <番号>` は、その番号に当たるペインが 1 つでないときは、ペインの id を並べて止まり（`--pane` で指す）、
      印を持つペインのエージェントが Worker の clone の外で作業しているときも、作業の場所を言って止まる（意図して再起動するのは `--pane`）。
    - 1 つの window に置く Worker のペインは 4 つまで。5 つ目からは `workers-2` …の次の window に置く。足した後と減らした後は、
      window の中のペインを等幅に並べ直す。
    - 起動の行は、`restart --new` と同じく commit した設定の `[launch]` の `worker_flags`（`--agent codex` は `codex_worker_flags`）から組む。
      配置のファイルは読まないので、許可された `add` が、配置の書き換えで任意のコマンドを走らせることはない。止める条件は、restart が
      ほかのペインを再起動するときと同じ（打った側が Organizer・`TMUX` のサーバの pid・エージェントがペインの中に居る・設定が HEAD と同じ）で、
      `--check` でも止める。`list` は Organizer でなくてもよい。Organizer でない側が打ったときの文は、`workers` の `add` と `remove` を
      打てるのが Organizer のペインだけだと書く。
    - `remove` は、作業を失わないために止める: エージェントが busy か waiting・Claude のエージェントの状態を読めない・clone に commit
      していない変更がある・どの remote にも無い commit がある。エージェントの居ないペインと、状態を読めない Codex のエージェントには、
      clone の確認だけを掛ける。`--force` は無い。Worker がまだ Issue を持っているかは harness に分からないので、Organizer が見る:
      Issue を閉じた時点の Worker は、報告を終えて idle で、clone の変更も push 済みなので、そのまま減らせる（減らす理由は再起動したことではない）。閉じたときの Organizer は、渡す Issue が無く数が最小を超えていれば `remove` を、そうでなければ `restart --worker N --closed` を打ち、両方は打たない。
      clone は消さない（他の clone の作業ツリーと commit も書かない）。
    - 規則は `.claude/settings.json` の `permissions.allow` に、下位コマンド全体で 1 つ（`harness workers:*`）届く（ユーザの決定、2026-10-31）。
      理由は agents-harness の docs/decisions/restart.md の「Worker の数は設定の最小と最大の範囲で harness workers が足し引きする」。
  - Claude Code の auto mode の分類器は、セッションが tmux で自分を操作することや、`install`・`sync --to`
    を止めることがある（別のリポジトリでの実測、2026-09-27〜28）。restart を含む agents-harness の下位コマンドを通す規則は、
    `.claude/settings.json` の `permissions.allow` に sync の配線が届ける（ユーザの決定、2026-09-28。一度届けた規則は後のバージョンで取り下げ
    られないことは承知のうえ。例外として、改名前の名前の規則は sync が名指しで取り下げる）。載せる下位コマンドの一覧の正本は配線（`src/agents_harness/wiring/claude-settings.json`）。
    リポジトリの設定が名指すコマンドやコードを走らせる下位コマンド（check・guard-cases）は、エージェントが設定に
    任意のコマンドを書いて確認なしに走らせられるので載せない。git の操作の許可も載せない。
    - 規則はコマンドの文字列の前方一致なので、`harness restart --resume` か、bootstrap をパスで呼ぶ形で打つ。
      バージョンアップの後は後者にする（上）。bootstrap をパスで呼ぶときは、リポジトリのルートからの相対の形
      （`.agents/harness/bin/bootstrap restart --resume`）で打つ。
      絶対パスで打った形には当たらない。ハーネスのリポジトリの規則は、bootstrap のパスをこのリポジトリの置き場にした
      同じ並び。
    - 手で足してあった規則はそのまま残る（sync は和集合で混ぜる）。

既定では、起動するエージェントの Remote Control を有効にしてある。別の端末からセッションの状態を見て
指示を送れるようにするため。有効かどうかをユーザの環境設定に任せると、テンプレートから作った別の
マシンでは黙って無効になり、同じ手順で同じことができない。Remote Control のセッション名の prefix も
役割ごとに付ける。prefix の既定は hostname なので、付けないと 1 台の上の Organizer と Worker が
名前で見分けられない。切りたいときは `[launch]` の値からその引数を外す。値の形は設定にあり、
起動係は何も足さない。

この prefix が効くのは Remote Control の側の名前だけで、`ListAgents` が並べる名前（SendMessage の
宛先）には効かない。宛先の名前は session-title の hook（agents-harness の
crates/agents-harness/src/hooks/session_title.rs）が付け、役割は配置がペインのコマンドに付ける
`AGENT_ROLE=<役割>` から読む（`[session]` の `role_format`。既定では
`<作業ツリー名>-<役割>-<session_id の先頭 8 桁>`）。tmux サーバの環境には入れない。既に動いている
サーバで開いたペインでは空になる（起動係が `${AGENT_REPO_NAME}` を自分で入れるのと同じ理由）。

配置に相対パスを書かない。tmuxp 1.74.0（libtmux 0.61.0・tmux 3.4）で測ると、pane の置き場を
相対で書いた場合は window の置き場から解決し、window にそれが無いと読み込みごと落ちる。環境変数は
session・window・pane のどこでも展開され、打った場所に依存しない（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

Codex のペインも起動できる（ユーザの決定と Organizer の判断、2026-09-27）。下の実測の条件は、
codex-cli 0.157.1・tmux 3.4・2026-09-27、agents-harness の clone を使い捨ての tmux サーバで起動した codex。

- 起動するのは Worker のペインだけにする。Organizer は `ListAgents` と SendMessage で割り当てと検証を回すが、
  Codex はどちらも持たず、`ListAgents` の一覧にも載らない（セッション名の hook も動かない）。Codex の Worker には
  指示も報告も SendMessage では届かないので、ユーザがペインで渡すか、Issue のコメントでやり取りする。
  コードでは止めず、配置を書く側が守る。
- 配置の行は `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <役割文>)"`。
  - 先に `codex update` を挟む（ユーザの決定）。最新のバージョンでも入れ直して終了コード 0 で終わり、対話の確認は
    出なかった（中で、対話しない形のインストーラをネットワークから取って走らせる）。ネットワークに出られないときは
    失敗して、`&&` なので codex は起きないと見込む（測っていない）。
  - `AGENT_ROLE` は 2 つ目の codex の前に置く。シェルの前置きは 1 つのコマンドにだけ効く。
  - 役割文は `-c developer_instructions` で渡す。claude の `--append-system-prompt` に当たる設定のキーで、
    道具を使う前に役割を聞くと、役割文どおりに Worker で質問の送り先は Organizer と答えた。`-c` の値は TOML と
    して読めなければ生の文字列になり、役割文は `# ` で始まる（TOML では注釈）ので、生の文字列として渡る。
    位置引数の発言は、ユーザの発言として送られ、resume のたびに増えるので使わない。`AGENTS.md` は役割で
    分けられない。
- Codex に足す引数は `[launch]` の `codex_organizer_flags` と `codex_worker_flags`。claude とはフラグの体系が違うので
  混ぜない。既定は空で、モデルや sandbox はユーザの Codex の設定に任せる。
- `--no-daemon`（共有の app-server daemon を使わないフラグ）は足さない。codex は既定で共有の daemon を使い、動いていた
  daemon のプロセスの環境には `TMUX_PANE` と `AGENT_ROLE` が無かった。それでも道具のコマンドには、daemon を使う
  形でも使わない形でも、ペインの codex の `TMUX_PANE`・`TMUX`・`AGENT_ROLE` が渡った（sandbox の read-only と、
  sandbox の外の両方）。会話の id は `CODEX_THREAD_ID` で渡る（`CODEX_SESSION_ID` も同じ値）。
- Codex の hook は、clone ごとにユーザが信頼を与えるまで動かない（信頼はユーザの Codex の設定に書かれ、ハーネスは
  書かない）。hook を足すバージョン（`message-stop`）へ上げると、Codex は「Hooks need review」と信頼し直しを求める。信頼し直すまで、
  Codex の送り箱は届かず、保留の通知は届かない（idle の宛先への `send` が打つ通知だけが届く）。信頼した clone では、`--no-daemon -s read-only` の codex に `git add -A` を頼むと、guard の
  PreToolUse が止めた。
- 信頼されていない clone で新しく始める Codex は、最初のプロンプトの前に 2 つの画面で止まる: フォルダの信頼（`Trust this folder?`）と、
  続けて hook の信頼（`Hooks need review`）。`harness workers add --agent codex` と、Organizer が打つ `restart --worker <番号> --new`
  （`--closed` を含む）は、起動の後にペインの画面を最大 45 秒読み、どちらかの画面で止まったことをペイン id と画面の名前つきで出力に出す
  （最初のプロンプトが走ったときは、通ったと出す。終了コードは変えない）。ハーネスは画面に答えず、信頼も書かない。ハーネスが作った Worker の clone
  では、Organizer が、ユーザの承認を得てから画面に答える（ユーザの決定、2026-11-08。2026-11-03 は承認なしで答えてよいとした）。手順は Organizer の役割文の「Codex の信頼の画面」。理由と測った条件は
  agents-harness の docs/decisions/restart.md の「新しく始める Codex が信頼の画面で止まったことを workers add と restart が出力に出す」。
- `harness restart` も Codex のペインで動く。親を辿って最初に在る claude か codex を、そのペインのエージェントとする。
  - 共有の daemon も「codex」を名乗るので、見つけた codex がこのペインのシェルの子孫でなければ止める。
  - フラグは codex の argv から使い回し、役割文（`-c developer_instructions=…`）・resume の選び方・位置引数を外す。
    起動の行は配置と同じ形で、続けるときは後ろに `resume <会話の id>` を付ける。再起動したことの記録も同じく書く。
  - ハーネスが組む新しく始める行（`harness workers add --agent codex`・`restart --new`・`--closed`・dashboard の新規）は、最後の位置引数に最初の
    プロンプトを渡す（ツールを使わず、何もせずに、次の指示を待つ、という内容）。Codex は最初のターンまで rollout を作らず、
    それまでは `harness sessions` に載らないので、`harness message send` は「当たる生きている対話のセッションが無い」で止まる。
    最初のターンを走らせると rollout ができ、ターンの後は idle で載る。起動してから載るまでは、最初のターンの長さ（モデルの
    呼び出し 1 回）と、信頼の確認の画面にユーザか Organizer が答えるまでの時間がかかる。載る前に `message send` が止まったら、少し待って
    打ち直す。続ける行（`resume <会話の id>`）は rollout が在るので渡さない。Claude の行は変わらない。配置に書いた Codex のペインの行（上の従来の形）は、ハーネスが組む行でないので、プロンプトを渡さない。
    `harness start` が `min_workers` の数だけ開く Worker は Claude だけである。理由は
    agents-harness の docs/decisions/restart.md の「新しく始める Codex には最初のプロンプトを渡す」。
  - Codex の sandbox の中からは動かせない。read-only の中ではプロセスの名前空間が分かれて祖先が `sh` だけになり、
    tmux のソケットには「Operation not permitted」で届かなかった。sandbox の外（`-s danger-full-access`）では、
    祖先に sh・ペインの codex・ペインのシェルが並び、tmux にも届いた。restart は sandbox の中から打たれたら、
    sandbox の外で打つ（承認を求めて外で走らせる）よう理由を出して止める。
  - Codex には SessionStart の知らせが無いので、再起動したかは `restart --status` で確認する。
