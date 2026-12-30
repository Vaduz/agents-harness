//! `version`.

use std::env;
use std::fs;
use std::path::Path;

use crate::{config, githooks, msg, pin};

/// The description shown by `version --help`.
pub fn description() -> String {
    msg!(
        "version.help",
        "ハーネスの固定・インストール・実行中のバージョンを表示する。

    harness version

3 行を表示する:
- 固定したバージョン: .config/mise/conf.d/agents-harness.toml の値。このファイルが無ければ「無い」と表示する（harness init で導入する）。
- 入っているバージョン: 固定したバージョンのインストール先と、そこの harness のバージョン。インストールされていなければ理由を表示する（harness install でインストールする）。
- 起動している package: この実行ファイルのバージョンとパス。固定したバージョンの実行ファイルでなければ、そのことも表示する。

ハーネスのリポジトリでは固定しない。2 行目は開発用のビルドを表示し、古ければ作り直し方を 1 行足す。

終了コード:
    0  表示した
    2  引数の誤り

詳しくは、ハーネスのリポジトリの docs/upgrade.md の「バージョンアップの後の確認」を参照。"
    )
}

/// The crate's Cargo.toml in the harness repository (relative to the root).
const CRATE_MANIFEST: &str = "crates/agents-harness/Cargo.toml";
const BUILT: &str = env!("CARGO_PKG_VERSION");

/// The word for a version or a path that cannot be known.
fn unknown() -> String {
    msg!("version.unknown", "不明")
}

fn running_line() -> String {
    let exe = pin::exe::current_exe().map_or_else(unknown, |path| path.display().to_string());
    msg!(
        "version.running",
        "起動している package: {dist} {built}（実行ファイル {exe}）",
        dist = pin::DIST,
        built = BUILT,
        exe = exe
    )
}

/// The `[package] version` of the crate's Cargo.toml. Empty if it cannot be read.
fn manifest_version(root: &Path) -> String {
    let Ok(text) = fs::read_to_string(root.join(CRATE_MANIFEST)) else {
        return String::new();
    };
    let Ok(table) = text.parse::<toml::Table>() else {
        return String::new();
    };
    table
        .get("package")
        .and_then(|package| package.get("version"))
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string()
}

fn harness_lines(root: &Path) -> Vec<String> {
    let exe = pin::exe::current_exe();
    let target = root.join("target");
    let dev = exe.as_ref().is_some_and(|exe| exe.starts_with(&target));
    let mut lines = vec![
        msg!(
            "version.pinned_none_harness",
            "固定したバージョン: 無い（ハーネスのリポジトリ。開発用のビルドで起動する）"
        ),
        if dev {
            let rel = exe
                .as_ref()
                .and_then(|exe| exe.strip_prefix(root).ok())
                .map(|rel| rel.display().to_string());
            msg!(
                "version.installed_dev",
                "入っているバージョン: {dist} {built}（開発用のビルド {build}）",
                dist = pin::DIST,
                built = BUILT,
                build = rel.unwrap_or_default()
            )
        } else {
            msg!(
                "version.installed_not_dev",
                "入っているバージョン: 開発用のビルドではない（mise exec -- cargo build で target/ の下に作る）"
            )
        },
        running_line(),
    ];
    let want = manifest_version(root);
    if dev && !want.is_empty() && want != BUILT {
        lines.insert(
            2,
            msg!(
                "version.dev_stale",
                "開発用のビルドが古い（{crate_manifest} は {want}）。mise exec -- cargo build で作り直す",
                crate_manifest = CRATE_MANIFEST,
                want = want
            ),
        );
    }
    lines
}

fn derived_lines(root: &Path) -> Vec<String> {
    let Some(fixed) = pin::files::read_version(root) else {
        return vec![
            msg!(
                "version.pinned_none",
                "固定したバージョン: 無い（{conf_d}。harness init で導入する）",
                conf_d = pin::CONF_D
            ),
            msg!(
                "version.installed_unpinned",
                "入っているバージョン: 固定が無いので確認しない"
            ),
            running_line(),
        ];
    };
    if fixed.is_empty() && pin::files::has_conflict_mark(root) {
        return vec![
            msg!(
                "version.pinned_conflict",
                "固定したバージョン: 分からない（{conf_d} に衝突のマーカー（<<<<<<<）がある）",
                conf_d = pin::CONF_D
            ),
            msg!(
                "version.installed_conflict",
                "入っているバージョン: 固定が分からないので確認しない"
            ),
            running_line(),
        ];
    }
    let shown = if fixed.is_empty() {
        msg!(
            "version.no_tool_line",
            "（{conf_d} に {tool} の行が無い）",
            conf_d = pin::CONF_D,
            tool = pin::TOOL
        )
    } else {
        fixed
    };
    let head = msg!(
        "version.pinned",
        "固定したバージョン: {shown}（{conf_d}）",
        shown = shown,
        conf_d = pin::CONF_D
    );
    let place = match pin::mise::where_place(root, "") {
        Ok(place) => place,
        Err(why) => {
            return vec![
                head,
                msg!(
                    "version.not_installed",
                    "入っているバージョン: 入っていない（{why}）",
                    why = why
                ),
                running_line(),
            ];
        }
    };
    let have = pin::exe::place_version(&place);
    let body = msg!(
        "version.installed",
        "入っているバージョン: {dist} {have}（インストール先 {place}）",
        dist = pin::DIST,
        have = if have.is_empty() { unknown() } else { have.clone() },
        place = place.display()
    );
    let mut running = running_line();
    if !pin::exe::runs_from(&place) {
        running.push_str(&msg!(
            "version.not_pinned",
            "。固定したバージョンの実行ファイルではない（エージェントのペインなら {entry} restart --resume で再起動する。ほかのターミナルでは {entry} のパスで実行する）",
            entry = githooks::ENTRY
        ));
    }
    vec![head, body, running]
}

fn version_lines(root: &Path) -> Vec<String> {
    if config::repo_root::declares_harness(root) {
        harness_lines(root)
    } else {
        derived_lines(root)
    }
}

pub fn main(rest: &[String]) -> i32 {
    if !rest.is_empty() {
        eprintln!("{}", msg!("version.usage", "使い方: version（引数は取らない）"));
        return 2;
    }
    println!("{}", version_lines(config::repo_root::root()).join("\n"));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unknown_word_is_not_empty_and_is_what_the_running_line_shows_for_a_version_that_cannot_be_read() {
        // Passing example: the word is not empty. Failing example: a version that can be read is shown as it is, not as the word.
        assert!(!unknown().is_empty());
        let exe = pin::exe::current_exe().map(|path| path.display().to_string());
        let line = running_line();
        match exe {
            Some(exe) => assert!(line.contains(&exe), "{line}"),
            None => assert!(line.contains(&unknown()), "{line}"),
        }
    }
}
