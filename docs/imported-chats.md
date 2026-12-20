# Imported chats

Past chats from Claude, ChatGPT, Claude Code and Codex can be copied into
the chat history once. They are then listed with their project, found by
Search chats, and carried on in a new chat. They are never sent to again.

## Importing

1. Name the archive in `settings.toml`, in the state folder:

   ```toml
   [import]
   archive = "~/Documents/chat-archive"
   # The folder with one folder for each personal domain. This is the default.
   sources = "~/.krang/sources"

   [import.folders]
   # A folder the archive writes, to the project it means.
   "Tide Times" = "tide-times"

   # Optional. A folder inside a personal domain's folder, and the words
   # that say a chat is about it.
   [[subjects]]
   folder = "wellness/fitness"
   words = ["gym", "half marathon"]
   ```

2. Open Settings, Chats, and press **Import past chats**.

The line under the button says what happened. Example: "15 chats: 9 in 7
projects, 5 in Archive, 1 hidden as noise. 15 new." Press it again after
the archive is rebuilt: a chat that is the same is skipped, and one whose
labels or text changed is replaced.

## The archive

The importer reads two things and nothing else:

| File | What is used |
| --- | --- |
| `index.csv` | `created, updated, source, title, folder, scope, domain, id, path`. Other columns are ignored |
| `chats/<source>/<yyyy-mm>/<name>.md` | the file `path` names. After the front matter, each `## <role> <date>` heading starts a message |

- A role is `user`, `assistant` or `speaker-unknown`. A message whose
  speaker was lost shows as "Speaker not recorded" and counts as neither
  in the Who said it filter.
- A `## What changed` heading inside a reply has no role, so it stays part
  of the reply.
- A row whose file is missing, outside the archive, or of a source the app
  does not know is skipped, and the result line counts it.
- `chats.sqlite` is not read.

## Where each chat goes

The first rule that fits wins.

| Rule | Goes to | Example |
| --- | --- | --- |
| `scope = noise` | Archive, hidden | a chat that says only "test" |
| `scope = client` | Archive | a customer's report, even when its `folder` names a project |
| `folder` names a project, by `[import.folders]` or by folder name | that project | a Codex chat in `ledger-app` |
| `scope = personal`, and a `[[subjects]]` entry has a word in the title or the first message | that subject's folder | a wellness chat called "Gym plan" |
| `scope = personal` in career, education, household, legal or wellness | that domain's folder under `sources` | a household chat |
| anything else | Archive | a business note with no folder |

A subject takes chats from its own domain and from `other`, so a legal chat
called "Gym contract" stays with legal. It looks for whole words in any
case, and at the first 400 characters of the first message. The first entry
that fits wins. After a change to the words, press **Import past chats**
again: the chats that now fit move, and those that no longer fit go back.

## Privacy

| Rule | Example |
| --- | --- |
| A chat in a personal domain's folder, or in a subject's folder inside it, is held to models on this Mac | a wellness chat |
| A chat in a project of a `local_only` group is held: see [rail-projects.md](rail-projects.md) | a chat in a folder you listed there |
| A `scope = personal` chat in career, household, legal or wellness is held wherever it lands | a career chat in a repo's project |
| A client chat may use hosted models | owner's decision, 16 December 2026 |

A held chat behaves as a chat opened on a sensitive issue: its title shows
as `Title hidden` in lists and search, and only agents that run on this Mac
are offered. **Show titles** beside the list shows them, and the choice is
kept: see Settings, Privacy, **Show chats held to this Mac**.

- **The archive is only read.** The importer opens no file in it for
  writing. It refuses to run when the app's state folder is inside the
  archive.
- **Imported chats are in the state folder,** outside every project, so a
  read-only agent cannot read them. `kd` has no command that lists the
  history.
- **A hosted agent in edit mode cannot read it** either, nor the archive.
  See `docs/read-guard.md` for how, and for what that does not cover.

## An imported chat

It opens read-only, with no message box. The bar under it says where it
came from and offers **Continue in a new chat**. That opens a new chat
beside it, in the same project's folder, with a draft in the message box:

- the title, as a link that opens the original;
- the app, the dates and the number of messages;
- the first question, cut to about 400 characters;
- the last answer, cut to about 600 characters.

The draft is built from the text. No model is asked, and nothing is sent
until you press Send. The whole history is never sent. A held chat carries
on held.

Closing an imported chat leaves its file as it was imported. A rename is
kept until the next import replaces it.

## Tests and pictures

They use the made-up archive in `tests/fixtures/chat-archive`, which
`scripts/make-chat-archive.py` writes. None reads a real archive or the
real sources folder. The pictures are `search-source`, `imported-chat` and
`imported-continue` in `tests/visual`.
