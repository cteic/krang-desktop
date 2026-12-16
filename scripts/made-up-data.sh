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
for remote in pete-watters/tide-times acme-labs/ledger-app; do
  rm -rf "$work/home/src/${remote#*/}/.git"
  git -C "$work/home/src/${remote#*/}" init -q -b main
  git -C "$work/home/src/${remote#*/}" remote add origin "git@github.com:$remote.git"
done

export HOME="$work/home" KRANG_QUIET=1 KRANG_WINDOW_SIZE=1280x800
export KRANG_PROJECT_ROOTS="$work/home/src" KRANG_FAKE_SESSION=fake-1
export KRANG_WORK_BIN="$PWD/scripts/fake-krang"
export KRANG_XCRUN_BIN="$PWD/scripts/fake-xcrun" KRANG_ADB_BIN="$PWD/scripts/fake-adb"
export KRANG_EMULATOR_BIN="$PWD/scripts/fake-emulator"
export KRANG_GH_BIN="$PWD/scripts/fake-gh" KRANG_CODERABBIT_BIN="$PWD/scripts/fake-coderabbit"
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

# The reviews pane reads the saved projects too, at the dashboard's time.
for scene in reviews reviews-pull reviews-branch reviews-review \
  review-about review-diff review-split review-narrow review-since review-note review-post; do
  for theme in dark light; do
    state="$work/state-$scene-$theme"
    mkdir -p "$state"
    cat > "$state/workspace.json" <<JSON
{"version":1,"active":0,"tabs":[{"title":"Reviews","named":true,"tree":{"pane":{"type":"reviews"}}}]}
JSON
    cat > "$state/projects.json" <<JSON
{"list":[{"path":"$HOME/src/demo-api","favourite":true,"opened":3},
{"path":"$HOME/src/tide-times","favourite":false,"opened":2},
{"path":"$HOME/src/ledger-app","favourite":false,"opened":1}]}
JSON
  done
done
