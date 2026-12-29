//! Decision table for `template apply`. Deviations between expected and actual results are
//! collected per group, listed, and fail the test at the end (it does not stop at the first deviation).
//!
//! In a temporary directory, it builds the clone of a derived repository holding only the version pin file and conf.d
//! (the pinned version is this build's version), and launches `template apply` with the built binary. What it applies
//! is the real template bundled in the executable, and neither a template checkout nor a URL is passed (it applies with
//! no network). The classification of how each file is handled in full (the cases run with a temporary ledger and
//! temporary seeds) is held by the unit decision table in `src/agents/template/plan/`, and this file looks at the
//! path through the executable. It holds failing and passing examples in pairs
//! (→ src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ).
//!
//! - Empty clone: `--check` writes not a single byte (it looks inside `.git` too); applying places every unit except the
//!   node-conditional unit and creates the record. The second run writes nothing. Placing package.json makes the
//!   node-conditional unit apply.
//! - Declined units and deleted files: it starts from a clone with no record, and the second run does not place them
//!   again.
//! - "Only outdated", already incorporated, no base, and overwrite with backup, at the recorded version.
//! - A file with no base is resolved by hand and recorded with `--resolved`.
//! - Stops: the harness repository, no version pin file, a different pinned version, an unreadable record, an unknown
//!   unit, and an old verb.
//! - The delivered allow rule does not let the overwrite flag through without confirmation.
//!
//! The child's environment is closed by `run_isolated` (it does not pass `CLAUDE_PROJECT_DIR` and `GIT_*`, and does not
//! read the user's git settings). HOME is the parent of the clone, and PATH is a location holding only git. Commits in
//! the clone do not launch hooks.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::tree::snapshot;
use common::{Bundle, Scratch, bare_path, git_as, named, repo_root, run_isolated, running, text, write};

const WHO: &str = "template-cases";
const PIN: &str = ".agents/harness/harness-pin.toml";
const CONF_D: &str = common::CONF_D;
const RECORD: &str = ".config/agent-harness-template.toml";
const README: &str = "docs/directories.md";

/// Commits the whole clone (a temporary repository, so everything is enough).
fn commit(repo: &Path, message: &str) {
    git_as(repo, WHO, &["add", "--all"]);
    git_as(
        repo,
        WHO,
        &["commit", "-q", "--allow-empty", "--no-verify", "-m", message],
    );
}

/// The blob name of the content (`git hash-object`; the clone is SHA-1).
fn blob_of(repo: &Path, body: &[u8]) -> String {
    let path = repo.join(".git/blob-probe");
    fs::write(&path, body).expect("cannot write");
    let done = git_as(repo, WHO, &["hash-object", "--no-filters", ".git/blob-probe"]);
    fs::remove_file(&path).expect("cannot remove");
    text(&done.stdout).trim().to_string()
}

/// A clone in the shape of a derived repository (the version pin file, the pin in conf.d, and the settings template,
/// committed). To match the clone after `init --no-template --language ja`, it places the delivered language ja in the
/// record and the ja template that init places in the settings (`[language] repository = "ja"`). The template is the same as the
/// one init places, so the settings unit is replaced by the seed as "still init's template".
fn make_derived(scratch: &Scratch, name: &str, version: &str) -> PathBuf {
    let dst = scratch.path.join(name);
    fs::create_dir_all(&dst).expect("derived clone");
    git_as(&dst, WHO, &["init", "-q", "--object-format=sha1", "."]);
    write(&dst, PIN, "delivered = []\nlanguage = \"ja\"\n");
    write(&dst, ".config/agent-harness.toml", "[language]\nrepository = \"ja\"\n");
    let done = run_isolated(&dst, &["__config", "scaffold"], &[]);
    assert!(done.status.success(), "cannot get the template: {}", text(&done.stderr));
    write(&dst, ".config/agent-harness.toml", &text(&done.stdout));
    write(&dst, CONF_D, &common::pin_line(version));
    commit(&dst, "派生リポジトリ");
    dst.canonicalize().expect("derived clone")
}

/// Launches `template <args>` with the built binary at `cwd`. HOME is the parent of the clone, and PATH is git only.
fn run(cwd: &Path, args: &[&str]) -> Output {
    let base = cwd.parent().expect("parent of the clone");
    let mut full = vec!["template"];
    full.extend_from_slice(args);
    run_isolated(
        cwd,
        &full,
        &[("HOME", base.display().to_string()), ("PATH", bare_path(base))],
    )
}

/// The record (an empty table if there is none).
fn record(dst: &Path) -> toml::Table {
    fs::read_to_string(dst.join(RECORD)).map_or_default(|body| body.parse().expect("record TOML"))
}

fn names(table: &toml::Table, key: &str) -> Vec<String> {
    table
        .get(key)
        .and_then(|value| value.as_array())
        .map_or_default(|items| {
            items
                .iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect()
        })
}

fn recorded_blob(table: &toml::Table, rel: &str) -> Option<String> {
    table
        .get("files")
        .and_then(|files| files.get(rel))
        .and_then(|blob| blob.as_str())
        .map(str::to_string)
}

/// Today's date (local time; asked of `date`).
fn today() -> String {
    let done = Command::new("date").arg("+%Y-%m-%d").output().expect("date");
    text(&done.stdout).trim().to_string()
}

fn said(done: &Output) -> String {
    format!(
        "exit code {:?}\n{}{}",
        done.status.code(),
        text(&done.stdout),
        text(&done.stderr)
    )
}

/// The paths staged now (`git diff --cached --name-only`; sorted).
fn staged(repo: &Path) -> Vec<String> {
    let done = git_as(repo, WHO, &["diff", "--cached", "--name-only"]);
    let mut paths: Vec<String> = text(&done.stdout).lines().map(str::to_string).collect();
    paths.sort();
    paths
}

/// The paths changed in the working tree and not staged (`git diff --name-only`; sorted).
fn unstaged(repo: &Path) -> Vec<String> {
    let done = git_as(repo, WHO, &["diff", "--name-only"]);
    let mut paths: Vec<String> = text(&done.stdout).lines().map(str::to_string).collect();
    paths.sort();
    paths
}

