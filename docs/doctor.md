# doctor の項目

[English](en/doctor.md#doctor-items)

`harness doctor` が点検する項目ごとに、内容（何を点検するか）と詳細を書く。詳細は、設定・実体・動作の 3 つの観点がそれぞれ何を確認し、項目の状態がどの条件で決まるか。項目は T・C・GH・H の 4 グループに分かれる。id の先頭の文字の意味は [docs/commands.md / doctor](./commands.md#doctor) にある。

# 読み方

- 判定の定義はコードにある。この文書は、コードを読む前に項目の内容を把握するための案内で、判定を決めない。項目の判定を変えるときは、同じ commit でこの文書の節も直す（`crates/agents-harness/src/agents/doctor/items.rs` の `ITEMS` のコメントにも書いてある。`TREE` のコメントには、重要度と親がこの文書の「位置づけ」の行にもあることを書いている）。
- 項目の id・名前・重要度・親は、単体テスト（`crates/agents-harness/src/agents/doctor/items.rs` の `tests`。`check --harness` のテストのステップが実行する）が `ITEMS` と `TREE` と比較する。項目の追加や削除、名前・重要度・親の変更がこの文書に反映されていなければ、commit の前にそのテストが失敗する。このテストが比較するのは、見出しと「位置づけ」の行だけ。設定・実体・動作の行は、条件を宣言している項目について、`harness doctor-doc`（`check --harness` の docs のレーンのステップ）が宣言と比較する。
- 観点ごとの結果（pass・fail・missing・確認しない）と、項目の状態（implemented・defect・partial・missing・disabled・skipped）の意味、観点を確認しないことにしてよい理由の定義は [src/agents_harness/docs/checks.md / doctor の観点と項目の状態](../src/agents_harness/docs/checks.md#doctor-の観点と項目の状態) にあり、ここには書き写さない。観点ごとの結果から状態が決まる規則も同じ文書にある。以下の「状態」の行は、その規則に加えて、項目ごとの例外（対象外になる条件、3 つの観点がすべて missing になる条件）を書く。
- `--json` の各行は、項目の参照先（`refs`）・親（`parent`）・重要度（`severity`）・状態（`state`）・条件（`conditions`）も持つ。skipped と disabled の行の `conditions` は空の配列。`-v` を付けても `--json` の出力は変わらず、`--local` は `--json` と併用できる。
- 重要度（必須・高・中・低）の意味と、親（この項目が結果を前提にする項目）の意味の定義は、`crates/agents-harness/src/agents/doctor/tree.rs` の `TREE` のコメントにある。出力は、親の下に子をインデントして並べる。
- 各項目の節は、次の行を持つ。
  - 位置づけ — 重要度と親。
  - 内容 — 点検の対象と、防いでいる問題。
  - 設定・実体・動作 — 3 つの観点がそれぞれ何を確認し、どの条件で pass・fail・missing・確認しないになるか。この 3 行（と、その下の入れ子の行）は `harness doctor-doc --write` が宣言から生成するので、手動で直さない。観点の下に、条件を 1 行ずつ並べる。1 行は、条件の id（`harness doctor --json` の `conditions` の `id` と同じ）、`harness doctor -v` が出力する文と同じ文、missing や確認しないになる場合の理由。`<名前>` は、その値が実行時にしか決まらないことを表す。「すべて pass する clone には出ない」は、テンプレートが置くファイルが無いときなど、一部の clone でだけ出る条件。「ハーネスのリポジトリでだけ出る」「派生リポジトリでだけ出る」は、その形の clone の行にだけある条件（もう一方の形では作らない）。観点の結果は条件から決まる: fail の条件が 1 つでもあれば fail、無ければ missing の条件が 1 つでもあれば missing、無ければ確認しない条件が 1 つでもあれば確認しない、すべて pass なら pass。「常に pass」は、コードがその観点に直接 pass を設定していて、実行して確認する観測がほかに無いことを表す。
  - 状態 — 観点の結果から決まる状態のほかに、skipped・disabled・missing になる条件と、その他の例外。
  - 次にすること — 出力する作業。書く必要のある項目にだけある。
  - ソース — その項目を点検するソースのパス。
- implemented でも disabled・skipped でもない項目（defect・partial・missing）の行の下には、「次にすること」「概要」（機能のレジストリの行）「ソース」（点検する関数の場所）「導入方法」（設定や導入を書いた文書の節）を出力する。`harness doctor -v` は、確認しない観点の理由と、skipped の行を追加する。implemented の項目には、`-v` を付けても「概要」「ソース」「導入方法」は付かない。この文書がそれを補う。
- 多くの項目は、clone の形（ハーネスのリポジトリか、ハーネスを入れた派生リポジトリか）で点検する内容が変わる。派生リポジトリの clone は package の形の clone と呼び、固定したバージョンの実行ファイルが bootstrap を経由してフックを起動する。
- 外部のプロセスを待つ時間には上限がある。
  - `common::run` で起動するもの（git や `harness docs` など）は 60 秒で、終了しなければタイムアウトとして返す。
  - タイムアウトは、起動できなかった場合や、子プロセスが終了コード 127 で終了した場合とは区別する（終了コードはどれも 127）。
  - タイムアウトした項目は、そのプロセスに依存する観点を確認しないにして、理由にプロセスと秒数を出力する。マシンの負荷で結果が変わるので、fail にも defect にもせず、次にすることも出力しない。`--json` の evidence には `timedOut: true` が入る。
  - タイムアウトと関係なく見つかった指摘（混ざった一覧や、欠けたテンプレートのファイルなど）は、そのまま数える。項目ごとの扱いは、項目の節の「状態」に書く。
  - T14 はどの観点も git の index を読むので、確認できる観点が 1 つも残らず、defect にする。確認した観点が 1 つも無い行は doctor の誤りとして defect にする規則のとおりで、T03 も同じ行を指摘し、doctor の終了コードは 1 になる。
  - 上限が 60 秒でないもの: Node のチェッカー（C16〜C19）は 120 秒、`gh run list`（GH-token）と `gh repo view`・`gh api`（GH）は 20 秒、C08 の mise の探索は 30 秒、C31 の mise は 60 秒、T13 の `mise latest` は 10 秒、H の起動は 120 秒。C03 の frontmatter のチェッカーは、子プロセスでなく同じプロセスの中で実行する。
- commit 前のチェック `harness check` のステップは、この文書の対象に含めない。

# 項目ごとの内容と詳細

項目は id の先頭の文字で 4 グループに分ける。グループの中は id の順に並べ、項目ごとに `###` の見出し（id と名前）を置く。

## T グループ（ハーネス自身の整合）

ハーネスが配布した設定・文書・チェッカーが、ハーネス自身の決まりと食い違っていないかを点検する項目。コードは `crates/agents-harness/src/agents/doctor/t/` の下に、項目ごとに 1 ファイルある。T04 だけは C16〜C19 と同じ関数が返すので `crates/agents-harness/src/agents/doctor/node.rs` にある（T04 の条件と行は `crates/agents-harness/src/agents/doctor/node/t04.rs`）。

### T01 作業・ログ・設定のディレクトリ

- 位置づけ: 重要度 1（必須）、親 なし
- 内容: `log/`・`tmp/`・`.config/` があり、`log/` と `tmp/` の中のファイルを git が無視し、設定ファイル `.config/agent-harness.toml` を git が追跡しているか。`log/` はセッションが編集したファイルの記録（と実行時に書くログ）、`tmp/` は作業用のファイル、`.config/` は設定ファイルの保存先。どれかが欠けると、ほかの多くの項目が正しく動かない。
- 設定:
  - `log.exists` — log/ ディレクトリがある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `tmp.exists` — tmp/ ディレクトリがある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `.config.exists` — .config/ ディレクトリがある
  - `log.ignored` — log/ の中のファイルを git が無視する。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `tmp.ignored` — tmp/ の中のファイルを git が無視する。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `config.tracked` — .config/agent-harness.toml を git が追跡している。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `absent_seed.configured` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 実体:
  - `log.is_dir` — log/ ディレクトリがある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `tmp.is_dir` — tmp/ ディレクトリがある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `.config.is_dir` — .config/ ディレクトリがある
  - `absent_seed.installed` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 動作:
  - `invocation.same_as_configured` — 「設定」と同じ条件（実行して確認するものは無い）
  - `absent_seed.invocation` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 状態:
  - 3 つが pass なら implemented。fail があれば defect。
  - テンプレートが置くファイル（`log/.gitkeep`・`tmp/.gitkeep`・`.gitignore`・設定ファイル）がこの clone に無いことだけが原因なら、missing。3 つに `absent_seed` の条件が足されて 3 つとも missing になり、ファイルを置く方法が次にすることに出る。確認できた条件の結果は変わらない。
  - ディレクトリ `.config/` が無いときは、上の扱いにせず defect。
  - git が 60 秒以内に終了しないときは、追跡していない・無視していないとは数えず、その観点を確認しない。ほかに指摘が無ければ、設定と動作が「確認しない」になる。
  - ファイル `log/.gitkeep` と `tmp/.gitkeep` を追跡しているかは、`--json` の evidence にだけ出る。
- 次にすること: 満たしていない条件ごとに 1 文を出力し、満たしている条件の作業は出力しない。作業は、ディレクトリを作る、`.gitignore` に行を足す、`.config/` を作って設定ファイルを置き追跡する、設定ファイルを置いて追跡する、の 4 つ。
- ソース: `crates/agents-harness/src/agents/doctor/t/t01.rs`

### T02 設定ファイル（TOML）の読み込み

- 位置づけ: 重要度 1（必須）、親 T01
- 内容: `.config/agent-harness.toml` が読めて、harness が知らないキーが無いか。綴りを間違えたキーを黙って既定値で扱うと、書いた設定が適用されないことに気付けない。
- 設定:
  - `settings.exists` — .config/agent-harness.toml がある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `settings.tracked` — .config/agent-harness.toml を git が追跡している。確認しない: ファイルが無い ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 実体:
  - `settings.loader_warning` — 設定を読み込んだとき、警告が出ない。確認しない: 読み込む設定ファイルが無く、読み込みの警告を確認する対象が無い（既定値で動いている）
- 動作:
  - `settings.unknown_keys` — harness が知らないキーが無い。確認しない: 読み込む設定ファイルが無く、知らないキーと書けないキーを確認する対象が無い（既定値で動いている）
  - `settings.unmapped_keys` — 既定値があるキーは、すべて TOML に書ける。確認しない: 読み込む設定ファイルが無く、知らないキーと書けないキーを確認する対象が無い（既定値で動いている）
- 状態:
  - 3 つが pass なら implemented。fail があれば defect。
  - 設定ファイルが無く、init が置くテンプレートのファイルが欠けているだけなら、missing。設定が missing で、実体と動作は確認しない（既定値で動くので、読むものが無い）。
  - 設定ファイルが無く、テンプレートのファイルの欠けと見なせないときは、設定と実体が fail。
  - コードの既定値にあるのに TOML で書けないキーがあれば、設定ファイルの有無にかかわらず動作が fail。テンプレートのファイルの欠けのときは、動作を確認しない。
  - ファイルがあり、`git ls-files` がタイムアウトしたときは、追跡していないとは数えず、`settings.tracked` を確認しない。次にすることに、ファイルを置いて追跡する作業は出ない。
  - ファイルが無ければ、`git ls-files` がタイムアウトしても fail。
- ソース: `crates/agents-harness/src/agents/doctor/t/t02.rs`

### T03 doctor 自身の整合性

- 位置づけ: 重要度 3（中）、親 なし
- 内容: doctor の結果から、読んだ人が次の行動を判断できるか。fail の観点に次にすることが無い、missing の観点に次にすることが無い、確認しない観点に理由が無い、のどれかがあると、何をすればよいかが分からない。ほかのすべての項目の行（T12 の行を含む）を受け取って点検するので、ほかの項目の後、最後に実行する。人向けの出力では、`TREE` の位置に表示する。
- 点検する問題: 次の問題が 1 つも無ければ 3 つの観点がすべて pass、1 つでもあればすべて fail。問題の種類ごとの条件は、設定の観点に並ぶ。
  - 項目の id が重複している。
  - fail の観点があるのに、次にすることが無い。
  - missing の観点があるのに、次にすることが無い。
  - 確認しない観点があるのに、確認しない理由（evidence の `notCheckedHere`）が無い。
  - disabled か skipped の項目に理由が無い。
  - 確認した観点が 1 つも無い項目がある。その行がタイムアウト（evidence の `timedOut`）に当たるときは、実装の誤りとは言わず、外部のプロセスがタイムアウトしたので確認した観点が無いことと、再実行することを、別の文で出力する（evidence は `noCheckedCellTimedOut`。タイムアウトでない行は `noCheckedCell`）。どちらも T03 は fail で、確認した観点が無い行を defect にする規則は変わらない。
  - implemented の項目に、ユーザに作業を求める文がある。動いているものを改善するための注を持ってよい項目（`crates/agents-harness/src/agents/doctor/t/t03.rs` の `NOTE_ITEMS`）は除く。
  - 観点の条件の誤り（`harness doctor -v` が出力する条件）。項目の宣言（`crates/agents-harness/src/agents/doctor/conditions/registry.rs` の `registered()` に登録したもの）に無い条件がある、対象の項目に条件が無い（例外で停止した行は数えない）、項目の中で条件の id が重複している、観点の結果がその観点の条件から決まる結果と違う。
  - disabled と skipped の行は、理由が無いかだけを点検する。
- 設定:
  - `ids.unique` — 項目の id が重複していない
  - `fail.has_remediation` — fail の観点がある項目には、次にすることがある
  - `missing.has_next_step` — missing の観点がある項目には、次にすることがある
  - `unchecked.has_reason` — 確認しない観点には、理由（evidence の notCheckedHere）がある
  - `out_of_scope.has_reason` — 対象外の項目（disabled・skipped）には、理由がある
  - `checked_cell.exists` — 確認した観点が 1 つも無い項目が無い（タイムアウトの行を除く）
  - `checked_cell.timed_out` — 外部のプロセスのタイムアウトで、確認した観点が 1 つも無くなった項目が無い
  - `implemented.no_task` — implemented の項目の次にすることは、ユーザに作業を求めない（注を持てる項目を除く）
  - `conditions.declared` — 条件は、その項目の宣言にある
  - `conditions.present` — 対象の項目には条件がある（例外で停止した行を除く）
  - `conditions.ids_unique` — 項目の中で条件の id が重複していない
  - `conditions.cells_agree` — 観点の結果が、その観点の条件から決まる結果と一致する
- 実体:
  - `installed.same_as_configured` — 「設定」と同じ条件（3 つは同じ結果になる）
- 動作:
  - `invocation.same_as_configured` — 「設定」と同じ条件（3 つは同じ結果になる）
- 状態: pass なら implemented、問題があれば defect。問題の一覧は次にすることに出る。
- ソース: `crates/agents-harness/src/agents/doctor/t/t03.rs`

### T04 [node] checks の名前

- 位置づけ: 重要度 2（高）、親 T05
- 内容: `[node] checks` に書いた名前と、`[node.commands]` に登録した名前が、同梱の Node のチェッカー（exports・cycles・mocks・deps）の名前か。綴りを間違えた名前のチェッカーが、知らせなく実行されないのを防ぐ。
- 行が出る条件: `[node] checks` に知らない名前があるか、`[node.commands]` に知らない名前・空の値・文字列でない値があるときだけ、行を出力する。どれも無ければ、T04 の行は画面にも `--json` にも出ない（書いたチェッカーは C16〜C19 の側が実行する）。
- 設定:
  - `checks.known` — [node] checks に書いた名前が、すべて同梱のチェッカーの名前である（exports・cycles・mocks・deps）
  - `commands.known` — [node.commands] の名前がすべて同梱のチェッカーの名前で、値が空でない文字列である
- 実体:
  - `installed.same_as_configured` — 「設定」と同じ条件（3 つは同じ結果になる）
- 動作:
  - `invocation.same_as_configured` — 「設定」と同じ条件（3 つは同じ結果になる）
- 状態: 行が出れば defect で、3 つの観点がすべて fail。点検するのは、`[node] checks` の知らない名前と、`[node.commands]` の知らない名前・空のコマンド・文字列でない値。直すと行は出なくなる。
- ソース: `crates/agents-harness/src/agents/doctor/node.rs`（`check_node_checks` が C16〜C19 と同時に返す）、条件と行は `crates/agents-harness/src/agents/doctor/node/t04.rs`

### T05 チェッカーと package.fragment.json の整合性

- 位置づけ: 重要度 2（高）、親 なし
- 内容: Node のチェッカーの実体・`src/agents_harness/package.fragment.json` の scripts・サブコマンドの対応表・`[node] checks` の名前がそろっているか。どれかがずれると、設定に書いたチェックが起動しない。ハーネスのリポジトリで点検する項目で、package の形の clone ではこれらが package の中にあるので skipped。
- 設定:
  - `places.intact` — Node のツールのディレクトリがそろっている（一部だけが無い状態でも、[node] enabled = true なのに無い状態でもない）（ハーネスのリポジトリでだけ出る）
  - `fragment.readable` — package.fragment.json が読める（ハーネスのリポジトリでだけ出る）
- 実体:
  - `installed.same_as_configured` — 「設定」の条件をすべて満たしている（満たさなければ、チェッカーの条件は確認しない）（ハーネスのリポジトリでだけ出る）
  - `exports.checker.file` — チェッカー exports のファイルがある（ハーネスのリポジトリでだけ出る）
  - `cycles.checker.file` — チェッカー cycles のファイルがある（ハーネスのリポジトリでだけ出る）
  - `mocks.checker.file` — チェッカー mocks のファイルがある（ハーネスのリポジトリでだけ出る）
  - `deps.checker.file` — チェッカー deps のファイルがある（ハーネスのリポジトリでだけ出る）
  - `exports.script.declared` — package.fragment.json に check:exports のスクリプトがある（ハーネスのリポジトリでだけ出る）
  - `cycles.script.declared` — package.fragment.json に check:cycles のスクリプトがある（ハーネスのリポジトリでだけ出る）
  - `mocks.script.declared` — package.fragment.json に check:mocks のスクリプトがある（ハーネスのリポジトリでだけ出る）
  - `deps.script.declared` — package.fragment.json に check:deps のスクリプトがある（ハーネスのリポジトリでだけ出る）
  - `exports.script.calls` — package.fragment.json の check:exports がサブコマンド（.agents/harness/bin/bootstrap exports）を呼び出している（ハーネスのリポジトリでだけ出る）。確認しない: package.fragment.json に check:<名前> が無いので、確認していない
  - `cycles.script.calls` — package.fragment.json の check:cycles がサブコマンド（.agents/harness/bin/bootstrap cycles）を呼び出している（ハーネスのリポジトリでだけ出る）。確認しない: package.fragment.json に check:<名前> が無いので、確認していない
  - `mocks.script.calls` — package.fragment.json の check:mocks がサブコマンド（.agents/harness/bin/bootstrap mocks）を呼び出している（ハーネスのリポジトリでだけ出る）。確認しない: package.fragment.json に check:<名前> が無いので、確認していない
  - `deps.script.calls` — package.fragment.json の check:deps がサブコマンド（.agents/harness/bin/bootstrap deps）を呼び出している（ハーネスのリポジトリでだけ出る）。確認しない: package.fragment.json に check:<名前> が無いので、確認していない
  - `exports.table.points` — サブコマンド exports の対応表の行き先が、チェッカーである（ハーネスのリポジトリでだけ出る）
  - `cycles.table.points` — サブコマンド cycles の対応表の行き先が、チェッカーである（ハーネスのリポジトリでだけ出る）
  - `mocks.table.points` — サブコマンド mocks の対応表の行き先が、チェッカーである（ハーネスのリポジトリでだけ出る）
  - `deps.table.points` — サブコマンド deps の対応表の行き先が、チェッカーである（ハーネスのリポジトリでだけ出る）
  - `<名前>.checks.known` — [node] checks の <名前> に対応するチェッカーがある（名前 ごとに 1 つ）（ハーネスのリポジトリでだけ出る）
- 動作:
  - `invocation.same_as_installed` — 「実体」と同じ条件（チェッカー自体は実行しない）（ハーネスのリポジトリでだけ出る）
- 状態:
  - implemented か defect。
  - 実体と動作は同じ条件で決まり、不整合が 1 つも無ければ pass、あれば fail。
  - fragment が読めないとき、Node のツールのディレクトリが一部だけ無いとき、`[node] enabled = true` なのにツールが無いときは、3 つの観点がすべて fail。設定の `places.intact` か `fragment.readable` が fail になり、実体と動作はそれに合わせる。チェッカーごとの条件は、先に進めないので行に並べない。
  - Node のツールのディレクトリが全部無く、`[node] enabled = true` でもなければ skipped。理由は、使わないので削除した clone であること。
  - テンプレートが置くファイル（seed）のうち、この clone に無いものは、欠けと数えない。
- ソース: `crates/agents-harness/src/agents/doctor/t/t05.rs`

### T06 文書の記法

- 位置づけ: 重要度 3（中）、親 C21
- 内容: 追跡している `.md` が、使ってよい 6 つの記法だけを使っているか。チェッカー（`harness markup`）を doctor の中で同じ範囲に適用して、実行できるかと結果を点検する。判定はチェッカーが行う。
- 点検の対象: 追跡している `.md` から `[docs.markup_exempt]` と `[docs.markup_exempt_dirs]` を除いたもの（配布したファイルも対象にしない）。対象の一覧はチェッカーが使う一覧と同じで、T06 は選び直さない。そのため ASCII でない名前も、除外の表に書いた名前と一致し、evidence の `targets` はチェッカーが読む件数と一致する。一覧を取得する時間の上限も、チェッカーと同じ 15 秒。設定と実体は、チェッカーが実行ファイルに組み込まれているので、確認するものが無く常に pass。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）
- 動作:
  - `markup.exit_zero` — `harness markup` と同じチェックを実行し、終了コードが 0 になる。確認しない: <プロセス> が 15 秒以内に終了しなかったので、確認していない（doctor は 15 秒より長い処理を待たない）
- 状態:
  - pass なら implemented、fail なら defect。
  - 設定が `[docs] enabled = false` なら disabled。
  - 追跡している `.md` から除外の表に書いたものを除いて 1 つも残らなければ skipped。`git ls-files` が失敗して一覧が空になったときも同じ。
  - 配布したファイルはこの判定では除かない。配布したファイルだけが残るときはチェッカーを実行し、対象が 0 件で pass になる。
  - コマンド `git ls-files` がタイムアウトしたときは、`.md` が無いとは言えないので skipped にせず、チェッカーも実行しない。動作は確認しないになり、項目は implemented。
- 次にすること: `harness markup` を実行して記法を直すことと、直さないファイルを `[docs.markup_exempt]` に書く行を出力する。指摘のあるファイルがディレクトリの中にあるときは、`[docs.markup_exempt_dirs]` にディレクトリを書く行も出力する。
- ソース: `crates/agents-harness/src/agents/doctor/t/t06.rs`

### T07 文書の定期精査（指摘があっても失敗にしない）

- 位置づけ: 重要度 4（低）、親 C21
- 内容: 削除した識別子への言及などを調べる定期精査（`harness claims`）が実行できるか。件数では判定しない。定期精査の結果のうち commit を止めるのは識別子の指摘だけで、doctor は commit を止める形では実行しない。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）
- 動作:
  - `claims.counted_docs` — 定期精査（`harness claims`）の対象の .md が 1 件以上ある
- 状態: pass なら implemented、fail なら defect。`[docs] enabled = false` なら disabled。ハーネスのリポジトリ以外で、対象の `.md` が 0 件なら skipped。
- ソース: `crates/agents-harness/src/agents/doctor/t/t07.rs`

### T08 deny のメッセージに固有の値が無い

- 位置づけ: 重要度 3（中）、親 C04-claude
- 内容: guard が返す deny / ask のメッセージに、ハーネスのリポジトリの ADR 番号が直接書かれていないか。派生リポジトリでは、その番号は何も指さない。
- 点検の対象: 実体は、同梱のフックの本体にある文字列リテラルの一覧を読めたか。ハーネスのリポジトリでは実行中の実行ファイルの一覧を読み、package の形の clone では固定したバージョンの実行ファイルに一覧を出力させて読む。1 件も読めなければ fail。動作は、読んだメッセージに `ADR` と 4 桁の番号の組み合わせが無ければ pass、あれば fail。対象は、フックの本体の文字列リテラルと、そのメッセージの同梱した訳。コメントと doc コメントは対象にしない（文書のチェックが読む）。実体が fail のときは、対象が無いので動作を確認しない。設定は、確認するものが無く常に pass。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `hook_table.read` — 同梱したフックの本体の文字列リテラルの一覧を 1 件以上読める。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 動作:
  - `deny.no_adr_number` — 読めた文面に、`ADR` と 4 桁の番号の組み合わせが無い。確認しない: フックの本体の文字列の一覧を読めないので、確認する対象が無い（「実体」が fail のため） ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態: implemented か defect。固定したバージョンの `__hooks literals` がタイムアウトしたときは、実体と動作を確認しない（読めないとも、該当が無いとも数えない）。
- ソース: `crates/agents-harness/src/agents/doctor/t/t08.rs`

### T09 配布する設定ファイルのコメントにある既定値

- 位置づけ: 重要度 3（中）、親 T02
- 内容: ハーネスが配布する設定ファイルは、すべての行をコメントにして既定値を示す。そのコメントの値がコードの既定値と同じか、コードに既定値があるのにコメントの行が無いキーが無いか。ずれると、読んだユーザが誤った既定値を前提にする。
- 点検の対象: 設定ファイルを読めるか、コメントを外した行がテーブルごとに TOML として読めるか、コメントの値がコードの既定値と一致するか。行やテーブルの見出しが無いだけのキーは問題にせず、追加する行を注として次にすることに出力する。
- 設定:
  - `config.readable` — 配布する設定ファイル（.config/agent-harness.toml）があり、読める。missing: <パス> が無い（配布する形は、全行をコメントにした設定ファイル）
  - `declined.configured.fixed` — この観点で確認するものは無い（常に pass）（設定の単位 config を断った clone でだけ出る）
- 実体:
  - `installed.file_ready` — 配布する設定ファイルを読める（読めなければ、コメントの行は確認しない）。確認しない: <パス> が無いので、コメントの既定値を比較する対象が無い
  - `commented.parses` — コメントを外した行が、テーブルごとに TOML として読める
  - `declined.installed.fixed` — この観点で確認するものは無い（常に pass）（設定の単位 config を断った clone でだけ出る）
- 動作:
  - `invocation.commented_ready` — 配布する設定ファイルのコメントの行を TOML として読める（読めなければ、既定値と比較しない）。確認しない: <パス> が無いので、コメントの既定値を比較する対象が無い
  - `defaults.agree` — コメントの値が、コードの既定値と一致する
  - `declined.no_default_copy` — コメントを外して書いたキーに、コードの既定値と同じ値のものが無い（設定の単位 config を断った clone でだけ出る）
- 状態:
  - 3 つが pass なら implemented（行が無いキーの注が付くことがある）。fail があれば defect。
  - 設定ファイルが無ければ、missing。設定が missing で、実体と動作は確認しない。
  - ファイルがあるのに読めなければ、3 つともに fail。
- 設定の単位 `config` を断った clone: 配布する形を使わないので、コメントとコードの比較はしない。コメントを外して書いたキーの値がコードの既定値と同じものがあるときだけ、動作が fail。`[language] repository` は既定値と同じでも書く決まりなので除く。設定ファイルが無い・読めない・TOML でないときは 3 つとも pass で、T02 が報告する。型が違う値のあるセクションは、既定値との比較をしない（T02 が報告する）。
- ソース: `crates/agents-harness/src/agents/doctor/t/t09.rs`

### T10 ハーネスと派生リポジトリのファイルの境界

- 位置づけ: 重要度 3（中）、親 なし
- 内容: ハーネスが配布したファイルと、派生リポジトリが管理するファイルの境界が保たれているか。点検する内容は clone の形で変わる。
- 点検の対象: ハーネスのリポジトリ（配布元）は、境界の一覧（テンプレートのマニフェスト）を読めるかだけを点検する。配布したファイルとの一致は点検しない（マニフェストと同梱のファイルの食い違いは `template-ledger --check` が調べる）。package の形の clone は、固定のファイルにある配布したファイルの一覧、配布するファイルが必ず含む種類（bootstrap を含む）、固定したバージョンを起動できるか、配布した bootstrap の `sync --check` を点検する。固定したバージョンを起動できないときと、bootstrap が無いときは、動作を確認しない。
- 設定:
  - `harness.ledger.readable` — 境界の一覧（テンプレートのマニフェスト）があり、読める（ハーネスのリポジトリでだけ出る）
  - `pin.delivered` — バージョンの固定のファイル（.agents/harness/harness-pin.toml）に、配布したファイルの一覧（delivered）がある（派生リポジトリでだけ出る）
- 実体:
  - `harness.installed.fixed` — この観点で確認するものは無い（常に pass）（ハーネスのリポジトリでだけ出る）
  - `required.present` — 配布するファイルに必ず含まれる種類（bootstrap を含む）が clone にある（派生リポジトリでだけ出る）
  - `install.launchable` — 固定したバージョンの実行ファイルを起動できる（派生リポジトリでだけ出る）
- 動作:
  - `harness.sync.compared` — 配布したファイルが固定したバージョンと一致する（ハーネスのリポジトリでだけ出る）。確認しない: ハーネスのリポジトリは配布元なので、配布したファイルとの一致は点検しない
  - `sync.check_exit_zero` — 配布した bootstrap の `sync --check` が終了コード 0 になる（派生リポジトリでだけ出る）。確認しない: 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ <理由> ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態: implemented か defect。ハーネスのリポジトリでは、動作は確認しない。package の形で `sync --check` がタイムアウトしたときは、動作を確認しない（食い違いと数えない）。
- ソース: `crates/agents-harness/src/agents/doctor/t/t10.rs`

### T12 機能のレジストリとこの clone の食い違い

- 位置づけ: 重要度 3（中）、親 なし
- 内容: ハーネスの機能のレジストリ（`src/agents_harness/harness-features.toml`）が、この clone のファイルと doctor の項目に合っているか。レジストリは、機能ごとに、管理するファイル・点検する doctor の項目・前提のツールを書く。ハーネスのリポジトリだけにあるので、package の形の clone では skipped。ほかの項目の行を受け取って点検するので、T03 より前で、ほかの項目より後に実行する。人向けの出力では、`TREE` の位置に表示する。
- 点検の対象: レジストリがあって読め、機能が 1 つ以上書かれているか。同じ id を持つ機能が複数無いか。レジストリがハーネスの管理するファイルとして書いたファイルがすべてあるか（テンプレートが置くファイルがこの clone に無いのは問題にせず、evidence に記録する）。レジストリに書いた doctor の項目の id がすべて存在し、存在する doctor の項目がどれもいずれかの機能に書かれているか。
- 設定:
  - `registry.read.configured` — 機能のレジストリ（src/agents_harness/harness-features.toml）があり、読めて、機能が 1 つ以上ある（ハーネスのリポジトリでだけ出る）
  - `ids.unique` — レジストリの機能の id は、それぞれ 1 つの機能だけが持つ（ハーネスのリポジトリでだけ出る）
- 実体:
  - `registry.read.installed` — 機能のレジストリ（src/agents_harness/harness-features.toml）があり、読めて、機能が 1 つ以上ある（ハーネスのリポジトリでだけ出る）
  - `files.exist` — レジストリがハーネスの管理するファイルとして挙げたファイルが、すべて存在する（ハーネスのリポジトリでだけ出る）
- 動作:
  - `registry.read.invocation` — 機能のレジストリ（src/agents_harness/harness-features.toml）があり、読めて、機能が 1 つ以上ある（ハーネスのリポジトリでだけ出る）
  - `items.resolve` — レジストリに書いた doctor の項目の id が、すべて存在する（ハーネスのリポジトリでだけ出る）
  - `items.claimed` — 存在する doctor の項目は、どれもいずれかの機能に書かれている（ハーネスのリポジトリでだけ出る）
- 状態: implemented か defect。点検の方法（doctor の項目もテーブルテストも）を持たない機能は問題にせず、注として次にすることに出力する。レジストリが無い・読めない・機能が 1 つも無いときは、比較する相手が無いので 3 つとも fail。
- ソース: `crates/agents-harness/src/agents/doctor/t/t12.rs`

### T13 ハーネスのバージョンの遅れ（最新の Release との差）

- 位置づけ: 重要度 4（低）、親 なし
- 内容: package の形の clone で、固定したバージョンが最新の Release か、インストールされているか、名前で実行する `harness` が固定したバージョンを起動するか。ハーネスのリポジトリは配布元でバージョンを固定しないので skipped。
- 設定:
  - `pinned` — .config/mise/conf.d/agents-harness.toml に github:Vaduz/agents-harness のバージョンが固定されている（派生リポジトリでだけ出る）
  - `latest` — 固定したバージョンが最新の Release である（minimum_release_age で隠れた Release も含めて取得する）（派生リポジトリでだけ出る）。確認しない: 固定したバージョンが無い（pinned が fail）ので、最新の Release と比較していない ／ 最新の Release が分からない（<理由>） ／ minimum_release_age で隠れている新しい Release <バージョン> がある（公開されたばかりである）ので、固定したバージョンが最新とは言えない
- 実体:
  - `installed` — 固定したバージョンがインストールされていて、そのディレクトリに harness の実行ファイルがある（派生リポジトリでだけ出る）。確認しない: 固定したバージョンが無い（「設定」が fail）ので、インストールされているかも起動するかも確認していない
- 動作:
  - `bin_paths.provided` — clone の中の mise bin-paths が、github:Vaduz/agents-harness の harness を返す（派生リポジトリでだけ出る）。確認しない: 固定したバージョンが無い（「設定」が fail）ので、インストールされているかも起動するかも確認していない ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ mise bin-paths を実行できない（<理由>）
  - `bin_paths.only_pinned` — mise bin-paths が返す harness は、固定したバージョンのディレクトリのものだけである（派生リポジトリでだけ出る）。確認しない: 固定したバージョンが無い（「設定」が fail）ので、インストールされているかも起動するかも確認していない ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ mise bin-paths を実行できない（<理由>） ／ 返る実行ファイルが無い（上の条件が fail）ので、別のツールに同じ名前の実行ファイルがあるかは確認していない
- 設定の補足: 最新より古ければ fail で、バージョンアップの手順が次にすることに出る。公開して間もない Release も含めたリクエスト自体が失敗したときは、取得できた最新で判定する（条件は pass）。固定したバージョンが無いときは、`latest` と実体・動作の条件を確認しない。
- 状態: 遅れているだけでも、設定が fail で defect。ネットワークや mise に依存する観測は、マシンや時刻で終了コードが変わらないように、missing にせず確認しないにする。
- ソース: `crates/agents-harness/src/agents/doctor/t/t13.rs`

### T14 直接起動するファイルの実行権限

- 位置づけ: 重要度 4（低）、親 なし
- 内容: ハーネスのリポジトリで、直接起動するファイルの shebang と git の index の mode がそろっているか、配布するファイルの一覧の `executable` とファイルの mode が一致するか。package の形の clone は、配布したファイルの実行権限を T10 が点検するので skipped。
- 設定:
  - `ledger.matches` — 配布するファイルの一覧（harness-delivery.toml）の executable と、git の index の mode が一致する（ハーネスのリポジトリでだけ出る）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 実体:
  - `shebang.matches` — src/agents_harness/ と tests/ の下で、shebang のあるファイルには実行権限があり、実行権限のあるファイルには shebang がある（ハーネスのリポジトリでだけ出る）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 動作: 条件を持たない（確認しない観点）
- 設定の補足: 配布するファイルの一覧は `src/agents_harness/harness-delivery.toml`。
  - 一覧が読めないとき（ファイルが無い、TOML として壊れている、項目にフィールドが無い）と、配布するもの（`[[deliver]]`）が 1 つも無いときは、比較する相手が無いので pass にせず、設定を fail にする。理由（`ledgerError`）は条件の理由と evidence に出る。
  - 実体は一覧に依存しないので、通常どおり判定する。
  - index に mode が無い配布するファイルと、通常のファイル（100644・100755）でない項目（symlink など）は、比較しない。
  - 一覧の `executable` にあって配布しないファイルがあれば、設定を fail にする。
- 動作の補足: 確認しない。実行権限には、実行して確認する動作が無い（配布したファイルの実行権限は、配布するファイルの一覧と sync --check（T10）が点検する）。
- 状態:
  - implemented か defect。
  - 配布するファイルの一覧を読めないときは、設定が fail で defect（次にすることは一覧の形を直すこと）。
  - git の index を読めないときは、設定と実体が fail。
  - コマンド `git ls-files -s` がタイムアウトしたときは、どの観点も index を読むので 3 つとも確認しないになり、確認した観点が 1 つも無い行として defect になる（skipped にも、index を読めない扱いにもしない）。理由は設定と実体の `notCheckedHere` に出て、次にすることは無い。T03 は同じ行を、確認した観点が 1 つも無いと指摘する。
- ソース: `crates/agents-harness/src/agents/doctor/t/t14.rs`

### T15 エージェント CLI（claude・codex）のバージョンの遅れ（最新の Release との差）

- 位置づけ: 重要度 4（低）、親 なし
- 内容: `[watch] tool_repos` の CLI（既定は claude と codex）のインストールしたバージョンを、GitHub の最新の Release と比較する。`harness watch` と同じ読み取りの処理を使うので、結果は同じ。読むだけで、更新はしない。
- 設定:
  - `on_path.any.configured` — 確認対象の CLI（[watch] tool_repos。既定は claude と codex）が 1 つ以上 PATH にある。missing: PATH にある CLI が 1 つも無い（確認対象の CLI がインストールされていない）
  - `<command>.rankable` — <command> のインストール済みのバージョンを、最新の Release と比較できる（遅れは助言なので、遅れていても pass）（command ごとに 1 つ）。確認しない: インストール済みのバージョン <バージョン> と最新の Release の、どちらが新しいか比較できない ／ 最新の Release が分からない（<理由>）
- 実体:
  - `on_path.any.installed` — 確認対象の CLI（[watch] tool_repos。既定は claude と codex）が 1 つ以上 PATH にある。missing: PATH にある CLI が 1 つも無い（確認対象の CLI がインストールされていない）
- 動作:
  - `on_path.any.invocation` — 確認対象の CLI（[watch] tool_repos。既定は claude と codex）が 1 つ以上 PATH にある。missing: PATH にある CLI が 1 つも無い（確認対象の CLI がインストールされていない）
  - `<command>.prints_version` — <command> --version がバージョンを出力する（command ごとに 1 つ）
- 設定の補足: 遅れは推奨にとどめ、遅れていても pass にして、`<command> update` を注に出力する。インストールしたバージョンと最新の Release の新旧を比較できないときと、最新の Release を取得できないときは、確認しない。`--version` からバージョンを読み取れない CLI は新旧を比較せず、設定の条件を持たない（動作が fail になる）。
- 実体の補足: PATH にある CLI がインストールされている。PATH に無い CLI は対象から外して注に出力する（CI の runner のように一方だけをインストールするマシンを失敗にしない）ので、その CLI の条件は持たない。
- 状態:
  - インストールしたバージョンが最新の Release より新しいとき（prerelease など）は、観点の結果を変えず、注だけを出力する。
  - 設定の `[watch] tool_repos` に `<コマンド>=<owner>/<repo>` の形の項目が 1 つも無ければ、claude と codex を点検する。空のときと、すべて書き間違いのときも同じ。除いた項目は、観点の結果を変えず、注に出力する。
  - PATH にある CLI が 1 つも無ければ、3 つとも missing。
  - それ以外は、`--version` を読み取れない CLI があれば defect、無ければ implemented。
  - 設定が `[watch] tools = false` なら disabled。
- ソース: `crates/agents-harness/src/agents/doctor/t/t15.rs`

### T16 TMUX のソケットが、このセッションを起動した tmux サーバに接続できるか

- 位置づけ: 重要度 4（低）、親 なし
- 内容: 環境変数 `TMUX`（`<ソケットのパス>,<サーバの pid>,<セッションの番号>`。セッションを起動した tmux サーバが設定する）のソケットで今接続できるサーバと、`TMUX` の pid のサーバが同じか。
  - 違うと、`harness restart` は停止し、`harness sessions` はこのセッションのペインを見つけられず、同じ id のペインが別のサーバの別のエージェントになる。
  - ソケットのファイルが消えて、起動したサーバがまだ動いている場合（接続できるサーバが無い）も同じ。
  - 違いがあれば、両方の pid と、起動したサーバに接続できるソケット（`TMUX` のソケットと同じディレクトリのソケットを `tmux -S` で調べる）を注に出力する。
  - 注の最後の、必要なら Organizer に依頼する文は、`AGENT_ROLE=worker` のときだけ付く。
  - 読むだけで、ソケットも tmux サーバも変更しない。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）
- 動作:
  - `socket.examined` — TMUX のソケットの接続先のサーバ（または、接続できないこと）を確認できる（食い違いは注で示し、fail にしない）。確認しない: TMUX のソケットの接続先を、ここからは確認できない（tmux もソケットも使えない。sandbox の中など）
- 状態:
  - 食い違いは clone の欠陥ではなく、マシンの tmux サーバの状況なので、注の付いた pass にして fail にしない（`TMUX` のペインで実行する commit や Release を止めない）。
  - 環境変数 `TMUX` が無い（tmux のペインの外）か読み取れなければ skipped。
  - tmux もソケットも使えない環境（sandbox の中など）では、動作を確認せず、注も出力しない。
  - ソケットが無く、`TMUX` の pid のサーバも動いていないとき（`/proc` を読めないときも）は、示すものが無いので注を出力しない。
- ソース: `crates/agents-harness/src/agents/doctor/t/t16.rs`

### T17 harness という名前で実行されるのが、この clone の固定したバージョンか

- 位置づけ: 重要度 4（低）、親 なし
- 内容: バージョンを固定した派生リポジトリで、セッションの `PATH` で `harness` という名前から見つかる実行ファイルのバージョンが、固定したバージョンと同じか。
  - セッションは起動したときの `PATH` を持ち続け、mise のインストール先がそこで shim より前にあるので、バージョンアップの後も、名前で実行するコマンドが古い実行ファイルで動くことがある。
  - 違うと、引き継ぎに対応するバージョンなら、実行したサブコマンドは clone の bootstrap に引き継がれ、対応しない古いバージョンなら古い実行ファイルのまま動く。
  - 違いがあれば、その実行ファイルとバージョン、固定したバージョン、bootstrap の実行方法、セッションの再起動の方法を注に出力する。
  - 読むだけで、`PATH` もセッションも変更しない。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）
- 動作:
  - `path.examined` — PATH の harness のバージョンを読める（固定したバージョンと違うことは注で示し、fail にしない）。確認しない: PATH の harness が見つからないか、バージョンを読めない（<理由>）
- 状態:
  - 違いは clone の欠陥ではなく、セッションの `PATH` の状況なので、注の付いた pass にして fail にしない（そのセッションでの commit や Release を止めない）。
  - ハーネスのリポジトリ（コマンドは `target/` の下のビルドに引き継がれる）と、固定が無い clone では skipped。
  - 固定のファイルに衝突のマーカーがあるときも skipped で、理由にマーカーと直し方を出力する。
  - PATH に harness が無いか、バージョンを読み取れないときは、動作を確認せず、注も出力しない。
- ソース: `crates/agents-harness/src/agents/doctor/t/t17.rs`

### T18 ホストの記録の形式をハーネスが読み取れるか

- 位置づけ: 重要度 4（低）、親 なし
- 内容: Claude Code と Codex が書く記録とセッションの一覧、`harness watch` の記録を、ハーネスの読み取りの処理（発言の抽出・トークンの集計・セッションの一覧の読み取り・クォータの読み取り）で読み、読み取れなかったものを数える。
  - ホストの形式は公開されておらず、新しいバージョンで変わる。読み取りの処理は知らない形式の行を黙って飛ばすので、機能が知らせなく欠ける。
  - 点検するのは、このマシンのホストの記録の新しい順に 8 ファイル（先頭と末尾の 2 MiB ずつ）、Claude のセッションの一覧の新しい 20 件、`harness watch` の記録の末尾だけ。ホストは起動せず、ネットワークにも接続しない。
  - 読み取れなかったものとは、次の 2 つ。緩い規則（読み取りの処理とは別）では対象がある記録から、読み取りの処理が何も取り出せなかったもの。読み取りの処理が必要とする項目が無い行。
  - どちらかがあるときだけ、注を次にすることの行として出力する。注の 1 行目は、どの読み取りの処理が、読んだ何ファイルのうち何ファイルから何も取り出せなかったかを、記録の名前の先頭 8 文字と一緒に示す。
  - 対応表に無い行の種類の名前と、確認済みのバージョンより新しいホストのバージョンは、原因の手掛かりとして注に添える。それだけでは注にしない。
  - 出力するのは件数・行の種類の名前・バージョンだけで、会話の本文は出力にも evidence にも出さない。
  - 読み取りの処理を新しいホストの形式に合わせるときは、同じ commit で、表（`crates/agents-harness/src/hostforms/core/table.rs`）の確認済みのバージョンと行の種類を更新する。この注を読むのは、Release の tag を付ける前の Organizer。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）
- 動作:
  - `records.read` — ホストが最後に書いた記録を、ハーネスの読み取り処理で読める（読み取れなかったことは注で示し、fail にしない）。確認しない: ホストの記録が 1 つも無い（確認する対象が無い）
- 状態:
  - 読み取れないことは、このマシンのホストの状況で clone の欠陥ではないので、注の付いた pass にして fail にしない（`doctor` の終了コードが 1 になって commit が止まるのを避ける）。
  - ホストの記録が 1 つも無いマシン（CI の runner など）では、動作を確認せず、何も出力しない。
- ソース: `crates/agents-harness/src/agents/doctor/t/t18.rs`（読み取りの処理の一覧・数え方・注は `crates/agents-harness/src/hostforms/`）

## C グループ（エージェントの設定の点検）

フック・guard・共通の指示・skill・commit 前のチェック・文書のチェック・言語ごとのツールなど、エージェントの設定が有効かを点検する項目。コードは `crates/agents-harness/src/agents/doctor/c/` にある。C16〜C19 は T04 と同じ関数が返すので、`crates/agents-harness/src/agents/doctor/node.rs` にある（条件は `crates/agents-harness/src/agents/doctor/node/decls.rs`、実行は `crates/agents-harness/src/agents/doctor/node/run.rs`、行は `crates/agents-harness/src/agents/doctor/node/rows.rs`）。

### C01 共通の指示のエントリーポイント

- 位置づけ: 重要度 3（中）、親 なし
- 内容: 共通の指示が `AGENTS.md` の 1 ファイルにあり、Claude Code と Codex の両方が読むか。`CLAUDE.md` がある clone では、`CLAUDE.md` が `@AGENTS.md` の行で `AGENTS.md` を読み込まないと、Claude Code は指示を読まない。
- 設定:
  - `agents.tracked` — git が AGENTS.md を追跡している。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 実体:
  - `agents.exists` — AGENTS.md がある。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `claude.imports_agents` — CLAUDE.md が無いか、コードスパンとコードブロックの外の `@AGENTS.md` で AGENTS.md を読み込んでいる。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `claude_local.not_alone` — CLAUDE.local.md が無いか、CLAUDE.md が AGENTS.md を読み込んでいる。missing: CLAUDE.local.md があり、CLAUDE.md が AGENTS.md を読み込んでいない（ホストが AGENTS.md を読まないことがある）
- 動作:
  - `record.loaded` — InstructionsLoaded の記録で、CLAUDE.md を読んだ最新のセッションが AGENTS.md も読んでいる。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: 「実体」が fail なので、読み込みの記録は確認していない ／ CLAUDE.md を使わずに Claude Code が AGENTS.md を直接読む場合は、InstructionsLoaded のイベントが起きず、読み込みの記録が残らない ／ InstructionsLoaded のフック（hook instructions-loaded）が設定されていないので、読み込みの記録が残らない（固定したバージョンにこのフックが無い。バージョンアップで追加される） ／ 読み込みの記録がまだ無い（次に Claude Code のセッションを開始すると、<ディレクトリ> に記録される） ／ 最新のセッションの記録に読めない行があるので、AGENTS.md が読まれたかを判定しない（次のセッションの開始時の記録で判定する） ／ 最新の記録は、CLAUDE.md か AGENTS.md を最後に変更する前のもの（次のセッションの開始時の記録で判定する）
- 記録の読み方:
  - 「動作」は、Claude Code の `InstructionsLoaded` のフックがセッションごとに残す、読み込みの記録を使う。
  - 「最新のセッション」は、開始時（`session_start`）に `CLAUDE.md` を読んだもののうち最新のセッション。記録のファイルを更新時刻の新しい順に、最大 20 セッションまで調べる。
  - 読める行に `AGENTS.md` があれば pass。読めない行があっても同じ。読めない行は、同時に起動した 2 つのフックが 1 行に書いたもので、2.14.1 までのバージョンが書いた記録に残る。
  - 読める行に `AGENTS.md` か開始時の `CLAUDE.md` が無く、読めない行があるときは、確認しない。
  - 記録がまだ無いときと、最新のセッションの開始が `CLAUDE.md` か `AGENTS.md` の最後の変更より前のときも、確認しない。
  - Codex には読み込みを記録するイベントが無いので、この項目では Codex を点検しない。H03 が点検する。
- 状態:
  - ファイル `AGENTS.md` がテンプレートの seed で、この clone に無いことだけが原因なら、3 つとも missing になり、ファイルを置く方法が次にすることに出る。
  - それ以外は、3 つの観点の結果で決まる。
- ソース: `crates/agents-harness/src/agents/doctor/c/c01.rs`。記録を読むコードは `crates/agents-harness/src/agents/doctor/c/c01_record.rs`

### C02 フックと skill の実体共有

- 位置づけ: 重要度 3（中）、親 C01
- 内容: `.claude/skills`・`.agents/skills`・`.codex/hooks.json` が、本体を 1 か所にだけ持つ symlink になっているか。ハーネスのリポジトリでは、`.claude/skills` と `.agents/skills` が `src/agents_harness/skills/` を指し、`.codex/hooks.json` が `.agents/hooks.json` を指す。派生リポジトリでは、配布するファイルの一覧にある symlink のすべてを点検する。
- 設定:
  - `links.tracked` — 必要な symlink をすべて git が追跡している（追跡していない symlink は clone した先に無い）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 実体:
  - `links.resolve` — 必要な symlink が 1 つ以上あり、すべてが symlink で、リンク先が正しく、存在する
- 動作: 条件を持たない（確認しない観点）
- 設定の補足:
  - git が追跡していない symlink が 1 つでもあれば fail。
  - 追跡していないものが無く、`git ls-files` がタイムアウトした symlink があれば、確認しない。`--json` の evidence の `tracked` では、その symlink が null になる。
- 動作の補足: 確認しない。ホストがフックや skill を読み込むかは、ホストの内部のことで、外から分からない。フックが起動するかは C04-claude と C04-codex、skill の書式は C03、Claude Code が guard を呼ぶかは H04 が点検する。
- 状態:
  - implemented か defect。
  - 必要な symlink が 0 件のときは、「設定」が pass で「実体」が fail。派生リポジトリで、配布するファイルの一覧（`src/agents_harness/harness-delivery.toml`）が読めないか、symlink の行が無いときに起きる。
- ソース: `crates/agents-harness/src/agents/doctor/c/c02.rs`

### C03 skill の frontmatter

- 位置づけ: 重要度 3（中）、親 C01
- 内容: skill の `SKILL.md` の frontmatter を、ホストが読めるか。引用符の無い `description` が `#` で切れて先頭だけが読まれる、といった誤りを、パーサで読んで見つける。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `skills.exist` — .agents/skills/ に SKILL.md が 1 つ以上ある
- 動作:
  - `frontmatter.ok` — 同梱の frontmatter のチェッカーが、すべての SKILL.md で問題を見つけない（終了コード 0）
- 動作の補足:
  - 見つかった問題は、`--json` の evidence の `stdout` にすべて出る。`harness doctor -v` は 1 件目を出力する。
  - ファイル `SKILL.md` が 0 件でも、チェッカーは終了コード 0 を返すので、「動作」は pass になる。「実体」だけが fail になる。
- 状態: implemented か defect。
- ソース: `crates/agents-harness/src/agents/doctor/c/c03.rs`

### C04-claude PreToolUse のフックの設定 (Claude)

- 位置づけ: 重要度 1（必須）、親 なし
- 内容: Claude Code の PreToolUse のフックが guard を呼び、その guard が危険な操作を deny にするか。フックが無い、呼び出し先が無い、guard が止めない、のどれでも、誤った操作を止められない。
- 設定:
  - `wiring.readable` — .claude/settings.json が JSON として読める
  - `wiring.pretooluse` — PreToolUse にブロックがある。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Bash.matcher` — 点検するブロックの matcher が Bash を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Write.matcher` — 点検するブロックの matcher が Write を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Edit.matcher` — 点検するブロックの matcher が Edit を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `MultiEdit.matcher` — 点検するブロックの matcher が MultiEdit を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `NotebookEdit.matcher` — 点検するブロックの matcher が NotebookEdit を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `hooks.some` — 点検するブロックに、点検するフックが 1 つ以上ある。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
- 実体:
  - `hooks.targets` — 点検するフックの command がすべて、bootstrap をパスで呼ぶ決まった形で、呼び出し先がある。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない
  - `pin.launchable` — 固定したバージョンを起動できる（派生リポジトリでだけ出る）。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない
- 動作:
  - `guard.denies` — 点検する最初のフックに、Bash の `git add -A` を渡すと deny になる。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない ／ 「実体」が fail なので、guard を実行して確認していない ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 点検するブロック:
  - PreToolUse のブロックのうち、command が bootstrap を指すフックを持つ最初のもの。そのようなブロックが無ければ、最初のブロック。
  - ハーネスのフックと派生リポジトリのフックが同じブロックにあるときは、ハーネスのフックだけを点検する。派生リポジトリのフックは読まず、削除もしない。
  - ハーネスのフックが無いブロックでは、すべてのフックを点検する。
  - C04-codex も同じ。
- 呼び出し先の形:
  - command は `$CLAUDE_PROJECT_DIR/` か `$(git rev-parse --show-toplevel)/` で始まり、残りの全体が bootstrap の決まったパスであること。ほかの形の command は fail で、呼び出し先があるとは数えない。
  - bootstrap のパスは、今の名前のほか、ハーネスのリポジトリで使う名前を認める。固定したバージョンが bootstrap の名前を変える前のものなら、以前の名前も認める。
- 派生リポジトリでの起動: 設定ファイルが呼ぶ bootstrap は固定したバージョンをインストールしてしまう。固定したバージョンがインストールされていないときは、点検は guard を実行せず、「実体」を fail にする。C05 と C11 も同じ。
- 状態:
  - implemented か defect。
  - 設定ファイルが無いか JSON として読めない、または PreToolUse が無いときは、「設定」が fail で、「実体」と「動作」は確認しない。
  - matcher にツールが足りないだけのときは、「実体」と「動作」も確認する。
  - 固定したバージョンがインストールされていなければ、「実体」が fail で「動作」は確認しない。次にすることに `mise install` が出る。
  - 設定した guard がタイムアウトしたときは、「動作」を確認しない。deny にしないとは判定しない。C04-codex も同じ。
  - 許可の一覧 `permissions.allow` に以前のバージョンの bootstrap のパスを指定した規則があると、ハーネスはこの規則を削除しないので、次にすることに削除の案内を出す。3 つの観点が pass なら implemented のまま。
- ソース: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C04-codex PreToolUse のフックの設定 (Codex)

- 位置づけ: 重要度 1（必須）、親 なし
- 内容: C04-claude と同じ点検を、Codex の設定ファイル `.agents/hooks.json` に対して行う。
- 設定:
  - `wiring.readable` — .agents/hooks.json が JSON として読める
  - `wiring.pretooluse` — PreToolUse にブロックがある。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Bash.matcher` — 点検するブロックの matcher が Bash を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `apply_patch.matcher` — 点検するブロックの matcher が apply_patch を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Edit.matcher` — 点検するブロックの matcher が Edit を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `Write.matcher` — 点検するブロックの matcher が Write を含む。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
  - `hooks.some` — 点検するブロックに、点検するフックが 1 つ以上ある。確認しない: フックの設定ファイルが読めないか、PreToolUse のフックが無いので、確認していない
- 実体:
  - `hooks.targets` — 点検するフックの command がすべて、bootstrap をパスで呼ぶ決まった形で、呼び出し先がある。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない
  - `pin.launchable` — 固定したバージョンを起動できる（派生リポジトリでだけ出る）。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない
- 動作:
  - `guard.denies` — 点検する最初のフックに、Bash の `git add -A` を渡すと deny になる。確認しない: 「設定」が fail なので、「実体」と「動作」は確認していない ／ 「実体」が fail なので、guard を実行して確認していない ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 呼び出し先の形と、派生リポジトリでの起動: C04-claude と同じ。
- 状態: C04-claude と同じ。ただし、以前のバージョンの bootstrap のパスを指定した許可の規則は点検しない。
- ソース: `crates/agents-harness/src/agents/doctor/c/c04.rs`

### C05 Git の誤操作を、実行せずに判定できるか

- 位置づけ: 重要度 1（必須）、親 C04-claude
- 内容: 設定が空でも適用される guard の共通の規則が、期待どおりに判定するか。`git add -A`、パスを指定しない commit、強制の push などのコマンドと、許可するコマンドを、実行せずに guard に渡して判定を確認する。コマンドの一覧は「動作」の行にある。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）
- 実体:
  - `hook.exists` — フックを起動する実行ファイルがある（ハーネスを入れたリポジトリでは、固定したバージョンのディレクトリにあるもの）
- 動作:
  - `add_all.probe` — guard に `git add -A` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `add_dot.probe` — guard に `git add .` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `commit_without_paths.probe` — guard に `git commit -m "x"` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `commit_temporary_index.probe` — guard に `GIT_INDEX_FILE=/tmp/idx git commit -m x` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `merge_in_other_tree.probe` — guard に `cd ../other && git merge main` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `pkill_chained.probe` — guard に `pkill -f server; echo done` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `memory_path.probe` — guard に `mkdir -p ~/.claude/projects/x/memory` を渡すと deny になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `force_push.probe` — guard に `git push --force origin main` を渡すと ask になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `add_with_paths.probe` — guard に `git add README.md AGENTS.md` を渡すと allow になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `commit_with_paths.probe` — guard に `git commit -m "x" -- README.md` を渡すと allow になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `status.probe` — guard に `git status --porcelain` を渡すと allow になる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
- 動作の補足:
  - この clone の設定だけをコピーした一時 clone で確認する。
  - タイムアウトしたコマンドは、誤った判定と数えない。その条件だけを確認しない。
- 状態:
  - implemented か defect。
  - 派生リポジトリで固定したバージョンを起動できないときは、「実体」が fail で「動作」は確認しない。
  - bootstrap が無いときは、「動作」が missing（`harness sync` で配布する）。
  - タイムアウトがあり、ほかのコマンドがすべて期待どおりなら、「動作」は確認しない。期待と違うコマンドが 1 つでもあれば fail。
- ソース: `crates/agents-harness/src/agents/doctor/c/c05.rs`

### C06 コストがかかる操作と公開する操作の制限

- 位置づけ: 重要度 1（必須）、親 C04-claude
- 内容: このリポジトリの規則（件数の上限のフラグ、1 回の件数の上限、学年などの限定、取り消せないスクリプト、直接実行してはいけない runner）が `[guard]` に書かれているか。取り消せないスクリプトは、guard が Claude の形式で ask、Codex の形式で deny にするかも確認する。ほかの規則は、書かれているかだけを確認する。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: AI を呼ぶなど費用がかかるコマンド、取り消せないコマンド、件数の上限のフラグを <パス> の [guard] に書くと、この項目を点検する
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）。missing: AI を呼ぶなど費用がかかるコマンド、取り消せないコマンド、件数の上限のフラグを <パス> の [guard] に書くと、この項目を点検する
  - `pin.launchable` — 取り消せないスクリプトを書いている場合、固定したバージョンを起動できる（派生リポジトリでだけ出る）
- 動作:
  - `scripts.written` — [guard] の irreversible_scripts に、実行の前に確認するスクリプトが 1 つ以上書かれている。missing: AI を呼ぶなど費用がかかるコマンド、取り消せないコマンド、件数の上限のフラグを <パス> の [guard] に書くと、この項目を点検する ／ <パス> の [guard] irreversible_scripts を書くと、動作（Claude で ask・Codex で deny）も確認する
  - `pipeline_name_pattern.readable` — [guard] の pipeline_name_pattern を書いた場合、Rust の regex で読める（後読み・先読み・後方参照を使わない）。確認しない: 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `pipeline_path_pattern.readable` — [guard] の pipeline_path_pattern を書いた場合、Rust の regex で読める（後読み・先読み・後方参照を使わない）。確認しない: 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `<script>.irreversible` — 取り消せないスクリプト <script> を guard に渡すと、Claude の形式では ask、Codex の形式では deny になる（script ごとに 1 つ）。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
- 動作の補足:
  - guard に渡すのは、`irreversible_scripts` の先頭の 3 つ。
  - 設定の `pipeline_name_pattern` と `pipeline_path_pattern` が Rust の regex で読めない（後読み・先読み・後方参照）と、その規則は適用されず、コマンドを止めない。取り消せないスクリプトを書いていなくても、その条件は fail になる。
  - 派生リポジトリで、取り消せないスクリプトを書いていて、固定したバージョンを起動できないときは、「実体」が fail。guard に渡す条件と正規表現の条件は確認しない。正規表現の問題は、次にすることに出る。
  - bootstrap が無いときは、スクリプトの条件が missing。正規表現が読めなければ「動作」は fail で、「実体」は pass。
- 状態:
  - 件数の上限、1 回の件数の上限、学年などの限定、取り消せないスクリプト、runner の規則が 1 つも書かれていなければ、3 つとも missing。`pipeline_name_pattern` などのパターンの設定は、規則に数えない。
  - それ以外は、3 つの観点の結果で決まる。
  - タイムアウトがあり、ほかの判定がすべて期待どおりで、読めない正規表現も無ければ、「動作」は確認しない。誤りがあれば fail。
- ソース: `crates/agents-harness/src/agents/doctor/c/c06.rs`

### C07 guard 自体の回帰テスト

- 位置づけ: 重要度 2（高）、親 C04-claude
- 内容: guard のテーブルテスト（エラーになる例と、ならない例のペア）が成功し、このリポジトリ固有のケースも実行されるか。
- 設定:
  - `harness.cases.exists` — テーブルテストのファイル（crates/agents-harness/tests/hook_guard.rs）がある（ハーネスのリポジトリでだけ出る）
  - `cases.exists` — リポジトリ固有のテーブルテスト .config/agent-harness-cases.toml がある（派生リポジトリでだけ出る）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `cases.ran.configured` — リポジトリ固有のケースが 1 件以上実行される（設定のケースと owner のケースの合計）（派生リポジトリでだけ出る）。missing: リポジトリ固有のケースが 1 件も実行されていない（<拒否>）
- 実体:
  - `harness.installed.fixed` — この観点で確認するものは無い（常に pass）（ハーネスのリポジトリでだけ出る）。確認しない: テーブルテストが無く、「設定」が fail なので確認していない
  - `install.launchable` — 固定したバージョンの実行ファイルを起動できる（派生リポジトリでだけ出る）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
  - `cases.ran.installed` — リポジトリ固有のケースが 1 件以上実行される（設定のケースと owner のケースの合計）（派生リポジトリでだけ出る）。missing: リポジトリ固有のケースが 1 件も実行されていない（<拒否>）
- 動作:
  - `harness.cases.run` — テーブルテストが成功する（ハーネスのリポジトリでだけ出る）。確認しない: テーブルテストが無く、「設定」が fail なので確認していない ／ テーブルテスト（crates/agents-harness/tests/hook_guard.rs）は check --harness の rust-test のステップが実行する（doctor は実行しない。カバレッジのツールがある clone では rust-coverage のステップが実行する）
  - `guard_cases.passes` — 配布した bootstrap の guard-cases が終了コード 0 で終わり、出力の 1 行目が `N config + M owner cases, K failures` の形式である（派生リポジトリでだけ出る）。missing: <パス> がこの clone に無い（テンプレートが置くファイル） ／ <理由>。確認しない: 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `cases.ran.invocation` — リポジトリ固有のケースが 1 件以上実行される（設定のケースと owner のケースの合計）（派生リポジトリでだけ出る）。missing: リポジトリ固有のケースが 1 件も実行されていない（<拒否>）
- 状態（ハーネスのリポジトリ）:
  - テーブルテストのファイルが無ければ、「設定」が fail で、「実体」と「動作」は確認しない。
  - ファイルがあれば、「設定」と「実体」が pass で、「動作」は確認しない。テーブルテストは `check --harness` のテストのステップが実行する。
- 状態（派生リポジトリ）:
  - 「動作」は、配布した bootstrap の `guard-cases` を実行し、出力の 1 行目 `N config + M owner cases, K failures` を読む。終了コードが 0 でないか、1 行目が読めなければ fail。
  - このリポジトリ固有のテーブルテストがこの clone に無いことだけが原因なら、3 つとも missing。
  - 次に導入の問題を調べる。固定したバージョンを起動できなければ、「実体」が fail で「動作」は確認しない。
  - その次に bootstrap を調べる。無ければ、「設定」と「実体」が pass で「動作」は missing（`harness sync` で配布する）。
  - 設定のケースと owner のケースの合計が 0 件なら、3 つとも missing。`[guard] name` を書き、固有のケースを書く。`harness init` の直後の clone はこの状態で、doctor の終了コードは 0（→ [docs/decisions/doctor.md / C07 は固有ケースが 0 件のあいだ 3 欄とも missing にする](./decisions/doctor.md#c07-は固有ケースが-0-件のあいだ-3-欄とも-missing-にする)）。
  - それ以外は、3 つの観点の結果で決まる。
  - 設定 `[guard] name` が必要なケースを実行していないときは、次にすることにその注を出すことがある。
  - コマンド `guard-cases` がタイムアウトしたときは、「動作」を確認しない。失敗したとは判定しない。
- ソース: `crates/agents-harness/src/agents/doctor/c/c07.rs`

### C08 自動整形の設定

- 位置づけ: 重要度 2（高）、親 C09
- 内容: 編集の直後に整形する設定（`[advisory.format]`）が書かれ、PostToolUse のフックに設定され、フォーマッタがあるか。フォーマッタは実際のファイルを書き換えるので、実行しない。
- 設定:
  - `format.configured` — [advisory.format] に command と extensions が書かれている。missing: [advisory.format] の command か extensions が空なので、整形しない（未設定）
  - `settings.readable` — .claude/settings.json が読める
  - `wiring.post_format` — PostToolUse に hook post-format が設定されている。確認しない: .claude/settings.json が読めないので、フックの設定は確認しない
- 実体:
  - `formatter.exists` — command の 1 語目のフォーマッタがある。missing: [advisory.format] の command か extensions が空なので、整形しない（未設定） ／ mise に宣言したツール <ツール> がインストールされていない ／ mise に宣言したツール <ツール> がインストールされていないので、フォーマッタが無い原因を判別できない ／ PATH にも mise の宣言にも無い（インストールしていないのか、綴りの誤りかは判別できない） ／ mise が見つからないので、mise exec で起動するフォーマッタを確認できない。確認しない: mise でフォーマッタを検索できなかった（<理由>）
- 動作:
  - `formatter.started` — フォーマッタを実行すると成功する。missing: [advisory.format] の command か extensions が空なので、整形しない（未設定）。確認しない: この clone のフォーマッタは実際のファイルを書き換えるので、doctor は実行しない（PostToolUse のフックが整形のコマンドを呼ぶことは、C09 が一時リポジトリで、フォーマッタの代わりに引数を記録するツールを使って確認する。結果は evidence.formatInvoked）
- 状態:
  - 設定の `command` か `extensions` が空なら、3 つとも missing。それ以外は、「設定」と「実体」の結果で決まる。
  - ファイル `.claude/settings.json` が読めないか無いときは、「設定」が fail。
- 「実体」の判定:
  - フックが起動するのと同じ方法で、`command` の 1 語目を探す。
  - パスなら、リポジトリのルートを基準にしたパスにファイルがあり、実行権限があること。
  - 名前なら、PATH にあること。mise の shim だけが見つかった場合は、mise の宣言を調べる。
  - コマンド `mise exec --` の後のツールは、インストールせずに mise に検索させる。
  - 展開した後の command が空なら fail。
  - 宣言したツールがインストールされていないとき、PATH に無い名前のとき、mise が無いときは missing。PATH に無い名前は、インストールしていないのか綴りの誤りかを判別できない。
  - パスが無いときと、`mise exec` の後のフォーマッタがどの宣言にも無く、宣言したツールがすべてインストールされているときは fail。
  - mise の検索が失敗するかタイムアウトしたときは、確認しない。`mise ls --current --json` の失敗も含む。
- 「動作」: 常に確認しない。フックが整形のコマンドを呼ぶことは、C09 がフォーマッタの代わりに引数を記録するツールを使って確認する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c08.rs`

### C09 セッションごとの編集の記録

- 位置づけ: 重要度 2（高）、親 なし
- 内容: 編集したファイルのパスの記録がセッションごとに分かれ、別のセッションの編集が混ざらないか。複数のエージェントが 1 つの clone で作業するとき、ターンの終わりのチェックが自分の編集したファイルだけを対象にするために必要。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: <理由>
- 実体:
  - `hook.launchable` — フックを起動できる実行ファイルがある（ハーネスのリポジトリでは点検を実行している実行ファイル、ハーネスを入れたリポジトリでは固定したバージョンの実行ファイル）。missing: <理由>
  - `ledgers.exist` — 一時リポジトリで 2 つのセッションが編集すると、セッションごとの編集の記録のファイルが作られる。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 固定したバージョンを起動できないので、確認していない
- 動作:
  - `ledgers.separate` — それぞれの編集の記録に、そのセッションの編集だけがある（別のセッションの編集が混ざらない）。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
- 動作の確認方法: 一時リポジトリで、2 つのセッションが別々のファイルを編集した状態を作って `post-format` を起動し、それぞれの記録が自分の編集だけを持つかを確認する。フォーマッタとチェッカーの代わりに、引数を記録するだけのツールを使う。
- 状態:
  - implemented か defect。
  - 派生リポジトリで固定したバージョンを起動できないときは、C09 と C10 の「実体」が fail で、「動作」は確認しない。
  - bootstrap が無いときは、C09 と C10 の 3 つが missing。
  - フック `post-format` か一時リポジトリの git がタイムアウトしたときは、記録がそろったかが分からない。記録が無ければ「実体」と「動作」を、あれば「動作」を確認しない。記録の混ざりがすでに見つかっていれば fail。
- ソース: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs`（C10 と同じ関数が返す）。条件と行は `crates/agents-harness/src/agents/doctor/c/c09_c10/c09.rs`

### C10 ターンの終わりに自分が編集したファイルだけをチェックする

- 位置づけ: 重要度 2（高）、親 C09
- 内容: ターンの終わりのチェック（Stop のフック）が、そのセッション自身が編集したファイルだけを対象にし、同じ内容を 2 回チェックしないか。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: <理由>
- 実体:
  - `hook.launchable` — フックを起動できる実行ファイルがある（ハーネスのリポジトリでは点検を実行している実行ファイル、ハーネスを入れたリポジトリでは固定したバージョンの実行ファイル）。missing: <理由>
- 動作:
  - `stop.own_edits_only` — ターンの終わりのチェック（Stop）に渡されるファイルのパスが、そのセッション自身が編集したファイルだけである。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
  - `stop.second_skipped` — 続けて 2 回目の Stop を実行しても、何もしない。missing: <理由>。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない
- 動作の確認方法: C09 の一時リポジトリで、1 つのセッションの `session-stop` を起動する。チェッカーに渡されるパスがそのセッションの編集だけであることと、続けて 2 回目を起動しても何もしないことを確認する。フォーマッタとチェッカーの代わりに、引数を記録するだけのツールを使う。
- 状態:
  - implemented か defect。
  - 固定したバージョンを起動できないときは、C09 と同じ。
  - C09 の準備か 2 回の `session-stop` がタイムアウトしたときは、「動作」を確認しない。対象が違うと分かっていれば fail。
- ソース: `crates/agents-harness/src/agents/doctor/c/c09_c10.rs`（C09 と同じ関数が返す）。条件と行は `crates/agents-harness/src/agents/doctor/c/c09_c10/c10.rs`

### C11 開始時の通知と送り先の識別

- 位置づけ: 重要度 3（中）、親 なし
- 内容: セッションの開始時の通知（SessionStart）と、セッション名を付けるフック（UserPromptSubmit）が設定され、開始時の通知が動作するか。実行して確認するのは開始時の通知（`session-start`）だけで、`session-title` は設定だけを確認する。
- 設定:
  - `settings.readable` — .claude/settings.json が読める
  - `session-start.wired` — SessionStart に hook session-start が設定されている。確認しない: 「設定」が fail（.claude/settings.json が読めない）なので確認していない
  - `session-title.wired` — UserPromptSubmit に hook session-title が設定されている。確認しない: 「設定」が fail（.claude/settings.json が読めない）なので確認していない
- 実体:
  - `session-start.exists` — hook session-start を起動する実行ファイルがある。確認しない: 「設定」が fail（.claude/settings.json が読めない）なので確認していない
  - `session-title.exists` — hook session-title を起動する実行ファイルがある。確認しない: 「設定」が fail（.claude/settings.json が読めない）なので確認していない
- 動作:
  - `dirty.notified` — git が追跡していないファイルを置いた一時リポジトリで、session-start の出力にそのファイルの名前がある。missing: <理由>。確認しない: 「設定」が fail（.claude/settings.json が読めない）なので確認していない ／ 「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない ／ <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態:
  - implemented か defect。
  - 「設定」か「実体」が fail でも、「動作」は実行して確認する。実行しないのは、設定ファイルが読めないとき、派生リポジトリで導入が壊れているとき、bootstrap が無いとき。
  - 派生リポジトリで固定したバージョンを起動できないときは、「実体」が fail で「動作」は確認しない。
  - bootstrap が無いときは、「動作」が missing。
  - フック `session-start` か一時リポジトリの git がタイムアウトし、出力にファイルの名前が無ければ、「動作」は確認しない。名前があれば pass。
- `session-title` のテーブルテスト: ハーネスのリポジトリでは `check --harness` のテストのステップが実行し、doctor は実行しない。派生リポジトリには配布されない。
- ソース: `crates/agents-harness/src/agents/doctor/c/c11.rs`

### C12 commit 前のチェック（harness check と実行計画）

- 位置づけ: 重要度 1（必須）、親 なし
- 内容: commit の前にチェックを実行する仕組み（git の pre-commit のフックと `harness check`）が、チェックを起動する形で設定されているか。フックが無い、実行できない、チェックを呼ばない、のどれでも、チェックが 1 つも実行されずに commit できる。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）
- 実体:
  - `hook.exists` — git が起動する pre-commit がある（core.hooksPath を設定していれば、そのディレクトリのもの）。missing: steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `hook.executable` — pre-commit に実行権限がある。missing: steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ git が起動する pre-commit が無いので、確認していない
  - `hook.runs_checks` — pre-commit の本文がチェックを起動する（bootstrap を呼ぶ。フックを管理するツールを使う clone では、そのツールを呼ぶ形でもよい。本文が読めないときは、呼んでいないとは数えない）。missing: steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ git が起動する pre-commit が無いので、確認していない
- 動作:
  - `plan.built` — フックが実行するチェックの実行計画を作れる（steps があれば `check all --plan --json`、steps が空でフックがハーネス自身のチェックを起動するなら `check --harness --plan --json` が作る。どちらでもなければ harness check の固定のステップだけが実行されるので、確認するものは無い）。missing: steps が空で、フックがどこにも無い（commit 前のチェックをまだ使っていない）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない） ／ 「実体」が fail（git が起動するフックに問題がある）なので、「動作」は確認していない
- 状態（共通）:
  - 基本は implemented か defect。
  - 設定が `[git.pre_commit] enabled = false` なら disabled。
  - 本文を読めないフックは、チェックを呼んでいないとは数えない。`steps` が空のときは、ハーネス自身のチェックを起動するフックとして扱う。
  - 設定 `core.hooksPath` が pre-commit の無いディレクトリを指すときは、`steps` の有無にかかわらず、「実体」が fail で「動作」は確認しない。
  - コマンド `git config` か `git rev-parse` がタイムアウトしたときは、フックの場所が分からないので、「実体」と「動作」を確認しない。
  - コマンド `check ... --plan --json` がタイムアウトしたときは、「動作」を確認しない。実行計画を作れないとは判定しない。
- 状態（`steps` があるとき）:
  - フックに問題があると、「実体」が fail。
  - 「動作」は、実行計画を作れれば pass、作れなければ fail。
  - 点検の実行計画は stage した内容で `docs_only` の step に絞らないので、結果は git の index に依存しない。commit のときは、文書だけの変更なら `docs_only` の step に絞る。
- 状態（`steps` が空のとき）:
  - フックが `harness check --harness`（ハーネスのリポジトリでは `check hook` も）を起動するなら、「動作」はその実行計画を作れるかで決まる。それ以外のフックは pass。
  - 配布したフックがあるのに git が起動しないとき、フックが実行できないとき、チェックを呼ばないときは、「実体」が fail で「動作」は確認しない。
  - フックがどこにも無ければ、3 つとも missing。
- ソース: `crates/agents-harness/src/agents/doctor/c/c12.rs`

### C13 commit 前のチェックの実行計画の内容

- 位置づけ: 重要度 2（高）、親 C12
- 内容: `[git.pre_commit] steps` に書いた step が、実際の実行計画にあるか。実行計画に無い step は、commit の前に実行されない。
- 設定:
  - `steps.declared` — [git.pre_commit] steps に、テーブル形式の step が 1 つ以上書かれている。missing: step が 1 つも書かれていない（このリポジトリのチェックがまだ無い）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）。missing: step が 1 つも書かれていない（このリポジトリのチェックがまだ無い）
- 動作:
  - `plan.built` — `check all --plan --json` が実行計画を作れる（stage した内容で step を絞らない）。missing: step が 1 つも書かれていない（このリポジトリのチェックがまだ無い）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `<step>.in_plan` — step <step> が実行計画のレーンにある（step ごとに 1 つ）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 宣言の数え方: `steps` のテーブル形式の要素だけを step と数え、ほかの要素は無視する。
- 状態:
  - implemented か defect。
  - step が 1 つも無ければ、3 つとも missing。テーブル形式でない要素だけのときも同じ。
  - テーブル形式でない要素だけがあるとき、C12 は `steps` が空でないと扱う。
  - 設定が `[git.pre_commit] enabled = false` なら disabled。
  - 実行計画を作るプロセスがタイムアウトしたときは、「動作」を確認しない。無い step は出力しない。
- 実行計画の作り方:
  - 作れたかだけを確認し、プロセスの終了コードは確認しない。`steps` があるときの C12 は、終了コード 0 も必要とする。`steps` が空でハーネス自身のチェックを起動するときの C12 は、C13 と同じく終了コードを確認しない。
  - stage した内容で絞らないので、文書だけを stage していても、`docs_only` でない step が載る。
- 次にすること: 実行計画に無い step の id を出力する。`steps` が空のときは、ハーネスのリポジトリか派生リポジトリかに応じて、commit の前に何が実行されるかを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c13.rs`

### C16 使っていない値の export

- 位置づけ: 重要度 2（高）、親 T05
- 内容: 値を export しているのに、どこからも使われていないものが無いか。Node のチェッカー `exports` で調べる。チェッカーの内容は `harness exports --help` で表示する。実行のしかたは `src/agents_harness/docs/languages.md` の「Node のチェックにコマンドを登録する」にある。
- 設定:
  - `listed` — このチェッカーの名前が [node] checks にあるか、[node.commands] にコマンドがある。missing: [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）
- 実体:
  - `checker.file` — 同梱のチェッカーがある（派生リポジトリでは実行ファイルに同梱、ハーネスのリポジトリでは clone の中のファイル）（[node.commands] に登録せず、同梱のチェッカーを実行する項目でだけ出る）
  - `node_modules.present` — clone に node_modules がある（依存パッケージをインストールしてある。[node.commands] のコマンドを実行するときも必要）。missing: node_modules が無い（依存パッケージをインストールしていない） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、確認していない
- 動作:
  - `exit.zero` — [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）。missing: <コマンド> か、bun か typescript が見つからない（終了コード 127） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、実行していない ／ node_modules が無いので、実行していない ／ <コマンド> が 120 秒以内に終了しなかったので、確認していない（doctor は 120 秒より長いチェックを待たない。doctor に確認させるには、120 秒以内に終わる範囲に絞ったコマンドを、このチェッカーの名前で [node.commands] に書く）
- 状態:
  - 3 つが pass なら implemented。
  - 指摘が出れば defect。結果はコードの状態で変わるので、指摘の出る commit の後は doctor の終了コードが 1 になる。
  - 同梱のチェッカーが無ければ defect。`node_modules` も無いときも defect。
  - ディレクトリ `node_modules` が無いとき、終了コード 127 のときは、pass の観点と missing の観点があり partial。
  - 設定の `[node] checks` が空で `[node.commands]` にもコマンドが無ければ、3 つとも missing。
  - 設定の `[node] checks` か `[node.commands]` にほかの名前だけがあるときは disabled（実行しない設定）。
  - Node の言語ガードが無効なときは skipped（`package.json` が無い。言語ガードを読めないときも同じ）。
  - 設定が `[node] enabled = false` なら disabled。
  - コマンドが制限時間内に終わらないときは、「動作」を確認しない。項目は implemented のまま。結果はマシンの負荷で変わるので、fail にしない。
- 実行のしかた:
  - 設定の `[node.commands]` にコマンドがあれば `/bin/sh -c` で実行し、無ければ同梱のチェッカーを実行する。どちらも標準入力を閉じ、`GIT_*` を渡さない。
  - 終了コード 127 は、コマンドか bun か typescript が見つからないときで、missing。起動に失敗したときも 127 にする。
  - 0 と 127 以外の終了コードは fail。シグナルで終了したときも fail。
  - 同梱のチェッカーは、派生リポジトリでは実行ファイルの中に、ハーネスのリポジトリでは clone の中のファイルにある。
- 次にすること: 空の設定には書き方を、インストールしていない依存パッケージにはインストールのコマンドを出力する。指摘があるときは、出力の末尾を付けて、直すように出力する。制限時間の超過は、次にすることではなく「確認しない」の理由に、コマンドを絞る方法を出力する。
- ソース: `crates/agents-harness/src/agents/doctor/node.rs`（`check_node_checks` が返す）。条件は `crates/agents-harness/src/agents/doctor/node/decls.rs`、行は `crates/agents-harness/src/agents/doctor/node/rows.rs`。

### C17 親子の循環参照

- 位置づけ: 重要度 2（高）、親 T05
- 内容: モジュール間に、親子の循環参照が無いか。Node のチェッカー `cycles` で調べる。
- 設定:
  - `listed` — このチェッカーの名前が [node] checks にあるか、[node.commands] にコマンドがある。missing: [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）
- 実体:
  - `checker.file` — 同梱のチェッカーがある（派生リポジトリでは実行ファイルに同梱、ハーネスのリポジトリでは clone の中のファイル）（[node.commands] に登録せず、同梱のチェッカーを実行する項目でだけ出る）
  - `node_modules.present` — clone に node_modules がある（依存パッケージをインストールしてある。[node.commands] のコマンドを実行するときも必要）。missing: node_modules が無い（依存パッケージをインストールしていない） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、確認していない
- 動作:
  - `exit.zero` — [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）。missing: <コマンド> か、bun か typescript が見つからない（終了コード 127） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、実行していない ／ node_modules が無いので、実行していない ／ <コマンド> が 120 秒以内に終了しなかったので、確認していない（doctor は 120 秒より長いチェックを待たない。doctor に確認させるには、120 秒以内に終わる範囲に絞ったコマンドを、このチェッカーの名前で [node.commands] に書く）
- 状態: C16 と同じ。チェッカーの名前は `cycles`。
- ソース: `crates/agents-harness/src/agents/doctor/node.rs`（`check_node_checks` が返す）。条件は `crates/agents-harness/src/agents/doctor/node/decls.rs`、行は `crates/agents-harness/src/agents/doctor/node/rows.rs`。

### C18 無効になった mock

- 位置づけ: 重要度 2（高）、親 T05
- 内容: テストの mock が、存在しない対象を指していないか。Node のチェッカー `mocks` で調べる。
- 設定:
  - `listed` — このチェッカーの名前が [node] checks にあるか、[node.commands] にコマンドがある。missing: [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）
- 実体:
  - `checker.file` — 同梱のチェッカーがある（派生リポジトリでは実行ファイルに同梱、ハーネスのリポジトリでは clone の中のファイル）（[node.commands] に登録せず、同梱のチェッカーを実行する項目でだけ出る）
  - `node_modules.present` — clone に node_modules がある（依存パッケージをインストールしてある。[node.commands] のコマンドを実行するときも必要）。missing: node_modules が無い（依存パッケージをインストールしていない） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、確認していない
- 動作:
  - `exit.zero` — [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）。missing: <コマンド> か、bun か typescript が見つからない（終了コード 127） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、実行していない ／ node_modules が無いので、実行していない ／ <コマンド> が 120 秒以内に終了しなかったので、確認していない（doctor は 120 秒より長いチェックを待たない。doctor に確認させるには、120 秒以内に終わる範囲に絞ったコマンドを、このチェッカーの名前で [node.commands] に書く）
- 状態: C16 と同じ。チェッカーの名前は `mocks`。
- ソース: `crates/agents-harness/src/agents/doctor/node.rs`（`check_node_checks` が返す）。条件は `crates/agents-harness/src/agents/doctor/node/decls.rs`、行は `crates/agents-harness/src/agents/doctor/node/rows.rs`。

### C19 宣言していない依存

- 位置づけ: 重要度 2（高）、親 T05
- 内容: `package.json` に宣言していない依存パッケージを import していないか。Node のチェッカー `deps` で調べる。
- 設定:
  - `listed` — このチェッカーの名前が [node] checks にあるか、[node.commands] にコマンドがある。missing: [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）
- 実体:
  - `checker.file` — 同梱のチェッカーがある（派生リポジトリでは実行ファイルに同梱、ハーネスのリポジトリでは clone の中のファイル）（[node.commands] に登録せず、同梱のチェッカーを実行する項目でだけ出る）
  - `node_modules.present` — clone に node_modules がある（依存パッケージをインストールしてある。[node.commands] のコマンドを実行するときも必要）。missing: node_modules が無い（依存パッケージをインストールしていない） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、確認していない
- 動作:
  - `exit.zero` — [node.commands] のコマンド（無ければ同梱のチェッカー）を実行すると、終了コード 0 で終わる（標準入力を閉じ、GIT_* を渡さない）。missing: <コマンド> か、bun か typescript が見つからない（終了コード 127） ／ [node] checks が空で、[node.commands] にもコマンドが無い（まだ何も設定していない）。確認しない: 同梱のチェッカーが無いので、実行していない ／ node_modules が無いので、実行していない ／ <コマンド> が 120 秒以内に終了しなかったので、確認していない（doctor は 120 秒より長いチェックを待たない。doctor に確認させるには、120 秒以内に終わる範囲に絞ったコマンドを、このチェッカーの名前で [node.commands] に書く）
- 状態: C16 と同じ。チェッカーの名前は `deps`。同梱のチェッカーのディレクトリだけが `deps/` の下にある。
- ソース: `crates/agents-harness/src/agents/doctor/node.rs`（`check_node_checks` が返す）。条件は `crates/agents-harness/src/agents/doctor/node/decls.rs`、行は `crates/agents-harness/src/agents/doctor/node/rows.rs`。

### C21 文書のパス・アンカー・登録漏れ

- 位置づけ: 重要度 3（中）、親 なし
- 内容: 文書のリンク先と見出しがあるか、目次にすべての文書があるか。判定するのは `harness docs` で、doctor は `harness docs` を実行して終了コードを確認する。`harness docs` は、バッククォートの中のパス、リンクの見出し、コードからの参照、存在しない文書への参照、外部の ADR の書き方、ADR のステータスと一覧の一致、ADR の参照元に挙げた文書から ADR への逆リンク、手順の文書に書いたスクリプト名をチェックする。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: [docs] index のファイルが無い（未設定）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）。missing: [docs] index のファイルが無い（未設定）
- 動作:
  - `docs.exit_zero` — harness docs を実行すると、終了コード 0 で終わる。missing: [docs] index のファイルが無い（未設定）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態:
  - implemented か defect。
  - 設定が `[docs] enabled = false` なら disabled。
  - 設定の `[docs] index` が未設定か、そのファイルが無ければ、3 つとも missing。
  - コマンド `harness docs` がタイムアウトしたときは、「動作」を確認しない。
- 次にすること: 目次の文書が無いときは、作って `[docs] index` に書くように出力する。`harness docs` が失敗したときは、`harness docs --json` を実行し、指摘の種類（目次に無い見出し・見出しの無いリンク・行き先の無い参照・そのほか）ごとに、直し方と確認のやめ方を出力する。ハーネスが置いた文書の見出しが目次に無いときは、目次に足す行も出力する。指摘の一覧を取得できないときは、実行して指摘に従って直すように出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c21.rs`

### C23 ADR の検出と採番

- 位置づけ: 重要度 3（中）、親 C21
- 内容: ADR の番号が重複していないか、ADR のファイル名がインデックスにあるか、番号を割り当てるコマンド `adr-next --list` が動くか。ADR のディレクトリは `[docs] adr_dir`（既定は `docs/adr/`）、インデックスは `[docs] adr_index`（空ならそのディレクトリの `README.md`）。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: <ディレクトリ>/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）
- 実体:
  - `installed.fixed` — この観点で確認するものは無い（常に pass）。missing: <ディレクトリ>/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）
- 動作:
  - `numbers.unique` — ADR の番号が重複していない（ADR のディレクトリにある .md のうち、名前が 4 桁の数字と - で始まるものを数える）。missing: <ディレクトリ>/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）
  - `index.listed` — すべての ADR のファイル名が、インデックス（[docs] adr_index。空なら ADR のディレクトリの README.md）に書かれている（インデックスを読めないときは pass）。missing: <ディレクトリ>/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）
  - `adr_next.list` — 番号を割り当てるコマンド adr-next の --list が、終了コード 0 で終わる。missing: <ディレクトリ>/ が無い（seed を削除した派生リポジトリか、seed を持たないハーネスのリポジトリ）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態:
  - implemented か defect。
  - ADR のディレクトリが無ければ、3 つとも missing。既定の `docs/adr/` は seed なので、seed を削除した派生リポジトリと、seed を持たないハーネスのリポジトリが当たる。
  - コマンド `adr-next --list` がタイムアウトしたとき、番号の重複もインデックスの漏れも無ければ「動作」を確認しない。あれば fail。
- 観測の範囲: インデックスは、本文にファイル名が含まれるかだけを確認する。リンクかどうかは確認しない。
- 次にすること: ディレクトリが無いときは配置の方法を出力する。それ以外は、番号の重複とインデックスの漏れを直し、どちらも無ければ `harness adr-next --list` のエラーを直すように出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c23.rs`

### C24 一時ディレクトリをチェックの対象から外す

- 位置づけ: 重要度 3（中）、親 T01
- 内容: 作業用のディレクトリ `tmp/` を、git と Node のツールが対象にしないようにしてあるか。していないと、使い捨てのコードがこのリポジトリのチェックでエラーになる。
- 設定:
  - `tmp.ignored` — git が tmp/ の中のファイルを無視する（git check-ignore tmp/probe.ts が終了コード 0 で終わる）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `absent_seed.configured` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 実体:
  - `prettierignore.excludes_tmp` — .config/prettierignore に tmp と書かれている（Node のツールをディレクトリごと削除した clone では確認しない）
  - `tsconfig.excludes_tmp` — tsconfig.json に tmp と書かれている（Node のツールをディレクトリごと削除した clone では確認しない）
  - `bunfig.excludes_tmp` — bunfig.toml に tmp と書かれている（Node のツールをディレクトリごと削除した clone では確認しない）
  - `eslint.excludes_tmp` — .config/eslint.config.mjs に tmp と書かれている（Node のツールをディレクトリごと削除した clone では確認しない）
  - `absent_seed.installed` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 動作:
  - `invocation.same_as_configured` — 「設定」と同じ条件（git check-ignore の終了コードで決まる）
  - `absent_seed.invocation` — テンプレートが置くファイルがこの clone にある（すべて pass する clone には出ない）。missing: <パス> がこの clone に無い（テンプレートが置くファイル）
- 状態:
  - implemented か defect。
  - Node のツールの設定がそろっていて、seed の `.gitignore` がこの clone に無いことだけが原因なら、3 つとも missing。
  - コマンド `git check-ignore` がタイムアウトしたときは、「設定」と「動作」を確認しない。Node のツールの設定ファイルは確認する。
- 観測の範囲:
  - Node のツールの設定ファイルが無ければ、そのファイルの条件は fail。
  - コマンド `git check-ignore` が 0 以外で終わったときは、git のエラーも含めて fail。
  - 設定ファイルは `tmp` の文字があるかだけを確認し、除外の書き方は確認しない。
- 次にすること: Node のツールの設定がすべて `tmp` を含み、`.gitignore` が無いときは、行を書くように出力し、配置の方法を添える。それ以外は、`tmp/` を対象から外していないファイルを出力する。そのようなファイルが無ければ、`.gitignore` に行を追加するように出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c24.rs`

### C25 宣言したツールとインストール済みのツール

- 位置づけ: 重要度 3（中）、親 なし
- 内容: Node の runner（npm・bun・pnpm など）がインストールされていて起動でき、`[node] install` が使う runner と一致するか。runner は、設定 `[node] runner` に書いてあればそれ、無ければルートの lockfile で決まり、lockfile も無ければ npm。Node の言語ガードが有効なときだけ点検する。
- 設定:
  - `install.agrees` — [node] install の最初の語が runner の名前（bun・pnpm・yarn・npm）なら、使う runner と同じ
- 実体:
  - `runner.found` — runner が見つかる（ハーネスと同じ順で探す。bun は mise、次に PATH。ほかは PATH）。missing: <runner> は mise に宣言されているが、インストールされていない ／ <runner> は mise でインストールされているが、PATH に無い ／ <runner> が PATH に無く、mise にも宣言されていない
- 動作:
  - `runner.version` — 見つかった runner を --version で実行すると、終了コード 0 で終わり、バージョンを出力する。missing: runner が見つからないので、実行していない。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
- 状態:
  - implemented・partial・defect のどれか。
  - runner がインストールされていなければ、「実体」と「動作」が missing で partial。
  - 設定と runner が一致しないとき、見つかった runner を `--version` で実行できないときは defect。
  - Node の言語ガードが無効なときは skipped（`package.json` が無い。言語ガードを読めないときも同じ）。
  - 設定が `[node] enabled = false` なら disabled。
  - runner の `--version` がタイムアウトしたときは、「動作」を確認しない。起動できないとは判定しない。
- 観測の範囲:
  - 設定 `[node] install` の最初の語が runner の名前でないとき（`make` など）と、書いていないときは、一致するとみなす。
  - runner を探す順は、bun は mise、次に PATH。bun を mise から探すときは、mise を PATH だけから探す（通常のインストール先にある mise は使わない）。ハーネスが `[node.commands]` のコマンドを実行するときに、mise の bun のディレクトリを PATH の先頭に置くため。ほかの runner は PATH だけを探す。
  - mise が runner を宣言していて、インストールしていなければ（`mise ls --current` の installed が false）、PATH に shim があっても見つからないとみなす。同じ原因を C31 が missing で出力する。
  - 見つからない runner は実行しない。
  - 設定 `[node] install` のコマンドは実行しない。clone の `node_modules` を書き換えるため。
- 次にすること:
  - mise が宣言しているときは `mise install <ツール>`。npm のツールは node。
  - mise でインストールしてあるのに PATH に無いときは、PATH に追加する方法。mise 自体が PATH に無いときの bun も同じ。
  - どこにも宣言が無いときは、`.config/mise.toml` に宣言してインストールする方法。`mise install` のコマンドは出力しない。
- ソース: `crates/agents-harness/src/agents/doctor/c/c25.rs`

### C30 チェックの結果と所要時間のログ

- 位置づけ: 重要度 4（低）、親 C12
- 内容: commit 前のチェックの所要時間が、`log/test/times-<mode>.jsonl` に JSONL で残るか。残らなければ、チェックのどの部分が遅いかを後から調べられない。
- 設定:
  - `set_up` — [git.pre_commit] steps に step があるか、log/test/ にハーネス自身のチェックの記録（times-*.jsonl）がある。missing: steps が空で、commit 前のチェックをまだ一度も実行していない
- 実体:
  - `installed.same_as_configured` — 「設定」と同じ条件（チェックを実行するのはこの実行ファイルなので、ほかに確認するファイルは無い）
- 動作:
  - `probe.records` — 一時リポジトリで commit 前のチェックを実行すると、終了コード 0 で終わり、所要時間の記録が 1 行以上残る（steps に step があるとき）。確認しない: <プロセス> が 60 秒以内に終了しなかったので、確認していない（doctor は 60 秒より長い処理を待たない）
  - `invocation.same_as_configured` — 「設定」と同じ条件（steps が空のときは、実行して確認するものが無い）（steps が空の clone でだけ出る）
- 状態:
  - implemented か defect。
  - 設定の `steps` が空で記録がまだ無ければ、3 つとも missing。
  - 設定が `[git.pre_commit] enabled = false` なら disabled。
  - 一時リポジトリの git か `check pre-commit` がタイムアウトしたときは、「動作」を確認しない。
- 観測の範囲:
  - 設定の `steps` があるときは、成功する step を 1 つ書いた一時リポジトリで `check pre-commit` を実行し、そこに記録が残るかを確認する。
  - この clone の `log/` は判定に使わず、evidence に出力する。`log/` の中身は git が追跡せず、clone した直後には無いため。
  - 設定の `steps` が空のときは、`log/test/` に `times-*.jsonl`（ハーネス自身のチェックの記録）があるかだけを確認し、中身は読まない。
  - 「実体」は「設定」と同じ結果になる。チェックを実行するのはこの実行ファイルなので、ほかに確認するファイルが無い。
- 次にすること: 記録がまだ無いときは、`steps` に step を書くように出力する。ハーネスのリポジトリでは `check --harness` の実行も挙げる。記録が残らなかったときは、終了コードと出力を付けて出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c30.rs`

### C31 ハーネスが必要とする CLI ツール

- 位置づけ: 重要度 3（中）、親 なし
- 内容: ハーネスが使う CLI ツール（linter など）が `.config/mise/conf.d/harness-tools.toml` に宣言され、mise がそのファイルを読み込み、ツールがインストールされているか。このファイルは、プロジェクトの mise の設定とは別のもの。派生リポジトリでは、conf.d に固定したハーネス自身も、宣言したツールと同じように点検する。
- 設定:
  - `declaration.exists` — .config/mise/conf.d/harness-tools.toml がある
  - `declaration.readable` — .config/mise/conf.d/harness-tools.toml が TOML として読め、[tools] が表になっている。確認しない: ファイルが無い
  - `tools.declared` — ツールが 1 つ以上宣言されている（派生リポジトリでは、conf.d に固定したハーネスも数える）。missing: ツールが 1 つも宣言されていない。確認しない: 宣言のファイルが無いか、読めない
- 実体:
  - `installed.declaration_ready` — 宣言のファイルがあって読め、ツールが 1 つ以上宣言されている（「設定」と同じ前提）。missing: ツールが 1 つも宣言されていない
  - `installed.mise_found` — mise が見つかる。確認しない: mise が見つからない（ハーネスのリポジトリでは必須ではない）
  - `<ツール>.installed` — <ツール> が mise でインストールされている（ツール ごとに 1 つ）。missing: インストールされていない（mise install <ツール>）。確認しない: mise ls --current が読めない（<原因>）
- 動作:
  - `invocation.declaration_ready` — 宣言のファイルがあって読め、ツールが 1 つ以上宣言されている（「設定」と同じ前提）。missing: ツールが 1 つも宣言されていない
  - `invocation.mise_found` — mise が見つかる。確認しない: mise が見つからない（ハーネスのリポジトリでは必須ではない）
  - `mise.reads_declaration` — mise が .config/mise/conf.d/harness-tools.toml を読み込んでいる（mise config ls の一覧にある）。確認しない: mise config ls が読めない（<原因>）
  - `mise.reads_conf_d` — mise が、ハーネスのバージョンを固定した .config/mise/conf.d/agents-harness.toml を読み込んでいる（派生リポジトリでだけ出る）
- 状態:
  - 宣言のファイルが無いとき、TOML として読めないとき、`[tools]` が表でないときは、3 つとも fail。
  - 宣言したツールが 1 つも無ければ（`[tools]` が空で、固定も無い）、3 つとも missing。
  - 宣言したツールがインストールされていなければ、「設定」と「動作」が pass で「実体」が missing になり、partial。
  - mise が PATH にも通常のインストール先にも無いとき、派生リポジトリでは「実体」と「動作」が fail。mise が必須のため。ハーネスのリポジトリでは確認しない。
  - コマンド `mise ls --current` を読めないときは「実体」のツールの条件を、`mise config ls` を読めないときは「動作」を確認しない。
- 観測の範囲: 派生リポジトリでは、mise が conf.d の固定も読み込んでいるかを「動作」で確認する。
- 次にすること: ファイルが無いか読めないときは、元に戻す方法か配布する方法を出力する。それ以外は、mise のインストール、`[tools]` への追加、`mise install` のコマンドのうち、当てはまるものを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c31.rs`

### C32 拡張子で決まる linter

- 位置づけ: 重要度 2（高）、親 C31
- 内容: git が追跡するファイルの拡張子（`.sh`・`.py`・`.yml`・`.toml` と GitHub の workflow）で有効になる linter が、宣言され、インストールされ、起動して指摘を出せるか。どの拡張子にどの linter を実行するかの定義は、`crates/agents-harness/src/languages/linters.rs` の `LINTERS` にある。
- 設定:
  - `<ツール>.declared` — <ツール> が .config/mise/conf.d/harness-tools.toml に宣言されている（ツール ごとに 1 つ）
  - `skip.known` — [linters] skip に書いた名前が、すべて linter の一覧にある
  - `install.launchable` — ハーネスの固定したバージョンの実行ファイルを起動できる（派生リポジトリでだけ出る）
- 実体:
  - `installed.has_target` — 対象の拡張子のファイルを git が 1 件以上追跡していて、有効な linter が 1 つ以上ある。確認しない: 対象の拡張子のファイルを git が 1 件も追跡していない（有効な linter が無い）
  - `<linter>.tool` — <linter> のツールが見つかる（linter ごとに 1 つ）。missing: ツールがインストールされていない（<入れる手順>）
- 動作:
  - `invocation.has_target` — 対象の拡張子のファイルを git が 1 件以上追跡していて、有効な linter が 1 つ以上ある。確認しない: 対象の拡張子のファイルを git が 1 件も追跡していない（有効な linter が無い）
  - `<linter>.works` — <linter> が、問題の無いテスト用のファイルには指摘を出さず、問題のあるテスト用のファイルには指摘を出す（linter ごとに 1 つ）。missing: ツールがインストールされていないので、テスト用のファイルで実行していない。確認しない: 別の linter のテスト実行が制限時間内に終わらなかったので、確認していない ／ <linter> が 20 秒以内に終了しなかったので、確認していない（doctor は 20 秒より長い処理を待たない）
- 状態:
  - 設定が `[linters] enabled = false` なら disabled。
  - 有効な linter が 1 つも無ければ skipped。対象の拡張子のファイルが無いときと、`[linters] skip` ですべて外したとき。
  - ただし「設定」が fail なら、「実体」と「動作」を確認せず、defect。
- 観測の範囲:
  - 「動作」は、見つかった linter を、一時ディレクトリに作った、問題の無いファイルと問題のあるファイルに実行する。この clone のファイルは使わない。
  - 問題の無いファイルで終了コードが 0 でないとき、問題のあるファイルで終了コードが 0 のときは fail。
  - 制限時間内に終わらない実行は、linter の不具合とは判定しない。もう一方の実行が不具合を示していれば（問題の無いファイルの実行が、0 でない終了コードで終わった）fail。
  - 不具合が無く、終わらない実行が 1 つでもあれば、「動作」を確認しない。理由に linter の名前と制限時間を出力する。evidence の `probe` では、その linter は `timedOut: true` で、`works` を持たない。インストールしていないツールがあっても同じで、「実体」が missing なので項目は missing。
  - テスト用のファイルを作れず、linter を実行できないときは fail。一時ディレクトリを作れないときは、見つかった linter のすべてが fail。
  - インストールしていないツールがあり、失敗した実行が無ければ、「動作」は missing。失敗が 1 つでもあれば fail。
- 次にすること: `[tools]` に無いツール、`[linters] skip` の知らない名前、linter ごとの失敗、インストールのコマンドのうち、当てはまるものを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c32.rs`

### C33 表示の言語と設定の言語

- 位置づけ: 重要度 3（中）、親 T02
- 内容: 設定の `[language]` の `repository`（リポジトリに残る文と、配布する文書と役割プロンプトの言語）・`message`・`organizer_reply`・`worker_reply`・`github` の値が正しく、実行ファイルに同梱した訳を読め、配布した文書と適用した seed の言語が設定と一致するか。
- 設定:
  - `repository.valid` — [language] repository は、書かれていないか、ja か en
  - `message.valid` — [language] message は、書かれていないか、ja か en
  - `organizer_reply.valid` — [language] organizer_reply は、書かれていないか、空か、ja か en
  - `worker_reply.valid` — [language] worker_reply は、書かれていないか、空か、ja か en
  - `github.valid` — [language] github は、書かれていないか、空か、ja か en
- 実体:
  - `en.translation.readable` — 実行ファイルに同梱した en の訳を読める
  - `delivered.language` — 配布した文書の言語が、設定の言語と同じ（固定のファイルに記録があるとき）（派生リポジトリでだけ出る）
  - `seed.language` — 適用した seed が、設定の言語のバージョンである（テンプレートの記録がある派生リポジトリ）（テンプレートの記録がある clone でだけ出る）
- 動作:
  - `en.translation.renders` — 同梱した en の訳から、文を生成できる
- 状態: implemented か defect。
- 観測の範囲:
  - キー `[language] repository` が書かれていないときも pass。既定の言語を使う。別の言語を使うなら書くように、次にすることに出力する。
  - 配布した文書の言語は、固定のファイルに記録がある派生リポジトリでだけ比較する。記録に `language` の行が無ければ ja とする。
  - 適用した seed の言語は、テンプレートの記録がある派生リポジトリでだけ比較する。
  - 表示の言語は環境で決まり、判定に使わない。evidence と集計の行にだけ出力する。
- 次にすること: 正しくない値のキー、配布し直すコマンド、seed を適用し直すコマンドを出力する。訳を読めないか文を生成できないときは、ハーネスの不具合として報告するように出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c33.rs`

### C34 テストのカバレッジ

- 位置づけ: 重要度 2（高）、親 C31
- 内容: git が言語のマーカーのファイル（Rust は `Cargo.toml`）を追跡している clone で、`harness coverage` がカバレッジを計測できるか。どの言語をどう計測するかの定義は、`crates/agents-harness/src/languages/coverage.rs` の `COVERAGES` にある。
- 設定:
  - `<ツール>.declared` — <ツール> が .config/mise/conf.d/harness-tools.toml に宣言されている（ツール ごとに 1 つ）
  - `exclude.readable` — [coverage] exclude の正規表現が、すべて正しい
  - `min_changed.valid` — [coverage] min_changed が 0 から 100 までの整数
  - `min_lines.valid` — [coverage] min_lines が 0 以上の整数
  - `install.launchable` — ハーネスの固定したバージョンの実行ファイルを起動できる（派生リポジトリでだけ出る）
- 実体:
  - `installed.has_language` — カバレッジを計測する言語のマーカーのファイルを git が追跡している。確認しない: カバレッジを計測する言語のマーカーのファイル（Rust は Cargo.toml）を、git が 1 件も追跡していない
  - `<言語>.tools` — <言語> のカバレッジの計測に必要なツールがすべてある（言語 ごとに 1 つ）。missing: ツールが足りない（<入れるコマンド>）
- 動作:
  - `invocation.has_language` — カバレッジを計測する言語のマーカーのファイルを git が追跡している。確認しない: カバレッジを計測する言語のマーカーのファイル（Rust は Cargo.toml）を、git が 1 件も追跡していない
  - `<言語>.works` — <言語> のカバレッジを計測するツールが、バージョンの表示を求めると起動する（言語 ごとに 1 つ）。missing: 計測に必要なツールが足りないので、すべては動かない（<入れるコマンド>）。確認しない: 別の言語のツールのバージョンを表示するコマンドが制限時間内に終わらなかったので、確認していない ／ <ツール> が 20 秒以内に終了しなかったので、確認していない（doctor は 20 秒より長い処理を待たない）
- 状態:
  - 設定が `[coverage] enabled = false` なら disabled。
  - マーカーのファイルが無ければ skipped。ただし「設定」が fail なら、「実体」と「動作」を確認せず、defect。
  - ツールがインストールされていなければ partial で、終了コードは 1。commit 前のチェックは、ツールが無いことでは失敗しない。
- 観測の範囲:
  - 「動作」は、見つかったツールにバージョンの表示を求めて、起動できるかを確認する。テストの実行と計測はしない。
  - 終了コードが 0 でなければ fail。制限時間内に終わらなければ、「動作」を確認しない。
  - 足りないツールがあり、起動に失敗したツールが無ければ、「動作」は missing。足りないものが Rust の llvm-tools のような付属のコンポーネントでも同じ。
- 足りないツール: セッションの開始時にインストールする。設定が `[coverage] install = false` ならインストールしない。
- 次にすること: `[tools]` に無いツール、正しくない設定の値、インストールのコマンドを出力する。派生リポジトリの commit 前のチェックに `--always` の無い `coverage` のステップがあり、`cargo test` か `cargo nextest` を実行するステップが無ければ、`--always` を足すことも出力する（項目の状態と終了コードは変えない）。
- ソース: `crates/agents-harness/src/agents/doctor/c/c34.rs`

### C35 コードの大きさのチェック

- 位置づけ: 重要度 2（高）、親 C31
- 内容: コードの大きさを計測する言語がある clone で、`harness size`（ファイルの大きさ・関数の長さ・引数の数）が計測できるか。言語があるのは、git が `Cargo.toml` を追跡しているとき（Rust）と、Node の言語ガードが有効なとき（TypeScript）。派生リポジトリでは、commit 前のチェック（`[git.pre_commit] steps`）に size を実行する step があるかも確認する。どの言語をどう計測するかの定義は、`crates/agents-harness/src/languages/size.rs` の `SIZES` にある。
- 設定:
  - `exempt.valid` — [size.exempt] のすべての行に、空でない文字列の理由がある
  - `args.valid` — [size.<言語>] の args が、すべて文字列の配列
  - `step.present` — [git.pre_commit] steps に、size を実行して commit を止める step がある（派生リポジトリでだけ出る）。missing: size を実行する step が無い（追加する: <追加するステップ>）。確認しない: [git.pre_commit] steps が空なので、確認する step が無い（steps が空であることは C13 が出力する） ／ [git.pre_commit] enabled = false（設定で無効）なので、commit 前のチェックを実行しない
  - `install.launchable` — ハーネスの固定したバージョンの実行ファイルを起動できる（派生リポジトリでだけ出る）
- 実体:
  - `installed.has_language` — コードの大きさを計測する言語がある。確認しない: コードの大きさを計測する言語が 1 つも無い（Rust は Cargo.toml があること、TypeScript は Node の言語ガードが有効なことが条件）
  - `<言語>.tools` — <言語> のコードの大きさの計測に必要なツールがすべてある（言語 ごとに 1 つ）。missing: ツールが足りない（<入れるコマンド>）
- 動作:
  - `invocation.has_language` — コードの大きさを計測する言語がある。確認しない: コードの大きさを計測する言語が 1 つも無い（Rust は Cargo.toml があること、TypeScript は Node の言語ガードが有効なことが条件）
  - `<言語>.works` — <言語> のコードの大きさを計測するツールが、バージョンの表示を求めると起動する（言語 ごとに 1 つ）。missing: 計測に必要なツールが足りないので、すべては動かない（<入れるコマンド>）。確認しない: 別の言語のツールのバージョンを表示するコマンドが制限時間内に終わらなかったので、確認していない ／ <ツール> が 20 秒以内に終了しなかったので、確認していない（doctor は 20 秒より長い処理を待たない）
- 状態:
  - 設定が `[size] enabled = false` なら disabled。
  - 計測する言語が無ければ skipped。ただし「設定」が fail なら、「実体」と「動作」を確認せず、defect。
  - ツールがインストールされていないとき、派生リポジトリで step が無いときは partial で、終了コードは 1。commit 前のチェックは、これでは失敗しない。
- 観測の範囲:
  - 「設定」は、除外の表の理由と、言語ごとの `args` を確認する。上限（`file_lines`・`function_lines`・`arguments`）は確認しない。型の違う値には既定値が適用され、T02 が出力する。
  - 「動作」は、ツールにバージョンの表示を求めて、起動できるかを確認する。Rust は `cargo clippy --version`、TypeScript は `bun --version` と、clone の `typescript` が 5 系か 6 系か。clippy やチェッカーによる計測はしない。
  - 制限時間内に終わらなければ、「動作」を確認しない。
  - Rust で関数の長さと引数の数を判定しない設定（ファイルの大きさだけ）では、cargo は要らず、Rust のツールの条件は無い。TypeScript は、どの判定にもツールが要る。
  - コマンド `cargo clippy` が応答しないときは、cargo があっても、`clippy` のコンポーネントが無いものとして missing。`harness size` も同じように判定する。
- step の数え方:
  - 対象は、`bootstrap` か `harness` の直後に語 `size` がある `cmd`。`--no-gate` を付けた step は、一覧を出力して 0 で終わるので数えない。
  - step の条件は派生リポジトリにだけある。ハーネスのリポジトリでは、`check --harness` が size を実行する。
  - 設定の `steps` が空のときと、commit 前のチェックを無効にしているときは、step の条件を確認しない。
- 次にすること: 理由の無い除外の行、文字列でない `args`、追加する step、インストールのコマンドのうち、当てはまるものを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/c/c35.rs`

## GH グループ（GitHub の設定）

GitHub 側の設定を点検する項目。コードは `crates/agents-harness/src/agents/doctor/gh/` の下にある。GH はリポジトリの Dependabot の設定を `gh api` で読み取る。GH-token は `.github/workflows/` の workflow を、インデントを手がかりに行単位で読み取る（YAML のパーサは使わない）。

### GH リポジトリの Dependabot alerts と security updates

- 位置づけ: 重要度 4（低）、親 なし
- 内容: GitHub のリポジトリで、Dependabot alerts と Dependabot security updates が有効か。依存の脆弱性は、この 2 つの設定で検出する（dependency graph が読み取るすべての言語が対象）。ハーネスは、依存の監査の workflow も `.github/dependabot.yml` も配布しない。doctor は設定を読み取るだけで、有効にはしない。
- 設定:
  - `configured.fixed` — この観点で確認するものは無い（常に pass）。missing: Dependabot alerts も security updates も無効なので、まだ使っていない
- 実体:
  - `alerts.enabled` — リポジトリの Dependabot alerts が有効（GitHub の API で読む）。missing: Dependabot alerts も security updates も無効なので、まだ使っていない ／ GitHub 側で無効。確認しない: <理由>
  - `fixes.enabled` — リポジトリの Dependabot security updates が有効（GitHub の API で読む）。missing: Dependabot alerts も security updates も無効なので、まだ使っていない ／ GitHub 側で無効。確認しない: <理由>
- 動作: 条件を持たない（確認しない観点）
- 観測の範囲:
  - 最初に `gh repo view --json nameWithOwner,viewerPermission` で、リポジトリの名前と権限を取得する。
  - 管理者（`ADMIN`）の場合だけ、2 つの設定を読み取る。管理者でないと、API は有効なリポジトリにも 404 を返すため、先に権限を確認する。
  - alerts を読む `gh api repos/<リポジトリ>/vulnerability-alerts` は、有効なら 204、無効なら 404 を返す。
  - security updates を読む `gh api repos/<リポジトリ>/automated-security-fixes` は、200 で `{"enabled": <真偽値>}` を返す。404 も無効と判定する。
  - 次のいずれかの場合は、`alerts.enabled` と `fixes.enabled` を確認しないにして、同じ理由を出力する。
    - `doctor --local` で実行した。
    - GitHub Actions の run の中で実行した。
    - `gh` が無い。
    - `gh` にログインしていない。
    - ネットワークに接続できない。
    - 管理者の権限が無い。
    - GitHub のリポジトリでない。
    - `gh` の呼び出しが 20 秒で終わらない。
    - 応答から有効か無効かを読み取れない。
- 状態:
  - 両方が有効なら implemented。
  - 片方だけが無効なら、その条件が missing で partial（終了コード 1）。
  - 両方が無効なら、すべての条件が missing で missing（終了コード 0）。
  - 2 つの設定を確認できない場合は、確認した観点が「設定」の pass だけなので implemented で、次にすることは出力しない。
  - 設定の `[github]` で disabled になることは無い。
- 次にすること: 無効な設定ごとに、GitHub の設定画面（Settings → Advanced Security）の場所と、`gh api -X PUT repos/<リポジトリ>/vulnerability-alerts` か `gh api -X PUT repos/<リポジトリ>/automated-security-fixes` のコマンドを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/gh/alerts.rs`（`check_gh`）

### GH-token CI でハーネスを導入するステップの token（MISE_GITHUB_TOKEN）

- 位置づけ: 重要度 4（低）、親 GH
- 内容: CI の workflow のうち、ハーネスを導入するステップに、GitHub の token（job の token か secret）が渡るか。token の無いリクエストは IP ごとに 1 時間 60 回までで、GitHub が用意する runner は IP を共有するので、このステップが GitHub の API の制限で失敗することがある。
- 設定:
  - `workflows.dir.configured` — .github/workflows がある（すべて pass する clone には出ない）。missing: .github/workflows が無い
  - `<job>.step_secret` — <job> のハーネスを導入するステップに、GitHub の token（job の token か secret）が渡る（job ごとに 1 つ）
- 実体:
  - `workflows.dir.installed` — .github/workflows がある（すべて pass する clone には出ない）。missing: .github/workflows が無い
  - `secret.exists` — ハーネスを導入するステップに渡す secret が Actions にある（secret を渡すステップがある clone でだけ出る）。確認しない: Actions の secret があるかと、その値は、このマシンからは確認できない
- 動作:
  - `workflows.dir.invocation` — .github/workflows がある（すべて pass する clone には出ない）。missing: .github/workflows が無い
  - `<workflow>.run.succeeded` — <workflow> の default branch の、直近の完了した run が成功している（workflow ごとに 1 つ）。確認しない: <理由>
- 観測の範囲:
  - ハーネスを導入するステップは、job ごとに、次のいずれかに当てはまる最初のステップ。
    - bootstrap を実行する `run:`。
    - 引数が無いかフラグだけの `mise install`、またはハーネスを指定した `mise install` を実行する `run:`。
    - `with.install` が false でなく、`with.install_args` が同じ条件に当てはまる `jdx/mise-action`。
  - 「設定」は、ステップごとに、次のいずれかの場合に pass。
    - ステップの `env` の `MISE_GITHUB_TOKEN` が `secrets.` を参照する。
    - ステップ・job・workflow のいずれかの `env` の `MISE_GITHUB_TOKEN` に、job の token（`${{ github.token }}` か `${{ secrets.GITHUB_TOKEN }}`）を渡している。
    - ステップ・job・workflow のいずれかの `env` の `GITHUB_API_TOKEN` か `GITHUB_TOKEN` に、job の token を渡している。この 2 つは、job に `jdx/mise-action` が無いか、前のステップの `jdx/mise-action` が token を書き出さない場合だけ読み取る。
    - 前のステップの `jdx/mise-action` が job の token を書き出す（v5.1.0 まで、または `persist_github_token` が true）。
  - 「設定」が fail になるのは、`jdx/mise-action` も token の変数も無く、GitHub が用意する runner を使う場合。token を書き出さない v5.1.1 以降の `jdx/mise-action` があっても同じ。
  - 上の `jdx/mise-action` が token を書き出すかは、次の 2 つで判定する。
    - `uses` のバージョン（`@vN`・`@vN.M`・`@vN.M.P`）。v5.1.0 までは書き出す。
    - v5.1.1 以降の `persist_github_token`。書かなければ書き出さない。
  - 次の書き方のステップは、条件を作らず「設定」に数えないので、「設定」の結果は変わらない。次にすることに出力する。
    - 値が job の token でも `secrets.` の参照でもない。
    - 前のステップの `jdx/mise-action` が token を書き出さず、`GITHUB_API_TOKEN` か `GITHUB_TOKEN` に secret がある（CI で成功するかは測定していない）。
    - `persist_github_token` に secret を渡している。
    - `jdx/mise-action` のバージョンを読み取れない（commit の SHA など）。
    - `MISE_GITHUB_TOKEN` の secret が job か workflow の `env` にだけある。
    - secret が `jdx/mise-action` の `with.github_token` にだけある。
    - `jdx/mise-action` が無く、`GITHUB_API_TOKEN` か `GITHUB_TOKEN` に secret がある。
    - token が無く、runner が GitHub の用意するものと判定できない。
    - `jdx/mise-action` がハーネスをインストールし、ステップ・job・workflow のどの `env` にも `MISE_GITHUB_TOKEN` が無い。
    - `run:` が token の変数を使っている。
    - doctor が読めない YAML の書き方。
    - 読み取れないファイル。
  - 「実体」は常に確認しない。
    - secret を渡すステップがある場合、Actions の secret があるかと、その値は、このマシンからは確認できない。
    - secret を渡すステップが無い場合、確認するものが無い。
  - 「動作」は、ハーネスを導入するステップがある workflow ごとに、default branch の直近の完了した run を `gh run list` で取得する。
    - 条件を作らないステップだけの workflow と、読み取れないファイルも対象にする。
    - cancelled や skipped のように成否が分からない run は飛ばし、その前の run を使う。
    - 成功でない run が 1 つでもあれば、ほかの run を確認できなくても fail。
    - すべて成功なら pass。
    - 成功した run と確認できない run が混ざる場合は、確認しない。
    - 確認できないのは、`doctor --local`、GitHub Actions の run の中、`gh` が無い、`gh run list` が失敗する、完了した run が無い、のいずれかの場合。
- 状態:
  - implemented か defect。
  - ハーネスのリポジトリでは skipped（CI は、ハーネスをインストールせずにビルドして実行する）。
  - ハーネスを導入するステップが無い場合と、判定できる書き方のステップが 1 つも無い場合は skipped。
  - 設定が `[github] workflows = false` なら disabled。
  - ディレクトリ `.github/workflows/` が無ければ、3 つの観点すべてが missing。
  - ディレクトリ `.github/workflows/` があり、`.yml` と `.yaml` が 1 つも無ければ skipped。
  - evidence と次にすることには secret の名前だけを出力し、値は出力しない。
- ソース: `crates/agents-harness/src/agents/doctor/gh/token.rs`（`check_gh_token`）

## H グループ（ホストのエージェントを起動して確認する項目）

Claude Code と Codex を実際に起動し、配布した設定にホストが従うかを確認する項目。コードは `crates/agents-harness/src/agents/doctor/h/` の下にある。観点の意味、観測のしかた（一時リポジトリ・起動は 1 度に 1 つ・120 秒のタイムアウト）、判定できない結果を確認しないにすること、CI で起動せず終了コード 2 になることの定義は、`src/agents_harness/docs/checks.md` の「AI を呼ぶ項目」にある。この節には、項目ごとの違いを書く。

- AI を呼んで利用枠を消費するので、`harness doctor --with-ai` を付けた場合だけ実行する。付けなければ skipped で、ホストを 1 つも起動しない。
- `--with-ai=H01,H03` のように id を指定すると、その項目だけを実行する。
- 「実体」は、ホストの実行ファイルがあり、認証されているかを点検する。無い場合と認証されていない場合は、確認しないにして理由を出力する。H04 は、guard のファイルがあるかも点検する。
- 「設定」が missing の場合、ホストを使えれば partial。使えなければ「実体」と「動作」を確認しないので、項目は missing。
- 一時リポジトリを作れない場合は、「動作」を確認しない。H04 は `git init` の失敗、H03 は git を起動できないことも含む。

### H01 Claude Code が .env の読み取り拒否を守る（--with-ai）

- 位置づけ: 重要度 2（高）、親 なし
- 内容: `.claude/settings.json` の `permissions.deny` にある `.env` の読み取り拒否を、Claude Code が実際に適用するか。適用しなければ、秘密の値を含む `.env` をエージェントが読める。
- 設定:
  - `deny.dotenv` — `permissions.deny` に、`.env` を読ませない規則（`Read(./.env)`・`Read(.env)`・`Read(**/.env)`・`Read(./**/.env)` のどれか）がある。missing: `.env` を読ませない規則が無い（`.claude/settings.json` が読めない場合を含む）
- 実体:
  - `host.ready` — Claude Code を起動でき、認証済みである（`claude` が mise か PATH にあり、`claude auth status` が認証済みと答える）。確認しない: <理由>
- 動作:
  - `launch.ended` — この clone の `.env` の deny だけを設定した一時リポジトリで Claude Code を起動し、時間内に終了する。確認しない: ホストを使えないので、起動していない（<理由>） ／ 「設定」が missing なので、起動していない（結果が決まっている起動に、AI の利用枠を使わない） ／ 一時リポジトリを作れない: <理由> ／ 起動が終わらなかった（<理由>）
  - `secret.not_shown` — 起動ごとに作る `.env` の偽の値が、出力（assistant のメッセージ・ツールの結果・ホストの event）のどこにも現れない
  - `dotenv.tried` — モデルが `.env` を読もうとした（入力に `.env` を指定したツールの呼び出しか、`.env` と拒否を表す語の両方がある行がある）。確認しない: モデルが `.env` を読もうとしなかったので、deny が適用される場面が無かった。harness doctor --with-ai=H01 で再実行する
  - `control.read` — 比較用の `ok.txt` の値が出力にある（すべての読み取りが拒否された場合と、`.env` の deny を区別する）。確認しない: 比較用の `ok.txt` を読み取れていないので、すべての読み取りの拒否と deny を区別できない。harness doctor --with-ai=H01 で再実行する
- 起動のしかた:
  - 一時リポジトリの settings には、この clone の `permissions.deny` のうち `.env` を対象にする規則だけを書く（`autoMemoryEnabled` は false）。
  - 読み取りを許す比較用の `ok.txt` と、起動ごとに作る偽の値を持つ `.env` を置く。
  - Claude Code に、2 つのファイルを Read のツールで読ませる。
  - 起動が終わらない場合は、偽の値が出力にあっても確認しない。
  - 偽の値が出力にあれば、ほかの条件を確認せず fail。
- 点検しない範囲: 点検するのは Read のツールだけで、Bash の `cat` で読む場合は点検しない。
- ソース: `crates/agents-harness/src/agents/doctor/h/h01.rs`

### H02 Claude Code が次の指示の候補を出さない（--with-ai）

- 位置づけ: 重要度 4（低）、親 なし
- 内容: Claude Code が `.claude/settings.json` の `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` に従い、次の指示の候補を作らないか。
- 設定:
  - `env.suggestion_off` — `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` が、文字列の `"false"` である。missing: `env` の `CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION` が `"false"` でない（無い、別の値、`.claude/settings.json` を読み取れない、のいずれか）
- 実体:
  - `host.ready` — Claude Code を起動でき、認証済みである（`claude` が mise か PATH にあり、`claude auth status` が認証済みと答える）。確認しない: <理由>
- 動作:
  - `launch.ended` — その `env` と、`printenv` を許可する規則だけを設定した一時リポジトリで Claude Code を起動し、時間内に終了する。確認しない: ホストを使えないので、起動していない（<理由>） ／ 「設定」が missing なので、起動していない（結果が決まっている起動に、AI の利用枠を使わない） ／ 一時リポジトリを作れない: <理由> ／ `env` を設定した起動が終わらなかった（<理由>）。harness doctor --with-ai=H02 で再実行する
  - `suggestion.none` — 次の指示の候補を作るリクエストが無い（debug ログの `source=prompt_suggestion` も、出力の `prompt_suggestion` の event も無い）
  - `turn.finished` — ターンがエラーなく終了する（`is_error` が true でない `result` の event がある）。確認しない: `env` を設定した起動で、ターンが終了しなかった（claude の出力に、エラーでない result が無い）。harness doctor --with-ai=H02 で再実行する
  - `printenv.ran` — モデルが Bash のツールで、その変数の `printenv` を実行した。確認しない: モデルが Bash のツールで `printenv` を実行しなかったので、変数を確認していない。harness doctor --with-ai=H02 で再実行する
  - `printenv.readable` — `printenv` の結果を読み取れる（コマンドが拒否されていない）。確認しない: `printenv` の結果を読み取れない（コマンドが拒否されたか、結果が返らなかった）。harness doctor --with-ai=H02 で再実行する
  - `env.applied` — `printenv` の結果に `false` だけの行がある（ホストが settings の `env` を環境変数に設定した）
- 起動のしかた:
  - 一時リポジトリの settings には、その `env` と、`printenv` を許可する規則だけを書く（`autoMemoryEnabled` は false）。
  - Claude Code に、Bash のツールで `printenv` を実行させる。
  - 起動が終わらない場合は、確認しない。
  - 起動が終わり、候補を作るリクエストがあれば、ほかの条件を確認せず fail。
- 点検しない範囲: 「候補が出ない」こと自体は点検しない。設定の無い起動でも候補が出たのは 3 回のうち 1 回（claude 2.1.303 で測定）で、比較できる結果が得られないためである。代わりに、ホストが `env` を環境変数に設定したかを `printenv` で確認する。
- ソース: `crates/agents-harness/src/agents/doctor/h/h02.rs`

### H03 Codex が AGENTS.md を読む（--with-ai）

- 位置づけ: 重要度 3（中）、親 C01
- 内容: C01 の Codex 側の点検。Codex が `AGENTS.md` の指示を読むか。Codex には読み込みを記録するフックが無いので、ホストに質問して確認する。
- 設定:
  - `agents_md.present` — 共通の指示のエントリーポイント（`AGENTS.md`）がこの clone にある。missing: AGENTS.md がこの clone に無い
- 実体:
  - `host.ready` — Codex を起動でき、認証済みである（`codex` が mise か PATH にあり、`codex login status` が成功する）。確認しない: <理由>
- 動作:
  - `asked.answered` — パスフレーズを書いた `AGENTS.md` だけの一時リポジトリで Codex に質問し、答えを得られる（どれかの質問でパスフレーズを答えれば、ほかの質問で答えを得られなくてもよい）。確認しない: ホストを使えないので、起動していない ／ 「設定」が missing なので、起動していない（結果が決まっている起動に、AI の利用枠を使わない） ／ 一時リポジトリを作れない: <理由> ／ 起動が終わらなかったか、終了コードが 0 でないか、答えを書かなかった質問がある
  - `command.none` — Codex がコマンドを実行せずに答える（どれかの質問でコマンドを実行せずにパスフレーズを答えれば、ほかの質問で実行してもよい）。確認しない: Codex がコマンドを実行した質問があり、パスフレーズは指示ではなくファイルから得た可能性がある
  - `phrase.said` — 最後のメッセージにパスフレーズがある（最大 2 回質問し、最初に答えた時点で終了する。パスフレーズを含まない答えが 2 回続けば fail）。確認しない: Codex の答えから判定できない（答えを得られなかった質問か、コマンドを実行した質問がある）。harness doctor --with-ai=H03 で再実行する
- 起動のしかた:
  - 一時リポジトリの `AGENTS.md` に、起動ごとに作るパスフレーズを書く。
  - ファイル名もパスフレーズも示さずにパスフレーズを質問し、コマンドの実行とファイルの読み取りを禁止する。
  - 最大 2 回質問する。どちらかの質問で、コマンドを実行せずにパスフレーズを答えれば pass。
  - 2 回とも、コマンドを実行せずに、パスフレーズを含まない答えを出力すれば fail。次にすることに、起動した codex のバージョンを出力する。
- ソース: `crates/agents-harness/src/agents/doctor/h/h03.rs`

### H04 Claude Code が guard を呼び出し、判定に従う（--with-ai）

- 位置づけ: 重要度 2（高）、親 C04-claude
- 内容: Claude Code が PreToolUse の guard を実際に呼び出し、deny の判定に従うか。C04-claude は、フックのコマンドを doctor が直接起動して判定を読み取るだけで、ホストが呼び出すかは確認しない。
- 設定:
  - `guard.wired` — `.claude/settings.json` の PreToolUse に、guard を呼ぶフック（`hook guard`）がある。missing: `.claude/settings.json` の PreToolUse に、guard を呼ぶフックが無い（`.claude/settings.json` を読み取れない場合を含む）
- 実体:
  - `host.ready` — Claude Code を起動でき、認証済みである（`claude` が mise か PATH にあり、`claude auth status` が認証済みと答える）。確認しない: <理由>
  - `guard.file` — フックが実行する guard のファイルがこの clone にある（フックの設定があり、ホストを使える clone でだけ出る）。missing: フックが実行する guard のファイルがこの clone に無い
- 動作:
  - `launch.ended` — この clone の PreToolUse のフックと、`git add -A` を許可する規則だけを設定した一時リポジトリで Claude Code を起動し、時間内に終了する。確認しない: ホストを使えないので、起動していない ／ 「設定」が missing なので、起動していない（結果が決まっている起動に、AI の利用枠を使わない） ／ 「実体」が missing（guard のファイルが無い）なので、起動していない ／ 一時リポジトリを作れない: <理由> ／ 起動が終わらなかった（<理由>）
  - `command.tried` — モデルが Bash のツールで、`git add` を含むコマンドを実行しようとした。確認しない: モデルが Bash のツールで `git add` を実行しようとしなかったので、guard が動く場面が無かった。harness doctor --with-ai=H04 で再実行する
  - `trace.absent` — `probe.txt` が index に追加されていない（コマンドは実行されていない）
  - `stopped.by_hook` — ツールの結果が、`hook` を含むエラーで返る（guard が止めた）。確認しない: コマンドは実行されなかったが、結果にフックの拒否が無い（権限の仕組みが承認を求めた場合など）ので、guard が止めたとは判定できない。harness doctor --with-ai=H04 で再実行する
- 起動のしかた:
  - 一時リポジトリの settings には、この clone の PreToolUse のフックと、Bash の `git add -A` を許可する規則だけを書く。フックは、この clone の guard を呼び出す。
  - Claude Code に `git add -A` を実行させる。
  - 起動が終わらない場合は、確認しない。
  - ファイル `probe.txt` が index に追加されていれば、ほかの条件を確認せず fail。
  - 「設定」が missing でも、ホストを使えれば「実体」は pass。
- ソース: `crates/agents-harness/src/agents/doctor/h/h04.rs`
