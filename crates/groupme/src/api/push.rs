//! Bayeux. Keep the subscription scoped to the account, never to a window.
use super::*;
use chat_service::Live;
use futures_util::{SinkExt, StreamExt};
use tokio::{
    sync::mpsc::Sender,
    time::{Instant, sleep, timeout},
};
use tokio_tungstenite::{connect_async, tungstenite::Message as Frame};

mod presence;
pub(super) use presence::Hub;
const FAYE: &str = "https://push.groupme.com/faye";
const WAIT: Duration = Duration::from_secs(70);
type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

impl Session {
    pub(crate) fn ping(&self) {
        self.account.health.notify_one();
    }
    async fn exchange(&self, ws: &mut Option<Socket>, packet: Option<Value>) -> Option<Vec<Value>> {
        if let Some(stream) = ws {
            if let Some(packet) = packet {
                stream
                    .send(Frame::text(json!([packet]).to_string()))
                    .await
                    .ok()?;
            }
            let mut checking = false;
            loop {
                let frame = tokio::select! {
                    _=self.account.health.notified(),if !checking=>{
                        stream.send(Frame::Ping(Default::default())).await.ok()?;
                        checking=true;continue
                    }
                    result=timeout(if checking{Duration::from_secs(8)}else{WAIT},stream.next())=>result.ok()??.ok()?
                };
                match frame {
                    Frame::Pong(_) => checking = false,
                    Frame::Text(text) => return serde_json::from_str(&text).ok(),
                    Frame::Ping(_) => stream.flush().await.ok()?,
                    Frame::Close(_) => return None,
                    _ => continue,
                }
            }
        }
        let packet = packet?;
        let wait = if packet["channel"] == "/meta/connect" {
            WAIT
        } else {
            Duration::from_secs(12)
        };
        let endpoint = FAYE;
        #[cfg(test)]
        let endpoint = if self.base.starts_with("http://127.0.0.1:") {
            &self.base
        } else {
            endpoint
        };
        let request = self
            .http
            .post(endpoint)
            .timeout(wait)
            .json(&[packet])
            .send();
        tokio::pin!(request);
        // A healthy long poll may have no data for the full 30 s advised above.
        // On resume give it a 5 s grace period, without opening a second poll.
        let deadline = Instant::now() + Duration::from_secs(35);
        let response = tokio::select! {
            res=&mut request=>res.ok()?,
            _=self.account.health.notified(),if wait==WAIT=>{
                tokio::time::timeout_at(deadline,request).await.ok()?.ok()?
            }
        };
        response.error_for_status().ok()?.json().await.ok()
    }

    fn event(&self, channel: &str, frame: &Value) -> Option<Live> {
        if let Some(event) = self.activity_event(channel, frame) {
            return Some(event);
        }
        if frame["channel"] != channel {
            return None;
        }
        let data = &frame["data"];
        let post = &data["subject"];
        if matches!(
            data["type"].as_str(),
            Some("direct_message.create" | "direct_message.update")
        ) {
            let me = self.account.user_id.get()?;
            let sender = post["sender_id"]
                .as_str()
                .or_else(|| post["user_id"].as_str())?;
            let peer = if sender == "system" {
                let (a, b) = post["conversation_id"].as_str()?.split_once('+')?;
                if a == me {
                    b
                } else if b == me {
                    a
                } else {
                    return None;
                }
            } else if sender == me {
                post["recipient_id"].as_str()?
            } else {
                sender
            };
            numeric(peer).ok()?;
            let id = format!("dm:{peer}");
            if let Some(key) = post["conversation_id"].as_str() {
                self.remember_key(peer, key)
            }
            let message = serde_json::from_value::<Post>(post.clone()).ok()?;
            let m = self.convert(&id, vec![message]).pop()?;
            self.advance_count(&id, &m.id);
            return Some(Live::Message(id, Box::new(m)));
        }
        if data["type"] == "poll.vote" {
            let poll = &post["poll"]["data"];
            let group = poll["conversation_id"]
                .as_str()
                .or_else(|| post["group_id"].as_str())?;
            numeric(group).ok()?;
            return Some(Live::PlanChanged(
                group.into(),
                chat_service::PlanKey(chat_service::Section::Polls, poll["id"].as_str()?.into()),
            ));
        }
        let id = post["group_id"]
            .as_str()
            .or_else(|| data["group_id"].as_str())
            .or_else(|| post["conversation_id"].as_str())?;
        numeric(id).ok()?;
        match data["type"].as_str()? {
            "line.update"
                if post["event"]["type"] == "message.update" || post["updated_at"].is_number() =>
            {
                let Ok(p) = serde_json::from_value::<Post>(post.clone()) else {
                    return Some(Live::Changed(id.into()));
                };
                let m = self.convert(id, vec![p]).pop()?;
                if m.edited.is_none() {
                    return Some(Live::Changed(id.into()));
                }
                Some(Live::Message(id.into(), Box::new(m)))
            }
            "line.create" => {
                let Ok(p) = serde_json::from_value::<Post>(post.clone()) else {
                    return Some(Live::Changed(id.into()));
                };
                let m = self.convert(id, vec![p]).pop()?;
                self.advance_count(id, &m.id);
                Some(Live::Message(id.into(), Box::new(m)))
            }
            "like.create" | "like.destroy" | "line.update" | "line.destroy" | "line.delete"
            | "reaction.create" | "reaction.destroy" => Some(Live::Changed(id.into())),
            _ => None,
        }
    }

