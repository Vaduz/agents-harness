//! Takes the next ADR number without duplicates across sessions (`harness adr-next`. C23).
//!
//! The reservation directory is `adr-numbers-<first 12 characters of the SHA of the first commit>-<first 12 characters
//! of the sha256 of the identity of origin>` in the OS temporary directory, with one `<NNNN>.json` per number whose
//! content is `{"slug", "pid", "at"}`. The name of the directory
//! contains origin (→
//! docs/decisions/docs-checks.md#adr-の番号の予約の置き場は-origin-の識別も鍵にする), so it is not shared with
//! sessions of earlier versions. A reservation is created in a way that fails if the file
//! already exists (create_new) (→ docs/decisions/docs-checks.md#claimsdriftadr-nextlink-inventorylink-sweep-の--h-にあった理由).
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
        "ADR の次の番号を予約して、作成するファイルのパスを出力する。同時に実行した複数のセッションが、同じ番号を取らないようにする。

    harness adr-next <slug> [--dir <ディレクトリ>]   予約して <ディレクトリ>/0005-<slug>.md を出力する
    harness adr-next --list                          予約されている番号と、既にある最大の番号を出力する
    harness adr-next --release 0005                  使わなかった番号を返す

番号の決め方:
- ディスクにある ADR、予約、origin の既定の branch（最後に取得した remote-tracking の ref）にある ADR の、最大の番号の次。通信はしないので、古ければ先に `git fetch origin <既定のブランチ>` を実行する。
- 予約は、OS の一時ディレクトリに置く。同じ origin と同じ最初の commit を持つ clone は、同じ予約を見る。`TMPDIR` が違うセッションの予約は見えない。
- 予約は削除しない。使わなかった番号は `--release` で返すか、欠番のままにする。
- 番号の重複は `harness docs` がエラーにする。

オプション:
    --dir <ディレクトリ>  ADR のディレクトリ（既定は設定の `[docs] adr_dir`、その既定は docs/adr/）

slug は kebab-case（英小文字・数字・ハイフン）で指定する。

終了コード:
    0  予約した、一覧を出力した、または番号を返した（予約されていない番号を含む）
    1  予約のディレクトリを使えないか、予約できないか、返せない
    2  引数の誤り（slug が無いときは、この説明も出力する）"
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
    let words = usize::from(!args.iter().any(|arg| arg == "--list" || arg == "--release"));
    if let Some((known, valued, _)) = crate::args::accepted::of("adr-next")
        && let Some(code) = crate::args::refuse_args_in("adr-next", args, known, valued, words)
    {
        return code;
    }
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
