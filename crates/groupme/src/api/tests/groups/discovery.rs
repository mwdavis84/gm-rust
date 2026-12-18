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
