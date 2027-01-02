# agents-harness

[English](./README.md#agents-harness)

AI Agent Fleet Framework

agents-harness は、Claude Code や Codex などの AI コーディングエージェントを、1 つの Git リポジトリで複数同時に動かすためのフレームワークです。エージェントが 1 つだけでも使えます。

機能は 1 つの実行ファイル `harness` にまとまっていて、リポジトリごとにバージョンを固定して導入します。

# 解決する問題

エージェントは人より速く、多くの変更を加えます。特に複数のエージェントを並行して動かすと、次の問題が起きやすくなります。

- 強制 push や公開のような取り消せない操作が、確認なしに実行される。
- あるエージェントの作業中の変更が、別のエージェントの commit に含まれる。
- コードの品質がそろわない。
- 設定が無効になったことや、文書がコードと食い違ったことに、誰も気付かない。

# できること

## 危険な操作を実行前に止める

guard（Claude Code と Codex の PreToolUse フック）が、エージェントのコマンドとファイルの書き込みを実行前に確認します。実際の事故につながった形の操作を対象にします。

インストールしたままの状態で適用する主な規則は、次のとおりです。

- `git add -A` と `git add .` でのまとめてのステージと、pathspec を付けない `git commit` を止めます。別のセッションの変更を commit に含めないためです。
- `git push --force` と、remote の branch を削除する push は、人に確認を求めます。
- ほかのコマンドと同じ行に書いた `pkill` を止めます。
- 作業の流れが Pull Request の形（既定）のとき、Worker の clone とクラウドのセッションから既定のブランチへの `git push` を止めます。このマシンの Organizer の clone からの push は止めません。

次の規則は、対象がリポジトリごとに違うので、設定 `.config/agent-harness.toml` の `[guard]` に値を書くと適用します。書くまでは止まりません。

- `irreversible_scripts` に名前を書いたスクリプト（投稿・公開・デプロイなど）を `npm run` などで実行する操作は、人に確認を求めます。
- `db_paths` に書いた DB のファイルの変更を、`git checkout` や `git restore` で捨てる操作を止めます。
- `bare_runners` に書いたコマンド（`npm`・`bunx` など）を、mise を通さずに実行する操作を止めます。

Codex には確認の画面がないので、確認を求める操作は、Codex では止めます。`[guard]` のほかのキーは、[`[guard]` と `[advisory]` の節](./src/agents_harness/docs/configuration.md#guard-と-advisory-の節)にあります。

guard は事故を減らすためのもので、意図した回避は防げません。次の操作は止まりません。

- `bash -c '...'` や `eval` に渡した文字列の中のコマンド
- エージェントが書いたスクリプトの中のコマンド
- `echo . | xargs git add` のように、標準入力から `xargs` に渡る引数
- guard が対象にしていないツールによる操作

`timeout` や `xargs` の後ろに書いたコマンドは、そのまま書いた場合と同じように判定します。

`.env` などの秘密のファイル（ルートの `.env`・`.envrc`・`.env.local`、下の階層の `.env.local`・`.env.*.local`）は、Claude Code の Read ツールでは読めません。これは guard ではなく、Claude Code の設定の `permissions.deny` が拒否します。Bash の `cat .env` と、下の階層の `.env` は拒否されません。Codex には `.env` を保護する規則がありません。秘密の値の保存先は、この範囲を前提にして決めてください。

止める操作のうち、正当な実行もあるもの（pathspec を付けない `git commit` など）は、人が確認して許可したときに、コマンドの先頭に `AGENT_GUARD_OK=1` を付けて実行します。コマンドに残るので、許可を使ったことが後から分かります。`git add -A` などは、付けても止まります。

詳しくは [src/agents_harness/docs/hooks.md / guard が止めないコマンドの形](./src/agents_harness/docs/hooks.md#guard-が止めないコマンドの形)。

## 整形と lint を自動で実行する

Claude Code のフックが、次の処理を、エージェントの作業を止めずに自動で実行します。Codex のセッションでは実行しません。

- ファイルを編集した直後に整形します。
- エージェントが応答を終えるたびに、そのセッションが編集したファイルだけをチェックします。ほかのセッションの編集は対象にしません。
- セッションの開始時に、同じマシンで動いているほかのセッションの数と、commit していない変更をエージェントに知らせます。
- シェル・Python・YAML・TOML・GitHub のワークフローは、拡張子に応じたリンターでチェックします。不足しているツールは mise でインストールします。

詳しくは [src/agents_harness/docs/hooks.md / 止めるフックと止めないフック](./src/agents_harness/docs/hooks.md#止めるフックと止めないフック)。

## commit の前にチェックする

git の pre-commit フックが `harness check` を実行し、失敗すると commit を止めます。

- 追加する行に API キーや秘密鍵の形の値があれば、エラーにします。既定で有効です。
- テストや lint などは、`.config/agent-harness.toml` の `[git.pre_commit] steps` に登録したコマンドを実行します。既定では何も登録していません。
- `.md` と `.txt` だけの commit では、`docs_only = true` を付けたステップだけを実行します。
- ステップに登録すると、テストのカバレッジ（変更した行のうち、テストが実行した割合）、Rust と TypeScript のコードの大きさ、Node / TypeScript の未使用の export・循環 import・無効になった mock・宣言していない依存もチェックできます。

詳しくは [docs/commands.md / check](./docs/commands.md#check)。

## 設定が有効かを点検する

`harness doctor` は、フック・設定・チェッカーを項目ごとに点検します。ファイルがあることに加えて、実際に動くことも確認します。不具合のある項目（defect）か、一部だけがそろっている項目（partial。設定で宣言したツールが入っていない場合を含む）があれば、終了コード 1 で終わります。何も設定していない項目（missing）は、終了コードを変えません。

詳しくは [docs/doctor.md / doctor の項目](./docs/doctor.md#doctor-の項目)。

## 文書とコードの食い違いを見つける

文書のチェッカーが、リンク先とパスが実在するか、目次に漏れがないか、記法が規則に合っているか、コードに無い識別子が残っていないかを調べます。決定の記録（ADR）の番号と一覧も確認します。`harness init` が置く `AGENTS.md` は目次だけを持ち、エージェントは必要な節を直接読みます。過去の決定や規則は `harness doc-search <語>` で検索できます。

詳しくは [docs/commands.md / 文書](./docs/commands.md#文書)。

## 複数のエージェントに作業を分担させる

エージェントごとに clone を 1 つ用意し、役割を 2 つに分けます。

- Organizer は、Issue を作り、Worker に割り当て、Pull Request をレビューして merge します。
- Worker は、割り当てられた Issue を実装します。

`harness start` が Worker の clone を用意し、tmux のセッションでそれぞれのエージェントを役割ごとの指示文つきで起動します。Organizer は `harness workers` で Worker を追加・削除できます。

GitHub の origin が main・Issue・Pull Request を持ちます。エージェントはワーキングツリーを共有せず、どの clone にも同じ guard・フック・doctor・文書を配布します。

```mermaid
flowchart TB
  origin["GitHub（origin）<br/>main・Issue・Pull Request"]
  subgraph machine["ユーザのマシン"]
    c1["clone: myrepo<br/>Organizer（claude）"]
    c2["clone: myrepo2<br/>Worker 2（claude または codex）"]
    c3["clone: myrepo3<br/>Worker 3（claude または codex）"]
  end
  subgraph cloud["claude.ai のクラウド（設定したときだけ）"]
    c4["クラウドのセッション<br/>Worker cloud-1（claude）"]
  end
  hn["ハーネスが各 clone に配布するもの<br/>guard・フック<br/>doctor・文書"]
  c1 <-->|"Issue を作る<br/>PR をレビューして merge"| origin
  c2 <-->|"branch を push する<br/>PR を出す"| origin
  c3 <-->|"branch を push する<br/>PR を出す"| origin
  c4 <-->|"branch を push する<br/>PR を出す"| origin
  hn -.-> machine
  hn -.-> cloud
```

ユーザが話す相手は Organizer です。Worker の質問も Organizer に届き、ユーザへの確認が要るかは Organizer が決めます。

```mermaid
sequenceDiagram
  actor U as ユーザ
  participant O as Organizer
  participant G as GitHub
  participant W as Worker
  U->>O: 指示する
  O->>G: Issue を作る
  O->>W: Issue の番号を伝えて割り当てる
  W->>G: branch を push して Pull Request を出す
  W->>O: 完了を報告する（迷ったときは質問する）
  O->>G: レビューして merge する（Issue が閉じる）
  O->>U: 報告する（必要なら確認する）
  Note over U,W: ユーザは Worker とやり取りしない
```

これは既定の Pull Request の形です。Worker が既定のブランチへ直接 push する形も選べます。

詳しくは [src/agents_harness/docs/multi-agent.md / 作業の流れ](./src/agents_harness/docs/multi-agent.md#作業の流れ)。

## Worker とチェックをクラウドのセッションで実行する

ハーネスを入れたリポジトリを Claude Code のクラウドのセッション（claude.ai）で開くと、ハーネスの設定を書かなくてもハーネスが起動します。固定したバージョンと linter をインストールし、設定に `[node] install` があれば実行します。ただし、クラウドの環境の既定のネットワークの設定では起動できないので、ネットワークの設定の変更が必要です（→ [docs/install.md / ハーネスの CLI を入れる](./docs/install.md#ハーネスの-cli-を入れる)）。

次の 2 つは、設定を書くまで無効です。クラウドで実行するのは、その Worker か、そのチェックだけです。Organizer と tmux はユーザのマシンに残ります。

- Pull Request のチェック — `[tasks] pr_checks = "cloud"` を書くと、Organizer は `harness cloud-check` で、merge の前のチェックをクラウドのセッションに実行させます。Organizer は Claude Code である必要があります。コードレビューと merge は Organizer が行います。結果は Pull Request のコメントになるので、公開のリポジトリでは誰でも読めます（→ [チェックをクラウドのセッションで実行する](./src/agents_harness/docs/multi-agent.md#チェックをクラウドのセッションで実行する)）。
- Worker — `[launch] max_cloud_workers`（既定 0）を 1 以上にすると、`harness workers add --cloud` で、クラウドのセッションの Worker（model は sonnet）を追加できます。担当は `harness tasks` で扱い、報告と質問は Issue のコメントで受け取ります（→ [Worker の数](./src/agents_harness/docs/sessions.md#worker-の数)）。

どちらにも、claude.ai のログイン、GitHub の origin、Pull Request の形が必要で、利用分はユーザのプランから引かれます。

## ブラウザから tmux を操作する

Claude のペインは Remote Control で claude.ai/code やスマートフォンから操作できます。`harness start --web` を使うと、Codex のペインやダッシュボードも含めて、tmux のセッション全体をブラウザから操作できます。

**認証はありません。** 待ち受けはそのマシンの中（`127.0.0.1`）だけですが、同じマシンのほかのユーザは操作できます。`tailscale serve` で公開すると、tailnet の中のデバイスも操作できます。

詳しくは [docs/dashboard.md / ブラウザから tmux のセッションを操作する](./docs/dashboard.md#ブラウザから-tmux-のセッションを操作する)。

## 状況を 1 画面で見る

`harness watch` は、このマシンのエージェントのセッション、使用量のクォータ、CLI のバージョン、サービスのステータス、ssh-agent を 1 つの画面に表示します。クォータを使い切る前に気付けます。ペインや開発サーバの再起動も、この画面から実行できます。

クラウドのセッションの Worker は、別の区画に名前・リポジトリ・担当を表示します。また、このマシンに Organizer のセッションがあるリポジトリでは、GitHub の Issue と Pull Request の新しいコメントと review を Organizer に知らせます。この通知は既定で有効で、`[watch] github_comments = false` で止まります。

次は画面の例です。名前・プラン・値は架空で、イベントログは一部を省いています。画面とイベントログは、表示の言語の設定に依らず英語です。

```text
╭─ harness watch 2.54.1  10:00:00  up 1m ────────────────────────────────────────────────────────────────────────────╮
│ SSH      ssh-agent: 1 key(s) loaded                                                                                │
│ MACHINE  CPU 12% (1.9 of 16 cores)  load 2.1 1.8 1.5  memory 9G / 32G (28%)                                        │
│          disk free 300G / 500G (60%)                                                                               │
│                                                                                                                    │
│ Claude  Pro                                                                                                        │
│   5h        20%  ████▊···················  resets 13:00 (in 3h)         ▁▁▁▁▂▂▃▃▂▂▃▃ 5h                            │
│   7d        40%  █████████▋··············  resets 09:00 (in 2d23h)      ▂▂▂▃▃▃▃▃▄▄▄▄ 7d  1m ago                    │
│ Codex   Plus                                                                                                       │
│   5h        10%  ██▍·····················  resets 12:00 (in 2h)         ▁▁▁▁▁▁▂▂▂▂▂▂ 5h                            │
│   7d         5%  █▎······················  resets 09:00 (in 4d23h)      ▁▁▁▁▁▁▁▁▁▁▁▁ 7d  10s ago                   │
│                                                                                                                    │
│ SESSION  CLONE            AGENT   STATUS  MODEL       CONTEXT  IDLE   CPU    MEM   TASK           VER              │
│   myrepo-organizer-0a1b2c3d                                                                                        │
│          myrepo           claude  idle    opus-5-6         80k     3m     0%  250M  -              2.1.358         │
│            ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁██▁██  8h                                                                            │
│   myrepo2-worker-4e5f6a7b                                                                                          │
│          myrepo2          claude  busy    sonnet-5-6      120k     1m    35%  400M  #N working     2.1.358         │
│            ····················████  8h                                                                            │
│   myrepo3-worker-8c9d0e1f                                                                                          │
│          myrepo3          claude  idle    sonnet-5-6       60k    15m     0%  220M  #N reported    2.1.358         │
│            ················▁▁▁▁██▁▁  8h                                                                            │
│                                                                                                                    │
│    SERVICE  Claude  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│             OpenAI  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│                                                                                                                    │
│ TOOL     claude 2.1.358 · codex 0.180.0                                                                            │
├─ event log ────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ 09:59:00 ◎ harness watch started                                                                                   │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab select · up/down scroll · (h)elp · (q)uit
```

詳しくは [docs/dashboard.md / dashboard（harness watch）](./docs/dashboard.md#dashboardharness-watch)。

## 新しいバージョンを受け取る

導入したリポジトリは、ハーネスのバージョンを固定します。新しい Release が出ると、Claude のセッションの開始時に知らせます。

- 既定の Pull Request の形では、セッションの開始時には何も書き換えません。Organizer（いないリポジトリではユーザ）が branch でバージョンアップし、Pull Request で反映します。
- push の形では、自動でバージョンアップして、変わったファイルだけを commit します。
- `AGENTS.md`・設定ファイルのように、導入後にリポジトリが編集するファイル（seed）は、編集した内容を残して新しいバージョンの変更をマージできます。

詳しくは [docs/upgrade.md / バージョンアップ](./docs/upgrade.md#バージョンアップ)。

## 過去のセッションの発言を検索する

フックが、セッションの発言と実行したコマンドを保管します。Claude が古い会話の記録を削除した後も、`harness recall` で検索できます。

```bash
harness recall search tmux --role worker --since 2026-11-01   # 語を全部含むものを、新しい順に
harness recall show claude-0a1b2c3d                           # 1 つのセッションを時刻の順に
harness recall list                                           # 保管したセッションの一覧と、保管の状態
```

- **既定で保管します。** ハーネスが起動したセッションに限らず、自分で起動したセッションも対象です。
- **保管するもの** は、ユーザとエージェントの発言、タスクの通知やほかのセッションからのメッセージ、エージェントが実行したコマンド、編集したファイルのパス、ほかのセッションへ送ったメッセージです。ツールの出力と思考の過程は保管しません。
- **保存先は clone の外**（`XDG_STATE_HOME`、未設定なら `~/.local/state` の下の `agents-harness/recall/`）で、所有者だけが読めます。外には送信しません。
- **保管する期間は、セッションの最後の追記から 365 日です。** `.config/agent-harness.toml` の `[recall]` で、`keep_days` を変更するか、`enabled = false` で無効にできます。`harness records set-aside` で退避した記録（`agents-harness/set-aside/`）と、clone を移して残った前の場所の記録は、この期間では削除されません。不要なら、そのディレクトリを削除してください。
- **入力したり貼り付けたりした秘密の値（トークンなど）も、そのまま保管されることがあります。** 確実に判別して削除することはできないためです。保管したくないリポジトリでは無効にしてください。
- **導入前の会話の記録は、`harness recall import` でインポートできます。** `--check` を付けると、何も書かずに件数を表示します。Claude が記録を削除する前に実行してください。

詳しくは [docs/commands.md / recall](./docs/commands.md#recall)。

# 始める

Linux（glibc。WSL2 を含む）と Apple Silicon の macOS で動きます。Intel の Mac と Windows では動きません。macOS では一部の機能が使えません。Node や Python などの実行環境は要りません。

必要なものは、使う機能で変わります（→ [docs/install.md / 必要なものと動く環境](./docs/install.md#必要なものと動く環境)）。

- 常に必要 — git と [mise](https://mise.jdx.dev/getting-started.html)。
- 複数のエージェントを起動する — tmux、tmuxp、起動する CLI（Claude Code、Codex）。
- Pull Request の形で作業を分担する — GitHub の origin と、ログイン済みの `gh`。

手順は次のとおりです。

1. ハーネスの CLI をインストールします（→ [docs/install.md / ハーネスの CLI を入れる](./docs/install.md#ハーネスの-cli-を入れる)）。
2. Git のリポジトリ（空でも、既存のものでも）の中で、`harness init --language ja` を実行します。`--language` を付けないと、文書と指示文は英語になります。先に `--dry` を付けて実行すると、置くファイルを確認できます。
3. `mise install` で、ハーネスが使うツールをインストールします。Rust のリポジトリでは `harness coverage --install` も実行します（→ [docs/install.md / ツールを入れる](./docs/install.md#ツールを入れる)）。
4. `harness doctor` で、設定が有効かを確認します。
5. `harness init` がステージしたファイルを commit します。
6. エージェントを起動します。1 つで使う場合は、そのリポジトリで Claude Code を起動します。複数で使う場合は、commit を push してから `harness start` を実行します。その前に、次の節を確認してください。

詳しくは [docs/install.md / ハーネスのインストール](./docs/install.md#ハーネスのインストール)。

# 変更されるものと既定のふるまい

- `harness init` は、Claude Code の設定（`.claude/settings.json`）にフックと権限の規則を追加し、自動メモリを無効にします。git の `core.hooksPath` も変更します。ライセンスの無いリポジトリには、権利を許諾しない `LICENSE` を置きます（→ [init 後のファイル構成と役割](./docs/install.md#init-後のファイル構成と役割)）。
- `harness start` は、Claude をモデル・effort・Remote Control（claude.ai からの操作）の引数つきで起動します。使用量に影響します（→ [役割ごとのフラグ](./src/agents_harness/docs/sessions.md#役割ごとのフラグ)）。
- `harness start` は、隣のディレクトリに Worker の clone を 2 つ作り、`.env`（git が無視している場合）をコピーします（→ [`[session]`・`[git]`・`[launch]` の節](./src/agents_harness/docs/configuration.md#sessiongitlaunch-の節)）。
- `harness start` が開くダッシュボードは、使用量を取得するために Claude Code の認証のトークンを `api.anthropic.com` に送ります。ダッシュボードと `harness doctor` は、最新の Release を `api.github.com` から取得するときに、GitHub のトークン（`GITHUB_TOKEN`、無ければ `gh auth token`）を付けます（→ [外へ出る通信](./docs/dashboard.md#外へ出る通信)）。
- ダッシュボードは、Organizer があるリポジトリの Issue と PR のコメントと review を、約 1 分ごとに `gh` で読み、新しいものを Organizer へ知らせます（→ [watch がする通知と依頼](./docs/dashboard.md#watch-がする通知と依頼)）。
- ダッシュボードは、古い `claude` と `codex` を更新し、このリポジトリで古いバージョンのまま 5 分以上アイドルのセッションを再起動します（→ [遅れたセッションの自動の再起動](./docs/dashboard.md#遅れたセッションの自動の再起動)）。
- ネットワークの設定を変えたクラウドの環境のセッションでは、ハーネスの設定を書かなくてもハーネスが起動し、ハーネスが宣言する公開のツールの名前とバージョンを `mise-versions.jdx.dev` に送ります（→ [Worker とチェックをクラウドのセッションで実行する](#worker-とチェックをクラウドのセッションで実行する)）。
- セッションの発言と実行したコマンドは、clone の外に保管します（→ [過去のセッションの発言を検索する](#過去のセッションの発言を検索する)）。
- mise が無いマシンでは、ハーネスの起動用のスクリプトが、mise の公式のインストールスクリプトを取得して実行します（→ [必要なものと動く環境](./docs/install.md#必要なものと動く環境)）。

# 文書

- [docs/install.md / ハーネスのインストール](./docs/install.md#ハーネスのインストール) — CLI のインストール、新規と既存のリポジトリへの導入、導入後の確認。
- [docs/upgrade.md / バージョンアップ](./docs/upgrade.md#バージョンアップ) — 自動と手動のバージョンアップ、seed の更新、CLI のバージョンアップ。
- [docs/dashboard.md / dashboard（harness watch）](./docs/dashboard.md#dashboardharness-watch) — 画面の見方と操作、ブラウザからの操作、外へ出る通信。
- [docs/commands.md / コマンドリファレンス](./docs/commands.md#コマンドリファレンス) — サブコマンドの一覧と、それぞれの `-h` の出力。
- [docs/doctor.md / doctor の項目](./docs/doctor.md#doctor-の項目) — `harness doctor` が点検する項目の内容。
- [docs/development.md / ハーネスの開発](./docs/development.md#ハーネスの開発) — ハーネス自体を開発する人向け。

ここと「困ったとき」に挙げた文書以外は、主にエージェントが読むためのものです。

# 困ったとき

不具合の報告・提案・質問は、[GitHub の Issues](https://github.com/Vaduz/agents-harness/issues) でテンプレートを選んで書いてください。当面は、共同作業者でない人の Pull Request を受け付けません（→ [CONTRIBUTING.md / Contributing](./CONTRIBUTING.md#contributing)）。脆弱性は Issue に書かず、非公開で知らせてください（→ [SECURITY.md / Reporting a vulnerability](./SECURITY.md#reporting-a-vulnerability)）。
