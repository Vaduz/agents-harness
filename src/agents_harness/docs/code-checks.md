# コードのチェック

commit 前に実行するコードのチェックのうち、テストのカバレッジとコードの大きさを説明する。

# テストのカバレッジ

`harness coverage` は、リポジトリにある言語のテストのカバレッジを測り、commit で変えた行のテストが足りなければ commit を止める。
判定の内容・オプション・終了コードは `harness coverage -h` にある。

- 今の言語は Rust だけで、cargo-llvm-cov で測る。
- 言語の表は agents-harness の crates/agents-harness/src/languages/coverage.rs の `COVERAGES` にある。レポートは lcov の形式で読むので、
  別の言語は表に行を足し、測るコマンドを足す。
- 表の `markers` の名前（Rust なら `Cargo.toml`）の追跡ファイルが 1 件も無ければ、その言語は有効にならず、何も出力しない（→
  [言語ガードとツール / 言語が無いとき](./languages.md#言語が無いとき)）。
- 止める条件は、変えた行のうちテストが実行した割合だけである。下限は `[coverage] min_changed`、割合を判定する最少の行数は
  `[coverage] min_lines` に書く。小さい commit では、実行していない 1 行で割合が大きく変わるので、行数の下限がある。
- 変えた行は `git diff --cached` から読む。commit のときの git のフックから起動すると、作成中の commit の index を読む。派生リポジトリの
  commit 前のチェックは、この形で起動する。手動で実行すると、stage 済みの変更を判定する。
- index とワーキングツリーが違うファイルは、行番号がテストの実行したコードと合わないので、判定から外してそう出力する。
- 測定を実行する子プロセスには `GIT_*` を渡さない。テストが git を起動するからである。

派生リポジトリが設定するものは次のとおりである。

- `[git.pre_commit] steps` に `bootstrap coverage` のステップを書く。例は、配布する docs/harness/overview.md にある。commit 前の runner は
  言語を知らないので、書かなければ何も測らない。
- このステップは測定がテストの実行を兼ねるので、同じテストを実行する別のステップ（`cargo test` など）は置かない。二重に実行される。
  `--always` を付けないと、`.rs` の行を足さない commit ではテストを実行しない。
- CI には、ツールをインストールする `bootstrap coverage --install` のステップを置く。例は、配布する CI の workflow にある。置かないと、点検が
  `partial` になって CI が失敗する。

点検の C34 は、ツールが無い clone を `partial` にして、インストールするコマンドを出力する（→
[言語ガードとツール / ツールが無いマシン](./languages.md#ツールが無いマシン)）。

## カバレッジに数える行

数えるのは、測定の対象から、テストのコードと生成したコードを除いた行である。

テストのコードは次のように除く。

- `tests/`・`examples/`・`benches/` と依存は、cargo-llvm-cov が除く。
- ソースの中の `#[cfg(test)]` の項目は、ハーネスが除く。除かないと、足したテストの行は実行されるので、実行していない本体の行が割合に
  現れにくくなる。
- 除き方は rustfmt の整形を前提にした近似である。`#[cfg(test)]` の次の項目が `;` で終わらなければ、その項目の最初の行と同じインデントで
  `}` から始まる次の行までを除く。
- 終わりが見つからなければ除かず、その場所を出力する。
- 親が `#[cfg(test)]` を付けた `mod 名前;` で宣言するファイルと、package（`Cargo.toml` の隣）の `tests/` の下のファイルは、名前に関係なく
  除く。
- `mod 名前;` だけで宣言するファイルは、名前が `testing` でもコードとして測る。
- コードの大きさと文書の参照のチェックも、同じ判定を使う。

生成したコードは、`[coverage] exclude` にパスの正規表現を書いて除く。読めない正規表現は、無視せずに止める。

テストが起動する子プロセスの計測データを失わないために、次のことを守る。

- テストが環境を空にして `harness` を起動すると、cargo-llvm-cov が設定する `LLVM_PROFILE_FILE` が子に渡らない。子の計測データは子の作業
  ディレクトリに書かれて一時的な clone と一緒に削除され、実行した行が実行していないと数えられる。
- 派生リポジトリのテストが環境を空にして子を起動するときは、`LLVM_PROFILE_FILE` を渡し直す。

## カバレッジのツールと実行

ツールは 2 つある。cargo-llvm-cov は mise の conf.d に宣言する（→
[言語ガードとツール / CLI のツールのバージョン](./languages.md#cli-のツールのバージョン)）。LLVM のツールは rustup の component の llvm-tools で、
その clone の toolchain に追加する。

- 自動でインストールするのはセッションの開始時だけで、言語のある clone に限る（→
  [言語ガードとツール / ツールのインストール](./languages.md#ツールのインストール)）。
- `[coverage] install = false` なら、インストールしない。
- インストールしたことと、インストールできなかったことは、1 行で出力する。
- llvm-tools は、ハーネスが管理していない toolchain に component を追加する。派生リポジトリで追加されるのは、その clone の `cargo` が使う
  toolchain（mise が rust を管理していればそれ、無ければ rustup の既定）である。追加には `rustup component add llvm-tools` を使い、追加した
  component は toolchain に残る。
- ツールが無いときは、「通った」とは出力しない（→
  [言語ガードとツール / ツールが無いマシン](./languages.md#ツールが無いマシン)）。
- 測っていないことを言う行は、行頭が `— ` である。commit 前の runner は通ったステップでもこの行を出力するので（→
  [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）、commit のときのフックの出力に出る。
- 変えた行が無いときと、変えた行が少なくて判定しないときの行は、行頭が `· ` で、runner は出力しない。
- ツールをインストールした CI は、`harness coverage --strict` で、ツールが無いことも失敗にする。

測定と後片付けは次のとおりである。

- 測定は `cargo llvm-cov --workspace --no-fail-fast --lcov` で、テストの実行を兼ねる。
- 計測用の build のディレクトリ（`target/llvm-cov-target`）は、clone ごとに作る。
- build は debug 情報を付けずに小さくする。呼び出し元が `CARGO_PROFILE_DEV_DEBUG` を指定していれば、それに従う。
- 測る前に、workspace の target の実行ファイルを削除し、削除した数を `· ` の行で出力する。古い build の実行ファイルが残ると、今のソースと
  行番号が合わない。調べられないときと削除できないときは何もせず、判定は変わらない。
- 測定が終わると（成功・失敗・タイムアウトのどれでも。起動できなかったときを除く）、`cargo llvm-cov clean --profraw-only` で、その実行の
  `.profraw` を削除する。
- 削除するのは `.profraw` だけで、集計したデータと build は残るので、次の実行は遅くならない。
- 削除に失敗しても出力せず、判定を変えない。次の実行の開始時に cargo-llvm-cov が削除する。
- `--lcov` で渡したレポートの判定は測定を起動しないので、削除もしない。

決めた理由と却下した案は、agents-harness の docs/decisions/languages.md の「テストのカバレッジは変えた行の割合で commit の前に止め、
全体の割合と前の値は止める条件にしない」などにある。

# コードの大きさ

在る言語のコードの大きさを `harness size` が測り、限度を超えるものを止める（agents-harness の crates/agents-harness/src/size/）。
言語ごとの表は agents-harness の crates/agents-harness/src/languages/size.rs の `SIZES` が正本で、文書には書き写さない
（→ [文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。いまの言語は Rust と
TypeScript で、別の言語は表に行を足し、測り方を足す。

- 項目は 3 つ。ファイルの大きさ・関数の長さ・関数の引数の数。限度の既定と、キーの意味は agents-harness の
  crates/agents-harness/src/config/defaults.rs の `size()` が正本で、設定は `[size]`（共通の限度）と `[size.<言語>]`（言語ごとの限度。
  0 は共通の限度に従い、負の数はその言語でその項目を判定しない）に書く。どの言語でも、空白の行とコメントの行は数えない。
- 引き金は表の `presence`。Rust は `Cargo.toml` の追跡ファイルで、TypeScript は Node の言語ガード（→
  [言語ガードとツール / 言語の有無の判定](./languages.md#言語の有無の判定)）。その言語が無ければ有効にならず、何も出さない（→ [言語ガードとツール / 言語が無いとき](./languages.md#言語が無いとき)）。
- 測り方は言語が持ち、測った事実を 1 つの JSON の形で核に渡す。限度に当てて止めるのは核で、言語に依らない。
  - Rust: ファイルの大きさは行を数えるだけで、道具が要らない。関数の長さと引数は `cargo clippy`（toolchain の clippy の component）の lint に、限度を渡して測る。
  - TypeScript: 同梱の検査器を bun で回し、clone の `typescript` の package で構文木から測る。どの項目も検査器が要る。
- 除外は `[size.exempt]` にパスと理由を書く。理由は、ファイルが意味空間を 1 つだけ持ち、分けても 1 関数・1 型ごとのファイルができるだけ、の場合に限る。
  理由が空の行と、ファイルがもう限度を超えていない・無い・数えない行は、要らない行として止める。
- 止めるのは、限度を超えたものがあるとき・除外の表に要らない行があるとき・測定そのものが落ちたときだけ。道具が無いことは失敗にしない
  （→ [言語ガードとツール / ツールが無いマシン](./languages.md#ツールが無いマシン)）。測っていないものと入れ方を 1 行出して通す。その行は行頭を `— ` にする。
  Rust は clippy が無くてもファイルの大きさを判定する。TypeScript は bun か `typescript` が無ければ、何も測っていないと言う 1 行を出して通る。

派生リポジトリは、`[git.pre_commit] steps` に `bootstrap size` の工程を書く（届ける docs/harness/overview.md の例にある）。commit 前の runner は言語を
知らないので、書かなければ何も測らない。cargo を使う工程どうしは、同じ lane に置いて直列に回す（届ける docs/harness/overview.md の例は、`coverage` と同じ lane にしている）。
点検の C35 が、工程が書かれているか・道具が在って起動するかを見る。道具が入っていない clone と、言語が在るのに工程が無い clone は `partial` になり、
入れるコマンドか足す工程を出す（点検の終了コードは 1 になるが、commit 前の検査は道具が無いことを失敗にしない）。`[git.pre_commit] steps` が空の clone は、
工程を確認しない（空なことは C13 が言う）。

CI に道具を入れる工程は置かず、CI の `check` が `steps` の size の工程を回す（道具が無ければ 1 行出して通り、点検の C35 が入れ方を出す）。
