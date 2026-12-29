//! Checking the built executable: whether it holds the path of the clone or of the downloaded crates, whether a linux-gnu one needs
//! a newer glibc than the pinned one, whether it takes its `malloc` from the libc of the machine, and whether the executable extracted from the tar.gz for this machine answers `--version`
//! with the version of the name.

use std::fs;
use std::path::{Path, PathBuf};

use super::{BINARY, GLIBC_VERSION, NO_TAG, PACKAGE, TARGET_FLAG, TARGETS, asset_name, is_gnu, run};
use crate::devtools::release_rows::Row;

fn host_target(os: &str, arch: &str) -> Option<&'static str> {
    let suffix = match os {
        "linux" => "-unknown-linux-gnu",
        "macos" => "-apple-darwin",
        _ => return None,
    };
    TARGETS
        .iter()
        .copied()
        .find(|target| target.split('-').next() == Some(arch) && target.ends_with(suffix))
}

/// The paths in `places` that appear in the bytes of `binary`. A path of the build location in the executable makes the bytes depend on where
/// it was built (→ docs/decisions/release.md#release-の資産は-cargo-zigbuild-で作り同じ-commit-から同じバイト列になる形にする).
fn embedded_paths(binary: &[u8], places: &[PathBuf]) -> Vec<String> {
    places
        .iter()
        .filter(|place| {
            let bytes = place.as_os_str().as_encoded_bytes();
            !bytes.is_empty() && binary.windows(bytes.len()).any(|window| window == bytes)
        })
        .map(|place| place.display().to_string())
        .collect()
}

/// The row that says whether the executable built for `target` holds the path of the clone or of the downloaded crates.
pub(super) fn path_row(target: &str, binary: &Path, places: &[PathBuf]) -> Row {
    match fs::read(binary) {
        Ok(bytes) => {
            let found = embedded_paths(&bytes, places);
            if found.is_empty() {
                Row::pass(format!(
                    "埋め込みパス: {target}（ビルドしたディレクトリのパスを含まない）"
                ))
            } else {
                Row::fail(format!(
                    "埋め込みパス: {target}（{} を含む。ディレクトリが違うと同じバイト列にならない）",
                    found.join("・")
                ))
            }
        }
        Err(err) => Row::fail(format!(
            "埋め込みパス: {target}（{} を読めない: {err}）",
            binary.display()
        )),
    }
}

