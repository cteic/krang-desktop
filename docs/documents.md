# Project documents

A project's plans, decisions, handoffs and evidence, listed by group and
shown as they read. The files stay in the project's folder. The app keeps no
copy, no index file and no database of them.

| Dark | Light |
| ---- | ----- |
| ![A plan rendered beside a chat, with the project's documents by group, dark](../tests/visual/documents-dark.png) | ![The same, light](../tests/visual/documents-light.png) |

## Opening a document

| From | Do this |
| --- | --- |
| The rail | Click **Documents** under the current project's name |
| The keyboard | Press Cmd+O in any pane of a project's tab, type part of a name, press Enter |
| The command palette | Run **Open a document of the project** |
| A terminal | Hold Cmd and click a path such as `docs/PLAN.md`, or run `kd view docs/PLAN.md` |
| A chat | Click a link to a file in a reply |
| Another document | Click the link in the rendered text |

The first three use the editor pane the tab already has on that project, or
open one beside the focused pane. It tiles, moves and magnifies like any
other pane. It comes back with the saved workspace.

## Reading and editing

- A Markdown file opens rendered. **Edit** shows the text, **Split** shows
  both and **Preview** goes back.
- Cmd+E goes from reading to editing and back. If you last edited in a
  split, it goes back to the split.
- Edits save 0.7 seconds after you stop typing, and on Cmd+S.
- An HTML file opens in a web pane. So does a link to `localhost`,
  `127.0.0.1`, `[::1]` or a name that ends in `.localhost`, from a document,
  a chat or a terminal. Every other web address opens in your browser.
- A picture is drawn when it is a file inside the project. A picture on the
  web is not fetched: its description shows in its place.
- A link to a heading (`#next`) is not followed yet.

### When the file changes on disk

The pane compares the disk with what it last read before every save.

| The pane has | The file on disk | What happens |
| --- | --- | --- |
| No unsaved edits | Changed | The pane shows the new text |
| Unsaved edits | Changed | Nothing is written. The pane asks: **Keep my edits** or **Use the file on disk** |
| Unsaved edits | Deleted | Nothing is written. The pane offers **Write it again** |

- After **Use the file on disk**, Cmd+Z brings your edits back.
- While the question is open, the pane opens no other file over the edits.
- If you close the pane or the app instead of answering, your edits go to
  `unsaved/<name>-1.md` in the state folder, and the file is not touched.
  The next start says how many are there, and **Open the rescued edits** in
  the command palette shows them. Delete a copy when you are done with it.
- There is no watcher. The pane looks when it gets the keyboard, when the
  window comes to the front, when a chat's reply ends, on Cmd+R and before
  each save.

## What is listed

Markdown (`.md`, `.markdown`, `.mdx`) and HTML (`.html`, `.htm`) files. In a
git repository the names come from `git ls-files`: tracked files, and new
ones that no ignore rule covers. Any other folder is walked.

The group is decided by the path alone. The nearest folder decides first,
then the next one up, then the file's own name.

| Group | Words |
| --- | --- |
| Plans | plan, plans, roadmap, roadmaps, masterplan, brief, briefs |
| Decisions | adr, adrs, decision, decisions |
| Handoffs | handoff, handoffs, hand off, hand offs |
| Case studies, evidence | evidence, results, case study, case studies |
| Other | anything else, such as `README.md` |

A word counts only whole, in any case: `plan` is in `PLAN-b.md` and not in
`planner.md`. So `docs/adr/README.md` is a decision and
`docs/evidence/PLAN.md` is evidence.

Left out:

- `node_modules`, `target`, `vendor`, `worktrees` and every folder whose
  name starts with a dot.
- A file or folder with a private name: `.env`, a word such as `secrets`,
  `credentials`, `password`, `private` or `keys`, or an ending such as
  `.pem` or `.key`. The list says how many, and not which.
- A link that leads out of the project's folder.

The list stops at 2,000 documents, 8 folders deep. A walk also stops at
5,000 folders. A list that was cut says "There may be more". Groups are cut
from the end, so plans are the last to go.

### Your own words

```toml
# settings.toml, in the state folder
[documents]
plans = ["rfc"]
other = ["brief"]
skip = ["archive"]
```

`plans`, `decisions`, `handoffs`, `evidence` and `other` add words to a
group, and yours win over the built-in ones. `skip` adds folder names to
leave out. A key that is not known is reported above the list, and the
built-in rules are used.

## Privacy

- Names and text are read on this Mac and drawn. Nothing here sends them
  anywhere. A web page you open can make requests of its own, as it could
  in a browser.
- A link is checked before it opens. One that leads out of the folder, or
  to a private name, is refused, and the window says so.
- The private names are a guard against showing a file by mistake. They do
  not look inside files: a password in `notes.md` is listed as `notes`.

## Where the project ends

A file opened from a terminal or a chat opens under its project, so its
relative links and its list are the project's. A project folder that holds
`.obsidian` stays a vault: every note in its tree, with no groups. A missing
`[[wikilink]]` makes a new note in a vault. In a project it makes nothing.

The app's own handoff log, `handoffs.jsonl`, holds no text, so it is not in
the list. The Handoffs group holds files in the project.

The rules are in `src/documents`, the list and the pane in
`src/app/editor`, and the window's part in `src/app/documents.rs`.
