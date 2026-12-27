//! GH-token: the installing step of each job of a workflow, and the judgment of its token.

use super::shell::{mentions, shell_commands};
use super::why::{Place, TokenWhy};
use super::workflow::{Workflow, WorkflowJob, WorkflowStep, yaml_workflow};
use crate::pin;
use crate::pyjson::value::Json as J;

/// The variable mise reads first as the GitHub token.
pub(super) const MISE_TOKEN: &str = "MISE_GITHUB_TOKEN";
/// The variable mise reads after `MISE_GITHUB_TOKEN` (in this order).
pub(super) const PLAIN_TOKENS: [&str; 2] = ["GITHUB_API_TOKEN", "GITHUB_TOKEN"];

/// The kind of the installing step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InstallKind {
    Bootstrap,
    MiseInstall,
    MiseAction,
}

impl InstallKind {
    fn label(self) -> &'static str {
        match self {
            InstallKind::Bootstrap => "bootstrap",
            InstallKind::MiseInstall => "mise install",
            InstallKind::MiseAction => "jdx/mise-action",
        }
    }
}

/// The result of one job.
#[derive(Debug)]
pub(super) struct TokenJob {
    pub(super) job: String,
    /// The line of the installing step (the line of an unreadable form if it is not decided).
    pub(super) line: usize,
    /// The installing step (name, kind).
    step: Option<(String, InstallKind)>,
    mise_action_before: bool,
    /// Whether the earlier jdx/mise-action steps write their token out to later steps (none: no such step).
    export: Option<Export>,
    runs_on: String,
    pub(super) why: TokenWhy,
}

impl TokenJob {
    pub(super) fn new(job: String, line: usize, why: TokenWhy) -> TokenJob {
        TokenJob {
            job,
            line,
            step: None,
            mise_action_before: false,
            export: None,
            runs_on: String::new(),
            why,
        }
    }

    pub(super) fn to_json(&self, rel: &str) -> J {
        let mut out = J::obj();
        out.set("workflow", rel)
            .set("job", self.job.as_str())
            .set("line", self.line);
        match &self.step {
            Some((name, kind)) => out.set("step", name.as_str()).set("kind", kind.label()),
            None => out.set("step", J::Null).set("kind", J::Null),
        };
        out.set("miseActionBefore", self.mise_action_before)
            .set(
                "miseActionExportsToken",
                match &self.export {
                    Some(export) => J::from(export.label()),
                    None => J::Null,
                },
            )
            .set("runsOn", self.runs_on.as_str())
            .set("verdict", self.why.verdict().as_str())
            .set("reason", self.why.text());
        out
    }
}

/// The result of each job of a workflow. A job with no step that may install is not returned.
pub(super) fn gh_token_jobs(text: &str) -> Vec<TokenJob> {
    let workflow = yaml_workflow(text);
    if let Some((form, line)) = workflow.flaw {
        return vec![TokenJob::new(String::new(), line, TokenWhy::Unreadable(form, line))];
    }
    workflow
        .jobs
        .iter()
        .filter_map(|job| token_job(&workflow, job))
        .collect()
}

/// Decides the first step of a job that may install and judges the token of that step. If a step that cannot be read
/// comes before the step that may install, the job is not counted (`Unreadable`).
fn token_job(workflow: &Workflow, job: &WorkflowJob) -> Option<TokenJob> {
    if let Some((form, line)) = job.flaw {
        return Some(TokenJob::new(job.name.clone(), line, TokenWhy::Unreadable(form, line)));
    }
    let mut actions: Vec<&WorkflowStep> = Vec::new();
    for (position, step) in job.steps.iter().enumerate() {
        let action = is_mise_action(&step.uses);
        if let Some((form, line)) = step.flaw.or(if action { step.with.flaw } else { None }) {
            return Some(TokenJob::new(job.name.clone(), line, TokenWhy::Unreadable(form, line)));
        }
        if let Some(kind) = install_kind(step) {
            let export = (!actions.is_empty()).then(|| token_export(&actions));
            return Some(TokenJob {
                job: job.name.clone(),
                line: step.line,
                step: Some((step.name.clone(), kind)),
                mise_action_before: !actions.is_empty(),
                why: token_why(
                    workflow,
                    job,
                    &job.steps[..=position],
                    kind,
                    Before {
                        actions: &actions,
                        export: export.as_ref(),
                    },
                ),
                export,
                runs_on: job.runs_on.clone(),
            });
        }
        if action {
            actions.push(step);
        }
    }
    None
}

