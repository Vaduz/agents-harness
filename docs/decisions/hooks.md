# hooks — 決定の記録

hook の配線・session の hook・止めない側の助言についての決定を、話題ごとに並べる。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にある。guard の判定そのものは
guard の記録（guard.md）が持つ。

# ホストは symlink と command 越しにソースを読む（実測）

- 症状（実測）: このリポジトリ自身の hook と skill の配線は、`.agents/` の下を指していた。Claude Code の設定の hook の command は
  プロジェクトのルートからの .agents/hooks/ の下の hook を指し、Codex の配線の command は git のルートからの
  .agents/hooks/ の下の guard を指していた。入口の symlink は 3 本（`.claude/hooks`・`.claude/skills`・`.codex`）だった。ソースを
  `.agents/` の外へ移したあとに、ホストがそれを読むかは測っていなかった。2026-09-26（Claude Code 2.1.283・codex-cli 0.157.0）に、
  条件と手順を添えて測った。
  - Claude Code の skill: `.claude/skills` を `.agents/` の外への symlink にした形と、実ディレクトリの中に skill ごとの symlink を
    置いた形の両方で、一覧に出て発動した。`.claude/skills` を消すと、`.agents/skills` もルート直下の skills も読まれなかった。
  - Claude Code の hook: `.claude/hooks` を消しても hook は全部起きた（`.claude/hooks` は読まれない）。command が
    プロジェクトのルートからの src/hooks/ の下を指す hook は、SessionStart・UserPromptSubmit・PreToolUse で起きた。
  - Codex の skill（モデルを呼ばない `codex debug prompt-input` の Skill roots の表で確認）: `.agents/skills` と `.codex/skills` を
    読み、symlink は実パスに解決する。`.codex` を `src/codex` へ向けても読まれた。ルート直下の skills と `.claude/skills` は読まない。
  - Codex の hook: 信頼の無い clone では、`.codex` を `src/codex` へ向けて置いた試しの hook は起きなかった。
  - 測っていないもの: 信頼を与えた状態での Codex の hook の発火（信頼を記録するとユーザの Codex の設定を書き換えることになる。
    信頼の確認を飛ばすフラグは、Claude Code の auto mode の判定が拒否した）。プロジェクトの設定に書いた hook の command が `src/` を
    指す形は、設定を書き換える操作が拒否されたので、起動したセッションの `--settings` の引数で渡して測った。
- 決定: 配線は `.agents/` の外のソースを直接指してよい。skill の入口は symlink にする（`.claude/skills` と `.agents/skills`。Codex は
  `.agents/skills` を直接読むので `.codex/skills` は要らない）。Claude の hook は設定の command のパスから起動し、`.claude/hooks` の
  symlink は置かない。測った条件と手順は
  この記録の追記に書いた。Codex の hook を信頼を与えた
  clone で測ることは、配線を作る段階へ未決として残した（次の見出しで決着した）。
- 理由と却下した案: これは配置の案を比べた決定ではなく、ホストのふるまいの測定で、却下した案は無い。測定の結果、ソースを
  `.agents/` の外へ置く配置が成り立つことが分かった。
- 配線を作った後の実測（Claude Code 2.1.283・codex-cli 0.157.0、2026-09-26。この配線を持つ新しい clone で
  `uv sync --python /usr/bin/python3` の後に測った）: Claude は、プロジェクトの設定（`--setting-sources project`）から読んだ当時の
  入口の command で、SessionStart の 3 本・UserPromptSubmit・PreToolUse の guard（`git add -A` を deny）・Stop が起き、skill は
  5 本が一覧に出た。観察の仕方は上の実測と同じ（非対話のセッションの `init` の行と hook の応答の行）。Codex は、モデルを呼ばない
  `codex debug prompt-input` で、skill の根が skills/ の実パスの 1 つになり、5 本が出た（`.agents/skills` と `.codex/skills` は
  同じ実体を指す）。実体を package の中へ移した後も同じ観察で hook が全部起き、skill が 5 本出て、skill の根は
  src/agents_harness/skills の実パスの 1 つになった（2026-09-26、同じバージョン）。
- 出どころ: 2026-09-26。Worker の実測。Codex の hook を測り残すことはユーザの判断（同日）。
- 追記（2026-12-30。配布する文書の layout.md から移した測定の条件と手順）:
  - 元の観測にはバージョンが残っていない。2026-09-19 の時点で入っていたのは Claude Code 2.1.278 と codex-cli 0.155.1 で、Claude の側の入口
    （`.claude/` の symlink 越しの読み込みと clone 先での解決）はこのバージョンで有効だった。2026-09-26 に両方の側を測り直した。
  - 条件: Claude Code 2.1.283・codex-cli 0.157.0・Linux（WSL2）、このリポジトリの clone（HEAD c7508ef）。試した symlink とファイルは追跡せず、
    測り終えてから HEAD の状態へ戻した。以下で「ルート直下の skills」は、`.agents/skills` を写して試しの skill を 1 本追加した、追跡しないディレクトリを指す。
  - Claude Code は、clone のルートで別のセッションを非対話で開始して観察した。
    `claude -p --model haiku --output-format stream-json --verbose --include-hook-events --no-session-persistence --setting-sources project --session-id <uuid> '<prompt>' < /dev/null`
    skill が一覧に出たかは、出力の `init` の行の `skills` に名前があるかで確認した。skill が起動したかは、`--disallowedTools=Read,Bash,Glob,Grep`
    を追加し、Skill のツールで試しの skill を起動するよう依頼して、本文にだけ書いた文字列が答えに出るかで確認した。フックが起動したかは、
    フックの応答の行（フックの名前と終了コード）と、試しのフックが残した記録（stdin の JSON のイベント名と `session_id`、自分のパスを 1 行追加し、
    exit 0 で終わる）で確認した。
  - Claude Code の結果: HEAD の設定のままでは `.agents/skills` の 5 本が出て、SessionStart の 3 本・UserPromptSubmit・Stop が exit 0 で起動した。
    `.claude/skills` をルート直下の skills への symlink にすると試しの skill が一覧に出て本文が渡り、実ディレクトリの中に skill ごとの symlink
    を置くと置いた分だけ出た。`.claude/skills` を削除すると、プロジェクトの skill は 1 本も出なかった。`.claude/hooks` を削除しても同じフックが
    全部起動し、PreToolUse の guard も exit 0 で返った。
  - 追加した試しのフック（SessionStart・UserPromptSubmit・PreToolUse の matcher `Bash`。command は
    `/usr/bin/python3 "$CLAUDE_PROJECT_DIR/src/hooks/probe.py"`）は 3 つとも起動し、`CLAUDE_PROJECT_DIR` は clone のルートだった。追加した先は
    `.claude/settings.json` でなく、起動したセッションの `--settings` の引数である。測っていた側のセッションが自分のプロジェクトの設定を
    書き換える操作は、Claude Code の auto mode の判定が拒否した。プロジェクトの設定から読んだ場合は測っていない。
  - 同じ clone で動いていた測る側のセッションにも、`.claude/skills` を付け替えた直後に試しの skill が使えるようになった通知が届いた。動いている
    セッションも `.claude/skills` の付け替えを読み直す。
  - Codex の skill は、モデルを呼ばない `codex debug prompt-input 'hello'` で確認した。出力の `Skill roots` の表に、読んだディレクトリが実パスで
    並ぶ。基準ではリポジトリのルートは `.agents/skills` の 1 つだった。`.codex` を実ディレクトリにして `.codex/skills` に試しの skill を置くと、ルートが
    2 つになった。`.codex` を `src/codex` への symlink にすると、ルートは解決した実パス `src/codex/skills` で出た。`.agents/skills` をルート直下の skills
    への symlink にすると実パスで出て skill も出た。実ディレクトリの `.agents/skills` の中の skill ごとの symlink も出た。`.agents/skills` を無くすと、ルート直下の
    skills を置いても `.claude/skills` をそこへ向けても、ルートは 1 つも出なかった。この clone はユーザの Codex の設定で信頼したプロジェクトでは
    なかったが、skill は読まれた。
  - 信頼の無い clone の Codex の hook は、`.codex` を `src/codex` への symlink にして試しのフックの設定（SessionStart・UserPromptSubmit・
    PreToolUse）を置き、`codex exec --json --ephemeral -s read-only` でシェルを 1 回使わせた。コマンドは実行されたが、試しのフックは 1 つも起動
    しなかった。この測定では信頼を与えていない（信頼を記録するとユーザの Codex の設定が書き換わる。
    その回だけ信頼を省く `--dangerously-bypass-hook-trust` は、auto mode の判定が拒否した）。`.codex` の無い clone で `.agents/hooks.json` を読むかは、測っていない。
  - 上の実測から、ソースを `.agents/` の外に置くときの読ませ方は次のとおり。skill は、実体をルート直下に置き、`.claude/skills` と `.agents/skills` を
    symlink にする（派生リポジトリで自分の skill と一緒に使うときは、実ディレクトリにして配布する skill を 1 本ずつ symlink で置く）。どちらの
    ホストもルート直下のディレクトリを自分では読まないので、symlink は省けない。Claude の hook は `.claude/settings.json` の command からソースを
    直接指し、`.claude/hooks` の symlink は要らない。Codex の hook は、実ディレクトリの `.codex` の中の hooks.json（設定への symlink）から読める
    command でソースを指す。信頼を与えた clone では起動し、deny が適用された（2026-09-27 のユーザの実測）。信頼は設定のパスと内容のハッシュに
    結び付くので、内容が変われば信頼し直す。付け替えた後に信頼し直すところは測っていない。
