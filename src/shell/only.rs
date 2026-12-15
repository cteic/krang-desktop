//! One running app for each state folder.
//!
//! The workspace, the worklog, the ledger and the plan are files this app
//! reads whole and writes back. Two copies of the app on one folder would
//! each write over what the other saved, so the second one does not start.
//! macOS already brings the open app forward when the same bundle is opened
//! again. This covers a second build, and the program run from a shell.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;

const LOCK_FILE: &str = "app.lock";

/// What the person reads when the second copy stops.
pub const ALREADY_OPEN: &str =
    "Krang Desktop is already open. Two copies would write over each other's saved work.";

/// The claim on a state folder. It ends when the value is dropped, and the
/// system ends it when the program does, so a crash never leaves it held.
#[derive(Debug)]
pub struct Claim {
    _file: File,
}

/// Claims a state folder. `Ok(None)` means another running app has it.
pub fn claim(dir: &Path) -> std::io::Result<Option<Claim>> {
    std::fs::create_dir_all(dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(LOCK_FILE))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Claim { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Says it in a window of the system's own, because an app opened from the
/// Finder has no terminal to print to. The words are fixed text.
pub fn tell() {
    eprintln!("krang-desktop: {ALREADY_OPEN}");
    if cfg!(target_os = "macos") && std::env::var_os("KRANG_QUIET").is_none() {
        let script = format!("display alert \"Krang Desktop\" message \"{ALREADY_OPEN}\"");
        let _ = std::process::Command::new("/usr/bin/osascript")
            .args(["-e", &script])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_claim_is_refused_until_the_first_one_ends() {
        let dir = std::env::temp_dir().join(format!("krang-only-{}", std::process::id()));
        let first = claim(&dir).unwrap();
        assert!(first.is_some());
        assert!(claim(&dir).unwrap().is_none());
        // Another folder is another app's: a test run beside the real one.
        assert!(claim(&dir.join("other")).unwrap().is_some());
        drop(first);
        // A program another test starts at this moment holds a copy of the
        // open file until it runs, so the claim may take a few tries.
        let again = (0..50).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            claim(&dir).unwrap().is_some()
        });
        assert!(again);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
