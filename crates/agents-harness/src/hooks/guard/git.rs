//! Decisions that block git accidents.
//!
//! Seven things are stopped: staging everything at once, a commit without a pathspec, a commit that skips the hooks
//! (`--no-verify`), discarding paths that must not be thrown away, a commit with a temporary index, a compound of `cd` and
//! `git merge / push`, and (asked, not denied) a push that deletes a remote branch or mirrors. The
//! reasons and dates are in the description of each function. All but the
//! discard decision are the same rule in every repository, and only the discard decision holds paths (the targets and the owner marker
//! are in `[guard]` of `.config/agent-harness.toml`; it does not apply when empty).
//!
//! The decisions here do no I/O. What they need from the working tree (whether a merge or rebase is in progress, and
//! whether this clone owns the protected data) is read before they run by `worktree::read()` and taken from
//! `Guard::facts` (→
//! docs/decisions/guard.md#guard-の判定は-io-を持たず作業ツリーの事実を判定の前に-1-か所で読む). `wants_sequence` and
//! `wants_owner` are the conditions under which a decision looks at a fact, and the reader reads a fact only under the
//! same condition.

use super::common::{Guard, Sequence, Verdict, is_help, program};
use super::dev_server::is_db_owner_clone;
use crate::msg;

/// The options of git that take the next word as their value. It is the only list in guard; every reading of the
/// options before the subcommand goes through `read_prefix`.
const VALUE_OPTIONS: &[&str] = &["-C", "-c", "--git-dir", "--work-tree"];

/// What comes before the subcommand of `git [options ...] <sub> <args...>`: where the subcommand is, and the <dir> of
/// the first `-C <dir>`.
struct Prefix {
    /// The index of the subcommand in the segment. It is the length of the segment or more when there is none.
    sub_at: usize,
    dir: Option<String>,
}

/// Scans the options before the subcommand, advancing two words for an option that takes a value and one for the
/// others. The reading is shared by `git_subcommand`, `git_c_dir`, and `git_sub_name`, so they always take the same word as
/// the subcommand. It does not look at the head of the segment; the callers do.
fn read_prefix(seg: &[String]) -> Prefix {
    let mut i = 1;
    let mut dir = None;
    while i < seg.len() && seg[i].starts_with('-') {
        if seg[i] == "-C" && dir.is_none() {
            dir = seg.get(i + 1).cloned();
        }
        i += if VALUE_OPTIONS.contains(&seg[i].as_str()) { 2 } else { 1 };
    }
    Prefix { sub_at: i, dir }
}

/// Extracts (subcommand, arguments) from `git [-C dir ...] <sub> <args...>`.
pub fn git_subcommand(seg: &[String]) -> (String, Vec<String>) {
    if seg.first().is_none_or(|head| head != "git") {
        return (String::new(), Vec::new());
    }
    let at = read_prefix(seg).sub_at;
    if at >= seg.len() {
        return (String::new(), Vec::new());
    }
    (seg[at].clone(), seg[at + 1..].to_vec())
}

/// The subcommand of a segment whose head is already known to be `git`, or an empty string when there is none.
pub(super) fn git_sub_name(seg: &[String]) -> &str {
    seg.get(read_prefix(seg).sub_at).map_or("", String::as_str)
}

pub fn check_git_add_all(guard: &Guard, seg: &[String]) -> Verdict {
    let (sub, args) = git_subcommand(seg);
    if sub != "add" {
        return Ok(());
    }
    for arg in &args {
        let wildcard = [".", "-A", "--all", "--no-ignore-removal"].contains(&arg.as_str())
            || (arg.starts_with('-') && !arg.starts_with("--") && arg.contains('A'));
        if wildcard {
            return guard.deny(msg!(
                "guard.git.add_all",
                "git で全部まとめてステージすることは禁止（無関係なファイルが混ざる{doc}）。検出した引数: {arg} 。\
                 触ったパスを指定して `git add <path> <path>` を実行する。",
                doc = guard.doc("git"),
                arg = arg
            ));
        }
    }
    Ok(())
}

/// The <dir> of `git -C <dir> <sub>`. Only what comes before the subcommand is looked at.
///
/// Looking further would misread `git commit -C <commit>` (reuse of a message) as a working directory. It uses the same
/// scan as `git_subcommand` (`read_prefix`), skipping options that take values while searching.
pub(super) fn git_c_dir(seg: &[String]) -> Option<String> {
    read_prefix(seg).dir
}

