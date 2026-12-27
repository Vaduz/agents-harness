//! `install`.

use std::env;
use std::path::Path;

use crate::agents::pinned;
use crate::agents::template::command::write_and_report;
use crate::agents::template::output::list::{file_label, render, summary};
use crate::agents::template::plan::{Options, Plan};
use crate::agents::template::ready::ready;
use crate::delivery::template_ledger::record::RECORD;
use crate::hooks::session_start_remote::is_cloud_session;
use crate::languages::tools;
use crate::{config, githooks, msg, pin, sudachi_dict};

/// The description shown by `install --help`.
pub fn description() -> String {
    msg!(
        "install.help",
        "固定したバージョンを mise で入れ、同梱したテンプレートの seed を当てる。

    harness install

派生リポジトリでは、conf.d（.config/mise/conf.d/agents-harness.toml）のバージョンを mise で入れ（入っていれば何もしない）、
置き場とバージョンを 1 行出す。入っているかは、`mise where` が置き場を返し、その直下の harness を起動できるかで見る
（github backend では、v の付いた固定に対して mise install が取得に行くため）。
bootstrap は、入っていなければ入れてから起動するので、ここに来た時点でたいてい入っている。
入っていれば、この clone の core.hooksPath も、SessionStart の hook と同じ条件を満たすときだけ追跡する hook の置き場へ
向け、向けたら 1 行出す（向けないときは黙る。理由と手順は doctor の C12 が出す）。セッションの頭で harness を起動できず、
途中で導入が通った clone でも、そのセッションの commit が commit 前の検査を通るようにするため。

続けて、同梱したテンプレートの seed を `template apply` と同じ判定で、フラグなしで当てる（→
{ref:docs/package.md#cli-の下位コマンド}）。当てないのは次の 3 つで、どれも理由を 1 行出して飛ばす。

- CI の中（環境変数 CI か GITHUB_ACTIONS が空でなく、false・0 でもない）。CI の checkout に seed を書かないため。
- 記録（.config/agent-harness-template.toml）の無い clone。install は届ける permissions.allow の規則で確認なしに通るので、
  記録の無い clone の 1 回目（手元に無い seed を全部置く）は人が打つ。書かずに、当てたときの要約と、`template apply --check`
  で見て要らない単位を `--decline` で断ってから `template apply` を打つ案内を出す。init が seed を当てた clone には記録が在る。
- クラウドのセッション（Claude Code on the web。環境変数 CLAUDE_CODE_REMOTE が true）。クラウドでは、guard の拒否が案内する
  install を打つだけで、頼まれていない seed がステージされるため。差は比べるが書かず、差が在れば、在ることと当てる手順を 1 行で
  出し（当てられないファイルが在れば、その名前と理由も出す）、差が無ければ、クラウドの外と同じ「差は無い」の 1 行を出す。

いま起動している実行ファイルが固定したバージョンの置き場のものでなければ、置き場の実行ファイルの `template apply` に渡す（固定
したバージョンの同梱を当てるため）。差が無ければ要約の 1 行だけを出し、書くものか当てられないファイルが在れば、`template apply`
と同じ一覧・やったこと・次にすることを出す。書いたファイルと記録は、`template apply` と同じく、パスを名指して `git add` でステージする
（commit はしない。置き場の実行ファイルに渡した場合は、渡し先の `template apply` がステージする）。当てない場合は何も書かないので、
ステージもしない。上書きのフラグは持たない（`template apply --overwrite` だけが持つ）。

終了コードは、入れられない・当てられないファイルが在る・当てる前に止めた（記録が読めないなど）ときに 1、ほかは 0
（テンプレートを飛ばしたときも 0）。クラウドのセッションでは、当てられないファイルが在るときと記録が読めないときも 0（理由は出す）。ハーネスのリポジトリでは導入せず、テンプレートも当てず、core.hooksPath だけを同じ条件で
向ける（ハーネスのリポジトリでは bootstrap が build してから起動するので、build が無く止まったときに guard が通す bootstrap の
install で、build と向ける操作が両方済む）。

文書の検索に Sudachi を選んだ clone（設定 `[docs] search_tokenizer = \"sudachi\"`）では、どちらのリポジトリでも、辞書が無ければ
mise で入れる（上限は {seconds} 秒。セッションの開始時の hook が失敗を覚えていても試す）。入れられなければ理由を 1 行出し、終了コードは
1。取得先と checksum は実行ファイルが持つ。",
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
                "ハーネスのリポジトリでは導入しない（実行ファイルは mise exec -- cargo build で作る）"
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
    let fixed = pin::files::read_version(root).unwrap_or_default();
    if fixed.is_empty() {
        eprintln!(
            "{}",
            msg!(
                "install.not_pinned",
                "{conf_d} に固定したバージョンが無い（init で導入する）",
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
                "{tool}@{fixed} を mise で入れられない: {why}",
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
                msg!("install.no_place", "入れた後も置き場を引けない: {why}", why = why)
            );
            return 1;
        }
    };
    let have = pin::exe::place_version(&place);
    println!(
        "{}",
        msg!(
            "install.installed",
            "入っている: {dist} {have}（{fixed}・置き場 {place}）",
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
                "テンプレート: CI の中（環境変数 {name}={value}）なので当てない",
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
                "テンプレート: 記録（{record}）が無いので当てない（install は確認なしに通るので、記録の無い clone の 1 回目は人が \
             template apply で当てる）",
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
                    "  template apply で当てたときの要約: {summary}",
                    summary = summary(&plan)
                )
            );
        }
        println!(
            "{}",
            msg!(
                "install.template_next",
                "  次にすること: harness template apply --check で単位ごとの結果を見て、要らない単位を \
             harness template apply --decline <単位> で断ってから、harness template apply を打つ"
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
                msg!("install.template_skipped", "テンプレートを当てない: {why}", why = why)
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
                "テンプレート: クラウドのセッションなので当てない。起動している実行ファイルが固定したバージョンでないので、差が在るかは\
                 比べていない（.agents/harness/bin/bootstrap template apply --check で見る）"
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
                    "テンプレート: クラウドのセッションなので当てない。差が在るかは分からない: {why}",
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
            "テンプレート: クラウドのセッション（CLAUDE_CODE_REMOTE=true）なので当てない。差が在る（要約: {summary}）。当てるには、\
             .agents/harness/bin/bootstrap template apply --check で内容を見てから、--check を外して打つ",
            summary = summary(&plan)
        )
    );
    for (rel, action) in plan.files().filter(|(_, action)| action.is_error()) {
        if let Some(label) = file_label(action) {
            println!("  {label}: {rel}");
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
            "固定したバージョン（{name}）の template apply で、テンプレートを当てる",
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
                    "テンプレート: 固定したバージョンの実行ファイル（{exe}）を起動できないので当てない: {err}",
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
