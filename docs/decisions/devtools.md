# devtools — 開発の環境・開発用の道具・一時置き場の決定

ハーネスのリポジトリでだけ回す開発用の下位コマンド（`check-derived`・`harness-only`・`release-check`・`doctor-cases`）、
開発用の分岐（bootstrap が起動する build 済みの実行ファイル）、判定表が作る一時の置き場と外のプロセス、同梱するデータの
build に関する決定を残す。手順の本文は `docs/development.md`・`docs/release.md`・`docs/host-measurement.md` にあり、ここには、なぜそう決めたかだけを書く。

# check-derived は agents-template の checkout を clone して init で組む

- 症状（実測）: package の形への移行の後も、判定表のうち 3 つ（写しの形の update の判定表・check-derived・その判定表の
  組）が、写しの形の clone を組む前提のまま「段階 3 まで回さない」一覧に残っていた。package の形の clone からは組めず、今ある
  派生リポジトリはすべて package の形へ移っていた。組み直した check-derived を agents-template v0.2.3 の checkout に
  当てた 2026-09-27 の実測（bun 1.4.2、約 12 秒）では、派生の 1 回目の Node の手順で 4 件が落ちた。eslint が環境の中の
  package の TypeScript を読むこと、tsconfig に合う `.ts` が 1 本も無い clone で typecheck が TS18003 になること、断片の整形の
  指定が写らないことで、いずれも agents-template の seed と断片の側の欠けだった。
- 決定: check-derived は、`--template` で渡した agents-template の checkout を clone し、この clone で作った実行物を入れて
  init を当て直した clone を「派生リポジトリの 1 回目」として組み、check・doctor と、README の手順どおりの Node の 1 回目を回す。
  工程は 3 つで、届けたファイルの検査（sync・check hook・doctor が通り clone を汚さない）、`.agents/*` を無視して届けた置き場だけを
  打ち消す形での同じ検査、README の例の `[git.pre_commit] steps` で `.ts` を commit するところまで。写しの形の工程は持たない。
  写しの形の update・その判定表・移行の置き場は役目を終えたとして消し、「回さない」一覧は空にした。部品は harness-only と
  共有する。この形は後に、同梱したテンプレートの seed を空の clone に当てて組む形に替わった（→「check-derived は言語ごとに
  空の clone を組んで確認する」）。agents-template は 最後の push（2026-10-04）の後に archive され、今は使わない。
- 理由と却下した案: 派生リポジトリの 1 回目で落ちるものは、テンプレートの seed を変えた commit が入った時点で見つけたい。
  派生が実際に踏む手順（README どおり）を道具が打てば、README の例が古くなったことも落ちる。却下した案: v0.1.0 の tag から
  写しの形の clone を組んで回す形に直して update の判定表を残す案（写しの形の派生がもう無く、保守の対象が増えるだけなので、
  Organizer が消す案を採った）。
- 出どころ: 2026-09-27。Organizer（Worker の案のうち消す案を採り、検収した）。

# 開発用の下位コマンドは、ハーネスのリポジトリでだけ回す

- 症状（実測）: 開発用の下位コマンド 4 つ（release-check・harness-only・check-derived・doctor-cases）は、ハーネスの
  リポジトリの作業ツリー（crates と判定表）を前提にし、ほかの clone では意味を持たない。check-derived を agents-template の
  checkout に当てた所要時間は約 11 秒だった（2026-10-01）。
- 決定: 4 つを `crates/agents-harness/src/devtools/` に置き、ハーネスのリポジトリでだけ回す（-h より先に見る）。
  release-check は、tag の名前とバージョンを照合し、origin の tag・clean な clone・HEAD が origin の main に在るかを見る。
  判定表の確認は次のとおり決めた。(1) release-check の判定表は、一時の bare の origin と clone を組み、ネットワークを使わない。
  (2) doctor-cases の口は、Rust の判定表（cargo test の doctor の組）を回す。(3) harness-only の落ちる例は、init の後に
  届けたものを 1 種類消す sh を置いた実行物で作る（実行ファイルが届けるファイルの一覧を同梱するので、一覧から外せない）。
- 理由と却下した案: 開発用の道具を派生リポジトリへ届けない決まりに沿った。ネットワークを使う形は check --harness の
  たびに回るので、release-check の判定表は一時の origin で閉じた。却下した案: check-derived の agents-template の使い方
  （URL か checkout）を変える案（公開の界面は変えない）。
- 出どころ: 2026-10-01。Organizer（Worker の案を承認し、検収した）。

# 開発用の分岐は build 済みの target/debug/harness を起動する

- 症状（実測）: ハーネスのリポジトリ自身の hook と pre-commit が、ソースを直した後に古い実行ファイルを起動しない形が
  要る。2026-10-01 に試作の debug build で測った値（この crate）: 変更の無い cargo build は、cargo を直接起動して 165 ms、
  mise exec 経由で 470 ms。build の入力が実行ファイルより新しいかを find で見る確認は 1.6 ms。ソースを 1 つ変えた直後の
  1 回は、差分 build を含めて 1.1 秒。guard の deny は 11 ms、CLI の version は 5 ms。
- 決定: bootstrap の開発用の分岐は、cargo が build した target の下の debug の harness を起動する。hook のたびには
  build しない。CLI の呼び出し（git の pre-commit を含む）と hook の session-start-tools でだけ、build の入力
  （crates・src/agents_harness・Cargo.toml・Cargo.lock の通常のファイル。ディレクトリの時刻は数えない）が実行ファイルより
  新しいときに、mise exec 経由の cargo build を GIT_* を外して起動する。ほかの hook は、古くても今の実行ファイルを起動する。
  実行ファイルが無いときは、guard が build の案内（mise exec -- cargo build と cargo build）だけを通し、それ以外を止める。
  派生リポジトリが起動する側の分岐（mise が入れた固定バージョンの harness を起動する形）は、この分岐と別で、変えない。
- 理由と却下した案: 変更の無い cargo build でも 165 ms から 470 ms かかり、hook は 1 回の操作で何度も起こるので、
  hook のたびに build を挟む形は採らない。build は、入力が変わった可能性がいちばん高い、人が打つ CLI の呼び出しと
  セッションの頭に寄せた。実行ファイルが無いときに guard が止めるのは、build できない状態で hook が黙って通ると、
  止めるべき操作が通るため。却下した案: hook のたびに build を挟む形。commit 前の検査の頭でだけ build する形（CLI の
  呼び出しの形のほうが、手で打つ check にも効く）。
- 出どころ: 2026-10-01。Organizer（Worker の案の設計を承認した）。
- 追補: release の build を起動する案も採らない。build に別に 44 秒かかり、保つ build が 2 つになる。rust の lane は debug の build を使う。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - ハーネスのリポジトリの開発用の分岐（2026-10-01、このマシン。ほかの Worker が並んで走っている状態）。変更の
    無い cargo build（10 回の平均）は、rustup の cargo を直接起動して 165 ミリ秒、mise exec 経由で 470 ミリ秒、mise の shim で
    570 ミリ秒（試験用の crate の 23 ミリ秒と 192 ミリ秒より大きい）。古さの確認（find -newer。入力 237 ファイル）は 1.6 ミリ秒。ソースを 1 つ
    触った後の差分 build（mise exec）は .rs で 1.37 秒、src/agents_harness の .md で 1.25 秒。release の build は debug の後から
    44 秒（4.7MB。debug は 61MB）。試作の bootstrap 越しの時間（20 回の平均）は、guard の deny が 11 ミリ秒、CLI の version が
    5 ミリ秒（どちらも開発用の分岐の値で、`mise where` を通らない。派生の clone の値は 13〜20 ミリ秒）。触った直後の
    CLI の 1 回は差分 build を含めて 1.1 秒。cargo build は、入力の置き場に追跡していないファイルが増えたときも実行ファイルを
    作り直す（作り直した後の find は何も返さない）。

