use super::*;
use crate::notifications::{Notice, Queue, Request, key, snippet};
use chat_service::{Reply, SharedGroup};
use std::time::Instant;

#[derive(Clone)]
pub struct Inbox {
    pub rows: Vec<Conversation>,
    pub warning: String,
}
pub async fn inbox(s: Service) -> Result<Inbox, String> {
    let (groups, direct) = tokio::join!(s.refresh_conversations(), s.directs());
    let (mut rows, warning) = match (groups, direct) {
        (Ok(mut a), Ok(b)) => {
            a.extend(b);
            (a, String::new())
        }
        (Ok(a), Err(e)) => (a, format!("Direct messages unavailable. {e}")),
        (Err(e), Ok(b)) if !b.is_empty() => (b, format!("Groups unavailable. {e}")),
        (Err(e), _) => return Err(e),
    };
    rows.sort_by_key(|r| std::cmp::Reverse(r.latest.as_ref().map(|m| m.timestamp)));
    Ok(Inbox { rows, warning })
}
pub enum Panel {
    Requests,
    Tools,
    Settings,
    Pinned(usize),
    Add(usize, iced::Point),
    Safety(Box<safety::Dialog>),
    ChatSettings(usize),
    Info(usize),
    Campus(Box<campus::Form>),
    Search(Box<search::Search>),
    Plans(usize),
    Invite(Box<invites::Dialog>),
    Highlights(
        highlights::Feed,
        u32,
        usize,
        Option<highlights::Filter>,
        Option<highlights::Origin>,
    ),
    Account,
    Discovery(Box<discovery::Browser>),
    Profile(User),
    Former,
    Members(usize),
    Detailed(
        User,
        Box<Result<chat_service::ProfileDetails, String>>,
        bool,
    ),
    Pin(usize, Box<pins::Form>),
    Common(User),
    Recipient(recipient::Picker),
    Delete(usize, String),
    Alerts(Box<alerts::Form>),
    Signals(usize, Box<signals::Form>),
}
pub enum Target {
    Message(String),
    Unread,
}
#[derive(Default)]
pub struct Desktop {
    pub privacy: presence::Preferences,
    pub expand_chats: bool,
    pub rail_serial: u64,
    pub rail_results: Option<Box<search::Search>>,
    pub search_serial: u64,
    pub planner: planning::Planner,
    pub calendar: calendar::Calendar,
    pub manage: manage::Management,
    pub requests: requests::Summary,
    pub appearance: Option<appearance::Dialog>,
    pub account: profile::Editor,
    pub open: bool,
    pub narrow: bool,
    pub wide: bool,
    pub picture: Option<picture::Editor>,
    pub compact_header: bool,
    pub block_write: Option<Instant>,
    pub transition: Option<(Instant, f32)>,
    pub panel: Option<(Id, Panel, Instant)>,
    pub recipient_generation: u64,
    pub signal_generation: u64,
    pub shared: HashMap<String, Result<Vec<SharedGroup>, String>>,
    pub campus_serial: u64,
    pub campus_saving: bool,
    pub seeking: HashMap<Id, (usize, Target)>,
    pub former: former::Former,
    pub notifier: Option<Queue>,
    pub pending_events: Vec<(String, Message)>,
}
#[derive(Clone)]
pub enum Command {
    Add(Id, usize),
    Anchor(Id, usize, iced::Point),
    ChatSettings(Id, usize),
    Info(Id, usize),
    Size(Id, f32),
    Back,
    Tools,
    Settings,
    MarkAll,
    Profile(Id, User),
    Common(Id, User),
    Members(Id, usize),
    Close,
    Dm(Id, User),
    Direct(u64, Result<Box<Conversation>, String>),
    Shared(
        u64,
        Instant,
        Box<Result<chat_service::ProfileDetails, String>>,
    ),
    ShowPhotos,
    OpenGroup(String),
    Reply(Id, usize, String),
    CancelReply(usize),
    Lookup(usize, String),
    Quote(u64, usize, String, Option<Box<Message>>),
    Jump(Id, usize, String),
    MarkUnread(Id, usize, String),
    CatchUp(Id, usize),
    Return(Id),
    Delete(Id, usize, String),
    Confirm,
    Deleted(u64, usize, String, Result<(), String>),
    Ready(u64, usize, u64, bool, Notice),
    Delivery(u64, Result<(), String>),
}
impl Entry {
    pub fn brief(&self) -> String {
        if self.body.trim().is_empty() {
            if let Some(pin) = &self.place {
                format!("Location · {}", pin.name())
            } else if let Some(Media::File { name, .. }) = &self.media {
                name.clone()
            } else if !self.voice_notes.is_empty() {
                "Voice note".into()
            } else if matches!(self.media, Some(Media::Video { .. } | Media::Clip(..))) {
                "Video".into()
            } else {
                "Photo".into()
            }
        } else {
            snippet(&self.body)
        }
    }
    pub fn as_reply(&self) -> Reply {
        Reply {
            id: self.id.clone(),
            base: self
                .reply
                .as_ref()
                .map_or_else(|| self.id.clone(), |r| r.base.clone()),
            sender: self.name.clone(),
            attachment: self.place.is_some()
                || self.media.is_some()
                || !self.links.is_empty()
                || self.other_attachment,
            text: self
                .body
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(256)
                .collect(),
        }
    }
}
impl Desktop {
    // Escape dismisses an open list before it can discard the enclosing draft.
    pub(super) fn collapse_choices(&mut self) -> bool {
        match self.panel.as_mut().map(|(_, panel, _)| panel) {
            Some(Panel::Highlights(_, _, _, filter, _)) => filter.take().is_some(),
            Some(Panel::Alerts(f)) => f.selector.take().is_some(),
            Some(Panel::Campus(f)) => std::mem::take(&mut f.audience_open),
            Some(Panel::Members(_)) => self.manage.selector.take().is_some(),
            _ => false,
        }
    }