/// The highest glibc version, as (major, minor), among the names `GLIBC_<major>.<minor>[.<patch>]` in `binary` (the version names of the dynamic symbols
/// it needs, which the dynamic loader checks). A name counts only as a whole string between NULs, as it stands in the string table of the executable: the same
/// characters inside a text that the executable holds (a help message that quotes `GLIBC_2.34`) are not a requirement. None if there is no such name. The patch is not read: the
/// only names that have one are `GLIBC_2.2.5` and `GLIBC_2.3.2`/`2.3.3`/`2.3.4`, which are below the pinned version as long as its minor is above 3.
fn highest_glibc(binary: &[u8]) -> Option<(u32, u32)> {
    let number = |text: &str| {
        (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    binary
        .split(|byte| *byte == 0)
        .filter_map(|chunk| {
            let text = std::str::from_utf8(chunk.strip_prefix(b"GLIBC_")?).ok()?;
            let mut parts = text.split('.');
            let (major, minor) = (number(parts.next()?)?, number(parts.next()?)?);
            let patch_ok = parts.next().is_none_or(|patch| number(patch).is_some());
            (patch_ok && parts.next().is_none()).then_some((major, minor))
        })
        .max()
}

/// The row that says whether the executable built for a linux-gnu `target` needs a glibc newer than `GLIBC_VERSION` (None for the other targets).
/// An executable in which no version is read fails too: a check that sees nothing proves nothing.
pub(super) fn glibc_row(target: &str, binary: &Path) -> Option<Row> {
    if !is_gnu(target) {
        return None;
    }
    let (major, minor) = GLIBC_VERSION;
    Some(match fs::read(binary) {
        Ok(bytes) => match highest_glibc(&bytes) {
            Some(found) if found <= GLIBC_VERSION => Row::pass(format!(
                "glibc: {target}（必要な GLIBC は {}.{} まで。固定は {major}.{minor}）",
                found.0, found.1
            )),
            Some(found) => Row::fail(format!(
                "glibc: {target}（GLIBC_{}.{} が必要。固定した {major}.{minor} より新しく、古い glibc のマシンで起動しない）",
                found.0, found.1
            )),
            None => Row::fail(format!(
                "glibc: {target}（GLIBC のバージョンの文字列を 1 つも読めない。動的リンクの実行ファイルでない）"
            )),
        },
        Err(err) => Row::fail(format!("glibc: {target}（{} を読めない: {err}）", binary.display())),
    })
}

/// The names that show an executable takes its `malloc` from the libc of the machine it runs on: the library it links dynamically and the allocator symbol it
/// imports from it, as (library, symbol). Linux: `libc.so.6` (a `DT_NEEDED` name) and `malloc`. macOS: `/usr/lib/libSystem.B.dylib` (a dylib load command) and
/// `_malloc`. None for a target of another OS.
fn system_malloc_names(target: &str) -> Option<(&'static str, &'static str)> {
    if target.contains("-linux-") {
        Some(("libc.so.6", "malloc"))
    } else if target.ends_with("-apple-darwin") {
        Some(("/usr/lib/libSystem.B.dylib", "_malloc"))
    } else {
        None
    }
}

/// Whether `binary` holds `name` as a whole string between NULs, as the string tables of the executable hold the names it links and imports. The
/// same characters inside a text (a help message that quotes `malloc`) or inside a longer name (`free` in a symbol of the executable's own code) do not count.
fn has_name(binary: &[u8], name: &str) -> bool {
    binary.split(|byte| *byte == 0).any(|chunk| chunk == name.as_bytes())
}

/// What the dynamic symbol table of an ELF executable says about the symbol `name`.
#[derive(Debug, PartialEq)]
enum Dynsym {
    /// The file is not an ELF (the shell-script fakes of the decision table).
    NotElf,
    /// An ELF this reader cannot follow (not 64-bit little-endian, no section table, or no `.dynsym`), with the reason.
    Unreadable(&'static str),
    /// The symbol is not in `.dynsym`.
    Absent,
    /// The symbol is in `.dynsym`; true if the executable defines it, false if it imports it (section index 0).
    Present { defined: bool },
}

fn le(bytes: &[u8], at: usize, len: usize) -> Option<u64> {
    let part = bytes.get(at..at.checked_add(len)?)?;
    Some(part.iter().rev().fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte)))
}

/// Reads `.dynsym` of a 64-bit little-endian ELF (x86_64 and aarch64 read the same way; the executable is stripped but keeps its section table and `.dynsym`)
/// and says whether `name` is undefined (imported) or defined there.
fn dynsym_symbol(binary: &[u8], name: &str) -> Dynsym {
    if !binary.starts_with(b"\x7fELF") {
        return Dynsym::NotElf;
    }
    if binary.get(4) != Some(&2) || binary.get(5) != Some(&1) {
        return Dynsym::Unreadable("64 bit の little endian の ELF でない");
    }
    let (Some(table), Some(entry), Some(count)) = (le(binary, 0x28, 8), le(binary, 0x3a, 2), le(binary, 0x3c, 2))
    else {
        return Dynsym::Unreadable("ELF の見出しを読めない");
    };
    let section = |index: u64| usize::try_from(table.checked_add(index.checked_mul(entry)?)?).ok();
    for index in 0..count {
        let Some(head) = section(index) else { break };
        // sh_type 11 is SHT_DYNSYM.
        if le(binary, head + 4, 4) != Some(11) {
            continue;
        }
        let (Some(offset), Some(size), Some(link)) = (
            le(binary, head + 0x18, 8),
            le(binary, head + 0x20, 8),
            le(binary, head + 0x28, 4),
        ) else {
            return Dynsym::Unreadable("`.dynsym` の見出しを読めない");
        };
        let Some(strings) = section(link).and_then(|at| le(binary, at + 0x18, 8)) else {
            return Dynsym::Unreadable("`.dynsym` の文字列表を読めない");
        };
        let (Ok(offset), Ok(size), Ok(strings)) =
            (usize::try_from(offset), usize::try_from(size), usize::try_from(strings))
        else {
            return Dynsym::Unreadable("`.dynsym` の位置が大きすぎる");
        };
        for symbol in (0..size / 24).map(|number| offset + number * 24) {
            let (Some(at), Some(shndx)) = (le(binary, symbol, 4), le(binary, symbol + 6, 2)) else {
                return Dynsym::Unreadable("`.dynsym` の項目を読めない");
            };
            let start = strings.saturating_add(at as usize);
            let found = binary
                .get(start..)
                .is_some_and(|rest| rest.starts_with(name.as_bytes()) && rest.get(name.len()) == Some(&0));
            if found {
                return Dynsym::Present { defined: shndx != 0 };
            }
        }
        return Dynsym::Absent;
    }
    Dynsym::Unreadable("`.dynsym` が無い")
}

/// The row that says whether the executable built for `target` takes its `malloc` from the libc of the machine (None for the targets of another OS). It
/// fails when the library or the symbol is not there: an executable that links no libc dynamically carries its own libc, with its own `malloc`
/// (the musl assets of v2.15.0 to v2.50.2 carried the `malloc` of zig's libc, which kept growing in `harness watch`; → docs/decisions/release.md#release-の資産に入る-malloc-を作るたびに確認する).
pub(super) fn allocator_row(target: &str, binary: &Path) -> Option<Row> {
    let (library, symbol) = system_malloc_names(target)?;
    Some(match fs::read(binary) {
        Ok(bytes) => {
            let mut missing: Vec<String> = [library, symbol]
                .into_iter()
                .filter(|name| !has_name(&bytes, name))
                .map(|name| format!("`{name}`"))
                .collect();
            // A Linux executable that is an ELF is read further: `malloc` must be imported, not defined by the executable. A name in the string table says nothing about that.
            if missing.is_empty() && target.contains("-linux-") {
                match dynsym_symbol(&bytes, symbol) {
                    Dynsym::NotElf | Dynsym::Present { defined: false } => {}
                    Dynsym::Present { defined: true } => {
                        return Some(Row::fail(format!(
                            "malloc: {target}（`{symbol}` を実行ファイルが定義している。自前の malloc を含み、実行するマシンの libc の malloc を使わない）"
                        )));
                    }
                    Dynsym::Absent => missing.push(format!("`.dynsym` の `{symbol}`")),
                    Dynsym::Unreadable(why) => {
                        return Some(Row::fail(format!(
                            "malloc: {target}（{why}。`{symbol}` がインポートか定義かを読めない）"
                        )));
                    }
                }
            }
            if missing.is_empty() {
                Row::pass(format!(
                    "malloc: {target}（{library} にリンクし、{symbol} をインポートする。実行するマシンの libc の malloc を使う）"
                ))
            } else {
                Row::fail(format!(
                    "malloc: {target}（{} が無い。自前の libc と malloc を含み、実行するマシンの libc の malloc を使わない）",
                    missing.join("・")
                ))
            }
        }
        Err(err) => Row::fail(format!("malloc: {target}（{} を読めない: {err}）", binary.display())),
    })
}

/// The row for the answer of `--version` of the harness extracted from the tar.gz for this machine's arch. `want` is
/// the version to compare against (None with --no-tag).
///
/// `selected` is the targets that were built. When this machine's target is not among them, nothing is run and the row
/// passes.
pub(super) fn version_row(base: &Path, out: &Path, want: Option<&str>, selected: &[&str]) -> Row {
    let arch = std::env::consts::ARCH;
    let os = std::env::consts::OS;
    let Some(target) = host_target(os, arch) else {
        return Row::pass(format!(
            "バージョンの答え: 起動していない（このマシンの OS {os}・arch {arch} の target が無い）"
        ));
    };
    if !selected.contains(&target) {
        return Row::pass(format!(
            "バージョンの答え: 起動していない（このマシンの target {target} は {TARGET_FLAG} で除外した）"
        ));
    }
    let asset = asset_name(target);
    let scratch = base.join(format!(".check-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    let answered = fs::create_dir_all(&scratch)
        .map_err(|err| format!("展開するディレクトリを作れない: {err}"))
        .and_then(|()| {
            let file = out.join(&asset).display().to_string();
            let dir = scratch.display().to_string();
            run("tar", &["-xzf", &file, "-C", &dir], out)?;
            let exe = scratch.join(BINARY).display().to_string();
            run(&exe, &["--version"], &scratch)
        });
    let _ = fs::remove_dir_all(&scratch);
    let answer = match answered {
        Ok(stdout) => String::from_utf8_lossy(&stdout).trim().to_string(),
        Err(why) => return Row::fail(format!("バージョンの答え（{target}）: 起動できない（{why}）")),
    };
    match want {
        None => Row::pass(format!(
            "バージョンの答え（{target}）: {answer}（{NO_TAG} なので名前と比較していない）"
        )),
        Some(want) if answer == format!("{PACKAGE} {want}") => {
            Row::pass(format!("バージョンの答え（{target}）: {answer}"))
        }
        Some(want) => Row::fail(format!(
            "バージョンの答え（{target}）: {answer}（名前のバージョン {want} と違う）"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_selection_requires_os_and_arch() {
        assert_eq!(host_target("macos", "aarch64"), Some("aarch64-apple-darwin"));
        assert_eq!(host_target("macos", "x86_64"), None);
        assert_eq!(host_target("linux", "aarch64"), Some("aarch64-unknown-linux-gnu"));
        assert_eq!(host_target("linux", "x86_64"), Some("x86_64-unknown-linux-gnu"));
        assert_eq!(host_target("windows", "x86_64"), None);
        assert_eq!(host_target("macos", "other"), None);
    }

    #[test]
    fn the_highest_glibc_version_is_read_from_the_version_names() {
        // The highest of the names is taken, whatever their order, and a patch does not change the (major, minor).
        let names = b"\0GLIBC_2.2.5\0GLIBC_2.17\0GLIBC_2.3.4\0GLIBC_2.9\0GLIBC_PRIVATE\0".as_slice();
        assert_eq!(highest_glibc(names), Some((2, 17)));
        assert_eq!(highest_glibc(b"\0GLIBC_2.34\0"), Some((2, 34)));
        // 2.9 is below 2.17 although "9" is above "17" as text.
        assert_eq!(highest_glibc(b"\0GLIBC_2.17\0GLIBC_2.9\0"), Some((2, 17)));
        // Nothing to read: no name, a name with no number, a major with no minor, and a name with more parts than a patch.
        assert_eq!(highest_glibc(b"libc.so.6"), None);
        assert_eq!(highest_glibc(b"\0GLIBC_PRIVATE\0GLIBC_ABI_DT_RELR\0"), None);
        assert_eq!(
            highest_glibc(b"\0GLIBC_2\0GLIBC_2.\0GLIBC_2.x\0GLIBC_2.1.2.3\0GLIBC_+2.3\0"),
            None
        );
        // A name inside a text does not count (the help text of this program quotes one), and the same name between NULs does.
        let prose = "使う例（`GLIBC_2.34` のような文字列）\0GLIBC_2.2.5\0GLIBC_2.17\0";
        assert_eq!(highest_glibc(prose.as_bytes()), Some((2, 17)));
        assert_eq!(highest_glibc(b"text GLIBC_2.34 text\0GLIBC_2.17\0"), Some((2, 17)));
        assert_eq!(highest_glibc(b"text\0GLIBC_2.34\0text"), Some((2, 34)));
        // The patch is not read, so the pinned version must stay above the names that have one.
        assert!(GLIBC_VERSION > (2, 3));
    }

    #[test]
    fn a_linux_gnu_executable_that_needs_a_newer_glibc_than_the_pinned_one_fails() {
        let dir = crate::tempdir::TempDir::new("agents-harness-glibc-").unwrap();
        let binary = dir.path.join("harness");
        let (major, minor) = GLIBC_VERSION;
        let target = "x86_64-unknown-linux-gnu";
        // Example that fails: a name above the pinned version, and no name at all.
        fs::write(&binary, format!("\0GLIBC_2.2.5\0GLIBC_{major}.{}\0", minor + 1)).unwrap();
        let Row { ok, text } = glibc_row(target, &binary).unwrap();
        assert!(!ok && text.contains(&format!("GLIBC_{major}.{}", minor + 1)), "{text}");
        fs::write(&binary, "not linked to glibc").unwrap();
        assert!(!glibc_row(target, &binary).unwrap().ok);
        // Example that does not fail: names up to the pinned one.
        fs::write(&binary, format!("\0GLIBC_2.2.5\0GLIBC_{major}.{minor}\0")).unwrap();
        let Row { ok, text } = glibc_row(target, &binary).unwrap();
        assert!(ok && text.contains(&format!("{major}.{minor} まで")), "{text}");
        // The other targets have no such row, even for an executable that would fail it.
        fs::write(&binary, format!("\0GLIBC_{major}.{}\0", minor + 1)).unwrap();
        assert!(glibc_row("aarch64-apple-darwin", &binary).is_none());
    }

    #[test]
    fn an_executable_that_does_not_take_malloc_from_the_machine_libc_fails() {
        let dir = crate::tempdir::TempDir::new("agents-harness-malloc-").unwrap();
        let binary = dir.path.join("harness");
        let linux = "x86_64-unknown-linux-gnu";
        // Example that fails: the shape of the static musl asset of v2.50.2 (no libc.so.6, no malloc; a stray `free` among the names), and one name of the two missing.
        fs::write(&binary, b"\0free\0memcpy\0panic\0").unwrap();
        let Row { ok, text } = allocator_row(linux, &binary).unwrap();
        assert!(!ok && text.contains("`libc.so.6`・`malloc`"), "{text}");
        fs::write(&binary, b"\0libc.so.6\0free\0").unwrap();
        let Row { ok, text } = allocator_row(linux, &binary).unwrap();
        assert!(
            !ok && text.contains("`malloc`") && !text.contains("`libc.so.6`"),
            "{text}"
        );
        fs::write(&binary, b"\0malloc\0free\0").unwrap();
        assert!(!allocator_row("aarch64-unknown-linux-musl", &binary).unwrap().ok);
        // The names inside a text or a longer name do not count.
        fs::write(&binary, b"\0see libc.so.6 and malloc here\0my_malloc\0libc.so.6.1\0").unwrap();
        assert!(!allocator_row(linux, &binary).unwrap().ok);
        // Example that does not fail: the names of the glibc assets, with extra imports such as `mallopt`.
        fs::write(&binary, b"\0libc.so.6\0malloc\0free\0mallopt\0").unwrap();
        let Row { ok, text } = allocator_row(linux, &binary).unwrap();
        assert!(ok && text.contains("libc.so.6"), "{text}");
        // macOS: libSystem and `_malloc`.
        let mac = "aarch64-apple-darwin";
        fs::write(&binary, b"\0free\0").unwrap();
        assert!(!allocator_row(mac, &binary).unwrap().ok);
        fs::write(&binary, b"\0/usr/lib/libSystem.B.dylib\0_malloc\0").unwrap();
        assert!(allocator_row(mac, &binary).unwrap().ok);
        // A target of another OS has no such row, and an unreadable file fails.
        assert!(allocator_row("x86_64-pc-windows-gnu", &binary).is_none());
        assert!(!allocator_row(linux, &dir.path.join("none")).unwrap().ok);
    }

    /// A minimal 64-bit little-endian ELF with a `.dynsym` that holds the given (name, section index) symbols (0 is an import) and the NEEDED name and the names in its string table.
    fn elf_with(symbols: &[(&str, u16)]) -> Vec<u8> {
        let mut strings = vec![0u8];
        let mut dynsym = vec![0u8; 24];
        for name in std::iter::once("libc.so.6").chain(symbols.iter().map(|(name, _)| *name)) {
            let at = strings.len() as u32;
            strings.extend_from_slice(name.as_bytes());
            strings.push(0);
            if name != "libc.so.6" {
                let shndx = symbols.iter().find(|(n, _)| *n == name).unwrap().1;
                let mut entry = vec![0u8; 24];
                entry[..4].copy_from_slice(&at.to_le_bytes());
                entry[6..8].copy_from_slice(&shndx.to_le_bytes());
                dynsym.extend(entry);
            }
        }
        let (sym_at, str_at) = (64u64, 64 + dynsym.len() as u64);
        let table = str_at + strings.len() as u64;
        let mut out = vec![0u8; 64];
        out[..6].copy_from_slice(b"\x7fELF\x02\x01");
        out[0x28..0x30].copy_from_slice(&table.to_le_bytes());
        out[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
        out[0x3c..0x3e].copy_from_slice(&3u16.to_le_bytes());
        out.extend(&dynsym);
        out.extend(&strings);
        out.extend(vec![0u8; 64]);
        for (kind, offset, size, link) in [
            (11u32, sym_at, dynsym.len() as u64, 2u32),
            (3, str_at, strings.len() as u64, 0),
        ] {
            let mut head = vec![0u8; 64];
            head[4..8].copy_from_slice(&kind.to_le_bytes());
            head[0x18..0x20].copy_from_slice(&offset.to_le_bytes());
            head[0x20..0x28].copy_from_slice(&size.to_le_bytes());
            head[0x28..0x2c].copy_from_slice(&link.to_le_bytes());
            out.extend(head);
        }
        out
    }

    #[test]
    fn a_linux_elf_that_defines_malloc_itself_fails_and_one_that_imports_it_passes() {
        let dir = crate::tempdir::TempDir::new("agents-harness-dynsym-").unwrap();
        let binary = dir.path.join("harness");
        let linux = "x86_64-unknown-linux-gnu";
        // Example that fails: it links libc.so.6 and has the name `malloc`, but defines it (section index 1).
        let defined = elf_with(&[("malloc", 1), ("free", 0)]);
        assert_eq!(dynsym_symbol(&defined, "malloc"), Dynsym::Present { defined: true });
        fs::write(&binary, &defined).unwrap();
        let Row { ok, text } = allocator_row(linux, &binary).unwrap();
        assert!(!ok && text.contains("定義している"), "{text}");
        // Example that does not fail: it imports `malloc` (index 0), with other imports such as `mallopt`.
        let imported = elf_with(&[("malloc", 0), ("mallopt", 0), ("free", 0)]);
        assert_eq!(dynsym_symbol(&imported, "malloc"), Dynsym::Present { defined: false });
        fs::write(&binary, &imported).unwrap();
        assert!(allocator_row(linux, &binary).unwrap().ok);
        // `malloc` missing from `.dynsym` fails, and an ELF that cannot be followed fails; a file that is not an ELF is read by names only.
        let none = elf_with(&[("free", 0)]);
        assert_eq!(dynsym_symbol(&none, "malloc"), Dynsym::Absent);
        fs::write(&binary, &none).unwrap();
        assert!(!allocator_row(linux, &binary).unwrap().ok);
        let mut big_endian = imported.clone();
        big_endian[5] = 2;
        assert!(matches!(dynsym_symbol(&big_endian, "malloc"), Dynsym::Unreadable(_)));
        assert!(matches!(
            dynsym_symbol(&imported[..40], "malloc"),
            Dynsym::Unreadable(_)
        ));
        assert_eq!(dynsym_symbol(b"\0libc.so.6\0malloc\0", "malloc"), Dynsym::NotElf);
        // The prefix of another name is not `malloc`.
        assert_eq!(dynsym_symbol(&elf_with(&[("mallopt", 0)]), "malloc"), Dynsym::Absent);
    }

    #[test]
    fn build_places_in_the_executable_fail() {
        // Example that fails: the executable holds the path of the clone or of the downloaded crates.
        let places = [PathBuf::from("/work/clone"), PathBuf::from("/home/x/.cargo")];
        let dirty = b"\0panic at /work/clone/target/release/build/out\0".as_slice();
        assert_eq!(embedded_paths(dirty, &places), vec!["/work/clone".to_string()]);
        let both = b"/home/x/.cargo/registry/src/a.rs /work/clone/b".as_slice();
        assert_eq!(embedded_paths(both, &places).len(), 2);
        // Example that does not fail: only the rewritten name and relative paths.
        let clean = b"/cargo/registry/src/index/a.rs\0crates/agents-harness/src/main.rs".as_slice();
        assert!(embedded_paths(clean, &places).is_empty());
        // An empty path matches everything, so it is not counted.
        assert!(embedded_paths(clean, &[PathBuf::new()]).is_empty());
        // The row says which path it is.
        let dir = crate::tempdir::TempDir::new("agents-harness-paths-").unwrap();
        let binary = dir.path.join("harness");
        fs::write(&binary, dirty).unwrap();
        let Row { ok, text } = path_row("aarch64-apple-darwin", &binary, &places);
        assert!(!ok && text.contains("/work/clone"), "{text}");
        fs::write(&binary, clean).unwrap();
        assert!(path_row("aarch64-apple-darwin", &binary, &places).ok);
    }
}
