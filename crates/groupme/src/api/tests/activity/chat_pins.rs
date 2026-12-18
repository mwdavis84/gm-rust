use super::*;
#[tokio::test]
async fn account_pins_keep_unseen_and_compound_ids_and_refuse_stale_removal() {
    let initial = (
        "v4/pinned_conversations",
        200,
        r#"{"pinned_conversation_ids":["1","99","55+42"]}"#,
    );
    let newer = (
        "v4/pinned_conversations",
        200,
        r#"{"response":{"pinned_conversation_ids":["55+42","99","1"]}}"#,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        initial,
        initial,
        (
            r#"PUT v4/pinned_conversations|{"pinned_conversation_ids":["55+42","99","1"]}"#,
            200,
            "{}",
        ),
        newer,
        newer,
        newer,
        (
            r#"PUT v4/pinned_conversations|{"pinned_conversation_ids":["99","1"]}"#,
            403,
            "{}",
        ),
        newer,
        (
            "v4/pinned_conversations",
            200,
            r#"{"pinned_conversation_ids":["1","3+4"]}"#,
        ),
        (
            "v4/pinned_conversations",
            200,
            r#"{"pinned_conversation_ids":["1","1"]}"#,
        ),
        ("v4/pinned_conversations", 200, "{}"),
    ]);
    s.profile().await.unwrap();
    let old = s.chat_pins().await.unwrap();
    assert_eq!(old, ["1", "99", "dm:55"]);
    let mut order = old.clone();
    order.reverse();
    s.replace_chat_pins(&old, &order).await.unwrap();
    assert!(
        s.replace_chat_pins(&old, &[])
            .await
            .unwrap_err()
            .contains("changed")
    );
    assert!(
        s.replace_chat_pins(&order, &order[1..])
            .await
            .unwrap_err()
            .contains("declined")
    );
    assert_eq!(s.chat_pins().await.unwrap(), order);
    for _ in 0..3 {
        assert!(s.chat_pins().await.is_err())
    }
    worker.join().unwrap();
}
