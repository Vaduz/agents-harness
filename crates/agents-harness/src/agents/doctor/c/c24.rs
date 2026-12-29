//! C24: the temporary area is excluded from checks.

use crate::agents::doctor::common::cell::timed_out_cell;
use crate::agents::doctor::common::draft::Draft;
use crate::agents::doctor::common::root;
use crate::agents::doctor::common::seed::{absent_template_files, seed_fetch_hint, seed_placer};
use crate::agents::doctor::common::spawn::run;
use crate::agents::doctor::conditions::conds::Outcome;
use crate::agents::doctor::conditions::decl::{CellOf, Decl, Per, Reach, same_as_configured};
use crate::agents::doctor::conditions::reused_decls::{PROCESS_TIMED_OUT, SEED_ABSENT, SEED_PLACED};
use crate::agents::doctor::row::Row;
use crate::agents::doctor::words::list;
use crate::{here, msg, msg_in};

/// The templates of the Node tools whose text must mention `tmp`: the name shown, and the path.
const TEMPLATES: [(&str, &str); 4] = [
    ("prettierignore", ".config/prettierignore"),
    ("tsconfig", "tsconfig.json"),
    ("bunfig", "bunfig.toml"),
    ("eslint", ".config/eslint.config.mjs"),
];

fn path_of(name: &str) -> &'static str {
    TEMPLATES
        .iter()
        .find(|(shown, _)| *shown == name)
        .map_or("", |(_, rel)| rel)
}

static IGNORED: Decl = Decl {
    id: "tmp.ignored",
    cell: CellOf::One("configured"),
    per: Per::One,
    text: |lang, _| {
        msg_in!(
            lang,
            "doctor.c24.cond.ignored",
            "git が tmp/ の中のファイルを無視する（git check-ignore tmp/probe.ts が終了コード 0 で終わる）"
        )
    },
    exceptions: &[SEED_ABSENT, PROCESS_TIMED_OUT],
    reach: Reach::Always,
};

static EXCLUDES_TMP: Decl = Decl {
    id: "excludes_tmp",
    cell: CellOf::One("installed"),
    per: Per::Fixed(&["prettierignore", "tsconfig", "bunfig", "eslint"]),
    text: |lang, name| {
        msg_in!(
            lang,
            "doctor.c24.cond.excludes_tmp",
            "{path} に tmp と書かれている（Node のツールをディレクトリごと削除した clone では確認しない）",
            path = path_of(name)
        )
    },
    exceptions: &[],
    reach: Reach::Always,
};

static SAME_AS_CONFIGURED: Decl = same_as_configured(
    "invocation.same_as_configured",
    "invocation",
    |lang, _| {
        msg_in!(
            lang,
            "doctor.c24.cond.same_as_configured",
            "「設定」と同じ条件（git check-ignore の終了コードで決まる）"
        )
    },
    Reach::Always,
);

/// The declarations of C24, in the order they are shown.
pub static DECLS: &[&Decl] = &[&IGNORED, &EXCLUDES_TMP, &SAME_AS_CONFIGURED, &SEED_PLACED];

/// C24: whether `tmp/` is excluded from the checked targets.
pub fn check_c24() -> Vec<Row> {
    let origin = || here!("check_c24");
    let root = root();
    let probe = run(&["git", "check-ignore", "-q", "--", "tmp/probe.ts"], root);
    // If git did not answer in time, whether tmp/ is ignored is not known: it is not "not ignored".
    let timed_out = probe.timed_out;
    let gitignored = !timed_out && probe.code == 0;
    let mut draft = Draft::new(DECLS);
    if !timed_out {
        draft.evidence.set("gitignored", gitignored);
    }
    let gone = crate::languages::node::missing_places(root, Some("node"));
    let removed = msg!(
        "doctor.c24.removed",
        "削除されている（Node のツールをディレクトリごと削除した clone）"
    );
    let mut missing = Vec::new();
    for (name, rel) in TEMPLATES {
        if crate::languages::node::is_under(&gone, rel) {
            draft.evidence.set(name, removed.as_str());
            draft.conds.put(&EXCLUDES_TMP, name, Outcome::Pass, removed.as_str());
            continue;
        }
        let has = std::fs::read_to_string(root.join(rel)).is_ok_and(|body| body.contains("tmp"));
        draft.evidence.set(name, has);
        draft.conds.check(&EXCLUDES_TMP, name, has);
        if !has {
            missing.push(rel.to_string());
        }
    }
    let ok = (gitignored || timed_out) && missing.is_empty();
    let absent = if gitignored || timed_out {
        Vec::new()
    } else {
        absent_template_files(&[".gitignore"])
    };
    let shown = "git check-ignore -q -- tmp/probe.ts";
    if !absent.is_empty() && missing.is_empty() {
        draft.evidence.set("absentSeed", absent.clone());
        draft.conds.put_exc(&IGNORED, "", "seed_absent", &list(&absent));
        draft.conds.same_as(&SAME_AS_CONFIGURED, "configured");
        draft.conds.put_exc(&SEED_PLACED, "", "absent", &list(&absent));
        return vec![
            crate::agents::doctor::row::not_set_up(
                "C24",
                draft.evidence,
                msg!(
                    "doctor.c24.absent_seed",
                    "tmp/ を無視する .gitignore は{placer}（この clone には無い）。tmp/ を使うなら、.gitignore に tmp/ の中のファイルを無視する行を書く{hint}",
                    placer = seed_placer(""),
                    hint = seed_fetch_hint(&absent)
                ),
                origin(),
            )
            .judged(draft.conds),
        ];
    }
    let remediation = if ok {
        String::new()
    } else if !missing.is_empty() {
        msg!(
            "doctor.c24.missing",
            "次の設定ファイルに、tmp/ を対象から外す指定を追加する: {paths}",
            paths = list(&missing)
        )
    } else {
        msg!(
            "doctor.c24.not_ignored",
            ".gitignore に、tmp/ の中のファイルを無視する行を追加する"
        )
    };
    if timed_out {
        draft.put_timed_out(&IGNORED, "", shown);
        timed_out_cell(&mut draft.evidence, "invocation", shown);
    } else {
        draft.conds.check(&IGNORED, "", gitignored);
    }
    draft.conds.same_as(&SAME_AS_CONFIGURED, "configured");
    vec![draft.row("C24", origin()).remediation(remediation)]
}
