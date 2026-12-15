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

## 2026-12-15: projects

Three stacked changes: a saved list of projects, a switcher on
Cmd+Shift+O, and a rail that groups tabs under their project.

### Decisions

- A project is a folder, named by its path. No project file is written
  into the folder, so opening a project never changes a repository.
- The switcher offers known projects first, then git repositories found
  directly inside `~/src`. This avoided a native folder dialog, which
  would have been the first new dependency.
- Opening a project that has no tab makes one with a chat in the
  project's folder. This is the first step towards a chat-first window.
- Opening a project never closes or replaces a tab.

### Measured, same script as the baseline

Folder: `2026-12-15-projects`.

| Measure | Baseline | With projects | Reading |
| --- | --- | --- | --- |
| Warm start to first frame, median of 5 | 137.5 ms | 141.1 ms | inside the 15 ms noise band: no change shown |
| Idle memory, a new window | 94 MB | 94 MB | no change |
| Idle memory, files, chat and terminal | 95 MB | 95 MB | no change |
| Go to another project, request to frame (median / p99) | not possible | 5.04 / 6.51 ms | 20 switches among 3 projects |
| Each tab's project after a restart | not applicable | 4 of 4 came back | two runs on one state folder |

The switch time is from the request to the second redraw after it, the
same probe the files pane uses. It is the app's own time to draw the other
project, not the time for pixels to reach the display. An earlier run of
the same scenario by hand gave a median of 2.3 ms, so the figure moves
with what else the machine is doing.

No baseline exists for "time to switch project", because the baseline had
no projects. The honest comparison is against doing it by hand: find the
right tab among unnamed ones. That was not timed.

### Observed in the pictures (opinion)

- `projects-dark.png`: the rail now answers "which project is this" at a
  glance. The star is quiet enough to ignore.
- A new project's chat is an empty pane with a composer at the bottom.
  It needs an empty state that says which agent and folder it is on.
- The chat's status line now shows `~/src/...` instead of the full path.

### Got wrong

- The first cut of the rail and switcher was one change of 612 lines. The
  repository's check allows 400. It was split into two after the fact,
  which cost about ten minutes and a second build.
- The first self-test toggled the favourite on every run, so a second run
  removed the star the first had set. It now only adds one.

## 2026-12-15: which harnesses this Mac has

Checked with `command -v` and each tool's `--version`. No model was asked
anything except the one Antigravity turn below.

| Harness | Installed | Version |
| --- | --- | --- |
| Claude Code (`claude`) | yes | 2.1.347 |
| Codex (`codex`) | yes | 0.175.0 |
| Antigravity CLI (`agy`) | yes | 1.5.31 |
| Ollama (`ollama`) | yes | 0.32.15, six models pulled |
| Gemini CLI (`gemini`) | no | |
| Qwen Code (`qwen`) | no | |
| OpenCode (`opencode`) | no | |

Finding: two of the app's five chat agents (Gemini, Qwen Code) cannot run
on the machine the app is built for, and the one Google harness that is
installed has no adapter. The agent button still cycles through both
missing agents, and a send to one fails with "was not found".

### Antigravity CLI, verified

Read from `agy --help`, then one turn in an empty folder:
`agy --output-format stream-json --mode plan --print-timeout 90s -p='Reply with the single word ok.'`

| Question | Answer | Source |
| --- | --- | --- |
| Headless mode | `-p` / `--print` | help |
| Stream format | NDJSON with `event` of `init`, `step_update`, `result` | the turn: 19 lines |
| Session id | `conversation_id` on `init`; resume with `--conversation <id>` | the turn, help |
| Modes | `plan`, `accept-edits`, `auto` | help |
| Model choice | `--model <id>`; `agy models` lists 20 ids | help, command |
| Tokens | input, output and thinking tokens on `result.usage`. No price | the turn |
| Quota | `agy usage` prints weekly and five-hour limits remaining, with reset times. `--json` exists | command |
| MCP | `agy mcp add`, saved in its settings. No per-run flag | help |

Got wrong, first try: `agy -p --output-format stream-json ...` with the
prompt on standard input. The CLI took `--output-format` as the prompt and
exited 2 with a clear message. The prompt has to be joined to the flag as
`-p='...'`. Every other adapter in the app sends the prompt on standard
input, so this one needs its own path.

Observed, one run, so indicative only: in `plan` mode the model answered a
one-word request by writing an implementation plan file under
`~/.gemini/antigravity-cli/brain/` and asking for approval. The turn took
12.5 s and 27,871 tokens. Read only for Antigravity therefore behaves as
"plan", not as "answer without editing". No other read-only mode exists.

Not verified: what a failed turn or a refused permission looks like in the
stream. The adapter's handling of those two is written from the shape of
the successful events and is a guess until a real failure is captured.
