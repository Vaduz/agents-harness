# 止めるフックと止めないフック

エージェントに守らせたいことには性質の違う 2 種類があり、フックもその 2 つに分かれている。

- 実行の前に止めなければ意味がないもの。`git add -A` で他のセッションの変更を commit に入れる、一時 index で commit する、エージェントの
  メモリの保存先へ書く。実行した後では戻せないか、戻すのに人の時間が要る。
- 止めるほどではないが、その場で知らせたいもの。整形、編集した分のチェック、他のセッションの状況、セッション名。止めると作業が進まなくなり、
  commit の前まで持ち越すと差分が大きくなる。

2 つを分けるのは、同じフックに置くと、助言の処理が作業を止める失敗と、止める判定が助言の側の事情（整形器が無い・依存が入っていない）で
何も言わずに通す失敗が起きるためである。

# 操作を止めるフックは PreToolUse の guard だけ

- エージェントのフックのうち、止める判定を持つのは PreToolUse の guard だけである。
- guard は、通した `gh` の書き込みの本文の digest を clone の外に記録する。watch の GitHub の書き込みの通知が、このマシンのエージェントが書いた分を除くために読む。記録は判定に含めず、書けなくても何も止めず、何も出力しない。
- git のフックは別で、commit 前のチェックと公開しない名前の確認が、commit と push を止める。
- Codex の PreToolUse は `ask` を扱わないので、Codex では、guard は `ask` の判定を `deny` にする。
- 止めたコマンドが 2 つ以上の部分を持つときは、どの部分も実行されていないことを理由に足す。Claude の確認には、承認されなければ実行されないと足す。
- それ以外のフックは `continue: false` を返さない。PostToolUse / UserPromptSubmit / SessionStart / Stop は助言だけを返す。
- Stop の `message-wait`（Claude。StopFailure にも設定する）と `message-stop`（Codex）も、何も止めない。
- `message-wait` が終了コード 2 で終わるのは、背景で待っていたフックが Claude を動かすためで、操作や commit を止める判定ではない。
- 止められない規則（コマンドの形をしていないもの）は [エージェント運用の原則](./agent-rules.md#エージェント運用の原則) に置く。
  SessionStart のフックが、開始時の状態を知らせる。

# guard の固有の値は設定に書く

何が「有料」で何が「不可逆」かはリポジトリごとに違うので、固有の値は判定のコードに持たず、設定に書く（→
[設定ファイル](./configuration.md#設定ファイル)）。

- 既定は全部空で、空なら、その値を使う規則は適用されない。
- 設定が無いときも既定の値を使うので、guard は動き続ける。
- 判定の文面にも固有の値（番号や名前）を書かない。deny の理由に添える行き先は `[guard.docs]` から取得し、未設定なら文面から括弧ごと消える。

# guard が止めないコマンドの形

guard が見るのは、Bash のコマンド行の語と、ファイルを書くツールの書き込み先のパスである。公開しない名前の規則（`[guard] private_names = true` のとき）は、
`gh` に本文として渡すファイルの中身も読む。guard は、過去に実際の事故につながった操作の形にマッチするものを止める。悪意のある回避や、別の書き方への書き換えを防ぐ境界ではないので、
書き方を変えれば通る。

止めない形は次のとおり。

- 別のコマンドに包んだ形。
  - `bash -c '<文字列>'`・`sh -c`・`eval` の引数の中は読まない。`bash -c 'git add -A'` は通る。
  - `capsh … -- -c '<文字列>'` も通る。`capsh` は `--` の後ろを bash に渡すので、`bash -c` と同じである。
  - 標準入力に渡した本文（`bash <<'EOF'`）は、別の行として読んで止める。
  - 包みのコマンド（`timeout 60`・`nice`・`setpriv … --`・`xargs` など）の後ろに書いたコマンドは、単独で書いたときと同じに読んで止める。
  - `mise exec --`・前置き（`env -i` を含む）・パスで書いた `git` も、単独で書いたときと同じに読む。
  - 読む包みの範囲と理由は、agents-harness の docs/decisions/guard.md の「guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む」にある。
- 書いたスクリプトの実行。`sh tmp/x.sh` では、スクリプトの中にある `git add -A` を見ない。
- 標準入力から `xargs` に渡る引数。`xargs git add -A` は止まるが、`echo . | xargs git add` は通る。
- tmux の `kill-server` / `kill-session` の対象を、環境から決める形。guard は環境変数を読まない。
  - 次は止めない: ユーザのサーバが `-L <名前>` で起動されているときの同じ名前の `-L <名前>`、変数に入れた socket のパス
    （`-S "$ISO_SOCK"`）、`bash -c` の中の文字。
  - 次は止める: `-S` も `-L` も無い形（`TMUX_TMPDIR=<dir>` を前に付けた形と、`iso` のような包みを通した形を含む）。
  - 次の値も止める: `-L default`、空の値、`/tmp/tmux-<uid>/` の直下のパス、変数 `$TMUX` を書いた値。
- guard が見ないツール。
  - フックの設定が guard に渡すのは、Claude では Bash・Write・Edit・MultiEdit・NotebookEdit、Codex では Bash・apply_patch・Edit・Write だけである。
  - それ以外のツールと、ホストを通らない操作（人が実行するコマンド・別のプロセス）には適用されない。

設定に書いたコマンドは、guard を通らずに実行される。

- `harness workers add`・`harness workers remove`・`harness tasks accept` と、セッションの開始は、設定の `[[phase.<フェーズ>]]` のコマンドを
  確認なしで実行する（→ [設定 / [phase] の節](./configuration.md#phase-の節)）。
  許可の規則が確認なしに通すサブコマンドから、設定のコマンドが実行される。
- commit の前のチェックと `[[watch.after_pull]]` も、設定のコマンドを実行する。
- 信頼していない由来のリポジトリでは、これらの設定を読んでから使う。
- `[launch]` のフラグ（権限の確認を飛ばすフラグも commit できる）と、リポジトリが置く tmux の配置 `.config/tmuxp.yaml`（ペインで起動する
  コマンドを書ける）は、`harness start` を実行すると適用される。そうしたリポジトリでは、実行する前に読む。

# env ファイルの読み取り

`.env` の保護は、guard の規則ではない。止めているのは、Claude のフックの設定ファイル（`.claude/settings.json`）の `permissions.deny` にある Read の
5 つの規則で、Claude の Read ツールだけに適用される。対象は、ルートの `.env`・`.envrc`・`.env.local` と、下の階層の `.env.local`・`.env.*.local` である。

- 通る形: Bash で読む（`cat .env`）。下の階層の `.env` は規則に無い。Codex のフックの設定には、相当する規則が無い。
- doctor の H01（`--with-ai`）が確認するのも、Claude の Read の規則が守られるかどうかだけで、上の通る形は見ない。
- エージェントに読ませたくない値の保存先を決めるときは、この範囲を前提にする。

# AGENT_GUARD_OK=1 で外せる規則

コマンドの先頭に `AGENT_GUARD_OK=1` を置く。

- 人に確認して許可が出たときだけ使う。
- コマンド行に残るので、無断の回避にはならない。
- 外れるのは、正当な実行もある deny だけである。

この節で `[guard]` のキーの名前を添えた規則は、そのキーに値があるときだけ適用される（→
[guard の固有の値は設定に書く](#guard-の固有の値は設定に書く)）。

外れるのは次のもの。

- pathspec 無しの `git commit` と、`--no-verify` を付けた `git commit`。`--allow-empty` やメッセージだけの直しは正当な実行で、人が許した
  `--no-verify` も正当な実行である。
- dev サーバの持ち主を奪う操作（`dev_owner_scripts`）と、dev サーバの直接の起動（`unmanaged_dev_scripts`）。
- DB の持ち主の記録を書く操作（`db_owner_claiming_scripts`）。
- パイプラインのコマンド（`pipeline_name_pattern`・`pipeline_path_pattern` で見分ける）のフラグの規則。件数の上限
  （`max_items`）・`--force` のような作り直しのフラグ（`force_flags`）・値を限定するフラグ（`grades_flag`）である。
- 流れが PR の形（`[tasks] flow = "pr"`）のときの、Worker の clone かクラウドのセッション（環境変数 `CLAUDE_CODE_REMOTE` が `true`）から既定のブランチへの `git push`。人が許した push は正当な実行である。

上のもの以外の deny は、人の許可があっても外れない。次のものが当たる。

- メモリの保存先への書き込み
- バージョンの固定への書き込み
- `pkill` を別のコマンドと同じ Bash の呼び出しに入れる形
- ユーザの tmux のサーバに届きうる `kill-server` / `kill-session`
- 一時 index
- 別のワーキングツリーを触る複合コマンド
- `git add -A`
- DB のファイルを捨てる操作（`db_paths`）
- mise を通さない runner（`bare_runners`）
- 公開しない名前を含む `gh` の書き込みと、`git push --no-verify`（`[guard] private_names = true` のとき）

許可があっても事故になる操作なので、判定の側では外させない。メモリを使わないことはユーザの決定なので、機械では外させない（→
[エージェント運用の原則 / 知識はエージェントのメモリでなくリポジトリに書く](./agent-rules.md#知識はエージェントのメモリでなくリポジトリに書く)）。
バージョンの固定を書き換えると、確認なしに通る `harness` の呼び出しが別のツールを起動しうる。

`ask` の判定には、`AGENT_GUARD_OK=1` を使えず、確認の画面がそのまま確認になる。

- 不可逆な公開（`irreversible_scripts` に書いたスクリプト）は `ask` である。
- `git push --force`、remote の branch を削除する push、`git push --mirror` も `ask` で、`AGENT_GUARD_OK=1` を付けても `ask` のままである。
- 流れが PR の形のときの、Worker の clone かクラウドのセッションから既定のブランチへの強制の push は `deny` で、`AGENT_GUARD_OK=1` を付けると `ask` になる。
- Codex では、これらは `deny` になる。

# guard を起動できないとき

派生リポジトリで固定したバージョンの agents-harness を起動できない（mise が無い・そのバージョンが入っていない）ときは、guard そのものを
起動できないので、bootstrap が代わりに PreToolUse に deny を返す。bootstrap の判定は、起動できるかどうかと 2 つの形だけで、guard の規則は
コピーしていない。

- guard の呼び出しは、固定したバージョンをインストールしない。
  - timeout（10 秒）を超えて中断されたフックは、ツールの呼び出しを止めない（Claude Code 2.1.358 と Codex 0.180.0 で確認）。このため、ダウンロードを
    待たずに deny を返す。
  - deny の理由に出るコマンドを単独で実行し、止められた操作をやり直す。
- 通るのは次の 2 つだけで、ファイルの書き込みは止まる。
  - deny の理由に出る導入のコマンド（bootstrap の `install`）。`./` を付けた形と絶対パスの形も通る。別のコマンドをつないだ
    形と、引数を足した形は止まる。
  - 先頭に `AGENT_GUARD_OK=1` を付けた Bash のコマンド。
- この deny では、`AGENT_GUARD_OK=1` がコマンド全体を通す。
  - guard を起動できないので、[AGENT_GUARD_OK=1 で外せる規則](#agent_guard_ok1-で外せる規則) で「外れない」とした規則（`git add -A` など）も
    適用されない。
  - 導入できないマシンで人が許可したときだけ使い、まず導入を試す。
- 固定ファイルに衝突のマーカー（rebase や merge が固定の行で止まった形）があっても、mise が設定を読めないことだけでは、この deny にしない。
  - bootstrap は、固定の行から読んだバージョンを、設定を読まずに参照する。読むのは最初の固定の行である（rebase では
    rebase 先の側、merge では自分の側）。
  - そのバージョンが入っていれば、guard は起動し、規則どおりに動く。固定ファイルの書き換え（`git checkout`・`git restore` で
    片側を取る形を含む）は止まったままで、`git rebase --abort`・`git rebase --skip`・`git merge --abort`・`git status` は通る。
  - 入っていなければ、guard はインストールせず、この deny になる。通るのは上の 2 つだけなので、これらの git のコマンドも
    止まる。導入のコマンドを実行すると、guard が起動する。
  - マーカーが commit に入っていて進行中の操作が無いときは、`.agents/harness/bin/bootstrap sync --to <tag>` でファイルを書き直す
    （`<tag>` はマーカーの間の 2 つのうち新しい方）。起動した guard は、このコマンドを止めない。

# 固有のテーブルテスト

派生リポジトリ固有の行は、その clone の固有のテーブルテスト（`.config/agent-harness-cases.toml`）に書き、`harness guard-cases` で実行する。
書き方・実行する行・終了コードは `harness guard-cases -h` にある。

- 実行するのはそのファイルの表だけで、ハーネスの共通の行は、派生リポジトリでは実行しない。
- 共通の行の正しさは、ハーネスのリポジトリのテストが確認する。
- 汎用の規則が bootstrap を通して有効かは、doctor の C05 が確認する。
- ワーキングツリーの事実で分かれる規則（DB の持ち主の clone かどうか）で固有のパスを固定したいときは、`[[owner]]` に行を足す。
- Python の形（`.py`）のファイルだけがある clone は、ファイルが無い clone と同じに扱い、何も実行しない。

止める側のテーブルテストは、deny だけでなく、正当な形が通ることも確認する。誤検知で作業が止まるほうが、止め漏れより高くつく。テーブルテストの
考え方は [テーブルテストは失敗する例と通る例を持つ](./checks.md#テーブルテストは失敗する例と通る例を持つ) にある。
