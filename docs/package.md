# package 化した後のハーネスの形

ハーネスを package として配る形の設計と、その後の決定の記録。配布と
バージョンの固定と起動方法の今の形は [docs/distribution.md / 派生リポジトリへの配布](./distribution.md#派生リポジトリへの配布) にある。

前提は package としてバージョンを固定して配る決定（[docs/decisions/architecture.md / ハーネスは package としてバージョンを固定して配り、派生は設定・skill・役割文・配線だけを持つ](./decisions/architecture.md#ハーネスは-package-としてバージョンを固定して配り派生は設定skill役割文配線だけを持つ)。ユーザの判断、2026-09-26）で、ここでは書き直さない。

- 決定 1 — このリポジトリは src 型にする。package に入るもの（道具と hook・bootstrap・届ける文書・skill・
  役割文・git の hook・台帳の TOML・道具の宣言）は、全部 src/agents_harness/ の下の実体にする。ルート直下には
  package に入らないもの（このリポジトリ自身の文書 docs/・判定表 tests/・設定 .config/ など）
  だけを置く。当初の決定では入口を bin/、届けるものと台帳をルート直下に置く形だったが、ルートに package に
  入るものと入らないものが混ざり、何が package の中身かをルートの一覧から読めないので改めた（ユーザの
  指摘、2026-09-26）。
- 決定 2 — 派生リポジトリは package をバージョンを固定して導入する。派生リポジトリが持つのは設定・skill・
  役割文・hook の配線だけで、写す道具と移行の仕組みは役目を終える。
- 決定 3 — このリポジトリ自身の hook と skill の配線は、ソースの置き場を直接指す。書き出した写しは
  追跡しない。

# package と CLI の名前

- 決定 — package の名前は `agents-harness`（リポジトリ名と同じ）、CLI の名前は `harness`
  （[docs/decisions/architecture.md / CLI の名前は harness にする（package 名・conf.d の名前は agents-harness のまま）](./decisions/architecture.md#cli-の名前は-harness-にするpackage-名confd-の名前は-agents-harness-のまま)）。
- 理由 — package の名前は取得元の git の URL にも出るので、リポジトリ名とそろえると 1 つの名前で引ける。
- 変えないもの — 設定ファイルの名前（`.config/agent-harness.toml`）・環境変数の接頭辞（`AGENT_<名前>` の形）・
  guard の抜け道（`AGENT_GUARD_OK`）。どれも派生リポジトリの持ち物か、ユーザが打つものの中に
  書かれていて、名前を変えると全部の派生リポジトリで書き換えが要る。
- 却下した案 — 単数形（agent-harness）にそろえる案。リポジトリ名と package の名前がずれ、取得元の URL と
  package の名前の 2 つを覚えることになる。

# このリポジトリの配置

決定 1 の置き場に、次の中身を割り当てる。ツリーの図は使わず、置き場ごとに書く。

- crates/agents-harness/Cargo.toml — crate の名前（`agents-harness`）とバージョン。バージョンは Cargo.toml に
  固定で書き（git の tag から導く形は採らない）、tag の名前が `v` とバージョンをつないだものと一致するかを
  リリースの前に検査する（開発用の下位コマンド `release-check <tag>`。tag がまだ無いこと・
  作業ツリーが clean で HEAD が origin の main に在ることも見る。[docs/decisions/release.md / リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない](./decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない)）。
- src/ — package の同梱データと TypeScript の検査器。実行ファイルのコード（hook・guard・点検・検査器・同期の道具）は
  crates/agents-harness/ に在る。crates の中の分け方は
  [道具は検査する対象ごとに分ける](../src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける)の意味空間に従う。
  割り当ては [src/ の中の割り当て](#src-の中の割り当て)。TypeScript の検査器は src/ に置き、実行ファイルにデータとして
  同梱する。
- src/agents_harness/ の下のデータ — package に入る道具以外のもの（置き場ごとの一覧は
  [src/ の中の割り当て](#src-の中の割り当て)）。bootstrap 1 本（bin/bootstrap。bin/harness から改名した。中身は
  [docs/distribution.md / bootstrap](./distribution.md#bootstrap)。hook の配線・git の hook・
  npm の scripts が名指すのはこちら）・ハーネスの文書（docs/）・skill と役割文
  （skills/・prompts/）・git の hook（githooks/）・台帳の TOML・道具の宣言（harness-tools.toml）。
- tests/ — TypeScript の単体テスト。実行ファイルには入れない。判定表は crates/agents-harness/tests/ に在る。まとめて回す計画は
  `check --harness` の工程の表（crates/agents-harness/src/checks/harness.rs）が持つ（[サブコマンドの規則](./architecture.md#サブコマンドの規則)の
  開発用の下位コマンド）。
  - ハーネスの文書は派生リポジトリへ届ける（[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）。
  - skill と役割文は、派生リポジトリへ届けるものと、このリポジトリだけのもの（fix-issue と doc-maintenance）が
    同居するので、届けるものは台帳で名指す。
  - 台帳は機能の登録簿（`src/agents_harness/harness-features.toml`）と、派生リポジトリへ届けるものの
    一覧（`src/agents_harness/harness-delivery.toml`）と、テンプレートの seed の単位と過去のバージョンの台帳
    （`src/agents_harness/harness-template.toml`。harness-manifest.toml の seed の一覧を置き換えた）。
  - 道具の宣言（`src/agents_harness/harness-tools.toml`）は派生リポジトリへも届ける。このリポジトリの mise が
    読む置き場 `.config/mise/conf.d/harness-tools.toml` は、その実体への symlink（mise 2026.8.10 が symlink
    越しに読むことを `mise ls --current` で確認した、2026-09-26）。
- docs/ — このリポジトリ自身の決定（この文書）。届けない
  （[このリポジトリ自身の決定の置き場](#このリポジトリ自身の決定の置き場)）。package の外なので同梱されない。
- `.config/agent-harness.toml` — このリポジトリ自身の設定。自己検査の値（文書の検査の `[docs]`）もここに
  書く（以前は別のファイルに分けて .config/ に置いていた）。届けないので package の外に在り、
  tmuxp の配置・mise と同じ .config/ に並ぶ。
- ルートに package.json を置かない決まりは変わらない（→
  [言語ガード / ルートに package.json を置かない](../src/agents_harness/docs/languages.md#ルートに-packagejson-を置かない)）。
  TypeScript の単体テストを回す package.json は tests/ の側に置く。

同梱するデータ（bootstrap・届ける文書・skill と役割文・git の hook・台帳の TOML・道具の宣言）は、src/agents_harness/ の下に
実体として置き、build.rs が実行ファイルへ写す（[docs/decisions/architecture.md / 同梱は追跡ファイルだけを build.rs で写す](./decisions/architecture.md#同梱は追跡ファイルだけを-buildrs-で写す)）。
package の外（docs/・tests/・.config/ の下の自己検査の設定）は同梱されない。

# src/ の中の割り当て

実行ファイルのコードは `crates/agents-harness/` に在る。module の割り当ては、`crates/agents-harness/src/main.rs` の `mod` の並びと
各 module の冒頭のコメントを正とし、ここには module の一覧を写さない。写すと module を動かす変更のたびに
2 か所を直すことになり、片方が黙って腐る（→
[文書の書き方 / 設定値と一覧は文書に書き写さない](../src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)）。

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
- 読み手が `cli` だけの module のうち、`tmp_owners` は `skill/` の下に移した（tmp-workspace の skill が名指す道具で、
  skill に同梱していた道具の移し先なので、読み手の意味空間は skill）。`dev` と `node_checks` は crate の直下に残した。
  `dev` は config・pin・delivery・githooks・languages の答えを出す隠しの下位コマンドで、読み手は 1 つの意味空間ではなく
  全部の共有部品の判定表（`tests/lib_*.rs`）。`node_checks` は package 側の TypeScript の検査器（`code`・`deps`）を bun で起動する
  crate 側の起動係で、移す先の `code/` は crate に無い（検査器は package 側に残る）。1 本のために意味空間の
  ディレクトリを足すのは構造の決定なので、小さい整理の範囲では採らなかった。

決めたこと。

- 共有部品（crate の直下）に入れるのは、2 つ以上の意味空間から読まれるものだけ（→
  [同梱物の置き場 / 道具は検査する対象ごとに分ける](../src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける)）。
  例として、設定（`crates/agents-harness/src/config/mod.rs`）は hook とほぼ全部の道具が、git の hook の判定
  （`crates/agents-harness/src/githooks.rs`）は SessionStart の hook と agents の道具（sync・git-hooks・点検）が読む。
  TypeScript の `_lib`（`src/agents_harness/_lib/`）は code と deps が読む。
- TypeScript の検査器は src/ の下に置き、実行ファイルにデータとして同梱する。単体テスト（`*.test.ts`）と、
  それを回す package.json・bun.lock は tests/ に置く。テストは src/ の下の実体を相対パスで import する。
- 直接起動するファイル（bin/ の bootstrap・git の hook）は shebang と実行権限を持つ。TypeScript の
  検査器は cli が bun に渡して起動するので、持たない。この決まりを機械で見る点検は今は無い
  （作り直しは別の Issue で扱う）。

package の同梱データの置き場（[このリポジトリの配置](#このリポジトリの配置)）。実体を src/agents_harness/ の下に置き、
実行ファイルが build 時に写して同梱する。

- src/agents_harness/bin/bootstrap — bootstrap。sync が派生リポジトリへ届ける元。
- src/agents_harness/docs/ — ハーネスの文書。このリポジトリ自身の決定（docs/）は入れない。
- src/agents_harness/skills/ — skill。このリポジトリだけの skill も同梱され、どれを届けるかは台帳が決める。
- src/agents_harness/prompts/ — 役割文。
- src/agents_harness/githooks/ — git の hook。
- src/agents_harness/harness-features.toml — 機能の登録簿。点検が在り処を引く。
- src/agents_harness/harness-delivery.toml — 派生リポジトリへ届けるファイルの一覧と、キー単位で混ぜる配線
  （[docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)）。
- src/agents_harness/wiring/ — 派生の形の配線（Claude と Codex）。sync が混ぜる元。
- src/agents_harness/harness-template.toml — テンプレートの seed の単位と、言語ごとにパスごとの過去のバージョンの blob の名前
  （`[history.<言語>]`。[docs/decisions/template.md / seed は .seed の名前で同梱し、単位と台帳でバージョンを持つ](./decisions/template.md#seed-は-seed-の名前で同梱し単位と台帳でバージョンを持つ)。harness-manifest.toml の seed の一覧を置き換えた。言語ごとにした決定は [docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）。文書の検査と点検が、
  このリポジトリが持たない seed を見分けるためにも読む。
- src/agents_harness/template/ — テンプレートの seed の中身。派生リポジトリでのパスに .seed を付けた名前で置く。seed の訳は
  src/agents_harness/locales/<言語>/template/ の下に同じ名前で置く。
- src/agents_harness/harness-tools.toml — ハーネスが要る CLI の道具の宣言。このリポジトリの mise は
  `.config/mise/conf.d/harness-tools.toml`（この実体への symlink）から読む。注釈が英語の写し
  src/agents_harness/locales/en/harness-tools.toml は、英語の派生リポジトリへ届ける。
- src/agents_harness/locales/ — 出力の文面の訳（言語ごとの messages.toml と、`--help` の説明の help.toml。英語は
  `src/agents_harness/locales/en/` の下）。実行ファイルが同梱して読むだけで、派生リポジトリへは届けない（→
  [設定を埋める / 表示の言語は環境と設定で決める](../src/agents_harness/docs/configuration.md#表示の言語は環境と設定で決める)）。
  届けるファイルの訳（文書・役割文・skill・package.fragment.json・CI の workflow・tmuxp.yaml・harness-tools.toml・git の hook。
  原文と同じ相対パス）と、その節の対応表 sections.toml も
  同じ置き場に置く。訳は、設定の言語が
  その言語の clone で、原文の代わりに原文の届け先へ届く（→
  [文書の書き方 / 訳は原文の節と対で持つ](../src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ)）。

自己検査の設定は package に入れない。読むのはこのリポジトリの自己検査だけで、派生リポジトリへは届けないので、
このリポジトリ自身の `.config/agent-harness.toml` の `[docs]` に書く（[役目を終えるものと形を変えるもの](#役目を終えるものと形を変えるもの)）。

下位コマンドと起動する module の対応は `crates/agents-harness/src/cli.rs` が持つ。

判断に迷ったもの。

- 点検（doctor）は guard・hookutil を読む。点検は、ほかの意味空間の既定値や判定を
  読んで確認するのが仕事なので、読まれる側を共有部品に動かさず、点検の側の例外として扱う。共有部品の
  基準（2 つ以上の意味空間から読まれるもの）に点検の参照を数えると、hook の本体まで共有部品に入る。
  例外の範囲は guard・hookutil に限らず「点検は、ほかの意味空間の答えを読む側」である。doctor
  （`crates/agents-harness/src/agents/doctor/`）は、b4341e8 の時点で、言語ガード（`languages`）・git の hook の判定（`githooks`）・
  `skill::frontmatter`・`doc` の `common`・`check_markup`・`doc_claims`・`delivery`・`cli::COMMANDS`・`hooks::literals`・
  `i18n::switch` なども読む。読む先の一覧は doctor の `use crate::` が正で、ここには写さない。
- hookutil は hook と点検だけが読むので、上の例外により hooks に置く。
- `msg!` 由来の module の循環は、循環を解く決定（[docs/decisions/architecture.md / module の循環は共有部品を葉の置き場へ出して解く](./decisions/architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）では解かずに残す。残るのは `config` と `i18n` の循環（config が `msg!` で文面を作り、
  i18n が設定の言語を読む）と `delivery` と `i18n` の循環。後者の i18n 側の辺は crates/agents-harness/src/i18n/refs.rs の
  `crate::delivery::list::ledger()`・`crate::delivery::rewrite::references::moved` と、crates/agents-harness/src/i18n/sections.rs の
  `crate::delivery::template_ledger::derived_path`、delivery 側の辺は crates/agents-harness/src/delivery/ の list.rs・rewrite/references.rs・
  rewrite/keeps.rs・template_ledger.rs の `use crate::i18n::{Lang, sections}`（その下の ledger.rs・problems.rs・record.rs も `Lang` を読む）。どちらも意味は 1 方向で、
  文面の描画（`msg!`）が文書の参照 `{ref:…}` を届け先のパスに写すために台帳を読み、台帳と書き換えは訳の置き場の規則を読む。
  完全に解くには i18n が delivery を読まない形（描画側へ台帳の引き方を渡す、seed かどうかの判定を delivery 側へ寄せる、
  など）が要り、`msg!` の描画の経路を変える設計変更になる。必要になったときに Issue を切る。
- クラウドの初期化（hooks/session_start_remote.sh）は、package に移したときは `.sh` のまま置いた。移動と
  書き直しを同じ commit の列に混ぜないため。今の本体は `crates/agents-harness/src/hooks/session_start_remote.rs`。クラウドのセッションで mise を入れる形は
  [docs/distribution.md / bootstrap](./distribution.md#bootstrap)。
- package.fragment.json は派生リポジトリの人が自分の package.json へ写す元。
  - 決定（Organizer の判断、2026-09-27）— 届けるファイルに入れ、派生リポジトリの
    `.agents/harness/` の下（bootstrap と同じ置き場）に置く。派生リポジトリの README の Node の手順がこのパスを
    名指すので、「派生リポジトリ自身のファイルが決まったパスで名指すもの」に当たる（[docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)）。
    バージョンアップして中身が変わると sync の書く前の一覧に出るので、派生リポジトリが自分の package.json を合わせる
    合図になる。ネットワーク無しで開ける。
  - 却下した案 — 断片を出す下位コマンドを足す案。バージョンアップしても変わったことがどこにも出ず、手順を思い出して
    打ち直すしか無い。
  - 代償 — Node を使わない派生リポジトリにも 1 本届く。届けるファイルはバージョンと一致させる決まりなので、言語で
    出し分けない（sync の判定が clone ごとに変わる形を持ち込まない）。
  - devDependencies の typescript は、package の中の検査器（exports・cycles・mocks）も派生リポジトリの node_modules から
    引く（`NODE_PATH`）。範囲は ^5.0.0 で、検査器は 5 系と 6 系を通す（[役目を終えるものと形を変えるもの](#役目を終えるものと形を変えるもの)）。
- 2 本の README（hook と道具）はコードの隣に置く。ハーネスの文書からのリンクは docs/ の中だけにする
  決まり（[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）なので、文書からは名前で名指す。
- 変異を当てた clone で package を起動する方法 — doctor-cases は、基準の clone を置き場ごと写し、写した置き場の中の
  package を書き換える形にした（Organizer の判断、2026-09-27。その時点の実測で、58 件を 16 並列で 16〜17 秒。
  手元の 32 コアの 1 台）。check-derived は、写した package の置き場を `--package-dir` で渡す形にした。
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
- 機能の登録簿（`src/agents_harness/harness-features.toml`）— 残す。
  - `files` — 機能を成すこのリポジトリのソースのパス（src/・docs/・tests/ など）。
  - `template_files` — 機能が使う、テンプレートが置くファイル。
  - 点検の T12 は、登録簿とこの clone・doctor の項目の食い違いを見る。見る中身の正本は `crates/agents-harness/src/agents/doctor/t/t12.rs` の `check_t12()` の説明。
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
- 判定表とそれを回す下位コマンド — doctor-cases・check-derived・harness-only は開発用に移した
  （[サブコマンドの規則](./architecture.md#サブコマンドの規則)）。判定表が仮リポジトリを組むときは、走らせている clone の
  ハーネスを写すのではなく、package を入れて init する（harness-only・doctor-cases・
  check-derived のどれもこの形にした）。
- Node の道具を消す手順 — TypeScript の検査器は package に入り、派生リポジトリの clone には無いので、派生リポジトリが
  消すものは無い。README の `git rm` の手順と、それを見る点検は役目を終えた。動かすかどうかは言語ガードが決める。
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

- 決定 — seed を配る clone かどうかの判定が在った間は、この文書と Issue のコメントに書いた。
- 決定 — この文書自身は docs/ に置き、ハーネスの文書の置き場（src/agents_harness/docs/）には置かない。
  docs/ は package の外で派生リポジトリへ届かないので、この文書はこのリポジトリの目次だけから指される。
- 決定 — 写しの形の判定は消したので、以後は docs/ の下の ADR の置き場（`harness adr-next` が
  採番する置き場）に書く。届ける文書の一覧には入れない。判定は manifest の読み手から消した（manifest に残るのは
  seed の一覧だけ）。
- 理由 — 判定が在った間は、ADR の置き場が manifest の seed のパスで、このリポジトリに置くと seed を配る clone と
  判定され、ほかの seed の不在で点検と文書の検査が落ちた。
- 却下した案 — 別の名前の置き場を新しく作る案。ADR の規約の検査と採番の道具は既定の置き場を前提に
  していて、名前を変えると設定を 2 か所で足すことになる。
