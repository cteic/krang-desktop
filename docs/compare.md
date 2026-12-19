# Compare

Compare sends one prompt to two, three or four agents at once and shows
their answers side by side. Eval sets do the same for a saved list of
prompts, and check each answer. The model is in `src/compare/`. The pane
is `src/app/compare.rs`.

![Three made-up answers side by side](../tests/visual/compare-dark.png)

## Ways in

| Where | What to press |
| --- | --- |
| The strip of icons at the far left | The two columns, named Compare when the pointer rests on it |
| The command palette | "Compare agents: one prompt, answers side by side" |

## One prompt

1. Tick 2 to 4 agents. An agent that is not installed is greyed out and
   says so.
2. Click the model under a ticked agent to step through its models, as in
   a chat. "Default model" leaves the agent on its own default.
3. Type the prompt and press **Run**. **Stop** ends every agent at once.

Each agent runs the way a read-only chat runs: in an empty folder,
`compare/folder` in the state folder, with no `kd` tools and no earlier
session. It runs on your login, or on the API key you chose for it in
Settings, under Billing. Authentication stays in each agent's own CLI.

Each column shows:

| Line | Example | Where it comes from |
| --- | --- | --- |
| Agent and model | Claude Code, sonnet | what you ticked |
| Time | 8.4 s | wall time from start to exit, measured here |
| Cost | $0.0213, or "cost not reported" | the agent's own output only |
| Tokens | 1840 in, 312 out, or "tokens not reported" | the agent's own output only |
| Answer | streams in as the agent writes it | the agent's messages |

No figure is ever worked out or estimated. Codex reports tokens and no
cost, so its column says "cost not reported".

Under each answer, **Best** marks the best one, and **1** to **5** scores
it. Press either again to take it back. Both are kept with the run.

## Eval sets

An eval set is a named list of cases. Each case is a prompt and its checks.

| Check | Typed as | Passes when |
| --- | --- | --- |
| contains | `contains 10:24` | the answer holds that text, letter for letter |
| pattern | `pattern \b1[0-2]:\d\d\b` | the regular expression matches somewhere in the answer |
| command | `command grep -qx 4 answer.txt` | the command exits 0 |

A case passes when every check passes. The first check that fails decides
the cell. A case with no checks is "not run".

**Eval sets**, at the top of the pane, lists the sets. Name a new one and
press **New set**. Choose a set, type a case's prompt and its checks, one
a line, and press **Add the case to this set**. You can also write a set
by hand, as `compare/evals/<id>.json` in the state folder:

```json
{
  "id": "tides",
  "name": "Tide tables",
  "local_only": false,
  "cases": [
    {
      "name": "Parse a row",
      "prompt": "Parse \"2026-03-14 04:12 4.6m\" into time and height.",
      "checks": [
        { "kind": "contains", "text": "4.6" },
        { "kind": "pattern", "pattern": "\\b04:12\\b" }
      ]
    }
  ]
}
```

**Run the set on the ticked agents** runs one case at a time, on every
ticked agent at once. The table has a row per case and a column per agent,
then each agent's total and its median time.

![An eval set's table of results](../tests/visual/compare-eval-dark.png)

### Command checks

A command check runs `sh -c` with the command, in a new empty folder that
holds the answer as `answer.txt`. It has 30 seconds, then it is stopped
and fails. The folder is removed afterwards.

A command runs on this Mac with your permissions, so it never runs until
you say yes:

- The first run of a set with a command lists every command and asks.
  **Allow and run** runs it. **Cancel** runs nothing.
- The yes is for the set exactly as it is. Any change to a case, a check,
  the name or the local-only mark asks again.
- The yes is kept as a fingerprint of the set in `compare/allowed.json`.

## Keeping a prompt on this Mac

Tick **Keep on this Mac**, or mark a set `"local_only": true`, and its
prompts go only to agents whose model runs on this Mac.

- Every hosted agent is greyed out, with the reason. Example: "Kept on
  this Mac. Claude Code is not a model on this Mac."
- The rule is the one a chat held to this Mac uses, in `src/chat/stay.rs`.
  Qwen Code, OpenCode and Local count only when their settings send them
  to an address on this Mac, and never on an Ollama cloud model.
- The check runs again just before each agent starts. An agent ticked
  before the mark was set gets nothing, and its column says "Nothing was
  sent."
- A local agent starts through the same check a held chat uses, which asks
  Ollama that the model is installed here first.

![Hosted agents greyed out for a prompt kept on this Mac](../tests/visual/compare-local-dark.png)

## What is kept

Everything stays in the state folder, under `compare/`. `KRANG_STATE_DIR`
moves it.

| File | What it holds |
| --- | --- |
| `compare/runs/<id>.json` | each prompt run and eval run: the prompt, every answer, its time, its reported figures, scores and the best pick |
| `compare/evals/<id>.json` | each eval set |
| `compare/allowed.json` | the fingerprints of sets whose commands you allowed |

**Earlier runs**, at the foot of the pane, lists the kept runs, newest
first. Click one to open it again. You can still score it.

A turn that reports its usage is also written to the token ledger, so it
counts on the Usage page.

## Limits

- Answers show as plain text, not Markdown.
- A run never resumes a session, so each prompt starts from nothing.
- Eval cases run one after another. A set of ten cases on four agents
  starts four agents ten times.
