//! Tests of the list of third-party notices: the committed list against what Cargo.lock resolves to, and the pairs of
//! each way the two can disagree.

use std::process::Command;

use super::*;
use crate::devtools::release_assets::TARGETS;
use crate::tempdir::TempDir;

fn clone_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

// The list in the clone agrees with what each target links. It fails when a dependency is added, removed or changes its
// version or licence without the list, or a pinned toolchain moves.
#[test]
fn the_committed_list_matches_what_each_target_links() {
    let root = clone_root();
    let cargo = |args: &[&str]| {
        let out = Command::new(env!("CARGO"))
            .args(args)
            .current_dir(&root)
            .output()
            .map_err(|err| err.to_string())?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
            .ok_or_else(|| String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let list = load(&root).unwrap();
    assert_eq!(toolchain_differences(&root, &list), Vec::<String>::new());
    for target in TARGETS {
        let linked = linked(&cargo, target).unwrap();
        assert!(!linked.is_empty(), "{target}");
        assert_eq!(
            differences(&root, &list, target, &linked),
            Vec::<String>::new(),
            "{target}"
        );
    }
}

/// A clone with a list that holds `toml`, and a crate directory `dep` with the given files.
fn scene(toml: &str, files: &[&str]) -> (TempDir, PathBuf) {
    let dir = TempDir::new("agents-harness-licenses-").unwrap();
    let list = dir.path.join(LIST_REL);
    fs::create_dir_all(list.parent().unwrap()).unwrap();
    fs::write(list, format!("[toolchain]\nrust = \"1.0.0\"\nzig = \"0.1.0\"\n{toml}")).unwrap();
    let dep = dir.path.join("dep");
    for file in files {
        let path = dep.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("text of {file}\n")).unwrap();
    }
    (dir, dep)
}

fn one(version: &str, license: &str, dir: &Path) -> Vec<Linked> {
    vec![Linked {
        name: "dep".to_string(),
        version: version.to_string(),
        license: license.to_string(),
        dir: dir.to_path_buf(),
    }]
}

const ENTRY: &str = "[[crate]]\nname = \"dep\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\nfiles = [\"LICENSE\"]\n";

fn found(toml: &str, files: &[&str], linked: impl Fn(&Path) -> Vec<Linked>) -> String {
    let (dir, dep) = scene(toml, files);
    let list = load(&dir.path).unwrap();
    differences(&dir.path, &list, "t", &linked(&dep)).join("\n")
}

#[test]
fn a_list_that_disagrees_with_the_linked_crates_fails() {
    let same = |dir: &Path| one("1.0.0", "MIT", dir);
    assert_eq!(found(ENTRY, &["LICENSE"], same), "");
    for (label, got, want) in [
        ("added", found("", &["LICENSE"], same), "dep 1.0.0: 一覧に無い"),
        (
            "removed",
            found(ENTRY, &["LICENSE"], |_| Vec::new()),
            "一覧にあるが、実行ファイルに入らない",
        ),
        (
            "version",
            found(ENTRY, &["LICENSE"], |dir| one("1.0.1", "MIT", dir)),
            "dep 1.0.1: 一覧に無い",
        ),
        (
            "license",
            found(ENTRY, &["LICENSE"], |dir| one("1.0.0", "ISC", dir)),
            "ライセンスは ISC、一覧は MIT",
        ),
        (
            "missing file",
            found(ENTRY, &[], same),
            "一覧の LICENSE が crate に無い",
        ),
        (
            "nested file",
            found(ENTRY, &["LICENSE", "third_party/x/NOTICE"], same),
            "third_party/x/NOTICE が一覧に無い",
        ),
    ] {
        assert!(got.contains(want), "{label}: {got:?}");
    }
    // A source file named like a notice is not one.
    assert_eq!(found(ENTRY, &["LICENSE", "src/license.rs"], same), "");
}

#[test]
fn a_crate_without_a_text_fails_until_one_is_kept() {
    let bare = "[[crate]]\nname = \"dep\"\nversion = \"1.0.0\"\nlicense = \"MIT\"\n";
    let same = |dir: &Path| one("1.0.0", "MIT", dir);
    assert!(found(bare, &[], same).contains("ライセンスの文が無い"));
    let kept = format!("{bare}texts = [\"dep-LICENSE\"]\n");
    assert!(found(&kept, &[], same).contains("dep-LICENSE が無い"));
    let (dir, dep) = scene(&kept, &[]);
    let texts = dir.path.join(TEXTS_REL);
    fs::create_dir_all(&texts).unwrap();
    fs::write(texts.join("dep-LICENSE"), "kept text\n").unwrap();
    let list = load(&dir.path).unwrap();
    assert_eq!(differences(&dir.path, &list, "t", &same(&dep)), Vec::<String>::new());
    assert!(
        render(&dir.path, &list, "t", &same(&dep))
            .unwrap()
            .contains("kept text")
    );
}

#[test]
fn an_entry_limited_to_targets_applies_only_to_them() {
    let limited = format!("{ENTRY}targets = [\"other\"]\n");
    let (dir, dep) = scene(&limited, &["LICENSE"]);
    let list = load(&dir.path).unwrap();
    assert!(!differences(&dir.path, &list, "t", &one("1.0.0", "MIT", &dep)).is_empty());
    assert!(differences(&dir.path, &list, "other", &one("1.0.0", "MIT", &dep)).is_empty());
    assert!(!render(&dir.path, &list, "t", &[]).unwrap().contains("dep 1.0.0"));
}

#[test]
fn the_same_text_is_written_once_with_all_its_owners() {
    let two = format!("{ENTRY}{}", ENTRY.replace("\"dep\"", "\"dep2\""));
    let (dir, dep) = scene(&two, &["LICENSE"]);
    let list = load(&dir.path).unwrap();
    let mut linked = one("1.0.0", "MIT", &dep);
    linked.extend(one("1.0.0", "MIT", &dep).into_iter().map(|l| Linked {
        name: "dep2".to_string(),
        ..l
    }));
    let text = render(&dir.path, &list, "t", &linked).unwrap();
    assert_eq!(text.matches("text of LICENSE").count(), 1, "{text}");
    assert!(text.contains("dep 1.0.0: LICENSE\ndep2 1.0.0: LICENSE\n"), "{text}");
}

#[test]
fn a_toolchain_the_list_was_not_made_for_fails() {
    let (dir, _) = scene("", &[]);
    let tools = dir.path.join(TOOLS_REL);
    fs::create_dir_all(tools.parent().unwrap()).unwrap();
    let list = load(&dir.path).unwrap();
    fs::write(&tools, "[tools]\nrust = { version = \"1.0.0\" }\nzig = \"0.1.0\"\n").unwrap();
    assert_eq!(toolchain_differences(&dir.path, &list), Vec::<String>::new());
    fs::write(&tools, "[tools]\nrust = { version = \"1.0.1\" }\nzig = \"0.1.0\"\n").unwrap();
    let found = toolchain_differences(&dir.path, &list);
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with("rust の宣言は 1.0.1、一覧は 1.0.0"), "{found:?}");
}
