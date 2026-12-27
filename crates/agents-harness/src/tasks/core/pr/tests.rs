use super::*;

fn view(number: u64, state: &str, head: &str) -> PrView {
    PrView {
        number,
        state: state.into(),
        head_oid: head.into(),
        base: "main".into(),
        title: "fix: sample（#712）".into(),
        body: "Body.\n\nFix #712\n".into(),
    }
}

fn facts<'a>(
    prs: Option<&'a [PrView]>,
    branch: Option<&'a str>,
    remote_head: Option<&'a str>,
    follows: Follows,
) -> ReportFacts<'a> {
    ReportFacts {
        issue: "712",
        branch,
        default_branch: "main",
        head: "aaaa",
        remote_head,
        follows,
        prs,
    }
}

#[test]
fn a_closing_keyword_names_the_issue_in_a_form_github_closes_by() {
    // Passing examples: the forms GitHub reads, in any case, with a colon, in the middle of a body. Failing examples: another Issue (the digits end there), no keyword, a word that only ends like one, and a keyword with the number apart from it.
    for text in [
        "Fix #712",
        "fixes #712",
        "Closes: #712",
        "resolved  #712",
        "A line.\nFix #712\nMore.",
        "FIXED #712.",
    ] {
        assert!(closes_issue(text, "712"), "{text}");
    }
    for text in [
        "Fix #7123",
        "Fix #71",
        "see #712",
        "prefix #712",
        "Fix the thing #712",
        "",
        "Fix 712",
    ] {
        assert!(!closes_issue(text, "712"), "{text}");
    }
    assert!(
        names_issue("fix: x（#712）", "712") && !names_issue("fix: x（#7120）", "712") && !names_issue("fix: x", "712")
    );
}

#[test]
fn a_report_in_the_pr_flow_is_refused_at_the_first_thing_that_is_wrong() {
    let ok = [view(5, "OPEN", "aaaa")];
    // The branch: detached, and the default branch.
    assert!(
        judge_report(&facts(Some(&ok), None, Some("aaaa"), Follows::Yes))
            .unwrap_err()
            .contains("detached")
    );
    assert!(
        judge_report(&facts(Some(&ok), Some("main"), Some("aaaa"), Follows::Yes))
            .unwrap_err()
            .contains("main")
    );
    // What is pushed: no such branch on the remote, and a different tip.
    for remote in [None, Some("bbbb")] {
        let why = judge_report(&facts(Some(&ok), Some("issue-712"), remote, Follows::Yes)).unwrap_err();
        assert!(why.contains("origin/issue-712"), "{why}");
    }
    // Following the default branch: behind is refused and says to merge, never to rebase and force push.
    let behind = judge_report(&facts(Some(&ok), Some("issue-712"), Some("aaaa"), Follows::No)).unwrap_err();
    assert!(behind.contains("merge") && behind.contains("origin/main"), "{behind}");
}

#[test]
fn the_pull_request_is_checked_after_the_branch() {
    let on = |prs: &[PrView]| judge_report(&facts(Some(prs), Some("issue-712"), Some("aaaa"), Follows::Yes));
    // Passing example: one open pull request on the head, to the default branch, with a title and a body that name the Issue.
    assert_eq!(
        on(&[view(5, "OPEN", "aaaa")]),
        Ok(Judged {
            branch: "issue-712".into(),
            pr: Some(5),
            pr_unverified: false,
            fresh_unverified: false
        })
    );
    // A pull request that is not open does not count, and a closed one next to the open one is left alone.
    assert!(on(&[view(4, "CLOSED", "aaaa"), view(5, "OPEN", "aaaa")]).is_ok());
    assert!(on(&[]).unwrap_err().contains("gh pr create"));
    assert!(on(&[view(4, "MERGED", "aaaa")]).unwrap_err().contains("OPEN"));
    assert!(
        on(&[view(4, "OPEN", "aaaa"), view(5, "OPEN", "aaaa")])
            .unwrap_err()
            .contains("#4")
    );
    let mut other_base = view(5, "OPEN", "aaaa");
    other_base.base = "develop".into();
    assert!(on(&[other_base]).unwrap_err().contains("develop"));
    assert!(on(&[view(5, "OPEN", "cccc")]).unwrap_err().contains("head"));
    // The title shows the form that is asked for.
    for bad in ["", "  ", "fix: sample", "fix: sample（#7）"] {
        let mut pr = view(5, "OPEN", "aaaa");
        pr.title = bad.into();
        let why = on(&[pr]).unwrap_err();
        assert!(why.contains("（#712）"), "{why}");
    }
    let mut no_keyword = view(5, "OPEN", "aaaa");
    no_keyword.body = "Mentions #712 only.".into();
    assert!(on(&[no_keyword]).unwrap_err().contains("Fix #712"));
}

