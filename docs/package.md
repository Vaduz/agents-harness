# package 化した後のハーネスの形

ハーネスを package として配る形の設計と、その後の決定の記録。配布と
バージョンの固定と起動方法の今の形は [docs/distribution.md / 派生リポジトリへの配布](./distribution.md#派生リポジトリへの配布) にある。

前提は package としてバージョンを固定して配る決定（[docs/decisions/architecture.md / ハーネスは package としてバージョンを固定して配り、派生は設定・skill・役割文・配線だけを持つ](./decisions/architecture.md#ハーネスは-package-としてバージョンを固定して配り派生は設定skill役割文配線だけを持つ)。ユーザの判断、2026-09-26）で、ここでは書き直さない。

- 決定 3 — このリポジトリ自身の hook と skill の配線は、ソースの置き場を直接指す。書き出した写しは
  追跡しない。

# package と CLI の名前

- 決定 — package の名前は `agents-harness`（リポジトリ名と同じ）、CLI の名前は `harness`
  （[docs/decisions/architecture.md / CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）](./decisions/architecture.md#cli-の名前は-harness-にするpackage-名confd-の名前は-agents-harness-のまま)）。

# このリポジトリの配置

決定 1 の置き場に、次の中身を割り当てる。ツリーの図は使わず、置き場ごとに書く。

# src/ の中の割り当て

crate の module の割り当ては次のとおり（b4341e8 時点）。

- 共有部品は crate の直下に置く。設定（`config/`）・届けるファイルの一覧（`delivery/`）・表示の言語（`i18n/`）・
  言語ガード（`languages`）・起動するエージェントのフラグを `[launch]` から組む形と役割文のパス（`launch`。起動係と restart が読む）・git の hook の判定（`githooks`）・mise の固定（`pin`）・
  子プロセスの起動方法（`process`。[docs/decisions/architecture.md / 子プロセスの runner・一時ディレクトリ・git の包みは crate 直下に 1 本](./decisions/architecture.md#子プロセスの-runner一時ディレクトリgit-の包みは-crate-直下に-1-本)。pin から出した。git を起動する `git`・`git_in` と `ls-files` の `ls_files` もここに
  1 本ずつ置く。`process::tmux` は tmux のペインの問い合わせ、`process::git` は git の作業ツリーの最上位・最初の commit の読みも持つ）・一時ディレクトリ（`tempdir`。agents の template の下から出した）・このユーザだけがものを置けるディレクトリとファイルの確認（`private_dir`。message の下から出した。`message`・`watch`・`size`・`doc` が読む）・外から来る文字列の制御文字の除去（`external_text`。`watch`・`tasks` が読む）・Python 互換の JSON と文字列（`pyjson`・`pytext`・`pyshlex`）と posixpath（`pypath`）・
  同梱データ（`data`）・`/proc/<pid>/stat` の切り方と読み（`procstat`。`watch` と `message` が読む。
  [docs/decisions/architecture.md / /proc の stat の切り方は 1 か所](./decisions/architecture.md#proc-の-stat-の切り方は-1-か所)）・
  ホスト（Claude Code と Codex）のホームを答える規則（`host_homes`。`stats`・`workers`・`watch`・`skill`・`message`・`restart` が読む。
  [docs/decisions/architecture.md / ホストのホームを答える所と Codex の記録の先頭行を読む所は 1 か所ずつにする](./decisions/architecture.md#ホストのホームを答える所と-codex-の記録の先頭行を読む所は-1-か所ずつにする)）・
  mise の環境の解決（`mise_env`。`watch` と `phases` が読む。
  [docs/decisions/architecture.md / mise の環境の解決は crate 直下に置く](./decisions/architecture.md#mise-の環境の解決は-crate-直下に置く)）など。Python の標準 library のふるまいを仕様としてまねる再現は
  1 か所ずつにする（JSON の読み書きは `pyjson`、`str()`・`repr()`・OSError の文面は `pytext`、シェルの引用は `pyshlex`、
  `dirname`・`normpath`・`join`・`suffix`・`parts`・`parents` は `pypath`）。同じ再現を別の場所に写さない。写すと、片方だけが仕様とずれる。
- 対象ごとの module は `agents/`・`doc/`・`skill/`・`lint/`・`hooks/` と、
  `checks/`（commit 前の runner と `check --harness` の工程）・`testrun/`（テストの実行ファイルを同時に回す）・`devtools/`（開発用の道具）・`restart/`（起動の記録と再起動）。
  `code`・`deps` は TypeScript の検査器で、crate ではなく package（`src/agents_harness/`）の側に残る。
- 意味空間を持たない module は crate の直下に置く。下位コマンドの対応表（`cli`）・起動係（`start`）・
  Worker の clone のディレクトリを決める規則（`worker_clone`。[docs/decisions/architecture.md / Worker の clone のディレクトリを決める規則は crate 直下に 1 本](./decisions/architecture.md#worker-の-clone-のディレクトリを決める規則は-crate-直下に-1-本)）・
  どの clone で打たれたかの決め方（純粋な部分は `worker_clone`: `Place`・`classify`・`repo_key`・remote の URL の比べる形。隣の clone・origin・設定を読む部分は `clone_place`。マシンを読むので `core` は読まない。`tasks` も、ほかの module と同じにここを読む。
  [docs/decisions/architecture.md / 「どの clone で打たれたか」を決める部品は crate 直下に置く](./decisions/architecture.md#どの-clone-で打たれたかを決める部品は-crate-直下に置く)）・
  役割の語と、役割を運ぶ環境変数の名前（`role`。`organizer`・`worker`・`AGENT_ROLE` を値として書く唯一の所。[docs/decisions/architecture.md / 役割の語は crate 直下の role に 1 か所で書く](./decisions/architecture.md#役割の語は-crate-直下の-role-に-1-か所で書く)）・
  `tmux list-panes` の 1 行の読み方（純粋な `pane_listing`。書式・区切り・行・`parse`。[docs/decisions/restart.md / list-panes の行は 1 つの部品が読み、「clone の中のセッション」は link を解く場所を読み手に置く](./decisions/restart.md#list-panes-の行は-1-つの部品が読みclone-の中のセッションは-link-を解く場所を読み手に置く)）・Worker のペインを見つけること（マシンを読む `worker_panes`。`restart`・`start`・`stop`・`workers` が読む）・
  CI の中かの判定（`ci`。`install`・`doctor --with-ai`・`check` が読む）・
  プロセスがエージェントかの見分け（`agent_process`）・このペインのエージェント（`own_agent`）・ほかのペインに働きかけるコマンドを打った側（`pane_caller`）・セッションを起動した tmux のサーバ（`tmux_server`。
  `restart`・`stop`・`workers`・`message`・`start`・点検・hook が読む。[docs/decisions/architecture.md / エージェントのプロセスと tmux の部品は crate 直下に置く](./decisions/architecture.md#エージェントのプロセスと-tmux-の部品は-crate-直下に置く)）・
  起動するエージェントのコマンド行の形と、最初の入力を新しい会話にだけ付ける選び方（`launch_line`）・起動のフラグの出どころ（`launch_flags`）・配置のパスと配置が名指す Worker の番号の読み（`launch_layout`。マシンを読む。`start`・`clone_place`・`agents sync` が読む。[docs/decisions/architecture.md / 配置のパスと Worker の番号の読みは crate 直下に置く](./decisions/architecture.md#配置のパスと-worker-の番号の読みは-crate-直下に置く)）・Worker の clone を origin から作ること（`clone_prepare`）・エージェントや clone が作業を持っているかの判定（`unsaved_work`。
  `restart`・`workers`・`start`・`stop`・`watch`・`tasks` が読む。[docs/decisions/architecture.md / 起動の行とフラグ・clone の用意・作業を持っているかの判定は crate 直下に置く](./decisions/architecture.md#起動の行とフラグclone-の用意作業を持っているかの判定は-crate-直下に置く)）・
  セッションの状態の型（`session_status`。[docs/decisions/architecture.md / セッションの状態は型で持ち、Organizer のセッションを選ぶ規則は 1 つにする](./decisions/architecture.md#セッションの状態は型で持ちorganizer-のセッションを選ぶ規則は-1-つにする)）・
  リポジトリごとの追記だけの記録の読み書き（`repo_log`。`tasks` と `schedule` が使う。マシンを読むので `core` は読まない）・1 行 1 件の JSON の記録の文の読み方（純粋な `jsonl`。`tasks`・`schedule`・`events` が読む）・
  子プロセスの標準入力（`stdin_file`）・マシンの時計とタイムゾーン（`clock`。マシンを読むので `core` は読まない）・
  `git status --porcelain` の行の読みと、ユーザの git の設定が隠せない引数（`git_status`。何も読まない純粋な読みで、`core` も読む。[docs/decisions/architecture.md / git status --porcelain の行の形を読む決まりは git_status の 1 か所に置く](./decisions/architecture.md#git-status---porcelain-の行の形を読む決まりは-git_status-の-1-か所に置く)）・
  git の unified diff の読み（`git_diff`。何も読まない純粋な読みで、`coverage` と `publish_check` が使う。[docs/decisions/architecture.md / git の diff の出力は git_diff の 1 か所で読み、ユーザの git の設定で形が変わらない引数を付ける](./decisions/architecture.md#git-の-diff-の出力は-git_diff-の-1-か所で読みユーザの-git-の設定で形が変わらない引数を付ける)）・
  暦と時刻の文字列の換算（`iso`。何も読まない純粋な計算で、`core` も読む）・期間のフラグ `--days`・`--since`・`--until` の意味（`period`。`stats` と `recall` が読む。
  [docs/decisions/architecture.md / 時刻と暦の部品は crate 直下に置く](./decisions/architecture.md#時刻と暦の部品は-crate-直下に置く)）・
  sha256（`sha256`）・隠しの下位コマンド（`dev`）など。

自己検査の設定は package に入れない。読むのはこのリポジトリの自己検査だけで、派生リポジトリへは届けないので、
このリポジトリ自身の `.config/agent-harness.toml` の `[docs]` に書く（[役目を終えるものと形を変えるもの](#役目を終えるものと形を変えるもの)）。

- skill に同梱していた道具（tmp-owners）は、下位コマンド（`crates/agents-harness/src/skill/tmp_owners.rs`）にした。

# 役目を終えるものと形を変えるもの

写しの形（v0.1.x）の道具と台帳のうち、package の形で役目を終えたものと、形を変えて残ったもの。

- 写す道具（update）— 消した。sync が、届けるファイルを一致させること（実行権限を含む比べ方）・書く前に一覧を出すこと・`--check` で書かないこと・core.hooksPath を向けることを引き継ぎ、seed の
  3 方向マージは template の下位コマンドが引き継いだ（[docs/decisions/template.md / seed の 3 方向マージは template の下位コマンドが引き継ぐ](./decisions/template.md#seed-の-3-方向マージは-template-の下位コマンドが引き継ぐ)。ユーザの判断、2026-09-26）。バージョンの間の移行の仕組みは
  引き継いでいない。
- manifest（src/agents_harness/harness-manifest.toml）— 届けるファイルの一覧と混ぜる配線は
  `src/agents_harness/harness-delivery.toml` に移り、manifest に残ったのは `seed`（このリポジトリが持たない seed の
  一覧）だけだった。その後消し、seed の一覧はテンプレートの台帳（`src/agents_harness/harness-template.toml`）の
  単位に移した（[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)）。文書の検査と点検（T10）は、その単位の paths を読む。初回だけ置くものの
  中身も同じ変更で agents-harness に同梱した。輸出元のリポジトリを渡して受け取る今の template の下位コマンドは、
  テンプレートを当てる判定（[docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）に置き換わるまで、輸出元のリポジトリの clone に置く一覧のファイルを読む。
- 自己検査の設定 — このリポジトリ自身の `.config/agent-harness.toml` の `[docs]` に置く。分けていたのは
  配る設定と混ぜないためで、このリポジトリの設定は派生リポジトリへ届かない。読み手はこのリポジトリの文書の
  検査だけ。
  - 決定 — 派生リポジトリの検査が外す「届けたもの」の範囲は、バージョンの固定ファイルに記録する「届けた
    一覧」の全部（[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）。届ける skill の SKILL.md と役割文も
    `.md` で、このリポジトリのパス（src/ の下）を名指すので、届けた文書（`.agents/harness/docs/`）だけを
    外す形では落ちる。外さずに宣言を届ける形は採らない。
- 点検の項目。
  - T13（ハーネスのバージョンの遅れ）— conf.d のバージョンと最新の Release との差を見る
    （[docs/doctor.md / T グループ（ハーネス自身の整合）](./doctor.md#t-グループハーネス自身の整合)）。
  - C12（git の hook）— 派生リポジトリの core.hooksPath は `.agents/harness/githooks` を、このリポジトリでは
    src/agents_harness/githooks を指す。
    - 決定（Organizer の判断、2026-10-04）— core.hooksPath が未設定で git が起動する pre-commit が無く、追跡する
      置き場に hook が在る clone は、`steps` が空でも configured pass・installed fail・invocation unknown にする（前は 3 欄とも
      unknown で、doctor が fail 0 のまま commit 前の検査が回っていないことを名指さなかった）。派生リポジトリでは、
      届けた hook が在って core.hooksPath が向いていない clone（自動で向ける処理が走る前の新しい clone・向けない事情の
      在る clone）の doctor の結果が、unknown から fail に変わる。向けない事情（provider・`.git/hooks/` のほかの hook）が
      在る clone も、検査が回っていない事実は同じなので fail にする。直し方は、向けてよい clone なら `harness git-hooks`、向けない
      clone なら書かなかった理由と手順。ほかの hook か provider のために向けない clone では、それらを残したまま pre-commit
      （provider の設定）から bootstrap の `check hook` を起動して連結する形も添える。連結で起動するのは追跡する hook ではなく
      bootstrap にする。C12 は hook が検査を起動するかを bootstrap のパスで見る。
    - 理由 — doctor は git に hook の置き場を問い合わせて不在を確認しているので「確認していない」（unknown）は当たらない。
      `steps` が空でも hook はハーネスの自己検査か runner の固定の工程を回す。作った直後の clone は init・
      sync・session-start-tools が向けるので、「未設定を fail にする形も採らない」（テンプレートから作った直後は
      全部空が正常。→ [検査の考え方 / 欄の値と項目の状態](../src/agents_harness/docs/checks.md#欄の値と項目の状態)）の対象にならない。
      追跡する hook も無い clone は unknown のまま（C12 の前の決定（[docs/decisions/doctor.md / 明示の core.hooksPath が hook の無い置き場を指す clone は、steps の有無にかかわらず C12 を fail にする](./decisions/doctor.md#明示の-corehookspath-が-hook-の無い置き場を指す-clone-はsteps-の有無にかかわらず-c12-を-fail-にする)）のうち、この形だけが残る）。
    - 決定（Organizer の判断、2026-10-04）— git が起動する pre-commit が在り、それが実行でき、bootstrap か provider を
      起動して、ハーネスの自己検査を起動しない clone は、`steps` が空なら configured pass・installed pass・invocation unknown に
      する（前は 3 欄とも unknown で、案内は「何も回らない」だった）。派生リポジトリでは、hook を向けて `steps` が空の clone
      （テンプレートから作った直後の形）の installed が unknown から pass に変わる。案内は、回るのが runner の配線の読み取りの
      工程だけで、この clone 自身の検査は `steps` に書くと回ることにする。
    - 理由 — hook の在りかと実行権限と起動する先は doctor が確認しているので、configured と installed に unknown は当たらない。
      invocation は計画（`check pre-commit --plan --json`）を照合する欄で、`steps` が空のとき runner は JSON の計画を返さない
      ので確認できない。`steps` を埋めれば確認できるので、設定が空の側の unknown に当たる
      （→ [検査の考え方 / 欄の値と項目の状態](../src/agents_harness/docs/checks.md#欄の値と項目の状態)）。`steps` が空でも計画を JSON で返す形に
      runner を直して invocation を pass にする案は、今回は採らなかった（要るなら別の Issue にする）。
  - GH（`.github/workflows/dependency-audit.yml` と `.github/dependabot.yml` が設定と食い違っていないか）。2026-11-01 に作り直した（監査の workflow と `.github/dependabot.yml` を届けなくなり、GH は GitHub のリポジトリの Dependabot alerts と security updates を読む。→ [docs/decisions/doctor.md / GH はリポジトリの Dependabot alerts と security updates が有効かを GitHub の API で見る](./decisions/doctor.md#gh-はリポジトリの-dependabot-alerts-と-security-updates-が有効かを-github-の-api-で見る)）。以下は作り直す前の決定の記録。
    - 決定（Organizer の判断、2026-10-04）— invocation を常に unknown にし、確認しない理由（evidence の
      `notCheckedHere`）に、workflow と dependabot は GitHub の Actions で動き、結果は Actions の run にしか出ないことを出す。
      workflow を見た clone では、次にすることに `gh run list --workflow dependency-audit.yml` を出す。前は、`audit_runner` を
      埋めた clone で installed と同じ照合の結果を invocation に写していたので、CI を回していなくても照合が通れば pass になった。
      照合の結果は installed に残すので、fail の件数と exit code は変わらない。派生リポジトリでは、`audit_runner` を埋めて
      照合が通る clone の GH が pass から unknown に変わる。dependabot.yml だけの clone で `audit_runner` を埋めた形も、監査の
      workflow を見ていないのに pass だったものが unknown になる。
    - 理由 — doctor は workflow も dependabot も手元で回さない。照合は設定とファイルの食い違いを見るもので、動かした結果
      ではないので、invocation を pass にする根拠にならない（「未実行のものを合格にしない」。→
      [検査の考え方 / 欄の値と項目の状態](../src/agents_harness/docs/checks.md#欄の値と項目の状態)）。結果は Actions の run にしか出ないので、
      設定を埋めても unknown のまま変わらない、doctor が構造上確認しないものに当たる。機能の登録簿の feature "github" も、
      動作の確認を手作業（`gh run list`）としている。同じ群に足す GH-token の項目（[docs/decisions/doctor.md / GH-token の項目で CI の MISE_GITHUB_TOKEN の渡し方を見る](./decisions/doctor.md#gh-token-の項目で-ci-の-mise_github_token-の渡し方を見る)）の invocation と同じ読み方になる。
      回す必要のある検査なので n/a にはしない。
    - 決定（同じ判断）— `audit_runner` は workflow の動きを変えず、doctor の照合にだけ使う。空のときの案内を
      「決めると workflow の runner との照合が動く」に直し、workflow を見たときだけ出す（前は「決めると監査が動く」で、
      dependency-audit.yml の無い clone にも出ていた）。配る設定の雛形・このリポジトリの設定の全行コメント・
      crates/agents-harness/src/config/defaults.rs の注釈にあった「空なら監査の workflow を置かない」も、同じ意味に直した。
      `audit_runner` が空のときの installed は pass のままにする。runner の照合は当たらないが、detect job・level・dependabot
      の照合は確認しているためで、欄全体を unknown にすると、確認した部分が値から見えなくなる。
  - shebang と実行権限の決まり（[src/ の中の割り当て](#src-の中の割り当て)）を機械で見る点検は今は無い
    （作り直しは別の Issue で扱う）。
  - 決定 — 検査器を起動するときに、clone のルートの node_modules を `NODE_PATH` で渡す。package（バージョンごとの cache の
    置き場）の中の検査器は、派生リポジトリの node_modules の typescript を引けない（bun はファイルの位置から node_modules を探す。
    →
    [docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。typescript を import するのは code/repoScan.ts・code/exportGraph/scan.ts・code/mockTargets.ts・code/sizeMeasure.ts の 4 つ。
  - 決定 — clone に typescript が無い・使えないバージョンのときは、bun を起動する前に止めて入れ方を出す（Organizer の判断、2026-10-04）。
    引けないと bun の自動の導入が registry の最新（7.0.2）をユーザの bun の cache に入れ、7 系は検査器が使う JS の API を持たない
    ので TypeError で落ち、入れ方が出なかった（→
    [docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。
    - typescript を import する exports・cycles・mocks・size は、bun と同じ順（書き出した入口の祖先の node_modules、次に NODE_PATH）で
      typescript の package.json を探してバージョンを見る。無ければ入れ方を出して 127、5 系か 6 系でなければ引いた場所とバージョンを出して 1。
    - どの検査器も `bun --no-install` で起動する。上の探し方と bun の解決が食い違っても registry へ取りに行かず、cache に書かない。
    - 無いときの 127 は bun が無いときと揃える。言語ガードの「道具が無いマシンで赤くしない」は commit 前の検査と点検が自分で
      選んで回す道具の決まりで、ユーザが直接打つ（か自分で steps に入れた）下位コマンドには当てない。
    - 断片の devDependencies の typescript は ^5.0.0 のままにする。検査器は 6 系も通すので、6 系へバージョンアップした派生リポジトリは
      そのまま回る。断片の範囲を広げるかは、check-derived を 6 系で回した後に別に決める（typescript-eslint の peer は 6.1 未満）。

# このリポジトリ自身の決定の置き場

