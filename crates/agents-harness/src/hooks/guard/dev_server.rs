//! How to launch and stop the dev server, the DB owner marker, bare runners, and `pkill` in the same command.
//!
//! A server launched outside management is not in the list of managed servers, and the user can neither see nor stop
//! it. A server whose owner is not written is the same, and it becomes indistinguishable from
//! the developer's own. `pkill` in the same command is not about servers, but its basis is the same section, "shell
//! execution and the dev server", so it is placed here.
//!
//! The script names and the owner value are in `[guard]` of `.config/agent-harness.toml` (this file holds no script
//! names). When empty, the dev server rules do not apply. The direct launch of `next dev` and `pkill` in the same
//! command do not depend on the settings.

use super::common::{Guard, LAUNCHERS, OwnerMarker, RUNNERS, Verdict, has_flag, launched};
use crate::msg;

/// Whether it says the server belongs to the AI (`--owner ai` / `--owner=ai`).
fn owner_is_ai(guard: &Guard, seg: &[String]) -> bool {
    let value = guard.cfg("DEV_OWNER_VALUE");
    if !value.truthy() {
        return false;
    }
    let value = value.python_str();
    seg.contains(&format!("--owner={value}")) || seg.windows(2).any(|pair| pair[0] == "--owner" && pair[1] == value)
}

/// Flags of a runner that take the next word as their value (`pnpm --filter web dev`). A flag not on this list makes the
/// next word look like the script, which is a known gap; add the flag here.
pub(super) const VALUE_FLAGS: &[&str] = &[
    "--filter",
    "-F",
    "--prefix",
    "-C",
    "--cwd",
    "--dir",
    "-w",
    "--workspace",
];

/// The index of the first word at or after `from` that is not a flag (a flag in `VALUE_FLAGS` also skips its value).
fn first_word(seg: &[String], from: usize) -> Option<usize> {
    let mut i = from;
    while i < seg.len() {
        let token = seg[i].as_str();
        if token == "--" {
            return None;
        }
        if !token.starts_with('-') {
            return Some(i);
        }
        i += if VALUE_FLAGS.contains(&token) { 2 } else { 1 };
    }
    None
}

/// What a segment does with a listed name, as far as the reading of the command goes.
enum Reading {
    /// The command runs this listed script.
    Listed(String),
    /// The form is understood and no listed name is at the script position.
    Clear,
    /// The form is not understood (`exec`, `dlx`, `workspace`, `npx <word>`, `mise <word>` and the like).
    Unknown,
}

/// Reads one segment. A listed name counts at the script position (`npm run <name>`, `bun <name>`, `mise run <name>`,
/// `node --run <name>`); the words after a file or after a script that is not listed are its arguments. A command after
/// the first `--` that follows the script (a wrapper such as `bun w.ts label -- bun run dev`, or `mise exec --`) is read
/// again as its own command. A form that runs the following words as a command (`exec`, `dlx`, `x`, `npx`, `bunx`), a
/// `workspace` form, and `mise <word>` are `Unknown`.
fn read_segment(seg: &[String], names: &[String]) -> Reading {
    // A wrapper in front of the command (`mise exec -- timeout 60 bun run dev`) is read as at the head of a segment.
    let stripped = launched(seg);
    if stripped != seg {
        return read_segment(&stripped, names);
    }
    let Some(head) = seg.first().map(String::as_str) else {
        return Reading::Clear;
    };
    if !RUNNERS.contains(&head) {
        return Reading::Clear;
    }
    let nested = |from: usize| match seg[from..].iter().position(|token| token == "--") {
        Some(at) => read_segment(&seg[from + at + 1..], names),
        None => Reading::Clear,
    };
    let after = |at: usize| match &seg[at] {
        name if names.contains(name) => Reading::Listed(name.clone()),
        _ => nested(at + 1),
    };
    if head == "node" {
        let at = seg
            .iter()
            .position(|token| token == "--run" || token.starts_with("--run="));
        return match at {
            None => Reading::Clear,
            Some(at) => match seg[at].strip_prefix("--run=") {
                Some(name) if names.iter().any(|listed| listed == name) => Reading::Listed(name.to_string()),
                Some(_) => nested(at + 1),
                None if at + 1 < seg.len() => after(at + 1),
                None => Reading::Clear,
            },
        };
    }
    if matches!(head, "npx" | "bunx") {
        return Reading::Unknown;
    }
    let Some(first) = first_word(seg, 1) else {
        return Reading::Clear;
    };
    let word = seg[first].as_str();
    match (head, word) {
        ("mise", "exec" | "x") => nested(1),
        ("mise", "run" | "r") => first_word(seg, first + 1).map_or(Reading::Clear, after),
        ("mise", _) => Reading::Unknown,
        (_, "run" | "run-script") => first_word(seg, first + 1).map_or(Reading::Clear, after),
        (_, "exec" | "x" | "dlx" | "workspace" | "workspaces") => Reading::Unknown,
        ("bun" | "pnpm" | "yarn", _) => after(first),
        _ => Reading::Clear,
    }
}

