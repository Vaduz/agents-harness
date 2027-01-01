//! `harness records`: whose the records outside the clones are (tasks, saved conversations, schedule, cloud Workers), and how they follow a repository that was moved (→ docs/decisions/records.md#記録の持ち主は-clone-の-git-ディレクトリの-id-と-claim-で決める).

pub mod cli;
pub mod core;
pub mod io;

use crate::msg;
use cli::args::{Request, read_request};

/// The text of `harness records --help`.
pub fn description() -> String {
    msg!(
        "records.help",
        "clone の外に保存した記録（担当・保管した会話・予定・クラウドの Worker）が、どの clone のものかを表示し、移した・作り直したリポジトリの記録を引き継ぐか、退避する。

    harness records list
    harness records adopt <名前> [--check]
    harness records set-aside [--check]

サブコマンド:
- list: このリポジトリの key の下の記録の持ち主と、ほかの場所の記録（名前・前の clone・origin・件数・一致の理由）を表示する。何も書かない。
- adopt: <名前> の記録を、このリポジトリの記録にする。<名前> がこのリポジトリの key のときは、記録を動かさず、key の下の記録をこの clone のものにする。
- set-aside: このリポジトリの key の下の記録を退避する。

持ち主:
- どれも Organizer の clone で実行する。adopt と set-aside はマシン全体の状態を変えるので、エージェントは、ユーザが同意してから実行する。
- 記録の持ち主は、clone の git ディレクトリの agents-harness/repository-id と、clone の外の agents-harness/repos/<key>.json で決める。持ち主が別のリポジトリのとき、記録は表示せず、書き足さない。
- adopt は、ここと引き継ぐ記録に、同じ名前で別のセッションのクラウドの Worker があるときは、何も書かずに断る。どの出力にも、セッションの id とアドレスは出さない。
- adopt は、記録の場所に別の clone があるときは引き継がない。この clone のものと確定できない記録は、予定の承認を引き継がない。
- adopt と --check は、記録が一致する理由を表示する。一致するものが無い記録も、名前を指定すれば引き継ぐので、持ち主が確認してから実行する。
- 誤って引き継いだときは、adopt が表示した <key>-before-adopt-<時刻> を adopt すると取り消せる。
- clone を移した後は、新しい場所の記録の持ち主を記録するまで、Organizer の clone を含め、どの clone の会話も保管しない。持ち主を記録するのは、Organizer の clone で始めた Claude Code のセッションと、そこで実行する harness tasks list などのコマンド（Codex のセッションの開始では記録しない）。その後の Stop で最初から保管する。その前に終わったセッションは harness recall import で取り込む。

何も削除しない。退避した記録と、書き換える前のログは agents-harness/set-aside/ に残る（XDG_STATE_HOME の下。無ければ ~/.local/state の下）。

限界:
- 記録の持ち主を確認しないバージョンのハーネスは、持ち主が別の記録も表示し、書き足す。同じマシンのほかの clone もバージョンアップする。
- バージョンアップの前にパスを別のリポジトリが使っていた記録は、出どころが無いので、そのパスの clone のものになる。最初の claim の 1 行（セッションの開始時に画面にも表示する）で確認し、違うときは set-aside する。
- Claude Code と Codex の会話の記録は、ホストが clone のパスごとに持つ。移した clone の会話は元のパスの下に残り、ハーネスは移さない。

オプション:
    --check   adopt・set-aside: 何をするかを表示し、何も書かない

終了コード:
    0  実行した、または実行する対象が無い
    1  拒否した、または失敗した
    2  引数の誤り

詳しくは {ref:src/agents_harness/docs/multi-agent.md#clone-を移したときの記録} を参照。"
    )
}

/// The entry of `harness records`.
pub fn main(args: &[String]) -> i32 {
    match read_request(args) {
        Ok(Request::Help) => {
            println!("{}", description());
            0
        }
        Ok(Request::List) => cli::list::list(),
        Ok(Request::Adopt { name, check }) => cli::move_verbs::adopt_verb(&name, check),
        Ok(Request::SetAside { check }) => cli::move_verbs::set_aside_verb(check),
        Err(message) => {
            eprintln!("{message}");
            2
        }
    }
}
