//! "Next steps" and the launch lines that name a file sync deleted. What sync stages is in `stage`.

use std::env;
use std::path::Path;

use super::list_separator;
use super::plan::Plan;
use super::seeds::Seeds;
use super::stage::stage_command;
use crate::delivery::{self, list::Ledger};
use crate::launch_layout::OWN_REL as LAUNCH_CONFIG;
use crate::msg;

/// The wiring of Codex (a delivered file). When its content is rewritten, Codex asks to trust the hooks again.
pub const CODEX_WIRING: &str = ".agents/hooks.json";

/// A note that git add and commit in the "next steps" are each run as a standalone command.
/// The guard that protects the version pin stops, among the separators where the pin's path appears, any command other than
/// read-only ones or git ones, and redirects whose destination is a variable.
pub fn single_command() -> String {
    msg!(
        "sync.single_command",
        "git add と commit は、それぞれ単独のコマンドで実行する（バージョンの固定のファイル（.config/mise/conf.d/agents-harness.toml）のパスを for・bash -c・xargs に渡したり、宛先が変数のリダイレクトを付けたりすると、固定を守る guard が止める）"
    )
}

/// Whether `ch` can be a part of a name written in a file. A `/` is not counted, so that the path is also found after a
/// directory (after a variable such as `${AGENT_REPO_ROOT}/` or after `./`).
fn is_name_char(ch: char) -> bool {
    ch.is_alphanumeric() || matches!(ch, '_' | '-' | '.')
}

/// Whether the text `rest` that follows a path goes on as the same path. A full stop counts only when a name character follows
/// it (`.bak`); a full stop at the end of a sentence does not.
fn continues_path(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        Some('.') => chars.next().is_some_and(char::is_alphanumeric),
        Some(ch) => is_name_char(ch) || ch == '/',
        None => false,
    }
}

/// Whether `text` names `path` as a whole path (not as a part of a longer path).
fn names_path(text: &str, path: &str) -> bool {
    let mut from = 0;
    while let Some(at) = text[from..].find(path).filter(|_| !path.is_empty()) {
        let start = from + at;
        let end = start + path.len();
        let before = text[..start].chars().next_back();
        if !before.is_some_and(is_name_char) && !continues_path(&text[end..]) {
            return true;
        }
        from = start + text[start..].chars().next().map_or(1, char::len_utf8);
    }
    false
}

/// The delivered path that took the place of `old`: the only delivered file with the same file name. None if there is none or
/// more than one (the destination is not guessed).
fn successor(old: &str, delivered: &[String]) -> Option<String> {
    let name = old.rsplit('/').next().unwrap_or(old);
    let mut same = delivered
        .iter()
        .filter(|rel| rel.as_str() != old && rel.rsplit('/').next() == Some(name));
    let first = same.next()?;
    same.next().is_none().then(|| first.clone())
}

/// Of the files that sync deleted (`deleted`), those that `text` (the content of the launch file) names, each with the delivered
/// path that took its place when it is known. `delivered` is the list of the paths delivered now.
fn stale_in(text: &str, deleted: &[String], delivered: &[String]) -> Vec<String> {
    deleted
        .iter()
        .filter(|old| names_path(text, old))
        .map(|old| match successor(old, delivered) {
            Some(new) => msg!(
                "sync.launch_moved",
                "{old}（新しい配布先は {new}）",
                old = old,
                new = new
            ),
            None => old.clone(),
        })
        .collect()
}

/// The files in `deleted` that the launch file `.config/tmuxp.yaml` still names (→
/// docs/decisions/sync.md#sync-が消したファイルを-tmuxpyaml-の起動の行が名指すときは次にすることに直す旨を出す), in the form of `stale_in`.
/// Empty if the file is absent or cannot be read. `delivered` is the list of the paths delivered now.
pub fn stale_launch_in(root: &Path, deleted: &[String], delivered: &[String]) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join(LAUNCH_CONFIG)) else {
        return Vec::new();
    };
    stale_in(&text, deleted, delivered)
}

