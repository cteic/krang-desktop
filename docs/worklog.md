# The worklog

The Worklog tab tracks hours by project, shows the day's calendar and lets
you plan the day around it. This page says where its data lives, how to
attach a calendar, and what the calendar viewer does and does not read.

## Where things are kept

Everything is in the app's state folder, beside the saved workspace.

| File | What it holds |
| --- | --- |
| `worklog.jsonl` | Every entry, timer and planned block, one line per change |
| `timer.json` | The work timer as it stands: the open block or break, the skips used today, the chosen mode |
| `breaks.jsonl` | One line per break taken, skipped, postponed or aborted, and per eye prompt |
| `dayplan.jsonl` | The day plans, one line per save. The newest line for a day wins |
| `exports/worklog-<day>.md` | A day you exported as Markdown |
| `settings.toml` | The calendars you named, under `[[calendars]]`, and the break settings, under `[breaks]` |
| `calendars/<name>.ics` | The last good copy of each calendar, readable by you only |
| `calendars/<name>.fetched` | When that copy was fetched |

`worklog.jsonl` is only ever added to. A correction is a new line with the
same id, and a deletion is a line marked `"deleted":true`. The app shows
the newest line for each id, so every earlier version is still in the file.
A line it cannot read is counted, and the count is shown under the timer.

- A crash can cut the last line short. The next line then starts on a line
  of its own, so it is not lost with the cut one. An id that a line it
  cannot read may hold is not given to another entry.
- When `worklog.jsonl` is there and cannot be read, the tab says so and
  keeps nothing new until it can be read.

## Attach a calendar

The viewer reads a calendar's private `.ics` link. Each service calls it
something else. These steps are written from each service's own help pages
and were not clicked through while this was built: if a name has moved,
look for "iCal", "ICS" or "share by link" in the calendar's settings.

| Service | Where the link is |
| --- | --- |
| Google Calendar | Settings, pick the calendar under "Settings for my calendars", "Integrate calendar", "Secret address in iCal format" |
| Proton Calendar | Settings, Calendars, pick the calendar, "Share outside Proton", create a link with full view |
| Reclaim | Reclaim writes its blocks into your Google calendar, so use that calendar's Google link |

Then name the calendar in `settings.toml`:

```toml
[[calendars]]
name = "Work"
url = "https://calendar.example.com/private-abc123/basic.ics"
```

Add one `[[calendars]]` table per calendar. Each needs its own name. A
`webcal://` link is read as `https://`.

**The link is a secret.** Anyone who holds it can read the calendar. The
app shows only the name you gave. It passes the link to `/usr/bin/curl` on
standard input, so it is not in the list of running programs. No error,
log line or picture holds it. Do not paste it into a chat or a commit. If
it leaks, reset it in the calendar's settings: the old link then stops
working.

## When it fetches

- When the tab opens, and about every 30 seconds after, it fetches a
  calendar whose copy is missing or older than 15 minutes.
- **Refresh calendars** reads `settings.toml` again and fetches now.
- A fetch may take 20 seconds at most and 20 MB at most. Only an
  `https://` link is fetched, or a `file:///` path to a file on this Mac.
- A feed is read in full before it replaces the last good copy. One that
  is cut short, or that holds events and none of them can be read, is
  refused.
- A failed fetch keeps the last good copy and says why in plain words,
  such as "Work: timed out". With no network the tab shows the last copy
  and when it was fetched.

## What the viewer reads

It is a viewer. Nothing is ever written to a calendar.

| Read | Not read |
| --- | --- |
| Title, start, end or duration | Place, description, people, alarms, colours |
| Whole-day events, shown above the timeline | Free or busy marking: every event is drawn |
| Times in UTC | |
| Times in this Mac's own zone, and times with no zone | Times in any other zone: see below |
| Cancelled events, which are left out | |
| Repeats every so many days or weeks: `FREQ=DAILY` and `FREQ=WEEKLY` with `INTERVAL`, `BYDAY`, `UNTIL`, `COUNT`, `WKST` | Monthly and yearly repeats, "first Monday" style days, and extra dates (`RDATE`) |
| Skipped repeats (`EXDATE`) and one repeat moved or cancelled (`RECURRENCE-ID`) | "This and all later ones" changes (`RANGE=THISANDFUTURE`) |

Three limits change what you see, and the tab says each under the day:

