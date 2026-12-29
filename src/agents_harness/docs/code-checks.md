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

`harness size` は、リポジトリにある言語のコードの大きさを測り、限度を超えるものがあれば止める。測るもの・オプション・終了コードは
`harness size -h` にある。

- 言語の表は agents-harness の crates/agents-harness/src/languages/size.rs の `SIZES` にあり、文書には書き写さない（→
  [文書の書き方 / 設定値と一覧は文書に書き写さない](./documentation.md#設定値と一覧は文書に書き写さない)）。
- 今の言語は Rust と TypeScript で、別の言語は表に行を足し、測り方を足す。
- 限度の既定とキーの意味の定義は、agents-harness の crates/agents-harness/src/config/defaults.rs の `size()` にある。設定は、共通の限度を
  `[size]`、言語ごとの限度を `[size.<言語>]` に書く。
- 言語が有効になる条件は、表の `presence` で決まる。Rust は `Cargo.toml` の追跡ファイル、TypeScript は Node の言語ガードである（→
  [言語ガードとツール / 言語の有無の判定](./languages.md#言語の有無の判定)）。その言語が無ければ、何も出力しない（→
  [言語ガードとツール / 言語が無いとき](./languages.md#言語が無いとき)）。
- 測り方は言語ごとに持ち、測った結果を 1 つの JSON の形式で核に渡す。限度の判定は核が行い、言語に依存しない。
- Rust のファイルの行数は、行を数えるだけで、ツールが要らない。関数の長さと引数の数は、限度を渡して `cargo clippy`（toolchain の clippy の
  component）の lint で測る。
- TypeScript は、同梱のチェッカーを bun で実行し、clone の `typescript` の package の構文木から測る。どの項目もチェッカーが要る。
- 限度から除外するファイルは、`[size.exempt]` にパスと理由を書く。理由は、ファイルが意味空間を 1 つだけ持ち、分けても 1 関数・1 型ごとの
  ファイルができるだけ、の場合に限る。
- 理由が空の行と、ファイルが限度を超えていない・無い・数えない行は、要らない行として止める。
- 止めるのは、限度を超えたものがあるとき、除外の表に要らない行があるとき、測定そのものが失敗したときである。
- ツールが無いことは失敗にせず、測っていないものとインストールの方法を、行頭が `— ` の 1 行で出力する（→
  [言語ガードとツール / ツールが無いマシン](./languages.md#ツールが無いマシン)）。Rust は clippy が無くてもファイルの行数を判定する。
  TypeScript は、bun か `typescript` が無ければ、何も測っていないと 1 行で出力する。

派生リポジトリが設定するものは次のとおりである。

- `[git.pre_commit] steps` に `bootstrap size` のステップを書く。例は、配布する docs/harness/overview.md にある。commit 前の runner は言語を
  知らないので、書かなければ何も測らない。
- cargo を使うステップは、同じ lane に置いて直列に実行する。配布する docs/harness/overview.md の例は、`coverage` と同じ lane にしている。
- CI には、コードの大きさのためのインストールのステップを置かない。CI の `check` が `steps` の size のステップを実行し、ツールが無ければ
  1 行出力して成功する。インストールの方法は点検の C35 が出力する。

点検の C35 は、ステップが書かれているかと、ツールがあって起動するかを確認する。

- ツールが無い clone と、言語があるのにステップが無い clone は、`partial` になる。インストールするコマンドか、足すステップを出力する。
- 点検の終了コードは 1 になるが、commit 前のチェックは、ツールが無いことを失敗にしない。
- `[git.pre_commit] steps` が空の clone は、ステップを確認しない。空であることは C13 が出力する。
