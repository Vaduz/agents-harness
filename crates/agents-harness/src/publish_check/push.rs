//! What a push would publish: the commits the other side does not have, the names of the refs, and annotated tags.
//!
//! What the other side has is asked from the other side (`git ls-remote`). The remote-tracking refs of the clone are not
//! used: in a clone whose `origin` now names another repository they call everything published.

use crate::git_diff::{self, Line};
use crate::msg;
use crate::private_names::{self, Name};

use super::findings::Findings;
use super::git;

/// One line of the standard input of `pre-push`.
struct Ref<'a> {
    local: &'a str,
    oid: &'a str,
    remote: &'a str,
}

pub fn check(url: &str, input: &str, names: &[Name]) -> Result<i32, String> {
    let refs: Vec<Ref> = input
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let (local, oid, remote) = (words.next()?, words.next()?, words.next()?);
            // A deletion sends nothing.
            (!oid.bytes().all(|byte| byte == b'0')).then_some(Ref { local, oid, remote })
        })
        .collect();
    if refs.is_empty() {
        return Ok(0);
    }
    let listed = listed(url)?;
    let other = other_side(&listed)?;
    let (mut count, mut findings) = compare(&refs, &other.have, names)?;
    // The other side can have moved since the last fetch. What it has and this clone lacks may hold commits that are
    // published already, so it is fetched before a push is stopped for them. No ref is written.
    if !findings.is_empty() && !other.missing.is_empty() && fetch(url, &other.missing) {
        (count, findings) = compare(&refs, &other_side(&listed)?.have, names)?;
    }
    Ok(findings.stop_push(count))
}

/// The number of commits the other side does not have, and what is found in what the push would publish.
fn compare(refs: &[Ref], published: &[String], names: &[Name]) -> Result<(usize, Findings), String> {
    let pushed = refs.iter().map(|pushed| format!("{}\n", pushed.oid));
    let range: String = pushed.chain(published.iter().map(|oid| format!("^{oid}\n"))).collect();
    let commits = git::run(&["rev-list", "--stdin"], Some(&range))?;
    let count = commits.lines().count();
    let mut findings = Findings::default();
    for pushed in refs {
        ref_names(pushed, names, &mut findings);
        tags(pushed, names, &mut findings)?;
    }
    if count > 0 {
        headers(&commits, names, &mut findings)?;
    }
    // A history with addresses that may not be published is stopped without reading its changes.
    if count > 0 && findings.is_empty() {
        added_paths(&commits, names, &mut findings)?;
        added_lines(&commits, names, &mut findings)?;
    }
    Ok((count, findings))
}

/// The refs of the other side, asked from it: `<oid><tab><name>` lines.
fn listed(url: &str) -> Result<String, String> {
    git::run(&["ls-remote", "--quiet", "--", url], None).map_err(|_| {
        msg!(
            "publish_check.ls_remote",
            "publish-check: 相手の ref を取得できず（`git ls-remote` が失敗した）、公開済みの commit を確認できないので、push を停止した"
        )
    })
}

/// What the other side points at: the objects this clone has, and the branches and tags of those it lacks.
struct OtherSide {
    have: Vec<String>,
    missing: Vec<String>,
}

fn other_side(listed: &str) -> Result<OtherSide, String> {
    let refs: Vec<(&str, &str)> = listed.lines().filter_map(|line| line.split_once('\t')).collect();
    let mut other = OtherSide {
        have: Vec::new(),
        missing: Vec::new(),
    };
    if refs.is_empty() {
        return Ok(other);
    }
    let oids: Vec<&str> = refs.iter().map(|(oid, _)| *oid).collect();
    let answers = git::run(&["cat-file", "--batch-check"], Some(&(oids.join("\n") + "\n")))?;
    for ((oid, name), answer) in refs.into_iter().zip(answers.lines()) {
        if !answer.ends_with(" missing") {
            other.have.push(oid.to_string());
        } else if (name.starts_with("refs/heads/") || name.starts_with("refs/tags/")) && !name.ends_with("^{}") {
            other.missing.push(name.to_string());
        }
    }
    Ok(other)
}

