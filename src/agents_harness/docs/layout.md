# ファイルの配置

ハーネスが管理するファイルと、その保存先を説明する。ハーネスは、1 つの実行ファイル（`harness`）と、実行ファイルに同梱して配布するデータ
（package）でできている。
派生リポジトリの clone に何を置くかの決定は、agents-harness の docs/distribution.md の「派生リポジトリが持つもの」にある。

# ハーネスが管理するファイルと派生リポジトリが管理するファイル

派生リポジトリへ配布するファイル（bootstrap・git のフック・文書・skill・役割プロンプト・Codex のフックの設定）は、`.agents/` の下に置く
（agents-harness の docs/distribution.md の「派生リポジトリが持つもの」）。

- ハーネスのファイルは `.agents/` の 1 ディレクトリにまとめ、更新の単位も同じにする。
- ホストやツールが決まったパスで読むファイルは、そのパスに置く（`.claude/`・`.codex/`・`.config/mise/conf.d/`・`.github/workflows/`）。
- 派生リポジトリの `scripts/` は派生リポジトリのもので、ハーネスは変更しない。

どのリポジトリにもあるディレクトリは、次のとおり。

- `.config/` — 設定のディレクトリ。フックとチェッカーの固有の値は `.config/agent-harness.toml` に定義する（→
  [設定ファイル](./configuration.md#設定ファイル)）。
- `.agents/`・`.claude/`・`.codex` — ホストが決まった場所から読むエントリーポイント（→ [ホストが読むファイル](#ホストが読むファイル)）。
- `log/` — 実行時のログ（`agent/` はセッションごとの編集の記録）。中身は gitignore し、`.gitkeep` だけを追跡してディレクトリを残す。
- `tmp/` — 一時的な作業のディレクトリ。中身は gitignore し、`.gitkeep` だけを追跡する。規則は tmp-workspace の skill の
  「1 作業 1 ディレクトリ」にある。

派生リポジトリのファイルは、ハーネスが更新のたびに一致させるものと、派生リポジトリが自分で編集していくものに分かれる。

- 派生リポジトリが受け取るのはハーネスのファイルだけで、派生リポジトリの設定は上書きしない。
- 配布するファイルとマージするキーの一覧の定義は、ハーネスに同梱した `src/agents_harness/harness-delivery.toml` にある。ここには
  コピーしない（→ [設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。

分け方は 3 通りある。

## 配布するファイル

- `harness sync` は、配布するファイルを、固定したバージョンと一致させる。
- 配布するのは、bootstrap・git のフック・ハーネスの文書と skill・役割プロンプト・tmux の配置・ホストのフックの設定・CI の workflow などである。
- CI の workflow（`.github/workflows/harness-checks.yml`）は、設定の `[github] workflows = false` のリポジトリへは配布せず、配布済みなら次の
  `harness sync` が削除する。
- 派生リポジトリは、配布されたファイルを編集しない。編集しても、次の sync で戻る。
- ハーネスが配布をやめたファイルは、sync が派生リポジトリからも削除する。残すと、使わないファイルが増え、文書の参照と点検の項目が
  古いファイルを指し続けるためである。

skill は役割で 2 つに分かれる。

- `tmp-workspace`・`_template`・`doc-link-audit` はハーネスのふるまいの説明なので、ハーネスが変われば中身も変わる。
- `doc-maintenance` と `fix-issue` は、派生リポジトリが自分の作業の進め方に合わせて書き換える出発点なので、更新で上書きしない。

派生リポジトリの役割プロンプトは配布するファイルで、`.agents/harness/prompts/` にある。

- tmux の配置（`.agents/harness/tmuxp.yaml`）が役割プロンプトを読み、`harness start` が古い clone の判定にも使う。
- 配置も配布するファイルなので、役割プロンプトのディレクトリが変わるときは、同じバージョンアップで配置も変わる。
- リポジトリが自分の配置（`.config/tmuxp.yaml`）を置くと、`harness start` はそちらだけを読む。
- 自分の配置は派生リポジトリのもので、役割プロンプトのディレクトリが変わったときは、リポジトリが直す。

## seed

- seed は、最初の 1 回だけコピーし、その後は派生リポジトリが編集していくファイルである（設定・`AGENTS.md`・README など）。
- sync は seed を配布しない（→ [削除したファイルを参照するチェック](#削除したファイルを参照するチェック)）。
- seed の中身は、ハーネスに同梱した `src/agents_harness/template/` にある。名前は、派生リポジトリでのパスに `.seed` を付けたもの。
- まとめて適用する単位と過去のバージョンは、ハーネスに同梱した `src/agents_harness/harness-template.toml` が持つ。
- seed は `harness template apply` と `harness install` で受け取る（→ `harness template -h`・`harness install -h`）。
- 適用の記録が無い clone では `harness install` は seed を適用しないので、1 回目は人が `harness template apply` を実行する。
- 適用する訳の言語は、設定の `[language] repository` で決まる（言語を替えたときの扱いは
  [設定 / 表示の言語](./configuration.md#表示の言語)）。
- 配布をやめた seed のコピーは、編集していなければ sync が削除し、編集していれば変えずに表示する（→ `harness sync -h`）。

## 一部のキーをマージするファイル

- ハーネスに同梱した `src/agents_harness/harness-delivery.toml` の `[[merge]]` に、ファイルと、ハーネスが管理するキーを挙げる
  （`.claude/settings.json` の `hooks` や `env` など）。
- 挙げていないキーは、派生リポジトリが管理する。

`.claude/settings.json` をキー単位で扱うのは、1 つのファイルと 1 つのキーの中に、ハーネスの項目と派生リポジトリの項目が同居するためである。
たとえば `permissions.allow` には、ハーネスが配布する規則と、そのリポジトリが許可する規則が入る。

ハーネスが管理するキーも、丸ごと差し替えず、項目単位でマージする。丸ごと差し替えると、派生リポジトリが足した項目が更新のたびに消える。

- `hooks` — ハーネスのフックだけを入れ替え、派生リポジトリが足したフックは残す。ハーネスのフックは、command が bootstrap を指す項目である。
- `env` — ハーネスにある項目だけを上書きし、派生リポジトリが足した項目は残す。
- `permissions.allow`・`permissions.deny` — ハーネスの項目を足し、派生リポジトリの項目は残す。
- `autoMemoryEnabled` — ハーネスの値にする。
- ハーネスが後で `env`・`permissions.allow`・`permissions.deny` から外した項目は、派生リポジトリに残る。どの項目がハーネスのものだったかを
  記録していないためである。消すには手動で削除する。
- 改名前の名前と、以前の bootstrap のパスの許可の規則は例外で、sync が削除する（agents-harness の docs/distribution.md の「sync が取り下げる規則」）。

# 削除したファイルを参照するチェック

派生リポジトリは seed を削除してよく、言語のツールのディレクトリのように clone に置かないものもある。ハーネスの文書とコードは、その中の
パスを参照している。案内どおりに削除した、または置かなかった結果でチェックが失敗するなら、誤っているのはユーザではなくチェックのほうである。
`harness docs` と `harness doctor` は、無いものを次のように扱う。

`harness docs`（参照の実在の確認）は、次のように扱う。

- clone に無い 5 種類のもの（下の一覧）を指す参照は、対象外にする。
- 対象外にした件数は、要約行に出す。出さないと、チェックが働いているのか、参照が無いのかを区別できないためである。
- 対象外にするかは、clone にそのファイルがあるかで判断する。言語ガードの値で判断してはいけない。下の 5 つ目だけは、設定がそのファイルを
  配布しないことも条件にする。
  - ハーネスのリポジトリはルートに `package.json` を置かない（→ agents-harness の docs/architecture.md の「ルートのディレクトリ」）ので、
    言語ガードは無効になるが、ツールはすべてある。
  - 設定で判断すると、あるツールを「無いもの」として扱い、チェッカーの名前を変えても文書のチェックが何も知らせなくなる。

対象外にする 5 種類は、次のとおり。

- 言語のツールのディレクトリ。
  - 一覧の定義は、agents-harness の crates/agents-harness/src/languages/node.rs の `PLACES` にある。文書にはコピーしない。
  - チェッカーは package の中にあり、派生リポジトリの clone には置かない。
  - Node の設定（lint と整形の設定・`tsconfig.json` など）はテンプレートの seed で、その言語を使わない派生リポジトリは置かない。
  - ディレクトリが残っていて中のファイルの名前を変えたときは、失敗する。対象外になるのは、ディレクトリごと削除したときだけである。
- ハーネスのリポジトリが持たない seed と、seed の一覧から外した seed。
  - 前者の一覧の定義は、ハーネスに同梱した `src/agents_harness/harness-template.toml` の単位の `paths` にある（判定は agents-harness の
    crates/agents-harness/src/delivery/tree.rs の `deleted_seed`）。
  - 後者は、派生リポジトリの clone でも対象外になる。
- この clone が取らない単位の seed（派生リポジトリだけ）。
  - 別の単位の seed（`AGENTS.md` など）は、その単位だけが置くファイルを指すことがあり、単位を断った clone にはそのファイルが無い。
  - 対象は、記録（`.config/agent-harness-template.toml`）で断った単位と、適用する条件に合わない単位（ルートに README がある・言語が無い）の
    seed のうち、clone に無いもの（判定は agents-harness の crates/agents-harness/src/agents/template/withheld.rs の `places`）。
  - clone が自分で置いたファイルと、取っている単位が置いて clone が削除したファイルは、対象外にせず、無ければ失敗する。
  - 理由は agents-harness の docs/decisions/docs-checks.md の「取らない単位の seed を指す参照は文書の検査で実在を要求しない」にある。
- ハーネスが以前の構成で持っていて、今は無いディレクトリ（派生リポジトリだけ。バージョンの固定ファイルがあり、ハーネスのリポジトリでない clone）。
  - 派生リポジトリの ADR などが当時の構成として参照するので、実在を要求しない。
  - 一覧の定義は、agents-harness の crates/agents-harness/src/delivery/retired.rs の `RETIRED_PLACES` にある（判定は
    crates/agents-harness/src/delivery/tree.rs の `retired_places`）。
  - ファイル名だけで書いた参照（`[docs] allow_suffix_match` の末尾一致）は、削除したディレクトリにあったファイル（`RETIRED_FILES`）の末尾に
    一致するものだけを対象外にする。ディレクトリの接頭辞だけでは、ファイル名だけの参照がそのディレクトリを指すかを決められないためである。
  - そこに無かった名前は、失敗する。
- 設定で配布しないファイル（派生リポジトリだけ）。
  - `[github] workflows = false` の clone は CI の workflow を受け取らないが、seed の文書はそのパスを挙げる。
  - 一覧の定義は、ハーネスに同梱した `src/agents_harness/harness-delivery.toml` の `[[switch]]` にある（判定は agents-harness の
    crates/agents-harness/src/delivery/tree.rs の `switched_off_places`）。
  - 対象はそのファイルのパスだけで、親のディレクトリは含めない。名前を打ち間違えた参照と、ほかの workflow を指す参照は、失敗する。
  - 理由は agents-harness の docs/decisions/docs-checks.md の「設定で配布しないファイルを指す参照は文書の検査で実在を要求しない」にある。

`harness doctor` は、次のように扱う。

- seed を削除したこと自体は fail にしない。「置いていない」と「置いてあるが中身が食い違う」を分け、後者だけを fail にする。
- ハーネスのリポジトリでも派生リポジトリでも、seed が無いことは `missing` にする。
- 派生リポジトリの clone には seed の一覧（`src/agents_harness/harness-template.toml`）が無い。点検は、配布するファイルの一覧に無いものを
  派生リポジトリのものとして扱い、無ければ理由を付けた `missing`（実装されていない）にする。
- その直し方には、`harness template apply` で適用することを表示する。適用した記録があるのに削除したファイルは `--overwrite <単位>` で
  置き直す（agents-harness の ADR 0003）。設定ファイルは `harness init` が置く。
- 配布するファイルを点検するときも、案内どおりの操作の結果は失敗にしない、という同じ原則を使う。
- 言語のツールのディレクトリは、次のように扱う。
  - すべてあれば、通常どおり点検する。
  - すべて無ければ、その項目は `skipped` にする。
  - 一部だけ無ければ `defect` にする。削除し残しと削除しすぎは、点検が見つけるべき壊れ方である。
  - `[node] enabled = true` と書いてあるのにディレクトリが無いときも `defect` にする。

# サブコマンドの呼び方

ハーネスのツールを外から起動するときは、agents-harness のサブコマンドだけを指定する。

- 対象は、seed（README・設定・skill・CI の workflow）・git のフック・`package.json` の断片・派生リポジトリの設定
  （`[git.pre_commit] steps`）である。
- 内部の構成（`src/agents_harness/` の下）は、package の中に隠す。
- 呼び方は、起動する側の PATH で変わる（agents-harness の docs/distribution.md の「サブコマンドの実行方法」）。

```bash
# 人とエージェントのセッション（mise の shims か mise activate の PATH。clone の中では固定したバージョンが起動する）
harness <サブコマンド>
# フックの設定・git のフック・npm の scripts・CI のステップ（PATH に mise の shims があるとは限らないので、bootstrap をパスで呼ぶ）
.agents/harness/bin/bootstrap <サブコマンド>
```

- サブコマンドの一覧は `harness --help` が表示し、各コマンドの説明は `<サブコマンド> --help` が表示する。文書にはコピーしない。
- サブコマンドを指定しない参照は、呼び出しではなく場所を指すものだけである（断片をコピーする元、bun の preload に書くパスの例）。
  人がコピーする元と bun が直接読むパスなので、サブコマンドに置き換えられない。

# コマンドが対象にするリポジトリ

対象のリポジトリのルートは、agents-harness の crates/agents-harness/src/config/repo_root.rs の `find_root` の 1 か所で、対象の clone から決める。

- ツールもフックも、同じファイルの `root` を受け取る。フックの編集の記録などは、crates/agents-harness/src/hooks/util.rs の `repo_root` を経由する。
- 起点はプロセスの cwd である。フックが編集の記録などに使う `repo_root` では、payload の cwd が起点になる。

決め方は次の 3 つで、上が優先する。

- 起点が `CLAUDE_PROJECT_DIR` の clone の中にあれば、そのディレクトリ。
- それ以外は、起点から上へ `.git` を探し、最初に見つかったディレクトリ。
- 起点がどの git の clone にも属さなければ、`CLAUDE_PROJECT_DIR`。それも無ければルートは決まらず、cwd をそのまま使う。

ルートを指定する引数は、ツールごとには追加しない。

- 別の clone を対象にするときは、その clone を cwd にして起動する。
- `init` の `--target` は、ハーネスを適用する先の clone を指定する引数で、これとは別である。

# ホストが読むファイル

実体は 1 か所に置き、各ホストは、そこを指す symlink とフックの設定から読む。同じ規則のコピーを 2 つ持つと片方だけが古くなり、「Claude では
止まるが Codex では止まらない」状態が、何も知らせずに起きるためである。ホストのふるまいは、このリポジトリの commit と無関係に変わるので、
記述と実際が違えば測り直す（→
[文書の書き方 / 外部ツールのふるまいには測定の条件を書く](./documentation.md#外部ツールのふるまいには測定の条件を書く)）。

`.agents/` の直下には、決まった場所から読まれるものだけを置く。移動すると、読む側が見つけられなくなる。

- `.agents/skills/` — Codex がスキャンする場所で、`.claude/skills` の symlink もここを指す（→ [skill の読み込み](#skill-の読み込み)）。
- `.agents/hooks.json` — Codex のフックの設定。Codex は `.codex/hooks.json` を通して読む。`.codex` は実ディレクトリで、このファイルへの
  symlink を 1 つだけ持つ（→ [フックの設定の読み込み](#フックの設定の読み込み)）。
- 役割プロンプト — ホストは自分では読まない。tmux の配置（`.agents/harness/tmuxp.yaml`）が `$(cat …)` でパスを指定して
  `--append-system-prompt` に渡すので、ディレクトリを移すときは配置も直す。

## skill の読み込み

`.agents/skills` は、Codex が実際にスキャンする場所である。実体を 1 つ置けば、Codex はそこから読み、Claude Code は symlink を通して同じものを読む。

- リポジトリの中で Codex が skill を探すのは `.agents/skills` と `.codex/skills` で、Claude Code が探すのは `.claude/skills` である
  （試した場所の範囲。Claude Code 2.1.283・codex-cli 0.157.0、2026-09-26 の実測）。
- Claude — 実ディレクトリ `.claude/` の中の `skills` の symlink から読む。
- Codex — `.agents/skills` を直接読む。
- symlink は git が追跡するので、clone した先でもそのまま解決する。新しい clone に追加の手順は要らない。

`.claude` 自体を symlink にしてはいけない。

- Claude Code がプロジェクト設定の書き込みを拒否する（`ENOTDIR`）。
- 読み込みは通るので、skill とフックは有効なまま、書き込みだけが何も表示せずに失敗する。
- 失敗する書き込みには、permission の保存と、resume 用ファイルの書き出しなどがある。
- 該当する書き込みの数は確認していない。観測した Claude Code のバージョンは記録が無く、測り直していない（→
  [文書の書き方 / 外部ツールのふるまいには測定の条件を書く](./documentation.md#外部ツールのふるまいには測定の条件を書く)）。

個人の設定は追跡しない。`.claude/settings.local.json` は環境ごとに違うので、`.gitignore` に入れる。

## フックの設定の読み込み

- Claude — `.claude/settings.json`。フックは、このファイルの command に書いたパスから起動する。Claude Code は `.claude/hooks` を
  読まないので、`.claude/hooks` の symlink は置かない。
- Codex — フックの設定として読むのは `.codex/hooks.json` だけである。`.codex` は実ディレクトリにし、中に `.agents/hooks.json` への
  symlink（`.codex/hooks.json`）を 1 つだけ置く。
- `.codex` 自体は symlink にしない。Codex の workspace-write の sandbox を作れず、コマンドが 1 つも実行できない（codex-cli 0.157.1、
  2026-09-27 の実測）。
- ホスト固有のフックの設定は共有しない。matcher のツール名がホストごとに違う。

`.codex` の中身は hooks.json の symlink 1 つだけで、`.agents/` の下は `.codex/` の下に見えない。Codex は skill を `.agents/skills` から読むので、
`.codex/skills` は要らない。

Codex は、信頼を与えた clone でだけフックを起動する。

- Codex はフックの信頼を、設定ファイルのパスと内容のハッシュで記録する。設定の内容が変わったら、信頼を与え直す。
- 非対話の `codex exec` は、信頼の無いフックを確認せずに飛ばす。
- 派生リポジトリで Codex を非対話（`codex exec`）で使うときは、先に対話の `codex` で、その clone のフックに信頼を与える。
- 信頼の無い clone では guard が起動せず、止める規則は 1 つも適用されない。
- 信頼を与えた後の `exec` がフックを起動するかは測っていない（codex-cli 0.157.0、2026-09-27 の実測）。

## CLAUDE.md と AGENTS.md

ルートの `CLAUDE.md` は、`@AGENTS.md` の 1 行だけを書いて配布する。Claude Code が `AGENTS.md` をそのまま読むかどうかに関係なく、`AGENTS.md`
が読まれるようにするためである。

- `CLAUDE.md` は seed なので、すでにハーネスを入れたリポジトリには、更新で置き直さない。置かないと決めた派生リポジトリは、そのままでよい。
- `CLAUDE.md` があるのに `@AGENTS.md` の行で読み込まないと、`AGENTS.md` は読まれないので、点検が fail にする。
- `CLAUDE.local.md` は置かない。追跡しない自分用の指示を追加したつもりで、`AGENTS.md` がすべて読まれなくなることがある。
- 点検の C01 は、`CLAUDE.md` が `AGENTS.md` を読み込んでいない clone の `CLAUDE.local.md` も指摘する。
- 読まれたかどうかは `/memory` にも `/context` にも表示されないので、セッション開始時に project instructions として読み込まれた
  ファイルの行で確認する。

`CLAUDE.md` があると `AGENTS.md` が読まれないことと、1 行だけなら両方が読まれることは、出どころが違う。

- 前者は、公式ドキュメント（[Manage Claude's memory](https://code.claude.com/docs/en/memory) の
  "When AGENTS.md support is unavailable" と "When Claude Code reads AGENTS.md"）を 2026-09-19 に読んだもので、手元では測っていない。
- 後者は、Claude Code 2.1.278 で 2026-09-21 に確認した（→
  [文書の書き方 / 外部ツールのふるまいには測定の条件を書く](./documentation.md#外部ツールのふるまいには測定の条件を書く)）。

# skill の書き方と保存先

- skill の一覧は作らない。skill を読むホストは、起動時に各 SKILL.md の `description` を読むので、別に一覧を持つと 2 か所になる。
- 発動条件に当たったら、必ず本文を読む。`description` だけで済ませない。
- 実体は、ハーネスのリポジトリでは `src/agents_harness/skills/`、派生リポジトリでは `.agents/skills/` に置く。
- ホストが読むのは、エントリーポイントの symlink（`.claude/skills`・`.agents/skills`）からたどれる場所だけである。たどれない場所に置いた
  skill は発動しない（→ [ホストが読むファイル](#ホストが読むファイル)）。
- 前提（その言語が要る・GitHub が要る）は、`description` と本文の冒頭に書く。
- 新しく書くときのテンプレートと frontmatter の規則は、_template の skill の「frontmatter の規則」にある。
