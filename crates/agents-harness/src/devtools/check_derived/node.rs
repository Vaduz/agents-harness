//! The stage (b): the first run of Node as the harness document's procedure says. Writes the root `package.json` from the delivered
//! fragment, applies the units with condition node, runs `bun install` and the scripts, and then puts the harness document's
//! `[git.pre_commit] steps` example into the settings and commits `.ts` files through git's hook.

use std::fmt::Write as _;
use std::time::Instant;

use super::build::{Built, applied_units};
use super::readme::{LINT, TYPECHECK, later_step, readme_steps, toml_inline};
use crate::config::load::CONFIG_REL;
use crate::devtools::closed_clone::{WHO, commit_all, seconds, tail};
use crate::pyjson::value::Json;

/// What the harness document's Node procedure runs after the install (names of the scripts in the fragment).
const NODE_SCRIPTS: [&str; 2] = ["lint", "check:format"];

const PROBES: [&str; 2] = ["readme-example-probe.ts", "readme-example-probe-2.ts"];

/// The location of the delivered fragment (looked up from the declaration of the delivered files).
fn fragment_rel() -> &'static str {
    crate::delivery::required::FILES
        .iter()
        .find(|(_, kind)| *kind == "Node の断片")
        .map_or("", |(rel, _)| rel)
}

/// From the fragment, builds the root `package.json` as the harness document's procedure says (only the scripts and
/// devDependencies that the document names).
fn package_json(fragment: &Json) -> Result<Json, String> {
    let missing: Vec<&str> = ["scripts", "devDependencies"]
        .into_iter()
        .filter(|key| !matches!(fragment.get(key), Some(Json::Object(_))))
        .collect();
    if !missing.is_empty() {
        return Err(format!("{} に {} が無い", fragment_rel(), missing.join("・")));
    }
    let mut out = Json::obj();
    out.set("name", "check-derived")
        .set("private", true)
        .set("scripts", fragment.get("scripts").cloned().unwrap_or(Json::Null))
        .set(
            "devDependencies",
            fragment.get("devDependencies").cloned().unwrap_or(Json::Null),
        );
    Ok(out)
}

/// (b) The first run of Node as the harness document's procedure says, up to adding a `.ts` with the harness document's steps example.
pub(super) fn node_problems(built: &Built, bun: &str, timings: &mut Vec<String>) -> Vec<String> {
    let path = built.tree.join(fragment_rel());
    let Some(fragment) = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| crate::pyjson::load::loads(&text).ok())
    else {
        return vec![format!("{} が読めない", fragment_rel())];
    };
    let package = match package_json(&fragment) {
        Ok(package) => package,
        Err(problem) => return vec![problem],
    };
    let body = format!("{}\n", crate::pyjson::dump::dumps_with(&package, Some(2), false));
    if let Err(err) = std::fs::write(built.tree.join("package.json"), body) {
        return vec![format!("package.json を書けない: {err}")];
    }
    if let Some(problem) = apply_node_units(built) {
        return vec![problem];
    }
    let start = Instant::now();
    let (code, text) = built.run(&[bun, "install"]);
    timings.push(format!("bun install {} 秒", seconds(start)));
    if code != 0 {
        return vec![format!("bun install が {code} で終わった\n{}", tail(&text, 1500))];
    }
    let mut out = Vec::new();
    let start = Instant::now();
    for script in NODE_SCRIPTS {
        let (code, text) = built.run(&[bun, "run", script]);
        if code != 0 {
            out.push(format!("bun run {script} が {code} で終わった\n{}", tail(&text, 1500)));
        }
    }
    timings.push(format!("{} {} 秒", NODE_SCRIPTS.join("・"), seconds(start)));
    out.extend(readme_example_problems(built));
    // After the example, so that the clone has a `.ts` of its own next to the `.tsx` probes.
    out.extend(super::tsx::tsx_problems(built, bun));
    out
}

/// From the units applied according to the records before and after package.json and the exit code of the
/// `template apply --check` run next, decides whether the unit with condition node was applied. None if there is no
/// problem.
///
/// The unit names are not looked up from check-derived's own bundle. This is so that the result is decided by the
/// ledger and the judgment of the executable passed with `--package-dir` (one with a mutation introduced). It checks
/// that there is a unit applied only once package.json is placed, that the previously applied units do not
/// disappear, and that nothing remains that should be applied or that cannot be applied.
fn node_unit_problem(before: &[String], after: &[String], check_code: i32) -> Option<String> {
    let lost: Vec<&String> = before.iter().filter(|name| !after.contains(name)).collect();
    if !lost.is_empty() {
        return Some(format!(
            "package.json を置いた後の template apply で、前に適用した単位が記録から消えた: {lost:?}"
        ));
    }
    let added: Vec<&String> = after.iter().filter(|name| !before.contains(name)).collect();
    if added.is_empty() {
        return Some(
            "package.json を置いて template apply を実行しても、追加で適用される単位が無い（node を条件にする単位が、\
             package.json の無い clone の init で適用されたか、マニフェストに無い）"
                .to_string(),
        );
    }
    if check_code != 0 {
        return Some(format!(
            "package.json を置いて適用した後の template apply --check が {check_code} で終わった（適用するものか適用できない\
             ものが残っている。追加で適用された単位: {added:?}）"
        ));
    }
    None
}

