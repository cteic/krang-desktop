# The planner

The planner answers one question before a night of work: of the issues I
mean to start, which fit, on which agent, and in what order. It is a
section of the work pane called **Plan**. It plans. It starts nothing.

Krang Work stays the tracker. The planner keeps one small file of its own,
the queue: issue ids in an order, with the agent chosen for each.

## Nothing starts by itself

The only way a task begins is the button it always was: **Start with
...** on an issue, pressed by a person. A queued item carries the same
button. It opens a chat in a new worktree with the issue typed in and not
sent, read only, exactly as from the list of issues.

The planner has no timer, no scheduler and no background runner. It never
launches a chat, never sends a message, and passes no permission flag to
any CLI. "Running a queue unattended: not built", below, says what would
have to be decided first.

## What it reads

| Source | What | How |
| --- | --- | --- |
| Krang Work, open issues | approval, status, sensitivity, labels, estimates, who holds it, what it waits on | `krang issue ls --json --limit 500`, as the work pane already did |
| Krang Work, finished issues | the estimate and what each run logged | `krang issue ls --json --status done --limit 500` |
| `plan-queue.json` in the state folder | the queue | read and written by the app |
| `quota-history.jsonl`, `limit-hits.jsonl` | each agent's last printed allowance and refused turns | read only |
| `ledger.jsonl` | tokens per finished chat turn | read only |
| `settings.toml`, `[planner]` | the window, a cap on hours, how many at once | read only |
| `git log` in a started item's folder | commits since it started | read only, no network |

It writes one file, `plan-queue.json`. It never writes to the tracker.

### Tracker fields the reader assumes

The app was not run against the real `krang` program for this work. The
fields below are read from the listing if they are there. Their names come
from the tracker's connector, which shows the fields exist. Whether the
command line prints them, under these names, is **unverified**. A field
that is missing reads as "unknown" and the planner then says less. It
does not fail.

| Field in the JSON | Read as |
| --- | --- |
| `labels` | a list of words |
| `estimate_agent_hours` | the predicted agent hours, a number above zero |
| `estimate_tokens` | the predicted tokens of every kind, a whole number above zero |
| `appetite_days` | the owner's budget in days. Read and kept, shown nowhere yet |
| `runs` | a list, one entry per logged run |
| `runs[].actor` | who ran it, such as `claude-code` |
| `runs[].model` | the model id. Read and kept, used nowhere yet |
| `runs[].agent_minutes` | minutes of agent time |
| `runs[].tokens_in`, `tokens_out`, `tokens_cache_read`, `tokens_cache_write` | added up to the run's tokens |
| `runs[].cost_usd` | the cost. Read and kept, used nowhere yet |

Also assumed: that `--status done` is a flag of `krang issue ls`, and that
finished issues are left out of the plain listing. If the flag does not
exist, the Plan section says the history was not read and sizes nothing
from it.

`scripts/fake-krang` prints the same fields with made-up values, so the
pictures and the self-test show a history.

## How a size is suggested

The code is `src/work/estimate.rs`. Two figures are sized apart: agent
hours and tokens.

1. Take the finished issues that have an estimate, at least one run, and
   runs by one worker only. An issue two workers ran says nothing clear
   about either, so it is left out.
2. Leave out an issue when any of its runs did not log the figure. A run
   with no minutes is unknown, not zero, and a total with a hole in it
   would be too low.
3. For each remaining issue: actual divided by estimate. Per worker, take
   the median of those ratios and the 25th and 75th percentiles.
4. With fewer than five such issues (`MIN_SAMPLE`), give no ratio. Say
   "not enough history" with the count, and plan at the estimate as it is
   written.
5. With five or more, the planned size is the estimate times the median.

A line then reads:

> estimate 2 h; past issues on Claude Code took 1.5 to 2.0 times their
> estimate (median 1.8, 6 issues): plan for about 3 h 30 min

An issue with **no estimate** gets one thing at most: what finished
issues sharing one of its labels took, as a median with the count, when
at least five share it. Otherwise it gets no figure and is not placed.

The app's own ledger is a second source and is named as such. It gives
tokens per finished turn of an agent in the pane's project, when it holds
five turns or more. It does not say how many turns an issue takes, so it
sizes no issue. It is shown under the totals for scale.

## The queue

The code is `src/work/queue.rs`.

- An issue may be queued when it is approved, open, not waiting on an
  open issue, not held by a worker and not in review. **Queue for ...**
  shows only then.
- A sensitive issue takes only an agent whose model runs on this Mac. It
  is the rule **Start with ...** uses, checked when the item is added,
  when its agent is changed, and each time the plan is drawn.
- An issue is in the queue once.
- **Up**, **Down**, **Change agent** and **Remove** change the order, the agent
  and the list.
- An item whose issue later loses its approval, becomes blocked or is
  closed is never dropped. It moves under **No longer runnable** with the
  reason, until the person removes it.
- The file is written to `plan-queue.json.tmp` and renamed, so a crash
  leaves the last good list. A file that does not parse is reported and
  moved to `plan-queue.unreadable.json` before anything is written.

## Fitting a window

The code is `src/work/fit.rs` and `src/work/window.rs`.

The window is a start and an end time, 23:00 to 07:00 unless
`settings.toml` says otherwise:

```toml
[planner]
start = "23:00"
end = "07:00"
at_once = 1

[planner.cap_hours]
claude = 4
```

Each agent's items are laid end to end in queue order from the start of
the window. Different agents run side by side. Each item then says one of:

