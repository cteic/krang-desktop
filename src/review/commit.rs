//! Committing chosen files of a branch that is checked out here.
//! [`changes`] lists what is not committed, [`look`] gives a [`Preview`] of
//! one commit, and only a preview can be handed to [`send`], which looks
//! again first: when the branch or a chosen file is not as it was shown,
//! nothing is committed.
//!
//! The commit is `git commit --only` with the chosen files. So what
//! another person or agent staged stays staged and is not swept in. The
//! repository's hooks run, and nothing here can skip them. Nothing is
//! stashed, reset, checked out or thrown away.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::checks;
use super::local::{self, git};
use super::words::print;
use super::write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Changed,
    Deleted,
}

/// One path with work that is not committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: Kind,
    /// It has changes in the index, put there before this commit.
    pub staged: bool,
    /// It has changes on disk that are not in the index.
    pub unstaged: bool,
    /// Git does not track it yet.
    pub untracked: bool,
    /// Why it cannot be committed here, when it cannot.
    pub barred: Option<&'static str>,
}

impl Change {
    /// Whether it starts ticked. A new file that nobody staged may be a
    /// scratch file or hold a secret, and a file that is staged in part was
    /// split on purpose.
    pub fn ticked(&self) -> bool {
        let unasked = self.kind == Kind::New && !self.staged;
        self.barred.is_none() && !unasked && !self.in_part()
    }

    /// Staged, and then changed again.
    pub fn in_part(&self) -> bool {
        self.staged && self.unstaged
    }
}

const NESTED: &str = "a repository of its own";
const UNMERGED: &str = "in a merge conflict";

/// What `git status --porcelain=v2 -z --no-renames` printed.
fn parse(printed: &str) -> Vec<Change> {
    let mut found: BTreeMap<String, Change> = BTreeMap::new();
    for entry in printed.split('\0') {
        let change = match entry.split_at_checked(2) {
            Some(("? ", path)) => Change {
                path: path.trim_end_matches('/').to_string(),
                kind: Kind::New,
                staged: false,
                unstaged: true,
                untracked: true,
                barred: path.ends_with('/').then_some(NESTED),
            },
            Some(("1 ", rest)) => {
                let mut parts = rest.splitn(8, ' ');
                let (Some(state), Some(sub)) = (parts.next(), parts.next()) else {
                    continue;
                };
                let Some(path) = parts.nth(5) else { continue };
                let mut letters = state.chars();
                let (index, disk) = (letters.next().unwrap_or('.'), letters.next().unwrap_or('.'));
                Change {
                    path: path.to_string(),
                    kind: match (index, disk) {
                        (_, 'D') | ('D', '.') => Kind::Deleted,
                        ('A', _) | (_, 'A') => Kind::New,
                        _ => Kind::Changed,
                    },
                    staged: index != '.',
                    unstaged: disk != '.',
                    untracked: false,
                    // Work inside a submodule is committed in there.
                    barred: (sub.starts_with("S.") && index == '.').then_some(NESTED),
                }
            }
            Some(("u ", rest)) => {
                let Some(path) = rest.splitn(10, ' ').nth(9) else {
                    continue;
                };
                Change {
                    path: path.to_string(),
                    kind: Kind::Changed,
                    staged: true,
                    unstaged: true,
                    untracked: false,
                    barred: Some(UNMERGED),
                }
            }
            _ => continue,
        };
        // A file whose removal is staged and that is there again is named
        // twice: once as deleted and once as untracked.
        match found.get_mut(&change.path) {
            Some(before) => {
                before.kind = Kind::Changed;
                before.unstaged = true;
            }
            None => {
                found.insert(change.path.clone(), change);
            }
        }
    }
    found.into_values().collect()
}

/// Every path with work that is not committed, by name. It blocks.
pub fn changes(folder: &Path) -> Result<Vec<Change>, String> {
    let asked = [
        "status",
        "--porcelain=v2",
        "-z",
        "--no-renames",
        "--untracked-files=all",
    ];
    git(folder, &asked).map(|printed| parse(&printed))
}

/// What the person chose and wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The worktree the branch is checked out in.
    pub folder: PathBuf,
    pub branch: String,
    pub message: String,
    pub paths: Vec<String>,
}

