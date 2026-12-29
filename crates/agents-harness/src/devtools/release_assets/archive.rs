//! The asset of one target: writing the ustar and compressing it, the .sha256, and reading the ustar back to check its
//! contents against the rule (exactly harness and the notice files, regular files, 0755 for harness and 0644 for the
//! notices, owner 0/0, the commit's time).

use std::fs;
use std::path::Path;

use super::licenses::Notices;
use super::{BINARY, asset_name, run};
use crate::devtools::release_rows::Row;
use crate::sha256;

/// The permission of harness inside the tar.gz, and of the notice files beside it.
const MODE: u32 = 0o755;
const NOTICE_MODE: u32 = 0o644;

/// One file of an asset: its name, permission and contents.
struct Member<'a> {
    name: &'a str,
    mode: u32,
    data: &'a [u8],
}

/// The files of an asset, in the order they are written: harness first, then the notices.
fn members<'a>(binary: &'a [u8], notices: &'a Notices) -> Vec<Member<'a>> {
    let mut out = vec![Member {
        name: BINARY,
        mode: MODE,
        data: binary,
    }];
    out.extend(notices.iter().map(|(name, data)| Member {
        name,
        mode: NOTICE_MODE,
        data,
    }));
    out
}

/// Writes a tar.gz with `binary` and `notices` placed directly under the root to `out`, and also writes the .sha256
/// in sha256sum format. Returns the sha256.
pub(super) fn write_asset(
    out: &Path,
    target: &str,
    binary: &Path,
    notices: &Notices,
    time: u64,
) -> Result<String, String> {
    let asset = asset_name(target);
    let tar = out.join(asset.trim_end_matches(".gz"));
    let tar_text = tar.display().to_string();
    let data = fs::read(binary).map_err(|err| format!("{} を読めない: {err}", binary.display()))?;
    fs::write(&tar, archive(&members(&data, notices), time)?).map_err(|err| format!("{tar_text} を書けない: {err}"))?;
    // -n omits the original name and time (so the same contents give the same bytes). The .tar is removed after
    // compression.
    run("gzip", &["-n", "-9", &tar_text], out)?;
    let compressed = fs::read(out.join(&asset)).map_err(|err| format!("{asset} を読めない: {err}"))?;
    let sum = sha256::hex(&compressed);
    let line = format!("{sum}  {asset}\n");
    fs::write(out.join(format!("{asset}.sha256")), &line).map_err(|err| format!("{asset}.sha256 を書けない: {err}"))?;
    Ok(sum)
}

/// The ustar header of one regular file, with fixed metadata.
fn header(member: &Member, time: u64) -> Result<[u8; 512], String> {
    let mut header = [0u8; 512];
    header[..member.name.len()].copy_from_slice(member.name.as_bytes());
    for (at, width, value) in [
        (100, 8, u64::from(member.mode)),
        (108, 8, 0),
        (116, 8, 0),
        (124, 12, member.data.len() as u64),
        (136, 12, time),
    ] {
        let field = format!("{value:0width$o}\0", width = width - 1);
        if field.len() != width {
            return Err("ustar の数値フィールドに収まらない".to_string());
        }
        header[at..at + width].copy_from_slice(field.as_bytes());
    }
    header[156] = b'0';
    header[257..263].copy_from_slice(b"ustar\0");
    header[263..265].copy_from_slice(b"00");
    header[148..156].fill(b' ');
    let checksum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
    header[148..156].copy_from_slice(format!("{checksum:06o}\0 ").as_bytes());
    Ok(header)
}

