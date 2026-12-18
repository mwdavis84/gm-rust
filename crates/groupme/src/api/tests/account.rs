use super::*;
#[tokio::test]
async fn account_profile_updates_only_changed_fields_and_preserves_last_confirmed_user() {
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            r#"POST users/update|{"name":"Jamie Morgan"}"#,
            200,
            r#"{"response":{"id":"42","name":"Jamie Morgan"}}"#,
        ),
        (
            "POST pictures",
            200,
            r#"{"payload":{"picture_url":"https://i.groupme.com/pic"}}"#,
        ),
        (
            r#"POST users/update|{"avatar_url":"https://i.groupme.com/pic"}"#,
            200,
            r#"{"response":{"id":"42","name":"Jamie Morgan","image_url":"https://i.groupme.com/pic.avatar"}}"#,
        ),
        (r#"POST users/update|{"name":"Other Name"}"#, 403, ""),
        (
            r#"POST users/update|{"name":"Other Name"}"#,
            200,
            r#"{"response":{"id":"99","name":"Wrong Account"}}"#,
        ),
    ]);
    let old = s.profile().await.unwrap();
    assert!(s.update_profile(Some("Single".into()), None).await.is_err());
    assert_eq!(s.profile().await.unwrap(), old);
    let named = s
        .update_profile(Some("Jamie Morgan".into()), None)
        .await
        .unwrap();
    assert_eq!(named.name, "Jamie Morgan");
    assert_eq!(s.profile().await.unwrap(), named);
    let saved = s
        .update_profile(None, Some(Bytes::from_static(b"GIF89a")))
        .await
        .unwrap();
    assert_eq!(saved.photo.as_deref(), Some("https://i.groupme.com/pic"));
    for _ in 0..2 {
        assert!(
            s.update_profile(Some("Other Name".into()), None)
                .await
                .is_err()
        );
        assert_eq!(s.profile().await.unwrap(), saved);
    }
    worker.join().unwrap();
}

mod contact_safety;
