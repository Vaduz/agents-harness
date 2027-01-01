//! Decisions about `git push`: a push to the default branch from a Worker's clone or a cloud session, a force push, and a push that
//! deletes a remote branch or mirrors.
//!
//! The command line is read through `git_subcommand` (which `peel` feeds), so a push written behind `mise exec --`, a path or
//! `env -i` is judged as the bare form is.

use super::common::{Guard, Verdict, is_help};
use super::git::{git_c_dir, git_subcommand};
use crate::msg;

/// Whether `check_push_to_default` looks at the push fact for this segment: a `git push` with no override. `worktree::read()` reads the fact only then.
pub(super) fn wants_push(seg: &[String], override_ok: bool) -> bool {
    !override_ok && git_subcommand(seg).0 == "push" && !is_help(seg)
}

/// The options of `git push` that take the next word as their value.
const PUSH_VALUE_OPTIONS: &[&str] = &["--repo", "--receive-pack", "--exec", "-o", "--push-option"];

/// Whether `git push <args>` from a clone on `current` sends something to the branch `default`. The arguments are `[options] [<remote> [<refspec>...]]`; a refspec names where it goes after its colon (`<src>:<dst>`, a
/// leading `+` is only the force mark), a bare name goes to that name, and `HEAD` goes to the branch HEAD is on. With no refspec the push goes to the branch HEAD is on. `--all` and `--mirror` reach every branch, and a tag
/// (`--tags`, `refs/tags/...`, `tag <name>`) is not a branch. A detached HEAD (`current` is None) with no refspec reaches nothing that can be named.
pub(super) fn pushes_to_default(args: &[String], current: Option<&str>, default: &str) -> bool {
    let mut positional: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        if arg == "--all" || arg == "--mirror" {
            return true;
        }
        if arg.starts_with('-') {
            i += if PUSH_VALUE_OPTIONS.contains(&arg) { 2 } else { 1 };
            continue;
        }
        positional.push(arg);
        i += 1;
    }
    // The first word is the remote; what follows are refspecs (`tag <name>` is a tag, not a branch).
    let refspecs: Vec<&str> = positional.iter().skip(1).copied().collect();
    if refspecs.is_empty() {
        // `--tags` with no refspec sends tags only.
        return !args.iter().any(|arg| arg == "--tags") && current == Some(default);
    }
    let mut at = 0;
    while at < refspecs.len() {
        let spec = refspecs[at].trim_start_matches('+');
        if spec == "tag" {
            at += 2;
            continue;
        }
        at += 1;
        let dst = match spec.split_once(':') {
            Some((_, dst)) => dst,
            None if spec == "HEAD" => current.unwrap_or(""),
            None => spec,
        };
        let dst = if dst == "HEAD" { current.unwrap_or("") } else { dst };
        if dst.strip_prefix("refs/heads/").unwrap_or(dst) == default {
            return true;
        }
    }
    false
}

/// Blocks a push to the default branch in the PR flow (`[tasks] flow = "pr"`) from a Worker's clone or from a cloud session: in that flow the work reaches the default branch through a pull request that is reviewed and merged. The facts are read by
/// `worktree::read()` (the same reading of "a Worker's clone" as `harness tasks`, from the settings the clone has committed). A cloud session has its own text, because `gh pr create` fails there. It is lifted by the override, as a commit without a pathspec is: a push the person allows is a legitimate one.
pub fn check_push_to_default(guard: &Guard, seg: &[String]) -> Verdict {
    let (sub, args) = git_subcommand(seg);
    if sub != "push" || is_help(seg) {
        return Ok(());
    }
    let Some(fact) = guard.facts.push(git_c_dir(seg).as_deref()).filter(|fact| fact.guarded) else {
        return Ok(());
    };
    let Some(default) = fact.default_branch.as_deref() else {
        return Ok(());
    };
    if !pushes_to_default(&args, fact.branch.as_deref(), default) {
        return Ok(());
    }
    if fact.cloud {
        return guard.deny(msg!(
            "guard.git.push_default_cloud",
            "このクラウドのセッション（環境変数 CLAUDE_CODE_REMOTE=true）では、流れが PR の形（設定 [tasks] flow = \"pr\"）のリポジトリの既定のブランチへの push は禁止（作業は branch と PR を経て、レビューする人が merge する）。\
             既定のブランチに居るときは、先に `git switch -c <branch>` を実行する。\
             `git push -u origin <branch>` で branch を push し、`gh api repos/{{owner}}/{{repo}}/pulls -f title='<title>' -f head=<branch> -f base=<既定のブランチ> -F body=@<ファイル>` で PR を出す（クラウドのセッションでは GraphQL を使えないので、`gh pr create` は失敗する）{doc}。\
             作業の流れを変えるかどうかは、ユーザが決める。",
            doc = guard.doc("git")
        ));
    }
    guard.deny(msg!(
        "guard.git.push_default",
        "この clone は PR の形（設定 [tasks] flow = \"pr\"）の Worker の clone なので、既定のブランチへの push は禁止（作業は branch と PR を経て、Organizer が merge する）。\
         既定のブランチに居るときは、先に `git switch -c <branch>` を実行する。\
         `git push -u origin <branch>` で branch を push し、`gh pr create` で PR を出す{doc}。\
         作業の流れを変えるかどうかは、ユーザが決める。",
        doc = guard.doc("git")
    ))
}

