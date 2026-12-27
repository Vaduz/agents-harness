//! The `--help` descriptions of the checkers launched with bun (exports, cycles, mocks, deps). The executable prints `--help`
//! before launching bun, so the text is held here as a `msg!` original (Japanese) with its English translation in
//! locales/en/help.toml under `<subcommand>.help`
//! (→ docs/decisions/i18n.md#bun-で起動する検査器の---help-は実行ファイルが表示の言語で出す).

use crate::msg;

/// The description of the checker of the subcommand `name`, in the display language. None if it has none.
pub(super) fn description(name: &str) -> Option<String> {
    match name {
        "exports" => Some(msg!(
            "exports.help",
            "どこからも import されていない export を検出する。

harness exports             # = bun run check:exports（値が 1 件でもあれば exit 1）
harness exports --list      # 1 件ずつ並べる
harness exports --no-fail   # 報告だけして exit 0（型の一覧を見たいとき）

引数（派生リポジトリでは入口 `.agents/harness/bin/bootstrap` から打つ）:
--roots a,b              走査するディレクトリ（既定: 追跡ファイル全部）
--next-dirs web,admin    Next.js のアプリの置き場。その下の規約の名前（GET・metadata・dynamic など）は数えない
--pages-functions-dir f  Cloudflare Pages Functions の置き場。`onRequest*` は数えない
--allow path:name=理由   文字列経由で引かれる export を許す。理由が要る。繰り返せる

引数は、`.config/agent-harness.toml` の `[node.commands]` の exports にコマンドとして書いて登録する
（例: `exports = \".agents/harness/bin/bootstrap exports --next-dirs web,admin\"`）。登録があれば、
`harness exports` と doctor はそのコマンドを回す。登録したコマンドの中から呼んだ `harness exports` は、同梱のこの検査器を回す。

commit 前の検査に入れるなら `.config/agent-harness.toml` の `[git.pre_commit] steps` に `harness exports` を足す。
落ちるのは値だけで、型と種別不明は報告のみ（型は構造的に渡るので import されない）。

判定ロジックは `src/agents_harness/code/exportGraph.ts` の子（単体テストの対象）。走査は `src/agents_harness/code/repoScan.ts`。
道具の比較（knip・eslint-plugin-import-x との一致率と速度）は、agents-harness の決定の記録 languages「未使用 export の検査は import の辺で見て、テストからの利用も数える」にある。"
        )),
        "cycles" => Some(msg!(
            "cycles.help",
            "親 `<名前>.ts` と子 `<名前>/<意味空間>.ts` の双方向 import を検出する。

harness cycles        # = bun run check:cycles（1 組でもあれば exit 1）

引数（派生リポジトリでは入口 `.agents/harness/bin/bootstrap` から打つ）:
--roots a,b        走査するディレクトリ（既定: 追跡ファイル全部）

引数は、`.config/agent-harness.toml` の `[node.commands]` の cycles にコマンドとして書いて登録する
（例: `cycles = \".agents/harness/bin/bootstrap cycles --roots src\"`）。登録があれば、
`harness cycles` と doctor はそのコマンドを回す。登録したコマンドの中から呼んだ `harness cycles` は、同梱のこの検査器を回す。

commit 前の検査に入れるなら `.config/agent-harness.toml` の `[git.pre_commit] steps` に足す。全ファイルの
import グラフが要るので eslint ルールにはできない（`check:exports` と同じ理由）。

判定ロジックは `src/agents_harness/code/moduleCycles.ts`（単体テストの対象・なぜ止めるかもそこ）。
ここは走査の呼び出しと報告だけ。"
        )),
        "mocks" => Some(msg!(
            "mocks.help",
            "`vi.mock` の factory が返す名前が、その相手に実在するかを検査する。

harness mocks        # = bun run check:mocks（1 件でもあれば exit 1）

引数（派生リポジトリでは入口 `.agents/harness/bin/bootstrap` から打つ）:
--roots a,b        走査するディレクトリ（既定: 追跡ファイル全部）

引数は、`.config/agent-harness.toml` の `[node.commands]` の mocks にコマンドとして書いて登録する
（例: `mocks = \".agents/harness/bin/bootstrap mocks --roots src\"`）。登録があれば、
`harness mocks` と doctor はそのコマンドを回す。登録したコマンドの中から呼んだ `harness mocks` は、同梱のこの検査器を回す。

commit 前の検査に入れるなら `.config/agent-harness.toml` の `[git.pre_commit] steps` に足す。
分割で関数が別モジュールへ移ると mock は当たらなくなるだけで落ちないことがあり、
その場合 `npm test` が green のまま検証だけが抜ける（→ `src/agents_harness/code/mockTargets.ts`）。

判定ロジックは `src/agents_harness/code/mockTargets.ts`（単体テストの対象）。走査と解決は
`src/agents_harness/code/repoScan.ts` を `check:exports` / `check:cycles` と共有する。"
        )),
        "deps" => Some(msg!(
            "deps.help",
            "宣言されていない import（phantom dependency）を検出する。

harness deps        # = bun run check:deps

引数（派生リポジトリでは入口 `.agents/harness/bin/bootstrap` から打つ）:
--roots a,b        走査するディレクトリ（既定: 追跡ファイル全部）
--provided name    bundler が解決する仮想モジュール名を、宣言漏れに数えない。繰り返せる

引数は、`.config/agent-harness.toml` の `[node.commands]` の deps にコマンドとして書いて登録する
（例: `deps = \".agents/harness/bin/bootstrap deps --provided my-virtual-module\"`）。登録があれば、
`harness deps` と doctor はそのコマンドを回す。登録したコマンドの中から呼んだ `harness deps` は、同梱のこの検査器を回す。

宣言漏れは lint / test / 型検査のいずれにも掛からない。ローカルの node_modules に
transitive で存在するかぎり通ってしまい、提供元の依存が変わった瞬間に壊れる
（実例: `@next/eslint-plugin-next` が未宣言のまま import され、提供元を消した瞬間に lint が停止）。

判定ロジックは phantomDeps.ts（単体テストの対象）。ここは I/O だけ。"
        )),
        _ => None,
    }
}
