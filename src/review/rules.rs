//! What the reviews pane says about a pull request: its checks, its open
//! threads, its size, its place in a stack, and whether it needs the
//! owner. Each rule states only what the data shows.

use super::{CheckState, Pull, Thread};

/// Changed lines over which a pull request is marked as large.
pub const LARGE: u32 = 400;

/// The checks of a pull request's newest commit, as one answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ci {
    /// No check has reported a verdict.
    None,
    Passed,
    Pending,
    /// The names of the checks that failed.
    Failed(Vec<String>),
}

pub fn ci(pull: &Pull) -> Ci {
    let named = |state: CheckState| -> Vec<String> {
        let of_state = pull.checks.iter().filter(|check| check.state == state);
        of_state.map(|check| check.name.clone()).collect()
    };
    let failed = named(CheckState::Failed);
    if !failed.is_empty() {
        Ci::Failed(failed)
    } else if !named(CheckState::Pending).is_empty() {
        Ci::Pending
    } else if named(CheckState::Passed).is_empty() {
        // None reported, or each was skipped.
        Ci::None
    } else {
        Ci::Passed
    }
}

/// The threads nobody has resolved.
pub fn open_threads(pull: &Pull) -> Vec<&Thread> {
    pull.threads
        .iter()
        .filter(|thread| !thread.resolved)
        .collect()
}

/// How many open threads CodeRabbit began, and how many a person began.
pub fn open_counts(pull: &Pull) -> (usize, usize) {
    let open = open_threads(pull);
    let rabbit = open
        .iter()
        .filter(|thread| thread.from_coderabbit())
        .count();
    (rabbit, open.len() - rabbit)
}

/// Open threads under the file each is on, in the order first seen, so
/// one push can answer a file's threads together.
pub fn by_file(pull: &Pull) -> Vec<(&str, Vec<&Thread>)> {
    let mut files: Vec<(&str, Vec<&Thread>)> = Vec::new();
    for thread in open_threads(pull) {
        match files.iter_mut().find(|(path, _)| *path == thread.path) {
            Some((_, threads)) => threads.push(thread),
            None => files.push((thread.path.as_str(), vec![thread])),
        }
    }
    files
}

pub fn changed(pull: &Pull) -> u32 {
    pull.additions.saturating_add(pull.deletions)
}

pub fn large(pull: &Pull) -> bool {
    changed(pull) > LARGE
}

/// Marked ready, and nobody has reviewed it yet.
pub fn awaits_first_review(pull: &Pull) -> bool {
    !pull.draft && pull.reviews.is_empty()
}

/// Reviewed, and its newest commit is dated after the newest review, so
/// that review did not see it. GitHub's dates sort as text.
pub fn rereview_due(pull: &Pull) -> bool {
    let newest = pull.reviews.iter().map(|review| review.at.as_str()).max();
    match (newest, pull.committed.as_deref()) {
        (Some(reviewed), Some(committed)) => !pull.draft && committed > reviewed,
        _ => false,
    }
}

/// Something here waits on the owner: a failed check, an open thread, or
/// a ready pull request that nobody has reviewed.
pub fn needs_me(pull: &Pull) -> bool {
    matches!(ci(pull), Ci::Failed(_)) || !open_threads(pull).is_empty() || awaits_first_review(pull)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    NeedsMe,
    Drafts,
    All,
}

impl Filter {
    pub const ALL: [Filter; 3] = [Filter::NeedsMe, Filter::Drafts, Filter::All];

    pub fn label(self) -> &'static str {
        match self {
            Filter::NeedsMe => "Needs me",
            Filter::Drafts => "Drafts",
            Filter::All => "All",
        }
    }

    pub fn keeps(self, pull: &Pull) -> bool {
        match self {
            Filter::NeedsMe => needs_me(pull),
            Filter::Drafts => pull.draft,
            Filter::All => true,
        }
    }
}

/// A pull request's place in the list of its repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placed<'a> {
    /// How many open pull requests must land before this one.
    pub depth: usize,
    /// The pull request it is stacked on, when that one is open.
    pub parent: Option<u32>,
    pub pull: &'a Pull,
}

