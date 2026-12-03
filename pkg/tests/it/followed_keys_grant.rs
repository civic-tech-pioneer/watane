//! The P16 grant's literal text and release tag (TECHNICAL 5.1, 7.2).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use watane_pkg::Grant;

#[test]
fn ac1_json_text_and_order() {
    let grant = Grant::FollowedKeys;
    assert_eq!(
        serde_json::to_string(&grant).unwrap(),
        r#"{"kind":"followed-keys"}"#
    );
    assert_eq!(
        serde_json::from_str::<Grant>(r#"{"kind":"followed-keys"}"#).unwrap(),
        grant
    );
    assert_eq!(grant.to_string(), "followed-keys");
    assert!(Grant::ClaudeCodeShell < grant);
    assert!(grant.same_authority(&grant));
}
