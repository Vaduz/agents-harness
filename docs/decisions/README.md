# 決定の記録 — なぜそうしたか

このリポジトリ（agents-harness）の決定を、意味空間ごとに残す場所。コードのコメントと文書は、Issue の番号ではなく、
ここの見出しを指す。置き場と 1 件の形、指し方の規則は
[docs/development.md / 決定の記録の保存先と 1 件の形式](../development.md#決定の記録の保存先と-1-件の形式)と
[docs/development.md / Issue 番号を書かずに決定を指す](../development.md#issue-番号を書かずに決定を指す)にある。

このリポジトリの外の読み手向けの前提: 「ユーザ」はこのリポジトリの持ち主を指し、Organizer と Worker はエージェントの役割の名前である。
「別のリポジトリ」と「派生リポジトリ」には、公開していないリポジトリが含まれる（名前は書かず、区別が要る所は「派生リポジトリ A」の
ように呼ぶ）。実測の値は、持ち主のマシンで測ったものである。

決定の中の agents-template は、seed の輸出元だったリポジトリで、最後の push（2026-10-04）の後に archive され、今は使わない。
seed はハーネスに同梱している（→ [docs/distribution.md / seed](../distribution.md#seed)）。

ファイルの名前は `<意味空間>.md`。空間は次の一覧にある。空間を足すときは、この一覧に 1 行足してからファイルを置く。

- architecture — package 化の全体の形・ロードマップ・配置・Rust の実行ファイル・CLI の名前
- hooks — hook の配線・session の hook・advisory
- guard — guard の判定・判定表・deny の文面
- doctor — 点検（doctor）と doctor-cases
- sync — sync・自動のバージョンアップ・バージョンの固定・導入・pin
- template — テンプレートの seed・template・init・install・ledger
- i18n — 訳・locales・言語の切り替え
- restart — restart・start・役割・セッション名
- delivery — 届けるファイルの一覧・書き換え・取り下げの一覧
- docs-checks — docs・markup・terms・claims・drift・adr・リンクの検査と文書の書き方
- search — 文書の節を問い合わせの語で探す harness doc-search
- checks — check --harness・commit 前の検査・git の hook
- release — release・tag・バージョン・CI・配布
- devtools — 開発の環境・開発用の道具・一時置き場
- languages — 言語ガード・lint・TypeScript の道具・node
- config — 設定ファイルとそのキー
- agent-rules — エージェント運用の原則・複数エージェントの運用・skill
- message — エージェントのセッションの間のメッセージ（harness message）
- tasks — Worker の担当（harness tasks）と、watch の担当の表示・知らせ
- events — watch が書く、構造を持つイベントの記録（clone の外の月ごとのファイル）と、それを集計する harness stats
- recall — hook が clone の外に保管するセッションの発言とコマンドと、それを探す harness recall
- schedule — 決まった時刻に watch が Organizer へ届ける依頼（設定の [[schedule.items]]）と、持ち主の承認（harness schedule）
- phases — 決まった時点（フェーズ）で、ハーネスが設定のコマンドを確認なしで回す仕組み（設定の [[phase.<フェーズ>]]・harness phases）
- tmp-clean — 担当が終わった Worker の clone の作業用のディレクトリ（tmp/claude-*）を、会話の id で決めて破棄する仕組み（harness tmp-clean・restart の --closed と --new）と、置き場の規則を役割文に入れる決定と、持ち主の決め方
- github-news — watch が GitHub の新しいコメントと review を Organizer へ知らせる仕組みと、このマシンのエージェントが書いた分の除き方
- records — clone の外の記録がどの clone のものか（claim）と、移した・作り直したリポジトリの記録を引き継ぐ・退避する harness records
