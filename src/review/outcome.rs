//! What became of each posted note, read from GitHub. For each pull
//! request one GraphQL query reads whether it merged, its head commit and
//! its review threads. When the head moved since a note was posted, one
//! compare of the two commits says whether a later commit touched the
//! noted lines. Both are reads: nothing here writes to GitHub.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::diff::{File, Sign};
use super::feedback::{Found, ON_GITHUB, Posted, catch};
use super::gh;
use super::repo::Repo;
use super::source;

/// One pull request as it stands now, with every review thread.
pub const QUERY: &str = "query($owner: String!, $name: String!, $number: Int!) {
  repository(owner: $owner, name: $name) {
    pullRequest(number: $number) {
      state merged headRefOid
      reviewThreads(first: 100) { nodes { isResolved path line originalLine
        comments(first: 20) { nodes { author { login } body } } } }
    }
  }
}";

#[derive(Deserialize, Default)]
struct Login {
    #[serde(default)]
    login: String,
}

#[derive(Deserialize)]
struct Comment {
    author: Option<Login>,
    #[serde(default)]
    body: String,
}

#[derive(Deserialize)]
struct Comments {
    #[serde(default)]
    nodes: Vec<Comment>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    #[serde(default)]
    is_resolved: bool,
    #[serde(default)]
    path: String,
    line: Option<u32>,
    original_line: Option<u32>,
    comments: Comments,
}

#[derive(Deserialize)]
struct Threads {
    #[serde(default)]
    nodes: Vec<ThreadNode>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pulled {
    #[serde(default)]
    merged: bool,
    #[serde(default)]
    head_ref_oid: String,
    review_threads: Threads,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Repository {
    pull_request: Option<Pulled>,
}

#[derive(Deserialize)]
struct Data {
    repository: Option<Repository>,
}

#[derive(Deserialize)]
struct Reply {
    data: Option<Data>,
}

/// A pull request as it stands now.
struct Standing {
    merged: bool,
    head: String,
    threads: Vec<ThreadNode>,
}

async fn standing(
    program: &Path,
    path: &str,
    repo: &Repo,
    number: u32,
) -> Result<Standing, String> {
    let fields = [
        ("-f", format!("query={QUERY}")),
        ("-f", format!("owner={}", repo.owner)),
        ("-f", format!("name={}", repo.name)),
        // `-F` sends a number. This one is a number and never text.
        ("-F", format!("number={number}")),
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
    let found = reply.data.and_then(|data| data.repository?.pull_request);
    let found = found.ok_or("GitHub does not know this pull request")?;
    Ok(Standing {
        merged: found.merged,
        head: found.head_ref_oid,
        threads: found.review_threads.nodes,
    })
}

/// Whether a later diff removed or rewrote one of the lines from `start`
/// to `end` of a file. A rewrite is a removal and an addition, so a
/// removed line is enough.
pub fn touched(later: &[File], path: &str, start: u32, end: u32) -> bool {
    let file = later
        .iter()
        .find(|file| file.path == path || file.was.as_deref() == Some(path));
    let Some(file) = file else {
        return false;
    };
    let mut lines = file.lines();
    lines.any(|line| {
        line.sign == Sign::Removed && line.old.is_some_and(|old| (start..=end).contains(&old))
    })
}

/// Fills in the outcome of one note from what GitHub said.
fn judge(note: &mut Posted, now: &Standing, later: Option<&Result<Vec<File>, String>>, at: u64) {
    let mut error = None;
    let fixed = match (note.old, later) {
        // A removed line has no place in a later diff.
        (true, _) => None,
        (false, None) => Some(false),
        (false, Some(Ok(files))) => Some(touched(files, &note.path, note.start, note.end)),
        (false, Some(Err(why))) => {
            error = Some(format!("The later commits could not be read: {why}"));
            None
        }
    };
    let mine = now.threads.iter().find(|thread| {
        let first = thread.comments.nodes.first();
        thread.path == note.path && first.is_some_and(|it| it.body.trim() == note.text.trim())
    });
    let (resolved, replied) = match mine {
        Some(thread) => {
            let comments = &thread.comments.nodes;
            let who = |comment: &Comment| comment.author.as_ref().map(|it| it.login.clone());
            let first = comments.first().and_then(who);
            let others = comments.iter().skip(1).filter(|it| who(it) != first);
            (Some(thread.is_resolved), Some(others.count() > 0))
        }
        None => (None, None),
    };
    note.outcome = super::feedback::Outcome {
        fixed,
        resolved,
        replied,
        merged: Some(now.merged),
        read_at: Some(at),
        error,
    };
}

/// CodeRabbit's threads on a pull request, at the line each is on or the
/// line it was first written on.
fn found(now: &Standing) -> Vec<Found> {
    let by_rabbit = now.threads.iter().filter(|thread| {
        let first = thread.comments.nodes.first();
        let author = first.and_then(|it| it.author.as_ref());
        author.is_some_and(|author| author.login.starts_with("coderabbitai"))
    });
    by_rabbit
        .filter_map(|thread| {
            Some(Found {
                reviewer: ON_GITHUB,
                path: thread.path.clone(),
                line: thread.line.or(thread.original_line)?,
            })
        })
        .collect()
}

/// Reads what became of each note, a pull request at a time, and gives
/// every note back with its outcome. A pull request that could not be
/// read keeps its notes' last outcome and says why. Notes outside the two
/// namespaces are never asked about.
pub async fn read(program: &Path, path: &str, mut posted: Vec<Posted>, when: u64) -> Vec<Posted> {
    let mut pulls: BTreeMap<(String, u32), Vec<usize>> = BTreeMap::new();
    for (index, note) in posted.iter().enumerate() {
        pulls
            .entry((note.repo.clone(), note.number))
            .or_default()
            .push(index);
    }
    for ((slug, number), notes) in pulls {
        let Some((owner, name)) = slug.split_once('/') else {
            continue;
        };
        let repo = Repo {
            owner: owner.to_string(),
            name: name.to_string(),
        };
        if !repo.allowed() || !posted[notes[0]].allowed() {
            continue;
        }
        let now = match standing(program, path, &repo, number).await {
            Ok(now) => now,
            Err(why) => {
                for index in notes {
                    posted[index].outcome.error = Some(why.clone());
                }
                continue;
            }
        };
        // One compare for each commit notes were posted on.
        let mut later: BTreeMap<String, Result<Vec<File>, String>> = BTreeMap::new();
        for index in &notes {
            let head = posted[*index].head.clone();
            if head == now.head || later.contains_key(&head) {
                continue;
            }
            let read = source::compare(program, path, &repo, &head, &now.head).await;
            later.insert(head, read);
        }
        let found = found(&now);
        for index in notes {
            let note = &mut posted[index];
            let since = later.get(&note.head);
            judge(note, &now, since, when);
            catch(std::slice::from_mut(note), &found);
        }
    }
    posted
}
