//! Keeps a read-only chat's reads inside its folder.
//!
//! "Read only" stops an agent changing files. On its own it does not stop
//! one reading any file on the Mac, and what a hosted agent reads goes to
//! its provider. Each rule here is the CLI's own documented one, seen to
//! refuse a made-up file outside the folder on 16 December 2026 with
//! `claude` 2.1.348 and `codex` 0.175.0. See `docs/read-guard.md`.

use std::path::{Path, PathBuf};

use serde_json::json;

use super::Agent;
use super::wall::Wall;

/// The tools a read-only Claude Code chat has. The shell is among them for
/// `git log` and the like, and runs in Claude Code's own sandbox.
const CLAUDE_TOOLS: &str = "Read,Glob,Grep,WebSearch,WebFetch,Bash";
/// The name of the permission profile Codex is given for one turn.
const CODEX_PROFILE: &str = "krang-read";
/// The same for a turn that can edit.
const CODEX_EDIT_PROFILE: &str = "krang-edit";

/// What a read-only turn may read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    pub home: PathBuf,
    /// The chat's folder as a full path.
    pub folder: Option<PathBuf>,
    /// Files the person attached, which may be outside the folder.
    pub attached: Vec<PathBuf>,
    /// The person trusts the folder's own agent settings.
    pub trusted: bool,
    /// The agent's program, which Codex must be able to read itself.
    pub program: Option<PathBuf>,
}

impl Place {
    /// The folder, unless it is the home folder or holds it. Opening all of
    /// that would open every project at once, so nothing is opened.
    fn project(&self) -> Option<&Path> {
        self.folder
            .as_deref()
            .filter(|folder| !self.home.starts_with(folder))
    }

    /// Everything the shell may read under the home folder.
    fn readable(&self) -> Vec<String> {
        let project = self.project();
        let mut paths: Vec<PathBuf> = project.map(Path::to_path_buf).into_iter().collect();
        paths.extend(project.and_then(git_folder));
        paths.push(self.home.join(".gitconfig"));
        paths.push(self.home.join(".config/git"));
        paths.extend(self.attached.iter().cloned());
        paths
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    }
}

/// Where git keeps a worktree's history: outside it, in the repository the
/// worktree was made from. None for a plain repository.
fn git_folder(folder: &Path) -> Option<PathBuf> {
    let pointer = std::fs::read_to_string(folder.join(".git")).ok()?;
    let own = folder.join(pointer.trim().strip_prefix("gitdir:")?.trim());
    let common = std::fs::read_to_string(own.join("commondir"))
        .map(|common| own.join(common.trim()))
        .unwrap_or(own);
    let common = std::fs::canonicalize(common).ok()?;
    // Only a git folder. A file in the project must not be able to open
    // any other folder by naming it.
    common.join("HEAD").is_file().then_some(common)
}

/// The arguments of a read-only turn with its reads confined. Other agents
/// come back as they were: see `docs/read-guard.md` for each.
pub fn confine(agent: Agent, args: Vec<String>, place: &Place) -> Vec<String> {
    match agent {
        Agent::Claude => claude(args, place),
        Agent::Codex => codex(args, place),
        _ => args,
    }
}

fn claude(args: Vec<String>, place: &Place) -> Vec<String> {
    // `--restricted` confines the file tools to the working folder and the
    // `--add-dir` ones. It does not reach the shell, so that has the
    // sandbox. Only macOS has been tried, so elsewhere there is no shell.
    let tools = match cfg!(target_os = "macos") {
        true => CLAUDE_TOOLS,
        false => CLAUDE_TOOLS.trim_end_matches(",Bash"),
    };
    let home = place.home.to_string_lossy();
    let mut settings = json!({"sandbox": {
        "enabled": true,
        "allowUnsandboxedCommands": false,
        "filesystem": {"denyRead": [home], "allowRead": place.readable()},
    }});
    if place.project().is_none() {
        settings["permissions"] = json!({"deny": ["Read(~/**)"]});
    }
    let mut confined = vec![
        String::from("--restricted"),
        String::from("--tools"),
        tools.into(),
        String::from("--settings"),
        settings.to_string(),
    ];
    // `--restricted` also leaves out the project's own instructions, which
    // a trusted folder had before.
    let instructions = place
        .project()
        .filter(|_| place.trusted)
        .map(|folder| folder.join("CLAUDE.md"))
        .filter(|file| file.is_file());
    if let Some(file) = instructions {
        confined.push(String::from("--append-system-prompt-file"));
        confined.push(file.to_string_lossy().into_owned());
    }
    confined.extend(args);
    confined
}

