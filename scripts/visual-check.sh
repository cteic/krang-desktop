#!/bin/sh
# Visual regression check: draws a fixed set of screens with made-up data
# and compares each with the picture kept in tests/visual.
#
#   scripts/visual-check.sh [binary]            compare, exit 1 on a change
#   scripts/visual-check.sh --update [binary]   keep the new pictures
#   KRANG_VISUAL_ONLY=worklog scripts/visual-check.sh   draw one scene only
#
# The app draws its own window to a file, so this needs a GUI session but
# no screen recording permission. A failed scene leaves its new picture in
# target/visual for a person to look at.
set -eu
cd "$(dirname "$0")/.."

update=no
if [ "${1:-}" = "--update" ]; then update=yes; shift; fi
bin=${1:-target/release/krang-desktop}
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
metro=""
trap 'rm -rf "$work"; [ -z "$metro" ] || kill "$metro"' EXIT
rm -rf "$fresh"
mkdir -p "$golden" "$fresh"
. scripts/made-up-data.sh

# The calendar at the worklog's time, with its entries and its plan. One
# calendar is named in the settings and one was added in the app. The setup
# scene has neither.
cat > "$work/made-up-home.ics" <<ICS
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:pool@example.com
SUMMARY:Pool
DTSTART:20260303T173000Z
DTEND:20260303T183000Z
RRULE:FREQ=WEEKLY;BYDAY=TU,TH
END:VEVENT
BEGIN:VEVENT
UID:dentist@example.com
SUMMARY:Dentist
DTSTART:20260306T111500Z
DTEND:20260306T120000Z
END:VEVENT
BEGIN:VEVENT
UID:visit@example.com
SUMMARY:Visitors
DTSTART;VALUE=DATE:20260305
DTEND;VALUE=DATE:20260309
END:VEVENT
BEGIN:VEVENT
UID:bins@example.com
SUMMARY:Bins out
DTSTART;VALUE=DATE:20260305
END:VEVENT
BEGIN:VEVENT
UID:card@example.com
SUMMARY:Post the card
DTSTART;VALUE=DATE:20260305
END:VEVENT
END:VCALENDAR
ICS
for scene in calendar calendar-narrow calendar-list calendar-setup; do
for theme in dark light; do
  state="$work/state-$scene-$theme"
  cp -R "$work/state-worklog-$theme" "$state"
  cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Calendar","named":true,"tree":{"pane":{"type":"calendar"}}}]}
JSON
  if [ "$scene" = calendar-setup ]; then
    rm "$state/settings.toml"
  else
    cat > "$state/calendar-links.json" <<JSON
{"calendars":[{"name":"Home","url":"file://$work/made-up-home.ics"}]}
JSON
  fi
done
done

# The plan at the dashboard's time, so tonight's window is 23:00 to 07:00
# UTC. The queue holds an item that fits, one of another project on an
# agent that prints no allowance, one that became blocked, and one started
# two hours before the commits on fix/date-range. Every figure is made up.
for state in "$work/state-plan-dark" "$work/state-plan-light" \
  "$work/state-plan-end-dark" "$work/state-plan-end-light"; do
  mkdir -p "$state"
  cat > "$state/plan-queue.json" <<JSON
{"items":[
{"issue":"DEMO-12","agent":"claude"},
{"issue":"TIDE-3","agent":"codex","note":"after the import fix"},
{"issue":"DEMO-15","agent":"claude"},
{"issue":"DEMO-9","agent":"codex","started":{"at":1772359200,"path":"$blank","branch":"fix/date-range"}}
]}
JSON
  cat > "$state/quota-history.jsonl" <<JSON
{"at":$((dashboard_now - 1800)),"agent":"claude","meters":[{"window":"five_hour","utilization":0.25,"resets_at":$((dashboard_now + 3 * 3600)),"status":"allowed"}]}
JSON
  for turn in 1 2 3 4 5 6; do
    echo "{\"at\":$((dashboard_now - turn * 3600)),\"agent\":\"claude\",\"directory\":\"$HOME/src/demo-api\",\"usage\":{\"input_tokens\":$((turn * 4000 + 9000)),\"output_tokens\":$((turn * 300 + 900))}}"
  done > "$state/ledger.jsonl"
done

