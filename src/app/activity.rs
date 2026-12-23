use super::*;
use chat_service::{LinkPreview, Live};
use iced::{Point, Rectangle, window::Id};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};

pub type Offsets = Rc<RefCell<HashMap<(Id, usize), f32>>>;
pub type Pointers = Rc<RefCell<HashMap<Id, (Point, Rectangle)>>>;
pub enum Menu {
    Message {
        mid: String,
        body: String,
        media: Option<Media>,
    },
    Viewer,
}
#[derive(Default)]
pub struct Activity {
    pub picker_search: String,
    pub pointers: Pointers,
    pub away: HashSet<Id>,
    pub moving: HashSet<Id>,
    pub unfocused: HashSet<Id>,
    pub offsets: Offsets,
    pub awaiting_bottom: HashSet<Id>,
    pub cancelled_unread: HashSet<Id>,
    pub returns: HashMap<Id, Rc<std::cell::Cell<f32>>>,
    pub restore: HashMap<Id, f32>,
    pub jump_error: HashMap<Id, &'static str>,
    pub jumps: HashMap<Id, (u64, Option<String>)>,
    pub menu: Option<(Id, Point, Menu)>,
    pub hover_version: u64,
    pub hover: Option<(Id, Point, usize, String, Icon)>,
    pub burst: Option<(Id, Point, Icon, Instant)>,
    pub previews: HashMap<String, Option<LinkPreview>>,
    pub refreshing: bool,
    pub pulling: bool,
    pub reconnecting: bool,
    sequence: u64,
}
impl Activity {
    pub fn jump(&mut self, id: Id, to: Option<String>) {
        self.sequence += 1;
        self.awaiting_bottom.remove(&id);
        self.cancelled_unread.remove(&id);
        self.restore.remove(&id);
        self.jump_error.remove(&id);
        if to.is_none() {
            self.returns.remove(&id);
        }
        self.jumps.insert(id, (self.sequence, to));
    }
    pub fn point(&self, id: Id) -> Point {
        self.pointers
            .borrow()
            .get(&id)
            .map(|v| v.0)
            .unwrap_or_default()
    }
    pub fn leave(&mut self) -> Task<Msg> {
        self.hover_version += 1;
        let generation = self.hover_version;
        Task::perform(
            tokio::time::sleep(std::time::Duration::from_millis(200)),
            move |_| Msg::EndHover(generation),
        )
    }
    pub fn clear(&mut self, id: Id) {
        self.away.remove(&id);
        self.moving.remove(&id);
        self.awaiting_bottom.remove(&id);
        self.cancelled_unread.remove(&id);
        self.jumps.remove(&id);
        self.restore.remove(&id);
        self.returns.remove(&id);
        self.jump_error.remove(&id);
        self.menu = None;
        self.hover = None;
        self.burst = None;
    }
}
struct Feed(u64, Service);
impl std::hash::Hash for Feed {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state)
    }
}
fn stream(feed: &Feed) -> impl iced::futures::Stream<Item = Msg> + use<> {
    let service = feed.1.clone();
    let epoch = feed.0;
    iced::stream::channel(64, async move |mut output| {
        use iced::futures::SinkExt;
        let (tx, mut rx) = tokio::sync::mpsc::channel(64);
        let events = service.listen(tx);
        tokio::pin!(events);
        loop {
            tokio::select! {
                _=&mut events=>break,
                event=rx.recv()=>{let Some(event)=event else{break};
                    if output.send(Msg::Live(epoch,event)).await.is_err(){break}
                }
            }
        }
    })
}
impl App {
    pub(super) fn message_menu(
        &mut self,
        id: Id,
        mid: String,
        at: Point,
        media: Option<Media>,
    ) -> bool {
        let Some(entry) = self
            .chats
            .get(self.index(id))
            .and_then(|c| c.entries.iter().find(|m| m.id == mid))
        else {
            return false;
        };
        self.fx.hover = None;
        self.fx.menu = Some((
            id,
            at,
            Menu::Message {
                mid,
                body: entry.menu_text(),
                media,
            },
        ));
        true
    }

