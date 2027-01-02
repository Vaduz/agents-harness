# 決まった時点（フェーズ）で回すコマンドの決定

リポジトリが設定に書いたコマンドを、エージェントの作業の決まった時点（フェーズ）で、ハーネスが回す仕組みに関する決定を置く。
置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、使い方は
[docs/commands.md / phases](../commands.md#phases)と
[src/agents_harness/docs/configuration.md / [phase] の節](../../src/agents_harness/docs/configuration.md#phase-の節)にある。
同じように設定のコマンドを回す `[[watch.after_pull]]` は
[docs/dashboard.md / afterPull](../dashboard.md#afterpull)にあり、Worker の追加で起動の行を設定から組む線引きは
[docs/decisions/restart.md / Worker の数は設定の最小と最大の範囲で harness workers が足し引きする](./restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする)にある。

# 決まった時点（フェーズ）に回すコマンドを設定に書き、確認なしで回す

- 症状: Worker の clone の build の置き場が、動いている間に増え続け、誰も消さなかった。実測（2026-11-11）: 複数の clone の `target/` の合計が約 780 GB になり、`/` の空きが 4.8 GB まで減って、試験が落ちた。掃除の 2 日後（2026-11-13）も、動いている 3 つの clone の `target/` は 48 GB・39 GB・39 GB だった。ハーネスは言語を知らない作りなので、特定の言語の置き場を決め打ちで消す処理は入れられない。ハーネスに、Worker を使い始めるときや担当が終わったときなどの決まった時点で、リポジトリが決めたコマンドを回す仕組みは無かった（在ったのは、watch が pull した後に回す `[[watch.after_pull]]` と、commit の前の検査だけ）。
- 決定:
  - 設定の `[[phase.<フェーズ>]]`（表の配列）に、フェーズごとのコマンドを書く。フェーズは 4 つ: `worker_add`（`harness workers add` が、clone を用意した後、ペインを開く前）・`worker_remove`（`harness workers remove` が、ペインを閉じた後）・`task_accept`（`harness tasks accept` が、受け入れを記録した後）・`session_start`（Claude のセッションの開始）。既定は、どのフェーズにもコマンドが無いこと（何も回さない）。
  - 行のキーは `[[watch.after_pull]]` と同じ形に、`label`・`command`・`args` を揃え、`timeout_seconds` と `required` を足す。行の読みは `after_pull` と同じ部品（行ごとに誤りを報告して除く・未知のキーを断る）を使う。`run_on` は pull の届くパスの絞りなので持たない。
  - ハーネスが、そのフェーズの時点で、書いた順に 1 つずつ、対象の clone のルートで、確認なしで回す。shell は通さない（`command` と `args` をそのまま起動する）。`[[watch.after_pull]]` は、`[watch]` の中にそのまま残す。
  - 確認なしで回ることは、ユーザの決定（2026-11-13）。承認は持たない（`harness schedule approve` のような承認の記録は作らない）。許可の規則で確認なしに通る下位コマンド（`harness workers`・`harness tasks`・`harness restart`）から、設定のコマンドが回る道が 1 つ増える。`docs/decisions/restart.md` の「配置が名指すコマンドを、許可の規則で確認なしに通さない」線引きの、`workers add` が起動の行を組む部分は変えない（起動の行は `[launch]` から組む）。変わるのは、フェーズのコマンドが、その行とは別に、確認なしで回る点。
  - 下位コマンド `harness phases list [--json] [--check]` を足す。配線の許可の規則には何も足さない。
- 理由と却下した案:
  - `[[watch.after_pull]]` をフェーズの 1 つに畳む案は、走らせる側（watch の tree の runtime・mise の環境・イベントの欄）が違い、設定のキーを壊すので採らなかった。形と読み手は揃えたので、あとで畳むことはできる。`[[watch.servers]]` の `pre_start` は、コマンドでなく npm script の名前で、package manager が走らせるので、揃えなかった。
  - 承認を要る案（定義の hash を clone の外に記録し、持ち主が端末で承認する）は、ユーザが採らなかった。理由の側の事実: 設定のコマンドを確認なしで回す道は、既にある。commit の前の検査（`FORMAT_COMMAND`・`LINT_COMMAND`・`CHECKS`）は、エージェントが設定に書いて `git commit` すれば回り、`[[watch.after_pull]]` は、pull で届いた設定を watch が回す。残る危険（信頼していない由来のリポジトリの `[[phase.*]]` を、読まずに使うこと）は、文書に書く（`src/agents_harness/docs/configuration.md` と `-h`）。回すのは、次の決定のとおり HEAD に commit した定義だけにして、書きかけは回さない。
  - Worker の側の `tasks assign` で回す案は、次の「動いているセッションがある clone では回さない」で却下した。
- 出どころ: 2026-11-13。ユーザの決定（決まった時点を複数定義し、それぞれの時点のコマンドを、派生リポジトリが設定で自由に書ける形にする・フェーズの一覧・失敗の扱い・承認を持たない）、Organizer の確認、Worker の設計と実装。

# 回す定義は HEAD に commit した設定のものだけにする

- 症状: 設定は commit されたファイルで、作業ツリーには書きかけの編集がありうる。エージェントが書きかけのまま `harness workers add` を打つと、書きかけのコマンドが確認なしで回る。
- 決定:
  - フェーズごとの定義は、`git show HEAD:.config/agent-harness.toml` で読み、作業ツリーのファイルは読まない（`config::committed::section_at`。読み方の決まりは [HEAD に commit した設定を読む決まりは 1 つにする](./config.md#head-に-commit-した設定を読む決まりは-1-つにする)）。HEAD に設定が無い・commit が無いときは、何も書いていないとして扱い、git を起動できない・commit した文が TOML でないときは、理由を言って何も回さない。
  - どの HEAD か: Organizer の側の 3 つ（`worker_add`・`worker_remove`・`task_accept`）は Organizer の clone の HEAD で、`session_start` はそのセッション自身の clone の HEAD。Worker の clone で Worker のエージェントが自分の設定に commit したものは、Organizer のプロセスが回さない（`workers add` が起動の行を Organizer の commit した設定から組むのと同じ）。
  - 作業ツリーの設定が HEAD と違うときに、操作を断ることはしない（`tasks accept` と SessionStart を、設定が汚れているだけで止めないため）。`phases list` は、違うときにそう言い、回るのは HEAD の側だと添える。
  - 速い道: 作業ツリーの設定が `phase` の語に一度も触れなければ、git を起動しない。作業ツリーが HEAD より少なく言うだけなので、回らないものが増えるだけで、回るはずでないものは回らない。
- 確認（2026-11-13、このマシン、開発用の build、負荷 17）: SessionStart の `session-start-tools` の hook を、設定に `phase` の無い clone で 20 回回した 1 回あたりは 35 ミリ秒。`[phase]` の節があり、コマンドが 1 つも無い clone（速い道を通らず、`git show` と読みを通る）は 45 ミリ秒（増分 10 ミリ秒）。フェーズにコマンドが無いときの増分は、速い道で 0（設定のファイルを読むだけ）、通らなくても約 10 ミリ秒。
- 出どころ: 2026-11-13。Organizer の確認（作業ツリーの書きかけは回さない。`session_start` の hook の中で HEAD の設定を読む所要を数字で書く）、Worker の実装。

# 失敗は警告して続け、required の行だけが元の操作を止める

- 症状: フェーズの使い道は掃除と温めで、失敗が元の操作（Worker を足す・外す・受け入れる）より重くなる場面が少ない。止めると、掃除が 1 つ失敗するたびに Worker が足せず、受け入れが記録されない。
- 決定:
  - コマンドが 0 以外で終わった・signal で終わった・期限を過ぎた・起動できなかったときは、1 つの警告（終了コードか期限・出力の末尾 20 行・出力の全文を書いたファイル）を出して、元の操作を続ける。操作の終了コードは 0 のまま。後の行も、そのまま回す。
  - 行に `required = true` と書くと、その行の失敗で、後の行を回さず、元の操作を続けない。`worker_add` は、clone を用意した後・ペインを開く前で止まり、ペインを開かず、clone は残る（終了コード 1）。`worker_remove` と `task_accept` は、元の操作が済んだ後に回すので戻せない。警告を出し、終了コードを 1 にするだけ（受け入れの記録は残る）。
  - `session_start` には `required` を書けない。止める元の操作が無く、セッションの開始を妨げてはならない。
  - 期限は `timeout_seconds`（1〜3600、既定 600。`session_start` は 1〜300、既定 60）。期限を過ぎたコマンドは、プロセスグループごと止め（SIGTERM、猶予の後に SIGKILL）、子のプロセスが残らない。`session_start` の期限は、hook の 600 秒の中で、hook が元々行う作業（自動のバージョンアップ・linter と coverage の道具の導入）と一緒に収める。hook の予算の残りを、コマンド全部の合計の上限にもする（残りが無ければ、後の行は回さない）。
  - 設定に誤り（未知のキー・`command` が無い・期限の範囲外・`session_start` の `required`・無いフェーズの名前）があるときは、理由を言って、そのフェーズの何も回さない。操作は続ける。
- 理由と却下した案: フェーズごとに既定の扱い（止める・続ける）を持つ案は、行ごとの 1 つのキーに絞る方が読みやすいので採らなかった。`session_start` の期限を 600 秒そのままにする案は、ほかの作業の分が無くなるので採らなかった。
- 出どころ: 2026-11-13。ユーザの決定（既定は警告して続ける・行ごとに `required = true` で止める）、Worker の実装。

# 動いているセッションがある clone では回さない

- 症状: フェーズのコマンドは、build が使うものを消しうる。build している最中の clone で回すと、build が壊れる。
- 決定:
  - フェーズごとに、その clone のセッション（`harness sessions` の読み手が読む、作業ディレクトリが clone か、その下のもの）に求めることを決める。`worker_add` は、セッションが 1 つも居ないこと（新しい clone か、`workers remove` で残した clone）。`worker_remove` は、確認しない（`workers remove` が idle と clone の状態を確かめ、ペインを閉じた後）。`task_accept` は、セッションが全部 idle であること（busy・waiting・状態を読めないときは、回さず理由を 1 行出して、操作は続ける。`workers remove` が idle を確かめる条件と同じ）。`session_start` は、これを回すセッション自身のほかにセッションが居ないこと。
  - 同じ clone で 2 つのフェーズが同時に回らないよう、リポジトリの置き場（clone の外の `phases/<リポジトリの鍵>/`）に clone ごとの lock を置く。取れなければ、回さず 1 行出す。
  - `task_assign`（`harness tasks assign`）にはフェーズを置かない。割り当ての時点で Worker の clone には生きたセッションが居て、idle と読んだ直後に Worker が build を始める競合が残り、Organizer のプロセスが、動いている clone の置き場を消す形になる。`restart` の前にも置かない（止める対象のセッションの clone で回ることになり、同じ競合を持つ）。新しい担当の頭の掃除は、前の担当が終わった時点（`task_accept`）と、`restart --new` の後の新しいセッションの頭（`session_start`）が受け持つ。
- 理由と却下した案: Worker の側（割り当てを受けたセッションの頭・`tasks brief`）で回す案は、割り当てはメッセージで届き、新しいセッションが始まるとは限らず、`brief` は読むだけの下位コマンドで、書くものにしないので却下した。Organizer が Worker の clone に書くことは、`workers add` が元々していて（origin から作る・`worker_copy_files` を写す）、セッションの居ない clone だけなので、規則「他のセッションの作業ディレクトリを踏まない」の趣旨（片方の使い捨てを、もう片方が本物と取り違える・片方の作業を壊す）には当たらない。
- 出どころ: 2026-11-13。Organizer の確認、Worker の設計と実装。
- 追記（2026-12-30。configuration.md の文書の書き直しで移した）:
  - `tasks assign` と `restart` の前にフェーズを置かない理由 — 動いているセッションのある clone を、別のプロセスが書く形になる。

# session_start は Claude だけで、SessionStart の session-start-tools の最後で回す

- 症状: セッションの開始で回すコマンドは、新しい会話の頭で、作業を始める前に回したい（掃除・依存の取り込み）。
- 決定:
  - Claude の SessionStart の hook は、`session-start`（期限 15 秒）と `session-start-tools`（期限 600 秒）の 2 つに分かれ、前者は短い前提で、後者は導入を待てる。フェーズは後者の最後（自動のバージョンアップと、linter・coverage の道具の導入の後）で、残りの予算の中で回す。
  - Codex には SessionStart の hook の配線が無い（`src/agents_harness/wiring/codex-hooks.json` に session を名指す項目が無い）。配線には、足さない（許可と配線は、リポジトリの持ち主が決める）。だから `session_start` は Claude のセッションだけが回す。Codex の SessionStart の期限を測る必要は無くなった。
  - hook は、ホストが標準出力を JSON として読むので、フェーズの行を標準出力に出さない。返すのは警告だけ（失敗したコマンド・隣のセッション・設定の誤り）で、うまくいった開始は何も言わない。クラウドのセッションでは、警告の 1 行目と失敗した行のコマンドを、エージェントの文脈にも入れる（→ [hooks — 決定の記録 / クラウドのセッションの開始で準備できなかった分はエージェントにも伝える](./hooks.md#クラウドのセッションの開始で準備できなかった分はエージェントにも伝える)）。
- 出どころ: 2026-11-13。Organizer の確認、Worker の実装。

# コマンドに渡す変数と出力は決まった形にする

- 決定:
  - 環境は、その clone で `mise env` が解決する環境（watch が起動するコマンドと同じ。`crates/agents-harness/src/mise_env.rs` の `apply` を呼ぶ）の上に、`HARNESS_PHASE`（フェーズの名前）・`HARNESS_PHASE_LABEL`・`HARNESS_PHASE_CLONE`（clone の絶対パス）・`HARNESS_PHASE_ORGANIZER_ROOT`（設定を読んだ clone のルート）を重ねる。分かるときだけ、`HARNESS_PHASE_WORKER`（Worker の番号）と `HARNESS_PHASE_ISSUE`（`task_accept` の Issue）を足す。設定に無い値（メッセージの本文・トークン）は渡さない。標準入力は閉じる。
  - 出力は、成功は 1 行（ラベルと所要の秒）。失敗と期限は、終了コードか期限・出力の末尾 20 行・全文を書いたファイルの場所。全文は、clone の外の `<state>/agents-harness/phases/<リポジトリの鍵>/` に、回ごとに 1 つのファイルとして書き、新しい方から 20 件を残す（持ち主だけが読める権限）。イベントの記録（`events/`）と `harness stats` には足さない。
  - 期限を過ぎたコマンドは、出力を読み切れないので、全文は残らない（期限を過ぎたことだけを言う）。
- 出どころ: 2026-11-13。Organizer の確認、Worker の実装。

# phases list は回すものを出し check は設定の誤りだけを見る

- 決定:
  - `harness phases list` は、フェーズごとに、求めるセッションの条件と、回すコマンドの 1 行（ラベル・コマンド・期限・失敗の扱い）を出す。`--json` は同じものを機械が読む形で出す。読むだけで何も回さず、何も書かない。回すのは HEAD に commit した設定のほうで、ここに出すのもそれ。作業ツリーの設定が違えば、そう添える。
  - `--check` は、設定の誤りだけを見て、あれば 1 で終わる。
  - フェーズを持つ下位コマンド（`workers add`・`workers remove`・`tasks accept`）の `--check` は、元の確認に加えて、回すコマンドを出し、回さない。`session_start` は、`phases list` で見る。
  - `approve` の動詞は持たない（承認を持たないため）。
- 出どころ: 2026-11-13。Organizer の確認、Worker の実装。

# このリポジトリの掃除は find と cargo clean -p で書き、日数では消さない

- 症状: このリポジトリ（ハーネス）の clone の `target/` が、動いている間に 40〜48 GB まで増える。
- 測定（2026-11-13、このマシン、自分の clone だけ、負荷 12〜17）:
  - 内訳: `target/debug/incremental` が 18 GB（600 個あまりの小さな置き場で、全部が直近 1 日以内に更新されている）・`target/debug/deps` が 12.5 GB（ほぼ全部がワークスペースの crate の成果物で、同じ名前の古い版が 67 個。third-party の分は 0.3 GB）・`target/llvm-cov-target` が 11 GB（このうち `*.profraw` が 10 244 個・9.45 GB。全部が直近 1 日以内）。
  - 日数で消す案は、取りこぼす。`deps` のうち 3 日より古いのは 2.3 GB（19%）、1 日より古いのは 5.1 GB（41%）で、`incremental` と `profraw` は 1 日より古いものが無い。third-party の成果物は更新時刻が古いまま使われるので、日数で消すと要るものを消して build を増やす。依存（`cargo-sweep` など）は足さない。
  - `find target/llvm-cov-target -maxdepth 1 -name '*.profraw' -delete`: 9.45 GB を 0.3 秒で消した。
  - `rm -rf target/debug/incremental`: 18 GB が 1.3 GB になった（約 17 GB）。次の `cargo test --locked --no-run`（`src/main.rs` を 1 回 touch した後）は、7.5 秒が 54 秒になった（約 47 秒増）。
  - `cargo clean -p agents-harness`: 1.9 秒で `target/debug` が 14.6 GB から 0.4 GB になった（14.2 GB）。その後の `cargo test --locked --no-run` は 52 秒で、`target/debug` は 3.6 GB に戻った（正味の削減は約 11 GB）。増分の削除と同じ所要で、より多く消える。
- 掃除の行を、自分の clone で順に 1 回回した結果（負荷 22）: `target/` が 13 408 MB から 3 029 MB になった（約 10.4 GB。`profraw` の削除 2.1 秒・`cargo clean -p` 0.5 秒）。`cargo build` は 37 秒で、その後の `check --harness` は 273 秒（掃除の前、キャッシュが温かいときは 261 秒）。`check --harness` の後、`target/` は 13 408 MB に戻った（coverage の実行が `profraw` と成果物を作る）。
- 決定: このリポジトリの設定に、`task_accept` と `worker_remove` の 2 つのフェーズへ、同じ 3 行を書く。`*.profraw` の削除（`find`）・`cargo clean -p agents-harness`・`cargo build`（`required` にしない）。
- 落とし穴（実測）: `cargo clean -p agents-harness` は `target/debug/harness` も消す。このリポジトリでは、その実行ファイルが `bootstrap` の起動先で、消えている間は、その clone のエージェントの hook（guard）が起動できず、Bash がすべて拒まれた（`cargo build` の形だけが通り、build が終わるまで拒まれた）。だから `cargo clean -p` の直後に `cargo build` で戻す。2 つのコマンドの間（約 30 秒）は、その clone のセッションが動いていないことが前提で、`task_accept`（idle のとき）と `worker_remove`（セッションが無い）に限る理由の 1 つ。`worker_add` と `session_start` にはこの掃除を書かない。`harness coverage` が `*.profraw` を残す件が直っても、`profraw` の削除の行は残してよい。
- 出どころ: 2026-11-13。ユーザの決定（古い build のキャッシュの掃除は、フェーズの使い道の 1 つ）、Organizer の確認（`profraw` の削除・`cargo clean -p`・`cargo build` を `task_accept` と `worker_remove` に書く・`cargo build` は `required` にしない・hook が起動できない件を設定のコメントと決定の記録に書く）、Worker の測定。
