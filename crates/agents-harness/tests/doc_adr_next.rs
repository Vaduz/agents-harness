//! Decision table for the next ADR number (`harness adr-next`)
//! (→ docs/decisions/docs-checks.md#doc-の出力は文面終了コード--json-の形を判定表で固定する).
//!
//! The reservation location is built from the SHA of the repository's first commit and the identity of origin, so
//! clones of the same repository see the same location, and repositories with a different origin see a different
//! location even when the first commit is the same
//! (→ docs/decisions/docs-checks.md#adr-の番号の予約の置き場は-origin-の識別も鍵にする). The temporary directory is pointed with
//! TMPDIR into this decision table's temporary directory (so no reservation is left in the OS temporary directory).

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Scratch, bare_path, git, run_isolated, text, write};

const PLACE_LINE: &str = "予約のディレクトリ: ";

fn new_repo(path: &Path, commit: bool, body: &str) -> PathBuf {
    fs::create_dir_all(path).expect("clone");
    git(path, &["init", "-q", "."]);
    if commit {
        write(path, "a.txt", body);
        git(path, &["add", "--", "a.txt"]);
        git(
            path,
            &[
                "-c",
                "user.email=cases@example.invalid",
                "-c",
                "user.name=cases",
                "commit",
                "-q",
                "-m",
                "init",
                "--",
                "a.txt",
            ],
        );
    }
    path.to_path_buf()
}

fn env_for(scratch: &Scratch) -> Vec<(&'static str, String)> {
    vec![
        ("HOME", scratch.path.display().to_string()),
        ("PATH", bare_path(&scratch.path)),
        ("TMPDIR", scratch.path.join("os-tmp").display().to_string()),
    ]
}

/// Runs `--list` in that clone and returns the reservation location.
fn place(repo: &Path, scratch: &Scratch) -> String {
    let done = run_isolated(repo, &["adr-next", "--list"], &env_for(scratch));
    text(&done.stdout)
        .lines()
        .find_map(|line| line.strip_prefix(PLACE_LINE).map(|rest| rest.trim().to_string()))
        .unwrap_or_else(|| {
            panic!(
                "cannot read the directory: {}{}",
                text(&done.stdout),
                text(&done.stderr)
            )
        })
}

/// Clones `source` into `dest` and sets origin to `origin` (if empty, removes origin).
fn clone_with_origin(scratch: &Scratch, source: &Path, dest: &str, origin: &str) -> PathBuf {
    let path = scratch.path.join(dest);
    git(
        &scratch.path,
        &[
            "clone",
            "-q",
            &source.display().to_string(),
            &path.display().to_string(),
        ],
    );
    if origin.is_empty() {
        git(&path, &["remote", "remove", "origin"]);
    } else {
        git(&path, &["remote", "set-url", "origin", origin]);
    }
    path
}

