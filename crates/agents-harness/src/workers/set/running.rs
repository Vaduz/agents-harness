//! The model and the effort a session runs on, read from its conversation record: the last request the CLI made (the `api-request` rows carry `params.model` and `params.output_config.effort`; Claude Code 2.1.325, 2026-11-15).
//! This is what the API was asked, so it is the value that took effect, whichever way it was set (the launch flags, the picker, the profile).

use crate::stats::io::transcripts::Transcripts;
use crate::watch::io::file_window::read_tail;

/// How much of the end of the record is read: the requests come often, and a request row is small.
const TAIL_BYTES: u64 = 1024 * 1024;

/// What the last request asked for. The effort is None when the request carried none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Running {
    pub model: String,
    pub effort: Option<String>,
}

impl Running {
    /// `claude-sonnet-5-5 / medium`, or `claude-sonnet-5-5` when the request had no effort.
    pub fn describe(&self) -> String {
        match &self.effort {
            Some(effort) => format!("{} / {effort}", self.model),
            None => self.model.clone(),
        }
    }
}

/// The last request in `tail` (text of a record, which may begin in the middle of a row), None when it has none.
pub fn last_request(tail: &str) -> Option<Running> {
    tail.lines().rev().find_map(|line| {
        if !line.contains("\"api-request\"") {
            return None;
        }
        let row: serde_json::Value = serde_json::from_str(line).ok()?;
        if row.get("type")?.as_str()? != "api-request" {
            return None;
        }
        let params = row.get("params")?;
        Some(Running {
            model: params.get("model")?.as_str()?.to_string(),
            effort: params
                .get("output_config")
                .and_then(|config| config.get("effort"))
                .and_then(serde_json::Value::as_str)
                .map(str::to_string),
        })
    })
}

/// What the claude session `session_id` last asked for, None when its record cannot be found or has no request yet.
pub fn running_of(session_id: &str) -> Option<Running> {
    let file = Transcripts::of_this_user().path_of(&format!("claude-{session_id}"))?;
    last_request(&read_tail(&file, TAIL_BYTES))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(model: &str, effort: Option<&str>) -> String {
        let config = effort.map_or(String::new(), |level| {
            format!(r#","output_config":{{"effort":"{level}"}}"#)
        });
        format!(r#"{{"type":"api-request","params":{{"model":"{model}"{config}}},"timestamp":"t"}}"#)
    }

    #[test]
    fn the_last_request_gives_the_model_and_the_effort_that_took_effect() {
        let shape = r#"{"type":"api-request-shape","shape":{"model":"claude-x"}}"#;
        let blob = r#"{"type":"api-request-blob","message":"\"type\":\"api-request\""}"#;
        let tail = format!(
            "cut in the middle of a row\n{}\n{shape}\n{}\n{blob}\n{{\"type\":\"user\"}}\n",
            request("claude-sonnet-5-5", Some("high")),
            request("claude-haiku-5-5", Some("low"))
        );
        // Passing example: the newest request wins; rows of other types (the shape and the blob that name a request) and a cut row are skipped.
        let got = last_request(&tail).expect("a request");
        assert_eq!(got.describe(), "claude-haiku-5-5 / low");
        // A request without an effort.
        assert_eq!(
            last_request(&request("claude-opus-5-5", None)).unwrap().describe(),
            "claude-opus-5-5"
        );
        // Failing examples: no request.
        assert_eq!(last_request(&format!("{shape}\n{blob}\n")), None);
        assert_eq!(last_request(""), None);
    }
}
