# コードのチェック

commit 前に実行するコードのチェックのうち、テストのカバレッジとコードの大きさを説明する。

# テストのカバレッジ

テストが足りない処理が増えても、commit 前の検査にも点検にも CI にも出なかった。そこで、在る言語のテストを測り、
変えた行をテストが通っていない commit を `harness coverage` が止める（agents-harness の crates/agents-harness/src/coverage/）。
いまの言語は Rust だけで、
cargo-llvm-cov で測る。レポートは lcov の形式で読むので、別の言語は表（agents-harness の crates/agents-harness/src/languages/coverage.rs の `COVERAGES`）に行を足し、測るコマンドを足す。

- 引き金は追跡ファイル。表の `markers` に挙げた名前（Rust なら Cargo.toml）の追跡ファイルが 1 件も無ければ、その言語は
  有効にならず、何も出さない（言語が無ければ黙って通す。→ [言語ガードとツール / 言語が無いとき](./languages.md#言語が無いとき)）。
- 止める条件は、変えた行の割合だけ。commit が足した行（`git diff --cached` の追加行）のうち、計測された行を数え、
  テストが通った行の割合が `[coverage] min_changed`（既定 80）未満なら止める。通っていない行を file:line で並べ、
  直す先を「その行を通すテストを足す」に決められるので、[検査の考え方 / 止めるかどうか](./checks.md#止めるかどうか)に合う。
  数えられる変えた行が `[coverage] min_lines`（既定 10）に満たなければ、割合を判定しない（小さな commit では、通っていない
  1 行で割合が大きく動く）。全体の割合は参考に 1 行出すだけで、判定にも保存にも使わない。
- 変えた行の読み方。`git diff --cached` を読むので、この工程は git の hook の環境で起動する。派生リポジトリの検査は
  そうなる。index と作業ツリーが違うファイルは、行番号が
  テストの走らせたものと合わないので、判定から外してそう言う。測定を走らせる子には `GIT_*` を渡さない（テストが git を起動するため）。

派生リポジトリは、`[git.pre_commit] steps` に `bootstrap coverage` の工程を書く（届ける docs/harness/overview.md の例にある）。commit 前の runner は言語を
知らないので、書かなければ何も測らない。この工程は測定そのものがテストの実行を兼ねるので、同じテストを回す別の工程（`cargo test` など）は
置かない（二重に回る）。CI には、道具を入れる `bootstrap coverage --install` の工程を置く（届ける CI の例にある）。

点検の C34 は、道具が入っていない clone を `partial` にして入れるコマンドを出す（点検の終了コードは 1 になるが、commit 前の検査は
道具が無いことを失敗にしない）。道具を入れる工程は CI の workflow に置く（置かないと、道具が無いまま `partial` で赤くなる）。

## カバレッジに数える行

数える範囲は、測定の対象のうち、テストのコードと生成したコードを除いたもの。

- テストのコード。`tests/`・`examples/`・`benches/` と依存は cargo-llvm-cov が除く。ソースの中の `#[cfg(test)]` の項目は
  除かれないので、ハーネスが除く。除かないと、足したテストの行が通るので、通っていない本体の行を割合の中に隠す。除き方は rustfmt が作る形に頼った近似で、`#[cfg(test)]` の次の項目が
  `;` で終わらなければ、その項目の最初の行と同じ字下げで `}` から始まる次の行までを除く。終わりが見つからなければ除かず、その
  場所を出す。親が `#[cfg(test)]` を付けた `mod 名前;` で宣言するファイルと、package（`Cargo.toml` の隣）の `tests/` の下のファイルも、
  名前を問わず除く（`mod 名前;` とだけ宣言するファイルは、名前が `testing` でもコードとして測る）。大きさと文書の参照の検査も、同じ見分け方を使う。
- 生成したコード。`[coverage] exclude` に、パスに当てる正規表現を書く。読めない正規表現は、無視せずに止める。

子のプロセスの計測データを失わないための約束が 1 つある。テストが環境を空にして `harness` を起動すると、cargo-llvm-cov が
設定する `LLVM_PROFILE_FILE` が子に届かず、子の計測データが子の作業ディレクトリに書かれて仮の clone と一緒に消える。
通っているはずの行が通っていないと数えられる。派生リポジトリのテストが
環境を空にして子を起動するときは、`LLVM_PROFILE_FILE` を渡し直す。

## カバレッジのツールと実行

道具は 2 つ。cargo-llvm-cov は mise の conf.d に宣言し（→
[言語ガードとツール / CLI のツールのバージョン](./languages.md#cli-のツールのバージョン)）、
LLVM の道具は rustup の component の llvm-tools で、その clone の toolchain に足す。

- 入れるのは、在る言語の clone だけで、セッションの頭だけ（→ [言語ガードとツール / ツールのインストール](./languages.md#ツールのインストール)）。
  `[coverage] install = false` なら入れない。入れたことと入れられなかったことは 1 行で出す。
- llvm-tools はハーネスの持ち物ではない toolchain に component を足す。派生リポジトリで足されるのは、その clone の
  `cargo` が使う toolchain（mise が rust を管理していればそれ、無ければ rustup の既定）。足すのは `rustup component add llvm-tools` で、
  足した component は toolchain の中に残る。
- 道具が無いことは失敗にしない（→ [言語ガードとツール / ツールが無いマシン](./languages.md#ツールが無いマシン)）。測っていないことと
  入れるコマンドを 1 行出して通す。「通った」とは出さない。その行は行頭を `— ` にしてあり、commit 前の検査の runner は、通った工程でもこの行を出す
  （→ [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）ので、commit のときの hook の出力に出る。
  変えた行が無い・変えた行が少なくて判定しない、の通常の 2 行は `· ` で始め、runner は出さない。道具を入れた CI は、`harness coverage --strict` で道具が無いことも失敗にする。
- 測定は `cargo llvm-cov --workspace --no-fail-fast --lcov` で、テストの実行を兼ねる。計測用の build の置き場
  （target/llvm-cov-target）は clone ごとに作られる。debug 情報を付けない build にして小さくする。呼び出し側が `CARGO_PROFILE_DEV_DEBUG` を指定していれば、それに従う。
- 測定が終われば（通っても・落ちても・時間切れでも。起動できなかったときを除く）、`cargo llvm-cov clean --profraw-only` で、その実行の計測の
  生ファイル（`.profraw`）を消す。消すのは `.profraw` だけで、集計したデータと build は残る（次の実行は遅くならない）。
  消せなくても言わず、判定も変えない（次の実行の頭で道具が消す）。`--lcov` で渡したレポートの判定は測定を起動しないので、消しもしない。
- 測る前に、workspace の target の古い build の実行ファイルを消し、消した数を `· ` の行で出す（調べられない・消せないときは何もせず、判定は変わらない）。

下位コマンドの引数は `--always`（変えた行が無くても測る。この工程がテストの実行を兼ねるとき）・`--strict`・`--install`・
`--lcov <ファイル>`（測らず、渡したレポートで判定する）。決めた理由と却下した案は agents-harness の
docs/decisions/languages.md の「テストのカバレッジは変えた行の割合で commit の前に止め、全体の割合と前の値は止める条件にしない」などにある。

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
