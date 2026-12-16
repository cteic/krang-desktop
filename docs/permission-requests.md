# Answering an agent's permission request from a chat pane

A Claude Code chat in edit mode now asks. When Claude Code wants to do
something edit mode would refuse, the pane shows the request above the
message box with two buttons, **Allow once** and **Deny**, and Claude Code
obeys the answer. Every other agent, and every read-only chat, is as
before: headless, so anything that would ask is refused and the pane
shows a "Not allowed" line.

No skip-all-permissions flag is used or needed for any of this.

## What each CLI supports

Checked on 15 December 2026 with `claude` 2.1.347, `codex` 0.175.0 and
`agy` 1.5.31. "Run" means a real turn in a scratch repo showed it.

| CLI | Way for a host to answer | Status |
| --- | --- | --- |
| Claude Code | `--permission-prompt-tool mcp__<server>__<tool>`: Claude calls that MCP tool and obeys its answer | Built. Run: one allow and one deny through the app |
| Antigravity | `agy acp`, the Agent Client Protocol on standard input and output. It sends `session/request_permission` with the options `allow` and `deny` | Not built. Run: one deny. Allow was offered, not chosen |
| Antigravity | An allow rule for one target in `--settings`, such as `command(<target>)`, then send the turn again | Not built. Read in the CLI's own hint on standard error. Not run |
| Codex | `codex exec` has no way. `codex app-server` has approval requests such as `item/commandExecution/requestApproval` | Not built. Read in the schema `codex app-server generate-json-schema` writes. Marked experimental. Not run |

Claude Code's flag has no entry of its own in `claude --help`. The help
text for `--permission-prompts` names it, and it worked.

## What Claude Code sends and expects (from the runs)

The tool is called with three arguments:

    {"tool_name": "Bash",
     "input": {"command": "...", "description": "..."},
     "tool_use_id": "toolu_..."}

It must return one text block holding JSON, one of:

    {"behavior": "allow", "updatedInput": { ...the input, unchanged... }}
    {"behavior": "deny", "message": "The person said no."}

After an allow the command ran, and its tool result carried
`permission_decision: {"decision": "accept", "source": "user_temporary"}`.
After a deny it did not run, the model was given the message, and the
result listed the call under `permission_denials`. The tool is asked only
for calls the mode would otherwise refuse: `touch` in edit mode never
reached it.

## What is built

The path of one request:

    Claude Code -> kd mcp (tool kd_permit) -> the pane's socket -> the window
                -> the chat pane's queue -> the person's click -> back the same way

1. `kd mcp` serves one more tool, `kd_permit`, with the three arguments
   above (`src/kd/mcp.rs`). It sends a `permit` request over the pane's
   socket with the pane's secret and blocks until the app answers.
2. An edit-mode Claude Code chat adds
   `--permission-prompt-tool mcp__kd__kd_permit` (`src/chat/claude.rs`).
   A read-only chat is unchanged: plan mode gets no `kd` server and
   nothing to approve. A read-only secret cannot send `permit` at all.
3. The pane shows the tool's name and everything in the request
   (`src/app/chat.rs`, `src/chat/permit.rs`): the command or path first,
   then every other field under its name, in a fixed-width face, wrapped,
   scrolling when tall. Nothing is cut or summarised. Control characters
   and characters that hide or reorder text are written out as escapes.
   Requests queue, the pane shows the oldest, and a count says how many
   more wait. While one waits the chat's marker in the rail is a ring in
   the "waiting" colour and the pane's status reads "Needs you".
4. Allow returns the input unchanged. `kd mcp` keeps the input it was
   given and sends that same value back. The app's answer holds no input.
5. Deny is the answer whenever the person does not click Allow:

   | What happens | Who says no | The agent is told |
   | --- | --- | --- |
   | Deny | the pane | "The person said no." |
   | Stop | the pane, before it ends the agent | "The person stopped the turn before answering." |
   | The pane closes, or the app quits | the pane: both stop the chat first, however the app is quit | the same |
   | The agent's process ends | the pane | "The turn ended before the person answered." |
   | The queue is dropped any other way | the queue, as it goes | the same |
   | Nobody answers in 25 minutes, not counting breaks | the socket's thread, which then tells the pane | "The person did not answer in time, so the answer is no." |
   | The app is gone, the socket fails, or the answer cannot be read | `kd mcp` | "The request did not reach the person: ..." |
   | The request is over 64 KiB | `kd mcp`, before sending | the same, with the size limit |
   | More than eight wait in one pane | the pane | "Too many requests are waiting ..." |

