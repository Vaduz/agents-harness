# 点検とチェック

チェックは 3 種類ある。どれもハーネスの実行ファイル（`harness`）のサブコマンドで、コードの配置は agents-harness の
docs/architecture.md の「crate の module の配置」にある。

- 点検（`harness doctor`）— エージェントの設定が有効かを調べる。
- commit 前のチェック（`harness docs` など）— 壊れた形を見つけると commit を止める。
- 定期精査（`harness claims`）— 宣言の無い識別子が残っていると commit を止める。数えられる主張は一覧にするだけで、直すかどうかは読み手が決める。

# doctor の観点と項目の状態

doctor は、各項目を 3 つの観点で点検し、観点ごとの値を別々に返す。設定が書かれていても動くとは限らないので、設定があることを合格の
根拠にせず、設定があることから発火した回数を推定しない。観点は次の 3 つで、括弧の中は `harness doctor` が出力する名前、英字は `--json` の
キーである。

- `configured`（設定）— 宣言がある。設定に書かれていて、読める形をしている。
- `installed`（実体）— 宣言が指すもの（ファイル・interpreter・symlink の解決先）が実在する。
- `invocation`（動作）— 実際に動かして、期待どおりの結果が出た。

観点の値は `pass`・`fail`・`missing` と、確認しない観点（`--json` では `null`）である。項目の状態は `implemented`・`defect`・`partial`・
`missing`・`disabled`・`skipped` の 6 つである。これらの意味の定義はこの節にあり、他の文書はコピーせず、ここを参照する。

