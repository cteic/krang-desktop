#!/bin/sh
# Measures a release build on a Mac and takes its pictures, so a change can
# be compared with the build before it. Every window opens with
# KRANG_QUIET=1, a throwaway state folder and a demo home folder, so the run
# neither takes the keyboard nor shows your files.
#
#   scripts/measure-macos.sh <out-dir> [binary]
#
# Writes <out-dir>/results.md and one PNG per picture. The binary defaults
# to target/release/krang-desktop; build it first.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
out=${1:?usage: scripts/measure-macos.sh <out-dir> [binary]}
bin=${2:-"$here/target/release/krang-desktop"}
[ -x "$bin" ] || { echo "no binary at $bin: run cargo build --release" >&2; exit 1; }

mkdir -p "$out"
out=$(cd "$out" && pwd)
# The real path, so the app can show folders under the demo home with "~".
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/home/src/demo-api/src" "$work/home/notes"
printf '# Demo API\n\nA small service used for pictures.\n' > "$work/home/src/demo-api/README.md"
printf 'fn main() {\n    println!("hello");\n}\n' > "$work/home/src/demo-api/src/main.rs"
printf '# Plan\n\n- [ ] Ship the import fix\n' > "$work/home/notes/plan.md"
for repo in demo-api tide-times ledger-app design-kit; do
  mkdir -p "$work/home/src/$repo/.git"
done

export KRANG_QUIET=1
export KRANG_WINDOW_SIZE=1280x800
export KRANG_CLAUDE_BIN="$here/scripts/fake-agent"
export KRANG_CODEX_BIN="$here/scripts/fake-agent"
real_home=$HOME
export HOME="$work/home"
export SHELL=/bin/zsh
# A fixed prompt keeps the account and machine names out of the pictures.
echo "PROMPT='demo %1~ %# '" > "$HOME/.zshrc"

cat > "$work/trio.toml" <<TOML
title = "demo-api"

[[panes]]
id = "root"
split = "vertical"
children = ["files", "right"]
sizes = [1, 3]

[[panes]]
id = "right"
split = "vertical"
children = ["chat", "shell"]
sizes = [3, 2]

[[panes]]
id = "files"
type = "files"
directory = "$HOME/src/demo-api"

[[panes]]
id = "chat"
type = "chat"
agent = "claude"
directory = "$HOME/src/demo-api"
is_focused = true

[[panes]]
id = "shell"
directory = "$HOME/src/demo-api"
TOML

value() { grep -m1 "^$1 " "$2" | cut -d' ' -f2-; }
median() { sort -n | awk '{ v[NR] = $1 } END { print v[int((NR + 1) / 2)] }'; }
picture() { sips -s format png "$1" --out "$2" >/dev/null && rm -f "$1"; }

results="$out/results.md"
{
  echo "# Measurements"
  echo
  echo "- Taken: $(date -u '+%Y-%m-%d %H:%M UTC')"
  echo "- Commit: $(git -C "$here" rev-parse --short HEAD) ($(git -C "$here" rev-parse --abbrev-ref HEAD))"
  echo "- Machine: $(sysctl -n machdep.cpu.brand_string), $(sysctl -n hw.memsize | awk '{ print $1 / 1073741824 }') GB, macOS $(sw_vers -productVersion)"
  echo "- Binary: $(stat -f %z "$bin" | awk '{ printf "%.1f MB", $1 / 1048576 }')"
  echo
  echo "| Measure | Value | How |"
  echo "| --- | --- | --- |"
} > "$results"
row() { echo "| $1 | $2 | $3 |" >> "$results"; }

# Start to first frame: one run to warm the file cache, then five.
runs=""
for n in 0 1 2 3 4 5; do
  KRANG_STATE_DIR="$work/state-ff" KRANG_SELFTEST=first-frame "$bin" --fresh > "$work/ff.txt" 2>/dev/null
  ms=$(value first_frame_ms "$work/ff.txt")
  [ "$n" -gt 0 ] && runs="$runs $ms"
done
row "Warm start to first frame, median of 5" "$(echo $runs | tr ' ' '\n' | median) ms" "\`KRANG_SELFTEST=first-frame\`; runs:$runs"