    const SLIDE: std::time::Duration = std::time::Duration::from_millis(210);

    // Distance from the resting position, in pane widths. Keep the current
    // distance when the user reverses direction partway through a slide.
    fn distance(&self) -> f32 {
        let target = if self.open { 0. } else { 1. };
        let Some((start, from)) = self.transition else {
            return target;
        };
        let t = (start.elapsed().as_secs_f32() / Self::SLIDE.as_secs_f32()).min(1.);
        target + (from - target) * (1. - t).powi(3)
    }
    pub fn slide_offset(&self) -> f32 {
        if self.narrow {
            self.distance()
        } else {
            -self.distance()
        }
    }
    pub(super) fn set_open(&mut self, open: bool) {
        if open != self.open {
            self.transition = Some((Instant::now(), self.distance()));
            self.open = open;
        } else if open {
            // Selecting another conversation always swaps immediately.
            self.transition = None;
        }
    }
    pub(super) fn finish_slide(&mut self) {
        if self
            .transition
            .is_some_and(|(start, _)| start.elapsed() >= Self::SLIDE)
        {
            self.transition = None;
        }
    }
    pub fn animated(&self) -> bool {
        self.transition.is_some()
            || self
                .panel
                .as_ref()
                .is_some_and(|(_, _, t)| t.elapsed().as_millis() < 195)
    }
    pub fn reset(&mut self) {
        self.rail_results = None;
        self.privacy = Default::default();
        self.picture = None;
        self.account = Default::default();
        self.calendar = Default::default();
        self.planner = Default::default();
        self.manage = Default::default();
        self.requests = Default::default();
        self.appearance = None;
        self.open = false;
        self.transition = None;
        self.panel = None;
        self.block_write = None;
        self.shared.clear();
        self.former = Default::default();
        self.seeking.clear();
        self.pending_events.clear();
    }
}
impl App {
    pub fn showing(&self, id: Id, i: usize) -> bool {
        if id == self.main {
            !self.welcome && self.legal.is_none() && self.desktop.open && self.current == i
        } else {
            self.windows.get(&id) == Some(&i)
        }
    }
    pub(super) fn quiet(&self, i: usize) -> bool {
        std::iter::once(self.main)
            .chain(self.windows.keys().copied())
            .any(|id| {
                self.showing(id, i)
                    && (id != self.main || !self.desktop.calendar.open)
                    && !self.fx.unfocused.contains(&id)
            })
    }
    pub(super) fn notify_desktop(&self, request: Request) -> Task<Msg> {
        let Some(queue) = &self.desktop.notifier else {
            return Task::none();
        };
        let epoch = self.epoch;
        Task::perform(queue.submit(request), move |r| {
            Msg::Desk(Command::Delivery(epoch, r))
        })
    }
    pub(super) fn dismiss_notices(&mut self, indices: impl Iterator<Item = usize>) -> Task<Msg> {
        if self.desktop.notifier.is_none() {
            return Task::none();
        }
        let mut groups = Vec::new();
        for i in indices {
            let c = &mut self.chats[i];
            // Include older deliveries on the first read after signing in.
            if c.has_notices || c.notice_generation == 0 {
                c.has_notices = false;
                c.notice_generation += 1;
                groups.push(key((&self.active.me.id, &c.id)));
            }
        }
        if groups.is_empty() {
            Task::none()
        } else {
            self.notify_desktop(Request::Clear(groups))
        }
    }
    pub(super) fn alert(&mut self, i: usize, m: &Message) -> Task<Msg> {
        if self.desktop.notifier.is_none()
            || self.chats[i].archived
            || self.quiet(i)
            || m.author.id == self.active.me.id
            || matches!(
                m.kind,
                chat_service::MessageKind::Deleted | chat_service::MessageKind::Deletion(_)
            )
        {
            return Task::none();
        }
        let c = &self.chats[i];
        let settings = &self.layout().alerts;
        let direct = m.mentions.iter().any(|v| v.user_id == self.active.me.id)
            || m.reply
                .as_ref()
                .is_some_and(|r| c.entries.iter().rev().any(|e| e.id == r.id && e.mine));
        if !settings.allows(&c.id, direct, Local::now()) {
            return Task::none();
        }
        let privacy = settings.preview;
        let silent = settings.silent;
        let c = &mut self.chats[i];
        c.has_notices = true;
        let generation = c.notice_generation;
        let group = key((&self.active.me.id, &c.id));
        #[cfg(windows)]
        let tag = key(&m.id);
        let title = snippet(&c.name);
        let content = if m.body.trim().is_empty() {
            if m.place.is_some() {
                "Location".into()
            } else if let Some(Media::File { name, .. }) = &m.media {
                name.clone()
            } else if !m.voice_notes.is_empty() {
                "Voice note".into()
            } else if matches!(m.media, Some(Media::Video { .. } | Media::Clip(..))) {
                "Video".into()
            } else {
                "Photo".into()
            }
        } else {
            snippet(&m.body)
        };
        let preview = if c.group {
            snippet(&format!("{}: {}", m.author.name, content))
        } else {
            content
        };
        let epoch = self.epoch;
        let svc = self.active.service.clone();
        let (title, preview) = match privacy {
            alerts::Preview::Full => (title, preview),
            alerts::Preview::Sender => (snippet(&m.author.name), "New message".into()),
            alerts::Preview::Private => (branding::NAME.into(), "New message".into()),
        };
        let show_avatar = privacy == alerts::Preview::Full;
        let url = m
            .author
            .photo
            .as_ref()
            .or(c.photo.as_ref())
            .filter(|_| show_avatar)
            .map(|s| svc.image_key(s, Some(96)));
        Task::perform(
            async move {
                let photo = if let Some(key) = url {
                    tokio::time::timeout(std::time::Duration::from_millis(1200), svc.image(&key))
                        .await
                        .ok()
                        .and_then(Result::ok)
                } else {
                    None
                };
                Notice {
                    silent,
                    show_avatar,
                    group,
                    #[cfg(windows)]
                    tag,
                    title,
                    preview,
                    photo,
                }
            },
            move |n| Msg::Desk(Command::Ready(epoch, i, generation, direct, n)),
        )
    }
    pub(super) fn seek(&mut self, i: usize) -> Task<Msg> {
        let mut older = false;
        let Some(c) = self.chats.get_mut(i) else {
            return Task::none();
        };
        self.desktop.seeking.retain(|id, (j, target)| {
            if i != *j || c.loading {
                return true;
            }
            let unread = matches!(target, Target::Unread);
            let mid = match target {
                Target::Message(mid) => Some(mid.clone()),
                Target::Unread => c
                    .reminder
                    .clone()
                    .or_else(|| c.boundary.clone())
                    .or_else(|| {
                        let n = c.unread.max(1) as usize;
                        if c.more && n > c.entries.len() {
                            return None;
                        }
                        c.entries
                            .get(c.entries.len().saturating_sub(n))
                            .map(|e| e.id.clone())
                    }),
            };
            if !unread && mid.as_ref().is_some_and(|m| c.erased.contains(m)) {
                self.fx.jump_error.insert(*id, "This message was deleted.");
                return false;
            }
            if let Some(mid) = &mid
                && let Some(e) = c.entries.iter().find(|e| e.id == *mid)
            {
                if e.kind == chat_service::MessageKind::Deleted && !unread {
                    self.fx.jump_error.insert(*id, "This message was deleted.");
                    return false;
                }
                if unread {
                    c.set_boundary(Some(mid.clone()));
                    self.fx.away.insert(*id);
                }
                let offset = self
                    .fx
                    .offsets
                    .borrow()
                    .get(&(*id, i))
                    .copied()
                    .unwrap_or_default();
                if !unread {
                    self.fx
                        .returns
                        .entry(*id)
                        .or_insert_with(|| std::rc::Rc::new(std::cell::Cell::new(offset)));
                }
                self.fx.jump(*id, Some(mid.clone()));
                return false;
            }
            if c.paging {
                return true;
            }
            if c.more
                && !c.page_error
                && !c.entries.is_empty()
                && mid
                    .as_ref()
                    .is_none_or(|m| self.active.service.may_precede(m, &c.entries[0].id))
            {
                older = true;
                return true;
            }
            self.fx
                .jump_error
                .insert(*id, "Could not find this message.");
            false
        });
        if older {
            return self.update(Msg::Older(self.epoch, i));
        }
        Task::none()
    }
    pub(super) fn choose(&mut self, i: usize) -> Task<Msg> {
        self.desktop.panel = None;
        self.search.clear();
        let pos = self
            .filtered()
            .iter()
            .position(|x| *x == i)
            .unwrap_or_default();
        Task::batch([
            window::gain_focus(self.main),
            self.sidebar.reveal(pos),
            self.update(Msg::Select(i)),
        ])
    }
    pub(super) fn desktop_action(&mut self, action: Command) -> Task<Msg> {
        use Command::*;
        let epoch = self.epoch;
        let service = self.active.service.clone();
        match action {
            Ready(_, i, ..) if self.chats.get(i).is_some_and(|c| c.archived) => {}
            Add(id, i) if self.showing(id, i) => return crate::ui::tab::anchor(id, i),
            Anchor(id, i, pt) if self.showing(id, i) => {
                self.fx.hover = None;
                self.desktop.panel = Some((id, Panel::Add(i, pt), Instant::now()));
            }
            Size(id, _) if matches!(self.desktop.panel,Some((w,Panel::Add(..),_)) if id==w) => {
                self.desktop.panel = None;
                return self.desktop_action(action);
            }
            ChatSettings(id, i) if self.showing(id, i) => {
                self.desktop.panel = Some((id, Panel::ChatSettings(i), Instant::now()));
            }
            Info(id, i) if self.showing(id, i) => {
                self.fx.hover = None;
                self.desktop.panel = Some((id, Panel::Info(i), Instant::now()));
            }
            Size(id, w) if id == self.main => {
                self.desktop.narrow = w < 600.;
                self.desktop.wide = w >= 1200.;
                if self.desktop.wide
                    && matches!(self.desktop.panel,Some((w,Panel::Info(_),_)) if w==id)
                {
                    self.desktop.panel = None;
                }
                self.desktop.compact_header = w < 805.;
                self.desktop.transition = None;
            }
            Back => {
                self.desktop.set_open(false);
                self.layers.remove(self.main);
                self.fx.clear(self.main);
                self.picker = None;
                self.desktop.seeking.remove(&self.main);
                let pos = self
                    .filtered()
                    .iter()
                    .position(|i| *i == self.current)
                    .unwrap_or_default();
                return self.sidebar.reveal(pos);
            }
            Tools => {
                self.desktop.panel = Some((self.main, Panel::Tools, Instant::now()));
                return self.refresh_requests();
            }
            Settings => self.desktop.panel = Some((self.main, Panel::Settings, Instant::now())),
            MarkAll => {
                self.desktop
                    .seeking
                    .retain(|_, (_, target)| !matches!(target, Target::Unread));
                self.fx.cancelled_unread.clear();
                let mut markers = Vec::new();
                for c in &mut self.chats {
                    c.unread = 0;
                    c.reminder = None;
                    c.set_boundary(None);
                    if let Some(mid) = c.latest().map(|m| m.id.clone()) {
                        c.last_read = Some(mid.clone());
                        markers.push((c.id.clone(), mid))
                    }
                }
                let clear = self.dismiss_notices(0..self.chats.len());
                return Task::batch([
                    clear,
                    Task::future(async move {
                        service.mark_all_read(&markers).await;
                        Msg::Done
                    }),
                ]);
            }
            Profile(id, u) => {
                self.fx.hover = None;
                let uid = u.id.clone();
                let opened = Instant::now();
                self.desktop.shared.remove(&uid);
                self.desktop.panel = Some((id, Panel::Profile(u), opened));
                return Task::perform(
                    async move { service.profile_details(&uid).await },
                    move |result| Msg::Desk(Shared(epoch, opened, Box::new(result))),
                );
            }
            Shared(e, opened, mut result) if e == epoch => {
                if let Some((window, Panel::Profile(u), start)) = &mut self.desktop.panel
                    && *start == opened
                {
                    let groups = result
                        .as_mut()
                        .as_mut()
                        .ok()
                        .and_then(|v| v.groups.take())
                        .ok_or_else(|| "Shared groups unavailable".to_owned());
                    self.desktop.shared.insert(u.id.clone(), groups);
                    self.desktop.panel =
                        Some((*window, Panel::Detailed(u.clone(), result, false), opened));
                }
            }
            ShowPhotos => {
                if let Some((_, Panel::Detailed(_, _, show), _)) = &mut self.desktop.panel {
                    *show = true;
                }
            }
            Common(id, u) => self.desktop.panel = Some((id, Panel::Common(u), Instant::now())),
            Members(id, i) => {
                return self.manage(manage::Edit::Open(id, i, manage::Page::People));
            }
            Close => self.desktop.panel = None,
            OpenGroup(key) => {
                if let Some(i) = self
                    .chats
                    .iter()
                    .position(|c| c.id == key && c.group && !c.archived)
                {
                    return self.choose(i);
                }
                self.desktop.panel = None;
                self.status = "This group is not in the active chat list.".into();
            }
            Dm(id, u)
                if !u.id.is_empty()
                    && u.id != self.active.me.id
                    && (self.showing(id, self.index(id))
                        || matches!(self.desktop.panel,Some((w,Panel::Recipient(_),_)) if id==w)) =>
            {
                if let Some(i) = self
                    .chats
                    .iter()
                    .position(|c| c.peer.as_ref() == Some(&u.id))
                {
                    return self.choose(i);
                }
                self.desktop.panel = None;
                return Task::perform(async move { service.direct(&u).await }, move |r| {
                    Msg::Desk(Direct(epoch, r.map(Box::new)))
                });
            }
            Direct(e, r) if e == epoch => match r {
                Ok(info) => {
                    let i = self
                        .chats
                        .iter()
                        .position(|c| {
                            c.id == info.id || (info.peer.is_some() && c.peer == info.peer)
                        })
                        .unwrap_or_else(|| {
                            self.chats.push(Chat::from_info(*info, &self.active.me.id));
                            self.chats.len() - 1
                        });
                    return self.choose(i);
                }
                Err(e) => self.status = e,
            },
            Reply(id, i, mid) => {
                self.fx.menu = None;
                let c = &mut self.chats[i];
                c.reply = c
                    .entries
                    .iter()
                    .find(|m| m.id == mid && m.can_reply())
                    .map(Entry::as_reply);
                return operation::focus(if id == self.main {
                    "compose".into()
                } else {
                    format!("compose-{i}")
                });
            }
            CancelReply(i) => self.chats[i].reply = None,
            Lookup(i, mid) => {
                let c = &mut self.chats[i];
                if c.known.contains(&mid)
                    || c.quotes.contains_key(&mid)
                    || !c.quoting.insert(mid.clone())
                {
                    return Task::none();
                }
                let key = c.id.clone();
                return Task::perform(
                    async move {
                        static QUOTES: tokio::sync::Semaphore =
                            tokio::sync::Semaphore::const_new(3);
                        let _permit = QUOTES.acquire().await.ok();
                        let r = service.quote(&key, &mid).await.map(Box::new);
                        (mid, r)
                    },
                    move |(mid, m)| Msg::Desk(Quote(epoch, i, mid, m)),
                );
            }
            Quote(e, i, mid, result) if e == epoch => {
                let c = &mut self.chats[i];
                c.quoting.remove(&mid);
                if c.erased.contains(&mid) {
                    return Task::none();
                }
                let r = result
                    .filter(|m| m.id == mid)
                    .map(|m| {
                        let mut original = Entry::from_message(*m, &self.active.me.id);
                        if let Some(revision) = c.revisions.get(&mid) {
                            original.revise(revision);
                        }
                        original.as_reply()
                    })
                    .unwrap_or_else(|| chat_service::Reply {
                        id: mid.clone(),
                        text: "Original message unavailable".into(),
                        ..Default::default()
                    });
                c.quotes.insert(mid.clone(), r);
                for m in &mut c.entries {
                    if m.reply.as_ref().is_some_and(|r| r.id == mid) {
                        m.version += 1
                    }
                }
            }
            MarkUnread(id, i, mid) if self.showing(id, i) => {
                self.fx.menu = None;
                let c = &mut self.chats[i];
                if let Some(j) = c.entries.iter().position(|e| e.id == mid) {
                    c.reminder = Some(mid.clone());
                    c.set_boundary(Some(mid));
                    c.unread = (c.entries.len() - j) as u32;
                }
            }
            CatchUp(id, i) if self.showing(id, i) => {
                self.desktop.seeking.insert(id, (i, Target::Unread));
                return self.seek(i);
            }
            Return(id) => {
                self.desktop.seeking.remove(&id);
                if let Some(offset) = self.fx.returns.remove(&id) {
                    self.fx.jump(id, None);
                    self.fx.restore.insert(id, offset.get());
                }
            }
            Jump(id, i, mid) if self.showing(id, i) => {
                self.desktop.seeking.insert(id, (i, Target::Message(mid)));
                return self.seek(i);
            }
            Delete(id, i, mid) if self.showing(id, i) => {
                self.fx.menu = None;
                if self.chats[i].can_delete()
                    && self.chats[i]
                        .entries
                        .iter()
                        .any(|m| m.mine && m.can_reply() && m.id == mid)
                {
                    self.desktop.panel = Some((id, Panel::Delete(i, mid), Instant::now()))
                }
            }
            Confirm => {
                if let Some((id, Panel::Delete(i, mid), _)) = self.desktop.panel.take()
                    && self.showing(id, i)
                {
                    let c = &mut self.chats[i];
                    if c.can_delete()
                        && !c.writing
                        && !c.loading
                        && c.entries
                            .iter()
                            .any(|m| m.mine && m.can_reply() && m.id == mid)
                    {
                        c.writing = true;
                        let key = c.id.clone();
                        return Task::perform(
                            async move {
                                let r = service.delete(&key, &mid).await;
                                (mid, r)
                            },
                            move |(mid, r)| Msg::Desk(Deleted(epoch, i, mid, r)),
                        );
                    }
                }
            }
            Deleted(e, i, mid, r) if e == epoch => {
                let c = &mut self.chats[i];
                c.writing = false;
                match r {
                    Err(e) => c.notice = e,
                    Ok(()) => {
                        c.deleted(&mid);
                        c.regroup();
                    }
                }
            }
            Ready(e, i, generation, direct, n)
                if epoch == e
                    && self.chats.get(i).is_some_and(|c| {
                        c.notice_generation == generation
                            && self.layout().alerts.allows(&c.id, direct, Local::now())
                    })
                    && !self.quiet(i) =>
            {
                return self.notify_desktop(Request::Show(n));
            }
            Delivery(e, Err(error)) if e == epoch => {
                if self.welcome && !self.status.is_empty() {
                    self.status.push_str(&format!(" {error}"));
                } else {
                    self.status = error;
                }
            }
            _ => {}
        }
        Task::none()
    }
}
