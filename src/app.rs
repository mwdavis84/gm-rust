pub mod activity;
pub mod alerts;
pub mod appearance;
pub mod calendar;
pub mod campus;
mod chat;
pub mod creation;
pub mod desktop;
pub mod discovery;
pub mod edits;
mod events;

pub mod former;

mod files;
pub mod highlights;
mod history;
pub mod invites;
pub mod manage;
pub mod message_pins;
pub mod moderation;
mod navigation;
pub mod organization;
pub mod pins;
pub mod planning;
pub mod presence;
mod preview;

pub mod picture;
pub mod profile;

pub mod recipient;
pub mod requests;
mod roster;
pub mod safety;
pub mod search;
pub mod sending;
mod session;
pub mod signals;
mod startup;
#[cfg(test)]
mod tests;
pub mod uploads;

use crate::media::{Frames, Pool};
use crate::{branding, compose, viewer};
use chat::InboxHead;
pub use chat::{Chat, Entry, Pending};
use chat_service::{Bytes, Icon, PAGE, Pack, Reaction, replace_reaction};
use chat_service::{Capabilities, Conversation, Draft, Kind, Media, Message, Service, User};
use chat_service::{MAX_IMAGES, Mention, track_edit};
use chrono::{DateTime, Local};
use desktop::{Command, Desktop, Inbox};
use iced::{
    Event, Subscription, Task,
    keyboard::{self, Key, key::Named},
    widget::{operation, scrollable::AbsoluteOffset},
    window::{self, Id},
};
use std::sync::Arc;
use std::{collections::HashMap, path::PathBuf, pin::Pin};

#[derive(Clone, Copy, Debug)]
pub enum Policy {
    Terms,
    Privacy,
}

pub type Connect = fn() -> Pin<Box<dyn Future<Output = Result<Service, String>> + Send>>;
/// Reopens a remembered sign-in without the browser. Startup supplies it for
/// builds that open signed out.
pub type Reopen = fn() -> Pin<Box<dyn Future<Output = chat_service::Resume> + Send>>;

#[derive(Clone)]
pub struct Account {
    pub service: Service,
    pub me: User,
    pub caps: Capabilities,
}
impl Account {
    pub async fn open(service: Service) -> Result<Self, String> {
        Ok(Self {
            me: service.profile().await?,
            caps: service.capabilities(),
            service,
        })
    }
}