- 追記（2026-12-30。配布する文書の layout.md から移した事実）: `.claude` 自体を symlink にすると、Claude Code 本体は、プロジェクト設定の
  書き込みだけを、親ディレクトリを `O_NOFOLLOW` かつ `O_DIRECTORY` で開いて拒否する（`ENOTDIR`）。読み込みは realpath 越しに通る。
  permission の保存のほか、resume 用のファイルの書き出しなど、同じ判定を通る書き込みがある。元の観測に Claude Code のバージョンは
  残っておらず、測り直していない。

# Codex は信頼を与えた clone でだけ配線の hook を起動する

- 症状（実測）: package の形の配線の hook を、Codex が信頼を与えた clone で起動するかは未決だった。ユーザが 2026-09-27
  （codex-cli 0.157.0）に、agents-harness の main を新しく clone した clone で測った。配線は `.agents/hooks.json` を `.codex` 越しに読む
  形で、command は guard を起動する入口の呼び出し（Codex のフラグ付き）だった。
  - 非対話（`codex exec -s workspace-write` で `git add -A` を頼む）: hook は 1 つも起きず、`git add -A` は終了コード 0 で通った。信頼の
    問い合わせは無く、ユーザの Codex の設定の hook の状態の節に、この clone の記録は増えなかった。
  - 対話（`codex` で同じ依頼）: `git add -A` は「Blocked by hook」で止まり、理由は guard の deny の文面そのままだった。その後、
    Codex の設定に、この clone の `.codex/hooks.json` の PreToolUse の 1 件目を指すキーが増えた（値は信頼のハッシュと有効の印の 2 つ）。
- 決定: Codex は、信頼を与えた clone でだけ、配線の hook を起動する。信頼は配線ファイルのパスと内容のハッシュで記録されるので、配線の
  中身が変われば信頼し直すことになる。非対話の `exec` は、信頼の無い hook を問い合わせずに走らせない。そのため、信頼を与えていない
  clone で Codex を非対話で使うと guard は効かない。派生リポジトリで Codex を非対話で使うときは、先に対話の `codex` で信頼を与える。
  信頼を与えた後の非対話の `exec` が hook を起動するか、配線を付け替えた後に信頼し直す手順は、測っていない。
- 理由と却下した案: 未決を実測で決着させた決定で、案を比べたものではない。却下した案は無い。
- 測定の条件の追加: model は gpt-6-astra。clone は `uv sync --python /usr/bin/python3` をした状態で、Codex の設定（ホーム
  ディレクトリの .codex/config.toml）の `[hooks.state]` に増えたキーは `.codex/hooks.json:pre_tool_use:0:0`（値は trusted_hash と
  enabled の 2 つ）。
- 出どころ: 2026-09-27。ユーザの実測。Worker が設計と文書に反映し、Organizer が検証した。

# guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す

- 症状（実測）: 派生リポジトリで、固定したバージョンの harness を起動できない（環境が無い・バージョンが合わない）ときの
  guard と各 hook の扱いが、決まっていなかった（2026-09-27）。
- 決定: 固定したバージョンの harness を起動できないときは、次のとおり。
  - guard は PreToolUse に deny を返し、理由に導入のコマンドを出す。通すのは Bash の 2 つだけ。語が導入のコマンドと完全に一致する
    単独のコマンドと、先頭が `AGENT_GUARD_OK=1` のもの。導入のコマンドにほかのコマンドをつないだ形は止める。
  - session-start は、理由と導入のコマンドを additionalContext に出す。錠が取られていれば、入れている最中と出す。ほかの hook は
    1 行出して終了コード 0 で抜ける。CLI は 1 行出して終了コード 1 で終わる（git の pre-commit も止まる）。
  - 導入は、入口の `install` と `hook session-start-tools` だけが行う。錠で順番にし、錠を取ったあとにもう一度見て、入って
    いれば何もしない。commit の前には取りに行かない。導入を起動する hook を session-start でなく session-start-tools にしたのは
    Organizer の判断。