/// In the clone with package.json placed, runs bootstrap's template apply as the harness document's procedure says, checks that
/// the unit that is applied only once package.json is placed (the unit with the condition node) entered the units
/// applied according to the record, and commits it together with package.json. None if there is no problem.
fn apply_node_units(built: &Built) -> Option<String> {
    let before = match applied_units(&built.tree) {
        Ok(names) => names,
        Err(why) => return Some(format!("template apply の前の{why}")),
    };
    let (code, text) = built.bootstrap(&["template", "apply"]);
    if code != 0 {
        return Some(format!(
            "package.json を置いた後の template apply が {code} で終わった\n{}",
            tail(&text, 1500)
        ));
    }
    let after = match applied_units(&built.tree) {
        Ok(names) => names,
        Err(why) => return Some(format!("template apply の後の{why}")),
    };
    let (check_code, check_text) = built.bootstrap(&["template", "apply", "--check"]);
    if let Some(problem) = node_unit_problem(&before, &after, check_code) {
        return Some(format!("{problem}\n{}\n{}", tail(&text, 1500), tail(&check_text, 1500)));
    }
    commit_all(&built.tree, &built.env, "check-derived: package.json と Node の単位")
        .err()
        .map(|failure| {
            format!(
                "package.json と Node の単位を commit できなかった\n{}{}",
                failure.output, failure.dirty
            )
        })
}

/// Puts the harness document's steps example into the settings and adds a `.ts`, then adds the commented lint and typecheck
/// stages and adds one more.
fn readme_example_problems(built: &Built) -> Vec<String> {
    let steps = match readme_steps(&built.tree) {
        Ok(steps) => steps,
        Err(problem) => return vec![problem],
    };
    let base = std::fs::read_to_string(built.tree.join(CONFIG_REL)).unwrap_or_default();
    let found = commit_with_steps(built, &base, &steps, PROBES[0], "ハーネスの説明の文書の例");
    if !found.is_empty() {
        return found;
    }
    let mut all = steps;
    let mut ids = Vec::new();
    for script in [LINT, TYPECHECK] {
        let later = match later_step(&built.tree, script) {
            Ok(step) => step,
            Err(problem) => return vec![problem],
        };
        ids.push(later.get("id").and_then(toml::Value::as_str).unwrap_or("").to_string());
        all.push(later);
    }
    commit_with_steps(
        built,
        &base,
        &all,
        PROBES[1],
        &format!("ハーネスの説明の文書の例に {} の step を追加した形", ids.join(" と ")),
    )
}

