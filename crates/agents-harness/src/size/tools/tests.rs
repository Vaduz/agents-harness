use super::*;
use crate::languages::size::SIZES;

fn spec(name: &str) -> &'static Size {
    SIZES
        .iter()
        .find(|spec| spec.name == name)
        .expect("a language in the table")
}

fn limits(file_lines: Option<usize>, function_lines: Option<usize>, arguments: Option<usize>) -> Limits {
    Limits {
        file_lines,
        function_lines,
        arguments,
    }
}

/// Passing example: Rust needs a tool when a function item is judged, and TypeScript needs one for any item. Failing example: Rust
/// that judges only the size of a file needs none (the file is counted without a tool), and a language that judges nothing needs none.
#[test]
fn a_language_needs_a_tool_only_for_the_items_that_use_one() {
    let rust = spec("rust");
    assert!(needed(rust, &limits(None, Some(100), None)));
    assert!(needed(rust, &limits(None, None, Some(7))));
    assert!(!needed(rust, &limits(Some(300), None, None)));
    assert!(!needed(rust, &limits(None, None, None)));
    let typescript = spec("typescript");
    assert!(needed(typescript, &limits(Some(300), None, None)));
    assert!(needed(typescript, &limits(None, None, Some(7))));
    assert!(!needed(typescript, &limits(None, None, None)));
}

/// Passing example: what is missing is told with one command for each, joined in order. Failing example: nothing missing is an
/// empty line, not a command.
#[test]
fn the_install_hint_joins_one_command_for_each_missing_thing() {
    assert_eq!(install_hint(&[]), "");
    assert_eq!(install_hint(&[Missing::Clippy]), "rustup component add clippy");
    // The command for a tool depends on the kind of session (`languages::install` holds both forms); a note goes after the
    // joined commands, never between them.
    let of = |tool: &str| crate::languages::tools::install_command(&[tool.to_string()]);
    let (bun, note) = of("bun");
    assert_eq!(install_hint(&[Missing::Bun]), bun + &note);
    let (rust, note) = of("rust");
    assert_eq!(
        install_hint(&[Missing::Cargo, Missing::Clippy]),
        format!("{rust} && rustup component add clippy{note}")
    );
    assert!(install_hint(&[Missing::Typescript]).contains("devDependencies"));
}
