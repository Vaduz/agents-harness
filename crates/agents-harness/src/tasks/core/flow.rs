//! The flow a task is worked in (a pull request, or a push to the default branch), the settings that choose it, and the judgement that a pull request cannot be made (→ docs/decisions/tasks.md#worker-の作業の流れは設定で選びpr-の形では-gh-を-organizer-が直接打つ). No disk, no process.
//!
//! A line of the log that has no flow is a task of the push flow: the record of every task made before this setting existed, and of every task made under `flow = "push"`, which writes no flow at all, so that a
//! harness that does not know the key still reads the line.

use crate::config::typed::python_text;
use crate::config::value::Value;
use crate::msg;

/// How the Worker hands the work over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Flow {
    /// The Worker works on the default branch and pushes to it.
    Push,
    /// The Worker works on a branch and opens a pull request that the Organizer reviews and merges. The flow of a repository that writes no `[tasks] flow`.
    #[default]
    Pr,
}

impl Flow {
    pub fn as_str(self) -> &'static str {
        match self {
            Flow::Push => "push",
            Flow::Pr => "pr",
        }
    }

    pub fn parse(text: &str) -> Option<Flow> {
        match text.trim() {
            "push" => Some(Flow::Push),
            "pr" => Some(Flow::Pr),
            _ => None,
        }
    }

    /// The flow of a log line: no word, or a word this version does not know, is the push flow (not the default of the setting: the lines written before the setting existed, and by `flow = "push"`, have no word).
    pub fn of_record(word: Option<&str>) -> Flow {
        word.and_then(Flow::parse).unwrap_or(Flow::Push)
    }
}

/// How a pull request is merged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum MergeMethod {
    #[default]
    Squash,
    Merge,
}

impl MergeMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            MergeMethod::Squash => "squash",
            MergeMethod::Merge => "merge",
        }
    }

    pub fn parse(text: &str) -> Option<MergeMethod> {
        match text.trim() {
            "squash" => Some(MergeMethod::Squash),
            "merge" => Some(MergeMethod::Merge),
            _ => None,
        }
    }

    pub fn of_record(word: Option<&str>) -> MergeMethod {
        word.and_then(MergeMethod::parse).unwrap_or_default()
    }
}

/// The `[tasks]` settings of a clone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Setting {
    pub flow: Flow,
    pub merge_method: MergeMethod,
}

/// The settings from the values of the section `[tasks]` (reduced to the type of the defaults). Err is the reason a written word is not one of the two words of its key.
pub fn setting(values: &[(String, Value)]) -> Result<Setting, String> {
    let flow = python_text(values, "FLOW");
    let method = python_text(values, "MERGE_METHOD");
    let flow = Flow::parse(&flow).ok_or_else(|| {
        msg!(
            "tasks.flow_unknown",
            "設定 [tasks] flow の値 \"{value}\" は読めない。\"push\" か \"pr\" のどちらかを書く",
            value = flow
        )
    })?;
    let merge_method = MergeMethod::parse(&method).ok_or_else(|| {
        msg!(
            "tasks.merge_method_unknown",
            "設定 [tasks] merge_method の値 \"{value}\" は読めない。\"squash\" か \"merge\" のどちらかを書く",
            value = method
        )
    })?;
    Ok(Setting { flow, merge_method })
}

/// The check a Worker runs before a push, from the table `[tasks]` as written (the key absent gives the default). Err is the reason the written value is not a non-empty list of strings whose first item is not blank.
/// The raw table is read, not the values reduced to the type of the defaults: a reduction turns the text `"harness check"` into a list of its letters, which would be accepted.
pub fn push_check(table: &toml::Table) -> Result<Vec<String>, String> {
    let invalid = |why: String| {
        msg!(
            "tasks.push_check_invalid",
            "設定 [tasks] push_check の値を読めない（{why}）。先頭にプログラムを書いた、文字列の並びで書く（例 [\"harness\", \"check\"]）",
            why = why
        )
    };
    let Some(written) = table.get("push_check") else {
        return Ok(crate::config::typed::list_strings(&defaults_value()));
    };
    let toml::Value::Array(items) = written else {
        return Err(invalid(msg!("tasks.push_check_not_list", "並びでない")));
    };
    let mut words = Vec::new();
    for item in items {
        match item {
            toml::Value::String(text) => words.push(text.clone()),
            _ => return Err(invalid(msg!("tasks.push_check_not_text", "文字列でない要素がある"))),
        }
    }
    if words.first().is_none_or(|program| program.trim().is_empty()) {
        return Err(invalid(msg!("tasks.push_check_empty", "空か、先頭が空の文字列")));
    }
    Ok(words)
}

