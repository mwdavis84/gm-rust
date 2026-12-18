use super::*;
#[tokio::test]
async fn rest_adapter_satisfies_the_ui_contract() {
    let (svc, server) = fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Example"}}"#,
        ),
        (
            "groups?omit=memberships&page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"id":"8","name":"Test"}]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
        (
            "groups/8/messages?limit=40",
            200,
            r#"{"response":{"messages":[
          {"id":"101","created_at":401,"text":null,"sender_id":"42","attachments":[{"type":"image"}]},
          {"id":"100","created_at":400,"text":"Hi","user_id":"13","name":"Sam"}
        ]}}"#,
        ),
    ]);
    let me = svc.profile().await.unwrap();
    let conversations = svc.conversations().await.unwrap();
    let id = &conversations[0].id;
    let messages = svc.history(id).await.unwrap();
    assert_eq!(messages[0].body, "Hi");
    assert_eq!(messages[1].author.id, me.id);
    assert!(messages[1].body.contains("[image]"));
    assert!(svc.capabilities().send);
    assert!(svc.send(id, Draft::default()).await.is_err());
    assert!(svc.react(id, "../bad", None).await.is_err());
    server.join().unwrap();
}

#[tokio::test]
async fn empty_history_and_api_errors() {
    let (svc, server) = fixture(vec![
        ("groups/9/messages?limit=40", 304, ""),
        ("users/me", 401, "private response"),
    ]);
    assert!(svc.history("../bad").await.is_err());
    assert!(svc.history("9").await.unwrap().is_empty());
    assert_eq!(
        svc.profile().await.unwrap_err(),
        "GroupMe returned HTTP 401"
    );
    server.join().unwrap();
}
#[tokio::test]
async fn group_quotes_use_single_message_and_fall_back_to_verified_history() {
    let (svc, server) = fixture(vec![
        (
            "v4/groups/8/messages/31",
            200,
            r#"{"message":{"id":"31","group_id":"8","created_at":1,"text":"Earlier"}}"#,
        ),
        ("v4/groups/8/messages/32", 404, ""),
        (
            "groups/8/messages?limit=1&before_id=33",
            200,
            r#"{"response":{"messages":[{"id":"32","created_at":2,"text":"Fallback"}]}}"#,
        ),
        (
            "v4/groups/8/messages/33",
            200,
            r#"{"message":{"id":"32","created_at":2}}"#,
        ),
        (
            "groups/8/messages?limit=1&before_id=34",
            200,
            r#"{"response":{"messages":[]}}"#,
        ),
        (
            "v4/groups/8/messages/34",
            200,
            r#"{"message":{"id":"34","created_at":2,"deleted_at":3}}"#,
        ),
    ]);
    assert_eq!(svc.quote("8", "31").await.unwrap().body, "Earlier");
    assert_eq!(svc.quote("8", "32").await.unwrap().body, "Fallback");
    assert!(svc.quote("8", "33").await.is_none());
    assert!(svc.quote("8", "34").await.is_none());
    server.join().unwrap();
}

