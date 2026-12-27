//! release-check. Before a release, it checks the name of the tag to be created
//! against the version in the crate's Cargo.toml (the decision table is crates/agents-harness/tests/release_check.rs).
//! It only queries origin with `git ls-remote`, and neither fetches nor writes. The version is checked against
//! Cargo.toml only (→ docs/decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない). What it checks and the exit codes are in `DESCRIPTION`.

use std::collections::BTreeSet;
use std::path::Path;

use super::release_rows::{Row, git, head, print_rows, worktree_row};
use crate::msg;

/// The description for `release-check -h` (in the form of `cli.describe()`).
pub fn description() -> String {
    msg!(
        "release_check.help",
        "リリースの前に、打つ tag の名前と Cargo.toml のバージョンを照合する。\n\n    src/agents_harness/bin/bootstrap release-check <tag> [--branch <名前>]\n\npackage の形では tag が package のバージョンになる（→ {ref:docs/package.md#バージョンの固定と導入}）。tag を打つ前に、打とうとして\nいる名前でこれを回し、全部が合ってから打つ。打つのは人が確認してから（複数エージェントで回すときは、Organizer\nがユーザに確認してから）で、この道具は tag を打たない。\n\n見るもの。どれか 1 つでも合わなければ、合わないものと理由を並べて終了コード 1。\n\n- 名前が `v<メジャー>.<マイナー>.<パッチ>` か、semver の prerelease を付けた `v<メジャー>.<マイナー>.<パッチ>-<識別子>`\n  （`v1.0.0-rc.1` など。識別子は `[0-9A-Za-z-]+` を `.` でつないだもの）の形（数字の先頭に 0 を付けない）。バージョンの文字列\n  だけでは実測用の tag（probe-22-1 など）と見分けられないので、名前の形で見る。\n- HEAD の `crates/agents-harness/Cargo.toml` の `[package] version` が、\n  名前から `v` を除いたものと同じ（`v1.0.0-rc.1` なら `1.0.0-rc.1`）。入口（bootstrap の sh）は\n  バージョンを持たない（sync が中身で一致させる届けるファイルなので、バージョンの文字列で追わない）。\n- その名前の tag が、手元にも origin にも無い。打った tag は動かさず消さないので、在れば打ち直せない。\n- ほかの `v` の形の tag（手元と origin。その名前自身は除く）のどれよりも新しいバージョン。順は semver のもので、数の並びが\n  同じなら prerelease の無いほうが新しく、prerelease どうしは識別子を左から比べる（数だけの欄は数として比べる）。\n  `--branch` で main 以外の branch（保守の branch）を渡したときは、同じ `v<メジャー>.<マイナー>` の系列の tag だけと\n  比べる（新しい系列の tag が在っても、古い系列の tag を保守の branch から打てるようにするため）。\n- 作業ツリーが clean（`git status --porcelain` が空。追跡していないファイルも数える）。\n- HEAD が origin の main に在る（origin の main と同じか、その祖先）。origin の main が手元に無い commit を\n  指していれば、先に進んでいるとして落とす（fetch してから回す）。`--branch <名前>` を渡すと、main の代わりにその branch\n  で見る。保守の branch から打つ tag は main の履歴の外に在るため\n  （→ {ref:docs/decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない}）。\n\norigin は `git ls-remote` で問い合わせるだけで、この道具は fetch もせず、手元の ref も作業ツリーも書かない。\n問い合わせに失敗したら、確認できないとして落とす（確認せずに通さない）。\n\n終了コードは 0（打ってよい）・1（合わないものが在る）・2（使い方の誤り・ハーネスのリポジトリでない）。\nハーネスのリポジトリでだけ回る（入口の開発用の下位コマンド）。判定表は `crates/agents-harness/tests/release_check.rs`。"
    )
}

const REMOTE: &str = "origin";
/// Default for the origin branch that HEAD must be on (replaced with `--branch` for a maintenance branch → docs/decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない).
const BRANCH: &str = "main";
/// Cargo.toml of the crate.
const CARGO_REL: &str = "crates/agents-harness/Cargo.toml";