#[derive(Clone)]
pub enum Msg {
    Correct(usize, edits::Op),
    Recover(usize, sending::Op),
    Reorder(usize, usize, usize),
    Pin(pins::Op),
    Organize(organization::Change),
    Alerts(alerts::Edit),
    Plan(Box<planning::Op>),
    RailAction(Box<Msg>),
    Privacy(u64, presence::Preference),
    ExpireTyping,
    AccountEdit(profile::Edit),
    Calendar(Box<calendar::Op>),
    Manage(manage::Edit),
    Recipient(recipient::Edit),
    Desk(Command),
    Tab(Id, bool),
    Done,
    Invite(invites::Op),
    CreateGroup(creation::Op),
    Requests(requests::Op),
    Focused(Id, bool),
    Live(u64, chat_service::Live),
    Campus(Box<campus::Op>),
    Pull(bool),
    Former(former::Op),
    Sync,
    PinsLoaded(u64, u64, Result<Vec<String>, String>),
    Synced(u64, Result<Inbox, String>),
    Scrolled(Id, usize, bool, bool),
    MessagePins(Box<message_pins::Op>),
    Bottom(Id),
    Discover(Box<discovery::Op>),
    EmojiSearch(String),
    Url(String),
    LoadThumbnail(String),
    Signals(Box<signals::Op>),
    Preview(String),
    Previewed(u64, String, Option<chat_service::LinkPreview>),
    Copy(String),
    Menu(Id, String, String),
    /// Open the context menu of the focused message row in a window.
    KeyMenu(Id),
    /// Open a message's context menu at a window-relative point.
    MenuAt(Id, String, iced::Point),
    HideMenu,
    KeepHover,
    LeaveHover,
    EndHover(u64),
    Hover(Id, usize, String, Icon, bool),
    Tick,
    SidebarScrolled(f32, f32),
    BenchmarkFrame,
    BenchScroll(&'static str, f32),
    FocusComposer,
    Closed(Id),
    Bounds(Id, Option<iced::Size>, Option<iced::Point>),
    Remember(Option<iced::Size>, Option<iced::Point>, bool),
    Select(usize),
    Search(String),
    ExpandChats,
    SearchLoaded(u64, u64),
    FindMessage(search::Edit),
    SelectResult(usize, String),
    Find(Id),
    Next(bool),
    First,
    Escape(Id),
    Appearance(Box<appearance::Op>),
    Pop,
    Draft(usize, String),
    Send(usize),
    React(usize, String, Icon),
    Reacted(u64, usize, String, Option<Icon>, Result<(), String>),
    Picker(Id, Option<String>),
    Dismiss,
    Pack(usize),
    Insert(usize, Icon),
    Packs(u64, Result<Vec<Pack>, String>),
    Fetch(String, Option<Bytes>),
    Fetched(u64, String, Option<Arc<Frames>>),
    Scale(Id, f32),
    Older(u64, usize),
    Page(u64, usize, String, Result<Vec<Message>, String>),
    Cached(u64, usize, Vec<Message>),
    Browse(usize),
    Documents(usize),
    SaveFile(usize, Media),
    FileSaved(u64, usize, Result<(), String>),
    #[cfg(windows)]
    Camera(Id, usize),
    Drop(Id, PathBuf),
    Files(u64, usize, Vec<PathBuf>),
    Paste(usize),
    Pasted(u64, usize, Result<compose::Paste, String>),
    Picture(Box<picture::Op>),
    Review(uploads::Op),
    Prepared(u64, usize, Vec<Result<crate::prepare::Prepared, String>>),
    #[cfg(test)]
    Attach(u64, usize, Vec<Result<Media, String>>),
    Remove(usize, usize),
    Highlights(Box<highlights::Op>),
    Mention(Id, usize, User),
    Members(u64, usize, Result<Box<chat_service::GroupInfo>, String>),
    Expand(usize, String),
    Suggest(Id, bool),
    View(viewer::Action),
    Welcome(bool),
    Safety(safety::Op),
    Legal(Option<Policy>),
    Agree(bool),
    Login,
    Auth(Result<Account, String>),
    Resumed(chat_service::Resume),
    LoadGroups,
    Groups(Result<Inbox, String>),
    Refresh(usize),
    History(u64, usize, Result<Vec<Message>, String>),
    Written(u64, usize, Result<Box<Message>, String>),
    Logout,
    ConfirmLogout(bool),
    Capture,
    Saved,
}

pub struct App {
    startup_invite: Option<invites::Link>,
    pub organization: organization::Organization,
    preferences: Option<crate::preferences::Preferences>,
    pub confirm_logout: bool,
    pub welcome: bool,
    pub legal: Option<Policy>,
    pub agreed: bool,
    pub desktop: Desktop,
    pub fx: activity::Activity,
    pub layers: viewer::Layers,
    pub pool: Pool,
    pub scales: HashMap<Id, f32>,
    pub picker: Option<(Id, Option<String>)>,
    pub pack: usize,
    pub packs: Vec<Pack>,
    pub catalog_pending: bool,
    pub sidebar: Sidebar,
    benchmark: Option<crate::benchmark::Benchmark>,
    pub main: Id,
    pub windows: HashMap<Id, usize>,
    pub current: usize,
    pub dark: bool,
    pub look: appearance::Options,
    pub system_dark: bool,
    pub theme_override: Option<bool>,
    pub chats: Vec<Chat>,
    pub search: String,
    pub active: Account,
    pub pending: Option<Account>,
    pub connect: Option<Connect>,
    pub busy: bool,
    pub status: String,
    pub epoch: u64,
    pub previous: Option<(Account, Vec<Chat>)>,
}

// Keep the full scrollbar extent while laying out only visible conversations
// plus a few extra rows on each side for wheel and touchpad scrolling.
pub const ROW_HEIGHT: f32 = 69.0;

pub struct Sidebar {
    pub offset: f32,
    height: f32,
}

impl Sidebar {
    fn jump(&mut self, y: f32) -> Task<Msg> {
        if self.offset == y {
            return Task::none();
        }
        self.offset = y;
        operation::scroll_to("chats", AbsoluteOffset { x: 0., y })
    }

    fn reveal(&mut self, position: usize) -> Task<Msg> {
        let y = position as f32 * ROW_HEIGHT;
        if y < self.offset {
            self.jump(y)
        } else if y + ROW_HEIGHT > self.offset + self.height {
            self.jump((y + ROW_HEIGHT - self.height).max(0.))
        } else {
            Task::none()
        }
    }
}

fn settings(main: bool) -> window::Settings {
    window::Settings {
        icon: Some(branding::icon()),
        #[cfg(target_os = "linux")]
        platform_specific: window::settings::PlatformSpecific {
            application_id: branding::NAME.into(),
            ..Default::default()
        },
        size: if main {
            (1080., 760.).into()
        } else {
            (640., 720.).into()
        },
        min_size: Some(if main {
            (370., 480.).into()
        } else {
            (370., 430.).into()
        }),
        position: window::Position::Centered,
        ..Default::default()
    }
}

fn focus_at(i: usize, pop: bool, pos: usize) -> Task<Msg> {
    let field = if pop {
        format!("compose-{i}")
    } else {
        "compose".into()
    };
    operation::focus(field.clone()).chain(operation::move_cursor_to(field, pos))
}
impl App {
    pub fn index(&self, id: Id) -> usize {
        self.windows.get(&id).copied().unwrap_or(self.current)
    }
    pub fn title(&self, id: Id) -> String {
        if id == self.main || self.welcome || !self.windows.contains_key(&id) {
            branding::NAME.into()
        } else {
            format!("{}  ·  {}", self.chats[self.index(id)].name, branding::NAME)
        }
    }

