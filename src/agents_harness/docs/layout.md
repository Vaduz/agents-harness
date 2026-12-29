# ファイルの配置

ハーネスが何を持ち、どこに置いているか。ハーネスは 1 つの実行ファイル（`harness`）と、それが同梱して届けるデータ
（package）でできている。
派生リポジトリの clone に何を置くかの決定は、agents-harness の docs/distribution.md の「派生リポジトリが持つもの」にある。

# ハーネスが管理するファイルと派生リポジトリが管理するファイル

派生リポジトリの clone では、ハーネスが持ち込むものを `.agents/` の 1 ディレクトリに閉じる。派生リポジトリの
`scripts/` は派生リポジトリの持ち物で、ハーネスは触らない。更新の単位も `.agents/` の 1 つにする。
派生リポジトリへ届けるファイル（bootstrap・git の hook・文書・skill・役割文・Codex の配線）は
`.agents/` の下に置く（agents-harness の docs/distribution.md の「派生リポジトリが持つもの」）。

どのリポジトリにもある置き場は、次のとおり。

- `.config/` — 設定の置き場。`.config/agent-harness.toml` が hook と検査器の固有値の正本（→
  [設定は 1 ファイル](./configuration.md#設定は-1-ファイル)）。
- `.agents/`・`.claude/`・`.codex` — ホストが決まった場所から読む入口（→ [ホストが読むファイル](#ホストが読むファイル)）。
- `log/` — 実行時に出るログ（`agent/` = セッションごとの編集台帳）。中身は gitignore で、
  `.gitkeep` だけを追跡してディレクトリを保つ。
- `tmp/` — 一時作業領域。中身は gitignore（`.gitkeep` だけ追跡）。規則は
  tmp-workspace の skill の「1 作業 1 ディレクトリ」。

派生リポジトリのファイルは、ハーネスが更新のたびに一致させるものと、派生リポジトリが自分で育てるものに
分かれる。受け取るのはハーネスのファイルだけで、設定は上書きされない。届けるファイルと混ぜるキーの一覧は
`src/agents_harness/harness-delivery.toml` が正本で、ここには書き写さない（→
[設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。

分け方は 3 通り。

## 配布するファイル

- 届けるファイル（ハーネスの持ち物）— `harness sync` が、固定したバージョンと一致させる。bootstrap・git の
  hook・ハーネスの文書と skill・役割文・tmux の配置・配線・CI の workflow（`.github/workflows/harness-checks.yml`。設定の
  `[github] workflows = false` のリポジトリへは届けない）など。派生リポジトリはここを編集しない。編集しても次の sync で戻る。
  ハーネスで届けなくなったファイルは派生リポジトリからも消す。消さないと、使われないファイルが更新のたびに溜まり、
  文書の参照や点検の項目が古いものを指したまま残る。

skill は役割で 2 つに分かれる。`tmp-workspace`・`_template`・`doc-link-audit` はハーネスのふるまいの説明なので、ハーネスが変われば
中身も変わり、`doc-maintenance` と `fix-issue` は派生リポジトリが自分の工程に合わせて書き換える出発点なので、更新で上書きしない。

派生リポジトリの役割文（届けるファイル）は `.agents/harness/prompts/` に置く。配置（`.agents/harness/tmuxp.yaml`）が役割文を読み、起動係が古い clone を
見分けるのに使う。配置も届けるファイルなので、役割文の置き場が変わっても同じバージョンアップで一緒に変わる。リポジトリが
自前の配置（`.config/tmuxp.yaml`）を置くと、起動係はそちらだけを読む。その配置は派生リポジトリの持ち物で、役割文の
置き場が変わったときは、リポジトリが直す。

## seed

- 初回だけ写すもの（seed）— 派生リポジトリが自分で育てるもの（設定・`AGENTS.md`・README など）。sync は届けない（→ [削除したファイルを参照するチェック](#削除したファイルを参照するチェック)）。
  正本は、ハーネスのリポジトリの `src/agents_harness/template/` に同梱した中身（派生リポジトリでのパスに `.seed` を
  付けた名前）で、単位と過去のバージョンは `src/agents_harness/harness-template.toml` が持つ。受け取り方は
  `harness template apply` と `harness install`（使い方は `harness template -h` と `harness install -h`）。
  記録の無い clone の 1 回目は人が `template apply` を打つ。
  seed をやめてハーネスの管理下のファイルに移したもの（CI の workflow と tmux の配置）や、なくしたもの（依存の監査と更新の workflow）の写しは、
  台帳（`src/agents_harness/harness-template.toml` の `[[retired]]`）が持つ過去のバージョンと同じ（手を入れていない）なら、sync が消す。手を入れた
  写しは書き換えも削除もせず、一覧に出す。
  seed の訳は `src/agents_harness/locales/<言語>/template/` に同じ名前で置き、設定の `[language] repository` の言語の訳が
  在ればその訳を当てる（言語を替えたときの扱いは
  [設定を埋める / 表示の言語は環境と設定で決める](./configuration.md#表示の言語は環境と設定で決める)）。

初回だけ写すものに当てる判定は `harness template apply`（agents-harness の
crates/agents-harness/src/agents/template/。ふるまいは `harness template -h`）が持つ。

## 一部のキーをマージするファイル

- ファイルの一部だけ混ぜるもの — harness-delivery.toml の `[[merge]]` に、ファイルとハーネスが持つキーを挙げる
  （`.claude/settings.json` の `hooks` や `env`）。挙げていないキーは派生リポジトリの持ち物。

`.claude/settings.json` をキー単位で扱うのは、`hooks` はハーネスの配線で `permissions` にはそのリポジトリが許すものが入るというように、
1 つのファイルに持ち主の違うものが同居しているため。

ハーネスが持つキーも丸ごとは差し替えず、項目単位で混ぜる。丸ごと差し替えると、派生リポジトリが
足した項目が更新のたびに消える。

- `hooks` — ハーネスの配線だけを入れ替え、派生リポジトリが足した hook は残す。ハーネスの配線は、
  command が bootstrap を指す項目。
- `env` などのほかのキー — ハーネスにある項目だけを上書きし、派生リポジトリが足した項目は
  残す。代償として、ハーネスから外した項目は派生リポジトリから消えない。どの項目が
  ハーネスのものだったかを記録していないため。

# 削除したファイルを参照するチェック

初回だけ写すものは派生リポジトリが消してよい。ところがハーネスの文書とコードはその中の
パスを名指ししているので、消したリポジトリで自己検査が赤くなる。案内どおりに消した結果として
検査が落ちるなら、落ちているのはユーザではなく検査のほう。道具の置き場と同じ形で扱う
（→ [ファイルの配置 / 削除したファイルを参照するチェック](#削除したファイルを参照するチェック)）。

- 参照の実在検査（`harness docs`）は、消された分を指す参照を対象外にする。
  対象外にした件数は要約行に出す。
- 点検（`harness doctor`）は、消したこと自体を fail にしない。
  「置いていない」と「置いてあるが中身が食い違う」を分けて、後者だけを落とす。
- 点検は、ハーネスのリポジトリでも派生リポジトリでも、初回だけ写すものが無いことは落とさずに `missing` にする。
- 派生リポジトリの clone には seed の台帳（ハーネスのリポジトリでは `src/agents_harness/harness-template.toml`）が無い。点検は、届けるファイルの一覧に無いものを
  派生リポジトリの持ち物として扱い、無いことを落とさずに理由つきの `missing`（実装されていない）にする。直し方には、`harness template apply`
  で当てること（記録上は当てたことがあり消したものは `--overwrite <単位>` で置き直す。agents-harness の ADR 0003）を出す
  （設定の雛形は init が置く）。

「案内どおりに消した結果で検査が落ちるなら、落ちているのは検査のほう」という考え方は、届けるファイルを
点検が見るときにも当てはめる。

言語の道具の置き場は、派生リポジトリの clone には無いことがある。検査器は package の中に在って派生リポジトリの clone に
置かず、Node の設定（lint と整形の設定・`tsconfig.json` など）はテンプレートの seed で、その言語を使わない
派生リポジトリは置かない。置き場の一覧は agents-harness の crates/agents-harness/src/languages/node.rs の `PLACES` が
正本で、文書には書き写さない。

文書はその置き場を名指しして説明している。置き場が無い clone にも参照だけが残るので、実在を要求すると、
その clone で参照の実在検査が赤くなる。置かないと決めた結果として検査が落ちるなら、落ちているのはユーザではなく
検査のほう。

- 参照の実在検査（`harness docs`）は、消された置き場を指す参照を
  対象外にする。対象外にした件数は要約行に出す（黙って飛ばすと、効いているのか参照が
  無いのかが読めない）。
- 引き金は設定ではなく clone の事実にする。言語ガードの値で判定してはいけない。ハーネスのリポジトリは
  ルートに `package.json` を置かない（→ agents-harness の docs/architecture.md の「ルートのディレクトリ」）ので
  ガードは無効に倒れるが、道具は全部在る。設定で判定すると、在る道具を「無いもの」として
  扱い、検査器を改名しても文書の検査が黙るようになる。
- 置き場が残っているなら要求は変わらない。ディレクトリはそのままで中のファイルを改名した
  場合は、いままでどおり落ちる。消えるのは置き場ごと消したときだけ。
- 点検も同じ事実を見る。置き場が全部在れば今までどおり、全部無ければその項目を `skipped`、
  一部だけ無ければ `defect` にする（消し残しと消し過ぎは、点検が見つけるべき壊れ方）。
  `[node] enabled = true` と書いてあるのに置き場が無い、という食い違いも `defect` にする。

参照の実在検査が「消された置き場」として扱うものは、この節の道具の置き場を含めて 4 つある。どれも上の
3 つの約束（clone の事実で決める・件数を要約行に出す・置き場が残っていれば今までどおり要求する）に従う。

- 言語の道具の置き場。一覧の正本は agents-harness の crates/agents-harness/src/languages/node.rs の `PLACES`。
- ハーネスのリポジトリが持たない seed。一覧の正本は `src/agents_harness/harness-template.toml` の単位の `paths`（判定は
  agents-harness の crates/agents-harness/src/delivery/tree.rs の `deleted_seed`）。
- この clone が取らない単位の seed。別の単位の seed（AGENTS.md など）は、その単位だけが置くファイルを指すことがあり、単位を断った
  clone にはそのファイルが無いので、実在を要求しない。効くのは派生リポジトリだけで、記録（`.config/agent-harness-template.toml`）で
  断った単位と、当てる条件に合わない単位（ルートに README が在る・言語が無い）の seed のうち、clone に無いものを外す
  （判定は agents-harness の crates/agents-harness/src/agents/template/withheld.rs の `places`）。clone が自分で置いたファイルと、
  取っている単位が置いて clone が消したファイルは外さず、今までどおり落とす。決めた理由は agents-harness の
  docs/decisions/docs-checks.md の「取らない単位の seed を指す参照は文書の検査で実在を要求しない」にある。
- ハーネスが前の形で持っていて、今は無い置き場。派生リポジトリの ADR などが当時の形として名指すので、
  実在を要求しない。一覧の正本は agents-harness の crates/agents-harness/src/delivery/retired.rs の `RETIRED_PLACES` で、
  固定して持つ。効くのは派生リポジトリだけ（バージョンの固定ファイルが在り、ハーネスのリポジトリでない clone。
  判定は同じく crates/agents-harness/src/delivery/tree.rs の `retired_places`）。
  - ファイル名だけで書いた参照（`[docs] allow_suffix_match` の末尾一致）は、消えた置き場の中に在った
    ファイル（`RETIRED_FILES`）の末尾に一致するものだけを外す。ディレクトリの接頭辞だけでは、ファイル名だけの
    参照がその置き場を指すのかを決められない。そこに無かった名前は今までどおり落ちる。

# サブコマンドの呼び方

ハーネスの道具を外から起動するときは、agents-harness の下位コマンドだけを名指す。初回だけ
写すもの（README・設定・skill・CI の workflow）、git の hook、`package.json` の断片、派生リポジトリの設定
（`[git.pre_commit] steps`）がこれに当たる。内部の置き場（`src/agents_harness/` の下の構成）は package の後ろに
隠す。呼び方は、起動する側の PATH で分かれる（agents-harness の docs/distribution.md の「サブコマンドの実行方法」）。

```bash
# 人とエージェントのセッション（mise の shims か mise activate の PATH。clone の中では固定したバージョンが起きる）
harness <下位コマンド>
# hook の配線・git の hook・npm の scripts・CI の工程（PATH に mise の shims が在るとは限らないので、bootstrap をパスで呼ぶ）
.agents/harness/bin/bootstrap <下位コマンド>
```

- 下位コマンドの一覧は `harness --help` が正本で、各コマンドの説明は `<下位コマンド> --help` が出す。文書には書き写さない。
- agents-harness を通らない参照は、呼び出しではなく場所を指すものだけ（断片を写す元、bun の preload に書く
  パスの例）。人が写す元・bun が直接読むパスなので、下位コマンドでは置き換えられない。

# コマンドが対象にするリポジトリ

ルートは agents-harness の crates/agents-harness/src/config/repo_root.rs の `find_root` の 1 か所で対象リポジトリの clone から
決め、道具も hook も同じファイルの `root`（hook の台帳などは crates/agents-harness/src/hooks/util.rs の `repo_root`
経由）を受け取る。決め方は次の 3 つで、上が優先する。

- 起点（プロセスの cwd。hook が台帳などに使う `repo_root` では payload の cwd）が
  `CLAUDE_PROJECT_DIR` の clone の中にあれば、そのディレクトリ。
- それ以外は、起点から上へ `.git` を探して最初に見つかったディレクトリ。
- 起点がどの git の clone にも属さなければ、`CLAUDE_PROJECT_DIR`（無ければ決まらず、cwd をそのまま使う）。

ルートを指す引数は道具ごとには足さない。別の clone を対象にするときは、その clone を cwd にして起動できれば足りる（init の
`--target` は、ハーネスを当てる先の clone を渡すためのもので、これとは別）。

# ホストが読むファイル

実体は 1 か所に置き、各ホストはそこを指す symlink と配線から読む。同じ規則の 2 つの写しは別々に腐り、「Claude では止まるが
Codex では止まらない」が黙って起きるため。ホストのふるまいはこのリポジトリの commit と無関係に変わるので、食い違ったら
測り直すこと（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

`.agents/` の直下に置くのは、決まった場所から読まれるものだけ。動かすと、読む側が見つけられなくなる。

- `.agents/skills/` — Codex が走査する場所そのもので、`.claude/skills` の symlink もここを指す（→
  [skill の読み込み](#skill-の読み込み)）。
- `.agents/hooks.json` — Codex の hook の配線で、Codex は `.codex/hooks.json`（`.codex` は実ディレクトリで、この
  ファイルへの symlink を 1 本だけ持つ）越しに読む（→ [フックの設定の読み込み](#フックの設定の読み込み)）。
- 役割文 — ホストは自分では読まない。起動係の配置（`.agents/harness/tmuxp.yaml`）が `$(cat …)` で
  パスを名指しして `--append-system-prompt` に渡すので、置き場を動かすときは配置の側を合わせる。

## skill の読み込み

`.agents/skills` は思いつきの名前ではなく、Codex が実際に走査する場所。実体を 1 つ置けば、
Codex はそこから読み、Claude Code は symlink 越しに同じものを読む。リポジトリの中で
Codex が skill を探すのは `.agents/skills` と `.codex/skills` で、Claude Code が探すのは
`.claude/skills`（試した置き場の範囲。Claude Code 2.1.283・codex-cli 0.157.0、2026-09-26 の実測）。

- Claude — 実ディレクトリ `.claude/` の中の `skills` の symlink。
- Codex — skill は `.agents/skills` を直接読む。
- symlink は git が追跡するので、clone 先でもそのまま解決する。fresh clone に追加の手順は要らない。

`.claude` 自体を symlink にしてはいけない。Claude Code 本体が、プロジェクト設定の
書き込みだけを親ディレクトリの `O_NOFOLLOW` かつ `O_DIRECTORY` で開いて拒否する（`ENOTDIR`）。
読み込みは realpath 越しに通るので、skill も hook の配線も効いていて、書き込みだけが無言で
失敗する。止まるのは permission の保存だけではない。resume 用ファイルの書き出しなど、
同じ判定を通る書き込みが他にもある。いくつあるかは確認していない。元の観測に
Claude Code のバージョンが残っておらず、測り直していないため
（→ [文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

個人設定は追跡しない。`.claude/settings.local.json` は環境ごとに違うので `.gitignore` に入れる。

## フックの設定の読み込み

- Claude — `.claude/settings.json`。
  hook は `.claude/settings.json` の command に書いたパスから起動され、Claude Code は `.claude/hooks` を
  読まない。`.claude/hooks` の symlink は置かない。
- Codex — hook の配線は `.codex/hooks.json` だけを読むので、`.codex` を
  実ディレクトリにし、中に `.agents/hooks.json` への symlink（`.codex/hooks.json`）を 1 本だけ置く。`.codex` そのものを
  symlink にしない（Codex の workspace-write の sandbox が組めない。codex-cli 0.157.1、2026-09-27 の実測）。
- ホスト固有の配線は共有しない（matcher のツール名がホストごとに違う）。

`.codex` の中身は hooks.json の symlink 1 本だけで、`.agents/` の下は `.codex/` の下に見えない。Codex は skill を
`.agents/skills` から読むので、`.codex/skills` は要らない。

Codex は、信頼を与えた clone でだけ配線の hook を起動する。
派生リポジトリで Codex を非対話（`codex exec`）で使うときは、先に対話の `codex` でその clone の hook に
信頼を与えておく。信頼の無い clone では guard が起きず、止める規則が 1 つも当たらない。信頼を与えた後の
`exec` が hook を起動するかは測っていない（codex-cli 0.157.0、2026-09-27 の実測）。

## CLAUDE.md と AGENTS.md

ルートの `CLAUDE.md` は `@AGENTS.md` の 1 行だけを置いて配る。Claude Code が `AGENTS.md` をそのまま読むかどうかに依らず、
`AGENTS.md` に行き着くようにするため。

初回だけ写す扱い（seed）にしてあるので、すでにハーネスを持っているリポジトリには
更新で置き直されない。置かない判断をした派生リポジトリはそのままでいられる。
中身を書き足すと `AGENTS.md` が落ちるので、そこは点検が止める。

`CLAUDE.local.md` は置かない。追跡しない自分用の指示を足したつもりで `AGENTS.md` が丸ごと
落ちる。点検の C01 はこれも見る。読まれたかどうかは `/memory` にも
`/context` にも出ないので、セッション開始時に project instructions として読み込まれた
ファイルの行で確認する。

この 2 つ（`CLAUDE.md` が在ると `AGENTS.md` が落ちること・1 行だけなら両方が読まれること）の
出どころを分けて書く。前者は公式ドキュメント（[Manage Claude's memory](https://code.claude.com/docs/en/memory)
の "When AGENTS.md support is unavailable" と "When Claude Code reads AGENTS.md"）を
2026-09-19 に読んだもので、手元では測っていない。後者は Claude Code 2.1.278 で
2026-09-21 に確認した（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

# skill の書き方と保存先

- 一覧を置かない。skill を読むホストは起動時に各 SKILL.md の `description` を読むので、
  別に一覧を持つと 2 か所目になる。
- 発動条件に当たったら必ず本文を読む。`description` だけで済ませない。
- 実体は、ハーネスのリポジトリでは `src/agents_harness/skills/`、派生リポジトリでは `.agents/skills/` に
  置く。ホストが読むのは入口の symlink（`.claude/skills`・`.agents/skills`）から辿れる場所だけで、辿れない場所に置くと永久に発動しない（→ [ホストが読むファイル](#ホストが読むファイル)）。
- 前提（その言語が要る・GitHub が要る）は `description` と本文の冒頭に書く。
- 新しく書くときの雛形と frontmatter の規則は、_template の skill の「frontmatter の規則」。
