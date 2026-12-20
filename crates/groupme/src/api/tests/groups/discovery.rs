use super::*;
#[tokio::test]
async fn discovery_filters_duplicates_pages_and_preview_questions() {
    use chat_service::{Directory, DiscoveryQuery};
    let (s, worker) = fixture(vec![
        (
            "v1/search?per_page=20&from=0&query=art+club",
            200,
            r#"{"directories":[{"id":"4","name":"Art"}],"popular":[{"id":"4","name":"Art"},{"id":"8","name":"Photography","pending":true}]}"#,
        ),
        (
            "v1/search/popular?per_page=20&from=20",
            200,
            r#"{"popular":[]}"#,
        ),
        (
            "v1/search/trending?per_page=20&from=0",
            200,
            r#"{"trending":[]}"#,
        ),
        (
            "v1/search?per_page=20&from=0&lattitude=35.5&longitude=-82.5",
            403,
            "",
        ),
        (
            "groups/4/preview",
            200,
            r#"{"response":{"id":"4","requires_approval":true,"join_question":{"text":"Why?"}}}"#,
        ),
        NONE,
    ]);
    let rows = s
        .discover(DiscoveryQuery {
            keyword: "art club".into(),
            ..Default::default()
        })
        .await
        .unwrap()
        .groups;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].category, "Campus");
    assert!(rows[1].pending);
    for (directory, offset) in [(Directory::Popular, 20), (Directory::Trending, 0)] {
        assert!(
            s.discover(DiscoveryQuery {
                directory,
                offset,
                point: Some((0., 0.)),
                ..Default::default()
            })
            .await
            .unwrap()
            .groups
            .is_empty()
        );
    }
    for point in [None, Some((f64::NAN, 0.)), Some((35.5, -82.5))] {
        assert!(
            s.discover(DiscoveryQuery {
                directory: Directory::Nearby,
                point,
                ..Default::default()
            })
            .await
            .is_err()
        );
    }
    let group = s.discovery_preview("4").await.unwrap();
    assert!(group.approval);
    assert_eq!(group.question.as_deref(), Some("Why?"));
    worker.join().unwrap();
}

const NONE: (&str, u16, &str) = ("memberships/states", 200, r#"{"response":[]}"#);
const WAITING: (&str, u16, &str) = (
    "memberships/states",
    200,
    r#"{"response":[{"group_id":4,"state":"requestor_pending","group_name":"Art"},{"group_id":"4","state":"pending"},{"group_id":"5","state":"active"}]}"#,
);
const PREVIEW: (&str, u16, &str) = (
    "groups/4/preview/fixture",
    200,
    r#"{"response":{"group":{"id":"4","name":"Art","show_join_question":true,"join_question":{"text":"Why?"},"directory_id":"9"}}}"#,
);

#[tokio::test]
async fn invitation_answer_pending_and_revoke_are_verified() {
    let (s, worker) = fixture(vec![
        PREVIEW,
        NONE,
        PREVIEW,
        NONE,
        (
            r#"POST groups/4/join|{"answer":{"response":"To paint"},"share_token":"fixture","directory_id":"9"}"#,
            201,
            "{}",
        ),
        WAITING,
        WAITING,
        WAITING,
        ("DELETE groups/4/revoke_join", 204, ""),
        NONE,
        NONE,
    ]);
    assert!(s.invitation_preview("4", "../bad").await.is_err());
    let g = s.invitation_preview("4", "fixture").await.unwrap();
    assert_eq!(
        s.request_join(&g, Some("fixture"), " To paint ")
            .await
            .unwrap(),
        chat_service::JoinStatus::Pending
    );
    let list = s.my_join_requests().await.unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].pending);
    assert_eq!(list[0].name, "Art");
    s.cancel_join("4").await.unwrap();
    assert!(s.cancel_join("4").await.is_err());
    worker.join().unwrap();
}

