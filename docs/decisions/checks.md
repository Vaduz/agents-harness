# checks — check --harness・commit 前の検査・git の hook の決定

commit 前に回す検査の runner と、ハーネス自身の検査（`check --harness`）の工程、その工程を起動する環境・標準入力・出力の読み方に関する
決定を残す。工程の一覧は `crates/agents-harness/src/checks/harness.rs` の表が正本で、考え方の本文は
`src/agents_harness/docs/checks.md` にある。ここには、なぜそう決めたかだけを書く。

# harness-only は、入れて init しただけの clone で check と doctor が通ることを commit 前の検査で見る

- 症状（実測）: 写しの形の「ハーネスの持ち物だけの clone」で check と doctor が通ることを見る工程 harness-only は、ハーネスが
  package の形になってから組めず、延期の一覧に入れたまま回していなかった（CI からも外していた）。2026-09-27、Organizer が
  手で「wheel を作る → 使い捨ての環境に入れる → 空の git の clone を init して commit → doctor」を回すと、fail は seed の無い 3 項目
  だけで、この手順を自動で回す下位コマンドは無かった。
- 決定: harness-only を、自分の clone から作った配布物を一時ディレクトリの空の git の clone に入れ、その clone で init して届けたものを
  commit し、clone の入口の check hook と doctor を回す形に組み直す。check が 0・doctor の fail が 0・clone を汚さない、のすべてを
  満たせば通る。ネットワークは使わず、tag を解く部分は自分の clone の HEAD を直接渡す形にする。ハーネスのリポジトリでだけ回し、
  `check --harness` の計画に戻して commit 前にも回す。check hook は、写しの形の `HARNESS_VERSION` に加えてバージョンの固定ファイルが
  在る clone でも、派生リポジトリと見分けて pre-commit を選ぶ。写しの形の clone を組む処理は全部消す。
- 理由と却下した案: 写しの形の clone を組む工程は、package の形では役目を終える。置き換えないと、「入れて init しただけの clone」で
  検査が通るという保証が commit 前から消える。hook の見分けを足さないと、package の形の派生の clone の pre-commit が、その clone に無い
  判定表を回して毎回落ちる（手で確認した）。却下した案: 写しの形の `harness-only` を段階 3 の移行が終わるまで残す形（この工程は
  package の形では意味を持たない）。commit 前には回さず CI と手でだけ回す形（実測は、配布物の作成と環境の作成 0.3 秒・init 0.5 秒・check hook 0.1 秒・doctor 1.1 秒で、commit 前に置ける重さだった。
  2026-09-27、uv 0.12.15）。
- 出どころ: 2026-09-27。Organizer（Worker の案 5 点を了承した）。残った穴は、届けるファイルの一覧から githooks・役割文・
  文書・skill を外しても、init した clone の check と doctor が落ちないこと。doctor が同じ一覧で食い違いを見るためで、この穴は
  機能の登録簿の gaps に書いた。

# check --harness は派生の clone では回さず終了コード 2 で止める

- 症状（実測）: 2026-09-27、v0.2.0 で init した別のリポジトリの写しで、入口から `check --harness` を起動すると、ハーネスの
  リポジトリの計画（30 工程）をそのまま組み、clone に無い判定表を回して終了コード 1 で落ちた。開発用の下位コマンドには「ハーネスの
  リポジトリでだけ回す」と 1 行出して止まる見分けがあり、`check --harness` には無かった。
- 決定: 派生の clone で `check --harness` が起動されたら、「ハーネスのリポジトリでだけ回す。この clone の検査は入口の check で回す」と
  1 行を標準エラーに出し、終了コード 2 で止める。派生の clone の見分けは hook モードと同じで、写しの形の `HARNESS_VERSION` かバージョンの
  固定ファイルが在り、配布名がハーネスでない clone とする。
- 理由と却下した案: `--harness` はハーネス自身の検査のフラグで、派生の clone では意味を持たない。終了コードと言い方は開発用の下位
  コマンドに合わせた。却下した案: 派生の clone で意味のある工程だけに絞る形（`--harness` の意味が clone によって変わる）。
- 出どころ: 2026-09-27。Organizer（直す形は Issue で決め、Worker が派生の見分けに写しの形の `HARNESS_VERSION` も含めた。
  hook モードが既に使っていた見分けを 1 つにまとめたため）。

# 派生の steps には git が hook に渡した環境をそのまま渡す

- 症状（実測）: 2026-09-27、別のリポジトリの写しで、派生の `[git.pre_commit]` steps が staged を読むと 0 件になった。runner は
  steps に渡す環境から GIT_* を全部落としていたが、guard が求める `git commit -- <パス>` の形では、git が一時 index
  （GIT_INDEX_FILE）を使うため、step の `git diff --cached` が本物の index を見てしまう。git 2.43.0 で `git commit -- <パス>` の
  pre-commit に渡る GIT_* は 7 つで、GIT_DIR と GIT_WORK_TREE は渡らない。
- 決定: ハーネス自身の工程には、今までどおり GIT_* を全部落とした環境を渡す。派生の steps には、git が hook に渡した環境を
  そのまま渡す。工程ごとに出どころを見て環境を選ぶ。`[git.pre_commit]` の説明に、step に届く環境を 1 文書く。
- 理由と却下した案: GIT_* を落とすのは、ハーネス自身の検査器が親の git の状態に影響されないためで、派生の step には当てはまらず、
  step は staged を読む必要がある。却下した案: 派生の step にだけ別の名前の変数で一時 index の場所を渡す形（step は git を
  そのまま呼んで staged を読むので、git の標準の環境変数のままが要る）。
- 出どころ: 2026-09-27。Organizer（形を承認し、検収した）。別のリポジトリが自前の pre-commit 検査をハーネスの steps に
  移すときに必要になった。

# 配線の JSON が読めない状態は commit 前に止める

- 症状（実測）: 2026-09-28、別のリポジトリの設定ファイル（`.claude/settings.json`）が、直前の行のカンマ抜けで JSON として
  読めない状態で commit された。読めない間、Claude Code はプロジェクトの設定（guard の hook の配線・permissions・自動記憶の
  設定）を読めず、guard が効かなかった（`git add -A` が通ることをその clone で確認し、直した後は止まった）。commit 前に気づける
  場所が無かった。sync は読めない JSON に混ぜずに止まり、doctor は fail にするが、doctor は commit 前には走らず、`lint` は
  .json を見ず、派生の steps は空にできる。Codex は読めない hooks の配線を、hook を 0 本として読み、警告を 1 行出すだけだった
  （codex-cli 0.157.1・Linux（WSL2）、2026-09-28、モデルを呼ばない hooks/list で測った。対話の Codex で guard が起きないことは
  測っていない）。
- 決定: commit 前の runner に、runner 自身が回す固定の工程 `wiring-json` を 1 つ置く。commit に入る中身（index）の配線ファイルが、
  JSON として読め、最上位がオブジェクトであることを見る。対象は、届けるファイルの一覧（`src/agents_harness/harness-delivery.toml`）の
  うち `src/agents_harness/wiring` を出どころに持つ項目から導く（コードに一覧を書き写さない）。steps が空でも、文書だけの変更で
  工程が絞られるときも回る。`enabled = false` の clone では回さない。読めないときは、ファイル・行・列と、読めない間に効かなく
  なるものを出す。
- 理由と却下した案: runner に置けば、追跡する hook・provider の hook・手で打つ check のどこから起きても回る。index を見るので、
  `git commit -- <パス>` の一時 index でも、これから commit する中身を見て、壊れたバージョンが作業ツリーにだけ在るときは別のパスの commit を
  止めない。却下した案: `lint` が .json を読む形（lint は `--harness` の工程でだけ回り、派生の commit 前には回らない）。hook の shell に
  書く形（provider の hook と手で打つ check に届かない）。
- 起きたことの詳細: 輸出元のリポジトリで、ユーザが permissions.allow に行を足した commit（11fc474）が、直前の行の末尾の
  カンマ抜けで JSON として読めなくなった。直した commit は 28f7d73（輸出元のリポジトリの Organizer の実測、2026-09-28。
  輸出元のリポジトリの ADR 0002）。sync と点検の C11 はどちらも commit の前には走らない。
- 実測の条件（codex-cli 0.157.1・Linux（WSL2）、2026-09-28）: モデルを呼ばない app-server の hooks/list で、プロジェクトとして
  信頼した仮の clone を測った（hook の信頼は与えていない）。`.agents/hooks.json` をカンマ抜けにすると（Codex は
  `.codex/hooks.json` の symlink 越しに読む）、hook が 0 本になり、warnings に配線を解析できなかった旨がファイル・行・列つきで
  1 行出た（errors は空）。同じ形の読める配線では、PreToolUse の hook が 1 本出た。