/// The untracked paths (not ignored; sorted).
fn untracked(repo: &Path) -> Vec<String> {
    let done = git_as(repo, WHO, &["ls-files", "--others", "--exclude-standard"]);
    let mut paths: Vec<String> = text(&done.stdout).lines().map(str::to_string).collect();
    paths.sort();
    paths
}

/// Collects deviations.
struct Checks {
    group: &'static str,
    failures: Vec<String>,
}

impl Checks {
    fn new(group: &'static str) -> Checks {
        Checks {
            group,
            failures: Vec::new(),
        }
    }

    fn check(&mut self, ok: bool, failure: impl FnOnce() -> String) {
        if !ok {
            self.failures.push(format!("  {}", failure()));
        }
    }

    fn done(self) {
        assert!(
            self.failures.is_empty(),
            "{}: {} mismatches\n{}",
            self.group,
            self.failures.len(),
            self.failures.join("\n")
        );
    }
}

// --- Empty clone ------------------------------------------------------------------------------------

#[test]
fn empty_tree_gets_every_unit_once() {
    let scratch = Scratch::new("template-empty");
    let mut c = Checks::new("empty clone");
    let bundle = Bundle::read();
    let node = bundle.node_files();
    let dst = make_derived(&scratch, "derived", &running());
    let before = snapshot(&dst);
    // Passing example: --check prints the list, ends with 1, and writes not a single byte of the clone or of the inside
    // of .git.
    let done = run(&dst, &["apply", "--check"]);
    let out = text(&done.stdout);
    c.check(
        done.status.code() == Some(1)
            && out.starts_with(&format!(
                "これから触るもの（template apply。同梱のテンプレート: {}。単位はまとめて適用するファイルのグループ）\n",
                running()
            ))
            && out.contains(&format!("    置く: {README}\n"))
            && out.contains(&format!("  記録（{RECORD}）: 作る\n"))
            && out.ends_with("\n--check なので何も書いていない。\n"),
        || {
            format!(
                "--check on an empty clone does not print the list and exit with 1: {}",
                said(&done)
            )
        },
    );
    c.check(snapshot(&dst) == before, || {
        "--check wrote to the clone or inside .git".to_string()
    });
    // When applied, all seeds except the node-conditional unit are placed with the bundled content.
    let done = run(&dst, &["apply"]);
    c.check(done.status.code() == Some(0), || {
        format!("cannot apply: {}", said(&done))
    });
    for (rel, body) in &bundle.files {
        let have = fs::read(dst.join(rel)).ok();
        if node.contains(rel) {
            c.check(have.is_none(), || format!("placed {rel} in a clone without Node"));
        } else if rel == "README.md" {
            // The README gets the name of the project (here the name of the directory, as the clone has no remote).
            c.check(have.as_deref() == Some(named(body, "derived").as_slice()), || {
                format!(
                    "{rel} does not contain the project name: {:?}",
                    have.map(|b| String::from_utf8_lossy(&b).into_owned())
                )
            });
        } else {
            c.check(have.as_ref() == Some(body), || {
                format!("{rel} is not placed with the bundled content")
            });
        }
    }
    c.check(!node.is_empty(), || {
        "the ledger has no unit with the node condition".to_string()
    });
    let table = record(&dst);
    c.check(
        names(&table, "applied") == bundle.unit_names(false)
            && names(&table, "declined").is_empty()
            && table.get("version").and_then(|v| v.as_str()) == Some(running().as_str()),
        || format!("the record does not have the applied units: {table:?}"),
    );
    c.check(
        recorded_blob(&table, README) == Some(blob_of(&dst, &bundle.files[README])),
        || "the value for README.md in the record is not the blob name of the current bundled version".to_string(),
    );
    c.check(
        text(&done.stdout).contains("git add でステージした（") && staged(&dst).contains(&RECORD.to_string()),
        || {
            format!(
                "the `次にすること` section does not say the record was staged: {}",
                said(&done)
            )
        },
    );
    // The second run writes nothing (--check also returns 0).
    commit(&dst, "当てた");
    let after = snapshot(&dst);
    let done = run(&dst, &["apply", "--check"]);
    c.check(done.status.code() == Some(0), || {
        format!("a difference remains in the second --check: {}", said(&done))
    });
    let done = run(&dst, &["apply"]);
    c.check(
        done.status.code() == Some(0) && text(&done.stdout).ends_with("\n差は無かった。\n"),
        || format!("the second run reported a difference: {}", said(&done)),
    );
    c.check(snapshot(&dst) == after, || {
        "the second run wrote to the clone".to_string()
    });
    // Placing package.json makes the node-conditional unit apply.
    write(&dst, "package.json", "{}\n");
    let done = run(&dst, &["apply"]);
    c.check(done.status.code() == Some(0), || {
        format!("cannot apply the Node units: {}", said(&done))
    });
    for rel in &node {
        c.check(
            fs::read(dst.join(rel)).ok().as_ref() == Some(&bundle.files[rel]),
            || format!("{rel} is not placed in the clone with package.json"),
        );
    }
    c.check(names(&record(&dst), "applied").len() == bundle.units.len(), || {
        format!(
            "the record does not list the Node units among the applied units: {:?}",
            record(&dst)
        )
    });
    c.done();
}

// --- The README: the project's name once, then left alone ----------------------------------------

