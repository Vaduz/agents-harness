//! `sync`.
//!
//! Division of roles: `plan` builds the plan and the first-stage output; `apply` writes and records (its child `record` rewrites the text of the record); `merge` merges the
//! wiring (values use the crate's `pyjson`); `next` handles the "next steps" and the paths to stage; `auto` does the
//! automatic upgrade at session start; `version` is the side of the pinned version (handing over to its sync, and refusing
//! to deliver another version's bundle); `deliver` is the two ways a run delivers (the plain sync and `--to`). This file
//! handles the arguments, the description, and the parts the children share. A caller names a child itself: init calls
//! `plan::diff::plan_sync`, `plan::render::render`, `apply::apply`, `version::handover`, `apply::report_applied`, and
//! `stage::stage_paths`.

pub mod apply;
pub mod auto;
mod deliver;
mod errors;
pub mod merge;
pub mod next;
pub mod plan;
pub mod stage;
pub mod version;

use crate::{config, msg, pin};

/// Description shown by `sync --help`.
pub fn description() -> String {
    msg!(
        "sync.help",
        "届けるファイルと配線を、導入したバージョンに一致させる。

    harness sync           一致させる
    harness sync --check   差を出すだけ（1 バイトも書かない）
    harness sync --to <tag>   バージョンアップしてから一致させる
    harness sync --to [latest]   最新の Release にバージョンアップする（tag を省くか latest）

`--to <tag>` は、そのバージョンが入っていなければ mise で入れてから、conf.d（.config/mise/conf.d/agents-harness.toml）の
バージョンを書き換え、そのバージョンの置き場の実行ファイルがいま起動している実行ファイルと違えば、その sync に渡し直す
（固定したバージョンのファイルを、そのバージョンのコードで届けるため）。入れられなければ
何も書かない。tag を省くか latest にすると、最新の Release（mise latest。ユーザの mise の minimum_release_age に従う）に
バージョンアップし、最新が分からなければ何も書かずに 1 で止まる。

対象は cwd の clone。何を届けるかの正本は同梱した harness-delivery.toml で、ここには書き写さない。

- 届けるファイルは同梱した中身と完全に一致させる。中身と実行権限の両方を比べる。実行権限は一覧の
  executable が決める。届ける .md は、中の名指しを派生リポジトリの clone で開ける形へ書き換えて届け、比べるのも書き換えた後の
  中身。
- 前に届けて、このバージョンでは届けないファイルは消す。消す対象は、バージョンの固定ファイル（.agents/harness/harness-pin.toml）の
  delivered の欄から引く。記録が無い clone では何も消さない。絶対パスと .. を含むパスは消さない。届ける置き場に在る、記録にも
  一覧にも無いファイルは、消さずに並べる。記録は、ほかのキーとコメントを残して delivered の塊だけを書き換える。
- symlink は張り直す。張る場所に実体が在るときと、親に symlink が挟まるときは書かずに知らせる。ただし、挟まる symlink が
  同じ回に消すものなら、消した後に書く。
- .claude/settings.json は、一覧の merge が挙げるキーだけを項目単位で混ぜる。リストは和集合。hooks はハーネスの項目
  （bootstrap を指すもの）だけを入れ替える。キーの並びは手元のまま保つ。
- git の hook の置き場（core.hooksPath）は githooks の判定で向ける。
- 出力は 2 工程。1 工程目は書く前に「これから触るもの」を出す。--check は 1 工程目で終わり、届けたファイル・symlink・混ぜる
  キー・記録に差が在れば終了コード 1（core.hooksPath の向け直しは数えない）。2 工程目は「やったこと」と「次にすること」。
- 書き終えたら、届けた・書き換えた・消したファイルを、sync が自分でパスを名指して git add でステージする（commit はしない。
  `git add -A` と `git add .` は使わず、sync の外でステージした変更とステージしていない編集には触れない）。記録（バージョンの
  固定ファイルと conf.d）に commit していない変更が在れば、それもステージする。「次にすること」は、ステージしたファイルの数を言う。
  git add が失敗したとき（index.lock が在るなど）は、終了コードをほかの工程の判定のままにし、「次にすること」にまとめた 1 行の
  git add を出して使う人に任せる。--check は何もステージせず、ステージするパスを一覧に出す。`--to` で固定したバージョンの sync に
  渡し直したときは、その sync が成功で終わったら、渡し直した側でも記録（delivered）・conf.d・中身が変わった混ぜる先から名指してステージする
  （渡し先がステージしない古いバージョンのことがあるため。渡し先が先にステージしていれば、何も足さない）。自動のバージョンアップ
  （セッションの開始時）は別の流れで、自分で commit まで行う。
- `--to` を付けない sync は、いま起動しているバージョンが conf.d の固定したバージョンと違えば、--check でも何も書かずに 2 で止める（違うバージョンの
  同梱を届けると、固定したバージョンの sync --check が差を出すため）。conf.d のバージョンの文字列が違っても、固定したバージョンの
  置き場の実行ファイル（bootstrap が起動するもの）がいま起動しているバージョンを名乗るなら通し、固定が無い clone は照合しない。固定したバージョンで
  届けるなら sync --to <固定したバージョン>、いま起動しているバージョンにバージョンアップするなら sync --to <そのバージョン> を打つ。
- ハーネスのリポジトリ自身では何も書かずに 2 で止める（届ける元そのもので、届け先ではないため）。"
    )
}

