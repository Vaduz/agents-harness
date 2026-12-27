//! `gh api`: whether the call writes, and the fields and the request body it sends.

use super::{Head, Item, Write, find, head, literal, strip};
use crate::hooks::guard::publish::shell::{Part, Word};

/// `gh api`: what is sent in fields and in `--input`.
pub(super) fn api(args: &[Word]) -> Option<Write> {
    let valued: &[(char, &str)] = &[
        ('X', "--method"),
        ('f', "--raw-field"),
        ('F', "--field"),
        (' ', "--input"),
        ('H', "--header"),
        ('q', "--jq"),
        ('t', "--template"),
        ('p', "--preview"),
        (' ', "--hostname"),
        (' ', "--cache"),
    ];
    let mut write = Write::default();
    let (mut method, mut endpoint) = (None, None);
    let mut at = 0;
    while at < args.len() {
        let word = &args[at];
        at += 1;
        let Some((short, long)) = valued.iter().find(|flag| find(word, &[**flag], "i").is_some()) else {
            if matches!(head(word), Head::Argument) && endpoint.is_none() {
                endpoint = literal(word);
            }
            continue;
        };
        let value = find(word, &[(*short, long)], "i").flatten().or_else(|| {
            at += 1;
            args.get(at - 1).cloned()
        });
        let Some(value) = value else { continue };
        match *long {
            "--method" => method = literal(&value).map(str::to_ascii_uppercase),
            "--input" => write.items.push(Item::Input(value)),
            "--field" | "--raw-field" => {
                let split = match value.first() {
                    Some(Part::Text(text)) => text.find('=').map(|eq| (text[..eq].to_string(), eq + 1)),
                    _ => None,
                };
                let (key, data) = match split {
                    Some((key, skip)) => (key, strip(&value, skip)),
                    None => (String::new(), value),
                };
                // Only `-F` reads `@file`; `-f` sends the `@` as it is.
                let file = matches!(data.first(), Some(Part::Text(text)) if text.starts_with('@'));
                let item = if file && *long == "--field" {
                    Item::File(strip(&data, 1))
                } else {
                    Item::Text(data)
                };
                if key == "query" && endpoint == Some("graphql") {
                    write.query = Some(item);
                } else {
                    write.items.push(item);
                }
            }
            _ => {}
        }
    }
    let writes = match method.as_deref() {
        Some("GET" | "HEAD") => false,
        Some(_) => true,
        None => !write.items.is_empty() || write.query.is_some(),
    };
    writes.then_some(write)
}
