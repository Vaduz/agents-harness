//! Whether a process has the same `HOME` as the reader that looks at it. Pure: the caller reads the environment.
//!
//! One judgement with four answers, shared by the events recorder and the list of sessions. The two agree on what is the same, what is different and what has ended, and each decides for itself what to do with "cannot tell"
//! (→ docs/decisions/events.md#試験の偽のセッションと隔離した測定のセッションはプロセスの-home-が違うので書かない): the recorder does not write such a session, the list shows it, because under-counting is the worse failure there.
//! A process that has ended is not one that cannot be told: neither of the two takes it.

use std::collections::BTreeMap;

/// Why the `HOME` of a process cannot be compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// This process cannot read its own environment, so there is no `/proc` (not Linux).
    NoProc,
    /// The environment of a living process cannot be read: another user's process, one that has only just started, or one with no variable at all.
    Unreadable,
    /// The reader has no `HOME`, so there is nothing to compare with.
    NoReaderHome,
    /// The process has no `HOME`.
    NoProcessHome,
}

/// What comparing the `HOME` of a process with the reader's says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeVerdict {
    Same,
    Different,
    /// The process has ended, or is ending: its environment is empty because there is no longer a process to read it from.
    Ended,
    CannotTell(Unknown),
}

/// Compares. `own_readable` is whether this process could read its own environment; `environ` is the environment of the process (empty when it could not be read). The checks run in the order of `Unknown`,
/// and `ended` (whether the process has ended or is ending) is asked only when `environ` is empty. It is asked **after** `environ` was read: a process that was ending at that read is still ending or gone,
/// so no process that ended is taken for one that cannot be told. The other order would leave that gap.
pub fn judge(
    own_home: Option<&str>,
    own_readable: bool,
    environ: &BTreeMap<String, String>,
    ended: impl FnOnce() -> bool,
) -> HomeVerdict {
    if !own_readable {
        return HomeVerdict::CannotTell(Unknown::NoProc);
    }
    if environ.is_empty() {
        return if ended() {
            HomeVerdict::Ended
        } else {
            HomeVerdict::CannotTell(Unknown::Unreadable)
        };
    }
    let Some(own) = own_home else {
        return HomeVerdict::CannotTell(Unknown::NoReaderHome);
    };
    match environ.get("HOME") {
        None => HomeVerdict::CannotTell(Unknown::NoProcessHome),
        Some(home) if home == own => HomeVerdict::Same,
        Some(_) => HomeVerdict::Different,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// The comparison for a process that has not ended.
    fn living(own_home: Option<&str>, own_readable: bool, environ: &BTreeMap<String, String>) -> HomeVerdict {
        judge(own_home, own_readable, environ, || false)
    }

    #[test]
    fn a_different_home_is_different_and_the_same_home_is_the_same() {
        assert_eq!(
            living(Some("/a"), true, &env(&[("HOME", "/b")])),
            HomeVerdict::Different
        );
        assert_eq!(living(Some("/a"), true, &env(&[("HOME", "/a")])), HomeVerdict::Same);
    }

    #[test]
    fn what_cannot_be_compared_says_why() {
        let with_home = env(&[("HOME", "/a")]);
        assert_eq!(
            living(Some("/a"), false, &with_home),
            HomeVerdict::CannotTell(Unknown::NoProc)
        );
        assert_eq!(
            living(Some("/a"), true, &env(&[])),
            HomeVerdict::CannotTell(Unknown::Unreadable)
        );
        assert_eq!(
            living(None, true, &with_home),
            HomeVerdict::CannotTell(Unknown::NoReaderHome)
        );
        assert_eq!(
            living(None, true, &env(&[("PATH", "/bin")])),
            HomeVerdict::CannotTell(Unknown::NoReaderHome)
        );
        assert_eq!(
            living(Some("/a"), true, &env(&[("PATH", "/bin")])),
            HomeVerdict::CannotTell(Unknown::NoProcessHome)
        );
    }

    #[test]
    fn an_empty_environment_is_ended_only_for_a_process_that_has_ended() {
        // Failing example: it ended. Passing example: it lives, so it cannot be told.
        assert_eq!(judge(Some("/a"), true, &env(&[]), || true), HomeVerdict::Ended);
        assert_eq!(
            judge(Some("/a"), true, &env(&[]), || false),
            HomeVerdict::CannotTell(Unknown::Unreadable)
        );
        // Whether it ended is not asked where the environment was read, nor where there is no `/proc` to ask.
        let not_asked = || unreachable!("not asked");
        assert_eq!(
            judge(Some("/a"), true, &env(&[("HOME", "/a")]), not_asked),
            HomeVerdict::Same
        );
        assert_eq!(
            judge(Some("/a"), false, &env(&[]), || unreachable!("not asked")),
            HomeVerdict::CannotTell(Unknown::NoProc)
        );
    }
}
