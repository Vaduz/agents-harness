# ファイルの配置

ハーネスが何を持ち、どこに置いているか。ハーネスは 1 つの実行ファイル（`harness`）と、それが同梱して届けるデータ
（package）でできている。データの実体はハーネスのリポジトリ（agents-harness）の `src/agents_harness/` の下にある。実行ファイルのコードは同じリポジトリの crates/agents-harness/ の Rust の crate に在る。
派生リポジトリの clone に何を置くかの決定は、agents-harness の docs/distribution.md の「派生リポジトリが持つもの」にある。

# ハーネスが管理するファイルと派生リポジトリが管理するファイル

派生リポジトリの clone では、ハーネスが持ち込むものを `.agents/` の 1 ディレクトリに閉じる。派生リポジトリの
`scripts/` は派生リポジトリの持ち物で、ハーネスは触らない。更新の単位も `.agents/` の 1 つにする。
派生リポジトリへ届けるファイル（bootstrap・git の hook・文書・skill・役割文・Codex の配線）は
`.agents/` の下に置く（agents-harness の docs/distribution.md の「派生リポジトリが持つもの」）。

分かれていると 2 つ困る。派生リポジトリの `scripts/` がハーネスの持ち物と自分の持ち物の
混在になり、どれを更新してよいのか読めない。ハーネスを更新するときも、対象が 2 か所に散る。

