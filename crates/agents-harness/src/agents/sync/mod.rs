//! `sync`.
//!
//! Division of roles: `plan` builds the plan and the first-stage output; `apply` writes and records (its child `record` rewrites the text of the record); `merge` merges the
//! wiring (values use the crate's `pyjson`); `next` handles the "next steps" and the paths to stage; `seeds` says in them
//! that the seeds are behind; `auto` does the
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
mod repair;
pub mod seeds;
pub mod stage;
pub mod version;

use crate::{config, msg, pin};

/// Description shown by `sync --help`.
pub fn description() -> String {
    msg!(
        "sync.help",
        "ハーネスを入れたリポジトリのファイルとフックの設定を、固定したバージョンと一致させる。

    harness sync                  一致させる
    harness sync --check          何も書かず、差を表示する
    harness sync --to <tag>       固定するバージョンを <tag> にして一致させる
    harness sync --to [latest]    最新の Release にバージョンアップする

対象は、実行したディレクトリの git のワーキングツリー。配布するファイルの一覧は、ハーネスに同梱した harness-delivery.toml にある。

一致させる内容:
- ハーネスのファイル: 中身と実行権限を同梱のバージョンにする。配布する .md の中のパスは、このリポジトリで開ける形に書き換えてから比較する。
- 前に配布して、このバージョンでは配布しないファイル: 削除する。前に配布した一覧は .agents/harness/harness-pin.toml の delivered にある。
- 配布をやめた seed のコピー: 編集していなければ削除し、編集していれば削除せず、表示する。delivered が無いリポジトリでも同じ。
- 配布先のディレクトリにある、一覧に無いファイル: 削除せず、表示する。
- 絶対パス、.. を含むパス、.git の中のパス: 削除しない。
- symlink: 作り直す。その場所に実体があるか、親が symlink なら、書かずに表示する。
- .claude/settings.json: ハーネスが管理するキーだけをマージする。
- core.hooksPath: 条件を満たすときだけ、ハーネスの git のフックに向ける。条件は harness git-hooks と同じ。

--to:
- そのバージョンがインストールされていなければ mise でインストールする。次に .config/mise/conf.d/agents-harness.toml のバージョンを書き換え、そのバージョンの実行ファイルで一致させる。インストールできなければ何も書かない。
- tag を省くか latest にすると、最新の Release を mise latest で確認する。ユーザの mise の minimum_release_age に従う。確認できなければ何も書かない。
- prerelease のバージョンは指定できない。
- --check を付けると、固定するバージョンだけを比較し、ファイルの差は表示しない。

--to を付けないとき:
- 固定のファイル（.config/mise/conf.d/agents-harness.toml）に git の衝突のマーカーがあれば、--check でも何も書かず、ステージもせず、直し方を表示する。--to <tag> は実行でき、固定のファイルを書き直す。
- 前に配布した一覧のファイル（.agents/harness/harness-pin.toml）に衝突のマーカーがあれば、--check でも何も書かず、ステージもせず、直し方を表示する。
  --to <tag> は、衝突の両側にある項目だけで記録を書き直す。片側だけの項目のファイルは削除せず、残ったものを表示する。
  --to <tag> --check は、何を書き直すかを表示して 1 で終わる。
- 実行中のバージョンが固定したバージョンと違えば、--check でも何も書かない。固定が無いリポジトリでは比較しない。

出力:
- 書く前に「これから触るもの」を表示する。--check はここで終了し、sync がステージするパスを表示する。
- 書いた後に「やったこと」と「次にすること」を表示する。

書いた後:
- 配布・書き換え・削除したファイルと、commit していないバージョンの固定のファイルを、パスを指定して git add でステージする。commit はしない。ほかの変更はステージしない。
- git add が失敗したときは、実行する git add の行を「次にすること」に表示する。終了コードは変わらない。
- 適用の記録がある clone で seed がこのバージョンより古いときは、「次にすること」で、commit の前の template apply を挙げる。適用できない seed はファイル名を表示する。sync は seed を書かない。

終了コード:
    0  書いた、または差が無い（--check でも）
    1  --check で差がある（core.hooksPath の向け先は数えない）。書けないファイルがある。または理由を表示して終了した（インストールできない、最新の Release を確認できない、prerelease のバージョン、記録を読めないなど）
    2  引数の誤り、固定のファイルか記録の衝突のマーカー、固定したバージョンと実行中のバージョンの違い、またはハーネスのリポジトリ
--to が固定したバージョンの sync に任せたときは、その sync の終了コードを返す。

詳しくは、ハーネスのリポジトリの docs/upgrade.md の「バージョンアップ」を参照。"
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
                "{root} はハーネスのリポジトリ（配布元）なので、sync は何も書かない",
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
                        "最新の Release を確認できない（{why}）。何も書いていない。mise が使えなければ、先に mise を使えるようにする。使えるなら、sync --to <tag> でバージョンを指定する",
                        why = why
                    )
                );
                return 1;
            }
        }
        println!("{}", msg!("sync.latest", "最新の Release: {to}", to = to));
    }
    if to.is_empty() {
        if let Some(code) = version::refuse_conflicted_pin(root) {
            return code;
        }
        if let Some(code) = version::refuse_conflicted_record(root) {
            return code;
        }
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
