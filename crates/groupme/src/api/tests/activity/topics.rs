use super::*;
#[tokio::test]
async fn topic_directory_validates_parent_and_routes_child_history() {
    let (svc, worker) = fixture(vec![
        (
            "groups?omit=memberships&page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"id":"1","name":"Crew","children_count":2}]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
        (
            "groups/1/subgroups?page=1&per_page=20",
            200,
            r#"{"response":[
            {"id":20,"parent_id":1,"topic":"Plans","type":"announcement","unread_count":4},
            {"id":"21","parent_id":"1","topic":"Notes","unread_count":null},
            {"id":22,"parent_id":2,"topic":"Other"},
            {"id":20,"parent_id":1,"topic":"duplicate"}
        ]}"#,
        ),
        (
            "groups/20/messages?limit=40",
            200,
            r#"{"response":{"messages":[{"id":"80","created_at":400,"text":"Topic post","sender_id":"5","name":"Kai"}]}}"#,
        ),
    ]);
    let list = svc.conversations().await.unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(list[1].name, "Crew › Plans");
    assert_eq!(list[1].unread, 4);
    assert!(
        matches!(&list[2].kind,chat_service::Kind::Topic(t) if t.access==chat_service::TopicAccess::Unknown)
    );
    assert_eq!(
        svc.history(&list[1].id).await.unwrap()[0].body,
        "Topic post"
    );
    worker.join().unwrap();
}
