//! The Worker clones and the role prompt: which clones there are, preparing the missing ones from origin, and stopping when a clone lacks the role prompt.
//!
//! The clone where the command is typed is the Organizer, and the same directory name with a different number (`<name>2` …) is treated as a Worker clone. If it does not exist,
//! it is prepared from origin before launching (→ src/agents_harness/docs/sessions.md#clone-の準備). The location of the role prompt (`launch::role_rel`) and the preparing itself (`clone_prepare`) are read by more than `start`, so they are not here.
//!
//! If any clone lacks the role prompt, tmux is not started. Existing clones are not touched, so if their HEAD is old, a Worker has no
//! role prompt, `$(cat …)` in the layout stays empty at launch, and a Worker without a role prompt comes up (measured). A one-line warning is
//! not enough. The exec right after hands the screen to tmux, so the user would see that line only after all panes have finished starting. The fix is
//! unique (`git pull --ff-only` in that clone), so it is made a blocking form (→
//! src/agents_harness/docs/checks.md#commit-を止める条件).

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::config;
use crate::launch_layout::worker_numbers;
use crate::msg;
use crate::worker_clone::clone_dir;

/// The Worker clones: the directory name plus each number that the layout names, placed next to `root`.
pub(super) fn worker_clones(text: &str, root: &Path) -> Vec<PathBuf> {
    worker_numbers(text)
        .iter()
        .map(|number| clone_dir(root, number))
        .collect()
}

/// The Worker clones that `[launch] min_workers` adds, as (number, clone). Only when the layout names no Worker pane (`layout_is_empty`): a layout that names them keeps
/// its own count (→ docs/decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする). Err is the reason the limits cannot be used.
pub(super) fn added_clones(layout_is_empty: bool, root: &Path) -> Result<Vec<(u32, PathBuf)>, String> {
    if !layout_is_empty {
        return Ok(Vec::new());
    }
    let values = config::section::values("launch", &config::defaults::defaults("launch"));
    let limits = crate::workers::limits::limits_from(&values)?;
    Ok((0..limits.min as u32)
        .map(|index| crate::workers::limits::FIRST_NUMBER + index)
        .map(|number| (number, clone_dir(root, number)))
        .collect())
}

/// The Worker clones in `workers` that exist but lack the role prompt `role`, whatever the layout says. The clones the Worker manager adds have no pane in the layout, so the
/// layout cannot show whether the role prompt is read.
pub(super) fn lacking_role(workers: &[PathBuf], role: &str) -> Vec<PathBuf> {
    workers
        .iter()
        .filter(|worker| worker.is_dir() && !worker.join(role).is_file())
        .cloned()
        .collect()
}

/// The Worker clones where the role prompt has not been delivered.
///
/// Only existing clones are looked at. A clone that does not exist yet is prepared from origin, so the decision here would depend on the content of origin and
/// cannot be made locally (calling it after preparing catches it by the same decision). If the layout is written so that it does not read the role prompt, the decision itself
/// is not held (so that the launch is not stopped in a repository that does not use a role prompt).
pub(super) fn missing_roles(workers: &[PathBuf], text: &str, role: &str) -> Vec<PathBuf> {
    if !text.contains(role) {
        return Vec::new();
    }
    lacking_role(workers, role)
}

/// Prints how to fix a clone where the role prompt has not been delivered. Called after the launch has been stopped.
pub(super) fn stop_without_role(without_role: &[PathBuf], role: &str) {
    let _ = std::io::stdout().flush();
    eprintln!(
        "{}",
        msg!(
            "start.without_role",
            "役割プロンプト（{role}）を持たない clone があるので、tmux を起動しない。起動すると、そのペインは役割プロンプトの無い Worker になる",
            role = role
        )
    );
    for worker in without_role {
        eprintln!("  {}", worker.display());
    }
    eprintln!(
        "{}",
        msg!(
            "start.without_role_fix",
            "直し方: その clone のセッションか人が、その clone で git pull --ff-only を実行する（harness start は他の clone のワーキングツリーを変更しない）。origin に役割プロンプトがまだ無ければ、先にこの clone から push する"
        )
    );
}

#[cfg(test)]
mod tests {
    //! Checks which clones are the Workers and which of the existing ones lack the role prompt.
    use super::super::fixtures::{CODEX_LINE, ROLE, window, yaml};
    use super::*;
    use std::fs;

