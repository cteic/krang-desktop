# The graph

The Graph pane shows the questions, claims, evidence and decisions kept in
Krang, and the links between them. Open it from the rail, from the palette
(**Go to the graph**) or with `type = "graph"` in a layout.

## Two sides, one store

| Side | Holds | Example |
| --- | --- | --- |
| **Code** | the `engineering` domain | a claim about a model the tide app uses |
| **Chat** | every other domain | a launch date, a research question |

- A node's domain picks its side. The tool that wrote it does not.
- A domain the app has never heard of is on Chat, the private side.
- Links may cross. A node of the other side that a listed node links to is
  shown under **Linked from Chat** or **Linked from Code**. Opening it moves
  the pane to that side, and **Back** returns.
- **Both** shows everything. The pane remembers its side. A new one opens on
  the side the rail shows.

This is not the rail's own rule. The rail sorts chats by whether they have a
folder: see `docs/chat-code.md`.

## The map

The pane opens on a map of the nodes in view. It has up to four columns:
evidence, claims and ideas, decisions, questions. A link runs from left to
right: evidence bears on a claim, a decision rests on a claim, and both can
answer a question. **List** shows the same nodes as rows, and **Map** returns.

- Each linked argument has a band of its own, the largest at the top. Nodes
  with no link to another node in view come last.
- A green line supports. A dashed red line opposes. Every other link is grey.
- A line goes round any box it does not link, so a line that touches a box
  always belongs to it.
- A dot on a line marks a link between Chat and Code, and a node of the other
  side is labelled with its side.
- The bar at a node's edge is its project's colour, and its project is named
  under its title. What it lacks, such as **no evidence**, is in amber.
- The filters narrow the map. A map holds at most 50 nodes. Past that the
  pane lists them, and asks you to pick a project or a kind. In one study of
  22 people, most attempts to follow a path failed on dense drawings of 50
  nodes or more (<https://arxiv.org/abs/2008.07944>).

Press a node to open its card, which draws it with what is at most two links
away. Those columns follow the links and not the kinds. **List links** shows
every link in words, those to rejected and replaced nodes included. **Close**
returns to the map.

## What needs work

The status line counts the nodes with a gap, and **Needs work** lists them.

| Gap | Means |
| --- | --- |
| no answer yet | a question that no claim or decision answers |
| no evidence | a claim that nothing supports |
| contested | a claim that some evidence opposes |
| no reason given | a decision that names no claim it rests on |
| review due | a decision past its review date |

Rejected and replaced nodes do not count on either end. A claim shows its
evidence as two counts, such as `2 for, 1 against`. There is no single score,
because a score would hide that a claim is contested.

## Who decides

- The pane writes nothing. It runs `krang node ls --json` off the window's
  thread, and reads it again when a chat reply ends and on **Refresh**.
- An agent can only propose a node. A proposed node is drawn muted, and its
  card shows the `confirm` and `reject` commands for you to run.
- The source and its date come before the node's text, so you can check the
  original before you read what an agent made of it.
- `kd` is told only that a pane is a graph. No title or text of a node goes
  to an agent through this app. An agent with a shell can still open Krang's
  files itself: this pane does not change that.

`KRANG_WORK_BIN` names another program to ask, such as `scripts/fake-krang`,
which prints made-up nodes.
