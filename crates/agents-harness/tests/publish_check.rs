//! The git hooks and the guard that keep names and addresses that must not be published out of commits, pushes and
//! GitHub, run through real git repositories and the built binary. Every name and address here is made up.

mod common;

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use common::{Scratch, bin, repo_root};

const LIST: &str = "moss-lantern\nsomeone@quill-harbor.example\n";
const NOREPLY: &str = "1+dev@users.noreply.github.com";
const PRIVATE: &str = "dev@cedar-mill.example";
const SETTING_ON: &str = "[guard]\nprivate_names = true\n";

/// A home with the list, and the delivered hooks beside a bootstrap that records what it is started with.
struct World {
    scratch: Scratch,
}

/// The exit code and everything printed.
struct Ran {
    ok: bool,
    text: String,
}

impl World {
    fn new(label: &str) -> World {
        let scratch = Scratch::new(label);
        let base = &scratch.path;
        write(&base.join("config/agents-harness/private-names"), LIST);
        let hooks = base.join("package/githooks");
        for name in ["pre-commit", "commit-msg", "pre-push", "names-list"] {
            let source = repo_root().join("src/agents_harness/githooks").join(name);
            fs::create_dir_all(&hooks).unwrap();
            fs::copy(source, hooks.join(name)).unwrap();
        }
        // The checks run before a commit are not what is measured here.
        let stub = format!(
            "#!/bin/sh\necho \"$1\" >>'{log}'\n[ \"$1\" = check ] && exit 0\nexec '{bin}' \"$@\"\n",
            log = base.join("started").display(),
            bin = bin().display()
        );
        let bootstrap = base.join("package/bin/bootstrap");
        write(&bootstrap, &stub);
        fs::set_permissions(bootstrap, fs::Permissions::from_mode(0o755)).unwrap();
        World { scratch }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.scratch.path.join(rel)
    }

