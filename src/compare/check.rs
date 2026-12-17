//! Judging an answer against its case's checks. Text and pattern checks
//! are quick. A command check runs a shell command in a new folder that
//! holds the answer as `answer.txt`, and only when the caller says the
//! person allowed it.

use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use super::{Answer, Case, Check, Verdict};

/// The longest a command check may take before it is stopped and fails.
pub const COMMAND_LIMIT: Duration = Duration::from_secs(30);

/// The verdict on one answer: the first check that fails decides it. A
/// command that was not allowed leaves the case not run, unless another
/// check already failed.
pub fn judge(case: &Case, answer: &Answer, commands_allowed: bool) -> Verdict {
    if let Some(failed) = &answer.failed {
        return Verdict::Fail(format!("The agent did not answer: {failed}"));
    }
    if case.checks.is_empty() {
        return Verdict::NotRun(String::from("This case has no checks."));
    }
    let mut not_run = None;
    for check in &case.checks {
        match one(check, &answer.text, commands_allowed) {
            Verdict::Pass => {}
            Verdict::NotRun(why) => {
                not_run.get_or_insert(why);
            }
            other => return other,
        }
    }
    not_run.map_or(Verdict::Pass, Verdict::NotRun)
}

/// Whether the case has a check that runs a command, so judging it must
/// happen away from the window.
pub fn runs_commands(case: &Case) -> bool {
    case.checks
        .iter()
        .any(|check| matches!(check, Check::Command { .. }))
}

fn one(check: &Check, answer: &str, commands_allowed: bool) -> Verdict {
    match check {
        Check::Contains { text } => match answer.contains(text.as_str()) {
            true => Verdict::Pass,
            false => Verdict::Fail(format!("It does not contain \"{text}\".")),
        },
        Check::Pattern { pattern } => match regex::Regex::new(pattern) {
            Ok(found) if found.is_match(answer) => Verdict::Pass,
            Ok(_) => Verdict::Fail(format!("It does not match {pattern}.")),
            Err(error) => Verdict::NotRun(format!("The pattern {pattern} is not valid: {error}")),
        },
        Check::Command { .. } if !commands_allowed => Verdict::NotRun(String::from(
            "Its command was not allowed. Say yes to the set to run it.",
        )),
        Check::Command { command } => run_command(command, answer, COMMAND_LIMIT),
    }
}

/// A new, empty folder for one command.
fn fresh_folder() -> std::io::Result<PathBuf> {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let name = format!("krang-check-{}-{count}", std::process::id());
    let folder = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Runs `command` with `sh -c` in a new folder holding `answer.txt`. It
/// passes when it exits 0 within `limit`. The folder goes afterwards.
pub fn run_command(command: &str, answer: &str, limit: Duration) -> Verdict {
    let folder = match fresh_folder() {
        Ok(folder) => folder,
        Err(error) => return Verdict::NotRun(format!("No folder for the command: {error}")),
    };
    let verdict = run_in(&folder, command, answer, limit);
    let _ = std::fs::remove_dir_all(&folder);
    verdict
}

fn run_in(folder: &Path, command: &str, answer: &str, limit: Duration) -> Verdict {
    if let Err(error) = std::fs::write(folder.join("answer.txt"), answer) {
        return Verdict::NotRun(format!("answer.txt could not be written: {error}"));
    }
    let child = Command::new("/bin/sh")
        .args(["-c", command])
        .current_dir(folder)
        // A check is not a pane: it must not drive the window.
        .env_remove(crate::kd::protocol::ENV_SOCKET)
        .env_remove(crate::kd::protocol::ENV_PANE)
        .env_remove(crate::kd::protocol::ENV_TOKEN)
        .env_remove(crate::kd::protocol::ENV_CLI)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(error) => return Verdict::NotRun(format!("The command did not start: {error}")),
    };
    let group = i32::try_from(child.id()).unwrap_or_default();
    let end = Instant::now() + limit;
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Verdict::Pass,
            Ok(Some(status)) => {
                let code = status
                    .code()
                    .map_or(String::from("a signal"), |code| format!("code {code}"));
                return Verdict::Fail(format!("`{command}` exited with {code}."));
            }
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) | Err(_) => {
                crate::chat::runner::stop_group(group);
                let _ = child.kill();
                let _ = child.wait();
                return Verdict::Fail(format!(
                    "`{command}` took longer than {} s and was stopped.",
                    limit.as_secs()
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(checks: &[&str]) -> Case {
        Case {
            name: String::from("c"),
            prompt: String::from("p"),
            checks: checks
                .iter()
                .filter_map(|line| Check::parse(line).ok())
                .collect(),
        }
    }

    fn said(text: &str) -> Answer {
        Answer {
            text: String::from(text),
            ..Answer::default()
        }
    }

    #[test]
    fn text_and_pattern_checks_pass_and_fail_on_the_answer() {
        let tides = case(&["contains high water", "pattern \\b1[0-2]:\\d\\d\\b"]);
        assert_eq!(
            judge(&tides, &said("high water at 11:42"), false),
            Verdict::Pass
        );
        assert!(matches!(
            judge(&tides, &said("low water at 11:42"), false),
            Verdict::Fail(why) if why.contains("high water")
        ));
        assert!(matches!(
            judge(&tides, &said("high water at noon"), false),
            Verdict::Fail(why) if why.contains("match")
        ));
        let failed = Answer {
            failed: Some(String::from("exit 1")),
            ..said("high water at 11:42")
        };
        assert!(matches!(judge(&tides, &failed, false), Verdict::Fail(_)));
        assert!(matches!(
            judge(&case(&[]), &said("x"), false),
            Verdict::NotRun(_)
        ));
    }

    #[test]
    fn a_command_runs_only_when_allowed() {
        let marker = std::env::temp_dir().join(format!("krang-check-ran-{}", std::process::id()));
        let _ = std::fs::remove_file(&marker);
        let line = format!("command touch {}", marker.display());
        let gated = case(&[line.as_str()]);
        assert!(matches!(
            judge(&gated, &said("x"), false),
            Verdict::NotRun(_)
        ));
        assert!(!marker.exists(), "a command ran without a yes");
        assert_eq!(judge(&gated, &said("x"), true), Verdict::Pass);
        assert!(marker.exists());
        let _ = std::fs::remove_file(&marker);
        // A failing text check still fails a case whose command was not allowed.
        let both = case(&["contains y", line.as_str()]);
        assert!(matches!(judge(&both, &said("x"), false), Verdict::Fail(_)));
        assert!(!marker.exists());
    }

    #[test]
    fn a_command_sees_only_the_answer_in_a_new_folder() {
        let check = "test \"$(ls)\" = answer.txt && grep -q '^42$' answer.txt";
        assert_eq!(run_command(check, "42\n", COMMAND_LIMIT), Verdict::Pass);
        assert!(matches!(
            run_command(check, "41\n", COMMAND_LIMIT),
            Verdict::Fail(why) if why.contains("code 1")
        ));
        // Each command gets a folder of its own, gone afterwards.
        assert_eq!(
            run_command("touch left.txt", "", COMMAND_LIMIT),
            Verdict::Pass
        );
        assert_eq!(run_command(check, "42", COMMAND_LIMIT), Verdict::Pass);
    }

    #[test]
    fn a_command_that_runs_too_long_is_stopped_and_fails() {
        let began = Instant::now();
        let verdict = run_command("sleep 20", "", Duration::from_millis(300));
        assert!(matches!(verdict, Verdict::Fail(why) if why.contains("stopped")));
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
