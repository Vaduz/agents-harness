//! Building the first-run clone of a derived repository: `init` in an empty git clone, its commit, and the handle
//! (`Built`) that the stages use to launch commands in the clone.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::agents::template;
use crate::delivery::template_ledger;
use crate::devtools::closed_clone::{
    closed_env, commit_all, commit_argv, place_at, require_closed, run, seconds, source_executable,
};
use crate::i18n::Lang;

/// The units applied according to the clone's record (`.config/agent-harness-template.toml`). The reason if it cannot be
/// read.
pub(super) fn applied_units(tree: &Path) -> Result<Vec<String>, String> {
    let path = tree.join(template_ledger::record::RECORD);
    let text = std::fs::read_to_string(&path).map_err(|_| format!("{} が無い", template_ledger::record::RECORD))?;
    template_ledger::record::parse_record(&text)
        .map(|record| record.applied)
        .map_err(|why| format!("{} を読めない: {why}", template_ledger::record::RECORD))
}

/// The built clone, the closed environment, and the location's executable.
pub(super) struct Built {
    pub(super) tree: PathBuf,
    pub(super) env: Vec<(String, String)>,
    pub(super) placed: String,
}

impl Built {
    pub(super) fn run(&self, argv: &[&str]) -> (i32, String) {
        run(argv, &self.tree, &self.env)
    }

    /// Launches the delivered bootstrap (`.agents/harness/bin/bootstrap`) at the clone root.
    pub(super) fn bootstrap(&self, args: &[&str]) -> (i32, String) {
        let entry = self.tree.join(crate::githooks::ENTRY).to_string_lossy().into_owned();
        let mut argv = vec![entry.as_str()];
        argv.extend_from_slice(args);
        self.run(&argv)
    }

    /// Commits with git's hooks disabled (the commit of the build stage, with
    /// `core.hooksPath=/dev/null`).
    pub(super) fn commit(&self, message: &str, paths: &[&str]) -> (i32, String) {
        self.run(&commit_argv(message, paths))
    }
}

/// Builds the first-run clone of a derived repository: runs init with `lang` in an empty git clone, and commits.
pub(super) fn build(
    scratch: &Path,
    mise: &Path,
    package_dir: Option<&Path>,
    lang: Lang,
    timings: &mut Vec<String>,
) -> Result<Built, String> {
    let tree = scratch.join("tree");
    let start = Instant::now();
    std::fs::create_dir_all(&tree).map_err(|err| format!("clone を作れない: {err}"))?;
    let env = closed_env(scratch, mise)?;
    require_closed(&env, scratch)?;
    let source = source_executable(package_dir)?;
    // init applies the bundled seeds only when the version to pin equals the version currently running.
    let version = template::source::running_version();
    let placed = place_at(scratch, &source, &version)?.to_string_lossy().into_owned();
    let built = Built { tree, env, placed };
    let (code, out) = built.run(&["git", "init", "-q", "."]);
    if code != 0 {
        return Err(format!("空の git の clone を作れなかった\n{out}"));
    }
    // init is run with the location's executable (bootstrap does not exist yet, as nothing has been delivered). The
    // language is passed explicitly even if it is the default (so that the language of the built clone does not change
    // even if init's default changes).
    let (code, out) = built.run(&[
        built.placed.as_str(),
        "init",
        "--language",
        lang.code(),
        "--version",
        &version,
    ]);
    if code != 0 {
        return Err(format!("init が失敗した\n{out}"));
    }
    if let Err(why) = applied_units(&built.tree) {
        return Err(format!("init が seed を適用しなかった（{why}）\n{out}"));
    }
    if let Err(failure) = commit_all(&built.tree, &built.env, "check-derived: init") {
        return Err(format!(
            "init したものを commit できなかった\n{}{}",
            failure.output, failure.dirty
        ));
    }
    timings.push(format!("clone の作成 {} 秒", seconds(start)));
    Ok(built)
}

/// Prepends the directory of `bun` to the `PATH` entry of the closed environment's variables.
///
/// The check hook runs the harness document's steps example (bun run …), so the bun location is added to the PATH of the closed
/// environment (it only launches bun and does not touch mise's settings and data).
pub(super) fn add_bun_to_path(env: &mut [(String, String)], bun: &str) {
    let bun_dir = Path::new(bun).parent().map_or_default(|dir| dir.display().to_string());
    for (key, value) in env.iter_mut() {
        if key == "PATH" {
            *value = format!("{bun_dir}:{value}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_bun_to_path_changes_only_path() {
        let mut env = vec![
            ("HOME".to_string(), "/h".to_string()),
            ("PATH".to_string(), "/usr/bin".to_string()),
        ];
        add_bun_to_path(&mut env, "/opt/bun/bin/bun");
        // Passing example: the directory of bun is prepended to PATH and the other variables stay.
        assert_eq!(
            env,
            vec![
                ("HOME".to_string(), "/h".to_string()),
                ("PATH".to_string(), "/opt/bun/bin:/usr/bin".to_string()),
            ]
        );
        // Failing example: an environment without PATH is left as it is (nothing is added).
        let mut env = vec![("HOME".to_string(), "/h".to_string())];
        add_bun_to_path(&mut env, "/opt/bun/bin/bun");
        assert_eq!(env, vec![("HOME".to_string(), "/h".to_string())]);
    }

    // Passing example: the named path is committed with git's hooks off. Failing example: a path that is not staged is
    // not committed, so the commit fails.
    #[test]
    fn built_commit_commits_only_the_named_paths() {
        let dir = crate::tempdir::TempDir::new("agents-harness-built-commit-").expect("temp dir");
        let env: Vec<(String, String)> = ["PATH", "HOME"]
            .iter()
            .filter_map(|key| std::env::var(key).ok().map(|value| ((*key).to_string(), value)))
            .collect();
        let built = Built {
            tree: dir.path.clone(),
            env,
            placed: String::new(),
        };
        assert_eq!(built.run(&["git", "init", "-q", "."]).0, 0);
        std::fs::write(dir.path.join("a.txt"), "a\n").expect("write file");
        std::fs::write(dir.path.join("b.txt"), "b\n").expect("write file");
        built.run(&["git", "add", "--", "a.txt"]);
        assert_eq!(built.commit("first", &["a.txt"]).0, 0);
        assert_ne!(built.commit("second", &["b.txt"]).0, 0);
        assert_eq!(built.run(&["git", "log", "--format=%s"]).1.trim(), "first");
    }
}
