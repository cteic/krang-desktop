//! Stopping the hub: SIGTERM, then up to a minute for it to finish, then
//! SIGKILL. A killed hub leaves a setting behind in the simulator, so the
//! wait matters. It happens in a small process of its own, so closing a
//! pane or quitting the app never waits for it.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::chat::leftover;

/// How long a hub may take to end after SIGTERM.
pub const GRACE: Duration = Duration::from_secs(60);
/// The list of running hubs in the state folder, for the next start.
pub const HUBS: &str = "running-hubs";

/// Waits for the group to end, then kills what is left. `$1` is the
/// group, `$2` the wait in fifths of a second.
const REAPER: &str = r#"g=$1; n=$2
while [ "$n" -gt 0 ] && kill -0 -"$g" 2>/dev/null; do sleep 0.2; n=$((n-1)); done
kill -KILL -"$g" 2>/dev/null
exit 0"#;

/// Asks the hub's group to end, and makes sure it does within `grace`.
/// Returns at once.
pub fn stop_within(group: i32, grace: Duration) {
    // Group 0 or 1 would be this app's own, or every process.
    if group <= 1 {
        return;
    }
    // SAFETY: `killpg` takes plain integers and touches no memory of ours.
    // The group is one a hub this app started leads.
    unsafe {
        libc::killpg(group, libc::SIGTERM);
    }
    let fifths = (grace.as_millis() / 200).max(1).to_string();
    let reaper = Command::new("/bin/sh")
        .args([
            "-c",
            REAPER,
            "krang-hub-reaper",
            &group.to_string(),
            &fifths,
        ])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Its own group, so it outlives a signal to the app.
        .process_group(0)
        .spawn();
    match reaper {
        // Waited for, so it does not linger as a zombie while the app runs.
        Ok(mut reaper) => {
            std::thread::spawn(move || reaper.wait());
        }
        // No shell to wait with: end it now rather than leave it running.
        Err(_) => unsafe {
            // SAFETY: as above.
            libc::killpg(group, libc::SIGKILL);
        },
    }
}

/// Stops a hub with the full minute to finish.
pub fn stop(group: i32) {
    stop_within(group, GRACE);
}

/// Stops the hubs an app that crashed or was killed left running, and says
/// how many. Returns at once: each gets its minute in the background.
pub fn end_left(dir: &Path) -> usize {
    let left = leftover::left_in(dir, HUBS);
    for group in &left {
        stop(*group);
    }
    left.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn group_runs(group: i32) -> bool {
        // SAFETY: signal 0 only asks.
        unsafe { libc::killpg(group, 0) == 0 }
    }

    fn wait_gone(group: i32, within: Duration) -> bool {
        let end = Instant::now() + within;
        while Instant::now() < end {
            if !group_runs(group) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// A group that ignores SIGTERM, as a hub stuck on a simulator would.
    fn stubborn() -> std::process::Child {
        Command::new("/bin/sh")
            .args(["-c", "trap '' TERM; sleep 30 & wait; sleep 30"])
            .process_group(0)
            .spawn()
            .unwrap()
    }

    #[test]
    fn stopping_returns_at_once_and_a_stubborn_hub_is_killed_after_the_wait() {
        let mut child = stubborn();
        let group = i32::try_from(child.id()).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let asked = Instant::now();
        stop_within(group, Duration::from_millis(1200));
        assert!(asked.elapsed() < Duration::from_millis(300), "it waited");
        std::thread::sleep(Duration::from_millis(600));
        assert!(group_runs(group), "killed before its time");
        assert!(wait_gone(group, Duration::from_secs(5)));
        let _ = child.wait();
    }

    #[test]
    fn a_hub_that_listens_to_sigterm_ends_without_a_kill() {
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = i32::try_from(child.id()).unwrap();
        stop(group);
        assert!(wait_gone(group, Duration::from_secs(5)));
        let status = child.wait().unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(libc::SIGTERM));
    }

    #[test]
    fn a_hub_a_crashed_app_left_is_ended_at_the_next_start() {
        let dir = std::env::temp_dir().join(format!("krang-hubs-left-{}", std::process::id()));
        let mut child = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = i32::try_from(child.id()).unwrap();
        let mut hubs = Vec::new();
        leftover::update(&mut hubs, &[group]);
        leftover::note_in(&dir, HUBS, &hubs).unwrap();
        // The agents' own list is another file, and is not touched.
        assert_eq!(leftover::left_in(&dir, leftover::AGENTS), Vec::<i32>::new());
        assert_eq!(end_left(&dir), 1);
        assert!(wait_gone(group, Duration::from_secs(5)));
        let _ = child.wait();
        assert_eq!(end_left(&dir), 0, "the list is forgotten");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn no_group_of_the_app_or_the_system_is_signalled() {
        // These would be this process's own group, or every process.
        stop_within(0, Duration::from_millis(1));
        stop_within(1, Duration::from_millis(1));
        stop_within(-5, Duration::from_millis(1));
    }
}
