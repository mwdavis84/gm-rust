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
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let service = Session {
        http: Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap(),
        base: format!("http://{}/v3", socket.local_addr().unwrap()),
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
            } else {
                ("GET", path)
            };
            let (path, expected) = path.split_once('|').unwrap_or((path, ""));
            assert_eq!(lines[0], format!("{method} /v3/{path} HTTP/1.1"));
            if method == "POST" {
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
                if expected.is_empty() {
                    assert!(input.is_empty())
                } else {
                    let mut actual: Value = serde_json::from_slice(&input).unwrap();
                    if let Some(m) = actual.get_mut("message") {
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
    (Arc::new(service), worker)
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
            "groups?omit=memberships&page=1&per_page=50",
            200,
            r#"{"response":[{"id":"8","name":"Test"}]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50",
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
async fn paging_reactions_and_powerup_writes_are_wire_compatible() {
    let (svc, server) = fixture(vec![
        ("users/me", 200, r#"{"response":{"id":"42","name":"Me"}}"#),
        (
            "groups?omit=memberships&page=1&per_page=50",
            200,
            r#"{"response":[{"id":"8","name":"Group","like_icon":{"type":"emoji","pack_id":5,"pack_index":22}}]}"#,
        ),
        (
            "groups?omit=memberships&page=2&per_page=50",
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
            mine: true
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
                media: None,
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
        assert!(session.download(url).await.is_err());
    }
}