fn place_name(place: &str) -> String {
    Path::new(place)
        .file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

/// `place()` with variables added to the environment of the command.
fn place_with(repo: &Path, scratch: &Scratch, extra: &[(&'static str, String)]) -> String {
    let mut env = env_for(scratch);
    env.extend(extra.iter().cloned());
    let done = run_isolated(repo, &["adr-next", "--list"], &env);
    text(&done.stdout)
        .lines()
        .find_map(|line| line.strip_prefix(PLACE_LINE).map(|rest| rest.trim().to_string()))
        .unwrap_or_else(|| {
            panic!(
                "cannot read the directory: {}{}",
                text(&done.stdout),
                text(&done.stderr)
            )
        })
}

// When origin is a local path, the git that reads origin's place must not inherit `GIT_DIR` / `GIT_INDEX_FILE` (a git hook or a shell
// that sets them): with them, git reads the clone instead of origin and the identity of origin, and so the place, changes. The pair:
// the same clone with and without the variables sees the same place; a clone whose origin is another repository still sees another.
#[test]
fn the_place_does_not_depend_on_the_git_variables_of_the_environment() {
    let scratch = Scratch::new("adr-next-git-env");
    let origin = new_repo(&scratch.path.join("origin"), true, "one\n");
    let clone = clone_with_origin(&scratch, &origin, "clone", &origin.display().to_string());
    let elsewhere_origin = new_repo(&scratch.path.join("elsewhere-origin"), true, "one\n");
    let elsewhere = clone_with_origin(&scratch, &origin, "elsewhere", &elsewhere_origin.display().to_string());
    let git_dir = clone.join(".git");
    let variables = [
        ("GIT_DIR", git_dir.display().to_string()),
        ("GIT_INDEX_FILE", git_dir.join("index").display().to_string()),
    ];

    let plain = place(&clone, &scratch);
    assert_eq!(
        place_with(&clone, &scratch, &variables),
        plain,
        "the directory of a clone whose origin is a local path changes with whether GIT_DIR and GIT_INDEX_FILE are set"
    );
    // The place is origin's (the identity is origin's common directory), as the clone of the clone that has the same origin sees.
    let sibling = clone_with_origin(&scratch, &origin, "sibling", &origin.display().to_string());
    assert_eq!(place_with(&sibling, &scratch, &[]), plain);
    // An origin that is another repository still separates the place, with the variables too.
    let elsewhere_variables = [
        ("GIT_DIR", elsewhere.join(".git").display().to_string()),
        ("GIT_INDEX_FILE", elsewhere.join(".git/index").display().to_string()),
    ];
    assert_ne!(place_with(&elsewhere, &scratch, &elsewhere_variables), plain);
}

#[test]
fn origin_separates_places() {
    let scratch = Scratch::new("adr-next-origin");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("os-tmp");
    let template = new_repo(&scratch.path.join("template"), true, "a\n");
    let derived = clone_with_origin(&scratch, &template, "derived", "git@example.invalid:owner/derived.git");
    let derived_https = clone_with_origin(&scratch, &template, "derived2", "https://example.invalid/Owner/derived");
    let derived_alias = clone_with_origin(&scratch, &template, "derived3", "ex:owner/derived.git");
    git(&derived_alias, &["config", "url.git@example.invalid:.insteadOf", "ex:"]);
    let other = clone_with_origin(&scratch, &template, "other", "git@example.invalid:owner/other.git");
    let standalone = clone_with_origin(&scratch, &template, "standalone", "");
    let looped = clone_with_origin(&scratch, &template, "loop-a", "");
    let looped_back = clone_with_origin(&scratch, &template, "loop-b", &looped.display().to_string());
    git(
        &looped,
        &["remote", "add", "origin", &looped_back.display().to_string()],
    );

    let at = |repo: &Path| place(repo, &scratch);
    // 1. Two clones with the same first commit but different origins see different locations (repositories created
    // from a template).
    assert_ne!(
        at(&derived),
        at(&other),
        "clones with different origins see the same directory"
    );
    // 2. Two clones with the same origin see the same location even if the URL form differs (ssh form vs https form, a
    // trailing .git, upper case).
    assert_eq!(
        at(&derived),
        at(&derived_https),
        "the same origin in ssh form and https form sees different directories"
    );
    // 3. An origin written with insteadOf sees the same location through the expanded URL.
    assert_eq!(
        at(&derived),
        at(&derived_alias),
        "an origin written with insteadOf sees a different directory"
    );
    // 4. A different repository with the same first commit but no origin sees a location different from the original
    // repository's.
    assert_ne!(
        at(&standalone),
        at(&template),
        "another repository without origin sees the same directory"
    );
    assert_ne!(
        at(&standalone),
        at(&derived),
        "a clone without origin and a clone with origin see the same directory"
    );
    // 5. Even for two clones whose origins point at each other, following stops and a location is produced.
    assert!(place_name(&at(&looped)).starts_with("adr-numbers-"));
    // 6. The location's name is the pair of the first commit and the origin's identity.
    let shape = regex::Regex::new(r"^adr-numbers-[0-9a-f]{12}-[0-9a-f]{12}$").unwrap();
    assert!(
        shape.is_match(&place_name(&at(&derived))),
        "form of the directory name: {}",
        at(&derived)
    );
    // 7. Two clones with different origins have separate number sequences. Reserving in one does not advance the other's
    // next number.
    let reserve = |repo: &Path| {
        let done = run_isolated(repo, &["adr-next", "topic"], &env_for(&scratch));
        assert!(done.status.success(), "the reservation failed: {}", text(&done.stderr));
        text(&done.stdout).trim().to_string()
    };
    assert_eq!(reserve(&derived), "docs/adr/0001-topic.md");
    assert_eq!(
        reserve(&other),
        "docs/adr/0001-topic.md",
        "clones with different origins share the number sequence"
    );
    assert_eq!(
        reserve(&derived_https),
        "docs/adr/0002-topic.md",
        "clones with the same origin do not share the number sequence"
    );
}

#[test]
fn reservation_place_and_concurrency() {
    let scratch = Scratch::new("adr-next");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("os-tmp");
    let first = new_repo(&scratch.path.join("project"), true, "a\n");
    let second = scratch.path.join("project2");
    git(
        &scratch.path,
        &[
            "clone",
            "-q",
            &first.display().to_string(),
            &second.display().to_string(),
        ],
    );
    let other = new_repo(&scratch.path.join("elsewhere"), true, "別の履歴\n");
    let empty = new_repo(&scratch.path.join("empty-tree"), false, "");
    let third = scratch.path.join("project3");
    git(
        &scratch.path,
        &[
            "clone",
            "-q",
            &second.display().to_string(),
            &third.display().to_string(),
        ],
    );
    let places: Vec<String> = [&first, &second, &other, &empty, &third]
        .iter()
        .map(|repo| place(repo, &scratch))
        .collect();
    let name = |place: &str| place_name(place);

    // 1. Two clones with different names (same history) see the same location. The location is not built from the
    // clone's directory name. A clone with no origin (project) and a clone that has that clone as its origin (project2)
    // end up at the same location by following origin. A clone of a clone (project3) is the same.
    assert_eq!(
        places[0], places[1],
        "clones with the same history see different directories"
    );
    assert_eq!(places[0], places[4], "a clone of a clone sees a different directory");
    assert!(
        !name(&places[0]).starts_with("project"),
        "the directory is named after the clone directory: {}",
        places[0]
    );
    // 2. Clones with different histories see different locations.
    assert_ne!(
        places[2], places[0],
        "clones with different histories see the same directory"
    );
    // 3. A clone with no commit builds the location from the directory name.
    assert_eq!(name(&places[3]), "empty-tree-adr-numbers");

    // 4. Even when reserving from 2 clones at the same time, the numbers do not overlap.
    let runs: Vec<_> = [&first, &second, &first, &second]
        .iter()
        .enumerate()
        .map(|(index, repo)| {
            let mut command = Command::new(common::bin());
            command
                .args(["adr-next", &format!("topic-{index}")])
                .current_dir(repo)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .env_clear()
                .envs(crate::common::profile_env())
                .env(common::LANG_ENV, common::LANG_JA)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null");
            for (key, value) in env_for(&scratch) {
                command.env(key, value);
            }
            command.spawn().expect("cannot start")
        })
        .collect();
    let mut numbers = Vec::new();
    for run in runs {
        let done = run.wait_with_output().expect("cannot wait");
        assert!(done.status.success(), "the reservation failed: {}", text(&done.stderr));
        let out = text(&done.stdout);
        numbers.push(name(out.trim()).chars().take(4).collect::<String>());
    }
    let mut unique = numbers.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(
        unique.len(),
        numbers.len(),
        "numbers taken at the same time from 2 clones collided: {numbers:?}"
    );
}

/// The numbers `--list` shows as reserved (the part after the label, trimmed).
fn reserved_line(repo: &Path, scratch: &Scratch) -> String {
    let done = run_isolated(repo, &["adr-next", "--list"], &env_for(scratch));
    text(&done.stdout)
        .lines()
        .find_map(|line| {
            line.strip_prefix("予約されている番号: ")
                .map(|rest| rest.trim().to_string())
        })
        .unwrap_or_else(|| {
            panic!(
                "cannot read the reservation line: {}{}",
                text(&done.stdout),
                text(&done.stderr)
            )
        })
}

// A slug that is not in kebab-case is refused without reserving a number, and the message does not carry the name of
// a Python exception. A slug in the right form reserves one number
// (→ docs/decisions/docs-checks.md#adr-next-は形の違う-slug-で番号を予約せず断りの文に-python-の例外の名前を付けない).
#[test]
fn a_slug_of_the_wrong_form_is_refused_without_a_reservation() {
    let scratch = Scratch::new("adr-next-bad-slug");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("os-tmp");
    let repo = new_repo(&scratch.path.join("project"), true, "a\n");
    let none = reserved_line(&repo, &scratch);
    assert_eq!(none, "（無し）", "a reservation exists before the trial");

    for slug in ["Bad Slug", "../x", "UPPER", "a--b", ""] {
        let done = run_isolated(&repo, &["adr-next", slug], &env_for(&scratch));
        assert_eq!(done.status.code(), Some(2), "{slug:?}: {}", text(&done.stderr));
        let said = text(&done.stderr);
        assert!(said.contains("kebab-case"), "{slug:?}: {said}");
        assert!(!said.contains("ValueError"), "{slug:?}: {said}");
        assert_eq!(text(&done.stdout), "", "{slug:?} printed a path");
        assert_eq!(reserved_line(&repo, &scratch), none, "{slug:?} left a reservation");
    }

    let done = run_isolated(&repo, &["adr-next", "ok-slug"], &env_for(&scratch));
    assert!(done.status.success(), "{}", text(&done.stderr));
    assert_eq!(text(&done.stdout).trim(), "docs/adr/0001-ok-slug.md");
    assert_eq!(
        reserved_line(&repo, &scratch),
        "0001",
        "a valid slug does not add exactly one reservation"
    );
}

// A `--release` value that is not an integer is refused with a message that does not carry the name of a Python
// exception, and the reservation stays as it was.
#[test]
fn a_release_value_that_is_not_an_integer_is_refused_without_an_exception_name() {
    let scratch = Scratch::new("adr-next-bad-release");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("os-tmp");
    let repo = new_repo(&scratch.path.join("project"), true, "a\n");
    let reserved = run_isolated(&repo, &["adr-next", "topic"], &env_for(&scratch));
    assert!(reserved.status.success(), "{}", text(&reserved.stderr));
    let before = reserved_line(&repo, &scratch);

    let done = run_isolated(&repo, &["adr-next", "--release", "abc"], &env_for(&scratch));
    assert_eq!(done.status.code(), Some(2));
    let said = text(&done.stderr);
    assert!(said.contains("'abc'"), "{said}");
    assert!(!said.contains("ValueError"), "{said}");
    assert_eq!(reserved_line(&repo, &scratch), before);
}

// The refusal of a `--release` value that is not an integer follows the display language, and does not carry the text of
// Python's `int()` in either language.
#[test]
fn a_release_value_that_is_not_an_integer_is_refused_in_the_display_language() {
    let scratch = Scratch::new("adr-next-bad-release-lang");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("os-tmp");
    let repo = new_repo(&scratch.path.join("project"), true, "a\n");
    for (lang, want) in [
        ("ja", "--release の値が整数でない: 'abc'"),
        ("en", "the value of --release is not an integer: 'abc'"),
    ] {
        let mut env = env_for(&scratch);
        env.push(("AGENTS_HARNESS_LANG", lang.to_string()));
        let done = run_isolated(&repo, &["adr-next", "--release", "abc"], &env);
        assert_eq!(done.status.code(), Some(2), "{lang}");
        let said = text(&done.stderr);
        assert!(said.contains(want), "{lang}: {said}");
        assert!(!said.contains("invalid literal"), "{lang}: {said}");
    }
}

// --- The numbers that a duplicate arises from, and the ones the next number now avoids -----------------------------

/// Commits `rel` with `body` in `repo` and pushes it to origin.
fn commit_and_push(repo: &Path, rel: &str, body: &str) {
    write(repo, rel, body);
    git(repo, &["add", "--", rel]);
    git(
        repo,
        &[
            "-c",
            "user.email=cases@example.invalid",
            "-c",
            "user.name=cases",
            "commit",
            "-q",
            "-m",
            "adr",
            "--",
            rel,
        ],
    );
    git(repo, &["push", "-q", "origin", "HEAD"]);
}

/// The path printed by `adr-next topic` in `repo`, with the temporary directory `tmp` of that session.
fn reserve_in(repo: &Path, scratch: &Scratch, tmp: &str) -> String {
    let mut env = env_for(scratch);
    env.retain(|(key, _)| *key != "TMPDIR");
    env.push(("TMPDIR", scratch.path.join(tmp).display().to_string()));
    fs::create_dir_all(scratch.path.join(tmp)).expect("tmp");
    let done = run_isolated(repo, &["adr-next", "topic"], &env);
    assert!(done.status.success(), "the reservation failed: {}", text(&done.stderr));
    text(&done.stdout).trim().to_string()
}

/// Two clones of one origin. The forms in which the same number is handed out twice, and the one that the next number now
/// avoids:
///
/// 1. two sessions with different `TMPDIR` do not see each other's reservations (the Codex sandbox and a Claude session
///    can differ), so both are given 0001 (not avoidable by `adr-next`; the check of `harness docs` stops it);
/// 2. a number committed and pushed by the other clone is on the default branch of origin, not on the disk of this clone,
///    and with the reservations gone (another `TMPDIR`, or cleaned) it was handed out again: now it is avoided once the
///    remote-tracking ref has it (after `git fetch`; nothing is fetched by `adr-next`).
#[test]
fn the_next_number_avoids_what_origin_has_and_a_different_tmpdir_still_collides() {
    let scratch = Scratch::new("adr-next-origin-numbers");
    let seed = new_repo(&scratch.path.join("seed"), true, "a\n");
    let bare = scratch.path.join("origin.git");
    git(
        &scratch.path,
        &[
            "clone",
            "-q",
            "--bare",
            &seed.display().to_string(),
            &bare.display().to_string(),
        ],
    );
    let clone = |name: &str| {
        let path = scratch.path.join(name);
        git(
            &scratch.path,
            &["clone", "-q", &bare.display().to_string(), &path.display().to_string()],
        );
        path
    };
    let first = clone("first");
    let second = clone("second");

    // 1. Different `TMPDIR`: both get 0001.
    assert_eq!(reserve_in(&first, &scratch, "tmp-a"), "docs/adr/0001-topic.md");
    assert_eq!(
        reserve_in(&second, &scratch, "tmp-b"),
        "docs/adr/0001-topic.md",
        "the reservation of a session with a different TMPDIR is visible (if it is, the premise of this decision table has changed)"
    );
    // The same `TMPDIR` does not collide.
    assert_eq!(reserve_in(&second, &scratch, "tmp-a"), "docs/adr/0002-topic.md");

    // 2. The first clone commits 0001 and 0002 and pushes. Before the second clone fetches, nothing shows them, so a session
    // with a new `TMPDIR` is given 0001 (the limit of a local read; this is the case the check of `harness docs` covers).
    commit_and_push(&first, "docs/adr/0001-one.md", "# ADR 0001\n\n- ステータス: 採用\n");
    commit_and_push(&first, "docs/adr/0002-two.md", "# ADR 0002\n\n- ステータス: 採用\n");
    assert_eq!(reserve_in(&second, &scratch, "tmp-c"), "docs/adr/0001-topic.md");
    // After the fetch, the number on the default branch of origin is avoided, with a `TMPDIR` that has no reservation and
    // with the work tree not updated. Even the number in a file whose name is not in the form of a slug is avoided.
    git(&second, &["fetch", "-q", "origin"]);
    assert_eq!(
        reserve_in(&second, &scratch, "tmp-d"),
        "docs/adr/0003-topic.md",
        "does not avoid the number on the default branch of the fetched origin"
    );
    commit_and_push(
        &first,
        "docs/adr/0005-Not_A_Slug.md",
        "# ADR 0005\n\n- ステータス: 採用\n",
    );
    git(&second, &["fetch", "-q", "origin"]);
    assert_eq!(reserve_in(&second, &scratch, "tmp-e"), "docs/adr/0006-topic.md");

    // `--list` shows the largest number on the default branch of origin.
    let mut env = env_for(&scratch);
    env.retain(|(key, _)| *key != "TMPDIR");
    env.push(("TMPDIR", scratch.path.join("tmp-f").display().to_string()));
    let done = run_isolated(&second, &["adr-next", "--list"], &env);
    let said = text(&done.stdout);
    assert!(said.contains("origin の既定の branch にある最大: 0005"), "{said}");
    assert!(said.contains("ディスクにある最大: （無し）"), "{said}");
}

/// Without a remote-tracking ref (no origin, or an origin that was never fetched), the next number is taken from the disk
/// and the reservations as before, and nothing fails.
#[test]
fn without_a_remote_tracking_ref_the_next_number_comes_from_the_disk_and_the_reservations() {
    let scratch = Scratch::new("adr-next-no-remote");
    let repo = new_repo(&scratch.path.join("project"), true, "a\n");
    write(&repo, "docs/adr/0007-seven.md", "# ADR 0007\n");
    assert_eq!(reserve_in(&repo, &scratch, "tmp-a"), "docs/adr/0008-topic.md");
    git(
        &repo,
        &["remote", "add", "origin", "git@example.invalid:owner/never-fetched.git"],
    );
    // Adding origin changes the reservation location (it is part of its name), so the number starts from the disk again.
    assert_eq!(reserve_in(&repo, &scratch, "tmp-a"), "docs/adr/0008-topic.md");
    assert_eq!(reserve_in(&repo, &scratch, "tmp-a"), "docs/adr/0009-topic.md");
}

/// The largest number on disk that `adr-next --list` reports for `repo` (the line `ディスクにある最大: NNNN`), with the extra
/// arguments given.
fn largest_on_disk(repo: &Path, scratch: &Scratch, extra: &[&str]) -> String {
    let mut args = vec!["adr-next", "--list"];
    args.extend_from_slice(extra);
    let done = run_isolated(repo, &args, &env_for(scratch));
    assert!(done.status.success(), "--list failed: {}", text(&done.stderr));
    text(&done.stdout)
        .lines()
        .find_map(|line| {
            line.strip_prefix("ディスクにある最大: ")
                .map(|rest| rest.trim().to_string())
        })
        .unwrap_or_else(|| panic!("cannot read the largest number: {}", text(&done.stdout)))
}

/// The place of the ADRs is `[docs] adr_dir`, and `--dir` wins over it. Pairs: with `adr_dir` written, the largest number
/// is that of the written directory (it was the one of `docs/adr/` before), the path of a new ADR is under it, and with
/// `--dir` the given directory is counted; without `adr_dir` nothing changes (`docs/adr/`).
#[test]
fn the_place_is_the_configured_adr_dir_and_dir_wins() {
    let scratch = Scratch::new("adr-next-adr-dir");
    let configured = new_repo(&scratch.path.join("configured"), true, "a\n");
    let plain = new_repo(&scratch.path.join("plain"), true, "a\n");
    for repo in [&configured, &plain] {
        write(repo, "notes/adr/0007-seven.md", "# ADR 0007\n");
        write(repo, "docs/adr/0002-two.md", "# ADR 0002\n");
    }
    write(
        &configured,
        ".config/agent-harness.toml",
        "[docs]\nadr_dir = \"notes/adr\"\n",
    );

    // Falls: the written place is counted (it counted `docs/adr/` and answered 0002).
    assert_eq!(largest_on_disk(&configured, &scratch, &[]), "0007");
    // Does not fall: no `adr_dir` written, the default place.
    assert_eq!(largest_on_disk(&plain, &scratch, &[]), "0002");
    // `--dir` wins over the written place, in both directions.
    assert_eq!(largest_on_disk(&configured, &scratch, &["--dir", "docs/adr"]), "0002");
    assert_eq!(largest_on_disk(&plain, &scratch, &["--dir", "notes/adr"]), "0007");
    // The path of a new ADR is under the written place.
    assert_eq!(reserve_in(&configured, &scratch, "tmp-a"), "notes/adr/0008-topic.md");
    assert_eq!(reserve_in(&plain, &scratch, "tmp-a"), "docs/adr/0003-topic.md");
}

// The reservation place has a name anyone can work out and sits in the temp directory, so it is used only when it is a directory itself, this user's, and closed
// for writing to others (→ docs/decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う). The pair: a link to another directory is refused and nothing
// is written behind it; a directory of this user that the group can write (made by an earlier version under umask 002) is tightened and used.
#[cfg(unix)]
#[test]
fn the_reservation_place_is_used_only_when_others_cannot_have_prepared_it() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let scratch = Scratch::new("adr-place-trust");
    fs::create_dir_all(scratch.path.join("os-tmp")).expect("tmp");
    let repo = new_repo(&scratch.path.join("repo"), true, "x");
    let place = PathBuf::from(place(&repo, &scratch));
    let victim = scratch.path.join("victim");
    fs::create_dir_all(&victim).expect("victim");
    symlink(&victim, &place).expect("link");
    for args in [
        &["adr-next", "a-slug"][..],
        &["adr-next", "--list"],
        &["adr-next", "--release", "1"],
    ] {
        let done = run_isolated(&repo, args, &env_for(&scratch));
        assert_eq!(
            done.status.code(),
            Some(1),
            "{args:?}: {}{}",
            text(&done.stdout),
            text(&done.stderr)
        );
    }
    assert_eq!(fs::read_dir(&victim).expect("victim").count(), 0);
    fs::remove_file(&place).expect("unlink");

    for (mode, after) in [(0o700, 0o700), (0o755, 0o755), (0o775, 0o755), (0o777, 0o755)] {
        let _ = fs::remove_dir_all(&place);
        fs::create_dir_all(&place).expect("place");
        fs::set_permissions(&place, fs::Permissions::from_mode(mode)).expect("mode");
        let done = run_isolated(&repo, &["adr-next", "a-slug"], &env_for(&scratch));
        assert_eq!(
            done.status.code(),
            Some(0),
            "{mode:o}: {}{}",
            text(&done.stdout),
            text(&done.stderr)
        );
        let now = fs::metadata(&place).expect("place").permissions().mode() & 0o7777;
        assert_eq!(now, after, "{mode:o}");
        assert_eq!(fs::read_dir(&place).expect("place").count(), 1, "{mode:o}");
    }
}