- 却下した案の追加の理由: lint は拡張子から外の道具を決め、道具が無ければ黙って通すので、この決まりとも合わない。hook の
  shell に書く形は、判定が 2 か所に分かれる。
- 出どころ: 2026-09-28。Organizer（工程の置き場と、`enabled = false` では回さないことを承認した。Worker が実装した）。残った
  課題は、steps が空の clone の点検の案内文が「何も回らない」と出して、配線の工程だけは回る実際とずれること。

# 工程と判定表は標準入力を閉じて起動する

- 症状（実測）: 2026-09-30、`check --harness` の bootstrap の判定表の 1 組が、30 秒の時間切れで落ちることがあった。2 回、commit の
  pre-commit が通った直後に手で回した 1 回目だけで起きた。原因は、その組だけが bootstrap を標準入力を指定せずに起動し、子が
  判定表の標準入力を受け継いだことだった。偽のエージェント実行ファイルが標準入力を cat で読むため、起動した側の標準入力が
  閉じない pipe だと EOF を待ち続ける。標準入力が閉じない pipe（`sleep 45` の pipe）から回すと、43 秒後に同じ時間切れで落ちた。
  標準入力を閉じて回すと 1 秒で通る。pre-commit の順序や、直前の検査が残すもの・mise の錠・偽の mise が効かない経路は
  関係なかった。
- 決定: 判定表が bootstrap を起動する箇所は、どれも標準入力を閉じる共通の呼び出しを通す。さらに、runner が工程（固定の工程・設定の
  steps・ハーネス自身の工程）を起動するとき、標準入力を捨てる先（DEVNULL）にする。git の pre-commit は hook に標準入力を渡さない
  ので、check hook も同じ扱いにする。
- 理由と却下した案: 判定表の側を直すだけでは、工程の側の書き漏らしが再び起きたときに同じ形で止まる。runner で閉じれば、書き漏らしに
  依らずに防げる。却下した案: 判定表の 1 組だけを直して終える形（別の判定表や工程に同じ書き漏らしがあれば再発する）。
- 出どころ: 2026-09-30。Organizer（原因を Worker が突き止め、runner で閉じる提案を別の作業として採った）。

# 検査の出力とファイル名は UTF-8 で読み、読めないバイトは U+FFFD に置き換える

- 症状（実測）: 2026-10-01、agents-harness v0.3.1 で、別のリポジトリ（TypeScript の利用側）の commit の pre-commit が、検査の出力を
  読むところで UnicodeDecodeError（0xe2 の位置 228578 など。2 回再現）を出して止まり、どの工程が落ちたかが出なかった。同じ
  検査を直接実行して 1 本のファイルに取ると、UTF-8 として正しく読めた。runner は text=True だけで読み方を指定せず、
  この例外は runner の except に掛からなかった。同じ形は、staged のパスを読む git の呼び出しにもあり、UTF-8 でない名前の
  ファイルを staged すると止まりうる。
- 決定: runner が検査の出力を読むときは、ロケールに依らず UTF-8 で読み、読めないバイトは U+FFFD に置き換える。staged のパスは
  NUL 区切り（-z）で読み、同じく置き換える。置き換えた名前も外さず、知らせない。staged のパスの使い道は「文書だけの変更か」の
  判定だけで、見るのは拡張子であり、名前の途中の置き換えは判定を変えない。なお、NUL 区切りにしたことで、日本語の名前の文書だけを
  変えた commit でも、文書だけの工程に絞れるようになった（git は既定で ASCII でない名前を quote して出し、末尾が文書と見分けられず、
  全部の工程を回していた）。
- 理由と却下した案: 置き換えると、壊れたバイトの在り処と数が出力に残り、検査の側の原因を辿れる。却下した案: 読めないバイトを
  捨てる形（出力が正しく見え、原因が隠れる）。原因の切り分けの見立て（確認していない）は、検査の側が子を並列に走らせ、同じ pipe に
  4096 バイトを超える書き込みを混ぜて、多バイト文字の途中で切れた、というもの。置き換えた後に U+FFFD が出たら、前後の行で
  混ざった所が分かる。
- 出どころ: 2026-10-01。Worker が決め、Organizer が検収した。

# 読めない名前は、開く・渡すものでは対象から外して件数を知らせ、一覧では置き換えたまま並べる

- 症状（実測）: 2026-10-01、リポジトリのファイル名を読む subprocess の読み取りは、15 か所ほどが読み方を指定せず、UTF-8 でない
  名前のファイルが追跡されているだけで、lint の対象の収集・文書の検査・sync の一覧・セッションの頭の知らせ・restart が止まりうる
  状態だった。doctor は 1 項目の例外で全体が止まった（shebang を読む項目と、目次の網羅の項目で起きた）。
- 決定: ファイル名を読む箇所は UTF-8 で読み、置き換え文字（U+FFFD）を含む名前を「読めない名前」として、使い道で 3 つに分ける。
  ファイルを開く・道具に渡すもの（lint の対象・文書の検査の対象）は、対象から外して件数を知らせる。外していなければ何も出さず、
  正しい名前の clone の出力は変わらない。一覧として見せるもの（sync の届ける置き場の残り物・セッションの頭の汚れの知らせ）は、
  置き換えた名前のまま並べる。ASCII の接頭辞や metadata と照らすだけのものは、置き換えた名前のまま扱う。道具の出力を読む箇所と、
  ハーネス自身の JSON・mise・tmux・git の metadata を読む箇所は、止まる形が見つかっていないので、この決定では直さず、必要に
  なったときに直す。
- 理由と却下した案: 開く・渡す使い方で名前の置き換えを黙って通すと、別のファイルを開く。一覧では、置き換えた名前でも在り処を
  知らせるほうが、外して黙るより読み手に役立つ。確認では、配布物の中に読めない名前を置くと配布物を作れないので、その形は
  条件から外した。却下した案: 読めない名前をすべて外して知らせる形（一覧の用途では、在り処が消える）。一覧を持つ側ですべてを
  そのまま通す形（開く用途で別のファイルを指す）。残った課題は、doctor が 1 項目の例外で全体止まる点（項目ごとに捕まえて理由つきの
  unknown にする案）。
- 出どころ: 2026-10-01。Worker が決め、Organizer が範囲（一覧の外で含めた項目を含む）を承認し、検収した。

# checks と lint の出力の形を判定表で固定する

- 症状（実測）: check（check hook・`--harness`・`--plan` を含む）と lint・ts-syntax の出力は、commit 前の hook、linter の結果を知らせる
  Stop の hook、`--json` を読む呼び手が読む。出力の文面・終了コード・`--json` の形が動くと、派生リポジトリの読み手と判定表の
  両方が影響を受ける。
- 決定: 出力の文面（工程の行・要約・「次にすること」）・終了コード・`--json` の形・`[checks]` の読み方を、`crates/agents-harness/tests/` の
  統合テストの判定表で固定する。形の基準は次のとおり。`--json` の無い `--plan` の答えと、壊れた step を知らせる行に出す設定の値は、
  Python の dict と list の repr の形。`--json` の欄の並びと字下げは、Python の `json.dump`（indent=2・ensure_ascii=False）の形。
  配線の JSON が読めないときのファイル・行・列の文面は Python の `json.loads` の例外と同じで、UTF-8 でない配線は
  `UnicodeDecodeError` と同じ文面で止まる。判定表には、UTF-8 でない名前を staged した clone と、工程の出力に UTF-8 でないバイトが混じる形の
  対を含める。`--harness` の工程の一覧の正本は、Rust の表（`crates/agents-harness/src/checks/harness.rs`）に 1 か所だけ置く。
- 理由と却下した案: 公開の界面（出力の文面・終了コード・`--json` の形）は、派生リポジトリの読み手と判定表の両方が読むので、
  判定表で固定して意図せず動かないようにする。一覧の正本を 1 か所に置くことで、2 つの一覧が食い違うことを避ける。判定表に置かない対は、
  壁時計を差し替える所要時間の対（壁時計を読まないので、差し替える対象が無い）。
- 出どころ: 2026-10-01。Organizer（方針を承認し、検収した）。

# ハーネス自身の検査に Rust の整形と clippy の工程を置く

- 症状（実測）: 2026-10-01、Rust のソースの整形（`cargo fmt --check`）と clippy を見る工程が、ハーネス自身の検査に無く、直前に
  足したファイルが 278 か所の整形の違いと 26 件の warning を出したまま main に入っていた（rust 1.98.1）。