# Idle memory and CPU: one window held open, read after it settles.
idle() {
  name=$1
  shift
  KRANG_STATE_DIR="$work/state-$name" KRANG_SELFTEST=hold KRANG_SELFTEST_SECONDS=26 "$bin" "$@" >/dev/null 2>&1 &
  pid=$!
  sleep 12
  cpu_a=$(ps -o cputime= -p "$pid" | tr -d ' ')
  sleep 10
  cpu_b=$(ps -o cputime= -p "$pid" | tr -d ' ')
  rss=$(ps -o rss= -p "$pid" | awk '{ printf "%.0f", $1 / 1024 }')
  wait "$pid" || true
  echo "$rss MB|CPU time $cpu_a at 12 s, $cpu_b at 22 s"
}
got=$(idle one --fresh)
row "Idle memory, a new window" "${got%%|*}" "\`ps\` RSS at 22 s; ${got#*|}"
got=$(idle trio --layout "$work/trio.toml")
row "Idle memory, files, chat and terminal" "${got%%|*}" "\`ps\` RSS at 22 s; ${got#*|}"

# What comes back after a restart: the tabs self-test prints the tab names
# it starts with, so a second run on the same state shows what was kept.
KRANG_STATE_DIR="$work/state-tabs" KRANG_SELFTEST=tabs KRANG_SELFTEST_SECONDS=1 "$bin" > "$work/tabs1.txt" 2>/dev/null || true
KRANG_STATE_DIR="$work/state-tabs" KRANG_SELFTEST=tabs KRANG_SELFTEST_SECONDS=1 "$bin" > "$work/tabs2.txt" 2>/dev/null || true
left=$(value tabs_at_end "$work/tabs1.txt" | sed "s/ | /, /g")
back=$(value tabs_at_start "$work/tabs2.txt" | sed "s/ | /, /g")
[ "$left" = "$back" ] && same="all came back" || same="DIFFERENT"
row "Tabs after a restart" "$same" "\`KRANG_SELFTEST=tabs\` twice on one state folder; left \`$left\`, restored \`$back\`"

# Going from project to project. A build from before projects existed does
# not know the scenario and would stay open, so the run is given 20 s.
projects="$work/home/src/demo-api,$work/home/src/tide-times,$work/home/src/ledger-app"
projects_run() {
  KRANG_STATE_DIR="$work/state-projects" KRANG_SELFTEST=projects KRANG_SELFTEST_SECONDS=1 \
    KRANG_SELFTEST_PROJECTS="$projects" "$@" "$bin" > "$work/projects.txt" 2>/dev/null &
  pid=$!
  (sleep 20; kill "$pid" 2>/dev/null) &
  wait "$pid" 2>/dev/null || true
}
projects_run env
if grep -q '^project_switch_to_frame_median_ms' "$work/projects.txt"; then
  row "Go to another project, request to frame (median / p99)" \
    "$(value project_switch_to_frame_median_ms "$work/projects.txt") / $(value project_switch_to_frame_p99_ms "$work/projects.txt") ms" \
    "\`KRANG_SELFTEST=projects\`, $(value project_switch_to_frame_count "$work/projects.txt") switches among 3 projects"
  left=$(value projects_at_end_tabs "$work/projects.txt")
  projects_run env
  back=$(value projects_at_start_tabs "$work/projects.txt")
  [ "$left" = "$back" ] && same="all came back" || same="DIFFERENT"
  row "Each tab's project after a restart" "$same" "left \`$left\`, restored \`$back\`"
  for theme in dark light; do
    projects_run env KRANG_THEME=$theme KRANG_SELFTEST_SHOT="$work/projects.bmp"
    picture "$work/projects.bmp" "$out/projects-$theme.png"
    projects_run env KRANG_THEME=$theme KRANG_SELFTEST_SHOW=switcher KRANG_SELFTEST_SHOT="$work/switcher.bmp"
    picture "$work/switcher.bmp" "$out/switcher-$theme.png"
  done
else
  row "Go to another project" "not in this build" "\`KRANG_SELFTEST=projects\` printed nothing"
fi

