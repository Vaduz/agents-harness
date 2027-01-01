//! Where the pinned version of the harness is installed in a clone in the package form, why it cannot be launched, and
//! the bootstrap that launches it.

use std::path::PathBuf;

use super::spawn::{Ran, run};
use super::{is_harness, root};
use crate::agents::doctor::words::notes;
use crate::data;
use crate::i18n::{self, Lang};
use crate::pin;
use crate::{msg, msg_in};

/// The location of the pinned version in a clone in the package form (`mise where`), and the reason it cannot be
/// launched. The location has the form of the github backend, and holds the executable directly
/// under it (`data::EXECUTABLE`).
pub struct Install {
    /// The pinned version in conf.d (empty if there is none).
    pub version: String,
    /// The location (None if it is not installed).
    pub place: Option<PathBuf>,
    /// The reason it cannot be launched. Empty if it can be launched.
    pub problems: Vec<String>,
}

/// The location of the pinned version and the reason the executable there cannot be launched (looked up only once).
pub fn harness_install() -> &'static Install {
    static INSTALL: std::sync::OnceLock<Install> = std::sync::OnceLock::new();
    INSTALL.get_or_init(|| {
        let root = root();
        let none = |version: &str, problem: String| Install {
            version: version.to_string(),
            place: None,
            problems: vec![problem],
        };
        let Some(fixed) = pin::files::read_version(root) else {
            return none(
                "",
                msg!(
                    "doctor.pin.no_conf",
                    "{path} が無い。harness init で導入する",
                    path = pin::CONF_D
                ),
            );
        };
        if fixed.is_empty() && pin::files::has_conflict_mark(root) {
            return none(
                "",
                msg!(
                    "doctor.pin.conflict",
                    "{path} に衝突のマーカー（<<<<<<<）があり、TOML として読めない",
                    path = pin::CONF_D
                ),
            );
        }
        if fixed.is_empty() {
            return none(
                "",
                msg!(
                    "doctor.pin.no_version",
                    "{path} に {tool} のバージョンが無い",
                    path = pin::CONF_D,
                    tool = pin::TOOL
                ),
            );
        }
        let place = match pin::mise::where_place(root, "") {
            Ok(place) => place,
            Err(why) => {
                return none(
                    &fixed,
                    msg!(
                        "doctor.pin.not_installed",
                        "固定したバージョン {version} が入っていない（{why}）",
                        version = fixed,
                        why = why
                    ),
                );
            }
        };
        let problems = if pin::exe::place_executable(&place).is_file() {
            Vec::new()
        } else {
            vec![msg!(
                "doctor.pin.no_executable",
                "ディレクトリ（{place}）に {executable} の実行ファイルが無い",
                place = place.display(),
                executable = data::EXECUTABLE
            )]
        };
        Install {
            version: fixed,
            place: Some(place),
            problems,
        }
    })
}

/// The command that installs the pinned version (typed inside the clone).
pub fn install_command() -> String {
    install_command_in(pin::mise::in_cloud_session())
}

/// In a cloud session the bootstrap installs it: a plain `mise install` there cannot fetch it.
fn install_command_in(cloud: bool) -> String {
    if cloud {
        format!("{} install", crate::githooks::ENTRY)
    } else {
        format!("mise install {}", pin::TOOL)
    }
}

/// The remediation when the pinned version cannot be launched. If conf.d is missing, fix that before installing.
pub fn env_remediation(problems: &[String]) -> String {
    let joined = notes(problems);
    match pin::files::read_version(root()) {
        None => joined,
        Some(fixed) if fixed.is_empty() && pin::files::has_conflict_mark(root()) => msg!(
            "doctor.pin.conflict_fix",
            "{problems}。{ways}",
            problems = joined,
            ways = pin::files::conflict_ways(root(), pin::files::Marked::Pin)
        ),
        Some(fixed) if fixed.is_empty() => msg!(
            "doctor.pin.written_by",
            "{problems}。harness init か harness sync --to <tag> で書き込む",
            problems = joined
        ),
        Some(_) => msg!(
            "doctor.pin.cannot_start",
            "固定したバージョンを起動できない（{problems}）。clone の中で {command} を実行する",
            problems = joined,
            command = install_command()
        ),
    }
}

