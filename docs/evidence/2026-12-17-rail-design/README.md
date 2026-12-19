# Design note: projects in the rail, and past chats imported (CTE-327)

Status: agreed by the owner on 17 December 2026. Import, search, Continue and privacy were built that day, and the rail on 19 December, on top of the Chat / Code switch. `docs/rail-projects.md` says how it works now.

The proposal: Home's rail lists every project, grouped by area from
`settings.toml`. Inside a project, the rail lists its own chats, with
imported ones under Earlier. Past chats are copied once into the app's chat
history, marked with where they came from. They are read-only, searchable,
and continue only as a new chat.

## The pictures

They are drawings, not the app: `mock.html` in this folder, with the app's
own colour tokens, sizes and Inter faces. Every name and chat is made up.
Redraw one with headless Chrome at 1280x800 and `mock.html#home-dark`.

| File | What it shows |
| --- | --- |
| `rail-home-dark.png`, `rail-home-light.png` | Home: the Plan pinned, groups open and closed, Personal with a lock, Archive last. An imported household chat is open |
| `rail-project-dark.png`, `rail-project-light.png` | Inside `tide-times`: imported chats under Earlier with their source. Search chats with the new Source filter set |

## 1. The rail

| Part | Proposal |
| --- | --- |
| Where the list lives | Home's rail. A project's own rail keeps today's shape |
| Order | New chat, New terminal, Search chats. Then Dashboard, the App group, the Plan, the groups from `settings.toml`, Other, Archive |
| App group | Usage, Calendar, Worklog, Reviews, Compare and Plugins move under one heading, closed by default. Dashboard stays a row of its own |
| A project row | Folder icon, name, chat count. A dot when a chat in it needs the owner. A lock when it is held to models on this Mac |
| Open and closed | Click a heading. The app keeps the closed headings in `preferences.json`, never in `settings.toml`, which it never writes |
| Favourites | The star still keeps a project's tab in the top bar. Nothing else changes |
| Other | Projects in no group: favourites and the 5 most recent, as the old sidebar did |
| Archive | A project with no folder. It holds every imported chat that maps to nothing |

Why not a rail of every project with its chats under it: that was the old
sidebar, and the 16 December change replaced it with a tab per project
because one long list was hard to follow (`../2026-12-16-top-bar/`). Home is
the one place to choose a project, and a project's rail stays short.

### `settings.toml`

```toml
[rail]
pinned = ["~/.krang/sources/executive/plan-q1-2027"]

[[rail.groups]]
name = "Krang"
projects = ["krang", "krang-desktop", "krang-work", "krang.ie"]

[[rail.groups]]
name = "Personal"
projects = ["~/.krang/sources/career", "~/.krang/sources/wellness"]
local_only = true
```

- A plain name matches a known project by its folder name, as the top bar
  names it. Example: `krang-desktop` matches `~/src/krang-desktop/main`.
- A name starting with `/` or `~` is a folder. It becomes a project the
  first time it is opened, as a repo folder does today.
- A name that matches nothing is left out. Settings then says which, as it
  does for `[breaks]`: "2 names under [rail] match no folder: foo, bar."
- `local_only = true` holds every chat in the group to models on this Mac.
  The app also holds the five personal domain folders under
  `~/.krang/sources/` whatever the file says. The file can add to that
  rule, never remove from it.

## 2. Importing past chats

| Question | Proposal |
| --- | --- |
| Trigger | Settings, **Import past chats**, from the folder named by `[import] archive`. No watching, no import at start |
| What it reads | `index.csv` for labels, and `chats/<source>/<yyyy-mm>/*.md` for the text. Not `chats.sqlite`, so no new SQLite dependency |
| Where it writes | The app's own `chats/` folder, one file a chat, as a new chat is kept today. Search and its index then work unchanged |
| Key | `source:id`. The file name is made from it, so a second import finds the same file. Unchanged chats are skipped; a chat whose labels or text changed is replaced |
| Origin | Each kept chat records source, id and the archive's relative path. The chat shows "Imported from Claude, Mar 2026" |
| Roles | `user` and `assistant` as today. `speaker-unknown` shows as "Speaker not recorded" and counts as neither in the Who said it filter |
| Result | One line in Settings. Example: "1,240 chats: 1,031 in 19 projects, 147 in Archive, 62 hidden as noise. 0 new." |