/// The jdx/mise-action steps before the installing step, and whether they write their token out to later steps
/// (`None` when there is no such step).
#[derive(Clone, Copy)]
struct Before<'a> {
    actions: &'a [&'a WorkflowStep],
    export: Option<&'a Export>,
}

/// The judgment of the token of the installing step (the last of `upto`). Returns the first one decided, looking from
/// the top.
fn token_why(
    workflow: &Workflow,
    job: &WorkflowJob,
    upto: &[WorkflowStep],
    kind: InstallKind,
    before: Before,
) -> TokenWhy {
    let Before { actions, export } = before;
    let step = upto.last().expect("the install step");
    if let Some((form, line)) = step.env.flaw {
        return TokenWhy::Unreadable(form, line);
    }
    if let Some(value) = step.env.get(MISE_TOKEN) {
        return match token_value(value) {
            TokenValue::Secret(name) => TokenWhy::StepSecret(name),
            TokenValue::Own => TokenWhy::OwnToken(Place::Step, MISE_TOKEN),
            TokenValue::Other => TokenWhy::NotSecretsRef(Place::Step, MISE_TOKEN),
        };
    }
    // Forms that set the token inside a run (writing to $GITHUB_ENV, export) are not read. In a job where
    // jdx/mise-action writes out `MISE_GITHUB_TOKEN` for later steps, other variables have no effect, so only
    // `MISE_GITHUB_TOKEN` is looked at. When jdx/mise-action does not write the token out (v5.1.1 or later, the default),
    // the other variables take effect, so all three are looked at.
    let narrowed = kind == InstallKind::MiseAction || export.is_some_and(|export| *export != Export::Keeps);
    let watched: &[&'static str] = if narrowed {
        &[MISE_TOKEN]
    } else {
        &[MISE_TOKEN, PLAIN_TOKENS[0], PLAIN_TOKENS[1]]
    };
    if let Some(name) = watched
        .iter()
        .copied()
        .find(|name| upto.iter().any(|earlier| mentions(&earlier.run, name)))
    {
        return TokenWhy::RunMentions(name);
    }
    for (place, env) in [(Place::Job, &job.env), (Place::Workflow, &workflow.env)] {
        if let Some((form, line)) = env.flaw {
            return TokenWhy::Unreadable(form, line);
        }
        if let Some(value) = env.get(MISE_TOKEN) {
            return match token_value(value) {
                TokenValue::Own => TokenWhy::OwnToken(place, MISE_TOKEN),
                TokenValue::Secret(_) => TokenWhy::OuterOnly(place),
                TokenValue::Other => TokenWhy::NotSecretsRef(place, MISE_TOKEN),
            };
        }
    }
    // The default of the input of jdx/mise-action is the workflow's own token, so a form passing it is treated the same
    // as not writing it.
    let inputs = actions
        .iter()
        .copied()
        .chain((kind == InstallKind::MiseAction).then_some(step));
    for input in inputs {
        match input.with.get("github_token").map(token_value) {
            Some(TokenValue::Secret(_)) => return TokenWhy::ActionInputOnly,
            Some(TokenValue::Other) => return TokenWhy::NotSecretsRef(Place::ActionInput, "github_token"),
            Some(TokenValue::Own) | None => {}
        }
    }
    if kind == InstallKind::MiseAction {
        return TokenWhy::ActionInstallsItself;
    }
    match export {
        Some(Export::Writes) => return TokenWhy::AfterMiseAction,
        Some(Export::Undecided(why)) => return why.clone(),
        Some(Export::Keeps) | None => {}
    }
    let kept = export.is_some();
    for name in PLAIN_TOKENS {
        for (place, env) in [
            (Place::Step, &step.env),
            (Place::Job, &job.env),
            (Place::Workflow, &workflow.env),
        ] {
            if let Some(value) = env.get(name) {
                return match token_value(value) {
                    TokenValue::Own => TokenWhy::OwnToken(place, name),
                    TokenValue::Secret(_) if kept => TokenWhy::KeptPlainToken(place, name),
                    TokenValue::Secret(_) => TokenWhy::PlainToken(place, name),
                    TokenValue::Other => TokenWhy::NotSecretsRef(place, name),
                };
            }
        }
    }
    match (job.hosted, kept) {
        (true, true) => TokenWhy::KeptHostedWithoutToken(job.runs_on.clone()),
        (true, false) => TokenWhy::HostedWithoutToken(job.runs_on.clone()),
        (false, true) => TokenWhy::KeptOtherRunner(job.runs_on.clone()),
        (false, false) => TokenWhy::OtherRunner(job.runs_on.clone()),
    }
}

