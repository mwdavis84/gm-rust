use super::*;
use chat_service::{Mention, MessageEdit, MessageKind as K, Progress};

#[test]
fn update_decodes_content_and_not_the_system_notice() {
    let mut value = json!({"id":"200","user_id":"system","system":true,"created_at":20,"text":"Edited to ...",
        "event":{"type":"message.update","data":{"message_id":"123","sender_id":"9","updated_at":18,
        "message":{"text":"� @Kai","attachments":[
        {"type":"emoji","placeholder":"�","charmap":[[1,2]]},
        {"type":"mentions","user_ids":["9"],"loci":[[2,4]]},
        {"type":"image","url":"https://i.groupme.com/one"}]}}}});
    let decode = |v: &Value| {
        let post = serde_json::from_value::<Post>(v.clone()).unwrap();
        // Same serialization as the history cache.
        serde_json::from_value::<Post>(serde_json::to_value(post).unwrap())
            .unwrap()
            .message("42", &Icon::default())
    };
    let m = decode(&value);
    assert_eq!(m.kind, K::Edit("123".into()));
    assert_eq!(
        m.edited.unwrap(),
        chat_service::Revision {
            at: 18,
            sequence: 200
        }
    );
    assert_eq!(m.body, ":gm_1_2: @Kai");
    assert_eq!(&m.body[m.mentions[0].range.clone()], "@Kai");
    assert!(m.media.is_some());
    value["event"] = Value::Null;
    assert_eq!(decode(&value).kind, K::System);
    value["user_id"] = json!("9");
    value["system"] = json!(false);
    assert_eq!(decode(&value).kind, K::Normal);
    value["updated_at"] = json!("24");
    assert_eq!(decode(&value).edited.unwrap().at, 24);
    value["deleted_at"] = json!(25);
    assert!(decode(&value).edited.is_none());
}

#[tokio::test]
async fn photo_caption_edit_sends_only_text_and_keeps_the_photo() {
    let now = chrono::Utc::now().timestamp();
    let read = "v4/groups/8/messages/33";
    let put = r#"PUT v4/groups/8/messages/33|{"text":"Coffee + cake","attachments":[]}"#;
    let mut message = json!({"id":"33","group_id":"8","created_at":now-30,"user_id":"42",
        "text":"Coffee","attachments":[{"type":"image","url":"https://i.groupme.com/photo",
            "preview_url":"https://i.groupme.com/preview","width":800,"height":600}]});
    let before: &'static str = json!({"response":{"message":message}}).to_string().leak();
    message["text"] = json!("Coffee + cake");
    message["updated_at"] = json!(now);
    let saved = json!({"response":{"message":message},"meta":{"code":200}});
    let (service, server) = fixture(vec![
        PROFILE,
        (read, 200, before),
        (
            put,
            400,
            r#"{"meta":{"code":400,"errors":["Invalid message: private content"]}}"#,
        ),
        (read, 200, before),
        (put, 200, saved.to_string().leak()),
    ]);
    service.profile().await.unwrap();
    let edit = MessageEdit {
        original: "Coffee".into(),
        body: "Coffee + cake".into(),
        mentions: vec![],
    };
    let error = service
        .edit_message("8", "33", edit.clone())
        .await
        .err()
        .unwrap();
    assert!(error.contains("400"));
    assert!(!error.contains("permissions"));
    assert!(!error.contains("private content"));
    let saved = service.edit_message("8", "33", edit).await.unwrap();
    assert_eq!(saved.id, "33");
    assert_eq!(saved.timestamp, now - 30);
    assert_eq!(saved.edited.unwrap().at, now);
    assert_eq!(saved.body, "Coffee + cake");
    assert!(
        matches!(saved.media, Some(Media::Remote(url)) if url == "https://i.groupme.com/photo")
    );
    server.join().unwrap();
}

