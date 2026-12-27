//! The decision table of the plan: which values write, which leave the file as it is. A failing example is paired with a passing one
//! of the same key.

use super::*;
use crate::configure::keys::resolve;
use crate::i18n::Lang;

fn scaffold() -> String {
    crate::config::template::scaffold_in(Lang::Ja)
}

fn plan_of(text: &str, spec: &str, literal: &str) -> Plan {
    plan_in(text, spec, literal, false)
}

fn plan_in(text: &str, spec: &str, literal: &str, declined: bool) -> Plan {
    let key = resolve(spec).unwrap();
    let new = value::parse(&key, literal).unwrap();
    plan(text, &key, &new, declined).unwrap()
}

#[test]
fn a_new_value_is_written() {
    let Plan::Changed { text, how } = plan_of(&scaffold(), "launch.max_workers", "6") else {
        panic!("not written");
    };
    assert_eq!(how, How::Added);
    assert!(text.contains("max_workers = 6"), "{text}");
    let Plan::Changed { text, how } = plan_of(&text, "launch.max_workers", "8") else {
        panic!("not written");
    };
    assert_eq!(how, How::Replaced);
    assert!(
        text.contains("max_workers = 8") && !text.contains("max_workers = 6"),
        "{text}"
    );
}

#[test]
fn a_value_that_is_in_effect_already_is_not_written() {
    // Written with this value (the failing example is the same key with another value, above).
    let written = "[launch]\nmax_workers = 6\n";
    assert_eq!(
        plan_of(written, "launch.max_workers", "6"),
        Plan::Unchanged(Why::SameAsWritten)
    );
    // Not written, and the value is the default: the template shows the default in a comment, so no copy of it is written.
    assert_eq!(
        plan_of(&scaffold(), "launch.max_workers", "4"),
        Plan::Unchanged(Why::SameAsDefault)
    );
}

#[test]
fn setting_a_written_key_to_its_default_writes_it_except_in_a_clone_that_declined_the_settings() {
    let written = "[launch]\nmax_workers = 6\nmin_workers = 3\n";
    // A clone that did not decline the settings unit: the value is written, so the intention stays when the default changes.
    let Plan::Changed { text, how } = plan_in(written, "launch.max_workers", "4", false) else {
        panic!("not changed");
    };
    assert_eq!(how, How::Replaced);
    assert_eq!(text, "[launch]\nmax_workers = 4\nmin_workers = 3\n");
    // The failing example: a clone that declined it. doctor makes a copy of the default a defect there, so the line is removed.
    let Plan::Changed { text, how } = plan_in(written, "launch.max_workers", "4", true) else {
        panic!("not changed");
    };
    assert_eq!(how, How::Removed);
    assert_eq!(text, "[launch]\nmin_workers = 3\n");
    // A value that is not the default is written in both.
    for declined in [false, true] {
        let Plan::Changed { how, .. } = plan_in(written, "launch.max_workers", "8", declined) else {
            panic!("not changed");
        };
        assert_eq!(how, How::Replaced);
    }
}

#[test]
fn the_language_of_the_repository_is_written_even_as_the_default() {
    // `en` is the default language. The key is written in the scaffold as `ja`; setting `en` replaces it, and a file with no such line gets
    // one.
    let Plan::Changed { text, how } = plan_of(&scaffold(), "language.repository", "en") else {
        panic!("not written");
    };
    assert_eq!(how, How::Replaced);
    assert!(text.contains("repository = \"en\""), "{text}");
    let Plan::Changed { how, .. } = plan_of("", "language.repository", "en") else {
        panic!("not written");
    };
    assert_eq!(how, How::Added);
}

#[test]
fn a_written_value_the_settings_fall_back_from_is_replaced() {
    let broken = "[launch]\nmax_workers = \"many\"\n";
    let Plan::Changed { text, how } = plan_of(broken, "launch.max_workers", "6") else {
        panic!("not changed");
    };
    assert_eq!(how, How::Replaced);
    assert_eq!(text, "[launch]\nmax_workers = 6\n");
    // Set to the default in a clone that declined the settings, the broken line is removed (the key reads as the default either way).
    let Plan::Changed { text, how } = plan_in(broken, "launch.max_workers", "4", true) else {
        panic!("not changed");
    };
    assert_eq!((how, text.as_str()), (How::Removed, "[launch]\n"));
}

#[test]
fn a_file_that_is_not_toml_is_refused() {
    let key = resolve("launch.max_workers").unwrap();
    assert!(plan("[launch\n", &key, &toml::Value::Integer(6), false).is_err());
}

#[test]
fn the_numbers_of_workers_keep_their_order() {
    let key = resolve("launch.max_workers").unwrap();
    let min_is_three = "[launch]\nmin_workers = 3\n";
    // The failing example is a maximum below the minimum; the passing one is a maximum that is not.
    let why = plan(min_is_three, &key, &toml::Value::Integer(2), false).unwrap_err();
    assert!(why.contains("min_workers") && why.contains("max_workers"), "{why}");
    assert!(plan(min_is_three, &key, &toml::Value::Integer(5), false).is_ok());
    let why = plan("", &key, &toml::Value::Integer(0), false).unwrap_err();
    assert!(why.contains("1 以上"), "{why}");
}

#[test]
fn the_effective_value_is_the_written_one_or_the_default() {
    let key = resolve("launch.max_workers").unwrap();
    let table = |text: &str| text.parse::<toml::Table>().unwrap();
    assert_eq!(effective(&table("[launch]\nmax_workers = 6\n"), &key), Value::Int(6));
    assert_eq!(effective(&table(""), &key), Value::Int(4));
    assert_eq!(
        effective(&table("[launch]\nmax_workers = \"x\"\n"), &key),
        Value::Int(4)
    );
}

#[test]
fn the_web_port_is_one_to_65535() {
    let key = resolve("launch.web_port").unwrap();
    assert!(plan("", &key, &toml::Value::Integer(7000), false).is_ok());
    // The failing examples: zero and a number above the largest port.
    for number in [0, 65536] {
        assert!(
            plan("", &key, &toml::Value::Integer(number), false).is_err(),
            "{number}"
        );
    }
}
