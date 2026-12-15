# Measurements

- Taken: 2026-12-15 13:12 UTC
- Commit: 28d3f4c (feat/handoff-control)
- Machine: Apple M2 Max, 96 GB, macOS 26.6.1
- Binary: 27.3 MB

| Measure | Value | How |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 309.7 ms | `KRANG_SELFTEST=first-frame`; runs: 305.0 375.3 309.7 340.3 282.0 |
| Idle memory, a new window | 94 MB | `ps` RSS at 22 s; CPU time 0:00.20 at 12 s, 0:00.21 at 22 s |
| Idle memory, files, chat and terminal | 69 MB | `ps` RSS at 22 s; CPU time 0:00.19 at 12 s, 0:00.19 at 22 s |
| Tabs after a restart | all came back | `KRANG_SELFTEST=tabs` twice on one state folder; left `iced-shell, Planning, terminal`, restored `iced-shell, Planning, terminal` |
| Go to another project, request to frame (median / p99) | 3.42 / 12.30 ms | `KRANG_SELFTEST=projects`, 20 switches among 3 projects |
| Each tab's project after a restart | all came back | left `-, demo-api, tide-times, ledger-app`, restored `-, demo-api, tide-times, ledger-app` |
| New chat, Send to first agent event, median of 5 | 97.8 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 104.8 94.8 97.8 127.8 95.1 |
| New chat, Send to end of turn, median of 5 | 97.8 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 104.9 94.9 97.8 127.8 95.1 |
| Chat after a restart | all came back | the second run on one state folder; left 4 items, restored 4, session id kept: true |
| Resumed chat, Send to first agent event, median of 5 | 53.3 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; the same session each time; runs: 50.7 53.3 70.7 75.8 46.5 |
| Resumed chat, Send to end of turn, median of 5 | 63.1 ms | `KRANG_SELFTEST=session` with `scripts/fake-agent`: the app's own overhead, not a provider; runs: 50.7 53.4 70.8 75.8 63.1 |

Pictures, each in dark and light: chat new-window palette projects switcher 
