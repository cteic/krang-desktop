//! The one thing this app writes to GitHub: a review of one pull request,
//! after the person has seen exactly what it says. [`look`] asks GitHub
//! who is signed in and how the pull request stands, and gives a
//! [`Preview`] to show. Only a preview can be sent, and [`send`] asks
//! again first: when anything shown is no longer true, nothing is posted.
//! Nothing here merges, and nothing here is reached by `kd`, by an agent
//! or by a timer.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::gh::{self, Lost};
use super::marks::Note;
use super::repo::Repo;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Verdict {
    #[default]
    Comment,
    Approve,
    RequestChanges,
}

impl Verdict {
    pub const ALL: [Verdict; 3] = [Verdict::Comment, Verdict::Approve, Verdict::RequestChanges];

    pub fn label(self) -> &'static str {
        match self {
            Verdict::Comment => "Comment",
            Verdict::Approve => "Approve",
            Verdict::RequestChanges => "Request changes",
        }
    }

    /// What GitHub calls it.
    fn event(self) -> &'static str {
        match self {
            Verdict::Comment => "COMMENT",
            Verdict::Approve => "APPROVE",
            Verdict::RequestChanges => "REQUEST_CHANGES",
        }
    }

    /// GitHub does not let an author approve their own pull request: see
    /// `docs/reviewing.md`. Asking oneself for changes is left out too.
    pub fn offered(own: bool) -> &'static [Verdict] {
        if own { &[Verdict::Comment] } else { &Self::ALL }
    }
}

/// What the person wrote, before GitHub has been asked anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    pub repo: Repo,
    pub number: u32,
    /// The commit that was read. The review is of this one and no other.
    pub head: String,
    pub verdict: Verdict,
    pub body: String,
    /// Notes whose line is in the diff, at the line each is on now.
    pub notes: Vec<Note>,
}

#[derive(Serialize)]
struct Comment<'a> {
    path: &'a str,
    line: u32,
    side: &'static str,
    body: &'a str,
}

#[derive(Serialize)]
struct Body<'a> {
    commit_id: &'a str,
    event: &'static str,
    #[serde(skip_serializing_if = "str::is_empty")]
    body: &'a str,
    comments: Vec<Comment<'a>>,
}

impl Draft {
    /// Why it cannot be posted as it is, before GitHub is asked.
    pub fn lacks(&self) -> Option<&'static str> {
        match self.verdict {
            Verdict::Approve => None,
            _ if self.body.trim().is_empty() => {
                Some("Write a few words first: GitHub asks for them with this kind of review.")
            }
            _ => None,
        }
    }

    fn json(&self) -> Result<String, String> {
        let comments = self.notes.iter().map(|note| Comment {
            path: &note.path,
            line: note.line,
            side: if note.old { "LEFT" } else { "RIGHT" },
            body: &note.text,
        });
        let body = Body {
            commit_id: &self.head,
            event: self.verdict.event(),
            body: self.body.trim(),
            comments: comments.collect(),
        };
        serde_json::to_string(&body).map_err(|error| error.to_string())
    }
}

/// What GitHub says about the pull request and the person, now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Standing {
    viewer: String,
    author: String,
    title: String,
    url: String,
    open: bool,
    head: String,
}

/// What will be posted, where, and as whom. Only [`look`] makes one, so
/// nothing can be sent that was not first put in front of the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preview {
    draft: Draft,
    standing: Standing,
}

impl Preview {
    pub fn draft(&self) -> &Draft {
        &self.draft
    }

    /// The account it is posted as.
    pub fn viewer(&self) -> &str {
        &self.standing.viewer
    }

    pub fn title(&self) -> &str {
        &self.standing.title
    }

    pub fn url(&self) -> &str {
        &self.standing.url
    }
}

const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  viewer { login }
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) { title url state headRefOid author { login } }
  }
}";

