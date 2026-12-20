use super::*;
#[tokio::test]
async fn moderation_distinguishes_admin_sender_and_disabled_deletion() {
    let (s, server) = fixture(vec![
        PROFILE,
        (
            "groups/1",
            200,
            r#"{"response":{"message_deletion_mode":["admin"],"members":[{"id":"500","user_id":"42","roles":["admin"]},{"id":"501","user_id":"44"}]}}"#,
        ),
        ("DELETE conversations/1/messages/72", 204, ""),
        (
            "groups/1",
            200,
            r#"{"response":{"message_deletion_mode":["sender"],"members":[{"id":"500","user_id":"42","roles":["owner"]}]}}"#,
        ),
        (
            "groups/1",
            200,
            r#"{"response":{"message_deletion_mode":[],"members":[{"id":"500","user_id":"42","roles":["owner"]}]}}"#,
        ),
        GROUP,
    ]);
    s.profile().await.unwrap();
    let g = s.group_info("1").await.unwrap();
    assert!(g.allows_deletion("42", "44") && g.allows_deletion("42", "42"));
    assert!(!g.allows_deletion("44", "44"));
    s.delete("1", "72").await.unwrap();
    let g = s.group_info("1").await.unwrap();
    assert!(g.allows_deletion("42", "42") && !g.allows_deletion("42", "44"));
    let g = s.group_info("1").await.unwrap();
    assert!(!g.allows_deletion("42", "42") && !g.allows_deletion("42", "44"));
    assert!(!s.group_info("1").await.unwrap().allows_deletion("42", "44"));
    server.join().unwrap()
}

#[tokio::test]
async fn group_changes_check_roles_and_use_membership_ids() {
    use chat_service::{GroupChange as C, MemberAction as A, Status};
    let (s, server) = fixture(vec![
        PROFILE,
        GROUP,
        GROUP,
        (
            "POST groups/1/members/501/update|{\"role\":\"admin\"}",
            200,
            "{}",
        ),
        GROUP,
        (
            "POST groups/1/members/502/update|{\"role\":\"user\"}",
            200,
            "{}",
        ),
        GROUP,
        ("POST groups/1/members/501/remove", 200, ""),
        PAST,
        GROUP,
        PAST,
        ("POST v2/groups/1/memberships/880/destroy", 200, "{}"),
        GROUP,
        (
            r#"POST groups/change_owners|{"requests":[{"group_id":"1","owner_id":"44"}]}"#,
            200,
            r#"{"response":{"results":[{"group_id":"1","owner_id":"44","status":"403"}]}}"#,
        ),
        GROUP,
        ("POST groups/1/destroy", 204, ""),
        ORDINARY,
        ORDINARY,
        ORDINARY,
        ("POST v2/groups/1/memberships/500/destroy", 200, "{}"),
    ]);
    s.profile().await.unwrap();
    let g = s.group_info("1").await.unwrap();
    let target = g.find("44").unwrap().clone();
    assert!(g.owner("42") && !g.open);
    s.change_group("1", C::Member(A::Promote, target.clone()))
        .await
        .unwrap();
    s.change_group("1", C::Member(A::Demote, g.find("46").unwrap().clone()))
        .await
        .unwrap();
    s.change_group("1", C::Member(A::Remove, target.clone()))
        .await
        .unwrap();
    let past = s.former("1").await.unwrap();
    assert_eq!(past[1].status, Status::Banned);
    s.change_group("1", C::Member(A::Ban, past[0].clone()))
        .await
        .unwrap();
    assert!(
        s.change_group("1", C::Member(A::Transfer, target.clone()))
            .await
            .is_err()
    );
    s.change_group("1", C::Delete).await.unwrap();
    assert!(s.change_group("1", C::Delete).await.is_err());
    assert!(
        s.change_group("1", C::Member(A::Promote, target))
            .await
            .is_err()
    );
    s.change_group("1", C::Leave).await.unwrap();
    server.join().unwrap()
}

