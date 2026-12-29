# Worker の作業用のディレクトリの破棄の決定

Worker の clone の `tmp/` の作業用のディレクトリを、担当が終わった後に破棄する仕組みと、置き場の規則を役割文に入れる決定と、ディレクトリの持ち主の決め方を置く。
置き場と 1 件の形は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)にあり、作業用のファイルの規則は
[src/agents_harness/docs/agent-rules.md / 作業用のファイルはリポジトリの tmp/ に置く](../../src/agents_harness/docs/agent-rules.md#作業用のファイルはリポジトリの-tmp-に置く)、
伝え方（セッションの頭と圧縮の後）は
[docs/decisions/hooks.md / 作業用のファイルの置き場はセッションの頭で伝え、圧縮の後にも伝える](./hooks.md#作業用のファイルの置き場はセッションの頭で伝え圧縮の後にも伝える)にある。

# 担当が終わった Worker の作業用のディレクトリは破棄する

- 症状: Worker の clone の `tmp/claude-<8 桁>-<作業名>/` は、担当が終わっても残り続け、消す仕組みが無かった。置き場の規則は、セッションの頭と圧縮の後に hook が伝えるが（`/clear` の後の hook は、この決定の時点では無かった。後の決定で足した → [hooks.md / 役割を持つセッションへの頭の知らせは圧縮の後と /clear の後にも出し直す](./hooks.md#役割を持つセッションへの頭の知らせは圧縮の後と-clear-の後にも出し直す)）、手で起動したペインには伝わらず、役割文には置き場の文が無かった。役割文の「起動時にやること」は、会話の内容が残っていない状態で始まったときに、状態をどこから読み直すかを書いていなかった。
- 決定（ユーザの決定、2026-11-13）:
  - `/clear` の後の hook は、この時点では足さない（Worker では `/clear` を打たず、人が Worker へ直接話すことは想定しなかった。この判断は、後の決定で改めた）。置き場の規則は役割文（システムプロンプト）に入れる。役割文は `/clear` の後も圧縮の後も残るので、失われるのは会話の内容だけになる。Organizer 用と Worker 用の両方に足した。Worker 用には、会話の内容が残っていないまま担当の途中から始まったとき（落ちた後の再起動）に、`harness tasks brief` と、その clone の `tmp/claude-*` を読んで続けることを足した。Organizer 用には、会話の内容が残っていない状態で始まったとき（起動・`/clear` の後）に、`harness tasks list`・開いている Issue・自分の `tmp/claude-*` を読んで状態を戻すことを、起動時にやることに足した。Organizer の `tmp/` は自動では消えないので、Organizer 用の文は「担当が終わると消える」とは書かない。
  - 担当の途中でセッションが落ちた場合は、`tmp/` の作業用のディレクトリから復旧する。だから、担当が終わっていない（作業中・差し戻しの後・報告済み）clone では消さない。
  - 破棄は、`restart` の一部でなく、独立した関数（`crates/agents-harness/src/tmp_clean/cli/run.rs` の `run`）と、下位コマンド `harness tmp-clean [--worker <番号>] [--check]` にする（ユーザの決定、2026-11-13: Worker のペインの建て直しは、Remote Control に新しいセッションの通知が出るので、CLI のバージョンが遅れているとき以外は行わない。担当の終わりは、建て直しでなく、同じプロセスへ `/clear` を送る形を基本にする）。`--worker <番号>` は、打った Organizer の clone の隣の Worker の clone を指し、指さなければ打った clone を対象にする（Worker の clone でなければ、理由を言って何も消さない）。純粋な判定は `core`、読みと消す処理は `io`、したことを言う処理は `cli` に置き、`restart` も `tmp-clean` も同じ `run` を呼ぶ。`/clear` を送る形からも、同じ関数を呼べる。
  - `harness restart --worker <番号> --closed` と `--new` も、ペインを tmux へ渡した後に、同じ `run` を回す（ペインを建て直すときに、前の会話の分が残らないように）。`--new` も同じにしたのは、前の会話を捨てる再起動で、消すかどうかは担当の段階の門（終了のときだけ）で守られているため。`--resume` は会話を続けるので消さない。`restart_worker_on_close` が false でペインを建て直さない運用では、`restart` からは消えない（`tmp-clean` を打つ）。
  - `tasks accept` の時点では消さない: 受け入れの後も、前のセッションが生きていて、読むことがある。Organizer が `tasks accept`（または `tasks withdraw`）を済ませずに Issue を閉じた clone（担当が報告済みのまま）も消さない。
  - 消す対象は、その Worker の clone の `tmp/` の直下の 1 階層で、全部を満たすもの: 実体のディレクトリ（symlink は辿らず、消さない）・名前が `claude-<8 桁>-<作業名>`・git が追跡するファイルを含まない（`git ls-files` が答えられないときも含むと数える）・名前の 8 桁が、今動いているどの会話の id の先頭 8 桁とも違う。
  - 持ち主が終わったかは、プロセスの生死でなく、会話の id で決める（ユーザの決定の後の Organizer の線引き）。`/clear` の後は、プロセスが生きたまま会話の id が変わるので、プロセスの生死では決められないため。判定の入力は「今動いている会話の id の先頭 8 桁の集合」（`crates/agents-harness/src/tmp_clean/io/owners.rs` の `running_ids`）で、`harness sessions` と同じ読み（Claude の `sessionId`・Codex の thread id）の全セッションから作る。clone の中のセッションだけでなく、マシンの全セッションを入れる（どこかで動いている id なら残す、という安全な側）。その clone の中のセッションに読める id が無いときは、何も消さない。再起動が終わらせるエージェントのセッションは、pid で外す（`restart` から呼ぶとき）。`~/.claude/sessions/<pid>.json` の `sessionId` は、`/clear` の後に、同じ pid のまま新しい id に変わる（実測、2026-11-13、Claude Code 2.1.323、隔離した環境の haiku。`/clear` の前は `5ad8ba6d-…`、後は `1ff2242e-…`、会話のファイル `~/.claude/projects/<project>/<id>.jsonl` も新しい id のものが増えた。`harness sessions --json` の `session_id` も新しい id を返した）ので、記録が古い id のまま残る形は、この版では起きない。起きる版が出たら、集合の読み先（担当の記録の SESSION の欄など）を変えるだけで済む形にしてある。
  - 消さないもの: 動いている会話のもの・`claude-` で始まらない名前（日付の形・人が置いた素材）・追跡するファイルを含むもの・symlink・Organizer の clone の `tmp/`・担当が終わっていない clone（作業中・差し戻し・報告済み・記録なし）の分。会話の id を読めないとき、`tmp` が symlink か実体のディレクトリでないときは、何も消さず理由を言う。
  - 消す直前に、パスを見直す（読んだ後に symlink になったものを辿らない）。`remove_dir_all` は中の symlink を辿らずに消す。消せなくても再起動は止めない（警告を出す）。`--check` は消すものを出すだけで消さない。消した数と残したものは、実行の出力に出る。
  - 設定は `[harness] worker_tmp_clean`（既定 true。false なら消さない。`tmp-clean` も `restart` も従う）。
  - Codex の Worker: 会話の id は Codex の thread id も同じ集合に入るので、Codex のセッションが `claude-<8 桁>-*` の名前のディレクトリを作っていて、その thread id が動いていれば残り、動いていなければ消える。名前の規則（`claude-` の接頭辞）は Claude 向けなので、Codex が別の名前で作ったディレクトリは対象外（残る）。
- 追記（2026-12-30）: この決定の「その clone の中のセッションに読める id が無いときは、何も消さない」は、clone の外のセッションの id が読めないことを無視していた。測ると、記録を読めない状態で、別の clone で動いている会話のディレクトリが削除の対象になった。clone の中と外を区別せず、記録を読めないと判定したときは何も消さない形に改めた（→ [記録を読めないときは終了と判定せず何も削除しない](#記録を読めないときは終了と判定せず何も削除しない)）。
- 却下した案: `tasks accept` の時点で消す（前のセッションがまだ読むことがある）。担当の記録だけで消す（動いている会話のディレクトリを消すおそれ）。プロセスの生死で持ち主を決める（`/clear` の後に決められない）。再起動の中だけに置く（建て直しをしない運用で使えない）。
- 確認（2026-11-13）: 判定表を、純粋な判定（`crates/agents-harness/src/tmp_clean/core/judge.rs`）・名前の形（`crates/agents-harness/src/tmp_clean/core/name.rs`）・会話の id の集合（`crates/agents-harness/src/tmp_clean/io/owners.rs`）・読み（`crates/agents-harness/src/tmp_clean/io/scan.rs`）・消す処理（`crates/agents-harness/src/tmp_clean/io/remove.rs`）・引数（`crates/agents-harness/src/tmp_clean/cli/args.rs`）・決める処理（`crates/agents-harness/src/tmp_clean/cli/run.rs`）と、使い捨ての tmux のサーバと clone の実物（`crates/agents-harness/tests/restart/restart.rs` の `closed_clears_the_directories_of_ended_owners_only_when_the_task_is_over` と `tmp_clean_clears_the_directories_of_a_worker_whose_task_is_over_as_a_command_of_its_own`）で、落ちる例と落ちない例の対で持つ。
  - 担当が終わった clone で、動いているどの会話にも無い名前の、追跡しないディレクトリだけが消え、追跡するファイルを含むもの・動いている会話のもの（別の clone で動く模擬の会話の id を持つもの）・日付の形・人が置いたものは残る。
  - 担当が記録なし・作業中・報告済み・差し戻しの clone では何も消さず、理由を言う。無い Worker は終了コード 1。設定が false でも消さない。`--check` は消さない。clone の中のセッションの会話の id を読めないときは何も消さない。
  - 動いている会話を無視する形（どの名前も終わったと数える）に戻すと、単体と結合の判定表が落ちること、担当の段階の門を外すと結合試験が落ちることを確かめた。
- 未確認: 実物の Claude と Codex が作ったディレクトリでの破棄（結合試験は、模擬のエージェントで回した）。実物の Claude での、`/clear` の後の破棄（`sessionId` が変わることは測り、判定表は、前の id のディレクトリが消え、後の id のものが残る対で持つが、`tmp-clean` を実物の `/clear` の後に打ってはいない）。役割文は、実物の Claude（haiku。隔離した環境）で、役割文つきで起動して `/clear` の後に「作業用のファイルを置くディレクトリは」と聞き、`tmp/claude-<セッション id の先頭 8 桁>-<作業名>/` と答えることを 1 回見た（ホストの SessionStart の hook を配線しない環境なので、役割文だけの効果）。
- 出どころ: 2026-11-13。ユーザの決定（置き場の規則を役割文に入れる・担当の終わりに Worker の作業用のディレクトリを破棄する・`/clear` の後の hook は足さない）、Organizer の線引き、Worker の実装。

# 作業用のディレクトリの持ち主は名前の 8 桁で探し、生死は動いているプロセスで決める

- 症状（実測）: 輸出元のリポジトリで測った（Claude Code 2.1.278、2026-09-19）。
  - `~/.claude/sessions/<pid>.json` はセッションが終了した後も残り、67 件のうちプロセスが生きていたのは 3 件だった。
  - `cmdline` は `claude` だけで、環境変数にも会話の id は無く、会話のファイルを開いたままにもしないので、プロセスを外から見ても id は分からなかった。
  - 会話のファイルの更新時刻で生死を見て、入力待ちの生きたセッションを終了したと誤って判定した。実行中のセッションのディレクトリを改名しかけたことがある。
  - セッション id の先頭 8 桁は、77 セッションで衝突が 0 件だった。
  - 2026-12-30 の実測（Claude Code 2.1.358）: `HOME` を空のディレクトリにして `harness tmp-owners` を実行すると、実行中の自分のセッションのディレクトリも「終了している」と「(記録なし)」になった。「不明」になるのは最終更新だけだった。
- 決定:
  - ディレクトリの名前は `claude-<セッション id の先頭 8 桁>-<作業名>` にし、持ち主は 8 桁で引く。
  - 生死は、記録の pid に signal を送れること、`/proc/<pid>/stat` の起動時刻が `procStart` と一致すること（pid は再利用される）、`ps` のコマンドが claude であることで決める。起動時刻はどちらかが無いとき比べず、`ps` が失敗したときはコマンドを見ない。読み手は `harness sessions` と同じものを使う。
  - 記録が無い持ち主は「終了している」と表示したままにし、それが終了の証拠でないことを `-h` と skill に書く。記録を読めないときの表示は、後の決定で「不明」に改めた（→
    [記録を読めないときは終了と判定せず何も削除しない](#記録を読めないときは終了と判定せず何も削除しない)）。
- 理由と却下した案: 記録のファイルがあるかで生死を決める案は、終了したセッションの記録が残るので採らない。会話のファイルの更新時刻で決める案は、入力待ちのセッションを終了と読むので採らない。
- 出どころ: 測定は 2026-09-19（輸出元のリポジトリ）と 2026-12-30（Worker）。skill `tmp-workspace` にあった内容を、2026-12-30 の書き直しで移した。

# 記録を読めないときは終了と判定せず何も削除しない

- 症状（実測、2026-12-30）:
  - `HOME` を空のディレクトリにした `harness tmp-owners` は、実行中の自分のセッションのディレクトリを「終了している」と表示し、終了コード 0 で終わった。
  - `harness tmp-clean --check` は、担当が終了した使い捨ての Worker の clone で、`CLAUDE_CONFIG_DIR` を空のディレクトリにすると、別の clone で動いている会話のディレクトリを削除の対象に含めた。この測定の模擬のエージェントは、`ps` には `claude` と見えない（判定表は、`claude` という名前のプロセスで持つ）。
  - コードの読みでは、記録の無い動いている `claude` は、削除する clone の中にあるときだけ削除を止め、外にあるときは無視されていた。`restart` の `--new` と `--closed` は同じ処理を呼ぶ。`tasks accept` と `tasks withdraw` は `tmp/` を削除しない。
- 決定:
  - 次のどれかに当たるとき、セッションの記録を読めないと判定する（`crates/agents-harness/src/tmp_clean/core/reading.rs`。`tmp-owners` と `tmp-clean` が使う）。Claude のホームが決まらない・在る `sessions` のディレクトリを一覧できない・`ps` が失敗した・動いている `claude` の記録を読めない・会話の id を持つ動いているセッションが 1 件も読めないのに、コマンドをエージェントのセッションの中で実行しているか、別の `HOME` の `claude` か Codex が動いている。
  - 会話の id が分からないセッションの種類ごとの扱い。起動した直後の `claude`、記録が壊れた `claude`、別の `CLAUDE_CONFIG_DIR` の `claude` は、削除を止める。thread を持つ前の Codex は、止めない（その id を持つディレクトリは無く、一覧にも入らない）。`claude -p` は、記録があれば id を動いている会話に数え、無ければセッションと数えない。動いている会話の一覧は、`tmp-owners` と `tmp-clean` が同じ関数（`running_sessions`）で作る。Claude は起動の形（`entrypoint`）を問わず生きている記録の全部、Codex は `harness sessions` の行である。`harness sessions` と watch の一覧は、`claude -p` を含めないままにする。
  - 読めないとき、`tmp-owners` は、生きていると分かったもの以外を「不明」と表示し、理由を 1 行で表示する。`tmp-clean` は、何も削除せず、当たったセッションの pid とディレクトリを表示する。`restart` は、削除しなくても止まらない。
  - 当たるのが最後の条件（1 件も読めない）だけのとき、`tmp-owners` は、記録があってそのプロセスが動いていない持ち主を「終了している」と表示する。
  - エージェントの外で実行して、動いているエージェントが 1 つも無いときは、読めていると判定する（マシンを再起動した後や、エージェントを止めた後のターミナルから片付ける形）。空の `HOME` でも同じで、失われる動いている会話が無い。
  - 最初の測定の模擬のエージェントは、`ps` に `claude` と見えないので、セッションの中の環境で実行すると読めないと判定し、エージェントの外から実行すると読めていると判定する。後者は模擬の性質で、`harness sessions` もそのプロセスを見られない。
  - 読めたときの、記録が無い持ち主の表示は「終了している」と「(記録なし)」のままにする。「動いているセッションを全部読み、その 8 桁を持つものが無い」という、`tmp-clean` が削除するときと同じ判定になる。Claude Code 以外のホストでもこの判定が成り立つように、`tmp-owners` も、動いている Codex の会話の id を持ち主に数える。
- 理由と却下した案:
  - 壊れた記録のファイルがあることを読めないと数える案は採らない。測ったマシンには、解析できない記録が 13 件あり（全部が終了したプロセスのもの、うち 12 件は空）、数えると削除が恒久的に止まる。
  - 動いているセッションが 1 件も読めないことを、それだけで読めないと数える案は採らない。何も動いていない状態で、全部が「不明」になり、削除できなくなる。
  - 別の `HOME` の `claude` を常に読めないと数える案は採らない。実物を隔離して測るセッションが動いている間、削除が止まる。
- 制限: 次は読めない。会話の id を持つセッションが読めているときの、別の `HOME` の `claude` と Codex。非対話の Codex と、持ち主の thread を決められない Codex のターミナル。
- 確認（2026-12-30）: 判定・行の種類・`claude -p` の対（`crates/agents-harness/src/tmp_clean/core/reading.rs`）・Codex の持ち主の対（`crates/agents-harness/src/skill/tmp_owners.rs`）・空の `HOME` と一覧できないディレクトリ（`crates/agents-harness/tests/tmp_owners.rs`）・clone の外に記録の無い `claude` がある形と、セッションの中で 1 件も読めない形（`crates/agents-harness/tests/restart/tmp_clean.rs`）。
- 出どころ: 2026-12-30。Worker の測定と実装、Organizer の条件。
