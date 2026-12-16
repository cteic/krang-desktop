//! Expo Device Hub, run beside the app so a person can tap, scroll and
//! type on an iOS simulator from the preview pane. `docs/ios-control.md`
//! says why this one and what it must never do.
//!
//! Nothing here installs or starts anything by itself: the pane calls it
//! only after a press. The hub gets a small environment of its own, listens
//! on this Mac only, and asks for a token that changes at each start. That
//! token is in the page's address, so the address lives only in memory.

pub mod install;
pub mod run;
pub mod stop;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crate::chat::runner::agent_path;
use crate::preview::tools;

/// The package and its exact version. A newer one is a change to review.
pub const PACKAGE: &str = "expo-device-hub";
pub const VERSION: &str = "0.28.0";
/// Where npm fetches it from, whatever the person's own npm settings say.
pub const REGISTRY: &str = "https://registry.npmjs.org/";
/// What the install puts on disk, measured with 0.28.0.
pub const SIZE: &str = "about 80 MB";
/// The oldest Node.js it is run on. Version 18 is out of support.
pub const OLDEST_NODE: u32 = 20;

/// The programs and the folder the hub needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    pub node: Option<PathBuf>,
    pub npm: Option<PathBuf>,
    /// The app's own folder for the hub, inside the state folder.
    pub folder: PathBuf,
    /// The PATH the hub and npm get: where Node is usually installed.
    pub path: String,
    pub home: Option<PathBuf>,
}

/// The first file with this name in a PATH.
fn on_path(name: &str, path: &str) -> Option<PathBuf> {
    path.split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join(name))
        .find(|file| file.is_file())
}

impl Setup {
    /// Finds Node and npm. `KRANG_NODE_BIN` and `KRANG_NPM_BIN` name
    /// stand-ins, which is how the tests run.
    pub fn find(state_dir: &Path) -> Self {
        let home = dirs::home_dir();
        let path = agent_path(home.as_deref(), std::env::var("PATH").ok().as_deref());
        let named = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        Self {
            node: named("KRANG_NODE_BIN").or_else(|| on_path("node", &path)),
            npm: named("KRANG_NPM_BIN").or_else(|| on_path("npm", &path)),
            folder: state_dir.join("device-hub"),
            path,
            home,
        }
    }

    /// The hub's own program, once installed.
    pub fn program(&self) -> PathBuf {
        self.folder
            .join("node_modules")
            .join(PACKAGE)
            .join("dist/server/cli.mjs")
    }

    /// Whether this exact version is in the folder.
    pub fn installed(&self) -> bool {
        let manifest = self
            .folder
            .join("node_modules")
            .join(PACKAGE)
            .join("package.json");
        let version = std::fs::read(manifest)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
            .and_then(|json| Some(json.get("version")?.as_str()?.to_string()));
        version.as_deref() == Some(VERSION) && self.program().is_file()
    }

    /// Where the hub keeps its own state: never the person's.
    pub fn private_dir(&self) -> PathBuf {
        self.folder.join("state")
    }

    /// Everything npm and the hub are given. Nothing of the app's own is
    /// passed on: no provider key, no token, no `kd` socket.
    pub fn env(&self) -> Vec<(OsString, OsString)> {
        let mut env = vec![
            (OsString::from("PATH"), OsString::from(&self.path)),
            (OsString::from("LANG"), OsString::from("en_US.UTF-8")),
        ];
        if let Some(home) = &self.home {
            env.push((OsString::from("HOME"), home.clone().into_os_string()));
        }
        for kept in ["TMPDIR", "DEVELOPER_DIR"] {
            if let Some(value) = std::env::var_os(kept) {
                env.push((OsString::from(kept), value));
            }
        }
        env
    }
}

/// A program with only [`Setup::env`], nothing typed, and its output kept.
pub fn command(setup: &Setup, program: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(program);
    command
        .env_clear()
        .envs(setup.env())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// The number in `v22.11.0`.
fn major(version: &str) -> Option<u32> {
    version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// What stops the hub from running here, in one plain line. `arch` is
/// the processor, `node` what `node --version` printed.
pub fn missing(arch: &str, node: Option<&str>) -> Option<String> {
    if arch != "aarch64" {
        return Some(String::from(
            "Touch needs a Mac with Apple silicon, and this one has an Intel processor.",
        ));
    }
    let Some(node) = node else {
        return Some(format!(
            "Touch needs Node.js {OLDEST_NODE} or newer, and none was found."
        ));
    };
    match major(node) {
        Some(major) if major >= OLDEST_NODE => None,
        Some(_) => Some(format!(
            "Touch needs Node.js {OLDEST_NODE} or newer, and this Mac has {}.",
            node.trim()
        )),
        None => Some(String::from("Node.js did not say its version.")),
    }
}

/// Asks Node its version, and says what stops the hub, if anything.
pub async fn check(setup: &Setup) -> Result<(), String> {
    let asked = async |node: &Path| {
        let said = command(setup, node).arg("--version").output();
        let said = tokio::time::timeout(tools::ASK_WITHIN, said)
            .await
            .ok()?
            .ok()?;
        said.status
            .success()
            .then(|| String::from_utf8_lossy(&said.stdout).into_owned())
    };
    let node = match &setup.node {
        Some(node) => asked(node).await,
        None => None,
    };
    match missing(std::env::consts::ARCH, node.as_deref()) {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_said_in_one_line() {
        assert_eq!(missing("aarch64", Some("v24.1.0\n")), None);
        assert_eq!(missing("aarch64", Some("v20.0.0")), None);
        let told = [
            missing("x86_64", Some("v24.1.0")),
            missing("aarch64", None),
            missing("aarch64", Some("v18.19.0")),
            missing("aarch64", Some("junk")),
        ];
        let told: Vec<String> = told.into_iter().flatten().collect();
        assert_eq!(told.len(), 4);
        assert!(told[0].contains("Intel"));
        assert!(told[1].contains("none was found"));
        assert!(told[2].contains("v18.19.0"));
        for line in &told {
            assert!(!line.contains('\n'), "{line}");
        }
    }

    #[test]
    fn the_environment_is_small_and_has_no_secrets() {
        let setup = Setup {
            node: None,
            npm: None,
            folder: PathBuf::from("/demo/state/device-hub"),
            path: String::from("/opt/homebrew/bin:/usr/bin"),
            home: Some(PathBuf::from("/Users/demo")),
        };
        let names: Vec<String> = setup
            .env()
            .into_iter()
            .map(|(name, _)| name.to_string_lossy().into_owned())
            .collect();
        for name in &names {
            assert!(
                ["PATH", "LANG", "HOME", "TMPDIR", "DEVELOPER_DIR"].contains(&name.as_str()),
                "{name}"
            );
        }
        assert_eq!(
            setup.program(),
            PathBuf::from(
                "/demo/state/device-hub/node_modules/expo-device-hub/dist/server/cli.mjs"
            )
        );
        assert!(!setup.installed());
    }
}
