# Measurements

- Taken: 2026-12-15 08:18 UTC
- Commit: d3b9663 (docs/baseline-evidence)
- Machine: Apple M2 Max, 96 GB, macOS 26.6.1
- Binary: 23.8 MB

| Measure | Value | How |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 137.5 ms | `KRANG_SELFTEST=first-frame`; runs: 137.8 138.2 136.5 136.1 137.5 |
| Idle memory, a new window | 94 MB | `ps` RSS at 22 s; CPU time 0:00.14 at 12 s, 0:00.14 at 22 s |
| Idle memory, files, chat and terminal | 95 MB | `ps` RSS at 22 s; CPU time 0:00.16 at 12 s, 0:00.16 at 22 s |
| Tabs after a restart | all came back | `KRANG_SELFTEST=tabs` twice on one state folder; left `iced-shell, Planning, terminal`, restored `iced-shell, Planning, terminal` |

Pictures: `new-window`, `chat` and `palette`, each in dark and light.
