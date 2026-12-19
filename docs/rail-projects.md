# Projects in the rail

At Home, the rail lists your projects under headings you name. A press on a
project goes to its tab, or opens one.

| Part | Side of the switch | What it shows |
| --- | --- | --- |
| **Dashboard** | Chat | Its own row |
| **App** | both | Usage, Graph, Calendar, Worklog, Reviews, Compare and Plugins, each on its side. It starts closed |
| Pinned projects | Chat | The folders under `pinned`, with a pin |
| Your groups | see below | The projects you listed |
| **Projects**, or **Other** | where each project belongs | Projects in no group: open ones, favourites and the 5 opened last |
| **Archive** | Chat | Imported chats that belong to no project. It starts closed, lists the newest 20, and searches the rest |

Open chats, files and earlier chats come under these.

A row shows how many chats the project has, not counting hidden noise. A
dot means a chat in it has something to report. A lock means its chats are
held to this Mac. Press a heading to open or close it. The choice is kept in
`preferences.json`.

## Naming the groups

Put them in `settings.toml`, in the state folder.
[`examples/rail.toml`](examples/rail.toml) is a file to copy from.

```toml
[rail]
pinned = ["~/plans/spring"]

[[rail.groups]]
name = "Products"
projects = ["tide-times", "ledger-app"]

[[rail.groups]]
name = "Personal"
projects = ["~/.krang/sources/household", "~/notes/garden"]
local_only = true
```

| Written | Finds |
| --- | --- |
| `tide-times` | a known project of that name, or else a repository in `~/src`, kept as `tide-times` or `tide-times/main` |
| `~/notes/garden`, `/work/site` | that folder |

With no groups in the file there are two: Projects, and Personal with the
domain folders that exist under `[import] sources`.

The app reads the file when it starts and when Settings is opened. A name
that matches no folder is left out, and Settings says which. If `[rail]`
has a mistake in it, the window says so and uses the two default groups.

## Which side a group is on

A group is on Chat when it has `local_only = true`, or when every folder in
it is held. Any other group is on Code. `side = "chat"` or `side = "code"`
in the group decides instead.

## Folders held to this Mac

Every chat in a held folder offers only agents whose model runs on this Mac.

- **Always held:** the career, education, household, legal and wellness
  folders under `[import] sources`. The file cannot undo this.
- **Held by the file:** the projects of a `local_only` group. For a
  repository kept as `<project>/main`, its worktrees are held too.
- **A pinned project is not held** by being pinned. To hold it, list it in a
  `local_only` group as well.

A chat that is already open is held once the file says so. If a mistake in
`settings.toml` stops it being read while the app is open, what was held
stays held. If the app starts with such a mistake, the window says so, and
new chats in a `local_only` group are **not held** until it is fixed. Chats
held before keep their own mark.

## What a project opens with

| Project | Its tab |
| --- | --- |
| On Code, or with a git repository | One chat |
| On Chat, a folder with no repository | A chat, with the folder's notes and the calendar beside it |

Change the panes as you like. Each project keeps its own while its tab is
open, and after a restart. Closing the tab from the top bar drops them.

The rules are in `src/shell/rail.rs`, and the drawing in
`src/app/groups.rs`. Pictures: `rail-groups`, `rail-groups-code` and
`rail-personal` in `tests/visual`.
