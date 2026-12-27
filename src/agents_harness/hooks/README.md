# src/agents_harness/hooks — hook の置き場と、設定ファイルの場所

hook の本体は実行ファイル（`harness`）が持ち、コードは `crates/agents-harness/src/hooks/` に在る。配線は bootstrap の
`hook <名前>` だけを名指す。ここには 2 系統の hook のどのファイルがどちらの系統かと、固有の値がどこにあるかだけを
書く。何をどう止めるかは書かない（判定の正本はコード＝
[hooks.md / 止める権限は 1 か所に閉じる](../docs/hooks.md#止める権限は-1-か所に閉じる)）。

# 止める側（PreToolUse guard）

実行前に deny / ask を返せる唯一の系統（→ [hooks.md / 止める権限は 1 か所に閉じる](../docs/hooks.md#止める権限は-1-か所に閉じる)）。

- `crates/agents-harness/src/hooks/guard/mod.rs` — 入口と判定の順序。どの規則がどの工程かはここの `evaluate` と `evaluate_command` が正本。
- `crates/agents-harness/src/hooks/guard/` のほかのファイル — 判定の本体（意味空間ごとに分かれている）。
- `crates/agents-harness/src/config/defaults.rs` の `guard` — 書けるキーの一覧と、空のときの挙動の正本。
- `crates/agents-harness/tests/hook_guard.rs` — 判定表（行は `crates/agents-harness/tests/guard_table/mod.rs`）。
  `mise exec -- cargo test --test hook_guard` で回す。
- `harness guard-cases` — 派生リポジトリ固有の判定表（`.config/agent-harness-cases.toml`）を、その clone で
  回す口。
  共通の行は回さない。

判定表は汎用と config 依存に分かれている。汎用は `[guard]` が空でも回り、config 依存は
`guard.name` が空でなく、かつ固有の判定表に固有ケースが書いてあるときだけ回る。
テンプレートの初期状態ではどちらも空なので、config 依存のケースは 0 件で
「回していない」と報告される。guard を触ったら必ず判定表を回すこと。

唯一の抜け道はコマンドの先頭に置く `AGENT_GUARD_OK=1`（`crates/agents-harness/src/hooks/guard/mod.rs` の
`OVERRIDE_TOKEN`）。人に確認して許可が出たときだけ使う。どれが外れるかの正本は同じファイルの `evaluate_command` の順で、
`override_ok` を見る判定より後に置いた判定だけが外れる。

不可逆な公開は `ask` なので override と無関係。`git push --force` はこちらに入る。

外れる規則と外れない規則、その理由と線引きは
[hooks.md / 唯一の抜け道](../docs/hooks.md#唯一の抜け道)。

# 止めない側（PostToolUse / UserPromptSubmit / SessionStart / Stop）

助言だけを返し、`continue: false` は返さない（→ [hooks.md / 止める権限は 1 か所に閉じる](../docs/hooks.md#止める権限は-1-か所に閉じる)）。

- `crates/agents-harness/src/hooks/util.rs` — 共有の小道具（編集台帳・設定の読み方・応答の返し方）。
- `crates/agents-harness/src/config/defaults.rs` の `advisory` — 書けるキーの一覧と、空のときの挙動の正本。
- `crates/agents-harness/src/hooks/post_format.rs` — PostToolUse。編集直後の整形と、編集台帳への記録。
- `crates/agents-harness/src/hooks/session_stop.rs` — Stop。このセッションが編集した分だけを検査する。
- `crates/agents-harness/src/message/cli/hook.rs` — Stop。`message-wait`（Claude。配線は `asyncRewake`）は、保留のメッセージを待ち、
  見つけたら通知の 1 行を標準エラー出力に出して終了コード 2 で終わって Claude を動かす。`message-stop`（Codex。配線は `async`）は、
  ターンの終わりに送り箱を届け、idle になるのを待って、保留の通知の 1 行を自分のペインへ打つ。どちらも何も止めない（→
  [hooks.md / 止める権限は 1 か所に閉じる](../docs/hooks.md#止める権限は-1-か所に閉じる)）。
- `crates/agents-harness/src/hooks/session_start.rs` — SessionStart。他セッションの数と作業ツリーの汚れを知らせる。
- `crates/agents-harness/src/hooks/session_start_tools.rs` — SessionStart。拡張子から有効になった linter の道具の
  うち、入っていないものを入れる（→
  [languages.md / 道具を入れるのはセッションの頭だけ](../docs/languages.md#道具を入れるのはセッションの頭だけ)）。
  待ち時間の性格が違うので `crates/agents-harness/src/hooks/session_start.rs` と分けてある。新しい clone の
  core.hooksPath を向けるのもこの hook（固定したバージョンの導入を待てるため）。この hook が
  harness を起動できなかったセッションで、途中で導入が通ったときは、`install` が同じ判定で向ける。
- `crates/agents-harness/src/hooks/session_start_remote.rs` — SessionStart。クラウドのコンテナを、検査が通る状態に
  する（`CLAUDE_CODE_REMOTE=true` のときだけ動く）。
- `crates/agents-harness/src/languages.rs` と `crates/agents-harness/src/languages/` — 言語ガード（`crates/agents-harness/src/languages/node.rs`）と、拡張子から決まる linter の表（`crates/agents-harness/src/languages/linters.rs` の `LINTERS`）。
  止める側も止めない側もここの判定を引く。
- `crates/agents-harness/tests/lib_languages.rs` — その判定表。
- `crates/agents-harness/src/hooks/session_title.rs` — UserPromptSubmit。セッション名を `<作業ツリー名>-<session_id 先頭 8 桁>` にする
  （起動係が開始したセッションは `<作業ツリー名>-<役割>-<session_id 先頭 8 桁>`）。
- `crates/agents-harness/src/hooks/instructions_loaded.rs` — InstructionsLoaded。ホストが読み込んだ指示のファイル（clone の中のもの）を
  `log/agent/<session_id>.instructions` に記録する。見るだけで、何も出さず必ず 0 で終わる。読み手は doctor の C01
  （`crates/agents-harness/src/agents/doctor/c/c01_record.rs`）。
- `crates/agents-harness/tests/hook_session_title.rs` — session-title の判定表。
- `crates/agents-harness/tests/hook_advisory.rs` — ほかの止めない側の hook の判定表。

整形も検査も、コマンドは `[advisory.format]` / `[advisory.lint]` の argv をそのまま起動する。空なら何もしない
（編集台帳の記録だけは設定に関係なく動く＝Stop が対象を自分の編集分に絞れる）。
言語も道具も決め打ちしないので、Node でも Python でも Go でも同じ hook が使える。

# 設定は 1 ファイル

リポジトリ固有の値は `.config/agent-harness.toml` だけにある。hook が読む表は 5 つ。

- `[guard]` — 止める側だけが読む。
- `[advisory]` — 止めない側だけが読む。
- `[session]` — セッション名（`crates/agents-harness/src/hooks/session_title.rs`）。
- `[linters]` — 拡張子から決まる linter を回すか・道具を入れるか
  （`crates/agents-harness/src/languages/linters.rs` と `crates/agents-harness/src/hooks/session_start_tools.rs`）。
- `[coverage]` — テストのカバレッジの下限・数えない行・道具を入れるか
  （`crates/agents-harness/src/languages/coverage.rs` と `crates/agents-harness/src/hooks/session_start_tools.rs`）。

止める側は `[git]` のオン / オフも読む（規則ごとに切れる。判定の文面は変わらない）。

表を分けてあるのは、止める判定を輸出できる形で閉じておきたいから
（→ [hooks.md / 判定は固有の値を持たず、そのまま持っていける](../docs/hooks.md#判定は固有の値を持たずそのまま持っていける)）。
どれも空のままで動く。埋めた分だけ規則が効く。

読む場所は `crates/agents-harness/src/config/mod.rs` の 1 か所だけ。読むのは対象リポジトリのルートの下の
TOML で、ルートは実行ファイルの位置ではなく、cwd と `CLAUDE_PROJECT_DIR` から同じファイルの
`find_root` が決める
（→ [同梱物の置き場 / 道具は検査する対象ごとに分ける](../docs/layout.md#道具は検査する対象ごとに分ける)）。
どの配線から起動されても、ルートは起動されたときの cwd の clone から決まるので、同じ TOML に行き着く。

TOML が無い・壊れているときは、既定値で動いて `systemMessage` に 1 行出す。deny はしない（設定を消せば規則が
緩む形にしない）。知らないキーを書くと doctor が fail にする（綴り間違いを黙って既定値に倒さないため）。

# 配線

- Claude — `.claude/settings.json`（実ディレクトリに実体を置く。
  理由は [同梱物の置き場 / ホストごとの入口](../docs/layout.md#ホストごとの入口)）。
- Codex — `.agents/hooks.json`（`git rev-parse --show-toplevel` 基準・`agent=codex`）。
  Codex の PreToolUse は ask を扱わないので、guard は `agent=codex` のとき ask を deny に倒す。

配線が生きているかは `harness doctor` が見る（C04）。

`InstructionsLoaded` は足すときに注意する。設定経由で読まれた入口（`CLAUDE.md` を通さずに
Claude が AGENTS.md を直接読んだ場合）では発火しない。このテンプレートはこの event を使っていないので
いまは影響が無い。

# 検査

```bash
mise exec -- cargo test --test hook_guard
mise exec -- cargo test --test hook_session_title
mise exec -- cargo test --test hook_advisory
src/agents_harness/bin/bootstrap doctor
```
