use super::*;
#[test]
fn thumbnails_use_physical_pixels_and_preserve_animated_sources() {
    let url = "https://i.groupme.com/1200x800.jpeg.id";
    assert_eq!(variant(url, Some(60)), format!("{url}.avatar"));
    assert_eq!(variant(url, Some(61)), format!("{url}.preview"));
    assert_eq!(variant(url, None), format!("{url}.large"));
    let gif = "https://i.groupme.com/200x200.gif.id";
    assert_eq!(variant(gif, Some(40)), variant(gif, None));
}
#[tokio::test]
async fn reject_untrusted_image_hosts() {
    let session = Session::new("fixture").unwrap();
    for url in [
        "http://i.groupme.com/x",
        "https://m.groupme.com.example.org/image",
        "https://other.example.com/",
        "file:///cache",
    ] {
        assert!(session.download(url, false).await.is_err());
    }
}
#[tokio::test]
async fn attachments_are_uploaded_in_order_before_one_post() {
    let (s, worker) = fixture(vec![
        (
            "POST pictures",
            200,
            r#"{"payload":{"picture_url":"https://i.groupme.com/1"}}"#,
        ),
        (
            "POST pictures",
            200,
            r#"{"payload":{"url":"https://i.groupme.com/2"}}"#,
        ),
        (
            r#"POST groups/1/messages|{"message":{"text":"","attachments":[{"type":"image","url":"https://i.groupme.com/1"},{"type":"image","url":"https://i.groupme.com/2"}]}}"#,
            201,
            r#"{"response":{"message":{"id":"99","created_at":32,"text":null,"attachments":[{"type":"image","url":"https://i.groupme.com/1"},{"type":"image","url":"https://i.groupme.com/2"}]}}}"#,
        ),
    ]);
    let file = Media::Encoded("demo".into(), Bytes::from_static(b"GIF89a"));
    let draft = |count| Draft {
        images: vec![file.clone(); count],
        ..Draft::default()
    };
    assert!(s.send("1", draft(11)).await.is_err());
    let message = s.send("1", draft(2)).await.unwrap();
    assert_eq!(message.extra_images.len(), 1);
    worker.join().unwrap();
}
#[tokio::test]
async fn file_history_with_and_without_opt_in_and_file_only_gallery_pages() {
    use chat_service::ChatService;
    // Equivalent synthetic responses test decoding, not server-side filtering.
    const GROUP: &str = r#"{"response":{"messages":[{"id":"100","created_at":1,"gallery_ts":"10","attachments":[{"type":"file","file_id":"abc","file_name":"map.txt","file_size":12}]}]}}"#;
    const DM: &str = r#"{"response":{"direct_messages":[{"id":"100","created_at":1,"gallery_ts":"10","attachments":[{"type":"file","file_id":"abc","file_name":"map.txt","file_size":12}]}]}}"#;
    let (s, worker) = session_fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Example"}}"#,
        ),
        ("groups/8/messages?limit=40", 200, GROUP),
        ("groups/8/messages?limit=40&acceptFiles=1", 200, GROUP),
        ("v4/groups/8/messages/100", 404, ""),
        ("groups/8/messages?limit=1&before_id=101", 200, GROUP),
        ("conversations/8/gallery?acceptFiles=1&limit=40", 200, GROUP),
        (
            "conversations/8/gallery?acceptFiles=1&limit=40&before=10",
            304,
            "",
        ),
        ("direct_messages?other_user_id=9&limit=40", 200, DM),
        (
            "direct_messages?other_user_id=9&limit=40&acceptFiles=1",
            200,
            DM,
        ),
        (
            "direct_messages?other_user_id=9&limit=1&before_id=101",
            200,
            DM,
        ),
        ("conversations/9+42/gallery?acceptFiles=1&limit=40", 200, DM),
        (
            "conversations/9+42/gallery?acceptFiles=1&limit=40&before=10",
            304,
            "",
        ),
    ]);
    s.profile().await.unwrap();
    for id in ["8", "dm:9"] {
        let ordinary = s.history(id).await.unwrap();
        let path = format!("{}&acceptFiles=1", s.history_path(id, 40).unwrap());
        let flagged = s.convert(id, s.get::<History>(&path).await.unwrap().unwrap().messages);
        let quote = s.quote(id, "100").await.unwrap();
        let page = s.gallery(id, None).await.unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].message.as_ref().unwrap().id, "100");
        for media in [
            ordinary[0].media.as_ref().unwrap(),
            flagged[0].media.as_ref().unwrap(),
            quote.media.as_ref().unwrap(),
            &page.items[0].image,
        ] {
            assert!(
                matches!(media,Media::File{name,size:12,source:chat_service::FileSource::Remote(file)} if name=="map.txt" && file=="abc")
            );
        }
        assert_eq!(page.before.as_deref(), Some("10"));
        assert!(
            s.gallery(id, page.before.as_deref())
                .await
                .unwrap()
                .items
                .is_empty()
        );
    }
    worker.join().unwrap();
}

