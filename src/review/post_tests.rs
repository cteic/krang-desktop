//! Every write here goes to `scripts/fake-gh`, which posts nothing.

use std::path::PathBuf;

use super::*;

fn fake() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/fake-gh")
}

fn path() -> String {
    std::env::var("PATH").unwrap_or_default()
}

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
            label: Default::default(),
        }],
    }
}

async fn looked(draft: Draft) -> Result<Preview, String> {
    look(&fake(), &path(), draft).await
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

#[tokio::test]
async fn it_is_shown_with_who_posts_it_and_then_sent_once() {
    let preview = looked(draft(45, Verdict::Approve)).await;
    let preview = preview.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(preview.viewer(), "demo-owner");
    assert_eq!(preview.draft().verdict, Verdict::Approve);
    assert_eq!(
        send(&fake(), &path(), &preview).await.as_deref(),
        Ok("https://github.com/cteic/demo-api/pull/45#pullrequestreview-1")
    );
}

#[tokio::test]
async fn an_author_may_only_comment_on_their_own() {
    assert_eq!(Verdict::offered(true), [Verdict::Comment]);
    for verdict in [Verdict::Approve, Verdict::RequestChanges] {
        let refused = looked(draft(41, verdict)).await;
        assert!(refused.is_err_and(|why| why.contains("only a comment")));
    }
    assert!(looked(draft(41, Verdict::Comment)).await.is_ok());
}

#[tokio::test]
async fn a_moved_a_closed_and_an_unnamed_one_are_not_shown() {
    for (number, why) in [(42, "newer commits"), (44, "not open any more")] {
        let refused = looked(draft(number, Verdict::Comment)).await;
        assert!(
            refused.as_ref().is_err_and(|said| said.contains(why)),
            "{refused:?}"
        );
    }
    let mut wordless = draft(45, Verdict::Comment);
    wordless.body = "  ".into();
    assert!(
        looked(wordless)
            .await
            .is_err_and(|why| why.starts_with("Write"))
    );
    let mut outside = draft(45, Verdict::Comment);
    outside.repo.owner = "acme-labs".into();
    let refused = looked(outside).await;
    assert_eq!(
        refused,
        Err("acme-labs/demo-api is outside the allowed namespaces".into())
    );
}

#[tokio::test]
async fn nothing_is_posted_when_what_was_shown_is_no_longer_true() {
    let preview = looked(draft(45, Verdict::Comment)).await;
    let mut preview = preview.unwrap_or_else(|error| panic!("{error}"));
    preview.standing.viewer = "demo-other".into();
    let sent = send(&fake(), &path(), &preview).await;
    assert!(matches!(sent, Err(Failed::Not(why)) if why.contains("Nothing was posted")));
}

#[tokio::test]
async fn what_github_says_no_to_is_the_error_and_a_test_cannot_post() {
    let preview = looked(draft(46, Verdict::Comment)).await;
    let preview = preview.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        send(&fake(), &path(), &preview).await,
        Err(Failed::Not(
            "Unprocessable Entity: Line could not be resolved".into()
        ))
    );
    let real = send(Path::new("/opt/demo/bin/gh"), &path(), &preview).await;
    assert_eq!(real, Err(Failed::Not("a test never posts".into())));
}