- 決定: `check --harness` の rust の lane の最後に、`rust-fmt`（`cargo fmt --check`）と `rust-clippy`（`cargo clippy --all-targets`。
  warning を落とす扱い）の工程を置く。どちらも mise 経由で起動し、mise が無い機械では回していないと出して通す。拡張子から決まる
  linter の表には入れず、配る設定にも置かない。warning は `#[allow]` で黙らせず、直す。commit の前に整形を回す。
- 理由と却下した案: 拡張子から決まる linter の表は派生リポジトリに届くふるまいで、Rust のソースを持つのはハーネスの
  リポジトリだけである。lane の最後に置いたのは、整形の違いだけで同じ lane の判定表を止めないため。却下した
  案: 拡張子から決まる linter の表に .rs の行を足す形（派生リポジトリに届く表に、持たない言語の行が入る）。`#[allow]` で
  warning を黙らせる形。
- 出どころ: 2026-10-01。Organizer（Worker の案を承認し、2 回に分けた commit を検収した）。

# clippy の pedantic の 11 種類の lint は Cargo.toml の [lints.clippy] に置く

- 症状（実測）: 2026-10-17、clippy の pedantic のうち機械的に直せる 11 種類の lint は、crate 全体の指摘が 0 件になった
  （`cargo clippy -q -p agents-harness --all-targets -- -W clippy::pedantic` の出力を文面で数えた）。しかし `rust-clippy` の工程
  （`cargo clippy --all-targets --quiet -- -D warnings`）は既定の lint しか見ないので、同じ書き方の揺れが次の commit で戻っても止まらない。
- 決定: 次の 11 種類を `crates/agents-harness/Cargo.toml` の `[lints.clippy]` に level `warn` で書く。`redundant_closure`・
  `redundant_closure_for_method_calls`・`single_match_else`・`if_not_else`・`assigning_clones`・`stable_sort_primitive`・
  `format_push_string`・`format_collect`・`unreadable_literal`・`trivially_copy_pass_by_ref`・`semicolon_if_nothing_returned`。
  落とすのは `rust-clippy` の工程の `-D warnings` で、工程の command は変えない。commit 前の検査（`check hook`）は `check --harness` の
  計画に戻して同じ工程を回すので、同じ規則が効く。pedantic の group ごとは有効にしない。`doc_markdown`・`cast_*`・
  `needless_pass_by_value`・`similar_names`・`items_after_statements`・`case_sensitive_file_extension_comparisons` は、直しの範囲に
  入れておらず指摘が残っているため、対象外のままにする。
- 理由と却下した案: 規則を Cargo.toml に置くと、lint の一覧が crate の宣言の 1 か所に在り、工程の command を変えずに、手元で打つ
  `cargo clippy` と編集器の表示にも同じ規則が効く。level を `warn` にして落とす役を `-D warnings` に任せると、既定の lint と同じ
  扱いになる。却下した案: 工程の command に `-D clippy::<名前>` を 11 個並べる形（command が長くなり、lane の表の 1 行に lint の一覧が
  入る。手元の `cargo clippy` には効かず、工程で落ちて初めて気づく）。level を `deny` にする形（`-D warnings` を外しても残るが、
  既定の lint と落とし方が分かれる）。`redundant_closure` は clippy の既定の lint（style）にもともと入っているので、足しても
  効きは変わらないが、一覧を Issue の 11 種類と揃えるために書く。
- 実測（2026-10-17、rust 1.98.1）: 11 種類すべてに当たる code を一時的に足すと、足す前の `cargo clippy --all-targets --quiet --
  -D warnings` は 3 件（既定の lint の `redundant_closure`・`ptr_arg`・`if_same_then_else`）、足した後は 13 件で、11 種類すべての
  `-D clippy::<名前>` の注記が出た。`check --harness` は `rust-clippy` の工程で落ち、`check hook` も同じ工程で落ちた。戻すと通る。
- 出どころ: 2026-10-17。利用者の決定（11 種類を規則に足す）。置き方（Cargo.toml か工程の command か）は Worker の案。

# clippy の cognitive_complexity は閾値 25 でテストを含めて Cargo.toml の [lints.clippy] に置く

- 症状（実測）: 2026-10-25、`rust-clippy` の工程は、関数の分岐の込み入り方を見ていなかった。閾値を 1 にした clippy.toml を
  `CLIPPY_CONF_DIR` で渡し、`cargo clippy --locked --all-targets --quiet --message-format=short -- -A clippy::all -W
  clippy::cognitive_complexity` で全部の関数の値を出すと、最大は src/ が 23、tests/ が 31 で、clippy の既定の閾値 25 を超えるのは
  統合テストの 4 つの関数だけだった（20 を超えるのは 13 個。rust 1.99.1）。4 つは、場面ごとの関数に分けて 25 以下にした（直した後は
  25 を超える関数が 0 個、最大は 24）。
- 決定: `cognitive_complexity` を `crates/agents-harness/Cargo.toml` の `[lints.clippy]` に level `warn` で足す。閾値は clippy の既定の
  25 に頼り、clippy.toml は置かない。`rust-clippy` の工程（`cargo clippy --all-targets`）はテストの関数も見るので、テストも数える。
  落とすのは工程の `-D warnings` で、工程の command は変えない。超える関数は `#[allow]` で黙らせず、場面や段ごとの関数に分ける。
  派生リポジトリへ届けるものには入れない（派生リポジトリには clippy を回す仕組みが無い）。
- 理由と却下した案: 閾値と、テストを含めることは、ユーザの決定である。テストの関数は長い場面を 1 本に書きやすく、分岐の込み入り方が
  最も大きかったのは tests/ の関数なので、対象から外さない。clippy.toml を置かない理由は、閾値が既定と同じで、書くと既定の変更に
  追随しない値が 1 か所増えるため。既定が変わると効きも変わるが、rust の版は mise が固定しており、版を上げたときの 25 を超える指摘は
  工程が落ちて分かる。lint を Cargo.toml に置く理由は、上の 11 種類の lint の決定と同じ。却下した案: 先に lint を足して超える 4 つに
  `#[allow]` を付ける形（黙らせた関数が残る）。閾値を下げる形（20 を超える 9 個の関数の直しが範囲に入り、ユーザの決定の 25 から外れる）。
  group ごと（nursery）を有効にする形（指摘が他の lint にも広がる）。
- 出どころ: 2026-10-25。ユーザの決定（閾値 25、テストの関数も含める）。直し方（場面ごとの関数に分ける）は Worker の案。

# clippy の pedantic のうち件数の少ない 16 種類の lint も Cargo.toml の [lints.clippy] に置く

- 症状（実測）: 2026-10-26、main 72a3acf0（v2.18.0）で `cargo clippy --locked --all-targets --message-format json -- -W clippy::pedantic`
  を回し、lint ごとに同じ場所の重なりを除いて数えると、pedantic の指摘は 40 種類・1516 件だった。そのうち 1 種類あたり 5 件以下で、
  指摘の文が機械的な書き換えを示すものが 16 種類・38 件あった。`rust-clippy` の工程の `-D warnings` は既定の lint しか見ないので、
  この 16 種類の書き方の揺れは次の commit で戻っても止まらない。
- 決定: 次の 16 種類（直す前の件数）を直して crate 全体の指摘を 0 件にし、`crates/agents-harness/Cargo.toml` の `[lints.clippy]` に
  level `warn` で足す。`needless_raw_string_hashes`（5）・`manual_assert_eq`（5）・`bool_to_int_with_if`（5）・`explicit_iter_loop`（4）・
  `single_char_pattern`（3）・`implicit_clone`（2）・`needless_for_each`（2）・`default_trait_access`（2）・`needless_continue`（2）・
  `duration_suboptimal_units`（2）・`unnested_or_patterns`（1）・`ignored_unit_patterns`（1）・`uninlined_format_args`（1）・
  `elidable_lifetime_names`（1）・`nonminimal_bool`（1）・`used_underscore_binding`（1）。16 種類の足し方・落とし方・工程の command は、
  上の 11 種類の決定と同じ（落とすのは `rust-clippy` の工程の `-D warnings`。工程の command は変えない。pedantic の group は有効にしない）。
- 直し方: `cargo clippy --fix` で 30 件が直り、残りの 8 件は手で直した。ふるまい・出力・終了コードは変えていない。`needless_continue` の
  2 件は、`continue` を外して空の腕にし、何のための腕かを 1 行のコメントで残した。`used_underscore_binding` の 1 件は、使っているのに
  `_` で始まっていた test の構造体のフィールド（`T15Tree::_bin`）の名前を `bin` にした（使っていない `_scratch` は、drop で
  temp ディレクトリを残すためのフィールドなので `_` のまま）。`implicit_clone` の 1 件（`Result<_, String>` の `err()` を
  `to_string` で複製していた）は、複製が要らなかったので `map` ごと外した（外さずに `clone` に替えると、既定の lint の `map_clone` が落ちる）。