/// The pathspec of `git commit ... -- <paths>`. `--` is required.
///
/// git also accepts `git commit <path>` (without `--`), but it cannot be distinguished from the msg of
/// `git commit -m msg`. If the writer's intent stays ambiguous, it can also err toward letting the form that should be
/// blocked pass, so an explicit form is required.
fn commit_pathspec(args: &[String]) -> Vec<String> {
    match args.iter().position(|arg| arg == "--") {
        Some(at) => args[at + 1..].iter().filter(|arg| !arg.is_empty()).cloned().collect(),
        None => Vec::new(),
    }
}

/// `-a` / `--all` (including combined short forms such as `-am`). It takes all tracked changes.
fn commits_everything(args: &[String]) -> bool {
    args.iter().any(|token| {
        token == "--all" || (token.starts_with('-') && !token.starts_with("--") && token[1..].contains('a'))
    })
}

/// The options of `git commit` that take a value, as a whole word (`-m msg`) or at the end of a bundled short flag
/// (`-nm msg`; `-mn` is the message `n`). `-S` and `-u` take an optional value that must be attached, so what follows them in
/// the same word is theirs too.
const COMMIT_VALUE_FLAGS: &str = "mFCctSu";

/// The long options of `git commit` that take the next word as their value.
const COMMIT_VALUE_LONG: &[&str] = &[
    "--message",
    "--file",
    "--reuse-message",
    "--reedit-message",
    "--fixup",
    "--squash",
    "--template",
    "--author",
    "--date",
    "--cleanup",
    "--pathspec-from-file",
];

/// Whether `git commit <args>` skips the checks before the commit: `--no-verify` or `-n`, also in a bundled short flag
/// (`-nm msg`). The reading stops at `--` (what follows is a pathspec) and skips the value of an option that takes one, so
/// the words of a message (`-m 'x --no-verify'`) are not read as flags. The only reading of "does this commit skip the hooks".
fn commit_skips_hooks(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if arg == "--" {
            return false;
        }
        if arg == "--no-verify" {
            return true;
        }
        if COMMIT_VALUE_LONG.contains(&arg) {
            i += 1;
            continue;
        }
        if arg.starts_with('-') && !arg.starts_with("--") {
            for flag in arg[1..].chars() {
                if flag == 'n' {
                    return true;
                }
                if COMMIT_VALUE_FLAGS.contains(flag) {
                    // The value is the rest of the word, or the next word when nothing follows.
                    if arg.ends_with(flag) && !"Su".contains(flag) {
                        i += 1;
                    }
                    break;
                }
            }
        }
    }
    false
}

/// Whether a merge / rebase / cherry-pick / revert is in progress. When it cannot be determined, it is regarded as in
/// progress (the pass-through side).
///
/// The index in the middle of such an operation is normally not "what I staged", and git itself refuses a partial
/// commit (`fatal: cannot do a partial commit during a merge`). Requiring a pathspec would make the resolving commit
/// impossible, so this case is excluded entirely. The fact is read by `worktree::read()` (the clone is that of
/// `git -C <dir>` when given, and otherwise that of the cwd of the call).
fn mid_sequence(guard: &Guard, seg: &[String]) -> bool {
    guard.facts.sequence(git_c_dir(seg).as_deref()) != Sequence::Idle
}

/// Whether `check_git_commit` looks at the in-progress fact for this segment: the rule is on, there is no override, and
/// the commit is of the form that would be denied for lack of a pathspec. `worktree::read()` reads the fact only then.
pub(super) fn wants_sequence(guard: &Guard, seg: &[String], override_ok: bool) -> bool {
    if override_ok || !guard.git_on("REQUIRE_COMMIT_PATHSPEC") {
        return false;
    }
    let (sub, args) = git_subcommand(seg);
    sub == "commit" && !is_help(seg) && !commits_everything(&args) && commit_pathspec(&args).is_empty()
}

/// Whether `check_git_discard_db` looks at the owner fact for this segment: protected paths and an owner marker are
/// set, and the command is one that discards paths.
pub(super) fn wants_owner(guard: &Guard, seg: &[String]) -> bool {
    if guard.texts("DB_PATHS").is_empty() || guard.text("DB_OWNER_MARKER").is_empty() {
        return false;
    }
    let (sub, _) = git_subcommand(seg);
    sub == "checkout" || sub == "restore"
}