- 理由と却下した案: guard を起動できないときに通す Bash を、語が完全に一致する単独の導入のコマンドと、唯一の抜け道の 2 つに
  限る形は、設計（[docs/distribution.md / フックの設定](../distribution.md#フックの設定)）で決まっており、この決定でも変えていない。この決定で比べたほかの案は、導入の手段に関するもので、
  今は当たらない。
- 止めることの決定（ユーザの判断、2026-09-26）: guard を起動できないとき（mise が無い・固定したバージョンを入れられない）は
  止める。理由は、方針「設定を消せば規則が緩む形にしない」と同じ側に倒すこと。起動できないときに通す形にすると、固定した
  バージョンを消すか壊すだけで止める規則が 1 つも当たらなくなる。
- 代償 1: 止める権限を 1 か所に閉じる形と食い違う。bootstrap が「導入のコマンドなら通す」「起動できなければ止める」という
  判定を持ち、guard の外に止める判定がもう 1 つできる。bootstrap の判定は起動できるかどうかと導入のコマンドの形だけに限り、
  guard の規則を bootstrap に写さない。bootstrap の判定表（`crates/agents-harness/tests/bootstrap.rs`）は、止める例（導入の
  コマンドに別のコマンドをつないだ形を含む）と通す例を対で持つ。
- 代償 2: 導入できないマシンでは、人が `AGENT_GUARD_OK=1` で通すまでエージェントが何もできない。SessionStart で導入まで
  済ませるので、そうなるのは導入に失敗したときと SessionStart を通らない起動方法のときに限られる。クラウドや CI で Release を
  取れない場合は、この状態が続く。
- 出どころ: 2026-09-27。案は Worker が出し、Organizer が了承した。
- 追補（2026-12-29。Organizer の判断）: `hook guard` は固定したバージョンをインストールしない。上の決定の「導入は `install` と
  `hook session-start-tools` だけが行う」に対して、それまでのコードは、mise があれば `hook guard` を含むどの呼び出しでも `mise install` を
  実行していた。今インストールするのは `hook guard` 以外の呼び出し（`session-start`・`session-start-remote`・ほかの hook・CLI・git の hook）で、
  変えたのは guard だけである。`session-start` を残すのは、`session-start-tools` と並んで起動し、固定が変わった後の最初のセッションで出力が
  欠けるのを防ぐためである。
  - 実測（現行の配線の guard の timeout 10 秒、固定したバージョンが無く `mise install` が 40 秒かかる偽の mise、代わりの API、隔離した
    `HOME` と `CODEX_HOME`）: Claude Code 2.1.358（`-p` と対話の画面）と Codex 0.180.0（`codex exec`。対話の画面は測っていない）のどちらも、
    hook を打ち切った後にツールの呼び出しを実行した。Claude の対話の画面には知らせが出なかった。`codex exec` は
    「hook: PreToolUse Failed」を出した。すぐに失敗する `mise install` では deny、インストール済みなら実行した。mise 2026.10.17 で、接続を
    受けて応答しないプロキシでの `mise install` は約 170 秒で失敗した（HTTP の 20 秒の上限と再試行）。
  - 却下した案: 上限を付けて待つ形（約 7 秒）は、遅いダウンロードが呼び出しのたびに打ち切られて最初からになり、macOS に `timeout` が無いので
    bootstrap に監視を足すことになる。guard の timeout を延ばす形は、全部の派生リポジトリの配線が変わり、応答の無いネットワークでは呼び出し
    ごとに数分待ち、新しい上限を超えれば通る。deny してから背景でインストールする形は、プロセスが残り、インストールが重なりうる。今のままの
    形は、インストールが 10 秒を超える間の呼び出しに guard が効かない。
  - 代償: セッションの途中で固定が変わると、次の呼び出しが 1 回 deny になり、エージェントが導入のコマンドを単独で実行する。ダウンロードが
    10 秒より短いマシンでは、それまで自動で直っていた。
  - guard の `mise where`: インストールをやめても、入っていないバージョンの `mise where` は GitHub に問い合わせる。応答の無いネットワークでは
    1 回 6.0 秒かかり、2 回引く guard は timeout の 10 秒を超えて打ち切られた。guard がバージョンを付けて引くときは、`MISE_OFFLINE=1` を付け、
    固定の tag の先頭の `v` を外す（→
    [配布は mise 経由にし、派生には sh の bootstrap だけを届ける](./architecture.md#配布は-mise-経由にし派生には-sh-の-bootstrap-だけを届ける)）。
    CLI とほかの hook の引き方と、すべての `mise install` は、固定の値のままにする。
  - `v` を外す理由（mise 2026.10.17。隔離した mise に mise で入れた v2.56.0 を、`MISE_OFFLINE` の有無、`MISE_NO_CONFIG` の有無、cache が
    在る形と空の形で引いた）: backend の記録は、mise の installs の直下の .mise-installs.toml と、道具のディレクトリの
    .mise.backend.toml の 2 つで、次の 4 つの状態を比べた。両方在る・道具の側だけ無い・installs の直下の側だけ無い、の 3 つは、`@v2.56.0` がオンラインでもオフラインでも引けた。
    両方とも無い状態は、オンラインでは引け、オフラインでは「入っていない」だった。`@2.56.0` は 4 つの状態のすべてで、オフラインでも引けた。
    prerelease の固定は、`@v1.0.0-rc.1` が結び付かず `@1.0.0-rc.1` が結び付くので（→
    [bootstrap は conf.d の固定のバージョンを mise where に渡す](./sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す)）、この形で悪くならない。
  - 残る形: 固定の行を読めない clone のバージョンを付けない `mise where` と、ほかの理由で応答しない mise は、今も guard が打ち切られうる。

# Codex の hook の配線は .codex を実ディレクトリにし hooks.json だけ symlink にする

- 症状（実測）: Codex の sandbox が `workspace-write`（ユーザの Codex の既定）のとき、`.codex` が `.agents` への symlink のハーネスの clone では、
  道具のコマンドが 1 つも走らず、「cannot enforce sandbox read-only path … because it crosses writable symlink …」で止まった
  （codex-cli 0.157.1、Linux（WSL2）、2026-09-27）。`-s read-only` と sandbox の外では走った。Organizer がモデルを呼ばない
  `codex sandbox -- ls .codex` で測ったときは再現しなかった。`-P` を付けない `codex sandbox` は read-only の sandbox で、この
  読み取り専用の置き場を足す処理を通らないためだった。原因を測り直した結果は次のとおり（モデルを呼ばない手順だけで測った）。
  - workspace-write の sandbox（`codex sandbox -P :workspace`）は、書ける根の中の `.codex` と `.agents` を読み取り専用にする。そのどちらかが
    symlink だと組めない。手元にあった codex-cli 0.140.0 から 0.157.1 までの 12 バージョンで同じだった。
  - 仮の clone で 5 つの形を比べた。`.codex` が `.agents` への symlink は組めない。`.agents` が symlink も組めない。実ディレクトリの
    `.codex` の中に symlink は組めて hook も読まれる。実ディレクトリの中に実ファイルも同じ。`.codex` が無いと組めるが hook が見つからない。
  - Codex が hook の配線として読むのは `.codex/hooks.json` だけで、`.agents/hooks.json` は直接読まない。skill は `.agents/skills` を直接
    読むので `.codex/skills` は要らない。
  - hook の信頼のキーと中身のハッシュは、どの形でも同じだった。
- 決定: `.codex` は実ディレクトリにし、中に `.agents/hooks.json` への symlink の `.codex/hooks.json` を 1 本だけ置く。`.codex/skills` は
  置かない。Codex の配線の実体は今までどおり `.agents/hooks.json`（届けるファイル）で、変わるのは `.codex` の形だけ。信頼のキーと
  ハッシュは変わらないので、与えた信頼はそのまま当たる。派生リポジトリでは、バージョンアップして sync を 1 回回すと、前のバージョンが届けた `.codex` の
  symlink が消え、実ディレクトリと `.codex/hooks.json` の symlink に置き換わる（記録に `.codex` が無い clone は、symlink を `git rm` で
  外してから回し直す）。測った条件と結果は、
  この記録の症状と追記にある。点検（doctor）は、`.codex` が
  symlink の clone を理由つきの fail にする。配線の全体は
  [docs/development.md / このリポジトリのフックの設定](../development.md#このリポジトリのフックの設定)にある。
- 理由と却下した案: 却下した案は 2 つ。`.codex/hooks.json` を実ファイルとして届け、`.agents/hooks.json` を届けるのをやめる案は、
  symlink が 1 本減るが、Codex の配線の置き場を変えることになり、直す範囲が広い。今のまま sandbox の種類を文書で縛る案は、Codex の
  既定の sandbox で guard も道具も走らないので採らない。macOS の Seatbelt の sandbox で同じ扱いになるかは測っていない。
- 測り方の追加: 「cannot enforce sandbox read-only path」の出どころは Codex の linux-sandbox/src/bwrap.rs。hook の配線として何を
  読むかは app-server の hooks/list で確認した。
- 出どころ: 2026-09-27。Worker と Organizer の実測。決めたのは Organizer（Worker の案 A を了承した）。
- 追記（2026-12-30。配布する文書の layout.md から移した測定の条件）: codex-cli 0.134.0 は sandbox の起動方法が違い、比較できなかった。
  hook は app-server の hooks/list で確認した。信頼は、作業用の CODEX_HOME の設定で試しの clone に与え、ユーザの設定は書き換えていない。

# core.hooksPath は導入後の session-start-tools が書く

- 症状（実測）: 新しく clone した最初のセッションで、`core.hooksPath` が向かず、commit 前の検査が走らないことがあった（2 回目の
  セッションでは付く）。agents-template（固定 v1.0.3）を scratch に clone し、配線の SessionStart の 3 本を配線の timeout（15・600・600 秒）
  で並行に起動して前後を比べた（2026-10-04）。固定のバージョンが mise に在れば 0.09 秒で書く。導入に約 2 秒かかる冷えた導入（3 回で 3.40・
  1.85・3.21 秒）でも書く。導入を 20 秒遅らせると、session-start が終了コード 124（timeout）で停止し、core.hooksPath は付かず、2 回目では
  0.1 秒で書く。mise が無いと、session-start は終了コード 0 で終わって 1 行出し、付かない。原因は、書くのが session-start だけで、
  timeout が 15 秒であること。導入を担う session-start-tools（600 秒）は書かなかった。
- 決定: core.hooksPath を書く処理を session-start から外し、session-start-tools の最初（最新への自動のバージョンアップより前）へ移す。判定は今と
  同じ 1 か所の関数のままで、書いたときの 1 行は session-start-tools の人向けの知らせの先頭に出す。書き手は 1 つにする。手動で実行する
  `harness git-hooks` は同じ判定を使い、向けないときも終了コード 0 で終わる（hook を入れるツール（provider）を使う派生リポジトリで、CI の
  このステップが失敗しないようにするため。向いていないことは点検の C12 が知らせる。書こうとして書けなかったときだけ 1）。配線の
  timeout は変えない。導入を遅らせた形の判定表（導入のときだけ待つ包みを PATH の先頭に置き、session-start が打ち切られても
  session-start-tools が書くこと。前の形に戻すと落ちる）と、導入を 20 秒待たせた実機の確認（20.3 秒で向く。前のバージョンの実行ファイルでは
  向かない）で確認した。
- 理由と却下した案: 自動のバージョンアップより前に置くのは、sync も計画で core.hooksPath を書くので、先に書いておけば sync の判定は書き済みに
  なり二度書かないため。書き手を 1 つにするのは、2 本の hook に置くと、固定のバージョンが在るときにほぼ同時に git の設定を書こうとして、
  錠の競合で片方が失敗するか、両方が書いて知らせが 2 行になるため。却下した案は 2 つ。session-start の timeout を 600 秒にする案は、
  導入が遅い場合しか直らず（bootstrap は session-start では mise を入れない）、配線の変更でバージョンがマイナーになり、15 秒で終わる短い hook と
  いう区切りが無くなる。bootstrap の早抜けを変える案は、単独では何も書けない（harness が起きない）うえ、bootstrap の sh の中で書くと
  判定を sh に写すことになり、判定は 1 か所という方針に反する。残る欠け: 導入が 15 秒を超える最初のセッションでは、session-start の
  context（ほかのセッションの数・作業ツリーの汚れ・restart の名乗り・固定のバージョンの置き場の知らせ）は今も落ちる。Codex の配線には
  SessionStart が無いので、Codex のセッションは変わらない。
- 適用と経緯: v1.2.0 から（v1.1.0 までは `session-start` が向けていた）。固定したバージョンの導入が要る新しい clone の最初の
  セッションで向かず 2 回目で向いたことは、ロードマップの記録（2026-10-01）にある。`session-start-tools` は timeout が導入を
  待てる長さで、bootstrap が mise と固定したバージョンを入れてから起きる。自動のバージョンアップの commit が向けた後の
  hook（commit 前の検査）を通す順は、前と変わらない。
- 残るもの: 導入が `session-start` の timeout を超える最初のセッションでは、`session-start` の知らせのうち tmux のサーバの
  食い違いも出ない。curl もネットワークも無いマシンでは、どの hook も harness を起動できず向かない（途中で導入が通ったときは
  `install` が向ける → [bootstrap の install も harness へ渡す](./sync.md#bootstrap-の-install-も-harness-へ渡す)）。
- 実測の条件（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）: overlay（[判定表と開発用の道具はユーザの mise の state に書かない](./devtools.md#判定表と開発用の道具はユーザの-mise-の-state-に書かない)）の中で、
  輸出元のリポジトリの b40249f（固定 v1.0.3）の新しい clone を作り、固定したバージョンの置き場を overlay の中で消した。PATH の
  先頭に、`mise install` のときだけ 20 秒待ってから置き場に実行ファイルを置く包みを置き、配線の SessionStart の 3 本を配線の
  timeout で並行に起動した。この変更の build では `session-start` が 15 秒で打ち切られ（終了コード 124）、`session-start-tools` が
  20.3 秒で向けて知らせた。v1.1.0 の Release の実行ファイルでは同じ条件で向かず、待たせない形ではこの変更の build が 0.4 秒で
  向けた。判定表は crates/agents-harness/tests/bootstrap.rs と crates/agents-harness/tests/hook_advisory.rs。
- 出どころ: 2026-10-04。Worker の案を Organizer が了承した（案 A）。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - 以前は hook を `.git/hooks/` に clone ごとに入れていて、中身が内部の runner のパスを直接起動していたので、ディレクトリを移したときに全部の clone が
    入れ直した。

# システムが包んだ入力ではセッション名を付けず、包みで付いた名前は付け直す

- 症状（実測）: 派生リポジトリの 1 つで 2026-09-11 に、Organizer が Worker の 3 セッションへ SendMessage で連絡した直後、3 本とも名前が
  「作業ツリー名 + 包みの文字列の先頭（`<cross-session-message from=…`）」の形になった（transcript の名前の記録で確認）。バックグラウンドの
  セッションには `<task-notification>` を含む名前も付いた。他セッションからの連絡とバックグラウンドの完了通知は、UserPromptSubmit
  として hook に届き、prompt の先頭がこの包みで始まる。hook は、10 文字以上で前置きのスキップ一覧の文字（`/`・`!`・`#`）で始まらない
  最初の行をタスクの説明とみなすので、包みの行がそのまま名前になった。名乗り直しは 1 セッション 1 回なので、この誤った名前で唯一の
  機会を使い切り、人があとから本当のタスクを打っても直らなかった。名乗り直しの瞬間に SendMessage の宛先が変わり、Organizer が
  既定名へ送った 2 通目は「No agent named … is reachable」になった。翌日（2026-09-12）に、修正より前に起動したセッションの名前が
  直らないというユーザの報告があった。transcript に壊れた名前の記録が残り、hook は名前の記録が 1 件でもあれば黙るため。手元の
  165 本の transcript では、包みで付いた名前が 34 本、正しい名前が 131 本だった。
- 決定: prompt の実質的な 1 行目が `<` で始まる入力（cross-session-message・task-notification・local-command-caveat・command-name・
  system-reminder など）は、名前にしない。包みの中身（2 行目以降）へ降りて名前を取ることもしない。中身は他セッションの依頼や完了
  通知で、そのセッションが始めたタスクではないため。判定は包みの種類を見ず、`<` で始まるかだけで行う。あわせて、最後の名前の記録
  （見るのは最後の 1 件）の名前に `<` が入っていれば「まだ名前が付いていない」とみなし、次に人が打ったタスクのプロンプトで名乗り直す。
  名乗り直しを 1 回に絞る決定（宛先が変わるため）は変えず、壊れた名前のときだけその 1 回の権利が戻る。判定表を新設した。この判定は、
  のちにハーネスの session-title hook に取り込まれ、今のコードの包みの印と、包みで付いた名前を「付いていない」とみなす判定がそれに
  当たる。
- 理由と却下した案: 却下した案は 2 つ。前置きのスキップ一覧に `<` を足す案は、包みの行を飛ばして次の行を名前にするので、Organizer の
  依頼文で Worker が名乗ることになる。宛先が変わる副作用そのものを直す案は、改名を 1 回に絞る決定を変えることになるので採らず、
  Organizer が改名後の名前を取り直す運用にした。残る欠けは、`<` で始まる人のプロンプト（HTML の断片を貼る場合など）でも名乗らなく
  なること。名乗らない側の失敗で、害は既定の名前のままに留まる。人が名前に `<` を含めた場合も名乗り直しの対象になる。
- 出どころ: 2026-09-11 と 2026-09-12。前半は Organizer の観察、後半はユーザの報告。直したのは Worker。

# Stop hook の lint は追跡対象だけを渡し、除外したファイルを失敗に数えない

- 症状（実測）: 派生リポジトリの 1 つで 2026-09-19 に、`tmp/` の下のファイルを触るたびに、Stop hook が「eslint が落ちている」と言い、直す
  方法が無かった。`tmp/` は eslint の無視の設定に意図して入れてある。eslint は、無視するファイルを名指しで渡されると「無視した」
  という警告を出し、hook が警告 0 を求めるフラグを渡していたので、終了コードが 0 にならなかった。除外してあることがそのまま失敗に
  なっていた。直しようのない警告が出続けると、hook の出力そのものを読み飛ばす習慣ができ、同じ hook が出す本物の警告（文書の検査の
  実行漏れの注意）も一緒に流れる。実際に 1 セッションで 2 回続けて鳴り、2 回とも「これは直すものではない」と捨てられていた。
- 決定: hook が eslint を起動するときに、無視したファイルの警告を出さないフラグを足し、警告 0 を求めるフラグは残す。判定表を新設し、3 つを
  対で見る。引数に新しいフラグが入り警告 0 のフラグが残っていること。`tmp/` の下だけを渡すと黙ること。eslint が見る場所に本物の違反を置くと
  鳴ること（黙らせすぎていないことの確認）。助言側の hook なので、止める値（`continue: false`）は返さない。
- 理由と却下した案: 却下した案は、警告 0 を求めるフラグを警告を全部消すフラグに置き換える形。警告 0 のフラグが何も見なくなり、同じ事故を別の形で
  起動するので採らない。除外したファイルは検査に渡さない形で足りる。判定表は、eslint の実行環境に依存するので commit 前の検査には入れず、
  hook を触ったときに手で回す。
- 出どころ: 2026-09-19。Worker が直した。

# 整形器の打ち切りの秒数は [advisory.format] の timeout_seconds にし、既定は 15 にする

- 症状（実測）: post-format の hook は、整形器の待ち時間を 15 秒の固定値で持っていた。統合テストの hook_advisory.rs のうち、
  終わらない整形器を置く 1 本が上限まで待つため、29 本の全体が 15.07 秒になった。2026-10-26（main 07f3266e、
  `cargo test --locked --test hook_advisory`）の測定では、関数ごとに回すと、その 1 本が 15.03 秒、残りの 28 本は
  0.00〜0.23 秒（まとめて回して 0.23〜0.26 秒）だった。上限が設定からも引数からも変えられないため、判定表の側だけでは
  減らせなかった。遅い整形器を使う派生リポジトリも、上限を変えられなかった。
- 決定: `[advisory.format]` に打ち切りの秒数のキー `timeout_seconds`（既定 15）を足す。正の整数でない値（0・負・
  整数でない型）は既定の 15 として読む。`max_files` の 0 を「上限なし」とする読み方は採らない。終わらない整形器が、
  編集のたびの待ちを止めるため。統合の判定表は設定で 1 秒にして打ち切りの文を確認し、既定の 15 とその文は hook の単体
  テストで待たずに確認する。0・負・型違いが既定になる対も単体テストに置く。配る設定の雛形には全行コメントで既定の行を
  足した（キーの一覧はコードが正本なので、設定の文書には書き写さない）。
- 理由と却下した案: 待ち時間を設定にすれば、固定値を試験の都合で変えずに、判定表の待ちが 1 秒で済む。却下した案: 環境変数で
  上限を上書きする形（hook 本体に試験用の細工を入れない規則に当たる）。統合テストを単体テストへ移す形（打ち切りの
  経路を hook のプロセスごと確認する表が無くなる）。固定のまま減らさない形（commit 前の検査の rust-coverage の工程が、
  どの commit でも 15 秒を払い続ける）。
- 出どころ: 2026-10-26。ユーザの決定（「設定のキーにする」）。Organizer が選択肢を示し、Worker が実装した。

# 使う人が設定に書いたコマンドを打ち切るときは、子が起動したものも一緒に止める

- 症状（実測）: post-format の hook が整形器を打ち切ると、整形器が起動したプロセスが親の無いまま動き続けた。2026-10-26（main 2308ff14）に
  `cargo test --locked -q --test hook_advisory` を 1 回回すと、回している間に起動した `/bin/sleep 60` が 1 つ、親を init にして残った。
  偽の整形器は sh で、中身が `/bin/sleep 60`。打ち切りは `process::timed::run_prepared` が子の sh だけを kill し、sh が起動した sleep は
  止まらなかった。`bun run …`・`npx prettier …` のような包みの整形器でも、包みだけが止まり、本体が残る。編集のたびに hook が回るので、
  残るものが増えうる。
- 決定: `process::timed` に、子を新しいプロセスグループで走らせ、時間切れでグループ全体を止める版（`run_prepared_group`・`run_grouped`）を足した。
  止め方は `process::group` と同じ `stop_group`（SIGTERM を送り、1 秒の猶予の後に SIGKILL）で、新しい止め方は足していない。`run_group` は出力を
  1 本に混ぜるが、post-format は「stderr があれば stderr の先頭行」を返すので、標準出力と標準エラー出力を分けて返す形を `timed` に置いた。
  時間切れの返し方（`Failure::Timeout`）・hook の文・終了コードは変えない。`run_prepared` は変えず、子だけを kill する。
  使う人が設定に書いたコマンドを回す 4 か所（post-format の整形器・Stop の lint・`harness doctor` の登録した node のコマンド・dashboard の
  サーバの probe）をこの版にした。
  続けて、ハーネスが決めた道具で、孫を起動しうる回し方もこの版にした: linter・同梱の検査器を bun で回す `node_checks::capture`・カバレッジの測定（cargo）・
  `cargo clippy`・`mise install`・doctor が argv のとおりに回す外のプロセス・閉じた clone で回すコマンド。cargo は SIGTERM で終わり、rustc と
  テストの実行ファイルは同じグループなので一緒に止まる。`mise install` は、SIGTERM でも SIGKILL でもすぐ終わり、入れている途中の印を残す（自動の
  バージョンアップが既に同じ止め方をしている → docs/decisions/sync.md#自動のバージョンアップの打ち切りは子のプロセスグループごと停止する）ので、
  子だけを kill していた前と、残る印は変わらず、その下の子が書き続けることだけが無くなる。
  替えないもの: 版の問い合わせ・tmux・ps・gh・security・git など孫を起動しない短い呼び出し。`rustup component add`（途中で止めた置き場の
  扱いを測っておらず、孫も起動しない）。`bun -e` の構文検査（孫を起動しない）。
- 判定表: 落ちる例は、打ち切った後に、整形器の sh が起動した sleeper が残らないこと（hook_advisory の post-format と `timed` の単体テスト）。
  落ちない例は、上限の中で終わる整形器・子が、前と同じ出力と終了コードを返すこと。SIGTERM を無視した環境で回しても、猶予の後の SIGKILL で同じ結果になる
  （単体テストは `process::test_exec::term_default` で SIGTERM を既定の動作にして始める）。
- 理由と却下した案: 却下した案は `run_prepared` 自体をグループ版にする形。git・tmux・gh・ps など、孫を起動しない短い呼び出しまで
  新しいグループに入れることになり、端末の signal の届き方が変わる。
- 出どころ: 2026-10-26。Organizer が別の変更の検収で、残るプロセスを数えて見つけた。Worker が直した。

# 道具が終わった後は、出力の pipe を握る孫を待つ時間に上限を付け、孫は止めずに残す

- 症状（実測）: 道具が時間内に終わっても、その道具が起動した子が標準出力か標準エラー出力の pipe を握っていると、`process::timed` の `collect` と
  `process::group::run_capped` は、その子が終わるまで返らなかった。2026-10-26（main f8696a33、target/debug/harness）に、`(sleep 20 &)` を残して
  すぐ終わる整形器（終了コード 0）を `[advisory.format]` に置き、`timeout_seconds = 3` で `harness hook post-format` を回すと、hook は終了コード 0 で
  20.02 秒かかって返った。打ち切りの上限を過ぎても、読む thread の join が書き手（孫）の終わりまで待った。同じ試しを直した後で回すと 1.03 秒だった。
  編集のたびに回る hook が、daemon を起動して出力を閉じない整形器や、背景にプロセスを残すスクリプトで、上限を守らなくなっていた。
- 決定: 読む thread の結果を join で受け取る形をやめ、読んだ分を共有の置き場（`process::keep_both`）に足していく形にした。子が終わった後は、まず子が終わる前に
  書いた分を読み手が読み終えるのを待ち、そのうえで pipe が閉じていなければ、待ちの始まりから `DRAIN_WAIT`（1 秒）の時点で打ち切って（`process::settle`）、その時点までに
  読んだ出力と子の終了コードを返す。`Timeout` にはしない。
  道具は時間内に終わっているので、打ち切りの文を出すと事実と違う。孫が書き続ける分は捨てる。読み手の thread は、孫が pipe を閉じるまで残る。
  この待ちは上限とは別で、終わりから数えるので、全体は上限を超えうる（超える長さは、1 秒と、子が書いた分を読み終えるまでの時間の、長い方）。上限の残りで切る形は、上限の直前に
  終わった道具の出力の読み残しが出るので採らない。対象は `timed::collect`（`run_prepared`・`run_prepared_group` と、それを呼ぶ `run`・`run_grouped`）と
  `group::run_capped`。読み切れたときの出力・終了コード・打ち切りの文は変えない。`run_group` は前から有限だった。
- 子が書いた分は、読み手が遅れても捨てない（2026-12-27）:
  - 症状（実測）: 打ち切りが時間だけだったので、読む thread がこの 1 秒の間に動けないと、子が終了の前に書いた出力を黙って捨て、呼び出し側は終了コード 0 と
    空か途中までの出力を受け取った。main 4afbb0d8 で読み手の thread を 1.5 秒遅らせると、`watch::cli::tree` の 2 つの試験が、負荷の高いマシンで出たのと同じ文面で
    落ちた。同じ待ちの形の `run_capped`・`run_group`・`background::stream` は、同じ遅れで空の出力を返した。負荷だけでこの遅れが起きたことは確認していない
    （負荷 150 前後で単体試験の全体を 2 回回し、読み手が遅れたのは、孫が pipe を握る試験だけだった）。
  - 決定: 子の終了を見た時点で、読み手ごとに「読み終えた数」と「pipe に残る数」（`FIONREAD`）の和を取り、読み終えた数がそこに達するまでは、時間で打ち切らない。
    この分はすでに pipe の中にあるので、読む thread が動けば終わる。待ちの上限は置かない（置くと、上限に達したときに同じ欠落が起きる）。1 秒の打ち切りが
    効くのは、子が起動したものが pipe を握り続けるときだけで、そのとき呼び出し側は、終了コードと、子が書いた全部と、打ち切りまでに握っている側が書いた分を受け取る。
    握っている側が書き続けても、数は子の終了の時点で決まるので、返るのは 1 秒の時点である。
  - 対象は 3 つの runner（`finish_both` を使う `timed`・`run_capped`、`run_group`、`background::stream` の `Streaming` の `try_wait` と `stop`）。`Streaming` は、
    改行で終わらない最後の行も、pipe が開いたままなら打ち切りの時点で送る。
  - 却下した案: `DRAIN_WAIT` を長くする形。どの値を選んでも、それより遅れた読み手で同じ欠落が起き、孫を残す道具の待ちが値の分だけ伸びる。
  - 判定表: 落ちる例は、読み手を遅らせた 3 つの runner が、子の書いた全部を返すこと（読み手の遅れは、試験のときだけ有効な `process` の `STALL` で入れる）。
    落ちない例は、黙ったまま、または書き続けて pipe を握る孫が居ても、孫の終わりを待たずに返ること。
- 孫の扱い: 正常に終わった道具の孫は、止めずに残す。`run_prepared_group` でも同じ。道具が意図して起動した常駐のプロセスを止めると、使う人の環境を壊しうる。
  この形は前（孫が残る）から変わらないので、使う人から見たふるまいは、返るまでの時間だけが変わる。止めるのは、今までどおり時間切れのときだけ。
  却下した案: 正常に終わった後にもグループへ SIGTERM を送る形（常駐の整形器を壊しうる）。
- 判定表: 落ちる例は、孫が pipe を握る道具で、`timed` の単体テスト（`run_prepared`・`run_prepared_group`）・`run_capped` の単体テスト・post-format の統合テストが、
  孫の終わり（30〜60 秒）を待たずに返り、終了コードとそれまでの出力が残り、孫が残っていること。落ちない例は、孫を残さない道具の、pipe の buffer より大きい
  出力（標準出力と標準エラー出力それぞれ 300,000 バイト）が、前と同じに全部読めること。
- 出どころ: 2026-10-26。直前の打ち切りの変更（グループごと止める版）の Worker が範囲の外として残し、Organizer が実測で再現した。Worker が直した。


# 作業用のファイルの置き場はセッションの頭で伝え、圧縮の後にも伝える

- 症状（実測）: Claude Code 2.1.323（2026-11-13）は、一時ファイルを `/tmp/claude-<uid>/<project>/<session-id>/scratchpad` に置くようセッションへ指示し、
  SessionStart の入力にも `scratchpad_dir` として渡す。エージェントはこれに従い、メモ・下書き・比較用のスクリプトをそこへ置く。Organizer のセッションの
  scratchpad には 315 個のファイルが在り、会話が要約された後に読み直す前提のメモ（ユーザの決定を含む）も在った。この置き場はリポジトリの外で、ユーザから見えず、
  `harness tmp-owners` にも出ない。ユーザから見れば、エージェントのメモリの保存先と変わらない。`tmp/` に置く規則（skill tmp-workspace）は在ったが、
  skill は発動したときにだけ読まれ、毎回読まれる本体の指示に負ける。
- 決定:
  - `hook session-start` が、リポジトリに `tmp/` が在り、`[advisory] tmp_notice`（既定 true）が切れていないときに、context の最後へ 1 文を足す。内容は、作業用のファイル
    （メモ・下書き・使い捨てのスクリプト・中間データ）を、ホストが示すリポジトリの外の scratchpad ではなく、リポジトリの `tmp/claude-<セッション id の先頭 8 桁>-<作業名>/` に置くこと、
    残す必要のある内容は docs か Issue に書くこと、規則は skill tmp-workspace にあること。入力に `session_id` があれば先頭 8 桁を入れ、無ければ `<セッション id の先頭 8 桁>` と書く。
    文は毎セッションの文脈に入るので短くし、詳しい規則は skill に任せる。
  - 圧縮の後: 配線に `compact` の別の block を足し、`session-start` だけを回す（`startup|resume` の block には足さない）。入力の `source` が `compact` のとき、`session-start` は
    その 1 文だけを出す。配線は、配る `src/agents_harness/wiring/claude-settings.json` とこのリポジトリの `.claude/settings.json` の両方。`sync` は matcher ごとの block で合流するので、持たない clone には 1 回足され、
    2 回目では足し直さない（判定表）。
  - 圧縮の後に出し直さないもの（1 つずつ）: ほかのセッションの数・作業ツリーの汚れ・restart の名乗り・固定したバージョンの知らせ・tmux のサーバの知らせは、セッションが始まった時点の事実なので出し直さない
    （圧縮の後の汚れは、ほとんどそのセッション自身の作業なので、汚れの文は嘘になる）。担当の知らせ（`harness tasks brief` で読み直せる）と、会話の記録の回収・削除（`startup|resume` の取り決め →
    [recall.md / 取りこぼしの回収と古いものの削除は SessionStart と recall の動詞と Stop の 1 日 1 回](./recall.md#取りこぼしの回収と古いものの削除は-sessionstart-と-recall-の動詞と-stop-の-1-日-1-回)）も出し直さない。
  - Codex には SessionStart の配線が無いので、共通指示から辿る文書（agent-rules.md の「作業用のファイルはリポジトリの tmp/ に置く」）に同じ規則を 1 節で置き、AGENTS.md の目次に行を足す。
  - skill tmp-workspace に、本体の指示は scratchpad を示すがこのリポジトリでは `tmp/` を使うことと、例外を書く。例外は、リポジトリの外に置く理由が在るものだけ: 実物の Claude と Codex を測る隔離の置き場
    （認証を含む HOME・長いパスを避ける socket。docs/host-measurement.md の手順）。
  - guard で scratchpad への書き込みは止めない。今ある scratchpad の中身は移さず、消さない。`~/.claude/settings.json` は変えない。
- 測定（隔離した環境。2026-11-13、Claude Code 2.1.323、`--model haiku`、`HOME`・`TMPDIR`・tmux のサーバを分け、作業用の clone に、`tmp/` と、入力を記録して `hook session-start` を起動する包みだけを配線した。開発用の build。測定の前後で
  ユーザの `~/.claude/settings.json` と `~/.codex/config.toml` の hash は同じ）:
  - `/compact` の後に SessionStart が起き、入力の `source` は `compact`（開始では `startup`）。どちらにも `scratchpad_dir` が入る。`compact` の block の出力は、その 1 文だけ（先頭 8 桁は入力の `session_id` のもの）。
  - 同じ手順（3 語の挨拶 → `/compact` → 「使い捨ての作業用のファイルを置くディレクトリは」を道具なしで聞く）を、`compact` の block が無い設定と、在る設定で 1 回ずつ回した。無い設定の答えは
    ホストの scratchpad のパス（`/tmp/iso680/…/scratchpad`）で、在る設定の答えは `tmp/claude-4fb4ca38-<task>/`。`startup` の block は、どちらにも在った。
  - 圧縮の前に同じ質問をした回では、どちらの設定も `tmp/` と答えた（要約に、その問答が残ったため）。この回は証拠に使わない。
  - `/clear` と、会話が長い場合の要約の内容は測っていない。1 回ずつの測定なので、確率は言えない。
- 理由と却下した案: `compact` を `startup|resume` の block に足す案は、同じ block の `session-start-tools`（道具の導入・最新へのバージョンアップ・`[phase] session_start` のコマンド）と
  `session-start-remote` も圧縮のたびに回る。`compact` の block に全部の知らせを出させる案は、汚れの文が嘘になる。UserPromptSubmit で毎回言う案は、毎ターンの文脈に入る。guard で止める案は、ユーザが採らない
  （決定）。文を長くして規則の全文を入れる案は、毎セッションの文脈に入るので採らない。入力の `scratchpad_dir` を読んで、その名前を文に入れる案は、本体の指示と同じ名前を文に書くことになり、
  置き場を替えるという内容に余計な情報を足すので採らない。
- 残る欠け: `/clear`（matcher の `clear`）は、後の決定で足した（→ 役割を持つセッションへの頭の知らせは圧縮の後と /clear の後にも出し直す）。Codex は節を読むかどうかが読み手次第で、機械では伝えられない。`tmp/` の無いリポジトリには言わない。
- 出どころ: 2026-11-13。ユーザ（作業用のファイルは tmp/ に置く・残す内容は docs か Issue・セッションの頭で伝える・guard では止めない）。圧縮の後の扱いと、出し直さないものの線引きは Worker が測って決めた。

# 役割の無い pane が clone で動いていることをセッションの頭で知らせる

- 症状（実測、2026-11-13）: Organizer の clone の pane %5 で、Organizer のセッションが `claude --resume <id>` だけの行で動いていた（`AGENT_ROLE` も役割文のフラグも無い）。少なくとも 11:02 から 19:30 まで、誰も気付かなかった。`harness sessions` の役割の欄は `-` と出ていたが、読み手が居なかった。気付いたのは、リリースの前の確認で `harness workers add --check` が「organizer のペインだけ」で断られたとき。`workers add`・`workers remove` が打てず、役割文（`--append-system-prompt`）が渡っておらず、`restart --resume` はこの状態を引き継ぐ。
- 決定（ユーザの決定: 役割の無い pane が動いていることを、ハーネスが知らせる）:
  - 知らせる場所は、`hook session-start`（`startup|resume`）の context に足す 1 文。本人のセッションが、起動した直後（再開も含む）に読む。圧縮の後の開始（`compact`）では出し直さない（起動の形は、セッションが始まった時点の事実なので）。
  - 言うのは、次が全部そろうとき。
    - tmux の pane の中（`TMUX_PANE` が在る）。直し方の `harness restart` が tmux の pane でしか使えないため。tmux の外の端末のセッションは、起動係も作らない形で、ユーザ自身の使い方なので対象にしない。
    - 役割の環境変数（`AGENT_ROLE`。名前は `role::ENV` の 1 つで、設定は無い。→ [役割を読む環境変数の名前は 1 つの定数にし、設定 `[session] role_env` は除く](./config.md#役割を読む環境変数の名前は-1-つの定数にし設定-session-role_env-は除く)）が空（空白だけも空）。
    - 動いている clone が、Worker の clone、または Worker の clone を隣に持つ Organizer の clone。clone の判定は `harness tasks` と同じ（`clone_place`。隣のディレクトリから決める）。リポジトリの外のセッションと、clone を 1 つだけ使うリポジトリ（役割を渡す相手が居ない。ハーネスを入れて 1 人で使うリポジトリで毎回言うと、読み飛ばす習慣がつく）は対象にしない。
  - 文は、役割が無く役割文も渡っていないこと、`harness workers add`・`harness workers remove` のように役割で動く操作が使えないこと、直し方を言い、ユーザに伝えて了承を得てから打つよう書く。Organizer の clone では `harness restart --role organizer --resume --from-config`（会話を続け、commit した設定のフラグで起動し直す）、Worker の clone では、Organizer に `harness restart --worker <番号> --resume --from-config` を打ってもらうこと（番号は clone の場所から読む）。Worker が自分のペインに `--from-config` を打つことは止まる（[restart はフラグの誤ったペインを設定から組み直せる（--from-config）](./restart.md#restart-はフラグの誤ったペインを設定から組み直せる--from-config)）ので、Worker の文は Organizer に頼む形にする。会話が続くので、前の形にあった「会話は引き継がれない」は書かない。
  - 文に出す役割は、clone の場所から読む（Worker の clone なら worker、Worker の clone を隣に持つ Organizer の clone なら organizer）。文の中の提案に留め、判定には使わない。`harness tasks` は clone の並びで役割を決めるが、`AGENT_ROLE` は役割文が渡っているか（起動の形そのもの）を表す。並びから推した役割で `workers add` などの検査を緩めると、役割文の無いセッションが操作できてしまう。検査は緩めない。
  - 設定は `[advisory] role_notice`（既定 true。false なら言わない。`tmp_notice` と同じ並び）。
- 選ばなかったもの:
  - watch の SESSION の行の印: 役割の欄が `-` と出ていたのに読み手が居なかった。印を足しても、見るのは画面を見る人だけで、セッション自身には届かない。行ごとに clone の並びを毎秒読む費用も要る。後で足すなら別の決定にする。
  - doctor の項目: doctor は設定と配線を点検する道具で、動いているプロセスの起動の形は点検の範囲に無い。回さないと出ない。
- 届かない範囲: Codex（SessionStart の配線が無い）。tmux の外の端末のセッション。Worker の clone を隣に持たない Organizer の clone。直し方は、restart に設定からフラグを組み直す指定が入ったら、その形を指す。
- 確認（2026-11-13）: 判定表を、純粋な判定（`crates/agents-harness/src/hooks/session_role.rs`）と、hook の実物の入出力（`crates/agents-harness/tests/hook_advisory/session_role.rs`。Organizer の clone と、その remote から複製した隣の Worker の clone）で、落ちる例と落ちない例の対で持つ。役割が無いときは Worker の clone と Organizer の clone で言い、役割が在る・pane の外・clone が 1 つだけ・キーが false のときは言わない。空白だけの役割は無いと同じ。
- 出どころ: 2026-11-13。Organizer の pane が役割の無いまま数時間動いていて、誰も気付かなかった。ユーザの決定と Organizer の線引き（案は Issue に書いて実装する）、Worker の実装。

# 役割を持つセッションへの頭の知らせは圧縮の後と /clear の後にも出し直す

- 症状（実測）: `/clear` の後の新しい会話には、セッションの頭の知らせが届かなかった。配線の SessionStart は `startup|resume` と `compact` の 2 つの block で、`/clear` の後の開始はどちらにも当たらない。
  役割文は、応答の言語・メッセージの言語・作業の流れについて「このリポジトリの値は、セッションの頭の知らせが言う」と書くので、`/clear` の後のセッションは設定の値を知らない。
  - Claude Code 2.1.332 の Worker（`restart --worker 3 --closed` が送った `/clear`。会話の id が替わり、プロセスは同じ）に、道具なしで文脈だけから答えさせると、応答の言語の文・メッセージの言語の文・作業の流れの文は、3 つとも無いと答え、
    応答の言語は `AGENTS.md` と役割文が日本語であることからの推測で日本語、作業の流れは言われた値が無いと答えた（2026-11-26）。
  - 隔離した環境（`docs/host-measurement.md` の手順。Claude Code 2.1.332、`--model haiku`、clone は `[language] repository = "ja"`・`worker_reply = "en"`、入力を記録して `hook session-start`（役割は worker）を起動する包みだけを配線）で測った。
    `startup|resume` と `compact` の block だけのとき、`/clear` の後に SessionStart の入力は記録されず、「session-start note の応答の言語の文を引くか、無いと答えよ」に、`None.` と答えた。
    `clear` の block を足すと、`/clear` の後に入力が記録され、`source` は `clear`（会話の id は新しい値）。`clear` の block を足した後の会話は、応答の言語の文（`ユーザへの応答（…）は、英語（en）で書く（設定 [language] worker_reply）。`）を引いて答えた。
  - 動いているセッションの設定を書き換えて `clear` の block を足しても、そのセッションの次の `/clear` では、入力は記録されなかった。Claude を起動し直すと記録された。
    配線の変更は、プロセスを起動し直したセッションから効く。
- 決定: `/clear` の後（`source` が `clear`）は、圧縮の後（`compact`）と同じ形にする。配線に `clear` の別の block を足し、`session-start` だけを回す。`session-start` は、`source` が `compact` か `clear` のとき、作業用のファイルの文と、
  役割を持つセッションへの文（メッセージの言語・ユーザへの応答の言語・作業の流れ）だけを出す。配線は、配る `src/agents_harness/wiring/claude-settings.json` とこのリポジトリの `.claude/settings.json` の両方。
    クラウドのセッションの `clear` では、開始時の `[node] install` の環境の書き戻しと、その知らせも行う（→
    [クラウドの /clear の後はセッションの開始で [node] install が書いた環境を戻す](#クラウドの-clear-の後はセッションの開始で-node-install-が書いた環境を戻す)）。
  - 出し直さないもの: 他のセッションの数・作業ツリーの汚れ・restart の名乗り・固定したバージョンの知らせ・tmux のサーバの知らせ・役割の無い pane の知らせ・会話の記録の回収と削除。`/clear` は同じプロセスの新しい会話なので、
    これらはプロセスが始まった時点の事実のままで、汚れは、ほとんどそのセッション自身の作業になる。担当の知らせは、`harness tasks brief` で読み直せる。
  - 動いているセッションに効く時点: 派生リポジトリには `harness sync` が `clear` の block を 1 回足す（2 回目は足し直さない）。足した後も、動いているセッションは、起動し直すまで `/clear` の後に知らせを受けない。
  - Codex: SessionStart の配線が無く、`/clear` に限らず、セッションの頭の知らせが届かない。`/new` の後も同じなので、`/clear` で新しく生じる欠けは無い。Codex は、役割文と、共通指示から辿る文書（multi-agent.md の「メッセージの流れ」・agent-rules.md）で、
    既定の値（メッセージの言語は英語）を読む。設定の値を既定と違う値にしたリポジトリの Codex に、その値を機械で伝える道は無い。この Issue では扱わない。
- 理由と却下した案: `clear` を `compact` の matcher に足す案（`compact|clear`）は、すでに `compact` の block を持つ派生リポジトリで、`sync` が matcher ごとに block を合流するので、新しい matcher の block が古い `compact` の block の隣に足され、
  圧縮の後に同じ知らせが 2 回出る。別の block なら、足りない block が 1 回足されるだけで済む。`startup|resume` の block に `clear` を足す案は、同じ block の `session-start-tools` と `session-start-remote` が `/clear` のたびに回る
  （圧縮の後に足さなかった理由と同じ）。`clear` の後に開始と同じ全部の知らせを出す案は、汚れの文が嘘になる。役割を持つセッションの知らせを `UserPromptSubmit` で毎回言う案は、毎ターンの文脈に入るので採らない。
- 確認: 判定表（`crates/agents-harness/tests/hook_advisory/session_start.rs`）は、`clear` の入力で、作業用のファイルの文と役割の文が出る例と、開始の事実（汚れた作業ツリー・ほかのセッションの数）が出ない例、`tmp/` の無いリポジトリと `tmp_notice` が false のときは何も言わない例を、`compact` と対で持つ。
  配線の検査は、2 つの配線のファイルに `clear` の block が 1 つで、`session-start` だけを回すこと。合流の検査（`crates/agents-harness/src/agents/sync/merge.rs`）は、`clear` の block が 1 回足され 2 回目は足し直さないこと。
- 出どころ: 2026-11-26。Organizer が v2.50.0 の公開の前に、`/clear` の後の Worker の答えで見つけた。測定と、`clear` を別の block にする判断は Worker。

# 動いている Claude のセッションは、書き換えた Stop と StopFailure の hook を起動し直さずに走らせる

- 症状（実測）: 配線に項目を足すバージョンアップが、動いているセッションに効くかを、StopFailure の項目を足すときに決める必要があった。Claude Code 2.1.337 で、セッションを動かしたまま、その `.claude/settings.json` に StopFailure の項目を足し、Stop の command を替えると、起動し直しも確認の問いも無く、次のターンの終わりに、足した hook と替えた command が走った（2026-12-07、Linux（WSL2）、HOME と tmux のサーバを分けた環境と、手元の代わりの API。書き換えから 6 秒後の入力で走った）。
- 決定: Stop と StopFailure の配線の変更は、動いているセッションにも効くものとして扱う。配線を書き換える作業は、書き換えた時点で自分のセッションと、同じ設定を読むセッションのふるまいが変わる。
- 理由と却下した案: 実測を記録する決定で、案を比べたものではない。SessionStart の `clear` の block は、2.1.332 で、動いているセッションに読み直されなかった（→ [役割を持つセッションへの頭の知らせは圧縮の後と /clear の後にも出し直す](#役割を持つセッションへの頭の知らせは圧縮の後と-clear-の後にも出し直す)）。hook の種類かバージョンかの、どちらの違いかは測っていない。ほかの hook の読み直しも測っていない。
- 出どころ: 2026-12-07。Organizer の依頼、Worker の実測。

# 操作を拒否する判定は guard だけに置き、整形器とチェックのツールは設定の argv で起動する

- 症状: 助言のフックと拒否するフックを同じ場所に置くと、助言の処理が作業を止める、拒否の判定が助言の側の都合（整形器が無い、依存が無い）で
  通る、の 2 つの失敗が起きる。
- 決定: 操作を拒否する判定を持つフックは PreToolUse の guard だけにする。整形器とチェックのツールは、設定に書いた argv を起動する形にし、設定が
  空なら何もしない。
- 理由と却下した案: 拒否する権限が 1 か所にあること自体に意味がある。却下した案: 助言のフックでも重大なら拒否する形。「重大かどうか」を助言の側が
  判断し始めると、どのフックが何を拒否しうるかが読めなくなる。整形器やチェックのツールをフックに直接書く形。言語とツールに依存し、テンプレートに
  ならない。
- 出どころ: 配布する文書の hooks.md から移した（2026-12-30）。

# クラウドの新しいコンテナで session-start が始められなかった分は session-start-tools が出す

- 症状（実測）: Claude Code on the web の新しいコンテナでは、SessionStart の hook は並行に起動し、`session-start` と
  `session-start-remote` は、`session-start-tools` が mise を入れる約 5.5 秒前に、起動できないという 1 行で終わった（2027-01-01、
  Claude Code 2.1.358）。インストールに成功しても、コンテナの最初のセッションには `session-start` の内容が出ない。
- 決定: クラウドのセッションでは、bootstrap が `hook session-start` と `hook session-start-remote` の開始時に git ディレクトリに
  印のファイルを置き、`harness` を起動する直前に消す。`session-start-tools` は、自分の開始時に `harness` を起動できなかった
  ときだけ、インストールの後に印を読んで消し、`session-start` の内容を自分の出力に加え、`[node] install` を hook の残り時間の
  中で実行する。印のパスは bootstrap だけが持ち、環境変数で `harness` に渡す。
- 理由と却下した案: 印は `harness` まで届かなかったフックの分だけが残る。cache されたコンテナに残った印は、開始時に
  `harness` を起動できる起動では読まないので、内容が 2 回出ない。`session-start` が印を消した後に timeout で打ち切られた
  場合は、その内容は出ない。却下した案: `session-start` がインストールを待つ（timeout は 15 秒で、ハーネスのリポジトリは
  ビルドに 1 分以上かかる）。`session-start-tools` が毎回 `session-start` の内容を出す（2 回出る）。mise が起動時に無かったかだけで
  `session-start-tools` が判断する（`session-start` が実際に届いたかは分からない）。`.git/` の下に固定で書く（linked
  worktree では `.git` がファイル）。
- 出どころ: 2027-01-01。案は Worker が出した。

# クラウドのセッションの開始で準備できなかった分はエージェントにも伝える

- 症状: クラウドの Worker のセッションは人が見ていないので、開始時の準備の失敗が、後のコマンドが失敗するまで分からない。
  派生リポジトリ（v3.3.0）の新しいコンテナで `[node] install` が 403 で止まったが、Worker が見たのは終了コード 0 で終わった hook
  だけだった（2027-01-02）。
- 測定（2027-01-02、このマシン、Claude Code 2.1.358、代わりの API（→
  [docs/host-measurement.md / 認証情報を渡さない方式](../host-measurement.md#認証情報を渡さない方式)）を使った `claude -p`。
  SessionStart の hook の出力が、モデルへのリクエストに含まれるかを調べた。クラウドのコンテナでは測っていない）:
  - 標準エラー出力だけを書いて終了コード 7 — 含まれない。
  - 標準出力に `additionalContext` の JSON を書いて終了コード 0・2・7 — どれも含まれる。`systemMessage` と標準エラー出力は含まれない。
  - JSON を書いた後に hook の timeout を過ぎて打ち切られる — 含まれない。
- 決定:
  - クラウドのセッション（`CLAUDE_CODE_REMOTE=true`）では、開始時に準備できなかった分を `additionalContext` にも入れる。入れるのは、
    何が失敗したかの行と、手動で実行するコマンド（あるとき）で、コマンドの出力は入れない。
  - `session-start-remote` は、`[node] install` が失敗したら JSON を出して終了コード 0 で終わる。`[node] install` は hook の
    timeout より短い時間で打ち切る。
- 理由と却下した案: 標準エラー出力はモデルに届かないので、コマンドの終了コードを hook の終了コードにするだけでは伝わらない。
  終了コード 0 にするのは、ほかの知らせの hook と同じく、結果を JSON だけで伝え、0 以外の終了コードをホストがどう扱うかに
  依らないためである。却下した案: コマンドの終了コードを保ったまま JSON を出す（上の測定では届くが、0 以外の終了コードの hook は
  ホストが失敗として扱い、終了コードはコマンドしだいで 2 にもなる）。知らせの文全部を文脈に入れる（成功の行と、フェーズの
  コマンドの出力が、毎回の文脈に入る）。クラウドでないセッションでも入れる（人が `systemMessage` を読む）。
- 出どころ: 2027-01-02。派生リポジトリの報告。


# クラウドの /clear の後はセッションの開始で [node] install が書いた環境を戻す

- 症状（実測）: クラウドのセッションで `/clear` の後、開始時の `[node] install` が `CLAUDE_ENV_FILE` に書いた行がエージェントのシェルに
  反映されず、終わらなかったという 1 行も出ない（派生リポジトリの実際のクラウドの Worker。v3.3.1、Claude Code 2.1.358、2027-01-03 の報告）。
  次の測定は 2027-01-03、このマシン（WSL2）、Claude Code 2.1.358、代わりの API（→
  [docs/host-measurement.md / 認証情報を渡さない方式](../host-measurement.md#認証情報を渡さない方式)。`--model haiku`。応答で Bash を
  呼ばせて、シェルの変数を読んだ）。SessionStart の matcher ごとに、受け取った値を記録して環境ファイルに追記する hook を配線した。
  - hook ごとに別の環境ファイル（`~/.claude/session-env/<会話の id>/sessionstart-hook-<n>.sh`）が渡される。エージェントのシェルに
    `CLAUDE_ENV_FILE` は設定されていない。
  - `/clear` — 会話の id が替わり、環境ファイルは空である。開始時の hook が書いた変数は、シェルに無い。`clear` の block の hook が
    書いた行は反映される。`/clear` の 1 秒後に送った入力は、20 秒かかる `clear` の hook の終わりを待って処理され、その hook が
    書いた変数が見えた。
  - `/compact` — 会話の id は同じで、変数は残る。`compact` の block の hook が追記した行は、プロセスを起動し直すまでシェルに反映されない。
  - `--resume` — 会話の id は同じで、残った環境ファイルを読み直す。hook には同じファイルが渡されるので、追記した行は前の行の後ろに増える。
  - `CLAUDE_CODE_REMOTE=true` を付けても、開始と `/clear` の結果は同じだった。実際のクラウドのコンテナでは測っていない。
- 決定:
  - `[node] install` のコマンドには、`CLAUDE_ENV_FILE` として専用のファイルを渡す。コマンドが終わったら、内容をフックの環境ファイルに
    追記し、結果（終わったか、終わらなかった理由）と一緒に worktree の git ディレクトリに記録する。記録は持ち主だけが読める
    （mode 0600）。中身はどの知らせにもログにも出さない。
  - 記録は、コマンドの実行の前に「終了していない」に置き換え、コマンドが無い開始では削除する。cache から復元したコンテナと、
    途中で打ち切られた開始で、前の開始の行を戻さないためである。`session-start-remote` と `session-start-tools` のどちらが実行しても
    同じである。
  - 失敗したコマンドが失敗の前に書いた行も、記録して戻す。開始時のシェルにも反映されているためである。
  - クラウドのセッションの `session-start` は、`source` が `clear` のとき、記録の行を新しい会話の環境ファイルに追記する。開始の時点で
    終わっていなかったとき、行を戻せないとき、コマンドがあるのに記録が無いときは、その 1 行と手動で実行するコマンドを、人と
    エージェントに伝える。コマンドは実行しない。クラウドでないセッションでは何もしない。配線は変えない。
  - `[[phase.session_start]]` の行が書いた環境は、クラウドでもこのマシンでも、`/clear` の後に戻さない。
  - `compact` と `resume` には何もしない。`compact` はシェルの変数が残り、`resume` は開始と同じ hook が回る。
- 理由と却下した案: `/clear` の直後に次の入力が届くので、そこで実行するものは短くなければならない。却下した案: `/clear` のたびに
  `[node] install` を実行し直す（`npm ci` のように先に `node_modules` を削除するコマンドを途中で打ち切ると、準備できていた状態が
  壊れる。`harness tasks assign` の送信の上限は 60 秒で、開始の hook の上限より短い）。`clear` の block に `session-start-remote` を
  足す（そこにはすでに `session-start` があり、戻す処理はファイルの読み書きだけである。足すと、派生リポジトリの設定の合流が要り、
  クラウドでないセッションの `/clear` でもプロセスが 1 つ増える）。フックの環境ファイル全体を写す（`resume` では前の行が、
  `session-start-tools` ではフェーズの行が混ざる）。実行の前後の差分を取る（「無ければ書く」形のコマンドは `resume` で何も書かず、
  記録が空になる）。前の会話の環境ファイルを写す（ホストの保存先の形に依る）。フェーズの行も
  記録して戻す（任意のコマンドで、書いた値が後の会話でも正しいかをハーネスは知らない。このマシンの clone には 2 つ以上の
  セッションがあることがあり、worktree に 1 つの記録では、別のセッションの環境を渡しうる。必要とするリポジトリの報告も無い。
  クラウドで残したい環境は `[node] install` に書く）。
- 確認: 判定表（`crates/agents-harness/tests/hook_advisory/install_record.rs`）が、成功・失敗・途中の打ち切り・記録が無い・戻せない・
  クラウドでない・`compact` を持つ。配線の検査は、`clear` の block が `session-start` だけを回すことを引き続き確認する。開発用の build の
  hook を配線した実物のホスト（上と同じ条件、`CLAUDE_CODE_REMOTE=true`）で、`/clear` と 2 回目の `/clear` の後に `[node] install` の
  変数が見え、コマンドは 1 回だけ実行され、フェーズの行の変数は見えなかった。失敗するコマンドでは、`/clear` の後の知らせがモデルへの
  リクエストに含まれた。
  - `/clear` の時間。準備が完了しているセッション（成功の記録を戻す）では、実物のホストから起動した `hook session-start` が 2 回の
    `/clear` とも 14 ミリ秒だった。失敗の記録を戻す場合は、同じ形で 35 ミリ秒だった。
  - 失敗の記録を戻す場合を `harness` だけで 30 回ずつ 2 度測ると、中央値は 31 と 60 ミリ秒、クラウドでない場合は 4 と 10 ミリ秒だった
    （32 スレッドで load average が約 46 のときの値で、ばらつきが大きい）。
  - どの値も `harness` を直接起動したもので、実際の配線が通る bootstrap の時間を含まない。
- 出どころ: 2027-01-03。派生リポジトリの報告。形は Worker が出し、Organizer が認めた。

# XDG_RUNTIME_DIR が無いときのセッションの数は、Claude の記録のソケットに接続して数える

- 症状（実測）: `hook session-start` は、ほかのセッションの数を `$XDG_RUNTIME_DIR/cc-socks/*.sock` に接続して数え、変数が無いと
  `/run/user/<uid>/cc-socks` を読んでいた。Claude Code 2.1.358 は、変数が無いと `$TMPDIR/cc-socks` にソケットを作るので、ほかのセッションが
  動いていても数が 0 になり、知らせが出なかった。変数を渡さない隔離した環境では、隔離したセッションでなく、ユーザのセッションを 5 個と数えた。
- 決定:
  - 変数がある場合は、今までどおりそのディレクトリのソケットに接続して数える。
  - 変数が無い（空の）場合は、Claude のホーム（`$CLAUDE_CONFIG_DIR`、無ければ `$HOME/.claude`）の `sessions/*.json` の `messagingSocketPath` に
    接続して数える。数えるのは、記録を書いたプロセスが今もその pid で動いている記録だけである（pid へのシグナル 0 と、`/proc` があれば
    `procStart`）。終了したセッションの記録は残り、その path に後から応答するものは、そのセッションではない。同じ path は 1 回だけ数える。
    `ps` は実行しない。開始の hook は速く終える必要があり、ソケットの応答がもう 1 つの証拠になる。
  - 変数が無い場合は、別のユーザと、別の `HOME` のセッションを数えない（記録が Claude のホームの下にあるため）。変数がある場合は、今までどおり、
    同じディレクトリを使う別の `HOME` のセッションも数える。
  - どちらでも、ソケットには接続して閉じるだけで、何も送らない。ディレクトリと記録が読めないときは、何も出さず、失敗にしない。
- 測定: 2027-01-03、Claude Code 2.1.358、Linux（WSL2）、
  [docs/host-measurement.md](../host-measurement.md#実物の-claude-と-codex-を測る) の認証を渡さない方式。開発用の build の
  `hook session-start` を SessionStart に配線し、隔離した Claude を 3 つ順に起動した。
  - SessionStart のフックが動く時点で、そのセッション自身の記録には `messagingSocketPath` があり、ソケットは応答した。このため、
    `CLAUDE_CODE_MESSAGING_SOCKET`（そのセッション自身のソケット）は読まない。
  - 変数を渡さないとき、知らせは 1 つ目で無し、2 つ目で 2 個、3 つ目で 3 個。同じ入力で起動した 3.1.0 は、どれもユーザのセッションの 5 個。
  - 変数を渡したとき、知らせは 3.1.0 と同じ（無し・2 個・3 個）。
  - macOS は測っていない（測るマシンが無い）。Claude Code 2.1.358 の Linux の実行ファイルには `/private/tmp/cc-socks` を含む path の
    パターンがあるが、macOS でソケットを作る場所と、記録に `messagingSocketPath` を書くかは確認していない。この決定はソケットの
    ディレクトリに依らず、記録の項目だけに依る。
- 理由と却下した案:
  - 記録の項目は文書の無い取り決めで、バージョンで変わりうる（送信に使う案を却下した理由 →
    [message.md / Claude と Codex のメッセージは harness が中継し、通知の 1 行だけをペインへ打つ](./message.md#claude-と-codex-のメッセージは-harness-が中継し通知の-1-行だけをペインへ打つ)）。ここでは接続するだけで、
    項目が無くなったときは知らせが 1 行出なくなるだけなので、使う。
  - `$TMPDIR/cc-socks` を組み立てる案: Claude が選ぶ場所は、`XDG_RUNTIME_DIR` と `TMPDIR` のほかの変数と OS でも変わり、`/tmp` の下は別の
    `HOME` のセッションと共有する。
  - `/run/user/<uid>/cc-socks` も合わせて読む案: 別の `HOME` のセッションを数える。
  - 変数がある場合も記録から数える案: 数が今までと変わる。変数を持たずに起動したセッションは、変数があるセッションの数に入らない。
- 出どころ: 2027-01-03。隔離した測定の Worker が提案し、Organizer が割り当てた。形は Worker が測って決めた。
