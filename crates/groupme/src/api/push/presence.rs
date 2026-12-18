//! Ephemeral activity shares the account's Bayeux client. Never queue drafts.
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet, HashSet},
    sync::RwLock,
    time::{Instant as Clock, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{broadcast, watch};

pub(in crate::api) struct Hub {
    visible: watch::Sender<BTreeMap<String, bool>>,
    pulses: broadcast::Sender<(String, Clock)>,
    accepted: RwLock<HashSet<String>>,
    requests: RwLock<HashSet<String>>,
}
impl Default for Hub {
    fn default() -> Self {
        Self {
            visible: watch::channel(Default::default()).0,
            pulses: broadcast::channel(8).0,
            accepted: Default::default(),
            requests: Default::default(),
        }
    }
}

#[tokio::test]
async fn control_keeps_batched_posts_and_releases_hidden_group() {
    use std::{
        io::{BufRead, BufReader, Read, Write},
        net::TcpListener,
    };
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut s = Session::new("fixture").unwrap();
    s.base = format!("http://{}/faye", socket.local_addr().unwrap());
    s.http = Client::builder().no_proxy().build().unwrap();
    s.account.user_id.set("42".into()).unwrap();
    let worker = std::thread::spawn(move || {
        for kind in ["/meta/subscribe", "/meta/unsubscribe"] {
            let (mut stream, _) = socket.accept().unwrap();
            let mut input = BufReader::new(&stream);
            let mut len = 0;
            for line in input
                .by_ref()
                .lines()
                .map(Result::unwrap)
                .take_while(|l| !l.is_empty())
            {
                if let Some(n) = line.to_lowercase().strip_prefix("content-length: ") {
                    len = n.parse().unwrap();
                }
            }
            let mut bytes = vec![0; len];
            input.read_exact(&mut bytes).unwrap();
            let packet: Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(packet[0]["channel"], kind);
            assert_eq!(packet[0]["subscription"], "/group/7");
            assert_eq!(packet[0]["clientId"], "abc");
            let body=json!([{"channel":kind,"successful":true},{"channel":"/user/42","data":{"type":"line.update","subject":{"group_id":"7"}}}]).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let (tx, mut rx) = tokio::sync::mpsc::channel(4);
    s.watch(vec![("7".into(), false)]);
    tokio::select! {
    _=s.channels("abc","/user/42",&tx)=>panic!("disconnected"),
    _=async{
    assert!(matches!(rx.recv().await,Some(Live::Changed(_))));
    s.watch(vec![]);
    assert!(matches!(rx.recv().await,Some(Live::Changed(_))));
    }=>{},
    _=sleep(Duration::from_secs(5))=>panic!("timeout")
    }
    worker.join().unwrap();
}

#[tokio::test]
async fn visible_channel_rejects_old_self_and_unrelated_frames() {
    let s = Session::new("fixture").unwrap();
    s.account.user_id.set("42".into()).unwrap();
    s.approve_inbox(HashSet::from(["dm:99".into()]));
    s.watch(vec![("dm:99".into(), false)]);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let typing = |uid: &str, t: u64| {
        s.activity_event("/user/42",&json!({"channel":"/direct_message/42_99","data":{"type":"typing","user_id":uid,"started":t}}))
    };
    assert!(typing("42", now).is_none());
    assert!(typing("99", now - 5000).is_none());
    assert!(typing("88", now).is_none());
    assert!(matches!(typing("99", now), Some(Live::Typing(..))));
    let seen = |key: &str| {
        s.activity_event("/user/42",&json!({"channel":"/user/42","data":{"type":"read_receipt","subject":{"userId":"99","chat_id":key,"messageId":"123","read_at":120}}}))
    };
    assert!(seen("42+88").is_none());
    assert!(matches!(seen("42+99"), Some(Live::Seen(..))));
    s.watch(vec![]);
    assert!(typing("99", now).is_none());
    assert!(seen("42+99").is_none());
}
impl Session {
    pub(in crate::api) fn block_request(&self, id: &str) {
        self.account
            .activity
            .requests
            .write()
            .unwrap()
            .insert(id.into());
        self.account
            .activity
            .visible
            .send_if_modified(|v| v.remove(id).is_some());
    }
    pub(in crate::api) fn approve_inbox(&self, ids: HashSet<String>) {
        *self.account.activity.accepted.write().unwrap() = ids;
        self.account.activity.visible.send_if_modified(|v| {
            let n = v.len();
            v.retain(|id, _| self.allowed(id));
            n != v.len()
        });
    }
    pub(crate) fn allowed(&self, id: &str) -> bool {
        let hub = &self.account.activity;
        self.conversation_key(id).is_ok()
            && (!id.starts_with("dm:")
                || (hub.accepted.read().unwrap().contains(id)
                    && !hub.requests.read().unwrap().contains(id)))
    }
    pub(crate) fn watch(&self, visible: Vec<(String, bool)>) {
        self.account.activity.visible.send_if_modified(|old| {
            let next = visible
                .into_iter()
                .filter(|(id, _)| self.allowed(id))
                .collect();
            if *old == next {
                false
            } else {
                *old = next;
                true
            }
        });
    }
    pub(crate) fn signal(&self, id: &str) {
        let hub = &self.account.activity;
        if hub.visible.borrow().get(id) == Some(&true) && self.allowed(id) {
            let _ = hub.pulses.send((id.into(), Clock::now()));
        }
    }
    fn topic(&self, id: &str) -> Option<String> {
        let key = self.conversation_key(id).ok()?;
        Some(if id.starts_with("dm:") {
            format!("/direct_message/{}", key.replace('+', "_"))
        } else {
            format!("/group/{key}")
        })
    }
    // Send control requests separately so a long poll never holds up a window close.
    async fn control(
        &self,
        client: &str,
        channel: &str,
        tx: &Sender<Live>,
        mut packet: Value,
    ) -> Option<()> {
        packet["clientId"] = json!(client);
        packet["ext"] = json!({"access_token":self.token.to_str().ok()?,"timestamp":SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs()});
        let expected = packet["channel"].clone();
        let reply = self.exchange(&mut None, Some(packet)).await?;
        for r in &reply {
            if let Some(event) = self.event(channel, r) {
                tx.send(event).await.ok()?;
            }
        }
        reply
            .iter()
            .any(|r| r["channel"] == expected && r["successful"] == true)
            .then_some(())
    }
    pub(super) async fn channels(&self, client: &str, channel: &str, tx: &Sender<Live>) {
        let mut published = BTreeMap::<String, Clock>::new();
        let hub = &self.account.activity;
        let mut visible = hub.visible.subscribe();
        let mut pulses = hub.pulses.subscribe();
        let mut active = BTreeSet::<String>::new();
        loop {
            let desired: BTreeSet<_> = visible
                .borrow_and_update()
                .keys()
                .filter_map(|id| self.topic(id))
                .collect();
            for topic in active.clone().difference(&desired) {
                if self
                    .control(
                        client,
                        channel,
                        tx,
                        json!({"channel":"/meta/unsubscribe","subscription":topic}),
                    )
                    .await
                    .is_some()
                {
                    active.remove(topic);
                }
            }
            for topic in desired.difference(&active.clone()) {
                if visible.has_changed().unwrap_or(true) {
                    break;
                }
                if self
                    .control(
                        client,
                        channel,
                        tx,
                        json!({"channel":"/meta/subscribe","subscription":topic}),
                    )
                    .await
                    .is_some()
                {
                    active.insert(topic.clone());
                }
            }
            tokio::select! {
                _=visible.changed()=>continue,
                _=sleep(Duration::from_secs(15)),if active!=desired=>continue,
                event=pulses.recv()=>{
                    let Ok((id,at))=event else {continue};
                    let Ok(now)=SystemTime::now().duration_since(UNIX_EPOCH) else {continue};
                    let age=at.elapsed();
                    published.retain(|_,time|time.elapsed()<Duration::from_secs(5));
                    if age>=Duration::from_secs(5) || published.contains_key(&id)
                        || visible.borrow().get(&id)!=Some(&true) || !self.allowed(&id){continue;}
                    let Some(topic)=self.topic(&id).filter(|t|active.contains(t)) else {continue};
                    let data=json!({"type":"typing","user_id":self.account.user_id.get(),"started":now.saturating_sub(age).as_millis() as u64});
                    published.insert(id,Clock::now());
                    self.control(client,channel,tx,json!({"channel":topic,"data":data})).await;
                }
            }
        }
    }
    pub(super) fn activity_event(&self, user_channel: &str, frame: &Value) -> Option<Live> {
        let data = &frame["data"];
        let channel = frame["channel"].as_str()?;
        let visible = self.account.activity.visible.borrow();
        match data["type"].as_str()? {
            "typing" => {
                let (id, _) = visible
                    .iter()
                    .find(|(id, _)| self.topic(id).as_deref() == Some(channel))?;
                let uid = data["user_id"].as_str()?;
                numeric(uid).ok()?;
                if !self.allowed(id)
                    || uid == self.account.user_id.get()?
                    || id.strip_prefix("dm:").is_some_and(|peer| peer != uid)
                {
                    return None;
                }
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .ok()?
                    .as_millis() as u64;
                let start = data["started"].as_u64()?;
                if start.abs_diff(now) >= 5000 {
                    return None;
                }
                Some(Live::Typing(
                    id.clone(),
                    uid.into(),
                    Clock::now() + Duration::from_millis(5000 - now.saturating_sub(start)),
                ))
            }
            "read_receipt" => {
                let r = &data["subject"];
                let peer = r["user_id"].as_str().or_else(|| r["userId"].as_str())?;
                let id = format!("dm:{peer}");
                let mid = r["message_id"]
                    .as_str()
                    .or_else(|| r["messageId"].as_str())?;
                numeric(mid).ok()?;
                if !visible.contains_key(&id)
                    || !self.allowed(&id)
                    || r["read_at"].as_u64()? == 0
                    || r["chat_id"] != self.conversation_key(&id).ok()?
                    || (channel != user_channel && channel != self.topic(&id)?)
                {
                    return None;
                }
                Some(Live::Seen(id, mid.into()))
            }
            _ => None,
        }
    }
    pub(crate) async fn receipt(&self, id: &str, mid: &str) -> Result<(), String> {
        numeric(mid)?;
        if !id.starts_with("dm:")
            || !self.allowed(id)
            || !self.account.activity.visible.borrow().contains_key(id)
        {
            return Err("Unavailable".into());
        }
        let chat = self.conversation_key(id)?;
        let result = self
            .http
            .post(format!("{}/read_receipts", self.api_host("v2")))
            .header("X-Access-Token", self.token.clone())
            .json(&json!({"read_receipt":{"chat_id":chat,"message_id":mid}}))
            .authed(self)
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|_| "Unavailable")?
            .json::<Value>()
            .await
            .map_err(|_| "Unknown response")?;
        let r = &result["read_receipt"];
        if r["chat_id"] == chat
            && r["message_id"] == mid
            && r["user_id"].as_str() == self.account.user_id.get().map(String::as_str)
            && r["read_at"].as_u64().unwrap_or_default() > 0
        {
            Ok(())
        } else {
            Err("Unconfirmed receipt".into())
        }
    }
}
