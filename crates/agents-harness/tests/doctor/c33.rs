//! C33 The conditions that follow the form of the clone.

use super::support::*;
use crate::common::*;

#[test]
fn c33_conditions_follow_the_form_of_the_clone() {
    // Passing example: the harness repository has the 3 conditions (the setting, and the translation that can be read and
    // rendered for each translated language), all "pass", and none of the two that need a record of the delivered files. Failing
    // example (the pair): a derived clone whose record says the documents were delivered in `en` while the setting says `ja` has the
    // condition of the delivered language "fail" with both languages in the reason, and the entity cell `fail`; with the same
    // language in both it is "pass". A value that is not a language fails the setting condition with the value as the reason.
    let scratch = Scratch::new("doctor-c33-harness");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(CONFIG, "[language]\nrepository = \"ja\"\n")],
    ));
    assert_eq!(cells(&rows, "C33"), [PASS, PASS, PASS], "{}", evidence(&rows, "C33"));
    assert_eq!(
        all_ids(&rows, "C33"),
        [
            "en.translation.readable",
            "en.translation.renders",
            "github.valid",
            "message.valid",
            "organizer_reply.valid",
            "repository.valid",
            "worker_reply.valid"
        ]
    );
    assert!(conditions_of(&rows, "C33").iter().all(|(_, _, result)| result == PASS));

    let derived = |label: &str, delivered: &str| {
        let scratch = Scratch::new(label);
        let record = format!("language = \"{delivered}\"\n");
        doctor(&git_tree(
            &scratch,
            &[
                (CONFIG, "[language]\nrepository = \"ja\"\n"),
                (".agents/harness/harness-pin.toml", record.as_str()),
            ],
        ))
    };
    assert_listed_conditions("C33", &derived("doctor-c33-listed", "ja"), Some(&rows));
    let rows = derived("doctor-c33-differs", "en");
    assert_eq!(cell(&rows, "C33", "installed"), FAIL);
    let (result, reason) = condition(&rows, "C33", "delivered.language").expect("delivered");
    assert_eq!(result, FAIL);
    assert!(reason.contains("en") && reason.contains("ja"), "{reason}");
    let rows = derived("doctor-c33-same", "ja");
    assert_eq!(
        condition(&rows, "C33", "delivered.language").expect("delivered").0,
        PASS
    );
    assert_eq!(cell(&rows, "C33", "installed"), PASS);

    let scratch = Scratch::new("doctor-c33-bad-value");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(CONFIG, "[language]\nrepository = \"fr\"\n")],
    ));
    let (result, reason) = condition(&rows, "C33", "repository.valid").expect("repository");
    assert_eq!(result, FAIL);
    assert!(reason.contains("fr"), "{reason}");
}

#[test]
fn c33_fails_a_message_language_that_is_not_a_language_and_passes_one_that_is() {
    // Failing example: `[language] message = "jp"` (a mistyped language) fails the condition of the messages between agents with the value as the reason; the language of the
    // repository stays valid. Passing example (the pair): `"ja"` passes, and so does a clone that does not write the key (the default English applies).
    let scratch = Scratch::new("doctor-c33-message-bad");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(CONFIG, "[language]\nrepository = \"ja\"\nmessage = \"jp\"\n")],
    ));
    let (result, reason) = condition(&rows, "C33", "message.valid").expect("message");
    assert_eq!(result, FAIL);
    assert!(reason.contains("jp"), "{reason}");
    assert_eq!(condition(&rows, "C33", "repository.valid").expect("repository").0, PASS);
    for (label, text) in [
        (
            "doctor-c33-message-ja",
            "[language]\nrepository = \"ja\"\nmessage = \"ja\"\n",
        ),
        ("doctor-c33-message-unwritten", "[language]\nrepository = \"ja\"\n"),
    ] {
        let scratch = Scratch::new(label);
        let rows = doctor(&harness_tree(&scratch, &[(CONFIG, text)]));
        assert_eq!(
            condition(&rows, "C33", "message.valid").expect("message").0,
            PASS,
            "{label}"
        );
    }
}

#[test]
fn c33_fails_a_reply_language_that_is_not_a_language_and_passes_an_empty_one_and_a_language() {
    // Failing example: `[language] worker_reply = "jp"` (a mistyped language) fails the condition of that key with the value as the reason, and the condition of the other role's key and of the repository
    // stay passing. Passing examples (the pair): `"ja"`, an empty string and a clone that does not write the keys pass (the language of the repository applies).
    let scratch = Scratch::new("doctor-c33-reply-bad");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(
            CONFIG,
            "[language]\nrepository = \"ja\"\nworker_reply = \"jp\"\norganizer_reply = \"ja\"\n",
        )],
    ));
    let (result, reason) = condition(&rows, "C33", "worker_reply.valid").expect("worker reply");
    assert_eq!(result, FAIL);
    assert!(reason.contains("jp"), "{reason}");
    assert_eq!(
        condition(&rows, "C33", "organizer_reply.valid")
            .expect("organizer reply")
            .0,
        PASS
    );
    assert_eq!(condition(&rows, "C33", "repository.valid").expect("repository").0, PASS);
    for (label, text) in [
        (
            "doctor-c33-reply-ja",
            "[language]\nrepository = \"ja\"\nworker_reply = \"ja\"\norganizer_reply = \"en\"\n",
        ),
        (
            "doctor-c33-reply-empty",
            "[language]\nrepository = \"ja\"\nworker_reply = \"\"\norganizer_reply = \"\"\n",
        ),
        ("doctor-c33-reply-unwritten", "[language]\nrepository = \"ja\"\n"),
    ] {
        let scratch = Scratch::new(label);
        let rows = doctor(&harness_tree(&scratch, &[(CONFIG, text)]));
        for id in ["worker_reply.valid", "organizer_reply.valid"] {
            assert_eq!(condition(&rows, "C33", id).expect(id).0, PASS, "{label} {id}");
        }
    }
}

#[test]
fn c33_fails_a_github_language_that_is_not_a_language_and_passes_an_empty_one_and_a_language() {
    // Failing example: `[language] github = "jp"` (a mistyped language) fails `github.valid` with the value as the reason, and the other keys stay passing. Passing examples (the pair): `"en"`, an
    // empty string and a clone that does not write the key pass (the language of the repository applies).
    let scratch = Scratch::new("doctor-c33-github-bad");
    let rows = doctor(&harness_tree(
        &scratch,
        &[(CONFIG, "[language]\nrepository = \"ja\"\ngithub = \"jp\"\n")],
    ));
    let (result, reason) = condition(&rows, "C33", "github.valid").expect("github");
    assert_eq!(result, FAIL);
    assert!(reason.contains("jp"), "{reason}");
    assert_eq!(condition(&rows, "C33", "repository.valid").expect("repository").0, PASS);
    for (label, text) in [
        (
            "doctor-c33-github-en",
            "[language]\nrepository = \"ja\"\ngithub = \"en\"\n",
        ),
        (
            "doctor-c33-github-empty",
            "[language]\nrepository = \"ja\"\ngithub = \"\"\n",
        ),
        ("doctor-c33-github-unwritten", "[language]\nrepository = \"ja\"\n"),
    ] {
        let scratch = Scratch::new(label);
        let rows = doctor(&harness_tree(&scratch, &[(CONFIG, text)]));
        assert_eq!(
            condition(&rows, "C33", "github.valid").expect("github").0,
            PASS,
            "{label}"
        );
    }
}
