//! What the PR flow reads from git and from GitHub (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ). Everything here only reads: the harness writes nothing to GitHub, and the one thing it
//! writes to a clone (the reset after a merge) is in `crates/agents-harness/src/tasks/io/reset.rs`.

use std::path::Path;

use crate::config::{committed, defaults, section};
use crate::msg;
use crate::pin::exe::which;
use crate::process::git::git_in;
use crate::process::timed::run_with_env;
use crate::tasks::core::flow::{Ability, Setting, github_hosts, push_check, setting};
use crate::tasks::core::pr::{Follows, PrView};

/// Seconds a `gh` call may take.
const GH_SECONDS: u64 = 30;

/// The `[tasks]` settings that `HEAD` of the clone at `root` holds (not the working tree). Err is why they cannot be read, or the word that is not one of the two.
pub fn committed_setting(root: &Path) -> Result<Setting, String> {
    setting(&committed::section_values(root, "tasks", &defaults::defaults("tasks"))?)
}

/// The check a Worker runs before a push, as `HEAD` of the clone at `root` holds it (not the working tree). Err is why it cannot be read, or why the written value is not a list of strings with a program first.
pub fn committed_push_check(root: &Path) -> Result<Vec<String>, String> {
    push_check(&committed::section_at(root, "tasks")?)
}

/// The `origin` of the clone as written, None when it has none.
pub fn origin_url(root: &Path) -> Option<String> {
    git_in(root, &["config", "--get", "remote.origin.url"], 10)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().to_string())
        .filter(|url| !url.is_empty())
}

/// What decides whether a pull request can be made here; whether `gh` reads the repository is asked only when `ask_gh` (it is one call to GitHub's CLI).
pub fn ability(root: &Path, ask_gh: bool) -> Ability {
    let api = crate::config::typed::python_text(&section::values("watch", &defaults::defaults("watch")), "GITHUB_API");
    let gh_on_path = which("gh").is_some();
    Ability {
        origin: origin_url(root),
        hosts: github_hosts(&api),
        gh_on_path,
        gh_reads: (gh_on_path && ask_gh).then(|| api_get(root, "", &["--silent"]).map(drop)),
    }
}

/// The default branch of the clone: what `origin/HEAD` points at, else `main` or `master` when `origin` has one of them.
pub fn default_branch(root: &Path) -> Result<String, String> {
    let named = git_in(root, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"], 10)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().trim_start_matches("origin/").to_string())
        .filter(|name| !name.is_empty());
    named
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|name| ref_oid(root, &format!("refs/remotes/origin/{name}")).is_some())
                .map(str::to_string)
        })
        .ok_or_else(|| {
            msg!(
                "tasks.no_default_branch",
                "既定のブランチを決められない（origin/HEAD も origin/main も origin/master も無い）。git remote set-head origin -a を実行する"
            )
        })
}

/// The id a ref points at, None when there is no such ref.
pub fn ref_oid(root: &Path, name: &str) -> Option<String> {
    git_in(
        root,
        &["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")],
        10,
    )
    .filter(crate::process::Done::success)
    .map(|done| done.stdout.trim().to_string())
    .filter(|oid| !oid.is_empty())
}

/// The branch HEAD is on, None for a detached HEAD.
pub fn current_branch(root: &Path) -> Option<String> {
    git_in(root, &["symbolic-ref", "--quiet", "--short", "HEAD"], 10)
        .filter(crate::process::Done::success)
        .map(|done| done.stdout.trim().to_string())
        .filter(|name| !name.is_empty())
}

/// Whether the clone holds the tip of `origin/<default>`. With `fetch` the tip is fetched first (a failed fetch is an Err: the check cannot be made); without it the tip fetched last is used, and the answer is marked as stale.
pub fn follows(root: &Path, default: &str, fetch: bool) -> Result<Follows, String> {
    if fetch {
        let fetched = git_in(root, &["fetch", "--quiet", "origin", default], 60).filter(crate::process::Done::success);
        if fetched.is_none() {
            return Err(msg!(
                "tasks.fetch_failed",
                "git fetch origin {default} に失敗したので、branch が origin/{default} の先頭を含むかを確認できない。fetch できるようにしてから、もう一度実行する",
                default = default
            ));
        }
    }
    let tip = format!("refs/remotes/origin/{default}");
    let holds = git_in(root, &["merge-base", "--is-ancestor", &tip, "HEAD"], 10)
        .ok_or_else(|| msg!("tasks.git_unreadable", "git を読めない"))?
        .success();
    Ok(match (holds, fetch) {
        (false, _) => Follows::No,
        (true, true) => Follows::Yes,
        (true, false) => Follows::YesButStale,
    })
}

/// What `origin` has for the branch, read from the remote itself; None when it has no such branch.
pub fn remote_branch_oid(root: &Path, branch: &str) -> Result<Option<String>, String> {
    let name = format!("refs/heads/{branch}");
    let done = git_in(root, &["ls-remote", "origin", &name], 30)
        .filter(crate::process::Done::success)
        .ok_or_else(|| msg!("tasks.git_unreadable", "git を読めない"))?;
    Ok(done
        .stdout
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .find(|(_, found)| *found == name)
        .map(|(oid, _)| oid.to_string()))
}

