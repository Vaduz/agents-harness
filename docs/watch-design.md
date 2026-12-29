# watch と sessions の設計

`harness watch`（dashboard）と `harness sessions`（生きているエージェントのセッションの一覧）の設計。実装は `crates/agents-harness/src/watch/`
にあり、ユーザ向けの使い方は [docs/dashboard.md / dashboard（harness watch）](./dashboard.md#dashboardharness-watch) にある。
ここには、コードを読むだけでは分からない決定と、その理由・却下した案・実測を置く。キーと既定値は書き写さず、
config の defaults（`section_defaults` の `watch`）が正本である（→ [キーの一覧はコードが正本](../src/agents_harness/docs/configuration.md#キーの一覧はコードが正本)）。

# 範囲と構成

- 決定 — dashboard は Rust で書き、ハーネスの実行ファイルに入れる。bun の実行時は足さない（ハーネスは実行ファイルだけで動く前提を
  保つ。→ [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)）。理由と却下した案は
  [docs/decisions/architecture.md / dashboard は harness の実行ファイルの中で動かし、セッションの読み手は 1 つにする](./decisions/architecture.md#dashboard-は-harness-の実行ファイルの中で動かしセッションの読み手は-1-つにする)。
  - 却下した案 — TypeScript の dashboard をそのまま同梱して bun で起動する。派生リポジトリに bun が無いマシンで動かず、言語ガードの
    前提と食い違う。
- 決定 — 画面が見るものを 2 群に分ける。スイッチと既定値が違う。
  - マシンの群（エージェント向け。ハーネスの関心と重なる） — エージェントのセッションの一覧（Claude・Codex）と、その停止と
    再起動・quota のウィンドウの表示と、閉じたウィンドウを開ける送信・CLI（claude・codex）の導入済みのバージョンと最新の
    Release の比較と自動の更新・status ページ・ssh-agent の鍵の有無と追加（起動時に鍵を足すかを尋ねるかは `[watch]` の設定で選ぶ。→ [ターミナルと signal](#ターミナルと-signal)）・イベントログ（`watch.jsonl`）。既定で on で、`[watch]` が
    空でもこの群だけが動く。
  - clone の群（リポジトリ向け） — origin の fetch と merge・lockfile が動いたときの `<package manager> install`・触れたパスで決める
    dev サーバの再起動・npm script のサーバ（build・pre_start・detached・pid ファイルでの引き継ぎ）・afterPull・pull を拒む
    blocked のパス・access の pane。既定で off（下の [clone グループ](#clone-グループ)）。
- 決定 — 端末では画面を描き直し、端末でないときはイベントを行で流す。節の on と off はフラグでなく設定（`[watch]`）で決め、
  フラグは「この回の動きを変えるもの」だけを持つ。
  - 理由 — 節は、この回の watch でなくマシンを表すものだから。`--help` に載せて黙って無視するフラグは、無いフラグより悪いので、
    効きの無いフラグは足さず、読めない引数は 2 で断る（`crates/agents-harness/tests/watch.rs` の判定表）。設定ファイルを指すフラグは持たない
    （設定は 1 ファイル）。
  - `--json` は `--once` と一緒にだけ渡せる。`--once --json` は 1 回分の panel のデータを JSON で出して終わり、送信も更新も
    merge もしない。機械が読む値は言語で変えない。
- 決定 — `harness sessions [--json]` は、生きているエージェントのセッションの一覧だけを出す。Organizer が ListAgents の補いに読む用
  （ペイン・cwd・会話の id・resume の行・状態・モデル・文脈のトークン・バージョン）。JSON は、一覧を `sessions` に持つ object にする。
  一覧の脇に欄を足しても、読み手を壊さないため。
  - 届ける permissions.allow の規則には、`Bash(harness sessions:*)` を足す（読むだけなので）。`watch` は足さない。merge・`claude -p`・
    `claude update` を起動しうる、ユーザがキーボードで打つ道具で、エージェントが打つ道具ではないため。

# 設定

- 決定 — `.config/agent-harness.toml` の `[watch]` の節に書く。設定は 1 ファイルの決定と、派生リポジトリが持つものの境界
  （→ [docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)）を保つため、ユーザごとのファイル（ホームの下）は足さない
  （→ [src/agents_harness/docs/configuration.md / 設定は 1 ファイル](../src/agents_harness/docs/configuration.md#設定は-1-ファイル)・
  [dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)）。
- 決定 — 述語や関数は書けない。再起動の条件は接頭辞の一覧（`restart_paths` と `ignore_paths`。どちらか 1 つだけ書ける）、コマンドで
  動かすサーバは argv の並び（`start`・`stop`・`probe`）にする。タイムゾーンは環境の TZ から取り、設定には持たない。
  - 理由 — Rust はユーザの設定に書かれた式を評価できない。文字列と並びの表なら、doctor の T02 が綴りの誤りを行ごとに見つけられる。
- 決定 — 設定の雛形（全行コメント）・doctor の未知のキーの判定・英訳の表（`locales/en`）は、節を足す変更が同じ commit で合わせる。
  設定の雛形は template の seed（config の単位）でもあるので、節を足す変更は template の ledger の履歴を通す
  （`template-ledger --check` が止める）。
- 決定 — 設定の項目の誤りが失うのは、その項目だけ。dashboard は停止せず、項目を除いて理由をイベントログに 1 行出す。

# clone グループ

clone の群は既定で off にし、エージェントの clone では拒む。

- 理由 — origin を checkout に merge すると、ハーネスの複数 clone の形では、エージェントが編集している clone の作業ツリーが変わる。
  「他の clone の作業ツリーを触らない」の原則と、Organizer の git の操作に衝突する。
- 決定 — origin の取り込み（pull）と、それに続く install・再起動・afterPull は、`[watch]` の `pull` を明示的に on にした clone でだけ
  動く。on にしてあっても、自分のセッションの一覧に cwd がこの clone のエージェントが居れば、`watch` は pull を拒んで理由を出す。
  一覧は画面と同じ読み手が作るので、一覧と拒む判定が食い違わない。一覧をまだ読んでいないときは、読むまで pull を待つ。
  想定する置き場は、配信用の別の checkout（人もエージェントも編集しない clone）。
- 決定 — 断る条件は `pull_allow_roles`（役割の並び。既定は空）で選べる（理由と形は
  [docs/decisions/architecture.md / clone の群の pull を許す役割は設定で選び、既定は断る](./decisions/architecture.md#clone-の群の-pull-を許す役割は設定で選び既定は断る)）。
  clone に居るセッション全部の役割（`AGENT_ROLE`）が並びのどれかと一致するときだけ許し、役割が読めないセッションは並びに何があっても
  断る。既定の空は、エージェントが居れば断る形のまま。
- 決定 — `pull` は origin を取り込むスイッチで、dev サーバの面倒を見るスイッチではない。設定に書いたサーバ（`[[watch.servers]]`）と
  `--start` のサーバは、`pull` の値にも、エージェントが clone で作業しているかにも依らず、状態の読み・操作・access の pane・起動時の
  起動の対象になる。dashboard が dev サーバを再起動する形は、もともとエージェントが編集する clone のためのもので、作業ツリーを書くのは
  merge だけだから。clone の群は、`pull` が on か、走らせるサーバが 1 つでもあるときに動く。
- 決定 — fetch までは観察の読み手が行い（`--once` も回す）、merge・install・再起動・afterPull は画面の loop が呼ぶ動かす側が行う
  （`crates/agents-harness/src/watch/cli/tree/observer.rs` と `crates/agents-harness/src/watch/cli/tree/apply.rs`）。`--once` は
  「N commit(s) would come in」の報告で終わり、merge しない。理由は
  [docs/decisions/architecture.md / clone の群は fetch までを読み手が観察し、merge・install・再起動は loop が呼ぶ動かす側が持つ](./decisions/architecture.md#clone-の群は-fetch-までを読み手が観察しmergeinstall再起動は-loop-が呼ぶ動かす側が持つ)。
- 決定 — npm script のサーバは `<package manager> run <script>` で起動し、package manager は lockfile から決める
  （bun.lock・bun.lockb・pnpm-lock.yaml・yarn.lock・package-lock.json の順に探し、最初に当たったものを使う。どれも無ければ npm。
  corepack の `packageManager` は見ない）。lockfile が複数ある clone は普通で、npm から bun に移って package-lock.json を消さなかった
  リポジトリも bun で install するため、順が中身の全部になる。
- 決定 — サーバとコマンドは、起動のたびに、その clone で mise が解決する環境で起動し、解決できなかったことと、受け継いだ環境とのバージョンの差は
  イベントログに出す（`crates/agents-harness/src/mise_env.rs`。環境変数の値は出さない）。ハーネスが起動する検査（linter とその呼び先）は
  mise の shims を PATH に足さず、リポジトリの設定で検査の環境を変えない。この決定とは対象が違い、線引きは決定の記録にある
  （→ [docs/decisions/architecture.md / watch が起動するサーバとコマンドは、いま clone の設定から mise が解決する環境で起動し、解決できなかったこととバージョンの差はイベントログに出す](./decisions/architecture.md#watch-が起動するサーバとコマンドはいま-clone-の設定から-mise-が解決する環境で起動し解決できなかったこととバージョンの差はイベントログに出す)）。

# セッションの読み取り

セッションの読み手を 1 つにする。

- 理由 — `~/.claude/sessions/<pid>.json` と `/proc` を別々の場所で読むと、生きているセッションの判定が食い違う。生死の判定は 3 工程
  （pid に signal できるか → 記録の `procStart` と `/proc/<pid>/stat` の starttime の一致 → `ps` のコマンドが claude か）で、pid の
  再利用で死んだセッションが数か月生きて見えた実測から来ている。
- 決定 — sessions の module（`crates/agents-harness/src/watch/io/sessions/`）を唯一の読み手にする。`harness sessions`・dashboard の
  画面・`harness tmp-owners`・`harness restart` が、同じ読み手の上に乗る。
  - tmp-owners は `live_flags`（記録ごとの生死）と `read_session_records` を、restart は `read_session_record`（pid 1 つ）・
    `live_flags`・Codex の `terminal_thread`（端末の pid から thread。端末と daemon は unix socket の相手で結ぶ →
    [Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](./decisions/architecture.md#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ)）を読む。
  - restart の `/proc` の読み（名前と親・cmdline・起動時刻）も `crates/agents-harness/src/watch/io/processes.rs` の 1 本にした。
  - restart と watch/io の循環は、restart を読む唯一の読み手だった `session_actions` を `watch/cli` に置いて、restart → watch/io の
    1 方向にして解く。共有部品を葉へ出す形を採らなかったのは、`flags_for` などのフラグの組み立てが設定と起動係を読み、葉に出すと
    動かす部品が増えすぎるため。
- 決定 — macOS には `/proc` が無いので、Codex の行・記録の無い claude の行・starttime の照合は出さない（restart が `/proc` の無い OS で
  止まるのと同じ扱い。行を落とすだけで、画面は動く）。
- 得るもの — Codex の会話の id。codex の会話の id は子にだけ渡る変数にしか無いが、codex が開いている rollout（`~/.codex/sessions/…/rollout-*.jsonl`）の
  1 行目の session_meta の行から thread の id を読める。この読み手を共有するので、Organizer の `restart --worker N --resume` が codex の
  ペインでも通る。

# セッションの再起動と停止

セッションの再起動は仕組みを 1 つにし、起動の行を出どころで選ぶ。

- 理由 — ハーネスの restart は、tmux のサーバに `respawn-pane -k` を渡し、新しい対話シェルを起動し、起動の行を打ち込む形で、フラグは動いている
  argv を使い回す（[docs/decisions/restart.md / restart は tmux に渡して自分を再起動し、フラグは動いている argv を使い回す](./decisions/restart.md#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す)）。
  dashboard が別の再起動の仕組みを持つと、ペインの記録と停止の順が 2 通りになる。
- 決定 — dashboard の `(r)estart` もハーネスの仕組み（restart の module）で再起動する。エージェントが打つ `harness restart` との差は 2 つだけ。
  - 誰が打つか。dashboard はユーザがキーボードで打つ道具なので、`harness restart` の「打った側が Organizer でなければ止める」の規則は
    掛けない（ペインでのユーザの指示は、その操作についてのユーザの判断。→ 役割文の「Worker が停止したとき」）。`harness restart` の
    規則は変えない（`session_actions` は `restart::main` を呼ばない）。
  - 起動の行。起動係（`harness start`）か restart が起動したペイン（`AGENT_ROLE` を持つ）は、動いている argv を使い回す。それ以外
    （手で開始した素のセッション）は `claude --resume <id>`・`codex resume <id>`。記録（restart の record）には、dashboard から
    再起動したことを書き、`restart --status` がそれを出す。
- 決定 — watch が自分で決める再起動（`[watch] sessions_auto_restart`）も同じ仕組みを通り、記録の `by_role` が `watch` になる。自分で決める側は、
  人が押す操作と違い、再起動で失うものを先に確認する。入力欄の文・保留のメッセージ・役割が無いセッションの起動時のフラグ（`launch_for` はそのセッションに
  resume の行だけを使い、argv は使い回さない）を失うときは再起動しない（→ [docs/decisions/restart.md / watch は idle で遅れたセッションを会話を続けて再起動する](./decisions/restart.md#watch-は-idle-で遅れたセッションを会話を続けて再起動する)）。
- 決定 — セッションの停止は SIGTERM を送り、20 秒待つ。終わらなければ動かしたままにして、SIGKILL には上げない。その端末の前には人が居り、
  失敗して生かしたままの停止は、人の作業を持っていく停止よりよいため。

# アクティビティバー

セッションの下に、会話の記録から組む活動の棒を出す（理由と形は
[docs/decisions/architecture.md / watch の活動の棒は会話の記録から組み、目盛りは busy・idle・無しの 3 つにして、待ちは右端だけが言う](./decisions/architecture.md#watch-の活動の棒は会話の記録から組み目盛りは-busyidle無しの-3-つにして待ちは右端だけが言う)）

- 決定 — SESSION の節の各セッションに、題と metadata の下の 3 行目として足す。1 目盛りの長さは `[watch] session_tick_minutes`（分。既定 20）で、
  棒の右端が「いま」。目盛りの数は quota の棒と同じく端末の幅で決まる。
- 決定 — 履歴は、生きているセッションの会話の記録（Claude の jsonl・Codex の rollout）から、初見に 1 回全部読み、以後は追記された分だけ読んで
  組む。棒は `AgentSessionRow` に入れず、panel の別の表（pid が鍵）に持つ。`--once` と `sessions` は何も書かない。
- 決定 — `--once --json` の各セッションに、棒の元の値（`activity`）を足す。`harness sessions` の出力は変えない。

# quota と CLI のバージョン

- 決定 — Claude の quota の cache は temp の `<アプリ名>-cache` に置く（アプリ名は、ルートの `package.json` の `name`、無ければルートの
  ディレクトリ名）。ファイルの名前は、同じ quota を読むほかのプログラムとの取り決めなので変えない。ディレクトリを使う条件は
  [docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う)。
  - claude-quota.json は、マシンの上のほかのプログラムが書く共有の写しで、watch は読むだけ。
  - next-watch-claude-quota.json は、watch が自分で取った値を置く場所。next-watch が書いたこのファイルも読む。半分だけ書かれた
    ファイルを読み手が見ないよう、別の名前で全部書いてから rename する。
  - 2 つのうち新しいほうが 30 分以内なら、usage の endpoint に尋ねない。
- 決定 — usage の endpoint の 429 は `Retry-After`（読めなければ 10 分）だけ待つ。GitHub の最新の Release と status ページの 403 と 429 も待つ。
- 決定 — 閉じた 5 時間のウィンドウを開ける送信（quota_session）は、既定で off にする。`claude -p` を自動で打つ機能で、plan の message を使う費用の
  操作だから、on にするのはユーザの設定だけにする。`quota_session` で始まるキーが 1 つでも書いてあれば、`--quota-session` と
  `--quota-session-at` は無視する（このマシンが何をするかは設定が決め、フラグが黙って上書きしてはならない）。1 つのキーは自分の CLI だけを
  言う。`claude` を on にしても `codex` は on にならない。
  - 送る message は、ウィンドウを開けるだけなので、一番安いモデルを名指す（Claude は `--model haiku`、Codex は `-m gpt-6-luna`）。理由と選び方は
    [docs/decisions/architecture.md / quota のウィンドウを開ける送信は、一番安いモデルを明示して送り、モデルは設定のキーにしない](./decisions/architecture.md#quota-のウィンドウを開ける送信は一番安いモデルを明示して送りモデルは設定のキーにしない)。
  - 送る場所は、書いていなければユーザの cache の置き場の下で、`claude` には `--setting-sources user` を渡す（理由は
    [docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う)）。
  - `--once` では、送信も更新も起動しない。

# 子プロセスと依存

- 子プロセスの runner — ハーネスの runner は crate 直下の `process` の 1 本で、起動して・時間で打ち切って・出力を集める形
  （[docs/decisions/architecture.md / 子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本](./decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本)）。
  watch は 3 つの形を足し、別の runner は作らない。
  - 流す形（`claude update`・`<package manager> install`・afterPull・npm script のサーバ） — 出力を行ごとにイベントにし、終わりを待たない。
  - 対話の形（Codex の quota） — `codex app-server` に JSON-RPC を改行区切りで書き、答えを読む。標準入力を一時ファイルで渡す決定
    （[docs/decisions/architecture.md / 子の標準入力にはパイプでなく一時ファイルを開いて渡す](./decisions/architecture.md#子の標準入力にはパイプでなく一時ファイルを開いて渡す)）は、
    1 回で書き切る入力のためのもので、往復には合わない。この 1 形だけパイプで持ち、例外として記録に書いた
    （→ [docs/decisions/architecture.md / watch の対話の形だけは子の標準入力にパイプを使う](./decisions/architecture.md#watch-の対話の形だけは子の標準入力にパイプを使う)）。
  - 離す形（detached のサーバ） — setsid で自分のプロセスグループにし、標準出力をログのファイルに向け、watch が終わっても残す。
- 依存 — 直接の依存を足すには決定が要る（[docs/decisions/architecture.md / Rust の依存は serde_json と regex だけを足す](./decisions/architecture.md#rust-の依存は-serde_json-と-regex-だけを足す)）。
  watch に要るものは 2 つで、決定の記録は
  [docs/decisions/architecture.md / watch の依存は libc と HTTPS の crate を足す](./decisions/architecture.md#watch-の依存は-libc-と-https-の-crate-を足す)。
  - OS の呼び出し（生死の `kill(pid, 0)`・SIGTERM と SIGKILL・termios の raw mode・ioctl の TIOCGWINSZ で読む端末の大きさ・setsid・
    localtime_r）は、標準ライブラリに無い。`libc`（std 自身が使う束縛の crate。全 target の build の組に既に入っている）を足す。
  - キーボードの読み取りと画面の描画は ESC の列を手で書き、端末の crate（crossterm など）は足さない。読むキーは Ctrl-C・Enter・Tab・
    Shift-Tab・矢印・PageUp と PageDown・Esc・Backspace・印字できる文字だけで、ほかのキーは落とす（対応しないキーのバイトが、打った文字として
    届かないようにする）。
  - HTTPS（quota の usage・status ページの summary・GitHub の releases/latest）は、プロセスの中の crate（`ureq` と rustls の組）で話す。
    信頼する証明書は実行ファイルに同梱し（`webpki-roots`）、マシンの証明書の置き場に依らない。決め手は OAuth の token の扱いで、dashboard は
    「token はログにもイベントにもファイルにも残らない」を約束している。
    - 却下した案 — `curl` を子で起動する。token を argv に書けば `ps` に見え、標準入力で渡せば上の一時ファイルの決定でディスクに書く。
      どちらも約束を破る。パイプから `--config` で渡せば守れるが、curl の無いマシンでは quota・services・tools の行を落とすことになる。
    - 却下した案 — tokio。thread と mpsc で足りる。
    - 実測（2026-10-16、WSL2 x86_64、rust 1.98.1、zig 0.15.2、cargo-zigbuild 0.23.4） — 4 つの target（linux の musl 2 つ・macOS 2 つ）を
      cargo-zigbuild で `--release` で build できた（x86_64-musl 75 秒・aarch64-musl 77 秒・aarch64-apple-darwin 78 秒・x86_64-apple-darwin 74 秒）。
      x86_64-musl の実行ファイルは api.anthropic.com と TLS の接続を張り、HTTP 404 を受けた。実行ファイルの大きさは、呼び出しの有無の差で
      +1.73MB（x86_64-musl、strip と lto あり）。
- 並列の形 — tokio を足さず、std の thread と mpsc で書く。節ごとに読み手の thread を持ち、snapshot を channel で画面の loop に送る。
  画面の loop は 1 秒（`--sample`）で回り、キーボードの読み取りも thread で行う。git の fetch を画面の loop から外すのは、同期の fetch が画面を
  約 2 秒止めたため（取り込む前の TypeScript の実装での実測、2026-08-21）。

# ターミナルと signal

- 決定 — raw mode は入力の側だけに掛け、出力の加工は残す（`\n` が行頭に戻る）。Ctrl-C は SIGINT でなくキーとして届く（`ssh-add` に端末を返している間を除く。下の項）。
- 決定 — SIGINT・SIGTERM・SIGHUP は、その場でプロセスを終わらせず、loop が読むフラグを立てる。停止したことの記録・端末の復元・
  起動した npm script のサーバへの signal を先に済ませるため。サーバは自分のプロセスグループに居て、端末から SIGHUP を受けないので、
  SIGHUP を既定の扱いのままにすると、端末を閉じたときにサーバが残る。
- 実測（tmux の別のサーバ・WSL2 x86_64・debug build） — npm script のサーバと detached のサーバを持つ仮のリポジトリで watch を起動し、tmux のサーバを終わらせた。
  4 秒後、npm script のサーバは居らず、detached のサーバは動いたまま、`watch.jsonl` に停止の記録が残った。SIGTERM・SIGINT・q は、
  同じく npm script のサーバが停止し、detached のサーバが残り、停止の記録が残った（`crates/agents-harness/tests/watch.rs` が 3 つの signal で確認する）。
- 決定 — `ssh-add` に端末を返している間は cooked mode で、Ctrl-C の SIGINT が watch にも届く。この間だけ SIGINT の handler を、届いたことを記録するだけのものに替え
  （`terminal::with_interrupt_left_to_child`）、子が SIGINT で終わったときは人が質問を取り消しただけとして watch を続ける。子がそれ以外で終わったときは、外から watch だけに
  送られた SIGINT として、子が終わった後に停止のフラグを立てる。画面の `add` と、`[watch]` の設定による起動時の質問は同じ `tool_actions::ssh_add` を通るので、この 1 か所で両方に効く。
  SIGTERM と SIGHUP は変えない。却下した案は SIGINT の無視（子に引き継がれ、`ssh-add` が Ctrl-C で終わらなくなる）
  （→ [docs/decisions/architecture.md / watch が ssh の鍵を尋ねている間の Ctrl-C は、鍵の追加だけをやめ、watch は止めない](./decisions/architecture.md#watch-が-ssh-の鍵を尋ねている間の-ctrl-c-は鍵の追加だけをやめwatch-は止めない)）。
- 決定 — 起動時に鍵を足すかを尋ねるかは `[watch]` の設定で選ぶ（キーと既定値は config の defaults が正本）。尋ねるときは、起動前でなく画面の loop が ssh の card を受け取ったときに、
  画面の `add` と同じ道で、1 回の watch で 1 度だけ尋ねる。起動時に agent に届かず後から届いた場合も尋ねるため。端末でないときと `--once` は、設定にかかわらず尋ねない
  （→ [docs/decisions/architecture.md / watch が ssh の鍵を足すかの質問は設定で選び、既定は尋ねず、尋ねるときは画面の loop から 1 度だけ尋ねる](./decisions/architecture.md#watch-が-ssh-の鍵を足すかの質問は設定で選び既定は尋ねず尋ねるときは画面の-loop-から-1-度だけ尋ねる)）。
- 決定 — 閉じた pipe への書き込みは SIGPIPE でプロセスを終わらせず、EPIPE を返させる（watch の起動時に SIGPIPE を無視する。子は無視を受け継がない）。

# crate 内の配置とテーブルテスト

- イベントログ — `[watch] log_dir` の `watch.jsonl`。1 行に JSON の object を 1 つ追記し、次の起動で 12 時間以内の最大 200 件を戻す。
  起動時に読むとき、ファイルを新しい 5,000 行に詰める。
- crate の中の置き場 — `crates/agents-harness/src/watch/` の下に、3 層を core → io → cli の 1 方向で置く（向きは、層を持つすべての module の決まりで、`crates/agents-harness/src/layering.rs` の単体テストが守る）。
  - core は純粋（データの型・ログの形式・キー・画面の行・各節の判定）で、ファイル・network・時計・プロセスに触れない。判定表で守る
    （→ [src/agents_harness/docs/checks.md / 判定表は落ちる例と落ちない例を対で持つ](../src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ)）。
  - io は外の世界（端末・ディスク・network・thread・子プロセス）。
  - cli は組み立て（引数・読み手の一覧・画面の loop・操作の dispatch）。
  - module の循環は共有部品を葉へ出して解く（[docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）。
- 文面と注釈 — 画面の文字列とイベントの文面は全部 `msg!` に載せ、英語の訳の表を同じ commit で合わせる
  （[docs/decisions/i18n.md / 文面は msg! の印と英語の訳の表で持ち、自己検査が欠けと古さを止める](./decisions/i18n.md#文面は-msg-の印と英語の訳の表で持ち自己検査が欠けと古さを止める)）。
  `--help` の文面は help.toml の訳を持つ。コードのコメントは英語だけで書く
  （→ [docs/development.md / コードのコメントは英語だけで書く](./development.md#コードのコメントは英語だけで書く)）。
- 判定表 — 実物の形の標本（`/proc/<pid>/stat` の行・`ps -A -o` の行・`~/.claude/sessions/<pid>.json` の記録・Codex の session_meta と
  turn_context と token_count の行など）を、テストの中の定数として持つ。標本は crate の単体テストと `crates/agents-harness/tests/watch.rs` の表にある。
  プロセスを起動するテスト（script のサーバ・detached のサーバ）は、偽の script（sh）を使う。

# 外へ出る通信

- 決定 — マシンの外へ出る通信に上限を置く。usage は 1 分に 1 回まで・status ページも 1 分・Release は 10 分・CLI の更新は Release ごとに 1 回・
  quota のウィンドウを開ける送信は閉じたウィンドウか指定の時刻ごとに 1 回。一覧とそれぞれを止めるキーは
  [docs/dashboard.md / 外へ出る通信](./dashboard.md#外へ出る通信) にある。
- 決定 — `--once` では、送信も更新も merge も起動せず、作業ツリーにも HOME にも書かない（pull が on の clone では fetch を打ち、
  remote-tracking の ref だけが更新される）。
- 決定 — token は、その CLI がマシンに書いた credentials から読み、発行元の endpoint にだけ送る。GitHub の token は、GitHub 自身の API と
  このマシンの address だけに送る（`github_api` はリポジトリ自身の設定なので、別の host に送ると、派生リポジトリが自分のサーバを書いて、
  doctor を回した人の token を受け取れてしまう。→ [src/agents_harness/docs/configuration.md / dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)）。

- 公開パッケージ next-watch の扱い（ユーザの決定、2026-10-16） — agents-harness を公開した後に、公開パッケージ next-watch を archive する。
  next-watch を並行して保守しない（直しは harness にだけ入れる）。GitHub のリポジトリは 2026-12-28 に archive した。同じ日のユーザの決定で、
  この状態のままにする。npm の deprecate と README の案内は行わず、npm の package が案内の無いまま install できることは受け入れる。
