use std::path::PathBuf;

use super::super::common::{Decision, Facts, Guard};
use super::*;

/// The list of these tests. Every name is made up.
const LIST: &str = "moss-lantern\nsomeone@quill-harbor.example\n";

/// The files of the working directory `/work`. Every command of the tables sees these, whatever it would do to them.
const FILES: &[(&str, &str)] = &[
    ("/work/clean.md", "nothing to hide\n"),
    ("/work/named.md", "first\nsee moss_lantern\n"),
    ("/work/out/clean.md", "fine\n"),
    ("/work/out/named.md", "Moss Lantern\n"),
    ("/work/escaped.json", "{\"body\": \"a\\nmoss\\u002dlantern\"}"),
    ("/work/clean.json", "{\"body\": \"a\\nfine\"}"),
    ("/home/u/named.md", "moss-lantern\n"),
];

/// The reason the command is stopped with, or None.
fn decide(command: &str, names: Result<List, String>) -> Option<String> {
    let plan = plan(command, "/work", Some("/home/u".to_string()))?;
    let files = plan
        .files()
        .into_iter()
        .map(|file| {
            let content = FILES.iter().find(|(path, _)| PathBuf::from(path) == file.path);
            (file, content.map(|(_, text)| text.to_string()))
        })
        .collect();
    let mut guard = Guard::for_test(&[]);
    let mut facts = Facts::default();
    facts.set_published(Published { names, files });
    guard.facts = facts;
    match check(&guard, command, &plan) {
        Ok(()) => None,
        Err(Decision::Deny(reason) | Decision::Ask(reason)) => Some(reason),
    }
}

fn listed() -> Result<List, String> {
    Ok(List::Names(private_names::names(LIST).unwrap()))
}

fn reason(command: &str) -> Option<String> {
    decide(command, listed())
}

/// Commands that would send a listed name, in the forms agents type.
const NAMED: &[&str] = &[
    // `sed -i` leaves the rest of the file, and takes what the line or a file spells out.
    "sed -i s/a/b/ named.md && gh issue comment 1 -F named.md",
    "sed -i \"s/a/$(cat named.md)/\" clean.md && gh issue comment 1 -F clean.md",
    "sed -i -f named.md clean.md && gh issue comment 1 -F clean.md",
    "A=moss; sed -i \"s/x/$A-lantern/\" clean.md && gh issue comment 1 -F clean.md",
    "gh discussion create -t t -b moss-lantern",
    "gh discussion comment 1 -F named.md",
    "gh discussion edit 1 --body 'moss lantern'",
    "gh project copy 1 --title moss-lantern",
    "gh project field-create 1 --name moss-lantern --data-type TEXT",
    "gh issue develop 1 --name moss-lantern",
    "gh issue create --title t --body 'about moss-lantern'",
    "gh issue new -t 'Moss Lantern' -b x",
    "gh issue create --title=t --body=moss-lantern",
    "gh -R o/r issue comment 1 -b moss-lantern",
    "gh issue comment 1 --body-file named.md",
    "gh issue comment 1 -Fnamed.md",
    "gh issue edit 1 --body-file ./named.md",
    "gh issue close 1 -c 'done, see moss-lantern'",
    "gh pr create --base main --head h --title moss-lantern --body x",
    "gh pr create --base main --head h --title t -F named.md",
    "gh pr review 1 --approve -b 'as in moss-lantern'",
    "gh pr comment 1 -b 'write to someone@quill-harbor.example'",
    "gh pr merge 1 --squash --subject s --body 'moss-lantern'",
    "gh pr merge 1 -sd -t 'moss-lantern'",
    "gh pr close 1 --comment moss-lantern",
    "gh release create v1 --notes-file named.md",
    "gh release edit v1 -n 'moss-lantern'",
    "gh label create x --description moss-lantern",
    "gh gist create named.md",
    "gh repo edit --description 'moss lantern'",
    "gh api repos/o/r/issues -f title=moss-lantern",
    "gh api -X PATCH repos/o/r/issues/1 -F body=@named.md",
    "gh api repos/o/r/issues --input escaped.json",
    "gh api graphql -f query='mutation { add(body: \"moss-lantern\") { id } }'",
    // Forms around the command.
    "mise exec -- gh issue comment 1 -b moss-lantern",
    "GH_PAGER= timeout 30 gh issue comment 1 -b moss-lantern",
    "url=$(gh issue create -t moss-lantern -b x)",
    "if gh issue comment 1 -b moss-lantern; then echo ok; fi",
    "for n in 1 2; do gh issue comment $n -b moss-lantern; done",
    "(cd out && gh issue comment 1 -F named.md)",
    "cd out; gh issue comment 1 -F named.md",
    "O=out; gh issue comment 1 -F $O/named.md",
    "R=/work\nO=\"$R/out\"\ngh issue comment 1 --body-file \"${O}/named.md\"",
    "gh issue comment 1 -F ~/named.md",
    "gh issue comment 1 -F $HOME/named.md",
    "gh issue comment 1 -F - < named.md",
    "gh issue comment 1 -b \"$(cat named.md)\"",
    "gh issue comment 1 -b \"$(< named.md)\"",
    "cat named.md | gh issue comment 1 -F -",
    "echo moss-lantern | gh issue comment 1 -F -",
    "gh issue comment 1 -F - <<< 'moss-lantern'",
    "gh issue comment 1 -F - <<'EOF'\nmoss-lantern\nEOF",
    "cat > new.md <<'EOF'\nmoss-lantern\nEOF\ngh issue comment 1 -F new.md",
    "cat <<'EOF' | tee new.md >/dev/null && gh issue comment 1 -F new.md\nmoss-lantern\nEOF",
    "echo moss-lantern > new.md; gh issue comment 1 -F new.md",
    "cp /dev/null new.md; cat named.md >> new.md; gh issue comment 1 -F new.md",
    "gh issue comment 1 --body \"$(cat <<'EOF'\nit's a \"half quoted moss-lantern\nEOF\n)\"",
    "gh issue comment 1 -b \"$(cat <<EOF\nmoss-lantern\nEOF\n)\"",
    // Only the filled in or joined text holds the name.
    "A=moss; gh issue comment 1 -b \"${A}-lantern\"",
    "gh issue comment 1 -b 'moss-''lantern'",
    "B=lantern\ncat > new.md <<EOF\nmoss-$B\nEOF\ngh issue comment 1 -F new.md",
    "gh issue comment 1 -b $'a\\nmoss-lantern'",
    "printf 'a\\nmoss-lantern' > new.md && gh issue comment 1 -F new.md",
];

