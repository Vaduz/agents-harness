//! The check that the running `harness` is the pinned version in a derived repository
//! (→ docs/decisions/restart.md#固定したバージョンと違う-harness-の-restart-は止めて-bootstrap-の形を案内する).

use std::path::Path;

use crate::config;
use crate::githooks;
use crate::msg;
use crate::pin;

/// Whether the executable that is running differs in version from the pinned one. `have` is the version of the executable in the pinned
/// location (empty if it cannot be read, which does not count as a difference because nothing can be judged), `built` is the version of this executable.
fn differs_from_pinned(have: &str, built: &str) -> bool {
    !have.is_empty() && have != built
}

/// The sentence that stops `restart` (or `workers`, named by `subcommand`) in a derived repository when the `harness` found by name is not the pinned version, with the form to type instead.
/// A stopped `restart` is typed again in the bootstrap form, which launches the pinned version. This only reaches a pane whose `harness` on PATH is a version that has this check
/// (→ docs/decisions/restart.md#固定したバージョンと違う-harness-の-restart-は止めて-bootstrap-の形を案内する).
fn stale_message(
    running: &str,
    have_running: &str,
    fixed: &str,
    place: &Path,
    subcommand: &str,
    args: &[String],
) -> String {
    msg!(
        "restart.not_pinned",
        "この harness（実行ファイル {running}、{built}）は、この clone の固定したバージョン（{fixed}・ディレクトリ {place}）と違う。役割プロンプトなどのディレクトリはバージョンで変わるので、このまま実行すると古いディレクトリを参照して失敗する。固定したバージョンで実行し直す: {entry} {subcommand} {args}",
        running = running,
        built = have_running,
        fixed = fixed,
        place = place.display(),
        entry = githooks::ENTRY,
        subcommand = subcommand,
        args = args.join(" ")
    )
}

/// The reason to stop if this is a derived repository whose `harness` is not the pinned version. None if it is the harness repository, nothing is pinned, the
/// pinned location cannot be looked up, or the versions are the same.
pub(crate) fn not_pinned(root: &Path, subcommand: &str, args: &[String]) -> Option<String> {
    if config::repo_root::declares_harness(root) {
        return None;
    }
    let fixed = pin::files::read_version(root).filter(|fixed| !fixed.is_empty())?;
    let place = pin::mise::where_place(root, "").ok()?;
    if pin::exe::runs_from(&place) || !differs_from_pinned(&pin::exe::place_version(&place), env!("CARGO_PKG_VERSION"))
    {
        return None;
    }
    let running =
        pin::exe::current_exe().map_or_else(|| msg!("restart.unknown", "不明"), |exe| exe.display().to_string());
    Some(stale_message(
        &running,
        env!("CARGO_PKG_VERSION"),
        &fixed,
        &place,
        subcommand,
        args,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::strings;

    #[test]
    fn pinned_version_comparison() {
        // (version of the executable in the pinned location, version of this executable, whether it stops)
        let rows: &[(&str, &str, bool)] = &[
            ("2.8.0", "2.8.0", false),
            ("2.8.0", "2.7.0", true),
            ("2.7.0", "2.8.0", true),
            // The pinned executable cannot be read, so nothing is judged.
            ("", "2.7.0", false),
        ];
        for (have, built, want) in rows {
            assert_eq!(differs_from_pinned(have, built), *want, "{have} / {built}");
        }
    }

    #[test]
    fn stale_message_names_the_bootstrap_form_with_the_arguments() {
        let text = stale_message(
            "/home/u/.local/share/mise/installs/x/2.6.0/harness",
            "2.6.0",
            "v2.8.0",
            Path::new("/home/u/.local/share/mise/installs/x/2.8.0"),
            "restart",
            &strings(&["--resume", "--check"]),
        );
        assert!(
            text.contains(".agents/harness/bin/bootstrap restart --resume --check"),
            "{text}"
        );
        assert!(text.contains("v2.8.0"), "{text}");
    }
}
