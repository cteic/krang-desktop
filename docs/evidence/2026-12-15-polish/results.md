# Measurements

- Taken: 2026-12-15 08:49 UTC
- Commit: 51e1f20 (docs/evidence-daily-driver)
- Machine: Apple M2 Max, 96 GB, macOS 26.6.1
- Binary: 24.2 MB

| Measure | Value | How |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 132.9 ms | `KRANG_SELFTEST=first-frame`; runs: 125.1 131.4 141.7 133.1 132.9 |
| Idle memory, a new window | 90 MB | `ps` RSS at 22 s; CPU time 0:00.14 at 12 s, 0:00.14 at 22 s |
| Idle memory, files, chat and terminal | 95 MB | `ps` RSS at 22 s; CPU time 0:00.16 at 12 s, 0:00.16 at 22 s |
| Tabs after a restart | all came back | `KRANG_SELFTEST=tabs` twice on one state folder; left `iced-shell, Planning, terminal`, restored `iced-shell, Planning, terminal` |
| Go to another project, request to frame (median / p99) | 8.26 / 24.06 ms | `KRANG_SELFTEST=projects`, 20 switches among 3 projects |
| Each tab's project after a restart | all came back | left `-, demo-api, tide-times, ledger-app`, restored `-, demo-api, tide-times, ledger-app` |

Pictures, each in dark and light: chat new-window palette projects switcher 
