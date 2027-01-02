#!/usr/bin/env bash
# Installs the packages of the system that the tests of this repository need and a new cloud container lacks
# (docs/development.md#クラウドのセッションで入れる-os-のパッケージ). Run by [[phase.session_start]] of
# .config/agent-harness.toml. It does nothing outside a cloud session, or when the command is already there.
set -uo pipefail

[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || exit 0

if command -v ss >/dev/null 2>&1; then
  echo "cloud-packages: ss はすでにあるので、何もしない"
  exit 0
fi

# The two limits, with the 10 seconds each gets before it is killed, stay under timeout_seconds of the row (300 seconds).
limit=${CLOUD_PACKAGES_LIMIT:-120}
root=()
[ "$(id -u)" = "0" ] || root=(sudo -n)

apt() {
  timeout -k 10 "$limit" ${root[@]+"${root[@]}"} env DEBIAN_FRONTEND=noninteractive apt-get -q "$@" </dev/null
}

echo "cloud-packages: ss が無いので iproute2 を入れる"
# A new container has empty package lists. A failed update does not stop the install: the lists already there may do.
apt update || echo "cloud-packages: apt-get update が失敗した（終了コード $?。124 と 137 は ${limit} 秒での打ち切り）"
apt install -y --no-install-recommends -o DPkg::Lock::Timeout=60 iproute2
code=$?
hash -r
if [ "$code" -ne 0 ] || ! command -v ss >/dev/null 2>&1; then
  echo "cloud-packages: iproute2 を入れられなかった（apt-get install の終了コード ${code}。124 と 137 は ${limit} 秒での打ち切り）。ss を使うテストは実行されない"
  exit 1
fi
echo "cloud-packages: iproute2 を入れた"