/// Whether the jdx/mise-action steps before the installing step write their token out to later steps as
/// `MISE_GITHUB_TOKEN`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Export {
    /// It writes out the workflow's own token (v5.1.0 or earlier by default, or `persist_github_token: true`).
    Writes,
    /// It does not write the token out (v5.1.1 or later by default, or `persist_github_token: false`).
    Keeps,
    /// It cannot be told (the version cannot be read, or `persist_github_token` is another value). The reason (not
    /// counted).
    Undecided(TokenWhy),
}

impl Export {
    fn label(&self) -> &'static str {
        match self {
            Export::Writes => "writes",
            Export::Keeps => "keeps",
            Export::Undecided(_) => "undecided",
        }
    }
}

/// The result over all the jdx/mise-action steps before the installing step: if any writes the token out, `Writes`;
/// otherwise, if any cannot be told, `Undecided` (the first one); otherwise `Keeps`.
fn token_export(actions: &[&WorkflowStep]) -> Export {
    let each: Vec<Export> = actions.iter().map(|step| step_export(step)).collect();
    if each.contains(&Export::Writes) {
        Export::Writes
    } else {
        each.into_iter()
            .find(|export| *export != Export::Keeps)
            .unwrap_or(Export::Keeps)
    }
}

/// Whether one jdx/mise-action step writes its token out. The version in `uses` decides first: v5.1.0 and earlier write
/// it and ignore `persist_github_token` (the input was added in v5.1.1). From v5.1.1, `persist_github_token` decides, and
/// the default (not written) is not to write. A version is read only in the forms `vN`, `vN.M` and `vN.M.P` (a floating
/// tag is read as the version it points to now); with a version that cannot be read (a commit SHA, a branch, no `@`, a
/// major version above 5), only `persist_github_token: true` is decided (every version writes), and the rest is not
/// told.
fn step_export(step: &WorkflowStep) -> Export {
    let default = writes_by_default(&step.uses);
    if default == Some(true) {
        return Export::Writes;
    }
    let unread = || Export::Undecided(TokenWhy::ExportUnread(step.uses.clone()));
    let Some(value) = step.with.get("persist_github_token") else {
        return if default.is_some() { Export::Keeps } else { unread() };
    };
    match value.trim().to_ascii_lowercase().as_str() {
        "true" => Export::Writes,
        _ if default.is_none() => unread(),
        "false" => Export::Keeps,
        _ => match token_value(value) {
            TokenValue::Own => Export::Writes,
            TokenValue::Secret(name) => Export::Undecided(TokenWhy::PersistedSecret(name)),
            TokenValue::Other => Export::Undecided(TokenWhy::NotSecretsRef(Place::ActionInput, "persist_github_token")),
        },
    }
}