    pub(super) fn feed(&self) -> Subscription<Msg> {
        Subscription::run_with(Feed(self.epoch, self.active.service.clone()), stream)
    }
    fn viewing(&self, i: usize) -> bool {
        std::iter::once(self.main)
            .chain(self.windows.keys().copied())
            .any(|id| {
                self.showing(id, i)
                    && (id != self.main || !self.desktop.calendar.open)
                    && !self.fx.unfocused.contains(&id)
                    && !self.layers.open(id)
                    && !self.desktop.seeking.contains_key(&id)
                    && !self.fx.returns.contains_key(&id)
                    && !self.fx.awaiting_bottom.contains(&id)
                    && !self.fx.cancelled_unread.contains(&id)
                    && !self.fx.away.contains(&id)
                    && !self.fx.moving.contains(&id)
            })
    }
    pub(crate) fn read(&mut self, i: usize) -> Task<Msg> {
        if !self.viewing(i) || self.chats[i].reminder.is_some() {
            return Task::none();
        }
        let c = &self.chats[i];
        if !c.loaded || matches!(c.inbox_head, InboxHead::Summary(_)) {
            // A cached page may end before the current read marker.
            return Task::none();
        }
        let dismiss = self.dismiss_notices(std::iter::once(i));
        let c = &mut self.chats[i];
        c.unread = 0;
        c.set_boundary(None);
        let Some(last) = c.entries.back().map(|m| m.id.clone()) else {
            return dismiss;
        };
        if c.last_read.as_ref() == Some(&last) {
            return dismiss;
        }
        c.last_read = Some(last.clone());
        let key = c.id.clone();
        let service = self.active.service.clone();
        Task::batch([
            dismiss,
            Task::future(async move {
                service.mark_read(&key, &last).await;
                Msg::Done
            }),
        ])
    }
    pub(super) fn arrival(&mut self, i: usize, m: Message) -> Task<Msg> {
        let visible = self.viewing(i);
        let c = &mut self.chats[i];
        // A push echo may beat the POST response. Only match the exact local send.
        c.acknowledge(&m, &self.active.me.id);
        if matches!(m.kind, chat_service::MessageKind::Edit(_)) {
            c.receive_edit(m);
            return Task::none();
        }
        if !c.known.insert(m.id.clone()) {
            return Task::none();
        }
        let event = m.kind != chat_service::MessageKind::Normal;
        let duplicate = c.latest().is_some_and(|e| e.id == m.id);
        c.inbox_head = InboxHead::Timeline;
        if c.loading {
            c.arrivals.push(m.clone());
        }
        if !c.loaded {
            c.entries.clear();
        }
        if !duplicate && m.author.id != self.active.me.id && !visible {
            if c.unread == 0 {
                c.set_boundary(Some(m.id.clone()));
            }
            c.unread = c.unread.saturating_add(1)
        }
        if m.media.is_some() {
            c.gallery.incoming(&m);
        }
        self.fx.sequence += 1;
        c.bump = self.fx.sequence;
        c.entries
            .push_back(Entry::from_message(m, &self.active.me.id));
        if !c.revisions.is_empty() {
            c.apply_latest_revision();
        }
        self.organization
            .layout_mut(&self.active.me.id)
            .check(&c.id, c.latest());
        if event {
            c.regroup()
        }
        c.revision += 1;
        if c.loaded {
            c.tail += 1;
        }
        let last = c.entries.len() - 1;
        Task::batch([self.read(i), self.request_details(i, std::iter::once(last))])
    }
    pub(super) fn live(&mut self, event: Live) -> Task<Msg> {
        match event {
            Live::Typing(id, uid, until) => self.incoming_activity(id, uid, until),
            Live::Seen(id, mid) => self.seen(id, mid),
            Live::PlanChanged(chat, key) => {
                if let Some(i) = self.chats.iter().position(|c| c.id == chat)
                    && self.chats[i].board.items.contains_key(&key)
                {
                    return self.planning(planning::Op::Fetch(i, key));
                }
            }
            Live::Connected => {
                if std::mem::take(&mut self.fx.reconnecting) {
                    return self.sync_list();
                }
            }
            Live::Reconnecting => self.fx.reconnecting = true,
            Live::Resync => return self.sync_list(),
            Live::SignedOut => {
                // GroupMe kept rejecting the token, and the service has already
                // forgotten it. Leave the same way Sign out does.
                let leave = self.leave();
                self.status = "GroupMe ended this session. Sign in again.".into();
                return leave;
            }
            Live::Message(id, m) => {
                if let Some(i) = self.chats.iter().position(|c| c.id == id) {
                    if self.chats[i].archived {
                        return Task::none();
                    }
                    self.chats[i].acknowledge(&m, &self.active.me.id);
                    if matches!(m.kind, chat_service::MessageKind::Edit(_)) || m.edited.is_some() {
                        self.chats[i].receive_edit(*m);
                        return Task::none();
                    }
                    self.chats[i].presence.posted(&m.author.id);
                    if let chat_service::MessageKind::Deletion(target) = &m.kind {
                        self.chats[i].deleted(target);
                        self.chats[i].regroup();
                        return Task::none();
                    }
                    if self.chats[i].known.contains(&m.id)
                        || self.chats[i].latest().is_some_and(|e| e.id == m.id)
                    {
                        return Task::none();
                    }
                    use chat_service::MessageKind as K;
                    let membership = matches!(
                        m.kind,
                        K::Joined | K::Removed | K::Left | K::System | K::Update(_)
                    );
                    let topics = if membership {
                        self.invalidate_topics(i)
                    } else {
                        Task::none()
                    };
                    let refresh = if matches!(m.kind, K::Update(chat_service::GroupUpdate::Like))
                        && self.chats[i].group
                    {
                        self.sync_list()
                    } else if membership && self.chats[i].group {
                        self.chats[i].members = None;
                        self.desktop.shared.clear();
                        if self.recipient_roster() == Some(i)
                            || (self.desktop.open && self.current == i)
                            || self.windows.values().any(|j| *j == i)
                        {
                            self.roster(i)
                        } else {
                            Task::none()
                        }
                    } else {
                        Task::none()
                    };
                    let plan = if let K::Plan(key) | K::PlanNotice(key) = &m.kind
                        && (self.chats[i].board.items.contains_key(key)
                            || matches!(self.desktop.panel,Some((_,super::desktop::Panel::Plans(j),_)) if i==j))
                    {
                        self.planning(planning::Op::Fetch(i, key.clone()))
                    } else {
                        Task::none()
                    };
                    let notify = self.alert(i, &m);
                    return Task::batch([topics, plan, refresh, notify, self.arrival(i, *m)]);
                }
                if matches!(m.kind, chat_service::MessageKind::Deletion(_)) {
                    return Task::none();
                }
                if self.desktop.pending_events.len() < 64
                    && !self
                        .desktop
                        .pending_events
                        .iter()
                        .any(|(key, post)| key == &id && post.id == m.id)
                {
                    self.desktop.pending_events.push((id, *m));
                }
                return self.sync_list();
            }
            Live::Changed(id) => {
                if let Some(i) = self.chats.iter().position(|c| c.id == id) {
                    self.chats[i].updated = None;
                    if (self.desktop.open && self.current == i)
                        || self.windows.values().any(|j| *j == i)
                    {
                        return self.refresh(i);
                    }
                }
            }
        }
        Task::none()
    }
    pub(super) fn sync_list(&mut self) -> Task<Msg> {
        self.fx.pulling = false;
        if self.busy || self.fx.refreshing {
            return Task::none();
        }
        if self.pending.is_some() {
            return self.update(Msg::LoadGroups);
        }
        self.fx.refreshing = true;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        Task::perform(desktop::inbox(service), move |res| Msg::Synced(epoch, res))
    }
    pub(super) fn merge_groups(&mut self, rows: Vec<Conversation>) -> Task<Msg> {
        self.status.clear();
        let mut refresh = HashSet::new();
        if self.desktop.open {
            refresh.insert(self.current);
        }
        refresh.extend(self.windows.values().copied());
        // Hide missing topic routes without destroying drafts. A later directory
        // can restore them after a temporary listing failure.
        let present: HashSet<_> = rows.iter().map(|r| r.id.as_str()).collect();
        let mut hidden = Vec::new();
        for (i, c) in self.chats.iter_mut().enumerate() {
            if !c.archived
                && let Some(t) = &c.topic
                && present.contains(t.parent.as_str())
                && !present.contains(c.id.as_str())
            {
                c.archived = true;
                c.members = None;
                c.details = None;
                hidden.push(i);
                if self.current == i {
                    self.desktop.open = false;
                }
            }
        }
        let clear = self.dismiss_notices(hidden.iter().copied());
        let close = Task::batch(
            self.windows
                .iter()
                .filter_map(|(id, i)| hidden.contains(i).then_some(window::close(*id))),
        );
        for row in rows {
            let fresh = Chat::from_info(row, &self.active.me.id);
            if let Some(t) = &fresh.topic
                && self.chats.iter().any(|c| c.id == t.parent && c.archived)
            {
                continue;
            }
            self.organization
                .layout_mut(&self.active.me.id)
                .check(&fresh.id, fresh.latest());
            if let Some((i, c)) = self
                .chats
                .iter_mut()
                .enumerate()
                .find(|(_, c)| c.id == fresh.id)
            {
                c.name = fresh.name;
                c.search_key = fresh.search_key;
                c.photo = fresh.photo;
                c.subtitle = fresh.subtitle;
                c.default_reaction = fresh.default_reaction;
                c.peer = fresh.peer;
                c.topic = fresh.topic;
                if c.topic.is_some() {
                    c.archived = false;
                    c.details = None;
                    c.topic_dirty = c.loading_members;
                }
                if c.group && !c.loading_members {
                    c.members = None;
                }
                c.revision += 1;
                let head = fresh.entries.back();
                let old = c.latest();
                if head
                    .is_some_and(|h| old.is_none_or(|o| o.timestamp <= h.timestamp && h.id != o.id))
                {
                    c.updated = None;
                    if c.reminder.is_none() {
                        c.set_boundary(None);
                        c.unread = fresh.unread;
                    }
                    if !refresh.contains(&i) {
                        c.loaded = false;
                        c.inbox_head = InboxHead::Timeline;
                        c.entries = fresh.entries;
                        c.known.clear();
                    }
                } else if head.map(|h| &h.id) == old.map(|o| &o.id)
                    && c.last_read.as_ref() != head.map(|h| &h.id)
                    && c.reminder.is_none()
                    && c.unread != fresh.unread
                {
                    c.set_boundary(None);
                    c.unread = fresh.unread;
                }
            } else {
                self.chats.push(fresh)
            }
        }
        let mut tasks = vec![clear, close];
        for i in refresh {
            if i < self.chats.len() {
                tasks.push(self.refresh(i));
                tasks.push(self.roster(i));
            }
        }
        if let Some(i) = self.recipient_roster() {
            tasks.push(self.roster(i));
        }
        for (key, m) in std::mem::take(&mut self.desktop.pending_events) {
            if let Some(i) = self.chats.iter().position(|c| c.id == key) {
                if matches!(m.kind, chat_service::MessageKind::Edit(_)) || m.edited.is_some() {
                    self.chats[i].receive_edit(m);
                    continue;
                }
                tasks.push(self.alert(i, &m));
                if self.chats[i]
                    .latest()
                    .is_none_or(|e| e.timestamp < m.timestamp)
                {
                    tasks.push(self.arrival(i, m))
                }
            }
        }
        Task::batch(tasks)
    }
    pub(super) fn invalidate_topics(&mut self, i: usize) -> Task<Msg> {
        let parent = self.chats[i].id.clone();
        let mut reload = Vec::new();
        for (index, c) in self.chats.iter_mut().enumerate() {
            if !c.archived && c.topic.as_ref().is_some_and(|t| t.parent == parent) {
                c.members = None;
                c.details = None;
                c.topic_dirty = c.loading_members;
                if (self.desktop.open && index == self.current)
                    || self.windows.values().any(|j| *j == index)
                {
                    reload.push(index);
                }
            }
        }
        Task::batch(reload.into_iter().map(|j| self.roster(j)))
    }
    pub(super) fn roster(&mut self, i: usize) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.archived || c.members.is_some() || c.loading_members || !c.group {
            return Task::none();
        }
        c.loading_members = true;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        let key = c
            .topic
            .as_ref()
            .map_or_else(|| c.id.clone(), |t| t.parent.clone());
        if c.topic.is_some() {
            c.details = None;
        }
        Task::perform(
            async move { service.group_info(&key).await.map(Box::new) },
            move |r| Msg::Members(epoch, i, r),
        )
    }
}
