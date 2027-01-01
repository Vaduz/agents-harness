# sync — sync・自動のバージョンアップ・バージョンの固定・導入・pin

届けるファイルを派生リポジトリの clone に合わせる sync と、ハーネスのバージョンの固定（conf.d の 1 行）・導入（mise）・自動のバージョンアップ・
bootstrap が固定したバージョンを引く形の決定を置く。届けるファイルの一覧そのものは delivery、seed を当てる template は template、
tag と Release と資産は release に置く。固定と導入の今の形の全体は
[docs/distribution.md / 派生リポジトリへの配布](../distribution.md#派生リポジトリへの配布)にある。

# 届けるファイルは中身と実行権限の両方を同梱したバージョンに一致させる

- 症状（実測）: 入口の harness.py は shebang を持つのに実行権限が無く、直接は起動できなかった。agents-template と agents-harness の
  同じ commit（2026-09-26）で `git ls-files -s` を測ると、入口は 100644、起動係と検査器は 100755 だった。実行権限の無い
  .py は 28 本（部品と判定表を含む）。実行権限は更新の処理で派生へ写る作りだったが、owned のファイルを中身だけで比べていたため、
  中身が同じで実行権限だけを変えた 17 本は派生リポジトリに届かなかった。既製の linter の EXE001・EXE002 は、WSL と Windows では
  当てないと linter 自身の説明にあり、この WSL のマシンでは 22 本の食い違いがあっても 1 件も出さなかった（ruff 0.16.8）。
- 決定: 直接起動するもの（入口・起動係・検査器・判定表・hook の shell・git の hook）は shebang と実行権限を両方持ち、
  import されるだけの部品はどちらも持たない。19 本に実行権限を付け、部品 8 本の shebang を外した。食い違いは doctor の T14 が
  git の index の mode とファイルの先頭 2 バイトを比べて挙げる（ハーネスのリポジトリでは fail、派生リポジトリでは unknown。
  直すのはハーネス側のため）。sync は、中身が同じでも実行権限が違えば上書きの対象に数える。規則の今の正本は
  [docs/architecture.md / crate の module の配置](../architecture.md#crate-の-module-の配置)。
- 理由と却下した案: hook・CI・package.json・入口の内側は、どれもインタープリタにパスを渡して起動するので、実行権限が効くのは
  人が直接起動するときだけ。部品に shebang があると起動できるように見えるが、起動しても何もしない。規則を書いても、破ったことが
  機械で出ないなら守られないので T14 を足した。却下した案: 既製の linter の EXE001・EXE002（上の実測のとおり、マシンによって
  判定が変わる）。比べ方を中身だけに戻す案（T14 の「直したバージョンを取り込めば直る」が成り立たなくなる）。
- 追補（届けるファイルを追跡する理由）: ホストは起動した時点で決まった場所から読むので、導入より前に在る必要がある（新しい clone・
  クラウドのコンテナ）。
- 出どころ: 2026-09-26。ユーザの指示。規則と T14 は Worker の案を Organizer が承認し、更新の処理の変更は Organizer が範囲に加えた。

# 起動する package から呼び出し元の PYTHONPATH を外す

- 症状（実測）:
  - 起動先が Python の package だった頃の記録。派生リポジトリの入口を、呼び出し元の環境変数のまま起動すると、呼び出し元の PYTHONPATH が起動した先に届く。固定したバージョンの環境の Python は PYTHONPATH を
    site-packages より先に探すので、呼び出し元に PYTHONPATH があると、固定したバージョンではない agents_harness が起きた（2026-09-27、PYTHONPATH がある状態で init した clone の入口を
    起動して確認）。固定したバージョンではないコードが起きるので、バージョンを固定する意味が崩れる。
  - 今の形（harness は Rust の実行ファイル）の実測。harness 自身は PYTHONPATH の影響を受けない。影響を受けるのは、harness が起動する子と孫のうち、Python で書かれた道具である。
    2026-10-23、Ubuntu 24.04.4（WSL2。kernel 6.6.87.2）・mise 2026.10.17・yamllint 1.38.0（mise の pipx の backend。yamllint 自身の環境の Python は 3.15.0）・
    ハーネスのリポジトリの commit 581f6cd5 で、`yaml` の名前の package が ImportError を投げるだけの偽の置き場を PYTHONPATH に置き、
    `.github/workflows/checks.yml` を yamllint にかけた。yamllint を直接起動すると、偽の置き場が使われて ImportError で終了コード 1 になり、PYTHONPATH を置かなければ終了コード 0 で通った。
    PYTHONPATH を置いたまま `bootstrap lint` を起動すると、yamllint と actionlint が通って終了コード 0 になった。PYTHONPATH を置いたまま bootstrap を通さずに
    `target/debug/harness lint` を直接起動すると、yamllint は同じ ImportError で終了コード 1 になった。
    この直接起動の経路は、外す処理を main の頭に置いた後は、同じ手順で終了コード 0 になる（2026-10-23）。
- 決定: 派生リポジトリの経路では、固定したバージョンを起動するときに渡す環境から、呼び出し元の PYTHONPATH を外す。子と孫（guard・linter・doctor が起動するもの）にも届かない。
  この決定は、実行ファイルが main の頭で自分の環境から PYTHONPATH を外すこと（`crates/agents-harness/src/main.rs` の `drop_caller_pythonpath`）に引き継がれている。bootstrap の `unset PYTHONPATH` と、
  固定したバージョンの置き場へ渡し直す子の `env_remove`（渡し直す sync・自動のバージョンアップの sync・install の `template apply`）は、そのまま残してある。
  実行ファイルは、shim や `mise activate` から bootstrap を通さずに直接起動されても、起動する子と孫（linter・検査の steps・hook）に呼び出し元の PYTHONPATH を渡さない。
  外すのは PYTHONPATH だけである。検査の steps の cmd が自分で置いた PYTHONPATH は、その step の子に届く。
- 理由と却下した案: 子の環境から外せば、起動した先が起動する子と孫にも一度で効く。起動先が Rust の実行ファイルになった今は、固定したバージョンではないコードが起きる理由は消えた。
  残る理由は、検査の steps と linter（Python で書かれた yamllint など）に、呼び出し元の PYTHONPATH を届けないことである。呼び出し元の環境にある PYTHONPATH で道具が落ちたり、
  呼び出し元ごとに結果が変わったりするのを避ける。失うものは、派生リポジトリの検査の steps に呼び出し元の PYTHONPATH が届かないこと
  （要る検査は cmd の側に書く。例: `PYTHONPATH=src pytest`）。2026-09-27 の確認は、別の agents_harness を持つ偽の置き場を PYTHONPATH に置き、直す前は偽が起き、直した後は固定した
  バージョンの guard が deny を返すことで行った。却下した案: 外す処理を取り除く案（起動先が Rust の実行ファイルなので、実行ファイルには要らなくなったが、
  上の実測のとおり、外さないと呼び出し元に PYTHONPATH があるだけで yamllint が落ちる。ユーザの判断で残した）。
- 出どころ: 2026-09-27。Organizer（案 A の選択）。2026-10-23。外す処理を残すことをユーザが決めた（起動先が Rust の実行ファイルになった後に、残すか外すかを確認した）。理由と実測は今の形に書き直した。 2026-10-23。bootstrap を通さない直接起動でも子と孫に届かないように、外す処理を実行ファイルの頭へ移した（Organizer の割り当て。ユーザの判断のふるまいに合わせた）。

# sync --to は固定したバージョンのコードで届け直す

- 症状（実測）: `sync --to <tag>` は環境を入れ直した後に「いま起動している package の commit」を読んで
  いた。その時点で環境の metadata はすでに新しいバージョンのものなので「同じバージョン」と判定し、固定したバージョンの sync への渡し直しを飛ばして、
  新しいバージョンのデータ（届けるファイルの一覧・配線）を古いバージョンのコードで届けた（2026-09-27。init した clone の中から `sync --to` を起動して
  確認。uv 0.12.15・取得は GitHub から SSH）。直す前は渡し直しの行が出ず、直した後は「固定したバージョンの sync で、届けるファイルと配線を
  合わせ直す」の行が出た。
- 決定: いま起動している package の commit を、環境を入れ直す前に控え、入れ直した後に比べる。バージョンが変われば固定したバージョンの sync に
  渡し直し、同じなら渡さない。init も同じ経路を通る。今の実装では、この比べを mise の置き場（固定したバージョンの置き場と、いま
  起動している実行ファイルの場所）で行う。
- 理由と却下した案: 設計は「固定したバージョンの環境を作った後、その環境に sync があってバージョンが違えば渡し直す」であり、比べる対象は
  いま起動している package でなければならない。入れ直した後の値を読むと、新しいバージョンのデータを古いコードで届ける穴が開く。
  確認は、偽の環境でバージョンが変わる組と同じ組の対を判定表に置き、直しを戻すと落ちることで行った。
- 出どころ: 2026-09-27。Worker の実測（別の Issue の検証中）を Organizer が起票した。
- 追記（2026-12-29。docs/distribution.md から移した事実）: init も固定したバージョンの置き場が違えば同じく渡し直すのは、Organizer の
  判断（2026-09-30）である。

# sync --check の終了コードは届けたファイルの差だけで決める

- 症状（実測）: agents-template を origin から新しく clone し、固定したバージョンの環境を入れた直後（2026-09-27）、`sync --check` は
  届けるファイル・symlink・混ぜるキーの差がすべて 0 件でも、core.hooksPath の向け直しの 1 行を差に数えて 1 で終わった。
  doctor の T10 は `sync --check` の終了コードを見るので、同じ clone で fail になった。新しい clone では core.hooksPath は必ず未設定
  （clone に含まれない）なので、`git-hooks` より前に `sync --check` を回す CI の工程は常に落ちる。入口の `git-hooks` で向けた後は、
  `sync --check` は 0、doctor は fail 0 になった。
- 決定: `sync --check` の終了コードは、届けたファイル・symlink・混ぜるキー・記録の差だけで決める。core.hooksPath の向け直しは
  表示には残し、終了コードには数えない（向いているかは doctor の C12 が見る）。書く側の sync が core.hooksPath を向ける動きは
  変えない。T10 は届けたファイルの一致だけを見る。init の `--check` は core.hooksPath の向け直しを差に数えたままにした。
- 理由と却下した案: core.hooksPath は clone ごとの git の設定で、「届けたファイルが固定したバージョンと一致するか」とは別の事実である。
  混ぜると、新しい clone と CI が常に差ありに見える。別のフラグで分ける案も挙がったが、表示を残して終了コードから外す形で足り、フラグを足さずに済むので採らなかった。
  init の `--check` を sync に合わせなかった食い違いは、
  Organizer が意図どおりと承認した（2026-10-01）。
- 出どころ: 2026-09-27。Organizer の実測と判断。

# バージョンの固定は conf.d の 1 行で持ち、mise where で置き場を引く

- 症状（実測）: バージョンの固定を、固定ファイルの version・commit・取得元と、clone ごとに作る環境で持つ形では、clone を作り直すと環境が替わり、バージョンの食い違いを置き場で
  判定できなかった。ユーザの承認（2026-09-30）で、固定を mise のプロジェクトの設定 conf.d の 1 行に置き、固定ファイルは届けた記録だけを持つ形にした。doctor・init・version・
  SessionStart の知らせを、mise の置き場で動く形にする実装がこの決定である。
- 決定: 固定は conf.d の 1 行で持ち、道具の名前は package が固定で持つ（conf.d から読むのはバージョンだけ）。doctor・hook・CLI は
  `mise where` の置き場の package を見る。バージョンを答える `version` は 3 行（固定・入っている・起動している）で、bootstrap は自分のバージョンを
  持たない。SessionStart の package の知らせは 1 行だけで、起動している package の置き場が conf.d の置き場と違うときに restart を
  促す。入れている最中の待ちは mise の錠に任せ、入れられないときの知らせは bootstrap の 1 行だけにする。
  permissions.allow の旧い規則の取り下げは、今の配線がもう持たない規則だけに限る（和集合と打ち消し合わないため）。
  道具の導入を守る検査（守り B）は、`agents-harness` の実行ファイルを持つ道具が 1 つだけであることを見る。固定と導入の今の形の
  全体は [docs/distribution.md / 派生リポジトリへの配布](../distribution.md#派生リポジトリへの配布)にある。
- 理由と却下した案: 固定を clone ごとの環境から切り離すと、clone を作り直しても同じバージョンが起き、バージョンの食い違いを doctor が置き場で
  判定できる。判定表の mise は作業ディレクトリに閉じ、環境変数が揃わなければ判定表が始まらない形にした（ユーザの global の
  mise の設定・data・cache に触れないため。閉じた形に移す前の判定表が、ユーザの mise を 2 回起動した）。
- 出どころ: 2026-09-30。ユーザの決定と承認、Organizer の判断。

# バージョンはセッションの開始時に最新の Release へ自動でバージョンアップし、届いたファイルだけを commit する

- 症状（実測）: バージョンは人が `sync --to <tag>` でバージョンアップしており、新しい Release があることは知らされなかった。最新の解き方を測った
  （mise 2026.8.10、2026-09-30）。ユーザの HOME では gh の資格情報で private の Release を読め、cache が空で 426 ms、token を渡した
  別の回の cache ありで 12 ms。HOME を閉じて資格情報を渡さないと 404。既定の minimum_release_age ではその日に作った 4 つの
  Release が隠れた。閉じた mise（MISE_OFFLINE=1）では、終了コード 0 で何も出さなかった（0.01 秒）。同じ data の置き場への
  `mise install` を同時に 2 本起動すると、どちらも 0 で終わり（1.8 秒）、置き場は 1 つだった。同じ 1 行の変更の commit を作者を
  変えて 2 つの clone に作り、片方を push すると、もう片方の `git rebase origin/main` は重なる commit を落とした（git 2.43.0。
  作者と秒が同じだと 2 つの commit が同じ SHA になるので、作者を変えて測り直した）。
- 決定: `sync --to` の tag を省いたら（または `latest`）最新の Release にバージョンアップする。セッションの開始時（session-start-tools の最初）に、
  固定したバージョンより最新が新しければ自動で `sync --to` を起動し、届いたファイルと書き換えたものだけを明示して commit する。push は
  しない。commit は clone の git の hook を通し、落ちたらバージョンアップしたファイルをステージしたまま知らせる（後の決定で、ステージごと戻す形に改めた。→ [自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない](#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない)）。バージョンアップしない条件は、設定
  `[harness] auto_update` が false・git の操作の途中（merge・rebase・cherry-pick・revert・bisect）・ハーネスが触るパスに未 commit の
  変更がある、の 3 つで、バージョンアップせずに知らせる。最新は `mise latest` を 10 秒の上限で解き、解けないとき（mise が無い・終了コードが
  0 でない・出力が空・時間切れ）は何もしない。最新が固定より新しいときだけバージョンアップし、下げない。doctor の T13 は最新の Release との
  差で見る（分からなければ unknown）。バージョンアップした後の知らせは、restart で再起動することと、Organizer が全 Worker の再起動を
  確認することを含む。
- 理由と却下した案: ユーザの決定は、バージョンを基本的に常に最新にし、最新が維持されること。minimum_release_age はユーザの mise の
  設定に従う（ハーネスが自分で解くとユーザの設定と食い違う）。ハーネスが触るパスだけを汚れの判定にするのは、無関係な未 commit の
  変更でバージョンアップが止まり続けないため。各 clone が独立にバージョンアップし、push はしないので origin では競合せず、同じ中身のバージョンアップの commit は
  rebase が落とす。却下した案: GitHub の API で最新を解く形（検収の記録に、API は使わないとある。ユーザの mise の設定と資格情報に従う mise に
  任せる）。Codex の配線には
  session-start-tools が無いので、Codex だけのセッションは自動ではバージョンアップされない。Codex は Worker だけで、Claude の Organizer がバージョンアップして
  commit するので当面はそのままにした。
- 出どころ: 2026-09-30。ユーザの決定。Organizer の判断（最新の解き方・汚れの判定）と検収。
- 後の決定（2026-12-07）で、PR の形ではこの形を改めた（→ [PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む](#pr-の形ではセッションの開始時に自動ではバージョンアップせずorganizer-が-pr-で取り込む)）。
- 追補（同じマシンの複数の clone）: mise の導入は mise の置き場の錠に任せるが、github backend では測っていない。各 clone が作る同じ中身の commit は、先に main に入ったものと重なれば rebase が落とす。git 2.43.0 で、2 つの clone に同じ 1 行の変更の commit を作者を変えて作り、片方を push してからもう片方で rebase すると、「skipped cherry-picks」の案内が出た。
  `git merge --ff-only` と `git pull --ff-only` は、履歴が分かれているので止まる。

# mise に置き場が在るときは mise install を呼ばない

- 症状（実測）: mise 2026.8.10 の github backend では、手で置いた置き場に対して conf.d の固定が v 付きだと、`mise where` は置き場を
  引けるが、`mise install` は取得に行って 1 で終わる（v なしなら 0）。ネットワークに出られない判定表やマシンでは、入っているバージョンでも
  install が失敗する。入っていないバージョンは、閉じた mise（MISE_OFFLINE=1）の `mise where` が理由つきですぐ 1 を返した（置き場を引く
  where・install・最新を引く 3 つの組の合計で 0.22 秒。2026-10-01、mise 2026.8.10）。
- 決定: init・`sync --to`・install は、`mise where` が置き場を返し、その直下の harness を起動できるなら `mise install` を呼ばない。
  「入っている」はこの 2 つの条件で判断する。出力・終了コード・clone の変化は変えない。
- 理由と却下した案: 入っているバージョンに install を呼ぶと、offline で失敗するだけで得るものが無い。判定表の組み方も、手で置いた置き場に
  対して install を呼ばない形にそろえた。この判断は Organizer が承認した。
- 出どころ: 2026-10-01。Organizer。
- 追補（2026-12-29）: 置き場が在るのに、その直下の harness が無いか実行できないときは、`mise install --force` で入れ直す（`pin::mise::ensure_installed`。
  bootstrap の `install` も同じ）。mise はその置き場を「入っている」と数えるので、フラグの無い `mise install` は終了コード 0 で終わって何も直さず、
  init・`sync --to`・install が成功と扱っていた（mise 2026.10.17 で、実行ファイルを消した置き場と mode 644 にした置き場を、隔離した mise で測った。
  どちらも `--force` で直った）。展開の途中で SIGKILL を送った置き場は、`mise where` が 1 を返し、次の `mise install` が入れ直したので、この形には
  当たらない（mise 2026.10.17）。bootstrap で入れ直すのは `install` だけで、guard とほかの呼び出しは置き場に触れない。置き場は clone の間で共有で、
  timeout の短い呼び出しの途中で打ち切られないようにするためである。

# mise の versions host への問い合わせを止め、private の名前を送らない

- 症状（実測）: 新しい mise（2026.9.17）は、github backend の道具を入れるとき、GitHub の API の前に mise の作者が運営する集約先
  （mise-versions の host）へ private のリポジトリ名と tag を問い合わせた（2026-10-01、`MISE_VERBOSE=1`、install の最初に 4 回）。
  `MISE_USE_VERSIONS_HOST=false` を渡すと 0 回で、api.github.com だけになった。ユーザの mise 2026.8.10 は問い合わせない。要求は
  閉じた port の proxy で止めて数えた（マシンの外へは出していない）。2026.9.17 で何も設定しないと、再試行を含む要求の行が 20
  （api.github.com は 16）で、次の 4 つのどれでも集約先は 0 回になった（api.github.com は 16 のまま）: 環境変数、trust した clone の
  conf.d の `[settings]`、グローバルの設定、環境変数を export した bootstrap の経由。trust していない clone（閉じた state に新しく作った
  clone）の conf.d に `[settings]` を足すと、どちらのバージョンも「Config files … are not trusted」で `mise where` が 1 で終わった
  （`[tools]` だけの conf.d は trust を求めない）。
- 決定: bootstrap が mise を起動する前に `MISE_USE_VERSIONS_HOST=false` を export する。実行ファイルは process の頭で同じ変数を環境に置き、
  mise を含む全部の子に受け継がせる（ユーザのグローバルの mise の shim から起動した init や `sync --to` は bootstrap を通らない
  ため）。届ける conf.d には `[settings]` を書かない。README の導入に、ユーザのグローバルの設定で
  `mise settings set use_versions_host false` を案内する。
- 理由と却下した案: ユーザの判断は、private のリポジトリ名を外に出さないこと。却下した案: 届ける conf.d の `[settings]`（trust を
  求められ、新しい clone で届けた bootstrap が harness を起動できなくなる）。mise を起動する箇所ごとに変数を付ける形（process の頭で
  1 度置けば、bootstrap の export と同じ範囲に効き、付け忘れが無い）。リポジトリの中でユーザが手で打つ mise は、README の
  グローバルの設定でだけ止まる（ユーザに伝えた。クラウドのセッションは例外で、bootstrap がこの設定を書く。→
  [クラウドのセッションでは mise のグローバルの設定で versions host を無効にする](#クラウドのセッションでは-mise-のグローバルの設定で-versions-host-を無効にする)）。別の観察: mise 2026.9.17 は、設定・data・cache・HOME をすべて一時ディレクトリに
  向けても、最初の起動の移行処理でユーザの config.toml を読みに行く（読むだけで、更新時刻と中身は変わらなかった）。
- 出どころ: 2026-10-01。ユーザの判断。Organizer の承認。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - mise の集約先への問い合わせ（2026-10-01、このマシンの WSL2）。mise.run から入れた mise 2026.9.17 と、ユーザの
    mise 2026.8.10 を、設定・data・cache・state・HOME・XDG を一時ディレクトリに閉じて起動した。要求は閉じた port（127.0.0.1:9）の
    proxy（HTTPS_PROXY ほか）で止め、マシンの外へ出していない。`MISE_VERBOSE=1` で、conf.d に `v1.0.0-rc.1` を固定した clone の
    `mise install github:Vaduz/agents-harness@v1.0.0-rc.1` が試みた URL を数えた。
    - 2026.9.17 で何も無い場合: 集約先の 2 つの URL（releases/v1.0.0-rc.1 と releases?page=1）を試みた（proxy で止まるので、
      再試行を含めて要求の行は 20）。api.github.com の行は 16。
    - 2026.9.17 で変数 `MISE_USE_VERSIONS_HOST=false`・trust した clone のプロジェクトの conf.d の `[settings]`・グローバルの設定・変数を
      export した bootstrap の経由: 集約先は 0 回。api.github.com の行は 16 のまま。
    - 2026.8.10: 何も無い場合も 0 回。use_versions_host は読み、trust した clone のプロジェクトの conf.d の値を `mise settings get` で
      false と答えた。
    - trust していない clone（閉じた state を新しく作った clone）の conf.d に `[settings]` を足すと、どちらのバージョンも「Config files in … are not
      trusted」で、`mise where`・`mise ls --current` が 1 で終わった。`[tools]` だけの conf.d では trust を求めない。
    - `mise settings set use_versions_host false` は、どちらのバージョンでもグローバルの設定（閉じた MISE_GLOBAL_CONFIG_FILE）に
      `[settings]` の 1 行を書いた。
    - 2026.9.17 を一時ディレクトリに入れた後、ユーザの mise の置き場（~/.config/mise・~/.local/state/mise・~/.local/share/mise・
      ~/.cache/mise）に変わったファイルは無かった。
- 追記（2026-12-29。docs/package.md から移した事実）: 止める形は 3 つ重ね、どれも効く範囲がほかで覆えない。(1) 届けた bootstrap が
  `unset PYTHONPATH` と同じ行で変数を export する（bootstrap 自身の mise where・install と、起動する harness とその子に効く）。(2) harness が
  process の頭で `pin::mise::keep_versions_host_off()` を呼ぶ。(3) `mise use -g` の前にユーザのグローバルの設定を案内する（`mise use -g`・
  `mise upgrade` と、ユーザがリポジトリの中で手で打つ mise に効くのはこれだけで、ハーネスはユーザの設定を書かない。クラウドのセッションは
  例外）。ユーザの環境の値
  （true）も上書きする。届ける中身が [tools] だけであることは判定表 crates/agents-harness/tests/lib_delivery.rs が見る。

# prerelease のバージョンは固定に使えず、sync と init が拒む

- 症状（実測）: rc の tag で導入を確認したとき（2026-10-01、mise 2026.8.10 と 2026.9.17）、`mise install github:…@v1.0.0-rc.1` は
  v を外した置き場に入れるが、mise は conf.d に書いた prerelease のバージョン `v1.0.0-rc.1` を v を残した名前の置き場に結び付けた。
  そのため、届けた bootstrap のバージョンなしの `mise where` は not installed を返し、harness を起動できなかった（guard が全部を止め、
  doctor も起きない）。コマンド引数の `@<tag>` の形は、GitHub のバージョンの一覧（cache を含む）で解けるので引けていた。prerelease でない
  バージョン（固定 v1.0.0・置き場 1.0.0）は、ネットワークに出ない実験でどちらも bootstrap が起きた。
- 決定: prerelease のバージョン（頭の v と数の並びの直後に `-` が続くもの）を固定に使わない。`sync --to`（`--check` を含む）・init（バージョンが
  どこから来ても）・固定を書く口が、理由を出して 1 で終わり、何も書かない。自動のバージョンアップは、最新が prerelease なら黙る。
  release-check は prerelease の tag を受け続ける。rc は資産と導入の確認に限る。判定表の置き場の規則は、実際の install と同じく
  頭の v を外した名前にそろえた。
- 理由と却下した案: 固定に書ける形で、届けた bootstrap が置き場を引けないと、guard が全部を止める。却下した案: bootstrap が conf.d の
  バージョンを読んで `mise where …@<tag>` の形で引く（その時点では、ネットワークかバージョンの一覧の cache が要り、MISE_OFFLINE では引けないと
  判断した。のちに別の理由で bootstrap がバージョンを渡す形になったが、prerelease を v 付きで渡しても結び付かないので、この決定は
  そのまま残る）。prerelease の固定を v を外して書く形（conf.d に書く値は tag の文字列のままにする、という記録済みの決定と食い違う）。mise の上流に
  食い違いを報告する形（手元の判断を待てない）。
- 出どころ: 2026-10-01。Worker の確認の報告を受けた Organizer の判断。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - 実測（mise 2026.8.10）— github backend の `mise where` は、prerelease の語の付くバージョン（v1.0.0-rc.1・-alpha・-beta.2・-pre）
    では、頭の v を残した名前の置き場だけを引き、v を外した名前の置き場は引かない。`-` の付かないバージョン（v1.0.0）と v1.0.0-probe は
    どちらの名前でも引ける。install は v を外した名前に入れるので、prerelease のバージョンは固定に使えない。
  - prerelease のバージョンの置き場の食い違い（v1.0.0-rc.1 の確認、2026-10-01）。
    mise 2026.8.10 と 2026.9.17 のどちらも、`mise install github:Vaduz/agents-harness@v1.0.0-rc.1` は頭の v を外した名前の置き場
    （installs の下の github-vaduz-agents-harness/1.0.0-rc.1）に入れた。conf.d に `"v1.0.0-rc.1"` を固定した clone では、届けた
    bootstrap のバージョンなしの `mise where github:Vaduz/agents-harness` が not installed を返し、harness を起動できなかった（guard が全部を
    止め、doctor も起きない）。`@<tag>` を付けた `mise where` は、バージョンの一覧の cache で解けて引けた。prerelease でないバージョン（固定
    v1.0.0・置き場 1.0.0）は、ネットワークに出ない実験で、どちらのバージョンでも bootstrap が起きた。
- 追記（2026-12-29。docs/package.md から移した事実）: 判定は `pin::version::prerelease_refusal` の 1 か所で、固定を書く
  `pin::files::write_version` も書かない。`sync --to` と init は mise も起動せずに断る。判定表が手で置く置き場は tests/common の `ClosedMise::place`。

# conf.d の固定のバージョンは tag の名前（v 付き）にそろえて書く

- 症状（実測）: 同じバージョンでも固定の書き形が 2 つ混ざった。セッションの開始時の自動のバージョンアップは、`mise latest` の答えをそのまま使い、v を
  付けない `"1.0.2"` を書いた。人が打つ `sync --to v1.0.2` と init は、渡された文字列をそのまま書き、`"v1.0.2"` になった。
  agents-template の Organizer の実測（2026-10-04）では、複数の Worker の clone が自動のバージョンアップの commit を別々に作り、Organizer の
  clone の `sync --to v1.0.2` と届けるファイル 11 本の中身は同じなのに、固定の 1 行だけが違った。そのため `git pull --rebase` が
  同じ中身として落とせず、衝突した。別の派生リポジトリでは、v 付きだった固定が自動のバージョンアップで v なしになっていた。mise はどちらの
  形でも同じ Release を入れ、固定と入ったバージョンを比べる判定（doctor の T13 など）は頭の v を外して比べるので、判定は落ちない。
  判定表は最新の答えを `v0.0.2` のように v 付きで返す偽物を使っていたが、実際の `mise latest` は v なしで答えるため、
  不具合が判定表に出なかった。
- 決定: 固定に書くバージョンは tag の名前の形（v 付き）にそろえる。数字で始まるバージョンの頭に v を足し、それ以外は前後の空白を落とすだけにする
  1 つの関数を pin に置き、自動のバージョンアップが引いた最新・固定を書く口・`sync --to` の入口・init の使うバージョンの 4 か所に当てる。
  `sync --to` の `--check` と init の比較も、そろえた形と今の固定の文字列を比べる。同じバージョンで書き形だけが違う固定は、`sync --to`
  と init が書き直し、`--check` は 1 を返す。自動のバージョンアップは、同じバージョンで書き形だけが違う固定を書き直さない（新しいバージョンへバージョンアップするときに
  1 度にそろう）。
- 理由と却下した案: conf.d に書く値は tag の文字列のままにするという記録済みの決定（バージョンを取り違えない）に実装を合わせた。Release の
  tag は release-check が v 付きの形に限るので、v を足しても別の Release を指さない。却下した案: v なしにそろえる形（記録済みの
  決定を改め、人が打つ `sync --to v1.0.2` も v を外して書くことになり、tag の名前と固定の値が食い違う）。v なしで書かれた固定を
  書き直す専用の経路（衝突が起きるのは別々の clone が同じバージョンへのバージョンアップの commit を作るときだけで、3 つの書き口が同じ形を書けば
  足りる）。注意: 固定を書くのはバージョンアップする前のバージョンのコードなので、この直しを含むバージョンへの最初のバージョンアップは、自動のバージョンアップが v なし、
  `sync --to <tag>` が v 付きを書き、もう 1 度だけ混ざる。そのバージョンアップでは、各派生リポジトリの clone で書き口を 1 つにそろえる。
- 出どころ: 2026-10-04。agents-template の Organizer の共有（上の実測）。Worker の案を Organizer が承認した。
- 追記（2026-12-29。docs/package.md から移した事実）: そろえる関数は `pin::version::tag_form` で、当てる 4 か所は `pin::mise::latest` の戻り・
  `pin::files::write_version`・`sync --to` の入口・init の使うバージョン。mise は v の付いた値も付かない値も同じ Release に解き（先に v の付いた
  tag を引く）、github backend の `mise latest` は v を外して答える（1.0.2。輸出元のリポジトリでの実測、2026-10-04）。

# CI でハーネスを入れる工程は MISE_GITHUB_TOKEN で token を渡す

- 後の決定が変えた点: PAT の secret は使わず、job の token を `MISE_GITHUB_TOKEN` に渡す形に替わった。変数の名前と、工程の env に置くことは変わらない。（→ [CI でハーネスを入れる工程は job の token を渡し、secret を使わない](#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)）
- 症状（実測）: 派生リポジトリの CI（2026-10-02、jdx/mise-action@v4・mise 2026.8.10）で、固定したバージョンのハーネスを入れる工程が
  private の Release の資産を取れず失敗した（定期実行の lint の workflow が、前夜に失敗していた）。mise-action は既定でその workflow の
  token を後の工程の `MISE_GITHUB_TOKEN` に書き出し、mise は `MISE_GITHUB_TOKEN` を `GITHUB_TOKEN` より先に読む。そのため、工程の env に
  `GITHUB_TOKEN` だけで secret を渡しても、workflow 自身の token が使われて取れない。工程の env に `MISE_GITHUB_TOKEN: ${{
  secrets.<名前> }}` を置く形では取れた。
- 決定: agents-harness の contents の read だけを持つ fine-grained PAT を派生リポジトリの secret に置き、ハーネスを入れる工程の env に
  `MISE_GITHUB_TOKEN` として渡す。書き場所は
  [設定 / [github] と [node] の節](../../src/agents_harness/docs/configuration.md#github-と-node-の節)の `[github]` の項目の下の子の
  項目にし、測った条件を添える。job や workflow の env・mise-action の入力は確認していない形として明記した。README には足さない。
- 理由と却下した案: 渡し方に落とし穴があり、落ちてから気付く形のため、文書に条件つきで書く。読み取り専用の deploy key（SSH）は git の
  取得用で、Release の資産には使えない。却下した案: 工程の env の `GITHUB_TOKEN`（上の実測で取れない）。doctor に、CI の workflow が
  `MISE_GITHUB_TOKEN` を渡しているかを見る項目を足す形は、判定の変更なので別の候補に回した。
- 出どころ: 2026-10-02。派生リポジトリの Organizer の共有（上の実測）。Organizer の承認。

# CI の PAT には attestations の read も足す

- 後の決定が変えた点: 文中の「Release の資産には attestations が無い」は、当時のもの。immutable releases を有効にした後に公開する Release には release attestation が付く（→ [GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](release.md#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。
- 後の決定が変えた点: 届ける workflow と文書は PAT を案内しない。PAT の secret を自分で使い続けるリポジトリには、この記録の権限の条件が今も当たる。（→ [CI でハーネスを入れる工程は job の token を渡し、secret を使わない](#ci-でハーネスを入れる工程は-job-の-token-を渡しsecret-を使わない)）
- 後の決定が変えた点: 文中の release.yml は外した。Release の資産は手元で作って付けるので、attestations を付ける場所は workflow から手元の手順に変わった（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](release.md#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: 派生リポジトリの CI（2026-10-07、jdx/mise-action@v4 が入れる mise 2026.10.3）で、contents の read だけを持つ
  fine-grained PAT を `MISE_GITHUB_TOKEN` に渡すと、固定したバージョンのハーネスを入れる工程が `GitHub artifact attestations verification error for
  github:Vaduz/agents-harness@2.0.1: API error: GitHub API returned 403 Forbidden: Resource not accessible by personal access token` で
  失敗した（run 37587884415）。token が無いときの 404 からは進んでいるので、token は効いている。PAT に attestations の read を足すと、
  同じ mise の同じ工程が通った（run 37588291178。install は 986 ms）。同じ形の PAT は、mise 2026.8.10 の CI（2026-10-02）では通っていた。確認が入ったバージョンと、API の失敗の扱いが変わったバージョンは、間のバージョンを測っていないので分からない（mise の CHANGELOG には、github の backend の attestations の確認が 2025 年末から在る。fatal 側に倒したバージョンの記載は見つからなかった）。
- 決定: PAT の権限は contents の read と attestations の read の 2 つにする。文書（設定を埋める / 言語と GitHub と文書）と、doctor の
  GH-token の案内の文面にそう書く。点検は PAT の権限を読めないので、判定は変えず、案内の文だけを直す。PAT に attestations の read を足せない
  ときの代わりの形は、ハーネスを入れる工程の env に `MISE_GITHUB_GITHUB_ATTESTATIONS: "false"` を置く形で、文書に 1 文だけ残す。
- 理由と却下した案: mise 2026.10.3 のソースでは、github の backend が資産を取った後に `GET /repos/{owner}/{repo}/attestations/sha256:<digest>` を
  引き、404 は「attestations 無し」で通す。404 以外の失敗は API の失敗になり、設定 `provenance_api_failures_fatal`（既定 true）が
  true の間は install の失敗になる。fine-grained PAT でこの API を引くには attestations の read が要る（GitHub の REST の文書）。
  agents-harness の Release の資産には attestations が無く（private で、release.yml に付ける工程も無い）、権限を足した PAT の引きは 404 を返して
  通る。手元の scratch の mise 2026.10.3（公開の `github:koalaman/shellcheck`・token 無し・`MISE_USE_VERSIONS_HOST=false`）で、既定では確認の
  工程が走って「attestations 無し」で通り、`MISE_GITHUB_GITHUB_ATTESTATIONS=false`・`MISE_GITHUB_ATTESTATIONS=false`・ツールごとの
  `github_attestations = false` のどれでも工程が走らず通った。却下した案: 工程の env で確認を切る形を主にする（権限は増えないが、
  ユーザが PAT に権限を足す形で通った実測があり、確認を生かしたまま通る側を主にした）。配る pin に `github_attestations = false` を持たせる形
  （派生リポジトリの手元の環境にも効き、CI の工程に依らず確認を外す）。release.yml で Release に attestations を付ける形（この account の
  private のリポジトリで作れる裏が取れていない。未決として残した）。`MISE_PROVENANCE_API_FAILURES_FATAL=false`（確認は試しつつ失敗を
  警告にするが、権限の不足を黙って通す）。403 の再現は、秘密の値を Worker に渡さない規則により手元では行わず、上の 2 つの run の実測と
  mise のソースの読みを根拠にした。
- 出どころ: 2026-10-07。派生リポジトリの Organizer の報告（上の 2 つの run）。Worker の調査と、Organizer の判断（PAT に権限を足す形を主にする）。

# CI でハーネスを入れる工程は job の token を渡し、secret を使わない

- 症状（実測）: ハーネスのリポジトリを公開すると、Release の取得に PAT は要らなくなる。token を渡さない工程は、IP ごとの匿名の上限
  （1 時間 60 回）で落ちることがある。測った条件: 2026-12-26、WSL2、mise 2026.10.17、空の HOME、`MISE_USE_VERSIONS_HOST=false`、token 無し、
  公開の `github:koalaman/shellcheck` をハーネスの代わりにした、CI の入れる工程と同じ形の install は、GitHub の API を 19 回呼んだ。
  上限を使い切った状態では 403 で失敗し、無効な token を渡すと 401 で失敗して token 無しには戻らなかった。2026-10-03 の派生リポジトリの
  CI では、GitHub の用意した runner の token の無い工程が、最初の問い合わせから残り 0 の 403 で失敗した。job の token（`Contents: read` と
  `Metadata: read` だけ）は、ほかの公開のリポジトリの Release を取れた（このリポジトリの CI。2026-10-05 の mise 2026.10.2 と 2026-10-15 の
  mise 2026.10.11 が、`github:rust-cross/cargo-zigbuild` を含む 9 個の道具を入れた）。
- 決定: 届ける workflow は、入れる工程の env に `MISE_GITHUB_TOKEN: ${{ github.token }}` を置く。secret `AGENTS_HARNESS_READ_TOKEN` は使わない。
  github.com の外の GitHub は確かめていないので対象にせず、`[github] workflows = false` にして自分で書くよう案内する。
- 理由と却下した案: secret を作る手順が要らず、期限の切れた PAT で失敗することも無い。却下した案: `github.server_url` で github.com かどうかを
  分け、それ以外では secret を渡す式（確かめていない GitHub 向けの経路が増え、doctor が読む形も増える）。token を渡さない（匿名の上限で
  失敗する）。
- 出どころ: 2026-12-26。Organizer の判断（Worker の式の案を、job の token だけに替えた）。Worker が測った。

# 自動のバージョンアップの commit の上限は hook の予算の残りにし、停止した理由を記録する

- 症状（実測）: commit 前の検査に 4 分近くかかる派生リポジトリで、自動のバージョンアップの commit が上限 120 秒に当たった（2026-10-04）。
  同じ 12 ファイルの commit の pre-commit は、検査の工程だけで 254.6 秒、commit 全体で約 4 分だった。上限で git だけが SIGKILL で
  終わらされ、`.git/index.lock` とステージが残り、検査のプロセス（親が init になった `check hook`）は動き続け、知らせの理由は
  「不明」になった。使い捨ての repo で、子を持つ pre-commit の途中の `git commit` を 3 つの形で停止して測った（git 2.43.0、WSL2、
  2026-10-04）。git だけに SIGKILL: index.lock が残り、pre-commit の子が動き続け、ステージが残る。git のプロセスグループに
  SIGTERM: git が自分で index.lock を消し、子は残らず、ステージは残る。プロセスグループに SIGKILL: 子は残らないが index.lock は残る。
- 決定: commit の上限は、session-start-tools の hook の予算（配線の timeout の内側）の残りから止めるための猶予を引いた時間にし、
  固定の秒数は外す。commit は新しいプロセスグループで起動し、上限に当たったらグループに SIGTERM を送り、猶予の間に終わらなければ
  SIGKILL を送る。SIGKILL まで要ったときだけ、停止する直前に見た index.lock と同じ device と inode のファイル、および停止した git の
  pid を名前に持つ一時の index（pathspec 付きの commit が作る）を消す。ほかのプロセスの lock は触らない。ステージは残す（後の決定で、ステージごと戻す形に改めた。lock を消すのは、戻すより前）。
  commit できなかった理由と git の出力の全文は、git-dir の中の記録（`git rev-parse --git-path` で引く、clone ごとの 1 ファイル）に
  上書きで残し、commit できたら消す。知らせには理由の最後の 1 行と記録の置き場を載せ、上限に当たったときの理由は
  「commit が N 秒で終わらなかった」と出す。次のセッションの開始時は、最新を問い合わせる前に記録を見て、記録に挙げたパスが
  まだ未 commit ならバージョンアップせずに前の記録を知らせ、clean なら記録を消して進む。doctor には項目を足さない（知らせる時は次のセッションの頭で足りる、という Organizer の判断）。
- 理由と却下した案: 原因は、上限が検査より短いことと、打ち切りが git だけを停止することの 2 つと読めた。記録を git-dir に置くのは、
  ステージが clone ごとの状態であり、作業ツリーの外なので派生リポジトリの clone を汚さないため。却下した案: commit を hook から切り離して
  裏で回す形（index.lock を数分持ち、再起動したセッション自身の git add と commit が落ち、結果をその場で知らせられない）。
  `--no-verify`（commit 前の検査を通すという決定から外れる）。記録を作業ツリーの tmp/ に置く形（派生リポジトリが tmp/ を無視して
  いるとは限らず、clone を汚しうる）。ホームの state に置く形（clone をまたぐので clone ごとの鍵が要り、ユーザの置き場に書く）。
  代償: 検査の長いリポジトリでは、新しい Release の後の最初のセッションの開始が検査の分だけ待つ（Release ごとに clone ごとに
  1 回）。以前の 120 秒は、同時に起きた clone の検査を短く切る働きもしていたので、同時に再起動すると各 clone が同時に長い検査を
  回し、検査の失敗で止まりうる。その場合も記録に全文が残り、次のセッションの頭で知らされる。
- 出どころ: 2026-10-04。派生リポジトリの Organizer の実測と共有。Worker の案を Organizer が承認した。

# 自動のバージョンアップの記録は今の欄名だけを読む

- 症状（実測）: 2026-10-17（main 37c2a61）。git-dir に残す記録の step の欄は、`バージョンアップ:` に改めた後も、v2.4.0 以前が書いた旧欄名 `上げ:` を読む分岐
  （`agents::sync::auto` の定数 1 つと、読む行の `or_else` 1 つ）と、その判定表（旧欄名と新欄名の対）を持っていた。記録は commit できたときに消すので、
  旧欄名の記録が残る clone は、v2.4.0 以前が commit できずに止めた clone だけで、そのバージョンを使っている clone は無い（ユーザの判断）。
- 決定: step の欄は `バージョンアップ:` だけを読む。旧欄名 `上げ:` の行は、どの欄にも読まない（step は空のまま）。判定表は、旧欄名の行を読まない例（落ちる例）と、
  今の欄名の行と出力の中の行の扱い（落ちない例）の対にする。
- 理由と却下した案: 記録は clone ごとの一時の状態で、記録に挙げたパスが clean になれば消える。互換を残す費用（定数・分岐・判定表・説明）に
  見合う clone が無い。却下した案: 旧欄名を読む分岐を残す形（読む相手が無い）。
- 出どころ: 2026-10-17。ユーザの判断（過去のバージョンは誰も使っていないので、互換の分岐も外す）。Organizer が範囲を決め、Worker が実装した。

# 自動のバージョンアップの打ち切りは子のプロセスグループごと停止する

- 症状（実測）: 自動のバージョンアップが起動する `sync --to` の子を、上限で子だけ SIGKILL で停止していたので、その下の `mise install` と、新しいバージョンの
  置き場の sync への渡し直しが残りうる。mise 2026.8.10 で、入っていないバージョンを `mise install` し、帯域を 100 KB/s に絞った中継を
  通して取得の途中で signal を送って測った（2026-10-04）。SIGTERM も SIGKILL も 3 ms で終わり（143 と 137）、停止した後の置き場は
  同じだった（cache の「入れている途中」の印、data の取得途中のファイル、空の installs のバージョンのディレクトリ）。その後の
  `mise where` は 1 を返し、入れ直しの `mise install` は 0 で終わって印と途中のファイルを消した。印は取得の前に作られ、harness が
  最後の大きさになった後に消える。
- 決定: バージョンアップする `sync --to` も、commit と同じく新しいプロセスグループで起動し、上限で SIGTERM、猶予の後に残れば SIGKILL を送る。
  上限は、バージョンアップする sync の上限と、締め切りまでの残りから猶予を引いた時間の短い方にする。知らせには、停止したことと、停止した範囲
  （`sync --to` とその下の mise install・渡し直した sync）と、SIGKILL が要ったかを書く。`mise install` を途中で停止した置き場には別の
  扱いを足さない。config.lock の片付けも足さない。バージョンアップする sync の失敗は、git-dir の記録には残さない。
- 理由と却下した案: mise install の置き場は、次の `mise install` が片付けることを実測した。conf.d は mise install の後に書くので、
  install の途中で停止すると clone は clean のままで、次のセッションがもう一度試みる。渡し直した sync の途中で停止すると、conf.d と
  届けるファイルの一部が書き換わったまま残り、次のセッションは「ハーネスが触るパスに未 commit の変更がある」と知らせてバージョンアップしない。
  今の形（子だけを停止する）では、渡し直した sync が上限の後も動き続け、始まったセッションの作業と並んで clone を書き換えうるので、
  停止した時点で書き換えが停止する方がよい。config.lock は、SIGTERM なら git が自分で消すと推定し（実測していない）、SIGKILL に至るのは猶予の中で終わらない
  ときだけで、数ミリ秒の `git config` の間に当たる見込みが小さいため、片付けを足さない。記録に残す形は候補として残した。
- 出どころ: 2026-10-04。Worker の案（実測を含む）を Organizer が承認した。
- 追補（mise install を途中で停止した置き場の実測の内訳。mise 2026.8.10、mise の置き場を overlay で覆った）: mise は SIGTERM を扱わない。残るのは、cache の `<道具>/<バージョン>/incomplete`、data の downloads の `.<取得するファイル>.mise-part` と `.<取得するファイル>.mise-part.json`、空の installs の `<バージョン>` のディレクトリ。
  印は取得の前に作られ、展開で実行ファイルが最後の大きさになった後に消える。印がある間、`mise where` は not installed を返すので、`pin::mise::ensure_installed` は途中までの置き場を「入っている」とみなさず、mise install で入れ直す。入れ直しは印と取得途中のファイルを消す。
  子だけを停止すると孫が残ることは、判定表の sh の孫で確認した。
- 追補（lock と知らせ）: 渡し直した sync は `git config core.hooksPath` で `.git/config.lock` を取る。SIGTERM で git がその lock を消すことは、commit の index.lock で測った git の lockfile の仕組みからの推定で、config.lock そのものは測っていない。
  知らせは `sync --to が <秒数> 秒（上限）で終わらなかった` とし、停止する前の最後の出力と、停止した範囲を添える。

# bootstrap の install も harness へ渡す

- 症状（実測）: 起票の本文は「mise も curl も無いマシンで `bootstrap install` が 0 で抜ける」だったが、実測と合わなかった。PATH を
  sh・dirname・grep・sed・cat・touch・mkdir・cp・chmod だけの置き場にし、HOME を空にして mise が無い形で `install` を打つと、終了
  コードは 1 で、理由と導入のコマンドを出した。0 で抜けていたのは、harness を起動できるとき（すでに入っている、または `mise install`
  が通った）だけの早抜けだった。実際の穴は、セッションの頭で harness を起動できず core.hooksPath が付かないまま、そのセッションの
  途中で導入が通ったとき（ユーザが mise を入れたなど）に、`install` が harness を起動せずに 0 で終わり、core.hooksPath を誰も
  向けないので、そのセッションの commit が commit 前の検査を通らないことだった（次のセッションの session-start-tools で付く）。
  確認（2026-10-04、mise の置き場を覆った形）では、届けたままの bootstrap の `install` は 0.07 秒で何も出さずに 0 で終わり、
  core.hooksPath は付かなかった。直した後は 0.16 秒で 0 で終わり、置き場の 1 行と「core.hooksPath を向けた」の 1 行を出し、guard が
  通った。
- 決定: bootstrap の `install` の早抜けを外し、ほかの下位コマンドと同じく harness へ渡す。install は、入っていることを確認した後で、
  session-start-tools と同じ判定の 1 か所で core.hooksPath を向け、向けたときだけ 1 行を出す。向けないとき（ほかの hook がある clone など）
  は黙り、理由は doctor の C12 が出す。終了コードは今のまま（入れられなければ 1、入っていれば 0）。ハーネスのリポジトリの
  `install` は変えない（導入せず、向けない）。届けるファイルのふるまいが変わるので、バージョンはマイナーでバージョンアップする。
- 理由と却下した案: 早抜けの理由を書いた記録は見つからず、速さ以外に守っているものが無いと読んだ。却下した案: bootstrap の
  shell で `git config` を書く形（判定を shell に写すことになり、core.hooksPath を書く役目を決めたときに採らなかった理由と
  同じ）。bootstrap が harness の `git-hooks` を起動してから 0 で抜ける形（shell が下位コマンドの組み合わせを持ち、行数の
  上限にも近い）。残した課題: ハーネスのリポジトリで、セッションの途中に `cargo build` が通った場合は、そのセッションでは
  core.hooksPath を誰も向けない（guard が通すのは cargo build で、install の経路に乗らないため）。書き手が session-start-tools と
  install の 2 つになり、同時に書くと `.git/config.lock` で片方が失敗しうる（失敗した側は黙り、どちらか一方が向ける）。
- 適用: v1.2.0 から（Organizer の判断、2026-10-04）。判定表は crates/agents-harness/tests/bootstrap.rs で、mise も curl も無い
  PATH で `install` が 1 で止まり、mise を足した後の `install` で core.hooksPath が向く対を持つ。
- 後の決定が変えた点: ハーネスのリポジトリの `install` も core.hooksPath を向ける形に改めた（→
  [ハーネスのリポジトリでは bootstrap install が build してから hooksPath を向ける](./checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける)）。
- 起動できない原因には、mise も curl も無いことのほかに、ネットワークが無いことと資格情報が無いことがある。
- 実測の条件（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）: overlay の中で、輸出元のリポジトリの 561adee（固定 v1.1.0）の
  新しい clone を作り、固定したバージョンの置き場を overlay の中で消した。前半は HOME を空にし、PATH を mise も curl も無い道具だけの
  置き場にした。`session-start-tools` は 1 行出して 0、guard は `git status` を deny にして導入のコマンドを通し、`install` は理由と
  導入のコマンドを出して 1 で終わり、core.hooksPath は付かなかった。後半は PATH に mise を足し、`mise install` のときだけこの変更の
  build を置き場に置く包みを先頭に置いた。この変更の bootstrap の `install` は 0.16 秒で 0 で終わり、core.hooksPath は
  `.agents/harness/githooks` になった。輸出元のリポジトリが届けたままの前の bootstrap の `install` は、何も出さずに 0 で終わり、
  core.hooksPath は付かなかった。
- 出どころ: 2026-10-04。Worker の案を Organizer が承認した。

# 自動のバージョンアップの打ち切りは自分の git の lock だけを消す

- 症状（実測）: 自動のバージョンアップの打ち切りが消す lock を、device と inode の一致だけで見分けていたとき、打ち切る直前に見た lock を git が
  自分で消し、別のプロセスが同じ inode で lock を作ると、他のプロセスの lock を消しうる。測った条件は git 2.43.0・Linux 6.6
  （WSL2）・ext4（2026-10-04）。SIGTERM を無視する pre-commit（trap で TERM を無視）の途中の commit のプロセスグループに SIGTERM を
  送ると、無視は git に受け継がれ、git は lock を消した後も終わらず hook を待ち続けた。猶予の後に SIGKILL を送るまで index.lock は
  空いており、ファイルを消して同じ名前で作り直すと、30 回中 30 回同じ inode を取った。判定表の側では、同じ inode の再利用で
  落ちる例を実際に見た。実際に起きた記録は無い。
- 決定: 打ち切る直前に index.lock を読み取りで開いてその fd を持ち、消す直前に、パスの識別子（device と inode）と fd の識別子が
  一致したときだけ消す。fd はバージョンアップする処理が終わるまで持つ。
- 理由と却下した案: 開いている間は unlink された inode が再び使われないので、一致すれば同じファイルと保証できる。代償は fd を
  猶予の間持つことと、関数の引数の型が変わることだけで、数行で済む。却下した案: 識別子に ctime を足す（同じ inode を取ったうえで
  ctime が ns まで一致する組があり、原理では閉じない）。lock の中の pid を読む（index.lock の中身は書きかけの index で pid を持たず、
  pid が付くのは一時の index の名前で、そちらは停止した git の pid で絞っている）。直さない（起動元が SIGTERM を無視する形は珍しいが、
  起きたときのウィンドウは 10 秒あり、ext4 では inode の再利用がほぼ確実で、直す代償より残す理由が弱い）。確認していないこと: 打ち切りから
  SIGKILL を経て消すまでの経路を、バージョンアップする処理の全体を通しては回していない。SessionStart の hook の環境で SIGTERM が無視されて
  いるかは測っていない。起動した子の SIGTERM の扱いを既定に戻す案は、別の課題に回した。
- 出どころ: 2026-10-04。Worker の案を Organizer が承認した。打ち切りが消す lock を見分ける規則は、
  [自動のバージョンアップの commit の上限は hook の予算の残りにし、停止した理由を記録する](#自動のバージョンアップの-commit-の上限は-hook-の予算の残りにし停止した理由を記録する)で決めた形（device と inode の一致だけ）を
  置き換える。

# bootstrap は conf.d の固定のバージョンを mise where に渡す

- 症状（実測）: PreToolUse の hook（guard）は bootstrap の `mise where`（バージョンなし）で置き場を引く。バージョンなしの `mise where` は、その clone の
  toolset 全体（プロジェクトの mise の設定と conf.d）を解くので、宣言した道具がマシンに入っていなくてバージョンが完全な固定でない
  （latest・lts・前方一致）と、mise はバージョンを解きに外へ出る（2026-10-04、mise 2026.8.10・2026.9.17・2026.10.0 で同じ傾向）。全部入って
  いるときの guard は 16〜18 ms（20 回の中央値）、固定だけの clone は 13〜20 ms。遅れの原因は conda backend で、入っていない道具が 1 つ
  あるたびに conda の配布先へ 2 接続して確認し直し、guard は 163〜205 ms になった。実際のネットワークで 10 回起動すると 30.1 秒・
  20.2 秒・7.6〜7.8 秒（3 回）・3.4 秒が出て、応答しない proxy では 1 本で毎回 30.0 秒になり、guard の timeout の 10 秒を超える。
  バージョンを明示した `mise where github:…@<バージョン>` は toolset を解かず、conda の道具が入っていない clone でも 9.2 ms・接続 0 だった。
  commit した bootstrap の実測（20 回の中央値、mise 2026.8.10）は、道具が全部入っていない clone の一式で 3026.5 ms（約 15 接続）から
  15.6 ms（接続 0）、conda の 4 本だけの clone で 25.2 ms から 16.2 ms だった。
- 決定: 派生リポジトリの bootstrap は、conf.d の固定の 1 行からバージョンを sed で読み、`mise where` と `mise install` の両方に
  `github:…@<バージョン>` で渡す。読むのは init と sync が書く形の最初の 1 行だけで、値は引用符・バックスラッシュ・空白を含まないものに
  限る。読めない形と conf.d の無い clone は、バージョンなしの where に戻す。バージョンの値は、v を外さず書かれたとおりに渡す。bootstrap の行数の上限は
  バージョンアップしない。Rust 側の置き場を引く関数と install も、バージョンが空なら conf.d のバージョンを使う。
- 理由と却下した案: install にもバージョンを渡すのは、where だけを明示すると、入っていないときの install がバージョンなしで toolset を解いて遅れが
  残ること、プロジェクトの設定が同じ道具の別のバージョンを書いた clone では install がそのバージョンを入れ、conf.d のバージョンの where が見つけられない
  ことのため。バージョンを外さないのは、置き場に .mise.backend.toml があれば `@v0.0.0` も `@0.0.0` も同じ置き場を返し（9〜12 ms、要求
  0）、prerelease の置き場では `@v1.0.0-rc.1` が結び付かず `@1.0.0-rc.1` が結び付いた（この点は prerelease の決定の
  [prerelease のバージョンは固定に使えず、sync と init が拒む](#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)と合う）ため。ふるまいが
  変わる点は、バージョンなしの where が、プロジェクトの mise の設定が同じ道具を書けばそのバージョンを返していたのを、conf.d のバージョンにそろえる
  こと（固定の正本は conf.d で、doctor の守り B も conf.d を見る）。hook の timeout で mise が残るかは、Claude Code 2.1.289 に
  同梱の JavaScript を読んだ結果（実際には打ち切らせていない）、hook は新しいプロセスグループで起動され、timeout で SIGTERM、1.5
  秒後に SIGKILL をグループと子孫に送るので、bootstrap に停止する仕組みは足さない。Codex の打ち切り方は調べていない。却下した案:
  hook を実際に打ち切らせて確認する（API の呼び出しが要り、Organizer が見送った）。派生リポジトリ側の対処（conda の道具を完全な
  固定にする・入れておく）は、各派生リポジトリの Organizer に伝える。残した課題: sed を GNU sed でしか確認していない。doctor が
  使う `mise bin-paths` は toolset 全体を解く。
- 出どころ: 2026-10-04。Worker の調査と案を Organizer が承認した。
- 追補（v1.2.0 から。Organizer の判断、2026-10-04）: harness の側も同じ形にした。session-start の hook（timeout 15 秒）も同じ遅れを持つため。`pin::mise::where_place` と `pin::mise::install` を使うのは、session-start の固定したバージョンの知らせ・version・install・doctor の T13 の系統である。
  読む値は `pin::files::read_version` の答え（表と配列の形も読む。同じバージョンに解かれる）で、空か、空白・引用符・バックスラッシュを含む値ならバージョンを付けない。bootstrap と同じバージョンを見るので、プロジェクトの設定が別のバージョンを書いた clone でも、`install` が入れるバージョンと bootstrap が起動するバージョンが分かれない。
  判定表は `crates/agents-harness/tests/lib_pin.rs`（偽の mise の呼ばれ方と、外への要求を数えるだけのプロキシ）と `crates/agents-harness/tests/bootstrap.rs`（偽の mise の組でバージョンの付け方と読めない形、本物の mise の組で外へ出ないこと）。
  bootstrap の sed が読むのは 1 行の形だけで、表・配列の別の書き形ならバージョンを付けない。mise は `@v1.1.0` も `@1.1.0` も、v を外した名前の置き場に結び付ける。prerelease のバージョンは、conf.d の値と同じく結び付かない。
  プロジェクトの `.config/mise.toml` が別のバージョンを書いた clone で、バージョンなしの where がそのバージョンを返すのは、harness-tools.toml の注釈にある優先の順によるもので、この決定では測っていない。
- 追補（打ち切られたときの mise、未実測）: Claude Code 2.1.289 の実行ファイルに同梱のコードでは、command hook は Linux と macOS では新しいプロセスグループで起動され、timeout の SIGTERM は ps で数えた子孫とプロセスグループに送られる。bootstrap は自分のグループを作らないので、`$(where)` の mise も止められる。実際に打ち切らせての確認はしていない（Organizer の判断）。
- 追補（実測、2026-10-04、WSL2・32 コア。Worker の調査。mise 2026.8.10・2026.9.17・2026.10.0、mise の置き場を環境変数で scratch に向けた）:
  - ある派生リポジトリの `.config/mise.toml`（conda backend の道具 4 本を latest で持ち、ほかに jq・node lts・npm の道具・uv・llama.cpp など）を輸出元のリポジトリの clone に足し、プロジェクトの道具が入っていない clone で、bootstrap 越しの guard（20 回の中央値）は 163・205・190 ms（mise の 3 バージョンの順）。
    毎回の遅れは conda backend の道具で、入っていないものが 1 つでもあると、`mise where` のたびに conda.anaconda.org へ 2 接続して確認し直す（cache が温まっていても同じ）。conda を除いた 12 本の clone は 15.8 ms。完全な固定の conda の道具は接続 0。入っている道具は latest でも外へ出ず、全部入っている clone の guard は 16〜18 ms。
  - 実際のネットワークで、同じ clone の guard 10 回に 30.1 秒・20.2 秒・7.6〜7.8 秒（3 回）・3.4 秒が出た。conda の HTTP は `mise where` の 3 秒の打ち切りに従わない。cache が空の初回は 4.6〜7.3 秒。
  - `MISE_USE_VERSIONS_HOST` の true と false で、接続先も回数も同じだった（mise-versions.jdx.dev への接続は 0）。
  - `mise where github:Vaduz/agents-harness@1.1.0`（`@v1.1.0` も同じ）は、conda の 4 本の clone でも 9.2 ms・接続 0。
- 追補（実測、2026-10-04、mise 2026.8.10。外への要求は、接続を記録してすぐ閉じるローカルのプロキシか閉じた port で止め、マシンの外へは出していない）:
  - 上と同じ形の clone（輸出元のリポジトリ 561adee の clone に同じ `.config/mise.toml`。ハーネスと harness-tools の道具だけが入っている）で、guard の 20 回の中央値は、バージョンを明示する前の bootstrap が 3027 ms（1 回あたり約 15 接続）、明示した後が 16.1 ms・接続 0。conda の 4 本だけの clone では、22.6 ms（約 6 接続）から 15.8 ms・接続 0。
    この値は上の症状の 3026.5→15.6 ms と 25.2→16.2 ms と一致しない。上は commit した bootstrap の測定と書かれていて、こちらは別に記録された測定である。どちらが先で、どの差から来たかは分からない。
  - 置き場 `0.0.0` と、道具の置き場の backend の記録（mise が入れるときに置く .mise.backend.toml）がある閉じた mise で、`@v0.0.0` と `@0.0.0` は、`MISE_OFFLINE` の有無に関わらずその置き場を返した（9〜12 ms・要求 0）。backend の記録の無い置き場には、`@v0.0.0` は結び付かなかった（conf.d の v の付いた値をバージョンなしで解くときと同じ条件）。
    入っていないバージョンを明示した where は、`releases/tags/<tag>` を 1 回引いて 1 で終わった。置き場 `1.0.0-rc.1` に、`@v1.0.0-rc.1` は結び付かず、`@1.0.0-rc.1` は結び付いた。

# 自動のバージョンアップは origin の固定がこの clone の固定より新しければ上げず、取り込むことを知らせる

- 症状（実測）: 遅れた clone（前の作業が 2026-11-08 で止まっていた Worker の clone。固定は v2.33.0）で、セッションの開始時の自動のバージョンアップが、origin を
  取り込む前に、ローカルの main に v2.33.0 から v2.41.0 へ上げる commit を作った。origin の main の固定は v2.44.0 だった。上げた先が v2.41.0 だったのは、
  `minimum_release_age`（既定 24 時間）が新しい Release を隠したため（commit は 2026-11-13 23:09 JST = 14:09 UTC で、v2.41.0 の公開は 11-11T15:09Z、v2.42.0
  は 11-12T14:22Z で 24 時間に 13 分足りなかった。`gh release list` の公開時刻から）。この commit は origin の固定の行と同じ行を書き換えるので、
  `git pull --ff-only` が失敗し、`git rebase origin/main` が固定のファイルと届けた文書で衝突した。自動のバージョンアップのコードは `mise latest` の答えと手元の
  固定の比べだけで上げるかを決め、origin の固定を読んでいなかった。
- 決定: 最新が固定より新しいと分かった後（上げる直前。設定がオフのときと git の操作の途中は先に断るので、そこでは読まない）に、origin の既定の branch
  （`refs/remotes/origin/HEAD` が指すもの。無ければ今の branch の upstream が origin のもの）を 20 秒の上限で `git fetch` し（端末では問い合わせない。子ごと
  停止する。失敗したら手元の `origin/<branch>` を読む）、その固定（`git show origin/<branch>:<conf.d>`）がこの clone の固定より新しければ、上げず・commit も
  ステージもせずに、「origin に新しい固定が在る。取り込むこと（git pull --ff-only。できなければ git pull --rebase）」を知らせる。取り込めば固定は origin のものになる。
  origin が無い・固定が読めないときと、origin の固定が同じか古いときは、今までどおり上げる（同じ固定へ上げる commit は rebase が落とす）。新しい Release が
  無いセッションの開始は、fetch を待たない。
- 理由と却下した案: origin の固定が新しい clone で上げると、origin のものより古い版へ上げうるうえ、同じ行を書き換えるので、取り込むときに必ず衝突する。
  手元の `origin/<branch>` だけを読む形は、報告の clone のように何日も fetch していない clone では、origin の新しい固定を知らないので、止められない
  （止まっていた clone は `origin/main` も古かった）。fetch を毎回のセッションの開始に入れず、上げる直前だけにしたのは、ネットワークを待つ回を、新しい Release が
  在る回に限るため。却下した案: 取り込んでいない commit が在る（clone が origin より遅れている）だけで上げない形（固定が同じなら、上げる commit は rebase が落とし、
  衝突もしない）。commit が失敗したときにステージを戻す形は、この決定には入れない（commit が失敗したときは、バージョンアップしたファイルをステージしたまま
  知らせる、今の形のまま。origin の固定の比べで、報告の形は止まる）。（別の決定で戻す形にした。→ [自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない](#自動のバージョンアップが-commit-できなかったときは変更をステージごと戻し同じバージョンは次のセッションで試さない)）
- 出どころ: 2026-11-13。派生リポジトリの Organizer の報告と、Worker の確認（`gh release list` の公開時刻と、コードの読み）。

# 固定のファイルに衝突の印が在っても bootstrap は固定したバージョンを起動し、guard は止める規則のまま動く

- 症状（実測）: 遅れた clone の rebase が固定のファイル（conf.d）で止まり、`<<<<<<<` の印が入った clone で、Bash と Write の PreToolUse が
  どれも「harness を起動できない」で拒否され、rebase を中止することも衝突を直すこともできなくなった（派生リポジトリの Organizer の報告）。
  原因は bootstrap の `mise where github:…@<バージョン>` と `mise install` が、clone の中で mise の設定（conf.d）を TOML として読んで失敗すること。
  mise 2026.10.17 で、印の在る conf.d を clone の中に置くと、バージョンを明示した `mise where` も終了コード 1（`Invalid TOML in config file`）だった。
  同じ引数を、clone の外（cwd を `/`）から打つか `MISE_NO_CONFIG=1` を付けると、置き場を答えた（入っていないバージョンは「入っていない」で
  終了コード 1）。bootstrap の sed は、印の中でも最初の固定の行（`<<<<<<< HEAD` の側）の値を読めていた。
- 決定: bootstrap は、今までの経路（clone の中の `mise where`・`mise install`・`mise where`）が全部失敗し、固定の行から読んだバージョンが在るときに
  限り、`MISE_NO_CONFIG=1` を付けた `mise where`（と、入っていなければ `mise install`・`mise where`）を、最後の手として足す。変数は mise を起動する
  副シェルの中だけに付け、渡す先の harness の環境には届かない。今までの経路の呼び出しと順序は変えない（最後の手は、それが失敗したときだけ走る）。起動した
  guard は、固定のファイルが読めなくても今の規則で動く（素通しにしない）。固定のファイルへの書き込みを止める規則は変えず、`git checkout`・`git restore` で
  片側を取る形も止めたまま、`git rebase --abort`・`git rebase --skip`・`git merge --abort`・`git status` は固定のパスを含まないので通る。セッションの頭の知らせ
  （自動のバージョンアップ）と doctor の T13 は、印が在るとき、固定のファイルは直接直せないこと・`git rebase --skip`（衝突した commit が自動のバージョン
  アップの commit のとき）・`git rebase --abort`（merge の途中は `git merge --abort`）で戻すことを言う。
- 理由と却下した案: 最後の手にしたのは、今の経路の mise.log の並びと、clone の mise の設定（`minimum_release_age` など）を読む今のふるまいを、印が無い clone では
  変えないため。`MISE_NO_CONFIG` と cwd を `/` にする形は、どちらも置き場を答えたので、clone の中の cwd を保つ今の呼び出しの形にそろえる
  `MISE_NO_CONFIG` を選んだ。却下した案: guard を止めて素通しにする形（止める側が落ちると何でも通る形になる。→
  [guard が止めないコマンドの形](../../src/agents_harness/docs/hooks.md#guard-が止めないコマンドの形)）。
  固定のファイルの規則に、印が在るときだけ書き込みを通す形（印を消すついでに別の道具を書ける。規則の理由は、固定のファイルに別の道具を書かせないこと）。
  限界: 最初の行（rebase のときは取り込む側の、merge のときは自分の側）のバージョンが入っていない clone は、`mise install` が要る（最後の手が入れる。
  guard の timeout の 10 秒より長くかかると、その呼び出しは今までどおり止まり、bootstrap の `install` の形だけが通る）。
- 出どころ: 2026-11-13。派生リポジトリの Organizer の報告と、Worker の実測。
- 追補（2026-12-29）: 上の限界の「10 秒より長くかかると、その呼び出しは今までどおり止まり」は誤りで、timeout で打ち切られた guard は呼び出しを
  止めない。guard は固定したバージョンをインストールしないようにした（→
  [guard を起動できないときは bootstrap が deny を返し、導入のコマンドだけを通す](./hooks.md#guard-を起動できないときは-bootstrap-が-deny-を返し導入のコマンドだけを通す)）。
  衝突の印が在る clone でも guard は両方の形で `mise where` を行うので、インストール済みなら起動し、入っていなければ deny になる。
- 追補（2026-12-30）: この形の clone で、deny の理由に出る `bootstrap install` が「固定したバージョンが無い（harness init で導入する）」と
  出力して 1 で終わっていた。固定の読み取りが空になることを、固定が無いことと区別していなかった。`install` は、衝突の印があれば、入っている
  バージョン・固定が衝突していること・直し方を出力し、`core.hooksPath`・辞書・seed のどれも扱わずに 1 で終わる（どのバージョンも選ばれて
  いないため）。`template apply` と `version` も衝突を出力する。直し方の文は `pin::files::conflict_ways` の 1 つを、`doctor` の T13、
  セッションの開始時の知らせと共有する。終了コードを 1 にした理由: この状態の終了コードは、直す前も 1 だった。deny の
  後に打つ人とエージェントには、出力が導入の成否と次の操作を示す。0 は成功で、セットアップをしていないこの状態では返さない。ハーネスの
  フックと配布する CI の workflow は `install` を打たない。派生リポジトリが自分の CI で打つ場合（→
  [template.md / install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）は、
  衝突の印を含む commit が失敗になる。クラウドのセッションで適用できないファイルを 0 にする扱いは、seed の適用の結果についての決定で、
  この状態には当てはめない。

- 追補（2026-12-30）: 素の `bootstrap` だけでなく、ハーネスの実行ファイルが起動する `mise where` と `mise install`（`pin::mise`）も、
  同じ最後の手を持つ。`sync --to <tag>` は固定のファイルを書き直す前に置き場を mise に聞くので、印の在る clone では「何も書いていない」で
  終わり、印が commit された状態から出るコマンドが 1 つも無かった（mise 2026.10.17 で実測。mise をスクリプトに置き換えた測定では分からない）。
  条件は bootstrap と同じ理由にそろえる。通常の呼び出しが失敗し、固定のファイルに印があるときだけ、バージョンを指定した呼び出しを
  `MISE_NO_CONFIG=1` を付けてやり直す。指定するバージョンは、ユーザが指定した tag か固定の行のものに限る。`mise latest` は変えない
  （設定を読まないと、ユーザの `minimum_release_age` が効かなくなる）。限界: この手を持たないバージョンが最初の固定の行にある clone で
  bootstrap が起動するのはそのバージョンで、`sync --to` は今までどおり失敗する。

# 固定のファイルに衝突の印が在る clone では、素の sync と init は何も書かず止まる

- 症状（実測）: rebase が固定のファイルで止まった clone で、`sync --check` は 0、`sync` は印の入ったままのファイルを `git add` して 0 で終わった。
  git は衝突が解けたと扱うので、`git rebase --continue` が印を commit し、固定が読めなくなった（2026-12-30、git 2.43.0）。`init` は、読めない固定を
  「固定が無い」と扱い、最新の Release か実行中のバージョンを何も言わずに固定する経路を通る。印が commit されて、進行中の操作が無い状態でも、
  直し方の文は `git rebase --abort` などを示し、どれも当てはまらなかった。
- 決定: 次の 5 つ。
  - `--to` の無い `sync` は、`--check` でも何も書かずステージもせず、衝突と直し方を出力して 2 で終わる。2 は「何も書かずに断った」の
    終了コードで（バージョンの不一致と同じ）、`--check` の 1 は「差がある」のままにする。
  - `sync --to <tag>` は、rebase や merge の途中でも実行できる。固定するバージョンをユーザが名指ししているためである。印があったことと、
    ファイルを書き直すことを出力する。
  - 直し方は、git のディレクトリから読む状態で分ける（`pin::files::conflict_ways`）。rebase、`git am`、merge、cherry-pick、revert は、それぞれの
    操作の戻し方。どれも進行中でなければ（commit された印、`git stash pop` が残した印）、bootstrap のパスで `sync --to <tag>` を示し、
    `<tag>` は印の間の 2 つのうち新しい方と書く。名前で打つ `harness` は、この状態では固定したバージョンへ引き継がれず、PATH に無いことも
    あるためである。
  - `init` は、`--dry` と `--version` を付けても、同じ衝突と直し方を出力して、ほかの断りと同じ 1 で終わる。
  - 印を含む commit を止める仕組みは足さない。
- 理由と却下した案: 却下した案は、commit 前のチェックに印の確認を足す案と、`git add <固定のファイル>` を guard で止める案である。どちらも
  `git rebase --continue` を通らない（git 2.43.0 で、解消した後の `git rebase --continue` は、素の commit を止める `pre-commit` を実行しなかった）。
  guard の案は `git add -u` も通る。`sync` が止まるようになれば、ハーネスのコマンドは印をステージせず、手で足した印は、配布する CI の workflow の
  `sync --check` が失敗にする。限界: その workflow が無いリポジトリでは、`doctor` とセッションの開始時の知らせだけが見つける。
- 出どころ: 2026-12-30。Worker の提案と実測を Organizer が承認した。

# 衝突の印が在る記録は sync --to が両側にある項目で書き直し、片側だけの項目は消さずに名指しする

- 症状（実測）: 前に配布した一覧（`.agents/harness/harness-pin.toml`）に衝突の印が commit されると、素の `sync` は読めないと出力して止まるだけで、
  `doctor` の T10 は `harness sync` を勧めた。`sync --to <固定と同じ tag> --check` は 0 で、`sync --to <tag>` は固定を書いた後に、渡し直した先が
  同じ理由で止まった（v2.56.0、git 2.43.0、mise 2026.10.17、2026-12-30）。
- 決定: 次の 5 つ。
  - `sync --to <tag>` は、記録を衝突の両側にある項目だけで書き直す。渡し直す前に書く。渡し直す先の `sync` は記録をディスクから読み、
    前のバージョンは印を読めないためである。片側を TOML として読めないときは、固定のファイルも含めて何も書かない。
  - 片側だけの項目は一覧から外し、ファイルには触れない。`sync` の後にファイルが残っていて、新しい記録に無いものを名指しする。固定した
    バージョンがまた配布するファイルは、新しい記録に入るので名指ししない。`sync` が自分の記録を書く前に失敗したときは、配布するファイルが
    分からないので名指ししない（片側だけの項目は、書き直す前の出力に挙げてある）。
  - 素の `sync` と `sync --check` は何も書かずに 2、`sync --to <tag> --check` は書き直す内容を出力して 1、`init` は 1 で終わる。
    セッションの開始時の自動のバージョンアップは知らせだけを出し、`doctor` の T10 は同じ直し方を示す。
  - 直し方の文は固定のファイルと同じ `pin::files::conflict_ways` が、どちらのファイルかを受けて作る。進行中の操作が無く、記録だけに印が
    あるときの `<tag>` は、固定しているバージョンである。両方に印があるときは固定のファイルの直し方を示し、1 回で両方が直る。
  - 印を含む commit を止める仕組みは足さない（上の固定のファイルの決定と同じ）。
- 理由と却下した案: 一覧は `sync` が削除する対象を決めるので、ハーネスが配布したと示せないファイルは削除しない。実際の merge の衝突で、
  片側だけが `.github/workflows/harness-checks.yml` を挙げる記録を作り、v2.56.0 の `sync` を実行した結果は次のとおり（自分のファイルは、
  そのパスにリポジトリが書いたもの）。

  - 挙げていない側を `git checkout`: 自分のファイルは commit 済みでも未追跡でも残る。ハーネスのコピーは何も言わずに残る。
  - 挙げている側を `git checkout`: 自分のファイルもハーネスのコピーも削除する。未追跡の自分のファイルは git から戻せない。
  - 両側の和: 挙げている側を取るときと同じに削除する。
  - 記録を削除: 自分のファイルは残る。ハーネスのコピーは何も言わずに残る。
  - 和を取り、片側だけの項目は履歴と中身が同じときだけ残す: 自分のファイルは残り、ハーネスのコピーは削除する。

  どの直し方でも、その後の `sync --check` は 0 だった。

  最後の案（記録を書く代役のスクリプトで測った）は、この状態がまれである（印を含む commit で、片方のバージョンアップが配布をやめたファイルが
  ある）のに対して、他人のリポジトリのファイルを削除するかを履歴から決めるコードが大きく、shallow clone や戻したコピーの限界も持つので
  採らない。ハーネスのコピーが残ることが問題だったのは、何も言わなかったことで、名指しすれば読む側が削除するか残すかを決められる。
- 限界: 衝突の範囲の外で git が 1 つにまとめた行は、どちらの側にも同じに出る。片側が消して衝突にならなかった項目は名指しされない（推論で、
  測っていない）。この決定より前のバージョンに固定した clone は前の文を出力する。この決定を含むバージョンへの `sync --to` は固定を書き、
  渡し直した素の `sync` が新しい文で止まるので、もう一度 `sync --to` を実行する（v2.56.0 に固定した clone と、この変更のビルドを置いた
  隔離した mise で測った。1 回目は 2、2 回目は 0）。記録を削除する直し方は、ハーネスのコピーが残っても名指ししない。
- 出どころ: 2026-12-30。Worker の実測と案を受けて、Organizer が両側にある項目だけを残すと決めた。

# 自動のバージョンアップが commit できなかったときは、変更をステージごと戻し、同じバージョンは次のセッションで試さない

- 症状: 自動のバージョンアップは、commit できなかったとき（commit 前の検査が落ちる・上限に当たる）、バージョンアップした変更をステージしたまま残して知らせた（前の決定）。
  ステージの残った clone では、Worker の `git pull` が止まる。実例（2026-11-13、派生リポジトリの Worker の clone。派生リポジトリの Organizer の報告）: v2.41.0 への
  自動のバージョンアップがステージされたまま残り、着手の時点の `git pull` を止めた。Worker は stash し、後で drop した。残ったステージは Worker 自身のものではないので、
  扱いに迷う（「自分が触っていない変更を巻き取らない」の規則と当たる）。
  戻す道具の測定（git 2.43.0、使い捨ての repo、2026-11-14）: `git restore --source=<tree> --staged --worktree -- <パス>` は、ステージしたファイルを、index と作業ツリーの両方で
  tree の状態に戻した（tree に無い、ステージした新しいファイルは消え、消したファイルは戻り、そのパスへの編集は捨てられる）。どちらにも無い（ステージも追跡もしていない）パスを渡すと、
  `pathspec ... did not match` で、全体が終了コード 1 になった。`git rm --cached` は、作業ツリーのファイルを残した。
- 決定（Organizer、2026-11-13）: commit できなかったときは、バージョンアップの変更を、ステージごと戻す。clone を、取り込みを止める状態で残さない。理由は知らせる。
  - 控え: バージョンアップする sync を起動する前に、index の tree（`git write-tree`）と、clone 全体で未 commit の変更が在るパス（`git status --porcelain -z --untracked-files=all`）を控える。
  - 戻し方: `git add` か commit が失敗した後（上限で停止して lock を消した後も）、バージョンアップが触ったパス（`touched`）を、控えた tree から戻す。
    控えた tree が取れない（index が衝突の途中など）ときは `HEAD` から戻す。パスは文字どおりに読む（`--literal-pathspecs`）。
    - tree が持つパス: `git restore --source=<tree> --staged --worktree`（index も作業ツリーも戻る。消したファイルは戻る）。
    - tree が持たないパス（バージョンアップが作ったファイル。上の測定のとおり `git restore` には渡せないので、先に `git ls-tree` で分ける）: `git rm --cached`（作業ツリーのファイルは残る）でステージを外し、ファイルを消し、そのために空になったディレクトリも消す（clone のルートまで）。
    - 入れた実行ファイル（mise の置き場）は戻さない。固定が元に戻るので、次のセッションの hook は、置き場に入れたものを再び使える。
  - 上げる前から変更の在ったパス: `touched` は、上げる前と後の「ハーネスが触るパス」の和のうち未 commit のものである。上げる前の汚れの確認（`refusal_dirty`）が見るのは、上げる前の
    「ハーネスが触るパス」だけなので、新しいバージョンが新しく届けるパスにユーザが自分のファイルを置いていると、そのパスは確認を通り、`touched` に入る（調べた限りの唯一の例外）。
    控えた「上げる前の未 commit のパス」に入るものは、作業ツリーを戻さず（ユーザのファイルを消さない）、ステージだけを控えた tree へ戻す。知らせは、そのパスを挙げる。
  - 戻せなかったとき（`.git/index.lock` が在る・git が失敗した）: 今までの形のまま、ステージしたまま残す。知らせは、戻そうとして戻せなかった理由と、変更が残ったパスを言い、
    記録には戻した印を付けない。次のセッションは、前の決定どおり、記録のパスが未 commit なら、上げずにその記録を知らせる。自動では、これ以上は戻さない（ユーザの作業が混ざりうる）。
  - 戻す時間: 戻す git の呼び出しは、全部で 15 秒の 1 つの予算を共有する。自動のバージョンアップの締め切りは、hook の予算から導入の最小の 30 秒を引いたもので、
    上限で停止した commit の後の戻しは、その導入のための枠の中で動く。
  - 再試行: 戻したときは、記録（前の決定の git-dir の記録）に「戻した: はい」の欄を足す。次のセッションの開始時に、最新が分かった後で、記録の「バージョンアップ:」（`<固定> → <最新>`）が
    今回の `<固定> → <最新>` と同じなら、上げず、sync も commit 前の検査も回さず、知らせるだけにする（origin の fetch の前に見る。待たない）。新しい Release（最新が違う）・別の固定は別の
    step なので、また試す。commit できたら記録を消す（前の決定のとおり）。記録が古い step のものは、次の失敗が上書きするか、commit が消すまで残る。戻した印の無い記録（前の版が書いた記録・戻せなかった記録）は、
    今までどおり読む。
  - 知らせ: 何が落ちたか（commit 前の検査が落ちたときは、出力の最後の行。上限に当たったときは、その秒数）・戻したこと・clone が上げる前の状態であること・同じバージョンは試さないこと・
    手で上げる方法（`harness sync --to <tag>` を実行し、「次にすること」が `template apply` を挙げていれば実行してから commit し、commit 前の検査が落ちるときは出た内容を直す。→ [seed が古いときは次にすることと自動のバージョンアップの知らせが template apply を挙げる](#seed-が古いときは次にすることと自動のバージョンアップの知らせが-template-apply-を挙げる)）・理由の全文の置き場を言う。戻したので、再起動（`restart --resume`）は言わない。
    同じバージョンを試さないセッションの知らせも、同じ内容を言う。
- 理由と却下した案: 戻すのは、ステージの残った clone が Worker の `git pull` を止め、そのステージが Worker のものでないため。記録を git-dir に置くのは、前の決定の理由のまま
  （clone ごとの 1 ファイルで、作業ツリーの外）。Issue の案は、clone の外の state の置き場に、落ちたバージョンの記録を持つ形だったが、前の決定が、ホームの state の置き場を、
  clone をまたぐので clone ごとの鍵が要り、ユーザの置き場に書くことを理由に却下している。記録は clone ごとのもの（落ちるかは、その clone の commit 前の検査による）なので、
  git-dir のままにし、記録に「戻した」の欄と、バージョンアップの step を使った。却下した案:
  - 戻さずに、ステージしたまま Worker の手に残す形（症状が残る）。
  - 全部を `HEAD` へ戻す形（上げる前から index に在るユーザのステージを失う。控えた tree から戻す）。
  - `git stash` で退避する形（ユーザの stash の一覧に残り、drop する人が要る）。
  - 毎回のセッションで、上げて戻すことを繰り返す形（commit 前の検査が数分かかる派生リポジトリで、毎回待つ）。
  - 知らせに検査の名前を取り出して載せる形（commit 前の検査の出力の形は、検査ごとに違い、最後の行が名前とは限らない。解析は作らず、最後の行と、全文の置き場を載せる）。
- 影響（派生リポジトリ）: commit できなかった後の clone が、上げる前の状態になる。前の版が残したステージと、戻した印の無い記録は、今までどおり知らせ、自動では戻さない。
  commit 前の検査が落ち続ける clone は、新しい Release が出るまで、自動のバージョンアップをしない（知らせは毎回出る）。
- 確認: 判定表は、落ちる例と落ちない例を対で持つ。commit 前の検査が落ちる形（`git add` の失敗・検査の失敗・上限・SIGKILL での停止）で、終わった後の status・ステージしていない差分・ステージした差分が、
  上げる前と 1 バイトまで同じ（ユーザのステージした変更・その後の編集・追跡していないファイルを含む。作ったファイルとそのディレクトリは無く、消したファイルは戻る）。通る形では commit が 1 つできて、
  ユーザの作業は残る。上げる前から変更の在るパスは作業ツリーに触れない。戻せない形（外のプロセスの `index.lock`）は、今までの形と、戻せなかった旨の知らせ。同じバージョンの 2 回目は、sync も commit 前の検査も
  回さず知らせるだけで、新しいバージョンはまた試し、通れば記録を消す。結合は、実物の hook（build した実行ファイル・閉じた mise・本物の `sync --to`）で、前と後の `git status` が空で、origin に別の clone の commit が
  在る clone の `git pull --ff-only` が通ること。戻す処理を外すと、これらが落ちることを確かめた。
- 限界: 控えた後から失敗までの間（commit 前の検査が長いと数分）に、別のプロセスが `touched` のパスを書き換えると、戻すときに失われる（セッションの開始の hook が回る間は、そのセッションは始まっていない。
  同じ clone で動く別のセッションの書き込みは、前の決定の汚れの確認でも守れない）。新しいバージョンが届けるパスにユーザの変更が在り、控えの時点で未 commit だったパスは、控えたときと同じ内容であれば戻らない
  （作業ツリーに触れない）ので、新しいバージョンの内容ではなくユーザの内容が残る。
- 出どころ: 2026-11-13。派生リポジトリの Organizer の報告と、Organizer の決定。Worker の実装。

# 素の sync は固定したバージョンと違う実行ファイルでは何も書かず止める

- 症状（実測）: `--to` なしの sync は、いま起動している実行ファイルのバージョンと conf.d の固定したバージョンを照合しなかった。固定より新しい
  実行ファイル（PATH のグローバルの harness や開発中の build）を派生リポジトリの clone で直接打つと、固定は古いまま、届けるファイル
  （bootstrap・配線・文書・git の hook・skill）だけがその実行ファイルのバージョンの中身に書き換わり、固定したバージョンの bootstrap を通る次の
  セッションでは、固定したバージョンの `sync --check` が差を出した（2026-10-04）。seed を当てる template apply にはバージョンの照合があり、
  sync には無かった。
- 決定: `--to` なしの sync（`--check` を含む）は、`tag_form` でそろえた conf.d の固定と、いま起動している実行ファイルのバージョンが違えば、
  何も書かずに 2 で止める（template apply の「当てる前に止める」と同じ終了コード）。ただし、いま起動している実行ファイルが固定した
  バージョンの置き場の実行ファイルなら通す。固定が無い clone（conf.d が無い・バージョンの行が空）は照合しない（ハーネスのリポジトリは、照合の前に今までどおり拒否する）。止めたときの案内は
  `sync --to <固定したバージョン>`（固定したバージョンの sync に渡し直す）と `sync --to <いま起動しているバージョン>`（そのバージョンにバージョンアップする）の 2 つにする。
  `sync --to`・自動のバージョンアップ・渡し直しの経路には照合を置かない。
- 理由と却下した案: 渡し直した sync は固定したバージョンの置き場の実行ファイルで動くので、文字列も置き場も一致し、照合の影響を受けない。
  案内を「固定したバージョンの bootstrap から打つ」にしなかったのは、bootstrap のパスが固定したバージョンで変わるため（`--to <固定したバージョン>` は
  バージョンによらず同じ結果になる）。置き場の実行ファイルを通すのは、判定表の多くが 1 つの build の写しを偽のバージョンの置き場に置いて素の
  sync に届くため。文字列だけで照合すると、これらが全部止まり、ほかのバージョンを名乗る build は作れないので、複数のバージョンを使う組を書けない。
  doctor の前の名前の bootstrap の clone の分岐は、固定したバージョンの sync が前の名前の bootstrap を届け直すだけなので、素の sync を
  案内しない理由がそのまま残り、案内は変えない。残した課題: 置き場を引けないときに、conf.d を書いた後いま起動している実行
  ファイルで届ける `sync --to` の道は変えていない（導入が通った直後にだけ通る稀な道）。
- 出どころ: 2026-10-04。Worker の案（Organizer が置き場の見分けを広げる判断を加えた）を Organizer が承認した。
- 追記（2026-12-29。今の判定。docs/package.md から移した）: 置き場の実行ファイルを通す条件は、「いま起動している実行ファイルが
  置き場のもの」ではなく、「置き場の実行ファイル（bootstrap が起動するもの）がいま起動しているバージョンを名乗る」
  （`pin::exe::place_version`。いま起動している実行ファイルがその置き場のものなら起動せずに通す）。conf.d の値ではなく、bootstrap 越しに
  届ける実行ファイルのバージョンと比べる形で、本番では置き場のバージョンは tag と一致するので結果は変わらない。判定表は 1 つの build を
  偽のバージョンの置き場に置いて init と `sync --to` の渡し直しを確認し、別のバージョンを名乗る build は作れないので、文字列だけの照合では
  その渡し直しが止まる。置き場の実行ファイルかどうか（`pin::exe::runs_from`）だけでは足りない。harness-only の `--package-dir` は、
  build した実行ファイルへ exec で渡す sh を置き場に置き、exec の後のいま起動している実行ファイルは置き場のものでなくなるため。
  mise と置き場の実行ファイルは、文字列が違うときだけ起動する。案内を bootstrap から打つ形にしなかった理由の bootstrap のパスの違いは、
  v1.1.0 より前は前の名前で、bootstrap の無い clone もあること。

# sync が消したファイルを tmuxp.yaml の起動の行が名指すときは、次にすることに直す旨を出す

- 症状（実測）: v2.7.0 で役割文の届け先が `.agents/prompts/` から `.agents/harness/prompts/` に移った。sync は旧の 2 本を消して新しい置き場に置くが、
  `.config/tmuxp.yaml` は seed なので、起動の行（`--append-system-prompt "$(cat .agents/prompts/organizer.md)"` など）は旧のパスを指したまま残る。
  seed の tmuxp の単位を断っている clone では `harness template apply` でも直らない（ある派生リポジトリで、固定を v2.7.0 に上げたとき、`template apply --check` は
  tmuxp を含む 14 単位が断ってあるため「当てる 0」で、起動の行 5 本を手で直した。2026-10-17、その派生リポジトリの Organizer の報告）。直す前に `harness start` を打つと、
  読む役割文が無いので tmux を起動せずに止まる。sync の「次にすること」は git add と commit の手順だけを出し、このことを出さなかった。
- 決定: sync が消したファイル（計画の `delete`）のうち、`.config/tmuxp.yaml` の中身が 1 つのパスとして名指すものがあれば、「次にすること」に項を足す。
  項は、名指されたパス（代わりになる届け先が、同じファイル名の届けるファイル 1 つに定まるときはそれも）を並べ、新しい届け先に直してから `harness start` を打つこと、
  自前の配置が要らなければ、その写しを消すとハーネスの配置を読むことを書く（tmux の配置がハーネスの持ち物になる前は、seed の tmuxp の単位を断っていなければ `harness template apply --check` で当て、断っていれば手で直すと書いていた。→ [tmux の配置はハーネスの持ち物にする](./restart.md#tmux-の配置はハーネスの持ち物にする)）。役割文に限らず、sync が消したファイルなら
  何でも対象にする。名指しの判定は、パスの前後がより長い名前や続きのパスの一部でないこと（前は `.`・`-`・`_`・英数字でない。`/` は数えず、`${AGENT_REPO_ROOT}/` や `./` の後でも見つける。
  後ろは `/`・`-`・`_`・英数字でなく、`.` の後に英数字が続かない）。コメントの中の名指しも数える。`.config/tmuxp.yaml` が無ければ出さない。`--check` と、消すものが無い実行では出さない。
  手で打つ sync と自動のバージョンアップの両方で出す。自動のバージョンアップは `sync --to` を別のプロセスで動かすので計画が手元に無く、作った commit で
  削除になったファイルを読み（`git diff-tree --diff-filter=D HEAD`）、同じ判定で成功の知らせ（モデルへの知らせと人への 1 行の両方）の末尾に項を足す。新しい届け先は
  バージョンアップ後の記録（`delivered`）から引く。commit できなかった知らせと、止めた知らせには足さない（その場合は消えたファイルが commit に無い）。
- 理由と却下した案: 起動の行が読むファイルは、sync が消すと `harness start` を止めるので、消したことと名指しは同じ実行の中でしか分からない。2 回目の sync は
  記録から消えた後で何も消さないため、出せるのはこの 1 回だけになる。一般の形にしたのは、判定に役割文の固有の値が要らず（消したパスの文字列を探すだけ）、
  次に届け先を移すファイルでも、tmuxp の起動の行が名指していれば同じ穴が開くため。コメントを数えるのは、Codex の起動例のコメントがコピーの元になり、
  YAML を読まずに済ませるため。見る seed は tmuxp.yaml だけにした。届けるファイルのパスを実行する行を持つ seed は、今のところ tmuxp.yaml だけで、
  ほかの seed（AGENTS.md・README・設定の雛形）は文書や設定で、名指しが古くても起動は止まらない。却下した案: 退役の一覧（`RETIRED_PLACES`）の置き場を tmuxp.yaml から探す案（消していない
  実行でも毎回出せるが、一覧はファイル名を持たず、移した先を示せない）。tmuxp.yaml を sync が直す案（seed の中身を sync が書くことになり、断った単位を黙って変える）。
  確認は、`.config/tmuxp.yaml` が旧のパスを指す clone・新しいパスを指す clone・ファイルが無い clone の 3 つに、変えた後の実行ファイルの sync を当て、
  初めの 1 つだけに項が出ることで行った（判定表は crates/agents-harness/tests/agents_sync.rs の結合テストと crates/agents-harness/src/agents/sync/next.rs の単体テスト）。
- 出どころ: 2026-10-17。派生リポジトリの Organizer の報告と提案を、ハーネスの Organizer が起票した。出す条件と文は Worker が決めた。

# 手で打つ sync は届けたファイルを自分でステージする（commit はしない）

- 症状（実測）: 2026-10-26、mise で入れた v2.16.0 と v2.17.0 の実行ファイル。空の git の clone に v2.16.0 で `harness init --language ja --version v2.16.0` を当てて commit した。
  作業ツリーの差は 0。v2.17.0 で `harness sync --to v2.17.0` を打つと、終了コード 0 で、後の index に staged のものは 0、未ステージの変更は 5 つ
  （.agents/harness/docs/ の checks.md・configuration.md・documentation.md・multi-agent.md と、.config/mise/conf.d/agents-harness.toml）だった。「次にすること」は
  `git add --` の行と `git diff --cached` で確認してから commit する旨を出すだけで、ステージは使う人の手に残っていた。
- 決定:
  - 手で打つ sync（`--to` を含む）は、書き終えた後に、届けた・書き換えた・消したファイルと、commit していない記録（バージョンの固定ファイルと conf.d）を、パスを名指して
    `git add` でステージする（commit はしない）。対象は、今まで「次にすること」の `git add` の行に並べていたものと同じ。ステージの部品（`sync::stage::stage_in_index`）は init と共有する。
  - `git add -A` と `git add .` は使わない。パスは文字どおりに読む（`--literal-pathspecs`）。sync の外でステージした変更と、ステージしていない編集には触れない。
  - 「次にすること」は、ステージしたファイルの数（そのパスの下でステージされているファイルの数）を言う。`git add` が失敗したとき（`.git/index.lock` が在る、など）は、理由と、一部の
    パスはステージされていることがある旨と、今までのまとめた `git add` の行を出して使う人に任せる。終了コードは変えない（ほかの工程の判定のまま）。
  - `--check` は index を変えない。`init --dry` と同じく、`--check` なしの実行がステージするパスを、注記の前に一覧に出す。
  - `sync --to` が固定したバージョンの sync に渡し直した（`version::handover`）ときは、渡し直した側（`retarget`）でもステージする。渡し先がステージしない古いバージョンのことがあり、
    その場合は渡し直した側が受け持たないと、書かれたファイルが未ステージで残るため。対象は、渡し直す前と後の記録（`delivered`）の和（消えたパスも入る）・conf.d・中身が変わったファイル（バージョンの固定ファイルと、このバージョンの一覧が混ぜる先）。
    書いたコードがこのバージョンのものではなく計画が手元に無いので、記録から名指す。記録の中のファイルは、sync が成功すれば届ける中身と一致するので、ステージしても使う人の編集は入らない。
    一部のキーしか書かないファイル（混ぜる先の .claude/settings.json など）とバージョンの固定ファイルは、渡し直す前の中身を読んでおき（`BeforeHandover`）、渡し直した後に中身が変わったものだけを名指す。
    使う人のステージしていない編集が在り、渡し先が混ぜなかったファイルは、ステージされない（Organizer の差し戻しで見つかった。最初の版は、混ぜる先を無条件に名指していた）。
    限界: 渡し先が混ぜたファイルは、使う人のステージしていない編集ごと全体がステージされる（混ぜる sync が自分でステージするときと同じ）。このバージョンの一覧に無い混ぜる先を、新しい渡し先だけが混ぜたときは、見張っていないのでステージされない（古い渡し先の `git add` の行か、新しい渡し先が自分で出す手順に任せる）。作業ツリーにも index にも無いパスは除く（`git add` が全体を拒むため。判定表に、記録にだけ在るパスが混ざっても失敗しない例を足した）。
    渡し先が自分でステージした後に重なっても、同じパスなので変わらない。新しくステージされたものが無いときは数を言い直さない（同じファイルについて 2 行目を出さない）。
    渡し先が 0 以外で終わったときはステージしない（何を書いたか分からず、記録には書いていないファイルも並び、追跡していないものまでステージしてしまうため。手順は渡し先の出力に任せる）。
    失敗したときの「次にすること」の行は、渡し直した側が理由と `git add` の行を出す。古い渡し先が出す `git add` の行が残っても、親の行が「打たなくてよい」と言う。
  - 自動のバージョンアップ（`sync::auto`）は変えない。自分で commit まで行う別の流れで、この手順を出さない。
  - 後の変更: `template apply` も同じ形になった（→ [docs/decisions/template.md / template apply も書いたファイルを自分でステージする（commit はしない）](./template.md#template-apply-も書いたファイルを自分でステージするcommit-はしない)）。
- 理由と却下した案: ユーザの決定（2026-10-26）は、init がステージするようになった（→ [docs/decisions/template.md / init は置いたファイルを自分でステージする（commit はしない）](./template.md#init-は置いたファイルを自分でステージするcommit-はしない)）のに合わせて、
  手で打つ sync も「同じ形にする」こと。ステージだけで commit しないのは、`git diff --cached` で中身を確認してから commit する手順を残すため。却下した案: sync のステージの部品を init と別に持つ案
  （数え方と失敗の扱いが 2 つに分かれて食い違う）。渡し直した側でステージせず、渡し先に任せる案（確認の試しの v2.17.0 のように、ステージしない渡し先では何もステージされない）。
- 確認（2026-10-26、main 3aa97b47 に変更を載せた target/debug/harness）: 空の git の clone に v2.16.0 の実行ファイルで `init --language ja --version v2.16.0` を当てて commit し（差 0）、
  `harness sync --to v2.17.0` を打つと、終了コード 0 で、.agents/harness/docs/ の 4 文書と .config/mise/conf.d/agents-harness.toml の 5 つがステージされ、未ステージの変更は 0 になった
  （v2.17.0 へ渡し直した側が「5 個のファイル」と言う。渡し先の旧コードの `git add` の行も出るが、その後の行が打たなくてよいと言う）。変更前は staged 0・未ステージ 5。
  この build を置き場に置いて渡し直す形（判定表）では、数を言うのは渡し先の 1 行だけ。
- 出どころ: 2026-10-26。ユーザの決定（init のステージの残りを問うた答え「同じ形にする」）。Organizer が `sync --to` の後の index を測って起票し、Worker が実装した。

# バージョンを省いた init は最新の Release を固定し、その版の seed を当てる

- 症状（実測）: 2026-10-27、このマシン。Latest の Release は v2.22.0。mise のグローバルの設定に `"github:Vaduz/agents-harness" = "2.14.1"` が書かれ、リポジトリの外の
  `harness version` は 2.14.1 だった。この状態でバージョンを省いて打つ `harness init` は、起動している実行ファイルのバージョン（v2.14.1）を固定し、
  v2.14.1 に同梱した seed を当てた。固定したバージョンは最初のセッションの自動のバージョンアップで上がるが、seed は初回だけ写すものなので、上がらない。v2.14.1 より後に
  seed に足したもの（設定の `ssh_agent_ask` のコメント・fix-issue の閉じる語の規則・README の手順など）が入らないまま始まった。新しい Release が在ることも知らせなかった。
  v2.22.0 の実行ファイルで空の clone に `init --dry` を打つと、固定するバージョンは v2.22.0 だった。起動しているバージョンを固定する作りは、どのバージョンでも同じ。
- 決定:
  - バージョンは `--version` > この clone の conf.d の固定 > 最新の Release の順に決める。最新の Release は `sync --to latest` と同じ道（`pin::mise::latest`。mise latest で、ユーザの
    minimum_release_age に従う）で問う。minimum_release_age を外す問い合わせは使わない。`--version` か conf.d の固定が在るときは、最新を問わない（ネットワークに出ない）。
  - 最新の Release がいま起動しているバージョンと同じなら、今までどおり、起動している実行ファイルが固定して、同梱の seed を当てる。
  - 新しいなら、書く実行は、何かを出す・書く前に、最新の Release を mise で入れ（入っていれば入れない）、その置き場の実行ファイルに、`init --target <clone> --version <最新>` と渡された
    `--language`・`--no-template` を付けて渡し直す。渡し先は `--version` を渡されるので最新を問い直さず、自分の同梱の seed を当てる。出力と終了コードは渡し先のもの。
  - `--dry` は渡し直さず、何も入れない（今の `--dry` は導入しないため）。固定するバージョンを最新の Release にして出し、seed の項目に「書く実行が、その版を入れて渡し直し、その版の seed を当てる」と出す。
    seed の一覧は出さない（その版の同梱を持たない）。
  - 最新の Release が分からない（オフライン・mise latest が答えない・Release が無い）とき、最新の Release を入れられないとき、その実行ファイルを起動できないときは、止めず、いま起動しているバージョンを固定して続ける。
    理由と「`--version <tag>` で明示できる」を、1 工程目（`?` の項目）と「次にすること」の先頭の項目に出す。終了コードは、続けて書けたなら、うまくいった実行と同じ。
    mise が無いときも最新は分からないが、続けても固定を入れられないので、今までどおり「mise が無い」で何も書かずに止まる（続ける道は、固定を入れられる場合に限る）。
  - 起動しているバージョンを固定する今の形は、既定から外した。得るには `--version <起動しているバージョン>` を渡す。ただし下げない: 最新の Release（mise latest）が
    起動しているバージョンより古ければ（minimum_release_age で新しい Release が隠れているなど）、新しいほうの、起動しているバージョンを固定する。渡し直しは起きない。
    最新が起動しているバージョンと同じ・新しいときは、上のとおり最新を固定する（新しければ渡し直す）。起動しているバージョンが prerelease のときは、今までどおり固定に使えず拒む。
- 理由と却下した案: seed は実行ファイルごとに同梱していて、初回だけ当てるので、古い実行ファイルで始めた clone は後から足された seed を受け取れない。バージョンを省いたときの
  期待は最新で入ることなので、最新の版の実行ファイルに渡し直し、その版の seed を当てる。渡し直しは `sync --to` が固定したバージョンの sync に渡し直す形（→ [sync --to は固定したバージョンのコードで届け直す](#sync---to-は固定したバージョンのコードで届け直す)）と同じ部品（`pinned::launch`）を使う。
  最新が分からないときに続ける形は、ユーザの決定。止める形は、オフラインや mise が無い環境で init が使えなくなる。続けるときは、古い版で黙って入る今回の不具合を再現しないよう、理由を見落とされない位置
  （「次にすること」の先頭）に出す。入れられない・起動できないときも同じ扱いにしたのは、最新が分からないときと同じ理由（init を止めない）による。これは Worker の判断で、渡し先が走った後の失敗には当てない
  （走って 0 以外を返した子の終了コードをそのまま返す。何かを書いたかもしれず、続けると二重に書くため）。
  却下した案: seed だけを最新の版で当て、conf.d は起動している版にする案（固定と seed の版が食い違い、次の template apply が古いだけと読んで戻す）。`--dry` も渡し直す案（導入が要り、`--dry` が書く外の導入をする）。
  `latest_including_hidden` で最新を問う案（ユーザの minimum_release_age の意図に反する）。
  下げない規則の理由（ユーザの決定、2026-10-27）: minimum_release_age が待たせるのは、ユーザがまだ選んでいない新しい Release である。起動しているバージョンは、ユーザが自分で入れたものなので、
  その待機の対象にしない。却下した案: 最新が古くても最新を固定する案（起動しているバージョンより古い版を黙って固定する。v2.22.0 の実行ファイルから v2.16.0 になる）。
- 実測（2026-10-27、mise 2026.10.17。このマシンの scratch の空の clone）: `mise latest github:Vaduz/agents-harness` は 2.16.0 を答え、`mise ls-remote` は「6 newer github:Vaduz/agents-harness releases hidden by minimum_release_age」と出した。
  `MISE_MINIMUM_RELEASE_AGE=0` を付けると 2.22.0（Latest の Release）だった。v2.22.0 の実行ファイルで `init --dry` を打つと、固定するバージョンは v2.16.0 になった。この結果は、下げない規則（上）が無ければ、起動しているバージョン（v2.22.0）より古い v2.16.0 を固定する。規則を足した後は、v2.22.0 の実行ファイルの `init --dry` は v2.22.0 を固定すると出し、渡し直さない
  （最新が古いので）。
- 確認できないこと: 別のバージョンを名乗る実行ファイルは build できないので、判定表は、最新の Release の実行ファイルを引数を記録する script にし、渡される引数と、渡し直すまでに何も書かないことを見る。
  `--version` に自分のバージョンを渡された実行ファイルが自分の seed を当てることは、既存の判定表（`bundled_seeds_are_applied_in_one_run`）が見る。
  判定表は crates/agents-harness/tests/agents_init_latest.rs（最新の Release は包みの mise で模擬し、GitHub には出ない）と、crates/agents-harness/src/agents/init/decide.rs の単体テスト。
- 起動しているバージョンを知らせずに固定に使う入口の洗い出し: init の `decide_version` だけだった。`sync`（素）は固定と違う実行ファイルでは止まり（→ [素の sync は固定したバージョンと違う実行ファイルでは何も書かず止める](#素の-sync-は固定したバージョンと違う実行ファイルでは何も書かず止める)）、`template apply` と `install` は conf.d の固定を使う。
- 出どころ: 2026-10-27。ユーザの決定（「常に最新が入るようにテストを書いておいて」）と、相談への答え: 最新は `sync --to latest` と同じ道（mise latest・minimum_release_age に従う）、最新が分からないときは起動している版で続けて理由を知らせる、
  起動しているバージョンを固定する今の形は既定から外して `--version` で得る。実測で、最新が起動しているバージョンより古く見えることが分かり、
  ユーザが「起動している版（下げない）」と決めた（2026-10-27、Organizer から）。Organizer が実測して起票し、Worker が実装した。

# 外した seed の写しは手を入れていなければ消す

- 症状（実測）: 2026-11-01、このマシンの派生リポジトリ。`.github/workflows/checks.yml` は、派生リポジトリ A では seed の過去の版そのもの（blob 3f06b96f）、派生リポジトリ B では seed と無関係の自前の CI の本体
  （`workflow_call` の workflow で、派生リポジトリ B の別の 2 つの workflow から呼ばれる）だった。ある派生リポジトリは `[github] workflows = false` と `dependabot = false` を設定に書いている。
  seed のパスに、ハーネスが管理するファイルを同じパスで上書きすると派生リポジトリ B の CI が壊れ、seed の写しを残すと派生リポジトリ A に使われない `.github/workflows/dependency-audit.yml` が残り続ける。
- 決定:
  - 単位から外した seed は、`src/agents_harness/harness-template.toml` の `[[retired]]`（path・blobs・replaced_by）に移す。unit は属していた単位。blobs は外す前の `[history.<言語>]` の行の全部（ja と en）。外した後は増えない。
  - sync（バージョンアップのとき。自動のバージョンアップも同じ）は、`[[retired]]` の path の通常のファイルが blobs のどれかと同じなら消す（手を入れていない写し）。違えば書き換えも削除もせず、
    「前の seed のコピーで、編集してあるか、単位を断ってあるもの」として、`replaced_by`（代わりにハーネスが管理するファイル）と一緒に一覧に出す。`--check` の終了コードには数えない。
  - 消すのは、記録（`delivered`）を引く「前に届けたものを消す」と同じ道（plan の delete）に乗せるので、ステージされ、自動のバージョンアップの commit に入る。このバージョンが届けるパスと同じなら消さない
    （届ける側が決める）。symlink・symlink を通るパス・安全でないパス（絶対パス・`..`）は見ない。
  - ハーネスが管理するファイルは、seed と別のパスに置く（seed のパスを上書きしない）。上書きしないので、「手を入れた写しの扱い」は、書き換えないの 1 つになる。
  - template の記録に残る外した単位の名前は、`template apply` が知らない単位として報告し、記録から外す（既存の道）。
- 理由と却下した案: seed は派生リポジトリが育てるものなので、手を入れた写しや、単位を断ったリポジトリの同じ名前のファイルは、ハーネスのものではない。消せるのは、台帳の過去の版と中身が同じ写しだけ
  （ハーネスが置いたまま、誰も触っていない）。同じパスに管理下のファイルを置く案（fate=deliver 相当）は、派生リポジトリ B の CI と ある派生リポジトリの配置を壊すので採らない（Organizer の判断、2026-11-01）。
  `template apply` のときに消す案は、人が打たないと走らず、使っている clone に写しが残り続けるので採らない。sync は自動のバージョンアップで必ず走る。
  単位を断った（`declined`）リポジトリのファイルは、中身が過去の blob と同じでも消さない（Organizer のコメント、2026-11-01 に合わせた）。`[[retired]]` の `unit` が属していた単位で、sync は派生リポジトリの `.config/agent-harness-template.toml` の `declined` を読む。
- 確認できないこと: blob は改行の変換（autocrlf）で変わる clone では一致せず、手を入れた写しとして残る（消さない側に倒れる）。
- 出どころ: 2026-11-01。ユーザの決定（`.github` はハーネスの管理下に置く・dependency-audit.yml は削除・手を入れていない写しは消す）と、Organizer の判断（管理下のファイルは seed と別のパス・
  seed の写しは手を入れていなければ消す）。実装は Worker 2。判定表は crates/agents-harness/src/agents/sync/plan/seeds.rs の単体テストと、crates/agents-harness/tests/ の sync の判定表。

# 管理下の workflow は [github] workflows で断る

- 症状（実測）: 2026-11-01。CI の workflow の seed（`.github/workflows/checks.yml`）を管理下のファイルにする（ハーネスの側で中身と action のバージョンを上げる）。派生リポジトリ B は seed の単位を断り、自前の CI を持つ。
  ある派生リポジトリは `[github] workflows = false` を書いている。管理下の workflow を全部の clone に置くと、使わない clone にも置かれる。
- 決定:
  - ファイルは `.github/workflows/harness-checks.yml`（package の中は `src/agents_harness/ci/harness-checks.yml`）。seed の `.github/workflows/checks.yml` とは別のパスで、手動起動（`workflow_dispatch`）だけなので、リポジトリ自前の `.github/workflows/checks.yml` と並んでも自動では回らない。
    workflow の名前（`name:`）も `harness-checks`。
  - 断る方法は設定の `[github] workflows = false`。届けるファイルの一覧（`harness-delivery.toml`）の `[[switch]]`（to・setting）が、設定の真偽値でファイルを届けるかを決める。false の clone へは届けず、
    前に届けていれば（記録に在れば）次の sync が消す。項目 GH-token も、同じ設定で disabled になる（今までと同じ）。
  - リポジトリごとに変わる値は、今の中身には無い（secret の名前は固定）。変わる値ができたときは、設定から読んで届ける中身へ入れる（届ける `.md` の書き換えと同じ位置に、届ける中身を組む 1 か所を置く）。
  - 手を入れた `.github/workflows/checks.yml` が残るリポジトリ（派生リポジトリ B）は、そのまま使え、ハーネスの workflow が増えるだけ。要らなければ `workflows = false` にする。
- 理由と却下した案: 断る方法を単位の `declined` の記録にする案は、sync が template の記録を読む結合が増え、単位が外れて意味を失う。設定のキーは既に `[github] workflows`（GH-token の切り替え）が在り、
  同じ「CI の workflow を使うか」を 1 つのキーで言える。新しいキー（`checks_workflow` など）を足す案は、同じ意味の設定が 2 つになるので採らない。
- 出どころ: 2026-11-01。Organizer の判断（CI は管理下の workflow を置くかを断る方法とあわせて Worker が決める）。実装は Worker 2。判定表は crates/agents-harness/tests/ の sync の判定表と、
  crates/agents-harness/src/agents/sync/plan/diff.rs の単体テスト。

# 名前で打った harness が固定したバージョンと違えばその clone の bootstrap へ引き継ぐ

- 症状（実測）: 長く動いているセッションの中でエージェントが名前 `harness` で打つコマンドが、今の固定と違うバージョンの実行ファイルで動いた（2026-11-11、このマシン、mise 2026.10.17）。Worker のセッション（約 15 時間前に起動）で `harness tasks report` が、固定より古い v2.36.0 の役割の判定の不具合で止まった。Organizer のセッション（約 2 日前に起動）の `harness` は 2.35.0 で、`tasks` を知らなかった。解決の経路は 3 つで、ずれるのは 1 つ。
  - mise の shim（`~/.local/share/mise/shims/harness`）は、打つたびに cwd の mise の設定から固定を引く。派生リポジトリで打つと固定のバージョンが答えた。
  - `mise activate zsh` をした対話の shell は、プロンプトごとに `PATH` の先頭へ、cwd の固定のバージョンの置き場（`installs/github-vaduz-agents-harness/<バージョン>`）を入れ直す。その shell の中で打つと固定のバージョンが答えた。
  - その shell から起動したエージェントのプロセスは、起動の時点の `PATH` を持ち続ける。`/proc/<pid>/environ` の `PATH` にある置き場のバージョンは起動の時刻と対応し（2026-11-10 11:31〜11:39 起動が 2.35.0、同日 17:14 起動が 2.36.0、2026-11-11 10:39 起動が 2.37.0）、2026-11-03 起動の Codex の app-server は 2.29.0 だった。置き場の行は shim の行より前にあり（置き場が 13 番目、shim が 22 番目）、名前 `harness` は shim に届かず、起動の時の置き場の実行ファイルに当たる。固定を書き換えても、動いているセッションの `PATH` は変わらない。
  hook は bootstrap を通るので、固定のバージョンで動く。
- 決定: 実行ファイルは、`main` の頭（子や thread を作る前）で、動いている自分が、その clone の求める実行ファイルかを比べ、違えば、その clone の bootstrap を同じ引数で `exec` して引き継ぐ。名前で打っても、bootstrap で打ったのと同じ結果になる。
  - 比べる相手: 派生リポジトリは conf.d の固定のバージョン（書き形は `pin::version::tag_form` でそろえる）。ハーネスのリポジトリは、動いている実行ファイルがその clone の `target/` の下の build かどうか。`target/` の下なら、開発用の build・テストの build・計測の build のどれでも、そのまま動く。それ以外（PATH の mise の置き場の実行ファイルなど）は、バージョンの数字が同じでも引き継ぐ。リリースの直後は、PATH の実行ファイルと開発用の build の数字が同じで、中身が違うため。
  - 引き継ぎ先は、その clone の bootstrap（派生リポジトリは `.agents/harness/bin/bootstrap`、ハーネスのリポジトリは `src/agents_harness/bin/bootstrap`）。固定の解決（mise の呼び方・ハーネスのリポジトリの build・取れないときの文面）は bootstrap の 1 か所に残る。
  - 引き継ぐときは、stderr に 1 行出す。派生リポジトリの文は、動いている実行ファイル・バージョン・固定・引き継ぎ先・直し方のセッションの再起動を言う。ハーネスのリポジトリの文は、名前で引いた実行ファイルが開発用の build でないこととだけ言い、直し方を `src/agents_harness/bin/bootstrap <下位コマンド>` の形にする。名前で引ける実行ファイルは、いつもマシン全体の固定のリリースの版なので、再起動しても知らせは出続け、再起動は勧めない。同じなら何も出さない。
  - 引き継げないとき（bootstrap が無い・実行できない・`exec` が失敗した）は、止めずにその実行ファイルで続け、stderr に 1 行出す（理由と、使う bootstrap）。`exec` が成功した後は bootstrap の動きになり、bootstrap が固定のバージョンを起動できなければ（`mise where` や `mise install` の失敗）、bootstrap を打ったときと同じく、その案内を出して終了コード 1 で終わる。止めるかどうかは、`restart` の既存の検査（→ [固定したバージョンと違う harness の restart は止めて bootstrap の形を案内する](./restart.md#固定したバージョンと違う-harness-の-restart-は止めて-bootstrap-の形を案内する)）が持つ。
  - 引き継がない: 下位コマンドが無い・先頭がオプション（`--version`・`--help`）・`help`・`version`・`hook`・`__bundled`。`version` は差を報告するために、`--version` は `pin::exe::place_version` が固定でない実行ファイルの答えを読むために残す。`hook` は bootstrap を通る。clone のルートを引けないとき・固定が無い clone・ハーネスを入れていない clone も、そのまま動く。
  - 印の環境変数 `AGENTS_HARNESS_PINNED`: 起動の判定が済んでいることを示す。bootstrap が固定の実行ファイルを起動する前に付け、引き継ぎの `exec` と、意図して別のバージョンの実行ファイルを起動する `pinned::launch`（`sync --to`・init・install）も付ける。実行ファイルは `main` の頭で読み、自分の環境から外すので、`start`・`restart`・`workers` が起動するセッションと子は受け継がない。付いている起動は引き継がない。印が無い古い bootstrap でも、固定と自分が同じなら比べるだけで終わる。
  - 比べる前にするのはファイルの読みだけ。バージョンが同じなら、外部のプロセスを増やさない。bootstrap を通る起動（hook を含む）は、bootstrap が付ける印で、比べる読みも省く。
  - 既存の決定との関係: `restart` の決定の「exec で引き継ぐ案」の却下を、この決定で更新する。`restart` の検査は、引き継げなかったときの残りとして残す。
  - リリースした版を、ハーネスのリポジトリの中でそのまま動かすとき（公開した版の dashboard など）は、`AGENTS_HARNESS_PINNED=1 harness watch` の形で印を付けて打つ。印が付いた起動は引き継がれない（打ち方は docs/release.md の「公開の後」）。
  - 古い実行ファイルそのものは直せない（既に配った版は変わらない）。この決定を含む版が `PATH` に残り、その後に固定が進んだときから効く。含まない版が `PATH` に残っている間は、文書（バージョンアップの文書の節）と点検の T17 が扱う。
- 理由と却下した案: `restart` の決定は、引き継ぎを「どのバージョンの実行ファイルの動きか見えにくくなる」ことで却下し、止めて案内する形にした。その後も同じずれが 2 回起きた（2026-11-10 の Organizer の shell、2026-11-11 の Worker）ので、止める形だけでは防げていない。見えにくさは、引き継ぐたびの stderr の 1 行と、`version` が出す「起動している package」の行で答える。引き継ぎ先を bootstrap にするのは、mise の呼び方・build・失敗の文面が実行ファイルの側にもう 1 つ要らなくなるため。却下した案:
  - 知らせだけで引き継がない: エージェントが毎回打ち直す。`harness tasks` には対応する bootstrap の形の許可の規則が無く、打ち直しで権限の確認が出る下位コマンドが在る。
  - 案内の文と許可の規則を bootstrap の形に変える: 配った配線の許可を全部書き換え、派生リポジトリが sync を受けるまで効かない。名前で打っても正しくなる方を採る。
  - 実行ファイルが `mise where` と `target/debug/harness` を自分で引いて `exec` する: 固定の解決が bootstrap と実行ファイルの 2 か所になる。
  - ハーネスのリポジトリをバージョンの数字で比べる: リリースの直後に引き継がない。
  - ハーネスのリポジトリで「その clone の `target/debug/harness` そのもの」で比べる: 計測の build（`target/llvm-cov-target/`）と cross build を引き継ぎ、テストが別の実行ファイルを測る。`target/` の下かどうかで見る。限界: `CARGO_TARGET_DIR` で `target/` の外に build した実行ファイルは、引き継ぎの対象になる（bootstrap が `target/debug/harness` を build して起動する）。
  - 印を使わず、比べるだけで済ませる: 固定の置き場の実行ファイルが固定の書き形と違うバージョンを答える場合（作り物の固定を使う判定表など）に、bootstrap が起動した実行ファイルがもう 1 度引き継ぎ、`sync --to` が起動した新しいバージョンは、まだ書き換えていない固定へ引き戻される。印は、それを防ぐ。
- 確認: 2026-11-11。判定表は単体（固定が違う・同じ・書き形の違い・固定が無い・conf.d が無い・印・除く下位コマンドのそれぞれ、ハーネスのリポジトリで `target/` の下と外）と、結合（偽の bootstrap が引数と印を受け取り終了コードが戻る例と、同じバージョン・印・`version`・bootstrap が無い例。引き継ぎを止めると 3 件、印を外さないと 1 件が落ちることを見た）を置いた。実物は、使い捨ての clone を `init --version v2.36.0` で固定し（mise は `MISE_OFFLINE=1`、データの置き場だけ実物、設定・cache・state は使い捨て）、引き継ぎを持つ build の写しを `PATH` の先頭に置いて、`harness recall -h` を打つと、v2.36.0 が答え（`recall` を知らない）、1 行の知らせが出た。印を付けると写しが答えた（`recall` の説明）。ハーネスのリポジトリでは、写しが `src/agents_harness/bin/bootstrap` へ引き継ぎ、開発用の build が答えた。`harness version` は引き継がず、固定との差を出した。hook の経路（印を付けた `hook guard`、空の標準入力、開発用の build、40 回の中央値）は、印と除く引数を、ファイルを見る前に判定する形にして、変わらず 1.5 ms 台（判定の前に root を引く形も 1.5 ms 台で、差は測れなかった）。測っていないこと: Codex の sandbox の中で、古い実行ファイルの引き継ぎが bootstrap の `mise where` を呼ぶ動き。印を起動したセッションへ渡さないことは、子のプロセスの環境で判定表が見ている。セッションを起動する `start` は、環境を `launch::environ()`（このプロセスの環境）から組み、`restart` は起動の行だけを tmux に渡すので、環境から外せば両方に届かない（コードを読んだ結果で、起動したセッションの環境そのものは見ていない）。
- 追補（リリースの前の確認で派生リポジトリを読むとき）: 固定が古い派生リポジトリで `tasks` を打つと、引き継ぎ先の版が「知らない下位コマンド」と答えた。固定が v2.40.0 の派生リポジトリで、
  `AGENTS_HARNESS_PINNED=1 <ハーネスの clone>/target/debug/harness` の形の `recall import --check --json` と `tasks list` は、開発用の build の答えを出した。
- 出どころ: 2026-11-11。Worker の調査と案を Organizer が承認した（引き継ぎ先を bootstrap にする・引き継ぐときに 1 行出す・ハーネスのリポジトリの条件を `target/` の下かどうかにする・印を起動したセッションへ渡さない）。

# 固定が引き継ぎより古い clone には Worker のペインを開かず clone を進めてからにする

- 症状（実測）: 前から在る Worker の clone の固定が古いまま新しいペインを起動すると（2026-11-15、このマシン、mise 2026.10.x、zsh と `mise activate`）、そのセッションの中で名前 `harness` で打つコマンドが、起動の時点の固定の版の実行ファイルで動き続け、固定が上がった後も変わらない。派生リポジトリの Organizer が、`workers add` で起動した Worker の `harness tasks report` が「知らない下位コマンド: tasks」で落ちると知らせた（そのペインの `which harness` と `harness version` の起動している package は 2.33.0、clone の固定と bootstrap は 2.47.0）。担当の記録は「作業中」のまま残り、`tasks accept` が断った（Organizer が `tasks withdraw` で終えた）。
  - `start` の Worker・`workers add`・`restart --new` は、どれもペインを同じ形で開く（clone で対話のシェルを作り、起動の行を打ち込む。`open_pane` と再起動の組み立て）。ペインのシェルの `mise activate` が、プロンプトで clone の conf.d の固定の置き場を `PATH` の先頭に入れ、エージェントはその `PATH` を受け取る。使い捨ての clone で `zsh -ic 'echo $PATH'` を測ると、固定 2.33.0 は 2.33.0 の置き場を、固定 2.47.0 は 2.47.0 の置き場を `PATH` に入れた。どの 3 つも、既に在る clone を pull しない（`prepare` は `worker.is_dir()` で返り、`start` が止まるのは役割文と配線を持たないときだけ）。
  - 名前で打ったコマンドを clone の bootstrap へ引き継ぐ実行ファイルを持つ最初の release は v2.39.0 で、`crates/agents-harness/src/pin/handover.rs` を足した commit を含む最初の tag で確かめた。固定が v2.39.0 以上の clone のセッションは、固定が後で上がっても、引き継ぎが固定のバージョンへ戻す。v2.39.0 より古い固定（`tasks` を持つのは v2.36.0 から）の置き場は、引き継ぎを持たないので戻らない。
  - 起動する側が別の実行ファイルを `PATH` の前に置く形は効かない。Claude Code の Bash の道具は `zsh -c 'source ~/.claude/shell-snapshots/snapshot-….sh …'` で動き、その snapshot に、対話のシェルから取った `export PATH='…'` が文字のまま入っている（固定の置き場も入っている）。`PATH=/tmp/wrapdir:$PATH zsh -i -c 'echo $PATH'` を測ると、足した置き場は 67 番目で、mise の固定の置き場（14 番目）と shim（23 番目）より後ろだった。`mise activate` が、自分の置き場を先頭に入れ直すため。
  - mise の側から止める形も効かない。`MISE_DISABLE_TOOLS` は、古い clone の bootstrap の `mise where` も止め、hook が全部落ちる。環境変数でバージョンを替える形は、`github:` の道具に届かなかった（`MISE_GITHUB_VADUZ_AGENTS_HARNESS_VERSION` は、道具の名前が registry に無いという警告で終わる）。
- 決定: 既に在る Worker の clone の固定（作業ツリーの conf.d）が `pin::launch_gate::HANDOVER_SINCE`（v2.39.0）より古ければ、ペインを開かずに止め、clone と固定と直し方（その clone で `git pull --ff-only` を打ち、もう 1 度打つ）を言う。ほかの clone は書かない（`workers add` は在る clone に触らない、の決定のまま）。その clone を進めるのは、その clone のセッションか人で、命令を打った側（Organizer）は、自分の clone でない clone を進めない。`restart --new` なら、その clone で動いている Worker が先に打てる。Organizer の役割文（原文と訳）にも、止まったときはその Worker に打たせる・居なければユーザに頼む、と書いた。
  - 見る命令は 3 つで、`--check` でも同じに止まる。`harness start`（tmux を起動する前、clone を用意する前。止めるのは在る clone だけ。用意する clone は origin の固定を持ち、`git pull` では上がらない）・`harness workers add`（次の番号の clone が在るとき）・`harness restart --worker <番号> --new`（`--closed` が再起動するときも）。`--resume`（Organizer が打つものも、watch の自動の再起動も）は止めない。続ける会話は、既に持つペインを直す道で、止めても `PATH` は変わらず、遅れたセッションがそのまま動き続けるだけになるため。コードのコメントと、この決定にだけ書き、停止の文には書かない。
  - 固定が v2.39.0 以上・conf.d が無い（ハーネスのリポジトリ・ハーネスを入れていないリポジトリ）・固定を読めない（衝突の印・読めない名前）clone は、今までと同じに動き、出力も変わらない。`start --check` は、古い clone が在るときだけ 1 行（件数と clone）を足す。
  - 閾値は定数 1 つで、新しい引き継ぎの版が出ても動かない。上げるのは、引き継ぎそのものが変わったとき。
  - すでに動いているセッションは、この決定の対象でない（起動した時の `PATH` は変えられない）。直し方は文書（バージョンアップの文書の節）にある: bootstrap の形で打つか再起動する。担当の記録が「作業中」のまま残ったときは、Organizer が `tasks withdraw` で終える。
- 理由と却下した案: `PATH` を起動する側から直す形が全部効かないので、直せる点は「古い版が `PATH` に入る前に clone を進める」だけで、その直し方は 1 つに決まる（`git pull --ff-only`）。役割文・配線を持たない clone で止める既存の形（`start` の `without_role`・`without_wiring`）と同じ形にした。止めずに警告だけにする案は、`start` では tmux へ画面が渡る直後に見えなくなり、`workers add` と `restart --new` では警告が出ても、ペインが開いて割り当てが届き、Worker が落ちるので、採らない。却下した案:
  - 起動の行に `PATH=<引き継ぎを持つ wrapper の置き場>:$PATH` を付ける: 上の実測のとおり、snapshot を読んだ後は mise の置き場が前に来る。
  - `MISE_DISABLE_TOOLS` で、ペインの中の `mise activate` に ハーネスの置き場を入れさせない: hook が全部落ちる。
  - 起動する側が Worker の clone を pull する: 「clone ごとに 1 エージェント」と「他の clone の作業ツリーを書かない」に反する。
  - 案内の文と許可の規則を bootstrap の形にする: 引き継ぎの決定が却下した案と同じ理由（配った許可を全部書き換える）。
  - 固定が Organizer の clone の固定と違えば止める: 引き継ぎを持つ版の固定は、遅れていても動く。止める条件は、直せないものだけにする。
- 確認: 判定表は単体（`pin::launch_gate`。v2.38.0・2.33.0・2.4.0 は止め、v2.39.0・2.39.0・v2.47.0・v2.100.0・固定の行が無い・conf.d が無い・`latest` は止めない）と、結合（`start`: 在る clone の固定が古ければ tmux も tmuxp も起動せず clone も用意しない。新しい・conf.d が無い・まだ clone が無い起動は出力が変わらない。`workers add`・`restart --worker 2 --new`: 実物の tmux と tmuxp で、止めたとき何も開かず、固定を上げれば通る。`--resume` は止めない）に置いた。
- 出どころ: 2026-11-15。派生リポジトリの Organizer の知らせを、Worker が測って案を出し、Organizer が承認した（止める形・止める命令と `--resume` を止めない線引き・閾値・直す主体の文面・役割文への追記）。

# PR の形ではセッションの開始時に自動ではバージョンアップせず、Organizer が PR で取り込む

- 症状（実測）: PR の形（設定 `[tasks] flow` は既定の `pr`）の派生リポジトリの Worker の clone 2 つで、セッションの開始時の自動のバージョンアップが、その時点の branch に commit を作った（2026-12-07。その clone の `git log` と `git branch --contains` で確認）。既定のブランチに居た clone では、ローカルの main に commit が残った。PR の形の Worker の clone から既定のブランチへの push は guard が止めるので、push できない。Issue の branch に居た clone では、`restart --resume` の後に、Issue の branch に commit が入った。自動のバージョンアップのコードは、今の branch・`[tasks] flow`・clone の役割を読んでいなかった。2026-09-30 の決定の理由（各 clone が独立に上げ、同じ中身の commit は rebase が落とす）は、既定のブランチへ push できず rebase もしない Worker には当てはまらない。
- 決定（ユーザの決定、2026-12-07。2026-09-30 の「常に最新にする」決定を、PR の形ではこの形に改める）:
  - PR の形では、どの clone も（Organizer の clone も、どの branch も、どの役割も）、セッションの開始時に自動ではバージョンアップしない。何も書かず、ステージも commit もせず、新しい Release があることを知らせる。push の形は変えない。
  - 新しい Release は、Organizer が branch で `harness sync --to <tag>` を打って commit し、PR を出して、自分で merge して既定のブランチへ入れる。Worker の clone は、次の担当の始めの `git pull --ff-only` で受け取る。Organizer が新しい Release に気づく時点は、担当を受け入れた後の `bootstrap sync --to latest --check`。手順は Organizer の役割文にある。
  - 流れは、clone の `HEAD` に commit した設定から読む（`harness tasks` と guard と同じ）。読めないときは、上げない側にする。
  - PR の形でも、origin の既定の branch の固定がこの clone の固定より新しければ、取り込むことを知らせる。既定の branch は `harness tasks` と guard と同じ決まり（`origin/HEAD`、無ければ `origin/main`・`origin/master`）で決める。今の branch の upstream へは落ちない（Worker の clone では、それが Issue の branch になる）。知らせは rebase を勧めない。
  - `[harness] auto_update` は、PR の形ではどちらの値でも上げない。true は Organizer が PR で取り込み、false はユーザの指示があるときだけ取り込む。
- 理由と却下した案: PR の形では、既定のブランチへの変更は PR を通る。セッションの開始の hook が commit を作る限り、その commit は、PR を通らずにその clone の branch か
  ローカルの既定のブランチに置かれる。取り込む作業を Organizer の PR の 1 つにすれば、経路が 1 つになる。Codex のセッションにはこの hook が無いが、手順は役割文にあるので、
  Codex の Organizer も同じに取り込める。この決定を含むバージョンへのバージョンアップは、その前のバージョンの実行ファイルが前の形で行うので、止めたいリポジトリの順番は
  次のとおり。固定がこの決定を含むバージョンに届くまで `auto_update = false` にし、そのバージョンを `harness sync --to` で
  PR にして取り込んでから、設定を戻す。却下した案:
  - PR の形の Worker の clone だけを知らせるだけにし、Organizer の clone は既定のブランチで上げて commit する案（計画として示し、ユーザが採らなかった）。既定のブランチへの変更が PR を通らない。
  - hook が branch を push して PR を作る案: セッションの開始の hook からの外向きの操作になる。
- 出どころ: 2026-12-07。派生リポジトリの Organizer の報告と、Organizer の確認。決定の 2 つはユーザ、細部は Worker の案を Organizer が承認した。

# seed が古いときは次にすることと自動のバージョンアップの知らせが template apply を挙げる

- 症状（実測）: 2026-12-30、使い捨てのリポジトリで偽の `mise` とローカルの origin を使い、v2.56.0 で `init` した後、配布する文書の見出しを変えた次のバージョンの build へ上げた。`sync --to` は 0 で終わり「次にすること」は `git diff --cached` と commit だけを挙げたが、`template apply --check` は 1 だった。commit 前の検査に `docs` が無ければ commit は通り、その後の `docs` はリンク先の見出しが無くて 1、点検の C21 は不備になった。`docs` があれば commit が止まった。push の形の自動のバージョンアップは戻し、知らせの「commit 前のチェックを通してから `sync --to`」に従っても同じ失敗になった。どの場合も、commit の前に `template apply` を打てば通った。
- 決定:
  - `sync` は、何かを書いた後（配布した中身に差が無く記録だけが未 commit の場合を含む）、適用の記録がある clone で、同梱した seed を `template apply --check` と同じ計画で比べる。書くファイルがあれば「次にすること」の commit の前に `.agents/harness/bin/bootstrap template apply` を挙げ、適用できないファイルは名前を挙げる。適用できないファイルだけのときは、`template apply` を次の手順としてではなく、確認用の結果を `tmp/` に出し直し方を言うものとして挙げ（`sync` と `--check` は結果を書かない。自動のバージョンアップが読むコマンドの形にはしない）、意図して変えたファイルの `--resolved` と `--decline` を挙げる。記録の無い clone と、seed の差が記録だけのときは、何も出さない。`sync` は seed を書かず、終了コードと `--check` は変えない。
  - 自動のバージョンアップは、新しい版の `sync` の出力に `template apply` のコマンドが（逆引用符で囲んだ形で）あれば、commit できた知らせに 1 文を足す。seed は書かない。このコマンドの文字列は版の間の約束で、後の版も同じ形で出し、`sync` の他の行には出さない。bootstrap のパスを付けるのは、動いているセッションの `harness` が前の版のことがあるため。
  - commit できなかったときの知らせは、失敗の理由を分けず、どちらでも通る手順を言う。
  - PR の形の Organizer は `sync` が挙げたときに `template apply` を打つ。終了コード 1 のとき、seed を手で直さず、commit と検査が通れば進めて、残ったファイルをユーザに伝える。通らなければ、検査が失敗したときと同じに報告する。seed はリポジトリが管理するファイルで、衝突や置き換えの判断はリポジトリの持ち主のもの。
- 理由と却下した案: 却下した案は次のとおり。
  - `sync` が seed を書く: seed はリポジトリが管理するもので、書くかどうかは持ち主が決める。
  - `template apply` を `permissions.allow` に入れる: 1 回目の適用は人が確認する（→ [install はテンプレートの判定をフラグなしで起動するが、CI では seed を書かない](./template.md#install-はテンプレートの判定をフラグなしで起動するがci-では-seed-を書かない)）。
  - `sync` が `ready` を呼ぶ: バージョンの確認は `sync` が先にしており、`ready` の比較の方が厳しい。
  - 記録だけの差でも出す: 古い seed のファイルは無い。
  - 自動のバージョンアップが、失敗の理由を分けるために、戻す前に新しい版を実行して git-dir の記録に欄を足す: 条件を書いた手順で、どちらの理由でも通る。
- 確認: 単体テストは、`APPLY_STEP` が出るのは書くファイルがあるときだけであること、成功の知らせがその有無に従うことを対で持つ。結合テスト（`crates/agents-harness/tests/agents_sync.rs`）は、記録の無い・今の版の・古い・適用できないだけの・断った seed の 1 本の流れで `sync` の出力全体を読む。
- 出どころ: 2026-12-30。Worker が案を出し、Organizer が承認した。

# クラウドのセッションではハーネスが宣言した名前だけを versions host に問い合わせる

- 症状（実測）: Claude Code on the web の新しいセッションでは、`Vaduz/agents-harness` を付けていないと、固定したバージョンを
  インストールできず、guard がほぼすべてのコマンドを止めた。api.github.com はセッションに付けたリポジトリにしか応答せず、
  公開のリポジトリも 403 になった（2027-01-01、Claude Code 2.1.358、Ubuntu 24.04.5、mise 2026.12.22）。
  同じ場所で `MISE_USE_VERSIONS_HOST=false` を付けない `mise install` は 2.3 秒で終わり、GitHub の attestation も確認した。
  一方、versions host への問い合わせを有効にした `mise install <ツール>` は、インストールに成功した後、clone の mise の設定に
  ある別のツール（確認用の架空の `github:myorg/secret-tool`）の名前も versions host に送った（このマシンの mise 2026.12.22、
  隔離した設定、`MISE_DEBUG=1` の要求の行）。失敗するインストールでは送らなかった。`MISE_NO_CONFIG=1` を付けて
  `<ツール>@<バージョン>` を指定すると、指定したツールだけを問い合わせ、後の `mise where` は clone の設定のままインストール先を
  解けた。この設定では、インストール済みの uv を yamllint のインストールが見つけないので、2 つを 1 回のコマンドで指定する。
  測り方は、mise の設定・data・HOME を一時ディレクトリに向け、versions host を有効にして実際のネットワークでインストールし、
  `MISE_DEBUG=1` の出力の GET の行にある URL を数えた。また、versions host を使わない `mise install` は、`core:rust` の
  バージョンの一覧を api.github.com（rust-lang/rust の release）から取得し、api.github.com を拒む proxy の下では rust を
  インストールできなかった（同じ mise）。
- 決定: 環境変数 `CLAUDE_CODE_REMOTE` が `true` のときだけ、ハーネスが宣言する公開の名前（ハーネスと、同梱の
  `src/agents_harness/harness-tools.toml` のツール）のインストールを、`MISE_USE_VERSIONS_HOST=true`・`MISE_NO_CONFIG=1`・バージョンの指定で行う。
  process 全体の `false` と、ほかの mise の呼び出しは変えない。ハーネスのリポジトリだけは、追跡する `.config/mise/conf.d/harness-tools.toml` と
  `.config/mise/conf.d/rust-dev.toml` の名前も公開の名前として扱い、mise にこの 2 つのファイルだけを読ませて
  問い合わせる。対象の呼び出しは
  [docs/distribution.md / クラウドのセッション](../distribution.md#クラウドのセッション)にある。
- 理由と却下した案: 「mise の versions host への問い合わせを止め、private の名前を送らない」の決定は保つ。却下した案: クラウドの
  セッション全体で `true` にする（リポジトリが宣言した名前を送り、`[node] install` やリポジトリの mise の呼び出しにも及ぶ）。
  コマンドの引数をハーネスの名前に限るだけにする（インストールの後の解決で、ほかの名前を送る）。`versions_host_exclude` に
  リポジトリの名前を並べる（除く側の一覧なので、漏れた名前が送られる）。Release のアーカイブを `http:` backend で取得する
  （attestation を確認しない）。
- 出どころ: 2027-01-01。案は Worker が出した。

# クラウドのセッションでは mise のグローバルの設定で versions host を無効にする

- 症状（実測）: クラウドのセッションでは、ハーネスが mise をインストールした後、エージェントのシェルの `MISE_USE_VERSIONS_HOST` は
  未設定で、`mise settings get use_versions_host` は `true` だった（2027-01-01、Claude Code 2.1.358、mise 2026.12.22）。隔離した設定で
  架空の `github:` のツールを宣言したリポジトリでは、`install`・`exec`・`ls`・`ls --current`・`outdated`・`current`・`env`・`where`・`which`・
  `upgrade --dry-run` のどれも、架空の名前を versions host に送った（`MISE_LOG_FILE_LEVEL=trace` の要求の行）。公開のツール（`shellcheck`）を指定した `latest`・`ls-remote` と、`hook-env` は
  送らなかった（private のツールを指定した `latest`・`ls-remote` は測っていない）。グローバルの設定に `use_versions_host = false` を書くと、確認したコマンドは versions host に接続しなかった。変数
  `MISE_USE_VERSIONS_HOST=true` は設定より優先され、`MISE_NO_CONFIG=1` はグローバルの設定も読まない。`mise settings ls` はファイルに書かれた
  値だけを出し、環境変数の値を出さない。
- 決定: クラウドのセッションでは、bootstrap が mise のグローバルの設定に `use_versions_host = false` を書く。値がすでに書かれていれば
  変えない。ハーネスが出すインストールのコマンドは、ハーネスが宣言するツールについては、開始時のインストールと同じ形にする。
  手順は [docs/distribution.md / クラウドのセッション](../distribution.md#クラウドのセッション)にある。
- 理由と却下した案: 「ハーネスはユーザの設定を書かない」の例外にする。クラウドのコンテナにはユーザが手で設定を書く機会が無く、
  エージェントの操作なしで private の名前を送らないことが要件である。却下した案: SessionStart のフックの `CLAUDE_ENV_FILE` で変数を
  渡す（届く範囲を確認していない。設定ファイルは、どのシェルの mise も読み、コンテナの再起動の後も残る）。
- 出どころ: 2027-01-01。案は Worker が出した。
- 追記（2027-01-01）: 実際のクラウドのセッション（Claude Code 2.1.358、mise 2026.12.22）で、この設定が書かれ、手で実行した `mise` が
  versions host に要求を送らないことを確認した。確認した内容と、`mise exec` が失敗する場合は
  [docs/distribution.md / クラウドのセッション](../distribution.md#クラウドのセッション)にある。
