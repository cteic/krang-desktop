#!/bin/sh
# Times the scroll of the review screen on a made-up diff of 5,000 lines.
#
#   scripts/measure-review.sh [binary]
#
# It prints, over 300 steps of 120 points: how long the screen took to
# build its rows, and how long until a frame showed them. The second one
# includes waiting for the display, so it is at least one refresh.
set -eu
cd "$(dirname "$0")/.."
bin=${1:-target/release/krang-desktop}
[ -x "$bin" ] || { echo "no binary at $bin: run cargo build --release" >&2; exit 2; }
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$work"' EXIT
demo="$work/home/src/demo-api"
mkdir -p "$demo" "$work/state"
: > "$work/home/.zshrc"
in_demo() { git -C "$demo" -c user.name=Demo -c user.email=demo@example.com -c commit.gpgsign=false "$@"; }
in_demo init -q -b trunk
in_demo remote add origin git@github.com:cteic/demo-api.git
awk 'BEGIN { for (i = 0; i < 2500; i++) printf "    let kept_%d = rows.len() + %d; // why %d\n", i, i, i }' > "$demo/rows.rs"
in_demo add . && in_demo commit -q -m first
in_demo update-ref refs/remotes/origin/trunk HEAD
in_demo symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/trunk
in_demo checkout -q -b fix/long
sed 's/rows.len()/rows.count()/' "$demo/rows.rs" > "$work/rows.rs" && mv "$work/rows.rs" "$demo/rows.rs"
in_demo commit -q -am second
echo '{"version":1,"active":0,"tabs":[{"title":"Reviews","named":true,"tree":{"pane":{"type":"reviews"}}}]}' > "$work/state/workspace.json"
echo "{\"list\":[{\"path\":\"$demo\",\"favourite\":true,\"opened\":3}]}" > "$work/state/projects.json"
for agent in CLAUDE CODEX GEMINI ANTIGRAVITY QWEN OPENCODE LOCAL; do
  export "KRANG_${agent}_BIN=$PWD/scripts/fake-agent"
done
env HOME="$work/home" KRANG_QUIET=1 KRANG_WINDOW_SIZE=1280x800 KRANG_STATE_DIR="$work/state" \
  KRANG_WORK_BIN="$PWD/scripts/fake-krang" KRANG_GH_BIN="$PWD/scripts/fake-gh" \
  KRANG_CODERABBIT_BIN="$PWD/scripts/fake-coderabbit" \
  KRANG_SELFTEST=showcase KRANG_SELFTEST_SECONDS=30 KRANG_SELFTEST_PROMPTS=' ' \
  KRANG_SELFTEST_SHOW='read-branch]M' perl -e 'alarm 90; exec @ARGV' "$bin" | grep review_scroll