/// A repository's pull requests in landing order. A pull request whose
/// base is another open one's head comes after it, and so on down the
/// stack. Stacks and single pull requests are in number order.
pub fn stacked(pulls: &[Pull]) -> Vec<Placed<'_>> {
    let parent_of = |pull: &Pull| -> Option<&Pull> {
        let on = |other: &&Pull| other.head == pull.base && other.number != pull.number;
        pulls.iter().find(on)
    };
    let mut roots: Vec<&Pull> = pulls
        .iter()
        .filter(|pull| parent_of(pull).is_none())
        .collect();
    roots.sort_by_key(|pull| pull.number);
    let mut placed: Vec<Placed> = Vec::new();
    let mut next: Vec<(usize, Option<u32>, &Pull)> = roots
        .into_iter()
        .rev()
        .map(|pull| (0, None, pull))
        .collect();
    while let Some((depth, parent, pull)) = next.pop() {
        if placed.iter().any(|row| row.pull.number == pull.number) {
            continue;
        }
        placed.push(Placed {
            depth,
            parent,
            pull,
        });
        let mut children: Vec<&Pull> = pulls
            .iter()
            .filter(|other| parent_of(other).is_some_and(|on| on.number == pull.number))
            .collect();
        children.sort_by_key(|child| std::cmp::Reverse(child.number));
        next.extend(
            children
                .into_iter()
                .map(|child| (depth + 1, Some(pull.number), child)),
        );
    }
    // Two pull requests based on each other have no root. They are still
    // listed, at the end.
    let mut left: Vec<&Pull> = pulls
        .iter()
        .filter(|pull| !placed.iter().any(|row| row.pull.number == pull.number))
        .collect();
    left.sort_by_key(|pull| pull.number);
    placed.extend(left.into_iter().map(|pull| Placed {
        depth: 0,
        parent: None,
        pull,
    }));
    placed
}

/// The stack a pull request is in, in landing order: what must land
/// before it, itself, and what waits on it. One number means no stack.
pub fn stack_of(pulls: &[Pull], number: u32) -> Vec<u32> {
    let placed = stacked(pulls);
    let parent = |number: u32| -> Option<u32> {
        let row = placed.iter().find(|row| row.pull.number == number)?;
        row.parent
    };
    let mut before = Vec::new();
    let mut at = number;
    while let Some(on) = parent(at).filter(|on| !before.contains(on)) {
        before.push(on);
        at = on;
    }
    before.reverse();
    let mut stack = before;
    stack.push(number);
    // Rows after it are in its subtree until one is no deeper than it.
    let start = placed.iter().position(|row| row.pull.number == number);
    if let Some(start) = start {
        let depth = placed[start].depth;
        let below = placed[start + 1..]
            .iter()
            .take_while(|row| row.depth > depth);
        stack.extend(below.map(|row| row.pull.number));
    }
    stack
}

/// The longest stack that is written out in full.
pub const STACK_SHOWN: usize = 12;

/// A stack in one line. A long one says where this pull request is in it
/// and names only its neighbours. None when there is no stack.
pub fn stack_line(stack: &[u32], number: u32) -> Option<String> {
    if stack.len() < 2 {
        return None;
    }
    if stack.len() <= STACK_SHOWN {
        let numbers: Vec<String> = stack.iter().map(|number| format!("#{number}")).collect();
        return Some(format!("Stack, in landing order: {}", numbers.join(", ")));
    }
    let at = stack.iter().position(|other| *other == number)?;
    let mut line = format!("Stack of {}: this is number {}", stack.len(), at + 1);
    if let Some(before) = at.checked_sub(1).and_then(|before| stack.get(before)) {
        line.push_str(&format!(", after #{before}"));
    }
    if let Some(next) = stack.get(at + 1) {
        line.push_str(&format!(", before #{next}"));
    }
    Some(line)
}

