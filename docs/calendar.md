# The calendar

The Calendar tab shows a week or a day: the events of your calendars, the
hours you worked and the blocks you planned. It sits in the rail right
before Worklog. "Go to the calendar" in the command palette opens it, and
`type = "calendar"` in a layout adds one as a pane.

It is a viewer. Nothing is ever written to a calendar.

## What is on show

| Part | What it does |
| --- | --- |
| Week | Seven days from Monday, side by side. A click on a day's name or on a block opens that day |
| Day | The calendar's events beside your hours and plan, as in the Worklog tab |
| Earlier, Today, Later | Moves a week or a day at a time |
| The strip at the top | Events that last the whole day. A week names three a day at most, then counts the rest |
| The line across | The time now |
| Free times | A click plans an hour there, in quarters of an hour, on the project beside "Plan on" |
| Calendars | The list of calendars, and the form that adds one |

- Events, entries and planned blocks that overlap sit side by side.
- A planned block has **Done** and **Remove** in the day view only: a
  column of the week is too narrow for them.
- A pane under 720 points wide shows the day, and says why.
- The hours run from 07:00, or from the earliest thing in the week when
  that is earlier. **From midnight** shows them all.
- Plans and entries are those of the Worklog tab, in the same file. See
  [worklog.md](worklog.md) for what the viewer reads of a calendar and
  what it leaves out.

## Add a calendar

With no calendar set, the tab opens on the form. Copy the calendar's
private iCal link from its own service, paste it, give it a name and press
**Add**. Nothing is fetched before that.

| Service | Where the link is | Its help page |
| --- | --- | --- |
| Google Calendar | On a computer: Settings, pick the calendar under "Settings for my calendars", "Integrate calendar", "Secret address in iCal format". An administrator of a work or school account can turn it off | [Sync your calendar with another computer application](https://support.google.com/calendar/answer/37648?hl=en) |
| Proton Calendar | In the web app, on a paid plan: Settings, All settings, Calendars, pick the calendar, "Share with anyone", "Create link", "Full view", "Copy link" | [How to share a calendar with anyone via a link](https://proton.me/support/share-calendar-via-link) |
| Reclaim | None. Its help pages name no private link. By default it puts its blocks in the primary calendar of your main Google or Outlook account, so add that calendar | [Use Reclaim with your existing calendars](https://help.reclaim.ai/en/articles/5202336-how-to-use-reclaim-with-your-existing-calendars), [list of its help pages](https://help.reclaim.ai/llms.txt) |

The help pages were read on 16 December 2026. The steps were not clicked
through in a real account.

- A link starts with `https://` or `webcal://`, which is read as
  `https://`. The path of an `.ics` file on this Mac works too.
- Each calendar needs its own name.
- When the first fetch fails, the tab says why and stays on the list, so
  you can remove the calendar and add it again.
- **Remove** takes away the link and the kept copy of the events. It is
  there for a calendar added in the app. One named in `settings.toml` is
  removed in that file.

## Where the link is kept

**The link is a secret.** Anyone who holds it can read the calendar.

- It is drawn as dots while you type, and is not shown again after Add.
  No error, log line or picture holds it.
- It is kept in `calendar-links.json` in the app's state folder. Only your
  own account can read that file (mode 0600). It is not encrypted.
- `settings.toml` is your own file. The app reads the calendars named
  there and never writes to it. A name in both files is the one in
  `settings.toml`.
- When `calendar-links.json` cannot be read, the tab says so and changes
  nothing in it.
- If a link leaks, take it back at the service: "Reset" in Google
  Calendar, or Actions, "Delete link" in Proton Calendar.
