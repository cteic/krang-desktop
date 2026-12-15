#!/bin/sh
# Visual regression check: draws a fixed set of screens with made-up data
# and compares each with the picture kept in tests/visual.
#
#   scripts/visual-check.sh [binary]            compare, exit 1 on a change
#   scripts/visual-check.sh --update [binary]   keep the new pictures
#
# The app draws its own window to a file, so this needs a GUI session but
# no screen recording permission. A failed scene leaves its new picture in
# target/visual for a person to look at.
set -eu
cd "$(dirname "$0")/.."

update=no
if [ "${1:-}" = "--update" ]; then update=yes; shift; fi
bin=${1:-target/release/krang-shell}
[ -x "$bin" ] || { echo "no binary at $bin: run cargo build --release" >&2; exit 2; }
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")

golden=tests/visual
# The share of pixels that may change, in percent. One changed word in a
# label is about 0.2%, and two runs of one build on one Mac differ by none.
limit=${KRANG_VISUAL_LIMIT:-0.05}
fresh=target/visual
# The real path, not one through a link: the app shows a folder under the
# home folder as ~/..., and only when the two paths are spelled alike.
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$work"' EXIT
rm -rf "$fresh"
mkdir -p "$golden" "$fresh"
for repo in demo-api tide-times ledger-app; do
  mkdir -p "$work/home/src/$repo/.git"
done
: > "$work/home/.zshrc"
# A real repository, so starting on an issue makes a real worktree.
git -C "$work/home/src/demo-api" init -q -b trunk
git -C "$work/home/src/demo-api" -c user.name=Demo -c user.email=demo@example.com \
  commit -q --allow-empty -m first

export HOME="$work/home" KRANG_QUIET=1 KRANG_WINDOW_SIZE=1280x800
export KRANG_PROJECT_ROOTS="$work/home/src" KRANG_FAKE_SESSION=fake-1
export KRANG_WORK_BIN="$PWD/scripts/fake-krang"
for agent in CLAUDE CODEX GEMINI ANTIGRAVITY QWEN OPENCODE LOCAL; do
  export "KRANG_${agent}_BIN=$PWD/scripts/fake-agent"
done

cat > "$work/chat.toml" <<TOML
title = "demo-api"
[[panes]]
id = "chat"
type = "chat"
agent = "claude"
directory = "$HOME/src/demo-api"
TOML
cat > "$work/work.toml" <<TOML
title = "demo-api"
[[panes]]
id = "work"
type = "work"
directory = "$HOME/src/demo-api"
TOML
# The dashboard opens from a saved workspace, not a layout file, because
# only then does the app read the saved projects. The dashboard's date, its turns of today and its projects are fixed, so
# its picture is the same on every day. The clock is 09:00 UTC on Monday
# 2 March 2026, and the scene runs in UTC.
dashboard_now=1772442000
for theme in dark light; do
  state="$work/state-dashboard-$theme"
  mkdir -p "$state"
  cat > "$state/ledger.jsonl" <<JSON
{"at":$((dashboard_now - 3600)),"agent":"claude","usage":{"cost_usd":0.21,"input_tokens":18400,"output_tokens":2100}}
{"at":$((dashboard_now - 1800)),"agent":"codex","usage":{"input_tokens":9200,"output_tokens":800}}
{"at":$((dashboard_now - 900)),"agent":"local","usage":{"cost_usd":0.0,"input_tokens":16900,"output_tokens":1800}}
{"at":$((dashboard_now - 600)),"agent":"qwen","usage":{"cost_usd":0.0,"input_tokens":11000,"output_tokens":1300}}
JSON
  cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Dashboard","named":true,"tree":{"pane":{"type":"dashboard"}}}]}
JSON
  cat > "$state/projects.json" <<JSON
{"list":[{"path":"$HOME/src/demo-api","favourite":true,"opened":$((dashboard_now - 7200))},
{"path":"$HOME/src/tide-times","favourite":false,"opened":$((dashboard_now - 86400))}]}
JSON
done

cat > "$work/usage.toml" <<TOML
title = "Usage"
[[panes]]
id = "usage"
type = "usage"
TOML
# A made-up ledger, read at a fixed time so its days never move.
usage="KRANG_USAGE_NOW=1797336000 TZ=UTC"
for state in usage usage-plans usage-end; do
  for theme in dark light; do
    scripts/fake-ledger "$work/state-$state-$theme"
  done
done

failed=0
# scene <name> <layout> <seconds> [NAME=value ...]
# A layout of "-" starts the app with no layout, on a new state folder. A
# NAME=value replaces what the scene sets, such as the scenario or the
# window size.
# With a workspace saved in the scene's state folder, "-" opens that.
scene() {
  name=$1 layout=$2 seconds=$3
  shift 3
  for theme in dark light; do
    shot="$fresh/$name-$theme.bmp"
    with=""
    [ "$layout" = "-" ] || with="--layout $work/$layout.toml"
    env KRANG_THEME=$theme KRANG_STATE_DIR="$work/state-$name-$theme" \
      KRANG_SELFTEST=showcase KRANG_SELFTEST_SECONDS="$seconds" KRANG_SELFTEST_SHOT="$shot" "$@" \
      perl -e 'alarm 60; exec @ARGV' "$bin" $with >/dev/null 2>&1 || true
    if [ ! -s "$shot" ]; then
      echo "FAIL $name-$theme: the app drew no picture"
      failed=1
    elif [ $update = yes ]; then
      sips -s format png "$shot" --out "$golden/$name-$theme.png" >/dev/null
      echo "kept $name-$theme"
    elif [ ! -f "$golden/$name-$theme.png" ]; then
      echo "FAIL $name-$theme: no kept picture, run with --update"
      failed=1
    else
      sips -s format bmp "$golden/$name-$theme.png" --out "$work/golden.bmp" >/dev/null
      if result=$(python3 scripts/compare-bmp.py "$work/golden.bmp" "$shot" "$limit"); then
        echo "ok   $name-$theme: $result"
        rm -f "$shot"
      else
        echo "FAIL $name-$theme: $result, see $shot"
        failed=1
      fi
    fi
  done
}

scene chat-empty chat 2 KRANG_SELFTEST_PROMPTS=' '
scene chat-turns chat 9
scene palette chat 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=palette
scene work-list work 2 KRANG_SELFTEST_PROMPTS=' '
scene work-issue work 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=work
scene work-start work 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=work-start

# The same screens in a window under 900 points wide, where the rail
# becomes a bar across the top.
narrow=KRANG_WINDOW_SIZE=820x600
scene chat-turns-narrow chat 9 $narrow
scene work-issue-narrow work 2 $narrow KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=work

# Three projects in the rail. The list of projects over them is not a
# scene: its text cursor blinks every half second and the picture is taken
# a whole second after it opens, so 22 pixels changed from run to run.
projects="KRANG_SELFTEST=projects KRANG_SELFTEST_PROJECTS=$HOME/src/demo-api,$HOME/src/tide-times,$HOME/src/ledger-app"
scene projects - 1 $projects
scene usage usage 2 KRANG_SELFTEST_PROMPTS=' ' $usage
scene usage-plans usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-plans $usage
scene usage-end usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-end $usage
scene dashboard - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_NOW=$dashboard_now TZ=UTC
exit $failed
