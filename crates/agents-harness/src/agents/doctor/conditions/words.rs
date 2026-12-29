//! The words of a declaration that only docs/doctor.md#項目ごとの内容と詳細 shows: the value of an argument, the label of a
//! `Runtime` condition and the phrase of a `When` condition. They are closed sets, so that each has a text in every language of
//! the document.
//!
//! To add a word, add a variant with its `msg_in!` in the `match` of `text`, and the translation of that key to
//! `src/agents_harness/locales/en/messages.toml`. The compiler forces only the arm; a missing translation renders in
//! Japanese, and the test of `doc_lines` that reads the English lines of every item fails on it.

use crate::i18n::Lang;
use crate::msg_in;

/// What the argument of the reason of an exception stands for, shown as `<word>`. `None` is for a reason without an argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    None,
    Linter,
    Runner,
    Command,
    Version,
    Path,
    Process,
    InstallCommand,
    InstallSteps,
    Cause,
    Name,
    Refusal,
    Reason,
    Location,
    AddedStep,
    Tool,
}

impl Arg {
    pub fn text(self, lang: Lang) -> String {
        match self {
            Arg::None => String::new(),
            Arg::Linter => "linter".to_string(),
            Arg::Runner => "runner".to_string(),
            Arg::Command => msg_in!(lang, "doctor.doc.arg.command", "コマンド"),
            Arg::Version => msg_in!(lang, "doctor.doc.arg.version", "バージョン"),
            Arg::Path => msg_in!(lang, "doctor.doc.arg.path", "パス"),
            Arg::Process => msg_in!(lang, "doctor.doc.arg.process", "プロセス"),
            Arg::InstallCommand => msg_in!(lang, "doctor.doc.arg.install_command", "入れるコマンド"),
            Arg::InstallSteps => msg_in!(lang, "doctor.doc.arg.install_steps", "入れる手順"),
            Arg::Cause => msg_in!(lang, "doctor.doc.arg.cause", "原因"),
            Arg::Name => msg_in!(lang, "doctor.doc.arg.name", "名前"),
            Arg::Refusal => msg_in!(lang, "doctor.doc.arg.refusal", "拒否"),
            Arg::Reason => msg_in!(lang, "doctor.doc.arg.reason", "理由"),
            Arg::Location => msg_in!(lang, "doctor.doc.arg.location", "ディレクトリ"),
            Arg::AddedStep => msg_in!(lang, "doctor.doc.arg.added_step", "追加するステップ"),
            Arg::Tool => msg_in!(lang, "doctor.doc.arg.tool", "ツール"),
        }
    }
}

/// What the values of a `Runtime` condition are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    Command,
    Job,
    Linter,
    Script,
    Step,
    Workflow,
    Name,
    Language,
    Tool,
}

impl Label {
    pub fn text(self, lang: Lang) -> String {
        match self {
            Label::Command => "command".to_string(),
            Label::Job => "job".to_string(),
            Label::Linter => "linter".to_string(),
            Label::Script => "script".to_string(),
            Label::Step => "step".to_string(),
            Label::Workflow => "workflow".to_string(),
            Label::Name => msg_in!(lang, "doctor.doc.label.name", "名前"),
            Label::Language => msg_in!(lang, "doctor.doc.label.language", "言語"),
            Label::Tool => msg_in!(lang, "doctor.doc.label.tool", "ツール"),
        }
    }
}

/// When a clone has a `When` condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phrase {
    BundledChecker,
    EmptySteps,
    TemplateRecord,
    UsableHost,
    DeclinedConfig,
    SecretPassed,
}

impl Phrase {
    pub fn text(self, lang: Lang) -> String {
        match self {
            Phrase::BundledChecker => msg_in!(
                lang,
                "doctor.doc.when.bundled_checker",
                "[node.commands] に登録せず、同梱のチェッカーを実行する項目でだけ出る"
            ),
            Phrase::EmptySteps => msg_in!(lang, "doctor.doc.when.empty_steps", "steps が空の clone でだけ出る"),
            Phrase::TemplateRecord => msg_in!(
                lang,
                "doctor.doc.when.template_record",
                "テンプレートの記録がある clone でだけ出る"
            ),
            Phrase::UsableHost => msg_in!(
                lang,
                "doctor.doc.when.usable_host",
                "フックの設定があり、ホストを使える clone でだけ出る"
            ),
            Phrase::SecretPassed => msg_in!(
                lang,
                "doctor.doc.when.secret_passed",
                "secret を渡すステップがある clone でだけ出る"
            ),
            Phrase::DeclinedConfig => msg_in!(
                lang,
                "doctor.doc.when.declined_config",
                "設定の単位 config を断った clone でだけ出る"
            ),
        }
    }
}
