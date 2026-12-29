//! `init`.
//!
//! For the delivered files and the wiring, it calls the plan, the writing and the output of sync
//! (`sync::plan::diff::plan_sync`, `sync::apply::apply`, `sync::plan::render::render`, `sync::apply::report_applied` and
//! `sync::stage::stage_paths`); for the template seeds, it calls template apply (`template::ready::prepare`,
//! `output::write::apply`, `output::list::render`, `output::report::report_done`, `stage_paths` and `error_step`). The
//! decisions are not held in two places.
//!
//! - The version to pin is installed with `pin::mise::ensure_installed` (if the install location exists, mise install is not
//!   called. The github backend fetches again for a pin with a v prefix even when it is already installed). The
//!   "install" line of the first stage is shown according to whether `mise where` returns a location.
//! - The seeds are the ones bundled in the executable (→
//!   docs/adr/0003-bundle-template-seeds-in-harness.md#決定). A path that cannot write or cannot read stops with exit code 1
//!   after showing the reason.
//!
//! `run_init` only calls the stage functions in this order: `decide` (the version, the language and the handling of the
//! seeds; nothing is printed or written), `preview_seeds`, `print_plan` (the stages 1 to 5 of the display; the marks and the
//! stage headings are in `view`), `dry_end` (for `--dry`), `ask_choices` (the files with no base; only when standard
//! input is a terminal), `install_pin` (item 2 at the top), `write_config` (item 1), `write_delivery` (item 3),
//! `report_written`, `apply_seeds` (item 4), `documents_step` (the checks of the documents) and `print_next` (stage 6). What the stages hand to each other is `Decision`
//! and `Delivered`.
//!
//! The roles are in one file each: `args` (reading the arguments), `decide` (the root, the version, the language and the
//! handling of the seeds; `Decision`), `plan` (the display of the plan; `plan::delivery` is the stage 4 and `plan::seeds`
//! is the stage 5), `ask` (the questions about the files with no base), `write` (the writing; `Delivered`), `documents`
//! (what the next steps say about the documents that do not pass the checks), `next` (the next steps and the exit code) and `view` (the marks and the stage headings). This file has the description, `main` and
//! `run_init`.

mod args;
mod ask;
mod decide;
mod documents;
mod handover;
mod next;
mod plan;
mod view;
mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::io::IsTerminal;
use std::path::Path;

use self::args::{Options, parse};
use self::ask::{Asking, ask_choices};
use self::decide::{ask_latest, decide, preview_seeds, resolve_root};
use self::handover::{Handover, hand_over};
use self::next::{exit_code, print_next};
use self::plan::{dry_end, print_plan};
use self::view::View;
use self::write::{apply_seeds, install_pin, report_written, stage_set, write_config, write_delivery};
use crate::agents::{sync, template};
use crate::{config, delivery, msg};

