//! The stages (a) and (c): in the built clone, whether bootstrap's sync --check, the check hook and doctor pass and leave
//! the clone clean, and whether they still pass when `.agents/*` is ignored and only the delivered locations are negated.

use super::build::Built;
use crate::devtools::closed_clone::{run_split, status, tail};
use crate::devtools::doctor_json::{doctor_failures, doctor_problem};
use crate::pin;

/// Turns the delivered items that are under `.agents/` into per-location negation rules (`!.agents/<name>`).
fn unignore_rules(delivered: &[String]) -> Vec<String> {
    let mut rules: Vec<String> = delivered
        .iter()
        .filter_map(|rel| {
            let parts: Vec<&str> = rel.split('/').collect();
            (parts.len() >= 2 && parts[0] == ".agents" && !parts[1].is_empty()).then(|| {
                if parts.len() > 2 {
                    format!("!.agents/{}/", parts[1])
                } else {
                    format!("!.agents/{}", parts[1])
                }
            })
        })
        .collect();
    rules.sort();
    rules.dedup();
    rules
}

/// Whether bootstrap's sync --check, the check hook, and doctor pass and leave the clone clean.
pub(super) fn harness_problems(built: &Built) -> Vec<String> {
    let mut out = Vec::new();
    for (label, args) in [("sync --check", ["sync", "--check"]), ("check hook", ["check", "hook"])] {
        let (code, text) = built.bootstrap(&args);
        if code != 0 {
            out.push(format!(
                "bootstrap の {label} が {code} で終わった\n{}",
                tail(&text, 1500)
            ));
        }
    }
    // The lines of the human-oriented summary change with the display language, so the lines of `--json` are read.
    let entry = built.tree.join(crate::githooks::ENTRY).to_string_lossy().into_owned();
    let split = run_split(&[&entry, "doctor", "--json"], &built.tree, &built.env);
    if let Some((head, body)) = doctor_problem(
        split.code,
        &doctor_failures(&split.stdout),
        &split.stdout,
        &split.stderr,
    ) {
        out.push(format!("{head}\n{body}"));
    }
    let dirty = status(&built.tree, &built.env);
    if !dirty.is_empty() {
        out.push(format!("チェックが clone を変更した\n{dirty}"));
    }
    out
}

/// (c) Ignoring `.agents/*` and negating only the delivered locations, whether the same 3 as (a) pass.
pub(super) fn ignored_problems(built: &Built) -> Vec<String> {
    let delivered: Vec<String> = pin::files::read(&built.tree)
        .and_then(|fixed| fixed.get(pin::DELIVERED).and_then(toml::Value::as_array).cloned())
        .map_or_default(|rows| rows.iter().filter_map(|row| row.as_str().map(str::to_string)).collect());
    let rules = unignore_rules(&delivered);
    if rules.is_empty() {
        return vec![format!(
            "バージョンの固定ファイルの {} に .agents/ の下の配布したファイルが無い（除外を戻す規則を作れない）",
            pin::DELIVERED
        )];
    }
    let gitignore = built.tree.join(".gitignore");
    let before = std::fs::read_to_string(&gitignore).unwrap_or_default();
    let mut lines = vec![".agents/*".to_string()];
    lines.extend(rules.iter().cloned());
    if let Err(err) = std::fs::write(&gitignore, format!("{before}\n{}\n", lines.join("\n"))) {
        return vec![format!(".gitignore を書けない: {err}")];
    }
    built.run(&["git", "add", "--", ".gitignore"]);
    let (code, text) = built.commit("check-derived: .agents/* を無視する", &[".gitignore"]);
    if code != 0 {
        return vec![format!(".gitignore を commit できなかった\n{text}")];
    }
    harness_problems(built)
        .into_iter()
        .map(|row| {
            format!(
                "`.agents/*` を無視する派生リポジトリの形（除外を戻す規則: {}）で: {row}",
                rules.join(" ")
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unignore_rules_by_place() {
        let sample: Vec<String> = [
            ".agents/harness/bin/bootstrap",
            ".agents/hooks.json",
            ".agents/harness/prompts/organizer.md",
            ".agents/skills/_template/SKILL.md",
            ".claude/skills",
            ".codex",
            ".config/mise/conf.d/harness-tools.toml",
        ]
        .iter()
        .map(std::string::ToString::to_string)
        .collect();
        assert_eq!(
            unignore_rules(&sample),
            ["!.agents/harness/", "!.agents/hooks.json", "!.agents/skills/"]
        );
    }
}
