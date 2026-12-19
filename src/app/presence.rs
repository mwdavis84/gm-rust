use super::*;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Preferences {
    pub share: bool,
    pub display: bool,
}

#[derive(Clone)]
pub enum Preference {
    Share(bool),
    Display(bool),
}

#[derive(Default)]
pub struct Presence {
    pub seen: Option<String>,
    pub(super) typing: HashMap<String, Instant>,
    sent: Option<Instant>,
}

#[test]
fn pulse_requires_five_seconds() {
    let mut state = Presence::default();
    let now = Instant::now();
    assert!(state.pulse(now));
    assert!(!state.pulse(now + Duration::from_secs(4)));
    assert!(state.pulse(now + Duration::from_secs(5)));
}
impl Presence {
    fn pulse(&mut self, now: Instant) -> bool {
        if self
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
        if let Some(mid) = &self.presence.seen
            && let Some(e) = self.entries.iter().find(|e| {
                &e.id == mid && e.mine && matches!(e.kind, chat_service::MessageKind::Normal)
            })
        {
            return format!("Read · {}", e.body.chars().take(26).collect::<String>());
        }
        self.subtitle.clone()
    }
}

impl App {
    pub(super) fn set_privacy(&mut self, pref: Preference) {
        match pref {
            Preference::Share(on) => self.desktop.privacy.share = on,
            Preference::Display(on) => {
                self.desktop.privacy.display = on;
                if !on {
                    for chat in &mut self.chats {
                        chat.presence.seen = None;
                    }
                }
            }
        }
    }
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
                    self.desktop.privacy.share && c.can_post(&self.active.me.id),
                )
            })
            .collect()
    }
    pub(super) fn activity_subscription(&self) -> Subscription<Msg> {
        self.active.service.watch_activity(self.visible_activity());
        if self.chats.iter().any(|c| !c.presence.typing.is_empty()) {
            iced::time::every(Duration::from_millis(500)).map(|_| Msg::ExpireTyping)
        } else {
            Subscription::none()
        }
    }
    pub(super) fn draft_activity(&mut self, i: usize, value: &str) {
        let c = &self.chats[i];
        if self.desktop.privacy.share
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
                && self.desktop.privacy.display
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
}
