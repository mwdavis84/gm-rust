use super::*;
#[tokio::test]
async fn former_groups_recheck_eligibility_and_confirm_active_membership() {
    use chat_service::{Eligibility as E, Rejoin};
    const LIST: (&str, u16, &str) = (
        "groups/former",
        200,
        r#"{"response":[{"id":"1","name":"Hikers"},{"id":"2","name":"Crew","membership_state":"removed","members":[{"user_id":"42","state":"exited"}]},{"id":"3","pending":true},{"id":"4","can_rejoin":false}]}"#,
    );
    const JOIN: &str = r#"POST groups/join|{"group_id":"1"}"#;
    let (s, worker) = fixture(vec![
        PROFILE,
        LIST,
        LIST,
        LIST,
        LIST,
        LIST,
        (JOIN, 202, "{}"),
        LIST,
        (JOIN, 403, ""),
        LIST,
        (JOIN, 200, "{}"),
        (
            "groups/1",
            200,
            r#"{"response":{"id":"1","members":[{"user_id":"42","state":"removed"}]}}"#,
        ),
        LIST,
        (JOIN, 200, "{}"),
        (
            "groups/1",
            200,
            r#"{"response":{"id":"1","members":[{"user_id":"42","state":"pending"}]}}"#,
        ),
        LIST,
        (JOIN, 200, "{}"),
        GROUP,
    ]);
    assert!(s.supports_former_groups());
    s.profile().await.unwrap();
    assert_eq!(s.former_groups().await.unwrap().len(), 4);
    for (id, expected) in [
        ("2", E::Removed),
        ("3", E::Pending),
        ("4", E::Unavailable),
        ("1", E::Pending),
        ("1", E::Denied),
        ("1", E::Removed),
        ("1", E::Pending),
    ] {
        assert!(matches!(s.rejoin(id).await.unwrap(),Rejoin::Inactive(state) if state==expected));
    }
    assert!(matches!(s.rejoin("1").await.unwrap(),Rejoin::Active(group) if group.id=="1"));
    worker.join().unwrap();
}