    #[test]
    fn missing_roles_only_for_existing_clones() {
        type Clones<'a> = &'a [(&'a str, Option<bool>)];

        // (name, shape of the clones (directory name → whether to place the role prompt. None means not created), layout, expected list). Failing and passing examples are placed in pairs.
        let role_yaml = yaml(&[window(
            "workers",
            &format!("      - shell_command: claude --append-system-prompt \"$(cat {ROLE})\"\n"),
            "",
        )]);
        let plain_yaml = yaml(&[window("workers", "      - shell_command: claude\n", "")]);
        let codex_yaml = yaml(&[window(
            "workers",
            &format!("      - shell_command: {}\n", CODEX_LINE.replace("{role}", ROLE)),
            "",
        )]);
        let cases: Vec<(&str, Clones, &str, &[&str])> = vec![
            (
                "a clone that has the role prompt delivered is not listed",
                &[("repo2", Some(true))],
                &role_yaml,
                &[],
            ),
            (
                "a clone without the role prompt is listed",
                &[("repo2", Some(false))],
                &role_yaml,
                &["repo2"],
            ),
            (
                "a clone that does not exist yet is not listed (it is prepared from origin)",
                &[("repo2", None)],
                &role_yaml,
                &[],
            ),
            (
                "not listed if the layout does not read a role prompt",
                &[("repo2", Some(false))],
                &plain_yaml,
                &[],
            ),
            (
                "only the clones without it are listed",
                &[("repo2", Some(true)), ("repo3", Some(false)), ("repo4", None)],
                &role_yaml,
                &["repo3"],
            ),
            (
                "with a Codex pane too, a clone without the role prompt is listed",
                &[("repo2", Some(false))],
                &codex_yaml,
                &["repo2"],
            ),
            (
                "with a Codex pane too, a clone that has the role prompt delivered is not listed",
                &[("repo2", Some(true))],
                &codex_yaml,
                &[],
            ),
        ];
        for (label, clones, text, want) in cases {
            let base = std::env::temp_dir().join(format!("start-roles-{}-{}", std::process::id(), label.len()));
            let _ = fs::remove_dir_all(&base);
            let mut workers = Vec::new();
            for (name, role) in clones {
                let worker = base.join(name);
                workers.push(worker.clone());
                let Some(role) = role else {
                    continue;
                };
                fs::create_dir_all(worker.join(ROLE).parent().unwrap()).unwrap();
                if *role {
                    fs::write(worker.join(ROLE), "役割プロンプト（中身は見ていない）\n").unwrap();
                }
            }
            let got: Vec<String> = missing_roles(&workers, text, ROLE)
                .iter()
                .map(|worker| worker.file_name().unwrap().to_string_lossy().to_string())
                .collect();
            let _ = fs::remove_dir_all(&base);
            assert_eq!(got, *want, "{label}");
        }
    }

    #[test]
    fn min_workers_add_clones_only_when_the_layout_names_no_worker() {
        let root = Path::new("/home/me/Code/repo");
        // Failing example: a layout that names Worker panes keeps its own count, so nothing is added.
        assert_eq!(added_clones(false, root), Ok(Vec::new()));
        // Passing example: with none named, the minimum (2 by default; this repository's settings do not set it) is added from number 2, next to the root.
        let got = added_clones(true, root).unwrap();
        let want = vec![
            (2, PathBuf::from("/home/me/Code/repo2")),
            (3, PathBuf::from("/home/me/Code/repo3")),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn a_clone_without_the_role_prompt_is_found_whatever_the_layout_says() {
        let base = std::env::temp_dir().join(format!("start-lacking-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (with_role, without_role, missing) = (base.join("a"), base.join("b"), base.join("c"));
        fs::create_dir_all(with_role.join(ROLE).parent().unwrap()).unwrap();
        fs::write(with_role.join(ROLE), "role\n").unwrap();
        fs::create_dir_all(&without_role).unwrap();
        let got = lacking_role(&[with_role.clone(), without_role.clone(), missing], ROLE);
        let _ = fs::remove_dir_all(&base);
        assert_eq!(got, vec![without_role]);
    }

    #[test]
    fn worker_clones_sit_next_to_the_root() {
        let root = Path::new("/home/me/Code/repo");
        let rows: &[(&str, &str, &[&str])] = &[
            (
                "failing example: clones with the numbers the layout names are placed next to root",
                "${AGENT_REPO_ROOT}3 ${AGENT_REPO_ROOT}2",
                &["/home/me/Code/repo2", "/home/me/Code/repo3"],
            ),
            (
                "passing example: the digits are used as written in the layout (including a leading 0)",
                "${AGENT_REPO_ROOT}02",
                &["/home/me/Code/repo02"],
            ),
            (
                "passing example: a layout that names no number has no Worker",
                "${AGENT_REPO_ROOT}",
                &[],
            ),
        ];
        for (label, text, want) in rows {
            let got: Vec<String> = worker_clones(text, root)
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            assert_eq!(got, *want, "{label}");
        }
    }
}
