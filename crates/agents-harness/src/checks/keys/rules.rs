//! What in one line looks like a key (→ docs/decisions/checks.md#鍵の形をした行は-commit-前の検査の固定の工程が止める).
//!
//! Two kinds of rule. A shape rule matches the form that a service gives its keys. `named-value` matches a literal
//! value given to a name that says it is a secret, which is how a dump of environment variables looks. Both are by
//! shape: a key of another form, under another name, is not found.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

pub const PRIVATE_KEY: &str = "private-key";
pub const NAMED_VALUE: &str = "named-value";

/// The shape rules other than the private key. A new one needs a pair in the tests.
const SHAPES: &[(&str, &str)] = &[
    ("aws-access-key", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
    (
        "github-token",
        r"\b(?:gh[pousr]_[A-Za-z0-9]{36,}|github_pat_[A-Za-z0-9_]{40,})",
    ),
    ("anthropic-key", r"\bsk-ant-[A-Za-z0-9_-]{40,}"),
    ("openai-key", r"\bsk-(?:proj|svcacct)-[A-Za-z0-9_-]{40,}"),
    ("slack-token", r"\bxox[abprs]-[0-9]{8,}-[A-Za-z0-9-]{10,}"),
    ("google-api-key", r"\bAIza[0-9A-Za-z_-]{35}"),
    ("stripe-key", r"\b(?:sk|rk)_live_[A-Za-z0-9]{20,}"),
];

/// Every rule name, the ones an exception can name.
pub fn names() -> Vec<&'static str> {
    let mut names = vec![PRIVATE_KEY];
    names.extend(SHAPES.iter().map(|(name, _)| *name));
    names.push(NAMED_VALUE);
    names
}

fn compiled(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern written in this file")
}

static SHAPE_PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    SHAPES
        .iter()
        .map(|(name, pattern)| (*name, compiled(pattern)))
        .collect()
});

/// The header of a private key where a key begins: the last thing on its line (a PEM file, `NAME=` of a dumped
/// environment, a multi-line string), or followed by an escaped newline and base64 (a log of JSON, escaped once or
/// more). A header that code only names, such as a constant of a parser, is not a key.
static KEY_HEADER: LazyLock<Regex> = LazyLock::new(|| {
    compiled(r"-----BEGIN [A-Z ]*PRIVATE KEY(?: BLOCK)?-----(?:\s*$|(?:\\+r)?\\+n[A-Za-z0-9+/]{16,})")
});

/// `name = value` in the forms of JSON (escaped too), `NAME=value`, YAML and code, with an optional type between.
static ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    compiled(
        r#"(?P<name>[A-Za-z_][A-Za-z0-9_.-]*)(?:\\?["'])?\]?(?P<sep>\s*:\s*&?(?:'[a-z]+\s+)?[A-Za-z_][A-Za-z0-9_<>\[\]]*\s*=|\s*(?::=|=>|[:=]))\s*(?:\\?"(?P<double>[^"\s\\]*)\\?"|\\?'(?P<single>[^'\s\\]*)\\?'|(?P<bare>[A-Za-z0-9+/_.~!@#%^*-][A-Za-z0-9+/_.=~!@#%^*-]*))"#,
    )
});

/// The ends of a name that say its value is a secret, with `-` and `.` read as `_`.
const SECRET_ENDS: &[&str] = &[
    "secret",
    "token",
    "passwd",
    "password",
    "api_key",
    "apikey",
    "access_key",
    "accesskey",
    "private_key",
    "privatekey",
    "secret_key",
    "secretkey",
];

/// What may follow such an end: the environment or the number of a key.
static NAME_TAIL: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"_(?:base|prod|production|dev|test|staging|live|[0-9]+)$"));

/// `UPPER_CASE`: the name of an environment variable, not its value.
static VARIABLE_NAME: LazyLock<Regex> = LazyLock::new(|| compiled(r"^[A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+$"));

/// Words joined by `-`, `_` or `.`: the name of a secret in a manifest, or an identifier in code.
static WORDS: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"^(?:[a-z]+|v?[0-9]{1,4})(?:[-_.](?:[a-z]+|v?[0-9]{1,4}))+$"));

/// A field access in code (`config.auth.token2`), looked at only where the value is not quoted.
static FIELD_ACCESS: LazyLock<Regex> =
    LazyLock::new(|| compiled(r"^[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)+$"));

/// Text that a placeholder holds and a key does not.
const PLACEHOLDERS: &[&str] = &[
    "example",
    "placeholder",
    "changeme",
    "change_me",
    "change-me",
    "dummy",
    "your_",
    "your-",
    "replace",
    "xxxx",
    "****",
    "....",
];