- 理由と却下した案: lint を `Cargo.toml` に置く理由は、上の 11 種類の決定と同じ。件数の多いもの（`doc_markdown`・`assert_is_empty`・
  `cast_*` など）と、判断の要るもの（`too_many_lines`・`fn_params_excessive_bools`・`option_option`・`unused_self` など）は、
  直しの範囲に入れておらず、対象外のままにする。この 16 種類は、いずれも直した結果が読みにくくならなかったので、足さずに残したものは無い。
- 実測（2026-10-26、rust 1.99.0）: 足す前の 16 種類は、1 種類ずつ `-A clippy::all -W clippy::<名前>` で回すと上の件数だった。直した後は
  16 種類すべて 0 件で、`cargo clippy --locked --all-targets -- -D warnings` が通る。試しの worktree で `if ok { 1 } else { 0 }` の
  関数を足すと、同じ command が `-D clippy::bool-to-int-with-if` の注記つきで落ちた（commit しない）。
- 出どころ: 2026-10-26。10 回目の調査（Organizer が pedantic の指摘を lint ごとに数えた）。

# clippy の pedantic のうち件数が 6〜20 件の 5 種類の lint も Cargo.toml の [lints.clippy] に置く

- 症状（実測）: 2026-10-27、main 26df67c5（v2.19.0）で `cargo clippy --locked --all-targets --message-format json -- -W clippy::pedantic`
  を回し、lint ごとに同じ場所の重なりを除いて数えると、pedantic の指摘は 24 種類・1390 件だった。そのうち 1 種類あたり 6〜20 件で、
  指摘の文が機械的な書き換えを示すものが 5 種類・66 件あった。`rust-clippy` の工程の `-D warnings` は既定の lint しか見ないので、
  この 5 種類の書き方の揺れは次の commit で戻っても止まらない。
- 決定: 次の 5 種類（直す前の件数）を直して crate 全体の指摘を 0 件にし、`crates/agents-harness/Cargo.toml` の `[lints.clippy]` に
  level `warn` で足す。`map_unwrap_or`（19）・`items_after_statements`（19）・`borrow_as_ptr`（11）・`ref_option`（9）・`cast_lossless`（8）。
  足し方・落とし方・工程の command は、上の 11 種類と 16 種類の決定と同じ（落とすのは `rust-clippy` の工程の `-D warnings`。工程の
  command は変えない。pedantic の group は有効にしない）。
- 直し方: `cargo clippy --fix` で `map_unwrap_or`・`borrow_as_ptr`・`cast_lossless` の 38 件が直り、残りは手で直した。ふるまい・出力・
  終了コードは変えていない。
  - `map_unwrap_or`: 18 件は `map_or` / `map_or_else` に替わった。残る 1 件（`crates/agents-harness/src/pin/mise.rs` の `last_line`）は、`map_or_else` に替えると
    引数の並びが入れ替わって読みにくくなったので、`find` の結果を受ける `match` に書き直した。
  - `borrow_as_ptr`: `libc` に渡す `&mut x` / `&x` を `&raw mut x` / `&raw const x` に替えた。
  - `items_after_statements`: `use`・`const`・`static`・`type`・入れ子の `fn` を、含む関数の頭へ移した。付いていたコメントは項目と一緒に動かした。
  - `ref_option`: `&Option<T>` の引数を `Option<&T>`（文字列は `Option<&str>`）にし、呼び出し側を同じ commit で `as_ref()` / `as_deref()` に合わせた。
    関数 9 つ（`unlaunchable_row`・`unprobed_row`・`reads_file`・`name_row`・`remote_tag_row`・`newest_row`・`succeeded`・`Facts::sequence`・
    test の `launch`）を直した。`launch` は `in_parallel` に関数として渡していたので、`|package| launch(package.as_ref())` の閉包にした。
- 理由と却下した案: lint を `Cargo.toml` に置く理由は、上の 11 種類の決定と同じ。件数の多いもの（`doc_markdown`・`assert_is_empty`・
  `cast_*` の残り・`case_sensitive_file_extension_comparisons` など）と、判断の要るもの（`too_many_lines`・`similar_names`・
  `needless_pass_by_value`・`unnecessary_wraps`・`many_single_char_names`・`unused_self` など）、直すとふるまいが変わりうるもの
  （`str_split_at_newline` は `\r\n` の扱いが変わる）は、直しの範囲に入れておらず、対象外のままにする。この 5 種類は、いずれも直した結果が
  読みにくくならなかった（`map_unwrap_or` の 1 件は `match` で書き直して読める形にした）ので、足さずに残したものは無い。
- 実測（2026-10-27、rust 1.99.1）: 足す前の 5 種類は、1 種類ずつ `-A clippy::all -W clippy::<名前>` で回すと上の件数だった。直した後は
  5 種類すべて 0 件で、`cargo clippy --locked --all-targets -- -D warnings` が通る。試しの worktree で `Option<String>` の参照を引数に取る
  関数を足すと、同じ command が `-D clippy::ref-option` の注記つきで落ちた（commit しない）。
- 出どころ: 2026-10-27。11 回目の調査（Organizer が pedantic の指摘を lint ごとに数えた）。

# ハーネスのリポジトリでは bootstrap install が build してから hooksPath を向ける

- 症状（実測）: 2026-10-04、ハーネスのリポジトリの新しい clone で、最初のセッションに build が無いと bootstrap は実行ファイルを
  起動できず、core.hooksPath が向かなかった。その後に手で `mise exec -- cargo build` が通っても、そのセッションでは向ける処理が
  再び走らず、doctor の項目 C12 は fail 1 になるが、git の hook が無いので commit は検査を通らずに成立した。bootstrap install は
  「ハーネスのリポジトリでは導入しない」と出して 0 で終わり、向けなかった。
- 決定: ハーネスのリポジトリの開発用の分岐の直し方を、`src/agents_harness/bin/bootstrap install` にする。bootstrap は CLI の
  呼び出しで実行ファイルが無いか古ければ先に build するので、install を 1 回打てば build が済み、install は導入とテンプレートは
  行わず、core.hooksPath を向けることだけを行う（既に別の hook が在る clone には向けない）。guard が通す形に、この導入のコマンドを
  足す。doctor の C12 の案内は、派生の形とハーネスの形のそれぞれの入口（ハーネスの形は `src/agents_harness/bin/bootstrap git-hooks`）で組み、
  手で cargo build を打った場合の受け皿にする。
- 理由と却下した案: 派生リポジトリの導入の経路と同じ経路にそろえると、判定が git の hook を向ける 1 か所のままになる。
  却下した案: bootstrap の sh が自分の build の直後に向ける形（bootstrap を通る build しか拾えず、手打ちの cargo build を拾えない。
  向けてよいかの判定が sh と Rust の 2 か所になる）。実測は、新しい clone で mise を見えなくしたセッションの頭は直し方を出して 0 で
  終わり、hooksPath は未設定。実行ファイルを消してから install を打つと、build して向き、doctor が fail 1 から fail 0 になった
  （2026-10-04）。
- 補足: C12 の案内を名前だけの `harness` でなくその clone の bootstrap のパス（`githooks::entry`）で組むのは、ハーネスのリポジトリ
  では名前だけの `harness` がこの clone の build ではなくユーザの端末に入れたバージョンを起動するため。`permissions.allow` には
  `src/agents_harness/bin/bootstrap install` の規則が既にあり、足していない。bootstrap の文面が変わるので、バージョンはマイナーにする。
- 直し方の形: bootstrap の開発用の分岐の直し方（build が失敗したときと、起動できないときの CLI・guard の deny・ほかの hook の文面）を、
  clone のルートからの絶対パスの `install` にした。guard が通す形には、ルート相対・`./` 付き・絶対パスの 3 形を足し、
  `mise exec -- cargo build` と `cargo build` は残した。C12 の案内は、同じ関数の Skip の枝の `steps_for` にそろえる。
- 判定表: crates/agents-harness/tests/bootstrap.rs が、実行ファイルの無いハーネスのリポジトリの形の clone で、`install` が build して
  から core.hooksPath を向ける例と、`.git/hooks` にほかの hook が在る clone で向けない例の対と、止まったときに guard が導入のコマンドの
  3 形と cargo build の 2 形を通し、後ろに別のコマンドを続けた形は止める組を持つ。C12 の案内の値は
  crates/agents-harness/tests/doctor.rs が両方の形で見る。
