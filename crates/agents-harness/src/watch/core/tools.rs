//! The versions of the CLIs: reading a version out of text, ranking two versions, where the installed one stands against the newest release, which CLIs
//! to update by themselves, and how long to back off after GitHub says no. Pure.
//!
//! Ranking has **no dependency**: the rules below are all of semver's precedence, which is less code than a crate that implements it. What is compared has
//! already had its prefix taken off (`parse_tool_version` turns `rust-v0.155.1` into `0.155.1`).

use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

use super::types::machine::ToolVersionRow;

/// The first thing that looks like a version in a text (`2.1.236`, `0.149.0-alpha.3`): digits, a dot and digits, more dots and digits, and then an optional `-` or `+`
/// with letters, digits, dots and `-`. It is a scan by hand, not a regular expression: a regular expression keeps a cache per thread that used it until the process
/// ends, and this is called from a new thread every time the tool versions are read. Only ASCII digits count.
fn find_version(text: &str) -> Option<&str> {
    let bytes = text.as_bytes();
    let digits = |from: usize| {
        bytes[from.min(bytes.len())..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count()
    };
    for start in 0..bytes.len() {
        let first = digits(start);
        if first == 0 || bytes.get(start + first) != Some(&b'.') {
            continue;
        }
        let second = digits(start + first + 1);
        if second == 0 {
            continue;
        }
        let mut end = start + first + 1 + second;
        while bytes.get(end) == Some(&b'.') {
            let more = digits(end + 1);
            if more == 0 {
                break;
            }
            end += 1 + more;
        }
        if matches!(bytes.get(end), Some(b'-' | b'+')) {
            let tail = bytes[end + 1..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'.' || **b == b'-')
                .count();
            if tail > 0 {
                end += 1 + tail;
            }
        }
        return Some(&text[start..end]);
    }
    None
}

/// The version out of a `--version` output or a release tag. Every CLI formats it differently (`2.1.236 (Claude Code)`, `codex-cli 0.147.0`, the tag
/// `rust-v0.148.0`), so the first thing that looks like a version wins. None when there is none. It is the one reader of a `--version` output: the tool version row and the version
/// of a Codex process (`sessions::codex::version::running_version`) both read through it.
pub fn parse_tool_version(output: &str) -> Option<String> {
    find_version(output).map(str::to_string)
}

/// A version taken apart for ranking. Build metadata is not kept: semver gives it no place in precedence, so `1.0.0+build.7` and `1.0.0` are the
/// same version.
#[derive(Debug, PartialEq, Eq)]
struct Parts {
    /// `0.155.1` as `[0, 155, 1]`. Missing places count as zero, so `1.0` ranks with `1.0.0`.
    release: Vec<u64>,
    /// The dot-separated identifiers after `-`. Empty for a release, which ranks **above** any prerelease of the same numbers.
    pre: Vec<Identifier>,
}

#[derive(Debug, PartialEq, Eq)]
enum Identifier {
    Number(u64),
    Text(String),
}

fn identifier(text: &str) -> Identifier {
    match text.parse::<u64>() {
        Ok(number) if text.bytes().all(|byte| byte.is_ascii_digit()) => Identifier::Number(number),
        _ => Identifier::Text(text.to_string()),
    }
}

fn is_identifier_text(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
}

/// Takes a version apart, or None when the **whole** string is not one. Unlike `parse_tool_version`, which digs one out of a line of output, this
/// refuses anything with the rest still attached: ranking half a string would be a guess, and a guess here installs software.
fn parse(text: &str) -> Option<Parts> {
    let trimmed = text.trim();
    let without_build = trimmed.split('+').next().unwrap_or("");
    let build = trimmed.get(without_build.len() + 1..);
    if build.is_some_and(|build| !is_identifier_text(build) || build.contains('+')) {
        return None;
    }
    let (release_text, pre_text) = match without_build.split_once('-') {
        Some((release, pre)) => (release, Some(pre)),
        None => (without_build, None),
    };
    let mut release = Vec::new();
    for place in release_text.split('.') {
        if place.is_empty() || !place.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        release.push(place.parse::<u64>().ok()?);
    }
    let pre = match pre_text {
        None => Vec::new(),
        Some(pre) if is_identifier_text(pre) => pre.split('.').map(identifier).collect(),
        Some(_) => return None,
    };
    Some(Parts { release, pre })
}

fn compare_identifier(left: &Identifier, right: &Identifier) -> Ordering {
    match (left, right) {
        (Identifier::Number(a), Identifier::Number(b)) => a.cmp(b),
        (Identifier::Number(_), Identifier::Text(_)) => Ordering::Less,
        (Identifier::Text(_), Identifier::Number(_)) => Ordering::Greater,
        (Identifier::Text(a), Identifier::Text(b)) => a.cmp(b),
    }
}

/// Ranks the prerelease identifiers of two versions whose numbers are equal. A release outranks any prerelease, and where everything shared is equal,
/// fewer identifiers rank below more (`1.0.0-alpha` is before `1.0.0-alpha.1`).
fn compare_pre(a: &[Identifier], b: &[Identifier]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    for (left, right) in a.iter().zip(b) {
        let order = compare_identifier(left, right);
        if order != Ordering::Equal {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// Ranks two versions: Less when `a` is older, Equal when they are the same version, Greater when `a` is newer. **None when either one cannot be read as
/// a version.** The caller decides what to do about that, and no caller should install anything on the strength of it.
fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let (left, right) = (parse(a)?, parse(b)?);
    for place in 0..left.release.len().max(right.release.len()) {
        let l = left.release.get(place).copied().unwrap_or(0);
        let r = right.release.get(place).copied().unwrap_or(0);
        if l != r {
            return Some(l.cmp(&r));
        }
    }
    Some(compare_pre(&left.pre, &right.pre))
}

/// Where the installed version stands against the newest release.
///
/// - `Behind`: upstream is newer, and both were readable. **The only standing that may install.**
/// - `Current`: the same version.
/// - `Ahead`: the installed one is newer, which is what a prerelease put on by hand looks like.
/// - `Unrankable`: the two differ but at least one is not a version, so which is newer is a guess.
/// - `Unknown`: one of them is missing, because it could not be read or fetched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Behind,
    Current,
    Ahead,
    Unrankable,
    Unknown,
}

/// Ranks an installed version against its newest release. This is a **version** comparison, not a string one: `0.9.0` is behind `0.10.0`, which reading
/// the two as text gets backwards, and `0.156.0-alpha.7` is ahead of the released `0.155.1` rather than merely different from it.
pub fn standing(version: Option<&str>, latest: Option<&str>) -> Standing {
    let (Some(version), Some(latest)) = (version, latest) else {
        return Standing::Unknown;
    };
    match compare_versions(version, latest) {
        None if version == latest => Standing::Current,
        None => Standing::Unrankable,
        Some(Ordering::Less) => Standing::Behind,
        Some(Ordering::Greater) => Standing::Ahead,
        Some(Ordering::Equal) => Standing::Current,
    }
}

/// Whether to point the person at `latest`: **what the screen shows**, not what may be installed. A difference nothing can rank counts, because hiding a
/// difference the watcher can plainly see would be worse than showing one it cannot explain. Installing on the strength of it would be worse still, and
/// that is `tools_to_auto_update`'s decision, which asks for `Behind` exactly.
pub fn is_behind(row: &ToolVersionRow) -> bool {
    matches!(
        standing(row.version.as_deref(), row.latest.as_deref()),
        Standing::Behind | Standing::Unrankable
    )
}

/// One update the watcher has already run for a CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AutoUpdateAttempt {
    /// The upstream version it was aiming at.
    pub latest: String,
    /// The installed version it started from.
    pub from: String,
}

/// The updates the watcher has already run, by CLI name.
pub type AutoUpdateMemo = BTreeMap<String, AutoUpdateAttempt>;

/// Whether this row is the one an earlier attempt was already made for and nothing has moved since. Both halves must match: aiming at the same `latest`,
/// and starting from the same installed version.
fn already_tried(attempt: Option<&AutoUpdateAttempt>, row: &ToolVersionRow) -> bool {
    attempt.is_some_and(|attempt| {
        Some(attempt.latest.as_str()) == row.latest.as_deref() && Some(attempt.from.as_str()) == row.version.as_deref()
    })
}

/// Which CLIs to update automatically, in the order of `rows`.
///
/// A CLI qualifies when it stands **exactly** `Behind`, not merely different (which is why this asks `standing` rather than `is_behind`). On top of that,
/// the attempt already made must not describe where it stands now: once per (`latest`, the installed version it started from). Upstream moving arms
/// another attempt, and so does the installed version moving.
///
/// Limiting the attempts is still the point. An update can run, exit 0 and leave the version where it was (an installer that failed quietly, or a
/// distribution that never catches up with the release). The row stays `Behind`, and without the memo that is an install every tick until the release
/// API's hourly limit is gone. Both halves of the memo match in that case, so it is not retried.
///
/// Remembering the version it started from, rather than only the target, is what 2026-09-18 cost: `codex update` resolved 0.155.0 two minutes after GitHub
/// published 0.155.1 (the distribution had not caught up) and exited 0. The target was remembered, 0.154.0 → 0.155.0 was nobody's business, and ten
/// hours passed without a second attempt. A version that moved but fell short now buys exactly one more, which is enough, because the next attempt
/// records where it landed.
pub fn tools_to_auto_update(rows: &[ToolVersionRow], attempted: &AutoUpdateMemo) -> Vec<String> {
    rows.iter()
        .filter(|row| {
            standing(row.version.as_deref(), row.latest.as_deref()) == Standing::Behind
                && !already_tried(attempted.get(&row.name), row)
        })
        .map(|row| row.name.clone())
        .collect()
}

/// How long to wait after a 403 or 429 whose reset time could not be read.
const DEFAULT_BACKOFF_MS: i64 = 30 * 60_000;

/// When it is allowed to ask GitHub again: `x-ratelimit-reset` (epoch seconds) if it is in the future, else `retry-after` (seconds from now) if it is
/// above zero, else `DEFAULT_BACKOFF_MS` from now. The values are the header texts, or None when the header is absent.
pub fn backoff_until_ms(ratelimit_reset: Option<&str>, retry_after: Option<&str>, now_ms: i64) -> i64 {
    let number = |text: Option<&str>| {
        text.and_then(|text| text.trim().parse::<f64>().ok())
            .filter(|n| n.is_finite())
    };
    if let Some(reset) = number(ratelimit_reset) {
        let reset_ms = (reset * 1000.0) as i64;
        if reset_ms > now_ms {
            return reset_ms;
        }
    }
    if let Some(seconds) = number(retry_after).filter(|seconds| *seconds > 0.0) {
        return now_ms + (seconds * 1000.0) as i64;
    }
    now_ms + DEFAULT_BACKOFF_MS
}

/// The API that a GitHub token may be sent to: `https://api.github.com`, or an address on this machine (`http://127.0.0.1…`, `http://[::1]…`, which is
/// how the tests stand in for GitHub). `[watch] github_api` comes from the repository's own settings, so a token must not follow it to any other host: a
/// repository could otherwise name its own server there and collect the token of whoever runs the check.
pub fn token_allowed(api: &str) -> bool {
    let api = api.trim().trim_end_matches('/');
    if api == "https://api.github.com" {
        return true;
    }
    let Some(rest) = api.strip_prefix("http://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // The host is what is left of the optional `:port`, and an authority that carries user information (`127.0.0.1@elsewhere`) is not this machine.
    if authority.contains('@') {
        return false;
    }
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.chars().all(|ch| ch.is_ascii_digit()) => host,
        _ => authority,
    };
    matches!(host, "127.0.0.1" | "[::1]")
}

/// The token to send: the environment variable `GITHUB_TOKEN` when it holds something, otherwise what `gh auth token` printed (`from_gh` runs only then).
/// Both are trimmed; empty is none.
pub fn pick_token(from_env: Option<&str>, from_gh: impl FnOnce() -> Option<String>) -> Option<String> {
    let clean = |text: &str| Some(text.trim().to_string()).filter(|text| !text.is_empty());
    from_env
        .and_then(clean)
        .or_else(|| from_gh().as_deref().and_then(clean))
}

/// The tag of a `releases/latest` body, as a version. None when the body is not JSON or has no tag that holds a version.
pub fn latest_from_release(body: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    parsed
        .get("tag_name")
        .and_then(Value::as_str)
        .and_then(parse_tool_version)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::tool_row;

    #[test]
    fn a_version_is_dug_out_of_the_output_or_the_tag() {
        // Passing examples: the forms the CLIs print and the tags the repositories use. Failing examples: output without a version.
        for (output, want) in [
            ("2.1.236 (Claude Code)\n", Some("2.1.236")),
            ("codex-cli 0.147.0\n", Some("0.147.0")),
            ("v2.1.237", Some("2.1.237")),
            ("rust-v0.148.0", Some("0.148.0")),
            ("rust-v0.149.0-alpha.3", Some("0.149.0-alpha.3")),
            ("tool 1.0.0+build.7 extra", Some("1.0.0+build.7")),
            ("no version here", None),
            ("", None),
            ("7", None),
            // Failing: a dot with no digit after it. Passing: the digits before it are still a version, and a later one is found.
            ("1.", None),
            ("1.2.", Some("1.2")),
            ("a1b 3.4.x 5.6", Some("3.4")),
            ("1.2-", Some("1.2")),
            ("1.2-rc.1+b-2 z", Some("1.2-rc.1")),
        ] {
            assert_eq!(parse_tool_version(output).as_deref(), want, "{output:?}");
        }
    }

    fn walk(text: &mut String, depth: usize, alphabet: &[char], pattern: &regex::Regex, count: &mut usize) {
        assert_eq!(
            find_version(text),
            pattern.find(text).map(|found| found.as_str()),
            "{text:?}"
        );
        *count += 1;
        if depth == 0 {
            return;
        }
        for c in alphabet {
            text.push(*c);
            walk(text, depth - 1, alphabet, pattern, count);
            text.pop();
        }
    }

    /// The hand scan gives the same answer as the pattern it replaced, on every string of up to 7 characters over an alphabet that has each kind of character the pattern tells apart.
    #[test]
    fn the_scan_by_hand_agrees_with_the_pattern_it_replaced() {
        let pattern = regex::Regex::new(r"\d+\.\d+(?:\.\d+)*(?:[-+][0-9A-Za-z.-]+)?").unwrap();
        let alphabet = ['1', '.', '-', '+', 'a', ' '];
        let mut text = String::new();
        let mut count = 0usize;
        walk(&mut text, 7, &alphabet, &pattern, &mut count);
        assert!(count > 100_000);
    }

    fn order(a: &str, b: &str) -> Option<Ordering> {
        compare_versions(a, b)
    }

    #[test]
    fn versions_are_ranked_by_number_not_by_text() {
        use Ordering::{Equal, Greater, Less};
        for (a, b, want) in [
            ("0.9.0", "0.10.0", Some(Less)),
            ("0.10.0", "0.9.0", Some(Greater)),
            ("2.1.236", "2.1.236", Some(Equal)),
            // Build metadata is ignored, and a missing place is zero.
            ("1.0.0+build.7", "1.0.0", Some(Equal)),
            ("1.0.0+a", "1.0.0+b", Some(Equal)),
            ("1.0", "1.0.0", Some(Equal)),
            ("1", "1.0.0", Some(Equal)),
            ("1.0.1", "1.0", Some(Greater)),
            // Prereleases: below the release, numeric below text, fewer identifiers below more.
            ("1.0.0-alpha.3", "1.0.0", Some(Less)),
            ("1.0.0", "1.0.0-alpha.3", Some(Greater)),
            ("1.0.0-alpha", "1.0.0-alpha.1", Some(Less)),
            ("1.0.0-alpha.2", "1.0.0-alpha.10", Some(Less)),
            ("1.0.0-1", "1.0.0-alpha", Some(Less)),
            ("1.0.0-alpha", "1.0.0-beta", Some(Less)),
            ("0.156.0-alpha.7", "0.155.1", Some(Greater)),
            // Failing examples: what is not wholly a version cannot be ranked.
            ("latest", "1.0.0", None),
            ("1.0.0", "", None),
            ("1.0.0 (Claude Code)", "1.0.0", None),
            ("v1.0.0", "1.0.0", None),
            ("1..0", "1.0.0", None),
            ("1.0.0-", "1.0.0", None),
            ("1.0.0+", "1.0.0", None),
        ] {
            assert_eq!(order(a, b), want, "{a} vs {b}");
        }
    }

    #[test]
    fn the_standing_of_every_pair_of_readings() {
        for (version, latest, want) in [
            (None, Some("1.0.0"), Standing::Unknown),
            (Some("1.0.0"), None, Standing::Unknown),
            (None, None, Standing::Unknown),
            (Some("0.9.0"), Some("0.10.0"), Standing::Behind),
            (Some("2.1.236"), Some("2.1.236"), Standing::Current),
            (Some("1.0.0+build"), Some("1.0.0"), Standing::Current),
            (Some("0.156.0-alpha.7"), Some("0.155.1"), Standing::Ahead),
            (Some("1.0.0-alpha"), Some("1.0.0"), Standing::Behind),
            // Not versions: equal text is current, different text cannot be ranked.
            (Some("nightly"), Some("nightly"), Standing::Current),
            (Some("nightly"), Some("1.0.0"), Standing::Unrankable),
        ] {
            assert_eq!(standing(version, latest), want, "{version:?} vs {latest:?}");
        }
        // The screen points at a difference nothing can rank, and at nothing else that is not behind.
        assert!(is_behind(&tool_row("t", Some("0.9.0"), Some("0.10.0"))));
        assert!(is_behind(&tool_row("t", Some("nightly"), Some("1.0.0"))));
        assert!(!is_behind(&tool_row("t", Some("1.0.0"), Some("1.0.0"))));
        assert!(!is_behind(&tool_row("t", Some("1.1.0"), Some("1.0.0"))));
        assert!(!is_behind(&tool_row("t", None, Some("1.0.0"))));
    }

    fn memo(entries: &[(&str, &str, &str)]) -> AutoUpdateMemo {
        entries
            .iter()
            .map(|(name, latest, from)| {
                (
                    name.to_string(),
                    AutoUpdateAttempt {
                        latest: latest.to_string(),
                        from: from.to_string(),
                    },
                )
            })
            .collect()
    }

    fn rows(entries: &[(&str, Option<&str>, Option<&str>)]) -> Vec<ToolVersionRow> {
        entries
            .iter()
            .map(|(name, version, latest)| tool_row(name, *version, *latest))
            .collect()
    }

    #[test]
    fn only_a_strictly_behind_cli_without_a_matching_memo_is_updated() {
        let candidates = rows(&[
            ("behind", Some("1.0.0"), Some("1.1.0")),
            ("current", Some("1.1.0"), Some("1.1.0")),
            ("ahead", Some("1.2.0-alpha.1"), Some("1.1.0")),
            ("unrankable", Some("nightly"), Some("1.1.0")),
            ("unknown", None, Some("1.1.0")),
            ("no-latest", Some("1.0.0"), None),
        ]);
        // Passing example: with an empty memo only the strictly behind one qualifies.
        assert_eq!(tools_to_auto_update(&candidates, &AutoUpdateMemo::new()), ["behind"]);
        // Failing example: the same (latest, from) is not tried again, even though the row is still behind.
        assert!(tools_to_auto_update(&candidates, &memo(&[("behind", "1.1.0", "1.0.0")])).is_empty());
        // Upstream moved (a newer release), or the installed version moved: another attempt.
        assert_eq!(
            tools_to_auto_update(&candidates, &memo(&[("behind", "1.0.5", "1.0.0")])),
            ["behind"]
        );
        assert_eq!(
            tools_to_auto_update(&candidates, &memo(&[("behind", "1.1.0", "0.9.0")])),
            ["behind"]
        );
        // The memo of another CLI says nothing about this one.
        assert_eq!(
            tools_to_auto_update(&candidates, &memo(&[("other", "1.1.0", "1.0.0")])),
            ["behind"]
        );
    }

    #[test]
    fn a_version_that_moved_but_fell_short_buys_exactly_one_more_attempt() {
        // The measured case (2026-09-18): `codex update` landed on 0.155.0 while 0.155.1 was out. The memo says {latest 0.155.1, from 0.154.0}; now the
        // installed version is 0.155.0, so the pair differs and another attempt is due. After that attempt the memo is {0.155.1, 0.155.0}, and a
        // run that lands on 0.155.0 again is not retried.
        let fell_short = rows(&[("codex", Some("0.155.0"), Some("0.155.1"))]);
        assert_eq!(
            tools_to_auto_update(&fell_short, &memo(&[("codex", "0.155.1", "0.154.0")])),
            ["codex"]
        );
        assert!(tools_to_auto_update(&fell_short, &memo(&[("codex", "0.155.1", "0.155.0")])).is_empty());
        // Failing example (the old, target-only memo would have stopped here): the target alone matching is not enough to skip.
        assert!(!tools_to_auto_update(&fell_short, &memo(&[("codex", "0.155.1", "0.154.0")])).is_empty());
    }

    #[test]
    fn the_back_off_ends_at_the_reset_then_the_retry_after_then_thirty_minutes() {
        let now = 1_000_000_000_000_i64;
        let future = (now / 1000 + 120).to_string();
        let past = (now / 1000 - 5).to_string();
        // Passing examples: x-ratelimit-reset in the future wins over retry-after.
        assert_eq!(backoff_until_ms(Some(&future), Some("10"), now), now + 120_000);
        assert_eq!(backoff_until_ms(Some(&future), None, now), now + 120_000);
        // A reset in the past, or unreadable, falls to retry-after.
        assert_eq!(backoff_until_ms(Some(&past), Some("10"), now), now + 10_000);
        assert_eq!(backoff_until_ms(Some("soon"), Some("10"), now), now + 10_000);
        assert_eq!(backoff_until_ms(None, Some("10"), now), now + 10_000);
        // Failing examples: no usable header at all, or retry-after of zero or less, is thirty minutes.
        assert_eq!(backoff_until_ms(None, None, now), now + DEFAULT_BACKOFF_MS);
        assert_eq!(backoff_until_ms(Some(&past), Some("0"), now), now + DEFAULT_BACKOFF_MS);
        assert_eq!(backoff_until_ms(Some(&past), Some("-3"), now), now + DEFAULT_BACKOFF_MS);
        assert_eq!(backoff_until_ms(Some("x"), Some("y"), now), now + DEFAULT_BACKOFF_MS);
        assert_eq!(DEFAULT_BACKOFF_MS, 1_800_000);
    }

    #[test]
    fn a_token_goes_only_to_github_or_to_this_machine() {
        // Passing examples: GitHub's own API (with or without a trailing slash), and addresses on this machine over http.
        for api in [
            "https://api.github.com",
            "https://api.github.com/",
            "http://127.0.0.1:8080",
            "http://127.0.0.1",
            "http://[::1]:9",
        ] {
            assert!(token_allowed(api), "{api}");
        }
        // Failing examples: any other host, plain http to GitHub, a host that only starts like an allowed one, and user information that hides another host.
        for api in [
            "https://github.example.com/api/v3",
            "http://api.github.com",
            "https://api.github.com.evil.example",
            "https://api.github.com@evil.example",
            "http://127.0.0.1@evil.example",
            "http://127.0.0.1.evil.example",
            "http://localhost:8080",
            "ftp://127.0.0.1",
            "",
        ] {
            assert!(!token_allowed(api), "{api}");
        }
    }

    #[test]
    fn the_token_comes_from_the_environment_then_from_gh() {
        let gh = || Some("from-gh\n".to_string());
        assert_eq!(pick_token(Some(" from-env \n"), gh).as_deref(), Some("from-env"));
        // The environment variable empty or absent falls to gh, and gh is not run when the variable is enough.
        assert_eq!(pick_token(Some("  "), gh).as_deref(), Some("from-gh"));
        assert_eq!(pick_token(None, gh).as_deref(), Some("from-gh"));
        assert_eq!(
            pick_token(Some("x"), || panic!("gh must not run")).as_deref(),
            Some("x")
        );
        // Failing examples: nothing from either, or only blanks, is no token.
        assert_eq!(pick_token(None, || None), None);
        assert_eq!(pick_token(Some(""), || Some("\n".to_string())), None);
    }

    #[test]
    fn the_latest_version_comes_from_the_tag_of_the_release() {
        assert_eq!(
            latest_from_release(r#"{"tag_name":"v2.1.237"}"#).as_deref(),
            Some("2.1.237")
        );
        assert_eq!(
            latest_from_release(r#"{"tag_name":"rust-v0.148.0","name":"x"}"#).as_deref(),
            Some("0.148.0")
        );
        for body in ["{}", r#"{"tag_name":7}"#, r#"{"tag_name":"nightly"}"#, "not json", ""] {
            assert_eq!(latest_from_release(body), None, "{body:?}");
        }
    }
}
