//! Which programs use a folder, asked of `lsof`, so that nothing is removed
//! under one. A program counts when it runs from a file in the folder, works
//! in it, or has a file in it open, such as a build that writes there from
//! another folder. An answer that cannot be trusted is an error, never "none".

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// How a program uses a folder, the plainest reason first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Use {
    RunsFrom,
    WorksIn,
    HasOpen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub pid: u32,
    pub how: Use,
}

impl std::fmt::Display for Program {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let how = match self.how {
            Use::RunsFrom => "is running from a file inside it",
            Use::WorksIn => "is working in it",
            Use::HasOpen => "has a file open in it",
        };
        write!(f, "{} (process {}) {how}", self.name, self.pid)
    }
}

/// Where `lsof` is on macOS, and on most Linux systems.
const LSOF: [&str; 2] = ["/usr/sbin/lsof", "/usr/bin/lsof"];

/// The program that most plainly uses `folder`, or none. It lists the open
/// files of every program the person may see, which takes a few seconds.
pub fn inside(folder: &Path) -> Result<Option<Program>, String> {
    let lsof = LSOF.iter().map(Path::new).find(|path| path.is_file());
    inside_by(lsof.unwrap_or(Path::new(LSOF[0])), folder)
}

fn inside_by(lsof: &Path, folder: &Path) -> Result<Option<Program>, String> {
    let folder = std::fs::canonicalize(folder)
        .map_err(|error| format!("{} could not be read: {error}", folder.display()))?;
    let said = Command::new(lsof)
        .args(["-n", "-P", "-w", "+c", "0", "-F", "pcfn"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("lsof could not be run: {error}"))?;
    if !said.status.success() {
        return Err(String::from("lsof gave no full answer"));
    }
    let said = String::from_utf8_lossy(&said.stdout);
    // This program is one it must list, so an answer without it is no answer.
    let own = format!("p{}", std::process::id());
    if !said.lines().any(|line| line == own) {
        return Err(String::from("lsof did not list every program"));
    }
    Ok(first_inside(&said, &folder))
}

/// Reads what `lsof -F pcfn` prints: a `p` line and a `c` line for each
/// program, then an `f` line and an `n` line for each file it has open.
fn first_inside(said: &str, folder: &Path) -> Option<Program> {
    let (mut pid, mut name, mut how) = (0, String::new(), Use::HasOpen);
    let mut found: Option<Program> = None;
    for line in said.lines() {
        let Some((kind, rest)) = line.split_at_checked(1) else {
            continue;
        };
        match kind {
            "p" => pid = rest.parse().unwrap_or_default(),
            "c" => name = plain(rest),
            "f" => {
                how = match rest {
                    "txt" => Use::RunsFrom,
                    "cwd" => Use::WorksIn,
                    _ => Use::HasOpen,
                }
            }
            "n" if PathBuf::from(plain(rest)).starts_with(folder)
                && found.as_ref().is_none_or(|found| how < found.how) =>
            {
                found = Some(Program {
                    name: name.clone(),
                    pid,
                    how,
                });
            }
            _ => {}
        }
    }
    found
}

/// Undoes how `lsof` writes a character it will not print: `\x20`.
fn plain(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let code = after
            .strip_prefix(b"x")
            .filter(|_| *first == b'\\')
            .and_then(|code| std::str::from_utf8(code.get(..2)?).ok())
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        match code {
            Some(byte) => {
                bytes.push(byte);
                rest = &after[3..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::scratch;
    use super::*;
    use std::process::Child;

    /// Ends a program a test started, however the test ends.
    pub(crate) struct Running(Child);

    impl Running {
        pub(crate) fn id(&self) -> u32 {
            self.0.id()
        }
    }

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Tells the run below from one that a person asks for.
    const SLEEPS: &str = "KRANG_TEST_SLEEPS";

    /// Runs a copy of this test program kept at `file`, working in another
    /// folder. macOS ends a copy of its own programs, such as `sleep`.
    pub(crate) fn running_from(file: &Path) -> Running {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), file).unwrap();
        let mut sleep = Command::new(file);
        sleep.args(["--ignored", "--exact"]);
        sleep.arg("shell::worktree::programs::tests::sleeps_when_told");
        sleep
            .env(SLEEPS, "1")
            .current_dir("/")
            .stdout(Stdio::null());
        Running(sleep.spawn().unwrap())
    }

    #[test]
    #[ignore = "a program for the tests beside it to run"]
    fn sleeps_when_told() {
        if std::env::var_os(SLEEPS).is_some() {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }

    #[test]
    fn a_program_is_found_by_the_file_it_runs_from_and_by_where_it_works() {
        let dir = scratch("programs");
        let tree = dir.join("a tree");
        std::fs::create_dir_all(&tree).unwrap();
        assert_eq!(inside(&tree), Ok(None));
        let running = running_from(&tree.join("target/release/Demo App"));
        let found = inside(&tree).unwrap().unwrap();
        assert_eq!((found.pid, found.how), (running.id(), Use::RunsFrom));
        assert!(found.to_string().starts_with("Demo App (process "));
        drop(running);
        let mut sleep = Command::new("/bin/sleep");
        let working = Running(sleep.arg("60").current_dir(&tree).spawn().unwrap());
        let found = inside(&tree).unwrap().unwrap();
        assert_eq!((found.pid, found.how), (working.id(), Use::WorksIn));
        // A folder whose name only begins the same is another folder.
        std::fs::create_dir_all(dir.join("a")).unwrap();
        assert_eq!(inside(&dir.join("a")), Ok(None));
    }

    #[test]
    fn an_answer_that_cannot_be_trusted_is_an_error() {
        let dir = scratch("no-answer");
        for (lsof, why) in [
            ("/nonexistent/lsof", "could not be run"),
            ("/usr/bin/false", "no full answer"),
            ("/usr/bin/true", "did not list every program"),
        ] {
            let error = inside_by(Path::new(lsof), &dir).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        assert!(inside(&dir.join("gone")).is_err());
    }

    #[test]
    fn the_plainest_use_is_told_and_odd_names_are_read() {
        let said = "p7\nccargo\nf12\nn/w/t/target/debug/.cargo-lock\n\
                    p9\ncDemo\\x20App\nfcwd\nn/\nftxt\nn/w/t/target/caf\\xc3\\xa9\n";
        let found = first_inside(said, Path::new("/w/t")).unwrap();
        assert_eq!(
            found.to_string(),
            "Demo App (process 9) is running from a file inside it"
        );
        let found = first_inside(said, Path::new("/w/t/target/debug")).unwrap();
        assert_eq!((found.pid, found.how), (7, Use::HasOpen));
        assert!(first_inside(said, Path::new("/w/t/target/café")).is_some());
        assert_eq!(first_inside(said, Path::new("/w/other")), None);
    }
}