- 実測の条件（mise 2026.8.10・git 2.43.0・Linux（WSL2）、2026-10-04）: origin/main の deffd0b の新しい clone。HOME を空にし PATH を
  /usr/bin と /bin だけにした `session-start-tools` は、build できない旨と直し方を出して 0 で終わり、core.hooksPath は付かなかった。
  前の形では、その後 `mise exec -- cargo build` が通っても付かず、`install` は 1 行だけ出して 0 で終わり、doctor は fail 1（C12）だった。
  この変更の後の同じ clone では、mise の無い環境の guard が `git status` と `src/agents_harness/bin/bootstrap install && git add -A` を
  deny にし、導入のコマンドの 3 形と cargo build の 2 形は通した。実行ファイルを消して mise の在る環境で `install` を打つと、build してから `src/agents_harness/githooks` に向けて 1.5 秒で
  0 で終わり（依存の build は target に残した状態）、doctor は fail 0 になった。2 回目の `install` は build も向け直しもしなかった。
- 出どころ: 2026-10-04。Organizer（Worker の案を承認し、検収した）。残った課題は、出る直し方が絶対パスの形で、許可の規則は
  ルート相対の形だけを持つので、そのまま打つと権限の確認が出ること。

# commit 前の検査は回している間の進行を標準出力に出す

- 症状（実測）: 2026-10-18、`check` は全部の工程が終わるまで何も出さなかった。派生リポジトリの使い捨ての clone に
  `sleep 3; echo x` の工程を含む steps を書いて打つと、結果の 4 行も落ちた工程の出力も、同じ秒に出た。約 3 分かかる
  `check --harness` は、その間ずっと無言だった。原因は、`run_step` が工程の出力を読み切り、`report` が全部の終了の後にまとめて
  出していたこと。
- 決定: 回している間に、計画（モード・lane の数・lane ごとの工程の並び）・各工程の開始（`▶ <lane>/<id>`）・各工程の終了
  （結果の行と同じ形の `✓` / `✗` / `—` と所要時間）を 1 行ずつ出す。出し先は標準出力で、終了の行がそのまま結果の行になるので、
  最後に同じ行を出し直さない。落ちた工程の出力の塊は今までどおり最後に出す。`-q`（`--quiet`）は進行を出さず、最後に結果の行と
  落ちた工程の出力の塊だけを出す（今までの形）。`--json` は標準出力を結果の JSON だけに保つため、進行を標準エラー出力へ出す。
  `--json -q` は出さない。1 行は 1 回の書き込みで出すので、並列の lane の行は混ざらない。工程の出力そのもの（cargo test の
  進捗など）は流さない。所要時間の記録（`log/test/times-<mode>.jsonl`）と `--json` の形は変えない。
- 端末のとき（追加の決定、2026-10-18）: 標準出力が端末で、領域（lane の数の行）と、上に残す行のための 2 行が端末の高さに収まる
  ときは、lane ごとに 1 行（`<lane>  ▶ <工程の id>  <経過>  <終えた数>/<工程の数>`。全部通れば `✓ <数>/<数>`、落ちれば
  `✗ <落ちた工程の id>  <終えた数>/<数>`、上限で待つ lane は `待ち`）を 1 秒ごと、および工程の開始と終了のたびにその場で書き換える。
  終了の行は領域の上に確定した行として残し、開始の行は領域が見せるので出さない。終わったら領域を消す。書き換えは ESC の列を
  手で書き（watch の画面と同じ）、端末の crate は足さない。描画は引数だけで決まる関数にして、判定表が端末と非端末の対を持つ。
  書き込みは 1 つの錠の下で行い、並列の lane の出力は混ざらない。端末でない（git の hook・pipe・`--json`）か、高さが足りないときは、
  上の行だけの形にする。ユーザの要件は「今どの lane で何が動いていて何秒たったかが、リアルタイムに更新されて見えること」。
- 理由と却下した案: 標準出力に出すのが普通の形で、`check hook` も git が端末へそのまま流すので、commit の出力として見える。
  `--json` は読み手が標準出力を JSON として読むので、混ぜると読めなくなる。標準エラー出力なら、標準出力と標準エラー出力を別に
  受ける呼び手（`run_split`）は壊れず、まとめて受ける呼び手は進行を含む文字列を表示に使うだけで JSON としては読まない
  （`bootstrap check hook` の出力を読む `harness_only` と `check_derived` は、落ちたときの添え書きに末尾を使うだけ）。
  却下した案: 進行を常に標準エラー出力へ出す形（普通の形から外れ、端末の外へ流すと結果の行と別の流れになる）。結果の行を最後に
  もう 1 度出す形（端末で同じ行が 2 度見える）。長い工程の最中に一定間隔で「待っている」行を出す形（開始の行で何を待っているかが
  分かるので、今回は足さない）。工程の出力を流す形（並列の lane で行が混ざる）。
- 出どころ: 2026-10-18。利用者の指摘（「harness check が何をやっているのか全く分からない。ログがでないので。」）と、出し先の判断
  （「普通に STDOUT に出すのが普通、-q で控えめとかにすればいいのでは」）。`--json` の出し先は Worker の案。

# コードの大きさの検査は言語に依らない下位コマンド size にし限度は size の節に置く

- 症状（実測）: 2026-10-25、main の eb16a577。コードの大きさの検査は、ハーネスのリポジトリの Rust の crate にだけ在った。ファイルの大きさは開発用の
  下位コマンド `file-size` が `crates/*/src/` だけを見て、限度（300 行）と除外の表はコードの中にあり、派生リポジトリには届かなかった。関数の長さと引数の数は、
  `rust-clippy` の工程が clippy の既定（100 行・7 つ）で見ているだけだった。`crates/agents-harness/src/` で、300 行を超えるファイルは 29（全部が除外の表）、
  関数の長さが 100 行を超えるものは 0、引数が 7 つを超えるものは 0。限度を 60 行・5 つに下げると、関数の長さは 67（`file-size` の `main` を含む。それを消した後は 66）、引数は 3
  （clippy の `too_many_lines` と `too_many_arguments`。lib と bin だけを測った）。
- 決定: 下位コマンド `size`（`harness size [--no-gate] [--findings <ファイル>]`）を足し、`file-size` は消す。
  - 項目は 3 つ。ファイルの大きさ（既定 300 行）・関数の長さ（既定 100 行）・関数の引数の数（既定 7 つ）。限度を超えたものを、パス・行・関数の名前つきで出して止める。
    ファイルの数え方は、空白の行と `//` の行を除き、最初のテストの mod より後と、テストだけのファイルを数えない（Rust の数え方は `crates/agents-harness/src/size/rust/count.rs`）。
    関数の長さと引数の数は、clippy の `too_many_lines` と `too_many_arguments` に設定の限度を渡して測る。
  - 設定は `[size]`。`enabled`・`file_lines`・`function_lines`・`arguments`（0 以下はその項目を判定しない）と、`[size.exempt]`（パス → 理由）。言語ごとの節は `[size.<言語>]` で、
    `file_lines`・`function_lines`・`arguments`（0 は共通の限度に従い、負の数はその言語でその項目を判定しない）と `args`（その言語の道具のコマンドに足す引数）。Rust の既定は `--workspace` だけの
    `cargo clippy` で、テストのコードも測るには `args = ["--all-targets"]` と書く。値の正本は `crates/agents-harness/src/config/defaults.rs` の `size()`。
  - どの言語を測るかは表 `languages::size::SIZES`（`crates/agents-harness/src/languages/size.rs`）が持つ。カバレッジの `COVERAGES` と同じ形で、目印の追跡ファイル（Rust は `Cargo.toml`）で自動で有効になり、
    無い言語のリポジトリには何も出さない。言語ごとの測り方は `crates/agents-harness/src/size/measure.rs` が分岐する。
  - 測り方は、測った事実を 1 つの形で核へ渡す。`size::finding::Finding`（`path`・`kind`（`file_lines`・`function_lines`・`arguments`）・`name`・`line`・`value`）の JSON の配列。ファイルの大きさは数えるファイル
    全部について 1 件ずつ出し（除外の表の要らない行を見つけるのに限度以下の大きさも要る）、数えないファイル（テストだけ）には出さない。関数の長さと引数は、限度を超えたものだけでよい（核が当て直す）。
    別のプログラムで測る言語（TypeScript。→ docs/decisions/languages.md#typescript-の大きさは同梱の検査器が構文木から測る）はこの JSON を標準出力に出し、核が `size::finding::parse` で読む。`--findings <ファイル>` は、測らずにその JSON を言語ごとの限度で判定する。
  - 除外の表は、理由が空の行・ファイルが無い・ファイルが限度を超えていない・ファイルを数えない（テストだけ・測らない言語）・その言語でファイルの大きさを判定しない、のどれかの行を、要らない行として止める。
    理由は「ファイルが意味空間を 1 つだけ持ち、分けても 1 関数・1 型ごとのファイルができるだけ」ことに限る（→ docs/decisions/architecture.md#ファイルは-1-つの意味空間だけを持ち意味空間が-2-つ以上で読み通せない大きさのときだけ親と子に分ける）。
  - 道具が無いことでは落ちない。ファイルの大きさは道具なしで測るので、`cargo clippy` が無いマシンでも判定し、関数の長さと引数を測っていないと言う 1 行（`— ` で始まる知らせ）を出して通る。
    clippy の実行が落ちた（ビルドが通らないなど）ときは、判定せずに 1 で終わる。
  - このリポジトリでは、`file-size` の工程を `size` の工程に置き換え、rust の lane の `rust-clippy` の次に置く。除外の表は `.config/agent-harness.toml` の `[size.exempt]` に移した（29 行。理由の文面は
    `Space` の文面のまま）。commit 前の runner は言語を知らないままで、言語を見るのは `size` の中だけ。clippy の `cognitive_complexity`（`Cargo.toml` の `[lints.clippy]`）は変えない。
