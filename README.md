# Krang Desktop

One desktop app for a working day: terminals, a file browser, a Markdown
editor, web pages and a chat with command-line agents, side by side in tiling
panes.

Written in Rust on [iced](https://github.com/iced-rs/iced). macOS only for
now.

The app began as a Tauri 2 and React prototype. A native version was built to
test whether to move off that stack, and its
[results](spikes/iced-shell/RESULTS.md) said yes. The native app is in
[`spikes/iced-shell`](spikes/iced-shell). The first version is still in
[`apps/desktop`](apps/desktop).

## See it

A chat streams a reply beside a terminal and a files pane. The agent is a
scripted stand-in and the folder is a demo, so the answer is not real:

![A chat pane streams a reply beside a terminal and a files pane](spikes/iced-shell/docs/images/chat-stream.gif)

A script in a terminal pane opens a files pane and a second terminal beside
itself with `kd`:

![A script opens panes beside itself with kd](spikes/iced-shell/docs/images/kd-tour.gif)

One pane of each kind:

![One pane of each kind, in the dark theme](spikes/iced-shell/docs/images/workspace-dark.png)

A chat with a tool step, code, a cost and a failed run:

![A chat pane, in the dark theme](spikes/iced-shell/docs/images/chat-dark.png)

## What it does

| Pane     | What you get                                                              |
| -------- | ------------------------------------------------------------------------- |
| Terminal | A real shell, built on `alacritty_terminal`. It runs vim, htop and tmux   |
| Files    | A folder as a tree, with git's letter beside each changed path            |
| Editor   | A Markdown editor over a notes vault: wikilinks, search and a preview     |
| Web      | A page from a URL, a dev server or an HTML file, in the system web view   |
| Chat     | A chat window over Claude Code, Codex, Gemini, Qwen Code or a local model |
| Usage    | Tokens and cost by agent, for the last day, the last week and all time    |

Panes live in tabs. Split, resize, magnify, move and close panes while you
work. The workspace comes back as you left it at the next start. A command
palette on Cmd+K adds a pane of any kind.

## Why native

Measured on a MacBook Pro (M2 Max) on 18 November 2026. Each figure is from
one run with other apps open, so treat them as indicative. The method and the
full table are in [RESULTS.md](spikes/iced-shell/RESULTS.md).

| Measure                                      | Native app   |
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
cd spikes/iced-shell
cargo run --release
```

Open a layout file:

```sh
cargo run --release -- --layout ../../apps/desktop/examples/demo.toml
```

Build an app bundle, which the Dock and the app switcher need:

```sh
scripts/bundle-macos.sh
open "target/release/Krang Shell.app"
```

## Chat agents

A chat pane talks to one of five agents. Each uses the command-line tool and
the login you already have.

| Agent       | Runs                                           |
| ----------- | ---------------------------------------------- |
| Claude Code | the `claude` command                           |
| Codex       | the `codex` command                            |
| Gemini      | the `gemini` command                           |
| Qwen Code   | the `qwen` command, on a model in your Ollama  |
| Local       | a model in your Ollama, as text only, no tools |

A chat starts read only. No mode turns off an agent's own permission checks.
Qwen Code and Local run on your machine and cost nothing, and the usage pane
counts their tokens as free.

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

[spikes/iced-shell/README.md](spikes/iced-shell/README.md) covers shortcuts,
tabs, layout files, each agent's settings, how `kd` checks a request, and
where the app keeps its state.

## The first version

The Tauri and React app in [`apps/desktop`](apps/desktop) has two panes the
native app does not have:

- **Graph.** The questions, claims and evidence of a Discourse Graphs vault,
  drawn as a graph.
- **Projects.** Every krang project: what is active, ready, blocked and closed.

In this demo an agent reads a lab notebook note and turns it into questions,
claims and evidence. The graph pane redraws as the files appear. The data is
an invented example.

![An agent builds a discourse graph from a lab note](apps/desktop/docs/images/research.gif)

Its own [README](apps/desktop/README.md) says how to run it and how to try the
demo.

## Repository layout

```text
spikes/iced-shell     the app: Rust on iced
apps/desktop          the first version: React UI in src, Rust core in src-tauri
apps/cli              a command-line tool, not built yet
packages/core         domain logic, not built yet
packages/db           storage, not built yet
packages/ui           shared components, not built yet
packages/*-config     shared TypeScript, ESLint and Prettier settings
```

## Checks

```sh
cd spikes/iced-shell
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The first version and the shared packages:

```sh
pnpm check                                  # format, lint, typecheck, tests
```

## Licence

MIT. See [LICENSE](LICENSE).
