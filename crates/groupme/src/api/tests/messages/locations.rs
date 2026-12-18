use super::*;
#[tokio::test]
async fn location_pins_round_trip_group_and_dm_without_text() {
    use chat_service::Place;
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            r#"POST groups/1/messages|{"message":{"text":"","attachments":[{"type":"location","name":"Trail","lat":"0","lng":"-82.5"}]}}"#,
            201,
            r#"{"response":{"message":{"id":"51","created_at":1,"attachments":[{"type":"location","name":"Trail","lat":0,"lng":-82.5}]}}}"#,
        ),
        (
            r#"POST direct_messages|{"direct_message":{"recipient_id":"9","text":"","attachments":[{"type":"location","name":"Trail","lat":"0","lng":"-82.5"}]}}"#,
            201,
            r#"{"response":{"direct_message":{"id":"52","created_at":1,"attachments":[{"type":"location","name":"Trail","lat":"0","lng":"-82.5"}]}}}"#,
        ),
        (
            "groups/1/messages?limit=40",
            200,
            r#"{"response":{"messages":[{"id":"53","created_at":1,"attachments":[{"type":"location","name":"Bad","lat":"NaN","lng":"181"}]}]}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    let place = Place::new("Trail", 0., -82.5).unwrap();
    for id in ["1", "dm:9"] {
        let mut sent = s
            .send(
                id,
                Draft {
                    place: Some(place.clone()),
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        assert_eq!(sent.place.as_ref(), Some(&place));
        assert!(sent.body.is_empty());
        sent.tombstone();
        assert!(sent.place.is_none());
    }
    let history = s.history("1").await.unwrap();
    assert!(history[0].place.is_none());
    assert_eq!(history[0].body, "Location unavailable");
    worker.join().unwrap();
}
