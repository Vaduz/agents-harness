//! The item table of doctor: the description of each item and the section of the document that describes its setup.

use crate::i18n::Lang;
use crate::msg_in;

/// One row of the item table (item id, the description shown on one line, the section of the document that describes
/// setup).
pub type Item = (&'static str, fn(Lang) -> String, &'static str);

/// Item id → (the description shown on one line, the section of the document that describes setup). This is the
/// authoritative source of the mapping between items and setup (the decision table matches it, and the document checks
/// match the existence of the sections). Each item also has a section in the document of the items that says what it
/// checks; a unit test of this file matches its heading and its severity and parent, and the rest of the section is fixed
/// by hand in the same commit as the item (→ docs/doctor.md#読み方).
pub const ITEMS: &[Item] = &[
    (
        "T01",
        |lang| msg_in!(lang, "doctor.item.t01", "作業・ログ・設定のディレクトリ"),
        "src/agents_harness/docs/layout.md#置き場ごとの中身",
    ),
    (
        "T02",
        |lang| msg_in!(lang, "doctor.item.t02", "設定ファイル（TOML）の読み込み"),
        "src/agents_harness/docs/configuration.md#キーの一覧はコードが正本",
    ),
    (
        "T03",
        |lang| msg_in!(lang, "doctor.item.t03", "doctor 自身の整合性"),
        "src/agents_harness/docs/checks.md#欄の値と項目の状態",
    ),
    (
        "T04",
        |lang| msg_in!(lang, "doctor.item.t04", "[node] checks の名前"),
        "src/agents_harness/README.md#検査器と-doctor-の項目",
    ),
    (
        "T05",
        |lang| msg_in!(lang, "doctor.item.t05", "チェッカーと package.fragment.json の整合性"),
        "src/agents_harness/docs/languages.md#道具の置き場は消される前提で書く",
    ),
    (
        "T06",
        |lang| msg_in!(lang, "doctor.item.t06", "文書の記法"),
        "src/agents_harness/docs/documentation.md#使ってよい記法は-6-つ",
    ),
    (
        "T07",
        |lang| msg_in!(lang, "doctor.item.t07", "文書の定期精査（指摘があっても失敗にしない）"),
        "src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ",
    ),
    (
        "T08",
        |lang| msg_in!(lang, "doctor.item.t08", "deny のメッセージに固有の値が無い"),
        "src/agents_harness/docs/hooks.md#deny-の文面に固有の値を書き戻さない",
    ),
    (
        "T09",
        |lang| msg_in!(lang, "doctor.item.t09", "配布する設定ファイルのコメントにある既定値"),
        "src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる",
    ),
    (
        "T10",
        |lang| msg_in!(lang, "doctor.item.t10", "ハーネスと派生リポジトリのファイルの境界"),
        "src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物",
    ),
    (
        "T12",
        |lang| msg_in!(lang, "doctor.item.t12", "機能のレジストリとこの clone の食い違い"),
        "src/agents_harness/docs/layout.md#置き場ごとの中身",
    ),
    (
        "T13",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.t13",
                "ハーネスのバージョンの遅れ（最新の Release との差）"
            )
        },
        "src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物",
    ),
    (
        "T14",
        |lang| msg_in!(lang, "doctor.item.t14", "直接起動するファイルの実行権限"),
        "src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける",
    ),
    (
        "T15",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.t15",
                "エージェント CLI（claude・codex）のバージョンの遅れ（最新の Release との差）"
            )
        },
        "src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く",
    ),
    (
        "T16",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.t16",
                "TMUX のソケットが、このセッションを起動した tmux サーバに接続できるか"
            )
        },
        "src/agents_harness/docs/sessions.md#再起動できないペイン",
    ),
    (
        "T17",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.t17",
                "harness という名前で実行されるのが、この clone の固定したバージョンか"
            )
        },
        "src/agents_harness/docs/sessions.md#バージョンアップの後の再起動",
    ),
    (
        "T18",
        |lang| msg_in!(lang, "doctor.item.t18", "ホストの記録の形式をハーネスが読み取れるか"),
        "src/agents_harness/docs/documentation.md#外の道具のふるまいは測った条件を添える",
    ),
    (
        "C12",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.c12",
                "commit 前のチェック（harness check と実行計画）"
            )
        },
        "src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない",
    ),
    (
        "C13",
        |lang| msg_in!(lang, "doctor.item.c13", "commit 前のチェックの実行計画の内容"),
        "src/agents_harness/docs/configuration.md#セッションと-commit-前の検査",
    ),
    (
        "C16",
        |lang| msg_in!(lang, "doctor.item.c16", "使っていない値の export"),
        "src/agents_harness/README.md#検査器と-doctor-の項目",
    ),
    (
        "C17",
        |lang| msg_in!(lang, "doctor.item.c17", "親子の循環参照"),
        "src/agents_harness/README.md#検査器と-doctor-の項目",
    ),
    (
        "C18",
        |lang| msg_in!(lang, "doctor.item.c18", "無効になった mock"),
        "src/agents_harness/README.md#検査器と-doctor-の項目",
    ),
    (
        "C19",
        |lang| msg_in!(lang, "doctor.item.c19", "宣言していない依存"),
        "src/agents_harness/README.md#検査器と-doctor-の項目",
    ),
    (
        "C21",
        |lang| msg_in!(lang, "doctor.item.c21", "文書のパス・アンカー・登録漏れ"),
        "src/agents_harness/docs/documentation.md#文書の検査は-4-本",
    ),
    (
        "C23",
        |lang| msg_in!(lang, "doctor.item.c23", "ADR の検出と採番"),
        "src/agents_harness/docs/documentation.md#文書の検査は-4-本",
    ),
    (
        "C24",
        |lang| msg_in!(lang, "doctor.item.c24", "一時ディレクトリをチェックの対象から外す"),
        "src/agents_harness/skills/tmp-workspace/SKILL.md#検査を-tmp-から外す",
    ),
    (
        "C25",
        |lang| msg_in!(lang, "doctor.item.c25", "宣言したツールとインストール済みのツール"),
        "src/agents_harness/docs/languages.md#判定は-1-か所",
    ),
    (
        "C30",
        |lang| msg_in!(lang, "doctor.item.c30", "チェックの結果と所要時間のログ"),
        "src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない",
    ),
    (
        "C31",
        |lang| msg_in!(lang, "doctor.item.c31", "ハーネスが必要とする CLI ツール"),
        "src/agents_harness/docs/layout.md#ハーネスが要る-cli-の道具は-mise-の-confd-に置く",
    ),
    (
        "C32",
        |lang| msg_in!(lang, "doctor.item.c32", "拡張子で決まる linter"),
        "src/agents_harness/docs/languages.md#拡張子から-linter-を決める",
    ),
    (
        "C33",
        |lang| msg_in!(lang, "doctor.item.c33", "表示の言語と設定の言語"),
        "src/agents_harness/docs/configuration.md#表示の言語は環境と設定で決める",
    ),
    (
        "C34",
        |lang| msg_in!(lang, "doctor.item.c34", "テストのカバレッジ"),
        "src/agents_harness/docs/languages.md#テストのカバレッジ",
    ),
    (
        "C35",
        |lang| msg_in!(lang, "doctor.item.c35", "コードの大きさのチェック"),
        "src/agents_harness/docs/languages.md#コードの大きさの検査",
    ),
    (
        "GH",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.gh",
                "リポジトリの Dependabot alerts と security updates"
            )
        },
        "src/agents_harness/docs/configuration.md#言語と-github-と文書",
    ),
    (
        "GH-token",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.gh_token",
                "CI でハーネスを導入するステップの token（MISE_GITHUB_TOKEN）"
            )
        },
        "src/agents_harness/docs/configuration.md#言語と-github-と文書",
    ),
    (
        "C01",
        |lang| msg_in!(lang, "doctor.item.c01", "共通の指示のエントリーポイント"),
        "src/agents_harness/docs/layout.md#ホストごとの入口",
    ),
    (
        "C02",
        |lang| msg_in!(lang, "doctor.item.c02", "hook と skill の実体共有"),
        "src/agents_harness/docs/layout.md#ホストごとの入口",
    ),
    (
        "C03",
        |lang| msg_in!(lang, "doctor.item.c03", "skill の frontmatter"),
        "src/agents_harness/docs/layout.md#skill-の置き方",
    ),
    (
        "C04-claude",
        |lang| msg_in!(lang, "doctor.item.c04_claude", "PreToolUse のフックの設定 (Claude)"),
        "src/agents_harness/hooks/README.md#配線",
    ),
    (
        "C04-codex",
        |lang| msg_in!(lang, "doctor.item.c04_codex", "PreToolUse のフックの設定 (Codex)"),
        "src/agents_harness/hooks/README.md#配線",
    ),
    (
        "C05",
        |lang| msg_in!(lang, "doctor.item.c05", "Git の誤操作を、実行せずに判定できるか"),
        "src/agents_harness/docs/hooks.md#判定は固有の値を持たずそのまま持っていける",
    ),
    (
        "C06",
        |lang| msg_in!(lang, "doctor.item.c06", "コストがかかる操作と公開する操作の制限"),
        "src/agents_harness/docs/configuration.md#止める側と止めない側",
    ),
    (
        "C07",
        |lang| msg_in!(lang, "doctor.item.c07", "guard 自体の回帰テスト"),
        "src/agents_harness/docs/hooks.md#guard-の判定表を回す",
    ),
    (
        "C08",
        |lang| msg_in!(lang, "doctor.item.c08", "自動整形の設定"),
        "src/agents_harness/hooks/README.md#止めない側posttooluse--userpromptsubmit--sessionstart--stop",
    ),
    (
        "C09",
        |lang| msg_in!(lang, "doctor.item.c09", "セッションごとの編集の記録"),
        "src/agents_harness/hooks/README.md#止めない側posttooluse--userpromptsubmit--sessionstart--stop",
    ),
    (
        "C10",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.c10",
                "終了時に自分が編集したファイルだけをチェックする"
            )
        },
        "src/agents_harness/hooks/README.md#止めない側posttooluse--userpromptsubmit--sessionstart--stop",
    ),
    (
        "C11",
        |lang| msg_in!(lang, "doctor.item.c11", "開始時の通知と送り先の識別"),
        "src/agents_harness/hooks/README.md#止めない側posttooluse--userpromptsubmit--sessionstart--stop",
    ),
    (
        "H01",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.h01",
                "Claude Code が .env の読み取り拒否を守る（--with-ai）"
            )
        },
        "src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す",
    ),
    (
        "H02",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.h02",
                "Claude Code が次の指示の候補を出さない（--with-ai）"
            )
        },
        "src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す",
    ),
    (
        "H03",
        |lang| msg_in!(lang, "doctor.item.h03", "Codex が AGENTS.md を読む（--with-ai）"),
        "src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す",
    ),
    (
        "H04",
        |lang| {
            msg_in!(
                lang,
                "doctor.item.h04",
                "Claude Code が guard を呼び出し、判定に従う（--with-ai）"
            )
        },
        "src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す",
    ),
];

