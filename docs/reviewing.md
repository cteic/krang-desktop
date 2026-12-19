# Reading and judging a change

The review screen shows one pull request, or one local branch, a file at a
time. Open it from the **Reviews** tab: press **Read** on a row, or the
button on top that names the next one to read.

## What it is for

One person reads many stacked changes that agents wrote. That is hard in
six ways, and each has one answer here.

| What hurts | What the screen does |
| --- | --- |
| Which one comes first | A stack is read from its base up. **Read #41, 12 left** opens the lowest one not read. `N` goes on to the next |
| What is left | The head says `2 of 7 files viewed, 120 of 310 lines`. The queue says the same on each row |
| Files nobody wrote | Lock files, snapshots, pictures and generated files are folded with the reason. They are not counted as left |
| Losing your place | It opens at the file and line you left. Viewed marks survive a restart and a rebase |
| Reading the same lines twice | A file that changed since you viewed it says so. `s` shows only what is new |
| Code that looks right and is not | **Worth a second look** lists lines that switch a check off: an ignored test, a silenced lint, a removed assertion |

## Keys

They work while the Reviews pane has the keyboard and no text box does.
The last line of the screen shows them.

| Key | Does |
| --- | --- |
| `n` `p` | Next and previous change |
| `]` `[`, right and left | Next and previous file |
| `j` `k`, down and up | One line |
| Space, Shift+Space, Page keys | One page |
| `v` | Mark the file viewed and go to the next one to read. Again: take the mark off |
| `N` `P` | Next and previous review that is not read |
| `o` or Enter | Open the fold you are on, or a folded file |
| `s` | Only what is new since you viewed each file |
| `d` | Side by side, or one column. A diff opens side by side where each side fits 50 characters, and as one column where it does not. Hiding the files with `f` makes room. Once you press `d`, your choice holds at any width, and the next review opens the same way. In a narrow pane each side wraps sooner |
| `f` | Show or hide the files. In a narrow pane it is the list or the diff |
| `i` | What the change is about, and what is known before a merge |
| `c` | A note on this line, or edit the note you are on |
| `a` | Ask an agent about this part |
| `w` | Write a review for GitHub |
| Esc | Close what is open, then back to the queue |

## What is known before a merge

**What it is about** lists facts for a pull request or a local branch. It
gives no verdict and has no merge button. Press a line to open where it
came from: a file, a line, a page on GitHub, or the queue.

| Line | From |
| --- | --- |
| Changed, Not read, Folded | The diff and your viewed marks |
| Checks | GitHub for a pull request. The four checks on this Mac for a branch |
| Silenced | Lines in the diff with words that switch a check off |
| Threads | GitHub: each open thread |
| Conflicts | GitHub. When it has not worked that out, a trial merge by git |
| Behind | GitHub, and git on this Mac |

What is not known starts with **Unknown**, and the last line names each gap:

- A check that was skipped, is neutral, is still running or never reported.
  None of these counts as passed.
- Checks, threads and files that GitHub counts and the app did not read.
  One read takes at most 50 checks and 50 threads.
- A folded file, such as a lock file. It is not searched for silenced checks.
- A conflict or a count that neither GitHub nor git could give.

The trial merge is `git merge-tree`. It fetches nothing and changes no file,
branch or index. It uses the base as this Mac last fetched it, and the line
says so. What GitHub says is from when the queue was read.

## Viewed marks

A mark keeps a fingerprint of the file's changed lines and the lines
around them, without line numbers. So a rebase that moves the same lines
keeps the mark. Any other change takes it off.

- `s` compares the changed lines with the ones you viewed. It needs no old
  commit. It also says how many lines you read are gone.
- Marks made on a local branch carry over to its pull request, when they
  were made in the same project folder.
- Each review is one JSON file under `reviews` in the state folder. A file
  that cannot be read is moved aside, not written over.

## Where the diff comes from

1. Git on this Mac, when the project's folder has both commits. No fetch.
2. Otherwise GitHub: `gh api` on the compare address of the two commits.

The page says which, and the commit. Only `pete-watters/*` and `cteic/*`
are ever asked about. Opening a fold reads the whole file the same way.

## Notes and questions

A note stays on this Mac until you post it. When lines move, it follows
its line by the line's text. When the line is gone, the note is shown at
the top of the file and says so.

**Ask an agent** opens a chat beside, read only, with the part of the diff
typed in. You finish the question and send it. The chat works in the
branch's worktree when there is one.

## Posting to GitHub

It posts one review on one pull request, and it takes two presses. The
other things that write to GitHub are in [reviews.md](reviews.md).

1. Write the words and choose Comment, Approve or Request changes. Press
   **Show what will be posted**. The app asks GitHub who you are and how
   the pull request stands. It writes nothing.
2. The next page shows the account, the repository, the number, the commit
   and every word and note. Its button posts exactly that. No key does.

It refuses when the pull request is closed, or has commits you have not
read. It asks again just before it posts, and posts nothing when an answer
changed. If `gh` gives no clear answer, it says that the review may have
been posted, and to look on GitHub before you press again.

GitHub's documentation says: "Pull request authors cannot approve their
own pull requests." So on your own, only a comment is offered. Whether
GitHub takes a request for changes from the author was not found in the
documentation, so that is not offered either.

There is no merge, no bulk action and no reply to a thread. No `kd`
command, agent or timer can post.

## PR feedback

Each note can be **Fix now** or **Follow-up**, with a category and a
severity. Once posted, it is kept with what became of it: fixed by a later
commit, resolved, answered, merged, and whether CodeRabbit found the same
thing. A follow-up also makes a Krang Work issue. The **PR feedback** tab
lists them and exports them for the reviewer study. See
[pr-feedback.md](pr-feedback.md).

## Limits

- The diff draws only the rows in view. On a 5,000 line diff
  `scripts/measure-review.sh` gave 17 ms from a scroll step to its frame
  (median of 283), 19 ms at the 99th percentile and 23 ms at most. That
  includes the wait for the display. Building the rows took under 0.5 ms.
- Colours are worked out in the background, so a large file shows plain
  text for a moment.
- Colours start afresh in each part of the diff. A part that begins inside
  a long comment or string may be coloured wrongly.
- Changed words are marked when the two lines are alike, up to 2,000
  bytes. A line is drawn up to 4,000 characters.
- Two panes on one review each keep their own place, and the last to save
  wins. Records of old reviews are not removed.
- GitHub limits how large a diff it gives. When the diff has fewer files
  than the pull request, the last line of the screen says so.
- **Worth a second look** matches words. It proves no fault, and an empty
  list proves nothing either.
