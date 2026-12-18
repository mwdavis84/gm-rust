use super::*;
#[tokio::test]
async fn contact_blocks_use_own_list_and_verify_both_writes() {
    const EMPTY: (&str, u16, &str) = ("blocks?user=42", 200, r#"{"response":{"blocks":[]}}"#);
    let (s, worker) = fixture(vec![
        PROFILE,
        EMPTY,
        (
            "blocks/between?user=42&otherUser=8",
            200,
            r#"{"response":{"between":true}}"#,
        ),
        ("POST blocks?user=42&otherUser=8", 201, "{}"),
        (
            "blocks?user=42",
            200,
            r#"{"response":{"blocks":[{"user_id":"42","blocked_user_id":"8"}]}}"#,
        ),
        ("DELETE blocks?user=42&otherUser=8", 200, "{}"),
        EMPTY,
        ("POST blocks?user=42&otherUser=8", 403, ""),
        ("POST blocks?user=42&otherUser=8", 201, "{}"),
        EMPTY,
        (
            "blocks?user=42",
            200,
            r#"{"response":{"blocks":[{"user_id":"7","blocked_user_id":"8"}]}}"#,
        ),
    ]);
    assert!(s.supports_blocks());
    assert!(s.blocked_users().await.unwrap().is_empty());
    assert!(s.block_between("8").await.unwrap());
    assert!(s.set_blocked("42", true).await.is_err());
    assert!(s.set_blocked("8&user=7", true).await.is_err());
    s.set_blocked("8", true).await.unwrap();
    s.set_blocked("8", false).await.unwrap();
    assert!(s.set_blocked("8", true).await.is_err());
    assert!(s.set_blocked("8", true).await.is_err());
    assert!(s.blocked_users().await.is_err());
    worker.join().unwrap();
}