/// One-line usage.
fn usage() -> String {
    msg!("sync.usage", "使い方: sync [--check] [--to [<tag>|latest]]")
}

/// List separator (in the display language).
fn list_separator() -> String {
    msg!("sync.list_separator", "・")
}

/// The line saying that nothing was written because of `--check`.
fn check_only() -> String {
    msg!("sync.check_only", "--check なので何も書いていない。")
}

/// A word with the same meaning as omitting the tag of `--to` (the latest Release).
const LATEST: &str = "latest";

pub fn main(rest: &[String]) -> i32 {
    let checking = rest.iter().any(|arg| arg == "--check");
    let others: Vec<&str> = rest
        .iter()
        .map(String::as_str)
        .filter(|arg| *arg != "--check")
        .collect();
    let mut to = String::new();
    if others.first() == Some(&"--to") && matches!(others.len(), 1 | 2) {
        to = others.get(1).unwrap_or(&LATEST).to_string();
    } else if !others.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "sync.unknown_args",
                "知らない引数: {args}（{usage}）",
                args = others.join(" "),
                usage = usage()
            )
        );
        return 2;
    }
    let root = config::repo_root::root();
    if config::repo_root::declares_harness(root) {
        eprintln!(
            "{}",
            msg!(
                "sync.harness_repository",
                "{root} はハーネスのリポジトリ（届ける元）なので、sync は何も書かない",
                root = root.display()
            )
        );
        return 2;
    }
    if to == LATEST {
        match pin::mise::latest(root) {
            Ok(found) => to = found,
            Err(why) => {
                eprintln!(
                    "{}",
                    msg!(
                        "sync.latest_unknown",
                        "最新の Release が分からない（{why}）。何も書いていない（sync --to <tag> で明示する）",
                        why = why
                    )
                );
                return 1;
            }
        }
        println!("{}", msg!("sync.latest", "最新の Release: {to}", to = to));
    }
    if to.is_empty() {
        if let Some(code) = version::refuse_other_version(root) {
            return code;
        }
        deliver::sync_tree(root, checking)
    } else {
        deliver::retarget(root, &to, checking)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_only_line_says_that_nothing_was_written() {
        // Passing example: the line names the flag. Failing example: it does not name another flag.
        let text = check_only();
        assert!(text.contains("--check"), "{text}");
        assert!(!text.contains("--dry"), "{text}");
    }
}
