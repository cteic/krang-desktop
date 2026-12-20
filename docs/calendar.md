# The calendar

The Calendar tab shows a week or a day: the events of your calendars, the
hours you worked and the blocks you planned. Its icon is second in the strip
at the far left. "Go to the calendar" in the command palette opens it, and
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
| Calendars | The list of calendars with a tick and a colour each, and the form that adds one |

- Events, entries and planned blocks that overlap sit side by side.
- A planned block has **Done** and **Remove** in the day view only: a
  column of the week is too narrow for them.
- A pane under 720 points wide shows the day, and says why.
- The hours run from 07:00, or from the earliest thing in the week when
  that is earlier. **From midnight** shows them all.
- Plans and entries are those of the Worklog tab, in the same file. See
  [worklog.md](worklog.md) for what the viewer reads of a calendar and
  what it leaves out.

## Colours, and hiding a calendar

Each calendar has its own colour and a tick. Untick a calendar to hide it
everywhere, and tick it again to bring it back. Both are in the Calendars
list.

- **Colour.** An event wears its calendar's colour: a faint fill with a
  solid edge down its side, in the week, the day, the strip of whole-day
  events and the Worklog tab's day. Worked hours and planned blocks have
  no edge, so an event is told apart from them whatever its colour.
- **A new calendar** gets the first colour no other calendar has, in the
  order below. Past eight it gets the colour fewest have.
- **The dot** in front of a calendar's name opens its colours. Pick one
  and the list closes again.
- **The tick** is a checkbox with the calendar's name as its label, so a
  click on the name works too.
- **A hidden calendar** is still fetched and kept. Its events leave every
  view, whole-day events too. Its time is free again: a click
  where its event was plans an hour there. The list says "hidden" beside
  when it was fetched.

| Colour | Light | Dark |
| --- | --- | --- |
| Blue | `#257de0` | `#5aa2f0` |
| Orange | `#c8561a` | `#f08a50` |
| Violet | `#6a4ce2` | `#9887ef` |
| Yellow | `#9a6a00` | `#e0b43c` |
| Teal | `#00806f` | `#2fc4a6` |
| Pink | `#c2407e` | `#f07ab0` |
| Brown | `#8b5e3c` | `#c79a78` |
| Grey | `#6b6874` | `#a39cae` |

The first six follow the order of the usage charts, darkened or lightened
so the edge has at least 3:1 against the pane in every theme. Green is
left out: it is the colour of worked hours. Event text is the theme's ink,
at least 4.5:1 on every fill. A test in `src/style/calendar.rs` checks
both in all eight themes.

### Where the tick and colour are kept

The choices made in the app are in `calendar-looks.json` in the state
folder, by the calendar's name. It holds a name, a colour and a tick, and
never a link. A calendar named in `settings.toml` may give its own:

```toml
[[calendars]]
name = "Availability"
url = "https://calendar.example.com/private-abc123/basic.ics"
colour = "violet"   # one of the eight above, in any case
shown = false       # hidden until ticked in the app
```

What you choose in the app wins over those two keys, and `settings.toml`
is never written. **Remove** forgets the calendar's colour and tick with
its link.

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