| It says | When |
| --- | --- |
| fits in this window | it ends by the window's end |
| would run past the window end | it starts inside and ends after |
| starts after the reset printed for HH:MM | the agent is at a limit and its CLI printed when the limit resets |
| cannot be placed: this agent's allowance is not known | no CLI printed an allowance, and you set no cap for it |
| cannot be placed: at a usage limit and no reset time was printed | a limit came with no time, or a turn was refused and the reading before it named none |
| not in this window | its turn comes after the end, or it would pass your cap |
| cannot be placed: it has no size | no estimate and too little history |

### What it refuses to claim

A provider's limit is in a unit its CLI does not fully state. Claude Code
prints a utilization with no unit. Antigravity prints a share left. Codex
and OpenCode print nothing. So the app does **not** turn tokens or hours
into a share of anyone's limit, and never says "this will use 40% of your
allowance".

A placement rests on five things only:

1. the planned size of the item, from the section above;
2. the order of the queue, one item at a time for each agent unless
   `at_once` says more;
3. a reset time a CLI printed;
4. a turn that ended at a usage limit;
5. your own cap on hours for an agent in one window, if you set one.

That leaves little to say for some agents, and the planner then says
little. Codex with no cap is "cannot be placed". With a cap it is placed
"on your cap alone", in those words.

It is a plan from estimates. An item marked "fits" may still hit a limit.

## Checking in

For a queued item you started by hand, **Started by you** shows, in one
line: how long ago and on which branch, the commits its folder has gained
since (count, and the subject of the last, by `git log` with no network),
whether the tracker has it in review or closed, and what its chat is
doing if the window has it open: running, failed, waiting on you,
finished, or not yet sent. Press **Refresh** to read again.

## Running a queue unattended: not built

Nothing in the app runs a queue. This is a note on what building it would
take. It needs three decisions from the owner first.

### The three decisions

1. **What an unattended agent may do.** Today a chat from an issue starts
   read only and a person lifts that. Unattended, something must decide
   in the person's place.
2. **What happens on a limit.** Stop the queue, wait for a reset, or move
   the item to another agent.
3. **A cap for one night.** Items, hours or money, past which the queue
   stops whatever is left.

### A narrow allowance to consider

- Edit files only inside the task's own worktree.
- Run only a fixed list of build, test and lint commands, written per
  repository by the owner.
- Commit locally. Never push, never open a pull request, never touch a
  remote.
- On anything else, stop, mark the item "waiting on you", and leave the
  request for the morning.
- A sensitive issue goes only to a model on this Mac, as now.

### How each CLI could hold to that

Each row uses the CLI's own permission settings, not a bypass. "In this
repo" means this app's code or docs show it working. "Unverified" means
it has not been run here.

| CLI | How | Status |
| --- | --- | --- |
| Claude Code | Edit mode with `--permission-prompt-tool`: every call the mode would refuse reaches the app, which can answer from a fixed rule (allow a listed command, deny the rest) where it asks a person today | The prompt tool is built and run, `docs/permission-requests.md`. Answering from a rule is not built. Whether edit mode holds writes to the worktree folder is unverified |
| Claude Code | Allow rules for the listed commands in the worktree's own settings file | Unverified: the app passes `--setting-sources user` in some cases, and which sources an unattended run should read is undecided |
| Antigravity | An allow rule per command in `--settings`, or `agy acp` with `session/request_permission` | Read in the CLI's hint and one real deny, `docs/permission-requests.md`. Neither is built |
| Codex | `codex exec` has no way for a host to answer a request. Its sandbox and approval settings would have to carry the whole rule | Unverified. `codex app-server` has approval requests and is marked experimental |
| Qwen Code | `--approval-mode` with `--allowed-tools` naming the listed commands | The app passes both flags today. A list of shell commands in `--allowed-tools` is unverified |
| OpenCode | A custom agent in its config with its own permission table, chosen with `--agent` | The app passes `--agent`. The table is unverified |

A request that waits is denied after 25 minutes today
(`PERMIT_ANSWER_WITHIN`). Unattended, that is the wrong default: the item
should stop and wait, not be told no and carry on.

### When the Mac sleeps

A sleeping Mac runs nothing. Child processes freeze and a CLI's network
call may fail on wake. Choices, none built:

- Keep the Mac awake while a queue runs, with `caffeinate` held by the
  app for the length of the window only, on mains power only.
- Or accept sleep, and on wake treat every running item as interrupted:
  read its state from git and the tracker, mark it "waiting on you", and
  start nothing new until a person looks.

Closing the lid sleeps the Mac whatever `caffeinate` holds, unless it is
on power with an external display. That is unverified on this Mac.

### When a limit is hit

A turn that ends at a usage limit is already recorded
(`limit-hits.jsonl`), and a printed reset time is already kept with each
reading. A runner could then:

1. stop that agent's lane at once, and leave the item's worktree as it is;
2. if the CLI printed a reset time, pause the lane until that time and
   say so in the plan: "paused until 02:00, the reset Claude Code
   printed";
3. if no time was printed, pause the lane until a person resumes it. The
   app's five hour hold on a refused turn is its own guess and should not
   restart work;
4. never move a sensitive item to a hosted agent, and never move any item
   to another agent without the owner's rule for it.

Resuming an interrupted turn is its own open question: each CLI resumes a
session differently, and none was tested after a limit.

## Not built

- The unattended runner, and everything in the section above.
- Editing an item's note in the pane. The queue file holds a note and the
  plan shows it. It is typed in the file by hand today.
- A plan across more than one window, or a week.
- Money. Runs carry a cost, and the planner does not sum or predict it.
- The owner's appetite. It is read and not compared with anything.
