//! The all-commented settings template that init places.
//!
//! The keys and the values come from `defaults`, so the template does not need to be edited when a key is added (→
//! src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる).

use super::defaults;
use super::paths::paths_for;
use super::value::Value;

/// Renders the all-commented settings template in the settings language (`i18n::language::repository`) of this process's target
/// repository.
pub fn template() -> String {
    template_in(crate::i18n::language::repository())
}

/// The all-commented settings template (placed by init). Each key is `# key = <default>`, and for a table key only the
/// section heading's comment. The leading note is rendered in `lang` (the language of the text that remains in the
/// repository), and `# ` is added to each line. The key lines do not change with language.
pub fn template_in(lang: crate::i18n::Lang) -> String {
    let header = crate::msg_in!(
        lang,
        "config.template_header",
        "エージェント共有設定の固有値。hook と検査器はここだけを読む（init が既定値から書いた雛形）。\n\
         \n\
         全行がコメントで、各行はコードの既定値を見せる。コメントを外した行だけが効く。\n\
         キーの意味の正本はコード（ハーネスの文書「設定を埋める」の節「キーの一覧はコードが正本」）。\n\
         確認は harness doctor。"
    );
    let mut lines: Vec<String> = header
        .lines()
        .map(|line| {
            if line.is_empty() {
                "#".to_string()
            } else {
                format!("# {line}")
            }
        })
        .collect();
    lines.push(String::new());
    for (section, defaults) in defaults::section_defaults() {
        let paths = paths_for(section, &defaults);
        let value_of = |name: &str| defaults::find(&defaults, name).unwrap().clone();
        let mut plain = Vec::new();
        let mut nested: Vec<(String, Vec<(String, String)>)> = Vec::new();
        let mut tables = Vec::new();
        for (path, name) in &paths {
            let value = value_of(name);
            if matches!(value, Value::Table(_)) {
                tables.push(path.clone());
            } else if let Some((prefix, key)) = path.rsplit_once('.') {
                match nested.iter_mut().find(|(head, _)| head == prefix) {
                    Some((_, items)) => items.push((key.to_string(), name.clone())),
                    None => nested.push((prefix.to_string(), vec![(key.to_string(), name.clone())])),
                }
            } else {
                plain.push((path.clone(), name.clone()));
            }
        }
        lines.push(format!("# [{section}]"));
        lines.extend(
            plain
                .iter()
                .map(|(path, name)| format!("# {path} = {}", value_of(name).toml_literal())),
        );
        for (prefix, items) in &nested {
            lines.push(String::new());
            lines.push(format!("# [{section}.{prefix}]"));
            lines.extend(
                items
                    .iter()
                    .map(|(key, name)| format!("# {key} = {}", value_of(name).toml_literal())),
            );
        }
        for path in &tables {
            lines.push(String::new());
            lines.push(format!("# [{section}.{path}]"));
        }
        lines.push(String::new());
    }
    lines.join("\n")
}

/// The settings template that init places. Of `template_in(lang)`, only the `repository` line of
/// `[language]` is made active, and `lang` is written. The repository's language is decided when it is created, so that
/// the clone's language does not change even if the default language changes (→
/// src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる). The other lines are the same as `template_in`.
pub fn scaffold_in(lang: crate::i18n::Lang) -> String {
    let mut out = Vec::new();
    let mut in_language = false;
    for line in template_in(lang).split('\n') {
        if line == "# [language]" {
            out.push("[language]".to_string());
            in_language = true;
            continue;
        }
        if in_language && line.starts_with("# repository = ") {
            out.push(format!("repository = {}", Value::str(lang.code()).toml_literal()));
            in_language = false;
            continue;
        }
        if line.starts_with("# [") {
            in_language = false;
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_writes_every_section() {
        let text = template();
        for (section, _) in defaults::section_defaults() {
            assert!(
                text.contains(&format!("# [{section}]")),
                "{section} is not in the template"
            );
        }
        assert!(text.contains("# [git.pre_commit]\n# enabled = true"));
        assert!(text.contains("# [docs.exempt]"));
    }

    // Only the leading note changes with language, and the key lines are the same. The leading note is all the comment
    // lines before the first section heading, and does not have the forms that a tool reading with comments removed
    // (T09 of doctor, the round trip of the decision table) would pick up (a line starting with `[`, a line containing
    // ` = `). No Japanese characters remain in the English leading note (a missing translation; the document's headings
    // are also written with the English document's headings).
    #[test]
    fn template_header_follows_the_language() {
        use crate::i18n::Lang;
        let ja = template_in(Lang::Ja);
        let en = template_in(Lang::En);
        assert!(ja.starts_with(
            "# エージェント共有設定の固有値。hook と検査器はここだけを読む（init が既定値から書いた雛形）。\n#\n# 全行がコメントで、"
        ));
        assert!(
            en.starts_with("# Repository-specific values of the shared agent configuration."),
            "{en}"
        );
        let body = |text: &str| text[text.find("\n# [").expect("section header")..].to_string();
        assert_eq!(body(&ja), body(&en), "the key lines changed with the language");
        // The failing example is the Japanese leading note (Japanese characters are picked up with the same way of
        // counting), and the passing example is the English leading note.
        let japanese = |text: &str| -> String {
            text[..text.find("\n# [").unwrap()]
                .chars()
                .filter(|ch| matches!(ch, '\u{3040}'..='\u{30ff}' | '\u{4e00}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}'))
                .collect()
        };
        assert!(!japanese(&ja).is_empty(), "{ja}");
        assert_eq!(
            japanese(&en),
            "",
            "untranslated characters remain in the English header comment"
        );
        for text in [&ja, &en] {
            let header = &text[..text.find("\n# [").unwrap()];
            for line in header.lines() {
                assert!(line == "#" || line.starts_with("# ") || line.is_empty(), "{line}");
                let rest = line.trim_start_matches('#').trim_start();
                assert!(
                    !rest.starts_with('[') && !rest.contains(" = ") && !rest.contains('='),
                    "{line}"
                );
            }
        }
    }

    // In the template that init places, only the `repository` line of [language] is active, and it writes that
    // language. The other lines are the same as the all-commented template.
    #[test]
    fn scaffold_writes_only_the_language() {
        use crate::i18n::Lang;
        for lang in Lang::ALL {
            let scaffold = scaffold_in(lang);
            let template = template_in(lang);
            let active: Vec<&str> = scaffold
                .lines()
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .collect();
            assert_eq!(
                active,
                ["[language]".to_string(), format!("repository = \"{}\"", lang.code())],
                "{scaffold}"
            );
            let table: toml::Table = scaffold.parse().expect("the template is readable as TOML");
            assert_eq!(table["language"]["repository"].as_str(), Some(lang.code()));
            // Pair of the failing example: the all-commented template has no active lines. Only 2 lines differ.
            assert!(template.lines().all(|line| line.is_empty() || line.starts_with('#')));
            let differ = scaffold.lines().zip(template.lines()).filter(|(a, b)| a != b).count();
            assert_eq!(differ, 2);
            assert_eq!(scaffold.lines().count(), template.lines().count());
        }
    }
}
