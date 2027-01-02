# 実物の Claude と Codex を測る

restart・watch・sessions・message などの測定で、実物の Claude と Codex を起動するときの手順。この手順はハーネスの開発の測定に使うもので、
派生リポジトリには配布しない。

どのステップでも、次の 3 つを守る。

- ユーザの設定のディレクトリ（`~/.claude`・`~/.claude.json`・`~/.codex`）に書き込まない。tmux のサーバを分けるだけでは、これらは共有のままである。
  guard と許可の規則は、tmux に文字を送る操作しか見えないので、隔離していないホストがそこに書き込んでも止められない。
- すべての tmux のコマンドで、`-S "$ISO_SOCK"` を付けてソケットを指定する（→ [tmux のサーバを終了する](#tmux-のサーバを終了する)）。
- 終了するのは、自分が起動したサーバとプロセスだけにする。

認証の方式は 2 つある。本物のモデルの応答が要らない測定（フック・メッセージの配信・再起動・画面の表示など）は
[認証情報を渡さない方式](#認証情報を渡さない方式) を使う。本物の応答が要る測定だけ、[token を渡す方式](#token-を渡す方式) を使う。

次の順に進める。

1. [隔離する対象](#隔離する対象) と [準備](#準備) を読み、方式を 1 つ選んで、選んだ方式のセクション
   （[認証情報を渡さない方式](#認証情報を渡さない方式) か [token を渡す方式](#token-を渡す方式)）を最後まで読む。
2. 準備のブロックと、選んだ方式のブロックを、1 回の Bash の呼び出しで続けて実行する。
3. [起動して画面を確認する](#起動して画面を確認する)（両方の方式）。
4. [片付ける](#片付ける)（両方の方式。方式ごとのステップがある）。

隔離の形を選んだ理由と、測った条件は
[docs/decisions/devtools.md / 実物のエージェントを測るときは HOME と CODEX_HOME と tmux のサーバを分ける](./decisions/devtools.md#実物のエージェントを測るときは-home-と-codex_home-と-tmux-のサーバを分ける)
にある。

# 隔離する対象

下の `iso` という関数が、隔離した環境でコマンドを実行する。`iso` は `env -i` で環境変数を全部外してから、必要なものだけを渡す。
`TMUX`・`AGENT_ROLE`・`CLAUDE_*`・`CODEX_*` が測定のセッションに入るのを防ぐためである。隔離するのは次の 6 つ。

## HOME と CODEX_HOME

- `HOME` を作業用のディレクトリにする。`~/.claude` と `~/.claude.json` の両方が、その下に作られる。`harness sessions` と `harness watch` も
  `HOME` の下を読むので、同じ環境で実行すれば、隔離したセッションを読める。
- `CODEX_HOME` を作業用のディレクトリにする。

ユーザの環境の `harness sessions` と dashboard は、`HOME` が違う隔離したセッションを載せない（token を渡す方式でも同じ）。
隔離した環境で実行した `harness sessions` には載る（→
[docs/decisions/events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./decisions/events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。

## CLAUDE_CONFIG_DIR

`CLAUDE_CONFIG_DIR` は渡さない。渡すと、Claude の `sessions/`・`projects/`・`settings.json`・`.credentials.json` と、`~/.claude.json` にあたる
設定のファイルが、`HOME` でなくそのディレクトリの下にできる。`harness sessions` などの、ホストの記録を読むサブコマンドも、この変数に従う。

## TMPDIR

`TMPDIR` を作業用のディレクトリ（`$ISO/tmp`）にし、絶対パスで渡す。相対パスは指定が無いものと扱われ、`/tmp` に戻る。

`harness message` の送り箱は `${TMPDIR:-/tmp}/agents-harness-<uid>/outbox/` にある。`TMPDIR` が無いと、隔離した Codex が sandbox の中から
送ったメッセージが、実運用のセッションと同じ `/tmp` の下の送り箱に入る。そこを片付けるときに、まだ配信されていない実運用のメッセージを
削除するおそれがある。

## tmux のサーバ

`TMUX_TMPDIR` を短いディレクトリにして、隔離した tmux のサーバをそこに作る。`harness sessions` も同じ `TMUX_TMPDIR` で、そのサーバのペインを読む。
ソケットのパスが長すぎると接続できないので、scratchpad の下でなく、`/tmp` の直下の短いディレクトリにする。`TMPDIR` のディレクトリとは別にする。

## XDG_RUNTIME_DIR

`XDG_RUNTIME_DIR` を、tmux のソケットと同じ短いディレクトリの下（`$SOCK/run`）にして渡す。`ISO` のディレクトリの下にはしない。ソケットのパスには
長さの上限がある。

Claude は、変数があると `$XDG_RUNTIME_DIR/cc-socks` に、無いと `$TMPDIR/cc-socks` に自分のソケットを作る。渡さないと、ソケットが `ISO` の下に
できる。`harness hook session-start` は、変数があるとそのディレクトリのソケットに接続して数え、無いと `HOME` の下の Claude の記録が指すソケットに
接続する。どちらでも、隔離した環境のセッションだけを数える（→
[docs/decisions/devtools.md / 実物のエージェントを測るときは HOME と CODEX_HOME と tmux のサーバを分ける](./decisions/devtools.md#実物のエージェントを測るときは-home-と-codex_home-と-tmux-のサーバを分ける)・
[docs/decisions/hooks.md / XDG_RUNTIME_DIR が無いときのセッションの数は、Claude の記録のソケットに接続して数える](./decisions/hooks.md#xdg_runtime_dir-が無いときのセッションの数はclaude-の記録のソケットに接続して数える)）。

# 準備

両方の方式で、最初に実行する。認証のファイルは読まない。

実行する前に、次の決まりを読む。

- 準備のブロックと方式のブロックは、1 回の Bash の呼び出しで続けて実行する。
- 2 つのブロックは `&&` ではつながず、行を並べる。送り箱がまだ無いと、送り箱の一覧を取る行の終了コードが 0 でなくなり、
  `&&` の後のコマンドが実行されない。
- どちらのブロックも、実行し直さない。実行し直すと、tmux のソケットと代わりの API が別のものになり、測定の前のハッシュは測定の後の値になる。

次に、`ISO` にするディレクトリを決める。`HOME` と `CODEX_HOME` を置くので、リポジトリの外に置く（skill `tmp-workspace` の例外）。
測定の後に削除する。claude は scratchpad の下の `CLAUDE.md` を読み込まないので（→
[docs/decisions/architecture.md / temp の下の置き場は、持ち主とディレクトリの形を確認してから使う](./decisions/architecture.md#temp-の下の置き場は持ち主とディレクトリの形を確認してから使う)）、
`CLAUDE.md` を読むかどうかを測るときは、`mktemp -d /tmp/<名前>.XXXXXX` で作ったディレクトリを `ISO` にする。

```bash
ISO=/path/to/scratchpad/isolated               # HOME と CODEX_HOME を置くディレクトリ（絶対パス）
SOCK=$(mktemp -d /tmp/isolated-tmux.XXXXXX)    # tmux のソケットのディレクトリ
ISO_SOCK="$SOCK/tmux-$(id -u)/default"         # TMUX_TMPDIR=$SOCK のサーバのソケット。-S で指定する
mkdir -p "$ISO/home" "$ISO/codex" "$ISO/tmp" "$ISO/work" "$SOCK/tmux-$(id -u)" "$SOCK/run"   # run は XDG_RUNTIME_DIR
chmod 700 "$ISO" "$SOCK/tmux-$(id -u)" "$SOCK/run"
git -C "$ISO/work" init -q                     # Codex は git の clone でだけ、信頼の確認を出す

# 測定の前の、ユーザの設定のハッシュと、実運用の送り箱の一覧。片付けで比較する
BEFORE=$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)
OUTBOX_BEFORE=$(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)
```

シェルの変数と関数は、エージェントの Bash の呼び出しをまたいで残らない。そのため、方式のブロックの最後で、値と `iso` を `<ISO>/env.sh` に書き出し、
後の呼び出しは、始めに `. <ISO の絶対パス>/env.sh` を実行する。`ISO` の変数も残っていないので、パスをそのまま書く。

測る対象がこの clone のビルドのときは、以下の `harness` の代わりに `target/debug/harness` を絶対パスで指定する。clone の外では、
`PATH` の `harness` は固定したバージョンの実行ファイルになる。

# 認証情報を渡さない方式

この方式は Claude だけで使う。Codex は測っていない。CLI・フック・guard・ハーネスは本物で、モデルの応答だけが代わりのものになる。
`ANTHROPIC_BASE_URL` は、`127.0.0.1` の代わりの API 以外に向けない。認証の token の代わりに渡すのは、代わりの API 向けの意味の無い値で、
ユーザの token ではない。

次の代わりの API は、どのリクエストにも固定の 1 文を返す。ツールの呼び出し（PreToolUse のフック）を測るときは、応答に `tool_use` を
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

# 初回の確認（テーマ・フォルダの信頼）は、隔離した HOME の ~/.claude.json に先に書いて、表示させない
jq -n --arg work "$ISO/work" '{hasCompletedOnboarding: true, theme: "dark", projects: {($work): {hasTrustDialogAccepted: true}}}' \
  > "$ISO/home/.claude.json"

iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" XDG_RUNTIME_DIR="$SOCK/run" ANTHROPIC_BASE_URL="http://127.0.0.1:$(cat "$ISO/port")" ANTHROPIC_AUTH_TOKEN=stand-in \
  CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=1 "$@"; }

{ typeset -p ISO SOCK ISO_SOCK BEFORE OUTBOX_BEFORE API_PID; typeset -f iso; } > "$ISO/env.sh"
```

代わりの API が起動していないときは、`$ISO/port` ができない。`$ISO/api.log` を読んで直し、準備からやり直す。
やり直す前に、[片付ける](#片付ける) の手順で、作ったディレクトリを削除する。

# token を渡す方式

この方式の認証のステップ（`~/.claude/.credentials.json` から access token を読んで渡す）は、Claude Code の auto mode の確認が止める。
止められたら、コマンドを言い換えたり分けたりせず、許可の規則や設定も追加せずに、Organizer（いないときはユーザ）に知らせる。

認証は、更新できない形で渡す。コピーの token が更新されると、元の token が使えなくなる可能性がある。

- Claude には access token だけを環境変数 `CLAUDE_CODE_OAUTH_TOKEN` で渡す。refresh token を渡さないので更新できず、隔離した `HOME` に
  認証のファイルは作られない。access token の有効期間は数時間で、切れると応答しなくなる。
- Codex には `auth.json` のコピーを作り、`refresh_token` を無効な値に替える。更新を試みても失敗し、元の token には影響しない。
  symlink は使わない。

準備のブロックを実行する前に、access token の残りの時間（分）を確認する。測定の長さより短いときは、ユーザのセッションが更新した後にやり直す。

```bash
jq '((.claudeAiOauth.expiresAt / 1000 - now) / 60) | floor' ~/.claude/.credentials.json
```

次のブロックは、準備のブロックと同じ呼び出しで実行する。tmux のサーバもここで起動する。token はこのサーバの環境に残るので、
後の呼び出しには要らない。token はファイルに書き出さない（書き出す `iso` の定義には、変数の名前だけが残る）。

```bash
ISO_TOKEN=$(jq -r .claudeAiOauth.accessToken ~/.claude/.credentials.json)
( umask 077; jq '.tokens.refresh_token = "unused"' ~/.codex/auth.json > "$ISO/codex/auth.json" )
AUTH_BEFORE=$(sha256sum ~/.codex/auth.json)

iso() { env -i PATH="$PATH" TERM=xterm-256color HOME="$ISO/home" CODEX_HOME="$ISO/codex" TMPDIR="$ISO/tmp" \
  TMUX_TMPDIR="$SOCK" XDG_RUNTIME_DIR="$SOCK/run" CLAUDE_CODE_OAUTH_TOKEN="$ISO_TOKEN" "$@"; }

iso tmux -S "$ISO_SOCK" new-session -d -s m -x 180 -y 50 -c "$ISO/work" sh

{ typeset -p ISO SOCK ISO_SOCK BEFORE OUTBOX_BEFORE AUTH_BEFORE; typeset -f iso; } > "$ISO/env.sh"
```

# 起動して画面を確認する

ペインではシェルを起動し、シェルに起動のコマンドを入力する。エージェントをペインのコマンドにすると、ペインの最初のプロセスがセッション自身になり、
自分のペインで再起動できない（停止するとペインが閉じる）。モデルは、起動の引数で一番安いものを指定する。

## tmux のサーバを起動する

認証情報を渡さない方式だけで実行する。token を渡す方式では、起動済みである。

```bash
iso tmux -S "$ISO_SOCK" new-session -d -s m -x 180 -y 50 -c "$ISO/work" sh
```

## Claude を起動する

両方の方式で実行する。

```bash
iso tmux -S "$ISO_SOCK" send-keys -t m 'claude --model haiku' Enter
iso tmux -S "$ISO_SOCK" capture-pane -p -t m                  # 画面を読む
```

入力欄が出たら、入力を送る。

```bash
iso tmux -S "$ISO_SOCK" send-keys -t m 'hello' Enter
iso tmux -S "$ISO_SOCK" capture-pane -p -t m
```

認証情報を渡さない方式では、起動の表示に `API Usage Billing` が出る。初回の確認は出ない。入力を 1 つ送ると `stand-in reply` が返る。
auto mode の案内は、どちらの方式でも出ることがある。入力欄はそのまま使える。

token を渡す方式では、隔離した Claude が最初に確認を出す。テーマと注意書き（`Enter`）、フォルダの信頼
（`Down` の後に `Enter` で「Yes, I trust this folder」）の順である。確認への回答も `send-keys` で送る。回答の記録は、隔離した `HOME` に残る。

## Codex を起動する

token を渡す方式だけで実行する。

```bash
iso tmux -S "$ISO_SOCK" new-window -t m -n codex -c "$ISO/work" sh
iso tmux -S "$ISO_SOCK" send-keys -t m:codex 'codex -m gpt-6-luna' Enter
iso tmux -S "$ISO_SOCK" capture-pane -p -t m:codex
```

Codex は git の clone で信頼の確認を出す（`Enter`）。回答の記録は、隔離した `CODEX_HOME` に残る。

## セッションの一覧を読む

両方の方式で実行する。`watch --once` は cwd の clone を読むので、`$ISO/work` で実行する。

```bash
iso harness sessions
( cd "$ISO/work" && iso harness watch --once --json )
```

# 片付ける

次の順に実行する。どのブロックも、`ISO` と `iso` が要るので、始めに `. <ISO の絶対パス>/env.sh` を実行する（デーモンを終了するブロックは除く）。

## ユーザの設定が変わっていないことを確認する

両方の方式で実行する。

```bash
[ "$BEFORE" = "$(sha256sum ~/.claude/settings.json ~/.codex/config.toml)" ] && echo 同じ || echo 違う
[ -z "${AUTH_BEFORE:-}" ] || { [ "$AUTH_BEFORE" = "$(sha256sum ~/.codex/auth.json)" ] && echo 認証も同じ || echo 認証が違う; }
diff <(echo "$OUTBOX_BEFORE") <(ls /tmp/agents-harness-$(id -u)/outbox 2>&1)
ls "$ISO/tmp/agents-harness-$(id -u)/outbox"
grep -c "$ISO" ~/.claude.json ~/.codex/config.toml ~/.claude/history.jsonl ~/.codex/history.jsonl
grep -rl "$ISO" ~/.codex/sessions | head -1
ls "$SOCK/run/cc-socks"
ls "$SOCK/run/cc-socks" | while read -r s; do [ ! -e "${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/cc-socks/$s" ] || echo "ユーザのディレクトリにある: $s"; done
```

期待する出力は次のとおり。2 行目は、token を渡す方式だけで出る。

- `同じ` と `認証も同じ`。
- `diff` は何も出ないか、増えた行に隔離した会話の識別子が無い（ユーザのほかのセッションのメッセージは増えうる）。
- `ls` は、隔離した Codex のメッセージを出す。Codex を起動していないときは、ディレクトリが無いというエラーになる。
- `grep -c` は全部 0。
- `grep -rl` は何も出ない。
- `ls "$SOCK/run/cc-socks"` は、動いている隔離した Claude の数だけ `<pid>.sock` を出す。最後の行は何も出ない。Claude を起動していないときは、
  この 2 行はディレクトリが無いというエラーになる。Claude が動いているのに `ls` に
  ソケットが無いときは、ソケットが別のディレクトリに作られている。ユーザのディレクトリのファイルは、ユーザのセッションの開始と終了で
  増減するので、一覧を前後で比較しない。

これと違うときは、ユーザの設定に書き込みがあった可能性がある。ユーザのファイルは自分で直さず、違いをユーザに報告する。
`ISO` のディレクトリは削除せずに残し、下の tmux のサーバとプロセスの終了だけを行う。ユーザのほかのセッションも
`settings.json` と `auth.json` を書き換えうるので、報告には、何が違ったかをそのまま書く。

`~/.claude.json` のハッシュは比較しない。動いているほかのセッションが書き続けるので、測定と関係なく変わる。測定のディレクトリの行が
増えていないことは、上の `grep` で確認する。

## tmux のサーバを終了する

両方の方式で実行する。

`kill-server` と `kill-session` は、`-S` か `-L` でソケットを指定した形でだけ実行する。指定の無い形は、ペインの中では `$TMUX` のソケットに接続する。
`TMUX_TMPDIR` を前に付けても `$TMUX` が優先されるので、ユーザの tmux のサーバが終了し、動いている全部のセッションが終わる。
guard は、`iso` を付けた形も含めて、指定の無い形を止める。接続先がコマンドの文字から分からないためである（→
[止めるフックと止めないフック / guard が止めないコマンドの形](../src/agents_harness/docs/hooks.md#guard-が止めないコマンドの形)。
決定の記録は [guard — 決定の記録 / guard は tmux のサーバとセッションを終わらせる形を、届く先が文字から言えるときだけ通す](./decisions/guard.md#guard-は-tmux-のサーバとセッションを終わらせる形を届く先が文字から言えるときだけ通す)）。
隔離した環境を複数作ったときは、環境ごとのソケットのパスで 1 つずつ終了する。`/tmp/isolated-tmux.*` のような glob で一括して終了しない
（ほかのセッションの環境も含むため）。

先に、接続先を確認する。

```bash
iso tmux -S "$ISO_SOCK" list-sessions
```

隔離した環境のセッション（`m`）だけが出れば、終了する。ほかのセッションが出るときは終了せず、ソケットの指定を確認する。

```bash
iso tmux -S "$ISO_SOCK" kill-server
```

## 代わりの API を終了する

認証情報を渡さない方式だけで実行する。

```bash
kill "$API_PID"
```

## Codex のデーモンを終了する

token を渡す方式だけで実行する。Codex は `CODEX_HOME` ごとに常駐のデーモン（`codex app-server --managed-daemon`）を起動し、tmux のサーバを
終了してもデーモンは残る。デーモンは `CODEX_HOME` の下に置いた自分のコピーの実行ファイルで動くので、ディレクトリを削除する前に終了する。

デーモンは、パスを `^` で始めたパターンの `pkill` で終了する。guard は `pkill` をほかのコマンドと同じ Bash の呼び出しに入れることを止めるので、
単独の呼び出しで実行する。値を書き出したファイルを同じ呼び出しで読み込めないので、`<ISO の絶対パス>` はそのまま書く。

```bash
pkill -f "^<ISO の絶対パス>/codex/packages/"
```

デーモンが終了したことを `pgrep -f` で確認する。何も出なければ終了している。終了を確認するまで、ディレクトリを削除しない。

```bash
pgrep -f "^<ISO の絶対パス>/codex/packages/"
```

## ディレクトリを削除する

両方の方式で、最後に実行する。`ISO` を読み込めないときは削除しないように、`&&` でつなぐ。

```bash
. <ISO の絶対パス>/env.sh && rm -rf "$ISO" "$SOCK"
```

# 隔離で変わるふるまい

次のふるまいは、隔離した環境で変わる。測定の結果を、ユーザの環境の結果として読まない。

- ユーザの `settings.json` の値（モデル・フック・プラグイン・MCP・許可の規則）は適用されない。測る clone の `.claude/settings.json` は、
  cwd で決まるので適用される。
- token を渡す方式では、初回の確認（テーマ・信頼）が出る。Claude の auto mode の案内は、どちらの方式でも出ることがある。
- Claude の認証のファイルが無いので、`harness watch` の Claude のクォータは `cannot read credentials` になる。token を渡す方式では、
  Codex のクォータは隔離した `auth.json` で読める。
- 認証情報を渡さない方式では、隔離した Claude の ListAgents には隔離したセッションだけが出る。token を渡す方式の一覧は測っていない。
  ユーザのアカウントのクラウドと Remote Control のセッションが出ても、`SendMessage` を送らない。
- 隔離したセッションは、ユーザの環境の ListAgents に出ない。`harness message` の宛先にも出ない（宛先は `harness sessions` と同じ一覧から解決する）。
- ユーザの環境で `harness sessions` を実行しても、隔離したセッションの行は出ない（`HOME` が違う行を除くため）。`/proc` の無い macOS では
  `HOME` を読めないので出る（→
  [docs/decisions/events.md / セッションの一覧は、プロセスの HOME が違う走査の行を除き、分からないものは載せる](./decisions/events.md#セッションの一覧はプロセスの-home-が違う走査の行を除き分からないものは載せる)）。

# ホストの画面のサンプルを取り直す

ハーネスは、Claude Code と Codex が仕様として約束していない画面の文面とキーの順を読んで動く機能を持つ。フォルダの信頼の確認の見出し、
入力欄の判定、`/model` と `/effort` の画面と操作するキー、通知の行を入力した後の確認である。ホストが更新されて画面が変わると、その機能は
何もしなくなる。画面を読むコードの単体テストは、実物の画面のサンプルを読む。決めた理由と、作らないと決めた点検は
[docs/decisions/devtools.md / ホストの画面を読む所は、実物の画面の標本を使う単体テストで守り、ホストを起動して画面を読む点検は作らない](./decisions/devtools.md#ホストの画面を読む所は実物の画面の標本を使う単体テストで守りホストを起動して画面を読む点検は作らない)
にある。

## 取り直す対象を選ぶ

ホストが新しくなったときに、`claude --version` と `codex --version` を、サンプルのディレクトリ名と比較する。新しいホストと違うバージョンの
サンプルが、取り直す候補になる。

```bash
find crates/agents-harness/tests/host_screens -name '*.txt' | sort
```

サンプルを使うテストは、サンプルのパスで検索する。どのテストも読まないサンプルは、単体テストが失敗にする。

```bash
grep -rn 'screen("claude", "2.1.332", "model-picker")' crates/agents-harness/src
```

## 画面を取る

次の決まりを読んでから取る。

- [認証情報を渡さない方式](#認証情報を渡さない方式) か [token を渡す方式](#token-を渡す方式) の隔離した環境で、ホストを起動する。
- モデルを呼ばない操作だけで取る。
- 入力欄に入力する文は `Enter` を送らず、次の文を入力する前に画面を読み、入力欄が空になったことを確認する。入力欄に残った文に次の文が続くと、
  `Enter` でモデルが呼ばれる。
- 幅は 100 桁にする。狭いペインの画面を取るときは幅を変え、ファイル名と `note:` に幅を書く。

```bash
iso tmux -S "$ISO_SOCK" resize-window -t m -x 100
```

`tmux capture-pane` のフラグは、画面を読むコードに合わせる。

- 信頼の確認と起動の表示 — `-p`
- 入力欄の判定 — `-e -p`
- `/model` と `/effort` — `-p -J`

```bash
iso tmux -S "$ISO_SOCK" capture-pane -p -t m
```

## サンプルを書く

保存先は `crates/agents-harness/tests/host_screens/<claude|codex>/<ホストのバージョン>/<名前>.txt`。ディレクトリ名は、取ったホストの
バージョンである。ファイルの先頭に次の行を書き、`--- screen ---` の行の次から、画面をそのまま置く。

- `host:` — `Claude Code 2.1.332`・`codex-cli 0.171.0` の形。ディレクトリ名と違うと、単体テストが失敗する。
- `date:` — 取った日。
- `taken:` — 取ったコマンドと条件。
- `abridged:` — 削った箇所と直した箇所。無ければ書かない。
- `note:` — 画面の状態。

テーブルテストのために手動で作った画面はサンプルではないので、使うテストの中に置く。

サンプルには、ユーザの名前・実在するパス・会話の内容・セッションの識別子を残さない。作業用のディレクトリは `/tmp/isolated/work` に置き換え、
画面の上の起動の表示と前の発言は削って `abridged:` に書く。行末の空白は除く。名前とパスは、単体テスト（`host_screens` のテスト）が確認する。

## テストを実行する

サンプルを使うテスト（上の検索で見つけた場所）と、次のチェックを実行する。

```bash
src/agents_harness/bin/bootstrap check --harness
```

読み取りが失敗したときは、直す前に、画面の何（文面かキーの順）が変わったかを書き留める。古いサンプルを使うテストを残し、新しいサンプルを
使うテストと対にすると、変わった箇所が分かる。

## 画面を読まずにキーを送る箇所を確認する

画面を読まずにキーだけを送る箇所（`crates/agents-harness/src/stop/end.rs` が送るキー、`/clear` の後の新しい会話の id の待ち）には、サンプルが無い。
ホストを新しくした後は、隔離した環境のペインで、`crates/agents-harness/src/stop/end.rs` の順にキーを送り、エージェントが終了することを確認する。
