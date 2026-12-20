# Alerts

How Krang Desktop calls you when an agent or a terminal waits for you, or
a turn finishes. The rules are in `src/shell/alerts.rs`. The window
applies them in `src/app/alerts.rs`. Terminal output is scanned in
`src/term/alert.rs`.

## What you see and hear

| When | Marks in the window | Sound | Banner | Dock |
| --- | --- | --- | --- | --- |
| A chat needs you: a permission request, a question, a failed turn | ring on the rail, tab, project tab and dashboard; "Needs you" in the title bar | Glass | yes | one bounce, and a count |
| A terminal asks: OSC 9, OSC 777 or OSC 99 | the same, plus a wide edge in the waiting colour round the pane | Glass | yes, fixed words | one bounce, and a count |
| A terminal rings a plain bell | the same as above | Glass | no, unless you turn it on | one bounce, and a count |
| A chat's turn finishes | a bar on the rail and tab | none, unless you turn on Tink | yes, after `after_seconds` | no |

Rules that hold for all of them:

- **Nothing for the pane you look at.** That is the pane with the keyboard,
  in the window in front. A terminal you type in is never marked, so a
  bell from tab completion does nothing.
- **One sound in five seconds**, from all panes together.
- **A terminal may ask twice, then once each 30 seconds.** A program that
  prints a bell in a loop is marked, and stays quiet after that.
- **Nothing moves in the window.** The edge and the marks are drawn still.
  The Dock bounce is skipped when macOS Reduce Motion is on. The badge
  still shows.
- **Not by colour alone.** The ring, the square and the bar differ in
  shape, and the title bar says "Needs you" in words.
- `KRANG_QUIET`, a self-test and the tests make no sound, post no banner
  and leave the Dock alone.

## When a terminal stops asking

It stays marked until you type in it, paste into it or click in it.
Showing its tab is not enough: a glance at a tab is not an answer, and a
tab can come to the front because Cmd+J or a click on the dashboard took
you there. Cmd+J goes to the most urgent chat or terminal, so the next
key you press after it clears the mark.

## What a terminal can and cannot do

Anything a program prints can reach these sequences, so the text is
untrusted.

| It can | It cannot |
| --- | --- |
| Mark its own pane | Put its words in a banner or on the lock screen. A terminal's banner says only "A terminal needs you in demo-api" |
| Show one cleaned line inside the app, in quotes, as "The terminal says" | Reach an agent: `kd sessions` lists chats only |
| Make one sound, within the limits above | Press, run or open anything. The app never answers the sequence |

The line is cut to 80 characters. Control characters and characters that
hide or reorder text, such as U+202E, are dropped.

## The sequences

| Sequence | Example | Counts as |
| --- | --- | --- |
| BEL | `printf '\a'` | a plain bell |
| OSC 9 | `printf '\e]9;Build done\a'` | a message |
| OSC 9 with a number | `printf '\e]9;4;1;50\a'` | nothing: ConEmu progress or a folder, not a message |
| OSC 777 | `printf '\e]777;notify;Codex;Approve the patch\e\\'` | a message, "Codex: Approve the patch" |
| OSC 99 | `printf '\e]99;i=1:d=0;Deploy\e\\'` then `printf '\e]99;i=1:p=body;needs a yes\e\\'` | a message once complete, "Deploy: needs a yes" |

