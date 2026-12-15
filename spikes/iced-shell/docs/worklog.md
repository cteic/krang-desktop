# The worklog

The Worklog tab tracks hours by project, shows the day's calendar and lets
you plan the day around it. This page says where its data lives, how to
attach a calendar, and what the calendar viewer does and does not read.

## Where things are kept

Everything is in the app's state folder, beside the saved workspace.

| File | What it holds |
| --- | --- |
| `worklog.jsonl` | Every entry, timer and planned block, one line per change |
| `settings.toml` | The calendars you named, under `[[calendars]]` |
| `calendars/<name>.ics` | The last good copy of each calendar, readable by you only |
| `calendars/<name>.fetched` | When that copy was fetched |

`worklog.jsonl` is only ever added to. A correction is a new line with the
same id, and a deletion is a line marked `"deleted":true`. The app shows
the newest line for each id, so every earlier version is still in the file.
A line it cannot read is counted, and the count is shown under the timer.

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

Two limits change what you see, and the tab counts both under the day:

- **A repeat rule it does not read.** The event is shown at its first time
  only. Example: rent due on the 2nd of each month shows on the first 2nd
  and not again.
- **A time in another zone.** The app carries no zone database, and uses
  the Mac's own rules for the Mac's own zone. An event written in another
  zone is drawn at the clock time its own zone wrote, and its block says
  so. Example: with the Mac in Dublin, a call at 17:00 Tokyo time is drawn
  at 17:00 and marked "Asia/Tokyo time, not converted". For a repeat in
  another zone that ends by `UNTIL`, the last repeat can be off by one.

## Hours

- **Timer.** Pick a project, press Start. One timer runs at a time. It is
  kept by its start time, so it is right after a restart.
- **Add an entry.** A day, a start, and an end time (`17:00`) or a length
  (`1h30`, `45m`, `1.5h`). An end at or before the start is refused: the
  app does not guess that you meant the next day. Use a length for that.
- **Edit** corrects an entry or deletes it. Times in the form are to the
  minute, so saving a timed entry drops its seconds.
- **Totals** are for today and for this week, which starts on Monday. An
  entry over midnight is split between its two days.
- **Agents** lists the chat turns that ended in each project on the shown
  day. It is a count. The token ledger does not say how long a turn ran,
  so no length is shown and nothing is added to your hours.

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
- A week view, an export of hours, rates and invoices.
