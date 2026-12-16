#!/bin/sh
# Measures how much of a chat a handoff brief carries to a model on the
# local Ollama. A made-up chat holds five planted facts: a file, a
# function, a decision, a constraint and a number. The brief goes to each
# model with five questions, and each run is one row of a Markdown table.
#
#   scripts/measure-handoff.sh [out-file]
#
# KRANG_HANDOFF_MODELS  comma-separated Ollama tags (default: two installed here)
# KRANG_HANDOFF_RUNS    runs per model and brief (default: 3)
# KRANG_HANDOFF_SHOW=1  also print each reply
#
# Only the local Ollama is called. The test is tests/handoff_measure.rs.
set -eu

here=$(cd "$(dirname "$0")/.." && pwd)
host=${OLLAMA_HOST:-http://127.0.0.1:11434}
case $host in http://*) ;; *) host="http://$host" ;; esac
if ! curl -fsS -m 5 "$host/api/tags" > /dev/null; then
  echo "Ollama does not answer at $host: start it, then run this again" >&2
  exit 1
fi

cd "$here"
run() {
  cargo test --locked --offline --test handoff_measure -- \
    --ignored --nocapture --test-threads 1 | grep -E '^\| |^(Ok|Err)\('
}
if [ $# -ge 1 ]; then
  run | tee "$1"
else
  run
fi
