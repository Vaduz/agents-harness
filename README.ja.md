# agents-harness

[English](./README.md#agents-harness)

AI Agent Fleet Framework

agents-harness は、Claude Code や Codex などの AI エージェントを、1 つのリポジトリで複数同時に動かすための枠組みです。

エージェントは人よりも速く、多くの変更を加えます。複数のエージェントが並行して作業すると、取り消せない変更、互いの作業の混入、品質のばらつき、気付かないうちに効かなくなった設定が起きやすくなります。agents-harness は、エージェントの操作を実行の前に判定して危険なものを止め、編集と commit のたびに整形と検査を自動で行い、設定が実際に効いているかと、文書がコードと食い違っていないかを点検します。複数のエージェントには取りまとめと実装の役割を分けて与え、作業の割り当てから検証までを決まった流れで進めます。状況は 1 つの画面で確認でき、ハーネス自身の新しいバージョンはセッションの開始時に知らせます。

これらの機能は 1 つの実行ファイル `harness` にまとまっており、リポジトリごとにバージョンを固定して導入します。

# できること

1 人のエージェントの事故を止めるところから始め、品質を保ち、状態を点検し、複数のエージェントへ広げ、運用を続ける順に並べます。

## 1. 危険な操作を実行の前に止める

PreToolUse の guard が、コマンドの実行とファイルの書き込みの前に判定します。止めるのは、過去に実際の事故につながった操作の形です。

- 全部をステージする `git add -A` と `git add .`、pathspec を付けない `git commit`。別のセッションの変更を巻き込みません。
- `git push --force` と、投稿・公開・デプロイのような、あとで取り消せない操作。人に確認を求めます。
- DB ファイルの捨て操作、`pkill` と他のコマンドの同居、素の `npm` や `bunx`。
- Claude Code の Read の道具による、`.env` 系の秘密のファイル（ルートの `.env`・`.envrc`・`.env.local`、下の階層の `.env.local`・`.env.*.local`）の読み取り。これは guard ではなく、Claude Code の設定の `permissions.deny` が止めます。

guard は、事故になりやすい形を止める仕組みで、悪意のある回避を防ぐ境界ではありません。別のシェルに文字列で渡したコマンド（`bash -c '...'`・`eval`）、書いたスクリプトの中身、標準入力から `xargs` に届く引数（`echo . | xargs git add`）、guard が見ない道具は止まりません。`timeout` や `xargs` などの後ろに書いたコマンドは、そのまま書いたコマンドと同じに判定します。Bash で読む `cat .env` と、下の階層の `.env` も止まらず、Codex には `.env` を止める規則がありません。秘密の値は、この範囲を前提にして置き場所を決めてください（→ [src/agents_harness/docs/hooks.md / guard は事故になりやすい形を止める仕組みで、境界ではない](./src/agents_harness/docs/hooks.md#guard-は事故になりやすい形を止める仕組みで境界ではない)）。

人が確認して許可したときだけ、コマンドに `AGENT_GUARD_OK=1` を付けて実行します。コマンド行に記録が残るので、無断で回避したことにはなりません。

## 2. 整形・lint・通知を自動で行う

編集の直後・セッションの開始時・終了時に動く hook は、作業を止めず、整形と検査と通知だけを行います。

- 編集の直後に整形し、触ったパスをセッションごとの台帳に残します。
- セッションの終了時に、台帳に残った自分の編集分だけを検査します。他のセッションの編集を巻き取りません。
- セッションの開始時に、同じマシンで動いている他のセッションの数と、作業ツリーの汚れを知らせます。
- 拡張子から、シェル・Python・YAML・TOML・GitHub の workflow の linter を決めて回します。足りない道具は mise で入れます。

## 3. commit の前に検査する

`harness check` が、設定した検査を commit の前に回します。Markdown だけの commit では、文書の検査だけに縮めます。所要時間を記録するので、遅い工程を後から追えます。

- テストのカバレッジを測り、commit が変えた行のうちテストが通った割合が下限に満たなければ止めます。
- コードの大きさ（ファイルの大きさ・関数の長さ・引数の数）を Rust と TypeScript で測り、限度を超えるものを止めます。除外は、理由を添えて設定に書きます。
- Node / TypeScript では、使われない export・循環 import・無効になった mock・宣言していない依存を、同梱の検査器が見つけます。

## 4. 設定が効いているかを点検する

`harness doctor` は、配線・設定・hook・検査器が「置いてある」ことと「動く」ことを分けて点検します。項目ごとに implemented（実装されている）・defect（不具合がある）・partial（一部実装がある）・missing（実装されていない）・disabled（設定で無効）・skipped（対象外）のいずれかの状態で返し、defect と partial があれば終了コード 1 です。壊れた配線を黙って通しません。`--json` を付けると、ほかの道具から読めます。`-v` を付けると、各項目の観点が確認している条件を、結果の記号つきで 1 行ずつ出します。項目ごとの内容は [docs/doctor.md / doctor の項目](./docs/doctor.md#doctor-の項目)にあります。

## 5. 文書を腐らせない

文書の検査器が、リンク先の実在・見出し・目次の網羅・記法・識別子の腐りを調べます。エージェントが読む `AGENTS.md` を目次だけに保ち、本文は用のある節へ直接飛べる形にします。決定の記録（ADR）の採番と一覧も機械が見ます。過去の決定や規則は、`harness doc-search <語>` で探せます。追跡している文書の節を、問い合わせの語に合う順に、場所と見出しで返します。日本語の文書では、設定で形態素解析（Sudachi）も選べます（→ [docs/commands.md / doc-search](./docs/commands.md#doc-search)）。

## 6. 複数のエージェントで 1 つのリポジトリを回す

clone ごとに 1 つのエージェントを置き、Issue を作って Pull Request をレビューする Organizer と、実装する Worker に役割を分けます。`harness start` が clone の用意と tmux の配置を行い、役割文つきで各エージェントを起動します。ハーネスをバージョンアップしたあとや Issue を閉じたあとのペインの再起動は、`harness restart` が行います。

Organizer は `harness workers` の `list`・`add`・`remove` で、設定した最小と最大の範囲内で Worker のペインを確認・追加・削除できます（→ [docs/commands.md / workers](./docs/commands.md#workers)）。`[launch]` の `worker_copy_files` に指定した追跡しない設定ファイル（既定では `.env`）は、Organizer が Worker のペインを開く・再起動するときに、Organizer の clone から Worker の clone へ写されます。写し先を git が無視していないファイルは写しません（→ [src/agents_harness/docs/configuration.md / セッションと commit 前の検査](./src/agents_harness/docs/configuration.md#セッションと-commit-前の検査)）。

GitHub の origin が main・Issue・Pull Request を持ちます。マシンの上では、エージェントごとに clone を 1 つ持ち、同じ作業ツリーを 2 つのエージェントで共有しません。ハーネスは、どの clone にも同じ guard・hook・doctor・文書を届けます。

```mermaid
flowchart TB
  origin["GitHub（origin）<br/>main・Issue・Pull Request"]
  subgraph machine["ユーザのマシン"]
    c1["clone: myrepo<br/>Organizer（claude）"]
    c2["clone: myrepo2<br/>Worker 2（claude または codex）"]
    c3["clone: myrepo3<br/>Worker 3（claude または codex）"]
  end
  hn["ハーネスが各 clone に届けるもの<br/>guard・hook<br/>doctor・文書"]
  c1 <-->|"Issue を作る<br/>PR をレビューして merge"| origin
  c2 <-->|"branch を push する<br/>PR を出す"| origin
  c3 <-->|"branch を push する<br/>PR を出す"| origin
  hn -.-> machine
```

ユーザが話す相手は Organizer だけです。Organizer が Issue を作って Worker に割り当て、Worker の Pull Request をレビューして merge してから報告します。Worker が判断に迷ったときの質問も Organizer に届き、ユーザへの確認が要るかどうかは Organizer が決めます。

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
  Note over U,W: ユーザは Worker に直接触らない
```

これは既定の流れ（Pull Request の形）です。Worker が既定のブランチへ直接 push する形も選べます（→ [src/agents_harness/docs/configuration.md / 作業の流れは [tasks] で選ぶ](./src/agents_harness/docs/configuration.md#作業の流れは-tasks-で選ぶ)）。

### ブラウザから tmux のセッションを操作する

Claude のペインは Remote Control で claude.ai/code やスマートフォンから操作できますが、Codex のペイン・dashboard（`watch` の window）・tmux 全体は、そのマシンの端末からしか操作できません。`harness start --web` は、そのリポジトリの tmux のセッションに、ttyd（ブラウザから端末を開く道具）を動かす window `web` を足します。ttyd はそのセッションに attach するので、ブラウザから tmux 全体を操作できます。

```bash
harness start --web          # セッションが無ければ作り、ttyd の window を足して attach する
harness start --web --check  # 足す window・ttyd の入り方・port・起動の行を出すだけ
```

- セッションが既に在るときも、window `web` が無ければ足します（在れば足しません）。window を閉じる・セッションを終わらせると、ttyd も終わります。
- ttyd は、そのマシンの中（`127.0.0.1`）だけで待ち受けます。port は設定の `[launch]` の `web_port`（既定 7681）です。複数のリポジトリで `--web` を使うときは、リポジトリごとに変えます。port を別のプロセスが使っていれば、理由を出して止まり、そのプロセスには触りません。
- 認証はありません。待ち受けはそのマシンの中だけですが、同じマシンのほかのユーザも、開けばセッションの全部のペインを操作できます。下の `tailscale serve` を設定すると、tailnet の中の端末にも同じ操作を許します。
- ブラウザからの入力を許し、別の origin からの WebSocket は拒否します。ブラウザから attach したクライアントは window の大きさに関与しないので、スマートフォンから操作しても、PC の側の表示は変わりません。
- ttyd が入っていなければ、ハーネスが決めたバージョンを mise で入れます（mise の設定ファイルは書きません）。mise が無ければ、入れ方を出して止まります。

別の端末（スマートフォンなど）から開くには、そのマシンで `tailscale serve` を一度設定します。ハーネスは設定しません。ttyd は `127.0.0.1` だけで待ち受けるので、tailnet（Tailscale のネットワーク）の中の端末に、TLS を終端する TCP の転送として公開します。

```bash
sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681   # 設定する（7681 は web_port の値）
tailscale serve status                                                      # 設定を見る
tailscale serve reset                                                       # 設定を全部外す
```

設定には root の権限が要ります。Tailscale 1.104.4 のマシンで、一般のユーザが `tailscale serve --bg --https=8443 http://127.0.0.1:7681` を打つと、終了コード 1 で「Access denied: serve config denied」と出て、設定できませんでした（2026-11-03）。上の例は `sudo` を付けて打つ形です。一度だけ `sudo tailscale set --operator=$USER` を打つと、以後は `sudo` なしで設定できます。

上の `--tls-terminated-tcp` の形は、Tailscale 1.104.4 で測りました（2026-11-03）。設定したあと、`https://<tailnet の名前>:8443/` は 200 を返し、ttyd への WebSocket（`/ws`）は、Origin が `https://<tailnet の名前>:8443` と同じなら 101 で通りました。port の無い Origin・別の origin・Origin の無い接続は、応答なしで閉じました。`--https=8443 http://127.0.0.1:7681` の形で、ttyd の origin の照合が通るかは測れていません。

設定したら、別の端末のブラウザで `https://<このマシンの tailnet の名前>:8443/` を開きます。tailnet の名前は `tailscale status` で見ます。`tailscale funnel` は tailnet の外のインターネットへ公開するので、使いません。

## 7. 1 画面で状況を見る

`harness watch` が、このマシンで動いているエージェントのセッション・使用量の quota・CLI のバージョン・サービスの status・ssh-agent を 1 枚の画面に出します。使用量の枠を使い切る前に気づけ、ペインの再起動や dev サーバの再起動は画面の操作で行えます。

次は `harness watch` の画面の例です。名前・プラン・値は架空で、イベントログは一部を省いています。

```text
╭─ harness watch 2.54.1  10:00:00  稼働 1m ──────────────────────────────────────────────────────────────────────────╮
│ SSH      ssh-agent: 鍵が 1 本載っている                                                                            │
│ MACHINE  CPU 12%（16 コアのうち 1.9）  負荷 2.1 1.8 1.5  メモリ 9G / 32G（28%）                                    │
│          ディスク 空き 300G / 500G（60%）                                                                          │
│                                                                                                                    │
│ Claude  Pro                                                                                                        │
│   5h        20%  ████▊···················  13:00 に戻る（あと 3h）     ▁▁▁▁▂▂▃▃▂▂▃▃ 5h                             │
│   7d        40%  █████████▋··············  09:00 に戻る（あと 2d23h）  ▂▂▂▃▃▃▃▃▄▄▄▄ 7d  1m 前                      │
│ Codex   Plus                                                                                                       │
│   5h        10%  ██▍·····················  12:00 に戻る（あと 2h）     ▁▁▁▁▁▁▂▂▂▂▂▂ 5h                             │
│   7d         5%  █▎······················  09:00 に戻る（あと 4d23h）  ▁▁▁▁▁▁▁▁▁▁▁▁ 7d  10s 前                     │
│                                                                                                                    │
│ SESSION  CLONE            AGENT   STATUS  MODEL       CONTEXT  IDLE   CPU    MEM   TASK           VER              │
│   myrepo-organizer-0a1b2c3d                                                                                        │
│          myrepo           claude  idle    opus-5-6         80k     3m     0%  250M  -              2.1.358         │
│            ▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁▁██▁██  8h                                                                            │
│   myrepo2-worker-4e5f6a7b                                                                                          │
│          myrepo2          claude  busy    sonnet-5-6      120k     1m    35%  400M  #N 作業中      2.1.358         │
│            ····················████  8h                                                                            │
│   myrepo3-worker-8c9d0e1f                                                                                          │
│          myrepo3          claude  idle    sonnet-5-6       60k    15m     0%  220M  #N 報告済み    2.1.358         │
│            ················▁▁▁▁██▁▁  8h                                                                            │
│                                                                                                                    │
│    SERVICE  Claude  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│             OpenAI  ●  All Systems Operational                                                                     │
│             session: off                                                                                           │
│                                                                                                                    │
│ TOOL     claude 2.1.358 · codex 0.180.0                                                                            │
├─ イベントログ ─────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ 09:59:00 ◎ harness watch を始めた                                                                                  │
╰────────────────────────────────────────────────────────────────────────────────────────────────────────────────────╯

  ⠋ Tab 選択 · 上下 scroll · (h)elp · (q)uit
```

表示の全体と使い方は [docs/dashboard.md / dashboard（harness watch）](./docs/dashboard.md#dashboardharness-watch)にあります。

## 8. 新しいバージョンを受け取る

入れたリポジトリは、ハーネスのバージョンを 1 行で固定します。新しい Release が出ると、Claude のセッションの開始時に知らせます。既定の Pull Request の形では知らせるだけで、何も書き換えません。Organizer（置かないリポジトリでは持ち主）が branch で取り込み、Pull Request で入れます。作業の流れを push の形にしたリポジトリでは、自動でバージョンアップして、変わったファイルだけを commit します。README・`AGENTS.md`・設定の雛形のような、入れたリポジトリが育てるファイル（seed）は、手を入れた箇所を残したまま、新しいバージョンの変更を 3 方向マージで受け取れます。手順は [docs/upgrade.md / バージョンアップ](./docs/upgrade.md#バージョンアップ)にあります。

## 9. 過去のセッションの発言を探す

エージェントのセッションの発言と、エージェントが打ったコマンドを、hook が clone の外に保管します。Claude は 30 日より古い会話の記録を消しますが、保管した発言は残るので、後から「あのとき何を話し、何を打ったか」を `harness recall` で探せます。

```bash
harness recall search tmux --role worker --since 2026-11-01   # 語を全部含む件を、新しいものから
harness recall show claude-0a1b2c3d                           # 1 つのセッションを時刻の順に
harness recall list                                           # 保管したセッションの一覧と、保管の状態
```

- **既定で保管します。** 保管するのは、人とエージェントの発言の本文と、エージェントが打ったコマンドです。道具の出力と考えの過程は保管しません。長い文は 4000 バイトで切ります。ハーネスが起動したセッションに限らず、手で起動した、役割の無いセッションも入ります。
- **置き場は clone の外**（`XDG_STATE_HOME` の下の `agents-harness/recall/`）で、所有者だけが読めます。外へは送りません。
- **残す期間は 365 日**（最後の追記から数えます）。`.config/agent-harness.toml` の `[recall]` で、`keep_days` を変えるか、`enabled = false` で止められます。
- **打ったり貼ったりした秘密の値（token など）が、そのまま入り得ます。** 見分けて消すことは、確実にはできないので、しません。入れたくないリポジトリは止めてください。
- **前から在る会話の記録は、手で 1 回、取り込めます。** `harness recall import --check` が、取り込むセッションと件の数だけを数え（何も書きません）、`harness recall import` が取り込みます。対象は、打ったリポジトリの clone で動いたセッションの記録で、Claude が記録を消す前に打ちます。残す期間より古い記録は取り込みません。2 回打っても同じ件は増えません。
- 絞り込み（期間・役割・clone・Issue・agent・話し手）と、ほかのリポジトリを含める `--all` は、[docs/commands.md / recall](./docs/commands.md#recall)にあります。

# 始める

ハーネスは 1 つの実行ファイル `harness` として配り、届けるデータを同梱しています。Node や Python のような実行環境は要りません。動く環境は、glibc の Linux（WSL2 を含む）と Apple Silicon の macOS です。Intel の Mac と Windows では動きません。macOS では一部の機能が使えません。

必要なものは次のとおりです（詳しくは [docs/install.md / 必要なものと動く環境](./docs/install.md#必要なものと動く環境)）。

- いつも — [mise](https://mise.jdx.dev/getting-started.html)。
- 複数のエージェントを起動する（`harness start`）— tmux・tmuxp と、起動する CLI（Claude Code、Codex）。
- 既定の Pull Request の形で作業を渡す — GitHub の origin と、ログイン済みの `gh`。

1. ハーネスの CLI を入れます（[docs/install.md / ハーネスの CLI を入れる](./docs/install.md#ハーネスの-cli-を入れる)）。
2. 空のリポジトリか既存のリポジトリの中で、`harness init` を打ちます。
3. `harness doctor` で、設定が効いているかを確認します。

```bash
harness init
harness doctor
```

コマンドと注意は [docs/install.md / ハーネスのインストール](./docs/install.md#ハーネスのインストール)に、`harness init` の後に置かれるファイルの構成と役割は [docs/install.md / init 後のファイル構成と役割](./docs/install.md#init-後のファイル構成と役割)にあります。表示の言語は日本語と英語から選べます。

# 知っておく既定

- `harness start` が起動する Claude の引数で、モデル・effort と Remote Control（claude.ai からの操作）を指定します。使用量に影響します（[起動の形](./src/agents_harness/docs/multi-agent.md#起動の形)）。
- `harness start` が開く dashboard は、使用量を読むために、Claude Code の認証の token を `api.anthropic.com` に送ります。dashboard と `harness doctor` は、最新の Release を `api.github.com` に尋ねるとき、GitHub の token（`GITHUB_TOKEN`、無ければ `gh auth token`）を付けます（[外へ出る通信](./docs/dashboard.md#外へ出る通信)）。
- dashboard は、古い `claude`・`codex` を更新し、このリポジトリの古いバージョンで idle のセッションを再起動します（[キーと操作](./docs/dashboard.md#キーと操作)）。
- `harness start` は隣のディレクトリに Worker の clone を複数作り、`.env` を写します（[セッションと commit 前の検査](./src/agents_harness/docs/configuration.md#セッションと-commit-前の検査)）。
- `harness init` は、Claude Code の設定を変え、ライセンスの無いリポジトリには権利を許諾しない `LICENSE` を置きます（[init 後のファイル構成と役割](./docs/install.md#init-後のファイル構成と役割)）。
- mise が無いマシンでは、ハーネスの入口が mise の公式の導入スクリプトを取得して実行します（[必要なものと動く環境](./docs/install.md#必要なものと動く環境)）。

# 困ったとき

不具合の報告・提案・質問は [GitHub の Issues](https://github.com/Vaduz/agents-harness/issues) に、雛形を選んで書いてください。当面は、共同作業者でない人の Pull Request を受けません（→ [CONTRIBUTING.md / Contributing](./CONTRIBUTING.md#contributing)）。脆弱性は Issue に書かず、非公開で知らせてください（→ [SECURITY.md / Reporting a vulnerability](./SECURITY.md#reporting-a-vulnerability)）。

# 文書

- [docs/install.md / ハーネスのインストール](./docs/install.md#ハーネスのインストール) — CLI を入れる、新しく作る、既存のリポジトリに当てる、道具を入れる、入れた後の確認。
- [docs/upgrade.md / バージョンアップ](./docs/upgrade.md#バージョンアップ) — バージョンアップの前に読むもの、自動のバージョンアップ、すぐに上げる手順、seed の更新、CLI のバージョンアップ。
- [docs/dashboard.md / dashboard（harness watch）](./docs/dashboard.md#dashboardharness-watch) — 使い方、見えるもの、キーと操作、clone の群、外へ出る通信。
- [docs/commands.md / コマンドリファレンス](./docs/commands.md#コマンドリファレンス) — harness の下位コマンドの一覧と、それぞれの `-h` の出力（生成した文書）。
- [docs/doctor.md / doctor の項目](./docs/doctor.md#doctor-の項目) — `harness doctor` が点検する項目ごとの内容、3 つの観点がそれぞれ確認するもの、状態が決まる条件。
- [docs/development.md / ハーネスの開発](./docs/development.md#ハーネスの開発) — ハーネスそのものを開発する人向けの手順。

ここと「困ったとき」に挙げた文書以外は、エージェントが読む前提で書いています。

# ライセンス

Apache-2.0 です（[LICENSE](./LICENSE)）。各 Release のアーカイブには、ライセンス（LICENSE）と、同梱している第三者の部品の表示（THIRD-PARTY-LICENSES.txt・RUST-STD-COPYRIGHT.html）が入っています。