    fn command(&self, program: &str, cwd: &Path) -> Command {
        let mut command = Command::new(program);
        command.current_dir(cwd).env_clear().envs(crate::common::profile_env());
        command
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.path("home"))
            .env("XDG_CONFIG_HOME", self.path("config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("AGENTS_HARNESS_LANG", "ja")
            .env("AGENTS_HARNESS_PINNED", "1");
        command
    }

    fn git(&self, repo: &Path, args: &[&str]) -> Ran {
        ran(self.command("git", repo).args(args), "")
    }

    /// git that must succeed, without any hook.
    fn quiet(&self, repo: &Path, args: &[&str]) {
        let mut full = vec!["-c", "core.hooksPath=/dev/null"];
        full.extend_from_slice(args);
        let done = self.git(repo, &full);
        assert!(done.ok, "git {args:?}: {}", done.text);
    }

    /// A repository with the hooks, the setting and a noreply identity.
    fn repo(&self, name: &str, setting: &str) -> PathBuf {
        let repo = self.path(name);
        fs::create_dir_all(&repo).unwrap();
        self.quiet(&repo, &["init", "-q", "-b", "main"]);
        let hooks = self.path("package/githooks").display().to_string();
        for (key, value) in [
            ("user.name", "Dev"),
            ("user.email", NOREPLY),
            ("core.hooksPath", hooks.as_str()),
        ] {
            let done = self.git(&repo, &["config", key, value]);
            assert!(done.ok, "{}", done.text);
        }
        write(&repo.join(".config/agent-harness.toml"), setting);
        repo
    }

    /// Writes a file and commits it through the hooks.
    fn commit(&self, repo: &Path, file: &str, body: &str, message: &str) -> Ran {
        write(&repo.join(file), body);
        self.quiet(repo, &["add", "--", file]);
        self.git(repo, &["commit", "-q", "-m", message, "--", file])
    }

    /// The same, past the hooks: what another tool, or another machine, would have made.
    fn unchecked(&self, repo: &Path, file: &str, body: &str, message: &str) {
        write(&repo.join(file), body);
        self.quiet(repo, &["add", "--", file]);
        self.quiet(repo, &["commit", "-q", "-m", message, "--", file]);
    }

    fn bare(&self, name: &str) -> PathBuf {
        let repo = self.path(name);
        fs::create_dir_all(&repo).unwrap();
        self.quiet(&repo, &["init", "-q", "--bare", "-b", "main"]);
        repo
    }

    /// A clone whose `origin` has `main`.
    fn pushed(&self) -> (PathBuf, PathBuf) {
        let (repo, remote) = (self.repo("work", SETTING_ON), self.bare("remote.git"));
        self.quiet(&repo, &["remote", "add", "origin", remote.to_str().unwrap()]);
        assert!(self.commit(&repo, "a.txt", "one\n", "start").ok);
        let done = self.git(&repo, &["push", "-q", "origin", "main"]);
        assert!(done.ok, "{}", done.text);
        (repo, remote)
    }

    fn has_ref(&self, remote: &Path, name: &str) -> bool {
        self.git(remote, &["rev-parse", "--verify", "--quiet", name]).ok
    }

    /// The first words the bootstrap was started with.
    fn started(&self) -> String {
        fs::read_to_string(self.path("started")).unwrap_or_default()
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn ran(command: &mut Command, input: &str) -> Ran {
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let done = child.wait_with_output().unwrap();
    Ran {
        ok: done.status.success(),
        text: String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr),
    }
}

/// The run was stopped, says why with `word`, and shows no name and no address.
fn stopped(done: &Ran, word: &str) {
    assert!(!done.ok, "passed: {}", done.text);
    assert!(done.text.contains(word), "{word}: {}", done.text);
    for secret in ["moss", "Moss", "quill", "cedar"] {
        assert!(!done.text.contains(secret), "{}", done.text);
    }
}

#[test]
fn a_commit_is_stopped_for_a_listed_name_or_an_address_that_is_not_noreply() {
    let world = World::new("publish-commit");
    let repo = world.repo("work", SETTING_ON);
    let done = world.commit(&repo, "a.txt", "one\n", "start");
    assert!(done.ok, "{}", done.text);

    let done = world.commit(&repo, "b.txt", "b\n", "about moss lantern");
    stopped(&done, "メッセージの 1 行目（一覧の 1 行目）");
    let done = world.commit(
        &repo,
        "b.txt",
        "b\n",
        "fix\n\nReported-by: <someone@quill-harbor.example>",
    );
    stopped(&done, "一覧の 2 行目");

    write(&repo.join("c.txt"), "c\n");
    world.quiet(&repo, &["add", "--", "c.txt"]);
    let author = format!("--author=Dev <{PRIVATE}>");
    stopped(
        &world.git(&repo, &["commit", "-q", "-m", "c", &author]),
        "作者のアドレス",
    );
    stopped(
        &world.git(
            &repo,
            &[
                "commit",
                "-q",
                "-m",
                "c",
                "--author=Moss Lantern <1+x@users.noreply.github.com>",
            ],
        ),
        "一覧の 1 行目",
    );
    assert!(world.git(&repo, &["config", "user.email", PRIVATE]).ok);
    stopped(&world.git(&repo, &["commit", "-q", "-m", "c"]), "コミッターのアドレス");
    assert!(world.git(&repo, &["config", "user.email", NOREPLY]).ok);
    let done = world.git(&repo, &["commit", "-q", "-m", "c"]);
    assert!(done.ok, "{}", done.text);

    // A merge does not run pre-commit; its message is checked by commit-msg.
    world.quiet(&repo, &["switch", "-q", "-c", "side"]);
    world.unchecked(&repo, "d.txt", "d\n", "d");
    world.quiet(&repo, &["switch", "-q", "main"]);
    stopped(
        &world.git(&repo, &["merge", "--no-ff", "-m", "merge moss-lantern", "side"]),
        "一覧の 1 行目",
    );
}

#[test]
fn nothing_changes_with_the_setting_off_or_without_a_list() {
    let world = World::new("publish-off");
    let repo = world.repo("off", "[guard]\n# private_names = true\n");
    assert!(world.git(&repo, &["config", "user.email", PRIVATE]).ok);
    let done = world.commit(&repo, "a.txt", "moss-lantern\n", "moss-lantern");
    assert!(done.ok, "{}", done.text);

    fs::remove_file(world.path("config/agents-harness/private-names")).unwrap();
    fs::remove_file(world.path("started")).unwrap();
    let repo = world.repo("unlisted", SETTING_ON);
    let remote = world.bare("remote.git");
    world.quiet(&repo, &["remote", "add", "origin", remote.to_str().unwrap()]);
    assert!(world.git(&repo, &["config", "user.email", PRIVATE]).ok);
    let done = world.commit(&repo, "a.txt", "moss-lantern\n", "moss-lantern");
    assert!(done.ok, "{}", done.text);
    let done = world.git(&repo, &["push", "-q", "origin", "main"]);
    assert!(done.ok, "{}", done.text);
    // The hooks do not even start the harness for the names; pre-commit still runs its checks.
    assert_eq!(world.started(), "check\n");
}

/// With `-m` no editor is used, and git keeps a line that begins with `#`.
#[test]
fn a_comment_line_is_compared_when_git_keeps_it() {
    let world = World::new("publish-comment");
    let repo = world.repo("work", SETTING_ON);
    let done = world.commit(&repo, "a.txt", "a\n", "title\n\n# moss-lantern");
    stopped(&done, "メッセージの 3 行目");
    // Through an editor git removes the line, and so does the check.
    let editor = world.path("editor");
    write(&editor, "#!/bin/sh\nprintf 'title\\n\\n# moss-lantern\\n' >\"$1\"\n");
    fs::set_permissions(&editor, fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = world.command("git", &repo);
    command.args(["commit", "-q"]).env("GIT_EDITOR", &editor);
    let done = ran(&mut command, "");
    assert!(done.ok, "{}", done.text);
    assert_eq!(world.git(&repo, &["log", "-1", "--format=%B"]).text.trim(), "title");
}

/// The other side moved since the last fetch: what it has is published, whether this clone has it or not.
#[test]
fn a_clone_that_is_behind_can_push() {
    let world = World::new("publish-behind");
    let (repo, remote) = world.pushed();
    // The published history holds an address that would not be let through now.
    world.quiet(&repo, &["config", "user.email", PRIVATE]);
    world.unchecked(&repo, "b.txt", "b\n", "earlier work");
    world.quiet(&repo, &["push", "-q", "origin", "main"]);
    world.quiet(&repo, &["config", "user.email", NOREPLY]);
    let other = world.path("other");
    let done = world.git(&world.scratch.path, &["clone", "-q", "remote.git", "other"]);
    assert!(done.ok, "{}", done.text);
    world.quiet(&other, &["config", "user.name", "Dev"]);
    world.quiet(&other, &["config", "user.email", NOREPLY]);
    // The remote-tracking ref is stale: `main` of the other side is now a commit this clone does not have.
    world.unchecked(&other, "c.txt", "c\n", "moved on");
    world.quiet(&other, &["push", "-q", "origin", "main"]);
    world.quiet(&repo, &["switch", "-q", "-c", "topic"]);
    assert!(world.commit(&repo, "d.txt", "d\n", "topic").ok);
    let done = world.git(&repo, &["push", "-q", "origin", "topic"]);
    assert!(done.ok, "{}", done.text);
    assert!(world.has_ref(&remote, "topic"));
}

/// The accident the push check is there for: a clone that keeps the private history has `origin` under the name a new
/// repository now has, and its remote-tracking refs call every old commit published.
#[test]
fn an_old_history_is_not_pushed_to_a_new_repository_under_the_same_name() {
    let world = World::new("publish-swap");
    let old = world.repo("old", SETTING_ON);
    assert!(world.git(&old, &["config", "user.email", PRIVATE]).ok);
    let (name, private) = (world.path("name.git"), world.bare("private.git"));
    std::os::unix::fs::symlink(&private, &name).unwrap();
    world.quiet(&old, &["remote", "add", "origin", name.to_str().unwrap()]);
    world.unchecked(&old, "a.txt", "one\n", "old work");
    world.quiet(&old, &["push", "-q", "origin", "main"]);
    world.quiet(&old, &["fetch", "-q", "origin"]);

    // The name now leads to a new repository that starts from one commit.
    let fresh = world.repo("fresh", SETTING_ON);
    let public = world.bare("public.git");
    assert!(world.commit(&fresh, "a.txt", "one\n", "start").ok);
    world.quiet(&fresh, &["push", "-q", public.to_str().unwrap(), "main"]);
    fs::remove_file(&name).unwrap();
    std::os::unix::fs::symlink(&public, &name).unwrap();

    assert!(world.git(&old, &["config", "user.email", NOREPLY]).ok);
    world.quiet(&old, &["switch", "-q", "-c", "topic"]);
    let done = world.commit(&old, "b.txt", "b\n", "new work");
    assert!(done.ok, "{}", done.text);
    let done = world.git(&old, &["push", "-q", "origin", "topic"]);
    stopped(&done, "作者のアドレスが GitHub の noreply でない");
    assert!(done.text.contains("まだ無い commit は 2 件"), "{}", done.text);
    assert!(!world.has_ref(&public, "topic"));
}

#[test]
fn a_push_is_stopped_for_what_the_hooks_of_a_commit_did_not_see() {
    let world = World::new("publish-push");
    let (repo, remote) = world.pushed();

    // A clean branch goes, and so does its deletion.
    world.quiet(&repo, &["switch", "-q", "-c", "clean"]);
    assert!(world.commit(&repo, "b.txt", "b\n", "b").ok);
    let done = world.git(&repo, &["push", "-q", "origin", "clean"]);
    assert!(done.ok, "{}", done.text);
    let done = world.git(&repo, &["push", "-q", "origin", ":clean"]);
    assert!(done.ok, "{}", done.text);

    // cherry-pick runs neither pre-commit nor commit-msg.
    world.quiet(&repo, &["switch", "-q", "-c", "source", "main"]);
    world.unchecked(&repo, "c.txt", "ok\nsee Moss_Lantern here\n", "c");
    world.quiet(&repo, &["switch", "-q", "-c", "picked", "main"]);
    assert!(world.git(&repo, &["cherry-pick", "source"]).ok);
    stopped(
        &world.git(&repo, &["push", "-q", "origin", "picked"]),
        "c.txt の 2 行目（一覧の 1 行目）",
    );
    assert!(!world.has_ref(&remote, "picked"));

    for (branch, file, body, message, word) in [
        (
            "address",
            "d.txt",
            "to someone@quill-harbor.example\n",
            "d",
            "d.txt の 1 行目（一覧の 2 行目）",
        ),
        ("path", "moss-lantern.txt", "x\n", "e", "が足すファイル ***.txt の名前"),
        (
            "message",
            "f.txt",
            "x\n",
            "title\n\nmoss lantern",
            "メッセージの 3 行目",
        ),
    ] {
        world.quiet(&repo, &["switch", "-q", "-c", branch, "main"]);
        world.unchecked(&repo, file, body, message);
        stopped(&world.git(&repo, &["push", "-q", "origin", branch]), word);
    }

    world.quiet(&repo, &["switch", "-q", "-c", "topic-moss-lantern", "main"]);
    stopped(
        &world.git(&repo, &["push", "-q", "origin", "topic-moss-lantern"]),
        "送る ref の名前",
    );

    // An annotated tag of a published commit: only the tag is new.
    world.quiet(&repo, &["tag", "-a", "v1", "-m", "for moss-lantern", "main"]);
    stopped(&world.git(&repo, &["push", "-q", "origin", "v1"]), "tag refs/tags/v1");
}

/// The settings of the user change neither what is compared nor the line that is named.
#[test]
fn the_git_settings_of_the_user_do_not_change_what_a_push_is_compared_for() {
    let world = World::new("publish-settings");
    let (repo, _) = world.pushed();
    assert!(world.commit(&repo, "b.txt", "1\n2\n3\n", "b").ok);
    world.quiet(&repo, &["push", "-q", "origin", "main"]);

    // A signer whose verification prints a listed address, which `log.showSignature` puts into the output of `git log`.
    let signer = world.path("signer");
    write(
        &signer,
        "#!/bin/sh\ncat >/dev/null\ncase \"$*\" in\n*--verify*) echo 'from someone@quill-harbor.example' >&2 ;;\n\
         *) printf '\\n[GNUPG:] SIG_CREATED \\n' >&2\n\
         printf -- '-----BEGIN PGP SIGNATURE-----\\n\\nx\\n-----END PGP SIGNATURE-----\\n' ;;\nesac\n",
    );
    fs::set_permissions(&signer, fs::Permissions::from_mode(0o755)).unwrap();
    for (key, value) in [
        ("gpg.program", signer.to_str().unwrap()),
        ("commit.gpgSign", "true"),
        ("log.showSignature", "true"),
        ("diff.interHunkContext", "5"),
        ("diff.noprefix", "true"),
        ("diff.relative", "true"),
    ] {
        world.quiet(&repo, &["config", key, value]);
    }

    world.quiet(&repo, &["switch", "-q", "-c", "clean", "main"]);
    assert!(world.commit(&repo, "c.txt", "c\n", "c").ok);
    assert!(world.commit(&repo, "d.txt", "d\n", "d").ok);
    let done = world.git(&repo, &["push", "-q", "origin", "clean"]);
    assert!(done.ok, "{}", done.text);

    world.quiet(&repo, &["switch", "-q", "-c", "listed", "main"]);
    world.unchecked(&repo, "b.txt", "one\n2\nsee Moss_Lantern\n", "e");
    stopped(
        &world.git(&repo, &["push", "-q", "origin", "listed"]),
        "b.txt の 3 行目（一覧の 1 行目）",
    );
}

/// A file that only an attribute marks as binary is compared, and so is binary content that an attribute marks as text. A
/// file that git finds to be binary and no attribute marks is not compared; its name is.
#[test]
fn an_attribute_does_not_hide_the_lines_of_a_file_and_the_content_of_a_binary_file_is_not_compared() {
    let world = World::new("publish-binary");
    let (repo, remote) = world.pushed();
    world.unchecked(
        &repo,
        ".gitattributes",
        "*.lock -diff\n*.up diff=up\n*.dat diff\n",
        "attributes",
    );
    world.quiet(&repo, &["config", "diff.up.binary", "true"]);
    let attributes = world.path("attributes");
    write(&attributes, "*.mine -diff\n");
    world.quiet(&repo, &["config", "core.attributesFile", attributes.to_str().unwrap()]);
    world.quiet(&repo, &["push", "-q", "origin", "main"]);

    for (branch, file) in [("marked", "a.lock"), ("driver", "a.up"), ("own", "a.mine")] {
        world.quiet(&repo, &["switch", "-q", "-c", branch, "main"]);
        world.unchecked(&repo, file, "one\n", "without");
        let done = world.git(&repo, &["push", "-q", "origin", branch]);
        assert!(done.ok, "{}", done.text);
        world.unchecked(&repo, file, "one\nsee Moss_Lantern\n", "with");
        stopped(
            &world.git(&repo, &["push", "-q", "origin", branch]),
            &format!("{file} の 2 行目（一覧の 1 行目）"),
        );
    }

    // Binary content that the repository marks as text: only the reading with the attributes shows its lines.
    world.quiet(&repo, &["switch", "-q", "-c", "as-text", "main"]);
    world.unchecked(&repo, "a.dat", "\0\nok\n", "without");
    let done = world.git(&repo, &["push", "-q", "origin", "as-text"]);
    assert!(done.ok, "{}", done.text);
    world.unchecked(&repo, "a.dat", "\0\nsee Moss_Lantern\n", "with");
    stopped(
        &world.git(&repo, &["push", "-q", "origin", "as-text"]),
        "a.dat の 2 行目（一覧の 1 行目）",
    );

    // A line that both readings show is reported once.
    world.quiet(&repo, &["switch", "-q", "-c", "both", "main"]);
    world.unchecked(&repo, "a.txt", "see Moss_Lantern\n", "plain");
    let done = world.git(&repo, &["push", "-q", "origin", "both"]);
    stopped(&done, "a.txt の 1 行目");
    assert_eq!(done.text.matches("a.txt の 1 行目").count(), 1, "{}", done.text);

    world.quiet(&repo, &["switch", "-q", "-c", "content", "main"]);
    world.unchecked(&repo, "a.bin", "\0\nsee Moss_Lantern\n", "binary");
    let done = world.git(&repo, &["push", "-q", "origin", "content"]);
    assert!(done.ok, "{}", done.text);
    assert!(world.has_ref(&remote, "content"));
    world.unchecked(&repo, "moss-lantern.bin", "\0\n", "named");
    stopped(
        &world.git(&repo, &["push", "-q", "origin", "content"]),
        "が足すファイル ***.bin の名前",
    );
}

/// What a person writes while resolving a conflict is in no parent of the merge.
#[test]
fn a_line_added_while_resolving_a_merge_is_compared() {
    let world = World::new("publish-merge");
    let (repo, _) = world.pushed();
    world.quiet(&repo, &["switch", "-q", "-c", "side", "main"]);
    assert!(world.commit(&repo, "a.txt", "side\n", "side").ok);
    world.quiet(&repo, &["push", "-q", "origin", "side"]);
    world.quiet(&repo, &["switch", "-q", "main"]);
    assert!(world.commit(&repo, "a.txt", "main\n", "main").ok);
    world.quiet(&repo, &["push", "-q", "origin", "main"]);
    assert!(!world.git(&repo, &["merge", "side"]).ok);
    write(&repo.join("a.txt"), "main\nand moss-lantern\n");
    world.quiet(&repo, &["add", "--", "a.txt"]);
    world.quiet(&repo, &["commit", "-q", "-m", "merge"]);
    stopped(&world.git(&repo, &["push", "-q", "origin", "main"]), "a.txt の 2 行目");
}

#[test]
fn a_push_is_stopped_when_the_other_side_cannot_be_asked() {
    let world = World::new("publish-unreachable");
    let (repo, _) = world.pushed();
    let head = world.git(&repo, &["rev-parse", "HEAD"]).text;
    let line = format!(
        "refs/heads/main {} refs/heads/main 0000000000000000000000000000000000000000\n",
        head.trim()
    );
    let mut command = world.command(bin().to_str().unwrap(), &repo);
    let gone = world.path("gone.git");
    command.args(["publish-check", "push", "origin", gone.to_str().unwrap()]);
    stopped(&ran(&mut command, &line), "git ls-remote");
}

/// The hooks test for the list in sh before they start the harness; the harness finds it in Rust. The two answer the
/// same for every way the place can be given.
#[test]
fn the_hooks_and_the_harness_find_the_same_list() {
    let world = World::new("publish-place");
    let repo = world.repo("work", SETTING_ON);
    assert!(world.git(&repo, &["config", "user.email", PRIVATE]).ok);
    let config = world.path("config").display().to_string();
    let with_home = world.path("listed-home");
    write(&with_home.join(".config/agents-harness/private-names"), LIST);
    let (with_home, empty) = (
        with_home.display().to_string(),
        world.path("empty").display().to_string(),
    );
    let listed = world.path("config/agents-harness/private-names").display().to_string();
    let absent = world.path("absent").display().to_string();
    let cases: [(&[(&str, &str)], bool); 7] = [
        (&[("XDG_CONFIG_HOME", &config), ("HOME", &empty)], true),
        (&[("XDG_CONFIG_HOME", ""), ("HOME", &with_home)], true),
        (&[("XDG_CONFIG_HOME", "relative"), ("HOME", &with_home)], true),
        (&[("XDG_CONFIG_HOME", &empty), ("HOME", &with_home)], false),
        (&[("XDG_CONFIG_HOME", ""), ("HOME", &empty)], false),
        (&[("AGENTS_HARNESS_PRIVATE_NAMES", &listed), ("HOME", &empty)], true),
        // A list that was named and is not there stops: the hooks start the harness, which says so.
        (&[("AGENTS_HARNESS_PRIVATE_NAMES", &absent)], true),
    ];
    for (variables, found) in cases {
        let helper = world.path("package/githooks/names-list");
        let mut shell = world.command("sh", &repo);
        shell.args(["-c", ". \"$0\" && has_names_list"]).arg(helper);
        shell.envs(variables.iter().copied());
        let mut harness = world.command(bin().to_str().unwrap(), &repo);
        harness
            .args(["publish-check", "identity"])
            .envs(variables.iter().copied());
        assert_eq!(ran(&mut shell, "").ok, found, "sh: {variables:?}");
        assert_eq!(!ran(&mut harness, "").ok, found, "harness: {variables:?}");
    }
}

#[test]
fn the_guard_reads_the_setting_the_list_and_the_body_file() {
    let world = World::new("publish-guard");
    let repo = world.repo("work", SETTING_ON);
    write(&repo.join("body.md"), "see moss-lantern\n");
    let guard = |repo: &Path, command: &str| {
        let payload = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": command}, "cwd": repo});
        let mut run = world.command(bin().to_str().unwrap(), repo);
        run.args(["hook", "guard"]).env("CLAUDE_PROJECT_DIR", repo);
        ran(&mut run, &payload.to_string()).text
    };
    for command in [
        "gh issue comment 1 --body-file body.md",
        "AGENT_GUARD_OK=1 gh issue comment 1 -b moss-lantern",
        "AGENT_GUARD_OK=1 git push --no-verify origin b",
    ] {
        let answer = guard(&repo, command);
        assert!(answer.contains("\"deny\""), "{command}: {answer}");
        assert!(!answer.contains("moss"), "{answer}");
    }
    assert_eq!(guard(&repo, "gh issue view 1 -R moss-lantern/x"), "");

    let off = world.repo("off", "");
    assert_eq!(guard(&off, "gh issue comment 1 -b moss-lantern"), "");
    fs::remove_file(world.path("config/agents-harness/private-names")).unwrap();
    assert_eq!(guard(&repo, "gh issue comment 1 --body-file body.md"), "");
}
