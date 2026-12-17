//! Where a review's diff comes from. Git on this Mac is asked first: the
//! commits of a stack are often here already, and then nothing is sent.
//! GitHub is asked for the same two commits when they are not.

use std::path::Path;

use super::Pull;
use super::diff::{File, parse};
use super::gh;
use super::local::git;
use super::repo::Repo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub files: Vec<File>,
    /// The commit that was read.
    pub head: String,
    /// It came from GitHub, not from git on this Mac.
    pub remote: bool,
}

/// A full commit name. Nothing else is given to git or GitHub as one.
fn commit(name: &str) -> Result<&str, String> {
    let whole = name.len() >= 40 && name.bytes().all(|byte| byte.is_ascii_hexdigit());
    match whole {
        true => Ok(name),
        false => Err(String::from("GitHub named no commit to read")),
    }
}

/// The diff between where `head` left `base` and `head`. What a person's
/// own git settings would change about the output is set here.
fn diff(folder: &Path, base: &str, head: &str) -> Result<Vec<File>, String> {
    let range = format!("{base}...{head}");
    let arguments = [
        "-c",
        "core.quotepath=off",
        "-c",
        "diff.suppressBlankEmpty=false",
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--full-index",
        "--find-renames",
        "--unified=3",
        "--inter-hunk-context=0",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        &range,
        "--",
    ];
    git(folder, &arguments).map(|printed| parse(&printed))
}

/// What a local branch changed since it left its base. It blocks.
pub fn branch(folder: &Path, base: &str, name: &str) -> Result<Reading, String> {
    let name = format!("refs/heads/{name}^{{commit}}");
    let head = git(folder, &["rev-parse", "--verify", "--quiet", &name])
        .map_err(|_| String::from("the branch is gone"))?;
    let head = head.trim().to_string();
    Ok(Reading {
        files: diff(folder, base, &head)?,
        head,
        remote: false,
    })
}

/// A pull request's diff from git on this Mac, when it has both commits.
/// It blocks.
pub fn pull_here(folder: &Path, pull: &Pull) -> Option<Reading> {
    let (base, head) = (
        commit(&pull.base_commit).ok()?,
        commit(&pull.head_commit).ok()?,
    );
    Some(Reading {
        files: diff(folder, base, head).ok()?,
        head: head.to_string(),
        remote: false,
    })
}

/// What `gh` is given to read one thing in a chosen form.
fn arguments(form: &str, address: String) -> Vec<String> {
    let accept = format!("Accept: application/vnd.github.{form}");
    vec!["api".into(), "-H".into(), accept, address]
}

async fn read(
    program: &Path,
    path: &str,
    repo: &Repo,
    form: &str,
    rest: &str,
) -> Result<String, String> {
    if !repo.allowed() {
        return Err(format!("{} is outside the allowed namespaces", repo.slug()));
    }
    let address = format!("repos/{}/{}/{rest}", repo.owner, repo.name);
    let printed = gh::run(program, path, &arguments(form, address), None).await?;
    match printed.ok {
        true => Ok(printed.out),
        false => Err(printed
            .said
            .unwrap_or_else(|| String::from("gh failed and said nothing"))),
    }
}

/// A pull request's diff from GitHub. It names both commits, so what comes
/// back is the version that was listed, whatever was pushed since.
pub async fn pull_remote(
    program: &Path,
    path: &str,
    repo: &Repo,
    pull: &Pull,
) -> Result<Reading, String> {
    let (base, head) = (commit(&pull.base_commit)?, commit(&pull.head_commit)?);
    let rest = format!("compare/{base}...{head}");
    let printed = read(program, path, repo, "diff", &rest).await?;
    Ok(Reading {
        files: parse(&printed),
        head: head.to_string(),
        remote: true,
    })
}

/// What changed between two commits of a pull request, from GitHub: for
/// a note's outcome, the commits that came after it.
pub async fn compare(
    program: &Path,
    path: &str,
    repo: &Repo,
    base: &str,
    head: &str,
) -> Result<Vec<File>, String> {
    let (base, head) = (commit(base)?, commit(head)?);
    let printed = read(
        program,
        path,
        repo,
        "diff",
        &format!("compare/{base}...{head}"),
    )
    .await?;
    Ok(parse(&printed))
}

/// A whole file at a commit, from git on this Mac. It blocks.
pub fn whole_here(folder: &Path, head: &str, file: &str) -> Result<String, String> {
    let named = format!("{}:{file}", commit(head)?);
    git(folder, &["cat-file", "blob", &named])
}

