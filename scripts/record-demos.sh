#!/bin/sh
# Records the demo GIFs again, from made-up data and stand-in agents.
#
#   scripts/record-demos.sh               every GIF, into docs/images/demos
#   scripts/record-demos.sh review hero   only those
#   KRANG_DEMO_BIN=target/debug/krang-desktop scripts/record-demos.sh
#
# Each GIF has a script of cues in scripts/demos: src/app/tour/script.rs
# says what they mean. The app plays it, draws its own pictures and sends
# them to ffmpeg, so this needs a GUI session and ffmpeg, but no screen
# recording permission. The recordings stay in target/demos, at two pixels
# to a point, for a sheet of frames or another size.
set -eu
cd "$(dirname "$0")/.."

bin=${KRANG_DEMO_BIN:-target/release/krang-desktop}
[ -x "$bin" ] || { echo "no binary at $bin: run cargo build --release" >&2; exit 2; }
bin=$(cd "$(dirname "$bin")" && pwd)/$(basename "$bin")
command -v ffmpeg >/dev/null || { echo "ffmpeg is not installed" >&2; exit 2; }

gifs=docs/images/demos
kept=target/demos
fps=15
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$work"' EXIT
mkdir -p "$gifs" "$kept"
. scripts/made-up-data.sh
. scripts/demos/data.sh

failed=0
# demo <name> <theme> <state> [NAME=value ...]
# Plays scripts/demos/<name>.tour on a copy of a screen's made-up state. The
# app starts with these variables and no others: the person's own could name
# a real folder, account or machine.
demo() {
  name=$1 theme=$2 state=$3
  shift 3
  case " $wanted " in "  " | *" $name "*) ;; *) return 0 ;; esac
  clip="$kept/$name.mkv" pictures="$work/$name.rgba" own="$work/demo-$name"
  rm -rf "$own" && cp -R "$work/state-$state" "$own"
  mkfifo "$pictures"
  ffmpeg -y -loglevel error -f rawvideo -pixel_format rgba -video_size 2560x1600 \
    -framerate $fps -i "$pictures" -c:v libx264rgb -preset ultrafast -qp 0 "$clip" &
  recorder=$!
  # Open for writing here too, so ffmpeg ends if the app never opens it.
  exec 9> "$pictures"
  env -i PATH="$PATH" HOME="$HOME" USER=demo LOGNAME=demo LANG=en_GB.UTF-8 SHELL=/bin/zsh \
    TMPDIR="$work" TZ=UTC OLLAMA_HOST=127.0.0.1:9 \
    $(env | grep '^KRANG_[A-Z]*_BIN=') KRANG_PROJECT_ROOTS="$KRANG_PROJECT_ROOTS" \
    KRANG_QUIET=1 KRANG_WINDOW_SIZE=1280x800 KRANG_FAKE_SESSION=fake-1 \
    KRANG_STATE_DIR="$own" FAKE_KRANG_DIR="$own" ${theme:+KRANG_THEME="$theme"} \
    KRANG_SELFTEST=tour KRANG_TOUR="scripts/demos/$name.tour" KRANG_TOUR_FPS=$fps \
    KRANG_TOUR_OUT="$pictures" "$@" \
    perl -e 'alarm 420; exec @ARGV' "$bin" > "$work/$name.log" 2>&1 || true
  exec 9>&-
  wait $recorder || true
  if grep -q "^tour_failed\|no tour" "$work/$name.log" || ! grep -q "^tour_pictures" "$work/$name.log"; then
    echo "FAIL $name: $(cat "$work/$name.log")" >&2
    failed=1
    return 0
  fi
  python3 scripts/make-gif.py "$clip" "$gifs/$name.gif"
}
wanted="$*"

. scripts/demos/list.sh
exit $failed
