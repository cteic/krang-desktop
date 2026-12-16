//! Made-up records of each app under a made-up home folder.

use std::path::PathBuf;
use std::time::UNIX_EPOCH;

use super::*;

const NOON: u64 = 1_797_336_000;

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("krang-outside-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        Self(root)
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, offset: i64) -> Outside {
        let clock = Clock { now: NOON, offset };
        read(&self.0, &self.0.join("state"), clock)
    }
}

/// A prompt and its one reply, at a time on 15 December 2026.
fn claude(session: &str, reply: &str, time: &str) -> String {
    format!(
        r#"{{"type":"user","promptId":"p-{reply}","sessionId":"{session}","message":{{"content":"made up"}}}}
{{"type":"assistant","timestamp":"2026-12-{time}.000Z","sessionId":"{session}","entrypoint":"cli","message":{{"id":"{reply}","usage":{{"input_tokens":10,"cache_read_input_tokens":500,"cache_creation_input_tokens":40,"output_tokens":3}}}}}}
"#
    )
}

const CODEX: &str = r#"{"type":"session_meta","payload":{"id":"t-1","session_id":"t-1","originator":"codex-tui","source":"cli"}}
{"type":"event_msg","payload":{"type":"task_started","turn_id":"u-1"}}
{"type":"event_msg","timestamp":"2026-12-15T10:00:00.000Z","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":7},"last_token_usage":{"input_tokens":100,"cached_input_tokens":60,"output_tokens":7}},"rate_limits":{"limit_id":"codex","primary":{"used_percent":4.0,"window_minutes":300,"resets_at":1797339600}}}}
"#;
const QWEN: &str = r#"{"type":"user","promptId":"p-1","sessionId":"q-1"}
{"type":"assistant","uuid":"a-1","sessionId":"q-1","timestamp":"2026-12-15T10:00:00.000Z","usageMetadata":{"promptTokenCount":30,"candidatesTokenCount":5,"cachedContentTokenCount":0}}
"#;
const AGY: &str = r#"{"step_index":0,"type":"USER_INPUT","created_at":"2026-12-15T10:00:00Z"}
{"step_index":1,"type":"GENERIC","created_at":"2026-12-15T10:00:05Z","input_tokens":20,"cache_read_tokens":90,"output_tokens":4}
"#;

fn all_four(home: &Home) {
    home.write(
        ".claude/projects/demo/s-1.jsonl",
        &claude("s-1", "m-1", "15T10:00:00"),
    );
    home.write(".codex/sessions/2026/12/15/t-1.jsonl", CODEX);
    home.write(".qwen/projects/demo/chats/q-1.jsonl", QWEN);
    home.write(
        ".gemini/antigravity/brain/c-1/.system_generated/logs/transcript.jsonl",
        AGY,
    );
}

#[test]
fn every_app_is_read_and_a_second_read_opens_nothing() {
    let home = Home::new("all");
    all_four(&home);
    let first = home.read(0);
    let apps: Vec<(App, u64, u64, u64, u64)> = first
        .days
        .iter()
        .map(|used| (used.app, used.turns, used.input, used.read, used.output))
        .collect();
    assert_eq!(
        apps,
        [
            (App::ClaudeCode, 1, 10, 500, 3),
            (App::CodexCli, 1, 40, 60, 7),
            (App::QwenCode, 1, 30, 0, 5),
            (App::Antigravity, 1, 20, 90, 4),
        ]
    );
    assert_eq!((first.files, first.opened, first.skipped), (4, 4, 0));
    let limits = first.limits.as_ref().unwrap();
    assert_eq!((limits.agent, limits.at), (Agent::Codex, NOON - 2 * 3600));
    let second = home.read(0);
    assert_eq!(second, Outside { opened: 0, ..first });
    // Only the file that changed is opened again.
    let more = claude("s-1", "m-1", "15T10:00:00") + &claude("s-1", "m-2", "15T11:00:00");
    home.write(".claude/projects/demo/s-1.jsonl", &more);
    let third = home.read(0);
    assert_eq!((third.opened, third.days[0].turns), (1, 2));
    // A damaged cache is read past.
    home.write("state/outside-cache.json", "{");
    assert_eq!(home.read(0).days, third.days);
}