/// Commands whose text cannot be read before they run, with a word of the reason.
const UNREADABLE: &[(&str, &str)] = &[
    (
        "sed -i --expression=\"s/a/$NOTE/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed -i -e\"s/a/$NOTE/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed --in-place -ne\"s/a/$NOTE/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed -i '' \"s/a/$NOTE/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed -i --file=\"$NOTE\" clean.md && gh issue comment 1 -F clean.md",
        "パスを決められない",
    ),
    (
        "sed -i -f\"$NOTE\" clean.md && gh issue comment 1 -F clean.md",
        "パスを決められない",
    ),
    // A command of the line changes the file after the guard has read it.
    (
        "cp named.md clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "mv named.md clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "install -m644 named.md clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "cp ../work/out/clean.md . && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "cp -t . out/clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "python3 gen.py --out clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "perl -pi -e s/a/b/ clean.md; gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "git checkout -- clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "git show HEAD:x --output=clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "sort -o clean.md named.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "dd if=named.md of=clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "bash -c 'cat x >clean.md' && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "sed -i \"s/a/$NOTE/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed -i -e \"s/a/$(git log -1)/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "sed -i \"s/a/$(git rev-parse --abbrev-ref HEAD)/\" clean.md && gh issue comment 1 -F clean.md",
        "コマンドの出力か",
    ),
    (
        "gh issue comment 1 -b \"$(git rev-parse --show-toplevel)\"",
        "コマンドの出力か",
    ),
    ("gh issue comment 1 -b \"$(git log -1)\"", "コマンドの出力か"),
    ("gh issue comment 1 -b \"$NOTE\"", "コマンドの出力か"),
    ("gh issue comment 1 -b \"`hostname`\"", "コマンドの出力か"),
    (
        "NOTE=$(git log -1); gh issue comment 1 -b \"$NOTE\"",
        "コマンドの出力か",
    ),
    (
        "for f in a b; do gh issue comment 1 -F $f.md; done",
        "パスを決められない",
    ),
    (
        "cd \"$(mktemp -d)\" && gh issue comment 1 -F clean.md",
        "パスを決められない",
    ),
    ("gh issue comment 1 -F $TMPDIR/clean.md", "パスを決められない"),
    (
        "python3 gen.py > clean.md && gh issue comment 1 -F clean.md",
        "別のコマンドや script が書く",
    ),
    (
        "{ echo a; } > new.md; gh issue comment 1 -F new.md",
        "別のコマンドや script が書く",
    ),
    (
        "cat > new.md <<EOF\n$(whoami)\nEOF\ngh issue comment 1 -F new.md",
        "コマンドの出力か",
    ),
    ("gh issue comment 1 -F -", "標準入力"),
    ("./make-body | gh issue comment 1 -F -", "標準入力"),
    ("gh issue create --editor", "エディタ"),
    ("gh pr create --recover state.json", "エディタ"),
    ("gh issue comment 1 -F missing.md", "/work/missing.md を読めない"),
    ("gh release create v1 -F missing.md", "を読めない"),
    ("gh api repos/o/r/issues --input -", "標準入力"),
    (
        "gh api repos/o/r/issues -f body=\"$(gh issue view 1)\"",
        "コマンドの出力か",
    ),
    ("gh pr merge 1 -s -A \"$(git config user.email)\"", "コマンドの出力か"),
];