/// Fetches the objects of `refs` from the other side without writing any ref. Whether git did it.
fn fetch(url: &str, refs: &[String]) -> bool {
    let options = [
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-write-fetch-head",
        "--no-recurse-submodules",
        "--",
        url,
    ];
    // In parts, so that a repository with very many refs does not pass the length a command line may have.
    refs.chunks(500).all(|part| {
        let args: Vec<&str> = options.into_iter().chain(part.iter().map(String::as_str)).collect();
        git::run(&args, None).is_ok()
    })
}

fn ref_names(pushed: &Ref, names: &[Name], findings: &mut Findings) {
    for name in [pushed.remote, pushed.local] {
        for (_, entry) in private_names::hits(name, names) {
            findings.add(msg!(
                "publish_check.ref_name",
                "送る ref の名前 {name}（一覧の {entry} 行目）",
                name = private_names::masked(name, names),
                entry = entry
            ));
        }
    }
}

/// An annotated tag carries its own message and tagger.
fn tags(pushed: &Ref, names: &[Name], findings: &mut Findings) -> Result<(), String> {
    let mut oid = pushed.oid.to_string();
    while git::run(&["cat-file", "-t", &oid], None)?.trim() == "tag" {
        let body = git::run(&["cat-file", "tag", &oid], None)?;
        let name = private_names::masked(pushed.remote, names);
        let tagger = body.lines().find(|line| line.starts_with("tagger "));
        let address = tagger
            .and_then(|line| line.split_once('<'))
            .and_then(|(_, rest)| rest.split_once('>'));
        if address.is_some_and(|(address, _)| !private_names::is_noreply(address)) {
            findings.add_address(msg!(
                "publish_check.tag_address",
                "tag {name} の tagger のアドレスが GitHub の noreply でない",
                name = name
            ));
        }
        for (_, entry) in private_names::hits(&body, names) {
            findings.add(msg!(
                "publish_check.tag_text",
                "tag {name} のメッセージか tagger（一覧の {entry} 行目）",
                name = name,
                entry = entry
            ));
        }
        let Some(next) = body.strip_prefix("object ").and_then(|rest| rest.lines().next()) else {
            break;
        };
        oid = next.to_string();
    }
    Ok(())
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// The authors, committers and messages.
fn headers(commits: &str, names: &[Name], findings: &mut Findings) -> Result<(), String> {
    let format = "--format=%H%x00%an%x00%ae%x00%cn%x00%ce%x00%B";
    let log = git::run(
        &[
            "log",
            "--no-walk",
            "--stdin",
            "--no-show-signature",
            "--encoding=UTF-8",
            "-z",
            format,
        ],
        Some(commits),
    )?;
    let fields: Vec<&str> = log.split('\0').collect();
    for &[commit, author, author_address, committer, committer_address, message] in fields.as_chunks().0 {
        let commit = short(commit);
        if !private_names::is_noreply(author_address) {
            findings.add_address(msg!(
                "publish_check.commit_author",
                "commit {commit} の作者のアドレスが GitHub の noreply でない",
                commit = commit
            ));
        }
        if !private_names::is_noreply(committer_address) {
            findings.add_address(msg!(
                "publish_check.commit_committer",
                "commit {commit} のコミッターのアドレスが GitHub の noreply でない",
                commit = commit
            ));
        }
        let people = format!("{author} {author_address} {committer} {committer_address}");
        for (_, entry) in private_names::hits(&people, names) {
            findings.add(msg!(
                "publish_check.commit_person",
                "commit {commit} の作者かコミッターの名前かアドレス（一覧の {entry} 行目）",
                commit = commit,
                entry = entry
            ));
        }
        for (line, entry) in private_names::hits(message, names) {
            findings.add(msg!(
                "publish_check.commit_message",
                "commit {commit} のメッセージの {line} 行目（一覧の {entry} 行目）",
                commit = commit,
                line = line,
                entry = entry
            ));
        }
    }
    Ok(())
}

/// `git log` of the changes each commit makes, not of what a merge brings in: `--diff-merges=remerge` shows what differs
/// from the automatic merge, which is where conflicts were resolved by hand. The settings of the user do not change the
/// form (`git_diff::FORM`; `log.showSignature` would put the lines of a signature among the others).
fn changes(commits: &str, config: &[&str], extra: &[&str], env: &[(&str, &str)]) -> Result<String, String> {
    let mut args = git_diff::CONFIG.to_vec();
    args.extend_from_slice(config);
    args.extend([
        "-c",
        "log.showRoot=true",
        "log",
        "--no-walk",
        "--stdin",
        "--no-show-signature",
        "--encoding=UTF-8",
        "--no-renames",
        "--diff-merges=remerge",
        "--format=%x01%H",
    ]);
    args.extend(git_diff::FORM);
    args.extend_from_slice(extra);
    git::run_with_env(&args, Some(commits), env)
}

/// The paths the commits add.
fn added_paths(commits: &str, names: &[Name], findings: &mut Findings) -> Result<(), String> {
    let log = changes(commits, &[], &["--name-only", "--diff-filter=A"], &[])?;
    let mut commit = "";
    for line in log.lines() {
        if let Some(oid) = line.strip_prefix('\u{1}') {
            commit = short(oid);
            continue;
        }
        for (_, entry) in private_names::hits(line, names) {
            findings.add(msg!(
                "publish_check.commit_path",
                "commit {commit} が足すファイル {path} の名前（一覧の {entry} 行目）",
                commit = commit,
                path = private_names::masked(line, names),
                entry = entry
            ));
        }
    }
    Ok(())
}

/// The lines the commits add, read twice: as git prints them with the attributes of the repository and of the user, and as
/// it prints them with none. The second reading shows a file that an attribute marks as binary (`-diff`, a diff driver with
/// `binary`), the first one a file with binary content that an attribute marks as text. Neither shows a file that git finds
/// to be binary from its content and that no attribute marks. A place that both readings show is reported once.
///
/// The second reading takes the attributes from the empty tree. `.git/info/attributes` still applies to it, and a git older
/// than 2.41 does not know `GIT_ATTR_SOURCE` and reads the attributes of the repository both times.
fn added_lines(commits: &str, names: &[Name], findings: &mut Findings) -> Result<(), String> {
    find_in(&changes(commits, &[], &["-p", "-U0"], &[])?, names, findings);
    // Asked of git because the id of the empty tree depends on the hash of the repository.
    let empty = git::run(&["hash-object", "-t", "tree", "/dev/null"], None)?;
    let no_attributes = [("GIT_ATTR_SOURCE", empty.trim()), ("GIT_ATTR_NOSYSTEM", "1")];
    let config = ["-c", "core.attributesFile=/dev/null"];
    find_in(
        &changes(commits, &config, &["-p", "-U0"], &no_attributes)?,
        names,
        findings,
    );
    Ok(())
}

/// Adds the names in the added lines of `log` to `findings`.
fn find_in(log: &str, names: &[Name], findings: &mut Findings) {
    let (mut commit, mut path) = ("", String::new());
    git_diff::read(log, |line| match line {
        Line::Outside(line) => {
            if let Some(oid) = line.strip_prefix('\u{1}') {
                commit = short(oid);
            }
        }
        Line::File(name) => path = private_names::masked(name, names),
        Line::Added { number, text } => {
            for (_, entry) in private_names::hits(text, names) {
                findings.add(msg!(
                    "publish_check.commit_line",
                    "commit {commit} の {path} の {line} 行目（一覧の {entry} 行目）",
                    commit = commit,
                    path = path,
                    line = number,
                    entry = entry
                ));
            }
        }
    });
}
