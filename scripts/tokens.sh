#!/bin/sh
# Regenerates src/style/foundry_tokens.rs from design/themes.json with the
# @cteic/tokens CLI. Commit both files, so cargo build needs no Node.
#
#   scripts/tokens.sh           write the file, exit 1 on a WCAG AA miss
#   scripts/tokens.sh --check   write nothing, exit 1 when the file is stale
#
# TOKENS_CLI picks another build of the CLI, such as a local checkout:
#   TOKENS_CLI="node ../tokens/dist/cli.js" scripts/tokens.sh
set -eu
cd "$(dirname "$0")/.."

cli=${TOKENS_CLI:-npx --yes @cteic/tokens}
# shellcheck disable=SC2086
exec $cli rust --themes design/themes.json --out src/style/foundry_tokens.rs --strict "$@"