/// Makes the scope of the commit be written on the command line.
///
/// Two cases of the same kind of entanglement happened on 2026-08-19. In both, the paths were listed with
/// `git add <path>`, and then a bare `git commit` took the whole index. A commit with a pathspec commits only the
/// pathspec part of the working tree, not the index, so nothing gets mixed in whatever other sessions have staged.
pub fn check_git_commit(guard: &Guard, seg: &[String]) -> Verdict {
    let (sub, args) = git_subcommand(seg);
    if sub != "commit" || is_help(seg) {
        return Ok(());
    }
    let pathspec_rules = guard.git_on("REQUIRE_COMMIT_PATHSPEC");
    if pathspec_rules && commits_everything(&args) {
        return guard.deny(msg!(
            "guard.git.commit_all",
            "git commit -a は禁止（追跡しているファイルの変更がすべて入るので、同じワーキングツリーの別のセッションの変更も commit に入る）。\
             触ったパスを指定して `git commit -m <message> -- <path> <path>` を実行する{doc}。",
            doc = guard.doc("git")
        ));
    }
    // The checks before a commit are what the harness relies on for every commit, so skipping them is denied; like a commit without a pathspec, the override lifts it (a person may allow one). It has its own switch (`[git] forbid_no_verify`).
    if guard.git_on("FORBID_NO_VERIFY") && commit_skips_hooks(&args) {
        return guard.deny(msg!(
            "guard.git.commit_no_verify",
            "git commit --no-verify（短い形は -n）は禁止（commit 前のチェックが実行されず、失敗する変更が履歴に入る）。\
             チェックが失敗した原因を直して、`git commit -m <message> -- <path> <path>` を実行する{doc}。\
             原因を直せないときは、ユーザか Organizer が判断する。",
            doc = guard.doc("git")
        ));
    }
    if !pathspec_rules {
        return Ok(());
    }
    if !commit_pathspec(&args).is_empty() || mid_sequence(guard, seg) {
        return Ok(());
    }
    guard.deny(msg!(
        "guard.git.commit_pathspec",
        "pathspec の無い git commit は禁止（index 全体が入るので、別のセッションがステージしたファイルも commit に入る）。\
         この commit に入れるパスを指定して、`git commit -m <message> -- <path> <path>` を実行する{doc}。\
         `-F <file>` や `-m` はそのまま使い、末尾に `-- <paths>` を足す。新しいファイルは、先に `git add <path>` を実行する。",
        doc = guard.doc("git")
    ))
}

/// Blocks discarding the paths that must not be thrown away (`[guard] db_paths`). Does nothing if the setting is empty.
///
/// The data in a clone that is not the owner is only a copy of the owner's, so it may be discarded (user decision,
/// 2026-08-20). Only the owner clone holds the real data. This is the only axis, and "is it the working tree of main"
/// is not looked at. Only a rollback of the whole repository (`.`) is blocked in every clone.
pub fn check_git_discard_db(guard: &Guard, seg: &[String]) -> Verdict {
    let paths = guard.strs("DB_PATHS");
    let prefixes: Vec<String> = guard.texts("DB_PATHS").iter().map(|path| format!("{path}/")).collect();
    if prefixes.is_empty() {
        return Ok(());
    }
    let (sub, args) = git_subcommand(seg);
    if sub != "checkout" && sub != "restore" {
        return Ok(());
    }
    let owner = is_db_owner_clone(guard);
    for arg in &args {
        if arg == "--" || (!owner && arg != ".") {
            continue;
        }
        if paths.contains(arg) || arg == "." || prefixes.iter().any(|prefix| arg.starts_with(prefix.as_str())) {
            let target = if arg == "." {
                msg!("guard.git.whole_repository", "リポジトリ全体")
            } else {
                arg.clone()
            };
            return guard.deny(msg!(
                "guard.git.discard",
                "git でこのパスの変更を捨てることは禁止（捨てた変更は git から戻せない）。検出した対象: {target} 。\
                 バイナリのファイルは、git diff --stat の出力では内容の変更があるかを判断できない。変更を戻す必要があるときは、ユーザに伝え、ユーザが自分で実行する{doc}。",
                target = target,
                doc = guard.doc("db")
            ));
        }
    }
    Ok(())
}

/// Blocks a commit with a temporary index.
///
/// It looks like a workaround that does not dirty the shared index, but it leaves the shared index behind at an old
/// HEAD. From the next session on, the other side's new files look "staged as deleted", and a bare git commit really
/// deletes them.
pub fn check_git_index_file(guard: &Guard, raw_segs: &[Vec<String>]) -> Verdict {
    for seg in raw_segs {
        let stripped = program(seg);
        let assignments = &seg[..seg.len() - stripped.len()];
        let runs_git = stripped.first().is_some_and(|head| head == "git");
        if runs_git && assignments.iter().any(|token| token.starts_with("GIT_INDEX_FILE=")) {
            return guard.deny(msg!(
                "guard.git.temp_index",
                "GIT_INDEX_FILE で一時 index を指定した git の実行は禁止（共有の index が古い HEAD のまま残り、別のセッションのファイルが削除として commit されうる{doc}）。\
                 GIT_INDEX_FILE を外し、commit するときは `git commit -m <message> -- <path> <path>` を実行する。",
                doc = guard.doc("git")
            ));
        }
    }
    Ok(())
}