#[derive(Deserialize, Default)]
struct Login {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
struct Reply {
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    viewer: Login,
    repository: Option<Repository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<Found>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Found {
    title: String,
    url: String,
    state: String,
    head_ref_oid: String,
    author: Option<Login>,
}

async fn standing(program: &Path, path: &str, draft: &Draft) -> Result<Standing, String> {
    if !draft.repo.allowed() {
        let slug = draft.repo.slug();
        return Err(format!("{slug} is outside the allowed namespaces"));
    }
    let fields = [
        ("-f", format!("query={QUERY}")),
        ("-f", format!("owner={}", draft.repo.owner)),
        ("-f", format!("name={}", draft.repo.name)),
        // `-F` sends a number. This one is a number and never text.
        ("-F", format!("number={}", draft.number)),
    ];
    let mut arguments = vec![String::from("api"), String::from("graphql")];
    arguments.extend(
        fields
            .into_iter()
            .flat_map(|(flag, field)| [flag.to_string(), field]),
    );
    let printed = gh::run(program, path, &arguments, None).await?;
    let said = || printed.said.clone();
    let reply: Reply = serde_json::from_str(&printed.out)
        .map_err(|_| said().unwrap_or_else(|| String::from("GitHub did not answer")))?;
    let data = reply.data.ok_or("GitHub sent nothing back")?;
    let found = data.repository.and_then(|found| found.pull_request);
    let found = found.ok_or("GitHub does not know this pull request")?;
    Ok(Standing {
        viewer: data.viewer.login,
        author: found.author.unwrap_or_default().login,
        title: found.title,
        url: found.url,
        open: found.state == "OPEN",
        head: found.head_ref_oid,
    })
}

/// Asks GitHub who is signed in and how the pull request stands, and gives
/// what would be posted. It writes nothing.
pub async fn look(program: &Path, path: &str, draft: Draft) -> Result<Preview, String> {
    if let Some(lacks) = draft.lacks() {
        return Err(lacks.to_string());
    }
    let standing = standing(program, path, &draft).await?;
    if standing.viewer.is_empty() {
        return Err(String::from("GitHub did not say who you are signed in as."));
    }
    if !standing.open {
        return Err(String::from("This pull request is not open any more."));
    }
    if standing.head != draft.head {
        return Err(String::from(
            "It has newer commits than the ones you read. Refresh, then look at what changed.",
        ));
    }
    let own = standing.author.eq_ignore_ascii_case(&standing.viewer);
    if !Verdict::offered(own).contains(&draft.verdict) {
        return Err(String::from(
            "You opened this pull request, so GitHub takes only a comment from you.",
        ));
    }
    Ok(Preview { draft, standing })
}

/// Why a review was not posted, or may have been.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// Nothing was posted.
    Not(String),
    /// `gh` was asked to post and gave no clear answer.
    Unknown(String),
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    errors: Vec<serde_json::Value>,
}

/// Posts what was shown, and gives the address of the review. The whole
/// review is one request, so it arrives whole or not at all.
pub async fn send(program: &Path, path: &str, preview: &Preview) -> Result<String, Failed> {
    // A test may post to the stand-in only.
    if cfg!(test) && !program.ends_with("scripts/fake-gh") {
        return Err(Failed::Not(String::from("a test never posts")));
    }
    let draft = &preview.draft;
    let now = standing(program, path, draft).await.map_err(Failed::Not)?;
    if now != preview.standing {
        return Err(Failed::Not(String::from(
            "Something changed on GitHub since this was shown. Nothing was posted. Look again.",
        )));
    }
    let body = draft.json().map_err(Failed::Not)?;
    let (owner, name, number) = (&draft.repo.owner, &draft.repo.name, draft.number);
    let arguments: Vec<String> = [
        "api",
        "--method",
        "POST",
        &format!("repos/{owner}/{name}/pulls/{number}/reviews"),
        "--input",
        "-",
    ]
    .map(String::from)
    .to_vec();
    let printed = match gh::run(program, path, &arguments, Some(&body)).await {
        Ok(printed) => printed,
        Err(Lost::NotStarted(why)) => return Err(Failed::Not(why)),
        Err(Lost::NoAnswer(why)) => return Err(Failed::Unknown(why)),
    };
    answered(printed)
}

/// What GitHub said to a write: the address of what was made, or why there
/// is none.
pub(super) fn answered(printed: gh::Printed) -> Result<String, Failed> {
    let answer = serde_json::from_str::<Answer>(&printed.out).ok();
    match answer {
        Some(answer) if printed.ok && !answer.html_url.is_empty() => Ok(answer.html_url),
        // GitHub read the request and said no to it.
        Some(answer) if !printed.ok && !answer.message.is_empty() => {
            let said = answer.errors.iter().map(|error| match error {
                serde_json::Value::String(words) => words.clone(),
                other => other["message"].as_str().unwrap_or_default().to_string(),
            });
            let mut words = vec![answer.message];
            words.extend(said.filter(|said| !said.is_empty()));
            Err(Failed::Not(words.join(": ")))
        }
        _ => Err(Failed::Unknown(
            printed
                .said
                .unwrap_or_else(|| String::from("gh gave no clear answer")),
        )),
    }
}

#[cfg(test)]
#[path = "post_tests.rs"]
mod tests;
