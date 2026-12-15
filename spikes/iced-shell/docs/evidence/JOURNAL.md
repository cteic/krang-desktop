# Development journal

Raw notes for the case study, newest entry last. Each entry says what was
found, decided, measured or got wrong, and when. Measured results and design
opinion are labelled apart. Every figure names the command that produced it.

How to take the same measurements: `scripts/measure-macos.sh <out-dir>`.
Each milestone has a dated folder beside this file.

## 2026-12-15: audit and baseline

Harness and model: Claude Code, Claude Fable 5.2. Base commit `d3b9663` on
`dev`. One human instruction started the session: a product brief naming
seven P0 areas. A second message, 20 minutes in, asked for case study notes
throughout. No other human input so far.

### What exists (read from the code, not from the docs)

| Area | State at `d3b9663` |
| --- | --- |
| Shell | Tabs of tiling panes, saved workspace, layout files, command palette |
| Panes | Terminal, chat, web, files, Markdown editor, usage |
| Chat agents | Claude Code, Codex, Gemini CLI, Qwen Code, Local (Ollama). Each resumes its own session |
| Model choice | Claude and Codex cycle a list. Local list comes from a variable |
| Permissions | Read only or edit per chat. No mode skips an agent's own checks |
| Usage | A ledger of tokens and cost per reply, summed by agent |
| `kd` | A pane tool and MCP server, checked per pane with a secret |
| Tests | 208 unit tests and 12 Local-helper tests, per PR 27's description (not yet rerun here) |

### What is missing against the brief

| Brief item | Gap |
| --- | --- |
| Project navigation | No project exists in the code. A tab is the only grouping |
| Chat-first | A new window opens one terminal |
| Harness discovery | An agent that is not installed fails on the first send. Paths are set only by environment variable |
| Antigravity, OpenCode | No adapter |
| Retry, resume | Stop exists. Retry does not |
| Permission requests | Agents run headless, so a request is refused, not shown |
| Krang Work | No integration |
| Worktrees, handoffs | None |

### Tracker state

Krang Work has three open Krang Desktop issues: CTE-250 (make the iced app
the product, unapproved), CTE-291 (plugin management, deferred) and CTE-229
(sensitive, hidden from this session). None is approved, so none can be
claimed. The work below was asked for directly in the session.

Open pull requests: one, PR 27 (list installed Ollama models), draft, all
ten checks green.

### Baseline, measured

Folder: `2026-12-15-baseline`. Clean release build: 74.8 s wall
(`time cargo build --release --locked`).

| Measure | Value |
| --- | --- |
| Warm start to first frame, median of 5 | 137.5 ms (an earlier run of the same script gave 127.7 ms) |
| Idle memory, a new window | 94 MB |
| Idle memory, files, chat and terminal | 95 MB |
| Idle CPU over 10 s | none measurable: CPU time unchanged |
| Tabs after a restart | all three came back |

Two runs of the script ten minutes apart differ by 10 ms at the median, so
a later change of under about 15 ms is noise, not a result.

### Baseline, observed in the pictures (opinion, not measurement)

- `new-window-dark.png`: a new window is one terminal. Nothing says which
  project it is, and nothing offers a chat.
- `chat-light.png`: in a pane about 460 px wide the status line's path
  runs under the pane controls, and the path is a temp folder clipped at
  the start. The chat's cost line wraps to three lines.
- The rail lists panes by kind only (`Files`, `Chat`, `Terminal`), so two
  chats in one tab look the same.

### Decisions

- Build on the iced app in `spikes/iced-shell`. No framework change.
- Pull requests stay under the repository's 400-line check, so the work
  lands as a stack of small ones.
- The measuring script went in first, before any product change, so every
  later figure has a baseline from the same script.

### Got wrong

- The first version of the script reported the restart check by printing
  the wrong lines of the self-test output. Fixed before the baseline was
  committed. The figures in `results.md` are from the corrected run.
