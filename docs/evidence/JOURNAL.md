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

## 2026-12-15: chat first, and finding the installed agents

Measured on the `feat/harness-discovery` build. Full table and pictures:
`2026-12-15-chat-first/`.

| Measure | Baseline | This build |
| --- | --- | --- |
| Warm start to first frame, median of 5 | 137.5 ms | 123.2 ms |
| Idle memory, a new window | 94 MB | 90 MB |
| Idle memory, files, chat and terminal | 95 MB | 96 MB |
| Go to another project, median / p99 | not in the build | 6.02 / 12.40 ms |

The start time moved by less than the 15 ms spread between runs of one
build, so this is "no slower", not "faster". A new window now opens a chat
where it opened a terminal. A chat starts no shell, which is the likely
reason the new window holds 4 MB less. Not verified by profiling.

Decided alone, reversible: a new window opens a chat on the first installed
agent in the order Claude Code, Codex, Antigravity, Gemini, Qwen Code,
Local. `KRANG_START=terminal` restores the old start. Cmd+N opens a chat
and Cmd+T a terminal.

## 2026-12-15: Krang Work in the app

Three changes: a reader (`src/work`), a pane that lists issues, and a
button that starts a chat on a ready issue.

How the app reads the tracker: it runs `krang issue ls --json` and parses
the answer. It does not open the tracker's files. Development and every
picture used a made-up store, first a scratch folder through
`KRANG_WORK_DIR`, then `scripts/fake-krang`. The real store was never read
through the command line during this work, because the lab's privacy rule
says a hosted model reaches it only through the filtered connector.

Rules the code holds, each with a unit test:

| Rule | Where |
| --- | --- |
| An issue starts only when approved, unclaimed and waiting on nothing open | `work::readiness` |
| A sensitive issue is offered only to agents whose model runs on this Mac | `work::agents_for` |
| An issue with no sensitivity set counts as sensitive | `work::parse` |
| A chat opened on a sensitive issue cannot switch to a hosted agent | `ChatPane::keep_local` |
| The window checks the agent again when the button is pressed | `App::work` |

Decided alone, to confirm with the owner: the app has no approve or accept
button. It prints the command for each. The issue's brief is typed into the
chat and not sent, and the chat starts read only.

Got wrong: the pane came to 522 changed lines against a limit of 400. It
was split after the fact into a list PR and a start PR. The same happened
to the sidebar earlier. Lesson for the write-up: size the slice before
writing it, not after.

## 2026-12-15: the look of a chat

Asked for by the owner part way through: "as polished as Claude Desktop or
ChatGPT". Before: `2026-12-15-chat-first/chat-dark.png`. After:
`2026-12-15-polish/chat-wide-dark.png` and `chat-empty-dark.png`.

| Change | Kind of evidence |
| --- | --- |
| Code blocks take syntax colours and a Copy button | picture; contrast test at 4.5:1 |
| The person's message is a bubble, a reply runs full width with Copy | picture; a design judgement |
| Message box, agent, model, permission and Send share one card | picture; a design judgement |
| An empty chat names its agent, folder and what the agent may do | picture |
| Retry after a failed or stopped turn | unit test |
| A usage limit, a sign-in failure and a busy provider each get one plain line | unit test on four real-shaped messages |
| The rail names each chat by issue or agent and marks running and failed | picture |

Measured on the finished build (`2026-12-15-polish/results.md`): first
frame 132.9 ms, idle 90 MB and 95 MB, project switch 8.26 / 24.06 ms. The
switch p99 doubled against the earlier 12.40 ms. With 20 switches the p99
is the single slowest one, so this may be noise. Not investigated yet.

The limit advice reads the agent's own error text. The app shows no quota
figure of its own. Only Antigravity was found to print remaining quota
(`agy usage`), and that is not wired in yet.

## 2026-12-15: checking the look by machine

The owner asked whether iced has a visual regression framework and said
the UI must be properly tested.

Found: iced publishes a test crate, `iced_test`, with a simulator and
picture snapshots. It is not among this project's dependencies and was not
tried, so nothing here claims it fits. This app's window also holds
native web views and a vendored copy of two iced crates, which a headless
simulator may not cover. Unverified either way.

Done instead, with what the app already has: the app can draw its own
window to a file. `scripts/visual-check.sh` draws six screens in dark and
light with made-up data and compares each with a kept picture.

| Check | Result |
| --- | --- |
| Same build, two runs in a row, 12 pictures | 0.000% of pixels differ on all 12 |
| Two different screens compared | 9.4% differ, the check fails |
| First attempt at the palette scene | wrong: the picture was taken before the palette opened, and was byte-for-byte the empty chat. Caught by the two files having the same size |

Limits: typed text in a message box is not in the app's own picture. The
CI step reports and does not block, because the runner's drawing has not
been compared with a developer's Mac.

## 2026-12-15: where a person stepped in

| When | What the owner said | Effect |
| --- | --- | --- |
| After the first PRs | A case study is needed: keep pictures, numbers and notes | This journal and the dated folders |
| During the Krang Work reader | Make it as polished as Claude Desktop or ChatGPT | The chat look work above |
| During the evidence run | The UI must be properly tested | The visual check |

One tool action was refused during the session: a force push meant to
tidy a branch that held evidence files. The branch was fixed with a second
commit and the evidence moved to its own branch. No history was rewritten.

## 2026-12-15: where session worktrees go

The owner decided every session that may edit files gets its own
worktree, said sibling worktree folders clutter the source folder, and
asked for the layout to be researched. The owner leaned to nesting.

Compared three layouts in `docs/worktree-layout.md`: nested
(`<project>/main` with `<project>/worktrees/<task>`), a bare repository
with every branch beside it, and a central hidden folder.

Measured with git 2.54.0 on made-up repositories in a scratch folder:

| Check | Result |
| --- | --- |
| Move a flat checkout into `<project>/main` | Its worktrees fail with `not a git repository` until `git worktree repair` runs in the moved checkout |
| `git worktree move` of each old worktree | The list shows the new path at once |
| Rename the whole project folder | Plain `repair` does nothing. `repair <each worktree path>` fixes it |
| `git worktree remove` with an untracked file | Refused |
| `git worktree remove`, clean, one commit pushed and merged nowhere | Removed, exit 0, branch kept, nothing said |
| Bare clone | No fetch refspec, so no `origin/HEAD`. Repair needs `--git-dir` |
| Cargo in a nested worktree | Own workspace root and `target`. A `Cargo.toml` in `<project>` breaks it |

Decision recommended: nested, as the owner leaned. A project still laid
out flat gets its worktrees in `~/.krang-worktrees/<project>/<task>`
until the owner migrates it. The app never moves a checkout.

The fifth row is why `src/shell/worktree.rs` checks for unpushed commits
itself and has no force option. Not verified: any editor, Spotlight, Time
Machine, `node_modules` lookup, submodules. The module is tested against
temporary repositories and is not called by the window yet. No real
repository was moved.

## 2026-12-15: what the agents say when they are refused or fail

Real turns in a scratch repo of two made-up files, with the argument
lists the adapters build. Raw output stayed out of the repository. The
tests hold cut-down lines with made-up paths and ids. "Run" means a real
turn showed it. "Help" means the CLI's own help text.

### Claude Code 2.1.347

| Question | Answer | Source |
| --- | --- | --- |
| Read only, asked to edit | No tool call is tried and no event marks it. The model says plan mode blocks edits, and writes a plan file under its own folder in the home directory | Run |
| Read only and the shell | Plan mode still ran a read-only shell command | Run, once |
| Edit, file edit | `tool_use` Edit, then a tool result with `permission_decision` `accept`, source `config` | Run |
| Edit, shell command the mode does not allow | Its own event: `system` / `permission_denied` with `tool_name` and `tool_use_id`. The result repeats it under `permission_denials` with the full input | Run |
| Unknown model | An `assistant` line marked `is_api_error_message`, then a result with `is_error` true and `subtype` still `success`. Exit code 1 | Run, no tokens |
| Unknown session id | Result `error_during_execution`: "No conversation found with session ID: ..." | Run, no tokens |
| Allowance | A `rate_limit_event` line after each reply: `utilization`, `resetsAt` and `status` for a five-hour and a seven-day window | Run |
| Answering a request | `--permission-prompt-tool` with an MCP tool. One allow and one deny both obeyed | Run |

### Codex 0.175.0

| Question | Answer | Source |
| --- | --- | --- |
| Read only, asked to edit | No event on standard output for the rejected patch. One log line on standard error: "error=patch rejected: writing is blocked by read-only sandbox" | Run |
| Read only, shell command that writes | No event and no log line. Only the model's words: "failed with Operation not permitted" | Run |
| Edit, file edit | `file_change` item, started then completed, with the path and `kind` | Run |
| Unknown model | A top-level `error` line and `turn.failed`, same words: "The '...' model is not supported when using Codex with a ChatGPT account." Exit code 1 | Run |
| Unknown session id | Nothing on standard output. Standard error: "no rollout found for thread id ...". Exit code 1 | Run |
| Allowance | `codex exec --json` prints none, and `codex --help` lists no command for it | Run, help |
| Answering a request | Not in `codex exec`. The experimental `app-server` has approval requests and `account/rateLimits/read` | Its generated schema, not run |

### Antigravity CLI 1.5.31

| Question | Answer | Source |
| --- | --- | --- |
| Read only, asked to edit | The `edit_file` step ends in state `ERROR` with `tool_info.error.message`: "permission check failed for write_file ...". The result has `denied_actions` | Run |
| Edit, file edit | `edit_file` step, `ACTIVE` then `DONE` | Run |
| Edit, shell command | Refused, yet the `run_command` step ends in `DONE` like one that ran. Only `denied_actions` on the result says it did not. The file was not made | Run |
| After any refusal | The result is `SUCCESS` with an empty `response`, and the exit code is 0. The model writes nothing | Run, twice |
| Unknown model | One `result` line, status `ERROR`, with `error`: "invalid model selection ..." and the list of models. Exit code 1 | Run, no tokens |
| Unknown conversation id | Status `ERROR`, `error`: `conversation "..." not found`. Exit code 1 | Run, no tokens |
| Allowance and models | `agy usage --json` gives `remaining_fraction` and `reset_time` per limit. `agy models` prints an id, a tab and a label on each of 20 lines | Commands |
| Answering a request | `agy acp` sends `session/request_permission` with `allow` and `deny`. A deny was obeyed | Run |

### What changed in the code

- A refusal is its own transcript line, "Not allowed", for all three.
  Codex's comes from standard error through `codex::refusals`, which the
  window does not call yet.
- The Antigravity adapter read a refusal from a field that does not
  exist, so a refused turn showed a tool step and then nothing.
- Claude Code's unknown-model message was shown as a reply and then again
  as a failure. It is now one failure.
- Two phrases were added to the failure reader, for the unknown-model
  messages of Claude Code and Codex, which matched nothing before. All
  three captured messages are in its test.
- `src/chat/quota.rs` reads `agy usage --json`, `agy models` and Claude
  Code's `rate_limit_event`. Nothing shows them yet.
- `docs/permission-requests.md` has the design for Allow once and Deny.

### Got wrong, first try

- The outside-the-folder test for Codex wrote its file. The scratch repo
  sat under the temporary folder, which the workspace-write sandbox lets
  an agent write to. A write in read-only mode gave the refusal instead.
- The first permission prompt test asked Claude Code to run `touch`. Edit
  mode allows it, so the prompt tool was never called. A `python3`
  one-liner was.
- A new transcript test counted seven items where there were six.

### Not verified

- A real usage limit, on purpose. The limit phrases are still typical
  text, not captured text.
- What `utilization` counts. The stream gives a number and no unit.
- Whether Codex's `cached_input_tokens` is already inside `input_tokens`.
  The adapter adds the two. In all three turns the cached count was the
  smaller one, which fits either reading.
- Why a plan-mode turn asked for `haiku` reported its tokens against a
  Sonnet model. Seen once.
- An Antigravity tool error that is not a refusal, and an allow through
  `agy acp`.
- A failed run that also writes to standard error shows a second failure
  line under the first. Claude Code and Antigravity both did this for an
  unknown model. That is in the transcript's exit handling, which this
  work did not touch.

### Real turns spent

| Provider | Turns that reached a model | Failed starts, no tokens | Reported by the CLI |
| --- | --- | --- | --- |
| Claude Code | 4 | 2 | $0.16 in total, of which $0.14 was the plan-mode turn |
| Codex | 3 | 2 | 350,707 input tokens, 293,693 of them cached, and 514 output tokens. No price |
| Antigravity | 3, one through `agy acp` | 2 | 44,410 input and 1,900 output tokens. No price |

## 2026-12-15: keeping conversations after a pane closes

Found: a chat lived only in its pane. `workspace.json` held the transcript
of open panes, so closing a chat pane lost the conversation.

Built: the storage half of a history, `src/shell/history.rs`. One JSON
file per conversation under `chats/`, an index beside them, delete to a
trash folder, search over titles and then over what was said. It is not
wired into the window yet, so nothing here has been seen on screen.

Decided:

| Question | Decision | Why |
| --- | --- | --- |
| One file or one per conversation | One per conversation, plus an index | A bad file costs one conversation, and the list reads one file |
| When is the index stale | Each row keeps its file's size and time written | Only new or changed files are read again |
| A chat closed mid-reply | Saved as stopped, with the partial reply | The same rule the workspace uses for a restart mid-run |
| Delete | Move to `chats/trash` | A slip loses nothing. Emptying the trash is a separate call |
| Search | Plain substring, any case | Simple and correct first. No search index to go stale |
| Sidebar headings | Today and Yesterday by calendar day, then the last 7 and 30 days | A calendar week would be empty every Monday |

Measured, 1,000 made-up conversations of 20 messages, 13.8 MB in all, on
this Mac while other builds were running (load average above 100), so
treat the figures as upper bounds. Three runs each.

| Call | Release build | Debug build |
| --- | --- | --- |
| List, index in place | 4.3 to 6.2 ms | 18.4 ms |
| List, index missing, built from the files | 28.9 to 57.6 ms | 82.1 ms |
| Search, words in no conversation (reads every file) | 53.0 to 76.4 ms | 337.0 ms |
| Search, words in 11 titles (reads the other 989 files) | 40.5 to 82.4 ms | 395.0 ms |
| Save one more conversation | 5.4 to 8.6 ms | 30.7 ms |

Debug figures: `cargo test --lib -- --ignored --nocapture a_thousand`, one
run. Release figures: the same steps through the public functions in a
temporary test file that was not kept, because the crate's unit tests do
not build with `--release` (errors in `src/app/scroll.rs`, not looked
into).

Got wrong on the way: three test expectations, not the code. One assumed
a clock 13 hours ahead still put "11 hours ago" in yesterday. The tests
caught a real gap too: a file with no title listed with an empty title,
and now takes one from its first message.

Not verified: search and listing on a slow or network disk, more than
1,000 conversations, and two windows saving at the same moment. Two saves
inside one window take turns. Two windows each mend the index from the
files, which is not tested.

## 2026-12-15: iced's own test crate, tried

The entry above left `iced_test` untried. It is now a dev-dependency at
0.14.0 and it works with this app. Adding it put two packages in the lock
file: `iced_test` and `iced_selector`.

What it is: a `Simulator` lays one view out with no window, finds a widget
by its exact text, clicks its middle and hands back the messages the click
sent. It can also draw the view to a picture. An `Emulator` runs a whole
program with its tasks. That one was not tried: this app builds its program
inside `app::run` and does not hand it out.

