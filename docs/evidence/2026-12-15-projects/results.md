# Measurements

- Taken: 2026-12-15 08:29 UTC
- Commit: b4fe146 (feat/project-sidebar)
- Machine: Apple M2 Max, 96 GB, macOS 26.6.1
- Binary: 23.9 MB

| Measure | Value | How |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 141.1 ms | `KRANG_SELFTEST=first-frame`; runs: 185.9 141.1 134.5 144.2 122.3 |
| Idle memory, a new window | 94 MB | `ps` RSS at 22 s; CPU time 0:00.13 at 12 s, 0:00.13 at 22 s |
| Idle memory, files, chat and terminal | 95 MB | `ps` RSS at 22 s; CPU time 0:00.15 at 12 s, 0:00.15 at 22 s |
| Tabs after a restart | all came back | `KRANG_SELFTEST=tabs` twice on one state folder; left `iced-shell, Planning, terminal`, restored `iced-shell, Planning, terminal` |
| Go to another project, request to frame (median / p99) | 5.04 / 6.51 ms | `KRANG_SELFTEST=projects`, 20 switches among 3 projects |
| Each tab's project after a restart | all came back | left `-, demo-api, tide-times, ledger-app`, restored `-, demo-api, tide-times, ledger-app` |

Pictures, each in dark and light: chat new-window palette projects switcher 
