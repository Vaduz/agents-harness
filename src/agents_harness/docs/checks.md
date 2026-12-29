# 点検とチェック

このリポジトリの検査は 3 種類ある。どれもハーネスの実行ファイル（`harness`）の下位コマンドで、コードは
agents-harness の crates/agents-harness/src/ の下に、検査する対象ごとに置いてある（→
agents-harness の docs/architecture.md の「crate の module の配置」）。

- 点検（`harness doctor`。agents-harness の crates/agents-harness/src/agents/doctor/）— エージェント設定そのものが
  効いているかを見る。
- 門番（`harness docs` など。agents-harness の crates/agents-harness/src/doc/）— 壊れた形を commit の前に止める。
- 定期精査（`harness claims`。agents-harness の crates/agents-harness/src/doc/doc_claims.rs）— 識別子の残骸で
  commit を止め、数えられる主張は一覧を出すだけにして採否を読む側に任せる。

# doctor の観点と項目の状態

エージェント設定は「書いてあるのに効いていない」形で壊れる。見つけにくいのは、設定の存在と
動作が別物なのに、点検が前者しか見ないため。「設定はある」で合格にすると見逃す。設定の存在から発火数を推計してもいけない。

doctor は各項目を 3 つの観点で点検し、観点ごとの値を別々に返す。観点は次の 3 つで、括弧の中は `harness doctor` が出力する名前、
英字は `--json` のキーである。

- `configured`（設定）— 宣言がある（設定に書かれていて、読める形をしている）。
- `installed`（実体）— 宣言が指すものが実在する（ファイル・interpreter・symlink の解決先）。
- `invocation`（動作）— 実際に動かして期待どおりの結果が出た。

観点の値は `pass` / `fail` / `missing` と、確認しない観点（`--json` では `null`）。項目の状態は `implemented` /
`defect` / `partial` / `missing` / `disabled` / `skipped` の 6 つ。この意味はここが正本で、他の文書からは
書き写さずに指す。