/// Whether jdx/mise-action of this `uses` writes the token out when `persist_github_token` is not written: v5.1.0 and
/// earlier write it, v5.1.1 and later do not (the Release v5.1.1). `None` if the version cannot be read.
fn writes_by_default(uses: &str) -> Option<bool> {
    let (_, reference) = uses.split_once('@')?;
    let numbers = reference.trim().strip_prefix('v')?;
    let parts: Vec<u32> = numbers
        .split('.')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [major] | [major, _] | [major, _, _] if major <= 4 => Some(true),
        [5] => Some(false),
        [5, minor] => Some(minor == 0),
        [5, minor, patch] => Some((minor, patch) < (1, 1)),
        _ => None,
    }
}

/// How the value of the token variable is read.
enum TokenValue {
    /// `${{ secrets.<name> }}` (a name other than GITHUB_TOKEN).
    Secret(String),
    /// The workflow's own token (`${{ secrets.GITHUB_TOKEN }}`, `${{ github.token }}`).
    Own,
    /// Anything else (a literal string, other expressions).
    Other,
}

fn token_value(value: &str) -> TokenValue {
    static SECRET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^\$\{\{\s*secrets\.([A-Za-z_][A-Za-z0-9_]*)\s*\}\}$").expect("regex")
    });
    static OWN: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"^\$\{\{\s*github\.token\s*\}\}$").expect("regex"));
    let value = value.trim();
    if let Some(found) = SECRET.captures(value) {
        if found[1].eq_ignore_ascii_case("GITHUB_TOKEN") {
            TokenValue::Own
        } else {
            TokenValue::Secret(found[1].to_string())
        }
    } else if OWN.is_match(value) {
        TokenValue::Own
    } else {
        TokenValue::Other
    }
}

fn is_mise_action(uses: &str) -> bool {
    let uses = uses.to_ascii_lowercase();
    uses == "jdx/mise-action" || uses.starts_with("jdx/mise-action@")
}

/// If the step may install the harness, its kind.
fn install_kind(step: &WorkflowStep) -> Option<InstallKind> {
    if is_mise_action(&step.uses) {
        let install = step.with.get("install").unwrap_or("true");
        let args: Vec<&str> = step.with.get("install_args").unwrap_or("").split_whitespace().collect();
        return (!matches!(install, "false" | "False" | "FALSE") && installs_harness(&args))
            .then_some(InstallKind::MiseAction);
    }
    shell_commands(&step.run).iter().find_map(|words| command_kind(words))
}

/// Whether the arguments of `mise install` have a form that installs the harness (flags only, or naming the harness's
/// tool).
fn installs_harness<S: AsRef<str>>(args: &[S]) -> bool {
    let tool = pin::TOOL.to_ascii_lowercase();
    args.iter().all(|arg| arg.as_ref().starts_with('-'))
        || args.iter().any(|arg| {
            let arg = arg.as_ref().to_ascii_lowercase();
            arg == tool || arg.starts_with(&format!("{tool}@"))
        })
}

