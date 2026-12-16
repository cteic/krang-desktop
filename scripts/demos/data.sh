# What the demos need beside the made-up data of the visual check. Read by
# record-demos.sh, which plays each one on a copy of its state folder.

# The prompt names the folder and not this machine.
echo "PROMPT='%1~ %# '" > "$HOME/.zshrc"
for agent in CLAUDE CODEX QWEN ANTIGRAVITY; do
  export "KRANG_${agent}_BIN=$PWD/scripts/demo-agent"
done
api="$HOME/src/demo-api" tides="$HOME/src/tide-times" ledger="$HOME/src/ledger-app"

# Something to look at in the files pane.
mkdir -p "$api/src/import" "$api/docs" "$api/tests" "$tides/src"
cp scripts/fake-gh-data/rows.rs "$api/src/import/rows.rs"
printf '# demo-api\n\nReads timesheets from a CSV file.\n' > "$api/README.md"
printf '# Import format\n' > "$api/docs/import-format.md"
printf 'fn report() {}\n' > "$api/src/import/report.rs"
printf '#[test]\nfn a_blank_date_is_kept() {}\n' > "$api/tests/import_rows.rs"
printf 'export const curve = [];\n' > "$tides/src/curve.ts"
as_demo "$api" add . && as_demo "$api" commit -q -m "Read timesheets from a file"
git -C "$api" update-ref refs/remotes/origin/trunk HEAD
# The reviews ask about one repository, so no demo names another.
git -C "$tides" remote remove origin

# state <name> <screen it starts as> <projects, split by spaces>
# The tabs of the window come on standard input, the first one open.
state() {
  rm -rf "$work/state-$1"
  if [ "$2" = - ]; then mkdir "$work/state-$1"; else cp -R "$work/state-$2" "$work/state-$1"; fi
  { echo '{"version":1,"active":0,"tabs":['; cat; echo ']}'; } > "$work/state-$1/workspace.json"
  opened=9
  {
    for path in $3; do
      [ $opened = 9 ] && printf '{"list":[' || printf ,
      printf '{"path":"%s","favourite":%s,"opened":%s}' "$path" "$([ $opened = 9 ] && echo true || echo false)" $opened
      opened=$((opened - 1))
    done
    [ $opened = 9 ] && printf '{"list":['
    echo ']}'
  } > "$work/state-$1/projects.json"
}
dashboard='{"title":"Dashboard","named":true,"tree":{"pane":{"type":"dashboard"}}}'
chat() { printf '{"pane":{"type":"chat","agent":"%s","directory":"%s","trusted":true}}' "$1" "$2"; }
# talk <agent> <folder> <question> <answer>: a chat with one turn in it.
talk() {
  printf '{"pane":{"type":"chat","agent":"%s","directory":"%s","trusted":true,"transcript":{"session_id":null,"status":"idle","items":[{"kind":"user","text":"%s"},{"kind":"assistant","text":"%s"}]}}}' "$@"
}
beside() { printf '{"split":{"axis":"vertical","ratio":%s,"a":%s,"b":%s}}' "$1" "$2" "$3"; }
files() { printf '{"pane":{"type":"files","directory":"%s","expanded":["src","src/import"]}}' "$1"; }
tab() { printf '{"title":"%s","named":true,"project":"%s","focus":0,"tree":%s}' "$1" "$2" "$3"; }

state hero dashboard-dark "$api" <<JSON
$dashboard,
$(tab "Blank dates on import" "$api" "$(beside 0.6 "$(chat claude "$api")" "$(files "$api")")"),
$(tab "Draw the tide curve" "$tides" "$(chat codex "$tides")")
JSON
dates=$(talk claude "$api" "Why are rows with a blank date dropped?" \
  "\`in_range\` treats a blank date as out of order, so the row is skipped before the report sees it.\\n\\nThe fix is to let a date be absent, and to check the order only when **both** are there. Three rows of the March file come back.")
export=$(talk qwen "$api" "What does the export write, and in what order?" \
  "One line for each row, in four columns:\\n\\n1. Name\\n2. Start date\\n3. End date\\n4. Hours, to one decimal place\\n\\nRows keep the order of the file they came from. Nothing is sorted.")
curve=$(talk codex "$tides" "The tide curve looks flat at the top. Why?" \
  "It is drawn from 24 hourly heights, so each turn of the tide falls between two points.\\n\\nDraw it through the high and low waters instead. The peak then sits at 14:20, where the table has it.")
state projects dashboard-dark "$api $tides $ledger" <<JSON
$(tab "Blank dates on import" "$api" "$(beside 0.6 "$dates" "$(files "$api")")"),
$(tab "Explain the export" "$api" "$export"),
$(tab "Draw the tide curve" "$tides" "$curve"),
$dashboard
JSON
state reviews dashboard-dark "$api" <<JSON
{"title":"Reviews","named":true,"tree":{"pane":{"type":"reviews"}}},$dashboard
JSON
# An earlier chat, closed and kept.
mkdir -p "$work/state-projects/chats"
cat > "$work/state-projects/chats/demo-hours.json" <<JSON
{"id":"demo-hours","title":"Round the hours","named":true,"agent":"claude","directory":"$api","project":"demo-api",
"trusted":true,"created":$((dashboard_now - 90000)),"updated":$((dashboard_now - 86400)),"turns":1,
"transcript":{"session_id":null,"status":"idle","items":[
{"kind":"user","text":"Where are the hours rounded?"},
{"kind":"assistant","text":"Only where they are printed, to one decimal place. The sum uses the hours as they were read, so a week never drifts from its days."}]}}
JSON
# Chats kept from earlier days, for Search chats.
state search dashboard-dark "$api $tides $ledger" <<JSON
$dashboard
JSON
python3 scripts/demos/chats.py "$work/state-search" "$(date +%s)" "$HOME"

