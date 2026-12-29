# 実物の Claude と Codex を測る

restart・watch・sessions・message などの測定で、実物の Claude と Codex を起動するときは、ユーザの設定の置き場に触れない形で
起動する。tmux のサーバを分けるだけでは隔離にならない。サーバを分けても `~/.claude`・`~/.claude.json`・`~/.codex` は共有で、
測定用の Claude の `/model` が `~/.claude/settings.json` の `model` を書き換えた。guard と許可の規則は、tmux へ文字を送る
操作しか見えないので、この書き込みを判定できない。選んだ形の理由と、測った条件は
[docs/decisions/devtools.md / 実物のエージェントを測るときは HOME と CODEX_HOME と tmux のサーバを分ける](./decisions/devtools.md#実物のエージェントを測るときは-home-と-codex_home-と-tmux-のサーバを分ける)
にある。この手順は、ハーネスの開発の測定のためのもので、派生リポジトリには届けない。

# 隔離する対象

隔離の中身は 4 つ。

- `HOME` を作業用のディレクトリに替える。`~/.claude` と `~/.claude.json` の両方がその下に作られる。`harness sessions` と
  `harness watch` も `HOME` の下を読むので、同じ環境で打てば隔離したセッションを読める。
  隔離したセッション（ユーザの token を渡す形でも）は、`HOME` が違うので、本物の `HOME` の読み手の `harness sessions` と dashboard には載らない。
  同じ隔離した環境で打つ読み手には載る（→ [docs/decisions/events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./decisions/events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。
- `CODEX_HOME` を作業用のディレクトリに替える。
- `CLAUDE_CONFIG_DIR` は渡さない（下の `iso` は `env -i` で外す）。渡すと、Claude の `sessions/`・`projects/`・`settings.json`・`.credentials.json` と、`~/.claude.json` に当たる設定のファイルは、`HOME` でなくそのディレクトリの下にできる
  （Claude Code 2.1.337 で測った、2026-12-05）。`harness sessions` などの読み手も、その変数に従う。
- `TMPDIR` を作業用のディレクトリ（`$ISO/tmp`）に替える。`harness message` の送り箱は `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/` にあり、
  `TMPDIR` が無いと、隔離した Codex が sandbox の中から打った件が、実運用のセッションと同じ `/tmp/agents-harness-<uid>/outbox/` の下に
  できる。置き場の消し方を間違えると、まだ届けていない実運用の件を消すおそれがある。絶対パスで渡す（相対パスは無いものと読まれ、`/tmp` に戻る）。
  tmux の socket は、107 バイトの上限があるので、`TMPDIR` とは別の短いディレクトリのままにする。
- tmux のサーバを分ける。`TMUX_TMPDIR` を短いディレクトリに向ければ、既定の名前のサーバがそこにできる。`harness sessions` も同じ
  `TMUX_TMPDIR` で、そのサーバのペインを読む。socket のパスが 107 バイトを超えると接続できない（`File name too long`）ので、
  scratchpad の下でなく短い `/tmp` の下に置く。

# 準備

認証の形は 2 つある。本物のモデルの応答が要らない測定（hook・メッセージの配信・再起動・画面の表示など）は、認証を渡さず、
手元の代わりの API に向ける。本物の応答が要る測定だけ、下の
[token を渡す方式](#token-を渡す方式)の形にする。

どちらの形も、始めは次の準備を打つ。認証のファイルは読まない。

```bash
ISO=/path/to/scratchpad/isolated               # HOME と CODEX_HOME を置く。測定の後に消す（リポジトリの外に置く理由が在る例外。tmp-workspace の skill。CLAUDE.md の読み込みを測るときは下の注）
SOCK=$(mktemp -d /tmp/isolated-tmux.XXXXXX)    # tmux の socket。短いパスに置く
ISO_SOCK="$SOCK/tmux-$(id -u)/default"         # TMUX_TMPDIR=$SOCK のとき、サーバの socket はここにできる。終わらせるときに -S で明示する
mkdir -p "$ISO/home" "$ISO/codex" "$ISO/tmp" "$ISO/work" && chmod 700 "$ISO"
git -C "$ISO/work" init -q                     # Codex の信頼の確認は git の clone でだけ出る

# 測定の前の、ユーザの設定の hash と、実運用の送り箱の一覧。後で同じになることを見る
BEFORE=$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)
OUTBOX_BEFORE=$(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)
```

測る対象がこの clone の build のときは、下の `harness` の代わりに `target/debug/harness` を絶対パスで打つ。`PATH` の `harness` は、
clone の外では、固定したバージョンの実行ファイルになる。

# 認証情報を渡さない方式

CLI・hook・guard・ハーネスは本物で、モデルの応答だけが代わりのものになる。この形は Claude の分だけで、Codex は測っていない。
次の代わりの API は、どの要求にも固定の 1 文を返す。ツールの呼び出し（PreToolUse の hook）を測るときは、応答に `tool_use` を
返すように書き足す。

```bash
cat > "$ISO/api.py" <<'EOF'
import json, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

def events(model):
    message = {"id": "msg_1", "type": "message", "role": "assistant", "model": model, "content": [],
               "stop_reason": None, "usage": {"input_tokens": 1, "output_tokens": 1}}
    yield {"type": "message_start", "message": message}
    yield {"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}
    yield {"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "stand-in reply"}}
    yield {"type": "content_block_stop", "index": 0}
    yield {"type": "message_delta", "delta": {"stop_reason": "end_turn"}, "usage": {"output_tokens": 2}}
    yield {"type": "message_stop"}

class Handler(BaseHTTPRequestHandler):
    def reply(self, kind, text):
        data = text.encode()
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(data)

    def do_GET(self):
        self.reply("application/json", "{}")

    do_HEAD = do_GET

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        model = body.get("model", "stand-in")
        if "count_tokens" in self.path:
            self.reply("application/json", json.dumps({"input_tokens": 1}))
        elif body.get("stream"):
            text = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events(model))
            self.reply("text/event-stream", text)
        else:
            message = next(events(model))["message"]
            message.update(content=[{"type": "text", "text": "stand-in reply"}], stop_reason="end_turn")
            self.reply("application/json", json.dumps(message))

server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
with open(sys.argv[1], "w") as port:
    port.write(str(server.server_address[1]))
server.serve_forever()
EOF
python3 -I "$ISO/api.py" "$ISO/port" > "$ISO/api.log" 2>&1 &
API_PID=$!
sleep 1

# 初回の確認（テーマ・フォルダの信頼）は、隔離した HOME の ~/.claude.json に先に書いて出さない
jq -n --arg work "$ISO/work" '{hasCompletedOnboarding: true, theme: "dark", projects: {($work): {hasTrustDialogAccepted: true}}}' \
  > "$ISO/home/.claude.json"

# 隔離した環境で打つ。env -i が要る。TMUX・AGENT_ROLE・CLAUDE_*・CODEX_* が測定のセッションに入るのを防ぐ。
# ANTHROPIC_AUTH_TOKEN は代わりの API 向けの意味の無い値で、ユーザの token ではない
iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$ISO/port")" ANTHROPIC_AUTH_TOKEN=stand-in \
  CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 "$@"; }

# 後の Bash の呼び出しのために、ここまでの値と iso を書き出す
{ typeset -p ISO SOCK ISO_SOCK BEFORE OUTBOX_BEFORE API_PID; typeset -f iso; } > "$ISO/env.sh"
```

claude は、scratchpad の下の `CLAUDE.md` を読み込まない（Claude Code 2.1.358、`--debug-file` のログに `not loading … scratchpad` と出る。
2026-12-26）。`CLAUDE.md` を読むかどうかを測るときは、`mktemp -d /tmp/<名前>.XXXXXX` で作った場所を `ISO` にし、測定の後に消す。

シェルの変数と関数は、エージェントの Bash の呼び出しをまたがない。後の呼び出しは、始めに `. <ISO の絶対パス>/env.sh` を打つ
（ISO の変数もまだ無いので、パスをそのまま書く）。上のブロックは打ち直さない。打ち直すと、tmux の socket と代わりの API が別の
ものになり、測定の前の hash は測定の後の値で取り直される。

`ANTHROPIC_BASE_URL` は `127.0.0.1` だけに向ける。起動の表示は `API Usage Billing` になり、入力を 1 つ送ると
`stand-in reply` が返る。隔離した `HOME` の `~/.claude.json` に上の 3 つの欄を書いておくと、初回の確認は出ない（Claude Code 2.1.358、2026-12-24）。

# token を渡す方式

この形の認証の段（`~/.claude/.credentials.json` から access token を読んで渡す）は、Claude Code の auto mode の確認が止める
（Worker のセッションで 2 回。2026-12-24）。止められたら、コマンドを言い換えたり分けたりせず、許可の規則や設定も足さずに、
Organizer（居ないときはユーザ）に知らせる。

認証は、更新できない形で渡す。写しの token が更新されると、もとの token が使えなくなる可能性がある。

- Claude は access token だけを環境変数 `CLAUDE_CODE_OAUTH_TOKEN` で渡す。refresh token を渡さないので更新できず、隔離した
  `HOME` に認証のファイルは作られない。access token の有効期間は数時間で、切れると応答しなくなる。測る前に残りを見る。
- Codex は `auth.json` の写しを作り、`refresh_token` を無効な値に替える。`refresh_token` の欄が無い写しでは、Codex は 401（`Missing bearer`）
  になった。無効な値を入れた写しでは応答し、更新は起きなかった。更新を試みても無効な値なので失敗し、もとの token には届かない。
  symlink は使わない。更新がファイルを置き換える書き方なら、もとのファイルが古い token のまま残る。

```bash
# 認証。1 行目は access token の残りの分。測定の長さより短ければ、ユーザのセッションが更新した後にやり直す
jq '((.claudeAiOauth.expiresAt / 1000 - now) / 60) | floor' ~/.claude/.credentials.json
ISO_TOKEN=$(jq -r .claudeAiOauth.accessToken ~/.claude/.credentials.json)
( umask 077; jq '.tokens.refresh_token = "unused"' ~/.codex/auth.json > "$ISO/codex/auth.json" )
AUTH_BEFORE=$(sha256sum ~/.codex/auth.json)

# 隔離した環境で打つ。env -i が要る。TMUX・AGENT_ROLE・CLAUDE_*・CODEX_* が測定のセッションに入るのを防ぐ
iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" CLAUDE_CODE_OAUTH_TOKEN="$ISO_TOKEN" "$@"; }
```

# 起動して画面を確認する

起動は、ペインの根をシェルにして、シェルへ起動の行を打つ。エージェントをペインのコマンドにすると、ペインの根がセッション自身に
なり、自分のペインで再起動できない（停止するとペインが閉じる）。モデルは、起動の引数で一番安いものを指す。

```bash
iso tmux new-session -d -s m -x 180 -y 50 -c "$ISO/work" sh
iso tmux send-keys -t m 'claude --model haiku' Enter
iso tmux capture-pane -p -t m                  # 画面を読む
```

token を渡す形では、Codex も起動する。

```bash
iso tmux new-window -t m -n codex -c "$ISO/work" sh
iso tmux send-keys -t m:codex 'codex -m gpt-6-luna' Enter
iso tmux capture-pane -p -t m:codex
```

token を渡す形では、隔離した Claude は最初に確認を出す。テーマ・注意書き（Enter）、フォルダの信頼（`Down` の後に `Enter` で「Yes, I trust this folder」）の順。
Codex は git の clone で信頼の確認を出す（Enter）。確認に答えるのも `iso tmux send-keys` で、答えた記録は隔離した `HOME` と
`CODEX_HOME` に残る。

セッションの見え方は、隔離した環境で打って読む。`watch --once` は cwd の clone を読むので、`$ISO/work` で打つ。

```bash
iso harness sessions
( cd "$ISO/work" && iso harness watch --once --json )
```

# 片付ける

終わったら、ユーザの設定が変わっていないことを見てから、片付ける。Codex は `CODEX_HOME` ごとに常駐の daemon
（`codex app-server --managed-daemon`）を起動し、tmux のサーバを終えても残る。`CODEX_HOME` の下に自分の写しの実行ファイル
（約 500 MB）を置くので、ディレクトリを消す前に daemon を終える。

```bash
[ "$BEFORE" = "$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)" ] && echo 同じ
[ -z "${AUTH_BEFORE:-}" ] || { [ "$AUTH_BEFORE" = "$(sha256sum ~/.codex/auth.json)" ] && echo 認証も同じ; }
diff <(echo "$OUTBOX_BEFORE") <(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)   # 実運用の送り箱。増えた行に、隔離した会話の識別子が無い
ls "$ISO/tmp/agents-harness-$(id -u)/outbox"                                    # 隔離した Codex の件は、こちらにある（Codex を起動していなければ無い）
grep -c "$ISO" ~/.claude.json ~/.codex/config.toml ~/.claude/history.jsonl ~/.codex/history.jsonl   # 全部 0
grep -rl "$ISO" ~/.codex/sessions | head -1                                                        # 何も出ない
iso tmux -S "$ISO_SOCK" list-sessions                                              # 届く先を見る。隔離した環境のセッション（m）だけが出る
iso tmux -S "$ISO_SOCK" kill-server
[ -z "${API_PID:-}" ] || kill "$API_PID"                                        # 代わりの API を終える
```

tmux のサーバを終わらせる `kill-server` と `kill-session` は、`-S` か `-L` で socket を明示した形でだけ打つ。明示の無い形は、`TMUX_TMPDIR` を
前に付けても `iso` を通しても、pane の中では `$TMUX` が勝ってユーザの tmux のサーバに届き、動いている全部のセッションが終わる（2026-11-15 に起きた）。
guard が止める（→ [hook は止める側と止めない側に分ける / guard は事故になりやすい形を止める仕組みで、境界ではない](../src/agents_harness/docs/hooks.md#guard-は事故になりやすい形を止める仕組みで境界ではない)。
決定の記録は [guard — 決定の記録 / guard は tmux のサーバとセッションを終わらせる形を、届く先が文字から言えるときだけ通す](./decisions/guard.md#guard-は-tmux-のサーバとセッションを終わらせる形を届く先が文字から言えるときだけ通す)）。
隔離した環境を複数作ったときは、環境ごとに自分の socket のパス（上の ISO_SOCK）で 1 つずつ終わらせる。`/tmp/isolated-tmux.*` のような glob で一括に終わらせる形は書かない
（ほかのセッションの環境も含むため）。

daemon は、パスを `^` で始めた pattern の `pkill` で終える。guard は `pkill` を他のコマンドと同じ Bash の呼び出しに入れることを
止めるので、単独の呼び出しで打つ。daemon が終わったことを `pgrep -f` で確認してから、置き場を消す。

```bash
pkill -f "^$ISO/codex/packages/"
```

```bash
rm -rf "$ISO" "$SOCK"
```

`~/.claude.json` の hash は比べない。動いている他のセッションが書き続けるので、測定と関係なく変わる。測定のディレクトリの行が
増えていないことを、上の `grep` で見る。

# 隔離で変わるふるまい

隔離で変わるふるまいがある。測定の結果をユーザの環境の結果として読まない。

- ユーザの `settings.json` の値（モデル・hook・plugin・MCP・許可の規則）は効かない。測る clone の `.claude/settings.json` は、
  cwd で決まるので効く。
- 初回の確認（テーマ・信頼）と、Claude の auto mode の案内が出る。
- Claude の認証が環境変数の token なので、`harness watch` の Claude の quota は `cannot read credentials` になる。Codex の
  quota は、隔離した `auth.json` で読める。
- 隔離したセッションは ListAgents に出ない。`harness message` の宛先にも出なかった（隔離したセッションの `harness sessions` の行に役割が無い）。
- `harness sessions` をユーザの環境で打つと、隔離したセッションの行が出る（`ps` がマシン全体を見るため）。Claude の行は記録が
  無く、ペインと役割が `-`。Codex の行はモデルが出る。置き場の列が隔離のディレクトリを指す。

# ホストの画面の標本を採り直す

ハーネスは、Claude Code と Codex が仕様として約束していない画面の文面とキーの順を読んで動く機能を持つ（フォルダの信頼の確認の見出し・
入力欄の判定・`/model` と `/effort` の画面と動かすキー・通知の行を打った後の確認）。ホストが更新されて画面が変わると、その機能は
止まる側に倒れて何もしない。画面の変わりを人の調査より先に知るため、読む所の単体テストは、実物の画面の標本を読む。決めた理由と、
作らないと決めた点検は
[docs/decisions/devtools.md / ホストの画面を読む所は、実物の画面の標本を使う単体テストで守り、ホストを起動して画面を読む点検は作らない](./decisions/devtools.md#ホストの画面を読む所は実物の画面の標本を使う単体テストで守りホストを起動して画面を読む点検は作らない)にある。

- 置き場は `crates/agents-harness/tests/host_screens/<claude|codex>/<ホストのバージョン>/<名前>.txt`。ファイルの先頭に `host:`（`Claude Code 2.1.332`・
  `codex-cli 0.171.0`）・`date:`（採った日）・`taken:`（採ったコマンドと条件）・`abridged:`（切った所・直した所。切らなければ書かない）・`note:` の行を書き、
  `--- screen ---` の行の次から、画面そのままを置く。判定表のために手で作った画面は標本ではなく、使うテストの中に置く。
- 標本とそのバージョンの一覧は、`find crates/agents-harness/tests/host_screens -name '*.txt' | sort`。ディレクトリ名が、採ったホストのバージョンで、
  先頭の `host:` の行と食い違うと、単体テスト（`host_screens` の試験）が落ちる。ホストが新しくなったときは、`claude --version` と
  `codex --version` を、ディレクトリ名と比べる。新しいホストと違うバージョンの標本が、採り直す候補になる。
- 標本を使うテストは、標本のパスで探す（`grep -rn 'screen("claude", "2.1.332", "model-picker")' crates/agents-harness/src`）。どのテストも読まない標本は、
  単体テストが落とす。
- 採り方は、上の隔離した環境でホストを起動し、読む側のコードと同じ flag で `tmux capture-pane` を打つ。信頼の確認・起動の表示は `-p`、入力欄の判定は `-e -p`、
  `/model` と `/effort` は `-p -J`。幅は 100 桁（狭いペインの形を採るときは幅を変え、名前と `note:` に幅を書く）。モデルを呼ばない操作だけで採る。
  入力欄へ打つ文は Enter を送らず、次の文を打つ前に画面を読んで、欄が空になったことを確認する（欄に残った文へ次の文が続き、Enter で 1 回分のモデルの呼び出しが走った）。
- 標本に、ユーザの名前・実在するパス・会話の中身・セッションの識別子を残さない。作業用のディレクトリは `/tmp/isolated/work` に替え、画面の上の起動の表示と前の発言は切って
  `abridged:` に書く。行末の空白は除く。名前とパスは、単体テスト（`host_screens` の試験）が見る。
- 採った後は、標本を使うテストを回す（標本のパスで探した所と、`src/agents_harness/bin/bootstrap check --harness`）。読みが落ちたときは、直す前に、
  画面の何（文面かキーの順）が変わったかを書き留める。標本を古いまま残すテストと、新しい標本を使うテストを対にして持つと、変わった所が分かる。
- 画面を読まずに、キーだけを送る所（`crates/agents-harness/src/stop/end.rs` が送るキー、`/clear` の後の新しい会話の id の待ち）には、標本が無い。ホストを新しくした後は、隔離した環境のペインで、
  `crates/agents-harness/src/stop/end.rs` の順にキーを送ってエージェントが終わることを見る。