/// Codex's arguments without the older sandbox settings `codex::args`
/// writes: a permission profile works only with every one of them gone.
fn without_sandbox(args: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    let mut given = args.into_iter().peekable();
    while let Some(arg) = given.next() {
        let older = match arg.as_str() {
            "-s" => true,
            "-c" => given
                .peek()
                .is_some_and(|value| value.starts_with("sandbox_mode=")),
            _ => false,
        };
        if older {
            given.next();
        } else {
            kept.push(arg);
        }
    }
    kept
}

/// Puts arguments where both `exec` and `exec resume` take them.
fn with_own(mut args: Vec<String>, own: Vec<String>) -> Vec<String> {
    let at = args
        .iter()
        .position(|arg| arg == "--json")
        .map_or(args.len(), |at| at + 1);
    args.splice(at..at, own);
    args
}

/// Codex's arguments for a turn that can edit, kept out of the private
/// folders. Its shell's sandbox cannot start inside the one of
/// [`super::wall`], so it is given Codex's own `:workspace` profile with
/// these paths denied.
pub fn wall_codex(args: Vec<String>, wall: &Wall, home: &Path) -> Vec<String> {
    let denied: Vec<String> = wall
        .paths()
        .iter()
        .map(|path| format!("{}=\"deny\"", json!(path.to_string_lossy())))
        .collect();
    let mut own = Vec::new();
    let mut settings = vec![
        format!("default_permissions=\"{CODEX_EDIT_PROFILE}\""),
        format!("permissions.{CODEX_EDIT_PROFILE}.extends=\":workspace\""),
        format!(
            "permissions.{CODEX_EDIT_PROFILE}.filesystem={{{}}}",
            denied.join(",")
        ),
    ];
    // A `sandbox_mode` in the person's own file would win over the profile.
    // Only then is the file left out, but for the model it names.
    if names_a_sandbox(home) {
        own.push(String::from("--ignore-user-config"));
        settings.extend(codex_model(home));
    }
    for setting in settings {
        own.extend([String::from("-c"), setting]);
    }
    with_own(without_sandbox(args), own)
}

