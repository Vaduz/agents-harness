# ハーネスのインストール

[English](./en/install.md#installing-the-harness)

ハーネスを自分のリポジトリで使い始めるまでの手順です。ハーネスの機能は
[README.ja.md / agents-harness](../README.ja.md#agents-harness) で紹介しています。導入した後のバージョンアップは
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にあります。

ハーネスは、空のリポジトリにも既存のリポジトリにも導入できます。どちらの場合も、先にハーネスの CLI をインストールし、
リポジトリの中で `harness init` を実行します。以下では、ハーネスを導入したリポジトリを「入れたリポジトリ」と呼びます。

# 入れたリポジトリに置かれるファイル

ハーネスが入れたリポジトリに置くファイルは、次の 2 種類です。

| 種類 | 含まれるもの | 配布と更新 |
| --- | --- | --- |
| ハーネスのファイル | bootstrap・git のフック・ハーネスの文書・skill・役割ごとの指示文・フックの設定など | 入れたリポジトリがバージョンを固定し、`harness init` と `harness sync` がそのバージョンのファイルを置きます。編集しても、次の sync で元に戻ります |
| seed | 最初に 1 回置き、その後は入れたリポジトリが編集するファイル（README・`AGENTS.md`・設定のテンプレートなど） | ハーネスの実行ファイルに同梱しています。`harness init` が最初に置き、更新は `harness install` か `harness template apply` で受け取ります。編集したファイルは上書きしません |

入れたリポジトリで何が止まり、何が自動で実行されるかは、`harness init` が置く `docs/harness/overview.md` で説明しています。
エージェントが読む設計と理由の文書は `.agents/harness/docs/` に置かれ、`AGENTS.md` の目次から参照します。

# init 後のファイル構成と役割

空のリポジトリで `harness init` を実行すると、次のファイルが置かれます（`.git` は除きます）。`--language ja` を付けても置かれるパスは同じで、文書と seed の言語だけが変わります。
`.claude/skills` と `.codex/hooks.json` はシンボリックリンクです。

```text
.
├── .agents/
│   ├── harness/
│   │   ├── bin/bootstrap
│   │   ├── docs/                 （エージェントが読むハーネスの文書）
│   │   ├── githooks/            （pre-commit・commit-msg・pre-push・names-list）
│   │   ├── harness-pin.toml
│   │   ├── package.fragment.json
│   │   ├── prompts/              （organizer.md・worker.md）
│   │   └── tmuxp.yaml
│   ├── hooks.json
│   └── skills/
│       ├── _template/SKILL.md
│       ├── doc-link-audit/SKILL.md
│       ├── doc-maintenance/SKILL.md
│       ├── fix-issue/SKILL.md
│       └── tmp-workspace/SKILL.md
├── .claude/
│   ├── settings.json
│   └── skills                    → ../.agents/skills
├── .codex/
│   └── hooks.json                → ../.agents/hooks.json
├── .config/
│   ├── agent-harness-cases.toml
│   ├── agent-harness-template.toml
│   ├── agent-harness.toml
│   └── mise/conf.d/
│       ├── agents-harness.toml
│       └── harness-tools.toml
├── .github/
│   └── workflows/
│       └── harness-checks.yml
├── docs/
│   ├── adr/                      （0001-agents-md-points-to-harness-headings.md・
│   │                              0002-permissions-live-in-the-project.md・README.md）
│   ├── harness/
│   │   └── overview.md
│   └── directories.md
├── log/.gitkeep
├── tmp/.gitkeep
├── .gitignore
├── AGENTS.md
├── CLAUDE.md
├── LICENSE
└── README.md
```

表の持ち主の列は、次の 3 つのどれかです。

- ハーネス — ハーネスが配布するファイルです。`harness sync`（自動のバージョンアップを含む）が、固定したバージョンの内容に更新します。編集しても、次の sync で元に戻ります。
- seed — 最初に 1 回置き、その後は入れたリポジトリが編集するファイルです。更新は、編集した内容を上書きしません。
- init が書く — `harness init` が、そのリポジトリの状態を記録するために書くファイルです。その後はハーネスのコマンドだけが更新します。

| パス | 役割 | 持ち主 |
| --- | --- | --- |
| `.agents/harness/bin/bootstrap` | git のフック・CI・Claude Code と Codex のフックの設定が呼び出す、唯一のエントリーポイントです。固定したバージョンの `harness` を起動し、サブコマンドを渡します | ハーネス |
| `.agents/harness/docs/` | エージェントが読む、ハーネスの設計と理由の文書です。`AGENTS.md` の目次がここの見出しにリンクします。用語と文体の定義は terms.md にあり、指示文と `AGENTS.md` の「説明の書き方」がここを参照します | ハーネス |
| `.agents/harness/githooks/pre-commit` | `core.hooksPath` がこのディレクトリを指すと、git が commit の前に実行します。bootstrap を起動して、そのリポジトリの commit 前のチェックを実行します | ハーネス |
| .agents/harness/githooks/commit-msg・pre-push・names-list | `[guard] private_names = true` のリポジトリで、公開しない名前の一覧があるマシンでは、commit のメッセージと push する commit を確認します。names-list は一覧があるかを調べるファイルで、ほかの 2 つと `pre-commit` が読み込みます | ハーネス |
| .agents/harness/package.fragment.json | Node のチェッカーを実行する scripts の断片です。Node を使うリポジトリは、手動でルートの `package.json` にコピーします | ハーネス |
| .agents/harness/harness-pin.toml | 前回の sync が配布したファイルの一覧と、配布した文書の言語です。次の sync が、配布しなくなったファイルを削除するために読みます | init が書く |
| `.agents/hooks.json` | Codex のフックの設定です。Codex はシンボリックリンクの `.codex/hooks.json` から読みます | ハーネス |
| `.agents/harness/prompts/` | Organizer と Worker の指示文です。tmux の配置（`.agents/harness/tmuxp.yaml`）が、起動するエージェントに渡すファイルとして指定します | ハーネス |
| `.agents/harness/tmuxp.yaml` | Organizer とダッシュボードの tmux の配置です。`harness start` が読みます。Worker のペインは、設定の `[launch] min_workers` の数だけ `harness start` が開きます。リポジトリに `.config/tmuxp.yaml` があれば、そちらを読みます | ハーネス |
| `.agents/skills/_template/`・`doc-link-audit/`・`tmp-workspace/` | skill のテンプレート、文書間のリンクの監査、一時ファイルの置き方の skill です。エージェントが必要なときに読みます | ハーネス |
| `.agents/skills/doc-maintenance/`・`fix-issue/` | 文書を書くときと直すとき、Issue を直すときの skill です。入れたリポジトリが、自分のチェックやステップに合わせて編集します | seed |
| `.claude/settings.json` | Claude Code のフックの設定です。実行前の guard、編集直後の整形、セッションの開始時とターンの終わりの処理を、bootstrap で起動します。sync は、ハーネスが管理するキー（`hooks`・`env`・`autoMemoryEnabled`・`permissions.allow`・`permissions.deny`）だけを更新し、ほかのキーは変えません。この設定は、Claude Code の自動メモリと次のプロンプトの候補の表示を無効にします。権限の規則も追加し、一部の `harness` のサブコマンドの実行を許可して、`.env` などの秘密のファイルの読み取りを拒否します | ハーネス |
| `.claude/skills`・`.codex/hooks.json` | Claude Code と Codex に `.agents/` の中身を読ませるためのシンボリックリンクです | ハーネス |
| `.config/agent-harness.toml` | このリポジトリ固有の値を書く設定です。フック・チェッカー・`harness` のコマンドが読みます。`[language]` の `repository` 以外の行はコメントで、既定値を示します。`harness config` で書けます | seed |
| `.config/agent-harness-cases.toml` | このリポジトリ固有の guard のテーブルテストです。`harness guard-cases` が読みます | seed |
| `.config/agent-harness-template.toml` | どの seed をどのバージョンで置いたかと、断った seed の記録です。`harness install` と `harness template apply` が、更新するかを決めるために読みます | init が書く |
| .config/mise/conf.d/agents-harness.toml | ハーネスのバージョンの固定です。mise は、このリポジトリで起動する `harness` のバージョンをここから決めます | init が書く |
| `.config/mise/conf.d/harness-tools.toml` | ハーネスが必要とする CLI ツール（linter など）の宣言です。プロジェクトが使うツールは、別のファイル `.config/mise.toml` に書きます | ハーネス |
| `.github/workflows/harness-checks.yml` | CI のチェックです。手動で起動し、bootstrap で、配布したファイルがバージョンと一致するかの確認、commit 前のチェック、doctor を実行します。内容と、使う action のバージョンはハーネスが管理し、sync が更新します。前のバージョンが seed として置いたファイル（`.github/workflows/checks.yml` など）や、自分の CI とは別のパスなので、上書きしません。置かない場合は、設定の `[github] workflows = false` にします（次の sync が削除します） | ハーネス |
| `docs/adr/` | このリポジトリが自分で決めたことの記録（ADR）を置くディレクトリと、最初に置く 2 本の記録です | seed |
| `docs/harness/overview.md` | ハーネスを使う人向けの説明です。`README.md` からリンクします。README とは別の単位（harness-docs）なので、README があるリポジトリにも置きます | seed |
| `docs/directories.md` | どの定義がどこにあるかの一覧です。入れたリポジトリが記入します | seed |
| `log/.gitkeep`・`tmp/.gitkeep` | ログと一時ファイルのディレクトリを、空のまま git に残します。中身は `.gitignore` が無視します | seed |
| `.gitignore` | `log/`・`tmp/` の中身、`node_modules/`、`.env` などの秘密のファイル、`.claude/settings.local.json`、`*.orig` などを git の対象から外します | seed |
| `AGENTS.md` | エージェント（Claude・Codex など）が毎セッション読む共通の指示のエントリーポイントです。指示は書かず、`.agents/harness/docs/` の見出しへの目次だけを書いています | seed |
| `CLAUDE.md` | `@AGENTS.md` の 1 行だけで、Claude に `AGENTS.md` を読ませます | seed |
| `LICENSE` | Proprietary（権利は持ち主が持ち、許諾しない）の本文です。ルート直下に、ライセンスのファイル名（`LICENSE` など）で始まる項目があるリポジトリには置きません。ファイル名の定義は、同梱の `src/agents_harness/harness-template.toml` の license の単位の `skip_if_present` にあります。自分のライセンスに差し替えてください | seed |
| `README.md` | 人向けの README です。プロジェクトの名前の見出しと、`docs/harness/` へのリンクの 3 行だけです。見出しには、`origin` のリポジトリの名前（`origin` が無ければディレクトリの名前）が入ります。ルート直下に、README のファイル名（`README.md` など）で始まる項目があるリポジトリには置かず、置いた後の更新でも変更しません。ファイル名の定義は、同じファイルの readme の単位の `skip_if_present` にあります。前のバージョンで置いた README は、短くなりません | seed |

`package.json` があるリポジトリで `harness init` を実行すると、Node 用の seed も置かれます
（`.agents/skills/function-extraction/SKILL.md`・`.config/eslint.config.mjs`・`.config/prettier.json`・`.config/prettierignore`・
`tsconfig.json`・`bunfig.toml`。持ち主はすべて seed です）。

置かれるファイルの定義は、コードにあります。ハーネスのファイルは `src/agents_harness/harness-delivery.toml` と
`crates/agents-harness/src/delivery/list.rs`、seed は `src/agents_harness/harness-template.toml` と
`src/agents_harness/template/` です。置かれるファイルはバージョンで変わることがあるので、いま導入されている一覧は
.agents/harness/harness-pin.toml と `.config/agent-harness-template.toml` で確認してください。

# 必要なものと動く環境

動く環境は次のとおりです。

- Linux（x86_64・aarch64）— 実行ファイルは glibc に動的にリンクしていて、glibc 2.17 以上の Linux で動きます。Alpine のように glibc が無い Linux では動きません。WSL2 の Linux も含みます。
- macOS — Apple Silicon（aarch64）だけです。Intel の Mac では動きません。Linux の `/proc` を読む機能は使えません。`harness message` の送信や、Codex のセッションの表示が該当します（[docs/commands.md / message](./commands.md#message)・[docs/commands.md / sessions](./commands.md#sessions)）。
- Windows — 対象外です。

先にインストールするものは、使う機能で変わります。

- 常に必要 — git と [mise](https://mise.jdx.dev/getting-started.html)。
- `harness start`（複数のエージェントの起動）— tmux（OS のパッケージマネージャでインストールします）と [tmuxp](https://tmuxp.git-pull.com/installation/)（`mise use -g uv pipx:tmuxp`）。起動するエージェントの CLI（Claude Code、Codex）も必要です。tmux か tmuxp が PATH に無いと、何も作らずに終了し、インストール方法を表示します。
- 既定の Pull Request の形（`harness tasks`）— GitHub の origin と、ログイン済みの `gh`。どちらかが無いと、担当の割り当てと報告ができません。push の形を使うリポジトリは、設定の `[tasks] flow` で指定します。

mise が PATH にも既定のインストール先にも無いマシンで、入れたリポジトリの `.agents/harness/bin/bootstrap` をコマンドか
セッションの開始時のフックが起動すると、mise の公式のインストールスクリプト（`https://mise.run`）を取得して実行します。
実行前の guard のフックは実行しません。mise を自分で選んだ方法で入れる場合は、先にインストールしてください。

# ハーネスの CLI を入れる

インストールはマシンごとに 1 回です。次の例は v3.3.1 を指定しています。バージョンを指定すると、公開から 24 時間以内の
Release もインストールできます。認証情報は要りません。

先に、mise が mise-versions.jdx.dev にリクエストを送る機能を、mise の設定で無効にします。新しい mise は、GitHub にあるツールを
インストールする前に、リポジトリの名前とバージョンをこのサーバに送るためです。ハーネスが起動する mise には、ハーネスが同じ設定を
環境変数で渡します。次の設定は、自分で実行する mise（`mise use -g`・`mise upgrade` など）に適用されます。
Claude Code on the web のセッションは例外です。そこでは GitHub の API からハーネスを取得できないので、ハーネスが宣言する
公開のツール（ハーネス自身と linter など）の名前とバージョンだけを、このサーバに送ります（→
[docs/distribution.md / クラウドのセッション](./distribution.md#クラウドのセッション)）。次の設定は、そのセッションではハーネスが書くので、
手で実行する必要はありません。このため、そのセッションのシェルでは、GitHub の API を使うツールを素の `mise install` でインストール
できません。環境の環境変数に `MISE_USE_VERSIONS_HOST=true` を設定するとインストールできますが、そのシェルの mise は、private の
ものを含め、リポジトリが宣言するすべてのツールの名前をサーバに送ります。公開のツール 1 つの名前だけを送るときは、
`MISE_USE_VERSIONS_HOST=true MISE_NO_CONFIG=1 mise install <ツール>@<バージョン>` を実行します。
クラウドの環境の既定のネットワークの設定では、
ハーネスを起動できません。ネットワークの設定を Full にするか、同じ節に挙げた host を許可してください。

```bash
mise settings set use_versions_host false
mise use -g github:Vaduz/agents-harness@3.3.1
```

トークンを使わない GitHub の API の呼び出しは、IP ごとに 1 時間に 60 回までです。同じ IP のほかのユーザやプロセスが上限を使い切り、
インストールが 403（rate limit）で失敗するときは、GitHub CLI でログインし、mise がその認証情報を使うように設定してから、
上のコマンドをもう一度実行します。

```bash
gh auth login --hostname github.com
mise settings set github.credential_command 'gh auth token --hostname github.com'
```

# 新しく作る

1. 空のリポジトリを作って clone するか、空のディレクトリで `git init` します。
2. そのディレクトリで、書く内容を確認してから `harness init` を実行します。

   ```bash
   harness init --dry
   harness init
   ```

   - 2 行は別々に実行します。`--dry` は何も書かず、書くものがあれば終了コード 1、無ければ 0 で終わります。空のリポジトリでは 1 が正常なので、`&&` でつなぐと 2 つ目が実行されません。
   - `--dry` を付けない実行は、すべて適用できれば終了コード 0、適用できないファイルがあれば 1 で終わります。
   - 文書・seed・リポジトリに残る文章の言語は、`--language` を付けなければ英語です。日本語にするときは、両方の実行に `--language ja` を付けます。言語は設定の `[language] repository` に書かれ、ハーネスの既定の言語が後で変わっても変わりません。
   - `--version` を付けなければ、最新の Release を固定し、そのバージョンの seed を適用します。インストールした CLI が古くても同じです。固定するバージョンを選ぶときは `--version <tag>` を付けます。
   - 最新の Release を調べられないとき（ネットワークに接続できないときなど）は、実行した CLI のバージョンを固定して続け、「次にすること」の先頭で知らせます。
   - mise が無いと、何も書かずに終了します。

   引数と、そのほかの場合の扱いは [docs/commands.md / init](./commands.md#init)（`harness init -h` の出力）にあります。

3. `init` は、置いたファイルと書き換えたファイルを、パスを指定して `git add` でステージします。commit はしません。
   ステージしたファイルの数は、出力の「次にすること」に出ます。`git diff --cached` で内容を確認します。
   ステージに失敗したとき（`.git/index.lock` があるなど）は、「次にすること」に出る `git add` の行を実行します。
4. 設定を書きます。ターミナルで `harness config` を実行すると、導入のときによく決めるキー（言語・Worker の数・起動の引数・
   自動のバージョンアップ・Worker の再起動・GitHub のワークフローなど）を 1 つずつ聞きます。
   - キーごとに、今の値・既定値・意味を表示します。何も入力しなければ、今の値のままです。
   - 変わる行を表示して、確認（Y/n）を受けてから書きます。答えたキーの行だけを書き、ほかの行は変えません。
   - 1 つのキーは、`harness config get <節>.<キー>` で読み、`harness config set <節>.<キー> <値>` で書きます。`--check` を付けると、書かずに変わる行だけを表示します。
   - `.config/agent-harness.toml` を直接編集することもできます。使う値の行だけを書きます。
   - guard の規則のうち、対象がリポジトリごとに違うもの（投稿・公開・デプロイのスクリプトの確認、DB のファイルの保護など）は、同じファイルの `[guard]` に値を書くまで適用されません。`harness config` の質問には含まれません。

   使い方は [docs/commands.md / config](./commands.md#config)（`harness config -h` の出力）にあります。

5. 宣言されたツールをインストールします（→ [ツールを入れる](#ツールを入れる)）。
6. `harness check` と `harness doctor` が終了コード 0 で終わるのを確認してから commit します。`harness config` で書いた内容や、
   手動で編集したファイルはステージされないので、commit の前に `git add` します。
   `init` した直後のリポジトリでは、リポジトリ固有の guard のテーブルテスト（C07）のように、まだ使っていない項目が `missing` と
   表示されます。`missing` は終了コードを 1 にしません。
7. そのディレクトリで Claude Code のセッションを開始します。

# 既存のリポジトリに適用する

1. リポジトリの中で、書く内容を確認してから実行します。終了コード、言語（日本語は `--language ja`）、固定するバージョンは
   [新しく作る](#新しく作る)の 2 と同じです。

   ```bash
   harness init --dry
   harness init
   ```

   次の場合、`init` は何も書かずに終了コード 1 で終わります。

   - `.gitignore` が、ハーネスの置くフックの設定や指示文などを無視している。どの行がどのファイルを無視しているかと、直し方を表示します。ターミナルから実行すると、その行を直してよいかを聞きます。
   - 設定（`.config/agent-harness.toml`）があり、`--language` がその言語と違う。

2. どの seed のバージョンとも一致しないファイル（前からある `AGENTS.md` や `.gitignore` など）は、そのままでは適用できません。
   - ターミナルから実行すると、ファイルごとに、上書き・マージ・スキップのどれにするかを聞きます。上書きまたはマージでファイルを書き換えるときは、元のファイルを同じ場所の `<名前>.orig` に残します。
   - ターミナルでないとき（CI・エージェント）は、聞かずにスキップします。
   - スキップしたファイルと、マージが衝突したファイルは変更しません。比較するためのファイルを `tmp/` の下の `…-harness-seed-merge/` に出し、`init` は終了コード 1 で終わります。ほかのファイルは適用します。
   - 前からある README と LICENSE は、聞かずにそのまま残します。

   選択肢の詳細は [docs/commands.md / init](./commands.md#init) にあります。

3. `init` は、置いたファイルと書き換えたファイルを、パスを指定して `git add` でステージします。commit はしません。
   `init` の前からステージしていた変更には触れません。`.claude/settings.json` に commit していない編集があると、
   `init` がフックの設定を追加してステージするときに、その編集も含まれます。
4. 前からあるファイルの内容によっては、`harness doctor` が終了コード 1 で終わります。次に当てはまる場合は、手動で対応します。
   - 前からある `.gitignore` を残し（スキップ・衝突・単位を断る場合）、`log/` と `tmp/` の中身を無視していないときは、`log/*`・`!log/.gitkeep`・`tmp/*`・`!tmp/.gitkeep` の 4 行を追加します。
   - 自分の文書がハーネスの文書の規則に合わないとき（doctor の C21 と T06）は、`init` の「次にすること」に、指摘の件数と、直し方と確認のやめ方が出ます。
     `init` は、どの確認も自動ではやめません。後で確認するときは、`harness doctor` の C21 と T06 の「次にすること」を読みます。
     指摘が残っている間は、ハーネスが置く CI の workflow も `harness doctor` を実行するので、CI が失敗します。
5. 適用できなかったファイルは、次のどちらかにします。「次にすること」にも同じ手順が出ます。
   - 手動で直してから、`harness template apply --resolved <パス>` で記録します。直しただけでは、テンプレートとの共通の基点が無いので、記録するまでエラーが続きます。
   - `harness template apply --decline <単位>` で、その単位を断ります。

   `harness template apply` は、書いたファイルと記録、`--resolved` で記録したファイルを、パスを指定して `git add` でステージします。commit はしません。
6. 設定を書きます。手順は[新しく作る](#新しく作る)の 4 と同じです。
7. 宣言されたツールをインストールします（→ [ツールを入れる](#ツールを入れる)）。
8. `harness check` と `harness doctor` が終了コード 0 で終わるのを確認します。
9. `harness config` で書いた内容や、手動で編集したファイルは、ステージされていないことがあります。`git status` で確認し、`git add` してから commit します。

# ツールを入れる

ハーネスは、linter などの CLI ツールを `.config/mise/conf.d/harness-tools.toml` で宣言します。`init` の直後は、宣言した
ツールがインストールされていないことがあります。mise のインストール先はマシンで共有されるので、ほかのリポジトリが同じ
バージョンをインストールしていれば、使えます。ツールが足りない項目を、`harness doctor` は `partial` と表示し、終了コード 1
で終わります。C31 と C32、Rust のリポジトリでは C34 が該当します。

ツールは Claude Code のセッションの開始時にもインストールされます（→
[src/agents_harness/docs/languages.md / ツールのインストール](../src/agents_harness/docs/languages.md#ツールのインストール)）。
`init` の直後に `harness doctor` を通すには、次のコマンドでインストールします。

- `mise install` — そのディレクトリに適用される mise の設定にあるツールを、すべてインストールします。ハーネスが宣言したツール
  （C31・C32）のほかに、そのリポジトリが mise の設定に書いたツールもインストールします。ハーネスが宣言したツールだけを
  インストールするときは、`harness doctor` の C31 の「次にすること」に出る `mise install <ツール>` を実行します。
- `harness coverage --install` — Rust のリポジトリで、カバレッジのツール（C34）をインストールします。Rust が無いリポジトリでは
  C34 は `skipped` で、インストールする必要はありません。

インストールした後も `partial` が残るときは、`harness doctor` の「次にすること」に従います。

# 入れた後の確認

入れたリポジトリの中で `harness <サブコマンド>` を実行します。リポジトリの中では、mise がそのリポジトリで固定した
バージョンを起動します。

- `harness version` — 固定したバージョンと、インストールされたバージョンを確認します。
- `harness doctor` — 有効になっている項目と、なっていない項目を確認します。バージョンの食い違いや設定の不足を見つけるためです。
  `defect` か `partial` の項目が 1 つでもあれば終了コード 1、無ければ 0 で終わります。`missing`（まだ使っていない）は 0 です。

この後の更新は [docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)、
エージェントの状態を画面で確認するダッシュボードは [docs/dashboard.md / dashboard（harness watch）](./dashboard.md#dashboardharness-watch)にあります。
