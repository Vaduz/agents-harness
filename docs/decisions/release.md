# release・tag・バージョン・CI・配布の決定

バージョンの名前と tag の打ち方、GitHub Release と資産、CI の起動条件の決定を置く。手順の全体は
[docs/release.md / Release の手順](../release.md#release-の手順)にあり、ここには手順の理由と測った値を書く。

# CI は手動起動だけにして、無料枠を使い切らない

- 後の決定が変えた点: Release の資産を作る release.yml を外し、tag の push で起動する workflow は無くなった。残る workflow は、非公開の間は job が起動しない（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: 検査の workflow（`.github/workflows/checks.yml`。後に外した。下の「このリポジトリの CI ではテストを実行せず、検査の workflow を置かない」）は、main への push・pull_request・手動で起動していた。このリポジトリは private で、
  GitHub Actions の無料枠は月 2,000 分。2026-09-26 の測定（課金の使用量の API と run の一覧）では、同じ月のアカウント全体の使用量が
  2,084 分で無料枠を超え、最新の push 2 本の run は job が起動せず失敗した（GitHub の注記は、支払いの失敗か利用上限の引き上げが
  必要なため job を開始しなかった、という内容）。重い工程（判定表の工程と派生の clone の工程）を外す前の workflow は 1 本 40〜49 分
  （最長の例は 48 分 50 秒で、判定表の工程が 37 分）、外した後は残る工程だけで 2 分程度（その工程は 1 分 25 秒）だった。
  複数の Worker が main へ続けて push する運用では、push のたびに回すと本数が読めない。
- 決定: このリポジトリの CI の workflow は、push と pull_request では起動しない。起動は手動（workflow_dispatch）か、Release の資産を作る
  release.yml の tag の push だけにする。起動するのは Organizer で、tag の push と release.yml の試し run は、ユーザに確認してから起動する。
- 理由と却下した案: 起動の条件をどこまで絞るかは、ユーザの指示が「必要なときだけ」で、手動だけにする案（採用）と、tag や特定の path に限る案があった。
  前者は本数が起動する人の判断だけで決まり、読める。
- 出どころ: 2026-09-26。ユーザが「必要なときにしか実行しない」と指示し、Organizer が手動だけにする案を選び、Worker が実施した。

# このリポジトリの CI ではテストを実行せず、検査の workflow を置かない

- 後の決定が変えた点: release.yml と `.github/dependabot.yml` を外した。action の更新 PR の扱い（release.yml の試し run）は無くなった。Mac の起動の確認の workflow は action を使わない（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: ユーザの判断（2026-10-24、原文）は「CI でテスト回したら一瞬でトークンなくなるのでなしで。」だった。検査の workflow（checks.yml）は、
  harness を build し、`check --harness`（Rust のテストを全部実行する）と `check-derived`（ja と en）を実行していた。手動の run（2026-10-15、main、ubuntu-latest）は
  全体で 9 分 40 秒で、工程別は rust build 77 秒・rust test 227 秒・run-checks 219 秒・check-derived 18 秒・check-derived (en) 23 秒だった
  （rust test の工程は、同じテストを 2 度実行していたので、その後に外した。→ docs/decisions/languages.md の「check --harness の工程に Rust のテストの対象を全部入れて、抜けを単体テストで止める」）。手元（32 コア、ほかのセッションが動いている状態）の
  `check --harness` は 134 秒だった（2026-10-24）。規則は、Organizer が checks.yml を起動する時期を「Issue を閉じる条件に CI の結果を置いたとき・バージョンの
  tag を打つ前・ユーザが指示したとき」とし、Dependabot の action の更新 PR を、その branch で 1 回起動して通ってから merge するとしていた。この規則どおりに起動すると、
  CI の上でテストが回る。
- 決定: checks.yml を置かない。このリポジトリの CI ではテストを実行しない。検査は commit 前の hook（`check --harness`）が手元で実行する。
  Issue を閉じる条件や tag の前の確認に、CI の結果を置かない。
  - `check-derived` は手元で実行する。seed・init・sync・template の実装を変えた Worker が完了報告の前に、Organizer が tag を打つ前に、ja と en の 2 回実行する
    （手順は docs/development.md の「派生リポジトリの形での確認」）。
  - Dependabot の action の更新 PR（`.github/dependabot.yml` は残す）は、action のリリースノートを読み、破壊的変更が無ければ merge する。
    major の更新は、ユーザに確認してから、その branch で release.yml の試し run を 1 回起動し、通ってから merge する。
    major でない更新で release.yml が壊れたかは、次の tag の push の run で分かる。tag の push の run は tag が指す commit の workflow の定義で動くので、
    定義が壊れていたときは `gh run rerun --failed` では直らず、直した commit に新しい tag を打つ。
  - 派生リポジトリへ届ける CI の seed（`src/agents_harness/template/.github/workflows/checks.yml.seed`）は変えない。seed の CI は手動起動で、`check` を実行する。
    `[git.pre_commit] steps` の既定は空で、テストは実行しない。README の steps の例に置いた coverage の工程（lane は heavy）を steps に置いた派生リポジトリでは、
    lane は工程を並べる区分にすぎず `check` は絞らないので、そのリポジトリのテストが実行される。実行するかは、派生リポジトリの持ち主が steps で決める。
    追記（2026-12-30）: この記述は、当時の例では成り立たなかった。例のステップは `--always` が無く、何も stage していない CI ではテストを実行しなかった。今の例は
    `coverage --always` である（→ docs/decisions/languages.md の「steps の例の coverage は --always を付け、テストの実行を兼ねる」）。
- 理由と却下した案: 理由は、上の症状の実測（無料枠と実行時間）と、ユーザの判断。却下した案:
  - checks.yml を build と check-derived（ja・en）の 2 工程だけにして残す案。見込みは約 2〜3 分（rust build 77 秒と check-derived の 41 秒）で、手動起動のままにできる。
    採らない理由は、workflow・道具を入れる工程・Dependabot の対象の保守が残るのに対し、同じ確認を手元で 1 分ほどで実行できるため（Organizer の判断）。
  - checks.yml を残して手動起動のままにする案。ユーザの判断に反する。
  - Dependabot を止める案。action の更新が止まり、届ける dependabot.yml の seed との形も食い違う。
  - Dependabot の PR を CI で確認する案。確認する workflow が無くなったので、成り立たない。
  失うもの: 道具を入れた新しい clone と実ネットワークで実行する確認と、hook を入れ忘れた clone から来た commit を CI で見つける確認。
- 出どころ: 2026-10-24。ユーザの判断（原文は上）。Organizer が checks.yml を置かない案を選び、Worker が実施した。

# リリースの前に tag の名前とバージョンを照合する release-check を回し、tag は検査では打たない

- 症状（実測）: 2026-09-27 の時点で、tag の名前とバージョンを照合する手段が無かった。既存の tag は写しの形の最後のバージョンと、実測用の 2 つ
  だけで、実測用の 2 つはバージョンの文字列が同じ 0.2.0 のままだった。バージョンの文字列だけでは tag を見分けられない。
- 決定: 開発用の下位コマンド `release-check <tag>` を作る。ハーネスのリポジトリでだけ回る。見るのは、名前の形
  （`v<メジャー>.<マイナー>.<パッチ>`。数字の先頭に 0 を付けない）・バージョンの一致（Cargo.toml）・その tag が手元にも origin にも無いこと・ほかの tag より新しいバージョンであること・作業ツリーが clean（追跡していない
  ファイルも数える）であること・HEAD が origin の main と同じかその祖先であること。合わないものは理由を並べて終了コード 1。
  使い方の誤りと、ハーネスのリポジトリでない clone は 2。origin へは `git ls-remote` で問い合わせるだけで、fetch も tag も打たない。
  tag を打つのは Organizer がユーザに確認してから。
  - `--branch <名前>`（既定は main）で、main 以外の保守の branch から打つ tag も照合できる。値が無い・空・`-` で始まる・2 度渡す
    は使い方の誤りで 2。main 以外を渡すと、HEAD は origin のその branch と同じかその祖先であることを見て（main の代わり）、
    新しさは、同じ `v<メジャー>.<マイナー>` の系列の tag とだけ比べる。
- 理由と却下した案: 下位コマンドそのものを `check --harness` の工程に入れない。tag を打った後は「tag がまだ無い」が偽になり続け、
  commit の前は作業ツリーが clean でないため。判定表だけを `check --harness` の工程に入れる（当時の判定表は 18 件。clean の条件・origin の
  tag の確認・祖先の判定のそれぞれを外すと落ちることを確認した）。置き場は、開発にだけ使う道具は配る package に入れない
  という決まりに沿った。系列で絞るのは、保守の branch から打つ前の系列の tag を、main の新しい系列の tag と比べて、
  古いとして落とさないため。判定表は、系列の外の新しい tag が在っても通ること・系列の中の新しい tag が在れば落ちることの対を持つ。
- 出どころ: 2026-09-27。Organizer が置き場を了承し、Worker が実施した。`--branch` と系列の比べは 2026-10-01 に足した。
  Organizer が承認し、Worker が実施した。
- 追記（2026-12-29。docs/package.md から移した却下した案）:
  - バージョンは Cargo.toml に固定で書く。git の tag から導く形は採らない。
- 追記（2026-12-30。`release-check -h` と `release-assets -h` から移した理由）:
  - エントリーポイント（bootstrap の sh）は照合の対象にしない。`sync` が中身で一致させる配布するファイルで、バージョンを持たないため。
  - `release-assets` は名前の形と Cargo.toml のバージョンを照合しない。照合は `release-check` が行う。

# Release は、テスト用の Release を含めて、ユーザの承認を得てから公開する

- 症状（実測）: 2026-12-29 の時点で、手順の文書には、テスト用の Release の公開に承認が要ることが書かれておらず、「Release は毎回ユーザの承認を得てから
  公開する」という決定の記録も無かった。
- 決定: Release は、テスト用のものも含めて、ユーザが承認した後にだけ公開する。承認は Release ごとに、公開になる最初の操作（tag の push。テスト用の Release では `gh release create`）の前に得る。アセットを作るだけなら
  承認は要らない。公開の後の Organizer のマシンの固定の書き換えは、今のまま聞き直さない（→
  [Organizer のマシンの固定は公開の後にユーザに聞き直さずに書き換える](#organizer-のマシンの固定は公開の後にユーザに聞き直さずに書き換える)）。
- 理由と却下した案: テスト用の Release を承認の対象から外す案は採らない。テスト用でも公開され、公開した tag の名前は二度と使えない。
- 出どころ: ユーザの決定（Release の公開の承認は 2026-11-08）。2026-12-29 に Organizer が伝え、Worker が記録した。

# tag ごとに GitHub Release を作り、バージョンなしの導入と mise upgrade を最新へ向ける

- 後の決定が変えた点: ユーザの CLI は、バージョンを指定した `mise use -g github:Vaduz/agents-harness@<バージョン>` で入れ、同じ形でバージョンアップする。以下のバージョンなしの導入と `mise upgrade` の形は、当時の決定（→ [docs/upgrade.md / CLI をバージョンアップする](../upgrade.md#cli-をバージョンアップする)）。
- 症状（実測）: 2026-09-29（mise 2026.8.10・uv 0.12.15・git 2.43.0。置き場は作業ディレクトリの下に閉じた）に、バージョンなしの
  `mise use -g pipx:Vaduz/agents-harness` を測った。Release が 1 つも無い間は、通るが、入るのは最新の tag ではなく既定の branch の
  先頭だった（direct_url.json に requested_revision が無い）。`mise ls-remote` は何も出さず、`mise upgrade` は「no latest version
  found」でバージョンアップされなかった。tag と同じ名前の Release を 2 つのバージョンに作ると、`mise ls-remote` は Release のある 2 つだけを出し、
  バージョンなしの導入は最新の Release のバージョンを入れ（requested_revision が tag）、`mise upgrade` は古いバージョンから最新へバージョンアップした。
  mise の既定の minimum_release_age（24 時間）のため、Release の作成から 2 分後には、`mise ls-remote` は新しい Release を隠し、バージョンなしの
  導入は「no versions found ... matching date filter」で落ちた（設定を 1m にすると見え、2h にすると隠れた）。
- 決定: tag を打つときは、同じ名前の GitHub Release も作る（`gh release create <tag> --verify-tag`。Organizer が作る）。導入の正の形は、
  バージョンを書かない 1 行をユーザの端末にグローバルに入れ、最新を `mise upgrade` でバージョンアップする形とし、README の先頭に置く。バージョンを固定するとき、
  公開から 24 時間以内のバージョンをすぐ入れるときは `@<tag>` を付ける。
- 理由と却下した案: mise は Release からバージョンの一覧と最新のバージョンを解くので、Release が無い tag はバージョンなしの導入と `mise upgrade` に選ばれない。
  却下した案: 設定ファイルにバージョンを手で書く形を正とする案（ユーザの決定で、コマンド 1 行の導入を正にした。手で書く形は補足に残した）。
  tag を付けた 1 行を正とする案は、Release を作る形でバージョンなしが動くと測れたため採らなかった。tag ごとに Release を作る決まりは、現在の導入の手段（mise の github backend）が
  資産を Release から取るので、必要である。
- 履歴: v0.1.0 は写しの形の最後のバージョンで、v0.2.0 が package の形の最初のバージョン。当時のリポジトリは、ハーネスを分ける前のテンプレートのリポジトリの
  履歴をそのまま引き継いでいて、分ける前のバージョンもその履歴にあった。公開のリポジトリは 2.55.0 の内容から始めていて、それより前の履歴は非公開のリポジトリにある。
- 出どころ: 2026-09-29。ユーザが決め、Organizer が実測し、Worker が文書に反映して測り直した。

# linux と macOS（apple-darwin）の資産を Release に付ける

- 後の決定が変えた点: Linux の資産は musl の静的リンクから glibc 2.17 以上向けの動的リンクに替わった（→ [Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。以下の musl の記述は、当時の決定と測定。
- 後の決定が変えた点: macOS の runner での資産の build と動作の確認は無くなり、Release の資産は手元で作る（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 後の決定が変えた点: x86_64-apple-darwin の資産は付けなくなった（→ [Release の資産から x86_64 の macOS（Intel の Mac）向けを外す](#release-の資産から-x86_64-の-macosintel-の-mac向けを外す)）。
- 症状（実測）: 設計は mac と linux を対象にしていたが、2026-10-01 にユーザが macOS を後回しにし、まず linux
  （x86_64・aarch64 の musl）だけで進めると決めた。Linux から apple-darwin（aarch64・x86_64）へのクロスビルドは cargo-zigbuild で
  通っていた（aarch64 には ad-hoc の署名が付き、minos は 13.0）。mac での実行の確認は行っていない。
- 決定: Release の資産に apple-darwin の 2 つ（aarch64・x86_64）を足す。2026-10-02 にユーザが資産の作成の対象に入れ、ustar を Rust で
  書く形（GNU tar に依存せず、macOS でも作れる）に改めた。v1.0.3 の Release で、Linux のマシンから cargo-zigbuild で build して付け
  （SDK の探索で xcrun が無い旨の警告が出たが build は通った）、tag なしの試し build と tag からの build の sha256 が 4 つとも一致した。
  対象の一覧の正本は release-assets のコードで、書き写さない。
- 理由と却下した案: 資産は arch ごとに選ばれるので universal2 は置かない。CI の macOS の runner は、無料枠を 10 倍で数えるので使わなかった
  （2026-10-06 にユーザが決めて、Release の資産の build と動作の確認にだけ使う。下の「Release の資産は tag の push で GitHub Actions が build して draft の Release に付ける」）。残る確認: ユーザの mac で `mise install github:Vaduz/agents-harness@<tag>` と `harness version`、
  aarch64 の ad-hoc の署名が起動を止めないか、mac で動かない箇所の洗い出し。洗い出しの対象は、`/proc` を読む restart の判定
  （起動時刻を linux の CLOCK_BOOTTIME で読むので、macOS では別の読み方が要る）・tmux の有無・mise の置き場の形・bootstrap が macOS の既定の sh（bash 3.2 の POSIX モード）で動くこと。
- 出どころ: 2026-10-01（後回し）・2026-10-02（資産に加える）のユーザの決定。2026-10-04 に Organizer が v1.0.3 の資産を付けた。
  mac での確認は未実施だった（2026-10-06 に、ユーザが runner での確認に替えた）。

# Release の資産は cargo zigbuild で作り、同じ commit から同じバイト列になる形にする

- 後の決定が変えた点: Linux の資産は musl の静的リンクから glibc 2.17 以上向けの動的リンクに替わった（→ [Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。以下の musl の記述は、当時の決定と測定。
- 後の決定が変えた点: 公開の前の資産と導入の確認は、rc の Release でなく、バージョンを変えない試験用の Release で行う（→ [公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。
- 後の決定が変えた点: tar.gz の中身は `harness` の 1 本ではなく、`harness` と表示のファイル 3 つになった（→ [Release の資産に第三者のライセンスの表示を入れる](#release-の資産に第三者のライセンスの表示を入れる)）。以下の決定は、その形に書き直してある。
- 後の決定が変えた点: 2026-10-04 の変更から 2026-10-22 の直しまで、build の置き場が違うと linux の資産が、macOS の資産は同じ場所でも、同じバイト列にならなかった。直して測り直した（→ [Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする](#release-の資産はbuild-の置き場cargo-の置き場macos-の-uuid-に依らず同じバイト列にする)）。
- 症状（実測）: 2026-10-01 の時点で、Release の資産を作る手段は無く、手順（バージョンアップする → release-check → tag → build → tar.gz →
  Release に付ける）の build と tar.gz の部分が手作業の想定だった。release-check は prerelease の tag（`v1.0.0-rc.1`）を受けなかった。
- 決定: 開発用の下位コマンド `release-assets <tag>` を作る。作業ツリーが clean で、手元の tag の commit が
  HEAD と同じで、build の道具（zig と cargo-zigbuild）を起動できることを見てから、対象の target を build し、すべて build できてから
  資産を書く。tar.gz は直下に harness（0755）と、表示のファイル 3 つ（0644）で、所有者 0/0・ファイルの時刻は tag の commit の時刻・圧縮は `gzip -n`。
  書いた後に中身と、このマシンで展開した harness の `--version` を tag のバージョンと照らし、合わなければ資産を消す。Release に付けるのは
  tar.gz で、sha256 は手元の記録とし、upload の後に API の digest と照らす。tag を打たずに確認するときは `--no-tag`
  （HEAD から作り、バージョンは照らさない。tag が無いときに HEAD へ黙って切り替えない）。release-check は、semver の prerelease を付けた名前を
  受け、バージョンは名前に揃え、新しさは semver の順で比べる（数の並びが同じなら prerelease の無いほうが新しい）。
- 理由と却下した案: 同じ commit から作れば同じバイト列になることで、別のマシンの build が一致するかを見て資産を確認できる。
  2026-10-01 の測定（GNU tar 1.35・gzip 1.12・zig 0.15.2・cargo-zigbuild 0.23.4・rust 1.98.1・mise 2026.8.10）では、2 回の build
  （2 回目の前に build の置き場を消した）の sha256 が一致し、別の clone でも同じバイト列だった。1 つの target の build は 48〜58 秒。
  同じバイト列になるのは、同じバージョンの道具のときだけなので、道具のバージョンを記録する。後に ustar を Rust で書く形に替わり、GNU tar のバージョンへの依存は
  無くなった（macOS の資産を足したとき）。prerelease の tag の Release には prerelease の印を付け、Latest にしない（rc の Release で確認するのは資産と導入だけ）。
- 追補（zig の linker の警告）: cargo-zigbuild の build は、zig の linker の `warning: linker stderr: ignoring deprecated linker optimization setting '1'` を cargo の警告として出す。
  zig 0.15.2・cargo-zigbuild 0.23.4・rust 1.98.1 で、2026-10-01 に測った。build は終了コード 0 で終わる。
- 追記（2026-12-29。zig の linker の警告）: zig 0.17.1・cargo-zigbuild 0.25.1・rust 1.101.0 の `release-assets <名前> --no-tag`（3 つの target）では、
  上の linker の警告は出なかった。出た警告は、aarch64-apple-darwin の build の MacOSX.sdk が見つからない警告だけで、build は終了コード 0 で終わった。
- 出どころ: 2026-10-01。Organizer が案を承認し、Worker が実施した。
- 追記（2026-12-29。docs/package.md から移した実測と条件）:
  - release-assets の資産の再現性（2026-10-01、このマシンの WSL2。GNU tar 1.35・gzip 1.12・zig 0.15.2・
    cargo-zigbuild 0.23.4・rust 1.98.1）。この clone を写した一時の clone で `release-assets v1.0.0-rc.1 --no-tag` を 2 回回し、
    2 回目の前に 2 つの target の build の置き場を消した（build し直し）。2 つの tar.gz の sha256 は 2 回とも同じだった。build は
    1 つ 54〜60 秒、全体で 1 分 49 秒。tar.gz は x86_64 が 2.2MB（中の harness は 5.2MB）、aarch64 が 2.0MB（4.4MB）。GNU tar で
    読むと、どちらも直下に harness の 1 本・-rwxr-xr-x・0/0・時刻が commit の時刻で、展開した x86_64 の harness は `--version` に
    答えた。先立って、別々の target の置き場で x86_64 の実行ファイルを 2 回 build しても sha256 は同じだった。
- 追記（2026-12-29。docs/package.md から移した事実）: ustar は Rust で書き、`gzip -n -9` で圧縮する（Rust の依存を足さず、GNU tar に
  依存しない）。

# Release の資産は tag の push で GitHub Actions が build して draft の Release に付ける

- 後の決定が変えた点: tag の push で build して draft の Release に付ける形をやめ、資産は Organizer が手元で作る。release.yml は外した（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 後の決定が変えた点: macos-15-intel の runner で作る x86_64-apple-darwin の資産を外し、release の job が付ける資産は 3 つになった（→ [Release の資産から x86_64 の macOS（Intel の Mac）向けを外す](#release-の資産から-x86_64-の-macosintel-の-mac向けを外す)）。
- 後の決定が変えた点: aarch64-apple-darwin の資産も ubuntu の runner で作り、macOS の runner は展開した実行ファイルの起動を確認するだけになった（→ [macOS の資産も ubuntu で build し、macOS の runner は起動の確認だけに使う](#macos-の資産も-ubuntu-で-build-しmacos-の-runner-は起動の確認だけに使う)）。
- 後の決定が変えた点: 展開した実行ファイルの `doctor` は、宣言してあるのに入っていない道具を一部実装がある（partial）にして終了コード 1 を返すので、確認の前に `install declared tools` の工程（`harness lint --install` と `mise install bun`）を足した（→ [doctor の判定は項目の状態 6 つと欄の値 4 つで返す](doctor.md#doctor-の判定は項目の状態-6-つと欄の値-4-つで返す)）。
- 症状（実測）: 2026-10-06 の時点で、Release の資産 4 つ（x86_64・aarch64 の linux-musl、aarch64・x86_64 の apple-darwin）は、
  Organizer のマシンが `release-assets` の cargo-zigbuild のクロスビルドで作り、`gh release create` で付けていた。apple-darwin の
  2 つは mac で一度も起動していない（aarch64 には ad-hoc の署名が付き、minos は 13.0）。mac で動かない箇所の洗い出しは、ユーザの
  mac での手の確認に頼っていた。リポジトリは private で、GitHub Actions の無料枠は月 2,000 分、macOS の runner は 10 倍で数える。
- 決定: workflow release.yml（後に外した） を足す。起動は `v*` の tag の push と、tag を打たず Release も作らない手動
  （workflow_dispatch の試し run）。資産は 3 つの runner で作る。ubuntu-latest が linux-musl の 2 つ、macos-15（arm64）が
  aarch64-apple-darwin、macos-15-intel が x86_64-apple-darwin。どの runner も `release-assets --target <target>` を呼ぶ
  （target を絞る口を足した）ので、資産の形と名前は手元と同じコードが決める。展開した実行ファイルの `version` と `doctor` が
  終了コード 0 で終わることを、その runner で確認し、落ちた run は Release を作らない。最後の release の job だけが
  contents: write を持ち、draft の Release に 4 つの tar.gz を付け、API の資産の digest を `.sha256` と照らす（draft の資産に
  digest が付かなければ、API から読み戻したバイト列の sha256 と照らす）。Organizer が notes を付けて公開する。名前に prerelease の
  識別子が付く tag の Release には `--prerelease` を付ける。手元の `release-assets` は残す。
- 理由と却下した案: 公開前の draft は mise の github backend から見えないので、資産が欠けた Release や notes の無い Release を、
  ユーザの自動のバージョンアップが拾わない。却下した案: 公開済みの Release を先に作り、資産を後から付ける案（作った直後から見える）。
  macOS を 1 台の arm の runner で済ませ、x86_64 を Rosetta で起動する案は、x86_64 の資産を実機で確認したことにならないので採らず、
  arch ごとの runner にした（ユーザの決定の目的は、mac での手の確認の代わりに実機で確認すること）。macOS だけ native の
  `cargo build` に替える案は、資産の作り方が 2 通りになり、linux から作った今までの資産とバイト列を比べられなくなるので採らなかった
  （zigbuild が macOS の runner で通らなければ替える）。tag は打ったら消さないので、macOS で初めて動かす run が失敗しても tag の
  名前を使い切らないよう、Release を作らない手動の試し run を持つ。`release-assets` は workflow が呼ぶ本体で、外すと workflow が
  資産の形を別に持つことになる。無料枠を使い切ると job が起動しなくなる（上の「CI は手動起動だけにして、無料枠を使い切らない」）ので、
  その間の手作業の経路としても残した。linux-musl の aarch64 は、今までと同じく build するだけで起動しない。
- 出どころ: 2026-10-06。ユーザが「macOS の対応は、GitHub Actions でリリースの直前に build して用意する」と決め、Organizer が設計を
  承認し、Worker が実施した。Release の作成に `GITHUB_TOKEN` の contents: write で足りること、draft の資産に API の digest が
  付くこと、zigbuild が macOS の runner で通ることは、workflow を最初に回す run で測る（実装の時点では回していない）。

# Release の資産から x86_64 の macOS（Intel の Mac）向けを外す

- 後の決定が変えた点: Linux の資産は musl の静的リンクから glibc 2.17 以上向けの動的リンクに替わった（→ [Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。以下の musl の記述は、当時の決定と測定。
- 後の決定が変えた点: release.yml を外したので、matrix の記述は残っていない（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: 2026-10-20、v2.14.0 の時点で、Release の資産は 4 つの target（x86_64・aarch64 の linux-musl、aarch64・x86_64 の
  apple-darwin）の tar.gz で、release workflow は macOS の runner を 2 つ（macos-15 が aarch64、macos-15-intel が x86_64）回していた。
  macOS の runner は Actions の無料枠を 10 倍で数え、2026-10 の無料枠のほとんどはこの 2 つが使った（Organizer が請求の API で数えた。
  macOS 171 分）。`harness-x86_64-apple-darwin.tar.gz` は 4,531,779 バイトだった。
- 決定: Release の資産から x86_64-apple-darwin を外す。資産は 3 つ（x86_64・aarch64 の linux-musl、aarch64-apple-darwin）になる。
  `release-assets` の TARGETS・release.yml の matrix（macos-15-intel の行）と資産の数の確認（3 つ）・`.config/mise/conf.d/rust-dev.toml` の
  rust の targets・試験・文書を合わせた。release.yml の macOS の job は 1 回の run で 1 つになる。`release-assets` の `host_target` は
  TARGETS から引くので、x86_64 の macOS で回すとバージョンの答えは「このマシンの OS・arch の target が無い」で起動せずに通り、
  `--target x86_64-apple-darwin` は TARGETS に無い名前として 2 で止まる。判定表は、外した target を `--target` に渡すと 2 になる形を
  落ちる例として持つ。rust の targets は、x86_64 の macOS の開発機では rustup の host の target として入るので、そこでの cargo の build は変わらない。
  ほかの clone への影響は、`mise install` で入る toolchain から x86_64-apple-darwin が無くなるだけで、linux と aarch64 の macOS の
  clone では何も変わらない。
- 影響: この後のバージョンは、x86_64 の macOS（Intel の Mac）で `mise install github:Vaduz/agents-harness@<バージョン>` が資産を
  見つけられず入らない。v2.14.0 までの Release は資産を持ったままなので、Intel の Mac はそのバージョンに固定すれば使える。
  Release の notes に、この後のバージョンは Intel の Mac に資産が無いことを書く。docs/package.md と
  docs/decisions/architecture.md の x86_64-apple-darwin の記述は、そのときの実測と経緯の記録なので変えない。
- 理由と却下した案: ユーザが「x86 mac のビルドいらないな」と決めた（原文に理由は無い）。実測では、macOS の runner の 2 つが
  無料枠の大半を使っていた。却下した案: 資産は作り続け、workflow だけ回す回数を減らす案（資産が要らないという決定に合わない）。
  x86_64 の資産を aarch64 の runner の Rosetta で作る案（macOS の runner は 1 つ回るので無料枠の削減にならず、要らない資産を作り続ける）。
- 出どころ: 2026-10-20。ユーザが決め、Organizer が Issue にし、Worker が実施した。release workflow は無料枠が尽きているため回していない。

# macOS の資産も ubuntu で build し、macOS の runner は起動の確認だけに使う

- 後の決定が変えた点: ubuntu の assets の job と、宣言した道具を入れる工程は外した。macOS の runner の確認は、手元で作って Release に付けた資産を展開する job だけになり、リポジトリを公開したときだけ動く（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: 2026-10-20、release workflow の aarch64-apple-darwin の job は、macOS の runner で資産を build してから、展開した実行ファイルの
  起動を確認していた。成功した直近 3 回の run（v2.10.0・v2.11.0・v2.11.1 の tag）では、この job は 156〜165 秒で、内訳は release-assets
  （build と tar.gz）が 112〜116 秒、debug の build が 21 秒、build の道具の導入が 12〜15 秒、起動（`version` と `doctor`）が 1〜2 秒だった
  （この 3 回の後に `install declared tools` の工程が足されたので、その分は含まない）。macOS の runner は無料枠を 10 倍で数えるので、
  run 1 回でおよそ 30 分ぶんを使う。v2.12.0 から v2.14.1 までの 5 回の run は job が 1 つも起動せず（GitHub の注記は、支払いの失敗か利用上限の
  引き上げが必要なため job を開始しなかった、という内容）、この 5 つの Release の資産は手元の `release-assets` で作って付けてあった。
  v2.14.1 の aarch64-apple-darwin の資産は Linux のマシンで作られていた（実行ファイルに残った build の置き場のパスが /home の下）。
  これを aarch64 の macOS（Darwin 25.6.0）で展開すると ad-hoc の署名が付いていて、`harness version` が終了コード 0 で終わった。
  同じ実行ファイルを、target/ の無い新しい clone（hook を release.yml と同じ形で入れた）で `harness doctor` として回すと終了コード 0 で終わり、
  target/debug/harness は作られなかった（doctor は debug の build を要らない）。
- 決定: release.yml の assets の job を ubuntu の 1 つにし、`release-assets` を target を絞らずに呼んで 3 つの資産を作る（起動して確認するのは、
  今までと同じく x86_64-unknown-linux-musl）。macOS の runner の job（smoke-macos）は、assets の job の artifact を受け取って
  aarch64-apple-darwin を展開し、宣言した道具を入れてから `version` と `doctor` を起動するだけにする。build の道具は入れず、debug の build も
  しない（宣言した道具は、展開した実行ファイルの `lint --install` で入れる）。release の job は assets と smoke-macos の両方を待ち、artifact は
  1 つ（assets）にした。help の文面（release-assets の「通常の経路」）・docs/commands.md・docs/development.md を合わせた。docs/package.md と
  docs/decisions/architecture.md・docs/decisions/doctor.md の、macOS の runner で build する記述は、そのときの設計と実測の記録なので変えない。
- 理由と却下した案: ユーザが、macOS の runner は起動の確認だけに使う案を選んだ。macOS の job で時間がかかるのは build で、起動の確認は
  数秒なので、build を ubuntu に移せば、macOS の job は checkout・宣言した道具の導入・起動の分だけになる。Linux からの apple-darwin の
  クロスビルドは v1.0.3 から使っていて、上の実測のとおり macOS で起動できる。資産の作り方も、workflow が使えないときの手元の経路
  （Linux のマシンで `release-assets` を回す）と同じになる。却下した案: macOS の runner を使わず、資産は Linux で作り、起動は Release の後に
  ユーザの mac で手で確認する案（runner の費用は無いが、2026-10-06 に「mac での手の確認の代わりに実機で確認する」ために変えた形に戻る）。
  macOS の job で build も続ける案（前の形。macOS の runner の時間の大半が build）。
- 出どころ: 2026-10-20。ユーザが 2 つの案から選び、mac の clone のセッション（Organizer でも Worker でもない）が実施した。release workflow は、
  job が起動しない状態が続いているため回していない。ubuntu での aarch64-apple-darwin の build と、smoke-macos の job の所要時間は、次に回す run で測る。

# Release の資産は、build の置き場・cargo の置き場・macOS の UUID に依らず同じバイト列にする

- 後の決定が変えた点: ubuntu の runner（release.yml）で作った資産との一致を試し run で確認する前提は無くなった。資産は手元で作る（→ [Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う](#release-の資産は手元で作りmacos-の起動の確認だけを公開リポジトリの-github-actions-で行う)）。
- 症状（実測）: 2026-10-22、WSL2 x86_64（mise 2026.10.17）で `release-assets v0.0.0-acc --no-tag` を、同じ場所の clone で 2 回（2 回目の前に
  `target/` を消した）、別の場所の clone で 1 回回した。toolchain は 2 通り（rust 1.99.1・zig 0.17.0 と、rust 1.98.1・zig 0.15.2）で、同じ結果だった。
  linux の 2 つの資産は、同じ場所なら一致し、別の場所では一致しなかった。aarch64-apple-darwin の資産は、同じ場所で 2 回回しても一致しなかった。
  2026-10-01 の測定（上の決定）の「別の clone でも同じバイト列だった」と食い違う。原因は 3 つあった。
  - linux・macOS の両方: `crates/agents-harness/src/data.rs` の `stamp_after_build` が `env!("OUT_DIR")`（build の置き場の絶対パス）を実行ファイルに埋め込んでいた。
    この行は 2026-10-04 に足されたもので、2026-10-01 の測定より後である。別の場所で作った 2 つの実行ファイルを `strings` で比べると、このパスが 1 か所ずつあり、
    長さが違うので後ろのバイト列がずれた。
  - 依存の crate の panic の位置に、cargo が crate を取ってくる置き場の絶対パス（`<CARGO_HOME>/registry/src/index.crates.io-.../`）が、`strings` で 207 行入っていた。
    2 つの clone は同じ CARGO_HOME を使うので、この測定の 3 通りでは差が出ない。別のマシン（CARGO_HOME が違う）では差が出る。
  - macOS だけ: 実行ファイルを `cmp -l` で比べると、違うのは LC_UUID の 16 バイトと、LC_CODE_SIGNATURE の中の 1 ページぶんのハッシュ（32 バイト。
    ページ 0 に LC_UUID を含む）の 48 バイトだけだった。zig が作る LC_UUID が build のたびに違う。strip を外して同じ場所で 2 回 build すると、
    違いはデバッグマップ（N_OSO。rustc の一時ディレクトリ `rustcXXXXXX` の名前を持つ）にも出た。cargo-zigbuild 0.23.4 の wrapper は `zig cc` に必ず `-g` を渡す
    （`.cache/cargo-zigbuild/0.23.4/wrappers/*/zigcc-aarch64-apple-darwin-*.sh`）ので、zig はデバッグマップを書き、LC_UUID をそこを含む内容から計算する。
    strip は後でデバッグマップを消すが、LC_UUID は変わったままになる。`-Wl,-no_uuid` は zig が受け付けない（`unsupported linker arg`）。
- 決定: 同じ commit から同じバイト列になる、という決定は変えない。
  - `stamp_after_build` は `env!("OUT_DIR")` を使わず、動いている実行ファイルのパスから、cargo が置いた build.rs の `output`
    （`<profile>/build/agents-harness-<ハッシュ>/output`。`deps/` の下の単体テストの実行ファイルでは、その上の profile のディレクトリ）を探す。時刻を進める基準は、
    これまでと同じく、build.rs の出力と実行ファイルの時刻の遅いほう（→ [docs/decisions/devtools.md / 生成物を書き直したら時刻が build より前に戻らないよう進める](devtools.md#生成物を書き直したら時刻が-build-より前に戻らないよう進める)）。
  - `release-assets` は build に `RUSTFLAGS` の代わりに `CARGO_ENCODED_RUSTFLAGS` を渡す。内容は、cargo の crate の置き場（`$CARGO_HOME` か `$HOME/.cargo`、の `registry/src`）を
    `/cargo/registry/src` に書き換える `--remap-path-prefix` と、apple-darwin だけ `-Clink-arg=-s`（zig の strip。デバッグマップを書かないので LC_UUID が決まる）。
    git の依存を足したので、`git/checkouts` も `/cargo/git/checkouts` に書き換える（→
    [docs/decisions/search.md / Sudachi は公式のリポジトリの rev を固定した git の依存にする](search.md#sudachi-は公式のリポジトリの-rev-を固定した-git-の依存にする)）。
  - `release-assets` は書いた後の検査に、実行ファイルが clone の置き場と cargo の置き場のパスを持たないことを足した。持てば資産を消して終了コード 1 で終わる。
    この種類の混入を、測り直さずに見つけるため。
  - 判定表は、rustflags の組み立て（linux に remap だけ・apple-darwin に `-s` も・crate の置き場が無いとき）、パスを持つ形と持たない形の対、
    `stamp_after_build` が cargo の置いた `output` を見つけること（`env!("OUT_DIR")` の隣の `output` を含む。見つけなければ時刻を進める処理が何もしなくなる）を見る。
- 直した後の測定 1（2026-10-22、同じマシン・rust 1.99.1・zig 0.17.0・cargo-zigbuild 0.23.4。Worker）: 測った作業ツリーは、3d963fd の上に、この変更のコード
  （`stamp_after_build`・rustflags・埋め込みパスの検査。help・文書・整形の変更より前。commit 前）を重ねたもの。main に入った commit ではない。
  この作業ツリーから、同じ場所で 2 回（2 回目の前に `target/` を消した）、別の場所（パスの長さが違う）で 1 回、`release-assets v0.0.0-acc --no-tag` を回した。
  3 つの資産の sha256 は、3 回とも次のとおり同じだった。`CARGO_HOME` を別の場所にして（crate を取り直して）作り直した 2 つ
  （x86_64-unknown-linux-musl・aarch64-apple-darwin）も同じだった。

    x86_64-unknown-linux-musl   6799cdc4e905d68343e1d337a54b37e777ee8ba941883427f5f5ede2b635fe96
    aarch64-unknown-linux-musl  3e4943074d04077fde1f625bc44da900eee1c806de9243d64a3de6e6e99eb81b
    aarch64-apple-darwin        a38e4499e4ac0c40219a2ea08ea941dac7c790b1f07ed37e9fca15277406449b

  直す前に同じ方法で測った値（HEAD 3d963fd）は、場所を変えると linux の 2 つが変わり、aarch64-apple-darwin は場所を変えなくても変わった。
- 直した後の測定 2（2026-10-22、同じマシン・rust 1.99.1・zig 0.17.0。Organizer）: main に入った commit 7d55ab5 から、同じ場所で 2 回（2 回目の前に `target/` を退けた）、
  パスの長さが違う別の場所で 1 回、`CARGO_HOME` を空の別の場所にして crate を取り直して 1 回（3 資産とも）作った。資産ごとに sha256 は 4 回とも同じだった。
  展開した実行ファイルに `/home/` と mise の導入先のパスは無く、`/cargo/registry/src` は 209 行あった。値が測定 1 と違うのは、測った commit が違い、
  実行ファイルの中身（help の文面など）が違うため。この値と照らせるのは、7d55ab5 から作った資産だけである。tag の資産は、tag の commit の中身が違うので、この値とは一致しない。tag の資産は、同じ tag の commit から別の場所・別のマシンで作った資産と照らす。

    x86_64-unknown-linux-musl   5c4c0e33030bf31a5406343d99f951916904f3c46fe658582e184b5bc7acfcdf
    aarch64-unknown-linux-musl  b767e6da2e1e10616c21e680648684764b50c58dbdaa3284bededd20d5a764a6
    aarch64-apple-darwin        dd09813ae142dd798a5a01be630cdb8997724e4fb73774c2f2eda0dd662ca4b4

- 確認していないこと: ubuntu の runner（release.yml）で作った資産が、このマシンで作った資産と同じバイト列になるか（GitHub Actions の無料枠が 11 月 1 日まで使えない）。
  `-s` を付けた aarch64-apple-darwin の実行ファイルの mac での起動（LC_UUID と署名は zig が作る。linux から作った前の資産は mac で起動した、と上の「macOS の資産も ubuntu で
  build し」にある。`-s` はデバッグマップを書かせないだけで、署名の作り方は変えない）。どちらも、tag を打つ前に release.yml の手動の試し run で確認する。
- 理由と却下した案: 決定の目的は、別のマシンの build が一致するかを見て資産を確認することなので、原因を直して決定を保った。却下した案: macOS の資産を一致の対象から外す
  （決定の範囲を狭めるので Organizer と相談して決める案。直す手段が見つかったので採らなかった）。LC_UUID を後から書き換えて署名を計算し直す案（署名が不正だと Apple Silicon で起動しない。
  mac で確認できない間は危険が大きい）。`env!("OUT_DIR")` を残して `--remap-path-prefix` で隠す案（remap は `env!` の文字列に効かない）。
- 出どころ: 2026-10-22。toolchain のバージョンアップの作業の Worker が資産の再現性を測って食い違いを報告し、Organizer が新旧の toolchain で確認して `strings` で埋め込みパスを見つけた。
  macOS の原因（LC_UUID とデバッグマップ）と crate の置き場のパスは、この Issue の Worker が調べて直した。
- 追補（cargo 1.100.0 の置き方。2026-11-17、rust 1.100.0・cargo 1.100.0 (3acc79c0c 2026-11-05)）: 上の決定の `stamp_after_build` が探す build.rs の出力の置き場は、
  cargo 1.100.0 で変わった。build.rs の標準出力は `<profile>/build/agents-harness/<ハッシュ>/run/stdout`（以前は `<profile>/build/agents-harness-<ハッシュ>/output`）にあり、
  単体テストの実行ファイルは `deps/` ではなく `<profile>/build/agents-harness/<ハッシュ>/out/` の中に作られる。旧い置き方を探したままでは何も見つからず、
  時刻を進める処理が何もしなくなるので（単体テスト `build_outputs_find_the_output_that_cargo_placed` と `build_script_watches_the_git_index` が落ちた）、
  `build_outputs` は新しい置き方だけを探す形にした。決定の中身（`env!("OUT_DIR")` を使わず、動いている実行ファイルのパスから探す）は変えていない。
  この形にした後は、古いバージョン（cargo 1.99.1）で作った `target/` のほうで、build.rs の出力を読む `data` の単体テスト 2 件が落ちる。
  落ちた文面は原因と `mise exec -- cargo test` を言う。
- 追補（zig 0.17.1・cargo-zigbuild 0.24.1 での測り直し。2026-11-17、WSL2 x86_64・mise 2026.10.17・rust 1.100.0。Worker）: 開発用の道具の固定を zig 0.17.0 から 0.17.1、cargo-zigbuild 0.23.4 から 0.24.1 に上げた。
  上の決定が前提にした cargo-zigbuild の wrapper のふるまいは、0.24.1 でも変わっていない。wrapper は `~/.cache/cargo-zigbuild/0.24.1/wrappers/<ハッシュ>/zigcc-<target>-<ハッシュ>.sh`
  （`zigcxx-` も同じ）にあり、中身は `cargo-zigbuild zig cc -- -g '-fno-sanitize=all' -target <zig の target>` の形で、`zig cc` に `-g` を必ず渡す。
  このため apple-darwin で zig に `-s` を渡す作り方（`rustflags`）を変えずに残した。コードの変更は要らなかった（変えたのは `.config/mise/conf.d/rust-dev.toml` の 2 行だけ）。
  `-g` を渡す前提が変わらなかったので、LC_UUID とデバッグマップの個別の測り直しはせず、資産のバイト列の一致で確かめた。
  測った作業ツリーは commit a830eab8（main の 3c72df42 の上に、この変更の 1 commit。push のときの rebase で main では e261fa95 になった。間に入った変更は届ける workflow の 3 ファイルで、実行ファイルに同梱される可能性があるため、e261fa95 から作る資産は同じ値になるとは限らない）で、`release-assets v0.0.0-acc --no-tag` を、同じ場所で 2 回（2 回目の前に `target/` を退けた）、
  パスの長さが違う別の場所の clone で 1 回回した。3 資産の sha256 は 3 回とも同じだった。展開した x86_64-unknown-linux-musl の実行ファイルは、`--version` に `agents-harness 2.49.0` と答えた。
  この値と照らせるのは、a830eab8 から作った資産だけである。

    x86_64-unknown-linux-musl   45482aea8c63cdfa5c583fadeca7bfc5e736463a0691e4242356cf05a556d597
    aarch64-unknown-linux-musl  699172ff5fd1ed79cf47b5ccc0b7e8ce82f9298adc61d8649c1646a1c707456a
    aarch64-apple-darwin        1ef267fa346dea100cbb3854fac49cabd4e2e405f4315081c27f4b79d77eb2bb
- 追補（rust 1.100.1・cargo-zigbuild 0.25.1 での測り直し。2026-12-24、WSL2 x86_64・mise 2026.10.17・zig 0.17.1。Worker）: 開発用の道具の固定を rust 1.100.0 から 1.100.1、
  cargo-zigbuild 0.24.1 から 0.25.1 に上げた。wrapper は `~/.cache/cargo-zigbuild/0.25.1/wrappers/<ハッシュ>/zigcc-<target>-<ハッシュ>.sh`（`zigcxx-` も同じ）にあり、
  中身は `cargo-zigbuild zig cc -- -g '-fno-sanitize=all' -target <zig の target>` の形だった。wrapper の `zig` を引数を記録するスクリプトに差し替えて
  aarch64-apple-darwin の wrapper を回すと、zig は `cc -g -fno-sanitize=all -target aarch64-macos-none …` を受け取った。`-g` を必ず渡す前提は変わらないので、
  apple-darwin の `-Clink-arg=-s` は残した。LC_UUID とデバッグマップの個別の測り直しはせず、資産のバイト列の一致で確かめた。
  commit 008a5590（main の 15e86db3 の上に、固定の 2 行の変更だけ）で、`release-assets v0.0.0-acc --no-tag` を、同じ場所で 2 回（2 回目の前に `target/` を退けた）、
  パスの長さが違う別の場所の clone で 1 回回し、3 資産の sha256 は 3 回とも同じだった。この値と照らせるのは、008a5590 と同じ内容から作った資産だけである。

    x86_64-unknown-linux-gnu    fbbba86eb0bfb797fd0459257eea065316e4982910583c666c3b529fda2bc61e
    aarch64-unknown-linux-gnu   6fc39b1e2bef5919c7e5dc2adbcf87ef197fada0dd41a7766f4af89d08b1d362
    aarch64-apple-darwin        fb13662a7aee191299c5cdfa95e7796cb122dc8eb17826a4423135e0fd44999a
- 追補（rust 1.101.0 での測り直し。2026-12-26、WSL2 x86_64・mise 2026.10.17・zig 0.17.1・cargo-zigbuild 0.25.1。Worker）: 開発用の道具の固定を rust 1.100.1 から
  1.101.0 に、間接の依存の cc を 1.15.0 から 1.16.0、proc-macro2 を 1.0.107 から 1.0.109 にバージョンアップした。新しい toolchain の clippy と rustfmt の指摘は無く、コードの直しは
  要らなかった。commit 8f82d642（main の d4989971 の上の 1 commit）で、`release-assets <名前> --no-tag` を、clone と、パスの長さが違う別の場所の clone で 1 回ずつ回し、
  3 資産の sha256 は同じだった。この値と照らせるのは、8f82d642 と同じ内容から作った資産だけである。linker の map で測った、Linux の 2 つの実行ファイルに入る glibc の
  部品は、[aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)の組と同じで、
  compiler_rt と ubsan_rt の部品は取り出されなかった。`COPYRIGHT-library.html` は 1.100.1 と中身が違い、1.101.0 の x86_64 の linux の toolchain と aarch64 の macOS 向けの
  配布物では同じ sha256（6ff267b906703be75054cd9148037ad347f3afa78f189108e60bd9933a0e3766）だった。aarch64-apple-darwin の build が出す MacOSX.sdk が見つからない
  という警告は、1.100.1 でも出る。

    x86_64-unknown-linux-gnu    1485fb0a05e9621977cc0fd194fa504ec5f229ab123768c891770dfcdfce8c51
    aarch64-unknown-linux-gnu   395dfb428e268e1b7b9c1cc3b662f60f0f403cbe661dd79bb836bf3edb073d4b
    aarch64-apple-darwin        5a8ab39d13bae36ec9754ea0fbfe4e058152aa415e6c96fc700e14515daf5bb7

# Release の資産は手元で作り、macOS の起動の確認だけを公開リポジトリの GitHub Actions で行う

- 後の決定が変えた点: Linux の資産は musl の静的リンクから glibc 2.17 以上向けの動的リンクに替わった（→ [Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)）。以下の musl の記述は、当時の決定と測定。
- 後の決定が変えた点: 確認の判定の「答えに tag から v を除いたバージョンが含まれる」は、`v` で始まる tag の Release にだけ当てる。テスト用の Release（tag は `probe-<番号>-<連番>`）はバージョンを変えないので、答えに何らかのバージョンがあればよい。どちらの形でもない tag の名前は失敗にする（→ [公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う](#公開の前の資産と導入の確認はバージョンを変えない試験用の-release-で行う)）。
- 症状（実測）: 非公開のリポジトリの GitHub Actions の無料枠は月 2,000 分で、macOS の runner は 1 分を 10 分と数える。2026 年 10 月の使用量
  （課金の使用量の API）は、このリポジトリが Linux 183 分・macOS 171 分（1,710 分相当）で、ほかのリポジトリと合わせて約 1,990 分相当になり、
  10/24 ごろに使い切った。それ以降の run（v2.15.0 から v2.26.0）は、job が起動する前に失敗している（注記は、支払いの失敗か利用上限の引き上げが必要）。
  10 月に打った tag は 44 本だった。release.yml の 1 回の run は、ubuntu の runner の資産の job が 15〜20 分の見込みで、macOS の起動の確認の job は
  枠切れで 1 度も起動しておらず測っていない。無料枠が切れてからの約 1 か月は、Organizer が手元で `release-assets` を回し、draft の Release に資産を付け、
  API の digest を照らしてから公開してきた。手元（32 コア）の `release-assets` は、3 つの資産で 8 分 14 秒だった。
  公開のリポジトリでは、標準の GitHub ホストの runner（macos-15 を含む）は無料で、分数の上限が無い（GitHub の文書。ユーザの方針で、このリポジトリを公開したときに使う）。
  ハーネスの実行ファイルを `doctor` として、ハーネスのリポジトリでない空の作業ディレクトリで回すと、終了コード 1（defect 16 件）で終わり、
  `doctor --json` は標準出力に項目の配列だけを出して `jq -e 'length > 0'` が通った（Linux・2026-11-01・開発用の build）。
- 決定:
  - release.yml を外す。tag の push で起動する workflow は置かない。ubuntu の runner で資産を作る job と、draft の Release を作る job も置かない。
    資産の作成と Release の作成は、Organizer が手元で行う（手順は docs/release.md の「公開する」）。
  - Mac の起動の確認だけを、`.github/workflows/smoke-macos.yml` に残す。job の `if` は `!github.event.repository.private` で、非公開の間は job が 1 つも起動しない
    （run は skipped で終わり、runner の分数を使わない）。公開した後は、macos-15 で、Release に付けた `harness-aarch64-apple-darwin.tar.gz` を `gh release download` で取って展開し、
    `harness version` と `harness doctor --json` を打つだけにする。checkout も、宣言した道具の導入も、mise も使わない。
  - 起動の合図は、Release の公開（`release: published`）と手動（workflow_dispatch。公開済みの Release の tag を渡す）。tag の push では起動しない。draft の作成と編集では起動しない
    （手順の中で、資産を付けて digest を照らす間は draft のままで、公開した時点で確認が動く）。prerelease の公開でも起動する。
  - 確認の判定: `version` は終了コード 0 で、答えに tag から v を除いたバージョンが含まれる。`doctor --json` は、終了コードが 0 か 1 で、1 件以上の項目を JSON で返す。
    道具の無い runner の `doctor` は、ハーネスのリポジトリでない作業ディレクトリで defect と partial が出て終了コード 1 になるのが普通なので、終了コード 0 を要求しない。
    確認したいのは、macOS で展開した実行ファイルが署名や dyld の失敗なく起動し、最後まで走ることで、起動できない・落ちたときは 0 と 1 以外（signal による 128 超・panic の 101 など）になる。
  - `.github/dependabot.yml` を外す。残した workflow は action を使わない（`uses` が無い）ので、github-actions の節の対象が無い。action を使う workflow を足すときは、dependabot.yml も足す。
  - 派生リポジトリへ届ける seed（`src/agents_harness/template/.github/` の下の workflow と dependabot の seed）は変えない。
- 理由と却下した案: 理由は、上の症状の実測（無料枠の使用量と、枠切れ後の運用）と、ユーザの決定（2026-11-01。tag の push で release の workflow を起動せず、macOS の起動の確認もやめる。
  その後、リポジトリを公開したら Mac の起動の確認だけを GitHub Actions で行う方針を足した）。却下した案:
  - release.yml を残し、tag の push の合図だけを外して手動（workflow_dispatch）で回す案。手動の run も無料枠を使い、非公開の間は動かせない。ubuntu の job と release の job の保守が残るのに、使わない。
  - 手元で作った資産を使わず、ubuntu の runner で同じ資産を作り直して照らす案。公開のリポジトリでは無料だが、決定の目的は Mac の起動の確認で、同じバイト列の照合は決定の対象外にした。
  - 確認を非公開の間も動かす案。macOS の runner は 10 倍で数えるので無料枠を使う。
  - 合図を tag の push にする案。資産がまだ Release に付いていない時点で起動し、資産を取れずに落ちる。Release の公開は、資産を付けて digest を照らした後なので、取れる。
  - doctor の終了コード 0 を要求し、checkout と hook と宣言した道具を入れる案。Organizer の指示（道具を入れる工程を置かない）に反し、確認したい起動の可否と関係の無い道具の導入に依って落ちる。
  失うもの: macOS の起動の確認は、リポジトリを公開するまで動かない（非公開の間は、Organizer が Mac で手で確認するか、確認ない）。ubuntu の runner で作った資産と手元の資産のバイト列の照合は行わない。
  非公開の間は、Release の資産が欠けた状態を workflow が止めない（draft のまま公開しない手順で防ぐ）。
- 出どころ: 2026-11-01。ユーザの決定。Organizer が Issue にし、Worker が実施した。公開した後の動きは、公開するまで確認られない。公開した後の最初の Release で Organizer が確認する。

# tag を打つ前に、実運用の clone の並びと実物の記録で新しい機能を動かす

- 症状（実測）: リリースの前の確認は、commit 前の検査（`check --harness`）と Organizer の受け入れだけで、別の環境で試験を回す CI は無い（上の「このリポジトリの CI ではテストを実行せず、検査の workflow を置かない」）。
  判定表が通っていても、実運用の形では動かない不具合が、公開の後に見つかった。
  - v2.36.0: `harness tasks` が、実運用の clone の並びで、どの Worker の clone も Worker と読めなかった。判定表は、試験用に作った並びで通っていた。
  - v2.38.0: 発言の保管が、今の Codex の記録の形を読めなかった。判定表は、前の形の記録で通っていた。
  - 2026-11-11（v2.40.0 の後）: `origin` の書き方（SSH と HTTPS）だけが違う Worker の clone が別のリポジトリと読まれ、`recall import` の対象から外れた。派生リポジトリの並びで見つかった。
  「バージョンと tag」の手順は、`release-check`（名前とバージョンの照合）の後に tag を打ち、実運用の clone と実物の記録で新しい機能を動かす段が無かった。
- 決定: tag を打つ前の段を、docs/release.md の「tag の前のチェック」に足す。Organizer が、実運用の Organizer の clone で、tag を打つ commit から作った開発用の build を使い、
  前の tag から変わった下位コマンドを、書かない形（`--check`・`--once`・`list`・`-h`）で 1 回ずつ打つ。実物の記録を読む機能が変わっているときは、このマシンの実物の Claude と Codex の記録に当て、読めた数が 0 でないことを見る。
  役割の判定が絡むものは Worker の clone からも打つ。派生リポジトリの並びは読むだけで確認する。doctor の T18 に注が無いことの確認も、この段の 1 つにまとめた。
  受け入れの手順（multi-agent.md の検収と Organizer の役割文）にも、新しい下位コマンドと、役割・clone の並びに関わる変更は、実運用の clone でも書かない形で 1 回打つことを足した。
- 理由と却下した案: 3 件の不具合はどれも、判定表を作る側が想定した並び・記録の形と、実運用の形が違ったために、判定表が通ったまま公開された。実運用の形で動かす確認だけが、それを公開の前に見つけられる。
  - 実運用の clone に書く確認は採らない。担当の記録・メッセージ・設定は clone の外の共有の置き場に在り、確認の書き込みが実運用の担当を乱す。書かない形に限る。
  - CI で回す案は、ユーザの決定（2026-11-11）でこの決定に含めない。CI にテストを置かない決定（上）が先に在る。
  - 前の tag から変わった下位コマンドを挙げる道具は、足さない（2026-11-12 に Organizer が決めた）。手順は `git diff <前の tag>..HEAD --stat` で変わったものを挙げる。数回のリリースで挙げ漏れが出たら、module と `docs/commands.md` の見出しの差分を出す案を、別に検討する。
- 限界: この段は Organizer が手で回し、機械は回したことを確認しない。変わった下位コマンドの挙げ漏れは、Organizer の読みに依る。
- 出どころ: 2026-11-11。ユーザの決定。プロダクトの評価と、完了を CI で判定する他のエージェントの枠組みとの比較から。Organizer が Issue にし、Worker が実施した。

# Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする

- 症状（実測）: 2026-12-04、派生リポジトリの 1 つの `harness watch`（v2.50.1。2 日 8 時間動いている）は、RSS が 3.5 GB・swap が 2.1 GB で、止まらずに増えていた
  （Issue の時点では 8 日で RSS 7 GB・swap 13.7 GB）。このマシンの `harness watch` のうち、dev の build（glibc）で 14 日動いた 1 つは 70 MB だった。
  配った実行ファイルは musl の target の静的リンク、dev の build は glibc で、違いは link の形（と、その malloc）だった。同じ負荷 を、隔離した scratch（HOME・TMPDIR・origin を別にし、
  常駐する server を 2 つと pull を足し、2 分ごとに commit を push する。WSL2・Linux 6.6.87.2）で回して、RSS を 20 秒ごとに読んだ。
  - musl の target の debug の build（この測定の時点では、link の経路を区別していない）の main: 30.9 MB（0 分）→ 70.8（10 分）→ 102.8（20 分）→ 144.6（30 分）。止まらない。
  - 同じ build で、子の出力を写さない変更（下の「決定」の 2）を入れた形: 29.6 → 64.0 → 104.9 → 148.9（30 分）。この形には、`ps` の出力の buffer を前回の大きさで確保する変更も
    入れていた（この決定には入れていない）。run ごとの差は、マシンの負荷 で 2 倍ほど出るので、基準との差は誤差の内。
  - 同じ build で allocator を mimalloc にした形: 53.7 → 49.2 → 58.2 → 58.4（30 分）。初めの 50 MB 台は mimalloc が先に確保する分で、増えない。
  - 子の出力を 16 KB の断片で集める形: 10 分で 30 → 166 MB（基準より悪い）。割り当ての形が変わると、増え方がこれだけ変わる（この測定の時点では、どの malloc かを区別していない）。
  配る形の release の build（`release-assets` の `--no-tag`。rust 1.100.0・zig 0.17.1・cargo-zigbuild 0.24.1）の 30 分（同じ負荷 を 3 つ並べて回した）。
  「v2.50.1（静的）」の列は、配った静的リンクの資産で、その malloc は zig 0.17 の libc のものである（下の「原因」）:

        分    v2.50.1（静的）   glibc 2.17（gnu）   musl + mimalloc 0.1.52
        0         17.0 MB          18.3 MB            39.3 MB
        10        42.4             22.5               38.7
        20        47.8             24.3               48.3
        25        89.2             24.8               50.3
        30       110.2             25.3               50.5
        mapping の数 637          171                 61

  v2.50.1 は 30 分で 17 → 110 MB（3 MB/分前後）で増え続け、glibc は 15 分以降 24〜25 MB、musl + mimalloc は 15 分以降 48〜54 MB で、この 30 分では止まっている。
  割り当ての数は、debug の build に一時の計測（allocator を包んで呼び出し元を数える。この決定には入れない）を入れて測った: 32 KB 以上の割り当てが 1 秒に約 13 回で、
  大きなものは `ps` の出力（セッションのコマンド行が役割文を丸ごと持ち、160〜180 KB になる）と、その写し・分け方だった。
  配る形の資産は、同じ commit から別の 2 つの clone で作っても、gnu の 2 つと aarch64-apple-darwin の 3 つで同じ sha256 になり（`release-assets --no-tag`）、埋め込みパスと glibc の確認も通った。
  musl + mimalloc の 3 つの target も、別の 2 つの場所で同じ sha256 だった。x86_64 と aarch64 の gnu の実行ファイルは、interpreter が `/lib64/ld-linux-x86-64.so.2` と `/lib/ld-linux-aarch64.so.1`、
  NEEDED が libc.so.6・libpthread.so.0・libdl.so.2、要る GLIBC の最大が 2.17 だった（`readelf`）。
- 決定:
  1. Linux の資産（x86_64・aarch64）を、musl の静的リンクから glibc への動的リンクに替える。`release-assets` の TARGETS は `x86_64-unknown-linux-gnu` と
     `aarch64-unknown-linux-gnu`、build には cargo-zigbuild に `<target>.2.17` を渡し、zig が glibc 2.17 に対して link する（glibc のバージョンの正本は `GLIBC_VERSION`）。
     資産の名前は `harness-x86_64-unknown-linux-gnu.tar.gz` と `harness-aarch64-unknown-linux-gnu.tar.gz`（バージョンは名前に入れない）。
     できた実行ファイルが `GLIBC_2.17` より新しい GLIBC のバージョン名を要らないことを、`release-assets` が書いた後に確認し、1 つでも超える（または 1 つも読めない）ときは資産を消して 1 で終わる。
     確認は、実行ファイルの文字列表に在る名前（NUL に挟まれた `GLIBC_<数>.<数>`）の最大を読む単純なもの。最初の形は、実行ファイルの中のどこでも `GLIBC_<数>.<数>` の文字列を数え、
     `release-assets` のヘルプの文面が引用した `GLIBC_2.34` を数えて、3 つの build が全部落ちた（実際の要求は 2.17 まで）。NUL に挟まれた名前だけを数える形にした。
     x86_64 の実行ファイルでは、同じバージョン名を `readelf -V` で読んだ結果（2.2.5 から 2.17）と同じで、aarch64 は 2.17 だけだった。
  2. 子の出力を写さず取り出し、UTF-8 として正しい出力は文字列に写さず、セッションのコマンド行の判定で語を集めた `Vec` を作らない変更を入れる。小さく正しい変更で、これで増加が止まるとは言わない
     （上の測定のとおり、基準と誤差の内）。
  3. `.config/mise/conf.d/rust-dev.toml` の rust の targets を、gnu の 2 つと aarch64-apple-darwin にする。
- 原因（2026-12-05 に訂正。この決定の初めの形は、musl の allocator（mallocng）が解放したメモリを戻さないためと書いていたが、誤りだった）:
  配った静的リンクの資産（v2.15.0 から v2.50.2）の `malloc` は、musl の mallocng ではなく、zig 0.17 の libc の `malloc`（`lib/c/malloc.zig`。中身は標準ライブラリの `std.heap.SmpAllocator`）である。
  cargo-zigbuild は、musl の target を zig で静的に link するとき、zig の libc を入れる。zig の固定を 0.15.2 から 0.17.0 に上げた変更で入り、それを含む最初の tag が v2.15.0 である。
  `SmpAllocator` のこのふるまい自体は 0.17 で入ったものではない（0.15.2 でも、`SmpAllocator` を直接使う Zig のプログラムは同じに増える）。0.15.2 と 0.17 の間で変わったのは、musl の target の libc の `malloc` がどれになるかである。
  zig 0.15.2 は musl の mallocng を入れていた。配った資産の実行ファイルの中身（mallocng の大きさの区分の表と、`SmpAllocator.alloc` の機械語）を調べると、v2.14.1 以前が mallocng、v2.15.0 以降が SmpAllocator だった。
  aarch64 の Linux の資産も同じ版から mallocng を持たない。macOS の資産は macOS の malloc を使い、この件の対象の外である。
  測った条件（zig 0.17.1・cargo-zigbuild 0.24.1。2026-12-05）:
  - 同じソース（891bfe72）を、cargo-zigbuild で link した形と、Rust に付属する musl（mallocng）に cargo build で link した形を、入力一定で 10 分並べて回した。前者は 20 → 62 MB、後者は 10〜12.5 MB で増えなかった。
  - Rust の標準ライブラリだけの 74 行の再現（1 つのスレッドが `Vec<u8>` を 40,000 バイトまで伸ばして捨てる）は、cargo-zigbuild で link した形だけ増え（4,000 回で 0.3 → 112 MB）、Rust の musl と glibc では増えなかった。
  - zig 0.17.1 の `SmpAllocator` の読み: 見える CPU の数だけ slot が在り、解放は今の slot の空きの列へ入れ、slab を戻す所も slot の間で空きを移す所も無い。バッファを伸ばすと確保する slot と解放する slot がずれ、解放した領域が空きの列に入る速さが、そこから取り出される速さを上回る。スレッドは移った先の slot の、まだ使っていない slab と新しい slab から受け取り続ける（2026-12-05 に Organizer が C の再現と allocator の規則の模型で測り直した。32 個の slot・4,000 回で 44,000 回の要求のうち 3,997 回は空きの列から出ており、終わりの時点で slab のメモリ 129,024kB のうち 127,971kB が空きの列に在った。「使われない slot に溜まる」は強すぎた）。
  確かめていないこと: 派生リポジトリの dashboard の増加が、この仕組みだけで説明できるか。複数のスレッドの寄与。zig 0.15.2 で harness を build した形。aarch64 の動作。
- 理由と却下した案: 増加は、配った静的リンクの資産の malloc（zig 0.17 の `SmpAllocator`）が、このプログラムの割り当ての形（`ps` の 160 KB の応答と、32 KB 以上の割り当てが 1 秒に約 13 回、多数の thread）で
  解放したメモリを溜め続けることによる。同じ負荷 で glibc と mimalloc は 30 分の測定で止まり、配った静的リンクの資産だけが増えた。
  glibc の資産を、3 つの形で長く回した（head 891bfe72 の資産。WSL2・Linux 6.6.87.2）。実メモリとスワップの合計は、実際の負荷の形（480 分）で 19.4 → 44.0 MB、入力一定の形（480 分）で 18.9 → 36.3 MB、
  2 つの PR を合わせた木の入力一定の形（310 分）で 17.4 → 28.6 MB だった。60 分から終わりまでの傾きは、1 時間あたり 1.6〜2.2 MB で、既定の arena の数のままの glibc は頭打ちになっていない。
  配った静的リンクの資産は、派生リポジトリの dashboard で 1 時間に約 340 MB 増えていた（2.5 時間の測定）ので、増え方の大きさは桁が違う。この遅い増加は、この決定では直さず、別に扱う
  （arena を 2 つに制限した形は、2〜3 時間の測定で増えなかった。→ [glibc の build の malloc の arena は実行ファイルの中で 2 つに制限する](#glibc-の-build-の-malloc-の-arena-は実行ファイルの中で-2-つに制限する)）。却下した案:
  - musl のまま、mimalloc を global allocator にする案（`target_env = "musl"` だけ。0.1.52 の既定の機能を切る）。止まり、静的リンクも保てる。build と再現性の確認も通った。
    ただし C のコード（zig で build する）が build に入り、Rust の依存を serde_json と regex だけに絞った決定（[docs/decisions/architecture.md / Rust の依存は serde_json と regex だけを足す](./architecture.md#rust-の依存は-serde_json-と-regex-だけを足す)）の例外が要る。
    glibc なら依存を足さずに同じ結果になる。ユーザが 2 つを比べて、glibc を選んだ。
  - 出力を写さないなど、割り当てを減らす変更だけにする案。上の測定のとおり、配った静的リンクの資産の増加は残る（断片で集める形は悪化した）。割り当ての形が少し変わるたびに結果が変わるので、止まるとは約束できない。
  - `harness watch` を定期的に再起動する案。増加を直さず、watch の画面と状態が切れる。
  - zig 側の修正を待つ案、または zig の固定を 0.15.2 に戻す案。zig の開発元の issue と pull request を読んだ範囲（2 件）では、1 つのスレッドがバッファを伸ばすだけで増える件の報告は見つけていない。
    修正の時期も、直るかも分からず、今も派生リポジトリの watch は swap を使っている。zig 0.15.2 で harness を build した形は測っていない。
  - 静的リンクを保ち、musl 自身の malloc（mallocng）を link する案（zig の libc の代わりに、Rust に付属する musl に rustc で link する）。分かっていること: 同じソース（891bfe72）をその形で link すると、入力一定の 10 分の測定で 10〜12.5 MB のままだった
    （cargo-zigbuild の link は 20 → 62 MB）。`release-assets` に無い build の経路が要る。aarch64 の harness 本体の build は試していない。決定の時点では、長い測定が回っていた。
    採らなかった理由は、ユーザが 2026-12-05 に glibc で配ると決めたことである。
  失うもの:
  - 静的リンク。実行ファイルは libc・libpthread・libdl に動的に繋がる（x86_64 を `readelf -d` で見た）。
  - glibc を持たない Linux（Alpine など musl の Linux）。資産が動かない。
  - 2.17 より古い glibc の Linux。起動しない。
  mise の github backend が、Linux で gnu の資産を選ぶかは、merge の後に Organizer が prerelease の tag で導入を確認する。
- 出どころ: 2026-12-04。ユーザの決定（musl + mimalloc と glibc の測定を比べて、glibc を選んだ）。Organizer が Issue にし、Worker が測って実施した。
  2026-12-05 に、原因が musl の mallocng でなく zig 0.17 の libc の malloc だと分かり、ユーザが、musl 自身の malloc を link する案を含めて選び直し、glibc で配ると決めた。この節の原因と案は、その訂正を書いた形である。

# glibc の build の malloc の arena は実行ファイルの中で 2 つに制限する

- 症状（実測。2026-12-05）: glibc の実行ファイルの `harness watch` は、プログラムが持っているメモリが 2〜3 MB なのに、プロセスのメモリが 20〜40 MB になり、60 分目より後も 1 時間に 1〜2 MB ずつ増えた。
  増えているのは、解放した後の領域を glibc の arena（スレッドごとの malloc の区画）が持ち続ける分である。arena は起動の直後から 30 個前後に増え、2 つ目以降の arena の heap（`/proc/<pid>/maps` の、64 MiB の境界から始まる無名の領域）が、
  実行ファイルの mapping の大半を占めた。arena を 2 つに制限して（環境変数 `MALLOC_ARENA_MAX=2`）同じ測定を回すと、増えなかった。
- 決定:
  1. `main` の最初（スレッドを 1 つも起こす前）に、`mallopt(M_ARENA_MAX, 2)` を呼ぶ（`crates/agents-harness/src/malloc.rs` の `limit_arenas`）。環境変数を渡さなくても、実行ファイルだけで効く。
     glibc の arena を持つ target（`target_os = "linux"` かつ `target_env = "gnu"`）だけで呼び、macOS には何もしない。`libc` は直接の依存のままで、足す依存は無い。
  2. 利用者が環境変数 `MALLOC_ARENA_MAX` を自分で決めているときは、それを残し、呼ばない（明示の設定を既定より優先する）。
  3. 呼ぶのは `watch` だけでなく、すべての下位コマンドにする。arena の数は、短命の下位コマンド（hook で毎回動くもの）の結果に影響しない。`main` の 1 か所に置くと、`watch` の入口が増えても漏れない。
- 理由と却下した案: arena の数を決める機会は、起動後の `mallopt` か、起動前の環境変数（`MALLOC_ARENA_MAX`）の 2 つで、環境変数は利用者に渡させない条件に合わない。起動後の `mallopt` は、最初のスレッドの前に呼べば、すでにある arena を戻す必要も無い。
  却下した案:
  - 自分を、`MALLOC_ARENA_MAX` を付けて再 exec する案。起動が 2 回になり、`/proc/<pid>/exe` と pid の扱い（`restart`）が変わる。
  - 子の出力を読むスレッドを減らして、arena を増やさない案。割り当ての形が変わるたびに結果が変わる（[Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)の「却下した案」と同じ理由）。
  - `M_TRIM_THRESHOLD` や `malloc_trim` で、解放した領域を戻す案。arena ごとに解放済みの領域が散らばるのが原因なので、区画の数を減らす方が確実で、定期の呼び出しも要らない。測っていない。
- 測定（2026-12-05。WSL2・Linux 6.6.87.2・32 コア）: `origin/main`（tick ごとの仕事を覚える変更を含む。v2.51.0 と同じコード）の `release-assets --no-tag` の実行ファイル（x86_64-unknown-linux-gnu）と、同じ木にこの決定の変更を入れた実行ファイルを、
  環境変数を渡さずに、4 本同時に 180 分回した。形は、隔離した scratch の repository（`HOME`・`TMPDIR`・origin を別にし、常駐する server を 2 つと pull を足し、2 分ごとに commit を push する）に、
  「入力一定」（切り離した pid の名前空間と、固定した `ps` の答え）と「実際の負荷」（マシンの `ps` をそのまま読む）の 2 つ。実メモリとスワップの合計・mapping の数・CPU 時間・64 MiB の境界から始まる無名の領域の数
  （2 つ目以降の arena の heap。「境界から始まる領域」）を、20 秒ごとに読んだ。終わりには、`/proc/<pid>/smaps` を保存し、末尾が 64 MiB の境界にある無名の `---p`（heap の予約の残り）の数も数えた。
  どの run もスワップは 0 だった。傾きは、60 分から終わりまでの最小二乗法の値。

        形              変更    境界から始まる領域（始め→終わり） 末尾が境界の ---p（終わり）  実メモリ（0→180 分）  傾き（60→180 分）  mapping の数の最大   CPU 時間
        入力一定        なし    29 → 29                           29                          18.5 → 33.5 MB       +3.32 MB/h         169                  66 s/h
        入力一定        あり    0 → 0                             1                           14.0 → 18.5 MB       +0.35 MB/h         114                  65 s/h
        実際の負荷      なし    30 → 30                           31                          17.7 → 36.1 MB       +2.22 MB/h         176                  67 s/h
        実際の負荷      あり    0 → 0                             1                           15.5 → 18.4 MB       -0.09 MB/h         114                  67 s/h

  変更ありの「境界から始まる領域 0」は、arena の heap が無いことを言わない。変更ありの実行ファイルには、main の arena（`[heap]`）のほかに、arena の heap が 1 つ在る（上限 2）。
  その heap の書き込める部分（rw）は、直前の領域（スレッドの stack。guard の 1 page と、その下の rw 2 MiB）と 1 つの領域に合わさって見え、境界から始まらないので、「境界から始まる領域」の数が 0 になる。
  heap の予約の残り（末尾が境界の `---p`）は合わさらないので、この数を見ると 1 である。保存した `smaps` では、この rw の領域は入力一定で 3.2 MB、実際の負荷で 3.5 MB で、
  heap と、その下の stack（同じ smaps の別のスレッドの stack は 24〜40 kB）の合計である。stack と heap は 1 つの領域なので、`smaps` から heap だけの量は分けられない。
  終わりの実メモリを `/proc/<pid>/smaps` の領域の種類で分けると、変更なしは `[heap]` 3.4 MB と、arena の heap 19.2〜21.8 MB、変更ありは `[heap]` 4.9〜5.2 MB と、arena の heap 1 つ（上の領域の 3.2〜3.5 MB）だった。
  変更なしで 29〜31 の arena の heap が占めていた分が、変更ありでは 1 つに減った。CPU 時間は、同じ形の 2 組の差が 1 s/h 以内だった。変更なしの 2 つは、180 分の間 1 時間に 2〜3 MB 増え続け、変更ありの 2 つは、60 分より後の傾きが 0.5 MB/h 以下だった。
  環境変数 `MALLOC_ARENA_MAX=2` で制限した別の測定（Organizer。391 分）では、傾きが入力一定で +0.08 MB/h、実際の負荷で +0.82 MB/h だった（実際の負荷は、tick ごとの仕事を覚える変更を含まない実行ファイルで測っている）。
  この変更の傾きは、入力一定でそれより +0.27 MB/h 大きく、実際の負荷でそれより小さい。形と長さと負荷が違うので、同じ水準とは言わない。
  測った条件の限界: 4 本を同時に回し、その間にマシンの負荷が変わった（別のセッションの build と試験、約 50,000 回の短い `harness hook guard` の起動、別の repository の 97 個の busy loop。load average は 58〜90）。
  4 本が同じ負荷を受けるので並べた差は意味を持つが、傾きの絶対値は負荷に依る。180 分では、0.35 MB/h と 0 の違いを言い切れない。
  確かめていないこと: 180 分より長い期間の傾き。arena を 2 つにした後に残る増加（入力一定の +0.35 MB/h）が、残った arena の中の保持なのか、別の原因なのか。aarch64 の動作。
  arena の取り合いが、負荷の高いマシンで CPU 時間以外（応答の遅れ）に出るか。
- 失うもの: 複数のスレッドが同時に確保するときの、arena の lock の待ちが増える。`watch` の CPU 時間は、上の 2 組で変わらなかった（差 1 s/h 以内）ので、測れる大きさの待ちは出ていない。
- 出どころ: 2026-12-05。上の glibc への切り替えの調査で、glibc のままの増加が測られた。Organizer が Issue にし、Worker が測って実施した。

# 公開の前の資産と導入の確認は、バージョンを変えない試験用の Release で行う

- 後の決定が変えた点: 公開した Release は、試験用のものも tag と資産を変えられない。消した後も同じ tag の名前は使えないので、試験のたびに連番を進める（→ [GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない](#github-の-immutable-releases-を有効にし公開した-release-の-tag-と資産は変えない)）。
- 症状（実測）: 2026-12-05、v2.51.0 の公開の前に、`crates/agents-harness/Cargo.toml` と `Cargo.lock` のバージョンを `2.51.0-rc.1` にして commit すると、commit 前の検査の
  `rust/rust-coverage` が落ち、commit は作られなかった（終了コード 1）。落ちたのは、build 自身のバージョンで `init` を動かす試験
  （`crates/agents-harness/tests/check_derived.rs` 11 件のうち 7 件・`crates/agents-harness/tests/init_ignored.rs` 4 件のうち 3 件・`crates/agents-harness/tests/usage_error_exit.rs` 3 件のうち 1 件ほか）で、
  `init` が prerelease のバージョンを固定に使えないとして断った。文書の手順（名前に prerelease を付け、`Cargo.toml` を名前に揃える）では、rc の tag を打てなかった。
  前の rc（v1.0.0-rc.1、2026-10-01）は、prerelease を固定に使わない決定より前に打ったもので、その後に rc を打ったことは無かった。
- 決定: 公開の前の資産と導入の確認は、rc の tag（prerelease のバージョンの commit）でなく、試験用の Release で行う。バージョンの数字は進めず、確かめる commit
  （main の先頭）から `release-assets <probe> --no-tag` で資産を作り、prerelease の印を付けた Latest でない Release（tag は `probe-<Issue 番号>-<連番>`）に付け、
  mise の置き場を `tmp/` の下に閉じて tag を明示して入れ、確かめた後に Release と tag を消す。手順は docs/release.md の「テスト用の Release」。
  - `release-check` は prerelease の名前（`v1.0.0-rc.1`）を受け続ける。prerelease を固定に使えない決定（→ [docs/decisions/sync.md / prerelease のバージョンは固定に使えず、sync と init が拒む](./sync.md#prerelease-のバージョンは固定に使えずsync-と-init-が拒む)）も変えない。
  - 試験用の tag の名前は `probe-` で始め、`v` を付けない。`release-check` の対象（`v<メジャー>.<マイナー>.<パッチ>`）に入らず、バージョンの照合も要らない。
- 理由と却下した案: 試験を prerelease のバージョンでも通る形にする案は採らない。落ちた試験は、build 自身のバージョンを固定に使う `init` の正常な経路を測るもので、
  prerelease のバージョンで通すには、「prerelease は固定に使えない」決定を試験の中で外すか、試験が使うバージョンを build のバージョンから切り離す必要がある。
  前者は決定を変え、後者は「この build のバージョンで init が通る」ことの確認を弱める。prerelease のバージョンを `main` に置く形も、`Cargo.toml` が prerelease のまま
  `main` に残る間、`check-derived` を含む試験が通らず、ほかの Worker の commit を止める。試験用の Release は、v2.51.0 の公開の前に Linux の資産の選び方を確かめた形
  （[ハーネスは Rust の実行ファイルで、配布は mise の github backend にする](./architecture.md#ハーネスは-rust-の実行ファイルで配布は-mise-の-github-backend-にする)の実測と同じ）で実際に通った。rc の tag は、バージョンの commit と tag を作る点で公開と同じだけ元に戻しにくいが、
  試験用の Release は、`gh release delete --cleanup-tag` で Release と tag を消せる。
- 限界: 試験用の Release の build は、確かめる commit のバージョン（今の版）で、公開するバージョンの数字を持たない。公開するバージョンの数字（`release-check` の照合と、バージョンの commit）は、公開のときに初めて通る。
  prerelease のバージョンは固定に使えないので、固定を前のバージョンから書き換えて上げる経路は、公開の前に動かせない。公開の直後、派生リポジトリへ知らせる前に scratch の clone で 1 回たどる。
- 出どころ: 2026-12-05。Organizer が v2.51.0 のリリースで見つけ、Worker が決めて実施した。

# Release の資産に入る malloc を、作るたびに確認する

- 症状（実測）: 2026-10-22 の commit 84bc9359（zig の固定を 0.15.2 から 0.17.0 に上げた）から、musl の target の資産に入る malloc が musl の mallocng から zig の libc の `malloc` に替わり、
  v2.15.0 から v2.50.2 の Linux の資産がその形で公開された（→ [Linux の Release の資産は glibc 2.17 以上向けの動的リンクにする](#linux-の-release-の資産は-glibc-217-以上向けの動的リンクにする)の原因）。
  その間、`release-assets` の確認（中身・埋め込みパス・バージョンの答え・同じバイト列）と自己検査は通り続けた。入っている malloc が何かを見る確認が無かった。
- 決定:
  1. `release-assets` が、書いた後の確認に、`malloc` の取り先の行（`malloc: <target>`）を足す。実行ファイルが、動かすマシンの libc に動的に link し、そこから `malloc` を読み込む名前を持つことを見る。
     Linux の target（名前に `-linux-` を含む。gnu に限らない）は `libc.so.6` と `malloc`、macOS（`-apple-darwin`）は `/usr/lib/libSystem.B.dylib` と `_malloc`。名前は、実行ファイルの文字列表に在る、NUL に挟まれた 1 つの文字列で見る
     （`GLIBC_` の版の名前の確認と同じ形。文章の中や、より長い名前の一部は数えない）。Linux の実行ファイルが ELF（64 bit の little endian）のときは、さらに `.dynsym` を読み、`malloc` が未定義（読み込み）であることを見る
     （定義していれば、名前が在っても落とす。`.dynsym` を読めない ELF と、`.dynsym` に `malloc` が無い ELF も落とす）。ELF でないファイル（判定表の sh の偽の実行ファイル）は名前だけで見る。どちらかが無ければ、行が落ちて、書いた資産を消して 1 で終わる。
     `mallopt` など、`malloc` 以外の読み込みが増えても落ちない（gnu の資産は、arena の数を制限するために `mallopt` を読み込む。→ [glibc の build の malloc の arena は実行ファイルの中で 2 つに制限する](#glibc-の-build-の-malloc-の-arena-は実行ファイルの中で-2-つに制限する)）。
  2. build の道具（zig・cargo-zigbuild・rust）のバージョンを上げる手順に、`harness watch` の長い実メモリの測定は入れない。上の行が、道具が替えうる形のうち、静的リンクで自前の libc を持つ形と、`malloc` を定義して export する形を、資産を作るたびに見る。
- 測った条件（2026-12-05。公開済みの資産を `gh release download` で取り、同じ判定を実物に当てた）:

        資産                                  libc.so.6 / libSystem   malloc / _malloc   判定
        v2.50.2 x86_64-unknown-linux-musl     無                      無（`free` だけ在る）  落ちる（`.dynsym` も無い）
        v2.50.2 aarch64-unknown-linux-musl    無                      無                    落ちる
        v2.51.0 x86_64-unknown-linux-gnu      有                      有（`.dynsym` で未定義）通る
        v2.51.0 aarch64-unknown-linux-gnu     有                      有（`.dynsym` で未定義）通る
        v2.50.2・v2.51.0 aarch64-apple-darwin 有（libSystem.B.dylib）  有                    通る

  この変更を入れた commit（916a28dd）から `release-assets probe-763 --no-tag` で作った 3 つの資産（x86_64・aarch64 の gnu と aarch64 の macOS）は、`malloc` の行を全部通り、終了コード 0 で終わった（rust 1.100.0・zig 0.17.1・cargo-zigbuild 0.24.1。2026-12-05 15:17〜15:29 JST、12 分）。
  v2.50.2 の x86_64 の musl の実行ファイルには、`free` が単独の名前として在る（aarch64 には無い）。そのため、`free` や、`malloc` 1 つだけを手がかりにせず、ライブラリの名前と `malloc` の 2 つを要る形にした。
  macOS の名前は、実物の Mach-O の中で NUL に挟まれた文字列として読めた（dylib の load command の文字列も同じ）。
- 理由と却下した案: 決めたこと（Linux は動かすマシンの glibc、macOS は macOS の malloc）を、そのまま実行ファイルの link の形で見る。Linux は `.dynsym` まで読む（名前だけでは、定義して export した `malloc` も通る）。
  判定表の偽の実行ファイル（`FAKE_MISE`）は sh のスクリプトで ELF の構造を持たせられないので、ELF でないファイルは名前だけで見る形にし、`.dynsym` の読みは、最小の ELF を作る単体試験の対（読み込みは通り、定義は落ちる）で持つ。
  macOS は Mach-O の symtab を読まず、名前だけで見る。静的リンクで自前の libc を持つ資産（v2.15.0 から v2.50.2 の形）は、どちらの arch でも落とす。
  - 長い実メモリの測定を手順に入れない理由: gnu の資産の malloc は動かすマシンの glibc で、zig・cargo-zigbuild・rust の宣言が替えうるのは、その取り先が自前の malloc に替わることだけである。静的リンクの libc と、定義して export した `malloc` は上の行が見る。link した C の allocator と Rust の global allocator の変更は見ない（下の限界）が、どちらも依存やコードの変更を伴い、道具のバージョンアップだけでは起きない。
    取り先が同じなら、増え方は harness 自身の割り当ての形で決まり、道具のバージョンには依らない。長い測定は、同じ負荷で 30 分から数時間かかり、run ごとの差が 2 倍ほど出る（上の「Linux の Release の資産は…」の症状の測定）ので、
    道具を上げるたびの確認には重い。割り当ての形を変える変更（glibc の arena の設定など）の確認は、その変更の Issue で行う。この決定を見直す条件: 取り先の行が通ったまま、道具を上げた後に実メモリの増加が見つかったとき。
  - `glibc` の行に足す案: `glibc` の行は gnu の target にだけ付く。musl の target を TARGETS に戻したとき、その行は付かないので、`malloc` の行は Linux の target 全部に付ける別の行にした。
- 限界（この確認が見ないもの）:
  - 動的リンクで libc に繋がったまま、自前の `malloc` を持つが export しない実行ファイル（C の allocator を link して `malloc` も読み込む形）。`.dynsym` は読み込みのままなので通る。
    C の allocator を link する形は Rust の依存の追加を伴い、その決定（→ [docs/decisions/architecture.md / Rust の依存は serde_json と regex だけを足す](./architecture.md#rust-の依存は-serde_json-と-regex-だけを足す)）の例外として Issue とレビューで扱う。この確認では止まらない。
  - Rust の global allocator を替える変更（`mimalloc` など）。Rust の割り当てだけが替わり、`malloc` の読み込みは残るので通る。
  - macOS の自前の `_malloc`。名前だけで見るので、定義していても通る。
  - macOS の x86_64。資産を付けていない。
- 出どころ: 2026-12-05。Organizer の調査（zig の固定を上げた変更で malloc が替わったのに、どの検査も気づかなかった）で Issue になり、Worker が実施した。

# Release の資産に第三者のライセンスの表示を入れる

- 症状（実測）: 2026-12-26、v2.54.1 の `harness-x86_64-unknown-linux-gnu.tar.gz` の中身は `harness` の 1 ファイルだけで、実行ファイルの中にも MIT・ISC などの
  許諾の文は無かった。実行ファイルは第三者の crate（3 つの target とも 60）と Rust の標準ライブラリを静的に含み（zig の compiler_rt は link の行に在り、表示に挙げる。Linux の 2 つの実行ファイルには
  compiler_rt の部品が 1 つも取り出されないことを後で測った。macOS は確認していない）、MIT・BSD・ISC・Apache-2.0 は
  バイナリの配布にも著作権表示とライセンスの文を添えることを求める。ハーネス自身の LICENSE も入っていなかった。
- 決定:
  1. 各 tar.gz に、`harness` と並べて `LICENSE`・`THIRD-PARTY-LICENSES.txt`・`RUST-STD-COPYRIGHT.html` を入れる。aarch64 の Linux の tar.gz には、5 つ目の `GLIBC-START-SOURCE.txt` も入れる
     （→ [aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)）。`release-assets` は、中身が target ごとの組の名前・権限・バイト列と一致することを確認する。
     `RUST-STD-COPYRIGHT.html` は、固定した toolchain の `share/doc/rust/COPYRIGHT-library.html` を写す（1.100.1 では、x86_64 の linux の toolchain と aarch64 の macOS 向けの配布物で同じ sha256）。
  2. commit するのは一覧（`crates/agents-harness/src/devtools/release_assets/licenses.toml`。crate・バージョン・ライセンスの式・ライセンスのファイル）と、crate が持たない文だけで、
     `THIRD-PARTY-LICENSES.txt` は資産を作るときに cargo の取得済みのソースから組み立てる（同じ Cargo.lock から同じ中身になる）。同じ文面は 1 回だけ書き、当たる部品を添える。
  3. 一覧は、単体テスト（`check --harness` が実行する）と、`release-assets` の build の前の確認が、target ごとに照らす。照らすのは、`cargo tree` の通常の依存（手続き的マクロを除く）の名前・バージョン・ライセンスの式、
     crate の下にあるライセンスのファイル（下の階層を含む）、文が 1 つも無い crate、一覧の rust と zig のバージョンと `.config/mise/conf.d/rust-dev.toml` の宣言。
  4. 依存を足す・外す・バージョンを変えるときは、落ちた行のとおりに一覧を直す。crate にライセンスのファイルが無いときは、上流の文を `license_texts/` に置いて `texts` に書き、取った URL と commit を `source` に書く（記憶から書かない）。
- CPython に倣った部品: `pyshlex` の字句の読み手は CPython の shlex モジュールの書き直し（最初の commit が状態の移り方を移したと書き、状態の値と局所変数の名前が一致する）。`pyjson` の読み手は CPython の json の C のソース、
  `pypath` は CPython の posixpath モジュールに倣う（内部の関数名と条件の一致から）。`pyjson` の書き手は、倣ったかを履歴から判断できず、倣ったものとして扱う。`pytext` はふるまいだけを合わせたと判断し、表示を付けない。
  倣った部品の先頭に出どころを書き、CPython の `LICENSE`（v3.12.3）を `THIRD-PARTY-LICENSES.txt` に入れる。
- 入れていないもの: libunwind（zig の同梱。`Apache-2.0 WITH LLVM-exception` の例外が、object の形に入った部分の表示を求めない）。sudachi が埋め込む `char.def` と `unk.def` は、上流のリポジトリに出どころの記述が無いので、
  sudachi の Apache-2.0 の下に挙げる。glibc の起動用の部品のうち、link の例外の文を持つものも挙げない
  （→ [aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる](#aarch64-の-linux-の資産には-glibc-の起動用の部品の表示とソースを入れる)）。
- 理由と却下した案: `mise install` だけをする利用者は、対象の資産 1 つしか受け取らない。アーカイブに入れれば、そのバージョンの表示が実行ファイルの隣に届き、ネットワーク無しで読める。却下した案:
  - 下位コマンド（`harness licenses`）で出す案。実行ファイルだけを写しても表示が残るが、表示の文（`THIRD-PARTY-LICENSES.txt` が約 220 KB、std の表示が約 1.5 MB）が実行ファイルに入り、読むには起動が要る。
  - Release の別の資産にする案。mise は対象のアーカイブだけを取るので、`mise install` の利用者には何も届かない。
  - 生成した全文を commit してバイト列で照らす案。PR で読みやすいが、依存を変えるたびの差分が大きい。
  - cargo-about を足す案。`include_dir`（文が無い）・`sudachi`（文が workspace の根に在る）・標準ライブラリ・zig・CPython は、どちらでも手で扱う。cargo-about は実行して比べていない。
- 出どころ: 2026-12-26。Issue の調査で Worker が案を比べ、Organizer がアーカイブに入れる案を承認し、Worker が実施した。

# aarch64 の Linux の資産には glibc の起動用の部品の表示とソースを入れる

- 症状（実測）: 2026-12-26。zig は Linux 向けの実行ファイルを link するときに glibc のファイルを compile して入れる。どれも LGPL-2.1-or-later で、多くは
  "the Free Software Foundation gives you unlimited permission to link the compiled version of this file with other programs, and to distribute those
  programs without any restriction coming from the use of this file" という例外の文を持つが、aarch64 の `sysdeps/aarch64/start-2.33.S` には無い。
  表示（`THIRD-PARTY-LICENSES.txt`）にも、表示に入れていないものの記録にも、この部品のことが書かれていなかった。
- 測った内容（zig 0.17.1・glibc の下限 2.17。release の build に `-Wl,--print-map` を付けた linker の map と、zig 0.17.1 のソースの `src/libs/glibc.zig`）:
  - x86_64 の Linux の実行ファイルに入るのは、`sysdeps/x86_64/start-2.33.S`・`csu/abi-note.S`・`csu/elf-init-2.33.c` と、`io/` の `stat64`・`fstat64`・`lstat64`・
    `fstatat64`（どれも `-2.32.c`）。どれも例外の文を持つ。
  - aarch64 の Linux も同じ組で、例外の文が無いのは `start-2.33.S` だけ。
  - 例外の文が無い `csu/init.c` は `Scrt1.o` に compile されるが、`--gc-sections` が落とし、どちらの実行ファイルにも残らない。
  - `libc_nonshared.a` に入り得るほかのファイル（`atexit.c` など）は例外の文を持つので、ハーネスのコードが変わっても、例外の無い部品は増えない。
  - zig の compiler_rt と ubsan_rt は link の行に在るが、どの部品も取り出されない。macOS は確認していない（zig の macOS 向けの linker は map を出さない）。
  - zig の `start-2.33.S` は、glibc 2.33 の `sysdeps/aarch64/start.S` を書き換えたファイルで、同じではない。upstream は 2022-08-26 の commit 06d4381dd8
    （"csu: Change start code license to have link exception"）で aarch64 の `start.S` に例外の文を足した。commit の本文は "The start code can get linked into
    dynamic linked executables where LGPL would require shipping the source or linkable binaries when the executable is distributed. On some targets the
    license exception was missing in start.S"。この後の許諾が zig の古い写しに及ぶかは文面から決まらないので、前提にしない。
- 決定: aarch64 の Linux のアーカイブだけに次を入れる。x86_64 の Linux と macOS のアーカイブは変えない。
  1. `THIRD-PARTY-LICENSES.txt` の先頭（部品の一覧より前）に、この実行ファイルが `start-2.33.S` を含み、その部品と利用が LGPL 2.1 以降の対象であることを書き、
     LGPL 2.1 の全文を入れる（glibc-2.33 の tag の `COPYING.LIB`。zig の配布物は持たない）。対応する文は第 6 節の "You must give prominent notice with each copy of
     the work that the Library is used in it and that the Library and its use are covered by this License. You must supply a copy of this License."。
  2. 5 つ目のファイル `GLIBC-START-SOURCE.txt` に、`start-2.33.S` と、この target 向けに zig が compile するときに include する全部のファイル（42 ファイル）を、
     パスを先に書いて入れる。資産を作るときに、固定した zig の lib から写す。対応する文は第 6 節 a の "Accompany the work with the complete corresponding
     machine-readable source code for the Library" と、第 0 節の "complete source code means all the source code for all modules it contains, plus any associated
     interface definition files, plus the scripts used to control compilation and installation of the library"。compile の option は zig の `src/libs/glibc.zig` に
     在り、ファイルには写さず、zig のソースの URL を書く。
  3. 第 6 節 a の "work that uses the Library"（"as object code and/or source code, so that the user can modify the Library and then relink"）は、ソースで渡す。
     ハーネスのソースは、GitHub が同じ Release のページに付ける tag のソースのアーカイブ（第 6 節 d の "from the same place"）。crate は `Cargo.lock` が固定する
     crates.io などの公開されたソース、Rust の標準ライブラリは固定した toolchain のバージョンの公開されたソース。crates.io などが "the same place" に当たるかは
     読み方の問題で、決まっていない。第 6 節が添えなくてよいとするのは OS の "major components" と一緒に配られるものなので、静的に link する標準ライブラリは
     crate と同じに扱う。ソースのアーカイブを取れるのは、リポジトリを読める人に限られる（2026-12-26 の時点でリポジトリは非公開）。
  4. 変更した部品で build し直す手順を `GLIBC-START-SOURCE.txt` に書く。zig の lib の写しで `start-2.33.S` の入口に `nop` を 3 つ足し、`ZIG_LIB_DIR` にその写しを
     指定してハーネスを aarch64 の Linux 向けに build すると、実行ファイルの入口の命令がその 3 つで始まった（2026-12-26）。
  5. 第 6 節の "provided that the terms permit modification of the work for the customer's own use and reverse engineering for debugging such modifications" の
     条件に当たるハーネスのライセンスは Apache-2.0 で、派生の作成を許し、解析を禁じる条項を持たない。ハーネスは実行時に著作権表示を出さない。
  6. 照合: `crates/agents-harness/src/devtools/release_assets/licenses.toml` の `[glibc]` に、glibc の下限と、2 つの digest（配るソースの 42 ファイルと、Linux の実行ファイルに link され得る残りの 18 ファイル）を置く。
     `release-assets` は Linux の target を作るとき、build の前に、build の zig で小さいプログラムを x86_64 と aarch64 の Linux 向けに専用の cache で link し、
     zig の cache の manifest から compile されたファイルを読んで、`[glibc]` と照らす。`[toolchain]` の zig のバージョンだけでは、番号を書き換えれば確認し直さずに
     通る。`check --harness` には入れない（検査に zig を要らないままにする）。
- 理由と却下した案:
  - glibc の下限を 2.34 以上に上げる案: zig は例外の文を持つ `start.S` を使うが、glibc が 2.34 より古いシステムで動かなくなる。
  - 自前の起動用のファイルを link する案: 保守する対象が 1 つ増える。
  - ソースを Release の別の資産にする案: `mise install` は対象のアーカイブだけを取るので、利用者に届かない。
  - `cargo vendor` の tarball を Release の資産に足す案: crate のソースも同じ場所から渡せるが、Release の手順が変わる。足していない。
  - upstream の URL だけを書く案: zig のファイルは upstream のファイルと違う。
- 出どころ: 2026-12-26。Issue の調査で Worker が linker の map と zig のソースで確認して案を出し、Organizer が承認した。

# バージョンアップする人への知らせは Release の本文に置く

- 後の決定が変えた点: 公開の後の Release の本文は英語で書き、PR の本文の節の見出しは `## After upgrading`、Release の本文の節は
  「After upgrading」と「Before upgrading」にした（→ [i18n.md / GitHub に書く文の言語は [language] github で選び、書かないときはリポジトリの言語にする](i18n.md#github-に書く文の言語は-language-github-で選び書かないときはリポジトリの言語にする)）。
- 症状（実測）: 2026-12-26、main d8a16ec6 で、`docs/upgrade.md` の最上位の節 31 個のうち 19 個が、1 つのバージョンの変更の知らせだった。
  バージョンアップのたびに使う手順が知らせに埋もれ、文書は今のバージョンのふるまいだけを説明するという決定と食い違っていた。
  同じ内容は、手で書く Release の本文の「バージョンアップの後に」にもあった。英語版を対にすると、知らせ 1 件ごとに 2 言語の節が要る。
- 決定: バージョンごとの知らせは Release の本文にだけ置き、`docs/upgrade.md` は毎回の手順と、複数のバージョンの Release の本文を読む
  コマンドを持つ。知らせは、変更を作った人が PR の本文の `## バージョンアップの後に` に書き、Release の手順が commit の本文から集める
  （→ [docs/development.md / バージョンアップする人がすることは PR の本文に書く](../development.md#バージョンアップする人がすることは-pr-の本文に書く)）。
  公開の後の Release の本文の言語は、この決定では決めていない。
- 理由と却下した案: Release の本文は、バージョンアップする人がどのバージョンの分を読むかが決まる置き場で、対の検査の対象でない。
  公開するリポジトリは今の内容の写しから始めるので、過去の知らせを持ち越さない。却下した案: 知らせ専用の文書を新しく作り（
  英語版を対にする）置く形（Release の本文と同じ内容の 2 つ目の写しになり、1 件ごとに対の 2 節と目次の行が要る）。`docs/upgrade.md` の中の
  別の部分に置き続ける形（文書が伸び続ける）。
- 出どころ: 2026-12-26。Worker の案を Organizer が承認した。

# GitHub の immutable releases を有効にし、公開した Release の tag と資産は変えない

- 症状（実測）: 2026-12-28 の時点で、公開した Release の tag と資産は後から変えられ、資産に attestation は無かった。GitHub の文書
  （[immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)。2026-12-28 に読んだ）では、
  有効にすると、公開した後は tag を動かせず、資産は変更も削除もできず、title と notes は直せる。Release は消せて、tag もその後で消せるが、
  同じ tag の名前は使えない。公開の手順は、draft を作り、資産を付けてから公開する形を勧めている。
  - mise の導入（WSL2 x86_64、GitHub の token 無し、mise の置き場を隔離）: release attestation だけを持つ資産
    （`github:denoland/deno@v2.9.10`。predicate type は `https://in-toto.io/attestation/release/v0.2`）を、mise 2026.8.10・2026.10.3・
    2026.10.17・2026.12.20 が入れ、4 つとも `GitHub artifact attestations verified` を出した。attestation の無い
    `github:Vaduz/agents-harness@v2.56.0` は、mise 2026.10.17 で今も入る。
  - gh 2.103.0: `gh release verify v2.9.10 -R denoland/deno` は通る。取得した資産の `gh release verify-asset` は通り、1 byte を足した
    ファイルでは終了コード 1 になる。このリポジトリの v2.56.0 は `no attestations for tag v2.56.0` で終了コード 1。
  - GitHub Actions（2026-12-28、ubuntu-latest、mise 2026.12.19、job の token を `MISE_GITHUB_TOKEN` に渡し、権限は `contents: read`、
    mise の cache は使わない）: 同じ deno の資産が入り、`GitHub artifact attestations verified` が出た。この行は `mise install --verbose` の
    出力に在り、付けない出力には無かった。
- 決定:
  - このリポジトリの immutable releases は有効のままにする。この後に公開する Release には、GitHub が release attestation を付ける。
  - 公開した Release の tag と資産は変えない。直すときは新しいバージョンを公開する。試験用の Release の tag の名前は、1 度しか使わない。
  - 手順は docs/release.md の「公開する」。公開の後に `gh release verify` と `gh release verify-asset` で確認する。
  - build provenance（資産を作った workflow を示す attestation）は、この決定に含めない。資産は今までどおり手元で作る。
- 理由と却下した案: ユーザが有効にすると決めた。得るものは、公開した後に tag と資産が差し替わらないことと、利用者が資産を release attestation と
  照らせること。失うものは、公開した後の資産の直しで、不具合が見つかるたびにバージョンが進む。却下した案: 無効のままにする（差し替えを
  GitHub の側で止められず、attestation も付かない）。job の token で導入が失敗すれば無効に戻す、としていたが、上の測定で通った。
- 確認していないこと: 2026.8.10 より古い mise。非公開の派生リポジトリの job の token（測定の run は公開のリポジトリのもの）。
- 追補（有効にした後の、このリポジトリの Release。2026-12-30、gh 2.103.0・mise 2026.10.17）: `probe-15-1` と v3.0.0 は `isImmutable` が true で
  公開され、2 つとも `gh release verify` と `gh release verify-asset` が終了コード 0 で終わった。2 つとも `mise install -v` が
  `GitHub artifact attestations verified` を出した。`gh release delete probe-15-1 --yes --cleanup-tag` は Release と tag を消し、
  `gh release view` は `release not found`、`git ls-remote --tags` は何も出さなかった。
- 追補（attestation の無い Release の導入）: mise の github の backend は、資産を取った後に attestations を GitHub の API で引いて確認し、無ければ（404）通る。
- 追補（不具合の在る Release）: 消さないのを既定にする。消すと、そのバージョンを固定したリポジトリが導入できなくなり、同じ tag の名前は使えない。消すときは先にユーザに確認する。
- 出どころ: 2026-12-28。ユーザが有効にすると決め、Organizer が Issue にし、Worker が Actions の測定と文書を実施した。

# Organizer のマシンの固定は公開の後にユーザに聞き直さずに書き換える

- 症状（実測）: 記録に残る実測は無い。
- 決定: Organizer のマシンの、マシン全体の mise の設定がハーネスのバージョンを固定しているときは、公開の後の確認が通った後に、Organizer がユーザに聞き直さずに、公開したバージョンへ書き換える。
  prerelease の tag では書き換えない。派生リポジトリの固定は、そのリポジトリの Organizer が変える。手順は docs/release.md の「公開の後」。
- 理由と却下した案: 理由と却下した案は、記録に残っていない。
- 出どころ: 2026-11-08。ユーザ。

# 公開パッケージ next-watch は archive し、並行して保守しない

- 症状（実測）: 記録に残る実測は無い。
- 決定:
  - agents-harness を公開した後に、公開パッケージ next-watch を archive する。next-watch を並行して保守しない（直しは harness に
    だけ入れる）。
  - GitHub のリポジトリは 2026-12-28 に archive した。この状態のままにする。npm の deprecate と README の案内は行わず、npm の
    package が案内の無いまま install できることは受け入れる。
- 理由と却下した案: 理由は記録に残っていない。却下した案: npm の deprecate と README の案内（行わない）。
- 出どころ: 2026-10-16 のユーザの決定（公開の後に archive し、並行して保守しない）と、2026-12-28 のユーザの決定（この状態の
  ままにする）。