/// No leading 0 on a number (v01.2.3 would read as the same version as v1.2.3). The prerelease identifiers follow the
/// semver form, and fields consisting only of digits also take no leading 0.
const NUMBER: &str = "(?:0|[1-9][0-9]*)";

/// Sort key of one prerelease field (a numeric-only field is compared as a number, any other as a string, and numeric
/// fields sort first).
type Field = (u8, u128, String);
/// A key that can be compared in semver order (the answer of `parse_tag()`). A version without prerelease is (1, []),
/// one with it is (0, field sequence), and it sorts after a prerelease with the same sequence of numbers.
type Order = (u128, u128, u128, (u8, Vec<Field>));

/// The semver-order key of `v<major>.<minor>.<patch>` or `v<major>.<minor>.<patch>-<prerelease>`. None if the form
/// differs.
fn parse_tag(name: &str) -> Option<Order> {
    let identifier = format!("(?:{NUMBER}|[0-9]*[A-Za-z-][0-9A-Za-z-]*)");
    let re = regex::Regex::new(&format!(
        r"^v({NUMBER})\.({NUMBER})\.({NUMBER})(?:-({identifier}(?:\.{identifier})*))?$"
    ))
    .expect("regex");
    let found = re.captures(name)?;
    let pre = match found.get(4) {
        None => (1, Vec::new()),
        Some(pre) => (
            0,
            pre.as_str()
                .split('.')
                .map(|field| match field.parse::<u128>() {
                    Ok(number) if field.bytes().all(|byte| byte.is_ascii_digit()) => (0, number, String::new()),
                    _ => (1, 0, field.to_string()),
                })
                .collect(),
        ),
    };
    Some((
        found[1].parse().ok()?,
        found[2].parse().ok()?,
        found[3].parse().ok()?,
        pre,
    ))
}

/// Contents of a file in HEAD (a tag is created on HEAD, so HEAD is read, not the working tree). None if absent.
fn head_text(root: &Path, rel: &str) -> Option<String> {
    let (ok, text) = git(root, &["show", &format!("HEAD:{rel}")]);
    ok.then_some(text)
}

/// `[<table>] version` of a TOML. None if it cannot be read.
fn version_in(text: Option<String>, table: &str) -> Option<String> {
    let parsed: toml::Table = text?.parse().ok()?;
    parsed
        .get(table)?
        .as_table()?
        .get("version")?
        .as_str()
        .map(str::to_string)
}

/// Names of the tags on origin. None if the query fails.
fn remote_tags(root: &Path) -> Option<BTreeSet<String>> {
    let (ok, text) = git(root, &["ls-remote", "--tags", REMOTE]);
    if !ok {
        return None;
    }
    Some(
        text.lines()
            .filter_map(|line| line.split_once('\t').map(|(_, reference)| reference))
            .filter_map(|reference| reference.strip_prefix("refs/tags/"))
            .map(|name| name.strip_suffix("^{}").unwrap_or(name).to_string())
            .collect(),
    )
}

