//! Which repositories the app may ask GitHub about. Only the repository
//! of a project folder that is registered in the app, found from that
//! folder's `origin` remote, and only when its owner is in [`NAMESPACES`].
//! The app never searches GitHub by author and never lists an
//! organisation's repositories: either would bring other people's
//! repositories into view.

use std::path::Path;
use std::process::Command;

/// The only owners whose repositories are read. A project whose remote
/// has any other owner is named in the pane and no request is made for it.
pub const NAMESPACES: [&str; 2] = ["pete-watters", "cteic"];

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Repo {
    pub owner: String,
    pub name: String,
}

impl Repo {
    /// `owner/name`, as GitHub writes it.
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// Whether its owner is one of [`NAMESPACES`], in any letter case.
    pub fn allowed(&self) -> bool {
        NAMESPACES
            .iter()
            .any(|owner| owner.eq_ignore_ascii_case(&self.owner))
    }
}

/// What the app does about one project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Ask GitHub for this repository's pull requests.
    Read(Repo),
    /// The remote's owner is not in [`NAMESPACES`], or it is not on
    /// github.com. Nothing is asked, and the remote is not kept.
    Outside,
    /// The folder is not a git repository or has no `origin`.
    NoRemote,
}

/// The repository a remote address names, when it is on github.com.
/// `git@github.com:owner/name.git`, `https://github.com/owner/name` and
/// `ssh://git@github.com/owner/name.git` all name `owner/name`.
pub fn of_remote(url: &str) -> Option<Repo> {
    let url = url.trim();
    let rest = match url.split_once("://") {
        Some((_, rest)) => {
            // A name before the host, as in `git@github.com/...`.
            let (host, path) = rest.split_once('/')?;
            let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
            (host == "github.com").then_some(path)?
        }
        None => url.strip_prefix("git@github.com:")?,
    };
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    let plain = |part: &str| {
        let known = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
        !part.is_empty() && !part.starts_with('-') && part.chars().all(known)
    };
    (plain(owner) && plain(name)).then(|| Repo {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

/// What to do about a folder whose `origin` is `remote`.
pub fn source(remote: Option<&str>) -> Source {
    match remote.map(str::trim).filter(|remote| !remote.is_empty()) {
        None => Source::NoRemote,
        Some(remote) => match of_remote(remote).filter(Repo::allowed) {
            Some(repo) => Source::Read(repo),
            None => Source::Outside,
        },
    }
}

/// A folder's `origin` remote, read by git from the folder's own
/// settings. It blocks, so call it off the window's thread. Nothing
/// leaves the machine.
pub fn origin(folder: &Path) -> Option<String> {
    let asked = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(["config", "--get", "remote.origin.url"])
        .output()
        .ok()?;
    let url = String::from_utf8_lossy(&asked.stdout).trim().to_string();
    (asked.status.success() && !url.is_empty()).then_some(url)
}

/// Each project folder with what to do about it, in the order given. Two
/// folders of one repository, such as a checkout and its worktree, are
/// read once: the later one is left out.
pub fn sources(
    folders: &[String],
    origin: impl Fn(&Path) -> Option<String>,
) -> Vec<(String, Source)> {
    let mut seen: Vec<Repo> = Vec::new();
    let mut listed = Vec::new();
    for folder in folders {
        let found = source(origin(Path::new(folder)).as_deref());
        if let Source::Read(repo) = &found {
            if seen.contains(repo) {
                continue;
            }
            seen.push(repo.clone());
        }
        listed.push((folder.clone(), found));
    }
    listed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(owner: &str, name: &str) -> Repo {
        Repo {
            owner: owner.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_allow_list_is_the_two_namespaces_and_nothing_else() {
        assert_eq!(NAMESPACES, ["pete-watters", "cteic"]);
        assert!(repo("cteic", "demo-api").allowed());
        assert!(repo("Pete-Watters", "tide-times").allowed());
        for owner in ["acme-labs", "cteic-labs", "pete", "", "cteic/x"] {
            assert!(!repo(owner, "demo").allowed(), "{owner} got through");
        }
    }

    #[test]
    fn a_github_remote_names_its_repository_in_each_spelling() {
        let demo = Some(repo("cteic", "demo-api"));
        for url in [
            "git@github.com:cteic/demo-api.git",
            "https://github.com/cteic/demo-api",
            "https://github.com/cteic/demo-api.git/",
            "ssh://git@github.com/cteic/demo-api.git",
            "https://demo@github.com/cteic/demo-api.git\n",
        ] {
            assert_eq!(of_remote(url), demo, "{url}");
        }
        assert_eq!(repo("cteic", "demo-api").slug(), "cteic/demo-api");
    }

    #[test]
    fn another_host_or_an_odd_address_names_nothing() {
        for url in [
            "git@gitlab.com:cteic/demo-api.git",
            "https://github.com.example.org/cteic/demo-api",
            "https://example.org/github.com/cteic/demo-api",
            "https://github.com/cteic",
            "https://github.com/cteic/demo-api/pull/3",
            "git@github.com:cteic/--upload-pack=x",
            "/Users/demo/src/demo-api",
            "",
        ] {
            assert_eq!(of_remote(url), None, "{url}");
        }
    }

    #[test]
    fn only_an_allowed_github_remote_is_read() {
        let read = Source::Read(repo("cteic", "demo-api"));
        assert_eq!(source(Some("git@github.com:cteic/demo-api.git")), read);
        assert_eq!(
            source(Some("git@github.com:acme-labs/ledger-app.git")),
            Source::Outside
        );
        // An allowed name on another host is still outside.
        assert_eq!(
            source(Some("git@gitlab.com:cteic/demo-api.git")),
            Source::Outside
        );
        assert_eq!(source(None), Source::NoRemote);
        assert_eq!(source(Some("  ")), Source::NoRemote);
    }

    #[test]
    fn each_folder_is_listed_and_one_repository_is_read_once() {
        let folders: Vec<String> = [
            "/src/demo-api",
            "/src/ledger-app",
            "/src/notes",
            "/src/demo-api-2",
        ]
        .iter()
        .map(|folder| folder.to_string())
        .collect();
        let origin = |folder: &Path| match folder.to_str() {
            Some("/src/demo-api" | "/src/demo-api-2") => {
                Some("git@github.com:cteic/demo-api.git".to_string())
            }
            Some("/src/ledger-app") => Some("git@github.com:acme-labs/ledger-app.git".to_string()),
            _ => None,
        };
        let listed = sources(&folders, origin);
        assert_eq!(
            listed,
            [
                (
                    "/src/demo-api".to_string(),
                    Source::Read(repo("cteic", "demo-api"))
                ),
                ("/src/ledger-app".to_string(), Source::Outside),
                ("/src/notes".to_string(), Source::NoRemote),
            ]
        );
    }
}