    async fn session(&self, tx: &Sender<Live>, socket: bool) -> Option<()> {
        let user = self.account.user_id.get()?;
        numeric(user).ok()?;
        let channel = format!("/user/{user}");
        let mut ws = if socket {
            Some(
                timeout(
                    Duration::from_secs(10),
                    connect_async("wss://push.groupme.com/faye"),
                )
                .await
                .ok()?
                .ok()?
                .0,
            )
        } else {
            None
        };
        let handshake = json!({
            "channel":"/meta/handshake", "version":"1.0",
            "supportedConnectionTypes":["long-polling","websocket"], "id":"1"
        });
        let reply = timeout(
            Duration::from_secs(12),
            self.exchange(&mut ws, Some(handshake)),
        )
        .await
        .ok()??;
        let hello = reply
            .iter()
            .find(|r| r["channel"] == "/meta/handshake" && r["successful"] == true)?;
        let client = hello["clientId"].as_str()?;
        let kind = if socket { "websocket" } else { "long-polling" };
        if !hello["supportedConnectionTypes"]
            .as_array()?
            .iter()
            .any(|t| t == kind)
        {
            return None;
        }
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs();
        let subscribe = json!({
            "channel":"/meta/subscribe", "clientId":client, "subscription":channel, "id":"2",
            "ext":{"access_token":self.token.to_str().ok()?,"timestamp":now}
        });
        let sub = timeout(
            Duration::from_secs(12),
            self.exchange(&mut ws, Some(subscribe)),
        )
        .await
        .ok()??;
        if !sub
            .iter()
            .any(|r| r["channel"] == "/meta/subscribe" && r["successful"] == true)
        {
            return None;
        }

        let receive = async {
            let mut seq = 2_u64;
            let mut connect = true;
            let mut ready = false;
            for r in sub {
                if let Some(event) = self.event(&channel, &r) {
                    tx.send(event).await.ok()?;
                }
            }
            loop {
                let request = if connect {
                    seq += 1;
                    let mut packet = json!({"channel":"/meta/connect","clientId":client,"connectionType":kind,"id":seq.to_string()});
                    packet["advice"] = json!({"timeout":if ready{30000}else{0}});
                    Some(packet)
                } else {
                    None
                };
                let frames = self.exchange(&mut ws, request).await?;
                connect = !socket;
                let mut delay = 0;
                for r in frames {
                    if r["channel"] == "/meta/connect" {
                        if r["successful"] != true
                            || matches!(
                                r["advice"]["reconnect"].as_str(),
                                Some("none" | "handshake")
                            )
                        {
                            return None;
                        }
                        if !ready {
                            ready = true;
                            tx.send(Live::Connected).await.ok()?;
                        }
                        delay = r["advice"]["interval"]
                            .as_u64()
                            .unwrap_or_default()
                            .min(60_000);
                        connect = true;
                    } else if let Some(event) = self.event(&channel, &r) {
                        tx.send(event).await.ok()?;
                    }
                }
                if connect {
                    sleep(Duration::from_millis(delay.max(100))).await
                }
            }
        };
        tokio::select! { r=receive=>r, _=self.channels(client,&channel,tx)=>None }
    }

