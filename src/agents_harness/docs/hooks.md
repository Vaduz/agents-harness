# 止めるフックと止めないフック

エージェントに守らせたいことには性質の違う 2 種類があり、hook もその 2 つに分かれている。

- 実行前に止めなければ意味がないもの。`git add -A` で他セッションの変更を巻き込む、
  一時 index で commit する、エージェントのメモリ保存先へ書く。起きてからでは戻せないか、
  戻すのに人の時間が要る。
- 止めるほどではないが、その場で知らせたいもの。整形、編集した分の検査、他セッションの状況、
  セッション名。止めると作業が進まなくなるが、commit 前まで持ち越すと差分が膨らむ。

この 2 つを同じ hook に同居させると、事故が 2 方向に出る。助言のつもりの処理が
`continue: false` を返して作業を止める。あるいは止めたい判定が助言の都合（整形器が無い・
依存が入っていない）で黙って素通しする。

フックの本体は agents-harness の crates/agents-harness/src/hooks/ にある。Stop の `message-wait` と `message-stop` の本体だけは
crates/agents-harness/src/message/cli/hook.rs にある。各ファイルの役割は、ファイルの冒頭のコメントにある。

# 操作を止めるフックは PreToolUse の guard だけ

- エージェントの hook のうち、止める判定を持つのは PreToolUse の guard だけ（git の hook は別で、commit 前の検査と公開しない名前の確認で commit と push を停止する）。入口は agents-harness の crates/agents-harness/src/hooks/guard/mod.rs の
  `evaluate` の 1 本で、判定は同じディレクトリ（crates/agents-harness/src/hooks/guard/）の下に意味空間ごとに置く
  （common・git・memory・mise_pin・protected・dev_server・pipeline・tmux_server）。memory と mise_pin が共有する、1 つのパスを守る
  判定の形は protected に置く。
- どの規則がどの工程か（override が効くか・`ask` か `deny` か）は `evaluate` と `evaluate_command` の呼び出し位置が正本。散文には置かない。
- Codex の PreToolUse は `ask` を扱わないので、Codex では、guard は `ask` の判定を `deny` にする。
- 止めたコマンドが 2 つ以上の部分を持つときは、どの部分も実行されていないことを理由に足す（Claude の確認には、承認されなければ実行されないと足す）。
  足すのは crates/agents-harness/src/hooks/guard/parts.rs の 1 か所で、規則ごとの文面には書かない。
- それ以外の hook は `continue: false` を返さない。agents-harness の crates/agents-harness/src/hooks/util.rs の `emit` が
  そもそも返せない形にしてある。PostToolUse / UserPromptSubmit / SessionStart / Stop は
  助言だけを返す。
- Stop の `message-wait`（Claude。`asyncRewake`。StopFailure にも配線する）と `message-stop`（Codex。`async`）も何も止めない。`message-wait` が
  終了コード 2 で終わるのは、背景で待っていた hook が標準エラー出力の文を渡して Claude を動かすため（asyncRewake の文書にある動かし方）
  で、操作や commit を止める判定ではない。`decision: block` も `continue: false` も返さない。2 で終わるのは、保留のメッセージを見つけたときと、API の失敗の後に読んでいないメッセージが残るときだけで、
  引数や設定が誤りでも、置き場を作れなくても、lock が取れなくても 0 で終わる。
