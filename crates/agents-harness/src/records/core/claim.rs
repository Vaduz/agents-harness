//! The claim of a key, `agents-harness/repos/<key>.json`: which clone the records under the key belong to, and who had them before (→ docs/decisions/records.md#記録の持ち主は-clone-の-git-ディレクトリの-id-と-claim-で決める).
//!
//! The facts about former owners are in the same file as the owner, so one atomic write changes both. Keys that this version does not know are ignored, so a later version may add some. A file that cannot be read
//! as a claim is not a claim of nobody: the caller treats it as another repository's.

use serde_json::{Value, json};

/// The version of the shape of the file.
pub const SCHEMA_VERSION: u64 = 1;

/// The clone the records belong to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owner {
    /// The id in the git directory of the Organizer's clone. None when it could not be written.
    pub id: Option<String>,
    /// The `origin` in the form two writings of one repository share (`worker_clone::comparable`, or the real path for a local one). None without an `origin`.
    pub origin: Option<String>,
    /// The Organizer's clone.
    pub root: String,
    pub at: String,
}

/// An owner whose records left the key (`records adopt`, `records set-aside`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Former {
    pub id: Option<String>,
    pub origin: Option<String>,
    /// The conversations (`claude-<id>`, `codex-<id>`) that the records named: they are not this key's next owner's to continue or to import.
    pub conversations: Vec<String>,
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Claim {
    pub owner: Option<Owner>,
    pub former: Vec<Former>,
}

fn optional(object: &serde_json::Map<String, Value>, key: &str) -> Option<Option<String>> {
    match object.get(key) {
        None | Some(Value::Null) => Some(None),
        Some(value) => value.as_str().map(|text| Some(text.to_string())),
    }
}

fn text(object: &serde_json::Map<String, Value>, key: &str) -> Option<String> {
    object.get(key)?.as_str().map(str::to_string)
}

fn owner_of(value: &Value) -> Option<Owner> {
    let object = value.as_object()?;
    Some(Owner {
        id: optional(object, "id")?,
        origin: optional(object, "origin")?,
        root: text(object, "root")?,
        at: text(object, "at")?,
    })
}

fn former_of(value: &Value) -> Option<Former> {
    let object = value.as_object()?;
    Some(Former {
        id: optional(object, "id")?,
        origin: optional(object, "origin")?,
        conversations: object
            .get("conversations")?
            .as_array()?
            .iter()
            .map(|entry| entry.as_str().map(str::to_string))
            .collect::<Option<_>>()?,
        at: text(object, "at")?,
    })
}

impl Owner {
    pub fn to_json(&self) -> Value {
        json!({"id": self.id, "origin": self.origin, "root": self.root, "at": self.at})
    }

    pub fn from_json(value: &Value) -> Option<Owner> {
        owner_of(value)
    }
}

impl Claim {
    pub fn to_json(&self) -> Value {
        let former: Vec<Value> = self
            .former
            .iter()
            .map(|former| {
                json!({"id": former.id, "origin": former.origin, "conversations": former.conversations, "at": former.at})
            })
            .collect();
        json!({
            "schema": SCHEMA_VERSION,
            "owner": self.owner.as_ref().map(Owner::to_json),
            "former": former,
        })
    }

    /// The claim a file holds. None for anything that is not one.
    pub fn parse(text: &str) -> Option<Claim> {
        let value: Value = serde_json::from_str(text).ok()?;
        let object = value.as_object()?;
        if object.get("schema")?.as_u64()? != SCHEMA_VERSION {
            return None;
        }
        let owner = match object.get("owner")? {
            Value::Null => None,
            value => Some(owner_of(value)?),
        };
        let former = object
            .get("former")?
            .as_array()?
            .iter()
            .map(former_of)
            .collect::<Option<_>>()?;
        Some(Claim { owner, former })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claim() -> Claim {
        Claim {
            owner: Some(Owner {
                id: Some("0123456789abcdef0123456789abcdef".into()),
                origin: None,
                root: "/w/app".into(),
                at: "2026-12-30T00:00:00.000Z".into(),
            }),
            former: vec![Former {
                id: None,
                origin: Some("example.com/me/app".into()),
                conversations: vec!["claude-a".into()],
                at: "2026-12-29T00:00:00.000Z".into(),
            }],
        }
    }

    #[test]
    fn a_claim_is_read_as_it_was_written_with_keys_this_version_does_not_know() {
        let written = claim().to_json();
        assert_eq!(Claim::parse(&written.to_string()), Some(claim()));
        let mut later = written.clone();
        later["added_later"] = json!(true);
        later["owner"]["added_later"] = json!(1);
        assert_eq!(Claim::parse(&later.to_string()), Some(claim()));
        assert_eq!(
            Claim::parse(r#"{"schema":1,"owner":null,"former":[]}"#),
            Some(Claim::default())
        );
        // Failing examples: another schema, no owner key, an owner without a root, and text that is not JSON.
        for text in [
            r#"{"schema":2,"owner":null,"former":[]}"#,
            r#"{"schema":1,"former":[]}"#,
            r#"{"schema":1,"owner":{"at":"x"},"former":[]}"#,
            "{",
        ] {
            assert_eq!(Claim::parse(text), None, "{text}");
        }
    }
}
