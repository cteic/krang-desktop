# Billing: your login or an API key

Each agent's turns are paid one of two ways. **Your login** is the default:
the account you signed in with in the agent's own app, such as a Claude or
ChatGPT subscription. **API key** sends the turns to the provider's API,
billed per token to a key you paste. Settings, under Agents, has one row per
installed agent that has a choice, and says who is billed for one on a key.

| Agent | Your login | API key | Key variable the run gets |
|---|---|---|---|
| Claude Code | yes, the default | yes | `ANTHROPIC_API_KEY` |
| Codex | yes, the default | yes | `CODEX_API_KEY` |
| Antigravity (`agy`) | yes, the default | yes | `GEMINI_API_KEY`, with `--settings {"modelProvider":"gemini"}` |
| OpenCode on DeepSeek | no login exists | always | `DEEPSEEK_API_KEY` |
| Gemini CLI | yes | not offered: not installed here to try | none |
| Qwen Code, OpenCode, Local | your own models | not offered | none |

## Your login keeps exported keys out

A key exported in your shell for other work would bill a chat without you
knowing: Claude Code in print mode uses `ANTHROPIC_API_KEY` whenever it is
set, even when you are logged in. So on your login the app starts each agent
without these variables:

`ANTHROPIC_API_KEY`, `ANTHROPIC_AUTH_TOKEN`, `ANTHROPIC_BASE_URL`,
`CLAUDE_CODE_USE_BEDROCK`, `CLAUDE_CODE_USE_VERTEX`, `CLAUDE_CODE_USE_FOUNDRY`,
`CODEX_API_KEY`, `OPENAI_API_KEY`, `OPENAI_BASE_URL`, `GEMINI_API_KEY`,
`GOOGLE_API_KEY`, `GOOGLE_GENAI_USE_VERTEXAI`, `DEEPSEEK_API_KEY`.

Everything else stays: `PATH`, `HOME`, proxies, `SSH_AUTH_SOCK`, and
`CLAUDE_CODE_OAUTH_TOKEN`, which is a subscription token. Qwen Code and
OpenCode lose these too, and so does the allowance check on the Usage page.
When any of them is set where the app was started, Settings names it, never
its value, and says chats ignore it.

## Where a key lives

- A pasted key goes straight to the macOS Keychain, service
  `ie.cteic.krang-desktop.api-key`, one item per agent. It is in no file, no
  layout, no saved chat and no log.
- Settings shows only its last four characters. Replace and Delete act on
  the Keychain item.
- **Check key** asks the provider's free list of models, only when pressed:
  Anthropic `GET /v1/models`, OpenAI `GET /v1/models`, Google
  `GET /v1beta/models`, DeepSeek `GET /models`. The key goes to `curl` on its
  standard input, never on its command line. The answer is "works",
  "refused" or "no answer".
- For a run, the key goes into that agent's own environment and nowhere else:
  not the app's environment, so no terminal, `kd` or other agent inherits it.
  Every line the agent prints passes through a filter that hides the key, or
  any 8 characters of it in a row, before the app shows or saves it.

## Spending

- On a key, a Claude Code turn can have a cap in dollars, passed as
  `--max-budget-usd`.
- The chat marks each key turn "API key, billed per token".
- The ledger records who paid. The Usage page shows key turns on lines of
  their own and a "Billed to API keys" tile. Its "API-equivalent cost" tile
  and the subscription cards count login turns only.
- Only a cost a CLI printed is shown. Nothing is estimated.

## Claude Code says which key it used

Claude Code's first line names an `apiKeySource`. Its bundled schema
(version 2.1.348, read from the installed program) lists four values:
`ANTHROPIC_API_KEY`, `apiKeyHelper`, `/login managed key` and `none`. `none`
covers a subscription login.

- On your login, any of the three key sources stops the run before the
  prompt reaches the model, and the chat says why. An `apiKeyHelper` in
  Claude Code's own settings, or a Console login, would bill per token.
- A value not in that list is kept in the chat and the run goes on.
- On a key, any source but `ANTHROPIC_API_KEY` is noted in the chat.

## DeepSeek

DeepSeek has no CLI of its own. "OpenCode on DeepSeek" runs `opencode run`
with OpenCode's own `deepseek` provider, which reads `DEEPSEEK_API_KEY` and
calls `https://api.deepseek.com`. The app passes an inline config in
`OPENCODE_CONFIG_CONTENT` that enables only that provider and names the model,
so your OpenCode config is not written to and its local models are not used.

DeepSeek is a hosted service in China. Settings and the agent picker say so.
It counts as hosted everywhere the app decides where words may go: a
local-only chat refuses it, a sensitive issue never offers it, and a handoff
from a sensitive chat never reaches it.

## Local-only chats

A chat held to this Mac never gets a key, whatever Billing says. Its agent
starts on the login rules: every paid switch removed.

## Not checked

- No real key was used, and no model turn ran. The key routes were checked
  with made-up keys and stand-in programs.
- `CODEX_API_KEY` winning over a saved Codex login is from Codex's
  documentation. `codex exec --help` (0.175.0) does not name it.
- `agy --help` confirms `--settings` for one session. That it honours
  `modelProvider` is not checked.
- A DeepSeek turn never ran. `opencode models deepseek` (1.19.6) with a
  made-up key listed `deepseek/deepseek-flash` and `deepseek/deepseek-v4-pro`.
- The Keychain test writes to the login Keychain, so it runs only when asked:
  `cargo test -- --ignored keychain`.
  It passed with the real home folder. With `HOME` set to an empty folder it
  waited until it was stopped, so the demo and pictures never save a key.