/// The description of an item.
pub fn item_name(id: &str) -> String {
    item_name_in(crate::i18n::language::current(), id)
}

/// `item_name` in a given language.
pub fn item_name_in(lang: Lang, id: &str) -> String {
    ITEMS
        .iter()
        .find(|(ident, _, _)| *ident == id)
        .map_or_else(String::new, |(_, name, _)| name(lang))
}

/// The setup section of an item.
pub fn item_setup(id: &str) -> Option<&'static str> {
    ITEMS
        .iter()
        .find(|(ident, _, _)| *ident == id)
        .map(|(_, _, setup)| *setup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::doctor::tree::{item_parent, item_severity};
    use crate::agents::doctor::words::severity_word_in;

    /// One item as the document of the items has to describe it (→ docs/doctor.md#読み方): the id and the name of its
    /// heading, and the line that gives the severity and the parent.
    struct Described {
        id: String,
        name: String,
        placement: String,
    }

    /// The documents of the items, with the language of their headings and placement lines.
    const DOCUMENTS: [(Lang, &str); 2] = [(Lang::Ja, "docs/doctor.md"), (Lang::En, "docs/en/doctor.md")];

    /// The line that gives the severity and the parent of an item in the document of `lang`.
    fn placement(lang: Lang, severity: u8, parent: Option<&str>) -> String {
        let word = severity_word_in(lang, severity);
        match lang {
            Lang::Ja => format!(
                "- 位置づけ: 重要度 {severity}（{word}）、親 {}",
                parent.unwrap_or("なし")
            ),
            Lang::En => format!(
                "- Placement: severity {severity} ({word}), parent {}",
                parent.unwrap_or("none")
            ),
        }
    }

    /// The description of the item `id` from `ITEMS` and `TREE`.
    fn described(lang: Lang, id: &str) -> Described {
        Described {
            id: id.to_string(),
            name: item_name_in(lang, id),
            placement: placement(lang, item_severity(id).unwrap_or(0), item_parent(id)),
        }
    }

    /// What is wrong with `doc` against `items`: a section that is not an item, an id with two sections, an item with no
    /// section, a heading with another name, and a placement line that is missing or differs. A section is a `###` heading
    /// and ends at the next heading of any depth; its placement line is the first line that starts as the expected one does.
    fn doc_problems(doc: &str, items: &[Described]) -> Vec<String> {
        let prefix = items
            .first()
            .and_then(|item| item.placement.split_once(':'))
            .map_or_else(String::new, |(word, _)| format!("{word}:"));
        let mut sections: Vec<(String, String, Option<String>)> = Vec::new();
        let mut open = false;
        for line in doc.lines() {
            if let Some(heading) = line.strip_prefix("### ") {
                let (id, name) = heading.split_once(' ').unwrap_or((heading, ""));
                sections.push((id.to_string(), name.to_string(), None));
                open = true;
            } else if line.starts_with('#') {
                open = false;
            } else if open
                && line.starts_with(&prefix)
                && let Some(last) = sections.last_mut()
                && last.2.is_none()
            {
                last.2 = Some(line.to_string());
            }
        }
        let mut problems = Vec::new();
        for (at, (id, name, placement)) in sections.iter().enumerate() {
            let Some(item) = items.iter().find(|item| item.id == *id) else {
                problems.push(format!("{id} is not an item"));
                continue;
            };
            if sections[..at].iter().any(|(known, _, _)| known == id) {
                problems.push(format!("{id} has two sections"));
                continue;
            }
            if *name != item.name {
                problems.push(format!("{id} is named \"{name}\", ITEMS has \"{}\"", item.name));
            }
            match placement {
                None => problems.push(format!("{id} has no placement line")),
                Some(found) if *found != item.placement => {
                    problems.push(format!("{id} has \"{found}\", expected \"{}\"", item.placement));
                }
                Some(_) => {}
            }
        }
        for item in items {
            if !sections.iter().any(|(id, _, _)| *id == item.id) {
                problems.push(format!("{} has no section", item.id));
            }
        }
        problems
    }

    // Passing example: each document of the items has one section for every item of `ITEMS`, with the name of `ITEMS` and the
    // severity and the parent of `TREE` in its language, and no section for anything else (→ docs/doctor.md#読み方). Adding an
    // item, removing one, or changing its name, severity, or parent without fixing both documents stops here, before the
    // commit. What the documents say about the cells and the states of an item is not matched (it is prose); that part is fixed
    // by hand in the same commit.
    #[test]
    fn doctor_documents_match_items_and_tree() {
        for (lang, output) in DOCUMENTS {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join(output);
            let doc = std::fs::read_to_string(&path).expect(output);
            let items: Vec<Described> = ITEMS.iter().map(|(id, _, _)| described(lang, id)).collect();
            assert_eq!(
                doc_problems(&doc, &items),
                Vec::<String>::new(),
                "make the `### <id> <name>` headings and placement lines of {output} match ITEMS and TREE"
            );
        }
    }

    // Failing example: an item that has a section in the Japanese document and none in the English one is named.
    #[test]
    fn an_item_without_an_english_section_is_caught() {
        let items: Vec<Described> = ["T01", "T02"].iter().map(|id| described(Lang::En, id)).collect();
        let only = format!("### T01 {}\n\n{}\n", items[0].name, items[0].placement);
        assert_eq!(doc_problems(&only, &items), ["T02 has no section"]);
    }

    // Failing examples: each kind of mistake is caught, and a document that agrees gives none.
    #[test]
    fn doctor_document_mistakes_are_caught() {
        let item = |id: &str, name: &str, severity: u8, parent: Option<&str>| Described {
            id: id.to_string(),
            name: name.to_string(),
            placement: format!(
                "- 位置づけ: 重要度 {severity}（{}）、親 {}",
                severity_word_in(Lang::Ja, severity),
                parent.unwrap_or("なし")
            ),
        };
        let items = [item("A", "first", 1, None), item("B", "second", 3, Some("A"))];
        let section = |id: &str, name: &str, placement: &str| format!("### {id} {name}\n\n{placement}\n- 内容: x\n\n");
        let good_a = section("A", "first", "- 位置づけ: 重要度 1（必須）、親 なし");
        let good_b = section("B", "second", "- 位置づけ: 重要度 3（中）、親 A");
        let doc = |parts: &[&str]| format!("# 題\n\n## 群\n\n{}", parts.concat());
        assert_eq!(doc_problems(&doc(&[&good_a, &good_b]), &items), Vec::<String>::new());
        // An item that was added (no section) and an item that was removed (a section that is not an item).
        assert_eq!(doc_problems(&doc(&[&good_a]), &items), ["B has no section"]);
        let extra = section("C", "third", "- 位置づけ: 重要度 2（高）、親 なし");
        assert_eq!(
            doc_problems(&doc(&[&good_a, &good_b, &extra]), &items),
            ["C is not an item"]
        );
        // A repeated section, another name, another severity, another parent, and a section without the placement line.
        assert_eq!(
            doc_problems(&doc(&[&good_a, &good_a, &good_b]), &items),
            ["A has two sections"]
        );
        let renamed = section("A", "other", "- 位置づけ: 重要度 1（必須）、親 なし");
        assert_eq!(
            doc_problems(&doc(&[&renamed, &good_b]), &items),
            ["A is named \"other\", ITEMS has \"first\""]
        );
        let heavier = section("B", "second", "- 位置づけ: 重要度 2（高）、親 A");
        assert_eq!(
            doc_problems(&doc(&[&good_a, &heavier]), &items),
            ["B has \"- 位置づけ: 重要度 2（高）、親 A\", expected \"- 位置づけ: 重要度 3（中）、親 A\""]
        );
        let orphan = section("B", "second", "- 位置づけ: 重要度 3（中）、親 なし");
        assert_eq!(doc_problems(&doc(&[&good_a, &orphan]), &items).len(), 1);
        let bare = "### B second\n\n- 内容: x\n\n";
        assert_eq!(
            doc_problems(&doc(&[&good_a, bare]), &items),
            ["B has no placement line"]
        );
        // The placement line of the next section is not taken for this one, and one below a heading of another depth is not
        // taken for the section above it.
        let cut = "### B second\n\n## 次の群\n\n- 位置づけ: 重要度 3（中）、親 A\n";
        assert_eq!(doc_problems(&doc(&[&good_a, cut]), &items), ["B has no placement line"]);
    }
}
