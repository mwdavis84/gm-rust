use super::*;
#[tokio::test]
async fn message_pins_distinguish_group_peer_and_compound_keys() {
    let (s, worker) = fixture(vec![
        ("users/me", 200, r#"{"response":{"id":"42","name":"Sam"}}"#),
        (
            "pinned/groups/8/messages/",
            200,
            r#"{"response":{"messages":[{"id":"7","name":"Kai","text":"Hidden","deleted_at":22}]}}"#,
        ),
        ("POST conversations/8/messages/7/unpin", 403, ""),
        (
            "pinned/direct_messages?other_user_id=10",
            200,
            r#"{"response":{"direct_messages":[{"id":"9","name":"Kai","text":"Ping"}]}}"#,
        ),
        ("POST conversations/10+42/messages/9/pin", 200, ""),
        ("POST conversations/10+42/messages/9/unpin", 400, ""),
    ]);
    s.profile().await.unwrap();
    let rows = s.message_pins("8").await.unwrap();
    assert!(rows[0].deleted && rows[0].text.is_empty());
    assert!(
        s.set_message_pin("8", "7", false)
            .await
            .unwrap_err()
            .contains("permission")
    );
    assert_eq!(s.message_pins("dm:10").await.unwrap()[0].text, "Ping");
    s.set_message_pin("dm:10", "9", true).await.unwrap();
    assert!(s.set_message_pin("dm:10", "9", false).await.is_err());
    assert!(s.set_message_pin("8", "../9", true).await.is_err());
    worker.join().unwrap();
}
