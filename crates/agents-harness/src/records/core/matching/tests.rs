use super::*;

const MINE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const THEIRS: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

fn owner(id: Option<&str>, origin: Option<&str>, root: &str) -> Owner {
    Owner {
        id: id.map(str::to_string),
        origin: origin.map(str::to_string),
        root: root.into(),
        at: "2026-12-30T00:00:00.000Z".into(),
    }
}

fn source(place: Place, name: &str, owner: Option<Owner>, from: Option<&str>) -> Source {
    Source {
        name: name.into(),
        place,
        owner,
        root: None,
        from: from.map(str::to_string),
    }
}

/// Where the clone that asks stands, where a clone with its id stands, and where another repository stands.
fn live(root: &str) -> Live {
    match root {
        "/new/app" => Live::Clone(Some(MINE.into())),
        "/copy/app" => Live::Clone(Some(MINE.into())),
        "/taken/app" => Live::Clone(Some(THEIRS.into())),
        _ => Live::Nothing,
    }
}

#[test]
fn a_set_of_records_is_certain_only_by_the_id_and_never_taken_from_where_a_clone_stands() {
    let me = Me {
        id: Some(MINE.into()),
        origin: Some("example.com/me/app".into()),
    };
    let ask = |source: &Source, copies: bool| {
        matches(
            source,
            &Asking {
                me: &me,
                key: "app-11111111",
                name: "app",
                root: "/new/app",
                copies,
            },
            &live,
        )
    };
    let old = |owner: Option<Owner>| source(Place::Key, "app-22222222", owner, None);
    let mine_at = |root: &str| Some(owner(Some(MINE), Some("example.com/me/app"), root));
    // Passing: the id, at a path nothing stands at.
    assert_eq!(ask(&old(mine_at("/gone/app")), false), Match::Certain);
    // Failing: the same with a copy of this clone, with another id and the same origin, and with neither.
    assert_eq!(ask(&old(mine_at("/gone/app")), true), Match::Possible(Reason::Copies));
    let theirs = |origin: &str| Some(owner(Some(THEIRS), Some(origin), "/gone/app"));
    assert_eq!(
        ask(&old(theirs("example.com/me/app")), false),
        Match::Possible(Reason::Origin)
    );
    assert_eq!(ask(&old(theirs("example.com/me/other")), false), Match::No);
    // A clone stands where the records were kept (a copy of this one, or another repository): not taken, whatever the id says.
    assert_eq!(ask(&old(mine_at("/copy/app")), false), Match::Stands);
    assert_eq!(ask(&old(mine_at("/taken/app")), false), Match::Stands);
    // What was set aside is not at a path: the owner it had decides.
    let aside = |owner| source(Place::SetAside, "app-22222222-1", owner, Some("app-22222222"));
    assert_eq!(ask(&aside(mine_at("/taken/app")), false), Match::Certain);
}

#[test]
fn records_without_a_claim_match_by_the_name_of_the_directory_only() {
    let me = Me::default();
    let ask = |source: &Source| {
        matches(
            source,
            &Asking {
                me: &me,
                key: "app-11111111",
                name: "app",
                root: "/new/app",
                copies: false,
            },
            &live,
        )
    };
    // Passing: the same directory name under a key, or set aside from another key of the name; a directory that is no key.
    assert_eq!(
        ask(&source(Place::Key, "app-22222222", None, None)),
        Match::Possible(Reason::Name)
    );
    assert_eq!(
        ask(&source(Place::SetAside, "x", None, Some("app-22222222"))),
        Match::Possible(Reason::Name)
    );
    assert_eq!(
        ask(&source(Place::Other, "app.kept", None, None)),
        Match::Possible(Reason::Unnamed)
    );
    // Failing: another name, a longer one that starts the same, and what was set aside from this clone's own key.
    for name in ["web-22222222", "app2-22222222", "my-app-22222222"] {
        assert_eq!(ask(&source(Place::Key, name, None, None)), Match::No, "{name}");
    }
    assert_eq!(
        ask(&source(Place::SetAside, "x", None, Some("app-11111111"))),
        Match::No
    );
    let mut taken = source(Place::Key, "app-22222222", None, None);
    taken.root = Some("/taken/app".into());
    assert_eq!(ask(&taken), Match::Stands);
}

#[test]
fn only_a_name_with_a_hash_of_eight_hex_digits_is_a_key() {
    assert_eq!(name_of_key("app-0123abcd"), Some("app"));
    assert_eq!(name_of_key("my-app-0123abcd"), Some("my-app"));
    for name in [
        "app",
        "app-0123abc",
        "app-0123abcde",
        "app-0123ABCD",
        "-0123abcd",
        "app.kept",
    ] {
        assert_eq!(name_of_key(name), None, "{name}");
    }
}
