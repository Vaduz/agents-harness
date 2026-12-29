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
（→ [言語ガード / 道具の置き場は消される前提で書く](./languages.md#道具の置き場は消される前提で書く)）。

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

# ハーネスが要る CLI の道具は mise の conf.d に置く

ハーネスは linter を自前で持たず、設定に書かれたコマンドを起動するだけなので、道具そのもののバージョンは
どこかで決めておく必要がある。決める場所はハーネスの持ち物の `src/agents_harness/harness-tools.toml` で、
mise はそれを `.config/mise/conf.d/harness-tools.toml` から読む。そのリポジトリが使う道具を書く
`.config/mise.toml` とは別のファイルにする。ハーネスのリポジトリの `.config/mise/conf.d/harness-tools.toml` は
package の中の実体への symlink（mise 2026.8.10 が symlink 越しに読むことを `mise ls --current` で
確認した。2026-09-26）。派生リポジトリには、sync が同じパスへ届けるファイルとして置く。ハーネスのリポジトリには、注釈だけを
英語にした写しが訳の置き場 `src/agents_harness/locales/en/` にもあり、道具のバージョンを変えるときは両方を直す。

分けるのは持ち主が違うため。ハーネスの道具をプロジェクトのファイルに混ぜると、ハーネスの更新で
保守できない。逆にプロジェクトの道具をハーネスのファイルに書くと、次の更新で消える。

- ハーネスが持つのはファイル 1 本で、`.config/mise/conf.d/` を clone ごとは持たない。clone ごと
  一致させると、派生リポジトリが同じ置き場に足したファイルを更新のたびに消すことになる（→
  [ハーネスが管理するファイルと派生リポジトリが管理するファイル](#ハーネスが管理するファイルと派生リポジトリが管理するファイル)）。
- バージョンを変えたい派生リポジトリは、ハーネスのファイルを編集せず、同じ道具をプロジェクト側に書く。
  両方に在るときはプロジェクト側が勝つ。
- 派生リポジトリでは mise が必須（bootstrap が固定したバージョンの harness を mise から起動するため。
  agents-harness の docs/distribution.md の「配布の方式」）。宣言した linter の道具は、在れば使う側で、
  入っていなければ黙って通す（→
  [言語ガード / 言語が無ければ黙って通す](./languages.md#言語が無ければ黙って通す)）。
- 宣言した道具が mise から見えているかは点検（`harness doctor` の C31）が見る。
  点検は導入しない。`mise install` を走らせると、点検がマシンの状態を変えることになる。
  派生リポジトリで mise が見つからなければ fail にする。ハーネスのリポジトリで mise が無ければ、この項目の
  実体と動作は確認しない欄になる（mise は在れば使う側）。宣言したのに入っていない道具は、実体の欄が `missing` になり、
  項目は一部実装がある（`partial`）で終了コード 1 になる（→ [言語ガード / 道具が無いマシンで赤くしない](./languages.md#道具が無いマシンで赤くしない)）。

外の道具のふるまいなので、測った条件を添える（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。
次は mise 2026.8.10・2026-09-21 の実測。

- `.config/mise.toml` と conf.d の両方に道具を書くと、`mise config ls` に両方のファイルが並び、
  `mise ls --current` は両方の道具を出す。
- プロジェクト側の設定が無い clone でも、conf.d だけで道具は解決する。プロジェクトの設定を
  リポジトリのルートに置く形と混ぜても同じで、サブディレクトリから起動しても解決する。
- 同じ道具を両方に書くと、`.config/mise.toml` の側のバージョンが `mise ls --current` に出る。
- `mise trust --show` が untrusted のディレクトリでも、ここに挙げた経路では道具が解決した。

# ドットで始まるディレクトリを飛ばす道具がある

`.agents/` はドットで始まるので、走査する道具によっては黙って対象から外れる。道具を足す
ときは対象指定を明示し、わざと壊して落ちることを確認する。ハーネスのリポジトリの TypeScript は
`src/agents_harness/` に在るのでこの clone では当たらない。派生リポジトリには `.agents/` が在り、そこに置く
ファイルを走査の対象に入れるときに当たる。実測した結果。

- TypeScript の wildcard は飛ばす。`tsconfig.json` の `include` が `**/*.ts` だけでは 0 件になる。
  `.agents/**/*.ts` を明示して当たる。
- `bun test` も飛ばす。`bun test .agents/…` と書くと 0 件で終わる（bun 1.4.2 の実測: exit 1 と
  `N files were searched`）。`./` を付けて `bun test ./.agents/…` と書くと拾う。bun は先頭が
  `.` のものをパスではなくフィルタとして読むため。`./` が要るのはドットで始まるパスのときだけで、
  `bun test src` と `bun test ./src` はどちらも拾う。`bun <ファイル>` のほうは `./` が要らない
  （パスとして解決する）。実測にはバージョンを添えること。ここは以前 exit 0 と記録してあったが、
  bun 1.4.2 では exit 1 で、バージョンによって変わる。bun 1.4.4 と 1.5.0 でも、exit 1 と `./` が要ることは同じだった（2026-12-24 の実測）。
- eslint の flat config は飛ばさない。対象指定の変更は要らない。
- prettier は対象の一覧を `git ls-files` から受け取る形なので、走査そのものをしない。

この罠は説明を増やしても防げなかった。3 か所に書いてあってなお、テンプレートの `docs/harness/overview.md` の
`[git.pre_commit] steps` の例が派生リポジトリで詰まる形のまま残っていた。
`harness check-derived` が `docs/harness/overview.md` のコードブロックを読み取り、組んだ派生の 1 回目で届けた hook を
使って実際に commit するところまで機械で見る（手元で回す。→
[検査の考え方 / 止めるかどうか](./checks.md#止めるかどうか)）。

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
