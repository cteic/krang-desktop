# Krang Desktop: the full guide

Krang Desktop, written in Rust on
[iced](https://github.com/iced-rs/iced) 0.14. It began as a spike to find out
whether moving off Tauri and React was worth it. The results in
[spike-results.md](spike-results.md) said yes, and the Tauri app has since left
the repo. It has the shell (tabs, tiling panes, session
restore, layout files), five panes (terminal, chat, web, files and a
Markdown editor over a vault) and `kd`, the tool a program in a terminal
pane drives the app with. macOS is the target. Saved state keeps the folder
name `ie.cteic.krang-shell` from the spike, because the first version's data is
in `ie.cteic.krang-desktop`. Every command here runs from the repo root.

## How it looks

The bar across the top names the place you are in, Home or a project, and
has that place's own tabs. The rail on the left lists your projects, and is
where you go to another one. Each pane
is a rounded surface. The focused pane is brighter. Beside other panes its
status line is also filled with the accent colour. A pane that is alone has a
plain line.

| Dark | Light |
| ---- | ----- |
| ![One pane of each kind, dark](images/workspace-dark.png) | ![One pane of each kind, light](images/workspace-light.png) |
| ![A chat with a tool step, code, a cost and a failed run, dark](images/chat-dark.png) | ![The same chat, light](images/chat-light.png) |
| ![The command palette, dark](images/palette-dark.png) | ![The command palette, light](images/palette-light.png) |

The app follows the system's light or dark appearance and changes with it
while running. Dark is used when the system does not say.
`KRANG_THEME=light` or `KRANG_THEME=dark` fixes the choice.

### The top bar

| Part | What it does |
| ---- | ------------ |
| The name at the left | The place that is open: **Home**, or a project's name |
| The star beside a project's name | Keeps the project in the rail's list, and in the order of the Cmd+number keys |
| The × beside a project's name | Closes the project and all its tabs |
| The tabs | The chats, files and terminals open in this place. The one on show is filled. A dot says a chat in another tab has something to report |
| **+** after the tabs | A new chat here, as Cmd+N |
| The folder | Opens a project, as Cmd+Shift+O |
| The magnifier | Commands and panes, as Cmd+K |
| The cog, in a narrow window | Settings, as Cmd+comma, in five pages: Look, Privacy, Alerts, Agents and Chats. A wide window has it at the foot of the strip |

Drag an empty part of the bar to move the window. Double-click it to zoom.

- Press a tab to show it. Double-click its name to rename it. Drag it along
  the bar to reorder it. Its × closes it.
- At Home the tabs are the chats and terminals that belong to no project,
  filtered by the Chat and Code switch. The app's own pages are not tabs:
  they are in the strip of icons.
- To go to another place, press a project in the rail. To go Home, press
  the dashboard's icon in the strip, or Cmd+1.
- A window under 900 points wide has no rail. Its top bar keeps **Home**
  and a tab for each open project, with the place's tabs on a row below.

### The bar along the bottom

A thin bar under everything says what is left to spend and what wants you.

| Part | What it shows |
| ---- | ------------- |
| An agent's mark, at the left | One for each agent whose CLI printed a share: a meter of its tightest limit, then each limit's share used and the time until it resets |
| **84%** in amber | A fifth or less is left |
| **Used up** in red | A limit is reached, or a turn ended at one. "back in 40 min" follows when the CLI printed a reset time |
| "read 2 h ago" | The reading is an hour old or more. Its meter is grey |
| "On this Mac" | The agent's model runs here and has no allowance |
| "12.6k tokens today, no allowance read yet" | No CLI has printed a share. Nothing is estimated |
| The counts, at the right | The chats that need you, are blocked, are ready or are working |
| The clock | How long agents ran today in this app, from the turn lengths in `ledger.jsonl` |

- An agent with no share printed has no mark in the bar. The usage panel
  names it and says why.
- A press on the left opens the usage panel, with every agent and the
  tokens of today. A count goes to the dashboard, and the clock to the
  worklog.
- A window under 900 points wide keeps the marks, the shares and the
  counts, and drops the words.
- The figures are read at start and once a minute. The rules are in
  `src/app/usage_bar.rs` and `src/shell/spend/standing.rs`.

The top bar no longer has a usage figure. It showed the same share, or the
same tokens of today.

The **Chat** and **Code** switch at the top of the rail shows one half of
Home: chats with no folder, or chats and terminals in a folder. Each side
keeps its own place. See [chat-code.md](chat-code.md).

The rail lists your projects under headings you name in `settings.toml`,
at Home and in a project alike. The project that is open is marked, with
**Documents** under its name. A tab with several panes has them listed
under **This tab**. See [rail-projects.md](rail-projects.md).

### The strip of icons

A narrow column at the far left of a wide window has one icon for each of
the app's own pages, and the settings at its foot.

| Icon, top to bottom | Page |
| ---- | ---- |
| Four squares | Dashboard. A mark at its corner is the most urgent state of any chat |
| A calendar | Calendar |
| A clock | Worklog |
| Two joined dots | Reviews. A number at its corner counts the pull requests that need you |
| A chart | Usage |
| A branch | Graph |
| Two columns | Compare |
| A list of ticks | Plugins |
| A cog, at the foot | Settings, as Cmd+comma |

- Rest the pointer on an icon to read its name.
- The page on show has a filled icon.
- Every page is there on both sides of the Chat and Code switch. Going to a
  page of one side still moves the switch: see [chat-code.md](chat-code.md).
- Reviews shows its number once a Reviews page is open and has read the pull
  requests. Before that it shows none.
- A window under 900 points wide has no strip. Use the command palette
  there, such as "Go to the calendar".

Drag the rail's right edge to make the rail wider or narrower. Double-click
the edge to put it back. What you choose in the settings panel, and the
rail's width, are kept in `preferences.json` in the state folder.

### The Dock icon and the menu bar mark

`scripts/bundle-macos.sh` makes the Dock icon from `assets/icon/icon.png`, a
1024 pixel square. To use your own picture, replace that file and run the
script again. Leave about 100 clear pixels at each edge, as Apple's icons do.
To keep the app in the Dock, right-click its icon there and choose Options,
then Keep in Dock.

The mark in the menu bar is `assets/icon/menu-bar.png`, 36 pixels, black on
clear: macOS colours it. A press brings the window to the front. The number
beside it is how many chats wait for you. The settings panel turns it off.
`scripts/draw-icon.swift` draws both pictures.

Every colour, text size, space, radius and font family is in `src/style`.
`tokens.rs` holds the colours for both modes and `widget.rs` holds one style
per widget role, so a different look is a change to that folder alone. The
terminal's 16 colours come from the same tokens. Tests check that every text
colour has at least 4.5:1 contrast on each background it is drawn on.

Text is set in Inter and JetBrains Mono, which the app carries in
`assets/fonts` (both under the SIL Open Font License, Version 1.1). The
family names are two lists in `src/style/mod.rs`, and the type scale, the
spacing and the rules for colour are in `docs/design-system.md`.

`KRANG_SCALE=2` draws every point as two pixels, so a picture taken on a
plain screen shows what a Retina screen shows. `KRANG_SCALE=1.15` is a
larger interface. The window size is counted in scaled points, so a picture
at scale 2 has twice the pixels of `KRANG_WINDOW_SIZE` each way.

To take these screenshots again, run the `showcase` self-test (see
`src/app/selftest.rs`) with `KRANG_WINDOW_SIZE=1280x800`, and capture the
window with `screencapture -l`.

### Recording the demos

The pictures in the [gallery](gallery.md) are made from made-up data by one
command. It needs ffmpeg and a GUI session, but no screen recording
permission, and it works with the screen locked.

```sh
cargo build --release
scripts/record-demos.sh               # all of them, about eight minutes on a busy Mac
scripts/record-demos.sh review hero   # only those
```

- `scripts/demos/<name>.tour` is the script of one: `click "Usage"`,
  `type ...`, `key cmd+k`, `wait 800`. `src/app/tour/script.rs` lists the
  cues. Words name a place in the window, so a moved button is still found,
  and a missing one stops the recording with the line it was on.
- `scripts/demos/list.sh` gives each demo its theme and its first screen,
  and `scripts/demos/data.sh` the data the visual check does not have.
- The app plays the script itself, as `KRANG_SELFTEST=tour`. It starts only
  when every agent, the tracker, GitHub and the devices are stand-ins. It
  refuses to press a button that posts a review. A request is answered only
  when `KRANG_SELFTEST_PERMIT=allow` is set, as in the other self-tests.
- Time is counted in pictures, 15 to a second, so a busy machine takes
  longer and the recording is still smooth.
- Each recording stays in `target/demos` at two pixels to a point.
  `scripts/make-gif.py <clip> <out.gif> [width] [hold-s]` makes another size.
- These pictures have the text of every editor. Web views are left out.

`KRANG_SELFTEST_FRAMES=<dir>` still writes a picture every 80 ms while any
other scenario runs, and `scripts/make-gif.py <dir> <out.gif>` joins them.
Set `HOME` to a demo folder and `KRANG_STATE_DIR` to an empty one, so the
frames show neither your files nor your saved workspace.

`KRANG_SELFTEST_SHOT=<file.bmp>` makes any self-test write what the window
has drawn just before it exits. The app draws the picture itself, so this
works with the screen locked, where `screencapture` does not. It leaves out
the text of an editor and every web view. The files and `kd` pictures below
were made this way, with `HOME` set to a demo folder.

## Build and run on macOS

You need Rust 1.90 or later (`rustup default stable`).

```sh
cargo run --release
```

Open a layout file:

```sh
cargo run --release -- --layout docs/examples/demo.toml
```

Build an app bundle, which the Dock and the app switcher need:

```sh
scripts/bundle-macos.sh
open "target/release/Krang Desktop.app"
```

### Open a window without taking the keyboard

```sh
KRANG_QUIET=1 "target/release/Krang Desktop.app/Contents/MacOS/krang-desktop"
```

With `KRANG_QUIET=1` the app does not activate itself at launch, so the app
you are typing in keeps the keyboard; the window opens behind it. Click the
window to use it. This is a six-line patch to the vendored `iced_winit`, see
[vendor/README.md](../vendor/README.md). `open -a` activates an app on its own,
so start the binary inside the bundle directly as above.

### What a new window opens with

A window with nothing saved opens one chat, on the first agent installed
that has tools: Claude Code, then Codex, Gemini, Antigravity, Qwen Code
and OpenCode. With none of them it opens a Local chat. `KRANG_START=terminal` opens a
terminal instead, as before.

The app looks for each agent's program when it starts. The agent button in
a chat's footer cycles through the installed ones only, the palette has an
"Add a ... chat pane" command only for an installed agent, and a chat whose
agent is missing says so above the message box before you send.

A program is found in this order:

1. The agent's variable, such as `KRANG_CODEX_BIN`.
2. `settings.toml` beside the saved workspace:

   ```toml
   [agents]
   codex = "~/tools/codex"
   antigravity = "/opt/google/agy"
   ```

3. The first match in `~/.local/bin`, `~/.cargo/bin`, `/opt/homebrew/bin`,
   `/usr/local/bin`, `~/.local/share/mise/shims`, then the `PATH`.

A name under `[agents]` that is no agent is reported on standard error and
the file is not used. The file is read once, at start.

### Chat agents

A chat pane talks to one of seven agents. The palette has an "Add a ... chat
pane" command for each one that is installed, `kd chat --agent` and layouts take the lowercase
name, and the agent's name in the pane's footer switches an empty chat to
the next one.

| Agent       | Name     | Runs                                            | Read only / edit                  |
| ----------- | -------- | ----------------------------------------------- | --------------------------------- |
| Claude Code | `claude` | `claude -p --output-format stream-json ...`     | `--permission-mode plan` / `acceptEdits` |
| Codex       | `codex`  | `codex exec --json ...`                         | `-s read-only` / `workspace-write` |
| Gemini      | `gemini` | `gemini --output-format stream-json ...`        | `--approval-mode plan` / `auto_edit` |
| Antigravity | `antigravity` | `agy --output-format stream-json ... -p=<message>` | `--mode plan` / `accept-edits` |
| Qwen Code   | `qwen`   | `qwen --output-format stream-json ...` on Ollama | `--approval-mode plan` / `auto-edit` |
| OpenCode    | `opencode` | `opencode run --format json ...`              | `--agent plan` / `build`          |
| Local       | `local`  | this app's own binary as `krang-desktop --local-agent` | text only, no tools          |

Each one keeps its session between messages: Claude, Gemini and Qwen Code
with `--resume`, Codex with `exec resume`, Antigravity with
`--conversation`, OpenCode with `--session`.

A Claude or Codex chat pane picks its model with the model button in its
footer. Each press moves to the next model in the list, then back to the
default model, which the agent's own settings set. A chat can change
model between messages, so a conversation that began on a cheap model
can move to a stronger one and keep its session. Each reply's ledger
entry records the model it asked for.

| Agent       | Model list from      | When the variable is not set | Passed as             |
| ----------- | -------------------- | ---------------------------- | --------------------- |
| Claude Code | `KRANG_CLAUDE_MODELS` | `haiku`, `sonnet`, `opus`    | `--model <name>`      |
| Codex       | `KRANG_CODEX_MODELS`  | none, so no picker           | `-c model="<name>"`   |
| Antigravity | `KRANG_ANTIGRAVITY_MODELS` | none, so no picker      | `--model <id>`        |
| OpenCode    | `KRANG_OPENCODE_MODELS` | none, so no picker         | `--model <provider/model>` |

Each variable takes names separated by commas, such as
`KRANG_CODEX_MODELS=gpt-a,gpt-b`. A layout sets a chat's starting model
with `model = "haiku"`, and a saved tab keeps it. No mode turns off an agent's own
permission checks, so nothing runs with `yolo` or a skipped sandbox.

Gemini reads the prompt on standard input and runs headless. Gemini CLI
refuses to run headless in a folder it has not trusted, so until you press
Trust in the pane it gets no `--skip-trust`, and a run there fails unless
the folder is already trusted in Gemini itself.

Antigravity is the `agy` command, signed in with `agy login`. The app
stores no Google credential. Read only is the CLI's `plan` mode: the agent
may write a plan into its own folder under your home directory, and
nothing into the project. `agy models` prints the ids
`KRANG_ANTIGRAVITY_MODELS` takes. It reports tokens and no price, so its
cost shows as unknown. It gets no `kd` yet: the CLI takes an MCP server
only from its settings.

Qwen Code is an agent with tools that runs a model on your own Ollama,
through its OpenAI-style endpoint at `$OLLAMA_HOST/v1`. Install it with
`npm install -g @qwen-code/qwen-code`. Its turns cost nothing, so the usage
pane counts them as free. Until you press Trust it runs with `--safe-mode`,
which keeps the folder's own context files, hooks and MCP servers out.
Its tokens are counted for each model call, so one reply can add several
usage lines. An entry under `modelProviders` in `~/.qwen/settings.json`
whose `id` is the model's name outranks the base URL the app passes, so
such an entry decides where that model runs.

OpenCode is the `opencode` command. Install it with
`npm install -g opencode-ai`. The app does not choose its model: OpenCode
reads its provider and default model from `~/.config/opencode/opencode.json`,
and `opencode models` prints the names `KRANG_OPENCODE_MODELS` takes. With
no config it uses its maker's hosted models, so to keep it on this Mac the
config must name a local provider and enable only that one:

```json
{
  "model": "ollama/qwen3.5:9b-q8_0",
  "enabled_providers": ["ollama"],
  "share": "disabled",
  "permission": { "bash": "ask", "webfetch": "ask" },
  "provider": {
    "ollama": {
      "npm": "@ai-sdk/openai-compatible",
      "options": { "baseURL": "http://127.0.0.1:11434/v1" },
      "models": { "qwen3.5:9b-q8_0": {} }
    }
  }
}
```

Read only is OpenCode's `plan` agent and edit is its `build` agent. `build`
follows the `permission` rules in that config, and with none it runs shell
commands unasked. The app never passes `--auto`. OpenCode prints tokens for
each model call, so one reply can add several usage lines. It gets no `kd`
yet: it takes an MCP server only from its config. It reads a folder's own
`opencode.json` and has no flag to leave it out, so the Trust button does
nothing for it.

Local sends the conversation to Ollama's `/api/chat` with streaming on,
over plain http with no extra dependency. It costs nothing, and the pane
shows its tokens at $0. It keeps each conversation in
`local-chats/<session>.json` in the state folder below. If the connection or
model is wrong, the pane shows what to check instead of switching to a hosted
model. See [how to import a downloaded GGUF](local-model-setup.md).

| Variable            | What it sets                                  | Default                  |
| ------------------- | --------------------------------------------- | ------------------------ |
| `OLLAMA_HOST`       | Where Ollama listens, `host:port` or `http://host:port` | `http://127.0.0.1:11434` |
| `KRANG_LOCAL_MODEL` | The Ollama model the Local agent uses         | `qwen3.5:9b-q8_0`        |
| `KRANG_QWEN_MODEL`  | The Ollama model Qwen Code uses               | `qwen3.6:35b-a3b-coding-mxfp8` |
| `KRANG_CLAUDE_BIN`, `KRANG_CODEX_BIN`, `KRANG_GEMINI_BIN`, `KRANG_ANTIGRAVITY_BIN`, `KRANG_QWEN_BIN`, `KRANG_OPENCODE_BIN`, `KRANG_LOCAL_BIN` | Another program to run as that agent, such as the fake agent | the first match on the PATH, or this app for Local |

A thinking model such as the default thinks before it writes, and the pane
shows only the answer, so the first words can take a while.

### Chat without an account

The chat pane runs the `claude` or `codex` command it finds on the PATH.
To try it without either, point it at the fake agent:

```sh
KRANG_CLAUDE_BIN=$PWD/scripts/fake-agent KRANG_CODEX_BIN=$PWD/scripts/fake-agent cargo run --release
```

The fake agent streams a Markdown reply with a tool call, cost and tokens. A
message containing `slow` streams for ten seconds (try Stop), `error` fails
with an error result, and `crash` exits with a message on standard error.

### Notifications

`src/shell/notify.rs` decides when the end of a turn is worth a macOS
notification, and posts it. The chat pane does not call it yet.

A note goes out only when the person is not looking at that chat: another
app has the keyboard, or the chat is in another tab. A finished turn must
also have taken 10 seconds or more. A failed turn, or an agent that waits
on the person, always counts. The words are the chat's title, the agent
and the outcome, such as "Codex finished in demo-api" or "Claude Code
failed: usage limit". The reply and the agent's own error text never go
into a note, so nothing private reaches a lock screen.

```toml
# settings.toml, in the state folder
[notifications]
enabled = true
after_seconds = 10
```

The app bundle posts through the system's notification centre, under its
own name. `scripts/bundle-macos.sh` signs the bundle for this Mac only,
because macOS refuses to let an unsigned bundle ask. The first note makes
macOS ask once whether Krang Desktop may send notifications: click Allow. If
that question is missed, turn them on under System Settings, Notifications,
Krang Desktop. A "no" there is respected. A binary run without a bundle, as
`cargo run` does, posts through `osascript`, which macOS shows as coming
from Script Editor. `KRANG_QUIET=1`, a self-test and a test run post nothing.

### Attaching files and pictures

`src/chat/attach.rs` turns files into what each agent takes. The message
box does not call it yet.

| Agent | A text file | A picture |
| --- | --- | --- |
| Claude Code | Its path, listed above the prompt | The same: it reads the picture itself |
| Codex | Its path, listed above the prompt | `--image <file>` |
| Antigravity | Its path, listed above the prompt | The same |
| Qwen Code (local) | Its path (not seen to work: no reply in two tries) | Refused, with the reason |
| Gemini | Its path (not tried: not installed here) | Refused |
| Local (text only) | Its words, put in the prompt | Refused |

A picture is told by its first bytes, not its name: PNG, JPEG, GIF or
WebP, up to 10 MB. A text file may be up to 1 MB. `@src/main.rs` in a
draft names a file in the chat's folder, and `@"my notes.txt"` one with a
space. A mention never reaches outside that folder, by `..`, a full path
or a link. A pasted picture is kept under `attachments` in the state
folder, named from its bytes. A chat marked local only refuses to send
anything to an agent that is not a model on this Mac.

### Where things are kept

The workspace (tabs and their names, panes, each pane's directory, note,
URL, chat transcript, unsent message and open folders) is saved to `~/Library/Application
Support/ie.cteic.krang-shell/workspace.json` as it changes and when the
window closes, and comes back at the next start. `--fresh` starts empty.
`KRANG_STATE_DIR` moves the folder, which the tests use. A window opened
with `--layout` does not save.

A `workspace.json` or `projects.json` that cannot be read is moved to
`workspace.unreadable-<date>.json` in the same folder, and the window says
where. If it cannot be moved, the window says so and saves nothing.

Quitting by any way, such as Cmd+Q, the Dock, a logout or the window's close
button, stops every agent, answers waiting permission requests no, and
saves. It takes two seconds at most, and an agent that ignores the stop is
killed. An app that was itself killed cannot do this. It keeps a list of its
agents in `running-agents.json`, and the next start stops any that still run
and says how many.

One copy of the app runs for each state folder. A second one says so and
stops, because two would write over each other's saved work.

Layouts saved from the app go in the `layouts` folder beside that file.

### Chat history

Each conversation is kept in a file of its own, `chats/<id>.json` in the
same folder, so a chat can be found again after its pane is closed. The
file holds the title, agent, model, folder, project, permission and the
whole transcript. `chats/index.json` holds everything but the transcripts,
so the list opens without reading every file. The app builds that index
again from the files when it is missing or out of date, and a file it
cannot read is left out of the list and not touched.

| What happens | What is kept |
| --- | --- |
| A chat in which nothing was said or typed | Nothing |
| A chat closed with an unsent message | The message, which is back in the box when the chat is reopened |
| A chat closed in the middle of a reply | The part that had arrived, marked stopped |
| A chat opened on a sensitive issue | A `local_only` mark, so reopening it stays on a model that runs on this Mac |
| Delete | The file moves to `chats/trash`. Nothing is removed until the trash is emptied |

The files are plain JSON and are not encrypted. The storage is in
`src/shell/history.rs`. **Search chats** (Cmd+Y) finds a kept chat by what
was said in it and opens it at the message: see
[chat-search.md](chat-search.md). Chats from Claude, ChatGPT, Claude Code
and Codex can be imported into the history, read-only: see
[imported-chats.md](imported-chats.md).

A new editor pane opens the folder in `KRANG_VAULT`, or else the folder the
app was started in.

## Projects

A project is a folder you work in. The rail lists your projects, and the
top bar has the tabs of the one that is open.

| To | Do this |
| -- | ------- |
| Open a project | Press Cmd+Shift+O, or the folder in the top bar. Type part of its name, or a folder such as `~/src/api`, then Enter. |
| Go to a project | Click it in the rail, or press Cmd+2 to Cmd+9. You get the tab you last had open in it. |
| Keep a project listed | Click the star beside its name in the top bar. Favourites come first, by name. |
| Close a project | Click the × beside its name in the top bar. With several tabs inside, it asks for a second press. A project with a chat at work stays open. |

- The list offers the projects you have opened, then every git repository
  directly inside `~/src`. `KRANG_PROJECT_ROOTS=/work:/clients` names other
  folders to look in.
- A new tab or pane in a project starts in the project's folder.
- Cmd+2 to Cmd+9 count the projects of the side on show, Chat or Code,
  with something open in them, and that side's favourites, favourites
  first. A narrow window has no switch: its top bar shows every project in
  that order. A wide window does not show the order.
- Opening a project closes nothing. The projects are kept in
  `projects.json` beside the saved workspace, and each tab keeps its
  project across a restart.

## Worktrees

A worktree is a second working folder of one git repository, on its own
branch. Each agent session that may edit files is meant to get one, so two
sessions never edit the same files. `src/shell/worktree.rs` plans, makes
and checks them, and `src/shell/worktree/removal.rs` removes them.

| Project folder | A session's worktree goes in |
| -- | ------- |
| `~/src/demo/main`, with `worktrees` beside it or nothing else in `demo` | `~/src/demo/worktrees/<task>` |
| Anything else, such as a flat `~/src/demo` | `~/.krang-worktrees/demo/<task>` |

- `KRANG_WORKTREE_ROOT=/work/trees` moves the second place. So does
  `root = "/work/trees"` under `[worktrees]` in `settings.toml`. The
  variable wins.
- The branch is `feat/<issue id>-<title>` in lower case, at most 50
  characters, such as `feat/cte-123-short-title`. A taken name gets `-2`.
- The branch starts from the remote's default branch (`origin/HEAD`), or
  else from the branch the project is on. No branch name is assumed.
- Starting an issue fetches first. After 60 seconds the fetch is stopped and
  the branch starts from what is on disk. The window says so.

### Give a chat its own copy

An empty chat in a git repository says **Where it works**. **Project
folder** is the default. **Its own copy** makes a worktree when you send the
first message.

- The branch is named after the name you type, or else after the first line
  of your message. The chat shows the branch before you send. In a chat held
  to models on this Mac, your words are not used: without a typed name the
  branch is `feat/session`.
- The worktree starts from the project's default branch. Changes you have not
  committed are not in it. Neither is any file git does not track, such as
  `.env` and installed dependencies. The app does not copy them.
- If no worktree can be made, nothing is sent. The chat says why, and your
  message stays in the box. **Use the project folder** goes back.
- What you set before the first message stays set: the agent, read only or
  edit, and trust in the folder.
- The choice is not saved. After a restart an empty chat is back on the
  project folder.
- The header of every chat shows its folder and branch. The branch is read
  again when a turn ends.

### See and remove worktrees

Open the list with **Show worktrees** in an empty chat, **Worktrees** in a
project's work pane, or **Show the project's worktrees** in the palette. Each
row shows the folder, the branch, commits not merged into its base, unsaved
files, whether it is pushed, what is open in it, when it last changed, and
its size. Cargo's build output is counted apart from the rest.

**Remove...** only looks, and shows what would go. **Remove this worktree**
then does the same checks again and removes it. There is no way to force it.
It is refused, with the reason, for:

| Refused | Why |
| -- | ------- |
| The project folder | It is the repository's first checkout |
| A changed or new file | It would be lost |
| A commit on no other branch and no remote | Nothing else has it |
| A chat, terminal, editor or preview open in it | It is still in use |
| Any program that runs from a file in it, works in it or has a file in it open | It would lose its files. The row names the program |
| A lock, or another worktree inside it | Someone put it there |

If the check for programs fails, that is a refusal too. The check sees the
programs your user may see. A program whose only link to the folder is a name
in its arguments is not found.

- Git deletes ignored files with a worktree and does not say so. The question
  names the ones that look like your own, such as `.env.local`. Build output
  it knows, such as `target` and `node_modules`, is not named.
- A file marked `skip-worktree` or `assume-unchanged` in git looks unchanged,
  so an edit to one is not seen.
- "Pushed" is what the last fetch saw. The list does not fetch.
- The branch stays. After a removal you can delete it with a button of its
  own, which runs `git branch -d`. Git keeps a branch that is not merged into
  the branch the project folder is on.
- **Clear build output...** deletes cargo's `target` folder and nothing else,
  also after a second click. It helps when the worktree has to stay. It needs
  a real `target` folder at the top, with cargo's `CACHEDIR.TAG` in it and no
  file that git tracks. The same check for programs applies, so close a
  terminal that is in the worktree first.
- Nothing is removed or cleared on its own.

`docs/worktree-layout.md` compares the layouts and says how to move an
existing flat checkout to `<project>/main`. The app never moves one.

## Tabs

A tab shows the title of the pane that has the keyboard until you name it.

| To | Do this |
| -- | ------- |
| Name a tab | Double-click it, or run **Rename the tab** from the palette. Enter keeps the name, Escape drops it. An empty name gives the tab back to its panes. |
| Move a tab | Drag it over another tab, or run **Move the tab left** or **Move the tab right**. |
| Save a tab as a layout | Run **Save the tab as a layout**. The file is `layouts/<name>.toml`, where the name is the tab's name in lower case with dashes. A layout saved under the same name before is replaced. |
| Open a saved layout | `krang-desktop --layout <name>`, for example `--layout api-review`. |

A saved layout holds where the panes go and what they open. It leaves out
what a pane has done since: a chat's transcript and trust, the folders open
in a files pane, and whether a pane is magnified.

## Shortcuts

Cmd is the Super key on Linux.

| Keys                     | Action                                         |
| ------------------------ | ---------------------------------------------- |
| Cmd+N                    | New tab with a chat on the first installed agent |
| Cmd+T                    | New tab with a terminal                        |
| Cmd+Shift+O              | Open a project                                 |
| Cmd+J, Cmd+Shift+J       | Go to the most urgent chat, show the sessions list |
| Cmd+D, Cmd+Shift+D       | Split right, split down (a new terminal)       |
| Cmd+K or Cmd+Shift+P     | Command palette: add a pane of any kind        |
| Cmd+Shift+Enter          | Magnify the pane, or restore it                |
| Cmd+] and Cmd+[          | Next and previous pane                         |
| Cmd+Shift+] and Cmd+Shift+[ | Next and previous tab of the place, as the top bar lists them |
| Cmd+1, Cmd+2 to Cmd+9    | Go to Home, go to a project                    |
| Cmd+,                    | Themes and settings                            |
| Cmd+W, Cmd+Shift+W       | Close the pane, close the tab                  |
| Escape                   | Close the palette, switcher, find or completion |
| Shift+Enter in a terminal | A new line without sending, for agent prompts |
| Cmd+C, Cmd+V in a terminal | Copy the selection, paste                    |
| Cmd+O                    | Open a note, or a document of the tab's project, by name |
| Cmd+Y                    | Search chats: find a kept chat by what was said |
| Cmd+Shift+M              | The rail's switch: Chat or Code                |
| Cmd+F                    | Chat: find in the chat, Up and Down to move    |
| Cmd+F, Cmd+Shift+F       | Editor: find in the note, search the vault     |
| Cmd+E                    | Editor: from reading to editing and back       |
| Cmd+Z, Cmd+Shift+Z       | Editor: undo, redo                             |
| Cmd+S                    | Editor: save now (it also saves on a pause)    |
| Cmd+Enter                | Editor: follow the wikilink at the cursor      |
| Cmd+L, Cmd+R             | Web: go to the address bar, reload             |
| Up, Down, Page Up, Page Down, Home, End | Files: move the selection        |
| Right, Left              | Files: open a folder or step into it; close it or go to its parent |
| Enter                    | Files: open the file, or open and close the folder |
| Cmd+R                    | Files: read the folder again                   |
| Cmd+Shift+.              | Files: show or hide hidden files               |

Drag a pane's status line onto another pane to move it. Drag a divider to
resize. The same shortcuts work while a local page has the keyboard: a file
from disk or a page served on this Mac. A page never closes or opens a pane
or a tab, since its script could send a key nobody pressed. A page from the
web sends no shortcut at all: give another pane the keyboard first.

## The files pane

A folder as a tree. Add one from the palette (**Add a files pane**), with
`kd view <folder>`, or with `type = "files"` in a layout.

| Dark | Light |
| ---- | ----- |
| ![A files pane with two folders open and git letters, dark](images/files-dark.png) | ![The same pane, light](images/files-light.png) |

- A folder is read when you open it, and not before. The folder, the open
  folders and the hidden files choice come back with the saved workspace.
- Each file has a short marker for its kind: `md`, `web`, `src`, `cfg`,
  `img` or `txt`. Files whose names start with a dot are hidden until you
  turn **Hidden files** on.
- Inside a git repository each changed path shows git's letter: `M`
  modified, `A` added, `D` deleted, `R` renamed, `?` untracked, `U` in
  conflict. A folder with a change somewhere inside shows a dot. The app
  runs one `git status` per refresh, off the window's thread, and never
  takes git's index lock.
- A file opens by its type. An `.html` or `.htm` file opens in a web pane.
  Anything else opens in an editor: a Markdown note with the editor's
  Markdown tools, another file as text highlighted by its extension. A pane
  of the right kind in the same tab is used again; when there is none, one
  opens to the right of the files.
- The pane reads its folder again when it gets the keyboard, on Cmd+R, and
  with its **Refresh** button. It does not watch the disk: see [spike-results.md](spike-results.md).

## Project documents

**Documents** under a project's name in the rail lists its plans, decisions,
handoffs and evidence, and shows each as it reads. Cmd+O finds one by name.
An edit is never saved over a file that changed on disk: the pane asks.
`docs/documents.md` has the rules.

## The work pane

A project's issues from Krang Work, the issue tracker. Add one from the
palette (**Add a work pane**) or with `type = "work"` in a layout.

- The pane runs `krang issue ls --json` off the window's thread and reads
  the answer. It never opens the tracker's files and never writes to it.
  `KRANG_WORK_BIN` names another program, such as `scripts/fake-krang`,
  which prints made-up issues.
- Issues sit under four headings: **In progress** (who has it), **In
  review**, **Ready to start** and **Waiting**. A project folder `tide-times`
  shows the tracker's `tide-times` and `tide-times-launch`. **Every project**
  shows all of them.
- Click an issue for its description, what it is done by, the evidence a
  worker submitted, its pull requests and its handoff.
- An issue that is approved, unclaimed and not waiting on an open issue
  has a **Start with ...** button per installed agent. It opens a chat
  beside the pane with the issue typed in and not sent. The chat is read
  only until you change that, and you press Send.
- A sensitive issue is offered only to an agent whose model runs on this
  Mac, and its chat cannot switch to a hosted agent. An issue with no
  sensitivity set counts as sensitive. Local always counts. Qwen Code
  counts while `OLLAMA_HOST` is on this Mac and `~/.qwen/settings.json` has
  no `modelProviders` entry that sends its model elsewhere. OpenCode counts
  only while its global `opencode.json` enables just providers whose
  `baseURL` is `localhost`, `127.0.0.1` or `::1`. A config the app cannot
  read counts as hosted. A project's own `opencode.json` is not checked.
- The app cannot approve an issue or accept its result. The pane shows the
  command for each: `krang issue approve` and `krang issue review`.
- The list is read again when a chat reply ends and on **Refresh**.
- **Worktrees** lists the project's worktrees: see
  [Worktrees](#worktrees).

## The graph

**Graph** in the strip of icons lists Krang's questions, claims, evidence and
decisions, and how they link your projects. Chat and Code are two views of
one store, so a link may cross between them. `docs/graph.md` has the rules.

## The planner

**Plan** in a work pane lays the issues you mean to start out in a window
of time, such as tonight from 23:00 to 07:00. It plans and starts nothing:
the only way a task begins is still **Start with ...**, pressed by you.
`docs/planner.md` has the whole of it.

- **Queue for ...** on a ready issue adds it to the queue with that agent.
  The queue is a short list of issue ids beside the tracker, in
  `plan-queue.json` in the state folder. Krang Work stays the tracker.
- Only an approved, open, unblocked issue that no worker holds may be
  queued. A sensitive issue takes only an agent whose model runs on this
  Mac. An item that later stops being runnable stays listed with the
  reason.
- Each item shows a size. The estimate on the issue is scaled by how that
  agent's finished issues went against their own estimates: the median
  ratio, the middle half and the count. Under five finished issues it
  says "not enough history" and plans at the estimate as written. With no
  estimate, the only figure is what finished issues sharing a label took.
- Each item then says where it falls: fits, would run past the end, starts
  after a reset time a CLI printed, or cannot be placed and why. An agent
  whose CLI prints no allowance, such as Codex, is not placed unless you
  set your own cap on its hours.
- The app does not turn tokens or hours into a share of a provider's
  limit. It is a plan from estimates and says so.
- **Started by you** checks in on the items you started: commits on the
  item's branch since, the tracker's status, and what its chat is doing.
- `[planner]` in `settings.toml` sets `start`, `end`, `at_once` and
  `[planner.cap_hours]` per agent. All are optional.
- Running a queue unattended is not built. The note at the end of
  `docs/planner.md` lists the decisions it waits on.

`KRANG_SELFTEST_SHOW=plan` shows the plan of the first work pane, and
`plan-end` scrolls it to its end.

## The preview pane

A running iOS simulator or Android emulator, live, beside the code. **Add a
preview pane** in the palette opens it, and `type = "preview"` in a layout.
An emulator takes presses, drags and typing. A simulator is to look at.
`docs/preview.md` says what works on iOS, Android and the web, and why.

## The plugins page

What each agent's CLI has installed, what it adds, what it costs in tokens
each turn by that CLI's own figure, and buttons that ask before they switch
one off. It is the last page icon in the strip at the far left.
`docs/plugins.md` has every rule.

## The reviews pane

Work that waits for review, in one list: local branches with no pull
request yet, then each project's open pull requests. It is the **Reviews**
tab at the top of the rail, **Add a reviews pane** in the palette, and
`type = "reviews"` in a layout. `docs/reviews.md` has every rule.

| Dark | Light |
| ---- | ----- |
| ![A local branch open in the reviews pane with its checks and findings, dark](../tests/visual/reviews-review-dark.png) | ![A pull request open with its failing checks and threads, light](../tests/visual/reviews-pull-light.png) |

- It reads only the projects registered in the app, and only when the
  folder's `origin` is on github.com under `pete-watters` or `cteic`. Any
  other project shows as "not shown: outside your two namespaces" and no
  request is made. It never searches GitHub by author.
- **Local** is plain git with no network: each branch ahead of its base,
  its commits, changed files and a diff, and four checks to pass before a
  pull request: size, commit subjects, commit author, no attribution lines.
- **Review locally** runs `coderabbit review` on a branch when you click
  it. It sends the diff to CodeRabbit's service, says so the first time in
  a project, and shows the reviews left as the tool prints them.
- **GitHub** is read through `gh`: checks, open threads split into
  CodeRabbit and people, size, stacks in landing order, and what is due a
  first review or a re-review. It reads on open and on **Refresh** only.
- **Start with** an agent opens a chat beside, read only, with the
  findings or the feedback typed in. You send it.
- **Read** opens a pull request or a branch on a review screen: files with
  viewed marks, a coloured diff, notes on lines, and a queue that goes up
  each stack from its base. `docs/reviewing.md` has the keys and the rules.
- **What it is about** on that screen lists what is known before a merge:
  files not read, checks, silenced checks, threads, conflicts and how far
  behind. What is not known says so. It gives no verdict.
- An open branch can be committed, pushed and opened as a pull request, in
  three separate steps. A review of one pull request can be posted. Each is
  shown exactly first and done on a click. No forced push, no push to the
  default branch, no reply to a thread, no merge.
- `KRANG_GH_BIN` and `KRANG_CODERABBIT_BIN` name other programs, such as
  `scripts/fake-gh` and `scripts/fake-coderabbit`, which hold made-up data.

## The dashboard

One screen for the start of the day, across every project. Add one from
the palette (**Add a dashboard pane**) or with `type = "dashboard"` in a
layout. It reads the tracker through the `krang` command.
`KRANG_WORK_BIN=scripts/fake-krang` gives it a made-up briefing and made-up
issues.

![The dashboard with what needs you first](../tests/visual/dashboard-dark.png)

| Part | What it shows | Where it comes from |
| --- | --- | --- |
| Top | A greeting, and chat turns and tokens since midnight | `ledger.jsonl` |
| Issues | One filter of the open issues at a time, for every project or one | `krang issue ls --json` |
| Sessions | Every open chat with its state, most urgent first | The window, see "Sessions and notes" |
| Briefing | The daily briefing, drawn as Markdown | `krang briefing` |
| Projects | Favourites, then recent projects, with open issues each | The saved projects |

A pane 880 points wide or more has the issues on the left and the rest in a
second column. A narrower one has two choices at the top: **Issues**, and
**Chats and briefing**.

| Filter | What it keeps |
| --- | --- |
| Needs you | Issues to review, then to approve, then blocked ones |
| In progress | Issues an agent has claimed |
| Ready | Approved issues that are free to start |
| Stale | Issues with no change for 30 days, the oldest first |
| All | Every open issue |

- Stale goes by the tracker's own `updated`, or `created` when there
  is no other. An issue with neither is never called stale. When no issue
  has a date, there is no Stale filter.
- A group shows its first eight issues and a button for the rest.
- The app never approves an issue or accepts a result. A row to review or
  approve has a button that copies the command, such as
  `krang issue review DEMO-7 --accept`, for you to run.

### Ticking issues off

- The box in front of an issue marks it done. **Not doing** marks it
  cancelled. Click rows to select several, or press **Select all** for the
  rows on show, and finish them together.
- The app runs `krang issue set <id> --status done`, or `cancelled`. The row
  stays until the tracker answers. If it refuses, the row is as it was and
  the tracker's words are at the foot of the list.
- **Undo** sets the status from before. It goes back through the last 20
  changes made in that pane.
- An issue that is in progress or in review asks for a second press. Leaving
  either status ends the agent's claim, and Undo does not bring it back.
- Only your press in the window writes. No `kd` command or tool does, and
  a test keeps the rest of the source away from it. The app does not stop an
  agent from running `krang` itself in its own shell. With `kd term` you see
  the command first.

![Old issues selected to finish together](../tests/visual/dashboard-stale-dark.png)

### Sensitive titles

- A sensitive issue shows its id and project and the words "Title hidden".
  **Show sensitive titles** shows them. It is off until you press it, and
  the app then remembers your choice. An issue with no sensitivity set
  counts as sensitive.
- The line that offers Undo gives only the id of a hidden issue. If the
  tracker's error holds a hidden title, the error is not shown.
- The briefing lists issues too, so any line of it that names a sensitive
  issue by id or by title is cut down to the id while titles are hidden.
  The rest of the briefing is your own notes and is shown as written. If
  the issue list did not load, the briefing is held back until you show
  sensitive titles. A sensitive issue closed outside this pane is no longer
  in the list, so a briefing that still names it shows its title.

### Loading

- Each part loads on its own. If `krang briefing` or the issue list fails,
  that part says so and the others still load.
- It reads again on **Refresh**, when it is opened and when a chat's turn
  ends. It has no timer of its own.
- A click on a project goes to that project. **Open work** opens the work
  pane of the issue's project in a new tab.
- `KRANG_NOW`, in seconds since 1970, sets the dashboard's clock, so the
  kept picture shows the same date every day.

## Sessions and notes

Every chat is in one of five states, and each has its own marker in the
rail: needs you (a ring), blocked (a square), ready (a bar), running (a
dot) and idle (none). Ready means a turn ended and you have not looked at
that chat since. The dashboard lists every open chat by
urgency, and its icon in the strip shows the most urgent state. The bar
along the bottom counts each state.
Cmd+J goes to the most urgent chat.

![The sessions list with a chat in every state](../tests/visual/sessions-dark.png)

One chat can leave a short note for another, with the `kd_note` tool or
`kd note`. You can leave one too, with **Note** on a row. A note runs
nothing: it waits as a card, and the other agent sees it only when you
press **Send to this agent**. A local-only chat and a chat on a hosted
agent never exchange notes.

![A note from one chat waiting as a card in another](../tests/visual/note-card-dark.png)

`docs/sessions.md` has the states, every rule for a note, and what a
hosted agent can learn through the two tools.

## Handing a chat to another agent

Krang owns the context. Models and coding harnesses are interchangeable
workers. A chat can move in two ways, and they are not the same thing.

| | Model switch | Handoff |
| --- | --- | --- |
| What changes | The model. The agent stays | The agent |
| Example | Claude Code on `sonnet`, then on `opus` | Claude Code, then Codex or Local |
| The session | The same one. The provider still holds it | A new one on the other agent |
| What the new side knows | The whole conversation | Only the brief the app types in |
| When to use it | A harder or cheaper step in the same work | A usage limit, or a second opinion |

A handoff opens a new chat with a brief typed in and not sent, so you read
and edit it before the other agent sees anything. The brief holds:

- one line that says it is a handoff, from which agent, and that the new
  agent has none of the earlier session;
- the folder, with your home folder written as `~`;
- your first request and your latest one;
- each turn in order: your message, each tool step as one line, and the
  end of each reply, where its result is;
- the files the tool steps named, each once;
- the error, if the last turn failed;
- a closing line that asks the new agent to check the folder as it is now,
  for example with `git status` and `git diff`, because files may have
  changed.

It never holds what a turn cost. It stays within a limit, 12,000
characters by default. When a chat is too long, the oldest turns between
the first and the last are left out, and the brief says how many.

A chat opened on a sensitive issue is handed only to an agent whose model
runs on this Mac. No hosted agent is offered for it, whatever is installed.

Each handoff adds one line to `handoffs.jsonl` in the state folder: the
two agents, the time, the turns carried and left out, and the length of
the brief. It holds no text from the chat.

The rules and the brief are in `src/chat/handoff.rs`.
`scripts/measure-handoff.sh` measures how many of five planted facts a
model on the local Ollama gets back from a brief. The journal has the
results.

## Checking the look

Four layers check the window. Each catches what the one before cannot.

| Layer | Run it with | What it catches | What it cannot |
| --- | --- | --- | --- |
| Unit tests | `cargo test` | Rules with no window: parsing, sorting, which agents an issue may go to | Whether anything is on screen |
| Simulator tests | `cargo test` | A pane laid out with no window: a text is there, a click on it sends the right message, the pane then shows the right thing | Colours, overlap, and panes that need the app running: chat, terminal, web |
| Self-test scenarios | `KRANG_SELFTEST=<name>` on the app | The real window from start to exit: what a restart brings back, and times | What the window looks like |
| Visual check | `scripts/visual-check.sh` | What the real window draws, in dark and light, wide and narrow | Typed text in a message box, web views, and it needs a GUI session |

The simulator tests use iced's own test crate, `iced_test`, as a
dev-dependency. They live beside the code in `src/app/work.rs` and
`src/app/usage.rs`, find a widget by its exact words and click its middle.
Two more are marked `#[ignore]` and run only when asked:

- `KRANG_STATE_DIR=$(mktemp -d) cargo test -- --ignored whole_window` builds
  the real window state, lays the whole window out and clicks a button in
  the rail. It opens the `kd` socket, so it must not run on your own state
  folder.
- `cargo test -- --ignored kept_picture` compares the work pane with the
  pictures in `tests/snapshots`, pixel for pixel. A picture is only right
  for the renderer and fonts that drew it, so this is not run in CI.

`scripts/visual-check.sh` draws each screen in dark and light with made-up
data and compares each with the picture kept in `tests/visual`. The app
draws its own window to a file, so the check needs a GUI session and no
screen recording permission.

- A scene fails when more than 0.05% of its pixels change by more than a
  small step. `KRANG_VISUAL_LIMIT` sets another share. Its new picture
  stays in `target/visual`.
- After a change you meant, run `scripts/visual-check.sh --update`, look at
  the pictures, and commit them with the change.
- `grep '^scene' scripts/visual-check.sh` lists the scenes. Their data is in
  `scripts/made-up-data.sh`, which the demo recordings use too.
- The worklog scene fetches a made-up calendar from a local file, as it
  would a private link, so it runs longer than the others.
- `KRANG_VISUAL_ONLY=worklog scripts/visual-check.sh` draws one scene.
- Typed text in a message box is not in the app's own picture, so the
  check does not cover it.
- Keep the pointer off the window while it runs: a row under the pointer
  is drawn as hovered. The text cursor blinks, and can change 22 pixels of
  a chat scene. That is under the limit.

## Opening a file from a terminal or a chat

Hold Cmd and click a file path in a terminal, such as `src/main.rs:12` in a
compiler error. A link to a file in a chat reply opens the same way with a
plain click.

| What the path is | Where it opens |
| --- | --- |
| A Markdown file | The editor pane, showing the note as it reads |
| Code or other text | The editor pane |
| A folder | A files pane beside |
| A web page | A web pane |
| A picture | The system's viewer |
| Anything else | Shown in the Finder, never run |

- A path is read against the pane's folder, then the home folder for `~/`.
- A path that names no file opens nothing and says so.
- A path that wraps onto a second terminal row is not joined.
- The editor does not jump to the line number yet.
- A link to a web or mail address opens in the system's browser or mail
  program. A `file://` link opens as a path does. A link of any other kind,
  such as `smb://` or `vnc://`, is not opened, and the window says so.
- A web pane that shows a file reads only under that file's folder. A page
  that loads a style sheet or a picture from a folder above its own does
  not get it: open the folder's top page, or serve the folder.

## The usage pane

The usage pane (Cmd+K, "Add a usage pane") shows what the agents used and
what each subscription has left. It shows a figure only when it has a
source, and names the source beside it:

- **Counted by this app**: turns, days, hours, projects, last use. Each
  reply a chat pane finishes is one line in `ledger.jsonl`, beside the
  saved workspace: the agent, the model asked for, the folder, the time.
- **Printed by a CLI**: tokens in and out, a cost, an allowance. A CLI that
  prints none gets "none", never a guess.
- **Typed by you**: plans and prices, in `settings.toml` in the state
  folder. Every key is optional:

```toml
[subscriptions.claude]
plan = "Max"
monthly = 100.0
currency = "USD"
renews_day = 12
```

What is on the pane, top to bottom:

| Part | What it shows |
| --- | --- |
| Window switch | Today, 7 days or 30 days. Each is whole local days ending today |
| Tiles | Turns, tokens in, tokens out, the cost the CLIs printed, the share that ran on this Mac, the busiest hours |
| What the numbers show | Observations with the figures they rest on |
| Tokens per day | 30 days of stacked columns, one colour per agent, and a line for the mean of each day and the six before it. The line is dashed over the first six days of a new ledger, where the mean covers fewer days. Point at a column to read its day. A legend and a table of the chosen days are under it |
| Where the tokens went | A flow diagram of the chosen window: agents on the left, the models they ran on in the middle, projects on the right. A band is as thick as its tokens. Point at a node or a band to light its routes and read its count. Click to keep it lit. "Show the flows" lists every band in a table |
| Subscriptions and allowance | A card per hosted agent: the typed plan, the period's turns, the last turn, the plan price per turn, the printed cost, and each limit the CLI printed |
| By agent, model, project | A bar and a table row each: tokens, turns, in, out, printed cost |
| Local and hosted | Two split bars, turns and tokens, with the counts in words |
| Outside Krang Desktop | What the other coding apps on this Mac used, with its own sums |

Three figures need care:

- **Plan price per turn** is your typed monthly price divided by the turns
  this app counted in the period. Turns run outside this app are not in
  it.
- **API-equivalent value** is the sum of the cost Claude Code prints for
  each turn. It is the CLI's figure for the same work through the API. It
  is not money paid on a subscription.
- **Allowance** is shown as printed. Antigravity prints the share left and
  a reset time. Claude Code prints a `utilization` number with no unit, so
  the pane shows the number and draws no meter for it. `codex exec` prints
  none, but Codex writes one in its own session records: the share of a
  window that is used, and when it resets. The card shows the newest one
  with its time. Gemini and the local agents print none.

"Refresh allowance" runs `agy usage --json` away from the window's thread
and keeps the reading in `quota-history.jsonl` with the time it was read.
It spends no model turn. Nothing else on the pane starts a program.

### Outside Krang Desktop

Every figure above this section is for turns in this app. This section is
for the other coding apps on this Mac. Each writes a record of its own
sessions, and the section sums the token counts in them by app and day, for
the same window. It is never added to the app's own figures.

| App | Where its counts are | What it covers |
| --- | --- | --- |
| Claude Code and Claude Desktop | `~/.claude/projects` | Terminal sessions, the desktop app's code sessions, and runs by another program, each on its own row. Not the desktop app's plain chats |
| Codex | `~/.codex/sessions` | The terminal, the desktop app, and runs by another program |
| Qwen Code | `~/.qwen/projects` | Every session |
| Antigravity | `transcript.jsonl` of each conversation, in `~/.gemini/antigravity` and `antigravity-cli` | The app and its command line |
| OpenCode | Not covered | Its counts are in a database that also has a place for sign-in details, so this app does not open it |

- **What is taken.** Numbers, times and ids, and an id is kept only as a
  hash. What was said, where, and in which project is never kept. The
  records stay on this Mac, and nothing is written to them.
- **Cached tokens are apart.** "Fresh in" is what was sent new. "Cache
  read" and "Cache written" are priced differently, so they have their own
  columns. The bars show fresh tokens only.
- **No cost is shown.** No record has a cost for a turn or a day. Claude
  Code keeps one running cost for some sessions, with no date on it.
- **A turn** is one message an app answered, on the day of its last reply.
  The tokens of helper agents count, and their runs are not turns.
- **Nothing is counted twice.** The turns this app ran are in the same
  records. They are left out by their session, and the page says how many.
  The app knows its sessions from the chat history, and notes each one in
  `own-sessions.jsonl`. A chat deleted for good by an older build may still
  be counted here. A session you began here and carried on in a terminal is
  left out whole.
- **Damage.** None of these shapes is a documented format. A line that is
  damaged or has changed shape is skipped, and the page says how many.

The records are read when the pane opens, when you change the window after
five minutes, and when you press "Read again". Reading is away from the
window's thread. Files last written over 30 days ago are not opened.
`outside-cache.json` in the state folder keeps the numbers of each file
under a hash of its path, so the next read opens only what changed. You can
delete it: the next read is then as slow as the first.

"Count other apps: Off" stops all of it. It is `outside_usage` in
`preferences.json`.

### Observations

The observations, and when each appears:

| Observation | Appears when |
| --- | --- |
| A subscription is idle | A typed plan, and no turn for 14 days |
| An allowance was left unused | A weekly limit printed half or more left in its last 24 hours, counted over resets in a row. Or every reading for 7 days printed it untouched |
| Two agents share a project | Two hosted agents each ran 5 turns in one project in 7 days, and one printed 0.7 or more of a weekly limit left |
| Small turns go to a costly agent | 10 or more turns under 500 tokens, a quarter of that agent's turns in 7 days, and a local model answered turns that small here in 30 days |
| A limit is hit often | 3 turns ended at a usage limit in 7 days |

No observation names a saving. The only money in one is a plan price you
typed or a cost a CLI printed, each called what it is.

To see the pane with made-up data:

```sh
scripts/fake-ledger /tmp/krang-demo
scripts/fake-records /tmp/krang-home
HOME=/tmp/krang-home KRANG_STATE_DIR=/tmp/krang-demo KRANG_USAGE_NOW=1797336000 TZ=UTC \
  KRANG_ANTIGRAVITY_BIN=scripts/fake-agent target/release/krang-desktop
```

Not wired yet: nothing writes Claude Code's limits or the limit hits while
a chat runs. `spend::history::record` and `record_hit` are there for it.

## The calendar

The Calendar icon is right before Worklog in the strip. It shows a week or a
day of your calendars, your hours and your plan, and it is where you add a
calendar. `type = "calendar"` in a layout adds one as a pane, and
`KRANG_SELFTEST_SHOW=calendar` goes to the tab.
[docs/calendar.md](calendar.md) has the detail.

## The worklog

The third icon in the strip, after Dashboard and Calendar.
It tracks your hours by project, shows the day's calendar and lets you
plan around it. `type = "worklog"` in a layout adds one as a pane.
[docs/worklog.md](worklog.md) has the detail.

| Part | What it does | Where it is kept |
| --- | --- | --- |
| Timer | Pomodoro, Deep work or Stopwatch on a project, with Pause, one at a time. Time the Mac slept or the app was closed is left out, with a button to count it | `timer.json`, then `worklog.jsonl` |
| Breaks | A cover over the app's window with a countdown, 3 skips a day, one postponement and an emergency exit | `breaks.jsonl`, `[breaks]` in `settings.toml` |
| Day plan | Target hours, a stop time and a mode, shown against the hours worked, with one nudge at the stop time | `dayplan.jsonl` |
| Import | The menu-bar timer's sessions, on a button press, each once | `worklog.jsonl`, with the session's id as `source` |
| Output | Your hours beside agent run time, turns, tokens, cost and local commits, for the day and its week. Export as Markdown | Read from `worklog.jsonl`, `ledger.jsonl` and `git log`. `exports/` |
| Entries | Add, correct or delete an entry on any day | `worklog.jsonl`, one line per change |
| Hours | Today, this week from Monday, and each project | Summed from the entries |
| Calendar | The day's events from a private `.ics` link, read only | `calendar-links.json` or `[[calendars]]` in `settings.toml`, a copy in `calendars/` |
| Plan | A click on a free time plans an hour. Done makes it an entry | `worklog.jsonl` |

- Hours come only from what you start, stop or type. Agent chat turns are
  listed apart and are never added.
- The break cover is this app's window only. It does not lock the Mac,
  take the keyboard or need a macOS permission, and quitting always works.
- A ledger line now keeps how long its turn ran, as `"seconds"`. A line
  without it shows as "no length", never as zero.
- Commits are authored as you whoever typed them, so the output table
  attributes only those made in a session worktree. Lines of code are
  shown as git counted them and are not a measure of work.
- Nothing is rewritten: a correction or a deletion is a new line, and the
  earlier one stays in the file.
- A calendar's link is a secret. The app shows the calendar's name only,
  and gives the link to `curl` on standard input.
- Nothing is written to any calendar. Planned blocks are local.
- The viewer reads daily and weekly repeats. Any other repeat shows its
  first time only, and a time in a zone other than the Mac's own is not
  converted. The tab counts both under the day.
- `KRANG_NOW`, in seconds since 1970, sets the tab's clock for tests and
  pictures. `KRANG_SELFTEST_SHOW=worklog` goes to the tab, `=break` puts
  the timer on a break, and `=output` shows the output tables.

## kd: drive the app from a terminal pane

`kd` is a command for programs that run in a terminal pane. A script or a
coding agent uses it to open a file beside itself, open a web page, or set
its own pane's title. It is the app's binary under another name, so it
always matches the app.

![A terminal pane that named itself and opened a files pane and a second terminal with kd](images/kd-dark.png)

| Command | What it does | Example |
| ------- | ------------ | ------- |
| `kd view <path> [--down]` | Opens a note as it reads, a web page in a web pane, other text in an editor, or a folder in a files pane | `kd view src/main.rs` |
| `kd web <url-or-path> [--down]` | Opens a web pane | `kd web http://localhost:3000` |
| `kd term [dir] [--down] [-- command...]` | Opens a terminal. A first command waits for your Allow once | `kd term api -- pnpm dev` |
| `kd chat [--agent claude\|codex\|gemini\|antigravity\|qwen\|opencode\|local] [dir] [--down]` | Opens a Local text chat using Ollama by default. Choose an agent explicitly for coding tools. | `kd chat --agent codex` |
| `kd title <text>`, `kd title --clear` | Sets or clears this pane's title | `kd title "api tests"` |
| `kd panes` | Prints the window's tabs and panes as JSON | `kd panes` |
| `kd sessions` | Prints the other open chats and their states as JSON | `kd sessions` |
| `kd note <chat> <text>` | Leaves a note for another chat, which waits there as a card | `kd note p3 the tests pass` |
| `kd mcp` | Serves these commands as MCP tools on standard input and output | `claude mcp add krang -- kd mcp` |

- A new pane opens to the right of the pane that called, or below it with
  `--down`. The keyboard stays where it was.
- Relative paths are taken from the directory `kd` runs in.
- `kd web` takes an argument with `://` in it as a URL. Anything else must
  be a file on disk. Write `http://localhost:3000`, not `localhost:3000`.
- `kd term -- 'pnpm test && pnpm build'` types the one argument as written.
  With several arguments, `kd` quotes each one.
- A command after `--` does not run until you press **Allow once** on the card
  above the panes. The card shows the whole command, its folder and which
  pane asked. `kd` waits. After Deny, a closed pane or 25 minutes with no
  answer it exits with `1`, and nothing runs. The app cannot tell an agent
  from you in a terminal, so it asks about your own `kd term` too. `kd term`
  with no command opens at once.

![A command waiting for an answer](../tests/visual/command-dark.png)

- Put `--` before text that starts with a dash: `kd title -- --draft`.
- Exit codes: `0` done, `1` failed with the reason on standard error, `2`
  the command line was wrong.

`kd panes` prints:

```json
{
  "tabs": [
    {
      "active": true,
      "panes": [{ "focused": true, "id": "p1", "title": "api tests", "type": "terminal" }],
      "title": "api tests"
    }
  ]
}
```

### Use kd from any agent

`kd mcp` is an MCP server. A coding agent started in a terminal pane gets
the tools `kd_view`, `kd_web`, `kd_term`, `kd_chat`, `kd_title`,
`kd_panes`, `kd_sessions` and `kd_note`, with the same arguments as the
commands above. Register it
once.

Claude Code:

```sh
claude mcp add krang -- kd mcp
```

Codex, in `~/.codex/config.toml`:

```toml
[mcp_servers.krang]
command = "kd"
args = ["mcp"]
```

Gemini CLI, in `.gemini/settings.json` for one project or
`~/.gemini/settings.json` for all:

```json
{
  "mcpServers": {
    "krang": { "command": "kd", "args": ["mcp"] }
  }
}
```

- The agent finds `kd` on the pane's `PATH`.
- Outside a pane, every tool call fails with a message that says so. The
  server keeps running.
- A chat pane's agent gets the `kd` server from the app, with no setup.
  See the next section.

### kd in a chat pane

Each time a chat pane sends a message, the app makes that pane a new
secret and starts the agent with the `kd` MCP server. The secret travels
in the agent's environment, never in its arguments.

A read-only chat's secret covers only `kd_view`, `kd_web`, `kd_panes`,
`kd_title`, `kd_sessions` and `kd_note`: the six safe tools. The app refuses `kd_term` and `kd_chat` from it, so a read-only
agent cannot type into a new terminal or start an agent that may edit.

| Agent | Read only | Edit |
| ----- | --------- | ---- |
| Claude Code | no `kd`: plan mode refuses every MCP tool | the six safe tools run unasked |
| Codex | the six safe tools | the six safe tools run unasked |
| Qwen Code | the six safe tools, once the folder is trusted | the same |
| Gemini, Antigravity, OpenCode, Local | no `kd` | no `kd` |

In edit mode the secret covers every command, but `kd_term` and `kd_chat`
still need the agent's own approval. A `kd_term` command then needs your
Allow once on the window's card as well, so Claude Code asks twice. Claude Code asks you in the pane, see
"When an agent asks permission" below. Any other headless agent cannot
ask, so they are refused, as its own shell commands are. Gemini CLI takes an MCP server
only from its settings files, so it gets no `kd` yet.

The app sets these in every terminal pane's shell:

| Variable | Value |
| -------- | ----- |
| `KRANG_SOCKET` | Path of the socket the app listens on |
| `KRANG_PANE_ID` | Id of the pane, such as `p3` |
| `KRANG_PANE_TOKEN` | A secret made for this pane when its shell started |
| `KRANG_CLI` | Full path of `kd` |

The app also puts `kd`'s folder on the pane's `PATH`. A shell profile that
sets `PATH` from scratch drops it; then use `"$KRANG_CLI"`.

How a request is checked:

- The socket is `kd-<pid>.sock` in `$XDG_RUNTIME_DIR/krang-desktop` where the
  system gives a runtime directory, or else in `run` in the app's own
  folder, or else in a folder under the temporary directory when that path
  is too long for a socket. The folder is mode 700 and must belong to the
  user; the socket is mode 600.
- The app answers only a process that runs as the same user.
- A request is one line of JSON, at most 64 KiB, read with a five second
  limit. The app answers with one line.
- A request names its pane and carries that pane's secret. The app refuses
  one that does not, with the same words whether the pane is unknown or
  the secret is wrong. One pane's secret does not speak for another, and a
  secret stops working when its pane closes.
- A chat pane's agent gets none of these variables.

The secret is in the pane's environment, so every program started in that
pane can read it. That is what lets a script use `kd`. It does not protect
against a program the person runs in the pane on purpose.

## When an agent asks permission

A Claude Code chat in edit mode edits files in its folder without asking.
For anything else that edit mode would refuse, such as most shell
commands, it now asks you. The request appears above the message box:

- the tool's name, and the whole command or path with every other field
  of the request, never shortened;
- **Allow once**, which lets that one call run as it is written;
- **Deny**, which refuses it and tells the agent you said no.

![A chat pane showing a request to run a shell command, with Deny and Allow once](evidence/2026-12-15-permission/request-waiting-dark.png)

Nothing runs while a request waits. The chat's marker in the rail turns
into a ring and the pane's status reads "Needs you", so a chat in another
tab shows that it is waiting. If several requests arrive, the pane shows
one at a time and says how many more wait.

| If you | The answer is |
| ------ | ------------- |
| click Allow once | yes, for that one call |
| click Deny | no |
| press Stop, close the pane or quit the app | no |
| do nothing for 25 minutes | no |

There is no "always allow". Each request is asked again, and no setting or
variable answers for you. A rule that should always hold belongs in Claude
Code's own settings. Only a click in that pane answers: `kd` has no command
for it, and another pane or agent cannot answer.

The transcript keeps each answer as a line, "Allowed" or "Not allowed".

Read-only chats and the other agents do not ask yet. For them a call that
would need a question is refused, and the pane shows "Not allowed".
[docs/permission-requests.md](permission-requests.md) says how it
works, what each CLI offers, and what is not known.

## Layout files

The same TOML the first, Tauri version read. One file is one tab.

```toml
title = "my project"

[[panes]]
id = "root"
split = "vertical"          # side by side; "horizontal" stacks
children = ["shell", "notes"]
sizes = [2, 1]              # optional relative sizes

[[panes]]
id = "shell"                # no type means a terminal
directory = "~/src/project"
is_focused = true
commands = ["git status -sb"]

[[panes]]
id = "notes"
type = "editor"
path = "~/src/project/README.md"
mode = "split"              # edit, split or preview
```

| Type       | Fields                                      | In this app                         |
| ---------- | ------------------------------------------- | ----------------------------------- |
| `terminal` | `directory`, `commands`                     | as in the app                       |
| `editor`   | `path`, `mode`, `vault`                     | the vault is `vault`, or the nearest folder above the note with `.obsidian`, or the note's folder |
| `web`      | `url` (URL, `localhost:3000` or a path)     | as in the app                       |
| `chat`     | `agent`, `directory`, `mode`                | as in the app                       |
| `files`    | `directory`, `hidden`                       | the files pane; `hidden = true` shows hidden files |
| `work`     | `directory`, `everything`                   | the work pane; `everything = true` shows every project |
| `worktrees` | `directory`                                | the list of the project's worktrees |
| `graph`    | `view`: `chat`, `code` or `both`            | the graph pane; with a `directory`, as in the first version, the folder opens as a vault in an editor pane |

Every pane also takes `title` and `is_focused`.

## Checks and benchmarks

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
scripts/bench.sh            # Linux: prints the table in docs/spike-results.md
```

`KRANG_SELFTEST` runs a scripted scenario with no keyboard or person and
prints `name value` lines; `src/app/selftest.rs` lists them.
`scripts/make-test-vault.py <dir>` writes the 5,000-note test vault.

## Layout of the code

```text
src/term      terminal: pty session, event queue, snapshot, widget, key encoding
src/chat      agent stream adapters, transcript, process runner
src/vault     vault index, wikilinks, tags, frontmatter, search, fuzzy match
src/web       address handling, the localfile scheme, the web view host
src/files     the folder tree, file kinds, git status
src/kd        the pane tool: protocol, socket server, client, command line
src/shell     layout files, saved layouts, tab order and the saved workspace
src/app       the window, panes, palette, shortcuts and the self-test
src/style     design tokens for dark and light, and one style per widget role
vendor        iced_winit with the quiet-launch patch
```
