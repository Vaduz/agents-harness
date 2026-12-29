//! The all-commented settings template that init places.
//!
//! The keys and the values come from `defaults`, so the template does not need to be edited when a key is added (→
//! src/agents_harness/docs/configuration.md#配布する設定のテンプレート).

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
        "エージェント共有設定の、このリポジトリ固有の値。ハーネスが読む設定はこのファイルだけ。\n\
         \n\
         値を書くには、キーの行と、その上の表の見出しの行（角括弧の行）の両方からコメントの # を外し、値を直す。\n\
         コメントのままのキーの行は、コードの既定値を示すだけで、適用されない。\n\
         ファイルが無いか壊れているときは、すべて既定値で動き、1 行で知らせる（操作は止めない）。\n\
         知らないキーは harness doctor がエラーにする。書いた後は harness doctor で確認する。\n\
         キーの詳しい説明は .agents/harness/docs/configuration.md にある。"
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
/// src/agents_harness/docs/configuration.md#配布する設定のテンプレート). The other lines are the same as `template_in`.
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
            "# エージェント共有設定の、このリポジトリ固有の値。ハーネスが読む設定はこのファイルだけ。\n#\n# 値を書くには、"
        ));
        assert!(
            en.starts_with("# Values of the shared agent settings that are specific to this repository."),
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

    // The template seeds open with the same note as the template init places, in each language. The failing example is a
    // seed with the note of the other language.
    #[test]
    fn the_seeds_open_with_the_note_of_the_init_template() {
        use crate::i18n::Lang;
        let note = |lang| {
            let text = template_in(lang);
            text[..text.find("\n\n").expect("blank line after the note") + 2].to_string()
        };
        let ja = include_str!("../../../../src/agents_harness/template/.config/agent-harness.toml.seed");
        let en = include_str!("../../../../src/agents_harness/locales/en/template/.config/agent-harness.toml.seed");
        assert!(ja.starts_with(&note(Lang::Ja)), "{}", note(Lang::Ja));
        assert!(en.starts_with(&note(Lang::En)), "{}", note(Lang::En));
        assert!(!ja.starts_with(&note(Lang::En)));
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
