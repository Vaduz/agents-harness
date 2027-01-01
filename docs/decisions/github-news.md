# GitHub の書き込みの知らせ（github-news）の決定

`harness watch` が、GitHub の Issue と PR の新しいコメントと review を Organizer へ知らせる仕組み（`crates/agents-harness/src/github_news/`）の決定を置く。

# watch は GitHub の新しいコメントと review を Organizer へ知らせ、このマシンのエージェントが書いた分は guard の記録で除く

- 症状（実測）:
  - Organizer は、GitHub のコメントと review を、自分で見たときか、自分で作った 1 分ごとの確認の script を実行したときにしか知らなかった。2027-01-01 には、GitHub にしか書けないクラウドのセッションの Worker の報告と、担当の記録の無いクラウドのチェックの結果のために、script が 2 つ要った。
  - 2027-01-01 のこのリポジトリでは、Organizer・このマシンの Worker・クラウドのセッション・持ち主のコメントは、`user.login`・`type`（`User`）・`author_association`（`OWNER`）が同じで、`performed_via_github_app` は null だった。GitHub の値では書き手を分けられない。
  - review を出すと PR の `updated_at` が進む。2027-01-01 に公開のリポジトリ（cli/cli）の開いている PR 7 件を読むだけで比べると、7 件とも `updated_at` は最新の review の `submitted_at` 以後で、review が最後の活動だった 1 件では 1 秒後だった。
  - `gh api --include` は、304 の応答でも終了コード 1 で終わり、標準出力に状態の行を出す（gh 2.108.0、2027-01-01）。`If-None-Match` を付けた 304 は、`X-RateLimit-Used` を増やさなかった。
- 決定:
  - 知らせる手段（ユーザの決定）。watch が GitHub を読み、`harness message` のメッセージで Organizer へ送る。
  - 本文に、GitHub に人が書いた文（本文・title・login）を入れない。種類・番号・`author_association`・番号から組み立てたアドレスだけを入れる。
  - このマシンのエージェントが書いた分の除き方。PreToolUse の guard が、通した `gh` の書き込みの本文の digest（CR・行末の空白・空行を揃えた sha256）と時刻を、clone の外（`${XDG_STATE_HOME:-~/.local/state}/agents-harness/github-news/written/`）に、1 件を 1 つの空のファイルとして残す。watch は、書き手がこのマシンの `gh` のログインで、digest が同じで、書かれた時刻が記録の 5 分前から 24 時間後までの書き込みを知らせず、その記録を消す。1 件の記録で除くのは 1 件だけである。
  - 記録は、guard の判定の中ではなく、通した後の入口で書く。書けないときは何も言わず、コマンドを止めない。使われなかった記録（拒否か失敗したコマンド）は、24 時間を過ぎた書き込みに一致せず、14 日で消す（watch を止めていた期間の分を比べるために残す）。
  - 除かないもの。guard が読めない本文（コマンドの置換で作る文、script が送る文）は知らせる。ブラウザとクラウドのセッションの書き込みには記録が無いので、特別な扱いなしに知らせる。
  - `harness cloud-check` の結果の印の行を持つコメントは、書き手が関係者のときだけ知らせない。本文の無い `COMMENTED` の review は、行へのコメントの入れ物なので知らせない。
  - 読み方。Issue と PR のコメントと、PR の行へのコメントは、リポジトリ全体の一覧を条件付きの request で読む。review にはリポジトリ全体の一覧が無いので、PR の一覧を `updated` の順に条件付きで読み、変わった PR の review を読む。`X-Poll-Interval` があれば、その間隔より短くしない。
  - 状態は origin ごとにマシンに 1 つ持ち、lock の下で読んで送り、送れたときだけ進める。origin のホストが `github.com` か `[watch] github_api` のホストのリポジトリだけを読む。最初の読み取りでは何も知らせない。
  - 関係者（`OWNER`・`MEMBER`・`COLLABORATOR`）でない人の書き込みだけのメッセージは、1 時間に 4 通までにする。超えた分は持っておき、次のメッセージに入れる。1 通に並べる行は 20 までで、残りは件数を書く。
- 理由と却下した案:
  - 却下した案: PostToolUse のフックで、コマンドの出力に出るコメントのアドレスを記録する（Codex の配線に PostToolUse が無い。`gh pr review --comment` と `gh issue reopen --comment` はアドレスを出すものに数えられていない。出力を別の場所へ向けると失う。記録の前に watch がコメントを読むことがある。読むコマンドの出力にもほかの人のアドレスが出るので、書くコマンドかどうかをもう一度判定する必要がある）。
  - 却下した案: 本文に印を入れる（印は公開され、誰でも写せる。クラウドのセッションも同じ印を書く。書き忘れを止められない）。
  - 却下した案: 番号と時間帯で除く（持ち主がブラウザで書いた文を隠すことがある。除けないほうの誤りは Organizer の 1 回の応答で済むが、隠すほうの誤りは持ち主の文が届かない）。
  - 却下した案: Claude Code の MCP のイベント（public beta。購読が `/clear` とセッションの終わりで切れ、毎回の許可が要り、ユーザの発言が無いまま 20 回応答すると止まり、Codex には無い）。
  - 却下した案: webhook（公開のアドレスが要り、マシンが止まっていた間のためにポーリングも残る）。今は採らない（ユーザの決定）。
- 出どころ: 2027-01-01。形はユーザの決定、書き手の分け方は Worker の設計と Organizer の条件。
