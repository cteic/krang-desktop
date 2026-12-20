# Made-up homes, projects, tracker, GitHub, calendars, ledgers and devices.
# `visual-check.sh` and `record-demos.sh` both source this from the root of
# the repository, with `work` set to an empty folder of their own.
#
# It points the app at the stand-ins and writes one state folder for each
# screen, `$work/state-<screen>-<theme>`. Nothing here is real.

for repo in demo-api tide-times ledger-app; do
  mkdir -p "$work/home/src/$repo/.git"
done
: > "$work/home/.zshrc"
# A real repository, so starting on an issue makes a real worktree.
git -C "$work/home/src/demo-api" init -q -b trunk
GIT_AUTHOR_DATE=2026-03-01T09:00:00Z GIT_COMMITTER_DATE=2026-03-01T09:00:00Z \
  git -C "$work/home/src/demo-api" -c user.name=Demo -c user.email=demo@example.com \
  -c commit.gpgsign=false commit -q --allow-empty -m first

# Remotes and a branch ahead of its base, for the reviews pane. The dates
# are fixed so each commit has the same name on every run. `ledger-app`
# is outside the two namespaces, so the app must ask nothing about it.
demo="$work/home/src/demo-api"
as_demo() {
  folder=$1
  shift
  GIT_AUTHOR_DATE=2026-03-01T12:00:00Z GIT_COMMITTER_DATE=2026-03-01T12:00:00Z \
    git -C "$folder" -c user.name=Demo -c user.email=demo@example.com -c commit.gpgsign=false "$@"
}
git -C "$demo" config user.name Demo
git -C "$demo" config user.email demo@example.com
git -C "$demo" remote add origin git@github.com:cteic/demo-api.git
git -C "$demo" update-ref refs/remotes/origin/trunk HEAD
git -C "$demo" symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/trunk
blank="$work/home/src/demo-api-worktrees/date-range"
git -C "$demo" worktree add -q -b fix/date-range "$blank"
mkdir -p "$blank/src/import"
printf 'fn rows() {}\nfn blank() {}\n' > "$blank/src/import/rows.rs"
as_demo "$blank" add . && as_demo "$blank" commit -q -m "fix(import): check the date range after the blank"
printf '# Import format\n\nA blank date is kept.\n' > "$blank/import-format.md"
as_demo "$blank" add . && as_demo "$blank" commit -q -m "Added notes." -m "Co-Authored-By: Other Tool <tool@example.org>"
echo "unsaved" > "$blank/scratch.txt"
# What `origin` has, for the page that shows a push: `trunk` and no more.
# Git connects with a stand-in, so the address on GitHub is never reached.
# What GitHub has, for the page that shows a pull request, is the same with
# the branch pushed.
git init -q --bare -b trunk "$work/origin.git"
git -C "$demo" push -q "$work/origin.git" trunk
cp -R "$work/origin.git" "$work/github.git"
git -C "$demo" push -q "$work/github.git" fix/date-range
git -C "$demo" config core.sshCommand "'$PWD/scripts/fake-ssh' '$work/origin.git'"
git -C "$demo" config ssh.variant simple
for remote in pete-watters/tide-times acme-labs/ledger-app; do
  rm -rf "$work/home/src/${remote#*/}/.git"
  git -C "$work/home/src/${remote#*/}" init -q -b main
  git -C "$work/home/src/${remote#*/}" remote add origin "git@github.com:$remote.git"
done

export HOME="$work/home" KRANG_QUIET=1 KRANG_WINDOW_SIZE=1280x800
# A personal domain folder for the imported-chat pictures. Never the real
# ~/.krang/sources.
mkdir -p "$HOME/made-up-sources/household"
export KRANG_PROJECT_ROOTS="$work/home/src" KRANG_FAKE_SESSION=fake-1
export KRANG_WORK_BIN="$PWD/scripts/fake-krang"
export KRANG_XCRUN_BIN="$PWD/scripts/fake-xcrun" KRANG_ADB_BIN="$PWD/scripts/fake-adb"
export KRANG_EMULATOR_BIN="$PWD/scripts/fake-emulator"
export KRANG_FAKE_GH_THERE="$work/github.git"
export KRANG_GH_BIN="$PWD/scripts/fake-gh" KRANG_CODERABBIT_BIN="$PWD/scripts/fake-coderabbit"
for agent in CLAUDE CODEX GEMINI ANTIGRAVITY QWEN OPENCODE DEEPSEEK LOCAL; do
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
cat > "$work/graph.toml" <<TOML
title = "graph"
[[panes]]
id = "graph"
type = "graph"
view = "code"
TOML
cat > "$work/graph-both.toml" <<TOML
title = "graph"
[[panes]]
id = "graph"
type = "graph"
view = "both"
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
for scene in dashboard dashboard-narrow dashboard-stale dashboard-done; do
for theme in dark light; do
  state="$work/state-$scene-$theme"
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
done