- 理由と却下した案:
  - 名前を `size` にした理由: `coverage` が下位コマンド・節・表で 1 つの名前を持つのと同じ形にそろえ、3 つの項目が全部「大きさ」であるため。`code-size`・`limits` は、節の名前が長くなる・限度は大きさ以外にも使う語で、却下した。
  - 言語ごとの限度を `[size.<言語>]` の個別のキー（`RUST_FUNCTION_LINES` など）にした理由: キーの一覧をコードが持つ決まり（T02 と T09 が同じ一覧を読む）を保つため。
    自由な表にすれば言語を足してもキーを足さずに済むが、綴り間違いを T02 が見つけられなくなる。却下した。「共通に従う」を 0 で表すのは、全行コメントの雛形が値を見せられるようにするため。
  - 関数の長さと引数を clippy で測る理由: 既存の lint が、`#[allow]` と閾値の扱いまで含めて Rust の標準の測り方であり、自前の構文解析を持たずに済む。結果の `(値/限度)` の文面から値を読む。
    lib と bin だけを測り（`--all-targets` なし）、テストを含める `rust-clippy` の工程や `cognitive_complexity` とは意図して違えた。ファイルの大きさがテストを数えないのと同じ線にそろえるため。
  - 失うもの（受け入れた）: 除外の理由は、コードの列挙型 `Space` では書けなかった「理由の無い行」を、設定の文字列では書ける。理由が空の行を実行が止めるが、理由の中身が「意味空間が 1 つ」かどうかは機械で見ない。
    また、clippy は `#[allow(clippy::too_many_lines)]` を付けた関数を出さないので、`allow` は測定から外れる（このリポジトリのソースに `allow` は無い。`allow` を禁じる検査は今回は足さない）。
    clippy は `rust-clippy` の工程と引数が違うので、cargo の結果を共有せず、`size` の工程は workspace の crate を検査し直す（実測で数秒）。そのため `size` は rust の lane に置き、cargo の target の錠を取り合わせない。
  - 関数ごとの除外の表は今回は足さない: 派生リポジトリが限度を超える関数を持つときは、言語ごとの限度で調整する。必要が出たら別の決定にする。
  - 却下した案: 開発用の `file-size` を残して別の下位コマンドを足す形（限度と除外の表が 2 か所になる）。`[git.pre_commit]` の runner に言語を教える形（commit 前の runner は言語を知らない決まりに反する）。
- 出どころ: 2026-10-25。ユーザの指示と決定（Rust の検査をハーネスの機能にして自身にも当てる。設定の項目は言語に依らない形にし、対応する言語では自動で動かし、言語ごとの設定も持つ。最初の項目は
  ファイルの大きさ・関数の長さ・引数の数で、既定は 300 行・100 行・7 つ。止め方はカバレッジと同じ形）。下位コマンドと節の名前、受け渡しの JSON の細部、`--findings` は Worker の案。

# 検査の絞り込みと判定は staged のパスだけを読み、空なら絞らない

- 症状（実測）:
  - 派生リポジトリが作業の流れを PR の形にして、branch を push する前に `harness check` を回した。上流（`@{upstream}`）が無い branch・`push -u` の後・`origin/<既定のブランチ>` を merge した後の
    3 つの形で、どの範囲が回るかを測った。測った条件: ハーネスの `check hook` を `pre-commit` に置いた使い捨ての派生リポジトリ（step は印を書くだけ）、git 2.43.0。3 つとも staged は空で、全部の step が回った。
    step の中で読んだ `@{u}` は、上流の無い branch では読めず、`push -u` の後は `origin/<branch>`（既定のブランチではない）だった。
  - 衝突の無い `git merge origin/<既定のブランチ>` では、配られる `pre-commit` が回らなかった（同じ条件。衝突を解いて `git commit` で終えた merge では回り、staged は取り込んだ変更と解いた分）。
    `pre-merge-commit` の hook を置くと、衝突の無い merge の後に回り、staged は取り込んだ変更だけだった。
  - fast-forward の merge は、`pre-commit` も `pre-merge-commit` も実行しない。
- 決定:
  - `docs_only` の絞り込み（`crates/agents-harness/src/checks/plan.rs` の `choose`・`changed_paths`・`docs_only_change`）は、commit に入る変更（`git diff --cached --name-only`）だけを読む。
    上流・merge-base・HEAD との差は読まない。staged が空なら絞らず、全部の step を回す。範囲の決め方は変えない。
  - ハーネスの `rust-coverage` の工程が判定する行も `git diff --cached` が足した行だけで、staged が空なら `judge::decide` は `NotJudged` を返す（コードを読んだ結果。回して測ってはいない）。
  - merge の後の検査は、hook に頼らず Worker が打つ。ハーネスは `pre-merge-commit` を届けない。
