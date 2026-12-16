//! Every write here goes to `scripts/fake-gh`, which posts nothing.

use super::*;

/// Pull request 41 was opened by the owner, 45 by someone else.
fn draft(number: u32, verdict: Verdict) -> Draft {
    Draft {
        repo: Repo {
            owner: "cteic".into(),
            name: "demo-api".into(),
        },
        number,
        head: format!("{number:040}"),
        verdict,
        body: "Reads well. -f \"x\" @file $(id)".into(),
        notes: vec![Note {
            path: "src/import/rows.rs".into(),
            old: true,
            line: 76,
            on: String::new(),
            text: "Blank ends?".into(),
        }],
    }
}

#[test]
fn the_body_is_one_review_of_the_commit_that_was_read() {
    let json = draft(45, Verdict::RequestChanges).json();
    let read: serde_json::Value = serde_json::from_str(&json.unwrap_or_default()).unwrap();
    assert_eq!(
        read,
        serde_json::json!({
            "commit_id": format!("{:040}", 45), "event": "REQUEST_CHANGES",
            "body": "Reads well. -f \"x\" @file $(id)",
            "comments": [{"path": "src/import/rows.rs", "line": 76, "side": "LEFT", "body": "Blank ends?"}],
        })
    );
}
