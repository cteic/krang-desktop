# Demos, and how the window changed: 16 December 2026

All of it is made-up data and stand-in agents. The recordings are in
[the gallery](../../gallery.md), and `scripts/record-demos.sh` makes them
again.

![Two screens over two days: the chat in four steps, then the dashboard in two](changed.gif)

Steps one, two, three and five are kept pictures from the folders beside this
one. Steps four and six are frames of the new recordings. Grey boxes cover
folder paths in the two oldest. `scripts/demos/changed.sh` makes it again.

| Story | Before | Now |
| --- | --- | --- |
| A chat looked like one more pane | `2026-12-15-baseline/chat-dark.png` | [hero](../../images/demos/hero.gif) |
| One list held every tab | `2026-12-16-top-bar/before-sidebar-dark.png` | [projects](../../images/demos/projects.gif) |
| The dashboard was a long page of commands to copy | `2026-12-15-workbench/dashboard-dark.png` | [dashboard](../../images/demos/dashboard.gif) |
| An agent that was refused had no way to ask | no picture: there was nothing to see | [permission](../../images/demos/permission.gif) |
| A handoff was a row of names under the chat | `2026-12-15-workbench/handoff-dark.png` | [agents](../../images/demos/agents.gif) |
| Usage was a page to visit | `2026-12-15-workbench/usage-dark.png` | [usage](../../images/demos/usage.gif) |
| Pull requests were read on GitHub | no picture | [review](../../images/demos/review.gif) |

## Measured

| What | Figure |
| --- | --- |
| Recordings | 14, each 1280 by 800, 15 pictures a second, 10 to 24 seconds |
| Size | 0.1 to 1.3 MB each, 8.8 MB in all, 4.4 MB on the README |
| Time to make all fourteen | about 8 minutes, on a Mac busy with other builds |
| Visual check after its data moved | 27 pictures of 14 scenes drawn again, each 0.000% different |
| Tests | 911 pass, 9 of them new |

Not measured: the other 73 kept pictures were not drawn again here, and the
GIFs were not looked at on GitHub.

## Opinion, not measured

- The tabs and the panel are easier to follow than one list.
- A moving picture shows the questions before a command better than a still.
- No viewer test was run.

## What the recordings found

- The app's own screenshots left out the text of every editor, so a typed
  message looked empty. The renderer drops that text when the window is laid
  out again, before the picture. A recording takes its picture while drawing.
- Chats can be reopened from the panel, but no screen searches what was said
  in them. The search exists in `src/shell/history.rs` and nothing calls it.
- A plan for later today can be marked done now, and its hours count at once.
