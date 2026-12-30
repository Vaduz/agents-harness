//! `install`.

use std::env;
use std::path::Path;

use crate::agents::pinned;
use crate::agents::template::command::write_and_report;
use crate::agents::template::output::list::{file_label, older_base_note, render, summary};
use crate::agents::template::plan::{Options, Plan};
use crate::agents::template::ready::ready;
use crate::agents::template::source::running_version;
use crate::delivery::template_ledger::record::RECORD;
use crate::hooks::session_start_remote::is_cloud_session;
use crate::languages::tools;
use crate::{config, githooks, msg, pin, sudachi_dict};

/// The description shown by `install --help`.
pub fn description() -> String {
    msg!(
        "install.help",
        "固定したバージョンのハーネスをインストールして、この clone をセットアップする。

    harness install

ハーネスを入れたリポジトリの clone で実行する。bootstrap もハーネスが無ければインストールしてから起動するので、たいていは、もうインストールされている。

固定のファイルに git の衝突のマーカーがあるときは、入っているバージョンと直し方を表示して、何もせずに 1 で終わる。

順に行うこと:
- .config/mise/conf.d/agents-harness.toml のバージョンを mise でインストールする。入っていれば何もしない。
- core.hooksPath をハーネスの git のフックに向ける。条件は harness git-hooks と同じ。向けないときは何も表示しない（理由は harness doctor の C12 が表示する）。
- 同梱のテンプレートの seed を、harness template apply と同じ判定で、フラグなしで適用する。書いたファイルと記録は git add でステージする。commit はしない。
- 設定 [docs] search_tokenizer = \"sudachi\" の clone では、辞書が無ければ mise でインストールする（{seconds} 秒まで）。

次のときは seed を適用せず、理由を表示する:
- CI の中。環境変数 CI か GITHUB_ACTIONS があり、空・false・0 でないとき。
- 適用の記録 .config/agent-harness-template.toml が無い clone。harness template apply で適用する。
- Claude Code on the web のセッション（環境変数 CLAUDE_CODE_REMOTE が true）。差があれば、適用する手順と、適用できないファイルの名前と理由を表示する。記録にあるのと別のバージョンを基点にするファイルには、その注意を表示する。実行中のバージョンが固定と違うときは、差を比較しない。差が無ければ「差は無い」の 1 行を表示する。
- 固定したバージョンの実行ファイルを起動できないとき。

実行中の実行ファイルが固定したバージョンのものでなければ、seed の適用は固定したバージョンの template apply に任せる。差が無ければ要約の 1 行だけを表示し、書くファイルか適用できないファイルがあれば template apply と同じ内容を表示する。上書きのフラグは無い（harness template apply --overwrite を使う）。

ハーネスのリポジトリでは、インストールも seed の適用もせず、core.hooksPath を向けるだけにする（辞書のインストールはする）。

終了コード:
    0  成功。seed を適用しなかったときも 0
    1  固定したバージョンが無い、固定のファイルに衝突のマーカーがある、インストールできない、辞書をインストールできない、適用できないファイルがある、または適用の前に終了した
    2  引数の誤り
Claude Code on the web のセッションでは、適用できないファイルがあるときと記録を読めないときも 0。

詳しくは、ハーネスのリポジトリの docs/upgrade.md の「harness install で適用する」を参照。",
        seconds = tools::INSTALL_TIMEOUT
    )
}