#[test]
fn where_github_cannot_be_asked_the_report_goes_through_marked_unverified() {
    // Codex's sandbox: the branch and what is pushed are still judged; the pull request and the freshness are marked so that the Organizer looks.
    let judged = judge_report(&facts(None, Some("issue-712"), Some("aaaa"), Follows::YesButStale)).unwrap();
    assert_eq!(
        judged,
        Judged {
            branch: "issue-712".into(),
            pr: None,
            pr_unverified: true,
            fresh_unverified: true
        }
    );
    assert!(judge_report(&facts(None, Some("issue-712"), Some("bbbb"), Follows::YesButStale)).is_err());
    assert!(judge_report(&facts(None, Some("issue-712"), Some("aaaa"), Follows::No)).is_err());
}

#[test]
fn an_acceptance_needs_the_pull_request_merged_with_the_reported_head() {
    // Passing example: merged, and the merged head starts with the reported 12 digits. Failing examples: open, closed without a merge, merged at another head, and an empty report.
    let merged = view(5, "MERGED", "0123456789abcdef");
    assert_eq!(refuse_accept(&merged, "0123456789ab", "781", None), None);
    assert_eq!(refuse_accept(&merged, "0123456789abcdef", "781", None), None);
    assert!(
        refuse_accept(&view(5, "OPEN", "0123456789abcdef"), "0123456789ab", "781", None)
            .unwrap()
            .contains("merge")
    );
    assert!(refuse_accept(&view(5, "CLOSED", "0123456789abcdef"), "0123456789ab", "781", None).is_some());
    assert!(
        refuse_accept(&merged, "ffffffffffff", "781", None)
            .unwrap()
            .contains("ffffffffffff")
    );
    assert!(refuse_accept(&merged, "", "781", None).is_some());
}

#[test]
fn a_head_that_moved_after_the_report_is_accepted_only_as_the_one_the_organizer_names() {
    // The case of Issue 781: reported at c67dcadb206b, the branch moved, and b74c986df709 was merged.
    // Passing: the named head is a prefix of the merged head (12 digits or the whole id), and so is the command the refusal prints.
    // Failing: no name, another head, an open pull request, and an empty report, with or without a name.
    let merged = view(813, "MERGED", "b74c986df709aaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let reported = "c67dcadb206b";
    let refusal = refuse_accept(&merged, reported, "781", None).unwrap();
    assert!(
        refusal.contains("harness tasks accept 781 --head b74c986df709"),
        "{refusal}"
    );
    assert!(refuse_accept(&merged, reported, "781", Some("b74c986df709")).is_none());
    assert!(
        refuse_accept(
            &merged,
            reported,
            "781",
            Some("b74c986df709aaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        )
        .is_none()
    );
    let other = refuse_accept(&merged, reported, "781", Some("0123456789ab")).unwrap();
    assert!(
        other.contains("0123456789ab") && other.contains("b74c986df709"),
        "{other}"
    );
    assert!(
        refuse_accept(
            &view(813, "OPEN", "b74c986df709aaaa"),
            reported,
            "781",
            Some("b74c986df709")
        )
        .is_some()
    );
    assert!(refuse_accept(&merged, "", "781", Some("b74c986df709")).is_some());
    // A name given where the head did not move is held to the same compare.
    let same = view(5, "MERGED", "0123456789abcdef");
    assert!(refuse_accept(&same, "0123456789ab", "781", Some("0123456789ab")).is_none());
    assert!(refuse_accept(&same, "0123456789ab", "781", Some("ffffffffffff")).is_some());
}