# A project with documents of every group, for the documents scenes. It is
# outside the project roots, as harbour-log is. The second scene changes
# the plan on disk, so each picture has its own copy of the project.
for scene in documents documents-changed; do
for theme in dark light; do
  state="$work/state-$scene-$theme"
  pier="$work/home/work/$scene-$theme/pier-lights"
  mkdir -p "$state" "$pier/docs/adr" "$pier/docs/evidence" "$pier/docs/private" "$pier/node_modules/lamp"
  git -C "$pier" init -q -b trunk
  cat > "$pier/PLAN.md" <<'MD'
# Pier lights

Switch the harbour lights by tide and daylight, not by the clock. The
[tide table decision](docs/adr/0001-tide-table.md) says where the heights
come from.

## Next

1. Read the height every ten minutes.
2. Light the steps when the water covers the third one.
3. Keep the last reading when the gauge is silent.

| Lamp | Comes on | Goes off |
| --- | --- | --- |
| Steps | 3.2 m, rising | 2.9 m, falling |
| Pier head | Sunset | Sunrise |

```sh
pier-lights check --lamp steps
```

> The pier head is never dark while a boat is due.
MD
  printf '# Roadmap\n' > "$pier/docs/ROADMAP.md"
  printf '# Use the printed tide table\n' > "$pier/docs/adr/0001-tide-table.md"
  printf '# One lamp, one relay\n' > "$pier/docs/adr/0002-one-relay.md"
  printf '# Handoff\n' > "$pier/HANDOFF.md"
  printf '# First week of readings\n' > "$pier/docs/evidence/first-week.md"
  printf '<h1>Readings</h1>\n' > "$pier/docs/evidence/readings.html"
  printf '# Pier lights\n' > "$pier/README.md"
  printf '# Wiring\n' > "$pier/docs/wiring.md"
  printf 'made up\n' > "$pier/docs/private/gate.md"
  printf '# Lamp\n' > "$pier/node_modules/lamp/README.md"
  cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"pier-lights","named":false,"focus":1,"project":"$pier",
"tree":{"split":{"axis":"vertical","ratio":0.36,
"a":{"pane":{"type":"chat","agent":"claude","directory":"$pier"}},
"b":{"pane":{"type":"editor","vault":"$pier","path":"$pier/PLAN.md","mode":"preview"}}}}}]}
JSON
  cat > "$state/projects.json" <<JSON
{"list":[{"path":"$pier","favourite":true,"opened":2},
{"path":"$HOME/src/tide-times","favourite":false,"opened":1}]}
JSON
done
done

# An app for the preview scenes, outside the project roots. Its port is an
# odd one, so the scenes never ask a Metro that really runs on this Mac.
swim="$work/home/work/swim-log"
mkdir -p "$swim"
cat > "$swim/package.json" <<'JSON'
{"scripts":{"start":"expo start --port 48081"},
"dependencies":{"expo":"58.0.0","react-native":"0.89.0","react-native-web":"0.21.0"}}
JSON
for scene in preview-ios preview-android preview-none preview-ask; do
  case $scene in preview-ios) ratio=0.36 ;; *) ratio=0.3 ;; esac
  for theme in dark light; do
    mkdir -p "$work/state-$scene-$theme"
    cat > "$work/state-$scene-$theme/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"swim-log","named":true,"focus":1,"tree":{"split":{"axis":"vertical","ratio":$ratio,