#[tokio::test]
async fn admission_patches_one_dimension_and_verifies_readback() {
    use chat_service::GroupChange::Admission;
    let hidden = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"hidden","max_members":500,"locations":[{"locality":"Asheville"}],"group_category":"Outdoors","requires_approval":false,"show_join_question":false,"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let visible = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"searchable","requires_approval":false,"show_join_question":false,"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let approval = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"searchable","requires_approval":true,"show_join_question":true,"join_question":{"text":"Why?"},"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        hidden,
        hidden,
        (
            r#"POST groups/1/update|{"visibility":"searchable"}"#,
            200,
            "{}",
        ),
        visible,
        visible,
        (
            r#"POST groups/1/update|{"requires_approval":true,"show_join_question":true,"join_question":{"type":"join_reason/questions/text","text":"Why?"}}"#,
            200,
            "{}",
        ),
        approval,
        approval,
        (r#"POST groups/1/update|{"visibility":"hidden"}"#, 403, "{}"),
        approval,
        (
            "groups/1/pending_memberships",
            200,
            r#"{"response":{"pending_memberships":[{"id":"502","user":{"id":"47","name":"Kai"},"join_reason":{"answer":{"response":"Hiking"}},"mutual_groups_count":2}]}}"#,
        ),
        ORDINARY,
    ]);
    s.profile().await.unwrap();
    let g = s.group_info("1").await.unwrap();
    assert_eq!(g.locations, ["Asheville"]);
    assert_eq!(g.limit, Some(500));
    assert_eq!(g.category.as_deref(), Some("Outdoors"));
    let mut public = g.admission.clone();
    public.searchable = Some(true);
    s.change_group(
        "1",
        Admission {
            before: g.admission,
            after: public.clone(),
        },
    )
    .await
    .unwrap();
    let mut restricted = public.clone();
    restricted.approval = Some(true);
    restricted.ask = Some(true);
    restricted.question = "Why?".into();
    s.change_group(
        "1",
        Admission {
            before: public,
            after: restricted.clone(),
        },
    )
    .await
    .unwrap();
    let mut private = restricted.clone();
    private.searchable = Some(false);
    assert!(
        s.change_group(
            "1",
            Admission {
                before: restricted,
                after: private
            }
        )
        .await
        .unwrap_err()
        .contains("403")
    );
    let list = s.join_requests("1").await.unwrap();
    assert_eq!(list[0].answer.as_deref(), Some("Hiking"));
    assert_eq!(list[0].mutuals, Some(2));
    assert!(s.join_requests("1").await.is_err());
    worker.join().unwrap();
}

