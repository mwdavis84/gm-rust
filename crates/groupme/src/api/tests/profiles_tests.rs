use super::*;
#[tokio::test]
async fn optional_profile_fields_respect_visibility_and_link_boundaries() {
    let (s, worker) = fixture(vec![
        PROFILE,
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","bio":"Hello","interests":[101,"Hiking"],"tags":["Local"],"song_url":"https://open.spotify.com/track/1234567890123456789012?si=test"}}"#,
        ),
        (
            "v2/users/8?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"8","directories":[{"name":"College"}],"photo_urls":["https://i.groupme.com/photo","https://i.groupme.com.evil.invalid/bad"]},"major_codes":[123],"graduation_year":2027,"shared_groups":[{"group_id":"4","group_name":"Friends"}]}}"#,
        ),
        (
            "v2/users/9?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"9"}}}"#,
        ),
        (
            "v2/users/10?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"10","bio":"private","hidden_fields":["bio"],"school":"hidden","campus_profile_visibility":"hidden"},"song_url":"https://open.spotify.com.evil.invalid/track/1234567890123456789012"}}"#,
        ),
        (
            "v2/users/11?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"11","profile_visibility":"private","bio":"private","photo_urls":["https://i.groupme.com/private"]}}}"#,
        ),
        (
            "v2/users/13?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"13","hidden_fields":["major","school"]},"major_codes":[123],"directories":[{"name":"Private"}]}}"#,
        ),
        (
            "v2/users/14?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"14","campus_profile_visibility":"visible","school":"Secret"},"campus_profile_visibility":"hidden"}}"#,
        ),
        (
            "v2/users/15?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"15"},"user_id":"16","bio":"Incorrect"}}"#,
        ),
        (
            "v2/users/12?include_shared_groups=true",
            200,
            r#"{"response":{"user":{"id":"11"}}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    let me = s.profile_details("42").await.unwrap();
    assert_eq!(me.bio.as_deref(), Some("Hello"));
    assert_eq!(me.tags, ["Local"]);
    assert_eq!(me.interests, ["Interest code 101", "Hiking"]);
    assert_eq!(
        me.song_link().as_deref(),
        Some("https://open.spotify.com/track/1234567890123456789012")
    );
    let full = s.profile_details("8").await.unwrap();
    assert_eq!(full.photos.len(), 1);
    assert_eq!(full.schools, ["College"]);
    assert_eq!(full.majors, ["Major code 123"]);
    assert_eq!(full.graduation.as_deref(), Some("2027"));
    assert_eq!(full.groups.unwrap()[0].id, "4");
    for uid in ["9", "10", "11"] {
        let p = s.profile_details(uid).await.unwrap();
        assert!(
            p.bio.is_none()
                && p.photos.is_empty()
                && p.schools.is_empty()
                && p.song_link().is_none()
        );
    }
    for id in ["13", "14"] {
        let p = s.profile_details(id).await.unwrap();
        assert!(p.majors.is_empty() && p.schools.is_empty());
    }
    assert!(s.profile_details("15").await.is_err());
    assert!(s.profile_details("12").await.is_err());
    worker.join().unwrap();
}
