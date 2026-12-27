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
        "追跡済みのファイルに、公開してはいけない名前が無いかを、リポジトリの外の一覧と照らす（→ {ref:docs/development.md#公開してはいけない名前の一覧}）。

    private-names    1 件でも当たれば exit 1

一覧は、環境変数 AGENTS_HARNESS_PRIVATE_NAMES が指すファイル。無ければ $XDG_CONFIG_HOME（無ければ ~/.config）の下の
agents-harness/private-names。1 行に 1 つの名前を書き、# で始まる行と空の行は飛ばす。一覧が無いか、名前が 1 つも無ければ、
何も照らしていないと 1 行で言って exit 0。一覧が在って読めないとき、環境変数が指すファイルが無いときは exit 1。
名前は、大文字と小文字を区別せず、名前の中の空白・-・_ で分けた語が、空白・-・_ のどれか 1 つでつながるか、続けて書かれた形に
当たる。前後が ASCII の英字の所は当たらない（数字と日本語が続くのは当たる）。見るのは追跡しているファイルの作業ツリーの中身と
パスで、commit のメッセージ・PR の本文・Issue は見ない。
当たりは パス:行 と一覧の行番号だけを出し、名前と行の本文は出さない。普通の語と同じ 1 語の名前が普通の文に当たったときは、
文を書き換えるか、一覧からその名前を外す。
ハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。"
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
            "公開してはいけない名前は照らしていない（一覧が無いか空: {path}）",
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
            "公開してはいけない名前と照らした: 名前 {names}・当たり {hits}",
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