#[tokio::test]
async fn put_group_caption_preserves_native_file_reply_and_relative_offsets() {
    let now = chrono::Utc::now().timestamp();
    let before = json!({"message":{"id":"33","group_id":"8","created_at":now-60,"user_id":"42","text":"Before",
        "attachments":[{"type":"file","file_id":"17","name":"notes.txt","size":12},{"type":"reply","reply_id":"20","base_reply_id":"19"}] }});
    let original: &'static str = before.to_string().leak();
    let mut after = before;
    after["message"]["updated_at"] = json!(now);
    after["message"]["text"] = json!("🙂 � @Kai");
    after["message"]["attachments"]
        .as_array_mut()
        .unwrap()
        .extend([
            json!({"type":"emoji","placeholder":"�","charmap":[[1,2]]}),
            json!({"type":"mentions","user_ids":["9"],"loci":[[5,4]]}),
        ]);
    let put = r#"PUT v4/groups/8/messages/33|{"text":"🙂 � @Kai","attachments":[{"type":"emoji","placeholder":"�","charmap":[[1,2]]},{"type":"mentions","user_ids":["9"],"loci":[[5,4]]}]}"#;
    let (service, server) = fixture(vec![
        PROFILE,
        ("v4/groups/8/messages/33", 200, original),
        (put, 200, after.to_string().leak()),
        ("v4/groups/8/messages/33", 200, original),
        (put, 403, "{}"),
        (
            "v4/groups/8/messages/34",
            200,
            r#"{"message":{"id":"34","user_id":"42","created_at":1,"text":"Before"}}"#,
        ),
        (
            "v4/groups/8/messages/35",
            200,
            r#"{"message":{"id":"35","user_id":"9","created_at":1,"text":"Before"}}"#,
        ),
    ]);
    service.profile().await.unwrap();
    assert!(service.supports_edits(false));
    assert!(service.supports_edits(true));
    let body = "🙂 :gm_1_2: @Kai";
    let edit = MessageEdit {
        original: "Before".into(),
        body: body.into(),
        mentions: vec![Mention {
            user_id: "9".into(),
            range: body.find('@').unwrap()..body.len(),
        }],
    };
    let m = service.edit_message("8", "33", edit.clone()).await.unwrap();
    assert_eq!(m.body, body);
    assert_eq!(m.edited.unwrap().at, now);
    assert_eq!(m.reply.unwrap().base, "19");
    assert!(matches!(m.media, Some(Media::File { .. })));
    assert_eq!(&body[m.mentions[0].range.clone()], "@Kai");
    for (id, mid, reason) in [
        ("8", "33", "403"),
        ("8", "34", "window"),
        ("8", "35", "author"),
    ] {
        let e = service
            .edit_message(id, mid, edit.clone())
            .await
            .err()
            .unwrap();
        assert!(e.contains(reason), "{e}");
    }
    assert!(service.edit_message("dm:42", "33", edit).await.is_err());
    server.join().unwrap();
}

#[tokio::test]
async fn send_outcome_separates_rejection_from_ambiguous_responses() {
    let path = r#"POST groups/8/messages|{"message":{"text":"Hi","attachments":[]}}"#;
    let (service, server) = fixture(vec![
        (path, 403, "{}"),
        (path, 503, "{}"),
        (path, 201, "{}"),
        (path, 409, "{}"),
    ]);
    for uncertain in [false, true, true, true] {
        let p = Progress::default();
        let draft = Draft {
            body: "Hi".into(),
            ..Default::default()
        };
        assert!(
            service
                .send_with_progress("8", draft, p.clone())
                .await
                .is_err()
        );
        assert!(p.guid().is_some());
        assert_eq!(p.uncertain(), uncertain);
    }
    server.join().unwrap();
}

#[tokio::test]
async fn direct_edits_use_peer_and_retain_the_sent_time_and_native_attachments() {
    let now = chrono::Utc::now().timestamp();
    let file = json!({"type":"file","name":"weekend.txt","file_id":"28","size":6});
    let source = json!({"id":"31","sender_id":"42","recipient_id":"9","conversation_id":"9+42","created_at":now-75,
        "text":"before","attachments":[file]});
    let read = "direct_messages/31?other_user_id=9&acceptFiles=1";
    let put = r#"PUT v4/direct_messages/9/messages/31|{"text":"after","attachments":[]}"#;
    let before: &'static str = json!({"response":{"direct_message":source}})
        .to_string()
        .leak();
    let saved = json!({"response":{"message":{"id":"31","user_id":"42","recipient_id":"9","conversation_id":"42+9",
        "text":"after","updated_at":now,"attachments":[file]}}});
    let mut wrong = source.clone();
    wrong["conversation_id"] = json!("42+8");
    let mut expired = source.clone();
    expired["created_at"] = json!(now - 901);
    let (service, server) = fixture(vec![
        PROFILE,
        (read, 200, before),
        (put, 200, saved.to_string().leak()),
        (read, 404, "{}"),
        (
            "direct_messages?other_user_id=9&limit=1&acceptFiles=1&before_id=32",
            200,
            json!({"response":{"direct_messages":[source]}})
                .to_string()
                .leak(),
        ),
        (put, 403, "{}"),
        (read, 200, wrong.to_string().leak()),
        (read, 200, expired.to_string().leak()),
    ]);
    service.profile().await.unwrap();
    let edit = MessageEdit {
        original: "before".into(),
        body: "after".into(),
        mentions: vec![],
    };
    let m = service
        .edit_message("dm:9", "31", edit.clone())
        .await
        .unwrap();
    assert_eq!(m.body, "after");
    assert_eq!(m.timestamp, now - 75);
    assert_eq!(m.edited.unwrap().at, now);
    assert!(matches!(m.media, Some(Media::File { .. })));
    for reason in ["403", "verify", "window"] {
        let e = service
            .edit_message("dm:9", "31", edit.clone())
            .await
            .err()
            .unwrap();
        assert!(e.contains(reason), "{e}");
    }
    server.join().unwrap();
}
