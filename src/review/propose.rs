//! Opening a pull request for a branch that was pushed. [`look`] asks
//! GitHub who is signed in and what it has of the two branches, runs the
//! checks on the commits that would be in it, and gives a [`Preview`].
//! Only a preview can be handed to [`send`], which asks again first: when
//! anything shown is no longer true, nothing is opened. Nothing here
//! pushes, marks ready or merges.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::checks::{self, Outcome};
use super::gh::{self, Lost};
use super::local::{self, Commit, FileChange};
use super::post::{Failed, answered};
use super::repo::Repo;
use super::write::off_thread;

/// What the person wrote, before GitHub has been asked anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// The project's folder, where git is asked.
    pub folder: PathBuf,
    pub repo: Repo,
    pub branch: String,
    /// The branch it is to merge into, as GitHub names it.
    pub base: String,
    pub title: String,
    pub body: String,
    /// Opened as a draft, which asks nobody to review it yet.
    pub draft: bool,
}

#[derive(Serialize)]
struct Body<'a> {
    title: &'a str,
    head: &'a str,
    base: &'a str,
    body: &'a str,
    draft: bool,
}

impl Draft {
    /// Why it cannot be opened as it is, before GitHub is asked.
    pub fn lacks(&self) -> Option<&'static str> {
        match self {
            it if it.title.trim().is_empty() => Some("Write a title first."),
            it if it.base.trim().is_empty() => Some("Name the branch it is to merge into."),
            it if it.base.trim() == it.branch => Some("A branch cannot merge into itself."),
            _ => None,
        }
    }

    fn json(&self) -> Result<String, String> {
        let body = Body {
            title: &self.title,
            head: &self.branch,
            base: &self.base,
            body: &self.body,
            draft: self.draft,
        };
        serde_json::to_string(&body).map_err(|error| error.to_string())
    }
}

/// What GitHub says about the person and the two branches, now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Standing {
    viewer: String,
    /// The commit each branch is at on GitHub.
    head: String,
    base: String,
}

/// What would be opened, where, and as whom. Only [`look`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    draft: Draft,
    standing: Standing,
    /// What would be in it, and the checks on that. None when this Mac does
    /// not have the base, so nothing could be checked.
    work: Option<Work>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Work {
    pub commits: Vec<Commit>,
    pub files: Vec<FileChange>,
    pub checks: Vec<Outcome>,
    /// The base moved on GitHub since this Mac last fetched it, so this is
    /// against the older one.
    pub older: bool,
}

impl Preview {
    pub fn draft(&self) -> &Draft {
        &self.draft
    }
    /// The account it is opened as.
    pub fn viewer(&self) -> &str {
        &self.standing.viewer
    }
    /// The commit it is opened at.
    pub fn head(&self) -> &str {
        &self.standing.head
    }
    pub fn work(&self) -> Option<&Work> {
        self.work.as_ref()
    }
}

const QUERY: &str = "query($owner: String!, $name: String!, $head: String!, $base: String!, $branch: String!) {
  viewer { login }
  repository(owner: $owner, name: $name) {
    head: ref(qualifiedName: $head) { target { oid } }
    base: ref(qualifiedName: $base) { target { oid } }
    pullRequests(headRefName: $branch, states: OPEN, first: 20) { nodes { number isCrossRepository } }
  }
}";

#[derive(Deserialize)]
struct Reply {
    data: Option<Data>,
    #[serde(default)]
    errors: Vec<Problem>,
}

