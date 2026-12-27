# ハーネスのインストール

[English](./en/install.md#installing-the-harness)

ハーネスを自分のリポジトリで使い始めるまでの手順です。ハーネスの機能の紹介は
[README.ja.md / agents-harness](../README.ja.md#agents-harness)、入れた後のバージョンアップは
[docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)にあります。

ハーネスを入れたリポジトリ（以下「入れたリポジトリ」）は、空のリポジトリか既存のリポジトリに、ハーネスを当てて用意します。
どちらも、先にハーネスの CLI を入れ、リポジトリの中で `harness init` を打ちます。

# 入れたリポジトリに置かれるファイル

ハーネスが入れたリポジトリに置くファイルは、次の 2 種類です。

| 種類 | 持つもの | 入れたリポジトリへの届き方 |
| --- | --- | --- |
| ハーネスのファイル | bootstrap・git の hook・ハーネスの文書・skill・役割文・配線など | 入れたリポジトリがバージョンを固定し、`harness init` と `harness sync` がそのバージョンに合わせて置きます。手を入れても次の sync で戻ります |
| テンプレートの seed | 入れたリポジトリに初回に置き、その後は入れたリポジトリが育てるファイル（README・`AGENTS.md`・設定の雛形など） | ハーネスの実行ファイルに同梱しています。`harness init` が初回に置き、更新は `harness install` か `harness template apply` で受け取ります。手を入れたファイルは上書きしません |

ハーネスを入れたリポジトリでは、guard がコマンドの実行前に危険な操作を止め、止めない側の hook が整形・lint・通知を行い、
commit 前の検査を runner が回し、doctor がセットアップ全体を点検します。人が読む説明は、`harness init` が置く `docs/harness/overview.md`
（同梱した seed）の「機械が止めるもの」「機械が知らせる・自動で動くもの」「commit 前と CI で回るもの」「AI に任せること」「設定」にあります。
エージェントが読む設計と理由は、ハーネスが届ける文書（入れたリポジトリでは .agents/harness/docs/ の下）にあり、
入れたリポジトリの `AGENTS.md` の目次から辿れます。

# init 後のファイル構成と役割

空のリポジトリで `harness init` を打つと、次のファイルが置かれます（`.git` は除きます）。`--language ja` を付けても、置かれるパスは変わらず、文書と seed の言語だけが替わります。
`.claude/skills` と `.codex/hooks.json` は symlink です。

```text
.
├── .agents/
│   ├── harness/
│   │   ├── bin/bootstrap
│   │   ├── docs/                 （agent-rules.md・checks.md・configuration.md・documentation.md・hooks.md・
│   │   │                          languages.md・layout.md・multi-agent.md・terms.md の 9 本）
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
│   ├── mise/conf.d/
│   │   ├── agents-harness.toml
│   │   └── harness-tools.toml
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

- ハーネス — ハーネスが届けるファイルです。`harness sync`（自動のバージョンアップを含む）が、固定したバージョンに合わせて更新します。手を入れても次の sync で戻ります。
- seed — 初回に置くだけで、その後は入れたリポジトリが育てるファイルです。更新は手を入れた分を上書きしません。
- init が書く — `harness init` が、そのリポジトリの状態を記録するために書くファイルです。その後はハーネスのコマンドだけが更新します。

| パス | 役割 | 持ち主 |
| --- | --- | --- |
| `.agents/harness/bin/bootstrap` | git の hook・CI・Claude Code と Codex の配線が名指す唯一の入口です。固定したバージョンの `harness` を起動し、hook・検査・点検の下位コマンドへ渡します | ハーネス |
| `.agents/harness/docs/` | エージェントが読むハーネスの設計と理由の文書です。`AGENTS.md` の目次がここの見出しを指します。terms.md は用語と文体の正本で、役割文と `AGENTS.md` の「説明の書き方」がここを指します | ハーネス |
| `.agents/harness/githooks/pre-commit` | `core.hooksPath` がこの置き場を指すと、git が commit の前に起動します。起動するのは bootstrap だけで、そのリポジトリの commit 前の検査が回ります | ハーネス |
| .agents/harness/githooks/commit-msg・pre-push・names-list | `[guard] private_names = true` のリポジトリで、公開しない名前の一覧のあるマシンなら、commit のメッセージと push する commit を確認します。names-list は一覧の有無の確認で、ほかの 2 つと `pre-commit` が読み込みます | ハーネス |
| .agents/harness/package.fragment.json | Node の検査器を回す scripts の断片です。Node を使うリポジトリが、人の手でルートの `package.json` へ写します | ハーネス |
| .agents/harness/harness-pin.toml | 前回の sync が届けたファイルの一覧と、届けた文書の言語です。次の sync が、届けなくなったファイルを消すために読みます | init が書く |
| `.agents/hooks.json` | Codex の hook の配線です。`.codex/hooks.json` の symlink 越しに読まれます | ハーネス |
| `.agents/harness/prompts/` | Organizer と Worker の役割文です。tmux の配置（`.agents/harness/tmuxp.yaml`）が、起動するエージェントに渡すファイルのパスとして読みます | ハーネス |
| `.agents/harness/tmuxp.yaml` | Organizer と dashboard の tmux の配置です。`harness start` が読み、Worker は設定の `min_workers` の数だけ起動係が開きます。リポジトリが自分の `.config/tmuxp.yaml` を置くと、そちらを読みます | ハーネス |
| `.agents/skills/_template/`・`doc-link-audit/`・`tmp-workspace/` | skill の雛形と、文書間リンクの監査と、一時ファイルの置き方の skill です。エージェントが用のあるときに読みます | ハーネス |
| `.agents/skills/doc-maintenance/`・`fix-issue/` | 文書を書く・直すときと、Issue を直すときの skill です。入れたリポジトリが自分の検査や工程に合わせて育てます | seed |
| `.claude/settings.json` | Claude Code の配線です。実行前の guard・編集直後の整形・セッションの開始と終了の処理を、bootstrap 経由で起動します。ハーネスが持つキー（`hooks`・`env`・`autoMemoryEnabled`・`permissions.allow`・`permissions.deny`）だけを sync が更新し、そのほかのキーは入れたリポジトリのものです。この配線は、Claude Code の自動の memory と次の指示の候補の表示を切り、許可の規則（`harness` の下位コマンドの実行を許し、`.env` 系の読み取りを拒否する）を足します | ハーネス |
| `.claude/skills`・`.codex/hooks.json` | Claude Code と Codex が、自分で読めない `.agents/` の中身を読むための symlink です | ハーネス |
| `.config/agent-harness.toml` | このリポジトリ固有の値を書く設定です。hook と検査器だけが読み、全行コメントで既定値を見せます。`harness config` で書けます | seed |
| `.config/agent-harness-cases.toml` | このリポジトリ固有の guard の判定表です。`harness guard-cases` が読みます | seed |
| `.config/agent-harness-template.toml` | seed のどれをどのバージョンで置いたか、断ったものは何かの記録です。`harness install` と `harness template apply` が更新の可否を決めるために読みます | init が書く |
| .config/mise/conf.d/agents-harness.toml | ハーネスのバージョンの固定です。mise が、このリポジトリで起動する `harness` のバージョンをここから決めます | init が書く |
| `.config/mise/conf.d/harness-tools.toml` | ハーネスが要る CLI の道具（linter など）の宣言です。プロジェクトが使う道具は、別のファイル `.config/mise.toml` に書きます | ハーネス |
| `.github/workflows/harness-checks.yml` | CI の検査です。手動で起動し、bootstrap 経由で sync の照合・commit 前の検査・doctor を回します。中身と使う action のバージョンはハーネスが管理し、sync が更新します。`.github/workflows/checks.yml` など、前のバージョンが seed として置いたファイルとは別のパスで、入れたリポジトリ自前の CI は上書きしません。置きたくないリポジトリは、設定の `[github] workflows = false` にします（次の sync が消します） | ハーネス |
| `docs/adr/` | このリポジトリが自分で決めたことの記録（ADR）の置き場と、初めから置く 2 本です | seed |
| `docs/harness/overview.md` | 人向けのハーネスの説明です。機械が止めるもの・自動で動くもの・設定を説明します。`README.md` から案内します。README とは別の単位（harness-docs）なので、README が在るリポジトリにも置きます | seed |
| `docs/directories.md` | どこに何の正本があるかの地図です。入れたリポジトリが自分で埋めます | seed |
| `log/.gitkeep`・`tmp/.gitkeep` | ログと一時ファイルの置き場を空のまま残します。`.gitignore` が中身を git の対象から外します | seed |
| `.gitignore` | `log/`・`tmp/` の中身、`node_modules/`、`.claude/settings.local.json`、`*.orig` などを git の対象から外します | seed |
| `AGENTS.md` | エージェント（Claude・Codex など）が毎セッション読む共通指示の入口です。指示は置かず、`.agents/harness/docs/` の見出しを指す目次だけを持ちます | seed |
| `CLAUDE.md` | `@AGENTS.md` の 1 行だけで、Claude に `AGENTS.md` を読ませます | seed |
| `LICENSE` | Proprietary（権利は持ち主が持ち、許諾しない）の本文です。ルート直下に、ライセンスのファイルの名前（`LICENSE` など。正本は同梱の台帳 `src/agents_harness/harness-template.toml` の license の単位の `skip_if_present`）で始まる項目が在るリポジトリには置きません。入れたリポジトリが自分のライセンスに替えます | seed |
| `README.md` | 人向けの README です。プロジェクトの名前の見出しと、`docs/harness/` へのリンクの 3 行だけです。見出しの名前は、置くときに `origin` のリポジトリの名前（`origin` が無ければ、ディレクトリの名前）を入れます。ルート直下に、README の名前（`README.md` など。正本は同梱の台帳 `src/agents_harness/harness-template.toml` の readme の単位の `skip_if_present`）で始まる項目が在るリポジトリには置かず、置いた後の更新でも触りません。前のバージョンで README を置いたリポジトリの README は、短くなりません | seed |

`package.json` が在るリポジトリで `harness init` を打つと、Node 用の seed が上の一覧に足されます
（`.agents/skills/function-extraction/SKILL.md`・`.config/eslint.config.mjs`・`.config/prettier.json`・`.config/prettierignore`・
`tsconfig.json`・`bunfig.toml`。すべて持ち主は seed）。

この一覧は、ハーネスが置くものの正本ではありません。正本はコードの一覧で、ハーネスのファイルは
`src/agents_harness/harness-delivery.toml` と `crates/agents-harness/src/delivery/list.rs`、seed は
`src/agents_harness/harness-template.toml` と `src/agents_harness/template/` にあります。バージョンが上がると
置かれるファイルが変わることがあるので、いま入っている一覧は .agents/harness/harness-pin.toml と
`.config/agent-harness-template.toml` で確認します。

# 必要なものと動く環境

動く環境は次のとおりです。

- Linux（x86_64・aarch64）— 実行ファイルは glibc に動的に繋がり、glibc 2.17 以上の Linux で動きます。Alpine のように glibc を持たない Linux では動きません。WSL2 の上の Linux もこれに当たります。
- macOS — Apple Silicon（aarch64）だけです。Intel の Mac では動きません。`harness message` の送信や、Codex のセッションの行のように、Linux の `/proc` を読む機能は使えません（[docs/commands.md / message](./commands.md#message)・[docs/commands.md / sessions](./commands.md#sessions)）。
- Windows — 対象にしていません。

先に入れるものは、使う機能で違います。

- いつも — git と [mise](https://mise.jdx.dev/getting-started.html)。
- `harness start`（複数のエージェントの起動）— tmux（OS のパッケージ管理で入れます）と [tmuxp](https://tmuxp.git-pull.com/installation/)（`mise use -g uv pipx:tmuxp`）。起動するエージェントの CLI（Claude Code、Codex）も要ります。tmux か tmuxp が PATH に無いときは、何も作らずに止まって、入れ方を出します。
- 既定の Pull Request の形（`harness tasks`）— GitHub の origin と、ログイン済みの `gh`。無いと、担当の割り当てと報告が止まります。push の形にするリポジトリは、設定の `[tasks] flow` で選びます。

mise が PATH にも決まった置き場にも無いマシンで、ハーネスを入れたリポジトリの入口（`.agents/harness/bin/bootstrap`）を、コマンドか
セッションの開始時の hook が起動すると、mise の公式の導入スクリプト（`https://mise.run`）を取得して実行します（実行前の guard の
hook からは実行しません）。自分で選んだ方法で mise を入れるなら、先に入れてください。

# ハーネスの CLI を入れる

マシンごとに 1 回で、下記では v2.55.0 を指定します。バージョンを明示するので、公開から 24 時間以内でもインストールできます。
資格情報は要りません。先に、mise の設定で集約先（mise-versions.jdx.dev）への問い合わせを止めます。新しい mise は、github の道具を
入れる前に、そこへリポジトリの名前とバージョンを問い合わせるためです。ハーネスが起動する mise には、ハーネスが同じ設定を
環境変数で渡します。この設定は、それ以外の mise（`mise use -g`・`mise upgrade`・リポジトリの中で手で打つ mise）に効きます。

```bash
mise settings set use_versions_host false
mise use -g github:Vaduz/agents-harness@2.55.0
```

token の無い GitHub の API の呼び出しは、IP ごとに 1 時間 60 回までです。同じ IP を使うほかの人やプロセスが上限を使い切っていて、
導入が 403（rate limit）で失敗するときは、GitHub CLI でログインし、mise がその認証情報を取得するように設定してから、上のコマンドを
打ち直します。

```bash
gh auth login --hostname github.com
mise settings set github.credential_command 'gh auth token --hostname github.com'
```

# 新しく作る

1. 空のリポジトリを作って clone するか、空のディレクトリで `git init` します。
2. そのディレクトリで、書くものを表示してから当てます。置くものと引数は、
   [docs/commands.md / init](./commands.md#init)（`harness init -h` の出力）に
   あります。届ける文書・seed・リポジトリに残る文面の言語は、`--language` を付けなければ英語です。日本語で
   作るときは、`--dry` と当てる回の両方に `--language ja` を付けます。言語は設定の `[language]` の `repository` に書かれ、
   後からハーネスの既定の言語が変わっても替わりません。
   `--version` を省くと、`harness init` は最新の Release を固定し、その版の seed を当てます。リポジトリの外で起きる CLI が古くても同じです
   （書く実行が、最新の Release を mise で入れ、その実行ファイルに渡し直します。`--dry` は何も入れません）。公開から日が浅い Release を使わない
   設定（mise の `minimum_release_age`）で、最新の Release のほうが起動している CLI より古く見えるときは、固定を下げず、起動している CLI の
   バージョンを固定します。最新の Release を調べられないとき
   （ネットワークに出られないなど）は、いま起動している CLI のバージョンを固定して続け、そう言う項目を「次にすること」の先頭に出します。
   mise が無いときは、続けても固定したバージョンを入れられないので、今までどおり止まります。
   固定するバージョンを自分で決めるときは `--version <tag>` を付けます。

   ```bash
   harness init --dry
   harness init
   ```

   `harness init --dry` は、書くものが在ると終了コード 1 で終わり、無ければ 0 で終わります（`harness sync --check` と同じ
   規則です）。空のリポジトリでは書くものが在るので、1 で終わるのが正常です。2 行は別々に打ちます。
   `harness init --dry && harness init` とつなぐと、2 つ目は動きません。

3. init は、置いたファイルと書き換えたファイルを、パスを名指して `git add` でステージして終わります（commit はしません）。
   出力の「次にすること」が、ステージしたファイルの数を言います。`git diff --cached` で中身を確認します。ステージに失敗したとき
   （`.git/index.lock` が在るなど）は、「次にすること」に出る `git add` の行を打ちます。
4. 設定を書きます。`.config/agent-harness.toml` は全行がコメントで、使う値だけ手で書けますが、導入のときに人がよく決める値（言語・Worker の数・
   起動の引数・自動のバージョンアップ・Worker の再起動・GitHub の workflow）は、端末で `harness config` を打つと 1 つずつ聞いて書きます。
   キーごとに今の値・既定値・意味を出し、空の答えは今のまま、答えは変わる行を出してから確認（Y/n）を受けて書きます。
   書くのは答えたキーの行だけで、ほかの行は変えません。1 つのキーなら `harness config get <節>.<キー>` で読み、
   `harness config set <節>.<キー> <値>` で書きます（`--check` を付けると変わる行を出すだけです）。使い方は
   [docs/commands.md / config](./commands.md#config)（`harness config -h` の出力）にあります。
5. 宣言された道具を入れます。入っていない道具があると、`harness doctor` は C31 と C32（Rust のリポジトリでは C34 も）を
   `partial` にして終了コード 1 を返します。入れる手順は「道具を入れる」にあります。
6. `harness check` と `harness doctor` が通るのを確認してから commit します。`harness doctor` が通るとは、終了コード 0 で
   終わることです。init しただけのリポジトリでは、リポジトリ固有の guard の判定表（C07）のように、まだ使っていない項目は
   `missing` と出ますが、終了コードは 0 です。
7. その後は、そのディレクトリで Claude Code のセッションを開始します。

# 既存のリポジトリに当てる

1. リポジトリの中で、書くものを表示してから当てます。当たるものと言語の決め方（日本語なら `--language ja`）は
   「新しく作る」の 2 と同じです。

   ```bash
   harness init --dry
   harness init
   ```

   `harness init --dry` の終了コードは、書くものが在れば 1、無ければ 0 です（詳しくは「新しく作る」の 2）。
   2 行は別々に打ち、`&&` でつながないでください。

2. 前からある README のように、seed のどのバージョンとも一致しないファイルは、端末から `harness init` を打つと、
   ファイルごとの扱いを聞かれます。選べる扱いと、端末でない（CI・エージェント）ときの動きは、
   [docs/commands.md / init](./commands.md#init) にあります。
3. init は、置いたファイルと書き換えたファイルを、パスを名指して `git add` でステージして終わります（commit はしません。
   init の前からステージしていた変更には触れません）。出力の「次にすること」のとおりに、当てられなかった既存のファイル
   （スキップしたものなど）を手で整えて `harness template apply --resolved <パス>` で記録するか、その単位を
   `harness template apply --decline <単位>` で断ります。`harness template apply` は、書いたファイルと記録、`--resolved` で
   記録したファイルを、パスを名指して `git add` でステージします（commit はしません）。当てた中身を確認してから
   記録に残すためです。手で整えただけでは、テンプレートとの共通の基点が無いので、記録するまでエラーが続きます。
4. 設定を書きます。手順は「新しく作る」の 4 と同じで、端末で `harness config` を打ちます。
5. 宣言された道具を入れます。手順は「道具を入れる」にあります。
6. `harness check` と `harness doctor` が通る（`harness doctor` が終了コード 0 で終わる）のを確認してから commit します。

# 道具を入れる

ハーネスは、linter などの CLI の道具を `.config/mise/conf.d/harness-tools.toml` で宣言します。init の直後は、宣言した道具が
入っていないことがあります（mise の導入はマシンで共有されるので、ほかのリポジトリが同じバージョンを入れていれば入っています）。
`harness doctor` は、入っていない道具を持つ項目を `partial` にし、終了コード 1 を返します。
Claude Code のセッションの頭でも入りますが（→ [src/agents_harness/docs/languages.md / 道具を入れるのはセッションの頭だけ](../src/agents_harness/docs/languages.md#道具を入れるのはセッションの頭だけ)）、
init の直後に doctor を通すには、手で入れます。

- `mise install` — そのディレクトリで効いている mise の設定が求める道具を、全部入れます。ハーネスが宣言した道具
  （C31・C32）に加えて、そのリポジトリが自分で mise の設定に書いた道具も入ります。ハーネスが宣言した道具だけを入れるときは、
  `harness doctor` の C31 の直し方に出る `mise install <道具>` を打ちます。
- `harness coverage --install` — Rust のリポジトリで、カバレッジの道具（C34）を入れます。Rust が無いリポジトリでは
  C34 は `skipped` で、入れる必要はありません。

入れた後も `partial` が残るときは、`harness doctor` の行の直し方に従います。

# 入れた後の確認

ハーネスを入れたリポジトリの中で `harness <下位コマンド>` を打ちます。リポジトリの中では、mise がそのリポジトリで
固定したバージョンを起動します。

- `harness version` — 固定したバージョンと、入ったバージョンを見ます。
- `harness doctor` — 効いているものと効いていないものを見ます。バージョンの食い違いと設定の漏れを見つけるためです。
  終了コードは、`defect` か `partial` の項目が 1 つでもあれば 1、ほかは 0 です。`missing`（まだ使っていない）は 0 です。

この後の更新は [docs/upgrade.md / バージョンアップ](./upgrade.md#バージョンアップ)、
画面で状態を見る道具は [docs/dashboard.md / dashboard（harness watch）](./dashboard.md#dashboardharness-watch)にあります。