    pub fn filtered(&self) -> Vec<usize> {
        let term = self.search.trim().to_lowercase();
        let mut list: Vec<_> = self
            .chats
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                (self.layout().matches(c, self.organization.filter) && c.matches_search(&term))
                    .then_some(i)
            })
            .collect();
        list.sort_by_key(|i| {
            let c = &self.chats[*i];
            std::cmp::Reverse((
                self.layout().rank(c).map(std::cmp::Reverse),
                c.pending
                    .as_ref()
                    .map(|v| &v.entry)
                    .or_else(|| c.latest())
                    .map(|m| m.timestamp)
                    .or(c.created_here),
                c.bump,
            ))
        });
        list
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        if self.benchmark.is_some() {
            return Subscription::batch([
                window::close_events().map(Msg::Closed),
                window::frames().map(|_| Msg::BenchmarkFrame),
            ]);
        }
        Subscription::batch([
            window::close_events().map(Msg::Closed),
            if self.preferences.is_some() {
                iced::system::theme_changes().map(appearance::system)
            } else {
                Subscription::none()
            },
            self.feed(),
            self.activity_subscription(),
            if std::iter::once(self.current)
                .chain(self.windows.values().copied())
                .any(|i| self.chats.get(i).is_some_and(|c| c.pending.is_some()))
            {
                iced::time::every(std::time::Duration::from_millis(40)).map(|_| Msg::Done)
            } else {
                Subscription::none()
            },
            #[cfg(windows)]
            if let Some(player) = &self.layers.player {
                let status = player.state.lock().unwrap();
                let ms = if status.seeking {
                    16
                } else if status.playing {
                    30
                } else {
                    120
                };
                iced::time::every(std::time::Duration::from_millis(ms)).map(|_| Msg::Done)
            } else {
                Subscription::none()
            },
            iced::time::every(std::time::Duration::from_secs(15))
                .map(|_| planning::msg(planning::Op::Clock)),
            if self.fx.burst.is_some() || self.desktop.animated() {
                window::frames().map(|_| Msg::Tick)
            } else {
                Subscription::none()
            },
            iced::event::listen_with(|event, status, id| match event {
                Event::Window(window::Event::Opened { size, position }) => {
                    Some(Msg::Bounds(id, Some(size), position))
                }
                Event::Window(window::Event::Resized(size)) => {
                    Some(Msg::Bounds(id, Some(size), None))
                }
                Event::Window(window::Event::Moved(point)) => {
                    Some(Msg::Bounds(id, None, Some(point)))
                }
                Event::Window(window::Event::Focused) => Some(Msg::Focused(id, true)),
                Event::Window(window::Event::Unfocused) => Some(Msg::Focused(id, false)),
                Event::Window(window::Event::Rescaled(s)) => Some(Msg::Scale(id, s)),
                Event::Window(window::Event::FileDropped(path)) => Some(Msg::Drop(id, path)),
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    shortcut(id, key.as_ref(), modifiers, status)
                }
                _ => None,
            }),
        ])
    }

    fn close_popouts(&mut self) -> Task<Msg> {
        Task::batch(self.windows.drain().map(|(id, _)| window::close(id)))
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        // No chat shortcuts, dropped files or delayed chat actions on the sign-in screen.
        if self.welcome
            && !matches!(
                &msg,
                Msg::Appearance(_)
                    | Msg::Welcome(_)
                    | Msg::Legal(_)
                    | Msg::Agree(_)
                    | Msg::Login
                    | Msg::Auth(_)
                    | Msg::Resumed(_)
                    | Msg::Groups(_)
                    | Msg::LoadGroups
                    | Msg::Logout
                    | Msg::ConfirmLogout(_)
                    | Msg::Url(_)
                    | Msg::Closed(_)
                    | Msg::Bounds(..)
                    | Msg::Remember(..)
                    | Msg::Desk(Command::Size(..) | Command::Delivery(..))
                    | Msg::Tab(..)
                    | Msg::Escape(_)
                    | Msg::Scale(..)
            )
        {
            return Task::none();
        }
        match msg {
            Msg::Escape(id) if id == self.main && self.organization.menu.is_some() => {
                self.organization.menu = None
            }
            Msg::KeyMenu(_)
            | Msg::Next(_)
            | Msg::Pop
            | Msg::Find(_)
            | Msg::FindMessage(search::Edit::Open(_))
            | Msg::Suggest(..)
            | Msg::View(viewer::Action::Paste(_))
                if self.organization.menu.is_some() => {}
            Msg::RailAction(action) => {
                if matches!(
                    self.desktop.panel,
                    Some((
                        _,
                        desktop::Panel::Settings
                            | desktop::Panel::Tools
                            | desktop::Panel::NewChat(_)
                            | desktop::Panel::ChatSettings(_),
                        _
                    ))
                ) {
                    self.desktop.panel = None;
                    return self.update(*action);
                }
            }
            Msg::Privacy(epoch, pref) => {
                if epoch == self.epoch {
                    self.set_privacy(pref);
                }
            }
            Msg::Appearance(op) => return self.appearance_action(*op),
            Msg::Escape(id)
                if self
                    .desktop
                    .appearance
                    .as_ref()
                    .is_some_and(|d| d.window == id) =>
            {
                if self
                    .desktop
                    .appearance
                    .as_mut()
                    .unwrap()
                    .selector
                    .take()
                    .is_some()
                {
                    return Task::none();
                }
                return self.appearance_action(appearance::Op::Close);
            }
            Msg::Next(_)
            | Msg::Find(_)
            | Msg::Pop
            | Msg::Suggest(..)
            | Msg::KeyMenu(_)
            | Msg::Drop(..)
            | Msg::View(viewer::Action::Paste(_))
                if self.desktop.appearance.is_some() => {}
            Msg::Escape(id) if self.confirm_logout && id == self.main => {
                self.confirm_logout = false
            }
            Msg::MessagePins(op) => return self.pin_messages(*op),
            Msg::Next(_)
            | Msg::Find(_)
            | Msg::Pop
            | Msg::Drop(..)
            | Msg::View(viewer::Action::Paste(_))
                if self.confirm_logout => {}
            Msg::Requests(op) => return self.request_action(op),
            Msg::CreateGroup(op) => return self.create_group(op),
            Msg::Invite(op) => return self.invite(op),
            Msg::Legal(policy) => self.legal = policy,
            Msg::Escape(id) if id == self.main && self.legal.is_some() => self.legal = None,
            Msg::Escape(_) if self.welcome => {}
            Msg::Welcome(show)
                if cfg!(debug_assertions)
                    && !self.busy
                    && self.previous.is_none()
                    && self.pending.is_none() =>
            {
                self.welcome = show;
                self.agreed = false;
                self.status.clear();
            }
            Msg::Signals(op) => return self.signals(*op),
            Msg::Escape(id) if matches!(&self.desktop.panel,Some((w,desktop::Panel::Signals(_,f),_)) if *w==id && f.picking) =>
            {
                return self.signals(signals::Op::Pick(false));
            }
            Msg::Agree(value) if self.welcome && !self.busy => self.agreed = value,
            Msg::Picture(op) => return self.picture_action(*op),
            Msg::Escape(id)
                if self
                    .desktop
                    .picture
                    .as_ref()
                    .is_some_and(|e| e.window == id) =>
            {
                if self.desktop.picture.as_mut().unwrap().menu.take().is_none() {
                    self.desktop.picture = None
                }
            }
            Msg::Next(_)
            | Msg::Find(_)
            | Msg::Pop
            | Msg::KeyMenu(_)
            | Msg::View(viewer::Action::Paste(_))
            | Msg::Drop(..)
                if self.desktop.picture.is_some() => {}
            Msg::Send(i)
                if self
                    .desktop
                    .picture
                    .as_ref()
                    .is_some_and(|e| matches!(e.target,picture::Target::Draft(j,_) if j==i)) => {}
            Msg::Review(op) => return self.review_action(op),
            Msg::Escape(id) if self.layers.editing.is_some_and(|(w, _)| w == id) => {
                if let Some((_, i)) = self.layers.editing
                    && let Some(crate::prepare::Review::Movie(cut)) =
                        self.chats[i].reviews.front_mut()
                    && cut.menu.take().is_some()
                {
                    return Task::none();
                }
                return self.review_action(uploads::Op::Cancel);
            }
            Msg::Former(op) => return self.former(op),
            Msg::Tab(id, back) => return crate::ui::tab::traverse(id, back),
            Msg::Escape(id)
                if matches!(self.desktop.panel,Some((w,desktop::Panel::Plans(_),_)) if id==w)
                    && self.desktop.planner.form.picker.is_some() =>
            {
                self.desktop.planner.form.picker = None
            }
            Msg::AccountEdit(edit) => return self.edit_account(edit),
            Msg::Drop(id, _) if id == self.main && self.desktop.calendar.open => {}
            Msg::View(viewer::Action::Paste(id))
                if id == self.main && self.desktop.calendar.open => {}
            Msg::Calendar(op) => return self.calendar_action(*op),
            Msg::Escape(id) if id == self.main && self.desktop.calendar.open => {
                if self.desktop.calendar.selector.take().is_none() {
                    return self.calendar_action(calendar::Op::Open(false));
                }
            }
            Msg::Plan(op) => return self.planning(*op),
            Msg::Escape(id)
                if matches!(self.desktop.panel,Some((w,desktop::Panel::Plans(_),_)) if w==id)
                    && self.desktop.planner.confirm =>
            {
                self.desktop.planner.confirm = false
            }
            Msg::Recipient(edit) => return self.recipient_action(edit),
            Msg::Manage(edit) => return self.manage(edit),
            Msg::Campus(op) => return self.campus(*op),
            Msg::Escape(id)
                if self.desktop.manage.confirm.is_some()
                    && matches!(&self.desktop.panel,Some((w,desktop::Panel::Members(_),_)) if *w==id) =>
            {
                self.desktop.manage.confirm = None
            }
            Msg::Desk(action) => return self.desktop_action(action),
            Msg::Next(_) | Msg::Find(_) | Msg::Pop
                if self.desktop.panel.is_some()
                    || self.desktop.calendar.open
                    || self.fx.menu.is_some()
                    || self.picker.is_some()
                    || self.layers.open(self.main) => {}
            Msg::Escape(id)
                if !self.layers.open(id)
                    && self
                        .desktop
                        .panel
                        .as_ref()
                        .is_some_and(|(w, _, _)| *w == id) =>
            {
                if !self.desktop.collapse_choices() {
                    self.desktop.panel = None;
                }
            }
            Msg::Discover(op) => return self.discover(*op),
            Msg::Focused(id, yes) => return self.focus_changed(id, yes),
            Msg::Scrolled(id, i, away, moving) if i == self.index(id) && i < self.chats.len() => {
                return self.scrolled(id, i, away, moving);
            }
            Msg::Bottom(id) => {
                self.desktop.seeking.remove(&id);
                self.fx.jump(id, None);
                self.fx.awaiting_bottom.insert(id);
            }
            Msg::Pull(pulling) => self.fx.pulling = pulling,
            Msg::Sync => return self.sync_list(),
            Msg::Synced(epoch, result) if epoch == self.epoch => {
                self.fx.refreshing = false;
                match result {
                    Ok(inbox) => {
                        let task = self.merge_groups(inbox.rows);
                        self.status = inbox.warning;
                        return Task::batch([task, self.refresh_requests()]);
                    }
                    Err(e) => self.status = e,
                }
            }
            Msg::Live(epoch, event) if epoch == self.epoch => return self.live(event),
            Msg::Url(url) => {
                if invites::sensitive(&url) {
                    if self.welcome {
                        return Task::none();
                    }
                    return self.invite(invites::Op::Open(invites::Link::parse(&url)));
                }
                if let Some(u) = crate::ui::web_url(&url) {
                    return Task::perform(
                        tokio::task::spawn_blocking(move || open::that(u)),
                        |_| Msg::Done,
                    );
                }
            }
            Msg::LoadThumbnail(url) => {
                if let Some(Some(card)) = self.fx.previews.get_mut(&url)
                    && let Some(src) = card.external_thumbnail.take()
                {
                    let epoch = self.epoch;
                    let service = self.active.service.clone();
                    let mut info = card.clone();
                    return Task::perform(
                        async move {
                            info.image = service.external_thumbnail(&src).await;
                            info
                        },
                        move |v| Msg::Previewed(epoch, url.clone(), Some(v)),
                    );
                }
            }
            Msg::Preview(url) if !self.fx.previews.contains_key(&url) => {
                self.fx.previews.insert(url.clone(), None);
                let epoch = self.epoch;
                let service = self.active.service.clone();
                let key = url.clone();
                return Task::perform(async move { service.preview(&key).await }, move |v| {
                    Msg::Previewed(epoch, url.clone(), v)
                });
            }
            Msg::Previewed(epoch, url, Some(v)) if epoch == self.epoch => {
                self.fx.previews.insert(url.clone(), Some(v));
                for c in &mut self.chats {
                    for m in &mut c.entries {
                        if m.urls.contains(&url) {
                            m.version += 1;
                        }
                    }
                }
            }
            Msg::Menu(id, mid, body) => {
                self.fx.hover = None;
                self.fx.menu = Some((id, self.fx.point(id), mid, body));
            }
            Msg::Copy(body) => {
                self.fx.menu = None;
                return iced::clipboard::write(body);
            }
            Msg::KeyMenu(id) if self.fx.menu.is_none() => {
                return crate::ui::tab::locate(id).map(move |(mid, at)| Msg::MenuAt(id, mid, at));
            }
            Msg::KeyMenu(_) => {}
            Msg::MenuAt(id, mid, at) => {
                let i = self.index(id);
                let Some(body) = self
                    .chats
                    .get(i)
                    .and_then(|c| c.entries.iter().find(|m| m.id == mid).map(Entry::menu_text))
                else {
                    return Task::none();
                };
                self.fx.hover = None;
                self.fx.menu = Some((id, at, mid, body));
                // Move focus into the menu; the row keeps its own focus for
                // when the menu closes.
                return crate::ui::tab::traverse(id, false);
            }
            Msg::Safety(op) => return self.safety(op),
            Msg::HideMenu => self.fx.menu = None,
            Msg::Escape(_) if self.fx.menu.is_some() => self.fx.menu = None,
            Msg::KeepHover => self.fx.hover_version += 1,
            Msg::LeaveHover => return self.fx.leave(),
            Msg::EndHover(n) if n == self.fx.hover_version => self.fx.hover = None,
            Msg::Hover(id, i, mid, icon, show) => {
                if show {
                    self.fx.hover_version += 1;
                    if self
                        .fx
                        .hover
                        .as_ref()
                        .is_none_or(|h| h.0 != id || h.2 != i || h.3 != mid || h.4 != icon)
                    {
                        self.fx.hover = Some((id, self.fx.point(id), i, mid, icon));
                    }
                    return self.roster(i);
                }
                if self
                    .fx
                    .hover
                    .as_ref()
                    .is_some_and(|h| h.0 == id && h.3 == mid && h.4 == icon)
                {
                    return self.fx.leave();
                }
            }
            Msg::Tick => {
                self.desktop.finish_slide();
                if self
                    .fx
                    .burst
                    .as_ref()
                    .is_some_and(|b| b.3.elapsed().as_millis() >= 640)
                {
                    self.fx.burst = None
                }
            }
            Msg::EmojiSearch(s) => {
                self.fx.picker_search = s;
                return operation::scroll_to("emoji-grid", AbsoluteOffset { x: 0., y: 0. });
            }
            Msg::SidebarScrolled(offset, height) => self.sidebar = Sidebar { offset, height },
            Msg::BenchScroll(id, y) => {
                return operation::scroll_to(id, AbsoluteOffset { x: 0., y });
            }
            Msg::BenchmarkFrame => {
                if self.benchmark.as_ref().is_some_and(|b| b.large) {
                    let first = &self.chats[0];
                    if first.loading || first.paging {
                        return Task::none();
                    }
                    if first.more {
                        return self.update(Msg::Older(self.epoch, 0));
                    }
                }
                return match self.benchmark.as_mut().and_then(|b| b.next(self.main)) {
                    Some(action) => self.update(action),
                    None => iced::exit(),
                };
            }
            Msg::FocusComposer => return operation::focus("compose"),
            Msg::Scale(id, s) => {
                self.scales.insert(id, s);
            }
            Msg::Fetch(key, bytes) => {
                return Pool::load(self.epoch, self.active.service.clone(), key, bytes);
            }
            Msg::Fetched(epoch, key, result) if epoch == self.epoch => {
                self.pool.finish(&key, result)
            }
            Msg::Dismiss => {
                if let Some((id, None)) = self.picker.take() {
                    let i = self.index(id);
                    return focus_at(
                        i,
                        id != self.main,
                        self.chats[i].caret.get().unwrap_or_default().1,
                    );
                }
            }
            Msg::Pack(n) => {
                self.pack = n;
                self.fx.picker_search.clear();
                return Task::batch([
                    operation::scroll_to("emoji-grid", AbsoluteOffset { x: 0., y: 0. }),
                    operation::scroll_to(
                        "emoji-rail",
                        AbsoluteOffset {
                            x: (n as f32 * 43. - 159.).max(0.),
                            y: 0.,
                        },
                    ),
                ]);
            }
            Msg::View(action) => return self.media_action(action),
            #[cfg(windows)]
            Msg::Escape(id)
                if self.layers.player.as_ref().is_some_and(|p| {
                    p.window == id && p.voice.as_ref().is_some_and(|v| v.menu)
                }) =>
            {
                return self.media_action(viewer::Action::VoiceSpeed(None));
            }
            Msg::Escape(id) if self.layers.open(id) => {
                return self.media_action(viewer::Action::Close(id));
            }
            Msg::Escape(id)
                if self.picker.is_none()
                    && self
                        .chats
                        .get(self.index(id))
                        .is_some_and(|c| c.query.is_some()) =>
            {
                let i = self.index(id);
                self.chats[i].query = None;
            }
            Msg::Escape(_) if self.picker.is_some() => return self.update(Msg::Dismiss),
            Msg::Escape(id) if self.desktop.seeking.contains_key(&id) => {
                if matches!(
                    self.desktop.seeking.remove(&id),
                    Some((_, desktop::Target::Unread))
                ) {
                    self.fx.cancelled_unread.insert(id);
                }
            }
            Msg::Picker(id, target) => {
                self.fx.menu = None;
                self.fx.picker_search.clear();
                self.picker = Some((id, target));
                if self.packs.is_empty() && !self.catalog_pending {
                    self.catalog_pending = true;
                    let epoch = self.epoch;
                    let service = self.active.service.clone();
                    return Task::perform(async move { service.packs().await }, move |p| {
                        Msg::Packs(epoch, p)
                    });
                }
            }
            Msg::Packs(epoch, r) if epoch == self.epoch => {
                self.catalog_pending = false;
                match r {
                    Ok(p) => self.packs = p,
                    Err(e) => self.status = e,
                }
            }
            Msg::Insert(i, icon) => {
                let pos = self.chats[i].insert(&icon.token());
                if self.picker.is_none() {
                    return focus_at(i, false, pos);
                }
                return operation::move_cursor_to(
                    if self.picker.as_ref().is_some_and(|(w, _)| *w != self.main) {
                        format!("compose-{i}")
                    } else {
                        "compose".into()
                    },
                    pos,
                );
            }
            Msg::Bounds(id, size, point) if id == self.main => {
                if let Some(s) = size {
                    let _ = self.desktop_action(Command::Size(id, s.width));
                }
                if self.preferences.is_some() {
                    let point = appearance::window_position(size, point, self.look.zoom());
                    return window::is_maximized(id)
                        .map(move |max| Msg::Remember(size, point, max));
                }
            }
            Msg::Remember(size, point, max) => {
                if let Some(p) = &mut self.preferences {
                    p.record(size, point, max, self.scales.get(&self.main).copied());
                }
            }
            Msg::Closed(id) => return self.window_closed(id),
            Msg::Escape(id)
                if self
                    .chats
                    .get(self.index(id))
                    .is_some_and(|c| c.correction.is_some()) =>
            {
                return self.correct(self.index(id), edits::Op::Cancel(id));
            }
            Msg::Escape(id) if id != self.main => return window::close(id),
            Msg::Alerts(edit) => return self.alert_settings(edit),
            Msg::Organize(change) => return self.organize(change),
            Msg::PinsLoaded(epoch, serial, r) => return self.pins_loaded(epoch, serial, r),
            Msg::Escape(id) if id == self.main && self.organization.sync.is_some() => {
                return self.organize(organization::Change::CancelPins);
            }
            Msg::Escape(_) if self.desktop.open && self.search.is_empty() => {
                return self.desktop_action(Command::Back);
            }
            Msg::Escape(_) => {
                self.search.clear();
                return Task::batch([
                    self.sidebar.reveal(
                        self.filtered()
                            .iter()
                            .position(|i| *i == self.current)
                            .unwrap_or_default(),
                    ),
                    operation::focus("compose"),
                ]);
            }
            Msg::FindMessage(edit) => return self.message_search(edit),
            Msg::Select(i) | Msg::SelectResult(i, _)
                if i < self.chats.len() && !self.chats[i].archived =>
            {
                let target = if let Msg::SelectResult(_, mid) = msg {
                    Some(mid)
                } else {
                    None
                };
                return self.select_chat(i, target);
            }
            Msg::Search(s) => {
                self.organization.menu = None;
                return self.search_rail(s);
            }
            Msg::ExpandChats => self.desktop.expand_chats = !self.desktop.expand_chats,
            Msg::SearchLoaded(epoch, serial) => {
                self.search_loaded(epoch, serial);
            }
            Msg::Find(source) => return self.find_chat(source),
            Msg::First => return self.first_chat(),
            Msg::Next(backward) => return self.next_chat(backward),

            Msg::Pop if self.desktop.open && !self.chats.is_empty() => return self.pop_out(),
            Msg::Draft(i, value) if self.active.caps.send => {
                self.draft_activity(i, &value);
                let c = &mut self.chats[i];
                c.edit(value);
                if c.query.is_some() {
                    return self.roster(i);
                }
            }
            Msg::ExpireTyping => self.expire(std::time::Instant::now()),
            Msg::Expand(i, mid) => self.chats[i].toggle_events(&mid),
            Msg::Members(epoch, i, r) if epoch == self.epoch => return self.members_loaded(i, r),
            Msg::Suggest(id, back)
                if self.showing(id, self.index(id)) && self.index(id) < self.chats.len() =>
            {
                let idx = self.index(id);
                let c = &mut self.chats[idx];
                let n = c.candidates().len();
                if n > 0 {
                    c.suggestion = (c.suggestion + if back { n - 1 } else { 1 }) % n;
                }
            }
            Msg::Highlights(op) => return self.highlight_action(*op),
            Msg::Mention(id, i, user) => {
                let c = &mut self.chats[i];
                if let Some(range) = c.query.clone() {
                    let name = format!("@{}", user.name);
                    let start = range.start;
                    let pos = c.replace(range, &format!("{name} "));
                    c.mentions.push(Mention {
                        user_id: user.id,
                        range: start..start + name.len(),
                    });
                    return focus_at(i, id != self.main, pos);
                }
            }
            Msg::Correct(i, op) => return self.correct(i, op),
            Msg::Recover(i, op) => return self.recover(i, op),
            Msg::Reorder(i, a, b) => {
                let images = &mut self.chats[i].attachments;
                if a < images.len() && b < images.len() {
                    images.swap(a, b);
                }
            }
            Msg::Send(i)
                if self.active.caps.send
                    && self.picker.is_none()
                    && self.chats[i].can_post(&self.active.me.id)
                    && self.chats[i].preparing == 0
                    && self.chats[i].reviews.is_empty() =>
            {
                return self.write(i, None);
            }
            Msg::React(i, message, icon) if self.active.caps.like => {
                return self.react(i, message, icon);
            }
            Msg::Reacted(epoch, i, id, next, result) if epoch == self.epoch => {
                return self.reaction_written(i, id, next, result);
            }
            Msg::Written(epoch, i, result) if epoch == self.epoch => {
                return self.message_written(i, result);
            }
            Msg::Drop(id, path) if self.active.caps.images && self.showing(id, self.index(id)) => {
                let i = self.index(id);
                return self.update(Msg::Files(self.epoch, i, vec![path]));
            }
            Msg::Pin(op) => self.pin_action(op),
            #[cfg(windows)]
            Msg::Camera(id, i) if self.showing(id, i) && self.active.caps.images => {
                return self.take_photo(id, i);
            }
            Msg::SaveFile(i, Media::File { name, source, .. }) => {
                return self.save_file(i, name, source);
            }
            Msg::FileSaved(epoch, i, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.gallery.save_error = result.err();
                if let Some(error) = &c.gallery.save_error {
                    c.notice.clone_from(error);
                }
            }
            Msg::Documents(i) if self.active.caps.images => return self.pick_documents(i),
            Msg::Browse(i) if self.active.caps.images => return self.pick_media(i),
            Msg::Files(epoch, i, paths) if epoch == self.epoch && !paths.is_empty() => {
                return self.prepare_selection(epoch, i, paths);
            }
            Msg::Paste(i) if self.active.caps.images => return self.paste(i),
            Msg::Pasted(epoch, i, result) if epoch == self.epoch => return self.pasted(i, result),
            Msg::Prepared(epoch, i, items) if epoch == self.epoch && self.active.caps.images => {
                let c = &mut self.chats[i];
                c.preparing = c.preparing.saturating_sub(1);
                return self.queue_reviews(i, items);
            }
            #[cfg(test)]
            Msg::Attach(epoch, i, images) if epoch == self.epoch && self.active.caps.images => {
                let c = &mut self.chats[i];
                c.preparing = c.preparing.saturating_sub(1);
                c.add_images(images)
            }
            Msg::Remove(i, j) => {
                let c = &mut self.chats[i];
                if j < c.attachments.len() {
                    c.attachments.remove(j);
                    c.notice.clear();
                }
            }
            Msg::Login
                if self.welcome
                    && self.agreed
                    && self.pending.is_none()
                    && !self.busy
                    && self.previous.is_none() =>
            {
                return self.login();
            }
            Msg::Resumed(resume) => return self.resumed(resume),
            Msg::Auth(result) => return self.authenticated(result),
            Msg::LoadGroups if !self.busy => return self.load_groups(),
            Msg::Groups(result) => return self.groups_loaded(result),
            Msg::Refresh(i) => return self.refresh(i),
            Msg::Cached(epoch, i, rows) if epoch == self.epoch && !rows.is_empty() => {
                return self.cached_history(i, rows);
            }
            Msg::History(epoch, i, result) if epoch == self.epoch => {
                return self.history_loaded(i, result);
            }
            Msg::Older(epoch, i) if epoch == self.epoch => return self.older(epoch, i),
            Msg::Page(epoch, i, cursor, r) if epoch == self.epoch => {
                return self.page_loaded(i, cursor, r);
            }
            Msg::Logout if !self.busy && (self.pending.is_some() || self.previous.is_some()) => {
                self.confirm_logout = true;
            }
            Msg::ConfirmLogout(false) => self.confirm_logout = false,
            Msg::ConfirmLogout(true) if self.confirm_logout && !self.busy => {
                return self.leave();
            }
            Msg::Capture if self.previous.is_none() && self.pending.is_none() => {
                let name = if self.dark {
                    "target/dark.png"
                } else {
                    "target/light.png"
                };
                return window::screenshot(self.main).map(move |s| {
                    ::image::save_buffer(
                        name,
                        &s.rgba,
                        s.size.width,
                        s.size.height,
                        ::image::ColorType::Rgba8,
                    )
                    .unwrap();
                    Msg::Saved
                });
            }
            Msg::Saved => return iced::exit(),
            _ => {}
        }
        Task::none()
    }
}