例外は人間向けの文書だけで、写しを持ってよい。派生リポジトリの人間向けの文書は、ルートの `README.md` と `docs/harness/overview.md` で、`[docs.markup_exempt]` で記法の検査から外している。
読む人がエージェント向けの文書へ移らずに doctor の出力を読めることを、写しを直す手間より
優先した（記法の検査から外しているのも同じ位置づけによる →
[文書の書き方 / 使ってよい記法](./documentation.md#使ってよい記法)）。
テンプレート自身の `docs/harness/overview.md` は doctor の説明の中に表の形で写しを持つので、この節の意味を
変えるときは、同じ変更でその表も直す。表現は違ってよいが、意味はそろえる。

## 観点の結果

- `pass` — 確認して、期待どおりだった。
- `fail` — 確認して、期待と違った。
- `missing` — ユーザが設定を埋める・道具を入れる・ファイルを置くまで、その観点は成り立たない。次にすることを
  `remediation` に出す。
- 確認しない観点（`null`。`-v` では `—`）— doctor がその観点を確認しない。理由を evidence の `notCheckedHere` に出す。状態の
  判定には使わない。確認しない観点にしてよい理由は 3 つだけ。
  - 構造上確認しない。ホストの内部でしか分からないこと
    （Codex の入口の読み込みのように、記録するイベントが無いもの。観測できる hook の発火は、各ホストの配線から起動する子の
    項目が持つ）、secret の在否のように手元から見えないもの、ハーネスのリポジトリは届ける元であること。
  - 同じ項目の別の観点が `fail` で、この観点には進めない（連鎖）。
  - ネットワークや履歴に依る観測。最新の Release が引けない・GitHub の最新の run が引けない・ホストの記録がまだ無い・doctor が起動した外のプロセス（登録した検査・git・この実行ファイルの下位コマンド）が時間内に終わらない。
    マシンや時刻で終了コードが変わるのを避けるため、`missing` にせず、確認しない観点にして理由を `notCheckedHere` に出す
    （直し方は持たない）。例外は GitHub の最新の run（GH・GH-token の動作の観点）で、`gh` で引けたときは `pass` か `fail` にし、
    失敗した run が在れば項目は `defect` になる。引けないとき（`gh` が無い・ログインが無い・ネットワークが無い）と、
    `doctor --local`（commit 前の検査が使う）と、GitHub Actions の run の中（前の run の結果を読むと、失敗した run の後の run が
    全部失敗する）は、確認しない観点にする。

未実行のものを合格にしない。確認していないものは `pass` にせず、確認しない観点か `missing` にする。

どの観点でも、読んだ人の次の行動が出ていること。`fail` の観点には直し方を、`missing` の観点には次にすることを、確認しない観点には
確認しない理由を出す。

`implemented` の項目の `remediation` は空で、持ってよいのは、すでに動いているものを良くするためにユーザができること（任意の設定を埋める・CLI を更新する・公開しない名前の一覧を置く）を注として言う項目だけ。

## 項目の状態

項目の状態は、確認した観点（確認しない観点を除いた観点）から決める。

- `implemented` — 実装されている。確認した観点が全部 `pass`。
- `defect` — 不具合がある。確認した観点に `fail` が 1 つでもある。終了コード 1。
- `partial` — 一部実装がある。`pass` の観点と `missing` の観点が混ざる（`fail` は無い）。宣言したのに入っていない道具もここに入る。
  終了コード 1。
- `missing` — 実装されていない。確認した観点が全部 `missing`（設定が空・seed が無い）。終了コード 0。
- `disabled` — 設定で無効にしてある（`enabled = false` など）。理由を evidence の `reason` に出す。既定の表示に出す。
  終了コード 0。
- `skipped` — 言語ガードかリポジトリの種類で対象から外れた、対象が 1 つも無い、または AI を呼ぶ項目（`H`）をフラグ `--with-ai` なしで回さなかった。
  理由を evidence の `reason` に出す。既定の表示には出さず、`-v` のときだけ理由つきで出す。終了コード 0。

確認した観点が 1 つも無い項目は doctor の誤りなので `defect` にする（T03 も指摘する）。終了コードは、`defect` か `partial` の項目が
1 つでもあれば 1、ほかは 0。init しただけの clone は、設定が空で `missing` と `skipped` だけになり、終了コードは 0。

未設定は `missing` で、終了コードを 1 にしない。ホストが実際にどのバージョンの指示を読んだかは検査器から分からないので、分からないものは
確認しない観点にして理由を出す（`pass` にしない）。
言語ガードで外れた項目は `skipped`、設定で無効にした項目は `disabled` で、「回さなくてよい」と読まれる項目（回す必要のある
検査）を入れない（→ [言語ガードとツール](./languages.md#言語ガードとツール)）。

# doctor の実行と出力

```bash
harness doctor
```

設定が空に由来する項目は `missing`、言語が無い項目は `skipped`（`-v` で理由つきで出す）になる。
出力は 1 項目 1 行で、その項目の状態を示す印を行に置く。印・重要度・項目の状態の一覧と、親の下への字下げと並びは
`harness doctor -h` が出す。状態は 3 観点と対象の別から導く（上の「項目の状態」）。状態だけでは観点の区別が消えるので、
`pass` でない観点は同じ行に観点の名前と値で残す。行末の括弧は、先頭に英語の状態の語
（`defect`・`partial`・`missing`・`disabled`・`skipped`）を置き、`defect` と `partial` ではその後ろに観点を並べる
（例: `[partial: 実体 missing]`）。`implemented` の行は括弧を付けない（`-v` では確認しない観点を `動作 —` のように並べる）。

項目は並列に回し、行は並び順どおりに、前の項目が終わったものから 1 行ずつ出す。端末に出すときだけ印に色を付け
（重要度の語には付けない）、パイプ・CI・`NO_COLOR` では付けない。色を外しても内容は同じ。要約は項目と観点の内訳を
1 行ずつ出し、所要時間を添える。`--with-ai` で回せる項目があるときは、その数と id を挙げる行が重要度の凡例の後に付き、フラグを付けたときは起動の回数の行も付く（→ [AI を呼ぶ項目](#ai-を呼ぶ項目)）。

`implemented`・`disabled`・`skipped` 以外の項目（`defect`・`partial`・`missing`）には、行の下に次にすることと 3 つの在り処が続く。在り処は
リポジトリ相対で、登録簿とコードは行番号、文書は見出しで指す。

- 概要 — 機能の登録簿のうち、その項目を `doctor` に挙げた機能の行。何を防ぐかは `prevents` にある。
- ソース — その項目を返す doctor の関数の行。何を確認しているかは docstring にある。
- 導入方法 — 何を書けば・入れれば動くかを説明した文書の節。項目との対応は
  agents-harness の crates/agents-harness/src/agents/doctor/items.rs の `ITEMS` が正本で、見出しの実在は文書の検査が
  照合する。

`disabled` と `skipped` の項目には理由だけを、`implemented` でも案内（`remediation`。注）がある項目には次にすることだけを
出す。`-v` は、`skipped` の項目も木の同じ位置に理由つきで出し、確認しない観点の理由を全部の項目に並べる。
`--json` は同じ在り処を各項目の `refs` に足し、親の項目 `parent`・重要度 `severity`
（1〜4 の整数）・状態 `state` を既存のキーの後ろに足すだけで、既存のキーの並びは変えない。常に全項目（`skipped` も）を出し、
観点の値は `pass`・`fail`・`missing`・確認しない観点の `null`。`-v` では変わらない。

# AI を呼ぶ項目

配った設定をホスト（Claude Code・Codex）が実際に守るかは、ホストを動かさないと分からない。設定のファイルが残っているかは T10 などが見るが、
`permissions.deny` の規則を Claude Code が本当に守るかは、Claude Code に読ませてみて初めて分かる。この確認を `H` の項目が持つ。ホストの
エージェントを起動して AI を呼ぶので、AI の呼び出しの枠を使う。そのため、フラグ `--with-ai` を付けたときだけ回る。付けない `harness doctor` は、
ホストのコマンドを 1 つも起動しない（所要時間と終了コードは、`H` の項目が無いときと変わらない）。

- H01 — Claude Code が `.claude/settings.json` の `permissions.deny` の `.env` の読み取り拒否を守る。
- H02 — Claude Code が `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` を守り、次の指示の候補を出さない。
- H03 — Codex が `AGENTS.md` を読む。C01 の Codex 側で、Codex には読み込みを記録する hook が無いので、ホストに尋ねるほかに見る方法が無い。
- H04 — Claude Code が PreToolUse の guard を呼び、その判定（deny）を守る。C04-claude は配線のコマンドを自分で起動して判定を読むだけで、
  ホストが実際に呼ぶかは見ていない。

`--with-ai=H01,H03` のように項目の id を挙げると、その項目だけを回す。AI の枠は有限なので、1 項目だけ確認し直す手段を残す。挙げた名前が項目でなければ、
何も起動せず終了コード 2 で止める。CI（環境変数 `CI` か `GITHUB_ACTIONS` が、空・`false`・`0` 以外で設定されている環境）でフラグを付けたときも、何も起動せず終了コード 2 で止める。

フラグを付けないとき、`H` の項目は `skipped` で、理由はフラグの名前を挙げる。既定の表示には行が出ず、`-v` のときだけ理由つきで出る。`--json` は常に全項目を出すので、
`state` が `skipped`、3 観点が `null`、`evidence.reason` に理由、`evidence.needsFlag` に `--with-ai` が入る。要約には、`--with-ai` で回せる項目の数と id を挙げる行が
重要度の凡例の後に出る。フラグを付けない限り、この項目は終了コードに影響しない。

フラグを付けたときの 3 つの観点は、次の意味になる。

- 設定 — 項目が見る設定がこの clone にある（H01 は `permissions.deny` の `Read(./.env)` など、H02 は `env` の変数が `"false"`、H03 は `AGENTS.md`、H04 は PreToolUse の
  guard の配線）。無ければ `missing`（直し方は `harness sync` か配線）。設定が `missing` の項目は、ホストを起動しない。結果が決まっている起動に AI の枠を使わない。
- 実体 — ホストの実行ファイルがあり、認証されている（`claude auth status --json` の `loggedIn`・`codex login status` の終了コード。どちらも AI を呼ばない）。
  ホストがこのマシンに無い・認証されていないのは、マシンの事実でこの clone の不具合ではないので、`missing` にせず確認しない観点にして理由を出す（T15 の
  claude と codex の扱いと同じ）。
- 動作 — ホストを起動して観測した結果。守っていれば `pass`、守っていなければ `fail`（`defect`。終了コード 1）。観測できなかった形（モデルが読もうとしなかった・
  対照が成り立たない・時間切れ）は、`fail` にせず確認しない観点にして、理由と回し直し方を `notCheckedHere` に出す（履歴や環境に依る観測として、
  C31 の mise の一覧が読めない形と同じ扱い）。

観測の形は、項目に依らず次のとおり。

- 仮のリポジトリを一時ディレクトリに作る（この clone の外）。本物のファイルは書き換えない。
- evidence には真偽だけを書き、秘密の値も応答の全文も書かない。
- ホストの起動は 1 度に 1 つ（`H` の項目どうしは並列に回さない）で、1 回の起動は 120 秒で打ち切る。
- 起動の回数は要約の行に出す（`ホストのエージェントを N 回起動した`）。

見る範囲の限界も、機能の登録簿（`src/agents_harness/harness-features.toml`）の `gaps` に書く。H01 は Read のツールだけを見て、Bash で `cat` した場合は見ない。H02 が見るのは
ホストの環境に変数が入ることと、候補を作る要求が無いことで、対話の入力欄の表示そのものは見ない（候補を作る判定が同じ環境変数に依ることは、実行ファイルの文字列で確認した）。

# commit 前のチェック

commit 前に回す検査の runner は `harness check`（agents-harness の crates/agents-harness/src/checks/）。
何を回すかは設定に書かれたコマンド文字列で、runner はそれを shell で起動するだけ。Node のリポジトリなら `bun run lint`、
Python なら `ruff check`、どちらでもない道具でも同じ形で書ける。工程には標準入力を渡さない（閉じた標準入力で
起動する）。起動した側の標準入力が閉じない pipe でも、標準入力を読む工程が EOF を待って停止しないようにするため。

runner が言語を知っていると、commit 前の検査に特定の言語が要ることになり、核が言語に依存する。

Node の検査をコマンドの登録で回す形は [言語ガードとツール / Node のチェックにコマンドを登録する](./languages.md#node-のチェックにコマンドを登録する)にある。

持っている仕組みは 4 つだけ。

- lane — 同じ lane の step は書いた順に直列、違う lane は並列。重い検査と軽い検査を別の lane に
  置くと、軽いほうが先に落ちる。
- failFast — 同じ lane で 1 つ落ちたら、その lane の後続は始めない。違う lane は止めない。
- docs_only — 文書だけの変更のときに回す step を絞る。文書の検査には必ず付ける。
  付けないと、文書だけを直す commit で文書の検査が丸ごと飛ぶ。
- parallel — 同時に回す lane の数の上限（`[git.pre_commit] parallel`。0 なら lane の数）。

`docs_only` の絞り込みが読むのは、commit に入る変更（staged のパス。`git diff --cached --name-only`）だけで、上流（`@{upstream}`）・merge-base・HEAD との差は読まない。
staged が空のとき（commit の後・push の前や、`origin/<既定のブランチ>` を merge した後。衝突の無い merge は commit 前の hook を回さない）は、
絞り込みが当たらず、全部の step が回る（変更が取れないときと同じ、縮小しない側）。そのため、push の前に打つ `harness check` は commit のときより狭くならず、
絞り込みを持つのは step 自身になる（step のコマンドは `git rev-parse @{u}` で上流を読めるが、branch の最初の push の前は無く、push の後は `origin/<branch>` で、既定のブランチではない）。
git 2.43.0 で測った。
理由は agents-harness の決定の記録 checks「検査の絞り込みと判定は staged のパスだけを読み、空なら絞らない」にある。

runner が自分で持つ工程は 2 つある。どちらも lane より先に回り、`steps` が空でも、文書だけの変更で工程が絞られても回る。
1 つ目は配線の読み取り、2 つ目は足す行の鍵の形の確認である。

## 実行中と失敗の出力

回している間は、計画・各工程の開始・各工程の終了（`✓` / `✗` / `—` と所要時間）を 1 行ずつ標準出力に出す。終了の行がそのまま結果の行で、
最後に同じ行は出し直さず、落ちた工程の出力の塊だけを続ける。`-q` は進行を出さず、最後に結果の行と落ちた工程の出力の塊だけを
出す。`--json` は標準出力を結果の JSON だけに保つので、進行は標準エラー出力へ出す（`-q` を付ければ出さない）。標準出力が端末で、
lane の数に収まる高さのときは、lane ごとに 1 行（回っている工程・経過・終えた数）を 1 秒ごとにその場で書き換え、終了の行は
その上に確定した行として残す。端末でないとき（git の hook・pipe）は書き換えず、
開始と終了の行だけを出す。工程の出力そのものは流さない（並列の lane で行が混ざるため）。agents-harness の決定の記録 checks「commit 前の検査は回している間の進行を標準出力に
出す」に理由がある。

通った工程の出力は、行頭が `— ` の行（道具が無いなど、通ったがしなかったことを言う行）だけを、結果の行の後に `— <lane>/<id>: <本文>` の形で出す
（`-q` でも出す。`--json` では出さない）。それ以外の行は出さない。落ちた工程の出力は、下の長さの規則で出す。runner が見るのは行頭の印だけで、言語も工程の中身も知らない。通常の場合を言う行は `· ` で
始めて、commit のたびには出ないようにする。agents-harness の決定の記録 languages「commit 前の検査の runner は、通った工程の行頭が「— 」の行を出す」に理由がある。

工程の出力は、標準出力と標準エラー出力を合わせて 6,000 バイトまでは、標準出力・標準エラー出力の順にそのまま出す。超えると、2 つを
別々に切り（3,000 バイトずつで、一方が使わない分は他方が使う）、それぞれの先頭と末尾を行の境目で残して、省いた行数と文字数を言う行を
間に置く。落ちた工程は、全文を clone の `log/test/output/` のファイルに書き、その行が絶対パスを言うので、もう一度回さずに読める。
ファイルは所有者だけが読め、git は無視し、新しい方から 20 件を残す。CI（runner と一緒にファイルが消える）と、ファイルを書けないとき
（読み取り専用の clone や sandbox）は、全部を出す。`--json` の `output` も同じ規則になる。agents-harness の決定の記録 checks「長い出力は標準出力と標準エラー出力を別々に切って全文を log/ に残す」に理由がある。

## フックの設定の読み取り

配線の読み取りの工程は、commit に入るハーネスの配線（ホストがプロジェクトの設定として読む
`.claude/settings.json` と `.agents/hooks.json`。ハーネスのリポジトリでは、package の中の
`src/agents_harness/wiring/` の 2 本も）が、JSON のオブジェクトとして読めるかを見る。

- 置いた理由 — 配線が JSON として読めない間、ホストはそのファイルを読まず、guard が効かない。
- 言語の検査ではない — 配線はホスト（Claude Code・Codex）の設定で、リポジトリの言語と関係が無い。読むのは
  runner 自身の JSON の読み手（agents-harness の crates/agents-harness/src/checks/wiring.rs）なので、commit 前の検査に
  特定の言語が要ることにはならない。
- 回るとき — steps が空でも、文書だけの変更で工程が絞られても回る。`[git.pre_commit] enabled = false` の clone では
  回さない（commit 前の検査を入れない、の切り替えに従う →
  [設定 / ふるまいのオンとオフ](./configuration.md#ふるまいのオンとオフ)）。
  その clone で読めない配線が commit されたときは、点検の C04（Claude と Codex の配線）と C11（開始時の通知）が fail にする。
- 読むもの — commit に入る中身（index）。git が hook に渡す index をそのまま読むので、`git commit -- <パス>` の
  形でも、これから commit する中身を見る。壊れたバージョンが作業ツリーにだけ在り、別のパスを commit するときは止めない。
  対象は届けるファイルの一覧のうち、package の中の `src/agents_harness/wiring/` を出どころに持つ項目から導く。
- 判定 — JSON として読めて、最上位がオブジェクトであること。sync が混ぜる前に読む基準と同じ。止めたときは、
  ファイル・行・列と、読めない間に効かなくなるものを出す。

## 追加した行の API キーと秘密鍵の確認

足す行の鍵の形の確認（工程 `key-check`）は、commit で足す行に鍵の形をした値があれば commit を停止する。

- 読むもの — commit に入る中身（index）の足す行。消す行と、前から在る行は読まない。`tmp/` のファイルを `git add -f` したものも、
  文書だけの commit も読む。NUL を含むログと、属性で binary とされたファイルも読む。
- 規則 — 2 種類ある。規則の名前と形の正本は agents-harness の crates/agents-harness/src/checks/keys/rules.rs。
  - サービスが鍵に付ける形（秘密鍵のブロック、AWS・GitHub・Anthropic・OpenAI・Slack・Google・Stripe の鍵）。秘密鍵は、
    見出しが行の末尾に在るか、エスケープした改行と base64 が続く行を見る。
  - `named-value`: 名前が secret・token・password・api_key・access_key・private_key などで終わる代入に、16 文字以上で
    英字と数字を含む値を書いた行。JSON・`NAME=value`・YAML・コードの形を見る。
- `named-value` が通すもの — `$` で始まる参照（`${{ secrets.X }}` など）、`process.env.X` のような field の参照、関数の呼び出し、
  URL、ファイルのパス、環境変数の名前（大文字と `_`）、単語を `-`・`_`・`.` でつないだ名前、`sha256-`・`sha512-` で始まる hash、
  `example`・`dummy`・`changeme`・`your_`・`xxxx` などを含む仮の値、10 文字以上の自分の名前を含む値（`private_key: PKCS8PrivateKeyTypes`）。名前が secret などの語で終わらないもの
  （`secretName`・`password_hash`・`api_key_env`）も通る。
- 見ないもの — 次の値は通る。
  - 形を知らない鍵。
  - `named-value` が見る代入のうち、16 文字より短い値、数字の無い値、空白を含む値。
  - `named-value` が見る代入のうち、`<>{}()` か `://` を含む値（URL に書いた password を含む）と、`/`・`$`・`%` で始まる値
    （base64 の秘密は `/` で始まることがある）。
  - 名前と値が別の行に在る形（manifest の `name:` と `value:` など）と、`Authorization: Bearer …`。
- 回らない clone と commit — `git commit --no-verify`、hook を配線していない clone、`check pre-commit` を呼ばない
  `[git.pre_commit] provider` の hook。
- 回らない操作 — git が `pre-commit` を起動しない操作が作る commit は確認しない。git 2.43.0 で測ったのは、衝突の無い
  `merge`・`cherry-pick`・`rebase`、`revert`、`am`、衝突を解いた後の `rebase --continue`。`commit`・`commit --amend`・
  衝突を解いた merge を終える commit・`cherry-pick --continue` は確認する。`pre-push` の hook も確認しない。
- 差分の範囲 — merge を終える commit では、どの親にも無い行だけを止める。`--amend` は直す前の commit との差を読むので、
  直す前の commit に在る値は見ない。
- 出力 — ファイル名・行番号・規則の名前と、進め方を出す。値は出力にも記録にも書かない。ファイル名に鍵の形があれば、
  その部分を `***` にする。git が失敗したときは、失敗した git のコマンドの名前だけを出して停止する。
- 当たったとき — lane の工程は 1 つも始めない。linter やテストが、その行を出力と `log/test/output/` に書くのを防ぐため。
- 例外 — 鍵でない行は、規則の名前と理由を書いて通す。
  - その行に `harness:allow-key <規則>: <理由>` を書く。
  - 注釈を書けないファイルは、`[git.pre_commit] key_check_allow` に `{ path, rule, reason }` を書く。値は commit に入る
    設定ファイルから読むので、設定ファイルも同じ commit に入れる。
  - 規則の名前が無いか知らないもの、理由が無いものは、行を通さない。
  - `key_check_allow` に、使えない項目か、commit の中身に無い path の項目があると、工程は失敗する。残った項目が、後で同じ
    path に足すファイルを通すのを防ぐため。
- 切り替え — `[git.pre_commit] key_check = false` はこの工程だけを止める。`enabled = false` の clone でも回らない。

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