/// The description shown by `init --help`.
pub fn description() -> String {
    msg!(
        "init.help",
        "ハーネスをまだ入れていないリポジトリに入れる。

    harness init [--target <clone>] [--language <ja|en>] [--version <tag>] [--dry]                  seed ごと当てる
    harness init [--target <clone>] [--language <ja|en>] --no-template [--version <tag>] [--dry]    seed を当てない

ユーザの環境に mise で入れた CLI から打つ。mise が要る。

まだ bootstrap が無い clone でも、CLI から 1 回だけ起動する。
対象の clone は `--target` で渡し、省けば cwd の git の作業ツリーの最上位にする（サブディレクトリから打ってもよい。git の clone の
外なら止める）。書く前に全部を出し、`--dry` では 1 バイトも書かない。当て直しても壊れない
（2 回目は差が無ければ何もしない）。`--check` は `--dry` に改名した（渡すと使い方の誤りとして止める）。

`--dry` の終了コードは `sync --check`・`template apply --check` と同じ規則で、書くものが在れば 1（設定の雛形・バージョンの固定・
届けるファイルと配線・seed のどれか）、無ければ 0。書くものが在る clone では 1 で終わるので、`harness init --dry && harness init`
と `&&` でつなぐと 2 つ目が動かない。別の行で打つ。`--dry` を付けない実行は、全部当てられれば 0、当てられないファイルが
在れば 1。

出力は工程（1 決める・2 設定の雛形・3 バージョンの固定と導入・4 届けるファイルと配線・5 テンプレートの seed・6 次にすること）ごとに
見出しを出し、項目の頭に印を付ける。`✓` は通った（することは無い）、`→` は書く、`?` はユーザが選ぶか見る、`✗` は問題。色
（`✓` は緑、`?` は黄、`✗` は赤）は、標準出力が端末のときだけ付け、`NO_COLOR` が空でない値で在るときと `TERM=dumb` では付けない
（印は必ず出す）。`--dry` は、どの工程の見出しにも「書かない」と付けて、書くときに起こることを同じ表示で出す。

バージョンは `--version` > この clone の conf.d > 最新の Release の順に決める。最新の Release は `sync --to latest` と同じく
mise latest で決め、ユーザの minimum_release_age に従う（seed は実行ファイルに同梱している）。最新の Release がいま起動しているバージョンより
新しいときは、書く実行が、最新の Release を mise で入れ、その実行ファイルに `--version <最新>` を付けて init を渡し直し、その版の seed を当てる
（起動している CLI が古くても、最新で入る。`--dry` は渡し直さず、何も入れない）。最新の Release のほうが古いとき（minimum_release_age で新しい
Release が隠れているなど）は、下げず、起動しているバージョンを固定する（起動しているバージョンはユーザが自分で入れたもので、待たせない）。最新の Release が分からないとき・入れられないとき・
起動できないときは、いま起動しているバージョンを固定して続け、理由と `--version <tag>` で明示できる旨を、1 工程目と「次にすること」の先頭に出す
（終了コードは、続けて書けたなら変わらない。mise が無いときは、続けても固定を入れられないので止まる）。いま起動しているバージョンを固定するなら `--version <そのバージョン>` を渡す。

リポジトリの言語（設定の `[language] repository`。届ける文書と役割文・seed・リポジトリに残る文面の言語）は、`--language` >
対象の clone の設定 > 既定（en）の順に決め、設定の雛形・届けるファイル・seed の 3 つに同じ言語を使う
（環境の表示の言語では決めない）。日本語で作るなら `--language ja` を付ける。対象の clone に設定が在るときは
設定を書き換えないので、`--language` が設定の言語と違えば何も書かずに止める（設定を書き換えてから打つ）。

1. 設定の雛形（`.config/agent-harness.toml`）が無ければ、節ごとの既定値から全行コメントの雛形を置く
   （→ {ref:src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる}）。`[language]` の `repository`
   の行だけは有効にして、決めた言語を書く（既定の言語が変わっても clone の言語を変えないため）。在れば触らない。
2. 書く前に、固定するバージョンが入っていなければ `mise install github:Vaduz/agents-harness@<tag>` で入れる。入って
   いるかは、`mise where` が置き場を返し、その直下の harness を起動できるかで見る（github backend では、v の付いた固定に
   対して mise install が取得に行くため）。mise が無い・入れられないときは、入れ方か理由を出して
   何も書かずに止める。バージョンの存在は mise install が確認する（tag を commit に解く取得元への
   問い合わせはしない）。
3. バージョンの固定（.config/mise/conf.d/agents-harness.toml の 1 行）を書く。届けるファイルと配線を sync と同じ
   判定で一致させる（`.claude/settings.json` のハーネスの項目は入れ替わり、派生リポジトリが足した項目は残る。
   core.hooksPath も向ける）。固定したバージョンの置き場の実行ファイルがいま起動している実行ファイルと違えば、その
   sync で届け直す（固定したバージョンのファイルにするため）。
4. 1〜3 を書き終えた同じ clone に、実行ファイルに同梱したテンプレートの seed を harness template apply と同じ判定（フラグなし）で
   当てる。既存の clone にも空の clone にも、ハーネスと seed が 1 回で当たり、テンプレートを取りに
   行かない。当てた記録（.config/agent-harness-template.toml）も書く。
   - `--no-template` なら当てない。テンプレートの checkout か URL を渡す `--template` は無くした（渡すと使い方の誤り
     として止める）。
   - 固定するバージョンがいま起動しているバージョンと違えば（`--version` か conf.d の固定のとき）、ここでは当てず、「次にすること」に固定したバージョンで当てるコマンド
     （.agents/harness/bin/bootstrap template apply）を出す。違うバージョンの同梱を当てると、次に固定したバージョンで当てたときに
     「古いだけ」と読んで戻すため。
   - `--dry` は 5 工程目に template apply の一覧を今の clone で立てて出す。seed と届けるファイルは設定の雛形の
     ほかは重ならず、設定は無くても init の雛形でも、テンプレートのものになるので、書いた後の clone で立てるのと同じ
     結果になる。どちらかに差（template apply では当てられないファイルを含む）があれば 1。
   - 基点が無いファイル（ハーネスより前から在る README や設定。seed のどのバージョンとも一致しない）は、書く実行で、標準入力が
     端末のときだけ、ファイルごとに「o 上書き・m マージ・s スキップ」を聞く（何も入れなければスキップ）。o は元を隣の
     `<名前>.orig`（在れば `<名前>.<日付>.orig`、それも在れば `<名前>.<日付>-2.orig`）に退避して同梱の今のバージョンにする。m は元を
     同じく退避して、手元と同梱の両方に在る行を基点にマージして当てる（衝突が残れば手元は変えず、印つきの結果を
     tmp/<日付>-harness-seed-merge/ に出す）。s は今までどおり（同梱の今のバージョンを tmp/ に出して知らせる）。標準入力が端末でない
     とき（CI・エージェント）は、聞かずにスキップして、その旨を出す。`--dry` は聞かずに「ここで選ぶことになる」と出す。
   - 書くときは、template apply の計画を init が書いた後の clone で立て直してから当てる。sync が失敗しても、バージョンの
     固定は書けているので当てる。当てられないファイルが在れば、ほかを当てた上で終了コードを 1 にする。
   - 書き終えたら、init と template apply が置いた・書き換えた・消したファイルを、init が自分でパスを名指して
     `git add` でステージする（commit はしない。`git add -A` と `git add .` は使わず、init の外でステージした変更には触れない。
     当てられなかったファイル・`.orig`・手で整える前のユーザの変更は入れない）。`--dry` は何もステージせず、ステージするパスを
     一覧に出す。`git add` が失敗したとき（index.lock が在るなど）は、終了コードをほかの工程の判定のままにし、「次にすること」に
     まとめた 1 行の `git add` を出して使う人に任せる。
   - 「次にすること」は、ステージしたファイルの数と、当てられなかったファイルの整え方（見比べて手で直す・単位を断る・単位を
     上書きする）を案内する（`template::output::report::error_step()`）。
   - ステージしたファイルが在れば、書き終えた clone で `harness docs` と `harness markup` を実行し（1 つの上限 60 秒）、指摘が
     在れば「次にすること」に、件数・直し方・確認のやめ方を出す。何も聞かず、設定は書き換えず、終了コードも変えない。実行できない
     とき・seed を固定したバージョンに任せるとき・`--dry` は、コマンドの名前だけを出す。

置くファイルのうち、配線・役割文・配置・固定とその記録（文書を除く届けるファイル）を `.gitignore` が無視していると、init は何かを書く前に、どの行がどのファイルを無視しているかと直す行を示す（`git add -f` では越えない）。標準入力が端末のときは、その行を書き換え・足してよいかを [y/N] で聞き、はいなら `.gitignore` を直して（stage も commit もしない）、無視されなくなったことを確かめてから続ける。端末でない・いいえ・`--dry` のときは、直し方を示して 1 で止まる。

ハーネスのリポジトリ自身（名前が agents-harness の crates/agents-harness/Cargo.toml が在る clone）には当てない。"
    )
}