# The projects in Home's rail in their groups, on each side of the switch,
# and the tab a personal folder opens. The folders and notes are made up.
mkdir -p "$HOME/made-up-sources/career" "$HOME/made-up-sources/wellness" "$HOME/plans/spring"
printf '# Boiler\n\nServiced in March. The next one is due in a year.\n' \
  > "$HOME/made-up-sources/household/boiler.md"
printf '# Windows\n\nThe back bedroom one lets in a draught.\n' \
  > "$HOME/made-up-sources/household/windows.md"
for scene in rail-groups rail-groups-code rail-personal rail-personal-settings; do
  case $scene in rail-groups-code) side=code ;; *) side=chat ;; esac
  for theme in dark light; do
    state="$work/state-$scene-$theme"
    mkdir -p "$state"
    echo "{\"side\":\"$side\"}" > "$state/preferences.json"
    [ $scene = rail-groups ] &&
      echo '{"side":"chat","headings":{"archive":true}}' > "$state/preferences.json"
    cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Dashboard","named":true,"tree":{"pane":{"type":"dashboard"}}}]}
JSON
    cat > "$state/projects.json" <<JSON
{"list":[{"path":"$HOME/src/demo-api","favourite":true,"opened":$((dashboard_now - 7200))},
{"path":"$HOME/src/tide-times","favourite":false,"opened":$((dashboard_now - 86400))}]}
JSON
    cat > "$state/settings.toml" <<TOML
[import]
sources = "~/made-up-sources"

[rail]
pinned = ["~/plans/spring"]

[[rail.groups]]
name = "Products"
projects = ["tide-times", "ledger-app"]

[[rail.groups]]
name = "Personal"
projects = ["~/made-up-sources/career", "~/made-up-sources/household", "~/made-up-sources/wellness"]
TOML
  done
done

# The reviews pane reads the saved projects too, at the dashboard's time.
for scene in reviews reviews-pull reviews-branch reviews-review \
  ship-commit ship-commit-shown ship-push ship-open ship-open-shown \
  review-about review-about-branch review-diff review-split review-narrow review-since review-note \
  review-note-kind review-post reviews-feedback; do
  for theme in dark light; do
    state="$work/state-$scene-$theme"
    mkdir -p "$state"
    cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Reviews","named":true,"tree":{"pane":{"type":"reviews"}}}]}
JSON
    # Reviews is a Code page, and going to it leaves the switch on Code.
    echo '{"side":"code"}' > "$state/preferences.json"
    cat > "$state/projects.json" <<JSON
{"list":[{"path":"$HOME/src/demo-api","favourite":true,"opened":3},
{"path":"$HOME/src/tide-times","favourite":false,"opened":2},
{"path":"$HOME/src/ledger-app","favourite":false,"opened":1}]}
JSON
  done
done