# 判定表と開発用の道具はユーザの mise の state に書かない

- 症状（実測）: 2026-10-01、ユーザの mise の state の trusted-configs に、判定表が一時ディレクトリで書いた信頼の記録が
  1,036 件残っていた（Organizer の実測。tracked-configs は 29,295 本。そのうち指す先の無いものは 28,665 本）。user
  namespace と mount namespace の中で mise の 4 つの置き場を overlay で覆って書き込みを経路ごとに数えた実測
  （mise 2026.8.10。直す前）では、check --harness 1 回で state に 8 件（trusted 4・tracked 4）が書かれ、書いていたのは
  rust-fmt と rust-clippy の工程が一時の workspace で mise exec -- cargo を起動する判定表だけだった。mise は、宣言が tools
  だけでも mise exec のたびに、その clone と HOME の信頼の記録 2 件と tracked の記録 1 件を書く。state の置き場を向ければ
  ユーザの state には書かない。data には書かない。
- 決定: 判定表と開発用の道具が一時ディレクトリで mise を起動するときは、子の環境の `MISE_STATE_DIR`・`MISE_CACHE_DIR`・
  `MISE_CONFIG_DIR` を一時ディレクトリへ向ける。`MISE_DATA_DIR` は向けず、入っている toolchain を読むだけにする。判定表は
  偽の HOME で回し、HOME の下の mise の既定の置き場に何も書かれないことを見る。向けない例（偽の HOME の state に記録が
  書かれる）と向ける例（0 件）の対を持つ。ほかの経路（閉じた mise の部品・harness-only・check-derived の閉じた環境・
  Rust の判定表の共通の部品）は、4 つの置き場と HOME を一時ディレクトリへ向けており、書き込みは 0 件だった。
  残っていた記録の掃除は、指す先が存在しないものだけを Organizer が消し、実在する clone の記録は残す。
- 理由と却下した案: mise の state はユーザのマシン全体に効き、Worker は触らない決まりなので、書かせない形で直す。
  MISE_DATA_DIR まで向けると、toolchain が見つからず取得に行くので向けない。偽の HOME は、向け忘れがあっても書き込みが
  偽の HOME の中で止まるための二重の備え。却下した案: 記録を全部消す形（ユーザの判断で、実在する clone の記録は残す）。
- 出どころ: 2026-10-01。ユーザ（掃除の範囲）と Organizer（直し方の承認）。

# Rust の道具の component は mise の宣言に持たせ、CI の step に足さない

- 症状（実測）: CI の run（2026-10-02 02:25 UTC）が、check --harness の rust-fmt の工程で
  `cargo-fmt is not installed for the toolchain '1.98.1-x86_64-unknown-linux-gnu'` で落ちた。手元のマシンの toolchain には
  rustfmt と clippy が在るので、手元では通っていた。mise 2026.8.10・rustup 1.29.1 で、scratch の rustup（既定の profile が
  minimal のマシンを模した）に今の宣言で rust を入れると、入る component は rustc・cargo・rust-std だけで、cargo fmt も
  cargo clippy も同じ文面で落ちた（2026-10-02 の実測）。