/// Decides the kind of a step that may install, from the words of one simple command.
fn command_kind(words: &[String]) -> Option<InstallKind> {
    let head = words.first()?;
    let path = head.trim_start_matches("./");
    let entries = std::iter::once(crate::githooks::ENTRY).chain(crate::githooks::PREVIOUS_ENTRIES.iter().copied());
    if entries
        .into_iter()
        .any(|entry| path == entry || path.ends_with(&format!("/{entry}")))
    {
        return Some(InstallKind::Bootstrap);
    }
    if head == "mise" || head.ends_with("/mise") {
        let mut rest = words[1..].iter().skip_while(|word| word.starts_with('-'));
        if rest.next().is_some_and(|word| word == "install") {
            let args: Vec<&String> = rest.collect();
            return installs_harness(&args).then_some(InstallKind::MiseInstall);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::gh::workflow::YamlMap;

    // --- GH-token. The pairs that build a clone are in crates/agents-harness/tests/doctor.rs.
    // Here are the details of the reading.

    /// The workflow of one job (runs-on is ubuntu-latest, and `steps` is placed as it is under steps).
    fn one_job(steps: &str) -> String {
        format!("on:\n  push:\njobs:\n  probe:\n    runs-on: ubuntu-latest\n    steps:\n{steps}")
    }

    fn whys(text: &str) -> Vec<TokenWhy> {
        gh_token_jobs(text).into_iter().map(|job| job.why).collect()
    }

    const ACTION_OFF: &str = "      - uses: jdx/mise-action@v4\n        with:\n          install: false\n";
    const SECRET: &str = "${{ secrets.READ }}";

    fn secret() -> Vec<TokenWhy> {
        vec![TokenWhy::StepSecret("READ".to_string())]
    }

    // A sequence of steps can also be written at the same column as the key. Reads block strings of run (| and >) and
    // quoted values.
    #[test]
    fn gh_token_reads_block_forms() {
        let same_indent = format!(
            "jobs:\n  probe:\n    runs-on: ubuntu-latest\n    steps:\n    - uses: jdx/mise-action@v4\n      with:\n        install: false\n    - env:\n        \"MISE_GITHUB_TOKEN\": \"{SECRET}\"\n      run: |\n        mise install uv\n\n        mise install\n"
        );
        assert_eq!(whys(&same_indent), secret());
        let folded = one_job(&format!(
            "{ACTION_OFF}      - env:\n          MISE_GITHUB_TOKEN: '{SECRET}'  # 読める token\n        run: >-\n          .agents/harness/bin/bootstrap\n          install\n"
        ));
        let jobs = gh_token_jobs(&folded);
        assert_eq!(
            jobs[0].step.as_ref().map(|(_, kind)| *kind),
            Some(InstallKind::Bootstrap)
        );
        assert_eq!(jobs[0].why, TokenWhy::StepSecret("READ".to_string()));
        // Failing example: the same form that drops the token (jdx/mise-action in an earlier step).
        let dropped = one_job(&format!("{ACTION_OFF}      - run: |\n          mise install\n"));
        assert_eq!(whys(&dropped), [TokenWhy::AfterMiseAction]);
    }

    // YAML comments and shell comments are not read.
    #[test]
    fn gh_token_skips_comments() {
        let commented = one_job(&format!(
            "{ACTION_OFF}      # - run: mise install\n      - name: tools\n        run: |\n          # mise install\n          mise install uv  # mise install\n"
        ));
        assert!(gh_token_jobs(&commented).is_empty());
        let token_in_comment = one_job(&format!(
            "{ACTION_OFF}      - env:\n          # MISE_GITHUB_TOKEN: {SECRET}\n          MISE_USE_VERSIONS_HOST: \"false\"\n        run: |\n          # export MISE_GITHUB_TOKEN\n          mise install\n"
        ));
        assert_eq!(whys(&token_in_comment), [TokenWhy::AfterMiseAction]);
    }

    // The three forms of a step that may install, and the forms that are not picked up.
    #[test]
    fn gh_token_install_steps() {
        let kind = |run: &str| {
            let step = WorkflowStep {
                run: run.to_string(),
                ..WorkflowStep::default()
            };
            install_kind(&step)
        };
        for run in [
            ".agents/harness/bin/bootstrap install",
            "./.agents/harness/bin/harness sync --check",
            "sh .agents/harness/bin/bootstrap version",
            "cd sub && exec \"$GITHUB_WORKSPACE/.agents/harness/bin/bootstrap\" doctor",
        ] {
            assert_eq!(kind(run), Some(InstallKind::Bootstrap), "{run}");
        }
        for run in [
            "mise install",
            "mise install --yes",
            "MISE_USE_VERSIONS_HOST=false mise install",
            "mise -y install github:vaduz/agents-harness@v1.2.0",
            "if ! mise install 2>&1 | tee log; then exit 1; fi",
        ] {
            assert_eq!(kind(run), Some(InstallKind::MiseInstall), "{run}");
        }
        for run in [
            "mise install uv",
            "mise exec -- harness check",
            "mise run check",
            "harness doctor",
            "bash -c '.agents/harness/bin/bootstrap install'",
            "echo .agents/harness/bin/bootstrap",
        ] {
            assert_eq!(kind(run), None, "{run}");
        }
        let action = |with: &[(&str, &str)]| {
            let step = WorkflowStep {
                uses: "jdx/mise-action@v4".to_string(),
                with: YamlMap {
                    pairs: with
                        .iter()
                        .map(|(key, value)| (key.to_string(), value.to_string()))
                        .collect(),
                    flaw: None,
                },
                ..WorkflowStep::default()
            };
            install_kind(&step)
        };
        assert_eq!(action(&[]), Some(InstallKind::MiseAction));
        assert_eq!(action(&[("install", "true")]), Some(InstallKind::MiseAction));
        assert_eq!(action(&[("install", "false")]), None);
        assert_eq!(action(&[("install_args", "uv")]), None);
        assert_eq!(
            action(&[("install_args", "github:Vaduz/agents-harness")]),
            Some(InstallKind::MiseAction)
        );
    }

    // Unreadable forms (flow, anchor, alias, tab, quotes spanning lines) are not counted. An unreadable step after the
    // installing step does not affect the verdict.
    #[test]
    fn gh_token_unreadable_forms() {
        let cases = [
            (
                one_job(
                    "      - uses: jdx/mise-action@v4\n        with: { install: false }\n      - run: mise install\n",
                ),
                "flow",
            ),
            (one_job("      - &install\n        run: mise install\n"), "anchor"),
            (one_job("      - *install\n"), "alias"),
            (one_job("      - run: mise install\n        env: *common\n"), "alias"),
            (
                one_job("      - run: mise install\n        env:\n\t  MISE_GITHUB_TOKEN: x\n"),
                "tab",
            ),
            (one_job("      - run: \"mise\n          install\"\n"), "quote"),
            ("jobs: { probe: { runs-on: ubuntu-latest } }\n".to_string(), "flow"),
        ];
        for (text, form) in &cases {
            let found = whys(text);
            assert!(
                matches!(found.as_slice(), [TokenWhy::Unreadable(got, _)] if got == form),
                "{form}: {found:?}\n{text}"
            );
        }
        let after = one_job(&format!(
            "      - env:\n          MISE_GITHUB_TOKEN: {SECRET}\n        run: mise install\n      - uses: actions/cache@v4\n        with: {{ path: x }}\n      - *later\n"
        ));
        assert_eq!(whys(&after), secret());
    }

    // A step where run handles the token variable (writing to $GITHUB_ENV) is not a confirmed failure form, so it is not counted.
    #[test]
    fn gh_token_run_that_sets_the_token_is_not_counted() {
        let text = one_job(&format!(
            "{ACTION_OFF}      - run: echo \"MISE_GITHUB_TOKEN={SECRET}\" >> \"$GITHUB_ENV\"\n      - run: mise install\n"
        ));
        assert_eq!(whys(&text), [TokenWhy::RunMentions(MISE_TOKEN)]);
        assert!(!mentions("echo $XMISE_GITHUB_TOKEN_2", MISE_TOKEN));
        assert!(!mentions("mise install # MISE_GITHUB_TOKEN", MISE_TOKEN));
        assert!(mentions("export MISE_GITHUB_TOKEN", MISE_TOKEN));
    }

    // Whether jdx/mise-action writes the token out by default, from the version in `uses`: v5.1.0 and earlier write it,
    // v5.1.1 and later do not. A floating tag is read as the version it points to now. A form that cannot be read is `None`.
    #[test]
    fn gh_token_action_versions() {
        for uses in [
            "jdx/mise-action@v4",
            "jdx/mise-action@v4.2.5",
            "jdx/mise-action@v3.1",
            "jdx/mise-action@v5.0",
            "jdx/mise-action@v5.0.1",
            "jdx/mise-action@v5.1.0",
        ] {
            assert_eq!(writes_by_default(uses), Some(true), "{uses}");
        }
        for uses in [
            "jdx/mise-action@v5",
            "jdx/mise-action@v5.1",
            "jdx/mise-action@v5.1.1",
            "jdx/mise-action@v5.2.2",
            "jdx/mise-action@v5.10.0",
        ] {
            assert_eq!(writes_by_default(uses), Some(false), "{uses}");
        }
        for uses in [
            "jdx/mise-action",
            "jdx/mise-action@main",
            "jdx/mise-action@0123456789abcdef0123456789abcdef01234567",
            "jdx/mise-action@v6",
            "jdx/mise-action@v5.1.1-rc.1",
            "jdx/mise-action@v",
            "jdx/mise-action@5.2.2",
            "jdx/mise-action@v5.1.1.1",
        ] {
            assert_eq!(writes_by_default(uses), None, "{uses}");
        }
    }

    // `persist_github_token` decides before the version; all the earlier actions are looked at (one that writes wins, then
    // one that cannot be told).
    #[test]
    fn gh_token_export_of_actions() {
        let step = |uses: &str, persist: Option<&str>| WorkflowStep {
            uses: uses.to_string(),
            with: YamlMap {
                pairs: persist.map_or_default(|value| vec![("persist_github_token".to_string(), value.to_string())]),
                flaw: None,
            },
            ..WorkflowStep::default()
        };
        let export = |steps: &[WorkflowStep]| token_export(&steps.iter().collect::<Vec<_>>());
        assert_eq!(export(&[step("jdx/mise-action@v5", None)]), Export::Keeps);
        assert_eq!(export(&[step("jdx/mise-action@v5", Some("true"))]), Export::Writes);
        assert_eq!(
            export(&[step("jdx/mise-action@v5", Some("${{ github.token }}"))]),
            Export::Writes
        );
        // The input does not exist before v5.1.1, so it is ignored there.
        for uses in ["jdx/mise-action@v4", "jdx/mise-action@v5.0.1", "jdx/mise-action@v5.1.0"] {
            assert_eq!(export(&[step(uses, Some("false"))]), Export::Writes, "{uses}");
            assert_eq!(export(&[step(uses, Some(SECRET))]), Export::Writes, "{uses}");
        }
        assert_eq!(export(&[step("jdx/mise-action@v5.1.1", Some("false"))]), Export::Keeps);
        // With a version that cannot be read, only `true` is decided.
        assert_eq!(export(&[step("jdx/mise-action@abc", Some("true"))]), Export::Writes);
        assert_eq!(
            export(&[step("jdx/mise-action@abc", Some("false"))]),
            Export::Undecided(TokenWhy::ExportUnread("jdx/mise-action@abc".to_string()))
        );
        assert_eq!(
            export(&[step("jdx/mise-action@v5", Some(SECRET))]),
            Export::Undecided(TokenWhy::PersistedSecret("READ".to_string()))
        );
        assert_eq!(
            export(&[step("jdx/mise-action@v5", Some("literal"))]),
            Export::Undecided(TokenWhy::NotSecretsRef(Place::ActionInput, "persist_github_token"))
        );
        assert_eq!(
            export(&[step("jdx/mise-action@abc", None), step("jdx/mise-action@v5", None)]),
            Export::Undecided(TokenWhy::ExportUnread("jdx/mise-action@abc".to_string()))
        );
        assert_eq!(
            export(&[step("jdx/mise-action@abc", None), step("jdx/mise-action@v4", None)]),
            Export::Writes
        );
    }

    // Reading values: takes only the name of the secret, and separates the workflow's own token from the others.
    #[test]
    fn gh_token_values() {
        assert!(matches!(token_value("${{secrets.READ}}"), TokenValue::Secret(name) if name == "READ"));
        assert!(matches!(token_value("${{ secrets.github_token }}"), TokenValue::Own));
        assert!(matches!(token_value("${{ github.token }}"), TokenValue::Own));
        assert!(matches!(token_value("ghp_literal"), TokenValue::Other));
        assert!(matches!(
            token_value("${{ secrets.A || secrets.B }}"),
            TokenValue::Other
        ));
    }
}
