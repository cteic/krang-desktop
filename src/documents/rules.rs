//! Which files of a project are documents, and the group each is listed
//! under. Every rule reads the path alone, never what is in the file.

use serde::Deserialize;

/// The headings of the list, in the order they are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Group {
    Plans,
    Decisions,
    Handoffs,
    Evidence,
    Other,
}

impl Group {
    pub const ALL: [Group; 5] = [
        Group::Plans,
        Group::Decisions,
        Group::Handoffs,
        Group::Evidence,
        Group::Other,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Plans => "Plans",
            Group::Decisions => "Decisions",
            Group::Handoffs => "Handoffs",
            Group::Evidence => "Case studies, evidence",
            Group::Other => "Other",
        }
    }

    /// The words that put a path in the group. A word counts only whole:
    /// `plan` is in `plan-b.md` and not in `planner.md`.
    fn words(self) -> &'static [&'static str] {
        match self {
            Group::Plans => &[
                "plan",
                "plans",
                "roadmap",
                "roadmaps",
                "masterplan",
                "brief",
                "briefs",
            ],
            Group::Decisions => &["adr", "adrs", "decision", "decisions"],
            Group::Handoffs => &["handoff", "handoffs", "hand off", "hand offs"],
            Group::Evidence => &["evidence", "results", "case study", "case studies"],
            Group::Other => &[],
        }
    }
}

/// Folders that hold other people's files, build output or a second
/// checkout of the same files.
const SKIPPED: [&str; 4] = ["node_modules", "target", "vendor", "worktrees"];

/// Words that mark a name as private. A whole word again, so a page on
/// `keyboard.md` is listed and `keys.md` is not.
const PRIVATE: [&str; 13] = [
    "env",
    "secret",
    "secrets",
    "credential",
    "credentials",
    "password",
    "passwords",
    "passwd",
    "private",
    "keys",
    "api key",
    "id rsa",
    "id ed25519",
];

/// Files that hold a key or a certificate, by extension.
const PRIVATE_ENDINGS: [&str; 7] = ["pem", "key", "p12", "pfx", "keystore", "jks", "kdbx"];

/// The `[documents]` table of `settings.toml`. Each list adds words to a
/// group, and they are looked at before the built-in ones.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    plans: Vec<String>,
    decisions: Vec<String>,
    handoffs: Vec<String>,
    evidence: Vec<String>,
    other: Vec<String>,
    /// More folder names to leave out.
    skip: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    documents: Rules,
}

/// The rules `settings.toml` gives. A key under `[documents]` that is not
/// known is an error, so a typo is not silently ignored.
pub fn configured(text: &str) -> Result<Rules, String> {
    let file: File =
        toml::from_str(text).map_err(|error| crate::shell::store::settings_refusal(&error))?;
    Ok(file.documents)
}

/// A name as lower case words between dashes: `Case_Study 2.md` is
/// `-case-study-2-md-`.
fn words(name: &str) -> String {
    let mut out = String::from("-");
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    if !out.ends_with('-') {
        out.push('-');
    }
    out
}

/// Whether a name, as [`words`] wrote it, holds one of these words.
fn holds<'a>(name: &str, mut wanted: impl Iterator<Item = &'a str>) -> bool {
    wanted.any(|word| {
        let word = words(word);
        word != "-" && name.contains(&word)
    })
}

/// Whether a path is private by the name of the file or of a folder it is
/// in. Such a file is never listed and never opened from a link.
pub fn is_private(path: &str) -> bool {
    let ending = path
        .rsplit_once('.')
        .map(|(_, ending)| ending.to_lowercase());
    ending.is_some_and(|ending| PRIVATE_ENDINGS.contains(&ending.as_str()))
        || path
            .split('/')
            .any(|part| holds(&words(part), PRIVATE.into_iter()))
}

/// Whether a path, relative to the project with `/` between its parts,
/// names a document: Markdown or a web page.
pub fn is_document(path: &str) -> bool {
    use crate::files::kind::Kind;
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(Kind::of(name), Kind::Markdown | Kind::Web)
}

impl Rules {
    fn added(&self, group: Group) -> &[String] {
        match group {
            Group::Plans => &self.plans,
            Group::Decisions => &self.decisions,
            Group::Handoffs => &self.handoffs,
            Group::Evidence => &self.evidence,
            Group::Other => &self.other,
        }
    }

    /// Whether the list looks inside a folder of this name.
    pub fn skips(&self, folder: &str) -> bool {
        folder.starts_with('.')
            || SKIPPED
                .into_iter()
                .chain(self.skip.iter().map(String::as_str))
                .any(|skipped| skipped.eq_ignore_ascii_case(folder))
    }