- 決定: `.config/mise/conf.d/rust-dev.toml` の rust の宣言に、profile を minimal にし、components に rustfmt と clippy を
  書く。工程が呼ぶ道具を、工程の起動する宣言そのものが持つ形にする（→
  [呼び先の道具も宣言したバージョンにする](../../src/agents_harness/docs/languages.md#linter-が呼ぶツールのバージョン)）。
  新しい宣言では、cargo build・rust-fmt の工程・rust-clippy の工程のコマンドが 0 で終わった。component の無い toolchain が
  既に入ったマシンでも、宣言を取り込んだ後の次の mise の install か exec が、足りない 2 つの component だけを取り、
  toolchain は入れ直さない（ネットワークが要る）。component が揃った toolchain では何も取らない。CI でも
  2026-10-04 の run で、rust-fmt の工程と rust-clippy の工程が通った。
- 理由と却下した案: 宣言が知識を持てば、新しいマシンでも同じ落ち方が残らない。profile も書くのは、入るものをマシンの
  rustup の設定に依らずにそろえるため（default との違いは rust-docs が無いことだけ）。却下した案: CI の step で
  rustup component add を打つ形（知識が CI にだけ載り、rustup の既定の profile が minimal の新しいマシンで同じ落ち方が
  残る）。mise install の強制の入れ直し（toolchain を消して入れ直すので、要らない）。
- 出どころ: 2026-10-02。Organizer（Worker の案を承認し、CI で確認した後に閉じた。確認の run はユーザの合図の後に 1 回だけ回した）。
- 追記（2026-12-29）: rustup の toolchain の設定ファイル（rust-toolchain の名前のファイル）を置いて、mise の外の rustup にも同じバージョンを
  選ばせる案は採らない。バージョンの写しが `.config/mise/conf.d/rust-dev.toml` の宣言と 2 か所になり、食い違うからである。
  `docs/development.md` の説明にあった却下した案を、2026-12-29 の文書の書き直しで移した。

# 判定表が置く実行ファイルは子プロセスに書かせる

- 症状（実測）: 判定表のプロセスの中で実行ファイルを書くと、書き込みのために開いた fd が、閉じるまでの間に別のスレッドが
  起動した子に受け継がれる。fd には close-on-exec が付いているが、閉じられるのはその子が exec したときなので、それまで
  子が書き込みの fd を持ち続け、その間にそのファイルを exec すると ETXTBSY（Text file busy、終了コード 126）になる。
  2026-10-04 の実測（Linux 6.6.87.2・WSL2、glibc 2.39、rustc 1.98.1、32 vCPU）。判定表の実行ファイルを 4 本並べて 40 回
  ずつ回すと、直す前は 640 回中 1 回落ちた。同じ形を小さなプログラムで模すと、74 MB を fs::copy で写す形は、子の exec を
  50 ms 遅らせた条件で 683 回中 680 回が 126 になった。小さな sh を fs::write で書く形は 9602 回中 36 回、cp の子で写す形は
  518 回中 0 回、sh の cat の子で書く形は 1979 回中 0 回だった。単体テストでは、直す前に 4 本 × 40 回で 160 回中 18 回
  落ちた（sleep の写しを exec する 13 回と書き直した sh の起動 3 回など。別に、置き直した lock が空いた inode を再び使って
  識別子が一致する不安定さが 2 回）。
- 決定: 判定表と単体テストが、あとで sh や bootstrap に exec させる実行ファイルを置くときは、書き込みを子プロセスに任せる
  （写すときは cp の子、書くときは sh の cat の子）。判定表のプロセスは、置く実行ファイルを書き込みのために開かない。
  判定表の側は `crates/agents-harness/tests/common/mod.rs` の `copy_exec` と `write_exec` を使い、単体テストの側は
  `crates/agents-harness/src/process/test_exec.rs` のテスト用のモジュール `test_exec` を使う。この決まりは `docs/development.md` の
  「commit 前のチェック」の節に 1 文で置く。直した後は、同じ繰り返しで ETXTBSY が 0 回（判定表 400 回、単体テスト 160 回）になった。
  inode の再利用による不安定さは、入れ替わった lock の例を、同時に在る別のファイルの識別子で作る形に直した。
- 理由と却下した案: 競合の正体は、書いたスレッドと別のスレッドの子が fd を受け継ぐことで、パスの共有ではない。却下した案:
  並行の度合いを下げて隠す形（競合は残る）。close-on-exec を確認する形（標準ライブラリは既に付けて開いており、別スレッドの
  fork から exec までのウィンドウを閉じない）。書いたスレッドで閉じる形（fd を持つのが別スレッドの子なので効かない）。126 のときに
  判定表ごと再起動する形（記録が 2 回分になり、権限の誤りなどほかの 126 と区別できない）。写した後に一度起動して待つ形
  （偽の mise が起動するたびに記録を書き、記録が空であることを見る判定表があるので起動できない）。build したバイナリへの
  symlink を写しの代わりにする形（起動した側の実体のパスが build したバイナリになり、別の置き場の実行ファイルとして扱う判定が
  成り立たない）。build したバイナリへのハードリンクは、下の追補で使うことにした。
- 出どころ: 2026-10-04。Worker（原因の特定と実測）。直し方は Organizer が決めた（子プロセスで書く形。単体テストの置き場も）。
- 追補（build した実行ファイルはハードリンクで置く）: 判定表が build した実行ファイルを置き場に置くときは、写さずにハードリンクを
  作る（common の `built::link_built`。`ClosedMise::install` が使う）。リンクを作れない置き場（別のファイルシステム）では、今までどおり
  `copy_exec` で写す。写す形は、バージョンと判定表の数だけ実行ファイルの中身を書き、coverage の build（約 50 MB）の `check --harness` 1 回で
  約 6 GB を書いていた（2026-12-27、WSL2、32 コア、8 スレッド、`ru_oublock`）。リンクを作る操作はファイルを書き込みのために開かないので、
  上の ETXTBSY の競合は起きない。置き場のファイルと build した実行ファイルは 1 つのファイル（inode）になる。ディレクトリの項目を
  変える操作（削除・改名・同じパスに別のファイルを置く）は build した実行ファイルに及ばないが、inode を変える操作（中身の書き込み・
  権限・所有者・時刻）は及ぶので、置き場のファイルには行わない。該当しうる所は次のとおり。権限を設定する `place_exec`
  （`copy_exec` と `write_exec`）は、先に消すので新しいファイルに設定する。`link_built` は権限を設定しない。時刻を設定していた
  `crates/agents-harness/tests/bootstrap.rs` の判定表は、設定をやめた（build の時刻が、古い時刻にした build の入力より新しい）。中身を同じファイルに書く操作
  （`strip` など）を置き場のファイルに行う判定表は無い。実物の mise が置き場のファイルを変えるかは、推測せず次の検査で見る。
- 追補（書き換えの検査）: この条件は、覚えておくのではなく検査する。プロセスで最初のリンクを作る前に、build した実行ファイルの
  inode・長さ・更新時刻・権限・所有者を控え、`Scratch` を捨てるたびに比べて、同じ inode で違っていればそのテストを落とす
  （common の `built`）。inode の変更時刻（ctime）は、リンクの作成と削除で変わるので比べない。inode が違うのは cargo が build し
  直した場合で、落とさない。却下した案: 中身のハッシュを毎回比べる形（テストごとに数十〜数百 MB を読む）。判定表を 1 つ
  足して比べる形（判定表の実行の順は決まっておらず、後から書いた判定表を見ない）。

# 同梱ファイルの変更は git の index も見て build を回し直す

- 症状（実測）: 同梱した英訳の対応表が書き直す前のバージョンのまま実行ファイルに残り、判定表が 1 回落ちた（2026-10-04）。
  build.rs は同梱するファイルを git の index（git ls-files）で決めるのに、cargo へ渡す回し直しの条件は置き場の
  ファイルとディレクトリの時刻だけだった。cargo 1.98.1・ext4 の WSL2 での再現は、locales の下に新しいファイルを作る →
  2 秒待つ → build → 2 秒待つ → git add → build の順で、実行ファイルの `__bundled` にそのファイルが出ない。間を空けずに
  踏むと出ることがあり、毎回は起きない。時刻の粒度や、cargo のディレクトリの扱い、translations が中身を変えずに書く
  ことは原因ではなかった。
- 決定: build.rs が、`git rev-parse --git-path index` の index ファイルを cargo の回し直しの条件に足す（git から一覧を
  作れたときだけ。worktree と GIT_INDEX_FILE に従う）。判定表に、build.rs の出力が index を名指すことを見る組を置く。
  bootstrap の開発用の分岐は時刻だけで build し直すかを決めるので、git add だけの直後に同梱の中身を読む下位コマンドを
  確認するときは、先に mise exec 経由で cargo build を打つ、と `docs/development.md` に 1 文書く。index を変えた後の
  最初の build は 1.3 秒ほど増える。check --harness の各工程は index を書かないので、工程の途中で build し直しは起きない。
- 理由と却下した案: build の入力の決め方（index）と回し直しの条件（時刻）がずれていたのが原因なので、条件を入力に
  合わせる。却下した案: bootstrap の開発用の分岐の判定にも index を足す形（commit のたびに次の CLI の起動で build し直し、
  commit 前の検査の hook の中でも build するので、文書の 1 文に留めた）。
- 出どころ: 2026-10-04。Worker（原因の切り分けと直し）。Organizer が検収し、bootstrap の判定は変えない判断を採った。

# 生成物を書き直したら時刻が build より前に戻らないよう進める

- 症状（実測）: template-ledger で台帳を書き直した後の build で build.rs が回り直らず、同梱の台帳が古いまま、判定表が
  落ちた（2026-10-04）。原因は開発に使う WSL2 のマシンの時計だった。systemd-timesyncd が 32 秒ごとに時刻を問い合わせ、
  ずれ（offset −2.06 秒）を一度に戻す。monotonic と比べると、−2.07・−2.11・−2.08・−2.14 秒の戻りが約 32.2 秒おきに起きた
  （kernel 6.6.87.2、clocksource は tsc）。同日 20:22 までの journal に、clock change の検出が 1871 件、時刻が戻った
  記録が 37 件あった。cargo 1.98.1 は、入力の時刻が build.rs を起動した時刻（OUT_DIR の隣の output の時刻）より新しい
  ときだけ build.rs を回し直す。bootstrap は、入力が実行ファイルより新しいときだけ build し直す。build.rs が起きた
  直後に時計が戻ると、その後に書いたファイルの時刻が build より前になり、どちらも書き直しを見落とす。時計の戻りの
  0.8 秒前に template-ledger を起動して再現した。
- 決定: template-ledger の台帳の書き込み（引数なしと取り込み）と、translations の対応表の書き込みの後に、書いた
  ファイルの時刻が build.rs の出力と実行ファイルの時刻の遅いほう以下なら、その 1 秒後へ進める。進められなかったときは
  理由を標準エラーに出すだけで、書いたことは取り消さない。判定表（`crates/agents-harness/src/data.rs` の単体テスト）は、
  時刻を進める形（出力以下・同じ時刻・実行ファイルのほうが新しい）と、動かさない形（既に両方より後・基準が無い）の
  対を持つ。時刻を進めた後の再確認では、台帳の時刻が build.rs の出力の 1 秒後に進み、次の build で同梱し直した。
  build.rs 以外の書き込みで同梱が古いときは、touch してから build し直す、と `docs/development.md` に書く。
- 理由と却下した案: cargo は build.rs を回すかどうかを、build.rs を回す前に時刻だけで決めるので、build.rs の回し直しの
  条件では直せない。書いた側が時刻を進めれば、時計の戻りに当たらない。却下した案: 「生成し直した後は build を確認する」
  の 1 文だけを足す形（原因が分かったので、直せる 2 つの書き込みは直した）。残る問題: Edit での書き込み・git add・
  bootstrap の find も時計の戻りに当たれば見落とされうる。時刻を進めたファイルは最大で約 3 秒先の時刻を持ち、その間の
  build で build.rs が 1 回か 2 回余分に回り直る（同梱の中身は変わらない）。根の原因のマシンの時計は、Organizer がユーザへ
  報告した。
- 出どころ: 2026-10-04。Worker（原因の特定と直し）。Organizer が検収し、translations の書き込みにも同じ処理を呼ぶ
  判断をした。

# check-derived は言語ごとに空の clone を組んで確認する

- 症状（実測）: 英訳した seed を空の clone に当てて文書の検査と doctor が通ることは判定表が見ていたが、en の clone の Node の
  単位（package.json を置いた後に当たる eslint・prettier・tsconfig・bunfig の seed と check の script）を bun で lint まで
  回す確認は check-derived にしかなく、check-derived は ja の clone でしか組まなかった（2026-10-04）。既定の言語が en に
  替わると、新しいリポジトリは en の clone で組まれる。
- 決定: check-derived に `--language <ja|en>` を足す。値は init と同じ読み方で、ja と en 以外は使い方の誤りで止める。
  init には毎回言語を明示して渡す。既定の ja も明示して渡すので、init の既定の言語が替わっても check-derived の既定は ja
  のまま変わらない。結果の行の頭に言語を出し、ja と en の 2 回の出力を区別する。工程の中身は変えない。
  bun とネットワークが要るので、check --harness には入れない。入れられる判定表は、`--language` の落ちる例（値なし・
  ja と en 以外）と落ちない例（ja・en・省略で ja）、同梱の README の seed が ja と en で step の表全体（id・cmd・lane・
  docs_only）まで同じであることを見る組（`readme_seeds_give_the_same_steps_in_each_language`）で、en の README の例が
  ja から外れたことを bun なしで見つける。手元の実測（2026-10-04、bun の cache と TMPDIR は scratch）では、en の clone は
  組む 0.6 秒・届けたファイルの検査 0.8 秒・打ち消しの検査 0.9 秒・bun install 0.6 秒・lint と整形の検査 1.5 秒・README の
  手順 5.2 秒で通った。cache が空の 1 回目（ja）の bun install は 2.3 秒。
- 理由と却下した案: 既定が en に替わった後の新しいリポジトリの 1 回目の検査を、替わる前に回しておく必要がある。却下した
  案: check-derived を check --harness の計画に入れる形（bun とネットワークが要り、commit 前に回せない）。
- 出どころ: 2026-10-04。Worker（案と実装）。Organizer が検収した。

# 判定表が起動した外部のプロセスは見張りの sh が片付ける

- 症状（実測）: restart の判定表が起動した専用の tmux サーバーと、その中の偽の claude（待ちのループの sh）が、判定表の
  終了後も残ることがあった。2026-10-05 12:20 JST の Organizer のマシンでは、2026-10-01 に起動した 1 組が 4 日間動き、
  置き場も残っていた。偽の claude は引数に claude を含むので、ps で見ると閉じていない Claude Code のセッションに見えた
  （ユーザの指摘）。片付けは `Server` の Drop だけにあり、外からの kill・打ち切り・abort など、Drop を通らずに終わる
  場合は片付かなかった。
- 決定: 片付けを、命綱のパイプの EOF で動く見張りの sh（プロセスグループを分けた子）に持たせる。見張りは、置き場のパスを
  argv に持つプロセスと専用の tmux サーバーを停止する。判定表 `leftovers_after_kill` が、落ちる例（Drop だけの形を SIGKILL で
  停止すると残る）と落ちない例（見張りを付けた形を pid とプロセスグループで停止して残らない）の対を持つ。restart の判定表を
  SIGKILL した 2 回の確認（模擬が起きた後）で、10 秒後に残るプロセスは 0 件だった。
- 理由と却下した案: Drop は判定表のプロセスが正常に巻き戻るときだけ動く。命綱の EOF は、プロセスがどう終わっても
  閉じるので、見張りが必ず動く。調べた範囲（Rust の全ての Drop と子の起動方法、TypeScript の検査の子の起動方法）で、
  専用のサーバーや長く動く模擬のエージェントを起動する判定表はほかに無かった。寿命に上限がある子（60 秒と 30 秒の待ち）
  を起動する判定表は、ps で Claude Code のセッションにも見えないので、同じ扱いにしない。残る点: 途中で終わると、
  プロセスは残らないが、置き場のディレクトリがファイルだけで /tmp に残る（2026-10-05 の Organizer のマシンで、
  agents-harness で始まる置き場が 17 個）。優先度の低い候補として記録するだけで、直していない。
- 出どころ: 2026-10-05。ユーザの指摘を受けた Organizer の調査と、Worker の直し。Organizer が検収した。

# stop と workers の判定表も、使い捨ての tmux サーバを見張りの sh で片付ける

- 症状（実測）: `harness stop` の判定表の、Worker の模擬が `Ctrl-C` を無視する場面が作った使い捨ての tmux サーバと模擬の `claude` が、試験の後も 1 時間以上残り、置き場のディレクトリも残った。残った模擬は `claude` の名前で動くので、実運用の `harness sessions` と watch が、セッションとして拾った。
- 原因: `crates/agents-harness/tests/stop.rs` の `Scene` は、片付けを `Drop`（`kill-server`）だけに持っていた。`Drop` は試験のプロセスが正常に巻き戻るときだけ動く。通る場合も、落ちる場合（panic の巻き戻し）も漏れない。漏れるのは、`Drop` を通らずに終わるとき（外からの kill・時間切れの打ち切り）。この場面が残すのは、サーバ 1 つと、`Ctrl-C` を無視する Worker の模擬 1 つ（Organizer の模擬は `harness stop` の `Ctrl-C` で去る）で、その模擬とペインのシェルがサーバを終わらせない。実測の再現: 試験の実行ファイルを `timeout -s KILL 8` で打ち切ると、サーバと模擬が 1 つずつ、置き場と一緒に残った。
- 決定: 決定の記録「判定表が起動した外部のプロセスは見張りの sh が片付ける」の見張り（今の置き場は `crates/agents-harness/src/test_watchdog.rs`）を、`crates/agents-harness/tests/stop.rs` と `crates/agents-harness/tests/workers.rs` の `Scene` にも付ける（サーバを起動する前に付ける。`Drop` が何をするかは、決定の記録「使い捨ての tmux サーバのペインに残ったプロセスは見張りの sh が終わらせる」のとおり）。同じ記録の「調べた範囲で、ほかに無かった」は、この 2 つを見落としていた。`crates/agents-harness/tests/start/web.rs` のサーバは `sleep 120` で寿命に上限があり、`claude` の名前の模擬を持たないので、同じ扱いにしない（記録の線引きのとおり）。
- 確認（2026-11-10）: 判定表 `leftovers_after_kill`（`crates/agents-harness/tests/stop.rs`）が、落ちる例（見張りを付けない形を SIGKILL で停止すると、3 秒後もサーバと居続ける模擬が残る）と落ちない例（付けた形は、サーバ・模擬・置き場が全部無くなる。待ちの上限は `EVENT_LIMIT`（`crates/agents-harness/src/test_wait.rs`）で、記録の時点の 10 秒は、負荷の高いマシンで掃除の `pkill` が終わる前に尽きた）の対を持つ。`cargo test --locked --test stop` と `--test workers` を回した後、`ps` で `agents-harness-stop-`・`agents-harness-workers-` を含むプロセスが 0、ディレクトリが 0。stubborn の場面を落とす変異（一時的）でも、同じく 0。
- 出どころ: 2026-11-10。Organizer が隔離した測定の中で `harness sessions` を打ったとき、試験の残りの模擬が一覧に出た。

# 依存の crate は debug build でも最適化する

- 症状（実測）: 統合テスト tests/doctor.rs（167 本）は 8.8 秒かかった。1 本ごとの時間は最大 2.05 秒、中央値 0.41 秒で、時間の
  大半を占める関数は無かった。CPU は user 172 秒・sys 59 秒で、32 コアで割った下限が約 7 秒なので、テストを並べ直しても
  減らない。原因は、点検（doctor）の起動 1 回（463 回＋`doctor -v` など。派生の clone で 0.1〜0.4 秒）が debug build の依存
  crate（regex・toml・serde_json など）の遅さに左右されることだった。2026-10-26（Linux 6.6.87.2・WSL2、32 vCPU、
  ほかのセッションが同時に回っていて load average は 5〜120）。
- 決定: ルートの Cargo.toml に `[profile.dev.package."*"]` の `opt-level = 2` を置く。依存の crate だけが対象で、このリポジトリ
  自身の crate・`[profile.release]`・debug-assertions・overflow-checks は変えない（`"*"` は workspace の member を含まない。
  profile は workspace のルートでしか効かない）。同じ build を使う全部のテストと rust-coverage の工程が速くなる。
  実測（同じ build で opt-level だけを替えた 5 回の `finished in`）: tests/doctor.rs は中央値 8.76 秒 → 4.83 秒（user
  167 秒 → 60 秒）。`cargo test --locked` 全部（3 回の中央値）は 82.4 秒 → 69.1 秒で、実行ファイルでは doctor.rs が
  8.86 秒 → 4.52 秒、hook_guard.rs が 4.15 秒 → 1.26 秒、doc_docs.rs が 4.17 秒 → 3.38 秒。`check --harness` の
  rust-coverage の工程は 2 回ずつ 107.6・164.6 秒 → 105.0・113.6 秒（負荷の揺れが大きく、差は読み切れない）。
- 理由と却下した案: 代償は依存の初回の build で、空の target での `cargo test --tests --no-run` が 27.2 秒（user 105 秒）→
  34.6 秒（user 189 秒）、target の大きさが 2604 MB → 2751 MB。変更後は依存を再 build しない限り払わない。Release の資産は
  `[profile.release]` で作るので、この節の追加は影響しない。却下した案: regex とその下の crate（regex-automata・regex-syntax・
  aho-corasick・memchr）だけに絞る形（doctor.rs は 7.9 秒で、全部の 4.8 秒に届かない。toml・serde_json なども効いている）。
  テストの側だけで減らす形（CPU が下限なので、並べ直しも数の削減も効かない）。
- 出どころ: 2026-10-26。Worker の測定。Organizer が方針を承認した。

# 実物のエージェントを測るときは HOME と CODEX_HOME と tmux のサーバを分ける

- 症状（実測）: 2026-11-06、watch の自動の再起動の測定（Claude Code 2.1.317・2.1.318、codex-cli 0.165.0・0.166.0、tmux 3.4、
  WSL2）で、使い捨ての tmux サーバの測定用の Claude が `/model sonnet` を打たれ、ユーザの `~/.claude/settings.json` の `model` を
  書き換えた（出力は「saved as your default for new sessions」）。同じ測定は、一時ディレクトリの信頼の記録を `~/.claude.json` と
  `~/.codex/config.toml` に 1 件ずつ、会話とセッションの記録を `~/.claude` と `~/.codex` に、短い prompt 1 回分の使用量を
  ユーザの Codex の 5 時間の枠に書いた。使い捨てのサーバに `AGENT_ROLE=worker` が入り、セッションが生きている間、
  マシン全体の一覧に worker の行として出た。書いたのは測定用の Claude 自身で、Worker のセッションから見えるのは tmux へ
  文字を送る操作だけなので、guard と許可の規則は判定できない。tmux のサーバを分けても、これらの置き場は共有のまま。
- 決定: 実物の Claude と Codex を測るときは、`env -i` で組んだ環境で、`HOME`・`CODEX_HOME`・`TMUX_TMPDIR` を作業用のディレクトリに
  替えて起動する。認証は、本物の応答が要らない測定では渡さず（下の「追補（認証を渡さない形）」）、要る測定では更新できない形で渡す。Claude は `~/.claude/.credentials.json` の access token だけを
  `CLAUDE_CODE_OAUTH_TOKEN` で渡す（refresh token は渡さず、隔離した `HOME` に認証のファイルを作らない）。Codex は `auth.json` の
  写しを作り、`tokens.refresh_token` を無効な値に替える。ペインの根はシェルにする。手順は
  [docs/host-measurement.md / 実物の Claude と Codex を測る](../host-measurement.md#実物の-claude-と-codex-を測る)
  に置き、下位コマンドにはしない。派生リポジトリには届けない。コードは変えていないので、判定表も足していない。
  測った条件（Claude Code 2.1.319・codex-cli 0.167.0・tmux 3.4・WSL2、2026-11-06）での結果は次のとおり。
  - 隔離した Claude（`claude --model haiku`）と Codex（`codex -m gpt-6-luna`）が応答した。Claude の起動の表示は
    `Claude API`。テーマ・注意書き・フォルダの信頼に答え、Claude の `/model sonnet` と Codex の `/model`（モデルと推論の
    水準）を実際に打った。書き込みは隔離した `settings.json` と `config.toml`（Codex は信頼の記録も）だけに入った。
  - ユーザの `settings.json`・`config.toml`・`auth.json` の sha256 が、前後で同じ。`~/.claude.json` の projects は 43 件のまま、
    測定のディレクトリの行は 0。`~/.claude/projects` の中身も 40 件のまま。`~/.codex/sessions` のファイルは 363 本のまま。
    `history.jsonl` に測定のパスの行が無い。`~/.claude.json` の sha256 は、動いている他のセッションが書き続けるので比べられない
    （測定の途中に、測定と関係なく変わった）。
  - 測定の後も、ユーザの Claude と Codex のログインが有効。`~/.claude/.credentials.json` の sha256 と更新時刻は測定の前後で
    同じで、`claude auth status` は `loggedIn: true`、`codex login status` は `Logged in using ChatGPT`。
  - `harness sessions` と `harness watch --once --json` を、隔離した `HOME`・`CODEX_HOME`・`TMUX_TMPDIR` で打つと、Claude と Codex の
    行がペイン・モデル・バージョン・状態つきで出る。コードは変えていない。ペインの根が Claude 自身だと、ペインの列は `-` になる
    （自分のペインで再起動できない形の規則。後で、ペインの列は出し、再起動の対象にしない形に変えた。→ [docs/decisions/message.md / ペインのコマンドとして起動したセッションもペインを持ち、再起動の対象にはしない](./message.md#ペインのコマンドとして起動したセッションもペインを持ち再起動の対象にはしない)）。ユーザの環境で打つと、隔離したセッションの行が出る（Codex は、モデルまで読める。
    Claude は記録が無く、ペインも役割も `-`。後で、`HOME` の違う行は一覧から除く形に変えた。→ [docs/decisions/events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。ListAgents には出なかった。`watch --once` の Claude の quota は
    `cannot read credentials` になる（認証のファイルを作らないため）。Codex の quota は、隔離した `auth.json` で読めた。
  - Codex の隔離した `CODEX_HOME` に、常駐の daemon（`codex app-server --managed-daemon`）と自分の写しの実行ファイル（約 516 MB）が
    できる。tmux のサーバを終えても daemon は残る。`CODEX_HOME` が `/tmp` の下だと、`codex exec` は
    `Refusing to create helper binaries under temporary dir "/tmp"` の警告を出して進む。
  - 隔離で隠れるもの。ユーザの `settings.json` の値（モデル・hook・plugin・MCP・許可の規則）に依るふるまい。初回の確認
    （テーマ・信頼）と auto mode の案内が出る。Codex の信頼の確認は、git の clone でだけ出た。
- 追補（認証を渡さない形）: 本物のモデルの応答が要らない測定は、認証を渡さず、`ANTHROPIC_BASE_URL` を手元の代わりの API に向ける。
  手順ではこちらを先に書く。access token を読んで渡す段は、Worker のセッションで auto mode の確認に 2 回止められた（2026-12-24）。
  認証を渡さない形は、認証を読まないので確認の対象にならない。許可の規則や設定は足さない。代わりの API は、手順の文書に貼った
  短い script にする。
  - doctor の `H` の項目が代わりの API を却下した決定（[docs/decisions/doctor.md / doctor のホストを動かす項目は --with-ai を付けたときだけ回す](./doctor.md#doctor-のホストを動かす項目は---with-ai-を付けたときだけ回す)）は、そのまま効く。あちらは、ユーザの認証で動くホストとモデルが設定を守るかを確認する点検で、
    ユーザの clone で回る。こちらは、CLI・hook・メッセージ・ペインのふるまいを開発者が測る手順で、認証を使わないことが目的。
    あちらが挙げた 2 つの理由は、ここでは当たらない。OAuth の認証との関係は、認証を渡さないので関わらない。SSE の応答の実装は、
    手順の文書の script で足りた。
  - 却下した案: リポジトリに置く道具や下位コマンド（使うのは開発の測定だけで、script は 1 画面に収まり、道具にすると判定表と
    配る対象から外す扱いが要る）。auto mode の確認を通す許可の規則（token を読むコマンドが、どのセッションでも通るようになる）。
  - 代わりの API で測れないもの。モデルの応答の中身に依るふるまい、quota、認証に依る表示。Codex はこの形で測っていない。
  - 測った条件（2026-12-24、Claude Code 2.1.358、tmux 3.4、WSL2）: 空の `HOME` から手順を上から打ち、準備・起動・読み取り・片付けを
    別々の Bash の呼び出しに分けた。隔離した Claude は `stand-in reply` を返し、`harness sessions` にペインつきで載った。隔離した
    `HOME` と `CODEX_HOME` に認証のファイルは無く、Claude のプロセスの環境に `CLAUDE_CODE_OAUTH_TOKEN` と `ANTHROPIC_API_KEY` は
    無かった。ユーザの `settings.json` と `config.toml` の hash は前後で同じで、`~/.claude.json` に測定用のパスは 0 件。プロセスが
    開くファイルは追跡していない（`strace` が無い）。
  - 出どころ: 2026-12-24。Worker の提案と測定、Organizer の依頼。
- 追補（`TMPDIR`）: 上の決定は `TMPDIR` を替えていなかった。`harness message` の送り箱は `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/` で、
  隔離した Codex が sandbox の中から打った報告の件が、実運用のセッションと同じ `/tmp/agents-harness-<uid>/outbox/` の下にできた
  （測った Worker が、自分の会話のディレクトリだけを後で消した）。置き場の消し方を間違えると、実運用のまだ届けていない件を消す
  おそれがある。`TMPDIR` を `$ISO/tmp`（絶対パス）に替える。ハーネスが環境変数から決める置き場を全部調べた結果は次のとおり。
  - `HOME`: 替える（決定のとおり）。`XDG_STATE_HOME`（メッセージの置き場・担当の記録・watch の記録）と `XDG_CACHE_HOME`（Node の検査器の
    書き出し先）は、`env -i` で落ちると `$HOME/.local/state`・`$HOME/.cache` に戻り、どちらも隔離した `HOME` の下になる。渡さない。
  - `TMPDIR`: 送り箱が読む。落ちると `/tmp` に戻り、実運用の置き場に入る。替える。ほかに `env::temp_dir()` を使う所（一時ディレクトリを
    作る道具）も同じ置き場に入る。
  - `TMUX_TMPDIR`・`CODEX_HOME`: 替える（決定のとおり）。
  - `XDG_RUNTIME_DIR`: `harness` の session-start の hook が、他のセッションの数を `$XDG_RUNTIME_DIR/cc-socks/*.sock` に接続して数える。
    この決定の時点では、変数が無いと `/run/user/<uid>/cc-socks` を読み、隔離した環境でも実運用のセッションの socket に接続して数えていた
    （読むだけで、書かない）。今の数え方は
    [hooks.md / XDG_RUNTIME_DIR が無いときのセッションの数は、Claude の記録のソケットに接続して数える](./hooks.md#xdg_runtime_dir-が無いときのセッションの数はclaude-の記録のソケットに接続して数える)。
    替える（下の「追補（`XDG_RUNTIME_DIR`）」）。
  - `CARGO_HOME`・`NODE_PATH`・`LLVM_*`: 開発の道具が読む変数で、隔離した測定では使わない。`GITHUB_TOKEN`: 渡さない（隔離した環境から
    GitHub へ書かない）。`PATH`・`TERM`: 渡す。
  測った条件（2026-11-11、dev ビルド、tmux は使わず、環境を `env -i` で組み、`CODEX_THREAD_ID` と `CLAUDE_CODE_SESSION_ID` を与えて sandbox の中の
  `harness message send` を再現）: `TMPDIR` を渡さない形では、件が `/tmp/agents-harness-<uid>/outbox/` の下にでき、`TMPDIR=$ISO/tmp` を渡す形では
  `$ISO/tmp/agents-harness-<uid>/outbox/` の下にでき、実運用の送り箱の一覧は増えなかった。
  実物の Codex の sandbox が `$ISO/tmp` に書けるか（sandbox の書ける範囲の外になると、送り箱に書けず報告が止まる）は、Codex の本体の
  sandbox のコマンドで測った（2026-11-11、codex-cli 0.167.1、Linux。`$ISO/work` で `codex sandbox -c 'sandbox_mode="workspace-write"' -- <コマンド>`。
  モデルのセッションは起動せず、認証の写しは作っていない。`/tmp` は sandbox が既定で書けるので、`$ISO` は `/tmp` の外に置いた）。
  `TMPDIR=$ISO/tmp` を渡すと、sandbox の中から `$TMPDIR` に書け、`CODEX_THREAD_ID` を与えた `harness message send` の件が
  `$ISO/tmp/agents-harness-<uid>/outbox/` の下にでき、実運用の送り箱の一覧は増えなかった。`TMPDIR` を渡さないと、同じディレクトリへの
  書き込みは `Read-only file system` で断られた。sandbox は、`TMPDIR` の変数が指すディレクトリを書ける範囲に入れる。`TMPDIR` を渡した形でも、
  `$HOME`（作業するディレクトリと `TMPDIR` の外）への書き込みは断られた。
- 追補（`XDG_RUNTIME_DIR`）: 上の追補（`TMPDIR`）の時点では、隔離した Claude がソケットを作る場所を測っておらず、替えていなかった。
  隔離した環境の `hook session-start` は、ユーザのセッションを 5 個と数えた（下の「変数を渡さないとき」）。`XDG_RUNTIME_DIR` を `$SOCK/run`（モード 700）に
  替える。手順では、片付けで、隔離したソケットがこのディレクトリにあり、同じ名前がユーザのディレクトリに無いことを確認する。
  測った条件は 2027-01-03、Claude Code 2.1.358、tmux 3.4、WSL2、認証を渡さない形で、隔離した Claude を 2 つ起動した。代わりの API に
  `ListAgents` の `tool_use` を返させて一覧を読んだ（`SendMessage` は実行していない）。
  - 変数を渡さないとき: Claude のソケットは `$TMPDIR/cc-socks/<pid>.sock` にできた（`sessions/<pid>.json` の `messagingSocketPath` と
    `ss -xlp`）。この時点の `hook session-start` が読むディレクトリとは別で、ユーザのセッションを数え、隔離したセッションは数えなかった。
  - `$SOCK/run` を渡したとき: Claude のソケットは `$SOCK/run/cc-socks/` にできた。`hook session-start` は「このセッションを含めて 2 個」と出した。
  - どちらでも、隔離した Claude の `ListAgents` には隔離したもう 1 つのセッションだけが出て、ユーザのセッションの `ListAgents` に隔離した
    セッションは出ず、`/run/user/<uid>/cc-socks` のファイルの名前・inode・更新時刻は前後で同じだった。
  - `harness sessions` と `harness watch` は `HOME` の下の記録と tmux を読み、`harness message` は同じ一覧から宛先を解決する。
    ソケットのディレクトリを読むのは `hook session-start` だけである（コードを読んで確認した）。
  - Codex: 手順では認証を渡す方式でだけ起動するので、応答する Codex のソケットは測っていない。同じ日に codex-cli 0.180.0 を認証なしで
    起動し、サインインの選択の画面の時点では、隔離した `HOME` と `CODEX_HOME` にソケットは無く、`ss -xlp` にも Codex の行が無かった。
  - 同じ環境で、隔離した 1 つ目のセッションから 2 つ目への `harness message send` は、2 つ目のペインに通知の行が入力された。
  - 測っていないもの: token を渡す方式の `ListAgents`。ユーザのアカウントの token なので、ソケットでない経路のセッション（クラウドと
    Remote Control）が出るかは分からない。
  - 却下した案: `$ISO` の下のディレクトリを渡す案（ソケットのパスの長さの上限）。
- 追補（手順の文書から移した点）:
  - tmux の socket のパスが 107 バイトを超えると接続できない（`File name too long`）。このため socket は、`TMPDIR` とは別の短いディレクトリ
    （`/tmp` の下）に置く。
  - claude が scratchpad の下の `CLAUDE.md` を読み込まないとき、`--debug-file` のログに `not loading … scratchpad` と出る
    （Claude Code 2.1.358、2026-12-26）。
  - 隔離した `HOME` の `~/.claude.json` に、`hasCompletedOnboarding`・`theme`・フォルダの `hasTrustDialogAccepted` の 3 つの欄を書いておくと、
    初回の確認は出ない（Claude Code 2.1.358、2026-12-24）。
  - Codex の `auth.json` の写しの `refresh_token` に無効な値を入れた形では、Codex が応答し、token の更新は起きなかった。
- 理由と却下した案: `HOME` を替えると、`~/.claude` と `~/.claude.json` が同時に隔離の中に入り、`harness sessions` と
  watch の読み手（`CLAUDE_CONFIG_DIR` が無ければ `$HOME/.claude` を、`CODEX_HOME` が無ければ `$HOME/.codex` を読む）がコードの変更なしで隔離の中を読む。access token だけを渡す形は、
  更新が起きないので、もとの refresh token を動かさない。代償は、access token の有効期間（測定の時点で約 105 分）を超えると
  Claude が応答しなくなること。切れた後のふるまいは測っていない。却下した案。
  - tmux のサーバだけを分ける案（症状のとおり、設定の置き場は共有のまま）。
  - `.credentials.json` の写しを置く案（写しの側で token が更新されると、もとの refresh token が使えなくなる可能性がある）。
  - Codex の `auth.json` を symlink にする案（測定で応答はしたが、更新がファイルを置き換える書き方なら、もとのファイルが
    古い token のまま残る。書き方は測っていない）。
  - Codex の `refresh_token` の欄を消す案（401 `Missing bearer` になった）と、`CODEX_ACCESS_TOKEN` に access token を渡す案
    （同じく 401）。
  - `CLAUDE_CONFIG_DIR` だけを替える案。Claude Code 2.1.337（Linux、2026-12-05）では、変数を与えると `sessions/<pid>.json`・`projects/`・`settings.json`・
    ホスト自身の設定のファイル（`~/.claude.json` に当たるもの）・`.credentials.json` がそのディレクトリに移り、`~/.claude` と `~/.claude.json` に当たるものは `$HOME` の下に作られず、`harness sessions` なども同じ場所を読む（今は読み手がこの変数に従う）。
    それでも、同じ測定で `$HOME` の下に `.cache/claude`・`.config`・`.local` が書かれ、Codex には別に `CODEX_HOME` を替える必要がある。`HOME` を替えれば全部が隔離に入るので、`HOME` を替える形のまま。
  - 下位コマンド（`harness isolate` のようなもの）にする案。届ける許可の規則は下位コマンドごとに名前を書くので、足すと許可の
    規則も変えることになり、今回の決定の範囲を超える。使う場面もハーネスの開発の測定だけで、手順の文書で足りる。
- 出どころ: 2026-11-06。ユーザ（隔離で測ること）と Worker（手段の選択と測定）。

# ホストの画面を読む所は、実物の画面の標本を使う単体テストで守り、ホストを起動して画面を読む点検は作らない

- 症状（実測）: 2026-11-27 の main で、画面を読む・キーを送る所は 6 つ（フォルダの信頼の確認の見出し・入力欄に文字が在るかの判定・`/model` と `/effort` の画面と動かすキー・
  通知の行を打った後の入力欄の確認・`/clear` の後の会話の id の待ち・`Escape` と `Ctrl-C` で終えるキー）。実物の標本と測ったバージョンを持つ単体テストが在るのは、信頼の確認と入力欄の判定だけだった。
  標本はテストごとに、テストの中に書いてあり、どのバージョンで採ったかは書いたテストと書かないテストが混ざり、一覧で見られなかった。画面が変わったときに表に出る症状は
  「Worker が止まったまま」「通知が届かない」で、原因がホストの画面の変化だと分かるまでに人の調査が要る。標本を採り直して全部のホストを測った 2026-11-27 の実測
  （Claude Code 2.1.332・codex-cli 0.171.0・tmux 3.4）では、既存の読みは、新しい標本のどれでも落ちなかった。`/model` の選択画面は題の下の文が変わり、`/effort` の目盛りは費用の行と `Ultracode` の行を持ち、
  Codex の起動の表示は更新の知らせの枠を上に持った。
- 決定: 実物の画面の標本を `crates/agents-harness/tests/host_screens/<ホスト>/<バージョン>/<名前>.txt` の 1 か所に置き、先頭の欄にホストのバージョン・採った日・採った条件を書く。単体テストは、標本を
  `host_screens::screen` で読む。実物の画面から採れた標本は全部ここへ移し、判定表のために手で作った画面だけがテストの中に残る。`/model` と `/effort` を動かす `drive` は、画面を読む・キーを送る・待つを
  外から渡す形（`crates/agents-harness/src/stop/end.rs` の `Io` と同じ形）にし、標本の画面を順に返す台本のペインに対して、送るキーの順を確かめる。ホストを起動して画面を読む点検は作らない。採り直す手順は
  `docs/host-measurement.md` の「ホストの画面のサンプルを取り直す」に書く。
- 理由と却下した案: 標本が 1 か所に在れば、ホストが新しくなったとき、一覧でバージョンの古い標本が分かり、読む所のテストを見つけられる。標本の置き場を、テストの中のままにする案（テストごとに
  バージョンの書き方がばらつき、一覧で見えず、採り直しの対象が分からない）と、標本を Rust の定数にまとめる案（`\u{1b}` と NBSP を読みにくい文字列に直し、採った画面との差が見えない）は却下した。
  ホストを起動して画面を読む点検（doctor の H 群の項目か `--with-ai` を付けたときだけ回す形。隔離した環境で起動し、信頼の確認と入力欄を読むだけで、モデルを呼ばない）は、検討して見送った。
  既存の H 群は `-p` の非対話の起動で、対話の画面を tmux で読む項目は無い。作るには、隔離した環境と認証の渡し方・待ちと打ち切り・doctor の文書と文面の訳・点検の決定の記録が要り、
  この変更と同じほどの大きさになる。標本と採り直す手順が、どの機能が壊れるかを示すので、先に標本を置き、点検は、標本の採り直しが追いつかなくなったときに別に検討する。
  `drive` の変更を、実物の tmux と台本の画面を出す `sh` のスクリプトで試す案は、選択画面が、キーに応じて描き直す小さい画面の仕組みを自分で持つことになり、試す対象より壊れやすいので却下した。
- 出どころ: 2026-11-27。ユーザ（「簡単なテストを追加」）。案は Worker、判断は Organizer。

# 使い捨ての tmux サーバのペインに残ったプロセスは見張りの sh が終わらせる

- 症状（実測）: `harness tasks` の判定表の偽の `claude` が、試験の 1 時間 50 分後も 1 コアを使って動き続けていた。親は init で、tmux サーバと置き場は無くなっていた。SIGHUP は blocked と caught で、端末が閉じたときの SIGHUP のハンドラから bash（5.2.21）が戻っていなかった。bash がそこで回る理由は分かっていない。3 つの clone が同時に全部の試験を回した中で 1 回見た（2026-12-27、Linux 6.6.87.2・WSL2）。SIGTERM 1 回で終わった。試験は通るので、この残りはどこにも出ない。
- 決定: 使い捨てのサーバの片付けは、見張りの sh（`crates/agents-harness/src/test_watchdog.rs`）の 1 か所に置く。統合テストは `crates/agents-harness/tests/common/watchdog.rs` がこのファイルを読み、実物の tmux サーバと終わらない模擬を使う crate の単体テスト（`crates/agents-harness/src/watch/cli/session_actions.rs`）も同じものを使う。`Drop` は命綱を閉じて、見張りが終わるまで待つ。見張りは、`kill-server` の前にペインの pid（ペインのセッションの番号）を取り、途中で閉じるペインは、ヘルパーが `note_panes` で先に記録した番号を使う（ペインを開いた後と、ペインを閉じる操作の前）。`kill-server` の後、そのセッションのプロセスのうち環境変数 `TMUX` がこの置き場のソケットを指すものが終わるのを待ち、残れば SIGTERM、それでも残れば SIGKILL を送る。自分で終わる模擬には信号を送らず、待つのは終わるまでの間だけである。
- 理由と却下した案: `kill-server` は端末を閉じるだけで、SIGHUP で終わらないプロセスは残る。Rust の `Drop` に片付けを置く案は、打ち切られた試験で動かず、見張りにも同じ手順の写しが要る。単体テストに別の片付けを書く案は、同じ手順の写しになる。`sleep` の長さに上限がある模擬だけを使うサーバ（`crates/agents-harness/src/process/tmux.rs` の単体テストと `crates/agents-harness/tests/start/web.rs`）は、残っても自分で終わるので変えない。argv の置き場のパスで選ぶ案は、`exec -a claude sleep` の形の模擬が置き場を argv に持たないので届かない。プロセスグループで選ぶ案は、対話の shell がジョブを別のグループにするので届かない。環境変数だけで全部のプロセスから選ぶ案は、試験が記録していないプロセスを相手にするので採らない。セッションの番号だけで選ぶ案は、空になったセッションの番号が別のプロセスに与えられることがあるので、`TMUX` の照合を足した。残る点: 1 回の `harness` の呼び出しの中で開いて閉じるペインと、`restart` が 2 回作り直したペインの 1 回目の番号は、記録できない。`restart` の判定表の模擬は置き場を argv に持つので、見張りの `pkill` が終わらせる。
- 確認（2026-12-27）: 単体テストのサーバは、`Drop` を `kill-server` だけに戻すと、SIGHUP で終わらない模擬が残って落ちる。判定表 `crates/agents-harness/tests/pane_leftovers.rs` が、`kill-server` だけでは残る模擬が見張りを通すと無くなることと、別のサーバの模擬は残ることの対を持つ。信号を送らない形・`TMUX` の照合を外した形・記録した番号を読まない形に一時的に変えると、それぞれ落ちる。偽のエージェントの場の片付け 1 回の時間は、中央値が 4ms から 15ms になった（177 回、load average が 27〜147 のマシン）。
- 出どころ: 2026-12-27。Organizer が別の Issue の受け入れの間にプロセスの一覧で見つけた。直しは Worker。