/// Whether the pinned version in a clone in the package form is a version before the one that delivers bootstrap under
/// the name `githooks::ENTRY` (before `githooks::BOOTSTRAP_SINCE`). If so, the delivered bootstrap and wiring use the
/// previous names (`githooks::PREVIOUS_ENTRIES`).
pub fn pinned_before_bootstrap() -> bool {
    !is_harness() && pin::version::newer(crate::githooks::BOOTSTRAP_SINCE, &harness_install().version)
}

/// The remediation for a clone in the package form where bootstrap (`githooks::ENTRY`) is missing, the pinned version is
/// a version before the one that delivers bootstrap under that name (before `githooks::BOOTSTRAP_SINCE`), and a
/// bootstrap with the previous name exists. None otherwise. A plain sync is not suggested because it does not fix this.
/// The bootstrap looks missing in this clone because doctor is run with a version newer than the pin, and the sync of
/// the pinned version only re-delivers the bootstrap with the previous name, while a plain sync with a version
/// different from the pin stops at the version check (→
/// docs/decisions/sync.md#素の-sync-は固定したバージョンと違う実行ファイルでは何も書かず止める).
pub fn previous_bootstrap_fix() -> Option<String> {
    let root = root();
    if root.join(crate::githooks::ENTRY).is_file() || !pinned_before_bootstrap() {
        return None;
    }
    let fixed = &harness_install().version;
    let previous = crate::githooks::PREVIOUS_ENTRIES
        .iter()
        .find(|rel| root.join(rel).is_file())?;
    Some(msg!(
        "doctor.bootstrap.previous",
        "固定したバージョン（{fixed}）の bootstrap は、以前の名前の {previous} である。固定したバージョンで点検するなら {previous} doctor を実行し、バージョンをそろえるなら harness sync --to を実行する",
        fixed = pin::version::tag_form(fixed),
        previous = previous
    ))
}

/// In a clone in the package form, the reason that hooks and subcommands are not launched when bootstrap
/// (`githooks::ENTRY`) is missing (including the remediation). None if it exists. T10 and the C items that launch hooks
/// print the same text (→ docs/decisions/doctor.md#bootstrap-が無い-clone-では-hook-を起動せず-t10-の-1-件に数える).
pub fn bootstrap_missing() -> Option<String> {
    if root().join(crate::githooks::ENTRY).is_file() {
        return None;
    }
    let fix = previous_bootstrap_fix().unwrap_or_else(|| msg!("doctor.bootstrap.deliver", "harness sync で配布する"));
    Some(msg!(
        "doctor.bootstrap.missing",
        "bootstrap（{path}）が無いので起動しない（{fix}）",
        path = crate::githooks::ENTRY,
        fix = fix
    ))
}

/// The reason that the "invocation" cell is not checked when the pinned version cannot be launched (the "installed" cell failed).
pub fn env_cascade_reason() -> String {
    env_cascade_reason_in(i18n::language::current())
}

/// `env_cascade_reason()` in a given language (a declaration of conditions renders its reasons in the language it is given).
fn env_cascade_reason_in(lang: Lang) -> String {
    msg_in!(
        lang,
        "doctor.env_problem.cascade",
        "「実体」が fail（固定したバージョンを起動できない）なので、「動作」は確認していない"
    )
}

/// The reason of an exception whose sentence is `env_cascade_reason_in()` (it takes no argument).
pub fn cascade_env_reason(lang: Lang, _: &str) -> String {
    env_cascade_reason_in(lang)
}

/// Launches a subcommand of the binary at the location of the pinned version, at the root of this clone. None if there
/// is no such location.
pub fn run_placed(args: &[&str]) -> Option<Ran> {
    let install = harness_install();
    let place = install.place.as_ref().filter(|_| install.problems.is_empty())?;
    let program = pin::exe::place_executable(place).to_string_lossy().into_owned();
    let mut argv = vec![program.as_str()];
    argv.extend_from_slice(args);
    Some(run(&argv, root()))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Passing example: outside a cloud session mise installs the pin. In a cloud session that command cannot fetch it, and the
    // bootstrap does.
    #[test]
    fn the_command_for_the_pinned_harness_fits_the_kind_of_session() {
        assert_eq!(install_command_in(false), format!("mise install {}", pin::TOOL));
        assert_eq!(install_command_in(true), ".agents/harness/bin/bootstrap install");
    }
}