/// A file as it goes into the commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub change: Change,
    /// Lines added and removed. None when git counts none, as in a picture.
    pub lines: Option<(u32, u32)>,
    /// Stands for its content on disk, to see that it did not change.
    print: u64,
}

/// One commit, exactly as it will be made. Only [`look`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    draft: Draft,
    /// The commit the branch is at, which the new one follows.
    head: String,
    author: String,
    files: Vec<Chosen>,
    /// Staged before, and not part of this commit.
    left: Vec<Change>,
    hooks: Vec<String>,
}

impl Preview {
    pub fn branch(&self) -> &str {
        &self.draft.branch
    }
    /// The message to the letter.
    pub fn message(&self) -> &str {
        &self.draft.message
    }
    pub fn head(&self) -> &str {
        &self.head
    }
    /// Who git will write down as the author.
    pub fn author(&self) -> &str {
        &self.author
    }
    pub fn files(&self) -> &[Chosen] {
        &self.files
    }
    pub fn left(&self) -> &[Change] {
        &self.left
    }
    /// The hooks that run and may refuse the commit.
    pub fn hooks(&self) -> &[String] {
        &self.hooks
    }

    /// What the checks before a pull request will say about the message.
    /// It warns and stops nothing.
    pub fn warnings(&self) -> Vec<String> {
        let subject = self.draft.message.lines().next().unwrap_or_default();
        let mut warnings = Vec::new();
        if !checks::conventional(subject) {
            warnings.push(String::from(
                "The first line is not \"type(scope): words\" with no full stop.",
            ));
        }
        if let Some(line) = checks::attribution(&self.draft.message) {
            warnings.push(format!("It has an attribution line: {line}"));
        }
        warnings
    }
}

/// Stands for what is at a path now: a file's bytes and whether it may be
/// run, where a link points, or the commit of a repository.
fn content(folder: &Path, path: &str) -> u64 {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    let at = folder.join(path);
    let Ok(found) = std::fs::symlink_metadata(&at) else {
        return print(&[b"gone"]);
    };
    if found.is_symlink() {
        let to = std::fs::read_link(&at).unwrap_or_default();
        return print(&[b"link", to.as_os_str().as_bytes()]);
    }
    if found.is_dir() {
        let head = git(&at, &["rev-parse", "HEAD"]).unwrap_or_default();
        return print(&[b"repository", head.as_bytes()]);
    }
    let runs: &[u8] = match found.permissions().mode() & 0o100 {
        0 => b"file",
        _ => b"program",
    };
    match std::fs::read(&at) {
        Ok(bytes) => print(&[runs, &bytes]),
        Err(error) => print(&[b"unread", error.to_string().as_bytes()]),
    }
}

/// A path as git must read it: a name, and never a pattern. It is written
/// on each path because git hands the option that does the same for all of
/// them on to the hooks, where it would change what their patterns mean.
fn literal(path: &str) -> String {
    format!(":(literal){path}")
}

/// Why the folder is in no state for a commit of chosen files.
fn busy(folder: &Path) -> Option<String> {
    let under_way = [
        ("MERGE_HEAD", "a merge"),
        ("CHERRY_PICK_HEAD", "a cherry-pick"),
        ("REVERT_HEAD", "a revert"),
    ];
    let on = |(name, _): &&(&str, &str)| {
        git(folder, &["rev-parse", "--verify", "--quiet", name]).is_ok()
    };
    let (_, what) = under_way.iter().find(on)?;
    Some(format!(
        "The folder is in the middle of {what}. Finish it in a terminal first."
    ))
}

/// The commit a folder is at, when it has this branch checked out.
fn tip(folder: &Path, branch: &str) -> Result<String, String> {
    let now = git(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]).unwrap_or_default();
    match now.trim() {
        now if now == branch => {}
        "" => {
            return Err(format!(
                "The folder has no branch checked out, and not {branch}."
            ));
        }
        now => {
            return Err(format!(
                "The folder has {now} checked out, and not {branch}."
            ));
        }
    }
    git(folder, &["rev-parse", "HEAD"]).map(|head| head.trim().to_string())
}

