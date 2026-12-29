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
            "どこからも import されていない export を検出し、値の export があれば終了コード 1 で終わる。

    harness exports [--roots a,b] [--next-dirs a,b] [--pages-functions-dir d] [--allow パス:名前=理由] [--list] [--no-fail]

チェックすること:
- 対象は追跡ファイルの TypeScript。テストからの import も、使っているものとして数える。
- 型と、種別が分からない export は報告するだけで、失敗にしない（型は構造が一致すれば渡せるので、import されないことがある）。
- typescript の 5 系か 6 系と bun が要る。

オプション:
    --roots a,b              スキャンするディレクトリ（既定: 追跡ファイルの全部）
    --next-dirs web,admin    Next.js のアプリのディレクトリ。その下で規約が決めた名前（GET・metadata・dynamic など）は数えない
    --pages-functions-dir d  Cloudflare Pages Functions のディレクトリ。`onRequest*` は数えない
    --allow パス:名前=理由   文字列で参照される export を許す。理由が必須で、複数回指定できる
    --list                   検出した export を 1 件ずつ出力する
    --no-fail                報告だけして、値の export があっても失敗にしない

登録:
- 引数は、`.config/agent-harness.toml` の `[node.commands]` の exports にコマンドとして登録する（例: `exports = \".agents/harness/bin/bootstrap exports --next-dirs web,admin\"`）。
- 登録があれば、`harness exports` と doctor はそのコマンドを実行する。登録したコマンドの中の `harness exports` は、同梱のチェッカーを実行する。
- 登録したコマンドは `/bin/sh` で実行し、サブコマンドに渡した引数はコマンドの末尾に渡す。
- commit 前のチェックに加えるには、`[git.pre_commit] steps` に `harness exports` を足す。

終了コード（コマンドを登録していれば、そのコマンドの終了コード）:
    0  値の export が無い、または --no-fail
    1  値の export がある。typescript が 7 系など、チェッカーを実行できない
    2  知らないフラグ、余分な引数、理由の無い --allow
    127  bun か typescript が無い"
        )),
        "cycles" => Some(msg!(
            "cycles.help",
            "親のファイル `<名前>.ts` と子のファイル `<名前>/<意味空間>.ts` が互いに import しているペアを検出し、あれば終了コード 1 で終わる。

    harness cycles [--roots a,b]

チェックすること:
- 対象は追跡ファイルの TypeScript。型だけの import も数える。
- 見るのは親子のペアだけで、兄弟どうしと、3 ファイル以上の循環は見ない。
- typescript の 5 系か 6 系と bun が要る。

オプション:
    --roots a,b  スキャンするディレクトリ（既定: 追跡ファイルの全部）

登録:
- 引数は、`.config/agent-harness.toml` の `[node.commands]` の cycles にコマンドとして登録する（例: `cycles = \".agents/harness/bin/bootstrap cycles --roots src\"`）。
- 登録があれば、`harness cycles` と doctor はそのコマンドを実行する。登録したコマンドの中の `harness cycles` は、同梱のチェッカーを実行する。
- 登録したコマンドは `/bin/sh` で実行し、サブコマンドに渡した引数はコマンドの末尾に渡す。
- commit 前のチェックに加えるには、`[git.pre_commit] steps` に `harness cycles` を足す。

終了コード（コマンドを登録していれば、そのコマンドの終了コード）:
    0  互いに import しているペアが無い
    1  ペアがある。typescript が 7 系など、チェッカーを実行できない
    2  知らないフラグ、余分な引数
    127  bun か typescript が無い"
        )),
        "mocks" => Some(msg!(
            "mocks.help",
            "`vi.mock` の factory が返す名前が、差し替える相手のモジュールの export にあるかをチェックし、無い名前があれば終了コード 1 で終わる。

    harness mocks [--roots a,b]

チェックすること:
- 対象は、追跡ファイルの `.test.ts` と `.test.tsx` の `vi.mock`。
- 返す名前が静的に決まらない factory と、factory を渡さない mock は対象にしない。
- export に無い名前の mock は何も差し替えない。テストは実物を実行するので、mock が無効になってもテストは失敗しないことがある。
- typescript の 5 系か 6 系と bun が要る。

オプション:
    --roots a,b  スキャンするディレクトリ（既定: 追跡ファイルの全部）

登録:
- 引数は、`.config/agent-harness.toml` の `[node.commands]` の mocks にコマンドとして登録する（例: `mocks = \".agents/harness/bin/bootstrap mocks --roots src\"`）。
- 登録があれば、`harness mocks` と doctor はそのコマンドを実行する。登録したコマンドの中の `harness mocks` は、同梱のチェッカーを実行する。
- 登録したコマンドは `/bin/sh` で実行し、サブコマンドに渡した引数はコマンドの末尾に渡す。
- commit 前のチェックに加えるには、`[git.pre_commit] steps` に `harness mocks` を足す。

終了コード（コマンドを登録していれば、そのコマンドの終了コード）:
    0  無い名前が無い
    1  無い名前がある。typescript が 7 系など、チェッカーを実行できない
    2  知らないフラグ、余分な引数
    127  bun か typescript が無い"
        )),
        "deps" => Some(msg!(
            "deps.help",
            "package.json に宣言せずに import しているパッケージ（phantom dependency）を検出し、あれば終了コード 1 で終わる。

    harness deps [--roots a,b] [--provided 名前]

チェックすること:
- 対象は追跡ファイルの `.ts`・`.tsx`・`.mjs`・`.js`。
- 相対パス、tsconfig のエイリアス（`@/`・`~/`）、Node の組み込みモジュール、`server-only`・`client-only`・`vitest` は、宣言が要らないものとする。bundler が解決するほかの仮想モジュールは `--provided` で指定する。
- package.json が無いリポジトリでは何もチェックしない。
- bun が要る。

オプション:
    --roots a,b      スキャンするディレクトリ（既定: 追跡ファイルの全部）
    --provided 名前  bundler が解決する仮想モジュールの名前を、宣言漏れにしない。複数回指定できる

登録:
- 引数は、`.config/agent-harness.toml` の `[node.commands]` の deps にコマンドとして登録する（例: `deps = \".agents/harness/bin/bootstrap deps --provided my-virtual-module\"`）。
- 登録があれば、`harness deps` と doctor はそのコマンドを実行する。登録したコマンドの中の `harness deps` は、同梱のチェッカーを実行する。
- 登録したコマンドは `/bin/sh` で実行し、サブコマンドに渡した引数はコマンドの末尾に渡す。
- commit 前のチェックに加えるには、`[git.pre_commit] steps` に `harness deps` を足す。

終了コード（コマンドを登録していれば、そのコマンドの終了コード）:
    0  宣言の無い import が無い
    1  宣言の無い import がある。チェッカーを実行できない
    2  知らないフラグ、余分な引数
    127  bun が無い"
        )),
        _ => None,
    }
}