#[tokio::test]
async fn gallery_cursor_video_and_roster() {
    let (s, worker) = fixture(vec![
        (
            "groups/77",
            200,
            r#"{"response":{"members":[{"user_id":"3","nickname":"Kay"}]}}"#,
        ),
        (
            "conversations/77/gallery?acceptFiles=1&limit=40",
            200,
            r#"{"response":{"messages":[{"id":"5","created_at":111,"gallery_ts":"2025-01-12T01:02:03.0001Z","attachments":[{"type":"video","url":"https://v.groupme.com/v.mp4","preview_url":"https://v.groupme.com/v.png"},{"type":"image","url":"https://i.groupme.com/pic"}]}]}}"#,
        ),
        (
            "conversations/77/gallery?acceptFiles=1&limit=40&before=2025-01-12T01%3A02%3A03.0001Z",
            304,
            "",
        ),
    ]);
    assert_eq!(s.members("77").await.unwrap()[0].name, "Kay");
    let page = s.gallery("77", None).await.unwrap();
    assert_eq!(page.items.len(), 2);
    assert!(matches!(
        page.items[0].image,
        Media::Video {
            preview: Some(_),
            ..
        }
    ));
    assert!(
        s.gallery("77", page.before.as_deref())
            .await
            .unwrap()
            .items
            .is_empty()
    );
    worker.join().unwrap()
}

#[tokio::test]
async fn clip_upload_and_transcode_before_post() {
    let (service, worker) = fixture(vec![
        (
            "POST transcode",
            200,
            r#"{"status_url":"https://video.groupme.com/status?job=abc"}"#,
        ),
        (
            "status?job=abc",
            201,
            r#"{"status":"complete","url":"https://v.groupme.com/1/a.mp4","thumbnail_url":"https://v.groupme.com/1/a.jpg"}"#,
        ),
        (
            r#"POST groups/1/messages|{"message":{"text":"hello","attachments":[{"type":"video","url":"https://v.groupme.com/1/a.mp4","preview_url":"https://v.groupme.com/1/a.jpg"}]}}"#,
            201,
            r#"{"response":{"message":{"id":"99","created_at":32,"text":"hello","attachments":[{"type":"video","url":"https://v.groupme.com/1/a.mp4","preview_url":"https://v.groupme.com/1/a.jpg"}]}}}"#,
        ),
    ]);
    let message = service
        .send(
            "1",
            Draft {
                body: "hello".into(),
                images: vec![Media::Clip(Bytes::from_static(b"1234ftyp"), None)],
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        message.media,
        Some(Media::Video {
            preview: Some(_),
            ..
        })
    ));
    worker.join().unwrap();
}
#[tokio::test]
async fn document_upload_waits_for_id_and_download_uses_originating_group() {
    let (service, worker) = fixture(vec![
        (
            "POST 1/files?name=test+file.txt",
            201,
            r#"{"status_url":"https://file.groupme.com/v1/1/uploadStatus?job=job-1"}"#,
        ),
        (
            "1/uploadStatus?job=job-1&cnt=0",
            200,
            r#"{"status":"completed","file_id":"abc-123"}"#,
        ),
        (
            r#"POST groups/1/messages|{"message":{"text":"","attachments":[{"type":"file","file_id":"abc-123"}]}}"#,
            201,
            r#"{"response":{"message":{"id":"9","created_at":1,"attachments":[{"type":"file","file_id":"abc-123","file_name":"test file.txt","file_size":6}]}}}"#,
        ),
        (
            r#"POST 1/fileData|{"file_ids":["abc-123"]}"#,
            200,
            r#"[{"file_id":"abc-123","file_data":{"file_name":"test file.txt","file_size":6}}]"#,
        ),
        ("1/files/abc-123", 200, "sample"),
    ]);
    let progress = chat_service::Progress::new(1);
    let file = Media::File {
        name: "test file.txt".into(),
        size: 6,
        source: chat_service::FileSource::Local(Bytes::from_static(b"sample")),
    };
    let m = service
        .send_with_progress(
            "1",
            Draft {
                images: vec![file],
                ..Default::default()
            },
            progress.clone(),
        )
        .await
        .unwrap();
    assert_eq!(progress.percent(0), 100);
    assert!(matches!(
        m.media,
        Some(Media::File {
            size: 6,
            source: chat_service::FileSource::Remote(_),
            ..
        })
    ));
    assert_eq!(
        service.file_details("1", &["abc-123".into()]).await,
        vec![(String::from("abc-123"), String::from("test file.txt"), 6)]
    );
    assert!(service.download_file("1", "../x").await.is_err());
    assert_eq!(
        service.download_file("1", "abc-123").await.unwrap(),
        "sample"
    );
    worker.join().unwrap();
}

mod voice_notes;