#[tokio::test]
async fn paging_reactions_and_powerup_writes_are_wire_compatible() {
    let (svc, server) = fixture(vec![
        ("users/me", 200, r#"{"response":{"id":"42","name":"Me"}}"#),
        (
            "groups?omit=memberships&page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"id":"8","name":"Group","like_icon":{"type":"emoji","pack_id":5,"pack_index":22}}]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
        (
            "groups/8/messages?limit=40&before_id=33",
            200,
            r#"{"response":{"messages":[{"id":"32","created_at":1,"favorited_by":["42","7","8"],"reactions":[{"type":"emoji","pack_id":"1","pack_index":"2","user_ids":["42"]},{"type":"unicode","code":"🔥","user_ids":["7"]}],"text":"Go �!","attachments":[{"type":"emoji","placeholder":"�","charmap":[[3,4]]}]}]}}"#,
        ),
        ("POST messages/8/32/like", 204, ""),
        (
            r#"POST messages/8/32/like|{"like_icon":{"type":"unicode","code":"🔥"}}"#,
            200,
            "{}",
        ),
        (
            r#"POST messages/8/32/like|{"like_icon":{"type":"emoji","pack_id":3,"pack_index":4}}"#,
            200,
            "{}",
        ),
        ("POST messages/8/32/unlike", 204, ""),
        (
            r#"POST groups/8/messages|{"message":{"text":"Go �!","attachments":[{"type":"emoji","placeholder":"�","charmap":[[3,4]]}]}}"#,
            201,
            r#"{"response":{"message":{"id":"100","created_at":5,"text":"Go �!","attachments":[{"type":"emoji","placeholder":"�","charmap":[[3,4]]}]}}}"#,
        ),
    ]);
    svc.profile().await.unwrap();
    let groups = svc.conversations().await.unwrap();
    assert_eq!(groups[0].default_reaction, Icon::Power(5, 22));
    let msgs = svc.older("8", "33").await.unwrap();
    let m = &msgs[0];
    assert_eq!(m.body, "Go :gm_3_4:!");
    assert_eq!(m.reactions.len(), 3);
    assert_eq!(
        m.reactions[0],
        Reaction {
            icon: Icon::Power(1, 2),
            count: 1,
            mine: true,
            users: vec!["42".into()]
        }
    );
    assert_eq!(m.reactions[2].icon, groups[0].default_reaction);
    for choice in [
        Some(Icon::Power(5, 22)),
        Some(Icon::Unicode("🔥".into())),
        Some(Icon::Power(3, 4)),
        None,
    ] {
        svc.react("8", "32", choice).await.unwrap();
    }
    let sent = svc
        .send(
            "8",
            Draft {
                body: m.body.clone(),
                ..Draft::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(sent.body, m.body);
    server.join().unwrap();
}

#[test]
fn mention_offsets_follow_encoded_powerups_and_astral_unicode() {
    let body = "🥾 :gm_1_2: @Kay and @Sam".to_owned();
    let mentions = ["@Kay", "@Sam"]
        .iter()
        .map(|name| {
            let start = body.find(name).unwrap();
            Mention {
                user_id: "45".into(),
                range: start..start + name.len(),
            }
        })
        .collect::<Vec<_>>();
    let m = send::outgoing(&Draft {
        body: body.clone(),
        mentions: mentions.clone(),
        ..Default::default()
    })
    .unwrap();
    let mut msg = m["message"].clone();
    assert_eq!(msg["attachments"][1]["loci"], json!([[5, 4], [14, 4]]));
    msg["id"] = json!("9");
    msg["created_at"] = json!(20);
    let post: Post = serde_json::from_value(msg).unwrap();
    let decoded = post.message("1", &Icon::default());
    assert_eq!(decoded.body, body);
    assert_eq!(decoded.mentions, mentions);
}
#[test]
fn video_links_disappear_only_for_the_attached_clip() {
    let base = "https://v.groupme.com/123/2022-07-05T16:50:18Z/4087b1e3";
    let clip = format!("{base}.1920x1080r90.mp4");
    let other = format!("{base}4.mp4");
    let decode = |text: &str, attached: bool| {
        let mut attachments = vec![
            json!({"type":"inline_downloader","url":base}),
            json!({"type":"link","url":other}),
        ];
        if attached {
            attachments.push(json!({"type":"video","url":clip}));
        }
        if let Some(index) = text.find("@Mia") {
            attachments.push(json!({"type":"mentions","user_ids":["42"],"loci":[[index,4]]}));
        }
        let post: Post = serde_json::from_value(
            json!({"id":"15","created_at":8,"text":text,"attachments":attachments}),
        )
        .unwrap();
        post.message("1", &Icon::default())
    };
    let m = decode(&clip, true);
    assert!(m.body.is_empty());
    assert_eq!(m.links.len(), 1);
    assert_eq!(m.links[0].url, other);
    let m = decode(&format!("Watch {clip} @Mia {other}"), true);
    assert_eq!(m.body, format!("Watch @Mia {other}"));
    assert_eq!(&m.body[m.mentions[0].range.clone()], "@Mia");
    assert_eq!(decode(&format!("caption\n{clip}"), true).body, "caption");
    assert_eq!(decode(&clip, false).body, clip);
}

#[test]
fn event_types_and_deleted_posts_do_not_depend_on_english_strings() {
    use chat_service::MessageKind as K;
    let map = |v| {
        serde_json::from_value::<Post>(v)
            .unwrap()
            .message("42", &Icon::default())
    };
    let deleted = map(
        json!({"created_at":1,"id":"1","deleted_at":2,"text":"private","attachments":[{"type":"image","url":"https://i.groupme.com/pic"}]}),
    );
    assert_eq!(deleted.kind, K::Deleted);
    assert!(deleted.media.is_none() && !deleted.body.contains("private"));
    assert_eq!(map(json!({"created_at":3,"id":"2","system":true,"event":{"type":"message.deleted","data":{"message_id":"1"}}})).kind,K::Deletion("1".into()));
    assert_eq!(map(json!({"created_at":3,"id":"3","system":true,"event":{"type":"membership.announce.joined"}})).kind,K::Joined);
    assert_eq!(
        map(json!({"created_at":4,"id":"4","text":"I joined the group."})).kind,
        K::Normal
    );
}

mod locations;
