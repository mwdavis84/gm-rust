use super::*;
#[tokio::test]
async fn group_previews_expand_powerups_without_loading_history() {
    let (s, server) = fixture(vec![
        (
            "groups?omit=memberships&page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[
                {"id":"1","name":"Team","messages":{"last_message_id":"20","last_message_created_at":400,
                    "preview":{"nickname":"Sam","text":"�","attachments":[{"type":"emoji","charmap":[[3,4]]}]}}},
                {"id":"2","name":"Club","messages":{"last_message_id":"21","last_message_created_at":401,
                    "preview":{"nickname":"Kai","text":"Go ☃☃!","attachments":[
                        {"type":"image"},{"type":"emoji","charmap":"invalid"},
                        {"type":"emoji","placeholder":"☃","charmap":[[1,42],[2,34]]}]}}}
            ]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
    ]);
    let chats = s.refresh_conversations().await.unwrap();
    assert_eq!(chats[0].latest.as_ref().unwrap().body, ":gm_3_4:");
    assert_eq!(
        chats[1].latest.as_ref().unwrap().body,
        "Go :gm_1_42::gm_2_34:!"
    );
    server.join().unwrap();
}

#[tokio::test]
async fn newer_local_read_marker_caps_server_counts() {
    let first = "groups?omit=memberships&page=1&per_page=50&include=unread_count";
    let next = "groups?omit=memberships&page=2&per_page=50&include=unread_count";
    let old = r#"{"response":[{"id":"1","name":"Example","last_read_message_id":"2","unread_count":14,"messages":{"count":30,"last_message_id":"20"}}]}"#;
    let new = r#"{"response":[{"id":"1","name":"Example","last_read_message_id":"2","unread_count":16,"messages":{"count":32,"last_message_id":"23"}}]}"#;
    let end = (next, 200, r#"{"response":[]}"#);
    let (s, server) = fixture(vec![
        (first, 200, old),
        end,
        (first, 200, old),
        end,
        (first, 200, new),
        end,
    ]);
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 14);
    s.mark_read("1", "20").await;
    s.mark_read("1", "11").await;
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 0);
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 2);
    server.join().unwrap();
}
#[tokio::test]
async fn dm_list_history_reply_and_confirmed_delete_use_distinct_ids() {
    let (s, server) = fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Example"}}"#,
        ),
        (
            "chats?page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"9","name":"Sam"},"last_message":{"id":"100","conversation_id":"42+9","sender_id":"9","text":"Hi","created_at":400}}]}"#,
        ),
        (
            "chats?page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
        (
            "direct_messages?other_user_id=9&limit=40",
            200,
            r#"{"response":{"direct_messages":[{"id":"100","sender_id":"9","text":"Hi","created_at":400}]}}"#,
        ),
        (
            "direct_messages?other_user_id=9&limit=1&before_id=101",
            200,
            r#"{"response":{"direct_messages":[{"id":"100","sender_id":"9","text":"Hi","created_at":400}]}}"#,
        ),
        (
            r#"POST direct_messages|{"direct_message":{"text":"OK","recipient_id":"9","attachments":[{"type":"reply","reply_id":"100","base_reply_id":"80"}]}}"#,
            201,
            r#"{"response":{"direct_message":{"id":"101","sender_id":"42","text":"OK","created_at":410,"attachments":[{"type":"reply","reply_id":"100","base_reply_id":"80"}]}}}"#,
        ),
        ("DELETE conversations/42+9/messages/101", 204, ""),
        ("DELETE conversations/9/messages/102", 403, ""),
    ]);
    s.profile().await.unwrap();
    let chat = s.directs().await.unwrap().pop().unwrap();
    assert_eq!(chat.id, "dm:9");
    assert_eq!(chat.latest.unwrap().body, "Hi");
    assert_eq!(s.history(&chat.id).await.unwrap()[0].author.id, "9");
    assert_eq!(s.quote(&chat.id, "100").await.unwrap().body, "Hi");
    let m = s
        .send(
            &chat.id,
            Draft {
                body: "OK".into(),
                reply: Some(chat_service::Reply {
                    id: "100".into(),
                    base: "80".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(m.reply.unwrap().base, "80");
    s.delete(&chat.id, &m.id).await.unwrap();
    assert!(s.delete("9", "102").await.is_err());
    assert!(s.history("dm:../../outside").await.is_err());
    server.join().unwrap()
}
#[tokio::test]
async fn activity_requires_approved_dm_and_reads_stay_local() {
    use chat_service::ChatService;
    let (s, worker) = session_fixture(vec![
        PROFILE,
        (
            "chats?page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"99"},"requires_approval":false},{"other_user":{"id":"98"},"requires_approval":true},{"other_user":{"id":"97"}},{"other_user":{"id":"96"},"requires_approval":false}]}"#,
        ),
        (
            "chats?page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"96"},"requires_approval":true}]}"#,
        ),
    ]);
    s.profile().await.unwrap();
    s.fetch_directs().await.unwrap();
    assert!(s.activity_available("dm:99"));
    s.watch_activity(vec![
        ("dm:99".into(), false),
        ("dm:98".into(), true),
        ("dm:97".into(), true),
        ("dm:96".into(), true),
    ]);
    for id in ["dm:98", "dm:97", "dm:96"] {
        assert!(!s.activity_available(id));
    }
    s.mark_read("dm:99", "123").await;
    s.mark_all_read(&[("dm:99".into(), "123".into())]).await;
    s.block_request("dm:99");
    assert!(!s.activity_available("dm:99"));
    worker.join().unwrap();
}

mod chat_pins;
mod topics;