/// Writes with nothing to stop.
const CLEAN: &[&str] = &[
    // Commands that only read the file, or write another one.
    "cat clean.md && grep -c x clean.md && wc -l clean.md && gh issue comment 1 -F clean.md",
    "[ -s clean.md ] && git add clean.md && git diff --stat clean.md && gh issue comment 1 -F clean.md",
    "cp clean.md backup.md && python3 other.py data.txt && gh issue comment 1 -F clean.md",
    "python3 gen.py --out x.md && cp named.md clean.md && cat > clean.md <<'EOF'\nfine\nEOF\ngh issue comment 1 -F clean.md",
    "sed -i 's/a/b/' clean.md && gh issue comment 1 -F clean.md",
    "N=5; sed -i \"s/^/Issue $N $(date +%F) $(git rev-parse --short HEAD) /\" clean.md && gh issue comment 1 -F clean.md",
    "sed -n 1p clean.md && gh issue comment 1 -F clean.md",
    "harness message send --to organizer --body-file clean.md && gh issue comment 1 -F clean.md",
    "src/agents_harness/bin/bootstrap tasks report 1 --body-file=clean.md && gh issue comment 1 -F clean.md",
    "gh issue comment 1 -b \"at $(git -C /x rev-parse HEAD) in $(pwd)\"",
    "gh issue create --title t --body 'nothing to hide'",
    "gh issue comment 1 -F clean.md",
    "gh issue comment 1 --body-file /work/clean.md",
    "cat > new.md <<'EOF'\nfine $X $(id)\nEOF\ngh issue comment 1 -F new.md",
    "cat > new.md <<EOF && gh issue comment 1 -F new.md\nfine\nEOF",
    "gh issue comment 1 --body \"$(cat <<'EOF'\nit's `fine` and $(not run)\nEOF\n)\"",
    "gh pr create -t t --body \"$(cat <<'EOF'\nfine\nEOF\n)\"",
    "O=out; gh issue comment 1 -F $O/clean.md",
    "D=$(mktemp -d); echo fine > $D/b.md; gh issue comment 1 -F $D/b.md",
    "gh issue comment 1 -b \"done at $(date +%F)\"",
    "gh issue comment 1 -b \"rc=$? n=$((1 + 2))\"",
    "gh pr create --fill",
    "gh pr create --web",
    "gh release create v1 --generate-notes",
    "gh release create v1 --notes-from-tag",
    "gh pr merge 1 --squash --author-email 1+x@users.noreply.github.com",
    "gh pr review 1 --approve",
    "gh issue close 1",
    "for n in 1 2; do gh issue close $n; done",
    "gh api repos/o/r/issues/1/comments --input clean.json",
    "gh api -X PATCH repos/o/r/issues/1 -f state=closed",
    "git push origin issue-1",
    "git push -n origin issue-1",
];

/// Commands that write nothing to GitHub: they are not compared, whatever they hold.
const NOT_WRITES: &[&str] = &[
    "gh issue develop 1 --list -R moss-lantern/x",
    "gh issue view 1 -R moss-lantern/x --comments",
    "gh pr list --search moss-lantern",
    "gh pr diff 1 | grep moss-lantern",
    "gh issue create --help",
    "gh api repos/moss-lantern/x/issues",
    "gh api -X GET search/issues -f q=moss-lantern",
    "gh api graphql -f query='query { repository(name: \"moss-lantern\") { id } }'",
    "echo 'gh issue create -b moss-lantern'",
    "cat > doc.md <<'EOF'\ngh issue create -b moss-lantern\nEOF",
    "grep -rn moss-lantern . # gh issue create",
    "git commit -m 'about moss-lantern' -- a",
];