/// The listed script that this command runs, or `None`. A form that is not understood falls back to the match of a
/// listed name at any position of the segment, which is the safe side.
fn invoked_script(seg: &[String], names: &[String]) -> Option<String> {
    match read_segment(seg, names) {
        Reading::Listed(name) => Some(name),
        Reading::Clear => None,
        Reading::Unknown => seg.iter().skip(1).find(|token| names.contains(token)).cloned(),
    }
}

pub fn check_dev_owner(guard: &Guard, seg: &[String]) -> Verdict {
    if seg.is_empty() || !RUNNERS.contains(&seg[0].as_str()) {
        return Ok(());
    }
    let scripts = guard.strs("DEV_OWNER_SCRIPTS");
    let script = invoked_script(seg, &scripts).unwrap_or_default();
    let script = script.as_str();
    // --dry-run only prints a list and does not touch the server.
    if script.is_empty() || owner_is_ai(guard, seg) || has_flag(seg, "--dry-run") {
        return Ok(());
    }
    let owner = guard.text("DEV_OWNER_VALUE");
    if guard.strs("DEV_STOP_SCRIPTS").iter().any(|stop| stop == script) {
        return guard.deny(msg!(
            "guard.dev.bare_stop",
            "`--owner {owner}` の無い {script} は禁止（対象の既定は開発者のサーバで、開発者が使っているサーバが停止する{doc}）。\
             サーバの起動にも停止にも `--owner {owner}` を付けて実行する。検出した部分: {segment}",
            script = script,
            doc = guard.doc("dev"),
            owner = owner,
            segment = seg.join(" ")
        ));
    }
    guard.deny(msg!(
        "guard.dev.owner",
        "AI が起動する dev サーバには `--owner {owner}` を付ける（付けないと開発者のサーバとして記録され、区別できなくなる{doc}）。\
         `--owner {owner}` を付けて実行する。{hint}検出した部分: {segment}",
        owner = owner,
        doc = guard.doc("dev"),
        hint = guard.text("DEV_HINT"),
        segment = seg.join(" ")
    ))
}

/// Blocks launching a dev server outside management.
pub fn check_direct_dev_server(guard: &Guard, seg: &[String]) -> Verdict {
    if seg.is_empty() {
        return Ok(());
    }
    let launcher = LAUNCHERS.contains(&seg[0].as_str()) || seg[0].ends_with("next");
    let direct = launcher && seg.windows(2).any(|pair| pair[0].ends_with("next") && pair[1] == "dev");
    let unmanaged_scripts = guard.strs("UNMANAGED_DEV_SCRIPTS");
    let unmanaged = invoked_script(seg, &unmanaged_scripts).is_some();
    if direct || unmanaged {
        return guard.deny(msg!(
            "guard.dev.unmanaged",
            "dev サーバは管理コマンドから起動する（next dev の直接の起動・nohup・バックグラウンド実行・管理外の起動は禁止。npm でも bun でも同じ{doc}）。\
             {hint}管理コマンドが分からないときは、ユーザに聞く。検出した部分: {segment}",
            doc = guard.doc("dev"),
            hint = guard.text("DEV_HINT"),
            segment = seg.join(" ")
        ));
    }
    Ok(())
}

