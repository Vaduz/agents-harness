//! One line of the events log: what the watch saw at one moment.
//!
//! Four kinds. `session` is a session changing state (or being found, or leaving), `quota` is a usage window moving, `alive` is the writer saying it is still there, and `watch` is the writer
//! starting or stopping. Every line has `schema`, `event` and `at` (UTC, the form of the tasks log). `clone` and `session` are in the same form as `harness tasks`' `clone` and `by.session`, so the two
//! logs join on them. The Schema file `src/agents_harness/schema/watch-event.schema.json` has one branch per kind, and a decision table holds it and this file together. A reader skips a line it
//! cannot read and counts it.

use serde_json::{Map, Value, json};

use crate::iso;
use crate::session_status::Status;

/// The version of the shape of a line.
pub const SCHEMA_VERSION: u64 = 1;

/// What a session was doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Busy,
    Idle,
    Waiting,
    Shell,
    Unknown,
}

impl State {
    pub const ALL: [State; 5] = [State::Busy, State::Idle, State::Waiting, State::Shell, State::Unknown];

    pub fn as_str(self) -> &'static str {
        match self {
            State::Busy => "busy",
            State::Idle => "idle",
            State::Waiting => "waiting",
            State::Shell => "shell",
            State::Unknown => "unknown",
        }
    }

    pub fn parse(text: &str) -> Option<State> {
        State::ALL.into_iter().find(|state| state.as_str() == text)
    }

    /// The state of a session row (`busy`, `idle`, `shell`, `waiting`): anything else (not readable, no record, a word the harness does not know) is unknown.
    pub fn of_row(status: &Status) -> State {
        match status {
            Status::Busy => State::Busy,
            Status::Idle => State::Idle,
            Status::Waiting => State::Waiting,
            Status::Shell => State::Shell,
            Status::Unreadable | Status::NoRecord | Status::Other(_) => State::Unknown,
        }
    }
}

/// Why a `session` line was written: the watch saw the change, or it wrote the state it found when it started writing (the first sample, or after taking over from a writer that stopped). A baseline is not a start or an end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Change,
    Baseline,
}

impl Cause {
    pub fn as_str(self) -> &'static str {
        match self {
            Cause::Change => "change",
            Cause::Baseline => "baseline",
        }
    }

    fn parse(text: &str) -> Option<Cause> {
        [Cause::Change, Cause::Baseline]
            .into_iter()
            .find(|cause| cause.as_str() == text)
    }
}

/// The writer starting or stopping (a stop is written only when it ends cleanly).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifecycle {
    Started,
    Stopped,
}

impl Lifecycle {
    pub fn as_str(self) -> &'static str {
        match self {
            Lifecycle::Started => "started",
            Lifecycle::Stopped => "stopped",
        }
    }

    fn parse(text: &str) -> Option<Lifecycle> {
        [Lifecycle::Started, Lifecycle::Stopped]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// A session changing state. `from` None is a start and `to` None is an end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionChange {
    /// `claude` or `codex`.
    pub agent: String,
    /// The conversation identifier (`harness sessions --json`'s `identifier`), when it can be read.
    pub session: Option<String>,
    pub pid: u32,
    /// The directory name of the clone the session works in (the root of the working tree that holds its cwd): the same form as the `clone` of the tasks log.
    pub clone: Option<String>,
    pub cwd: String,
    /// `AGENT_ROLE` of the process.
    pub role: Option<String>,
    pub from: Option<State>,
    pub to: Option<State>,
    pub cause: Cause,
}

/// A usage window of a backend, at the moment its value was seen to differ.
#[derive(Clone, Debug, PartialEq)]
pub struct QuotaPoint {
    pub backend: String,
    pub window: String,
    pub used_percent: f64,
    pub resets_at_ms: Option<i64>,
}

/// What the line says.
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Session(SessionChange),
    Quota(QuotaPoint),
    Alive,
    Watch(Lifecycle),
}