/// Builds a ustar that holds the files, with fixed metadata. It does not depend on differences in BSD/GNU tar
/// options.
fn archive(members: &[Member], time: u64) -> Result<Vec<u8>, String> {
    let mut tar = Vec::new();
    for member in members {
        tar.extend_from_slice(&header(member, time)?);
        tar.extend_from_slice(member.data);
        tar.resize(tar.len().div_ceil(512) * 512, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    Ok(tar)
}

/// One entry of a ustar (only the fields used for verification).
struct Entry {
    name: String,
    kind: u8,
    mode: u64,
    uid: u64,
    gid: u64,
    mtime: u64,
    data: Vec<u8>,
}

/// The string of a NUL-terminated field.
fn text_field(field: &[u8]) -> String {
    let end = field.iter().position(|byte| *byte == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// A field of an octal number (terminated by a space and NUL). None if it cannot be read.
fn octal_field(field: &[u8]) -> Option<u64> {
    let text = text_field(field);
    let text = text.trim_matches([' ', '\0']);
    if text.is_empty() {
        return Some(0);
    }
    u64::from_str_radix(text, 8).ok()
}

/// The sequence of entries of an uncompressed tar. Returns the reason if it is not in ustar form.
fn entries(tar: &[u8]) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 512 <= tar.len() {
        let header = &tar[at..at + 512];
        if header.iter().all(|byte| *byte == 0) {
            return Ok(out);
        }
        if &header[257..262] != b"ustar" {
            return Err("ustar の形でない".to_string());
        }
        let number = |range: std::ops::Range<usize>, what: &str| {
            octal_field(&header[range]).ok_or_else(|| format!("{what}を読めない"))
        };
        let size = usize::try_from(number(124..136, "大きさ")?).map_err(|_| "大きさが大きすぎる".to_string())?;
        let start = at + 512;
        let end = start
            .checked_add(size)
            .filter(|end| *end <= tar.len())
            .ok_or("中身が途中で切れている")?;
        let prefix = text_field(&header[345..500]);
        let name = text_field(&header[0..100]);
        out.push(Entry {
            name: if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            },
            kind: header[156],
            mode: number(100..108, "権限")?,
            uid: number(108..116, "所有者")?,
            gid: number(116..124, "グループ")?,
            mtime: number(136..148, "時刻")?,
            data: tar[start..end].to_vec(),
        });
        at = start + size.div_ceil(512) * 512;
    }
    Err("終端のブロックが無い".to_string())
}

/// Where an uncompressed tar breaks the rule (exactly the files of `want` in that order, each a regular file with its
/// permission, owner 0/0, time equal to `time` and the same contents). Empty if it conforms.
fn inspect(tar: &[u8], time: u64, want: &[Member]) -> Vec<String> {
    let found = match entries(tar) {
        Ok(found) => found,
        Err(why) => return vec![why],
    };
    let mut out = Vec::new();
    let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
    let wanted: Vec<&str> = want.iter().map(|member| member.name).collect();
    if names != wanted {
        out.push(format!("中身が {}（{} でない）", names.join("・"), wanted.join("・")));
    }
    for entry in &found {
        let Some(member) = want.iter().find(|member| member.name == entry.name) else {
            continue;
        };
        if entry.kind != b'0' && entry.kind != 0 {
            out.push(format!("{} が通常のファイルでない", entry.name));
        }
        if entry.mode & 0o7777 != u64::from(member.mode) {
            out.push(format!(
                "{} の権限が {:o}（{:o} でない）",
                entry.name,
                entry.mode & 0o7777,
                member.mode
            ));
        }
        if (entry.uid, entry.gid) != (0, 0) {
            out.push(format!(
                "{} の所有者が {}/{}（0/0 でない）",
                entry.name, entry.uid, entry.gid
            ));
        }
        if entry.mtime != time {
            out.push(format!(
                "{} の時刻が {}（commit の時刻 {time} と違う）",
                entry.name, entry.mtime
            ));
        }
        if entry.data != member.data {
            out.push(format!("{} の中身が書いたものと違う", entry.name));
        }
    }
    out
}

/// The row for the written tar.gz, decompressed and its contents verified.
pub(super) fn content_row(out: &Path, target: &str, binary: &Path, notices: &Notices, time: u64) -> Row {
    let asset = asset_name(target);
    let checked = run("gzip", &["-dc", &asset], out).and_then(|tar| {
        let built = fs::read(binary).map_err(|err| format!("{} を読めない: {err}", binary.display()))?;
        Ok(inspect(&tar, time, &members(&built, notices)))
    });
    match checked {
        Ok(problems) if problems.is_empty() => {
            let names: Vec<&str> = notices.iter().map(|(name, _)| *name).collect();
            Row::pass(format!(
                "中身: {asset}（{BINARY} {MODE:o} と {} {NOTICE_MODE:o}・所有者 0/0・時刻 {time}）",
                names.join("・")
            ))
        }
        Ok(problems) => Row::fail(format!("中身: {asset}（{}）", problems.join("・"))),
        Err(why) => Row::fail(format!("中身: {asset}（{why}）")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tempdir::TempDir;

    /// One entry's (name, permission, owner, group, time, contents).
    type Item<'a> = (&'a str, u32, u32, u32, u64, &'a [u8]);

    /// A ustar with the entries in sequence (makes the pairs for the decision table. The header fields are laid out the
    /// same as GNU tar's --format=ustar).
    fn ustar(items: &[Item]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, mode, uid, gid, mtime, data) in items {
            let mut header = [0u8; 512];
            header[..name.len()].copy_from_slice(name.as_bytes());
            let mut put = |at: usize, width: usize, value: u64| {
                let text = format!("{value:0width$o}\0", width = width - 1);
                header[at..at + width].copy_from_slice(text.as_bytes());
            };
            put(100, 8, u64::from(*mode));
            put(108, 8, u64::from(*uid));
            put(116, 8, u64::from(*gid));
            put(124, 12, data.len() as u64);
            put(136, 12, *mtime);
            header[156] = b'0';
            header[257..263].copy_from_slice(b"ustar\0");
            header[263..265].copy_from_slice(b"00");
            header[148..156].copy_from_slice(b"        ");
            let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            out.extend_from_slice(&header);
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    const BIN: &[u8] = b"#!/bin/sh\necho harness\n";

    const TIME: u64 = 1_790_000_000;

    const NOTE: &[u8] = b"notice\n";

    fn want() -> [Member<'static>; 2] {
        [
            Member {
                name: "harness",
                mode: 0o755,
                data: BIN,
            },
            Member {
                name: "LICENSE",
                mode: 0o644,
                data: NOTE,
            },
        ]
    }

    const HARNESS: Item = ("harness", 0o755, 0, 0, TIME, BIN);
    const LICENSE: Item = ("LICENSE", 0o644, 0, 0, TIME, NOTE);

    fn problems(items: &[Item]) -> Vec<String> {
        inspect(&ustar(items), TIME, &want())
    }

    #[test]
    fn archive_writer_preserves_metadata_and_rejects_overflow() {
        assert_eq!(
            inspect(&archive(&want(), TIME).unwrap(), TIME, &want()),
            Vec::<String>::new()
        );
        assert!(archive(&want(), u64::MAX).is_err());
    }

    #[test]
    fn rule_abiding_archive_passes() {
        assert_eq!(problems(&[HARNESS, LICENSE]), Vec::<String>::new());
    }

    // The aarch64 Linux target has one file more than the others (→ licenses::glibc). The written tar.gz is read back with
    // the files of its own target, and the row names them.
    #[test]
    fn archives_of_four_and_of_five_files_are_written_and_read_back() {
        let dir = TempDir::new("agents-harness-archive-").unwrap();
        let binary = dir.path.join("harness-binary");
        fs::write(&binary, BIN).unwrap();
        let notice = |name: &'static str| (name, NOTE.to_vec());
        let four: Notices = vec![
            notice("LICENSE"),
            notice("THIRD-PARTY-LICENSES.txt"),
            notice("RUST-STD.html"),
        ];
        let mut five = four.clone();
        five.push(notice("GLIBC-START-SOURCE.txt"));
        for (target, notices) in [("four", &four), ("five", &five)] {
            write_asset(&dir.path, target, &binary, notices, TIME).unwrap();
            let row = content_row(&dir.path, target, &binary, notices, TIME);
            assert!(row.ok, "{}", row.text);
            let listed = notices.iter().map(|(name, _)| *name).collect::<Vec<_>>().join("・");
            assert!(row.text.contains(&listed), "{}", row.text);
        }
        // An archive that has the files of the other kind of target fails, in both directions.
        for (target, notices) in [("four", &five), ("five", &four)] {
            let row = content_row(&dir.path, target, &binary, notices, TIME);
            assert!(!row.ok && row.text.contains("中身が "), "{}", row.text);
        }
    }

    #[test]
    fn a_missing_extra_or_reordered_file_fails() {
        for (items, names) in [
            (vec![HARNESS], "harness"),
            (
                vec![HARNESS, LICENSE, ("README", 0o644, 0, 0, TIME, NOTE)],
                "harness・LICENSE・README",
            ),
            (vec![LICENSE, HARNESS], "LICENSE・harness"),
            (
                vec![("bin/harness", 0o755, 0, 0, TIME, BIN), LICENSE],
                "bin/harness・LICENSE",
            ),
        ] {
            let found = problems(&items);
            assert!(
                found.contains(&format!("中身が {names}（harness・LICENSE でない）")),
                "{found:?}"
            );
        }
    }

    #[test]
    fn non_root_owner_fails() {
        assert_eq!(
            problems(&[("harness", 0o755, 1000, 1000, TIME, BIN), LICENSE]),
            vec!["harness の所有者が 1000/1000（0/0 でない）".to_string()]
        );
    }

    #[test]
    fn other_time_fails() {
        assert_eq!(
            problems(&[HARNESS, ("LICENSE", 0o644, 0, 0, TIME + 1, NOTE)]),
            vec![format!("LICENSE の時刻が {}（commit の時刻 {TIME} と違う）", TIME + 1)]
        );
    }

    #[test]
    fn other_mode_and_content_fail() {
        assert_eq!(
            problems(&[
                ("harness", 0o644, 0, 0, TIME, b"other"),
                ("LICENSE", 0o755, 0, 0, TIME, NOTE)
            ]),
            vec![
                "harness の権限が 644（755 でない）".to_string(),
                "harness の中身が書いたものと違う".to_string(),
                "LICENSE の権限が 755（644 でない）".to_string(),
            ]
        );
    }

    #[test]
    fn truncated_or_foreign_archive_fails() {
        let tar = ustar(&[HARNESS]);
        assert_eq!(
            inspect(&tar[..512], TIME, &want()),
            vec!["中身が途中で切れている".to_string()]
        );
        let mut foreign = tar.clone();
        foreign[257..263].copy_from_slice(b"xxxxx\0");
        assert_eq!(inspect(&foreign, TIME, &want()), vec!["ustar の形でない".to_string()]);
    }
}