/// The files that this sync deleted and that the launch file still names (`stale_launch_in` for the plan of a sync run by hand).
pub fn stale_launch_paths(root: &Path, ledger: &Ledger, plan: &Plan) -> Vec<String> {
    let delivered: Vec<String> = delivery::list::delivered_files(ledger)
        .into_iter()
        .map(|(dest, _)| dest)
        .collect();
    stale_launch_in(root, &plan.delete, &delivered)
}

/// What to do about launch lines that name a deleted file (the end of both sentences that report them).
fn fix_launch_lines() -> String {
    msg!(
        "sync.fix_launch",
        "起動の行を新しいパスに直してから harness start を実行する（直すまでは、起動の行が読むファイルが無いので、harness start は失敗する。自分の配置が要らなければ、このファイルを削除すると、ハーネスの配置が使われる）"
    )
}

/// The text of the item for the paths that `stale_launch_in` returned, to put at the end of a notice of the automatic
/// upgrade (starts with a full stop of the sentence before it).
pub fn stale_launch_note(stale: &[String]) -> String {
    msg!(
        "sync.auto.stale_launch",
        "。{config} の起動の行が、バージョンアップで削除されたファイルを指定している: {paths}。{fix}",
        config = LAUNCH_CONFIG,
        paths = stale.join(&list_separator()),
        fix = fix_launch_lines()
    )
}

/// Prints the items of "next steps" with their numbers: each item is a heading and the lines indented under it (`init` and
/// `template apply`).
pub fn print_numbered(steps: &[Vec<String>]) {
    for (number, step) in steps.iter().enumerate() {
        let (head, lines) = step.split_first().expect("an item has a heading");
        println!("  {}. {head}", number + 1);
        for line in lines {
            println!("     {line}");
        }
    }
}

/// "Next steps". What sync staged (or, when its `git add` failed, the `git add` line to run), and what to do before commit.
///
/// `staged` is what `stage_in_index()` returned for `paths`: when it succeeded, the first item says how many files are staged;
/// when it failed, the item gives the reason and the `git add` line for the user to run.
///
/// `seeds` (`seeds::of()`) adds, before the commit, what to do about seeds that are behind the distributed version.
///
/// `codex_hooks` adds re-trusting the hooks when the content of the Codex wiring (`CODEX_WIRING`) was rewritten. Codex keeps
/// a trust hash per hook command in the user's settings and asks for a review at startup when the content changes.
///
/// `stale_launch` (`stale_launch_paths()`) adds fixing the launch lines of `.config/tmuxp.yaml` that name a file sync deleted.
pub fn print_next_steps(
    root: &Path,
    paths: &[String],
    staged: &Result<usize, String>,
    seeds: &Seeds,
    codex_hooks: bool,
    stale_launch: &[String],
) {
    let here = env::current_dir().and_then(|dir| dir.canonicalize()).ok();
    let place = if here.as_deref() == Some(root) {
        String::new()
    } else {
        msg!("sync.run_in", "（{root} で実行する）", root = root.display())
    };
    println!("{}", msg!("sync.next_head", "次にすること{place}:", place = place));
    let mut steps = vec![staged_step(paths, staged)];
    steps.extend(seeds.step());
    steps.push(vec![
        msg!("sync.next_commit", "git diff --cached で中身を確認してから commit する"),
        single_command(),
    ]);
    if codex_hooks {
        steps.push(vec![msg!(
            "sync.next_codex",
            "次に codex を起動したら、フックの review で信頼し直す（{codex_wiring} の中身が変わると、Codex の信頼の hash が合わず、review を求められる。信頼しないと Codex では guard が動かない）",
            codex_wiring = CODEX_WIRING
        )]);
    }
    if !stale_launch.is_empty() {
        steps.push(vec![msg!(
            "sync.next_launch",
            "{config} の起動の行が、sync が削除したファイルを指定している: {paths}。{fix}",
            config = LAUNCH_CONFIG,
            paths = stale_launch.join(&list_separator()),
            fix = fix_launch_lines()
        )]);
    }
    print_numbered(&steps);
}

