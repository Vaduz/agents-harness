# ハーネスの構造

# サブコマンドの規則

下位コマンドの一覧の正本は `harness --help`（`crates/agents-harness/src/cli.rs` の `COMMANDS`）で、各下位コマンドの使い方・引数・何をするかの正本は `<下位コマンド> -h` の出力である。その写しは
[crates/agents-harness/src/cli.rs](../crates/agents-harness/src/cli.rs) のディスパッチャー（`ported()`）の、下位コマンドごとの行の上のコメントに英語の出力で置き、`help-comments` が
出力との一致を見る（開発用の下位コマンドは `-h` を訳さないので写しを置かない）（→ [docs/decisions/docs-checks.md / 下位コマンドの説明の正本は -h であり、コードのディスパッチャーのコメントに写す](./decisions/docs-checks.md#下位コマンドの説明の正本は--h-でありコードのディスパッチャーのコメントに写す)）。
人が一覧で読む形は [docs/commands.md / コマンドリファレンス](./commands.md#コマンドリファレンス)で、`commands-doc` が `-h` の出力から生成し、食い違いを止める
（→ [docs/decisions/docs-checks.md / 人が一覧で読むコマンドリファレンスは -h から生成し、食い違いは commands-doc が止める](./decisions/docs-checks.md#人が一覧で読むコマンドリファレンスは--h-から生成し食い違いは-commands-doc-が止める)）。
ここには方針と、決めた理由だけを書く。

- 残すもの — check・doctor・git-hooks・lint・ts-syntax・docs・markup・claims・drift・adr-next・start・
  exports・cycles・mocks・deps。呼び方は変わらない。
- 使い方の誤り（知らないフラグ・足りない引数・読めない値の形）— 下位コマンドを問わず、何も実行せず何も書かずに終了コード 2 で止める（`start` だけは引数を `tmuxp load` に渡すので例外）。
  1 は指摘・失敗・書き損じと、`sync --check`・`init --dry`・`template apply --check` の「書くものが在る」に使うので、終了コードで区別できる。
  引数が指すものがハーネスの外に無いか使えないとき（init の `--target` の clone が無い、など）は、対象の誤りとして 1 を返す。
  受け付けるフラグの一覧は `crates/agents-harness/src/args/accepted.rs` の 1 つの表に置き、単体テストが `-h` の載せるフラグと照らす（同梱の TypeScript の検査器 4 本の一覧だけは
  `node_checks::flags` にあり、`src/agents_harness/_lib/options.ts` と照らす）。下位コマンドの表の全部が知らないフラグで 2 で止まることは `crates/agents-harness/tests/unknown_flag_all.rs` が見る。決めた理由と却下した案は
  [docs/decisions/architecture.md / 読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード 2 で止める](./decisions/architecture.md#読むだけの下位コマンドは知らないフラグを使い方の誤りとして終了コード-2-で止める)・
  [docs/decisions/architecture.md / 受け付けるフラグの一覧は 1 つの表に置き、-h が載せるフラグと照らす](./decisions/architecture.md#受け付けるフラグの一覧は-1-つの表に置き-h-が載せるフラグと照らす)・
  [docs/decisions/architecture.md / 使い方の誤りの終了コードは 2 にそろえる](./decisions/architecture.md#使い方の誤りの終了コードは-2-にそろえる)・
  [docs/decisions/architecture.md / 全部の下位コマンドの使い方の誤りは 1 つの判定表で 2 を見る](./decisions/architecture.md#全部の下位コマンドの使い方の誤りは-1-つの判定表で-2-を見る)。
- 足すもの。
  - init — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `init` の行の上のコメント。出力は工程ごとに見出しと印を付け、基点の無い seed は、端末から
    打つときだけファイルごとに「上書き・マージ・スキップ」を聞く（→
    [docs/decisions/template.md / init は段階ごとに印をつけて出し、基点の無い seed は端末でだけ聞く](./decisions/template.md#init-は段階ごとに印をつけて出し基点の無い-seed-は端末でだけ聞く)）。
  - init が当てる seed（[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)、形は Organizer の判断、2026-10-04）—
    実行ファイルに同梱したものを、init の書き込みを全部済ませた後に、同じ実行の中で `template apply`（下の template の項）と同じ判定で当てる。
    - バージョンは `--version` > 対象の clone の conf.d > 最新の Release の順に決める（最新の Release が分からない・いま起動しているバージョンより古ければ、いま起動しているバージョン。
      → [docs/decisions/sync.md / バージョンを省いた init は最新の Release を固定し、その版の seed を当てる](./decisions/sync.md#バージョンを省いた-init-は最新の-release-を固定しその版の-seed-を当てる)）。固定する
      バージョンがいま起動しているバージョンと違えば、seed はその場で当てない。最新の Release を固定するときは、書く実行が、その版の実行ファイルに渡し直して、その版の seed を当てる。
      `--version` か conf.d の固定で違うときは、「次にすること」に固定したバージョンで当てるコマンドを出す。当てられない
      ファイルが在れば、ほかを当てた上で init の終了コードを 1 にする（template apply と同じ）。
    - `--no-template` は seed を当てない。テンプレートの checkout や URL を渡す `--template` は無く、渡すと使い方の誤りとして止める。
  - init の `--target` の既定（ユーザの決定、2026-09-30。形は Organizer の判断、同日）— 既存のリポジトリに当てる 1 コマンドは、
    そのリポジトリの中で打つ `harness init`（先に `--dry`）にする。`--target` を省けば、cwd の git の作業ツリーの最上位
    （サブディレクトリから打ってもよい）。git の clone の外なら止める。
  - sync — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `sync` の行の上のコメント。写す道具（update）の「ハーネスの
    持ち物を一致させる」部分だけを引き継いだ。ふるまいの背景は
    [docs/distribution.md / 派生リポジトリが持つもの](./distribution.md#派生リポジトリが持つもの)と [docs/distribution.md / バージョンアップ](./distribution.md#バージョンアップ)の「最新への自動のバージョンアップ」。
    - conf.d のバージョンの文字列が違っても、固定したバージョンの置き場の実行ファイル（bootstrap が起動するもの）がいま起動しているバージョンを名乗るなら
      通す（`pin::exe::place_version`。いま起動している実行ファイルがその置き場のものなら起動せずに通す）。conf.d の値ではなく、
      bootstrap 越しに届ける実行ファイルのバージョンと比べる形で、本番では置き場のバージョンは tag と一致するので結果は変わらない。判定表は
      1 つの build を偽のバージョンの置き場に置いて init と `sync --to` の渡し直しを確認し、別のバージョンを名乗る build は作れないので、文字列
      だけの照合ではその渡し直しが止まる。置き場の実行ファイルかどうか（`pin::exe::runs_from`。渡し直しの見分け）だけでは足りない。
      harness-only の `--package-dir` は、build した実行ファイルへ exec で渡す sh を置き場に置き、exec の後のいま起動している
      実行ファイルは置き場のものでなくなるため。mise と置き場の実行ファイルは、文字列が違うときだけ起動する。
    - 照合は `--to` の経路に置かない。`sync --to`・自動のバージョンアップ・init は固定したバージョンの置き場の sync に渡し直し、渡し直した先は照合を
      通る。いま起動している実行ファイルがその置き場のものでその場で届ける道は、照合が要らない。置き場を引けないときにいま起動して
      いる実行ファイルで届ける道（`sync::version::handover` の知らせ）は、この照合の追加では変えていない。
    - 案内は、固定したバージョンで届ける `sync --to <固定したバージョン>` と、いま起動しているバージョンにバージョンアップする `sync --to <そのバージョン>` の 2 つにした。
      固定したバージョンの bootstrap から打つ道は、bootstrap のパスが固定したバージョンで変わり（v1.1.0 より前は前の名前）、無い clone もある。
      `sync --to <固定したバージョン>` は固定したバージョンの sync に渡し直すので、バージョンで分けずに同じ結果になる。
  - hook — `hook <名前>` で guard・post-format・session-start などを起動する。配線は bootstrap にこれを付けて
    名指す（[docs/distribution.md / フックの設定](./distribution.md#フックの設定)）。
  - version — 使い方は [cli.rs](../crates/agents-harness/src/cli.rs) の `version` の行の上のコメント。
  - install — 使い方・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `install` の行の上のコメント。同梱したテンプレートの seed をフラグなしで当てる
    形は、[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)の「`harness install` からこの判定を起動する」
    （形は Organizer の判断、2026-10-04）。ここには決めたこととその理由を書く。
    - いま起動している実行ファイルが固定したバージョンの置き場のものでなければ（`pin::exe::runs_from`。sync の渡し直しと同じ見分け）、置き場の
      実行ファイルの `template apply` に渡す。template apply は固定したバージョンと違うバージョンの同梱を当てずに止める（下の template の項）ので、
      ユーザの環境の CLI から install を打っても、固定したバージョンの同梱で当てるため。記録の無い clone の要約は、違うバージョンの同梱では立てない。
    - 出力は、差が無ければ要約の 1 行だけにし、書くものか当てられないファイルが在れば template apply と同じ一覧・やったこと・
      次にすることを出す。install を打つたびに単位の一覧が十数行出続けるのを避けるため。
    - 書いたファイルと記録は、template apply と同じ部品で、パスを名指しして自分で `git add` する（commit はしない。`git add -A` と `git add .` は使わない）。
      置き場の実行ファイルの `template apply` に渡した回は、渡し先がステージする。CI の中・記録の無い clone のように何も書かない回は、ステージもしない
      （→ [docs/decisions/template.md / template apply も書いたファイルを自分でステージする（commit はしない）](./decisions/template.md#template-apply-も書いたファイルを自分でステージするcommit-はしない)）。
    - 終了コードは、当てられないファイルが在るときと、当てる前に止めたとき（記録が読めないなど）に 1。init が当てられない
      ファイルを 1 にしたのと揃えた。飛ばしたとき（CI・クラウドのセッション・記録が無い・置き場の実行ファイルを起動できない）は 0
      （クラウドのセッションでは、当てられないファイルが在るときと記録が読めないときも 0）。guard が harness を
      起動できないときに通す導入のコマンド（bootstrap の `install`）も、記録の在る clone では（CI とクラウドのセッションを除き）seed を書き、
      テンプレートのエラーで 1 を返すことがある。導入の成否は出力の 1 行目で分かる。
    - セッション開始時の自動のバージョンアップでは当てない（ADR 0003 の決定。Organizer の判断）。
  - template — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `template` の行の上のコメント。最初に足し（ユーザの判断、
    2026-09-26。形は Organizer の判断、2026-09-27）、`template apply` に置き換えた
    （[ADR 0003 / 決定](./adr/0003-bundle-template-seeds-in-harness.md#決定)。形は Organizer の判断、2026-10-04）。seed の中身と単位は
    実行ファイルに同梱していて（台帳は src/agents_harness/harness-template.toml）、テンプレートを取りに行かない。派生リポジトリでだけ動く。
    ここには決めたことと、その理由を書く。
    - 単位の中の 1 つが当たらないときは、当たるファイルだけを当て、単位の結果をエラーにして飛ばしたファイルを並べる
      （Organizer の判断、2026-10-04。ユーザの起票の「すでにファイルがある場合、マージできないのであればエラーでスキップ」が
      ファイルを単位に書いているため）。記録には当たったファイルの blob の名前を書き、単位は全部のファイルが当たったときだけ
      当てた単位に入れる（次の回に残りを当て直せる形）。
    - 書き終えた後に、置いた・上書きした・3 方向マージで当てたファイル、`--resolved` で記録したファイル、書いた記録を、パスを名指しして自分で
      `git add` する（commit はしない。ユーザの決定、2026-10-26。init と手で打つ sync に続けて「同じ形にする」こと）。
      ステージの部品は init と手で打つ sync と同じ `sync::stage::stage_in_index`。当てられずに飛ばしたファイルと `tmp/` の下に出した結果はステージしない。
      `--check` は index を変えず、ステージする予定のパスを一覧に出す。`git add` が失敗しても終了コードは変えず、理由とまとめた `git add` の行を出して使う人に任せる。
      自動のバージョンアップ（`sync::auto`）は template apply を呼ばないので変わらない
      （→ [docs/decisions/template.md / template apply も書いたファイルを自分でステージする（commit はしない）](./decisions/template.md#template-apply-も書いたファイルを自分でステージするcommit-はしない)）。
    - 最初の形の、衝突を `--check` の差に数えない形は改めた。`--check` は、書くファイル・記録の変化・当てられないファイルのどれかが
      在れば 1 を返す（Organizer の判断、2026-10-04）。最初の形で数えなかったのは、採らないと決めた変更と区別できないためで、
      単位を断る操作（`--decline`）を足したので、採らない単位は断れば 0 になる。`--check` でない回も、当てられない
      ファイルが在れば終了コードは 1。
    - いま起動しているバージョンが固定したバージョン（conf.d）と違えば、何も書かずに 2 で止める（Organizer の判断、2026-10-04）。違うバージョンの
      同梱を当てると、次に固定したバージョンで当てたときに「古いだけ」と読んで戻すため。bootstrap から打てば同じバージョンになる。
      `--check` も同じく止める。違うバージョンの同梱で見た差は、固定したバージョンで当てるときの差と一致せず、見積もりにならないため。固定したバージョンが
      apply を持つ最初のバージョン（template/mod.rs の `APPLY_SINCE`）より前の clone では、bootstrap から打つ道が無いので、案内は sync --to
      だけにする。
    - 3 方向マージの基点は、記録のバージョンか、派生リポジトリのそのパスの履歴と台帳の過去のバージョンの突き合わせで決め、中身は派生
      リポジトリ自身の git から読む。最初の形の、基点をテンプレートの中間のバージョンへ進める探索は、過去のバージョンの中身を同梱しないので外した
      （ADR 0003 が採った代償）。衝突の印つきの結果と、基点が無いファイルの同梱の今のバージョンは tmp/<日付>-harness-seed-merge/ に出す。
    - `--resolved <パス>` を足した（形は Organizer の判断、2026-10-04）。基点が無いファイルは、手で今のバージョンの形に整えても
      基点が無いままで、断るか上書きするまでエラーが続いていた。衝突したファイルも、手で解いて自分の行を残すと、同じ基点で
      次の回にまた衝突する。`--resolved` は、そのファイルを、同梱の今のバージョンを取り込み済みと記録する（ファイルは変えない）。
      - 記録の値は同梱の今のバージョンの blob の名前にした。Issue の起票は手元の中身の blob の名前を書く形だったが、記録の値は
        「取り込んだテンプレートのバージョン」なので、手元の名前を書くと次の回に古いだけと読み、退避せずに今のバージョンで上書きする。
      - 受け付けるのは、今の判定で基点が無いか衝突するファイルだけ。それ以外のファイルと、断った単位・当てる条件に合わない
        単位・`--overwrite` の単位のファイルは使い方の誤りにした。きれいに当たるマージや古いだけの上書きを、黙って飛ばさない
        ため。単位ごとの `--decline`・`--overwrite` と同じく `template apply` のフラグにし、同じ回に他の単位も当てる。
      - テンプレートの次のバージョンで 3 方向マージを当てるには、取り込んだバージョンの中身が基点に要るが、過去のバージョンの中身は同梱しない
        （ADR 0003）。そのため、記録するときに同梱の今のバージョンの中身を派生リポジトリの object の置き場に書く（`git hash-object -w`。
        参照も作業ツリーも変えない）。判定は、記録のバージョンの object が在れば履歴に無くても基点にする（判定の形は同梱の決定のまま）。この
        object はどの commit からも辿れないので、`git gc` が消すことがあり（git 2.43.0 の git-config(1) の gc.pruneExpire。
        既定は 2 週間より古い辿れない object を消す）、他の clone には届かない。SHA-256 の clone では、記録の SHA-1 の名前で
        引けないので書かない。読めないときは、次のバージョンで「取り込んだバージョンの中身が無い」と基点が無いものと分けて出し、手で整えて
        記録し直す。
      - clone を問わず次のバージョンで当てたいファイルは、同梱の今のバージョンの中身を一度そのパスで commit して履歴に残す。例えば、
        `template apply --overwrite <単位>` で同梱のバージョンにそろえて commit し、tmp/<日付>-harness-seed-overwritten/ の退避から
        手元の形に戻して commit する。次の回は記録のバージョンが今のバージョンと同じなので取り込み済みとして通り、次のバージョンでは履歴のバージョンを
        基点に当てる。
      - 採らなかった案: 記録だけを書く（次のバージョンで毎回手で整え直す）、辿れる形で残す（参照を作る・基点の写しを派生
        リポジトリに追跡する）、過去のバージョンの中身を同梱する。後の 2 つは ADR 0003 の決定（記録の形・同梱しないもの）を改める。
    - 同梱より前の形（[docs/decisions/template.md / seed の 3 方向マージは template の下位コマンドが引き継ぐ](./decisions/template.md#seed-の-3-方向マージは-template-の下位コマンドが引き継ぐ)）。テンプレート（輸出元のリポジトリ）の checkout か git の URL（`@<ref>` つき）を渡し、
      `template bootstrap` は初回に手元に無い seed を置いて在る seed に 3 方向マージを当て、`template merge` は 2 回目以降に
      在る seed にだけ当てた。初回かどうかを clone に記録しなかったので、動詞で分けていた。URL は一時ディレクトリに履歴ごと
      clone し、seed の一覧の正本はテンプレートの checkout の一覧のファイルだった。同梱で、clone の経路ごと外した。
  - restart — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `restart` の行の上のコメント。Organizer / Worker のセッションが自分のペインで
    自分を再起動する（ユーザの決定、2026-09-27）。ハーネスをバージョンアップするたびにユーザが手で再起動していた手間を省く。
    形は Organizer の判断（2026-09-27）で、ふるまいと理由は
    [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
    - 自分のペインを再起動するフラグと `--resume` のフラグは、動いている claude の argv を使い回し、設定の `[launch]` は
      読み直さない。restart は `permissions.allow` で確認なしに通すので、読み直す形だと、エージェントが自分の clone の
      設定に任意のフラグ（権限の確認を外すフラグなど）を書いて自分を再起動できる。
    - Worker の既定のフラグ（`[launch]` の `worker_flags`）の effort を、xhigh から high に 1 段階下げた（ユーザの指示、
      2026-10-04。既定値はコードが正本）。当時の restart はどの形でもフラグを使い回したので、動いている Worker のペインには
      次の start まで効かず、`--closed` で再起動した Worker も xhigh のまま起きた（下の、フラグを打った側の設定から組む項の実測）。
    - Worker の既定のフラグのモデルを opus から sonnet（Sonnet 5.5）に変え、effort は Claude Code の既定（Sonnet 5.5 は
      medium）より 1 段階上の high のままにした（ユーザの決定、2026-10-05。Opus にしても成果が変わらないため）。
      派生リポジトリが設定に `worker_flags` を書いていなければ、届く既定が変わる。
    - 起動のフラグの既定を、Organizer は Opus 5.5・effort xhigh・advisor Fable、Worker は Sonnet 5.5・effort high・advisor Opus に
      変えた（ユーザの決定、2026-10-23。advisor は `--advisor` で書く）。派生リポジトリが設定に `organizer_flags` か
      `worker_flags` を書いていなければ、届く既定が変わる。理由・測った条件・却下した案は
      [docs/decisions/restart.md / 起動のフラグの既定のモデルは Organizer を Opus 5.5 に、Worker を Sonnet 5.5 にする](./decisions/restart.md#起動のフラグの既定のモデルは-organizer-を-opus-55-にworker-を-sonnet-55-にする)。
    - Organizer のモデルが Fable のとき、その Organizer のペインは advisor を使わない（ユーザの決定、2026-10-16）。
      Fable の main が受け付ける advisor は Fable だけで、ユーザの settings の `advisorModel` が Fable を指していると
      対になるため。`harness start` と `harness restart` が、Organizer の claude のフラグの末尾に、advisor の道具を止める
      `--settings`（`env` の `CLAUDE_CODE_DISABLE_ADVISOR_TOOL`）を足す。Worker と Codex は変えない。理由・測った条件・
      却下した案は
      [docs/decisions/restart.md / Fable の Organizer のペインは advisor を使わない](./decisions/restart.md#fable-の-organizer-のペインは-advisor-を使わない)。
    - Organizer が Worker のペインを `--new` か `--closed` で再起動するときは、argv のフラグを捨てて、打った側（Organizer）の
      clone の commit した `[launch]` から組む（Organizer の判断、2026-10-05）。ユーザは、タスクの完了ごとの起動し
      直しで設定の変更が効くことを期待していた。
      - 上の理由と両立するのは、読む設定を誰が書くかで分けたため。読むのは打った側の clone の設定で、Worker は他の
        clone を書かず、打った側は `AGENT_ROLE` が organizer のペインに限る。エージェントが自分の設定にフラグを書いて自分を
        再起動する形は、自分のペインでは今までどおり argv を使い回すので生じない。設定のファイルが HEAD と同じことは、
        使い回すフラグが無いペイン（[docs/decisions/restart.md / 手で起動した AGENT_ROLE の無いペインも restart で再起動できる（--role）](./decisions/restart.md#手で起動した-agent_role-の無いペインも-restart-で再起動できる--role)）と同じく求める。
      - `--resume` は会話を続けるための再起動（バージョンアップした後など）で、argv を使い回す。
      - `organizer_flags` の変更は、Organizer が自分しか再起動できないので、次の start か手で起動するときにだけ効く。
        自分のペインの `--new` で設定を読む形は、自分のペインでは argv を使い回すという上の守りを広げるので採らない。
      - ユーザが設定に無いフラグを手で付けて起動した Worker のペインも、`--new` と `--closed` では設定のフラグに置き換わる。
        `--check` と実行時の出力に捨てたフラグを出す。保つときは `--resume` を使うか、そのフラグを設定に書く。対象に
        `AGENT_ROLE` が無いペインだけ使い回す案は、手で起動するときも `--check` の起動の行（`AGENT_ROLE` つき）を打つよう
        案内しているので見分けにならず、採らない。
      - 設定から組むのはフラグだけで、会話の id・役割文・Remote Control の名前の由来は変えない。
      - 読めない設定と型の合わない値は、`--closed` が `[harness]` を読むときと同じく、既定値のフラグに倒さずに止める。
        既定値に倒すと、設定の誤りに気づかないまま、意図しないフラグで Worker が起きるため。
    - 許可の規則（`restart:*`）は、最初は sync の配線で届けず派生リポジトリが手で足す形にしたが、
      配線から届ける形に改めた（ユーザの決定、2026-09-28。[docs/distribution.md / .claude/settings.json でマージするキー](./distribution.md#claudesettingsjson-でマージするキー)）。
    - Codex のペインでも動く（ユーザの決定と Organizer の判断、2026-09-27）。起動の行の先頭に
      `codex update &&` を挟み、役割文は `-c developer_instructions` で渡し、続けるときは `codex resume <id>` で
      続ける。Codex の sandbox の中からは動かせないので、理由を出して止める。start も同じ形の Codex のペインを
      起動でき、Codex に足す引数は `[launch]` の `codex_organizer_flags`・`codex_worker_flags`（claude のフラグと混ぜない）。
    - Organizer は `--pane <ペイン id>` か `--worker <番号>` で、同じ tmux セッションの Worker のペインを再起動できる
      （ユーザの決定、2026-09-28）。Worker が guard や auto mode の分類器に止められて自分では打てないときのためで、
      Worker のセッションに許可や設定を足させない。相手の役割・フラグ・置き場はそのプロセスの /proc から、claude の会話の
      id は `~/.claude/sessions/<pid>.json` から引く。記録には誰が打ったか（`by_pane`・`by_role`・`by_session`）を足し、
      再起動した Worker の `--status` と SessionStart の知らせが「organizer のペインから」と出す。止める条件と引き方は
      [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
    - 再起動の前に、`TMUX` のソケットの先が自分を起動した tmux サーバであることと、見つけたエージェントが `TMUX_PANE` のペインのシェルの下に居ることを確認し、
      違えば何もせずに止める。ペイン id は tmux のサーバごとにしか一意でなく、ソケットのパスだけが
      別のサーバに入れ替わると、`respawn-pane -k` が別のリポジトリのエージェントを終わらせるため。`restart` の全経路（自分のペイン・`--pane`・`--worker`・`--closed`）で、
      Claude と Codex の両方に同じ確認を行う。止める理由には両方のサーバの pid とソケットのパスを書く。サーバの pid を読めないとき（sandbox など）は、
      サーバの確認を通し、ペインの中の確認に任せる。`--status` と SessionStart の知らせも同じ 2 つを確認する。判定は `crates/agents-harness/src/tmux_server.rs` の `check_server` と
      `crates/agents-harness/src/own_agent.rs` の `check_in_pane` に閉じる（→ [docs/decisions/restart.md / restart は TMUX のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する](./decisions/restart.md#restart-は-tmux-のソケットの先のペインに自分のエージェントが居ることを確認してから再起動する)）。
    - 同じ食い違いは、restart が止める前にも、点検の T16（注つきの pass。fail にしない）・SessionStart の知らせ・`harness start` が知らせる（ユーザの決定「点検で知らせる」、2026-10-27）。`start` は知らせて続ける
      （止めると、サーバのプロセスが居てソケットが消えた状態から start で復旧できなくなる）。知らせの文に SIGUSR1 を勧める操作は書かない（別のリポジトリのサーバに、
      今の既定のソケットを奪い返させるため）。「Organizer に頼む」の 1 文は `AGENT_ROLE=worker` のときだけ付ける
      （→ [docs/decisions/restart.md / tmux のサーバの食い違いは点検と SessionStart と start が知らせる](./decisions/restart.md#tmux-のサーバの食い違いは点検と-sessionstart-と-start-が知らせる)）。
    - Organizer は Issue を閉じたら、担当していた Worker のペインを `--worker <番号> --closed`（`--pane <ペイン id>` でも
      よい）で再起動する（ユーザの決定、2026-10-04）。前のタスクの会話を次のタスクに持ち込まないため。設定の
      `[harness]` の `worker_on_close` が `auto`（既定）なら、セッションの CLI が導入済みより遅れていれば `--new` と同じく再起動し、遅れていなければ `/clear` を送り、`clear` ならいつも `/clear` を送り、`restart` ならいつも `--new` と同じく再起動（フラグは `[launch]` から組む。上の `--new` と `--closed` の項）、`none` なら
      何もしない（既定値はコードが正本。前のキー `restart_worker_on_close` は、`worker_on_close` が書かれていないときだけ読む。
      → [docs/decisions/restart.md / 担当が終わった Worker のペインは遅れていれば建て直し遅れていなければ /clear を送る](./decisions/restart.md#担当が終わった-worker-のペインは遅れていれば建て直し遅れていなければ-clear-を送る)）。
      - 設定を読んで分岐するのは restart で、Organizer は設定によらず同じコマンドを打つ。分岐を役割文に書くと、
        Organizer の読み違えを止める検査を作れないため。
      - `none` のときも、指したペインが無ければ止める。tmux の display-message は、`-t` のペインが無くても 0 で
        終わるので（tmux 3.4 で実測）、返ってきたペイン id が指したものと同じかで在否を見る。
      - 読む設定・止める条件・再起動した後の Worker の名前は
        [複数エージェントで回す / 起動の形](../src/agents_harness/docs/multi-agent.md#起動の形)。
  - workers — 使い方・引数・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `workers` の行の上のコメント。Organizer が Worker のペインを、設定の `[launch]` の
    `min_workers`・`max_workers` の範囲で足し引きする。実装は `crates/agents-harness/src/workers/`。設計・測った条件・却下した案は
    [docs/decisions/restart.md / Worker の数は設定の最小と最大の範囲で harness workers が足し引きする](./decisions/restart.md#worker-の数は設定の最小と最大の範囲で-harness-workers-が足し引きする)。
  - guard-cases — 使い方・何をするかは [cli.rs](../crates/agents-harness/src/cli.rs) の `guard-cases` の行の上のコメント。派生リポジトリ固有の guard の判定表
    （`.config/agent-harness-cases.toml`。輸出元のリポジトリの seed）を、その clone で回す（Organizer の判断、2026-09-27。形は
    [Rust の実行ファイルの形](./package.md#rust-の実行ファイルの形)の決定）。ハーネスの判定表（`crates/agents-harness/tests/hook_guard.rs`）は
    派生リポジトリへ届かないので、派生リポジトリ固有の行を回す口を下位コマンドとして持つ。
    - 実装（`crates/agents-harness/src/agents/guard_cases.rs`）は、そのファイルの 3 つの表（`[[config]]`・`[[codex]]`・
      `[[owner]]`）だけを回す。guard はこの道具を起動した実行ファイルの `hook guard` で起動し、その clone の設定で判定させる。
      回る条件・終了コード・1 行目の形はハーネスの判定表に合わせる。
    - ハーネスの判定表の共通の行は、派生の clone では回さない。正しさはこのリポジトリの検査が持つ
      （[docs/distribution.md / 届ける文書](./distribution.md#届ける文書)）。共通の行は既定の設定を前提にしているので、設定を
      変えた派生リポジトリでは正しく動いていても落ちる。汎用の規則が bootstrap を通して効いているかは doctor の
      C05 が見る。
    - 派生リポジトリの `[git.pre_commit] steps` の既定値は変えない（空のまま）。commit 前に回すかは、
      派生リポジトリが steps に並べて決める。
    - doctor の C07 は、固定したバージョンの guard-cases を起動し、終了コードと 1 行目の件数から判定を組む。
      このファイルが無い clone は、理由つきの unknown にする。
- 消えるもの。
  - update — 写す元の checkout を渡して写す形そのものが終わった。seed の 3 方向マージは
    template が引き継いだ。
  - harness-only（写しの形の「ハーネスの持ち物だけの clone」の検査）— 実行ファイルを入れて init しただけの clone で check と
    doctor が通るかを見る形に置き換え、開発用の下位コマンドにした（名前は harness-only を引き継いだ。
    Organizer の判断、2026-09-27）。この clone の実行ファイルを、一時ディレクトリに閉じた mise の固定したバージョンの
    置き場に置き、その実行ファイルで空の git の clone に init し、届けたものを commit してから、その clone の bootstrap から
    `check hook` と `doctor` を回す。`check --harness` の計画に入れて commit 前にも
    回す。mise が無いマシンでは 1 行出して 0 で抜ける。
- 開発用に移すもの — doctor-cases・check-derived・上の harness-only の後継・check の `--harness`。後から足したものは
  release-check・release-assets・template-ledger（テンプレートの seed の台帳を作り、確認する）・
  translations（届ける文書の訳と原文の節の対応表を書き、確認する）。
  どれもこのリポジトリの tests/ を使う。check-derived は、空の git の clone にこの clone の
  実行ファイルで init して同梱した seed を当てた clone を組む。bun とネットワークが
  要るので `check --harness` の計画には入れず、手元で ja と en の 2 回実行する（[docs/development.md / 派生リポジトリの形での確認](./development.md#派生リポジトリの形での確認)）。一覧は 1 つに保ち（起動するコマンドは 1 つ
  という決まりを崩さない）、ハーネスのリポジトリの clone でなければ「このリポジトリでだけ回す」と出して
  終わる。見分けは crates/agents-harness/Cargo.toml の `[package] name` で行い、
  package の置き場からは探さない。