| Question | Answer | How it was checked |
| --- | --- | --- |
| Does it build with the vendored `iced_winit` and `iced_graphics`? | Yes | `cargo test`: 233 passed, 2 ignored |
| Can a pane be tested without the window? | Yes: 7 tests on the work pane, 3 on the usage pane | each clicks or finds text in `WorkPane::view` or `UsagePane::view` |
| Can the whole window be laid out? | Yes, from a module under `app`, which may call `App::boot`, `update` and `view` | one ignored test clicks Add pane and finds the palette's commands |
| Why is that test ignored? | Starting the app opens the `kd` socket in the state folder, and a test cannot name another folder without changing the process environment | read in `App::boot` |
| Are its pictures the same from run to run? | Yes on this Mac: the same bytes in 7 runs with the wgpu renderer and 3 with tiny-skia | `Snapshot::matches_image` |
| Are they the same on the CI runner? | Unverified | the picture test is ignored for that reason |

Limits found by reading its source. A picture is compared byte for byte,
with no leeway. A missing picture is written and counted as a pass, so the
test here fails when a new file appears. The file name carries the
renderer, so a runner with no GPU would look for a tiny-skia picture that
is not kept. Native web views are not widgets and never appear. Tasks do
not run in a `Simulator`, so a reply from an agent or the tracker has to be
given to `update` by hand.

The visual check grew from six scenes to nine, and its limit went from
0.5% to 0.05% of pixels.

| Check | Result |
| --- | --- |
| 18 pictures, two runs in a row after `--update` | 0.000% on all 18, both runs |
| The list of projects, tried as a tenth scene | 0.002% on 3 of 4 pictures: the text cursor. Dropped |
| First try at the projects scene | 0.17% to 0.30%, and it passed the old 0.5% limit. The temp folder's random name was on screen, because macOS spells that folder two ways and the app only shortens a path under the home folder when the spelling matches |
| `--update` with the pointer over the window | one kept picture changed: a row was drawn as hovered. Not kept |
| `--update`, the chat with turns, light | 22 pixels changed: the text cursor. Not kept |

Session timing, with `KRANG_SELFTEST=session` and the stand-in agent. These
are the app's own overhead plus the start of a shell script. They say
nothing about a provider. The machine was busy with other builds, at a
load average over 300, so the spread is wide.

| Measure | Median of 5 | Runs |
| --- | --- | --- |
| New chat, Send to first agent event | 58.5 ms | 50.4 57.7 72.4 58.5 86.1 |
| Resumed chat, Send to first agent event | 58.4 ms | 50.2 101.4 54.8 88.5 58.4 |
| Chat after a restart | 4 of 4 items back, session id kept, the same session resumed 5 times | |

The stand-in prints its whole reply at once, so Send to the end of the turn
is the same figure. The test looks at the chat once a millisecond.

Not done: a timing against a real provider, and any simulator test of the
chat pane. An existing test, `vault::index::tests::a_walk_stops_at_its_limits`,
failed once in five full runs and passed alone. Not looked into.
## 2026-12-15: notifications, and giving an agent files and pictures

Two modules with tests, `src/shell/notify.rs` and `src/chat/attach.rs`.
Neither is called from the window yet. Everything below was run on this
Mac, macOS 26.6.1, unless a line says it was not.

### Which notification route works

Tried with small scratch programs, then with the app's own `send`
function built into scratch bundles. The scratch bundles used their own
made-up bundle ids, not the app's, so the app's first question to the
owner is still unasked.