#[tokio::test]
async fn question_changes_and_verification_failures_do_not_retry() {
    let (s, worker) = fixture(vec![
        PREVIEW,
        NONE,
        PREVIEW,
        PREVIEW,
        PREVIEW,
        NONE,
        (
            r#"POST groups/4/join|{"answer":{"response":"Art"},"share_token":"fixture","directory_id":"9"}"#,
            403,
            "{}",
        ),
    ]);
    let mut g = s.invitation_preview("4", "fixture").await.unwrap();
    assert!(s.request_join(&g, Some("fixture"), "  ").await.is_err());
    g.question = Some("Old question".into());
    assert!(s.request_join(&g, Some("fixture"), "Art").await.is_err());
    g.question = Some("Why?".into());
    assert!(
        s.request_join(&g, Some("fixture"), "Art")
            .await
            .unwrap_err()
            .contains("verification")
    );
    worker.join().unwrap();
}

#[tokio::test]
async fn admin_decisions_use_current_membership_ids_and_read_back() {
    use chat_service::GroupChange::Decide;
    let pending = (
        "groups/1/pending_memberships",
        200,
        r#"{"response":[{"id":"700","user_id":"88","nickname":"Sal","reason":{"answer":{"response":"Art"}}},{"id":"701","user_id":"89","nickname":"Jay"}]}"#,
    );
    let empty = ("groups/1/pending_memberships", 200, r#"{"response":[]}"#);
    let (s, worker) = fixture(vec![
        PROFILE,
        GROUP,
        pending,
        ORDINARY,
        GROUP,
        empty,
        GROUP,
        pending,
        (
            r#"POST groups/1/members/700/approval|{"approval":true}"#,
            200,
            "{}",
        ),
        empty,
        GROUP,
        pending,
        (
            r#"POST groups/1/members/approvals|{"approval":"deny","membership_ids":["700","701"]}"#,
            200,
            r#"{"response":{"guid":"abc-1"}}"#,
        ),
        (
            "groups/1/members/approvals/abc-1",
            200,
            r#"{"response":{"state":"completed"}}"#,
        ),
        empty,
    ]);
    s.profile().await.unwrap();
    assert!(s.supports_join_decisions());
    let requests = s.join_requests("1").await.unwrap();
    assert_eq!(requests[0].answer.as_deref(), Some("Art"));
    let one = || Decide {
        requests: vec![requests[0].clone()],
        approve: true,
    };
    assert!(s.change_group("1", one()).await.is_err());
    assert!(s.change_group("1", one()).await.is_err());
    s.change_group("1", one()).await.unwrap();
    s.change_group(
        "1",
        Decide {
            requests,
            approve: false,
        },
    )
    .await
    .unwrap();
    worker.join().unwrap();
}

#[tokio::test]
async fn opening_a_group_clears_the_join_question() {
    let restricted = (
        "groups/1",
        200,
        r#"{"response":{"requires_approval":true,"show_join_question":true,"join_question":{"text":"Why?"},"members":[{"user_id":"42","roles":["admin"]}]}}"#,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        restricted,
        restricted,
        (
            r#"POST groups/1/update|{"requires_approval":false,"show_join_question":false,"join_question":null}"#,
            200,
            "{}",
        ),
        (
            "groups/1",
            200,
            r#"{"response":{"requires_approval":false,"show_join_question":false,"members":[{"user_id":"42","roles":["admin"]}]}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    let before = s.group_info("1").await.unwrap().admission;
    let mut after = before.clone();
    after.approval = Some(false);
    after.ask = Some(false);
    after.question.clear();
    s.change_group("1", chat_service::GroupChange::Admission { before, after })
        .await
        .unwrap();
    worker.join().unwrap();
}

#[tokio::test]
async fn account_summary_uses_one_read_and_rejects_unknown_shapes() {
    let (s, worker) = fixture(vec![
        (
            "groups/pending_memberships",
            200,
            r#"{"response":[{"group_id":"12","count":2},{"group_id":13,"pending_memberships_count":4},{"group_id":14,"count":0}]}"#,
        ),
        (
            "groups/pending_memberships",
            200,
            r#"{"response":{"pending_memberships":{"12":3}}}"#,
        ),
        (
            "groups/pending_memberships",
            200,
            r#"{"response":[{"group_id":"12","state":"requestor_pending"}]}"#,
        ),
    ]);
    assert_eq!(
        s.join_request_counts().await.unwrap(),
        [("12".into(), 2), ("13".into(), 4)]
    );
    assert_eq!(s.join_request_counts().await.unwrap(), [("12".into(), 3)]);
    assert!(s.join_request_counts().await.is_err());
    worker.join().unwrap();
}