- **A repeat rule it does not read.** The event is shown at its first time
  only. Example: rent due on the 2nd of each month shows on the first 2nd
  and not again.
- **A time in another zone.** The app carries no zone database, and uses
  the Mac's own rules for the Mac's own zone. An event written in another
  zone is drawn at the clock time its own zone wrote, and its block says
  so. Example: with the Mac in Dublin, a call at 17:00 Tokyo time is drawn
  at 17:00 and marked "Asia/Tokyo time, not converted". For a repeat in
  another zone that ends by `UNTIL`, the last repeat can be off by one.
- **A very large calendar.** At most 200 events of one calendar are drawn
  on one day. Past 5,000 repeating events in one calendar, and for a
  repeating event longer than 60 days, only the first time is shown. Those
  are counted with the rules it does not read.

## Hours

- **Timer.** Pick a project and a mode, press Start. One timer runs at a
  time, and it goes on after a restart. See "The timer and its breaks"
  below.
- **Add an entry.** A day, a start, and an end time (`17:00`) or a length
  (`1h30`, `45m`, `1.5h`). An end at or before the start is refused: the
  app does not guess that you meant the next day. Use a length for that.
- **Edit** corrects an entry or deletes it. Times in the form are to the
  minute. A day, start and end you do not change keep their exact times, so
  a new note changes no hours. When you change one of them, all are read
  from the form and the seconds are dropped. An entry over midnight shows
  its length from start to end. Its pause is kept and taken off that.
- **Totals** are for today and for this week, which starts on Monday. An
  entry over midnight is split between its two days. The file does not say
  when a pause was, so a pause in such an entry is shared evenly over it.
  Example: 22:00 to 02:00 with an hour paused is 1 h 30 min on each day,
  also when the whole pause was before midnight.
- **Two projects in folders with one name** are kept apart, and each shows
  the folder above it: `demo-api/main` and `tide-times/main`.
- The tab left open on today moves to the new day after midnight. Another
  day that you chose stays.
- **Agents** lists the chat turns that ended in each project on the shown
  day. It is a count, and nothing is added to your hours. **Output** shows
  how long those turns ran.

## The timer and its breaks

| Mode | Work | Break after |
| --- | --- | --- |
| Pomodoro | 25 min | 5 min |
| Deep work | 90 min | 20 min |
| Stopwatch | Until you stop it | None |

- **Pause** stops the clock, **Resume** starts it again. Paused time is
  kept on the entry and left out of its length. Example: 09:00 to 09:35
  with 10 minutes paused is a 25 minute entry.
- **Time nobody saw.** When the timer gets no tick for more than 5
  minutes, the Mac slept or the app was closed. That time is left out of
  the block like a pause. The timer says "Asleep or closed 18:00 to 09:00,
  left out." with **Count it** beside it. It is still there after a restart
  and after you stop the block. The last three are kept. One more than a
  day old goes when you start a block. The app notes the time once a
  minute, so up to a minute of work before the gap can be left out with it.
- A finished work period is saved as one entry with its mode. Then the
  break starts by itself. When the break ends, nothing starts by itself.
- **Stop** during work saves the block as it is. Start and Stop do not end
  a break. A break ends by running out, or by one of three ways out.

| Way out | What it does | Limit |
| --- | --- | --- |
| Skip | Ends the break and opens the next work block | 3 a day. The button says how many are left |
| Postpone 5 min | Opens a block. The break comes back after 5 minutes of work, or at once if you stop | Once per break |
| Emergency exit | Type `exit` and press Enter. The break ends as aborted and the timer goes idle | None. It uses no skip and always works |

Each of these is one line in `breaks.jsonl`, such as
`{"what":"skipped","mode":"pomodoro","start":1772443500,"end":1772443560}`.

**The cover.** During a break the app's window is covered: a countdown,
the three ways out, and how many agents are running. Clicks, shortcuts,
the command palette and typing into a terminal do not reach the app.
Agents keep running. A permission request that arrives during a break
waits under the cover and is never answered for you. Time under the cover
does not use up the 25 minutes you have to answer, but the agent stops
listening at 30. So when a request has waited 20 minutes the cover steps
aside, says why, and comes back when no request waits. The break's clock
goes on.

**When a file cannot be written**, a break can still be left. The cover
goes, the timer is idle, and the tab says which file failed. The app tries
again every 5 seconds and then keeps the way out at its own time. If the app
quits before that, the break is still on its clock when it opens again. A
skip or a postponement whose files fail is kept as aborted.

