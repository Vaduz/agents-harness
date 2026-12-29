//! The hand-over of `init` to the executable of the latest Release (→
//! docs/decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる).
//!
//! The seeds are bundled in each executable and are applied only once, so a clone that starts from the seeds of an older
//! version never gets the later ones. When the version is omitted and the latest Release differs from the running version, the
//! run that writes installs the latest Release and starts its executable with the same arguments plus `--version <latest>`
//! (the version is given, so that executable does not ask for the latest again and applies its own seeds). Nothing has been
//! printed or written before this point.

use super::args::Options;
use super::decide::Decision;
use crate::agents::pinned;
use crate::{msg, pin};

/// How the hand-over ended.
pub(super) enum Handover {
    /// The executable of the latest Release ran; its exit code.
    Ran(i32),
    /// It could not be installed or started, with the reason. Nothing has been written.
    Failed(String),
}

/// The arguments the executable of the latest Release is started with: the ones given, with the version pinned.
fn child_args(opts: &Options, decision: &Decision) -> Vec<String> {
    let mut args = vec![
        "init".to_string(),
        "--target".to_string(),
        decision.root.display().to_string(),
        "--version".to_string(),
        decision.version.clone(),
    ];
    if let Some(lang) = opts.language {
        args.extend(["--language".to_string(), lang.code().to_string()]);
    }
    if opts.no_template {
        args.push("--no-template".to_string());
    }
    args
}

/// Installs the version to pin (if it is not installed) and runs `init` of its executable. The failure to install and the
/// failure to start come back as `Failed`, so that the caller can go on with the running version; a child that ran and
/// returned a code comes back as `Ran`, whatever the code.
pub(super) fn hand_over(opts: &Options, decision: &Decision) -> Handover {
    let root = &decision.root;
    let version = &decision.version;
    if let Err(why) = pin::mise::ensure_installed(root, version) {
        return Handover::Failed(msg!(
            "init.latest_install_failed",
            "mise で {tool}@{version} をインストールできない: {why}",
            tool = pin::TOOL,
            version = version,
            why = why
        ));
    }
    let place = match pin::mise::where_place(root, version) {
        Ok(place) => place,
        Err(why) => {
            return Handover::Failed(msg!(
                "init.latest_no_place",
                "{version} のインストール先を取得できない: {why}",
                version = version,
                why = why
            ));
        }
    };
    let args = child_args(opts, decision);
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let launched = pinned::launch(root, &place, &args, |name| {
        msg!(
            "init.handover",
            "最新の Release（{name}）の init に続きを任せる。そのバージョンを固定し、その seed を適用する",
            name = name
        )
    });
    match launched.status {
        Ok(status) => Handover::Ran(status.code().unwrap_or(1)),
        Err(err) => Handover::Failed(msg!(
            "init.latest_launch_failed",
            "最新の Release の init を起動できない: {why}",
            why = crate::reasons::os_error(&err, &launched.exe)
        )),
    }
}
