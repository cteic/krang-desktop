//! Where the workspace is saved between runs.

use std::path::{Path, PathBuf};

use super::layout::{WORKSPACE_VERSION, Workspace};
use super::projects::Projects;
use super::worklog::zone::{Zone, day_text};

/// `KRANG_STATE_DIR` when set, so a test run never touches the real state,
/// or else the platform's data folder.
pub fn state_dir() -> Option<PathBuf> {
    std::env::var_os("KRANG_STATE_DIR")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::data_dir().map(|dir| dir.join("ie.cteic.krang-shell")))
}

/// Why `settings.toml` did not parse, safe to show. The parser quotes the
/// line it stopped at, and that line may hold a calendar's private link,
/// so every link and everything after `url =` is hidden.
pub fn settings_refusal(error: &toml::de::Error) -> String {
    let hidden = "[link hidden]";
    let mut shown = Vec::new();
    for line in error.to_string().lines() {
        let key = line.find("url").filter(|at| {
            let rest = line[at + 3..].trim_start();
            rest.starts_with('=')
        });
        let mut line = match key.and_then(|at| line[at..].find('=').map(|equals| at + equals)) {
            Some(equals) => format!("{} {hidden}", &line[..=equals]),
            None => line.to_string(),
        };
        while let Some(at) = line.find("://") {
            let scheme = |c: char| c.is_ascii_alphanumeric() || "+.-".contains(c);
            let start = line[..at].trim_end_matches(scheme).len();
            let rest = &line[at..];
            let end = rest.find(|c: char| c.is_whitespace() || c == '"' || c == '\'');
            let end = at + end.unwrap_or(rest.len());
            line.replace_range(start..end, hidden);
        }
        shown.push(line);
    }
    shown.join("\n")
}

/// The folder of edits kept when a pane closed before they were saved, and
/// how many it holds. None when there are none.
pub fn rescued(dir: &Path) -> Option<(PathBuf, usize)> {
    let folder = dir.join("unsaved");
    let count = std::fs::read_dir(&folder).ok()?.flatten().count();
    (count > 0).then_some((folder, count))
}

/// Writes edits that could not be saved to a file of their own, in the
/// `unsaved` folder beside the saved workspace. A copy is never replaced.
pub fn keep_unsaved(dir: &Path, path: &str, text: &str) -> std::io::Result<PathBuf> {
    let folder = dir.join("unsaved");
    std::fs::create_dir_all(&folder)?;
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, "txt"));
    let mut number = 1;
    loop {
        let file = folder.join(format!("{}-{number}.{ending}", slug(stem)));
        match std::fs::File::create_new(&file) {
            Ok(mut copy) => {
                std::io::Write::write_all(&mut copy, text.as_bytes())?;
                return Ok(file);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(error) => return Err(error),
        }
    }
}

/// Where the app keeps what was said: the chats, and the workspace, which
/// has each open chat's draft.
pub fn kept_chats(dir: &Path) -> [PathBuf; 2] {
    [super::history::chats_dir(dir), workspace_file(dir)]
}

fn workspace_file(dir: &Path) -> PathBuf {
    dir.join("workspace.json")
}

pub fn load(dir: &Path) -> Option<Workspace> {
    let text = std::fs::read_to_string(workspace_file(dir)).ok()?;
    serde_json::from_str::<Workspace>(&text)
        .ok()
        .filter(|workspace| workspace.version == WORKSPACE_VERSION && !workspace.tabs.is_empty())
}

/// Moves the saved workspace and the projects out of the way when they do
/// not read, so the next save does not replace what a person might mend.
/// `workspace_read` is whether [`load`] gave one. Gives a line for the
/// person for each file moved. An `Err` is a file that could not be moved:
/// nothing may be saved in this run then.
pub fn set_aside_unreadable(dir: &Path, workspace_read: bool) -> Result<Vec<String>, String> {
    let mut told = Vec::new();
    // A workspace with no tabs in it is whole, and there is nothing to keep.
    let workspace = |text: &str| {
        let known = |saved: &Workspace| saved.version == WORKSPACE_VERSION;
        serde_json::from_str::<Workspace>(text).is_ok_and(|saved| known(&saved))
    };
    if !workspace_read {
        let what = "The saved tabs could not be read, so the window starts empty.";
        told.extend(set_aside(dir, "workspace", what, workspace)?);
    }
    let projects = |text: &str| serde_json::from_str::<Projects>(text).is_ok();
    let what = "The list of projects could not be read, so it starts empty.";
    told.extend(set_aside(dir, "projects", what, projects)?);
    Ok(told)
}