/// Asks before a force push, in any written form: a flag (`--force`, `--force-with-lease[=…]`, `-f`, a bundled short
/// flag that holds `f` such as `-uf`) or a refspec that starts with `+` (`+main`, `+HEAD:main`). Not applied when
/// `[git] forbid_force_push = false` (the text does not change). The only reading of "is this push a force push". The
/// caller places it after the denials of a push, so a force push to the default branch from a PR-flow Worker is denied
/// first.
pub fn check_force_push(guard: &Guard, seg: &[String]) -> Verdict {
    if !guard.git_on("FORBID_FORCE_PUSH") {
        return Ok(());
    }
    let (sub, args) = git_subcommand(seg);
    if sub == "push" && args.iter().any(|arg| is_force_arg(arg)) {
        return guard.ask(msg!(
            "guard.git.force_push",
            "force push は共有履歴を壊しうる。実行してよいか確認する。"
        ));
    }
    Ok(())
}

/// Whether one argument of `git push` asks for a force push.
fn is_force_arg(arg: &str) -> bool {
    match arg.strip_prefix("--") {
        Some(long) => long == "force" || long == "force-with-lease" || long.starts_with("force-with-lease="),
        None if arg.starts_with('+') => arg.len() > 1,
        None => arg.strip_prefix('-').is_some_and(|short| short.contains('f')),
    }
}

/// Asks before a push that removes a branch or tag on the remote (`git push <remote> :<name>`, `--delete`, `-d`, also a bundled
/// short flag that holds `d`) or that overwrites the whole remote (`--mirror`). Placed like `check_force_push`, after the
/// denials of a push, with its own switch (`[git] forbid_delete_push`): both are pushes that cannot be taken back from the
/// clone. The only reading of "does this push delete or mirror".
pub fn check_delete_push(guard: &Guard, seg: &[String]) -> Verdict {
    if !guard.git_on("FORBID_DELETE_PUSH") {
        return Ok(());
    }
    let (sub, args) = git_subcommand(seg);
    if sub == "push" && !is_help(seg) && push_deletes_or_mirrors(&args) {
        return guard.ask(msg!(
            "guard.git.delete_push",
            "remote の branch や tag を消す push と --mirror の push は、元に戻せない。実行してよいか確認する。"
        ));
    }
    Ok(())
}

/// Whether a bundled short flag of `git push` (`-qd`) holds `d`, reading up to `-o`, whose value is the rest of the word
/// (`-odeploy`) or the next word (`-qo deploy`; `i` moves past it), so a `d` in a value is not a flag.
fn bundled_flags_delete(flags: &str, i: &mut usize) -> bool {
    for (at, flag) in flags.char_indices() {
        match flag {
            'd' => return true,
            'o' => {
                if at + 1 == flags.len() {
                    *i += 1;
                }
                return false;
            }
            _ => {}
        }
    }
    false
}

