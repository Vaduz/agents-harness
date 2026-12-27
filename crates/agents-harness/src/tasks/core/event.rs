//! One line of the tasks log (`events.jsonl`): what happened to a task (a Worker clone's one Issue).
//!
//! Six events: `assigned`, `reported`, `accepted`, `rejected`, `withdrawn` and `alerted` (the watch told the Organizer something about the task). Every line has `schema`, `event`, `at`, `repo`, `issue`, `clone`, `worker` and `by`
//! (who typed it: the role, the clone and the conversation identifier, the same form as `harness sessions --json`); the others are per event. The Schema file `src/agents_harness/schema/task-event.schema.json`
//! has one branch per event, and a decision table holds it and this file together. A reader skips a line it cannot read and counts it, so one bad line does not hide the rest.

use serde_json::{Map, Value, json};

use crate::role;

/// The version of the shape of a line.
pub const SCHEMA_VERSION: u64 = 1;

/// Who typed the command: an Organizer or a Worker (decided by the clone it was typed in), or the harness itself (the watch's notice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Organizer,
    Worker,
    Harness,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Organizer => role::ORGANIZER,
            Role::Worker => role::WORKER,
            Role::Harness => "harness",
        }
    }

    fn parse(text: &str) -> Option<Role> {
        [Role::Organizer, Role::Worker, Role::Harness]
            .into_iter()
            .find(|role| role.as_str() == text)
    }
}

/// What the watch told the Organizer: the task's session is gone, or the Worker has stayed idle without reporting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AlertKind {
    NoSession,
    Idle,
}

impl AlertKind {
    pub fn as_str(self) -> &'static str {
        match self {
            AlertKind::NoSession => "no-session",
            AlertKind::Idle => "idle",
        }
    }

    fn parse(text: &str) -> Option<AlertKind> {
        [AlertKind::NoSession, AlertKind::Idle]
            .into_iter()
            .find(|kind| kind.as_str() == text)
    }
}

/// Who typed it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct By {
    pub role: Role,
    /// The directory name of the clone it was typed in.
    pub clone: String,
    /// The conversation identifier (`claude-<id>`, `codex-<id>`), when it is known.
    pub session: Option<String>,
}

/// What happened, with what only that event carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Assigned {
        /// The Worker's conversation identifier at that time.
        session: Option<String>,
        /// The id of the message that carried it (`harness message`).
        message: Option<String>,
        /// The conditions to start, as the Organizer wrote them.
        note: Option<String>,
        /// The flow the task is worked in (`pr`), as `[tasks] flow` was when it was assigned. Written only for the PR flow: a line without it is the push flow, which a harness that does not know the key still reads.
        flow: Option<String>,
        /// How the pull request is merged (`squash` or `merge`), as `[tasks] merge_method` was when it was assigned. Written with the flow.
        merge_method: Option<String>,
    },
    Reported {
        commit: String,
        message: Option<String>,
        summary: Option<String>,
        /// The number of the pull request, when the report was made in the PR flow and GitHub could be asked.
        pr: Option<u64>,
        /// The branch the pull request comes from, in the PR flow.
        branch: Option<String>,
    },
    Accepted,
    Rejected {
        reason: String,
        message: Option<String>,
    },
    Withdrawn {
        reason: Option<String>,
    },
    Alerted {
        kind: AlertKind,
        message: Option<String>,
    },
}

/// One line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub at: String,
    pub repo: String,
    pub issue: String,
    /// The Worker clone the task belongs to (the directory name): the key a task is tied to, since a pid and a conversation change at every restart.
    pub clone: String,
    pub worker: u32,
    pub by: By,
    pub kind: Kind,
}

/// For each event, its name and the keys it has besides the common ones. The decision tables hold the Schema file to this.
pub const EVENT_KEYS: &[(&str, &[&str])] = &[
    ("assigned", &["session", "message", "note", "flow", "merge_method"]),
    ("reported", &["commit", "message", "summary", "pr", "branch"]),
    ("accepted", &[]),
    ("rejected", &["reason", "message"]),
    ("withdrawn", &["reason"]),
    ("alerted", &["kind", "message"]),
];

/// The keys every line has.
pub const COMMON_KEYS: &[&str] = &["schema", "event", "at", "repo", "issue", "clone", "worker", "by"];

impl Kind {
    /// The name of the event.
    pub fn name(&self) -> &'static str {
        match self {
            Kind::Assigned { .. } => "assigned",
            Kind::Reported { .. } => "reported",
            Kind::Accepted => "accepted",
            Kind::Rejected { .. } => "rejected",
            Kind::Withdrawn { .. } => "withdrawn",
            Kind::Alerted { .. } => "alerted",
        }
    }
}

