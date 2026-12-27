//! The items and their declarations of conditions. It is the only file of conditions that reads the items (c/, gh/, h/, t/,
//! and node.rs).

use super::decl::Decl;

/// The items and their declarations of conditions: every item of `TREE` is here (a unit test of this file matches that). An item
/// added to `TREE` is added here in the same commit; it must also leave nothing behind in docs/doctor.md#項目ごとの内容と詳細
/// (`harness doctor-doc --write` makes its 3 lines).
pub fn registered() -> Vec<(&'static str, &'static [&'static Decl])> {
    use crate::agents::doctor::c::{
        c01, c02, c03, c04, c05, c06, c07, c08, c09_c10, c11, c12, c13, c21, c23, c24, c25, c30, c31, c32, c33, c34,
        c35,
    };
    use crate::agents::doctor::gh;
    use crate::agents::doctor::h::{h01, h02, h03, h04};
    use crate::agents::doctor::node;
    use crate::agents::doctor::t::{t01, t02, t03, t05, t06, t07, t08, t09, t10, t12, t13, t14, t15, t16, t17, t18};
    vec![
        ("T01", t01::DECLS),
        ("T02", t02::DECLS),
        ("T03", t03::DECLS),
        ("T04", node::t04::T04_DECLS),
        ("T05", t05::DECLS),
        ("T06", t06::DECLS),
        ("T07", t07::DECLS),
        ("T08", t08::DECLS),
        ("T09", t09::DECLS),
        ("T10", t10::DECLS),
        ("T12", t12::DECLS),
        ("T13", t13::DECLS),
        ("T14", t14::DECLS),
        ("T15", t15::DECLS),
        ("T16", t16::DECLS),
        ("T17", t17::DECLS),
        ("T18", t18::DECLS),
        ("C01", c01::DECLS),
        ("C02", c02::DECLS),
        ("C03", c03::DECLS),
        ("C04-claude", c04::claude::WIRING.decls),
        ("C04-codex", c04::codex::WIRING.decls),
        ("C05", c05::DECLS),
        ("C06", c06::DECLS),
        ("C07", c07::DECLS),
        ("C08", c08::DECLS),
        ("C09", c09_c10::c09::C09_DECLS),
        ("C10", c09_c10::c10::C10_DECLS),
        ("C11", c11::DECLS),
        ("C12", c12::DECLS),
        ("C13", c13::DECLS),
        ("C16", node::decls::DECLS),
        ("C17", node::decls::DECLS),
        ("C18", node::decls::DECLS),
        ("C19", node::decls::DECLS),
        ("C21", c21::DECLS),
        ("C23", c23::DECLS),
        ("C24", c24::DECLS),
        ("C25", c25::DECLS),
        ("C30", c30::DECLS),
        ("C31", c31::DECLS),
        ("C32", c32::DECLS),
        ("C33", c33::DECLS),
        ("C34", c34::DECLS),
        ("C35", c35::DECLS),
        ("GH", gh::alerts::GH_DECLS),
        ("GH-token", gh::token::TOKEN_DECLS),
        ("H01", h01::DECLS),
        ("H02", h02::DECLS),
        ("H03", h03::DECLS),
        ("H04", h04::DECLS),
    ]
}

/// The declarations of an item (None for an id that is not an item).
pub fn declared(id: &str) -> Option<&'static [&'static Decl]> {
    registered().into_iter().find(|(item, _)| *item == id).map(|(_, d)| d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::conditions::conds::Outcome;
    use crate::agents::doctor::conditions::decl::Per;
    use crate::agents::doctor::conditions::doc_lines::doc_block;
    use crate::agents::doctor::tree::TREE;
    use crate::i18n::Lang;

    // The registry: each registered item is an item of `TREE`, each declaration of an item makes ids that are unique in the item
    // (`<value>.<id>`), an exception name is not repeated in a declaration, the exceptions are `missing` or not checked
    // (never `pass` or `fail`), a `Fixed` set is not empty, the sentences of the declarations do not leave a `{`, and every item of
    // `TREE` is registered.
    #[test]
    fn the_registry_is_consistent() {
        let registered = registered();
        for (item, decls) in &registered {
            assert!(TREE.iter().any(|(ident, _, _)| ident == item), "{item}");
            let mut ids: Vec<String> = Vec::new();
            for decl in *decls {
                let values: Vec<String> = match decl.per {
                    Per::One => vec![decl.id.to_string()],
                    Per::Fixed(values) => {
                        assert!(!values.is_empty(), "{item}/{}", decl.id);
                        values.iter().map(|value| format!("{value}.{}", decl.id)).collect()
                    }
                    Per::Runtime(label) => vec![format!("<{}>.{}", label.text(Lang::Ja), decl.id)],
                };
                for id in values {
                    assert!(!ids.contains(&id), "{item}: duplicate condition id {id}");
                    ids.push(id);
                }
                let mut names: Vec<&str> = decl.exceptions.iter().map(|exc| exc.name).collect();
                names.sort_unstable();
                names.dedup();
                assert_eq!(names.len(), decl.exceptions.len(), "{item}/{}", decl.id);
                for exc in decl.exceptions {
                    assert!(
                        matches!(exc.outcome, Outcome::Missing | Outcome::NotChecked),
                        "{item}/{}/{}",
                        decl.id,
                        exc.name
                    );
                }
            }
            for line in doc_block(item, Lang::Ja).unwrap() {
                assert!(!line.contains('{') && !line.contains('}'), "{item}: {line}");
            }
        }
        for (item, _, _) in TREE {
            assert!(
                registered.iter().any(|(id, _)| id == item),
                "{item}: the condition declaration is not in the registry"
            );
        }
        assert_eq!(registered.len(), TREE.len());
    }

    // Every sentence a declaration makes (the condition and the reason of each exception) has an English translation: in English none
    // of them keeps a Japanese character. Failing example: a sentence with no translation in messages.toml stays Japanese.
    #[test]
    fn every_sentence_of_a_declaration_has_an_english_translation() {
        let japanese = |text: &str| {
            text.chars()
                .any(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9fff}').contains(&c))
        };
        for (item, decls) in registered() {
            for decl in decls {
                let arg = "x";
                let text = (decl.text)(Lang::En, arg);
                assert!(!japanese(&text), "{item}/{}: {text}", decl.id);
                for exc in decl.exceptions {
                    let reason = (exc.reason)(Lang::En, arg);
                    assert!(!japanese(&reason), "{item}/{}/{}: {reason}", decl.id, exc.name);
                }
            }
        }
        assert!(japanese("日本語"));
    }
}