# The rail, with as many tabs as a working day leaves: each side of its
# switch, and the settings. rail-chat and rail-code set the Chat and Code
# switch, each with a chat with no folder on show.
for scene in project home settings glance rail-chat rail-code; do
  case $scene in home|rail-code) active=8 ;; rail-chat) active=9 ;; *) active=1 ;; esac
  for theme in dark light; do
    state="$work/state-$scene-$theme"
    mkdir -p "$state"
    case $scene in
      rail-chat) echo '{"side":"chat"}' > "$state/preferences.json" ;;
      rail-code) echo '{"side":"code"}' > "$state/preferences.json" ;;
    esac
    api="$HOME/src/demo-api" tides="$HOME/src/tide-times"
    cat > "$state/workspace.json" <<JSON
{"version":1,"active":$active,"tabs":[
{"title":"Dashboard","named":true,"tree":{"pane":{"type":"dashboard"}}},
{"title":"What is going on with the import this week","named":true,"project":"$api","tree":{"split":{"axis":"vertical","ratio":0.45,"a":{"pane":{"type":"chat","agent":"qwen","directory":"$api"}},"b":{"pane":{"type":"files","directory":"$api"}}}}},
{"title":"Explain the export","named":true,"project":"$api","tree":{"pane":{"type":"chat","agent":"claude","directory":"$api"}}},
{"title":"Draw the tide curve","named":true,"project":"$tides","tree":{"pane":{"type":"chat","agent":"codex","directory":"$tides"}}},
{"title":"Notes","named":true,"tree":{"pane":{"type":"files","directory":"$HOME/src"}}},
{"title":"Files one","named":true,"tree":{"pane":{"type":"files","directory":"$HOME/src"}}},
{"title":"Files two","named":true,"tree":{"pane":{"type":"files","directory":"$HOME/src"}}},
{"title":"Files three","named":true,"tree":{"pane":{"type":"files","directory":"$HOME/src"}}},
{"title":"Plan a weekend on the coast with two children","named":true,"tree":{"pane":{"type":"chat","agent":"claude"}}},
{"title":"Compare three kettles","named":true,"tree":{"pane":{"type":"chat","agent":"qwen"}}}
]}
JSON
    cat > "$state/projects.json" <<JSON
{"list":[{"path":"$api","favourite":true,"opened":3},{"path":"$tides","favourite":false,"opened":2},{"path":"$HOME/src/ledger-app","favourite":false,"opened":1}]}
JSON
  done
done

cat > "$work/usage.toml" <<TOML
title = "Usage"
[[panes]]
id = "usage"
type = "usage"
TOML
# A made-up ledger, read at a fixed time so its days never move.
# Its home folder has made-up records of the other coding apps, and no other
# scene sees them.
usage="KRANG_USAGE_NOW=1797336000 TZ=UTC HOME=$work/home-usage"
scripts/fake-records "$work/home-usage"
for state in usage usage-daily usage-plans usage-flow usage-share usage-end; do
  for theme in dark light; do
    scripts/fake-ledger "$work/state-$state-$theme"
  done
done

# The worklog at 14:00 UTC on Wednesday 4 March 2026: made-up entries from
# Monday on, a running timer, a planned hour, and a made-up calendar in a
# local file. The
# app fetches that file as it would a private link, so the scene takes
# longer than the others.
worklog_now=$((dashboard_now + 2 * 86400 + 5 * 3600))
midnight=$((worklog_now - 14 * 3600))
# A repository with two commits on the worklog's day, for the output view:
# one in its own checkout and one in a session worktree. It is outside the
# project roots, so no other scene lists it.
harbour="$work/home/work/harbour-log"
mkdir -p "$harbour"
git -C "$harbour" init -q -b trunk
git -C "$harbour" config user.name Demo
git -C "$harbour" config user.email demo@example.com
git -C "$harbour" config commit.gpgsign false
# on_day <folder> <seconds after midnight> <git arguments>
on_day() {
  folder=$1 at=$2
  shift 2
  GIT_AUTHOR_DATE="@$((midnight + at)) +0000" GIT_COMMITTER_DATE="@$((midnight + at)) +0000" \
    git -C "$folder" "$@"
}
printf 'tide,height\n' > "$harbour/readings.csv"
on_day "$harbour" 30000 add .
on_day "$harbour" 30000 commit -q -m "feat: keep the readings"
range="$work/home/.krang-worktrees/harbour-log/range-check"
on_day "$harbour" 30100 worktree add -q "$range" -b feat/range-check
printf 'fn check() {}\nfn range() {}\n' > "$range/check.rs"
printf 'tide,height,checked\n' > "$range/readings.csv"
on_day "$range" 36000 add .
on_day "$range" 36000 commit -q -m "fix: check the range"
cat > "$work/made-up.ics" <<ICS
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:standup@example.com
SUMMARY:Stand-up
DTSTART:20260302T093000Z
DTEND:20260302T094500Z
RRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR
END:VEVENT
BEGIN:VEVENT
UID:review@example.com
SUMMARY:Design review: tide tables
DTSTART:20260304T110000Z
DTEND:20260304T120000Z
END:VEVENT
BEGIN:VEVENT
UID:lunch@example.com
SUMMARY:Lunch walk
DTSTART:20260304T123000Z
DTEND:20260304T131500Z
END:VEVENT
BEGIN:VEVENT
UID:sam@example.com
SUMMARY:Catch-up with Sam
DTSTART:20260304T130000Z
DTEND:20260304T133000Z
END:VEVENT
BEGIN:VEVENT
UID:supplier@example.com
SUMMARY:Supplier call
DTSTART;TZID=Asia/Tokyo:20260304T170000
DURATION:PT1H
END:VEVENT
BEGIN:VEVENT
UID:freeze@example.com
SUMMARY:Release freeze
DTSTART;VALUE=DATE:20260304
DTEND;VALUE=DATE:20260306
END:VEVENT
BEGIN:VEVENT
UID:invoices@example.com
SUMMARY:Send invoices
DTSTART;VALUE=DATE:20260304
RRULE:FREQ=MONTHLY;BYMONTHDAY=4
END:VEVENT
END:VCALENDAR
ICS
for scene in worklog worklog-output; do
for theme in dark light; do
  state="$work/state-$scene-$theme"
  mkdir -p "$state"
  cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Worklog","named":true,"tree":{"pane":{"type":"worklog"}}}]}