/// Whether the person's Codex settings choose a sandbox, or cannot be read
/// to tell.
fn names_a_sandbox(home: &Path) -> bool {
    match std::fs::read_to_string(home.join(".codex/config.toml")) {
        Ok(text) => text
            .parse::<toml::Table>()
            .map_or(true, |_| text.contains("sandbox_mode")),
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

fn codex(args: Vec<String>, place: &Place) -> Vec<String> {
    let kept = without_sandbox(args);
    let mut files = serde_json::Map::new();
    let mut rules = vec![String::from("\":minimal\"=\"read\"")];
    if place.project().is_some() {
        rules.push(String::from("\":workspace_roots\"={\".\"=\"read\"}"));
    }
    let program = place.program.as_deref().map(program_folders);
    let readable = place.readable().into_iter().chain(
        program
            .into_iter()
            .flatten()
            .map(|path| path.to_string_lossy().into_owned()),
    );
    for path in readable {
        files.insert(path, json!("read"));
    }
    rules.extend(files.keys().map(|path| format!("{}=\"read\"", json!(path))));
    let settings = [
        format!("default_permissions=\"{CODEX_PROFILE}\""),
        format!(
            "permissions.{CODEX_PROFILE}.filesystem={{{}}}",
            rules.join(",")
        ),
    ];
    // The person's own `sandbox_mode` would win over the profile, and it
    // may be one that allows everything. So their file is left out, but for
    // the model it names.
    let mut own = vec![String::from("--ignore-user-config")];
    for setting in settings.into_iter().chain(codex_model(&place.home)) {
        own.extend([String::from("-c"), setting]);
    }
    with_own(kept, own)
}

/// The folders a program is reached through: the one that holds each link
/// on the way, and the one that holds the file itself. Codex starts itself
/// again inside its sandbox, so it must be able to read these.
fn program_folders(program: &Path) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let mut at = program.to_path_buf();
    for _ in 0..8 {
        // The link nearest the root, which may be a folder on the way.
        let mut steps: Vec<&Path> = at.ancestors().collect();
        steps.reverse();
        let link = steps
            .into_iter()
            .find_map(|step| Some((step, std::fs::read_link(step).ok()?)));
        let Some((link, target)) = link else {
            break;
        };
        let Some(holder) = link.parent() else {
            break;
        };
        let rest = at.strip_prefix(link).unwrap_or(Path::new(""));
        let next = match rest.as_os_str().is_empty() {
            true => holder.join(target),
            false => holder.join(target).join(rest),
        };
        folders.push(holder.to_path_buf());
        at = next;
    }
    folders.extend(at.parent().map(Path::to_path_buf));
    // Never a folder so wide that it would open the rest of the disk.
    folders.retain(|folder| folder.components().count() > 4);
    folders.dedup();
    folders
}

/// The model and effort the person's Codex settings name, and no more.
fn codex_model(home: &Path) -> Vec<String> {
    let table: toml::Table = std::fs::read_to_string(home.join(".codex/config.toml"))
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_default();
    ["model", "model_reasoning_effort"]
        .iter()
        .filter_map(|key| {
            let value = table.get(*key)?.as_str()?;
            Some(format!("{key}={}", json!(value)))
        })
        .collect()
}

/// Where [`loose_folder`] is, without making it.
pub fn loose_path(state: &Path) -> PathBuf {
    state.join("chats-without-a-project")
}

/// A folder for chats that belong to no project, so that none is started in
/// the home folder, where everything is.
pub fn loose_folder(state: &Path) -> std::io::Result<PathBuf> {
    let folder = loose_path(state);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::{Mode, RunRequest};

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("krang-guard-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home/src/tide-times")).unwrap();
        std::fs::canonicalize(dir).unwrap()
    }

    fn place(root: &Path) -> Place {
        Place {
            home: root.join("home"),
            folder: Some(root.join("home/src/tide-times")),
            ..Place::default()
        }
    }

    fn turn(agent: Agent, session: Option<&str>, place: &Place) -> Vec<String> {
        let request = RunRequest {
            mode: Mode::ReadOnly,
            directory: None,
            session_id: session.map(String::from),
            trusted: place.trusted,
            kd: None,
            model: None,
        };
        confine(agent, agent.args(&request), place)
    }

    fn after<'a>(args: &'a [String], flag: &str) -> &'a str {
        let at = args.iter().position(|arg| arg == flag).expect(flag);
        &args[at + 1]
    }

    #[test]
    fn claude_reads_the_project_and_not_the_rest_of_home() {
        let root = scratch("claude");
        let mut place = place(&root);
        let args = turn(Agent::Claude, Some("s1"), &place);
        assert_eq!(args[0], "--restricted");
        let settings: serde_json::Value = serde_json::from_str(after(&args, "--settings")).unwrap();
        let files = &settings["sandbox"]["filesystem"];
        assert_eq!(files["denyRead"][0], json!(place.home));
        assert_eq!(files["allowRead"][0], json!(place.folder));
        assert_eq!(
            settings["sandbox"]["allowUnsandboxedCommands"],
            json!(false)
        );
        assert!(settings.get("permissions").is_none());
        assert!(args.ends_with(&[String::from("--resume"), String::from("s1")]));
        // The project's instructions load only once its folder is trusted.
        let project = place.folder.clone().unwrap();
        std::fs::write(project.join("CLAUDE.md"), "Be brief.").unwrap();
        let flag = String::from("--append-system-prompt-file");
        assert!(!turn(Agent::Claude, None, &place).contains(&flag));
        place.trusted = true;
        assert!(turn(Agent::Claude, None, &place).contains(&flag));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_chat_in_the_home_folder_opens_none_of_it() {
        let root = scratch("home");
        for folder in [None, Some(root.join("home")), Some(PathBuf::from("/"))] {
            let place = Place {
                folder,
                ..place(&root)
            };
            let args = turn(Agent::Claude, None, &place);
            let settings = after(&args, "--settings");
            assert!(settings.contains("Read(~/**)"), "{settings}");
            let codex = turn(Agent::Codex, None, &place).join(" ");
            assert!(!codex.contains(":workspace_roots"), "{codex}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn codex_gets_a_profile_and_none_of_the_persons_own_sandbox_settings() {
        let root = scratch("codex");
        std::fs::create_dir_all(root.join("home/.codex")).unwrap();
        std::fs::write(
            root.join("home/.codex/config.toml"),
            "sandbox_mode = \"danger-full-access\"\nmodel = \"made-up\"\n",
        )
        .unwrap();
        for session in [None, Some("t1")] {
            let args = turn(Agent::Codex, session, &place(&root));
            let said = args.join(" ");
            assert!(!said.contains("sandbox_mode") && !args.contains(&String::from("-s")));
            assert!(!said.contains("danger"));
            assert!(args.contains(&String::from("--ignore-user-config")));
            assert!(said.contains("default_permissions=\"krang-read\""));
            assert!(said.contains("\":workspace_roots\"={\".\"=\"read\"}"));
            assert!(said.contains("model=\"made-up\""));
            assert!(!said.contains("\"write\""));
            assert_eq!(args.last().map(String::as_str), Some("-"));
            // The profile is valid TOML, or Codex would not start.
            let profile = args
                .iter()
                .find(|arg| arg.starts_with("permissions."))
                .unwrap();
            assert!(profile.parse::<toml::Table>().is_ok(), "{profile}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn codex_that_can_edit_is_denied_the_private_folders() {
        let root = scratch("codex-edit");
        let home = root.join("home");
        let held = home.join("sources/legal \"one\"");
        let wall = Wall::around([held.clone()]);
        for session in [None, Some("t1")] {
            let request = RunRequest {
                mode: Mode::Edit,
                directory: None,
                session_id: session.map(String::from),
                trusted: true,
                kd: None,
                model: None,
            };
            let args = wall_codex(Agent::Codex.args(&request), &wall, &home);
            let said = args.join(" ");
            assert!(!said.contains("sandbox_mode") && !args.contains(&String::from("-s")));
            assert!(said.contains("default_permissions=\"krang-edit\""));
            assert!(said.contains("permissions.krang-edit.extends=\":workspace\""));
            assert_eq!(args.last().map(String::as_str), Some("-"));
            let rule = args
                .iter()
                .find(|arg| arg.starts_with("permissions.krang-edit.filesystem="))
                .unwrap();
            let rule: toml::Table = rule.parse().unwrap();
            let files = &rule["permissions"]["krang-edit"]["filesystem"];
            assert_eq!(files[held.to_str().unwrap()].as_str(), Some("deny"));
            // The person's own settings stay, as nothing in them wins.
            assert!(!args.contains(&String::from("--ignore-user-config")));
        }
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        for text in ["sandbox_mode = \"danger-full-access\"\n", "not toml ["] {
            std::fs::write(home.join(".codex/config.toml"), text).unwrap();
            let args = wall_codex(vec![String::from("--json")], &wall, &home);
            assert!(args.contains(&String::from("--ignore-user-config")));
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_program_behind_links_is_found_folder_by_folder() {
        let root = scratch("program");
        let kept = root.join("home/.tool/releases/1/bin");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::create_dir_all(root.join("home/.local/bin")).unwrap();
        std::fs::write(kept.join("tool"), "").unwrap();
        let link = std::os::unix::fs::symlink::<PathBuf, PathBuf>;
        link(
            root.join("home/.tool/releases/1"),
            root.join("home/.tool/current"),
        )
        .unwrap();
        let name = root.join("home/.local/bin/tool");
        link(root.join("home/.tool/current/bin/tool"), name.clone()).unwrap();
        assert_eq!(
            program_folders(&name),
            [root.join("home/.local/bin"), root.join("home/.tool"), kept]
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_worktree_opens_its_own_history_and_a_pointer_elsewhere_opens_nothing() {
        let root = scratch("worktree");
        let place = place(&root);
        let project = place.folder.clone().unwrap();
        let own = root.join("home/src/main/.git/worktrees/tide");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("commondir"), "../..\n").unwrap();
        std::fs::write(project.join(".git"), format!("gitdir: {}\n", own.display())).unwrap();
        let common = root.join("home/src/main/.git");
        assert_eq!(git_folder(&project), None);
        std::fs::write(common.join("HEAD"), "ref: refs/heads/main\n").unwrap();
        assert_eq!(git_folder(&project), Some(common));
        let secrets = root.join("home/private");
        std::fs::create_dir_all(&secrets).unwrap();
        std::fs::write(
            project.join(".git"),
            format!("gitdir: {}", secrets.display()),
        )
        .unwrap();
        assert_eq!(git_folder(&project), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
