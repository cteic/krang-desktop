//! What a plugin's skills ask for: the `allowed-tools` line at the top of
//! each `SKILL.md`. No CLI prints it, so this reads that one file of each
//! skill, under the folder the CLI said the plugin is in.

use std::io::Read;
use std::path::{Path, PathBuf};

use super::{NAME_MOST, plain};

/// The tools a skill's `SKILL.md` asks for in its front matter, under
/// `allowed-tools`, as a comma or space separated line or a list. None
/// when the key is not there.
pub fn allowed_tools(skill: &str) -> Option<Vec<String>> {
    let mut lines = skill.lines();
    if lines.next()?.trim() != "---" {
        return None;
    }
    let matter: Vec<&str> = lines.take_while(|line| line.trim() != "---").collect();
    let at = matter
        .iter()
        .position(|line| line.starts_with("allowed-tools:"))?;
    let inline = matter[at].trim_start_matches("allowed-tools:").trim();
    let inline = inline.trim_start_matches('[').trim_end_matches(']');
    let tools: Vec<String> = if inline.is_empty() {
        let items = matter[at + 1..].iter().map_while(|line| {
            line.trim()
                .strip_prefix("- ")
                .map(|item| item.trim_matches(['"', '\'']))
        });
        items.map(str::to_string).collect()
    } else {
        split_tools(inline)
    };
    Some(
        tools
            .into_iter()
            .map(|tool| plain(&tool, NAME_MOST))
            .collect(),
    )
}

/// `Read, Bash(git add:*)` or `Read Grep`: split on commas, or on spaces
/// when there is no comma, never inside brackets.
fn split_tools(line: &str) -> Vec<String> {
    let comma = line.contains(',');
    let mut tools = Vec::new();
    let mut tool = String::new();
    let mut depth = 0usize;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        let splits = depth == 0 && if comma { c == ',' } else { c.is_whitespace() };
        if splits {
            tools.push(std::mem::take(&mut tool));
        } else {
            tool.push(c);
        }
    }
    tools.push(tool);
    let tools = tools
        .into_iter()
        .map(|tool| tool.trim().trim_matches(['"', '\'']).to_string());
    tools.filter(|tool| !tool.is_empty()).collect()
}

/// The tools each skill under `skills/` asks for, from the front matter of
/// its `SKILL.md`. These are the plugin's own files, at the path its CLI
/// printed: no CLI command prints them. Only skills that name tools are
/// kept, at most 64, each file read up to 64 KB.
pub fn grants(path: &Path) -> Vec<(String, Vec<String>)> {
    let Ok(entries) = std::fs::read_dir(path.join("skills")) else {
        return Vec::new();
    };
    let mut skills: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    skills.sort();
    let mut grants = Vec::new();
    for skill in skills.into_iter().take(64) {
        let Ok(file) = std::fs::File::open(skill.join("SKILL.md")) else {
            continue;
        };
        let mut text = String::new();
        if file.take(64 << 10).read_to_string(&mut text).is_err() {
            continue;
        }
        let name = skill
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        if let (Some(name), Some(tools)) = (name, allowed_tools(&text)) {
            grants.push((plain(&name, NAME_MOST), tools));
        }
    }
    grants
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_say_which_tools_they_ask_for() {
        let inline = "---\nname: tidy\nallowed-tools: Read, Bash(git add:*), \"Grep\"\n---\nbody";
        assert_eq!(
            allowed_tools(inline),
            Some(vec![
                String::from("Read"),
                String::from("Bash(git add:*)"),
                String::from("Grep")
            ])
        );
        let spaced = "---\nallowed-tools: Read Bash(npm run test)\n---\n";
        assert_eq!(
            allowed_tools(spaced),
            Some(vec![
                String::from("Read"),
                String::from("Bash(npm run test)")
            ])
        );
        let listed = "---\nallowed-tools:\n  - Read\n  - 'Bash'\nname: x\n---\n";
        assert_eq!(
            allowed_tools(listed),
            Some(vec![String::from("Read"), String::from("Bash")])
        );
        assert_eq!(
            allowed_tools("---\nallowed-tools: [Read, Write]\n---\n").map(|t| t.len()),
            Some(2)
        );
        assert_eq!(
            allowed_tools("---\nname: x\n---\nallowed-tools: Bash"),
            None
        );
        assert_eq!(allowed_tools("no front matter"), None);
    }

    #[test]
    fn skills_grants_are_read_from_the_folder_the_cli_named() {
        let dir = std::env::temp_dir().join(format!("krang-plugin-grants-{}", std::process::id()));
        let skill = dir.join("skills/tidy");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::create_dir_all(dir.join("skills/plain")).unwrap();
        std::fs::write(
            skill.join("SKILL.md"),
            "---\nallowed-tools: Read, Bash\n---\n",
        )
        .unwrap();
        let found = grants(&dir);
        assert_eq!(
            found,
            vec![(
                String::from("tidy"),
                vec![String::from("Read"), String::from("Bash")]
            )]
        );
        assert!(grants(&dir.join("nowhere")).is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