/// Whether this working tree is the owner on the protected side (the marker file name is `[guard] db_owner_marker`).
///
/// The marker is <git-common-dir>/<marker>, and only when the repoRoot inside it points to this working tree is it the
/// owner (the location is independent for each clone). With a setting that does not use a marker (marker is empty),
/// every clone is treated as the owner, which errs toward blocking. It also errs toward owner when the marker cannot be
/// read (safer than noticing after deleting). The marker is read by `worktree::read()` and taken from `Guard::facts`.
pub fn is_db_owner_clone(guard: &Guard) -> bool {
    if guard.text("DB_OWNER_MARKER").is_empty() {
        return true;
    }
    match guard.facts.owner() {
        None | Some(OwnerMarker::GitUnavailable | OwnerMarker::Unreadable) => true,
        Some(OwnerMarker::GitFailed | OwnerMarker::Missing) => false,
        Some(OwnerMarker::Recorded { same_tree }) => same_tree,
    }
}

/// Blocks scripts that would make this clone the owner of the DB.
pub fn check_db_owner_claim(guard: &Guard, seg: &[String]) -> Verdict {
    if seg.is_empty() || !RUNNERS.contains(&seg[0].as_str()) {
        return Ok(());
    }
    let scripts = guard.strs("DB_OWNER_CLAIMING_SCRIPTS");
    let script = invoked_script(seg, &scripts).unwrap_or_default();
    let script = script.as_str();
    if script.is_empty() {
        return Ok(());
    }
    guard.deny(msg!(
        "guard.dev.db_owner_claim",
        "{script} は禁止（実行すると、この clone が DB の持ち主になる。{hint}{doc}）。持ち主を変えるかどうかは、ユーザが決める。\
         検出した部分: {segment}",
        script = script,
        hint = guard.text("DB_OWNER_HINT"),
        doc = guard.doc("db"),
        segment = seg.join(" ")
    ))
}

/// A bare runner is forbidden (`[guard] bare_runners` = the runners whose version that repository pins with mise).
pub fn check_bare_npm(guard: &Guard, seg: &[String]) -> Verdict {
    if seg
        .first()
        .is_some_and(|head| guard.strs("BARE_RUNNERS").contains(head))
    {
        return guard.deny(msg!(
            "guard.dev.bare_runner",
            "mise を通さない `{runner}` は禁止（mise を有効化していない環境では、固定したバージョンのツールが使われない）。\
             `mise exec -- {segment}` を実行する。",
            runner = seg[0],
            segment = seg.join(" ")
        ));
    }
    Ok(())
}