/// The readme unit puts the README with the name of the project only into a clone that has no README, and leaves a clone
/// that has one alone (nothing is placed or asked, and the record does not name the README). The name is the repository
/// name of `origin`, or the name of the directory when there is no `origin`.
#[test]
fn the_readme_gets_the_project_name_once_and_is_left_alone_after() {
    let scratch = Scratch::new("template-readme-name");
    let mut c = Checks::new("project name in README");
    let seed = Bundle::read().files["README.md"].clone();
    // The first line is the placeholder, and the rest is the seed's.
    c.check(seed.starts_with("# <プロジェクト名>\n".as_bytes()), || {
        "the first line of the README seed is not the placeholder heading".to_string()
    });

    // Passing example: a clone with `origin` gets the repository name of the remote, not the name of the clone.
    let dst = make_derived(&scratch, "app2", &running());
    git_as(&dst, WHO, &["remote", "add", "origin", "git@example.com:owner/app.git"]);
    let done = run(&dst, &["apply", "readme"]);
    c.check(
        done.status.code() == Some(0) && fs::read(dst.join("README.md")).ok() == Some(named(&seed, "app")),
        || {
            format!(
                "the repository name of origin is not filled into the first line of README: {}",
                said(&done)
            )
        },
    );
    // Passing example: the second run leaves the README alone (the unit is out of scope), whatever the owner wrote.
    let mine = "# 自分で書いた名前\n\n自分の説明\n";
    fs::write(dst.join("README.md"), mine).expect("cannot write");
    commit(&dst, "README を書き換えた");
    let before = snapshot(&dst);
    let done = run(&dst, &["apply", "readme"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout)
                .contains("  readme: 対象外（適用する条件に合わない: リポジトリのルートに README.md がある）\n")
            && fs::read(dst.join("README.md")).ok().as_deref() == Some(mine.as_bytes())
            && snapshot(&dst) == before,
        || {
            format!(
                "template apply after README is placed touches README or reports an error: {}",
                said(&done)
            )
        },
    );

    // Passing example: a clone without `origin` gets the name of its directory.
    let plain = make_derived(&scratch, "plain", &running());
    let done = run(&plain, &["apply", "readme"]);
    c.check(
        done.status.code() == Some(0) && fs::read(plain.join("README.md")).ok() == Some(named(&seed, "plain")),
        || {
            format!(
                "in a clone without origin, the directory name is not filled in: {}",
                said(&done)
            )
        },
    );

    // Failing examples: a clone that already has a README (GitHub puts one when it creates a repository; any name that
    // begins with README, in either case) is not touched, asked or recorded, and ends with 0.
    for existing in ["README.md", "README", "readme.rst"] {
        let name = format!("has-{}", existing.replace('.', "-"));
        let dst = make_derived(&scratch, &name, &running());
        write(&dst, existing, "# 前からある\n");
        commit(&dst, "前からある README");
        let done = run(&dst, &["apply"]);
        let table = record(&dst);
        c.check(
            done.status.code() == Some(0)
                && fs::read(dst.join(existing)).ok().as_deref() == Some("# 前からある\n".as_bytes())
                && recorded_blob(&table, "README.md").is_none()
                && !names(&table, "applied").contains(&"readme".to_string())
                && (existing == "README.md" || !dst.join("README.md").exists()),
            || {
                format!(
                    "in a clone that already has {existing}, the readme unit touched or recorded README: {}",
                    said(&done)
                )
            },
        );
        // The unit of the harness description is separate, so it is placed even though the README is left.
        c.check(dst.join("docs/harness/overview.md").is_file(), || {
            format!("in a clone that already has {existing}, the document that describes the harness is not placed")
        });
    }

    // A clone whose record names an older README that nobody has changed (the form before the README became three lines)
    // is also left alone: the long README stays, and no error is made.
    let old = make_derived(&scratch, "old-record", &running());
    let long = "# このリポジトリのエージェント運用\n\n長い説明\n";
    write(&old, "README.md", long);
    commit(&old, "前のバージョンの README");
    let done = run(&old, &["apply", "agents-md"]);
    c.check(done.status.code() == Some(0), || {
        format!("cannot create the record for the setup: {}", said(&done))
    });
    let text_of_record = fs::read_to_string(old.join(RECORD)).expect("record");
    fs::write(
        old.join(RECORD),
        format!(
            "{}\n[files]\n\"README.md\" = \"{}\"\n",
            text_of_record.split("\n[files]").next().unwrap_or("").trim_end(),
            blob_of(&old, long.as_bytes())
        ),
    )
    .expect("cannot write");
    commit(&old, "記録に README を足した");
    let done = run(&old, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && fs::read(old.join("README.md")).ok().as_deref() == Some(long.as_bytes())
            && text(&done.stdout).contains("  readme: 対象外")
            && old.join("docs/harness/overview.md").is_file(),
        || {
            format!(
                "in a clone whose record has the README of an earlier version, README was rewritten or an error was reported: {}",
                said(&done)
            )
        },
    );

    // Declining the unit: neither the README nor (since it is a separate unit) the harness description is affected the
    // other way. The README is not placed, and the description is.
    let declined = make_derived(&scratch, "declined", &running());
    let done = run(&declined, &["apply", "--decline", "readme"]);
    c.check(
        done.status.code() == Some(0)
            && !declined.join("README.md").exists()
            && declined.join("docs/harness/overview.md").is_file()
            && names(&record(&declined), "declined") == ["readme"],
        || {
            format!(
                "in a clone that declined readme, README is placed or the descriptive document is not placed: {}",
                said(&done)
            )
        },
    );
    c.done();
}

// --- Declined units and deleted files --------------------------------------------------------------

