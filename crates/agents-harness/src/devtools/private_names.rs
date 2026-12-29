//! `private-names`: finds, in the tracked files of the harness repository, the names that must not be published. The list
//! of names is **not in the repository**: a list in the repository would publish what it is meant to keep out, and so
//! would hashes of the names (→ docs/decisions/checks.md#公開しない名前の一覧はリポジトリの外に置いて照らす).
//!
//! The output never holds a name, nor the matched line: a failing run is likely to be pasted into a pull request. A hit
//! is shown as the path, the line number and the line number of the entry in the list, and a name in a path is masked.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::msg;
use crate::private_names::{self, List, Name, masked};

/// The description for `private-names -h`.
pub fn description() -> String {
    msg!(
        "private_names.help",
        "追跡するファイルに公開してはいけない名前が無いかを、リポジトリの外の一覧と比較する。

    harness private-names

一覧のファイル:
- 環境変数 AGENTS_HARNESS_PRIVATE_NAMES が指すファイル。
- 指していなければ、$XDG_CONFIG_HOME（無ければ ~/.config）の下の agents-harness/private-names。
- 1 行に 1 つの名前を書く。# で始まる行と空の行は読まない。

マッチのしかた:
- 大文字と小文字を区別しない。
- 名前を空白・-・_ で分けた語が、空白・-・_ のどれか 1 つでつながる形と、続けて書いた形にマッチする。
- 前か後が ASCII の英字の箇所はマッチしない。数字や日本語の文字が続く箇所はマッチする。
- 読むのは、追跡するファイルのワーキングツリーの内容とパス。commit のメッセージ・PR の本文・Issue は読まない。

出力は、パス:行 と一覧の行番号だけ。名前と行の本文は出さない。普通の語と同じ名前が普通の文にマッチしたときは、文を書き換えるか、
一覧からその名前を外す。

終了コード:
    0  マッチが無い。一覧のファイルが無いか、名前が 1 つも無いときは、比較していないことを 1 行出して 0
    1  マッチがある。一覧やファイルを読めない。環境変数が指すファイルが無い
    2  引数の誤り、ハーネスのリポジトリでない

詳細は {ref:docs/development.md#公開してはいけない名前の一覧}。"
    )
}

/// The contents of a tracked path in the working tree: the target of a symlink, or the bytes of a file (read as UTF-8,
/// with what is not UTF-8 replaced). None for a path that is not there (deleted and not yet staged, or a submodule).
fn contents(path: &Path) -> Result<Option<String>, std::io::Error> {
    let meta = match fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(why) if why.kind() == ErrorKind::NotFound => return Ok(None),
        Err(why) => return Err(why),
    };
    if meta.is_dir() {
        return Ok(None);
    }
    if meta.is_symlink() {
        return Ok(Some(fs::read_link(path)?.to_string_lossy().into_owned()));
    }
    Ok(Some(String::from_utf8_lossy(&fs::read(path)?).into_owned()))
}

/// The hits in the tracked files, one line each.
fn scan(root: &Path, names: &[Name]) -> Result<Vec<String>, String> {
    let listed =
        super::all_tracked(root, &[]).ok_or_else(|| msg!("private_names.ls_files", "git ls-files が失敗した"))?;
    let mut hits = Vec::new();
    for rel in &listed {
        let shown = masked(rel, names);
        for name in names.iter().filter(|name| name.is_in(rel)) {
            hits.push(msg!(
                "private_names.hit_path",
                "{path}: ファイル名（一覧の {entry} 行目）",
                path = shown,
                entry = name.line
            ));
        }
        let text = contents(&root.join(rel)).map_err(|why| {
            msg!(
                "private_names.unread_file",
                "{path} を読めない: {why}",
                path = shown,
                why = why.kind().to_string()
            )
        })?;
        for (index, line) in text.iter().flat_map(|text| text.lines()).enumerate() {
            for name in names.iter().filter(|name| name.is_in(line)) {
                hits.push(msg!(
                    "private_names.hit_line",
                    "{path}:{line}（一覧の {entry} 行目）",
                    path = shown,
                    line = index + 1,
                    entry = name.line
                ));
            }
        }
    }
    Ok(hits)
}

/// Prints that nothing was compared. The line begins with `— `, which is what `check` shows of a stage that passed.
fn nothing_compared(path: &Path) -> i32 {
    println!(
        "— {}",
        msg!(
            "private_names.nothing",
            "公開してはいけない名前は比較していない（一覧が無いか空: {path}）",
            path = path.display().to_string()
        )
    );
    0
}

fn parse(args: &[String]) -> Option<()> {
    args.is_empty().then_some(())
}

pub fn main(args: &[String]) -> i32 {
    let root = match super::harness_entry(args, parse, &msg!("private_names.usage", "使い方: private-names")) {
        Ok(((), root)) => root,
        Err(code) => return code,
    };
    let names = match private_names::load() {
        Ok(List::Names(names)) => names,
        Ok(List::Nothing(path)) => return nothing_compared(&path),
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let hits = match scan(root, &names) {
        Ok(hits) => hits,
        Err(why) => {
            eprintln!("private-names: {why}");
            return 1;
        }
    };
    println!(
        "— {}",
        msg!(
            "private_names.compared",
            "公開してはいけない名前と比較した: 名前 {names}・マッチ {hits}",
            names = names.len(),
            hits = hits.len()
        )
    );
    for hit in &hits {
        println!("  {hit}");
    }
    if hits.is_empty() {
        return 0;
    }
    eprintln!(
        "{}",
        msg!(
            "private_names.fix",
            "公開してはいけない名前がある。名前を一般の言い方か架空の名前に置き換える（→ \
             {ref:docs/development.md#公開してはいけない名前の一覧}）"
        )
    );
    1
}