/// The body of `harness init [...]`. Returns the exit code.
pub fn main(rest: &[String]) -> i32 {
    let opts = match parse(rest) {
        Ok(opts) => opts,
        Err(why) => {
            eprintln!("{why}");
            return 2;
        }
    };
    match run_init(&opts) {
        Ok(code) => code,
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

/// The body of init.
///
/// Returns Ok(exit code) or Err(the text to print to standard error before stopping with 1). The body only calls the
/// stage functions in order: the decisions (`decide`), the plan of every stage (`preview_seeds` and `print_plan`),
/// `--dry` (`dry_end`), the questions about files with no base (`ask_choices`), and the writing (items 2, 1, 3 and 4 at
/// the top: `install_pin`, `write_config`, `write_delivery`, `apply_seeds`) followed by the output (`report_written`,
/// `print_next`).
fn run_init(opts: &Options) -> Result<i32, String> {
    let root = resolve_root(&opts.target)?;
    if config::repo_root::declares_harness(&root) {
        return Ok(refuse_harness_repository(&root));
    }
    let mut decision = decide(opts, root.clone(), ask_latest)?;
    // The run that writes hands over to the executable of the latest Release before anything is printed or written. If that
    // cannot be done, it goes on with the running version and says why (`Decision::fallback_note`).
    if !opts.dry && decision.hands_over() {
        match hand_over(opts, &decision) {
            Handover::Ran(code) => return Ok(code),
            Handover::Failed(why) => decision = decide(opts, root, |_| Err(why))?,
        }
    }
    let ledger = delivery::list::ledger()?;
    // Harness files that a `.gitignore` ignores are not staged or committed, so no other clone gets them. This is settled before anything is printed or written (→ `crate::ignored`).
    let terminal = std::io::stdin().is_terminal();
    let mut answer = || {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        line
    };
    crate::ignored::settle(
        &decision.root,
        &ledger,
        terminal && !opts.dry,
        "harness init",
        &mut answer,
    )?;
    // The plan of the first stage is built on the clone before writing. When writing, it is rebuilt on the clone after the
    // settings skeleton and conf.d are written (item 3 at the top, below).
    let plan = sync::plan::diff::plan_sync(&decision.root, &ledger, decision.lang)?;
    // The list of the seeds is built on the current clone (it gives the same result as building it on the clone after
    // writing → item 4 at the top). With `--dry` an error stops here, as it always did; when writing, an error is left to
    // `apply_seeds`, after the writing, as before.
    let preview = preview_seeds(&decision, opts.dry)?;
    let asking = if opts.dry {
        Asking::Dry
    } else if std::io::stdin().is_terminal() {
        Asking::Terminal
    } else {
        Asking::NotTerminal
    };
    let view = View::new(opts.dry);
    print_plan(&view, &decision, &plan, preview.as_ref(), asking);
    if opts.dry {
        return Ok(dry_end(&decision, &ledger, &plan, preview.as_ref()));
    }
    let choices = match (&preview, asking) {
        (Some(preview), Asking::Terminal) => ask_choices(&view, preview, &mut std::io::stdin().lock()),
        _ => BTreeMap::new(),
    };
    println!();
    println!("{}", msg!("init.write_head", "書く"));
    install_pin(&decision)?;
    write_config(&decision)?;
    let delivered = write_delivery(&decision, &ledger)?;
    report_written(&view, &decision, &delivered);
    let mut stage = stage_set(&decision, &ledger, &delivered.plan);
    let seeding = apply_seeds(&view, &decision, choices, &mut stage)?;
    let staged = sync::stage::stage_in_index(&decision.root, &stage.iter().cloned().collect::<Vec<_>>());
    let documents = documents_step(&decision, &stage, &staged);
    print_next(&view, &decision, seeding.as_ref(), stage, &staged, documents);
    let seeds_failed = seeding.as_ref().is_some_and(template::plan::Plan::has_errors);
    Ok(exit_code(
        delivered.plan.blocked.is_empty(),
        delivered.redelivered,
        seeds_failed,
    ))
}

/// The item of "next steps" about the documents. The checks run only when init staged something it wrote; when the
/// files could not be staged (the checks look at tracked files) or the seeds are left to another version, the commands
/// are only named.
fn documents_step(
    decision: &decide::Decision,
    stage: &BTreeSet<String>,
    staged: &Result<usize, String>,
) -> Option<Vec<String>> {
    match staged {
        Ok(0) => None,
        Err(_) => Some(documents::unchecked()),
        Ok(_) if matches!(decision.seeds, decide::Seeds::Defer) => Some(documents::unchecked()),
        Ok(_) => documents::step(&decision.root, stage),
    }
}

/// Says that init writes nothing in the harness repository itself. Returns the exit code (2).
fn refuse_harness_repository(root: &Path) -> i32 {
    eprintln!(
        "{}",
        msg!(
            "init.harness_repository",
            "{root} はハーネスのリポジトリ（届ける元）なので、init は何も書かない",
            root = root.display()
        )
    );
    2
}