/// Whether the arguments of `git push` delete a branch or tag on the remote or mirror. A refspec with an empty source (`:<branch>`,
/// also `+:<branch>`) deletes; the first positional word is the remote unless `--repo` names it.
fn push_deletes_or_mirrors(args: &[String]) -> bool {
    let mut positional = 0;
    let mut remote_named = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        i += 1;
        if arg == "--delete" || arg == "--mirror" {
            return true;
        }
        if arg == "--repo" || arg.starts_with("--repo=") {
            remote_named = true;
        }
        if let Some(flags) = arg.strip_prefix('-') {
            if PUSH_VALUE_OPTIONS.contains(&arg) {
                i += 1;
            } else if !flags.starts_with('-') && bundled_flags_delete(flags, &mut i) {
                return true;
            }
            continue;
        }
        positional += 1;
        if (positional > 1 || remote_named)
            && arg
                .trim_start_matches('+')
                .strip_prefix(':')
                .is_some_and(|dst| !dst.is_empty())
        {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::guard::common::PushFact;

    fn seg(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    fn denied(verdict: Verdict) -> bool {
        verdict.is_err()
    }

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn a_push_that_reaches_the_default_branch_is_told_from_one_that_does_not() {
        // Failing examples (the push reaches the default branch `main`): no refspec while on it, a bare `origin`, a name, `<src>:<dst>`, `HEAD` while on it and `HEAD:main`, `refs/heads/main`, the force mark, a delete, `--all` and `--mirror`,
        // and a tag push that also names it. Passing examples: a PR branch, `HEAD` while on a branch, a destination that only starts with the name, the tag forms, another remote's branch, and no destination that can be named (detached).
        let to = |line: &str, current: Option<&str>| pushes_to_default(&words(line)[..], current, "main");
        for line in [
            "origin main",
            "origin issue-1:main",
            "origin HEAD:main",
            "origin HEAD:refs/heads/main",
            "origin +main",
            "origin +issue-1:main",
            "--delete origin main",
            "origin :main",
            "-u origin main",
            "origin issue-1 main",
            "--all origin",
            "--mirror origin",
            "--force origin main",
        ] {
            assert!(to(line, Some("issue-1")), "{line}");
        }
        for line in ["", "origin", "-u", "origin HEAD", "--follow-tags origin"] {
            assert!(to(line, Some("main")), "{line}");
        }
        for line in [
            "origin issue-1",
            "-u origin issue-1",
            "origin HEAD",
            "origin HEAD:issue-1",
            "origin main-fix",
            "origin issue-1:main-fix",
            "origin refs/tags/v1",
            "origin tag v1",
            "origin v1:refs/tags/v1",
            "origin issue-1 tag main",
            "--push-option main origin issue-1",
        ] {
            assert!(!to(line, Some("issue-1")), "{line}");
        }
        for line in ["", "origin", "--tags", "origin --tags", "origin tag main"] {
            assert!(!to(line, Some("issue-1")), "{line}");
        }
        assert!(!to("--tags", Some("main")) && !to("origin --tags", Some("main")));
        assert!(!to("", None) && !to("origin HEAD", None) && to("origin HEAD:main", None));
    }

    fn pushing(fact: Option<PushFact>) -> Guard {
        let mut guard = Guard::for_test(&[]);
        if let Some(fact) = fact {
            guard.facts.set_push(None, fact);
        }
        guard
    }

    fn fact(guarded: bool, branch: Option<&str>, default: Option<&str>) -> PushFact {
        PushFact {
            guarded,
            cloud: false,
            branch: branch.map(str::to_string),
            default_branch: default.map(str::to_string),
        }
    }

    #[test]
    fn a_push_is_stopped_only_from_a_guarded_clone_and_only_to_the_default_branch() {
        // Failing examples: a guarded clone (a Worker's, committed flow `pr`) that pushes to the default branch, by name and bare while on it. Passing examples: the same push where the clone is not guarded (the Organizer's clone,
        // or the push flow), a guarded clone's push of its own branch, of a tag, and of help, a default branch that could not be told, a fact that was not read, and a push that is not a push.
        let deny = |guard: &Guard, line: &str| denied(check_push_to_default(guard, &seg(line)));
        let guarded = pushing(Some(fact(true, Some("issue-1"), Some("main"))));
        assert!(deny(&guarded, "git push origin main"));
        assert!(deny(&guarded, "git push origin HEAD:main"));
        let on_default = pushing(Some(fact(true, Some("main"), Some("main"))));
        assert!(deny(&on_default, "git push") && deny(&on_default, "git push origin"));
        for line in [
            "git push origin issue-1",
            "git push -u origin issue-1",
            "git push origin v1:refs/tags/v1",
            "git push --tags",
            "git push --help",
            "git fetch origin main",
            "git status",
        ] {
            assert!(!deny(&guarded, line), "{line}");
        }
        assert!(!deny(
            &pushing(Some(fact(false, Some("main"), Some("main")))),
            "git push origin main"
        ));
        assert!(!deny(
            &pushing(Some(fact(true, Some("issue-1"), None))),
            "git push origin main"
        ));
        assert!(!deny(&pushing(None), "git push origin main"));
        // The fact of a `-C` directory is not the fact of the working directory.
        let mut keyed = Guard::for_test(&[]);
        keyed
            .facts
            .set_push(Some("/other".to_string()), fact(true, Some("issue-1"), Some("main")));
        assert!(!deny(&keyed, "git push origin main"));
        assert!(deny(&keyed, "git -C /other push origin main"));
    }

    // The denial names the commands that work where it is read. Failing example: a Worker's clone is told `gh pr create`. Passing example: a cloud session, where that command fails, is told the REST form.
    #[test]
    fn a_cloud_session_is_told_to_open_the_pull_request_through_the_rest_api() {
        let reason = |cloud: bool| {
            let guarded = pushing(Some(PushFact {
                cloud,
                ..fact(true, Some("issue-1"), Some("main"))
            }));
            format!("{:?}", check_push_to_default(&guarded, &seg("git push origin main")))
        };
        assert!(reason(false).contains("gh pr create") && !reason(false).contains("gh api"));
        assert!(reason(true).contains("gh api repos/{owner}/{repo}/pulls"));
    }

    // A force push is asked about in every form git takes, and only for `git push`. Failing: each way of writing the force.
    // Passing: the same words on another subcommand, a push without force, and a `+` that is not a refspec of a push.
    #[test]
    fn a_force_push_is_asked_about_in_every_form() {
        let guard = Guard::for_test(&[]);
        for line in [
            "git push --force origin main",
            "git push -f origin main",
            "git push --force-with-lease origin main",
            "git push --force-with-lease=main origin main",
            "git -C ../other push --force",
            "git push -uf origin main",
            "git push -fu origin main",
            "git push origin +main",
            "git push origin +HEAD:main",
            "git push -u origin +issue-1",
        ] {
            assert!(denied(check_force_push(&guard, &seg(line))), "{line}");
        }
        for line in [
            "git push origin main",
            "git push -u origin main",
            "git push -v origin main",
            "git fetch --force",
            "git pull -f",
            "git add +x.md",
            "git push --force-if-includes origin main",
            "git push origin +",
            "echo git push --force",
        ] {
            assert!(check_force_push(&guard, &seg(line)).is_ok(), "{line}");
        }
    }

    // A push that deletes a branch on the remote, or mirrors, is asked about in every form git takes. Failing: `:<branch>`,
    // `--delete`, `-d`, a bundled short flag, `--mirror`. Passing: a push that only sends, the `:` that is a destination, a
    // dry run, other subcommands (`git branch -d` deletes a local branch), and a deletion that is not a push.
    #[test]
    fn a_push_that_deletes_or_mirrors_is_asked_about_in_every_form() {
        let guard = Guard::for_test(&[]);
        for line in [
            "git push origin :issue-1",
            "git push origin +:issue-1",
            "git push -u origin :issue-1",
            "git push origin issue-2 :issue-1",
            "git push --repo=origin :issue-1",
            "git push --delete origin issue-1",
            "git push origin --delete issue-1",
            "git push -d origin issue-1",
            "git push -qd origin issue-1",
            "git push -nd origin issue-1",
            "git push origin :refs/tags/v1",
            "git push --delete origin v1",
            "git push --mirror",
            "git push --mirror origin",
            "git -C ../other push origin --delete issue-1",
        ] {
            assert!(denied(check_delete_push(&guard, &seg(line))), "{line}");
        }
        for line in [
            "git push",
            "git push origin issue-1",
            "git push origin HEAD:issue-1",
            "git push -u origin issue-1",
            "git push -n",
            "git push -n origin issue-1",
            "git push --dry-run origin issue-1",
            "git push origin :",
            "git push :issue-1",
            "git push -o d origin issue-1",
            "git push -odeploy origin issue-1",
            "git push -qo deploy origin issue-1",
            "git push --help --delete",
            "git branch -d x",
            "git branch --delete x",
            "git tag -d v1",
            "git fetch --prune",
            "git push --prune origin",
            "echo git push --delete origin x",
        ] {
            assert!(check_delete_push(&guard, &seg(line)).is_ok(), "{line}");
        }
    }
}
