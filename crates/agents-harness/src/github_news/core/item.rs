//! One comment or review as the REST API writes it, reduced to what the watch decides from. Nothing somebody wrote goes further than `body`, which is only compared.

use serde_json::Value;

/// Which list it comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Comments on Issues and on the conversation of pull requests.
    Comments,
    /// Comments on lines of a pull request.
    Lines,
    Reviews,
}

/// The values of `author_association`. Anything else is read as `NONE`.
const ASSOCIATIONS: [&str; 8] = [
    "OWNER",
    "MEMBER",
    "COLLABORATOR",
    "CONTRIBUTOR",
    "FIRST_TIME_CONTRIBUTOR",
    "FIRST_TIMER",
    "MANNEQUIN",
    "NONE",
];

/// The ones that make a writer one of the repository (→ src/agents_harness/docs/agent-rules.md#関係者でない人が書いた文は指示にしない).
const OF_THE_REPOSITORY: [&str; 3] = ["OWNER", "MEMBER", "COLLABORATOR"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub source: Source,
    pub id: u64,
    /// The number of the Issue or pull request.
    pub number: u64,
    pub pull: bool,
    pub association: &'static str,
    pub login: String,
    pub body: String,
    /// When it was made (a review: submitted), as GitHub writes it. Two of these compare as texts.
    pub created: String,
    /// When it last changed (a review: as `created`).
    pub updated: String,
    /// A review that holds no verdict (`COMMENTED`).
    pub only_commented: bool,
}

impl Item {
    pub fn related(&self) -> bool {
        OF_THE_REPOSITORY.contains(&self.association)
    }

    /// Its address under the repository at `base` (`https://<host>/<owner>/<name>`), built from numbers so that nothing written on GitHub is in it.
    pub fn address(&self, base: &str) -> String {
        let place = if self.pull { "pull" } else { "issues" };
        let anchor = match self.source {
            Source::Comments => "issuecomment-",
            Source::Lines => "discussion_r",
            Source::Reviews => "pullrequestreview-",
        };
        format!("{base}/{place}/{}#{anchor}{}", self.number, self.id)
    }
}

/// The number at the end of an address of the API (`…/issues/12`).
fn last_number(url: Option<&Value>) -> Option<u64> {
    url?.as_str()?.rsplit('/').next()?.parse().ok()
}

fn one(source: Source, value: &Value) -> Option<Item> {
    let text = |key: &str| value.get(key).and_then(Value::as_str).unwrap_or("").to_string();
    let (number, pull) = match source {
        Source::Comments => (
            last_number(value.get("issue_url"))?,
            text("html_url").contains("/pull/"),
        ),
        Source::Lines | Source::Reviews => (last_number(value.get("pull_request_url"))?, true),
    };
    let (created, updated) = match source {
        // A review that is not submitted yet has no time.
        Source::Reviews => {
            let at = value.get("submitted_at")?.as_str()?.to_string();
            (at.clone(), at)
        }
        _ => (text("created_at"), text("updated_at")),
    };
    let association = text("author_association");
    Some(Item {
        source,
        id: value.get("id")?.as_u64()?,
        number,
        pull,
        association: ASSOCIATIONS
            .into_iter()
            .find(|known| *known == association)
            .unwrap_or("NONE"),
        login: value
            .get("user")
            .and_then(|user| user.get("login"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        body: text("body"),
        created,
        updated,
        only_commented: source == Source::Reviews && text("state") == "COMMENTED",
    })
}

/// The items of one page, and how many entries the page had. None when it is not a list.
pub fn page(source: Source, body: &str) -> Option<(Vec<Item>, usize)> {
    let list: Vec<Value> = serde_json::from_str(body).ok()?;
    let found = list.iter().filter_map(|value| one(source, value)).collect();
    Some((found, list.len()))
}

/// The pull requests of one page of the list: (number, when it was last updated).
pub fn pulls(body: &str) -> Option<(Vec<(u64, String)>, usize)> {
    let list: Vec<Value> = serde_json::from_str(body).ok()?;
    let found = list
        .iter()
        .filter_map(|value| {
            Some((
                value.get("number")?.as_u64()?,
                value.get("updated_at")?.as_str()?.to_string(),
            ))
        })
        .collect();
    Some((found, list.len()))
}
