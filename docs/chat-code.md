# Chat and Code

The switch at the top of the rail shows one half of your work at Home:
**Chat** for chats with no folder, **Code** for chats and terminals in one.
It only filters the rail and Home's tabs in the top bar. Nothing is closed,
moved or deleted.

## What each side lists

| | Chat | Code |
| --- | --- | --- |
| Tabs and earlier chats | Chats with no folder: research, planning, personal | Chats in a folder, terminals, files, editors, previews |
| Projects | Pinned ones, groups held to this Mac, the Archive | Every other group: see [rail-projects.md](rail-projects.md) |
| The side a page belongs to | Dashboard, Calendar, Worklog | Reviews, Compare, Plugins |
| Other rows | New chat, New terminal, Search chats | The same |
| New chat (Cmd+N) | Starts with no folder, read only | Starts where the focused pane works, read only |

The pages are not listed in the rail. Each has an icon in the strip at the
far left, on both sides: see [guide.md](guide.md). Usage and Graph belong to
both sides.
Preview the app and Preview on both show only in a phone app's project,
which is always Code.
New terminal is on both: a terminal opened from Chat shows under Code.

## What has a folder

A chat has a folder unless its folder is one of these:

| Folder | Example |
| --- | --- |
| None | A chat from an old layout with no folder set |
| The home folder | `~` |
| The folder kept for chats with no project | `chats-without-a-project` in the state folder |

A tab is Code when it holds a terminal, a files pane, an editor, a work or
preview pane, or a chat with a folder. A tab with only chats with no folder
is Chat. A web pane alone is on both.

## What stays in sight

- **A page takes the switch to its side.** Example: on Chat, go to Reviews
  from the strip or the palette. The switch moves to Code, the side Reviews
  belongs to. The
  switch is yours after that: choose Chat while Reviews is on show and it
  stays on Chat, through a restart too. Usage and Graph are on both sides
  and leave it alone.
- **The tab on show is always listed.** Example: on Chat, open a chat that
  works in a folder. Its tab stays in the top bar until you leave it.
- **An open tab of the other side stays open.** Switch, and it is listed
  there.
- **A project's top bar lists every tab in it**, and its rail shows the side its group
  is on. Example: `tide-times` is Code, and a household folder is Chat.
  Choosing the other side in a project goes Home.
- **Search chats is not filtered.** Cmd+Y finds a chat from either side.

## Ways to switch

| Where | What to press |
| --- | --- |
| The rail | **Chat** or **Code** at its top |
| Anywhere | Cmd+Shift+M, to the other side |
| The command palette | "Switch to Chat" or "Switch to Code" |

The choice is kept in `preferences.json` in the state folder as `"side"`,
so the window opens on the side it closed on. A new window starts on Chat.

The rule is in `src/app/side.rs`. The window tests are in
`src/app/side_tests.rs`. Pictures: `rail-chat` and `rail-code` in
`tests/visual`.