fn local_tags(root: &Path) -> BTreeSet<String> {
    git(root, &["tag", "-l"])
        .1
        .lines()
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

/// The commit of `branch` on origin. None if the query fails or the branch does not exist.
fn remote_main(root: &Path, branch: &str) -> Option<String> {
    let reference = format!("refs/heads/{branch}");
    let (ok, text) = git(root, &["ls-remote", REMOTE, &reference]);
    if !ok {
        return None;
    }
    text.lines().find_map(|line| {
        let (sha, name) = line.split_once('\t')?;
        (name == reference).then(|| sha.to_string())
    })
}

/// The row for the form of the name (`parsed` is the answer of `parse_tag()` for `tag`).
fn name_row(tag: &str, parsed: Option<&Order>) -> Row {
    Row::new(
        parsed.is_some(),
        format!(
            "名前の形: {tag}{}",
            if parsed.is_some() {
                ""
            } else {
                "（v<メジャー>.<マイナー>.<パッチ> か、その後に -<prerelease> を付けた形でない。数字の先頭に 0 を付けない）"
            }
        ),
    )
}

/// The row for whether the `version` read from Cargo.toml in HEAD (None if it cannot be read) matches the name.
/// Cargo.toml has the semver form of the name without the v. `named` is whether the name has the right form.
fn version_row(found: Option<String>, tag: &str, named: bool) -> Row {
    let label = format!("HEAD の {CARGO_REL} の version");
    match found {
        None => Row::fail(format!("{label}: 読めない")),
        Some(value) if !named => Row::fail(format!("{label}: {value}（名前の形が違うので比べていない）")),
        Some(value) => {
            let want = &tag[1..];
            let same = value == want;
            let note = if same {
                String::new()
            } else {
                format!("（名前のバージョン {want} と違う）")
            };
            Row::new(same, format!("{label}: {value}{note}"))
        }
    }
}

/// The row for whether the tag is already in the local tags.
fn local_tag_row(local: &BTreeSet<String>, tag: &str) -> Row {
    let here = local.contains(tag);
    Row::new(!here, format!("手元の tag: {}", if here { "既に在る" } else { "無い" }))
}

/// The row for whether the tag is already on origin (`remote` is None if the query failed, which does not pass).
fn remote_tag_row(remote: Option<&BTreeSet<String>>, tag: &str) -> Row {
    match remote {
        None => Row::fail(format!(
            "{REMOTE} の tag: 問い合わせられない（確認できないので通さない）"
        )),
        Some(remote) => {
            let there = remote.contains(tag);
            Row::new(
                !there,
                format!("{REMOTE} の tag: {}", if there { "既に在る" } else { "無い" }),
            )
        }
    }
}

/// The newest of the other tags with the `v` form (the name itself is excluded). With `series`, only the tags of the same
/// `v<major>.<minor>` series as `parsed` count. None if there is none.
fn newest_other<'a>(
    names: impl Iterator<Item = &'a String>,
    tag: &str,
    parsed: &Order,
    series: bool,
) -> Option<(Order, String)> {
    names
        .filter(|name| name.as_str() != tag)
        .filter_map(|name| parse_tag(name).map(|version| (version, name.clone())))
        .filter(|(version, _)| !series || (version.0, version.1) == (parsed.0, parsed.1))
        .max()
}

/// The row for whether the name is newer than the newest other tag. On a maintenance branch (`branch` is not the default),
/// it is compared only against tags of the same v<major>.<minor> series (→ docs/decisions/release.md#リリースの前に-tag-の名前とバージョンを照合する-release-check-を回しtag-は検査では打たない).
fn newest_row(
    tag: &str,
    parsed: &Order,
    branch: &str,
    local: &BTreeSet<String>,
    remote: Option<&BTreeSet<String>>,
) -> Row {
    let series = branch != BRANCH;
    let what = if series {
        format!("v{}.{} の系列のほかの tag", parsed.0, parsed.1)
    } else {
        "ほかの v の形の tag".to_string()
    };
    let names: BTreeSet<&String> = local.iter().chain(remote.into_iter().flatten()).collect();
    match newest_other(names.into_iter(), tag, parsed, series) {
        None => Row::pass(format!("{what}: 無い")),
        Some((version, name)) => {
            let newer = *parsed > version;
            let note = if newer {
                String::new()
            } else {
                format!("（{tag} はそれより新しくない）")
            };
            Row::new(newer, format!("{what} の最新: {name}{note}"))
        }
    }
}

