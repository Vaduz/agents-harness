//! The decision table of which string literals stand in a message position, told by the lines of those that are found.

use super::*;

/// The lines of the literals in a message position whose content has the marker `M`.
fn marked(source: &str) -> Vec<usize> {
    literals(source)
        .into_iter()
        .filter(|literal| literal.text.contains('M'))
        .map(|literal| literal.line)
        .collect()
}

/// Failing examples: every message position.
#[test]
fn finds_the_message_of_each_macro_and_method() {
    let cases = [
        r#"assert!(a, "M");"#,
        r#"debug_assert!(a, "M {x}");"#,
        r#"assert_eq!(a, b, "M");"#,
        r#"assert_ne!(a, b, "M",);"#,
        r#"debug_assert_eq!(a, b, "M");"#,
        r#"debug_assert_ne!(a, b, "M");"#,
        r#"panic!("M");"#,
        r#"panic! { "M" }"#,
        r#"unreachable!("M");"#,
        r#"todo!("M");"#,
        r#"unimplemented!("M");"#,
        r#"a.expect("M");"#,
        r#"a.expect_err("M");"#,
        r#"a.expect("M",);"#,
        r#"a.expect(&format!("M {x}"));"#,
        r#"std::panic!("M");"#,
        // A format argument is part of the message, also through `format!`, `concat!` and a group.
        r#"panic!("{}", "M");"#,
        r#"assert!(a, "{}: {}", name, ("M"));"#,
        r#"assert!(a, "{}", format!("{}", "M"));"#,
        r#"panic!(concat!("a", "M"));"#,
        r#"assert!(a, "{x}", x = "M");"#,
        // Raw strings.
        "panic!(r\"M\");",
        "panic!(r#\"a \" M\"#);",
        // Inside other macros, calls, blocks and closures.
        r#"vec![panic!("M")];"#,
        r#"f(|x| x.unwrap_or_else(|| panic!("M")));"#,
        r#"assert!(a.expect("M") > 0);"#,
        r#"assert!(matches!(a, Some(_)), "M");"#,
        // What stands before the message does not move its position.
        r#"assert!(f::<A, B>(a), "M");"#,
        r#"assert!(<T as From<(A, B)>>::from(a).ok(), "M");"#,
        r#"assert_eq!(a.collect::<BTreeMap<_, _>>(), b, "M");"#,
        r#"assert!(a < b, "M");"#,
        r#"assert!(a <= b && c > d, "M");"#,
        r#"assert!(a << 2 > d, "M");"#,
        r#"assert_eq!(f(a, b), [c, d], "M");"#,
        r#"assert_eq!(S { a, b }, c, "M");"#,
        r#"assert!(a.all(|(x, y)| x != y), "M");"#,
        r#"assert!(a.contains(&[',', '(', '"']), "M");"#,
        "assert!(\n    a, // one, two) \"\n    \"M\"\n);",
    ];
    for source in cases {
        assert_eq!(marked(source).len(), 1, "{source}");
    }
}

/// Passing examples: compared values, data inside a message, and what only looks like a message.
#[test]
fn passes_what_is_not_a_message() {
    let cases = [
        r#"assert!(a.contains("M"));"#,
        r#"assert!(a.contains("M"), "x");"#,
        r#"assert_eq!("M", "M");"#,
        r#"assert_ne!(a, "M", "x");"#,
        r#"assert!(a == "M");"#,
        r#"let x = "M";"#,
        r#"format!("M");"#,
        r#"eprintln!("M");"#,
        r#"panic_any("M");"#,
        r#"#[should_panic(expected = "M")]"#,
        r#"#[expect(unused, reason = "M")]"#,
        // A function and a method that only share the name.
        r#"expect(done, "M");"#,
        r#"fn expect(a: &str) {} expect("M");"#,
        r#"a.expect("M", 2);"#,
        r#"a.expected("M");"#,
        // Data inside a message: a call, an array, a block, a comparison and a receiver.
        r#"panic!("{}", a.contains("M"));"#,
        r#"panic!("{}", count(&a, "M"));"#,
        r#"panic!("{}", ["M"].join(" "));"#,
        r#"panic!("{}", vec!["M"].len());"#,
        r#"panic!("{}", msg!("key", "M"));"#,
        r#"panic!("{}", match a { "M" => 1, _ => 2 });"#,
        r#"panic!("{}", a == "M");"#,
        r#"panic!("{}", "M" != a);"#,
        r#"panic!("{}", "M".len());"#,
        r#"a.expect(msg!("key", "M"));"#,
        // The arguments cannot be told apart, or the message does not begin with a literal.
        r#"assert_eq!(a, "M");"#,
        r#"assert_eq!(f::<A, B>(), "M");"#,
        r#"assert_eq!(<u8 as F<A, B>>::f(), "M");"#,
        r#"assert!(a<b, "M");"#,
        r#"assert_eq!(a, b, message, "M");"#,
        r#"panic!(message, "M");"#,
        // In a comment or a string.
        r#"// panic!("M")"#,
        r#"let x = "panic!(\"M\")";"#,
        "let x = r#\"a.expect(\"M\")\"#;",
    ];
    for source in cases {
        assert_eq!(marked(source), Vec::<usize>::new(), "{source}");
    }
}

/// A literal is told by the line on which it begins, also after a string that spans lines.
#[test]
fn counts_the_lines() {
    let source = "const A: &str = \"a\n\nb\";\nassert!(\n    x,\n    \"M \\\n     y\"\n);\npanic!(\"M\");\n";
    assert_eq!(marked(source), vec![6, 9]);
}

/// The content keeps the newline of a continuation, so that the caller can tell the line of each part.
#[test]
fn the_content_is_as_written() {
    let found = literals("panic!(\"a \\\n b\"); panic!(r##\"c\"# d\"##);");
    let texts: Vec<&str> = found.iter().map(|literal| literal.text.as_str()).collect();
    assert_eq!(texts, ["a \\\n b", "c\"# d"]);
}
