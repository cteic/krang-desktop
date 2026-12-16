# Measurements

- Taken: 2026-12-15 19:57 UTC
- Commit: 0a40e25 (local/next)
- Machine: Apple M2 Max, 96 GB, macOS 26.6.1
- Binary: 29.5 MB

| Measure | Value | How |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 112.7 ms | `KRANG_SELFTEST=first-frame`; runs: 114.0 108.5 112.7 112.8 107.6 |
| Idle memory, a new window | 90 MB | `ps` RSS at 22 s; CPU time 0:00.12 at 12 s, 0:00.12 at 22 s |
| Idle memory, files, chat and terminal | 100 MB | `ps` RSS at 22 s; CPU time 0:00.14 at 12 s, 0:00.14 at 22 s |
| Tabs after a restart | all came back | `KRANG_SELFTEST=tabs` twice on one state folder; left `integrate, Planning, terminal`, restored `integrate, Planning, terminal` |
| Go to another project, request to frame (median / p99) | 5.55 / 9.70 ms | `KRANG_SELFTEST=projects`, 20 switches among 3 projects |
| Each tab's project after a restart | all came back | left `-, demo-api, tide-times, ledger-app`, restored `-, demo-api, tide-times, ledger-app` |
| New chat, Send to first agent event, median of 5 | 55.7 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 61.4 39.5 55.7 61.3 52.5 |
| New chat, Send to end of turn, median of 5 | 55.7 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 61.4 39.5 55.7 61.3 52.5 |
| Chat after a restart | all came back | the second run on one state folder; left 4 items, restored 4, session id kept: true |
| Resumed chat, Send to first agent event, median of 5 | 28.3 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; the same session each time; runs: 36.0 26.9 27.2 28.3 35.0 |
| Resumed chat, Send to end of turn, median of 5 | 28.3 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 36.1 26.9 27.2 28.3 35.0 |

Pictures, each in dark and light: chat new-window palette projects switcher 
