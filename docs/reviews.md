# The reviews pane

One place to see work that waits for review: local branches that have no
pull request yet, then each project's open pull requests. It is the
**Reviews** tab at the top of the rail, and **Add a reviews pane** in the
command palette.

**Read** on a row opens its diff on a screen of its own: see
[reviewing.md](reviewing.md). That screen can post one review, after a
page that shows exactly what it says. Nothing else here writes to GitHub:
no push, no new pull request, no reply, no resolved thread, no merge.

**PR feedback** in the head lists every note you posted and what became of
it, read from GitHub: see [pr-feedback.md](pr-feedback.md).

## Which projects

Only the projects registered in the app. For each, the app reads the
folder's `origin` remote with `git config --get remote.origin.url`.

| The remote | What the pane does |
| --- | --- |
| On github.com, owner `pete-watters` or `cteic` | Reads local branches and open pull requests |
| Any other owner, or any other host | Shows "not shown: outside your two namespaces". No request is made and the remote is not shown |
| No `origin`, or not a git repository | Shows "not shown: no origin remote" |

The two owners are one constant, `review::repo::NAMESPACES`. The app never
searches GitHub by author and never lists an organisation's repositories.
Either would bring other people's repositories into view. Two folders of
one repository, such as a checkout and a worktree, are read once.

## Local: before a pull request

Plain git, read only. No fetch and no network.

A branch is listed when it has commits its base does not have, or when
its worktree has unsaved work. The base is the branch's upstream when it
has one. Otherwise it is the default branch that `origin/HEAD` names. A
branch with neither is not listed.

Once GitHub has answered, a branch that an open pull request comes from is
left out of this section and counted in one line: it is that pull
request's row below. The match is by branch name.

| A row shows | Read with |
| --- | --- |
| Branch, worktree folder | `git worktree list --porcelain`, `git for-each-ref refs/heads` |
| Commits ahead and behind | `git rev-list --left-right --count base...branch` |
| Files, lines added and removed | `git diff --numstat -z --no-renames base...branch`. A moved file is two rows, one gone and one added, and counts its lines in both |
| Unsaved paths | `git status --porcelain` in the worktree |

Open a row to see its commits, its changed files and four checks:

| Check | Fails when |
| --- | --- |
| Size | Over 400 changed lines. Markdown counts. Pictures and lockfiles do not |
| Commit subjects | A subject is not `type(scope): words`, or ends in a full stop. Merge commits are skipped |
| Commit author | A commit's author is not the folder's `user.name` and `user.email` |
| No attribution lines | A message has a `Co-Authored-By` trailer or a "Generated with" line |

Each failed check names the commit that failed it. **Open diff** shows
`git diff base...branch -- file` in the pane as plain monospace text, up
to 400 lines. **Read** shows the whole change with colours.

### Review locally

**Review locally** runs CodeRabbit's command line tool in the branch's
worktree: `coderabbit review --agent --committed --base <base>`.

- It sends the branch's committed diff to CodeRabbit's service and uses
  one review. The first time in a project the pane says so and waits for
  **Send the diff and review**. The answer is kept per project.
- It runs only on a click. The app never starts a review by itself.
- It is never offered for a project outside the two namespaces. It is
  refused when a chat kept to local models works in that folder, in a
  folder inside it, or in one that holds it.
- The tool reviews whatever the folder has checked out. So the app first
  checks that the folder still has the branch you chose, at the commit the
  row was read at. If not, nothing is sent and the pane says to refresh.
- **Stop** ends the tool. CodeRabbit discards a stopped review.
- Findings are listed by file with severity, line and title. They are
  kept in `local-reviews.json` in the state folder with the commit they
  were run on. When the branch has moved, they are marked stale. Closing
  the pane does not stop a review: its findings are kept, and the app says
  when it is done.
- **Start with** an agent opens a chat beside, in the worktree, read
  only, with the findings typed in. You read it and press Send.

Beside the button the pane shows what `coderabbit usage --agent` printed:
reviews left, the limit, and the rolling window, with the time it was
read. It shows the tool's own figures and estimates nothing.
`KRANG_CODERABBIT_BIN` names another program, such as
`scripts/fake-coderabbit`.

## GitHub: open pull requests

Read through `gh`, which holds the sign-in. The app never sees a token.
One request per page of 40: `gh api graphql` with one query, sent with
`-f` fields. The query is `review::gh::QUERY`. It is used because
`gh pr list --json` does not say which review threads are resolved.
`KRANG_GH_BIN` names another program, such as `scripts/fake-gh`.

The pane reads when it opens and when you press **Refresh**. There is no
timer. It shows the time of the last read.

| A row shows | From |
| --- | --- |
| Number, title, draft or ready | the pull request |
| A dot: passed, failed (square), running | checks of the newest commit, with the failed names |
| Open threads, CodeRabbit and people | review threads not resolved; CodeRabbit is a login that starts with `coderabbitai` |
| Lines, marked over 400 | additions plus deletions as GitHub counts them, lockfiles included |
| behind base, conflicts | GitHub's `mergeStateStatus` and `mergeable` |
| awaits first review | ready, and no review submitted |
| re-review due | the newest commit is dated after the newest review |
| how much you have read | your viewed marks on this Mac, see [reviewing.md](reviewing.md) |

A pull request whose base is another open one's head is listed under it,
in landing order. A stack of up to 12 is written out. A longer one says
its length, this pull request's place and its two neighbours. Filters: **Needs me** (a failed check, an open thread,
or ready with no review), **Drafts**, **All**.

Open a row for its failing checks, each open thread under its file, its
stack, and three actions: **Open on GitHub**, **Copy branch name**, and
**Start with** an agent. The chat opens beside in the project folder,
read only, with the checks and threads typed in. You send it.

## Limits

- 400 pull requests per repository are read, oldest first. 150 rows per
  repository are listed. The pane says when either stops short.
- 50 threads, 50 checks and 20 reviews are read per pull request.
- "re-review due" compares commit dates, not the time of a push. GitHub
  gives no push time here. A rebase that keeps old dates is not seen.
- "behind base" is shown only when GitHub reports it.
- A review is offered only for a branch that is checked out in a
  worktree: the tool reviews the branch of the folder it runs in.
- A branch made for a sensitive issue is refused only while its local
  only chat is open. The pane does not read the tracker.
- What the tool prints when a review fails was not seen. The pane shows
  its `message` when there is one, or its last line.
- How many reviews CodeRabbit has left for pull requests on GitHub is not
  available from `gh`. The figure in the Local section comes from the
  `coderabbit` tool and is for local reviews of that repository.
