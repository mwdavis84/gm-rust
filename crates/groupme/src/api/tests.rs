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

mod account;
mod activity;
mod edits;
mod former_groups_tests;
mod groups;
mod invite_links_tests;
mod media;
mod message_pins_tests;
mod messages;
mod plans;
mod profiles_tests;
