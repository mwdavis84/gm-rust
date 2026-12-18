use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Presence {
    pub share: bool,
    pub display: bool,
    pub seen: Option<String>,
    pub result: Option<(String, &'static str)>,
    pub(super) typing: HashMap<String, Instant>,
    sent: Option<Instant>,
}
#[derive(Clone)]
pub enum Action {
    Tick,
    Share(bool),
    Display(bool),
    Send(String),
    Result(String, bool),
}

#[test]
fn pulse_requires_consent_and_five_seconds() {
    let mut state = Presence::default();
    let now = Instant::now();
    assert!(!state.pulse(now));
    state.share = true;
    assert!(state.pulse(now));
    assert!(!state.pulse(now + Duration::from_secs(4)));
    assert!(state.pulse(now + Duration::from_secs(5)));
}
impl Presence {
    fn pulse(&mut self, now: Instant) -> bool {
        if !self.share
            || self
                .sent
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(5))
        {
            return false;
        }
        self.sent = Some(now);
        true
    }
    pub(super) fn posted(&mut self, user: &str) {
        self.typing.remove(user);
    }
}
impl Chat {
    pub fn activity_label(&self) -> String {
        let mut users = self.presence.typing.keys();
        if self.presence.typing.len() > 1 {
            return format!("{} people are typing…", self.presence.typing.len());
        }
        if let Some(uid) = users.next() {
            if self.peer.as_ref() == Some(uid) {
                return "Typing…".into();
            }
            let name = self
                .members
                .iter()
                .flatten()
                .find(|u| &u.id == uid)
                .map(|u| u.name.as_str())
                .or_else(|| {
                    self.entries
                        .iter()
                        .rev()
                        .find(|e| &e.author == uid)
                        .map(|e| e.name.as_str())
                })
                .unwrap_or("Someone");
            return format!("{name} is typing…");
        }
        if self.presence.display
            && let Some(mid) = &self.presence.seen
            && let Some(e) = self.entries.iter().find(|e| {
                &e.id == mid && e.mine && matches!(e.kind, chat_service::MessageKind::Normal)
            })
        {
            return format!("Seen · {}", e.body.chars().take(26).collect::<String>());
        }
        self.subtitle.clone()
    }
    pub fn receipt_target(&self) -> Option<&Entry> {
        let peer = self.peer.as_ref()?;
        self.entries.back().filter(|e| {
            &e.author == peer
                && !e.mine
                && matches!(e.kind, chat_service::MessageKind::Normal)
                && self.latest().is_some_and(|m| m.id == e.id)
        })
    }
}

impl App {
    fn watching(&self, i: usize) -> bool {
        (self.showing(self.main, i) || self.windows.values().any(|v| *v == i))
            && self
                .chats
                .get(i)
                .is_some_and(|c| !c.archived && self.active.service.activity_available(&c.id))
    }
    pub(super) fn visible_activity(&self) -> Vec<(String, bool)> {
        let mut indices = std::iter::once(self.current)
            .chain(self.windows.values().copied())
            .collect::<Vec<_>>();
        indices.sort_unstable();
        indices.dedup();
        indices
            .into_iter()
            .filter(|&i| self.watching(i))
            .map(|i| {
                let c = &self.chats[i];
                (
                    c.id.clone(),
                    c.presence.share && c.can_post(&self.active.me.id),
                )
            })
            .collect()
    }
    pub(super) fn activity_subscription(&self) -> Subscription<Msg> {
        self.active.service.watch_activity(self.visible_activity());
        if self.chats.iter().any(|c| !c.presence.typing.is_empty()) {
            iced::time::every(Duration::from_millis(500)).map(|_| Msg::Presence(0, 0, Action::Tick))
        } else {
            Subscription::none()
        }
    }
    pub(super) fn draft_activity(&mut self, i: usize, value: &str) {
        let c = &self.chats[i];
        if c.presence.share
            && c.draft != value
            && !value.trim().is_empty()
            && self.quiet(i)
            && self.watching(i)
            && c.can_post(&self.active.me.id)
            && self.chats[i].presence.pulse(Instant::now())
        {
            self.active.service.typing(&self.chats[i].id);
        }
    }
    pub(super) fn incoming_activity(&mut self, id: String, uid: String, until: Instant) {
        if let Some(i) = self.chats.iter().position(|c| c.id == id)
            && self.watching(i)
            && uid != self.active.me.id
            && until > Instant::now()
        {
            let c = &mut self.chats[i];
            if c.group || c.peer.as_ref() == Some(&uid) {
                c.presence.typing.insert(uid, until);
            }
        }
    }
    pub(super) fn seen(&mut self, id: String, mid: String) {
        if let Some(i) = self.chats.iter().position(|c| c.id == id)
            && self.watching(i)
        {
            let c = &mut self.chats[i];
            if c.peer.is_some()
                && c.presence.display
                && c.entries
                    .iter()
                    .rev()
                    .find(|e| e.id == mid || Some(&e.id) == c.presence.seen.as_ref())
                    .is_some_and(|e| e.id == mid && e.mine)
            {
                c.presence.seen = Some(mid);
            }
        }
    }
    pub(super) fn expire(&mut self, now: Instant) {
        for i in 0..self.chats.len() {
            if !self.chats[i].presence.typing.is_empty() {
                let visible = self.watching(i);
                self.chats[i]
                    .presence
                    .typing
                    .retain(|_, until| visible && *until > now);
            }
        }
    }
    pub(super) fn presence_action(&mut self, epoch: u64, i: usize, a: Action) -> Task<Msg> {
        if matches!(a, Action::Tick) {
            self.expire(Instant::now());
            return Task::none();
        }
        if epoch != self.epoch || i >= self.chats.len() {
            return Task::none();
        }
        if let Action::Result(mid, ok) = a {
            self.chats[i].presence.result = Some((
                mid,
                if ok {
                    "Receipt shared"
                } else {
                    "Receipt unconfirmed"
                },
            ));
            return Task::none();
        }
        if !self.watching(i) {
            return Task::none();
        }
        let c = &mut self.chats[i];
        match a {
            Action::Share(on) => c.presence.share = on,
            Action::Display(on) => {
                c.presence.display = on;
                c.presence.seen = None;
            }
            Action::Send(mid)
                if c.receipt_target().is_some_and(|e| e.id == mid)
                    && !c
                        .presence
                        .result
                        .as_ref()
                        .is_some_and(|(m, s)| m == &mid || *s == "Sharing…") =>
            {
                c.presence.result = Some((mid.clone(), "Sharing…"));
                let id = c.id.clone();
                let service = self.active.service.clone();
                return Task::perform(
                    async move {
                        let ok = service.share_seen(&id, &mid).await.is_ok();
                        Action::Result(mid, ok)
                    },
                    move |a| Msg::Presence(epoch, i, a),
                );
            }
            _ => {}
        }
        Task::none()
    }
}
