# Plugins

The Plugins page shows what each agent's CLI has installed: in which agent,
what it adds, which tools its skills ask for, what it costs in tokens each
turn, and how to switch it off. Open it from the quiet **Plugins** row under
Home's tabs in the rail, or with "Go to plugins" in the palette.

## Where each fact comes from

The page runs only each CLI's own list and help-documented commands, each in
the background with a time limit: 20 seconds for a list, 15 for one plugin's
details, 120 for an action. What they print is kept until **Refresh**.

| Agent | Reads with | Token figure | Actions |
| --- | --- | --- | --- |
| Claude Code | `claude plugin list --json`, then `claude plugin details -- <id>` for each | "Always-on", by Claude Code's own figure | switch off, switch on, update, remove |
| Codex | `codex plugin list --json` | not given | remove |
| Antigravity | `agy plugin list --json` | not given | switch off, switch on, remove |
| Qwen Code | `qwen extensions list` (text only) | not given | switch off, switch on, update, remove |
| OpenCode | none: it has no command that lists plugins | not given | none |

Claude Code calls its figure "added to every session". The session's context
goes with each turn, so the page calls it tokens each turn. The page never
estimates a figure. A CLI that gives none shows "not given". Claude Code says
its figures leave out the tools of MCP servers, and the page says so beside
each one.

Which tools a skill asks for is the `allowed-tools` line at the top of the
skill's `SKILL.md`. No CLI prints it, so the page reads that one file of each
skill under the folder the CLI says the plugin is installed in. It reads
nothing else of a plugin, and never a CLI's credentials.

Whether a plugin is used is not shown. No CLI here has a documented command
that says so.

## What deserves a look

The page states facts, never "safe":

- hooks, which run a program on an event without asking;
- MCP servers, which are programs that give the agent tools;
- a skill that asks for a tool with no limit: a bare `Bash`, `*`, or a
  pattern of only `*`, such as `Write(*)`.

## Rows

The same plugin in several agents is one row, with each agent's version. The
row says "versions differ" when they do. Rows are sorted by tokens each turn,
most first, and those with no figure come last. Under the agents, each line
gives the sum: "Switching these off saves about 2,410 tokens each turn, by
Claude Code's own figure".

Your own plugins are a group at the top. A plugin is yours when its
marketplace or author is one of the names under `[plugins]` in
`settings.toml`, or begins with one and a hyphen. With none set it is
`cteic`:

```toml
[plugins]
own = ["cteic"]
```

## Changing a plugin

Each button asks first and shows the exact command it will run, such as
`claude plugin disable -- demo-kit@demo-market`. Nothing runs until **Switch
off** (or the button's own word) is pressed in that question. Then the page
shows what the CLI printed, or its own words when it failed, and reads that
agent again.

A name comes from the plugin's author, so it is shown as plain text with any
hidden character written as its code, such as `[U+200B]`, and cut at 80
characters. A name is passed to a CLI as one argument, and only when it
starts with a letter or digit and holds only letters, digits and
`. _ - @ / : +`. Claude Code and Codex also get `--` before it.

Installing is not on the page. Each CLI installs from its own marketplaces
with its own prompts, and the page does not repeat that.

## Testing it without the real CLIs

`scripts/fake-plugins` answers the plugin commands of four CLIs with made-up
plugins. Point the app at its wrappers, as `scripts/visual-check.sh` does for
the `plugins` scenes. `FAKE_PLUGINS_FAIL=codex` makes the Codex list fail and
`FAKE_PLUGINS_FAIL=act` makes every action fail.