人向けの文書だけは、読み手がこの文書に移らずに doctor の出力を読めるように、意味のコピーを持ってよい。派生リポジトリの人向けの文書は、ルートの `README.md` と `docs/harness/overview.md` で、記法の
チェックから `[docs.markup_exempt]` で除外する（→ [文書の書き方 / 使ってよい記法](./documentation.md#使ってよい記法)）。ハーネスが配布する seed の
`docs/harness/overview.md.seed`（agents-harness の src/agents_harness/template/ と src/agents_harness/locales/en/template/）は、この意味の表の
コピーを持つ。この節の意味を変えるときは、同じ変更でその表も直す。表現は違ってよいが、意味はそろえる。

## 観点の結果

観点の値は次の 4 つである。

- `pass` — 確認して、期待どおりだった。
- `fail` — 確認して、期待と違った。
- `missing` — ユーザが設定を書く・ツールを入れる・ファイルを置くまで、その観点は成り立たない。
- 確認しない観点（`null`。`-v` では `—`）— doctor がその観点を確認しない。理由は evidence の `notCheckedHere` に出る。項目の状態の
  判定には使わない。

観点を確認しない観点にしてよい理由は 3 つだけである。

- 構造上、確認できない。ホストの内部でしか分からないこと、手元から見えないこと（secret があるかどうかなど）、ハーネスのリポジトリは
  配布元であること。Codex がエントリーポイントを読み込んだかは記録するイベントが無いので、ここに当たる。観測できるフックの発火は、各ホストの
  フックの設定から起動する子の項目が持つ。
- 同じ項目の別の観点が `fail` で、この観点には進めない（連鎖）。
- ネットワークや履歴に依る観測ができない。最新の Release や GitHub の最新の run を取得できないとき、ホストの記録がまだ無いとき、doctor が起動した
  外のプロセス（登録したチェック・git・この実行ファイルのサブコマンド）が時間内に終わらないときが当たる。

ネットワークや履歴に依る観測ができないときは、終了コードがマシンや時刻で変わらないように、`missing` にせず、確認しない観点にする。このとき
直し方は持たない。

GitHub の最新の run（GH・GH-token の動作の観点）は、`gh` で取得できれば `pass` か `fail` にする。失敗した run があれば、項目は `defect` になる。
次のときは確認しない観点にする。

- 取得できない（`gh` が無い・ログインが無い・ネットワークが無い）。
- `doctor --local`（commit 前のチェックが使う）。
- GitHub Actions の run の中（前の run の結果を読むと、失敗した run の後の run が全部失敗する）。

どの観点でも、次のことを守る。

- 実行していないもの、確認していないものは `pass` にせず、確認しない観点か `missing` にする。たとえば、ホストが実際にどのバージョンの指示を
  読んだかは doctor から分からないので、確認しない観点にする。
- 読んだ人の次の行動を出す。`fail` には直し方を、`missing` には次にすることを `remediation` に出し、確認しない観点には理由を出す。
- `implemented` の項目の `remediation` は空にする。空でなくてよいのは、すでに動いているものを良くするためにユーザができること（任意の設定を
  書く・CLI を更新する・公開しない名前の一覧を置く）を注として伝える項目だけである。

## 項目の状態

項目の状態は、確認した観点（確認しない観点を除いた観点）の値から決める。

- `implemented` — 確認した観点が全部 `pass`。
- `defect` — 確認した観点に `fail` が 1 つでもある。
- `partial` — `pass` の観点と `missing` の観点が混ざり、`fail` は無い。宣言したのに入っていないツールもここに入る。
- `missing` — 確認した観点が全部 `missing`。未設定（設定が空・seed が無い）の項目はここに入る。
- `disabled` — 設定で無効にしてある（`enabled = false` など）。理由は evidence の `reason` に出て、既定の表示に出る。
- `skipped` — 次のどれかで、対象にしない。理由は evidence の `reason` に出て、行は `-v` のときだけ出る。
  - 言語ガードかリポジトリの種類で対象から外れた。
  - 対象が 1 つも無い。
  - AI を呼ぶ項目（`H`）で、`--with-ai` を付けずに実行した。

確認した観点が 1 つも無い項目は doctor の誤りなので、`defect` にする。T03 も指摘する。

終了コードは、`defect` か `partial` の項目が 1 つでもあれば 1、それ以外は 0 である。`harness init` した直後の clone は、設定が空なので
`missing` と `skipped` の項目が多く、`defect` と `partial` は 0 件で、終了コードは 0 になる。

`skipped` と `disabled` は「実行しなくてよい」と読まれるので、実行が必要なチェックをこの 2 つにしない（→
[言語ガードとツール](./languages.md#言語ガードとツール)）。

# doctor の実行と出力

```bash
harness doctor
```

出力の形式（行のマーカー・重要度・項目の状態・並び・`--json`）と引数は `harness doctor -h` にある。

`implemented`・`disabled`・`skipped` 以外の項目（`defect`・`partial`・`missing`）は、行の下に、次にすることと次の場所を出す。ハーネスのリポジトリでは
リポジトリ相対パス、派生リポジトリではソースがリポジトリ名とバージョンつきになる。

- 概要 — 機能のレジストリで、その項目を `doctor` に挙げた機能の行。何を防ぐかは `prevents` にある。ハーネスのリポジトリでだけ出る。
- ソース — その項目を返す doctor の関数の行。何を確認するかは docstring にある。
- 導入方法 — 何を書くか、何を入れるかを説明した文書の節。項目との対応の定義は
  agents-harness の crates/agents-harness/src/agents/doctor/items.rs の `ITEMS` にあり、文書のチェックが見出しの実在を確認する。

`disabled` と `skipped` の項目は理由だけを、`remediation`（注）がある `implemented` の項目は次にすることだけを出す。

# AI を呼ぶ項目

ホスト（Claude Code・Codex）が配布した設定を実際に守るかは、ホストを起動しないと分からない。この確認は `H` の項目が持つ。
`H` の項目はホストのエージェントを起動して AI を呼び、AI のクォータを消費するので、`--with-ai` を付けたときだけ実行する。付けない
`harness doctor` はホストのコマンドを 1 つも起動せず、所要時間と終了コードは `H` の項目が無いときと変わらない。

- H01 — Claude Code が `.claude/settings.json` の `permissions.deny` の `.env` の読み取りの拒否を守る。
- H02 — Claude Code が `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を守り、次の指示の候補を出さない。
- H03 — Codex が `AGENTS.md` を読む。C01 の Codex 側にあたる。Codex には読み込みを記録するフックが無いので、ホストに尋ねて確認する。
- H04 — Claude Code が PreToolUse の guard を呼び、その判定（deny）を守る。C04-claude は設定のコマンドを自分で起動して判定を読むだけで、
  ホストが実際に呼ぶかは確認しない。

`--with-ai=H01,H03` のように項目の id を指定すると、その項目だけを実行する。指定した名前が項目でないとき、または CI（環境変数 `CI` か
`GITHUB_ACTIONS` が、空・`false`・`0` 以外で設定されている環境）でフラグを付けたときは、何も起動せず終了コード 2 で止める。

フラグを付けないとき、`H` の項目は `skipped` で、理由はフラグの名前を示し、終了コードに影響しない。`--json` では `state` が `skipped`、3 つの
観点が `null`、`evidence.reason` に理由、`evidence.needsFlag` に `--with-ai` が入る。要約には、`--with-ai` で実行できる項目の数と id の行が出る。

フラグを付けたときの 3 つの観点は、次の意味になる。

- 設定 — 項目が確認する設定がこの clone にある。H01 は `permissions.deny` の `Read(./.env)` など、H02 は `env` の変数が `"false"`、H03 は
  `AGENTS.md`、H04 は PreToolUse の guard の設定である。無ければ `missing` で、直し方は `harness sync` かフックの設定である。`missing` の
  項目はホストを起動しない。
- 実体 — ホストの実行ファイルがあり、認証されている。`claude auth status --json` の `loggedIn` と `codex login status` の終了コードで確認し、
  どちらも AI を呼ばない。ホストが無い、または認証されていないのはマシンの事実でこの clone の不具合ではないので、`missing` にせず、
  確認しない観点にして理由を出す。
- 動作 — ホストを起動して観測した結果。守っていれば `pass`、守っていなければ `fail` で項目は `defect` になる。観測できなかったとき（モデルが
  読もうとしなかった・対照が成り立たない・タイムアウト）は `fail` にせず、確認しない観点にして、理由と実行し直す方法を `notCheckedHere` に出す。

観測は、どの項目でも次のように行う。

- この clone の外の一時ディレクトリに仮のリポジトリを作る。本物のファイルは書き換えない。
- evidence には真偽だけを書き、秘密の値と応答の全文は書かない。
- ホストは 1 度に 1 つずつ起動し、1 回の起動は 120 秒で打ち切る。
- 起動した回数は要約の行に出る（`ホストのエージェントを N 回起動した`）。

確認できる範囲の限界は、機能のレジストリ（`src/agents_harness/harness-features.toml`）の `gaps` に書く。H01 は Read のツールだけを確認し、
Bash で `cat` した場合は確認しない。H02 が確認するのは、ホストの環境に変数が入ることと、候補を作るリクエストが無いことで、対話の入力欄の
表示は確認しない。

# commit 前のチェック

commit 前のチェックを実行する runner は `harness check` である。引数・モード・出力・終了コードは `harness check -h` にある。

runner は、設定に書かれたコマンドの文字列を shell で起動するだけなので、言語を問わない。Node のチェックをコマンドとして登録する方法は
[言語ガードとツール / Node のチェックにコマンドを登録する](./languages.md#node-のチェックにコマンドを登録する)にある。ステップには閉じた標準入力を
渡すので、標準入力を読むステップも EOF を待って停止しない。

仕組みは次の 4 つだけである。

- lane — 同じ lane のステップは書いた順に直列に実行し、違う lane は並列に実行する。重いチェックと軽いチェックを別の lane に置くと、軽いほうが
  先に失敗する。
- failFast — 同じ lane で 1 つ失敗すると、その lane の後続は実行しない。違う lane は止めない。
- docs_only — commit に入るファイルが `.md` と `.txt` だけのときに実行するステップを絞る。文書のチェックには必ず付ける。付けないと、文書だけを
  直す commit で文書のチェックが実行されない。
- parallel — 同時に実行する lane の数の上限（`[git.pre_commit] parallel`。0 なら lane の数）。

`docs_only` の絞り込みは、次のように適用する。

- 読むのは commit に入る変更（staged のパス。`git diff --cached --name-only`）だけである。上流（`@{upstream}`）・merge-base・HEAD との差は
  読まない。
- staged が空のとき（commit の後、push の前、`origin/<既定のブランチ>` を merge した後など）と、変更を取得できないときは、絞り込まず、全部の
  ステップを実行する。衝突の無い merge は commit 前のフックを実行しない（git 2.43.0 で測った）。
- そのため、push の前に実行する `harness check` は、commit のときより狭くならない。
- 範囲を狭くする必要があるステップは、そのステップのコマンドで範囲を決める。`git rev-parse @{u}` の上流は、branch の最初の push の前には無く、
  push の後は `origin/<branch>` であって既定のブランチではない。

runner が自分で持つステップは 2 つある。フックの設定の読み取り（`wiring-json`）と、追加した行のキーの確認（`key-check`）である。どちらも lane より
先に実行し、`steps` が空でも、文書だけの変更でステップが絞られていても実行する。

## 実行中と失敗の出力

実行中の表示、`-q`・`--json` の出力、長い出力の切り方は `harness check -h` にある。ステップの出力そのものは、並列の lane で行が混ざるので、
実行中は表示しない。

通ったステップの出力は、行頭が `— ` の行だけを、結果の行の後に `— <lane>/<id>: <本文>` の形で出す。`-q` でも出し、`--json` では出さない。
`— ` の行は、ツールが無いなど、通ったが実行しなかったことを伝える行である。runner が見るのは行頭の文字だけなので、毎回の commit に出る必要の
ない通常の行は `· ` で始める。

失敗したステップの出力が 6,000 バイトを超えるときは、全文を clone の `log/test/output/` のファイルに書き、省略の行がその絶対パスを示すので、
もう一度実行せずに読める。ファイルは新しい順に 20 件を残し、git は無視する。CI と、ファイルを書けないとき（読み取り専用の clone や sandbox）は、
全文を出力する。

## フックの設定の読み取り

`wiring-json` は、commit に入るハーネスのフックの設定が JSON のオブジェクトとして読めるかを確認する。対象は、ホストがプロジェクトの設定として
読む `.claude/settings.json` と `.agents/hooks.json` で、ハーネスのリポジトリでは package の中の `src/agents_harness/wiring/` の 2 つのファイルも
対象にする。フックの設定が JSON として読めないと、ホストはそのファイルを読まず、guard が動かない。

- 言語のチェックではなく、runner 自身が JSON を読むので、特定の言語は要らない。
- `steps` が空でも、文書だけの変更でステップが絞られていても実行する。
- `[git.pre_commit] enabled = false` の clone では実行しない（→
  [設定 / ふるまいのオンとオフ](./configuration.md#ふるまいのオンとオフ)）。その clone で読めない設定が commit されたときは、点検の C04（Claude と
  Codex のフックの設定）と C11（開始時の通知）が `fail` にする。
- 読むのは commit に入る中身（index）である。git がフックに渡す index をそのまま読むので、`git commit -- <パス>` でも commit する中身を確認する。
  壊れた内容がワーキングツリーにだけあり、別のパスを commit するときは、止めない。
- 合格の条件は、JSON として読めて、最上位がオブジェクトであること。sync がマージの前に読むときの条件と同じである。
- 止めたときは、ファイル・行・列と、読めない間に有効でなくなるものを出力する。

## 追加した行の API キーと秘密鍵の確認

`key-check` は、commit で追加する行に API キーや秘密鍵の形をした値があると、commit を止める。

読むもの:

- commit に入る中身（index）の追加する行。削除する行と、前からある行は読まない。
- ファイル名を変えたときは、そのファイルの行を全部、追加する行として読む。
- `tmp/` のファイルを `git add -f` したものと、文書だけの commit も読む。
- NUL を含むログと、属性で binary とされたファイルも読む。

規則は 2 種類ある。規則の名前と形の定義は agents-harness の crates/agents-harness/src/checks/keys/rules.rs にある。

- サービスがキーに付ける形（秘密鍵のブロックと、AWS・GitHub・Anthropic・OpenAI・Slack・Google・Stripe のキー）。秘密鍵は、見出しが行の末尾にあるか、
  見出しの後にエスケープした改行と base64 が続く行を対象にする。
- `named-value` — 名前が secret・token・password・api_key・access_key・private_key などで終わる代入に、16 文字以上で英字と数字を含む値を書いた
  行。JSON・`NAME=value`・YAML・コードの形を読む。

`named-value` は次の値を通す。

- `$` で始まる参照（`${{ secrets.X }}` など）、`process.env.X` のようなフィールドの参照、関数の呼び出し。
- URL、ファイルのパス、環境変数の名前（大文字と `_`）、単語を `-`・`_`・`.` でつないだ名前。
- `sha256-`・`sha512-` で始まる hash。
- `example`・`dummy`・`changeme`・`your_`・`xxxx` などを含む仮の値。
- 10 文字以上の自分の名前を含む値（`private_key: PKCS8PrivateKeyTypes`）。
- 名前が secret などの語で終わらない代入（`secretName`・`password_hash`・`api_key_env`）。

次の値は見つけられず、通る。

- 形を知らないキー。
- `named-value` が読む代入のうち、16 文字より短い値、数字の無い値、空白を含む値。
- `named-value` が読む代入のうち、`<>{}()` か `://` を含む値（URL に書いた password を含む）と、`/`・`$`・`%` で始まる値（base64 の秘密は `/` で
  始まることがある）。
- 名前と値が別の行にある形（manifest の `name:` と `value:` など）と、`Authorization: Bearer …`。

次の clone・commit・操作では確認しない。

- `git commit --no-verify`、フックを設定していない clone、`check pre-commit` を呼ばない `[git.pre_commit] provider` のフック。
- git が `pre-commit` を起動しない操作が作る commit。git 2.43.0 で測ったのは、衝突の無い `merge`・`cherry-pick`・`rebase`、`revert`、`am`、
  衝突を解いた後の `rebase --continue` である。`commit`・`commit --amend`・衝突を解いた merge を終える commit・`cherry-pick --continue` は
  確認する。
- `pre-push` のフックも確認しない。

差分の範囲は次のとおり。

- merge を終える commit では、どの親にも無い行だけを対象にする。
- `--amend` は直す前の commit との差を読むので、直す前の commit にある値は確認しない。

見つけたときは、次のようになる。

- ファイル名・行番号・規則の名前と、進め方を出力する。値は、出力にも記録にも書かない。ファイル名にキーの形があれば、その部分を `***` にする。
- lane のステップは 1 つも実行しない。linter やテストが、その行を出力と `log/test/output/` に書かないようにするためである。
- git が失敗したときは、失敗した git のコマンドの名前だけを出力して止める。

キーでない行は、規則の名前と理由を書いて通す。

- その行に `harness:allow-key <規則>: <理由>` を書く。
- コメントを書けないファイルは、`[git.pre_commit] key_check_allow` に `{ path, rule, reason }` を書く。値は commit に入る設定ファイルから読むので、
  設定ファイルも同じ commit に入れる。
- 規則の名前が無いか知らないもの、理由が無いものは、行を通さない。
- `key_check_allow` に、使えない項目か、commit の中身に無い path の項目があると、ステップは失敗する。残った項目が、後で同じ path に追加するファイルを
  通さないようにするためである。

`[git.pre_commit] key_check = false` はこのステップだけを無効にする。`enabled = false` の clone でも実行しない。

# git のフックと steps

git の hook は、追跡する置き場（`.agents/harness/githooks/`）に置き、clone ごとの設定（core.hooksPath）で
そこを指す。`pre-commit` が起動するのは bootstrap の `check hook` で、派生リポジトリ（バージョンの固定ファイルが
在る）ならそのリポジトリ自身の検査、ハーネスのリポジトリならハーネスの自己検査になる。hook の中身は
どちらでも同じなので、どちらを回すかは runner が決める。

- `[guard] private_names = true` のリポジトリでは、公開しない名前の一覧のあるマシンで、`pre-commit`・`commit-msg`・`pre-push` が
  bootstrap の `publish-check` も起動し、公開しない名前か、GitHub の noreply でないアドレスが入る commit と push を停止する。
  一覧の有無は hook が先に確認し、一覧の無いマシンでは `publish-check` を起動しない。
- core.hooksPath は clone に付いてこない。`harness sync`・`init` と SessionStart hook（`session-start-tools`）が書く。
  SessionStart で書くのが `session-start-tools` なのは、固定したバージョンの導入を待てる hook だから
  （導入が要る最初のセッションでも書ける）。セッションの頭で harness を起動できず、途中で
  導入が通った clone では、そのとき打つ導入のコマンド（bootstrap の `install`）が書く。書くのは、未設定で、`[git.pre_commit] provider` が空で、`.git/hooks/` にサンプル以外の hook が無いか
  ハーネス自身の pre-commit だけのとき。設定を読めないときは、provider が空だと確認できないので
  書かない。判定は agents-harness の crates/agents-harness/src/githooks.rs の 1 か所で、点検の C12 も同じものを呼ぶ。
- core.hooksPath を書くと、`.git/hooks/` の hook はどれも動かなくなる（git 2.43.0 で実測。pre-commit
  だけでなく commit-msg も止まった）。ほかの hook が在る clone・provider を使う clone・別の値が入っている clone では
  書かず、C12 が理由と手順を出す。
- 手で向けるなら `harness git-hooks`。`.git/hooks/` に直接入れるなら、中身から bootstrap を起動する
  （ハーネスのリポジトリなら `check --harness`、派生リポジトリなら `check pre-commit`）。
- 明示の core.hooksPath が無い置き場を指すとき、git は hook を起動せずに commit を通す（実測、git 2.43.0、2026-09-26）。C12 は、明示の core.hooksPath の先に hook が無い clone と、
  core.hooksPath が未設定で git が起動する pre-commit が無いが追跡する置き場に hook が在る clone を、`steps` の有無に関わらず落とし、追跡する hook も無い clone は `missing`（実装されていない）にする。

派生リポジトリは自分の検査を回す形（`--harness` ではなく `pre-commit`）にする。どちらの clone でも、
hook が `pre-commit` を起動して `steps` が空なら、回るのは runner が持つ固定の工程だけになる。点検の C12 は
hook が動く形として `implemented` にし、`steps` が空であることは C13 が `missing` として言う（`steps` を埋める先を案内する）。
C12 を `partial` にすると、init しただけの派生リポジトリで doctor が終了コード 1 になり、CI が赤くなる。

- `[git.pre_commit] steps` は、そのリポジトリ自身の検査を書く場所。ここにハーネスの自己検査を
  置くと、テンプレートから作った直後のリポジトリが、他人の検査を自分の commit 前の検査として
  受け取る。
- `--harness` はハーネスのリポジトリの健全性を見る回で、ハーネスのリポジトリでだけ回る。派生リポジトリ自身の
  文書はその repo の検査が見て、届けたハーネスの文書はその対象から外す（agents-harness の docs/distribution.md の
  「届ける文書」）。

runner を起動するのは git の hook で、`.git/` は clone に含まれないので clone ごとに入れ直す。
`steps` を埋めても hook が無ければ 1 つも回らないまま commit が成功するので、点検の C12 が
その状態を fail にする。

設定のキーは [設定 / [git.pre_commit] の節](./configuration.md#gitpre_commit-の節)。

# commit を止める条件

検査で commit を止めるのは、落ちたときに直す先が一意に決まるときだけ。

止めないものもある。無視してよい項目が出る前提の道具は、件数で落とすと一覧そのものが
読まれなくなる。定期精査（`harness claims`）の 2 つ目の出力（数えられる主張）がこれで、
機械照合できないので件数では落とさない。点検の側も「道具が動くか」だけを見て、見つかった件数
では fail にしない（→ [文書の定期精査](./documentation.md#定期精査で-commit-を止めるのは識別子だけ)）。
1 つ目の出力（識別子の残骸）は雑音が有限で全部に理由が付くので、理由つきの宣言に無いものが
出たら落とす形にしてある。

# commit を止めない一覧を読む時点

定期精査（`harness claims`）の 2 つ目の出力には、読む機械が居ない。一覧を出すだけの道具を置くときは、誰がいつ読むのかを決めるところまでが設計になる。

読むのは Issue の完了前と決める（ハーネスのリポジトリでも、派生リポジトリでも）。完了サマリの「文書の定期精査」には、次を書く。

- `.md` を触っていない — 文書は触っていないと書く。
- `.md` を触った — `harness claims` を回し、2 つ目の出力（数えられる主張）のうち自分が触った行を読んで、直したものと、そのままでよいものとその理由を書く。
  `harness claims` が `[docs] count_units` が空（既定）と出すときは一覧が出ないので、`count_units` が空のため一覧は出なかったと書く。

「気づいたときに読む」にはしない。読んだかどうかを
後から確認できないため。完了報告に出す形なら、読まれたことが記録に残る。

# テーブルテストは失敗する例と通る例を持つ

判定を触ったら必ず判定表を回す。判定表は落ちる例だけでなく、正当な形が素通しすることも
見る。誤検知で作業が止まるほうが、素通しより高くつく。

落ちる例は、その規則だけが当たる形にする。1 つの例で 2 種類落ちると、どちらを見ているのか
分からなくなる。

判定表そのものが効いているかは、わざと壊して落ちることを見る。exit 0 で終わったことは
「見ている」の証拠にならない。exit code は「どれだけ見たか」を教えないので、対象の件数まで
見る。対象が 0 件でも通る道具があり、指定が狭すぎて一部しか見ていなくても通る。
道具を足すときも同じで、対象指定を明示したうえで壊して確認する（→
[言語ガードとツール / ドットで始まるディレクトリを対象にする](./languages.md#ドットで始まるディレクトリを対象にする)）。
