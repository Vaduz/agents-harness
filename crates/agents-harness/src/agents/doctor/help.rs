//! The description of `doctor --help`.

use crate::msg;

/// The description of `doctor --help` (cli prints it after the name and the one-line description).
pub fn description() -> String {
    msg!(
        "doctor.help",
        "エージェントの設定を項目ごとに点検し、結果を 1 項目 1 行で出力する。問題のある項目には、次にすることを付ける。\n\n    harness doctor [-v|--verbose] [--json] [--local] [--with-ai[=<id>,…]]\n\n点検する項目（id の先頭がグループ。番号には欠番がある）:\n- T: ハーネスの設定・文書・チェッカーが、ハーネスの決まりと合っているか\n- C: フック・guard・共通指示・skill・commit 前のチェックなど、エージェントの設定が有効か\n- GH: GitHub のリポジトリと workflow の設定\n- H: ホストのエージェントを起動して確認する。--with-ai を付けたときだけ実行する\nharness の実行ファイルだけで動き、Node・bun・Python は要らない。\n\nオプション:\n    -v, --verbose       skipped の項目も理由と一緒に出力する。対象の項目には、確認した条件を 1 行ずつ出力する\n    --json              結果を JSON で標準出力に出力する。集計の行は標準エラー出力に出る\n    --local             GH の項目で GitHub へリクエストしない（commit 前のチェックが使う）\n    --with-ai[=<id>,…]  H の項目も実行する。AI を呼ぶので利用枠を消費する。例: --with-ai=H01,H03。CI では使えない\n\n出力:\n- 1 項目を 1 行で出力する: 状態の記号・重要度（必須・高・中・低）・id・名前。ほかの項目の結果を前提にする項目は、その項目の下にインデントする。同じ階層は重要度の高い順に並ぶ。\n- defect・partial・missing の項目には、次にすること・概要・ソース・導入方法を続けて出力する。\n- 各項目は 3 つの観点で点検する（括弧は --json のキー）:\n    設定 (configured)  設定が書かれていて、読める\n    実体 (installed)   設定が指すファイルやプログラムがある\n    動作 (invocation)  実際に実行して、期待どおりの結果になる\n- 観点ごとの結果:\n    pass     期待どおり\n    fail     期待と違う\n    missing  ユーザが設定を書く・ツールを入れる・ファイルを置くまで、成り立たない\n    null     doctor は確認しない（画面では —）。理由は -v か、--json の evidence の notCheckedHere で分かる\n- 項目の状態:\n    ✓ implemented  確認した観点がすべて pass\n    ✗ defect       fail の観点がある\n    ? partial      pass の観点と missing の観点がある\n    ○ missing      確認した観点がすべて missing\n    ⊘ disabled     設定で無効にしている\n    — skipped      このリポジトリは対象外、または --with-ai が無いので実行していない（-v で出力する）\n- harness init の直後は設定が空なので、missing と skipped の項目が多い。defect と partial は 0 件になる。\n\n終了コード:\n    0  defect と partial の項目が無い\n    1  defect か partial の項目がある\n    2  引数の誤り（知らないフラグ、余分な引数、H に無い id）、または CI で --with-ai を付けた\n\n詳しくは {ref:src/agents_harness/docs/checks.md#doctor-の観点と項目の状態} を参照。"
    )
}
