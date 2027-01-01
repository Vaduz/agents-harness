# restart・start・役割・セッション名の決定

セッションを再起動する入口 `harness restart`、Organizer と Worker を立ち上げる `harness start`、再起動したセッションが
自分の来歴を確認する記録、起動のフラグの既定に関する決定を置く。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、現在の形の説明は
[src/agents_harness/docs/sessions.md / セッションの起動と管理](../../src/agents_harness/docs/sessions.md#セッションの起動と管理)にある。

# restart は tmux に渡して自分を再起動し、フラグは動いている argv を使い回す

- 症状（実測）: ハーネスをバージョンアップするたびに、Organizer と Worker のセッションをユーザが手で再起動していた（入口と package が変わるため。agents-template の運用、2026-09-27）。ユーザは、各セッションが自分で打てる再起動の道具を求めた。agents-template の Organizer の実測（2026-09-27）は次のとおり。
  - auto mode の分類器が、セッションの中から `tmux display -p -t "$TMUX_PANE"` で自分のペインを調べる操作を「Tmux Self Drive」で止め、設定編集の skill の読み込みを「Self-Modification」で止めた。セッションを止める側は、この分類器とハーネスの PreToolUse の guard の 2 つある。
  - tmux サーバの環境の `AGENT_REPO_NAME`・`AGENT_REPO_ROOT`・`AGENT_ORGANIZER_FLAGS`・`AGENT_WORKER_FLAGS` が、別のリポジトリの値になっていた。同じサーバで、その別のリポジトリの起動係が 4 日前に走り、起動係が tmux サーバの環境に入れた値は、最後に起動したリポジトリのもので上書きされる。プロセスごとに信用できるのは `AGENT_ROLE`・`TMUX_PANE`・`CLAUDE_CODE_SESSION_ID` だけだった。
  - セッションの Bash の子として動く道具は、claude の終了と一緒に死ぬ。終了と再投入は、生き残る側へ渡す必要がある。
  - tmux 3.4 の実測: tmux へ渡した文字列は書式として展開され、フラグの値の `#S` がセッション名に置き換わった。
- 決定:
  - `restart --resume`（今の会話を続ける）か `restart --new`（役割文だけで新しく開始する）のどちらか 1 つを必ず付ける。`--check` はペイン・起動の行・tmux へ渡すコマンドを出すだけで、何もしない。
  - 終了と再投入は tmux サーバへ渡し、2 秒遅らせて行う（道具の結果を会話の記録に残すため）。tmux サーバはペインのシェルと claude を終わらせて新しい対話シェルを起動し、配置と同じ形の起動の行を打ち込む。役割文の `$(cat …)` は再起動する時点でそのシェルが評価するので、sync で届いた新しい役割文を拾う。tmux へ渡す文字列の `#` は `##` にする。
  - フラグは、動いている claude の argv（`/proc` の cmdline）を使い回す。設定の `[launch]` は読み直さない。tmux サーバの環境の `AGENT_REPO_*` も読まない。
  - 次のときは理由を出して止める: `TMUX_PANE` が無い・祖先に claude が無い・`AGENT_ROLE` が organizer か worker でない・役割文が無い・続ける会話の id が無い・`/proc` が無い。
  - 許可の規則（`permissions.allow` の `restart:*`）は、最初は sync の配線で届けず、リポジトリの持ち主が手で足す形にした。この決定は後に改められ、配線で届ける形になった（agents-harness の決定の記録 delivery「入口の下位コマンドを通す permissions.allow は配線で届ける」）。
  - 後に狭められた点: 「フラグは argv から使い回す」は、使い回すフラグが 1 つも無いペインでは [launch] から組む形になり（[手で起動したペインも restart で再起動できる](#手で起動した-agent_role-の無いペインも-restart-で再起動できる--role)）、Organizer が他のペインを `--new` か `--closed` で再起動するときも打った側の [launch] から組む形になった（[他のペインを再起動するときのフラグの組み方](#organizer-が他のペインを再起動するときは打った側の設定の-launch-からフラグを組む)）。自分のペインと `--resume` は、使い回すフラグが在る限り今も argv を使い回す。ただし `--from-config` を付けたときは、argv のフラグを捨てて `[launch]` から組む（[restart はフラグの誤ったペインを設定から組み直せる（--from-config）](#restart-はフラグの誤ったペインを設定から組み直せる--from-config)）。
- 理由と却下した案: restart を `permissions.allow` で確認なしに通すので、設定の `[launch]` を読み直す形だと、エージェントが自分の clone の設定に任意のフラグ（権限の確認を外すフラグなど）を書き、確認なしに自分を再起動できる。このため argv の使い回しにした。却下した案は次のとおり。
  - `[launch]` を読み直してフラグを組む形（上の穴があるため）。
  - tmux サーバの環境の `AGENT_REPO_*` からフラグを組む形（上の実測のとおり、別のリポジトリの値で上書きされているため）。
  - 起動の行をシェルへ直接渡す形（非対話のシェルはユーザの rc を読まず、PATH に claude が無いことがあるため）。
  - 許可の規則を sync の配線で届ける形（最初の決定では却下。sync はリストを和集合で混ぜるので、一度届けた許可を後のバージョンで取り下げられないため）。この却下は、後の決定で別の比較に置き換わった。
- 実測（自己試験、2026-09-27、Claude Code のバージョンは記録していない）: Worker のペインの中から `restart --resume` を単独の Bash の呼び出しとして打つと、分類器にも権限の確認にも止められず、約 2 秒後に claude の pid が替わった。会話は同じセッション id で続き、役割文は再起動する時点のものを読み直していた。通したのが許可の規則か、セッションの権限の形か（分類器の判断を含む）は、この試験からは区別できていない。agents-template でも、派生側の `.claude/settings.json` の `permissions.allow` に足した規則で、Organizer と Worker 3 本が確認なしに再起動した（2026-09-27）。
- 出どころ: 2026-09-27。ユーザの依頼と決定、Organizer の判断（フラグの出どころと許可の規則）、Worker の実装。許可の規則を配線で届ける形への変更は、ユーザの決定（2026-09-28）。

# 再起動したセッションは tmux のペインの記録で名乗る

- 症状（実測）: 入口の `restart --resume` で再起動した Worker が、自分が restart を打ったことを会話の記録から辿れず、誰がどの手段で再起動したかを判別できなかった。agents-template の Organizer の実測（2026-09-27、ハーネスのバージョンを 2 回バージョンアップしたとき）では、Worker 3 本とも、会話の記録が `restart --resume --check` の出力か Organizer への予告で終わっていて、restart を打った記録が無かった。うち 2 本は「自分では打っていない」と解釈した。Organizer のセッション（2 回）では、道具の出力まで記録に残っていた。後の訂正の実測（2026-09-28）で、Worker 側が `--check` から再起動までの間隔は 3〜9 秒で、自分の restart の呼び出しと結果がプロセスの終了で記録から落ちたと見るのが妥当と訂正した。
- 決定:
  - 再起動したことを、そのペインの tmux のユーザのオプション `@agents-harness-restart` に 1 行の JSON で記録する。中身はモード・打った時刻・遅らせた秒数・前のセッション id・前の claude の pid・置き場・役割。
  - 書く時点は、tmux へ渡す遅らせた列の先頭（`respawn-pane` の直前）。`--check` と、tmux が受け付けなかったときは書かない。
  - 再起動した側が読む経路は 2 つ。SessionStart の知らせは、名乗れるときだけ 1 行を足す。`restart --status` は同じ判定をいつでも出し、名乗れれば 0、名乗れなければ理由を出して 1 で終わる。SessionStart の知らせが無い Codex のセッションでは、`--status` が唯一の経路になる。
  - 名乗る条件は、そのペインの claude が記録の打った時刻の近くから一定のウィンドウの間に起きていて、`--resume` なら会話の id が記録の前のセッション id と同じこと。ウィンドウの比べ方は後に直した（[restart の名乗りは時計の誤差を見込んだウィンドウで比べる](#restart-の名乗りは時計の誤差を見込んだウィンドウで比べる)）。
  - SessionStart の知らせは止めない側の hook の中で作る。tmux のペインの外では tmux を呼ばず、呼ぶのは、サーバとペインを確認する問い合わせと、記録を読む問い合わせだけにする（→ [restart は TMUX のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する](#restart-は-tmux-のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する)）。読めない・壊れている・名乗れないときは何も出さず、hook の終了コードを変えない。
  - 記録に欠ける欄や型の違う値は読まない。誰が打ったかの欄（`by_pane`・`by_role`・`by_session`）は、後に Organizer が他のペインを再起動する形で足した（[停止した Worker のペインは Organizer が restart で再起動する](#停止した-worker-のペインは-organizer-が-restart-で再起動する)）。
  - 記録は読んでも消さず、次の restart で上書きする。
- 理由と却下した案: 記録は自分のペインの分だけを相手にし、マシン全体に効く場所と作業領域（tmp/）には置かない、と条件を付けた。ペインの tmux のオプションは、ファイルを書かず、ペインか tmux サーバが消えれば一緒に消える。tmux 3.4 で、ペインを再起動した後も同じペインに残ることを確認した。却下した案は、ファイルに記録する形（上の条件に当たるため）。
- 出どころ: 2026-09-27、ユーザと Organizer の承認した案（4 つの条件つき）に基づく Worker の実装。後の訂正の実測は agents-template の Worker（2026-09-28）。

# Codex のペインは codex update を挟んで起動する

- 症状（実測）: ハーネスは Codex のペインを起動できなかった。起動係・配置・入口の restart はいずれも claude だけを起動する作りで、配置の注記に「ペインごとに別のエージェントを起動してよい」とあっても、Codex を起動する行はどこにも無かった。codex-cli 0.157.1 の実測（2026-09-27、tmux 3.4）は次のとおり。
  - `codex update` は在る。stdin を `/dev/null` にして打つと終了コード 0 で、対話の確認は出なかった。中で install.sh を取得して走らせ、最新の 0.157.1 を入れ直した。
  - 対話の `codex` のフラグに `--append-system-prompt` に当たるものは無い。`-c developer_instructions=…` で役割文を渡すと、道具を使う前に役割を聞いたところ「Worker で、解決できない質問は Organizer に送る」と答えた。
  - ペインの `TMUX_PANE`・`TMUX`・`AGENT_ROLE` は、daemon を使う既定の形と `--no-daemon` の形、sandbox の read-only と外（`danger-full-access`）のどの組でも、道具のコマンドに渡った。動いていた daemon のプロセスの環境には `TMUX_PANE` と `AGENT_ROLE` が無かったが、それでも渡る。会話の id は `CODEX_THREAD_ID` で渡る（`CODEX_SESSION_ID` も同じ値）。
  - sandbox の read-only の中ではプロセスの名前空間が分かれ、祖先は `sh` だけで、tmux のソケットは「Operation not permitted」で届かなかった。sandbox の外では、祖先は sh・ペインの codex・ペインのシェル・tmux サーバの順で、tmux に届いた。
  - Codex の hook は、clone ごとにユーザが信頼を与えるまで動かない（以前の実測）。この実測では、信頼した clone で `--no-daemon -s read-only` の Worker のペインに `git add -A` を頼むと、guard の PreToolUse が止めた。
  - sandbox の workspace-write では、`.codex` から `.agents` への symlink が原因で bubblewrap のエラーになり、コマンドが起きなかった（この決定の範囲の外として別に扱った）。
  - tmux の default-command を書かないと、tmux は default-shell を login shell で起動する。そのシェルが`~/.profile` を読んで PATH の先頭に本物の codex の置き場を足した。模擬の codex を PATH に置いただけの判定表では、本物の `codex update` が走る（2026-09-27 に実際に 2 回目が走った）。
  - 上の実測は、agents-harness の clone を使い捨ての tmux サーバで起動した codex で取った。
- 決定:
  - 配置のペインの書き方は `codex update && AGENT_ROLE=worker codex ${AGENT_CODEX_WORKER_FLAGS} -c developer_instructions="$(cat <役割文>)"`。シェルの前置きは 1 つのコマンドにだけ効くので、`AGENT_ROLE` は `codex update` ではなく 2 つ目の `codex` の前に置く。既定のペインは claude のままにし、Codex のペインの書き方は配置の注記に足した。
  - フラグは `[launch]` の `codex_organizer_flags`・`codex_worker_flags` に持つ。claude のフラグと混ぜず、既定は空。起動係はこれを `AGENT_CODEX_*_FLAGS` として配置へ渡し、`--check` に並べる。役割文を持たない clone を止める判定は、配置が役割文のパスを名指していれば Codex のペインにも効く。
  - 役割文は `-c developer_instructions="$(cat …)"` で渡す。Codex を許すのは Worker だけで、Codex の Worker には SendMessage の指示も報告も届かない（文書に書き、コードでは止めない）。
  - restart は、ペインのシェルの子孫のうち最初に在る claude か codex を、そのペインのエージェントとする。codex の共有 daemon も同じ名前を名乗るので、見つけた codex が daemon なら、そのペインのシェルの下で daemon に繋ぐ端末の codex に読み替え（→ [Codex の再起動は会話の lock が放れるのを待つ](#codex-の再起動は会話の-lock-が放れるのを待つ)）、読み替えられなければ、また、見つけた codex がペインのシェルの子孫でなければ止める。フラグは codex の argv から使い回し、役割文・resume の選び方・位置引数を外す。起動の行は `codex update && AGENT_ROLE=<役割> codex <フラグ> -c developer_instructions="$(cat …)"` で、続けるときは後ろに `resume <会話の id>` を付け、その前に会話の lock を待つ行を挟む。再起動したことの記録も同じく書く。
  - Codex の sandbox の中から打たれたら、sandbox の外で打つよう理由を出して止める。
  - Codex には SessionStart の知らせが無いので、再起動したかは `restart --status` で確認する。
- 理由と却下した案: 役割文の渡し方は実測して選ぶ決めだったので、フラグとして渡せる `-c developer_instructions` を採った。役割文は `# ` で始まり、TOML では注釈なので、`-c` の値は TOML として読めず、生の文字列として渡る。却下した案: 位置引数 `[PROMPT]`（ユーザの発言として送られ、resume のたびに増える）。AGENTS.md に任せる形（役割で分けられない）。`--no-daemon`（共有の app-server daemon を使わないフラグ）を足す案（daemon を使う形でも使わない形でも、ペインの `TMUX_PANE`・`TMUX`・`AGENT_ROLE` は道具のコマンドに渡るので、足さない）。`codex update` を先頭に挟むのは、ユーザの決定。判定表は、ネットワークに出てユーザのマシンの codex を書き換える `codex update` の実物を呼ばず、模擬のコマンドで形だけを見る。HOME・PATH・tmux のサーバ・default-shell を隔離した形で回す。
- 未確認: `resume` した会話に `-c developer_instructions` が効くかは確認していない（`resume` の前のフラグを受け付けることまでは確認した）。
- 出どころ: 2026-09-27。ユーザの決定（Codex のペインを起動できるようにする・`codex update` を先頭に挟む）、Organizer の承認した案、Worker の実装と実測。
- 追記（2026-12-30）: `harness message` により、指示と報告は Codex の Worker にも届く。Codex は Worker のペインだけにする規則は、Organizer の役割プロンプトが `ListAgents` を使い、Codex が `ListAgents` を持たないので、そのまま残す。出どころ: Worker の質問と Organizer の決定。

# 停止した Worker のペインは Organizer が restart で再起動する

- 症状（実測）: restart は自分のペインだけを再起動する。Worker のセッションが guard に Bash を止められている（環境が無く、固定したバージョンを起動できない clone では入口の fallback が `install` 以外を止める）か、auto mode の分類器に止められると、その Worker は自分では restart を打てず、ユーザが手で再起動していた。agents-template の Worker 1 本が、ハーネスのバージョンを 3 回バージョンアップするあいだ（2026-09-27〜28）再起動待ちのままになった。停止した経緯は、入口の `install` を絶対パスの単独形で打って分類器に拒否され、以後はバージョンの不一致で guard がすべての Bash を止めたこと。ほかの Worker は相対パスの単独形で通っており、因果は不明。原因はハーネスの guard ではなく分類器と見られた。
  - Organizer が手で行った手順（tmux 3.4、2026-09-28）: `tmux list-panes -a` でペインと cwd を引き、そのペインの claude の `/proc/<pid>/environ`（`AGENT_ROLE`・`TMUX_PANE`）と `cmdline`（使い回すフラグ）を読み、セッション id は `~/.claude/projects` の下の会話の記録の名前から引いた。`tmux respawn-pane -k` の後、起動係と同じ形の行に `--resume <id>` を付けて `send-keys -l` で打ち込んだ。新しい claude が同じペインで起き、会話が続いた。
- 決定:
  - restart に `--pane <ペイン id>` か `--worker <番号>` のどちらか 1 つを足す。打つのは Organizer のセッションだけ。`--worker N` は、打った側と同じ tmux セッションのペインのうち、起動係の配置と同じ clone（`<リポジトリ名>N`）の下を cwd にしているエージェントのペインを 1 つ選ぶ。自分のペインを指したときは、今までどおり自分を再起動する。
  - 相手のエージェントは、ペインのシェルの子孫のうちいちばん浅い claude か codex から引く（tmux サーバの環境は読まない）。役割と `TMUX_PANE` はそのプロセスの `/proc/<pid>/environ`、フラグは cmdline、置き場は cwd の git のルート、役割文は対象の置き場を根に解く。
  - claude の Worker のプロセスの環境には `CLAUDE_CODE_SESSION_ID` が無い（claude が子のプロセスにだけ渡す）。claude の会話の id は `~/.claude/sessions/<pid>.json` の `sessionId` から引く。読むのは `harness sessions` と同じ読み手で、そのセッションが生きている（pid に signal できる・同じファイルの `procStart` が `/proc/<pid>/stat` の起動時刻の tick と同じ・`ps` のコマンドが claude）うえに、`tmux` の欄（`<セッション名>:<window id>.<pane id>`）が対象のペインと同じときだけ使う。引けなければ `--resume` を止め、`--new` を案内する。codex の Worker のペインの会話の id（thread の id）は、環境の変数には子にだけ渡るものしか無いので、相手のプロセスか、その下のプロセスが開いている rollout の 1 行目の `session_meta` から、同じ読み手で引く。rollout の `cwd` が相手のプロセスの cwd と同じ thread がちょうど 1 つのときだけ使い、引けなければ `--resume` を止める（当初は `--new` でだけ再起動する形だったが、読み手を 1 つにしたときに `--resume` も通した）。実物（codex-cli 0.162.1、tmux 3.4、2026-10-16）では、rollout を開くのは端末のプロセスでなく、`CODEX_HOME` ごとに共有される `codex app-server` の daemon だった。そこで thread は、端末の unix socket の相手の daemon（`ss` が無ければ端末の下の daemon）から、rollout の `cwd` が端末の cwd と同じもので、ほかの端末が話しているかもしれないものが無いときだけ引く（→ [Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](./architecture.md#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ)）。同じ cwd の端末が複数あって決まらないときは、`--resume` を止めて `--new` を案内する。再起動した後の 2 回目の `--resume` も、同じ読み方で通る。
  - 次のときは `--check` でも理由を出して止める: 打った側が organizer でない・対象のペインが無いか別の tmux セッションに在る・エージェントが 1 つに決まらない・対象の役割が worker でない（Organizer のペインを含む）・`TMUX_PANE` が対象と違う・同じリポジトリの clone でない（git の最初の commit で見分ける）・対象の置き場に役割文が無い・`--resume` で会話の id を引けない。
  - 打った側は終わらないので、遅らせずに（0 秒で）再起動する。記録に誰が打ったか（`by_pane`・`by_role`・`by_session`）を足し、再起動した Worker の `--status` と SessionStart の知らせは「organizer のペインから再起動された」と出す。`by_*` は無くてもよい欄にし、足す前の記録も読める。
  - 後の変更: `--worker` は対象に `AGENT_ROLE` が無くても再起動できるようになり、`--new` と `--closed` のフラグは打った側の `[launch]` から組む形になった（[手で起動したペインも restart で再起動できる](#手で起動した-agent_role-の無いペインも-restart-で再起動できる--role)、[他のペインを再起動するときのフラグの組み方](#organizer-が他のペインを再起動するときは打った側の設定の-launch-からフラグを組む)）。
  - 打ち込む起動の行の `$(cat …)` は、対象のペインのシェルが、対象の置き場を cwd として評価する。打った側のサーバと、打った側のエージェントがペインの中に居ることは、対象を探す前に打った側のペインで確認する。
- 理由と却下した案: ユーザの決定（2026-09-28）は、停止した Worker のペインは Organizer が再起動し、Worker 自身に許可や設定を足させない、というもの。再発の防止は、入口の下位コマンドを通す許可の規則を配線で届ける決定とあわせて行った。却下した案は、Worker に許可や設定を足させる形と、tmux サーバの環境から相手のフラグを引く形（上の restart の決定のとおり、環境が別のリポジトリの値で上書きされるため）。
- 実測: Claude Code 2.1.283（2026-09-28）で、Organizer のペインから `restart --pane <Worker のペイン> --resume --check` と `restart --worker 2 --resume --check` を打つと、分類器にも許可の規則にも止められず、対象のペイン・起動の行・tmux の列を出して終了コード 0 になった。agents-template でも、分類器に pull を止められた Worker を Organizer のペインから `restart --worker 2 --resume` で再起動できた（2026-09-28）。ただし再起動だけでは、Worker 自身の判断（分類器の拒否文に従い、同じ操作を打ち直さない）で止まった操作は解けない。再起動した Worker は pull を打ち直さず、ユーザがペインで直接指示した。
- 追補（バージョンアップのたびに再起動する理由）: package と役割文が変わるため。
- 出どころ: 2026-09-28。ユーザの決定、Organizer の承認した案と補足、Worker の実装。

# restart の名乗りは時計の誤差を見込んだウィンドウで比べる

- 症状（実測）:
  - 整数秒の切り捨て（2026-09-28、このマシン）: 再起動したエージェントの起きた時刻を、`/proc/<pid>/stat` の起動時刻と `/proc/stat` の `btime`（整数秒に切り捨てられる）から求めていたため、起きた時刻が最大 1 秒早く出た。新しく起動したプロセスの起きた時刻は、起動する直前の時刻より 0.092〜0.101 秒早く出た（`btime` 1789389841 に対し、今の時刻から `/proc/uptime` を引いた値は 1789389841.098）。Organizer から Worker を 0 秒で再起動する形を使い捨ての tmux サーバで 40 回続けて測ると、「起きた時刻 − 打った時刻」は最小 −0.080 秒・中央値 0.470 秒・最大 0.910 秒で、5 回が負になり、そのとき名乗れなかった。判定表は単独で回すと 10 回中 2 回落ちた。自分のペインの再起動（2 秒遅らせる）は、起きる時刻が打った時刻より 2 秒以上後なので影響を受けない。
  - 壁時計への換算のずれ（2026-09-28、Linux 6.6.87.2-microsoft-standard-WSL2）: 再起動したセッションで時間が経ってから `restart --status` を打つと名乗れなかった（直後の SessionStart の知らせは名乗っていた）。starttime から壁時計へ換算した起動時刻が、実際の起動より数分から数十分早く出る。2 日前に起きた claude で 1 時間 26 分（実際の起動は、`~/.claude/sessions/<pid>.json` の `startedAt` と `/proc/<pid>` の mtime で測った）、同じ日の別のプロセスで 5 分 15 秒・8 分 24 秒・1089 秒で、幅はプロセスごとに違い、時間とともに広がった。starttime 自体は起動した直後の CLOCK_BOOTTIME と 10 ms の刻みの中で一致しており、ずれるのは換算の側。
  - ずれの実測の内訳: 1 時間 26 分は agents-harness の Worker、5 分 15 秒と 8 分 24 秒は別の派生リポジトリの Organizer、1089 秒は agents-harness の Organizer の実測で、いずれも同じマシン（後の 3 つは同じ日の再起動したプロセス）。
- 決定:
  - 起動時刻は、マシンが起動した時刻を「今の時刻 − `/proc/uptime`」で小数まで求める。名乗るウィンドウの下の端に 0.5 秒の余裕を持たせる（`/proc` の刻みが 10 ms の分）。直した後のずれは −0.009〜+0.001 秒で、同じ 40 回の測定では「起きた時刻 − 打った時刻」が最小 0.035 秒・中央値 0.501 秒・最大 1.007 秒となり、40 回とも名乗った。
  - 記録に、打った時点の CLOCK_BOOTTIME の秒（`requested_boot`。無くてもよい欄）を足す。自分の再起動と他のペインの再起動の両方で書く。`requested_boot` が在れば、エージェントの starttime を壁時計に換算せずに、起動からの時計どうしで同じウィンドウ（0.5 秒前から「遅らせた秒数＋60 秒」後まで）で比べる。打った時点と起きた時点で値が固まるので、後から `--status` を打っても判定は変わらない。表示する「打った時刻」は壁時計のままにする。
  - マシンを再起動した後に残った記録は、起動からの時計が小さくなるのでウィンドウの外として名乗らない。`requested_boot` を持たない古い記録は、当初は壁時計どうしで比べる形で残した。後に、古いバージョンの互換を消す決定で、この欄を持たない記録は読まない形になった（→ [restart の記録は起動からの時計が無ければ壊れた記録として読まない](#restart-の記録は起動からの時計が無ければ壊れた記録として読まない)）。
  - 判定の意味（古い記録の後に手で再起動したペインで、誤って名乗らない）は変えない。
- 理由と却下した案: ウィンドウの下の端を広げすぎると、古い記録の後に手で起動したペインが名乗ってしまうので、刻みの分の 0.5 秒にとどめた（5 秒に広げる形は、判定表の変異で落ちる）。壁時計への換算に代わる手がかりとして、次を却下した。
  - `/proc/<pid>` の mtime（procfs がその pid の inode を作った時刻で、起動時刻ではない。実測で起動の 0.45 秒後で、inode が捨てられて作り直されると後にずれる）。
  - 記録の前のセッション id と argv の `--resume <id>` の一致（`--new` には会話の id が無く、同じ id で手で再起動したペインも名乗ってしまう）。
  - 記録の pid と今の pid が違うこと（どの再起動でも違うので、手での再起動と見分けられない）。
  - `~/.claude/sessions` の `startedAt`（claude にしか無く、codex には無い。Claude Code の内部の形）。
  - 起動する行に目印の環境変数を付ける形（ペインのシェルの履歴から同じ行を手で打ち直すと、同じ目印で起きて誤って名乗る）。
- 確認（実物、2026-09-28、直したバージョン）: Organizer のペインから Worker を再起動した約 15 分後の `restart --status` が名乗った。agents-template の Worker 4 本（約 55 分後）と別の派生リポジトリの Organizer（約 2 時間 13 分後）でも名乗った。換算で比べていたバージョンでは、5〜18 分で名乗れなくなっていた条件。
- 出どころ: 2026-09-28。Worker の実測と実装、Organizer の承認した案（補足 2 点つき）と検収。ずれの実測は別の派生リポジトリの Organizer と agents-harness の Organizer。
- 後の変更: 文書と module の説明から、`requested_boot` を持たない記録のバージョンの言及を外した。ふるまいは変えていない（→ [restart の記録は起動からの時計が無ければ壊れた記録として読まない](#restart-の記録は起動からの時計が無ければ壊れた記録として読まない)）。

# restart の記録は起動からの時計が無ければ壊れた記録として読まない

- 症状（実測）: 2026-10-17（main 37c2a61）。`requested_boot`（打った時点の起動からの時計）を持たない記録を、読み込みはすでに壊れた記録として
  読まず（`parse_record` が None を返し、名乗らない）、決定の記録にもその形が書いてあった。一方、module の説明・判定表の行の説明・文書の説明には、その記録を
  「v0.2.7 までの restart が書いたもの」と書く文が残り、互換の分岐が残っているように読めた。
- 決定: ふるまいは変えない。`requested_boot` を持たない記録は、ほかの欄が欠ける記録と同じく壊れた記録として読まず、`--status` と SessionStart の知らせは
  名乗らない。module の説明・判定表のラベル・文書から、バージョンの言及だけを外す。判定表の「no clock since boot」の行は、欄が欠ける記録の例として残す。
- 理由と却下した案: 記録は clone のペインにだけ付く一時の値で、前の restart が書いた記録は次の restart で上書きされる。壊れた記録として知らせる形（却下）は、
  記録が無いときと同じく「名乗らない」が正しい場面で、ユーザに知らせる中身が無い。
- 出どころ: 2026-10-17。ユーザの判断（過去のバージョンは誰も使っていないので、互換の分岐も外す）。Worker が、既存の扱いが決定の記録と同じであることを確認して決めた。

# 手で起動した AGENT_ROLE の無いペインも restart で再起動できる（--role）

- 症状（実測）: ユーザが起動係の行を使わずに claude を手で起動したペインでは、claude のプロセスに `AGENT_ROLE` と `[launch]` のフラグが無く、restart が「`AGENT_ROLE` が organizer か worker でない」で止まった。Organizer から `restart --worker <番号>` で再起動しようとしても、対象の `AGENT_ROLE` が worker でないので止まった。agents-template の Organizer と Worker 1 本のペインがこの状態になり（2026-09-30）、Organizer が tmux の `respawn-pane` と `send-keys` で起動係と同じ行を直接打ち込んで再起動した。
- 決定:
  - フラグは今までどおり argv から使い回す。使い回すフラグが 1 つも無いときだけ、起動係と同じ `[launch]` の役割ごとのフラグ（claude は `organizer_flags`・`worker_flags`、codex は `codex_*_flags`）で組む。`${AGENT_REPO_NAME}` は Organizer の clone の名前で埋め、Worker が自分を再起動するときは、隣の clone から Organizer の clone を決めて導く（`worker_clone::readings`。→ [Worker の clone のディレクトリを決める規則は crate 直下に 1 本](./architecture.md#worker-の-clone-のディレクトリを決める規則は-crate-直下に-1-本)）。
  - `[launch]` から組むのは、打った側の clone の `.config/agent-harness.toml` が HEAD と同じときだけ（未追跡・無視も「違う」に数える）。commit していない変更があれば、`--check` でも理由を出して止める。残る形（設定を commit してから打つ）は、変えたフラグが履歴に残り、Organizer のレビューを通る。
  - `--worker N` は役割を worker に決め、対象に `AGENT_ROLE` が無くても再起動する。`--pane <id>` と自分のペインは `--role <organizer|worker>` か `AGENT_ROLE` で役割を決め、どちらも無いときと食い違うときは止める。ほかのペインを organizer として再起動することは止める。打った側が Organizer かどうかは、打った側の `AGENT_ROLE` だけで見る。
  - 記録の `role` は決めた役割で書く。出力にはフラグの出どころ（argv か `[launch]` か）を出す。
  - 手で claude を起動すると restart が使えなくなる旨と、手で起動するときは restart の `--check` が出す起動の行をそのまま打つこと（起動係と同じ形になり、以後の restart がそのまま使える）を、起動の形の文書と Organizer の役割文に 1 文ずつ書く。
- 理由と却下した案: restart が設定を読み直さない決定は、使い回すフラグが argv に在るときの決まりなので、argv にフラグが無いときだけ設定から組む形にした。却下した案は、常に `[launch]` から組む形（権限の確認を外すフラグを設定に書いて自分を再起動できる穴が空くため）と、常に argv だけを使い、フラグの無いペインは止める形（Organizer が tmux を直接打つ運用に戻るため）。
- 出どころ: 2026-09-30。agents-template の Organizer の報告と提案、Organizer の承認した案、Worker の実装。実物の手で起動したペインでの確認は、派生でその状態が次に出たときに行う取り決めで、実施していない。

# restart・start・tmp-owners の出力・記録・起動の行の形を固定する

- 症状（実測）: restart と start の出力の文面・終了コード・tmux に書く記録の形（キーと値）・tmux へ渡す列・起動の行は、再起動した側が記録を読む処理（SessionStart の知らせと
  `restart --status`）、Organizer の手順、文書が前提にする。skill に同梱した tmp-owners は、`/usr/bin/python3` で起動する道具だった。
- 決定:
  - restart と start の出力の文面・終了コード・tmux に書く記録の形・tmux へ渡す列・起動の行を、判定表で固定する。記録は 1 行の JSON で、区切りを詰め、ASCII に逃がさず、キーの並びを固定する
    （`requested_boot` は小数第 3 位に丸める）。
  - tmp-owners は下位コマンド `harness tmp-owners` にし、skill の文面もそれに直す（macOS は既定で python3 を持たないため）。
  - restart の起動からの時計（`requested_boot`）は、C の `clock_gettime` を呼んで CLOCK_BOOTTIME で読む。linux だけで、macOS の読み方は別の項目に残した。Rust の依存は足していない。
  - 判定表は、restart と start の対を Rust の統合テスト（tests/restart.rs・tests/start.rs）と crate の単体テストに、tmp-owners の対を tests/tmp_owners.rs に置く。tmux に依る対は、使い捨ての tmux サーバ（別のソケット）で回し、
    tmux が無いマシンでは「回していない」と出して通す。
  - 失敗の形: start の git clone の失敗と、restart が `[launch]` の値を区切れない閉じない引用符は、理由を出して 1 で終わる。argv と environ の UTF-8 でないバイトは置き換えて読む。
- 理由と却下した案: 公開の界面（出力の文面・終了コード・記録の形・起動するコマンド）を変えると、再起動した側が読む記録の互換が崩れる。変えたい点は書く前に Organizer へ送る取り決めにした。
  却下した案は、tmp-owners を python3 で起動する形のまま残す案（python3 が無い macOS で動かないため）。
- 確認: 2026-10-01、使い捨ての tmux サーバで、`restart --pane` が Worker の模擬のペインを再起動し、記録が書かれ、再起動したセッションの SessionStart が名乗ることを見た。
  壊して落ちることを確認した箇所は、単体・統合テストが落ちた 8 か所。
- 出どころ: 2026-10-01。Organizer の承認した案と確認の 3 点、Worker の実装。

# Worker のタスクが閉じたら、既定でペインを再起動する

- 症状（実測）: ユーザの要望は、Worker の会話を新しい割り当ての前に消す・残す・閾値で compact する・閾値で消す、の 4 つの形を選べるようにすること（既定は新規タスクの割り当て時に消す。検収で問題が出たときに差し戻して続けるので、タスクの終了時には消さない）。割り当ての前に会話を消すか残すかの判断は、役割文にも文書にも書いておらず、閾値で compact や clear を発行する仕組みも無かった。閾値を外から測れるかを調べた結果（Claude Code 2.1.289、2026-10-04。測ったのではなく、次の頁を 2026-10-04 に読んだ結果）は次のとおり。
  - 会話の記録（`~/.claude/projects` の下）の使用量を読む形: 公式文書が「記録の形は Claude Code の内部のものでバージョンごとに変わり、直接読むスクリプトはどのバージョンでも壊れうる」と書く（https://code.claude.com/docs/en/sessions.md）。
  - `~/.claude/sessions/<pid>.json`: Claude Code 2.1.283 の実測（2026-09-28）で記録されている欄は `sessionId`・`procStart`・`tmux`・`cwd`・`startedAt` で、使用量は無い。今のバージョンで欄が増えたかは確認していない。
  - status line の入力の `context_window.used_percentage`（https://code.claude.com/docs/en/statusline.md）: 渡るのはその Worker 自身の status line のコマンドだけで、hook の入力に含まれるとは書かれていない。外から読める唯一の道は、ハーネスの配線が `statusLine` にハーネスの下位コマンドを置き、そのコマンドが値をペインの tmux のオプションに書く形で、プロジェクトの `statusLine` がユーザの `statusLine` に優先するためユーザの status line を上書きする。hook の配線を変える作業でもあり、ユーザの判断が要る。
  - 外から測らずに compact を早める手段として、環境変数 `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE`（https://code.claude.com/docs/en/env-vars.md）と設定 `autoCompactWindow`（https://code.claude.com/docs/en/model-config.md）がある。
- 決定: ユーザの判断（2026-10-04）で範囲を狭め、context の使用率の取得（status line の配線）はやめた。閾値による compact・clear は採らず、タスクの終了時に既定で Worker のペインを再起動する形だけにした。
  - `harness restart --worker <番号> --closed [--check]`（`--pane <id>` でも指せる）を足す。Organizer は Issue を閉じる（検収が済む）たびに、担当していた Worker のペインに対してこれを打つ。設定がオンなら `--new` と同じ再起動を行い、オフなら「再起動しない」と出して 0 で終わる。Codex のペインも `--new` と同じく再起動する。
  - 設定は `[harness]` の `restart_worker_on_close`（真偽値）。既定値はコードが正本（`crates/agents-harness/src/config/defaults.rs`）。設定を読んで分岐するのは restart で、Organizer は設定によらず同じコマンドを打つ。
  - 読むのは打った側の clone の設定で、そのファイルが HEAD と同じときに限る。commit していない変更・TOML として読めない設定・型の合わない値は、既定値に倒さず `--check` でも止める。自分のペインを指したとき、対象を指さないとき、指したペインが無いときも止める（ペインが無いときは、設定がオフでも止める）。
  - 差し戻しは Issue を閉じる前に行うので、閉じるまでは Worker の会話に触らない。再起動すると Worker の名前（会話の id の先頭 8 桁を含む）が変わり、背景の作業も停止する。閉じた時点の Worker には進行中の作業が無く、次の割り当ては ListAgents で名前を確認してから送る。
  - ペインの在否は、tmux 3.4 の実測で `display-message -p -t %999` が対象のペインが無くても終了コード 0 で終わるため、返ってきたペイン id が指したものと同じときだけ在ると読む形に直した。この直しは `--resume` と `--new` で無いペインを指した場合にも効く。
  - 目的は、前のタスクの会話を次のタスクに持ち込まないことである。
- 理由と却下した案: 分岐を役割文に書くと、設定を読んで打つかどうかを Organizer が判断することになり、読み違え（オフなのに打つ・オンなのに打たない）を止める検査を作れない。設定を読む部分だけをコードに置く小さなモードにすると、役割文の手順は「閉じたら `--closed` を打つ」の 1 行になる。残るのは打ち忘れで、検査では止められないが、会話が残るだけで害は小さい。キーの置き場は、`[launch]`（推奨案。「`[launch]` は読み直さない」という 5 か所の文を「フラグは読み直さない」に狭める必要がある）ではなく `[harness]` にした（Organizer の判断。restart についての文に触れずに済む。複数エージェントの設定が 2 つの表に分かれる代償がある）。却下した案は次のとおり。
  - 使用量を測る `compact` と `clear-over`、閾値、status line の配線（ユーザの判断で範囲から外した）。
  - `compact` を環境変数で早める形と、`tmux send-keys` で `/compact` を送る形（後者は、ターンの途中や入力欄に文字が残っているときに、いつ走るかが分からず、判定表でも確認できない）。
  - Organizer の手順だけで持つ形（設定を足さない形。ユーザが形を選ぶ置き場が無くなり、分岐の読み違えも検査できない）。
  - Issue を閉じたことを見て知らせる hook（Issue と Worker の対応を hook が知らないので番号を出せず、範囲も広がる）。
- 後に改められた点: 設定は `restart_worker_on_close`（真偽値）から `worker_on_close`（`clear`・`restart`・`none`。既定は `clear`）に替わり、担当が終わった Worker には、建て直しでなく `/clear` を送る形が基本になった（[担当が終わった Worker のペインは /clear で会話を替え建て直しは遅れたバージョンのときに限る](#担当が終わった-worker-のペインは-clear-で会話を替え建て直しは遅れたバージョンのときに限る)）。既定は、その後さらに `auto`（遅れていれば建て直し、遅れていなければ `/clear`）に替わった（[担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る](#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る)）。前のキーは、新しいキーが書かれていないときだけ読む。`tmux send-keys` で会話を替える形を「いつ走るかが分からない」として却下した点は、実物の測定で、条件（idle・空の入力欄・保留なし）を見て送る形に置き換わった。
- 出どころ: 2026-10-04。ユーザの要望と、範囲を狭める判断。Organizer の整理と、置き場を `[harness]` にする判断。Worker の設計案と実装。実際に他のペインを再起動する確認は Organizer が行う取り決めで、検収の時点では `restart --worker 5 --closed --check` までを確認した。

# Worker の既定の effort は high にする

- 症状（実測）: Worker のペインに足す既定のフラグは `--model opus --effort xhigh …` だった。既定値を名指す箇所は 3 つで、コードの既定値・このリポジトリの設定の全行コメント（doctor の T09 が照合する）・同梱した seed の設定の雛形（台帳の hash が変わる）。
- 決定: Worker の既定のフラグの effort を `--effort xhigh` から `--effort high` に 1 段階下げる。3 か所を同じ値にし、seed を変えたので台帳を更新する。Organizer のフラグは変えない。動いているペインの再起動は動いている argv を使い回すので、この変更は次に `harness start` で起動するときから効く（この点は後の決定で変わった。[他のペインを再起動するときのフラグの組み方](#organizer-が他のペインを再起動するときは打った側の設定の-launch-からフラグを組む)）。後に、モデルと effort の既定はさらに変わった（[起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする](#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする)）。
- 理由と却下した案: ユーザの指示で値を変えた（「Worker のデフォルトの Opus effort を一段下げて」）。却下した案は、記録に残る議論が無い（ユーザの指示でそのまま決まった）。
- 出どころ: 2026-10-04。ユーザの指示。

# Organizer が他のペインを再起動するときは打った側の設定の [launch] からフラグを組む

- 症状（実測）: `[launch] worker_flags` の既定を `--effort high` に下げた後も、`restart --worker <番号> --closed` や `--new` で再起動した Worker が `--effort xhigh` のまま起きた。Organizer のマシンの実測（2026-10-05）で、Issue を閉じた後に `restart --worker 5 --closed` で再起動した Worker の argv が `claude --model opus --effort xhigh --remote-control …` で、ほかの Worker 3 本も xhigh だった。理由は、再起動するフラグが動いている argv の使い回しで、設定の `[launch]` を読み直さないため。設定の変更が効くのは、tmux のセッションごと再起動する `start` だけだった。ユーザは、タスクの完了ごとの再起動で設定の変更が効くことを期待していた。
- 決定:
  - Organizer が他のペインを指す `--worker` / `--pane` と、`--closed` または `--new` を組み合わせるとき、argv のフラグを捨てて、打った側（Organizer の clone）の commit した `[launch]` からフラグを組む。設定のファイルが HEAD と同じことを求める既存の検査はそのまま残し、違えば `--check` でも止める。読めない設定と型の合わない値も、既定値に倒さず止める。
  - `--resume`（どのペインでも）と、自分のペインへの `--new` は、今までどおり argv を使い回す。
  - `--check` と実行時の出力の「フラグ:」の行に、フラグの出どころと、置き換えて捨てた argv のフラグを並べる。
  - 設定から組むのはフラグだけで、会話の id・役割文・Remote Control の名前の由来など、フラグ以外の再起動のふるまいは変えない。
  - Codex のペインにも同じ規則を当てる（`codex_worker_flags` から組む）。既定が空なので、フラグを付けて動いている codex の Worker は、`--new` と `--closed` でそのフラグを失う（start と同じ形）。
  - 制約として受け入れる点: `organizer_flags` の変更は、`start` か手で起動したときにしか効かない（自分のペインへの `--new` では設定を読まない）。手で設定に無いフラグを付けて起動した Worker のペインは、Organizer の `--closed` と `--new` で設定のフラグに置き換わる。手で付けたフラグを保ちたいときは、`--resume` を使うか、設定に書く。この 2 点は `restart --help` と起動の形の文書に書く。
- 理由と却下した案: 最初の restart の決定は、エージェントが自分の設定にフラグを書いて確認なしに自分を再起動する形を止めるためのもの。Organizer が他のペインを再起動するときは、設定を読むのが Organizer の clone で、Worker は他の clone を書かず、打った側は `AGENT_ROLE` が organizer のペインに限るので、この守りには当たらない。「`--closed` は `--new` と同じ」という記述を保つため、Organizer の `--new` も設定を読む。却下した案は、自分のペインへの `--new` と `--resume` でも設定を読む形（最初の決定の守りに例外を広げることになるため）。
- 確認: 2026-10-05。判定表（使い捨ての tmux サーバ）に、設定が効く例（Organizer の `--new` と `--closed` で再起動したプロセスの argv が設定のフラグになる）と、使い回しを保つ例（`--resume` と、Worker が自分のペインに打つ `--new`）を対で置いた。変更を外した形で 2 本の判定表が落ちることを確認した。設定と違うフラグで動いているペインを実物で再起動する確認は、Worker 4 本を既に手で替えていたため行っていない。ユーザが見た症状は、この変更を含む Release が出て各 clone の固定したバージョンをバージョンアップするまで変わらない。
- 出どころ: 2026-10-05。ユーザの指摘（「Worker の Effort が high になってない」）、Organizer の設計の決定と検収、Worker の実装。
- 追記（2026-12-29。docs/package.md から移した却下した案と理由）:
  - 対象に `AGENT_ROLE` が無いペインだけ argv を使い回す案は、手で起動するときも `--check` の起動の行（`AGENT_ROLE` つき）を打つよう案内している
    ので見分けにならず、採らない。
  - 読めない設定と型の合わない値を既定値のフラグに倒さずに止めるのは、倒すと、設定の誤りに気づかないまま、意図しないフラグで Worker が
    起きるため。

# 起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする

- 症状（実測）: 起動のフラグの既定は、Organizer が `--model fable …`、Worker が `--model sonnet --effort high …` で、どちらも advisor を指定していなかった。advisor は、ユーザの settings の `advisorModel` が決める。ユーザの決定（2026-10-23）は、Organizer を Opus 5.5・effort xhigh・advisor Fable、Worker を Sonnet 5.5・effort high・advisor Opus にすること。Worker のモデルを Opus から Sonnet 5.5 に下げたのは 2026-10-05 のユーザの決定（Opus にしても成果が変わらないため）で、effort は Claude Code の既定より 1 段階上の high にしている。
  - `claude --help`（2.1.289、2026-10-05）の `--effort` は low・medium・high・xhigh・max。`--model` は別名（`fable`・`opus`・`sonnet`）かモデルの id を受け付ける。`--advisor <model>` は `--help` に出ないが、実行ファイルの中にあり、効く。
  - Claude Code の公式文書の model-config の頁（https://code.claude.com/docs/en/model-config、2026-10-05 に Organizer が読んだ）では、Sonnet 5.5 の effort の既定は medium。
  - Organizer の実測（claude 2.1.309、2026-10-23、空のディレクトリ。`CLAUDE_CODE_DISABLE_ADVISOR_TOOL` を環境から外した `claude -p "/advisor" <フラグ> --debug-file <ファイル>`）: `--model opus --effort xhigh --advisor fable` は `Advisor: Fable 5.1`、`--model sonnet --effort high --advisor opus` は `Advisor: Opus 5.5`。debug の記録は `[AdvisorTool] --advisor fable`・`--advisor opus`。`--advisor` を付けないと、どちらの組も `Advisor: Fable 5.1`（ユーザの settings から）。
  - Worker の実測（同じ条件）: 同じ 2 組の debug の記録の `model=` は、`--model opus` が `claude-opus-5-5`、`--model sonnet` が `claude-sonnet-5-5`。別名はこのバージョンで Opus 5.5 と Sonnet 5.5 に解決される。
- 決定: `[launch]` の既定を、`organizer_flags` は `--model opus --effort xhigh --advisor fable`、`worker_flags` は `--model sonnet --effort high --advisor opus` に変える（Remote Control のフラグは変えない）。モデルは別名で書く（先の決定の書き方を変えない）。advisor は `--advisor` で書き、ユーザの settings の `advisorModel` は変えない。既定値を名指す箇所（コードの既定値・このリポジトリの設定のコメント行・配る設定の雛形のコメント行の日本語版と英語版・seed の台帳・訳の対応表）を合わせる。`codex_organizer_flags` と `codex_worker_flags` は変えない。設定に `organizer_flags` か `worker_flags` を書いていない派生リポジトリは、届く既定が変わるので、次のバージョンの notes に 1 項書く。Organizer の既定は Fable でなくなったので、既定のままの Organizer は[次の決定](#fable-の-organizer-のペインは-advisor-を使わない)の対を足さない（`organizer_flags` に Fable を書いた clone には今までどおり効く）。
- 理由と却下した案: ユーザの判断で決めた組である。別名で書くのは、別名が CLI のバージョンごとの現行のモデルに解決され、id が古くならないため。却下した案は、記録に残る議論が無い（ユーザの指示でそのまま決まった）。モデルの id で固定する形は、Opus 5.5 と Sonnet 5.5 への解決を上の実測で確認したので、前例の別名から変える理由が無い。
- 確認: 2026-10-23、設定に `[launch]` を書いていない clone で、`start --check` の Organizer と Worker の行が新しい既定になることを確認した。`restart --worker <番号> --new --check` の起動の行は新しい Worker の既定で、フラグの出どころは `[launch]` の `worker_flags` だった。新しい既定のフラグのまま `claude -p "/advisor"` を回し、Organizer の組が `Advisor: Fable 5.1`、Worker の組が `Advisor: Opus 5.5` になることを確認した。
- 出どころ: 2026-10-23。ユーザの指示と決定、Organizer の実測と割り当て、Worker の実装。先の 2026-10-05 の決定（Worker のモデルを Sonnet 5.5 にし effort を high にする）はこの記録が引き継ぐ。

# Fable の Organizer のペインは advisor を使わない

- 症状（実測）: Organizer の起動のフラグの既定は `--model fable …` で（2026-10-23 に Opus に変わった。[起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする](#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする)）、既定のまま起動した Organizer は Fable の main と Fable の advisor の対になる。advisor の出どころはハーネスのフラグや設定ではなく、ユーザ設定（マシン全体の settings）の `advisorModel = "fable"`。ユーザの決定（2026-10-16）は、Organizer が Fable で動いているときは advisor に Fable を使わないこと。
  - claude 2.1.301、2026-10-16、このマシンの settings のまま、cwd は空のディレクトリ。`claude -p "/advisor" --model sonnet` と `--model fable` はどちらも `Advisor: Fable 5.1`。`CLAUDE_CODE_DISABLE_ADVISOR_TOOL=1` を付けると `/advisor isn't available in this environment.`。`--advisor off` は `Error: The model "off" cannot be used as an advisor.` で起動が止まる。
  - Claude Code の公式文書（https://code.claude.com/docs/en/advisor、2026-10-16 に Organizer が読んだ）の対応表では、main が Fable 5.1 のとき受け付ける advisor は Fable 5.1 だけ。したがって「Fable の Organizer に Fable の advisor を使わない」は「そのペインでは advisor を使わない」と同じ意味で、Opus や Sonnet に替える形は無い。`/advisor off` はユーザの settings の `advisorModel` を書き換える（マシン全体・全ペインに効く）。
  - フラグで止める形の実測（claude 2.1.301、2026-10-16、空のディレクトリ。道具が有効かは `--debug-file` の `[AdvisorTool]` の行で見た）:
    - `--settings '{"advisorModel":""}'`: `/advisor` は `Advisor: off` と出すが、debug の記録に `Server-side tool enabled with claude-fable-5-1 as the advisor model` が残り、道具は有効のまま。
    - `--settings '{"advisorModel":null}'`: 設定が読み込まれない（`Expected string, but received null`）。
    - `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'`: `/advisor` は使えないと答え、debug の記録に advisor の行が 1 つも無い（環境変数を直接付けたときと同じ）。ユーザの settings とプロジェクトの settings が持つ `env` の値は残る（`Bash` の子プロセスの環境で確認した）。
    - `--settings` を 2 つ渡すと、後のものが前のものを置き換える（前のファイルの `env` が消えた）。
- 決定: Organizer の claude のフラグが選ぶモデルが Fable（別名 `fable`、または `claude-fable-` で始まる id。複数あれば最後の `--model`）のとき、フラグの末尾に `--settings '{"env":{"CLAUDE_CODE_DISABLE_ADVISOR_TOOL":"1"}}'` を足す。足す場所は 2 つで、同じ関数（`crates/agents-harness/src/launch.rs` の `advisor_off_flags`）が決める。`harness start` は、`AGENT_ORGANIZER_FLAGS` として配置へ渡す値の末尾に足す。`harness restart` は、`flags_for` が返すフラグの末尾に足す（自分のペインの `--resume` と `--new`、手で起動したペインの `--role organizer`、dashboard の再起動のどれも）。足さないのは次のとき。モデルが Fable でない。フラグがすでに対を持つ（`--resume` で使い回した argv は、前の起動の対を持つので二重にしない）。フラグが別の `--settings` を持つ（上の実測のとおり 2 つ目は 1 つ目を消すので、ユーザ自身のファイルを守る。そのときはユーザがそのファイルの `env` に書く）。値が区切れない `organizer_flags`（`start` は元の値のまま渡す）。Worker の起動、Codex の起動、他のペインを再起動する `--new` と `--closed` は変えない。条件に使うのは、ハーネスが見られるフラグだけで、ユーザの settings の `model` は見ない。
- 理由と却下した案: フラグの置き場は `claude` の引数の位置にする。`harness start` は配置へ値を環境変数で渡すだけで、配置の行は `AGENT_ROLE=organizer claude ${AGENT_ORGANIZER_FLAGS} …`、`harness restart --resume` は argv のフラグを使い回し、環境変数は argv に出ない。`--settings` の `env` なら、再起動のたびに `--model` から導き直せ、argv に残るので `--resume` でも消えない。ハーネスが起動の行を組む側に置くので、派生リポジトリの tmuxp の seed（自動のバージョンアップでは変わらず、`harness template apply` でしか届かない）を変えずに、バージョンの固定をバージョンアップしたときに届く。却下した案:
  - 配置の行の前置きに環境変数を足す形（`AGENT_ROLE=organizer CLAUDE_CODE_DISABLE_ADVISOR_TOOL=1 claude …`）: 派生リポジトリの seed の変更になって自動のバージョンアップで届かず、`--resume` は argv しか使い回さないので、再起動で消える。
  - `--settings '{"advisorModel":""}'`: 表示は off だが道具は有効のまま（上の実測）。
  - `--advisor off`: 起動が止まる。`--advisor` に別のモデルを渡す形: Fable の main が受け付けるのは Fable だけ。
  - `.claude/settings.json` の `env`: 届けるファイルで clone 全部が共有するので、Worker にも効く。
  - `/advisor off`: ユーザの settings を書き換え、Sonnet の Worker からも advisor が消える。
  - ユーザの settings の `model` を見る形: ハーネスが見られるものは、解決した `organizer_flags` と `--resume` で使い回す argv の `--model` だけ。
  効くのは次の `start` と再起動から。動いている Organizer のペインには効かない。`/proc/<pid>/environ` には出ない（`--settings` を付けた `claude -p` を起動して読むと、environ に `CLAUDE_CODE_DISABLE_ADVISOR_TOOL` は無く、cmdline に `--settings` がある。claude 2.1.301、2026-10-16）ので、起動の形は argv で確認する。未決: Worker を Fable で起動するときに同じ扱いにするか。ユーザの指示は Organizer だけなので、ここでは扱わない。先の決定（[起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする](#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする)）が、この決定の前の既定にあった「advisor は設定しない」を、Organizer と Worker の既定に advisor を書く形に改めた。この決定の規則は、Organizer のモデルが Fable のときに足す対で、`organizer_flags` に Fable を書いた clone に効く。
- 確認: 2026-10-16。判定表は、フラグの組み立て（単体）・`start --check`（一時の clone）・`restart --resume --check`（使い捨ての tmux サーバのペイン）に、足す例（`organizer_flags` を書かない clone・id で書いた Fable・規則より前に起動した Fable の Organizer）と足さない例（Opus・ユーザ自身の `--settings`・すでに対を持つフラグ・Fable の Worker・Codex）を対で置いた。規則を外した形で、単体 2 本と一時の clone・tmux の判定表 2 本の計 4 本が落ちることを確認した。tmuxp と zsh のペインを通して、`claude` の argv に JSON が 1 語のまま届くことを、偽の `claude` で確認した。
- 出どころ: 2026-10-16。ユーザの指示（「organizer が fable を使っているときは、advisor fable を使わないように変更」）、Organizer の設計、Worker の実装。

# Codex の再起動は会話の lock が放れるのを待つ

- 症状（実測）: codex-cli 0.162.1・tmux 3.4・Linux（WSL2）の使い捨ての tmux サーバと、auth.json だけを symlink した隔離した `CODEX_HOME` で測った（2026-10-16。`codex update` は打っていない）。
  - 会話を開くプロセスは、`$CODEX_HOME/thread-writer-locks/<会話の id>.lock` を `flock` で取る。端末が `codex app-server` の daemon に繋いで会話を開いているときは、lock を持つのは daemon。
  - 端末を終えた直後に `codex resume <id>` を、フラグなしで打つと、daemon に繋ぎ直して再起動する。respawn-pane -k・SIGTERM・`/quit` のどれで終えても停止しなかった（4 回）。
  - `-c`（`developer_instructions` でも `model_reasoning_effort` でも）を付けて打つと、端末は daemon に繋がず会話を自分で開こうとして lock を取れず、「この会話は別のアプリで開かれている」と出て `r` の再試行を待つ。daemon が lock を放すまでは、`r` を 3 秒ごとに押して測ると 45 秒と 54 秒だった。respawn-pane -k の直後に待つ行を打つと、`codex` が起きて画面が出るまで全体で 61 秒だった。
  - 端末自身が会話を開いている（`-c` 付きで起動した）ときは、lock を持つのが端末なので、端末が終わると直ちに放れる。`-c` 付きの resume は待たずに再起動した。
  - ハーネスの起動の行（`start` も `restart` も）は常に `-c developer_instructions` を付ける。だから止まるのは、フラグなしで手で起動した codex（daemon に繋ぐ端末）を、最初に再起動するときだけで、再起動した後の 2 回目からは待ちが 0 秒になる。
  - daemon に繋ぐ端末で codex が走らせたコマンドの親を辿ると（sandbox の外から `ps` で見た）、`bwrap` と `codex-linux-sandbox` を経て daemon に着き、端末は祖先に居なかった。daemon の親は、起動した端末が終わった後は tmux サーバだった。だから `restart` が親を辿って見つける `codex` は daemon になる。端末自身が会話を開いている codex では、コマンドの祖先が端末。
- 決定:
  - 会話を続ける codex の起動の行（`--resume`・dashboard の再開）は、`codex update` の次に、会話の lock が放れるまで待つ `sh -c` の 1 行を挟む。待つのは `$CODEX_HOME`（無ければ `~/.codex`）の `thread-writer-locks/<id>.lock` を `flock -n` で取れるまで、上限 90 秒で、上限に着いても 0 で終えて `codex` を起動する（生きている別の端末が持つ lock では `codex` が自分の画面で停止する）。lock のファイルが無いか `flock` が無いマシンでは待たない。待ち始めるとき、ペインに 1 行出す。`--new` と claude の行は変えない。
  - 待つ script は素の `sh` で書く。ペインのシェルが fish などでも動き、`restart` が自分のペイン・Organizer が他のペイン・dashboard の 3 つの経路が同じ `launch_line` を通るため、全部に効く。`CODEX_HOME` は行を打つ側でなく、行が走るシェルの環境から読む（そのシェルが起動する `codex` と同じ環境の lock を待つため）。
  - 自分のペインを再起動する `restart`（と `--status`）は、見つけた `codex` が daemon（`codex app-server`）なら、そのペインのシェルの下にある端末の `codex` のうち、daemon に unix socket（`ss -x` と fd）で繋ぐもの（`ss` が無ければ、daemon がその下で起動されたもの）がちょうど 1 つのときに、その端末に読み替える。pid・argv・起動時刻は端末のものを使う。0 個か複数なら、daemon の pid や argv を使わずに理由を出して止める。
- 理由と却下した案: lock が放れる時刻は daemon の内部の時計で決まり、外からは lock の flock だけが正確に見える。却下した案: 固定で 55〜60 秒待つ（-c 付きで起動した codex の再起動を毎回遅らせる）、`r` を送り続ける（画面の文字の解釈になる）、daemon を停止する（同じ `CODEX_HOME` の全部の端末を巻き込む。→ [Codex のセッションの行は端末の codex にし、端末と daemon は unix socket の相手で結ぶ](./architecture.md#codex-のセッションの行は端末の-codex-にし端末と-daemon-は-unix-socket-の相手で結ぶ)）。
  - 限界: lock を生きている別の端末が持つときは、上限（90 秒）まで待ってから `codex` の画面が出る。同じペインに端末が 2 つあるときは、daemon から端末を決められないので止める。Linux だけ（`flock` と `ss`）。
- 出どころ: 2026-10-16。Organizer の指示（端末と daemon の対応を決めた作業の残り 2 点）と、Worker の実測。

# 新しく始める Codex には最初のプロンプトを渡す

- 症状（実測）: 起動したばかりの Codex の Worker に、Organizer は `harness message` で最初のメッセージを通知できなかった（2026-11-02、codex-cli 0.166.0・Linux（WSL2）・tmux 3.4。このリポジトリで `workers add --agent codex` を打った Worker 4）。
  - Codex は hook の信頼の確認の画面を出し、答えた後は入力欄で待った。その状態で `workers list` は「codex（pid あり）・状態 -」を出し、`sessions --json` に Codex の行は無く、`message send --to worker:4 --check` は「当たる生きている対話のセッションが無い」で止まった。
  - その codex のプロセスは rollout のファイルを開いていなかった（`/proc/<pid>/fd` に rollout が 0 件）。Codex は最初のターンまで rollout を作らず、会話の id も状態も読めない。最初のターンが終わった後は、rollout から状態が読めて idle で載る（同日の別の測定でも同じ）。
- 決定:
  - Codex の起動の行（`launch_line`）は、続けない形（会話の id が空）のとき、最後の位置引数に決まった最初のプロンプトを渡す。`harness workers add --agent codex`・`restart --new`・`--closed`・dashboard の新規が、同じ `launch_line` を通るので全部に効く。`harness start` が `min_workers` の数だけ開く Worker は `launch_line` を Claude で呼ぶので、Codex は開かない。Issue は `start` も挙げたが、この形では `start` が組む Codex の行が無い。
  - プロンプトの文面は `msg!`（キー `restart.codex_first_prompt`）に載せる。内容は「起動の確認。ツールを使わず、何もせずに、次の指示を待つ。返答は 1 語」。最初のターンで道具を呼ばせず、費用をモデルの呼び出し 1 回と短い返答に留めるため。
  - 続ける形（`resume <会話の id>`）はプロンプトを渡さず、行は変わらない。rollout が既に在り、会話が既に idle で載るため。Claude の行は変えない（Claude は起動の直後から `~/.claude/sessions/<pid>.json` に載る）。
  - 状態を読めない Codex のセッションを idle とみなして通知を打つ形にはしない。起動の直後は信頼の確認の画面が出ていて、Enter でその既定の選択肢が確定するため（→ [通知はあて先が idle のときだけ、決まった 1 行をペインへ打つ](./message.md#通知はあて先が-idle-のときだけ決まった-1-行をペインへ打つ)）。最初のターンが終わって rollout ができた後に、状態を読んで idle のときだけ打つ。
  - 配置（tmuxp.yaml）にユーザが手で書いた Codex のペインの行（`harness start` が展開する従来の形）は、ハーネスが組む行でないので変えず、プロンプトも渡さない。そのペインの Codex は、最初のターンの後に載る。
- 追記: 作業中の担当を持つ Worker の clone の新しい会話は、この入力の代わりに担当を言う入力を渡す（→ [作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す](#作業中の担当を持つ-clone-の新しい会話には担当を言う最初の入力を渡す)）。担当が無いときは、この決定のまま。
- 理由と却下した案: 最初のターンを走らせるだけで rollout ができ、既存の読み手（`harness sessions`・`harness message`）が変わらずに使える。プロンプトを位置引数で渡す形は、`codex [OPTIONS] [PROMPT]` の形で、`-c developer_instructions` の役割文と両立する。却下した案。
  - Codex の SessionStart の hook で、会話の id と状態を置き場に残す案。配線（`src/agents_harness/wiring/codex-hooks.json`）を触り、状態の読み手を 2 つ（rollout と置き場）に増やす。同時に作業中の別の Issue（hook の配線を触る）と重なるため、この Issue では採らない。最初のプロンプトで足りない場合に、その Issue を閉じた後で採る。
  - 状態を読めない Codex に通知を打つ案（上の理由で採らない）。
  - 起動の直後に `tmux send-keys` で最初の発言を打つ案（信頼の確認の画面に Enter が届く。画面の読み取りが要る）。
- 限界: 起動してから `harness sessions` に載るまでは、信頼の確認の画面に答えるまでの時間と最初のターンの長さがかかる。載る前の `message send` は「当たる生きている対話のセッションが無い」で止まるので、少し待って打ち直す。最初のプロンプトが信頼の確認の画面の後に実際に走ること、走ったターンの後に idle で載ることは、本物の Codex では測っていない（この Issue では実物を起動しない決まりで、Organizer の検収で確認する）。判定表は、模擬の codex が受け取る引数でプロンプトの有無を見る。
- 出どころ: 2026-11-02。Organizer の実測（Worker 4）と指示（案の選択は Worker に任せる）、Worker の実装。

# 固定したバージョンと違う harness の restart は止めて bootstrap の形を案内する

- 症状（実測）: 派生リポジトリを v2.7.0 以前から v2.8.0 にバージョンアップした後（別のリポジトリの Organizer の報告、2026-10-18）、Worker 4 つのうち 3 つで知らせのとおりに `harness restart --resume` を打つと、「restart: 役割文が無い: `<clone>/.agents/prompts/worker.md`」で exit 1 になった。`which harness` は、セッションの開始時に mise が入れた旧のバージョンの置き場（2.1.0・2.2.0・2.6.0）の実行ファイルを直接指し、`harness version` の「起動している package」もその旧のバージョンだった。役割文の置き場はバージョンで変わる（旧は `.agents/prompts/`、v2.7.0 から `.agents/harness/prompts/`）ので、旧のバージョンの restart は旧の置き場を探した。`.agents/harness/bin/bootstrap restart --resume` の形では 4 つとも通った。bootstrap は conf.d の固定したバージョンを mise に渡して起動する。文書・役割文・自動のバージョンアップの知らせは `harness restart --resume` の形で書いていた。
- 決定: 2 つを両方採る。
  - 文面: バージョンアップの後の再起動を打つよう書いた箇所（docs/upgrade.md・multi-agent.md・Organizer の役割文の restart・自動のバージョンアップの知らせ・SessionStart の pinned_note・`version` の添え書き）を、固定したバージョンを起動する bootstrap の形（派生リポジトリでは `.agents/harness/bin/bootstrap restart --resume`）にそろえる。届ける文書と役割文は、ハーネスのリポジトリの形（`src/agents_harness/bin/bootstrap`）で書き、届けるときの名指しの書き換えが派生リポジトリの形にする。配線の許可の規則（`Bash(.agents/harness/bin/bootstrap restart:*)`）は届けてあり、相対の形の前方一致に当たる。
  - 検査: 派生リポジトリ（固定が在る clone）で、`restart` は、固定した置き場が引け、動いている実行ファイルがその置き場のものでなく、置き場の実行ファイルのバージョンが動いているものと違うとき、ペインや役割文を調べる前に止め、「固定したバージョンで実行し直す: `<bootstrap のパス> restart <打った引数>`」を出す。`--check` でも同じ。ハーネスのリポジトリ・固定が無い clone・置き場を引けない・置き場の実行ファイルのバージョンを読めないときは判定せず、今までどおり進む。同じバージョンなら、置き場の外のパスの実行ファイルでも止めない。`--status` は見ない。
- 理由と却下した案: 旧のバージョンの `harness` が動いている場合（実測の事象）、検査は旧のバージョンには入っていないので届かず、直せるのは文面だけ。bootstrap の形は PATH によらず固定したバージョンで動く。検査は、次のバージョンアップで同じ食い違いが起きたときに、「役割文が無い」ではなく正しい打ち方を出すために足す。却下した案:
  - 文面だけにする: 次のバージョンアップで、PATH が旧のバージョンを指すペインが同じ停止に当たり、理由が「役割文が無い」のままになる。
  - 検査だけにする: 実測の事象に効かない。
  - 食い違いを見つけたら、`restart` が固定した置き場の実行ファイルへ引き継いで実行（exec）する（この却下は、同じずれが 2 回起きたので、後の決定で更新した。→ [名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ](./sync.md#名前で打った-harness-が固定したバージョンと違えばその-clone-の-bootstrap-へ引き継ぐ)。この決定の検査は、引き継げなかったときの残りとして残る）: 確認方法の「通る」側が現実になるが、動作の追加で、`--check` を含む `restart` の動きがどのバージョンの実行ファイルのものかが見えにくくなる。止めて案内する形は、打ち直すことで同じ結果になる。再提案されたら、この却下を読み返す。
  - 実行ファイルのパスの一致（`pin::exe::runs_from`）だけで止める: 同じバージョンの写しや symlink を置いたユーザの PATH を、役割文の置き場が合っているのに止める。実害は置き場のバージョンの違いにあるので、バージョンで見る。
  - 限界: 止める検査を持たないバージョンの `harness` には何も出せない。実測の事象は、文面だけで防ぐ。
- 確認: 2026-10-18。使い捨ての clone（git init、v2.7.0 で init、`sync --to v2.8.0`、mise は `MISE_OFFLINE=1`）で、開発用の build（2.7.0）から `restart --resume --check` を打つと、固定した v2.8.0 と違う旨と `.agents/harness/bin/bootstrap restart --resume --check` を出して exit 1 になった。同じ clone で `version` の「起動している package」の行にも bootstrap の形が出た。判定表は、単体（バージョンの比較と文面）と結合（固定した置き場が別のバージョンなら止まる例と、同じバージョンの写しなら止まらない例。置き場の実行ファイルから起動した形も含む）を対で置いた。届けた役割文と運用の文書の bootstrap のパスは、`delivery content` が派生の形で出すことを判定表（lib_delivery）で見た。実際の clone では `--check` までしか打っていない。
- 出どころ: 2026-10-18。別のリポジトリの Organizer の報告（v2.8.0 へのバージョンアップの実測）と、Organizer の指示（案の採用・Organizer の役割文の restart も bootstrap の形にそろえる・exec で引き継ぐ案は採らず理由つきで残す）。実装は Worker が行った。

# restart は TMUX のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する

- 症状（実測）: 2026-10-27、v2.19.0、tmux 3.4。自分のペインの `restart --resume`（`--new` も）は、環境変数 `TMUX` のソケットの先で、`TMUX_PANE` と同じ id のペインを再起動する。そのペインに自分のエージェントが居るかは、Claude のときは確認せず、Codex のときだけ確認していた。
  - PC の再起動の後、tmux の既定のソケット（`/tmp/tmux-<uid>/default`）の持ち主が入れ替わった。先に起動したサーバのソケットを /tmp の片づけが消し、後から起動した別のサーバが同じパスにソケットを作った。agents-harness の各セッションの `TMUX` は `<既定のソケット>,<サーバの pid>,0` のままで、パスは別のサーバを指し、pid は元のサーバを指した。
  - その状態で、Organizer のペイン（`TMUX_PANE=%1`）の `restart --resume --check` は、止まらずに計画を出した。`tmux display -p -t %1`（既定のソケット）は別のサーバの `%1` を返し、元のサーバのソケットを `-S` で指すと自分のペインを返した。`--check` を外せば、別のサーバの同じ id のペインを再起動していた（打っていない）。
  - `--worker N` は、ソケットの先が別のサーバのとき「エージェントのペインが 0 個」と言うだけで、サーバが違うことは言わなかった。
- 決定:
  - `TMUX` の第 2 欄（サーバの pid）と、そのソケットが今届くサーバの pid（`tmux display-message -p '#{pid}'`）が違えば、何もせずに止め、両方の pid とソケットのパスを理由に書く。`restart` の全経路（自分のペイン・`--pane`・`--worker`・`--closed`）で、エージェントを探す前に確認する。
  - 見つけたエージェントが、`TMUX_PANE` のペインのシェルの下（シェル自身を含む）に居ることを確認する。居なければ、何もせずに止める。Claude と Codex の両方に同じ確認を行う（前は Codex だけ）。ペインを読めないときも止める。共有の daemon は従来の理由で止める。
  - `restart --status` と SessionStart の知らせも、ペインの記録を同じ `TMUX_PANE` から読むので、同じ 2 つを確認する。SessionStart の知らせは、確認が通らなければ黙る。
  - サーバが無いと tmux が言うとき、`TMUX` に pid の欄が無いときは、サーバの確認を通す。ペインの中の確認が、そのペインを読めるかを見る。tmux が答えないとき（時間切れと、無いことを言わない断り）は、サーバの確認で止め、Codex の sandbox の中と見えれば sandbox の文を添える（→ [docs/decisions/architecture.md / tmux が答えないことは無いことと分ける](architecture.md#tmux-が答えないことは無いことと分ける)）。
  - `TMUX` は、そのプロセスを起動した tmux サーバが付けた値なので、第 2 欄（そのサーバの pid）を、このセッションを起動したサーバとして信用する。ソケットのパス（第 1 欄）は、別のサーバが同じパスにソケットを作ると別のサーバを指すので、信用しない。
- 理由と却下した案: ペイン id は tmux のサーバごとにしか一意でない。ソケットのパスだけが入れ替わると、`TMUX_PANE` は別のサーバの別のペインを指し、`respawn-pane -k` はそのエージェントを終わらせる。それは別のリポジトリのエージェントでありうる。却下した案は次のとおり。
  - サーバの確認だけにする: `TMUX_PANE` が別のペインの値のまま残った場合（入れ子のシェル）を止められない。ペインの中の確認だけにする形は、止める理由にサーバが違うことを書けない。2 つを持つ。
  - `TMUX` のソケットを `-S` で指して続ける: 別のサーバを再起動しない代わりに、`TMUX` の読み替えをハーネスが決めることになる。どのサーバを指すかは Organizer とユーザが決めるので、止めて直す先を言う。
- 確認: 判定表（tests/restart.rs）に、別のサーバのソケットを指す `TMUX`・エージェントの居ない同じサーバのペインの落ちる例と、サーバが付けたままの `TMUX` の落ちない例の対がある。使い捨ての tmux サーバ 2 つで確認し、判定の単体の表は tmux.rs と agent.rs にある。
- 出どころ: 2026-10-27。Organizer が、PC の再起動の後のソケットの入れ替わりを実測し、割り当てた。

# tmux のサーバの食い違いは点検と SessionStart と start が知らせる

- 症状（実測）: 2026-10-27、v2.19.0、tmux 3.4。前の決定のとおり、セッションの `TMUX` が持つサーバの pid と、そのソケットが今届くサーバの pid が違う状態が起きた。`harness restart` は止まるようになったが、`harness doctor` と SessionStart の知らせはそれを言わず、`harness sessions` はペインを「-」と出した。同じ事故の最初の段階（ソケットのファイルが消え、サーバのプロセスだけが残る）は、ソケットがどこにも届かないので、`restart` の確認を通っていた。
- 決定:
  - 判定は新しい module `restart::server`（今は `crates/agents-harness/src/tmux_server.rs`）に 1 つ持つ。`TMUX` を `<ソケットのパス>,<サーバの pid>,<セッションの番号>` に分け、ソケットが今届くものを 3 つに分ける。サーバの pid（`Pid`）、届くサーバが無い（`Gone`。ソケットのファイルが無いか、接続を断られる）、分からない（`Unknown`。それ以外の失敗）。standing は 3 つ: `Other`（`Pid` が `TMUX` の pid と違う）、`Lost`（`Gone` で、`TMUX` の pid が動いている tmux サーバ）、`Fine`。`Unknown` と、`TMUX` の pid が動いていない（`/proc` を読めない場合を含む）ときは `Fine`。`restart::tmux`（今は `crates/agents-harness/src/tmux_server.rs` と `crates/agents-harness/src/process/tmux.rs`）の `check_server` は同じ分け方（`parse_tmux_env`）を使い、止める文面は変えない。
  - 点検に項目 T16 を足す（T 群、重要度 4、親なし。`crates/agents-harness/src/agents/doctor/t/t16.rs`）。食い違い（`Other`・`Lost`）は注つきの passにして、fail・defect にしない。clone の欠陥でなく、マシンの tmux サーバについての事実で、そのペインで打つ commit 前の検査（`doctor --local`）と Release の確認を止めてはならない。T15・T13 と同じ扱いで、`NOTE_ITEMS` に足す。`TMUX` が無ければ skipped。ソケットの先を調べられない（`Unknown`）ときは、動作の欄を確認しない欄にし、注は出さない。
  - SessionStart の知らせに、同じ standing の 1 行を足す。`TMUX` が無ければ tmux を呼ばない。`restart` の記録の知らせ（`record::session_start_note`）は、食い違いのとき今までどおり黙る。それは「このペインが `restart` で再起動したか」を言うもので、食い違いの知らせとは別の文として並べる。
  - 注と知らせの文は、両方の pid と、届く道を探す手がかりを持つ。手がかりは、`TMUX` のソケットと同じディレクトリに在るソケット（最大 8 個）に `tmux -S <パス> display-message -p '#{pid}'` を打ち、`TMUX` の pid を返したものを挙げる。食い違いを見つけたときだけ探す。見つからなければ、そのディレクトリを名指す。文には SIGUSR1 を書かない（後述）。「Organizer に頼む」の 1 文は、役割が Worker のとき（`AGENT_ROLE=worker`）だけ付ける。Organizer と役割のないセッションには、頼む先の Organizer が居ない。点検（T16）・SessionStart・`restart` の止める文の 3 つに同じ規則を適用する。
  - `harness start` は、サーバを起動する前に知らせ、続ける（止める側は足さない）。状態は、既定のソケット（`$TMUX_TMPDIR` か `/tmp` の `tmux-<uid>/default`）がどのサーバにも届かず、そのパスに bind したソケットを持つ tmux サーバ（このユーザのプロセス）が動いていること。知らせは標準エラー出力（`--check` では標準出力の「これからやること」の末尾）に出し、`tmuxp` へ続く。文は、状態（どのパスがどのサーバにも届かず、どの pid のサーバが残っているか）と、このまま新しいサーバを作って続けることだけを言い、対処の操作は勧めない（後述）。
- 測った条件: 2026-10-27、tmux 3.4、Linux 6.6.87.2（WSL2）。使い捨ての `tmux -L`・`-S` のサーバ 2 つで測った（このマシンの tmux サーバには触っていない）。
  - サーバのプロセスの `comm` は `tmux: server`。`cmdline` は、サーバを fork した client のコマンドのまま（`tmux -L m1 new-session -d -s a sleep 600`）で、サーバであることも、ソケットも読めない。そのため、サーバの見分けは `comm` で行う。
  - サーバの `/proc/<pid>/fd` の `socket:[<inode>]` を `/proc/net/unix` の inode に引くと、bind したパスが分かる。ソケットのファイルを改名しても、一覧のパスは bind したときのまま残る。start の「そのパスに bind したサーバ」はこれで見つける。
  - `TMUX` を持つ tmux の client は、`-S`・`-L` を付けなければ、`TMUX` のソケットに接続する（別のサーバのソケットの `TMUX` で `display-message -p '#{pid}'` を打つと、そのソケットのサーバの pid が返る）。`-S` を付ければ、`TMUX` に関わらず、そのソケットに接続する。
  - ソケットのファイルが無いと、tmux は `error connecting to <パス> (No such file or directory)` で、終了コード 1。待ち受けが居ないソケットのファイル（`UnixListener` を drop した後）とソケットでないファイルへの接続は `ConnectionRefused`（単体テストで測った）。
  - `TMUX_TMPDIR` は `realpath` で解決されるので、短い名前の symlink を向けても、ソケットのパスが 108 文字を超えると `File name too long` になる。試しのサーバは、短い実在のディレクトリに置く。
  - 使い捨てのサーバ（`TMUX_TMPDIR` を一時ディレクトリにした既定のソケット）のソケットのファイルを改名すると、`tmux display-message` は `No such file or directory` で届かなくなる。そのサーバの pid に SIGUSR1 を送ると、元のパスにソケットが作り直され（改名したファイルは残る）、同じ pid のサーバに届く。その後に `tmux new-session -d` を打つと、新しいサーバを作らず、同じサーバにセッションが増える。この測りは記録として残すだけで、知らせは SIGUSR1 を勧めない。start は止まらずに続けて新しいサーバを同じパスに作るので、知らせを読んだ人がその後に古いサーバへ SIGUSR1 を送ると、新しいサーバからパスを奪い、今日の食い違いをもう一度作る。古いサーバは別のリポジトリのものでありうるので、その操作を自動の文で勧めない。
  - 測っていない: Codex の sandbox の中（`/proc` のプロセスも、ソケットも見えない場合）。見えないときは `Unknown`・動いていない扱いで黙るように作った。
- 理由と却下した案:
  - `Lost` に「`TMUX` の pid が動いている tmux サーバ」を求める。ソケットが無いだけなら、サーバが正常に終わった後の古い `TMUX` でも起きる。サーバが動いているときだけ、道を探すことに意味がある。
  - `Unknown` を黙らせるのは、`check_server` が pid を読めないとき通す理由（Codex の sandbox ではサーバに届かない）と同じ。sandbox の中で毎回注を出すと、読み飛ばす習慣になる。
  - 注つきの pass にして defect にしない: 食い違いは、直す先が clone でなく、サーバのソケットを作り直せるユーザにある。`doctor` の終了コードを変えると、その状態のペインで commit と Release の確認が止まる。
  - `harness start` を止める案: ユーザの決定は「点検で知らせる」で、止める側を含まない。サーバのプロセスが居てソケットが消えた状態は、start が新しいサーバを作る以外に先へ進む道が無い場面でもあり、止めると start で復旧できなくなる。Organizer が決めた。
  - start の状態を「このユーザの tmux サーバが居て、既定のソケットが届かない」だけにする案: `tmux -L` や `-S` で別のソケットを使うサーバだけが居るマシンでも、毎回知らせることになる。bind したパスが既定のソケットと同じサーバだけを挙げる。
  - 知らせの文に SIGUSR1 を書く案: 上のとおり、新しいサーバからパスを奪う。Organizer が取り下げた（初めの実装は書いていた）。
  - SessionStart の知らせだけにする案: 事故では、セッションが動いている最中にソケットが入れ替わった。SessionStart は開始と再開のときだけ回るので、動いている最中の食い違いは点検でしか見つけられない。
- 確認: 単体の表は `restart::server`（今は `crates/agents-harness/src/tmux_server.rs`）（`TMUX` の分け方・standing・文・`/proc/net/unix` の読み・ソケットに届くか）と `crates/agents-harness/src/agents/doctor/t/t16.rs`。判定表は、使い捨ての tmux サーバ 2 つで、点検（`crates/agents-harness/tests/doctor/t16.rs`）・SessionStart（`crates/agents-harness/tests/hook_advisory/session_start.rs`）・`start`（`crates/agents-harness/tests/start.rs`）が、別のサーバに届く・ソケットが無くサーバが動いている落ちる例と、同じサーバ・`TMUX` が無い・サーバが動いていない落ちない例を対で持つ。
- 出どころ: 2026-10-27。ユーザの決定（「点検で知らせる」）と、Organizer の判断（`harness start` は知らせて続ける。ソケットがどこにも届かない場面も含める。T16 は注つきの pass。SIGUSR1 は勧めない。「Organizer に頼む」は Worker にだけ付ける）。実装は Worker が行った。

# Worker の数は設定の最小と最大の範囲で harness workers が足し引きする

- 症状（実測）: Worker の数は、配置（`.config/tmuxp.yaml`）に並べた Worker のペインの数で決まっていた。2026-10-31、このリポジトリと派生リポジトリ 3 つの配置は、どれも Worker のペインを 4 つ名指していた。作業が 1 本のときも Worker は 4 つ起動したままになり、5 本以上の Issue を同時に回すには、配置を手で書き換えて start し直す必要があった。起動した後に Worker を足し引きする手段は、harness に無かった。
- 決定:
  - 設定に `[launch]` の `min_workers`（既定 2）と `max_workers`（既定 4）を足す。既定値の正本は `crates/agents-harness/src/config/defaults.rs`。1 以上で、`min_workers` ≦ `max_workers`。満たさない値と、読めない設定は、既定値に倒さずに理由を出して止める（`--closed` が `[harness]` を読むのと同じ）。派生リポジトリの値はそのリポジトリの設定が持ち、ここには書かない。
  - 下位コマンド `harness workers` を足す。`list`（今の Worker と数を、最小と最大と並べて出す）・`add [--agent claude|codex]`（clone を用意し、ペインを作り、Worker を起動する）・`remove --worker <番号>`（エージェントを終わらせ、ペインを閉じる）。`add` と `remove` は `--check` を持ち、何も書かずに、やることを出す。実装は `crates/agents-harness/src/workers/`。
  - 最大に達した `add` と、最小に達した `remove` は、理由を出して止まる。止める条件は `restart` がほかのペインを再起動するときと同じ形で、`--check` でも止める: 打った側が Organizer でない（`list` は Organizer でなくてよい）・`TMUX` の pid が、そのソケットが届くサーバと違う・見つけたエージェントが `TMUX_PANE` のペインの中に居ない・固定したバージョンと違う `harness`（派生リポジトリ）・commit した設定と違う設定（`add` と `remove`。範囲を作業ツリーの設定から読むと、commit していない低い最小で `remove` が最小を割れてしまう。`add` はフラグを組むためにも要る）。
  - Worker の数え方: 打った側と同じ tmux セッションのペインのうち、次のどちらかであるもの。番号は 2 以上で最小の空き番号。
    - ペインのオプション `@agents-harness-worker`（`add` と `start` が clone の番号を入れる）を持つ。エージェントの有無は問わない。エージェントが終わってシェルだけが残ったペインも数える（そうしないと、残ったペインが数に入らず、減らす手段も無くなる）。
    - オプションを持たず、ペインのシェルの下にエージェントが居て、その cwd が Organizer の clone の隣の `<名前><番号>` である。オプションを付ける前の配置（v2.25.1 までの seed の、Worker のペインを名指す配置）で起動したペインを、今までどおり数えるため。
    - オプションもエージェントも無いペインは、シェルの置き場が Worker の clone でも数えない。人が開いたシェルを Worker と数えないため（2026-11-01 の事象。当初の決定は、エージェントの居ないペインを置き場だけで数えていた）。
  - 打った側が Organizer でないときの拒否の文は、`workers` の `add` と `remove` を打てるのが Organizer のペインだけだと書く。当初は restart の文（ほかのペインを再起動できるのは…）をそのまま使っていた。
  - 1 つの window に置く Worker のペインは 4 つまで。空きのある最初の window を分割し、全部埋まっていれば `workers`・`workers-2`・`workers-3` … のうち使われていない最初の名前で新しい window を開く。足した後と減らした後は、window のペインを `even-horizontal`（seed の配置と同じ等幅）に並べ直す。ペインは `-d` で作り、見ている画面を Organizer のペインから動かさない。
  - 起動の行は `restart --new` と同じ組み方にする: commit した設定の `[launch]` の `worker_flags`（`--agent codex` は `codex_worker_flags`）から組み、配置のファイルの `shell_command` は読まない。配置が名指すコマンドを、許可の規則で確認なしに通さないという、今の線引きを保つ。ペインは clone を置き場とする対話シェルで作り、起動の行を打ち込む（`restart` と同じ）。
  - `remove` が止めるもの（`--check` でも止め、`--force` は置かない）: エージェントが `busy` か `waiting`（`harness sessions` が読む状態）・Claude のエージェントの状態を読めない（idle と確認できない）・clone に commit していない変更がある・clone にどの remote にも無い commit がある。エージェントが居ないペインは、clone の確認だけを掛ける。Codex のエージェントは状態を読めないことがあるので、不明なときは clone の確認だけを掛ける。Worker がまだ Issue を持っているかは harness が知らないので、Organizer の判断にする: Issue を閉じた時点の Worker は、報告を終えて idle で、clone の変更も push 済みなので、止まらずに減らせる（再起動したことが理由ではない）。Organizer は閉じた時点で、渡す Issue が無く数が最小を超えていれば `remove` を、そうでなければ `restart --worker <番号> --closed` を打ち、両方は打たない（減らす Worker を先に再起動しても得るものが無く、再起動の直後は状態を読めず `remove` が止まりうるため）。`remove` は clone を消さず、他の clone の作業ツリーと commit を書かない。ペインは `kill-pane` で閉じる（エージェントと子のプロセスが終わる）。
  - `remove` が clone の変更で止めるとき（2026-11-13 に足した）は、「commit していない変更がある」の文に、clone に何が残っているかと、次にすること（誰が何を打つか）を続ける: 途中の操作（git-dir の `MERGE_HEAD`・`rebase-merge`・`rebase-apply`・`CHERRY_PICK_HEAD`・`REVERT_HEAD`・`BISECT_LOG`。自動のバージョンアップが見るものと同じ読み）・衝突したファイル（`git status --porcelain` の衝突の印 `DD`・`AU`・`UD`・`UA`・`DU`・`AA`・`UU` のパス。5 件まで、残りは件数）・次にすること。途中の操作が在れば、その clone のエージェントが `git rebase --abort`（merge の途中は `git merge --abort`。衝突した commit が自動のバージョンアップの commit なら `git rebase --skip`）を打ち、エージェントが動けなければ人がその clone で打つ。途中の操作が無く変更だけなら、その clone のエージェントが commit して push し、変更を捨てるかは人が決める。clone の中身を消す・戻す指定は置かず、Organizer は他の clone の作業ツリーを書かない（派生リポジトリの Organizer の報告: 衝突で止まった Worker の clone を `workers remove` が「commit していない変更がある」とだけ言って止め、次にすることが無かった）。clone を残したまま、この確認を外して Worker のペインだけを閉じる指定（`remove` は元から clone を消さない）は、ここでは足さず、別の決定にする。
  - `start` は、配置が Worker のペインを名指すか否かで分ける。名指さない（新しい形。seed の配置と、このリポジトリの配置）ときは、`tmuxp load -d` で組み、`[launch]` の `min_workers` の数だけ、`add` と同じ部品（`workers::spawn`）で Worker のペインを開き、attach する（`-d` を渡されたときは attach せず、その方法を言う）。`tmuxp` に渡す `-L`・`-S` は、足す Worker の tmux にも渡して同じサーバを指す。同名のセッションが既に在るときは、何も足さず、今までどおり `tmuxp load` に渡す（attach を尋ねる）。名指す（従来の形。v2.25.1 の seed の配置）ときは、今までどおり `tmuxp load` に渡して書かれたペインをそのまま開き、`min_workers` は掛けず、1 行の案内を出す。派生リポジトリは、配置から Worker の window を外したときに、`min_workers` の数で起動するようになる。`start` が Worker の起動の行に使う `[launch]` は、作業ツリーの値で、commit は要らない（`start` は人が打つもので、許可の規則が走らせるコマンドではない）。
  - Codex の Worker: 黙って失わない。`add --agent codex` で、`codex update && AGENT_ROLE=worker codex …` の行（`restart` が組む行）のペインを足せる。配置に書く従来の形も、名指す配置として今までどおり動く。`start` が `min_workers` で開く Worker は claude にする。`list` と `remove` は、どちらのエージェントのペインも扱う。
  - 許可の規則: 下位コマンド全体で 1 つの規則（`Bash(harness workers:*)` と bootstrap の形）を、配線の `permissions.allow` に届ける（ユーザの決定、2026-10-31）。`list` を含む。
  - 役割文: Organizer の役割文に、`harness workers` で Worker の数を決める規則を書く。いつ足し、いつ減らすかを含む。
- 測った条件: 2026-10-31、tmux 3.4、tmuxp 1.74.0、Linux 6.6.87.2（WSL2）。使い捨ての `tmux -S` のサーバで測った（このマシンの tmux サーバには触っていない）。
  - `list-panes -F` の欄の区切りにタブを使うと、`LANG` の無い環境（ペインの外で動く `start`）では tmux がタブを `_` にして出し、Worker を 1 つも見つけずに、2 つ目の Worker が別の window に置かれた。ペインの中で動く `workers` は、サーバの環境のロケールでタブのまま出た。区切りは印字できる ASCII（`~|~`）にする。
  - ユーザの rc が無い環境で zsh が最初に出す設定の案内が、ペインに打ち込んだ行の頭を取った（`AGENT_ROLE=worker ` が落ちて、役割が付かない Worker になった）。判定表は `SHELL=/bin/sh` で動かす。
  - 2026-11-01、tmux 3.4。使い捨ての `tmux -S` のサーバで測った。Organizer の window を `split-window -c <Worker の clone>` で分割したシェル（オプションもエージェントも無い）が、直す前の数え方では Worker と数えられ、`workers list` は Worker を 1 つ多く出し、最大 3 の設定で `add --check` が最大に達したと止まった。直した後は、シェルを数えず、シェルが無いときと同じ結果になる。
  - `tmuxp load -d` は、同名のセッションが既に在ると何も作らず終了コード 0 で返る。そのため、`start` は先に `has-session` で確認し、在れば足さない。
- 理由と却下した案:
  - 足し引きを harness の下位コマンドにする。Organizer が tmux を直接打つ形は、clone の用意・起動の行・window の配分を Organizer が毎回組み立てることになり、設定が名指すコマンドの線引きも守れない。
  - 配置の `shell_command` を雛形にして Worker を足す案: 配置のファイルは設定と同じく書き換えられるので、許可された `workers add` が任意のコマンドを確認なしに走らせる。`restart` が自分のペインで `[launch]` を読み直さない理由（フラグの変更が確認なしに効く）と同じ。却下した。
  - 配置の Worker のペインを、そのまま上限（`max_workers`）として読む案: 配置の数と設定の数の 2 つが正本になり、食い違う。却下した。
  - 従来の形の配置にも `min_workers` を掛ける案（tmuxp に渡す前に配置を書き換える、または起動後に余分なペインを閉じる）: YAML の parser を持たず、派生リポジトリの持ち物の配置を書き換えることになる。名指す配置は書かれたとおりに開き、外した配置から効かせる。
  - `remove` に `--force` を置く案: 許可の規則で確認なしに通るコマンドに、作業の確認を外す口を置くことになる。止まった Worker は、Organizer が理由を見て、idle にしてから減らすか、ユーザに頼む。
  - status が不明な Worker を一律に止める案: エージェントが終わったペインと、状態を読めない Codex の Worker を、減らす手段が無くなる。Organizer の指摘で、前者は clone の確認だけ、後者は不明なときに clone の確認だけにした。
  - エージェントの居ないペインを置き場だけで数える案（当初の決定）: 人が Organizer の window を分割して開き、Worker の clone へ `cd` したシェルを、Worker と数えた。`workers list` が Worker を 1 つ多く出し、`add` が最大に達したと誤って止まり、`remove --worker <番号>` が当たるペインを 2 つ見つけて止まった。却下した。数える条件を、ペインのオプションかエージェントの cwd に絞る。
  - 置き場の窓の名前（`workers` など）で人のシェルを除く案: window の名前は人も配置も変えられ、`workers-2` … と増える。ペインのオプションは `add` と `start` だけが付ける。却下した。
  - オプションの無いペインを、数えるたびに harness がオプションで印づける案: 読むだけの `list` が tmux を書き換える。却下した。そのため、オプションを付ける前の配置で起動し、エージェントが終わってシェルだけが残ったペインは数えない。そのペインは、エージェントを起動し直すと（エージェントが動いて cwd が clone になるので）数に戻る。
  - 番号で Worker を指す代わりに、最大の番号の Worker を黙って減らす案: どの Worker が閉じるかを Organizer が選べない。作業が無い Worker を選ぶのは Organizer の判断で、`--worker <番号>` で指す。
- 確認: 単体の表は `crates/agents-harness/src/workers/`（範囲・数の判断・window の配分・番号と区切りの読み・`remove` の止め方）と `crates/agents-harness/src/start/layout.rs`（session の名前）。判定表は `crates/agents-harness/tests/workers.rs` が、使い捨ての tmux サーバで、`start` が最小の数を開く・`add` が最大で止まる・window が 4 面で分かれて等幅・`remove` が最小で止まり busy・commit していない変更・push していない commit で止まり clone を残す・エージェントの居ないペインを clone の確認だけで減らす・人が開いたシェル（オプションもエージェントも無い）を数えず、エージェントが終わったオプション付きのペインは数えて減らせる・オプションの無い配置の Worker を cwd で数える・Worker のペインから打つ（拒否の文が `workers` の文）、設定が HEAD と違う、範囲が成り立たない、`TMUX` の pid が違う、で止まる・名指す配置がそのまま起動する、を落ちる例と落ちない例の対で持つ。
- 出どころ: 2026-10-31。ユーザの指示（Worker のオートスケール、最小 2・最大 4 が既定、派生リポジトリの 1 つは最小 1・最大 8、harness の Worker の管理は clone と tmux を受け持ち、1 つの window は 4 ペインまで）と、許可の規則に載せること（ユーザの決定、2026-10-31。`list` を含め、下位コマンド全体で 1 つ）。設計の細部は Worker が決め、Organizer が確認した（エージェントの居ないペインと Codex の `remove`、このリポジトリの配置の更新、等幅の並べ直し）。2026-11-01、人が開いたシェルを Worker と数えた事象を受けて、数え方と拒否の文を直した（Worker が決め、Organizer が確認する）。

# tmux の配置はハーネスの持ち物にする

- 症状（実測）: tmux の配置（`.config/tmuxp.yaml`）は seed で、init のときに 1 回だけ置き、その後は派生リポジトリの持ち物だった。ハーネスの側で配置を変えても派生リポジトリに届かず、Worker を配置に書かない形に変えた（上の「Worker の数は設定の最小と最大の範囲で harness workers が足し引きする」）後も、2026-11-01 の派生リポジトリは 3 つで状態が違った。2 つの配置は v2.25.1 までの形で、Worker のペインを 4 つ名指していた（`harness start` は配置のとおりに 4 面を開き、`min_workers` が効かない）。残る 1 つは seed に手が入り（`harness watch` のペインを足した）、単位 `tmuxp` を断って自前の配置を持っていた。
- 決定:
  - Organizer と dashboard の配置を、ハーネスの持ち物にする。package の `src/agents_harness/tmuxp.yaml`（英語の訳は `src/agents_harness/locales/en/tmuxp.yaml`）を、派生リポジトリの `.agents/harness/tmuxp.yaml` に sync が届ける。届ける一覧の正本は `src/agents_harness/harness-delivery.toml`。バージョンアップのたびに新しい中身になり、派生リポジトリは編集しない。
  - 置き場を `.config/` に置かず `.agents/harness/` の下にする。`.config/` は派生リポジトリが育てる設定の置き場で、届けるファイルは `.agents/harness/` に集めている（役割文・文書・skill と同じ）。
  - ハーネスのリポジトリは、自分用の `.config/tmuxp.yaml` を持たず、package の配置を直接読む。役割文の置き場を `src/agents_harness/prompts/` と `.agents/harness/prompts/` で切り替えている（`launch::harness_dir`）のと同じ分け方。そのため、配置の中の役割文のパスは `${AGENT_HARNESS_DIR}/prompts/<役割>.md` にし、起動係が環境変数 `AGENT_HARNESS_DIR`（clone のルートからの相対パス）を渡す。
  - `harness start` は、リポジトリが自分の `.config/tmuxp.yaml` を持っていればそれを読み、無ければ上のハーネスの配置を読む。`--check` は読む配置のパスを出す。自前の配置が名指す Worker のペイン（従来の形）は、これまでどおり書かれたとおりに開く。ハーネスの配置は Worker を名指さないので、`min_workers` の数で起動する。
  - seed の `.config/tmuxp.yaml` は、新しく init するリポジトリに置かない。既に置いてある写しは、手を入れていないもの（台帳の過去の blob と一致するもの）を sync が消す。手を入れた写しと、単位 `tmuxp` を断ったリポジトリの写しは、消さずに残し、消してよい旨を知らせる。残った写しは、そのリポジトリの自前の配置として読まれる。
  - 配置の window は organizer と watch の 2 つで固定する。dashboard を使わないリポジトリは、自前の配置を持つ。
- 理由と却下した案:
  - 配置を seed と同じパス `.config/tmuxp.yaml` に上書きして届ける案: 単位を断って自前の配置を持つリポジトリの配置を壊す。手を入れた写しは、手を入れたまま使われ続けるべきもの。却下した。
  - 手を入れた配置を無視して、常にハーネスの配置を読む案: 足したペインや window が黙って消える。自前の配置を持つ線引きは、ファイルの有無 1 つで決まり、読む側が迷わない。却下した。
  - 自前の配置を、ハーネスの配置に混ぜる（上書きする）案: YAML の parser を持たない（`start::layout` は雛形が使う範囲だけを行で読む）ので、混ぜた結果の正しさを保証できない。却下した。
  - dashboard の window を切る設定のキーを足す案: tmuxp の配置は条件で window を外せない。起動係が window を開く形にすると、`min_workers` を 0 にしたときに detached の経路を通らない（`tmuxp load` に直接置き換わる）ため、window が開かない場合ができる。要る場面が出たときに別に決める。今は自前の配置で外す。
  - 配置を `.config/` の下に届け、編集を禁じる案: `.config/` は編集してよい場所と読まれ、編集した内容が次の sync で戻る。置き場で持ち主を分ける。
- 確認: 単体の表は `crates/agents-harness/src/start/layout.rs`（配置の読み）・`crates/agents-harness/src/launch_layout.rs`（配置のパスと Worker の番号）と `crates/agents-harness/src/launch.rs`（`harness_dir`）。判定表は `crates/agents-harness/tests/start.rs`（自前の配置が勝つ・無ければハーネスの配置を読む・どちらも無ければ止める）と `crates/agents-harness/tests/agents_sync.rs`（v2.25.1 と v2.26.1 の seed の写しで、手を入れていないものは消え、Worker のペインを名指す形に手を入れた写しとペインを足した写しは残って一覧に出る）。init した ja と en の仮の clone は `check-derived --language ja` と `--language en` が見る。使い捨ての `tmux -S` のサーバで、届いた配置から `harness start` を打ち、Organizer と watch の window と `min_workers` の数の Worker が開くことを見た。
- 出どころ: 2026-11-01。ユーザの決定（「tmux, .github は管理下に置くべき」）と、Organizer の判断（管理下の配置は seed と別のパスに置く。リポジトリが自分の `.config/tmuxp.yaml` を持っていればそれを使う。手を入れていない写しだけ消す）。実装は Worker が行った。

# Worker の clone へ Organizer の追跡しない設定のファイルを写す

- 症状（実測）: Worker の clone には、Organizer の clone の `.env` などの追跡しない設定が届かなかった。2026-11-01 の派生リポジトリの Organizer の報告（属性だけを見ていて、中身は読んでいない）では、Organizer の `.env` は 980 バイト・2026-10-07 更新、Worker の clone 3 つは 599 バイト・2026-08-22 のまま、残る 1 つは無かった。2026-09-09 に Organizer の `.env` へ足した鍵が Worker に届かず、Worker の作業が止まった（Organizer が肩代わりした）。`.env` は git で追跡しないので、pull でも clone の作成でも届かない。`harness start` と `harness workers add` は Worker の clone を origin から作る。
- 決定:
  - 設定に `[launch]` の `worker_copy_files` を足す。clone のルートからの相対のパスの一覧で、既定は `[".env"]`（ユーザの決定、2026-11-01。既定は on）。空の一覧で off。既定値の正本は `crates/agents-harness/src/config/defaults.rs`。文字列の一覧でない値と、読めない設定は、既定値に倒さずに理由を出して止める（`min_workers` と同じ。`start` と `workers add` と `restart --worker` の `--check` でも止める）。配る設定の seed には、全行をコメントにした形で見せる。
  - 写す時: `harness start` が Worker のペインを開くとき（配置が名指す Worker の clone と、`min_workers` で足す clone。clone を用意した後、役割文の確認の後で、ペインを開く前。同名のセッションが既に在って何も足さないときは写さない）・`harness workers add`（clone を用意した後、ペインを開く前）・Organizer が打つ `harness restart --worker <番号>`（`--pane` も同じ）の `--new`・`--closed`・`--resume`（tmux へ渡す前）。`--closed` は、設定が false で再起動しないときは写さない。後から Organizer の `.env` に足した行は、次にペインを開く・再起動するときに届く。
  - Worker が自分のペインを再起動するときは写さない。写すのは Organizer が打つ再起動と、起動（`start`・`workers add`）に限る。当初の理由（Organizer の clone を名前の末尾の数字を外して推測する）は、Organizer の clone を隣の clone から決める形に替わり、成り立たない（→ [Worker の clone のディレクトリを決める規則は crate 直下に 1 本](./architecture.md#worker-の-clone-のディレクトリを決める規則は-crate-直下に-1-本)）。ふるまいは変えていない。Worker が自分のペインを再起動するときに写すかどうかは、決めていない。
  - 写し元は Organizer の clone の通常のファイル。名前が空・絶対パス・`..` や `.` の要素を含むものは写さない。写し元のファイルが symlink のときと、パスの途中のディレクトリが symlink のときは写さない（clone の外を指しうる）。写し元が無いときは、何もせず、何も言わない。
  - 写し先は Worker の clone の同じパス。次の順で判定し、最初に当たったもので決める: 写し先か途中のディレクトリが symlink、またはファイルを置けない種類のとき写さない（書くと clone の外へ出る）→ その clone で `git check-ignore -q` が無視と答えなければ写さない（`--no-index` は付けない。追跡しているファイルは無視と答えないので写さない。答えを得られなかったときも写さない）→ 写し先が無ければ写す → 中身か権限が違えば上書きする → 同じなら触らない。
  - 写し先に違う中身があるときは、写し元で上書きする。バックアップは作らない。理由は下。Worker の clone だけで足した行は消える。
  - 権限（mode）は写し元に合わせる。新しいファイルを写し先の隣に mode 0600 で作り、中身を書き、写し元の権限にして、rename で置く（中身が一瞬も他人に読めず、書くのに失敗しても元の写し先が残る）。作業用のファイルの名前は `.<名前>.harness-<pid>.tmp`。失敗したときは消す。
  - 出力に出るのは、写し先の clone のパスとファイルの名前と、結果（写した・上書きした・同じなので触らなかった・写さなかった）だけ。写さなかった理由は決まった文で、入出力の誤りは種類だけを書く。`--check` は、同じ形で予定（写す・上書きする・同じなので触らない・写さない）を出して何も書かない。まだ無い clone は、用意した後に判定するとだけ言う。このコマンドはイベントログ（`watch.jsonl`）に書かず、再起動の記録（ペインの `@agents-harness-restart`）にも名前や値を足さない。
  - seed の `.gitignore` に `.env`・`.envrc`・`.env.local`・`.env.*.local` を足す（配線の `permissions.deny` が Read を止めるファイルと揃える）。足す前は、新しく init したリポジトリで `.env` が無視されず、既定のままでは写し先が「無視されていない」と判定され、何も写らなかった（Organizer の再現、v2.27.1）。`.env.example` のように追跡したいファイルは当たらない。既に init 済みのリポジトリの `.gitignore` は派生リポジトリの持ち物なので、ハーネスは書き換えない（`.env` を写したいなら、そのリポジトリが `.gitignore` に足す）。
  - 設定は作業ツリーの値を読む。commit は要らない。コマンドを組む設定（`worker_flags`）と違い、この一覧は名前だけで、写し先は Worker の clone の git が無視するパスに限り、写し元は Organizer 自身の clone のファイルだから。
- 理由と却下した案:
  - 上書きせず、写し先が在れば触らない案: Worker の clone には古い `.env`（上の事象では 599 バイト）が在り、後から足した鍵が届かず、同じ事象が繰り返される。却下した。
  - 上書きの前にバックアップを作る案: `.env.bak` などは git に無視されないことがあり、commit に混ざる。却下した。Worker だけに在る行は、Worker の clone の `.env` を正本としない（正本は Organizer の `.env`）ので失ってよい。
  - 写し先に写し元の symlink を張る案: 他の clone の作業ツリーに依存し、Organizer の clone を消すと Worker が壊れる。却下した。
  - エージェントが写す案（Read で読んで書く）: `.env` の Read は配線の `permissions.deny` が止めている。この機能は、ハーネスのプロセスが写す形であって、エージェントが読む形にはしない。
  - Worker が自分の再起動で写す案: 上の理由。却下した。
  - 設定を commit した値に限る案: 一覧は名前で、コマンドではない。`--resume` は今も commit していない設定を読めるので、`worker_copy_files` だけを縛ると、再起動の経路の間で扱いが食い違う。採らなかった。
  - 写した値が Worker から使えること: 派生リポジトリのユーザは、公開・R2・投稿の鍵も Worker が使えるようになることを承知して「全部写す」と決めた（2026-11-01）。渡したくない鍵は、一覧から外すか、Organizer の `.env` に置かない。
- 測った条件: 2026-11-01、git 2.43.0、tmux 3.4、Linux 6.6.87.2（WSL2）。`git check-ignore -q -- <パス>` は、無視と答えるとき終了コード 0、答えないとき 1。追跡しているファイルは、`.gitignore` にあっても答えない（1）。存在しないパスにも答える。
- 確認: 単体の表は `crates/agents-harness/src/workers/files/tests.rs`（通常のファイルと symlink・symlink のディレクトリの下・無視されている写し先と無視されていない写し先と追跡しているファイル・写し元が無いとき・一覧が空のとき・clone の外へ出る名前・写し先が symlink のとき・上書きと同じ・権限と後から足した行・まだ無い clone・文に中身が出ないこと・既定が `.env`）。判定表は `crates/agents-harness/tests/workers.rs` が、使い捨ての tmux サーバ（別のソケット）で、`start`・`workers add`・`restart --worker <番号> --closed`（と `--new`）で Worker の clone に `.env` が写ること・Organizer の `.env` に足した行が次の実行で届くこと・`--check` が書かないこと・無視されていない写し先を写さず理由を出すこと・空の一覧で写さないこと・配置が Worker を名指すときも tmuxp の前に写すこと・seed の `.gitignore` のままの clone で `start` が `.env` を写し、`.env.local` などは無視して `.env.example` は無視しないこと・目印の値が出力にもペインの画面にも再起動の記録にも出ないこと（0 件）を持つ。
- 出どころ: 2026-11-01。派生リポジトリの Organizer からの依頼（その派生リポジトリのユーザの決定は「全部写す」）と、このリポジトリのユーザの決定（機能を足す。既定は on）。設定のキーの名前・上書きの扱い・Worker が自分を再起動するときの扱いは Worker が決めた。

# harness start --web は ttyd の window を足す

- 症状（実測）: `harness start` で立ち上げた tmux のセッションを、ブラウザから操作する手段が無かった。Claude のペインは Remote Control で claude.ai/code やスマートフォンから操作できるが、Codex のペイン・dashboard（`watch` の window）・tmux 全体は、このマシンの端末からしか操作できない（ユーザの依頼、2026-11-02〜03）。
- 決定（4 つはユーザの決定、2026-11-03）:
  - オプションの名前は `--web`。`harness start --web` は、そのリポジトリの tmux のセッションに、ttyd（ブラウザから端末を開く道具）を動かす window `web` を足す。ttyd はそのセッションに attach する。セッションが既に在るときも、window `web` が無ければ足し、在れば足さない。ttyd は window の中のプロセスなので、window を閉じる・セッションを終わらせると ttyd も終わる。
  - ttyd はこのマシンの中（loopback の `127.0.0.1`）だけで待ち受ける。別の端末から開く経路（`tailscale serve`）はハーネスが設定しない。マシン全体の設定で、ユーザ向けの文書（docs/dashboard.md の「ブラウザから tmux のセッションを操作する」）に手順を書く。
  - ブラウザから attach したクライアントは window の大きさに関与しない（`tmux attach-session -f ignore-size`）。スマートフォンから操作しても、PC の側の表示を変えない。
  - ttyd はハーネスが宣言する道具（`.config/mise/conf.d/harness-tools.toml`）に入れない。`--web` を指定したときに、ハーネスが決めたバージョン（コードの定数。`aqua:tsl0922/ttyd` の 1.7.7）が入っているかを `mise where` で見て、入っていなければ `mise install` で入れる。mise の設定ファイル（ユーザのグローバルの設定・リポジトリの `.config/mise.toml` と `.config/mise/conf.d/`）は書かず、書くのは mise のインストールの置き場だけ。mise が無ければ入れ方を出して止める。
  - ttyd の起動の行は、`env -u TMUX -u TMUX_PANE <ttyd のフルパス> -i 127.0.0.1 -p <port> -W -O tmux [-L/-S …] attach-session -f ignore-size -t =<セッション名>`。`-W` はブラウザからの入力を許す。`-O` は別の origin からの WebSocket を拒否する。資格情報（`-c`）と URL の引数（`-a`）は渡さない（資格情報はコマンドラインに載ると `ps` に見える。`-a` は URL の文字をコマンドへ渡す）。`env -u TMUX` は、window が tmux のペインの中で動くので `TMUX` が設定されていて、入れ子の attach を tmux が拒否するため。起動係の `-L` / `-S` は中の `tmux` にも渡し、同じサーバに attach させる。
  - window は `tmux new-window -d -- <引数の並び>` で作る。引数ごとに分けて渡すので、シェルを通さず、引用符は要らない。tmux は `;` で終わる引数をコマンドの区切りとして読むので、そういう引数（セッション名など）は渡さずに止める。`-d` を付けるので、人が見ている window は変わらない。
  - port は設定 `[launch]` の `web_port`（既定 7681。既定値の正本は `crates/agents-harness/src/config/defaults.rs`）。リポジトリごとに変えられ、複数のリポジトリで `--web` を使うときにぶつからない。1〜65535 以外の値と、整数でない値・読めない設定は、既定値に倒さずに理由を出して止める。port を使っているプロセスが在れば（loopback に bind できなければ）、理由を出して止め、そのプロセスには触らない。セッションに window `web` が既に在るときは、port は ttyd 自身のものなので試さない。
  - 失敗してもできかけのセッションを残さないため、ttyd を使える状態にすること（入れること）と port を試すことは、tmuxp を動かす前に行う。まだ無いセッションに `--web` を付けたときは、tmuxp を `-d` で動かし、Worker を開いてから window を足し、attach する（`-d` を付けたときは attach しない）。配置が Worker のペインを名指す従来の形も同じ経路を通る。`--web` を付けない `harness start` のふるまいは変えない。window を足したあと、ttyd が待ち受けるのを最大 5 秒待ち、window が消えた（ttyd がすぐ終わった）ときは、その理由を出して止める。
  - `--check` は、足す window・ttyd の入り方（入っている・入れる・mise が無くて使えない）・port の状態・起動の行を出し、何も書かず、何も入れず、何も起動しない（`mise where` と `tmux list-windows` は読むだけで、port は bind してすぐ手放して試す）。このままでは起動しないとき（port が使われている・ttyd も mise も無い）は終了コード 1。
- 理由と却下した案:
  - `-i lo` で loopback に限る案: `lo` は interface の名前で、ttyd はその interface に付いた address に bind する。このマシンでは `ss -ltnp` が `10.255.255.254:<port>` を出し、`127.0.0.1` では待ち受けなかった。address の `127.0.0.1` を渡す。
  - `mise exec aqua:tsl0922/ttyd@1.7.7 -- ttyd …` で起動する案: このマシンの `exec_auto_install` は true で、`--check` の最中にも入れてしまう。`mise where` で読み、フルパスで起動する。
  - PATH の `ttyd` を使う案: バージョンを測れない（apt の候補は 1.7.4）。決めたバージョンを mise で入れる形で、使う道具を 1 つに決める。
  - `.config/mise/conf.d/harness-tools.toml` に宣言する案: `--web` を使わないリポジトリにも道具の導入が走る。ユーザの決定で、指定したときだけ入れる。
  - ttyd をペインのシェルに打ち込む案（tmuxp の配置に書く）: 配置は `--web` の有無を知らず、起動係は配置の `shell_command` を読まない。シェルを通すと引用符と `;` の扱いが要る。window を `new-window` の引数の並びで作る。
  - 認証を付ける案: 別の端末から開く経路は `tailscale serve`（tailnet の中だけ）で、ttyd 自身は loopback だけで待ち受けるため、ハーネスは資格情報を持たない。
- 測った条件: 2026-11-03、Ubuntu 24.04（WSL2）、ttyd 1.7.7（tsl0922/ttyd の Release の資産 `ttyd.x86_64`。mise 2026.10.17 の `aqua:tsl0922/ttyd` が入れると、実行ファイルの名前は `ttyd`）、tmux 3.4、tmuxp 1.74.0。`-i 127.0.0.1` で `ss -ltnp` は `127.0.0.1:<port>` だけを出し、`curl http://127.0.0.1:<port>/` は ttyd のページ（200）を返した。`-O` を付けた ttyd の `/ws` は、別の origin（`http://example.com`）の WebSocket の handshake を応答なしで閉じ、同じ origin（`http://127.0.0.1:<port>`）には 101 を返した（origin を付けない handshake も閉じた）。window を `kill-window` で閉じても、セッションを `kill-session` で終わらせても、ttyd のプロセスは残らず、port は解放された。`tmux new-window -- <引数の並び>` は、シェルを通さずに実行した。`TMUX` が設定されたペインで `tmux attach-session` を打つと「sessions should be nested with care, unset $TMUX to force」で拒否された。`mise where aqua:tsl0922/ttyd@1.7.7` は、入っていないと終了コード 1、`mise install` は設定ファイルを書かず（ユーザのグローバルの mise の設定ファイルの md5 が前後で同じ）、「installed but not activated」の警告を出した。tmux のセッションは使い捨てのソケット（`-L probe`）で測り、既存のセッションと port には触れていない。`tailscale serve` は、マシン全体の設定なので、このリポジトリでは打っていない。Organizer のマシン（Tailscale 1.104.4、2026-11-03）で、一般のユーザが `tailscale serve --bg --https=8443 http://127.0.0.1:7681` を打つと、終了コード 1 で「Access denied: serve config denied」と出た。`sudo` を付けるか、一度だけ `sudo tailscale set --operator=$USER` を打つと、`sudo` なしで設定できる（エラーの文面の案内による）。`sudo tailscale serve --bg --tls-terminated-tcp=8443 tcp://127.0.0.1:7681` で設定すると、`https://<tailnet の名前>:8443/` は 200 を返し、ttyd の `/ws` は、Origin が `https://<tailnet の名前>:8443` と同じなら 101 で通り、port の無い Origin・別の origin・Origin の無い接続は応答なしで閉じた。`--https=8443 http://127.0.0.1:7681` の形で、origin の照合が通るかは測れていない。
- 確認: 単体の表は `crates/agents-harness/src/start/web.rs`（window の起動の行に loopback・`-W`・`-O`・`ignore-size` が在り、資格情報と URL の引数が無いこと・socket の引数が中の `tmux` に渡ること・`;` で終わる引数を止めること・port の範囲・使われている port で理由を出すこと）と `crates/agents-harness/src/start.rs`（`--web` を読む例と読まない例の対: `--help` が先に効く・`--check` と並ぶ・tmuxp へ渡す引数と混ざらない・`--webx` のような似た引数は読まない）。判定表は `crates/agents-harness/tests/start/web.rs`。tmux は本物で、使い捨てのサーバ（ソケットは `TMUX_TMPDIR` で一時ディレクトリの下）に立て、mise と ttyd だけが偽物（呼ばれ方を書き残す script。偽の ttyd は `python3` で待ち受ける）。見ているのは、`--check` が何も書かず何も入れず、window・ttyd の入り方・port・起動の行を出すこと・window が在れば足さないと言うこと・セッション名が無いときと `;` で終わるセッション名のときに止まること・ttyd の window を足すこと（引数と、`TMUX` が渡らないこと）・window が在れば 2 回目は足さないこと・port が使われていれば止まり、持ち主のプロセスは動き続けること・mise で決めたバージョンを 1 回入れ、mise の設定ファイルを書かないこと・入れるのに失敗したら止まること・ttyd がすぐ終わる・待ち受けないときに理由を出すこと・まだ無いセッションを detached で組んで window を足すこと（本物の tmuxp）・`web_port` の範囲外と型違いで止まること。tmux か python3 か tmuxp が無いマシンでは、その表を回さず、そう言って通す。mise が無いときの表は、決まった置き場（`/usr/local/bin/mise`・`/usr/bin/mise`）に mise が在るマシンでも回さない。使い捨てのソケットの tmux（`-L probe`）と本物の ttyd で、上の測った条件の確認と、`harness start --web -d` が window を足し、ttyd が loopback の設定した port だけで待ち受けること、port を別のプロセスが使っているとセッションを作らずに理由を出して止まりそのプロセスが動き続けること、ttyd が無い状態で打つと決めたバージョンが入り mise の設定ファイルが変わらないことを手で見た。
- 出どころ: 2026-11-02〜03、Organizer のセッションでのユーザとの会話（tmux をウェブから操作する手段の質問から、`harness start --web` の依頼と 4 つの決定まで）。起動の行の細部（`-i` に address を渡すこと・`env -u TMUX`・`new-window` の引数の並び・`mise where` で読むこと・待ち受けを待つこと）は Worker が決めた。

# 新しく始める Codex が信頼の画面で止まったことを workers add と restart が出力に出す

- 症状（実測）: 2026-11-03、別のリポジトリの Organizer の報告（harness v2.29.0・codex-cli 0.166.0）。`workers add --agent codex` で足した Worker 3 の codex は、新しい clone で「Trust this folder?」と「Hooks need review」の画面に続けて止まり、最初のプロンプトが走らなかった。`workers add` は「足した」で終わり、止まっていることは出さなかった。Organizer は `harness sessions` に載るのを待つ間に `tmux capture-pane` で気づき、ユーザに 2 回確認して、ペインへキーを送って進めた。
- 決定（ユーザ、2026-11-03）: 「検出して、Organizer が答える」。
  - `workers add --agent codex` と、Organizer が打つ `restart --pane` / `--worker` の `--new`・`--closed` は、ペインを起動した後に `tmux capture-pane` で画面を最大 45 秒、1 秒ごとに読む。フォルダの信頼の見出し（`Trust this folder?`）か hook の信頼の見出し（`Hooks need review`）が見えたらペイン id と画面の名前を出力に出して終わる。最初のプロンプトが走った印（`esc to interrupt`・`Worked for `）が見えたら、通ったと出して終わる。どちらも見えないまま 45 秒たったら、画面を読むよう出す。終了コードは変えない（ペインは起動している）。
  - `restart` は、再起動の前のペインの `pane_pid` を控え、それが変わってから読む。`respawn-pane -k` が新しいシェルを起動するまでの画面は、古いエージェントのもの。`--resume`・自分のペインの再起動・`--check` は見ない。続ける再起動は最初のプロンプトを渡さず、通った印が出ないので、45 秒を無駄に待つことになる。自分のペインの再起動は、見る側のプロセスが終わる。
  - 照合するのは見出しだけにする。選択肢の文面はバージョンで違う（下の測定）。
  - 入力欄（`Ask Codex to do anything`）が見えても通った印にしない。入力欄はフォルダの画面の約 1 秒前に描かれる（下の測定）。
  - ハーネスが作った Worker の clone の画面には、Organizer が答えて進めてよい、という常の許可を Organizer の役割文（「Codex の信頼の画面」）に書く。送る前と後に `tmux capture-pane` で読む。フォルダの画面は `Enter`、hook の画面は `Down` で `›` が `2. Trust all and continue` に移ったことを読んでから `Enter`。Escape と `3. Continue without trusting` は送らない。
- 理由と却下した案:
  - 信頼は Codex 自身がユーザの Codex の設定に書き、ハーネスは書かない、という決定（multi-agent.md の Codex の節）を変えない。
  - 検出して知らせるだけの案: 毎回、ユーザかその確認が要る。
  - `--dangerously-bypass-hook-trust` で hook の信頼を外す案: フォルダの信頼の画面は残る。hook が確認無しに sandbox の外で動く。この Issue では起動していない（Claude Code の分類器が止める）。
  - ハーネスが ユーザの Codex の設定 に信頼を書く案: 決定を変える。hook の信頼の hash の形は公開されていない。
  - 起動の引数でフォルダの信頼を与える案: 信頼の記録の無いディレクトリで `-c 'projects."<dir>".trust_level="trusted"'` を付けても、画面は出た（別のリポジトリの報告の測定）。
- 測った条件: 2026-11-03、codex-cli 0.166.0・tmux 3.4・WSL2。使い捨ての git のディレクトリ（`.codex/hooks.json` に、このリポジトリの `.agents/hooks.json` の写しを置く）と、使い捨ての tmux サーバ（`-L`）。`codex 'wait'` を打つと、約 2 秒で起動の絵と入力欄（`Ask Codex to do anything`）が描かれ、約 3 秒でフォルダの画面に替わった。フォルダの画面の 2 つ目の選択肢は `Back to Agent Command Center` で、報告の `Quit` ではなかった。`1` のキーでは選べず、`Enter` で `1. Trust and continue` が選ばれ、続けて hook の画面（`2 hooks are new or changed.`）が出た。`›` は `1. Review hooks` から始まり、`Down` で `2. Trust all and continue` に移り、`Enter` で最初のプロンプトが走った（`Working (…• esc to interrupt)`、のち `Worked for 3s`）。別のディレクトリで `Escape` を送ると hook の信頼を書かずに進んだ（ユーザの Codex の設定 に `hooks.state` が増えない）。`Enter` を送った分は ユーザの Codex の設定 に `[projects."<dir>"] trust_level = "trusted"`、`Trust all` の分は `[hooks.state.…] trusted_hash` が書かれた。測定のために書かれた行は、測定の後に消した。
- 確認: 単体の表は `crates/agents-harness/src/workers/trust.rs`（2 つの画面の見出し・選択肢の文面が違う画面・起動の絵・走っているプロンプトを対で持つ）。結合の表は `crates/agents-harness/tests/workers.rs` の 2 つで、使い捨ての tmux サーバと模擬の codex が画面を描く: `add` が 3 つの画面（フォルダ・hook・走っているプロンプト）で言うことと、Claude の `add` が Codex の画面で止まったと言わず、自分の確認を見て通ったと言うこと（Claude の件は下の決定）、`restart --worker N --new` が再起動した後の画面（古い画面でなく）を読むこと。
- 残り: dashboard の新規は、今の決定の範囲に含めていない。`restart --resume` は、バージョンアップ後の hook の信頼し直し（multi-agent.md の Codex の節）で止まりうるが、見ない。
- 変更（ユーザ、2026-11-08）: 2026-11-03 の決定（Organizer が常に答えてよい）を、「Organizer は、ユーザの承認を得てから答える」に改める。上の決定のうち、検出して出力に出すこと・ハーネスが答えず信頼を書かないこと・測った条件は変えない。
  - 理由（実測）: 2026-11-08、別のリポジトリの Organizer の報告（harness 2.32.0・Claude Code v2.1.319、Organizer は auto mode）。Claude の確認の画面では、`Down` は通り `❯` が移ったが、確定の `Enter` が、分類器に `[Consent Given For The User]` の理由で止められた。Organizer が答える確定は、ユーザの代わりの同意と判定される。Codex の信頼の画面は、今回の測定に無い。同じ形の確定なので、同じ手順に揃える。
  - 手順: Organizer は、ペイン id・画面の見出し・clone のパス（hook の画面は hook の数も）を示して、AskUserQuestion でユーザの承認を得てから、今の手順で答える。承認の後も分類器が止めたときは、言い換えて送り直さず、ユーザに、ペインで押す操作（打つ `tmux send-keys` のコマンドと、`›` の位置）を示して頼む。手順は Organizer の役割文（「Codex の信頼の画面」）に書く。
  - 変えないもの: ハーネスは信頼を書かない。画面を出さなくする設定や許可の規則も足さない。
  - 残り: 承認の後に分類器が `Enter` を通すかは測っていない。次に新しい clone を用意したときの実運用で分かる。この決定の完了の条件にしない。
- 出どころ: 2026-11-03、別のリポジトリの Organizer の報告と、agents-harness の Organizer の会話でのユーザの決定。

# 新しく始める Claude がフォルダの信頼の確認で止まったことを workers add と restart が出力に出す

- 症状（実測）: 2026-11-03、Organizer が `workers add` を 3 回打った（Claude Code v2.1.317）。clone が既に在った Worker 2 つは入力欄まで進んだ。clone を origin から新しく用意した Worker は、フォルダの信頼の確認（以前の版の見出し `Quick safety check`・`No, exit` / `Yes, I trust this folder`）で止まった。`workers add` の出力は「足した」で終わり、止まったことは出さなかった。`workers list` はその Worker を「エージェントなし」と出した。Organizer は、ペインの画面を読むまで気づかなかった。
- 決定（ユーザ、2026-11-03。役割文への記載はユーザ本人が同日、実装の Worker のペインで了承）: ハーネスが作った Worker の clone の、この Claude の確認には、Organizer が常に答えてよい。ハーネスは検出して出力に出すだけで、答えず、信頼も書かない。画面を出さなくする設定や許可の規則は足さない。
  - `workers add`（Claude）と、Organizer が打つ `restart --worker` の `--new`・`--closed` は、Codex の信頼の画面と同じ形（上の決定）でペインを最大 45 秒読み、見出し（以前の版の `Quick safety check`。今の見出しは下の 2026-12-28 の変更）が見えたらペイン id つきで出して終わる。起動の表示（`Claude Code v`）が見えたら、通ったと出して終わる。どちらも見えないまま 45 秒たったら、画面を読むよう出す。終了コードは変えない。`--resume`・自分のペインの再起動・`--check` は見ない（続ける再起動は、確認を通った後の clone で動く）。
  - 照合するのは見出しの最初の語（以前の版の `Quick safety check`）だけにする。質問の全文は、狭いペインでは折り返す。選択肢の文面は照合しない。
  - Codex と違い、確認の前に入力欄や起動の表示は描かれないので、起動の表示を通った印にしてよい。最初のプロンプトは渡さない（Claude の Worker には最初のプロンプトが無い）。
  - 答え方は Organizer の役割文の「Claude のフォルダの信頼の確認」に書く: 送る前に画面と clone の置き場を読む・`Down` で `❯` が `Yes, I trust this folder` に移ったことを読んでから `Enter`・送った後に入力欄を読む・文面が違えば送らずユーザに聞く。`Enter` だけでは最初の選択肢 `No, exit` が選ばれ、Claude Code が終わる。
- 理由と却下した案:
  - 画面を出さなくする案（clone の `.claude/settings.json` や許可の規則で信頼を与える・信頼を書く）: 信頼は Claude Code 自身が記録する、という分担を変える。確認はユーザの安全のための画面なので、ハーネスが外さない。
  - 検出して知らせるだけの案（Organizer の答えを決めない）: 毎回、ユーザの確認が要る。
- 測った条件: 2026-11-03、Claude Code v2.1.317・tmux 3.4・WSL2。使い捨ての tmux サーバ（`-L`）で、信頼していないディレクトリ（`.claude/settings.json` に `permissions.allow` を 1 つ置いた git のディレクトリ）に `claude` を起動すると、幅 100 の画面に、以前の版の文面の `Accessing workspace:`・`Quick safety check: Is this a project you created or one you trust? …`・`⚠ This folder pre-approves 1 tool permission in .claude/settings.json:`・`❯ No, exit`・`Yes, I trust this folder`・`Enter to confirm · Esc to cancel` が出た。質問の文は 3 行に折り返した。0.2 秒ごとに 6 秒読み、起動の表示（`Claude Code v2.1.317`）がこの確認と同じ画面に出たことは無かった。信頼している clone では、約 3 秒で起動の表示・空の入力欄（`❯`）・下の行（`auto mode on …`）が描かれた。どちらも選択肢には答えず、使い捨てのサーバごと終わらせたので、信頼は記録していない。
- 確認: 単体の表は `crates/agents-harness/src/workers/trust.rs`（Claude の確認・狭いペインで折り返した確認を見つける例と、通った後の画面・走っているプロンプト・空の画面・Codex の画面を見つけない例を対で持つ。起動の表示が通った印になる例と、確認が出ている間はならない例）。結合の表は 3 つで、模擬の claude が画面を描く。`crates/agents-harness/tests/workers.rs` の 2 つは、`add` が確認と起動の表示で言うことと、`restart --worker N --new` が再起動した後の画面を読むこと。`crates/agents-harness/tests/restart.rs` の 1 つは、同じ確認を描く Worker の claude に対して、`--new` は止まったと言い、`--resume` はペインを読まず何も言わない、の対（`--resume` でも読む形に変えると落ちる）。
- 残り: dashboard の新規は、Codex の決定と同じく、範囲に含めていない。
- 変更（ユーザ、2026-11-08）: 2026-11-03 の決定（Organizer が常に答えてよい）を、「Organizer は、ユーザの承認を得てから答える」に改める。上の決定のうち、検出して出力に出すこと・ハーネスが答えず信頼を書かないこと・測った条件は変えない。
  - 理由（実測）: 2026-11-08、別のリポジトリの Organizer の報告（harness 2.32.0・Claude Code v2.1.319、Organizer は auto mode）。Claude の確認の画面では、`Down` は通り `❯` が移ったが、確定の `Enter` が、分類器に `[Consent Given For The User]` の理由で止められた。Organizer が答える確定は、ユーザの代わりの同意と判定される。Codex の信頼の画面にも、同じ形の手順を当てる（上の Codex の決定）。
  - 手順: Organizer は、ペイン id・画面の見出し・clone のパス（と `permissions.allow` の数）を示して、AskUserQuestion でユーザの承認を得てから、今の手順で答える。承認の後も分類器が止めたときは、言い換えて送り直さず、ユーザに、ペインで押す操作（打つ `tmux send-keys` のコマンドと、`❯` の位置）を示して頼む。手順は Organizer の役割文（「Claude のフォルダの信頼の確認」）に書く。
  - 変えないもの: ハーネスは信頼を書かない。画面を出さなくする設定や許可の規則も足さない。
  - 残り: 承認の後に分類器が `Enter` を通すかは測っていない。次に新しい clone を用意したときの実運用で分かる。この決定の完了の条件にしない。
- 変更（2026-12-28）: Claude Code 2.1.358 は確認の画面の文面を変えた。見出しを 2 つ照合し、Organizer の確認の手順を画面に合わせる。ハーネスが画面に答えず信頼を書かないことと、Organizer がユーザの承認を得てから答えること（2026-11-08）は変えない。
  - 症状（実測、2026-12-28、Claude Code 2.1.358）: 見出しは `Trust this folder?` で、以前の版の `Quick safety check` と `Accessing workspace:` の行は出ない。パスは見出しの次に出る。`This folder pre-approves …` の行は、`permissions.allow` が 5 個のディレクトリでも、35 個の clone でも出なかった。選択肢 `No, exit` / `Yes, I trust this folder` と `❯` の初めの位置は変わらない。直す前の `classify` は、この画面の標本に None を返した（このとき `workers add` が 45 秒待って、確認も起動の表示も現れなかったと出すことは、コードから読んだ）。
  - 決定:
    - Claude のペインでは、`Trust this folder?` と以前の版の `Quick safety check` のどちらの見出しが見えても、確認で止まったと出す。出力には、見えた方の見出しを書く。
    - Organizer は、見出し・選択肢と `❯` の位置・パスを画面で確認する。許可の数は clone の `.claude/settings.json` の `permissions.allow` から数え、画面に数の行が無いときは、ファイルから数えた値だと添えてユーザに示す。行が出る版では、これまでどおり画面の数と照らす。
    - 新しい見出しは、Codex のフォルダの画面の見出しと同じ文字列になった。コードは起動したエージェントで分け、Organizer は選択肢で確認する。`Enter` だけを送ると、Claude Code は終わり、Codex はフォルダを信頼する。
  - 理由と却下した案:
    - 選択肢の文面も照合して 2 つの画面を分ける案: コードは、自分が起動したエージェントを知っている。選択肢の文面は版で変わる（上の Codex の決定）。
    - 数の行が無い画面も文面の不一致として、ユーザに聞くだけにする案: 2.1.358 では毎回不一致になり、ユーザが承認しても Organizer が答えられない。
  - 測った条件: 2026-12-28、Claude Code 2.1.358・tmux 3.4・WSL2、docs/host-measurement.md の隔離した環境（代わりの API）。幅 19・29・82・100 の画面に同じ見出しが出た（19 では `Trust this` / `folder?` に折り返し、パスは `│ ` の後ろで折り返した。29 でも長いパスは折り返した）。起動から 0.2 秒ごとに 40 回読み、起動の表示が確認と同じ画面に出たことは無かった。`Down` で `❯` が `Yes, I trust this folder` に移り、続く `Enter` で起動の表示と入力欄が出た。`Enter` だけでは Claude Code が終わった（`Claude Code didn't start because this folder isn't trusted.`）。
  - 確認: 単体の表（`crates/agents-harness/src/workers/trust.rs`）は、標本 `crates/agents-harness/tests/host_screens/claude/2.1.358/` の確認（100 桁・19 桁）が確認で起動の表示ではないこと、同じ版の起動の表示が起動の表示で確認ではないこと、見出しを変えた画面が当たらないことと、以前の版の標本を対で持つ。結合の表（`crates/agents-harness/tests/workers.rs`）は、`add` が新旧の画面で、`restart --worker N --new` が新しい画面で止まったと言うことを見る。隔離した環境で、`harness init` したリポジトリの `workers add` と `restart --worker 3 --new` が、どちらも約 1.6 秒でペイン id つきで止まったと出した。
- 出どころ: 2026-11-03、Organizer の実測と、同じ日のユーザの決定。2026-12-28 の変更は、同じ日の Organizer の実測。

# harness start は init していないリポジトリで端末なら init を聞き端末でなければ止まる

- 症状（実測）: 2026-11-08、ユーザの報告。新しく作ったリポジトリで `harness start` を打つと、`.agents/harness/tmuxp.yaml` が無いと言って止まり、tmux が立ち上がらなかった。続けて、init の直後に `harness start` を打ったとき（別のリポジトリのユーザの報告）は、origin に役割文がまだ無いので、Worker の clone を 2 つ作った後で、役割文を持たない clone として止まった。
  - 再現（使い捨てのリポジトリ・harness 2.31.0）: `git init` しただけの置き場で `harness start --check` を打つと、同じ文で終了コード 1 で止まる。`harness init` は `.agents/harness/tmuxp.yaml` を含む 21 ファイルを置く（`--dry` と実際の実行の両方で確認）ので、init が置き忘れているのではなく、init していないリポジトリが止まっていた。init 済みで commit も push もしていないリポジトリでは、その clone の `start --check` は通り、origin から作る Worker の clone が、置いたファイルを持たない。
- 決定（ユーザ、2026-11-08。Organizer が選択肢を示して聞いた）:
  - init していないリポジトリ（配置も、バージョンの固定も、届けたファイルの置き場も無い）で、端末から打ったとき: `harness init` を実行するかを聞く。はいなら init を実行し、`harness start` を新しい process で同じ引数で打ち直す。init が 1 つの process の中で設定を読んだあとに書くので、同じ process で続けると古い設定で立ち上がるため（実測: 続けると、init が置いた設定を「無い」と警告した）。start がリポジトリへ書くのは、この init だけ。
  - 端末でない・いいえ・`--check` のときは、状態に合わせた文で止まる。init していなければ `harness init`（書くものは `--dry` で先に見られる。言語は `--language`）、init 済みで配置だけが無ければ `harness sync`。同梱の配置だけでは起動しない。
  - init の後の Worker の clone: これから作る Worker の clone（既に在る clone には触らない）に、Organizer の clone で HEAD に無いハーネスのファイルを写す。範囲は、`.agents/harness/harness-pin.toml` の届けた一覧・`.config/agent-harness-template.toml` に記録した seed（AGENTS.md・README など。ユーザが決めた）・固定と設定のファイル（`.agents/harness/harness-pin.toml`・記録・バージョンの固定・`.claude/settings.json`）。シンボリックリンクはリンクのまま写す。ユーザ自身の stage 済みのファイルは対象にしない。写したパスは、その clone の `.git/info/exclude` に書く（ユーザが決めた）。
  - 未 commit の警告: ハーネスのファイルが HEAD と 1 つでも違えば、`harness start` が毎回、tmux を起動する前に標準エラー出力へ出す（`--check` の出力にも同じ行を出す。終了コードは変えない）。件数・先頭の 3 件・commit して push するまで origin と既に在る clone には無いこと、写した clone を言う。
- 理由と却下した案:
  - 同梱の配置で起動する案（役割文も guard の配線も持たない Organizer になる）と、その組み合わせ（端末でなければ同梱の配置で起動する）: 保護が効かない状態を成功に見せる。ユーザが選ばなかった。
  - 写し方の実測（git のみ・使い捨てのリポジトリ）: Organizer が同じパスのファイルを commit して push した後に、Worker の clone が同じパスのファイルを持っているとき、`git pull --ff-only` は、追跡していないファイルだと止まり（`untracked working tree files would be overwritten by merge`）、stage 済みで中身が同じなら通り、stage 済みで中身が違うと止まり、`.git/info/exclude` に書いた untracked は中身が違っても通ってファイルが置き換わる。stage して持たせる案は、中身が違うと pull が止まり、Worker が誤って commit する危険もある。exclude にすると、追跡に移ったあとも行が残るが、追跡したファイルには効かない。副作用は、その間 Worker の `git status` にファイルが出ないこと。
  - git だけの実測に出なかった例外（実物の流れで見つけた）: 写した seed の `.gitignore` が `!log/.gitkeep` の行で `log/.gitkeep` を見える形に保つ。`.gitignore` の行は `.git/info/exclude` に勝つので、そのファイルは追跡していないものとして出て、後の `git pull --ff-only` を止めた（`untracked working tree files would be overwritten`）。写した後で clone の `git status` を見て、追跡していないものとして出るパスは、写しを取り戻す（置き場所取りの空のファイルで、Organizer の commit が持ってくる）。
  - origin に役割文が無ければ clone を作る前に止める案: 一度作ったが、ユーザが「Worker の clone に写して持たせる」方針に替えたので取り下げた。
  - Organizer のパスから clone する案: commit 済みの内容しか写らず、init が置いた stage 済みのファイルは持たない。
- 測った条件: 2026-11-08、使い捨ての tmux サーバ（`-S`）・隔離した HOME・PATH に偽の mise（最新の Release は起動しているバージョンと同じ）と偽の tmuxp・本物の mise と Claude と Codex は起動していない。端末で `harness start -d` を打ち、`[y/N]` に `y` を答えると、init が走り（43 ファイルを stage）、`harness start` が新しい process で打ち直され、Worker の clone 2 つが origin から作られて 43 件の警告が出た。Worker の clone の `git status` は空で、Organizer が commit して push した後の `git pull --ff-only` が通り、役割文・シンボリックリンク・seed・`log/.gitkeep` が追跡に移った。
- 確認: 単体の表は `crates/agents-harness/src/start/uninitialized.rs`（端末・`--check`・はい・いいえ・空・入力の終わり・init の失敗を対で持つ）と `crates/agents-harness/src/start/uncommitted/tests.rs`（HEAD と違うファイルの見つけ方・シンボリックリンクと seed の写し・exclude・実際の git の pull が止まらないこと・exclude の行の退避・警告の文面）。結合の表は `crates/agents-harness/tests/start.rs` の 2 つ: init していないリポジトリが `harness init` を言って止まり（`--check` も）、固定が在れば `harness sync` を言うこと。未 commit のファイルが新しい clone に写り、警告が出て、commit すれば出なくなり、既に在る clone には写さないこと。変異（exclude を書かない・既に在る clone にも写す・HEAD に無いものだけに絞らない・exclude で隠せない写しを取り戻さない）は、どれも落ちる。
- 残り: `harness workers add` が用意する Worker の clone への写しは、この決定の範囲に入れていない（起動の後に足す clone は、origin から作る形のまま）。端末の答えを動かす結合の試験は、試験に端末が無いので持たない（判定は単体の表、実物の端末は上の測定）。
- 出どころ: 2026-11-08、ユーザの報告と、Organizer の会話でのユーザの決定。

# init と start は .gitignore に無視されたハーネスの配線を見つけて止める

- 症状（実測）: 2026-11-09、ユーザの報告（v2.34.0）。新しいリポジトリ（`.gitignore` は `.claude/`・`.env`・`.DS_Store` の 3 行）で `harness start` を打つと、init を聞かれ、はいと答えた後に init が終了コード 1 で終わって起動しなかった。init の `git add` が、`.gitignore` の `.claude/` に無視された `.claude/settings.json` と `.claude/skills` で失敗した。ユーザが Worker の clone を消して打ち直すと起動したが、新しい Worker の clone には `.claude/` が無く、Worker の Claude は guard の hook も許可の規則も無いまま動いていた。
  - 原因 1: `.gitignore` が無視したファイルは、init が stage せず、commit もされない。init は stage できなかったので終了コード 1 で終わり、start はその終了コードだけで止まっていた。
  - 原因 2: `start` が新しい Worker の clone へ写すファイルは `git status` で探す。`git status` は無視されたパスを出さない（実測）ので、無視された配線は、未 commit のファイルとして見つからず、写されなかった。
  - 通常の場合（無視されていない・stage 済みで未 commit）は、配線は写る: `.claude/settings.json` は固定の一覧に、`.claude/skills` と `.codex/hooks.json`（シンボリックリンク）は届けた一覧に入り、リンクの先の `.agents/hooks.json` と `.agents/skills/` も届けた一覧に入る。結合の試験（`crates/agents-harness/tests/start/wiring.rs`）で、リンクをリンクのまま新しい clone に写すことを固定した。
- 決定（ユーザ、2026-11-09。Organizer が選択肢と実測を示して聞いた）:
  - 派生リポジトリの `.gitignore` がハーネスの配線を無視しているとき、init は何かを書く前に止まる。どの `.gitignore` のどの行がどのファイルを無視しているか、そのままでは他の clone に guard が届かないこと、`git add -f` では越えないことを言い、直す行を示す。端末のときは、示した行を y/N で聞き、はいなら init が `.gitignore` を直して続ける。端末でないとき・いいえ・`--dry` のときは、行ごとの直し方を示して止める（終了コード 1）。
  - 直した後に、配線が無視されなくなったことを `git check-ignore` で確かめてから続ける。直しても無視されたままなら止める。
  - start は、配線が無視されている間は Worker の clone を作らず、tmux も起動しない（`--check` も同じ文で止まる）。start は `.gitignore` を書き換えない（聞くのは init だけ）。
  - init が終了コード 1 で終わっても、起動に要るもの（配置・役割文・配線が在り、配線が無視されていない）が揃っていれば、start は続けて立ち上げる。seed の衝突のような起動に関わらない失敗は、init が出した文の後に 1 行の警告で示す。揃っていなければ、これまでどおり init の終了コードで止まる。
  - 既に在る Worker の clone が、Organizer の clone に在る配線（`.claude/settings.json`・`.claude/skills`・`.codex/hooks.json`）を持たないときは、役割文を持たない clone と同じ扱いで、tmux を起動せずに止まる（`--check` は件数を出して終了コード 1）。直し方は、その clone で `git pull --ff-only` を打つこと。
- 直し方の形（実測）: `.claude/` のようにディレクトリを除外する行は、その後に、配線のパスを `!` で含め直す例外の行（`.claude/settings.json` に対する行）を足しても効かない（git は、除外したディレクトリの中のファイルを後から含められない）。`.claude/*` に書き換えてから `!` の行を足すと効き、`.claude/settings.local.json` のような他のファイルは無視されたまま残る。そのため、ディレクトリを除外する行は `<dir>/*` に書き換え、`.gitignore` の末尾に例外の行を足す。それ以外の行（`*.json` など）は、末尾に例外の行を足すだけ。例外の行を末尾に足すのは、同じファイルの後ろの行が、パスをまた無視することを避けるため。リポジトリの `.gitignore` の外（`.git/info/exclude`・全体の設定）の行が無視しているときは、ルートの `.gitignore` の末尾に、含め直す行・除外し直す行・例外の行を足す（`.gitignore` の行はそれらより優先される）。サブディレクトリの `.gitignore` の行は、そのファイルの相対で直す。書き換える行は、git が報告したパターンがその行に在るときだけ書き換える（間に変わったファイルを壊さない）。`.gitignore` は stage も commit もしない。
- 見つけ方: `git check-ignore -v -z --stdin` を Organizer の clone で 1 回走らせる。追跡済みのパスは報告されない（追跡したファイルは他の clone に届く）。否定の行（`!…`）に一致したパスは通ると読み、除く。パスの上のディレクトリも尋ね、除外されていれば、そのディレクトリを除外する行を、書き換える行として使う（`/*` で終わる行は、末尾の空の名前に一致して報告されるが中身だけを除外するので、ディレクトリの除外として扱わない）。範囲は、配線（`.claude/settings.json`・ホストの入口のリンク）・役割文・配置・バージョンの固定とその記録・届けたファイルの一覧のうち文書を除くもの。init は置こうとするパスを、start は在るパスを調べる。ハーネスのリポジトリ自身では調べない。git が答えられないときは、調べずに通す。Worker の clone では調べない（`start` が写したパスを、その clone の `.git/info/exclude` に持つので、全部が無視と出る）。
- 理由と却下した案:
  - `git add -f` で越える案: `.gitignore` を書いた人の意図を黙って破る。ユーザが選ばなかった。
  - 例外の行だけを足す案: ディレクトリを除外する行では効かない（上の実測）ので、書き換えを含める。
  - 終了コードが 1 のときに常に止める案（以前の形）: seed の衝突のように起動に関わらない失敗でも、起動できる状態のリポジトリを止める。起動に要るものを調べて分ける。
- seed の衝突の再現（2026-11-09、使い捨てのリポジトリ）: `.gitignore` に基点が無いとき（seed のどのバージョンとも一致しない）、マージを選ぶと、双方が全体の追加として衝突し、結果は 1 つの塊になる。衝突は `.claude/` の行に限らない。配線の無視は、init が書く前に止めるので、衝突の文は変えない（配線を言う必要が無い）。
- 測った条件: 2026-11-09、使い捨ての tmux サーバ（`-S`）・隔離した HOME と mise の置き場（`MISE_OFFLINE=1`。mise は置き場を閉じたもので、固定したバージョンの置き場にはビルドした実行ファイルへのリンクを置く）・偽の tmuxp・origin は使い捨ての bare リポジトリ。本物の Claude と Codex は起動していない。`.gitignore` が `.claude/` の 1 行（ほか `.env`・`.DS_Store`）のリポジトリで、端末から `harness start -d` を打つと、init を聞き、はいと答えると、`.claude/` の行・無視されたファイル・直し方（`.claude/*` に書き換え、`.claude/settings.json` と `.claude/skills` の例外の行を足す）を出して [y/N] を聞いた。いいえと答えると、`.gitignore` は変わらず終了コード 1 で止まった。打ち直してはいとはいと答えると、`.gitignore` が `.claude/*` と 2 つの例外の行になり、init が続き、`.gitignore` の seed で基点が無いと聞かれ、マージを選ぶと衝突して終了コード 1 で終わったが、start は「起動に要るものは揃っているので、続けて立ち上げる」と言って Worker の clone 2 つを作り、tmuxp を起動した。2 つの clone に `.claude/settings.json` と `.claude/skills`（リンク）が在り、続く `harness start --check` は終了コード 0。
- 確認: 単体の表は `crates/agents-harness/src/ignored/tests.rs`（行の種類ごとの見つけ方・追跡済みを報告しないこと・出した行を実際の git で当てると通ること・サブディレクトリの `.gitignore`・質問の答え・直しても無視されたままのとき・間に変わった行を書き換えないこと）・`crates/agents-harness/src/start/wiring/tests.rs`（init が失敗した後に起動できる状態かの判定）・`crates/agents-harness/src/start/uninitialized.rs`（init が失敗しても起動できる状態なら打ち直し、そうでなければ止まること）。結合の表は `crates/agents-harness/tests/start/wiring.rs`（無視された配線で start と `--check` が止まり、効く例外では止まらないこと・無視されていない配線がリンクごと新しい clone に写ること・配線を持たない既存の clone を見つけること）と `crates/agents-harness/tests/init_ignored.rs`（init が何も書かずに止まること）。
- 残り: `harness workers add` が用意する clone には、未 commit のファイルも、`core.hooksPath`（git の設定で、ファイルではない）も渡していない。start が作る Worker の clone にも `core.hooksPath` は渡らない。start が止める場面で端末の答えを聞くことは、していない（聞くのは init だけ）。init の端末の答えを動かす結合の試験は、試験に端末が無いので持たない（判定は `settle` の単体の表、実物の端末は上の測定）。
- 出どころ: 2026-11-09、ユーザの報告と、Organizer の会話でのユーザの決定。

# harness stop はエージェントを穏やかに終わらせてから tmux のセッションを閉じる

- 要望（ユーザ、2026-11-09）: `harness start` の対になる停止のコマンドが無い。start が作ったセッションを終わらせるには、各ペインのエージェントを人が 1 つずつ終わらせ、tmux のセッションを手で閉じていた。
- 決定（ユーザ、2026-11-09）:
  - 範囲: 打った clone のリポジトリの tmux セッション（start が作ったもの）全体。Organizer・Worker・watch・web（ttyd）の window を含む。clone は消さない。
  - 安全: エージェントが busy か waiting のとき、または clone に commit していない変更か、どの remote にも無い commit があるときは、該当するペインと理由を示して何もしない（`harness workers remove` と同じ判定。`--check` でも）。`--force` を付ければ終わらせる（変更は clone に残る）。
  - 終わらせ方: 各エージェントに終了の操作を送り、会話の記録が書かれて終わるのを待ってから（一定時間で打ち切る）tmux のセッションを閉じる。次の `harness start` の後に `--resume` で会話を続けられる。
  - 打つ場所: Organizer のペイン（セッションの中）から打ったときは、他を終わらせた後、終わらせることを tmux サーバに渡して自分のペインも閉じる（restart と同じ渡し方）。端末（セッションの外）からも打てる。
- 実装で決めたこと（Issue が「決めて記録する」とした項目）:
  - セッションの特定: 配置の `session_name`（start が読むのと同じ。環境変数を展開する）で、`TMUX` が指すサーバか、`-L` / `-S` が選ぶサーバ（start と同じ引数）から探す。配置が `session_name` を持たなければ、起動係が組むセッションが決まらないので止まる。
  - セッションが無いとき: 何もせず、セッションの名前とサーバを理由に出して終了コード 1。打ち間違い（別のリポジトリ・別のサーバ）の知らせを兼ねるので、0 にしない。
  - 打ち切り: 30 秒。実測では idle の Claude は 0.5 秒、背景の作業があり終了の確認を出す Claude は 3.4 秒、Codex は 2 秒未満で終わる。
  - 打ち切った後: 何も kill せず、セッションを残し、終わらなかったペインを出して終了コード 1。もう一度 `harness stop` を打つと、終わったものを除いて続ける。kill する案は、穏やかに終わらせる試みが通らなかった相手（確認の画面で止まっているなど）を、会話の記録が書き切れたか分からないまま終わらせるので採らない。例外は Organizer のペイン自身で、tmux サーバへ渡した後は打ち切りを知らせる側が居ないので、最後のコマンドがセッションを閉じる（下）。
  - Worker のペインから打つこと: 止める。セッション全体を閉じられるのは Organizer のペインと、セッションの外の端末だけ（`workers add` と `remove` と同じ役割の確認）。
  - 役割の無いペイン（watch・web など）: エージェントを終わらせる手順の対象にせず、セッションを閉じるときに終わる。
  - Codex の共有の daemon（`codex app-server`）は、複数のリポジトリが使うので、終わらせない。ペインの端末の Codex だけを終わらせる。
- 終わらせるキー（Claude Code 2.1.319・Codex 0.167.0・tmux 3.4、2026-11-09、隔離した HOME で測定）:
  - 送る列は、`Escape`、0.5 秒、`Ctrl-C` を 0.3 秒おきに 3 回。Claude と Codex で同じ。`Escape` は走っている回を止め、許可の確認を取り消す。`Ctrl-C` の最初が送っていない入力を消し、次からが終わらせる（Codex は空の入力なら最初で終わり、残りはシェルに届く）。
  - 会話の記録: Claude は終わるときに `claude --resume <id>` の行を出し、記録に、送った回とその結果が残る。Codex は `codex resume <id>` の行を出す。busy の Codex に `Escape` の後 0.5 秒で `Ctrl-C` を送ると、記録の末尾は `turn_aborted`（interrupted）で、終わった後に記録は伸びなかった（24 秒見た）。Codex は端末を終えても daemon で作業を続ける（`Disconnected from this task. Any running work continues.`）ので、busy の Codex に `Ctrl-C` だけを送ると、メニュー（Cancel task・Run in background・Exit）が開き、`Escape` なしでは作業が残る。`Escape` を先に送るのはそのため。
  - 再送: 背景の作業がある Claude は、終了の確認（Exit and stop tasks・Move to background and exit・Stay）を出し、既定の答えの `Enter` が作業を止めて終わる。居るあいだ `Enter` を 2 秒おきに送る。`Escape` はこの確認を取り消すので、再送しない。Codex は `Escape` と `Ctrl-C` を 2 秒おきに再送する（メニューの既定の答えの `Enter` は作業を取り消して残るので送らない）。
  - 測った全体（`harness stop --force`、状態ごとに 1 つのペイン。Claude は idle・入力途中の 1 行・入力途中の複数行・応答中・許可の確認で待つ・背景の作業あり、Codex は idle・入力途中の 1 行・複数行・応答中）: すべて終了コード 0 でセッションが閉じた。Claude は背景の作業ありの 4.6 秒、ほかは 1.6 秒。Codex は 2.5 秒。Codex の許可の確認で待つ状態は測っていない（確認を出す設定で起動していない）。
- 却下した案:
  - `/exit` を打つ案: 入力欄に送っていない文があると、それに繋がって 1 つのメッセージとして送られる（実測: `partial text` と `/exit` が `partial text/exit` として送られた）。応答中は、次の指示として待ち行列に入るおそれがある（応答中の `/exit` は実測では直ちに終わったが、入力途中と両立しないので採らない）。
  - `Ctrl-C` だけを送る案: 許可の確認では効かず（実測）、busy の Codex ではメニューが開く。
  - `kill-session` だけで閉じる案: エージェントがシェルごと SIGHUP を受ける。restart はこの形で、会話の記録が逐次書かれることに頼っている。stop は、終わるときの行と、記録の末尾が整うことを取る。
  - restart の `respawn-pane -k` を使い回す案: restart は終わらせるのでなく再起動で、穏やかな終わらせ方を持たない。使い回すのは、止める判定（`workers remove` と同じ）と、tmux サーバへ渡す形。
- Organizer のペインから打つとき: エージェントはこの道具の親なので、待っているあいだは終わらせられず、この道具はエージェントと一緒に終わる。ほかのエージェントを先に終わらせ（打ち切りで残れば、自分のペインには触れずに止まる）、その後で、tmux サーバが後で走らせるコマンド（`run-shell -b -d <秒> -C`。小数の秒を受ける。tmux 3.4 で実測）を渡す。最初のキーまで 3 秒、再送は 3 秒おきに 2 回、最後にセッションを閉じるまで 12 秒。最後の閉じるコマンドは、エージェントが終わっていても終わっていなくても走る（打ち切りを知らせる側がもう居ない）。実測（隔離した Claude の Organizer と Worker、Worker は応答中で `--force`）: Worker が終わり、Organizer のペインは最初のキーで終わり、セッションは打ってから 18 秒で閉じた。Organizer の記録には、`harness stop` の呼び出しと結果の全文が残り、続く回は中断（`Escape`）として記録され、`claude --resume` で会話が続いた。
- 状態は pid で読む: `harness sessions` の読みは、セッションのペインを既定の tmux サーバから引くので、`-L` / `-S` で選んだサーバのペインの行は、ペインでは見つからない。stop はエージェントの pid で行を引く。
- 残り: `harness stop` を `.claude/settings.json` の許可の規則（`permissions.allow`）に載せていない（届く配線の変更は別）。Codex の Organizer が自分のペインから打つ場合は、Codex の sandbox が tmux のソケットに届かないので、sandbox の外で打つ（restart と同じ）。Codex の許可の確認で待つ状態は測っていない。
- 確認: 単体の表は `crates/agents-harness/src/stop/end/tests.rs`（送るキーと順・再送のキーがエージェントで違うこと・打ち切りで残るもの・終わったものを待たないこと）・`crates/agents-harness/src/stop/own/tests.rs`（Organizer のペインを tmux サーバへ渡す列）・`crates/agents-harness/src/stop/members/tests.rs`（busy・waiting・状態を読めない・未 commit・remote に無い commit が止め、idle で clean なら止めないこと。打ったペインの状態は見ないこと）・`crates/agents-harness/src/stop/tests.rs`（引数）。結合の表は `crates/agents-harness/tests/stop.rs`（使い捨ての tmux サーバと模擬のエージェント: 止める 3 つと `--force`・`--check` が何もしないこと・セッションが無いこと・セッションの中から打つと自分を最後に終わらせること・Worker のペインから打てないこと・終わらないエージェントを残すこと）。
- 出どころ: 2026-11-09、ユーザの要望と、Organizer の会話でのユーザの決定。

# watch は idle で遅れたセッションを会話を続けて再起動する

- 症状（実測）: 2026-11-06、導入済みの `claude` は 2.1.318。Worker 2 と Worker 4 は idle で、バージョンは 2.1.317 のまま、起動から 2 日たっていた。`harness watch` は CLI の新しい Release を入れる（`[watch] tools_auto_update`）が、動いているセッションは起動時のバージョンのまま残り、新しくするには人が dashboard の `restart` を押すか `harness restart --resume` を打つ必要があった。
- 決定（ユーザ、2026-11-06）: `harness watch` が、idle のセッションを、CLI の更新があるときに会話を続けて再起動する。Claude と Codex の両方を対象にし、設定 `[watch] sessions_auto_restart` で切り替え、既定で有効にする。`--once` は再起動しない。
  - 再起動する条件は全部を満たすこと。状態が `idle` ちょうど（`busy`・`waiting`・`shell`・読めない `?` は含めない）。`MIN_IDLE_SECONDS`（300 秒）以上 idle。起動時のバージョンが導入済みより `Behind` ちょうど（導入済みより新しい prerelease や、順位をつけられないバージョンは再起動しない。再起動すると古いバージョンへ動くため）。watcher 自身のセッションでない。会話の id が分かる。この watch のリポジトリのセッション（その clone と、隣の Worker の clone `<名前><番号>`。git の最初の commit が同じもの）。tmux のペインに居る。
  - 再起動は dashboard の `restart` と同じ仕組み（`session_actions::restart_session_by`）を通す。2 つ目の仕組みは作らない。記録の `by_role` は `watch`（人が押した再起動は `dashboard`）。再起動する直前に行を読み直し、その間に busy になったセッションは停止しない。
  - 再起動が失われるものを、再起動の前に確認して、あるときは見送る（見送る理由はイベントログに、同じ理由を 1 回だけ出し、60 秒おきに見直す）。入力欄に文がある（`tmux capture-pane -e -p` で読む。薄い属性の見本の文は数えない）・入力欄を読めない・保留のメッセージがある・役割が無く、起動時のフラグが再起動の resume の行に載らない・役割が無くて argv を読めない（`/proc` の無い OS）・ペインに居ない。
  - 同じ会話を、同じ導入済みのバージョンで 2 度は再起動しない。鍵は（CLI・会話の id・導入済みのバージョン）で、pid を含めない。再起動すると pid が変わり、再起動の後も遅れて読めるセッションが繰り返し再起動されるのを防ぐため。再起動に失敗した場合も確定する。導入済みのバージョンがさらに進めば、また対象になる。
  - 別のリポジトリのセッションは、理由を出さずに確定する。リポジトリごとに watch が動くと、同じセッションを複数の watch が再起動する。別のリポジトリの Worker は、そのリポジトリの Organizer が扱う。
  - CLI の更新（`tools_auto_update`）が走っている間と、打った操作・clone の群の作業が走っている間は、再起動しない。更新の途中で再起動すると、更新がそこまでに書いた方の実行ファイルで戻る。
  - 導入済みのバージョンは、CLI のバージョンの欄（`[watch] tools`）の読みを使う。`tools` が false のときは何も再起動しない。読みは最大 10 分おき（tools の読み手の TTL）と、watch が CLI を更新した直後で、CLI が watch の外で自分を更新すると、気づくまでに最大 10 分、その後に idle 5 分の遅れがある（測定: 実行ファイルの symlink を付け替えて 2 分以上、watch は新しいバージョンを読まなかった）。
  - 起動時のフラグ（モデル・effort・advisor・`--remote-control`）: 役割のあるセッションは、動いている argv から使い回す。役割のないセッションは、resume の選択だけが argv にあるときだけ再起動する。`--remote-control` を argv に持たなくても、ユーザの設定（この機械では `remoteControlAtStartup` が true）が起動時に Remote Control を有効にするので、フラグなしの再起動でも保たれる（使い捨てのサーバの最初のセッションは、フラグなしで Remote Control の欄と `bridgeSessionId` を持った）。会話の途中で `/rc` などを切り替えた状態は argv に無く、測っていない。
  - Codex の再起動は、今までの行（`codex update` の次に、会話の lock が放れるまで待つ行）を通る。その行は変えない。
- 理由と却下した案:
  - 5 分: ターンを終えたばかりのセッションは、数分のうちに次のメッセージを受ける見込みが一番高い（Organizer が報告に答える・人が出力を読んで打つ）。そのときの再起動は、その作業を断ち切る。短すぎる値（0〜60 秒）は却下した。長くすると遅れの期間が延びるだけなので、5 分を最初の値にし、測って直す。設定のキーは足さず、定数にした。
  - 入力欄の文を捨てる案: 入力欄の文は再起動で消える（測定の節）。人が書いている途中の文を捨てるのは、バージョンが 1 つ遅れている損より大きい。
  - 役割の無いセッションのフラグを、実行している argv から使い回す案: 今の `launch_for` は、役割の無い行の再起動に、行の resume の行をそのまま使い、argv は使い回さない。dashboard の人の操作ではそれでよい（人が押した判断）が、自動では、モデル・effort・advisor・`--remote-control` を黙って失う。見送って理由を出す形にした。resume の選択（`-r`・`--resume`・`-c`・`--continue`・Codex の `resume <id>`）だけが argv に在るセッションは再起動する。
  - 画面を読めないときは再起動する案: 分からないことは、文を捨ててよい理由にならない。見送る。
  - Codex の行の `version` は、rollout の先頭の `session_meta` の `cli_version`（thread を作ったバージョンで、resume しても書き直されない）でなく、動いているプロセスのバージョンにした。`/proc/<pid>/exe --version`（動かしている実行ファイルそのもの。更新がコマンド名の指すファイルを取り替えた後も、プロセスのバージョンを出す）を、セッションを読む thread で、端末の `codex` のプロセスごとに最初に見たときに 1 度だけ実行する（codex-cli 0.167.0 で約 15 ミリ秒、上限 3 秒）。dashboard の VER の欄・`harness sessions` のバージョンの欄・自動の再起動の判定は、同じ値を読む。読めない（実行ファイルを走らせられない・バージョンを出さない）ときは None で、遅れているとは数えない。`/proc` の無い OS（macOS）では、Codex の読み手がもともと行を作らない（rollout を開いているプロセスを `/proc` から見つける）ので、行もバージョンも無い。`harness sessions --json` の Codex の行の `version` の意味が、thread を作ったバージョンから動いているバージョンに変わった。Claude の行は変えていない。
  - 実物の確認（codex-cli 0.166.0 と 0.167.0、2026-11-06 18:00〜18:05、使い捨ての tmux サーバと、`HOME`・`CODEX_HOME`・`TMUX_TMPDIR` を替えた `env -i` の環境、認証のファイルの写しの `refresh_token` を無効な値に替えたもの、`-m gpt-6-luna`、prompt は `ok` の 1 往復）: 0.166.0 で thread を作った直後は、`harness sessions` と `harness watch --once --json` が `0.166.0` を出した。その process を終え、0.167.0 で `codex resume <会話の id>` した後は、どちらも `0.167.0` を出し、rollout の `session_meta` は 1 つ、`cli_version` は `0.166.0` のままだった。測定の前後で、ユーザの Claude の設定のファイルと、Codex の設定と認証のファイルの sha256 は同じで、ユーザのホームの `.codex/tmp/arg0-linux` のディレクトリの数も 2 のまま増えなかった。終わった後、tmux のサーバ・隔離した `CODEX_HOME` の常駐の daemon・認証の写しを消した。
  - 実行ファイルを走らせると、Codex は起動のたびに `$CODEX_HOME/tmp/arg0-linux/codex-arg0…` を作る（`--version` でも。codex-cli 0.167.0 で測った。ユーザのホームの `.codex/tmp/arg0-linux` に残る）。セッションの読み手がユーザのホームに書かないように、`--version` は専用の空の `CODEX_HOME`（一時ディレクトリで、終わったら消す）で走らせる。一時ディレクトリの下では Codex は補助のディレクトリを作らず、標準エラー出力に警告を出すだけで、標準出力はバージョンだけだった。この書き込みは、判定表（`once_with_the_pull_on_reports_what_would_come_in_and_changes_nothing`、`HOME` に書かれたファイルを数える）が、測定中の実物の Codex を読んだときに見つけた。
- 測った条件: 2026-11-06、Claude Code 2.1.317 と 2.1.318・codex-cli 0.165.0 と 0.166.0・tmux 3.4・WSL2。使い捨ての tmux サーバ（`-L`）で、無関係な git のリポジトリを作業ディレクトリにして、`harness watch` を動かした。導入済みの CLI の切り替えは、PATH の先頭の `claude` の symlink を 2.1.317 から 2.1.318 の実行ファイルに付け替え、`codex` は版を選ぶ小さな script で、`codex update` は何もせず終わるようにした（共有の導入先を書かないため）。サーバの shell は `bash --norc` にした（利用者の shell の設定が PATH の先頭を入れ替えるため）。
  - `idle` は入力欄の文を知らない: 入力欄に書きかけの文があるセッションも `idle` と読め、再起動（SIGTERM の後に `--resume`）すると空の欄で戻った。Codex も、書きかけの文があるとき `idle` と読めた（再起動の後の欄は測っていない）。
  - 背景の `sleep` を `run_in_background` で走らせている間と、Monitor が走っている間は、状態が `shell` と読め、終わると `idle` に戻った。`idle` だけで足りる。subagent が走っている間も測った（Claude Code 2.1.318、`--model haiku --allowedTools 'Bash(sleep:*)'` で起動、2026-11-06）: 背景の subagent（`run_in_background`）を起動してターンを終えた状態で、subagent が `sleep 100` の背景の shell を持つ間は `shell`、Read だけで動く間（ペインの下に `Waiting for 1 background agent to finish`）は `busy` のままで、`idle` と読めた時間は無かった。subagent が終わって結果を受け取るターンの後に初めて `idle` になった。背景の subagent を失う再起動は、`idle` だけで防げる。
  - 役割の無いセッション: `claude --model haiku --effort low` で起動し `claude --resume <id>` で再開すると、effort は `medium` で戻った（フラグは失われる）。見送る根拠。
  - 画面の標本: Claude Code は最後の 2 本の罫線の間（`❯` で始まる行）が入力欄で、空のときは `❯` と no-break space だけ。Codex は `›` の行で、空のときは薄い属性（`ESC[2m`）の `Ask Codex to do anything` を描き、打った文は薄くない。標本は判定表に入れてある。
  - 名前を付けて起動したセッション（`--name`。Worker と Organizer はこの形）は、入力欄の上の罫線に名前が入る（`─…─ ESC[39m ESC[38;5;244mproj-worker-84300de6 ESC[39m ─`）。下の罫線は `─` だけ。全部が `─` の行だけを罫線とすると、上の罫線を見つけられず入力欄を読めない（実物の Worker が「画面から入力欄を読めない」で再起動の対象から外れた）。`─` が 10 以上続き、空白で挟んだ名前と最後の `─` が付く行も罫線とする。名前の入った空の欄と文のある欄を、実物の標本で判定表に入れた。Codex の入力欄は罫線を使わず `›` の行なので、名前の影響を受けない。
  - Claude の `/model` は、使い捨てのサーバの中でも、利用者の Claude の設定（ホームの下の .claude の settings.json）の `model` を既定として保存した（「saved as your default for new sessions」）。測定のために利用者の設定を書き換えたので、打たない。会話の途中の `/model` と `/effort` の変更が、再起動の後に argv から戻るかは測っていない。役割のあるセッションは argv を使い回すので、argv に無い変更は失われうる。
- 実物の結果（上の条件）:
  - Claude・役割あり（`AGENT_ROLE=worker`・`--model haiku`）: 5 分 idle になった時点で再起動され、会話の id・ペイン・`--model haiku` が同じで、バージョンが 2.1.318 になった。入力欄に文を残したセッションは見送られ（理由が 1 度だけ出た）、文を消して 60 秒以内に再起動された（`--model haiku --effort low` が保たれた）。
  - Claude・役割なし・フラグなし（`claude`）: `claude --resume <id>` で再起動され、会話の id とペインが同じで、バージョンが 2.1.318 になった。`--model haiku --effort low` で起動した役割なしのセッションは、再起動されず、失うフラグの名前が出た。
  - Codex・役割あり: 5 分 idle になった時点で、`codex update` と会話の lock を待つ行を通って再起動され、同じ thread の会話がそのまま戻り、ペインが同じで、起動時のフラグ（`-c model_reasoning_effort=low` など）が保たれ、実行ファイルが 0.166.0 になった。rollout の `cli_version` は 0.165.0 のまま。process が 0.166.0 で rollout が 0.165.0 のセッションは、新しく起動した watch に再起動されなかった。
  - 別のリポジトリ: 同じマシンに別のリポジトリの idle で遅れたセッション（Worker 4、起動から 2 日、2.1.317）が居る状態で、使い捨てのサーバで動かした watch はそれを再起動せず、イベントにも出さなかった。
  - 再起動で変わったもの: セッションの pid と、`started` と、Claude の派生した名前（`repo-87` → `repo-6e`。役割つきで起動したセッションの名前は会話の id から決まるので変わらない見込みだが、測っていない）。
- 失われるもの: 入力欄の文（在る間は見送る）・古いプロセスの背景の shell・monitor・subagent（動いている間は `idle` でないので再起動しない）・notify_when_idle の予約・保留のメッセージを届ける hook（新しいプロセスは最初のターンが終わるまで始めない。保留のメッセージが在る間は見送る）。守れないもの: 再起動の前後の数秒に送られたメッセージ。再起動の直後から新しいプロセスが起動するまでの数秒は、ペインが `idle` でないと読まれうるので、`harness message send` が打たずに保留にし、届ける hook が無い、という順になると、宛先が最初のターンを終えるまで保留のままになる。この窓は測っていない（保留がある間は見送るので、再起動の前に在った保留は守る）。
- 確認: 単体の表は `crates/agents-harness/src/watch/core/sessions/auto_restart/`（対象を選ぶ表は idle・遅れ・鍵の落ちる例と落ちない例を対で持つ。入力欄・フラグ・保留を見る表は、実物の画面の標本を含む）と `crates/agents-harness/src/watch/cli/auto_restart/tests.rs`（範囲・設定 off・busy・未読・別のリポジトリ・ペインに居ない）。tmux の記録は `crates/agents-harness/src/watch/cli/session_actions.rs` の表が `by_role` を見る。`--once` は `AutoRestart` を作らない。
- 残り: 実物の測定は、ホームの .claude と .codex を共有し、信頼したディレクトリの記録（Claude はホームの .claude.json、Codex はホームの .codex の config.toml）と会話の記録を書く。
- 出どころ: 2026-11-06、ユーザの決定と、同じ日の Organizer の実測。

# 起動コマンドにエージェントを起動する行を持つペインは再起動しない

- 症状（実測）: 2026-11-06 21:48:26 JST、ある派生リポジトリ（harness 2.32.0、tmux 3.4、Linux（WSL2））で、watch の自動の再起動が Organizer のペインを再起動した後、Organizer が `AGENT_ROLE` を持たなくなり、ハーネスが打ち込んだ起動の行が新しい claude の入力欄に文として残った。ペインの起動コマンドは `zsh -ic "claude -r … --append-system-prompt \"$(cat …)\"; exec zsh"` で、ユーザが `tmux respawn-pane -k -t %1 -e AGENT_ROLE=organizer <そのコマンド>` で起動したもの。
  - 再起動は `respawn-pane -k -t <ペイン> -c <置き場>` をコマンド無しで渡し、続けて起動の行を `send-keys` で打つ。コマンド無しの `respawn-pane` は、ペインを作った（か最後に respawn した）ときのコマンドを実行し直す。そのとき `respawn-pane` の `-e` で渡した環境は付かない。だから、最初に動いたのはペインの起動コマンドの `claude` で、`AGENT_ROLE` が無く、打ち込んだ行はその新しい claude の入力欄に入った。
  - 再現（2026-11-08 11:54〜11:55 JST、変更前の harness 2.32.0。使い捨ての tmux サーバと、`HOME`・`CODEX_HOME`・`TMUX_TMPDIR` を替えた `env -i` の環境、Claude Code 2.1.319、`--model haiku`）: `respawn-pane -k -e AGENT_ROLE=organizer 'zsh -ic "claude …; exec zsh"'` で起動した Organizer のペインで、claude の Bash に `harness restart --resume` を打たせた。再起動の後、ペインの根は `zsh -ic claude …`（起動コマンドの実行し直し）で、その下の claude の `/proc/<pid>/environ` に `AGENT_ROLE` が無く（再起動の前は在った）、入力欄に `AGENT_ROLE=organizer claude … --resume <会話の id> --append-system-prompt "$(cat …)"` が残っていた。
  - 同じ測定で、`new-session -e AGENT_ROLE=organizer` で作ったペインは `AGENT_ROLE` が再起動の後も在った。`-e` は、`new-session` ではセッションの環境に入り、`respawn-pane` ではそのときの 1 回だけ付くため。派生リポジトリの形（`respawn-pane -e`）を再現するには、`respawn-pane -e` で起動する。
  - tmux 3.4 の実測（使い捨てのサーバ）: `#{pane_start_command}` は、コマンド無しで開いたペインでは空、`zsh` 1 語では `zsh`、1 つの文字列で渡したコマンドでは全体を二重引用符で囲み中の `"`・`\`・`$` を `\` で逃がした文字列（`"zsh -ic \"sleep 600; exec zsh\""`）、語で渡したコマンドでは語ごとの形（`zsh -ic "claude -r 0123; exec zsh"`）になった。コマンド無しの `respawn-pane -k` は起動コマンドを実行し直し（`pane_current_command` が `sleep` になった）、シェルを渡した `respawn-pane -k` は `pane_start_command` をそのシェルに替えた。
- 決定: ペインの起動コマンドが `claude` か `codex` を起動する行を含むとき、再起動は何も停止せずに理由を出して止まる。4 つの経路（自分のペイン・Organizer からの再起動・dashboard の `restart`・watch の自動の再起動）が同じふるまいになる。
  - 判定は `crates/agents-harness/src/restart/start_command.rs` の `launches_agent`（文字列だけを読む純粋な関数）。起動コマンドを `pyshlex::split` で語に分け、プログラムの位置（先頭・`;`・`&&`・`|`・`(` の後。`NAME=値`・`env`・`exec`・`command`・`nohup`・`time`・`sudo`・`nice`・`builtin` とその後のオプションを飛ばした先）の語の basename が `claude` か `codex` なら起動する行とする。シェルの `-c`（`-ic`・`-lc` も）が取る文字列と、空白を含む語は、中を同じ規則で読む（4 段まで）。tmux が 1 つの文字列で渡したコマンドを引用符つきの 1 語で出すので、その形も同じ規則で読める。
  - 止める場所は `restart::record::tmux_args`。4 つの経路は全部、列をここで組むので、起動コマンドを引数に取って `Result` を返す形にし、入口をここに 1 つにした。経路ごとに確認を足す形は、経路を足すと確認が抜ける。起動コマンドは `Tmux::pane_start_command`（`display-message -p '#{pane_start_command}'`）で読む。読めないときと空のときは、止めない（今まで動いていた形）。
  - 理由の文は、ペイン・起動コマンド・原因・作り直し方（`tmux respawn-pane -k -t <ペイン> <シェル>` でペインを対話シェルで起動し直し、起動の行を打つ）を出し、自分のペイン・Organizer・dashboard の経路は、再起動が打つはずだった起動の行も出す（作り直したペインに手で打てる）。`--check` も同じ文面で止まる。
  - watch の自動の再起動は、`check`（`crates/agents-harness/src/watch/core/sessions/auto_restart/gates.rs`）に `Hold::StartCommand` を足し、再起動の前に見送る。ほかの見送りと同じく、理由をイベントログに 1 度だけ出し、60 秒おきに見直す（確定しない）。ペインが作り直された後は、次の見直しで再起動する。再起動の中の断りだけにすると、確定してしまい、ペインを作り直しても、導入済みのバージョンがさらに進むまで再起動されない。
  - 起動コマンドが無いペイン（`harness start` の配置は tmuxp が既定のシェルへ行を打つ）・素のシェル（`zsh`・`/usr/bin/zsh -l`・`bash --norc`）・シェルで終わる包み（`env FOO=1 zsh -i`・`direnv exec . zsh`）・エージェントの名前を含むだけの語（`cd ~/work/claude && exec zsh`・`vim claude.md`・`echo codex`・`tail -f /tmp/claude.log`）は、今までどおり再起動できる。
- 理由と却下した案:
  - 起動コマンドを対話シェルに替えて再起動する案（`respawn-pane -k <シェル>` を渡す）: 派生リポジトリのペインも再起動できる。却下した理由は 3 つ。人の居ない watch が、ユーザが組んだペインの起動コマンドを黙って書き換える（`pane_start_command` が永続的に替わる。実測）。起動コマンドが持っていた環境・作業ディレクトリ・包み（`env`・`direnv` など）が失われる。どのシェルを使うかを、tmux の `default-shell`（ユーザの `default-command` を通らない）か起動コマンドの語から決める必要があり、ユーザの使うシェルと食い違う。ユーザがペインを作り直す 1 回の手間のほうが、書き換えの危険より小さい。
  - 素のシェルでないものを全部止める案: 今、再起動できる包み（`env FOO=1 zsh`・`direnv exec . zsh`）も止めるので、起動コマンドが対話シェルのペインの再起動が変わる。止める対象は、症状の形（エージェントを起動する行）に限る。
  - 検出せず、文書で警告する案: 自動の再起動が、ユーザの知らない所で入力欄に行を残す。機械で止められるので、止める。
  - 起動を script の中に隠すコマンド（`bash -c "$(cat launcher)"`）は、文字列から見えず、止めない。このペインは、これまでどおり再起動して、同じ症状が出うる。見つけるには、ペインの中の子プロセスを見る必要があり、読む範囲が広がるので、今は読まない。
- 実物の結果（上の条件。2026-11-08、隔離した環境、変更後の harness の作業ツリー。`respawn-pane -k -e AGENT_ROLE=organizer 'zsh -ic "claude …; exec zsh"'` で起動した Organizer のペイン）:
  - 自分のペイン: 11:55:24 に claude の Bash に `harness restart --resume` を打たせた。終了コード 1 で、上の理由が出て、11:55:54 に claude の pid は同じ、`AGENT_ROLE` は在り、ペインの記録（`@agents-harness-restart`）は書かれず、入力欄は空のままだった。`--resume --check` も同じ文面で止まり、理由の末尾に起動の行（`AGENT_ROLE=organizer claude … --resume <会話の id> --append-system-prompt "$(cat …)"`）が出た。
  - 理由の手順どおり、`tmux respawn-pane -k -t <ペイン> sh` でペインを起動し直し、出た起動の行を打った後（`pane_start_command` は `sh`）、11:57 に同じ `harness restart --resume` を打たせたら再起動し、claude の pid が替わり、`AGENT_ROLE=organizer` が在り、記録が書かれ、入力欄は空だった。
  - watch の自動の再起動: 古い claude（2.1.318）を上の形のペインで起動し、導入済みを 2.1.319 に切り替えた（PATH の先頭の `claude` の symlink を付け替えた）後、隔離した環境で `harness watch` を動かした。11:59:23 に起動し、12:03:47（idle が 5 分に達した直後）にイベントログへ「導入済みの 2.1.319 より古いが、ペイン %0 の起動コマンド（…）がエージェントを起動する行を含むので再起動しない」が出た。12:04:00 に claude の pid は同じ、`AGENT_ROLE` は在り、記録は書かれていなかった。
  - 測定の前後で、ユーザの `~/.claude/settings.json`・`~/.codex/config.toml`・`~/.codex/auth.json` の sha256 は同じ。`~/.claude.json`・`~/.codex/config.toml`・両方の `history.jsonl` に測定のパスの行は無い。`claude auth status` は `loggedIn: true`、`codex login status` は `Logged in using ChatGPT`。終わった後、tmux のサーバ・隔離したディレクトリ・変更前のビルドを消した。Codex は起動していない（Codex の起動の行 `codex resume …` の形は判定表で見る）。ハーネスが開く Worker のペインは、`crates/agents-harness/src/workers/spawn.rs` が `split-window`・`new-window` にコマンドを渡さず、起動の行を `send-keys` で打つので、起動コマンドは無く、止まらない。
- 失われるもの・限界: 起動コマンドを `claude` 以外の名前の wrapper（独自の script）で起動するペインは止まらない。ペインを作り直す手間（Organizer のペインでは、会話は `--resume` で続けられる）が、その形のペインを持つユーザに残る。手でペインを起動するユーザには、`src/agents_harness/docs/multi-agent.md` の「起動の形」に、止まる形と直し方を書いた。
- 確認: 判定表は `crates/agents-harness/src/restart/start_command.rs`（落ちる例は実測の 派生リポジトリの形の文字列・語の形・`env`・パス・`bash -lc`・Codex・入れ子、落ちない例は空・素のシェル・包み・名前を含む語・隠した script・閉じない引用符。理由に名前と起動コマンドが入ること）、`crates/agents-harness/src/restart/record.rs`（`tmux_args` が起動コマンドの形で列を組まない）、`crates/agents-harness/src/watch/core/sessions/auto_restart/gates.rs` と `crates/agents-harness/src/watch/cli/auto_restart/tests.rs`（見送りで、理由を 1 度言い、再起動を呼ばず、確定しない）、`crates/agents-harness/src/watch/cli/session_actions.rs`（実際の tmux で、dashboard の経路が何も停止せず記録も書かない）、`crates/agents-harness/tests/restart.rs`（実際の tmux で、自分のペインと Organizer の経路が止まり、エージェントが動き続け、記録が無い。落ちない例は起動コマンドが無いペインの既存の再起動）。`tmux_args` の確認を外すと、`crates/agents-harness/src/restart/record.rs`・`crates/agents-harness/src/watch/cli/session_actions.rs`・`crates/agents-harness/tests/restart.rs`（自分と Organizer の 2 件）の表が落ちる（実際に外して確認した）。`crates/agents-harness/src/watch/core/sessions/auto_restart/gates.rs` と `crates/agents-harness/src/watch/cli/auto_restart/tests.rs` の表は、関門 `check` を直接見るので、この確認を外しても落ちない。
- 出どころ: 2026-11-08、派生リポジトリの Organizer の報告（v2.32.0 の watch の自動の再起動の後に `AGENT_ROLE` が消えた）と、agents-harness の Organizer の確認、Worker の設計と測定。

# 作業中の担当を持つ clone の新しい会話には担当を言う最初の入力を渡す

- 症状（実測）: 作業中の担当を持つ Worker が `harness restart --new` で自分のセッションを新しくすると、新しいセッションは最初のターンが始まらないまま入力を待った（2026-11-11、Claude Code 2.1.322、Worker 4）。10:39 に Issue を割り当て、割り当ての文に「会話が長ければ `restart --new` で新しくしてよい」と書いた。Worker は `restart --new` を打ち、新しいセッションの SessionStart の hook は担当の文を context に入れたが、入力欄は空のままだった。11:10 に watch が「報告しないまま 30 分以上 idle」を知らせ、Organizer が 13:17 にメッセージを送って初めて着手した。約 2 時間半、何も進まなかった。SessionStart の hook の出力は context に入るだけでターンを始めず、割り当てのメッセージは前のセッションが読み済みで、新しいセッションには届かない。
- 決定:
  - 作業中（`Working`: 割り当てた後・報告を差し戻した後）の担当を持つ Worker の clone で新しい会話を始める再起動の起動の行に、最初の入力を足す。対象は `restart --new` と `--closed`（自分のペインでも、Organizer が打つ `--worker` と `--pane` でも）。起動の行を組む `launch_line_with`（`launch_line` は最初の入力なしの形）が、会話を続けないとき（会話の id が空のとき）だけ使う。Claude には、役割文の `--append-system-prompt "$(cat …)"` の後ろの最後の位置引数として渡す。値を複数取るフラグ（`--add-dir`）に食われない位置で、`claude [options] [prompt]` の位置引数はターンを始める。Codex には、何もしない最初のプロンプト（→ [新しく始める Codex には最初のプロンプトを渡す](#新しく始める-codex-には最初のプロンプトを渡す)）の代わりに渡す。最初のターンが作業をし、rollout もできるため。
  - 入力は担当の記録（`harness tasks` の記録を頭から読んだ今の担当）から作る。clone の名前・Issue を言い、`harness tasks brief` で割り当て（差し戻しの後は差し戻しも）の内容を読ませる。メッセージの id は言わない（`restart --new` の後の新しい会話は会話の識別子が変わり、前の会話宛ての割り当てのメッセージを `harness message read` で読めないため。→ [担当の割り当ての文は harness tasks brief で読み直す](./tasks.md#担当の割り当ての文は-harness-tasks-brief-で読み直す)）。読めないとき（メッセージが置き場から消えている・メッセージで伝えていない）のために、「読めなければ、担当の Issue を読む」を入れる。Issue の読み方は書かない（名札が GitHub の番号とは限らない）。着手の条件に従って自分から着手し、終えたら commit して push してから `harness tasks report` で報告する、までを言う。コマンドの形は SessionStart の担当の文と同じ（`harness` の名前の形）。
  - 人が書いた文（メッセージの本文・着手条件・差し戻しの理由）は入力に入れない。長さと、端末に働く文字を、コマンドの行へ入れないため。入力に入れる語（clone の名前・Issue の名札）も、文字・数字・`-`・`_`・`.`・`#`・`/` だけを残す。入力の全体は、起動の行に入るときに `pyshlex::quote` で 1 語に包む。
  - 担当の記録から読んだ担当に、割り当てのメッセージの id と、直近の差し戻しのメッセージの id を持たせる（`harness tasks brief` が読む。記録の形は変えない。`assigned` と `rejected` が既に `message` を持つ）。新しい割り当ては両方をやり直す。
  - 動いている claude の argv を使い回すときは、役割文のフラグの値の直後に在る位置引数（前の会話の最初の入力）を、役割文と一緒に外す。外さないと、前の入力が使い回すフラグとして新しい行に残り、再起動のたびに入力が 1 つずつ増え、新しいセッションが古い入力を読んだ（実測、2026-11-11、隔離した環境の実物の Claude で、3 回続けて `restart --new` を打つと argv に前の入力が 3 つ並んだ）。起動の行は入力を役割文の直後に置くので、その位置の 1 つだけを外す。役割文より前に在る位置引数（手で打った `claude "…"`）は、今までどおり使い回す。
  - 付けない場面: `--resume`（会話が続くので、会話が持っている）・watch の自動の再起動と dashboard の操作（どちらも必ず会話を続ける）・`workers add` と `start` が開く新しい Worker（担当が無い）。担当が無い・報告済み・終了・記録を読めないときは、今までの起動の行のまま（Claude は最初の入力なし、Codex は「起動の確認」）。記録を 1 回読むだけで、読めなければ今までの行になるので、`restart` を止めない。
- 理由と却下した案: 位置引数なら、ターンの始まりが起動の行の中で決まり、待つ相手が要らない。Codex は既に同じ形（最後の位置引数）で最初のプロンプトを渡している。却下した案:
  - 起動の後に、`harness` を送り主とするメッセージを新しいセッションへ送る: 新しいセッションが idle になるまで待つ必要がある。Codex は最初のターンまで rollout が無く送れず、信頼の確認の画面が出ているときは、通知の 1 行の Enter がその既定の選択肢を確定する（→ [新しく始める Codex には最初のプロンプトを渡す](#新しく始める-codex-には最初のプロンプトを渡す)）。待つ相手が居なくなる経路が増える。
  - 起動の後に `tmux send-keys` で入力を打つ: 画面の読み取りが要り、信頼の確認の画面に Enter が届く。
  - SessionStart の hook の文を強くする: hook の出力はターンを始めない。
  - 割り当てのメッセージの本文を入力にそのまま入れる: 長さと端末に働く文字のため。本文は、新しいセッションが `harness tasks brief` で読む。
  - メッセージの id を言って `harness message read` で読ませる: 新しい会話は宛先でないので読めない（実測）。`message read` に例外を足す形は、メッセージの規則を担当のためだけに 2 つにするので採らない（→ [担当の割り当ての文は harness tasks brief で読み直す](./tasks.md#担当の割り当ての文は-harness-tasks-brief-で読み直す)）。
- 確認: 判定表は、起動の行の単体（新しい Claude は役割文の後ろの最後の引数に入力を持つ・新しい Codex は何もしない最初のプロンプトの代わりに持つ・続ける行は渡されても持たない・渡さなければ今までの行）と、入力の単体（作業中は持ち、`harness tasks brief` を言う・メッセージの id を持たない・Issue を読むことを言う・報告済みと終了は持たない・制御文字と引用符と空白が入らない・人が書いた理由が入らない）、記録の単体（割り当てと差し戻しの id を持ち、後の差し戻しが置き換え、新しい割り当てがやり直す）、結合（使い捨ての tmux サーバで、担当が無いと付かず、`--record-only` で記録した作業中の担当があると、Organizer が打つ `--worker 2 --new --check` と Worker が自分のペインで打つ `--new --check` の両方の起動の行に Issue と `harness tasks brief` が付き、メッセージの id と本文の着手条件は付かず、`--resume --check` と、取り下げた後の `--new --check` には付かない）を持つ。実物の確認は Issue に書く。
- 出どころ: 2026-11-11。Organizer の実測（Worker 4 の 2 時間半の待ち）と指示、Worker の案を Organizer が承認した（位置引数で渡す・Codex は作業中の担当を持つときだけ入力を替える・メッセージを読めないときの文・SessionStart の文と同じコマンドの形）。実測で `message read` が読めなかったので、Organizer が、メッセージの id でなく `harness tasks brief` で読ませる形に直した。

# restart はフラグの誤ったペインを設定から組み直せる（--from-config）

- 症状（実測）: ハーネスのコマンドでは、argv のフラグが誤っているか足りないペインを直せなかった（2026-11-13、Organizer のペイン %5）。
  - ペインが、起動係を通さずに `claude --resume <id>` だけで起動されていた（`AGENT_ROLE` 無し・モデルや役割文のフラグ無し）。`restart --resume` で再起動しても、同じ行が使い回され、役割が無いままだった。
  - 次に、省略を含む行が手で打たれ、`--remote-control ../..` と、`--resume` の値に会話の id の省略形（`5d22fbf0-...`）を付けて起動した。この状態で `restart --resume` を打つと、`--remote-control ../..` は argv のフラグとして使い回される。
  - 直すには、ユーザが Claude を終了して、全文の行を手で打つしかなかった。
  - 今ある抜け道は `restart --resume --role organizer` で、使い回すフラグが 1 つも無いときだけ `[launch]` から行を組む（[手で起動した AGENT_ROLE の無いペインも restart で再起動できる（--role）](#手で起動した-agent_role-の無いペインも-restart-で再起動できる--role)）。フラグが 1 つでも在れば使い回す。
- 決定:
  - `restart --resume` と `restart --new` に、フラグ `--from-config` を足す。付けると、動いているエージェントの argv のフラグを捨て、commit した設定の `[launch]`（Claude は `organizer_flags`・`worker_flags`、Codex は `codex_organizer_flags`・`codex_worker_flags`）から組む。`${AGENT_REPO_NAME}` の埋め方と、Fable の Organizer に advisor を止める対を足す規則は、今の `[launch]` から組む形と同じ。
  - 使える範囲: 自分のペインと、Organizer が `--pane`・`--worker` で指した Worker のペイン。`--closed` には付けられない（`--closed` はいつも設定から組む）。Organizer が指したペインの `--new` はいつも設定から組むので、付けても変わらない。付けないときのふるまいは変えない。
  - 設定の扱いは、今の `[launch]` から組む形に揃える。読むのは打った側の clone の設定で、ファイルが HEAD と同じときに限り、違えば `--check` でも止める。読めない設定と型の合わない値は、既定値に倒さず止める。止める理由は、`--from-config` を名指す。
  - 役割: `AGENT_ROLE` が在ればそれを使い、無ければ `--role` で渡す。両方在って食い違えば止める（今の判定のまま）。`--role` は `--resume` とも `--new` とも組める。
  - Worker が自分のペインを `--from-config` で再起動することは止める。Worker のペインは、Organizer が `--worker <番号> --resume --from-config` で再起動する。
  - 会話の id: `--resume` の行の id は、argv の `--resume` の値でなく、ハーネスが読んだ全体を使う。自分のペインは動いているエージェントの環境変数（`CLAUDE_CODE_SESSION_ID`・`CODEX_THREAD_ID`）、Organizer が指したペインはセッションの記録（`~/.claude/sessions/<pid>.json`）か Codex の thread から読む。argv の `--resume`・`-r` とその値（`--resume=値` の形も）は、フラグを付けないときも使い回さずに捨てる。この決定の前から、そうなっていた。
  - `--check` は、捨てる argv のフラグ（`フラグ:` の行）と、組んだ起動の行を出す。
- 理由と却下した案: 最初の決定が argv を使い回すのは、restart を確認なしに通すので、設定を読み直す形だと、エージェントが自分の clone の設定に任意のフラグを書いて自分を再起動できるため（[restart は tmux に渡して自分を再起動し、フラグは動いている argv を使い回す](#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す)）。ユーザは、誤ったペインを直す手段を決めた（2026-11-13）ので、打つときに指定した場合だけ設定から組む。既定は変えない。守りは、設定が HEAD と同じことを求める検査（commit した設定のフラグだけが入る）と、Worker の自分のペインを止めること（Worker は自分の clone の設定を書ける。Organizer の clone の設定を読む形だけを通す）。却下した案は次のとおり。
  - 既定で設定から組む形（最初の決定の穴が空き、手で付けたフラグも失うため）。
  - 設定に commit していない変更があっても読む形（設定にフラグを書いてすぐ自分を再起動する形になるため）。
  - Worker が自分のペインに打つことも許す形（Worker が自分の clone の設定に書いたフラグで、確認なしに自分を再起動できるため。Worker のペインを直す必要は、Organizer の `--worker` で足りる）。
  - 引数の誤りを検出して自動で直す形（何が誤りかを、ハーネスは決められない）。
  - `--role` だけで直す形（使い回すフラグが 1 つでも在れば効かず、症状の 2 つ目が直らない）。
- 確認:
  - 判定表は、引数の単体（`--resume`・`--new` に付く・`--closed`・`--status` に付けると止まる・2 回付けると止まる）、フラグの出どころの単体（止める理由の文面と、捨てた argv のフラグの出し方が、Organizer が他のペインを再起動するときと同じ）、使い回すフラグの単体（省略形の `--resume` の値と `--resume=値` を引き継がない）、自分のペインの単体（Worker だけ止める）、結合（使い捨ての tmux サーバと模擬の claude で、次を対で見る）を持つ。
    - 誤った argv（`--remote-control ../..`・省略形の `--resume`）を持つ Organizer のペイン: 付けなければ誤ったフラグを使い回して全体の id で続け、付ければ設定のフラグで続ける。`--new` は会話を持たない行になる。読めない設定と commit していない設定で止まる。実際の再起動の後の argv と記録が設定のフラグ・全体の id・`resume` になる。
    - `AGENT_ROLE` の無いペイン: `--role` が無いと止まり、渡すと役割つきの行になる。`--role worker` は止まる。
    - Worker のペイン: 自分に打つと止まり（付けなければ再起動する）、`AGENT_ROLE` と食い違う `--role` で止まり、Organizer が `--worker` と `--pane` で指すと設定の行になり、実際の再起動の後の argv が設定のフラグになる。Organizer の設定に commit していない変更があると止まる。
  - 変更を外して（`--from-config` を無視して argv を使い回す形に戻して）、結合の 4 本が落ちることを確認した。
  - 実物（2026-11-13、使い捨ての tmux サーバと、`claude` と名乗る模擬のプロセス。実物の Claude は使っていない）: 症状の 2 つ目の形（`AGENT_ROLE` 無し・`--remote-control ../.. --resume 5d22fbf0-...`・設定の `organizer_flags` は `--model opus --effort xhigh --name ${AGENT_REPO_NAME}-organizer`）のペインで、次を打った。
    - `restart --resume --check`: 「AGENT_ROLE が organizer か worker でない（無い）」で止まる。
    - `restart --role organizer --resume --check`: 行は `AGENT_ROLE=organizer claude --remote-control ../.. --resume 5d22fbf0-1111-4222-8333-444455556666 …`（誤った `--remote-control ../..` を使い回し、`--resume` の値は模擬が持つ全体の id）。
    - `restart --role organizer --resume --from-config --check`: フラグの行は「[launch] の organizer_flags から組む（動いているエージェントの argv のフラグ --remote-control ../.. は使わない）」、行は `AGENT_ROLE=organizer claude --model opus --effort xhigh --name demo-organizer --resume 5d22fbf0-1111-4222-8333-444455556666 …`。
    - `restart --role worker --resume --from-config --check`: Worker が自分のペインを `--from-config` で再起動することは止める、で止まる。
    - `restart --role organizer --resume --from-config`: 2 秒後に、模擬の argv が `--model opus --effort xhigh --name demo-organizer --resume 5d22fbf0-1111-4222-8333-444455556666 --append-system-prompt …`、`AGENT_ROLE=organizer` になり、ペインの記録は `mode: resume`・`previous` が全体の id・`role: organizer`。
  - 実物の Claude では測っていない。模擬は、`CLAUDE_CODE_SESSION_ID` に会話の全体の id を持たせるので、実物の Claude が、省略形の値で起動された後も全体の id をその変数に持つかは、この確認には含まれない。
- 出どころ: 2026-11-13。Organizer のペインが役割の無いまま動き、ハーネスのコマンドで直せなかった実測と、ユーザの決定（`restart --resume` に、設定からフラグを組み直す指定を足す）、Organizer の Issue、Worker の実装。Worker が自分のペインを止める点は、Worker の追加（Issue の範囲を狭める向き）で、Organizer の判断を待つ。

# 担当が終わった Worker のペインは /clear で会話を替え建て直しは遅れたバージョンのときに限る

- 症状（実測）: 担当が終わった Worker を次の担当に備えさせる方法が、ペインの建て直し（`harness restart --worker <番号> --closed`。`[harness] restart_worker_on_close` の既定は true）しか無かった。建て直すと Remote Control のセッションが新しくなり、ユーザのスマートフォンへ、新しいセッションの通知が届く。Issue を閉じるたびに届くので邪魔になる（ユーザの報告、2026-11-13）。建て直しはプロセスの終了と起動を伴うが、足りるのは前の会話の履歴を捨てることで、役割文はシステムプロンプトなので残る。測定（Claude Code 2.1.323・`--model haiku`・codex-cli 0.169.0・tmux 3.4、2026-11-13。隔離した `HOME`・`CODEX_HOME`・`TMUX_TMPDIR` で、実物の Claude と Codex に tmux の `send-keys` で打った。各項目 1 回）:
  - 会話の id: idle の Worker に `/clear` と Enter を送ると、約 1 秒後（次の発言を待たず）に `~/.claude/sessions/<pid>.json` の `sessionId` が新しい id になる（pid と name は同じ）。Bash から見える `CLAUDE_CODE_SESSION_ID` も新しい id。前の会話の記録のファイルは `/clear` の瞬間まで書かれ、新しいファイルが同時にできる。`harness sessions --json` の `identifier`・`sessionId`・`resume` も同じ時点で替わる。
  - hook: `SessionEnd`（`reason: clear`）の約 35 ミリ秒後に `SessionStart`（`source: clear`）が起きる。`/clear` 自体に `Stop` は起きない。この測定の時点の配線（`startup|resume`・`compact`）では、`/clear` の後の会話に `session-start` の知らせは入らなかった（後の決定で `clear` の block を足した → [hooks.md / 役割を持つセッションへの頭の知らせは圧縮の後と /clear の後にも出し直す](./hooks.md#役割を持つセッションへの頭の知らせは圧縮の後と-clear-の後にも出し直す)）。
  - メッセージ: `/clear` の後、前の identifier（先頭 8 桁も）宛ての `send` は「生きている対話のセッションが無い」と送り手に断られ、保留にならない。新しい identifier 宛てと、次の `tasks assign` は新しい会話へ届く。`tasks list` の SESSION も直後に新しい identifier になる。保留のメッセージは、待つ hook が居る間は約 1.5 秒で届くので、`/clear` の時点で保留が残る状態を作れなかった（測れていない）。
  - 送り方: 空の入力欄の idle のセッションは、確認の画面なしで通る。書きかけの文が在ると、`/clear` にならず、「書きかけの文 + `/clear`」が 1 つの発言としてモデルへ送られた。許可の確認の画面（status が waiting）では、Enter が「Yes」を選び、許可を求めていたコマンドが実行された。 バックグラウンドの shell が在る（status が shell）と `/clear` は通るが、その shell が終わったとき、前の会話の task-notification が新しい会話への発言として届き、モデルの 1 ターンが走った。busy（生成中）は待ち行列に入り、そのターンの `Stop` の直後に clear される（ターンの結果は新しい会話に残らない）。
  - `tmp-owners`: 前の会話の id を冠した `tmp/claude-<8 桁>-*/` は「死んでいる」と読める。recall: `/clear` の前の最後のターンの agent の返答は、`Stop` の回収が行の手前までしか読まず、その時点では保管されないが、後の `harness recall sweep`（回収の動詞・`session-start`・`Stop` の 1 日 1 回）が host の記録から回収する。
  - Codex の `/new`: 作業ツリーの選択のメニューで 2 回目の Enter が要り、`harness sessions` の thread の id は新しいチャットで 1 ターン回すまで前のままで、切り替えた直後の最初の Enter が無視される場面が 2 回在った。
  - Remote Control の通知は、隔離の環境では測れない（ユーザに 1 回確かめてもらう）。
- 決定:
  - ユーザの決定（2026-11-13）: ペインの建て直しは、CLI のバージョンが遅れているとき以外は基本として行わない。担当の終わりは `/clear` を送る形を基本にする。掃除（作業用のディレクトリの破棄・フェーズのコマンド）は、再起動に結び付けず、単独で動かせる形にする。`/clear` に反応する hook の配線は足さない。
  - 設定は `[harness]` の `worker_on_close`（`clear`・`restart`・`none`。既定は `clear`）。`clear` は `/clear` を送り、`restart` は今までの建て直し（`--new` と同じ）、`none` は何もしない。前のキー `restart_worker_on_close` は読み続け、`worker_on_close` が書かれていないときだけ、true を `restart`、false を `none` と読む（両方書かれていれば `worker_on_close` が勝つ）。`worker_on_close` に 3 つの語以外と別の型の値が書かれていると、既定値に倒さず止める。
  - 入口は今の `harness restart --worker <番号> --closed`（`--pane <ペイン id>` でも指せる）。Organizer は設定によらず同じコマンドを打ち、設定を読んで分岐するのは restart。読む設定は打った側の clone のもので、HEAD と同じことを求め、違う・読めない・型の合わないときは `--check` でも止める（前から同じ）。`--check` は何も打たずに、今打つとどうなるかを出す。
  - `/clear` を送る条件は、全部そろったときだけ: 担当が終了している（`tasks accept`・`tasks withdraw` の後。担当が無い・作業中・報告済みは送らない）・セッションが `idle`（busy・waiting・shell・`?` は送らない）・入力欄に打った文が無い（既存の `has_draft`。薄い入力候補は空と読む）・そのセッション宛ての保留のメッセージが無い・ペインがコピーモードでなく、直近 10 秒にキーが押されていない（通知を打つときと同じ判定）。合わなければ、送らずに理由を出して終了コード 1 で終わる。打ち直す。
  - 送るのは、`harness message` が宛先ごとに使う lock の下で行う（通知と `/clear` が同時に打たれない）。`/clear` を打った後、セッションが受け取ったこと（idle を離れたか状態が変わった）と、会話の id が替わること（6 秒まで）を確認し、替わらなければ終了コード 1 で理由を出す。
  - Codex のペインは、`clear` のときも `--new` と同じ建て直しをする（測定のとおり、`/new` の 2 段の操作・識別子の切り替わりの遅れ・Enter の取りこぼしがあり、送る形にしない）。限界として、Codex の Worker は担当の終わりごとにペインを建て直す。
  - 建て直しは、CLI のバージョンが遅れているときだけ（`harness watch` の「遅れたセッションの自動の再起動」が、5 分 idle の後に行う）。担当の終わりの時点でバージョンの遅れが分かっても、`--closed` は `/clear` を送る: 遅れの建て直しは watch が別に行って 1 回で済み、担当の終わりで遅れを読む道を足すと、遅れの判定が 2 か所になるため。（後に改められた: 担当の終わりで遅れを読み、遅れていれば建て直す値 `auto` を足して既定にした。→ [担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る](#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る)）
  - `/clear` が効いた後に、作業用のディレクトリの破棄（`harness tmp-clean` と同じ `tmp_clean::cli::run::run`。→ [docs/decisions/tmp-clean.md / 担当が終わった Worker の作業用のディレクトリは破棄する](./tmp-clean.md#担当が終わった-worker-の作業用のディレクトリは破棄する)）を回す（`crates/agents-harness/src/restart/other/clear.rs` の `after_clear`）。`/clear` の後もプロセスは生きているので、終わったかは、動いている会話の id で決まる。`--check` は、消すものを出すだけで消さない。
- 理由と却下した案: ユーザの決定の理由は、建て直しのたびにスマートフォンへ新しいセッションの通知が届くこと。測定が、`/clear` で同じプロセスが続き、harness の読み（sessions・message・tasks）が約 1 秒で新しい会話に替わり、次の割り当てが届くことを示した。送り方の測定が、書きかけの文・許可の確認・バックグラウンドの shell・保留のメッセージのときに、取り返しの付かない結果（文がモデルへ送られる・コマンドが許可される・古い通知が新しい会話に届く・宛先の無いメッセージ）になることを示したので、条件を全部そろえてからだけ送る。却下した案:
  - 条件を見ずに送る形（上の 4 つの実測の結果になる）。
  - 送った後に画面を読んで直す形（入力欄の文はモデルへ送られた後で、許可は実行された後）。
  - 新しい hook（`SessionStart` の `clear`）を配線して新しい会話に知らせる形（ユーザの決定で足さない）。
  - `/new` を Codex へ送る形（測定のとおり）。
  - 担当の終わりで CLI のバージョンの遅れを読み、遅れていれば建て直す形（上のとおり、判定が 2 か所になる）。（後の決定で採った。判定の関数を共用して 1 つにした）
  - 既定を `restart` のままにする形（ユーザの決定に反する）。
- 影響（派生リポジトリ。後の決定で、既定は `auto` に替わった）: 既定が変わる。`restart_worker_on_close` を書いていないリポジトリは、`clear` で動く。前の形に戻すには、`.config/agent-harness.toml` の `[harness]` に `worker_on_close = "restart"` を書いて commit する。`restart_worker_on_close = true` を書いたリポジトリは `restart`、false は `none` のまま動く。
- 確認: 判定表は、設定の読み（新しいキー・前のキーだけ・両方・既定・誤った値）、`/clear` の条件（担当の段階・保留・入力欄）、結合（使い捨ての tmux サーバと、`/clear` を受け取って会話の id を替える模擬の claude: 終了した担当に送り、無い・作業中の担当・busy・waiting・shell・書きかけの欄・保留のメッセージでは送らず、薄い入力候補の欄には送り、`restart` と前のキーの true は `/clear` を打たずに建て直し、`none` と前のキーの false は何もせず、Codex は建て直す）を持つ。実物（Claude Code 2.1.323・haiku、隔離した環境と使い捨ての tmux サーバ。Organizer 役と Worker 役の Claude、clone は同じ remote の 2 つ）で、割り当て → 作業中の `--closed` が「担当が終了していない（作業中）」で終了コード 1 → `tasks withdraw` → `--closed --check` → `--closed` が `/clear` を送り、会話の id が替わる（hook は `SessionEnd{clear}` の 約 60 ミリ秒後に `SessionStart{clear}`）→ 次の `tasks assign` が新しい identifier へ届き（通知の 1 行がペインに打たれ、`UserPromptSubmit` になる）、`tasks list` と `tasks brief` が新しい会話を読む、までを 1 回通した。書きかけの欄の Worker への `--closed` は、入力欄に文が入っている理由で終了コード 1、入力欄はそのまま。測定の前後で、ユーザの `~/.claude/settings.json`・`~/.codex/config.toml`・`~/.codex/auth.json` の hash は同じ、`~/.claude.json`・`~/.codex/config.toml`・両方の `history.jsonl` に隔離のパスの行は 0、実運用の送り箱は増えていない。終わった後、tmux のサーバ・Codex の daemon・置き場を消した。
- 限界: 各項目 1 回・haiku 1 つ。「保留のメッセージが在る状態の `/clear`」と、waiting のセッションに対する実際の `--closed`（模擬では確認した）、Remote Control の通知は、実物では測れていない。`/clear` の前の最後のターンの返答の保管は、次の回収まで遅れる。
- 後に改められた点（`/clear` が通ったかは、会話の id で決める）: 打った行を受け取った確認（`type_notice` の `confirmed`。idle を離れたか、状態が変わった時刻が打った時刻以降になるのを 4 秒待つ）が取れなくても、会話の id が替わっていれば、`--closed` は成功とし、後の手順（`tmp-clean` とプロファイルの適用）を行う。確認も取れず id も替わらないときは、今までどおり断る（文は `/clear` に当たるものにした）。実測（2026-12-06、load average 66〜77）: 確認が取れず、「保留のまま残る」と断ったが、ペインの入力欄は空で、id は替わっていた。確認は status とその時刻の読みで、負荷で遅れると外れる。id は `/clear` の効果そのものなので、決める根拠にする。`type_notice` は、確認できなかったことを `Typed::Unconfirmed` として、tmux の拒否（`Typed::Failed`）と分けて返す。メッセージの通知の側は、どちらも今までどおり保留のまま残す。待つ長さの値は延ばしていない（延ばしても、負荷が上がればまた外れる。`ID_WAIT` の 6 秒もそのまま）。
- 出どころ: 2026-11-13。ユーザの報告（再起動のたびにスマートフォンへ通知が届く）と決定、Organizer の Issue、Worker の測定と実装。

# 担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る

- 症状: 前の決定で `[harness] worker_on_close` の既定が `clear`（いつも `/clear` を送る）になり、CLI のバージョンが遅れたセッションの建て直しは、`harness watch` の「遅れたセッションの自動の再起動」が、5 分 idle の後に別に行う形になった。`/clear` は同じプロセスを続けるので、会話の id が替わっても、セッションが起動したときのバージョンは替わらず、遅れは残る。そのため、遅れた Worker は、担当の終わりに `/clear` を受けた後、次の担当の途中か合間に、もう 1 回、watch の再起動を受けうる。建て直しを、担当の終わりの 1 回にまとめられない（ユーザの報告、2026-11-13）。
- 決定:
  - ユーザの決定（2026-11-13）: 配る既定を「担当の終わりに、CLI のバージョンが遅れていればペインを建て直し、遅れていなければ `/clear` を送る」形にする。このリポジトリの設定（`.config/agent-harness.toml`）には、`worker_on_close = "clear"` を明示して書く。
  - `worker_on_close` に値 `auto` を足し、既定にする（`auto`・`clear`・`restart`・`none` の 4 つ）。名前は、今の語の並び（`clear`・`restart`・`none` はどれも「すること」を言う）に対し、「状況で選ぶ」ことを 1 語で言うので `auto` とした。`clear`・`restart`・`none` と、前のキー `restart_worker_on_close`（`worker_on_close` が書かれていないときだけ読む。true は `restart`、false は `none`）の読み方は変えない。4 つの語以外と別の型の値は、既定値に倒さず止める（前から同じ）。
  - `auto` は、`harness restart --worker <番号> --closed` の時点で、対象のセッションの CLI のバージョンが遅れていれば `restart` と同じ（建て直す）、遅れていなければ `clear` と同じ（`/clear` を送る）。入口は今のまま（Organizer は設定によらず同じコマンドを打つ）。`/clear` を送る条件（担当が終了・idle・入力欄が空・保留のメッセージが無い）と、建て直すときの条件は、今の `clear`・`restart` のまま。
  - 「遅れている」の判定は、watch の自動の再起動が使う判定を、そのまま使う。関数 `is_behind_installed`（`crates/agents-harness/src/watch/core/sessions/auto_restart/mod.rs`）を、watch の対象の選び方（`candidates`）と `--closed` の選び方（`crates/agents-harness/src/restart/other/auto_choice.rs`）が共用し、判定は 2 つ作らない。ちょうど「遅れている」（バージョンを数として比べて、動いているものが古い）ときだけ遅れていると決める。
  - 判定の入力は、動いているバージョン（セッションの記録の `version`。起動したときのもの。`harness sessions` と同じ読み手）と、導入済みのバージョン（`<コマンド> --version`。watch のバージョンの行と同じ関数 `read_installed`）。どちらかが読めない・導入済みより新しい・順位をつけられないときは遅れていると決めず、`clear` の側（`/clear`）に倒す。
  - Codex のペインは、今のとおり建て直す（`auto` でも `clear` でも。バージョンは読まない）。
  - `--check` は、比べた 2 つのバージョン（動いているもの・導入済み）と、どちらを選んだかの理由を出す。
  - `auto` が建て直す側を選んだときも、`/clear` を送る側と同じ門（担当が終了・idle・入力欄が空・保留のメッセージが無い）を通す（関数 `hold_reason`、`crates/agents-harness/src/restart/other/clear.rs`）。合わなければ、どちらも選ばず、理由を出して終了コード 1（`--check` も同じ）。値が同じなら、バージョンによって打ってよい時点が変わらないため（Organizer の指摘）。`restart` を明示した設定は、今のまま門を見ない（前のキーの true と同じ動きを保つ）。
- 理由と却下した案: ユーザの決定の理由は、建て直しを担当の終わりの 1 回にまとめること。前の決定が却下した「担当の終わりで遅れを読む形」の理由は、遅れの判定が 2 か所になることだった。判定の関数を共用すれば 1 つになるので、後の決定で改めた。却下した案:
  - `clear` を既定のままにし、遅れの建て直しを watch に任せる形（上の症状が残る）。
  - 既定を `restart` に戻す形（遅れていないセッションまで建て直し、Remote Control の新しいセッションの通知がスマートフォンに届き続ける。前の決定の理由が残る）。
  - `--closed` の中に、watch とは別の遅れの判定を書く形（判定が 2 か所になり、片方だけ直す事故が起きる）。
- 影響（派生リポジトリ）: 既定が `clear` から `auto` に替わる。`worker_on_close` を書いていないリポジトリは、遅れた Worker のペインを担当の終わりに建て直す（Remote Control の新しいセッションの通知が 1 回届く）。遅れていない Worker は今までどおり `/clear`。いつも `/clear` にするには `.config/agent-harness.toml` の `[harness]` に `worker_on_close = "clear"` を、いつも建て直すには `"restart"` を書いて commit する。前のキーを書いたリポジトリ（true は `restart`、false は `none`）は変わらない。
- 確認: 判定表は、設定の読み（`auto` の語・既定が `auto`・前のキーだけ・両方・誤った値）、選び方（遅れている → 建て直し。同じバージョン・新しい・新しい prerelease・順位をつけられない・どちらかが読めない → `/clear`。数としての比較: 2.1.9 は 2.1.10 より古い）、選び方と watch の判定が全部の組で一致すること、結合（使い捨ての tmux サーバと模擬の claude。模擬は、記録に `version` を書き、`--version` で導入済みのバージョンを出す）を持つ。結合は、既定で、遅れたセッションは（門が通るとき）建て直して `/clear` を打たず（新しいプロセス・`--new` の記録）、同じバージョンのセッションは `/clear` を受けて同じプロセスが続き、導入済みのバージョンを読めない・記録にバージョンが無い・導入済みより新しいときは `/clear`、書いた語（`clear`・`restart`・`auto`・前のキー）はバージョンに優先し、Codex のペインはバージョンを読まずに建て直すことを、落ちる例と落ちない例の対で見る。判定を `restart: false` に固定すると、遅れたセッションの結合が落ちる。門の結合は、遅れたセッションが、担当が無い・作業中・入力欄に文が在るときは断られて何も再起動されず、担当が終了すれば再起動され、`restart` の明示は担当が無くても再起動することを対で見て、門を外すと落ちる。
- 限界: 実物の Claude Code での `--closed` の通しは測っていない（模擬の claude と使い捨ての tmux サーバで確認した）。記録の `version` は、`harness watch` が既に使っている欄で、Claude Code が書かない版では None になり、`/clear` の側に倒れる。
- 出どころ: 2026-11-13。ユーザの決定、Organizer の Issue、Worker の実装。

# Worker のモデルと effort は番号が奇数か偶数かで設定のプロファイルを選ぶ

- 症状（実測）: `worker_flags` は 1 つの値で、`harness start`・`harness workers add`・`harness restart` の建て直しが、どの Worker にも同じ `--model` と `--effort` を渡した。動いている Worker のモデルと effort を替える道は、ペインの建て直しだけだった（`/clear` は同じプロセスを続けるので、起動のときの値が残る）。ペインへ `/model` と `/effort` を打って替える形を、実機で測った。
  - 測定の条件: Claude Code 2.1.325・2026-11-15・隔離した HOME / TMPDIR / tmux のサーバ（docs/host-measurement.md の手順）。値は、会話の記録の `api-request` の行の `params.model` と `params.output_config.effort` で読んだ。
  - `/model haiku` と `/effort low` をペインへ打つと、次のリクエストは `claude-haiku-5-5`・`low` で出た。ただし、どちらも `~/.claude/settings.json` を書く（`model` と `modelSettings.<モデル>.effortLevel`。画面に "saved as your default for new sessions"）。Organizer が打つと、ユーザのマシン全体の既定のモデルと effort が替わる。
  - 履歴の在る会話で `/model` を打つと、確認の画面（"Switch model? … the full history gets re-read"。1 が Yes）が出る。画面が出ている間に打った次の行は画面に飲まれ、Enter が 1 を選んだ。
  - 保存しない形は、選択画面の `s`（このセッションだけ）。`/model` だけを打つと選択画面が出て、上下でモデル、左右で effort、`s` で決める（履歴が在れば続けて確認の画面）。設定ファイルは変わらず、次のリクエストは選んだ値で出た。選択画面の数字キーは「選んで、保存する」で、`s` ではない。`/effort` だけを打つと目盛りが出て、左右と `s`（同じく保存しない）。`Escape` は何も選ばず、何も保存せずに閉じる（"Kept model as …"）。
  - `/clear` の後のリクエストは、選んだ値のまま。起動のときのフラグ（`--model sonnet --effort high`）を付けた `--resume` の再起動の後のリクエストは、sonnet・high で、ペインで替えた値は戻った（`harness watch` の自動の再起動は、この形で argv を使い回す）。ユーザの設定に別の値が保存されていても、起動のフラグが勝った。
  - advisor: `--advisor opus` で起動し、選択画面で Fable へ替えた。API は断らず、"Advisor will not activate on the main model (advisor is less capable)" と出て、リクエストは Fable で通った。`--model fable --advisor opus` の起動も、警告だけで起動した。
- 決定:
  - 設定 `[launch]` の `worker_odd_model`・`worker_odd_effort`・`worker_even_model`・`worker_even_effort`（既定は空）が、番号が奇数（1・3・5 …）の Worker と偶数（2・4・6 …）の Worker のプロファイルを持つ。4 つのキーはそれぞれ省ける。プロファイルが持つのはモデルと effort だけで、ほかのフラグを Worker ごとに足す形は作らない。値は検査する（モデルは別名か id の文字だけ・空白と先頭の `-` を含まない。effort は `low` / `medium` / `high` / `xhigh` / `max`）。番号は、Organizer の clone の名前を外した、Worker の clone の名前の残り（`app1` の `app12` は 2）。
  - プロファイルは、claude の Worker の起動の行の `worker_flags` の中の `--model` と `--effort` を、その位置で置き換える。`worker_flags` に無いときだけ末尾に足す（「最後のフラグが勝つ」ことには頼らない）。プロファイルを書かないリポジトリの行は、今までと同じ。`harness start`・`harness workers add`・`restart --new` と `--closed` の建て直し・`--resume`・`harness watch` の自動の再起動のどれでも当てる。`--resume` は、使い回す argv の値を設定のプロファイルで置き換える（そうしないと、設定の値も、ペインで替えた値も、起動のときの値に戻る）。
  - 当てるのは Organizer 側の再起動だけ（Organizer のペインからの `--worker`・`--pane` と、`harness watch` の自動の再起動）。Worker が自分のペインを再起動する形は、argv を使い回し、プロファイルのために設定を読まない。Worker が自分のモデルと effort を替える道は作らない。
  - 値を省いた `workers set` と、`--closed` の `/clear` の後も、同じ値と同じ門（`config::committed` と、設定が `HEAD` と違うときの断り）を使う。設定が確かでないときの `--closed` の警告は、画面の操作ができなかった警告（`workers set` で当て直す助言つき）と分け、直すのは Organizer の clone の設定だと言う（`workers set` は同じ理由で断られるので、助言は添えない）。`HEAD` にファイルが無いことは、`git ls-tree` の答えで見る（`git show` の文面は利用者の locale で訳されるので、判定に使わない）。
  - 再起動が当てる値は、再起動の時点で Organizer の clone に commit されている値（その clone の `HEAD` の設定の `[launch]`）。動いているプロセスが起動のときに読んだ設定ではない（`harness watch` は動き続け、別の clone で起動した watch がその clone の設定を読む形と、起動の後に commit された値を見ない形を避ける）。Organizer の clone の設定が `HEAD` と違うとき・読めないとき・断る値を commit しているときは、`--resume` は argv をそのまま使い回し、出どころに理由を書く（`[launch]` から組む再起動は、止めて理由を言う）。
  - 動いているペインは `harness workers set --worker <番号> [--model <名前>] [--effort <段階>] [--check]`（Organizer のペインだけ）。値を省くと、設定のその番号の組を使う。`/model <名前>` と `/effort <段階>` は、ユーザの設定を書き換えるので使わない。選択画面（モデルを指すとき）か目盛り（effort だけのとき）を、画面を読み直しながら 1 キーずつ操作し、`s` で、このセッションだけに使う。数字キーは打たない。矢印・`s`・確認の `Enter` は、キーごとにその直前に画面を読み直し、そのキーを受ける画面（選択画面・目盛り・確認）が出ていなければ送らない。確認の画面と数えるのは、閉じていない画面で、`Switch model?` の行が最後の `Select model` の行より下にある（または `Select model` の行が無い）ときだけ（本文が題を引用することがあり、`s` の後に残った選択画面へ `Enter` を送ると、ユーザの既定として保存されるため）。どう終わっても（選んだ・すでにその値・画面が予想と合わない・キーを断られた）、最後に画面を読み、選択画面・目盛り・確認が開いていれば `Escape` で閉じる（確認の画面は 1 回目で選択画面へ戻り、次で閉じる。最大 3 回）。`Escape` は、直前に読んで「開いている」と判じた画面にだけ送る。画面の状態は、開いている・閉じている・分からない、の 3 つで、閉じているのは、画面の下に入力欄（罫線 2 本の間の `❯`）が読めるときだけ。閉じなければ「開いたまま」、どちらも読めなければ「閉じたと確認できない」と言い（後者にはキーを送らない）、画面の最後の行を出して終了コード 1。宛先の lock を放した後に、開いた選択画面へ通知が打たれると、キーとして読まれ、数字キーは値を選んで保存するため。止まるときは、理由と画面の最後の行を出して終了コード 1。選択画面は、最後の行（操作のキーの行。`this session only` を含む。狭いペインで行が分かれていても、行の一覧より下をつないで読む）が出てから読む（カーソルを動かす前と後の両方。2026-12-27）。負荷の高いマシンでは、描いている途中の画面が読め、行が足りなければ「モデルが無い」で止まり、effort の行が無ければ effort を変えないまま、何も言わずに終わった（模擬が 1 行目の後で 1 秒止まると「選択画面にモデル haiku が無い」になった）。6 秒待ってもその行が出ない（文言が違うホスト）ときは、effort の行がある最後の読みを使う。effort の行も無い読みは使わない（effort を黙って変えないより、止まるほうを採る）。操作の前後でユーザの `settings.json` を比べ、変わっていれば報告して終了コード 1。引数の値を断る文は、どちらの言語でも引数（`--model`・`--effort`）を名指す。
  - 送る条件は `/clear` の門に揃える（セッションが idle・コピーモードでない・直近にキーが押されていない・入力欄が空・宛先の lock の下）。さらに、担当が作業中か報告済み（受け入れ待ち）のときは送らない。会話の途中でモデルを替えると、次のリクエストが履歴の全部を読み直す（キャッシュはモデルごと）ため。担当が終了か、担当が無いときだけ送る。
  - 設定のプロファイルが正本。`workers set` に値を渡した変更は一時のもので、次の建て直し・`--resume` の再起動・`--closed` で、設定のプロファイルに戻る。`--closed` が `/clear` を送る形では、`/clear` が効いた後（履歴が空で、確認の画面も、捨てるキャッシュも無い）に、同じ操作でプロファイルを当てる。当てられなかったときは、原因を添えた警告で、`--closed` は失敗させない（`/clear` は効いている）。画面が閉じたと確認できないときと、ユーザの `settings.json` が変わったときは警告でなく失敗で、終了コード 1（文に設定のパスを入れ、当て直す助言は添えない）。Organizer は、`--closed` の後に出る行（当てた・すでにその値・警告）を、次の割り当ての前に読み、警告なら割り当てる前に `workers set --worker <番号>`（値を省く）で設定の組を当て直す（担当が作業中になると `workers set` は断られ、`workers list` が新しい値を出すのは次のリクエストの後）。
  - 実際の値の読み: `workers list` が、プロファイルを書いた設定では、Worker ごとに「設定のプロファイル」と「直近のリクエストの値（会話の記録から）」を出す。
  - advisor との組み合わせは、扱いを足さない。API は断らず、CLI が advisor を使わないだけ（上の実測）。Codex の Worker は対象の外。
- 症状（実測。2026-12-29、小さいペイン）: 31x19 のペインで、`restart --closed` と `workers set` が選択画面を開いたまま「閉じた」と数え、終了コード 0 で終わった。題（`Select model`）がペインの上に出た画面は、上の「題が在るあいだは閉じたと数えない」で見分けられなかった。「読めない画面」を「閉じた画面」に数える形だったため。
  - 測定（Claude Code 2.1.358・隔離した環境・代わりの API）: 31 桁のペインの選択画面は、一覧が切り詰められて 1 行だけになる（`↑ 3 more`）。高さが足りないと下が切れて（`↓`）最後の行（操作のキーの行）が出ない。目盛りは段階を 1 つだけ描く（`‹ medium ›`）。確認の画面の最後の行は折り返す。選択画面・目盛り・確認のどれが開いていても、セッションの状態は `waiting` なので、通知（`harness message`・`tasks assign`）は保留になり、打たれない（通知の側は変えていない）。
  - 直し: 閉じたと数えるのは、入力欄が読めるときだけにした。開いていると判じるのは、題・読める選択画面や目盛り・狭い目盛りの `‹ 段階 ›`・最後の数行の `use this session only` か `←/→ to adjust` か確認の 2 つの行。小さいペインで読めないとき（選択画面が読めない・一覧が切り詰められて望むモデルが無い・目盛りが読めない）は、何も選ばず閉じ、ペインの大きさと、広げて打ち直すことを言う。切り詰めた一覧を矢印で辿る形は作らない（見えない行を推測しないため）。`restart --closed` は、閉じたと確認できないときだけ終了コード 1。
  - 実機の確認: 31x19 の Worker で、`workers set --worker 1 --model haiku --effort low` と `--effort high` はペインの大きさを言って画面を閉じ、`--model sonnet` は「すでにその値」、`tmux resize-pane -Z` で広げた 120x19 では 3 つとも当たった。隔離した HOME に `settings.json` はできなかった。
  - 測っていない範囲: この実機の確認の画面は、題がペインの中に在った。症状の、題が上に出た画面（名前が `4.  Sonnet 5.6` の形）は、Issue が引用した画面を標本 `model-picker-31x19-title-out` にした判定表だけで確認した。`restart --closed` は実物の Claude では打っていない（模擬の claude の表で確認した）。
  - 限界: 入力欄が読めない画面では、題の行が画面のどこに在っても「開いている」と判じる。選択画面を引用した本文の下に許可の確認が出ていると、`Escape` を送る。打つ前の門（idle と空の入力欄）があるので、起きにくい。
  - 判定表: 画面の状態（`crates/agents-harness/src/workers/set/screen.rs`。開いている・閉じている・分からないを、部分ごとに対で）、キーの順（`crates/agents-harness/src/workers/set/drive.rs`）、`--closed` の終了コード（`crates/agents-harness/tests/restart/restart.rs`）。
- 理由と却下した案:
  - `/model <名前>`・`/effort <段階>` をそのまま打つ形: 実測のとおり、ユーザの既定を書き換える。guard と許可の規則は、ペインへ文字を送る操作の結果を判定できない。
  - 選択画面の数字キー: 選んで、保存する。
  - ペインの建て直しだけで替える形: Remote Control の新しいセッションの通知が届き、会話の記録も新しくなる。
  - `--resume` で argv を使い回すだけの形: 実測のとおり、ペインで替えた値は戻る。設定を正本にして、置き換える。
  - Worker 自身が設定から自分のプロファイルを読んで再起動する形: 「エージェントが自分の clone の設定に書いたフラグで、自分を確認なしに再起動できない」線を保つ（→ [restart は tmux に渡して自分を再起動しフラグは動いている argv を使い回す](#restart-は-tmux-に渡して自分を再起動しフラグは動いている-argv-を使い回す)）。
  - 担当の割り当てのときに Issue ごとに選ぶ機能: この決定の範囲の外。
- 影響: `harness watch` の自動の再起動は、Worker の clone なら、隣の clone から Organizer の clone を決める（`organizer_root`。`worker_clone::readings`）。名前が数字で終わる Organizer の clone（`app1` と Worker の `app12`）でも、Organizer 側の再起動と同じく `app1` と番号 2 と読む。Worker と読めない clone は、その clone 自身を Organizer の clone とする。
- 影響: 選択画面の表示は Claude Code のバージョンとアカウントで変わりうる（下の「実機の確認（3 回目）」の 2 つの形）。画面の文字を読み、合わなければ送らないので、変わったときは操作が止まる（誤った値は入らない）。画面の操作を測ったのは、2.1.325 と、小さいペインの 2.1.358（上の 2026-12-29 の項）。
- 実機の確認（2 回目。Claude Code 2.1.325・2026-11-15・隔離した環境・実物の claude の Worker 2 つ・ペインの幅 99 桁と 49 桁）:
  - ペインにフォーカスが在るとき、Claude Code は空の入力欄の薄い見本の先頭の文字を反転表示（カーソル）で描く（`ESC [ 7 m T ESC [ 0 ; 2 m ry …`）。`has_draft` が、これを打った文と読み、`/clear` の門と `workers set` が空の欄を断った。薄い文の在る行の反転表示の文字は、カーソルとして数えない（薄い文の無い行では数えるので、カーソルの下の打った 1 文字は、書きかけのまま）。
  - 49 桁のペインでは、CLI 自身が結果の行を字下げつきで折り返す（`Set effort level to high (this session` の次の行が `only): Comprehensive …`）。`capture-pane -J` は CLI が切った行を繋がないので、結果は、次のメッセージ・入力欄の罫線・下の行までの塊として読む。
  - 99 桁と 49 桁で、選択画面（モデル・effort）・目盛り・確認の画面（履歴が在るとき）・`/clear` の後（履歴が空で、確認の画面が出ない）・すでにその値（Escape で閉じる）が、次のリクエストの値（`api-request` の `model` と `effort`）とユーザの `settings.json` の hash が変わらないことで確かめられた。
  - 隔離した環境では、履歴の在る会話への `/clear` は、会話の id を替えるが、記録（`~/.claude/sessions/<pid>.json`）の `statusUpdatedAt` を更新しなかった（空の会話への `/clear` は更新した）。`restart --worker <番号> --closed` の `/clear` の確認（idle を離れたか、状態が打った後に変わったか）は、この条件では「受け取ったことを確認できなかった」で終了コード 1 になり、実際には `/clear` は効いていた。隔離した環境には、ハーネスの hook が無い。実運用での挙動は測っていない。このため、`--closed` の通しは、実機では `/clear` を手で打った後の `workers set --worker <番号>`（`/clear` の後に当てる操作そのもの）で確かめ、`--closed` の中で `/clear` の後にプロファイルを当てる繋ぎは、模擬の claude（`/clear` の後に実物の選択画面の形で答える）で確かめた。
  - ハーネスの hook を本番と同じに配線した隔離環境（Organizer が測った。Claude Code 2.1.325・2026-11-15・メッセージの待ちは asyncRewake）では、履歴のある会話に対する `restart --worker 2 --closed` が 3 回とも終了コード 0 で、189 桁で sonnet・high → sonnet・medium を当て、90 桁で「すでにその値」（選択画面は閉じた）と、haiku・low を当てた。ユーザの設定の hash は毎回同じ。上の「`/clear` の確認が取れない」は、hook を配線したこの環境では起きなかった。どの hook が違いを作るかは切り分けていない。
- 実機の確認（3 回目。Claude Code 2.1.325・2026-11-15・隔離した環境・Remote Control のフラグは渡していない）: 選択画面の形が 2 つある。同じバージョンの同じ CLI で、ユーザの環境と隔離した環境の形が違った。
  - 旧形: `1. Default (recommended) ✔  Opus 5.5 · Best for everyday, complex tasks`（番号の後の空きは 1 つ。名前は `Sonnet` のようにバージョンを書かない。5 行。「More models」の行は無い）。新形: `1.  Default (recommended) ✔  Fable 5.2`・`4.  Sonnet 5.5 ✔  Most efficient for simpler tasks`（番号の後の空きは 2 つ。名前にバージョンが付く。並びは Default・Opus・Fable・Sonnet・Haiku。説明の欄の言葉が違う。番号の無い `▸   More models` の行が続く）。Default の説明の欄にモデル名（`Fable 5.2`）が入るので、名前の欄と説明の欄を分けて読まないと `fable` が Default の行に当たる。
  - 形を選ぶ条件（測った範囲。1 つの欄には絞れていない）: ユーザの `~/.claude/settings.json` の値（`env.CLAUDE_CODE_THRIFTY_SONIC`・`model`・`effortLevel`・`advisorModel`・`tui`）は選ばない（それぞれを足した隔離した HOME で旧形のまま）。`~/.claude.json` の `cachedGrowthBookFeatures` を写しても、形は変わらなかった（写した値は起動で再取得される）。形が変わったのは、ユーザの `~/.claude.json` の `oauthAccount` を隔離した HOME へ写したとき（全体を写す、または `accountUuid`・`organizationUuid`・`emailAddress` の 3 欄だけを写す）。プランの欄（`planDisplayName`・`organizationType` など）だけ、または `organizationRole`・`profileFetchedAt` などの欄だけを写すと、旧形のまま。一方、隔離した HOME で CLI が自分で書いた `oauthAccount`（同じアカウント。ユーザの値との差は `organizationRole`・`workspaceRole`・`profileFetchedAt`）は、2 回目の起動でも旧形だった。この差を説明する欄は測れていない（隔離した環境に、ユーザの `~/.claude.json` の `oauthAccount` を持ち込んだときだけ新形になる、までが測った範囲）。`--advisor opus` と Remote Control のフラグは、形を選ばない（ユーザの環境の起動の行に在って、隔離した環境に無かったが、それらを使わずに新形を再現できた）。ユーザの環境の形が将来替わることも、隔離した環境が新形になることもありうるので、両方の形を読む。
  - 実装: 行の名前は、番号の後から、空き 2 つ以上か `✔` の手前まで（`(recommended)` は含めない）。`workers set` の値の `sonnet` は、名前の全体がそれである行、無ければ先頭の語がそれである行が 1 つだけのときにその行を指す（`Sonnet` ・`Sonnet 5.5` のどちらの形でも当たる）。先頭の語が複数の行に在るときは何も選ばない（推測しない）。説明の欄は名前に入れない。番号の無い行（`More models`）と、行の無いモデルは、何も選ばず、行を挙げて閉じる。読めない形（行が読めない）は、今までどおり何も選ばず、画面を出して閉じる。
  - 新形の実物の確認（隔離した環境・実物の claude の Worker 2 つ・189 桁の窓を 2 つに割った 94 桁のペイン。`oauthAccount` の 3 欄を写した HOME）: `workers set --worker 3`（すでにその値で、何も選ばず閉じた）、`--worker 2 --model opus --effort high`・値を省いた `--worker 2`（haiku・low）・`--model fable`・`--model sonnet --effort medium` が、結果の行（`Set model to Opus 5.5 for this session only with high effort` など）を読んで終了コード 0。`--model models` は「選択画面に無い」（画面のモデル: Default / Opus 5.5 / Fable 5.2 / Sonnet 5.5 / Haiku 5.5）で終了コード 1、画面は閉じた。履歴（`big.txt` を読ませた会話）の後の `workers set` でも確認の画面は出ず、そのまま変わった（確認の画面の読みは、模擬の表と旧形の実機が持つ）。`restart --closed` の通しは、担当が終わっていないため門で止まった（この回は測っていない）。
  - 見つけた限り（直した）: 39 桁のペインでは、選択画面の行が折り返し、選択画面として読めない。`workers set` は「選択画面が出なかった」と言い、「閉じた」と数えたが、画面には選択画面が開いたまま残っていた（測った人が後から Escape で閉じた）。「選択画面が読めない」を「閉じた」と数えていたため。題（`Select model`）が画面に在るあいだは閉じたと数えない形にした（開いたままと言って画面を出し、終了コード 1）。表は、折り返した画面（落ちる例）と、題の無い閉じた画面（落ちない例）の対。折り返した選択画面を読む形は作っていない（実運用の幅 99・94・49 桁は読めた）。
- 確認: 判定表は、選択画面・目盛り・確認の画面・結果の行の読み（実機の画面）、送る条件（担当・入力欄）、フラグの置き換え（`=` の形・複数・無いとき・空）、番号の読み（名前が数字で終わる clone）、`start`・`workers add`・`restart --new`・`--resume`（Organizer 側・Worker 自身・プロファイルの無い番号）、`--closed` の警告に、落ちる例と落ちない例を対で置いた。実機の Claude で、`start` が番号ごとの effort で起動すること・`workers set` の各形（モデルと effort・effort だけ・モデルだけ・すでにその値・確認の画面・入力欄に文が在る・選択画面に無いモデル）が、次のリクエストの値と、ユーザの設定が変わらないことで確かめられることを、隔離した環境で見た。`--closed` の `/clear` の後の判定表は、模擬の claude が `/clear` の後に選択画面を描く形で、当てる・描かれない（原因を言う警告）・ユーザの設定が変わる（失敗）を対にした（「すでにその値」の行は `workers set` の判定表が持つ）。
- 出どころ: 2026-11-15。ユーザの指示（奇数と偶数の Worker をプロファイルに分けてデータを取る）、Organizer の設計と条件、Worker の実装。

# 幅の狭いペインでも、起動の表示・信頼の画面・入力欄を読む

- 症状（実測）: 2026-11-15、別のリポジトリの Organizer の報告（harness 2.47.0・Claude Code 2.1.325）。幅 19〜29 桁のペイン（スマートフォンの端末で attach した tmux の window）で、2 つの読みが外れた。
  - `workers add`・`restart --new` の起動の後の確認が、起動の表示が出ているのに「現れなかった」と言った（`Claude Code` と `v2.1.325` が別の行に折り返し、1 行の照合に当たらなかった）。
  - `restart --closed`・`workers set`・watch の自動の再起動が、空の入力欄を「読めない」と言って送らなかった。Remote Control のセッションの名前が入力欄の上の罫線に入り、幅を使い切ると、名前の前の `─` の列（10 本以上を求めていた）が無くなる。
- 決定:
  - 画面の語の照合（Claude の起動の表示・Claude と Codex の信頼の画面の見出し・Codex の `esc to interrupt`・`Worked for`）は、画面を 1 行の語の並びにしてから行う（ロゴのブロック要素 U+2580〜U+259F を除き、改行を含む空白の連なりを 1 つの空白にする）。折り返しは語の境目で起きるので、1 行のときと同じに当たる。信頼の画面にハーネスは答えない（今までどおり）。
  - 入力欄の上の罫線に、`─` が 0〜9 本の後ろに空白・名前（空白を含まない 1 語。入らなければ `…` で切れる）・空白・閉じの `─` が続く形を足す。この形は、直後の行が `❯` で始まるときだけ罫線と読む（ログや欄の中の ` ─` で終わる行を罫線と読まないため）。
  - 読めないまま残すもの（`has_draft` は None で、空と読まない）: 罫線が 2 本そろわない画面・`─` だけで 10 本に満たない行（ペインが 10 桁より狭い）・上の罫線の直後が `❯` でない画面・狭いペインの複数語の名前の罫線。
- 測った条件（2026-11-16、Claude Code 2.1.325・codex-cli 0.169.0・tmux 3.4・WSL2、docs/host-measurement.md の隔離した環境、ペインの幅 19・29・60）:
  - Claude の起動の表示: 幅 19 は `Claude` / `Code` / `v2.1.325` の 3 行、幅 29 は `Claude Code` と、ロゴの 1 行を挟んだ次の行の `v2.1.325`。
  - Claude のフォルダの確認: 幅 19 は `Quick safety` / `check: Is this a` に折り返す（幅 29 は 1 行）。Codex のフォルダの画面: 幅 19 は `Trust this` / `folder? Codex` に折り返す（幅 29 は 1 行）。
  - `claude --name agents-harness3-worker-69abcdef --remote-control` の上の罫線: 幅 60 は `─` の列 + 名前 + ` ─`、幅 29 は ` agents-harness3-worker-69… ─`、幅 19 は ` agents-harness3… ─`。
  - Codex の hook の信頼の画面（`Hooks need review`）は、0.169.0 の隔離した環境では出せなかった（`.codex/hooks.json` の在る新しい git の clone で、信頼を通した後に入力欄の下の隅に `⚠ 1` が出るだけだった）。判定表の hook の折り返した画面は、前の測定（0.166.0）の文を手で折り返したもので、実測ではない（0.169.0 で試して出なかった）。
- 平坦にした照合を使う場所: `crates/agents-harness/src/workers/trust.rs` の `classify`・`started` だけで、呼ぶのは `workers add` が起動したペインと、`restart --new`・`--closed` がペインの `pane_pid` が替わった後（新しいプロセスの画面）を 45 秒読む `watch` だけ。会話の在るペインを読む `has_draft`（入力欄）は平坦にしない（行の並びが意味を持つので、罫線と `❯` の行の位置で読む）。
  - 平坦にすると、無関係な 2 行の語がつながって当たりうる。起動した直後のペインには会話が無いので、新しいプロセスの画面では起きにくい。ただし、再起動の直後に前の画面の文が残る瞬間は否定できず、`esc to interrupt`・`Worked for ` がその文の 2 行にまたがって当たる場合を、行の照合とは見分けられない（折り返しと無関係な 2 行の区別は画面の文字だけからは付かない。試験 `a_phrase_split_over_two_unrelated_lines_is_matched_and_that_is_the_known_limit_of_the_flattening` がこの限界を固定している）。今までも 1 行の照合は会話の文に当たりえた。この限界は、`Seen::Passed` が「止まっていない」を言うだけで信頼の画面を見落とさない側に働くことで許容する（誤って当たっても、Codex の信頼の画面の見出しが先に判定される）。
  - 入力欄は、会話の中の狭い欄の引用（短い形の罫線と `❯` の行）が上に在っても、一番下の欄を読む。判定表は、引用の欄が上に在って下の欄が空・書きかけ（複数行）の対を持つ。
- 理由と却下した案:
  - 見出しをもっと短くして 1 行に収める案: 幅 19 では `Quick safety` でさえ 1 行に収まる保証が無い。
  - 閾値（`─` が 10 本）を下げるだけの案: ログや欄の文が罫線に化け、書きかけの欄を空と読むおそれが増える。直後の `❯` を条件にして絞った。
- 読めないまま残るもの（補足）: 名前が複数語のセッション（空白を含む名前）は、狭いペインでは上の罫線を読まない（幅の広いペインで名前を挟む形は、今までどおり読む）。10 桁より狭いペインと合わせて、狭い幅で読めない場合が残る。
- 幅の出し方: 「画面から入力欄を読めない」と言うとき（`workers set`・`restart --closed` の `/clear`・watch の自動の再起動の見送り）は、文の後ろに、`#{pane_width}` で読んだペインの幅を添える（`（ペインの幅は N 桁。…）`）。幅が読めなければ添えない。
- 確認: 判定表は `crates/agents-harness/src/workers/trust.rs`（実物の折り返した画面と、折り返した別の種類の画面を対で持つ）と `crates/agents-harness/src/watch/core/sessions/auto_restart/draft.rs`（名前が幅を使い切った欄の、空・文が在る・折り返した文が在る例と、`❯` が下に無い・罫線が 1 本・10 桁未満の例）。
- 出どころ: 2026-11-15。別のリポジトリの Organizer の報告、Organizer の割り当て、Worker の測定と実装。

# 全部のセッションが終わった後に担当の途中の Worker を前の会話のまま開き直す

- 症状（実測）: 2026-11-15 09:32、全部のセッションが終わった（tmux のサーバが終わった）後、担当の途中の Worker を前の会話のまま開き直す道が無かった。`harness start` は `min_workers` の数だけ新しい会話で開き、`workers add` は会話を指す引数を持たず、`restart --resume` は動いているペインの会話しか続けない。別のリポジトリの Organizer は、`workers add` の後に各ペインへ `tmux send-keys` で `/resume <id>` を打って戻した。
  - 前の会話の id の出どころを測った（2026-11-16、Claude Code 2.1.325・tmux 3.4・WSL2、docs/host-measurement.md の隔離した環境、モデル haiku）。`~/.claude/sessions/<pid>.json` は、`/exit` で終わったときに消え、`tmux -S <socket> kill-server`（事故と同じ形）で終わったときにも消えた（hang-up を受けた Claude Code が自分で消す）。`kill -9` で終わったときだけ残った。`/clear` の後は、記録の `sessionId` が新しい会話の id に替わり、古い会話の記録（`~/.claude/projects/<名前>/<id>.jsonl`）は残った。どの終わり方でも、project のディレクトリの会話の記録は残り、`claude --resume`（値なし）の選択画面は、その会話の記録を新しい順に並べた（`/clear` と `/exit` の前の会話を含む）。
  - 実運用の `~/.claude/sessions` で、事故（2026-11-15）の時刻の記録は 1 つも残っておらず、clone agents-harness4 の死んだ記録の最新は 2026-10-26 の会話（435e5e96）だった。事故のときに動いていた会話（166bbc0f）は、会話の記録（最後の書き込みが 2026-11-15 09:32）にだけ残っていた。セッションの記録から選ぶ形は、古い会話を開いていた。
- 決定:
  - 下位コマンド `harness workers open --worker <番号> (--resume [<会話の id>] | --new) [--agent claude|codex] [--check]`。在る clone のペインを開く。clone は用意せず（無ければ止める）、`workers add` が在る clone に触らない決定と、`start` が開く数（`min_workers`）は変えない。`restart` は変えない。Organizer のペインからだけ打てる（Worker が自分を設定のフラグで確認なしに再起動する形を作らない）。
  - 数と置き場・範囲・起動の行（commit した `[launch]` と番号のプロファイル）・ペインの部品（`spawn::open_pane`）・信頼の画面の見張り・固定の古さの門・`worker_copy_files` の写し・`worker_add` のフェーズは、`workers add` と同じ部品を通す。開いたペインは `workers list` に数えられ、`workers remove` で閉じられる。
  - `--resume` か `--new` のどちらか 1 つを必ず付ける。既定は無い。続けない方がよい会話（最後の操作が事故の原因だった会話など）は、打つ側が `--new` を選ぶ。`--new` は `restart --new` と同じに、担当が作業中なら最初の入力で `harness tasks brief` を言う。
  - `--resume` の候補は、clone の project のディレクトリ（cwd の ASCII の英数字でない文字を `-` にした名前）の直下の、UUID の名前で 0 バイトより大きい `<id>.jsonl`。最後に書いた時刻の新しい順で、値なしの `--resume` は先頭を開く（パスを前に別のリポジトリが使っていたときは、このリポジトリの記録にある会話の先頭。→ [前にパスを使っていたリポジトリの会話は自動で選ばず取り込まない](./records.md#前にパスを使っていたリポジトリの会話は自動で選ばず取り込まない)）。セッションの記録が残っていれば（`kill -9` の後など）、その会話に名前と状態を足すだけで、選びには使わない。生きているセッションが動かしている会話は候補から除く。その clone で生きているセッションが在れば、`--resume` と `--new` のどちらでも止める（clone の作業ツリーに 2 つ目のエージェントを動かさない）。生きているかは `harness sessions` と同じ読み手で決め、記録の cwd が clone そのものと一致するものだけを見る。配下のディレクトリや symbolic link を通して始めたセッションは見えない（この限界は変えていない）。
  - 会話の id を指す `--resume <id>` は、小文字の UUID の形だけを受け付け（命令行に入れるため）、その clone の project のディレクトリの下に会話の記録が在ることを要る。別の clone の会話は、記録が無いので開けない。
  - `--check` は、clone・担当（Issue と段階）・候補の一覧（id・名前・最後の状態・最後に書いた時刻。新しい 10 件と、古くても開く会話と担当の記録が持つ会話を並べ、残りは件数にする。指せば、どの会話も開ける）・開く会話・担当の記録が持つ会話（割り当てと直近の報告の時の会話の識別子）との一致・置き場・フラグ・起動の行を出し、何も開かない。担当の記録は読むだけで、書かない。
  - Codex の Worker は `--new` だけ。Codex の thread の読みは別の形で、測っていない。
- 理由と却下した案:
  - セッションの記録から選ぶ案（最初の提案）: 上の実測のとおり、事故の形では記録が消え、残っていても古い会話を指した。却下。
  - `start` に続けるフラグを足す案: `start` は `min_workers` の外の clone（担当の途中の clone 3 と 4 など）を開けない。別の Issue で、`min_workers` の内の clone に限る形を提案できる。
  - `workers add` に引数を足す案、`restart` を拡張する案: 前者は `workers add` が在る clone に触らない決定を破り、後者は動いているペインを前提にする。
  - 既定を「続ける」にする案: 続けない方がよい会話があり、既定を置くと、打つ側が選んだことが残らない。
  - 担当の記録に前の会話の id を書き足す案: 担当の記録の形は変えない。割り当てと報告が持つ識別子は、`--check` が一致を示すために読む。
- 確認: 判定表は `crates/agents-harness/tests/workers_open.rs`（使い捨ての tmux・模擬の claude・仮の `HOME` の会話の記録。続ける・新しい・指した id・別の clone の会話・無いとき・番号が在るとき）と、`crates/agents-harness/src/workers/previous.rs` の単体テスト（候補の並び・id の形・選び）と `crates/agents-harness/src/workers/open_view.rs` の単体テスト（担当の記録の会話の印・候補の件数の絞り）。判定表は、生きているセッションの止め（両方の形）・Worker のペイン・ペインの数の上限・Codex の `--resume` の拒否・メタ文字を含む id（引用して harness に 1 つの引数として渡す）を、通る例と対で持つ。
- 出どころ: 2026-11-16。別のリポジトリの Organizer と agents-harness の Organizer の報告、Organizer の割り当てと設計の承認、Worker の測定と実装。

# 番号の印を持つペインは、別のリポジトリの中で作業していれば、打った側の Worker に数えない

- 症状（実測）: 2026-11-25。別のリポジトリの clone（仮の clone）から `harness workers remove --worker 2 --check` を打つと、同じ tmux のセッションに居る、元のリポジトリの実物の Worker 2 のペイン（番号の印を持つ）を、仮の clone の Worker 2 として出した。clone は仮の `repo2`、閉じるペインは実物になる形だった。
- 決定:
  - `worker_panes::find_workers`（`workers`・`restart --worker`・`stop`・`start` が共有する）で、番号の印を持つペインの作業の場所が、git の作業ツリー（自分か上に `.git` が在る）で、Organizer の clone の中でも Worker の clone でもないとき、そのペインは数えない。
  - 作業の場所がリポジトリの外（`/tmp` へ動いたシェルなど）か、エージェントが終わってシェルの置き場がそのまま Worker の clone の外のとき、今までどおり、印の番号で打った側の clone を指す。エージェントが居ないペインを印だけで数える決定（上の節）は、同じリポジトリの中では変えない。
- 理由と却下した案:
  - 印に clone のパスも入れる案: 印は `add` と `start` が付けるため、既存のペインの印と食い違う。作業の場所を読むだけで足りる。
  - リポジトリの外でも数えない案: エージェントが終わって `cd` したペインを減らす手段が無くなる。
- 確認: 判定表は `crates/agents-harness/src/worker_panes.rs` の単体テスト（別のリポジトリで作業する印つきのペインは数えない・同じリポジトリの Worker の clone とリポジトリの外の印は数える、の対）。
- 出どころ: 2026-11-25。ある Worker の作業の検収での Organizer の測定、Worker の実装。

# 「Worker N のペイン」と「ペインのエージェントの状態」は、それぞれ 1 つの規則で決める

- 症状（実測）: 2026-12-05、コードを読んだ検査。「Worker N のペイン」の決め方が 4 通り（`worker_panes::find_workers`・`restart --worker` の `resolve_target`・`--to worker:N`・`tasks list`）、`list-panes` の行の読み方が 3 通り、ペインのエージェントの状態の引き方が 2 通り（ペインの id で引くものと pid で引くもの）在り、同じ Worker で答えが食い違い得た。
- 決定:
  - 「Worker N のペイン」は `worker_panes::find_workers`（`list_panes` の行を `workers_in` が Worker のペインにする）だけが決める。`workers` の動詞・`restart --worker`・`stop`・`start` はそれを通る。Worker のペインを数える道（`workers`・`restart --worker`・`stop`・`start`）が `list-panes` の行を読むのは `list_panes` だけ。crate の全体では、ほかにも `list-panes` を読む所が在り（dashboard の全ペインとメッセージの宛先の tmux セッション）、行の読み方は後の節「list-panes の行は 1 つの部品が読み、「clone の中のセッション」は link を解く場所を読み手に置く」で 1 つにした。
  - `restart --worker N` は、`find_workers` のペインのうち番号が N のものを取り、その上に、呼ぶ側で見える条件を 2 つ足す: ペインがちょうど 1 つ（複数ならペインの id を並べて止め、`--pane` で指させる）と、エージェントが居るなら、そのエージェントが Worker N の clone で作業していること（そうでなければ作業の場所を言って止め、意図して指すのは `--pane`）。印を持つペインのエージェントが clone の外で作業しているものは `harness workers` が数え、`restart --worker` は再起動しない。再起動の対象を広げる向き（断っていたペインを再起動する）の変化は作らない。
  - `restart --worker N` は、打った側のペインの tmux セッションを、名前でなく id で指し、`workers` と同じ tmux の呼び出し（待ち 5 秒）を使う。
  - 「Worker N のセッション」（`message send --to worker:N`・`tasks list`）は、`Peer::works_in`（作業ディレクトリが clone かその下）だけが決める。役割が worker であることと同じ tmux のセッションであることは、`--to worker:N` が呼ぶ側で足す。`tasks list` は足さない。
  - ペインのエージェントの状態は、エージェントの pid で引く（`message::io::peers::Sessions` の `state_of`・`status_of`・`status_reader`・`peer_of`）。ペインの id では引かない。ペインの id は既定の tmux のサーバで調べるので、`-L`・`-S` で選んだサーバのペインは見つからないか、同じ id の別のペインになる。`workers list`・`workers remove`・`workers set`・`stop`・`restart --closed` がこの 1 つを通る。
  - `pane_agents`・`process_table` は `restart::other::target` に置いたままにする。`find_workers` が `restart::other::target` を読み、`restart::other::target` が `find_workers` を読む形になるが、`restart` と `workers` の相互の依存は前から在り、数は増やさない。移す先の `restart::record::agent_of` も `restart` の中にあり、crate の直下へ出しても対は消えない。（後で `agent_process`（crate 直下）へ移し、`workers::panes` が `restart` を読む形は無くなった。→ [docs/decisions/architecture.md / エージェントのプロセスと tmux の部品は crate 直下に置く](./architecture.md#エージェントのプロセスと-tmux-の部品は-crate-直下に置く)）
- 変わった答え（`restart --worker N`。どれも「断る → 断る」で文面が正確になるものか、「動く → 断る」で、「断る → 動く」は無い）:
  - 印を持つペインでエージェントが終わっている: 「ペインが 0 個」から、見つけたペインについて「エージェントが 0 個」へ。
  - 印を持つペインでエージェントがリポジトリの外（`/tmp` など）か Organizer の clone で作業している: 「ペインが 0 個」から、作業の場所を言って断る文へ。
  - 同じ番号に当たるペインが 2 つ（印を持つペインと、clone で作業する印の無いペイン）: 片方を再起動していたのが、ペインの id を並べて断る。
  - 1 つのシェルの下にエージェントが 2 つ: 2 個と数えて断っていたのが、ペインを 1 つと数え、`target_agent` が 2 つのエージェントで断る。
- 変わった答え（状態）: シェルと CLI が同じ名前のペインの Codex のエージェントが busy のとき、`workers remove` は状態を読めないとして通していた（状態が不明な Codex は clone の確認だけを掛ける）のが、busy と読んで止める。`-L`・`-S` のサーバのペインでは、別のサーバの同じ id のペインの状態を読み得たのが、そのエージェントの状態を読む。
- 残した写し（直さず、記録する）: 当時は `crates/agents-harness/src/watch/cli/task_alerts.rs` と `crates/agents-harness/src/phases/io/sessions.rs` の `seen_in` が、clone の中のセッションの照合を別に持っていた。後で `worker_clone::inside` の 1 つにした（→ 後の節「list-panes の行は 1 つの部品が読み、「clone の中のセッション」は link を解く場所を読み手に置く」）。
- 理由と却下した案:
  - crate の直下に「Worker のペイン」の部品を足す案: `restart::record::agent_of` を読むので `restart` との対が残り、数が減らない。構造を変える利益が無い。
  - `restart --worker N` を `resolve_target` の独自の探し方のまま残す案: `workers list` が数えるペインと `restart --worker N --check` が読むペインが食い違う状態が残る。
  - 印を持つペインのエージェントが clone の外で作業していても `restart --worker N` が再起動する案: `--closed` が、Worker N の clone で作業していないセッションへ `/clear` を送る。断りに変えない。
- 確認: 判定表は `crates/agents-harness/tests/workers.rs`（エージェントが終わった印つきのペインと、`/tmp` で作業する印つきのペインを、`workers list` と `restart --worker N --check` が同じペインとして読み、後者が理由を言って断る対）と、`crates/agents-harness/src/restart/other/target.rs`（`pick_worker_pane`: 1 つ・0 個・2 つ・clone の外）・`crates/agents-harness/src/message/core/target.rs`（`works_in`: clone そのもの・その下・名前の先頭だけ同じ隣）・`crates/agents-harness/src/message/io/peers.rs`（ペインの無い行が pid で見つかり、busy の Codex が止まる対）の単体テスト。
- 出どころ: 2026-12-05 のコード全体の検査。Organizer のコードの確認、Worker の実装。

# 呼び手の確認と計画の組み立ては 1 か所に置く

- 症状（実測）: 2026-12-05、コードを読んだ検査。ほかのペインに働きかける下位コマンド（`restart`・`workers`・`stop`）と、遅れたセッションの自動の再起動（`watch`）が、同じ手順を 1 つずつ持っていた。呼び手の確認の手順が 3 か所、「打てるのは Organizer のペインだけ」の判定が 3 か所（共有の関数が在り、2 つの呼び手が通っていなかった）、Worker のペインへ打つ前の確認の並びが 2 か所、再起動の計画の組み立て（フラグ → 起動の行 → 記録 → tmux の列）が 3 か所に在った。
- 決定（ふるまいと文面は変えない）:
  - 呼び手の確認は `restart::caller`: `from_pane`（`current_pane` の後の、同じサーバか・エージェントが居るか・ペインの中か）と、`role`（`AGENT_ROLE` を読む）、`require_organizer`（判定は 1 つで、文は問う側が渡す）。`restart::role::check_caller_role` と `workers` の `check_caller_role` は、自分の文を渡す薄い関数として残し、`stop` は自分の文をその場で渡す。（後で `pane_caller`（crate 直下）へ移した。`role`（`AGENT_ROLE` を読む）は `tmux_server::current_role` に 1 つにした。→ [docs/decisions/architecture.md / エージェントのプロセスと tmux の部品は crate 直下に置く](./architecture.md#エージェントのプロセスと-tmux-の部品は-crate-直下に置く)）
  - `stop` は、`from_pane` を通らず、自分の手順の順を持つ。打った側の確認の 4 つの手順のうち 3 つで答えが違うため: tmux の外では誤りでなくセッションの外の端末として進む・`-L`・`-S` を付けたときは `TMUX` のサーバの pid と届いたサーバの pid が違う（読めない）なら、誤りでなく「このペインは呼び手のペインでない」と答える（`check_server` は、違えば誤り、読めなければ通す）・エージェントが見つからないペインは、誤りでなくエージェントの無いペインとして進む。これらを `from_pane` に寄せると、どれかの答えが変わるので寄せない。Organizer の判定（`require_organizer`）だけを通る。
  - Worker のペインへ打つ前の確認は `message::io::pane_hold`: `lock_for_typing`（置き場を用意して宛先の lock を取る）・`gate`（画面、次に担当の phase を読み、呼ぶ側の判定に渡す）・`with_pane_width`・`notice_hold`（通知が要る事実）。どの状態を見送りにするか（`workers::set::gate` は作業中か報告済みの担当と入力欄、`restart::other::clear_gate` は終了していない担当・保留のメッセージ・入力欄）と、その文は呼ぶ側が持つ。lock は、今までと同じ区間を持つ: 事実を読む前に取り、打ち終えるか断るまで放さない（呼ぶ側が、返された `Lock` を持つ期間を決める）。
  - 再起動の計画の組み立ては `restart::assemble`: `flags`（argv と `Build` からフラグ）・`line`（起動の行。新しい会話にだけ、`root` で作業中の担当から作る最初の入力を付ける）・`Sequence::command`（記録と tmux の列）。時計は読まず、経路が読んだ時刻を渡す。自分のペイン・ほかのペイン・dashboard と watch が、同じ順で通る。誰を再起動するか・フラグの基準・会話の id・ユーザへの文は経路が持つ。`crates/agents-harness/src/watch/cli/session_actions.rs` は、記録した決定（[module の循環は共有部品を葉の置き場へ出して解く](./architecture.md#module-の循環は共有部品を葉の置き場へ出して解く)）のとおり、`watch/cli` に置いたまま。
- 変わった答え: `stop` が `AGENT_ROLE` を読む形が、UTF-8 でない値を空として読んでいたのから、置き換えて読む（`restart`・`workers` と同じ）ものに変わる。どちらも止めるが、止める文の「このペインの役割は …」に出る語が、「無い」から置き換えた値になる。ほかの答えと文面は変わらない。
- 入れなかったもの（写しでないため、または範囲が広いため）:
  - `stop` の `-L`・`-S` の場合の同じサーバかの比較: `check_server` と同じ入力で答えが違う（上）ので、寄せない。
  - 役割の語（`organizer`・`worker`）のリテラルが `restart::role` の外に在ること: 1 つの規則の写しでなく、1 つの語彙が複数の型に書かれている状態で、寄せるには共有の `Role` の型を決める必要があり、範囲が `hooks`・`launch`・`start`・`message`・`schedule`・`tasks` に及ぶ。別の変更にする。
- 確認: 組み立ては、経路ごとに、決めた入力で起動の行と tmux の列と記録の全部を固定する判定表を、組み立てを寄せる前の `main` のコードに足してから寄せた（自分のペインとほかのペインは `crates/agents-harness/tests/restart/restart.rs` の `the_plan_of_each_path_builds_the_whole_line_and_sequence_for_fixed_inputs`、dashboard は `crates/agents-harness/src/watch/cli/session_actions.rs` の `the_restart_of_a_launcher_pane_builds_the_whole_line_and_record_for_fixed_inputs`）。同じ判定表が、寄せた後も名前と期待の値を変えずに通る。Organizer のペインだけの判定は `restart::caller`（今は `crates/agents-harness/src/pane_caller.rs`）の単体テスト（Organizer は通り、Worker・知らない役割・役割なしは、問う側の文で止まる対）。
- 出どころ: 2026-12-05 のコード全体の検査。Organizer のコードの確認、Worker の実装。

# list-panes の行は 1 つの部品が読み、「clone の中のセッション」は link を解く場所を読み手に置く

- 症状（実測）: 2026-12-06、main 86b2fb82 のコードを読んだ検査。`tmux list-panes` の出力を読む所が、`worker_panes::list_panes`（`~|~` 区切りの 6 欄、`-s -t <セッション>`）・`message::io::pane::pane_sessions`（空白区切りの 2 欄、`-a`）・`watch::io::tmux`（空白区切りの 3 欄、`-a`）の 3 つに在った。上の節の「`list-panes` の行を読むのは `list_panes` だけ」は、Worker のペインを数える道に限って成り立っていた。「セッションがこの clone の中で動いている」の照合は `worker_clone::inside` に 1 つにしてあったが、呼ぶ側のうち、作業ディレクトリを CLI が書いたままで持つもの（`Peer` を作る `message::io::peers::peer_of`・担当の遅れの知らせ `watch::cli::task_alerts`）は、clone の側だけリンクを解き、作業ディレクトリの側は解いていなかった。
- 決定:
  - `list-panes` の行は、crate 直下の純粋な `pane_listing`（`PURE_ROOT_FILES`。マシンを読まない）が、書式（`format`）・区切り（`~|~`）・行（`ListedPane`: ペインの id・セッションの名前・window の id と名前・pid・コマンド・パス・Worker のオプションの値）・読み方（`parse`）の 1 組で持つ。読み手は、自分の範囲（`-a` か `-s -t <セッション>`）で `list-panes` を呼び、`parse` が返す行から要る欄を取る。空白は区切りに使わない（セッションの名前・window の名前・コマンドが空白を含む）。欄の数が揃わない行は飛ばし、id や pid の形の確かめは読み手が決める（dashboard は `%<数>` の id・数の pid・空でないコマンドだけを残す）。
  - 範囲まで 1 つにはしない。Worker の管理は 1 つのセッション（`-s -t`）を、dashboard とメッセージはマシンの全ペイン（`-a`）を読む目的で、`Tmux` の包みとサーバの選び方も別（Worker の管理は `-L`・`-S`、ほかは `TMUX` と既定のソケット）。それぞれが自分の呼び出しを持つ。
  - 「clone の中のセッション」の規則は `worker_clone::inside`（パスの要素で比べ、ファイルシステムに触れない）の 1 つ。リンクを解くのは、作業ディレクトリを CLI の記録から取る読み手の側で 1 度だけ行う: `peer_of`（`Peer.cwd`）・`task_alerts` の `collect`（行ごと）・`watch::io::sessions::in_clone::mark`（両側）。照らす相手の clone は、`worker_clone::clone_resolved`（`repo_root::resolve`）の解いた形。`Peer::works_in` は純粋なまま（`message/core` はファイルシステムを読まない）で、リンクを解かない。
- 実測（2026-12-06、`Path::starts_with` と `fs::canonicalize`）: 作業ディレクトリが実体のパスで clone がリンクを通る並び、その逆は、字面の比べでは偽、解いた比べでは真。clone `repo` と隣の `repo2`・`repo2/sub` は、どちらの比べでも偽。tmux のセッションの名前に空白が在る（`my session`）と、旧 `pane_sessions` は最初の空白で切るので名前が欠けずに読め、`list_panes` は名前を `-t` の 1 つの引数で渡し、dashboard は名前を読まない。どの読み手も、空白の名前で誤らなかった。
- 理由と却下した案:
  - 3 つの読み手を別の読み方のまま残す案: 1 つの tmux の一覧に 3 つの書式と 2 つの区切りが在り、欄を足す・名前に空白が入るたびに 3 か所を直す。区切りを別にする理由が無い。
  - `Peer::works_in` がリンクを解く案: `message/core` が `std::fs` を読む形になり、層の向きの検査（`crates/agents-harness/src/layering.rs`）に反する。
  - `workers::panes`（tmux の包み `tmux`・`socket_args`、ペインの一覧 `list_panes`・`workers_in`・`find_workers`・`WorkerPane`、window の名前 `window_names`）は、`restart`・`start`・`stop` が読んでいたので、crate 直下の `worker_panes` に移した。tmux・ps・`/proc` を読むので、純粋な `pane_listing` には入れず、マシンを読む crate 直下の module として `crates/agents-harness/src/layering.rs` の `MACHINE_ROOTS` に置く（`core` は読まない）。`stop` は `workers` を読まなくなり、互いに読む組は増えない。`worker_panes` は `watch::io::processes`（`proc_cwd`）を読み、これは `crates/agents-harness/src/worker_panes.rs`（移す前は `workers` の下）のときからある辺で、この件では動かさない（残る辺）。`watch` は `worker_panes` を読まない。
- 確認: `pane_listing` の単体テスト（空白を含むセッションの名前・window の名前・コマンドを欠けずに読む対、欄が揃わない行を飛ばし pid が数でなければ None の対）・`watch::core::tmux_panes` の単体テスト（読めない行を飛ばす表を新しい書式で読む。入力の形が変わったので、期待の値は変えていない）・`message::io::peers` と `watch::cli::task_alerts` の単体テスト（clone をリンクを通して記録したセッションは clone の中、名前の先頭だけ同じ隣は外、の対）。
- 出どころ: 2026-12-06。「Worker N のペイン」の決め方を 1 つにした作業の範囲の外に残った写しの整理。

# WSL の起動直後の start は /tmp の掃除の終わりを待つ

- 症状（実測）: 2026-12-09、WSL2（Linux 6.6.87.2-microsoft-standard-WSL2、Ubuntu 24.04）、systemd 255（255.4-1ubuntu8.18）、tmux 3.4、tmuxp 1.74.0、v2.53.0。WSL の起動直後に `harness start` を打つと、tmuxp がセッションを組んでいる途中で `error connecting to /tmp/tmux-1000/default (No such file or directory)` で止まった。`systemd-tmpfiles-setup.service`（`ExecStart` は `systemd-tmpfiles --create --remove --boot --exclude-prefix=/dev`。`/tmp` の規則は `D /tmp 1777 root root 30d` で、`--remove` は中身を消す）が、その時刻に 55 秒かけて動いていた。先に打った別のリポジトリの `start` が作ったサーバも届かなくなった。ソケットを消したのが tmpfiles であることは、時刻と規則からの推定で、削除の記録は無い。
- 決定:
  - `harness start` は、次の 4 つが揃うときに、掃除の終わりを待ってから起動する。判定は `crates/agents-harness/src/start/boot_cleanup.rs` の 1 か所に在る。`/proc/sys/kernel/osrelease` が `microsoft` か `wsl` を含む（大文字と小文字は区別しない）。`/run/systemd/system` が在る。PID 1 の起動からの経過（`/proc/uptime` − `/proc/1/stat` の starttime ÷ `CLK_TCK`）が 600 秒未満。`--boot` と `--remove` の両方を引数に持つ `systemd-tmpfiles` のプロセスが `/proc` に在る。
  - 待つ間は 1 秒ごとに掃除のプロセスを見直し、最長 300 秒で打ち切る。「起動直後」の 600 秒は、待ち始める前に 1 回だけ判定する。待ち始め・終わり・打ち切りは、起動した端末の標準エラー出力に 1 行ずつ出す。
  - 打ち切ったときと、待っている間にプロセスを列挙できなくなったときは、止めずに起動を続け、終わりを確認できないことと、途中で止まったら打ち直すことを言う。
  - 読めないもの（osrelease・uptime・PID 1 の stat・プロセスの一覧）があるときは、待たず、何も出さない。今までと同じに動く。
  - `--check` は待たない。同じ 4 つが揃うときだけ、`start` は待ってから起動することを、標準出力の「これからやること」の末尾に 1 行出す。揃わないときの出力は変わらない。何も書かないことも変わらない。
  - 待つのは `--check` でない `start` の、配置と設定を読んだ後、clone の用意と tmux の呼び出しの前。`harness workers add`・`harness restart` などには広げない。掃除の設定（tmpfiles の規則・`/tmp` の中身）は変えない。
- 測った条件: 2026-12-09、同じマシン。この起動の記録（`journalctl -b -o short-monotonic`・`systemctl show`）と、読むだけのコマンドで測った。WSL の再起動はしていない。
  - 一般ユーザの `systemctl` は、掃除の間は状態を読めない。`/run/systemd/private` は root だけが接続できる（`srwx------`）ので、system の D-Bus を使う。`dbus.socket` の待ち受けは起動から 107.73 秒で、掃除の終わり（107.57 秒）より後だった（`dbus.socket` は `sysinit.target` の後で、`sysinit.target` は `systemd-tmpfiles-setup.service` の後）。バスの場所を無いパスに向けた `systemctl show` は `Failed to connect to bus: No such file or directory` で終了コード 1 になる。
  - `/proc` は `hidepid` なしでマウントされ、一般ユーザが root のプロセスの `cmdline` と `/proc/1/stat` を読める。
  - カーネルの uptime はディストリビューションの起動からの時間ではない。この起動で PID 1 の starttime は 5199 tick（`CLK_TCK` 100）で、PID 1 はカーネルの起動の約 52 秒後に始まった。掃除は PID 1 の起動の約 0.5 秒後に始まり、約 56 秒後に終わった。
  - 起動時の別の実行 `systemd-tmpfiles --prefix=/dev --create --boot`（`systemd-tmpfiles-setup-dev.service`）と、毎日の `systemd-tmpfiles --clean` は `--remove` を持たない。
  - 測っていない: 起動直後の実機でこの判定が掃除を見つけること（ユーザが次に WSL を起動したときの観察に回す）。掃除のプロセスの `cmdline` は、unit の `ExecStart` から取った。
- 理由と却下した案:
  - `systemctl show systemd-tmpfiles-setup.service` の `ActiveState` と `Job` を読む案: 上の実測のとおり、待ちたい時間帯には読めない。読めないことを「掃除中」とみなすと、D-Bus の無い環境では、起動直後の `start` が毎回上限まで待つ。
  - `/run/dbus/system_bus_socket` が現れるまで待つ案: 掃除でなく D-Bus の順序に頼る。D-Bus の無い構成では、掃除が終わっていても起動直後は上限まで待つ。
  - 掃除がまだ始まっていない時間も待つ案: PID 1 の起動から掃除の開始まで約 0.5 秒で、その間に端末で `start` を打つことは無いと判断した。始まる前を見分けるには、unit が mask されている構成で上限まで待つ条件が増える。
  - 600 秒と 300 秒: 実測の掃除は 55 秒で、PID 1 の起動の約 56 秒後に終わった。`/tmp` の中身が多い起動ではこれより長くなるので、起動直後の幅は約 10 倍、待ちの上限は約 5 倍にした。幅の中でも、掃除のプロセスが無ければ待たない。
  - WSL の見分けに `WSL_DISTRO_NAME` を使う案: 環境変数は、起動の経路によって引き継がれない。
  - 打ち切ったときに起動を止める案: 判定の誤りや終わらない掃除で、`start` が使えなくなる。起動を続けて失敗しても、打ち直せば済む。
  - `TMUX_TMPDIR` を `/tmp` の外にする案と、tmpfiles の規則を変える案: 前者は、エージェントや人が打つ `tmux` が同じ値を持たないとサーバに届かない。後者はマシン全体の設定で、このリポジトリの持ち物でない。
- 確認: `start::boot_cleanup` の単体テスト（一時ディレクトリに置いた `/proc` の形の木で、待つ機械と待たない機械の対、掃除の終わり・上限での打ち切り・読めないときの対）。このマシンの起動直後でない状態で `start --check` の出力が変わらないこと。起動直後の実機の確認は、上のとおり残る。
- 出どころ: 2026-12-09。ユーザの決定（再発の防止を実装する。待つときは起動した端末にそう出す。判別は WSL の起動直後だけでよい）。

# harness start は tmux と tmuxp が PATH に無ければ、何も作る前に止まる

- 症状（実測）: `start` は tmux と tmuxp の有無を見ずに、Worker の clone を用意してから tmuxp を起動していた。tmuxp が無いと、clone を残してから「tmuxp が無い」で止まり、文面に入れ方が無かった。tmux が無いと、tmuxp は「tmux not found. tmuxp requires you install tmux first.」を出して終了コード 0 で終わるので、`start` は続けて Worker のペインを開き、`start: tmux を起動できない: No such file or directory (os error 2)` で止まった。2 つの Worker の clone は残った（harness 2.54.1・tmuxp 1.74.0・libtmux 0.61.0、PATH を git と tmuxp だけにした使い捨てのリポジトリの `start -d`、2026-12-26）。
- 決定: 起動は、何かを作る前に、tmux と tmuxp が PATH に在るかだけを見る。無いものを、入れ方と一緒に 1 行ずつ出し、終了コード 1 で止まる。`--check` は起動しないので見ない。バージョンや動くかどうかは見ない。
- 理由と却下した案: 途中で失敗すると clone が残り、tmux が無いときは原因を名指さない失敗になる。却下した案: tmuxp の文面だけに入れ方を足す（tmux が無いときは、その文面が出ない）。ハーネスが mise で tmux と tmuxp を入れる（初めて使う人のマシンに、頼まれていないものを入れる）。
- 出どころ: 2026-12-26。Worker の提案を Organizer が認めた。

# harness start は役割文を持たない在る clone を、警告でなく停止にする

- 症状（実測）: 測った値の記録は残っていない。起動係は、起動の直後に tmux へ画面を渡す。起動の前に出した 1 行の警告をユーザが見るのは、全部のペインが起動し終えた後になり、そのときには、役割文を持たないエージェントが動いている。
- 決定: 在る Worker の clone が役割文を持たないときは、`harness start` は警告を出して続けるのでなく、tmux を起動せずに止まる（直し方を出す。`--check` も同じ）。
- 理由と却下した案: 却下した案: 1 行の警告を出して起動を続ける（上のとおり、起動の後まで読まれない）。関連: [固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする](./sync.md#固定が引き継ぎより古い-clone-には-worker-のペインを開かず-clone-を進めてからにする)。
- 出どころ: 配布する文書に書かれていた理由を移した（決めた日と決めた人の記録は残っていない）。

# エージェントの Remote Control は起動のフラグの既定で有効にする

- 症状（実測）: 測った値の記録は残っていない。Remote Control が有効かどうかをユーザの環境の設定に任せると、テンプレートから作った別のマシンでは黙って無効になり、同じ手順で同じことができない。
- 決定: 起動のフラグの既定で、エージェントの Remote Control を有効にする。別の端末からセッションの状態を見て指示を送れるようにするためである。セッション名の prefix は役割ごとに付ける。切る人は `[launch]` の値からその引数を外す。セッションの名前に使う役割は、配置がペインのコマンドに付ける `AGENT_ROLE` から読み、tmux サーバの環境には入れない。
- 理由と却下した案: prefix の既定は hostname なので、付けないと 1 台の上の Organizer と Worker が名前で見分けられない。却下した案: 有効かどうかをユーザの環境の設定に任せる（上の症状）。`AGENT_ROLE` を tmux サーバの環境に入れる（既に動いているサーバで開いたペインでは空になる。起動係が `${AGENT_REPO_NAME}` を自分で入れるのと同じ理由）。
- 出どころ: 配布する文書に書かれていた理由を移した（決めた日と決めた人の記録は残っていない）。

# 再起動した Worker は ListAgents の起動時刻で確認し、notify_when_idle の予約に頼らない

- 症状（実測）: 別のリポジトリで、再起動した Worker の起動を notify_when_idle の予約の通知で確認しようとして、バージョンアップの確認が約 54 分遅れた（測った日付とバージョンの記録は残っていない）。
- 決定: 再起動した Worker は、ListAgents の起動時刻を自分で確認する。`harness watch` が遅れたセッションを再起動する場合も同じ。
- 理由と却下した案: 予約は古いプロセスに付くので、新しいプロセスの起動は知らされない。却下した案: 予約の通知を待つ（上の症状）。
- 出どころ: 配布する文書に書かれていた内容を移した（決めた日と決めた人の記録は残っていない）。

# tmux の配置の start_directory に相対パスを書かない

- 症状（実測）: tmuxp 1.74.0（libtmux 0.61.0・tmux 3.4）では、ペインの `start_directory` が相対のとき window の `start_directory` から解決し、window に無いと KeyError で異常終了する。測った日は残っていない。
- 決定: 配置には、ディレクトリ名も起動の引数も書かず、起動係が環境変数で渡す。`start_directory` に相対パスを書かない。
- 理由と却下した案: 環境変数は起動した場所に依存しない。却下した案の記録は残っていない。
- 出どころ: 決めた日と人の記録は残っていない。2026-12-30 に、Worker が `src/agents_harness/tmuxp.yaml` のコメントから移した。

# クラウドの Worker は workers add --cloud がセッションを起動してこのマシンに記録する

- 症状（実測）: Worker は Claude Code のクラウドのセッションでも動くが、手で起動するしかなく、設定も `harness workers` も知らなかった。2027-01-01、Claude Code 2.1.358 とこのリポジトリで測った。
  - 依頼から報告まで、新しいコンテナで 35 分。送ったメッセージは 1 通で、質問も deny も無かった。
  - `claude --cloud "<文>" --name <名前> --model sonnet` は端末を要る。擬似端末で足り、名前・View のアドレス・teleport のコマンドを出して終了コード 0 で終わる。
  - `claude -p "/clear" --cloud <id>` の後は、次のメッセージがセッションの最初の入力になる。1 つのセッションが Issue を順に受け持てる。
  - クラウドのセッションには `AGENT_ROLE` が無く、担当の記録とメッセージは Organizer のマシンにある。
  - クラウドのセッションの一覧・archive・削除のコマンドは見つからなかった。
- 決定:
  - 設定 `[launch] max_cloud_workers`（既定 0、0 以上）を足す。`min_workers` と `max_workers` はこのマシンの Worker だけを数える。
  - `harness workers add --cloud` は、擬似端末を作って `claude --cloud` を 1 回だけ起動し、終了コード 0 と View のアドレスの両方があるときに、`<state>/agents-harness/cloud-workers/<repo>/` に 1 件 1 ファイルで記録する。id とアドレスはリポジトリに書かない。
  - 名前は `cloud-<番号>` にする。数だけの引数は clone の番号として読むので、取り違えない。
  - 最初の文はハーネスが持つ（訳は `[language] message` の言語）。設定と追跡するファイルからは読まない。model は sonnet に固定し、`worker_flags` は渡さない。
  - `remove` は記録を消すだけで、人が archive か削除をするアドレスを出す。
- 理由と却下した案:
  - `harness cloud-check request` は起動のコマンドを表示するだけで起動しない（→ `docs/decisions/tasks.md` の「PR のチェックはクラウドのセッションで実行し、印と digest の付いた結果を読む」）。ここでは起動する。ユーザが、起動まで行うコマンドを指定したためである。`harness workers` は許可の規則で確認なしに通るので、既定の上限を 0 にして使うことを設定の commit にし、送る文はレビューを通らずに変えられないもの（実行ファイルの中の文）にする。
  - 表示だけにする案: ユーザが指定した形と違う。却下した。
  - `script` コマンドで端末を与える案: 引数の形が OS で違い、文をシェルの引用に通すことになる。却下した。
  - `claude` が失敗したときも記録する案: 無いセッションが数に入り、上限で追加が止まる。却下した。作られた可能性は、出力を表示して人に任せる。
- 確認: `crates/agents-harness/tests/workers.rs` が、代わりの `claude` で、上限 0・起動の失敗・アドレスの無い出力・記録・上限・削除を持つ。実物の `claude` での起動は、開発とテストでは行わない（セッションは人が 1 つずつ削除する）。
- 出どころ: 2027-01-01。設定とコマンドの形はユーザの決定で、実測は同じ日のもの。
