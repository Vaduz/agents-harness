//! Tests of the glibc step, with a fake zig: reading the manifests, sorting the files into the two sets, and the pairs of
//! each way what zig compiles can differ from the list.

use super::*;

const HEADER: &str = "libc/glibc/include/errno.h";
const OTHER: &str = "libc/glibc/stdlib/atexit.c";
const X86_START: &str = "libc/glibc/sysdeps/x86_64/start-2.33.S";

/// A manifest of zig's cache that holds the paths, in its layout (a directory byte, the path, NUL).
fn manifest(paths: &[&str]) -> Vec<u8> {
    let mut out = b"b\t\0\0".to_vec();
    for path in paths {
        out.push(4);
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(b"\0k\x04\0");
    }
    out
}

/// A fake lib directory with the files, and a fake zig that says it is there and writes the manifests of a link.
struct Zig {
    dir: TempDir,
}

impl Zig {
    fn new() -> Zig {
        let zig = Zig {
            dir: TempDir::new("agents-harness-fake-zig-").unwrap(),
        };
        for path in [START, HEADER, OTHER, X86_START] {
            zig.write(path, &format!("text of {path}\n"));
        }
        zig
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.dir.path.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn env(&self) -> impl Fn(&[&str]) -> Result<String, String> + '_ {
        |args| {
            if args == ["zig", "env"] {
                return Ok(format!(
                    ".{{\n    .zig_exe = \"zig\",\n    .lib_dir = \"{}\",\n}}\n",
                    self.dir.path.display()
                ));
            }
            let cache = args[0]
                .strip_prefix("ZIG_GLOBAL_CACHE_DIR=")
                .ok_or("cache の指定が無い")?;
            let dir = Path::new(cache).join("h");
            fs::create_dir_all(&dir).unwrap();
            // zig takes no vendor in the name of a target.
            let target = args[args.iter().position(|arg| *arg == "-target").unwrap() + 1];
            assert!(!target.contains("unknown"), "{target}");
            if target.starts_with("aarch64") {
                fs::write(dir.join("start"), manifest(&[START, HEADER])).unwrap();
            } else {
                fs::write(dir.join("start"), manifest(&[X86_START, HEADER])).unwrap();
            }
            fs::write(dir.join("other"), manifest(&[OTHER, HEADER])).unwrap();
            Ok(String::new())
        }
    }

    /// The `[glibc]` section that agrees with the files as they are now.
    fn recorded(&self) -> Recorded {
        let measured = measure(&self.env()).unwrap();
        Recorded {
            floor: "2.17".to_string(),
            start_source: digest(&measured.lib, &measured.closure).unwrap(),
            other_sources: digest(&measured.lib, &measured.others).unwrap(),
        }
    }
}

fn list(glibc: Option<Recorded>) -> List {
    List {
        rust: "1.0.0".to_string(),
        zig: "0.1.0".to_string(),
        crates: Vec::new(),
        others: Vec::new(),
        glibc,
    }
}

#[test]
fn a_path_is_read_from_its_start_to_the_nul() {
    let found = manifest_paths(&manifest(&[START, HEADER]));
    assert_eq!(found, BTreeSet::from([HEADER.to_string(), START.to_string()]));
    // "glibc/" holds "libc/" but does not start a path, and a path that is cut off is not one.
    assert!(manifest_paths(b"\x04xglibc/a.h\0").is_empty());
    assert!(manifest_paths(b"\x04libc/glibc/a.h").is_empty());
}

#[test]
fn the_start_file_and_what_it_includes_are_split_from_the_other_sources() {
    let measured = measure(&Zig::new().env()).unwrap();
    assert_eq!(measured.closure, [START, HEADER]);
    assert_eq!(measured.others, [OTHER, X86_START]);
    // A manifest that also holds another source is not the one of the start file alone.
    let combined = BTreeSet::from([START.to_string(), OTHER.to_string()]);
    assert!(sort_out(&[combined]).unwrap_err().contains(START));
}

#[test]
fn matching_files_give_the_source_with_each_path_before_its_text() {
    let zig = Zig::new();
    let (summary, source) = prepare(&list(Some(zig.recorded())), &zig.env()).unwrap();
    assert!(summary.contains("ソースを入れる 2 ファイル"), "{summary}");
    let source = String::from_utf8(source).unwrap();
    for path in [START, HEADER] {
        let at = source.find(&format!("{path}\n{}\n\ntext of {path}\n", "-".repeat(78)));
        assert!(at.is_some(), "{path}: {source}");
    }
    assert!(!source.contains(&format!("text of {OTHER}")), "{source}");
    assert!(source.contains("ZIG_LIB_DIR="), "{source}");
}

#[test]
fn a_changed_file_or_floor_fails_and_names_the_set() {
    let failure = |change: fn(&Zig, &mut Recorded)| {
        let zig = Zig::new();
        let mut recorded = zig.recorded();
        change(&zig, &mut recorded);
        prepare(&list(Some(recorded)), &zig.env()).unwrap_err().join("\n")
    };
    for (path, key, other_key) in [
        (START, "start_source", "other_sources"),
        (HEADER, "start_source", "other_sources"),
        (OTHER, "other_sources", "start_source"),
        (X86_START, "other_sources", "start_source"),
    ] {
        let zig = Zig::new();
        let recorded = zig.recorded();
        zig.write(path, "changed\n");
        let found = prepare(&list(Some(recorded)), &zig.env()).unwrap_err().join("\n");
        assert!(found.contains(key) && !found.contains(other_key), "{path}: {found}");
    }
    assert!(failure(|_, recorded| recorded.floor = "2.34".to_string()).contains("floor は 2.34"));
    let zig = Zig::new();
    assert!(prepare(&list(None), &zig.env()).unwrap_err()[0].contains("[glibc] が無い"));
}
