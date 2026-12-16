# What a read-only chat can read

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
- **Edit mode is not confined.** A chat that can edit can still read
  outside its folder.
- Codex can read `/tmp`, which its `:minimal` rule opens.