pub fn main(rest: &[String]) -> i32 {
    if !rest.is_empty() {
        eprintln!("{}", msg!("install.usage", "使い方: install（引数は取らない）"));
        return 2;
    }
    let root = config::repo_root::root();
    if config::repo_root::declares_harness(root) {
        println!(
            "{}",
            msg!(
                "install.harness_repository",
                "ハーネスのリポジトリではインストールしない（実行ファイルは mise exec -- cargo build で作る）"
            )
        );
        // So that a clone where core.hooksPath could not be pointed at the start of the session because there was no
        // build still passes the self-check on that session's commits (→
        // docs/decisions/checks.md#ハーネスのリポジトリでは-bootstrap-install-が-build-してから-hookspath-を向ける).
        let pointed = githooks::ensure(root);
        if !pointed.is_empty() {
            println!("{pointed}");
        }
        return i32::from(!sudachi_dict::at_install(root, tools::INSTALL_TIMEOUT));
    }
    // A pin file with a conflict mark names no version, so nothing is set up (no hooks path, no dictionary, no seeds).
    // The executable that runs is named instead of "the pinned version": the bootstrap started the version of the first
    // pin line, but `install` typed by name is not handed over when the pin cannot be read (→
    // docs/decisions/sync.md#固定のファイルに衝突の印が在っても-bootstrap-は固定したバージョンを起動しguard-は止める規則のまま動く).
    if pin::files::has_conflict_mark(root) {
        eprintln!(
            "{}",
            msg!(
                "install.pin_conflict",
                "{dist} {version} は入っていて起動できる。バージョンの固定のファイル（{conf_d}）に衝突のマーカー（<<<<<<<）があり、固定するバージョンが決まっていないので、この clone のセットアップ（core.hooksPath と seed の適用）はしていない。{ways}。解消した後に {entry} install をもう一度実行する",
                dist = pin::DIST,
                version = running_version(),
                conf_d = pin::CONF_D,
                ways = pin::files::conflict_ways(root),
                entry = githooks::ENTRY
            )
        );
        return 1;
    }
    let fixed = pin::files::read_version(root).unwrap_or_default();
    if fixed.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "install.not_pinned",
                "{conf_d} に固定したバージョンが無い（harness init で導入する）",
                conf_d = pin::CONF_D
            )
        );
        return 1;
    }
    if let Err(why) = pin::mise::ensure_installed(root, "") {
        eprintln!(
            "{}",
            msg!(
                "install.install_failed",
                "{tool}@{fixed} を mise でインストールできない: {why}",
                tool = pin::TOOL,
                fixed = fixed,
                why = why
            )
        );
        return 1;
    }
    let place = match pin::mise::where_place(root, "") {
        Ok(place) => place,
        Err(why) => {
            eprintln!(
                "{}",
                msg!(
                    "install.no_place",
                    "インストールした後も、インストール先を取得できない: {why}",
                    why = why
                )
            );
            return 1;
        }
    };
    let have = pin::exe::place_version(&place);
    println!(
        "{}",
        msg!(
            "install.installed",
            "インストール済み: {dist} {have}（{fixed}・インストール先 {place}）",
            dist = pin::DIST,
            have = if have.is_empty() { fixed.as_str() } else { have.as_str() },
            fixed = fixed,
            place = place.display()
        )
    );
    let pointed = githooks::ensure(root);
    if !pointed.is_empty() {
        println!("{pointed}");
    }
    // A dictionary that cannot be installed does not keep the template from being applied.
    let dictionary = sudachi_dict::at_install(root, tools::INSTALL_TIMEOUT);
    let dst = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let applied = apply_template(
        &dst,
        &place,
        crate::ci::in_environment(),
        is_cloud_session(env::var("CLAUDE_CODE_REMOTE").ok().as_deref()),
    );
    if applied == 0 { i32::from(!dictionary) } else { applied }
}

/// Applies the bundled template seeds without any flags. `place` is the install location of the
/// pinned version, `ci` is the variable that says this is CI (`crate::ci`), and `cloud` is whether this is a cloud session.
/// Returns the exit code (1 if there are files that cannot be applied or it stopped before applying; 0 if it skipped).
fn apply_template(dst: &Path, place: &Path, ci: Option<(&str, String)>, cloud: bool) -> i32 {
    if let Some((name, value)) = ci {
        println!(
            "{}",
            msg!(
                "install.template_ci",
                "テンプレート: CI の中（環境変数 {name}={value}）なので適用しない",
                name = name,
                value = value
            )
        );
        return 0;
    }
    let runs_here = pin::exe::runs_from(place);
    if !dst.join(RECORD).exists() {
        println!(
            "{}",
            msg!(
                "install.template_no_record",
                "テンプレート: 記録（{record}）が無いので適用しない（install はエージェントが確認せずに実行できるので、記録の無い clone の 1 回目は人が template apply で適用する）",
                record = RECORD
            )
        );
        // Show the summary only when it can be built from the pinned version's bundle (a summary from the bundle of a
        // different version may differ from the result of applying with the pinned version).
        if runs_here && let Ok((_, plan)) = ready(dst, &Options::default()) {
            println!(
                "{}",
                msg!(
                    "install.template_summary",
                    "  template apply で適用したときの要約: {summary}",
                    summary = summary(&plan)
                )
            );
        }
        println!(
            "{}",
            msg!(
                "install.template_next",
                "  次にすること: harness template apply --check で単位ごとの結果を確認する。全部を適用するなら harness template apply を実行する。要らない単位があれば harness template apply --decline <単位> を実行する（--decline は複数指定でき、ほかの単位はその実行で適用される）"
            )
        );
        return 0;
    }
    if cloud {
        report_without_applying(dst, runs_here);
        return 0;
    }
    if !runs_here {
        return hand_over(dst, place);
    }
    let (source, plan) = match ready(dst, &Options::default()) {
        Ok(ready) => ready,
        Err((_, why)) => {
            eprintln!(
                "{}",
                msg!("install.template_skipped", "テンプレートを適用しない: {why}", why = why)
            );
            return 1;
        }
    };
    if !plan.has_diff() {
        say_same(&plan);
        return 0;
    }
    println!();
    render(&plan, false);
    write_and_report(dst, &source, &plan)
}