/// Whether `revision` holds the tip of `origin/<default>`, after fetching the default branch and `branch` (which brings the commit here).
pub fn holds_default(root: &Path, default: &str, branch: &str, revision: &str) -> Result<Follows, String> {
    let fetched =
        git_in(root, &["fetch", "--quiet", "origin", default, branch], 60).filter(crate::process::Done::success);
    if fetched.is_none() {
        return Err(msg!(
            "tasks.fetch_failed",
            "git fetch origin {default} に失敗したので、branch が origin/{default} の先頭を含むかを確認できない。fetch できるようにしてから、もう一度実行する",
            default = default
        ));
    }
    let tip = format!("refs/remotes/origin/{default}");
    let holds = git_in(root, &["merge-base", "--is-ancestor", &tip, revision], 10)
        .ok_or_else(|| msg!("tasks.git_unreadable", "git を読めない"))?
        .success();
    Ok(if holds { Follows::Yes } else { Follows::No })
}

/// `gh <args>` in the clone; its standard output, or the reason it failed.
fn gh(root: &Path, args: &[&str]) -> Result<String, String> {
    let Some(gh) = which("gh") else {
        return Err(msg!("tasks.gh_missing", "gh が PATH に無い"));
    };
    let env = crate::process::gh::env(&[("GH_PROMPT_DISABLED", "1")]);
    match run_with_env(&gh, args, root, GH_SECONDS, &env) {
        Ok(done) if done.success() => Ok(done.stdout),
        Ok(done) => Err(msg!(
            "tasks.gh_failed",
            "gh {args} が失敗した: {why}",
            args = args.join(" "),
            why = done
                .stderr
                .trim()
                .lines()
                .next()
                .unwrap_or("")
                .chars()
                .take(200)
                .collect::<String>()
        )),
        Err(_) => Err(msg!(
            "tasks.gh_timeout",
            "gh {args} が {seconds} 秒で終わらなかった",
            args = args.join(" "),
            seconds = GH_SECONDS
        )),
    }
}

/// `gh api` on the repository of `origin`, a GET of `repos/<owner>/<name><path>` with `extra` arguments; its standard output, or the reason it failed.
///
/// Only the REST API is asked. `gh auth status`, `gh pr list` and `gh pr view` ask GraphQL, which a cloud session of Claude Code refuses with 403 while REST answers (→ docs/decisions/tasks.md#harness-tasks-は-github-を-rest-だけで読む).
fn api_get(root: &Path, path: &str, extra: &[&str]) -> Result<String, String> {
    let place = github_place(origin_url(root).as_deref())?;
    let endpoint = format!("repos/{}/{}{path}", place.owner, place.name);
    let mut args = vec!["api", "--hostname", &place.host, "--method", "GET", &endpoint];
    args.extend(extra);
    gh(root, &args)
}

/// Where a repository is on GitHub. The host is passed to `gh api`, which otherwise asks its default host and not the host of `origin`.
#[derive(Debug, PartialEq, Eq)]
pub struct Place {
    pub host: String,
    pub owner: String,
    pub name: String,
}

/// The place an `origin` address names, Err when it is not `<host>/<owner>/<name>`.
pub fn github_place(origin: Option<&str>) -> Result<Place, String> {
    let comparable = origin.map_or_default(crate::worker_clone::comparable);
    match comparable.split('/').collect::<Vec<_>>()[..] {
        [host, owner, name] if ![host, owner, name].contains(&"") => Ok(Place {
            host: host.to_string(),
            owner: owner.to_string(),
            name: name.to_string(),
        }),
        _ => Err(msg!(
            "tasks.origin_no_repository",
            "origin（{url}）からリポジトリの owner と名前を読めない",
            url = comparable
        )),
    }
}

/// One pull request as the REST API writes it. REST says only `open` and `closed`; a closed one that has a `merged_at` was merged. An empty body is null there.
fn view_of(value: &serde_json::Value) -> Option<PrView> {
    let text = |value: &serde_json::Value| value.as_str().map(str::to_string);
    let state = match (value.get("state")?.as_str()?, value.get("merged_at")?.is_null()) {
        ("open", _) => "OPEN",
        ("closed", true) => "CLOSED",
        ("closed", false) => "MERGED",
        _ => return None,
    };
    let body = value.get("body")?;
    Some(PrView {
        number: value.get("number")?.as_u64()?,
        state: state.to_string(),
        head_oid: text(value.get("head")?.get("sha")?)?,
        base: text(value.get("base")?.get("ref")?)?,
        title: text(value.get("title")?)?,
        body: if body.is_null() { String::new() } else { text(body)? },
    })
}