What the cover does not do, by design:

- It covers this app's window only. Other apps, other screens and other
  desktops stay usable.
- It does not lock the Mac, capture the keyboard or ask for any macOS
  permission.
- Quitting the app always works. The break is still on its clock when the
  app opens again.

A notification is sent when work ends, when a break ends and at an eye
prompt. With the cover off, the notice ends "Nothing enforces it: the
cover is off", the timer says "Breaks are not enforced", and the timer's
own row holds the same three ways out.

```toml
[breaks]
overlay = true          # false: no cover, breaks are a notice only
eye_breaks = false      # true: a prompt every 20 minutes of work to look 20 feet away for 20 seconds
skips_a_day = 3
postpone_minutes = 5
```

An eye prompt is not a break: it covers nothing and is left out when a
break is under 5 minutes away. A key the app does not know under `[breaks]`
is refused, the defaults are used, and the timer says why.

## The day plan

**Set today's plan** under the timer takes target hours (`7.5`), a stop time
(`18:00`) and a mode for today. The timer section then shows hours against
it: "5 h 10 min of 7 h 30 min, stop at 18:00". Reaching the target shows
one clear line. At the stop time, with a block or break open, the app
sends one notification that day. It is a nudge: nothing is stopped or
locked.

## Import from Tráth

**Import from Tráth** reads the menu-bar timer's log at
`~/Library/Application Support/ie.cteic.trath/sessions.jsonl`. The file is
read only when you press the button, and nothing is written to it.

- Each session becomes one entry with its mode, its note and its paused
  time. The entry keeps the session's id as `"source":"trath:<id>"`.
- A session already imported is skipped, so pressing twice adds nothing.
  An imported entry you deleted here stays deleted.
- A Tráth project tag that matches a project's folder name goes to that
  project. Any other tag is put at the front of the note, and so is a tag
  that is the folder name of two projects.
- The line under the button counts what happened: "Imported 3 sessions
  from Tráth. 2 lines could not be read."

## Output: your hours beside the agents' run time

**Output** in the tab's top row swaps the day for two tables, the shown
day and its week from Monday. Each row is a project, in name order.

| Column | Where it comes from |
| --- | --- |
| Your hours | Your worklog entries |
| Agent run time | The sum of the lengths of the chat turns in the token ledger |
| Turns | Ledger lines. Those with no length are counted apart: "3 (1 with no length)" |
| Tokens in, tokens out, cost | What each agent's CLI reported. A cost no CLI gave shows "not given" |
| Commits, files, lines | `git log` on the local repository, every branch, by the repository's own `user.email`, merges left out. No network |
| Agent time per hour of yours | Agent run time divided by your hours. "no ratio" when either side is missing |

Read these with care:

- **A turn's length** is kept from this version on, as `"seconds"` on the
  ledger line. An older line has none. It counts as a turn, adds nothing
  to the run time, and is never shown as zero.
- **Commits are authored as you whoever typed them.** An agent's commit
  cannot be told from yours by its author. A commit made in a session
  worktree that is still on disk is counted as "in sessions". The rest are
  not attributed to anyone.
- **Lines are what git counted.** They do not measure how much was done,
  and the table ranks nothing.
- Git is read off the window's thread when the view opens, and again with
  **Count commits again**. A project that cannot be counted is named with
  the reason.

**Export this day as Markdown** writes `exports/worklog-2026-03-02.md` in
the state folder: the entries, the breaks, the day's table, and a footer
that counts skips, postponements, eye prompts, emergency exits and turns
with no length recorded.

## Plan the day

Click a free time under **Your hours and plan** to plan an hour there, on
the project chosen in the timer. Slots are a quarter of an hour. **Done**
turns a planned block into an entry of the same length. **Remove** takes it
away. Until it is done a planned block counts for nothing.

## Not built yet

- Writing to a calendar, and signing in to one.
- Dragging a block to move or stretch it. A planned block is always an
  hour: remove it and add an entry for another length.
- Other zones, monthly and yearly repeats.
- A cover over every screen. See "The cover" above for what it covers.
- A long break after several Pomodoros, and blocking of other apps or
  websites during work.
- Issues moved to in review per day. The tracker reader gives an issue's
  status but no date for a status change, so the day cannot be known.
- A week view of the timeline, an export of more than one day, rates and
  invoices.
