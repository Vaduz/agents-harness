//! What the harness delivers and what the template places (seeds), and what the remediation says about them.

use super::{is_harness, root};
use crate::agents::doctor::words::sentences;
use crate::config;
use crate::delivery::{self, seed};
use crate::msg;

/// Whether a repository-relative path matches a delivered file (a delivered tree, a symlink, or a file merged key by
/// key).
pub fn is_delivered(rel: &str) -> bool {
    let Ok(ledger) = delivery::list::ledger() else {
        return false;
    };
    let hits =
        |to: &str| !to.is_empty() && (rel == to.trim_end_matches('/') || (to.ends_with('/') && rel.starts_with(to)));
    ledger.deliver.iter().any(|(_, to)| hits(to))
        || ledger.symlink.iter().any(|(to, _)| hits(to))
        || ledger.merge.iter().any(|merge| hits(&merge.to))
}

/// The things the template places (seeds) that are missing from this clone.
pub fn absent_template_files(rels: &[&str]) -> Vec<String> {
    let root = root();
    let gone = |rel: &str| !root.join(rel.trim_end_matches('/')).exists();
    if is_harness() {
        rels.iter()
            .filter(|rel| seed::is_seed(rel, root) && gone(rel))
            .map(|r| (*r).to_string())
            .collect()
    } else {
        rels.iter()
            .filter(|rel| !is_delivered(rel) && gone(rel))
            .map(|r| (*r).to_string())
            .collect()
    }
}

/// The things that place seeds, shown in the remediation.
pub fn seed_placer(rel: &str) -> String {
    if is_harness() {
        msg!("doctor.seed.by_template", "テンプレートが置くもの")
    } else if rel == config::load::CONFIG_REL {
        msg!("doctor.seed.by_init", "harness init が雛形を置くもの")
    } else {
        msg!(
            "doctor.seed.by_bundled_template",
            "同梱したテンプレートの seed（harness template apply が置くもの）"
        )
    }
}

/// In a clone in the package form, where to bring the missing seeds from (added to the end of the remediation). Empty in
/// the harness repository.
pub fn seed_fetch_hint(absent: &[String]) -> String {
    if is_harness() {
        return String::new();
    }
    let mut hints = Vec::new();
    if absent.iter().any(|rel| rel != config::load::CONFIG_REL) {
        hints.push(msg!(
            "doctor.seed.fetch_template",
            "置くなら harness template apply で当てる（記録上は当てたことがあり消したものは --overwrite <単位> で置き直す）"
        ));
    }
    if absent.iter().any(|rel| rel == config::load::CONFIG_REL) {
        hints.push(msg!(
            "doctor.seed.fetch_config",
            "設定の雛形は init が置く（harness init）"
        ));
    }
    if hints.is_empty() {
        String::new()
    } else {
        msg!("doctor.seed.hints", "。{hints}", hints = sentences(&hints))
    }
}