/// The pull requests whose head is `branch` of the repository of `origin` (where the Worker pushed it), in any state.
pub fn prs_of_branch(root: &Path, branch: &str) -> Result<Vec<PrView>, String> {
    // Without the owner in front, GitHub does not filter and answers with every pull request.
    let head = format!("head={}:{branch}", github_place(origin_url(root).as_deref())?.owner);
    let out = api_get(root, "/pulls", &["-f", &head, "-f", "state=all", "-F", "per_page=30"])?;
    let list: Vec<serde_json::Value> = serde_json::from_str(&out).map_err(|_| unreadable("gh api"))?;
    list.iter()
        .map(|one| view_of(one).ok_or_else(|| unreadable("gh api")))
        .collect()
}

/// The pull request `number`.
pub fn pr_by_number(root: &Path, number: u64) -> Result<PrView, String> {
    let out = api_get(root, &format!("/pulls/{number}"), &[])?;
    let one: serde_json::Value = serde_json::from_str(&out).map_err(|_| unreadable("gh api"))?;
    view_of(&one).ok_or_else(|| unreadable("gh api"))
}

/// Whether the head of the pull request `number` is a branch of the repository itself, not of a fork.
pub fn head_is_own(root: &Path, number: u64) -> Result<bool, String> {
    let out = api_get(root, &format!("/pulls/{number}"), &[])?;
    let one: serde_json::Value = serde_json::from_str(&out).map_err(|_| unreadable("gh api"))?;
    let name = |side: &str| one.get(side)?.get("repo")?.get("full_name")?.as_str();
    Ok(name("head").is_some() && name("head") == name("base"))
}

/// The comments of the pull request `number` that changed at or after `since` (an ISO time): (the association of the author, the body).
pub fn comments_since(root: &Path, number: u64, since: &str) -> Result<Vec<(String, String)>, String> {
    let since = format!("since={since}");
    let out = api_get(
        root,
        &format!("/issues/{number}/comments"),
        &["-f", &since, "-F", "per_page=100"],
    )?;
    let list: Vec<serde_json::Value> = serde_json::from_str(&out).map_err(|_| unreadable("gh api"))?;
    list.iter()
        .map(|one| {
            let text = |key: &str| one.get(key).and_then(serde_json::Value::as_str).map(str::to_string);
            Ok((
                text("author_association").ok_or_else(|| unreadable("gh api"))?,
                text("body").unwrap_or_default(),
            ))
        })
        .collect()
}

fn unreadable(what: &str) -> String {
    msg!("tasks.gh_unreadable", "{what} の答えを読めない", what = what)
}

/// Whether `origin` still has the branch.
pub fn remote_has_branch(root: &Path, branch: &str) -> Result<bool, String> {
    let done = git_in(root, &["ls-remote", "--heads", "origin", branch], 30)
        .filter(crate::process::Done::success)
        .ok_or_else(|| msg!("tasks.git_unreadable", "git を読めない"))?;
    Ok(!done.stdout.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pr(state: &str, merged_at: serde_json::Value, body: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "number": 5, "state": state, "merged_at": merged_at, "title": "fix: sample", "body": body,
            "head": {"sha": "abc", "ref": "issue-712"}, "base": {"ref": "main"}
        })
    }

    #[test]
    fn the_three_states_are_told_apart_and_an_empty_body_is_read() {
        // Passing examples: open, closed without a merge, merged; a body that is null. Failing examples: a state GitHub does not write, and an answer that lacks a key (an error body).
        let null = serde_json::Value::Null;
        let state = |value: &serde_json::Value| view_of(value).map(|view| view.state);
        assert_eq!(state(&pr("open", null.clone(), "b".into())).as_deref(), Some("OPEN"));
        assert_eq!(
            state(&pr("closed", null.clone(), "b".into())).as_deref(),
            Some("CLOSED")
        );
        let merged = pr("closed", "2026-12-25T04:42:41Z".into(), null.clone());
        let view = view_of(&merged).unwrap();
        assert_eq!(
            (
                view.state.as_str(),
                view.body.as_str(),
                view.head_oid.as_str(),
                view.base.as_str()
            ),
            ("MERGED", "", "abc", "main")
        );
        assert_eq!(view_of(&pr("draft", null, "b".into())), None);
        assert_eq!(view_of(&serde_json::json!({"message": "Not Found"})), None);
    }

    #[test]
    fn the_place_is_read_from_either_way_of_writing_the_origin() {
        // Passing examples: HTTPS, and SSH to an Enterprise host. Failing examples: no origin, a local path, an address with no owner.
        let place = |url: &str| github_place(Some(url)).map(|place| (place.host, place.owner, place.name));
        let read = |host: &str| Ok((host.to_string(), "o".to_string(), "site".to_string()));
        assert_eq!(place("https://github.com/o/site.git"), read("github.com"));
        assert_eq!(place("git@ghe.example.com:o/site"), read("ghe.example.com"));
        assert!(github_place(None).is_err());
        assert!(place("/srv/git/site.git").is_err());
        assert!(place("https://github.com/site").is_err());
    }
}