fn set_aside(
    dir: &Path,
    name: &str,
    what: &str,
    reads: impl Fn(&str) -> bool,
) -> Result<Option<String>, String> {
    let file = dir.join(format!("{name}.json"));
    match std::fs::read(&file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Ok(bytes) if std::str::from_utf8(&bytes).is_ok_and(reads) => return Ok(None),
        _ => {}
    }
    let today = day_text(Zone::system().day(super::ledger::now_seconds() as i64));
    let names = (1..100).map(|count| match count {
        1 => format!("{name}.unreadable-{today}.json"),
        count => format!("{name}.unreadable-{today}-{count}.json"),
    });
    let free = names.map(|name| dir.join(name)).find(|to| !to.exists());
    let moved = free.map(|to| (std::fs::rename(&file, &to), to));
    match moved {
        Some((Ok(()), to)) => Ok(Some(format!("{what} The old file is {}", to.display()))),
        _ => Err(format!(
            "{} cannot be read or moved. Nothing is saved until you move it and start again.",
            file.display()
        )),
    }
}

/// Writes to a temporary file and renames it over the old one, so a crash
/// mid-write leaves the last good workspace in place.
pub fn save(dir: &Path, workspace: &Workspace) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let json = serde_json::to_vec_pretty(workspace).map_err(std::io::Error::other)?;
    let temporary = dir.join("workspace.json.tmp");
    std::fs::write(&temporary, json)?;
    std::fs::rename(temporary, workspace_file(dir))
}

/// The folder of layout files, beside the saved workspace.
pub fn layouts_dir(dir: &Path) -> PathBuf {
    dir.join("layouts")
}

/// A file name for a title: lower case letters and digits, with a dash
/// where anything else was. A title can hold any character, a path cannot.
pub fn slug(title: &str) -> String {
    let mut slug = String::new();
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        String::from("layout")
    } else {
        slug.chars().take(80).collect()
    }
}

/// Writes a layout into the layouts folder under a name made from its
/// title, replacing a layout saved under that name before.
pub fn save_layout(dir: &Path, title: &str, text: &str) -> std::io::Result<PathBuf> {
    let layouts = layouts_dir(dir);
    std::fs::create_dir_all(&layouts)?;
    let file = layouts.join(format!("{}.toml", slug(title)));
    let temporary = file.with_extension("toml.tmp");
    std::fs::write(&temporary, text)?;
    std::fs::rename(temporary, &file)?;
    Ok(file)
}