#[test]
fn declined_units_and_deleted_files_stay_away() {
    let scratch = Scratch::new("template-declined");
    let mut c = Checks::new("declined units and deleted files");
    let dst = make_derived(&scratch, "derived", &running());
    // In a clone with no record, apply while declining readme. The declined unit is not placed, and the others are
    // applied.
    let done = run(&dst, &["apply", "--decline", "directories"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("  directories: 断る（--decline。記録の declined に追加する）\n"),
        || format!("cannot apply with --decline: {}", said(&done)),
    );
    c.check(!dst.join(README).exists(), || {
        "placed README.md of the declined unit".to_string()
    });
    c.check(
        names(&record(&dst), "declined") == ["directories"]
            && !names(&record(&dst), "applied").contains(&"directories".to_string()),
        || format!("the declined unit is not in the record: {:?}", record(&dst)),
    );
    c.check(dst.join("AGENTS.md").is_file(), || {
        "a unit that was not declined is not placed".to_string()
    });
    // The derived repository deletes a file it applied and commits.
    fs::remove_file(dst.join("AGENTS.md")).expect("cannot remove");
    commit(&dst, "AGENTS.md を消した");
    let after = snapshot(&dst);
    // Second run: it does not place the declined unit or the deleted file again.
    let done = run(&dst, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("  directories: 断った（記録の declined にある。置かない）\n")
            && text(&done.stdout).ends_with("\n差は無かった。\n"),
        || {
            format!(
                "the second run placed something again or reported a difference: {}",
                said(&done)
            )
        },
    );
    c.check(snapshot(&dst) == after, || {
        "the second run wrote to the clone".to_string()
    });
    // Failing example: if the record is deleted, both the deleted file and the declined unit are placed (the record is
    // what stops the re-placement).
    fs::remove_file(dst.join(RECORD)).expect("cannot remove");
    let done = run(&dst, &["apply", "--check"]);
    c.check(
        done.status.code() == Some(1)
            && text(&done.stdout).contains(&format!("    置く: {README}\n"))
            && text(&done.stdout).contains("    置く: AGENTS.md\n"),
        || {
            format!(
                "in a clone without a record, the deleted and declined items are not listed as `置く`: {}",
                said(&done)
            )
        },
    );
    c.done();
}

/// The `.config/tmuxp.yaml` that v2.26.1 placed (the seed of the unit `tmuxp`, which the ledger has since retired).
const TMUXP_V2_26_1: &str = include_str!("fixtures/retired_seeds/tmuxp-v2.26.1.yaml");

// A record that v2.26.1 wrote still names the unit `tmuxp`, which the ledger has retired (→
// docs/decisions/restart.md#tmux-の配置はハーネスの持ち物にする). Passing examples: with the unit in `applied` (and the copy recorded) or in `declined`, `template apply
// --check` ends with 0 and says there is nothing to do, and `apply` writes nothing and does not place `.config/tmuxp.yaml` again. Failing example: that the
// retired unit is read as an unknown name and stops the run, or is placed again.
#[test]
fn a_record_that_names_the_retired_tmuxp_unit_still_works() {
    for declined in [false, true] {
        let label = if declined { "declined" } else { "applied" };
        let scratch = Scratch::new(&format!("template-retired-{label}"));
        let dst = make_derived(&scratch, "derived", &running());
        let done = run(&dst, &["apply"]);
        assert_eq!(done.status.code(), Some(0), "{label}: {}", said(&done));
        let mut table = record(&dst);
        let key = if declined { "declined" } else { "applied" };
        let mut units = names(&table, key);
        units.push("tmuxp".to_string());
        table.insert(
            key.to_string(),
            toml::Value::Array(units.into_iter().map(toml::Value::String).collect()),
        );
        if !declined {
            let blob = blob_of(&dst, TMUXP_V2_26_1.as_bytes());
            table
                .get_mut("files")
                .and_then(|files| files.as_table_mut())
                .expect("files of the record")
                .insert(".config/tmuxp.yaml".to_string(), toml::Value::String(blob));
            write(&dst, ".config/tmuxp.yaml", TMUXP_V2_26_1);
        }
        fs::write(
            dst.join(RECORD),
            toml::to_string(&table).expect("the record can be written"),
        )
        .expect("cannot write");
        commit(&dst, "v2.26.1 の記録");
        // The first run only drops the entry of the retired unit from the record (the copy stays in the repository), and says so.
        let done = run(&dst, &["apply", "--check"]);
        let out = text(&done.stdout);
        assert!(
            out.contains("記録にある単位のうち、このバージョンに無いもの（記録には残す）: tmuxp")
                && !out.contains("置く:")
                && out.contains(if declined {
                    "  記録（.config/agent-harness-template.toml）: 変わらない\n"
                } else {
                    "  記録（.config/agent-harness-template.toml）: 書き換える\n"
                })
                && out.contains("テンプレートから削除されたファイル（このリポジトリには残し、記録から外す）")
                    != declined,
            "{label}: the record that names a removed unit is not read without stopping: {}",
            said(&done)
        );
        let done = run(&dst, &["apply"]);
        assert_eq!(done.status.code(), Some(0), "{label}: {}", said(&done));
        assert_eq!(
            dst.join(".config/tmuxp.yaml").exists(),
            !declined,
            "{label}: the presence of .config/tmuxp.yaml changed"
        );
        if !declined {
            assert_eq!(
                fs::read_to_string(dst.join(".config/tmuxp.yaml")).expect("copy"),
                TMUXP_V2_26_1,
                "{label}: rewrote the copy in the derived repository"
            );
        }
        // Passing example: the second run has nothing left to do, and the file is not placed again.
        let done = run(&dst, &["apply", "--check"]);
        assert_eq!(done.status.code(), Some(0), "{label}: {}", said(&done));
        assert!(
            text(&done.stdout).contains("記録（.config/agent-harness-template.toml）: 変わらない\n"),
            "{label}: {}",
            said(&done)
        );
    }
}

// --- Only outdated, already incorporated, no base, and overwrite -----------------------------------
//
// The groups where a three-way merge applies cleanly or conflicts need the content of a past version of the template as
// the base. The real bundle has no content of past versions, so those groups are held by the unit decision table
// (temporary ledger and temporary seeds) in src/agents/template/plan/.

/// In a clone after applying (with a record), sets the record value of README.md to the blob name of `body` and places
/// `body`.
fn record_readme_as(dst: &Path, body: &[u8]) {
    let table = record(dst);
    let old = recorded_blob(&table, README).expect("README.md in the record");
    let text = fs::read_to_string(dst.join(RECORD)).expect("record");
    let line = format!("\"{README}\" = \"{old}\"");
    assert!(text.contains(&line), "{line} is not in the record: {text}");
    let replaced = text.replace(&line, &format!("\"{README}\" = \"{}\"", blob_of(dst, body)));
    fs::write(dst.join(RECORD), replaced).expect("cannot write");
    fs::write(dst.join(README), body).expect("cannot write");
}

#[test]
fn edited_files_are_kept_skipped_or_overwritten() {
    let scratch = Scratch::new("template-edited");
    let mut c = Checks::new("only outdated, already incorporated, no base, and overwrite");
    let bundle = Bundle::read();
    let theirs = bundle.files[README].clone();
    let dst = make_derived(&scratch, "derived", &running());
    let done = run(&dst, &["apply"]);
    assert_eq!(done.status.code(), Some(0), "{}", said(&done));
    commit(&dst, "当てた");

    // Passing example (already incorporated): even if it is edited after applying, nothing is written as long as the
    // template has not changed.
    let mut ours = theirs.clone();
    ours.extend_from_slice("\n派生リポジトリが足した行\n".as_bytes());
    fs::write(dst.join(README), &ours).expect("cannot write");
    let done = run(&dst, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("  directories: 変更なし\n")
            && fs::read(dst.join(README)).ok() == Some(ours.clone()),
        || format!("rewrote the hand-edited README.md: {}", said(&done)),
    );

    // Only outdated: if it is still at the recorded version (even if the content is not in the ledger), it is
    // overwritten with the current version.
    let own = b"# own\n".to_vec();
    record_readme_as(&dst, &own);
    let done = run(&dst, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains(&format!("    上書き（編集していない古いバージョン）: {README}\n"))
            && fs::read(dst.join(README)).ok() == Some(theirs.clone())
            && recorded_blob(&record(&dst), README) == Some(blob_of(&dst, &theirs)),
        || {
            format!(
                "README.md still at the recorded version is not overwritten: {}",
                said(&done)
            )
        },
    );
    // Failing example: if it differs from the recorded version by even one character, it is not read as only outdated
    // (it is treated as edited by hand; this clone's history has the current version, so it counts as already
    // incorporated and passes).
    record_readme_as(&dst, &own);
    fs::write(dst.join(README), "# own!\n").expect("cannot write");
    let done = run(&dst, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("  directories: 変更なし\n")
            && fs::read(dst.join(README)).ok().as_deref() == Some("# own!\n".as_bytes()),
        || {
            format!(
                "overwrote README.md that differs from the recorded version: {}",
                said(&done)
            )
        },
    );

    // No base: there is no base in either the record or the history. It shows the bundled current version and skips,
    // and the exit code is 1. --check is 1 and writes nothing.
    let fresh = make_derived(&scratch, "fresh", &running());
    write(&fresh, README, "# 前からある README\n");
    commit(&fresh, "前からある");
    let before = snapshot(&fresh);
    let done = run(&fresh, &["apply", "directories", "--check"]);
    c.check(
        done.status.code() == Some(1)
            && text(&done.stdout)
                .contains("  directories: エラー（適用できないファイルをスキップし、ほかは適用する）\n")
            && snapshot(&fresh) == before,
        || {
            format!(
                "--check on a clone without a base does not exit with 1, or wrote: {}",
                said(&done)
            )
        },
    );
    let done = run(&fresh, &["apply", "directories"]);
    let shown = fs::read(fresh.join(format!("tmp/{}-harness-seed-merge/{README}", today()))).ok();
    c.check(
        done.status.code() == Some(1)
            && shown == Some(theirs.clone())
            && fs::read(fresh.join(README)).ok().as_deref() == Some("# 前からある README\n".as_bytes()),
        || {
            format!(
                "does not show the current bundled version of README.md that has no base, or rewrote it: {}",
                said(&done)
            )
        },
    );
    c.check(
        text(&done.stdout).contains("--decline <単位>")
            && text(&done.stdout).contains("--overwrite <単位>")
            && text(&done.stdout).contains("--resolved <パス> で記録する"),
        || format!("the `次にすること` section lacks the ways to fix it: {}", said(&done)),
    );
    c.check(!fresh.join(RECORD).exists(), || {
        "a run with only units that could not be applied created a record".to_string()
    });

    // Overwrite: back up, then align to the bundled current version.
    let done = run(&fresh, &["apply", "directories", "--overwrite", "directories"]);
    let backup = fs::read(fresh.join(format!("tmp/{}-harness-seed-overwritten/{README}", today()))).ok();
    c.check(
        done.status.code() == Some(0)
            && fs::read(fresh.join(README)).ok() == Some(theirs.clone())
            && backup.as_deref() == Some("# 前からある README\n".as_bytes())
            && recorded_blob(&record(&fresh), README) == Some(blob_of(&fresh, &theirs)),
        || {
            format!(
                "overwrite does not back up and align to the current version: {}",
                said(&done)
            )
        },
    );
    // Failing example: if a backup from the same day exists, it skips without writing so as not to destroy the earlier
    // backup.
    fs::write(fresh.join(README), "# 2 回目\n").expect("cannot write");
    let done = run(&fresh, &["apply", "directories", "--overwrite", "directories"]);
    c.check(
        done.status.code() == Some(1)
            && fs::read(fresh.join(README)).ok().as_deref() == Some("# 2 回目\n".as_bytes())
            && text(&done.stdout).contains("退避先"),
        || format!("destroyed the earlier backup: {}", said(&done)),
    );
    // Passing example: a save of the same day with the same content as the file is what a run that stopped between the
    // save and the write leaves, so the run goes on and aligns the file (the save keeps its content).
    fs::write(fresh.join(README), "# 前からある README\n").expect("cannot write");
    let done = run(&fresh, &["apply", "directories", "--overwrite", "directories"]);
    let backup = fs::read(fresh.join(format!("tmp/{}-harness-seed-overwritten/{README}", today()))).ok();
    c.check(
        done.status.code() == Some(0)
            && fs::read(fresh.join(README)).ok() == Some(theirs.clone())
            && backup.as_deref() == Some("# 前からある README\n".as_bytes()),
        || {
            format!(
                "overwrite does not proceed when a backup with the same content as the file exists: {}",
                said(&done)
            )
        },
    );
    c.done();
}

/// A run that stops halfway (`docs` is a file, so `docs/` cannot be written) leaves the files written, writes no
/// record, and says what to do; typing it again after the cause is removed places the rest, writes the record, and
/// names the files the first run wrote in the staging line (otherwise the commit lacks files the record names).
#[test]
fn a_run_that_stops_halfway_is_typed_again_to_convergence() {
    let scratch = Scratch::new("template-stopped");
    let mut c = Checks::new("writing fails partway");
    let dst = make_derived(&scratch, "derived", &running());
    write(&dst, "docs", "ファイル\n");
    let done = run(&dst, &["apply"]);
    let err = text(&done.stderr);
    c.check(
        done.status.code() == Some(1)
            && err.contains("docs/harness を書けない")
            && err.contains("書いたファイルは戻していない")
            && err.contains("harness template apply をもう一度実行する"),
        || {
            format!(
                "the stopped run does not print the reason and what to do and exit with 1: {}",
                said(&done)
            )
        },
    );
    c.check(dst.join("AGENTS.md").is_file() && !dst.join(RECORD).exists(), || {
        "the stopped run did not keep the written files while writing no record".to_string()
    });
    // Failing example: the cause is still there, so typing it again stops again, and the record is still not written.
    let again = run(&dst, &["apply"]);
    c.check(again.status.code() == Some(1) && !dst.join(RECORD).exists(), || {
        format!(
            "rerunning with the cause still present does not stop with 1, or wrote the record: {}",
            said(&again)
        )
    });
    // Passing example: once the cause is removed, --check shows the rest, and applying places it.
    fs::remove_file(dst.join("docs")).expect("cannot remove");
    let checked = run(&dst, &["apply", "--check"]);
    c.check(
        checked.status.code() == Some(1)
            && text(&checked.stdout).contains("  agents-md: 変更なし\n")
            && text(&checked.stdout).contains("  adr: 適用する\n"),
        || {
            format!(
                "--check after removing the cause does not report the written part as `パス` and the rest as `当てる`: {}",
                said(&checked)
            )
        },
    );
    let done = run(&dst, &["apply"]);
    let out = text(&done.stdout);
    let staging = out.split("次にすること:").nth(1).unwrap_or_default();
    c.check(
        done.status.code() == Some(0) && dst.join("docs/adr/README.md").is_file() && dst.join(RECORD).is_file(),
        || {
            format!(
                "the rerun after removing the cause does not place the rest and write the record: {}",
                said(&done)
            )
        },
    );
    let index = staged(&dst);
    c.check(
        ["AGENTS.md", "docs/adr/README.md", RECORD]
            .iter()
            .all(|rel| index.contains(&rel.to_string())),
        || format!("the rerun does not stage the files that the previous run wrote: {index:?}\n{staging}"),
    );
    let settled = run(&dst, &["apply", "--check"]);
    c.check(settled.status.code() == Some(0), || {
        format!("--check after the rerun is not 0: {}", said(&settled))
    });
    c.done();
}

#[test]
fn resolved_records_a_hand_fixed_file() {
    let scratch = Scratch::new("template-resolved");
    let mut c = Checks::new("record as fixed by hand (--resolved)");
    let theirs = Bundle::read().files[README].clone();
    let dst = make_derived(&scratch, "derived", &running());
    let ours = "# 前からある README\n";
    write(&dst, README, ours);
    commit(&dst, "前からある");

    // --check returns 1 because the record changes, and writes not a single byte, including inside .git (no object
    // either).
    let before = snapshot(&dst);
    let done = run(&dst, &["apply", "directories", "--check", "--resolved", README]);
    c.check(
        done.status.code() == Some(1)
            && text(&done.stdout).contains(&format!(
                "    手動で直したと記録する（--resolved。ファイルは変えない）: {README}\n"
            ))
            && snapshot(&dst) == before,
        || format!("--check --resolved does not exit with 1, or wrote: {}", said(&done)),
    );

    // The writing run: it does not change the file, writes the blob of the bundled current version to the record, and
    // writes that object to the derived repository's git.
    let done = run(&dst, &["apply", "directories", "--resolved", README]);
    let current = blob_of(&dst, &theirs);
    let object = Command::new("git")
        .args(["cat-file", "-e", &current])
        .current_dir(&dst)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .status()
        .expect("git");
    c.check(
        done.status.code() == Some(0)
            && fs::read(dst.join(README)).ok().as_deref() == Some(ours.as_bytes())
            && recorded_blob(&record(&dst), README) == Some(current.clone())
            && names(&record(&dst), "applied") == ["directories"]
            && object.success(),
        || {
            format!(
                "--resolved does not write the record and the object, or changed a file: {}",
                said(&done)
            )
        },
    );
    c.check(
        // README.md is named and committed as it is, so only the record is new in the index.
        staged(&dst) == [RECORD.to_string()] && text(&done.stdout).contains("手動で直したファイル"),
        || {
            format!(
                "does not stage the record, or the `次にすること` section does not mention what was fixed by hand: {:?}\n{}",
                staged(&dst),
                said(&done)
            )
        },
    );

    // Passing example: the second run passes as already incorporated and writes nothing.
    let before = snapshot(&dst);
    let done = run(&dst, &["apply", "directories"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("  directories: 変更なし\n")
            && snapshot(&dst) == before,
        || {
            format!(
                "the second run after recording does not pass, or wrote: {}",
                said(&done)
            )
        },
    );

    // Failing example: adding --resolved to a file that can be applied (already incorporated after recording) is a
    // usage error and writes nothing.
    let done = run(&dst, &["apply", "directories", "--resolved", README]);
    c.check(
        done.status.code() == Some(2)
            && text(&done.stderr).contains(&format!("--resolved {README}"))
            && snapshot(&dst) == before,
        || {
            format!(
                "--resolved on an already incorporated file does not stop: {}",
                said(&done)
            )
        },
    );
    c.done();
}

// --- Staging ---------------------------------------------------------------------------------------

#[test]
fn apply_stages_what_it_wrote_and_nothing_else() {
    let scratch = Scratch::new("template-stage");
    let mut c = Checks::new("staging by template apply");
    let dst = make_derived(&scratch, "derived", &running());
    // A change outside apply of each kind: staged (keep.txt), edited and not staged (edit.txt), and untracked (new.txt). README.md
    // is committed with a content that has no base, so apply skips it (a failing example: the skipped file is not staged).
    write(&dst, "edit.txt", "a\n");
    write(&dst, README, "# 前からある README\n");
    commit(&dst, "前からある");
    write(&dst, "edit.txt", "b\n");
    write(&dst, "keep.txt", "k\n");
    git_as(&dst, WHO, &["add", "--", "keep.txt"]);
    write(&dst, "new.txt", "n\n");
    let head = text(&git_as(&dst, WHO, &["rev-parse", "HEAD"]).stdout);

    // Passing example: --check lists the paths it would stage and leaves the index as it was, byte for byte.
    let index_before = fs::read(dst.join(".git/index")).expect("index");
    let done = run(&dst, &["apply", "--check"]);
    let out = text(&done.stdout);
    let listed = out.split("git add でステージする（commit はしない）:\n").nth(1);
    c.check(
        done.status.code() == Some(1)
            && listed.is_some_and(|list| list.contains(&format!("  {RECORD}\n")) && list.contains("  AGENTS.md\n"))
            && !listed.unwrap_or_default().contains(&format!("  {README}\n"))
            && fs::read(dst.join(".git/index")).ok() == Some(index_before),
        || {
            format!(
                "--check does not list the paths it would stage, or changed the index: {}",
                said(&done)
            )
        },
    );

    // Passing example: apply stages the files it wrote and the record. The staged change outside apply, the unstaged edit
    // and the untracked file stay as they were. Failing example: the skipped README.md and the result put under tmp/ are
    // not staged.
    let done = run(&dst, &["apply"]);
    let index = staged(&dst);
    c.check(
        done.status.code() == Some(1)
            && index.contains(&RECORD.to_string())
            && index.contains(&"AGENTS.md".to_string())
            && index.contains(&"keep.txt".to_string()),
        || {
            format!(
                "does not stage the files that apply wrote and the record: {index:?}\n{}",
                said(&done)
            )
        },
    );
    c.check(
        !index.contains(&README.to_string()) && !index.iter().any(|rel| rel.contains("harness-seed-merge")),
        || format!("staged a skipped file or a result written under tmp/: {index:?}"),
    );
    c.check(
        unstaged(&dst) == ["edit.txt".to_string()] && untracked(&dst).iter().any(|rel| rel == "new.txt"),
        || {
            format!(
                "edits outside apply changed state: {:?} {:?}",
                unstaged(&dst),
                untracked(&dst)
            )
        },
    );
    c.check(
        fs::read(dst.join(README)).ok().as_deref() == Some("# 前からある README\n".as_bytes())
            && text(&git_as(&dst, WHO, &["rev-parse", "HEAD"]).stdout) == head,
        || "changed README.md or HEAD".to_string(),
    );
    // "What to do next" says how many files are staged, which counts only the paths apply named (keep.txt is not in it).
    c.check(
        text(&done.stdout).contains(&format!("（{} 個。commit はしていない）", index.len() - 1))
            && !text(&done.stdout).contains("     git add -- "),
        || {
            format!(
                "the `次にすること` section does not say how many were staged, or the git add line remains: {}",
                said(&done)
            )
        },
    );

    // Failing example: with `.git/index.lock` in place `git add` fails, so nothing is staged; the exit code is the same as
    // the other stages decide (0 here) and "What to do next" gives the reason and the `git add` line.
    let locked = make_derived(&scratch, "locked", &running());
    write(&locked, ".git/index.lock", "");
    let done = run(&locked, &["apply"]);
    c.check(
        done.status.code() == Some(0)
            && text(&done.stdout).contains("template apply の git add が失敗した（")
            && text(&done.stdout).contains("     git add -- ")
            && text(&done.stdout).contains(RECORD)
            && locked.join(RECORD).is_file(),
        || {
            format!(
                "with index.lock present, does not print the reason and the git add line and exit with 0: {}",
                said(&done)
            )
        },
    );
    fs::remove_file(locked.join(".git/index.lock")).expect("lock");
    c.check(staged(&locked).is_empty(), || {
        "the failed run staged something".to_string()
    });
    c.done();
}

// --- Stops -----------------------------------------------------------------------------------------

/// One group of stops (name, clone preparation, arguments, exit code, text contained in standard error output).
type Refusal = (&'static str, Box<dyn Fn(&Path)>, Vec<&'static str>, i32, &'static str);

#[test]
fn refuses_without_writing() {
    let scratch = Scratch::new("template-refuse");
    let mut c = Checks::new("refusals");
    let dst = make_derived(&scratch, "derived", &running());
    let cases: Vec<Refusal> = vec![
        (
            "harness repository",
            Box::new(|tree: &Path| {
                write(
                    tree,
                    "crates/agents-harness/Cargo.toml",
                    "[package]\nname = \"agents-harness\"\n",
                );
            }),
            vec!["apply"],
            2,
            "ハーネスを配布する側のリポジトリなので",
        ),
        (
            "no version pin file",
            Box::new(|tree: &Path| fs::remove_file(tree.join(PIN)).expect("cannot remove")),
            vec!["apply"],
            2,
            "バージョンの固定ファイル",
        ),
        (
            "the pinned version differs",
            Box::new(|tree: &Path| write(tree, CONF_D, &common::pin_line("v0.0.1"))),
            vec!["apply"],
            2,
            "固定したバージョン（v0.0.1）と違う",
        ),
        // If the pinned version has no apply (before v1.2.0), the route that runs from bootstrap is not shown, and if
        // it has apply, it is shown. --check also stops.
        (
            "the pinned version has no apply",
            Box::new(|tree: &Path| write(tree, CONF_D, &common::pin_line("1.0.2"))),
            vec!["apply", "--check"],
            2,
            "固定したバージョン（v1.0.2）と違うので、何も書かない。固定したバージョンの bootstrap では template apply を実行できない（apply は v1.2.0 から）ので、harness sync --to でバージョンをそろえてから実行する",
        ),
        (
            "the pinned version has apply",
            Box::new(|tree: &Path| write(tree, CONF_D, &common::pin_line("v9.0.0"))),
            vec!["apply", "--check"],
            2,
            "固定したバージョン（v9.0.0）と違うので、何も書かない。.agents/harness/bin/bootstrap template apply で固定したバージョンを実行するか",
        ),
        (
            "no pinned version",
            Box::new(|tree: &Path| fs::remove_file(tree.join(CONF_D)).expect("cannot remove")),
            vec!["apply"],
            2,
            "固定したバージョン（無い",
        ),
        (
            "the record cannot be read as TOML",
            Box::new(|tree: &Path| write(tree, RECORD, "applied = [\n")),
            vec!["apply"],
            2,
            "を読めない",
        ),
        (
            "the record is inconsistent",
            Box::new(|tree: &Path| write(tree, RECORD, "applied = [\"readme\"]\ndeclined = [\"readme\"]\n")),
            vec!["apply"],
            2,
            "readme が applied と declined の両方に在る",
        ),
        (
            "unknown unit",
            Box::new(|_: &Path| {}),
            vec!["apply", "nothing"],
            2,
            "知らない単位（まとめて適用するファイルのグループ）: nothing",
        ),
        (
            "--resolved with a path that is not bundled",
            Box::new(|_: &Path| {}),
            vec!["apply", "--resolved", "nothing.md"],
            2,
            "--resolved nothing.md: 同梱した seed のパスではない",
        ),
        (
            "--resolved with a file that can be applied",
            Box::new(|_: &Path| {}),
            vec!["apply", "--resolved", README],
            2,
            "--resolved docs/directories.md: 基点が無いファイルでも、衝突するファイルでもない",
        ),
        (
            "--resolved with a file of a declined unit",
            Box::new(|tree: &Path| write(tree, README, "# 前からある\n")),
            vec!["apply", "--decline", "directories", "--resolved", README],
            2,
            "--decline で断る単位",
        ),
        (
            "old verb",
            Box::new(|_: &Path| {}),
            vec!["merge", "/x"],
            2,
            "template apply に置き換えた",
        ),
        ("no verb", Box::new(|_: &Path| {}), vec![], 2, "使い方: template apply"),
    ];
    for (number, (label, prepare, args, code, mark)) in cases.into_iter().enumerate() {
        let tree = scratch.path.join(format!("case-{number}"));
        let done = Command::new("cp")
            .args(["-a"])
            .arg(&dst)
            .arg(&tree)
            .output()
            .expect("cp");
        assert!(done.status.success());
        prepare(&tree);
        let before = snapshot(&tree);
        let done = run(&tree, &args);
        c.check(
            done.status.code() == Some(code) && text(&done.stderr).contains(mark),
            || format!("{label}: does not stop with {code} and \"{mark}\": {}", said(&done)),
        );
        c.check(snapshot(&tree) == before, || {
            format!("{label}: wrote although it stopped")
        });
    }
    // Passing example: if the clone is left as it is, it applies.
    let done = run(&dst, &["apply", "--check"]);
    c.check(done.status.code() == Some(1), || {
        format!("cannot apply in a clone with nothing that stops it: {}", said(&done))
    });
    c.done();
}

// --- The overwrite flag and the allow rule ---------------------------------------------------------

/// Whether `rule` (`Bash(<prefix match>:*)` or `Bash(<exact match>)`) lets `command` through without confirmation.
fn allows(rule: &str, command: &str) -> bool {
    let Some(inner) = rule.strip_prefix("Bash(").and_then(|rest| rest.strip_suffix(')')) else {
        return false;
    };
    match inner.strip_suffix(":*") {
        Some(prefix) => command.starts_with(prefix),
        None => command == inner,
    }
}

#[test]
fn delivered_allow_rules_do_not_pass_the_overwrite_flag() {
    let wiring: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(repo_root().join("src/agents_harness/wiring/claude-settings.json")).expect("wiring"),
    )
    .expect("wiring JSON");
    let rules: Vec<&str> = wiring["permissions"]["allow"]
        .as_array()
        .expect("permissions.allow")
        .iter()
        .map(|rule| rule.as_str().expect("rule"))
        .collect();
    let forms = [
        "harness template apply --overwrite readme",
        ".agents/harness/bin/bootstrap template apply --overwrite readme",
    ];
    // Passing example: none of the delivered rules lets through the form with the overwrite flag (confirmation is
    // asked).
    for form in forms {
        let passing: Vec<&&str> = rules.iter().filter(|rule| allows(rule, form)).collect();
        assert!(
            passing.is_empty(),
            "rules that allow {form} without confirmation: {passing:?}"
        );
    }
    // The delivered rules let install through (if the overwrite flag is put on install, it would pass. Only template
    // apply has the flag).
    assert!(rules.iter().any(|rule| allows(rule, "harness install")));
    // Failing example: a wiring that adds a rule letting template through lets it through.
    for (rule, form) in [
        ("Bash(harness template:*)", forms[0]),
        (".agents/harness/bin/bootstrap template:*", ""),
        ("Bash(.agents/harness/bin/bootstrap template:*)", forms[1]),
    ] {
        if form.is_empty() {
            assert!(!allows(rule, forms[1]), "read a form without Bash( as a rule: {rule}");
        } else {
            assert!(allows(rule, form), "{rule} is not read as allowing {form}");
        }
    }
}

// --- Language of the note at the head of the record ------------------------------------------------

#[test]
fn record_head_follows_the_repository_language() {
    // the note at the head of the record that template apply writes is drawn
    // in the language of the target clone's settings and does not change with the display language. The key lines do not
    // change with the language.
    let scratch = Scratch::new("template-record-head");
    let heads = [
        (
            "en",
            "ja",
            "# The record of applying the template (seed) (agents-harness's ADR 0003). Written by harness install.\n\
             # Adding the name of a unit to declined keeps that unit from being placed.\n",
        ),
        (
            "ja",
            "en",
            "# テンプレート（seed）を当てた記録（agents-harness の ADR 0003）。harness install が書く。\n\
             # declined に単位の名前を足すと、その単位は置かない。\n",
        ),
    ];
    for (lang, shown, head) in heads {
        let dst = make_derived(&scratch, &format!("derived-{lang}"), &running());
        write(
            &dst,
            ".config/agent-harness.toml",
            &format!("[language]\nrepository = \"{lang}\"\n"),
        );
        // The settings were written by hand and have no base, so the settings unit is declined (a hand-written record
        // with no note at the head).
        write(&dst, RECORD, "declined = [\"config\"]\n");
        commit(&dst, "設定");
        let base = dst.parent().expect("parent of the clone");
        let done = run_isolated(
            &dst,
            &["template", "apply"],
            &[
                ("HOME", base.display().to_string()),
                ("PATH", bare_path(base)),
                (common::LANG_ENV, shown.to_string()),
            ],
        );
        assert!(done.status.success(), "{lang}: {}", said(&done));
        let body = fs::read_to_string(dst.join(RECORD)).expect("record");
        assert!(
            body.starts_with(&format!("{head}version = \"{}\"\n", running())),
            "{lang}: {body}"
        );
    }
}