/// Map a key press to a window-level shortcut. Kept free of `self` so the
/// subscription can call it and tests can check it.
pub(crate) fn shortcut(
    id: Id,
    key: Key<&str>,
    modifiers: keyboard::Modifiers,
    status: iced::event::Status,
) -> Option<Msg> {
    match key {
        Key::Named(Named::ArrowUp) => Some(Msg::Suggest(id, true)),
        Key::Named(Named::ArrowDown) => Some(Msg::Suggest(id, false)),
        Key::Character("v") if modifiers.command() && status == iced::event::Status::Ignored => {
            Some(Msg::View(viewer::Action::Paste(id)))
        }
        Key::Character("f") if modifiers.command() => {
            Some(Msg::FindMessage(search::Edit::Open(id)))
        }
        Key::Character("k") if modifiers.command() => Some(Msg::Find(id)),
        Key::Character("o") if modifiers.command() => Some(Msg::Pop),
        Key::Named(Named::Tab) if modifiers.command() => Some(Msg::Next(modifiers.shift())),
        Key::Named(Named::Tab) => Some(Msg::Tab(id, modifiers.shift())),
        Key::Named(Named::Escape) => Some(Msg::Escape(id)),
        Key::Named(Named::ContextMenu) => Some(Msg::KeyMenu(id)),
        Key::Named(Named::F10) if modifiers.shift() => Some(Msg::KeyMenu(id)),
        _ => None,
    }
}