/// One line.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub at_ms: i64,
    pub body: Body,
}

/// For each kind, its name and the keys it has besides the common ones. The decision tables hold the Schema file to this.
pub const EVENT_KEYS: &[(&str, &[&str])] = &[
    (
        "session",
        &["agent", "session", "pid", "clone", "cwd", "role", "from", "to", "cause"],
    ),
    ("quota", &["backend", "window", "used_percent", "resets_at"]),
    ("alive", &[]),
    ("watch", &["kind"]),
];

/// The keys every line has.
pub const COMMON_KEYS: &[&str] = &["schema", "event", "at"];

fn nullable(value: Option<&String>) -> Value {
    value.map_or(Value::Null, |text| json!(text))
}

fn state_value(state: Option<State>) -> Value {
    state.map_or(Value::Null, |state| json!(state.as_str()))
}

impl Record {
    /// The name of the kind.
    pub fn name(&self) -> &'static str {
        match self.body {
            Body::Session(_) => "session",
            Body::Quota(_) => "quota",
            Body::Alive => "alive",
            Body::Watch(_) => "watch",
        }
    }

    /// The JSON of the line.
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("schema".into(), json!(SCHEMA_VERSION));
        object.insert("event".into(), json!(self.name()));
        object.insert("at".into(), json!(iso::format(self.at_ms)));
        match &self.body {
            Body::Session(change) => {
                object.insert("agent".into(), json!(change.agent));
                object.insert("session".into(), nullable(change.session.as_ref()));
                object.insert("pid".into(), json!(change.pid));
                object.insert("clone".into(), nullable(change.clone.as_ref()));
                object.insert("cwd".into(), json!(change.cwd));
                object.insert("role".into(), nullable(change.role.as_ref()));
                object.insert("from".into(), state_value(change.from));
                object.insert("to".into(), state_value(change.to));
                object.insert("cause".into(), json!(change.cause.as_str()));
            }
            Body::Quota(point) => {
                object.insert("backend".into(), json!(point.backend));
                object.insert("window".into(), json!(point.window));
                object.insert("used_percent".into(), json!(point.used_percent));
                object.insert(
                    "resets_at".into(),
                    point.resets_at_ms.map_or(Value::Null, |ms| json!(iso::format(ms))),
                );
            }
            Body::Alive => {}
            Body::Watch(kind) => {
                object.insert("kind".into(), json!(kind.as_str()));
            }
        }
        Value::Object(object)
    }

    /// The line as written (one line, no newline).
    pub fn encode(&self) -> String {
        self.to_json().to_string()
    }

    /// Reads one line. None for anything that is not a line this version writes (not an object, a missing or unknown key, a wrong type, another schema).
    pub fn from_json(value: &Value) -> Option<Record> {
        let object = value.as_object()?;
        if object.get("schema")?.as_u64()? != SCHEMA_VERSION {
            return None;
        }
        let name = object.get("event")?.as_str()?;
        let extra = EVENT_KEYS.iter().find(|(known, _)| *known == name)?.1;
        if object.len() != COMMON_KEYS.len() + extra.len() || object.keys().any(|key| !is_known(key, extra)) {
            return None;
        }
        let at_ms = iso::parse(object.get("at")?.as_str()?)?;
        let text = |key: &str| object.get(key)?.as_str().map(str::to_string);
        let optional_text = |key: &str| match object.get(key)? {
            Value::Null => Some(None),
            other => other.as_str().map(|text| Some(text.to_string())),
        };
        let optional_state = |key: &str| match object.get(key)? {
            Value::Null => Some(None),
            other => State::parse(other.as_str()?).map(Some),
        };
        let body = match name {
            "session" => Body::Session(SessionChange {
                agent: text("agent")?,
                session: optional_text("session")?,
                pid: u32::try_from(object.get("pid")?.as_u64()?).ok()?,
                clone: optional_text("clone")?,
                cwd: text("cwd")?,
                role: optional_text("role")?,
                from: optional_state("from")?,
                to: optional_state("to")?,
                cause: Cause::parse(&text("cause")?)?,
            }),
            "quota" => Body::Quota(QuotaPoint {
                backend: text("backend")?,
                window: text("window")?,
                used_percent: object.get("used_percent")?.as_f64()?,
                resets_at_ms: match optional_text("resets_at")? {
                    None => None,
                    Some(at) => Some(iso::parse(&at)?),
                },
            }),
            "alive" => Body::Alive,
            _ => Body::Watch(Lifecycle::parse(&text("kind")?)?),
        };
        Some(Record { at_ms, body })
    }
}

