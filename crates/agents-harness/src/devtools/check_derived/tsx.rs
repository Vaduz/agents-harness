//! The `.tsx` pairs of the stage (b): the seeded `typecheck` and `lint` must see `.tsx` files as they see `.ts` files.
//!
//! The clone has no JSX library installed, so the JSX fixture declares its own `JSX` namespace.

use super::build::Built;
use crate::devtools::closed_clone::tail;

/// The layer directory and its outer layer as the eslint seed spells them (the seed is used unedited).
const PROBE: &str = "<layer-a>/probe.tsx";
const JSX_TYPES: &str = "<layer-a>/probe-jsx.d.ts";

struct Case {
    label: &'static str,
    files: &'static [(&'static str, &'static str)],
    script: &'static str,
    /// `None` if the script must pass, else a text its output must contain when it fails.
    expect: Option<&'static str>,
}

const PLAIN: &[(&str, &str)] = &[(PROBE, "export const probe: string = 'a';\n")];
const JSX: &[(&str, &str)] = &[
    (
        JSX_TYPES,
        "declare namespace JSX {\n  interface Element {\n    tag: string;\n  }\n  interface IntrinsicElements {\n    \
         div: { children?: unknown };\n  }\n}\n",
    ),
    (PROBE, "export const probe = (): JSX.Element => <div>a</div>;\n"),
];
const WRONG_TYPE: &[(&str, &str)] = &[(PROBE, "export const probe: string = 1;\n")];
const OUTER_IMPORT: &[(&str, &str)] = &[
    ("<layer-a>/outer.ts", "export const outer = 'a';\n"),
    (
        PROBE,
        "import { outer } from '../<layer-a>/outer';\n\nexport const probe: string = outer;\n",
    ),
];

const CASES: &[Case] = &[
    Case {
        label: "違反の無い .tsx（JSX なし）の型",
        files: PLAIN,
        script: "typecheck",
        expect: None,
    },
    Case {
        label: "違反の無い .tsx（JSX なし）の lint",
        files: PLAIN,
        script: "lint",
        expect: None,
    },
    Case {
        label: "違反の無い .tsx（JSX あり）の型",
        files: JSX,
        script: "typecheck",
        expect: None,
    },
    Case {
        label: "違反の無い .tsx（JSX あり）の lint",
        files: JSX,
        script: "lint",
        expect: None,
    },
    Case {
        label: "型の誤りがある .tsx",
        files: WRONG_TYPE,
        script: "typecheck",
        expect: Some("TS2322"),
    },
    Case {
        label: "層の規則に反する .tsx",
        files: OUTER_IMPORT,
        script: "lint",
        expect: Some("no-restricted-imports"),
    },
];

/// The problem of one run. None if the exit code and the output are what the case expects.
fn verdict(expect: Option<&str>, code: i32, text: &str) -> Option<String> {
    match expect {
        None if code != 0 => Some(format!("成功するはずが {code} で終わった")),
        Some(_) if code == 0 => Some("失敗するはずが成功した".to_string()),
        // A failure for another reason (a file outside the project, a broken config) does not count.
        Some(needle) if !text.contains(needle) => Some(format!("{code} で失敗したが、出力に {needle} が無い")),
        _ => None,
    }
}

fn run_case(built: &Built, bun: &str, case: &Case) -> Option<String> {
    for (rel, body) in case.files {
        let path = built.tree.join(rel);
        let parent = path.parent().unwrap_or(&built.tree);
        if let Err(err) = std::fs::create_dir_all(parent).and_then(|()| std::fs::write(&path, body)) {
            return Some(format!("{}: {rel} を書けない: {err}", case.label));
        }
    }
    let (code, text) = built.run(&[bun, "run", case.script]);
    for (rel, _) in case.files {
        let _ = std::fs::remove_file(built.tree.join(rel));
    }
    verdict(case.expect, code, &text).map(|problem| format!("{}: {problem}\n{}", case.label, tail(&text, 1500)))
}

/// Runs every pair in the built clone, after the dependencies are installed and a `.ts` has been committed.
pub(super) fn tsx_problems(built: &Built, bun: &str) -> Vec<String> {
    CASES.iter().filter_map(|case| run_case(built, bun, case)).collect()
}

#[cfg(test)]
mod tests {
    use super::verdict;

    #[test]
    fn verdict_needs_the_expected_outcome_and_reason() {
        assert_eq!(verdict(None, 0, ""), None);
        assert!(verdict(None, 1, "").is_some());
        assert_eq!(verdict(Some("TS2322"), 2, "error TS2322"), None);
        assert!(verdict(Some("TS2322"), 0, "error TS2322").is_some());
        assert!(verdict(Some("TS2322"), 1, "not found by the project service").is_some());
    }
}
