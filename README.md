# Krang Desktop

One desktop app for a working day: chats with coding agents, terminals,
files, documents, pull requests, a calendar and a list of what needs you,
side by side in tiling panes.

Written in Rust on [iced](https://github.com/iced-rs/iced). macOS only for
now.

It began as a Tauri 2 and React prototype. A native version was built to test
whether to move off that stack, and its [results](docs/spike-results.md) said
yes. The native version is the app now. The prototype is in the git history.

## See it

Every picture here is made-up data, and the agents are stand-ins: scripts
that stream a fixed reply. [All 19 recordings](docs/gallery.md) are in
the gallery.

The list for the day, a question to an agent, and a change to read:

![The dashboard, then a chat that streams its reply beside the project's files, then the coloured diff of a pull request](docs/images/demos/hero.gif)

Each project has a tab, and a panel with its chats. An old chat reopens with
a click:

![Moving between two projects by their tabs, dragging the panel wider, and reopening an earlier chat](docs/images/demos/projects.gif)

A pull request is read in the app. It remembers the place, shows only what is
new, and shows what would be posted before anything is:

![Reading a pull request: only the new lines, a note on a line, and the page that shows the whole comment](docs/images/demos/review.gif)

An agent asks before it runs a command, and nothing runs until you answer:

![An agent asks to run the import tests, Allow once is pressed, and the chat says that the tests pass](docs/images/demos/permission.gif)

One chat can go to another agent, with a brief you read before it is sent:

![Picking an agent, asking a question, and handing the chat to a second agent beside the first](docs/images/demos/agents.gif)

A phone beside the chat about it. Taps go to the device:

![A running Android emulator beside a chat: a tap opens a line, a button is pressed, and the screen is attached to a new chat](docs/images/demos/preview.gif)

Four themes, dark and light:

![The settings panel going through four themes, in dark and then in light](docs/images/demos/themes.gif)

## What it does

| Part      | What you get                                                              |
| --------- | ------------------------------------------------------------------------- |
| Chat      | A chat window over eight coding agents, with their permission requests    |
| Terminal  | A real shell, built on `alacritty_terminal`. It runs vim, htop and tmux   |
| Files     | A folder as a tree, with git's letter beside each changed path            |
| Documents | A project's plans and decisions, to read, search and edit as Markdown     |
| Web       | A page from a URL, a dev server or an HTML file, in the system web view   |
| Preview   | A running iOS simulator or Android emulator. Android takes taps           |
| Dashboard | Issues that need you, the day's briefing, and every chat at work          |
| Reviews   | Local branches and open pull requests, with a screen to read each         |
| Calendar  | Your calendars by private link, your hours, and a plan for the week       |
| Worklog   | A timer, the hours for each project, and breaks that cover the screen     |
| Usage     | Tokens, cost and allowance for each agent, as its own tool reports them   |

Each project has a tab along the top. Panes split, resize, magnify and move
inside it, and the window comes back as you left it. Cmd+K finds every
command.

The dashboard and the work pane read issues from Krang Work, a separate
tracker. Without it they say that its command was not found.

## Why native

These figures are from the spike that tested the move, measured on a MacBook
Pro (M2 Max) on 18 November 2026. They predate the current build: the app has
grown since, and nothing here was measured again. Each figure is from one run
with other apps open, so treat them as indicative. The method and the full
table are in [spike-results.md](docs/spike-results.md).

| Measure                                      | 18 Nov spike |
| -------------------------------------------- | ------------ |
| Warm start to first frame, median of 5       | 132 ms       |
| Idle memory, one pane of each kind           | 164 MB       |
| Idle CPU                                     | 0%           |
| Memory with four terminals flooding for 60 s | 183 MB, flat |
| Terminal key to frame, median                | 10.7 ms      |
| App bundle size                              | 23 MB        |

The terminal was the strongest reason to move. Under the same flood, the first
version's terminal grew to 12.1 GB in 20 seconds.

## Run it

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

## Chat agents

A chat pane talks to one of eight agents. Each uses the command-line tool and
the login you already have.

| Agent                | Runs                                                    |
| -------------------- | ------------------------------------------------------- |
| Claude Code          | the `claude` command                                    |
| Codex                | the `codex` command                                     |
| Gemini               | the `gemini` command                                    |
| Antigravity          | the `agy` command                                       |
| Qwen Code            | the `qwen` command, on a model in your Ollama           |
| OpenCode             | the `opencode` command                                  |
| OpenCode on DeepSeek | the `opencode` command, on DeepSeek's hosted models     |
| Local                | a model in your Ollama, as text only, no tools          |

A chat starts read only. No mode turns off an agent's own permission checks.
Qwen Code and Local run on your machine and cost nothing, and the usage pane
counts their tokens as free. OpenCode on DeepSeek sends the chat to a hosted
service in China and needs your own DeepSeek API key: see
[docs/billing.md](docs/billing.md).

## Drive the app from a pane

A shell inside a pane has a small tool, `kd`, on its path. A script or a
coding agent uses it to open a file, a web page, a terminal or a chat beside
itself, and to set its own pane's title.

```sh
kd view src/main.rs
kd web http://localhost:3000
kd term api -- pnpm dev
```

`kd mcp` serves the same commands as MCP tools, so any coding agent can use
them:

```sh
claude mcp add krang -- kd mcp
```

## The full guide

[docs/guide.md](docs/guide.md) covers shortcuts,
tabs, layout files, each agent's settings, how `kd` checks a request, and
where the app keeps its state.

## The first version

The Tauri and React prototype drew a Discourse Graphs vault. The native app's
**Graph** pane reads Krang's own nodes in its place: see
[docs/graph.md](docs/graph.md).

The prototype's code left the repo when the native app replaced it. This names the commit
that removed it, and the commit before that one has the code:

```sh
git log --oneline -1 -- apps/desktop
```

## Repository layout

```text
src                 the code, one folder per pane kind plus the shell
assets              the fonts the app carries
scripts             bundling, measuring and the stand-in agents
tests               tests, and the pictures each screen is compared with
bench               layouts the measuring scripts open
vendor              two iced crates with small changes: see vendor/README.md
crates/charts       chart maths with no drawing, usable by other apps: see docs/charts.md
docs                the guide, pictures, dated results and an example layout
.github/workflows   the checks every pull request runs
```

## Checks

```sh
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

## Licence

MIT. See [LICENSE](LICENSE).
