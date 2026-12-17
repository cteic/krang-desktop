# Where session worktrees go

Recommendation: nested. Keep the checkout at `<project>/main` and put each
session at `<project>/worktrees/<task>`. For a project that is still a flat
checkout, use a central folder, `~/.krang-worktrees/<project>/<task>`, until
its owner migrates it. The app never moves a checkout itself.

A worktree is a second working folder of one git repository, on its own
branch. A session started from an issue gets one. Any other chat in a project
gets one when you choose **Its own copy** before the first message.

## The three layouts

| | A: nested | B: bare repo | C: central |
| --- | --- | --- | --- |
| Checkout | `<project>/main` | `<project>/<branch>`, repo in `<project>/.bare` | `<project>` unchanged |
| Session | `<project>/worktrees/<task>` | `<project>/<task>` | `~/.krang-worktrees/<project>/<task>` |
| Source folder shows | one folder per project | one folder per project | one folder per project |
| Migration | move the checkout once | clone again | none |

## What each layout does to tools

| Concern | A: nested | B: bare repo | C: central |
| --- | --- | --- | --- |
| Editor | Open `main` or one worktree. Opening `<project>` shows every worktree and indexes each | Same as A, and the bare folder is no project at all | Open the worktree by its long path. Recent-project lists fill with hidden paths |
| Config found by walking up (`.editorconfig`, `node_modules`) | Stops at the worktree's own files when they set `root = true`. A stray file in `<project>` would apply to all. Keep `<project>` empty | Same as A | Walks up into the home folder. A config there applies |
| Cargo | Each worktree is its own workspace with its own `target`. A `Cargo.toml` in `<project>` breaks every worktree (see below) | Same as A | Same, with no shared parent to break it |
| Build cache | One `target` per worktree. `CARGO_TARGET_DIR` can point all at one folder | Same | Same |
| Relative paths in scripts | A script that reaches `../sibling-repo` now needs `../../sibling-repo` | Same as A | Unchanged for the checkout, wrong in every worktree |
| File manager | Worktrees sit beside the checkout, easy to find | Branch folders with no clear main one | Hidden, found only through the app or `git worktree list` |
| Backup and search | Each worktree is backed up and indexed as source | Same | Hidden folder under home. Spotlight is said to skip dot folders: not verified here |

## What git does, checked with git 2.54.0

Every command ran in a scratch folder on made-up repositories.

**Moving the checkout breaks its worktrees until repaired.** A flat `demo`
with worktrees `demo-wt-one` and `demo-wt-two` was moved to `demo/main`:

    $ git -C demo-wt-one status -sb
    fatal: not a git repository: (null)
    $ git -C demo/main worktree repair
    repair: .git file broken: .../demo-wt-one
    repair: .git file broken: .../demo-wt-two
    $ git -C demo-wt-one status -sb
    ## feat/one

**`git worktree move` relocates a worktree safely.** After
`git worktree move ../../demo-wt-one ../worktrees/one`, `git worktree list`
showed the new path at once.

**A worktree moved with `mv` is listed as prunable.** `git worktree prune`
would then forget it. Running `git worktree repair` inside the moved folder
fixed it. `prune` only drops git's record. The folder and the branch stay.

**Moving the whole project folder breaks both directions.** After
`mv demo demo2`, plain `repair` did nothing. Naming the worktrees worked:
`git -C demo2/main worktree repair ../worktrees/one ../worktrees/zwei`.
With `git config worktree.useRelativePaths true` set before the worktree
was added, the same move needed no repair. That setting turns on the
`relativeWorktrees` extension, which git before 2.48 cannot read.

**A locked worktree is not removed.** `git worktree lock --reason "agent
running"` then `git worktree remove` gave `fatal: cannot remove a locked
working tree`. The porcelain list shows `locked agent running`.

**`git worktree remove` protects files, not commits.** With an untracked
file it refused: `contains modified or untracked files, use --force to
delete it`. With a clean tree and one commit that was pushed nowhere and
merged nowhere, it removed the folder and exited 0. The branch stayed, so
the commit was not lost, but nothing told the person. This is why the app
looks itself, before it removes anything, for commits that are on no other
branch and no remote.

**It does not protect these, so the app checks them itself.**

| Git removes the worktree without a word | What the app does |
| --- | --- |
| It holds ignored files, such as `.env` | Names the ones that look like the person's own before the second click |
| New files, when `status.showUntrackedFiles` is `no` | Asks git with the setting turned on |
| Another worktree is inside it, in an ignored folder | Refuses |
| A program runs from a file in it, or works in it | Asks `lsof` and refuses, with the program's name |

**Layout B costs more.** `git clone --bare` set no fetch refspec, so there
were no `origin/*` branches and no `origin/HEAD` to read the integration
branch from. After the project folder moved, `git worktree repair` failed
with `gitdir unreadable`, and only
`git --git-dir=.bare worktree repair trunk x` fixed it.

**Cargo, layout A.** In `proj/worktrees/t`, `cargo metadata` gave
`worktrees/t` as the workspace root and `worktrees/t/target` as the target
folder. With a workspace `Cargo.toml` placed in `proj`, the same command
failed: `current package believes it's in a workspace when it's not`.

Not verified: any editor or IDE, Spotlight, Time Machine, `node_modules`
resolution, submodules, and git older than 2.54.

## Why nested

- B needs a new clone and a fixed fetch refspec, and its repair is harder.
- C hides work in a folder nobody opens, and breaks relative paths.
- A is one move and one repair, and the worktrees stay where a person looks.

## Migrating one flat repository to nested

Close every editor, terminal and agent in the repository first. Here the
repository is `~/src/demo` with one worktree at `~/src/demo-wt-one`.

    cd ~/src
    git -C demo worktree list            # note every worktree path
    mkdir demo.tmp && mv demo demo.tmp/main && mv demo.tmp demo
    git -C demo/main worktree repair     # the old worktrees work again
    mkdir demo/worktrees
    git -C demo/main worktree move ~/src/demo-wt-one ~/src/demo/worktrees/one
    git -C demo/main worktree list       # every path is under demo/
    git -C demo/worktrees/one status -sb # it still answers

Repeat the `move` line for each worktree. A locked one must be unlocked
first. Then fix what held the old path: editor workspaces, shell aliases,
and scripts that reach a sibling repository with `../`.

## Disk

Cargo's `target` is most of what a worktree takes. The list of worktrees shows
it apart from the rest and can clear it alone, so a worktree that must stay
need not keep several gigabytes. A file that also has a name outside the
worktree, as in a package store, gives no space back. The app counts it as
used and not as freed. Two files that share blocks on APFS are both counted,
so the space that comes back can be less than shown.
