//! Files with one JSON value on each line, which are only ever added to.
//!
//! A crash or a full disk can cut the last line short. [`append`] then
//! starts a new line first, so the next value is not glued to the half
//! one. [`read`] takes each line by itself, so a line that is cut inside a
//! letter costs that line and never the file.

use std::io::{ErrorKind, Read, Result, Seek, SeekFrom, Write};
use std::path::Path;

use serde::{Serialize, de::DeserializeOwned};

/// Adds one value to the end of a file, on a line of its own.
pub fn append<T: Serialize>(file: &Path, value: &T) -> Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut line = serde_json::to_vec(value).map_err(std::io::Error::other)?;
    line.push(b'\n');
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(file)?;
    if file.seek(SeekFrom::End(0))? > 0 {
        let mut last = [0];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            line.insert(0, b'\n');
        }
    }
    file.write_all(&line)
}

/// Each line that is not blank: its value, or the bytes that did not read.
pub fn parse<T: DeserializeOwned>(
    bytes: &[u8],
) -> impl Iterator<Item = std::result::Result<T, &[u8]>> {
    bytes
        .split(|byte| *byte == b'\n')
        .filter(|line| !line.trim_ascii().is_empty())
        .map(|line| serde_json::from_slice(line).map_err(|_| line))
}

/// The whole file. A missing file is empty. Any other failure is an error,
/// because a file that could not be read is not an empty one.
pub fn bytes(file: &Path) -> Result<Vec<u8>> {
    match std::fs::read(file) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        read => read,
    }
}

/// Every value that reads, oldest first, and how many lines did not.
pub fn read<T: DeserializeOwned>(file: &Path) -> (Vec<T>, usize) {
    let bytes = bytes(file).unwrap_or_default();
    let (mut values, mut unread) = (Vec::new(), 0);
    for line in parse(&bytes) {
        match line {
            Ok(value) => values.push(value),
            Err(_) => unread += 1,
        }
    }
    (values, unread)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torn_last_line_costs_itself_and_not_the_next_one() {
        let dir = std::env::temp_dir().join(format!("krang-jsonl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("made-up.jsonl");
        assert_eq!(read::<String>(&file), (Vec::new(), 0));
        append(&file, &"one").unwrap();
        // Cut inside a letter of two bytes.
        let torn = [std::fs::read(&file).unwrap(), b"\"caf\xc3".to_vec()].concat();
        std::fs::write(&file, torn).unwrap();
        append(&file, &"two").unwrap();
        append(&file, &"three").unwrap();
        let kept = ["one", "two", "three"].map(String::from).to_vec();
        assert_eq!(read(&file), (kept, 1));
        let lines = std::fs::read(&file).unwrap();
        assert_eq!(lines.iter().filter(|byte| **byte == b'\n').count(), 4);
        // A folder in the file's place is a failure and not an empty file.
        assert!(bytes(&dir).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