/// The row for whether HEAD is on `branch` of origin (the same as it, or an ancestor of it). A commit of origin that is not
/// in the local repository is treated as being ahead (fetch first).
fn head_row(root: &Path, branch: &str) -> Row {
    let head_sha = git(root, &["rev-parse", "HEAD"]).1.trim().to_string();
    let label = format!("HEAD が {REMOTE} の {branch} に在るか");
    match remote_main(root, branch) {
        None => Row::fail(format!("{label}: {REMOTE} の {branch} を問い合わせられない")),
        Some(main) if main == head_sha => Row::pass(format!("{label}: 同じ commit（{}）", head(&head_sha, 8))),
        Some(main) if !git(root, &["cat-file", "-e", &format!("{main}^{{commit}}")]).0 => Row::fail(format!(
            "{label}: {REMOTE} の {branch}（{}）が手元に無い（先に進んでいる。fetch してから回す）",
            head(&main, 8)
        )),
        Some(main) => {
            let inside = git(root, &["merge-base", "--is-ancestor", &head_sha, &main]).0;
            let text = if inside {
                format!("{branch}（{}）の祖先", head(&main, 8))
            } else {
                format!(
                    "在らない（HEAD {} は {branch}（{}）の祖先でない）",
                    head(&head_sha, 8),
                    head(&main, 8)
                )
            };
            Row::new(inside, format!("{label}: {text}"))
        }
    }
}

/// The rows (each says whether it matches, and what was checked with the result). The rows are in the order of looking: the form of the
/// name (`name_row`), the version of Cargo.toml in HEAD (`version_row`), the tag in the local repository and on origin
/// (`local_tag_row`, `remote_tag_row`), the comparison with the newest other tag (`newest_row`, only when the name has the
/// right form), whether the working tree is clean (`worktree_row`), and whether HEAD is on origin (`head_row`).
pub(super) fn checks(root: &Path, tag: &str, branch: &str) -> Vec<Row> {
    let parsed = parse_tag(tag);
    let local = local_tags(root);
    let remote = remote_tags(root);
    let mut rows = vec![
        name_row(tag, parsed.as_ref()),
        version_row(version_in(head_text(root, CARGO_REL), "package"), tag, parsed.is_some()),
        local_tag_row(&local, tag),
        remote_tag_row(remote.as_ref(), tag),
    ];
    if let Some(parsed) = &parsed {
        rows.push(newest_row(tag, parsed, branch, &local, remote.as_ref()));
    }
    rows.push(worktree_row(root));
    rows.push(head_row(root, branch));
    rows
}

const USAGE: &str = "使い方: release-check <tag> [--branch <名前>]（例: release-check v0.2.0。--branch の既定は main）";

/// (tag, branch). None if the form differs. `--branch` may come before or after the tag.
fn parse(args: &[String]) -> Option<(String, String)> {
    let mut rest: Vec<&String> = Vec::new();
    let mut branch = String::new();
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--branch" {
            let value = args.get(index + 1)?;
            if !branch.is_empty() || value.is_empty() || value.starts_with('-') {
                return None;
            }
            branch.clone_from(value);
            index += 2;
            continue;
        }
        rest.push(&args[index]);
        index += 1;
    }
    if rest.len() != 1 || rest[0].starts_with('-') {
        return None;
    }
    let branch = if branch.is_empty() { BRANCH.to_string() } else { branch };
    Some((rest[0].clone(), branch))
}