/// The default of `push_check`: the one place the default is written is `crates/agents-harness/src/config/defaults.rs`.
fn defaults_value() -> Value {
    crate::config::defaults::defaults("tasks")
        .into_iter()
        .find(|(key, _)| *key == "PUSH_CHECK")
        .map_or_else(|| Value::List(Vec::new()), |(_, value)| value)
}

/// What decides whether a pull request can be made from this repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ability {
    /// The `origin` URL as written (`git config --get remote.origin.url`), None when the clone has none.
    pub origin: Option<String>,
    /// The hosts that count as GitHub.
    pub hosts: Vec<String>,
    /// Whether `gh` is on the PATH.
    pub gh_on_path: bool,
    /// Whether `gh` read the repository of `origin` (Err is why it did not); None when it was not asked.
    pub gh_reads: Option<Result<(), String>>,
}

/// Why no pull request can be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Obstacle {
    OriginNotGithub(Option<String>),
    NoGh,
    /// `gh` cannot read the repository, and why (no login, no permission, no network).
    Unreadable(String),
}

/// The hosts that count as GitHub: `github.com`, and the host of `[watch] github_api` when it is not the public API host (`api.github.com` is the API of `github.com`).
pub fn github_hosts(api_url: &str) -> Vec<String> {
    let mut hosts = vec!["github.com".to_string()];
    if let Some(host) = crate::worker_clone::host(api_url).filter(|host| host != "api.github.com") {
        hosts.push(host);
    }
    hosts
}

/// The first thing that stops a pull request, or None. The origin is read first (nothing else matters when the repository is not on GitHub), then `gh`, then whether it reads the repository.
pub fn obstacle(ability: &Ability) -> Option<Obstacle> {
    let on_github = ability
        .origin
        .as_deref()
        .and_then(crate::worker_clone::host)
        .is_some_and(|host| ability.hosts.contains(&host));
    if !on_github {
        return Some(Obstacle::OriginNotGithub(ability.origin.clone()));
    }
    if !ability.gh_on_path {
        return Some(Obstacle::NoGh);
    }
    match &ability.gh_reads {
        Some(Err(why)) => Some(Obstacle::Unreadable(why.clone())),
        _ => None,
    }
}

/// Why no pull request can be made.
pub fn obstacle_why(obstacle: &Obstacle) -> String {
    match obstacle {
        Obstacle::OriginNotGithub(Some(url)) => msg!(
            "tasks.pr_origin_not_github",
            "origin（{url}）が GitHub のリポジトリでない",
            url = url
        ),
        Obstacle::OriginNotGithub(None) => msg!("tasks.pr_no_origin", "origin が無い"),
        Obstacle::NoGh => msg!("tasks.pr_no_gh", "gh が PATH に無い"),
        Obstacle::Unreadable(why) => msg!(
            "tasks.pr_gh_cannot_read",
            "gh で origin のリポジトリを読めない（ログインしていないか、権限が無いか、GitHub に届かない。{why}）",
            why = why
        ),
    }
}

/// The sentence that says why no pull request can be made and how to work in the push flow instead.
pub fn obstacle_text(obstacle: &Obstacle) -> String {
    msg!(
        "tasks.pr_cannot",
        "PR の形では動けない: {why}。既定のブランチへ push する形で動かすなら、設定 .config/agent-harness.toml の [tasks] に flow = \"push\" と書く",
        why = obstacle_why(obstacle)
    )
}

#[cfg(test)]
mod tests;
