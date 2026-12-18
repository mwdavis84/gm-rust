use super::*;
#[tokio::test]
async fn invitation_reads_existing_url_without_creating_one() {
    let (s, worker) = fixture(vec![
        (
            "groups/1",
            200,
            r#"{"response":{"members":[],"share_url":"https://groupme.com/join_group/1/fixture"}}"#,
        ),
        (
            "groups/1",
            200,
            r#"{"response":{"members":[],"share_enabled":false,"share_url":"https://groupme.com/join_group/1/disabled"}}"#,
        ),
        ("groups/1", 404, ""),
    ]);
    assert!(s.group_info("1").await.unwrap().share_url.is_some());
    assert!(s.group_info("1").await.unwrap().share_url.is_none());
    assert!(s.group_info("1").await.is_err());
    worker.join().unwrap();
}
