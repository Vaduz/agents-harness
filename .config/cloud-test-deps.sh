#!/usr/bin/env bash
# Installs the dependencies of the TypeScript tests (tests/node_modules), which a new cloud container lacks
# (docs/development.md#クラウドのセッションで入れるテストの依存). Run by [[phase.session_start]] of
# .config/agent-harness.toml in the root of the clone. The command is the one of [node] install, read from that file so
# that it is written once. It does nothing outside a cloud session, or when the dependencies are already there.
set -uo pipefail

[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || exit 0

# There while an install has not finished: one that failed or was cut off may leave part of tests/node_modules.
unfinished=$(git rev-parse --git-path cloud-test-deps.unfinished) || exit 1

if [ -d tests/node_modules ] && [ ! -e "$unfinished" ]; then
  echo "cloud-test-deps: tests/node_modules はすでにあるので、何もしない"
  exit 0
fi

# A failure is said on standard error: the warning of the phase shows the end of the output, standard error last.
install=$(sed -n '/^\[node\]/,/^\[/s/^install *= *"\(.*\)" *$/\1/p' .config/agent-harness.toml)
if [ -z "$install" ]; then
  echo "cloud-test-deps: .config/agent-harness.toml から [node] install を読めないので、テストの依存を入れていない" >&2
  exit 1
fi

# The limit, with the 10 seconds the command gets before it is killed, stays under timeout_seconds of the row.
limit=${CLOUD_TEST_DEPS_LIMIT:-90}

echo "cloud-test-deps: テストの依存を入れる: $install"
: >"$unfinished"
timeout -k 10 "$limit" bash -c 'set -euo pipefail; eval "$1"' cloud-test-deps "$install" </dev/null
code=$?
if [ "$code" -ne 0 ] || [ ! -d tests/node_modules ]; then
  echo "cloud-test-deps: テストの依存を入れられなかった（終了コード ${code}。124 と 137 は ${limit} 秒での打ち切り）。TypeScript のテストは実行されない。手動で実行する: $install" >&2
  exit 1
fi
rm -f "$unfinished"
echo "cloud-test-deps: テストの依存を入れた"