/// The first message of a chat on a pull request's feedback. The app puts
/// it in the chat's message box and the person sends it.
pub fn brief(repo: &str, pull: &Pull, stack: &[u32]) -> String {
    let mut text = format!(
        "Handle the review feedback on pull request #{} in {repo}: {}\nBranch: {} (merges into {})\n{}\n",
        pull.number, pull.title, pull.head, pull.base, pull.url
    );
    if let Some(line) = stack_line(stack, pull.number) {
        text.push_str(&format!("{line}\n"));
    }
    if let Ci::Failed(failed) = ci(pull) {
        text.push_str("\nFailing checks:\n");
        for name in failed {
            text.push_str(&format!("- {name}\n"));
        }
    }
    let files = by_file(pull);
    if !files.is_empty() {
        text.push_str("\nUnresolved review threads:\n");
    }
    for (path, threads) in files {
        text.push_str(&format!("{path}\n"));
        for thread in threads {
            let line = thread
                .line
                .map_or_else(String::new, |line| format!("line {line}, "));
            let words = thread.excerpt.join(" / ");
            text.push_str(&format!("- {line}{}: {words}\n", author(thread)));
        }
    }
    text.push_str(
        "\nRules:\n\
         1. Read each failing check's log and each thread in full before changing anything.\n\
         2. Fix each one, or decline it with a reason. List which you did for each.\n\
         3. Work on this pull request's branch in its own git worktree. Never discard work that is already there.\n\
         4. Do not push, reply on GitHub, resolve a thread or ask for a review. Show me the changes and the replies you propose first.\n",
    );
    text
}