/// Puts steps into the settings, confirms that all of them appear in the plan, commits one `.ts` through git's hook,
/// and checks that the hook ran all the stages.
fn commit_with_steps(built: &Built, base: &str, steps: &[toml::Table], probe: &str, label: &str) -> Vec<String> {
    let mut body = String::new();
    for step in steps {
        let _ = writeln!(body, "  {},", toml_inline(step));
    }
    if let Err(err) = std::fs::write(
        built.tree.join(CONFIG_REL),
        format!("{base}\n[git.pre_commit]\nenabled = true\nsteps = [\n{body}]\n"),
    ) {
        return vec![format!("{label}: 設定を書けない: {err}")];
    }
    let wanted: Vec<String> = steps
        .iter()
        .map(|step| step.get("id").and_then(toml::Value::as_str).unwrap_or("").to_string())
        .collect();
    let (code, text) = built.bootstrap(&["check", "pre-commit", "--plan", "--json"]);
    let planned: Option<Vec<String>> = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|plan| {
        plan.get("lanes")?.as_object().map(|lanes| {
            lanes
                .values()
                .flat_map(|ids| ids.as_array().cloned().unwrap_or_default())
                .filter_map(|id| id.as_str().map(str::to_string))
                .collect()
        })
    });
    let Some(mut planned) = planned else {
        return vec![format!(
            "{label}: 追加した設定で計画を読めない（{code}）\n{}",
            tail(&text, 800)
        )];
    };
    let mut sorted_wanted = wanted.clone();
    sorted_wanted.sort();
    planned.sort();
    if planned != sorted_wanted {
        return vec![format!(
            "{label}: 追加した step が計画に出ない\n  設定: {wanted:?}\n  計画: {planned:?}"
        )];
    }
    if let Err(err) = std::fs::write(built.tree.join(probe), "export const probe = 1;\n") {
        return vec![format!("{label}: {probe} を書けない: {err}")];
    }
    built.run(&["git", "add", "--", probe]);
    let before = built.run(&["git", "rev-parse", "HEAD"]).1.trim().to_string();
    let message = format!("check-derived: {label}で .ts を commit する");
    let mut commit: Vec<&str> = vec!["git"];
    commit.extend_from_slice(&WHO);
    commit.extend(["commit", "-m", &message, "--", probe]);
    let (code, text) = built.run(&commit);
    let after = built.run(&["git", "rev-parse", "HEAD"]).1.trim().to_string();
    if code != 0 {
        return vec![format!(
            "{label}を設定すると .ts を commit できない\n{}",
            tail(&text, 2000)
        )];
    }
    if before == after {
        return vec![format!("{label}: commit が作られていない\n{}", tail(&text, 800))];
    }
    // Check that the hook really ran (a form where a commit succeeds with the hook doing nothing actually occurred).
    let missing: Vec<&String> = wanted.iter().filter(|id| !text.contains(&format!("/{id} "))).collect();
    if !missing.is_empty() {
        return vec![format!(
            "{label}: commit は成功したが、git のフックが実行していない step がある: {missing:?}\n{}",
            tail(&text, 800)
        )];
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Copies only the scripts and devDependencies that the document names, from the fragment. If either is missing,
    // it is not built. It can also be built from the real fragment.
    #[test]
    fn package_json_cases() {
        let fragment = crate::pyjson::load::loads(
            "{\"_comment\": [\"x\"], \"scripts\": {\"lint\": \"eslint .\"}, \"devDependencies\": {\"eslint\": \"^9\"}, \"prettier\": \"./.config/prettier.json\"}",
        )
        .unwrap();
        let got = package_json(&fragment).expect("can be built");
        let keys: Vec<&str> = got
            .as_object()
            .map_or_default(|pairs| pairs.iter().map(|(key, _)| key.as_str()).collect());
        assert_eq!(keys, ["name", "private", "scripts", "devDependencies"]);
        for missing in ["scripts", "devDependencies"] {
            let mut broken = fragment.clone();
            if let Json::Object(pairs) = &mut broken {
                pairs.retain(|(key, _)| key != missing);
            }
            assert!(package_json(&broken).is_err(), "built although {missing} is missing");
        }
        let real = crate::data::text("package.fragment.json")
            .and_then(|text| crate::pyjson::load::loads(text).ok())
            .expect("bundled fragment");
        let built = package_json(&real).expect("can be built from the real fragment");
        for name in [NODE_SCRIPTS[0], NODE_SCRIPTS[1], TYPECHECK] {
            assert!(
                built.get("scripts").and_then(|scripts| scripts.get(name)).is_some(),
                "{name} is missing"
            );
        }
        assert!(
            !fragment_rel().is_empty(),
            "the fragment location is not in the declaration of delivered files"
        );
    }

    #[test]
    fn node_units_are_judged_by_the_placed_executable() {
        let names = |list: &[&str]| list.iter().map(std::string::ToString::to_string).collect::<Vec<_>>();
        let before = names(&["config", "readme"]);
        // Passing example: there is a unit applied only once package.json is placed, the earlier units remain, and
        // --check is 0. The unit names do not matter (it passes even if the node unit's name differs in the ledger of
        // the executable passed).
        assert_eq!(
            node_unit_problem(&before, &names(&["config", "readme", "node"]), 0),
            None
        );
        assert_eq!(
            node_unit_problem(&before, &names(&["readme", "renamed", "config"]), 0),
            None
        );
        // Failing example: no newly applied unit (init applied it in the empty clone, or the ledger has no unit with
        // condition node).
        let why = node_unit_problem(&before, &before, 0).expect("passed although nothing was added");
        assert!(why.contains("追加で適用される単位が無い"), "{why}");
        // Failing example: a previously applied unit disappeared.
        let why =
            node_unit_problem(&before, &names(&["readme", "node"]), 0).expect("passed although something disappeared");
        assert!(why.contains("\"config\""), "{why}");
        // Failing example: --check after applying is 1 (something that should be applied or cannot be applied remains).
        let why =
            node_unit_problem(&before, &names(&["config", "readme", "node"]), 1).expect("passed although --check is 1");
        assert!(why.contains("--check が 1"), "{why}");
    }
}