/// Where a layout named on the command line is: a path as given, or for a
/// bare name such as `review`, that file in the layouts folder.
pub fn resolve_layout(dir: Option<&Path>, given: &Path) -> PathBuf {
    let bare = given.components().count() == 1 && given.extension().is_none();
    match dir {
        Some(dir) if bare && !given.exists() => layouts_dir(dir).join(given).with_extension("toml"),
        _ => given.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_that_were_not_saved_are_kept_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("krang-unsaved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let keep = |text: &str| keep_unsaved(&dir, "docs/My Plan.md", text).ok();
        let (first, second) = (keep("one"), keep("two"));
        assert_eq!(first, Some(dir.join("unsaved/my-plan-1.md")));
        assert_eq!(rescued(&dir), Some((dir.join("unsaved"), 2)));
        assert_eq!(rescued(&dir.join("none")), None);
        assert_eq!(second, Some(dir.join("unsaved/my-plan-2.md")));
        let text = first.and_then(|file| std::fs::read_to_string(file).ok());
        assert_eq!(text.as_deref(), Some("one"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_settings_refusal_never_quotes_a_link() {
        let link = "https://calendar.example.com/private-abc123/basic.ics";
        for text in [
            // The closing quote is missing: the parser quotes this line.
            format!("[[calendars]]\nname = \"Work\"\nurl = \"{link}\n"),
            String::from("[[calendars]]\nurl   =   calendar.example.com/private-abc123\n"),
            format!("feed = \"{link}\nother = 1\n"),
        ] {
            let error = toml::from_str::<toml::Table>(&text).unwrap_err();
            assert!(error.to_string().contains("abc123"), "the parser quotes it");
            let shown = settings_refusal(&error);
            assert!(
                !shown.contains("abc123") && !shown.contains("example"),
                "{shown}"
            );
            assert!(
                shown.contains("[link hidden]") && shown.contains("line"),
                "{shown}"
            );
        }
        // A refusal with no link in it is passed on whole.
        let error = toml::from_str::<toml::Table>("[agents\n").unwrap_err();
        assert_eq!(settings_refusal(&error), error.to_string().trim_end());
    }
    use crate::shell::layout::{PaneKind, PaneSpec, TabSpec, Tree};

    #[test]
    fn saves_and_loads_and_refuses_junk() {
        let dir = std::env::temp_dir().join(format!("krang-store-{}", std::process::id()));
        let workspace = Workspace {
            version: WORKSPACE_VERSION,
            tabs: vec![TabSpec {
                title: "t".into(),
                tree: Tree::Pane(PaneSpec {
                    title: None,
                    kind: PaneKind::Web {
                        url: "https://example.org".into(),
                    },
                }),
                named: false,
                focus: Some(0),
                maximized: false,
                project: None,
            }],
            active: 0,
        };
        assert!(save(&dir, &workspace).is_ok());
        assert_eq!(load(&dir), Some(workspace));
        let _ = std::fs::write(workspace_file(&dir), "{not json");
        assert_eq!(load(&dir), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_tab_keeps_its_project_and_an_older_workspace_still_loads() {
        let dir = std::env::temp_dir().join(format!("krang-store-project-{}", std::process::id()));
        let older = r#"{"version":1,"active":0,"tabs":[{"title":"t",
            "tree":{"pane":{"type":"web","url":"https://example.org"}}}]}"#;
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(workspace_file(&dir), older);
        let mut workspace = load(&dir).unwrap_or_else(|| panic!("the older file loads"));
        assert_eq!(workspace.tabs[0].project, None);
        workspace.tabs[0].project = Some("/src/tide-times".into());
        assert!(save(&dir, &workspace).is_ok());
        let back = load(&dir).map(|workspace| workspace.tabs[0].project.clone());
        assert_eq!(back, Some(Some("/src/tide-times".into())));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_title_becomes_a_safe_file_name() {
        assert_eq!(slug("API review"), "api-review");
        assert_eq!(slug("../../etc/passwd"), "etc-passwd");
        assert_eq!(slug("  Café: notes!  "), "café-notes");
        assert_eq!(slug("///"), "layout");
        assert_eq!(slug(""), "layout");
    }

    #[test]
    fn a_saved_layout_is_found_by_its_name_and_reads_back() {
        use crate::shell::layout::{as_layout, parse_layout, write_layout};

        let dir = std::env::temp_dir().join(format!("krang-layouts-{}", std::process::id()));
        let tab = TabSpec {
            title: "API review".into(),
            named: true,
            tree: Tree::Pane(PaneSpec {
                title: Some("page".into()),
                kind: PaneKind::Web {
                    url: "https://example.org/".into(),
                },
            }),
            focus: Some(0),
            maximized: false,
            project: None,
        };
        let text = write_layout(&tab).unwrap_or_default();
        let file = save_layout(&dir, &tab.title, &text).ok();
        assert_eq!(file, Some(layouts_dir(&dir).join("api-review.toml")));
        let found = resolve_layout(Some(&dir), Path::new("api-review"));
        assert_eq!(Some(&found), file.as_ref());
        let back = std::fs::read_to_string(found)
            .map_err(|error| error.to_string())
            .and_then(|text| parse_layout(&text));
        assert_eq!(back, Ok(as_layout(&tab)));
        // A path is used as given.
        let path = Path::new("bench/quiet.toml");
        assert_eq!(resolve_layout(Some(&dir), path), path);
        let _ = std::fs::remove_dir_all(dir);
    }
}