pub fn check_pkill_mixed(guard: &Guard, segs: &[Vec<String>], command: &str) -> Verdict {
    if segs.len() < 2 {
        return Ok(());
    }
    // pgrep does not kill, so it is out of scope.
    if segs.iter().any(|seg| seg.first().is_some_and(|head| head == "pkill")) {
        return guard.deny(msg!(
            "guard.dev.pkill_mixed",
            "pkill を別のコマンドと同じ Bash の呼び出しに入れることは禁止（パターンが呼び出し元のシェルの引数にマッチし、シェル自身が終了する。終了コード 144{doc}）。\
             pkill だけの呼び出しを別にして実行する。検出したコマンド: {command}",
            doc = guard.doc("dev"),
            command = command
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::value::Value;
    use crate::hooks::guard::common::Decision;

    fn seg(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    fn verdict_reason(verdict: Verdict) -> Option<String> {
        match verdict {
            Err(Decision::Deny(reason)) => Some(reason),
            Err(Decision::Ask(_)) => panic!("ask is not expected"),
            Ok(()) => None,
        }
    }

    fn owned() -> Guard {
        Guard::for_test(&[
            ("DEV_OWNER_SCRIPTS", Value::strs(&["dev:start", "dev:stop"])),
            ("DEV_STOP_SCRIPTS", Value::strs(&["dev:stop"])),
            ("DEV_OWNER_VALUE", Value::str("robot")),
            ("DEV_HINT", Value::str("HINTX ")),
        ])
    }

    // The owner of a dev server. Failing: a runner starts or stops a managed script without `--owner <value>`, or with a
    // different value. Passing: the value in either form, `--dry-run`, a program that is not a runner, and a script that
    // is not managed. A bare stop is told apart from a missing owner by the hint, which only the latter carries.
    #[test]
    fn a_managed_dev_script_needs_the_owner_value() {
        let guard = owned();
        for line in [
            "npm run dev:start",
            "npm run dev:start --owner human",
            "npm run dev:start --owner robotic",
            "npm run dev:start --owner",
            "npm run dev:start --owner=human",
            "mise exec -- npm run dev:start",
        ] {
            let reason = verdict_reason(check_dev_owner(&guard, &seg(line)));
            assert!(
                reason.as_deref().is_some_and(|text| text.contains("HINTX")),
                "{line}: {reason:?}"
            );
        }
        for line in [
            "npm run dev:start --owner robot",
            "npm run dev:start --owner=robot",
            "npm run dev:start --dry-run",
            "npm run dev:stop --owner robot",
            "echo dev:start",
            "npm run build",
        ] {
            assert!(check_dev_owner(&guard, &seg(line)).is_ok(), "{line}");
        }
        let stop = verdict_reason(check_dev_owner(&guard, &seg("npm run dev:stop")));
        assert!(stop.as_deref().is_some_and(|text| !text.contains("HINTX")), "{stop:?}");
        assert!(check_dev_owner(&Guard::for_test(&[]), &seg("npm run dev:start")).is_ok());
        // A script that is listed while the owner value is not set cannot be satisfied by any flag.
        let no_value = Guard::for_test(&[("DEV_OWNER_SCRIPTS", Value::strs(&["dev:start"]))]);
        assert!(check_dev_owner(&no_value, &seg("npm run dev:start --owner robot")).is_err());
    }

    // A runner that is not pinned by mise. Failing: a listed runner at the head of a segment. Passing: the same runner behind
    // `mise exec --`, a runner that is not listed, the name in a later position, and an empty setting.
    #[test]
    fn a_listed_bare_runner_is_denied_at_the_head_only() {
        let guard = Guard::for_test(&[("BARE_RUNNERS", Value::strs(&["npm", "bunx"]))]);
        for line in ["npm test", "bunx tsc"] {
            let reason = verdict_reason(check_bare_npm(&guard, &seg(line)));
            assert!(
                reason.as_deref().is_some_and(|text| text.contains(line)),
                "{line}: {reason:?}"
            );
        }
        for line in ["mise exec -- npm test", "npx tsc", "echo npm test", ""] {
            assert!(check_bare_npm(&guard, &seg(line)).is_ok(), "{line}");
        }
        assert!(check_bare_npm(&Guard::for_test(&[]), &seg("npm test")).is_ok());
    }

    // The position of a listed script. Failing: the name at the script position (after `run`, or right after bun / pnpm /
    // yarn), also behind flags, a flag with a value, `mise exec --`, or a wrapper's `--`. Passing: the same word as an
    // argument of another script, of a file, or of a program that is not a runner.
    #[test]
    fn a_listed_name_counts_only_at_the_script_position() {
        let guard = Guard::for_test(&[("UNMANAGED_DEV_SCRIPTS", Value::strs(&["dev"]))]);
        for line in [
            "npm run dev",
            "bun run dev",
            "bun dev",
            "pnpm --filter web dev",
            "mise exec -- bun run --watch dev",
            "bun scripts/w.ts label -- bun run dev",
            "node --run dev",
            "node --run=dev",
            "yarn workspace web dev",
            "npm exec -- npm run dev",
            "npx npm run dev",
            "pnpm exec npm run dev",
            "pnpm dlx dev",
            "yarn exec npm run dev",
            "bunx npm run dev",
            "mise dev",
        ] {
            assert!(check_direct_dev_server(&guard, &seg(line)).is_err(), "{line}");
        }
        for line in [
            "bun tmp/x/cols.ts webkit dev 320 longest",
            "bun scripts/w.ts label -- bash x.sh out/impl-dev.txt dev",
            "node server.js dev",
            "npm test -- dev",
            "bun run build dev",
            "echo dev",
        ] {
            assert!(check_direct_dev_server(&guard, &seg(line)).is_ok(), "{line}");
        }
    }
}