/// Lines added and removed in each chosen file, against the last commit.
fn lines(folder: &Path, chosen: &[Change]) -> BTreeMap<String, Option<(u32, u32)>> {
    let mut asked: Vec<String> = ["diff", "--numstat", "-z", "--no-renames", "HEAD", "--"]
        .map(String::from)
        .to_vec();
    let tracked = chosen.iter().filter(|change| !change.untracked);
    let tracked: Vec<String> = tracked.map(|change| literal(&change.path)).collect();
    let mut counted = BTreeMap::new();
    if !tracked.is_empty() {
        asked.extend(tracked);
        let asked: Vec<&str> = asked.iter().map(String::as_str).collect();
        let printed = git(folder, &asked).unwrap_or_default();
        let files = local::parse_numstat(&printed).into_iter();
        counted.extend(files.map(|file| (file.path, file.lines)));
    }
    for change in chosen.iter().filter(|change| change.untracked) {
        let read = std::fs::read(folder.join(&change.path)).unwrap_or_default();
        let text = String::from_utf8(read)
            .ok()
            .filter(|text| !text.contains('\0'));
        let count = text.map(|text| u32::try_from(text.lines().count()).unwrap_or(u32::MAX));
        counted.insert(change.path.clone(), count.map(|count| (count, 0)));
    }
    counted
}

/// Reads the folder and gives what would be committed. It writes nothing.
/// It blocks.
pub fn look(draft: Draft) -> Result<Preview, String> {
    let message = draft.message.trim_end();
    let message = message.trim_start_matches('\n');
    if message.trim().is_empty() {
        return Err(String::from("Write a message first."));
    }
    if draft.paths.is_empty() {
        return Err(String::from("Tick at least one file."));
    }
    let folder = draft.folder.as_path();
    let head = tip(folder, &draft.branch)?;
    if let Some(busy) = busy(folder) {
        return Err(busy);
    }
    let (mut chosen, mut left) = (Vec::new(), Vec::new());
    for change in changes(folder)? {
        match draft.paths.contains(&change.path) {
            true => chosen.push(change),
            false if change.staged => left.push(change),
            false => {}
        }
    }
    let there = |path: &&String| !chosen.iter().any(|change| change.path == **path);
    if let Some(gone) = draft.paths.iter().find(there) {
        return Err(format!(
            "{gone} has no changes any more. Read the files again."
        ));
    }
    if let Some(barred) = chosen.iter().find(|change| change.barred.is_some()) {
        let why = barred.barred.unwrap_or_default();
        return Err(format!(
            "{} cannot be committed here: it is {why}.",
            barred.path
        ));
    }
    // Git's own answer, which is what it will write down. It has a time
    // after the address.
    let author = git(folder, &["var", "GIT_AUTHOR_IDENT"])?;
    let author = author.split_inclusive('>').next().unwrap_or_default();
    let mut counted = lines(folder, &chosen);
    let files = chosen.into_iter().map(|change| Chosen {
        lines: counted.remove(&change.path).flatten(),
        print: content(folder, &change.path),
        change,
    });
    Ok(Preview {
        files: files.collect(),
        head,
        author: author.to_string(),
        left,
        hooks: write::hooks(
            folder,
            &[
                "pre-commit",
                "prepare-commit-msg",
                "commit-msg",
                "post-commit",
            ],
        ),
        draft: Draft {
            message: format!("{message}\n"),
            ..draft
        },
    })
}

/// A commit that was made, as git says it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub hash: String,
    pub subject: String,
    pub files: usize,
    /// What a hook made different from what was shown.
    pub altered: Option<&'static str>,
}

/// Why nothing was committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// The app did not ask git: something is not as it was shown.
    Refused(String),
    /// Git or a hook said no. This is what they printed.
    Said(String),
}

/// What is not as it was shown, if anything.
fn moved(shown: &Preview, now: &Preview) -> Option<String> {
    if shown.head != now.head {
        return Some(format!("{} has moved", shown.draft.branch));
    }
    if shown.author != now.author {
        return Some(String::from("The author git would write down has changed"));
    }
    let changed = |(was, is): &(&Chosen, &Chosen)| was != is;
    let pairs = shown.files.iter().zip(&now.files);
    let (was, _) = pairs.into_iter().find(changed)?;
    Some(format!("{} has changed", was.change.path))
}

