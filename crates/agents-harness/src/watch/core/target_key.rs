//! The key of a selectable row (`server:admin`): the one place its form is written. The targets build it and the screen compares against it, so a prefix cannot be
//! changed on one side only. Pure.

/// What a key stands for: a kind and its identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKey<'a> {
    Ssh,
    Server(&'a str),
    Session(u32),
    Service(&'a str),
    Tool(&'a str),
    Pane(&'a str),
}

impl TargetKey<'_> {
    /// The key string. Built from identity, not row position.
    pub fn to_key(self) -> String {
        match self {
            TargetKey::Ssh => "ssh:agent".to_string(),
            TargetKey::Server(name) => format!("server:{name}"),
            TargetKey::Session(pid) => format!("session:{pid}"),
            TargetKey::Service(name) => format!("service:{name}"),
            TargetKey::Tool(name) => format!("tool:{name}"),
            TargetKey::Pane(name) => format!("pane:{name}"),
        }
    }

    /// Whether `selected` (the cursor's key, if any) is this one.
    pub fn is_selected(self, selected: Option<&str>) -> bool {
        selected == Some(self.to_key().as_str())
    }
}

/// The identifier part of a key: what follows the first `:`. A key without one is returned whole, and a `:` inside the identifier is kept.
pub fn id_of_key(key: &str) -> &str {
    key.split_once(':').map_or(key, |(_, id)| id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_builds_its_documented_form() {
        assert_eq!(TargetKey::Ssh.to_key(), "ssh:agent");
        assert_eq!(TargetKey::Server("admin").to_key(), "server:admin");
        assert_eq!(TargetKey::Session(111).to_key(), "session:111");
        assert_eq!(TargetKey::Service("Claude").to_key(), "service:Claude");
        assert_eq!(TargetKey::Tool("codex").to_key(), "tool:codex");
        assert_eq!(TargetKey::Pane("event").to_key(), "pane:event");
    }

    // Failing examples: nothing selected, another id of the same kind, and the same id of another kind. Passing: the key of its own kind and id.
    #[test]
    fn only_the_key_of_the_same_kind_and_id_is_selected() {
        let all = [
            TargetKey::Ssh,
            TargetKey::Server("x"),
            TargetKey::Session(1),
            TargetKey::Service("x"),
            TargetKey::Tool("x"),
            TargetKey::Pane("x"),
        ];
        for (at, key) in all.iter().enumerate() {
            assert!(key.is_selected(Some(&key.to_key())), "{key:?}");
            assert!(!key.is_selected(None), "{key:?}");
            for (other_at, other) in all.iter().enumerate() {
                assert_eq!(
                    key.is_selected(Some(&other.to_key())),
                    at == other_at,
                    "{key:?} vs {other:?}"
                );
            }
        }
        assert!(!TargetKey::Session(1).is_selected(Some("session:2")));
        assert!(!TargetKey::Tool("a").is_selected(Some("tool:b")));
    }

    // Failing examples: a key whose identifier contains `:` is cut at the second one; a key without `:` loses something. Passing: the rest after the first `:`.
    #[test]
    fn the_id_of_a_key_is_what_follows_the_first_colon() {
        assert_eq!(id_of_key("server:admin"), "admin");
        assert_eq!(id_of_key("session:111"), "111");
        assert_eq!(id_of_key("pane:a:b"), "a:b");
        assert_eq!(id_of_key("plain"), "plain");
        assert_eq!(id_of_key(&TargetKey::Service("x:y").to_key()), "x:y");
    }
}