6. There is no "always allow", no setting and no environment variable
   that approves in a normal run. Every request is asked again. A
   standing rule belongs in the CLI's own settings, where the person can
   see it.
7. The transcript keeps each outcome as it is answered: "Allowed" drawn
   as a finished step, "Not allowed" as a refusal. Claude Code reports
   the same decision later in its stream, and the transcript keeps one
   line for the two.

### What can say yes

One click. The Allow once button sends the pane a message that carries
the number of the request it was drawn for. `Queue::allow_once` answers
that request only if it is still the one on show, so a click that lands
after the request changed answers nothing. Allow also counts only once the
request has been on show for half a second, so a double click cannot
answer the next request in the queue. Deny always counts. The yes travels back on the
connection that asked, and to nothing else.

- The socket protocol has no command that answers a request. A second
  `kd` client, with any pane's secret, has nothing to send. A test tries.
- `kd` has no `permit`, `allow` or `answer` command. A test checks.
- The window's `run_tool`, which serves every other `kd` command, refuses
  a `permit` request outright. Requests go to `App::permit`, which only
  hands them to the pane that asked.
- `kd mcp` treats anything but the exact answer `{"permit":"allow"}` as a
  no, including a success reply to some other command.
- A pane that could not have asked refuses at once: no turn running,
  read-only mode, or an agent that was given no prompt tool.

Why the model cannot approve itself: `kd_permit` is not in
`--allowedTools`. If the model calls it directly, that call is itself a
permission request, which the person sees. What it returns is only text
to the model and grants nothing.

A program the agent starts inherits the pane's secret, so it can send a
`permit` request of its own. The person then sees a request. Whatever
they answer goes back to that program as one line of text, and Claude
Code's permission check never sees it.

### The self-test's scripted answer

`KRANG_SELFTEST_SHOW=permit` with `KRANG_SELFTEST_PERMIT=allow` or `deny`
sends the same message the button sends. `scripted_permit` returns no
answer unless `KRANG_SELFTEST` names a scenario, and a test asserts it.
`src/app/selftest.rs` is the only file that reads the variable.

## How long Claude Code waits

Measured with a stand-in prompt tool that logs each message with its time
and then sleeps, in one real turn with `claude` 2.1.347 and its default
settings for MCP timeouts.

| Time | What happened |
| --- | --- |
| 0 s | Claude Code called the tool |
| 1800 s | Claude Code gave up. The model got an error tool result: `MCP server "probe" tool "permit" sent no response or progress for 1800s; aborting` |
| 1804 s | The model asked for the same command again, which is a second request |
| 2700 s | The stand-in answered the first call with allow. Nothing ran: the file was not written |

So the limit is 1800 seconds of silence, and an answer that comes after it
is ignored. Claude Code sent no cancel notice for the call it gave up on.
The error text names two settings that change the limit: a per-server
`timeout` in the MCP config and `CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT`. The
app sets neither.

The app's own limit is 25 minutes (`PERMIT_ANSWER_WITHIN` in
`src/kd/protocol.rs`), five minutes under Claude Code's. A test fails if
the constant gets within a minute of 1800 seconds. When it runs out the
agent gets a plain no with its reason, not an error, and the pane stops
showing the request.

Time under the break cover does not count, because nobody can answer then.
A request asked 20 minutes ago when a 5 minute break begins still has its
last 5 minutes after it. The whole wait stops at 28 minutes whatever the
cover did (`PERMIT_LONGEST`), because Claude Code stops listening at 30. So
that a long break does not use those minutes up, the cover steps aside once
a request has waited 20 minutes, and comes back when none waits.

A second real turn had the stand-in answer allow after 1500 seconds, the
app's limit. Claude Code took the answer and ran the command, so a click
in the last moments of the 25 minutes still counts.

## Not known yet

- Whether Claude Code ever sends a second request while one waits, for
  example from a subagent. `kd mcp` answers one call at a time, so a
  second one would wait its turn inside `kd mcp`. The pane's queue is
  tested with several, but no real run produced more than one at once.
- A request larger than 64 KiB, such as a write of a big file outside
  the folder, is refused unseen. The limit is the socket's line limit.
- Each waiting request holds one of the socket's 16 connections. Sixteen
  chats waiting at once would make other `kd` commands answer "busy".
- Antigravity through `agy acp` is a second adapter, not a flag: the
  protocol is JSON-RPC and replaces print mode for that agent. Its events
  (`tool_call`, `tool_call_update`, `usage_update`) differ from the
  stream the app reads today.
- Codex has no supported path until `app-server` stops being experimental.