ハーネスのリポジトリでは、道具の実体を package（`src/agents_harness/`）に置く。
`.agents/` に残るのは、ホストが決まった場所から読むもの（`.agents/skills` の symlink と `.agents/hooks.json`）だけ。
ホストはどちらの置き場でも入口の symlink と配線から読む（→ [ホストが読むファイル](#ホストが読むファイル)）。

ハーネスのリポジトリの置き場。実行ファイルのコードは crates/agents-harness/ に、実行ファイルが同梱するもの
（package）は全部 `src/agents_harness/` の下に置き、ルート直下にはそのどちらにも入らないものだけを置く。

- crates/agents-harness/ — 実行ファイル（`harness`）の crate。コード（src/ の下）は hook の本体（`hooks/`。
  止める側と止めない側の 2 系統があり、混ぜない →
  [止めるフックと止めないフック](./hooks.md#止めるフックと止めないフック)）と、検査する対象ごとの
  道具に分かれる（→ [コマンドが対象にするリポジトリ](#コマンドが対象にするリポジトリ)）。判定表は crate の
  統合テスト（tests/ の下）と、同じファイルの単体テスト。どのフックが止める側かは
  [操作を止めるフックは PreToolUse の guard だけ](./hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ)にある。
- `src/agents_harness/` — package。実行ファイルが build のときに取り込んで同梱するもの（届ける文書と設定と、
  TypeScript の検査器）。派生リポジトリにも開発用の build にも同じ読み方で届く。
  - `src/agents_harness/bin/bootstrap` — bootstrap（POSIX の sh）。派生リポジトリへ `.agents/harness/bin/bootstrap` として
    届き、hook の配線・git の hook・npm の scripts はこれをパスで呼ぶ。ハーネスのリポジトリでは cargo が build した
    harness（`target/debug/harness`）を起動する（→ [サブコマンドの呼び方](#サブコマンドの呼び方)）。
  - `src/agents_harness/docs/` — ハーネスの文書。形とその理由はここにある。`AGENTS.md` は目次だけを
    持ち、見出し単位でここを指す（→ [AGENTS.md は目次だけを持つ](./documentation.md#agentsmd-は目次だけを持つ)）。
  - `src/agents_harness/skills/` — 発動条件つきの手順書（→ [skill の書き方と保存先](#skill-の書き方と保存先)）。
  - `src/agents_harness/prompts/` — 起動時に system prompt へ足して使う役割文。複数のエージェントで
    回すときの Organizer と Worker の分が在る（→ [セッションの起動と管理 / 役割ごとのフラグ](./sessions.md#役割ごとのフラグ)）。
  - `src/agents_harness/githooks/` — git の hook。clone ごとの設定（core.hooksPath）でここを指す。
  - `src/agents_harness/schema/` — `harness message` のメッセージのファイルと記録の行の JSON Schema。実行ファイルが同梱するだけで、
    派生リポジトリへは届けない。検証の実装は Rust で手で書き、判定表が Schema の必須のキーと実装が合うことを見る。
  - `src/agents_harness/locales/` — 訳。出力の文面の訳（messages.toml と help.toml）は実行ファイルが同梱して読むだけで、
    派生リポジトリへは届けない（→
    [設定を埋める / 表示の言語は環境と設定で決める](./configuration.md#表示の言語は環境と設定で決める)）。届けるファイルの
    訳（文書・役割文・skill・package.fragment.json）と、その節の対応表 sections.toml も置き、訳は設定の言語がその言語の clone で
    原文の代わりに届く（→ [文書の書き方 / 訳は原文の節と対で持つ](./documentation.md#訳は原文の節と対で持つ)）。
  - 台帳 — 機能の登録簿（`src/agents_harness/harness-features.toml`）と、派生リポジトリへ届けるファイルの一覧
    （`src/agents_harness/harness-delivery.toml`）と、テンプレートの seed の単位と過去のバージョンの台帳
    （`src/agents_harness/harness-template.toml`。→ [ハーネスが管理するファイルと派生リポジトリが管理するファイル](#ハーネスが管理するファイルと派生リポジトリが管理するファイル)）。
  - `src/agents_harness/ci/` — ハーネスが管理して届ける CI の workflow（harness-checks.yml。派生リポジトリでは
    `.github/workflows/harness-checks.yml`）。
  - `src/agents_harness/template/` — テンプレートの seed の中身。派生リポジトリでのパスに `.seed` を付けた名前で置き、
    sync は届けない（→ [ハーネスが管理するファイルと派生リポジトリが管理するファイル](#ハーネスが管理するファイルと派生リポジトリが管理するファイル)）。
  - `src/agents_harness/harness-tools.toml` — ハーネスが要る CLI の道具の宣言（→
    [ハーネスが要る CLI の道具は mise の conf.d に置く](#ハーネスが要る-cli-の道具は-mise-の-confd-に置く)）。
- `tests/` — TypeScript の検査器の単体テスト（bun で回す）。実行ファイルには入らない。
- `docs/` — ハーネスのリポジトリ自身の文書。ユーザ向けの文書と、開発の手順、package 化の設計、決定の記録
  （`docs/decisions/`）、ADR（`docs/adr/`）を置く。派生リポジトリへは届けない。
- `.config/` — 設定の置き場。`.config/agent-harness.toml` が hook と検査器の固有値の正本（→
  [設定は 1 ファイル](./configuration.md#設定は-1-ファイル)）。
- `.agents/`・`.claude/`・`.codex` — ホストが決まった場所から読む入口（→ [ホストが読むファイル](#ホストが読むファイル)）。
- `.github/` — ハーネスのリポジトリ自身の workflow（Release の資産を展開して macOS で起動を確認する）。`.github/README.md` は作らない。
  GitHub はリポジトリの README を `.github/` → ルート → `docs/` の順に探すので、置くとルートの
  `README.md` の代わりに表示される。
- `log/` — 実行時に出るログ（`agent/` = セッションごとの編集台帳）。中身は gitignore で、
  `.gitkeep` だけを追跡してディレクトリを保つ。
- `tmp/` — 一時作業領域。中身は gitignore（`.gitkeep` だけ追跡）。規則は
  tmp-workspace の skill の「1 作業 1 ディレクトリ」。
- `Cargo.toml`・`Cargo.lock`・`rustfmt.toml` — Rust の workspace と依存の固定と整形の設定。バージョンは
  crates/agents-harness/Cargo.toml の `[package] version` に書く。

機能の単位で何が在るかは `src/agents_harness/harness-features.toml` が正本。1 機能につき、何を防ぐか・
無いと動かない前提と在れば使う前提・成り立たせているファイル・有効化のキー・効くホスト・
確認方法とその欠けを持つ。この一覧はここに書き写さない。上の並びは置き場で、機能とは 1 対 1 に
ならない（1 つの機能が複数の置き場にまたがり、1 つの置き場に複数の機能が入る）。

バージョンには名前（tag）を付ける。派生リポジトリのユーザが、どのバージョンを取り込んだか・何をまだ取り込んで
いないかを、SHA ではなく名前で読めるようにするため。

- 名前は `v<メジャー>.<マイナー>.<パッチ>`。パッチは検査や
  文書の修正、マイナーは派生リポジトリの更新の手順が変わるバージョン、メジャーは `harness sync` だけでは
  受け取れず、派生リポジトリに手作業が要るバージョン。
- 注釈付きの tag（`git tag -a`）で打つ。名前を引くときは注釈付きの tag だけを数えるので、軽量の tag
  （手元の作業用の印）は混ざらない。
- 打つのは、検証を終えた main の commit。外向きの操作なので、人が確認してから打ち、
  `git push origin <tag>` で送る（複数エージェントで回すときは、Organizer がユーザに確認して打つ）。
  打った tag は動かさず、消さない。派生リポジトリが名前でそのバージョンを指すため。
- tag が実行ファイルのバージョンになり、tag はリリースする commit に打つ。バージョンは crates/agents-harness/Cargo.toml の
  `[package] version` に書く（agents-harness の docs/release.md の「バージョンと tag」）。tag を打つ前に、
  `harness release-check <tag>` で、名前の形・Cargo.toml のバージョンが名前と同じこと・
  その tag がまだ無いこと・既存の tag より新しいこと・作業ツリーが clean で HEAD が origin の main に在ることを
  確認する。ハーネスのリポジトリでだけ回る（開発用の下位コマンド）。tag は打たない。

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

skill が 2 つに割れているのは、役割が違うため。`tmp-workspace`・`_template`・`doc-link-audit` は
ハーネスのふるまい（一時領域の使い方・新しい skill の書き方・文書間リンクの監査）を説明するもので、
ハーネスが変われば中身も変わる。`doc-maintenance` と `fix-issue` は出発点で、派生リポジトリが自分の
検査コマンドや自分の工程に合わせて書き換える。後者を更新で上書きすると、育てたものが毎回消える。

派生リポジトリの役割文（届けるファイル）は、`.agents/` の直下ではなく `.agents/harness/prompts/` に置く。ハーネスが
届けるものを `.agents/harness/` の下に閉じるため。配置（`.agents/harness/tmuxp.yaml`）が役割文を読み、起動係が古い clone を
見分けるのに使う。配置も届けるファイルなので、役割文の置き場が変わっても同じバージョンアップで一緒に変わる。リポジトリが
自前の配置（`.config/tmuxp.yaml`）を置くと、起動係はそちらだけを読む。その配置は派生リポジトリの持ち物で、役割文の
置き場が変わったときは、リポジトリが直す。ハーネスのリポジトリは、自前の配置を持たず、package の中の配置と役割文を読む。

## seed

- 初回だけ写すもの（seed）— 派生リポジトリが自分で育てるもの（設定・`AGENTS.md`・README など）。sync は届けない（→ [削除したファイルを参照するチェック](#削除したファイルを参照するチェック)）。
  正本は、ハーネスのリポジトリの `src/agents_harness/template/` に同梱した中身（派生リポジトリでのパスに `.seed` を
  付けた名前）で、単位と過去のバージョンは `src/agents_harness/harness-template.toml` が持つ（agents-harness の
  ADR 0003）。受け取り方は `harness template apply` と `harness install`（使い方は `harness template -h` と `harness install -h`）。
  記録の無い clone の 1 回目は人が `template apply` を打つ。
  seed をやめてハーネスの管理下のファイルに移したもの（CI の workflow と tmux の配置）や、なくしたもの（依存の監査と更新の workflow）の写しは、
  台帳（`src/agents_harness/harness-template.toml` の `[[retired]]`）が持つ過去のバージョンと同じ（手を入れていない）なら、sync が消す。手を入れた
  写しは書き換えも削除もせず、一覧に出す（理由は agents-harness の docs/decisions/sync.md の「外した seed の写しは手を入れていなければ消す」）。
  seed の訳は `src/agents_harness/locales/<言語>/template/` に同じ名前で置き、設定の `[language] repository` の言語の訳が
  在ればその訳を当てる（言語を替えたときの扱いは
  [設定を埋める / 表示の言語は環境と設定で決める](./configuration.md#表示の言語は環境と設定で決める)）。

初回だけ写すものに当てる判定は `harness template apply`（agents-harness の
crates/agents-harness/src/agents/template/。ふるまいは `harness template -h`）が持つ。

## 一部のキーをマージするファイル

- ファイルの一部だけ混ぜるもの — harness-delivery.toml の `[[merge]]` に、ファイルとハーネスが持つキーを挙げる
  （`.claude/settings.json` の `hooks` や `env`）。挙げていないキーは派生リポジトリの持ち物。

`.claude/settings.json` をキー単位で扱うのは、1 つのファイルに持ち主の違うものが同居して
いるため。`hooks` はハーネスの配線で、`permissions` はそのリポジトリが何を許すかの判断。
ファイル単位で「ハーネスの持ち物」にすると `permissions` が消え、「派生リポジトリの持ち物」に
すると hook の配線が更新されない。どちらも避けたいので、キーで分ける。

ハーネスが持つキーも丸ごとは差し替えず、項目単位で混ぜる。丸ごと差し替えると、派生リポジトリが
足した項目が更新のたびに消える（hook の配線が実際に外れた）。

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
- 点検が見分ける clone の形は、ハーネスのリポジトリ（crates/agents-harness/Cargo.toml の `[package] name` が
  agents-harness の clone。crates/agents-harness/src/config/repo_root.rs の `declares_harness`）と、それ以外の派生リポジトリの 2 つ。
  どちらも、初回だけ写すものが無いことは落とさずに `missing` にする。
- 派生リポジトリの clone には seed の台帳（ハーネスのリポジトリでは `src/agents_harness/harness-template.toml`）が無い。点検は、届けるファイルの一覧に無いものを
  派生リポジトリの持ち物として扱い、無いことを落とさずに理由つきの `missing`（実装されていない）にする。直し方には、`harness template apply`
  で当てること（記録上は当てたことがあり消したものは `--overwrite <単位>` で置き直す。agents-harness の ADR 0003）を出す
  （設定の雛形は init が置く）。
- 機能の登録簿（`src/agents_harness/harness-features.toml`）は、ハーネスの持ち物（`files`）と、
  テンプレートが置くもの（`template_files`）を列で分ける。点検の T12 が、登録簿とこの clone・doctor の項目が
  食い違っていないかを見る。
- 判定表の仮リポジトリは、走らせている clone ではなく自分で組み立てた雛形から作る。ハーネスを
  入れただけの clone で check と点検を回す工程（`harness harness-only`）と doctor の判定表は、実行ファイルを入れて init
  した clone で組み直して commit 前の工程に戻した。テンプレートの形が要る check-derived は、
  空の git の clone に実行ファイルで init して同梱した seed を当てた clone で組み直し、手元で回す。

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
# ハーネスのリポジトリ（mise の固定を置かないので bootstrap をパスで呼び、bootstrap が cargo の build した harness を起動する）
src/agents_harness/bin/bootstrap <下位コマンド>
```

- 置き場を移したとき、道具を直接名指していた派生リポジトリの持ち物（seed の 10 ファイル・
  51 行と `package.json`）と、clone ごとの hook を全部書き換えることになった。下位コマンドを通していれば、
  置き場を移しても package の中の対応表を直すだけで済む。
- 下位コマンドの一覧は `harness --help` が正本で、文書には書き写さない。道具ごとの説明は
  `<下位コマンド> --help` が道具の説明を出す。
- 起動するコマンドは 1 つ（agents-harness）にする。道具ごとにコマンドを置くと、コマンドの一覧そのものが
  名指される場所になり、置き場を移すときと同じ書き換えがコマンドの数だけ起きる。
- agents-harness を通らない参照は、呼び出しではなく場所を指すものだけ（断片を写す元、bun の preload に書く
  パスの例）。人が写す元・bun が直接読むパスなので、下位コマンドでは置き換えられない。

# コマンドが対象にするリポジトリ

守ることは 4 つ。

- 検査したい対象ごとに module（ディレクトリ）を分ける。名前は「何を見るか」で付ける。
  置き場に迷うものは、対象を先に決めてから置く。
- 判定は I/O（ファイル・子プロセス・出力）を持たない関数に閉じ、I/O は呼ぶ側に置く。判定を I/O と
  混ぜるとテストできなくなる。判定表は crate の統合テスト（crates/agents-harness/tests/）か、同じファイルの
  単体テストに置く。
- 意味空間をまたぐものだけ crate の直下（言語ガード・設定・届けるファイルの一覧など）と、TypeScript の側の
  `_lib/` に置く。片方の下に置いて他方から読みに行かない。またぐかどうかは読み手の直感ではなく、実際に
  どこから使われているかで決める。
- 直接起動するもの（bootstrap・git の hook・skill に同梱した道具）は shebang と実行権限を両方持ち、それ以外
  （コードと同梱のデータ）はどちらも持たない。食い違いは doctor の T14 が見る（ハーネスのリポジトリの package と
  判定表）。

対象の名前の例は、Rust の側が `agents/`（エージェントの設定）・`doc/`（ドキュメント）・`skill/`（スキル）・
`lint/`（追跡ファイルそのもの）、TypeScript の検査器の側（package の中）が `code/`（ソースコード）・`deps/`（依存）と、
またぐ共有の `_lib/`。hook の本体は `hooks/` に置く。Rust の側には、これらに加えて、共有部品（設定・届けるファイル・
表示の言語など）や、commit 前の runner・開発用の道具・起動の記録のディレクトリがある。crate の module の一覧は
`crates/agents-harness/src/main.rs` の `mod` の並びが正で、ここには写さない（→
[文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。
意味空間を持たないもの（CLI の下位コマンドの対応表・起動係など）は crate の直下に置く。

いまの規模では、1〜2 本しか入らない置き場がある（`git ls-files src/agents_harness` で数えられる）。
規模だけを見れば平置きのほうが軽い。それでもこうするのは、置き場の規約は最初から形になっていないと
後から入らないため。空に近い置き場は、そこに何を足せばよいかを示す型でもある。

置き場の名前を言語で付ける（`rust/` と `node/`）形は採らない。読み手が知りたいのは「何を見る道具か」で
あって実装言語ではない。同じ対象を別の言語で足したくなったときに置き場が割れる。Rust のコードが crate に、
TypeScript の検査器が package に在るのは、build の単位（実行ファイルと、それが同梱するデータ）が違うためで、
どちらの中も対象で分ける。

実行ファイルが読む package のファイルは、build のときに取り込んだものを package の中のパス（`src/agents_harness/`
相対）で引く（agents-harness の crates/agents-harness/src/data.rs）。実行ファイルの位置から置き場を探す細工は
しない。

リポジトリのルートは、道具の位置からは引かない。階層が深くなると親の数がディレクトリごとに変わり、
数え直して書き分けると次の移動でまた壊れる。それ以前に、道具の置き場は点検や更新の対象と同じとは
限らない（別のリポジトリの中から道具を起動すると、道具の在るリポジトリを点検していた）。
ルートは agents-harness の crates/agents-harness/src/config/repo_root.rs の `find_root` の 1 か所で対象リポジトリの clone から
決め、道具も hook も同じファイルの `root`（hook の台帳などは crates/agents-harness/src/hooks/util.rs の `repo_root`
経由）を受け取る。決め方は次の 3 つで、上が優先する。

- 起点（プロセスの cwd。hook が台帳などに使う `repo_root` では payload の cwd）が
  `CLAUDE_PROJECT_DIR` の clone の中にあれば、そのディレクトリ。
- それ以外は、起点から上へ `.git` を探して最初に見つかったディレクトリ。
- 起点がどの git の clone にも属さなければ、`CLAUDE_PROJECT_DIR`（無ければ決まらず、cwd をそのまま使う）。

起点を第一の根拠にするのは、起動する側が子プロセスごとに選んで渡せる値だから。判定表は仮リポジトリを
cwd にして道具を起動する。環境変数は子へそのまま受け継がれるので、これを先にすると、hook の配下から
別の clone へ起動した道具まで元のプロジェクトを指す。`CLAUDE_PROJECT_DIR` を起点がその中にあるときだけ
効かせるのは、入れ子のリポジトリ（`tmp/` に置いた clone など）の中で hook が起きても、プロジェクトの
設定と台帳を使い続けるため（道具の位置から引いていた頃と同じふるまい）。起点が別の git の clone にあれば
見ない。この環境変数は Bash ツールの子プロセスには渡らない（Claude Code 2.1.283、2026-09-26 に実測）が、
渡るようになっても、別のリポジトリへ移って起動した道具がセッションのプロジェクトを指さないようにする
ため。起点がどの git の clone にも属さないときに限って使うのは、hook がどの cwd で起動されるかを測って
いないため。git の外で起動された hook が、設定を見つけられずに既定値で動くことを避ける。
`.git` は git を起動せずに探す。guard は Bash 呼び出しのたびにここを通るので、そのたびに git を起動する
コストを払わない。git の hook から受け継いだ `GIT_DIR` も、これで見ないことになる。ルートを指す
引数は道具ごとには足さない。別の clone を対象にするときは、その clone を cwd にして起動できれば足りる（init の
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

実体は 1 か所に置き、各ホストはそこを指す symlink と配線から読む。同じ規則の 2 つの写しが
別々に腐るのが最悪の形で、「Claude では止まるが Codex では止まらない」が黙って起きる。

`.agents/` の直下に置くのは、決まった場所から読まれるものだけ。動かすと、読む側が見つけられなくなる。

- `.agents/skills/` — Codex が走査する場所そのもので、`.claude/skills` の symlink もここを指す（→
  [ホストが読むファイル](#ホストが読むファイル)）。
- `.agents/hooks.json` — Codex の hook の配線で、Codex は `.codex/hooks.json`（`.codex` は実ディレクトリで、この
  ファイルへの symlink を 1 本だけ持つ）越しに読む（→ [ホストが読むファイル](#ホストが読むファイル)）。

この節のホストのふるまいは、元の観測にバージョンが残っていない。2026-09-19 時点で入っていたのは
Claude Code 2.1.278 と codex-cli 0.155.1 で、Claude 側の入口（`.claude/` の symlink 越しの
読み込みと clone 先での解決）はこのバージョンで効いていることを確認した。2026-09-26 に
Claude Code 2.1.283 と codex-cli 0.157.0 で両方の側を測り直した（この節の末尾）。Codex の hook は、
2026-09-27 にユーザが信頼を与えた clone で測った（同じく末尾）。
どちらもこのリポジトリの commit と無関係に変わるので、食い違ったら測り直すこと（→
[文書の書き方 / 外の道具のふるまいは測った条件を添える](./documentation.md#外の道具のふるまいは測った条件を添える)）。

- 役割文 — ホストは自分では読まない。起動係の配置（`.agents/harness/tmuxp.yaml`）が `$(cat …)` で
  パスを名指しして `--append-system-prompt` に渡すので、置き場を動かすときは配置の側を合わせる。

## skill の読み込み

`.agents/skills` は思いつきの名前ではなく、Codex が実際に走査する場所。実体を 1 つ置けば、
Codex はそこから読み、Claude Code は symlink 越しに同じものを読む。リポジトリの中で
Codex が skill を探すのは `skills` と `.codex/skills` で、Claude Code が探すのは
`.claude/skills` だった（試した置き場の範囲。この節の末尾の 2026-09-26 の実測）。

- Claude — 実ディレクトリ `.claude/` の中の `skills` の symlink。
- Codex — skill は `.agents/skills` を直接読む。
- ハーネスのリポジトリ — skill の実体は `src/agents_harness/skills/` に置き、`.claude/skills` と
  `.agents/skills` をそこへの symlink にする。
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
  symlink にしない（Codex の workspace-write の sandbox が組めない。この節の末尾の 2026-09-27 の実測）。
- ハーネスのリポジトリ — hook は `.claude/settings.json` と `.agents/hooks.json` の
  command が bootstrap に `hook <名前>` を付けて起動し、bootstrap は cargo が build した harness を起動する。
  `.claude/hooks` は置かない。
- ホスト固有の配線は共有しない（matcher のツール名がホストごとに違う）。

`.codex` の中身は hooks.json の symlink 1 本だけで、`.agents/` の下は `.codex/` の下に見えない。Codex は skill を
`.agents/skills` から読むので、`.codex/skills` は要らない。

2026-09-26 の実測。ソースを `.agents/` の外へ移したときにホストが読むかを確認した。条件は
Claude Code 2.1.283・codex-cli 0.157.0・Linux（WSL2）、このリポジトリの clone（HEAD c7508ef）。
試した symlink とファイルは追跡せず、測り終えてから HEAD の状態へ戻した。以下で「ルート直下の
skills」は、`skills` を写して試しの skill を 1 本足した、追跡しないディレクトリを指す。

Claude Code は、clone のルートで別のセッションを非対話で開始して観察した。

```bash
claude -p --model haiku --output-format stream-json --verbose --include-hook-events \
  --no-session-persistence --setting-sources project --session-id <uuid> '<prompt>' < /dev/null
```

- skill が一覧に出たか — 出力の `init` の行の `skills` に名前があるか。
- skill が発動したか — `--disallowedTools=Read,Bash,Glob,Grep` を足し、Skill の道具で試しの skill を
  起動するよう頼んで、本文にだけ書いた文字列が答えに出るか。ファイルを読む道具を切ってあるので、
  本文を渡せるのは Claude Code だけになる。
- hook が起きたか — hook の応答の行（hook の名前と終了コード）と、試しの hook が残した印。
  試しの hook は stdin の JSON からイベント名と `session_id` を取り出し、自分のパスと一緒に
  作業用の 1 ファイルへ 1 行足して exit 0 で終わる（stdout には何も出さない）。

Claude Code の結果。

- 基準（HEAD の配線のまま） — `skills` に `skills` の 5 本が出た。SessionStart の 3 本・
  UserPromptSubmit・Stop が exit 0 で起きた。
- `.claude/skills` をルート直下の skills への symlink にした — 試しの skill が一覧に出て、
  Skill の道具で本文が渡った。
- `.claude/skills` を実ディレクトリにし、中に skill ごとの symlink（`../../skills/<名前>`）を置いた —
  置いた分だけ一覧に出て、本文も渡った。
- `.claude/skills` を消した — プロジェクトの skill は 1 本も出なかった。`skills` も
  ルート直下の skills も、Claude Code は自分では読まない。
- `.claude/hooks` を消した — 基準と同じ hook が全部起き、PreToolUse の guard も exit 0 で返った。
- command を `/usr/bin/python3 "$CLAUDE_PROJECT_DIR/src/hooks/probe.py"` にした hook を SessionStart・
  UserPromptSubmit・PreToolUse（matcher は `Bash`）に足した — 3 つとも起き、`CLAUDE_PROJECT_DIR` は
  clone のルートだった。ただし足した先は `.claude/settings.json` ではなく、起動したセッションの
  `--settings` の引数。測っていた側のセッションが自分のプロジェクト設定を書き換える操作は、
  Claude Code の auto mode の判定が拒否した。プロジェクト設定から読んだ場合は測っていない。
- 同じ clone で動いていた測る側のセッションにも、`.claude/skills` を付け替えた直後に、試しの skill が
  使えるようになったという通知が届いた。動いているセッションも `.claude/skills` の付け替えを読み直す。

Codex の skill は、モデルを呼ばない `codex debug prompt-input 'hello'` で確認した。出力の
`Skill roots` の表に、読んだ置き場が実パスで並ぶ。

- 基準 — リポジトリの根は `skills` の 1 つ。`.codex` が `.agents` を指すので `.codex/skills` は
  同じ実体で、1 つの根として出る。
- `.codex` を実ディレクトリにし、`.codex/skills` に試しの skill を置いた — 根が 2 つになり、
  `.codex/skills` と `skills` の両方の skill が出た。
- `.codex` を `src/codex`（中に `skills`）への symlink にした — 根は symlink を解決した実パス
  （`src/codex/skills`）で出た。
- `skills` をルート直下の skills への symlink にした — 根は解決した実パスで出て、skill も出た。
- 実ディレクトリの `skills` の中に skill ごとの symlink を置いた — その skill も出た。
- `skills` を無くした — ルート直下の skills を置いても、`.claude/skills` をそこへ向けても、
  リポジトリの根は 1 つも出なかった。
- この clone はユーザの Codex の設定で信頼したプロジェクトになっていない（設定を読んで確認した）が、
  skill は読まれた。

Codex の hook は、信頼の無い clone（2026-09-26）と、信頼を与えた clone（ユーザ、2026-09-27）で測った。

- 信頼の無い clone（2026-09-26）— `.codex` を `src/codex` への symlink にし、そこへ試しの hook の配線（SessionStart・
  UserPromptSubmit・PreToolUse）を置いて、`codex exec --json --ephemeral -s read-only` でシェルを
  1 回使わせた。コマンドは走ったが、試しの hook は 1 つも起きなかった。この clone は信頼した
  プロジェクトでもなく、hook の信頼の記録も無い。
- この測定では信頼を与えて測らなかった。信頼を記録するとユーザの Codex の設定を書き換える。その回だけ信頼を
  飛ばす `--dangerously-bypass-hook-trust` は、Claude Code の auto mode の判定が拒否した。`.codex` の無い
  clone で `.agents/hooks.json` を読むかも、同じ理由で測っていない。
- 信頼を与えた clone（ユーザ、2026-09-27。codex-cli 0.157.0・model gpt-6-astra。agents-harness の main を
  新しく clone して `uv sync --python /usr/bin/python3` した clone で、配線は `.agents/hooks.json` を `.codex`
  越しに読む形、command は当時の入口の `hook guard agent=codex`）— 対話の `codex` に `git add -A` を頼むと
  「Blocked by hook」で止まり、理由は guard の deny の文面そのままだった。その後、ユーザの Codex の設定の
  `[hooks.state]` に、`<clone>/.codex/hooks.json:pre_tool_use:0:0` の形のキー（値は trusted_hash と
  enabled の 2 つ）が増えた。Codex は `.codex` の下の配線の pre_tool_use を hook として扱い、信頼をその配線
  ファイルのパスと内容のハッシュで記録する。
- 同じ clone で、信頼を与える前に回した非対話の `codex exec -s workspace-write` では、hook は 1 つも起きず、
  `git add -A` は exit 0 で通った。信頼の問い合わせも、記録の追加も無かった。非対話の `exec` は、信頼の無い
  hook を問い合わせずに走らせない。

派生リポジトリで Codex を非対話（`codex exec`）で使うときは、先に対話の `codex` でその clone の hook に
信頼を与えておく。信頼の無い clone では guard が起きず、止める規則が 1 つも当たらない。信頼を与えた後の
`exec` が hook を起動するかは測っていない。

2026-09-27 の実測（codex-cli 0.157.1・Linux（WSL2）。モデルを呼ばない手順だけで測った）。
`.codex` を `.agents` への symlink にしていた clone で、Codex の sandbox が workspace-write のとき、道具のコマンドが
1 つも走らなかった（同じ日に Codex のペインを起動する作業で測った）ので、形を比べた。

- `codex sandbox -P :workspace -C <clone> -- <コマンド>`（workspace-write の sandbox）で、`.codex` が symlink の clone は
  `cannot enforce sandbox read-only path <clone>/.codex because it crosses writable symlink <clone>/.codex` で停止する。
  出どころは Codex の linux-sandbox/src/bwrap.rs（実行ファイルの中の文字列）。Codex は書ける根の中の `.codex` と
  `.agents` を読み取り専用にするので、`.agents` が symlink の clone も同じく停止する。手元に残る codex-cli の
  0.140.0 から 0.157.1 までの 12 バージョンが、どれも同じエラーだった（0.134.0 は sandbox の起動方法が違い、比べられなかった）。
  `-P` を付けない `codex sandbox` は read-only の sandbox で、書ける根が無いのでこのエラーは出ない。
- `.codex` を実ディレクトリにすると通る。中身が `.agents/hooks.json` や `.agents/skills` への symlink でも通り、
  `.codex` は読み取り専用になる。`.codex` が無い clone も通る。
- skill は、`codex debug prompt-input` で見ると、どの形でも `.agents/skills` から読まれた（`.codex/skills` は要らない）。
- hook は、app-server の hooks/list で見た（信頼は、作業用の CODEX_HOME の設定で試しの clone に与えた。ユーザの設定は
  書いていない）。Codex が読むのは `.codex/hooks.json` だけで、`.codex` が無い clone では `.agents/hooks.json` を読まない。
  実ディレクトリの `.codex` の中の hooks.json は、symlink でも実ファイルでも読まれた。hook の key
  （`<clone>/.codex/hooks.json:pre_tool_use:0:0` の形）と中身のハッシュは symlink の `.codex` のときと同じなので、
  形を変えても与えた信頼はそのまま当たる。

上の実測から、ソースの置き場（ルート直下の skills や src）を `.agents/` の外に置いたときに
ホストに読ませる形を並べる。ハーネスのリポジトリは、skill の 1 つ目の形と hook（Claude）の形を採った。

- skill — 実体をルート直下に置き、`.claude/skills` と `skills` をそこへの symlink にする。
  2 本とも実測で読まれた。`.codex/skills` は置かない（Codex は `.agents/skills` を読む。2026-09-27 の実測）。
  `.codex/skills` を Codex の入口にしても読まれるが、`skills` と別の実体にすると根が 2 つに増える。
- skill（派生リポジトリで自分の skill と混ぜるとき） — `.claude/skills` と `skills` を
  実ディレクトリにし、配る skill を 1 本ずつ symlink で置く。両方のホストで読まれた。
- どちらのホストも、ルート直下の置き場を自分では読まない。入口の symlink を省く形は採れない。
- hook（Claude） — `.claude/settings.json` の command からソースの置き場を直接指す。
  `.claude/hooks` の symlink は Claude Code には要らない。起きることは `--settings` 経由でだけ測った。
- hook（Codex） — 実ディレクトリの `.codex` の中の hooks.json（配線への symlink）から読める command でソースの
  置き場を指す。信頼を与えた clone では起き、
  deny が Codex に効いた（2026-09-27 のユーザの実測）。信頼の記録は配線のパスと内容のハッシュに結び付くので、
  配線の中身が変われば信頼し直すことになる（付け替えた後に信頼し直すところは測っていない）。

## CLAUDE.md と AGENTS.md

ルートの `CLAUDE.md` は `@AGENTS.md` の 1 行だけを置いて配る。一度は消した判断を戻したもので、
理由は、派生先の設定がテンプレートからは決められないこと。Claude Code が `AGENTS.md` を
そのまま読むかどうかはユーザの `/config` とバージョンに依り、読まなくても何も言わない。
1 行の `CLAUDE.md` を置けば、どちらでも `AGENTS.md` に行き着く。消したときは
「無ければ読まれる」側だけを見ていて、読まれない側の条件を配る側で塞げていなかった。

初回だけ写す扱い（seed）にしてあるので、すでにハーネスを持っているリポジトリには
更新で置き直されない。置かない判断をした派生リポジトリはそのままでいられる。
中身を書き足すと `AGENTS.md` が落ちるので、そこは点検が止める。

`CLAUDE.local.md` は置かない。追跡しない自分用の指示を足したつもりで `AGENTS.md` が丸ごと
落ちる。これが一番踏みやすく、点検の C01 はこれも見る。読まれたかどうかは `/memory` にも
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