"a":{"pane":{"type":"chat","agent":"claude","directory":"$swim"}},
"b":{"pane":{"type":"preview","directory":"$swim"}}}}}]}
JSON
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
  [ -z "${KRANG_VISUAL_ONLY:-}" ] || [ "$KRANG_VISUAL_ONLY" = "$name" ] || return 0
  for theme in dark light; do
    shot="$fresh/$name-$theme.bmp"
    with=""
    [ "$layout" = "-" ] || with="--layout $work/$layout.toml"
    env KRANG_THEME=$theme KRANG_STATE_DIR="$work/state-$name-$theme" \
      FAKE_KRANG_DIR="$work/state-$name-$theme" \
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
# A command that the real `kd` asks to run in a new terminal. It is never
# allowed, so it never runs.
# The script wipes the prompt first: it names this machine.
cat > "$HOME/src/demo-api/ask.sh" <<'SH'
#!/bin/sh
sleep 1
printf '\033[2J\033[3J\033[H$ kd term -- "pnpm test && pnpm build"\n'
kd term -- "pnpm test && pnpm build"
SH
chmod +x "$HOME/src/demo-api/ask.sh"
cat > "$work/command.toml" <<TOML
title = "demo-api"
[[panes]]
id = "term"
type = "terminal"
directory = "$HOME/src/demo-api"
commands = ["./ask.sh"]
TOML
scene command command 5 KRANG_SELFTEST_PROMPTS=' '
rm -f "$HOME/src/demo-api/ask.sh"
scene palette chat 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=palette
# Before the work scenes: starting on an issue adds branches to demo-api.
reviews="KRANG_NOW=$dashboard_now TZ=UTC"
scene reviews - 3 KRANG_SELFTEST_PROMPTS=' ' $reviews
scene reviews-pull - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=reviews-pull $reviews
scene reviews-branch - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=reviews-branch $reviews
scene reviews-review - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=reviews-review $reviews
# The review screen. After the number come the keys that are pressed.
read="KRANG_SELFTEST_SHOW=read-41"
scene review-about - 4 KRANG_SELFTEST_PROMPTS=' ' $read $reviews
scene review-diff - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]n" $reviews
scene review-split - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]dn" KRANG_WINDOW_SIZE=1680x900 $reviews
scene review-narrow - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]f" KRANG_WINDOW_SIZE=820x700 $reviews
scene review-since - 4 KRANG_SELFTEST_PROMPTS=' ' "${read}S]s" $reviews
scene review-note - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]nncTnc" $reviews
scene review-post - 5 KRANG_SELFTEST_PROMPTS=' ' "$read]]]nncTwL" $reviews
scene work-list work 2 KRANG_SELFTEST_PROMPTS=' '
scene work-issue work 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=work
scene work-start work 6 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=work-start
plan="KRANG_NOW=$dashboard_now TZ=UTC"
scene plan work 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plan $plan
scene plan-end work 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plan-end $plan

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
scene usage-share usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-share $usage
scene usage-end usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-end $usage
# The dashboard over a long and partly old list of made-up issues.
dashboard="KRANG_NOW=$dashboard_now TZ=UTC FAKE_KRANG_LIST=long"
scene dashboard - 3 KRANG_SELFTEST_PROMPTS=' ' $dashboard
scene dashboard-narrow - 3 KRANG_SELFTEST_PROMPTS=' ' $dashboard $narrow
# Old issues selected to finish together, then one marked done with its undo.
# Each scene writes to its own copy of the made-up issues.
scene dashboard-stale - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=dashboard-stale $dashboard
scene dashboard-done - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=dashboard-done $dashboard
scene worklog - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_NOW=$worklog_now TZ=UTC
# The same week in the Calendar tab, a day of it in a narrow window, the
# list of calendars, and the way to add one when there is none.
calendar="KRANG_NOW=$worklog_now TZ=UTC"
scene calendar - 4 KRANG_SELFTEST_PROMPTS=' ' $calendar
scene calendar-narrow - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_WINDOW_SIZE=640x700 $calendar
scene calendar-list - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=calendar $calendar
scene calendar-setup - 3 KRANG_SELFTEST_PROMPTS=' ' $calendar
# A made-up chat in every state, listed on the dashboard and marked in the rail.
scene sessions - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=sessions KRANG_NOW=$dashboard_now TZ=UTC
scene note-card - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=note KRANG_NOW=$dashboard_now TZ=UTC
# A break over a chat: the cover hides every tab until the break ends.
scene break chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=break KRANG_NOW=$worklog_now TZ=UTC
# Hours beside agent run time, with commits counted from a made-up repository.
scene worklog-output - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=output KRANG_NOW=$worklog_now TZ=UTC
# A project's documents by group, with its plan rendered beside a chat. Then
# the same plan edited in the pane and changed on disk.
scene project - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_WINDOW_SIZE=1280x720
scene home - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_WINDOW_SIZE=1280x720
scene settings - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=settings
scene glance usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=glance $usage
scene documents - 3 KRANG_SELFTEST_PROMPTS=' '
scene documents-changed - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=document-changed
# A made-up app on a made-up simulator and emulator, then none running.
# Metro answers in the first scene only.
case "${KRANG_VISUAL_ONLY:-preview-ios}" in preview-ios)
  scripts/fake-metro 48081 "$swim" & metro=$!
  scene preview-ios - 4 KRANG_SELFTEST_PROMPTS=' '
  kill "$metro"; wait "$metro" 2>/dev/null || true; metro="" ;;
esac
scene preview-android - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_FAKE_DEVICES=android
scene preview-none - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_FAKE_DEVICES=none
# The picture goes into a chat that is typed and not sent.
scene preview-ask - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=preview-ask KRANG_FAKE_DEVICES=android
exit $failed
