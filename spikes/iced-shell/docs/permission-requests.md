# Answering an agent's permission request from a chat pane

Today a chat pane never asks. Each CLI runs headless, and headless means
"anything that would ask is refused". The pane now shows the refusal as a
"Not allowed" line. This note covers the next step: letting the person
answer **Allow once** or **Deny** in the pane. It is a design, not code.

No skip-all-permissions flag is used or needed for any of this.

## What each CLI supports

Checked on 15 December 2026 with `claude` 2.1.347, `codex` 0.175.0 and
`agy` 1.5.31. "Run" means a real turn in a scratch repo showed it.

| CLI | Way for a host to answer | Status |
| --- | --- | --- |
| Claude Code | `--permission-prompt-tool mcp__<server>__<tool>`: Claude calls that MCP tool and obeys its answer | Run: one allow and one deny |
| Antigravity | `agy acp`, the Agent Client Protocol on standard input and output. It sends `session/request_permission` with the options `allow` and `deny` | Run: one deny. Allow was offered, not chosen |
| Antigravity | An allow rule for one target in `--settings`, such as `command(<target>)`, then send the turn again | Read in the CLI's own hint on standard error. Not run |
| Codex | `codex exec` has no way. `codex app-server` has approval requests such as `item/commandExecution/requestApproval` | Read in the schema `codex app-server generate-json-schema` writes. Marked experimental. Not run |

Claude Code's flag has no entry of its own in `claude --help`. The help
text for `--permission-prompts` names it, and it worked.

## What Claude Code sends and expects (from the run)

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

## Smallest safe design, Claude Code first

1. `kd mcp` gains one tool, `kd_permit`, with the three arguments above.
   It forwards them to the app over the pane's socket and waits.
2. An edit-mode chat already gets the `kd` server. It adds
   `--permission-prompt-tool mcp__kd__kd_permit`. Read-only chats stay as
   they are: plan mode gets no `kd` server and nothing to approve.
3. The pane shows the tool name and the whole command or path, not a
   summary, with two buttons. Nothing else in the app can answer: not a
   `kd` command, not another pane, not an agent.
4. Allow returns the input unchanged. The app never edits a command.
5. Deny is the answer whenever the person does not click Allow: on Deny,
   on Stop, when the pane closes, when the app quits, and after a time
   limit.
6. There is no "always allow". Every request is asked again. A standing
   rule belongs in the CLI's own settings, where the person can see it.
7. The transcript keeps the outcome. `Item::Permission` already has
   `allowed` and `denied`, and the adapter already reads both.

Why the model cannot approve itself: `kd_permit` is not in
`--allowedTools`. If the model calls it directly, that call is itself a
permission request, which the person sees. What it returns is only text
to the model and grants nothing.

## Not known yet

- How long Claude Code waits for the tool before it gives up. A person
  may take minutes. Measure this before choosing the time limit in step 5.
- Whether a request can arrive while another is waiting, for example
  from a subagent. The pane should queue them, one at a time.
- Antigravity through `agy acp` is a second adapter, not a flag: the
  protocol is JSON-RPC and replaces print mode for that agent. Its events
  (`tool_call`, `tool_call_update`, `usage_update`) differ from the
  stream the app reads today.
- Codex has no supported path until `app-server` stops being experimental.
