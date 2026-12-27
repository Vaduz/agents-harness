//! The probe that doctor (C32) starts a linter with: a file with no finding and a file with a finding, and what the linter
//! said on each.

use std::path::Path;

use super::launch::{Job, run_linter_in};
use crate::languages;

/// How long doctor waits for one run of a probe (seconds).
pub const PROBE_TIMEOUT: u64 = 20;

/// What one probe saw: the exit code on the file with no finding, the exit code on the file with a finding, and the output
/// of the first when it failed. An exit code is None when that run did not end within `PROBE_TIMEOUT` (it was cut off, so
/// it has no exit code, and a cut-off run is not told as a failure of the linter).
#[derive(Debug, PartialEq, Eq)]
pub struct Probed {
    pub clean_exit: Option<i32>,
    pub flawed_exit: Option<i32>,
    pub clean_output: String,
}

impl Probed {
    /// The linter starts, accepts the file with no finding and reports the file with a finding.
    pub fn works(&self) -> bool {
        self.clean_exit == Some(0) && self.flawed_exit.is_some_and(|code| code != 0)
    }

    /// The probe found a fault that does not depend on how long a run took: the file with no finding ended with a non-zero
    /// code, or the file with a finding ended with 0. (A run that was cut off says nothing, so a fault in the other run is
    /// still a fault.)
    fn faulty(&self) -> bool {
        self.clean_exit.is_some_and(|code| code != 0) || (self.clean_exit == Some(0) && self.flawed_exit == Some(0))
    }

    /// Some run was cut off at `PROBE_TIMEOUT` and the other did not show a fault, so whether the linter works is not
    /// known.
    pub fn timed_out(&self) -> bool {
        !self.faulty() && (self.clean_exit.is_none() || self.flawed_exit.is_none())
    }
}

/// Starts the resolved `binary` of `name` on its probe files in temporary directories under `scratch` (one directory per
/// file, so that the same relative path serves both), and returns what it saw. The tools are resolved from `resolve_root`
/// (the clone), and nothing of the clone is read or written. When a probe file cannot be prepared, nothing is started and
/// the error is the place that failed and why (a half-prepared probe is not returned).
pub fn probe(resolve_root: &Path, scratch: &Path, name: &'static str, binary: &str) -> Result<Probed, String> {
    let spec = languages::linters::linter(name).ok_or_else(|| format!("{name}: not in the table"))?;
    let mut prepared = Vec::new();
    for (label, content) in [("clean", spec.probe.clean), ("flawed", spec.probe.flawed)] {
        let dir = scratch.join(name).join(label);
        let file = dir.join(spec.probe.path);
        let parent = file.parent().unwrap_or(&dir);
        std::fs::create_dir_all(parent).map_err(|err| format!("{}: {err}", parent.display()))?;
        std::fs::write(&file, content).map_err(|err| format!("{}: {err}", file.display()))?;
        prepared.push(dir);
    }
    let paths = [spec.probe.path.to_string()];
    let mut exits: Vec<_> = prepared
        .iter()
        .map(|dir| {
            let job = Job {
                name,
                binary,
                paths: &paths,
            };
            run_linter_in(resolve_root, dir, job, PROBE_TIMEOUT)
        })
        .collect();
    let flawed = exits.pop().ok_or_else(|| format!("{name}: no result"))?;
    let clean = exits.pop().ok_or_else(|| format!("{name}: no result"))?;
    Ok(Probed {
        clean_exit: (!clean.timed_out).then_some(clean.exit),
        flawed_exit: (!flawed.timed_out).then_some(flawed.exit),
        clean_output: if clean.timed_out { String::new() } else { clean.output },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // What a probe says is read from its two runs; a run that was cut off (None) says nothing. Works: clean 0 and flawed
    // not 0. A fault that stands: clean not 0, or clean 0 with flawed 0, also when the other run was cut off (the clean run
    // that fails is a fault whatever the flawed run did). Not known: a cut-off run with no fault shown by the other.
    #[test]
    fn a_probe_with_a_cut_off_run_is_not_known_unless_the_other_run_shows_a_fault() {
        let probed = |clean_exit, flawed_exit| Probed {
            clean_exit,
            flawed_exit,
            clean_output: String::new(),
        };
        let works = probed(Some(0), Some(1));
        assert!(works.works() && !works.faulty() && !works.timed_out());
        for faulty in [
            probed(Some(1), Some(1)),
            probed(Some(127), None),
            probed(Some(0), Some(0)),
        ] {
            assert!(!faulty.works() && faulty.faulty() && !faulty.timed_out(), "{faulty:?}");
        }
        for unknown in [
            probed(None, Some(1)),
            probed(None, None),
            probed(Some(0), None),
            probed(None, Some(0)),
        ] {
            assert!(
                !unknown.works() && !unknown.faulty() && unknown.timed_out(),
                "{unknown:?}"
            );
        }
    }
}