    /// Whether any folder on the way to a file is one the list leaves out.
    pub fn skips_path(&self, path: &str) -> bool {
        path.rsplit_once('/')
            .is_some_and(|(folders, _)| folders.split('/').any(|folder| self.skips(folder)))
    }

    /// The group of a path. The folder nearest the file decides first, then
    /// the next one up, then the file's own name. So a plan kept under
    /// `docs/evidence` is evidence, and `docs/adr/README.md` is a decision.
    pub fn group(&self, path: &str) -> Group {
        let (folders, file) = path.rsplit_once('/').unwrap_or(("", path));
        folders
            .rsplit('/')
            .chain([file])
            .find_map(|name| {
                let name = words(name);
                let added =
                    |group: &Group| holds(&name, self.added(*group).iter().map(String::as_str));
                let built_in = |group: &Group| holds(&name, group.words().iter().copied());
                let mut groups = Group::ALL.into_iter();
                groups
                    .find(added)
                    .or_else(|| Group::ALL.into_iter().find(built_in))
            })
            .unwrap_or(Group::Other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_grouped_by_its_nearest_folder_and_then_its_name() {
        let rules = Rules::default();
        for (path, group) in [
            ("PLAN.md", Group::Plans),
            ("docs/ROADMAP.md", Group::Plans),
            ("MASTERPLAN.html", Group::Plans),
            ("design_brief.md", Group::Plans),
            ("docs/adr/0003-use-a-plan-format.md", Group::Decisions),
            ("docs/adr/README.md", Group::Decisions),
            ("DECISIONS.md", Group::Decisions),
            ("HANDOFF.md", Group::Handoffs),
            ("docs/evidence/handoffs/monday.md", Group::Handoffs),
            ("hand-off 2.md", Group::Handoffs),
            ("docs/evidence/PLAN.md", Group::Evidence),
            ("RESULTS.md", Group::Evidence),
            ("docs/Case Studies/tides.md", Group::Evidence),
            ("README.md", Group::Other),
            // A word counts only whole.
            ("docs/planner.md", Group::Other),
            ("explanation.md", Group::Other),
        ] {
            assert_eq!(rules.group(path), group, "{path}");
        }
    }

    #[test]
    fn only_markdown_and_web_pages_are_documents() {
        for path in ["README.md", "docs/a.MDX", "report.html"] {
            assert!(is_document(path), "{path}");
        }
        for path in ["src/main.rs", "PLAN", "plan.pdf", ".md", "Cargo.toml"] {
            assert!(!is_document(path), "{path}");
        }
    }

    #[test]
    fn a_private_name_is_known_wherever_it_is() {
        for path in [
            ".env",
            ".env.local",
            "docs/secrets.md",
            "Private/plan.md",
            "api-keys.md",
            "API_KEY.html",
            "notes/keys.md",
            "certs/server.pem",
            "id_rsa",
            "db password.md",
        ] {
            assert!(is_private(path), "{path}");
        }
        for path in ["docs/keyboard.md", "environment.md", "key-results.md"] {
            assert!(!is_private(path), "{path}");
        }
    }

    #[test]
    fn other_peoples_folders_are_left_out() {
        let rules = Rules::default();
        for path in [
            "node_modules/pkg/README.md",
            "web/Target/doc/index.html",
            "vendor/lib/README.md",
            "worktrees/fix/README.md",
            ".github/PLAN.md",
        ] {
            assert!(rules.skips_path(path), "{path}");
        }
        // A file may have the name of a skipped folder.
        assert!(!rules.skips_path("docs/target"));
        assert!(!rules.skips_path("README.md"));
    }

    #[test]
    fn settings_add_words_that_win_over_the_built_in_ones() {
        let text = "[documents]\nplans = [\"rfc\"]\nother = [\"brief\"]\nskip = [\"archive\"]\n";
        let rules = configured(text).unwrap_or_default();
        assert_eq!(rules.group("docs/rfc/12-tides.md"), Group::Plans);
        assert_eq!(rules.group("brief.md"), Group::Other);
        assert_eq!(rules.group("ROADMAP.md"), Group::Plans);
        assert!(rules.skips_path("docs/Archive/old.md"));
        // An empty word would match every name, so it matches none.
        let empty = configured("[documents]\nplans = [\"\"]\n").unwrap_or_default();
        assert_eq!(empty.group("README.md"), Group::Other);
    }

    #[test]
    fn a_typo_in_the_settings_is_refused() {
        assert!(configured("[documents]\nplan = [\"rfc\"]\n").is_err());
        assert_eq!(
            configured("[notifications]\nenabled = true\n"),
            Ok(Rules::default())
        );
    }
}
