# guard — 決定の記録

guard の判定・判定表・deny の文面についての決定を、決めた順ではなく話題ごとに並べる。置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にある。

# 派生リポジトリ固有の guard の判定表を回す口を入口の下位コマンド guard-cases として持つ

- 症状（実測）: 派生リポジトリは自分の guard の規則の判定表を .config/agent-harness-cases.toml に持つ。package の形では、ハーネスの
  判定表は tests/ に在って派生リポジトリへ届かない。2026-09-27（main 774bb0e）の実測では、入口の `--help` に派生リポジトリの
  判定表を回す下位コマンドが無く、派生の clone に判定表を置いても回すものが無かった。派生リポジトリの commit 前の検査
  （`[git.pre_commit] steps`）にも回す工程が無かった。
- 決定: 入口に下位コマンド `guard-cases` を足す。回すのはその clone の .config/agent-harness-cases.toml の 3 つの表
  （config の行・Codex の config の行・持ち主の行）だけで、ハーネスの判定表の共通の行は回さない。ファイルが無い clone は終了コード 0 で
  「回していない」旨を 1 行出す。ファイルが壊れている（TOML として読めない・表の形の誤り）・判定との食い違いは 1。`guard.name` が空のときは
  config の行を回さず、持ち主（OWNER）の行だけを回す。`[git.pre_commit] steps` の既定値は変えず、回したい派生
  リポジトリが step を足す。
- 理由と却下した案: 共通の行の正しさはハーネスのリポジトリの検査が持つので、派生リポジトリで回し直さない（設計「届ける
  文書」の「正しさはこのリポジトリの検査が持つ」に沿う）。`[git.pre_commit] steps` の既定値に回す工程を足す案は採らない。
  既定値を変えると、`guard-cases` を使わない派生リポジトリの検査も変わるため、使う側が足す形にした。
- 出どころ: 2026-09-27。Worker が案を出し、Organizer が検収した。
- 追記（2026-12-29。docs/package.md から移した理由）: 共通の行は既定の設定を前提にしているので、設定を変えた派生
  リポジトリでは正しく動いていても落ちる。汎用の規則が bootstrap を通して効いているかは doctor の C05 が見る。
- 追記（2026-12-29。docs/package.md から移した決定と理由）: 固有の判定表はデータの形（TOML）にする。置き場の
  .config/agent-harness-cases.toml は派生リポジトリの持ち物の seed で、sync は上書きしない。知らない表と行のキーも「表の形が違う」で
  止める（綴りの誤りが既定へ黙って落ちないため）。

# deny の文面は導入のコマンドを単独で打つよう案内する

- 症状（実測）: 2026-09-27、agents-template の Organizer が移行の commit を `git pull --ff-only` で取り込んだ直後に、移行前から動いていた
  Claude Code のセッションが、途中で `.claude/settings.json` の hooks を読み直し、新しい配線（入口の `hook guard`）が起きた。環境が
  まだ無いので guard は deny を返し、文面は導入のコマンドを案内した。エージェントは案内どおりの絶対パスのコマンドに
  `2>&1 | tail -3` を付けて打ち、deny された。通すのは語が完全に一致する単独のコマンドだけという設計どおりの判定で、不具合では
  ないが、文面はつないだ形が止まることを言っておらず、案内に従ったのに止まったと読める。最後は `AGENT_GUARD_OK=1` で抜けた。
  Organizer の再現では、単独の 3 つの形（絶対パス・相対パス・`./` 付き）は通り、`cd … && …` は deny だった。
- 決定: 導入のコマンドを案内する 3 か所（環境が無いときの guard の deny の文面・SessionStart の案内・導入中の案内）の、コマンドの
  直後に「このコマンドは単独で打つ（前後に cd・`&&`・`;`・パイプ・リダイレクト・環境変数の前置きを付けると guard が止める）」の 1 文を添える。
  判定そのものは変えない。
- 理由と却下した案: 判定は設計どおりで正しく、直すべきなのは案内の文面だった。つないだ形も通す案は、通す形を語の完全一致に限った
  設計（バージョンの固定の前に入口を守る形）を崩すので採らない。
- 実測（Claude Code は、動いているセッションの途中でも `.claude/settings.json` の hooks を読み直す）: 輸出元のリポジトリの
  Organizer の実測、2026-09-27。Claude Code のバージョンはそのセッションのもの。動いていたセッションで輸出元のリポジトリを
  `git pull --ff-only` した直後の PreToolUse で、新しい配線の `hook guard` が起きた。そのため、配線が変わる commit を pull した
  clone で動いているセッションは、SessionStart を通らないまま新しい配線で動き、固定したバージョンが入るまで guard に止められうる。