### Mapping a chat to a project, first match wins

| Step | Rule | Example |
| --- | --- | --- |
| 1 | `scope = noise` | imported, hidden everywhere until **Show noise** is on |
| 2 | `scope = client` | Archive. Never a cteic or personal project, even when `folder` names one |
| 3 | `folder` names a project, by folder name or by an alias in `[import.folders]` | Codex chat with folder `ledger-app` goes to `ledger-app` |
| 4 | `scope = personal` and `domain` is a personal domain | that domain's folder, such as `~/.krang/sources/household` |
| 5 | anything else, `unsure` included | Archive |

Changed while building: client now comes before folder. In the first
draft, a client chat whose `folder` named a cteic repo would have landed
in that project.

## 3. Search chats

One new filter beside Where, Agent and Who said it: **Source**, with Any
source, Krang Desktop, Claude, ChatGPT personal, ChatGPT business, Claude
Code, Codex. A result row shows its origin under the title. Noise chats are
left out unless Show noise is on. A held chat shows as `Title hidden`, as
today.

## 4. Continue in a new chat

The imported chat has no composer. Its bar says where it came from and
offers **Continue in a new chat**. That opens a new chat in the same project
with a draft, not a sent message:

- the title and dates, and a link that opens the original;
- the first thing the owner asked, cut to about 400 characters;
- the last answer, cut to about 600 characters.

The app builds that summary from the text. No model is asked, so nothing
leaves the Mac before the owner presses Send, and the whole history is
never sent.

## 5. Privacy

| Rule | How |
| --- | --- |
| A chat in a personal domain project offers only local models | It is kept with `local_only`, which already greys out hosted agents and hides the title in the rail and in search |
| `scope = personal` in legal, wellness, household or career is held too | Even when step 1 maps it elsewhere, or it lands in Archive |
| Client chats may use hosted models | Owner's decision, 16 Dec 2026 |
| The read guard covers imported chats | They are in the state folder, outside every project folder, so a read-only agent cannot read them. `kd` has no command that lists the history |
| The archive is never written | The importer opens files read-only. A test makes the fixture read-only, imports twice, and checks every file's hash is unchanged |
| No test reads the real archive or `~/.krang/sources` | Tests use `tests/fixtures/chat-archive/` and a made-up home folder. A test fails if the importer is given a path outside the fixture |

## How each acceptance criterion gets checked

| Criterion | Test |
| --- | --- |
| Rail groups from settings, with a default; groups remember open or closed | unit tests on group building; a window test that closes a group and restarts; `rail` scenes in `scripts/visual-check.sh` |
| Every fixture chat maps to a project or Archive; noise hidden; second import adds nothing | importer tests on the fixture, one chat per mapping step, a count before and after a second run |
| Found by Search chats, filtered by Source | search tests on imported chats; `search-source` scene |
| A personal domain chat continues on local models only | a window test as Compare's: a made-up hosted agent must not start |
| No real archive read; archive never written | the read-only hash test above; fixtures only |

## Decisions for the owner

| # | Question | Recommendation |
| --- | --- | --- |
| 1 | Project list on Home's rail, or in every rail? | Home's rail. The pictures show it |
| 2 | Default groups: the issue's product names built into the app, or a plain default (Projects, Personal) with the issue's layout as `docs/examples/rail.toml` to copy? | The plain default with the example file. The owner's names then live only in the owner's own `settings.toml` |
| 3 | Continue: summary built from the text, or written by a model? | Built from the text. A model summary of a held chat could only use a local model, and would be slow |
| 4 | Move Usage, Calendar, Worklog, Reviews, Compare and Plugins under one closed App heading? | Yes, so the projects start near the top |
| 5 | An agent in **edit** mode can still read the archive folder, as it can read any file. Add the archive to a deny list? | Not in this issue. A follow-up issue if wanted |

## Not verified

- What `folder` holds for Claude and ChatGPT rows. I did not read the real
  archive. The fixture will cover an empty folder, a repo name, and a name
  that matches no project.
- How long the real import takes. The search measured 2,000 made-up chats in
  `docs/chat-search.md`; 1,258 chats should be within that, unmeasured.
