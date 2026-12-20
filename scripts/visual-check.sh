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
# The three steps from that branch to a pull request, up to the page that
# shows what each would do. One file is changed, one is staged and a hook
# is set up, and all of it is put back for the scenes after these.
printf 'fn rows() {}\nfn blank() -> bool {\n    true\n}\n' > "$blank/src/import/rows.rs"
printf '# Import format\n\nA blank date is kept.\n\nThe report shows a dash.\n' > "$blank/import-format.md"
git -C "$blank" add import-format.md
printf '#!/bin/sh\nexit 0\n' > "$demo/.git/hooks/pre-commit" && chmod +x "$demo/.git/hooks/pre-commit"
for step in commit commit-shown push open open-shown; do
  scene "ship-$step" - 5 KRANG_SELFTEST_PROMPTS=' ' "KRANG_SELFTEST_SHOW=ship-$step" $reviews
done
rm -f "$demo/.git/hooks/pre-commit"
git -C "$blank" restore --staged --worktree src/import/rows.rs import-format.md
# The review screen. After the number come the keys that are pressed.
read="KRANG_SELFTEST_SHOW=read-41"
scene review-about - 4 KRANG_SELFTEST_PROMPTS=' ' $read $reviews
scene review-about-branch - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=read-branch $reviews
scene review-diff - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]n" $reviews
scene review-split - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]n" KRANG_WINDOW_SIZE=1680x900 $reviews
scene review-narrow - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]f" KRANG_WINDOW_SIZE=820x700 $reviews
scene review-since - 4 KRANG_SELFTEST_PROMPTS=' ' "${read}S]s" $reviews
scene review-note - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]nncTnc" $reviews
scene review-note-kind - 4 KRANG_SELFTEST_PROMPTS=' ' "$read]]]nncK" $reviews
scene review-post - 5 KRANG_SELFTEST_PROMPTS=' ' "$read]]]nncTwL" $reviews
# The PR feedback tab, over made-up notes posted before, in
# scripts/fake-feedback.jsonl. It asks the stand-in for
# GitHub what became of them.
for theme in dark light; do
  mkdir -p "$work/state-reviews-feedback-$theme"
  cp scripts/fake-feedback.jsonl "$work/state-reviews-feedback-$theme/pr-feedback.jsonl"
done
scene reviews-feedback - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=reviews-feedback $reviews
scene work-list work 2 KRANG_SELFTEST_PROMPTS=' '
# The graph's Code side as a map and as a list, both sides as a map, then a
# node drawn whose link crosses to Chat, and
# the same in a narrow window.
scene graph graph 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=graph KRANG_NOW=1772442000 TZ=UTC
scene graph-list graph 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=graph-list KRANG_NOW=1772442000 TZ=UTC
scene graph-both graph-both 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=graph KRANG_NOW=1772442000 TZ=UTC
scene graph-open graph 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=graph-open KRANG_NOW=1772442000 TZ=UTC
scene graph-narrow graph 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=graph-open KRANG_NOW=1772442000 TZ=UTC KRANG_WINDOW_SIZE=820x700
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
scene usage-daily usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-daily $usage
scene usage-plans usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-plans $usage
scene usage-flow usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=usage-flow $usage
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
# Made-up plugins in four agent CLIs: the list, one opened, the question
# before switching it off, and a CLI that fails beside an action that fails.
fake=$PWD/scripts/fake-plugins
plugins="KRANG_CLAUDE_BIN=$fake/fake-claude KRANG_CODEX_BIN=$fake/fake-codex KRANG_ANTIGRAVITY_BIN=$fake/fake-agy KRANG_QWEN_BIN=$fake/fake-qwen KRANG_USAGE_NOW=$dashboard_now TZ=UTC"
scene plugins - 7 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plugins $plugins
scene plugins-open - 7 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plugins-open $plugins
scene plugins-ask - 7 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plugins-ask $plugins
scene plugins-failed - 9 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=plugins-failed FAKE_PLUGINS_FAIL=codex,act $plugins
# One prompt on three made-up agents side by side, a prompt kept on this
# Mac with the hosted agents greyed out, and an eval set's table of results.
compare="KRANG_NOW=$dashboard_now TZ=UTC"
scene compare - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=compare $compare
scene compare-local - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=compare-local $compare
scene compare-eval - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=compare-eval $compare
# The same week in the Calendar tab, a day of it in a narrow window, the
# list of calendars, and the way to add one when there is none. Two
# calendars are drawn in their own colours, and a third is hidden.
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
# The switch at the top of the rail: Chat lists the chats with no folder,
# Code the chats and files in one. The chat on show stays listed on Code.
scene rail-chat - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_WINDOW_SIZE=1280x720
scene rail-code - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_WINDOW_SIZE=1280x720
# The projects in their groups on each side, with imported chats counted,
# and a personal folder's own tab: a held chat, its notes and the calendar.
scene rail-groups - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=rail-groups KRANG_NOW=$dashboard_now TZ=UTC
scene rail-groups-code - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=rail-groups KRANG_NOW=$dashboard_now TZ=UTC
scene rail-personal - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=rail-personal KRANG_NOW=$dashboard_now TZ=UTC
# The same tab with Settings open on Chats, so each pane is at its narrowest.
scene rail-personal-settings - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=rail-personal-settings KRANG_NOW=$dashboard_now TZ=UTC
scene settings - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=settings
scene settings-privacy - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=settings-privacy
# Billing in Settings: the login for every agent, then a key saved, then a
# made-up key exported before the app started. The other scenes empty every
# paid switch, so a key exported on this Mac never shows in a picture.
unkeyed=""
for name in ANTHROPIC_API_KEY ANTHROPIC_AUTH_TOKEN ANTHROPIC_BASE_URL CLAUDE_CODE_USE_BEDROCK \
  CLAUDE_CODE_USE_VERTEX CLAUDE_CODE_USE_FOUNDRY CODEX_API_KEY OPENAI_API_KEY OPENAI_BASE_URL \
  GEMINI_API_KEY GOOGLE_API_KEY GOOGLE_GENAI_USE_VERTEXAI DEEPSEEK_API_KEY; do
  unkeyed="$unkeyed $name="