/// A path in a web address: every byte but the plain ones is written `%XX`.
fn encoded(path: &str) -> String {
    let byte = |byte: u8| match byte {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
            char::from(byte).to_string()
        }
        _ => format!("%{byte:02X}"),
    };
    path.bytes().map(byte).collect()
}

/// A whole file at a commit, from GitHub.
pub async fn whole_remote(
    program: &Path,
    path: &str,
    repo: &Repo,
    head: &str,
    file: &str,
) -> Result<String, String> {
    let rest = format!("contents/{}?ref={}", encoded(file), commit(head)?);
    read(program, path, repo, "raw+json", &rest).await
}

#[cfg(test)]
mod tests {
    use super::super::diff::Change;
    use super::super::local::tests::repository;
    use super::super::tests::pulls;
    use super::*;

    fn repo(owner: &str) -> Repo {
        Repo {
            owner: owner.into(),
            name: "demo-api".into(),
        }
    }

    fn fake() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-gh")
    }

    fn path() -> String {
        std::env::var("PATH").unwrap_or_default()
    }

    #[test]
    fn a_branch_and_a_pull_request_of_the_same_commits_read_the_same() {
        let root = repository("source");
        let tree = root.join("blank");
        let run = |arguments: &[&str]| {
            git(&tree, arguments).unwrap_or_else(|error| panic!("git {arguments:?}: {error}"))
        };
        // Settings of the person's own that would change what git prints.
        run(&["config", "diff.noprefix", "true"]);
        run(&["config", "diff.context", "0"]);
        run(&["config", "color.diff", "always"]);
        run(&["mv", "notes.md", "read me \u{e9}.md"]);
        run(&["commit", "-q", "-m", "docs: name the notes"]);
        let read = branch(&tree, "origin/trunk", "fix/blank-dates");
        let read = read.unwrap_or_else(|error| panic!("{error}"));
        let names: Vec<(&str, Change)> = read
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.change))
            .collect();
        assert_eq!(
            names,
            [
                ("read me \u{e9}.md", Change::Added),
                ("rows.rs", Change::Modified)
            ]
        );
        assert_eq!(read.files[1].hunks[0].lines.len(), 2);
        let mut pull = pulls().remove(0);
        assert_eq!(pull_here(&tree, &pull), None);
        pull.head_commit = read.head.clone();
        pull.base_commit = run(&["rev-parse", "origin/trunk"]).trim().to_string();
        assert_eq!(pull_here(&tree, &pull).as_ref(), Some(&read));
        let whole = whole_here(&tree, &read.head, "read me \u{e9}.md");
        assert_eq!(whole.as_deref(), Ok("one\ntwo\n"));
        assert!(whole_here(&tree, "HEAD", "rows.rs").is_err());
        assert_eq!(
            branch(&tree, "origin/trunk", "gone"),
            Err("the branch is gone".into())
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn a_pull_request_that_is_not_here_is_read_from_github() {
        let mut pull = pulls().remove(0);
        let reading = pull_remote(&fake(), &path(), &repo("cteic"), &pull).await;
        assert_eq!(reading, Err("GitHub named no commit to read".into()));
        pull.base_commit = "b".repeat(40);
        pull.head_commit = format!("{:040}", 41);
        let reading = pull_remote(&fake(), &path(), &repo("cteic"), &pull).await;
        let reading = reading.unwrap_or_else(|error| panic!("{error}"));
        assert!(reading.remote && reading.files.len() > 3);
        assert!(reading.files.iter().any(|file| file.changed() > 0));
        let head = pull.head_commit.clone();
        let file = "src/import/rows.rs";
        let whole = whole_remote(&fake(), &path(), &repo("cteic"), &head, file).await;
        assert!(whole.is_ok_and(|text| text.lines().count() > 60));
        pull.head_commit = "c".repeat(40);
        let gone = pull_remote(&fake(), &path(), &repo("cteic"), &pull).await;
        assert_eq!(gone, Err("gh: Not Found (HTTP 404)".into()));
    }

    #[tokio::test]
    async fn no_file_is_asked_for_outside_the_namespaces() {
        let refused = whole_remote(&fake(), &path(), &repo("acme-labs"), "", "a").await;
        assert!(refused.is_err());
        let head = "c".repeat(40);
        let refused = whole_remote(&fake(), &path(), &repo("acme-labs"), &head, "a").await;
        assert_eq!(
            refused,
            Err("acme-labs/demo-api is outside the allowed namespaces".into())
        );
        assert_eq!(encoded("a b/caf\u{e9}?#.md"), "a%20b/caf%C3%A9%3F%23.md");
    }
}
