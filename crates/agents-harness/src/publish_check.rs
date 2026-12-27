//! `harness publish-check`: what the git hooks run so that a name or an address that must not be published does not get
//! into a commit, and is not pushed (→ docs/decisions/checks.md#公開しない名前とアドレスは-commit-の時と-push-の前に-git-の-hook-が止める).
//! Like the guard's rule, it applies with `[guard] private_names = true` on a machine that has the list. It never prints
//! a name or an address: what it prints reaches the transcripts of agents.

mod findings;
mod git;
mod push;

use std::io::Read;
use std::path::Path;

use crate::private_names::{self, List, Name};
use crate::{config, msg};
use findings::Findings;

/// The description for `publish-check -h`.
pub fn description() -> String {
    msg!(
        "publish_check.help",
        "publish-check — 公開しない名前とアドレスが commit と push に入るのを止める。git の hook が起動する

    harness publish-check identity            これから作る commit の作者とコミッター
    harness publish-check message <ファイル>  commit のメッセージと、作者とコミッター
    harness publish-check push <remote> <url> pre-push の標準入力の ref について、相手にまだ無い commit

内容から binary と git が判定し、属性でも text とされていないファイルは、中身を比べない（名前は比べる）。属性（`-diff` など）で binary とされたファイルは比べる。
設定 `[guard] private_names = true` のリポジトリで、名前の一覧のあるマシンでだけ確認する。終了コードは 0（止めない）・1（止める）・2（使い方の誤り）。"
    )
}

pub fn main(args: &[String]) -> i32 {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    if !matches!(words[..], ["identity"] | ["message", _] | ["push", _, _]) {
        eprintln!("{}", description());
        return 2;
    }
    let names = match comparing(Path::new(".")) {
        Ok(Some(names)) => names,
        Ok(None) => return 0,
        Err(why) => {
            eprintln!("{why}");
            return 1;
        }
    };
    let outcome = match words[..] {
        ["identity"] => identity(&names).map(Findings::stop_commit),
        ["message", file] => message(Path::new(file), &names).map(Findings::stop_commit),
        ["push", _, url] => stdin().and_then(|refs| push::check(url, &refs, &names)),
        _ => Ok(0),
    };
    outcome.unwrap_or_else(|why| {
        eprintln!("{why}");
        1
    })
}

fn stdin() -> Result<String, String> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|why| why.to_string())?;
    Ok(text)
}

/// What `harness doctor` says when the repository at `top` has the setting on and nothing can be compared.
pub fn unprotected(top: &Path) -> Option<String> {
    if !matches!(on(top), Ok(true)) {
        return None;
    }
    match private_names::load() {
        Ok(List::Names(_)) => None,
        Ok(List::Nothing(_)) => Some(msg!(
            "publish_check.unprotected",
            "[guard] private_names は true だが、このマシンに公開しない名前の一覧が無い（か名前が無い）ので、名前もアドレスも確認していない。一覧は ${{XDG_CONFIG_HOME:-~/.config}}/agents-harness/private-names"
        )),
        Err(why) => Some(why),
    }
}

/// Whether the repository at `top` has the setting on.
fn on(top: &Path) -> Result<bool, String> {
    let guard = config::other::section_at(top, "guard")?;
    Ok(guard.get("private_names").and_then(toml::Value::as_bool) == Some(true))
}

/// The names to compare with, when the repository at `top` has the setting on and the machine has a list.
fn comparing(top: &Path) -> Result<Option<Vec<Name>>, String> {
    if !on(top)? {
        return Ok(None);
    }
    Ok(match private_names::load()? {
        List::Names(names) => Some(names),
        List::Nothing(_) => None,
    })
}

/// The author and the committer of the commit about to be made (`git var` answers for `--author` too).
fn identity(names: &[Name]) -> Result<Findings, String> {
    let mut findings = Findings::default();
    for (variable, author) in [("GIT_AUTHOR_IDENT", true), ("GIT_COMMITTER_IDENT", false)] {
        let ident = git::run(&["var", variable], None)?;
        // `Name <address> seconds zone`
        let (name, rest) = ident.split_once('<').unwrap_or((&ident, ""));
        let address = rest.split_once('>').map_or("", |(address, _)| address);
        findings.ident(author, name, address, names);
    }
    Ok(findings)
}

/// The message of the commit being made, as git will keep it, and who makes it.
fn message(file: &Path, names: &[Name]) -> Result<Findings, String> {
    let mut findings = identity(names)?;
    let mut text = std::fs::read_to_string(file).map_err(|why| why.to_string())?;
    // git removes comment lines only from a message that went through an editor, and tells its hooks that none was used
    // with `GIT_EDITOR=:`. With `-m` or `-F` a line that begins with `#` stays in the commit.
    if std::env::var_os("GIT_EDITOR").is_none_or(|editor| editor != ":") {
        // `git commit -v` puts the diff under this line.
        let kept = text
            .split("------------------------ >8 ------------------------")
            .next();
        text = git::run(&["stripspace", "--strip-comments"], Some(kept.unwrap_or_default()))?;
    }
    for (line, entry) in private_names::hits(&text, names) {
        findings.add(msg!(
            "publish_check.message_line",
            "commit のメッセージの {line} 行目（一覧の {entry} 行目）",
            line = line,
            entry = entry
        ));
    }
    Ok(findings)
}