# The review was begun before the last push: the app marks what came since.
mkdir -p "$work/state-reviews/reviews"
python3 scripts/demos/begun.py scripts/fake-gh-data/41.diff src/import/rows.rs "$work/state-reviews/reviews"

# No KRANG_THEME here: the settings are what changes the colours.
state themes dashboard-dark "$api $tides" <<JSON
$(tab "Blank dates on import" "$api" "$(beside 0.6 "$dates" "$(files "$api")")"),
$(tab "Draw the tide curve" "$tides" "$curve"),
$dashboard
JSON
echo '{"look":"dark"}' > "$work/state-themes/preferences.json"

# `kd term` in a terminal whose prompt names no machine.
pnpm="$work/bin/pnpm"
mkdir -p "$work/bin"
cat > "$pnpm" <<'SH'
#!/bin/sh
# Not pnpm: it prints a made-up run of the tests.
[ "$1" = test ] || exit 0
printf '\n  demo-api tests\n\n'
for test in "reads a row" "keeps a row with a blank date" "refuses a row of three columns" "prints the totals"; do
  sleep 0.35
  printf '  \033[32mok\033[0m  %s\n' "$test"
done
printf '\n  \033[32m4 passed\033[0m, 0 failed\n\n'
SH
chmod +x "$pnpm"
echo "export PATH=\"$work/bin:\$PATH\"" >> "$HOME/.zshrc"
state command - "$api" <<JSON
$(tab "Tests" "$api" "{\"pane\":{\"type\":\"terminal\",\"directory\":\"$api\"}}"),$dashboard
JSON

# Two terminals side by side: one is asked to call, the other is typed in.
term="{\"pane\":{\"type\":\"terminal\",\"directory\":\"$api\"}}"
state alerts - "$api" <<JSON
$(tab "Build" "$api" "$(beside 0.5 "$term" "$term")"),$dashboard
JSON

state permission - "$api" <<JSON
$(tab "Blank dates on import" "$api" "{\"pane\":{\"type\":\"chat\",\"agent\":\"claude\",\"directory\":\"$api\",\"trusted\":true,\"mode\":\"edit\"}}"),$dashboard
JSON
state agents dashboard-dark "$api" <<JSON
$(tab "Blank dates on import" "$api" "$(chat claude "$api")"),$dashboard
JSON

# The preview: the made-up phone beside a chat.
state preview preview-android-dark "$swim" <<JSON
{"title":"swim-log","named":true,"project":"$swim","focus":1,"tree":$(beside 0.3 "$(chat claude "$swim")" "{\"pane\":{\"type\":\"preview\",\"directory\":\"$swim\"}}")}
JSON

# Touch on the made-up simulator, through stand-ins for npm and the hub.
state touch preview-ios-dark "$swim" <<JSON
{"title":"swim-log","named":true,"project":"$swim","focus":1,"tree":$(beside 0.3 "$(chat claude "$swim")" "{\"pane\":{\"type\":\"preview\",\"directory\":\"$swim\"}}")}
JSON

# A project with a plan, decisions and notes to open and to search.
pier="$HOME/src/pier-lights"
cp -R "$work/home/work/documents-light/pier-lights" "$pier"
cat > "$pier/docs/adr/0001-tide-table.md" <<'MD'
# Use the printed tide table

The lights follow the height of the water, so the height must come from
somewhere the harbour office trusts.

## Decision

Read the **printed tide table**, and correct it with the gauge on the steps.
The gauge is silent for an hour on some nights. The table never is.

## What follows

- The [plan](../../PLAN.md) keeps the last reading when the gauge is silent.
- A storm can lift the water 40 cm over the table. The gauge catches that.
MD
cat > "$pier/docs/evidence/first-week.md" <<'MD'
# First week of readings

| Day | Highest | Gauge silent |
| --- | --- | --- |
| Monday | 3.4 m | never |
| Tuesday | 3.6 m | 01:10 to 02:05 |
| Wednesday | 3.7 m | never |

The gauge was silent once. The last reading was kept, and no lamp went out.
MD
printf '# Wiring\n\nThe gauge and the lamps share one relay box, on the landward side.\n' > "$pier/docs/wiring.md"
plan=$(beside 0.36 "$(talk claude "$pier" "Which step of the plan is first?" \
  "Step 1. Nothing else can be tested until the height is read every ten minutes.")" \
  "{\"pane\":{\"type\":\"editor\",\"vault\":\"$pier\",\"path\":\"$pier/PLAN.md\",\"mode\":\"preview\"}}")
state documents documents-light "$pier" <<JSON
$(tab "Plan" "$pier" "$plan" | sed 's/"focus":0/"focus":1/')
JSON
state find dashboard-dark "$pier $api $tides" <<JSON
$(tab "Plan" "$pier" "$plan" | sed 's/"focus":0/"focus":1/'),
$(tab "Draw the tide curve" "$tides" "$curve"),$dashboard
JSON

# Only screens with no folder in them: the home folder of the usage demo is
# the one with the made-up records of other apps.
state usage usage-dark "" <<JSON
$dashboard
JSON

# The plugins demo starts at Home, where the rail has the Plugins row.
state plugins dashboard-dark "" <<JSON
$dashboard
JSON
