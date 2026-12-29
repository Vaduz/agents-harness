//! C03: the frontmatter of skills.

use crate::agents::doctor::common::cases::Cases;
use crate::agents::doctor::common::{is_harness, root};
use crate::agents::doctor::conditions::conds::{Conds, Outcome};
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, fixed_pass};
use crate::agents::doctor::row::Row;
use crate::agents::doctor::words::notes;
use crate::pyjson::value::Json as J;
use crate::{here, msg, msg_in};

/// The decision table of C03 (a crate unit test of the frontmatter checker. Run by the rust-test stage).
const C03_CASES: Cases = Cases {
    file: crate::skill::frontmatter::SOURCE,
};

static SKILLS_EXIST: Decl = Decl {
    id: "skills.exist",
    cell: CellOf::One("installed"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c03.cond.skills",
            ".agents/skills/ に SKILL.md が 1 つ以上ある"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static FRONTMATTER_OK: Decl = Decl {
    id: "frontmatter.ok",
    cell: CellOf::One("invocation"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c03.cond.frontmatter",
            "同梱の frontmatter のチェッカーが、すべての SKILL.md で問題を見つけない（終了コード 0）"
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

/// The declarations of C03, in the order they are shown.
///
/// The configured cell has nothing to check and is always `pass`.
static CONFIGURED: Decl = fixed_pass("configured.fixed", "configured", &[]);

pub static DECLS: &[&Decl] = &[&CONFIGURED, &SKILLS_EXIST, &FRONTMATTER_OK];

/// C03: whether the frontmatter of skills has a form the hosts can read. The checker is `skill::frontmatter` (held by
/// the executable). The decision table is not launched (the rust-test stage of `check --harness`
/// runs it).
pub fn check_c03() -> Vec<Row> {
    let origin = here!("check_c03");
    let root = root();
    let skills = crate::skill::frontmatter::skill_files(root, &[]);
    let listed: Vec<String> = skills
        .iter()
        .map(|path| path.strip_prefix(root).unwrap_or(path).to_string_lossy().into_owned())
        .collect();
    let (exit, stdout) = crate::skill::frontmatter::run(root, &[]);
    let mut evidence = J::obj();
    evidence
        .set("checker", crate::skill::frontmatter::SOURCE)
        .set("skills", listed)
        .set("exit", i64::from(exit))
        .set("stdout", stdout.trim());
    crate::agents::doctor::common::cases::cases_evidence(&mut evidence, &C03_CASES);
    if !is_harness() {
        // A clone in the package form does not run the decision table, so this is empty (the column that showed the
        // first row of the decision table in the harness repository).
        evidence.set("casesStdout", Vec::<String>::new());
    }
    let ok = exit == 0;
    let mut problems = Vec::new();
    if skills.is_empty() {
        problems.push(msg!(
            "doctor.c03.no_skills",
            ".agents/skills/ に SKILL.md が 1 つも無い。ハーネスを入れたリポジトリでは harness sync を実行する。ハーネスのリポジトリでは .agents/skills の symlink を確認する"
        ));
    }
    if !ok {
        problems.push(msg!(
            "doctor.c03.fix",
            "SKILL.md の frontmatter の問題を直す（`harness doctor -v` の C03 が 1 件目を表示し、`harness doctor --json` の C03 の evidence.stdout にすべて出る）"
        ));
    }
    let mut conds = Conds::new(DECLS);
    conds.check(&CONFIGURED, "", true);
    conds.check(&SKILLS_EXIST, "", !skills.is_empty());
    // The first line the checker printed names what is wrong; a checker that passes prints none.
    let first = if ok {
        ""
    } else {
        stdout.trim().lines().next().unwrap_or("")
    };
    conds.put(
        &FRONTMATTER_OK,
        "",
        if ok { Outcome::Pass } else { Outcome::Fail },
        first,
    );
    vec![
        Row::new("C03", origin)
            .judged(conds)
            .evidence(evidence)
            .remediation(notes(&problems)),
    ]
}