/// The first item of "next steps": what sync staged, or the reason it could not and the line to run.
fn staged_step(paths: &[String], staged: &Result<usize, String>) -> Vec<String> {
    match staged {
        Ok(count) => vec![msg!(
            "sync.staged",
            "配布・書き換え・削除したファイルを、sync が git add でステージした（{count} 個のファイル。commit はしていない。文書のチェックと点検の C21 は、追跡しているファイルだけを実在と数える）",
            count = count
        )],
        Err(why) => {
            let mut step = vec![msg!(
                "sync.stage_failed",
                "sync の git add が失敗した（{why}）。一部のパスはステージされていることがある。失敗の原因（.git/index.lock など）を取り除いてから、次の行を実行してステージする（文書のチェックと点検の C21 は、追跡しているファイルだけを実在と数える）",
                why = why
            )];
            step.extend(stage_command(paths).split('\n').map(str::to_string));
            step
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OLD: &str = ".agents/prompts/worker.md";
    const NEW: &str = ".agents/harness/prompts/worker.md";

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(ToString::to_string).collect()
    }

    /// Decision table of `stale_in`: each row is (the content of the launch file, expected). The failing examples (the launch
    /// file names a deleted file) and the passing examples (it names the new place, a longer path, or nothing) are in pairs
    /// (→ src/agents_harness/docs/checks.md#テーブルテストは失敗する例と通る例を持つ).
    #[test]
    fn stale_in_names_only_deleted_paths_written_as_a_whole() {
        let deleted = strings(&[OLD]);
        let delivered = strings(&[NEW]);
        let rows: [(&str, &str, bool); 11] = [
            (
                "old place in a launch line",
                "- shell_command: claude --append-system-prompt \"$(cat .agents/prompts/worker.md)\"\n",
                true,
            ),
            (
                "new place in a launch line",
                "- shell_command: claude --append-system-prompt \"$(cat .agents/harness/prompts/worker.md)\"\n",
                false,
            ),
            (
                "old place in a comment",
                "#   codex ... $(cat .agents/prompts/worker.md)\n",
                true,
            ),
            (
                "old place at the end of a sentence",
                "# see .agents/prompts/worker.md.\n",
                true,
            ),
            (
                "old place at the end of the file without a newline",
                "cat .agents/prompts/worker.md",
                true,
            ),
            (
                "old place after a variable and a slash",
                "cat ${AGENT_REPO_ROOT}/.agents/prompts/worker.md\n",
                true,
            ),
            (
                "old place after a dot and a slash",
                "cat ./.agents/prompts/worker.md\n",
                true,
            ),
            (
                "a longer name ends with the old place",
                "cat my.agents/prompts/worker.md\n",
                false,
            ),
            (
                "a longer path starts with the old place",
                "cat .agents/prompts/worker.md.bak\n",
                false,
            ),
            ("the other role only", "cat .agents/prompts/organizer.md\n", false),
            ("no mention", "session_name: x\n", false),
        ];
        for (label, text, stale) in rows {
            let got = stale_in(text, &deleted, &delivered);
            assert_eq!(!got.is_empty(), stale, "{label}: {got:?}");
        }
    }

    #[test]
    fn stale_in_adds_the_successor_only_when_it_is_certain() {
        let text = "cat .agents/prompts/worker.md\n";
        let deleted = strings(&[OLD]);
        let one = stale_in(text, &deleted, &strings(&[NEW, ".agents/harness/prompts/organizer.md"]));
        assert_eq!(one.len(), 1);
        assert!(one[0].starts_with(OLD) && one[0].contains(NEW), "{one:?}");
        let none = stale_in(text, &deleted, &strings(&[".agents/harness/prompts/organizer.md"]));
        assert_eq!(none, vec![OLD.to_string()]);
        let two = stale_in(text, &deleted, &strings(&[NEW, "elsewhere/worker.md"]));
        assert_eq!(two, vec![OLD.to_string()]);
    }
}
