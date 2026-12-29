# エージェントのセッションの間のメッセージの決定

Claude と Codex のセッションの間でメッセージを送る入口 `harness message`（send・read・list）に関する決定を置く。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、現在の形の説明は
[src/agents_harness/docs/multi-agent.md / メッセージ](../../src/agents_harness/docs/multi-agent.md#メッセージ)にある。

# Claude と Codex のメッセージは harness が中継し、通知の 1 行だけをペインへ打つ

- 症状（実測）: Claude Code 2.1.316 の ListAgents と SendMessage は、Claude のセッション同士だけで使える。Codex（codex-cli 0.166.0）のペインは ListAgents に載らない。このため Organizer（Claude）は Codex の Worker に Issue を渡せず、Codex の Worker は Organizer に完了報告も質問も送れなかった（2026-11-02、Linux（WSL2）、tmux 3.4）。
- 決定:
  - `harness message send`・`read`・`list` を足す。`send` は本文をマシンの置き場に書き、宛先が idle のときだけ、宛先のペインへ決まった 1 行の通知を打つ。本文は打たない。受け手は通知の id を `harness message read` で読み、`harness message send --to <送り手> --reply-to <id>` で返す。
  - どの組（Claude と Codex・Codex 同士・Claude 同士）でも送れる。役割文で案内するのは、相手か自分が Codex のときだけにする。Claude 同士は今までどおり SendMessage を使う。
  - 許可の規則 `Bash(harness message:*)` は配線で届ける。打つのは harness が作った id だけを含む決まった 1 行で、SendMessage と同じ程度の操作だから。
  - 本文は `--body` でコマンド行に書くより、`--body-file`（Write で書いたファイル）か標準入力で渡す形を案内する。guard にバージョンの固定のパスの名前を含むコマンドが止められた実測（2026-11-02）があり、本文に止める対象の語を書いても `--body` の形は止められなかった（`git add -A` 単体は止められる）。
- 理由と却下した案: ペインに打った文は、受け手の側ではユーザが入力した文として扱われる。本文をそのまま打つと、別のエージェントの文がユーザの指示と同じ重さで受け取られ、Claude の auto mode の分類器もそれをユーザの意図として読む。複数行の貼り付けと Enter の間隔は TUI ごとに扱いが違うので、1 行の決まった文にすれば、この問題が起きない。メタデータは harness が持つので、本文に送り主を書く必要もない。却下した案は次のとおり。
  - PR のコメントを中継にする案（イベントの取得かポーリングが要る・送り主を本文に書く必要がある・PR を前提にした開発になる）。
  - Claude Code の内部のソケット（`~/.claude/sessions/<pid>.json` の `messagingSocketPath`）で送る案（文書の無い取り決めで、バージョンで変わりうる。Codex には同じものが無い）。
  - 本文をペインに貼る案（上の理由）。
  - busy のペインに打ち、TUI の入力の待ち行列に任せる案（承認やダイアログの既定の選択肢を Enter が確定する）。
  - watch が保留を通知する案（watch が動いていないと届かない。watch はユーザがキーボードで使う道具でもある）。
- 出どころ: 2026-11-02。ユーザの決定（案の選択・通知の 1 行だけを打つこと・Claude 同士は SendMessage のままにすること・許可の規則を足すこと）、Organizer の実測と設計、Worker の実装。

# 通知はあて先が idle のときだけ、決まった 1 行をペインへ打つ

- 症状（実測）: Claude の `~/.claude/sessions/<pid>.json` の `status` は busy・idle・shell・waiting で、AskUserQuestion のダイアログを開いている間は waiting だった。Codex は rollout の末尾から読み、承認を待っている間は busy に見えて、作業中と区別できない（2026-11-02、Claude Code 2.1.316・codex-cli 0.166.0）。idle の Claude と Codex に `send-keys -l <1 行>` と `send-keys Enter` で 1 つのプロンプトとして送れたが、Enter を直後に送ると送信されないことが Claude で 1 回、Codex で 1 回あった（2 回目の Enter で送られた）。Enter の前に 0.2〜1 秒待つと、Codex では 4 回とも送られた。tmux のコピーモードの間は `#{pane_in_mode}` が 1 になり、打った文はアプリに届かなかった。`list-clients -F '#{client_activity} #{pane_id}'` で、client ごとの最後のキーの時刻と、表示しているペインを読める。
- 決定:
  - 次をすべて確認できたときだけ打つ。どれか 1 つでも外れたら打たずにメッセージを保留にする: ペインが dead でない・宛先の pid がペインのシェルの下に居る・状態が idle・コピーモードでない・そのペインを表示している client の最後のキーが直近でない。
  - 確認と打ち込みは、宛先ごとの lock の中で行う。打ち込む前に、宛先の状態を読み直す。打つ文は harness が作った id と送り手の識別子だけを含む 1 行で、文面は `msg!` に載せる。
  - 手順は、1 行を打つ・待つ・Enter・送られたことの確認。確認は、宛先が idle を離れたか、打つより後に状態が変わったことで見る。確認できなければ画面を読み、その行が入力欄（画面の最後の数行）に残っているときだけ Enter をもう 1 回送る。行を打ち直すことはしない。それでも確認できなければ、メッセージは保留に残し、記録に `failed` を足す。
  - 1 回の呼び出しが通知するのは、宛先を待つメッセージのうち最も古い 1 通だけにする。`harness message read` は id を省くと読んでいないメッセージ全部を出すので、通知 1 つで全部に足りる。送った側のメッセージが最も古いとは限らない。
  - 人が入力している途中のペインに通知の文が足される、残る制約は文書に書くだけにする。直近のキーの判定で小さくする。
- 理由と却下した案: busy のペインには、確認と打ち込みの間に確認のダイアログが開きうる。Enter はその既定の選択肢（許可）を確定する。idle からダイアログが開くまでにはモデルの応答の往復が要るので、確認と打ち込みの間（ミリ秒）には開かない。Codex は承認待ちと作業中が見分けられないので、idle だけを打つ対象にする。同じメッセージを 2 回通知しないことは、宛先ごとの lock と、通知済みの状態をメッセージのファイルに持つことで保つ。却下した案: 通知の文を複数のメッセージでまとめて 1 行にする案（id が 1 つなので、受け手が読む入口が曖昧になる）。
- 出どころ: 2026-11-02。Organizer の実測と設計（確認する条件・手順）、ユーザの決定（宛先が busy や確認待ちのときは保留すること・入力中のペインには打たないこと）、Worker の実装。

# あて先の名前は 5 つの形を受け、正規の識別子に解決する

- 症状（実測）: `harness sessions --json` は Claude と Codex の生きているセッションを、ペイン・会話の id・役割・状態とともに出すが、セッションを名指す 1 つの形は無かった。モデルはセッションの途中で `/model` で変わり、CLI の種類は変わらない（2026-11-02、Claude Code 2.1.316）。
- 決定:
  - 正規の識別子は `<claude か codex>-<会話の id>`。`harness sessions --json` の各行に `identifier` の欄で足し、`--to` と、メッセージの `from`・`to` が同じ形を使う。
  - `--to` は、正規の形・会話の id の先頭 8 桁以上（一意なとき）・`organizer`（送り手と同じ tmux セッションの、役割が organizer のセッション）・`worker:<番号>`（`restart --worker` と同じ数え方で、隣の clone `<名前><番号>` で動く、役割が worker のセッション）・ペイン id（`%17`）を受ける。どの形も、何かをする前に正規の識別子に解決する。
  - 候補が複数（並べて出す）・見つからない・宛先が自分・宛先にペインが無い（tmux の外か、別の tmux のサーバ）・形が読めない・前置きが 8 桁に足りない、のときは理由を出して終了コード 1 で止める。同じ会話を複数のプロセスが名乗る行（自分を fork するプロセス）は 1 つの宛先に畳む。ペインに居るもののうち、pid が最も小さいものを取る。
  - `read` は、宛先か送り手が自分のメッセージだけを出す。他人のメッセージには、無いメッセージと同じ文で答える。id から誰の間のものかが分からないようにする。
  - `read` は、宛先が自分のメッセージに返信のコマンド（JSON では `reply`）を添える。ただし送り主が `harness` のメッセージには添えない。`send` は `--to harness` を受け付けないので、添えると受け手が通らないコマンドを打つ。代わりに返信は要らないことを書き、送り箱の件を届けられなかった理由の答え（`reply-to` を持つ）にだけ、元の件の `--to` を直して送り直すことを足す。`harness watch` の知らせ（`reply-to` を持たない）は、送り直すものが無い。`from` の行は、`harness` を終了したセッションとしてではなく、ハーネス自身として示す。
- 理由と却下した案: 会話の id は CLI が付ける唯一の名前で、モデルの名前と違って途中で変わらない。`organizer` と `worker:<番号>` は役割文に会話の id を書かなくて済む。ペイン id は一番短いが、別の tmux のサーバでは別のペインを指すので、同じサーバのものだけを解決する。却下した案: 識別子にモデルの名前を入れる案（途中で変わる）。`--from` で送り手を名乗らせる案（送り手の項に書く）。
- 出どころ: 2026-11-02。Organizer の設計、Worker の実装。

# 送り手は harness がプロセスから決め from フラグは置かない

- 症状（実測）: 自分のセッションの特定は `harness restart` が既に持っている。親のプロセスを辿って最初の claude か codex を取り、Codex の共有の daemon はペインの端末に読み替える。会話の id は環境変数（`CLAUDE_CODE_SESSION_ID`・`CODEX_THREAD_ID`）でも渡る（2026-11-02）。Codex の sandbox の中ではプロセスの名前空間が分かれて祖先が見えず、tmux のソケットにも届かない（codex-cli 0.166.0、`workspace-write` と `read-only`）。
- 決定:
  - 送り手は、`restart` と同じ見つけ方で見つけたエージェントの pid で、`harness sessions` の行を引いて決める。`--from` は置かない。
  - プロセスが見えない所（Codex の sandbox の中・`/proc` の無い OS）では、環境の会話の id が送り手を名指す。`read` と `list` と送り箱への `send` にはそれで足りる。
  - 送り手を決められないときは、止める。
- 理由と却下した案: `--from` があると、あるセッションが別のセッションの名で送れる。プロセスが言うとおりの送り手なら、それができない。`CODEX_THREAD_ID` は sandbox の外でも渡るので、それだけでは sandbox の中かは分からない。決め方は次の項にある。却下した案: 環境の会話の id だけで送り手を決める案（`/clear` などで行とずれうる。プロセスが見えるときは行が正）。
- 出どころ: 2026-11-02。Organizer の設計、Worker の実装。

# 置き場は XDG_STATE_HOME の下の messages と TMPDIR の下の送り箱に分ける

- 症状（実測）: メッセージは clone を越える。イベントログ（`watch.jsonl`）は clone ごとの `[watch] log_dir` にあり、書くのは watch だけ。Codex の sandbox では、`~/.local/state` に書けず、作業ディレクトリと `/tmp` には書ける（`workspace-write`）。`read-only` では `/tmp` にも書けない。`/tmp` に書いたものは sandbox の外からも見える（2026-11-02、codex-cli 0.166.0）。
- 決定:
  - 置き場は `${XDG_STATE_HOME:-$HOME/.local/state}/agents-harness/messages/`（権限 0700）。メッセージは 1 通 1 ファイル（`<id>.json`、0600）で、一時ファイルに書いてから rename で置く。記録は `messages.jsonl`（0600）で、lock を取って 1 行ずつ追記する。clone のイベントログには書かない。相手の clone のログへ書くと他の clone の作業ツリーに書くことになり、送り手の clone だけに書くと記録が片側だけになる。
  - 送り箱は `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/<送り手の識別子>/`（0700）。共有の一時ディレクトリなので、途中の 3 つのディレクトリはどれも、ディレクトリ自身で（symbolic link を断る）このユーザのもので権限が 0700 かを確認してから使う。
  - 置き場の読み手は何も作らない。`read` と `list` は、何も書けない所でも動く。読んだことにする書き込み（`readAt`）ができなければ、黙って諦める。
  - 古いメッセージと記録の行は、書くときに刈る。残す期間（`[harness] message_keep_days`、14 日）と行数（`message_log_lines`、1000 行）は設定のキーにした。置き場がマシン全体で共有なのに対し、設定は clone ごとなので、短くした clone の値が全部の clone に効く。
  - メッセージのファイルの形（`schema`・`id`・`from`・`to`・`body`・`sentAt` が必須。`replyTo`・`state`・`notifiedAt`・`via`・`readAt` は省ける）と記録の行の形は、パッケージの `src/agents_harness/schema/` に JSON Schema で置く。検証は Rust で手で書き、依存は足さない。判定表が、Schema の必須のキーと検証の実装が合うことを見る。`readAt` は、読んだメッセージに通知が要らないことを、保留を届ける側が知るために足した。
- 理由と却下した案: 14 日と 1000 行は、1 日に数通から数十通を送る運用で、その日の作業の履歴と返信の元を辿るのに足り、ファイルの数と大きさが小さく済む値として決めた。却下した案: 記録をイベントログと同じ場所に置く案（上の理由）。送り箱を作業ディレクトリに置く案（clone の作業ツリーに書くことになる）。
- 出どころ: 2026-11-02。Organizer の実測と設計、Worker の値の決定。

# Codex の sandbox の中の send は送り箱に書いて hook が届ける

- 症状（実測）: Codex の sandbox の中（`workspace-write` と `read-only` の両方）では、tmux のソケットは「Operation not permitted」で届かず、`/proc` は 5 個のプロセスしか見えない（codex-cli 0.166.0、2026-11-02）。このため名前を解決できず、ペインへの通知も打てない。Codex の Stop の hook は sandbox の外で走る（`/proc` が全部見え、tmux に届き、`~/.local/state` に書けた）。
- 決定:
  - sandbox の中かどうかは、`CODEX_THREAD_ID` が在って、かつ上にエージェントが見つからないか tmux のサーバに届かないとき、とする。時間切れは届かないと数えない（sandbox はソケットを直ちに断る）。`CODEX_THREAD_ID` だけでは決めない。sandbox の外でも渡るため。
  - sandbox の中の `send` は、名前を解決も通知もせず、`--to` に書かれた文のまま、送り箱に 1 件残して 0 で終わる。残す形は、メッセージのファイルと同じ形。`--check` は何も書かない。形が読めない `--to` は、ここでも止める。
  - 一時ディレクトリにも書けない sandbox（`read-only`）では、理由を出して終了コード 1 で止める。
  - 送り箱を届ける側（sandbox の外で走る hook）は、次の「保留の通知は Claude の asyncRewake と Codex の Stop の hook で届ける」にある。
- 理由と却下した案: sandbox の中で止めて、sandbox の外で打つよう承認を求める案は、毎回の承認か自動の確認が要るので採らない。送り箱なら、書けるものだけで受け付け、届けるのは外で走るものに任せられる。
- 出どころ: 2026-11-02。ユーザの決定（sandbox の中の send は送り箱に書き、Codex の Stop の hook が届けること）、Organizer の実測と設計、Worker の実装。

# harness message の待つ時間と上限は、測った窓の内側に取る

- 症状（実測）: Enter の前に 0.2〜1 秒待つと、Codex では 4 回とも送られた。直後の Enter は両方の CLI で 1 回ずつ取りこぼされた（2026-11-02、Claude Code 2.1.316・codex-cli 0.166.0）。ターンは Enter の 1〜2 秒後に始まる。
- 決定:
  - 本文の上限は 32 KiB。受け手は本文を道具の出力として受け取り、Claude Code は道具の出力を約 30,000 文字で切るので、日本語で約 10,000 字の本文なら全部届く。
  - 受け付けない文字は、改行と tab を除く制御文字（ESC・CR・DEL・C1 を含む）と、文字の向きを変える文字。取り除かずに断る。取り除いた本文は送り手が書いたものではないため。空の本文も断る。
  - 通知の行を打ってから Enter までの待ちは 0.5 秒（測った窓の真ん中）。送られたことを待つ長さは、最初の Enter の後と 2 回目の Enter の後に 4 秒ずつ（読む間隔は 0.25 秒）。合わせて 8 秒が、1 回の送信が宛先の lock を持つ長さの上限になる。
  - 直近とみなすキーの秒数は 10 秒。1 つの文の 2 つのキーの間にこれより長い間が空くことは少なく、もっと長く取ると、人が止まった後も通知を止めてしまう。
  - lock を待つ長さは 15 秒。持ち手は 10 秒未満で手放すので、止まった持ち手でなく遅い持ち手への待ち。
- 理由と却下した案: どの値も、測った事実か、他の値の上限から決めた。実際の運用で足りなくなったら、値を見直す。却下した案: 値を設定のキーにする案（ユーザが決める理由が無く、キーが増えるだけ。保持の期間と行数だけは、置き場が溜まる量に関わるのでキーにした）。
- 出どころ: 2026-11-02。Worker の決定（Organizer が測った窓の内側）。

# 保留の通知は Claude の asyncRewake と Codex の Stop の hook で届ける

- 症状（実測）: idle でない宛先へのメッセージは、`send` が保留にしたまま、同じ宛先への次の `send` まで誰も届けなかった。Codex の sandbox の中で書いた送り箱も、誰も届けなかった。Claude Code 2.1.316 では、Stop の hook を `"asyncRewake": true` にすると、hook は背景で走り、Claude の状態は idle のままで、終了コード 2 で終わると標準エラー出力の文が「Stop hook feedback」として Claude に届いて Claude が動く。動かしたときは、idle の間はその場で、busy の間は進行中のターンの中で、AskUserQuestion のダイアログを開いている間はダイアログに触れずに閉じた後に届いた。背景の hook はターンが終わるたびに 1 つずつ増え、3 分を超えても打ち切られず、Claude が終了すると一緒に終わった。（この測定は 3 分までで、その先は後の「Claude の待つ hook は配線の timeout を待つ上限より長く取る」で測った）codex-cli 0.166.0 の Stop の hook（同期と `"async": true`）は sandbox の外で走り、標準入力に `session_id` を持つ。新しい hook を足すと「Hooks need review」と信頼し直しを求められた（2026-11-02、Linux（WSL2）、tmux 3.4。Organizer の測定）。
- 決定:
  - Claude の `harness hook message-wait`（Stop。配線は `"asyncRewake": true`。`timeout` は上限より長く書く。後の「Claude の待つ hook は配線の timeout を待つ上限より長く取る」）:
    - 標準入力の `session_id` から識別子 `claude-<会話の id>` を決める。置き場の `waiters/<識別子>.lock` を取れなければ、何も出さずに 0 で終わる。待つ hook は 1 つのセッションに 1 つで、ターンが終わるたびに増える hook は、すぐ終わる。
    - lock を持ったまま、2 秒ごとに、自分宛ての保留（state が pending で readAt が無い）を探す。最初の待ちの前に 1 回探す。置き場のディレクトリの更新時刻が動いたときだけメッセージを全部読み、動かなくても 30 秒ごとに読む。見つけたものは、宛先ごとの lock の中で状態を読み直してから、通知済み（経路 `rewake`）にして記録に足し、通知の 1 行（複数なら 1 行ずつ）を標準エラー出力に出して、終了コード 2 で終わる。
    - 上限は 8 時間。過ぎたら lock を手放してからもう一度探し（手放す直前に `send` が待ち手を見て任せたメッセージを取りこぼさないため）、あれば 2、無ければ 0 で終わる。上限の後は、待つ hook の居ない場合と同じに、`send` が idle の宛先のペインに打つ。次のターンの終わりに新しい hook が始まる。
    - 非対話の実行（`claude -p`）では待たない（後の「Claude の非対話の実行では待つ hook は保留を 1 回だけ探して終わる」）。
    - 起動したセッションが居なくなったら、すぐ 0 で終わる: 上のエージェントのプロセスが無い・起動時刻が違う（pid が使い回された）・`~/.claude/sessions/<pid>.json` の `sessionId` が待っている会話と違う（`/clear` は同じプロセスで新しい会話を始める）。
    - lock の取得は 0.5 秒やり直す。`send` は待ち手が居るかを見るために同じ lock を一瞬取るので、その一瞬に始まった hook が諦めないため。
    - 0 で終わらないのは、メッセージを見つけたときだけ。引数や設定が誤りでも、`session_id` が無くても、置き場を作れなくても、0 で終わる。
  - `send` の分岐: 宛先が Claude で、宛先の `waiters/<識別子>.lock` を別のプロセスが持っていれば、ペインには何も打たず、保留だけを書く（`--check` も同じことを言う）。確認と通知の判断は宛先の lock の中で行い、hook も同じ lock の中でメッセージを通知済みにするので、メッセージは動かされるか打たれるかのどちらかで、両方にはならない。Codex 宛てにはこの分岐が無い。
  - Codex の `harness hook message-stop`（Stop。配線は `"async": true`・`"timeout": 900`）:
    - 標準入力の `session_id` から識別子 `codex-<会話の id>` を決める。
    - 自分の送り箱を届ける。件は rename で取り分けるので、同時に走る 2 つの hook が同じ件を 2 度届けない。`from` は件が入っていたディレクトリの持ち主で、件の中身は信じない。本文はもう一度検査する。`--to` は、`send` と同じ解決（送り手の tmux セッションの Organizer・`worker:<番号>` は hook の payload の `cwd` のリポジトリから数える）で決める。決められた件は置き場に書き（id は件のもの。置き場に既にあれば書き直さない）、宛先に通知を試みる。決められなかった件は、送り主 `harness`・宛先は送り手・`replyTo` は件の id のメッセージで、理由を返す。理由に引く `--to` の文は 80 字までにし、本文が断る文字を `?` にする。置き場にも書けなければ、件を送り箱に戻す。
    - 自分宛ての保留があれば、`waiters/<識別子>.lock` を取り（取れなければ、待つのは先に居る hook に任せて 0 で終わる）、自分のセッションが idle になるのを待って、通知の 1 行を自分のペインに打つ。打つ手順は `send` と同じ（宛先の lock の中で、事実を読み直し、打ち、待ち、Enter、確認）。状態が idle でない・コピーモード・直近にキーが押されている間は 2 秒ごとにやり直し、ペインが無い・エージェントがペインの下に居ない・打てなかったときは終わる。上限は 10 分。
    - 自分のペインは `harness sessions` と同じ一覧（`send` が他の宛先に使うもの）の、自分の識別子の行から決め、`type_notice` がエージェントの pid がそのペインの下に居ることを確認する。hook の環境の `TMUX_PANE` は使わない。理由は下。
  - 配線: `src/agents_harness/wiring/claude-settings.json` の `Stop` に、今の `session-stop` と同じ組（matcher の無い組）の 2 番目の項目として足す（`merge_hooks` は matcher の同じ組を 1 つに混ぜ、ハーネスの項目を先に置くので、別の組にすると順序が入れ替わる）。`src/agents_harness/wiring/codex-hooks.json` の `Stop` に足す。このリポジトリ自身の `.claude/settings.json` と `.agents/hooks.json` にも同じ項目を足す。
  - 2 つの hook は何も止めない。`decision: block` も `continue: false` も返さない。終了コード 2 は、背景で待った hook が Claude を動かすためのもので、操作や commit を止める判定ではない（→ src/agents_harness/docs/hooks.md）。
  - 引数 `limit=<秒>` と `step=<ミリ秒>` を任意で取る。判定表が上限と間隔を短くするためで、配線は使わない。環境変数は使わない。
- 値:
  - 待つ間隔 2 秒: メッセージは書かれてから 2 秒のうちに動かされる。人が気づく遅れではなく、2 秒ごとに 1 つのディレクトリの更新時刻を見る費用は無いに等しい。Codex の状態を読む間隔も 2 秒: 読むたびにプロセスを起動するので、これより短くしない。
  - `message-wait` の上限 8 時間: 1 営業日。動いているセッションは、古い待ち手が居なくなるたびに、ターンの終わりで新しい待ち手を得る。上限の後の idle のセッションには、`send` がペインに打つ。
  - `message-stop` の上限 10 分: Stop の hook はターンの終わりに始まり、セッションは 1〜2 秒で idle になるので、待つのは入力している人かコピーモードの画面。busy のままのセッションは、次のターンの終わりにまた hook を持つ。配線の `timeout` 900 秒は、上限より長く取って、hook が自分で終わるようにする。
  - 全部読み直す間隔 30 秒、lock の取得のやり直し 0.5 秒（上の「決定」の理由）。
- 理由と却下した案:
  - 通知を 1 行にまとめない案は、ペインに打つときの決定（id が 1 つなので、受け手が読む入口が曖昧になる）だった。asyncRewake の標準エラー出力は、複数のメッセージの通知を 1 行ずつ並べる。受け手は `harness message read` を id なしで打てば全部を読めるので、行が増えても入口は曖昧にならず、打ち込みと違って 1 行を送りきる確認も要らない。
  - Codex の hook が `TMUX_PANE` を使わない理由: 共有の `codex app-server` の daemon が hook を走らせるとき、環境の `TMUX_PANE` が、この会話のペインでなく、daemon を起動したペインを指しうる（測定は 1 つのセッションだけ。複数のセッションでは測っていない）。Issue は「`TMUX_PANE` のペインに自分の pid が居ることを確認する」と書いたが、同じ確認は一覧の行（pid とペインが対）と `type_notice` の事実の確認が行う。環境の値を信じる代わりに、`send` が他の宛先に使うのと同じ一覧を使う。
  - 「Worker が決める」と書かれた値は上の「値」のとおり。実際の運用で足りなくなったら見直す。
  - 却下した案: SessionStart の hook を asyncRewake にする案（プロジェクトの設定から背景の通常の hook に替えられる）。Stop の hook の `decision: block`（止める権限は guard だけ）。watch が保留を通知する案（watch が動いていないと届かない）。待ち手を毎回新しく起動して lock を使わない案（ターンごとに hook が増え、測定では 5 つまで増えた）。Codex の hook が `harness sessions` を使わず `TMUX_PANE` で決める案（上）。
  - 配線が `message-wait` を持ち、起動した実行ファイルがそれを知らない場合（このリポジトリの clone の build が古い間・派生リポジトリでバージョンの固定だけを古い値へ戻したとき）、知らない hook の名前は終了コード 2 と使い方を出す（`hook` の入口の既存のふるまい）ので、`message-wait` の 2 が Claude を動かし、動いたターンの終わりにまた 2 で終わって、動かし続ける。これを bootstrap で防ぐ: bootstrap は `hook message-` で始まる hook の名前を、実行ファイルの `hook -h` の出力（hook の名前の一覧）にその名前が行として在るときだけ渡し、在らなければ何も言わず 0 で終わる。bootstrap は配線と同じ版で届き、古い実行ファイルの手前で働くので、古い実行ファイルにも効く。`message-` で始まらない hook（guard など）には確認を足さない: guard は時間の制限が短く、起こす道ではないため。費用は、message の hook の起動ごとに実行ファイルをもう 1 回起動すること。
- 出どころ: 2026-11-02。Organizer の測定と設計（2026-11-02 に確定した設計）、ユーザの決定（保留を Stop の hook で後から通知すること・Claude 宛ては asyncRewake を主にすること・Codex の sandbox の中の send は送り箱に書いて Stop の hook が届けること・このリポジトリ自身にも当てること）、Worker の実装と値の決定。

# Claude の待つ hook は配線の timeout を待つ上限より長く取る

- 症状（実測）: 配線に `timeout` を書かない `message-wait` が、起動から 600 秒で終わった。終わった後に busy や AskUserQuestion のダイアログの間に届いたメッセージは、保留のまま、次のターンの終わりまで通知されなかった（別のリポジトリの Organizer の報告。2026-11-02〜03、Claude Code 2.1.316〜2.1.317）。
- 原因の測定（2026-11-03、Claude Code 2.1.317、`--model haiku`、Linux（WSL2）、tmux 3.4。使い捨ての tmux サーバと、`XDG_STATE_HOME` を使い捨てのディレクトリにした置き場。`--debug-file` のログで確認）:
  - 配線が `"asyncRewake": true` だけの hook は、起動から 600.000 秒（09:12:09.813Z → 09:22:09.813Z）で SIGTERM を受け、ログに `Hook Stop (Stop) error: status code 143` が出た。`"asyncRewake": true` と `"timeout": 30` の hook は 30 秒（09:12:10.861Z → 09:12:40.861Z）で同じように終わった。つまり、host は asyncRewake の hook にも `timeout` を適用し、書かなければ 600 秒を使う。打ち切りは画面に何も出さない。
  - `"timeout": 1200` の hook は 600 秒を超えて動き続けた（18:22 に動いていることを確認。1200 秒まで動いた）。測ったのは 1200 秒までで、29100 秒は測っていない（長さを測るには 8 時間かかる）。host が `timeout` を 1200 秒まで守ったことから、上限より長い値を書けば hook は自分の上限で終わる、と読む。
  - 待つ hook の lock は 1 セッションに 1 つなので、通知が届く期間は、最後のターンの終わりからではなく、lock を持つ hook が起動した時点から数える。
- 決定: `src/agents_harness/wiring/claude-settings.json` と、このリポジトリ自身の `.claude/settings.json` の `message-wait` に `"timeout": 29100` を書く。`message-wait` の上限（`WAIT_LIMIT`、8 時間 = 28800 秒）より 300 秒長い。余白の 300 秒は、Codex の `message-stop`（上限 600 秒に対して配線の `timeout` 900 秒）と同じ。上限が先に来れば hook は lock を手放し、最後にもう一度探して自分で終わる。host に打ち切られると、最後に探す前に終わるので、`timeout` は上限より長くする。
  - 配線の `timeout` が上限より長いことは、`crates/agents-harness/src/message/core/wait.rs` の判定表が、package の配線とこのリポジトリ自身の配線の両方で見る。`timeout` が無い・600・上限そのもの、は落ちる例にした。
  - 派生リポジトリへは、`sync`（`harness install`）が `.claude/settings.json` のハーネスの項目を配線で置き換えるので、届く。Codex の hook のような信頼し直しが Claude にも要るかは、配線の変更で測っていない（測定では、フォルダの信頼の確認だけが出た）。
- 測定 2（待つ hook が起動してから 600 秒を超えた後に送ったメッセージ。同じ環境。送り手は別の Claude で、`harness message send --to <ペイン id>` を打った。時刻は UTC）:
  - 待つ hook が居ない状態（`timeout` 無し。起動から 600 秒で終わった後）に、busy のセッションへ送ると、`held: the target state is not idle (busy)` で保留になり、ターンが終わった次の Stop の hook が通知した。8 回の `sleep 20` を続けるターンへ 09:45:23 に送ったメッセージは、ターンが終わった 09:47:58 に通知された（2 分 35 秒後）。
  - 同じ状態で AskUserQuestion のダイアログを開いているセッションへ送ると、`held: the target state is not idle (waiting)` で保留になり、ダイアログを閉じて答えた後（09:48:06）に、次の Stop の hook が通知した。
  - `"timeout": 29100` の代わりに `"timeout": 1200` を書いた hook が起動から 12 分 34 秒（754 秒）を過ぎてから、busy のセッションへ送ると、`held (a hook is waiting for the target, and wakes it)` で保留になり、送った 0.1 秒後（09:29:29）に通知済み（経路 `rewake`）になった。ターンの途中の Claude に「Stop hook feedback」が届いた。
  - 同じ hook が居る状態で、ダイアログを開いているセッションへ送ると、09:29:29 に通知済みになり、ダイアログに触れず、閉じた直後に「Stop hook feedback」が届いた。
  - 測定のメッセージは、使い捨ての `XDG_STATE_HOME` の下にだけ書いた。マシン全体の置き場（`~/.local/state/agents-harness/messages/`）には書いていない。
- 理由と却下した案: `timeout` を書かず、host の既定の 600 秒に合わせて `WAIT_LIMIT` を 540 秒などに縮める案は、ターンごとに hook を作り直す費用が増え、通知が届く期間が 10 分に縮むので却下。hook を `nohup` などで host から切り離す案は、Claude を動かす経路（asyncRewake の終了コード 2）を失うので却下。
- 出どころ: 2026-11-03。別のリポジトリの Organizer の報告と実測、Worker の測定と決定。

# API の失敗で終わったターンの後は、間隔を空けて、読んでいないメッセージで動かし直す

- 症状（実測）: busy の Claude の Worker へ送って保留になった 3 通が、そのターンが「API Error: 529 Overloaded」で終わった後、30 分届かず、Worker は idle のままだった（2026-12-07、Claude Code 2.1.337）。会話の記録では、前の待つ hook がターンの始まりにそのターンを起こして終わった後、ターンの間に待つ hook は無く、失敗で終わった時刻に Stop の hook の記録が無い。保留を届けるのは Stop で始まる `message-wait` だけで、`send` は送る時にしかペインへ打たないので、ほかに届けるものが無かった。
- 測定（2026-12-07、Claude Code 2.1.337、Linux（WSL2）。HOME と tmux のサーバを分け、`ANTHROPIC_BASE_URL` を、決めた状態コードを返す手元の代わりの API に向けた。Anthropic の API の失敗は起こしていない）:
  - ふつうに終わるターンは Stop の hook を走らせる。API の失敗（400 と 529）で終わるターンは Stop を走らせず、StopFailure を走らせる。payload は `session_id`・`cwd`・`error` を持ち、529 の `error` は、実際に起きた件の会話の記録と同じ `server_error` だった。
  - StopFailure の `asyncRewake` の hook が終了コード 2 で終わると、Claude は「Stop hook feedback」を受けて動いた（400 と 529）。これは host の説明（StopFailure は hook の出力と終了コードを無視する、"Fire-and-forget — hook output and exit codes are ignored"）と食い違う。
  - 90 秒眠ってから終了コード 2 で終わる hook も、idle のセッションを動かした。
  - `message-wait` をそのまま StopFailure に配線するだけの形は、症状を直さなかった。保留の 1 通を持つターンが 12 回の要求の後に 529 で終わると、hook はすぐ動かし（通知済みになる）、動かしたターンも 12 回の要求の後に失敗した。代わりの API が直った後の 120 秒に、要求も hook も無く、メッセージは通知済みで読まれていないままだった。
- 決定:
  - `message-wait` を、配線の Stop と StopFailure の両方に置く（matcher は書かない）。payload の `hook_event_name` が StopFailure のときは、待ち手にならず、次の順で進む。
    - 置き場の `failures/<識別子>` に、続いた失敗の回数と、失敗ごとに新しい token を書く。
    - 回数に対応する間隔（1 回目から 1 分・5 分・15 分・1 時間）を待つ。5 回目からは対応する間隔が無いので、何も予定しない。
    - 待つ間に、記録が置き換わる（新しい失敗・ふつうに終わったターンが消した）か、セッションが居なくなれば、0 で終わる。
    - 間隔が過ぎた時点でセッションが busy か waiting なら、そうでなくなるまで待つ（上限は `message-wait` の 8 時間）。
    - 自分宛てで読んでいないもの（保留と、通知済みで読まれていないもの）を取り、保留は通知済み（経路 `rewake`）にして、通知の行を出して 2 で終わる。無ければ 0 で終わる。
  - Stop の `message-wait` は、始めに記録を消す。
  - 眠る hook は待ち手の lock を持たないので、idle の宛先への `send` はペインへ打つ。保留のメッセージは、間隔の間は保留のままで、記録と実際が合う。
  - 動かし直しの対象は Claude のターンの API の失敗だけである。ユーザが中断したターンと、Codex の API の失敗は、対象でない。
  - 失敗の種類は見分けない。直らない失敗でも、続く失敗の 1 組で動かすのは 4 回まで。
  - busy と waiting のほかの状態（idle・shell・読めない）では動かす。shell のコマンドが走るセッションは何時間もそのままのことがあり、待つと動かし直しがそこで止まる。asyncRewake は、どの状態でも画面に触れずに届く（前の「保留の通知は Claude の asyncRewake と Codex の Stop の hook で届ける」の測定）。
- 値: 1 分はすぐ直る失敗のため。合わせて 81 分は、1 時間ほどの障害を覆う。4 回を超える動かし直しは、直らない失敗でターン（1 回で 12 回の要求）を重ねるだけになる。
- 理由と却下した案:
  - すぐ動かす案は、上の測定のとおり、障害の中へ動かして、届ける機会を使い切る。
  - watch が idle の宛先の読んでいないメッセージを打つ案は、watch が動いていないと届かない（前の決定で、同じ理由で却下した）。ユーザが中断したターンと Codex にも効く形だが、ペインへ打つ経路が増える。
  - 失敗の種類で分ける案は、host の `error` の値の一覧に依る。回数の上限で止まるので要らない。
- 残るもの:
  - 4 回の後もそのままなら、watch の「30 分以上 idle」の知らせが残る手段。
  - ユーザが中断したターン（Esc）と、Codex のターンの API の失敗は、測っていない。
  - 60 分眠った後に動かせることは測っていない（測ったのは 90 秒まで。`timeout` を 1200 秒まで守ることは、前の「Claude の待つ hook は配線の timeout を待つ上限より長く取る」で測った）。
  - 後のバージョンの host が StopFailure の終了コードを無視するようになっても、自動で分かるものは無い。配線の判定表は項目が在ることだけを見るので、通り続ける。現れるのは、watch の idle の知らせと、`harness message list` で通知済み（経路 `rewake`）で読まれていないメッセージ。host をバージョンアップしたときは、次の手順で測り直す。
    1. [docs/host-measurement.md / 実物の Claude と Codex を測る](../host-measurement.md#実物の-claude-と-codex-を測る)の形で `HOME` と tmux のサーバを分ける。認証は渡さず、`ANTHROPIC_BASE_URL=http://127.0.0.1:<port>`・`ANTHROPIC_AUTH_TOKEN=dummy`・`CLAUDE_CODE_MAX_RETRIES=1` を渡す。
    2. その port で、POST に 529 と `{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}` を返す HTTP サーバを動かす。
    3. 作業用のリポジトリの `.claude/settings.json` の StopFailure に、数秒待って標準エラー出力に 1 行を出し、終了コード 2 で終わる `asyncRewake` の hook を置いて、1 つの入力を送る。
    4. 画面に「Stop hook feedback」が出て、代わりの API に次の要求が届けば、host は今も終了コードを守っている。動かすたびに失敗するので、確認したら tmux のサーバを終わらせる。
- 出どころ: 2026-12-07。Organizer の依頼と確定（すぐ動かす最初の案を差し戻し、起きた順の測定を求めた）、Worker の測定と案と実装。

# Claude の非対話の実行では待つ hook は保留を 1 回だけ探して終わる

- 症状（実測）: 配線のあるリポジトリの `claude -p` は、作業が終わった後も約 8 時間終了しなかった。`asyncRewake` の Stop の hook `message-wait` が終わるまで、CLI が終了しないため（claude 2.1.357。ある実行は、作業が約 3 分で終わり、プロセスの終了は 28,963 秒後）。
- 測定（2026-12-24、claude 2.1.358、Linux（WSL2）、`--model haiku`。hook の payload・環境・親のプロセスを書き出す hook で確認）:
  - 区別に使える 2 つの変数は、`-p`（`--input-format stream-json` を含む）と、標準入力をパイプで渡した起動で `CLAUDE_CODE_ENTRYPOINT=sdk-cli`・`CLAUDE_CODE_SESSION_ATTENDED=0`。起動する側が `cli` を渡しても `sdk-cli` になる。対話のセッション（`/clear` の後も）は `cli`・`1`。`--bg` は `cli`・`0`。
  - 変数だけでは区別できない。`sdk-cli`・`0` を持つ環境から起動した対話のセッションは `sdk-cli`・`1`（`ENTRYPOINT` は引き継いだ値が残る）。同じ環境から背景のサービスごと起動した `--bg` は `sdk-cli`・`0` で、argv は `claude bg-spare …`、標準出力は端末。
  - payload のキーと、セッションの記録の `kind`（`-p` でも `interactive`）は区別に使えない。
  - `-p` は `asyncRewake` の Stop の hook が終了コード 2 で終わると、次のターンを実行してから終了する。StopFailure の hook の終了は待たない。
- 実装後の確認（同じ日。`HOME`・`TMPDIR`・tmux のサーバを分け、認証は渡さず、`ANTHROPIC_BASE_URL` を手元の代わりの API に向けた）: `-p` と標準入力をパイプで渡した起動は約 0.5 秒で終了し、`message-wait` は 0 で終わった。`-p` の Bash の `git add -A` は PreToolUse の guard が止めた。`-p --input-format stream-json` と対話のセッションは待ち、対話のセッションはメッセージで「Stop hook feedback」を受けて動いた。2.53.3 の実行ファイルを同じ形で起動すると、`-p` は 30 秒の時間切れまで終了しなかった。
- 決定:
  - 次の全部が成り立つときだけ非対話と判定する: `ENTRYPOINT` が `sdk-cli`・`ATTENDED` が `0`・claude の argv を読める・argv に `--input-format stream-json`（`=` の形を含む）と `--sdk-url`（`=` の形を含む）が無い・argv に `-p` か `--print` があるか、claude の標準出力が端末でない。`--` より後の語はプロンプトとして読まない。
  - 非対話の Stop は、待ち手の lock を取らずに保留を 1 回だけ探し、あれば通知済みにして 2、無ければ 0 で終わる。通知したメッセージで 2 度動かすことは無いので、繰り返さない。実行の間に届いたメッセージは、ターンを 1 つ増やし、テキストの出力を変えることがある（待っていた形でも同じ）。
  - 非対話の StopFailure は、0 で終わり、失敗の記録を書かない。
- 理由と却下した案:
  - 誤って非対話と判定すると、対話や長く動くセッションが動かなくなる。誤って対話と判定しても終了が遅いだけ。そのため、どれかが無い・読めない・違う値のときは待つ。
  - stream-json の入力のセッションは、起動した側がターンの間も開いておく形で、誰が起動するかを列挙できないので、待つ。`claude remote-control` が起動するセッションの変数と argv は測っていない。
  - `--sdk-url` を持つプロセスは Remote Control のセッションで、人がターンの間に話しかけるので、待つ。根拠は、claude 2.1.358 に空の `HOME`・認証なし・存在しない宛先で `--sdk-url` を渡したときのエラー: `--sdk-url rejected: host "…" is not an approved Anthropic endpoint. This flag is reserved for Remote Control worker processes connecting to Anthropic's backend.`。stream-json の入力を伴うかは確かめていないので、その条件だけに頼らない。remote-control を実際に起動しては測っていない。
  - argv の `-p` だけで判定する案は、`-p` の無いパイプの起動を取りこぼす。起動する側が待ちを外す指定を足す案は、今ある起動が何も足さずに直らない。
- 残るもの:
  - `-p --input-format stream-json` の実行は、今までどおり hook の上限まで終了しない。
  - `/proc` の無い macOS では claude のプロセスが見つからず argv を読めないので、今までどおり待つ（2 つの変数は読めるが、それだけでは判定しない）。
  - 2.1.355〜2.1.357 は、実行ファイルに `CLAUDE_CODE_SESSION_ATTENDED` の文字列があることだけを確認した。後のバージョンで値が変われば、待つ側になる。
  - 短いフラグをまとめた形（`-pc` など）は `-p` と読まない。標準出力が端末でなければ非対話と判定する。
- 出どころ: 2026-12-24。測定と案は Worker、stream-json と argv が読めないときに待つ条件は Organizer。

# ペインのコマンドとして起動したセッションもペインを持ち、再起動の対象にはしない

- 症状（実測）: `tmux new-window claude …` の形で起動した対話のセッションには、同じサーバの中からでも `harness message send` で送れず、`harness sessions` のペインの欄が `-` だった。同じサーバの bash の中から起動したセッションには送れた（2026-12-24、claude 2.1.358、WSL2）。セッションの行のペインを `restartable_pane`（再起動に使えるペインの判定）で決めていたため。
- 決定: セッションの行の `pane` は居るペイン、`restartable` はそのペインを再起動に使えるかにする。通知と表示は `pane` を読む。再起動を出す・走らせる側（dashboard の `restart`・watch の自動の再起動）は、`restartable` でないペインを使わない。`harness sessions --json` の各行に `restartable` を足す。dashboard の行の下には、tmux の外とは別の注記を出す。
- 理由と却下した案: 通知を打つのはペインを閉じないので、居るペインが分かれば送れる。打つ直前の確認（エージェントがペインの根かその子孫である）は、根がセッション自身の形を元から通す。却下した案は次のとおり。
  - 断る文面にこの場合を足すだけの案（送れないままになる）。
  - `message` の側だけがペインを引き直す案（`harness sessions` の欄が `-` のままになり、`message` の宛先と食い違う）。
- 出どころ: 2026-12-24。Organizer の依頼、Worker の実装。