- 止められない規則（コマンドの形をしていないもの）は
  [エージェント運用の原則](./agent-rules.md#エージェント運用の原則)に置き、SessionStart が
  開始時に事実を突きつける。

却下した案。助言 hook でも重大なら止める形は採らない。「重大かどうか」を助言側が判断し始めると、
どの hook が何を止めうるかが読めなくなる。止める権限が 1 か所に閉じていることそのものに意味がある。

整形器や検査器を hook に直接書く形も採らない。言語と道具に依存してテンプレートにならない。
設定の argv を起動する形にし、空なら何もしない。

# guard の固有の値は設定に書く

止める判定そのもの（全部ステージ・一時 index・pathspec 無しの commit・`cd` との複合・
pkill の同居・メモリの保存先・force push・commit 前の検査を飛ばす `--no-verify`・remote の branch を消す push）は、どのリポジトリでも同じ事故の形をしている。
一方で、何が「有料」で何が「不可逆」かはリポジトリごとに違う。

固有の値が判定のコードに散っていると、別のリポジトリへ持っていくときにどのファイルの何行目を
書き換えるか読み解くことになり、書き換え漏れは「止まると思っていたものが止まらない」形で出る。
これは最も気づきにくい壊れ方で、事故が起きるまで分からない。

- 判定のコードはスクリプト名もパスもリポジトリ名も持たない。固有の値は agents-harness の
  crates/agents-harness/src/hooks/guard/common.rs の `Guard::cfg` 経由でだけ読む。置き場は
  [設定は 1 ファイル](./configuration.md#設定は-1-ファイル)。
- ハーネス自身が決める定数（バージョンの固定の置き場 `pin::CONF_D` のように、派生リポジトリによって変わらない値）は、
  判定が参照してよい。リテラルを判定の中にもう 1 つ書かず、定数の定義を 1 か所にして参照する。
- キーの一覧と書かなかったときの値は、agents-harness の crates/agents-harness/src/config/defaults.rs が正本
  （止める側は `guard`、止めない側は `advisory`）。文書には書き写さない。
- 既定は全部空で、空＝その値を使う規則が当たらない。設定が無いときも既定へ倒すので、
  guard は動き続ける。
- 判定の文面にも固有の値を書かない。deny の理由に添える行き先は `[guard.docs]` から引き、
  未設定なら文面から括弧ごと消える。

却下した案。判定ごと各リポジトリで書き直す形は採らない。同じ事故の形を何度も再発見することになる。
空の設定をエラーにする形も採らない。空のまま動いて汎用の規則だけが効く状態は、移植の途中として
正常で、埋めていないことは [doctor が `missing`（実装されていない）として報告する](./checks.md#欄の値と項目の状態)。

文面から固有の値を外すのは輸出のたびに探して直す手間を無くすためで、番号や名前を文面に
書き戻すと同じ問題が戻る。輸出元の ADR 番号が接頭辞として残っていた実例があり、派生
リポジトリではその番号が何も指さなかった。

再発は機械で止める。doctor の T08 が、実行ファイルに同梱した hook の本体（agents-harness の
crates/agents-harness/src/hooks/ の `.rs`）の文字列リテラルを読み、`ADR` と 4 桁の番号が入っていたら fail にする。
注釈は除く（派生リポジトリでは固定したバージョンの置き場の実行ファイルが持つ表を読む）。注釈は
そちらの[文書の検査](./documentation.md#外部の-adr-はリポジトリ名を付けて書く)が別に見る。hook の文面の
英語の訳（実行ファイルに同梱した訳のうち、hook の本体の文面のキーのもの）も同じ表に入れて読む。訳の側に古い文面が
残っても見つけるため。

判定表は決定（deny / ask / allow）だけで照合し、文面では照合しない。文面で照合すると、
文言を直すたびに判定表が落ちて、文面を凍結しておく意味が無くなる。

# guard が止めないコマンドの形

guard が見るのは、Bash のコマンド行の語と、ファイルを書くツールの書き込み先のパスだけ。過去に実際の事故につながった
操作の形を照合して止めるもので、悪意のある回避や、別の書き方への書き換えを防ぐ境界ではない。書き方を変えれば通る。
通る形は、判定表が「止めない」と決めた行（agents-harness の crates/agents-harness/tests/guard_table/mod.rs の
`GENERIC`）で持つ。guard が中を見るようになれば、その行が落ちて気付ける。

止めない形は次の 4 つ。

- 別のコマンドに包んだ形。`bash -c '<文字列>'`・`sh -c`・`eval` の引数の中は読まない。`bash -c 'git add -A'` は通る。
  標準入力に渡した本文（`bash <<'EOF'`）は、別の行として見て止める。
  包みのコマンド（`timeout 60`・`nice`・`xargs` など）の後ろに書いたコマンドは、裸で書いたときと同じに読んで止める。
  走らせるコマンドの読みは `crates/agents-harness/src/hooks/guard/common.rs` の `peel` の 1 か所で、`mise exec --`・前置き（`env -i` を含む）・パスで書いた `git` も、裸と同じに読む。
  読む包みの範囲と理由は、agents-harness の docs/decisions/guard.md の「guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む」にある。
- 書いたスクリプトの実行。`sh tmp/x.sh` は、スクリプトの中にある `git add -A` を見ない。
- tmux の `kill-server` / `kill-session` の届く先を、環境から決める形。guard は環境変数を読まないので、ユーザのサーバが `-L <名前>` で立てられているときの
  同じ名前の `-L <名前>`、変数に入れた socket の path（`-S "$ISO_SOCK"`）、`bash -c` の中の文字は止めない。止めるのは、`-S` も `-L` も無い形
  （`TMUX_TMPDIR=<dir>` を前に付けた形と `iso` のような包みを通した形を含む）と、`-L default`・空の値・`/tmp/tmux-<uid>/` の直下の path・変数 `$TMUX` を書いた
  値。判定は agents-harness の crates/agents-harness/src/hooks/guard/tmux_server.rs の冒頭の説明が正本。
- guard が見ない道具。配線が guard に渡すのは、Claude では Bash・Write・Edit・MultiEdit・NotebookEdit、Codex では
  Bash・apply_patch・Edit・Write だけ。それ以外の道具と、ホストを通らない操作（人が打つコマンド・別のプロセス）には当たらない。

設定が名指すコマンドも、guard を通らずに回る。`harness workers add`・`harness workers remove`・`harness tasks accept` と、セッションの開始は、設定の `[[phase.<フェーズ>]]` のコマンドを確認なしで回し
（許可の規則が確認なしに通る下位コマンドから、設定のコマンドが回る）、commit の前の検査と `[[watch.after_pull]]` も設定のコマンドを回す。信頼していない由来のリポジトリでは、これらの設定を読んでから使う
（→ [設定を埋める / 決まった時点で回すコマンドは [phase] に書く](./configuration.md#決まった時点で回すコマンドは-phase-に書く)）。
`[launch]` のフラグ（権限の確認を飛ばすフラグも commit できる）と、リポジトリが置く tmux の配置 `.config/tmuxp.yaml`（ペインで起動するコマンドを書ける）は、
`harness start` を打つと効くので、そうしたリポジトリでは、打つ前に読む。

# env ファイルの読み取り

`.env` の保護も、guard の規則ではない。止めているのは、Claude の配線の `permissions.deny` にある Read の 5 つの規則
（ルートの `.env`・`.envrc`・`.env.local`、下の階層の `.env.local`・`.env.*.local`）で、Claude の Read の道具だけに当たる。

- 通る形: Bash で読む（`cat .env`）。下の階層の `.env` は規則に無い。Codex の配線には、相当する規則が無い。
- doctor の H01（`--with-ai`）が確認するのも、Claude の Read の規則が守られるかどうかだけで、上の通る形は見ない。
- エージェントに読ませたくない値の置き場所を決めるときは、この範囲を前提にする。

# AGENT_GUARD_OK=1 で外せる規則

コマンドの先頭に置く `AGENT_GUARD_OK=1`（agents-harness の crates/agents-harness/src/hooks/guard/mod.rs の
`OVERRIDE_TOKEN`）。
人に確認して許可が出たときだけ使う。コマンド行に痕跡が残るので、黙って回避したことにはならない。

外れるのは、正当な実行もある deny だけ。同じファイルの `evaluate_command` が `override_ok` を見て飛ばす 6 つが
これに当たる。

- pathspec 無しの `git commit` と、`--no-verify` を付けた `git commit`（`--allow-empty` やメッセージだけの直しは正当な実行。人が許した `--no-verify` も正当な実行）
- dev サーバの持ち主を奪う操作と、dev サーバの直起動
- DB の持ち主の印を書く操作
- 工程コマンドのフラグ（上限・`--force`・学年）
- 流れが PR の形（`[tasks] flow = "pr"`）の Worker の clone から、既定のブランチへの `git push`（人が許した push は正当な実行）

残りは人の許可があっても外れない。メモリ保存先への書き込み・バージョンの固定への書き込み・`pkill` の同居・ユーザの tmux のサーバに届きうる `kill-server` / `kill-session`・
一時 index・別の作業ツリーを触る複合コマンド・`git add -A`・DB ファイルの捨て操作・素の runner・公開しない名前を含む `gh` の書き込みと `git push --no-verify`（`[guard] private_names = true` のとき）。
許可があっても事故は事故なので、判定の側では外させない（メモリはユーザの決定なので、
なおさら機械では外させない →
[エージェント運用の原則 / 知識はエージェントのメモリでなくリポジトリに書く](./agent-rules.md#知識はエージェントのメモリでなくリポジトリに書く)。バージョンの固定は、
書き換えると確認なしに通る `harness` の呼び出しが別の道具を起動しうる →
agents-harness の crates/agents-harness/src/hooks/guard/mise_pin.rs の冒頭の説明）。

不可逆な公開は `ask` なので override の対象外で、プロンプトそのものが確認になる。
`git push --force` は同じ判定に入るので、`AGENT_GUARD_OK=1` を付けても `ask` のまま。

# guard を起動できないとき

例外が 1 つある。派生リポジトリで固定したバージョンの agents-harness を起動できない（mise が無い・そのバージョンが入っていない）
ときは、guard そのものを起動できないので、bootstrap が代わりに PreToolUse に deny を返す。
bootstrap の判定は起動できるかどうかと 2 つの形だけで、上の規則は写していない。

- guard の呼び出しは固定したバージョンをインストールしない。timeout（10 秒）で打ち切られた hook はツールの呼び出しを止めないので
  （Claude Code 2.1.358 と Codex 0.180.0 で確認）、ダウンロードを待たずに deny を返す。deny の理由に出るコマンドを単独で実行し、
  止められた操作をやり直す。
- 通るのは、deny の理由に出る導入のコマンド（bootstrap の `install`。別のコマンドをつないだ形・引数を足した形は
  止まる）と、先頭に `AGENT_GUARD_OK=1` を付けた Bash のコマンドの 2 つだけ。ファイルの書き込みは止まる。
- この deny では、`AGENT_GUARD_OK=1` がコマンド全体を通す。guard を起動できないので、上で「外れない」とした
  規則（`git add -A` など）も当たらない。導入できないマシンで人が許可したときだけ使い、まず導入を試す。
- 判定の形は bootstrap の冒頭の説明が正本で、止める例と通す例は bootstrap の判定表（agents-harness の
  crates/agents-harness/tests/bootstrap.rs）が対で持つ。
- 固定のファイルに衝突の印（rebase や merge が固定の行で止まった形）が在っても、mise が設定を読めないだけでは、この deny にしない。
  bootstrap は、今までの経路が失敗した後に、固定の行から読んだバージョンを設定を読まずに引くので、そのバージョンが入っていれば guard は起動し、規則どおりに動く（入っていなければ、
  guard はインストールせず、この deny になる）。
  このとき固定のファイルの書き換え（`git checkout`・`git restore` で片側を取る形を含む）は止まったままで、`git rebase --abort`・`git rebase --skip`・
  `git merge --abort` は通る。

# 固有のテーブルテスト

判定表は agents-harness の crate の統合テスト（crates/agents-harness/tests/）で、ハーネスのリポジトリで回す。

```bash
mise exec -- cargo test --test hook_guard
mise exec -- cargo test --test hook_session_title
mise exec -- cargo test --test hook_advisory
mise exec -- cargo test --test bootstrap
```

止めない側の判定表も同じ場所に置いてある（hook_advisory）。session-stop の行が見るのは、
検査に渡す対象（gitignore 済みの作業領域を渡さないこと）と、本物の失敗でちゃんと鳴ること。
黙らせる変更を入れるときは、鳴るほうの確認と対で書く。

作業ツリーの事実で分かれる規則（DB の持ち主 clone かどうか）は、走らせている作業ツリーでは
固定できない。回す clone によって期待値が変わるため。guard の判定表の `OWNER`（agents-harness の
crates/agents-harness/tests/guard_table/mod.rs）が行ごとに仮リポジトリを作り、持ち主の印を置く / 置かないを
指定する。移植先の固有のパスを固定したいときは、その clone の固有の判定表の `[[owner]]` に行を足す（次の段落）。

派生リポジトリ固有の行は、その clone の固有の判定表に書き、`harness guard-cases` で回す（commit 前に回すなら
`[git.pre_commit] steps` に並べる）。固有の判定表は `.config/agent-harness-cases.toml`（データの形。`${guard.<キー>}` で設定の
値を引く）。Python の module の形（`.py`）だけが在る clone では、壊れた
ファイルと同じく 1 で止める。回すのはそのファイルの 3 つの表だけで、
上の判定表の共通の行は派生リポジトリでは回さない。共通の行の正しさはハーネスのリポジトリの検査が持ち、
汎用の規則が bootstrap を通して効いているかは doctor の C05 が見る。

止める側の判定表は deny だけでなく「正当な形が素通しすること」も見る。誤検知で作業が止まるほうが、
素通しより高くつく。判定表の考え方は
[判定表は落ちる例と落ちない例を対で持つ](./checks.md#判定表は落ちる例と落ちない例を対で持つ)。
