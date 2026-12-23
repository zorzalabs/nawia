#!/bin/bash
# Tests install.sh the way a person uses it: in an empty home folder, with
# nothing of Rust in reach. Then it runs a program with what was installed.
#
#   .github/install/test.sh          the script and the release that are public
#   .github/install/test.sh FOLDER   the archives in this folder, before a release

set -euo pipefail
cd "$(dirname "$0")/../.."

work=$(mktemp -d)
server=
trap '[ -z "$server" ] || kill "$server" 2>/dev/null; rm -rf "$work"' EXIT
home=$work/home
nawia=$home/.local/bin/nawia
mkdir "$home"

page=https://zorzalabs.github.io/nawia
clean=(env -i "HOME=$home" "SHELL=${SHELL:-/bin/bash}" PATH=/usr/bin:/bin:/usr/sbin:/sbin)
if [ $# -gt 0 ]; then
  cp -R "$1" "$work/site"
  cp install/install.sh "$work/site/"
  port=${PORT:-8765}
  python3 -m http.server "$port" --bind 127.0.0.1 --directory "$work/site" 2>"$work/log" &
  server=$!
  disown
  page=http://127.0.0.1:$port
  clean+=("NAWIA_DOWNLOAD=$page")
  for _ in $(seq 50); do curl -fs -o /dev/null "$page/SHA256SUMS" && break; sleep 0.1; done
fi

install() {
  "${clean[@]}" sh -c "curl -fsSL $page/install.sh | sh"
}

echo "== Install"
install
"${clean[@]}" "$nawia" --version

echo "== Run a program, both ways"
"${clean[@]}" "$nawia" run examples/bank.nwa | diff examples/bank.out -
"${clean[@]}" "$nawia" run --wasm examples/bank.nwa | diff examples/bank.out -

echo "== Install again, over the first one"
install >"$work/again"
grep -q "^Installed nawia" "$work/again"
[ "$(ls -A "$home/.local/bin")" = nawia ]

if [ $# -gt 0 ]; then
  echo "== A damaged download changes nothing"
  before=$(cksum <"$nawia")
  for archive in "$work"/site/*.tar.gz; do echo damaged >>"$archive"; done
  if install 2>"$work/errors"; then echo "It installed a damaged file"; exit 1; fi
  cat "$work/errors"
  grep -q "the download is damaged" "$work/errors"
  [ "$(cksum <"$nawia")" = "$before" ]

  echo "== A missing download says where to look"
  rm "$work"/site/*.tar.gz
  if install 2>"$work/errors"; then echo "It installed nothing, and said nothing"; exit 1; fi
  cat "$work/errors"
  grep -q "could not download" "$work/errors"
fi
echo "All good"
