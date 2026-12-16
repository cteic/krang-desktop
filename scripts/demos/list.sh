# Each demo: its name, its theme, the screen it starts from, and what it
# sets. Read by record-demos.sh.

morning="KRANG_NOW=$dashboard_now KRANG_USAGE_NOW=$dashboard_now FAKE_KRANG_LIST=long"
afternoon="KRANG_NOW=$worklog_now KRANG_USAGE_NOW=$worklog_now"
demo hero dark hero $morning
demo projects dark projects $morning
demo dashboard light dashboard-light $morning
demo review dark reviews $morning
demo themes "" themes $morning
demo calendar light calendar-light $afternoon
demo worklog dark worklog-dark $afternoon
demo command dark command $morning KRANG_SELFTEST_PERMIT=allow
demo permission dark permission $morning KRANG_SELFTEST_PERMIT=allow
demo agents dark agents $morning
demo usage dark usage $usage KRANG_NOW=1797336000
demo preview dark preview KRANG_FAKE_DEVICES=android FAKE_SCREEN_AT="$work/screen"
demo touch dark touch KRANG_NPM_BIN="$PWD/scripts/fake-npm" KRANG_NODE_BIN="$PWD/scripts/fake-node"
demo documents light documents $morning
demo find dark find $morning
demo billing dark themes $morning KRANG_KEYCHAIN_SERVICE=ie.cteic.krang-desktop.demo ANTHROPIC_API_KEY=sk-test-0000
demo alerts dark alerts $morning
demo search dark search $morning
fake=$PWD/scripts/fake-plugins
demo plugins dark plugins $morning KRANG_CLAUDE_BIN=$fake/fake-claude KRANG_CODEX_BIN=$fake/fake-codex \
  KRANG_ANTIGRAVITY_BIN=$fake/fake-agy KRANG_QWEN_BIN=$fake/fake-qwen