/// Entry point of the subcommand. Exit codes are 0 (OK to create), 1 (something does not match), 2 (usage error or
/// not the harness repository).
pub fn main(args: &[String]) -> i32 {
    let ((tag, branch), root) = match super::harness_entry(args, parse, USAGE) {
        Ok(entry) => entry,
        Err(code) => return code,
    };
    let failed = print_rows(&checks(root, &tag, &branch));
    if failed > 0 {
        println!("release-check: {tag} は打てない（合わないもの {failed} 件）");
        return 1;
    }
    println!("release-check: {tag} を打ってよい（tag は打っていない。打つのは人が確認してから）");
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn name_row_passes_only_for_the_tag_form() {
        assert_eq!(
            name_row("v1.2.3", parse_tag("v1.2.3").as_ref()),
            Row::pass("名前の形: v1.2.3")
        );
        let Row { ok, text } = name_row("v01.2.3", parse_tag("v01.2.3").as_ref());
        assert!(!ok);
        assert!(text.starts_with("名前の形: v01.2.3（"));
    }

    #[test]
    fn version_row_passes_only_when_cargo_toml_matches_the_name() {
        let label = format!("HEAD の {CARGO_REL} の version");
        assert_eq!(
            version_row(Some("1.2.3".to_string()), "v1.2.3", true),
            Row::pass(format!("{label}: 1.2.3"))
        );
        assert_eq!(
            version_row(Some("1.2.4".to_string()), "v1.2.3", true),
            Row::fail(format!("{label}: 1.2.4（名前のバージョン 1.2.3 と違う）"))
        );
        assert_eq!(
            version_row(Some("1.2.3".to_string()), "bad", false),
            Row::fail(format!("{label}: 1.2.3（名前の形が違うので比べていない）"))
        );
        assert_eq!(
            version_row(None, "v1.2.3", true),
            Row::fail(format!("{label}: 読めない"))
        );
    }

    #[test]
    fn local_tag_row_fails_only_when_the_tag_exists() {
        assert_eq!(
            local_tag_row(&set(&["v1.0.0"]), "v1.2.3"),
            Row::pass("手元の tag: 無い")
        );
        assert_eq!(
            local_tag_row(&set(&["v1.2.3"]), "v1.2.3"),
            Row::fail("手元の tag: 既に在る")
        );
    }

    #[test]
    fn remote_tag_row_fails_when_the_tag_exists_or_the_query_failed() {
        assert_eq!(
            remote_tag_row(Some(&set(&["v1.0.0"])), "v1.2.3"),
            Row::pass(format!("{REMOTE} の tag: 無い"))
        );
        assert_eq!(
            remote_tag_row(Some(&set(&["v1.2.3"])), "v1.2.3"),
            Row::fail(format!("{REMOTE} の tag: 既に在る"))
        );
        let Row { ok, text } = remote_tag_row(None, "v1.2.3");
        assert!(!ok);
        assert!(text.contains("問い合わせられない"));
    }

    #[test]
    fn newest_other_skips_the_name_itself_and_takes_the_series_only_when_asked() {
        let parsed = parse_tag("v1.0.0").expect("form");
        let names = set(&["v0.4.3", "v1.0.0", "v1.0.0-rc.1", "v1.1.0", "probe-22-1"]);
        let all = newest_other(names.iter(), "v1.0.0", &parsed, false);
        assert_eq!(all.map(|(_, name)| name), Some("v1.1.0".to_string()));
        let same_series = newest_other(names.iter(), "v1.0.0", &parsed, true);
        assert_eq!(same_series.map(|(_, name)| name), Some("v1.0.0-rc.1".to_string()));
        assert_eq!(newest_other(set(&["v1.0.0"]).iter(), "v1.0.0", &parsed, false), None);
    }

    #[test]
    fn newest_row_passes_only_when_the_name_is_newer() {
        let parsed = parse_tag("v1.2.3").expect("form");
        let remote = set(&["v1.2.0"]);
        assert_eq!(
            newest_row("v1.2.3", &parsed, BRANCH, &set(&["v1.0.0"]), Some(&remote)),
            Row::pass("ほかの v の形の tag の最新: v1.2.0")
        );
        assert_eq!(
            newest_row("v1.2.3", &parsed, BRANCH, &set(&["v2.0.0"]), Some(&remote)),
            Row::fail("ほかの v の形の tag の最新: v2.0.0（v1.2.3 はそれより新しくない）")
        );
        assert_eq!(
            newest_row("v1.2.3", &parsed, BRANCH, &set(&[]), None),
            Row::pass("ほかの v の形の tag: 無い")
        );
    }

    #[test]
    fn newest_row_on_a_maintenance_branch_ignores_other_series() {
        let parsed = parse_tag("v0.4.3").expect("form");
        let local = set(&["v1.0.0", "v0.4.2"]);
        assert_eq!(
            newest_row("v0.4.3", &parsed, "release/v0.4", &local, None),
            Row::pass("v0.4 の系列のほかの tag の最新: v0.4.2")
        );
        assert_eq!(
            newest_row("v0.4.3", &parsed, BRANCH, &local, None),
            Row::fail("ほかの v の形の tag の最新: v1.0.0（v0.4.3 はそれより新しくない）")
        );
    }
}