- 理由と却下した案:
  - 空のときに全部を回すのは、変更が取れないときと同じ、縮小しない安全側。push の前の検査は commit のときより狭くならないので、取り込んだ変更の組み合わせを見落とさない。
  - 却下した案: 上流との差で絞る形（上流は branch の最初の push の前に無く、`push -u` の後も既定のブランチでないので、「既定のブランチとの差」を表さない。上流を持たない言語の検査器に、核が git の履歴を教えることにもなる）。
  - 却下した案: `pre-merge-commit` を届ける形（Worker が打つ検査と重なる。staged が取り込んだ変更だけで、`docs_only` の判定が自分の変更を見ない。fast-forward と `--no-verify` では回らず、手順を hook に頼れない）。
  - 範囲を決める step を派生リポジトリが持つのは、これまでどおり。Worker が push の前に回す検査をどれにするかは、設定で名指す（→ [PR の形の Worker が push の前に回す検査は、設定 [tasks] push_check で名指す](./tasks.md#pr-の形の-worker-が-push-の前に回す検査は設定-tasks-push_check-で名指す)）。
- 出どころ: 2026-12-06。Worker の測定（Issue の症状を使い捨ての派生リポジトリで測り直した）と Organizer の確認。
- 追記（2026-12-30。checks.md の文書の書き直しで移した）:
  - `GIT_*` を取り除く理由の実測 — `GIT_*` を引き継いだテーブルテストが仮リポジトリに置いた `<name>.md` が 3 件、本物のリポジトリに staged で残った
    （仮リポジトリへの `git add` が本物の index に入る）。
  - commit 前の runner に言語を教えない理由 — runner が言語を知っていると、commit 前の検査に特定の言語が要ることになり、核が言語に依存する。

# 公開しない名前の一覧はリポジトリの外に置いて照らす

- 症状（実測）: 2026-12-26。混入を止める検査は、輸出元の 1 つの名前をコードに持って `git grep` していた。空白で区切った形は通り、
  ほかの非公開のリポジトリの名前と事情が、決定の記録・コードの例・試験の表に残っていた。
- 決定: 開発用の下位コマンド `private-names`（`check --harness` の docs の lane）が、追跡済みのファイルの中身とパスを、
  clone の外の一覧と照らす。一覧の置き場と作り方は
  [docs/development.md / 公開してはいけない名前の一覧](../development.md#公開してはいけない名前の一覧)にある。一覧が無いか空なら、
  何も照らしていないと 1 行出して通る。一覧が在って読めなければ落ちる。出力には、パス・行番号・一覧の行番号だけを出す。
- 理由: 名前は、持ち主のマシンのエージェントが書く実測の記録から入る。一覧が在るのもそのマシンで、公開の後の混入は取り消せない。
  外から変更を送る人は名前を知らないので、一覧の無い clone で飛ばしても失うものは小さい。
- 却下した案: 実行のたびに `gh` で非公開のリポジトリの一覧を引く（commit 前の検査がネットワークとログインに依存する。普通の語と
  同じ名前のリポジトリが、数百から数千の行に当たる。2 段階認証を求める組織のリポジトリは一覧に出ない）。名前の hash をリポジトリに
  置く（CI と外の clone でも照らせるが、短い辞書の語の名前は、語の一覧の hash を作れば当てられるので、公開するのと変わらない）。
- 例外の仕組みは持たない。普通の語と同じ名前が普通の文に当たったときは、文を書き換えるか、一覧からその名前を外す。
- 出どころ: 2026-12-26。ユーザの依頼（公開の準備）から Organizer が作った担当。形は Worker の案を Organizer が受け入れた。

# 公開しない名前とアドレスは commit の時と push の前に git の hook が止める

- 症状: 公開の後の開発は公開のリポジトリで続くので、エージェントが作る commit は、push した時点で公開される。`private-names` は追跡済みのファイルだけを読み、commit のメッセージと作者のアドレスを読まない。
- 実測（git 2.43.0・2026-12-26）:
  - `commit`・`commit --author`・`commit --amend` は `pre-commit` と `commit-msg` を回す。`merge --no-edit` は `pre-commit` を回さず、`pre-merge-commit` と `commit-msg` を回す。`cherry-pick` と `revert` はどちらも回さない。
  - `git var GIT_AUTHOR_IDENT` は、hook の中で `--author` の指定を反映する。
  - git は、editor を使わない commit の hook に `GIT_EDITOR=:` を渡す。このとき `#` で始まる行は commit に残る。
- 決定: 配る git の hook（`pre-commit`・`commit-msg`・`pre-push`）が `publish-check` を起動する。適用は guard の規則と同じで、`[guard] private_names = true` のリポジトリの、一覧のあるマシン。
  - `pre-commit`: 作者とコミッターのアドレスが GitHub の noreply（`…@users.noreply.github.com` と `noreply@github.com`）で、名前とアドレスが一覧に当たらないことを確認する。
  - `commit-msg`: 上の確認に加えて、メッセージを一覧と照らす。`#` の行と scissors の線の下は、editor を使った commit でだけ除く。
  - `pre-push`: 相手にまだ無い commit の作者・コミッター・メッセージ・足すパス・足す行と、送る ref の名前と annotated tag を確認する。merge の commit は、自動の merge との差（`--diff-merges=remerge`）を読む。足す行は 2 回読み、比べるのは、リポジトリとユーザの属性を読んで git が出す行と、属性を読まずに git が出す行の和にする。属性（`-diff`、`binary` を持つ diff driver）で binary とされたファイルは 2 回目が、内容が binary で属性が text とするファイル（`diff`、`binary=false` の diff driver）は 1 回目が出す。内容から git が binary と判定し（頭に NUL があるなど）、属性も text としないファイルは、中身を比べない（名前は比べる）。
  - 相手にまだ無い commit は、`git ls-remote <url>` で相手の ref を取得して決める。remote-tracking ref は使わない。当たりがあり、相手の branch か tag の指す object をこの clone が持たないときは、ref を書かずに fetch して確認し直す。`ls-remote` が失敗したら push を停止する。
  - 出力には、名前とアドレスを出さず、場所と一覧の行番号を出す。`AGENT_GUARD_OK` のような例外の指定は持たない。
  - 一覧の有無は hook が sh で確認し、一覧の無いマシンでは harness を起動しない。
  - 設定が有効で一覧が無いか名前が無いか読めないときは、`harness doctor` の C05 が、状態を変えずに注を出す（T03 の `NOTE_ITEMS` に C05 を足す）。defect にすると、一覧の無いマシン（クラウドのセッションを含む）で commit 前の点検が落ちる。
- 理由と却下した案:
  - remote-tracking ref で公開済みを決める案: 非公開の履歴を持つ古い clone の `origin` が、新しい公開のリポジトリと同じ名前になると、古い commit が全部公開済みに数えられ、何も確認されずに送られる。相手に聞けば、古い commit は相手に無いので停止する。
  - push のたびに先に fetch する案: 当たりの無い push に往復が 1 回増える。除ける commit が増えることに意味があるのは、当たりがあるときだけ。
  - commit の時だけ確認する案: `cherry-pick`・`revert`・`rebase` で作った commit は、push の前にしか確認できない。
  - 公開してよいアドレスの一覧をマシンに持つ案: 今は noreply で足りる。必要なリポジトリが出たときに足す。
- 測定（このリポジトリの clone・2026-12-26）: ローカルの bare リポジトリへの 3 commit の push は、hook なしが 0.01 秒、ありが 0.09 秒。GitHub への `git ls-remote` は 1.8 秒（3 回）。履歴の全体（1444 commit）を空のリポジトリへ送る push は、0.11 秒で停止した。Codex（0.180.0）の sandbox の中でも一覧を読めて、commit の前の確認は停止した。
- 範囲外（確認しないもの）:
  - ブラウザと、`gh` でも git でもない道具で書く文。一覧に無い名前。
  - 一覧の無いマシン（クラウドのセッションを含む）。
  - hook か設定の無い作業ツリー。hook と設定は作業ツリーのファイルを読むので、この変更より前の commit に切り替えた clone と、設定を有効にする前の commit を持つだけの clone では、何も回らない。
  - `git push --no-verify`。エージェントの分は guard が止め、人の分は止まらない。
  - `git -c core.hooksPath=…` を付けた命令と、`git config core.hooksPath …` で hook の置き場を替えた clone。guard も止めない（測った）。
  - GitHub の側で作る commit（画面や `gh pr merge` の merge）。作者のアドレスは GitHub のアカウントの設定で決まる。
  - 内容から git が binary と判定し、属性が text としないファイルの中身。`.git/info/attributes` が binary とするファイル（この clone だけの設定で、git に読ませない手段が無い）。git 2.41.0 より古い git では、リポジトリの属性が binary とするファイル。`bootstrap` を呼ぶ hook を使わない派生リポジトリ（独自の hook の仕組みを持つもの）は、guard だけ。
- 属性で binary とされたファイルの読み方: 足す行を読む 2 回目の `git log` に、`GIT_ATTR_SOURCE` で空の tree（id は `git hash-object -t tree /dev/null` で聞く。hash の種類で違う）を渡し、`GIT_ATTR_NOSYSTEM=1` と `-c core.attributesFile=/dev/null` を付ける。git は内容だけで binary を判定する（git 2.43.0 で測った）。`GIT_ATTR_SOURCE` は git 2.41.0 からある（2.41.0 の `attr.c` で確認し、2.40.0 の `attr.c` には無い。2026-12-27）。古い git は知らない環境変数を無視するので、失敗はせず、今までどおりリポジトリの属性を読む（`-diff` などのファイルは比べない）。これは仕組みからの判断で、2.41.0 より古い git では動かして確認していない。却下した案:
  - 属性を読まない 1 回だけにする案: 内容が binary で属性が `diff` のファイルを、今は比べているのに比べなくなる（git 2.43.0 で測った）。名前を公開しないための確認なので、比べる範囲を減らさない。
  - 全部のファイルを `--text` で比べる案: 相手に commit が 1 つも無い push は、履歴の全部の binary の中身を 1 つの文字列に読む。時間の上限（300 秒）を超えると push が停止し、内容を変えても直せない。偶然の一致（20 MB の乱数のファイルで、3 文字の名前が 6 行に一致した）も、外す指定が無い。
  - `--attr-source` を付ける案: 古い git が知らない引数で失敗し、push が全部停止する。
  - 比べなかったことを、通った push に 1 行出す案: 読み手が居ない。
- 要る git のバージョン: `--diff-merges=remerge` は git 2.36.0 からある（git の v2.36.0 の `diff-merges.c` で確認した。2026-12-26）。古い git では `git log` が失敗して、新しい commit のある push が全部停止する。設定の説明（seed）に書いた。
- 出どころ: 2026-12-26。ユーザの依頼（公開の準備）から Organizer が作った担当。形は Worker の案を Organizer が受け入れ、公開済みの commit は相手に聞いて決めることにした。

# 長い出力は標準出力と標準エラー出力を別々に切って全文を log/ に残す

- 症状（実測、2026-12-27、main 5eaa3288）: 空のリポジトリで、理由を標準出力に 1 行書いてから標準エラー出力に 200 行を書いて落ちる工程を回すと、`harness check` の出力に理由の行が無く、省いたことも言わなかった。`run_step` が標準出力・標準エラー出力の順につないで末尾の 4,000 文字だけを残していた。テストの実行機の多くは失敗を標準出力に書くので、標準エラー出力の量で理由が押し出される。
- 決定:
  - 2 つの合計が 6,000 バイトまでは、今までと同じ形（標準出力の後に標準エラー出力）で全部を出す。超えると、3,000 バイトずつ（一方が使わない分は他方へ）に分け、それぞれ先頭 3 分の 1 と末尾 3 分の 2 を行の境目で残す。行が取り分より長いときは行の中で切り、そう言う。省いた量の行は、`— ` で始めない（通った工程の知らせの印と同じになるため）。
  - 落ちた工程の全文は `log/test/output/<時刻>-<pid>-<番号>-<lane>-<工程>.log`。ディレクトリは 0700、ファイルは 0600（工程の出力は環境の秘密を含みうる）。ディレクトリに `*` の `.gitignore` を置く（`log/` を無視していないリポジトリがある）。lane と工程の名前は、英数字と `-` 以外を `_` にして 40 文字まで（設定から来るので、`/` と先頭の `.` を持たせない）。
  - 消すのは、この形の名前の通常のファイルだけで、symbolic link はたどらず、今の実行が書いたものは消さない。20 件は phases の出力と同じ数。
  - CI かどうかは `doctor --with-ai` と同じ 1 か所の判定を使う。CI では全部を出す（ファイルは runner と一緒に消える）。書けないときも全部を出す。
  - 通った工程の出力も同じ形で切るが（`--json` の `output` に出る）、ファイルは書かず、そう言う。`— ` の行は、切る前の全文から読む。通った工程の知らせの行の数に、上限は無い（今までも、4,000 文字の中では無かった）。
- 数の理由: 読み手のうち、ホストの切り詰めがあるのはエージェントの文脈で、Claude Code 2.1.358 の Bash の道具は、ASCII 29,000 文字の出力を全部返し、ASCII 31,100 文字の出力と、日本語 10,500 文字（31,500 バイト）の出力は、ファイルに退避して先頭の 2KB だけを返した（2026-12-27 に測った。上限はバイトで数えるので、数も文字でなくバイトにする。`git commit` の hook の出力もこの道具が受ける）。`check --harness` は lane が 4 本で、同じ lane の後続は始めないので、落ちる工程は多くて 4 つ（ほかに runner の配線の工程が 1 つ）。6,000 バイトなら 4 つで 24,000 バイトに進行の行を足しても収まる。lane がこれより多い設定では超えうる。Codex のホストの上限は測っていない。
- 却下した案: 上限を置かない（エージェントは読んだ量だけ文脈を使い、ホストの上限を超えると先頭しか残らない）。末尾を長くするだけ（印が無く、長ければ同じく押し出される）。2 つを 1 本の pipe にまとめる（書いた順にはなるが、後から書いた量で押し出される）。エラーの行を抜き出す（runner は言語を知らない）。phases と同じ状態のディレクトリに置く（Codex の sandbox の外への書き込みになり、使い捨てのリポジトリごとの残りが増える）。
- 出どころ: 2026-12-27。テストの実行機の担当の Worker が気づき、形は Worker の案を Organizer が受け入れた。

# 鍵の形をした行は commit 前の検査の固定の工程が止める

- 症状（実測）: skill `tmp-workspace` は、残したい作業用のファイルを `git add -f` で追跡して push してよいとしていて、同じ skill は各検査の対象から `tmp/` を外すよう求めていた。コマンドの出力をそのまま追跡すると、環境変数の値（API の鍵）を誰も見ない。派生リポジトリで、Playwright の `--reporter=json` が config の `webServer.env` をそのまま出力し、親の環境に足した作り物の値が出力に入ることを確認した。
- 決定:
  - runner（`harness check`）が固定の工程 `key-check` を持ち、commit で足す行に鍵の形をした値があれば commit を停止する。`steps` が空でも、文書だけの変更でも、`tmp/` のファイルでも回る。当たったときは lane を始めない。
  - 規則は自前で実行ファイルに持つ。サービスが鍵に付ける形の 8 つと、名前が secret などの語で終わる代入の値を見る `named-value`。
  - 例外は、行に書く `harness:allow-key <規則>: <理由>` と、`[git.pre_commit] key_check_allow` の `{ path, rule, reason }` の 2 つ。後者は commit に入る設定ファイルから読む。使えない項目と、commit の中身に無い path の項目は、工程を失敗にする。
  - `[git.pre_commit] key_check` の既定は true。設定を書かない限りふるまいが変わらないという決まりの例外にする。`enabled = false` は、この工程も止める。
  - `pre-push` では確認しない。
- binary も読む理由: 出力をそのまま保存したログは NUL を含むことがあり、内容の判定で binary になる。「公開しない名前とアドレス」の記録が `--text` を却下したのは、push が履歴の全部の binary を一度に読むためで、この工程が読むのは 1 つの commit の差分だけである。
- 理由と却下した案:
  - 既存の道具（gitleaks など）を使う案: 先に導入が要る道具は、全部の commit を確認できない。導入していないマシンと、mise の無いマシンでは何も確認しない。gitleaks 8.30.1 は、22 MB の実行ファイルで、このリポジトリの追跡済みのファイルに 0 件、作り物の 14 個の値を全部見つけた（2026-12-29 の測定）。
  - 配る `pre-commit` の hook に足す案: `[git.pre_commit] provider` の道具が `check pre-commit` を呼ぶリポジトリで回らない。
  - lane の 1 つにする案: 同時に回る linter やテストが、当たった行を出力と `log/test/output/` に書く。
  - `enabled = false` でもこの工程だけを回す案: `enabled = false` は「commit 前に検査を回さない」として文書と点検の C30・C35 が扱っていて、書いたリポジトリが、バージョンアップの後に知らない検査で止まる。
  - `pre-push` でも確認する案: 配る `pre-push` は、名前の一覧の無いマシンでは何もせずに通る。全部の派生リポジトリの push に、bootstrap の起動と `git ls-remote`（GitHub まで 1.8 秒）が足る。
  - 足す行だけを読む代わりに全部の内容を読む案: 前から在る値で、無関係な commit が停止する。値を消す commit も停止する。
- 測定（2026-12-29・git 2.43.0）:
  - `named-value` の当たり方を、このマシンに在る公開のコードで測った（どれも全部の行を 1 つの commit で足す形）。
    - cargo の registry の crate の source（9236 ファイル・約 505 万行）: `private-key` が 20 件（全部テスト用の鍵）。`named-value` は、直す前は 1 件（`generate_private_key: x25519_generate_private_key`）で、直した後は 0 件。
    - npm の同梱の package（2020 ファイル・約 43 万行）: `named-value` が 1 件（README の例の password）。
    - Python の dist-packages（10696 ファイル・約 170 万行）: `private-key` 90・`google-api-key` 10・`aws-access-key` 1・`named-value` 72。`private-key` の内訳は、テスト用の鍵 45、それを compile した `.pyc` の行 44、library の source に書かれた鍵の例 1。`named-value` の内訳は、動画の取得の道具に書き込まれた client の鍵 49、OAuth の library の例とテストの token 11、`.pyc` の行 12。
  - 直した内容: 値が、自分の名前（10 文字以上）を含むときは通す（`private_key: PKCS8PrivateKeyTypes` のような型の名前と、関数の名前）。
  - 100 MB の乱数の binary を足す commit は 1.2 秒・290 MB、書き換える commit は 1.9 秒・560 MB で、偶然の一致は 0 件（工程は `git diff --text` の出力を一度に持つ）。
  - このリポジトリの追跡済みのファイル（1417 ファイル）: 当たりは 2 行（テストの作り物の値と、guard の抜け道の語）で、行の例外を書いた後は 0 件。
  - 時間: 小さい commit で工程は約 0.03 秒。34 万行を足す commit で約 0.3 秒。505 万行で 2.8 秒。
  - `pre-commit` が起動する操作は、`commit`・`commit --amend`・衝突を解いた merge を終える commit・`cherry-pick --continue`。起動しないのは、衝突の無い `merge`・`cherry-pick`・`rebase`、`revert`、`am`、衝突を解いた後の `rebase --continue`。
- 範囲外: 派生リポジトリでの誤った当たりの数は測っていない。形を知らない鍵。
- 出どころ: 2026-12-29。ユーザが配ることを決め、形は Worker の案を Organizer が受け入れた（`enabled = false` の扱いは Organizer が替えた）。
