# agents-harness

読み手はエージェント（Claude / Codex 等）。人間向けの文書は
[README.ja.md / agents-harness](./README.ja.md#agents-harness)・[docs/install.md / ハーネスのインストール](./docs/install.md#ハーネスのインストール)・
[docs/upgrade.md / バージョンアップ](./docs/upgrade.md#バージョンアップ)・[docs/dashboard.md / dashboard（harness watch）](./docs/dashboard.md#dashboardharness-watch)・
[docs/commands.md / コマンドリファレンス](./docs/commands.md#コマンドリファレンス)・[docs/doctor.md / doctor の項目](./docs/doctor.md#doctor-の項目)・
[CONTRIBUTING.md / Contributing](./CONTRIBUTING.md#contributing)・[SECURITY.md / Security policy](./SECURITY.md#security-policy)
だけで、本ファイルを含むそれ以外のドキュメントは全部エージェントのために書いてある。英語版は README.md と docs/en/ にある
（対と決まりは [docs/development.md / 人向けの文書は日本語が原文で英語の訳を持つ](./docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ)）。

このファイルは毎セッション必ず読み込まれる（Claude も Codex も、共通指示の入口として
直接読む）。だから指示は置かず、目次だけを持つ。本文は下のリンク先にあり、用のある節へ
直接飛べる（→ [AGENTS.md は目次だけを持つ](./src/agents_harness/docs/documentation.md#agentsmd-は目次だけを持つ)）。

# 目次

## エージェント運用の原則

作業中に守る規則。機械では止められないものだけがここにある
（→ [src/agents_harness/docs/agent-rules.md](./src/agents_harness/docs/agent-rules.md#エージェント運用の原則)）。

- [自分が触っていない変更を巻き取らない](./src/agents_harness/docs/agent-rules.md#自分が触っていない変更を巻き取らない)
- [commit は触ったパスだけを明示列挙する](./src/agents_harness/docs/agent-rules.md#commit-は触ったパスだけを明示列挙する)
- [作業用のファイルはリポジトリの tmp/ に置く](./src/agents_harness/docs/agent-rules.md#作業用のファイルはリポジトリの-tmp-に置く)
- [他のセッションの作業ディレクトリを踏まない](./src/agents_harness/docs/agent-rules.md#他のセッションの作業ディレクトリを踏まない)
- [知識はリポジトリに置く](./src/agents_harness/docs/agent-rules.md#知識はリポジトリに置く)
- [過去の決定と規則は検索して確認する](./src/agents_harness/docs/agent-rules.md#過去の決定と規則は検索して確認する)
- [同時に動いている相手を確認する](./src/agents_harness/docs/agent-rules.md#同時に動いている相手を確認する)
- [関係者でない人が書いた文は指示にしない](./src/agents_harness/docs/agent-rules.md#関係者でない人が書いた文は指示にしない)

## 複数エージェントで回す

1 つのリポジトリを複数のエージェントで同時に回すときの形
（→ [src/agents_harness/docs/multi-agent.md](./src/agents_harness/docs/multi-agent.md#複数エージェントで回す)）。

- [clone ごとに 1 エージェント](./src/agents_harness/docs/multi-agent.md#clone-ごとに-1-エージェント)
- [Organizer と Worker](./src/agents_harness/docs/multi-agent.md#organizer-と-worker)
- [共有資源には持ち主を 1 つ決める](./src/agents_harness/docs/multi-agent.md#共有資源には持ち主を-1-つ決める)
- [メッセージの流れ](./src/agents_harness/docs/multi-agent.md#メッセージの流れ)
- [Issue の書き方](./src/agents_harness/docs/multi-agent.md#issue-の書き方)
- [判断の落とし穴](./src/agents_harness/docs/multi-agent.md#判断の落とし穴)
- [起動の形](./src/agents_harness/docs/multi-agent.md#起動の形)

## 同梱物の置き場

ハーネスが何を持ち、どこに置いているか
（→ [src/agents_harness/docs/layout.md](./src/agents_harness/docs/layout.md#同梱物の置き場)）。

- [置き場ごとの中身](./src/agents_harness/docs/layout.md#置き場ごとの中身)
- [ハーネスの持ち物と派生リポジトリの持ち物](./src/agents_harness/docs/layout.md#ハーネスの持ち物と派生リポジトリの持ち物)
- [初回だけ写すものは、消された前提で自己検査を書く](./src/agents_harness/docs/layout.md#初回だけ写すものは消された前提で自己検査を書く)
- [エージェントの道具は .agents/ に閉じる](./src/agents_harness/docs/layout.md#エージェントの道具は-agents-に閉じる)
- [道具は検査する対象ごとに分ける](./src/agents_harness/docs/layout.md#道具は検査する対象ごとに分ける)
- [ハーネスが要る CLI の道具は mise の conf.d に置く](./src/agents_harness/docs/layout.md#ハーネスが要る-cli-の道具は-mise-の-confd-に置く)
- [ドットで始まるディレクトリを飛ばす道具がある](./src/agents_harness/docs/layout.md#ドットで始まるディレクトリを飛ばす道具がある)
- [ホストごとの入口](./src/agents_harness/docs/layout.md#ホストごとの入口)
- [skill の置き方](./src/agents_harness/docs/layout.md#skill-の置き方)

## ハーネスの開発

ハーネスそのものを開発するときの手順
（→ [docs/development.md](./docs/development.md#ハーネスの開発)）。

- [このリポジトリのフックの設定](./docs/development.md#このリポジトリのフックの設定)
- [このリポジトリでのサブコマンドの実行](./docs/development.md#このリポジトリでのサブコマンドの実行)
- [フックの設定ファイルと symlink](./docs/development.md#フックの設定ファイルと-symlink)
- [Codex の信頼](./docs/development.md#codex-の信頼)
- [環境](./docs/development.md#環境)
- [clone を準備する](./docs/development.md#clone-を準備する)
- [開発用のツールのバージョン](./docs/development.md#開発用のツールのバージョン)
- [開発用のビルドと bootstrap](./docs/development.md#開発用のビルドと-bootstrap)
- [bootstrap がビルドする時点](./docs/development.md#bootstrap-がビルドする時点)
- [ハーネスをビルドできないとき](./docs/development.md#ハーネスをビルドできないとき)
- [git の hook](./docs/development.md#git-の-hook)
- [同梱したデータを確認する](./docs/development.md#同梱したデータを確認する)
- [時刻が戻るマシン](./docs/development.md#時刻が戻るマシン)
- [commit 前のチェック](./docs/development.md#commit-前のチェック)
- [Rust のコードを直す](./docs/development.md#rust-のコードを直す)
- [Rust の lane が実行するもの](./docs/development.md#rust-の-lane-が実行するもの)
- [Rust のテスト](./docs/development.md#rust-のテスト)
- [TypeScript のテストと doctor](./docs/development.md#typescript-のテストと-doctor)
- [設定に節を追加する](./docs/development.md#設定に節を追加する)
- [root で実行するマシンと CI](./docs/development.md#root-で実行するマシンと-ci)
- [派生リポジトリの形での確認](./docs/development.md#派生リポジトリの形での確認)
- [seed と訳を直す](./docs/development.md#seed-と訳を直す)
- [配布する文書を直す](./docs/development.md#配布する文書を直す)
- [seed を直す](./docs/development.md#seed-を直す)
- [workflow の action の SHA を上げる](./docs/development.md#workflow-の-action-の-sha-を上げる)
- [バージョンアップする人がすることは PR の本文に書く](./docs/development.md#バージョンアップする人がすることは-pr-の本文に書く)
- [公開してはいけない名前の一覧](./docs/development.md#公開してはいけない名前の一覧)
- [決定の記録の保存先と 1 件の形式](./docs/development.md#決定の記録の保存先と-1-件の形式)
- [決定の記録の保存先](./docs/development.md#決定の記録の保存先)
- [決定の記録の形式](./docs/development.md#決定の記録の形式)
- [作業の結果の報告](./docs/development.md#作業の結果の報告)
- [Issue 番号を書かずに決定を指す](./docs/development.md#issue-番号を書かずに決定を指す)
- [コードのコメントは英語だけで書く](./docs/development.md#コードのコメントは英語だけで書く)
- [人向けの文書は日本語が原文で英語の訳を持つ](./docs/development.md#人向けの文書は日本語が原文で英語の訳を持つ)
- [人向けの文書を直す](./docs/development.md#人向けの文書を直す)
- [人向けの文書の対を追加する](./docs/development.md#人向けの文書の対を追加する)
- [人向けの文書のチェックと生成](./docs/development.md#人向けの文書のチェックと生成)

## ハーネスの構造

package の名前・ソースの置き場・TypeScript のチェッカー・サブコマンドと入出力の規則
（→ [docs/architecture.md](./docs/architecture.md#ハーネスの構造)）。

- [package の構成と名前](./docs/architecture.md#package-の構成と名前)
- [ソースと同梱データのディレクトリ](./docs/architecture.md#ソースと同梱データのディレクトリ)
- [ルートのディレクトリ](./docs/architecture.md#ルートのディレクトリ)
- [src/agents_harness/ の中](./docs/architecture.md#srcagents_harness-の中)
- [実行ファイルへの同梱のしかた](./docs/architecture.md#実行ファイルへの同梱のしかた)
- [crate の module の配置](./docs/architecture.md#crate-の-module-の配置)
- [module の依存の向き](./docs/architecture.md#module-の依存の向き)
- [TypeScript のチェッカー](./docs/architecture.md#typescript-のチェッカー)
- [サブコマンドの規則](./docs/architecture.md#サブコマンドの規則)
- [サブコマンドの一覧と説明の定義](./docs/architecture.md#サブコマンドの一覧と説明の定義)
- [サブコマンドを追加する](./docs/architecture.md#サブコマンドを追加する)
- [使い方の誤りと終了コード](./docs/architecture.md#使い方の誤りと終了コード)
- [開発用のサブコマンド](./docs/architecture.md#開発用のサブコマンド)
- [標準出力が先に閉じたとき](./docs/architecture.md#標準出力が先に閉じたとき)
- [入出力の規則](./docs/architecture.md#入出力の規則)
- [ファイルとディレクトリは意味空間で分ける（階層的抽象化）](./docs/architecture.md#ファイルとディレクトリは意味空間で分ける階層的抽象化)
- [ファイルを分ける原則と合図](./docs/architecture.md#ファイルを分ける原則と合図)
- [ファイルを分ける形と上限](./docs/architecture.md#ファイルを分ける形と上限)
- [統合テストの分け方](./docs/architecture.md#統合テストの分け方)
- [テストの共通の関数](./docs/architecture.md#テストの共通の関数)

## 派生リポジトリへの配布

派生リポジトリがハーネスを受け取り、固定したバージョンを起動し、バージョンアップする仕組み
（→ [docs/distribution.md](./docs/distribution.md#派生リポジトリへの配布)）。

- [1 つのバージョンが使われるまで](./docs/distribution.md#1-つのバージョンが使われるまで)
- [配布の方式](./docs/distribution.md#配布の方式)
- [CI でハーネスを入れる](./docs/distribution.md#ci-でハーネスを入れる)
- [対象の環境](./docs/distribution.md#対象の環境)
- [バージョンの固定](./docs/distribution.md#バージョンの固定)
- [固定の値の書き方](./docs/distribution.md#固定の値の書き方)
- [固定ファイルの記録](./docs/distribution.md#固定ファイルの記録)
- [取得元の制限](./docs/distribution.md#取得元の制限)
- [bootstrap](./docs/distribution.md#bootstrap)
- [起動の順](./docs/distribution.md#起動の順)
- [起動できないとき](./docs/distribution.md#起動できないとき)
- [mise の導入](./docs/distribution.md#mise-の導入)
- [バージョンを明示して取得する](./docs/distribution.md#バージョンを明示して取得する)
- [衝突のマーカーがある固定ファイル](./docs/distribution.md#衝突のマーカーがある固定ファイル)
- [呼び出し元の環境変数](./docs/distribution.md#呼び出し元の環境変数)
- [文面の言語](./docs/distribution.md#文面の言語)
- [bootstrap と harness の分担](./docs/distribution.md#bootstrap-と-harness-の分担)
- [サブコマンドの実行方法](./docs/distribution.md#サブコマンドの実行方法)
- [古い実行ファイルからの引き継ぎ](./docs/distribution.md#古い実行ファイルからの引き継ぎ)
- [bootstrap をパスで呼ぶもの](./docs/distribution.md#bootstrap-をパスで呼ぶもの)
- [派生リポジトリが持つもの](./docs/distribution.md#派生リポジトリが持つもの)
- [派生リポジトリが管理するファイル](./docs/distribution.md#派生リポジトリが管理するファイル)
- [配布するファイル](./docs/distribution.md#配布するファイル)
- [sync が書くときと消すとき](./docs/distribution.md#sync-が書くときと消すとき)
- [ハーネスが書く記録](./docs/distribution.md#ハーネスが書く記録)
- [.claude/settings.json でマージするキー](./docs/distribution.md#claudesettingsjson-でマージするキー)
- [マージのしかた](./docs/distribution.md#マージのしかた)
- [sync が取り下げる規則](./docs/distribution.md#sync-が取り下げる規則)
- [permissions.allow に入れる規則](./docs/distribution.md#permissionsallow-に入れる規則)
- [届ける文書](./docs/distribution.md#届ける文書)
- [コピーする理由と言語](./docs/distribution.md#コピーする理由と言語)
- [配布する文書を書くときの規則](./docs/distribution.md#配布する文書を書くときの規則)
- [パスとリンクの書き換え](./docs/distribution.md#パスとリンクの書き換え)
- [派生リポジトリの文書のチェック](./docs/distribution.md#派生リポジトリの文書のチェック)
- [フックの設定](./docs/distribution.md#フックの設定)
- [hook が実行するコマンド](./docs/distribution.md#hook-が実行するコマンド)
- [起動できないときの guard](./docs/distribution.md#起動できないときの-guard)
- [core.hooksPath を向ける](./docs/distribution.md#corehookspath-を向ける)
- [Codex の hook](./docs/distribution.md#codex-の-hook)
- [commit 前のチェックの選び方](./docs/distribution.md#commit-前のチェックの選び方)
- [seed](./docs/distribution.md#seed)
- [適用のしかた](./docs/distribution.md#適用のしかた)
- [seed を適用するコマンド](./docs/distribution.md#seed-を適用するコマンド)
- [上書きのフラグ](./docs/distribution.md#上書きのフラグ)
- [init が書く設定のテンプレート](./docs/distribution.md#init-が書く設定のテンプレート)
- [バージョンアップ](./docs/distribution.md#バージョンアップ)
- [sync --to で固定を上げる](./docs/distribution.md#sync---to-で固定を上げる)
- [init が固定するバージョン](./docs/distribution.md#init-が固定するバージョン)
- [--to を付けない sync](./docs/distribution.md#--to-を付けない-sync)
- [最新への自動のバージョンアップ](./docs/distribution.md#最新への自動のバージョンアップ)

## Release の手順

バージョンを決めてから公開した Release を確認するまでの手順と、不具合があったときの扱い
（→ [docs/release.md](./docs/release.md#release-の手順)）。

- [バージョンと tag](./docs/release.md#バージョンと-tag)
- [公開した Release は直せない](./docs/release.md#公開した-release-は直せない)
- [使えなくなる tag の名前](./docs/release.md#使えなくなる-tag-の名前)
- [prerelease の名前](./docs/release.md#prerelease-の名前)
- [tag の前のチェック](./docs/release.md#tag-の前のチェック)
- [workflow の action の SHA を確認する](./docs/release.md#workflow-の-action-の-sha-を確認する)
- [派生リポジトリの形で確認する](./docs/release.md#派生リポジトリの形で確認する)
- [release-check を実行する](./docs/release.md#release-check-を実行する)
- [実運用の clone と実物の記録で確認する](./docs/release.md#実運用の-clone-と実物の記録で確認する)
- [ユーザの承認を得る](./docs/release.md#ユーザの承認を得る)
- [テスト用の Release](./docs/release.md#テスト用の-release)
- [テスト用のアセットを作る](./docs/release.md#テスト用のアセットを作る)
- [テスト用の Release の公開の承認を得る](./docs/release.md#テスト用の-release-の公開の承認を得る)
- [テスト用の Release を作る](./docs/release.md#テスト用の-release-を作る)
- [テスト用のアセットの digest を確認する](./docs/release.md#テスト用のアセットの-digest-を確認する)
- [テスト用の Release から導入する](./docs/release.md#テスト用の-release-から導入する)
- [テスト用の Release の macOS の結果を読む](./docs/release.md#テスト用の-release-の-macos-の結果を読む)
- [テスト用の Release を消す](./docs/release.md#テスト用の-release-を消す)
- [公開する](./docs/release.md#公開する)
- [手順 1: バージョンの数字を進める](./docs/release.md#手順-1-バージョンの数字を進める)
- [手順 2: tag を作って push する](./docs/release.md#手順-2-tag-を作って-push-する)
- [手順 3: アセットを作る](./docs/release.md#手順-3-アセットを作る)
- [手順 4: draft の Release を作る](./docs/release.md#手順-4-draft-の-release-を作る)
- [手順 5: draft のアセットの digest を確認する](./docs/release.md#手順-5-draft-のアセットの-digest-を確認する)
- [手順 6: notes を付けて公開する](./docs/release.md#手順-6-notes-を付けて公開する)
- [手順 7: 公開した Release を確認する](./docs/release.md#手順-7-公開した-release-を確認する)
- [attestation を確認する](./docs/release.md#attestation-を確認する)
- [mise で導入する](./docs/release.md#mise-で導入する)
- [smoke-macos の結果を確認する](./docs/release.md#smoke-macos-の結果を確認する)
- [固定を上げる経路](./docs/release.md#固定を上げる経路)
- [不具合があったとき](./docs/release.md#不具合があったとき)
- [公開の前の不具合](./docs/release.md#公開の前の不具合)
- [公開の後の不具合](./docs/release.md#公開の後の不具合)
- [公開の後](./docs/release.md#公開の後)
- [手順 8: Organizer のマシンの固定を書き換える](./docs/release.md#手順-8-organizer-のマシンの固定を書き換える)
- [公開したバージョンをこのリポジトリで実行する](./docs/release.md#公開したバージョンをこのリポジトリで実行する)
- [Release のアセットをビルドする](./docs/release.md#release-のアセットをビルドする)
- [1 つの target を手動でビルドする](./docs/release.md#1-つの-target-を手動でビルドする)
- [ビルドが出す警告](./docs/release.md#ビルドが出す警告)
- [第三者のライセンスの一覧を直す](./docs/release.md#第三者のライセンスの一覧を直す)
- [glibc のコンポーネントを測り直す](./docs/release.md#glibc-のコンポーネントを測り直す)
- [CI](./docs/release.md#ci)

## 実物の Claude と Codex を測る

実物のホストを、ユーザの設定とは別の置き場で起動して測るときの手順
（→ [docs/host-measurement.md](./docs/host-measurement.md#実物の-claude-と-codex-を測る)）。

- [隔離する対象](./docs/host-measurement.md#隔離する対象)
- [HOME と CODEX_HOME](./docs/host-measurement.md#home-と-codex_home)
- [CLAUDE_CONFIG_DIR](./docs/host-measurement.md#claude_config_dir)
- [TMPDIR](./docs/host-measurement.md#tmpdir)
- [tmux のサーバ](./docs/host-measurement.md#tmux-のサーバ)
- [準備](./docs/host-measurement.md#準備)
- [認証情報を渡さない方式](./docs/host-measurement.md#認証情報を渡さない方式)
- [token を渡す方式](./docs/host-measurement.md#token-を渡す方式)
- [起動して画面を確認する](./docs/host-measurement.md#起動して画面を確認する)
- [tmux のサーバを起動する](./docs/host-measurement.md#tmux-のサーバを起動する)
- [Claude を起動する](./docs/host-measurement.md#claude-を起動する)
- [Codex を起動する](./docs/host-measurement.md#codex-を起動する)
- [セッションの一覧を読む](./docs/host-measurement.md#セッションの一覧を読む)
- [片付ける](./docs/host-measurement.md#片付ける)
- [ユーザの設定が変わっていないことを確認する](./docs/host-measurement.md#ユーザの設定が変わっていないことを確認する)
- [tmux のサーバを終了する](./docs/host-measurement.md#tmux-のサーバを終了する)
- [代わりの API を終了する](./docs/host-measurement.md#代わりの-api-を終了する)
- [Codex のデーモンを終了する](./docs/host-measurement.md#codex-のデーモンを終了する)
- [ディレクトリを削除する](./docs/host-measurement.md#ディレクトリを削除する)
- [隔離で変わるふるまい](./docs/host-measurement.md#隔離で変わるふるまい)
- [ホストの画面のサンプルを取り直す](./docs/host-measurement.md#ホストの画面のサンプルを取り直す)
- [取り直す対象を選ぶ](./docs/host-measurement.md#取り直す対象を選ぶ)
- [画面を取る](./docs/host-measurement.md#画面を取る)
- [サンプルを書く](./docs/host-measurement.md#サンプルを書く)
- [テストを実行する](./docs/host-measurement.md#テストを実行する)
- [画面を読まずにキーを送る箇所を確認する](./docs/host-measurement.md#画面を読まずにキーを送る箇所を確認する)

## ユーザ向けの文書

ハーネスを使う人が読む文書。README.ja.md が機能を紹介し、導入・バージョンアップ・dashboard の手順と参照は次の 3 文書に、下位コマンドの一覧は生成した 1 文書に、doctor の項目ごとの内容と詳細は 1 文書にある
（→ [docs/install.md](./docs/install.md#ハーネスのインストール)・[docs/upgrade.md](./docs/upgrade.md#バージョンアップ)・[docs/dashboard.md](./docs/dashboard.md#dashboardharness-watch)・[docs/commands.md](./docs/commands.md#コマンドリファレンス)・[docs/doctor.md](./docs/doctor.md#doctor-の項目)）。

- [入れたリポジトリに置かれるファイル](./docs/install.md#入れたリポジトリに置かれるファイル)
- [init 後のファイル構成と役割](./docs/install.md#init-後のファイル構成と役割)
- [必要なものと動く環境](./docs/install.md#必要なものと動く環境)
- [ハーネスの CLI を入れる](./docs/install.md#ハーネスの-cli-を入れる)
- [新しく作る](./docs/install.md#新しく作る)
- [既存のリポジトリに適用する](./docs/install.md#既存のリポジトリに適用する)
- [ツールを入れる](./docs/install.md#ツールを入れる)
- [入れた後の確認](./docs/install.md#入れた後の確認)
- [バージョンアップの前に読むもの](./docs/upgrade.md#バージョンアップの前に読むもの)
- [入れたリポジトリをバージョンアップする](./docs/upgrade.md#入れたリポジトリをバージョンアップする)
- [自動のバージョンアップ](./docs/upgrade.md#自動のバージョンアップ)
- [すぐバージョンアップする](./docs/upgrade.md#すぐバージョンアップする)
- [自動のバージョンアップを止める](./docs/upgrade.md#自動のバージョンアップを止める)
- [seed の更新を受け取る](./docs/upgrade.md#seed-の更新を受け取る)
- [harness install で適用する](./docs/upgrade.md#harness-install-で適用する)
- [廃止された seed のコピー](./docs/upgrade.md#廃止された-seed-のコピー)
- [tmux の配置](./docs/upgrade.md#tmux-の配置)
- [CLI をバージョンアップする](./docs/upgrade.md#cli-をバージョンアップする)
- [バージョンアップの後の確認](./docs/upgrade.md#バージョンアップの後の確認)
- [codex の hook を信頼し直す](./docs/upgrade.md#codex-の-hook-を信頼し直す)
- [clone を複数使うとき](./docs/upgrade.md#clone-を複数使うとき)
- [うまくいかないとき](./docs/upgrade.md#うまくいかないとき)
- [自動のバージョンアップがされないとき](./docs/upgrade.md#自動のバージョンアップがされないとき)
- [自動のバージョンアップの commit ができないとき](./docs/upgrade.md#自動のバージョンアップの-commit-ができないとき)
- [ステージに失敗したとき](./docs/upgrade.md#ステージに失敗したとき)
- [バージョンの固定のファイルが衝突したとき](./docs/upgrade.md#バージョンの固定のファイルが衝突したとき)
- [固定したバージョンが入っていないとき](./docs/upgrade.md#固定したバージョンが入っていないとき)
- [古い実行ファイルが PATH に残っている間](./docs/upgrade.md#古い実行ファイルが-path-に残っている間)
- [新しく起動した Worker のペインの PATH](./docs/upgrade.md#新しく起動した-worker-のペインの-path)
- [使い方](./docs/dashboard.md#使い方)
- [見えるもの](./docs/dashboard.md#見えるもの)
- [セッションの行](./docs/dashboard.md#セッションの行)
- [マシン](./docs/dashboard.md#マシン)
- [quota と CLI と status](./docs/dashboard.md#quota-と-cli-と-status)
- [イベントの記録](./docs/dashboard.md#イベントの記録)
- [watch がする通知と依頼](./docs/dashboard.md#watch-がする通知と依頼)
- [キーと操作](./docs/dashboard.md#キーと操作)
- [ブラウザから tmux のセッションを操作する](./docs/dashboard.md#ブラウザから-tmux-のセッションを操作する)
- [別のデバイスから開く](./docs/dashboard.md#別のデバイスから開く)
- [遅れたセッションの自動の再起動](./docs/dashboard.md#遅れたセッションの自動の再起動)
- [再起動する条件](./docs/dashboard.md#再起動する条件)
- [再起動で変わるもの](./docs/dashboard.md#再起動で変わるもの)
- [止め方](./docs/dashboard.md#止め方)
- [clone グループ](./docs/dashboard.md#clone-グループ)
- [pull を on にする条件と設定場所](./docs/dashboard.md#pull-を-on-にする条件と設定場所)
- [merge が失敗したとき](./docs/dashboard.md#merge-が失敗したとき)
- [pull の流れ](./docs/dashboard.md#pull-の流れ)
- [pull の外で HEAD が進んだとき](./docs/dashboard.md#pull-の外で-head-が進んだとき)
- [blocked](./docs/dashboard.md#blocked)
- [afterPull](./docs/dashboard.md#afterpull)
- [dev サーバ](./docs/dashboard.md#dev-サーバ)
- [例](./docs/dashboard.md#例)
- [確認するフラグ](./docs/dashboard.md#確認するフラグ)
- [外へ出る通信](./docs/dashboard.md#外へ出る通信)
- [クォータのウィンドウを開ける送信](./docs/dashboard.md#クォータのウィンドウを開ける送信)
- [トークンの扱い](./docs/dashboard.md#トークンの扱い)
- [コマンドリファレンス](./docs/commands.md#コマンドリファレンス)
- [harness](./docs/commands.md#harness)
- [導入とバージョンアップ](./docs/commands.md#導入とバージョンアップ)
- [検査・点検・hook](./docs/commands.md#検査点検hook)
- [コードの検査](./docs/commands.md#コードの検査)
- [文書](./docs/commands.md#文書)
- [エージェントのセッション](./docs/commands.md#エージェントのセッション)
- [ハーネスの開発](./docs/commands.md#ハーネスの開発)
- [読み方](./docs/doctor.md#読み方)
- [項目ごとの内容と詳細](./docs/doctor.md#項目ごとの内容と詳細)
- [T グループ（ハーネス自身の整合）](./docs/doctor.md#t-グループハーネス自身の整合)
- [C グループ（エージェントの設定の点検）](./docs/doctor.md#c-グループエージェントの設定の点検)
- [GH グループ（GitHub 側の hook）](./docs/doctor.md#gh-グループgithub-側の-hook)
- [H グループ（ホストのエージェントを起動して確認する項目）](./docs/doctor.md#h-グループホストのエージェントを起動して確認する項目)

## watch と sessions の設計

`harness watch`（dashboard）と `harness sessions` がどう動くかと、その理由
（→ [docs/watch-design.md](./docs/watch-design.md#watch-と-sessions-の設計)）。

- [範囲と構成](./docs/watch-design.md#範囲と構成)
- [設定](./docs/watch-design.md#設定)
- [clone グループ](./docs/watch-design.md#clone-グループ)
- [セッションの読み取り](./docs/watch-design.md#セッションの読み取り)
- [セッションの再起動と停止](./docs/watch-design.md#セッションの再起動と停止)
- [アクティビティバー](./docs/watch-design.md#アクティビティバー)
- [quota と CLI のバージョン](./docs/watch-design.md#quota-と-cli-のバージョン)
- [子プロセスと依存](./docs/watch-design.md#子プロセスと依存)
- [ターミナルと signal](./docs/watch-design.md#ターミナルと-signal)
- [crate 内の配置とテーブルテスト](./docs/watch-design.md#crate-内の配置とテーブルテスト)
- [外へ出る通信](./docs/watch-design.md#外へ出る通信)

## 設定を埋める

リポジトリ固有の値の入れ方
（→ [src/agents_harness/docs/configuration.md](./src/agents_harness/docs/configuration.md#設定を埋める)）。

- [設定は 1 ファイル](./src/agents_harness/docs/configuration.md#設定は-1-ファイル)
- [キーの一覧はコードが正本](./src/agents_harness/docs/configuration.md#キーの一覧はコードが正本)
- [配る設定は全行コメントで既定値を見せる](./src/agents_harness/docs/configuration.md#配る設定は全行コメントで既定値を見せる)
- [止める側と止めない側](./src/agents_harness/docs/configuration.md#止める側と止めない側)
- [ふるまいのオン / オフも設定に出す](./src/agents_harness/docs/configuration.md#ふるまいのオン--オフも設定に出す)
- [セッションと commit 前の検査](./src/agents_harness/docs/configuration.md#セッションと-commit-前の検査)
- [言語と GitHub と文書](./src/agents_harness/docs/configuration.md#言語と-github-と文書)
- [dashboard の設定は [watch] の節に書く](./src/agents_harness/docs/configuration.md#dashboard-の設定は-watch-の節に書く)
- [決まった時点で回すコマンドは [phase] に書く](./src/agents_harness/docs/configuration.md#決まった時点で回すコマンドは-phase-に書く)
- [作業の流れは [tasks] で選ぶ](./src/agents_harness/docs/configuration.md#作業の流れは-tasks-で選ぶ)
- [表示の言語は環境と設定で決める](./src/agents_harness/docs/configuration.md#表示の言語は環境と設定で決める)
- [エージェントの間のメッセージの言語は設定で決める](./src/agents_harness/docs/configuration.md#エージェントの間のメッセージの言語は設定で決める)
- [ユーザへの応答の言語は役割ごとに設定で選ぶ](./src/agents_harness/docs/configuration.md#ユーザへの応答の言語は役割ごとに設定で選ぶ)

## hook

止める側と止めない側の分け方と、判定を持っていける形に閉じる理由
（→ [src/agents_harness/docs/hooks.md](./src/agents_harness/docs/hooks.md#hook-は止める側と止めない側に分ける)）。

- [止める権限は 1 か所に閉じる](./src/agents_harness/docs/hooks.md#止める権限は-1-か所に閉じる)
- [判定は固有の値を持たず、そのまま持っていける](./src/agents_harness/docs/hooks.md#判定は固有の値を持たずそのまま持っていける)
- [deny の文面に固有の値を書き戻さない](./src/agents_harness/docs/hooks.md#deny-の文面に固有の値を書き戻さない)
- [guard は事故になりやすい形を止める仕組みで、境界ではない](./src/agents_harness/docs/hooks.md#guard-は事故になりやすい形を止める仕組みで境界ではない)
- [唯一の抜け道](./src/agents_harness/docs/hooks.md#唯一の抜け道)
- [guard の判定表を回す](./src/agents_harness/docs/hooks.md#guard-の判定表を回す)

## 検査

点検の欄の値と項目の状態、判定表の作り方、commit を止めるかどうか
（→ [src/agents_harness/docs/checks.md](./src/agents_harness/docs/checks.md#検査の考え方)）。

- [「配置されている」と「動く」を分けて返す](./src/agents_harness/docs/checks.md#配置されていると動くを分けて返す)
- [欄の値と項目の状態](./src/agents_harness/docs/checks.md#欄の値と項目の状態)
- [欄の値](./src/agents_harness/docs/checks.md#欄の値)
- [項目の状態](./src/agents_harness/docs/checks.md#項目の状態)
- [点検が自分で壊れない形](./src/agents_harness/docs/checks.md#点検が自分で壊れない形)
- [判定表は落ちる例と落ちない例を対で持つ](./src/agents_harness/docs/checks.md#判定表は落ちる例と落ちない例を対で持つ)
- [止めるかどうか](./src/agents_harness/docs/checks.md#止めるかどうか)
- [止めない一覧には、自動の読み手が居ない](./src/agents_harness/docs/checks.md#止めない一覧には自動の読み手が居ない)
- [ハーネス自身の検査は配る設定に置かない](./src/agents_harness/docs/checks.md#ハーネス自身の検査は配る設定に置かない)
- [commit 前の検査は言語を知らない](./src/agents_harness/docs/checks.md#commit-前の検査は言語を知らない)
- [点検の回し方](./src/agents_harness/docs/checks.md#点検の回し方)
- [ホストを動かして確認する項目は --with-ai を付けたときだけ回す](./src/agents_harness/docs/checks.md#ホストを動かして確認する項目は---with-ai-を付けたときだけ回す)
- [フラグを付けないとき](./src/agents_harness/docs/checks.md#フラグを付けないとき)
- [フラグを付けたとき](./src/agents_harness/docs/checks.md#フラグを付けたとき)

## 言語ガード

その言語が無いリポジトリで道具を黙らせる仕組み
（→ [src/agents_harness/docs/languages.md](./src/agents_harness/docs/languages.md#言語ガード)）。

- [判定は 1 か所](./src/agents_harness/docs/languages.md#判定は-1-か所)
- [言語が無ければ黙って通す](./src/agents_harness/docs/languages.md#言語が無ければ黙って通す)
- [Node の検査は登録したコマンドを回して判定する](./src/agents_harness/docs/languages.md#node-の検査は登録したコマンドを回して判定する)
- [ルートに package.json を置かない](./src/agents_harness/docs/languages.md#ルートに-packagejson-を置かない)
- [道具の置き場は消される前提で書く](./src/agents_harness/docs/languages.md#道具の置き場は消される前提で書く)
- [拡張子から linter を決める](./src/agents_harness/docs/languages.md#拡張子から-linter-を決める)
- [呼び先の道具も宣言したバージョンにする](./src/agents_harness/docs/languages.md#呼び先の道具も宣言したバージョンにする)
- [道具が無いマシンで赤くしない](./src/agents_harness/docs/languages.md#道具が無いマシンで赤くしない)
- [道具を入れるのはセッションの頭だけ](./src/agents_harness/docs/languages.md#道具を入れるのはセッションの頭だけ)
- [別の言語を足すとき](./src/agents_harness/docs/languages.md#別の言語を足すとき)
- [テストのカバレッジ](./src/agents_harness/docs/languages.md#テストのカバレッジ)
- [コードの大きさの検査](./src/agents_harness/docs/languages.md#コードの大きさの検査)
- [言語ガードの確認方法](./src/agents_harness/docs/languages.md#言語ガードの確認方法)

## 用語と文体

使う語の正本と、文体の規則
（→ [src/agents_harness/docs/terms.md](./src/agents_harness/docs/terms.md#用語と文体)）。

- [文体](./src/agents_harness/docs/terms.md#文体)
- [用語](./src/agents_harness/docs/terms.md#用語)

## 文書の書き方

何をどこに書き、何を書かないか
（→ [src/agents_harness/docs/documentation.md](./src/agents_harness/docs/documentation.md#文書の書き方)）。

- [AGENTS.md は目次だけを持つ](./src/agents_harness/docs/documentation.md#agentsmd-は目次だけを持つ)
- [リンクはファイルと見出し込みで書く](./src/agents_harness/docs/documentation.md#リンクはファイルと見出し込みで書く)
- [Issue 番号は書かず、決定の記録を指す](./src/agents_harness/docs/documentation.md#issue-番号は書かず決定の記録を指す)
- [用語の正本は terms.md に置く](./src/agents_harness/docs/documentation.md#用語の正本は-termsmd-に置く)
- [設定値と一覧は文書に書き写さない](./src/agents_harness/docs/documentation.md#設定値と一覧は文書に書き写さない)
- [外の道具のふるまいは測った条件を添える](./src/agents_harness/docs/documentation.md#外の道具のふるまいは測った条件を添える)
- [新しく書いた内容と食い違う既存の文書は同じ変更で直す](./src/agents_harness/docs/documentation.md#新しく書いた内容と食い違う既存の文書は同じ変更で直す)
- [使ってよい記法は 6 つ](./src/agents_harness/docs/documentation.md#使ってよい記法は-6-つ)
- [記号は category で代用する](./src/agents_harness/docs/documentation.md#記号は-category-で代用する)
- [文書の検査は 4 本](./src/agents_harness/docs/documentation.md#文書の検査は-4-本)
- [照合は既定で完全一致にする](./src/agents_harness/docs/documentation.md#照合は既定で完全一致にする)
- [外部の ADR はリポジトリ名を付けて書く](./src/agents_harness/docs/documentation.md#外部の-adr-はリポジトリ名を付けて書く)
- [定期精査のうち commit を止めるのは識別子だけ](./src/agents_harness/docs/documentation.md#定期精査のうち-commit-を止めるのは識別子だけ)
- [文書の中で例を書くとき](./src/agents_harness/docs/documentation.md#文書の中で例を書くとき)
- [訳は原文の節と対で持つ](./src/agents_harness/docs/documentation.md#訳は原文の節と対で持つ)

# 説明の書き方

エンジニア特有の口語表現や比喩表現を避け、一般的な技術文書で使われる標準的・具体的な文で
説明すること。ユーザへの応答・ドキュメント・commit メッセージのどれでも同じ。
ドキュメントは日本語で書く。ユーザへの応答と GitHub に書く文の言語は、設定 `[language]` が決める。
使う語は [用語と文体 / 用語](./src/agents_harness/docs/terms.md#用語) に従い、その「使わない」の語は書かない。
