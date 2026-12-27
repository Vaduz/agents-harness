use super::*;
use crate::config::defaults;

fn values(flow: &str, method: &str) -> Vec<(String, Value)> {
    let mut all = defaults::defaults("tasks")
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect::<Vec<_>>();
    for (key, value) in &mut all {
        match key.as_str() {
            "FLOW" => *value = Value::str(flow),
            "MERGE_METHOD" => *value = Value::str(method),
            _ => {}
        }
    }
    all
}

#[test]
fn the_defaults_are_the_pr_flow_and_a_squash() {
    // A repository that writes no `[tasks]` works in the PR flow; the push flow is written (`flow = "push"`), and a log line without a flow is still the push flow (the next test).
    let default = setting(
        &defaults::defaults("tasks")
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        default,
        Ok(Setting {
            flow: Flow::Pr,
            merge_method: MergeMethod::Squash
        })
    );
    // The pair: the push flow, written, reads as the push flow.
    assert_eq!(
        setting(&values("push", "squash")),
        Ok(Setting {
            flow: Flow::Push,
            merge_method: MergeMethod::Squash
        })
    );
}

#[test]
fn a_word_that_is_not_one_of_the_two_is_refused_with_the_key_in_the_reason() {
    // Passing examples: the two words of each key. Failing examples: another word, an empty word, and a word in another case.
    assert_eq!(
        setting(&values("pr", "merge")),
        Ok(Setting {
            flow: Flow::Pr,
            merge_method: MergeMethod::Merge
        })
    );
    let flow = setting(&values("pull", "squash")).unwrap_err();
    assert!(flow.contains("[tasks] flow") && flow.contains("pull"), "{flow}");
    let method = setting(&values("push", "rebase")).unwrap_err();
    assert!(method.contains("merge_method") && method.contains("rebase"), "{method}");
    assert!(setting(&values("", "squash")).is_err());
    assert!(setting(&values("PR", "squash")).is_err());
}

#[test]
fn a_line_without_a_flow_is_the_push_flow() {
    // Failing example: none (every reading has an answer). Passing examples: no word, a word of this version, and a word a later version may write.
    assert_eq!(Flow::of_record(None), Flow::Push);
    assert_eq!(Flow::of_record(Some("pr")), Flow::Pr);
    assert_eq!(Flow::of_record(Some("push")), Flow::Push);
    assert_eq!(Flow::of_record(Some("stacked")), Flow::Push);
    assert_eq!(MergeMethod::of_record(None), MergeMethod::Squash);
    assert_eq!(MergeMethod::of_record(Some("merge")), MergeMethod::Merge);
}

fn ability(origin: Option<&str>, gh: bool, reads: Option<Result<(), &str>>) -> Ability {
    Ability {
        origin: origin.map(str::to_string),
        hosts: github_hosts("https://api.github.com"),
        gh_on_path: gh,
        gh_reads: reads.map(|read| read.map_err(str::to_string)),
    }
}

#[test]
fn a_pull_request_is_blocked_by_the_first_thing_that_is_missing() {
    // Failing examples: an origin that is not GitHub (a local path, another host, none), then `gh` missing, then `gh` that cannot read the repository; the origin is looked at first. Passing examples: an HTTPS and an SSH origin
    // of github.com with `gh` there (asked whether it reads the repository, or not asked), and the host of a GitHub Enterprise API.
    let local = obstacle(&ability(Some("/srv/git/app.git"), true, Some(Ok(()))));
    assert_eq!(local, Some(Obstacle::OriginNotGithub(Some("/srv/git/app.git".into()))));
    assert!(matches!(
        obstacle(&ability(Some("https://gitlab.com/me/app.git"), true, None)),
        Some(Obstacle::OriginNotGithub(_))
    ));
    assert_eq!(
        obstacle(&ability(None, true, None)),
        Some(Obstacle::OriginNotGithub(None))
    );
    assert_eq!(
        obstacle(&ability(Some("git@github.com:me/app.git"), false, None)),
        Some(Obstacle::NoGh)
    );
    assert_eq!(
        obstacle(&ability(Some("https://github.com/me/app"), true, Some(Err("HTTP 401")))),
        Some(Obstacle::Unreadable("HTTP 401".into()))
    );
    assert_eq!(
        obstacle(&ability(Some("https://github.com/me/app"), true, Some(Ok(())))),
        None
    );
    assert_eq!(obstacle(&ability(Some("git@github.com:me/app.git"), true, None)), None);
    let mut enterprise = ability(Some("git@ghe.example.com:me/app.git"), true, None);
    assert!(obstacle(&enterprise).is_some());
    enterprise.hosts = github_hosts("https://ghe.example.com/api/v3");
    assert_eq!(obstacle(&enterprise), None);
}

#[test]
fn the_text_says_why_and_how_to_work_in_the_push_flow() {
    for blocked in [
        Obstacle::OriginNotGithub(Some("/srv/x.git".into())),
        Obstacle::OriginNotGithub(None),
        Obstacle::NoGh,
        Obstacle::Unreadable("HTTP 401".into()),
    ] {
        let text = obstacle_text(&blocked);
        assert!(text.contains("[tasks]") && text.contains("flow = \"push\""), "{text}");
    }
    assert!(obstacle_text(&Obstacle::OriginNotGithub(Some("/srv/x.git".into()))).contains("/srv/x.git"));
}

fn table(text: &str) -> toml::Table {
    text.parse().unwrap()
}

#[test]
fn the_check_before_a_push_is_the_default_unless_a_list_is_written() {
    // Passing examples: no key reads as `harness check`; a written list is read as it is, with an item that holds a space kept whole. Failing examples: a default that differs, or a written list that is ignored.
    assert_eq!(
        push_check(&table("")),
        Ok(vec!["harness".to_string(), "check".to_string()])
    );
    assert_eq!(
        push_check(&table("push_check = [\"make\", \"check all\"]")),
        Ok(vec!["make".to_string(), "check all".to_string()])
    );
}

#[test]
fn a_check_that_is_not_a_list_with_a_program_first_is_refused_with_the_key_in_the_reason() {
    // Failing examples: text (a reduction to the defaults' type would accept it as a list of letters), an empty list, a blank first item, an item that is not text. The pair is the one-item list above.
    for written in [
        "push_check = \"harness check\"",
        "push_check = []",
        "push_check = [\" \", \"check\"]",
        "push_check = [\"harness\", 1]",
    ] {
        let why = push_check(&table(written)).unwrap_err();
        assert!(why.contains("[tasks] push_check"), "{written}: {why}");
    }
    assert_eq!(
        push_check(&table("push_check = [\"just\"]")),
        Ok(vec!["just".to_string()])
    );
}