#[test]
fn a_listed_name_stops_the_write_and_is_not_shown() {
    for command in NAMED {
        let reason = reason(command).unwrap_or_else(|| panic!("passed: {command}"));
        assert!(reason.contains("一覧の"), "{command}: {reason}");
        for name in ["moss", "Moss", "quill"] {
            assert!(!reason.contains(name), "{command}: {reason}");
        }
    }
}

#[test]
fn a_text_that_cannot_be_read_stops_the_write_with_the_reason() {
    for (command, word) in UNREADABLE {
        let reason = reason(command).unwrap_or_else(|| panic!("passed: {command}"));
        assert!(reason.contains(word), "{command}: {reason}");
    }
}

#[test]
fn clean_writes_and_reading_commands_pass() {
    for command in CLEAN.iter().chain(NOT_WRITES) {
        assert_eq!(reason(command), None, "{command}");
    }
}

#[test]
fn a_machine_without_a_list_stops_nothing() {
    let all = NAMED
        .iter()
        .chain(UNREADABLE.iter().map(|(command, _)| command))
        .chain(&["git push --no-verify"]);
    for command in all {
        let nothing = Ok(List::Nothing(PathBuf::from("list")));
        assert_eq!(decide(command, nothing), None, "{command}");
    }
}

#[test]
fn a_list_that_cannot_be_used_stops_the_write() {
    let broken = Err("unreadable list".to_string());
    assert_eq!(
        decide("gh issue comment 1 -b x", broken).as_deref(),
        Some("unreadable list")
    );
}

#[test]
fn a_push_that_skips_the_hook_and_an_address_that_is_not_noreply_are_stopped() {
    for command in [
        "git push --no-verify origin b",
        "git -C x push origin b --no-verify",
        "git push --no-veri",
    ] {
        assert!(
            reason(command).is_some_and(|reason| reason.contains("--no-verify")),
            "{command}"
        );
    }
    for command in [
        "gh pr merge 1 --squash --author-email someone@else.example",
        "gh pr merge 1 -s -Asomeone@else.example",
    ] {
        assert!(
            reason(command).is_some_and(|reason| reason.contains("noreply")),
            "{command}"
        );
    }
}

/// The places are lines of the command and of the file, with the line of the list.
#[test]
fn the_reason_says_where() {
    let reason = reason("echo\ngh issue comment 1 -b moss-lantern -F named.md").unwrap();
    assert!(reason.contains("コマンドの 2 行目（一覧の 1 行目）"), "{reason}");
    assert!(reason.contains("/work/named.md の 2 行目（一覧の 1 行目）"), "{reason}");
}

/// A script on the line that writes the body file, and the same kind of script that only reads it.
const SCRIPTS: &[(&str, &str)] = &[
    (
        "python3 - <<'EOF'\nopen('clean.md', 'w').write(open('x').read())\nEOF",
        "python3 - <<'EOF'\nprint(len(open('clean.md').read()))\nEOF",
    ),
    (
        "mise exec -- python3 - <<'EOF'\nfrom pathlib import Path\nPath('clean.md').write_text('x')\nEOF",
        "python3 - <<'EOF'\nimport sys\nsys.stdout.write(str(open('clean.md', 'r', encoding='utf-8').read().count('a')))\nEOF",
    ),
    (
        "python3 -c \"import sys; open(sys.argv[1], 'a').write('x')\" clean.md",
        "python3 -c \"import sys; print(len(open(sys.argv[1], 'rb').read()))\" clean.md",
    ),
    (
        "node -e \"require('fs').writeFileSync('clean.md', 'x')\"",
        "node -e \"console.log(require('fs').readFileSync('clean.md').length)\"",
    ),
    ("bash -c 'cat x >clean.md'", "bash -c 'wc -c clean.md 2>/dev/null'"),
    ("bash -c 'sed -i s/a/b/ clean.md'", "bash -c 'sed -n 1p clean.md 2>&1'"),
    ("bash -c 'cp x clean.md'", "bash -c 'git add clean.md >/dev/null'"),
    ("perl -pi -e s/a/b/ clean.md", "perl -ne 'print length' clean.md"),
    (
        "python3 - clean.md <<'EOF'\nimport shutil\nshutil.copy('x', 'clean.md')\nEOF",
        "python3 - clean.md <<'EOF'\nprint(1)\nEOF",
    ),
];

#[test]
fn a_script_of_the_line_stops_the_write_only_when_it_writes() {
    let then = "\ngh issue comment 1 -F clean.md";
    for (writing, reading) in SCRIPTS {
        let stopped = reason(&format!("{writing}{then}")).unwrap_or_default();
        assert!(stopped.contains("別のコマンドや script が書く"), "{writing}: {stopped}");
        assert_eq!(reason(&format!("{reading}{then}")), None, "{reading}");
    }
}