/// What git is given. The message comes on standard input and goes in to
/// the letter.
fn arguments(paths: &[String]) -> Vec<String> {
    let mut arguments: Vec<String> = ["commit", "--only", "--cleanup=verbatim", "--file=-", "--"]
        .map(String::from)
        .to_vec();
    arguments.extend(paths.iter().map(|path| literal(path)));
    arguments
}

/// Makes the commit that was shown. `path` is the search path the hooks
/// run with.
pub async fn send(path: &str, preview: &Preview) -> Result<Made, Failed> {
    let draft = preview.draft.clone();
    let now = write::off_thread(move || look(draft))
        .await
        .map_err(Failed::Refused)?;
    if let Some(moved) = moved(preview, &now) {
        return Err(Failed::Refused(format!(
            "{moved} since this was shown. Look at it again."
        )));
    }
    let folder = preview.draft.folder.as_path();
    // Git commits a file by name only when it knows the name.
    let files = preview.files.iter().map(|file| &file.change);
    let names: Vec<String> = files
        .filter(|change| change.untracked)
        .map(|change| change.path.clone())
        .collect();
    let added = match names.is_empty() {
        true => Ok(()),
        false => add_names(folder, path, &names).await,
    };
    let committed = match added {
        Ok(()) => {
            let message = Some(preview.message());
            write::git(
                folder,
                path,
                &arguments(&preview.draft.paths),
                message,
                None,
            )
            .await
        }
        Err(error) => Err(error),
    };
    let said = match committed {
        Ok(printed) if printed.ok => None,
        Ok(printed) => Some(printed.said),
        Err(error) => Some(error),
    };
    if let Some(said) = said {
        forget_names(folder, path, &names).await;
        return Err(Failed::Said(match said.is_empty() {
            true => String::from("git failed and printed nothing"),
            false => said,
        }));
    }
    let shown = preview.clone();
    write::off_thread(move || made(&shown))
        .await
        .map_err(Failed::Said)
}

/// Adds the names of new files to the index, without their content.
async fn add_names(folder: &Path, path: &str, names: &[String]) -> Result<(), String> {
    let mut arguments = ["add", "--intent-to-add", "--"].map(String::from).to_vec();
    arguments.extend(names.iter().map(|name| literal(name)));
    let printed = write::git(folder, path, &arguments, None, None).await?;
    match printed.ok {
        true => Ok(()),
        false => Err(printed.said),
    }
}

/// Takes the names [`add_names`] added out of the index again, so a commit
/// that failed leaves the files untracked as they were. The files stay.
async fn forget_names(folder: &Path, path: &str, names: &[String]) {
    if names.is_empty() {
        return;
    }
    let arguments = ["update-index", "--force-remove", "-z", "--stdin"].map(String::from);
    let input: String = names.iter().map(|name| format!("{name}\0")).collect();
    let _ = write::git(folder, path, &arguments, Some(&input), None).await;
}

/// Reads the new commit back: a hook may have changed it.
fn made(shown: &Preview) -> Result<Made, String> {
    let folder = shown.draft.folder.as_path();
    let read = |arguments: &[&str]| {
        git(folder, arguments)
            .map_err(|error| format!("It was committed, and could not be read back: {error}"))
    };
    let hash = read(&["rev-parse", "HEAD"])?.trim().to_string();
    let message = read(&["log", "-1", "--format=%B", &hash])?;
    let names = read(&[
        "diff-tree",
        "--no-commit-id",
        "--name-only",
        "--no-renames",
        "-r",
        "-z",
        &hash,
    ])?;
    let mut names: Vec<&str> = names.split('\0').filter(|name| !name.is_empty()).collect();
    names.sort_unstable();
    let mut wanted: Vec<&str> = shown.draft.paths.iter().map(String::as_str).collect();
    wanted.sort_unstable();
    Ok(Made {
        subject: message.lines().next().unwrap_or_default().to_string(),
        files: names.len(),
        altered: match (names == wanted, message.trim() == shown.message().trim()) {
            (true, true) => None,
            (false, _) => Some(
                "The files in it are not the ones that were shown. A hook may have changed them.",
            ),
            (true, false) => Some("A hook changed the message."),
        },
        hash,
    })
}

#[cfg(test)]
#[path = "commit_tests.rs"]
pub(crate) mod tests;
