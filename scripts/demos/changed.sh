#!/bin/sh
# Makes docs/evidence/2026-12-16-demos/changed.gif: the same two screens from
# the kept pictures, oldest first, then as they are now. The last pictures of
# each screen come from the recordings in target/demos, so run
# scripts/record-demos.sh hero dashboard first.
set -eu
cd "$(dirname "$0")/../.."
out=docs/evidence/2026-12-16-demos/changed.gif
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
swiftc -O scripts/demos/changed.swift -o "$work/caption"
kept=docs/evidence
ffmpeg -y -loglevel error -ss 9 -i target/demos/hero.mkv -frames:v 1 "$work/chat.png"
ffmpeg -y -loglevel error -i target/demos/hero.mkv -frames:v 1 "$work/dashboard.png"

count=0
# still <picture> <when> <what> [boxes to paint over]
still() {
  count=$((count + 1))
  picture=$1 when=$2 what=$3
  shift 3
  "$work/caption" "$picture" "$work/still-$count.png" "$when" "$what" "$@"
  printf "file '%s'\nduration 2.4\n" "$work/still-$count.png" >> "$work/list.txt"
}
paths="236,14,258,20 560,14,394,20 968,14,312,20 970,46,222,22"
still $kept/2026-12-15-baseline/chat-dark.png "15 December" "A chat beside a terminal. The box you type in is one line." $paths
still $kept/2026-12-15-polish/chat-dark.png "15 December" "A larger box, colour in code, and your words on the right." 236,14,258,20 968,14,312,20 970,46,222,22
still $kept/2026-12-15-main-app/chat-dark.png "15 December" "Quieter title bars, letters with even spacing, a dashboard."
still "$work/chat.png" "16 December" "A tab for each project, and a panel for the open one."
still $kept/2026-12-15-workbench/dashboard-dark.png "15 December" "The dashboard: one long page, with commands to copy."
still "$work/dashboard.png" "16 December" "The dashboard: filters, boxes to tick, the briefing beside it."
echo "file '$work/still-$count.png'" >> "$work/list.txt"
ffmpeg -y -loglevel error -f concat -safe 0 -i "$work/list.txt" -vf \
  "fps=10,split[a][b];[a]palettegen=max_colors=200:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" \
  -fps_mode vfr -final_delay 350 "$out"
ls -l "$out"