#[tokio::test]
async fn group_pictures_settings_and_personal_profile_are_distinct() {
    use chat_service::GroupChange as C;
    let photo = (
        "POST pictures",
        200,
        r#"{"payload":{"picture_url":"https://i.groupme.com/pic"}}"#,
    );
    let (s, server) = fixture(vec![
        PROFILE,
        GROUP,
        photo,
        (
            r#"POST groups/1/update|{"name":"Hike","description":"Sunrise","image_url":"https://i.groupme.com/pic"}"#,
            200,
            "{}",
        ),
        ORDINARY,
        photo,
        (
            r#"POST groups/1/memberships/update|{"membership":{"nickname":"Trail","avatar_url":"https://i.groupme.com/pic"}}"#,
            200,
            "{}",
        ),
    ]);
    s.profile().await.unwrap();
    s.change_group(
        "1",
        C::Details {
            name: Some("Hike".into()),
            topic: Some("Sunrise".into()),
            avatar: Some(Bytes::from_static(b"GIF89a")),
        },
    )
    .await
    .unwrap();
    s.change_group(
        "1",
        C::Personal {
            nickname: Some("Trail".into()),
            avatar: Some(Bytes::from_static(b"GIF89a")),
        },
    )
    .await
    .unwrap();
    server.join().unwrap()
}
#[tokio::test]
async fn relationships_page_and_add_status_are_verified() {
    use chat_service::GroupChange as C;
    let add = r#"POST groups/1/members/add|{"members":[{"user_id":"61","nickname":"Amy"},{"user_id":"62","nickname":"Bo"}]}"#;
    let (s, server) = fixture(vec![
        PROFILE,
        (
            "v4/relationships",
            200,
            r#"[{"user_id":"62","name":"Bo","created_at_iso8601":"abc"}]"#,
        ),
        (
            "v4/relationships?since=abc",
            200,
            r#"[{"user_id":"62","name":"Bo"},{"user_id":"68","name":"Blocked","blocked":true},{"user_id":"61","name":"Amy","created_at_iso8601":"xyz"}]"#,
        ),
        ("v4/relationships?since=xyz", 200, "[]"),
        GROUP,
        (add, 202, r#"{"response":{"results_id":"job"}}"#),
        ("groups/1/members/results/job", 503, ""),
        (
            "groups/1/members/results/job",
            200,
            r#"{"response":{"members":[{"user_id":"61"},{"user_id":"62"}]}}"#,
        ),
        GROUP,
        (add, 403, ""),
    ]);
    s.profile().await.unwrap();
    let contacts = s.contacts().await.unwrap();
    assert_eq!(contacts.len(), 2);
    s.change_group("1", C::Add(contacts.clone())).await.unwrap();
    assert!(
        s.change_group("1", C::Add(contacts))
            .await
            .unwrap_err()
            .contains("verification")
    );
    server.join().unwrap()
}

mod discovery;

fn named(name: &str) -> chat_service::NewGroup {
    chat_service::NewGroup {
        name: name.into(),
        ..Default::default()
    }
}

#[tokio::test]
async fn create_group_posts_only_name_and_disabled_sharing_then_verifies_owner() {
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            r#"POST groups|{"name":"Weekend hikers","share":false}"#,
            201,
            r#"{"meta":{"code":201},"response":{"id":"17"}}"#,
        ),
        (
            "groups/17",
            200,
            r#"{"response":{"id":"17","name":"Weekend hikers","creator_user_id":"42","members":[{"user_id":"42","nickname":"Test","id":"184"}],"share_url":null}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    assert!(s.supports_group_creation());
    for name in [" ", "two\nlines", &"a".repeat(141)] {
        assert!(s.create_group(named(name)).await.is_err());
    }
    let created = s.create_group(named("  Weekend hikers ")).await.unwrap();
    assert_eq!(created.id, "17");
    assert!(created.info.owner("42"));
    assert_eq!(created.info.members.len(), 1);
    assert!(created.info.share_url.is_none());
    assert!(created.conversation().latest.is_none());
    worker.join().unwrap();
}

#[tokio::test]
async fn creation_does_not_retry_or_accept_an_unverified_group() {
    const POST: &str = r#"POST groups|{"name":"Hikers","share":false}"#;
    let (s, worker) = fixture(vec![
        PROFILE,
        (POST, 403, "{}"),
        (POST, 201, r#"{"response":{}}"#),
        (POST, 201, r#"{"response":{"id":"1"}}"#),
        ORDINARY,
        (POST, 201, r#"{"response":{"id":"1"}}"#),
        GROUP,
    ]);
    s.profile().await.unwrap();
    assert!(matches!(s.create_group(named("Hikers")).await, Err(e) if e.contains("403")));
    for _ in 0..3 {
        assert!(matches!(s.create_group(named("Hikers")).await, Err(e) if e.contains("Refresh")));
    }
    worker.join().unwrap();
}

#[tokio::test]
async fn creation_uploads_picture_then_verifies_rules_before_listing_in_discover() {
    const HIDDEN: &str = r#"{"response":{"id":"17","name":"Hikers","creator_user_id":"42","members":[{"user_id":"42","nickname":"Test","id":"184"}],"type":"private","visibility":"hidden","requires_approval":true,"show_join_question":true,"join_question":{"text":"Why?"},"description":"Weekends","image_url":"https://i.groupme.com/pic"}}"#;
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            "POST pictures",
            200,
            r#"{"payload":{"picture_url":"https://i.groupme.com/pic"}}"#,
        ),
        (
            r#"POST groups|{"name":"Hikers","share":false,"description":"Weekends","image_url":"https://i.groupme.com/pic"}"#,
            201,
            r#"{"response":{"id":"17"}}"#,
        ),
        ("groups/17", 200, HIDDEN),
        (
            r#"POST groups/17/update|{"group_type":"private","visibility":"hidden","requires_approval":true,"show_join_question":true,"join_question":{"type":"join_reason/questions/text","text":"Why?"}}"#,
            200,
            "{}",
        ),
        ("groups/17", 200, HIDDEN),
        (
            r#"POST groups/17/update|{"visibility":"searchable"}"#,
            200,
            "{}",
        ),
        (
            "groups/17",
            200,
            r#"{"response":{"id":"17","name":"Hikers","creator_user_id":"42","members":[{"user_id":"42","nickname":"Test","id":"184"}],"type":"private","visibility":"searchable","requires_approval":true,"show_join_question":true,"join_question":{"text":"Why?"},"description":"Weekends","image_url":"https://i.groupme.com/pic"}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    let mut draft = named("Hikers");
    draft.avatar = Some(Bytes::from_static(b"GIF89a"));
    draft.topic = "x".repeat(256);
    assert!(s.create_group(draft.clone()).await.is_err());
    draft.topic = " Weekends ".into();
    draft.access = Some(chat_service::GroupAccess {
        open: true,
        searchable: true,
        approval: true,
        question: "Why?".into(),
    });
    let created = s.create_group(draft).await.unwrap();
    assert!(created.warning.is_none());
    assert!(created.info.open);
    assert_eq!(created.info.admission.searchable, Some(true));
    assert_eq!(
        created.info.photo.as_deref(),
        Some("https://i.groupme.com/pic")
    );
    worker.join().unwrap();
}

#[tokio::test]
async fn rejected_access_returns_existing_group_and_does_not_publish_or_repeat_creation() {
    const ROW: (&str, u16, &str) = (
        "groups/17",
        200,
        r#"{"response":{"id":"17","name":"Hikers","creator_user_id":"42","members":[{"user_id":"42","nickname":"Test","id":"184"}],"type":"private","visibility":"hidden","requires_approval":false}}"#,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            r#"POST groups|{"name":"Hikers","share":false}"#,
            201,
            r#"{"response":{"id":"17"}}"#,
        ),
        ROW,
        (
            r#"POST groups/17/update|{"group_type":"closed","visibility":"hidden","requires_approval":true,"show_join_question":false}"#,
            403,
            "{}",
        ),
        ROW,
    ]);
    s.profile().await.unwrap();
    let mut draft = named("Hikers");
    draft.access = Some(chat_service::GroupAccess {
        searchable: true,
        approval: true,
        ..Default::default()
    });
    let created = s.create_group(draft).await.unwrap();
    assert_eq!(created.id, "17");
    assert_eq!(created.info.admission.searchable, Some(false));
    assert!(created.warning.unwrap().contains("403"));
    worker.join().unwrap();
}