fn put(object: &mut Map<String, Value>, key: &str, value: Option<&String>) {
    if let Some(value) = value {
        object.insert(key.to_string(), json!(value));
    }
}

impl Event {
    /// The JSON of the line.
    pub fn to_json(&self) -> Value {
        let mut object = Map::new();
        object.insert("schema".into(), json!(SCHEMA_VERSION));
        object.insert("event".into(), json!(self.kind.name()));
        object.insert("at".into(), json!(self.at));
        object.insert("repo".into(), json!(self.repo));
        object.insert("issue".into(), json!(self.issue));
        object.insert("clone".into(), json!(self.clone));
        object.insert("worker".into(), json!(self.worker));
        let mut by = Map::new();
        by.insert("role".into(), json!(self.by.role.as_str()));
        by.insert("clone".into(), json!(self.by.clone));
        by.insert(
            "session".into(),
            self.by.session.as_ref().map_or(Value::Null, |session| json!(session)),
        );
        object.insert("by".into(), Value::Object(by));
        match &self.kind {
            Kind::Assigned {
                session,
                message,
                note,
                flow,
                merge_method,
            } => {
                put(&mut object, "session", session.as_ref());
                put(&mut object, "message", message.as_ref());
                put(&mut object, "note", note.as_ref());
                put(&mut object, "flow", flow.as_ref());
                put(&mut object, "merge_method", merge_method.as_ref());
            }
            Kind::Reported {
                commit,
                message,
                summary,
                pr,
                branch,
            } => {
                object.insert("commit".into(), json!(commit));
                put(&mut object, "message", message.as_ref());
                put(&mut object, "summary", summary.as_ref());
                if let Some(pr) = pr {
                    object.insert("pr".into(), json!(pr));
                }
                put(&mut object, "branch", branch.as_ref());
            }
            Kind::Accepted => {}
            Kind::Rejected { reason, message } => {
                object.insert("reason".into(), json!(reason));
                put(&mut object, "message", message.as_ref());
            }
            Kind::Withdrawn { reason } => put(&mut object, "reason", reason.as_ref()),
            Kind::Alerted { kind, message } => {
                object.insert("kind".into(), json!(kind.as_str()));
                put(&mut object, "message", message.as_ref());
            }
        }
        Value::Object(object)
    }

    /// Reads one line. None for anything that is not a line this version writes (not an object, a missing or unknown key, a wrong type, another schema).
    pub fn from_json(value: &Value) -> Option<Event> {
        let object = value.as_object()?;
        if object.get("schema")?.as_u64()? != SCHEMA_VERSION {
            return None;
        }
        let name = object.get("event")?.as_str()?;
        let extra = EVENT_KEYS.iter().find(|(known, _)| *known == name)?.1;
        if object
            .keys()
            .any(|key| !COMMON_KEYS.contains(&key.as_str()) && !extra.contains(&key.as_str()))
        {
            return None;
        }
        let text = |key: &str| object.get(key)?.as_str().map(str::to_string);
        let optional = |key: &str| match object.get(key) {
            None => Some(None),
            Some(value) => value.as_str().map(|text| Some(text.to_string())),
        };
        let by = object.get("by")?.as_object()?;
        let by = By {
            role: Role::parse(by.get("role")?.as_str()?)?,
            clone: by.get("clone")?.as_str()?.to_string(),
            session: match by.get("session")? {
                Value::Null => None,
                other => Some(other.as_str()?.to_string()),
            },
        };
        let kind = match name {
            "assigned" => Kind::Assigned {
                session: optional("session")?,
                message: optional("message")?,
                note: optional("note")?,
                flow: optional("flow")?,
                merge_method: optional("merge_method")?,
            },
            "reported" => Kind::Reported {
                commit: text("commit")?,
                message: optional("message")?,
                summary: optional("summary")?,
                pr: match object.get("pr") {
                    None => None,
                    Some(value) => Some(value.as_u64()?),
                },
                branch: optional("branch")?,
            },
            "accepted" => Kind::Accepted,
            "rejected" => Kind::Rejected {
                reason: text("reason")?,
                message: optional("message")?,
            },
            "withdrawn" => Kind::Withdrawn {
                reason: optional("reason")?,
            },
            _ => Kind::Alerted {
                kind: AlertKind::parse(&text("kind")?)?,
                message: optional("message")?,
            },
        };
        Some(Event {
            at: text("at")?,
            repo: text("repo")?,
            issue: text("issue")?,
            clone: text("clone")?,
            worker: u32::try_from(object.get("worker")?.as_u64()?).ok()?,
            by,
            kind,
        })
    }
}

