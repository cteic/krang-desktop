//! Running git when it changes something: a commit, or a push. Each is one
//! program with a list of arguments, never a line for a shell, and what a
//! person wrote goes in on standard input.
//!
//! It is kept apart from [`local::git`](super::local::git), which only
//! reads. Nothing a hook would feel is set here: a hook sees the same
//! environment as in a terminal, with the search path the app gives `gh`.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// The most lines of what git and the hooks printed that are kept.
const SAID_LINES: usize = 200;

/// What one run of git left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Printed {
    pub ok: bool,
    pub out: String,
    /// All that git and the hooks said, on both outputs, as plain text.
    pub said: String,
}

/// What was printed, without the codes that colour a terminal, and only its
/// last lines when there are very many: the reason is at the end.
fn plain(printed: &str) -> String {
    let mut kept = String::with_capacity(printed.len());
    let mut rest = printed.chars().peekable();
    while let Some(c) = rest.next() {
        match c {
            '\u{1b}' => {
                if rest.next_if_eq(&'[').is_some() {
                    while rest.next().is_some_and(|c| !('@'..='~').contains(&c)) {}
                }
            }
            '\r' => kept.push('\n'),
            '\t' => kept.push_str("    "),
            c if c.is_control() && c != '\n' => {}
            c => kept.push(c),
        }
    }
    let lines: Vec<&str> = kept
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    match lines.len().checked_sub(SAID_LINES).filter(|cut| *cut > 0) {
        Some(cut) => format!(
            "({cut} earlier lines are not shown)\n{}",
            lines[cut..].join("\n")
        ),
        None => lines.join("\n"),
    }
}

/// Does work that blocks off the window's thread.
pub(super) async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let done = tokio::task::spawn_blocking(work).await;
    done.map_err(|error| error.to_string())?
}

/// Runs git once in a folder. `limit` ends it when it takes longer: a
/// hook may take minutes, so a commit and a push have none.
pub(super) async fn git(
    folder: &Path,
    path: &str,
    arguments: &[String],
    input: Option<&str>,
    limit: Option<Duration>,
) -> Result<Printed, String> {
    let mut command = Command::new("git");
    command
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .env("PATH", path)
        // There is no terminal to ask on, so git fails and says why.
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(input.map_or_else(Stdio::null, |_| Stdio::piped()))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(limit.is_some());
    let mut child = command
        .spawn()
        .map_err(|error| format!("start git: {error}"))?;
    let stdin = child.stdin.take();
    let answer = async move {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            // When git stops before it reads this, its own words say why.
            let _ = stdin.write_all(input.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    let output = match limit {
        None => answer.await,
        Some(limit) => tokio::time::timeout(limit, answer)
            .await
            .map_err(|_| format!("git did not answer in {} seconds", limit.as_secs()))?,
    };
    let output = output.map_err(|error| error.to_string())?;
    let out = String::from_utf8_lossy(&output.stdout).into_owned();
    let said = plain(&format!(
        "{out}\n{}",
        String::from_utf8_lossy(&output.stderr)
    ));
    Ok(Printed {
        ok: output.status.success(),
        out,
        said,
    })
}

/// Which of these hooks the repository runs. Git runs only a file that is
/// there and may be run.
pub(super) fn hooks(folder: &Path, names: &[&str]) -> Vec<String> {
    use std::os::unix::fs::PermissionsExt;
    let asked = ["rev-parse", "--path-format=absolute", "--git-path", "hooks"];
    let Ok(dir) = super::local::git(folder, &asked) else {
        return Vec::new();
    };
    let dir = Path::new(dir.trim_end_matches('\n')).to_path_buf();
    let runs = |name: &&&str| {
        let found = std::fs::metadata(dir.join(name));
        found.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    names
        .iter()
        .filter(runs)
        .map(|name| name.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_hook_prints_is_kept_as_plain_text_with_its_end() {
        assert_eq!(
            plain("\u{1b}[31mlint failed\u{1b}[0m\r\n\n\tat rows.rs\u{7}\n"),
            "lint failed\n    at rows.rs"
        );
        let long: String = (0..250).map(|at| format!("line {at}\n")).collect();
        let kept = plain(&long);
        assert!(kept.starts_with("(50 earlier lines are not shown)\nline 50\n"));
        assert!(kept.ends_with("line 249"));
    }
}
