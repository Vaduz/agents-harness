//! Reading the summary of a statuspage.io page. Pure; nothing here touches the network.
//!
//! Many services publish through statuspage.io, and the summary endpoint (version 2 of its API) has the same shape for all of them. The watcher reads it on a slow interval so
//! that "is this machine broken or is the service down" can be answered on the spot. What is shown is the overall indicator and **only the names of the
//! components that are not operational**: listing them all runs past twenty rows of things nobody reads while everything works.

use serde_json::Value;

use super::types::machine::{ServiceCard, ServiceIndicator};
use crate::msg;

/// The `status.indicator`. An unfamiliar value falls to `Unknown`.
fn indicator(value: Option<&Value>) -> ServiceIndicator {
    match value.and_then(Value::as_str) {
        Some("none") => ServiceIndicator::None,
        Some("minor") => ServiceIndicator::Minor,
        Some("major") => ServiceIndicator::Major,
        Some("critical") => ServiceIndicator::Critical,
        Some("maintenance") => ServiceIndicator::Maintenance,
        _ => ServiceIndicator::Unknown,
    }
}

/// The names of the components that are not operational, each with its status. Group rows do not count.
fn degraded_components(value: Option<&Value>) -> Vec<String> {
    let Some(items) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let component = item.as_object()?;
            if component.get("group") == Some(&Value::Bool(true)) {
                return None;
            }
            let status = component.get("status").and_then(Value::as_str).unwrap_or("");
            let name = component.get("name").and_then(Value::as_str).unwrap_or("");
            (!status.is_empty() && status != "operational" && !name.is_empty()).then(|| format!("{name} ({status})"))
        })
        .collect()
}

/// Folds one summary into a card. An unreadable response still returns a card, with the reason in `error`: the row is never dropped.
pub fn parse_service_summary(name: &str, page_url: &str, raw: &str) -> ServiceCard {
    let Ok(parsed) = serde_json::from_str::<Value>(raw) else {
        return unavailable_service(name, page_url, &msg!("watch.services.unreadable", "応答を読めなかった"));
    };
    let (Some(root), Some(status)) = (parsed.as_object(), parsed.get("status").and_then(Value::as_object)) else {
        return unavailable_service(
            name,
            page_url,
            &msg!("watch.services.no_status", "応答に status が無い"),
        );
    };
    ServiceCard {
        name: name.to_string(),
        page_url: page_url.to_string(),
        indicator: indicator(status.get("indicator")),
        description: status
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        degraded: degraded_components(root.get("components")),
        error: None,
    }
}

/// The card for a service that could not be reached. **The row stays**, or nobody would notice that it is not being watched.
pub fn unavailable_service(name: &str, page_url: &str, reason: &str) -> ServiceCard {
    ServiceCard {
        name: name.to_string(),
        page_url: page_url.to_string(),
        indicator: ServiceIndicator::Unknown,
        description: String::new(),
        degraded: Vec::new(),
        error: Some(reason.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://status.example.com";

    #[test]
    fn every_indicator_is_read_and_an_unfamiliar_one_is_unknown() {
        for (word, want) in [
            ("none", ServiceIndicator::None),
            ("minor", ServiceIndicator::Minor),
            ("major", ServiceIndicator::Major),
            ("critical", ServiceIndicator::Critical),
            ("maintenance", ServiceIndicator::Maintenance),
            ("degraded", ServiceIndicator::Unknown),
            ("", ServiceIndicator::Unknown),
        ] {
            let raw = format!(r#"{{"status":{{"indicator":"{word}","description":"d"}},"components":[]}}"#);
            let card = parse_service_summary("S", PAGE, &raw);
            assert_eq!(card.indicator, want, "{word}");
            assert_eq!(card.error, None, "{word}: a readable summary has no error");
            assert_eq!(card.description, "d");
        }
        // A non-string indicator is unknown, not an error.
        let card = parse_service_summary("S", PAGE, r#"{"status":{"indicator":3}}"#);
        assert_eq!((card.indicator, card.error), (ServiceIndicator::Unknown, None));
    }

    #[test]
    fn only_components_that_are_not_operational_are_listed() {
        let raw = r#"{"status":{"indicator":"minor","description":"Partially Degraded Service"},
            "components":[
              {"name":"API","status":"operational"},
              {"name":"Claude Code","status":"degraded_performance"},
              {"name":"Console","status":"major_outage"},
              {"name":"Group","status":"major_outage","group":true},
              {"name":"","status":"major_outage"},
              {"name":"No status"},
              "not an object"
            ]}"#;
        let card = parse_service_summary("Claude", PAGE, raw);
        assert_eq!(
            card.degraded,
            ["Claude Code (degraded_performance)", "Console (major_outage)"]
        );
        assert_eq!(card.name, "Claude");
        assert_eq!(card.page_url, PAGE);
        assert_eq!(card.description, "Partially Degraded Service");
        // No components at all is an empty list, not an error.
        let bare = parse_service_summary("S", PAGE, r#"{"status":{"indicator":"none"}}"#);
        assert!(bare.degraded.is_empty() && bare.error.is_none() && bare.description.is_empty());
    }

    #[test]
    fn an_unreadable_response_keeps_the_row_with_the_reason() {
        // Failing examples: not JSON, JSON without a status, and a status that is not an object.
        let unreadable = msg!("watch.services.unreadable", "応答を読めなかった");
        let no_status = msg!("watch.services.no_status", "応答に status が無い");
        for (raw, reason) in [
            ("<html>", &unreadable),
            ("", &unreadable),
            ("[]", &no_status),
            ("{}", &no_status),
            (r#"{"status":"ok"}"#, &no_status),
        ] {
            let card = parse_service_summary("S", PAGE, raw);
            assert_eq!(card, unavailable_service("S", PAGE, reason), "{raw:?}");
            assert_eq!(card.indicator, ServiceIndicator::Unknown);
        }
    }
}