/// The events in a log's text, oldest first, and how many lines could not be read.
pub fn parse_lines(text: &str) -> (Vec<Event>, usize) {
    crate::jsonl::parse_lines(text, Event::from_json)
}

#[cfg(test)]
pub fn sample(kind: Kind) -> Event {
    Event {
        at: "2026-11-10T03:00:00.000Z".into(),
        repo: "repo-3fa91c2e".into(),
        issue: "656".into(),
        clone: "repo4".into(),
        worker: 4,
        by: By {
            role: Role::Organizer,
            clone: "repo".into(),
            session: Some("claude-aaaa1111".into()),
        },
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_role_is_read_from_its_word_and_from_no_other_spelling() {
        for role in [Role::Organizer, Role::Worker, Role::Harness] {
            assert_eq!(Role::parse(role.as_str()).map(Role::as_str), Some(role.as_str()));
        }
        assert_eq!(Role::Organizer.as_str(), "organizer");
        assert_eq!(Role::Worker.as_str(), "worker");
        // Failing examples: a different spelling is not a role.
        for other in ["Organizer", "WORKER", "workers", " worker", ""] {
            assert!(Role::parse(other).is_none(), "{other:?}");
        }
    }

    fn every_kind() -> Vec<Kind> {
        vec![
            // The PR flow: the flow and the way to merge, and the pull request with its branch.
            Kind::Assigned {
                session: None,
                message: None,
                note: None,
                flow: Some("pr".into()),
                merge_method: Some("merge".into()),
            },
            Kind::Reported {
                commit: "abc1234".into(),
                message: None,
                summary: None,
                pr: Some(715),
                branch: Some("issue-712".into()),
            },
            Kind::Assigned {
                session: Some("codex-019a".into()),
                message: Some("m-1-12345678".into()),
                note: Some("先に別の Issue".into()),
                flow: None,
                merge_method: None,
            },
            Kind::Assigned {
                session: None,
                message: None,
                note: None,
                flow: None,
                merge_method: None,
            },
            Kind::Reported {
                commit: "abc1234".into(),
                message: Some("m-2-12345678".into()),
                summary: None,
                pr: None,
                branch: None,
            },
            Kind::Accepted,
            Kind::Rejected {
                reason: "判定表が足りない".into(),
                message: Some("m-3-12345678".into()),
            },
            Kind::Withdrawn { reason: None },
            Kind::Alerted {
                kind: AlertKind::Idle,
                message: None,
            },
        ]
    }

    #[test]
    fn every_event_reads_back_as_written_and_names_only_its_own_keys() {
        for kind in every_kind() {
            let event = sample(kind);
            let json = event.to_json();
            assert_eq!(Event::from_json(&json), Some(event.clone()), "{json}");
            let keys: Vec<&str> = json.as_object().unwrap().keys().map(String::as_str).collect();
            let extra = EVENT_KEYS
                .iter()
                .find(|(name, _)| *name == event.kind.name())
                .unwrap()
                .1;
            assert!(
                keys.iter().all(|key| COMMON_KEYS.contains(key) || extra.contains(key)),
                "{keys:?}"
            );
            assert!(COMMON_KEYS.iter().all(|key| keys.contains(key)), "{keys:?}");
        }
    }

    #[test]
    fn a_line_this_version_does_not_write_is_not_read() {
        let good = sample(Kind::Accepted).to_json();
        let with = |key: &str, value: Value| {
            let mut json = good.clone();
            json[key] = value;
            json
        };
        let without = |key: &str| {
            let mut json = good.clone();
            json.as_object_mut().unwrap().remove(key);
            json
        };
        let rows: Vec<(&str, Value)> = vec![
            ("another schema", with("schema", json!(2))),
            ("an unknown event", with("event", json!("closed"))),
            ("a key of another event", with("reason", json!("x"))),
            ("a worker that is not a number", with("worker", json!("4"))),
            ("no issue", without("issue")),
            ("no by", without("by")),
            ("not an object", json!([1])),
        ];
        for (label, json) in rows {
            assert_eq!(Event::from_json(&json), None, "{label}");
        }
        assert!(Event::from_json(&good).is_some());
    }

    #[test]
    fn unreadable_lines_are_counted_and_the_rest_is_kept() {
        let text = format!(
            "{}\nnot json\n\n{}\n{{\"schema\":1}}\n",
            sample(Kind::Accepted).to_json(),
            sample(Kind::Withdrawn { reason: None }).to_json()
        );
        let (events, skipped) = parse_lines(&text);
        assert_eq!((events.len(), skipped), (2, 2));
    }

    /// The keys each event must have besides the common ones (the others are optional).
    const REQUIRED_OWN: &[(&str, &[&str])] = &[
        ("assigned", &[]),
        ("reported", &["commit"]),
        ("accepted", &[]),
        ("rejected", &["reason"]),
        ("withdrawn", &[]),
        ("alerted", &["kind"]),
    ];

    fn sorted(mut keys: Vec<&str>) -> Vec<&str> {
        keys.sort_unstable();
        keys
    }

    #[test]
    fn the_schema_file_has_one_branch_per_event_with_the_keys_this_file_writes() {
        let schema: Value = serde_json::from_str(include_str!(
            "../../../../../src/agents_harness/schema/task-event.schema.json"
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
            let own_required = REQUIRED_OWN.iter().find(|(known, _)| known == name).unwrap().1;
            assert_eq!(
                required,
                sorted(COMMON_KEYS.iter().chain(own_required).copied().collect()),
                "{name}"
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
        // The roles and the alert kinds the schema lists are the ones this file writes.
        let by = &branches[0]["properties"]["by"]["properties"]["role"]["enum"];
        let roles: Vec<&str> = [Role::Organizer, Role::Worker, Role::Harness]
            .iter()
            .map(|role| role.as_str())
            .collect();
        assert_eq!(
            by.as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>(),
            roles
        );
        let alerted = branches
            .iter()
            .find(|branch| branch["properties"]["event"]["const"] == "alerted")
            .unwrap();
        let kinds: Vec<&str> = [AlertKind::NoSession, AlertKind::Idle]
            .iter()
            .map(|kind| kind.as_str())
            .collect();
        assert_eq!(
            alerted["properties"]["kind"]["enum"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>(),
            kinds
        );
    }

    #[test]
    fn a_line_without_a_required_key_of_its_event_is_not_read() {
        for (name, own) in REQUIRED_OWN {
            let kind = match *name {
                "assigned" => Kind::Assigned {
                    session: None,
                    message: None,
                    note: None,
                    flow: None,
                    merge_method: None,
                },
                "reported" => Kind::Reported {
                    commit: "a".into(),
                    message: None,
                    summary: None,
                    pr: None,
                    branch: None,
                },
                "accepted" => Kind::Accepted,
                "rejected" => Kind::Rejected {
                    reason: "r".into(),
                    message: None,
                },
                "withdrawn" => Kind::Withdrawn { reason: None },
                _ => Kind::Alerted {
                    kind: AlertKind::Idle,
                    message: None,
                },
            };
            let line = sample(kind).to_json();
            for key in *own {
                let mut broken = line.clone();
                broken.as_object_mut().unwrap().remove(*key);
                assert_eq!(Event::from_json(&broken), None, "{name} without {key}");
            }
            let mut extra = line.clone();
            extra["surprise"] = json!(1);
            assert_eq!(Event::from_json(&extra), None, "{name} with a surprise");
        }
    }

    #[test]
    fn a_task_of_the_push_flow_writes_none_of_the_keys_of_the_pr_flow() {
        // The line of the push flow is what a harness that does not know the keys reads, so they are written only for the PR flow (passing: no key; failing: the keys are there when the values are).
        let push = sample(Kind::Assigned {
            session: None,
            message: None,
            note: None,
            flow: None,
            merge_method: None,
        })
        .to_json();
        assert!(
            push.get("flow").is_none() && push.get("merge_method").is_none(),
            "{push}"
        );
        let report = sample(Kind::Reported {
            commit: "a".into(),
            message: None,
            summary: None,
            pr: None,
            branch: None,
        })
        .to_json();
        assert!(report.get("pr").is_none() && report.get("branch").is_none(), "{report}");
        let pr = sample(Kind::Reported {
            commit: "a".into(),
            message: None,
            summary: None,
            pr: Some(7),
            branch: Some("issue-7".into()),
        })
        .to_json();
        assert_eq!(pr["pr"], 7);
        assert_eq!(pr["branch"], "issue-7");
        // A `pr` that is not a number is not a line of this version.
        let mut broken = pr.clone();
        broken["pr"] = serde_json::json!("7");
        assert!(Event::from_json(&broken).is_none());
    }
}
