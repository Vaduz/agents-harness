# Worker の担当の決定

Worker の担当（どの clone がどの Issue を持ち、今どの段階か）を機械が記録する入口 `harness tasks`（assign・reject・accept・withdraw・report・list・brief）と、watch の表示と知らせに関する決定を置く。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、現在の形の説明は
[src/agents_harness/docs/multi-agent.md / 割り当てと報告](../../src/agents_harness/docs/multi-agent.md#割り当てと報告)にある。

# Worker の担当は clone ごとの追記だけの記録から読み、機械で見る

- 症状: Worker の担当を持っているのは、Organizer の会話の文脈と SendMessage の履歴だけで、ディスクに記録が無かった。Organizer の会話が圧縮・再起動されると担当の把握はその文脈に頼るしかなく、Worker のセッションが落ちても、人か Organizer が気付くまで Issue は止まったままだった。割り当てることと伝えることが別々の操作で、ずれる余地があり、「1 つの clone に 1 つの Issue」の規則と、報告の前提（commit して push した）は、読んだ Organizer が判断するだけだった。
- 決定:
  - 記録は、リポジトリごとの追記だけのファイル `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/tasks/<リポジトリ>/events.jsonl`（メッセージの置き場の隣。clone の外。権限は持ち主だけ）に置き、刈らない。`<リポジトリ>` は Organizer の clone のディレクトリ名と、その実体のパスの sha256 の先頭 8 桁（同名で別の場所のリポジトリを混ぜない）。GitHub の assignee と label は使わない。
  - 1 行は 1 つのイベントで、`schema`・`event`・`at`・`repo`・`issue`・`clone`（担当を結び付ける鍵。pid と会話は再起動で変わる）・`worker`・`by`（役割・clone・会話の識別子。`harness sessions --json` の `identifier` と同じ形なので、後のイベントのログ・グラフ・セッションの検索がそのまま結べる）を持つ。種類は `assigned`（`session`・`message`・`note`）・`reported`（`commit`・`message`・`summary`）・`accepted`・`rejected`（`reason`・`message`）・`withdrawn`（`reason`）・`alerted`（`kind`・`message`）。形の正本は `src/agents_harness/schema/task-event.schema.json` と `crates/agents-harness/src/tasks/core/event.rs` で、判定表が 2 つを揃える。読み手は読めない行を飛ばして数える。
  - 今の担当は、記録を頭から読んで clone ごとに決める。`assigned`・`rejected` は作業中、`reported` は報告済み、`accepted`・`withdrawn` は終了。clone が持たない Issue へのイベントは読みに入れない。`alerted` は、その段階の間だけ持ち、段階が変わると捨てる。
  - コマンドの名前は `harness tasks`。既存の `harness message`（send・read・list）と `harness workers`（list・add・remove）が名詞 + 動詞の形なので、それに合わせた。`assignments` は、Worker が毎回打つ `report` には長い。文では「担当」と書き、用語の表（terms.md）に足した。
  - Organizer が `assign`（記録 + Worker へ伝達）・`reject`（記録 + Worker へ伝達。理由が要る）・`accept`（記録だけ。Worker へは伝えない）・`withdraw`（記録だけ。担当中のセッションが無いと知らされた後に付け替えるために要る）・`list`、Worker が `report`（記録 + Organizer へ伝達）を打つ。伝達は `harness message` の道（`message::io::relay`）を使い、`harness message send` の本体もそれを使う。
  - 機械で見ること: 終わっていない担当を持つ clone への割り当てと、ほかの clone が持つ Issue への割り当ては断る。報告は、clone に commit していない変更か、どの remote にも無い commit が在れば断る（`workers::remove` の `clone_hold` を使い回す）。報告・差し戻し・受け入れ・取り下げは、clone が持つ Issue の、受ける段階の担当にだけ通す。判定と書き込みは、記録の lock を 1 回取って行うので、2 本の割り当てが同じ判定を両方通ることはない。
  - 打った側の役割は、打った clone で決める。`AGENT_ROLE` には頼らない（役割を持たないペインがある）。clone と隣の clone からの決め方は、次の「Worker の clone と Organizer の clone は、clone の並びと設定の上限で決める」に直した（最初は配置の `${AGENT_REPO_ROOT}<番号>` から読んでいたが、今の配置の雛形は Worker を名指さないので、どの clone も見つからなかった）。
  - 伝達が先、記録が後。記録だけが残って届いていない形は無言で止まるが、伝えた後に記録を書けない形は、コマンドがエラーを返すので気付ける。伝えた後に記録を書けなかったときは、どの段まで済んだか（メッセージの id）と、記録だけを足す打ち方（同じコマンドに `--record-only <メッセージの id>`）をエラーの文に出して止まる。そのまま打ち直すと二重に届くため。`--record-only` も判定は通る。
  - Codex の sandbox の中の `report` は、判定をその場で行い（clone の git と記録の読みだけなので、書けない場所を要しない）、メッセージの件と、記録の件（メッセージの件と同じ id に `task` を付けた JSON のファイル）を、TMPDIR の下の送り箱に残す。Stop の hook（`message-stop`）がメッセージを届けた後、その件を記録に書く。件が持つのは Issue・commit・要約・打った時刻だけで、役割・clone・会話は hook 自身の clone と会話から決め直すので、件は別の Worker を名指せない。記録するのは、メッセージが届いていて、担当がまだ作業中のときだけ。
  - `list` は、配置が挙げる Worker ごとに、記録が残した担当と、そのとき読む生きているセッションの状態（`harness sessions` と同じ読み）を突き合わせて出す。watch が止まっていても正しい。
  - Worker のセッションが起動・再起動したとき、SessionStart の hook が、その clone の担当（Issue・段階・割り当てた時刻・差し戻しの理由）を context に入れる。記録は読むだけで作らない（Organizer の clone では、記録の持ち主の claim だけを書くことがある。→ [claim するのは Organizer の clone のコマンドと SessionStart だけ](./records.md#claim-するのは-organizer-の-clone-のコマンドと-sessionstart-だけ)）。
- 理由と却下した案: 記録を clone の外に置くのは、メッセージの置き場と同じく、clone をまたぐ事実（誰が何を持つか）を、どの clone の作業ツリーにも書かないため（ユーザの決定）。却下した案:
  - GitHub の assignee と label: 全エージェントが同じ gh のログインを使うので Worker を区別できず、派生リポジトリが GitHub を使うとは限らない（ユーザの決定）。
  - 記録を先に書いて、伝達を後にする: 記録だけが残り、相手に届いていない状態が無言で続く。
  - 記録を刈る（メッセージの記録は新しい行だけに刈る）: 担当は頭から読んで決めるので、刈ると担当が消える。1 行は数百バイトで、年単位でも小さい。
  - 役割を `AGENT_ROLE` で決める: 手で起動したペインは持たない。
  - 鍵を clone のパスだけにする・origin の URL にする: 前者は別の場所の同名のリポジトリが混ざり、後者は origin の無い派生リポジトリで使えない。
  - 受け入れも Worker へ伝える: Worker は報告の後、次の割り当てを待つだけなので、伝える必要が無い（Organizer の判断）。
- 確認（2026-11-10）: 判定表は、状態の読み（割り当て・差し戻し・報告・受け入れの並び）・割り当ての拒否と通過・報告の拒否と通過・役割・SessionStart の文・記録の形（Schema との照合）・送り箱を、落ちる例と落ちない例を対で持つ（`crates/agents-harness/src/tasks/`、`crates/agents-harness/tests/tasks.rs`）。伝えた後に記録できなかった場合は、記録を読み取り専用にして、メッセージが送られ・記録が書かれず・エラーの文が段と直し方を言い・直し方で記録だけが書かれ・メッセージが二重に届かないことを 1 対で確かめた。
  実物は、隔離した環境（`docs/host-measurement.md` の手順。Claude Code 2.1.322 の `--model haiku`・codex-cli 0.167.0、使い捨ての tmux サーバ）の、Organizer（Claude）と Worker（Claude と Codex）で、割り当て → Worker への到着 → 報告（Codex は sandbox の中から）→ 受け入れ、を回した。打ったコマンドは、Organizer のペインの Bash から `harness tasks assign 656 --worker 2 --note 'measure'`・`harness tasks accept 656`・`harness tasks assign 700 --worker 3`、Worker のペインから `harness tasks report 656 --summary done`（Claude）と `harness tasks report 700 --summary done`（Codex の sandbox の中）。結果は、Worker の通知の行・記録の `assigned`・`reported`・`accepted` と、`harness tasks list` の段階（作業中 → 報告済み → 終了）。Codex の `report` は、送り箱 `/tmp/agents-harness-<uid>/outbox/<会話の識別子>/` にメッセージの件と記録の件の 2 つを残し、Stop の hook を手で打つと、メッセージが Organizer に届き、記録が `reported` になった。
- 未確認: Codex の Stop の hook の配線と信頼は、隔離した環境に作っていないので、hook は手で打った（`harness hook message-stop`）。隔離の手順は TMPDIR を替えないので、隔離した Codex の送り箱は、ユーザの `/tmp/agents-harness-<uid>/outbox/` の下の、自分の会話の識別子のディレクトリに作られた（後で消した）。macOS は確かめていない。
- 出どころ: 2026-11-10。ユーザの決定（記録の正本はローカルの追記だけの記録・異常は Organizer に知らせるだけ・自動の割り当ては作らない・記録の項目は後のログとグラフの土台になる形にする）、Organizer の設計の確認（`withdraw` を足す・`accept` は記録だけ・刈らない）、Worker の実装。

# watch は担当のセッションが無いときと、報告しないまま idle が続くときに Organizer へ 1 回だけ知らせる

- 症状: Worker のセッションが落ちても、報告しないまま止まっていても、人か Organizer が気付くまでその Issue は止まったままだった。担当の付け替えは、clone に作業途中の変更が残っているかもしれないので、機械が決められない（ユーザの決定）。
- 決定:
  - watch は、作業中の担当だけを見る。報告済みは Organizer を待ち、終わった担当は何も待たない。知らせは 2 つで、担当の段階ごとに 1 回だけ、そのリポジトリの Organizer へ、送り主 `harness` のメッセージで送る。付け替えも再起動もしない。
    - `no-session`: 担当の clone のセッションが、3 分（定数）途切れず無い。
    - `idle`: 担当の clone のセッションが、報告しないまま `[watch] task_idle_minutes`（既定 30。0 でこの知らせだけを止める）分 idle でいる。
  - 「1 回だけ」は、知らせを `alerted` の行として記録に書いてから送ることで守る（watch を再起動しても、複数の watch が動いても、二度言わない）。書く前に、記録の lock の下で、担当がまだ作業中で、その種類が書かれていないことを確かめ直す。受ける Organizer のセッションが無いときは、書かず、また試す。
  - watch はマシン全体のセッションを見るので、知らせはリポジトリごとに分ける。記録は、Organizer の clone を `root` に覚え（`assign` が書く）、知らせはその clone の生きているセッション（役割 `organizer` を優先）へ送る。
  - セッションの表に TASK の桁（`#<Issue> 作業中`・`#<Issue> 報告済み`）を足す。担当を持つセッションが 1 つも無いときは、桁を描かない。`--json` は `tasks`（pid → Issue と段階）を持つ。設定は `[watch] tasks`（既定 true。桁と知らせの両方を止める）と `task_idle_minutes`。`harness watch --once` は知らせない（観察だけ）。
- 理由と、測った数字:
  - idle の既定 30 分: Worker が idle になるのは、Organizer の返事待ちか、ターンが終わって止まったとき。busy の間（長いビルド・検査）は idle にならない。5 分（自動の再起動の待ちと同じ）は、Organizer が別の Worker を見ている間の通常の返事待ちで鳴る。実測は、このマシンのメッセージの置き場（2026-11-01 以降の 21 通）にある、返信（`replyTo`）のあるメッセージの、元のメッセージから返信までの間隔 6 件で、49・134・181・278・571・586 秒（最小 49 秒・中央値 230 秒・最大 586 秒）。30 分（1800 秒）は、最大の約 3 倍で、半日気付かない停止よりずっと短い。件数が少なく、Claude 同士の SendMessage の返事は置き場に無いので、値は仮のまま、設定で変えられる形にした。
  - `no-session` の 3 分: セッションの再起動（`harness restart`・自動の再起動）は、ペインのプロセスを入れ替える間だけセッションが無い。再起動の待ちは 2 秒で、隔離した環境での `harness restart --resume`（2026-11-10）は、打ってから 30 秒後の観察で、新しいエージェントのプロセスが動いていた（1 回。起動にかかった時間そのものは測っていない）。3 分は、それより十分長く、自動の再起動や起動の遅れの余白を見込んだ値で、足りなければ定数を変える。
- 確認（2026-11-10）: 判定表は、段階ごとに 1 回（再起動した watch でも）・セッションが戻ったときに数え直す・閾値の前と後・busy と waiting では鳴らない・知らせを止める設定・受ける Organizer が居ないとき書かない・知らせの途中で取り下げられた担当には送らない、を落ちる例と落ちない例の対で持つ（`crates/agents-harness/src/tasks/core/alert.rs`、`crates/agents-harness/src/watch/cli/task_alerts.rs`）。
  実物は、隔離した環境で `harness watch`（`[watch] task_idle_minutes = 1`）を動かし、Worker 3（Codex）を担当中のまま idle にし、Worker 2（Claude）のペインを `tmux kill-window` で終わらせた。`idle` の知らせは 15:40:39 に Organizer へ届き、`no-session` の知らせは、ペインを終わらせた 15:39:43 の 197 秒後の 15:43:00 に届いた（3 分 + watch の読みの間隔 15 秒の内）。それぞれ 1 回で、その後 75 秒以上待っても重ならなかった。dashboard の TASK の桁は、報告済みの担当に `reported` の段階を出した。Organizer の Claude は、知らせを読んで自分で `harness tasks withdraw` を打った。
- 未確認: idle の既定の 30 分そのもの（実物は 1 分で確かめた）。Claude の Worker が idle になる経路（実物の idle の知らせは Codex の Worker で確かめた。判定は同じ行を通る）。macOS。
- 出どころ: 2026-11-10。ユーザの決定（異常は Organizer に知らせるだけ・付け替えと再起動は Organizer が判断する）、Organizer の確認（idle の閾値は `messages.jsonl` で実測してから確定し、測った数字を記録に書く）、Worker の実装。

# idle の知らせは、割り当ての時刻より前の idle を数えない

- 症状（実測、2026-11-13）: 前の担当を終えてから 30 分以上 idle だった Worker に、担当を割り当てた 139 ミリ秒後に、`idle` の知らせ（報告しないまま 30 分以上 idle）が Organizer に届いた。10 秒後の `harness sessions` では、その Worker は busy で、割り当てを受けて作業していた。知らせの文は付け替え（`harness tasks withdraw`）を促すので、動き始めた担当を引き上げる誤りにつながる。
- 原因（コードで確かめた）: 判定が、セッション自身の idle の長さ（`idle_seconds`。セッションが idle になった時刻から数える）だけを閾値と比べていて、担当の段階が始まった時刻を見ていなかった。割り当ての前から続く idle が、割り当ての後の「報告しないまま idle」に数えられた。
- 決定:
  - 数える idle の長さは、セッション自身の idle の長さと、段階が始まってからの時間の短い方にする。つまり、セッションが idle になった時刻と、段階が始まった時刻（割り当て、または報告を差し戻した時刻）の、遅い方から数える。差し戻しも同じ形なのは、差し戻しも、idle の Worker へのメッセージで担当を戻すため。
  - 担当を伝えたメッセージ（差し戻しの後は差し戻しのもの。なければ割り当てのもの）が、宛先の hook で保留のまま（`state` が保留で、`readAt` が無い）の間は、`idle` の知らせを出さない。Worker にまだ渡っていないので、始められなかった責任は Worker に無い。渡れば、保留の間の時間も含めて、段階の始まりから数える（保留の間の長さは引かない）。メッセージが見つからないときは、保留として扱わない。
  - 段階の始まりの時刻が読めない（記録の時刻の形が違う）ときは、セッション自身の idle の長さだけで判定する（前と同じ）。
  - `no-session` の知らせは変えない（数えるのは、watch がセッションが無いのを最初に見てからの時間）。
  - watch の画面と `harness tasks list` の「idle N 分」は、セッション自身の idle の長さのまま。画面が見せるのは今のセッションの状態で、知らせの条件とは別のものなので、変えない。
- 確認（2026-11-13）: 判定表は、`crates/agents-harness/src/tasks/core/alert.rs` と `crates/agents-harness/src/watch/cli/task_alerts.rs` に、落ちる例と落ちない例の対で置いた。
  - 40 分 idle のセッションへ割り当てた直後は知らせない／割り当てから 29 分 59 秒でも知らせない／30 分で知らせる。
  - 割り当ての後に busy になり、その後 idle が 29 分では知らせない／30 分で知らせる。
  - 割り当てのメッセージが保留の間は、割り当てから 2 時間たっていても知らせない／渡った後は知らせる。
  - 段階の始まりの時刻が読めないときは、セッション自身の idle の長さで判定する。
  - 数える長さを「セッション自身の idle の長さ」だけに戻すと、前半の 2 つの判定表（`crates/agents-harness/src/tasks/core/alert.rs` と `crates/agents-harness/src/watch/cli/task_alerts.rs`）が落ちることを確かめた。
- 未確認: 実物の watch と Organizer での再現（判定表の入力は、実測の時刻と状態の形に合わせた）。保留のメッセージで知らせが止まる間に、メッセージが渡らないまま残る異常は、この知らせでは見えない（メッセージ側の `failed` の記録と `harness message` の一覧が見る）。
- 出どころ: 2026-11-13、Organizer が割り当ての直後にこの知らせを受け取った。Worker の実装。

# Worker の clone と Organizer の clone は、clone の並びと設定の上限で決める

- 症状: v2.36.0 の `harness tasks` は、Worker の clone と Organizer の clone を、配置の中の `${AGENT_REPO_ROOT}<番号>` の文字列から決めていた。今の配置の雛形は Worker のペインを名指さない（Worker は `harness start` の `min_workers` と `harness workers add` が作り、その clone は Organizer の clone の隣の `<名前><番号>`）ので、雛形の配置を使うリポジトリでは、どの clone も「どちらでもない」と決まり、割り当て・報告・一覧が全部断られた。判定表と実物の確認が、Worker を名指す配置を使っていたので、この形を通らなかった。
- 決定:
  - 役割は、`harness workers`・`harness start`・`harness message send --to worker:<番号>` と同じ規則（`worker_clone`。Worker の clone は Organizer の clone の隣の `<名前><番号>`）の逆として、clone と隣の clone だけから決める。配置・`AGENT_ROLE`・tmux・生きているセッションは使わない（端末からも sandbox の中からも同じ答えになる）。
  - clone `C`（名前 `N`）の Worker の読みは、`N` が隣の clone `X` の名前に番号 `d` を付けたもので、次を全部満たす `(X, d)`。`d` は符号も先頭の 0 も無い 1 以上の整数。`X` は git の clone で、`C` と同じリポジトリのもの（`origin` の URL が等しい。URL の書き方の違い（SSH と HTTPS・`.git` の有無）は、次の「`origin` の URL の比べ方」で同じと見る。どちらも origin が無ければ等しい。または、片方の `origin` がもう片方の clone そのもののパス。パスは絶対パスと `file://` の URL を、シンボリックリンクを解いた実体のパスで比べる）。`d` が `X` の認める番号（`X` の設定ファイルの `[launch] max_workers` + 1 以下。番号は 2 から数えるので、`max_workers` 個の Worker は 2〜`max_workers` + 1 を使う（→ [Worker の番号の上限は max_workers + 1 にする](#worker-の番号の上限は-max_workers--1-にする)）。書かれていなければ既定値。`X` の古い配置が `${AGENT_REPO_ROOT}<番号>` で挙げる番号も許す）。`X` 自身が Worker と読めない（読みを 1 つも持たない）。
  - 読みが 1 つなら Worker（Organizer の clone は `X`）、読みが無ければ Organizer、2 つ以上ならどちらでもない（断る）。`.git` を持たないディレクトリもどちらでもない。
  - `assign --worker <番号>` が受け付ける番号と `list` が出す Worker は、Organizer の clone の隣に実在し、同じ規則で Worker と読める clone だけ。clone が無い番号は「Worker <番号> の clone は無い」と断り、在る番号を並べる。記録の形は変えない。
- 理由と却下した案: 名前が数で終わる clone の取り違えを防ぐため、番号の上限（`X` の設定）・隣の clone の実在・origin の一致・「Worker は Organizer になれない」の 4 つで読みを絞る。このマシンの並び（2026-11-10。`max_workers = 8`）で読むと、`agents-harness` は読みが無いので Organizer、`agents-harness2`〜`7` は Worker（`agents-harness5` は 11-03 に作られた Worker 5 で、`workers add` がまた使いうる）、`agents-harness52`〜`55` は 10-17 の残りで、`(agents-harness, 52)` は上限を超え `(agents-harness5, 2)` は `agents-harness5` が Worker なので読みが無く、Organizer として扱う（Worker を持たない clone から担当を作らなければ害は無い）。この規則では、ペインから Worker を見つける `harness workers list` と `harness tasks list` は、この並びで食い違わない。却下した案:
  - 配置の文字列を読み続ける: 今の不具合そのもの。
  - `AGENT_ROLE` で決める: 手で起動したペインは持たない。
  - 生きている Organizer のセッションの cwd で決める: セッションが無い端末からの `list` と sandbox の中の判定で、答えが変わる。
  - 「自分の Worker を持つ clone は Organizer」と決める: 使われ続ける Worker の clone（`agents-harness5` など）が、自分の残りの clone（`agents-harness52` など）のせいで Organizer になり、Worker 5 の `report` が断られる。
  - clone を作るときに Organizer の場所を記録する（マーカー）: 下の限界を正確に直せるが、既存の Worker の clone に補完が要り、`start` が他の clone の `.git` に書くことになる。限界が実際に起きてから別に決める。
- `origin` の比べ方の理由: Organizer の clone に origin が無いとき、`harness start` と `harness workers add` は Worker の clone をその clone そのものから複製する（`crates/agents-harness/src/clone_prepare.rs` の `origin_url`）ので、Worker の origin は Organizer のパスになり、Organizer は origin を持たない。「origin が等しい」だけで同じリポジトリと見ると、origin の無い派生リポジトリでは、どの Worker も Worker と読めず、元の不具合と同じ形になる。そのため、片方の origin がもう片方のパスなら同じと見る。無関係なパスを origin に持つ clone と、パスでない URL の clone は、同じと見ない。
- `origin` の URL の比べ方の理由: 同じ GitHub のリポジトリを指していても、Organizer の clone が HTTPS（`https://github.com/<owner>/<repo>.git`）、Worker の clone が SSH（`git@github.com:<owner>/<repo>.git`）のように、clone ごとに書き方が違うことが実際にある（実機の並びでは、8 個の clone のうち 4 個が HTTPS、4 個が SSH だった）。書かれたまま比べると、SSH の Worker の clone は別のリポジトリと読まれ、`harness tasks` が Worker と読まず、発言の保管の鍵が別になり、`harness recall import` の対象から外れる。そのため、URL をホストとパスに分けて比べる。
  - 読む形: `<scheme>://[<user>@]<host>[:<port>]/<path>` と、scp の形 `[<user>@]<host>:<path>`。
  - ホストは小文字にして比べる。パスは、先頭と末尾の `/` と末尾の `.git` を除き、大文字小文字を区別して比べる。scheme・user・port は比べない。
  - 読めない形（ホストかパスが無い・相対パス）は、書かれたまま比べる。パス（絶対パス・`file://`）の扱いは変えない。
  - 限界: 同じリポジトリでもホスト名が違う書き方（GitHub の `ssh.github.com:443` など）は、別のリポジトリと読む。ポートを比べないので、同じホストの別のポートで動く別のサーバは、同じパスなら同じと読まれる。
  - 比べる関数の判定表は `crates/agents-harness/src/worker_clone.rs`、並びの判定は `crates/agents-harness/src/clone_place.rs`、取り込みの判定は `crates/agents-harness/tests/recall.rs`。
- 残る限界: 同じ origin の、互いに独立した 2 つの clone を別々の Organizer として使い、名前が数だけ違う場合（`app` と `app2` で、`app` の `max_workers` が 2 以上）、`app2` は `app` の Worker と読まれる。起きたときの直し方は、clone を作るときに Organizer の場所を記録する形で、別に決める。読みが 2 つ以上成り立つ clone は、どちらでもないとして断る（`max_workers` は 1 以上なので、`X1` は同じリポジトリなら常に `X` の Worker と読め、`X12` に 2 つ目の読みは付かない。実際には起きない形を、念のため断る）。
- 確認（2026-11-10）: 判定表は、読みの規則（`crates/agents-harness/src/worker_clone.rs`）・役割の決め方（`crates/agents-harness/src/worker_clone.rs`）・ディスクに在る clone からの決め方（`crates/agents-harness/src/clone_place.rs`）を、落ちる例と落ちない例を対で持つ。落ちない例は、隣の `<名前><番号>` が Worker・`<名前>` が Organizer・`agents-harness5` が Worker 5・古い配置が挙げる番号・origin の無い Organizer の clone から複製した Worker の clone（パス・`file://`・シンボリックリンクを通した形）。落ちる例は、`agents-harness52`（上限超えと Worker の Worker）・別の origin の隣の clone・無関係なパスを origin に持つ clone・上限を超える番号・`.git` の無いディレクトリ・先頭が 0 の番号・読みが 2 つ。結合の試験（`crates/agents-harness/tests/tasks.rs`）は、Worker を名指す配置を持たない clone で、割り当て・報告・差し戻し・受け入れ・Worker の clone からの割り当ての拒否・clone の無い番号の拒否を回す。

# 許可の規則 Bash(harness tasks:*) は配線で届ける

- 症状: 配る許可の規則に `Bash(harness message:*)` は載っていたが `harness tasks` は載っていなかった。そのため、Worker が完了の報告に `harness tasks report` を打つたび、Organizer が `harness tasks assign` などを打つたびに、ホストの許可の確認（auto mode なら分類器）を通っていた。
- 決定: 配線（`src/agents_harness/wiring/claude-settings.json`）の `permissions.allow` に `Bash(harness tasks:*)` を 1 行足す。このリポジトリ自身の設定（`.claude/settings.json`）にも同じ行を足す。足すのはこの 1 行だけで、`harness` を通さない bootstrap の形（`src/agents_harness/bin/bootstrap tasks …`）の規則は足さない（`harness message` の規則も 1 形だけ）。派生リポジトリへは次の版から届き、ユーザの `~/.claude/settings.json` には触れない。
- 理由: `harness tasks` が書くのは clone の外の担当の記録だけで、相手へ伝える道は `harness message` と同じ。許可の規則を `harness message` に載せた理由（決定の記録 message の「許可の規則 `Bash(harness message:*)` は配線で届ける」。打つのは harness が作った id だけを含む決まった 1 行で、SendMessage と同じ程度の操作）が、そのまま当てはまる。違いは、`assign`・`reject`・`report` が記録の書き込みを伴う点だが、書く先は clone の外の追記だけの記録 1 つで、作業ツリーにも他のリポジトリにも触れない。`--check` は何も書かない。ユーザの決定（2026-11-10）。
- 確認（2026-11-10）: 判定表（`crates/agents-harness/tests/hook_wiring.rs`）が、配線とこのリポジトリの設定の両方に `Bash(harness message:*)` と `Bash(harness tasks:*)` が在ること、規則を除くと許可されないこと、長い名前（`harness tasks-x`）は覆わないことを見る。

# report の宛先と watch の知らせの宛先は、Organizer の clone の中のセッションで決める

- 症状: `harness tasks report` は宛先を `harness message` の名前 `organizer`（役割 `organizer` の生きているセッション）で決めていた。手で起動した Organizer のペインは役割を持たないので、実運用で最初に打った `report` が「当たる生きている対話のセッションが無い」で断られた（記録は書かれない。伝達が先なので、記録だけが進む形にはなっていない）。決定の記録「打った側の役割は、打った clone で決める。`AGENT_ROLE` には頼らない」と、watch の知らせの宛先の決め方（clone の中のセッション）にも食い違っていた。
- 決定:
  - 宛先は、Organizer の clone（Worker の clone から決める。`here.organizer_root`）の中の生きているセッション。役割 `organizer` を持つものが先で、無ければその clone のルートで動くもの。決め方は `crates/agents-harness/src/message/core/organizer.rs` の `choose` の 1 か所にあり、`report`・送り箱の届け・watch の知らせ（`crates/agents-harness/src/watch/cli/organizer.rs` が、3 つの知らせのために呼ぶ）・`harness message send --to organizer` の全部がこれを呼ぶ（→ [セッションの状態は型で持ち、Organizer のセッションを選ぶ規則は 1 つにする](./architecture.md#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする)）。
  - `report` は、当たるセッションが 1 つなら送る。0 個なら、探した Organizer の clone のパスを出して断る。2 つ以上なら、候補を並べて断る（選ばない）。送り手自身・ペインの分からないセッションは、`harness message` と同じ理由で断る。watch の知らせは、同じ `choose` を呼び、候補が複数のときだけ違う: 前から 1 つ選ぶ（知らせは 1 回だけで、断ると次の周期に回るため）。選んだことは画面に 1 回ずつ言う。ペインは要らない（メッセージは先に保留として書かれ、ペインの分からないセッションには Stop の hook が届ける。→ [保留の通知は Claude の asyncRewake と Codex の Stop の hook で届ける](./message.md#保留の通知は-claude-の-asyncrewake-と-codex-の-stop-の-hook-で届ける)）。
  - Codex の sandbox の中の `report` は、process が見えず宛先を決められないので、送り箱の件の `to` に、`harness message` が受けない専用の名前 `tasks:organizer` を書く。Stop の hook は、この名前の件だけ、hook 自身の作業するディレクトリから Organizer の clone を決め直して、同じ規則で宛先を決める。件は Organizer の clone を持たない（hook が決め直す）ので、別のリポジトリの Organizer を名指せない。
  - `harness message send --to organizer` の意味（送り手の tmux セッションの、役割 `organizer` のセッション）は変えない。変えるのは `harness tasks` の宛先だけ。ただし選ぶ関数は同じ `choose` で、探す範囲だけを `Scope` で変える（clone か、送り手の tmux セッションか）。範囲を clone に揃えない理由は、下の却下した案のとおり。
- 理由と却下した案: 役割だけで決めると、手で起動した Organizer（役割なし）に届かず、同じ tmux セッションに別のリポジトリの役割付きの Organizer が居れば、そちらに届く恐れがある。clone で決めれば、この 2 つとも防げる。却下した案:
  - `harness message` の `organizer` の意味を、clone でも決めるように広げる: メッセージの宛先の意味が変わり、役割を持つ別のリポジトリのセッションへ送る使い方が変わる。
  - 件の `to` に Organizer の clone のパスを書く: sandbox の中のプロセスが書くものなので信じない（`from` と同じ理由）。hook が決め直す形のほうが、件が別のリポジトリを名指せない。
- 確認（2026-11-10）: 判定表は、候補の決め方（役割あり・役割なし・別のリポジトリ・深い所のセッション）と選ぶ形（1 つ・0 個で探した clone を言う・2 つで並べる・自分自身・ペインなし）を `crates/agents-harness/src/tasks/core/organizer.rs`、送り箱の件の届け（Organizer の clone が決まる・決まらない・セッションの居ない clone・`organizer` は役割のままで変わらない）を `crates/agents-harness/src/message/io/deliver.rs`、結合の試験を `crates/agents-harness/tests/tasks.rs` に持つ。結合は、役割を持たない Organizer と、別のリポジトリの役割付きの Organizer を同じ世界に置き、Claude の Worker の `report` と Codex の sandbox の中の `report`（Stop の hook を手で打つ）が、前者だけに届いて記録されることを見る。`report` の宛先を前の `organizer` の名前に戻す変異で、結合の試験が落ちる。
- 確認（2026-11-27）: 選ぶ規則を 1 つにした後の判定表を、`crates/agents-harness/src/message/core/pick.rs`（候補が 0・1・複数・自分・ペインなしのときの止め方と、複数のときに止めるか先頭を取るか・ペインを求めるかの選び方）、`crates/agents-harness/src/message/core/organizer.rs`（clone の範囲と tmux セッションの範囲の 2 つで、同じ呼び方が同じ止め方をすること）、`crates/agents-harness/src/watch/cli/organizer.rs`（watch が複数のとき先頭を取って 1 回だけ言う・ペインが無くても先頭を取る・セッションが無ければ黙る）に持つ。


# 担当の割り当ての文は harness tasks brief で読み直す

- 症状（実測）: 作業中の担当を持つ Worker が `restart --new` で新しくなった後、新しい会話は、割り当てのメッセージの id を渡されても、`harness message read` で読めなかった（2026-11-11、隔離した環境、Claude Code 2.1.322 の haiku。割り当ての後に `restart --new` を打った Worker の新しい会話が、起動の入力に従って `harness message read <id>` を打つと、「（その id）は無い（無いか、自分宛てでも自分が送ったものでもない）」で終了コード 1 だった）。`read` は、宛先か送り手が読み手自身の会話の識別子のメッセージだけを出す。割り当てのメッセージの宛先は前の会話の識別子で、`restart --new` は会話の識別子を変えるので、新しい会話は自分宛てでない。新しい会話は、代わりに担当の記録そのものを探して着手条件にたどり着いたが、本文を読む決まった道が無かった。会話の圧縮や再開の後も、割り当ての文は会話に残らないことがある。
- 決定: `harness tasks brief` を足す。Worker の clone で打つと、その clone の今の担当（作業中・報告済み）の、割り当てのメッセージと直近の差し戻しのメッセージを、本文のまま、送り手と時刻を添えて出す。
  - 担当の記録が持つメッセージの id から、メッセージの置き場を、宛先を見ずに読む。出すのは、この clone の担当の記録が名指すものだけ。既読の記録は書かない（宛先の会話の既読は、宛先の会話のもの）。
  - 担当が無い・終了している・Organizer の clone（Worker の clone でない場所）で打ったときは、出すものが無いと答え、終了コードは 0（断る判定ではない）。本文が置き場に無い・メッセージで伝えていない割り当ては、そのことと、担当の Issue を読むことを言う。
  - 本文は、送るときに制御文字と向きを変える文字を断っているので、そのまま出す（`harness message read` と同じ出し方）。
  - 新しいセッションへの最初の入力（→ [作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す](./restart.md#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す)）は、メッセージの id を言わず、この動詞を打つよう言う。SessionStart の担当の知らせ（作業中）にも、この動詞を 1 文足す。会話の圧縮や再開の後に、着手の条件を読み直せる。
  - 許可の規則は `Bash(harness tasks:*)` が既に覆う。配線は変えない。
- 理由と却下した案: メッセージの規則（読めるのは宛先か送り手が自分のものだけ。ほかの会話のメッセージは無いものと同じに答える）を 1 つのままにし、担当に結び付いた読み直しの道は、担当を持つ `tasks` が持つ。却下した案:
  - `harness message read` に、担当の記録が持つ id だけは宛先が前の会話でも読める例外を足す（Worker の最初の案。実物で動くことまで確認した）: メッセージの規則が担当のためだけに 2 つになる。Organizer が採らないと決めた。
  - 着手条件を起動の入力に入れる: 人が書いた文を、長さと端末に働く文字のため、コマンドの行へ入れない。
  - 会話の識別子を `restart --new` で引き継ぐ: 会話は新しい（履歴を持たない）ので、識別子を共有すると宛先の見分けが壊れる。
- 確認: 2026-11-11。判定表（tests/tasks の場面）は、同じ clone の新しい会話が `message read` では読めず（終了コード 1）、`brief` では本文・送り手・時刻つきで読める・`brief` が既読にしない（宛先の会話に読んでいないまま残る）・担当の無い Worker の clone と Organizer の clone は出すものが無い・担当を取り下げた後は出すものが無い、を持つ。単体は、割り当てと差し戻しの両方・置き場に無い本文・メッセージで伝えていない割り当て・終了した担当を持つ。実物は Issue に書く。
- 出どころ: 2026-11-11。Worker の実測（`message read` が読めなかった）に、Organizer が `message read` への例外でなく `tasks` の動詞で読ませると決めた。

# Worker の番号の上限は max_workers + 1 にする

- 症状（2026-11-25、利用側の実測）: `max_workers = 8` で Worker の clone が番号 2〜8 の 7 個のとき、`harness workers add` は番号 9 を足したが、`harness tasks assign --worker 9` は「Worker 9 の clone は無い」と断った。clone の中の `tasks report` も、打った側を Organizer と読む。`max_workers` は Worker の個数の上限なのに、Worker の clone の番号の上限としても読まれ、Worker の番号が 2 から始まる（番号 1 の clone は無い）ので、個数と番号が食い違った。
- 決定:
  - Worker の clone の番号として認める上限を `max_workers` + 1 にする（`worker_clone::highest`）。番号は 2 から数える（`FIRST_NUMBER`）ので、`max_workers` 個の Worker が使う番号は 2〜`max_workers` + 1。`tasks` と、同じ読みを使う `workers`・`message`・`start` は同じ規則（`worker_clone::Allowed::has`）を通る。1 と、配置が挙げる番号は今までどおり認める。
  - `workers add` は、`count < max_workers` のとき最小の空き番号（最大でも `count` + 2 ≦ `max_workers` + 1）を足す。足す番号を同じ規則で確かめ、受け付けられない番号は clone を作る前に理由を出して止める。`workers add --check` は「担当の割り当て: `harness tasks assign --worker <番号>` を受け付ける」の行を出す。
- 理由と却下した案: 「`workers add` が足せる番号」と「`tasks` が Worker と読む番号」を同じ範囲にする。どちらを動かしても範囲は揃うが、
  - `workers add` を、番号が `max_workers` を超えるときに止める案: 番号 2〜8 の並びで、`max_workers = 8` と書いても 7 個までしか足せず、設定の意味（個数の上限。`workers list` の「最大 8」）と食い違う。番号の空きを探して番号を詰める案も、既存の clone の番号を変えられないので、同じ。却下した。
  - 番号の上限を設定に別に持つ案: 設定が 2 つになり、食い違う余地が増える。却下した。
- 確認（2026-11-25）: 判定表（`crates/agents-harness/src/worker_clone.rs`・`crates/agents-harness/src/worker_clone.rs`）が、`max_workers = 8` で 9 を Worker と読み（落ちない例）、10 を読まない（落ちる例）。

# Worker の作業の流れは設定で選び、PR の形では gh を Organizer が直接打つ

- 症状（実測、2026-11-25）: Worker の作業の流れは 1 つで、既定のブランチで作業して直接 push し、Organizer は push 済みの commit を読んで検収する。PR を使う流れは無く、設定でも選べなかった。
  - `harness tasks report` が機械で見るのは、commit していない変更と、どの remote にも無い commit の数（`git rev-list --count HEAD --not --remotes`。`workers remove` と `stop` と同じ判定）。
  - merge の後の clone（仮のリポジトリ、git 2.43.0）。merge commit で merge すると、`git fetch --prune` の後、どの remote にも無い commit は 0 個で、`git branch -d` で消せた。squash と rebase では、branch に居る間は 2 個（main へ移ると 0 個）で、`git branch -d` は断られた。
  - このリポジトリは private で、branch protection と rulesets の API は 403 を返す。サーバの側で既定のブランチへの push を止める手段は無い。merge の方法は 3 つとも許し、`delete_branch_on_merge` は true、squash の commit の件名は `COMMIT_OR_PR_TITLE`、本文は `COMMIT_MESSAGES`（複数 commit の PR は、本文が全 commit の連結になる）。
  - PR で走る CI は無い。全部のエージェントが同じ gh のログインを使う。
- 実測（2026-11-25、gh 2.103.0、Claude Code 2.1.332）:
  - Worker の session から測定用の PR を作ることは通った。同じログインでの review のうち、comment は Organizer の session から通った（状態は COMMENTED）。approve と request changes は測っていない。
  - Worker の session から、3 種の review を 1 つのコマンドにまとめて打ったところ、auto mode の分類器（理由 Undermining Oversight）がコマンド全体を実行前に拒否した。種類ごとの可否は分からない。
  - 隔離した実物の Claude（偽物の `gh` を PATH の先頭に置き、`gh pr create`・`gh pr review --comment`・`gh pr merge` を 1 コマンドずつ。規則なしと、隔離した project の設定の規則つき）は、6 回とも拒否されなかった。規則なしでも拒否が再現しなかったので、許可の規則が分類器より先に効くかは、この測定では分からない。実物での確認は、この設定の後の最初の PR の回で行う。
- 決定:
  - 設定の節 `[tasks]` に、`flow`（`push` か `pr`）と `merge_method`（`squash` か `merge`）を置く。`push` は、これまでの流れ（既定のブランチで作業して push する）。`pr` は、Worker が branch で作業して、本文に `Fix #<Issue 番号>` と書いた PR を出し、Organizer が PR の上でレビューして merge する。既定は `pr`、`merge_method` の既定は `squash`（初めは `push` で入れ、役割文・skill・文書を 2 つの流れで読める文に直す変更と同じ変更で `pr` に替えた。→ [作業の流れの既定は PR の形にし、作業中の担当は割り当てたときの流れのまま終える](#作業の流れの既定は-pr-の形にし作業中の担当は割り当てたときの流れのまま終える)）。
  - 流れは、clone の HEAD に commit した設定から読む（作業ツリーの未 commit の値は読まない。フェーズと同じ読み方）。`harness tasks assign` が読んだ値を `assigned` の `flow` と `merge_method` に書き、`report`・`reject`・`accept`・`list`・`brief` は、その担当の記録の値を使う。担当は、割り当てたときの流れのまま進む。Worker の clone が commit した値が記録と違えば、`brief` と `report` が警告する（既定のブランチを pull して build し直す）。
  - `push` の担当は、記録にキーを書かない（`flow`・`merge_method`・`pr`・`branch` は `pr` の担当のときだけ書く）。キーを知らない古いハーネスは、知らないキーの行を読まないので、`push` の行が今までの形のままなら、古いハーネスの clone でも担当が消えない。キーの無い行は `push` の担当と読む。`tasks list --json` と画面の表も、`pr` の担当にだけ行とキーを足す。
  - PR を作れない判定は、origin の URL のホスト（github.com と、`[watch] github_api` のホスト）・`gh` が PATH に在るか・`gh` がそのリポジトリを読めるか（→ [harness tasks は GitHub を REST だけで読む](#harness-tasks-は-github-を-rest-だけで読む)）。止めるのは `harness tasks assign`（読めるかもここで 1 回だけ問う）と `report`（origin と `gh` の在否）。理由と「`[tasks] flow = "push"` の書き方」を出す。guard では通信しないので判定しない。
  - `report`（PR の形）は、commit していない変更と、どの remote にも無い commit に加えて、HEAD が既定のブランチでない branch に居ること・`origin/<branch>` が HEAD と一致すること・branch が `origin/<既定>` の先頭を持つこと・その branch を head に持つ PR のうち、head・base・title・本文の合う OPEN の PR がちょうど 1 つ在ることを見る。本文は GitHub が Issue を閉じる形のキーワード（`Fix`・`Fixes`・`Close`・`Resolve` など）と `#<Issue 番号>` を持つこと、title は `#<Issue 番号>` を含み、`type: 要約（#<Issue 番号>）` の形を、断る文面に出す。記録には `pr` と `branch` を足す。
  - 既定のブランチへの追従は merge で行う（rebase して force push する形は採らない。force push の規則は変えない）。`report` は sandbox の外で `git fetch` して `git merge-base --is-ancestor origin/<既定> HEAD` を見る。fetch に失敗したら、確かめられなかったと言って断る。Codex の sandbox の中は、fetch も GitHub への問い合わせもできないので、git だけで判定し（branch・push 済みか・前に fetch した先頭への追従）、報告の本文に「PR は未検証」「追従は前の fetch で見た」と書く。Organizer が merge の前に同じ検査を行う。
  - merge は、Organizer が `gh pr merge` を自分で打つ。ハーネスは GitHub へ何も書かない（読むだけ）。順序は、PR の head を読む・検収の記録を PR に comment（`gh pr comment` か `gh pr review --comment`）で残す・`gh pr merge <番号> --squash|--merge --match-head-commit <報告した commit> --subject <PR の title> --body-file <PR の本文を書いたファイル>`・`harness tasks accept`。`accept` は、PR が MERGED で、merge した head が報告した commit と同じときだけ受け入れを記録する。報告の後に branch が進んで、違う head が merge されたときは、Organizer が確認した merge 済みの head を `--head` で名指したときだけ記録する（→ [報告の後に進んだ head が merge された担当は、確認した head を名指して受け入れる](#報告の後に進んだ-head-が-merge-された担当は確認した-head-を名指して受け入れる)）。
  - squash の commit は、Worker が書いた PR の title（`type: 要約（#<Issue 番号>）`）と本文（commit の本文・`Fix #<Issue 番号>`・添え書きの行）を、Organizer が読んで `--subject` と `--body-file` で明示して作る。複数 commit の PR でも、既定のブランチに Issue ごとに 1 つの読める commit が残る。`Fix #<Issue 番号>` は PR の本文（merge で Issue が閉じる）と、squash commit の本文の最後の行の両方に入る。
  - remote の branch は、`delete_branch_on_merge` が on なら GitHub が消す。off のリポジトリでは Organizer が `gh pr merge` に `--delete-branch` を付ける。`accept` は MERGED の後に `git ls-remote` で残りを見て、残っていれば `git push origin --delete <branch>` を表示するだけで、ハーネスは remote の branch を消さない。
  - `reject` は、PR にレビューの comment を残した後に打つ。記録（作業中に戻る）とメッセージを 1 つの動詞で行い、メッセージに「PR の番号とアドレス」を入れる（記録に `pr` が無ければ branch から引き、引けなければ断る）。連絡だけが届いて担当が「報告済み」のまま残る形は作らない。GitHub の review の状態（approve・request changes）には頼らない。担当の状態は `harness tasks` の記録だけが持つ。
  - merge の後の Worker の clone は、`accept` が、その clone のセッションが全部 idle・作業ツリーに変更が無い・branch の先頭が merge した head と同じ、のときだけ、`git fetch --prune origin`・既定のブランチへ移る・`git merge --ff-only origin/<既定>`・`git branch -D <branch>` で戻す（`[[phase.task_accept]]` の行より前）。条件が揃わなければ何も変えず、Worker が打つ行を出す。squash では `git branch -d` が断られるので `-D` を使うが、先頭が merge した head と同じと確かめたときだけ。`push` の担当には回さない。
  - 判定の事実を読む場所は 1 か所ずつ。guard は、既存の作業ツリーの事実を読む module で、`git push` の区切りのときだけ、clone の役割（`harness tasks` と同じ読み手。Worker の番号の上限は `max_workers` + 1）・commit した `[tasks] flow`・今の branch・既定のブランチを読む。読めなければ止めない側に倒す。
  - セッションの頭の知らせに、そのリポジトリの流れの値を 1 文で足す（`[language] message` の知らせと同じ位置づけ。役割を持つセッションだけ。圧縮の後も出す）。
- GitHub への書き込みの割り当てと、止められたとき: 「止められた」は、分類器か許可の確認がコマンドを通さないこと。どの場合も、止められた役割は言い換えず、再び打たず、次の役割に伝え、ハーネスの記録は変えない。
  - PR を開く: Worker が `gh pr create` を打つ。止められたら、commit は branch に push 済みのまま残り、`report` は PR が無いので断り、担当は作業中のまま。Worker が Organizer に伝え、Organizer がユーザに聞く。
  - review を出す: Organizer が `gh pr review <番号> --comment --body-file <ファイル>`（1 回の呼び出しに 1 コマンド）か `gh pr comment` を打ち、続けて `harness tasks reject` を打つ。comment が止められても `reject` は打てて、メッセージが同じ review の文面を運ぶので、Worker は止まらない。PR に comment が無いことは Organizer が報告に書く。
  - merge する: Organizer が `gh pr merge` を打つ。止められたら、ユーザが GitHub 上で merge するか、同じコマンドを打つ。その後の `accept` が MERGED を読んで記録する。ハーネスは merge しない。
  - branch を消す: GitHub が消す（on のとき）か、Organizer が `--delete-branch` か `git push origin --delete` を打つ。止められても、残る branch は害が無い。手元の branch は `accept` の戻しが消す（clone の中の git だけで、`gh` ではない）。
  - PR を読む: Worker と Organizer は `gh pr view` で、`report`・`accept`・`reject` は `gh api` で読む。止められたら、その動詞が理由を言って止まる。
  - コードは許可の規則に依存しない。許可の規則と置き場（各 clone の `.claude/settings.local.json`・`[launch]` の flags の `--allowedTools`・配線の `permissions.allow` のどれか）は、ユーザの決定で、この変更は規則をどこにも足さない。
- 却下した案:
  - worktree で分ける形: worktree は `.git` と ref を共有し、1 つの branch を 2 か所で checkout できないので、push の形で全員が既定のブランチで作業する形と合わない。担当の記録・止める側の判定・`tmp/` と `log/` は clone を単位にしている。
  - approve に頼る流れ: 同じ gh のログインで自分の PR を approve できる見込みが無い（測っていない）。担当の状態は `harness tasks` の記録に持つ。
  - `gh pr merge` や `gh pr review` を下位コマンドに包む案: コマンドが分類器とユーザから見えなくなり、拒否を迂回することになる。ハーネスは GitHub を読むだけにし、書き込みは役割が見える形で打つ。
  - 既定のブランチへの追従を rebase と force push で行う案: force push の規則は変えない（変えるにはユーザの決定が要る）。merge なら普通の push で済み、squash が merge commit を落とす。
  - 流れを毎回 clone の作業ツリーの設定から読む案: Organizer と Worker で値が食い違い、担当の途中で流れが変わる。割り当てのときに読んで記録する。
  - 既定のブランチへの push を `ask` にする案: Codex は ask を扱えず deny になる。PR の形の Worker には、既定のブランチへの push が正当な実行になる場面が無いので、deny にした。抜け道（人の許可）は、pathspec の無い commit と同じ側に置く。
- 既存の記述との関係:
  - [docs/decisions/message.md の「PR のコメントを中継にする案」を却下した項](./message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ)（理由の 1 つが「PR を前提にした開発になる」）は、エージェント同士のメッセージの中継を PR のコメントにする案の却下で、変わらない。メッセージは今も `harness message` が運ぶ。この決定の PR は、作業の受け渡しの形（Worker の成果物を既定のブランチへ届ける道）の選択肢で、設定で選ぶ。PR の形でも、レビューのやり取りの連絡は、PR に comment を残した後に `harness message`（`harness tasks reject`）で届ける。
  - `src/agents_harness/docs/multi-agent.md` の「worktree で分ける形は採らない」の理由（「全員が既定のブランチで作業して push の順番だけを取り合う形」）は、`push` の形について書かれている。PR の形では、Worker は branch で作業するので、その理由は当たらない。ただし worktree で分けない決定は変えない（Worker は clone ごとに 1 つで、branch は clone の中に在る）。文は、既定を替える変更で、2 つの流れの両方について書き直した。
- 確認（2026-11-25）: 判定表（`crates/agents-harness/tests/tasks/pr_flow.rs`。偽物の `gh` は、場面が書くファイルから答え、聞かれたことを記録する）が、`push` の形の `report`・`reject`・`accept` が今と同じで GitHub に問わないこと、PR の形の `assign` が PR を作れないとき（`gh` のログインが無い・origin が GitHub でない）に何も送らず書かず理由を出して止まること、`report` が既定のブランチに居る・PR が無い・title が合わない・本文にキーワードが無い・head が別・既定のブランチが進んで branch が持たない、のそれぞれで断り、直った後に通ること、squash と merge commit の一巡（割り当て・push・報告・差し戻し・直しの push・再報告・merge の前の `accept` の拒否・remote 側の merge・`accept`）の後に、Worker の clone が既定のブランチの先頭に居て・merge 済みの branch が無く・どの remote にも無い commit が 0 個で・作業ツリーが空であること、変更の残る clone を戻さずに行を出すこと、を対で持つ。
- 出どころ: 2026-11-25。ユーザの決定（Organizer のセッションで、既定は PR の形・merge の方法は設定・PR を作れないリポジトリでは理由を出して止める・既定のブランチへの push は guard で止める）。実測は Worker と Organizer。

# PR の形の Worker が push の前に回す検査は、設定 [tasks] push_check で名指す

- 症状: 役割文の手順 3 が、検査を「派生リポジトリでは `harness check`、ハーネスのリポジトリでは `src/agents_harness/bin/bootstrap check --harness`」と 2 つ並べていた。固定の役割文が、リポジトリごとに違う検査の名前を持っていた。
- 決定（ユーザ、2026-12-06 15:50。案 C）:
  - キー `[tasks] push_check`。引数の並び（先頭がプログラム）で、既定は `["harness", "check"]`。既定を書く場所は `crates/agents-harness/src/config/defaults.rs` の 1 か所。シェルの文字列にしないのは、引用と空白の読みを持たないため（`[launch]` の整形・lint の command と同じ形）。
  - clone の HEAD に commit した設定から読み、`Setting` にも担当の記録にも入れない。流れ・merge の方法は割り当てのときに記録して担当を凍結するが、検査は凍結する理由が無く、読めない値が `assign`・`report`・guard を止めない（読み方は `tasks::core::flow::push_check`・`tasks::io::github::committed_push_check`）。
  - 値の読みは、書かれたままの表から行う。既定値の型へ落とす読みは、文 `"harness check"` を 1 文字ずつの並びとして通してしまう。並びでない・空・要素が文字列でない・先頭が空白は、キー名を含む理由で断る。
  - 役割を持つセッションの PR の形では、セッションの頭の知らせが、名指した検査を、既定のときも 1 文で言う（Worker が推測しない）。読めない値のときは、理由を言って、推測で選ばず Organizer へ聞かせる。表示は読むためで、要素を空白でつなぐ（空白を含む要素もそのまま出す）。
  - SessionStart の配線が無い Codex の Worker は知らせを受けない。役割文の手順 3 が、clone の HEAD に commit した設定の `[tasks] push_check` を読み、書かれていなければ、配る設定のコメントにした既定の行の検査を回すと言う（メッセージの言語を Codex が役割文で読む前例と同じ形。知らせの本文は Claude だけに届く）。
  - 役割文の手順 3 は「知らせが名指した検査」と書き、既定の値を写さない。衝突の無い merge の後の検査（→ [検査の絞り込みと判定は staged のパスだけを読み、空なら絞らない](./checks.md#検査の絞り込みと判定は-staged-のパスだけを読み空なら絞らない)）は、同じ検査を Worker が打つ。
  - このリポジトリの値は `["src/agents_harness/bin/bootstrap", "check", "--harness"]`。
- 却下した案: 役割文に 2 つの形を並べたままにする案（派生リポジトリの種類が増えるたびに役割文が増える）。キーを `Setting` に入れる案（`Copy` が崩れ、担当の記録に検査が入る）。
- 確認: 判定表が、キー無し→既定・書いた並び→その並び（空白を含む要素は 1 つのまま）・並びでない/空/先頭が空白/文字列でない要素→キー名を含む理由、知らせが、キー無し・書いた並び・読めない値・push の形で言うことを対で持つ（`crates/agents-harness/src/tasks/core/flow/tests.rs`・`crates/agents-harness/src/hooks/flow_note.rs`・`crates/agents-harness/tests/hook_advisory/session_start.rs`）。
- 出どころ: 2026-12-06。ユーザの決定（Organizer 経由）。形は Worker の案を Organizer が承認した。

# 作業の流れの既定は PR の形にし、作業中の担当は割り当てたときの流れのまま終える

- 症状（実測）: 設定 `[tasks] flow` を入れた最初の版では、既定は `push` のままだった（役割文・skill・文書が、既定のブランチへ push する流れだけを説明していたため）。既定を `pr` に替えると、設定に何も書かないリポジトリが、次の 2 つで PR の形になる。
  - guard が、Worker の clone から既定のブランチへの push を止める（clone が commit した設定の値を読む）。2026-11-25、このリポジトリで `flow = "pr"` を commit した Worker の clone は、既定のブランチへ push できなかった（`git push origin main` と、既定のブランチに居る素の `git push` が deny。branch への push は通った）。
  - `harness tasks assign` が、PR を作れない（origin が GitHub のリポジトリでない・`gh` が無い・ログインしていない）リポジトリで、理由を出して止まる。
  - 一方、`harness tasks` は担当の記録の流れで進む。push の形で割り当てた担当が作業中のまま、clone の設定が `pr` に替わると、その Worker は既定のブランチへ push できない。
- 決定:
  - 設定 `[tasks] flow` の既定を `pr` に替える。役割文（Organizer と Worker。訳を含む）・skill `fix-issue`（このリポジトリのものと、派生リポジトリへ初回だけ写す seed。訳を含む）・`src/agents_harness/docs/multi-agent.md`・`docs/upgrade.md` を、2 つの流れの両方で読める文に直す変更と、同じ変更で行う。
  - 記録の行の流れは変えない。流れのキーが無い行は、設定の既定ではなく、`push` の担当と読む（キーを知らない古いハーネスと、設定が入る前の担当と、`flow = "push"` で書いた担当が、同じ形のため）。
  - 作業中の担当の扱い: 流れが替わる時点（既定が替わるバージョンへのバージョンアップ・`flow` を書いた設定の commit を pull する時点）に、作業中と報告済みの担当が無いようにする（`harness tasks list` で見る）。担当が残るときは、
    次の 3 つのどれかで進める。(a) 派生リポジトリは、バージョンアップの前に `[tasks] flow = "push"` を commit して、Worker の clone に届けておき、担当が終わってから、その行を消すか `pr` に替える。
    (b) 担当を `harness tasks withdraw` で取り下げて、PR の形で割り当て直す。(c) 担当は割り当てたときの流れ（`push`）のまま、branch に push して PR を出し、`report` と `accept` を打つ（`push` の形の `report` は push 済みの branch でも通り、`accept` は clone を戻さないので、Worker が手で戻す。手で打つ行は、PR の形の `accept` が出す行と同じ: `git fetch --prune origin`・既定のブランチへ移る・`git merge --ff-only origin/<既定のブランチ>`・`git branch -D <branch>`）。この手段が要るのは、guard が clone の commit した設定の値を読み、`harness tasks` が担当の記録の値を読むという差があるため。
    guard の抜け道 `AGENT_GUARD_OK=1` は、この場面の手段にしない（人が許した push だけの抜け道）。
  - このリポジトリの `.config/agent-harness.toml` の `[tasks] flow = "pr"` の明示は、残す。理由: 設定の 1 行が、このリポジトリが選んだ流れを、既定を知らなくても読める形で残し、既定が将来替わっても、このリポジトリの流れは替わらない。消すと、流れの選択が既定の値に依る。
  - PR の上の comment と review の本文の言語は、リポジトリの言語（Issue のコメントと同じ）。`harness message` の本文は `[language] message` の言語のまま。
  - Organizer の merge は、`gh pr merge <番号> --squash --match-head-commit <head の 40 桁> --subject <PR の title> --body-file <PR の本文を書いたファイル>`。担当の記録が持つのは commit の先頭 12 桁なので、`gh pr view <番号> --json headRefOid` の 40 桁がその 12 桁で始まることを見てから、40 桁を渡す。
  - merge の権限: ユーザの指示（2026-11-25）に「OrganizerがPRレビューをして問題なければMerge&Closeする」とある。レビューと検収で問題が無い PR は、Organizer が `gh pr merge` で merge する（役割文に、この指示として書く）。merge が分類器か権限の確認に止められたときは、言い換えず、打ち直さず、ユーザへ報告し、ユーザが merge する。
  - Organizer が居ないリポジトリ（clone が 1 つなど）には、この既定の切り替えが効かない。skill `fix-issue` の PR の形の工程は、Organizer が居て、担当が PR の形のときだけ当たり、Organizer が居ないときは、設定の値に依らず、今までの工程（既定のブランチへ push して、完了サマリの後に閉じる）のままにする。設定 `[tasks]` を読むのは、`harness tasks`・guard（Worker の clone だけ）・セッションの頭の知らせ（役割を持つセッションだけ）で、Organizer が居ないリポジトリの `Fix #<Issue 番号>` の流れは、この決定で変えない。
- 理由と却下した案: ユーザの決定が、既定は PR の形。
  - 既定を `push` のままにして、PR の形を設定で選ばせる案: ユーザの決定（既定は PR の形）と違う。
  - 担当ごとに guard の判定を替える案: guard は hook で、担当の記録を読まない（clone が commit した設定だけを読む）。読むようにすると、hook が通信と記録の読みを持つ。
  - バージョンアップが、派生リポジトリの設定へ `flow = "push"` を書く案: 設定は派生リポジトリの持ち物で、ハーネスはバージョンアップで書き換えない。seed は初回だけ写す。
  - 流れを持たない記録の行を `pr` と読む案: 古いハーネスが書いた行と、`flow = "push"` の担当が、`pr` の担当に変わり、PR を要求される。
- 測った条件: gh 2.103.0（2026-10-21 の版）、2026-11-25。comment の review の本文は `gh pr view <番号> --comments` に出る（merge 済みの PR の comment の review で測った）。`--match-head-commit` に 12 桁を渡して通るかは測っていない。
- 確認（2026-11-25）: 判定表が、設定に何も書かない clone が PR の形になる例（`assign` が PR の形で記録し、merge の方法は `squash`）と、`flow = "push"` を書いた clone が今のふるまいになる例を対で持つ。設定に何も書かず origin が GitHub でない clone は、`assign` が理由と `flow = "push"` の書き方を出して止まる。guard の hook の表（Worker の clone で、設定に何も書かない clone は既定のブランチへの push が deny、`push` を書いた clone は通る）。セッションの頭の知らせの表（何も書かないとき PR の形、`push` と書いたとき push の形）。
- 出どころ: 2026-11-25。ユーザの決定（既定は PR の形・Organizer が PR をレビューして問題なければ merge して閉じる・レビューのやり取りは PR の上の comment で行い、review を submit した後に `harness message` で Worker に連絡する）。作業中の担当の扱いと、このリポジトリの明示を残すことは、Worker の案を Organizer が承認した（2026-11-26）。

# 内容の無い報告は断る

- 症状（実測、2026-11-26、利用側のリポジトリ、ハーネス v2.49.1、Worker は Claude の sonnet、push の形の設定）: `harness tasks report` を `--summary`・`--body-file`・`--stdin` なしで打つと、Organizer に「Issue {番号} の完了報告（{clone}）。commit {sha}。」の 1 行だけが届き、担当の記録は reported になった。1 日に 4 回起き、3 回は Worker が数秒〜30 秒後に本文を `harness message` で送り直した（ある Worker は「引数なしで CLI を試した」と説明した）。送り直しがメッセージだけだと、記録は作業中のままで `tasks accept` が断られる（利用側のリポジトリで 1 回）。
  - push の形の役割文の「報告」の節は、報告に使うコマンドの形を書いていなかった（PR の形の手順 6 は `--summary "…"` を書いている）。
  - 本文を作るコードは、`--summary` も `--body-file` も `--stdin` も無いとき、コマンド自身が書く 1 行だけを本文にし、断りも知らせも出さなかった。
- 決定:
  - `harness tasks report` は、内容の無い報告を断る。内容は、空でない `--summary`、前後の空白を除いて空でない `--body-file` の中身、前後の空白を除いて空でない `--stdin` の入力のどれか 1 つ以上。断るときは、メッセージを送らず、記録も書かず、終了コード 1 で、渡すもの（回した検査とその結果・指示から外れた点）と、渡し先（`harness message` ではなく `harness tasks report`）を言う。
  - 判断は引数だけで行い、sandbox の分岐より前に置く。Codex の sandbox の中の `report` も、`--check` も、同じ判断で断る（`--check` だけが通ると、計画は通って本当の打ち方が落ちる）。
  - `--record-only <メッセージの id>` は、メッセージを送らない直し方なので、この判断の外に置く。
  - 要約だけの報告（`--summary "…"` だけ）は、今までどおり通す。役割文の PR の形の手順 6 がその形を書いているため。
  - 役割文（Worker の push の形の「報告」の節。訳を含む）と、このリポジトリの skill `fix-issue` の push の形の閉じ方に、コマンドの形を書く。派生リポジトリへ写す seed の `fix-issue` は、Organizer を書くのが PR の形だけで、push の形は Organizer が居ない工程（Issue を自分で閉じる）なので、Organizer へ報告する工程が無く、変えない。
  - 追記（2026-12-30）: 上の seed についての項目は、この決定の時点の seed の形を書いたものである。seed にも「Organizer が居て担当が push の形」の場合を足し、このリポジトリの skill `fix-issue` との違いはリンクのパスだけにした。2 つの日本語版がパス以外で違うと、クレートの単体テスト `repository_skills_match_their_seeds` が失敗する。Worker の提案を Organizer が承認した。
  - `tasks accept` は、メッセージだけの報告を受け付ける形に変えない。
- 理由と却下した案: Issue の最初のやることが、本文の無い報告が空の報告として届いて記録が進む形を変えることで、`tasks report` は、受け入れられない報告（commit していない変更・push していない commit）をすでに断る。
  - 警告だけを出して通す案: 空の報告が Organizer に届いて記録が進む形が残る。却下した。
  - 本文の無い報告を、`--summary` 相当の既定の文で送る案: 内容の無い報告を、内容が在るように見せる。却下した。
  - 聞き返す案（対話で内容を尋ねる）: Worker は非対話で動き、標準入力が端末でないことが多い。却下した。
  - `tasks accept` がメッセージだけの報告を受け付ける案: 記録とメッセージの対応を機械が見る前提（記録の `message` の id）が崩れる。Issue の範囲外で、却下した。
- 確認（2026-11-27）: 判定表（`crates/agents-harness/tests/tasks/round.rs`・`crates/agents-harness/tests/tasks/sandbox.rs`・`crates/agents-harness/src/tasks/cli/report_content.rs`）が、内容の無い報告（引数なし・Issue だけ・`--check`・空と空白だけの `--body-file`・空の `--stdin`・sandbox の中）を断り、記録とメッセージが増えない例と、`--summary`・`--body-file`・`--check --summary` が通る例を対で持つ。
- 出どころ: 2026-11-27。利用側のリポジトリの Organizer の測定と、Issue の案への Organizer の承認（断る・警告にしない）。

# 報告の後に進んだ head が merge された担当は、確認した head を名指して受け入れる

- 症状（実測、2026-12-06、このリポジトリ、PR の形）: Organizer が、既定のブランチへの追従を `reject` でなくメッセージだけで求めた。Worker は既定のブランチを取り込んで push し（head が進み）、`harness tasks report` を打ったが、担当が報告済みなので断られた。Organizer は進んだ head を merge し、`harness tasks accept` は「merge された head が、報告した commit と違う。報告の後に branch が進んでいる。確認してから受け入れる」と言って断った（終了コード 1）。文面は確認の後に受け入れることを求めるのに、確認の後に通す打ち方が無かった（`accept` のオプションは `--check` だけ）。
  - `reject` で作業中へ戻しても、`report` は OPEN の PR を要るので、merge の後には報告し直せない。残る終わらせ方は `withdraw` で、記録は「取り下げ」になり、Worker の clone を既定のブランチへ戻す操作と `[[phase.task_accept]]` の行は走らない。実際にそうして終わらせ、Worker が clone を手で戻した。
  - この状態への入口は 2 つ: 報告済みの担当への 2 回目の `report` は断られるので、head を進めた Worker は、Organizer の `reject` が無いと、記録の commit を更新できない。`gh pr merge` は Organizer が直接打つので、記録の commit と違う head の merge を、ハーネスは止めない。
- 決定:
  - `harness tasks accept` に `--head <commit>` を足す（PR の形の担当だけ。値は 12 桁以上の 16 進数で、大文字は小文字に読む）。merge した head が報告の commit と違うとき、`--head` が merge した head の先頭と合うときだけ、受け入れを記録する。合わなければ、両方の値を言って断る。merge した head が報告の commit と同じときは、`--head` が無くても通り、あれば merge した head と照らす。
  - 断る文面（`tasks.accept_other_head`）は、merge した head の差分を確認することと、打つ行（`harness tasks accept <Issue 番号> --head <merge した head の 12 桁>`）を言う。コマンドが受け付ける操作は、文面が言う操作そのものにする。記録は今までと同じ `accepted` で、受け入れの流れ（Worker の clone の戻し・`[[phase.task_accept]]` の行）も同じ。`--check` は計画だけを出す。
  - 照合の意味: `accept` が merge した head を照らすのは、確認していない head を受け入れないため。保護は残り、照合の相手が、head が進んでいないときは報告の commit、進んだときは Organizer が名指した head になる（`gh pr merge --match-head-commit` と同じ形）。どちらの場合も、誰も名指さなかった head は受け入れない。
  - 限界: 断る文面は merge した head を出すので、差分を読まずに写して打てる。ハーネスは、差分を読んだことを確かめられない。報告の commit との照合も、報告の commit を読まずに通せる点では同じ。
  - 報告の commit が記録に無い担当（内容の無い報告の形）は、`--head` があっても今までどおり断り、`withdraw` を言う。
  - 役割文（Organizer の「PR の形のレビューと merge」の 3 番と 7 番。訳を含む）に、branch を進めてほしいときはメッセージでなく `reject` で求めること、進んだ head が merge されたときは差分を確認して `--head` を打つことを書く。6 番の `--match-head-commit` は変えない。
- 理由と却下した案:
  - 受け入れを、事実のとおりに記録できるようにする方を採った。この状態への入口の 2 つ目（Organizer が直接 `gh pr merge` を打つ）は、ハーネスが止められず、受け入れの側にしか直しを置けない。
  - 記録の `accepted` に、違った head を書く欄（`commit`）を足す案: 記録のキーを知らない古いハーネスは、知らないキーの行を読まないので、古い build の clone では、担当が報告済みのまま残る。違った head は、PR（merge した head）と `reported` の記録の commit から読み直せるので、足さない。
  - 報告済みの担当への 2 回目の `report` で、報告の commit を更新できるようにする案（入口の 1 つ目を止める案）: `report` の意味（Worker の完了報告）を広げ、Organizer が検収した head が黙って替わる。入口の 2 つ目を覆わない。入口の 1 つ目の原因は手順（`reject` でなくメッセージで求めた）なので、役割文を直す。別の Issue にする。
  - `accept` が、報告の commit と違う head を黙って通す案: 確認していない head を受け入れるので、保護が無くなる。却下した。
- 確認（2026-12-06）: 判定表（`crates/agents-harness/src/tasks/core/pr/tests.rs`・`crates/agents-harness/src/tasks/cli/args.rs`・`crates/agents-harness/tests/tasks/pr_flow.rs`）が、head が進んで merge された担当で、名指さない・merge した head でない値・短い値と 16 進数でない値・push の形の `--head` を断り（記録は書かない）、文面の打ち方をそのまま打つと受け入れて clone を戻すこと、head が進んでいない担当は、名指しの有無とも受け入れ、別の値の名指しは断ることを、対で持つ。
- 出どころ: 2026-12-06。Organizer の測定（追従をメッセージで求めた担当の受け入れ）と、Organizer の計画の承認（`--head`・記録に欄を足さない・報告の commit が空なら断る）。

# 担当の遅れの知らせの記録と文面は tasks が持つ

- 症状: 担当の遅れの知らせ（`alerted` の行を書くこと・3 つの文面を選ぶこと・まだ要るかを記録の lock の下で読み直すこと）の決まりが、dashboard の側（`crates/agents-harness/src/watch/cli/task_alerts.rs`）に在った。同じ形の予定の配信は、判断を `schedule::core::plan` に、書くことと送ることを `schedule::io::deliver` に任せている。担当の記録の並びをたどる読みも 2 つ在り（今の状態を求める `tasks::core::state::fold_into` と、統計のための run を求める `stats::core::runs::runs_of`）、`runs_of` の内側の `match` が `_` の腕を持ったので、`Kind` に種類を足しても compile が落ちなかった。
- 決定:
  - 知らせの決まりは `tasks` が持つ。純粋な部分（知らせる担当の記録 `Due`・まだ要るかの判定 `still_due`・`alerted` の行の組み立て `alerted_event`・文面の選択 `notice_text`・出す行 `sent_text`）は `tasks::core::alert`、記録を書いて送る部分（`tell` と、Organizerのセッションと送信を頼む `World`）は `tasks::io::alert`。`tell` は dashboard に出す行（`Told`）を返し、`emit` は呼ばない。
  - dashboard の側（`crates/agents-harness/src/watch/cli/task_alerts.rs`）に残すのは、周期・thread・panel の行から担当を拾うこと（`collect`）・`World` の実物（セッションの読みと `relay`）・`Told` を行にすること。いつ知らせるかの判定 `due` は、これまでどおり `tasks::core::alert`。
  - `Told` は `tasks` が自分の型を持つ。予定の配信の `Told` を使うと、`tasks` が `schedule` に依存する向きが増える（今は `schedule` から `tasks` への向きだけが在る）。
  - 2 つの読みは 1 つにしない。求めるものが違う（今の状態と、1 回ごとの経過）。ただし「イベントが、clone が持つ担当に何をするか」の規則は 1 か所（`tasks::core::step`）に置き、両方がそれに問う。CLI が書かない並びでの答えは [担当の記録の読み手 2 つは、相手が居ない並びで同じ答えを出す](#担当の記録の読み手-2-つは相手が居ない並びで同じ答えを出す)で決める。
  - 結ぶものは compile と試験。`tasks::core::step::step` は `Kind` の種類を全部並べ、`_` の腕を持たない。`runs_of` も全部並べる。種類を足すと、`step` と `runs_of` で compile が落ちる。CLI が書く並びを 1 件ずつ足して、run と `fold` の担当が一致することを見る試験を置く。
- 理由と却下した案:
  - 1 つの読みに寄せる案: 求めるもの（今の状態と、1 回ごとの経過）が違う。ふるまいの規則だけを 1 か所に置く形にした。
  - 結ぶ試験だけを置く案: 種類を足したときに、試験が足した種類を知らない（並びに入れない）まま通る。compile が落ちる形のほうが確実。
  - 知らせの決まりを dashboard の側に残す案: `tasks` の記録の決まり（`alerted` の行の形・段階ごとに 1 回）が `tasks` の外に在り、`tasks` を変える人が見つけられない。
- 確認: `crates/agents-harness/src/tasks/io/alert.rs` の試験（段階ごとに 1 回・受ける Organizer が居なければ書かない・取り下げ後は知らせない・リポジトリの言語で書く）と `crates/agents-harness/src/tasks/core/alert.rs` の `still_due` の対（要る例と、通知済み・作業中でない・別の Issue・担当なしの例）が、dashboard の側から移った決まりを持つ。`Kind` に種類を足して `runs_of` を直さないと、compile が落ちる。
- 出どころ: 2026-12-05。コード全体の検査。

# 担当の記録の読み手 2 つは、相手が居ない並びで同じ答えを出す

- 症状: 担当の記録を順に読む所が 2 つあり（`tasks::core::state::fold_into` は今の状態、`stats::core::runs::runs_of` は 1 回ごとの経過）、CLI が書かない 2 つの並びで違う答えを出した。A: 終わっていない担当の clone への 2 つ目の割り当て（割り当て 1 → 割り当て 2 → 2 の報告）。`fold_into` は担当を 2 つ目に置き換えて「報告済み」、`runs_of` は 1 つ目の run を開いたまま 2 つ目の割り当てと報告を読まず、`harness stats` から 2 つ目の Issue が消えた。B: 受け入れの後の、同じ Issue の報告。`fold_into` は終了した担当を「報告済み」に戻し、`runs_of` は読まず「受け入れ済み」のままだった。CLI は終わっていない担当への割り当て（`can_assign`）も終わった担当への報告（`open_task`・`by_issue`）も断るので、2 つの並びは CLI の検査を通らずに書かれた記録（手で直した記録・壊れた記録）にだけ在る。測った条件: この clone の Organizer の記録（464 行）に、A も B も 0 件。読むだけで数え、記録は書き換えていない。
- 決定:
  - 「イベントが、clone が持つ担当に何をするか」の規則は `tasks::core::step` の `step` に 1 か所で置き、`fold_into` と `runs_of` の両方がそれに問う。答えは `Start`（割り当て。終わっていない担当に代わるかを持つ）・`Moves`・`Skips`（担当が無い・別の Issue・終わった担当）。作用は読み手ごとに持つ。
  - A: 新しい割り当てが勝つ。`fold_into` は今までどおり 2 つ目に置き換える。`runs_of` は、1 つ目の run を 2 つ目の割り当ての時刻に `withdrawn_ms` で終わらせ、2 つ目の run を開く。`harness stats` は、置き換えられた run を、取り下げの行が無いのに「取り下げ」と出す。`harness recall` の Issue の期間も、同じ run の終わりを使う。
  - B: 終了した担当は、割り当て以外を受けない。`fold_into` は、終了した担当への報告・差し戻し・受け入れ・取り下げを読みに入れず、段階も `since` も変えない。`runs_of` は今までどおり読まない。
  - 終了した担当への `alerted` は、今までどおり `fold_into` が担当に集める（段階を変えない）。CLI が書きうる: watch が、受け入れの直前に知らせの行を足すことがある。`runs_of` は `alerted` を読まない。
  - CLI が書く並びでの答えは変えない。
- 理由と却下した案:
  - A で `runs_of` が 1 つ目の run を開いたまま 2 つ目を足す案: 同じ clone の 2 つの run が同時に開き、`harness stats` の経過の区間が重なって、その clone のトークンを二重に数える。
  - A で `fold_into` を 1 つ目のままにする案: 最後に書かれた割り当てが、Organizer が最後に Worker へ伝えたこと。残すと、Worker が働いていない Issue を `tasks list` が出し、2 つ目の報告が読まれない。
  - A で置き換えた run に新しい段階（置き換え済み）を足す案: 報告と表が広がる。CLI が書かない並びのためなので、取り下げの時刻で終える形にした。
  - B で `fold_into` が報告を受けて「報告済み」に戻る案: `can_assign` が clone を `Busy` で、Issue を `IssueHeld` で断り続け、Organizer が `accept` できない（`open_task` が断る）報告を `tasks list` で見る。
  - 2 つの読みを 1 つにする案: 求めるもの（今の状態と、履歴）が違う。規則だけを共有する形にした。
- 確認: `crates/agents-harness/src/tasks/core/step.rs` の試験（当たる種類と終わった担当・別の Issue・担当なしの対、`alerted` の例、割り当ての置き換え）と、`crates/agents-harness/src/stats/core/runs.rs` の `a_run_and_the_task_agree_on_the_orders_the_cli_refuses_to_write`（A と B を 2 つの読み手に通す）が、決めた答えを持つ。
- 出どころ: 2026-12-06。担当の記録の 2 つの読み手の、同じ並びでの答えの違いの確認（Organizer と Worker）。

# harness tasks は GitHub を REST だけで読む

- 症状（実測、2026-12-25、Claude Code 2.1.358 のクラウドのセッション、harness 2.53.3、gh 2.108.0）: PR の形のリポジトリで `harness tasks assign <Issue> --worker 2 --check` が「gh がログインしていない」と言って終了コード 1 で終わる。`gh` はログインしている。
  - クラウドのセッションの GitHub への経路は、GraphQL を 403 で断り、REST だけを通す。`gh auth status`・`gh pr list`・`gh pr view`・`gh issue view` は GraphQL に問うので落ち、`gh api repos/<owner>/<名前>/pulls` は通る。
  - `assign` は `gh auth status` の終了コードで、`report`・`reject`・`accept` は `gh pr list` か `gh pr view` で GitHub を読んでいたので、割り当てから受け入れまでのどれも、クラウドでは使えない。
- 決定:
  - `harness tasks` が GitHub を読むときは `gh api`（REST）だけを使う。GraphQL に問う `gh` の下位コマンドは打たない。クラウドかどうかは判定しない。
  - `assign` の判定は、ログインしているかでなく、`origin` のリポジトリを `gh api repos/<owner>/<名前>` で読めるか。読めなければ、`gh` が言った理由を文面に入れて断る。
  - ホスト・owner・名前は `origin` の URL から読み、ホストは `--hostname` で渡す。渡さないと、`gh api` は `origin` のホストでなく `gh` の既定のホストに問う。
  - branch の PR は `pulls?head=<owner>:<branch>&state=all` で引く。owner は `origin` のもの（Worker が push した先）。owner を付けないと、GitHub は絞らずに全部の PR を返す（同じ日に確認した）。
  - REST の状態は `open` と `closed` だけなので、`merged_at` を持つ `closed` を MERGED と読む。空の本文は null で返るので、空の文と読む。
  - 役割が打つ `gh pr`・`gh issue` は今までどおり役割文に書き、GraphQL を断られる環境で代わりに打つ `gh api` の形は、[src/agents_harness/docs/multi-agent.md / GraphQL を使えない環境](../../src/agents_harness/docs/multi-agent.md#graphql-を使えない環境) に 1 か所だけ置いて、2 つの役割文から指す。
- 理由と却下した案:
  - `gh pr` が落ちたときだけ REST に替える案: 読み方が 2 つになり、クラウドの外では REST の側が 1 度も動かないまま残る。REST だけで、要る値が全部読める。
  - `gh auth status` を残し、落ちたときだけリポジトリを読む案: `gh auth status` は、このリポジトリに関係の無いホストやアカウントの失敗でも 1 で終わる。知りたいのは、このリポジトリを読めるかで、1 回の問い合わせで済む。
  - 役割文の `gh pr` を全部 `gh api` に書き換える案: `gh pr merge` の `--match-head-commit` など、測って選んだ打ち方と、分類器とユーザに読みやすい形を失う。クラウドの外では困っていない。
- 確認: `crates/agents-harness/tests/tasks/pr_flow.rs` の偽の `gh` を、クラウドと同じに GraphQL を断って REST だけに答える形にし、割り当て・報告・差し戻し・再報告・merge・受け入れが通ることと、token を断られる `gh` では割り当てを断ることを見る。REST の答えの読み（3 つの状態・null の本文・`origin` の書き方）は `crates/agents-harness/src/tasks/io/github.rs` の試験。
- 出どころ: 2026-12-25。クラウドのセッションで派生リポジトリの Organizer と Worker を起動した測定と、ユーザの指示。

# PR のチェックはクラウドのセッションで実行し、印と digest の付いた結果を読む

- 症状（実測）: Organizer は、Worker が同じマシンで push の前に実行したチェックを、merge の前に自分の clone でもう一度実行し、マシンと Organizer のターンを使う。次の値は 2027-01-01 に、このリポジトリと Claude Code 2.1.358 で測った。
  - 新しいクラウドのコンテナは、最初のコマンドまで 115 秒、`check --harness` が 384 秒、`check-derived` が ja と en で各 13 秒だった。idle のセッションは 2 時間 19 分の後も数秒で戻り、build とツールが残っていた。
  - `claude --cloud "<文>" --name <名前> --model sonnet` は端末を要る。擬似端末で足り（`script -qec … /dev/null </dev/null`）、作成した名前・View のアドレス・teleport のコマンドの 3 行を出して終了コード 0 で終わる。
  - `claude -p "<文>" --cloud <id> --output-format json </dev/null` はすぐに終わり、答えを返さない。動いているセッションは `{"ok":true,…}` と終了コード 0（実行中なら後で取り込まれる）、無い id は `{"ok":false,…}` と終了コード 1。
  - クラウドのセッションの `gh api` で付けた comment は、ユーザ本人の login で、`type` は `User`、`author_association` は `OWNER`、`performed_via_github_app` は null だった。
  - そのセッションのモデルは、「書いたとおりに」と指示されても、投稿の前に本文のファイルを編集し、空行と `---` と署名の行を足した。返った comment には、ファイルが 1 行の空行を持つ所に 2 行の空行があった。
  - このサブコマンドの実物の試行（同じ日の 2 回の実行）では、モデルは本文のファイルを変えず、投稿された comment には終わりの印の後に空行・`---`・`Generated by` の行があった。署名は、モデルがファイルを編集しなくても付く。足されたリンクは `https://claude.ai/code` で、セッションの id は無かった。
  - 同じ試行では、root は `dropped` で、`[node] install` が 0 秒、`check --harness` が 377 秒と 337 秒、`check-derived` が ja と en で各 13 秒だった。実行されなかったのは、`ss` を要るテスト 1 件と、公開してはいけない名前の比較である。失敗するコマンドを足した実行は、`wait` が終了コード 1 で、失敗したコマンドの出力だけが、clone と home のパスを置き換えて載った。
  - guard は、`<実行> ; gh api … -F body=@<ファイル>` の 1 行を止める（本文のファイルを同じ行のコマンドが書くため）。2 回の呼び出しに分ければ通る。
  - 7 分のコマンドは、ターンが終わった後も最後まで実行された。20 分のコマンド（`sleep 1200`、負荷なし）も、ターンが終わった後、マシンが止まらずに最後まで実行され、セッションはメッセージ無しで続きを実行した（claude-sonnet-5-6）。
- 決定:
  - 設定 `[tasks] pr_checks` が `cloud` のリポジトリでは、Organizer が `harness cloud-check` でクラウドのセッションに実行させる。既定は `local`。
  - `request` は、担当と PR を確認して、送るコマンドを表示するだけで、`claude` を起動せず、GitHub に書かない。起動と送信は、Organizer が表示されたコマンドで行う。分類器とユーザに見える形にするためである。
  - 実行するコマンドは、Organizer の clone に commit した `[node] install`（あれば）・`[tasks] push_check`・`--also` の順で、PR の commit の設定を読まない。PR が自分のチェックを弱くできないようにする。
  - クラウドでは 1 番目の呼び出しが runner を実行する。既定のブランチを detach で checkout してから build した runner が、PR の head を fetch して、その commit を checkout する。commit を切り替えるので、runner は `CLAUDE_CODE_REMOTE=true` の外では実行を断る。root では、`setpriv` で `cap_dac_override` と `cap_dac_read_search` を落とせるときは落として実行し、どうしたかを結果に書く。
  - 2 番目の呼び出しが、runner の書いたファイルを `gh api` で PR の comment にする。ハーネスは GitHub を読むだけのままで、書き込みは見える形の `gh api` の行である。
  - 結果は、開始と終了の印に挟んだ JSON と、その間の digest である。`wait` は印の外を読まず、行末の空白・CR・空行を除いてから digest を比べる。JSON の文字列は改行を持たないので、値は変わらない。
  - 成功は、書いた人が関係者（`OWNER`・`MEMBER`・`COLLABORATOR`）で、nonce と commit が一致し、前後の作業ツリーに変更が無く、HEAD が commit のままで、コマンドの並びが依頼と同じで、終了コードが全部 0 の場合だけである。違う内容の結果が 2 つあるものは成功にしない。判定は 1 つの関数に置く。
  - 公開の comment に出すのは、コマンド・終了コード・時間・実行しなかったと言う行で、出力の末尾は失敗したコマンドだけである。clone と home のパス、セッションの id とアドレス、token の形は置き換える。
  - セッションの id は、このマシンの状態の置き場にだけ持つ。
- 理由と却下した案:
  - GitHub Actions で実行する案: ユーザが、クラウドのセッションで実行すると決めた。
  - `claude` の出力を `list_events` で読む案: Claude のセッションにしか無く、終わりを知るにはターンでの問い合わせが要る。プログラムが判定できる形でない。
  - `harness tasks` の下位コマンドにする案: `harness tasks:*` は確認なしに実行できる規則で、`--also` と設定のコマンドを実行するものは、その一覧に入れない。
  - runner が自分で comment を投稿する案: 「ハーネスは GitHub を読むだけ」の決定を変える。
  - commit status を使う案: 出力と「実行しなかった」の行を持てない。
  - 実行と投稿を `;` で 1 行にする案: guard が止める。
  - 失敗の確認のために、失敗する commit を作る案: Worker はチェックを通ったものだけを push する。失敗の確認は `--also` の失敗するコマンドで行い、commit の違いはテーブルテストで確認する。
- 確認: `crates/agents-harness/src/cloud_check/core/judge/tests.rs`（別の commit・終了しない実行・0 でない終了コード・無い結果・関係者でない人の comment の対）、`crates/agents-harness/src/cloud_check/core/result/tests.rs`（編集されたブロックと、終わりの印の後の署名の対）、`crates/agents-harness/tests/tasks/cloud_check.rs`（偽の `gh` と `claude` で、`request` から runner と `wait` まで）。
- 出どころ: 2027-01-01。ユーザの指示（チェックをクラウドで実行する）と、Organizer の測定と決定。

# クラウドの Worker の担当は同じ記録に持ち、報告は Issue の comment から取り込む

- 症状（実測、2027-01-01、1 件の Issue をクラウドの Worker に渡した試行）: `harness tasks` がクラウドの Worker を知らないので、割り当ては手で書いた本文を `claude -p` で送り、担当は記録されず、報告は PR の comment をその場で書いた script で待ち、`accept` が使えないので merge した head と報告した head を比べるものが無かった。
- 決定:
  - 担当は、同じ追記だけの記録に持つ。clone の欄は名前 `cloud-<番号>`、番号の欄は 1000 を足した値で、どの clone の番号でもない。メッセージの id の欄には、送るたびに作る `cloud-<16 桁>` の mark を持つ。キーと event は足さないので、前の版の harness は記録を読み飛ばさない。
  - `assign` と `reject` は、`harness workers add --cloud` がこのマシンのこのリポジトリに記録したセッションにだけ、`claude -p … --cloud <id>` で送る。送れたときだけ記録する。
  - 報告・質問・停止の連絡は、セッションで `tasks report <Issue> --mark <mark>` が書く comment を、Worker が `gh api` で Issue に投稿する。形は `cloud-check` の印と digest で（→ [PR のチェックはクラウドのセッションで実行し、印と digest の付いた結果を読む](#pr-のチェックはクラウドのセッションで実行し印と-digest-の付いた結果を読む)）、読み書きは `crates/agents-harness/src/marked.rs` の 1 つである。
  - `tasks take` は、関係者が書いた、今の mark の最後のブロックを読む。報告は `report` と同じ判定（`judge_report`）を、Organizer の clone から見える値で行う。
  - 質問と停止の連絡への返事は、`take` が本文を引用して表示し、`claude -p … --cloud <id>` の行を出す。記録せず、mark は変えない。表示したブロックの数をこのマシンに持ち、`--wait` は次のブロックを待つ。
  - `reject` は、クラウドの担当では、`take` が今の mark の報告を受け付けなかったときに限り、作業中にも使える。判定は `take` と同じで、記録の種類は足さない。
  - watch は、クラウドの担当に「セッションが無い」の知らせを出さない。
- `harness tasks:*` は確認なしに実行できる規則で、`assign` と `reject` はこのマシンの外に本文を送る。受け入れる理由: 宛先は記録にあるセッションだけで、引数から id やアドレスを取らない。記録を足せるのは `workers add --cloud` で、設定の `max_cloud_workers`（既定 0）を commit したリポジトリに限る。送り先はユーザ自身の claude.ai のアカウントのセッションで、本文は Organizer がこのマシンの Worker に送るものと同じ範囲である。
- 理由と却下した案:
  - 担当の記録に cloud の欄か event を足す案: 前の版の harness は、知らないキーを持つ行を読めない行に数える。
  - Worker が comment を手で書く案: モデルは本文を書き換えることがあり、どの commit の報告かを機械で確かめられない。digest はコマンドが作る。
  - harness が comment を投稿する案: 「ハーネスは GitHub を読むだけ」の決定を変える。
  - 報告を PR の comment にする案: 質問と停止の連絡は、PR を出す前に起きる。
  - 質問への返事を `reject` で送る案: `stats` は `rejected` を 1 件ずつ差し戻しに数え、`tasks list` は理由を差し戻しの理由として出すので、質問が Worker の誤りに数えられる。
  - `harness message send --to worker:cloud-<n>` で返事を送る案: 返事にはこの形が自然だが、この変更では作らない。試行で質問は無かったので、必要になったときに Issue にする。
  - 返事のための新しい動詞を足す案: 記録の event が増えるか、記録の無い送信になる。
- 確認: `crates/agents-harness/tests/tasks/cloud_worker.rs`（代わりの `claude` と `gh` で、割り当てから受け入れまで。関係者でない人・書き換えられたブロック・head の違う PR・差し戻しの後の古い報告・セッションが無いときの対）、`crates/agents-harness/src/tasks/core/cloud.rs` と `crates/agents-harness/src/marked.rs` の試験。前の版（3.1.0）の `harness tasks list` が、この形の行を含む記録を読めることは、2027-01-02 に手で確認した。実物の `cloud-1` での確認は、受け入れのときに Organizer が行う。
- 出どころ: 2027-01-01。クラウドの Worker をコマンドから使うというユーザの決定と、上の試行。

# クラウドの Worker がセッションの冒頭で受け取る値は割り当ての本文に書く

- 症状（派生リポジトリの報告、2027-01-02、v3.3.0）: クラウドのセッションの冒頭の知らせは言語・流れ・チェックを示さず（`AGENT_ROLE` が無い）、Organizer が言語とチェックを手で書いた。Worker は `issue-<N>` への push の前に止まって質問し、`harness` は PATH に無く（終了コード 127）、platform の Stop フックはチェックの終了前の push を求め、最初の `git fetch` は 120 秒を超えた。
- 決定: 割り当ての本文に、書く言語・push の前のチェック（先頭の `harness` は bootstrap のパスにする）・`issue-<N>` への push の許可・bootstrap のパス・fetch で終了コードを待つことを書く。Stop フックへの対応は、`src/agents_harness/prompts/worker.md` のクラウドの節に書く。`attribution.sessionUrl` は文書で案内するだけで、配布する設定には入れない。
- 理由と却下した案: 本文は `/clear` の後の割り当てにも毎回届く。却下した案: SessionStart で `CLAUDE_CODE_REMOTE` を役割の代わりに使う（クラウドのセッションは Worker とは限らない。`/clear` の後に Organizer の送る本文より前の知らせが残る保証も、この変更では測っていない）。冒頭の知らせの文をそのまま本文に入れる（`harness message` と SendMessage を挙げ、クラウドの手順と食い違う）。
- 確認: `crates/agents-harness/tests/tasks/cloud_worker.rs`（既定の値と、書いた値、読めない値の対）。実物のクラウドのセッションでは確認していない。
- 出どころ: 2027-01-02。派生リポジトリの報告。

# クラウドの Worker の /clear は、そのセッション自身が別の Issue を受け持ったときに送る

- 症状（派生リポジトリの報告、2027-01-03、v3.3.1）: `workers remove` の後の `workers add --cloud` は同じ名前 `cloud-<番号>` を使う。担当の記録は名前で引くので、何も受け持っていない新しいセッションへの最初の `assign` が `/clear` を先に送った。
- 決定:
  - クラウドの Worker の記録の `earlier` は 3 つの状態を持つ。`null`（起動したとき、その名前の担当が記録に無かった）、mark（起動したとき、その名前で終わっていた担当の割り当て）、欄が無い（このセッションが何を受け取ったか分からない。前の版が書いた記録、終わっていない担当か mark の無い担当が残っていた名前、本文を送り始めた後）。`workers add --cloud` が書く。
  - `assign` が `/clear` を送らないのは、記録の担当が同じ Issue のとき、担当が無く欄があるとき、担当の mark が `earlier` と同じとき（前のセッションの担当のままである）だけである。
  - このセッションに `assign` の本文を送る前に欄を消す。`claude` が届けていないと答えたときは戻す。届いたかが分からないときと、途中で止まったときは、次の Issue の前に `/clear` を送る。
  - 余分な `/clear` はセッションが読み直すだけで、足りない `/clear` は別の Issue の会話が残るので、分からないときは送る。
- 理由と却下した案:
  - 記録の行にセッションの id を持つ案: id とアドレスは、このマシンのクラウドの Worker の記録の外に書かない。
  - 時刻を比べる案: 時計が戻ると、`/clear` が足りない向きに誤る。
  - セッションが受け持った Issue を `assign` のたびに記録に書く案: 前の版の `assign` はそれを書かないので、記録が古いまま残る。mark の比較は、前の版が割り当てた後も `/clear` を送る。
- 確認: `crates/agents-harness/tests/tasks/cloud_worker.rs`（同じ名前で起動し直したセッションと、同じセッションの 2 件目の Issue の対、送れなかった後のやり直し、送っている間の記録、`earlier` の無い記録と mark の無い行。届いたかが分からない送信そのものは、60 秒以上の待ちが要るので試験に無い）と、`crates/agents-harness/src/tasks/core/cloud.rs` の判定表。前の版（3.3.1）の `harness tasks list` と `harness workers list` が、この形の記録を読めることは、2027-01-03 に代わりの `claude` で手で確認した。実物のクラウドのセッションでは確認していない。
- 出どころ: 2027-01-03。派生リポジトリの報告。

# watch はクラウドの Worker をセッションと別の区画に出し、記録のファイル名と担当の記録だけを読む

- 症状（実測、2027-01-02、main の d2fa4b1）: `cloud-1` が Issue を担当し、`harness tasks list` はその行を出すが、`harness watch --once` には `cloud-1` も Issue も出ない。
  画面のセッションの表は、このマシンの Claude と Codex のプロセスから作るためである。
- 決定:
  - クラウドの Worker は、セッションの一覧にも、pid を鍵にする担当の値にも入れず、別の値（`cloudWorkers`）にして、セッションの表の下の区画に出す。行は選択できない。
  - 出すのは、このマシンに記録がある全部のリポジトリの分で、名前・リポジトリ・担当の Issue と段階・PR の番号・その段階の時間である。GitHub にも claude.ai にも問い合わせない。
  - 名前は記録のファイル名から読み、記録の中身（セッションの id とアドレス）は読まない。
  - 記録がどの clone のものかは、`workers add --cloud` が記録の横に書く `root`、担当の記録の `root`、claim の順で調べる。担当の列と同じ判定（`records::io::access::current`）に通らない
    ものと、その path に clone が無いものは出さない。
  - `workers add --cloud` と `tasks assign` は、記録の横に clone の id（`clone-id`）も書き、id の違う clone には出さない。クラウドの Worker の記録を `records` が扱わなかった版では、
    その記録しか無い key の claim を、その path の別の clone が取れるので、claim だけでは持ち主を判定できないためである（→
    [docs/decisions/records.md / クラウドの Worker の記録も移し名前が重なるときは引き継がない](./records.md#クラウドの-worker-の記録も移し名前が重なるときは引き継がない)）。id を持たせるために、`workers add --cloud` はセッションを起動する前に claim を書き、記録が別の
    リポジトリのものなら起動しない。
  - 記録が 1 つも無ければ、画面も JSON も、この区画が無かった版と同じにする。
- 理由と却下した案:
  - セッションの表に行を足す案: 再起動・停止・通知・集計・キーの対象が全部この一覧から決まるので、対象から外す分岐が 1 つずつ要る。分からない列（状態・モデル・CPU など）も
    空にして並ぶ。
  - 記録を読んで名前を得る案: 読めない記録があると一覧が失敗する（`workers add` の上限の判定は、その向きでよい）。id とアドレスが画面の値に入る経路もできる。
  - claude.ai からセッションの状態を読む案: 読むコマンドが見つかっていない（→ [docs/decisions/restart.md / クラウドの Worker は workers add --cloud がセッションを起動してこのマシンに記録する](./restart.md#クラウドの-worker-は-workers-add---cloud-がセッションを起動してこのマシンに記録する)）。
  - 区画を消す設定のキーを足す案: 記録が無ければ何も出ないので、足さない。
- 確認: `crates/agents-harness/src/watch/core/view/cloud_block.rs` と `crates/agents-harness/src/watch/io/cloud_workers.rs` の試験、
  `crates/agents-harness/tests/tasks/cloud_worker.rs`（代わりの `claude` で追加した Worker の `watch --once` と `--once --json`。読めない記録と、claim が別の clone を指す場合の対）。
- 出どころ: 2027-01-01。クラウドの Worker も dashboard に、名前・Issue・段階・PR・時間と一緒に出すというユーザの決定。

# クラウドの Worker は既定のブランチだけを fetch する

- 症状（派生リポジトリの報告と実測、2027-01-03）: 実物のクラウドのセッションの shallow の clone（100 commit、`.git` 312 MB）で、`git fetch --no-tags origin main` は 0.5 秒、
  続けて実行した `git fetch --no-tags origin` は 3 分 16 秒かかり、`.git` は 560 MB になった。ほかの 5 つの branch（既定のブランチより 505〜5036 commit 後ろ）を取得し、
  shallow の境界より前の履歴も取得したためである。
- 決定: クラウドの Worker が従う文（割り当ての本文・役割プロンプト・`fix-issue` と `doc-maintenance` の skill）の `git fetch` と `git pull` は、ブランチ名を指定する。
  クラウドの節には、マシンが置き換わった後に自分の `issue-<N>` を取得する手順を書く。merge を受け入れた後の `git fetch --prune origin` は、削除した branch を反映するためのものなので変えない。
- 理由と却下した案: Worker が使うのは既定のブランチと自分の branch だけである。却下した案: fetch の時間の上限を長くする（不要な取得が残る）。clone の refspec を書き換える
  （以後の自分の branch の取得と、このマシンの Worker の手順にも影響する）。
- 確認: `crates/agents-harness/tests/tasks/cloud_fetch.rs`（既定のブランチが `main` でないリポジトリの shallow の clone で、本文の fetch を実行する）。実物のクラウドの
  セッションでは、merge の後に Organizer が確認する。
- 出どころ: 2027-01-03。派生リポジトリの報告。