#[test]
fn the_cache_has_no_word_path_or_name_from_a_record() {
    let home = Home::new("private");
    all_four(&home);
    home.read(0);
    let cache = std::fs::read_to_string(home.0.join("state/outside-cache.json")).unwrap();
    for private in [
        "made up",
        "demo",
        "s-1",
        "m-1",
        "p-1",
        "jsonl",
        "krang-outside",
    ] {
        assert!(!cache.contains(private), "{private} is in the cache");
    }
}

#[test]
fn sessions_this_app_ran_are_left_out() {
    let home = Home::new("own");
    all_four(&home);
    let state = home.0.join("state");
    note(&state, "t-1").unwrap();
    note(&state, "t-1").unwrap();
    let chat = r#"{"id":"made-up","transcript":{"items":[],"session_id":"s-1"}}"#;
    home.write("state/chats/made-up.json", chat);
    let apps = |outside: &Outside| outside.days.iter().map(|used| used.app).collect::<Vec<_>>();
    let seen = home.read(0);
    assert_eq!(apps(&seen), [App::QwenCode, App::Antigravity]);
    assert_eq!(seen.left_out, 2);
    // Deleting the chat for good does not bring its turns back.
    std::fs::remove_file(state.join("chats/made-up.json")).unwrap();
    assert_eq!(home.read(0).left_out, 2);
    let noted = std::fs::read_to_string(state.join("own-sessions.jsonl")).unwrap();
    assert_eq!(noted.lines().count(), 2);
}

#[test]
fn a_reply_copied_to_a_second_file_counts_once() {
    let home = Home::new("copies");
    let one = claude("s-1", "m-1", "15T10:00:00");
    home.write(".claude/projects/demo/s-1.jsonl", &one);
    home.write(
        ".claude/projects/demo/s-2.jsonl",
        &(one + &claude("s-2", "m-2", "15T11:00:00")),
    );
    let used = home.read(0).days[0];
    assert_eq!((used.turns, used.input, used.output), (2, 20, 6));
}

#[test]
fn a_day_turns_over_at_local_midnight() {
    let home = Home::new("midnight");
    let late = claude("s-1", "m-1", "14T23:30:00") + &claude("s-1", "m-2", "15T00:30:00");
    home.write(".claude/projects/demo/s-1.jsonl", &late);
    let days = |offset: i64| -> Vec<(i64, u64)> {
        let outside = home.read(offset);
        outside
            .days
            .iter()
            .map(|used| (used.day - 20_802, used.turns))
            .collect()
    };
    assert_eq!(days(0), [(0, 1), (-1, 1)]);
    // One hour ahead of UTC both are on the 15th, one behind on the 14th.
    assert_eq!(days(3600), [(0, 2)]);
    assert_eq!(days(-3600), [(-1, 2)]);
    let clock = Clock {
        now: NOON,
        offset: 0,
    };
    assert_eq!(home.read(0).by_app(Span::Today, clock)[0].turns, 1);
    assert_eq!(home.read(0).by_app(Span::Week, clock)[0].turns, 2);
}

#[test]
fn damage_is_counted_and_an_old_file_is_not_opened() {
    let home = Home::new("damage");
    let one = claude("s-1", "m-1", "15T10:00:00");
    home.write(
        ".claude/projects/demo/s-1.jsonl",
        &format!("{one}{}", &one[..200]),
    );
    home.write(
        ".claude/projects/demo/old.jsonl",
        &claude("s-2", "m-2", "15T10:00:00"),
    );
    let old = home.0.join(".claude/projects/demo/old.jsonl");
    let long_ago = UNIX_EPOCH + std::time::Duration::from_secs(NOON - 40 * DAY);
    std::fs::File::options()
        .write(true)
        .open(old)
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    let outside = home.read(0);
    assert_eq!((outside.files, outside.days[0].turns), (1, 1));
    assert_eq!(outside.skipped, 1);
    // No records at all is an empty answer.
    assert!(Home::new("nothing").read(0).days.is_empty());
}
