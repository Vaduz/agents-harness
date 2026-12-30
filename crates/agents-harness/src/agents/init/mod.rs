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
use crate::{config, delivery, msg, pin};

/// The description shown by `init --help`.
pub fn description() -> String {
    msg!(
        "init.help",
        "ハーネスをまだ入れていないリポジトリに、ハーネスを入れる。

    harness init [--target <clone>] [--language <ja|en>] [--version <tag>] [--dry]
    harness init [--target <clone>] [--language <ja|en>] --no-template [--version <tag>] [--dry]

mise で入れたハーネスの CLI から実行する。mise が要る。まだ bootstrap が無い clone でも実行できる。
何も書く前に、書く内容の全部を表示する。2 回目以降の実行は、差があるものだけを書く。

書くもの（出力のステップ 2〜5）:
- 設定ファイル .config/agent-harness.toml。無ければ、既定値を全行コメントで示す形で置く。[language] の repository の行だけは有効にする。あれば変えない。
- ハーネスのバージョンの固定（このリポジトリが使うバージョンの記録。.config/mise/conf.d/agents-harness.toml）。そのバージョンが入っていなければ mise install で入れる。入れられないときは、理由を表示して何も書かない。
- ハーネスのファイル（harness sync が固定したバージョンと一致させるファイル）。.claude/settings.json はハーネスが管理するキーだけを更新し、core.hooksPath をハーネスの git のフックに向ける。
- seed（最初に 1 回置き、その後はこのリポジトリが編集するファイル）。harness template apply と同じ判定で適用し、適用した記録を .config/agent-harness-template.toml に書く。

固定するバージョン:
- --version、この clone に記録した固定、最新の Release の順に決める。最新の Release は sync --to latest と同じく mise latest で調べ、ユーザの minimum_release_age に従う。
- 最新の Release が実行中のバージョンより新しいときは、それを mise で入れ、その init に続きを任せる。seed もそのバージョンのものになる。--dry は任せず、何も入れない。
- 最新の Release が実行中のバージョンより古いときは、バージョンを下げず、実行中のバージョンを固定する。
- 最新の Release を調べられない・入れられない・起動できないときは、実行中のバージョンを固定して続け、理由と、--version <tag> で指定できることを、ステップ 1 と「次にすること」の先頭に表示する（終了コードは変わらない）。
- 固定するバージョンが実行中のバージョンと違うとき（--version や記録した固定のとき）は seed を適用せず、固定したバージョンで適用するコマンドを「次にすること」に表示する。
- この clone の固定のファイル（.config/mise/conf.d/agents-harness.toml）に git の衝突のマーカーがあれば、--version や --dry を付けても何も書かず、直し方を表示して終了コード 1 で終わる。
- 前に配布した一覧のファイル（.agents/harness/harness-pin.toml）に衝突のマーカーがあるときも同じ。

言語（配布する文書・指示文・seed・設定ファイルのコメントの言語。設定の [language] repository）:
- --language、対象の clone の設定、既定値（en）の順に決める。画面の表示の言語では決めない。
- 設定ファイルは書き換えない。--language が設定ファイルの言語と違えば、何も書かずに止める。

前からあるファイル:
- ルートに README か LICENSE があれば、その seed は置かず、聞かずに残す。
- ほかのファイルで、テンプレートのどのバージョンとも一致しないもの（前からある AGENTS.md や .gitignore など）は、「基点が無い」と表示する。基点は、3 方向マージの基にする内容のこと。ターミナルから実行すると、ファイルごとに次の 3 つから選ぶ。ターミナルでないとき（CI・エージェント）は、聞かずに s にする。
    o 上書き: 元のファイルを <名前>.orig に残して、同梱のバージョンにする。.orig があれば <名前>.<日付>.orig、それもあれば <名前>.<日付>-2.orig にする。
    m マージ: 元のファイルを同じく残し、手元と同梱の両方にある行を基にしてマージする。衝突すれば手元は変えず、結果を tmp/<日付>-harness-seed-merge/ に出力する。
    s スキップ（何も入力しないときも）: 手元は変えず、同梱のバージョンを tmp/<日付>-harness-seed-merge/ に出力する。
    --dry では聞かず、ここで選ぶことになると表示する。
- 適用の記録があるリポジトリで、記録にあるのと別のバージョンと一致し、記録にあるバージョンを基点にできないファイルも、同じ 3 つから選ぶ。
- .gitignore が、ハーネスの置くフックの設定や指示文など（文書は含まない）を無視していると、何も書く前に、その行とファイルと直し方を表示する。ターミナルからの実行では、.gitignore を直してよいかを [y/N] で聞き、はいなら直し、無視されなくなったことを確認して続ける（直した .gitignore は stage も commit もしない）。ターミナルでないとき、はい以外を答えたとき、--dry では、直し方を表示して終了コード 1 で止まる。無視されたファイルを git add -f で追加することはしない。

書いた後:
- 置いた・書き換えた・消したファイルを、パスを指定して git add でステージする。commit はしない。適用できなかったファイル、.orig、ステージしていなかったほかの変更は対象にしない。git add が失敗したときは、実行する git add の行を「次にすること」に表示する。
- harness docs と harness markup を実行し（それぞれ 60 秒まで）、指摘があれば件数・直し方・確認を無効にする方法を「次にすること」に表示する。設定と終了コードは変えない。--dry のとき、実行できないとき、seed を固定したバージョンで適用するときは、コマンドの名前だけを表示する。

オプション:
    --target <clone>    対象の clone。省けば、実行したディレクトリの git のワーキングツリーの最上位（サブディレクトリからも実行できる）
    --language <ja|en>  リポジトリの言語
    --version <tag>     固定するバージョン
    --no-template       seed を適用しない
    --dry               1 バイトも書かず、同じ計画と、ステージするパスを表示する

出力:
- 1 決める・2 設定ファイル・3 バージョンの固定とインストール・4 ハーネスのファイルとフックの設定・5 seed・6 次にすること、のステップごとに見出しを出す。--dry では 1〜5 の見出しに「書かない」と付ける。
- 各項目の頭に ✓（することは無い）・→（書く）・?（ユーザが選ぶか確認する）・✗（問題）を付ける。
- 固定するバージョンの sync がハーネスのファイルを置き直すときは、その出力の前後に、sync の出力であることを示す行を出す。実行する順の一覧は、最後のステップ 6 の「次にすること」である。

終了コード:
    0  適用できなかったものが無い。--dry では、書くものが無い
    1  適用できないファイルがある（ほかは適用する）、固定したバージョンの sync が失敗した、または理由を表示して止めた。--dry では、書くものがある
    2  引数の誤り、またはハーネスのリポジトリ（何も書かない）
--dry は書くものがあると 1 で終わるので、`harness init --dry && harness init` とつなぐと 2 つ目は実行されない。

詳しくは、ハーネスのリポジトリの docs/install.md の「ハーネスのインストール」を参照。"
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
    // Before the version is decided: a conflicted pin reads as no pin, and the latest Release or the running version
    // would replace it without a word.
    if pin::files::has_conflict_mark(&root) {
        return Err(msg!(
            "init.pin_conflict",
            "バージョンの固定のファイル（{conf_d}）に衝突のマーカー（<<<<<<<）があるので、何も書かない。{ways}",
            conf_d = pin::CONF_D,
            ways = pin::files::conflict_ways(&root, pin::files::Marked::Pin)
        ));
    }
    if pin::files::record_has_conflict_mark(&root) {
        return Err(msg!(
            "init.record_conflict",
            "前に配布した一覧のファイル（{pin_file}）に衝突のマーカー（<<<<<<<）があるので、何も書かない。{ways}",
            pin_file = pin::PATH,
            ways = pin::files::conflict_ways(&root, pin::files::Marked::Record)
        ));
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
            "{root} はハーネスを配布する側のリポジトリなので、init は何も書かない",
            root = root.display()
        )
    );
    2
}
