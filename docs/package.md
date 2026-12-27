# package 化した後のハーネスの形

ハーネスを package として配る形の設計と、その後の決定の記録。配布と
バージョンの固定と起動方法の今の形は [mise による配布と bootstrap](#mise-による配布と-bootstrap) と
[Rust の実行ファイルの形](#rust-の実行ファイルの形) にある。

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

決めきれない項目は、その節に「未決」として選択肢と判断材料を書き、
[未決の一覧](#未決の一覧)に集める。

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
  [mise による配布と bootstrap](#mise-による配布と-bootstrap)の「bootstrap」。hook の配線・git の hook・
  npm の scripts が名指すのはこちら）・ハーネスの文書（docs/）・skill と役割文
  （skills/・prompts/）・git の hook（githooks/）・台帳の TOML・道具の宣言（harness-tools.toml）。
- tests/ — TypeScript の単体テスト。実行ファイルには入れない。判定表は crates/agents-harness/tests/ に在る。まとめて回す計画は
  `check --harness` の工程の表（crates/agents-harness/src/checks/harness.rs）が持つ（[CLI の下位コマンド](#cli-の下位コマンド)の
  開発用の下位コマンド）。
  - ハーネスの文書は派生リポジトリへ届ける（[ハーネスの文書の届け方](#ハーネスの文書の届け方)）。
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
  （[派生リポジトリが持つもの](#派生リポジトリが持つもの)）。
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
  など）が要り、`msg!` の描画の経路を変える設計変更になる。必要になったときに Issue を切る（[未決の一覧](#未決の一覧)）。
- クラウドの初期化（hooks/session_start_remote.sh）は、package に移したときは `.sh` のまま置いた。移動と
  書き直しを同じ commit の列に混ぜないため。今の本体は `crates/agents-harness/src/hooks/session_start_remote.rs`。クラウドのセッションで mise を入れる形は
  [mise による配布と bootstrap](#mise-による配布と-bootstrap)の未決。
- package.fragment.json は派生リポジトリの人が自分の package.json へ写す元。
  - 決定（Organizer の判断、2026-09-27）— 届けるファイルに入れ、派生リポジトリの
    `.agents/harness/` の下（bootstrap と同じ置き場）に置く。派生リポジトリの README の Node の手順がこのパスを
    名指すので、「派生リポジトリ自身のファイルが決まったパスで名指すもの」に当たる（[派生リポジトリが持つもの](#派生リポジトリが持つもの)）。
    バージョンアップして中身が変わると sync の書く前の一覧に出るので、派生リポジトリが自分の package.json を合わせる
    合図になる。ネットワーク無しで開ける。
  - 却下した案 — 断片を出す下位コマンドを足す案。バージョンアップしても変わったことがどこにも出ず、手順を思い出して
    打ち直すしか無い。
  - 代償 — Node を使わない派生リポジトリにも 1 本届く。届けるファイルはバージョンと一致させる決まりなので、言語で
    出し分けない（sync の判定が clone ごとに変わる形を持ち込まない）。
  - devDependencies の typescript は、package の中の検査器（exports・cycles・mocks）も派生リポジトリの node_modules から
    引く（`NODE_PATH`）。範囲は ^5.0.0 で、検査器は 5 系と 6 系を通す（[役目を終えるものと形を変えるもの](#役目を終えるものと形を変えるもの)）。
- 2 本の README（hook と道具）はコードの隣に置く。ハーネスの文書からのリンクは docs/ の中だけにする
  決まり（[ハーネスの文書の届け方](#ハーネスの文書の届け方)）なので、文書からは名前で名指す。
- 変異を当てた clone で package を起動する方法 — doctor-cases は、基準の clone を置き場ごと写し、写した置き場の中の
  package を書き換える形にした（Organizer の判断、2026-09-27。その時点の実測で、58 件を 16 並列で 16〜17 秒。
  手元の 32 コアの 1 台）。check-derived は、写した package の置き場を `--package-dir` で渡す形にした。
- skill に同梱していた道具（tmp-owners）は、下位コマンド（`crates/agents-harness/src/skill/tmp_owners.rs`）にした。

# CLI の下位コマンド

下位コマンドの一覧の正本は `harness --help`（`crates/agents-harness/src/cli.rs` の `COMMANDS`）で、各下位コマンドの使い方・引数・何をするかの正本は `<下位コマンド> -h` の出力である。その写しは
[crates/agents-harness/src/cli.rs](../crates/agents-harness/src/cli.rs) のディスパッチャー（`ported()`）の、下位コマンドごとの行の上のコメントに英語の出力で置き、`help-comments` が
出力との一致を見る（開発用の下位コマンドは `-h` を訳さないので写しを置かない）（→ [docs/decisions/docs-checks.md / 下位コマンドの説明の正本は -h であり、コードのディスパッチャーのコメントに写す](./decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す)）。
人が一覧で読む形は [docs/commands.md / コマンドリファレンス](./commands.md#コマンドリファレンス)で、`commands-doc` が `-h` の出力から生成し、食い違いを止める
（→ [docs/decisions/docs-checks.md / 人が一覧で読むコマンドリファレンスは -h から生成し、食い違いは commands-doc が止める](./decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める)）。
ここには方針と、決めた理由だけを書く。

- 残すもの — check・doctor・git-hooks・lint・ts-syntax・docs・markup・claims・drift・adr-next・start・
  exports・cycles・mocks・deps。呼び方は変わらない。
- 使い方の誤り（知らないフラグ・足りない引数・読めない値の形）— 下位コマンドを問わず、何も実行せず何も書かずに終了コード 2 で止める（`start` だけは引数を `tmuxp load` に渡すので例外）。
  1 は指摘・失敗・書き損じと、`sync --check`・`init --dry`・`template apply --check` の「書くものが在る」に使うので、終了コードで区別できる。
  引数が指すものがハーネスの外に無いか使えないとき（init の `--target` の clone が無い、など）は、対象の誤りとして 1 を返す。
  受け付けるフラグの一覧は `crates/agents-harness/src/args/accepted.rs` の 1 つの表に置き、単体テストが `-h` の載せるフラグと照らす（同梱の TypeScript の検査器 4 本の一覧だけは
  `node_checks::flags` にあり、`src/agents_harness/_lib/options.ts` と照らす）。下位コマンドの表の全部が知らないフラグで 2 で止まることは `crates/agents-harness/tests/unknown_flag_all.rs` が見る。決めた理由と却下した案は
  [docs/decisions/architecture.md / 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める](./decisions/architecture.md#読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード-2-で止める)・
  [docs/decisions/architecture.md / 受け付けるフラグの一覧は 1 つの表に置き、-h が載せるフラグと照らす](./decisions/architecture.md#受け付けるフラグの一覧は-1-つの表に置き-h-が載せるフラグと照らす)・
  [docs/decisions/architecture.md / 使い方の誤りの終了コードは 2 にそろえる](./decisions/architecture.md#使い方の誤りの終了コードは-2-にそろえる)・
  [docs/decisions/architecture.md / 全部の下位コマンドの使い方の誤りは 1 つの判定表で 2 を見る](./decisions/architecture.md#全部の下位コマンドの使い方の誤りは-1-つの判定表で-2-を見る)。
- 足すもの。
  - init — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `init` の行の上のコメント。出力は工程ごとに見出しと印を付け、基点の無い seed は、端末から
    打つときだけファイルごとに「上書き・マージ・スキップ」を聞く（→
    [docs/decisions/template.md / init は段階ごとに印をつけて出し、基点の無い seed は端末でだけ聞く](./decisions/template.md#init-は段階ごとに印をつけて出し基点の無い-seed-は端末でだけ聞く)）。
  - init が当てる seed（[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)、形は Organizer の判断、2026-10-04）—
    実行ファイルに同梱したものを、init の書き込みを全部済ませた後に、同じ実行の中で `template apply`（下の template の項）と同じ判定で当てる。
    - バージョンは `--version` > 対象の clone の conf.d > 最新の Release の順に決める（最新の Release が分からない・いま起動しているバージョンより古ければ、いま起動しているバージョン。
      → [docs/decisions/sync.md / バージョンを省いた init は最新の Release を固定し、その版の seed を当てる](./decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる)）。固定する
      バージョンがいま起動しているバージョンと違えば、seed はその場で当てない。最新の Release を固定するときは、書く実行が、その版の実行ファイルに渡し直して、その版の seed を当てる。
      `--version` か conf.d の固定で違うときは、「次にすること」に固定したバージョンで当てるコマンドを出す。当てられない
      ファイルが在れば、ほかを当てた上で init の終了コードを 1 にする（template apply と同じ）。
    - `--no-template` は seed を当てない。テンプレートの checkout や URL を渡す `--template` は無く、渡すと使い方の誤りとして止める。
  - init の `--target` の既定（ユーザの決定、2026-09-30。形は Organizer の判断、同日）— 既存のリポジトリに当てる 1 コマンドは、
    そのリポジトリの中で打つ `harness init`（先に `--dry`）にする。`--target` を省けば、cwd の git の作業ツリーの最上位
    （サブディレクトリから打ってもよい）。git の clone の外なら止める。
  - sync — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `sync` の行の上のコメント。写す道具（update）の「ハーネスの
    持ち物を一致させる」部分だけを引き継いだ。ふるまいの背景は
    [派生リポジトリが持つもの](#派生リポジトリが持つもの)と [mise による配布と bootstrap](#mise-による配布と-bootstrap)の「バージョンを
    バージョンアップする」と「最新への自動のバージョンアップ」。
    - `--to` を付けない sync（`--check` を含む）は、いま起動しているバージョンが固定したバージョン（conf.d）と違えば、何も書かずに 2 で止める
      （形は Organizer の判断、2026-10-04）。固定より新しい実行ファイル（ユーザの環境の harness や開発中の build）を
      派生の clone で直に打つと、固定は古いまま届けるファイルだけがそのバージョンの中身になり、固定したバージョンの bootstrap 越しの sync --check が
      差を出すため。バージョンは `pin::version::tag_form` でそろえて比べ、固定が無い clone は照合しない。終了コードは template apply の「当てる前に止める」
      （下の template の項）と同じ 2。
    - conf.d のバージョンの文字列が違っても、固定したバージョンの置き場の実行ファイル（bootstrap が起動するもの）がいま起動しているバージョンを名乗るなら
      通す（`pin::exe::place_version`。いま起動している実行ファイルがその置き場のものなら起動せずに通す）。conf.d の値ではなく、
      bootstrap 越しに届ける実行ファイルのバージョンと比べる形で、本番では置き場のバージョンは tag と一致するので結果は変わらない。判定表は
      1 つの build を偽のバージョンの置き場に置いて init と `sync --to` の渡し直しを確認し、別のバージョンを名乗る build は作れないので、文字列
      だけの照合ではその渡し直しが止まる。置き場の実行ファイルかどうか（`pin::exe::runs_from`。渡し直しの見分け）だけでは足りない。
      harness-only の `--package-dir` は、build した実行ファイルへ exec で渡す sh を置き場に置き、exec の後のいま起動している
      実行ファイルは置き場のものでなくなるため。mise と置き場の実行ファイルは、文字列が違うときだけ起動する。
    - 照合は `--to` の経路に置かない。`sync --to`・自動のバージョンアップ・init は固定したバージョンの置き場の sync に渡し直し、渡し直した先は照合を
      通る。いま起動している実行ファイルがその置き場のものでその場で届ける道は、照合が要らない。置き場を引けないときにいま起動して
      いる実行ファイルで届ける道（`sync::version::handover` の知らせ）は、この照合の追加では変えていない。
    - 案内は、固定したバージョンで届ける `sync --to <固定したバージョン>` と、いま起動しているバージョンにバージョンアップする `sync --to <そのバージョン>` の 2 つにした。
      固定したバージョンの bootstrap から打つ道は、bootstrap のパスが固定したバージョンで変わり（v1.1.0 より前は前の名前）、無い clone もある。
      `sync --to <固定したバージョン>` は固定したバージョンの sync に渡し直すので、バージョンで分けずに同じ結果になる。
  - hook — `hook <名前>` で guard・post-format・session-start などを起動する。配線は bootstrap にこれを付けて
    名指す（[hook の配線](#hook-の配線)）。
  - version — 使い方は [cli.rs](../crates/agents-harness/src/cli.rs) の `version` の行の上のコメント。
  - install — 使い方・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `install` の行の上のコメント。同梱したテンプレートの seed をフラグなしで当てる
    形は、[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)の「`harness install` からこの判定を起動する」
    （形は Organizer の判断、2026-10-04）。ここには決めたこととその理由を書く。
    - 判定は下の template の項の template apply と同じ。上書きのフラグは持たない。install は届ける permissions.allow の規則で確認なしに
      通り、規則は前方一致なので、install にフラグを足すとそのフラグも確認なしに通るため。`install --overwrite <単位>` は使い方の誤りで
      止まる。
    - CI の中（環境変数 CI か GITHUB_ACTIONS が空でなく、false・0 でもない）では当てずに 1 行出す。CI の checkout に seed を書くと、後の工程が CI で
      書いた差を見るため。GitHub Actions は CI を常に true にする（GitHub の文書
      https://docs.github.com/en/actions/reference/workflows-and-actions/variables の Default environment variables を
      2026-10-04 に読んだ。手元では測っていない）。フラグで外す形は、install を打つ CI の workflow を全部直す必要があり、直す前にバージョンアップすると
       CI の checkout に seed を書くので採らなかった。同梱した seed の CI の workflow は install を打たない（mise install で
      入れる）。
    - クラウドのセッション（Claude Code on the web。環境変数 CLAUDE_CODE_REMOTE が true）でも当てない。差は比べるが書かず、差が在れば、在ることと
      当てる手順を出す（→ [docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。
    - 記録（.config/agent-harness-template.toml）の無い clone では当てない。書かずに、当てたときの要約と、`template apply --check` で
      見て要らない単位を `--decline` で断ってから `template apply` を打つ案内を出す。記録の無い clone の 1 回目は手元に無い seed を全部
      置くので、install で当てると、前から在る派生リポジトリではユーザが要らない単位を断る前に、確認なしに通る
      エージェントの install が seed を置くことになる。template は届ける allow の規則に無いので、人が打つ 1 回目は確認を経る。
      記録の無い既存のリポジトリ（seed の同梱より前に作った派生リポジトリと輸出元のリポジトリ）は、人が template apply を打つ。init が
      seed を当てた clone には記録が在るので、空の clone に init を打った後の install は当てる対象になる。
    - いま起動している実行ファイルが固定したバージョンの置き場のものでなければ（`pin::exe::runs_from`。sync の渡し直しと同じ見分け）、置き場の
      実行ファイルの `template apply` に渡す。template apply は固定したバージョンと違うバージョンの同梱を当てずに止める（下の template の項）ので、
      ユーザの環境の CLI から install を打っても、固定したバージョンの同梱で当てるため。記録の無い clone の要約は、違うバージョンの同梱では立てない。
    - 出力は、差が無ければ要約の 1 行だけにし、書くものか当てられないファイルが在れば template apply と同じ一覧・やったこと・
      次にすることを出す。install を打つたびに単位の一覧が十数行出続けるのを避けるため。
    - 書いたファイルと記録は、template apply と同じ部品で、パスを名指しして自分で `git add` する（commit はしない。`git add -A` と `git add .` は使わない）。
      置き場の実行ファイルの `template apply` に渡した回は、渡し先がステージする。CI の中・記録の無い clone のように何も書かない回は、ステージもしない
      （→ [docs/decisions/template.md / template apply も書いたファイルを自分でステージする（commit はしない）](./decisions/template.md#template-apply-も書いたファイルを自分でステージするcommit-はしない)）。
    - 終了コードは、当てられないファイルが在るときと、当てる前に止めたとき（記録が読めないなど）に 1。init が当てられない
      ファイルを 1 にしたのと揃えた。飛ばしたとき（CI・クラウドのセッション・記録が無い・置き場の実行ファイルを起動できない）は 0
      （クラウドのセッションでは、当てられないファイルが在るときと記録が読めないときも 0）。guard が harness を
      起動できないときに通す導入のコマンド（bootstrap の `install`）も、記録の在る clone では（CI とクラウドのセッションを除き）seed を書き、
      テンプレートのエラーで 1 を返すことがある。導入の成否は出力の 1 行目で分かる。
    - セッション開始時の自動のバージョンアップでは当てない（ADR 0003 の決定。Organizer の判断）。
  - template — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `template` の行の上のコメント。最初に足し（ユーザの判断、
    2026-09-26。形は Organizer の判断、2026-09-27）、`template apply` に置き換えた
    （[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)。形は Organizer の判断、2026-10-04）。seed の中身と単位は
    実行ファイルに同梱していて（台帳は src/agents_harness/harness-template.toml）、テンプレートを取りに行かない。派生リポジトリでだけ動く。
    ここには決めたことと、その理由を書く。
    - 単位ごとに順に当て、単位ごとに結果（当てる・パス・エラー・断った・対象外）と要約の行を出す。ファイルごとの扱いは、
      手元に無ければ置く（記録上は当てたことがあり派生リポジトリが消したものは置かない）・同じならパス・古いだけなら上書き・
      手を入れたものは 3 方向マージ（記録のバージョンが今のバージョンと同じなら取り込み済み）・当てられなければ書かずに飛ばす。
    - 単位の中の 1 つが当たらないときは、当たるファイルだけを当て、単位の結果をエラーにして飛ばしたファイルを並べる
      （Organizer の判断、2026-10-04。ユーザの起票の「すでにファイルがある場合、マージできないのであればエラーでスキップ」が
      ファイルを単位に書いているため）。記録には当たったファイルの blob の名前を書き、単位は全部のファイルが当たったときだけ
      当てた単位に入れる（次の回に残りを当て直せる形）。
    - 記録（.config/agent-harness-template.toml）は、中身が変わるときだけ書き、そのときに version をいま起動しているバージョンにする
      （Organizer の判断、2026-10-04。バージョンアップするたびに 1 行だけの差を出さないため）。記録のファイルの値は、そのファイルが
      取り込んだテンプレートのバージョンの blob の名前で、マージの結果の blob の名前は書かない。書くと、次の回に手元がそれと同じことを
      「古いだけ」と読み、派生リポジトリが入れた変更ごと上書きするため。記録のキーには派生リポジトリが消した seed のパスも
      残るので、文書の検査の設定ファイルの中の参照の照合（判定表の `*-cases.toml` を外すのと同じ所）から記録を外す。
    - 書き終えた後に、置いた・上書きした・3 方向マージで当てたファイル、`--resolved` で記録したファイル、書いた記録を、パスを名指しして自分で
      `git add` する（commit はしない。ユーザの決定、2026-10-26。init と手で打つ sync に続けて「同じ形にする」こと）。
      ステージの部品は init と手で打つ sync と同じ `sync::stage::stage_in_index`。当てられずに飛ばしたファイルと `tmp/` の下に出した結果はステージしない。
      `--check` は index を変えず、ステージする予定のパスを一覧に出す。`git add` が失敗しても終了コードは変えず、理由とまとめた `git add` の行を出して使う人に任せる。
      自動のバージョンアップ（`sync::auto`）は template apply を呼ばないので変わらない
      （→ [docs/decisions/template.md / template apply も書いたファイルを自分でステージする（commit はしない）](./decisions/template.md#template-apply-も書いたファイルを自分でステージするcommit-はしない)）。
    - 最初の形の、衝突を `--check` の差に数えない形は改めた。`--check` は、書くファイル・記録の変化・当てられないファイルのどれかが
      在れば 1 を返す（Organizer の判断、2026-10-04）。最初の形で数えなかったのは、採らないと決めた変更と区別できないためで、
      単位を断る操作（`--decline`）を足したので、採らない単位は断れば 0 になる。`--check` でない回も、当てられない
      ファイルが在れば終了コードは 1。
    - 上書きのフラグ（`--overwrite <単位>`）は template apply だけが持つ（Organizer の判断、2026-10-04）。派生リポジトリの変更を
      消すので、届ける permissions.allow の規則で確認なしに通る形に置かない。届ける規則は `install` などを前方一致で通すが、
      `template` を通す規則は無い。`install`（template apply と同じ判定を起動する。上の install の項）にはフラグを置かず、guard でも止めない。上書きで
      消える中身は tmp/<日付>-harness-seed-overwritten/ に退避し、その置き場は消さない。届ける規則がフラグを通さないことは
      crates/agents-harness/tests/agents_template.rs の判定表が見る。
    - いま起動しているバージョンが固定したバージョン（conf.d）と違えば、何も書かずに 2 で止める（Organizer の判断、2026-10-04）。違うバージョンの
      同梱を当てると、次に固定したバージョンで当てたときに「古いだけ」と読んで戻すため。bootstrap から打てば同じバージョンになる。
      `--check` も同じく止める。違うバージョンの同梱で見た差は、固定したバージョンで当てるときの差と一致せず、見積もりにならないため。固定したバージョンが
      apply を持つ最初のバージョン（template/mod.rs の `APPLY_SINCE`）より前の clone では、bootstrap から打つ道が無いので、案内は sync --to
      だけにする。
    - 3 方向マージの基点は、記録のバージョンか、派生リポジトリのそのパスの履歴と台帳の過去のバージョンの突き合わせで決め、中身は派生
      リポジトリ自身の git から読む。最初の形の、基点をテンプレートの中間のバージョンへ進める探索は、過去のバージョンの中身を同梱しないので外した
      （ADR 0003 が採った代償）。衝突の印つきの結果と、基点が無いファイルの同梱の今のバージョンは tmp/<日付>-harness-seed-merge/ に出す。
    - `--resolved <パス>` を足した（形は Organizer の判断、2026-10-04）。基点が無いファイルは、手で今のバージョンの形に整えても
      基点が無いままで、断るか上書きするまでエラーが続いていた。衝突したファイルも、手で解いて自分の行を残すと、同じ基点で
      次の回にまた衝突する。`--resolved` は、そのファイルを、同梱の今のバージョンを取り込み済みと記録する（ファイルは変えない）。
      - 記録の値は同梱の今のバージョンの blob の名前にした。Issue の起票は手元の中身の blob の名前を書く形だったが、記録の値は
        「取り込んだテンプレートのバージョン」なので、手元の名前を書くと次の回に古いだけと読み、退避せずに今のバージョンで上書きする。
      - 受け付けるのは、今の判定で基点が無いか衝突するファイルだけ。それ以外のファイルと、断った単位・当てる条件に合わない
        単位・`--overwrite` の単位のファイルは使い方の誤りにした。きれいに当たるマージや古いだけの上書きを、黙って飛ばさない
        ため。単位ごとの `--decline`・`--overwrite` と同じく `template apply` のフラグにし、同じ回に他の単位も当てる。
      - テンプレートの次のバージョンで 3 方向マージを当てるには、取り込んだバージョンの中身が基点に要るが、過去のバージョンの中身は同梱しない
        （ADR 0003）。そのため、記録するときに同梱の今のバージョンの中身を派生リポジトリの object の置き場に書く（`git hash-object -w`。
        参照も作業ツリーも変えない）。判定は、記録のバージョンの object が在れば履歴に無くても基点にする（判定の形は同梱の決定のまま）。この
        object はどの commit からも辿れないので、`git gc` が消すことがあり（git 2.43.0 の git-config(1) の gc.pruneExpire。
        既定は 2 週間より古い辿れない object を消す）、他の clone には届かない。SHA-256 の clone では、記録の SHA-1 の名前で
        引けないので書かない。読めないときは、次のバージョンで「取り込んだバージョンの中身が無い」と基点が無いものと分けて出し、手で整えて
        記録し直す。
      - clone を問わず次のバージョンで当てたいファイルは、同梱の今のバージョンの中身を一度そのパスで commit して履歴に残す。例えば、
        `template apply --overwrite <単位>` で同梱のバージョンにそろえて commit し、tmp/<日付>-harness-seed-overwritten/ の退避から
        手元の形に戻して commit する。次の回は記録のバージョンが今のバージョンと同じなので取り込み済みとして通り、次のバージョンでは履歴のバージョンを
        基点に当てる。
      - 採らなかった案: 記録だけを書く（次のバージョンで毎回手で整え直す）、辿れる形で残す（参照を作る・基点の写しを派生
        リポジトリに追跡する）、過去のバージョンの中身を同梱する。後の 2 つは ADR 0003 の決定（記録の形・同梱しないもの）を改める。
    - 同梱より前の形（[docs/decisions/template.md / seed の 3 方向マージは template の下位コマンドが引き継ぐ](./decisions/template.md#seed-の-3-方向マージは-template-の下位コマンドが引き継ぐ)）。テンプレート（輸出元のリポジトリ）の checkout か git の URL（`@<ref>` つき）を渡し、
      `template bootstrap` は初回に手元に無い seed を置いて在る seed に 3 方向マージを当て、`template merge` は 2 回目以降に
      在る seed にだけ当てた。初回かどうかを clone に記録しなかったので、動詞で分けていた。URL は一時ディレクトリに履歴ごと
      clone し、seed の一覧の正本はテンプレートの checkout の一覧のファイルだった。同梱で、clone の経路ごと外した。
  - restart — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `restart` の行の上のコメント。Organizer / Worker のセッションが自分のペインで
    自分を再起動する（ユーザの決定、2026-09-27）。ハーネスをバージョンアップするたびにユーザが手で再起動していた手間を省く。
    形は Organizer の判断（2026-09-27）で、ふるまいと理由は
    [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
    - 自分のペインを再起動するフラグと `--resume` のフラグは、動いている claude の argv を使い回し、設定の `[launch]` は
      読み直さない。restart は `permissions.allow` で確認なしに通すので、読み直す形だと、エージェントが自分の clone の
      設定に任意のフラグ（権限の確認を外すフラグなど）を書いて自分を再起動できる。
    - Worker の既定のフラグ（`[launch]` の `worker_flags`）の effort を、xhigh から high に 1 段階下げた（ユーザの指示、
      2026-10-04。既定値はコードが正本）。当時の restart はどの形でもフラグを使い回したので、動いている Worker のペインには
      次の start まで効かず、`--closed` で再起動した Worker も xhigh のまま起きた（下の、フラグを打った側の設定から組む項の実測）。
    - Worker の既定のフラグのモデルを opus から sonnet（Sonnet 5.5）に変え、effort は Claude Code の既定（Sonnet 5.5 は
      medium）より 1 段階上の high のままにした（ユーザの決定、2026-10-05。Opus にしても成果が変わらないため）。
      派生リポジトリが設定に `worker_flags` を書いていなければ、届く既定が変わる。
    - 起動のフラグの既定を、Organizer は Opus 5.5・effort xhigh・advisor Fable、Worker は Sonnet 5.5・effort high・advisor Opus に
      変えた（ユーザの決定、2026-10-23。advisor は `--advisor` で書く）。派生リポジトリが設定に `organizer_flags` か
      `worker_flags` を書いていなければ、届く既定が変わる。理由・測った条件・却下した案は
      [docs/decisions/restart.md / 起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする](./decisions/restart.md#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする)。
    - 起動のフラグの既定から、Organizer と Worker の両方の `--advisor` を外した（ユーザの決定、2026-12-24。Claude Code の advisor が
      止まるため）。モデルと effort は変えていない。理由・測った条件・却下した案は
      [docs/decisions/restart.md / 起動のフラグの既定は advisor を指定しない](./decisions/restart.md#起動のフラグの既定は-advisor-を指定しない)。
    - Organizer のモデルが Fable のとき、その Organizer のペインは advisor を使わない（ユーザの決定、2026-10-16）。
      Fable の main が受け付ける advisor は Fable だけで、ユーザの settings の `advisorModel` が Fable を指していると
      対になるため。`harness start` と `harness restart` が、Organizer の claude のフラグの末尾に、advisor の道具を止める
      `--settings`（`env` の `CLAUDE_CODE_DISABLE_ADVISOR_TOOL`）を足す。Worker と Codex は変えない。理由・測った条件・
      却下した案は
      [docs/decisions/restart.md / Fable の Organizer のペインは advisor を使わない](./decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない)。
    - Organizer が Worker のペインを `--new` か `--closed` で再起動するときは、argv のフラグを捨てて、打った側（Organizer）の
      clone の commit した `[launch]` から組む（Organizer の判断、2026-10-05）。ユーザは、タスクの完了ごとの起動し
      直しで設定の変更が効くことを期待していた。
      - 上の理由と両立するのは、読む設定を誰が書くかで分けたため。読むのは打った側の clone の設定で、Worker は他の
        clone を書かず、打った側は `AGENT_ROLE` が organizer のペインに限る。エージェントが自分の設定にフラグを書いて自分を
        再起動する形は、自分のペインでは今までどおり argv を使い回すので生じない。設定のファイルが HEAD と同じことは、
        使い回すフラグが無いペイン（[docs/decisions/restart.md / 手で起動した AGENT_ROLE の無いペインも restart で再起動できる（--role）](./decisions/restart.md#手で起動した-agent_role-の無いペインも-restart-で再起動できる--role)）と同じく求める。
      - `--resume` は会話を続けるための再起動（バージョンアップした後など）で、argv を使い回す。
      - `organizer_flags` の変更は、Organizer が自分しか再起動できないので、次の start か手で起動するときにだけ効く。
        自分のペインの `--new` で設定を読む形は、自分のペインでは argv を使い回すという上の守りを広げるので採らない。
      - ユーザが設定に無いフラグを手で付けて起動した Worker のペインも、`--new` と `--closed` では設定のフラグに置き換わる。
        `--check` と実行時の出力に捨てたフラグを出す。保つときは `--resume` を使うか、そのフラグを設定に書く。対象に
        `AGENT_ROLE` が無いペインだけ使い回す案は、手で起動するときも `--check` の起動の行（`AGENT_ROLE` つき）を打つよう
        案内しているので見分けにならず、採らない。
      - 設定から組むのはフラグだけで、会話の id・役割文・Remote Control の名前の由来は変えない。
      - 読めない設定と型の合わない値は、`--closed` が `[harness]` を読むときと同じく、既定値のフラグに倒さずに止める。
        既定値に倒すと、設定の誤りに気づかないまま、意図しないフラグで Worker が起きるため。
    - 許可の規則（`restart:*`）は、最初は sync の配線で届けず派生リポジトリが手で足す形にしたが、
      配線から届ける形に改めた（ユーザの決定、2026-09-28。[hook の配線](#hook-の配線)）。
    - Codex のペインでも動く（ユーザの決定と Organizer の判断、2026-09-27）。起動の行の先頭に
      `codex update &&` を挟み、役割文は `-c developer_instructions` で渡し、続けるときは `codex resume <id>` で
      続ける。Codex の sandbox の中からは動かせないので、理由を出して止める。start も同じ形の Codex のペインを
      起動でき、Codex に足す引数は `[launch]` の `codex_organizer_flags`・`codex_worker_flags`（claude のフラグと混ぜない）。
    - Organizer は `--pane <ペイン id>` か `--worker <番号>` で、同じ tmux セッションの Worker のペインを再起動できる
      （ユーザの決定、2026-09-28）。Worker が guard や auto mode の分類器に止められて自分では打てないときのためで、
      Worker のセッションに許可や設定を足させない。相手の役割・フラグ・置き場はそのプロセスの /proc から、claude の会話の
      id は `~/.claude/sessions/<pid>.json` から引く。記録には誰が打ったか（`by_pane`・`by_role`・`by_session`）を足し、
      再起動した Worker の `--status` と SessionStart の知らせが「organizer のペインから」と出す。止める条件と引き方は
      [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
    - 再起動の前に、`TMUX` のソケットの先が自分を起動した tmux サーバであることと、見つけたエージェントが `TMUX_PANE` のペインのシェルの下に居ることを確認し、
      違えば何もせずに止める。ペイン id は tmux のサーバごとにしか一意でなく、ソケットのパスだけが
      別のサーバに入れ替わると、`respawn-pane -k` が別のリポジトリのエージェントを終わらせるため。`restart` の全経路（自分のペイン・`--pane`・`--worker`・`--closed`）で、
      Claude と Codex の両方に同じ確認を行う。止める理由には両方のサーバの pid とソケットのパスを書く。サーバの pid を読めないとき（sandbox など）は、
      サーバの確認を通し、ペインの中の確認に任せる。`--status` と SessionStart の知らせも同じ 2 つを確認する。判定は `crates/agents-harness/src/tmux_server.rs` の `check_server` と
      `crates/agents-harness/src/own_agent.rs` の `check_in_pane` に閉じる（→ [docs/decisions/restart.md / restart は TMUX のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する](./decisions/restart.md#restart-は-tmux-のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する)）。
    - 同じ食い違いは、restart が止める前にも、点検の T16（注つきの pass。fail にしない）・SessionStart の知らせ・`harness start` が知らせる（ユーザの決定「点検で知らせる」、2026-10-27）。`start` は知らせて続ける
      （止めると、サーバのプロセスが居てソケットが消えた状態から start で復旧できなくなる）。知らせの文に SIGUSR1 を勧める操作は書かない（別のリポジトリのサーバに、
      今の既定のソケットを奪い返させるため）。「Organizer に頼む」の 1 文は `AGENT_ROLE=worker` のときだけ付ける
      （→ [docs/decisions/restart.md / tmux のサーバの食い違いは点検と SessionStart と start が知らせる](./decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる)）。
    - Organizer は Issue を閉じたら、担当していた Worker のペインを `--worker <番号> --closed`（`--pane <ペイン id>` でも
      よい）で再起動する（ユーザの決定、2026-10-04）。前のタスクの会話を次のタスクに持ち込まないため。設定の
      `[harness]` の `worker_on_close` が `auto`（既定）なら、セッションの CLI が導入済みより遅れていれば `--new` と同じく再起動し、遅れていなければ `/clear` を送り、`clear` ならいつも `/clear` を送り、`restart` ならいつも `--new` と同じく再起動（フラグは `[launch]` から組む。上の `--new` と `--closed` の項）、`none` なら
      何もしない（既定値はコードが正本。前のキー `restart_worker_on_close` は、`worker_on_close` が書かれていないときだけ読む。
      → [docs/decisions/restart.md / 担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る](./decisions/restart.md#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る)）。
      - 設定を読んで分岐するのは restart で、Organizer は設定によらず同じコマンドを打つ。分岐を役割文に書くと、
        Organizer の読み違えを止める検査を作れないため。
      - `none` のときも、指したペインが無ければ止める。tmux の display-message は、`-t` のペインが無くても 0 で
        終わるので（tmux 3.4 で実測）、返ってきたペイン id が指したものと同じかで在否を見る。
      - 読む設定・止める条件・再起動した後の Worker の名前は
        [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
  - workers — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `workers` の行の上のコメント。Organizer が Worker のペインを、設定の `[launch]` の
    `min_workers`・`max_workers` の範囲で足し引きする。実装は `crates/agents-harness/src/workers/`。設計・測った条件・却下した案は
    [docs/decisions/restart.md / Worker の数は設定の最小と最大の範囲で harness workers が足し引きする](./decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする)。
  - guard-cases — 使い方・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `guard-cases` の行の上のコメント。派生リポジトリ固有の guard の判定表
    （`.config/agent-harness-cases.toml`。輸出元のリポジトリの seed）を、その clone で回す（Organizer の判断、2026-09-27。形は
    [Rust の実行ファイルの形](#rust-の実行ファイルの形)の決定）。ハーネスの判定表（`crates/agents-harness/tests/hook_guard.rs`）は
    派生リポジトリへ届かないので、派生リポジトリ固有の行を回す口を下位コマンドとして持つ。
    - 実装（`crates/agents-harness/src/agents/guard_cases.rs`）は、そのファイルの 3 つの表（`[[config]]`・`[[codex]]`・
      `[[owner]]`）だけを回す。guard はこの道具を起動した実行ファイルの `hook guard` で起動し、その clone の設定で判定させる。
      回る条件・終了コード・1 行目の形はハーネスの判定表に合わせる。
    - ハーネスの判定表の共通の行は、派生の clone では回さない。正しさはこのリポジトリの検査が持つ
      （[ハーネスの文書の届け方](#ハーネスの文書の届け方)）。共通の行は既定の設定を前提にしているので、設定を
      変えた派生リポジトリでは正しく動いていても落ちる。汎用の規則が bootstrap を通して効いているかは doctor の
      C05 が見る。
    - 派生リポジトリの `[git.pre_commit] steps` の既定値は変えない（空のまま）。commit 前に回すかは、
      派生リポジトリが steps に並べて決める。
    - doctor の C07 は、固定したバージョンの guard-cases を起動し、終了コードと 1 行目の件数から判定を組む。
      このファイルが無い clone は、理由つきの unknown にする。
- 消えるもの。
  - update — 写す元の checkout を渡して写す形そのものが終わった。seed の 3 方向マージは
    template が引き継いだ。
  - harness-only（写しの形の「ハーネスの持ち物だけの clone」の検査）— 実行ファイルを入れて init しただけの clone で check と
    doctor が通るかを見る形に置き換え、開発用の下位コマンドにした（名前は harness-only を引き継いだ。
    Organizer の判断、2026-09-27）。この clone の実行ファイルを、一時ディレクトリに閉じた mise の固定したバージョンの
    置き場に置き、その実行ファイルで空の git の clone に init し、届けたものを commit してから、その clone の bootstrap から
    `check hook` と `doctor` を回す。`check --harness` の計画に入れて commit 前にも
    回す。mise が無いマシンでは 1 行出して 0 で抜ける。
- 開発用に移すもの — doctor-cases・check-derived・上の harness-only の後継・check の `--harness`。後から足したものは
  release-check・release-assets・template-ledger（テンプレートの seed の台帳を作り、確認する）・
  translations（届ける文書の訳と原文の節の対応表を書き、確認する）。
  どれもこのリポジトリの tests/ を使う。check-derived は、空の git の clone にこの clone の
  実行ファイルで init して同梱した seed を当てた clone を組む。bun とネットワークが
  要るので `check --harness` の計画には入れず、手元で ja と en の 2 回実行する（[docs/development.md / 開発用の環境と自己検査](./development.md#開発用の環境と自己検査)）。一覧は 1 つに保ち（起動するコマンドは 1 つ
  という決まりを崩さない）、ハーネスのリポジトリの clone でなければ「このリポジトリでだけ回す」と出して
  終わる。見分けは crates/agents-harness/Cargo.toml の `[package] name` で行い、
  package の置き場からは探さない。
- check の hook モード — 派生リポジトリなら pre-commit、ハーネスのリポジトリなら `--harness` を選ぶ。
  派生リポジトリかどうかは、バージョンの固定ファイル（.agents/harness/harness-pin.toml）の有無で見分ける。
  バージョンの固定ファイルで見分けないと、派生リポジトリの commit で、git の hook がその clone に無い判定表を回して落ちる。

# hook の配線

配線の command は、どれも bootstrap をパスで呼ぶ（`"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap" hook <名前>`・
Codex は `"$(git rev-parse --show-toplevel)/.agents/harness/bin/bootstrap" hook guard agent=codex`・git の hook は
`exec "$(dirname "$0")/../bin/bootstrap" check hook`）。形と実測は [mise による配布と bootstrap](#mise-による配布と-bootstrap)の
「hook の配線」と「人とセッションの呼び方」にある。この節には、配線で混ぜるキー・読めない配線を止める工程・guard を
起動できないときに止めること・このリポジトリ自身の配線の決定を置く。

- 決定 — hook の本体は全部 package の中に置き、配線はどれも bootstrap だけを名指す。クラウドの初期化も
  `hook session-start-remote` で起動する（本体は `crates/agents-harness/src/hooks/session_start_remote.rs`）。
- 決定 — `.claude/settings.json` のうちハーネスが持つキーは hooks と env で、項目単位で混ぜる。ハーネスの項目は、
  command が bootstrap か前のバージョンの bootstrap のパス（下の bootstrap の名前の決定）を指すもの。
- 決定 — bootstrap の名前を `bootstrap` にする（`.agents/harness/bin/bootstrap`。ハーネスのリポジトリでは
  `src/agents_harness/bin/bootstrap`。Organizer の判断、2026-10-04。ユーザに確認済み）。前の名前 `harness` は CLI の
  名前（mise で入る実行ファイル）と同じで紛らわしかった（輸出元のリポジトリでのユーザの起票）。`harness` で始まる名前は、
  前のパスの文字列が新しいパスの接頭辞になり、前のパスの残りを部分一致で見分けられないので候補から外した。
  - 移行は 2 つのマイナーバージョンに分ける。改名のバージョンでは、前のパス（`.agents/harness/bin/harness`）に新しいパスへ exec するだけの
    転送の sh を届け、前のパスで呼ぶ許可の規則 12 個も配線に残す。hook の配線・git の hook・npm の scripts の断片は新しい
    パスだけを呼ぶ（二重に起動しない）。派生リポジトリの package.json・CI・README が前のパスを呼んでいても、セッションの頭の
    自動のバージョンアップが改名のバージョンを当てた直後の commit 前の検査が落ちないようにするため。次のマイナーバージョンで転送の sh を外し、前のパスの
    12 個を名指しで取り下げる（下の permissions.allow の決定の例外）。
  - 前のパスの hook の項目は、sync がハーネスの項目として入れ替える（前の bootstrap のパスの一覧。Rust の githooks の
    `PREVIOUS_ENTRIES`）。見分けないと、前のパスの項目が派生リポジトリの項目として残り、新しい項目と並んで二重に起きる。
  - bootstrap を起動しているかは全体のパスで見る。`.git/hooks/pre-commit` がハーネス自身のものかの目印（githooks の
    `ENTRY_MARKS`。前のバージョンの pre-commit を写したものも自身のものと見なすため、前のパスの目印 `PREVIOUS_ENTRY_MARKS` も持つ）と、
    点検の C04 が配線の command を bootstrap の呼び出しと見なす条件がこれに当たる。末尾（`bin/harness`）で見ると、ユーザ
    自身の hook に当たって core.hooksPath を書き、その hook を動かなくしうる。
  - 転送の sh が在る間は、固定したバージョンを起動できないときの guard も、前のパスで打った導入のコマンドを通す（bootstrap の
    `forms`）。前のパスで呼ぶ許可の規則と、ふるまいをそろえるため。転送の sh と一緒に外す。
  - 完了（Organizer の判断、2026-10-04）— v1.2.0 は転送の sh の取り外しを含まずに出たので、転送の sh と前のパスの規則 12 個は
    v1.1.0 と v1.2.0 の 2 バージョンに在り、v1.3.0 で外した。前のパスのファイルは、バージョンの固定ファイルの delivered の記録から sync が
    「前に届けて、このバージョンでは届けないもの」として消す（新しい仕組みは足していない）。v1.1.0 より前の clone から直接バージョンアップするときは、
    前の名前の bootstrap 本体が同じ経路で消え、前のパスの hook の項目は `PREVIOUS_ENTRIES` で入れ替わる。`.git/hooks/` に写した
    前のバージョンの pre-commit を自身のものと見なす `PREVIOUS_ENTRY_MARKS` も残した。外したのは、点検の C12 が前のパスを起動する hook を
    検査を起動するものと数える扱いと、bootstrap の `forms` の前のパスの 3 形。
  - 前のパスを名指す許可の規則のうち、配線に無い形（手で足したもの）は sync が取り下げない（名指しは完全一致）。点検の
    C04-claude が evidence の `previousPathAllow` に並べて消すよう出し、欄は落とさない（Organizer の判断、2026-10-04）。
    派生リポジトリの持ち物で、点検は派生リポジトリの CI でも回るため。照合は `Bash(` の直後（`./` を除く）が前のパスで、その
    後が空白・`:`・`)` のどれかの形に限る。前のパスに拡張子が続く別のファイルの規則（以前の名前など）には当てない。
- 決定 — autoMemoryEnabled と permissions.deny も、ハーネスの配線（src/agents_harness/wiring/claude-settings.json）に
  入れて sync が混ぜる（Organizer の判断、2026-09-27）。配線が hooks と env しか持たなかった間は、init と
  sync をした派生リポジトリにこの 2 つが届かなかった。autoMemoryEnabled は guard のメモリの規則が名指す値で、
  ハーネスの持ち物に当たる。permissions.deny は輸出元のリポジトリが配る方針（`.env` 系の Read を止める）で、ハーネスの
  コードは読まない。混ぜ方は [派生リポジトリが持つもの](#派生リポジトリが持つもの)に書く。
  - 却下した案 — permissions.deny を template bootstrap の seed にする案。同じファイルに、seed のファイル単位の
    3 方向マージと sync のキー単位の混ぜ方が重なり、hooks と env をどちらが書くかが 2 通りになる。
- 決定 — 下位コマンドを通す permissions.allow も配線に入れ、sync が deny と同じく和集合で混ぜる（ユーザの
  決定、2026-09-28。以前の「allow は届けず、リポジトリの持ち主が手で足す」を改める）。派生リポジトリの
  Worker が Claude Code の auto mode の分類器に止められ、`install` や `sync --to` を打てずにバージョンアップのたびに
  停止した（輸出元のリポジトリの実測、2026-09-27〜28）ことの再発防止。一度届けた規則は後のバージョンで取り下げられない
  （和集合は派生リポジトリの規則と見分けない）が、ユーザはそれを承知で決めた。
  - 規則の形は `Bash(agents-harness <下位コマンド>:*)` と、bootstrap をパスで呼ぶ形の
    `Bash(.agents/harness/bin/harness <下位コマンド>:*)`。コマンドの文字列の前方一致なので、bootstrap を絶対パスで
    打った形には当たらない。bootstrap はリポジトリのルートからの相対の形で打つ。このリポジトリの規則は
    `Bash(agents-harness <下位コマンド>:*)` と、bootstrap のパスをこのリポジトリの置き場にした
    `Bash(src/agents_harness/bin/harness <下位コマンド>:*)`。
  - 載せるもの — 止められた操作とバージョンアップの install・sync・version・restart と、Worker の足し引きの workers（`list` を含め、下位コマンド全体で 1 つの規則。ユーザの決定、2026-10-31）と、読むだけの点検と検査の doctor・
    docs・markup・claims・drift・lint・ts-syntax（Organizer の判断、2026-09-28）。install と sync が入れる package の
    取得元は、道具の名前で守る（[mise による配布と bootstrap](#mise-による配布と-bootstrap)の「取得元の制限」）。install は
    テンプレートの seed も当てるが、フラグを持たず、記録の無い clone と CI の中とクラウドのセッションでは当てない（確認なしに通るので、seed を全部置く 1 回目と
    上書きは template を人が打つ形に残す。[CLI の下位コマンド](#cli-の下位コマンド)の install の項）。
  - 載せないもの — check と guard-cases（リポジトリの設定が名指すコマンドやコードを走らせるので、エージェントが
    設定に任意のコマンドを書いて確認なしに走らせられる。restart が `[launch]` を読み直さないのと同じ理由）・
    hook（配線からホストが起動するもので Bash からは要らない）・start・init・template・git-hooks（人が打つか
    広く書くもの）・ハーネスのリポジトリでだけ動くもの。git の操作の許可は載せない（分類器が止めた `git status`
    なども対象外）。
  - 例外 — 名指しで取り下げる規則（Rust の delivery の `RETIRED_ALLOW`）。`agents-harness <下位コマンド>` の形の前の名前の 11 個と、
    bootstrap の改名の前のパスの 12 個（`Bash(.agents/harness/bin/harness <下位コマンド>:*)`。v1.1.0 と v1.2.0 は配線に
    残し、転送の sh を外した v1.3.0 で取り下げた）。どちらも、ハーネスが届けなくなったものを規則が指し続けると、後から
    そこに別のものが置かれたときに確認なしに通るため（bootstrap の改名は Organizer の判断、2026-10-04。ユーザに確認済み）。
    - 未実測 — 動いているセッションが、sync による `.claude/settings.json` の書き換えの後に hook の配線を読み直すかは測って
      いない（Organizer の判断、2026-10-04）。v1.1.0 から hook の配線は今のパスだけを起動するので、転送の sh を外して影響を
      受けるのは、hook の配線を前のパスのまま持つセッション（v1.0.x の clone で始まり、同じセッションの中でバージョンアップしたもの）だけで
      ある。転送の sh を残した v1.1.0 と v1.2.0 の間に、自動のバージョンアップが出す再起動（restart --resume）を経ているため、測らずに
      外した。
- 決定 — 配線の JSON が読めない状態を commit の前に止める（Organizer の判断、2026-09-28）。commit 前の runner
  （`crates/agents-harness/src/checks/wiring.rs`）が自分で持つ工程で、commit に入る配線（派生リポジトリでは `.claude/settings.json` と
  `.agents/hooks.json`、このリポジトリでは加えて src/agents_harness/wiring/ の 2 本）が JSON のオブジェクトとして読めるかを
  見る。`[git.pre_commit] steps` が空でも回り、`enabled = false` の clone では回さない。形と理由は
  [検査の考え方 / commit 前の検査は言語を知らない](../src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない)。
  - 起きたこと — 輸出元のリポジトリで、ユーザが permissions.allow に行を足した commit（11fc474）が、直前の行の末尾の
    カンマ抜けで JSON として読めなくなった。直す（28f7d73）まで、Claude Code はプロジェクトの設定を読まず、guard が
    `git add -A` を通した（輸出元のリポジトリの Organizer の実測、2026-09-28。輸出元のリポジトリの ADR 0002）。sync は混ぜる先が
    読めなければ止まり、点検の C11 も fail にするが、どちらも commit の前には走らない。
  - 実測（codex-cli 0.157.1・Linux（WSL2）、2026-09-28。モデルを呼ばない app-server の hooks/list で、プロジェクトと
    して信頼した仮の clone を測った。hook の信頼は与えていない）— `.agents/hooks.json` の中身をカンマ抜けにすると（Codex は
    `.codex/hooks.json` の symlink 越しに読む）、hook が 0 本になり、warnings に配線を解析できなかった旨がファイル・行・列
    つきで 1 行出た（errors は空）。同じ形の読める配線では、PreToolUse の hook が 1 本出た。hook が一覧に出ないので、
    Codex でも読めない間は guard が起きない（対話の Codex では測っていない）。
  - 却下した案 — lint が拡張子 .json のファイルを読む案。lint はハーネスの自己検査（`check --harness`）の工程で回り、
    派生リポジトリの commit の前には回らない。拡張子から外の道具を決める仕組みで、道具が無ければ黙って通す決まりとも
    合わない。git の hook（src/agents_harness/githooks/pre-commit）の shell に書く案は、hook を入れる道具（provider）が
    起動する check と、手で打つ check に届かず、判定が 2 か所に分かれる。
- 決定 — guard を起動できないとき（mise が無い・固定したバージョンを入れられない）は止める（ユーザの判断、
  2026-09-26）。bootstrap が PreToolUse に deny を返し、理由に導入のコマンドを出す。通すのは 2 つだけ。
  - 導入のコマンド — bootstrap が deny の理由に出したものと同じ形の、bootstrap の `install` を起動する Bash のコマンド。
  - 先頭に `AGENT_GUARD_OK=1` を付けた Bash のコマンド（唯一の抜け道と同じ印。人に確認して許可が出たときだけ使う）。
    この deny は [hook は止める側と止めない側に分ける / 唯一の抜け道](../src/agents_harness/docs/hooks.md#唯一の抜け道)に
    例外として書いてある。
  - それ以外は、Bash も、guard の配線が受ける Write と Edit も止まる。止めない hook は 1 行出して通す。
- 理由 — 方針「設定を消せば規則が緩む形にしない」と同じ側に倒す（→
  [設定を埋める / 設定は 1 ファイル](../src/agents_harness/docs/configuration.md#設定は-1-ファイル)）。設定が無い・壊れている
  ときも guard は既定値で動き続け、汎用の規則は効いている。起動できないときに通す形にすると、固定したバージョンを
  消すか壊すだけで止める規則が 1 つも当たらなくなり、同じ方針が崩れる。
- 代償 — 止める権限を 1 か所に閉じる形と食い違う（→
  [hook は止める側と止めない側に分ける / 止める権限は 1 か所に閉じる](../src/agents_harness/docs/hooks.md#止める権限は-1-か所に閉じる)）。
  bootstrap が「導入のコマンドなら通す」「起動できなければ止める」という判定を持ち、guard の外に止める判定が
  もう 1 つできる。bootstrap の判定は起動できるかどうかと導入のコマンドの形だけに限り、guard の規則を bootstrap に
  写さない。bootstrap の判定表（`crates/agents-harness/tests/bootstrap.rs`）は、止める例（導入のコマンドに別のコマンドをつないだ形を
  含む）と通す例を対で持つ。
- 代償 — 導入できないマシンでは、人が `AGENT_GUARD_OK=1` で通すまでエージェントが何もできない。SessionStart
  で導入まで済ませるので、そうなるのは導入に失敗したときと SessionStart を通らない起動方法のときに
  限られる。クラウドや CI で Release を取れない場合は、この状態が続く。
- 実測 — Claude Code は、動いているセッションの途中でも `.claude/settings.json` の hooks を読み直す
  （輸出元のリポジトリの Organizer の実測、2026-09-27。Claude Code のバージョンはそのセッションのもの。動いていたセッションで
  輸出元のリポジトリを `git pull --ff-only` した直後の PreToolUse で、新しい配線の `hook guard` が起きた）。そのため、
  配線が変わる commit を pull した clone で動いているセッションは、SessionStart を通らないまま新しい配線で動き、
  固定したバージョンが入るまで guard に止められうる（上の代償の「SessionStart を通らない起動方法」に当たる）。
  - このとき guard の deny は導入のコマンドを案内するが、通すのは語が完全に一致する単独のコマンドだけで、
    案内どおりのコマンドにパイプや cd をつないだ形は止まる（実測でもそう打たれて止まった）。deny の
    文面と SessionStart の案内には、単独で打つこと（前後に cd・&&・;・パイプ・リダイレクト・環境変数の前置きを
    付けない）を添える（[docs/decisions/guard.md / deny の文面は導入のコマンドを単独で打つよう案内する](./decisions/guard.md#deny-の文面は導入のコマンドを単独で打つよう案内する)）。
- 決定 — 新しい clone の core.hooksPath を向ける SessionStart の hook は `session-start-tools` にする（Organizer の
  判断、2026-10-04。v1.2.0 から）。v1.1.0 までは `session-start` が向けていた。
  - 起きたこと — 固定したバージョンの導入が要る新しい clone の最初のセッションで、core.hooksPath が向かず、2 回目の
    セッションで向いた（ロードマップの記録、2026-10-01）。`session-start` は bootstrap が導入を終えてから起きるが、導入が
    配線の timeout を超えると打ち切られ、何も出さずに終わる。mise が無いマシンでは、bootstrap が mise を入れるのは CLI と
    `session-start-tools` だけなので、`session-start` は起きない。
  - 形 — `session-start-tools` の最初、自動のバージョンアップより前で向ける。判定は今までどおり
    crates/agents-harness/src/githooks.rs の 1 か所。`session-start-tools` は timeout が導入を待てる長さで、bootstrap が
    mise と固定したバージョンを入れてから起きる。自動のバージョンアップの sync も core.hooksPath を向けるが、先に向けてあれば判定が
    Set になり、二度は書かない。自動のバージョンアップの commit が向けた後の hook（commit 前の検査）を通す順は、前と変わらない。
    `session-start` からは外し、向けるのは 1 本だけにする。2 本に置くと、固定したバージョンが入っているセッションで 2 本が
    ほぼ同時に git config を起動し、`.git/config.lock` で片方が落ちるか、知らせが 2 行になる。配線は変えない。
  - 残るもの — 導入が `session-start` の timeout を超える最初のセッションでは、`session-start` の知らせ（他のセッションの
    数・作業ツリーの汚れ・restart の名乗り・tmux のサーバの食い違い）は出ない。curl もネットワークも無いマシンでは、どの hook も harness を起動できず、
    今までどおり向かない（そのセッションの途中で導入が通ったときは、`install` が向ける。下の、セッションの途中で導入が通った clone の決定）。
  - 却下した案 — `session-start` の timeout を `session-start-tools` と同じ長さにする案。mise が無いマシンを直さず、配線が
    変わる。bootstrap の中で git config を書く案は、判定を sh に写すことになる。
  - 実測（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）— overlay（`docs/decisions/devtools.md#判定表と開発用の道具はユーザの-mise-の-state-に書かない`）の中で、輸出元のリポジトリの
    b40249f（固定 v1.0.3）の新しい clone を作り、固定したバージョンの置き場を overlay の中で消した。PATH の先頭に、
    `mise install` のときだけ 20 秒待ってから置き場に実行ファイルを置く包みを置き、配線の SessionStart の 3 本を配線の
    timeout で並行に起動した。この変更の build を置くと、`session-start` は 15 秒で打ち切られ（終了コード 124）、
    `session-start-tools` が 20.3 秒で core.hooksPath を向けて知らせた。v1.1.0 の Release の実行ファイルを置くと、同じ
    条件で向かなかった。待たせない形では、この変更の build の `session-start-tools` が 0.4 秒で向けた。判定表は
    crates/agents-harness/tests/bootstrap.rs（導入を待たせた形）と crates/agents-harness/tests/hook_advisory.rs。
- 決定 — セッションの途中で導入が通った clone では、bootstrap の `install` を harness の `install` に渡し、`install` が
  core.hooksPath を向ける（Organizer の判断、2026-10-04。v1.2.0 から）。
  - 起きたこと — セッションの頭で harness を起動できない（mise も curl も無い・ネットワークが無い・資格情報が無い）と、
    `session-start-tools` は 1 行出して 0 で終わり、core.hooksPath は向かない。guard は導入のコマンド（bootstrap の
    `install`）だけを通す。その後、ユーザが mise を入れるなどして `install` が通ると、bootstrap は harness を起動せずに
    0 で終わっていた。以後 guard は通るのに core.hooksPath を誰も向けず、そのセッションの commit は commit 前の検査を
    通らなかった（次のセッションの `session-start-tools` で向く）。mise も curl も無いマシンの `install` そのものは、理由と
    導入のコマンドを出して 1 で終わる（下の実測。0 で終わるのは harness を起動できるときだけ）。
  - 形 — bootstrap は `install` もほかの下位コマンドと同じく harness へ渡す。harness の `install` は、入っていることを
    確認した後で、`session-start-tools` と同じ判定（crates/agents-harness/src/githooks.rs の `ensure`）で向け、向けたら
    1 行出す。向けないときは黙る（理由と手順は C12 が出す）。ハーネスのリポジトリの `install` は導入せず、向けもしない
    （止まったときに guard が通すのは cargo build で、`install` はこの経路に乗らない。のちに、ハーネスのリポジトリでも
    `install` が向ける形に改めた。下の決定）。bootstrap は届けるファイルなので、
    ふるまいの変更としてバージョンはマイナーにする。
  - 却下した案 — bootstrap の sh で git config を書く案（判定を sh に写すことになる）。bootstrap が `git-hooks` を
    起動してから 0 で終わる案（sh が下位コマンドの組み合わせを持つことになり、行数の上限にも近い）。
  - 判定表 — crates/agents-harness/tests/bootstrap.rs。mise も curl も無い PATH で `install` が 1 で止まり、mise を足した
    後の `install` で core.hooksPath が向く対（前の形では向かない）と、ハーネスのリポジトリの `install` が向けない例（のちに
    向ける例と向けない例の対に改めた）。
  - 実測（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）— overlay の中で、輸出元のリポジトリの
    561adee（固定 v1.1.0）の新しい clone を作り、固定したバージョンの置き場を overlay の中で消した。前半は HOME を空の
    ディレクトリにし、PATH を mise も curl も無い道具だけの置き場にした。`session-start-tools` は 1 行出して 0、guard は
    `git status` を deny にして導入のコマンドを通し、`install` は理由と導入のコマンドを出して 1 で終わり、core.hooksPath
    は付かなかった。後半は PATH に mise を足し、`mise install` のときだけこの変更の build を置き場に置く包みを先頭に
    置いた。この変更の bootstrap では `install` が 0.16 秒で 0 で終わり、置き場の 1 行と core.hooksPath を向けた 1 行を
    出し、core.hooksPath は `.agents/harness/githooks` になった。輸出元のリポジトリが届けたままの前の bootstrap では、同じ
    条件の `install` は何も出さずに 0 で終わり、core.hooksPath は付かなかった。
- 決定 — ハーネスのリポジトリでも、build が無く止まったときの導入のコマンドを bootstrap の `install` にし、`install` が
  core.hooksPath を向ける（Organizer の判断、2026-10-04。v1.3.0 の見込み）。
  - 起きたこと — 新しい clone の最初のセッションで build できない（mise が無い・cargo build が失敗する）と、
    `session-start-tools` は 1 行出して 0 で終わり、core.hooksPath は向かない。その後セッションの途中で
    `mise exec -- cargo build` が通っても、向ける処理（`session-start-tools` の最初と `install`）はそのセッションでは走らず、
    ハーネスのリポジトリの `install` は向けもしなかった（上の、セッションの途中で導入が通った clone の決定の残課題）。doctor は C12 を fail にするが、git の hook が無いので
    そのセッションの commit は自己検査を通らずに成立する。
  - 形 — bootstrap の開発用の分岐の直し方（build が失敗したときと、起動できないときの CLI・guard の deny・ほかの hook の文面）を
    `src/agents_harness/bin/bootstrap install`（clone のルートからの絶対パス）にし、guard が通す形に、そのルート相対・`./` 付き・
    絶対パスの 3 形を足す。文書が案内する `mise exec -- cargo build` と `cargo build` は残す。bootstrap は CLI の呼び出し
    （`install` を含む）で、実行ファイルが無いか古ければ先に build するので、`install` を 1 回打てば build と向ける操作が両方
    済む。harness の `install` は、ハーネスのリポジトリでは導入とテンプレートを今と同じく行わず、`githooks::ensure` だけを
    呼ぶ（上の決定の派生リポジトリの形と同じ経路で、判定は crates/agents-harness/src/githooks.rs の 1 か所のまま）。
    `permissions.allow` には `src/agents_harness/bin/bootstrap install` の規則が既にあり、足さない。手で
    `mise exec -- cargo build` を打った場合はこの経路に乗らないので、doctor の C12 の案内が受け皿になる。C12 の案内は、
    ハーネスのリポジトリの形でも派生リポジトリの形でも、名前だけの harness ではなくその clone の bootstrap のパス
    （`githooks::entry`）で組む（同じ関数の Skip の枝の `steps_for` にそろえる。ハーネスのリポジトリでは、名前だけの harness は
    この clone の build ではなくユーザの端末に入れたバージョンを起動する）。bootstrap の文面が変わるので、バージョンはマイナーにする。
  - 却下した案 — bootstrap の sh が自分の build の直後に向ける案。bootstrap を通る build（CLI と `session-start-tools`）しか
    拾えず、guard と文書が案内する手打ちの cargo build を拾えない。また判定を sh に写すか、`git-hooks` の出力を sh で振り分ける
    ことになり、判定が 2 か所になる。
  - 判定表 — crates/agents-harness/tests/bootstrap.rs。実行ファイルの無いハーネスのリポジトリの形の clone で、bootstrap の
    `install` が build してから core.hooksPath を向ける例と、`.git/hooks` にほかの hook が在る clone で向けない例（外すと同じ clone で
    向く）の対。止まったときに guard が導入のコマンドの 3 形と cargo build の 2 形を通し、後ろに別のコマンドを続けた形は止める
    組。C12 の案内の値は crates/agents-harness/tests/doctor.rs が両方の形で見る。
  - 実測（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）— origin/main の deffd0b の新しい clone を作った。
    HOME を空のディレクトリにし、PATH を /usr/bin と /bin だけにして `session-start-tools` を起動すると、build できない旨と
    直し方を出して 0 で終わり、core.hooksPath は付かなかった。前の形では、その後に `mise exec -- cargo build` が通っても
    core.hooksPath は付かず、`install` は導入しない旨の 1 行だけを出して 0 で終わり、doctor は fail 1（C12）だった。この変更を
    当てた同じ clone では、mise の無い環境の guard が `git status` と `src/agents_harness/bin/bootstrap install && git add -A` を
    deny にし、導入のコマンドの 3 形と cargo build の 2 形を通した。実行ファイルを消してから mise の在る環境で
    `src/agents_harness/bin/bootstrap install` を打つと、build してから core.hooksPath を `src/agents_harness/githooks` に向けて
    1.5 秒で 0 で終わり（依存の build は target に残した状態）、doctor は fail 0 になった。2 回目の `install` は build も向け直しも
    しなかった。
- このリポジトリ自身の配線 — 決定 3 のとおりソースを直接指す。形はホストが symlink と command 越しに読む形の実測（Claude Code 2.1.283・
  codex-cli 0.157.0、2026-09-26。条件と結果は
  [同梱物の置き場 / ホストごとの入口](../src/agents_harness/docs/layout.md#ホストごとの入口)）に合わせて決める。
  - 決定 — skill の実体は package の中（src/agents_harness/skills/）に置き、`.claude/skills` と
    `.agents/skills` をそこへの symlink にする。どちらのホストもルート直下の置き場を自分では読まないので、入口の
    symlink は省けない。2 本とも実測で読まれた。Codex は `.agents/skills` を直接読むので、`.codex/skills` は要らない
    （下の `.codex` の決定の実測）。
  - 決定（Organizer の判断、2026-09-27）— `.codex` は実ディレクトリにし、中に `.agents/hooks.json` への symlink の
    `.codex/hooks.json` を 1 本だけ置く。それまでは `.codex` を `.agents` への symlink にしていたが、その形では
    Codex の sandbox が workspace-write（ユーザの Codex の設定の既定）のとき、道具のコマンドが 1 つも走らなかった。
    - 実測（codex-cli 0.157.1・Linux（WSL2）、2026-09-27。モデルを呼ばない手順だけで測った）— 条件と結果は
      [同梱物の置き場 / ホストごとの入口](../src/agents_harness/docs/layout.md#ホストごとの入口)。要点は 3 つ。
      - workspace-write の sandbox（`codex sandbox -P :workspace`）は、書ける根の中の `.codex` と `.agents` を読み取り
        専用にする。そのどちらかが symlink だと「cannot enforce sandbox read-only path … because it crosses writable
        symlink …」で組めない（出どころは Codex の linux-sandbox/src/bwrap.rs）。手元の codex-cli 0.140.0 から 0.157.1
        までの 12 バージョンが同じだった。
      - 実ディレクトリの `.codex` は、中身が symlink でも組める。
      - Codex が hook の配線として読むのは `.codex/hooks.json` だけで（app-server の hooks/list）、`.agents/hooks.json` は
        直接読まない。key と中身のハッシュは symlink の `.codex` のときと同じなので、与えた信頼はそのまま当たる。
    - 変えないもの — Codex の配線の実体は今までどおり `.agents/hooks.json`（届けるファイル）。変わるのは `.codex` の形だけ。
    - 却下した案 — `.codex/hooks.json` を実ファイルとして届け、`.agents/hooks.json` を届けるのをやめる案。symlink が
      1 本減るが、Codex の配線の置き場を変えることになり、直す範囲が広い。今のまま sandbox の種類を文書で縛る案は、
      Codex の既定の sandbox で guard も道具も走らないので採らない。
  - 決定 — Claude の hook は `.claude/settings.json` の command から package の中の bootstrap
    （src/agents_harness/bin/bootstrap）に `hook <名前>` を付けて
    起動し、bootstrap は cargo が build した harness（target/debug/harness）を起動する。`.claude/hooks` の symlink は置かない（Claude Code は読まず、
    hook は command のパスから起動される）。
  - 決定 — Codex の hook の配線は `.agents/hooks.json`（`.codex/hooks.json` の symlink 越しに読まれる）に置き、
    command は Claude と同じく bin/ の bootstrap を起動する。
  - 実測（Claude Code 2.1.283・codex-cli 0.157.0、2026-09-26。この配線を持つ新しい clone で
    `uv sync --python /usr/bin/python3` の後に測った）— Claude は、プロジェクトの設定（`--setting-sources project`）
    から読んだ当時の入口の command で、SessionStart の 3 本・UserPromptSubmit・PreToolUse の guard（`git add -A` を
    deny）・Stop が起き、skill は 5 本が一覧に出た。観察の仕方は [docs/decisions/hooks.md / ホストは symlink と command 越しにソースを読む（実測）](./decisions/hooks.md#ホストは-symlink-と-command-越しにソースを読む実測) の実測と同じ（非対話のセッションの `init` の
    行と hook の応答の行）。Codex は、モデルを呼ばない `codex debug prompt-input` で、skill の根が
    skills/ の実パスの 1 つになり、5 本が出た（`.agents/skills` と `.codex/skills` は同じ実体を指す）。
    実体を package の中へ移した後も、同じ観察で hook が全部起き、skill が 5 本出た。Codex の skill の根は
    src/agents_harness/skills の実パスの 1 つになった（2026-09-26、同じバージョン）。
  - 実測（ユーザ、2026-09-27。codex-cli 0.157.0・model gpt-6-astra。agents-harness の main を新しく clone して
    `uv sync --python /usr/bin/python3` した clone で、配線は `.agents/hooks.json` を `.codex` 越しに読む形、command は
    当時の入口の `hook guard agent=codex`）— 対話の `codex` に `git add -A` を頼むと「Blocked by hook」で止まり、理由は
    guard の deny の文面そのままだった。その後、ユーザの Codex の設定（ホームディレクトリの .codex/config.toml）の
    `[hooks.state]` に、この clone の `.codex/hooks.json:pre_tool_use:0:0` のキー（値は trusted_hash と enabled の 2 つ）が
    増えた。
    その前に同じ clone で回した非対話の `codex exec -s workspace-write` では、hook は 1 つも起きず `git add -A` は
    exit 0 で通り、信頼の問い合わせも記録の追加も無かった。
  - 決着 — 信頼を与えた clone では、この配線で guard が起き、deny が Codex に効く。Codex は hook の
    信頼を配線ファイルのパスと内容のハッシュで記録するので、配線の中身が変われば信頼し直すことになる。
    非対話の `exec` は信頼の無い hook を問い合わせずに走らせないので、信頼を与えていない clone で Codex を
    非対話で使うと guard は効かない。信頼を与えた後の `exec` が hook を起動するかは測っていない。

# バージョンの固定と導入

バージョンの固定と導入の今の形（mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の 1 行と、
mise の github の backend での導入）は [mise による配布と bootstrap](#mise-による配布と-bootstrap) にある。
この節には、tag と Release の決まり・ユーザの環境に CLI を入れる手段・バージョンアップした後の確認方法・CI とクラウドの
未決を置く。

- 決定 — バージョンの名前は tag（`v<メジャー>.<マイナー>.<パッチ>`、注釈付き）で、tag が package のバージョンになる。バージョンアップの方法の
  目安（パッチ・マイナー・メジャー）は
  [同梱物の置き場 / ハーネスの持ち物と派生リポジトリの持ち物](../src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物)。
  tag はリリースする commit に打つ（派生リポジトリが受け取るのは tag を打ったバージョンだけのため）。
- 決定 — CLI（`harness`）をユーザの環境に入れる手段の正は、mise の github の backend にする（手順は
  [docs/install.md / ハーネスの CLI を入れる](./install.md#ハーネスの-cli-を入れる)）。入れた CLI で、ハーネスをまだ入れていない
  リポジトリに `harness init` を打つ（[CLI の下位コマンド](#cli-の下位コマンド)の init）。
  - 決まり — tag を打つときは、同じ名前の GitHub Release も作る（`gh release create <tag> --verify-tag`。Organizer が
    作る。ユーザの決定、2026-09-29）。mise の github の backend は、Release の資産を取るため（理由と測定は
    [docs/decisions/release.md / tag ごとに GitHub Release を作り、バージョンなしの導入と mise upgrade を最新へ向ける](./decisions/release.md#tag-ごとに-github-release-を作りバージョンなしの導入と-mise-upgrade-を最新へ向ける)）。
- 決まり — 派生リポジトリでバージョンアップした後（sync の `--to` の後）は、Organizer が Worker 全員の再起動を
  確認する。各 Worker に `harness version` を打たせ、答えが返るかと、固定したバージョンと導入済みの
  バージョンが合っているかを見て、答えない Worker のペインは
  Organizer が肩代わりとして再起動する（ユーザの決定、2026-09-28 →
  [複数エージェントで回す / Organizer と Worker](../src/agents_harness/docs/multi-agent.md#organizer-と-worker)）。
  バージョンアップするたびに再起動するのは、package と役割文が変わるため。輸出元のリポジトリの Worker が、起動し
  直し待ちのまま 3 回のバージョンアップを越えて停止していた。
- CI で取る形 — github の backend（v1.0.0 以降）は Release の資産を GitHub の API で取り、token の無い呼び出しは IP ごとに 1 時間
  60 回までなので、ハーネスを入れる工程の env に job の token を `MISE_GITHUB_TOKEN` として渡す（→
  [docs/decisions/sync.md / CI でハーネスを入れる工程は job の token を渡し、secret を使わない](./decisions/sync.md#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)・
  [設定を埋める / 言語と GitHub と文書](../src/agents_harness/docs/configuration.md#言語と-github-と文書)）。

# 派生リポジトリが持つもの

派生リポジトリのファイルは次のように分かれる。境界の線は「ホスト・git・tmuxp・派生リポジトリ自身の
ファイルが、決まったパスで読むものは写す。実行ファイルに同梱して届くものは写さない」。

- 派生リポジトリの持ち物（ハーネスは書かない）— `.config/agent-harness.toml`・`AGENTS.md`・README・
  `CLAUDE.md`・CI の workflow・`.gitignore`・派生リポジトリが育てる skill
  （fix-issue・doc-maintenance など）・lint と整形の設定・package.json。seed で、正本はハーネスの
  src/agents_harness/template/ に同梱している（輸出元のリポジトリは archive 済み）。
- 届けるファイル（init と sync が書き、派生リポジトリは編集しない）— bootstrap
  （`.agents/harness/bin/bootstrap`）・git の hook
  （`.agents/harness/githooks/pre-commit`）・ハーネスの文書（`.agents/harness/docs/`）・ハーネスの skill（一覧が名指す 3 つ）・役割文
  （`.agents/harness/prompts/`）・Codex の配線（`.agents/hooks.json`）・
  `.config/mise/conf.d/harness-tools.toml`・Node の断片（`.agents/harness/` の下の package.fragment.json）・
  ホストの入口の symlink（`.claude/skills` と、実ディレクトリの `.codex` の中の `.codex/hooks.json`）。
  どれも追跡して commit する。一覧の正本は package の中の `src/agents_harness/harness-delivery.toml`
  （[docs/decisions/delivery.md / 届けるファイルの一覧は package の中の 1 つのデータを正本にし、sync が派生の clone に一致させる](./decisions/delivery.md#届けるファイルの一覧は-package-の中の-1-つのデータを正本にしsync-が派生の-clone-に一致させる)）で、package の中の実体と派生
  リポジトリの clone のパス、実行権限を 1 か所で持つ。
  - 必ず含む種類（Organizer の判断、2026-09-27）— 上に挙げた種類は、一覧とは別に
    `crates/agents-harness/src/delivery/required.rs` が宣言する。一覧を正本にして一覧を守ると、一覧から外したものは
    「届けるものが減った」としか映らず、init した clone の check と doctor が落ちないまま役割文や git の hook が
    無くなった（harness-only の実測）。宣言の根拠は一覧ではなく、決まったパスで読まれるもの（bootstrap・Codex の配線・
    道具の宣言・Node の断片）、package の中の置き場の中身（文書・役割文・git の hook は中のファイルが全部届くこと）、
    名指し（skill の 3 つ・ホストの入口の symlink・混ぜる配線のキー。リストのキーは、配線のハーネスの項目が
    全部在ること）。種類を変えるときは、宣言・一覧・
    この節を一緒に直す。
  - 照合は、宣言と clone を比べて欠けを返す関数で、一覧を読まない。派生リポジトリでは doctor の
    T10 がこれを「実体」の欄で見て、欠けがあれば fail にする。このリポジトリでは harness-only が、
    init した clone に対してこれを回し、あわせて core.hooksPath の先に bootstrap を起動する hook が在ることと、必ず失敗する
    step を足した設定で commit が止まることを見る（git の hook の置き場に hook が無いと、git は hook を起動せずに
    commit を通すため）。届けたものを 1 種類ずつ消した clone で、その種類を理由に落ちることは
    `crates/agents-harness/tests/harness_only.rs` が見る。
- キー単位で混ぜるファイル — `.claude/settings.json` の hooks・env・autoMemoryEnabled・permissions.allow・
  permissions.deny（[hook の配線](#hook-の配線)。autoMemoryEnabled と permissions.deny を足した決定は [docs/decisions/delivery.md / autoMemoryEnabled と permissions.deny は配線で届け、seed にしない](./decisions/delivery.md#automemoryenabled-と-permissionsdeny-は配線で届けseed-にしない)、
  permissions.allow を足した決定は [docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。混ぜるキーの正本は一覧の `[[merge]]` の keys で、
  入れ子のキーは `.` でつないだパスで書く。混ぜる元は package のデータに置いた派生の形の配線
  （src/agents_harness/wiring/ の下。Codex の配線もここから届ける）。このリポジトリ自身の配線とは bootstrap の
  パスだけが違い、それ以外が一致することを判定表（`crates/agents-harness/tests/agents_sync.rs`）が見る。
  - 混ぜ方は値の形で決まる（`crates/agents-harness/src/agents/sync/merge.rs` の `merge_key()`）。hooks は項目単位で、ハーネスの項目だけを入れ替える。
    表（env）は 1 階層だけ混ぜ、同じキーはハーネスの値にする。リスト（permissions.allow・permissions.deny）は
    和集合で、派生リポジトリの項目（手で足した規則を含む）をその順のまま残し、ハーネスの項目のうち無いものを
    後ろに足す。それ以外（autoMemoryEnabled）はハーネスの値にする。
  - autoMemoryEnabled はバージョンごとに false に戻る。派生リポジトリが true にしても、次の sync がハーネスの値で
    書き戻し、`--check` はそれを差に数える。
  - 触らないもの — permissions のほかのキー（ask など）と、一覧に無い settings.json のキー
    （statusLine など）。派生リポジトリが足した allow と deny の項目も残る。
  - 限界 — ハーネスが後のバージョンで permissions.allow・permissions.deny から外した項目は、派生リポジトリに残る。
    和集合は派生リポジトリの項目とハーネスが前に届けた項目を見分けないため。外した項目を消すには、派生
    リポジトリで手で消す。例外は、前の名前の規則（`Bash(agents-harness <サブコマンド>:*)` の
    11 個）で、sync が今の配線に無ければ名指しで取り下げる（[Rust の実行ファイルの形](#rust-の実行ファイルの形)）。
    bootstrap の改名の前のパスの規則（12 個）も、転送の sh を外した v1.3.0 から同じ形で取り下げる（[hook の配線](#hook-の配線)）。
  - `.claude/settings.json` が無い clone では、sync が配線の混ぜるキーだけを持つファイルを作る。init した空の clone にも、
    これで混ぜるキーが揃う。
- 道具が書く記録 — バージョンの固定（.config/mise/conf.d/agents-harness.toml の 1 行。init と `sync --to` が書く）と、
  バージョンの固定ファイル（.agents/harness/harness-pin.toml）の「前に届けた一覧」の欄（`delivered`）と「届けた文書の言語」の欄
  （`language`）。どちらも sync が書く。
  バージョンの固定ファイルの形の正本は `crates/agents-harness/src/pin/files.rs`。sync はほかのキーとコメントを残し、`delivered` の
  塊と `language` の行だけを書き換える（[mise による配布と bootstrap](#mise-による配布と-bootstrap)の「バージョンの固定」）。

決めたこと。

- 届けるファイルは、導入したバージョンと完全に一致させる。実行権限も比べる（中身だけを比べる写し方では
  実行権限の変更が届かなかった）。書く前に一覧を出し、`--check` では 1 バイトも書かない。
  - `--check` の終了コードは、届けたファイル・symlink・混ぜるキー・記録の差だけで決める。core.hooksPath の
    向け直しは表示するが数えない（Organizer の判断、2026-09-27）。core.hooksPath は clone ごとの git の
    設定で clone に含まれないので、数えると新しい clone と CI の checkout では `--check` と、それを見る点検の
    T10 が常に落ちる。向いているかは点検の C12 が見る。書く側の sync は今までどおり向ける。
- 新しいバージョンで届けなくなったファイルは消す。消す対象は、バージョンの固定ファイルに記録した「前に届けた一覧」から
  引く。前のバージョンの届けるファイルの一覧は、派生リポジトリの手元に残らないため。
  - 記録が無い clone（初回）では何も消さない。記録に在っても、絶対パス・`..` を含むもの・`.git` の中は
    消さない。
  - 届ける置き場に在る、記録にも一覧にも無いファイルは消さずに並べる。派生リポジトリが置いたもの
    かもしれず、記録から引くという決まりの外にあるため（Organizer の判断、2026-09-27）。
- 実行権限は一覧で宣言し、同梱したファイルの mode は使わない。実行ファイルへ同梱するとファイルの
  mode は保たれないため。宣言がこのリポジトリの git の mode と食い違わないことは判定表が見る。
- symlink を張る場所に実体（ディレクトリかファイル）が在るとき、届けるファイルの親に symlink が挟まる
  ときは、書かずに知らせる。中身を消さないためと、clone の外へ書かないため。
- 届けるファイルは追跡する。ホストは起動した時点で決まった場所から読むので、導入より前に在る
  必要がある（新しい clone・クラウドのコンテナ）。
- 設定の雛形（全行コメントの `.config/agent-harness.toml`）は、無いときだけ init が書く。中身はコードの
  既定値から作る（→
  [設定を埋める / 配る設定は全行コメントで既定値を見せる](../src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる)）。
  輸出元のリポジトリから作ったリポジトリには既に在るので書かない。init が書くようにした（[docs/decisions/template.md / init は新しい clone の初期化と写しの形からの移行を行い、書く前に一覧を出して --check では書かない](./decisions/template.md#init-は新しい-clone-の初期化と写しの形からの移行を行い書く前に一覧を出して---check-では書かない)）。空の clone を init して
  から template bootstrap で seed を受け取るときは、雛形のまま（bootstrap を起動した package の雛形と byte 単位で
  同じ）なら、bootstrap が手元に無いのと同じに扱ってテンプレートの設定で置き換える（Organizer の判断、
  2026-09-27）。1 字でも編集してあれば置き換えない。init と bootstrap を起動した package のバージョンが違って雛形が
  一致しないときも置き換えず、テンプレートのどのバージョンとも一致しないので「当てない」に倒れる。節の一覧は
  点検（T02・T09）と init が同じ 1 か所（`crates/agents-harness/src/config/defaults.rs`）から読む。2 つが同じ一覧を読むことと、コメントの値が既定値と同じことは
  `crates/agents-harness/tests/lib_config.rs` と `crates/agents-harness/tests/agents_init.rs` が見る。
- 役割文は写す。配置（`.agents/harness/tmuxp.yaml`）がファイルのパスで読み、起動係（`harness start`）が役割文の
  有無で古い clone を見分けるのにも使う（→ [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)）。
- 却下した案 — 役割文を CLI（`prompt` のような下位コマンド）で出して写さない案。配置のペインの
  コマンドが bootstrap を起動することになり、package を起動できない clone では役割文が空のまま立ち上がる。今の「役割文の
  無い clone では tmux を起動しない」と同じ見張りを、別の形で作り直すことになる。

# ハーネスの文書の届け方

- 決定 — 写す。sync が docs/ のうち届けるものを、派生リポジトリの `.agents/harness/docs/` へ写す。
- 理由 — 派生リポジトリの `AGENTS.md` の目次は `.agents/harness/docs/` の下を見出しつきで指していて、
  置き場のパスを変えなければ目次を書き換えずに済む。
- 理由 — エージェントは目次のリンクを辿ってファイルを読む。リンク先がリポジトリの中の追跡ファイルなら、
  新しい clone でもクラウドでも、ネットワーク無しで読め、見出しの実在も文書の検査で見られる（→
  [文書の書き方 / リンクはファイルと見出し込みで書く](../src/agents_harness/docs/documentation.md#リンクはファイルと見出し込みで書く)）。
- 決まり — docs/ の文書からのリンクは docs/ の中だけにする。skill・hook の README・道具の README へは
  リンクせず、名前で名指す。このリポジトリ（src/agents_harness/docs/）と派生リポジトリ
  （`.agents/harness/` の下）で、docs/ の外への相対パスが一致しないため。
- 決まり — 文書の中で下位コマンドを名指すときは `harness <下位コマンド>` の形で書き、bootstrap のパスは
  コードブロックの例の中だけに書く。bootstrap のパスは、このリポジトリ（bin/ の下）と派生リポジトリ
  （`.agents/harness/bin/bootstrap`）で違い、インラインコードのパスは文書の検査が実在を照合するため。
- 決まり — 点検が人向けの出力と `--json` の refs に出す在り処は、
  文書の節は届けた文書のパスを、登録簿とコードの行は導入した環境の中のファイルのパスを出す。派生
  リポジトリの clone には登録簿もコードも無いが、環境の中には在るので、エージェントがそのまま開ける。
- 決まり — 届ける `.md`（文書・役割文・skill）の中の名指し（`src/agents_harness/…`）は、sync が届けるときに
  派生リポジトリの clone で開ける形へ書き換える（ユーザの判断、2026-09-27）。このリポジトリの文書は
  そのまま検査する。規則は `crates/agents-harness/src/delivery/rewrite/references.rs` の `rewrite()` の 1 か所に置き、判定表は
  同じファイルの単体テストが持つ。init も sync を通るので同じ規則になる。
  - 書き換え先は手で持たず、届けるファイルの一覧と package の中身から導く。届けるものは一覧の from → to、
    届けない package のファイルとディレクトリ（package の根を含む）は `agents_harness/<package の中のパス>`。
  - 書き換えるのは `.md` だけ。bootstrap・git の hook・道具・配線・断片の中身は変えない。動作に関わりうるうえ、
    bootstrap と git の hook の注釈は両方の clone を並べて説明していて、書き換えると誤りになる。派生リポジトリの clone に
    `src/agents_harness/` が残るのは、この `.md` 以外のファイルの注釈と、下の例外だけになる。
  - 書き換えると誤った記述になる箇所は例外として書き換えない。このリポジトリ自身の置き場の説明・両方の clone を
    並べた記述・このリポジトリで測ったコマンド・このリポジトリだけの skill がこれに当たる。例外は
    （文書, 見出し）の節か（文書, 行の一部の文字列）の箇所で、一覧は `KEEP_SECTIONS` と `KEEP_SPOTS` が
    正本。判定表は、例外が文書に今も在ることと、書き換えた後に残る名指しが例外の中だけであることを見る。
    名指しを新しく足したら、書き換わる形にするか例外に足すかを決める。
  - インラインコードとフェンスの中の名指しも書き換える。名指しはほぼインラインコードで書かれ、フェンスの中は
    bootstrap のコマンドの例なので、派生リポジトリの clone では派生リポジトリの bootstrap を示すのが正しい。Markdown のリンクの
    相対パスは、届けた先で同じファイルを指すように書き直す（届ける置き場の並びが package の中と違うため）。
    インラインコードとフェンスの中のリンクの形は例なので触らない。届けるものを指さないリンクは判定表で落とす。
  - sync は書き換えた後の中身と比べ、その中身を書く。doctor の T10 は固定したバージョンの `sync --check` を起動するので、
    同じ比べ方になる。
- 決まり — 派生リポジトリ自身の文書の検査は、届けたファイルを対象から外す。届けた文書は module の名前と、
  例外として残したこのリポジトリのパスを名指すので、派生リポジトリの clone では照合できない。正しさはこのリポジトリの
  検査が持ち、派生リポジトリでは doctor が「導入したバージョンと同じ中身か」だけを見る。
  - 決定（Organizer の判断、2026-09-27）— 外すのは、バージョンの固定ファイルの `delivered` に載っている
    届けたファイルの全部（文書・skill・役割文・bootstrap・道具の宣言）。どれもこのリポジトリの置き場を名指し、
    正しさはこのリポジトリの検査が持つ。派生リポジトリの持ち物（`AGENTS.md`・README・派生リポジトリが
    育てる skill・設定）は今までどおり検査する。
  - 外すのは検査の対象（どのファイルの中を見るか）だけで、参照先としては今までどおり実在する。派生
    リポジトリの目次が届けた文書の見出しを指すリンクは、その見出しの実在まで見る。目次の網羅
    （`[docs] roots`）の形は変えない（既定の roots は派生リポジトリ自身の docs/ で、届けた文書を含まない）。
  - 一覧は固定ファイルから読み、置き場の形からは推し量らない。届けていないファイルを同じ置き場に足せば、
    派生リポジトリの持ち物として検査する。固定ファイルの無い clone（このリポジトリ）では何も外さない。
  - `harness` の docs・markup・terms・claims・drift が、doc/ の共有部分の同じ判定（`delivered_files()`）を通し、
    外した件数を要約行に出す。doctor の C21 は docs と同じ検査器を起動するので、同じ範囲になる。doctor の T07 は、
    外した結果として定期精査の対象が 0 件になった派生リポジトリの clone（seed を置いていない clone）では、fail ではなく
    n/a にする（T06 と同じ形）。ハーネスのリポジトリの 0 件は fail。
- 却下した案 — package に同梱して CLI で引く案（目次からは下位コマンドを名指す）。読むたびにコマンドを
  1 回打つことになり、目次のリンクの実在も見出しの実在も検査で見られない。
- 却下した案 — リンク先を GitHub の URL（tag で固定）に変える案。読むのにネットワークが要る。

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
    一覧」の全部（[ハーネスの文書の届け方](#ハーネスの文書の届け方)）。届ける skill の SKILL.md と役割文も
    `.md` で、このリポジトリのパス（src/ の下）を名指すので、届けた文書（`.agents/harness/docs/`）だけを
    外す形では落ちる。外さずに宣言を届ける形は採らない。
- 点検の項目。
  - T13（ハーネスのバージョンの遅れ）— conf.d のバージョンと最新の Release との差を見る
    （[mise による配布と bootstrap](#mise-による配布と-bootstrap)の「doctor の T13」）。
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
      `steps` が空でも hook はハーネスの自己検査か runner の配線の読み取りの工程を回す。作った直後の clone は init・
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
  （[CLI の下位コマンド](#cli-の下位コマンド)）。判定表が仮リポジトリを組むときは、走らせている clone の
  ハーネスを写すのではなく、package を入れて init する（harness-only・doctor-cases・
  check-derived のどれもこの形にした）。
- Node の道具を消す手順 — TypeScript の検査器は package に入り、派生リポジトリの clone には無いので、派生リポジトリが
  消すものは無い。README の `git rm` の手順と、それを見る点検は役目を終えた。動かすかどうかは言語ガードが決める。
  - 決定 — 検査器を起動するときに、clone のルートの node_modules を `NODE_PATH` で渡す。package（バージョンごとの cache の
    置き場）の中の検査器は、派生リポジトリの node_modules の typescript を引けない（bun はファイルの位置から node_modules を探す。
    実測 R-14）。typescript を import するのは code/repoScan.ts・code/exportGraph/scan.ts・code/mockTargets.ts・code/sizeMeasure.ts の 4 つ。
  - 決定 — clone に typescript が無い・使えないバージョンのときは、bun を起動する前に止めて入れ方を出す（Organizer の判断、2026-10-04）。
    引けないと bun の自動の導入が registry の最新（7.0.2）をユーザの bun の cache に入れ、7 系は検査器が使う JS の API を持たない
    ので TypeError で落ち、入れ方が出なかった（実測 R-15）。
    - typescript を import する exports・cycles・mocks・size は、bun と同じ順（書き出した入口の祖先の node_modules、次に NODE_PATH）で
      typescript の package.json を探してバージョンを見る。無ければ入れ方を出して 127、5 系か 6 系でなければ引いた場所とバージョンを出して 1。
    - どの検査器も `bun --no-install` で起動する。上の探し方と bun の解決が食い違っても registry へ取りに行かず、cache に書かない。
    - 無いときの 127 は bun が無いときと揃える。言語ガードの「道具が無いマシンで赤くしない」は commit 前の検査と点検が自分で
      選んで回す道具の決まりで、ユーザが直接打つ（か自分で steps に入れた）下位コマンドには当てない。
    - 断片の devDependencies の typescript は ^5.0.0 のままにする。検査器は 6 系も通すので、6 系へバージョンアップした派生リポジトリは
      そのまま回る。断片の範囲を広げるかは、check-derived を 6 系で回した後に別に決める（typescript-eslint の peer は 6.1 未満）。

# 同梱した seed の形

- この節は [ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)（ユーザの判断、2026-10-04）の形で
  書く。seed はハーネスに同梱する。seed の輸出元だったテンプレートのリポジトリは、最後の push（2026-10-04）の後に archive され、今は使わない（このリポジトリの
  文書では「輸出元のリポジトリ」と書く）。
- 決定 — seed の正本を agents-harness に移し、src/agents_harness/template/ に、派生リポジトリでのパスに .seed を付けた名前で
  同梱する（[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)。名前の形は Organizer の判断、2026-10-04）。そのままの名前で置くと、入れ子の
  .gitignore・CLAUDE.md・AGENTS.md がこのリポジトリに効き、このリポジトリの文書の検査と linter がテンプレートのファイルを
  検査する。名前の付け外しは crates/agents-harness/src/delivery/template_ledger.rs の 1 か所が持ち、build.rs は名前のまま
  同梱する。取り込んだのは輸出元のリポジトリの main の 561adee（v1.1.0 にバージョンアップし、README と CI の bootstrap の名指しを直した後。
  Organizer の判断、2026-10-04）の時点で、取り込んだ直後の中身はその時点と byte 単位で同じだった。以後、seed はこのリポジトリだけで直す
  （手順は [docs/development.md / 派生リポジトリへ届ける](./development.md#派生リポジトリへ届ける)）。
  - 取り込みの後に 1 か所だけ直した。.github/workflows/checks.yml の seed のコメントが、実測の出どころとして輸出元の
    リポジトリの名前を書いていて、このリポジトリの commit 前の検査（当時の origin の工程）が止めたため、出どころを
    「agents-harness の実測」に言い換えた。台帳の [history.ja]（取り込んだ当時は [history]）は、取り込んだ時点のバージョンを
    そのパスの列の 2 番目に持つ。
  - 単位と、パスごとの過去のバージョンの blob の名前は、台帳（`src/agents_harness/harness-template.toml`）に持つ。単位の分け方は
    台帳が正本。過去のバージョンは輸出元のリポジトリの main の、取り込んだ時点までの履歴から作った（Organizer の判断、2026-10-04）。
  - テンプレートの seed を言語ごとに持つ決定（[docs/decisions/template.md / テンプレートの seed は言語ごとに持ち、当てる言語は対象の clone の設定で決める](./decisions/template.md#テンプレートの-seed-は言語ごとに持ち当てる言語は対象の-clone-の設定で決める)）で、過去のバージョンの列を言語ごとの表（`[history.<言語>]`）に分けた。単位は言語に依らず 1 組で、原文（ja）の表は同梱の
    全部を、訳の言語の表は訳の在るパスだけを持つ。派生リポジトリ側の記録の形は変えない（記録の blob がどの言語の表に在るかで、
    どの言語で当てたかが分かるため。記録にキーを足すと、前のバージョンの実行ファイルが記録を読めなくなる）。同じ決定で、
    `template-ledger --check` が seed のリンク（Markdown の seed のリンクと、それ以外の seed の注釈の中の見出し付きの名指し）が、
    空の clone に init を打った直後の clone で届けるファイルと seed の見出しに着くかを、原文の言語と seed の訳を持つ言語ごとに見るように
    した。届ける文書の見出しを直すと seed の目次が切れるが、それを commit の前に見る検査が無かった（派生リポジトリの clone の
    doctor の C21 と、commit の前には回さない check-derived だけが見ていた）ため。
  - 後に、同じ clone で seed の目次（AGENTS.md）が届ける文書の見出しを網羅しているかも見るようにした（[docs/decisions/template.md / seed の目次は届ける文書の見出しを網羅する](./decisions/template.md#seed-の目次は届ける文書の見出しを網羅する)。Organizer の判断、
    2026-10-04）。決まりはハーネスのリポジトリ自身の目次の網羅と同じで、目次は `[docs] index` の既定、置き場は届ける文書の
    置き場、深さは `[docs] index_heading_depth` の既定を使う。v1.2.0 で届ける文書に足した見出し 2 つが seed の目次に無いまま
    配られた（輸出元のリポジトリの Organizer の報告）。派生リポジトリの C21 は、配る設定の `[docs] roots` が既定のままなので
    届けた文書の置き場を網羅の対象に持たず、この欠けを見ない。seed の `docs/` 直下は、その C21 が見るので対象に入れない。
  - 同じ決定の 2 本目で、テンプレートを当てる言語を、対象の clone の設定の `[language] repository` にした（訳の在る seed は訳を、
    無い seed は原文を当てる）。init は言語を `--language` > 対象の clone の設定 > 既定 の順に決め、設定の雛形・届けるファイル・
    seed に同じ言語を渡す（前は届ける言語を cwd の clone の設定から読んでいたので、`--target` で別の clone に打つと食い違った）。
    init が置く雛形と設定の seed は `[language] repository` の行だけを有効にする（作ったときにリポジトリの言語を決め、
    既定の言語が en に替わった後も、作った clone の言語を変えないため）。言語を替えた clone では、手を入れていない seed は古いだけとして
    新しい言語のバージョンに替わり（記録の無い clone では、どの言語の過去のバージョンも古いだけと読む）、手を入れた seed は 3 方向マージを
    当てずに「前に当てたバージョンが別の言語」として出す（当てる言語の古いバージョンが派生リポジトリの履歴に残っていると、それを基点に
    取り込み済みと読んでしまうため）。.toml の seed は、3 方向マージがきれいに当たっても結果が TOML として読めなければ
    書かない（派生リポジトリが別の場所に書いた `[language]` と、テンプレートが足した `[language]` が並ぶなど）。
  - Node の lint と整形の設定の単位と、function-extraction の skill の単位は、当てる条件 node（言語ガードの判定）を持つ
    （Organizer の判断、2026-10-04）。テンプレートを当てる判定から、Node の無い clone にはこれらを置かない（輸出元のリポジトリの
    seed だった頃は、どの clone にも置いていた）。後で package.json を置いてテンプレートを当てると置かれる。
  - 派生リポジトリ側の記録（当てた単位・断った単位・当てた時の blob の名前）は .config/agent-harness-template.toml に置く
    （Organizer の判断、2026-10-04）。読み書きの部品は seed の同梱と同時に置き、書く経路は template apply（上の
    [CLI の下位コマンド](#cli-の下位コマンド)の template の項）と、install（同じく install の項）。
- 決定 — 新しいリポジトリは、空の git の clone に `harness init` を打って作る。同梱した seed も同じ実行の中で当たり、記録が
  できる（[docs/decisions/template.md / テンプレートは単位ごとに記録を見て当て、断った単位は置き直さない](./decisions/template.md#テンプレートは単位ごとに記録を見て当て断った単位は置き直さない)）。"Use this template" の入口は ADR 0003 で無くした（輸出元のリポジトリは archive 済みで、そのテンプレートリポジトリの設定は使わない）。
- 決定 — 既存のリポジトリにも、その中で `harness init`（先に `--check`）を打つ。テンプレートの checkout か URL を渡す
  `--template` は外した。バージョンは `--version` > 対象の clone の conf.d > いま起動しているバージョン の順に決める。
  当てられなかった前からあるファイルは、手で整えて `template apply --resolved <パス>` で記録する（[docs/decisions/template.md / template apply --resolved は同梱の今のバージョンを記録する](./decisions/template.md#template-apply---resolved-は同梱の今のバージョンを記録する)）か、その単位を
  `template apply --decline` で断る。手で整えただけでは基点が無いままなので、記録するまでエラーが続く。
- 決定 — seed の更新は、記録の在る clone では `harness install` が当て（[docs/decisions/template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./decisions/template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）、`harness template apply` でも受け取れる。記録の
  無い clone（記録を置く前に作った派生リポジトリ）は、人が `template apply --check` で見て、要らない単位を断って
  から `template apply` を打つ。install が記録の無い clone に当てない理由は [CLI の下位コマンド](#cli-の下位コマンド)の install の項。
  セッション開始時の自動のバージョンアップでは当てない（ADR 0003。Organizer の判断）。
- 決定 — 輸出元のリポジトリは、見本の派生リポジトリとして残し、自動のバージョンアップとテンプレートの適用が実際に回る試験台にする
  と決めていた（ADR 0003。Organizer の判断）。後にユーザが archive した（2026-10-04）ので、見本と試験台の役目は無くなった。seed の
  編集は agents-harness だけで行う。
- 決定 — check-derived は、同梱した seed を空の clone に当てて組む形に替え、deploy key と輸出元のリポジトリの
  checkout への依存を外した（ADR 0003。[docs/decisions/template.md / check-derived は同梱した seed を空の clone に当てて組む](./decisions/template.md#check-derived-は同梱した-seed-を空の-clone-に当てて組む)）。空の git の clone に、いま起動しているバージョンの置き場に置いたこの clone の実行ファイルで
  init を打ち（init は固定するバージョンがいま起動しているバージョンと同じときだけ seed を当てる）、Node の seed は package.json を置いた後の
  `template apply` で当てる（seed の README の手順と同じ順）。`--template` は外し、渡すと使い方の誤りにした（Organizer の判断、
  2026-10-04）。
  - 同梱した seed の CI（.github/workflows/checks.yml）から、固定したバージョンの agents-harness を deploy key で checkout して
    `check-derived --template` にその clone を渡す工程を外した。ADR 0003 の 3 つ目の「テンプレートであることを前提にした工程」に
    当たり、`--template` を外すと、新しいバージョンに固定した派生リポジトリで使い方の誤りになるため（Organizer の判断、2026-10-04）。
    手を入れていない派生リポジトリの checks.yml は、install か template apply で「古いだけ」として置き換わる。
  - 「前のパスの派生リポジトリに `sync --to` を当てる」確認（[docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)）は、check-derived が前のパスの clone を組まなくなったので、
    閉じた mise で回る判定表（crates/agents-harness/tests/agents_sync.rs の `to_moves_a_tree_at_the_previous_path_to_bootstrap`）
    に移した（Organizer の判断、2026-10-04）。転送の sh を外す確認（[docs/decisions/delivery.md / 改名前の bootstrap のパスは 1 バージョンだけ転送して取り下げる](./decisions/delivery.md#改名前の-bootstrap-のパスは-1-バージョンだけ転送して取り下げる)）も、同じファイルの
    `to_removes_the_forwarder_at_the_previous_path` に置いた。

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

# mise による配布と bootstrap

ハーネスは mise で固定したバージョンを入れ、派生リポジトリに届けた sh の bootstrap から起動する。設計は
[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)
（ユーザの承認、2026-09-30）。配布の方式（github backend・実行ファイルの名前・Release の資産）は
[Rust の実行ファイルの形](#rust-の実行ファイルの形)、配線で混ぜるキーと guard を起動できないときの扱いは
[hook の配線](#hook-の配線)、tag と Release の決まりと CLI の入れ方は[バージョンの固定と導入](#バージョンの固定と導入)に書く。
この節には、バージョンの固定・取得元の制限・bootstrap・呼び方・バージョンアップを置く。

- 決定 — 人の操作もエージェントのセッションも `harness <サブコマンド>` を呼ぶ。実装は全部 harness（Rust の実行ファイル）に置き、
  派生リポジトリに届けるのは、固定したバージョンの harness を mise から引いて起動するだけの bootstrap
  （`.agents/harness/bin/bootstrap`。POSIX の sh）にする（ユーザの決定、2026-09-30）。導入は mise の github backend
  （`github:Vaduz/agents-harness`）。
- 決定 — 派生リポジトリでは mise を必須にする（ユーザの決定、2026-09-30）。bootstrap は sh と mise だけで動き、mise が
  無ければ bootstrap が入れる（下の「bootstrap」）。harness は単体の実行ファイルで、Node や bun などの実行環境を前提にしない。

- バージョンの固定

  - 決定 — 派生リポジトリのバージョンの固定は、mise のプロジェクトの設定 .config/mise/conf.d/agents-harness.toml の
    `[tools]` の 1 行（`"github:Vaduz/agents-harness" = "<tag>"`）に置く。届けるファイルではなく、init と `sync --to` が書く
    記録にする。書き形（tag の名前のまま、v 付き）は [Rust の実行ファイルの形](#rust-の実行ファイルの形)の「bootstrap と conf.d」。
  - 根拠 — mise の本来のバージョンの選び方で、clone の中（下の階層を含む）では固定したバージョン、clone の外ではユーザの
    グローバルのバージョンが選ばれる（実測 1）。人とセッションが `harness` を名前で呼んでも、clone の中では固定した
    バージョンで動く。バージョンは tag を明示するので、mise の minimum_release_age の絞り込みは効かない（実測 R-5）。
  - バージョンの固定ファイル — .agents/harness/harness-pin.toml に残るのは `delivered`（前に届けた一覧）と `language`
    （届けた文書の言語）だけ。形の正本は `crates/agents-harness/src/pin/files.rs`。sync はほかのキーとコメントを残し、`delivered` の
    塊と `language` の行だけを書き換える。固定は tag だけで、commit の SHA や clone ごとの環境は持たない。同じマシンの clone は、
    mise がマシンごとに入れたバージョンを使う（ユーザの決定、2026-09-30）。
  - ハーネスのリポジトリには、この 1 行を置かない（置くと、名前で呼ぶ `harness` が開発中の clone ではなく出したバージョンを起動する）。

- 取得元の制限

  - 決定 — 取得元は道具の名前で守る。bootstrap と harness は `github:Vaduz/agents-harness` の名前を固定で持ち、conf.d から
    はバージョンだけを読む（`mise where github:Vaduz/agents-harness@<バージョン>` は、そのバージョンの置き場を返す）。
    conf.d に取得元を書く形は持たない。
  - 取得は GitHub の API を HTTPS で呼んで Release の資産を取る。token の無い呼び出しは IP ごとの上限を受ける
    （CI での渡し方は[バージョンの固定と導入](#バージョンの固定と導入)の「CI で取る形」）。
  - 決定 — conf.d の書き換えへの守りを 2 つ置く。名前で呼ぶ `harness` は、mise の shims の上で、その名前の実行ファイル
    を持つ道具を選ぶ。エージェントが conf.d に同じ名前の実行ファイルを持つ別の道具を足すと、permissions.allow で確認
    なしに通る `harness <サブコマンド>` がその道具を起動しうるため。
    - A — guard が .config/mise/conf.d/agents-harness.toml への書き込みを止める。書くのは init と sync だけ（harness のコードが
      直接書くので、guard を通らない）。消す・動かす操作と、git の rm・mv・checkout・restore も止める（消すと固定が無くなる）。
      `AGENT_GUARD_OK=1` でも外れない。見るのは、1 つの区切りにパスの全体が現れる形だけ（メモリの判定と同じ設計）。
      区切りをまたいで書く形（cd でその置き場へ移ってからファイル名で書く）と、ディレクトリを宛先にする形（cp の宛先を
      conf.d の置き場にする）は止めない。それらで書き換えられた固定は、B が後から見る。実装は
      `crates/agents-harness/src/hooks/guard/mise_pin.rs`。
    - B — doctor の T13 が、`harness` という実行ファイルを持つ道具が `github:Vaduz/agents-harness` の 1 つだけであることを
      `mise bin-paths` で見る。

- bootstrap

  - 決定 — bootstrap は、固定したバージョンの harness を引いて exec するだけにする（入っていなければ入れる）。目安は
    30 行前後で、行数の上限（40 行）は判定表が見る。持つのは次だけ。
    1. 呼び出し元の PYTHONPATH を外し、`MISE_USE_VERSIONS_HOST=false` を export する（下の、PYTHONPATH と集約先の決定）。
    2. mise を探す。PATH に無ければ `~/.local/bin/mise`・`/usr/local/bin/mise`・`/usr/bin/mise` を順に見る。
    3. ハーネスのリポジトリ（crates/agents-harness/Cargo.toml に `name = "agents-harness"` の行が在る）なら、cargo が build した
       `target/debug/harness` を exec する（古さと build の扱いは「開発用（このリポジトリ）」）。
    4. 派生リポジトリでは、conf.d の固定の 1 行（init と sync が書く形）からバージョンを読み、
       `mise where github:Vaduz/agents-harness@<バージョン>` で固定したバージョンの置き場を引き、`<置き場>/harness "$@"` を
       exec する（バージョンを明示する理由は下の、`mise where` と `mise install` に conf.d のバージョンを明示する決定。固定の
       1 行が読めなければバージョンを付けない）。`mise exec` は使わない（根拠は実測 2）。
    5. 固定したバージョンが入っていない（`mise where` が 1 を返す）ときは、4 と同じバージョンで
       `mise install github:Vaduz/agents-harness@<バージョン>` を起動してから 4 に戻る。入れられない（ネットワークが無い・mise が
       無い）ときは、`hook guard` には deny を返し（通すのは導入のコマンドと先頭の `AGENT_GUARD_OK=1` だけ。stdin の JSON は
       grep で見る）、ほかの hook には 1 行知らせて 0、CLI には導入のコマンドを出して 1 で終わる。
    6. 4 と 5 が全部失敗し、固定の 1 行からバージョンを読めたときに限り、`MISE_NO_CONFIG=1` を付けて 4 と 5 をもう一度行う（変数は mise を
       起動する副シェルの中だけで、渡す先の harness には届かない）。conf.d に衝突の印が在ると、mise は設定を TOML として読めず、バージョンを
       明示しても失敗するため（[docs/decisions/sync.md / 固定のファイルに衝突の印が在っても bootstrap は固定したバージョンを起動し、guard は止める規則のまま動く](./decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く)）。
  - 決定 — bootstrap は `MISE_OFFLINE` を付けない。ネットワークの無いマシンの `mise install` は、付けなくても待たずに 1 で
    終わる（下の実測）。`MISE_OFFLINE=1` は判定表の側だけで使い、data の installs に置いた実行ファイルを mise に取得させずに
    引かせる（置き場が在れば `mise where` は 0 を返す）。
    - 実測（2026-10-23。mise 2026.10.17・WSL2）— `unshare -rn` でネットワークを外し、`MISE_OFFLINE` を付けずに、設定・data・
      cache・state を作業ディレクトリに閉じ、`MISE_USE_VERSIONS_HOST=false` を付けた mise で
      `mise install github:Vaduz/agents-harness@v9.9.9` を 3 回起動した。どれも
      0.02 秒以内に dns error で 1 を返した。
  - 決定 — mise が PATH にも決まった 3 つの置き場にも無ければ、bootstrap が公式の導入（`curl -fsSL https://mise.run | sh`）で
    `${MISE_INSTALL_PATH:-~/.local/bin/mise}` に入れてから 4 に進む（ユーザの決定、2026-09-30）。
    - 入れるのは CLI と `hook session-start-tools`（timeout 600 秒）だけ。guard（timeout 10 秒）とほかの短い hook では入れず、
      止める側に倒す（guard は deny で、導入のコマンド `install` だけを通す。`install` は CLI なので入れる）。導入は
      ダウンロードを待つので、guard の中で待つと timeout を超えうる。超えると hook が打ち切られ、止める側が外れる。
    - 導入の出力は標準エラー出力へ流す（hook の標準出力は JSON の通り道）。`MISE_INSTALL_HELP=0` でシェルの設定の案内を
      省き、入れたことを 1 行知らせる。公式の導入は、選んだバージョンの checksum を確認してから置き、シェルの設定ファイルは書き
      換えない（2026-09-30 に台本を読んで確認した）。
    - curl が無い・導入に失敗したときは、止める。Codex の sandbox ではネットワークが無いので、同じく止まる。
    - 実測（2026-09-30。curl 8.5.0。入ったのは mise 2026.9.16）— HOME と mise の置き場を作業ディレクトリに閉じ、PATH を
      `/usr/bin:/bin` にした派生リポジトリの clone で `version` を打つと、2.6 秒で入れてから答えた。2 回目は入れずに 0.1 秒。
  - bootstrap の文面（起動できないときの知らせ・guard の deny・mise を入れた知らせ）の言語は、実行ファイルを起動できない
    ので、bootstrap 自身が決める。順は、環境変数 `AGENTS_HARNESS_LANG` → `LC_ALL` → `LC_MESSAGES` → `LANG`（最初の空でない
    ものだけ）→ 設定の `[language] repository`（init が書く形の 1 行を sed で読む）→ 既定の en。設定を読まないと、ja の clone
    でこの知らせだけが英語になる。
  - SessionStart の知らせ（入れている最中か、入れられないか）と、`version` の答えは bootstrap に持たない。どちらも harness の
    hook と CLI の側で扱う（bootstrap が入れた後に動く）。
  - 根拠（実測 2）— `mise exec` を通さず、`mise where` で引いて直接起動する。guard は道具を使うたびに起動し、timeout は
    10 秒しかない。実測（2026-10-23。mise 2026.10.17・WSL2。設定・data・cache・state を作業ディレクトリに閉じ、MISE_OFFLINE=1。
    置き場に v0.2.8 を置いた clone）— `mise where github:Vaduz/agents-harness@v0.2.8` は 10 回で合計 75 ミリ秒（1 回あたり約
    7.5 ミリ秒）、`mise exec -- harness` は 10 回で合計 1.38 秒（約 138 ミリ秒）だった。入っていないバージョンの
    `mise where` は 8 ミリ秒で 1 を返し、`mise exec` は導入に進んだ（オフラインなので失敗した）。bootstrap と `mise where` を含めた
    guard の時間は実測 R-9。導入はセッションの頭の hook が先に行うので、guard が入れに行くのは、それより先に guard が起動した
    場合だけ。
  - 決定 — `mise where` と `mise install` に conf.d の固定したバージョンを明示する（Organizer の判断、2026-10-04。v1.2.0 から）。
    バージョンなしの `mise where github:Vaduz/agents-harness` は、その clone の toolset 全体（`.config/mise.toml` と conf.d）のバージョンを解く。宣言した
    道具がそのマシンに入っていなくてバージョンが完全な固定でない（latest・lts・前方一致）と、mise はバージョンを解きに外へ出る。guard は道具を
    使うたびに起動するので毎回の遅れになり、外の応答が遅いと timeout（10 秒）を超える。バージョンを明示した where は toolset を解かない。
    - 読むのは init と sync が書く形（`"github:Vaduz/agents-harness" = "<バージョン>"` の 1 行）の最初の 1 行だけで、値は引用符・
      バックスラッシュ・空白を含まないものに限る。conf.d が無い・別の書き形（表・配列）ならバージョンを付けない。読みは
      sed だけで行う。
    - バージョンの値は v を外さずに渡す。mise は `@v1.1.0` も `@1.1.0` も、v を外した名前の置き場に結び付ける（実測 R-8 と下の実測）。
      prerelease のバージョンは、conf.d の値と同じく結び付かない（固定に使えないこと（[docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）は変わらない）。
    - install にも同じバージョンを付ける。where だけに付けると、入っていないときの install がバージョンなしで toolset を解き、プロジェクトの
      設定が同じ道具の別のバージョンを書いた clone では、そのバージョンを入れて、where が見つけられない。
    - ふるまいの変わる点 — プロジェクトの `.config/mise.toml` が同じ道具の別のバージョンを書いた clone では、バージョンなしの where はそのバージョンを
      返す（harness-tools.toml の注釈にある優先の順による。この決定では測っていない）。バージョンを明示した後は conf.d のバージョンを起動する。harness の `pin::files::read_version` と doctor の守り B が conf.d を固定の正本と
      しているのに合わせる。
    - harness の側も同じ形にする（Organizer の判断、2026-10-04。session-start（timeout 15 秒）も同じ遅れを持つため）。
      `pin::mise::where_place` と `pin::mise::install` は、バージョンを渡されなければ conf.d のバージョンを明示する（session-start の固定したバージョンの
      知らせ・version・install・doctor の T13 の系統が使う）。読む値は `pin::files::read_version` の答え（表と配列の形も読む。同じバージョンに
      解かれる）で、空か、空白・引用符・バックスラッシュを含む値ならバージョンを付けない。bootstrap と同じバージョンを見るので、上の
      ふるまいの変わる点の clone でも、`install` が入れるバージョンと bootstrap が起動するバージョンが分かれない。判定表は
      `crates/agents-harness/tests/lib_pin.rs`（偽の mise の呼ばれ方と、外への要求を数えるだけのプロキシ）。
    - 打ち切られたときの mise（未実測）— Claude Code 2.1.289 の実行ファイルに同梱のコードを読んだ結論。command hook は Linux と
      macOS では新しいプロセスグループで起動され、timeout になると、ps で数えた子孫とプロセスグループに SIGTERM を送り、
      1.5 秒後に残っていれば SIGKILL を送る。bootstrap は自分のグループを作らないので、`$(where)` の mise も止められる。
      実際に打ち切らせての確認はしていない（Organizer の判断で実測しない）。Codex の打ち切り方は調べていない。
    - 根拠（実測、2026-10-04、このマシン（WSL2・32 コア））— 前の調査（Worker 3。mise 2026.8.10・2026.9.17・2026.10.0。
      mise の置き場を環境変数で scratch に向けた）:
      - ある派生リポジトリの `.config/mise.toml`（conda backend の道具 4 本を latest で持ち、ほかに jq・node lts・npm の道具・
        uv・llama.cpp など）を輸出元のリポジトリの clone に足し、プロジェクトの道具が入っていない clone で、bootstrap 越しの guard（20 回の
        中央値）は 163・205・190 ms（mise の 3 バージョンの順）。毎回の遅れは conda backend の道具で、入っていないものが 1 つでも
        あると、`mise where` のたびに conda.anaconda.org へ 2 接続して確認し直す（cache が温まっていても同じ）。conda を除いた
        12 本の clone は 15.8 ms。完全な固定の conda の道具は接続 0。入っている道具は latest でも外へ出ず、全部入っている clone の
        guard は 16〜18 ms。
      - 実際のネットワークで、同じ clone の guard 10 回に 30.1 秒・20.2 秒・7.6〜7.8 秒（3 回）・3.4 秒が出た。conda の HTTP は
        `mise where` の 3 秒の打ち切りに従わない。cache が空の初回は 4.6〜7.3 秒。
      - `MISE_USE_VERSIONS_HOST` の true と false で、接続先も回数も同じだった（mise-versions.jdx.dev への接続は 0）。
      - `mise where github:Vaduz/agents-harness@1.1.0`（`@v1.1.0` も同じ）は、conda の 4 本の clone でも 9.2 ms・接続 0。
    - 根拠（実測、2026-10-04、mise 2026.8.10）— 外への要求は、接続を記録してすぐ閉じるローカルのプロキシか閉じた port で
      止め、マシンの外へは出していない。
      - 上と同じ形の clone（輸出元のリポジトリ 561adee の clone に同じ `.config/mise.toml`。ハーネスと harness-tools の道具
        だけが入っている）で、guard の 20 回の中央値は、バージョンを明示する前の bootstrap が 3027 ms（1 回あたり約 15 接続）、明示した後が
        16.1 ms・接続 0。conda の 4 本だけの clone では、22.6 ms（約 6 接続）から 15.8 ms・接続 0。
      - 置き場 `0.0.0` と、道具の置き場の backend の記録（mise が入れるときに置く .mise.backend.toml）がある閉じた mise で、
        `@v0.0.0` と `@0.0.0` は、`MISE_OFFLINE` の有無に関わらずその置き場を返した（9〜12 ms・要求 0）。backend の記録の無い
        置き場には、`@v0.0.0` は結び付かなかった（conf.d の v の付いた値をバージョンなしで解くときと同じ条件）。入っていないバージョンを明示した where は、`releases/tags/<tag>` を 1 回引いて 1 で終わった。
        置き場 `1.0.0-rc.1` に、`@v1.0.0-rc.1` は結び付かず、`@1.0.0-rc.1` は結び付いた。
      - 判定表は `crates/agents-harness/tests/bootstrap.rs`（偽の mise の組でバージョンの付け方と読めない形、本物の mise の組で外へ
        出ないこと）。
  - 決定 — 呼び出し元の PYTHONPATH を外す（Organizer の判断、2026-09-27）。bootstrap は PYTHONPATH を外してから起動し、
    自動のバージョンアップの sync と渡し直す sync を起動するときも外す。実行ファイルも main の頭で自分の環境から外すので、
    bootstrap を通さない直接起動（`harness <下位コマンド>`）でも同じである。harness が起動する子と孫にも届かないので、派生
    リポジトリの `[git.pre_commit] steps` にも呼び出し元の PYTHONPATH は届かない（要る検査はコマンドの側に書く。
    [docs/decisions/sync.md / 起動する package から呼び出し元の PYTHONPATH を外す](./decisions/sync.md#起動する-package-から呼び出し元の-pythonpath-を外す)）。
    ハーネスのリポジトリの経路も同じく外す。cwd にハーネスの名前のディレクトリが在っても、固定したバージョンが起動する
    ことは判定表が確認する。
  - 決定 — mise の集約先（mise-versions.jdx.dev）への問い合わせを止める。bootstrap は `MISE_USE_VERSIONS_HOST=false` を
    export し、harness は process の頭で同じ変数を環境に置く（根拠と実測は [Rust の実行ファイルの形](#rust-の実行ファイルの形)の「bootstrap と conf.d」）。

- hook の配線

  - 決定 — Claude（`.claude/settings.json`）・Codex（`.agents/hooks.json`）・git の pre-commit は、bootstrap をパスで呼ぶ
    （`"$CLAUDE_PROJECT_DIR/.agents/harness/bin/bootstrap" hook guard`・`"$(git rev-parse --show-toplevel)/.agents/harness/bin/bootstrap"
    hook guard agent=codex`・githooks の `exec "$(dirname "$0")/../bin/bootstrap" check hook`）。`harness` を名前では呼ばない。
    hook の PATH は起動する側しだいで、mise の shims や activate の PATH を持つとは限らないため。
  - git の hook は bootstrap を自分の位置からの相対で起動する（githooks/ から見て ../bin/bootstrap）。このリポジトリの
    src/agents_harness/ の下の bin/ と githooks/ と、派生リポジトリの `.agents/harness/` の下の 2 つは同じ相対の並びなので、
    同じ hook のファイルがどちらでも bootstrap に届く。git が hook を起動するときの `$0` は、core.hooksPath が相対なら
    サブディレクトリから commit しても hook の置き場からの相対の形で、cwd は作業ツリーの最上位だった（実測。
    git 2.43.0、2026-09-26）。
  - 前のバージョンの bootstrap のパス（`.agents/harness/bin/harness`）を呼ぶ配線の項目は、sync がハーネスの項目として今のパスの
    項目に入れ替える。そのパスの許可の規則（12 個）は名指しで取り下げる。見分ける目印（`PREVIOUS_ENTRIES`・
    `PREVIOUS_ENTRY_MARKS`・`RETIRED_ALLOW`）は、v1.1.0 より前の clone から直接バージョンアップする sync のために今も持つ
    （[hook の配線](#hook-の配線)の bootstrap の名前の決定）。
  - Codex の配線（.agents/hooks.json）の中身が変わると、Codex は hook の command ごとの信頼の hash が合わず、起動時に
    review を求める。信頼し直さないと Codex では guard が動かない（下の実測 4）。sync は中身を書き換えたとき、
    「次にすること」に、codex を次に起動したら hook の review で信頼し直すことを出す。
  - 根拠（実測 3）—
    - git の pre-commit: 今の環境からの commit でも、PATH=/usr/lib/git-core:/usr/bin:/bin の環境からの commit でも、bootstrap の
      形が固定したバージョンを起動した（後者は `~/.local/bin/mise` で見つけた）。git が渡す GIT_INDEX_FILE は mise の動きに
      影響しなかった。
    - Claude Code の hook: 動いている claude の環境変数（PATH に `~/.local/bin` が在る）で起動すると、bootstrap の形が動いた。
    - Codex: 道具のコマンドは、sandbox の read-only でも workspace-write でも、固定したバージョンが入っていれば、bootstrap の
      形（41 ミリ秒）・`mise where`・`mise exec`・conf.d のバージョンの読み取りが動いた（mise の data は読むだけで足りる）。
      入っていないと、mise はバージョンを問い合わせようとして、sandbox がネットワークを止めるので dns error で 1 を返した。
      Codex の sandbox の中からは導入できないので、導入はセッションの頭の hook と人が行う。Codex の道具のコマンドの環境は、
      ペインのシェルの環境ではなく共有の daemon の環境で、ペインで渡した MISE_*_DIR は届かなかった
      （`-c shell_environment_policy.set.…` で渡すと届いた）。

- 人とセッションの呼び方

  - 決定 — `harness <サブコマンド>`（mise の shims か `mise activate` の PATH）。clone の中では固定したバージョンが起動する
    （実測 1）。役割文・README・案内の文面・doctor と sync の直し方の文言もこの形で書く。
  - 決定 — permissions.allow の規則を `Bash(harness <サブコマンド>:*)` にする（載せる下位コマンドの一覧は
    src/agents_harness/wiring/claude-settings.json が正本。[docs/decisions/delivery.md / 入口の下位コマンドを通す permissions.allow は配線で届ける](./decisions/delivery.md#入口の下位コマンドを通す-permissionsallow-は配線で届ける)）。
    bootstrap をパスで呼ぶ形（`Bash(.agents/harness/bin/bootstrap <サブコマンド>:*)`）も並べる（shims の無いセッションの呼び方）。
    このリポジトリの規則は `Bash(harness <サブコマンド>:*)` と、bootstrap のパスをこのリポジトリの置き場にした
    `Bash(src/agents_harness/bin/bootstrap <サブコマンド>:*)`（配線の照合の置き換えが 1 回で成り立つ形）。前の名前
    （`agents-harness`）の規則は、sync が名指しで取り下げる（[Rust の実行ファイルの形](#rust-の実行ファイルの形)）。
  - 決定 — npm の scripts（package.fragment.json の `check:*`）と CI の工程は、hook と同じく bootstrap をパスで呼ぶ
    （Organizer の判断、2026-09-30）。どちらも CI と人の両方から起動し、PATH に mise の shims が在るとは限らないため。
  - 注意 — Claude の Bash の PATH は、セッションを開始した時点の `mise activate` の結果で固まる（測った claude の PATH には、
    起動した clone の conf.d の道具の置き場が並んでいた）。セッションの途中で `sync --to` でバージョンアップしたら、restart で起動し
    直すか、bootstrap のパスで呼ぶ。

- 開発用（このリポジトリ）

  - 決定 — cargo が build した `target/debug/harness`。bootstrap の開発用の分岐が起動するので、git の hook と配線は
    派生リポジトリと同じファイル（パスが違うだけ）を使う。自己検査は `src/agents_harness/bin/bootstrap check --harness`。
    工程の一覧は Rust の表が持つ。
  - 決定 — 古い実行ファイルを起動しない形。hook のたびに cargo build は挟まない。CLI の呼び出し（git の
    pre-commit の `check hook` を含む）と `hook session-start-tools`（セッションの頭。timeout 600 秒）でだけ、build の入力（crates/・
    src/agents_harness/・Cargo.toml・Cargo.lock の通常のファイル）に実行ファイルより新しいものが在るか、
    実行ファイルが無ければ、clone で `mise exec -- cargo build --quiet` を起動してから exec する。build の間は git の環境変数
    （GIT_DIR・GIT_INDEX_FILE・GIT_WORK_TREE）を外す（pre-commit の一時 index を build.rs の `git ls-files` に読ませない）。ほかの hook
    （guard の timeout は 10 秒）は build せず、古くても今の実行ファイルを起動する。build が失敗したら、CLI は直し方を出して 1 で
    終わり（commit も止まる）、session-start-tools は知らせて今の実行ファイルで続ける。実行ファイルが無い hook は止める側に倒し、
    guard は導入のコマンド（`src/agents_harness/bin/bootstrap install`）と `mise exec -- cargo build` と `cargo build` と
    先頭の `AGENT_GUARD_OK=1` だけを通す。toolchain は rust の lane と同じ mise の宣言（`.config/mise/conf.d/rust-dev.toml`）。
    mise が無いか build が失敗したときの直し方は、`bootstrap install`（build してから core.hooksPath を向ける）。
    - 根拠（実測 R-10）— 変更の無い cargo build がこの crate では遅く、hook のたびに挟むと guard の timeout の多くを使う。
      古さの確認（find -newer）は 2 ミリ秒以下で、ソースを 1 つ変えた直後の差分 build を含めても CLI の 1 回は 1 秒台。
    - 却下した案 — hook のたびに変更の無い cargo build を挟む（実測 R-10 の時間）。release の build を起動する（build に別に 44 秒
      かかり、保つ build が 2 つになる。rust の lane は debug の build を使う）。
  - 決定 — このリポジトリの中では、人とセッションも bootstrap をパスで呼び、`src/agents_harness/bin/bootstrap <サブコマンド>` を
    打つ（Organizer の判断、2026-09-30）。bootstrap の開発用の分岐が cargo の build した harness を起動する。mise の固定を置かないので、名前だけの `harness` は clone の中でもユーザの
    グローバルのバージョンを起動する（入れていなければ見つからない）。役割文と届ける文書は派生リポジトリの形（`harness`）で書き、
    このリポジトリでの読み替えは
    [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)に書く。
  - 却下した案 — このリポジトリの .config/mise/conf.d/ に開発用の設定を置き、mise の `[env]` の `_.path` で開発用の
    実行ファイルの置き場を PATH の先頭に足す案。`[env]` を持つ設定は mise の trust が要り、trust していない clone では mise が clone の設定を
    1 つも読まない。同じ conf.d の harness-tools.toml の道具もユーザの global の道具も PATH に入らず、言語ガードは道具が
    無ければ黙って通すので、lint の工程が警告なしに飛ぶ。
    - 実測（2026-09-30。mise 2026.8.10・このマシン（WSL2）・作業ディレクトリの外のスクラッチのディレクトリ）— `[env]` の
      ファイルと `[tools]` だけのファイルを conf.d に並べると、trust する前は `mise env`・`mise hook-env`・`mise which`・
      `mise ls --current` が「not trusted」で非 0 になり、`mise hook-env` は PATH を 1 つも足さなかった。`[env]` の
      ファイルを外すと、`[tools]` だけのファイルは trust なしで読まれた。`mise exec` は、非 TTY で trust されていない設定に
      当たると、確認なしに trust の記録（ユーザの状態の置き場の trusted-configs）を書いた。

- バージョンアップする

  - `sync --to Z` — Z が入っていなければ `mise install github:Vaduz/agents-harness@Z` で入れてから conf.d を Z に書き、Z の
    置き場の実行ファイルがいま起動している実行ファイルと違えば、その sync（`<置き場>/harness sync`）に渡し直す（Z の
    ファイルを Z のコードで届けるため）。同じかどうかは、バージョンの文字列ではなく、いま起動している実行ファイルと置き場の
    実行ファイルで比べる（`pin::exe::runs_from`）。入れられなければ何も書かない。入っているかは `mise where` の置き場の実行ファイルで見て、
    入っていれば `mise install` を呼ばない（github backend は、v の付いた固定に対して、入っていても取得に行くため。
    [Rust の実行ファイルの形](#rust-の実行ファイルの形)の「bootstrap と conf.d」）。init も、固定したバージョンの置き場が違えば
    同じく渡し直す（Organizer の判断、2026-09-30）。
  - init — 書く前に入れ、conf.d を書く。取得元は道具の名前で決まるので、取得元への問い合わせはしない。バージョンの既定は、
    `--version`、対象の clone の conf.d、最新の Release（分からない・起動しているバージョンより古ければ、いま起動しているバージョン）の順。
  - doctor — 固定したバージョンの置き場は、conf.d のバージョンと `mise where` の置き場の実行ファイルの実在で見る（判定は
    `harness_install()` の 1 か所）。置き場の実行ファイルに依る項目（T08・T10・C04〜C07・C09〜C11 など）は、その置き場を見る。
    T13 の導入の欄は同じ置き場、C31（道具の宣言）は harness も宣言した道具に含める（派生リポジトリでは mise が必須なので、mise が
    見つからなければ fail）。上の守り B は T13 の動作。点検が起動する下位コマンドと hook（T10 の `sync --check` など）は、
    bootstrap を直接起動する（bootstrap は自分の clone の conf.d でバージョンを引くので、cwd が仮リポジトリでも固定した
    バージョンの harness が起動する）。
  - 判定表 — bootstrap の判定表（`crates/agents-harness/tests/bootstrap.rs`）が、mise の探し方・開発用の分岐・入っていないときの
    ふるまい・PYTHONPATH を外すこと・行数の上限を見る。doctor・sync・init・harness-only の判定表は、bootstrap と作業ディレクトリに
    閉じた mise（`crates/agents-harness/tests/common` の `ClosedMise`）で clone を組む。閉じた mise の環境変数が揃わなければ
    判定表は始まらない。

- bootstrap と harness の分担（[docs/decisions/architecture.md / 配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./decisions/architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)）

  - bootstrap が持つのは、上の「bootstrap」の 2〜5（mise を探す・ハーネスのリポジトリを見分ける・固定したバージョンを
    引いて起動する・入っていないときの `mise install` と入れられないときのふるまい）と、mise の導入だけ。
  - harness が持つ（入った後に動く）— `version` の答え（`version_lines()`）は `harness version` が持ち、conf.d の固定した
    バージョン・導入済みのバージョン（`mise where` の置き場の実行ファイルの答え）・起動している実行ファイルの 3 行で作る。ハーネスの
    リポジトリでは、開発用の build が crate の Cargo.toml の version と違うことの知らせも出す。`install` も harness が答える
    （conf.d のバージョンを入れ、置き場を出し、core.hooksPath を向け、同梱したテンプレートの seed を当てる →
    [CLI の下位コマンド](#cli-の下位コマンド)の install の項）。bootstrap も `install` を harness に渡す（[docs/decisions/sync.md / bootstrap の install も harness へ渡す](./decisions/sync.md#bootstrap-の-install-も-harness-へ渡す)）。
  - SessionStart の知らせ（Organizer の判断、2026-09-30）— bootstrap が入れてから harness を起動するので、harness の session-start
    の hook が持つのは 1 つだけ。起動している実行ファイルが、この clone の conf.d のバージョンの置き場の実行ファイルと違えば、restart
    で再起動するよう 1 行出す（古い PATH の shims から起動したときなど）。同時の導入は mise の置き場の錠に任せる（github backend の
    同時の導入は測っていない）。入れられないときの知らせは、bootstrap の 1 行だけ。
  - bootstrap にはバージョンの文字列を持たせない（決定、2026-09-30）。bootstrap は sync が中身で一致させる届けるファイル
    なので、バージョンの文字列で追う必要が無い。doctor は届けた bootstrap と同梱の bootstrap の中身が一致することを見る。
    release-check は Cargo.toml の version と tag を照合する。

- 最新への自動のバージョンアップ（[docs/decisions/sync.md / バージョンはセッションの開始時に最新の Release へ自動でバージョンアップし、届いたファイルだけを commit する](./decisions/sync.md#バージョンはセッションの開始時に最新の-release-へ自動でバージョンアップし届いたファイルだけを-commit-する)）

  ユーザの決定（2026-09-30）: バージョンは常に最新の Release を使い、セッションの開始時に自動でバージョンアップして commit まで行う。
  下の形は Organizer の承認（2026-09-30）による。
  ユーザの決定（2026-12-07）: 下の形は push の形（`[tasks] flow = "push"`）だけにする。PR の形（既定）では、どの clone もセッションの開始時に
  バージョンアップせず、知らせるだけにし、新しい Release は Organizer が PR で取り込む
  （[docs/decisions/sync.md / PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](./decisions/sync.md#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）。
  - 最新の解き方 — `pin::mise::latest()` の 1 か所に置き、`mise latest github:Vaduz/agents-harness` を 10 秒の上限で起動する。mise が
    無い・終了コードが 0 でない・出力が空・時間切れのときは「分からない」として何もしない（ネットワーク・資格情報・レート
    制限の失敗はこのどれかになる）。Release の一覧を読む資格情報は実測 R-1。
  - minimum_release_age — ユーザの mise の設定に従い、ハーネスは自分で解かない。既定（24 時間）では、Release を作ってから
    24 時間たつまで自動ではバージョンアップされない。すぐバージョンアップするときは `harness sync --to <tag>` で tag を明示する（明示した tag には
    絞り込みが効かない）。ユーザが global の設定の `minimum_release_age` を短くすれば、自動のバージョンアップもその分早まる。
  - 新しいかどうか — tag の先頭の数字の並び（`v` を除いた `1.2.3` の形）を数として比べ、最新が固定より新しいときだけバージョンアップする。
    固定のほうが新しい clone（`sync --to` で先にバージョンアップした clone）は下げない。数として読めない tag は比べず、バージョンアップしない。
    最新が prerelease のときもバージョンアップしない（固定に使えない）。
  - `sync --to` — tag を省くか `latest` にすると、最新を解いてからバージョンアップする。分からなければ理由を出し、何も書かずに 1 で終わる。
  - 起動する場所 — Claude の `hook session-start-tools`（timeout 600 秒）の最初。core.hooksPath を向ける処理の後で、linter の導入より
    前に行う。linter の導入は残りの時間の中で行う。Codex の配線にはこの hook が無いので、Codex のセッションでは自動ではバージョンアップされない。
    ハーネスのリポジトリ、固定ファイル（.agents/harness/harness-pin.toml）が無い clone、conf.d に固定したバージョンが無い clone では何もしない。
  - 手順
    1. 前のセッションの記録（下の「commit できなかった理由の記録」）が在り、そのパスがまだ未 commit なら、バージョンアップせずに前の記録を知らせる。
    2. 最新が分からないか、固定より新しくなければ、何も出さない。
    3. 流れが PR の形か、読めなければ、バージョンアップせずに知らせて終わる（手順 4 から先は push の形だけ）。
       `[harness] auto_update = false` なら、バージョンアップせずに知らせる。
    4. git の操作の途中（git-dir に MERGE_HEAD・rebase-merge・rebase-apply・CHERRY_PICK_HEAD・REVERT_HEAD・BISECT_LOG のどれかが
       在る）なら、バージョンアップせずに知らせる。
    5. origin の既定の branch（`refs/remotes/origin/HEAD` が指すもの。無ければ今の branch の upstream が origin のもの）を 20 秒の上限で `git fetch` し
       （端末では問い合わせない。失敗したら手元の `origin/<branch>` を読む）、その固定が、この clone の固定より新しければ、バージョンアップせず、commit も
       ステージもせずに、「origin に新しい固定が在る。取り込むこと」を知らせる。origin・その固定が読めないときは、今までどおり進む。
       手順 2 で最新が固定より新しいと分かった後にだけ行うので、新しい Release が無いセッションの開始は fetch を待たない。
       （[docs/decisions/sync.md / 自動のバージョンアップは origin の固定がこの clone の固定より新しければ上げず、取り込むことを知らせる](./decisions/sync.md#自動のバージョンアップは-origin-の固定がこの-clone-の固定より新しければ上げず取り込むことを知らせる)）
    6. ハーネスが触るパスに未 commit の変更（staged・unstaged・追跡していない新しいファイル）が在れば、バージョンアップせずに知らせる。
       ハーネスが触るパスは、前に届けた一覧（固定ファイルの delivered）・混ぜる配線（届け物の台帳の merge の宛先）・固定
       ファイル・conf.d。ほかのファイルの変更は見ず、commit にも入れない。
    7. いま起動している実行ファイルで `sync --to <最新>` を別のプロセスとして起動する（hook の標準出力を汚さないため。PYTHONPATH は
       外す）。終了コードが 0 でなければ、最後の行を添えて知らせる。上限に当たったら、その下のプロセスごと停止して知らせる
       （下の「バージョンアップする sync の停止方法」）。
    8. ハーネスが触るパス（バージョンアップする前と後の和）のうち変わったものだけを `git add -- <パス>` し、`git commit -m <文面> -- <パス>`
       で commit する。push はしない。
  - commit の文面 — `chore: ハーネスを <新> にバージョンアップする（<旧> から。セッションの開始時の自動のバージョンアップ）`。
    リポジトリに残る文面なので、設定の `[language] repository` の言語で書く。
  - commit は clone の git の hook（commit 前の検査）を通す。落ちたら、バージョンアップをステージごと戻し、理由を知らせる（戻せなかったときは、ステージしたまま残して知らせる。
    [docs/decisions/sync.md / 自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない](./decisions/sync.md#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない)）。
  - commit の上限と停止方法（Organizer の判断、2026-10-04。[docs/decisions/sync.md / 自動のバージョンアップの commit の上限は hook の予算の残りにし、停止した理由を記録する](./decisions/sync.md#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する)）
    - 上限は固定の秒数にせず、hook の予算の残りにする。予算は session-start-tools の `HOOK_BUDGET` から導入の最小の秒数を
      引いた締め切りで、バージョンアップする sync と commit がこの中で終わる。commit の上限は、締め切りまでの残りから止めるための猶予
      （`STOP_GRACE`、10 秒）を引いたもの（`run_limit`）。バージョンアップする sync の上限は 300 秒で、`run_limit` がそれより短ければ
      そちらにする。固定の秒数にすると、commit 前の検査が約 250 秒かかる派生リポジトリ（この決定のときの
      実測）で、バージョンアップするたびに上限に当たる。
    - 新しい Release の後の最初のセッションの開始は、commit 前の検査の分だけ待つ。commit を hook から切り離して裏で回す形は
      採らない（裏の commit が index.lock を持つ間、再起動したセッション自身の git add・commit が落ちるため）。
    - commit は新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに SIGTERM を送り、猶予の間に終わら
      なければ SIGKILL を送る。git だけを SIGKILL すると、index.lock と、commit 前の hook とその下の検査のプロセスが
      残る（git 2.43.0 の実測。プロセスグループへの SIGTERM では、git が lock を消して終わり、子も残らない）。SIGKILL で
      停止したときは、打ち切る直前に開いた index.lock と同じファイル（開いたものと今のパスの device と inode が同じ）と、停止した
      git の pid の名前の一時の index（`next-index-<pid>.lock`）だけを消す。ほかのプロセスの lock は触らない。
    - 打ち切る直前の index.lock は、消すかを決めるまで開いたまま持つ。起動元が SIGTERM を無視していると git は
      SIGTERM で lock を消した後も SIGKILL まで終わらず、その間に別のプロセスが作った lock は空いた inode を再び取りうる
      （git 2.43.0・ext4 の実測）。
    - 知らせは `commit が <秒数> 秒（上限）で終わらなかった` とし、理由が「不明」にならないようにする。
  - commit できなかった理由の記録 — 理由と、git の出力の全文（commit 前の検査の出力を含む）を、git-dir の中の
    agents-harness-auto-update.log（`git rev-parse --git-path` で引く）に上書きで残す。知らせには理由と記録の置き場を
    載せる。作業ツリーの外なので clone を汚さず、clone ごとに 1 つになる。
    - commit できたときは記録を消す。
    - 次のセッションの開始時の自動のバージョンアップは、最新を問い合わせる前に記録を見る。記録に挙げたパスがまだ未 commit なら、バージョンアップせずに
      前の記録（バージョンアップ・時刻・理由）を知らせる。どれも clean なら（手で commit した後など）、記録を消して先へ進む。見ないと、作業
      ツリーの conf.d がすでに新しいバージョンを指すので、次のセッションは「最新が固定より新しくない」で黙り、ステージが残っている
      ことを知らせない。
    - バージョンアップを戻したときは、記録に「戻した: はい」の欄を足す（パスは clean なので、上の「clean なら消す」の対象にしない）。最新が分かった後で、記録の「バージョンアップ:」が
      今回の `<固定> → <最新>` と同じなら、上げず、知らせるだけにする（origin を fetch する前に見る）。別の最新・別の固定はまた試し、commit できたら記録を消す。
    - doctor の項目には足さない（知らせる時は次のセッションの頭で足りる。Organizer の判断）。
  - バージョンアップする sync の停止方法（Organizer の判断、2026-10-04。[docs/decisions/sync.md / 自動のバージョンアップの打ち切りは子のプロセスグループごと停止する](./decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する)）
    - バージョンアップする `sync --to` も commit と同じく新しいプロセスグループで起動し（`process::group::run_group`）、上限に当たったらグループに
      SIGTERM を送り、猶予の間に終わらなければ SIGKILL を送る。子だけを停止すると、その下の mise install と、
      渡し直した新しいバージョンの sync が残りうる（子だけを停止すると孫が残ることは、判定表の sh の孫で確認した）。渡し直した
      sync が残れば、自動のバージョンアップが知らせを返した後に、始まったセッションの作業と並んで clone を書き換えうる。
    - mise install を途中で停止したときの置き場（mise 2026.8.10 の実測。mise の置き場を overlay で覆い、取得を途中で停止した）
      - mise は SIGTERM を扱わず、SIGTERM でも SIGKILL でも数 ms で終わる。残るものはどちらも同じで、cache の
        `<道具>/<バージョン>/incomplete`（入れている途中の印）、data の downloads の取得途中のファイル
        （`.<取得するファイル>.mise-part` と `.<取得するファイル>.mise-part.json`）、空の installs の `<バージョン>` のディレクトリ。
      - 印は取得の前に作られ、展開で実行ファイルが最後の大きさになった後に消える。印がある間、`mise where` は not installed
        を返すので、`pin::mise::ensure_installed` は途中までの置き場を「入っている」とみなさず、mise install で入れ直す。入れ直しは
        印と取得途中のファイルを消す。
    - clone への影響 — mise install の途中で停止したときは、conf.d を書く前なので clone は clean のままで、次のセッションがもう一度
      バージョンアップする。渡し直した sync の途中で停止したときは、conf.d と届けるファイルの一部が書き換わったまま残り、次のセッションは
      「ハーネスが触るファイルに未 commit の変更が在る」としてバージョンアップせずに知らせる。
    - lock — 渡し直した sync は `git config core.hooksPath` で `.git/config.lock` を取る。SIGTERM なら git は lock を消して
      終わる（commit の index.lock で測った git の lockfile の仕組みと同じ。config.lock そのものは測っていない）。SIGKILL に
      至るのは猶予の中で終わらないときだけなので、commit のような lock の片付けは足さず、SIGKILL で停止したことを知らせに書く。
    - 知らせは `sync --to が <秒数> 秒（上限）で終わらなかった` とし、停止する前の最後の出力（どこまで進んだかが分かる）と、
      停止した範囲（sync --to とその下の mise install・渡し直した新しいバージョンの sync）を添える。
    - バージョンアップする sync の打ち切りは、commit できなかったときの記録には残さない。
  - 知らせ — バージョンアップしたときは、モデルへ「ハーネスを <新> にバージョンアップして commit した（<旧> から。commit <短い SHA>。push はしていない）。
    `.agents/harness/bin/bootstrap restart --resume` で再起動する。Organizer は全 Worker の再起動を確認する」を渡す。この hook はバージョンアップする前のバージョンの
    harness で動いているので、新しいバージョンで動くには再起動が要る。バージョンアップしないときは、新しい Release・バージョンアップしない理由・
    `harness sync --to <最新>` を知らせる。
  - 同じマシンの複数の clone — 起動係が Organizer と Worker を同時に起動すると、各 clone のセッションの頭の hook が同時にバージョンアップする。
    - mise の導入は、mise の置き場の錠に任せる（github backend では測っていない）。
    - commit — 各 clone が同じ中身の commit を別々に作る。push はしないので origin では競合しない。main を取り込むときに
      rebase すれば、先に main に入った同じ中身の commit と重なる自分の commit は git が落とす（git 2.43.0 で、2 つの clone に
      同じ 1 行の変更の commit を作者を変えて作り、片方を push してからもう片方で rebase して確認した。「skipped
      cherry-picks」の案内が出る）。`git merge --ff-only` と `git pull --ff-only` は、履歴が分かれているので止まる。
  - doctor の T13 — 設定の欄は、conf.d が無ければ fail、最新が分からなければ unknown、固定が最新より古ければ fail
    （`harness sync --to` を出す）、それ以外は pass。導入の欄（`mise where`）と起動方法の欄（守り B）は今までどおり。
    点検の名前は「ハーネスのバージョンの遅れ（最新の Release との差）」。
    - minimum_release_age で隠れたバージョン（Organizer の判断、2026-10-04。[docs/decisions/doctor.md / T13 は minimum_release_age で隠れたバージョンを別に問い合わせる](./decisions/doctor.md#t13-は-minimum_release_age-で隠れたバージョンを別に問い合わせる)）— `mise latest` は公開から minimum_release_age の
      間の Release を答えないので、隠れている間は古い固定が最新に見える。固定が最新に見えるときは、
      環境変数 `MISE_MINIMUM_RELEASE_AGE=0` を付けた `mise latest` をもう 1 回起動し（`pin::mise::latest_including_hidden`）、
      答えが固定より新しければ設定の欄を unknown にして、evidence に隠れたバージョン（`latestIncludingHidden`）と理由を、直し方に
      「時間が経てば自動でバージョンアップされる。すぐバージョンアップするなら sync --to <バージョン>」を出す。2 回目が分からなければ
      見えている最新で pass にする。`mise ls-remote` の警告（「N newer … releases hidden by minimum_release_age」）の文面は読まない（mise の
      バージョンで文面が変わると、黙って pass に戻るため）。自動のバージョンアップ（`pin::mise::latest`）は変えない（隠れている間は
      バージョンアップしない設計）。mise を 2 回起動するので、T13 の所要時間には最大で `pin::mise::LATEST_TIMEOUT` 秒の 2 倍が入る。
    - 実測（2026-10-04。mise 2026.8.10。mise の置き場を作業ディレクトリに閉じ、資格情報だけユーザの HOME から読んだ）—
      公開から 24 時間以内の Release が 3 つ在る時刻に、`mise latest` は 1.0.2、`MISE_MINIMUM_RELEASE_AGE=0` を付けた
      `mise latest` は 1.2.0 を答えた。`mise ls-remote` は「3 newer github:Vaduz/agents-harness releases hidden by
      minimum_release_age」を `mise WARN` の行で出した。
  - 設定 — `[harness] auto_update`（既定 true。キーの正本は `crates/agents-harness/src/config/defaults.rs`。流れごとの意味はそのコメント）。オフでも知らせは出す。
  - 判定表 — 最新は、閉じた mise の PATH の先頭に置いた包み（`mise latest` にだけ決めたバージョンで答え、ほかは本物の mise に
    渡す sh）で模擬する（tests/common の `ClosedMise::fake_latest`）。自動のバージョンアップは
    `crates/agents-harness/tests/agents_auto_update.rs`、`sync --to` の省略は `crates/agents-harness/tests/agents_sync.rs`、T13 は `crates/agents-harness/tests/doctor.rs` が見る。
  - 実測（2026-09-30。mise 2026.8.10・このマシン（WSL2））— 判定表の閉じた mise（MISE_OFFLINE=1）の `mise latest` は、0 で終わり
    何も出さなかった（0.01 秒）。出力が空のときも「分からない」とするのはこのため。

- 未決（実装の Issue で測る）

  - 分類器が `Bash(harness <サブコマンド>:*)` を通すか。Claude Code の auto mode のセッションで、届けた規則を持つ派生
    リポジトリを使って測る（[Rust の実行ファイルの形](#rust-の実行ファイルの形)の未決と同じ項目）。
  - クラウドのセッションの取得。クラウドのセッション（session-start-remote）で、bootstrap が mise の導入と固定したバージョンの
    取得を通せるか。session-start-remote の hook は mise を入れず、`[node] install` のコマンドを起動するだけで、mise の導入は
    bootstrap が行う。ネットワークと GitHub の呼び出しの上限の中で取れるかは測っていない。CI での渡し方は
    [バージョンの固定と導入](#バージョンの固定と導入)の「CI で取る形」。

- 実測の条件

  実測 3 と実測 4 は、2026-09-30 の Ubuntu 24.04.4（WSL2）・mise 2026.8.10・git 2.43.0・codex-cli 0.158.0（実測 4 は 0.159.1）。mise の置き場
  （設定・data・cache・state）は全部 tmp/ の下の作業ディレクトリに閉じ、ユーザの global の設定と data には触らなかった。
  bootstrap に見立てた sh は、今の道具とは別の名前（当時の配布の道具）で `mise where` を引いた。測ったのは hook を起動する
  環境（PATH と sandbox）で、道具の backend には依らない。実測 1 と実測 2 は 2026-10-23 の mise 2026.10.17（WSL2）で、設定・data・cache・state・HOME を
  作業ディレクトリに閉じ、`MISE_OFFLINE=1` で測った。

  - 実測 1（2026-10-23）— 置き場 0.2.8 と 0.2.11（それぞれ `echo` するだけの偽の `harness`。道具の置き場に mise の backend の記録（隠しファイル）を
    置いた）を installs に置き、グローバルの設定に `"github:Vaduz/agents-harness" = "v0.2.11"`、clone の conf.d（`[tools]` だけの
    別名のファイル）に `"v0.2.8"` を書いた。trust していない clone の中では、clone のルートでも下の階層でも、バージョンなしの
    `mise where`・`mise current`・`mise exec -- harness` がどれも 0.2.8、clone の外は 0.2.11 だった。shims は今回は測っていない
    （2026-09-30 の mise 2026.8.10 では、同じ配置で shims も clone の中が固定したバージョン、外がグローバルのバージョンだった。
    当時の道具の名前は別の backend のもの）。
  - 実測 2 — 上の「bootstrap」の根拠に書いた。
  - 実測 3 — git の hook と Claude の hook は、bootstrap に見立てた sh（mise を探し、`mise where` で引いて exec する）で測った。
    Codex は、ユーザが信頼を与えた agents-harness の clone で、使い捨ての tmux サーバから sandbox の read-only と workspace-write
    で起動し、道具のコマンドの環境へ mise の置き場を `-c shell_environment_policy.set.…` で渡した（モデルの発言は計 4 回。
    最初の 2 回は置き場が届かなかったもの）。
  - 実測 4（codex-cli 0.159.1）— このリポジトリの Codex の配線を bootstrap をパスで呼ぶ形にした後、使い捨ての tmux サーバから
    workspace-write の sandbox で codex を起動した。起動時に「Hooks need review / 1 hook is new or changed」が出た（配線の中身が
    変わると、ユーザの設定の hook の信頼の hash が合わなくなる。「Continue without trusting」では hook が動かない）。Review から
    この hook だけを信頼し、モデルに `git add -A --dry-run` を 1 回だけ打たせると、「Blocked by hook」で guard の deny の理由が
    出た（bootstrap の開発用の分岐から guard が起動した。モデルの発言は 1 回）。

# Rust の実行ファイルの形

ハーネスは Rust の実行ファイル（`harness`）で、ビルド済みのバイナリの形で動かす。配布は mise の github backend で、
派生リポジトリは mise で固定したバージョンを届けた bootstrap から起動する。配布の方式の決定は
[docs/decisions/architecture.md / ハーネスは Rust の実行ファイルで、配布は mise の github backend にする](./decisions/architecture.md#ハーネスは-rust-の実行ファイルで配布は-mise-の-github-backend-にする)。
配布の仕組みは [mise による配布と bootstrap](#mise-による配布と-bootstrap) にも書いてある。

- 配布と名前

  - 決定 — 配布は mise の github backend（`github:Vaduz/agents-harness`）。GitHub の Release に置いたビルド済みのバイナリを
    mise が入れる。ubi backend は使わない（mise 2026.8.10 は ubi に「deprecated … Use the github backend instead … This will be
    removed in mise 2027.1.0」と出す。実測 R-1）。
  - 決定 — CLI の名前（バイナリの名前）は harness にする。crate の名前・conf.d の道具の名前（`github:Vaduz/agents-harness`）・
    GitHub のリポジトリの名前は agents-harness のまま変えない。
  - 決定 — 対象は linux（x86_64・aarch64 の gnu。glibc は、release-assets の `GLIBC_VERSION` が固定したバージョン以上）と macOS（aarch64 の apple-darwin）。Windows は対象にしない。x86_64 の macOS の
    資産は付けない。Linux の資産は musl の静的リンクから glibc への動的リンクへ替えた（[docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。
  - 決定 — 人とセッションは `harness <サブコマンド>` で呼ぶ（mise の shims か `mise activate` の PATH）。permissions.allow の規則は
    `Bash(harness <サブコマンド>:*)` と、bootstrap をパスで呼ぶ形。
  - 決定 — 前の名前の規則（`Bash(agents-harness <サブコマンド>:*)` の 11 個）は、sync が派生リポジトリの permissions.allow から
    名指しで取り下げる。一覧は delivery の module に持つ。混ぜるリストは和集合なので、配線から外しても残り、その名前が固定した
    バージョンを指さず、ユーザのグローバルの別の CLI を確認なしに通しうるため。消すのは今の配線がもう持たない規則だけで、ユーザが
    手で足したほかの規則は残す。取り下げは `sync --check` の差に数える。

- 界面

  - CLI の界面は、下位コマンドの名前・フラグ・標準出力と標準エラー出力の文面・終了コードである。hook の入出力は、stdin の JSON・
    stdout の JSON・終了コードである。判定表は実行ファイルを外から見る形（黒箱）で書く。
  - 決定 — 標準出力が先に閉じた（`| head`）ときは、SIGPIPE を既定の扱いに戻して黙って終わる。Rust の println は既定で
    「failed printing to stdout: Broken pipe」で panic する（実測 R-2）。
  - 決定 — hook の stdin の JSON と doctor の C04・C11 が読む配線は、serde_json で読めなければ pyjson の読み手で読み直す
    （[docs/decisions/guard.md / hook の入力は serde_json で読めなければ pyjson の読み手で読み直す](./decisions/guard.md#hook-の入力は-serde_json-で読めなければ-pyjson-の読み手で読み直す)）。
    読み手は pyjson の `serde_value::loads_value` の 1 か所で、serde_json で読めればその値、読めなければ pyjson の読み手で読み直して
    serde_json の値に変える。
    - 理由 — serde_json は対の無い surrogate の escape（`\ud800`）・NaN・Infinity・`1e400` を拒む。serde_json だけで読み、読めなければ
      判定せずに通すと、command の末尾や別の欄にそれを含む payload で `git add -A` が通る。Node 24 の JSON.stringify は対の無い
      surrogate をこの escape で書く。
    - 読み方 — 対の無い surrogate は U+FFFD にする（deny の理由がその区切りを写すときだけ、`\ud800` と文面が違う）。数は
      serde_json が自分で読んだときと同じ値にし（`-0` だけは整数の 0）、serde_json が持てない数（NaN・±Infinity・f64 の範囲の外）は
      文字列にする。null にすると、真の値が偽になる（`tool_name` が NaN の payload を Bash 以外のツールとして通すが、null なら
      Bash として判定する）。
    - 入れ子の深さ — pyjson の読み手は再帰で読むので、深さの上限を 1,000 にした（sync・check・doctor の読み手にも効く）。上限が
      無いと、debug の build・8 MB のスタックで深さ 10,000 の入れ子を読むと異常終了した（5,000 は読めた）。
    - 変えないもの — 読めない payload を判定せずに通す契約（空の stdin・UTF-8 でないバイト列・BOM は通し、object でない JSON は
      1 で終わる）。
    - 却下した案 — 読めない payload を deny にする案。判定の module の外に止める判定が増え（→
      [hook は止める側と止めない側に分ける / 止める権限は 1 か所に閉じる](../src/agents_harness/docs/hooks.md#止める権限は-1-か所に閉じる)）、
      対の無い surrogate を含むだけの無害なコマンドや空の stdin でも止まり、理由に代わりのコマンドを書けない。
    - 判定表 — crates/agents-harness/tests/hook_guard.rs の `raw_payload_rows`（payload を文字列のまま stdin に渡す。行は
      tests/guard_table の `RAW`）と、pyjson の `serde_value`・`load` の単体テスト（読み方・深さの上限の対）。

- crate の置き場と toolchain

  - 決定 — ルートに Cargo の workspace（ルートの Cargo.toml）を置き、バイナリの crate は crates/agents-harness/ に置く。Cargo.lock は
    追跡し、target/ は ignore する。
  - 決定 — Rust の toolchain は mise で入れる。このリポジトリだけの道具の宣言（届けない）として、mise の conf.d に別の
    ファイルを置き、rust（バージョンと targets）・zig・cargo-zigbuild（公開の Release のバイナリ）を宣言する。`[env]` は持たない（信頼の
    要らない `[tools]` だけにする）。mise の rust は rustup ごと CARGO_HOME・RUSTUP_HOME に入れる（実測 R-4）。
  - edition は 2024。

- 実装の置き場

  - 実装の module は crates/agents-harness/src/ の下にあり、判定表は crates/agents-harness/tests/ の統合テストと、crate の
    単体テストである。module の割り当ては [src/ の中の割り当て](#src-の中の割り当て) にある。
  - TypeScript の検査器（code/・deps/）は TS のまま bun で起動する（下の「データの同梱」）。

- データの同梱

  - 決定 — 届けるデータ（文書・役割文・skill・配線・githooks・bootstrap・届ける一覧と道具の宣言の toml・package.fragment.json・
    TS の検査器）は、バイナリに同梱する（include_dir の crate）。正本は src/agents_harness/ の下に置き、Rust の build がそこを
    読む（2 つの写しを持たない）。
  - 決定 — TS の検査器（exports・cycles・mocks・deps・size）は、起動するときに同梱の .ts（code/・deps/ と、それらが import する
    _lib/ の .ts）を、バイナリのバージョンごとの cache の置き場（環境変数 XDG_CACHE_HOME の置き場、無ければ HOME の下の .cache の下の
    agents-harness/<バージョン>/）に書き出し、`bun <書き出した入口> <引数>` を exec する（[docs/decisions/languages.md / TypeScript の検査器は同梱の .ts をバージョンごとの cache に書き出して bun で起動する](./decisions/languages.md#typescript-の検査器は同梱の-ts-をバージョンごとの-cache-に書き出して-bun-で起動する)）。
    - 中身が違うファイルだけを書き直す（開発用の build はバージョンが同じでも中身が変わる）。一時ファイルから rename するので、並んで
      起動しても壊れない。
    - bun は宣言したバージョン（mise）を先に見て PATH に落とす。無ければ入れ方を出して 127。`--help` は bun を要らず、
      一行説明と、`crates/agents-harness/src/node_checks/help.rs` が持つ検査器の説明を出す。
    - clone のルートの node_modules を `NODE_PATH` の先頭に足して渡す（実測 R-14）。
    - bun は `--no-install` で起動し、typescript を import する検査器（exports・cycles・mocks・size）は起動する前に typescript のバージョンを見る（実測 R-15。[docs/decisions/languages.md / typescript を要る検査器は bun を起動する前にバージョンを見る](./decisions/languages.md#typescript-を要る検査器は-bun-を起動する前にバージョンを見る)）。
    - 入口から相対の import をたどった先が全部同梱されていることは、crate の単体テスト（src/node_checks.rs）が見る。doctor の
      C16〜C19 は、検査を実際に回して終了コードで判定する（→ [docs/decisions/doctor.md / doctor は Node の検査を実際に回して終了コードで判定する](./decisions/doctor.md#doctor-は-node-の検査を実際に回して終了コードで判定する)）。
  - 根拠（実測 R-2）— 試験用の crate で、include_dir・toml・serde_json・regex の crate と子プロセスが、全部の target で build でき、
    linux で動いた。
  - 決定 — 届けるデータの置き場（src/agents_harness/）は、crates/agents-harness/ の下へ移さずに保留にした
    （[docs/decisions/architecture.md / 届けるデータの置き場は移さず、定数を 1 か所にする](./decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする)）。
    - 移して得られるもの — 名前がそろい、Rust のコードを持たないルートの src/ が無くなる。crate の中に置けば build.rs が crate の外を
      読まなくなるが、crate は publish = false で配布は GitHub の Release なので、crate の中に閉じることの実利は小さい。
    - 移さない理由 — 移す時点に次の 3 つの危険があり、どれにも専用の手当てが要る。加えて、名指しが多く（2026-10-04 の main 8fcd664
      で、`git grep -l src/agents_harness` が 145 ファイル、`git grep -o src/agents_harness` が 1,080 箇所）、開いている branch の
      全部で rebase の衝突を起動する。
      1. bootstrap はルートを自分の位置から 3 階層上として求める。このリポジトリの src/agents_harness/bin/ と派生リポジトリの
         .agents/harness/bin/ がどちらも 3 階層なので、同じファイルで両方に着く。届けたファイルは同梱と一致するかを doctor の T10 が
         見るので、2 つの変種は持てない。crates/agents-harness/data/ では 4 階層になり、ルートの求め方を変える必要がある。
      2. このリポジトリで PATH から起動する harness はユーザの mise の global のバージョンで、役割文・機能の登録簿・台帳・git の hook の
         置き場のパスをそのバージョンのコードに持つ。移した後のバージョンを release して global をバージョンアップするまで、そのバージョンの restart と start が役割文を
         見つけられず、doctor が登録簿を読めない。
      3. 動いているセッションの hook の配線（.claude/settings.json と .agents/hooks.json の command）と、clone ごとの
         core.hooksPath が今の置き場を指す。pull した後、セッションが配線を読み直すまで hook を起動できず、guard が止めずに通る
         おそれがある（セッションが配線を読み直す時機と、無い置き場を指す core.hooksPath での git のふるまいは測っていない）。
    - 再開の条件 — 開いている branch が少なく、続けて release を打てるとき。移す先は crates/agents-harness/data/ にする（data.rs と
      OUT_DIR/data に名前がそろい、名指しの頭が crate のソースの名指し crates/agents-harness/src/… と重ならない）。1 本の Issue で、
      git mv・名指しの置換・build.rs・bootstrap のルートの求め方・symlink・配線・githooks.rs の `PREVIOUS_HOOKS_DIRS` への今の
      置き場の追加・今の bootstrap のパスに 1 バージョンだけ残す転送の sh（bootstrap の名前を替えたときの前例。[docs/decisions/delivery.md / 届ける bootstrap の名前は CLI と分けて bootstrap にする](./decisions/delivery.md#届ける-bootstrap-の名前は-cli-と分けて-bootstrap-にする)）を同時に入れ、直後に release して global をバージョンアップする。
      届けない同梱物を届けた文書の中で名指す頭（delivery/rewrite/references.rs の `PACKAGE_NAME`）は論理名として残し、派生リポジトリの文面を変えない。
    - 置き場を名指すコードは、crates/agents-harness/src/data.rs の `PACKAGE_DIR`・`PACKAGE_PREFIX` と、定数のパスを組む
      macro の 1 か所にまとめた。build.rs と bootstrap（sh）は crate の module を読めないので、同じ値を自分で持つ。文書への参照
      （コードから文書を指す名指しと、文面の参照の印）・書き換えない箇所の表（delivery/rewrite/keeps.rs の `KEEP_SECTIONS`・`KEEP_SPOTS`。文書の
      文面の記録で、置き場とずれると `stale_keeps` が空でなくなり、単体テストの `bundled_docs_rewrite_cleanly` が落ちる）・過去のパスの記録（githooks.rs の
      `PREVIOUS_ENTRY_MARKS`）は、まとめずにそのまま書く。

- 判定表

  - 決定 — Rust の判定表は crates/agents-harness/tests/ の統合テストにし、build したバイナリ（cargo が統合テストに渡す実行ファイルのパス）を
    起動して、出力・終了コード・clone の変化で見る。落ちる例と落ちない例を対で持つ。
  - 組み方の部品は crates/agents-harness/tests/common にある。閉じた mise の形（MISE_*_DIR・MISE_OFFLINE=1・installs に置いた
    バイナリ）を使う。置き場の形は、installs の下の github-vaduz-agents-harness の、tag の名前（頭の v を外した名前）のディレクトリの直下の harness。
  - 決定 — `check --harness`（このリポジトリの commit 前の検査）は、判定表を 1 本ずつ工程にし、cargo test の 1 つの
    テストとして起動する。このリポジトリでだけ回るので、cargo は開発用の mise の宣言から引く。

- bootstrap と conf.d

  - 決定 — conf.d の行は `"github:Vaduz/agents-harness" = "<tag>"`。bootstrap は道具の名前を `github:Vaduz/agents-harness` にし、
    `mise where` の置き場の直下の harness を exec する（github backend は tar.gz の直下をそのまま置く。実測 R-5）。mise の自動導入と
    止め方は、[mise による配布と bootstrap](#mise-による配布と-bootstrap) のとおり。
  - 決定 — conf.d に書く値は、tag の文字列のまま（`v1.0.0`）にする。mise は v の付いた値も付かない値も同じ Release に
    解き（先に v の付いた tag を引く）、置き場のディレクトリの名前と `mise current` の答えは v を外した形（1.0.0）になる。conf.d の
    固定と入ったバージョンを比べる判定（doctor の T13 など）は、頭の v を外して比べる（実測 R-8）。
    - 固定を書く口は 3 つ（セッションの開始時の自動のバージョンアップ・`sync --to`・init）で、どれも `pin::version::tag_form` で書き形をそろえる
      （数字で始まるバージョンの頭に v を足す。[docs/decisions/sync.md / conf.d の固定のバージョンは tag の名前（v 付き）にそろえて書く](./decisions/sync.md#confd-の固定のバージョンは-tag-の名前v-付きにそろえて書く)）。github backend の `mise latest` は v を外して答える
      （1.0.2。輸出元のリポジトリでの実測、2026-10-04）ので、そろえないと、自動のバージョンアップと tag を省いた `sync --to` が v の無い形を
      書き、tag を渡した `sync --to` と init は v 付き（v1.0.2）を書く。複数の clone のバージョンアップの commit が固定の 1 行だけ違い、
      rebase で落ちずに衝突した（同じ実測）。release-check は v の付いた tag しか作らないので、v を足しても別の Release を指さない。
    - そろえる箇所は `pin::mise::latest` の戻り・`pin::files::write_version`・`sync --to` の入口・init の使うバージョンの 4 つ。`sync --to` の `--check`
      と init の「変わらない」の判定も、そろえた形と今の固定の文字列を比べる。
    - 同じバージョンで書き形だけが違う固定（v1.0.2 と 1.0.2）は、自動のバージョンアップでは書き直さない。バージョンアップの commit が衝突するのは別々の clone が
      同じバージョンへバージョンアップするときだけなので、3 つの口が同じ形を書けば足り、次のバージョンへのバージョンアップで 1 度にそろう。`sync --to <同じバージョン>` と init は
      書き直す（`--check` は 1）。
  - 決定 — prerelease のバージョン（頭の v と数の並びの直後に `-` が続くバージョン。v1.0.0-rc.1）は固定に使わない
    （[docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）。mise は prerelease のバージョンを、install では頭の v を外した名前の置き場に入れるが、conf.d の値は v を残した名前の置き場に
    結び付けるので、届けた bootstrap のバージョンなしの `mise where` が入っていないと答え、harness を起動できない（実測 R-13）。
    - `sync --to <tag>`（`--check` でも）・init（`--version`・テンプレートの固定・今の固定のどこから来たバージョンでも）は、
      prerelease のバージョンを理由を出して 1 で拒み、何も書かず、mise も起動しない。conf.d を書く口（`pin::files::write_version`）も書かない。
      判定は `pin::version::prerelease_refusal` の 1 か所。自動のバージョンアップは、最新が prerelease ならバージョンアップしない。
    - release-check は prerelease の名前を受け続ける。rc は資産と導入の確認（`mise install github:Vaduz/agents-harness@<rc>`）に
      限る（下の「Release の資産と Organizer の手順」）。
    - 判定表が手で置く置き場は、mise の install と同じく頭の v を外した名前にする（tests/common の `ClosedMise::place`）。
  - 決定 — mise の集約先（mise-versions.jdx.dev）への問い合わせを止める（[docs/decisions/sync.md / mise の versions host への問い合わせを止め、private の名前を送らない](./decisions/sync.md#mise-の-versions-host-への問い合わせを止めprivate-の名前を送らない)）。新しい mise
    （2026.9.17）は、github backend の道具を入れる前に、リポジトリ名と tag をそこへ問い合わせる（実測 R-12）。派生リポジトリが private の道具を
    宣言していると、その名前が外へ出る。mise の設定
    use_versions_host を false にする形を 3 つ重ねる。どれも、効く範囲がほかで覆えない。
    - 届けた bootstrap が `MISE_USE_VERSIONS_HOST=false` を export する（`unset PYTHONPATH` と同じ行。行数は変えない）。bootstrap
      自身の mise where・install と、bootstrap が起動する harness とその子に効く。
    - harness は、process の頭で同じ変数を環境に置く（`pin::mise::keep_versions_host_off()`）。mise を起動する箇所ごとに付けず、全部の子に
      受け継がせる。ユーザのグローバルの CLI（mise の shim）から起動した init・`sync --to` は bootstrap を通らないため。
    - README の導入の手順で、ユーザのグローバルの設定（`mise settings set use_versions_host false`）を `mise use -g` の前に案内する。
      `mise use -g`・`mise upgrade` と、ユーザがリポジトリの中で手で打つ mise に効くのはこれだけで、ハーネスはユーザの設定を書かない。
    - 届ける道具の宣言（.config/mise/conf.d/harness-tools.toml）には `[settings]` を書かない。プロジェクトの設定ファイルに
      `[settings]` が在ると、mise はそのファイルの trust を求め、trust していない clone では mise where・mise ls が 1 で終わる
      （2026.8.10 と 2026.9.17。実測 R-12）。届けた bootstrap が harness を起動できなくなるため。届ける中身が [tools] だけで
      あることは判定表（crates/agents-harness/tests/lib_delivery.rs）が見る。バージョンの固定（agents-harness.toml）にも同じ理由で書かない。
    - ユーザの環境の値（true）も上書きする。
  - 決定 — guard-cases の固有の判定表はデータの形（TOML）にする。
    - 置き場は `.config/agent-harness-cases.toml`（派生リポジトリの持ち物の seed。sync は上書きしない）。表は `[[config]]`
      （Claude の経路）・`[[codex]]`（`agent=codex`）・`[[owner]]`（持ち主の印の行）の 3 つ。
      config と codex の行は `expect`（allow・ask・deny）と `command`、owner の行は `expect`・`owner`（true・false・"other"）・
      `command`・`description` と省いてよい `config`（その行の仮リポジトリの設定。省けば最上位の `owner_config`）。
    - 文字列の中の `${guard.<キー>}` と `${guard.<キー>[<番号>]}` が、その clone の `[guard]` の値（既定値を含む）を引く。文字列は
      そのまま、配列は TOML の配列の書き方で埋める。文字どおりの `${` は `$${` と書く。知らないキーや範囲の外は「表の形が違う」で
      止める（1）。知らない表と行のキーも「表の形が違う」で止める（綴りの誤りが既定へ黙って落ちないため）。
  - 決定 — init・`sync --to`・install は、入っていれば mise install を呼ばない（[docs/decisions/sync.md / mise に置き場が在るときは mise install を呼ばない](./decisions/sync.md#mise-に置き場が在るときは-mise-install-を呼ばない)）。入っているかは、`mise where` が
    置き場を返し、その直下の harness を起動できるかで見る。github backend では、v の付いた固定に対して、入っている置き場（v を外した
    名前）が在っても mise install が取得に行き、ネットワークの無いマシンでは 1 で終わる（実測、mise 2026.8.10）。入っていない
    バージョンの `mise where` は、ネットワークの無い閉じた mise でもすぐ理由つきで 1 を返す（実測、lib_pin の組で全体 0.22 秒）。
  - ハーネスのリポジトリの開発用の分岐は、cargo が build した target/ の下の
    harness（無ければ cargo build を案内して止める）に切り替える（[docs/decisions/devtools.md / 開発用の分岐は build 済みの target/debug/harness を起動する](./decisions/devtools.md#開発用の分岐は-build-済みの-targetdebugharness-を起動する)）。
  - 実測（mise 2026.8.10）— github backend の `mise where` は、prerelease の語の付くバージョン（v1.0.0-rc.1・-alpha・-beta.2・-pre）
    では、頭の v を残した名前の置き場だけを引き、v を外した名前の置き場は引かない。`-` の付かないバージョン（v1.0.0）と v1.0.0-probe は
    どちらの名前でも引ける。install は v を外した名前に入れるので、prerelease のバージョンは固定に使えない（実測 R-13）。
  - 根拠（実測 R-5）— tag の明示（conf.d の固定でも）なら、公開から 24 時間以内でも prerelease でも入る。一覧（ls-remote）には
    prerelease は出ず、24 時間以内の Release は minimum_release_age で隠れる。clone の中の `mise where`（バージョン無し）が固定の置き場を
    返し、where と exec は 10 回の平均で 20 ミリ秒。照合は GitHub の API の資産の digest（sha256）で、checksums.txt は使わない。

- doctor の置き場の見方

  - 決定 — 固定したバージョンの置き場は、`mise where` の置き場の harness の実在と、その `version` の答えで見る。守り B
    （`mise bin-paths` で harness を持つ道具が 1 つだけか）は、名前を harness にして続ける。

- CI

  - 決定 — Rust のテストは CI で回さない。このリポジトリに検査の workflow を置かず、検査は commit 前の hook が手元で回す
    （[docs/decisions/release.md / このリポジトリの CI ではテストを実行せず、検査の workflow を置かない](./decisions/release.md#このリポジトリの-ci-ではテストを実行せず検査の-workflow-を置かない)）。
    Release の資産は手元で作り、tag の push で起動する workflow は置かない。GitHub Actions に残すのは、macOS の runner で
    Release の資産を展開して起動を確認する workflow だけである（下の「Release の資産と
    Organizer の手順」。[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。macOS の資産も cargo-zigbuild で作る。macOS の開発機でも同じ release-assets を使う。

- Release の資産と Organizer の手順

  - 決定 — 資産は「harness-（target の名前）.tar.gz」（直下に harness と、LICENSE・THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html。aarch64 の Linux は GLIBC-START-SOURCE.txt も。所有者 0/0。[docs/decisions/release.md / Release の資産に第三者のライセンスの表示を入れる](./decisions/release.md#release-の資産に第三者のライセンスの表示を入れる)）。Linux は glibc への動的リンク
    （x86_64・aarch64 の gnu。`GLIBC_VERSION` が固定したバージョン以上の glibc で動く。名前に glibc のバージョンは入れない）、macOS は apple-darwin を arch 別に作る。
    対象と glibc のバージョンは release-assets の TARGETS と GLIBC_VERSION が正本。musl の資産は置かない。glibc のバージョンを固定する理由と、
    失うもの（静的リンク・glibc の無い Linux・固定したバージョンより古い glibc）は、[docs/decisions/release.md / Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](./decisions/release.md#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)。
    universal2 は置かない（mise は arch ごとに選ぶ）。
  - 決定 — release-check は Cargo.toml の version と tag の照合を行う。
  - 決定 — release-check は semver の prerelease を付けた名前（`v1.0.0-rc.1`）を受ける。rc の tag でもバージョンは
    tag に揃え（Cargo.toml は 1.0.0-rc.1）、rc の build の `harness --version` が後の v1.0.0 の build と見分けられるようにする。
    既存の tag より新しいかは semver の順で比べ、数の並びが同じなら prerelease の無いほうが新しい。
  - 手順 — バージョンの数字を進める（Cargo.toml）→ release-check → tag を打って push → Organizer が tag の commit の clean な clone で
    `release-assets <tag>` を回し（build と tar.gz と .sha256。下の決定）、3 つの tar.gz を draft の Release に付けて API の digest を
    .sha256 と照らす → notes を付けて公開する（`gh release edit <tag> --draft=false --notes-file <file>`。名前に prerelease の識別子が付く
    tag は prerelease のまま Latest にしない。付かない名前の tag は `--latest`）→ Linux と macOS のマシンで
    `mise install github:Vaduz/agents-harness@<tag>` と `version` を確認する。コマンドは docs/development.md の「バージョンと tag」にある。
  - 決定 — Release の資産の build と Release の作成は、GitHub Actions で行わない。Release の公開で起動する workflow
    （`.github/workflows/smoke-macos.yml`）は、公開した後のリポジトリでだけ、macos-15 で aarch64-apple-darwin の資産を展開して
    `version` と `doctor --json` を確認する。[docs/decisions/release.md / Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](./decisions/release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)。
  - 決定 — 資産は開発用の下位コマンド `release-assets <tag>`（devtools。[docs/decisions/release.md / Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする](./decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする)）で作る。build の前に作業ツリーが
    clean で、手元の tag の commit が HEAD と同じで、build の道具（zig と cargo-zigbuild。.config/mise/conf.d/rust-dev.toml）を
    起動できることを見る。対象の target を `mise exec -- cargo zigbuild --release --locked` で build し、すべて build できてから、
    clone の target の下の release-assets/（tag の名前）/ に、tar.gz と、sha256sum の形の .sha256（Release には付けない手元の記録）を書く。
    ustar は Rust で書き、`gzip -n -9` で圧縮する（Rust の依存を足さず、GNU tar に依存しない）。書いた後に ustar の見出しを読んで、harness（0755）と表示のファイル（0644。aarch64 の Linux は 4 つ、ほかは 3 つ）だけ・所有者 0/0・
    時刻・中身を確認し、このマシンの OS と arch の tar.gz を展開した harness の `--version` を tag のバージョンと照らす。合わなければ書いた資産を消す。
    tag を打たずに確認するときは `release-assets <名前> --no-tag`（HEAD から作り、バージョンは照らさない）。tag が無いときに HEAD へ黙って
    切り替えない。手順の詳細は [docs/development.md / バージョンと tag](./development.md#バージョンと-tag)。
  - 決定 — v1.0.0 のようなバージョンを公開する前に、確認用の rc の tag（v1.0.0-rc.1）で Release を作り、prerelease にする
    （Latest にしない）。rc の Release で確認するのは、資産と導入（`mise install github:Vaduz/agents-harness@<rc>` と `harness version`）だけ
    にする。mise は tag を明示すれば prerelease も入れる（実測 R-5）が、prerelease のバージョンは固定に使えない（実測 R-13）。
  - 根拠（実測 R-2）— Linux から cargo-zigbuild で linux-musl の 2 つも apple-darwin の 2 つも build できた（1 つ 15〜24 秒）。
    aarch64-apple-darwin には ad-hoc の署名が付く（minos 13.0）。mac で起きるかは macOS の開発機で release-assets の実行確認と mise の導入確認を行う。

- check --harness の工程の一覧と点検

  - 決定 — `check --harness` の工程の一覧の正本は、Rust の表（checks の harness。crates/agents-harness/src/checks/harness.rs）に
    ある。中身は、cargo test の工程（判定表の束ごと。lane は rust。mise が無いマシンでは回していないと出して通す）と、
    自分の実行ファイル（`check` を起動した実行ファイル）の docs・markup・claims（lane は docs、docs_only）・origin・doctor・lint・ts-syntax。
  - 決定 — 点検は判定表を起動しない。ハーネスのリポジトリの分岐の項目 T02・T06・T07・C03・C07・C11・C21 は、判定表を起動せず、
    判定表のファイルとそれを回す `check --harness` の工程を evidence に出す。対応は T02 → tests/doc_common.rs・
    T06 → tests/doc_markup.rs・T07 → tests/doc_claims.rs・C21 → tests/doc_docs.rs、C03 →
    src/skill/frontmatter.rs の単体テスト、C11 → tests/hook_session_title.rs・C07 → tests/hook_guard.rs。どれもテストの工程が回す。
    パスは crates/agents-harness/ の下。
    - 動作の欄 — 判定表の結果を外す。判定表の結果だけで決まっていた C07 は、この clone では確認しない unknown にし、回す工程を理由
      （notCheckedHere）に出す（回す必要のある検査なので n/a にはしない。checks.md の「4 つの値」）。設定の欄は、判定表のファイル（tests/hook_guard.rs）が在るかを見る。
      ほかの 6 項目は、動作の欄に検査器を実際に動かした結果（T02 の知らないキー・T06 の記法の検査・T07 の対象の件数・C21 の
      文書の検査・C03 の frontmatter の検査・C11 の仮の dirty clone の知らせ）も含むので、n/a にはせず、その結果で決める（n/a に
      すると、このリポジトリでそれらを見るものが無くなる）。
    - 根拠 — 判定表は `check --harness` の rust の lane が回す。点検が同じ判定表を起動すると（`mise exec -- cargo test --test <名前>`）、
      cargo の錠を rust の lane と取り合って遅くなる。
    - 派生の clone の分岐は、判定表が届かないことを `casesNotRun` に出す。
  - 決定 — 文書の検査が Rust のソースを読むのは、このリポジトリの設定（.config/agent-harness.toml の [docs] の 4 つの拡張子の一覧に
    rs を足した値）だけにする。既定には足さない。派生リポジトリの設定の雛形は既定を注釈で写していて、既定を変えると
    doctor の T09 が派生リポジトリで落ちるため。
  - 決定 — doctor の T10 の evidence の repoCases（`CASES_REL`）は、guard-cases が読む `.config/agent-harness-cases.toml` と同じ値を使う。定義は
    `crates/agents-harness/src/agents/guard_cases.rs` の 1 か所で、doctor の T の群（agents/doctor/t）はそれを `use` して読む
    （[docs/decisions/architecture.md / 固定のパスのリテラルは定数 1 か所にし、ハーネス自身の定数は判定が参照してよい](./decisions/architecture.md#固定のパスのリテラルは定数-1-か所にしハーネス自身の定数は判定が参照してよい)）。

- 未決（実装の Issue で測る・決める）

  - 分類器が permissions.allow の規則（`Bash(harness <サブコマンド>:*)`）を通すか（[mise による配布と bootstrap](#mise-による配布と-bootstrap) の未決から引き継ぐ）。

- 実測の条件

  2026-10-01。Ubuntu 24.04.4（WSL2）・mise 2026.8.10・rust 1.98.1（mise の rust）・zig 0.15.2・cargo-zigbuild 0.23.4・curl 8.5.0。mise の
  設定・data・cache・state と CARGO_HOME・RUSTUP_HOME は、全部 tmp/ の下の作業ディレクトリに閉じ、ユーザの mise・cargo・`~/.local/bin`
  には触らなかった。試験用の Release（tag probe-121。prerelease・Latest にしない。実測の後に消した）を Organizer が置いた。

  - 実測 R-1 — `mise install ubi:Vaduz/agents-harness@v0.3.2` が ubi の非推奨の警告を出した。`github:Vaduz/agents-harness` は同じ一覧と
    資格情報の扱いで、警告を出さなかった。private の Release の一覧は、GITHUB_TOKEN か HOME の gh の設定（hosts.yml）のどちらか
    一方で取れ、どちらも無いと 404。追記（派生リポジトリの Organizer の実測、2026-10-02。mise 2026.8.10・
    jdx/mise-action@v4）— mise は MISE_GITHUB_TOKEN を GITHUB_TOKEN より先に読む。mise-action は既定でその workflow 自身の
    token を後の工程の MISE_GITHUB_TOKEN に書き出すので、工程の env の GITHUB_TOKEN に secret を渡しても workflow 自身の token が
    使われ、Release の資産を取れなかった。工程の env の MISE_GITHUB_TOKEN に渡す形で取れた（CI での渡し方は
    [設定を埋める / 言語と GitHub と文書](../src/agents_harness/docs/configuration.md#言語と-github-と文書)）。
  - 実測 R-2 — 試験用の crate（include_dir・toml 0.9・serde_json・regex・子プロセスの git）を、cargo-zigbuild で x86_64・aarch64 の
    linux-musl、x86_64-linux-gnu.2.17、aarch64・x86_64・universal2 の apple-darwin に build できた（1 つ 15〜24 秒。strip と lto で
    1.7〜2.1MB）。musl は静的リンク。git を起動しない起動は 0.74 ミリ秒。`| head` で Broken pipe の panic が出た。
  - 実測 R-4 — mise の rust の宣言（バージョン 1.98.1 と targets）で、rustup ごと 10 秒で入り、targets も足された。zig と cargo-zigbuild
    （公開の Release のバイナリ）は 18 秒。
  - 実測 R-5 — probe-121 の 4 つの資産のうち、linux-x64 では mise が x86_64-unknown-linux-musl の資産を選んだ。tag の
    明示で 2.2 秒で入った。private なので、ブラウザの URL ではなく API の資産の endpoint から取った。置き場は
    installs の下の github-vaduz-agents-harness/probe-121/agents-harness（bin/ は挟まらない。当時のバイナリの名前）。
  - 実測 R-7 — 試験用の crate で、変更の無い cargo build を 10 回打った平均。cargo を直接起動して 23 ミリ秒、mise exec 経由で 192 ミリ秒。
  - 実測 R-8 — v の付いた試験用の tag（v0.0.0-probe121。prerelease・Latest にしない。実測の後に消した）を Organizer が置いた。
    conf.d に `"v0.0.0-probe121"` を書いた clone でも `"0.0.0-probe121"` を書いた clone でも、mise は `releases/tags/v0.0.0-probe121` を引いて入れ、
    置き場の名前は installs の下の github-vaduz-agents-harness/0.0.0-probe121（隣に 0・0.0・latest の symlink）、`mise current` の答えは
    0.0.0-probe121 だった。ls-remote には出なかった（prerelease）。
  - 実測 R-9 — guard が `git add -A` を deny するまでの時間（この clone で 20 回の平均。32 コアの WSL2・rust 1.98.1。toolchain は
    mise の既定の置き場）。release の build（x86_64-unknown-linux-gnu）で 1.8 ミリ秒、debug の build で 7.8 ミリ秒。どちらも
    bootstrap の `mise where` の分は含まない。派生の clone で bootstrap と `mise where` を含めた guard は 13〜20 ミリ秒
    （bootstrap が conf.d の固定のバージョンを `mise where` に渡す決定（[docs/decisions/sync.md / bootstrap は conf.d の固定のバージョンを mise where に渡す](./decisions/sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す)）の前の調査。v1.1.0 の Release の実行ファイル。
    固定だけの clone と、宣言した道具が全部入っている clone。同じ実行ファイルを直に起動すると 2.1 ミリ秒）。
  - 実測 R-10 — ハーネスのリポジトリの開発用の分岐（2026-10-01、このマシン。ほかの Worker が並んで走っている状態）。変更の
    無い cargo build（10 回の平均）は、rustup の cargo を直接起動して 165 ミリ秒、mise exec 経由で 470 ミリ秒、mise の shim で
    570 ミリ秒（試験用の crate の実測 R-7 より大きい）。古さの確認（find -newer。入力 237 ファイル）は 1.6 ミリ秒。ソースを 1 つ
    触った後の差分 build（mise exec）は .rs で 1.37 秒、src/agents_harness の .md で 1.25 秒。release の build は debug の後から
    44 秒（4.7MB。debug は 61MB）。試作の bootstrap 越しの時間（20 回の平均）は、guard の deny が 11 ミリ秒、CLI の version が
    5 ミリ秒（どちらも開発用の分岐の値で、`mise where` を通らない。派生の clone の基準は実測 R-9 の 13〜20 ミリ秒）。触った直後の
    CLI の 1 回は差分 build を含めて 1.1 秒。cargo build は、入力の置き場に追跡していないファイルが増えたときも実行ファイルを
    作り直す（作り直した後の find は何も返さない）。
  - 実測 R-11 — release-assets の資産の再現性（2026-10-01、このマシンの WSL2。GNU tar 1.35・gzip 1.12・zig 0.15.2・
    cargo-zigbuild 0.23.4・rust 1.98.1）。この clone を写した一時の clone で `release-assets v1.0.0-rc.1 --no-tag` を 2 回回し、
    2 回目の前に 2 つの target の build の置き場を消した（build し直し）。2 つの tar.gz の sha256 は 2 回とも同じだった。build は
    1 つ 54〜60 秒、全体で 1 分 49 秒。tar.gz は x86_64 が 2.2MB（中の harness は 5.2MB）、aarch64 が 2.0MB（4.4MB）。GNU tar で
    読むと、どちらも直下に harness の 1 本・-rwxr-xr-x・0/0・時刻が commit の時刻で、展開した x86_64 の harness は `--version` に
    答えた。先立って、別々の target の置き場で x86_64 の実行ファイルを 2 回 build しても sha256 は同じだった。
  - 実測 R-12 — mise の集約先への問い合わせ（2026-10-01、このマシンの WSL2）。mise.run から入れた mise 2026.9.17 と、ユーザの
    mise 2026.8.10 を、設定・data・cache・state・HOME・XDG を一時ディレクトリに閉じて起動した。要求は閉じた port（127.0.0.1:9）の
    proxy（HTTPS_PROXY ほか）で止め、マシンの外へ出していない。`MISE_VERBOSE=1` で、conf.d に `v1.0.0-rc.1` を固定した clone の
    `mise install github:Vaduz/agents-harness@v1.0.0-rc.1` が試みた URL を数えた。
    - 2026.9.17 で何も無い場合: 集約先の 2 つの URL（releases/v1.0.0-rc.1 と releases?page=1）を試みた（proxy で止まるので、
      再試行を含めて要求の行は 20）。api.github.com の行は 16。
    - 2026.9.17 で変数 `MISE_USE_VERSIONS_HOST=false`・trust した clone のプロジェクトの conf.d の `[settings]`・グローバルの設定・変数を
      export した bootstrap の経由: 集約先は 0 回。api.github.com の行は 16 のまま。
    - 2026.8.10: 何も無い場合も 0 回。use_versions_host は読み、trust した clone のプロジェクトの conf.d の値を `mise settings get` で
      false と答えた。
    - trust していない clone（閉じた state を新しく作った clone）の conf.d に `[settings]` を足すと、どちらのバージョンも「Config files in … are not
      trusted」で、`mise where`・`mise ls --current` が 1 で終わった。`[tools]` だけの conf.d では trust を求めない。
    - `mise settings set use_versions_host false` は、どちらのバージョンでもグローバルの設定（閉じた MISE_GLOBAL_CONFIG_FILE）に
      `[settings]` の 1 行を書いた。
    - 2026.9.17 を一時ディレクトリに入れた後、ユーザの mise の置き場（~/.config/mise・~/.local/state/mise・~/.local/share/mise・
      ~/.cache/mise）に変わったファイルは無かった。
  - 実測 R-13 — prerelease のバージョンの置き場の食い違い（v1.0.0-rc.1 の確認、agents-harness3、2026-10-01）。
    mise 2026.8.10 と 2026.9.17 のどちらも、`mise install github:Vaduz/agents-harness@v1.0.0-rc.1` は頭の v を外した名前の置き場
    （installs の下の github-vaduz-agents-harness/1.0.0-rc.1）に入れた。conf.d に `"v1.0.0-rc.1"` を固定した clone では、届けた
    bootstrap のバージョンなしの `mise where github:Vaduz/agents-harness` が not installed を返し、harness を起動できなかった（guard が全部を
    止め、doctor も起きない）。`@<tag>` を付けた `mise where` は、バージョンの一覧の cache で解けて引けた。prerelease でないバージョン（固定
    v1.0.0・置き場 1.0.0）は、ネットワークに出ない実験で、どちらのバージョンでも bootstrap が起きた。
  - 実測 R-14 — TS の検査器と node_modules（2026-10-01、このマシンの WSL2。bun 1.4.2）。typescript を node_modules に入れた
    仮の Node の clone（bun の導入の cache は一時ディレクトリに向けた）で、検査器の .ts（code・deps・_lib）を clone の外の置き場から起動すると、
    exports は「Cannot find package 'typescript'」で 1 になった。同じ置き場から
    `NODE_PATH=<clone>/node_modules` を付けて起動すると解けて、1 件の未使用の export を正しく出した。clone の node_modules/.cache の下に
    置いても解けた。deps は typescript を import しないので、どの置き場からも動いた。
  - 実測 R-15 — clone に typescript が無い・7 系のときの TS の検査器（2026-10-04、このマシンの WSL2。bun 1.4.2。debug の build の
    1.1.0。HOME・XDG_CACHE_HOME・BUN_INSTALL_CACHE_DIR を一時ディレクトリに向け、registry に届く形）。
    - clone に node_modules が無いと、exports は bun の自動の導入で typescript 7.0.2（registry の latest。2026-07-08 公開）を
      BUN_INSTALL_CACHE_DIR に入れ、code/repoScan.ts の「TypeError: ts.parseConfigFileTextToJson is not a function」で 1 になった。
    - 同じ入口を `bun --no-install` で起動すると「Cannot find package 'typescript'」で 1 になり、cache に何も書かなかった。
    - clone の node_modules に 5.9.3 か 6.0.3 を入れると exports・cycles・mocks の 3 つとも動き、7.0.2 では 3 つとも TypeError で 1 になった。
      7.0.2 の package の入口（package.json の exports の `.` は lib/version.cjs）は createSourceFile と parseConfigFileTextToJson を
      持たない（5.9.3 と 6.0.3 は持つ）。
    - typescript を引く順は、書き出した入口の祖先の node_modules（その下に 7.0.2 を置くと、NODE_PATH の 5.9.3 より先に引いた）、
      次に NODE_PATH の先頭からだった。
    - typescript-eslint の latest（8.71.0）の peerDependencies の typescript は `>=4.8.4 <6.1.0` だった。

# watch と sessions の設計

`harness watch`（dashboard）と `harness sessions`（生きているエージェントのセッションの一覧）の設計。実装は `crates/agents-harness/src/watch/`
にあり、ユーザ向けの使い方は [docs/dashboard.md / dashboard（harness watch）](./dashboard.md#dashboardharness-watch) にある。
ここには、コードを読むだけでは分からない決定と、その理由・却下した案・実測を置く。キーと既定値は書き写さず、
config の defaults（`section_defaults` の `watch`）が正本である（→ [キーの一覧はコードが正本](../src/agents_harness/docs/configuration.md#キーの一覧はコードが正本)）。

- 範囲と形

  - 決定 — dashboard は Rust で書き、ハーネスの実行ファイルに入れる。bun の実行時は足さない（ハーネスは実行ファイルだけで動く前提を
    保つ。→ [Rust の実行ファイルの形](#rust-の実行ファイルの形)）。理由と却下した案は
    [docs/decisions/architecture.md / dashboard は harness の実行ファイルの中で動かし、セッションの読み手は 1 つにする](./decisions/architecture.md#dashboard-は-harness-の実行ファイルの中で動かしセッションの読み手は-1-つにする)。
    - 却下した案 — TypeScript の dashboard をそのまま同梱して bun で起動する。派生リポジトリに bun が無いマシンで動かず、言語ガードの
      前提と食い違う。
  - 決定 — 画面が見るものを 2 群に分ける。スイッチと既定値が違う。
    - マシンの群（エージェント向け。ハーネスの関心と重なる） — エージェントのセッションの一覧（Claude・Codex）と、その停止と
      再起動・quota のウィンドウの表示と、閉じたウィンドウを開ける送信・CLI（claude・codex）の導入済みのバージョンと最新の
      Release の比較と自動の更新・status ページ・ssh-agent の鍵の有無と追加（起動時に鍵を足すかを尋ねるかは `[watch]` の設定で選ぶ。→ 下の「端末と signal」）・イベントログ（`watch.jsonl`）。既定で on で、`[watch]` が
      空でもこの群だけが動く。
    - clone の群（リポジトリ向け） — origin の fetch と merge・lockfile が動いたときの `<package manager> install`・触れたパスで決める
      dev サーバの再起動・npm script のサーバ（build・pre_start・detached・pid ファイルでの引き継ぎ）・afterPull・pull を拒む
      blocked のパス・access の pane。既定で off（下の「clone の群は既定で off にし、エージェントの clone では拒む」）。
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

- 設定

  - 決定 — `.config/agent-harness.toml` の `[watch]` の節に書く。設定は 1 ファイルの決定と、派生リポジトリが持つものの境界
    （→ [派生リポジトリが持つもの](#派生リポジトリが持つもの)）を保つため、ユーザごとのファイル（ホームの下）は足さない
    （→ [src/agents_harness/docs/configuration.md / 設定は 1 ファイル](../src/agents_harness/docs/configuration.md#設定は-1-ファイル)・
    [dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)）。
  - 決定 — 述語や関数は書けない。再起動の条件は接頭辞の一覧（`restart_paths` と `ignore_paths`。どちらか 1 つだけ書ける）、コマンドで
    動かすサーバは argv の並び（`start`・`stop`・`probe`）にする。タイムゾーンは環境の TZ から取り、設定には持たない。
    - 理由 — Rust はユーザの設定に書かれた式を評価できない。文字列と並びの表なら、doctor の T02 が綴りの誤りを行ごとに見つけられる。
  - 決定 — 設定の雛形（全行コメント）・doctor の未知のキーの判定・英訳の表（`locales/en`）は、節を足す変更が同じ commit で合わせる。
    設定の雛形は template の seed（config の単位）でもあるので、節を足す変更は template の ledger の履歴を通す
    （`template-ledger --check` が止める）。
  - 決定 — 設定の項目の誤りが失うのは、その項目だけ。dashboard は停止せず、項目を除いて理由をイベントログに 1 行出す。

- clone の群は既定で off にし、エージェントの clone では拒む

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

- セッションの読み手を 1 つにする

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

- セッションの再起動は仕組みを 1 つにし、起動の行を出どころで選ぶ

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
  - 得るもの — Codex の会話の id。codex の会話の id は子にだけ渡る変数にしか無いが、codex が開いている rollout（`~/.codex/sessions/…/rollout-*.jsonl`）の
    1 行目の session_meta の行から thread の id を読める。この読み手を共有するので、Organizer の `restart --worker N --resume` が codex の
    ペインでも通る。

- セッションの下に、会話の記録から組む活動の棒を出す（理由と形は
  [docs/decisions/architecture.md / watch の活動の棒は会話の記録から組み、目盛りは busy・idle・無しの 3 つにして、待ちは右端だけが言う](./decisions/architecture.md#watch-の活動の棒は会話の記録から組み目盛りは-busyidle無しの-3-つにして待ちは右端だけが言う)）

  - 決定 — SESSION の節の各セッションに、題と metadata の下の 3 行目として足す。1 目盛りの長さは `[watch] session_tick_minutes`（分。既定 20）で、
    棒の右端が「いま」。目盛りの数は quota の棒と同じく端末の幅で決まる。
  - 決定 — 履歴は、生きているセッションの会話の記録（Claude の jsonl・Codex の rollout）から、初見に 1 回全部読み、以後は追記された分だけ読んで
    組む。棒は `AgentSessionRow` に入れず、panel の別の表（pid が鍵）に持つ。`--once` と `sessions` は何も書かない。
  - 決定 — `--once --json` の各セッションに、棒の元の値（`activity`）を足す。`harness sessions` の出力は変えない。

- quota と CLI のバージョン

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

- 実装の形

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
  - 端末と signal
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

- 外へ出る通信と費用

  - 決定 — マシンの外へ出る通信に上限を置く。usage は 1 分に 1 回まで・status ページも 1 分・Release は 10 分・CLI の更新は Release ごとに 1 回・
    quota のウィンドウを開ける送信は閉じたウィンドウか指定の時刻ごとに 1 回。一覧とそれぞれを止めるキーは
    [docs/dashboard.md / 外へ出る通信](./dashboard.md#外へ出る通信) にある。
  - 決定 — `--once` では、送信も更新も merge も起動せず、作業ツリーにも HOME にも書かない（pull が on の clone では fetch を打ち、
    remote-tracking の ref だけが更新される）。
  - 決定 — token は、その CLI がマシンに書いた credentials から読み、発行元の endpoint にだけ送る。GitHub の token は、GitHub 自身の API と
    このマシンの address だけに送る（`github_api` はリポジトリ自身の設定なので、別の host に送ると、派生リポジトリが自分のサーバを書いて、
    doctor を回した人の token を受け取れてしまう。→ [src/agents_harness/docs/configuration.md / dashboard の設定は [watch] の節に書く](../src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)）。

- 公開パッケージ next-watch の扱い（ユーザの決定、2026-10-16） — agents-harness を公開した後に、公開パッケージ next-watch を archive する。
  それまでは next-watch を並行して保守しない（直しは harness にだけ入れる）。archive の手順（GitHub の archive・npm の deprecate・README の案内）と
  時期は、公開した後に決める。

# 未決の一覧

各節に書いた未決を集める。判断材料はそれぞれの節にある。

- 届けるデータの置き場（src/agents_harness/）を crates/agents-harness/ の下へ移すか（[Rust の実行ファイルの形](#rust-の実行ファイルの形)の
  「データの同梱」の未決）— 今は移さずに保留にした（[docs/decisions/architecture.md / 届けるデータの置き場は移さず、定数を 1 か所にする](./decisions/architecture.md#届けるデータの置き場は移さず定数を-1-か所にする)）。移さない理由・再開の条件・移すときに同じ Issue で入れるものは、
  その項にある。
- `msg!` 由来の module の循環（`config` と `i18n`・`delivery` と `i18n`）を解くか（[src/ の中の割り当て](#src-の中の割り当て)の
  「判断に迷ったもの」）— 意味が 1 方向であることと設計変更の大きさから、今は残した。残る辺と、解くのに要る形は
  その項にある。
- module の間の依存の向きと共有部品の置き場の見直し（[docs/decisions/architecture.md / module の間の依存は、数え方を決めて測り直し、後続の候補に分ける](./decisions/architecture.md#module-の間の依存は数え方を決めて測り直し後続の候補に分ける)）— 測り直し（2026-11-27）で出た候補（`watch` の共有部品を crate の直下へ・`core` から `watch` の `io`・`cli` を読む 2 本・状態の置き場の規則・セッションの状態の語彙・役割の決め方・生きているセッションの読み）は、後続の Issue を切ってから直す。向きの検査を全 module へひろげるのは、`core` から `watch` を読む 2 本を直した後。
- agents-harness の Release の資産に attestations を付けるか（[バージョンの固定と導入](#バージョンの固定と導入)の
  「CI で取る形」）— 今は付けておらず、mise の確認は attestations が無いという結果（404）を返して通る。付けるなら、
  手元の手順に attestations を付ける工程を足し、job の token で mise の確認が通ることを確認する。
- 公開パッケージ next-watch を archive する時期と手順（[watch と sessions の設計](#watch-と-sessions-の設計)の
  「公開パッケージ next-watch の扱い」）— agents-harness を公開した後に archive することは 2026-10-16 に決まった。時期と手順は、
  公開した後に決める。