fn is_known(key: &str, extra: &[&str]) -> bool {
    COMMON_KEYS.contains(&key) || extra.contains(&key)
}

/// The records in a log's text, oldest first as written, and how many lines could not be read.
pub fn parse_lines(text: &str) -> (Vec<Record>, usize) {
    crate::jsonl::parse_lines(text, Record::from_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: i64 = 1_762_743_600_123;

    #[test]
    fn a_row_status_becomes_the_state_the_log_has_always_written_for_it() {
        // Passing: the four states the log knows. Failing: what the log cannot tell (not readable, no record, a word the harness does not know) is unknown, as it was when the words were compared.
        for (status, state) in [
            (Status::Busy, State::Busy),
            (Status::Idle, State::Idle),
            (Status::Waiting, State::Waiting),
            (Status::Shell, State::Shell),
            (Status::Unreadable, State::Unknown),
            (Status::NoRecord, State::Unknown),
            (Status::Other("thinking".to_string()), State::Unknown),
            (Status::Other("unknown".to_string()), State::Unknown),
        ] {
            assert_eq!(State::of_row(&status), state, "{status}");
            // The word written for the state is the word the row carried, for the four known ones.
            if state != State::Unknown {
                assert_eq!(state.as_str(), status.as_str());
            }
        }
    }

    fn session(from: Option<State>, to: Option<State>, cause: Cause) -> Record {
        Record {
            at_ms: AT,
            body: Body::Session(SessionChange {
                agent: "claude".into(),
                session: Some("claude-aaaa1111".into()),
                pid: 4242,
                clone: Some("repo4".into()),
                cwd: "/home/u/repo4/src".into(),
                role: Some("worker".into()),
                from,
                to,
                cause,
            }),
        }
    }

    fn every_kind() -> Vec<Record> {
        vec![
            session(Some(State::Idle), Some(State::Busy), Cause::Change),
            session(None, Some(State::Unknown), Cause::Baseline),
            session(Some(State::Waiting), None, Cause::Change),
            Record {
                at_ms: AT,
                body: Body::Quota(QuotaPoint {
                    backend: "claude".into(),
                    window: "5h".into(),
                    used_percent: 12.5,
                    resets_at_ms: Some(AT + 3_600_000),
                }),
            },
            Record {
                at_ms: AT,
                body: Body::Quota(QuotaPoint {
                    backend: "codex".into(),
                    window: "week".into(),
                    used_percent: 0.0,
                    resets_at_ms: None,
                }),
            },
            Record {
                at_ms: AT,
                body: Body::Alive,
            },
            Record {
                at_ms: AT,
                body: Body::Watch(Lifecycle::Started),
            },
            Record {
                at_ms: AT,
                body: Body::Watch(Lifecycle::Stopped),
            },
        ]
    }

    #[test]
    fn every_kind_survives_a_round_trip_through_a_line() {
        for record in every_kind() {
            let line = record.encode();
            assert!(!line.contains('\n'));
            let (read, skipped) = parse_lines(&line);
            assert_eq!((read, skipped), (vec![record.clone()], 0), "{line}");
        }
    }

    #[test]
    fn a_line_has_the_time_in_the_form_of_the_tasks_log() {
        let json = every_kind()[0].to_json();
        assert_eq!(json["at"], "2025-11-10T03:00:00.123Z");
        assert_eq!(json["schema"], 1);
    }

    #[test]
    fn a_line_that_is_not_ours_is_skipped_and_counted_and_does_not_hide_the_next() {
        let good = every_kind()[5].encode();
        let mut extra = every_kind()[5].to_json();
        extra["surprise"] = json!(1);
        let mut other_schema = every_kind()[5].to_json();
        other_schema["schema"] = json!(2);
        let mut bad_state = every_kind()[0].to_json();
        bad_state["to"] = json!("sleeping");
        let text = format!("{extra}\n{other_schema}\n{bad_state}\nnot json\n{{\"half\":\n{good}\n\n",);
        let (read, skipped) = parse_lines(&text);
        assert_eq!((read.len(), skipped), (1, 5));
    }

    #[test]
    fn a_line_without_a_key_of_its_kind_is_not_read() {
        for record in every_kind() {
            let (name, own) = EVENT_KEYS.iter().find(|(name, _)| *name == record.name()).unwrap();
            for key in *own {
                let mut broken = record.to_json();
                broken.as_object_mut().unwrap().remove(*key);
                assert_eq!(Record::from_json(&broken), None, "{name} without {key}");
            }
        }
    }

    #[test]
    fn the_keys_a_kind_writes_are_the_keys_listed_for_it() {
        for record in every_kind() {
            let (_, own) = EVENT_KEYS.iter().find(|(name, _)| *name == record.name()).unwrap();
            let mut written: Vec<String> = record.to_json().as_object().unwrap().keys().cloned().collect();
            let mut listed: Vec<String> = COMMON_KEYS
                .iter()
                .chain(own.iter())
                .map(std::string::ToString::to_string)
                .collect();
            written.sort();
            listed.sort();
            assert_eq!(written, listed, "{}", record.name());
        }
    }

    fn sorted(mut keys: Vec<&str>) -> Vec<&str> {
        keys.sort_unstable();
        keys
    }

    #[test]
    fn the_schema_file_has_one_branch_per_kind_with_the_keys_this_file_writes() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../src/agents_harness/schema/watch-event.schema.json"
        ))
        .unwrap();
        let branches = schema["oneOf"].as_array().unwrap();
        assert_eq!(branches.len(), EVENT_KEYS.len());
        for (name, own) in EVENT_KEYS {
            let branch = branches
                .iter()
                .find(|branch| branch["properties"]["event"]["const"] == *name)
                .unwrap_or_else(|| panic!("no branch for {name}"));
            let required = sorted(
                branch["required"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(Value::as_str)
                    .collect(),
            );
            assert_eq!(
                required,
                sorted(COMMON_KEYS.iter().chain(own.iter()).copied().collect()),
                "{name}: every key is required"
            );
            let properties = sorted(
                branch["properties"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect(),
            );
            assert_eq!(
                properties,
                sorted(COMMON_KEYS.iter().chain(own.iter()).copied().collect()),
                "{name}"
            );
            assert_eq!(branch["additionalProperties"], false);
        }
        let values = |branch: &str, key: &str| -> Vec<String> {
            branches
                .iter()
                .find(|candidate| candidate["properties"]["event"]["const"] == branch)
                .unwrap()["properties"][key]["enum"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect()
        };
        let states: Vec<String> = State::ALL.iter().map(|state| state.as_str().to_string()).collect();
        for key in ["from", "to"] {
            let branch = branches
                .iter()
                .find(|candidate| candidate["properties"]["event"]["const"] == "session")
                .unwrap();
            let listed: Vec<String> = branch["properties"][key]["enum"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|value| value.as_str().map(str::to_string))
                .collect();
            assert_eq!(listed, states, "{key}");
        }
        assert_eq!(values("session", "cause"), ["change", "baseline"]);
        assert_eq!(values("watch", "kind"), ["started", "stopped"]);
    }
}
