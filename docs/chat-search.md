# Search chats

Search chats finds a kept chat by what was said in it, and opens it at the
message that matched.

## Ways in

| Where | What to press |
| --- | --- |
| Anywhere | Cmd+Y |
| The rail, at Home or in a project | **Search chats**, under New chat. It shows once a chat is kept. |
| The command palette | "Search chats" |

## What you type

- Several words match in any order, anywhere in one chat. Example: `import
  ledger` finds a chat where you asked about the ledger and the agent later
  wrote about the import.
- Words in quotes are a phrase: `"blank date"` does not find "a date left
  blank".
- Case and accents do not matter: `cafe` finds `Café`.
- A word of one letter beside longer words is left out. A query of one
  letter asks for two.

Results come as you type. Each row has the chat's title, its project, its
agent, when it last changed, and a line of the best message with the words
marked. A chat with every word in one message comes before one that spreads
them over several, and then the newest comes first.

The filters under the query:

| Filter | Choices |
| --- | --- |
| Where | This project, or Every project. In a project it starts on This project. |
| Agent | Any agent, or one agent the history has chats with |
| Who said it | Anyone, Me, or The agent. The title counts as yours. |
| Source | Any source, Krang Desktop, or one app the history has imported chats from. Shown once a chat is imported |
| Show noise | Imported chats the archive marked as noise, such as a test or a greeting. Hidden until this is on |

An imported chat was had in another app, so an Agent filter leaves it out.
Its row says where it came from: "Imported from Claude, Sep 2026".

## Opening a result

Enter, or a click, opens the chat at the message that matched. The find bar
is open over it with your words marked, and Up and Down go to the match
before and the next one. A chat that is open already is shown, not opened a
second time.

While a message is marked, it shows its text as it was written: Markdown is
not drawn until the find bar closes. Escape closes it.

## Find in an open chat

Cmd+F in a chat opens the same find bar, on the newest match. Enter goes to
the next match.

## Privacy

- The search runs on this Mac. No model is asked, and nothing is sent.
- A chat held to models on this Mac shows as `Title hidden` with no text.
  **Show held chats** shows them until the panel closes. The next panel
  starts as Settings, Privacy, **Show chats held to this Mac** says. That is
  off until you turn it on.
- `kd` has no command that searches or lists the history, so an agent in a
  chat cannot read the results.
- Only the app's own files in `chats/` are read. Chats in the trash, and the
  records of other programs, are not searched.

## When something is wrong

| What you see | Why |
| --- | --- |
| Type 2 letters or more. | The query has one letter. |
| No chat has all of these words. Try fewer words, or Every project. | Nothing matched. The line names each filter that narrows the search. |
| 1 chat file could not be read, so it was not searched. | A file in `chats/` is damaged. It is left as it is. |

## Speed

The search never runs on the window's thread. Each key starts a new search.
The one before it stops, and anything it still sends is dropped.

A plain read of every chat took 664 ms for the 2,000 made-up chats below, so
the app keeps a word index, `chats/search.idx`. It lists the words of each
chat, and a search then reads only the chats that have every word. The index
is checked against the files before each search: a chat that changed is read
again, one that is gone is dropped, and a damaged index is built again. It has
the same file permissions as the chats. Deleting a chat takes it out of the
index at once. Opening the panel brings the index up to date in the
background.

Measured on 2,000 made-up chats of 51 kB each, 102 MB in all, on a Mac under
heavy load from other work (load average above 500), with this crate built at
optimisation level 3. This repeats it:
`CARGO_PROFILE_DEV_OPT_LEVEL=3 cargo test --lib -- --ignored --nocapture two_thousand`.

| Search | First result | All results |
| --- | --- | --- |
| Two rare words, files not in the cache (see below) | 30 ms | 31 ms |
| Two rare words, again | 33 ms | 34 ms |
| Two words in every chat | 37 ms | 664 ms |
| A phrase in no chat | none | 31 ms |
| Building the index from nothing | | 947 ms |

The index of these chats is 13.7 MB, and the test peaked at 83 MB of memory,
17 MB of it before the index was built. The made-up words are few, so every
word is in nearly every chat. Real chats have more words, each in fewer
chats, so their index differs in size: unmeasured.

Not verified: that the "not in the cache" run read from the disk. The test
asks macOS to drop each file from its cache, and that run was no slower than
the next, so the request may have done nothing.
