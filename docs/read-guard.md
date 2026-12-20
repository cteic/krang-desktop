# What an agent can read

## A read-only chat

A read-only chat stays inside its folder. Before this, "Read only" stopped
changes and nothing else: Claude Code and Codex both read a made-up file
outside the folder when asked, with the arguments the app gave them.

| Agent | What holds it | Seen on 16 December 2026 |
| --- | --- | --- |
| Claude Code 2.1.348 | `--restricted` for its file tools, its own sandbox for the shell | refused by both; git history still reads |
| Codex 0.175.0 | a permission profile for the turn, see its [permissions page](https://developers.openai.com/codex/permissions). OpenAI marks profiles as beta | refused; git history still reads |
| Antigravity | its own plan mode | refused, and the turn ended there |
| Qwen Code | its own plan mode, and the model is on this Mac | refused |
| OpenCode, Gemini CLI | their own plan mode | not tried |
| Local | it has no tools | nothing to hold |

Run the check again after a CLI updates. It spends one turn on each agent:

    cargo test --test read_guard -- --ignored --nocapture

What else follows:

- A worktree's git history is outside its folder. That one git folder is
  opened too.
- A file attached to a message is opened for that turn.
- A read-only Claude chat no longer loads the person's plugins, hooks and
  skills. A trusted folder's `CLAUDE.md` is still passed on. In one test the
  turn began with fewer than half the tokens.
- Codex runs without the person's `config.toml`, but for the model and effort
  it names. A `sandbox_mode` in that file would otherwise win over the
  profile.
- A chat in the home folder reads none of it. A new chat that belongs to no
  project gets a folder of its own in the app's state folder.
- Codex can read `/tmp`, which its `:minimal` rule opens.
- A private folder inside the chat's own folder is still read. Example: a
  read-only chat in `~/Documents` with the archive under it.

## A chat that can edit

A chat that can edit may read outside its folder, as code work needs. It may
not read the private folders, unless its model runs on this Mac:

- every folder held to this Mac, see [rail-projects.md](rail-projects.md)
- the chat archive that `[import] archive` names
- the app's own kept chats, and the file with your open tabs and drafts

| Agent | What holds it | Seen on 19 December 2026 |
| --- | --- | --- |
| Claude Code 2.1.348 | macOS refuses the paths to it and to all it starts (`sandbox-exec`) | refused, and it read and wrote its project |
| Codex 0.175.0 | its own `:workspace` permission profile with the paths denied | refused, and it read and wrote its project |
| Antigravity | the same as Claude Code, after its own rules | it started and read its project; its own rules refused the file and ended the turn |
| Gemini CLI, OpenCode on a hosted model, Qwen Code on one | the same as Claude Code | not tried |
| Local, Qwen Code, OpenCode on this Mac | nothing: they may read these folders | |

Writing and moving are refused too, or a folder could be moved out and then
read. A link to a private folder does not open it. A hosted agent whose own
folder is private is not started, and the chat says why.

Run this check again with the one above. It spends one turn on each of
Claude Code, Codex and Antigravity.

What it costs:

- **No second sandbox.** A program with a macOS sandbox of its own cannot
  start behind this one. Examples: `swift build` without
  `--disable-sandbox`, and Claude Code's shell when its own sandbox is on.
- **No `ps` or `sudo`.** macOS starts neither behind a sandbox.
- **Codex loses its own settings file** when that file has a `sandbox_mode`,
  but for the model and effort. Its MCP servers are then not loaded. Take
  the line out of `~/.codex/config.toml` to keep them.

What it cannot cover:

- **A program that already runs outside it.** Examples: a terminal pane you
  let the agent type in, or Docker.
- **Copies elsewhere.** Claude Code and Codex keep their own past chats in
  `~/.claude` and `~/.codex`, and those stay readable.
- **A hosted agent you start yourself in a terminal pane.**
- **An app that starts with a mistake in `settings.toml`.** The archive and
  `local_only` folders are then not known. The five personal folders are, at
  their usual place.
- **Another system than macOS**, but for Codex.
