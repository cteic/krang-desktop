# PR feedback

Every line note you post to GitHub is kept, with its kind, its label and
what became of it. Each note is a person's judgement on a real change. Kept
together, the notes are ground truth for judging automated reviewers: a
reviewer that finds what you found is right, and one that does not missed
it. Every review you post adds to that set.

The **PR feedback** button in the head of the Reviews pane opens the list.

## Kind and label on a note

When you write a note on a line (`c`), the choices sit under the words.
Each needs one press, and every part but the kind may stay empty.

| Choice | Options | What it does |
| --- | --- | --- |
| Kind | **Fix now** (the default), **Follow-up** | Both post as a comment. A follow-up also makes a Krang Work issue once GitHub says it is posted |
| Category | Bug, Security, Design, Test gap, Style, Other | A label for the study. A second press on the one that is set takes it off |
| Severity | High, Medium, Low | The same |

The note in the diff then reads, for example, `Your note · Follow-up · Bug,
high`. The page that shows what will be posted names them under each
note. Posting still takes two presses, and no key presses Post.

## A follow-up makes an issue

After GitHub says the review was posted, the app runs this once for each
follow-up note:

```
krang issue add "<first line of the note>" --description "<PR address, file, line, note>" --label pr-feedback --json
```

- The issue is made unapproved, as every new issue is. No agent can start
  on it until you approve it.
- It has no project. The app matches issues to project folders by name for
  the Work pane, but it holds no map from a repository to a project.
- It has the tracker's default sensitivity, which is `sensitive`.
- When `krang` refuses, the review stays posted. The page says `No issue was
  made for src/import/rows.rs, line 88: <what krang said>. The note is
  posted all the same.`, and the note keeps that reason.

## What is kept

One JSON line per note, in `pr-feedback.jsonl` in the state folder
(`KRANG_STATE_DIR`, or the app's data folder). A note is written only after
GitHub said the review was posted. A note that is only kept on this Mac is
a draft, and it is never written here.

A line that cannot be read is left out of the list. The next save moves the
old file aside as `pr-feedback.unreadable-1`, so nothing is written over.

## What became of a note

The app asks GitHub when the tab opens and on **Refresh**. There is no
timer. Each pull request is one GraphQL query, and each commit a note was
posted on is one compare of that commit with the head. Both only read.

| Field | How it is decided |
| --- | --- |
| fixed | A later commit removed or rewrote one of the noted lines. Empty for a note on a removed line, which has no place in a later diff |
| resolved | The note's thread is resolved. The thread is found by its file and its first comment's words. Empty when no thread matches |
| replied | Another account wrote in that thread after the note |
| merged | The pull request merged |
| outcome_read_at | When GitHub was asked |

A pull request that cannot be read keeps its notes' last outcome, with the
reason.

## Caught or missed by AI

A note is caught when a reviewer found something in the same file within
**3 lines** of it. A finding on line 85 catches a note on 88. One on 92
does not. A finding with no line catches nothing, and neither does any
finding on a note on a removed line.

| Reviewer | Where its findings come from |
| --- | --- |
| `coderabbit-github` | CodeRabbit's threads on the pull request, at the line GitHub gives, else the line it was first written on |
| `coderabbit-local` | The CodeRabbit review run from the Reviews pane on the branch, when it was run at the commit the note was posted on |

A note with no reviewer shows `AI missed it`. A chat with an agent about a
change leaves no findings to compare, so it is not counted.

## The list

Each row shows the repository, number and title, the file and line, the
note's words cut short, the kind with its issue, the label, the date it was
posted, the outcome, and who caught it. Filters: repository, kind, category
and outcome (fixed, not fixed, not read yet). A press on a row opens its
review at that line when the pull request is still open, and GitHub when it
is not.

## Export

**Export CSV and JSONL** writes `pr-feedback.csv` and `pr-feedback.jsonl`
to the folder typed beside it, `~/src/labs/reviewer-study/data/feedback/`
until you change it. The folder is made when it is missing. A note from a
repository outside `pete-watters/*` and `cteic/*` is left out, whatever the
file holds.

The JSONL has the same records as the state file. The CSV columns:

| Column | Holds |
| --- | --- |
| `id` | A number from the note's pull request, place, words and time |
| `repo` | `owner/name` |
| `pr`, `pr_title`, `pr_url` | The pull request |
| `head` | The commit the note was posted on |
| `file` | The file's path |
| `side` | `new`, or `old` for a note on a removed line |
| `line_start`, `line_end` | The noted lines. Both are the one line today |
| `note` | The note's words |
| `kind` | `fix-now` or `follow-up` |
| `category` | `bug`, `security`, `design`, `test-gap`, `style`, `other` or empty |
| `severity` | `high`, `medium`, `low` or empty |
| `posted_at` | When GitHub said it was posted, in UTC |
| `fixed`, `resolved`, `replied`, `merged` | `true`, `false`, or empty when not known |
| `outcome_read_at` | When GitHub was last asked, in UTC, or empty |
| `caught_by` | Reviewers, joined with `;` |
| `ai_caught` | `true` when any reviewer caught it |
| `issue` | The Krang Work issue of a follow-up |

## Limits

- A note covers one line. GitHub's multi-line comments are not offered.
- `resolved` and `replied` match a thread by its words. Editing a comment
  on GitHub breaks the match, and both read empty.
- The first 100 threads of a pull request and the first 20 comments of each
  are read.
- A force push that drops the commit a note was posted on makes `fixed`
  unknown, with the reason.
