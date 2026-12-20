# Sessions and notes

Which chats are going, what state each is in, and how one chat leaves a
note for another. The rules are in `src/chat/state.rs` and
`src/chat/note.rs`. The list is `src/app/sessions.rs`.

## The five states

Every chat is in exactly one state. One function, `chat::state::of`, works
it out, and the rail, the tab bar, the status line, the dashboard and
`kd sessions` all ask it.

| State | When | Marker |
| --- | --- | --- |
| Needs you | A permission request waits, or the last turn ended on a question | a ring |
| Blocked | The last turn failed or reached a limit | a square |
| Ready | A turn ended, or a note came, and you have not looked at the chat since | a bar |
| Running | A turn is running | a dot |
| Idle | Nothing to report | none |

The order of the table is the priority. A tab shows the most urgent state
of its chats, and so does the Dashboard row of the rail, with a count.
Example: one chat blocked and two running shows a square and `1`.

Rules worth knowing:

- **Looked at** means the window is in front and the chat is the pane
  with the keyboard in the tab on show. A chat beside the one you type in
  still counts as not looked at.
- **A question** is a guess from the text: the agent's last message ends
  with a question mark. It counts only for a turn that ended since the app
  started, so old chats do not all ask for you after a restart.
- Ready is not saved. After a restart no chat is ready. Blocked comes from
  the saved transcript, so it survives.

## The sessions list

The dashboard lists every chat open in the window, beside its issues,
in any tab and any project: state, title, last line of the last reply,
project, agent, and how long the turn has run or how long ago it ended.
It is sorted by priority, then by what happened last.

| Keys | Action |
| --- | --- |
| Cmd+J | Go to the most urgent chat you are not already in |
| Cmd+Shift+J | Show the list |
| Click a row | Go to that chat |

A chat held to local models shows `Title hidden` and no last line. Its
title is shown only in its own pane, unless **Show chats held to this Mac**
is on in Settings, Privacy. `kd` never gives an agent its title, whatever
that says.

## Notes between chats

A note is a short plain text that one chat leaves for another. An agent
leaves one with the `kd_note` tool, a shell with `kd note p3 the text`,
and you with the **Note** button on a row of the list.

A note runs nothing. It waits in the receiving chat as a card that says
who it is from. The receiving agent is not told. Two buttons end it:

| Button | What happens |
| --- | --- |
| Send to this agent | The note becomes the chat's next message, and a turn starts |
| Dismiss | The card goes. The transcript keeps one line. The agent never sees the note |

While the receiving chat's turn runs, the card is held back and one line
says how many notes wait.

The rules below are checked when a note is left and again when you press
Send, because the chat may have moved to another agent since. A refused
note stays on its card, which says why. A chat that takes in a note from a
local-only chat is local only from then on.

The message the agent gets says the note came from another chat and names
that chat's agent. It does not carry the other chat's title. Your own note
is sent as you wrote it.

### What is refused

Each refusal goes back to the caller with its reason.

| Rule | Example |
| --- | --- |
| A local-only chat and a chat on a hosted agent never exchange notes | A Claude Code chat writes to a chat opened on a sensitive issue: refused |
| A chat can refuse all notes | Set with the toggle in the Note form of its row. Not saved |
| A note is at most 500 characters, and is never cut to fit | 501 characters: refused |
| A note is plain text | An escape character: refused. A new line is fine |
| At most five notes wait in one chat | The sixth: refused |
| A note stays in its window | An id is a pane of the window that owns the caller's socket. `4242:p3` is not an id |
| A chat cannot write to itself | `kd note` with its own id: refused |

A terminal pane counts as hosted, because the app cannot tell what runs
in it. Your own note from the list passes every rule but the length and
plain text ones: you could type the same words in the chat.

The note's text is drawn as plain text, never as Markdown. Link syntax in
it is shown as written and opens nothing. Characters that hide or reorder
text are written out, as in a permission request.

## What a hosted agent can learn through these tools

`kd_sessions` and `kd_note` are given to every agent that gets `kd`, in
read-only chats too. A hosted agent's tool results leave this machine, so
this is all it can learn:

| Tool | What comes back |
| --- | --- |
| `kd_sessions` | For every other chat in the window: its pane id, its agent, and its state |
| `kd_sessions` | A title and a project name, only for a chat that is not local only and is in the caller's own project |
| `kd_note` | That the note waits, or why it was refused |

It never gets what was said in another chat, a last line, a folder path,
or the title of a chat in another project. From a refusal it can tell
that a chat is local only, that it refuses notes, or that it holds five.

`kd_panes` is older and wider: it gives the title of every pane in every
tab. It now hides the title of a local-only chat. It still gives titles
across projects. That is a choice to confirm, see the journal.

## Not built

A macOS menu bar item. The bindings for it are not in the build: see the
journal entry "sessions and notes" for what it needs.
