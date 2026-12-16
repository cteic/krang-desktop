//! The four programs the preview runs, and one way to run them.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// How long a question such as "which devices are there" may take. The
/// first one after a restart of the Mac starts Apple's simulator service.
pub const ASK_WITHIN: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    /// Runs `simctl`. None when Xcode is not set up.
    pub xcrun: Option<PathBuf>,
    /// Xcode's own folder, which holds the app that shows a simulator.
    pub developer: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub emulator: Option<PathBuf>,
}

/// What names each program, so a test can put a stand-in there.
#[derive(Debug, Clone, Default)]
pub struct Named {
    pub xcrun: Option<PathBuf>,
    pub adb: Option<PathBuf>,
    pub emulator: Option<PathBuf>,
    pub sdk: Option<PathBuf>,
}

impl Named {
    fn from_env() -> Self {
        let set = |name: &str| {
            std::env::var_os(name)
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };
        Self {
            xcrun: set("KRANG_XCRUN_BIN"),
            adb: set("KRANG_ADB_BIN"),
            emulator: set("KRANG_EMULATOR_BIN"),
            sdk: set("ANDROID_HOME").or_else(|| set("ANDROID_SDK_ROOT")),
        }
    }
}

/// The Android programs: the ones named, or the ones in the SDK folder. A
/// stand-in for one keeps the app off the real other.
pub fn android(named: &Named, home: Option<&Path>) -> (Option<PathBuf>, Option<PathBuf>) {
    if named.adb.is_some() || named.emulator.is_some() {
        return (named.adb.clone(), named.emulator.clone());
    }
    let sdk = named
        .sdk
        .clone()
        .or_else(|| home.map(|home| home.join("Library/Android/sdk")));
    let program = |path: &str| Some(sdk.as_ref()?.join(path)).filter(|path| path.is_file());
    (program("platform-tools/adb"), program("emulator/emulator"))
}

impl Tools {
    /// Finds the programs. `xcrun` is there on every Mac and offers to
    /// install Xcode when run without it, so `xcode-select`, which only
    /// answers, is asked first.
    pub async fn find() -> Self {
        let named = Named::from_env();
        let (adb, emulator) = android(&named, dirs::home_dir().as_deref());
        if named.xcrun.is_some() {
            return Self {
                xcrun: named.xcrun,
                developer: None,
                adb,
                emulator,
            };
        }
        let developer = match cfg!(target_os = "macos") {
            true => ask(Path::new("/usr/bin/xcode-select"), &["-p"]).await.ok(),
            false => None,
        }
        .map(|said| PathBuf::from(said.trim()))
        // The command line tools alone have no simulators.
        .filter(|folder| folder.join("usr/bin/simctl").is_file());
        Self {
            xcrun: developer.as_ref().map(|_| PathBuf::from("/usr/bin/xcrun")),
            developer,
            adb,
            emulator,
        }
    }
}

/// A program ready to run: nothing typed, its output kept, and stopped
/// when the one waiting for it goes away.
pub fn command(program: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    command
}

/// Runs a program and returns what it printed, or the last line of why not.
pub async fn run(program: &Path, args: &[&str], within: Duration) -> Result<Vec<u8>, String> {
    let name = program
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let done = tokio::time::timeout(within, command(program, args).output())
        .await
        .map_err(|_| format!("{name} gave no answer in {} seconds", within.as_secs()))?
        .map_err(|error| format!("{name} did not start: {error}"))?;
    if done.status.success() {
        return Ok(done.stdout);
    }
    let said = String::from_utf8_lossy(&done.stderr);
    let last = said.lines().map(str::trim).rfind(|line| !line.is_empty());
    Err(last.map_or_else(
        || format!("{name} ended with {}", done.status),
        String::from,
    ))
}

pub async fn ask(program: &Path, args: &[&str]) -> Result<String, String> {
    let said = run(program, args, ASK_WITHIN).await?;
    Ok(String::from_utf8_lossy(&said).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stand_in_for_one_android_program_keeps_the_real_other_out() {
        let named = Named {
            adb: Some(PathBuf::from("/fake/adb")),
            sdk: Some(PathBuf::from("/")),
            ..Named::default()
        };
        assert_eq!(
            android(&named, None),
            (Some(PathBuf::from("/fake/adb")), None)
        );
        assert_eq!(android(&Named::default(), None), (None, None));
    }
}
