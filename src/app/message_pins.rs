use super::*;
use chat_service::PinnedMessage;
use desktop::Panel;
use std::time::Instant;

#[derive(Default)]
pub struct Pins {
    pub rows: Vec<PinnedMessage>,
    pub busy: bool,
    pub loaded: bool,
    pub error: String,
    pub dismissed: Option<String>,
    pub(super) request: Option<Instant>,
}
impl Pins {
    pub fn has(&self, id: &str) -> bool {
        self.rows.iter().any(|m| m.id == id)
    }
    pub fn deleted(&mut self, id: &str) {
        if let Some(m) = self.rows.iter_mut().find(|m| m.id == id) {
            m.deleted = true;
            m.text.clear();
        }
    }
}
#[derive(Clone)]
pub enum Op {
    Open(Id, usize),
    Dismiss(Id, usize),
    Refresh(usize),
    Change(Id, usize, String, bool),
    Jump(Id, usize, String),
    Done(
        u64,
        usize,
        Instant,
        Result<Vec<PinnedMessage>, String>,
        Option<(String, bool, Result<(), String>)>,
    ),
}
pub fn msg(op: Op) -> Msg {
    Msg::MessagePins(Box::new(op))
}
impl App {
    pub(super) fn pin_messages(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        if !self.active.service.supports_message_pins() {
            return Task::none();
        }
        let epoch = self.epoch;
        let (i, change) = match op {
            Open(id, i) if self.showing(id, i) => {
                self.fx.menu = None;
                self.desktop.panel = Some((id, Panel::Pinned(i), Instant::now()));
                (i, None)
            }
            Dismiss(id, i) if self.showing(id, i) => {
                let pins = &mut self.chats[i].pins;
                pins.dismissed = pins.rows.first().map(|m| m.id.clone());
                return Task::none();
            }
            Jump(id, i, mid) if self.showing(id, i) => {
                if self.chats[i]
                    .pins
                    .rows
                    .iter()
                    .any(|m| m.id == mid && !m.deleted)
                {
                    self.desktop.panel = None;
                    return self.desktop_action(Command::Jump(id, i, mid));
                }
                return Task::none();
            }
            Change(id, i, mid, set) if self.showing(id, i) => {
                self.fx.menu = None;
                let c = &self.chats[i];
                if !c.can_post(&self.active.me.id)
                    || c.pins.busy
                    || !c.pins.loaded
                    || c.pins.has(&mid) == set
                    || (set && !c.entries.iter().any(|e| e.id == mid && e.can_reply()))
                {
                    return Task::none();
                }
                self.desktop.panel = Some((id, Panel::Pinned(i), Instant::now()));
                (i, Some((mid, set)))
            }
            Refresh(i) => (i, None),
            Done(e, i, t, result, change) if epoch == e => {
                let Some(c) = self.chats.get_mut(i).filter(|c| c.pins.request == Some(t)) else {
                    return Task::none();
                };
                let pins = &mut c.pins;
                pins.request = None;
                pins.busy = false;
                if c.archived {
                    *pins = Pins::default();
                    return Task::none();
                }
                match result {
                    Ok(mut rows) => {
                        for m in &mut rows {
                            if c.erased.contains(&m.id)
                                || c.entries.iter().any(|e| {
                                    e.id == m.id && e.kind == chat_service::MessageKind::Deleted
                                })
                            {
                                m.deleted = true;
                                m.text.clear();
                            }
                        }
                        pins.loaded = true;
                        pins.rows = rows;
                        if pins.rows.first().map(|m| &m.id) != pins.dismissed.as_ref() {
                            pins.dismissed = None;
                        }
                        if let Some((id, set, write)) = change
                            && pins.has(&id) != set
                        {
                            pins.error = write.err().unwrap_or_else(|| {
                                "Pin change not confirmed. Refresh to check.".into()
                            });
                        }
                    }
                    Err(reason) => {
                        pins.loaded = false;
                        pins.error = change.and_then(|(_, _, r)| r.err()).unwrap_or(reason);
                    }
                }
                return Task::none();
            }
            _ => return Task::none(),
        };
        let Some(c) = self
            .chats
            .get_mut(i)
            .filter(|c| !c.archived && !c.pins.busy)
        else {
            return Task::none();
        };
        let t = Instant::now();
        c.pins.request = Some(t);
        c.pins.busy = true;
        c.pins.error.clear();
        let chat = c.id.clone();
        let service = self.active.service.clone();
        Task::perform(
            async move {
                let write = if let Some((id, set)) = change {
                    let result = service.set_message_pin(&chat, &id, set).await;
                    Some((id, set, result))
                } else {
                    None
                };
                (service.message_pins(&chat).await, write)
            },
            move |(r, w)| msg(Done(epoch, i, t, r, w)),
        )
    }
}