JSON
  cat > "$state/projects.json" <<JSON
{"list":[{"path":"$HOME/src/demo-api","favourite":true,"opened":$((worklog_now - 7200))},
{"path":"$HOME/src/tide-times","favourite":false,"opened":$((worklog_now - 86400))},
{"path":"$HOME/work/harbour-log","favourite":false,"opened":$((worklog_now - 172800))}]}
JSON
  cat > "$state/settings.toml" <<TOML
[[calendars]]
name = "Work"
url = "file://$work/made-up.ics"
TOML
  cat > "$state/ledger.jsonl" <<JSON
{"at":$((midnight + 8 * 3600 + 2400)),"agent":"claude","directory":"$HOME/src/demo-api","usage":{"input_tokens":18400,"output_tokens":2100}}
{"at":$((midnight + 9 * 3600 + 1200)),"agent":"codex","directory":"$HOME/src/demo-api","usage":{"input_tokens":9200,"output_tokens":800}}
{"at":$((midnight + 10 * 3600 + 1800)),"agent":"qwen","directory":"$HOME/src/tide-times","usage":{"input_tokens":11000,"output_tokens":1300}}
{"at":$((midnight + 11 * 3600 + 1500)),"agent":"claude","directory":"$HOME/work/harbour-log","seconds":1260,"usage":{"cost_usd":0.42,"input_tokens":26400,"output_tokens":3100}}
{"at":$((midnight + 12 * 3600)),"agent":"claude","directory":"$range","seconds":540,"usage":{"cost_usd":0.18,"input_tokens":9800,"output_tokens":1200}}
{"at":$((midnight + 12 * 3600 + 900)),"agent":"codex","directory":"$HOME/src/demo-api","seconds":95,"usage":{"input_tokens":4100,"output_tokens":600}}
JSON
  cat > "$state/worklog.jsonl" <<JSON
{"id":1,"project":"$HOME/src/demo-api","start":$((midnight - 2 * 86400 + 9 * 3600)),"end":$((midnight - 2 * 86400 + 12 * 3600 + 1800)),"written":1}
{"id":2,"project":"$HOME/src/tide-times","start":$((midnight - 86400 + 13 * 3600)),"end":$((midnight - 86400 + 15 * 3600 + 900)),"written":2}
{"id":3,"project":"$HOME/src/demo-api","start":$((midnight + 8 * 3600)),"end":$((midnight + 9 * 3600 + 1200)),"note":"import fix","written":3}
{"id":4,"project":"$HOME/src/tide-times","start":$((midnight + 10 * 3600)),"end":$((midnight + 10 * 3600 + 2700)),"written":4}
{"id":5,"project":"$HOME/src/demo-api","start":$((midnight + 13 * 3600 + 1800)),"written":5}
{"id":6,"kind":"plan","project":"$HOME/src/tide-times","start":$((midnight + 15 * 3600)),"end":$((midnight + 16 * 3600)),"written":6}
{"id":7,"project":"$HOME/work/harbour-log","start":$((midnight + 11 * 3600)),"end":$((midnight + 12 * 3600 + 1800)),"mode":"deep","paused":600,"written":7}
JSON
  cat > "$state/dayplan.jsonl" <<JSON
{"day":"2026-03-04","target":27000,"stop":64800,"mode":"deep","written":1}
JSON
done
done

