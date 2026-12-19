use super::*;

#[test]
fn only_playable_voice_notes_hide_the_standalone_update_notice() {
    let notice = "You received a voice note. Please update to the latest version of GroupMe to view/respond.";
    let audio = json!({"type":"audio","url":"https://m.groupme.com/test/group/synthetic.m4a"});
    let decode = |text: &str, attachments: serde_json::Value| {
        let post: Post = serde_json::from_value(json!({
            "id":"1", "created_at":1, "text":text, "attachments":attachments
        }))
        .unwrap();
        post.message("42", &Icon::default())
    };
    for prefix in ["⚠️ ", "⚠ ", ""] {
        let m = decode(&format!("{prefix}{notice}"), json!([audio]));
        assert!(m.body.is_empty());
        assert!(m.voice_notes[0].audio.is_some());
    }
    let caption = format!("Example: {notice}");
    assert_eq!(decode(&caption, json!([audio])).body, caption);
    assert_eq!(decode(notice, json!([])).body, notice);
    assert_eq!(decode(notice, json!([{"type":"audio"}])).body, notice);
}

#[tokio::test]
async fn voice_notes_decode_in_group_and_dm_history_without_requesting_media() {
    let (s, worker) = fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Example"}}"#,
        ),
        (
            "groups/8/messages?limit=40",
            200,
            r#"{"response":{"messages":[{"id":"1","created_at":10,"text":"Listen https://m.groupme.com/test/group/synthetic.m4a","attachments":[{"type":"audio","duration":12.3,"peaks":[0,0.25,1],"url":"https://m.groupme.com/test/group/synthetic.m4a","transcript_url":"https://example.invalid/text"},{"type":"link","url":"https://example.invalid/text"}]}]}}"#,
        ),
        (
            "direct_messages?other_user_id=9&limit=40",
            200,
            r#"{"response":{"direct_messages":[{"id":"2","created_at":20,"attachments":[{"type":"audio","url":null,"peaks":"[0.5,1]"}]}]}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    let group = s.history("8").await.unwrap().pop().unwrap();
    assert_eq!(group.body, "Listen");
    assert!(group.other_attachment && group.links.is_empty() && group.media.is_none());
    let note = &group.voice_notes[0];
    assert_eq!(note.seconds, Some(13));
    assert_eq!(note.peaks, [0, 25, 100]);
    assert!(note.audio.is_some() && note.transcript_link);
    let mut dm = s.history("dm:9").await.unwrap().pop().unwrap();
    let note = &dm.voice_notes[0];
    assert!(note.audio.is_none() && !note.transcript_link);
    assert_eq!(note.seconds, None);
    assert_eq!(note.peaks, [50, 100]);
    dm.tombstone();
    assert!(dm.voice_notes.is_empty());
    worker.join().unwrap();
}
#[test]
fn voice_urls_cannot_be_reused_by_image_and_preview_paths() {
    let post:Post=serde_json::from_value(json!({
        "id":"1","created_at":5,"text":"Hello https://M.GROUPME.COM/note#play",
        "avatar_url":"https://m.groupme.com/note",
        "attachments":[
            {"type":"link","url":"https://example.invalid/","preview_url":"https://m.groupme.com/note"},
            {"type":"image","url":"https://m.groupme.com/transcript#page"},
            {"type":"audio","url":"https://m.groupme.com/note","transcript_url":"https://m.groupme.com/transcript"}
        ]
    })).unwrap();
    let m = post.message("42", &Icon::default());
    assert_eq!(m.body, "Hello");
    assert!(m.author.photo.is_none() && m.media.is_none() && m.links[0].image.is_none());
    assert_eq!(m.links[0].url, "https://example.invalid/");
}

#[test]
fn voice_notes_bound_peaks_and_tolerate_incomplete_fields() {
    let post: Post = serde_json::from_value(json!({"id":"1","created_at":1,"attachments":[
        {"type":"audio","duration":-4,"peaks":[0,-2],"url":42,"transcript_url":[]},
        {"type":"audio","peaks":vec![0.2;500],"url":"https://example.invalid/a"}
    ]}))
    .unwrap();
    let notes = post.message("42", &Icon::default()).voice_notes;
    assert!(notes[0].seconds.is_none() && notes[0].peaks.is_empty() && notes[0].audio.is_none());
    assert!(notes[1].audio.is_none() && !notes[1].transcript_link);
    assert_eq!(notes[1].peaks, vec![20; 32]);
}

#[tokio::test]
async fn voice_download_rejects_untrusted_sources_before_network() {
    let s = Session::new("fixture").unwrap();
    for url in [
        "http://m.groupme.com/a/b/x.m4a",
        "https://m.groupme.com.example.org/a/b/x.m4a",
        "https://user@m.groupme.com/a/b/x.m4a",
        "https://m.groupme.com:444/a/b/x.m4a",
        "https://m.groupme.com/a/b/x.html",
        "https://m.groupme.com/a/b/x.m4a?token=bad",
        "https://m.groupme.com/other.m4a",
    ] {
        assert_eq!(
            s.download_voice(url).await.unwrap_err(),
            "Unsupported voice note source"
        );
    }
}