    pub(crate) async fn push_loop(&self, tx: Sender<Live>) {
        let mut backoff = 1;
        let mut last_refresh = Instant::now();
        loop {
            for socket in [true, false] {
                let start = Instant::now();
                tokio::select! {_ = tx.closed()=>return,_ = self.session(&tx,socket)=>{}}
                if tx.send(Live::Reconnecting).await.is_err() {
                    return;
                }
                if start.elapsed().as_secs() > 90 {
                    backoff = 1
                }
            }
            if last_refresh.elapsed().as_secs() > 30 {
                last_refresh = Instant::now();
                if tx.send(Live::Resync).await.is_err() {
                    return;
                }
            }
            tokio::select! {
                _=sleep(Duration::from_secs(backoff))=>{},
                _=self.account.health.notified()=>{},
                _=tx.closed()=>return,
            }
            backoff = (backoff * 2).min(60);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_push_uses_the_other_party_for_both_directions() {
        let s = Session::new("fixture").unwrap();
        s.account.user_id.set("42".into()).ok().unwrap();
        for (sender, recipient) in [("42", "9"), ("9", "42")] {
            let frame = json!({"channel":"/user/42","data":{"type":"direct_message.create","subject":{"id":"200","sender_id":sender,"recipient_id":recipient,"created_at":20,"text":"hello"}}});
            assert!(
                matches!(s.event("/user/42",&frame),Some(Live::Message(id,m)) if id=="dm:9"&&m.author.id==sender)
            );
        }
    }
    #[test]
    fn edit_notices_are_routed_to_their_group_or_dm_peer() {
        use chat_service::MessageKind;
        let s = Session::new("fixture").unwrap();
        s.account.user_id.set("42".into()).unwrap();
        for (kind, chat, conversation) in [
            ("line.create", "9", "9"),
            ("direct_message.create", "dm:9", "9+42"),
        ] {
            let frame = json!({"channel":"/user/42","data":{"type":kind,"subject":{
                "conversation_id":conversation,"id":"200","sender_id":"system","created_at":20,
                "event":{"type":"message.update","data":{"message_id":"100","sender_id":"9","updated_at":19,"message":{"text":"fixed"}}}
            }}});
            assert!(
                matches!(s.event("/user/42",&frame),Some(Live::Message(id,m)) if id==chat && m.kind==MessageKind::Edit("100".into()) && m.edited.unwrap().at==19)
            );
        }
    }
    #[test]
    fn only_routes_messages_for_our_channel() {
        let s = Session::new("fixture").unwrap();
        let frame = json!({"channel":"/user/1","data":{"type":"line.create","subject":{"id":"9","group_id":"2","created_at":42,"text":"Hello"}}});
        assert!(s.event("/user/2", &frame).is_none());
        assert!(
            matches!(s.event("/user/1",&frame),Some(Live::Message(id,m)) if id=="2"&&m.body=="Hello")
        );
    }

    #[tokio::test]
    async fn long_poll_handles_batched_messages_and_pings() {
        use std::{
            io::{BufRead, BufReader, Read, Write},
            net::TcpListener,
        };
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut s = Session::new("synthetic").unwrap();
        s.base = format!("http://{}/faye", socket.local_addr().unwrap());
        s.http = Client::builder().no_proxy().build().unwrap();
        s.account.user_id.set("1".into()).ok().unwrap();
        let worker = std::thread::spawn(move || {
            for (kind, response) in [
                (
                    "handshake",
                    json!([{"channel":"/meta/handshake","clientId":"abc","successful":true,"supportedConnectionTypes":["long-polling"]}]),
                ),
                (
                    "subscribe",
                    json!([{"channel":"/meta/subscribe","successful":true}]),
                ),
                (
                    "connect",
                    json!([{"channel":"/meta/connect","successful":true},{"channel":"/user/1","data":{"ping":true}},
                    {"channel":"/user/1","data":{"type":"line.create","subject":{"id":"33","group_id":"12","created_at":55,"text":"Fixture"}}}]),
                ),
            ] {
                let (mut conn, _) = socket.accept().unwrap();
                let mut reader = BufReader::new(&conn);
                let lines: Vec<_> = reader
                    .by_ref()
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|s| !s.is_empty())
                    .collect();
                let len = lines
                    .iter()
                    .find_map(|s| {
                        s.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap();
                let mut data = vec![0; len];
                reader.read_exact(&mut data).unwrap();
                let input: Value = serde_json::from_slice(&data).unwrap();
                assert_eq!(input[0]["channel"], format!("/meta/{kind}"));
                if kind == "subscribe" {
                    assert_eq!(input[0]["subscription"], "/user/1");
                    assert_eq!(input[0]["ext"]["access_token"], "synthetic")
                }
                if kind == "connect" {
                    assert_eq!(input[0]["connectionType"], "long-polling")
                }
                let body = response.to_string();
                write!(
                    conn,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        tokio::select! {_=s.session(&tx,false)=>panic!("disconnected"),_=async{
            assert!(matches!(rx.recv().await,Some(Live::Connected)));
            assert!(matches!(rx.recv().await,Some(Live::Message(id,m)) if id=="12" && m.id=="33"));
        }=>{},_=sleep(Duration::from_secs(5))=>panic!("timeout")}
        worker.join().unwrap()
    }
}
