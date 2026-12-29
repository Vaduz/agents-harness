//! The form of a version (the tag name), and comparing versions.

use regex::Regex;

use crate::msg;

/// The written form of the version written in the pin (the same as the Release tag name, with a leading v). A version starting with a digit (such as `1.0.2`
/// in the answer of `mise latest`) gets a v added, and anything else (a version with a v, or a name not starting with a digit) is returned as it is with surrounding whitespace removed.
///
/// So that the 3 ways of writing, automatic upgrade (`mise latest` answers without the v), `sync --to`, and init, write the same version as the same bytes
/// (→ docs/decisions/sync.md#confd-の固定のバージョンは-tag-の名前v-付きにそろえて書く). If the written forms differ, the upgrade commits of several clones conflict on the one pin line and do not survive a rebase.
/// release-check creates only tags with a v, so adding a v never points at a different Release.
pub fn tag_form(version: &str) -> String {
    let version = version.trim();
    if version.starts_with(|head: char| head.is_ascii_digit()) {
        format!("v{version}")
    } else {
        version.to_string()
    }
}

/// The sequence of numbers of a version (`v0.3.0`, `0.3.0`, `v0.0.2-probe`). None if it cannot be read.
pub fn version_key(version: &str) -> Option<Vec<u64>> {
    let head = Regex::new(r"^v?(\d+(?:\.\d+)*)").ok()?.captures(version.trim())?;
    head.get(1)?.as_str().split('.').map(|part| part.parse().ok()).collect()
}

/// The reason a prerelease version (a leading v and the number sequence immediately followed by `-`. A semver prerelease) cannot be used for the pin. None if it can be used.
///
/// mise (2026.8.10, 2026.9.17) installs a prerelease version, with `mise install …@<tag>`, in a location named without the leading v,
/// but binds the conf.d value to a location named with the v kept. The `mise where` of the delivered bootstrap answers that it is not installed, and the harness cannot
/// be started (→ docs/decisions/sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む). Even if the bootstrap specifies the conf.d version explicitly it is the same, and `@v1.0.0-rc.1` does not bind to the location 1.0.0-rc.1, as measured. A name that does not start with a number sequence is not judged. release-check keeps accepting prereleases.
pub fn prerelease_refusal(version: &str) -> Option<String> {
    let head = Regex::new(r"^v?\d+(?:\.\d+)*-").ok()?;
    head.is_match(version.trim()).then(|| {
        msg!(
            "pin.prerelease",
            "{version} は prerelease のバージョンで、固定に使えない（mise は、インストール先のディレクトリと conf.d の値を別の名前に対応付けるので、配布した bootstrap が harness を起動できない）",
            version = version.trim()
        )
    })
}

/// Whether `candidate` is newer than `current`. If either cannot be read, or the sequences are equal, it is treated as not newer.
pub fn newer(candidate: &str, current: &str) -> bool {
    matches!((version_key(current), version_key(candidate)), (Some(have), Some(want)) if want > have)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_order() {
        assert_eq!(version_key("v0.3.0"), Some(vec![0, 3, 0]));
        assert_eq!(version_key("0.0.2-probe"), Some(vec![0, 0, 2]));
        assert_eq!(version_key("probe-121"), None);
        assert!(newer("v0.3.1", "v0.3.0"));
        assert!(!newer("v0.3.0", "v0.3.0"));
        assert!(!newer("probe", "v0.3.0"));
        assert!(newer("v0.10.0", "v0.9.9"));
    }

    #[test]
    fn prerelease_versions_are_refused() {
        // Failing example: a version where `-` immediately follows the number sequence.
        for version in ["v1.0.0-rc.1", "1.0.0-rc.1", "v0.0.1-probe", " v1.0.0-alpha "] {
            assert!(prerelease_refusal(version).is_some(), "{version}");
        }
        assert!(
            prerelease_refusal("v1.0.0-rc.1")
                .unwrap()
                .starts_with("v1.0.0-rc.1 は prerelease のバージョンで")
        );
        // Passing example: a non-prerelease version, and a name that does not start with a number sequence.
        for version in ["v1.0.0", "1.0.0", "v0.0.1", "probe-121", ""] {
            assert!(prerelease_refusal(version).is_none(), "{version}");
        }
    }

    #[test]
    fn tag_form_adds_the_v() {
        // Failing example: a version starting with a digit (the answer of mise latest) gets a v added.
        for (version, want) in [
            ("1.0.2", "v1.0.2"),
            (" 1.0.2 ", "v1.0.2"),
            ("0.0.1-probe", "v0.0.1-probe"),
        ] {
            assert_eq!(tag_form(version), want, "{version}");
        }
        // Passing example: a version with a v and a name not starting with a digit only have surrounding whitespace removed.
        for (version, want) in [
            ("v1.0.2", "v1.0.2"),
            (" v1.0.2 ", "v1.0.2"),
            ("probe-121", "probe-121"),
            ("", ""),
        ] {
            assert_eq!(tag_form(version), want, "{version}");
        }
    }
}