done
picture_keys=KRANG_KEYCHAIN_SERVICE=ie.cteic.krang-desktop.picture
scene billing chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_GAP_MS=300 KRANG_SELFTEST_SHOW=billing $picture_keys $unkeyed
scene billing-key chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_GAP_MS=300 KRANG_SELFTEST_SHOW=billing-key $picture_keys $unkeyed
scene billing-exported chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_GAP_MS=300 KRANG_SELFTEST_SHOW=billing $picture_keys \
  $unkeyed ANTHROPIC_API_KEY=sk-test-0000 OPENAI_BASE_URL=http://127.0.0.1:1/v1
scene alerts - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=alerts KRANG_NOW=$dashboard_now TZ=UTC
scene alerts-list - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=alerts-list KRANG_NOW=$dashboard_now TZ=UTC
# A tall window, so the Alerts section is in sight without scrolling.
scene alerts-settings - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=alerts-settings KRANG_NOW=$dashboard_now TZ=UTC KRANG_WINDOW_SIZE=1280x1640
scene glance usage 2 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=glance $usage
# A project's worktrees: the list, one that may not go, the question before
# one goes and before its build output does, and one removed. They wait for
# a look at every program on this Mac, so they take longer than the others.
trees="KRANG_NOW=$dashboard_now TZ=UTC"
scene worktrees - 4 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=worktrees $trees
scene worktrees-refused - 6 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=worktrees-gauge-alarm $trees
scene worktrees-remove - 16 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=worktrees-old-export $trees
scene worktrees-clear - 16 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=worktrees-clear $trees
scene worktrees-removed - 28 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=worktrees-removed $trees
# A new chat with a worktree of its own chosen, and one that made it.
scene own-copy - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=own-copy
scene own-copy-narrow - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=own-copy $narrow
scene own-copy-sent - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=own-copy-sent
scene documents - 3 KRANG_SELFTEST_PROMPTS=' '
scene documents-changed - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=document-changed
# Search chats over made-up chats: results, none found, and one opened at
# its match with the words marked.
scene search chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=search
scene search-none chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=search-none
scene search-open chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=search-open
# Chats imported from the made-up archive in tests/fixtures/chat-archive.
scene search-source chat 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=search-source
scene imported-chat - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=imported-chat
scene imported-continue - 3 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=imported-continue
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
# Touch on a simulator, with stand-ins for npm, Node.js and the hub. The
# hub's page is a system web view, which the app's own pictures leave out,
# so these show the question, the start and a failure.
hub="KRANG_NPM_BIN=$PWD/scripts/fake-npm KRANG_NODE_BIN=$PWD/scripts/fake-node"
scene preview-control-ask - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=preview-control $hub
for theme in dark light; do
  folder="$work/state-preview-control-starting-$theme/device-hub"
  mkdir -p "$folder" && (cd "$folder" && "$OLDPWD/scripts/fake-npm" install --ignore-scripts --save-exact expo-device-hub@0.28.0 >/dev/null && echo late > fake-mode)
done
scene preview-control-starting - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=preview-control $hub
scene preview-control-no-node - 5 KRANG_SELFTEST_PROMPTS=' ' KRANG_SELFTEST_SHOW=preview-control KRANG_NODE_BIN=/nonexistent/node
exit $failed
