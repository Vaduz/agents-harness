//! GH-token: the reason of the verdict of a job, and the place where the token variable was put.

use super::super::common::cell::unset_text;
use super::super::row::{FAIL, PASS, UNCHECKED, Verdict};
use crate::msg;

/// The location where the token variable was placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Place {
    Step,
    Job,
    Workflow,
    ActionInput,
}

impl Place {
    pub(super) fn text(self) -> String {
        match self {
            Place::Step => msg!("doctor.gh_token.place_step", "ハーネスを導入するステップの env"),
            Place::Job => msg!("doctor.gh_token.place_job", "job の env"),
            Place::Workflow => msg!("doctor.gh_token.place_workflow", "workflow の env"),
            Place::ActionInput => msg!("doctor.gh_token.place_input", "jdx/mise-action の with"),
        }
    }
}

/// The reason for the verdict of a job. fail is only for a confirmed failure form; a form that doctor cannot read or
/// confirm is not counted in the settings column (`Unchecked`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum TokenWhy {
    /// pass: `MISE_GITHUB_TOKEN` in the env of the installing step passes a secret (name).
    StepSecret(String),
    /// pass: the value of the token variable is the job's own token (`github.token`), which reads the releases of public repositories.
    OwnToken(Place, &'static str),
    /// pass: an earlier step has jdx/mise-action that writes its token out to later steps (v5.1.0 or earlier, or
    /// `persist_github_token: true`), and the env of the installing step has no `MISE_GITHUB_TOKEN`, so the step gets the job's token.
    AfterMiseAction,
    /// fail: jdx/mise-action in an earlier step does not write its token out (v5.1.1 or later, the default), there is no
    /// token variable, and the runner is one GitHub provides (label).
    KeptHostedWithoutToken(String),
    /// fail: there is neither jdx/mise-action nor a token variable, and the runner is one GitHub provides (label).
    HostedWithoutToken(String),
    /// not counted: the value of the token variable is not a `secrets.` reference.
    NotSecretsRef(Place, &'static str),
    /// not counted: the `MISE_GITHUB_TOKEN` secret exists only in the env of the job or the workflow.
    OuterOnly(Place),
    /// not counted: the token exists only in `with.github_token` of jdx/mise-action.
    ActionInputOnly,
    /// not counted: there is no jdx/mise-action, and `GITHUB_API_TOKEN` or `GITHUB_TOKEN` has a secret.
    PlainToken(Place, &'static str),
    /// not counted: there is neither jdx/mise-action nor a token variable, and the runner cannot be read as one GitHub
    /// provides (label).
    OtherRunner(String),
    /// not counted: jdx/mise-action in an earlier step does not write its token out, and `GITHUB_API_TOKEN` or
    /// `GITHUB_TOKEN` has a secret.
    KeptPlainToken(Place, &'static str),
    /// not counted: jdx/mise-action in an earlier step does not write its token out, there is no token variable, and the
    /// runner cannot be read as one GitHub provides (label).
    KeptOtherRunner(String),
    /// not counted: whether jdx/mise-action in an earlier step writes its token out cannot be read from its version
    /// (`uses`).
    ExportUnread(String),
    /// not counted: `persist_github_token` of jdx/mise-action passes a secret (name), which later steps get as
    /// `MISE_GITHUB_TOKEN`.
    PersistedSecret(String),
    /// not counted: jdx/mise-action installs by itself, but the env of the step has no `MISE_GITHUB_TOKEN`.
    ActionInstallsItself,
    /// not counted: the run of the installing step or of an earlier step handles the token variable.
    RunMentions(&'static str),
    /// not counted: a form that cannot be read (form name, line number).
    Unreadable(&'static str, usize),
    /// not counted: the file cannot be read (reason).
    FileUnreadable(String),
}

impl TokenWhy {
    pub(super) fn verdict(&self) -> Verdict {
        match self {
            TokenWhy::StepSecret(_) | TokenWhy::OwnToken(..) | TokenWhy::AfterMiseAction => PASS,
            TokenWhy::KeptHostedWithoutToken(_) | TokenWhy::HostedWithoutToken(_) => FAIL,
            _ => UNCHECKED,
        }
    }

    /// The sentence of the reason. The variants are in three groups, each with its own function: a job doctor counted
    /// (`counted_text`), the token put where doctor does not confirm (`elsewhere_text`), and a form doctor cannot read or
    /// confirm (`unconfirmed_text`).
    pub(super) fn text(&self) -> String {
        match self {
            TokenWhy::StepSecret(_)
            | TokenWhy::OwnToken(..)
            | TokenWhy::AfterMiseAction
            | TokenWhy::KeptHostedWithoutToken(_)
            | TokenWhy::HostedWithoutToken(_) => self.counted_text(),
            TokenWhy::NotSecretsRef(..)
            | TokenWhy::OuterOnly(_)
            | TokenWhy::ActionInputOnly
            | TokenWhy::PlainToken(..)
            | TokenWhy::KeptPlainToken(..)
            | TokenWhy::PersistedSecret(_) => self.elsewhere_text(),
            TokenWhy::KeptOtherRunner(_)
            | TokenWhy::ExportUnread(_)
            | TokenWhy::OtherRunner(_)
            | TokenWhy::ActionInstallsItself
            | TokenWhy::RunMentions(_)
            | TokenWhy::Unreadable(..)
            | TokenWhy::FileUnreadable(_) => self.unconfirmed_text(),
        }
    }

    /// The text of the variants that pass or fail.
    fn counted_text(&self) -> String {
        match self {
            TokenWhy::StepSecret(name) => msg!(
                "doctor.gh_token.step_secret",
                "ハーネスを導入するステップの env の MISE_GITHUB_TOKEN に secrets.{name} を渡している",
                name = name.as_str()
            ),
            TokenWhy::OwnToken(place, name) => msg!(
                "doctor.gh_token.own_token",
                "{place} の {name} に job の token を渡している",
                place = place.text(),
                name = *name
            ),
            TokenWhy::AfterMiseAction => msg!(
                "doctor.gh_token.after_action",
                "前のステップの jdx/mise-action が、job の token を後のステップの MISE_GITHUB_TOKEN に書き出す（v5.1.0 まで、または persist_github_token が true のとき）"
            ),
            TokenWhy::KeptHostedWithoutToken(label) => msg!(
                "doctor.gh_token.kept_hosted",
                "前のステップの jdx/mise-action は token を後のステップに書き出さず（v5.1.1 以降の既定）、token の変数も無い。token の無いリクエストは IP ごとに 1 時間 60 回までで、GitHub が用意する runner（{label}）は IP を共有する",
                label = label.as_str()
            ),
            TokenWhy::HostedWithoutToken(label) => msg!(
                "doctor.gh_token.hosted",
                "jdx/mise-action も token の変数も無い。token の無いリクエストは IP ごとに 1 時間 60 回までで、GitHub が用意する runner（{label}）は IP を共有する",
                label = label.as_str()
            ),
            _ => unreachable!("text() sends only the variants of this group"),
        }
    }

    /// The text of the variants that put the token where doctor does not confirm it.
    fn elsewhere_text(&self) -> String {
        match self {
            TokenWhy::NotSecretsRef(place, name) => msg!(
                "doctor.gh_token.not_secret",
                "{place} の {name} が job の token（github.token）でも secrets. の参照でもない（値は出力しない）",
                place = place.text(),
                name = *name
            ),
            TokenWhy::OuterOnly(place) => msg!(
                "doctor.gh_token.outer_only",
                "MISE_GITHUB_TOKEN が {place} にだけある（ステップの env の外に書く形は確認していない）",
                place = place.text()
            ),
            TokenWhy::ActionInputOnly => msg!(
                "doctor.gh_token.input_only",
                "token が jdx/mise-action の with.github_token にだけある（この書き方は確認していない）"
            ),
            TokenWhy::PlainToken(place, name) => msg!(
                "doctor.gh_token.plain_token",
                "jdx/mise-action が無く、{place} の {name} に secret がある（この書き方は確認していない）",
                place = place.text(),
                name = *name
            ),
            TokenWhy::KeptPlainToken(place, name) => msg!(
                "doctor.gh_token.kept_plain_token",
                "前のステップの jdx/mise-action は token を後のステップに書き出さず（v5.1.1 以降の既定）、{place} の {name} に secret がある（mise は MISE_GITHUB_TOKEN が無ければ {name} を読むが、CI で成功するかは測定していない。この書き方は確認していない）",
                place = place.text(),
                name = *name
            ),
            TokenWhy::PersistedSecret(name) => msg!(
                "doctor.gh_token.persisted_secret",
                "jdx/mise-action の persist_github_token に secrets.{name} を渡している（後のステップは MISE_GITHUB_TOKEN として受け取るが、ハーネスを導入するステップの env には無い。この書き方は確認していない）",
                name = name.as_str()
            ),
            _ => unreachable!("text() sends only the variants of this group"),
        }
    }

    /// The text of the variants whose form doctor cannot read or confirm.
    fn unconfirmed_text(&self) -> String {
        let runner = |label: &str| {
            if label.is_empty() {
                unset_text()
            } else {
                label.to_string()
            }
        };
        match self {
            TokenWhy::KeptOtherRunner(label) => msg!(
                "doctor.gh_token.kept_other_runner",
                "前のステップの jdx/mise-action は token を後のステップに書き出さず（v5.1.1 以降の既定）、token の変数も無いが、runner（{label}）が GitHub の用意するものと判定できない（runner に設定された token は確認できない）",
                label = runner(label)
            ),
            TokenWhy::ExportUnread(uses) => msg!(
                "doctor.gh_token.export_unread",
                "前のステップの jdx/mise-action のバージョン（{uses}）では、token が後のステップに渡るかを判定できない（この書き方は確認していない）",
                uses = uses.as_str()
            ),
            TokenWhy::OtherRunner(label) => msg!(
                "doctor.gh_token.other_runner",
                "jdx/mise-action も token の変数も無いが、runner（{label}）が GitHub の用意するものと判定できない（runner に設定された token は確認できない）",
                label = runner(label)
            ),
            TokenWhy::ActionInstallsItself => msg!(
                "doctor.gh_token.action_installs",
                "jdx/mise-action がハーネスをインストールする（install の既定）が、ステップの env に MISE_GITHUB_TOKEN が無く、with.github_token は無いか workflow の token（この書き方は確認していない）"
            ),
            TokenWhy::RunMentions(name) => msg!(
                "doctor.gh_token.run_mentions",
                "ハーネスを導入するステップか、それより前のステップの run が {name} を使っている（run の中の設定は読み取らない）",
                name = *name
            ),
            TokenWhy::Unreadable(form, line) => msg!(
                "doctor.gh_token.unreadable",
                "doctor が読めない書き方がある（{form}、{line} 行目）",
                form = *form,
                line = line.to_string()
            ),
            TokenWhy::FileUnreadable(error) => msg!(
                "doctor.gh_token.file_unreadable",
                "ファイルを読めない（{error}）",
                error = error.as_str()
            ),
            _ => unreachable!("text() sends only the variants of this group"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every variant is sent to the function of its group (a variant sent to a group that does not have it would panic), and
    // the verdict follows the group: only the counted variants pass or fail.
    #[test]
    fn gh_token_why_text_covers_every_variant() {
        let own = TokenWhy::OwnToken(Place::Step, "MISE_GITHUB_TOKEN");
        let counted = [
            TokenWhy::StepSecret("READ".to_string()),
            own,
            TokenWhy::AfterMiseAction,
            TokenWhy::KeptHostedWithoutToken("ubuntu-latest".to_string()),
            TokenWhy::HostedWithoutToken("ubuntu-latest".to_string()),
        ];
        let elsewhere = [
            TokenWhy::NotSecretsRef(Place::Job, "MISE_GITHUB_TOKEN"),
            TokenWhy::OuterOnly(Place::Workflow),
            TokenWhy::ActionInputOnly,
            TokenWhy::PlainToken(Place::Step, "GITHUB_TOKEN"),
            TokenWhy::KeptPlainToken(Place::Step, "GITHUB_TOKEN"),
            TokenWhy::PersistedSecret("READ".to_string()),
        ];
        let unconfirmed = [
            TokenWhy::OtherRunner("self-hosted".to_string()),
            TokenWhy::KeptOtherRunner(String::new()),
            TokenWhy::ExportUnread("jdx/mise-action@main".to_string()),
            TokenWhy::ActionInstallsItself,
            TokenWhy::RunMentions("MISE_GITHUB_TOKEN"),
            TokenWhy::Unreadable("tab", 3),
            TokenWhy::FileUnreadable("denied".to_string()),
        ];
        for why in &counted {
            assert!(!why.text().is_empty());
            assert_ne!(why.verdict(), UNCHECKED);
        }
        for why in elsewhere.iter().chain(&unconfirmed) {
            assert!(!why.text().is_empty());
            assert_eq!(why.verdict(), UNCHECKED);
        }
    }
}