| Tried | What came back |
| --- | --- |
| Notification centre (`UNUserNotificationCenter`) from a bare binary | The process dies with an exception: no bundle. `send` checks for a bundle first |
| The same from a bundle as `scripts/bundle-macos.sh` left it (the linker's signature only, `Info.plist` not bound) | Refused at once, error 1 of `UNErrorDomain`. Permission stays undecided, and nothing is asked |
| The same from a bundle signed with `codesign --sign -`, kept under the scratch folder in `/private/tmp` | Refused at once: "Notifications are not allowed for this application" |
| The same signed bundle under the home folder | The request waits for an answer. macOS is asking the person |
| The old `NSUserNotification` | Delivered count 0, bare and bundled. Dropped |
| `osascript -e 'display notification ...'` | Exit 0 in 0.27 s. No permission was asked of the caller |

Decided: an app bundle uses the notification centre, a bare binary uses
`osascript`. `scripts/bundle-macos.sh` now signs the bundle, checked with
`codesign -dv`: `flags=0x2(adhoc)`, `Info.plist entries=9`. A bundle that
macOS will not let ask falls back to `osascript`. A person's "no" does not.

What a person must click once: Allow, on the question macOS shows at the
first note from Krang Shell.

Got wrong first: all the early tries ran from the scratch folder and were
refused, which looked like "a bundle signed without an identity cannot
ask". The same bundle under the home folder could. The place mattered.

Found on the way: a question nobody answered left the permission at
"denied" by the next run, about 30 seconds later, with nobody at the
keyboard. Whether a person who is present gets longer is unverified. So a
missed question means a trip to System Settings, and the README says so.
The decision is kept by bundle id: it held after the bundle was rebuilt
and signed again.

Unverified: nobody saw the screen. No banner was confirmed by eye, by
either route, nor the sender name `osascript` shows (widely reported as Script
Editor, not checked here). The "Allow" path was never taken, so a granted post is
untested: only refused, undecided and denied were seen. The notification
centre shows no banner for the app in front unless the app asks for one,
which `send` does not do, so a note for a chat in another tab while the
window has the keyboard may go straight to the list.

### How each agent takes a file and a picture

One question per turn, with a made-up text file ("The harbour code is
MARLIN-42.") and this repo's own `tests/visual/work-list-light.png` (which
issue is under "In review": DEMO-7). A turn counted when both answers were
right and the agent's own tool lines showed how it got them.

| Agent | Text file | Picture | Outside the chat's folder |
| --- | --- | --- | --- |
| Claude Code 2.1.347 (haiku) | Path in the prompt, read with its Read tool: right | The same: right | Right with `--add-dir`, and also without it in read-only mode |
| Codex 0.175.0 | Path in the prompt, read with `cat`: right | `--image <file>`: right, on a first turn and on `exec resume` | Right by full path in the read-only sandbox |
| Antigravity 1.5.31 | Path in the prompt, `read_file`: right | The same: right | Right with `--add-dir` |
| Qwen Code 0.30.1 on the local Ollama | Path in the prompt: no answer. Two turns printed their first line and nothing more, stopped after 16 minutes and after 270 seconds. The Mac's load average was over 600 at the time, so this says nothing either way | Not tried. Refused in code | Not tried |
| Local helper | The app puts the file's words in the prompt. No turn run: unit test only | Refused in code | Not relevant: the app reads the file |
| Gemini CLI | Not installed here. Path route written, not tried | Refused in code | Not tried |

Not tried: Claude Code's `--input-format stream-json` with picture blocks
(its help lists the flag), since the path route worked. Qwen Code's and
Gemini's `@path` form. Any file that is neither text nor one of the four
picture formats, such as a PDF: an agent with tools is given its path.

Got wrong first: Codex's `--image` takes every word up to the next flag,
so placed last it would take the `-` that means "prompt on standard
input". It goes straight after `--json`, where a flag always follows.

Real turns spent: Claude Code 3, Codex 2, Antigravity 2, Qwen Code 2 on the local model, neither finished,
Local 0. No figure for cost: only what each CLI printed was read.

Pasted pictures are kept under `attachments` in the state folder. An
agent needs the file only while its turn runs, but a retry after a failed
turn needs it again. Suggested: prune at start-up what is older than 30
days. `prune` exists and nothing calls it.
## 2026-12-15: the terminal engine, and opening a file from the terminal

The owner asked whether the terminal should use Ghostty's package in place
of its own, and for a Markdown file named in the terminal to open rendered
in the app.

Compared `alacritty_terminal` 0.26.0 with `libghostty-vt` in
`docs/terminal-engine.md`. Recommendation: adopt later, not now.

| Check | Result |
| --- | --- |
| `libghostty-vt` tags on GitHub | `vt-1.0.0` on 6 November 2026, `vt-1.1.0` on 10 December 2026 |
| Its packaging document | Semantic versioning, an ABI check in CI, Zig 0.17 to build from source |
| Official Rust crate | None. Three community crates, the newest release on `vt-1.0.1` |
| Scratch build of `ghostty-vt` 0.9.0 on this Mac, no Zig | 31 s cold, a prebuilt library downloaded and checked by sha256 |
| Fed it OSC 7, OSC 8, a joined emoji and a Kitty keyboard push | All read back as expected, exit 0 |
| `KRANG_SELFTEST=terminal-latency`, debug build | 60 of 60 keys echoed, 18.3 ms median to echo |

What the current engine lacks, read from the code: OSC 7, OSC 133, images,
a Kitty keyboard encoder, IME, joined emoji and combining marks.

Why not now: nothing asked for today needs a new engine. The move costs
about 6 to 9 days by estimate, the C ABI is 39 days old, and no Rust crate
both tracks the newest release and supports Linux at run time.

`src/shell/paths.rs` finds file paths in a line of terminal or chat text,
checks that the file exists, and says where to open it: Markdown rendered
in the editor pane, other text in the editor, a folder in the files pane,
the rest with the system. It is tested against made-up compiler, test
runner, `git`, `ls` and `grep` lines. The window does not call it yet.

Not verified: Ghostty's speed and memory in this app, its render state API,
a Linux build with Zig, the effect on the macOS CI job, the day estimates,
and the 1.0 announcement itself, which was found only in press reports.
## 2026-12-15: Qwen Code and OpenCode on local models

Installed with npm, no sudo:
`npm install -g @qwen-code/qwen-code@latest opencode-ai@latest`.
`qwen --version` prints 0.30.1 and `opencode --version` prints 1.19.6. npm
skipped both packages' install scripts and both programs still run.

Settings written, no secrets in either:

| File | What was added |
| --- | --- |
| `~/.qwen/settings.json` | `modelProviders.openai` with three Ollama models at `http://127.0.0.1:11434/v1`, `env.OLLAMA_API_KEY = "ollama"` as the placeholder key, `security.auth.selectedType = "openai"`, `model.name = "qwen3.5:9b-q8_0"`. The keys already there were kept |
| `~/.config/opencode/opencode.json` | New file. A provider `ollama` on `@ai-sdk/openai-compatible` at the same URL with the same three models, `model` and `small_model` set to `ollama/qwen3.5:9b-q8_0`, `enabled_providers: ["ollama"]`, `share: "disabled"`, `autoupdate: false`, `permission: { bash: "ask", webfetch: "ask" }` |

Every turn below ran in a made-up two-file repo with the model
`qwen3.5:9b-q8_0`. The turns that finished ran against a second Ollama
server started for the test on port 11435, for the reason under "Got
wrong".

### OpenCode, verified

| Question | Answer | Source |
| --- | --- | --- |
| Headless mode | `opencode run`, prompt on standard input | help, five turns |
| Stream format | `--format json`: NDJSON with `type` of `step_start`, `tool_use`, `text`, `step_finish`, `error` | the turns |
| Text | One `text` line for each finished block. No pieces | the turns |
| Session id | `sessionID` on every line; resume with `--session <id>` | a second turn named the file the first one read |
| Modes | `--agent plan` and `--agent build` | help, `opencode agent list` |
| Model choice | `--model provider/model`; `opencode models` lists them | help, command |
| Tokens | On each `step_finish`: input, output, reasoning, cache. `cost` was 0 | the turns |
| Default with no config | `opencode models` listed only its maker's hosted models | command, before the config was written |
| With the config | `opencode models` listed only the three `ollama/` models | command |
| Shell in `build` | With no permission rule the shell ran unasked. With `bash: "ask"` it was refused: `permission requested: bash (git status --short); auto-rejecting` on standard error and a `tool_use` line with `status: "error"`. Exit code 0 | two turns |
| Unknown model | One `error` line, `Unexpected server error. Check server logs for details.`, exit code 1 | one run |
| Unknown session | Nothing on standard output, `Error: Session not found` on standard error, exit code 1 | one run |
| Prompt size | 21,425 input tokens for a one-line question. This Mac's 63 skills are listed in it | the turn |

### Qwen Code, verified

| Question | Answer | Source |
| --- | --- | --- |
| Stream format | The shape the adapter expected: `system` init, `assistant`, `user`, `result` | four turns |
| Streaming | Whole messages by default. `--include-partial-messages` adds `text_delta` and `thinking_delta` pieces in Claude Code's shape | one turn with the flag |
| Session id | `session_id` on `init`; `--resume <id>` works | a second turn named the file the first one read |
| Tokens | `result.usage` counts the whole session: 14,737 after the first turn, 22,227 after a second turn whose one call used 7,490 | the two turns |
| Unknown model | `result` with `is_error: true` and the reason under `error.message`: `[API Error: 404 model 'no-such-model:1b' not found]`. Exit code 1 | one run |
| Unknown session | Nothing on standard output, `No saved session found with ID ...` on standard error, exit code 1 | one run |
| Settings against flags | A `modelProviders` entry with the model's id beat `--openai-base-url`: with the entry in place, a turn sent to port 11435 by flag made no request there | one run, the test server's log |
| Edit mode | `auto-edit` wrote the file. The tool list had no shell tool, and the model's call to `bash` came back "not found in registry" | one turn |

### What changed in the app

- Qwen Code's adapter had drifted in two places. It took the turn's tokens
  from `result.usage`, which would have counted a resumed chat's earlier
  turns again on every message. It now counts each call from its own
  `assistant` line. And it read a failure from `errors`, so a failed turn
  showed `error_during_execution` in place of the reason.
- It now passes `--include-partial-messages`, so a reply streams.
- OpenCode is a seventh agent. Its tokens are counted for each step.
- The palette offers a chat pane only for an installed agent.
- A sensitive issue is offered to an agent by where its model runs now,
  read from the two settings files above, not by the agent's name.
- Agents are also looked for in `~/.local/share/mise/shims`, where both
  tools landed. Both started from there with a bare `PATH`.

### Got wrong

- The first OpenCode config used the keys on its docs site today:
  `providers`, `policies`, `update`. Version 1.19.6 dropped all three
  without a word, and `opencode debug config` showed them gone. The keys
  it reads are `provider`, `enabled_providers` and `autoupdate`, which its
  published schema marks as deprecated.
- The first turns never answered. The shared Ollama on port 11434 was
  answering other work on this Mac, the load average was over 700, and a
  one-line request to it timed out after 110 s. OpenCode gave up waiting
  for headers after 300 s and tried again. Twenty-five minutes produced no
  line. A second Ollama server on port 11435 with a 32,768 token context
  answered the same turn in about seven minutes, and later ones in one to
  three minutes. It was stopped after the runs.
- The first Qwen Code turn was sent to port 11435 by flag and hung,
  because the settings entry written an hour before sent it to 11434.
  That is the evidence for "settings against flags" above. The entry was
  taken out for the remaining Qwen Code turns and put back after.

### Not verified

- A finished turn through the two settings files as written, on port
  11434. OpenCode's first request did reach that server and load the
  model. No reply came back while the server was busy.
- Either agent inside the app window. The adapters are tested against
  the captured lines only.
- OpenCode's `plan` agent refusing an edit. Asked to write a file, the
  model asked a question and called no tool.
- Whether `--safe-mode` keeps a folder's own `.qwen/settings.json` out,
  and so whether a project can move Qwen Code's model off this Mac.
- A project's own `opencode.json` is not read by the local-only check. It
  can change the provider, as the test itself did to reach port 11435.
## 2026-12-15: answering a permission request in the pane

A Claude Code chat in edit mode now shows what it wants to do with
**Allow once** and **Deny**, and obeys the answer. The design and the
rules are in `docs/permission-requests.md`. Pictures are in
`2026-12-15-permission/`: a request waiting, an allowed one and a denied
one, all drawn by the app with the fake agent and made-up data.

### Verified, and how

| Fact | How |
| --- | --- |
| Allow once is obeyed | Real `claude` 2.1.347 through the built app, in a scratch repo. The prompt asked for a `python3` one-liner that writes a file. The pane showed the request, the answer was allow, and the file was there afterwards |
| Deny is obeyed | The same run in a second scratch repo with the answer deny. No file. The model wrote that the tool returned "The person said no." |
| Who answered in those two runs | The self-test, not a hand: `KRANG_SELFTEST=showcase`, `KRANG_SELFTEST_SHOW=permit` and `KRANG_SELFTEST_PERMIT=allow` or `deny` send the same message the button sends |
| The request reaches the pane through the real `kd mcp` and socket | Both real runs, and the fake agent, which pipes a `kd_permit` call into the `kd` it was given |
| Claude Code gives up on a silent prompt tool after 1800 s | One real turn against a stand-in tool that slept 2700 s. The stream has the error at 30 minutes and 1 second after the tool call. The late allow ran nothing |
| An answer after 1500 s, the app's own limit, is still obeyed | A second real turn against the stand-in, sleeping 1500 s and then allowing. The file was written |
| A second client cannot answer | Test on the real socket loop: four made-up answer commands with either pane's secret are refused, and the first request still waits |
| Stop, exit, time out and close are each a no | Tests on the pane with a real process group, and on the socket's wait with a 50 ms limit |
| No variable answers outside a self-test | Test on `scripted_permit`, and a test that only `selftest.rs` names the variable |
| An older saved transcript loads | Test with a transcript as the build before this one wrote it |

Checks at the last commit: `cargo fmt --check`, `cargo clippy --locked
--offline --all-targets -- -D warnings`, and `cargo test --locked
--offline --all-targets`: 257 passed in the library, 12 in
`tests/local_helper.rs`.

### Seen in the pictures (opinion)

- The request reads clearly: the tool's name, the whole command wrapped
  in a fixed-width face, then `description:` under it.
- With an untrusted folder the Trust notice and the request stack as two
  blocks of the same colour. They are hard to tell apart at a glance.
- Allow once is the filled button and Deny the outlined one, so the eye
  lands on Allow. That may be the wrong way round for a safety question.
- "Allowed" in the transcript repeats the command the Bash step above it
  already shows.
- The rail's ring for "needs you" is small. It shows in the picture, but
  nothing else in the rail changes.

### Got wrong, first try

- The time limit was written as 30 minutes while the measurement was
  still running. That is exactly when Claude Code gives up, so a click in
  the last second could have been recorded as allowed and ignored. It is
  25 minutes now, and a test keeps it under 1800 seconds.
- The stand-in tool reads one message at a time, so its own log could not
  show when Claude Code gave up. The times came from the stream.
- After the pane code moved into `src/app/chat/asking.rs`, two methods
  the pane calls and one the self-test calls were private to that file.
- A new test made a channel it never used, and the type could not be
  worked out.
- `files::tree::tests::fifty_thousand_entries_are_one_pass` failed once
  at 105 ms while the machine was very busy, and passed on the next run.
  This work does not touch that code.

### Not verified

- A click by hand on the two buttons. The button and the self-test send
  the same message, but no person pressed one.
- Stop, pane close and app quit while a real Claude Code request waits.
  The tests cover them. No real run did.
- The 25 minute limit running out inside the app. The test uses 50 ms.
- Two requests at once from a real agent, for example from a subagent.
- A request over 64 KiB. It should be refused unseen by the size check.
- Whether the model, after a time-out no, asks again by itself. After
  Claude Code's own time-out it did, at once.

### Real turns spent

| Provider | Turns that reached a model | Reported by the CLI |
| --- | --- | --- |
| Claude Code, `haiku` | 4: the 45 minute wait (stopped by hand after its second request), allow, deny, and the 25 minute wait | Allow $0.0065, deny $0.0066. The 25 minute wait $0.0052. The stopped turn printed no total |
## 2026-12-15: the usage pane

The owner asked for a usage tab with charts, spend across tokens, what
each subscription has left and unused, and ways to cut cost. The owner's
rule: no usage or cost figure is invented when a provider does not expose
it. So every figure on the pane has one of three sources, and says which.

### Which figure comes from where

| Figure | Claude Code | Codex | Antigravity | Gemini | Qwen Code, Local |
| --- | --- | --- | --- | --- | --- |
| Turns, days, hours, projects, last use | Counted by the app | Counted | Counted | Counted | Counted |
| Tokens in and out | Printed, each turn | Printed, each turn | Printed, each turn | Printed, each turn | Printed, each turn |
| Cost of a turn | Printed, as an API-equivalent figure | Not printed | Not printed | Not checked today | Shown as the adapter reports it |
| Allowance left | Printed in a turn's stream, as `utilization` with no unit | Not printed | Printed by `agy usage --json`, as a share left and a reset time | Not printed, by the code's own note | None: the model runs on this Mac |
| Plan name, price, currency, renewal day | Typed by the owner | Typed | Typed | Typed | Typed |
| Plan price per turn | Arithmetic: typed price over counted turns | Same | Same | Same | Same |

### What cannot be known

- Money spent on a subscription. The app shows only the price the owner
  typed.
- What a subscription has left in tokens or money. Antigravity prints a
  share, Claude Code a number with no unit, Codex nothing.
- Turns run outside this app. "No turns in 23 days" means none here.
- The model behind an agent's default. The ledger holds the model the chat
  asked for, so those turns read "its default model".
- A saving. No observation states one.

### Decisions

- Charts are plain containers, not the `canvas` widget. The `canvas`
  feature is off in `Cargo.toml` and stayed off, so no dependency was
  added. Bars, stacked columns, split bars and meters need only filled
  boxes. The release binary went from 25,356,352 to 25,773,856 bytes.
- Windows are whole local days ending today, so the window switch and the
  daily chart count the same turns.
- Series colours are fixed per agent, in a fixed order. A palette checker
  scored the order for colour-blind separation between neighbours on both
  papers: worst pair 11.8 in light and 10.1 in dark, against a target of 8.
  Four light colours are under 3:1 on the paper, so every chart has its
  numbers as text.
- Claude Code's `utilization` gets no meter. Drawing one would claim a
  unit the stream does not state.
- Readings are kept in `quota-history.jsonl` with the time each was read.
  "The same held for 4 resets running" counts kept readings, not a guess.
- An unused Antigravity limit prints no reset time, so its period cannot
  be counted. It gets its own sentence, once readings span 7 days.

### Checked

| Check | Result |
| --- | --- |
| Unit tests | 281 pass, 12 more in the helper tests |
| Refresh allowance, real run with the fake CLI | The self-test pressed the button. A reading with the fake's 0.75 was added to `quota-history.jsonl`, and the pane drew it |
| Pictures | Six new: the pane's top, its subscriptions and its end, dark and light. Looked at by eye |
| Visual check, two runs in a row | The six usage pictures: 0.000% of pixels differ, both runs. 17 of 18 scenes pass. `work-start-dark` fails both runs at 9.8%. This work did not touch that scene, and the cause was not looked into |

### Got wrong

- The first split into commits had one of 430 lines, over the limit of
  400. It was split again.
- The made-up ledger first put turns between 03:00 and 12:00. They now
  fall in the morning.
- Table headings sat left over right-aligned numbers until the first
  picture showed it.
- The first self-test hook for scrolling used the wrong form of the
  scroll offset and did not compile.

### Not verified

- `agy usage --json` through the Refresh button against the real CLI. The
  parser was tested on captured output earlier today. The button was run
  only against the fake.
- A pane narrower than about 900 points. The tables use shares of the
  width and were looked at only at 1280.
- Hovering a day's column for its tooltip. The app's own picture cannot
  show a pointer.
- Nothing writes Claude Code's limits or the limit hits during a chat
  yet. The pictures show both because the made-up state folder holds
  them.
## 2026-12-15: the dashboard

A pane for the start of the day: the briefing, what waits on the owner,
who has what, what may start, today's turns and the projects. It was
built against `scripts/fake-krang` only. The real tracker was never asked
for issues, and its files were never opened.

### What each part reads

| Part | Command or file | How the shape is known |
| --- | --- | --- |
| Briefing | `krang briefing` | Usage line in `krang --help`: `krang briefing [--instance <name>] [--since <days>]`. It lists no JSON flag. See the mistake below for the shape of the text |
| Issue lists | `krang issue ls --json --limit 500` | The work pane already reads it. `krang issue --help` lists `--limit` and does not list `--json` |
| Review command | `krang issue review <id> --accept` | `krang issue --help`, word for word |
| Approve command | `krang issue approve <id>` | `krang issue --help`, word for word |
| Today | `ledger.jsonl` | The app writes it |
| Projects | `projects.json` | The app writes it |

### Got wrong, first try

- `krang briefing --help` is not a help flag. The command ran and printed
  the real briefing to the terminal of the session that built this.
  Nothing from it was written to a file, a test, a fixture or a commit.
  Only its shape was used: headings in capitals at the margin, rows under
  them indented by two spaces, and Markdown from the owner's notes in
  between. `krang issue ls --help` answered "Unknown flag --help", so no
  other subcommand was tried with it.
- The dashboard pane made the window's pane type twice as big, and the
  linter refused it. The pane is boxed, as the editor is.
- The scene first opened from a layout file. A window opened that way does
  not read the saved projects, so the Projects part was empty. The scene
  now opens a saved workspace.

### For the owner to check once, on the real tool

- That the briefing reads well. Its capital headings are drawn strong and
  the rows under them as a list. This was drawn from a made-up text of
  the same shape, not from the real one.
- That `krang briefing` exits with a status other than zero, or prints
  nothing, when it cannot answer. The dashboard treats either as a failure
  and shows the first line it printed.
- That the briefing holds nothing that should stay off a shared screen.
  Lines naming a sensitive issue are cut, by id and by title. The owner's
  own notes in the briefing are shown as written, whatever they say.
- That a claimed issue carries `claimed_by` in `krang issue ls --json`
  with the worker's name, as the made-up listing does.
- That `--limit 500` is enough. An issue past the limit is treated as
  closed, so it would block nothing and be counted nowhere.

### Not verified

- A real `krang issue ls --json` answer. The field names are the ones the
  work pane already reads.
- Whether the briefing can name a sensitive issue in words that are
  neither its id nor its title. Such a line is not cut.
- **Open work** and **Usage** send a message the window does not act on
  yet, and no chat is listed under In progress yet: the window has to
  hand the running chats to the pane.
- Typed against a time zone other than UTC by test only. The date comes
  from the system's local time.
## 2026-12-15: why the text looked wrong

The owner said the font looked "wrong and weird looking all around". Five
causes, each read from the code or the font database, not judged by eye.
Pictures and the full table are in `2026-12-15-design/README.md`. The rules
are in `docs/design-system.md`.

- The text font was Helvetica Neue. The system font was never asked for.
- Helvetica Neue has no semibold. cosmic-text 0.15 leaves a family unless a
  face has exactly the weight asked for, so every strong label fell through
  to Bold.
- Ten text sizes, one of them 16.5 pixels.
- Paragraphs at 1.3, the line height of a label.
- Outlines 1.5 pixels wide on a screen with one pixel a point.

The screen is 5120x1440 and not Retina. The 1280x800 pictures are what the
owner sees.

### What changed in the code

- The app carries Inter and JetBrains Mono, three faces each, 2.0 MB. The
  SemiBold face also answers to 700 and the Italic to 600 and 700, so no
  request leaves the family. A test checks it.
- Six sizes: 11, 12, 13, 15, 17, 22. Prose at 15 on a 24 pixel line.
  Markdown headings in the strong weight.
- Outlines 1 pixel, every button an 8 pixel corner.
- The focused status line is tinted, not filled. Outlines and the chosen
  palette row are quiet. Each is its own commit and can be dropped.
- Shortcuts are written with the Mac's signs.
- `KRANG_SCALE=2` draws two pixels a point.

### Got wrong, first try

- The system font. The database has it as "System Font", one variable
  face. Text came out with display spacing and bold came out in Menlo Bold.
- Inter with two weights. Markdown bold asks for 700 and got Menlo Bold.
- A commit message gave contrast ratios from memory: 13.6:1 and 14.6:1.
  The computed ones are 12.3:1 and 14.2:1. Amended before anything was
  shared.
- A 2x picture at 1280x800. The screen is 1440 pixels tall and the window
  was cut to 5120x1279.
- The first split scene for the pictures used a layout with no split in
  it and drew one pane.

### Not verified

- A real Retina screen.
- Italic text in a chat: registered and tested, in no picture.
- The other apps' row heights, radii and selection colours. Font file
  names and written documentation only.
- The `work-start` picture now shows the chat that opens, where the old
  one showed the line before it. Two runs matched, on a loaded machine.
  It may depend on timing.
## 2026-12-15: handing a chat to another agent

Why: a person on one agent hits a usage limit, or wants a second opinion,
and should not have to retype the work. The rule: Krang owns the context,
and models and harnesses are interchangeable workers.

Built in `src/chat/handoff.rs`, with no window code. The control in the
chat pane is not wired in by this entry.

| Part | What it does | Kind of evidence |
| --- | --- | --- |
| `kind` | Same agent is a model switch, any other agent is a handoff | unit test over all 36 pairs |
| `targets` | Who a chat may go to. A local-only chat goes only to a local agent | unit test over 6 agents and all 64 sets of installed agents |
| `compose`, `brief` | The first message of the new chat, within a character limit | 12 unit tests |
| `Record`, `append`, `read` | One line of counts per handoff in `handoffs.jsonl` | unit test: round trip, a broken line, no chat text in the file |

Decided, as design judgement and not measured:

- A reply is carried by its last 600 characters, because a reply ends with
  its result. A fact at the start of a long reply is lost.
- When the brief is over its limit, the oldest turns between the first and
  the last go first. The first request and the latest are always kept.
- The brief for an agent with no tools asks the person for `git status`,
  since that agent cannot run it.

### Context carried, measured with local models only

Command: `scripts/measure-handoff.sh`. A made-up chat of six turns holds
five planted facts: a file, a function, a decision, a constraint and a
number. The brief goes to a model on the local Ollama, through the app's
own Local helper, with five questions. A fact counts when its key word is
on the numbered answer line. No hosted model was called.

Three briefs: whole (4,517 characters, six turns), tight (limit 1,900,
gives 1,628 characters, four middle turns left out) and none (the
questions alone, to see what guessing scores).

| Model | Brief | Facts in the brief | Run 1 | Run 2 | Run 3 |
| --- | --- | --- | --- | --- | --- |
| `devstral-small-2:24b-instruct-2512-q8_0` | whole | 5 of 5 | 5 | 5 | 5 |
| `devstral-small-2:24b-instruct-2512-q8_0` | tight | 2 of 5 | 2 | 2 | 2 |
| `devstral-small-2:24b-instruct-2512-q8_0` | none | 0 of 5 | 0 | 0 | 0 |
| `qwen3.5:9b-q8_0`, second pass | whole | 5 of 5 | 5 | 5 | 5 |
| `qwen3.5:9b-q8_0`, second pass | tight | 2 of 5 | 2 | 2 | 2 |
| `qwen3.5:9b-q8_0`, second pass | none | 0 of 5 | 0 | 0 | 0 |
| `qwen3.5:9b-q8_0`, first pass | whole | 5 of 5 | failed | failed | failed |
| `qwen3.5:9b-q8_0`, first pass | tight | 2 of 5 | failed | failed | 2 |
| `qwen3.5:9b-q8_0`, first pass | none | 0 of 5 | 0 | 0 | 0 |

What the numbers say:

- Both models returned every fact that was in the brief, in every run that
  finished: 13 of 13 runs with a brief. Neither made up an answer for a
  fact that was left out. Both wrote "unknown".
- So what is lost in a handoff is what the brief leaves out. The tight
  brief lost the function, the decision and the number, which were in the
  four turns it dropped. The file survived only through the list of files
  touched, and the constraint because it was in the first request.
- The first pass on `qwen3.5:9b-q8_0` failed 5 of 9 runs with no reply in
  900 seconds. The Mac was overloaded at the time (load average over 900,
  many builds running, another model loaded in Ollama). The second pass,
  run straight after with the load lower, finished 9 of 9 in 33 to 238 seconds each. The cause of
  the failures was not isolated: load is the likely one, not proven.

Got wrong or weak:

- On the tight brief both models answered "which file was edited" with
  two files, `src/ingest/mod.rs` and `src/ingest/ledger_rows.rs`. Only the
  second was edited. The scorer passed it because the right name was
  there. The brief lists files touched and does not say which were only
  read. A fix would be two lists. Not done.
- The scorer looks for one key word per line. It does not check that the
  rest of the answer is right.

Unverified: one made-up chat, five facts, two local models, three runs
each. Nothing here measures a hosted agent, a real session, a chat with
hundreds of turns, or whether the new agent then does the work well.
Timings were taken on a loaded machine and are not a benchmark.

## 2026-12-15: putting the day's streams together

The owner asked for four more things during the day, in this order: use
parallel work streams to finish while he was away; keep going until the app
can stand in for the desktop chat apps he uses now; look at using Ghostty's
library for the terminal, and open Markdown from a terminal; add always-on
Dashboard and Usage tabs; and find out why the text looked wrong.

How the work was split: thirteen streams, each in its own worktree with
local commits only, each scoped to its own files. One integration worktree
cherry-picked every stream onto a single stack of draft pull requests, each
at most 400 changed lines. Nothing was merged.

| Stream | What it gave the window |
| --- | --- |
| Session worktrees | "Start with ..." makes the issue's own worktree first |
| Agent signals | Real refusal, limit and failure shapes from real turns |
| Chat history | Closed chats are kept and reopen from the rail |
| UI tests | iced's simulator, more visual scenes, a session timing |
| Chat extras | Notifications at a turn's end, files named with @ |
| Terminal research | Stay on the current engine. Cmd+click a path opens it |
| Local harnesses | OpenCode added, Qwen Code fixed against real output |
| Permission prompt | Allow once and Deny in the pane, for Claude Code |
| Usage | Charts, subscriptions, printed allowance, observations |
| Dashboard | Briefing, what needs the owner, in progress, ready |
| Design | Bundled fonts, a six-step type scale, 1 px outlines |
| Handoff | A brief, a new chat on another agent, a measurement |

Measured, on the finished build (`results.md` in
`2026-12-15-workbench`), with the caveat below:

| Measure | Baseline | Now |
| --- | --- | --- |
| Tests in the library | 221 at the start of the day | 425 passed, 0 failed, 3 ignored |
| Visual scenes, dark and light | 0 | 26 pictures, two runs matched |
| Warm start to first frame, median of 5 | 137.5 ms | 309.7 ms on a loaded machine |
| Idle memory, a new window | 94 MB | 94 MB |
| Go to another project, median / p99 | 6.02 / 12.40 ms | 3.42 / 12.30 ms |
| New chat, Send to first agent event | not measured | 97.8 ms with the fake agent |
| Binary | 25.4 MB | 27.3 MB, of which 2.1 MB is fonts |

The start time is not a fair comparison. The load average was about 390
when it was taken, from other programs on the Mac, against a quiet machine
for the baseline. The build now also loads six font files at start, which
may be part of it. It must be taken again on a quiet machine before any
claim is made either way.

Subjective, not measured: the text reads better with Inter and a real
semibold; the focused pane is calmer with a tint than a solid bar; the
"Hand off to" line is easy to miss, which may be right or wrong.

Got wrong:

- Thirteen streams building at once overloaded the Mac: the load average
  passed 900 and a window could not open. A shared lock for anything that
  opens a window, and three build jobs per stream, fixed it. This should
  have been the rule from the first minute.
- One stream was told to read a command's help with `--help`. The command
  took no such flag and ran for real, printing the owner's private
  briefing into that stream's session. Nothing from it was written
  anywhere. The rule since: no stream runs the tracker's program at all.
- A fix to the stack's order pushed a branch level with the one above it,
  and the host marked that pull request as merged. Nothing reached the
  integration branch. It was reopened under a new number.
- Two pull requests are over 400 lines, by 9 and by 12, because stacking
  one stream on another forced an extra change into the same commit.
- A title fix hid the pane controls for one pull request, and the visual
  check let it through at a 0.5% limit. The limit is now 0.05%.

Unverified, and it matters:

- No person has clicked Allow once, seen a notification banner, or held
  Cmd and clicked a path. Each was driven by a self-test or a unit test.
- Typed text in a message box is not in the app's own picture, so no
  picture shows a brief or an issue typed into the composer.
- The dashboard has only been drawn with a made-up briefing.
- Attachments by drag and by paste, and completion after `@`, are not
  built. A stale provider session after reopening a chat is not handled.

## 2026-12-15: the worklog tab

A third always-on tab: a timer and hours by project, the day's calendar
from a private `.ics` link, and planned blocks on the same timeline. It
was built with made-up entries and a made-up calendar only. No real
calendar was fetched and no real worklog was read.

### Measured

| What | Result | How |
| --- | --- | --- |
| A day of a 5,000 event feed, 1,000 repeating, 806 kB | read in 45 ms, day worked out in 3.5 ms | a throwaway test in a debug build, load average over 40 |
| The same before events were indexed by id | 255 ms for the day | the same test |
| A local file fetched through `/usr/bin/curl` 8.7.1 | exit 0, the file's text | `--config -` with the link on standard input |
| A missing local file | exit 37, shown as "the file could not be read" | the same |
| An `http://` link | exit 1, refused before any connection | `--proto =https,file` |
| Pictures of the window | the two scenes with no rail unchanged to 0.000%, every scene with a rail changed by 0.12% to 0.83% | `scripts/visual-check.sh` with the new rail row |
| The pictures kept after that | 28 of 28 matched on a second run | `scripts/visual-check.sh` with a debug build |
| Tests | 481 pass with the one below left out, 40 of them new | `cargo test --lib -- --skip an_offline_server` |

The rail has one more row, so every kept picture that shows the rail was
drawn again. Each was looked at only as far as the rail.

### Judgement, not measurement

- One file of whole records, where the newest line for an id wins, over a
  file that is rewritten. It keeps every correction and needs no lock for
  one writer.
- Two tracks on the timeline, calendar and own hours, so a plan never
  hides an event. Events that overlap share their track's width.
- The timeline starts at 07:00 unless something is earlier. **From
  midnight** shows the rest.
- The week starts on Monday.
- A calendar is fetched when its copy is 15 minutes old.
- Agent work is shown as a count of turns. The ledger has when a turn
  ended and no length, so "agents ran for 1 h 20 min" cannot be said.

### Got wrong, first try

- The first commit was 553 lines. The limit is 400, so the local history
  was made again in smaller slices before anything else was built on it.
- A slice that added the timeline's layout rules before its view left a
  kind of block that nothing made yet, and the linter refused it. The
  rules now come first as a module only the tests use, and the view
  follows.
- An event's time zone was written at the end of its second line, where a
  narrow block cut it off. It now comes straight after the times, and
  pointing at any block shows its words whole.
- The TOML parser quotes the line it stops at. With a link in
  `settings.toml`, four readers that were already there would have shown
  that line in the window. They now hide every link.
- Working out a day compared every event with every other. It was found
  only because the large feed was timed.

### Not verified

- No `https://` fetch has ever succeeded here. Only a local file was
  fetched, and `http://` was seen refused. The owner's first Refresh on a
  real link is the first real fetch.
- The steps in `docs/worklog.md` for finding the link in Google, Proton
  and Reclaim are from memory of their help pages. None was clicked.
- A real feed from any of the three. The reader follows RFC 5545 and was
  fed only text written for the tests.
- Summer time. The Mac's own zone is asked through `mktime`, and the tests
  use fixed offsets, so no test crosses a clock change.
- No person has clicked a free slot, typed in the form or pointed at a
  block. The simulator did each.
- `chat::local::tests::an_offline_server_and_a_silent_one_both_end_with_a_reason`
  failed in every full test run on this loaded Mac: six of six. It passed
  each time it ran alone, and it still failed with the 40 new tests left
  out. Its file was not touched. It was not run on the commit before this
  work.
- Two copies of the app writing the worklog at once can give two records
  one id.
## 2026-12-15: the reviews pane, local work first

The ask was a pane to manage pull request review and CodeRabbit, the
automated reviewer. Part way through, the owner changed the order: review
locally first, before any pull request is opened. So the pane has two
sections. Local is plain git plus an optional CodeRabbit review of a
branch. GitHub is the open pull requests, read through `gh`.

Decided:

- The pane asks only about registered projects whose `origin` is on
  github.com under two owners. The list is one constant with a test. A
  search by author was never an option: it would bring other people's
  repositories into view.
- Nothing in the pane writes. Marking ready, replying, resolving, asking
  for a re-review, pushing and opening a pull request are all left out.
- A local review sends a diff to CodeRabbit's service, so it runs only on
  a click, says what it sends the first time in a project, and is refused
  in a folder where a local only chat works.
- One GraphQL query per page through `gh api graphql`, because
  `gh pr list --json` does not say which review threads are resolved.
- The diff opens inside the pane as plain monospace text. The editor
  pane opens files from a folder, not text, so it was not used.
- Reviews is a third always-on tab. It spans every project, as the
  dashboard does.

Measured, on this repository, with the two hand-run tests
(`cargo test live_ -- --ignored --nocapture`):

| Measure | Result |
| --- | --- |
| Open pull requests read through `gh` | 119 of 119, in 3 requests, 15.6 s |
| Deepest stack found | 119: every open pull request is one chain |
| Review threads on them | 0: all are drafts that CodeRabbit skips |
| Local branches ahead of base or unsaved | 137, of which 22 checked out, 8.8 s |
| Tests in the library | 490 passed, 0 failed, 5 ignored (442 and 3 before) |
| Visual scenes | 34 pictures: 8 new, 22 changed by the new tab in the rail |

The times were taken on a loaded machine and are not a benchmark.

What the real data changed. The first build listed every local branch
ahead of its base. On this repository that was 137 rows, nearly all with
an open pull request already. The Local section now leaves those out once
GitHub has answered. The first build also wrote a stack out in full. A
stack of 119 is one unreadable line, so a long one now says its length,
the place in it and the two neighbours.

CodeRabbit's tool, version 0.9.9, read from its own help and two real
runs on a made-up file of 17 lines:

- `coderabbit usage --agent` prints one line of JSON with the included
  reviews left, the limit and a rolling window. It spends no review. So
  the reviews left are known for local reviews, as the tool states them.
- `coderabbit review --agent` prints a line of JSON per finding with a
  severity, a title, a file and a line, then a line that says it
  completed. The first run found nothing in 12 clean lines. The second
  found three things in a file written to be wrong.

Judgement, not measured: the four checks before a pull request are the
cheapest part and may be the most useful, since each failure they name
costs a review round when CodeRabbit or CI finds it later.

Got wrong:

- A test for "is this the same folder" compared two failed lookups and
  called them equal, so every missing folder matched every other. A test
  caught it before it was committed.
- Stopping a picture run by its lock holder left one window open for a
  few seconds while another stream's run began.
- Four commits add files that the build does not compile until the
  commit that wires the pane in. Each commit builds and passes alone, but
  those four are not checked by the compiler on their own.

Unverified, and it matters:

- No person has clicked anything in this pane. Tests and self-tests drove
  it. No picture shows a chat opened from it.
- The pane was never run in a window against real GitHub data. The
  reader was, through the hand-run test, and it printed counts only.
- No real pull request with review threads was read: this repository has
  none. The thread shape comes from GitHub's schema and a made-up page.
- A local review was never run from the pane against the real tool, and
  never against a base named like `origin/trunk`. A failed, refused or
  rate-limited review was never seen.
- "Re-review due" compares commit dates. A rebase that keeps old dates
  would be missed.


## 2026-12-15: sessions and notes

The owner asked which chats are going, what state each is in, and for a
way to pass word between them. Every chat now has one of five states
from one function. The dashboard lists every open chat by urgency. One
chat can leave a note for another, and the note reaches the other agent
only when the person presses Send on its card. Built with made-up chats
only. No real agent was started and no real chat was read.
## 2026-12-15: breaks, a day plan and hours beside agent run time

The Worklog tab's timer took over what the menu-bar timer Tráth did:
three modes, pause, breaks with a cover over the window, a day plan and
an import of Tráth's sessions. A second view puts the person's hours
beside what the agents ran. All of it was built on made-up entries, a
made-up Tráth log and a made-up repository. The real Tráth log was never
opened, by a test, a picture or by hand.

### Measured

| What | Result | How |
| --- | --- | --- |
| Tests in the library | 505 pass, 5 ignored. 487 and 3 before | `cargo test --locked --offline --all-targets` |
| The two new tests that drive the whole window | both pass | `--ignored --test-threads=1` with `HOME` and `KRANG_STATE_DIR` in throwaway folders |
| Status bar bindings in the build | not there | `cargo tree -e features -i objc2-app-kit@0.3.2`: `NSMenu` and `NSMenuItem` are on, `NSStatusBar`, `NSStatusItem` and `NSStatusBarButton` are not |
| Where `objc2-app-kit` comes from | only through `wry` | `cargo tree -i objc2-app-kit@0.3.2`. It is not a dependency of this crate |
| Free shortcut keys | Cmd+J and Cmd+Shift+J were unused | read `src/app/shortcuts.rs` |
| New pictures | `sessions` and `note-card`, dark and light | `scripts/visual-check.sh`, looked at |

### Judgement

- **The list is the dashboard's first section, not a fifth rail row.** The
  dashboard already listed running chats under In progress, so there is
  still one place to look. A new pane kind would also need a place in the
  saved workspace. Moving the section into a pane of its own later is
  small: `sessions::view` takes only the rows.
- **Ready is drawn as a bar.** A ring, a square and a dot were taken. At
  10 pixels a hollow square is too like the ring.
- **Stricter than asked on what a hosted agent learns.** `kd_sessions`
  gives a title and a project name only for a chat in the caller's own
  project. A title is the first words of what the person asked, and a
  hosted agent that learns one from another project may repeat it in a
  commit there.
- **The receiving agent is not sent the other chat's title**, only that
  chat's agent. The card shows the title to the person.
- **A waiting note makes a chat ready, not needs-you.** Otherwise one
  agent could put another chat at the top of the list whenever it liked.
- **The person's own note also waits as a card.** One path, and it lets a
  note be left for a chat whose turn is still running.
- `kd panes` gave the title of a local-only chat to any caller. It now
  says `Title hidden`.

### The menu bar item: not built

It needs a feature that is not in the build, so by the rule set for this
work nothing was added. What it would take:

1. `objc2-app-kit` 0.3.2 as a direct dependency with the features
   `NSStatusBar`, `NSStatusItem` and `NSStatusBarButton`, beside the menu
   ones `wry` already turns on. The source is in the cargo cache, so no
   download. `Cargo.lock` changes by one edge.
2. In those bindings `NSStatusBar::systemStatusBar`, `statusItemWithLength`,
   `removeStatusItem` and `setMenu` are safe functions, and `button` takes a
   main-thread marker. Read in the cached source, not compiled.
3. A menu row needs an object to send its click to. That is one small
   class made with `define_class!`, which needs `unsafe impl`. It would put
   the chat's pane id on a channel that the window reads like its other
   feeds.
4. Made on the main thread at start unless `KRANG_QUIET` is set or a
   `[menu_bar] enabled = false` setting says no. Removed on the close
   request. macOS drops a status item when its process ends, so a crash
   leaves none. Not tested.

`tray-icon` 0.25.1 is in the cargo cache but not in `Cargo.lock`.

### Got wrong, first try

- A made-up running chat was given process group 0. Stopping it would
  have signalled the app's own group, and the script that started it. It
  now gets a sleeping process of its own. Found by reading `stop_group`
  before the scene was ever run.
- A test of Send on a card would have started the real Claude Code
  program. It now runs in a chat the local-only rule refuses, so the
  message is written and no program starts.
- A timer in `Subscription::map` captured a value, which iced refuses
  when the program is built for tests, not when it is linted.
- The first window test said a hidden title was nowhere on screen. The
  rail's recent chats showed it once an earlier test had saved history.
  The test now checks the list's own row.
- A throwaway `HOME` for a test run also moved the toolchain's home, and
  rustup fetched a toolchain into the scratch folder. It was deleted.

### Not verified

- No real agent has called `kd_sessions` or `kd_note`. The tools were
  driven through the MCP server's tests and the window's handler. Whether
  Claude Code, Codex and Qwen Code list the two new tools was not seen.
- A question is guessed from a closing question mark. How often real
  agents end a turn that way was not measured.
- No person has pressed Cmd+J, clicked a row or pressed a card's buttons.
  The simulator did each.
- The rail still shows the tab name of a local-only chat, as before this
  work. Only the sessions list and the `kd` tools hide it.
- Ready depends on the window's focus events. A window opened with
  `KRANG_QUIET` never gets one, and is treated as in front.
- The times in the list move on a 30 second tick. Nobody watched one
  change.
- Notes that wait, and the refuse-notes setting, are lost when the app
  closes.
## 2026-12-15: the planner, a plan and nothing that runs

The ask was a planner to scope and size work, queue it in batches inside
usage windows, start tasks overnight and check in on them. This entry
covers the planning half only. Nothing here starts an agent. The runner
waits on three decisions that are the owner's to make, listed in
`docs/planner.md`.

Decided:

- The plan is a section of the work pane, not a fifth always-on tab. The
  queue is made from issues, and the one way to start an item is the work
  pane's own **Start with ...** button, which needs the pane's project
  folder. A plan in the same pane keeps both one click apart.
- Krang Work stays the tracker. The queue file holds an id, an agent, a
  note and where a session started. No title, status or estimate is
  copied into it.
- An estimate is scaled only by a ratio that at least five finished
  issues stand behind. Five is a constant, `MIN_SAMPLE`, and a guess.
- An agent whose CLI prints no allowance is not placed, unless the person
  set their own cap on its hours. Then it is placed "on your cap alone".
- The app does not turn tokens into a share of a limit. The plan says so
  at its head, every time.
- A started item stays in the queue under "Started by you" until the
  person removes it, also after its issue closes.

Measured:

| Measure | Result |
| --- | --- |
| Tests in the library | 569 passed, 0 failed, 5 ignored (530 and 5 before) |
| Of those, through the pane with the simulator | 7 new, in `src/app/work/plan_tests.rs` |
| Visual scenes | 40 pictures: 4 new (`plan`, `plan-end`), 8 changed by the Plan and Queue buttons |
| `git log --since=@<seconds> +0000` | counts commits at or after the moment, tried on a scratch repository |

The self-test `KRANG_SELFTEST_SHOW=plan` drew the plan in a real window
from a made-up queue file, a made-up reading and `scripts/fake-krang`.
The window showed: one item sized from seven finished issues and placed
23:00 to 02:12, one on Codex that could not be placed, one started item
with two commits read from a real worktree, and one that became blocked.

Judgement, not measured: the honest plan says less than a person might
hope. For Codex and OpenCode it can only say "cannot be placed" or lay
items against a cap the person typed. That is the true state of what
those CLIs print.

Got wrong:

- The first check-in line ended "Added notes.." because a commit subject
  may end in a full stop. The picture showed it, no test did. A test
  holds it now.
- A refusal, such as a sensitive issue offered to a hosted agent, was
  cleared by the next click on anything. It now stays until the queue
  next changes.
- Three wait loops in the build shell matched their own command line and
  never ended. They were stopped by hand. No product code was involved.
- Two commits add files that the build does not compile until the commit
  that wires the plan into the pane. Each commit builds and passes alone,
  but the compiler does not check those two files on their own.

Unverified, and it matters:

- The real `krang` program was never run for this work. The reader
  assumes the listing prints `labels`, `estimate_agent_hours`,
  `estimate_tokens`, `appetite_days` and `runs` with `actor`, `model`,
  `agent_minutes`, `cost_usd` and four token counts, and that
  `krang issue ls --json --status done` lists finished issues. The names
  come from the tracker's connector. `docs/planner.md` has the table.
- No person has clicked anything in the plan. Tests and the self-test
  drove it.
- No real history was sized. Whether the owner's finished issues carry
  both an estimate and logged runs often enough to reach five for any
  agent is not known.
- A plan was never compared with what a night took.
- The check-in was never seen with a chat open in a real window. The
  match of a chat to an item, by its folder, is tested without a window.
- The ledger line counts turns in the pane's project folder and in
  worktrees under `.krang-worktrees`. A worktree root set elsewhere in
  `settings.toml` is not matched.
- Summer time: the window is worked out on the wall clock, and a night
  the clocks change was not tried.
| Library tests | 530 before, 604 after, 5 ignored as before | `cargo test --locked --offline --all-targets` |
| `git log --since=@<seconds> --until=@<seconds>` | takes seconds since 1970 as written | a throwaway repository with commits at fixed dates |
| A worktree's own commits | `git -C <worktree> log -g --format=%H%x09%gs HEAD` lists them as `commit:` lines | the same repository with one extra worktree |
| The output scene's made-up repository: two commits, one in a session worktree | "2 (1 in sessions)", 2 files, "+4 -1" | read off `worklog-output-dark.png` |
| Three made-up turns with lengths of 1260 s, 540 s and 95 s, and three older lines with none | "31 min" in all, "6 (3 with no length)" | the same picture |
| Load average while this was built | between 45 and about 210 | `uptime`, with other streams building |

### What forcing a break means here

The cover is a layer over the app's own window. It holds back clicks,
shortcuts, the palette and typing into a terminal. Agents run on, and a
permission request waits under it. There are three ways out: 3 skips a
day, one 5 minute postponement per break, and typing `exit`. Each is a
line in `breaks.jsonl`.

A cover over every screen was looked into and not built. iced 0.14 can
open a window and set it always on top. Three things stopped it:

- `iced::application` draws the same view in every window, so a second
  window shows the whole app. A cover of its own needs `iced::daemon` and
  a rewrite of the shared window code.
- iced gives the size of a window's own screen and no list of screens.
  The list is in AppKit, and no AppKit crate is a direct dependency.
- Nothing here could show that such a window always lets go of the
  keyboard. A break the person cannot leave is the one thing ruled out.

This was read from the vendored iced source. No such window was opened.

### The ledger line

A line of `ledger.jsonl` may now hold `"seconds"`: whole seconds from the
moment the agent's process was started for a turn to its done event.
Older lines do not have the key and are read as "length not recorded".
Such a turn counts as a turn and adds nothing to agent run time.

### Judgement, not measured

- Start and Stop do not end a break here. In Tráth they did. A break that
  one press of Start ends is not a break.
- An eye prompt is a notice and covers nothing. A cover every 20 minutes
  would be skipped by habit within a day.
- The table shows one ratio, agent run time for each hour of the person's
  time, and rows in name order. Lines of code are shown as counts and
  called nothing else.

### Got wrong

- The output rows were first ordered by hours, most first. That is a
  ranking, which the table was meant not to be. They are in name order now.
- The first commit of the timer was 549 changed lines, over the limit of
  400. It was undone before anything was built on it and split in two.
- The break's three buttons were first in the timer's own row and ran off
  the side column, so the last could not be pressed. A pane test caught it.
- A test wrote its expected text for a line of 30 minutes on the timeline.
  The timeline leaves a short block's note out, so the test now reads the
  entries list.

### Unverified, and it matters

- No person has sat through a break. Tests, the self-test and two pictures
  drove the cover. Nobody has typed `exit` into a real window.
- No notification from the timer was seen on screen. The tests check the
  words, and the send goes through the same code as a chat's notice.
- The cover was drawn with no agent running. The line that counts running
  and waiting agents is checked by tests only.
- Git was read in a window against one made-up repository of two commits.
  A large repository's read time is not known. It runs off the window's
  thread.
- A session worktree that was removed takes its reflog with it, so its
  commits fall back to "not attributed". The count of commits "in
  sessions" is a floor.
- A turn's length includes the CLI's start-up and any wait on a permission
  request. It is wall clock, not model time.
- Tráth's file layout was taken from its README and its source. The import
  ran on a made-up file of that shape only.

## 15 December 2026, evening: the spike becomes the app

The owner asked for the spike folder to become the main app. The crate moved
from `spikes/iced-shell` to the repo root. The crate, the binary and the
bundle are now `krang-desktop` and `Krang Desktop.app`.

- Entries above this one and the dated result files name the old folder and
  the old binary. They are left as written, because they record what was run.
- Saved state keeps the folder `ie.cteic.krang-shell`, and so does the bundle
  id. The Tauri app's data is in `ie.cteic.krang-desktop`, and the two must
  not mix.
- The old ignore rule for `/docs/` is gone, because the app's docs live there.
- After the move: lint clean, 666 library tests pass, the bundle builds.

### Five interface fixes from looking at every picture

These are design observations, not measurements. Each came from reading the
24 dark pictures side by side.

| Seen | Changed to |
| ---- | ---------- |
| The tinted title bar ran across a window with one pane, where it told nothing apart | Tinted only beside other panes |
| The palette opened on "Close the tab", because an empty query was ranked by name length | It opens on "New chat" and "Open a project", in a fixed order |
| The palette had no way to the four pinned tabs | "Go to the dashboard", usage, worklog and reviews |
| Each planned item showed up to seven "Use ..." buttons | One "Change agent" button that shows them |
| A short message of yours sat in a box 550 points wide | The box is as wide as its text |

Project names in the rail also moved 2 points, to line up with the rest.
## 15 December 2026, night: a project's documents

A project's plans, decisions, handoffs and evidence now have one list, in
the editor pane. `docs/documents.md` describes it.

### What was already there

| Piece | Before | Kept or changed |
| --- | --- | --- |
| Editor pane | A renderer, an editor, a tree, search, backlinks | Kept. A project's list is the same tree with other rows |
| Cmd+click on a Markdown path in a terminal | Opened it rendered | Kept |
| `kd view plan.md` | Opened the text, in edit mode | Opens it rendered |
| Cmd+click on an `.html` path | Showed it in the Finder | Opens it in a web pane, as the files pane did |
| A link to `localhost` | Opened the system's browser | Opens a web pane |
| Cmd+E | Edit, split, preview, in a circle | Read and edit, one press each way |

### Found in the editor

Five faults were read in the code and fixed:

- A save wrote over whatever was on disk. With an agent and a person in one
  file, the last to save won and nobody was told. The editor now compares
  the disk with what it last read.
- Cmd+S wrote even with no edit, so it could put an old text back.
- When a save failed, opening another file or closing the pane dropped the
  edits.
- A relative link in a rendered note, such as `docs/plan.md`, was handed to
  the system, read from the wrong folder. Any scheme was handed over too.
- A picture link with `..` could draw a file from outside the folder, and
  the search for a picture ran on every frame.

### Measured

| What | Result | How |
| --- | --- | --- |
| Opening, editing and saving `one\ntwo\n`, with and without the last line end, and with `\r\n` | Only the typed letter changes | `a_save_changes_nothing_but_the_edit` |
| The two new scenes | Drawn in dark and light, opened and read | `tests/visual/documents-*.png` |
| The real window state, with no window | Documents, links, a page, `kd view` and a closed pane's edits do as described | `cargo test -- --ignored project_documents`, on a throwaway state folder |

### Got wrong

- The first pictures cut "Case studies, evidence" at the column's edge and
  wrote `adr` beside every name under Decisions. The column is 32 pixels
  wider for a project, and the folder shows only when it adds something.
- The scene for a changed file took its picture before the question came up.
  The save waits 0.7 seconds after typing, and the scene now waits longer.
- The first tests looked for rendered paragraphs with the simulator, which
  does not find text inside one. They read the parsed paragraphs instead.

### Judgement, not measured

- The groups come from file and folder names. A decision written in
  `notes.md` is under Other. Reading the files to guess would be slower and
  would be wrong in ways a person could not predict.
- Private names are hidden by word, so `keys.md` about the keyboard is
  hidden too. The list says how many are.

### Unverified, and it matters

- No person has used it. Tests, the self-test and pictures drove it.
- A web page opened from the list was checked by its address only. Web views
  are not in the app's own pictures.
- No large repository was listed. The time for one near the limit of 2,000
  documents is not known. It runs off the window's thread.
- The check before a save and the write are two steps. A program that writes
  in the moment between them is still written over.
- The edits kept in `unsaved` when a pane closes are never cleared by the
  app, and the next start does not mention them.

## 15 December 2026, night: a review of the chats, and 14 fixes

A read of the chat, session and planner code for faults found 14. Ten were
shown to be real by running them, with stand-in agents and a throwaway state
folder. All 14 are fixed, and each fix has a test.

| Found | Now |
| ----- | --- |
| Cmd+Q, the Dock and a logout left every agent running and saved nothing | Every way out stops the agents, refuses waiting requests, saves and removes the socket |
| A chat on a sensitive issue lost its "stays on this Mac" mark at a restart | The workspace keeps the mark. An older one takes it from the history, and an issue's chat with no answer is held |
| Such a chat could pick a hosted Ollama model, such as `gpt-oss:120b-cloud` | Ollama is asked where the model runs before each message, and anything unclear is a no |
| A note from such a chat could be sent on after its chat moved to a hosted agent | The rules run again at Send |
| `kd panes` gave such a chat's title as its tab's name | Hidden there too |
| A work pane wrote its own copy of the queue over another pane's | Load, change, save |
| Retry deleted the message being typed | It sends the old message and leaves the box alone |
| A message typed and not sent was lost | It is saved with the pane and in the history |
| A damaged workspace or projects file was saved over | Moved aside under a dated name, and the window says where |
| A refused turn hid the reset time its CLI had just printed | The printed reset is used |
| A closed chat lost its project in the history | Kept |
| A double click on Allow once answered two requests | Allow counts after half a second on show |
| Closing a tab to the left changed the tab on show | The same tab stays |
| A work pane could stay on "Making a worktree" for good | Freed on every way out, and the fetch has 60 seconds |

### Quitting, in a real window

A debug build ran with a made-up home, its own state folder and two
`/bin/sleep` processes as agents. macOS was asked to quit it by process id.

| | Before | After |
| - | ------ | ----- |
| Agents still running | 2 of 2 | 0 of 2 |
| Socket and `kd` folder left | both | neither |

Afterwards the history had all six chats and the workspace all seven tabs.

An app started on that folder was gone 0.17 s after it was asked. With
`kill -9` both agents ran on, and the next start ended both.

### A save of ten long chats

Ten chats of 500 items each make a `workspace.json` of 4,992 KB. 30 saves
each, on a Mac with a load average of about 40.

| | Held the window's thread, median | Worst |
| - | - | - |
| The write, optimised build | 4.7 ms | 10.4 ms |
| The write, debug build | 79.3 ms | 80.2 ms |
| Now, optimised: the copy handed to the writer | 0.3 ms | 0.7 ms |

The worst was over a frame at 120 Hz, so one thread now writes. It holds
only the newest workspace that waits. The optimised figures are from a test
build at optimisation level 3, not from the release bundle.

### A break and a waiting request

Time under the break cover no longer counts towards the 25 minutes. The whole
wait still ends at 28, because Claude Code stops listening at 30. A request
that had waited 20 minutes when a 15 minute break begins does expire.

### Unverified

- No real Ollama was asked. The checks ran against a stand-in that gives the
  two kinds of list. The field names `remote_host` and `remote_model` are
  from Ollama's API and were not seen in a reply on this Mac.
- A logout and Quit in the Dock were not tried. They call the same method in
  macOS as the request that was.
- The agent that ignores a stop, and the request waiting at a quit, are
  covered by a test of the window's code, not in a real window.
- Writing one long chat to the history still happens on the window's thread:
  1.3 ms, and 8.0 ms at worst.
- A chat whose mark an older build had already lost, and that was closed
  before this change, is in the history as free. Reopening it trusts that.

## 15 December 2026, night: a review of the worklog and the reviews pane

The worklog, the break cover, the reviews pane and the state files were
read for bugs before their first day of real use. The worst ones changed
hours without a word. Each was shown with a made-up case first.

| Found | Now |
| --- | --- |
| Stop pressed before the first tick after a sleep logged the whole night: 15 h where 25 min was right | A gap of over 5 minutes is left out, with a button to count it |
| A new note on a paused entry over midnight took the pause off twice: 1 h 30 min became 1 h | Times that are not changed are kept to the second |
| A line cut short by a crash swallowed the next entry. A cut letter emptied the log and gave old ids again | One way to add a line and one to read them, for every such file but one |
| A break could not be left when its file could not be written | It ends, the tab shows the error, and the write is tried again |
| Projects in folders with one name, such as `main`, shared one row of hours | They are summed by folder, and the folder above is shown |
| A bad time in a calendar feed stopped the app each time it opened | It is refused, read off the window's thread, and never replaces a good copy |
| A review could send another branch than the one on show | The branch and its commit are checked first |

Smaller ones fixed: the tab stayed on yesterday after midnight, words left
in the exit field were there at the next break, a web page kept the
keyboard under the cover, a moved or accented file had an empty diff, a
review was lost when its pane was closed, and a local-only chat in a
subfolder did not stop a review.

### Judgement, not measured

- Five minutes is the line between a late tick and a gap.
- The cover steps aside for a permission request after 20 minutes. The
  clock on a request already stands still under the cover, and the whole
  wait ends at 28 minutes. A break is worth less than an agent's turn that
  fails while nobody can see it ask.

### Unverified, and it matters

- No Mac was put to sleep. The gap is tested by a tick that comes late.
- If macOS slows the timers of a hidden window by more than 5 minutes,
  worked time is left out as a gap. The button gives it back. It was not
  seen and not ruled out.
- The keyboard was not seen to leave a web page in a real window. A test
  checks that the page is told to give it up.
- The cover was not seen to step aside for a real request.
- No real calendar, no real `coderabbit` and no real saved state was used.
- `handoff.rs` in the chat code adds to its own file in the old way, so a
  cut line there can still swallow the next.
- Two copies of the app that write at once can still give one id twice.

### Combining the reviews, the fixes and the documents

Two reviewers who had not written the code read the evening's work. They
reported 30 findings, 8 of them high. 29 are fixed with tests, and one is
written down as a known limit. The worst were wrong hours, agents that ran
on after Cmd+Q, and a chat that stopped being local-only after a restart.

Found while combining:

- A repository kept as `<project>/main` was named "main" and was not found
  by the project list. It now takes the outer folder's name, and its
  worktrees count for it.
- Test data held two real project names. They are made up now.
- The bundle asks macOS not to apply App Nap, which could slow the timer
  while the window is hidden. Unverified: the effect was not measured.

### Measured on the finished build

The Mac was quiet, with a load average of 7 before the run. The full table is in
`2026-12-15-main-app/results.md`. The baseline is this morning's, before any
of the day's work.

| Measure | Baseline | Now |
| ------- | -------- | --- |
| Warm start to first frame, median of 5 | 137.5 ms | 112.7 ms |
| Idle memory, a new window | see the baseline file | 90 MB |
| Go to another project, median | not in that build | 5.55 ms |

The start is not slower. One run each is too little to call it faster.

One real Claude Code turn ran in the finished app, read only, in a made-up
folder: "Read README.md and tell me the port in one sentence." It answered
correctly in 3 seconds. The CLI printed 83,466 input tokens for it. Most of
that is what the CLI loads before the question, not the question.

Got wrong: a first try used `--fresh`, which opens a chat in the home folder.
The agent looked for a README there and listed folder names. Use a layout
file that names the folder for any real turn.

## 2026-12-16: the top bar, themes and a dashboard to tick off

Pete tested the app and sent pictures. What he said decided the work:

- The scrollbar lay over the close marks and the left panel could not be
  sized. Both are fixed.
- A first answer to "separate chats from code" was a switch above the list.
  It was built and tested, then removed the same morning: Pete sent pictures
  of Kraken Desktop and asked for a tab per project along the top. Home holds
  the chats with no project, so the tabs do what the switch did.
- The text looked "weird and clanky". The cause was hinting, not the typeface.
- The dashboard was one long list of old issues. It now has filters and a box
  to tick, with an undo.

Caught in review:

- The Stale filter read `created_at` and `updated_at`. The made-up tracker had
  those names, so every test passed. The real one has `created` and
  `updated`. Reading the tracker's source found it. The made-up tracker now
  uses the real names.
- The app added Codex's cached tokens to its input, which already holds them.
  Older lines in the ledger keep the higher figure.
- Claude Code prints a `utilization` with no unit. It is not shown as a
  percentage.

Not checked by hand: dragging the window by the bar, sizing the rail with a
mouse, and a press on the menu bar mark.

## 2026-12-16, later: a question before a command, and a phone beside the code

- **A command in a new terminal now waits.** `kd term` typed whatever it was
  given. An agent with that tool could have run the tracker's own "done"
  command as Pete. The window now shows the command, the folder and the pane
  that asked, and it runs only after Allow once. A late yes, a closed pane or
  a folder that has gone runs nothing. The check is in the window, so an
  agent cannot go round it with that tool. An agent that has a shell of its
  own can still run commands there.
- **The preview pane.** It shows a running simulator or emulator. Measured on
  a loaded Mac, release build, 20 seconds each: 1.00 new pictures a second
  for iOS and 1.40 for Android, with the app at 2% and 4% of a core. Android
  takes taps and typing. iOS does not: Apple's tools have no command for it.
- A React Native project shows **Preview the app** in its panel. Before that
  the pane could only be found in the palette.

Not checked: the preview with a real React Native app, and a press on the
picture in a live window.

## 2026-12-16, later: reading a pull request in the app

Pete called reviewing pull requests "a real pain point". The queue now opens
a reading screen: files with a viewed mark, a coloured diff, the changed
words, and the lines worth a second look. Lock files and generated files are
folded. It remembers the place, and shows only what is new after a push.

- **Posting takes two presses.** The first shows the account, the pull request,
  the commit and every word. The second posts. No key posts and nothing
  merges. It was tested against a stand-in for `gh`: no real review was sent.
- **Measured**, release build, loaded machine, 5,000 changed lines: 17.0 ms
  median from a scroll step to its frame, 22.8 ms at most, 283 frames.
  `scripts/measure-review.sh` repeats it.
- The first scroll measurement crashed the app. The cause is fixed and has a
  test.
- A real read of this repository's own list took 17.8 s: 119 open pull
  requests in one stack.

The merged build has 902 passing tests and 100 kept pictures.

## 2026-12-16, later: recordings anyone can make again

Pete asked for "a ton of decent demo gifs". The two old ones were made by
hand, showed the first design, and left out everything typed.

- **The app plays a script on itself.** Fourteen short text files say what to
  click and type. One command makes every GIF again from made-up data, so
  they can follow the app when it changes.
- **The presses are real.** A click goes to whatever is under the drawn
  pointer. When a button is missing the recording stops and names the line.
  That caught each wrong script.
- **It cannot reach anything real.** A tour starts only when every agent, the
  tracker and GitHub are stand-ins, and it refuses to press a button that
  posts a review. Tests hold both rules.
- **Empty message boxes** were the known fault of the app's own pictures. The
  text was lost between drawing and the screenshot. The recorder now takes
  the picture while drawing.
- The visual check and the recordings share one file of made-up data. 27 of
  the 100 kept pictures were drawn again after the move, and none changed.

`2026-12-16-demos` has the story with its pictures. Not checked: how the GIFs
look on GitHub itself.

Twenty older evidence pictures showed a real user name, machine name or home
path. Those parts are covered with a grey box. Nothing else in them changed.

## 2026-12-16, evening: touch on an iOS simulator

**What.** The preview pane offers **Control this simulator** for a booted iOS
simulator. It runs Expo Device Hub 0.28.0 beside the app and shows its page
where the picture was, in a web view that may go nowhere but the hub.

**Why.** No tool that comes with Xcode taps or types in a simulator. The hub
was chosen earlier the same day ([ios-control.md](../ios-control.md)).

**Decisions.**

- The hub is installed only on a press, at one exact version, with npm's
  install scripts off and an empty npm settings file.
- It always gets a token, 127.0.0.1 and H.264. After the start, `lsof`
  checks the hub's process group listens on this Mac only.
- The page's address holds the token, so it lives in memory only and prints
  as `Address(hidden)`. The web view keeps nothing on disk.
- Stopping sends SIGTERM and leaves a small shell process to wait a minute
  and then SIGKILL, so quitting never waits. Hubs go in their own list
  beside the agents' one, ended at the next start.
- A simulator that restarts gets its hub back with no press: the hub
  stopped landing taps after a restart in the earlier trial.

**Evidence.** Measured through the app's own pane on a new test simulator,
with a test page in Safari logging each touch: 20/20 and 19/20 taps landed,
typing was exact, the page scrolled, and the picture changed a median of
114 ms after a tap. A new Expo app in Expo Go: 19/20 taps, exact typing,
229 ms. The Mac's load average was over 300. Details in
[ios-control.md](../ios-control.md).

**Defects found on the way.** The self-test's end did not stop a hub, which
then ran on after the app; it does now. The test script once named its state
`__d`, which is Metro's own module loader, and the hub's page did not start.

**Not checked.** A development build, how long a start takes, hours of use,
an Intel Mac and Node.js 20 (the floor chosen, not tried). The page is not
in the app's own pictures, so the GIF shows the steps around it only.

## 2026-12-16, night: both platforms side by side

Pete asked for an Android emulator beside the simulator, to test React
Native apps on both at once.

**What.** **Preview on both**, in the left panel and the palette, opens an
iOS pane and an Android pane, side by side. Each pane is kept to its
platform in the saved layout, and the person may still choose another
device in either. The app looks for Xcode and adb first, away from the
window. A Mac with only one gets that pane and a line naming what is
missing.

**Evidence.** A real run of the release build, with a layout of two
preview panes: the iOS pane showed the test simulator live, and the
Android pane said none was running. The first frame took 171 ms. Tests
cover the choice of device, the saved platform and the one-platform line.

**Not checked.** Android with a real emulator. The emulator refuses a
second, read-only copy of a virtual device while another copy runs without
`-read-only`, and the only one on this Mac was already running and not
ours to touch. The hub lists `--platform android`; touch on Android
through it is not tried. No **Reload both** or **Type on both**: reloading
goes through Metro, and each pane types on its own device.

## 2026-12-16, night: your login or an API key, per agent

Pete keeps his subscriptions and stays logged in, but others pay per token
with an API key. Settings now has a Billing section with both, per agent,
and DeepSeek joins as "OpenCode on DeepSeek".

- **The login is the default, and it is enforced.** Claude Code in print mode
  bills `ANTHROPIC_API_KEY` whenever it is set, even when logged in. On the
  login every agent now starts without the 13 variables that switch it to
  paid billing. Settings names any that are set, never their values.
- **A key lives only in the Keychain.** It reaches one agent's environment for
  one run. Every line that agent prints passes a filter that hides the key, so
  an echoed key never reaches the chat, a log or a saved file. Tests run a
  made-up agent with a made-up key and check each of those.
- **Claude Code says which key it used.** Its own schema lists four values of
  `apiKeySource`. On the login, any key source stops the run at its first
  line.
- **DeepSeek runs through OpenCode's own `deepseek` provider**, with an inline
  config that enables only that provider. `opencode models` with a made-up
  key listed its two models; no prompt was sent. It counts as hosted
  everywhere: never a local-only chat, a sensitive issue or a handoff from
  one.
- Key turns sit on lines of their own on the Usage page and never join the
  subscription figures.

`docs/billing.md` has the rules. Evidence: 941 unit tests pass, among them
the made-up agent that echoes its key, the stripped variables and the stop on
`apiKeySource`. Pictures: `billing`, `billing-key` and `billing-exported`,
dark and light.

Not checked: a real key and a real turn. The Keychain test passed once, run
by hand with the real home folder. Under an empty `HOME` the same test waited
until stopped, so the demo types a key but never saves it.

## 2026-12-16, evening: alerts, and terminals that can call you

Pete asked for alerts "like warp terminal has": a noise, or a highlight on
the tab and the terminal, when an agent waits for input. `docs/alerts.md`
has the rules and the per-agent settings.

### What was there, read from the code at `a6c374b`

| Piece | State |
| --- | --- |
| Chat states and markers | Five states, on the rail, tabs, project tabs and dashboard |
| Banner at a turn's end | Yes, through the notification centre or `osascript` |
| Banner for a chat's permission request | None. Only a `kd term` command posted one |
| Banner title of a local-only chat | Its title went into the banner. A defect: fixed, with a test |
| A turn that ended on a question | Posted as "finished" |
| Terminal BEL, OSC 9, OSC 777, OSC 99 | Dropped. `src/term/events.rs` ignored the bell and the parser drops the OSCs, so a terminal could never call |
| Sound, Dock | None |

### What was built

- The pty is read through a scanner (`src/term/tap.rs`) that finds OSC 9,
  OSC 777 `notify` and OSC 99 in the same bytes the parser gets, also when
  a sequence is split across two reads. ConEmu's `9;4` progress and `9;9`
  folder are not messages. The bell comes from the parser itself, so a BEL
  that ends a title sequence does not count.
- A terminal that asks needs you until you type, paste or click in it.
  Showing its tab does not clear it. The terminal you type in is never
  marked, so tab completion bells do nothing.
- The waiting pane gets an edge in the waiting colour, "Needs you" in its
  title bar and the ring wherever chats show one. Cmd+J and the dashboard
  include terminals. Nothing moves; the Dock bounce is skipped with Reduce
  Motion.
- Sounds are macOS's Glass (needs you) and Tink (finished, off by
  default), at most one in five seconds. A terminal may sound twice, then
  once each 30 seconds. Calls fold in the reader thread, so a bell loop
  sends one event at a time to the window.