/// The fewest characters of a value that `named-value` looks at.
const VALUE_MIN: usize = 16;

/// The fewest letters of a name for a value that holds it to be taken as a reference to the thing named (a function, a
/// type). A shorter name, such as `password`, is often part of a real password.
const OWN_NAME_MIN: usize = 10;

/// Whether the value holds the name it is given to (`private_key: PKCS8PrivateKeyTypes`).
fn repeats(name: &str, value: &str) -> bool {
    let plain = |text: &str| text.to_ascii_lowercase().replace(['_', '-', '.'], "");
    let name = plain(name);
    name.len() >= OWN_NAME_MIN && plain(value).contains(&name)
}

fn names_a_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace(['-', '.'], "_");
    let name = NAME_TAIL.replace(&name, "");
    let name = name.strip_suffix('s').unwrap_or(&name);
    SECRET_ENDS.iter().any(|end| name.ends_with(end))
}

/// Whether a value written out (not a reference, a path, a name or a placeholder) is one a key could be.
fn literal(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    value.chars().count() >= VALUE_MIN
        && value.chars().any(|ch| ch.is_ascii_alphabetic())
        && value.chars().any(|ch| ch.is_ascii_digit())
        && ![
            "/", "./", "../", "~/", "$", "%", "sha1-", "sha256-", "sha256:", "sha384-", "sha512-",
        ]
        .iter()
        .any(|head| value.starts_with(head))
        && !value.contains("://")
        && !value.contains(['<', '>', '{', '}', '(', ')'])
        && !PLACEHOLDERS.iter().any(|mark| lower.contains(mark))
        && !VARIABLE_NAME.is_match(value)
        && !WORDS.is_match(value)
        && !path_to_a_file(value)
}

fn path_to_a_file(value: &str) -> bool {
    value.contains('/')
        && value.rsplit_once('.').is_some_and(|(_, extension)| {
            (1..=5).contains(&extension.len()) && extension.chars().all(|ch| ch.is_ascii_alphanumeric())
        })
}

/// Whether an unquoted value ends where a value ends. An expression goes on (`token = next2(x)`), while `NAME=value`
/// with no space around `=` is the form of an environment, a shell and a log, where more can follow.
fn ends_here(separator: &str, rest: &str) -> bool {
    let after = rest.trim_start();
    after.is_empty()
        || after.starts_with('#')
        || matches!(after.trim_end(), "," | ";" | "\\")
        || (separator == "=" && rest.starts_with([' ', '\t', ';', '&', ',', '"', '\'']))
}

/// Where the values of `named-value` are.
fn named_values(line: &str) -> Vec<Range<usize>> {
    let (mut found, mut from) = (Vec::new(), 0);
    while let Some(captures) = ASSIGNMENT.captures_at(line, from) {
        let name = captures.name("name").expect("the name is not optional");
        // The next search starts after the name, so that a value that holds another assignment is read too.
        from = name.end();
        if !names_a_secret(name.as_str()) {
            continue;
        }
        let separator = captures.name("sep").map_or("", |part| part.as_str());
        let value = captures.name("double").or_else(|| captures.name("single"));
        let value = value.or_else(|| {
            captures.name("bare").filter(|bare| {
                ends_here(separator, &line[bare.end()..])
                    && (bare.as_str().starts_with("eyJ") || !FIELD_ACCESS.is_match(bare.as_str()))
            })
        });
        if let Some(value) = value.filter(|value| literal(value.as_str()) && !repeats(name.as_str(), value.as_str())) {
            found.push(value.range());
        }
    }
    found
}

/// Whether what a shape rule matched is written as an example.
fn example(value: &str) -> bool {
    value.contains("EXAMPLE") || value.contains("xxxxxx") || value.contains("XXXXXX")
}

/// Every place in `line` that a rule matches, as (rule, where the value is).
pub fn find(line: &str) -> Vec<(&'static str, Range<usize>)> {
    let line = line.trim_end_matches('\r');
    let mut found: Vec<(&str, Range<usize>)> = Vec::new();
    found.extend(KEY_HEADER.find_iter(line).map(|hit| (PRIVATE_KEY, hit.range())));
    for (name, pattern) in SHAPE_PATTERNS.iter() {
        let hits = pattern.find_iter(line).filter(|hit| !example(hit.as_str()));
        found.extend(hits.map(|hit| (*name, hit.range())));
    }
    found.extend(named_values(line).into_iter().map(|range| (NAMED_VALUE, range)));
    found
}

#[cfg(test)]
mod tests;
