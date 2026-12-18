use super::*;
use chat_service::{Draft, Service};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::Arc,
    thread,
};

// A hermetic HTTP fixture. Only this test module can replace the service URL.
fn fixture(routes: Vec<(&'static str, u16, &'static str)>) -> (Service, thread::JoinHandle<()>) {
    let (session, worker) = session_fixture(routes);
    (Arc::new(session), worker)
}

pub(crate) fn session_fixture(
    routes: Vec<(&'static str, u16, &'static str)>,
) -> (Session, thread::JoinHandle<()>) {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = Session {
        http: Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap(),
        base: format!("http://{}/v3", socket.local_addr().unwrap()),
        pictures: format!("http://{}/v3/pictures", socket.local_addr().unwrap()),
        ..Session::new("fixture").unwrap()
    };
    let worker = thread::spawn(move || {
        for (path, code, body) in routes {
            let (mut conn, _) = socket.accept().unwrap();
            conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            let mut reader = BufReader::new(&conn);
            let lines: Vec<String> = (&mut reader)
                .lines()
                .map(Result::unwrap)
                .take_while(|s| !s.is_empty())
                .collect();
            let (method, path) = if let Some(p) = path.strip_prefix("POST ") {
                ("POST", p)
            } else if let Some(p) = path.strip_prefix("PUT ") {
                ("PUT", p)
            } else if let Some(p) = path.strip_prefix("DELETE ") {
                ("DELETE", p)
            } else {
                ("GET", path)
            };
            let (path, expected) = path.split_once('|').unwrap_or((path, ""));
            assert_eq!(lines[0], format!("{method} /v3/{path} HTTP/1.1"));
            if matches!(method, "POST" | "PUT") {
                let len: usize = lines
                    .iter()
                    .find_map(|l| {
                        l.to_lowercase()
                            .strip_prefix("content-length: ")
                            .and_then(|s| s.parse().ok())
                    })
                    .unwrap_or(0);
                let mut input = vec![0; len];
                reader.read_exact(&mut input).unwrap();
                if path == "transcode" {
                    assert!(
                        lines
                            .iter()
                            .any(|s| s.eq_ignore_ascii_case("X-Conversation-Id: 1"))
                    );
                    assert!(lines.iter().any(|s| {
                        s.to_ascii_lowercase()
                            .starts_with("content-type: multipart/form-data; boundary=")
                    }));
                    assert!(
                        String::from_utf8_lossy(&input)
                            .contains("name=\"file\"; filename=\"video.mp4\"")
                    );
                    assert!(input.windows(8).any(|b| b == b"1234ftyp"));
                } else if path.starts_with("1/files?") {
                    assert_eq!(input, b"sample");
                } else if path == "pictures" {
                    assert_eq!(input, b"GIF89a");
                    assert!(
                        lines
                            .iter()
                            .any(|l| l.eq_ignore_ascii_case("Content-Type: image/gif"))
                    );
                } else if expected.is_empty() {
                    assert!(input.is_empty())
                } else {
                    let mut actual: Value = serde_json::from_slice(&input).unwrap();
                    let key = if path == "direct_messages" {
                        "direct_message"
                    } else {
                        "message"
                    };
                    if let Some(m) = actual.get_mut(key) {
                        assert!(m.as_object_mut().unwrap().remove("source_guid").is_some());
                    }
                    assert_eq!(actual, serde_json::from_str::<Value>(expected).unwrap());
                }
            }
            assert!(
                lines
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("X-Access-Token: fixture"))
            );
            write!(conn,"HTTP/1.1 {code} Fixture\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    (service, worker)
}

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
    let m = outgoing(&Draft {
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

#[tokio::test]
async fn newer_local_read_marker_caps_server_counts() {
    let first = "groups?omit=memberships&page=1&per_page=50&include=unread_count";
    let next = "groups?omit=memberships&page=2&per_page=50&include=unread_count";
    let old = r#"{"response":[{"id":"1","name":"Example","last_read_message_id":"2","unread_count":14,"messages":{"count":30,"last_message_id":"20"}}]}"#;
    let new = r#"{"response":[{"id":"1","name":"Example","last_read_message_id":"2","unread_count":16,"messages":{"count":32,"last_message_id":"23"}}]}"#;
    let end = (next, 200, r#"{"response":[]}"#);
    let (s, server) = fixture(vec![
        (first, 200, old),
        end,
        (first, 200, old),
        end,
        (first, 200, new),
        end,
    ]);
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 14);
    s.mark_read("1", "20").await;
    s.mark_read("1", "11").await;
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 0);
    assert_eq!(s.refresh_conversations().await.unwrap()[0].unread, 2);
    server.join().unwrap();
}
#[tokio::test]
async fn dm_list_history_reply_and_confirmed_delete_use_distinct_ids() {
    let (s, server) = fixture(vec![
        (
            "users/me",
            200,
            r#"{"response":{"id":"42","name":"Example"}}"#,
        ),
        (
            "chats?page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"9","name":"Sam"},"last_message":{"id":"100","conversation_id":"42+9","sender_id":"9","text":"Hi","created_at":400}}]}"#,
        ),
        (
            "chats?page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[]}"#,
        ),
        (
            "direct_messages?other_user_id=9&limit=40",
            200,
            r#"{"response":{"direct_messages":[{"id":"100","sender_id":"9","text":"Hi","created_at":400}]}}"#,
        ),
        (
            "direct_messages?other_user_id=9&limit=1&before_id=101",
            200,
            r#"{"response":{"direct_messages":[{"id":"100","sender_id":"9","text":"Hi","created_at":400}]}}"#,
        ),
        (
            r#"POST direct_messages|{"direct_message":{"text":"OK","recipient_id":"9","attachments":[{"type":"reply","reply_id":"100","base_reply_id":"80"}]}}"#,
            201,
            r#"{"response":{"direct_message":{"id":"101","sender_id":"42","text":"OK","created_at":410,"attachments":[{"type":"reply","reply_id":"100","base_reply_id":"80"}]}}}"#,
        ),
        ("DELETE conversations/42+9/messages/101", 204, ""),
        ("DELETE conversations/9/messages/102", 403, ""),
    ]);
    s.profile().await.unwrap();
    let chat = s.directs().await.unwrap().pop().unwrap();
    assert_eq!(chat.id, "dm:9");
    assert_eq!(chat.latest.unwrap().body, "Hi");
    assert_eq!(s.history(&chat.id).await.unwrap()[0].author.id, "9");
    assert_eq!(s.quote(&chat.id, "100").await.unwrap().body, "Hi");
    let m = s
        .send(
            &chat.id,
            Draft {
                body: "OK".into(),
                reply: Some(chat_service::Reply {
                    id: "100".into(),
                    base: "80".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(m.reply.unwrap().base, "80");
    s.delete(&chat.id, &m.id).await.unwrap();
    assert!(s.delete("9", "102").await.is_err());
    assert!(s.history("dm:../../outside").await.is_err());
    server.join().unwrap()
}
#[tokio::test]
async fn activity_requires_approved_visible_dm_and_explicit_write() {
    use chat_service::ChatService;
    let (s, worker) = session_fixture(vec![
        PROFILE,
        (
            "chats?page=1&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"99"},"requires_approval":false},{"other_user":{"id":"98"},"requires_approval":true},{"other_user":{"id":"97"}},{"other_user":{"id":"96"},"requires_approval":false}]}"#,
        ),
        (
            "chats?page=2&per_page=50&include=unread_count",
            200,
            r#"{"response":[{"other_user":{"id":"96"},"requires_approval":true}]}"#,
        ),
        (
            r#"POST v2/read_receipts|{"read_receipt":{"chat_id":"42+99","message_id":"123"}}"#,
            200,
            r#"{"read_receipt":{"chat_id":"42+99","message_id":"123","user_id":"42","read_at":120}}"#,
        ),
    ]);
    s.profile().await.unwrap();
    s.fetch_directs().await.unwrap();
    assert!(s.share_seen("dm:99", "123").await.is_err());
    s.watch_activity(vec![
        ("dm:99".into(), false),
        ("dm:98".into(), true),
        ("dm:97".into(), true),
        ("dm:96".into(), true),
    ]);
    for id in ["dm:98", "dm:97", "dm:96", "7"] {
        assert!(s.share_seen(id, "123").await.is_err());
    }
    s.mark_read("dm:99", "123").await;
    s.mark_all_read(&[("dm:99".into(), "123".into())]).await;
    s.share_seen("dm:99", "123").await.unwrap();
    s.block_request("dm:99");
    assert!(!s.activity_available("dm:99"));
    worker.join().unwrap();
}
const PROFILE: (&str, u16, &str) = ("users/me", 200, r#"{"response":{"id":"42","name":"Test"}}"#);
const GROUP: (&str, u16, &str) = (
    "groups/1",
    200,
    r#"{"response":{"id":"1","name":"Hikers","type":"closed","creator_user_id":"42","description":"Trails","message_deletion_mode":["sender"],"members":[{"id":"500","user_id":"42","nickname":"Me","roles":["admin","owner"]},{"id":"501","user_id":"44","nickname":"Kai","roles":["user"]},{"id":"502","user_id":"46","nickname":"Finn","roles":["admin"]}]}}"#,
);
const ORDINARY: (&str, u16, &str) = (
    "groups/1",
    200,
    r#"{"response":{"id":"1","name":"Hikers","type":"closed","creator_user_id":"46","members":[{"id":"500","user_id":"42","nickname":"Me","roles":["user"]},{"id":"501","user_id":"44","nickname":"Kai","roles":["user"]}]}}"#,
);
const PAST: (&str, u16, &str) = (
    "groups/1/members?filter=inactive",
    200,
    r#"{"response":{"memberships":[{"id":"880","user_id":"48","state":"exited","nickname":"Dee"},{"id":"881","user_id":"50","state":"exited_removed","nickname":"Lee"}]}}"#,
);

#[tokio::test]
async fn group_changes_check_roles_and_use_membership_ids() {
    use chat_service::{GroupChange as C, MemberAction as A, Status};
    let (s, server) = fixture(vec![
        PROFILE,
        GROUP,
        GROUP,
        (
            "POST groups/1/members/501/update|{\"role\":\"admin\"}",
            200,
            "{}",
        ),
        GROUP,
        (
            "POST groups/1/members/502/update|{\"role\":\"user\"}",
            200,
            "{}",
        ),
        GROUP,
        ("POST groups/1/members/501/remove", 200, ""),
        PAST,
        GROUP,
        PAST,
        ("POST v2/groups/1/memberships/880/destroy", 200, "{}"),
        GROUP,
        (
            r#"POST groups/change_owners|{"requests":[{"group_id":"1","owner_id":"44"}]}"#,
            200,
            r#"{"response":{"results":[{"group_id":"1","owner_id":"44","status":"403"}]}}"#,
        ),
        GROUP,
        ("POST groups/1/destroy", 204, ""),
        ORDINARY,
        ORDINARY,
        ORDINARY,
        ("POST v2/groups/1/memberships/500/destroy", 200, "{}"),
    ]);
    s.profile().await.unwrap();
    let g = s.group_info("1").await.unwrap();
    let target = g.find("44").unwrap().clone();
    assert!(g.owner("42") && !g.open);
    s.change_group("1", C::Member(A::Promote, target.clone()))
        .await
        .unwrap();
    s.change_group("1", C::Member(A::Demote, g.find("46").unwrap().clone()))
        .await
        .unwrap();
    s.change_group("1", C::Member(A::Remove, target.clone()))
        .await
        .unwrap();
    let past = s.former("1").await.unwrap();
    assert_eq!(past[1].status, Status::Banned);
    s.change_group("1", C::Member(A::Ban, past[0].clone()))
        .await
        .unwrap();
    assert!(
        s.change_group("1", C::Member(A::Transfer, target.clone()))
            .await
            .is_err()
    );
    s.change_group("1", C::Delete).await.unwrap();
    assert!(s.change_group("1", C::Delete).await.is_err());
    assert!(
        s.change_group("1", C::Member(A::Promote, target))
            .await
            .is_err()
    );
    s.change_group("1", C::Leave).await.unwrap();
    server.join().unwrap()
}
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

#[tokio::test]
async fn admission_patches_one_dimension_and_verifies_readback() {
    use chat_service::GroupChange::Admission;
    let hidden = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"hidden","max_members":500,"locations":[{"locality":"Asheville"}],"group_category":"Outdoors","requires_approval":false,"show_join_question":false,"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let visible = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"searchable","requires_approval":false,"show_join_question":false,"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let approval = (
        "groups/1",
        200,
        r#"{"response":{"visibility":"searchable","requires_approval":true,"show_join_question":true,"join_question":{"text":"Why?"},"members":[{"id":"500","user_id":"42","roles":["admin"]}]}}"#,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        hidden,
        hidden,
        (
            r#"POST groups/1/update|{"visibility":"searchable"}"#,
            200,
            "{}",
        ),
        visible,
        visible,
        (
            r#"POST groups/1/update|{"requires_approval":true,"show_join_question":true,"join_question":{"type":"join_reason/questions/text","text":"Why?"}}"#,
            200,
            "{}",
        ),
        approval,
        approval,
        (r#"POST groups/1/update|{"visibility":"hidden"}"#, 403, "{}"),
        approval,
        (
            "groups/1/pending_memberships",
            200,
            r#"{"response":{"pending_memberships":[{"id":"502","user":{"id":"47","name":"Kai"},"join_reason":{"answer":{"response":"Hiking"}},"mutual_groups_count":2}]}}"#,
        ),
        ORDINARY,
    ]);
    s.profile().await.unwrap();
    let g = s.group_info("1").await.unwrap();
    assert_eq!(g.locations, ["Asheville"]);
    assert_eq!(g.limit, Some(500));
    assert_eq!(g.category.as_deref(), Some("Outdoors"));
    let mut public = g.admission.clone();
    public.searchable = Some(true);
    s.change_group(
        "1",
        Admission {
            before: g.admission,
            after: public.clone(),
        },
    )
    .await
    .unwrap();
    let mut restricted = public.clone();
    restricted.approval = Some(true);
    restricted.ask = Some(true);
    restricted.question = "Why?".into();
    s.change_group(
        "1",
        Admission {
            before: public,
            after: restricted.clone(),
        },
    )
    .await
    .unwrap();
    let mut private = restricted.clone();
    private.searchable = Some(false);
    assert!(
        s.change_group(
            "1",
            Admission {
                before: restricted,
                after: private
            }
        )
        .await
        .unwrap_err()
        .contains("403")
    );
    let list = s.join_requests("1").await.unwrap();
    assert_eq!(list[0].answer.as_deref(), Some("Hiking"));
    assert_eq!(list[0].mutuals, Some(2));
    assert!(s.join_requests("1").await.is_err());
    worker.join().unwrap();
}

#[tokio::test]
async fn group_pictures_settings_and_personal_profile_are_distinct() {
    use chat_service::GroupChange as C;
    let photo = (
        "POST pictures",
        200,
        r#"{"payload":{"picture_url":"https://i.groupme.com/pic"}}"#,
    );
    let (s, server) = fixture(vec![
        PROFILE,
        GROUP,
        photo,
        (
            r#"POST groups/1/update|{"name":"Hike","description":"Sunrise","image_url":"https://i.groupme.com/pic"}"#,
            200,
            "{}",
        ),
        ORDINARY,
        photo,
        (
            r#"POST groups/1/memberships/update|{"membership":{"nickname":"Trail","avatar_url":"https://i.groupme.com/pic"}}"#,
            200,
            "{}",
        ),
    ]);
    s.profile().await.unwrap();
    s.change_group(
        "1",
        C::Details {
            name: Some("Hike".into()),
            topic: Some("Sunrise".into()),
            avatar: Some(Bytes::from_static(b"GIF89a")),
        },
    )
    .await
    .unwrap();
    s.change_group(
        "1",
        C::Personal {
            nickname: Some("Trail".into()),
            avatar: Some(Bytes::from_static(b"GIF89a")),
        },
    )
    .await
    .unwrap();
    server.join().unwrap()
}
#[tokio::test]
async fn relationships_page_and_add_status_are_verified() {
    use chat_service::GroupChange as C;
    let add = r#"POST groups/1/members/add|{"members":[{"user_id":"61","nickname":"Amy"},{"user_id":"62","nickname":"Bo"}]}"#;
    let (s, server) = fixture(vec![
        PROFILE,
        (
            "v4/relationships",
            200,
            r#"[{"user_id":"62","name":"Bo","created_at_iso8601":"abc"}]"#,
        ),
        (
            "v4/relationships?since=abc",
            200,
            r#"[{"user_id":"62","name":"Bo"},{"user_id":"68","name":"Blocked","blocked":true},{"user_id":"61","name":"Amy","created_at_iso8601":"xyz"}]"#,
        ),
        ("v4/relationships?since=xyz", 200, "[]"),
        GROUP,
        (add, 202, r#"{"response":{"results_id":"job"}}"#),
        ("groups/1/members/results/job", 503, ""),
        (
            "groups/1/members/results/job",
            200,
            r#"{"response":{"members":[{"user_id":"61"},{"user_id":"62"}]}}"#,
        ),
        GROUP,
        (add, 403, ""),
    ]);
    s.profile().await.unwrap();
    let contacts = s.contacts().await.unwrap();
    assert_eq!(contacts.len(), 2);
    s.change_group("1", C::Add(contacts.clone())).await.unwrap();
    assert!(
        s.change_group("1", C::Add(contacts))
            .await
            .unwrap_err()
            .contains("verification")
    );
    server.join().unwrap()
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
const POLL_ITEM: &str = r#"{"response":{"poll":{"data":{"id":"17","owner_id":"42","subject":"Lunch","expiration":4102444800,"status":"active","options":[{"id":"1","title":"Soup","votes":2,"voter_ids":["42","56"]},{"id":"2","title":"Salad","votes":0}],"type":"multi","visibility":"anonymous"},"user_votes":["1"]}}}"#;
const EVENT_ITEM: &str = r#"{"response":{"event":{"event_id":"abc-9","creator_id":"42","name":"Show","start_at":"2099-09-03T13:00:00-04:00","end_at":"2099-09-03T14:00:00-04:00","timezone":"America/New_York","maybe_going":["42"],"going":["58"],"capacity":2,"waitlist_enabled":true}}}"#;
#[tokio::test]
async fn poll_routes_hide_anonymous_voters_and_validate_choices() {
    use chat_service::{PlanChange, PlanData, Section};
    let get = ("poll/1/17", 200, POLL_ITEM);
    let (s, worker) = fixture(vec![
        PROFILE,
        get,
        ("POST poll/1/17|{\"votes\":[\"1\",\"2\"]}", 200, POLL_ITEM),
        get,
        get,
        (
            "POST poll/1/17/end",
            200,
            r#"{"response":{"poll":{"data":{"id":"17","subject":"Lunch","expiration":4102444800,"status":"past","options":[]}}}}"#,
        ),
    ]);
    let p = s
        .change_plan(
            "1",
            Some("17"),
            PlanChange::Vote(vec!["1".into(), "2".into()]),
        )
        .await
        .unwrap()
        .unwrap();
    let PlanData::Poll(q) = p.data else { panic!() };
    assert_eq!(q.options[0].count, Some(2));
    assert!(q.options[0].voters.is_empty());
    assert_eq!(q.selected, ["1"]);
    assert!(
        s.change_plan("1", Some("17"), PlanChange::Vote(vec!["../end".into()]))
            .await
            .is_err()
    );
    assert!(s.plans("1", Section::Polls, Some("../end")).await.is_err());
    assert_eq!(
        s.change_plan("1", Some("17"), PlanChange::End)
            .await
            .unwrap()
            .unwrap()
            .state,
        chat_service::Phase::Past
    );
    worker.join().unwrap();
}
#[tokio::test]
async fn create_poll_send_single_choice_and_reject_non_owner() {
    use chat_service::PlanChange;
    let end = chrono::Utc::now().timestamp() + 86400;
    let expected = format!(
        r#"POST poll/1|{{"subject":"Coffee","options":[{{"title":"Yes"}},{{"title":"No"}}],"expiration":{end},"type":"single","visibility":"public"}}"#
    );
    let single = r#"{"response":{"poll":{"data":{"id":"11","subject":"Coffee","owner_id":"7","status":"active","expiration":4102444800,"visibility":"public","type":"single","options":[{"id":"1","title":"Yes"},{"id":"2","title":"No"}]},"user_vote":"2"}}}"#;
    let get = ("poll/1/11", 200, single);
    let (s, worker) = fixture(vec![
        PROFILE,
        GROUP,
        (expected.leak(), 201, single),
        get,
        ("POST poll/1/11/1", 200, single),
        get,
    ]);
    s.change_plan(
        "1",
        None,
        PlanChange::Ask {
            title: "Coffee".into(),
            choices: vec!["Yes".into(), "No".into()],
            end,
            public: true,
            multi: false,
        },
    )
    .await
    .unwrap();
    s.change_plan("1", Some("11"), PlanChange::Vote(vec!["1".into()]))
        .await
        .unwrap();
    assert!(
        s.change_plan("1", Some("11"), PlanChange::End)
            .await
            .unwrap_err()
            .contains("creator")
    );
    worker.join().unwrap();
}
#[tokio::test]
async fn calendar_rsvp_clear_partial_edit_and_cancel() {
    use chat_service::{Phase, PlanChange, PlanData, Rsvp};
    let get = (
        "conversations/1/events/show?event_id=abc-9",
        200,
        EVENT_ITEM,
    );
    let (s, worker) = fixture(vec![
        PROFILE,
        get,
        (
            r#"PUT v4/conversations/1/events/abc-9/rsvp|{"status":"MAYBE","apply_to_series":false}"#,
            200,
            r#"{"response":{"rsvp_status":"MAYBE"}}"#,
        ),
        get,
        get,
        (
            "DELETE conversations/1/events/rsvp/delete?event_id=abc-9",
            204,
            "",
        ),
        get,
        get,
        (
            r#"POST conversations/1/events/update?event_id=abc-9|{"name":"New name"}"#,
            200,
            EVENT_ITEM,
        ),
        get,
        (
            "DELETE conversations/1/events/delete?event_id=abc-9",
            204,
            "",
        ),
    ]);
    let p = s
        .change_plan(
            "1",
            Some("abc-9"),
            PlanChange::Respond(Some(Rsvp::Maybe), false),
        )
        .await
        .unwrap()
        .unwrap();
    let PlanData::Event(e) = p.data else { panic!() };
    assert_eq!(e.answer("42"), Some(Rsvp::Maybe));
    assert_eq!(e.going_count, 1);
    assert!(e.spec.waitlist);
    s.change_plan("1", Some("abc-9"), PlanChange::Respond(None, false))
        .await
        .unwrap();
    s.change_plan(
        "1",
        Some("abc-9"),
        PlanChange::Schedule {
            title: "New name".into(),
            spec: Box::new(e.spec),
            cover: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        s.change_plan("1", Some("abc-9"), PlanChange::Cancel(false))
            .await
            .unwrap()
            .unwrap()
            .state,
        Phase::Cancelled
    );
    worker.join().unwrap();
}
#[test]
fn system_and_attachment_references_survive_cache_roundtrip() {
    use chat_service::{MessageKind, PlanKey, Section};
    for (extra, key) in [
        (
            json!({"event":{"type":"poll.created","data":{"poll":{"id":"1234"}}}}),
            PlanKey(Section::Polls, "1234".into()),
        ),
        (
            json!({"attachments":[{"type":"event","event_id":"abc123"}]}),
            PlanKey(Section::Calendar, "abc123".into()),
        ),
    ] {
        let mut data = json!({"id":"1","created_at":1234,"system":true});
        data.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let post: Post = serde_json::from_value(data).unwrap();
        let cached: Post = serde_json::from_value(serde_json::to_value(post).unwrap()).unwrap();
        assert_eq!(
            cached.message("42", &Icon::default()).kind,
            MessageKind::Plan(key)
        );
    }
}
#[tokio::test]
async fn calendar_create_includes_recurrence_reminders_and_offset() {
    use chat_service::{Cadence, EventSpec, PlanChange};
    use chrono::{Local, TimeZone};
    let start = Local
        .with_ymd_and_hms(2099, 9, 3, 13, 0, 0)
        .single()
        .unwrap();
    let end = start + chrono::Duration::hours(1);
    let until = Local
        .with_ymd_and_hms(2099, 9, 17, 23, 59, 59)
        .single()
        .unwrap()
        .to_utc();
    let rule = format!(
        "FREQ=WEEKLY;BYDAY=TH;UNTIL={}",
        until.format("%Y%m%dT%H%M%SZ")
    );
    let body = json!({"name":"Show","start_at":start.to_rfc3339(),"end_at":end.to_rfc3339(),"is_all_day":false,
        "timezone":"America/New_York","reminders":[900,86400],"scheduled_call":true,"rrule":rule});
    let expected = format!("POST conversations/1/events/create|{body}");
    let (s, worker) = fixture(vec![PROFILE, GROUP, (expected.leak(), 201, EVENT_ITEM)]);
    let spec = EventSpec {
        start: start.timestamp(),
        end: end.timestamp(),
        zone: "America/New_York".into(),
        reminders: vec![900, 86400],
        call: true,
        repeat: Some((Cadence::Weekly, 3)),
        ..Default::default()
    };
    let created = s
        .change_plan(
            "1",
            None,
            PlanChange::Schedule {
                title: "Show".into(),
                spec: Box::new(spec),
                cover: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(created.key.1, "abc-9");
    worker.join().unwrap();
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