- Settings has an Alerts section with a Test button, and a list of each
  agent's own setting with a Copy button. `[notifications] enabled =
  false` still turns every banner off.

### Measured

`cargo run --release --example output_speed`, on this Mac with a load
average near 650 from other agents' builds:

| Output | Parser alone | Scanner and parser | Scanner alone |
| --- | --- | --- | --- |
| `seq`, 23 MB | 31 to 36 MB/s | 25 to 32 MB/s | 1305 to 1636 MB/s |
| Coloured with links, 45 MB | 76 to 94 MB/s | 64 to 90 MB/s | 654 to 1272 MB/s |

Three runs gave a cost of -2% to +35% for the same input, so the A/B
difference is noise on this machine. The scanner alone runs 15 to 40
times faster than the parser, which puts its share of the reader's work
at a few per cent. Not measured: an idle machine, and `scripts/bench.sh`,
which runs on Linux only.

### Seen working

- The GIF (`scripts/record-demos.sh alerts`) runs a real shell: `printf
  '\e]9;Build finished, 3 tests failed\a'` after `sleep 3` in the right
  terminal, while the left one is typed in. The frames show the edge, the
  ring, "Needs you: the terminal says ..." in the title bar, the count on
  the Dashboard row, Cmd+J going back, and the edge gone after `clear`.
- Three new visual check scenes, dark and light: `alerts`, `alerts-list`
  and `alerts-settings`. The first drafts showed this Mac's user and
  machine name in the shell prompt. They were deleted, and the scenes now
  set a plain prompt first.
- Each of the nine commits passes `cargo fmt --check`, clippy with `-D
  warnings` and the tests on its own. One full run on the last commit had
  one failing test under the load, which passed in four reruns. Which test
  it was is not known.

### Not checked

- A real banner, a real sound and a Dock bounce: every run here is quiet
  by rule. The Test button was not pressed by a person.
- The Alerts settings picture is cut off below "Quiet during a break": the
  screen limits the window's height. Scrolling the panel from the
  self-test did not work and was dropped.
- Whether Claude Code's `terminal_bell` and Codex's `osc9` reach a Krang
  Desktop pane when the agents run for real. The lines come from their
  docs; no agent's settings were changed on this Mac.
- Warp's page on agent notifications answered 404. Its Claude Code plugin
  (MIT) was read and nothing was copied.

## 2026-12-16, later: finding an old chat by what was said

Pete wanted to find old chats by what was said in them. The history kept
every chat, and a search function existed, but nothing called it.

- **Cmd+Y, the rail and the palette open Search chats.** Words match in any
  order, quotes keep a phrase, and case and accents do not matter. Filters:
  this project or every project, the agent, and who said it.
- **Enter opens the chat at the message**, with the words marked and a find
  bar over it. Up and Down move between matches. An open chat is shown, not
  opened twice. Cmd+F gives the same bar in any open chat.
- **The window never waits.** The search runs on its own threads, a new key
  stops the search before it, and a late answer is dropped. A plain read of
  102 MB of made-up chats took 664 ms, over the 150 ms aim, so a word index
  in `chats/search.idx` now picks the chats to read. Two rare words: 31 ms
  for every result. Words in every chat: first result 37 ms, all 664 ms.
  Peak memory 83 MB. The Mac was under heavy load from other work.
- **Privacy.** Nothing leaves the Mac and no model is asked. A chat held to
  local models shows as `Title hidden` until Show held chats is pressed.
  `kd` has no command that reaches the history. The index has the chats'
  file permissions, and deleting a chat takes it out at once.

Not checked: that the "cold" run read from the disk, the index size for real
chats, and the look of the GIF on GitHub. While a message is marked its
Markdown is not drawn. The rail's Earlier list shows held chats' titles,
which the search does not: that list predates this work and is unchanged.

## 2026-12-16, evening: a page for the plugins in each agent

Pete asked whether to remove every plugin he does not understand or use,
since they cost tokens. Nothing showed what was installed where, or what it
cost.

- **What.** A Plugins page, from a quiet row under Home and the palette. A
  row per plugin, joined across agents, with each agent's version, what it
  adds, which tools its skills ask for, and what deserves a look: hooks, MCP
  servers and grants with no limit. Your own plugins come first, picked by
  `[plugins] own` in `settings.toml`. `docs/plugins.md` has the rules.
- **Figures.** Only Claude Code gives a token figure (`claude plugin
  details`). Every sum says it is Claude Code's. Codex, Antigravity and Qwen
  Code say "not given". OpenCode has no list command.
- **Actions** ask first with the exact command, then run it with a time
  limit, show the CLI's own words when it fails, and read that agent again.
- **Evidence.** Each CLI's list, details and help output was read on this
  Mac. The actions ran for real only against throwaway config folders with a
  made-up plugin: `CLAUDE_CONFIG_DIR`, `CODEX_HOME` and `HOME` for `agy` and
  `qwen`. That found that `agy` and `qwen` read `--` as a name, so ids are
  checked to start with a letter or digit instead, and that `claude plugin
  details` exits 0 for a plugin it cannot find.

Not checked: whether a plugin is used, which no CLI here says; Gemini's
extensions; a real update that fetches a new version.

## 2026-12-17, morning: one prompt to several agents, side by side

Pete asked for a way to compare models on the same prompt, and to keep
sets of prompts that check the answers.

**What.** A **Compare** tab, in the rail and the palette. Tick 2 to 4
agents, type one prompt, and each answer streams into its own column, with
the model, the wall time, and cost and tokens only when the agent's own
output reports them. Each column has a Best pick and a 1 to 5 score.
**Eval sets** run a saved list of cases, each a prompt with `contains`,
`pattern` or `command` checks, into a table of pass and fail per agent,
with totals and the median time. Runs and sets are JSON under
`compare/` in the state folder, and earlier runs open again from a list.

- **One guard for a prompt kept on this Mac.** The same rule a held chat
  uses greys out every hosted agent with its reason, and is asked again
  just before each agent starts. Removing either half makes the window
  test fail: with the check at start gone, a made-up Claude Code ran on a
  kept prompt.
- **A command check never runs without a yes** to the set as it is. Any
  change to the set asks again.
- **No new credential handling.** Each agent runs on its login or the key
  chosen for it in Billing, read only, in an empty folder.

`docs/compare.md` has the rules. Evidence: three window tests run made-up
agents through the real runner (a comparison, an eval table, the kept
prompt), beside unit tests for the checks, the store and the guard.
Pictures: `compare`, `compare-local` and `compare-eval`, dark and light.

**Not checked.** A real agent on a real prompt: every run here was a
made-up script. Answers show as plain text, not Markdown.

## 2026-12-17, afternoon: PR feedback, notes kept as ground truth

Pete asked for his review notes to build up as data for judging AI code
reviewers, the reviewer study in CTE-321 to CTE-324.

**What.** Each line note now takes a kind, **Fix now** or **Follow-up**, and
an optional category and severity, one press each. Once GitHub says the
review was posted, each note goes to `pr-feedback.jsonl` in the state
folder. A follow-up also runs `krang issue add` once, unapproved, with the
label `pr-feedback`. A **PR feedback** tab lists the notes with filters,
reads what became of each from GitHub (fixed by a later commit, resolved,
answered, merged), marks which CodeRabbit found within 3 lines, and exports
CSV and JSONL for the study.

- **Drafts never count.** A note is written only after the post succeeds.
  A screen test keeps a note, fails a post, then posts: only the posted
  notes with a line are in the file.
- **A failed issue keeps the post.** The page says why, and the note keeps
  the reason. Tested with the stand-in tracker refusing.
- **Still one write to GitHub.** The outcome read is one GraphQL query and
  one compare per commit. A test runs it through a wrapper that logs every
  `gh` command: two queries and one compare, no write.
- **Export drops other owners** a second time, whatever the file holds.

`docs/pr-feedback.md` has the rules and the columns. Pictures:
`reviews-feedback` and `review-note-kind`, dark and light.

**Not checked.** A real pull request on GitHub: every read here was the
stand-in. Real `krang issue add` was not run; its flags were read from the
tracker's source. Issues get the tracker's default sensitivity and no
project, which Pete may want to change.

## 2026-12-17: a colour and a tick for each calendar

Pete adds several calendars, such as a family one and an availability one
for work blocks, and could not tell them apart or hide one without
removing it.

**What.** The Calendars list gives each calendar a checkbox, labelled
with its name, and a dot that opens eight colours. An event wears its
calendar's colour as a faint fill with a solid edge, in the week, the day,
the whole-day strip and the Worklog tab's day. A new calendar takes the
first colour no other has. An unticked calendar is still fetched and
kept, but its events leave every view and its time is free to plan on.

- **Kept apart from the links.** Tick and colour are in
  `calendar-looks.json`, by name. A test reads the file and finds no link.
  A calendar in `settings.toml` may give `colour` and `shown`. A choice
  in the app wins, and `settings.toml` is never written.
- **Readable in every theme.** The edge is at least 3:1 against the pane
  and the text at least 4.5:1 on the fill, in all eight themes. Green is
  left out, as worked hours use it.

Evidence: window tests hide a calendar from the week and the day and plan
in its freed time, give two new calendars two colours, and read both
choices back in a new pane. Pictures: `calendar`, `calendar-narrow`,
`calendar-list` and `worklog`, dark and light, with a third calendar
hidden.

**Not checked.** A real Google calendar. The colour list was clicked in
tests, not by a person.

## 2026-12-17, afternoon: a Chat and Code switch in the rail

Pete asked for a switch between personal chats and code work, like the one
in other chat apps.

**What.** Two parts at the top of the rail, **Chat** and **Code**. At Home,
Chat lists the chats with no folder and Dashboard, Calendar and Worklog.
Code lists the chats and terminals in a folder and Reviews, Compare and
Plugins. Usage is on both. A new chat on Chat starts with no folder, read
only; on Code it starts where the focused pane works. Cmd+Shift+M and the
palette switch too, and the choice is kept in `preferences.json`.

- **Only the rail is filtered.** No tab closes, and the tab on show is
  always listed, so the switch never hides the pane in use.
- **A project is Code.** Its rail lists everything in it, and Chat from a
  project goes Home.
- **Search chats is not filtered.** Cmd+Y finds a chat from either side.

`docs/chat-code.md` has the rules. Evidence: five window tests (each side's
rows and chats, the choice kept and read back, the tab on show kept in
sight, where a new chat starts, Chat from a project) and a unit test for
the folder rule. Pictures: `rail-chat` and `rail-code`, dark and light.

**Not checked.** The hero and plugins demo tours were changed to press
Code first, and were not recorded again.

## 2026-12-17, late morning: a design note for projects in the rail and imported chats

Harness and model: Claude Code, Claude Opus 5.5. Issue CTE-327, claimed
from Krang Work. The issue asks for a design note and rail pictures before
any import work, so this entry has no code.

**What.** `2026-12-17-rail-design/README.md` proposes the rail, the import,
the Source filter, Continue in a new chat and the privacy rules, with a
test for each acceptance criterion. Four pictures show Home and a project,
dark and light.

- **The pictures are drawings, not the app.** `mock.html` uses the app's
  colour tokens and fonts and is drawn by headless Chrome. Drawing the real
  rail first would have meant building it before the owner chose between
  the layouts.
- **One choice goes back over 16 December.** That day replaced a sidebar of
  every project with a tab per project. The note keeps that, and puts the
  grouped list on Home's rail only.
- **No real data was read.** The note says what is unverified because the
  real archive was not opened, such as what `folder` holds for Claude rows.

**Waiting on.** Five decisions in the note's last table.

## 2026-12-17, afternoon: past chats imported, searched and carried on

Harness and model: Claude Code, Claude Opus 5.5. Issue CTE-327. Pete
agreed the five design decisions in one word. A handoff from the build
session then said the rail groups wait for its Chat / Code switch, so this
entry covers everything but the rail.

**What.** Settings has **Import past chats**. It reads the archive that
`[import]` in `settings.toml` names and copies each chat into the history,
read-only, marked with its source. Search chats has a Source filter and
Show noise. An imported chat has no message box: **Continue in a new chat**
opens a chat beside it with a draft built from the text. `docs/imported-chats.md`
has the rules.

- **One rule changed while building.** The design put "folder names a
  project" before "client goes to Archive". A client chat whose folder
  named a cteic repo would then have landed in that project. Client now
  comes first, and a test holds it.
- **The archive is only read, and a test proves it.** The test copies the
  made-up archive, makes every file and folder read-only, imports twice,
  and compares every byte. The second import writes nothing to the history
  either.
- **A held imported chat carries on held.** A window test continues one and
  checks that every agent the new chat offers runs on this Mac.
- **Clippy caught a size problem.** The origin made every chat pane's spec
  larger, so it is boxed.

**Measured.** `cargo test --locked`: 1,074 library tests pass, 13 ignored.
`cargo clippy --all-targets --locked -- -D warnings`: clean.

**Not checked.**

- A real archive. Nothing here read it, so its date format, its `folder`
  values and its import time are unverified.
- Whether the draft shows in the message box of the live app. In the
  self-drawn picture the box grows to fit the draft but no text is drawn.
  The hand-off picture of 15 December shows the same, so it is not new.
- The rail: groups, Archive row and counts wait for the switch.

## 2026-12-17, afternoon: commit, push and open a pull request from a branch

Pete asked for the steps between a finished branch and its pull request.

**What.** An open local branch in the reviews pane has three buttons, one
each for a commit, a push and a pull request. Each opens a page that shows
exactly what would happen. Only that page has the button that does it, and
no step starts the next.

- **What was shown is what is done.** Each button looks again first. A
  branch, a ticked file, `origin` or GitHub that moved is refused, with the
  reason.
- **Staged work is not swept in.** The commit takes the ticked files only.
  What was staged and not ticked is named and stays staged.
- **A hook that fails leaves nothing behind.** The page shows what it
  printed, and the message stays.
- **No way to force.** No forced push, no skipped hook, no push to `main`,
  `master` or the default branch, and nothing for another owner.
- **A pushed branch stays in the list** until its pull request is open. It
  was compared with its own copy on `origin`, so it left the list at once.

`docs/reviews.md` has the rules. Evidence: tests in temporary repositories
with a bare repository for GitHub, reached through `scripts/fake-ssh`, and
`scripts/fake-gh` for the pull request. Pictures: `ship-commit`,
`ship-commit-shown`, `ship-push`, `ship-open` and `ship-open-shown`, dark
and light.

**Not checked.** No push and no pull request was made on the real GitHub.
The message and text boxes look empty in the pictures: the window capture
misses text in an editor, in the Compare pictures too. The same page drawn
by the test renderer shows it.

## 2026-12-17, afternoon: what is known before a merge

Pete asked for one screen to answer "is this safe to merge?".

**What.** The **What it is about** page now lists the facts for a pull
request or a branch: files changed and not read, checks, silenced checks,
open threads, conflicts and how far behind. Each line opens its source.
There is no verdict and no merge button.

- **Unknown is a state of its own.** A skipped or neutral check read as
  passed before. It is unknown now, here and in the queue.
- **Gaps are named.** The page counts the checks, threads and files that
  GitHub has and the app did not read.
- **A trial merge on this Mac** answers for a branch, and for a pull request
  that GitHub has not worked out. A test found that `git merge-tree` ends
  with 1 both for a conflict and for a commit it does not have. The second
  is an error, and never "no conflict".

`docs/reviewing.md` has the rules. Evidence: six page tests, and one test
in a temporary repository that also checks nothing is written to it.
Pictures: `review-about` and `review-about-branch`, dark and light.

**Not checked.** A real pull request was not opened on this page.

## 2026-12-17, afternoon: a worktree for any chat, and a safe way to remove it

Pete asked for any project chat to be able to work in its own worktree, and
for a way to clean up afterwards (CTE-331).

**What.** An empty chat in a git repository has two choices: **Project
folder**, the default, or **Its own copy**. The copy is made when the first
message is sent, and the header says the folder and branch. **Worktrees**
lists every worktree of a project with its branch, unmerged commits, unsaved
files, what is pushed, what is open in it, its age and its size.
**Remove...** previews and a second click removes. **Clear build output...**
does the same for cargo's `target` alone.

- **A failed copy never falls back.** The message waits until the worktree is
  there. If git refuses, nothing is sent, and only a button press goes back
  to the project folder.
- **Every refusal is checked twice,** at the preview and again at the click,
  so work that appears between the two stops the removal.
- **A program that runs from the folder stops it too,** not only one that
  works in it. The app asks `lsof` and names the program. If that check
  fails, the removal is refused.
- **Git is silent about ignored files,** so the preview names the ones that
  look like a person's own, such as `.env.local`.
- **The first layout was wrong.** The empty chat cut off the text that says
  `.env` is not copied. The picture showed it and no test did. The choice now
  sits above the message box, and a narrow picture keeps it there.

`docs/guide.md` has the rules and `docs/worktree-layout.md` what git itself
does. Evidence: tests on temporary repositories for each refusal, window
tests that click through both flows, and the pictures `worktrees`,
`worktrees-refused`, `worktrees-remove`, `worktrees-clear`,
`worktrees-removed`, `own-copy`, `own-copy-narrow` and `own-copy-sent`, dark
and light.

**Not checked.** Removal was never run on a real project's worktrees, and no
real agent was started in a new copy.

## 2026-12-17, evening: a graph of questions, claims and evidence

Pete asked what happened to the discourse graph that was to link projects
and ideas. The first version drew one from a notes folder, and it left with
that version. The tracker had since gained nodes, and held none.

**What.** A **Graph** tab in the rail and the palette. It lists the
questions, claims, evidence and decisions kept in Krang, by project, with
every link read from both ends. Chat and Code are two views of one store,
and a link may cross between them. **Needs work** lists what is missing: a
question with no answer, a claim with no evidence, a decision past its
review date.

- **One store, not two.** Two graphs were asked for, and they overlap. The
  tracker refuses a link between stores, so the domain of a node picks its
  side and the store stays whole.
- **An unknown domain is private.** It goes to Chat, so a new one is never
  taken for code work by mistake.
- **Two counts, no score.** A claim says `1 for, 1 against`. A single number
  would hide that it is contested.
- **The source comes before the text**, and reject is as near as confirm.
  In published experiments people took a model's suggestion too readily.
- **An agent reads none of it here.** `kd panes` says only `graph`.

`docs/graph.md` has the rules. Evidence: unit tests for the sides, the
links, the gaps and the filters, pane tests over `scripts/fake-krang`, and
a window test that opens every made-up node and finds no title in what `kd`
is told. Pictures: `graph` and `graph-open`, dark and light.

**Not checked.** The pane over the real tracker, and a store of hundreds of
nodes.

**The drawing.** Opening a node now draws what is at most two links away.
It runs from left to right, evidence to claim to decision, so its shape says
how well a decision is held up. Nodes are ordinary buttons placed over a
canvas that draws only the lines, so titles wrap and a test can press them.
At most 50 nodes are drawn. The canvas is a feature of iced and adds the
`lyon` path crates.

**The map.** The first build opened on the list, and drew a node only once it
was pressed. Nothing on screen said so. Pete opened it and asked where the
graph was. The pane now opens on a map of every node in view, with the list
one press away. The 50 node limit stays: past it the pane lists the nodes and
asks for a filter. Pictures: `graph`, `graph-list` and `graph-both`.

## 2026-12-19: the projects in Home's rail, under their groups

Harness and model: Claude Code, Claude Opus 5.5. Issue CTE-327, the last
part of it. The Chat and Code switch had merged, so the groups went on top.

**What.** Home's rail lists projects under headings from `[rail]` in
`settings.toml`. The switch picks which groups show. The app's own pages
moved under one closed **App** heading. The Archive opens to its newest
chats. A personal folder opens on a chat, its notes and the calendar.

- **The hold is on the folder, not the list.** The same file that draws a
  lock decides which agents a chat offers. It is checked when a chat is made
  and again after every message, so a chat moved into a held project's tab,
  or open when the file changed, is held too.
- **The file can add to the hold and not take away.** The five personal
  domain folders are held in code.
- **No test looks at the real folders.** The default sources path is a
  made-up one in a test build, so not even their existence is read.
- **A name that matches nothing is said.** Settings lists it.

Three glyphs (a lock, a pin, an archive box) were added to the icon font
from the same Lucide version. The other 37 are unchanged, outline by
outline.

Evidence: 6 tests of the rules in `src/shell/rail.rs` and 6 window tests in
`src/app/groups_tests.rs`. Pictures: `rail-groups`, `rail-groups-code` and
`rail-personal`, dark and light.

**Not checked.** The owner's own `settings.toml` and real folders. The hero
and plugins tours now press App first, and were not recorded again.

## 2026-12-19: diffs side by side where there is room, and Reviews takes the switch to Code

Pete prefers a diff side by side when there is space. Pete also saw Reviews
listed under Chat in a picture, and asked why.

**What.** A diff opens side by side where each side fits 50 characters, and
as one column where it does not. Going to a page of one side moves the Chat
and Code switch to that side, and so does opening the window on one.

- **The first rule was wrong.** It split any pane 700 or wider. The
  pictures showed prose wrapping mid-word at 1280, so the rule counts
  characters now.
- **A choice still holds.** After `d`, the diff stays as chosen at any
  width, and the next review opens the same way.
- **Reviews was always a Code page.** The switch stayed on Chat when the
  page was opened from there, so the rail listed it under Chat.

`docs/reviewing.md` and `docs/chat-code.md` have the rules. Evidence: a test
of the widths, the changed test of the switch, and 50 redrawn pictures of
the Code pages, which differ only in the rail.

**Not checked.** No test opens a saved window on Reviews. The pictures do.

## 2026-12-19, evening: a window keeps the side it was left on

The entry above says that opening the window on a page moves the switch to
that page's side. That rule is taken out again.

**Why.** Choosing Code while the dashboard is on show is how the Code
projects are browsed beside it. The rule put the switch back on Chat at the
next start. The picture `rail-groups-code` showed it: it came out as Chat.
Going to a page still moves the switch. A start does not.

Evidence: `rail-groups-code` matches again, and the made-up Reviews scenes
keep Code in their preferences, as a person who went to Reviews would have.

## 2026-12-19, evening: the first use on real projects

Harness and model: Claude Code, Claude Opus 5.5. Issue CTE-327. Pete imported
1,258 past chats and opened a personal folder. Four things were wrong.

- **Panes drew past their edge.** With Settings open, the notes pane's
  buttons ran under the panel. The made-up pictures never had a personal
  folder and Settings open together. A notes pane under 440 wide now shows
  its list or its note, one at a time. The calendar puts its date on a line
  of its own, and a short one puts its notes behind a press. A scene and two
  tests hold it.
- **Settings was one long list.** It has five pages now: Look, Privacy,
  Alerts, Agents and Chats. An agent with nothing to choose is only named.
- **Code projects had tabs on the Chat side.** Each side now has its own
  tabs, and a switch goes back to where that side was left.
- **Every earlier chat read `Title hidden`.** Hiding suits a shared screen,
  not a whole list. One press shows them, and the choice is kept. An agent
  that asks `kd` is still never given them.

Pictures: `rail-personal-settings` and `settings-privacy` are new.

## 2026-12-19, night: an agent that can edit is kept out of the private folders

Harness and model: Claude Code, Claude Opus 5.5. Issue CTE-340.

**What.** A hosted agent in edit mode cannot read the chat archive, the
app's kept chats or a folder held to this Mac. An agent on this Mac can.

- **One wall for most agents.** A rule for each agent's file tool would miss
  its shell, and some agents have no such rule. macOS refuses the paths to
  the whole process instead.
- **Codex needed another way.** Its shell has a macOS sandbox, and one
  cannot start inside another. It gets its own profile with the same paths.
- **Moving a folder would be a way round.** So the rule refuses moving a
  private folder, or one that holds it, as well as reading it.
- **It costs something.** `ps` and a second sandbox do not start behind it.

Evidence: a test that tries links, moves and hard links on macOS itself, a
stand-in agent that works behind the wall, a window test on the made-up
archive, and one real turn each on Claude Code, Codex and Antigravity.

`docs/read-guard.md` has the rules and what they cannot cover.

**Not checked.** Gemini CLI and OpenCode. A real project that needs `ps`.

## 2026-12-20: past chats sorted by subject

Harness and model: Claude Code, Claude Opus 5.5. Asked for by Pete after
pinning two folders that sit inside personal domains.

**What.** `[[subjects]]` in `settings.toml` names a folder inside a domain
and the words that mean it. The importer puts a matching chat there. A
second import moves the ones already imported.

- **Words, not a model.** The rule can be read and changed, and no chat is
  sent anywhere to be sorted. It will miss some chats and take a few wrongly.
- **A table of its own.** `[import]` refuses a key it does not know, so a
  key in it would have stopped the import in every older build.
- **Held as before.** A folder inside a held domain was not itself held by
  the importer's rule. It is now, so a sorted chat stays on this Mac.

Evidence: tests on the made-up archive. The real one was not read, so how
well the words fit it is not known.

## 2026-12-19, night: a usage bar, a strip of icons, and tabs that belong to the open place

Pete looked at a mock of the whole window and said to build it. Three
changes, one commit each.

**What.**

- **A bar along the bottom.** Each agent whose CLI printed a share has its
  mark, a meter, the share used and the time left. The right end counts the
  chats in each state and how long agents ran today.
- **A strip of icons at the far left.** One icon for each of the app's
  pages, on both sides of the Chat and Code switch, with Settings at the
  foot. The Dashboard row and the App heading left the rail.
- **The top bar has the open place's tabs.** Its left names the place. The
  rail lists the projects in a project as it does at Home, and is where
  another one is chosen.

**Why each choice.**

- **No figure is made up.** An agent with no share printed has no mark in
  the bar. With no share from any agent the bar says "no allowance read
  yet" beside the tokens of today. Reviews has no count until a Reviews
  page has read the pull requests.
- **The usage figure left the top bar.** It showed the same share, or the
  same tokens of today, and opened the same panel.
- **The mock had no Chat and Code switch. The app keeps it.** Going to a
  page from the strip still moves the switch to that page's side.
- **Nothing saved changed, and no key changed.** A tab still belongs to a
  project in `workspace.json`. Cmd+1 is still Home and Cmd+2 to Cmd+9 the
  projects, though a wide window no longer shows that order.
- **A narrow window is as it was** above the bar: it has no rail, so its top
  bar keeps a tab for each project.
- **The panes of a tab are still listed**, under "This tab" in the rail.

Evidence: 6 window tests in `src/app/usage_bar_tests.rs`, 5 in
`src/app/strip_tests.rs`, 5 new ones in `src/app/places_tests.rs` and 1 of
the rule in `src/shell/spend/standing.rs`. 194 of the 196 pictures in
`tests/visual` were redrawn from one full run: every scene has the bar or
the rail. The two of the break cover did not change. `project`,
`rail-groups-code`, `reviews` and `glance` show the result best.

**Not checked.** The demo tours were edited to press the new places
(`hero`, `plugins`, `usage`, `alerts`, `projects`) and were not recorded
again, so the gallery and the pictures in `docs/images` show the old
window. No picture shows an agent with two limits or one that is used up:
the tests do. The bar reads the real clock in most scenes, so it says "No
agent time today" beside a made-up worklog that has some. Cmd+1 to Cmd+9
in a wide window is a call for Pete: places as now, or the tabs in the bar.

## 2026-12-20: the keys stay, and each side's place meets the new bar

Pete chose to keep Cmd+1 to Cmd+9 on Home and the projects, and to refine
later. Two changes had landed meanwhile: each side of the switch keeps its
own place, and Settings has five pages.

- **A wide window has no project tabs to split by side.** Its bar has the
  open place's tabs. What stays of the other change there: a switch goes
  back to where that side was left, and the keys count that side's projects.
- **A narrow window is as that change left it**: every project in its bar.

Evidence: the pictures were redrawn from one full run after the merge.

## 2026-12-19: chart maths in its own crate, and a 7-day mean on the usage pane

Pete wants the charts Foundry has on the web in the Rust apps too: usage
first, then finances, fitness and crypto.

**What.** `crates/charts` holds the maths behind two Foundry charts, ported
from TypeScript: a linear scale, round ticks, daily counts, bars with a mean
line, and Sankey layout with its marks. It draws nothing and depends on
nothing. The usage pane's daily chart is now painted on a canvas from that
geometry, with a line for the mean of each day and the six before it.

- **The two agree.** A script in Foundry writes what the TypeScript returns
  for fixed inputs: 10 daily series, 10 bar and line charts, 6 Sankey
  diagrams. Rust gets the same inputs. Coordinates match within 0.01. Path
  text and sentences match to the character, on the first run.
- **The test can fail.** With the bar gap changed from 0.15 to 0.2, the bar
  test failed: `a quarter by day: Rust 45.48, TypeScript 45.11`.
- **Two roundings needed care.** JavaScript rounds a half up, and Rust away
  from zero. JavaScript writes 0.25 to one place as "0.3", and Rust as
  "0.2". Both have their own function and a test.
- **The repo is a Cargo workspace now.** `default-members` names both
  crates, so the three check commands cover the new one unchanged.
- **Numbers stay as text.** The mean is in the note over the chart and in a
  new column of the table. Pointing at a column writes its day over the plot.

Evidence: 64 unit tests and 4 parity tests in the crate, 7 new tests in the
app, and pictures `usage-daily`, dark and light. The four other usage
pictures were redrawn, because the chart's height changed.

**Not checked.** The pointer readout has no test of its drawing, only of
which column the pointer is over. No Sankey is drawn yet. A grapheme of
several characters can be cut by a Sankey label, where the TypeScript
keeps it whole.

**One thing a reader may misread.** The made-up ledger starts on 16
November, so the line starts low: six days of nothing are in its first mean.
That is the mean per calendar day, as designed, and it is not flagged as
partial.

### Later the same day: a dashed start and a flow diagram

Pete answered both open questions with yes.

- **The line is dashed where the ledger is young.** The mean now starts on
  the day of the first turn ever counted. The first six days are means over
  the days since, drawn dashed, and days before the ledger have no line.
  With a ledger three days old, the note reads "The mean over the 3 days
  counted so far is 3,033 tokens a day", and the table reads "3,033 over 3
  days". This is `mean_from` in the crate. The TypeScript has no such
  option, and with it unset the two still agree on every fixture.
- **The usage pane has a flow diagram.** "Where the tokens went" draws the
  chosen window as agents, then models, then projects. A model takes its
  agent's colour. Past eight models or projects, the smallest are added up
  as "Other". Pointing at a mark lights every route through it and writes
  its sentence, such as "Codex to gpt: 300 of 300 (100.0%)". A click keeps
  it lit. Every band is a row in a table behind "Show the flows".
- **A canvas has no elements, so the crate finds the mark.**
  `sankey_mark_at` takes a point and returns the node or ribbon there. A
  ribbon thinner than 4 pixels is treated as 4 pixels thick. Where two
  ribbons cross, the one drawn last wins.

**Pointer events are tested, drawing is not.** Tests send moves and clicks
to both canvases and check what is pointed at and what is kept. Example: a
click on Codex keeps it, a second click lets it go. No test looks at the
pixels drawn while the pointer is over a mark.

### Later again: the web charts had moved, and the port followed

Pete deferred the open decisions and asked for the work to carry on.

- **The web charts merged with eight changes the port lacked.** Examples: a
  link id is now percent-encoded, so `a->b` to `c` and `a` to `b->c` differ.
  A column with 30 nodes gets a smaller gap, so every ribbon keeps a
  thickness. A drawing smaller than its margins gives no negative sizes.
- **The old fixtures did not show it.** The regenerated file was identical,
  byte for byte, because no case reached the new code. Eight cases were
  added. Rust failed two of the four parity tests on them, then passed all
  four once the changes were ported.
- **`dev` was merged in.** The usage pictures were redrawn on the merged
  build and repeat at 0.000%.