/// The line for a plan with no difference.
fn say_same(plan: &Plan) {
    println!(
        "{}",
        msg!(
            "install.template_same",
            "テンプレート: 差は無い（要約: {summary}）",
            summary = summary(plan)
        )
    );
}

/// In a cloud session: makes the plan and says whether there is a difference, without writing anything (not even the
/// results of conflicts under tmp/) and without handing over to another executable, whose `template apply` would write.
fn report_without_applying(dst: &Path, runs_here: bool) {
    if !runs_here {
        println!(
            "{}",
            msg!(
                "install.template_cloud_not_compared",
                "テンプレート: クラウドのセッションなので適用しない。実行中の実行ファイルが固定したバージョンでないので、差があるかは比較していない（.agents/harness/bin/bootstrap template apply --check で確認する）"
            )
        );
        return;
    }
    let plan = match ready(dst, &Options::default()) {
        Ok((_, plan)) => plan,
        Err((_, why)) => {
            println!(
                "{}",
                msg!(
                    "install.template_cloud_unknown",
                    "テンプレート: クラウドのセッションなので適用しない。差があるかは分からない: {why}",
                    why = why
                )
            );
            return;
        }
    };
    if !plan.has_diff() {
        say_same(&plan);
        return;
    }
    println!(
        "{}",
        msg!(
            "install.template_cloud_diff",
            "テンプレート: クラウドのセッション（CLAUDE_CODE_REMOTE=true）なので適用しない。差がある（要約: {summary}）。適用するには、.agents/harness/bin/bootstrap template apply --check で内容を確認してから、--check を外して実行する",
            summary = summary(&plan)
        )
    );
    for (rel, action) in plan.files() {
        if action.is_error()
            && let Some(label) = file_label(action)
        {
            println!("  {label}: {rel}");
        }
        if let Some(note) = older_base_note(&plan, rel) {
            println!("  {note}");
        }
    }
}

/// Hands over to `template apply` of the executable in the pinned version's install location (when the executable
/// currently running is not the one in that location). Standard input and output are inherited. Returns 0 if the
/// target returned 0, and 1 otherwise. If it cannot be launched, it skips and returns 0.
fn hand_over(dst: &Path, place: &Path) -> i32 {
    let launched = pinned::launch(dst, place, &["template", "apply"], |name| {
        msg!(
            "install.template_pinned",
            "固定したバージョン（{name}）の template apply で、テンプレートを適用する",
            name = name
        )
    });
    let exe = launched.exe;
    match launched.status {
        Ok(status) => i32::from(!status.success()),
        Err(err) => {
            println!(
                "{}",
                msg!(
                    "install.template_no_exe",
                    "テンプレート: 固定したバージョンの実行ファイル（{exe}）を起動できないので適用しない: {err}",
                    exe = exe.display(),
                    err = err
                )
            );
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cloud_session_is_the_value_true_only() {
        // Failing examples: unset and other values are not a cloud session.
        for value in [None, Some(""), Some("false"), Some("0"), Some("1")] {
            assert!(!is_cloud_session(value), "read {value:?} as a cloud session");
        }
        // Passing example: the value that Claude Code on the web sets.
        assert!(is_cloud_session(Some("true")));
    }
}