/// Blocks a compound command of the form `cd <another tree> && ... && git merge`.
pub fn check_cd_git_compound(guard: &Guard, segs: &[Vec<String>]) -> Verdict {
    if segs.len() < 2 || !segs.iter().any(|seg| seg[0] == "cd") {
        return Ok(());
    }
    for seg in segs {
        let (sub, _) = git_subcommand(seg);
        if sub == "merge" || sub == "push" {
            return guard.deny(msg!(
                "guard.git.cd_compound",
                "cd と git {sub} をつないだコマンドは禁止（別のワーキングツリーで {sub} が実行されうる）{doc}。\
                 自分のワーキングツリーでは、`cd` を付けずに `git {sub}` を単独の呼び出しで実行する。\
                 別の clone を操作するときは、`git -C <絶対パス> {sub}` を実行する。",
                sub = sub,
                doc = guard.doc("git")
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::value::Value;
    use crate::hooks::guard::common::OwnerMarker;

    fn seg(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    fn guard_with(sequence: Option<Sequence>, owner: Option<OwnerMarker>) -> Guard {
        let mut guard = Guard::for_test(&[
            ("DB_PATHS", Value::strs(&["db"])),
            ("DB_OWNER_MARKER", Value::str("db-owner.json")),
        ]);
        if let Some(state) = sequence {
            guard.facts.set_sequence(None, state);
        }
        if let Some(marker) = owner {
            guard.facts.set_owner(marker);
        }
        guard
    }

    fn denied(verdict: Verdict) -> bool {
        verdict.is_err()
    }

    #[test]
    fn commit_without_pathspec_is_denied_unless_a_sequence_is_in_progress() {
        let commit = seg("git commit -m x");
        // Failing and passing pair: an idle clone requires the pathspec; the unknown and in-progress shapes pass through.
        assert!(denied(check_git_commit(
            &guard_with(Some(Sequence::Idle), None),
            &commit
        )));
        assert!(!denied(check_git_commit(
            &guard_with(Some(Sequence::Mid), None),
            &commit
        )));
        assert!(!denied(check_git_commit(
            &guard_with(Some(Sequence::Unknown), None),
            &commit
        )));
        assert!(!denied(check_git_commit(&guard_with(None, None), &commit)));
        // The pathspec form never looks at the fact.
        let spec = seg("git commit -m x -- a.md");
        assert!(!denied(check_git_commit(
            &guard_with(Some(Sequence::Idle), None),
            &spec
        )));
    }

    #[test]
    fn the_sequence_fact_is_looked_up_by_the_dash_c_directory() {
        let mut guard = Guard::for_test(&[]);
        guard.facts.set_sequence(Some("/other".to_string()), Sequence::Idle);
        guard.facts.set_sequence(None, Sequence::Mid);
        assert!(denied(check_git_commit(&guard, &seg("git -C /other commit -m x"))));
        assert!(!denied(check_git_commit(&guard, &seg("git commit -m x"))));
    }

    #[test]
    fn the_prefix_readers_skip_the_value_of_each_option_that_takes_one() {
        // Failing and passing pair per option: the value is skipped (the subcommand follows it), and the same word
        // after the subcommand is an argument of the subcommand. `git commit -C <commit>` reuses a message and is not a
        // working directory.
        for option in ["-C", "-c", "--git-dir", "--work-tree"] {
            let prefixed = seg(&format!("git {option} add log --all"));
            assert_eq!(
                git_subcommand(&prefixed),
                ("log".to_string(), vec!["--all".to_string()])
            );
            let after = seg(&format!("git log {option} add"));
            assert_eq!(
                git_subcommand(&after),
                ("log".to_string(), vec![option.to_string(), "add".to_string()])
            );
        }
        assert_eq!(git_c_dir(&seg("git -C /x commit")), Some("/x".to_string()));
        assert_eq!(git_c_dir(&seg("git -c a=b -C /x commit")), Some("/x".to_string()));
        assert_eq!(
            git_c_dir(&seg("git --git-dir /g --work-tree /w -C /x commit")),
            Some("/x".to_string())
        );
        assert_eq!(git_c_dir(&seg("git --no-pager -C /x commit")), Some("/x".to_string()));
        assert_eq!(git_c_dir(&seg("git commit -C HEAD")), None);
        assert_eq!(git_c_dir(&seg("git -c a=b commit -C HEAD")), None);
        assert_eq!(git_c_dir(&seg("git --git-dir /g commit -C /x")), None);
        // A value that looks like `-C` belongs to the option before it.
        assert_eq!(git_c_dir(&seg("git -c -C commit")), None);
        // `-C` with no value after it, and no subcommand at all.
        assert_eq!(git_c_dir(&seg("git -C")), None);
        assert_eq!(git_subcommand(&seg("git -C")), (String::new(), Vec::new()));
        assert_eq!(git_subcommand(&seg("git --no-pager")), (String::new(), Vec::new()));
        assert_eq!(git_subcommand(&seg("git")), (String::new(), Vec::new()));
        assert_eq!(git_subcommand(&seg("echo -C x")), (String::new(), Vec::new()));
    }

    #[test]
    fn wants_sequence_matches_the_commits_that_look_at_the_fact() {
        let guard = Guard::for_test(&[]);
        assert!(wants_sequence(&guard, &seg("git commit -m x"), false));
        assert!(!wants_sequence(&guard, &seg("git commit -m x"), true));
        assert!(!wants_sequence(&guard, &seg("git commit -m x -- a.md"), false));
        assert!(!wants_sequence(&guard, &seg("git commit -am x"), false));
        assert!(!wants_sequence(&guard, &seg("git commit --help"), false));
        assert!(!wants_sequence(&guard, &seg("git status"), false));
    }

    #[test]
    fn discard_of_protected_paths_depends_on_the_owner_fact() {
        let discard = seg("git checkout -- db/app.sqlite3");
        for (marker, expected) in [
            (None, true),
            (Some(OwnerMarker::GitUnavailable), true),
            (Some(OwnerMarker::Unreadable), true),
            (Some(OwnerMarker::Recorded { same_tree: true }), true),
            (Some(OwnerMarker::GitFailed), false),
            (Some(OwnerMarker::Missing), false),
            (Some(OwnerMarker::Recorded { same_tree: false }), false),
        ] {
            assert_eq!(
                denied(check_git_discard_db(&guard_with(None, marker), &discard)),
                expected,
                "{marker:?}"
            );
        }
        // The whole repository is blocked in every clone.
        let whole = seg("git restore .");
        assert!(denied(check_git_discard_db(
            &guard_with(None, Some(OwnerMarker::Missing)),
            &whole
        )));
    }

    #[test]
    fn wants_owner_matches_the_discards_that_look_at_the_fact() {
        let guard = guard_with(None, None);
        assert!(wants_owner(&guard, &seg("git checkout -- db/x")));
        assert!(wants_owner(&guard, &seg("git restore db")));
        assert!(!wants_owner(&guard, &seg("git status")));
        assert!(!wants_owner(&Guard::for_test(&[]), &seg("git restore db")));
        assert!(!wants_owner(
            &Guard::for_test(&[("DB_PATHS", Value::strs(&["db"]))]),
            &seg("git restore db")
        ));
    }

    // `--no-verify` of a commit is denied in every written form (`-n` too, alone or bundled), and only for `git commit`.
    // Failing: each form. Passing: a commit without it, the words inside a message or after `--`, the value of an option that
    // takes one, `-n` of other subcommands (a dry run for `git push`), and `--no-verify` of a push (another rule, not this one).
    #[test]
    fn a_commit_that_skips_the_hooks_is_denied_in_every_form() {
        let guard = guard_with(None, None);
        for line in [
            "git commit --no-verify -m x -- a.md",
            "git commit -m x --no-verify -- a.md",
            "git commit -n -m x -- a.md",
            "git commit -nm x -- a.md",
            "git commit -sn -m x -- a.md",
            "git commit -m x -n -- a.md",
            "git -C /tmp/x commit --no-verify -m x -- a.md",
            "git commit --no-verify -F - -- a.md",
            "git commit -m x --no-verify",
        ] {
            assert!(denied(check_git_commit(&guard, &seg(line))), "{line}");
        }
        for line in [
            "git commit -m x -- a.md",
            "git commit -m 'x --no-verify' -- a.md",
            "git commit -m '-n' -- a.md",
            "git commit -m -n -- a.md",
            "git commit -mn -- a.md",
            "git commit -F -n -- a.md",
            "git commit -m x -- --no-verify",
            "git commit -m x -- -n",
            "git commit --amend -m x -- a.md",
            "git commit --help --no-verify",
            "git push -n",
            "git push --no-verify",
            "git branch -n x",
            "git merge --no-verify",
            "echo git commit --no-verify",
        ] {
            assert!(!denied(check_git_commit(&guard, &seg(line))), "{line}");
        }
    }
}