/// Who began a thread, for a line of text.
pub fn author(thread: &Thread) -> &str {
    if thread.from_coderabbit() {
        "CodeRabbit"
    } else if thread.author.is_empty() {
        "someone"
    } else {
        thread.author.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Review, tests::pulls};
    use super::*;

    /// A pull request with nothing on it.
    fn bare(number: u32, base: &str, head: &str) -> Pull {
        Pull {
            number,
            base: base.into(),
            head: head.into(),
            draft: true,
            ..pulls()[1].clone()
        }
    }

    fn order(pulls: &[Pull]) -> Vec<(u32, usize, Option<u32>)> {
        let placed = stacked(pulls);
        placed
            .iter()
            .map(|row| (row.pull.number, row.depth, row.parent))
            .collect()
    }

    #[test]
    fn checks_sum_to_failed_before_pending_before_passed() {
        let mut pull = pulls()[0].clone();
        assert_eq!(
            ci(&pull),
            Ci::Failed(vec!["lint".into(), "deploy preview".into()])
        );
        pull.checks
            .retain(|check| check.state != CheckState::Failed);
        assert_eq!(ci(&pull), Ci::Pending);
        pull.checks
            .retain(|check| check.state == CheckState::Passed);
        assert_eq!(ci(&pull), Ci::Passed);
        pull.checks.clear();
        assert_eq!(ci(&pull), Ci::None);
    }

    #[test]
    fn open_threads_are_counted_by_who_began_them_and_listed_by_file() {
        let pull = &pulls()[0];
        assert_eq!(open_counts(pull), (1, 1));
        let files: Vec<(&str, usize)> = by_file(pull)
            .iter()
            .map(|(path, threads)| (*path, threads.len()))
            .collect();
        assert_eq!(files, [("src/import.rs", 1), ("README.md", 1)]);
        assert_eq!(author(&pull.threads[0]), "CodeRabbit");
        assert_eq!(author(&pull.threads[1]), "demo-reviewer");
        assert_eq!(author(&pull.threads[2]), "someone");
    }

    #[test]
    fn over_four_hundred_changed_lines_is_large() {
        let mut pull = bare(1, "trunk", "a");
        (pull.additions, pull.deletions) = (390, 10);
        assert_eq!((changed(&pull), large(&pull)), (400, false));
        pull.deletions = 11;
        assert!(large(&pull));
    }

    #[test]
    fn a_review_is_due_first_when_ready_and_again_after_a_newer_commit() {
        let mut pull = pulls()[0].clone();
        // Reviewed on 1 March, newest commit on 2 March.
        assert!(!awaits_first_review(&pull) && rereview_due(&pull));
        pull.reviews.push(Review {
            author: "demo-reviewer".into(),
            at: "2026-03-02T09:00:00Z".into(),
        });
        assert!(!rereview_due(&pull));
        pull.reviews.clear();
        assert!(awaits_first_review(&pull) && !rereview_due(&pull));
        pull.draft = true;
        assert!(!awaits_first_review(&pull));
    }

    #[test]
    fn each_filter_keeps_what_its_name_says() {
        let pulls = pulls();
        let quiet = bare(50, "trunk", "quiet");
        let mut ready = quiet.clone();
        ready.draft = false;
        // #41: failed checks and open threads. #42: a quiet draft.
        let kept = |filter: Filter| -> Vec<bool> {
            let all = [&pulls[0], &pulls[1], &quiet, &ready];
            all.iter().map(|pull| filter.keeps(pull)).collect()
        };
        assert_eq!(kept(Filter::NeedsMe), [true, false, false, true]);
        assert_eq!(kept(Filter::Drafts), [false, true, true, false]);
        assert_eq!(kept(Filter::All), [true; 4]);
        assert_eq!(Filter::default(), Filter::NeedsMe);
    }

    #[test]
    fn a_stack_lists_in_landing_order_whatever_order_it_was_read_in() {
        let pulls = [
            bare(14, "c", "d"),
            bare(9, "trunk", "solo"),
            bare(12, "a", "b"),
            bare(13, "b", "c"),
            bare(11, "trunk", "a"),
            bare(15, "a", "side"),
            bare(3, "release", "hotfix"),
        ];
        assert_eq!(
            order(&pulls),
            [
                (3, 0, None),
                (9, 0, None),
                (11, 0, None),
                (12, 1, Some(11)),
                (13, 2, Some(12)),
                (14, 3, Some(13)),
                (15, 1, Some(11)),
            ]
        );
        assert_eq!(stack_of(&pulls, 13), [11, 12, 13, 14]);
        assert_eq!(stack_of(&pulls, 11), [11, 12, 13, 14, 15]);
        assert_eq!(stack_of(&pulls, 15), [11, 15]);
        assert_eq!(stack_of(&pulls, 9), [9]);
    }

    #[test]
    fn a_long_stack_is_said_by_position_and_neighbours() {
        assert_eq!(stack_line(&[9], 9), None);
        assert_eq!(
            stack_line(&[11, 12], 12).as_deref(),
            Some("Stack, in landing order: #11, #12")
        );
        let long: Vec<u32> = (100..140).collect();
        assert_eq!(
            stack_line(&long, 100).as_deref(),
            Some("Stack of 40: this is number 1, before #101")
        );
        assert_eq!(
            stack_line(&long, 120).as_deref(),
            Some("Stack of 40: this is number 21, after #119, before #121")
        );
        assert_eq!(
            stack_line(&long, 139).as_deref(),
            Some("Stack of 40: this is number 40, after #138")
        );
    }

    #[test]
    fn pull_requests_based_on_each_other_are_still_listed_once() {
        let pulls = [bare(2, "a", "b"), bare(1, "b", "a"), bare(3, "trunk", "c")];
        assert_eq!(order(&pulls), [(3, 0, None), (1, 0, None), (2, 0, None)]);
        assert_eq!(stack_of(&pulls, 1), [1]);
    }

    #[test]
    fn the_brief_lists_failing_checks_threads_by_file_and_what_not_to_do() {
        let pulls = pulls();
        let brief = brief("cteic/demo-api", &pulls[0], &stack_of(&pulls, 41));
        assert!(brief.starts_with(
            "Handle the review feedback on pull request #41 in cteic/demo-api: Keep rows with a blank date\n"
        ));
        assert!(brief.contains("Branch: fix/blank-dates (merges into trunk)"));
        assert!(brief.contains("Stack, in landing order: #41, #42"));
        assert!(brief.contains("Failing checks:\n- lint\n- deploy preview\n"));
        assert!(brief.contains(
            "src/import.rs\n- line 88, CodeRabbit: Potential issue | Major / A blank date still fails the range check.\n"
        ));
        assert!(brief.contains("README.md\n- line 12, someone: \n"));
        // The resolved thread is left out.
        assert!(!brief.contains("demo-reviewer"));
        assert!(
            brief.contains("Do not push, reply on GitHub, resolve a thread or ask for a review.")
        );
        let quiet = super::brief("cteic/demo-api", &bare(9, "trunk", "solo"), &[9]);
        assert!(!quiet.contains("Failing checks") && !quiet.contains("Stack,"));
        assert!(!quiet.contains("Unresolved review threads"));
    }
}