# The calendar at the worklog's time, with its entries and its plan. One
# calendar is named in the settings and two were added in the app. Each
# gets its own colour, and Availability is hidden, so its blocks are not
# drawn. The setup scene has none.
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
cat > "$work/made-up-availability.ics" <<ICS
BEGIN:VCALENDAR
VERSION:2.0
BEGIN:VEVENT
UID:focus@example.com
SUMMARY:Focus block
DTSTART:20260302T140000Z
DTEND:20260302T160000Z
RRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR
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
{"calendars":[{"name":"Home","url":"file://$work/made-up-home.ics"},
{"name":"Availability","url":"file://$work/made-up-availability.ics"}]}
JSON
    cat > "$state/calendar-looks.json" <<JSON
{"calendars":[{"name":"Availability","shown":false}]}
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
for scene in preview-ios preview-android preview-none preview-ask \
  preview-control-ask preview-control-starting preview-control-no-node; do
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

# A project with three worktrees for the worktree scenes, and one where a
# chat gets its own. Each picture has its own copy, because one of them
# removes a worktree. `old-export` is merged and may go, `blank-dates` has an
# unsaved file, and `gauge-alarm` has a commit found nowhere else and build
# output. Every file's date is fixed, so "changed 3 h ago" never moves.
for scene in worktrees worktrees-refused worktrees-remove worktrees-clear worktrees-removed \
  own-copy own-copy-narrow own-copy-sent; do
for theme in dark light; do
  state="$work/state-$scene-$theme"
  gauge="$work/home/work/$scene-$theme/tide-gauge"
  trees="$gauge/worktrees"
  mkdir -p "$state" "$gauge/main" "$trees"
  git -C "$gauge/main" init -q -b trunk
  printf 'target/\nnode_modules/\n.env*\n' > "$gauge/main/.gitignore"
  as_demo "$gauge/main" add . && as_demo "$gauge/main" commit -q -m "chore: start"
  kind='{"type":"chat","agent":"claude","directory":"'$gauge/main'"}'
  case $scene in worktrees*)
    kind='{"type":"worktrees","directory":"'$gauge/main'"}'
    git -C "$gauge/main" remote add origin git@github.com:cteic/tide-gauge.git
    for name in old-export blank-dates gauge-alarm; do
      git -C "$gauge/main" worktree add -q -b "feat/$name" "$trees/$name"
      printf 'fn main() {}\n' > "$trees/$name/$name.rs"
      as_demo "$trees/$name" add . && as_demo "$trees/$name" commit -q -m "feat: $name"
    done
    as_demo "$gauge/main" merge -q --ff-only feat/old-export
    git -C "$gauge/main" update-ref refs/remotes/origin/trunk trunk
    git -C "$gauge/main" update-ref refs/remotes/origin/feat/blank-dates feat/blank-dates
    git -C "$gauge/main" symbolic-ref refs/remotes/origin/HEAD refs/remotes/origin/trunk
    echo "unsaved" > "$trees/blank-dates/notes.txt"
    echo "made up" > "$trees/old-export/.env.local"
    mkdir -p "$trees/old-export/node_modules/lamp" "$trees/gauge-alarm/target/debug"
    dd if=/dev/zero of="$trees/old-export/node_modules/lamp/lamp.js" bs=1000 count=800 2>/dev/null
    dd if=/dev/zero of="$trees/gauge-alarm/target/debug/gauge" bs=1000 count=4200 2>/dev/null
    printf 'Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by cargo.\n' \
      > "$trees/gauge-alarm/target/CACHEDIR.TAG"
    logs="$gauge/main/.git/worktrees"
    TZ=UTC touch -t 202603020600 "$trees/blank-dates/notes.txt" "$logs/blank-dates/logs/HEAD"
    TZ=UTC touch -t 202602160900 "$logs/old-export/logs/HEAD" "$gauge/main/.git/logs/HEAD"
    TZ=UTC touch -t 202603020815 "$logs/gauge-alarm/logs/HEAD" ;;
  esac
  cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"tide-gauge","named":false,"project":"$gauge/main","tree":{"pane":$kind}}]}
JSON
  cat > "$state/projects.json" <<JSON
{"list":[{"path":"$gauge/main","favourite":true,"opened":1}]}
JSON
done
done
