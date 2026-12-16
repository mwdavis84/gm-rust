use super::*;
use chat_service::{Draft, Service};
use std::{
    io::{BufRead, BufReader, Write},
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
            let lines: Vec<String> = BufReader::new(&conn)
                .lines()
                .map(Result::unwrap)
                .take_while(|s| !s.is_empty())
                .collect();
            assert_eq!(lines[0], format!("GET /v3/{path} HTTP/1.1"));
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
    assert!(!svc.capabilities().send);
    assert!(svc.send(id, Draft::default()).await.is_err());
    assert!(svc.set_liked(id, "100", true).await.is_err());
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
