# 設定を埋める

リポジトリ固有の値の入れ方の正本。テンプレートから作った直後は固有の値が全部空になっている。
空のままでも壊れないが、その値を使う規則は当たらない。

# 設定は 1 ファイル

固有の値は `.config/agent-harness.toml` だけにある。読む場所も 1 か所
（agents-harness の crates/agents-harness/src/config/mod.rs）で、読むのは対象リポジトリのルートの下の設定ファイル。
ルートは読み手の位置ではなく、cwd と `CLAUDE_PROJECT_DIR` から crates/agents-harness/src/config/repo_root.rs の `find_root` が決める
（→ [同梱物の置き場 / 道具は検査する対象ごとに分ける](./layout.md#道具は検査する対象ごとに分ける)）。

設定がコードだった頃は置き場が 2 つあり、設定ファイルがコードでもあった（import が副作用を
持ちうる）。TOML にしたのは 3 つの理由による。

- 設定にコードを持たせない。設定を読むことと、コードを実行することを分ける。
- 言語非依存で、他のスクリプトからも読める。hook 以外の道具が同じ値を読みたくなったとき、
  TOML なら読める。
- 1 ファイルで全部見える。置き場が 2 つあると、どちらに何を書くのか毎回考えることになる。

却下した案。JSON はコメントが書けない。このファイルは「キーの意味を説明しながら空で配る」のが
仕事なので、コメントが書けないと雛形として成立しない。YAML は、決めた時点（ハーネスが Python の package
だった頃）では標準ライブラリに読み手が無く、package を標準ライブラリだけで動かす方針と両立しなかった。
ハーネスを実行ファイルに移したあとも、配った設定を書き直させないために TOML のまま保っている。

無い・壊れているときは、既定値で動いて 1 行だけ知らせる。
deny はしない。設定を消せば規則が緩む形にしない。

# キーの一覧はコードが正本

`.config/agent-harness.toml` に書けるキーと、書かなかったときの値は、agents-harness の
crates/agents-harness/src/config/defaults.rs の `section_defaults` が正本。キーの意味もそこに書いてある。
TOML にも文書にも書き写さない。写した瞬間に 2 か所を直すことになり、片方が黙って腐る。

全部の節（`[guard]` / `[advisory]` / `[session]` / `[git]` / `[github]` / `[node]` / `[linters]` / `[coverage]` / `[size]` / `[docs]` /
`[launch]` / `[harness]` / `[watch]` / `[language]`）を 1 つの表に並べてある。読み手が節ごとに 1 つではないため。hook と検査器は
自分の節を読み、点検は全部の節を見て知らないキーを探し、init は同じ並びで設定の雛形を書く。節ごとに置き場を分けると、
節を足したときに片方の読み手だけが見ることになる。

TOML にあって既定に無いキーは「知らないキー」として点検が fail にする。綴り間違いを黙って
既定値に倒すと「書いたのに効かない」になる。既定値が表のキー（ユーザが自由に名前を付ける表）
の中へは降りない。

型は既定値の型へ戻す（配列 → 並び（`List`）か集合（`Set`）、表 → 表（`Table`）、数 → 整数か小数）。TOML の配列には
並びと集合の区別が無いので、戻す 1 か所を読み手に置く（agents-harness の crates/agents-harness/src/config/coerce.rs）。

埋めるには、ファイルを手で編集するか、`harness config` を使う。`harness config`（引数なし）は端末で、導入のときに人がよく決めるキーだけを、
今の値・既定値・意味を添えて 1 つずつ聞く。聞くキーはコード（agents-harness の crates/agents-harness/src/configure/keys.rs の `ASKED`）の
1 か所にあり、この文書には写さない。`harness config get <節>.<キー>` は効いている値と、それが設定に書かれた値か既定値かを出し、
`harness config set <節>.<キー> <値>` は 1 つのキーを書く。

- どの書き方も、答えた・指定したキーの行だけを置き換える・足す・消し、ほかの行（コメント・並び・改行）は変えない。書く前に変わる行を
  出し、`--check` は出すだけで書かない。編集は行を読む自前の編集器で、書いた結果を `toml` で読み戻し、そのキーだけが変わっていなければ
  何も書かずに止める（TOML の編集用の crate は足さない）。
- 知らないキー、既定値の型に戻る値、表のキーは、書かずに理由を出して止める。
- 値が効いている値と同じとき、書かれていないキーを既定値にするときは書かない（雛形のコメントが既定値を見せていて、設定の単位 `config` を断った
  clone では既定値の写しを点検が `defect` にする）。書かれているキーを既定値にするときは、その値で書く
  （既定値が変わっても意図が残る）が、`config` を断った clone では行を消す。`[language]` の `repository` だけは、書かれていなくても既定値で書く。
- 標準入力が端末でないとき（エージェントや CI が打ったとき）の対話は、聞かずに理由を出して止まる。エージェントは `get` と `set` を使う。
- 設定のファイルが無いときは止まる（雛形を置くのは init）。使い方は `harness config -h`。

埋めたら `harness doctor` で確認する。

# 配る設定は全行コメントで既定値を見せる

`.config/agent-harness.toml` はユーザが書くファイル。init が置くのは雛形で、全行が
コメントになっている。各キーは `# key = <既定値>` の 1 行を持ち、コメントを外すとその値で
挙動が変わる。

- 既定値の正本はコード（→ [キーの一覧はコードが正本](#キーの一覧はコードが正本)）。配るファイルは
  同じ値をコメントで見せるだけで、値の出どころではない。
- コメントのままの行がコードの既定値と一致していることは点検が見る。ずれていると「コメントを
  外しただけで挙動が変わる」ことになり、雛形が嘘をつく。
- コードの既定値にあって行が無いキー（更新で増えた分）は、足す 1 行を案内する（注。項目は `implemented` のまま）。
  `defect` にも `partial` にもしない（更新のたびに設定を触らせない）。
- 表（`[docs.path_placeholders]` など）は、雛形では節見出しのコメントだけを置く。中身はユーザが書く。
  設定の seed（`harness template apply` が当てる中身）は、seed の文書（`docs/harness/overview.md` など）が名指しする名前を、
  表に実際の値で宣言して持つ。当てた直後に文書の検査が seed の文書で落ちないようにするため。
- ハーネスのリポジトリ自身の検査に要る値はこのファイルに置かない（→
  [検査の考え方 / ハーネス自身の検査は配る設定に置かない](./checks.md#ハーネス自身の検査は配る設定に置かない)）。
- 雛形で有効な行は `[language]` の `repository` の 1 行だけで、init はこの行を有効にして、リポジトリの
  言語を書く。設定の seed もこの行を有効にして持つ。リポジトリの言語は作ったときに決める値で、ハーネスの既定の言語が変わっても、
  作った clone の文書と seed の言語を変えないため。
- seed の記録（`.config/agent-harness-template.toml`）の `declined` に設定の単位（`config`）を持つ clone は、配った雛形を
  使わない。書かなかったキーはコードの既定値に倒れるので、行が無いキー・節見出しが無い表・コメントの行の値は点検で
  見ない（案内も `defect` にもしない）。`defect`（動作の欄が `fail`）にするのは 1 つの場合だけで、コメントを外して書かれたキーの値が
  コードの既定値と同じとき。案内はそのキーを `節.キー` で名指し、行を消せば書かないときの既定値になる。`[language]` の
  `repository` は上の例外の行なので数えない。ハーネスのリポジトリと、設定の単位を断っていない clone の判定は変わらない。

却下した案。既定値を書いた本物の設定を配る形は採らない。テンプレートの更新でこのファイルを
上書きできなくなり、ユーザが書いた値と配った値の区別も付かない。空のファイルを配る形も
採らない。何が書けるのかを知るためにコードを読ませることになる。

# 止める側と止めない側

- `[guard]` — 止める側。有料・不可逆なコマンド、上限フラグ、捨ててはいけないパスなど。
  空のままでも汎用の規則は効く（→
  [hooks.md / 判定は固有の値を持たず、そのまま持っていける](./hooks.md#判定は固有の値を持たずそのまま持っていける)）。
- `[advisory]` — 止めない側（整形・検査・台帳・通知）。整形も検査も、設定の argv をそのまま
  起動する。空なら何もしない。

表を分けてあるのは、どちらか一方だけを別のリポジトリへ持っていけるようにするため。

# ふるまいのオン / オフも設定に出す

移植先によって変えたいのは値だけではない。セッション名を付けてほしくない、`git commit` に
pathspec を要求しない、commit 前の検査を入れない、GitHub を使っていない。

これらを「規則のコードを消す」で実現すると、テンプレートの更新を取り込むたびに手元の削除と
衝突する。かといって切る手段が無いと、テンプレートを採用するためにソースを改造することになる。

- オン / オフは値と同じ `.config/agent-harness.toml` に置く（設定の置き場を増やさない）。
- 既定は「いまと同じ」。設定を書かなければ 1 ビットも変わらない。例外は `[git.pre_commit] key_check` で、既定は on である。
  鍵を含む commit は、設定を書いていないリポジトリでも止める必要があるため。設定を書いていないリポジトリは、
  バージョンアップの後、鍵の形をした行を足す commit が停止する。
- 判定の文面と規則のコードは動かさない。足すのはオン / オフの分岐だけで、分岐は呼び出し側に
  置く。こうすると規則そのものは差分ゼロのまま保てる。
- 切れるのは規則を当てるかどうかであって、当たったときの厳しさではない。「deny を ask に
  落とす」ような設定は作らない。事故の重さは移植先では判断できない。

却下した案。環境変数で切る形は採らない。セッションごとに違いうるので、点検の結果が
「誰がどう実行したか」で変わる。規則の関数の中で設定を見る形も採らない。規則のコードに差分が
入り、更新のたびにマージが要る。既定をオフにして要るものだけ入れてもらう形も採らない。
事故を止める規則は、黙って効いている状態が既定であるべき。

発言の保管（`[recall]`）は、既定で on にする。キーは `enabled` と `keep_days` の 2 つで、書かなければ、hook がセッションの発言を保管する。

- 保管するのは、人とエージェントの発言の本文と、エージェントが打ったコマンド（Bash のコマンド・編集したファイルのパス・ほかのセッションへのメッセージ）。道具の出力と考えの過程は保管しない。長い文は 4000 バイトで切る。
- 置き場は clone の外（`XDG_STATE_HOME` の下。無ければ `~/.local/state` の下の `agents-harness/recall/`）で、所有者だけが読める。外へは送らない。`harness recall` が探す。
- 保管した発言は、ホストが元の会話の記録を消した後（Claude は 30 日より古いものを消す）も残る。`keep_days` の既定は 365 で、0 にすると消さない。日数はセッションの最後の追記から数えるので、動き続けているセッションの古い件は、日数を過ぎても残る。
- 打ったり貼ったりした秘密の値（token など）は、発言に入り得る。見分けて消すことは、確実にはできないので、しない。入れたくないリポジトリは `enabled = false` にする（保管済みのものは、`keep_days` が過ぎるまで残る）。
- 既定を on にした理由と、ほかの既定の案は、agents-harness の決定の記録 recall にある。

# セッションと commit 前の検査

- `[session]` — セッション名。`rename = false` なら名乗らない。`format` は `{root}` / `{id}` /
  `{task}` / `{role}` の 4 つだけを埋める。知らない差し込みが書かれていたら既定の形に落として、名乗り
  自体は続ける（設定の誤りでセッションが無名になるほうが困る）。`{role}` は環境変数 `AGENT_ROLE`
  の値で、起動係の配置がペインのコマンドに付ける（→
  [セッションの起動と管理 / セッション名と Remote Control](./sessions.md#セッション名と-remote-control)）。役割があるときは
  `role_format` の形で名乗り、無ければ `format` のまま。環境変数で切る形を規則には採らないが
  （上の却下した案）、名前は規則ではなく宛先で、役割は起動のたびにペインごとに決まるので、
  ここだけは環境から読む。取り下げたキー `role_env`（役割を読む変数の名前。今は常に `AGENT_ROLE`）は、書いてあっても無視する（消してよい）。
- `[git]` — git の規則 6 つ（全部ステージ・pathspec・force push・`--no-verify`・remote の branch を消す push と mirror・一時 index）のオン / オフ。
- `[launch]` の `worker_copy_files` — Worker のペインを開く・再起動するときに、Organizer の clone から Worker の clone へ写す、追跡しない
  ファイルの一覧（clone のルートからの相対。既定は `.env` で、空の一覧にすると写さない）。写し先を git が無視していなければ写さない。ふるまいは
  [セッションの起動と管理 / Worker の clone へのファイルのコピー](./sessions.md#worker-の-clone-へのファイルのコピー)にある。
- `[launch]` の `web_port` — `harness start --web` が ttyd に待ち受けさせる port（loopback の `127.0.0.1` だけ。既定は 7681）。複数のリポジトリで `--web` を使うときは、
  リポジトリごとに変える。ふるまいは [セッションの起動と管理 / ブラウザからの操作](./sessions.md#ブラウザからの操作)にある。
- `[git.pre_commit]` — commit 前に回す検査。`steps` に id と cmd を並べる。runner は言語を
  知らない（→ [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）。
  実行ファイルは、bootstrap を通しても通さなくても、起動した時点で呼び出し元の PYTHONPATH を環境から外すので、step にも
  PYTHONPATH は渡らない。PYTHONPATH の要る検査は cmd の側に書く（例: `PYTHONPATH=src pytest`）。
  step には git が hook に渡した環境（`GIT_INDEX_FILE` などの `GIT_*`）をそのまま渡すので、
  `git commit -- <パス>` の形でも step の `git diff --cached` はその commit に入る中身を読む
  （ハーネス自身の検査の工程は `GIT_*` を落として回す →
  [検査の考え方 / 点検が自分で壊れない形](./checks.md#点検が自分で壊れない形)）。
  - `key_check`（既定 true）は、足す行の鍵の形の確認を回すかを決める。`key_check_allow` はその例外である（→
    [検査の考え方 / commit 前の検査は言語を知らない](./checks.md#commit-前の検査は言語を知らない)）。
  - `enabled = false` は、commit 前の検査を全部止める。鍵の形の確認も回らない。`key_check = false` は鍵の形の確認だけを止める。

# 言語と GitHub と文書

- `[node]` — Node の道具を動かすかどうかと、リポジトリが回す検査（`[node.commands]`）（→ [言語ガードとツール](./languages.md#言語ガードとツール)・
  [言語ガードとツール / Node のチェックにコマンドを登録する](./languages.md#node-のチェックにコマンドを登録する)）。
- `[language] github` — GitHub に書く文の言語（`ja` か `en`）。対象は、Issue と PR の title と本文と comment と review、commit の
  メッセージ、Release の本文。書かない・空・言語でない値はリポジトリの言語で、言語でない値は点検（C33）が fail にする。書いた clone では、
  セッションの頭の知らせが値を言い、セッションの開始時の自動のバージョンアップの commit の件名もこの言語になる。文書は、書いても
  `[language] repository` の言語のまま。
- `[github]` — CI の workflow を使うか（`workflows`）。true（既定）のとき、ハーネスが管理する CI の workflow
  （`.github/workflows/harness-checks.yml`）を sync が届ける。false にすると sync は届けず（前に届けていれば次の sync が消す）、
  項目 GH-token は `disabled` になる（理由は agents-harness の docs/decisions/sync.md の「管理下の workflow は [github] workflows で断る」）。
  依存の脆弱性は workflow でなく、リポジトリの Dependabot alerts と security updates が見る（項目 GH が GitHub の API で読む。
  doctor は書かない）。取り下げたキー `dependabot`・`audit_runner`・`audit_level` は、書いてあっても無視する（消してよい）。
  - CI でハーネスを入れる工程（固定したバージョンを入れる bootstrap の工程。例 `.agents/harness/bin/bootstrap install`）には、
    その工程の env に job の token を `MISE_GITHUB_TOKEN: ${{ github.token }}` として渡す。secret は作らなくてよい。
    mise の github の backend は Release の資産を GitHub の API で取り、token の無い問い合わせは IP ごとに 1 時間 60 回まで
    なので、IP を共有する GitHub の用意した runner では、ほかのユーザが上限を使い切っていて 403 で失敗することがある。
  - 工程の env に置くのは、前の工程の jdx/mise-action が token を後の工程へ渡すとは限らないため。jdx/mise-action は
    v5.1.0 までは既定で workflow 自身の token を後の工程の `MISE_GITHUB_TOKEN` に書き出し、v5.1.1 からは既定では書き出さない
    （`persist_github_token` を true にすると書き出す。jdx/mise-action の Release の v5.1.1 の記述）。
  - 届ける workflow は github.com 向け。ほかの GitHub（GitHub Enterprise など）を使うなら、`workflows = false` にして自分で書く。
  - この形は doctor の GH-token が見る。workflow の job ごとにハーネスを入れる最初の工程を探し、その工程に job の token か
    secret が渡るかを見る。GitHub の用意した runner で token が渡らない工程は defect にする。読めない・確認できない形の工程は
    数えず、確認しない旨を注に出す（読める形の工程が 1 つも無ければ `skipped`）。渡した secret の在否とその権限は手元から
    見えないので、確認しない。
- `[docs]` — 文書の検査 4 本が共有する設定（→ [文書の書き方](./documentation.md#文書の書き方)）。
  `enabled = false` は、`harness docs`・`markup`・`terms`・`claims`・`drift` の 5 つを止める。
  - `require_anchor` — `.md` へのリンクに見出しを要求する。
  - `require_index_coverage` — 目次が `roots` 直下の見出しを取りこぼしていないか見る。
  - `require_adr_qualifier` — 外部の ADR を `<リポジトリ名> の ADR NNNN`（英語では `<リポジトリ名>'s ADR NNNN`）と
    書かせる。
  - `path_extensions` / `code_extensions` / `identifier_source_extensions` — 走査する拡張子。
  - `allow_suffix_match` — 既定 false（リポジトリルート相対の完全一致）。
  - `count_units` — 数えられる主張として拾う単位の語。既定は空。
  - `markup_allow_symbols` — 記号の規則だけから外す文字。単位のように、装飾ではなく内容である
    記号を落とさないための逃げ道。ファイル単位の除外と違って、そのファイルの他の規則は残る。
    表（`[docs.xxx]`）より前に置くこと。後ろに置くとその表のキーとして読まれる。
  - 除外の表 — `[docs.exempt]` / `[docs.exempt_dirs]` / `[docs.claims_exempt]` /
    `[docs.claims_exempt_dirs]` / `[docs.markup_exempt]` / `[docs.markup_exempt_dirs]`。
    検査しない .md とディレクトリで、ディレクトリの側は末尾 `/` 付きの接頭辞で引く。
    中身が毎日増減する置き場は、ファイル単位で列挙し続けると増えた分が黙って検査に入る。
    名前が外れる範囲を表す。接頭辞の無いものは共有（参照の実在と定期精査の両方）、
    `[docs.claims_exempt]` 系は定期精査だけ、`[docs.markup_exempt]` 系は記法だけ。
  - 宣言の表 — `[docs.path_placeholders]` / `[docs.identifier_placeholders]` /
    `[docs.script_placeholders]`。実在しなくてよいパス・ソースに無くてよい識別子・
    `package.json` の `scripts` に無くてよいコマンド名。最後の 1 つは言語ガードの内側で、
    ルートに `package.json` が無ければその検査ごと動かない。届けたハーネスの文書は派生リポジトリの検査の
    対象から外すので、ハーネスの文書が名指す名前をここに書く必要は無い
    （→ [検査の考え方 / ハーネス自身の検査は配る設定に置かない](./checks.md#ハーネス自身の検査は配る設定に置かない)）。
  - どちらの表も理由を書かないと足せない。

# dashboard の設定は [watch] の節に書く

`harness watch`（dashboard）と、doctor の項目 T15（claude と codex のバージョンの遅れ）が読む設定。使い方は、ハーネスの README の
dashboard の節にある。キーと既定値は書き写さず、[キーの一覧はコードが正本](#キーの一覧はコードが正本)の
`section_defaults` の `watch` を見る。ここには、キーを読むだけでは分からない写し方の決定を置く。

- マシンの群（sessions・quota・tools・services・ssh）は既定で on にする。`[watch]` が空でも、マシンの群だけが動く。ユーザごとの
  設定ファイル（ホームの下）は足さない。設定は 1 ファイルに保つため（→ [設定は 1 ファイル](#設定は-1-ファイル)）。
- セッションの活動の棒は、SESSION の節に従って出し、別のスイッチは持たない。設定に出すのは 1 目盛りの長さ（`session_tick_minutes`。分）だけで、
  目盛りの数は端末の幅、記号は固定にする。
  - 履歴は、生きているセッションの会話の記録（Claude の jsonl・Codex の rollout）の `timestamp` から組む。Claude は `user`・`assistant` の行がある分と
    `turn_duration` の区間、Codex は `task_started` から `task_complete`（か `turn_aborted`）まで。
  - 記録には承認待ちを示す行が無い。Claude の `tool_use` から `tool_result` までの間隔は、承認待ちと長い道具の実行で同じ形になる（測った条件: Claude Code
    2.1.283〜2.1.301・codex-cli 0.162.1、2026-10-16、このマシンの記録。57.6 時間・3,556 行の記録を含む）。だから目盛りは busy・idle・無しの 3 つで、
    waiting は右端の 1 目盛りにだけ、そのセッションの STATUS が waiting のときに載る。
  - 0 と 1 日（1440 分）を超える値は、既定の 20 と読む。
- マシンの資源（マシンの CPU・メモリ・負荷と、セッションごとの CPU・メモリ）は、既定で on にし、キーは `resources` の 1 つだけにする。読む間隔は別のキーにせず、セッションの読み（`--sample`）と同じ。
  - 読みはセッションの読み手が毎回持つ `ps` の表を使い、その木の下のプロセスの `/proc/<pid>/stat` だけを読む。測った費用は、セッション 13 本・約 70 プロセスで 1 回 0.6〜0.9 ミリ秒で、`ps` の 21 ミリ秒より小さい。だから止める必要があるのは、`/proc` を読むこと自体でなく、画面の桁を使いたくない場合に限る。
  - `/proc` の無い OS（macOS）では、設定に依らず何も出さない。
- Worker の担当（`harness tasks`）の表示と知らせは、既定で on にし、キーは `tasks` と `task_idle_minutes` の 2 つにする。
  - `tasks` が true のとき、セッションの表が担当（Issue と段階）の桁を、担当を持つセッションが在るときだけ出し、watch が、担当中の Worker のセッションが 3 分途切れず無いときと、報告しないまま `task_idle_minutes` 分 idle でいるときに、そのリポジトリの Organizer へ、段階ごとに 1 回だけ知らせる。付け替えも再起動もしない。担当を使わないリポジトリには、桁も知らせも出ない。
  - `task_idle_minutes` の既定は 30 で、0 にすると idle の知らせだけを止める（セッションが無い知らせは残る）。idle の長さは、セッションが idle になった時刻と、担当の段階が始まった時刻（割り当て・差し戻し）の、遅い方から数える。担当を伝えたメッセージが保留の間は数えない。30 の理由と、測った返事の間隔は、agents-harness の決定の記録 tasks にある。
- 決まった時刻の依頼の配信は、既定で on にし、キーは `[watch]` の `schedule` の 1 つにする。依頼そのものは別の節 `[schedule]`（`late_hours`・`items`）に書き、既定は依頼が 1 件も無い。
  - `schedule` が true のとき、watch が、`[schedule]` の依頼のうち、マシンの持ち主が `harness schedule approve` で承認した定義だけを、決まった時刻にそのリポジトリの Organizer へメッセージで届ける。届けるのは文だけで、コマンドもスクリプトも実行しない。依頼の文は commit されるので、承認していない依頼と、直した依頼は届かない（置き場・形・理由は agents-harness の決定の記録 schedule にある）。`harness watch --once` は届けない。
  - 依頼は `[[schedule.items]]` の表の配列で書く。`late_hours`（既定 12）は、時刻から何時間までなら届けるかで、過ぎた回は逃したことだけを記録する。
- watch が動くディスクの空きの知らせは、既定で on にし、キーは `[watch]` の `disk` の 1 つにする。線の値（空きが全体の 10%）のキーは作らない。
  - `disk` が true のとき、watch が、資源が読むファイルシステム（watch を起動したディレクトリが載っているもの 1 つ）の空きが全体の 10% 未満になったときに、そのリポジトリの Organizer へメッセージで 1 回だけ知らせる（`MACHINE` の行が黄になる線と同じ）。空きが線以上に戻ってまた下回ったときは、前の知らせから 1 時間がたった時点でまだ下回っていれば、その時点で知らせる（知らせは 1 時間に 1 通まで）。知らせるだけで、何も消さない。
  - 資源を読まない（`resources` が false）ときは、空きを読まないので、知らせも無い。`harness watch --once` は知らせない。覚えるのは watch の記憶だけなので、起動し直したときに空きがまだ低ければ、また知らせ、同じマシンで watch が 2 つ動けば 2 通届く。
- イベントの記録（watch が書く、構造を持つ記録）は、既定で on にし、キーは `events` と `events_keep_days` の 2 つにする。
  - `events` が true のとき、watch が、セッションごとの状態の変化・quota のウィンドウの動き・書き手が居る印を、clone の外の月ごとのファイルに書く（置き場・形・理由は agents-harness の決定の記録 events にある）。マシンの上で書くのは同時に 1 つの watch だけで、何を記録するかは、書いている watch 自身の設定に従う（quota を読まない watch は quota を書かない）。`harness watch --once` は書かない。
  - `events_keep_days` の既定は 90 で、月が終わってからその日数を過ぎた月のファイルを、書いている watch が消す。消した数と名前は画面のイベントに出る。
- 画面の推移（quota のウィンドウごとの直近の推移と、セッションの活動の棒の過去の待ち）は、既定で on にし、キーは `trend` の 1 つにする。
  - `trend` が true のとき、画面が、quota の各ウィンドウの行の末尾に 12 桁の推移を、セッションの活動の棒の過去の目盛りに、イベントの記録が見た待ちを描く。どちらも、イベントの記録（上の `events`）を読むだけで、書かない。false にすると、桁も、過去の待ちも、記録の読み込みも止まる。
  - 出す期間は設定に出さず、ウィンドウの名前の末尾（`5h`・`7d`）が言う長さにする（読めない名前は 1 日）。ウィンドウごとに値の動く速さが違い、1 つの値では 7d の行が平らに見えるため。読む量と、値が無い区間の扱いは、agents-harness の決定の記録 events にある。
- clone の群（origin の pull と dev サーバの再起動）は既定で off にし、origin の取り込み（`pull`）と dev サーバの面倒を見ることを別に決める。
  - `pull` は origin を取り込むスイッチ（fetch・merge・install・再起動・afterPull）で、dev サーバの面倒を見るスイッチではない。
    設定に書いたサーバ（`[[watch.servers]]`）と `--start` のサーバは、`pull` の値にも、エージェントがその clone で作業している
    かにも依らず、状態の読み・操作・access の pane・起動時の起動の対象になる。dashboard が dev サーバを再起動する形は、もともと
    エージェントが編集する clone のためのもので、作業ツリーを書くのは merge だけだから。
  - `pull` を on にしても、このマシンのエージェントのセッションが作業している clone では、`watch` は pull だけを断る。想定する置き場は、
    配信用の別の checkout（人もエージェントも編集しない clone）。
  - 断る条件は `pull_allow_roles`（役割の並び。既定は空）で選ぶ。clone に居るセッション全部の役割（`AGENT_ROLE`）が、並びのどれかと
    完全一致するときだけ、pull を許す。空なら、エージェントが 1 つでも居れば断る（今までの形）。Organizer は Worker の作業を実装
    しないので、Organizer だけが居る clone への merge は、編集中のファイルを変える事故が起きにくい。`["organizer"]` と書くと、
    その clone で pull できる。
  - 役割が読めないセッションは、並びに何を書いても断る側にする。対象は、`AGENT_ROLE` を持たないセッション（手で起動した素の
    セッション）と、環境を読めないセッション。Worker かもしれないセッションの編集中のファイルを、当て推量で merge で変えない
    ため。起動係が起動した Codex のペインは `AGENT_ROLE` を持ち、セッションの行の `role` に出るので、並びに書けば許される。
    断る理由には、並びに無い役割と、役割が読めないものを区別して出す。
  - 並びに `worker` を書くことも妨げない。そのとき merge が Worker の編集中のファイルを変えるのは、書いたユーザの責任。
  - 許した clone でも、未 commit の変更が届くパスと重なるときの拒否と `pull_blocked` は、そのまま効く。Organizer が未 commit の
    変更を持っている間は、重なるパスの pull を止めて守る。
- clone の群のキーは、2 つの形に分ける。
  - 値が 1 つか文字列の並びのものは、平らなキーにして表にしない（`pull`・`pull_branch`・`pull_remote`・`pull_allow_roles`・
    `pull_blocked`・`pull_dependency_paths`）。`pull_blocked` の項目は `<接頭辞>=<理由>` の文字列で、値の中の `=` より前が接頭辞になる。
  - 欄を持つものは、表の配列にする（`[[watch.after_pull]]`・`[[watch.servers]]`）。述語や closure の代わりに、
    接頭辞の一覧（`restart_paths`・`ignore_paths`）と argv の並び（`start`・`stop`・`probe`）を書く。
- 表の配列の行のキーも、T02 が見る。T02 の走査は配列の中を見ないので、行のキーは config の `ROW_KEYS` に別に持つ。これが
  行のキーの正本で、`watch` の読み手も同じ一覧で行を読むので、点検と読み手が食い違わない。綴り間違いは
  `watch.servers[2].restart_pathes` の形（番号は 1 から）で報告する。
- clone の群の項目の打ち間違いが失うのは、その項目だけ。dashboard は停止せず、項目を除いて理由を 1 行出す。マシンの群の節（tools・
  services）と同じ規則。
  - サーバの行は、`script` と `start` を同時に書けず、`restart_paths` と `ignore_paths` も同時に書けない。どちらも書かなければ、
    `ignore_paths` が空のときと同じで、見慣れないパスが再起動する側に倒れる。
  - `id` は log と pid のファイルの名前になるので、英数字と `.` `_` `-` だけにし、先頭は `.` にしない。重ねられない。
- イベントログ `watch.jsonl` は `log_dir` の下に置く。git が無視する場所を指すこと。
- 見張る対象は `<名前>=<値>` の文字列の並びで書く。空なら、claude と codex（`tool_repos`。値は Release を読む
  `<owner>/<repo>`）と、Claude と OpenAI の status ページ（`service_pages`。値は summary でなく page の最終の URL）を見る。
  最新の Release を読む API は `github_api`（GitHub Enterprise のサーバでは変える）。
- quota のウィンドウを開ける送信は、既定で off。plan の message を 1 通使うので、設定だけが on にする。キーは平らに並べ、表にしない。
  - `quota_session` と `quota_session_at` が両方の CLI に効き、`quota_session_claude` と `quota_session_codex` が CLI ごとに
    上書きする（空は上に従う・`on`・`off`。`_at` を足したキーはその CLI だけの時刻）。
  - 1 つのキーは自分の CLI だけを言う。`claude` を on にしても `codex` は on にならない。
  - 時刻を書くことは送信を頼むこと。自動の mode は切れ、並べた時刻の間は閉じたウィンドウは閉じたままになる。
  - 設定のキーとフラグの優先は `harness watch -h` に書いてある。
  - 送信は、ウィンドウを開けるだけなので、一番安いモデルを名指して送る。Claude は `--model haiku`、Codex は `-m gpt-6-luna`。
    ユーザ自身の `model` の設定では送らない。モデルを選ぶキーは持たない（オン / オフでなく値の選びで、足す理由が無い）。
    Claude を別名で書くのは、別名が CLI のバージョンごとの既定の Haiku に解決され、モデルの id が古くならないため。Codex には
    別名が無いので id で書く。
- token は、送り先を限る。
  - quota の token は、その CLI がマシンに書いた credentials から読み、発行元の endpoint にだけ送る。ログ・イベント・ファイルには
    残さない。
  - GitHub の releases/latest には、環境変数 `GITHUB_TOKEN`、無ければ `gh auth token` の token を、要求を出すときだけ header に
    載せる。送るのは GitHub 自身の API と、このマシンの address（127.0.0.1 と ::1 の http）だけで、`github_api` に別の host を
    書いたときは送らない。`github_api` はリポジトリ自身の設定なので、token の送り先を設定に任せると、派生リポジトリが自分の
    サーバを書いて、doctor を回した人の token を受け取れてしまう。

# 決まった時点で回すコマンドは [phase] に書く

`harness workers add`・`harness workers remove`・`harness tasks accept` と、Claude のセッションの開始が、設定の `[[phase.<フェーズ>]]` のコマンドを回す。
キーと既定値は書き写さず、[キーの一覧はコードが正本](#キーの一覧はコードが正本)の `section_defaults` の `phase` を見る。
ここには、キーを読むだけでは分からない決定を置く。置き場・形・理由・測った値は、agents-harness の決定の記録 phases にある。

- フェーズは 4 つで、既定はどれもコマンドが無い（何も回さない）。
  - `worker_add` は、`workers add` が clone を用意した後、ペインを開く前に回す。ディレクトリは足す Worker の clone。
  - `worker_remove` は、`workers remove` がペインを閉じた後に回す。ディレクトリは残る Worker の clone。
  - `task_accept` は、`tasks accept` が受け入れを記録した後に回す。ディレクトリは担当だった Worker の clone で、その clone のセッションが全部 idle のときだけ回る。
  - `session_start` は、Claude のセッションの開始の hook（`session-start-tools`）の最後に回す。そのセッション自身の clone で回る。Codex には SessionStart の hook の配線が無いので、Codex は回さない。
  - `tasks assign` と `restart` の前には置かない。動いているセッションのある clone を、別のプロセスが書く形になるため。
- 確認なしで回る。設定に書いたコマンドは、許可の規則で確認なしに通る下位コマンド（`harness workers`・`harness tasks`）から、また SessionStart の hook から回る。承認の仕組みは無い。信頼していない由来のリポジトリでは、`[[phase.*]]` を読んでから使う（ユーザの決定）。`harness phases list` が、回すものを出す。
- 回す定義は、HEAD に commit した設定のものだけで、作業ツリーの書きかけは回さない。Organizer の側の 3 つは Organizer の clone の HEAD、`session_start` はそのセッションの clone の HEAD を読む。設定に誤りがあるフェーズは、理由を言って何も回さない。
- 行は `command` と、`label`・`args`・`timeout_seconds`・`required` を持てる。`[[watch.after_pull]]` と同じ形（`label`・`command`・`args`）に、期限と失敗の扱いを足した。shell は通さず、`command` と `args` をそのまま起動する。環境は、その clone で `mise env` が解決するものと、`HARNESS_PHASE`・`HARNESS_PHASE_LABEL`・`HARNESS_PHASE_CLONE`・`HARNESS_PHASE_ORGANIZER_ROOT`（分かるときは `HARNESS_PHASE_WORKER`・`HARNESS_PHASE_ISSUE`）の変数。
- 失敗は警告して続け、`required = true` の行の失敗だけが元の操作を止める（`worker_add` はペインを開かない。`worker_remove` と `task_accept` は済んでいるので終了コードを 1 にするだけ。`session_start` には書けない）。期限を過ぎたコマンドは、子と一緒に止める。
- 動いているセッションのある clone では回さない。同じ clone で 2 つのフェーズは同時に回らない。出力の全文は、clone の外の `<state>/agents-harness/phases/<リポジトリ>/` に、新しい方から 20 件が残る。
- 長い掃除のコマンドは、動いている clone を壊さないことを、コマンドを書く人が確認する。このリポジトリの掃除の行（`profraw` の削除・`cargo clean -p`・`cargo build`）は、`cargo clean -p` が `target/debug/harness` も消し、build し直すまで、その clone の hook が起動できないので、`cargo build` で戻す。

# 作業の流れは [tasks] で選ぶ

Worker が作業を渡す流れ（既定のブランチへ push する形か、PR の形か）と、PR の merge の方法は、設定の `[tasks]` で選ぶ。
キーと既定値は書き写さず、[キーの一覧はコードが正本](#キーの一覧はコードが正本)の `section_defaults` の `tasks` を見る。
ここには、キーを読むだけでは分からない決定を置く。置き場・形・理由・測った値は、agents-harness の決定の記録 tasks にある。

- 流れは 2 つ。push の形は、Worker が既定のブランチで作業して push し、Organizer が push 済みの commit を読む。PR の形は、Worker が branch で作業し、本文に `Fix #<Issue 番号>` と書いた PR を出し、Organizer が PR の上でレビューして merge する。
- 既定は PR の形。`[tasks] flow` を書かないリポジトリは PR の形で動く。push の形で動かすリポジトリは、`flow = "push"` と書いて commit する。
  GitHub を使わないリポジトリ（origin が GitHub のリポジトリでない）は、`flow = "push"` を書くまで、PR の形の `harness tasks assign` が理由を出して止まる。
- 流れは、clone の HEAD に commit した設定から読む（作業ツリーの未 commit の値は読まない）。`harness tasks assign` が読んだ値を担当の記録に書くので、担当は割り当てたときの流れのまま進む。Worker の clone が commit した値が記録と違えば、`harness tasks brief` と `report` が警告する。
- PR の形で PR を作れないとき（origin が GitHub でない・`gh` が無い・ログインしていない）は、`harness tasks assign` と `report` が理由を出して止まる。push の形で動かすには、`[tasks] flow` に `push` を書く。
- PR の形のとき、guard が、Worker の clone から既定のブランチへの push を止める。branch への push・tag の push・Organizer の clone からの push は止めない。force push の規則は変えない。branch が既定のブランチの先頭を持たないときは、既定のブランチを branch に merge して push する（rebase して force push はしない）。
- GitHub への書き込み（PR を開く・review の comment・merge・branch を消す）は、役割が `gh` を自分で打つ。ハーネスは GitHub を読むだけで、書かない。review の状態（approve・request changes）には頼らず、担当の状態は `harness tasks` の記録だけが持つ。
- `merge_method`（`squash` か `merge`）は、Organizer が `gh pr merge` に渡す方法。squash の commit の件名と本文は、Worker が書いた PR の title と本文を、Organizer が読んで明示する。
- `push_check`（先頭にプログラムを書いた、文字列の並び）は、PR の形の Worker が push の前に回す検査。書かないときの値は、配る設定のコメントの行にある。clone の HEAD に commit した設定から読み、担当の記録には書かない。読めない値は、知らせが理由を言い、Worker に Organizer へ聞かせる。
- 役割を持つセッションには、セッションの頭の知らせが、このリポジトリの流れと、PR の形では Worker が push の前に回す検査を言う。役割文は「知らせが名指した検査」と書き、既定の値は役割文に写さない。

# 表示の言語は環境と設定で決める

ハーネスの出力（CLI の説明と結果・deny の理由・hook の知らせ・点検の文）は、日本語と英語を持つ。原文は日本語で、
英語は訳（agents-harness の src/agents_harness/locales/en/ の messages.toml と、`<下位コマンド> --help` の説明を持つ
help.toml。派生リポジトリへは届けず、実行ファイルに同梱する）。訳がまだ無い文面は日本語で出るので、移す途中は 1 つの
出力に 2 つの言語が混ざる。ハーネスのリポジトリでだけ回る開発用の下位コマンドの `--help` の説明は訳さない。

表示の言語は、上から順に見て最初に決まったものになる。決め方の正本は agents-harness の
crates/agents-harness/src/i18n/language.rs。

1. `AGENTS_HARNESS_LANG`（`ja` か `en`）。言語を示さない値は、無いものとして次へ進む。
2. `LC_ALL` → `LC_MESSAGES` → `LANG` のうち、最初に空でないもの 1 つ（`ja_JP.UTF-8` なら ja、`en_US.UTF-8` なら en）。
   `C`・`C.UTF-8`・`POSIX` と、対応していない言語は「指定なし」で、下位の変数へは降りずに次へ進む（POSIX の慣例）。
3. `[language] repository`。
4. コードの既定値（en）。

実行ファイルを起動する前に動く bootstrap の sh の知らせ（起動できない・build できない・mise を入れた）も同じ順で決める。
3 は、init が書く形の 1 行（`[language]` の節の `repository = "ja"` か `"en"`）だけを sed で読み、読めない形なら 4 に
なる。既定が en なので、読まないと ja の clone で起動できないときの知らせと guard の deny の文面だけが英語になり、実行ファイルの
言語と食い違うため。TypeScript の検査器は 3 を読まない。実行ファイルの下位コマンド
から起動するときは、実行ファイルが 3 まで見て決めた言語を 1 で渡すので、直接起動したときにだけ 1・2・4 で決まる。

`[language] repository` は、リポジトリに残る文面（commit の文面・設定の雛形の注釈）と、届ける文書と役割文の言語も
決める。こちらは環境では変えない。実行した人ごとに変えると、同じ
リポジトリの履歴と文書に言語が混ざるため。既定値は en なので、日本語を
使うリポジトリは `repository = "ja"` を書く。書いていなければ既定の言語が効いている旨を、点検（C33）が注で案内する。

キーの無い clone は、既定の言語（en）で読む。前に届けた言語（バージョンの固定ファイルの `language`）が既定と違っても、
`sync --to`・自動のバージョンアップ・`sync`・`template apply`・`install`・`init` は止めずに進む。キーを書かずに ja で
届けた clone は、sync を打つと en で届け直される。今の言語を保つなら、`repository` にその言語を書いてから sync を打つ。
新しく init する clone は、init が設定に `repository` を書く。

今この値で決まるリポジトリに残る文面は 6 つある。自動のバージョンアップの commit の文面（`[language] github` を書いた clone では、
その言語）、init が
書く設定の雛形の頭の注釈、自動のバージョンアップが commit できなかったときに git-dir に残す記録の頭の注釈、バージョンの固定
（.config/mise/conf.d/agents-harness.toml）の頭の注釈、バージョンの固定ファイル（.agents/harness/harness-pin.toml）の頭の注釈、
テンプレートを当てた記録（.config/agent-harness-template.toml）の頭の注釈。雛形とファイルのキーの行と、git-dir の記録の
欄の名前（`時刻:`・`バージョンアップ:`・`理由:`・`パス:`・`出力:`）は形式なので言語で変えない。設定の言語の違うセッションが書いた
記録も読めるようにするため。自動のバージョンアップの知らせと、記録の理由の欄の文は表示の言語で出る。init は設定の無い clone に雛形を
書くので、その頭の注釈は init が決めた言語（下の段落）になる。ファイルの頭の注釈は書くときの言語で描くので、言語を
替えても、在るファイルの注釈は次に書かれるまで前の言語のまま残る（バージョンの固定は init と sync --to が書くとき、
バージョンの固定ファイルは sync が新しく作るときだけ、テンプレートの記録は template apply が記録を書き換えるとき）。

届ける文書・役割文・skill と package.fragment.json は、この値の言語の訳が在ればその訳を、無ければ原文を、同じ届け先に
届ける（訳の置き場と
対応表の決まりは [文書の書き方 / 訳は原文の節と対で持つ](./documentation.md#訳は原文の節と対で持つ)）。sync は届けた
言語をバージョンの固定ファイル（.agents/harness/harness-pin.toml）の `language` に書く（この行の無い記録は ja で届けたものと
して読む）。この値を変えると、sync を打つまで `sync --check` に差が出て（点検の T10）、点検の C33 が届けた言語と設定の
言語の違いを fail で出す。sync を打てば直る。出力の中の文書の参照（文面の参照と点検の導入方法）も、表示の言語ではなく
この値の言語の文書の見出しを、その clone で開けるパス（派生リポジトリでは届けた先）で指す。

seed（README・AGENTS.md・設定の雛形など、初回だけ置くもの）も、この値の言語の訳が在ればその訳を、無ければ原文を当てる。
init は、リポジトリの言語を `--language` > 対象の clone の設定 > コードの既定値 の順に決め、設定の
雛形・届けるファイル・seed の 3 つに同じ言語を使い、雛形に `repository` の行を書く。在る設定は書き換えないので、
`--language` が設定の言語と違えば何も書かずに止まる。

作った後に言語を変えるときは、この値を書き換えて sync を打ち（届ける文書と役割文が替わる）、続けて
`template apply --check` で見てから `template apply` を打つ。seed を当てるまでの間は、seed の AGENTS.md の目次（前の
言語の見出し）が届けた文書の見出しに着かず、文書の検査（点検の C21）が落ち、点検の C33 が前の言語のバージョンのままの seed を
数えて fail で出す。

- 手を入れていない seed（当てた記録のバージョンのまま）は、古いだけとして新しい言語の今のバージョンに替わる。当てた記録の無い clone でも、
  どれかの言語の過去のバージョンのままなら同じ。
- 手を入れた seed は、当てた記録のバージョンが別の言語のバージョンなので 3 方向マージを当てず、「前に適用したバージョンが別の言語」として書かずに、
  新しい言語の今のバージョンを `tmp/` の下に出す。それに自分の変更を写して `template apply --resolved <パス>` で記録するか、
  `--overwrite <単位>` で単位ごと今のバージョンにそろえて、退避から自分の変更を写す。AGENTS.md（プロジェクト名と節を書き足す）と
  設定（`repository` の行を書き換える）は、ほぼ必ずこちらになる。

環境を設定より先に見るのは、設定がリポジトリで共有されるもので、見る人ごとの表示の言語を決める場所ではないため。
[ふるまいのオン / オフも設定に出す](#ふるまいのオン--オフも設定に出す)の「環境変数で切る形は採らない」は規則の
当たり方についての決まりで、表示の言語は規則の当たり方を変えない。判定・値・終了コードと、点検の `--json` のキーと
値は言語で変えない。`[session]` の `{role}` を環境から読むのと同じ扱いになる。

`AGENTS_HARNESS_LANG` は、判定表が実行ファイルを起動するときに言語を固定するためにある（判定表は日本語の文面を比べる）。
`LC_ALL=C` で固定しないのは、子の git などの文面まで変えてしまうため。git・mise・cargo など、ハーネスの外の道具の文面は
ユーザの locale のままにする。ハーネスが自分の出力を読む開発用の道具（harness-only・check-derived）は、人向けの行では
なく点検の `--json` を読む。

# エージェントの間のメッセージの言語は設定で決める

エージェントが互いに送るメッセージは、`[language] message`（`ja` か `en`。既定は `en`）の言語で書く。対象は、Organizer と Worker の間・
リポジトリをまたぐ Organizer の間・割り当てと報告と差し戻しの本文。Issue・commit の文面・文書・PR の title と本文と comment は対象でない。
文書はリポジトリの言語（`[language] repository`）で、ほかは `[language] github` の言語（書かないときはリポジトリの言語）で書く。ユーザへの応答の言語は別のキー（→ [ユーザへの応答の言語は役割ごとに設定で選ぶ](#ユーザへの応答の言語は役割ごとに設定で選ぶ)）。

- 表示の言語（ユーザが読む画面と CLI の出力の言語）とは別のキーで、表示の言語は変えない。メッセージの言語は `[language] repository` と
  同じく、環境では変えず、設定だけで決める。環境で変えると、同じリポジトリのエージェントの間で言語が揃わなくなる。
- エージェントが書く本文は、役割文の規則で伝える。役割文は固定の文なので「設定の言語（既定は英語）」までを言い、このリポジトリの
  値は、役割を持つセッションの頭と、会話の圧縮の後と、`/clear` の後の新しい会話に、セッションの頭の知らせが 1 文で言う。役割を持たないセッションと、
  SessionStart の配線が無い Codex は、[メッセージの内容と宛先](./multi-agent.md#メッセージの内容と宛先)の規則で読む。
- ハーネスが組み立てる本文も、この値の言語で書く: `harness tasks assign`・`report`・`reject` が付ける文、watch が Organizer へ送る
  知らせ（担当が報告しないまま idle・担当のセッションが無い・ディスクの空きが少ない・予定の配信の 1 行）と、Codex の送り箱の件を届けられなかったときに `harness` が送り手へ返す答え。watch は 1 つのプロセスで複数の
  リポジトリを扱うので、その知らせの言語は、知らせが扱うリポジトリの設定から読む。`harness schedule` でユーザが書いた依頼の本文は
  訳さない。
- 表示の言語に依らず英語で出すもの: ペインへ打つ通知の 1 行（`[harness message] m-… arrived from …`）と、動かされた Claude が受け取る同じ行（hook message-wait）。
  `harness message` と `harness tasks` の下位コマンドの標準出力と標準エラー出力（`send`・`read`・`list` と、`assign`・`reject`・`accept`・`withdraw`・`report`・`list`・`brief` の結果・断り・引数の誤り。
  `read` の頭の行と `list` の表を含む）。読み手はエージェントで、本文が英語（既定）のとき、枠だけが日本語だと 1 つの画面に 2 つの言語が混ざるため。
  実装は、この 2 つの下位コマンドが出力の前に、表示の言語を英語に固定する（環境と設定の表示の言語は変えない）。`--json` のキーと値は、もともと言語で変えない。
- 表示の言語のままのもの: この 2 つの下位コマンドの `--help`（使い方の文書）・`harness watch` の画面と `harness sessions`（人が読む画面）・hook の出力（上の通知の行を除く）・
  セッションの頭の知らせ。
- 日本語で書く clone は `message = "ja"` を書く。書かなければ既定の英語が効いている旨と、値が言語でないときの fail を、点検（C33）が見る。

届いたメッセージを訳す機能は持たない。受け手は別の言語のメッセージもそのまま読み、返すときは届いた言語に合わせず、設定の言語で書く。

# ユーザへの応答の言語は役割ごとに設定で選ぶ

Organizer と Worker がユーザへ書く応答は、役割ごとのキー `[language] organizer_reply`・`[language] worker_reply`（`ja` か `en`）の言語で書く。

- 応答は、セッションが会話でユーザへ書く文: 答え・ユーザへの報告・ユーザへの質問（AskUserQuestion を含む）。応答でないもの: Issue と Issue の comment・commit の文面・
  PR の title と本文と comment（`[language] github` の言語。書かないときはリポジトリの言語）と、文書・コードの注釈（リポジトリの言語）。エージェントの間のメッセージは `[language] message` で決まる。応答の中に引く道具の出力は訳さない。
- 書かない・空・言語でない値: リポジトリの言語（`[language] repository`）。キーが無かったときの書き方と同じなので、何も書かない clone のふるまいは変わらない。言語でない値は、点検（C33）が値を理由にして fail にする
  （黙ってリポジトリの言語が効くと、書き間違いが何も言われずに無視されるため）。メッセージの言語と同じく、環境では変えず、設定だけで決める。
- 値は、役割を持つセッションの頭と、会話の圧縮の後と、`/clear` の後の新しい会話に、セッションの頭の知らせが 1 文で言う（自分の役割のキーの値だけ）。役割を持たないセッションと、SessionStart の配線が無い Codex は、
  役割文とこの節で読む。
- Organizer だけ日本語で、Worker は英語にするなら、リポジトリの言語が `en` のまま `organizer_reply = "ja"` と `worker_reply = "en"` を書く。