# One chat turn, then the same chat after a restart. The agent is the
# stand-in script, so these time the app's own work and the start of a
# shell script, not a provider. A build that does not know the scenario
# would stay open, so each run is given 30 s.
session_run() {
  KRANG_STATE_DIR="$1" KRANG_SELFTEST=session KRANG_SELFTEST_SECONDS=20 \
    "$bin" > "$work/session.txt" 2>/dev/null &
  pid=$!
  (sleep 30; kill "$pid" 2>/dev/null) &
  wait "$pid" 2>/dev/null || true
}
session_run "$work/state-session-0"
if grep -q '^session_send_to_done_ms' "$work/session.txt"; then
  how="\`KRANG_SELFTEST=session\` with \`scripts/fake-agent\`: the app's own overhead, not a provider"
  firsts="" dones=""
  for n in 1 2 3 4 5; do
    session_run "$work/state-session-$n"
    firsts="$firsts $(value session_send_to_first_event_ms "$work/session.txt")"
    dones="$dones $(value session_send_to_done_ms "$work/session.txt")"
  done
  started=$(value session_id "$work/session.txt")
  left=$(value session_items "$work/session.txt")
  row "New chat, Send to first agent event, median of 5" "$(echo $firsts | tr ' ' '\n' | median) ms" "$how; runs:$firsts"
  row "New chat, Send to end of turn, median of 5" "$(echo $dones | tr ' ' '\n' | median) ms" "$how; runs:$dones"
  firsts="" dones="" same="the same session"
  for n in 1 2 3 4 5; do
    session_run "$work/state-session-5"
    if [ "$n" = 1 ]; then
      back=$(value session_restored_items "$work/session.txt")
      kept=$(value session_resume_id_kept "$work/session.txt")
    fi
    [ "$(value session_id "$work/session.txt")" = "$started" ] || same="A DIFFERENT SESSION"
    firsts="$firsts $(value session_send_to_first_event_ms "$work/session.txt")"
    dones="$dones $(value session_send_to_done_ms "$work/session.txt")"
  done
  [ "$left" = "$back" ] && [ "$kept" = true ] && came="all came back" || came="DIFFERENT"
  row "Chat after a restart" "$came" "the second run on one state folder; left $left items, restored $back, session id kept: $kept"
  row "Resumed chat, Send to first agent event, median of 5" "$(echo $firsts | tr ' ' '\n' | median) ms" "$how; $same each time; runs:$firsts"
  row "Resumed chat, Send to end of turn, median of 5" "$(echo $dones | tr ' ' '\n' | median) ms" "$how; runs:$dones"
else
  row "Chat turn and resume" "not in this build" "\`KRANG_SELFTEST=session\` printed nothing"
fi

# Pictures, drawn by the app itself.
for theme in dark light; do
  KRANG_THEME=$theme KRANG_STATE_DIR="$work/state-shot-$theme" KRANG_SELFTEST=hold KRANG_SELFTEST_SECONDS=2 \
    KRANG_SELFTEST_SHOT="$work/new.bmp" "$bin" --fresh >/dev/null 2>&1 || true
  picture "$work/new.bmp" "$out/new-window-$theme.png"
  KRANG_THEME=$theme KRANG_STATE_DIR="$work/state-show-$theme" KRANG_SELFTEST=showcase KRANG_SELFTEST_SECONDS=2 \
    KRANG_SELFTEST_SHOT="$work/chat.bmp" "$bin" --layout "$work/trio.toml" >/dev/null 2>&1 || true
  picture "$work/chat.bmp" "$out/chat-$theme.png"
  KRANG_THEME=$theme KRANG_STATE_DIR="$work/state-pal-$theme" KRANG_SELFTEST=showcase KRANG_SELFTEST_SHOW=palette \
    KRANG_SELFTEST_SECONDS=2 KRANG_SELFTEST_SHOT="$work/palette.bmp" "$bin" --layout "$work/trio.toml" >/dev/null 2>&1 || true
  picture "$work/palette.bmp" "$out/palette-$theme.png"
done

export HOME=$real_home
echo >> "$results"
echo "Pictures, each in dark and light: $(ls "$out" | sed -n 's/-dark\.png$//p' | tr '\n' ' ')" >> "$results"
cat "$results"
