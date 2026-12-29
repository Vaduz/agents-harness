//! Takes the next ADR number without duplicates across sessions (`harness adr-next`. C23).
//!
//! The reservation directory is `adr-numbers-<first 12 characters of the SHA of the first commit>-<first 12 characters
//! of the sha256 of the identity of origin>` in the OS temporary directory, with one `<NNNN>.json` per number whose
//! content is `{"slug", "pid", "at"}`. The name of the directory
//! contains origin (→
//! docs/decisions/docs-checks.md#adr-の番号の予約の置き場は-origin-の識別も鍵にする), so it is not shared with
//! sessions of earlier versions. A reservation is created in a way that fails if the file
//! already exists (create_new). The reason is in `description` (the description shown by `--help`).
//!
//! This file holds the entry point and the order of the stages. The rest is in the children.
//!
//! - `location` — where the reservations are kept (the identity of the repository and of origin).
//! - `numbers` — the numbers of ADRs and reservations, and the reservation of a number.
//! - `remote` — the numbers that the default branch of origin already carries.
//! - `operations` — `--dir`, `--list`, `--release` and the reservation for a slug.

mod location;
mod numbers;
mod operations;
mod remote;

use super::{adr_rules, common};
use crate::msg;

/// The description shown by `<subcommand> --help`.
pub fn description() -> String {
    msg!(
        "adr_next.help",
        "ADR の次の番号を、セッションをまたいで重複しないように取る（C23）。

    harness adr-next <slug>     予約して <置き場>/0005-<slug>.md を出す
    harness adr-next --list     いま予約されている番号を見る
    harness adr-next --release 0005   使わなかった番号を返す

なぜ要るか: 「次の空き番号」を各自が `docs/adr/` を見て決めると、同時に走っているセッションが
同じ番号を取る。ディレクトリを見るだけでは、相手がまだ commit していない番号が見えない
（輸出元では実際に同じ番号の ADR が 2 本できた）。

予約の置き場は OS の一時ディレクトリで、clone をまたいで同じ場所を見る（番号はプロジェクト
全体で 1 本なので、clone ごとに分けると意味が無い）。ディレクトリ名は**リポジトリの最初の commit**
（`git rev-list --max-parents=0 HEAD`。複数あれば最小）の SHA の先頭 12 桁と、**origin の識別**の sha256 の
先頭 12 桁から作る（`adr-numbers-<SHA>-<origin>`）。origin の識別は
`git remote get-url origin`（insteadOf を展開した値）から、scheme・ユーザ名と資格情報・port を除き、scp 形
（`host:path`）を `host/path` に直し、末尾の `/` と `.git` を除き、小文字にしたもの。同じリポジトリの clone なら、
clone のディレクトリ名・URL の形（ssh と https）に関わらず同じ置き場になる。最初の commit が同じでも origin の
違うリポジトリ（テンプレートから作ったリポジトリ・fork・mirror）は別の置き場になり、履歴を書き換えて最初の
commit が変わった clone も別の置き場になる。前は最初の commit だけから作っていて、テンプレートとそこから作った
リポジトリが番号の列を共有した。前の置き場（`adr-numbers-<SHA>`）は読まない。

origin が手元のパス（`file://` を含む）なら、そのリポジトリの origin を辿る（深さ 8 まで）。辿った先に origin が
無ければ、URL の代わりにそのリポジトリの git の共通ディレクトリの絶対パスを使う。origin の無い clone と、そこから
clone した clone は同じ置き場になる。commit が 1 つも無い clone（最初の commit の前）だけは、ディレクトリ名から作る。

予約は `x` モード（既にあれば失敗する作り方）で作るので、同じ瞬間に 2 つのプロセスが来ても
片方だけが勝つ。予約は消さない。使わなかった番号は `--release` で返すか、そのまま歯抜けに
してよい（番号は採番順で意味を持たない）。一時ディレクトリが消えても、ディスクにある ADR の
最大値から続きを取るので壊れない。

次の番号は、ディスクにある ADR の最大値と予約の最大値のほかに、**origin の既定の branch**（`refs/remotes/origin/HEAD` の指す先。
無ければ `origin/main`、`origin/master`）に在る ADR の最大値からも続ける。別の clone が commit して push した番号は、この clone が
pull するまでディスクに無く、予約も別の一時ディレクトリ（`TMPDIR` が違うセッション）や掃除で見えないことがあるため。読むのは
最後に取得した remote-tracking の ref で、通信はしない（古ければ先に `git fetch` する）。ファイル名は、番号の後ろが slug の形でなくても
（`harness docs` が ADR に数えるもの）、番号を取り直さない。この予約を通さずに作られた ADR と、別のマシンで作られた ADR と、取り込みの
後に生まれた番号の重なりは、`harness docs` の検査が止める。

ADR の置き場は設定 `[docs] adr_dir`（既定は `docs/adr/`）。`--dir` を付けるとそれが設定に勝つ。"
    )
}

/// Runs `harness adr-next` and returns the exit code.
///
/// The stages, in order: `take_dir` (reads `--dir` and removes it from the arguments; without it the place is `[docs] adr_dir`); `list` (`--list`: the reserved
/// numbers and the largest number on disk); `release` (`--release <number>`: gives back a reservation); `find_slug` (the
/// slug is the first argument that does not start with `-`) and `no_slug` (without one, prints the description to
/// standard error); `reserve_slug` (reserves a number, checks the form of the slug and prints the result). `--list` and
/// `--release` are looked for in this order and the first one found ends the run, so `--list` wins when both are given.
pub fn main(args: &[String]) -> i32 {
    let root = common::root();
    let (dir, args) = operations::take_dir(args);
    let adr_dir = root.join(dir.unwrap_or_else(|| adr_rules::adr_dir(&common::settings())));

    if args.iter().any(|arg| arg == "--list") {
        return operations::list(&adr_dir);
    }
    if let Some(at) = args.iter().position(|arg| arg == "--release") {
        return operations::release(&args, at);
    }
    let Some(slug) = operations::find_slug(&args) else {
        return operations::no_slug();
    };
    operations::reserve_slug(root, &adr_dir, &slug)
}