A sequence may end with BEL or with `ESC \`, and may arrive split across
two reads. OSC 99 accepts `e=1` for base64, and ignores `p=close`, `p=?`
and the other kinds.

## Settings

Settings, Alerts. Each choice is kept in `preferences.json`.

| Choice | Default |
| --- | --- |
| Needs you: banner, sound, Dock | on, on, on |
| Banner for a plain bell too | off |
| Finished: banner, sound | on, off |
| Quiet during a break | on |
| Quiet during a Pomodoro or deep work block | off |

**Test** plays the sound and posts a sample banner, as an alert would.

`[notifications]` in `settings.toml` still works, and it wins for banners:
`enabled = false` turns every banner off, whatever Alerts says.
`after_seconds` still decides how long a turn must take before its end is
worth a banner. The file has no say over sounds or the Dock.

## Let an agent in a terminal call you

An agent CLI run in a terminal pane calls you only if it prints one of the
sequences above. Each agent decides that in its own settings file.
Settings, Alerts, under "Let an agent in a terminal call you", shows each line
with a Copy button. The app changes no agent's settings.

| Agent | File | Line | Source |
| --- | --- | --- | --- |
| Claude Code | `~/.claude/settings.json` | `"preferredNotifChannel": "terminal_bell"` | [terminal config](https://code.claude.com/docs/en/terminal-config) |
| Codex | `~/.codex/config.toml`, under `[tui]` | `notifications = true`, `notification_method = "osc9"`, `notification_condition = "always"` | [config reference](https://developers.openai.com/codex/config-reference) |
| Gemini CLI | `~/.gemini/settings.json`, under `"general"` | `"enableNotifications": true, "notificationMethod": "osc9"` | [configuration](https://github.com/google-gemini/gemini-cli/blob/main/docs/reference/configuration.md) |
| Qwen Code | `~/.qwen/settings.json`, under `"general"` | `"terminalBell": true`, on by default | [settings](https://qwenlm.github.io/qwen-code-docs/en/users/configuration/settings/) |
| OpenCode | none documented | | [config](https://opencode.ai/docs/config/) |
| Antigravity | none documented | | |

Notes:

- Claude Code's `auto` sends a desktop notification only in the terminals
  it knows, such as iTerm2, kitty and Ghostty. Krang Desktop's terminal is
  not one of them, so `terminal_bell` is the setting that reaches it. A
  bell marks the pane and sounds, but posts no banner unless you turn on
  "Banner for a plain bell too". A `Notification` hook that prints an OSC
  9 sequence to the terminal would carry words too; that is not tried
  here.
- Codex sends its notification only while the terminal is not focused,
  unless `notification_condition = "always"`. Whether it can tell that a
  Krang Desktop pane is focused is not checked, so the line sets `always`.
  The `notification_condition` values come from a summary of the docs page
  and from the names in the Codex 0.175 program, not from verbatim docs.
- Versions on the machine this was written on: Claude Code 2.1.348, Codex
  0.175.0, Qwen Code 0.30.1, OpenCode 1.19.6, Antigravity 1.5.32. Gemini
  CLI was not installed. No agent's `--help` lists a notification flag.

## How other terminals do it

| Terminal | BEL | OSC 9 | OSC 777 | OSC 99 |
| --- | --- | --- | --- | --- |
| Ghostty | marks the tab and bounces the Dock by default | notification | notification | not documented |
| iTerm2 | not on its escape code page | notification; `9;4` is progress | not documented | no |
| kitty | sound by default, a mark on the tab | not checked | not checked | its own notification protocol |
| WezTerm | system beep | notification | notification (`notify` only) | not documented |
| Warp | | notification | notification | |

Sources: [Ghostty config](https://ghostty.org/docs/config/reference),
[iTerm2 escape codes](https://iterm2.com/documentation-escape-codes.html),
[kitty notifications](https://sw.kovidgoyal.net/kitty/desktop-notifications/),
[WezTerm escape sequences](https://wezterm.org/escape-sequences.html),
[Warp notifications](https://docs.warp.dev/features/notifications).

Warp's Claude Code plugin,
[claude-code-warp](https://github.com/warpdotdev/claude-code-warp), is
MIT licensed. It prints `OSC 777;notify;title;body` from Claude Code's
`Stop`, `Notification` and `PermissionRequest` hooks. No code was taken
from it: Krang Desktop reads the same sequence. Warp's page on agent
notifications was not found (it answered 404).