#[derive(Deserialize)]
struct Problem {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct Data {
    viewer: Login,
    repository: Option<Repository>,
}

#[derive(Deserialize)]
struct Login {
    login: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    head: Option<Reference>,
    base: Option<Reference>,
    pull_requests: Nodes,
}

#[derive(Deserialize)]
struct Reference {
    target: Target,
}

#[derive(Deserialize)]
struct Target {
    oid: String,
}

#[derive(Deserialize)]
struct Nodes {
    nodes: Vec<Open>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Open {
    number: u32,
    /// It comes from a fork, whose branch may have the same name.
    is_cross_repository: bool,
}

async fn standing(program: &Path, path: &str, draft: &Draft) -> Result<Standing, String> {
    if !draft.repo.allowed() {
        let slug = draft.repo.slug();
        return Err(format!("{slug} is outside the allowed namespaces"));
    }
    let fields = [
        format!("query={QUERY}"),
        format!("owner={}", draft.repo.owner),
        format!("name={}", draft.repo.name),
        format!("head=refs/heads/{}", draft.branch),
        format!("base=refs/heads/{}", draft.base),
        format!("branch={}", draft.branch),
    ];
    let mut arguments = vec![String::from("api"), String::from("graphql")];
    // `-f` sends each as text, whatever it starts with.
    arguments.extend(
        fields
            .into_iter()
            .flat_map(|field| [String::from("-f"), field]),
    );
    let printed = gh::run(program, path, &arguments, None).await?;
    let said = || printed.said.clone();
    let reply: Reply = serde_json::from_str(&printed.out)
        .map_err(|_| said().unwrap_or_else(|| String::from("GitHub did not answer")))?;
    let refused = reply.errors.into_iter().next().map(|error| error.message);
    let found = reply
        .data
        .and_then(|data| Some((data.viewer.login, data.repository?)));
    let Some((viewer, found)) = found else {
        return Err(refused.unwrap_or_else(|| String::from("GitHub sent no repository")));
    };
    let mut open = found.pull_requests.nodes.iter();
    if let Some(open) = open.find(|open| !open.is_cross_repository) {
        return Err(format!(
            "{} already has an open pull request: #{}.",
            draft.branch, open.number
        ));
    }
    let Some(head) = found.head else {
        return Err(format!(
            "GitHub does not have {}. Push it first.",
            draft.branch
        ));
    };
    let Some(base) = found.base else {
        return Err(format!("GitHub has no branch named {}.", draft.base));
    };
    if viewer.is_empty() {
        return Err(String::from("GitHub did not say who you are signed in as."));
    }
    Ok(Standing {
        viewer,
        head: head.target.oid,
        base: base.target.oid,
    })
}

/// That the branch here and the one on GitHub are the same commit. It
/// blocks.
fn level(draft: &Draft, standing: &Standing) -> Result<(), String> {
    match local::tip(&draft.folder, &draft.branch)? == standing.head {
        true => Ok(()),
        false => Err(format!(
            "{} is at another commit on GitHub than on this Mac. Push it first.",
            draft.branch
        )),
    }
}

/// What would be in it, when this Mac has the base. It blocks.
fn work(draft: &Draft, standing: &Standing) -> Option<Work> {
    let (folder, head) = (draft.folder.as_path(), &standing.head);
    let here = |name: &str| {
        let named = format!("{name}^{{commit}}");
        local::git(folder, &["rev-parse", "--verify", "--quiet", &named])
    };
    let older = here(&standing.base).is_err();
    let fetched = || here(&format!("refs/remotes/origin/{}", draft.base));
    let base = here(&standing.base).or_else(|_| fetched()).ok()?;
    let base = base.trim();
    let commits = local::commits(folder, base, head).ok()?;
    let files = local::files(folder, base, head).ok()?;
    let mut checks = checks::run(&files, &commits, &local::identity(folder));
    let words = format!("{}\n{}", draft.title, draft.body);
    if let Some(line) = checks::attribution(&words) {
        let of_words = checks
            .iter_mut()
            .find(|check| check.name == checks::CREDITS);
        if let Some(check) = of_words {
            check.passed = false;
            check
                .notes
                .push(format!("In the title or the text: {line}"));
        }
    }
    Some(Work {
        commits,
        files,
        checks,
        older,
    })
}

/// Asks GitHub how things stand and gives what would be opened. It writes
/// nothing.
pub async fn look(program: &Path, path: &str, draft: Draft) -> Result<Preview, String> {
    if let Some(lacks) = draft.lacks() {
        return Err(lacks.to_string());
    }
    let draft = Draft {
        title: draft.title.trim().to_string(),
        base: draft.base.trim().to_string(),
        body: draft.body.trim().to_string(),
        ..draft
    };
    let standing = standing(program, path, &draft).await?;
    let read = move || {
        level(&draft, &standing)?;
        let work = work(&draft, &standing);
        if work.as_ref().is_some_and(|work| work.commits.is_empty()) {
            return Err(format!(
                "{} already has every commit of this branch.",
                draft.base
            ));
        }
        Ok(Preview {
            draft,
            standing,
            work,
        })
    };
    off_thread(read).await
}

/// Opens what was shown, and gives its address.
pub async fn send(program: &Path, path: &str, preview: &Preview) -> Result<String, Failed> {
    // A test may write to the stand-in only.
    if cfg!(test) && !program.ends_with("scripts/fake-gh") {
        return Err(Failed::Not(String::from("a test never posts")));
    }
    let draft = preview.draft.clone();
    let now = standing(program, path, &draft).await.map_err(Failed::Not)?;
    if now != preview.standing {
        return Err(Failed::Not(String::from(
            "Something changed on GitHub since this was shown. Look again.",
        )));
    }
    off_thread(move || level(&draft, &now))
        .await
        .map_err(Failed::Not)?;
    let draft = &preview.draft;
    let body = draft.json().map_err(Failed::Not)?;
    let address = format!("repos/{}/{}/pulls", draft.repo.owner, draft.repo.name);
    let arguments = ["api", "--method", "POST", &address, "--input", "-"].map(String::from);
    match gh::run(program, path, &arguments, Some(&body)).await {
        Ok(printed) => answered(printed),
        Err(Lost::NotStarted(why)) => Err(Failed::Not(why)),
        Err(Lost::NoAnswer(why)) => Err(Failed::Unknown(why)),
    }
}

#[cfg(test)]
#[path = "propose_tests.rs"]
pub(crate) mod tests;