- 出どころ: 2026-09-27。agents-template の Organizer の実測の報告を受けて、Organizer が起票した。
- 追補（2026-12-29）: 上の 3 か所のうち SessionStart の案内と導入中の案内は、今のコードには無い。導入のコマンドを出すのは bootstrap の
  文面（guard の deny・ほかの hook と CLI の 1 行の知らせ・ビルドできないときの知らせ）で、この文が入っていなかったので、すべてに入れた。
  日本語は「このコマンドは単独で実行する（…）」で、上の決定の「打つ」は [用語と文体](../../src/agents_harness/docs/terms.md#用語) に合わせて
  「実行する」にした。内容は上の決定のとおり。判定表は `crates/agents-harness/tests/bootstrap.rs`。

# guard は改行を区切りとし heredoc の本文を規則から外す

- 症状（実測）: 2026-09-27、Bash のコマンドの引用符付きの heredoc の本文に `tmp/<日付>-harness-seed-merge/` の行が在ると、guard が
  その行を commit の引数として読み、「commit に -a を付けた」と判定して止めた。`gh issue create --body-file - <<'EOF'` の本文に
  「git commit に -a を付ける」旨の文字列を含めても止まった。調べると逆向きの素通しも見つかった。guard は改行を区切りとして
  扱っておらず（区切りは `;`・`&&`・`||`・`|`・`&`・`(`・`)` だけ）、2 行目以降のコマンドが 1 行目の区切りの引数に混ざって、どの規則にも
  当たらなかった。`echo x` の次の行の `git add -A`・`git commit -a -m y`、heredoc の終端の次の行の `git commit -a -m y`、
  `bash <<'EOF'` の本文の `git add -A`（本文は bash が実行する）は、いずれも allow だった。
- 決定: 止める規則の前に、コマンドの前処理を 1 回だけ当てる。git・dev_server・memory・pipeline のどの規則も、前処理の後の文字列と区切りだけを
  読む。前処理は、行末の `\` の継続を 1 行にまとめ、引用符の外の改行を `;` と同じ区切りにし、引用符の外のコメントを落とす。
  heredoc（`<<` と `<<-`。終端の語は引用符つき・なし・`\` 付き）の本文は、受け手が本文を実行しないなら規則の対象から外す。受け手が
  シェルなど本文を実行するもの（bash・sh・zsh・dash・ksh・ash・fish・busybox・source・`.`・eval・ssh。sudo や docker exec を挟んだ形も含む）なら、
  本文を 1 行ずつコマンドとして残す。実行する受け手の一覧は 1 か所に持つ。止める規則そのものは緩めない。
- 理由と却下した案: 誤検知（本文の語が引数に混ざる）と素通し（2 行目以降が規則に当たらない）は、改行と heredoc を区切りとして扱わない
  同じ原因の表と裏なので、規則ごとに直さず、前処理を 1 つに置いて全規則が同じ文字列を読む形にした。受け手の判定は、区切りの語に
  一覧の語が在るかどうかで行う。`gh issue create --title sh` のように引数に `sh` とだけ書いた本文は、本文を残す側（誤検知の側）に
  倒れる。素通しの側には倒れない。`$(( a << 2 ))` の算術の左シフトは、`<<` の後ろを終端の語と読む誤りが残るが、guard の対象の
  コマンドでは稀なので扱わない。
- 出どころ: 2026-09-27。起票は Organizer で、改行を区切りにする直しを含める案は Organizer が了承した。

# guard の正規表現の設定は regex crate で読み、読めない形は当たらない扱いにする

- 症状（実測）: ユーザが設定の `[guard]` に書く正規表現（パイプラインの名前とパスの 2 つ）を読む手段が要る。Rust の標準ライブラリには
  正規表現が無く、依存に regex crate を足す。regex crate は後読み・先読み・後方参照を読めない。guard は道具を使うたびに
  起きる（timeout 10 秒）ので、起動の速さも測った（2026-10-01、`git add -A` を deny するまでの 20 回の平均）。release の build
  で 1.8 ミリ秒、debug の build で 7.8 ミリ秒だった（release の build は x86_64-unknown-linux-gnu で、配る musl の target ではない。
  どちらも bootstrap の分は含まない）。
- 決定: ユーザが `[guard]` に書く正規表現は regex crate で読み、読めない形（後読み・先読み・後方参照）は「当たらない」扱いにする。
  読めない形で hook を落とすと、コマンドが通ってしまうので、止めない側へ倒れる効き目は同じにする。読めない形があることは、
  点検（doctor）で知らせる。新しい項目は足さず、C06 の動作に含める。C06 は、パイプラインの 2 つの正規表現が Rust の regex で読めない
  とき、読めない正規表現の名前と直し方を出して動作を fail にする。
- 理由と却下した案: 読めない形を知らせる新しい点検の項目を足す案は、判定の変更にあたるので採らず、既存の C06 の動作に含めた。
  regex crate 以外の読み手（後読みなどを読めるもの）を使う案は、この決定の経過には書かれていない。依存は regex crate と serde_json
  だけで足りた。
- 出どころ: 2026-10-01。Organizer の判断（Worker の案を承認）。点検の側の実装は同日の Worker。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - guard が `git add -A` を deny するまでの時間（この clone で 20 回の平均。32 コアの WSL2・rust 1.98.1。toolchain は
    mise の既定の置き場）。release の build（x86_64-unknown-linux-gnu）で 1.8 ミリ秒、debug の build で 7.8 ミリ秒。どちらも
    bootstrap の `mise where` の分は含まない。派生の clone で bootstrap と `mise where` を含めた guard は 13〜20 ミリ秒
    （bootstrap が conf.d の固定のバージョンを `mise where` に渡す決定（[docs/decisions/sync.md / bootstrap は conf.d の固定のバージョンを mise where に渡す](./sync.md#bootstrap-は-confd-の固定のバージョンを-mise-where-に渡す)）の前の調査。v1.1.0 の Release の実行ファイル。
    固定だけの clone と、宣言した道具が全部入っている clone。同じ実行ファイルを直に起動すると 2.1 ミリ秒）。

# guard の判定表と doctor の C05 は、作業ツリーの途中の状態に依らない仮の clone で回す

- 症状（実測）: ハーネスのリポジトリで、main を merge して衝突を解いたあとの commit が、commit 前の検査（`check --harness`）を通らなかった。
  merge の途中（`MERGE_HEAD` が在る）の clone では、guard が pathspec の無い `git commit` を通す（merge の仕上げを止めないための判定）。
  guard の判定表と doctor の工程（C05 など）は、この clone そのものに guard を当てて回るので、merge の途中では「deny のはずが allow」で落ちた。
  2026-10-01（main 8b36025 の上）に観察され、回避として rebase で並べ直して commit していた（並べ直した途中の commit は 1 つずつ
  hook を通らない）。
- 決定: 判定表の汎用の行（Claude 用と Codex 用）と、doctor の C05 の汎用の探りを、`git init` しただけの仮の clone で回す。仮の clone には元の clone の
  設定を写し、git の環境変数は渡さない。guard が clone から読むのは、設定・merge などの途中の印・DB の持ち主の印の 3 つで、仮の clone は設定が
  同じで途中の印を持たないので、途中でない clone での判定は変わらない。ファイルの行・固有の行・持ち主の行・ルートと TOML の工程・C06 は、
  今までどおり作業ツリーに当てる。guard の判定そのものは変えない。判定表に対を足した。途中の印の無い clone では `git commit` が deny で、
  `MERGE_HEAD` の在る clone では allow であること（guard のふるまいの固定）と、`MERGE_HEAD` の在る clone から作った仮の clone では deny で、写した
  設定も効くこと（切り離しの固定）。衝突のある merge を実際に作って解いた clone で `check --harness` が 42 工程すべて通ることを確認した。
  tests/hook_guard.rs の判定表は、全部の行を一時の git の clone に当てていて、作業ツリーの状態に依らないので、直す所は無かった。点検が自分で壊れない形の
  考え方は
  [docs/development.md / doctor の点検を書く](../development.md#doctor-の点検を書く)にある。
- 理由と却下した案: 回避の rebase は、途中の commit が 1 つずつ hook を通らないので、検査を避けることになる。判定表を clone の状態に依らせない
  ことで、merge の途中の commit も検査を通る。派生リポジトリが回す固有の行は、設定と DB の持ち主の印に依る行を含みうるので、仮の clone に
  移すと結果が変わりうる。そのため作業ツリーに当てたままにした（別の Issue は切らなかった）。この結果、派生リポジトリが merge の
  途中で、pathspec の無い commit の行を書いた判定表を持つと、C07 が落ちうる。当時の派生の判定表には、その行は無かった。
- 出どころ: 2026-10-01。Worker の観察と案を、Organizer が承認した。

# hook の入力は serde_json で読めなければ pyjson の読み手で読み直す

- 症状（実測）: guard は、stdin の payload を serde_json で読み、読めなければ判定を出さずに通す。serde_json は、対の無い
  surrogate の escape（`\ud800` など）・NaN・Infinity・1e400 を拒むので、これらを含む payload は判定されなかった（2026-10-04、main 43d3260 で測った）。
  deny になるはずの command の末尾に ` # \ud800` を足すと、無出力（allow）。command は変えず別の欄に対の無い surrogate・NaN・1e400 を入れても
  allow。対になった surrogate（絵文字）なら deny。生じうるかは、Node 24 の `JSON.stringify` が対の無い surrogate を `\ud800` の escape で書く
  （実測）ので、Claude Code の tool_input の文字列に入れば hook の stdin はこの形になる。モデルの出力から実際に入るかは測っていない。
  NaN と Infinity は `JSON.stringify` が null にするので Claude Code からは来ない。Codex は Rust で書かれ、対の無い surrogate を持てない。
  同じ読み手の問題は、guard 以外の hook の入力の読みと、doctor の JSON の読み（C04・C11）にもあった。
- 決定: serde_json で読めたときはその値を使い、読めなかったときだけ pyjson の読み手で読み直して serde_json の値に変える。pyjson の
  読み手は、Python の `json.loads` が受け入れる範囲を基準にし、対の無い surrogate の escape・NaN・Infinity・負の Infinity・`1e400` のような
  f64 の範囲の外の数を受け入れる。変え方は次のとおり。対の無い surrogate は U+FFFD にする。数は、serde_json が自分で読んだときと同じ値にする
  （`-0` だけは `json.loads` と同じく整数の 0）。serde_json が持てない数（NaN・Infinity・負の Infinity・f64 の範囲の外）は、Python の
  表記の文字列にする。深さの上限（1,000）を足し、超えたら誤りにして、今までどおり判定せずに通す。呼ぶ所は、guard・guard 以外の hook の入力の
  読み・doctor の JSON の読みの 3 か所にそろえる。変えない契約は、空の stdin は判定せずに通す、`[]` は終了コード 1、UTF-8 でないバイト列と
  BOM 付きは通す、の 4 つ。判定の論理は変えない。判定表には、payload を文字列のまま stdin に渡す行を足した（落ちない例として同じ形の
  `git status` は allow）。
- 理由と却下した案: NaN などを null にせず文字列にしたのは、guard が tool_name を「偽なら Bash」として読むため。null にすると偽になり、
  Bash として判定して答えが変わる。文字列にすると Bash 以外のツールとして判定せずに通す（`json.loads` が NaN を真の数として返すのと同じ結果になる）。
  深さの上限を足したのは、pyjson の読み手が再帰で読み、深さの上限を持たなかったため（8 MB のスタックの thread で、debug の build は
  深さ 5,000 まで読め、10,000 でスタックを使い切って異常終了した。serde_json は深さ 128 を超えると読まない）。Python 3.12.3 の
  `json.loads` は深さ 9,997 まで読む。却下した案は 2 つ。読めない payload を deny に倒す案は、判定の module の外に deny の出どころを増やし（→
  [hooks.md / 操作を止めるフックは PreToolUse の guard だけ](../../src/agents_harness/docs/hooks.md#操作を止めるフックは-pretooluse-の-guard-だけ)に反する）、対の無い
  surrogate を含むだけの無害なコマンドも止め、空の stdin や hook の配線の不具合をすべてのツールの停止に変え、deny の理由に代わりに
  何を叩くかを書けない。pyjson の読み手を捨てて serde_json の標準の形に寄せる案は、並び・浮動小数の形・読み手の
  文面が変わり、単体テスト約 150 行と結合テスト 4 か所の書き直しが要り、利点が無いので採らない。直さないものは、浮動小数の最短の形の差
  （乱数のビット列 2,400,000 件のうち 565 件で違う。読み戻すと同じ倍精度で、ハーネスが作る値は違いの出る範囲に入らない）と、NaN・
  Infinity・4,300 桁を超える整数が届く経路が無いこと。`json.loads` と違うまま残るものは 2 つ。deny の理由が command の区切りを写すとき、
  対の無い surrogate は escape ではなく置換文字で出る（判定は同じ）。深さ 1,000 を超える payload は、`json.loads` なら深さ 9,997 まで
  読めるが、guard は判定せずに通す。
- 出どころ: 2026-10-04。Worker の調査と案を、Organizer が了承した。
- 追記（2026-12-29。docs/package.md から移した事実）: 深さの上限（1,000）は、pyjson の読み手を使う sync・check・doctor にも効く。判定表は
  crates/agents-harness/tests/hook_guard.rs の `raw_payload_rows`（payload を文字列のまま stdin に渡す。行は tests/guard_table の `RAW`）と、
  pyjson の `serde_value`・`load` の単体テスト（読み方と深さの上限の対）。

# guard の判定は I/O を持たず、作業ツリーの事実を判定の前に 1 か所で読む

- 症状（実測）: guard の git の規則の判定が、I/O を持っていた。git ディレクトリの探索（`.git` の存在とファイルの読み）・rebase や merge の
  途中かの判定・DB の持ち主の clone かの判定（git を起動し、持ち主の印のファイルを読む）の 3 か所。コメントは「git は起動しない」と
  書いていたが、持ち主の判定は起動していた。設計の規則（判定は I/O を持たない関数に閉じ、I/O は呼ぶ側に置く。
  [docs/architecture.md / crate の module の配置](../architecture.md#crate-の-module-の配置)）と食い違って
  いた。2026-10-06 の構造調査の報告で見つかった。
- 決定: 作業ツリーの事実（git ディレクトリ・持ち主の印・途中の状態）を、判定の前に 1 か所で読み、判定の入力に載せる。判定の関数は事実を
  引くだけで、I/O を持たない。事実を読む処理は専用の module 1 つに置き、判定の前に 1 回だけ呼ぶ。読めなかった形も別の値で持ち、どちら側へ
  倒すかは判定が決める。判定が見る条件と同じ条件のときだけ読むので、guard が毎回 git を起動することは無い。持ち主の判定の関数は dev_server の
  module に置く。deny の文面と判定の結果は変えない。事実の型を置く場所は、独立したファイルではなく、判定の共通の module にした。点検の
  T08 が「hook のソースはどれも文字列リテラルを持つ」前提で数えるので、文字列リテラルの無いファイルを足すと落ちるため。判定表の
  持ち主の行は、仮リポジトリで事実を作る形のままなので、hooks.md の「guard の判定表を回す」の記述は変えていない。
- 理由と却下した案: 利用者の判断は、判定を純粋にする側で直す（規則は変えない）こと。設計の規則を実装に合わせて緩める側（判定が I/O を
  持つことを認める）は採らなかった。判定を I/O を持たない形にすると、deny の文面と結果が変わらないことを、事実を手で組む単体テスト
  （途中の状態では通す・持ち主の印の 7 つの形・`-C` ごとの事実）で確認できる。
- 出どころ: 2026-10-06。利用者の判断（構造調査の報告を受けて）。実装は Worker、検収は Organizer。

# guard の件数の上限の規則は、読めない値・複数回の指定・飛ばすフラグの作り名を止め、書き忘れは上限が 0 でも止める

- 症状（実測）: 工程コマンドの件数の上限の規則（`[guard] max_items`・`limit_flags`・`[guard.required_limits]`・`[guard.skip_for_limit]`）に、
  止めるはずのコマンドが通る抜けと、設定の説明との食い違いがあった。判定の単体テストと判定表を足したときに見つかった。
  (1) `--limit 3 --limit 1000` は、最初の出現だけを見て通った。(2) `--limit 1e9`・`--limit 0x7fffffff`・`--limit=+500`・`--limit abc` は、
  ASCII の数字だけでない値は比べずに通った。工程コマンドが値をどう読むかは派生リポジトリによる（JavaScript の `Number("1e9")` は
  1,000,000,000）。(3) `[guard.skip_for_limit]` に項目が無い必須フラグは、コードが作った名前 `--skip-nothing` を飛ばすフラグとして
  受け付け、必須フラグを付けずに `--skip-nothing` を書くだけで通った。(4) `max_items = 0` のとき、設定の説明は「上限の規則は当たらない」と
  書いていたが、必須フラグの書き忘れは止まり、文面は「件数上限 0 以内で回す」「`--limit 0` を付けて」と出た。
- 決定: (1) 上限フラグ（`limit_flags`）の値は、全部の出現を確認する。(2) 値が ASCII の 10 進数の数字だけでないとき（空・指数・16 進・符号・
  小数・変数・次のフラグ）は、読み方が分からないので止める（fail closed）。`limit_value_exempt` のコマンドは今までどおり免除する。値の無い
  末尾のフラグは、今までどおり値の検査に当たらない。(3) 飛ばすフラグは `[guard.skip_for_limit]` に書いたものだけにする。項目が無い
  必須フラグには飛ばすフラグが無く、書き忘れれば止まる。(4) 必須フラグの書き忘れは `max_items` に依らず止める。`max_items = 0` で
  当たらないのは「上限を超える値」の規則だけで、設定の説明をそう直した。0 のときの文面は、件数を書かず「`<フラグ>` を付けて回す」と出す。
- 理由と却下した案: (1)(2)(3) は止めるコマンドの範囲が広がる。(2) で数字を読む形を増やし、指数・16 進を読んで比べる案は採らない。読み方は
  工程コマンドごとに違い、ここで合わせられないため。(4) の却下した案は、`max_items = 0` のとき必須フラグの確認も外す形（設定の説明を
  正とする案）。`max_items` を書かない（既定の 0）だけで別の規則が外れ、設定を消せば規則が緩む形になる（→
  [設定 / 設定ファイル](../../src/agents_harness/docs/configuration.md#設定ファイル)の「設定を消せば規則が緩む形にしない」）ので採らない。止めるコマンドの
  範囲を変えず、説明と文面を直す側にした。
- 出どころ: 2026-10-23。(1)(2)(3) はユーザの判断。(4) は Organizer の判断。案は Worker が出した。

# guard の deny の文面は、特定のリポジトリに固有の事情を書かず、固有の事情は [guard.docs] の行き先の文書に書く

- 症状（実測）: 2026-10-23（main 5b4f79c）に、`crates/agents-harness/src/hooks` を、あるリポジトリの事業と運用に固有の語で
  検索すると、deny の文面の 6 件に、ハーネスを入れたリポジトリの 1 つに固有の事情が書いてあった。工程コマンドの禁止フラグ・必須の上限フラグ・
  対象を絞るフラグの 2 件（そのリポジトリが処理する対象の種類と、外部の API の費用）、git で捨てることの禁止（過去に消えた件数と、
  そのリポジトリの復旧の手順の名前）、dev サーバの持ち主（そのリポジトリの状態を見るコマンドと管理の画面）。文面はどの派生リポジトリでも同じ形で出るので、その事情を持たない派生リポジトリでは、止めた理由として
  意味をなさなかった。英語の訳にも同じ趣旨の文があった。
- 決定: 文面は、どの派生リポジトリでも意味の通る理由だけを書く（処理済みの結果を捨ててやり直す・既定値は多くの件数で走る・既定の全区分を処理
  する・捨てた変更は git から戻せない・開発者自身のサーバと見分けが付かない）。リポジトリごとの事情は、新しい設定のキーを足さず、既にある
  行き先の仕組みで足す。deny の理由に添える行き先 `[guard.docs]`（工程の上限は `limits`、git で捨てる禁止と DB の持ち主は `db`、dev サーバは
  `dev`）が指す自分の文書に、固有の理由と手順（復旧の手順・管理画面の名前など）を書く。dev サーバと DB の持ち主には、文面に足す一言の
  `dev_hint`・`db_owner_hint` が既にある。判定（何を止めるか）は変えていない。
- 理由と却下した案: 行き先は、空なら文面から括弧ごと消え、書かなくても壊れない仕組みで、文面に足す文を設定の文字列にするより、読み手が
  文書で詳しく読める。却下した案は、固有の事情を設定の文字列で文面に差し込むキーを規則ごとに足す形。規則の数だけキーが増え、配る設定の
  雛形と訳が膨らむため採らない。doctor の T08 は ADR の番号の固有の値だけを見る。文面の固有の語を機械で止める検査は足していない。語の集合が
  リポジトリごとに違い、判定表が文面で照合しない（判定の種類だけで照合する）ため。
- 出どころ: 2026-10-23。Worker の案を、Organizer が検収した。

# guard は tmux のサーバとセッションを終わらせる形を、届く先が文字から言えるときだけ通す

- 症状（実測）: 2026-11-15 の 09:32（JST）に、ユーザの tmux のサーバが終わり、動いていた全部のセッションが終了した。Worker が、隔離した環境の片付けとして
  `TMUX_TMPDIR=<dir> tmux kill-server` を自分の pane の Bash に打ったためで、pane の中では環境変数 `TMUX` が `TMUX_TMPDIR` に勝ち、ユーザの
  サーバに届いた。隔離の手順（今の `docs/host-measurement.md`）にも `iso tmux kill-server` の行があり、同じ形を勧めていた。tmux 3.4（2026-11-15。ユーザの
  tmux の pane の中から、読むだけの操作と、`-S` で指した使い捨てのサーバだけで測った）で、届く先の決まり方は、`-S <path>` があればその path、
  無くて `-L <名前>` があれば `$TMUX_TMPDIR`（無ければ `/tmp`）の `tmux-<uid>/<名前>`、どちらも無ければ pane の中では `$TMUX` の socket、
  それも無ければ既定の `/tmp/tmux-<uid>/default`。`-L` は `$TMUX` に勝つ（存在しない名前を渡すと `error connecting to /tmp/tmux-1000/<名前>`）。
  空の `-S ""` は `no server running on` で終わり、既定のサーバへ落ちない。下位コマンドの名前は曖昧でない前置きで受け、`kill-ser` は kill-server と読まれる
  （`kill-se` は kill-server と kill-session の間で曖昧と言って失敗する）。guard が読むのは展開前の文字で、`-S "$SOCK"` の中身は分からない。
- 決定: 次の 2 つを、Bash のコマンドの文字から読んで deny する（`crates/agents-harness/src/hooks/guard/tmux_server.rs`）。抜け道 `AGENT_GUARD_OK=1` では外さない
  （人の許可があっても外れない側）。ユーザのサーバを終わらせたいときは、ユーザ本人が打つと文面に書く。
  (1) `-S` も `-L` も無い `tmux … kill-server` / `kill-session`。`TMUX_TMPDIR=<dir>` を前に付けた形、`iso`・`env -i`・`command`・`/usr/bin/tmux` の形を含む。
  届く先を文字から言えないため。(2) socket を明示していても、文字がユーザのものだと示す形。`-L default`、空の値、`/tmp/tmux-<uid>/` の直下の path
  （tmux の既定の socket の置き場）、変数 `$TMUX` を書いた値。通すのは、それ以外の `-S <path>` と `-L <名前>`。`TMUX_TMPDIR=$SOCK` で隔離したサーバの
  socket `$SOCK/tmux-<uid>/default` は直下ではないので通る（隔離の片付けの正しい形）。`-S` と `-L` が両方あるときは、tmux と同じく `-S` を見る。
  読む範囲は、`tmux` の語（名前でも path でも、包みの後ろでも）から後ろの 1 行。`;` でつないだ並びは全体を読む（`tmux list-sessions \; kill-server` は同じ
  サーバで走る。シェルは `\;` も `';'` も本物の `;` と同じ語にするので、見分けない）。範囲は `kill-server` と `kill-session`（曖昧でない前置き `kill-ser`・`kill-ses`
  以上の長さを含む）。`kill-window`・`kill-pane`・`respawn-pane -k`・`send-keys`・`run-shell` と、`pkill tmux` は入れない（対象を 1 つの window / pane に絞る
  操作は形が違い、Worker が通常の作業で打つ。`pkill` の同居は別の規則が持つ）。
- 理由と却下した案: 明示した形まで一律に止める案は採らない。使い捨てのサーバを片付ける正しい形（`tmux -S <socket> kill-server`）がなくなり、隔離の手順が成り立たない。
  環境変数 `TMUX` を guard が読んで、指す先と比べる案は採らない。判定は I/O をしない決まりで、環境で判定表の結果が変わる。このため、ユーザのサーバが `-L <名前>`
  で立てられているときの同じ名前の `-L`、変数に入れた先、`bash -c` の中は止められず、[止めるフックと止めないフック / guard が止めないコマンドの形](../../src/agents_harness/docs/hooks.md#guard-が止めないコマンドの形)の範囲として書いた。判定表は通す行として持つ。
  `/tmp/tmux-<uid>/` を含む path を一律に止める案も採らない。隔離したサーバの正しい socket（`$SOCK/tmux-<uid>/default`）まで止める。`harness stop`・`harness restart`・
  dashboard が打つ `kill-session` は、ハーネスの実行ファイルが子プロセスで打つので、エージェントの Bash の文字に `tmux` が現れず、この規則に当たらない。判定表に通す行として足した。
- 出どころ: 2026-11-15。ユーザの判断（ハーネスで制御する。文書だけの修正にしない）と、Organizer の判断（範囲の線、`-S` の path の線引きと `;` でつないだ並びを読むこと）。案と実装は Worker が行った。

# 流れが PR の形の Worker の clone から、既定のブランチへの push を止める

- 症状: `[tasks] flow = "pr"` の流れでは、Worker の成果は、branch への push と、Organizer が merge する PR を通って既定のブランチに届く。既定のブランチへの push を見る規則は無く（`git push` に当たるのは force push を確認する規則だけ）、サーバの側でも止められない（このリポジトリは private で、branch protection と rulesets の API が 403 を返す）。Worker が既定のブランチへ直接 push すると、レビューを通らずに入る。
- 決定: guard に、既定のブランチへの push を止める規則を足す。止めるのは、Worker の clone（`harness tasks` と同じ読み手で決める）で、その clone が commit した設定の `[tasks] flow` が `pr` のときだけ（クラウドのセッションは、[クラウドのセッションの規則](#クラウドのセッションからの既定のブランチへの-push-も流れが-pr-の形なら止める)が別に止める）。止める形は、refspec の行き先が既定のブランチになる push: 名前だけ・`<src>:<dst>`・`HEAD` と `HEAD:<dst>`・`refs/heads/<dst>`・先頭の `+`・削除（`--delete` と `:<dst>`）・`--all`・`--mirror`・refspec が無くて既定のブランチに居る素の `git push`。branch への push・tag の push（`--tags`・`refs/tags/...`・`tag <名前>`）・Organizer の clone からの push・流れが `push` の clone からの push は止めない。
  - 事実は、既存の作業ツリーの事実を読む module（`crates/agents-harness/src/hooks/guard/worktree.rs`）が、`git push` の区切りのときだけ、判定の前に 1 回読む。`git -C <dir>` があればその clone、無ければ呼び出しの cwd の clone を、`-C` のディレクトリを鍵に持つ。判定の関数は I/O を持たない。事実の型は `crates/agents-harness/src/hooks/guard/common.rs` に置く。
  - 読めない事実（役割・流れ・既定のブランチ）があれば止めない側に倒す。guard は事故を止める仕組みで、境界ではない。既定のブランチは `origin/HEAD`、無ければ `origin/main` か `origin/master` から決める。
  - 判定は deny（Codex も同じ）。PR の形の Worker が、自分の判断で既定のブランチへ push する正当な場面は無いので、確認でなく止める（人が許した push だけが、次の項の抜け道で通る）。文面は、PR を作る手順（branch を push して `gh pr create`）を言う（→ [guard の拒否の文は、次に実行するコマンドか、判断する人を書く](#guard-の拒否の文は次に実行するコマンドか判断する人を書く)）。ブランチの名前は文面に書かず「既定のブランチ」と書く。
  - 抜け道は増やさない。この規則は、pathspec の無い commit と同じ段に置いたので、既存の `AGENT_GUARD_OK=1` で外れる（この抜け道で通るのは、人が許した push だけ）。force push の規則（確認を求める。抜け道でも ask のまま）は変えない。
  - 流れが `pr` の clone で、`git push --force origin <branch>` の形は、今まで通り force push の規則が確認する。branch の追従は merge で行うので、この規則と衝突しない。
  - 2026-12-05 のユーザ決定で、force push の書き方（`--force`・`-f`・`-uf`・`--force-with-lease`・`+<ref>`）に関係なく、PR の形の Worker から既定のブランチへの force push は deny にする。force push の確認は、この規則の deny より後ろに置く。上の「force push の規則は変えない」は、branch への force push と、抜け道が deny を外した後の確認についてだけ当たる。
- 理由と却下した案: 流れの選択を設定に持ち、その設定の下で、Worker に既定のブランチへの直接 push という近道を残さない。
  - サーバの側で止める案: private のリポジトリでは API が使えない。
  - `ask` にする案: Codex は ask を扱えず deny になる。止める場面が 1 つで、確認を求める意味が無い。
  - 流れを作業ツリーの設定から読む案: 未 commit の編集で規則が外れる。commit した設定から読む（フェーズと同じ）。
  - 抜け道の無い規則にする案: 人が許した例外の push を止められなくなる。pathspec の無い commit と同じ側に置く。
- 確認（2026-11-25）: 判定の関数の単体試験が、落ちる例（上の形の全部）と落ちない例（branch・tag・help・別の branch・既定のブランチを決められない・事実を読んでいない・`-C` の鍵が違う）を対で持つ。`crates/agents-harness/tests/hook_guard.rs` が、実物の hook に、Worker の clone と Organizer の clone と流れが `push` の clone の同じ入力を渡して、止まる例と通る例を持つ。
- 出どころ: 2026-11-25。ユーザの決定（Worker の作業の流れを設定で選べるようにし、PR の形のとき既定のブランチへの直接 push を guard で止める）。決定の全体は [tasks.md](./tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ)。

# クラウドのセッションからの既定のブランチへの push も、流れが PR の形なら止める

- 症状（実測）: 2027-01-01、このリポジトリの実物のクラウドのセッション（commit 3b6e982、Claude Code 2.1.358。判定だけを調べ、push はしていない）で、`git push origin HEAD:main` に対して `hook guard` は何も出力せず終了コード 0 だった。クラウドのセッションはリポジトリを単独で clone するので、clone の並びから決める役割では Worker の clone と判定されず、[流れが PR の形の Worker の clone の規則](#流れが-pr-の形の-worker-の-clone-から既定のブランチへの-push-を止める)が当たらない。同じ日の確認で、セッションの credential には push の権限があり、このリポジトリの `main` の ruleset は削除と fast-forward でない push だけを禁じ、クラウドの GitHub の proxy は push 先の branch を制限しない（https://code.claude.com/docs/en/cloud-environments.md の「GitHub proxy」）。PR とレビューを経ずに commit が既定のブランチに入る。
- 決定: 環境変数 `CLAUDE_CODE_REMOTE` が `true` のセッションでは、HEAD に設定ファイル `.config/agent-harness.toml` を commit した clone で、commit した `[tasks] flow` が `push` でないとき（キーが無いファイルは、ほかの場所と同じく PR の形）、既定のブランチへの push を、Worker の clone と同じ形で止める。ファイルを commit していないリポジトリはどの流れでもないので、止めない。Worker の clone の規則は変えない。止める書き方・抜け道 `AGENT_GUARD_OK=1`・force push の扱いは、Worker の clone と同じである。
  - 環境変数は、clone の事実を読む module（`crates/agents-harness/src/hooks/guard/worktree.rs`）が読み、判定の関数は I/O を持たない。
  - 拒否の文面は別に持つ。クラウドのセッションでは `gh pr create` が失敗するので、`gh api` で PR を作る形を書く。
- 理由と却下した案:
  - 流れが `push` と書かれていない clone の全部を止める案: 「書かないときは PR の形」の読み方をそのまま当てると、ハーネスを使わない別のリポジトリ（セッションに付けた別のリポジトリ・使い捨ての clone）の `main` への push も止まる。
  - クラウドのセッションに Worker の役割を与える案: 役割は担当の記録と報告の形も決める。push を止めるのに要るのは、クラウドかどうかの 1 つの事実だけである。
  - 文面を 1 つにして両方のコマンドを並べる案: 読んだセッションで失敗するコマンドを含む。
  - サーバの側で PR を必須にする案: 設定はリポジトリの持ち主が行うもので、配布するハーネスから派生リポジトリに適用できない。
  - GitHub の API を通した push は、この規則の範囲外である。guard は事故を止める仕組みで、境界ではない。
- 確認（2027-01-01）: `crates/agents-harness/tests/hook_guard.rs` が、単独の clone に実物の hook を起動して、`CLAUDE_CODE_REMOTE=true` のときは Worker の clone と同じ表の行が止まり、変数が無いときと別の値のとき・流れが `push` の clone では通ることを対で持つ。境目は、キーの無い設定ファイルを commit した clone（止まる）と、ファイルを commit していない clone（通る）の対で持つ。PR を作る `gh api` の形とコメントの形は、`src/agents_harness/docs/multi-agent.md` を原本とし、拒否の文面と `fix-issue` の skill と seed の写しが食い違うと同じファイルのテストが失敗する。
- 出どころ: 2027-01-01。ユーザの決定（クラウドで Worker を 1 つ試す前に、この抜けを閉じる）。対象の範囲は Organizer の判断、形は Worker が決めた。

# スクリプト名を並べた設定は、スクリプトの位置に在るときだけ当てる

- 症状（実測）: 2026-11-28 の ある派生リポジトリの報告。`[guard] unmanaged_dev_scripts` に `dev` を並べた派生リポジトリで、サーバを起こさない測定のスクリプト（`bun <file>.ts webkit dev 320 longest`、`bun scripts/checks/withHeavySlot.ts <label> -- bash <script>.sh <out> dev`）が、「dev サーバは管理コマンド経由でだけ起動する」として止まった。`dev` はスクリプトの引数の 1 語だった。判定は、runner の区切りの 2 語目以降のどこかが並べた名前と一致すれば当てていた。`dev_owner_scripts` と `db_owner_claiming_scripts` も同じ形だった。
- 決定: 3 つの設定（`unmanaged_dev_scripts`・`dev_owner_scripts`・`db_owner_claiming_scripts`）の名前は、スクリプトの位置に在るときだけ当てる。判定は `crates/agents-harness/src/hooks/guard/dev_server.rs` の 1 つの関数 `invoked_script` が持つ。
  - スクリプトの位置: runner の後ろの、フラグでない最初の語が `run` か `run-script` なら、その次のフラグでない語。それ以外では、`bun`・`pnpm`・`yarn` の直後のフラグでない語（`bun dev`）。`mise run <名前>`・`node --run <名前>`・`node --run=<名前>` も同じ。ファイル（`bun x.ts`）・並べていないスクリプトの後ろの語は、その引数で、`node server.js` と `npm test` も当たらない。
  - 値を取るフラグ（`--filter`・`-F`・`--prefix`・`-C`・`--cwd`・`--dir`・`-w`・`--workspace`）は、次の語も飛ばす。`pnpm --filter web dev` と `npm --prefix web run dev` は止まる。一覧に無い値つきのフラグは、次の語をスクリプトと読む。これは既知の隙間で、足すなら `VALUE_FLAGS` に書く。
  - 包みの後ろ: スクリプトの位置の後ろの最初の `--` から後ろが、runner で始まるコマンド（`mise exec --` の後ろも）なら、別のコマンドとして同じ規則で読み直す。`bun scripts/w.ts label -- bun run dev` と `... -- npm run admin:build` は止まり、`... -- bash tmp/x/impl.sh out/impl-dev.txt dev`（`bash` は runner でない）は通る。包みのコマンドを見えなくしないため。
  - 読めない形は、今までの読み（区切りのどの位置でも、並べた名前に一致すれば当てる）に戻す。読めない形は、後ろの語をコマンドとして走らせる形（`npm exec`・`pnpm exec`・`pnpm dlx`・`yarn exec`・`x`・`npx <語>`・`bunx <語>`）、`workspace` の形（`yarn workspace web dev`）、`mise <語>`（`run`・`exec`・`x` 以外は、mise が語をタスク名と読む）。これらは、スクリプトの位置を読み切れず、読み違えると今まで止めていた起動が通るため、止める側へ倒す。通すのは、形を読めて、並べた名前がスクリプトの位置に無いときだけ。
  - deny の文面と判定する runner の一覧は変えない。
- 範囲外: `crates/agents-harness/src/hooks/guard/pipeline.rs` の `check_irreversible`（`irreversible_scripts`）は、同じ「どの位置でも一致」を保つ。外へ出る不可逆な操作の ask / deny を緩める判断は、別に決める。誤って ask になる側は、手間で済み、事故にならない。
- 理由と却下した案: 設定の名前を、ふつうの語（`dev`）でも並べられるようにしたまま、誤判定を無くす。
  - 名前の側（`dev:raw` のように語を限る）で避けさせる案は採らない。利用する側が名前を替えて通すことになり、Issue の症状（言い換えの強制）が残る。
  - ファイルの語より後ろだけを外す案は採らない。`bun x.ts webkit dev` は救えるが、ファイルを持たない `node --run` のようなスクリプトの形と、`pnpm --filter web dev` のようにスクリプトの前に引数が並ぶ形を区別できず、読めない形の扱いも決まらない。スクリプトの位置を読み、読めない形は今までの読みへ戻す案を採った。
- 確認: `crates/agents-harness/src/hooks/guard/dev_server.rs` の単体試験と、`crates/agents-harness/tests/guard_table/mod.rs` の `WORD_TOML` の行が、落ちる例（`npm run dev`・`bun dev`・`pnpm --filter web dev`・`mise exec -- bun run dev`・包みの後ろの `bun run dev`）と落ちない例（Issue の 2 例・`node server.js dev`・`npm test -- dev`・`node --run build dev`）を対で持つ。読めない形（`node --run dev`・`yarn workspace web dev`・`npm exec -- npm run dev`・`npx`・`pnpm exec`・`pnpm dlx`・`yarn exec`・`bunx`・`mise dev`）は、落ちる例として持つ。
- 出どころ: 2026-12-04。派生リポジトリの報告と、Organizer の判断（包みの後ろを読み直すこと・値を取るフラグの一覧・`irreversible_scripts` を外すこと）。

# 工程コマンドの規則は走らせる位置に在るときだけ当てる

- 症状（実測）: 2026-12-05 の派生リポジトリの報告。`[guard]` の工程コマンドの規則（必須の件数上限のフラグ・対象を絞るフラグ・`--force` 系）が、工程コマンドを走らせないコマンドを止めた。`mise exec -- bunx prettier --write cli/find-lead/run.ts`・`bunx eslint cli/find-lead/run.ts`・`node --check cli/find-lead/run.ts`・`git diff -- cli/write-article/run.ts`・`rg -n find-lead cli` のように、実装のファイルや名前を別の道具の引数に渡すだけで止まった。判定は、launcher で始まる区切りの 2 語目以降のどこかが名前の規則か実装パスの規則に当たれば、工程コマンドを走らせると見なしていた。
- 決定: 工程コマンドを走らせる位置に在る語だけを見る。判定は `crates/agents-harness/src/hooks/guard/pipeline_read.rs` の `read` と `command` が持つ。
  - 走らせる位置: `npm`・`pnpm`・`yarn`・`bun` の `run`・`run-script`・`rum`・`urn` の次の語（`pnpm --filter web run <名前>`）と、`run` を挟まない直後の語（`yarn <名前>`・`bun <ファイル>`）。`node <ファイル>`・`node --run <名前>`・`node --run=<名前>`・`tsx <ファイル>`（`tsx watch <ファイル>` も）。`npx`・`bunx`・`exec`・`x`・`dlx` の program の語。`mise run <名前>` と `mise <名前>`。`mise exec --` の後ろのコマンド。語は名前の規則でも実装パスの規則でも当たる。
  - launcher の後ろの launcher: 走らせる位置の語が launcher（`yarn tsx <ファイル>`・`pnpm node <ファイル>`・`bun tsx <ファイル>`・`bunx tsx <ファイル>`・`npm exec -- tsx <ファイル>`・`bun run tsx <ファイル>`）なら、その区切りをもう一度読む。
  - 何も走らせない道具: `prettier`・`eslint`・`biome`・`tsc`・`vitest`・`git`・`rg`・`grep`・`cat`・`wc` など `INERT_PROGRAMS` の一覧（引数をコマンドやファイルとして走らせない道具）。コマンドの位置（`mise exec --` の後ろ・`npx`・`bunx`・`exec`・`yarn`・`pnpm`・`bun` の program の位置・包みの後ろ）にこの一覧の道具が来て、名前にも実装パスにも当たらないときだけ、後ろの語を引数として通す。ファイル（拡張子 `.ts`・`.js`・`.sh` など）と、パッケージ管理の下位コマンド（`bun test`・`install`・`build` など `PACKAGE_SUBCOMMANDS`）も同じ。`node --check <ファイル>` は構文の検査だけで走らせない。
  - 一覧の道具の後ろ（ファイルの後ろも）に launcher が在る形は読めない形: 一覧の道具にも、渡されたコマンドを走らせる選択肢が在る（`git bisect run <コマンド>`・`git rebase --exec`・`git submodule foreach`・`rg --pre <コマンド>`）ので、一覧は「既定では語を走らせない道具」であり、「引数を決して走らせない道具」ではない。選択肢を 1 つずつ並べず、語の中に launcher が在れば今までの読みに戻す（`mise exec -- git bisect run bun <ファイル>`・`mise exec -- wrapper.sh bun <ファイル>` は止まる）。launcher が語に無い形（`git bisect log <ファイル>`）は通る。語に launcher の名前が在るだけの形（`rg node <ディレクトリ>`）も読めない形になるが、名前の規則にも実装パスの規則にも当たる語が無ければ通る。
  - 引用符で囲んだコマンドも同じ: 語が launcher を token の 1 つとして持つ文字列（先頭でなくてよい。`'cd app && bun <ファイル>'`・`'A=1 bun <ファイル>'`・`'time bun <ファイル>'`・`sh -c 'cd app; bun <ファイル>'`・`git submodule foreach 'cd x && bun <ファイル>'`。語は空白と `;`・`&`・`|`・括弧・引用符・バッククォートで区切って読むので、`'cd app&&bun <ファイル>'`・`'true;bun <ファイル>'`・`'echo x|bun <ファイル>'` も止まる）（`git rebase --exec 'bun <ファイル>'`・`--exec='bun <ファイル>'`・`git bisect run sh -c 'bun <ファイル>'`・`rg --pre 'bun <ファイル>'`・`wrapper.sh 'bun <ファイル>'`）なら、launcher が語に在る形として読めない形にする（`-x` と `=` で渡す形を含む）。launcher を持たない文字列（`git commit -m 'fix: tidy <ファイル>'`）は引数として通す。パスで書いた launcher（`'./node_modules/.bin/tsx <ファイル>'`・`'/usr/bin/env bun <ファイル>'`）は、パスの最後の区切りで読んで止める側に倒す。launcher で始まる文字列を引数に取る道具（`echo 'bun <ファイル>'`・`rg -n 'bun <ファイル>' docs`）は、止まることがある（何も走らせないので、止めても事故にならない側）。名前で指す文字列（`git rebase --exec 'npm run find-lead'`）と `git -c alias.x='!bun <ファイル>' x` は、今までも通っていた形で、既知の隙間として読まない。
  - バージョンつきの名前（`bunx prettier@3`・`tsx@latest`）は、`@` より前の名前で読む。スコープつきの `@biomejs/biome` は一覧に在る。一覧に無いスコープつきの名前は読めない形。
  - `pnpm lint <ファイル>`・`yarn lint <ファイル>`・`bun lint <ファイル>`（`run` の無い script）は、script か binary か分からないので読めない形になり止まる。`pnpm run lint <ファイル>` は script の位置なので通る。
  - 一覧に無い道具は読めない形: 後ろの語を走らせるか（`env`・`time`・`nohup`・`timeout`・`xargs`・`bash -c`・`cross-env`・`dotenv`・`nodemon --exec`・`concurrently`）、渡されたファイルを走らせるか（`ts-node`・`esno`・`vite-node`・`jiti`・`nodemon`）を、道具の一覧なしでは決められない。一覧に無い道具は止める側に倒す（読めない形に含める）。一覧に無い整形・検査の道具に実装のファイルを渡すと止まるので、足すなら `INERT_PROGRAMS` に書く。
  - 読めない形は、今までの読み（区切りのどの位置でも、名前の規則か実装パスの規則に当たれば当てる）に戻す。止める側へ倒すため。読めない形は、`PLAIN_FLAGS` にも値を取るフラグの一覧にも無いフラグ（次の語が値かプログラムか分からない）・`workspace`・`mise tasks`・`mise watch`・`--` の無い `mise exec`・一覧に無い道具。
  - 値を取るフラグの一覧: runner のフラグは `crates/agents-harness/src/hooks/guard/dev_server.rs` の `VALUE_FLAGS` を正本として読み、`crates/agents-harness/src/hooks/guard/pipeline_read.rs` は `node`・`tsx`・`npx` の分だけを `EXTRA_VALUE_FLAGS` に足す。
  - 包み: 走らせる位置の後ろの最初の `--` から後ろは、その語の引数として読む。ただし先頭が launcher なら包みの後ろのコマンドとして、一覧に無い道具なら読めない形として読む。フラグ・ファイル・名前の規則に当たる語・何も走らせない道具は引数として通す。
  - 通す形（script の中身を読まない既知の隙間）: script の位置の語が当たらないとき、その後ろの語は引数として通す。`npm run lint -- <ファイル>` が通ることと同じ形で、`npm start -- find-lead`・`npm run cli -- find-lead`・`npm run ts -- <ファイル>`・`npm run ts <ファイル>`・`node tools/run.js <ファイル>`・`bun tools/run.ts find-lead`・`bun run cli find-lead` も通る。script の中身が工程コマンドを走らせるときも通る。ハーネスは script の中身を読まない。これらは今までは止まっていた。
  - 変えないもの: 件数上限・対象を絞るフラグ・`--force` 系の判定、deny の文面、launcher の一覧。
- 範囲外: `check_irreversible`（`irreversible_scripts`）は、スクリプト名の設定のうち「どの位置でも一致」を保つ。誤って ask になる側は手間で済む。上の `crates/agents-harness/src/hooks/guard/dev_server.rs` の決定と同じ線引き。launcher の形を読む所は、`crates/agents-harness/src/hooks/guard/dev_server.rs` の `read_segment` とこの `read` の 2 つで、読める形の範囲が違う（1 つにまとめるのは別に決める）。`sh -c 'npm run find-lead'` のように launcher で始まらない区切りは、今までも当てていない。
- 理由と却下した案: 工程コマンドの規則は、既定値が事故の側に倒れた工程をフラグ無しで走らせないためにある。通す範囲を広げる誤りは、その事故を許すので、読めない形と一覧に無い道具を止める側に倒した。
  - ファイルの語より後ろだけを外す案は、`bunx tsx <ファイル>` のように program の後ろにファイルが来る形を区別できず採らない。
  - 「走らせる位置の語が launcher でなければ走らせない」とする案は採らない。`env`・`timeout`・`ts-node`・`cross-env` などが、後ろの語やファイルを走らせる。
  - 走らせる道具の一覧（`ts-node` など）を止める側に持つ案は採らない。一覧に無い道具が通り、事故を許す。何も走らせない道具の一覧を通す側に持ち、それ以外を止める案を採った。
  - 既存の `node --run=<名前>` は、トークンが `--run=<名前>` の形で名前の規則に当たらず通っていた。位置を読むので、今は止まる。
- 確認: `crates/agents-harness/src/hooks/guard/pipeline_read.rs` の単体試験と、`crates/agents-harness/tests/guard_table/mod.rs` の `PIPELINE_TOML` の行が、形ごとに、止まる行と、同じ形で別の道具にファイルや名前を渡すだけの通る行を対で持つ。対にした形は、`bun`・`npm run`・`bunx`・`npm exec`・`node`（値つきのフラグを挟む形・`--run=`）・`tsx watch`・`yarn`/`pnpm`/`bun` の後ろの launcher・`mise exec` の後ろの `env`・`timeout`・`bash -c`・`npx` の後ろの `cross-env`・`ts-node`・`run` の別名・包みの後ろ。読めない形の戻しの対は、読めないフラグ・`yarn workspace`・一覧に無い道具で、止まる行と（どこにも工程コマンドが無い）通る行を持つ。派生リポジトリの設定の写しで、届いた 2 つのコマンドの全文が、直す前に止まり、直した後に通ることと、走らせる形 119 件のうち 108 件が新旧とも止まり、変わった 8 件が、`node --run=<名前>`（通っていたものが止まる）と上の既知の隙間の 7 件だけであることを測った（2026-12-05、v2.50.2 と比較）。
- 出どころ: 2026-12-05。派生リポジトリの報告と、Organizer の指示（走らせる形は今までどおり止め、見分け方は Worker が決める）。

# guard は、制御構文の語・波括弧・否定・バッククォートの直後に書いたコマンドも、裸のコマンドと同じに読む

- 症状（実測）: 2026-12-05、公開済みの v2.51.0（v2.50.2 でも同じ）の `harness hook guard` に、コマンドの文字列だけを渡して測った。`git add -A`（deny）・`git commit -m x --no-verify`（deny）・`git push --force`（ask）が、`if true; then X; fi`・`if false; then :; else X; fi`・`for i in 1 2; do X; done`・`while true; do X; break; done`・`until false; do X; break; done`・`{ X; }`・`! X`・`` echo `X` ``・`f() { X; }; f` では通った。裸で書いた形・`true && X`・`( X )`・`echo $(X)`・予約語の後ろで改行した形は止まった。工程コマンドの規則と dev サーバの規則も同じだった。原因は、区切りが `;`・`&&`・`||`・`|`・`&`・`(`・`)` だけで、`then`・`else`・`do`・`{`・`!` が区切りの先頭の語として残り、コマンドの位置が 1 語ずれていたこと。バッククォートは区切りの記号に入っておらず、`echo` の引数の 1 語になっていた。`f()` の `()` は 1 語にまとまり、区切りに入っていなかった。
- 決定: 区切りの先頭から、`if`・`then`・`elif`・`else`・`while`・`until`・`do`・`{`・`!` を、続く限り落とす（`crates/agents-harness/src/hooks/guard/common.rs` の `segments`）。区切りの記号に `()` を足す。引用符の外のバッククォートは、前処理（`command_text`）が `$(` と `)` の形に書き換え、すでに読んでいる `$(X)` と同じ形にする。落とすのは区切りの先頭の語だけなので、引数の位置の語（`echo do`・`git commit -m 'then fix'`・`rg -n '! x' docs`）は変わらない。引用符で囲んだ語は 1 つの token で、`then` などと一致しない。
- 理由と却下した案: 規則ごとに読み方を足さず、全規則が読む区切りの側で直した（前処理を 1 つに置く、上の改行の決定と同じ線引き）。予約語を規則ごとの除外の一覧に足す案は、規則が増えるたびに漏れるので採らない。
- 範囲外: 変数に入れたコマンド・`eval`・`bash -c '…'` と引用符の中（二重引用符の中のバッククォートを含む）は、今までと同じく読まない。`guard` は事故になりやすい形を止める仕組みで、境界ではない。
- 確認: `crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC` に、3 つのコマンドを上の 12 の形に入れた止める行と、同じ形で対象でないコマンド（`for f in a b; do git add "$f"; done`・`if true; then git status; fi`・`{ echo x; }`）と予約語と同じ綴りの引数（`echo do`・`git commit -m 'then fix' -- a.md`・`rg -n '! x' docs`）の通る行を対で足した。`CONFIGURED` に、工程コマンドの規則と dev サーバの規則の、`then`・`do` の後ろの止める行と通る行を足した。
- 出どころ: 2026-12-05。Organizer が、先の工程コマンドの規則の直しの検収で、引用符の外の形を測って見つけた。

# guard は、空白なしで続く記号の後ろに書いたコマンドも、裸のコマンドと同じに読む

- 症状（実測）: 2026-12-05、公開済みの v2.51.0（v2.50.2 でも同じ）の `harness hook guard` に、コマンドの文字列だけを渡して測った。`git add -A`（deny）・`git push --force`（ask）が、`x=$(date); X`・`x=$(date);X`・`(true); X`・`(true)&& X`・`echo $(date)&&X`・`(true)|| X`・`echo $(date)| X`・`(sleep 1)& X`・`(( 1 )); X`・`echo $(echo $(date)); X`・`if (true); then X; fi`・`for ((i=0;i<1;i++)); do X; done`・`true &&(X)`・`true;(X)`・`true |(X)`・`true |& X`・`cat <(date); X` では通った。記号の間に空白を置いた `x=$(date) ; X` は止まった。このマシンの、このリポジトリと派生リポジトリの直近 80 個のセッションの記録にある別々の Bash のコマンド 28,499 件のうち、`)` の直後に `;`・`&&`・`||`・`|`・`&` が続くものは 4,889 件（17.2%。引用符の中のものも数えた粗い数）。原因は、語を区切る `crates/agents-harness/src/pyshlex.rs` が、空白なしで続く記号を 1 語にまとめること（`);`・`)&&`・`&&(`・`|&`）。`segments` の区切りの一覧（`;`・`&&`・`||`・`|`・`&`・`(`・`)`・`;;`・`()`）は 1 語ずつ照合するので、まとまった語が区切りにならず、その前後の語が 1 つの区切りに混ざった。
- 決定: 引用符の外の記号だけでできた語のうち、`<`・`>` を含まず、`(`・`)`・`;`・`&`・`|` だけでできたものを、すべて区切りとする（`crates/agents-harness/src/hooks/guard/common.rs` の `segments`）。lexer（`pyshlex::split_marked`）が、語ごとに「引用符の外の記号の語か」の印を返し、`segments` はその印が付いた語だけを区切りにする。引用符の中の `');'` は同じ文字列でも印が付かず、引数のままである。`<`・`>` を含む語（`>&`・`<(`・`&>`）は、リダイレクトとプロセス置換の印で、今までどおり区切りにしない。
- 理由と却下した案: lexer の語の切り方（Python の shlex と同じ）は変えず、区切りの側で直した。`pyshlex` を記号 1 文字ずつの語にする案は、`>&`・`&>`・`;;` が 1 語であることを前提にする規則と、Python と同じ答えを確かめる試験を壊すので採らない。文字列の置き換えで空白を足す前処理の案は、引用符の中の記号まで書き換えるので採らない。
- 範囲外: 変数に入れたコマンド・`eval`・`bash -c '…'` と引用符の中は、今までと同じく読まない。`guard` は事故になりやすい形を止める仕組みで、境界ではない。
- 確認: `crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC` に、3 つのコマンド（`git add -A`・`git commit -m x --no-verify`・`git push --force`）を上の 17 の形に入れた止める行と、同じ形で対象でないコマンド（`H=$(git rev-parse HEAD); git log -1 "$H"`・`(cd x && ls); git status`・`echo $(date)&&echo ok`・`true |& git status`・`for ((i=0;i<1;i++)); do git status; done`）と、引用符の中の記号（`echo ');' git add -A`・`echo '&&(' git add -A`・`git commit -m 'fix (a); b' -- a.md`）の通る行を対で足した。`CONFIGURED` に、工程コマンドの規則と dev サーバの規則の、`);`・`)&&` の後ろの止める行と通る行を足した。`segments` と `pyshlex` の単体試験が、同じ文字列の引用符の内外の対を持つ。
- 出どころ: 2026-12-05。Organizer が、先の制御構文の直しの検収で、`for ((…)); do X; done` が通る理由を調べて見つけた。

# guard は、包みのコマンドの後ろに書いたコマンドも、裸のコマンドと同じに読む

- 症状（実測）: 2026-12-05、公開済みの v2.50.2・v2.51.0 と v2.51.1 の tag の commit の `harness hook guard` に、コマンドの文字列だけを渡して測った。`git add -A`（deny）・`git commit --no-verify -m x`（deny）・`git push --force`（ask）が、`timeout 60 X`・`timeout -k 5 60 X`・`timeout --signal=KILL 60 X`・`nice X`・`nice -n 10 X`・`stdbuf -oL X`・`ionice -c3 X`・`setsid X`・`chrt -i 0 X`・`taskset -c 0 X`・`flock /tmp/l X`・`watch -n 5 X`・`xargs X` では通った。`nohup`・`time`・`env`・`command`・`exec`・`sudo` の後ろは止まった。工程コマンドの規則・dev サーバの規則・元に戻せない script の確認も同じ分かれ方をした。原因は、先頭の包みを落とす一覧 `PREFIXES` が、オプションも引数も持たない 6 語（`sudo`・`env`・`time`・`nohup`・`command`・`exec`）だけで、`timeout 60` のように引数を取る包みを読めず、区切りの先頭が包みの名前のまま残り、どの規則も先頭のコマンドを見られなかったこと。`mise exec --` の後ろの読みは別の所（`crates/agents-harness/src/hooks/guard/pipeline_read.rs` の `command` と `crates/agents-harness/src/hooks/guard/dev_server.rs` の `read_segment`）にあり、読む包みの範囲も違った。
- 決定: 包みを読む所を 1 つにする。`crates/agents-harness/src/hooks/guard/wrappers.rs` の `skip` が、包みの名前ごとの書き方（値を取るフラグ・コマンドの前の引数の数）を一覧 `SPECS` で持ち、包みとそのオプションと引数が占める語の数を返す。`crates/agents-harness/src/hooks/guard/common.rs` の `peel`（後の決定が `strip_prefixes` から置き換えた）が、環境変数の代入・`PREFIXES` の語と `skip` を、続く限り交互に落とす（`nohup timeout 60 nice -n 10 env A=1 X`）。`mise exec --` の後ろを読む `pipeline_read::command` と `dev_server::read_segment` も、先頭で同じ `peel`（後の決定が `strip_prefixes` から置き換えた）を通す。規則ごとに包みの読みを足さない。
  - 読む包み: `timeout`（`-k`・`-s`・`--kill-after`・`--signal` が値を取る。引数は秒数 1 つ）・`nice`・`ionice`・`stdbuf`・`setsid`・`chrt`（引数は優先度 1 つ）・`taskset`（`-c` か `--cpu-list` の値、無ければマスク 1 つ）・`flock`（引数はファイル 1 つ）・`watch`・`xargs`（`setpriv` は、後の決定「root のセッションには語で書く setpriv の形を案内し、guard は setpriv を包みとして読む」が足した）。選んだ基準は、実際の記録に出る頻度（Issue の数。`timeout`・`xargs`・`script`・`taskset`・`setsid`・`flock`）と、Issue の表にある形。
  - 一覧に無いフラグは、値を取らないフラグと読む。値を取るのに一覧に無いフラグを読み違えても、先頭に残るのはコマンドでない語で、どの規則にも当たらない。今まで通っていた形が、通るままになるだけで、止める形は増えない。
  - `flock <ファイル> -c '<文字列>'` のようにコマンドを 1 つの文字列で渡す形は、読まない（今までどおり通る）。`script -c '<文字列>'`（`-qfc`・`--command`・`--command=` も）は、`script` がその文字列をシェルで走らせるので、`segments` が文字列を別の区切りとして読む。`bash -c`・`sh -c`・`eval` の中は、今までどおり読まない。
  - `xargs`: 書いてある語だけで判定する。標準入力から足される引数は見えないが、足される引数がコマンドの規則を変えない形（`xargs git add -A`・`xargs git push --force`）は裸と同じに止める。足される引数が、規則の求める引数になりうる形（`git diff --cached --name-only | xargs git commit -F <ファイル> --` の pathspec）は、止めない。そのため `peel` は、`xargs` を落としたとき、足される引数の代わりの語 `<xargs>` を末尾に 1 つ置く。`… | xargs git add` は今までどおり通り、`xargs git add -A` は止まる（今までは通っていた。`GENERIC` の `git ls-files -z | xargs -0 git add -A` の行を、通すから止めるに変えた）。
  - `mise exec -- timeout 60 bun <ファイル>` のように `mise exec --` の後ろに書いた包みは、工程コマンドの規則では今までも止まっていた（読めない形で、区切りのどの位置でも当てる読みに戻っていた）。今は包みを落として読み、工程コマンドが読めればその規則で止める（同じ判定が、読めた形で出る）。包みを落とした後に何も走らせない形（`mise exec -- timeout 60 git diff <ファイル>`）は、今までどおり読めない形のままにして、止める側を保つ。dev サーバの規則では、`mise exec -- timeout 60 npm run dev` が、今までは通り、今は止まる。
- 理由と却下した案: 包みを規則ごとに読む案は、規則が増えるたびに漏れるので採らない（制御構文・空白なしの記号の決定と同じ線引き）。包みの一覧を持たず、先頭のコマンドが `PREFIXES` でなければ、後ろの語のどこかに当たれば止める案は、今通っている `timeout 600 cargo test` などの語が規則の名前に当たる場合に、誤って止める側に動くので採らない。`PREFIXES` の 6 語に `sudo -u <ユーザ>`・`time -p` のようなオプションを読ませる案は、この Issue の範囲外で、採らない（既知の隙間）。
- 範囲外: 包みの全部を数え上げることは求めない（`guard` は事故になりやすい形を止める仕組みで、境界ではない）。`sudo -u`・`env -u`・`time -p`・`nohup` の後ろのオプション・`parallel`・`doas`・`chroot` などは読まない。`check_irreversible` は今までどおり先頭のコマンドが RUNNERS のときだけ見るので、包みを落とした先頭が RUNNERS なら見る。
- 確認: `crates/agents-harness/src/hooks/guard/wrappers.rs` の単体試験（包みごとに、間のオプションと引数を飛ばして先頭に戻る形と、包みでない語・文字列でコマンドを渡す形を飛ばさない形の対）と、`crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC`（3 つのコマンド × 14 の包みの止める行・`script -c` の文字列・包みと同じ綴りの引数と対象でないコマンドの通る行）と `CONFIGURED`（工程コマンドの規則・dev サーバの規則・元に戻せない script の確認の、`mise exec --` の前と後の包みの止める行と通る行）。実際のコマンドでの測定は、PR に書く。
- 出どころ: 2026-12-05。Organizer が、v2.51.1 の tag の前の確認で、`timeout 60 bun <実装のファイル>` が通るのを見つけ、包みごとに測った。

# guard は、コマンドの行から走らせるコマンドを読む所を 1 つにし、git の規則は launcher・パス・前置きの後ろの git も同じに読む

- 症状（実測）: 2026-12-05、v2.50.2・v2.51.1 と 直前の修正（包みの後ろを読む）を入れた build に、コマンドの文字列だけを渡して測った。`git add -A`（deny）・パスを書かない `git commit`（deny）・`git push --force`（ask）が、`mise exec -- git …`・`/usr/bin/git …`・`/usr/bin/env git …`・`env -i git …`・`mise exec node@20 -- git …` では通った。force push は `--force`・`-f`・`--force-with-lease` の完全一致だけを見て、`+<ref>` と `-uf` のようにまとめた短いフラグは通った。原因は、コマンドの行を読む所が規則ごとに在り（git の規則は最初の語が `git` と完全に一致するかだけ、force push の読みは `crates/agents-harness/src/hooks/guard/pipeline.rs` と `crates/agents-harness/src/hooks/guard/git.rs` に別々）、直前の 3 つの修正がどれも「読んでいなかった形」を 1 つずつ足したものだったこと。
- 決定: 「この区切りは、どのコマンドを、どの引数で走らせるか」を読む所を `crates/agents-harness/src/hooks/guard/common.rs` の `peel` 1 つにする。1 回の走査で、環境変数の代入・前置き（`PREFIXES` と、包みとして `crates/agents-harness/src/hooks/guard/wrappers.rs` の `SPECS` に持つ `env`）・包み・`mise exec [道具…] --` を、続く限り落とす。語の判別は `wrappers::name`（パスなら最後の部分）を通るので、`/usr/bin/env`・`/usr/bin/timeout`・`/usr/bin/sudo` は裸と同じ。`env` は `-i`・`-u <名前>`・`-C <dir>` を読み、`-S <文字列>` は読まない。結果は 2 つの形で返す。
  - `program`: `mise exec --` まで落とした形。先頭が `git` か launcher の名前（パスなら最後の部分）なら、その名前にする（`/usr/bin/git` は `git`）。その他のパス（工程のファイルのパス）はそのまま。プログラムを名前で判別する規則は、全部これを読む: git の規則（`crates/agents-harness/src/hooks/guard/git.rs`）・`GIT_INDEX_FILE`・`cd` と git の複合・`pkill` の規則・保護するファイルの規則（`crates/agents-harness/src/hooks/guard/protected.rs`・`crates/agents-harness/src/hooks/guard/mise_pin.rs`）・作業ツリーの事実の読み（`crates/agents-harness/src/hooks/guard/worktree.rs`）。
  - `launched`: 最初の `mise exec --` で止めた形。コマンドをどう起動したかを問う規則だけが読む: 素の runner の規則（`mise exec -- npm test` を、素の `npm test` と区別する）・工程コマンドの規則と元に戻せない script の確認（launcher と script の組を読む）・dev サーバの規則。
  - 2 つの形は同じ走査の結果で、`launched` は `program` を最初の `mise exec --` で切ったもの。前置き・包み・launcher を足すときは `peel` に足し、両方に届く。名前で判別する規則を `launched` に読ませない（表の `GENERIC` の、各書き方の行が、読み違えた規則を落とす）。
- force push: 読みを `git::check_force_push` の 1 か所にした（`crates/agents-harness/src/hooks/guard/pipeline.rs` の一覧は無くした）。`--force`・`--force-with-lease[=…]`・`-f`・`f` を含むまとめた短いフラグ（`-uf`）のフラグの形と、`+` で始まる引数（`+main`・`+HEAD:main`）の refspec の形の、どれでも ask する。`+` は `git push` の引数だけを見る（`git add +x.md` は通る）。`--force-if-includes` は force を求めない（単独では）ので読まない。確認の位置は、既定のブランチへの push の deny より後ろの 1 か所で、書き方で分けない（2026-12-05 のユーザ決定: PR の形の Worker からの既定のブランチへの force push は、書き方に関係なく deny）。`git push --force origin main`・`-f origin main`・`-uf origin main`・`+main`・`+HEAD:main` は、PR の形の Worker の clone（既定のブランチに居るときも自分の branch に居るときも）で deny になる。抜け道がその deny を外した形と、既定のブランチの規則が当たらない形（Organizer の clone・push の形の clone）と、branch への force push（`--force origin issue-1`・`+issue-1`）は、ここで ask になる（抜け道では外れない）。この決定の前は、フラグの形が deny より前で ask になっていたので、`git push --force origin main` は PR の形の Worker の clone でも ask で、`+main` だけが deny だった。
- 判定表の `mise exec -- git commit -m '…<工程のファイル>…'`（通る）の行: この行は、工程の規則が commit のメッセージの中の名前で止めないことを確認する行で、git の規則が `mise exec --` の後ろを読まないことを決めたものではなかった。git の規則が読むようになるので、pathspec の無いこの commit は deny になる。行の目的を保つため、pathspec（工程のファイル。工程の規則は `--` の後ろの名前を読み飛ばす）を付けて通るままにし、pathspec の無い同じ commit は、git の規則の deny として別の行に足した。
- 範囲外: この決定は `git commit --no-verify` を止める規則を足さない。`git push origin :main`・`--delete`・`--mirror` は force として読まない。`bash -c '…'` の中は読まない。`sudo -u` などの前置きのオプションは読まない（`env` だけ読む）。`crates/agents-harness/src/hooks/guard/pipeline_read.rs` の `holds_launcher` と `crates/agents-harness/src/hooks/guard/command_text.rs` の `runs_body` は、引数の語・heredoc の受け手を読むもので、区切りが走らせるコマンドを読むものではないので、`peel` を通さない。
- 理由と却下した案: `mise exec --` を全部の規則で落とす案は、素の runner の規則が `mise exec -- npm test` を素の `npm test` と区別できなくなり、許している形を止めるので採らない。git の規則だけに `mise exec --` を足す案は、直前の 3 つの修正と同じ形（規則ごとの読み飛ばし）で、次の形でまた漏れるので採らない。
- 確認: `crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC`（git の各書き方の止める行と、`mise exec -- git status`・`/usr/bin/git log -1`・`git add +x.md`・引用符の中の文字列の通る行の対）と、`crates/agents-harness/src/hooks/guard/push.rs` の `a_force_push_is_asked_about_in_every_form`、`crates/agents-harness/src/hooks/guard/common.rs` の `peel` の単体試験。
- 出どころ: 2026-12-05 のコード全体の検査。

# root のセッションには語で書く setpriv の形を案内し、guard は setpriv を包みとして読む

- 症状（実測）: root で動くマシンでチェックと `git commit` を実行する形として、文書・クラウドのセッションの Worker の役割文・`harness cloud-check` の runner が、`capsh --drop=… -- -c '<コマンド>'` を使っていた。`capsh` は `--` の後ろを `/bin/bash` に渡すので、コマンドは `bash -c` の文字列になり、guard は読まない。裸では deny になる `git commit -a` と `git push --force origin main` が、この形の中では通った。2027-01-02、クラウドのセッションの Worker が見つけた。クラウドのセッションの PR の形では、既定のブランチへの push を止めるのも guard である。
- 決定: 案内する形を `setpriv --bounding-set=-dac_override,-dac_read_search --inh-caps=-dac_override,-dac_read_search -- <コマンド>` にする。コマンドは語で書く。`crates/agents-harness/src/hooks/guard/wrappers.rs` の `SPECS` に `setpriv` を足し、後ろのコマンドを他の包みと同じに読む。`harness cloud-check run` の runner も同じ引数を使い、`setpriv` がその引数で `true` を実行できないマシンでは、権限を落とさずに実行して、結果に `root-without-setpriv` と書く。root はプログラムを起動するときに inheritable と bounding の集合から権限を得るので、両方から外す。
- 理由と却下した案: 語で書くコマンドは、包みを読む 1 か所に足すだけで、全部の規則が単独で書いたときと同じに読む。文字列を読まないという決定は変わらない。
  - guard が `capsh … -- -c '<文字列>'` の中を読む案は採らない。`bash -c` を読まないという決定に、ハーネスが案内した 1 つの形だけの例外ができ、`capsh` の引数と bash の引数の 2 段を読むことになる。
  - 2 つのプログラムの有無（2027-01-02 の実測）: `capsh` は、`ubuntu:24.04`・`debian:bookworm-slim`・`alpine:3.20` のコンテナに無く、Ubuntu 24.04 の Linux のマシンとクラウドの環境にはある。`setpriv` は、`alpine:3.20` を含むこの 5 つのすべてにあり、Alpine の BusyBox のものだけが `--bounding-set` を受け付けない。
- 範囲外: Alpine のようなマシンで root のときの別の形は用意しない。そのままチェックを実行し、失敗したら報告する。`capsh` を使う人の入力は、今までどおり `bash -c` と同じに扱う。
- 確認: `crates/agents-harness/tests/hook_guard.rs` の `the_guard_reads_the_commands_behind_the_documented_form_for_root` が、`docs/development.md` の行から取った前置きで、止まる形と通る形の対を確認する。runner・`docs/development.md`・2 言語の役割文が同じ引数を持つことは、`crates/agents-harness/src/cloud_check/io/run.rs` の試験が確認する。
- 出どころ: 2027-01-02。クラウドのセッションの Worker の指摘。形の選択は Worker。

# guard は、commit 前の検査を飛ばす `git commit --no-verify` を止め、remote の branch を消す push と `--mirror` を force push と同じに確認する

- 症状（実測）: 2026-12-05、main 092ca6f3 と guard のコードが同じ build に、コマンドの文字列だけを渡して測った（何も実行していない）。`git commit --no-verify -m x -- a.md`・`git commit -n …`・`git push origin :issue-1`・`git push --delete origin issue-1`・`git push -d …`・`git push --mirror` は、Organizer の clone で通った。PR の形の Worker の clone（既定のブランチ）でも、`--no-verify` の commit と `:issue-1`・`--delete origin issue-1` は通った（既定のブランチ宛ての `:main`・`--delete origin main`・`--mirror` は、既定のブランチへの push の規則で止まった）。v2.51.1 のリリースノートは、止まる形の例に `git commit --no-verify` を挙げていたが、v2.51.2 のノートが、その規則は無いと訂正した。
- 決定（2026-12-05 のユーザ決定）:
  - `git commit` の `--no-verify`（短い形 `-n`、まとめた短いフラグの中の `n`: `-nm x`・`-sn` を含む）は deny。`crates/agents-harness/src/hooks/guard/git.rs` の `check_git_commit` に置き、読みは `commit_skips_hooks` の 1 か所。`--` より後ろ（pathspec）と、値を取るオプションの値（`-m 'x --no-verify'`・`-m -n`・`-F -n`・`-mn` のメッセージ `n`）は読まない。切るキーは `[git] forbid_no_verify`（自分のキー）。pathspec の規則と同じ段・同じ抜け道（`AGENT_GUARD_OK=1`）で動く。pathspec の無い commit の規則と同じく、人が許した実行は正当で、抜け道で外れる。
  - remote の branch を消す push（`git push <remote> :<branch>`・`+:<branch>`・`--delete`・`-d`・`d` を含むまとめた短いフラグ）と `git push --mirror` は ask。`crates/agents-harness/src/hooks/guard/push.rs` の `check_delete_push` に置き、読みは `push_deletes_or_mirrors` の 1 か所。位置は force push の確認と同じ（既定のブランチへの push の deny より後ろ。抜け道で外れない）。切るキーは `[git] forbid_delete_push`（自分のキーで、`forbid_force_push` では切れない）。Codex では確認を扱えないので、force push の確認と同じ扱いになる。PR の形の Worker から既定のブランチへの `:main`・`--delete origin main`・`--mirror` は、今までどおり deny が先に当たる。
  - 2 つの規則は、`peel`（`crates/agents-harness/src/hooks/guard/common.rs`）が返す `program` を読む。`mise exec -- git …`・`/usr/bin/git …`・`env -i git …`・`timeout 60 git …` と `git -C <dir> …` は、裸の形と同じに判定する。コマンドの行を読む所は増やしていない。
  - 規則ごとに自分のオン / オフのキーを `[git]` に足した（既定は true。`crates/agents-harness/src/config/paths.rs`・`crates/agents-harness/src/config/defaults.rs`）: `forbid_no_verify`（`--no-verify` の deny）と `forbid_delete_push`（削除と mirror の ask）。今の 4 つの付け方（`forbid_*`・`require_*`）に合わせた。`--no-verify` の規則は、pathspec の規則（`require_commit_pathspec`）と同じ関数に在るが、キーは別で、片方を切っても隣の規則は当たる（判定表の対）。設定の文書と seed（日本語・英語）と、`overview.md.seed` の表（2 行）に載せた。
- `-n` の測定: git 2.43.0 で `git commit -h` は `-n, --no-verify  bypass pre-commit and commit-msg hooks` を出し、`git push -h` は `-n, --[no-]dry-run  dry run` を出す。同じ `-n` が、`commit` では `--no-verify`、`push` では dry run で、別の下位コマンドでは別の意味を持ちうる。だから `-n` は `git commit` の引数だけで読み、`git push -n` と他の下位コマンドの `-n` は通す。`-n` が `commit` で `--no-verify` を意味することを、pre-commit hook の実行で確かめることはしていない（確かめるコマンド自体が、この規則で止まる）。
- 配置: git の規則が 300 行の限度を超えたので、`git push` の判定（既定のブランチへの push・force push・削除と mirror）を `crates/agents-harness/src/hooks/guard/push.rs` に分けた。コマンドの行を読む所は増やさず、分けた先も `git_subcommand` を通る。
- 理由と却下した案: 検査を飛ばす commit は、検査が落ちる変更を履歴に入れる。remote の branch の削除と mirror は、clone からは戻せず、force push と同じ「共有の状態を書き換える push」。
  - 削除と mirror を deny にする案: Organizer が merge の後に、残った branch を `git push origin --delete <branch>` で消す正当な実行が日常にある。確認（ask）にして、人が決める。
  - `--no-verify` を ask にする案: 検査を飛ばす commit に正当な場面はまれで、ユーザの決定は止める（deny）。人が許したときは抜け道で通す。
  - 既存のキー（`require_commit_pathspec`・`forbid_force_push`）で切る案: 設計が規則ごとにキーを持つ形を決めていて、キーの名前から読めない規則が切れ、後でキーを分けると切っていたリポジトリのふるまいが変わるので採らない。
- `-o` の値: `git push -odeploy origin issue-1` のように `-o` に値を続けて書いた形の `d` は削除と読まない（`-o` までを読む）。force push の規則が値の中の `f` を読むのは、今までどおり（この決定の範囲外）。確認の文面は branch と tag の両方を言う（`:refs/tags/<名前>`・`--delete <tag>` も確認になる）。
- 実際のコマンドでの測定（2026-12-06、Organizer が、コマンドの文字列だけを渡して測った。何も実行していない）: このリポジトリの transcript 99 本・コマンド 25,369 種類で、Organizer の役割も PR の形の Worker の役割も、判定が変わったのは 1 件（通る → deny。作業用のリポジトリでの `git -C <dir> … commit -q -n -m x -- a`。正しい検出）。派生リポジトリの直近 200 本・61,070 種類は 0 件。誤って止まる形・誤って確認が出る形は無し。remote の branch を消す push と `--mirror` は、どちらの transcript にも 1 件も無かった。
- 範囲外（記録だけ）: `git push --no-verify`（pre-push の hook を飛ばす）・`git -c core.hooksPath=…`・`git -c core.hooksPath=/dev/null`・`GIT_CONFIG_*` の環境変数・`git push --prune`・`git commit --no-verify` の省略形（`--no-ver`。git の引数の解析は一意な省略を受ける）・`--delete` の省略形（`--del`）・`bash -c '…'` の中は、この決定で止めない。guard は事故になりやすい形を止める仕組みで、境界ではない。
- 確認: `crates/agents-harness/src/hooks/guard/git.rs` の単体試験 `a_commit_that_skips_the_hooks_is_denied_in_every_form` と `crates/agents-harness/src/hooks/guard/push.rs` の単体試験 `a_push_that_deletes_or_mirrors_is_asked_about_in_every_form`（止める・確認する形と、メッセージの語・`--` の後ろ・値・`git push -n`・`git branch -d`・`git tag -d`・`git push --no-verify`・`--prune` の通る形の対）、`crates/agents-harness/tests/guard_table/mod.rs` の `GENERIC`（各書き方 × 2 つの規則と、通る形の対）、`crates/agents-harness/tests/hook_guard.rs` の push の表（PR の形の Worker の既定のブランチに居る・自分の branch に居る・抜け道・Organizer の clone・push の形の clone の 5 つの状況で、`--delete`・`:<branch>`・`-d`・`--mirror`）。`GENERIC` と TOML の表に、キーを切ったときの対（その規則だけが当たらず、隣の規則は当たる）を持つ。
- 出どころ: 2026-12-05。直前の guard の修正（git の規則が包みの後ろを読む形）のレビューで Organizer が測り、ユーザに聞いて得た決定（「止める規則を足す」「確認を出す」）。

# 公開しない名前を含む gh の書き込みは実行の前に止める

- 症状: 公開したリポジトリでは、エージェントが書く Issue・PR・コメント・release の文が、その時点で公開される。名前を照らす `private-names` は追跡するファイルだけを読むので、GitHub へ直接書く文には何も当たらない。
- 決定:
  - 設定 `[guard] private_names = true` のリポジトリで、GitHub へ文を送る `gh` のコマンドを、実行の前に名前の一覧（`private-names` と同じファイル）と照らす。一覧の無いマシンでは何も止めない。書き込みのコマンドの一覧は `crates/agents-harness/src/hooks/guard/publish/gh/spec.rs` と `crates/agents-harness/src/hooks/guard/publish/gh/api.rs`。一覧に無いコマンドは照らさない（読むコマンドは止まらない）。
  - 照らすのは、打ったコマンドの行の全体（heredoc の本文を含む）と、本文として渡すファイルの中身と、変数を埋めた後の文。ファイルは、同じ行の heredoc・`echo`・`printf`・`cat` が書くものと、行の中で値を与えた変数で書いたパスも読む。
  - 実行の前に読めない文は止める: 読めないコマンドの出力と、行で値を与えていない変数、決められないパス、行の中のほかのコマンドが書くファイル、行に無い標準入力、エディタと保存した下書き、今は読めない本文のファイル。
  - 名前になりえない出力は通す: `$(date …)`、行に書いた revision の `git rev-parse`（ハッシュか、行に書いた語そのものが出る。`--abbrev-ref` や `--show-toplevel` はブランチ名やパスが出るので通さない）。`$(pwd)` は `$PWD` と同じに、行のディレクトリとして照らす。
    本文のファイルを投稿の直前に `sed -i` で直す形はよく使うので、この 2 つを通す。上の 1,262 件のうち `sed -i` を含む行は 128 件で、`sed -i` の行に `$(date …)` があるものが 59 件、`$(git rev-parse …)` があるものが 6 件だった。
  - 「行の中のほかのコマンドが書くファイル」は、`>` と `tee` に加えて次のもの。読むだけのコマンド（一覧は `crates/agents-harness/src/hooks/guard/publish/resolve/rewrite.rs`）でないコマンドが引数に取るファイル（`cp`・`mv`・`install`・`ln`・`rsync` は書き先だけ）。`--body-file`・`--notes-file` の値は、どのコマンドでも読むだけなので数えない。
  - 行に書いた script（インタプリタの `-c`・`-e`・heredoc）は、書き込みがあるときだけ止める。ある場合は、script が名前を書いているファイルと、引数に取るファイルを数える。読むだけの script（長さや件数の確認）は通す。書き込みと見るのは、`.write(`・`.writelines(`・`write_text`・`write_bytes`・`writeFile`・`appendFile`・`createWriteStream`・`shutil.`・`os.rename(`・`os.replace(`・`inplace=`（`stdout`・`stderr` の `write` は除く）、書くモードを文字で渡す `open(…)`、`perl`・`ruby` の `-i`。shell の script は、ファイルに書く `>`（`2>&1` と `/dev/null` への向け先は除く）か、`cp`・`mv`・`tee` などの語か、`sed -i` を含むとき（一覧は `crates/agents-harness/src/hooks/guard/publish/resolve/rewrite/script.rs`）。script を別のファイルで渡すコマンド（`python3 gen.py --out body.md`）は中を読まないので、引数のファイルを数える。
  - `sed -i` は、ファイルの残りの中身を照らし、置き換える文と `-f` の script が行から読めれば通す。読めない変数か `$(…)` があれば止める。
  - `git push --no-verify` も止める。commit を確認する git の hook を飛ばすため。
  - commit のメッセージと作者のアドレスは、git の hook が確認する（→ [公開しない名前とアドレスは commit の時と push の前に git の hook が止める](checks.md#公開しない名前とアドレスは-commit-の時と-push-の前に-git-の-hook-が止める)）。
  - 抜け道（`AGENT_GUARD_OK=1`）では外れない。公開した文は取り消せない。語は文面に出さず、行と一覧の行番号だけを出す。
- 理由と却下した案:
  - `gh` を包む下位コマンドで書き込ませる案は採らない（→ [Worker の作業の流れは設定で選び、PR の形では gh を Organizer が直接打つ](tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ)）。
  - 読めない文を通す案: `--body "$(…)"` の形だけで照合を外せるので採らない。
  - コマンドの行の全体を照らすと、送らない語（パスの中の名前）でも止まる。2026-12-26 に、このリポジトリの保管した `gh` の書き込み 1,262 件（4000 バイトで切れた 48 件を除く）を、この端末の一覧で判定の実行ファイルに渡して測った。行の語で止まる 82 件のうち、パスか `owner/repo` の形の語の中だけで当たったものは 2 件だったので、行の全体を照らす。
  - 同じ 1,262 件を、当たる語の無い一覧で測ると、通るのは 1,082 件。読めないので止まるのは 65 件で、内訳は、本文のファイルを同じ行で書くもの 61 件（うち 60 件は `python3` の heredoc、1 件は `cp`）、`sed -i` が `gh` の出力を入れた変数を差し込むもの 2 件、引用しない heredoc の `$(…)` 1 件、`for` の変数から作るパス 1 件。ほかに 115 件は、以前のコマンドが書いた本文のファイルが今は無いので判定できなかった（打った時点ではファイルがある）。
  - `python3` の heredoc が本文を書く行は、止める。script がほかのファイルやコマンドから読む中身は行から分からず、公開した文は取り戻せない。`--body "$(…)"` を止めるのと同じ理由である。直し方は、script を先に単独の呼び出しで実行し、次の呼び出しで `gh … --body-file <パス>` を打つことで、増えるのは 1 回の呼び出しである（止まるのは設定をオンにしたリポジトリだけ）。インタプリタの script を通して範囲外に書く形は採らなかった。ほかのファイルの名前を本文へ写す script が通るためである。
- 範囲外: ブラウザ・`curl`・MCP の接続・`gh` 以外の道具・`bash -c` と script の中の `gh`・alias・extension・添付のファイルと画像と release の asset・一覧に無い名前は見ない。`gh` の書き込みのうち `workflow run -f`・`variable set`・`secret set`・`ssh-key add`・`gpg-key add`・`repo rename` は照らさない（公開する文として読まれる所に出ないか、引数の形が違う）。本文のファイルの書き換えのうち、行にパスを書かない形（script が自分で組み立てるパス、行にパスを書かずに本文を書く script のファイル、`patch < 差分`、`xargs` が渡すパス、ディレクトリを丸ごと写す形）、上に挙げた書き方でない script の書き込み（モードを変数で渡す `open`、`subprocess` が起動するコマンド）、`sed` の `r`・`R`・`e`・`w` の命令は見ない。一覧を置いていないマシン（クラウドのセッションを含む）では止まらない。
- 確認: `crates/agents-harness/src/hooks/guard/publish/tests.rs` の表（止める形・読めない形・通る形・読むコマンド・一覧の無いマシン）。
- 出どころ: 2026-12-26。公開の準備で、ユーザが公開後も公開のリポジトリで開発を続けると決めたことを受けた。実装は Worker、確認は Organizer。

# 複数の部分があるコマンドの拒否はどの部分も実行されていないと言う

- 症状（実測）: 2026-12-27、main 34f260f9。guard がコマンドを止めるとコマンドは全体が実行されないが、理由はそれを言わない。pathspec の無い
  commit の文面は「`-- <path>` を末尾に足すだけでよい」と言うので、止められた `git commit` の部分だけを打ち直すと、前にあった部分は実行されない
  ままになる。同じ日に 2 件起きた（本文のファイルを書く部分が抜けて commit が失敗した。文書の編集が抜けたまま、編集したと報告した）。
- 決定: Bash のコマンドが 2 つ以上の部分を持つとき、止めた理由の末尾に、どの部分も実行されていないことと、必要な部分も打ち直すことを足す。
  Claude の確認（ask）には、承認されなければどの部分も実行されない、と条件の形で足す（承認すると全体が実行されるため）。Codex の確認は deny に
  変わるので、deny の文を足す。足すのは `crates/agents-harness/src/hooks/guard/parts.rs` の 1 か所で、規則ごとの文面と判定は変えない。
  - 部分の数は、`command_text` を通した文字列を `segments` で分けた数（`peel` の前）で数える。環境変数の代入だけの部分も 1 つに数える。
    引用符の中の記号と、実行されない heredoc の本文は部分を増やさない。
  - `script -c '<文字列>'` は中の文字列も部分に数えるので、打ったコマンドが 1 つでも文が付く（内容は誤らない）。読めない構文は 0 個になり、
    文が付かない。
  - ファイルを書くツールと apply_patch の拒否、guard を起動できないときの bootstrap の deny には足さない（前者は部分を持つコマンドではなく、
    後者はコマンドを部分に分けて読まない）。
- 理由と却下した案: 規則ごとの文面に書く案は、規則を足すたびに書き漏れるので採らない。どの部分を止めたかまで言う案は、複合の規則（`cd` と git・
  `pkill`・公開しない名前）が位置を持たないので採らない。「全体を打ち直す」と書く案は、部分を分けて打つように言う規則の文面と食い違うので採らない。
- ホストが見せるもの: Claude Code は deny の理由をツールの結果（`PreToolUse:Bash hook error: <理由>`。2.1.339 から 2.1.358 の記録）で見せる。
  Codex は `Command blocked by PreToolUse hook: <理由>. Command: <コマンド>` で見せる（手元の 0.149.0 の記録）。Claude の ask の理由はユーザの
  確認の画面に出る。hooks の文書は、`-p` で答える人が居ないときは Claude がツールの結果で読むと書いている。人が確認を拒否した後に Claude が
  読むものは、測っていない。
- 確認: `crates/agents-harness/tests/hook_guard.rs` が、実物の hook に、文が付く形と付かない形の対を、日本語と英語の両方で渡す。
- 出どころ: 2026-12-27。Organizer が 2 件の報告から起票した。

# 派生に置くハーネスの説明の文書には、guard の規則の一覧を写さない

- 症状（実測）: 2026-12-27、main 1dfe4928。`docs/harness/overview.md` の seed（日本語と英語）の「機械が止めるもの」と次の節が、
  guard の判定と食い違っていた。表に無い規則（バージョンの固定への書き込み・ユーザの tmux のサーバに届きうる `kill-server` /
  `kill-session`・PR の形の Worker の clone からの既定のブランチへの push）があり、抜け道で外れる数と外れない数と `ask` の行の数が
  違い、`xargs` の後ろのコマンドは読まないと書いていた（実際は読んで止める）。規則を足す変更のとき、この写しを直すものが無かった。
- 決定: seed には、規則の一覧も件数も書かない。guard が何のためのものか、`deny` と `ask` の違い、例、状態を確認する手段
  （設定の雛形のコメントの行・`harness config get`・`harness guard-cases`・`harness doctor`）、hooks.md の節へのリンクだけを書く。
  抜け道で外れる規則と、止まらない形の全体も、hooks.md の節を指す。このファイルの「規則ごとに自分のオン / オフのキーを `[git]` に足した」
  にある、`overview.md.seed` の表への掲載は、この決定で無くなる。
- 理由と却下した案: 表を残し、判定と食い違うと落ちる検査で結ぶ案は採らない。判定の規則は呼び出しの並びで、表の行と対応させる名前の一覧が
  コードに無く、結ぶには一覧の定数と行ごとの対応の 2 つが要る。seed はリポジトリの持ち物で、ハーネスのバージョンアップでは変わらないので、
  seed の中の表は、ハーネスの側で結んでも、派生に置かれた写しが古くなる。

# guard の拒否の文は、次に実行するコマンドか、判断する人を書く

- 症状: `crates/agents-harness/src/hooks/guard/` の拒否の文には、何を代わりに実行するかが無いものと、guard を通る別の手段を示すもの（既定のブランチへの push の拒否が、
  設定の `[tasks] flow` を書き換える方法を書いていた）があった。事故の日付と件数を含む文は、派生リポジトリでは何も指さなかった。
- 決定: 拒否の文は、止める操作・理由・代わりに実行するコマンドを書く。代わりが無いときは、判断する人（ユーザか Organizer）を
  書く。設定を変えて通す方法と `AGENT_GUARD_OK` は書かない。事故の日付と件数は書かない。
- 経緯（文面から外した事実）: 2026-08-14 に、一時 index を使った commit で別のセッションのファイルが消え、再現も取れている。
  2026-08-19 に、pathspec の無い commit で別のセッションのステージしたファイルが混ざる事故が 2 件起きた。`cd` と
  `git merge` / `git push` をつないだコマンドが別のワーキングツリーで実行される事故は、複数回起きた。
- 理由と却下した案: 拒否の文を読むのは、作業を続けようとするエージェントである。通す方法を書くと、エージェントが自分で
  その方法を使う。却下した案: 設定や override の使い方を「ユーザに確認してから」の条件つきで書く形。確認を飛ばして使われうる。
- 出どころ: 2026-12-30。Issue の指示を受けて Worker が書き直した。

# guard-cases の -h に書かない、実行の仕組みと理由

- guard は、`guard-cases` を起動した実行ファイルの `hook guard`（Codex の行は `hook guard agent=codex`）で起動し、cwd を判定させる
  clone にする。ルートは cwd の clone から決まる。
- [[config]] と [[codex]] の行では、受け継いだ `CLAUDE_PROJECT_DIR` を外す。[[owner]] の行では、`CLAUDE_PROJECT_DIR` に
  一時リポジトリを指させる。
- `guard.name` が空のときや行が無いときに「実行した」とすると、固有の規則を確認したと誤って報告することになる。壊れた
  ファイルを 0 件で通さないのも同じ理由。
- `${guard.<キー>}` のキーは、`[guard]` に書く名前のまま。文字列の値は、そのまま入る。
- [[config]] と [[codex]] を実行する条件は、ハーネスのテーブルテストと同じ。[[owner]] は、行ごとに自分の TOML を持つので、
  常に実行する。
- ハーネスの共通の行は、ハーネスのリポジトリの `crates/agents-harness/tests/hook_guard.rs` の汎用の表にある。
- 理由と却下した案: `-h` は、使う人が行を書くのに要ることを持つ。起動の仕組みと、こうした理由は、行の書き方を変えないので
  ここに置く。却下した案: `-h` に残す形。読む量が増え、使う人の行動は変わらない。
- 出どころ: 2026-12-30。`-h` を短くするときに、ここへ移した。

# guard の判定は固有の値を持たず、値は設定に置き、空の設定はエラーにしない

- 症状: 全部のステージ、一時 index、pathspec の無い commit、`cd` との複合、`pkill` の同居、メモリの保存先、force push、`--no-verify`、remote の
  branch を削除する push は、どのリポジトリでも同じ事故の形である。何が「有料」で何が「不可逆」かはリポジトリごとに違う。固有の値が判定のコードに
  分散していると、別のリポジトリへ持っていくときに、どのファイルの何行目を書き換えるかを読み取る必要があり、書き換えの漏れは「拒否されると
  思っていたものが拒否されない」形で現れ、事故が起きるまで分からない。
- 決定: 判定のコードは固有の値を持たず、設定から読む。既定は全部空で、空の設定ではその値を使う規則が当たらない。
- 理由と却下した案: 却下した案は次の 2 つ。判定をリポジトリごとに書き直す形。同じ事故の形を何度も再発見することになる。空の設定をエラーにする形。空のままで
  汎用の規則だけが働く状態は、移植の途中として正常で、埋めていないことは doctor が `missing`（実装されていない）として報告する。
- 出どころ: 配布する文書の hooks.md から移した（2026-12-30）。
