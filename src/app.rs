pub mod campus;
pub mod desktop;

mod events;
pub mod manage;
pub mod organization;
pub mod planning;
pub mod uploads;
use desktop::{Command, Desktop, Inbox};
pub mod activity;
#[cfg(test)]
mod tests;

pub mod calendar;
pub mod profile;

pub mod presence;
use crate::media::{Frames, Pool};
use crate::{branding, compose, viewer};
use chat_service::{Bytes, Icon, PAGE, Pack, Reaction, replace_reaction};
use chat_service::{Capabilities, Conversation, Draft, Kind, Media, Message, Service, User};
use chat_service::{MAX_IMAGES, Mention, track_edit};
use chrono::{DateTime, Local};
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
pub struct Entry {
    pub other_attachment: bool,
    pub kind: chat_service::MessageKind,
    pub span: usize,
    pub expanded: bool,
    pub reply: Option<chat_service::Reply>,
    pub author: String,
    pub timestamp: i64,
    pub urls: Vec<String>,
    pub links: Vec<chat_service::LinkPreview>,
    pub id: String,
    pub mine: bool,
    pub name: String,
    pub time: String,
    pub day: String,
    pub body: String,
    pub media: Option<Media>,
    pub photo: Option<String>,
    pub extra_images: Vec<Media>,
    pub mentions: Vec<Mention>,
    pub reactions: Vec<Reaction>,
    pub height: crate::virtual_list::Measure,
    pub version: u64,
}
impl Entry {
    /// The text "Copy message" places on the clipboard.
    pub fn menu_text(&self) -> String {
        if !self.body.is_empty() {
            return self.body.clone();
        }
        match &self.media {
            Some(Media::Remote(url) | Media::Video { url, .. }) => url.clone(),
            _ => "Image".into(),
        }
    }
    pub fn from_message(m: Message, me: &str) -> Self {
        let mine = m.author.id == me;
        let (time, day) = DateTime::from_timestamp(m.timestamp, 0)
            .map(|t| {
                let t = t.with_timezone(&Local);
                let day = match (Local::now().date_naive() - t.date_naive()).num_days() {
                    0 => "Today".into(),
                    1 => "Yesterday".into(),
                    _ => crate::regional::REGION.date(t.date_naive()),
                };
                (crate::regional::REGION.time(t.time()), day)
            })
            .unwrap_or_default();
        Self {
            kind: m.kind,
            other_attachment: m.other_attachment,
            span: 1,
            expanded: false,
            reply: m.reply,
            author: m.author.id,
            timestamp: m.timestamp,
            urls: crate::ui::urls(&m.body),
            links: m.links,
            id: m.id,
            mine,
            name: if mine { "You".into() } else { m.author.name },
            time,
            day,
            body: m.body,
            media: m.media,
            photo: m.author.photo,
            extra_images: m.extra_images,
            reactions: m.reactions,
            mentions: m.mentions,
            height: Default::default(),
            version: 0,
        }
    }
}

pub struct Pending {
    pub entry: Entry,
    pub progress: chat_service::Progress,
    pub started: std::time::Instant,
}
// A disk page can be older than the inbox, or belong to a now-empty chat.
// Keep the inbox head until history or a live message supplies current data.
#[derive(Default)]
enum InboxHead {
    #[default]
    Timeline,
    Summary(Option<Box<Entry>>),
}

#[derive(Default)]
pub struct Chat {
    inbox_head: InboxHead,
    pub pending: Option<Pending>,
    pub reviews: std::collections::VecDeque<crate::prepare::Review>,
    pub rendering: bool,
    pub edit_error: String,
    pub board: planning::Board,
    pub admin_busy: bool,
    pub details: Option<chat_service::GroupInfo>,
    pub archived: bool,
    erased: std::collections::HashSet<String>,
    pub peer: Option<String>,
    pub reply: Option<chat_service::Reply>,
    pub quoting: std::collections::HashSet<String>,
    pub quotes: HashMap<String, chat_service::Reply>,
    pub tail: u64,
    pub snapshot: u64,
    bump: u64,
    arrivals: Vec<Message>,
    last_read: Option<String>,
    notice_generation: u64,
    has_notices: bool,
    pub id: String,
    pub name: String,
    search_key: String,
    pub revision: u64,
    pub subtitle: String,
    pub presence: presence::Presence,
    pub group: bool,
    pub avatar: Option<&'static [u8]>,
    pub photo: Option<String>,
    pub default_reaction: Icon,
    pub paging: bool,
    pub more: bool,
    pub page_error: bool,
    pub entries: std::collections::VecDeque<Entry>,
    pub known: std::collections::HashSet<String>,
    pub unread: u32,
    pub boundary: Option<String>,
    pub reminder: Option<String>,
    pub draft: String,
    pub attachments: Vec<Media>,
    pub preparing: usize,
    pub mentions: Vec<Mention>,
    pub query: Option<std::ops::Range<usize>>,
    pub members: Option<Vec<User>>,
    pub loading_members: bool,
    pub suggestion: usize,
    pub caret: compose::Caret,
    pub gallery: viewer::Gallery,
    pub loading: bool,
    pub notice: String,
    pub writing: bool,
    sending: Option<Draft>,
    pub loaded: bool,
    updated: Option<std::time::Instant>,
}
impl Chat {
    pub fn matches_search(&self, term: &str) -> bool {
        term.is_empty() || self.search_key.contains(term)
    }
    fn latest(&self) -> Option<&Entry> {
        match &self.inbox_head {
            InboxHead::Timeline => self.entries.back(),
            InboxHead::Summary(entry) => entry.as_deref(),
        }
    }

    pub fn inbox_preview(&self) -> Option<&Entry> {
        self.pending
            .as_ref()
            .map(|p| &p.entry)
            .or_else(|| match &self.inbox_head {
                InboxHead::Timeline => self.last_visible(),
                InboxHead::Summary(entry) => entry.as_deref(),
            })
    }

    fn set_boundary(&mut self, mid: Option<String>) {
        if self.boundary == mid {
            return;
        }
        for m in self.boundary.iter().chain(mid.iter()) {
            if let Some(e) = self.entries.iter().find(|e| &e.id == m) {
                e.height.set([None, None]);
            }
        }
        self.boundary = mid;
        self.revision += 1;
    }
    fn from_info(c: Conversation, me: &str) -> Self {
        let subtitle = match c.kind {
            Kind::Direct => "Direct message".into(),
            Kind::Group { members: Some(n) } if n > 0 => format!("{n} members"),
            Kind::Group { .. } => "Group".into(),
        };
        Self {
            peer: c.peer,
            id: c.id,
            search_key: c.name.to_lowercase(),
            name: c.name,
            group: c.kind != Kind::Direct,
            avatar: c.avatar,
            photo: c.photo,
            default_reaction: c.default_reaction,
            subtitle,
            unread: c.unread,
            entries: c
                .latest
                .into_iter()
                .map(|m| Entry::from_message(m, me))
                .collect(),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub enum Msg {
    Organize(organization::Change),
    Plan(Box<planning::Op>),
    Presence(u64, usize, presence::Action),
    AccountEdit(profile::Edit),
    Calendar(Box<calendar::Op>),
    Manage(manage::Edit),
    Desk(Command),
    Tab(Id, bool),
    Done,
    Focused(Id, bool),
    Live(u64, chat_service::Live),
    Campus(Box<campus::Op>),
    Pull(bool),
    Sync,
    Synced(u64, Result<Inbox, String>),
    Scrolled(Id, usize, bool, bool),
    Bottom(Id),
    EmojiSearch(String),
    Url(String),
    LoadThumbnail(String),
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
    Find(Id),
    Next(bool),
    First,
    Escape(Id),
    ToggleTheme,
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
    Review(uploads::Op),
    Prepared(u64, usize, Vec<Result<crate::prepare::Prepared, String>>),
    #[cfg(test)]
    Attach(u64, usize, Vec<Result<Media, String>>),
    Remove(usize, usize),
    Mention(Id, usize, User),
    Members(u64, usize, Result<Box<chat_service::GroupInfo>, String>),
    Expand(usize, String),
    Suggest(Id, bool),
    View(viewer::Action),
    Welcome(bool),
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

impl Chat {
    pub fn sending_images(&self) -> Option<usize> {
        self.sending
            .as_ref()
            .map(|d| d.images.len())
            .filter(|&n| n > 0)
    }
    pub fn candidates(&self) -> Vec<&User> {
        let Some(r) = &self.query else { return vec![] };
        let Some(term) = self.draft.get(r.start + 1..r.end) else {
            return vec![];
        };
        let term = term.to_lowercase();
        self.members
            .iter()
            .flatten()
            .filter(|m| m.name.to_lowercase().contains(&term))
            .take(4)
            .collect()
    }
    fn edit(&mut self, value: String) {
        let same = self
            .draft
            .chars()
            .rev()
            .zip(value.chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum::<usize>();
        let end = value.len() - same;
        track_edit(&self.draft, &value, &mut self.mentions);
        self.query = value[..end]
            .rfind('@')
            .filter(|&at| {
                let term = &value[at + 1..end];
                (at == 0 || value[..at].ends_with(char::is_whitespace))
                    && term.len() <= 80
                    && !term.starts_with(char::is_whitespace)
                    && !term.contains(':')
                    && !self.mentions.iter().any(|m| m.range.contains(&at))
            })
            .map(|start| start..end);
        self.suggestion = 0;
        self.draft = value;
    }
    fn replace(&mut self, range: std::ops::Range<usize>, text: &str) -> usize {
        let end = range.start + text.len();
        let mut next = self.draft.clone();
        next.replace_range(range, text);
        self.edit(next);
        self.query = None;
        let pos = compose::Display::new(&self.draft[..end]).len();
        self.caret.set(Some((pos, pos)));
        pos
    }
    fn insert(&mut self, text: &str) -> usize {
        let range = compose::Display::new(&self.draft).range(&self.caret);
        self.replace(range, text)
    }
    fn slots(&self) -> usize {
        // Reserve space to restore the previous draft if an upload fails.
        MAX_IMAGES.saturating_sub(
            self.attachments.len() + self.reviews.len() + self.sending_images().unwrap_or_default(),
        )
    }
    fn add_images(&mut self, images: Vec<Result<Media, String>>) {
        for image in images {
            if self.slots() == 0 {
                self.notice = "Up to 10 attachments per message.".into();
                break;
            }
            match image {
                Ok(img) => self.attachments.push(img),
                Err(e) => self.notice = e,
            }
        }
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
fn prepare_files(epoch: u64, i: usize, paths: Vec<PathBuf>) -> Task<Msg> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                paths
                    .into_iter()
                    .take(MAX_IMAGES)
                    .map(crate::prepare::prepare)
                    .collect()
            })
            .await
            .unwrap_or_else(|_| vec![Err("Image processing failed.".into())])
        },
        move |v| Msg::Prepared(epoch, i, v),
    )
}

fn suggested_document_name(name: String) -> String {
    if chat_service::valid_document(&name) && !matches!(name.trim(), "." | "..") {
        name
    } else {
        "attachment.download".into()
    }
}

impl App {
    /// Sign out of every open account, forgetting remembered sign-ins, and
    /// return to the welcome screen.
    fn leave(&mut self) -> Task<Msg> {
        // Forget the remembered sign-in of every account being left.
        let leaving: Vec<Service> = self
            .pending
            .iter()
            .map(|a| a.service.clone())
            .chain(self.previous.is_some().then(|| self.active.service.clone()))
            .collect();
        let forget = Task::batch(
            leaving
                .into_iter()
                .map(|s| Task::future(async move { s.sign_out().await }).discard()),
        );
        self.confirm_logout = false;
        self.welcome = true;
        self.legal = None;
        self.agreed = false;
        self.pending = None;
        self.status.clear();
        if let Some((account, chats)) = self.previous.take() {
            self.epoch += 1;
            self.desktop.reset();
            self.fx = Default::default();
            self.layers = Default::default();
            self.pool = Pool::default();
            self.picker = None;
            self.pack = 0;
            self.packs.clear();
            self.catalog_pending = false;
            self.active = account;
            self.chats = chats;
            self.organization.activate(&self.active.me.id, &self.chats);
            self.current = 0;
            self.search.clear();
            for c in &mut self.chats {
                c.loading = false;
                c.writing = false;
                c.sending = None;
                c.pending = None;
                c.reviews.clear();
                c.rendering = false;
                c.edit_error.clear();
                c.gallery.refresh();
                c.preparing = 0;
                c.loading_members = false;
                c.paging = false;
                c.loaded = false;
            }
            return Task::batch([forget, self.sidebar.jump(0.), self.close_popouts()]);
        }
        forget
    }

    #[cfg(test)]
    pub fn boot(
        active: Account,
        list: Vec<Conversation>,
        connect: Option<Connect>,
    ) -> (Self, Task<Msg>) {
        Self::boot_with(active, list, connect, None)
    }
    /// Boot, then reopen a remembered sign-in when starting signed out. The
    /// welcome screen stays up, busy, until GroupMe answers.
    pub fn boot_with(
        active: Account,
        mut list: Vec<Conversation>,
        connect: Option<Connect>,
        reopen: Option<Reopen>,
    ) -> (Self, Task<Msg>) {
        let mut initial = settings(true);
        let preferences = crate::preferences::Preferences::load(&mut initial);
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--narrow") {
            initial.size = initial.min_size.unwrap();
        }
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--wide") {
            initial.size = (1250., 690.).into();
        }
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--compact") {
            initial.size = (600., 560.).into();
        }
        let compact_header = initial.size.width < 805.;
        let wide = initial.size.width >= 1200.;
        let narrow = initial.size.width < 600.;
        let (main, open) = branding::open(initial);
        let capture = cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview");
        let show = (capture && !std::env::args().any(|s| s == "--empty"))
            || std::env::args().any(|s| s == "--bench-ui");
        let mut app = Self {
            confirm_logout: false,
            welcome: active.me.id.is_empty(),
            legal: None,
            agreed: false,
            desktop: Desktop {
                open: show && !list.is_empty(),
                narrow,
                wide,
                compact_header,
                notifier: (!capture && connect.is_some()).then(|| {
                    crate::notifications::Queue::new(crate::notifications::Native::default())
                }),
                ..Default::default()
            },
            fx: Default::default(),
            layers: Default::default(),
            pool: Pool::default(),
            scales: HashMap::new(),
            picker: None,
            pack: 0,
            packs: vec![],
            catalog_pending: false,
            sidebar: Sidebar {
                offset: 0.,
                height: 760.,
            },
            benchmark: crate::benchmark::Benchmark::configure(&mut list),
            main,
            windows: HashMap::new(),
            current: 0,
            dark: preferences
                .as_ref()
                .and_then(|p| p.dark)
                .unwrap_or_else(|| !std::env::args().any(|s| s == "--light")),
            organization: organization::Organization::load(preferences.is_some()),
            preferences,
            chats: list
                .into_iter()
                .map(|c| Chat::from_info(c, &active.me.id))
                .collect(),
            search: String::new(),
            busy: false,
            status: String::new(),
            active,
            pending: None,
            connect,
            epoch: 0,
            previous: None,
        };
        app.organization.activate(&app.active.me.id, &app.chats);
        if capture && std::env::args().any(|s| s == "--inbox") && app.chats.len() > 4 {
            use organization::Change;
            app.chats[4].draft = "See you tomorrow".into();
            for (i, change) in [(4, Change::Pin), (1, Change::Archive), (0, Change::Pin)] {
                app.organization.menu = Some(i);
                let _ = app.organize(change);
            }
            if std::env::args().any(|s| s == "--options") {
                app.organization.menu = Some(0);
            }
        }
        let task = open.then(move |id| {
            if capture {
                Task::perform(
                    tokio::time::sleep(std::time::Duration::from_millis(
                        if std::env::args()
                            .any(|s| matches!(s.as_str(), "--video-test" | "--trim-test"))
                        {
                            3100
                        } else {
                            600
                        },
                    )),
                    |_| Msg::Capture,
                )
            } else {
                window::scale_factor(id).map(move |s| Msg::Scale(id, s))
            }
        });
        if capture && std::env::args().any(|a| a == "--catch-up") && !app.chats.is_empty() {
            app.chats[0].unread = 3;
            app.desktop
                .seeking
                .insert(main, (0, desktop::Target::Unread));
        }
        let load = if !app.desktop.open {
            Task::none()
        } else {
            Task::batch([app.refresh(0), app.roster(0)])
        };
        let tab = if capture && std::env::args().any(|s| s == "--tab") {
            Task::perform(
                tokio::time::sleep(std::time::Duration::from_millis(300)),
                move |_| Msg::Tab(main, false),
            )
        } else {
            Task::none()
        };
        if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--my-calendar")
            && app.chats.len() > 2
        {
            app.preview_calendar();
        }
        let preview = if capture && std::env::args().any(|s| s == "--picker") {
            app.update(Msg::Picker(main, None))
        } else if capture
            && std::env::args().any(|s| s == "--local")
            && std::env::args().any(|s| s == "--campus")
        {
            let tab = if std::env::args().any(|s| s == "--school-profile") {
                chat_service::campus::Tab::Profile
            } else if std::env::args().any(|s| s == "--students") {
                chat_service::campus::Tab::Students
            } else {
                chat_service::campus::Tab::Groups
            };
            app.campus(campus::Op::Browse(tab))
        } else {
            Task::none()
        };
        let extra = if capture && std::env::args().any(|s| s == "--unread" || s == "--history") {
            Task::perform(
                tokio::time::sleep(std::time::Duration::from_millis(100)),
                |_| Msg::BenchScroll("thread", 330.),
            )
        } else if capture && std::env::args().any(|s| s == "--account") {
            let _ = app.update(Msg::AccountEdit(profile::Edit::Open));
            if std::env::args().any(|s| s == "--changed") {
                app.desktop.account.photo = Some(Media::Encoded(
                    "fixture-account".into(),
                    Bytes::from_static(include_bytes!("../assets/branding/app-icon-128.png")),
                ));
                app.update(Msg::AccountEdit(profile::Edit::Name("Jamie Morgan".into())))
            } else {
                Task::none()
            }
        } else if capture && std::env::args().any(|s| s == "--wrap") {
            let line = "A message with several lines of text :gm_0_0: and a longer thought that wraps around. ";
            let _ = app.update(Msg::Draft(0, line.repeat(5)));
            focus_at(0, false, compose::Display::new(&app.chats[0].draft).len())
        } else if capture && std::env::args().any(|s| s == "--emoji") {
            app.update(Msg::Draft(0, ":gm_0_0:".into()))
        } else if capture && std::env::args().any(|s| s == "--gallery") {
            let task = app.update(Msg::View(viewer::Action::Gallery(main)));
            if std::env::args().any(|s| s == "--files") {
                let _ = app.update(Msg::View(viewer::Action::Files(
                    main,
                    Some(if std::env::args().any(|s| s == "--filtered") {
                        "route".into()
                    } else {
                        String::new()
                    }),
                )));
            }
            task
        } else if capture && std::env::args().any(|s| s == "--cards") {
            if let Some(art) = app.chats[0].avatar {
                app.chats[0].attachments = vec![Media::Illustration(art); 3]
            }
            app.update(Msg::Draft(
                0,
                "Sunrise :gm_0_0: on the ridge :gm_0_1: @ma".into(),
            ))
        } else {
            Task::none()
        };
        let resume = match reopen {
            Some(reopen) if app.welcome && !capture => {
                app.busy = true;
                app.status = "Signing in…".into();
                Task::perform(reopen(), Msg::Resumed)
            }
            _ => Task::none(),
        };
        (app, Task::batch([task, load, preview, extra, tab, resume]))
    }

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
                    .map(|m| m.timestamp),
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

    fn refresh(&mut self, i: usize) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.archived || c.loading || c.writing {
            return Task::none();
        }
        c.loading = true;
        c.notice.clear();
        let id = c.id.clone();
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let cached = if !c.loaded {
            let s = service.clone();
            let key = id.clone();
            Task::perform(async move { s.cached_history(&key).await }, move |v| {
                Msg::Cached(epoch, i, v.unwrap_or_default())
            })
        } else {
            Task::none()
        };
        cached.chain(Task::perform(
            async move { service.history(&id).await },
            move |rows| Msg::History(epoch, i, rows),
        ))
    }

    fn write(&mut self, i: usize, like: Option<(String, Icon)>) -> Task<Msg> {
        let c = &mut self.chats[i];
        if c.loading || c.writing {
            return Task::none();
        }
        let id = c.id.clone();
        let service = self.active.service.clone();
        let epoch = self.epoch;
        let draft = Draft {
            reply: c.reply.clone(),
            body: c.draft.clone(),
            images: c.attachments.clone(),
            mentions: c.mentions.clone(),
        };
        c.notice.clear();
        if let Some((message, icon)) = like {
            let Some(m) = c.entries.iter().find(|m| m.id == message) else {
                return Task::none();
            };
            let next = (!m.reactions.iter().any(|r| r.mine && r.icon == icon)).then_some(icon);
            c.writing = true;
            let mid = message.clone();
            let value = next.clone();
            return Task::perform(
                async move { service.react(&id, &mid, value).await },
                move |res| Msg::Reacted(epoch, i, message.clone(), next.clone(), res),
            );
        }
        if draft.body.trim().is_empty() && draft.images.is_empty() {
            return Task::none();
        }
        c.writing = true;
        let progress = chat_service::Progress::new(draft.images.len());
        let me = &self.active.me;
        let entry = Entry::from_message(
            Message {
                source_guid: None,
                id: String::new(),
                body: draft.body.clone(),
                timestamp: chrono::Utc::now().timestamp(),
                author: me.clone(),
                kind: chat_service::MessageKind::Normal,
                mentions: draft.mentions.clone(),
                reply: draft.reply.clone(),
                media: draft.images.first().cloned(),
                extra_images: draft.images.iter().skip(1).cloned().collect(),
                links: vec![],
                reactions: vec![],
                other_attachment: false,
            },
            &me.id,
        );
        c.pending = Some(Pending {
            entry,
            progress: progress.clone(),
            started: std::time::Instant::now(),
        });
        c.tail += 1;
        c.revision += 1;
        c.sending = Some(draft.clone());
        c.reply = None;
        c.draft.clear();
        c.attachments.clear();
        c.mentions.clear();
        c.query = None;
        c.caret.set(None);
        for window in std::iter::once(self.main).chain(self.windows.keys().copied()) {
            if self.showing(window, i) {
                self.desktop.seeking.remove(&window);
                self.fx.jump(window, None);
            }
        }
        Task::perform(
            async move { service.send_with_progress(&id, draft, progress).await },
            move |r| Msg::Written(epoch, i, r.map(Box::new)),
        )
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        // No chat shortcuts, dropped files or delayed chat actions on the sign-in screen.
        if self.welcome
            && !matches!(
                &msg,
                Msg::Welcome(_)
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
                    | Msg::Desk(Command::Size(..))
                    | Msg::Tab(..)
                    | Msg::Escape(_)
                    | Msg::Scale(..)
            )
        {
            return Task::none();
        }
        match msg {
            Msg::Escape(id) if self.confirm_logout && id == self.main => {
                self.confirm_logout = false
            }
            Msg::Next(_)
            | Msg::Find(_)
            | Msg::Pop
            | Msg::Drop(..)
            | Msg::View(viewer::Action::Paste(_))
                if self.confirm_logout => {}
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
            Msg::Agree(value) if self.welcome && !self.busy => self.agreed = value,
            Msg::Review(op) => return self.review_action(op),
            Msg::Escape(id) if self.layers.editing.is_some_and(|(w, _)| w == id) => {
                return self.review_action(uploads::Op::Cancel);
            }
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
                return self.calendar_action(calendar::Op::Open(false));
            }
            Msg::Plan(op) => return self.planning(*op),
            Msg::Escape(id)
                if matches!(self.desktop.panel,Some((w,desktop::Panel::Plans(_),_)) if w==id)
                    && self.desktop.planner.confirm =>
            {
                self.desktop.planner.confirm = false
            }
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
                self.desktop.panel = None
            }
            Msg::Focused(id, yes) => {
                if yes {
                    let resumed = self.fx.unfocused.remove(&id);
                    let i = self.index(id);
                    self.active.service.check_live();
                    let refresh = if resumed && self.previous.is_some() {
                        self.sync_list()
                    } else {
                        Task::none()
                    };
                    return Task::batch([
                        refresh,
                        if self.showing(id, i) && i < self.chats.len() {
                            self.read(i)
                        } else {
                            Task::none()
                        },
                    ]);
                } else {
                    self.fx.unfocused.insert(id);
                    self.fx.menu = None;
                    self.fx.hover = None;
                }
            }
            Msg::Scrolled(id, i, away, moving) if i == self.index(id) && i < self.chats.len() => {
                if away {
                    self.fx.away.insert(id);
                } else {
                    self.fx.away.remove(&id);
                }
                if moving {
                    self.fx.moving.insert(id);
                } else {
                    self.fx.moving.remove(&id);
                }
                self.fx.hover = None;
                if cfg!(debug_assertions)
                    && away
                    && !moving
                    && self.chats[i].tail == 0
                    && std::env::args().any(|s| s == "--preview")
                    && std::env::args().any(|s| s == "--unread")
                {
                    let service = self.active.service.clone();
                    let id = self.chats[i].id.clone();
                    return Task::perform(
                        async move {
                            let Some(mut m) = service
                                .history(&id)
                                .await
                                .ok()
                                .and_then(|mut rows| rows.pop())
                            else {
                                return Msg::Done;
                            };
                            m.id = "fixture-incoming".into();
                            m.body = "See you on the trail!".into();
                            Msg::Live(0, chat_service::Live::Message(id, Box::new(m)))
                        },
                        |msg| msg,
                    );
                }
                if !moving && self.fx.awaiting_bottom.remove(&id) && !away {
                    self.chats[i].reminder = None;
                }
                if !away && !moving {
                    return self.read(i);
                }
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
                        return task;
                    }
                    Err(e) => self.status = e,
                }
            }
            Msg::Live(epoch, event) if epoch == self.epoch => return self.live(event),
            Msg::Url(url) => {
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
                    return window::is_maximized(id)
                        .map(move |max| Msg::Remember(size, point, max));
                }
            }
            Msg::Remember(size, point, max) => {
                if let Some(p) = &mut self.preferences {
                    p.record(size, point, max, self.scales.get(&self.main).copied());
                }
            }
            Msg::Closed(id) => {
                if id == self.main {
                    if let Some(p) = &mut self.preferences {
                        p.dark = Some(self.dark);
                        p.save();
                        self.organization.save();
                    }
                    return iced::exit();
                }
                self.layers.remove(id);
                self.desktop.seeking.remove(&id);
                if self.desktop.panel.as_ref().is_some_and(|p| p.0 == id) {
                    self.desktop.panel = None
                }
                self.fx.clear(id);
                self.fx.unfocused.remove(&id);
                self.fx.offsets.borrow_mut().retain(|(w, _), _| *w != id);
                self.fx.pointers.borrow_mut().remove(&id);
                self.scales.remove(&id);
                self.picker = None;
                self.windows.remove(&id);
            }
            Msg::Escape(id) if id != self.main => return window::close(id),
            Msg::Organize(change) => return self.organize(change),
            Msg::Escape(_) if self.organization.menu.is_some() => self.organization.menu = None,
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
            Msg::Select(i) if i < self.chats.len() && !self.chats[i].archived => {
                self.active.service.check_live();
                self.organization.menu = None;
                self.desktop.set_open(true);
                self.desktop.seeking.remove(&self.main);
                self.desktop.panel = None;
                self.layers.remove(self.main);
                self.picker = None;
                self.fx.clear(self.main);
                self.current = i;
                self.show_review(i);
                if self.chats[i].unread > 0 || self.chats[i].reminder.is_some() {
                    self.desktop
                        .seeking
                        .insert(self.main, (i, desktop::Target::Unread));
                } else if self
                    .fx
                    .offsets
                    .borrow()
                    .get(&(self.main, i))
                    .is_some_and(|y| *y > 2.)
                {
                    self.fx.away.insert(self.main);
                }
                let load = if !self.chats[i].loaded
                    || self.chats[i]
                        .updated
                        .is_none_or(|t| t.elapsed().as_secs() > 120)
                {
                    self.refresh(i)
                } else {
                    Task::none()
                };
                return Task::batch([
                    load,
                    self.roster(i),
                    self.read(i),
                    self.seek(i),
                    operation::focus("compose"),
                ]);
            }
            Msg::Search(s) => {
                self.organization.menu = None;
                self.search = s;
                return self.sidebar.jump(0.);
            }
            Msg::Find(source) => {
                if self.desktop.narrow {
                    self.desktop.open = false;
                    self.desktop.transition = None;
                }
                let focus = if source == self.main {
                    Task::none()
                } else {
                    window::gain_focus(self.main)
                };
                return Task::batch([
                    focus,
                    operation::focus("search"),
                    operation::select_all("search"),
                ]);
            }
            Msg::First => {
                if let Some(&i) = self.filtered().first() {
                    self.search.clear();
                    return Task::batch([
                        self.sidebar.reveal(
                            self.filtered()
                                .iter()
                                .position(|x| *x == i)
                                .unwrap_or_default(),
                        ),
                        self.update(Msg::Select(i)),
                    ]);
                }
            }
            Msg::Next(backward) => {
                let list = self.filtered();
                if !list.is_empty() {
                    let index = list
                        .iter()
                        .position(|i| self.desktop.open && *i == self.current)
                        .map(|p| {
                            if backward {
                                (p + list.len() - 1) % list.len()
                            } else {
                                (p + 1) % list.len()
                            }
                        })
                        .unwrap_or(if backward { list.len() - 1 } else { 0 });
                    return Task::batch([
                        self.sidebar.reveal(index),
                        self.update(Msg::Select(list[index])),
                    ]);
                }
            }
            Msg::ToggleTheme => {
                self.dark = !self.dark;
                if let Some(p) = &mut self.preferences {
                    p.dark = Some(self.dark);
                    p.save();
                }
            }
            Msg::Pop if self.desktop.open && !self.chats.is_empty() => {
                self.active.service.check_live();
                if let Some((&id, _)) = self.windows.iter().find(|&(_, i)| *i == self.current) {
                    return window::gain_focus(id);
                }
                let (id, open) = branding::open(settings(false));
                self.windows.insert(id, self.current);
                let open =
                    open.then(move |id| window::scale_factor(id).map(move |s| Msg::Scale(id, s)));
                if self.chats[self.current].unread > 0 {
                    return Task::batch([
                        open,
                        self.desktop_action(Command::CatchUp(id, self.current)),
                    ]);
                }
                return open;
            }
            Msg::Draft(i, value) if self.active.caps.send => {
                self.draft_activity(i, &value);
                let c = &mut self.chats[i];
                c.edit(value);
                if c.query.is_some() {
                    return self.roster(i);
                }
            }
            Msg::Presence(epoch, i, a) => return self.presence_action(epoch, i, a),
            Msg::Expand(i, mid) => self.chats[i].toggle_events(&mid),
            Msg::Members(epoch, i, r) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.loading_members = false;
                match r {
                    Ok(mut m) => {
                        use chat_service::Role;
                        c.subtitle = format!("{} members", m.members.len());
                        if !m.name.is_empty() {
                            c.name = m.name.clone();
                            c.search_key = c.name.to_lowercase();
                            c.photo = m.photo.clone();
                            if c.photo.is_some() {
                                c.avatar = None;
                            }
                        }
                        c.members = Some(m.members.iter().map(|m| m.user.clone()).collect());
                        // Keep mention suggestions in service order. Sort the roster once
                        // per refresh so filtering the list never has to sort it again.
                        m.members.sort_by_cached_key(|member| {
                            let rank = match member.role {
                                Role::Owner => 0,
                                Role::Admin => 1,
                                Role::Member => 2,
                            };
                            (rank, member.user.name.to_lowercase())
                        });
                        // A live roster refresh can remove access while an admin tab is open.
                        if matches!(self.desktop.panel, Some((_, desktop::Panel::Members(j), _)) if i == j)
                            && self.desktop.manage.page.roster()
                            && !m.admin(&self.active.me.id)
                        {
                            self.desktop.manage.restrict_to_current();
                        }
                        c.details = Some(*m);
                        c.revision += 1;
                        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview") {
                            let page = std::env::args().find_map(|s| match s.as_str() {
                                "--invite" => Some(manage::Page::Invite),
                                "--admission"
                                    if self.desktop.manage.page != manage::Page::Admission =>
                                {
                                    Some(manage::Page::Admission)
                                }
                                "--requests"
                                    if self.desktop.manage.page != manage::Page::Requests =>
                                {
                                    Some(manage::Page::Requests)
                                }
                                "--former" => Some(manage::Page::Former),
                                "--banned" => Some(manage::Page::Banned),
                                _ => None,
                            });
                            if let Some(page) = page {
                                return self.manage(manage::Edit::Open(self.main, i, page));
                            }
                        }
                    }
                    Err(e) => {
                        c.query = None;
                        c.notice = e
                    }
                }
            }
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
                self.fx.menu = None;
                let window = self
                    .picker
                    .as_ref()
                    .map(|p| p.0)
                    .or_else(|| {
                        self.windows
                            .iter()
                            .find(|(w, j)| **j == i && !self.fx.unfocused.contains(w))
                            .map(|(w, _)| *w)
                    })
                    .unwrap_or(self.main);
                let c = &self.chats[i];
                if !c.writing
                    && !c.loading
                    && c.entries.iter().any(|m| {
                        m.id == message && !m.reactions.iter().any(|r| r.mine && r.icon == icon)
                    })
                {
                    self.fx.burst = Some((
                        window,
                        self.fx.point(window),
                        icon.clone(),
                        std::time::Instant::now(),
                    ));
                }
                self.fx.hover = None;
                self.picker = None;
                return self.write(i, Some((message, icon)));
            }
            Msg::Reacted(epoch, i, id, next, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.writing = false;
                match result {
                    Ok(()) => {
                        if let Some(m) = c.entries.iter_mut().find(|m| m.id == id) {
                            replace_reaction(&mut m.reactions, next, &self.active.me.id);
                            m.version += 1;
                            m.height.set([None, None]);
                            c.revision += 1;
                        }
                    }
                    Err(e) => c.notice = e,
                }
            }
            Msg::Written(epoch, i, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.writing = false;
                let sent = c.sending.take();
                let confirmed = c.pending.take().is_none();
                c.revision += 1;
                if confirmed {
                    return Task::none();
                }
                match result {
                    Ok(m) => {
                        for id in std::iter::once(self.main).chain(self.windows.keys().copied()) {
                            if self.showing(id, i) {
                                self.desktop.seeking.remove(&id);
                                self.fx.jump(id, None)
                            }
                        }
                        return self.arrival(i, *m);
                    }
                    Err(e) => {
                        if let Some(draft) = sent {
                            if c.reply.is_none() {
                                c.reply = draft.reply;
                            }
                            if c.draft.is_empty() {
                                c.draft = draft.body;
                            } else {
                                let prefix = draft.body.len() + 1;
                                for m in &mut c.mentions {
                                    m.range = m.range.start + prefix..m.range.end + prefix;
                                }
                                c.draft = format!("{} {}", draft.body, c.draft);
                            }
                            let mut restored = draft.mentions;
                            restored.append(&mut c.mentions);
                            c.mentions = restored;
                            c.caret.set(None);
                            c.query = None;
                            let mut merged = draft.images;
                            merged.append(&mut c.attachments);
                            debug_assert!(merged.len() <= MAX_IMAGES);
                            c.attachments = merged;
                        }
                        c.notice = e;
                    }
                }
            }
            Msg::Drop(id, path) if self.active.caps.images && self.showing(id, self.index(id)) => {
                let i = self.index(id);
                return self.update(Msg::Files(self.epoch, i, vec![path]));
            }
            #[cfg(windows)]
            Msg::Camera(id, i) if self.showing(id, i) && self.active.caps.images => {
                self.desktop.panel = None;
                let c = &mut self.chats[i];
                if c.slots() == 0 || c.preparing != 0 {
                    c.notice = "Finish preparing attachments or remove one first.".into();
                    return Task::none();
                }
                c.notice.clear();
                c.preparing += 1;
                let epoch = self.epoch;
                return crate::viewer::native_window(id).then(move |hwnd| {
                    Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || crate::camera::capture(hwnd))
                                .await
                                .unwrap_or_else(|_| Err("Camera unavailable".into()))
                        },
                        move |r| Msg::Prepared(epoch, i, r.transpose().into_iter().collect()),
                    )
                });
            }
            Msg::SaveFile(i, Media::File { name, source, .. }) => {
                let c = &mut self.chats[i];
                if c.gallery.save_error.take().as_ref() == Some(&c.notice) {
                    c.notice.clear();
                }
                let service = self.active.service.clone();
                let chat = self.chats[i].id.clone();
                let epoch = self.epoch;
                return Task::perform(
                    async move {
                        let suggested = suggested_document_name(name);
                        let Some(dest) = rfd::AsyncFileDialog::new()
                            .set_file_name(suggested)
                            .save_file()
                            .await
                        else {
                            return Ok(());
                        };
                        let bytes = match source {
                            chat_service::FileSource::Remote(id) => {
                                service.download_file(&chat, &id).await?
                            }
                            chat_service::FileSource::Local(data) => data,
                        };
                        dest.write(&bytes)
                            .await
                            .map_err(|_| String::from("Couldn’t save the file."))?;
                        crate::zone::mark_async(dest.path().to_owned()).await;
                        Ok(())
                    },
                    move |r| Msg::FileSaved(epoch, i, r),
                );
            }
            Msg::FileSaved(epoch, i, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.gallery.save_error = result.err();
                if let Some(error) = &c.gallery.save_error {
                    c.notice.clone_from(error);
                }
            }
            Msg::Documents(i) if self.active.caps.images => {
                self.desktop.panel = None;
                let epoch = self.epoch;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .pick_files()
                            .await
                            .unwrap_or_default()
                            .iter()
                            .map(|f| f.path().to_owned())
                            .collect()
                    },
                    move |paths| Msg::Files(epoch, i, paths),
                );
            }
            Msg::Browse(i) if self.active.caps.images => {
                self.desktop.panel = None;
                let epoch = self.epoch;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter(
                                "Photos and videos",
                                &["png", "jpg", "jpeg", "gif", "webp", "mp4"],
                            )
                            .pick_files()
                            .await
                            .unwrap_or_default()
                            .iter()
                            .map(|f| f.path().to_owned())
                            .collect()
                    },
                    move |paths| Msg::Files(epoch, i, paths),
                );
            }
            Msg::Files(epoch, i, mut paths) if epoch == self.epoch && !paths.is_empty() => {
                let c = &mut self.chats[i];
                c.notice.clear();
                let slots = c.slots();
                if paths.len() > slots {
                    c.notice = "Up to 10 attachments per message.".into();
                    paths.truncate(slots)
                }
                if !paths.is_empty() {
                    c.preparing += 1;
                    return prepare_files(epoch, i, paths);
                }
            }
            Msg::Paste(i) if self.active.caps.images => {
                let epoch = self.epoch;
                self.chats[i].preparing += 1;
                return Task::perform(
                    async {
                        tokio::task::spawn_blocking(compose::clipboard)
                            .await
                            .unwrap_or_else(|_| Err("Clipboard unavailable".into()))
                    },
                    move |data| Msg::Pasted(epoch, i, data),
                );
            }
            Msg::Pasted(epoch, i, result) if epoch == self.epoch => {
                let pop = self.current != i;
                let c = &mut self.chats[i];
                c.preparing = c.preparing.saturating_sub(1);
                match result {
                    Ok(compose::Paste::Image(img)) => {
                        c.notice.clear();
                        return self.queue_reviews(i, vec![Ok(img)]);
                    }
                    Ok(compose::Paste::Text(s)) if !s.is_empty() => {
                        let pos = c.insert(&s.replace("\r\n", "\n").replace('\r', "\n"));
                        return focus_at(i, pop, pos);
                    }
                    Ok(compose::Paste::Text(_)) => {}
                    Err(e) => c.notice = e,
                }
            }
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
                if let Some(connect) = self.connect {
                    self.status = "Finish sign-in in your browser.".into();
                    self.busy = true;
                    return Task::perform(
                        async move { Account::open(connect().await?).await },
                        Msg::Auth,
                    );
                }
            }
            Msg::Resumed(resume) => match resume {
                chat_service::Resume::Ready(service) => {
                    return Task::perform(Account::open(service), Msg::Auth);
                }
                chat_service::Resume::SignedOut => {
                    self.busy = false;
                    self.status.clear();
                }
                chat_service::Resume::Offline(_) => {
                    self.busy = false;
                    self.status =
                        "Couldn’t reach GroupMe. Your sign-in is saved. Check your connection, then choose Sign in to try again."
                            .into();
                }
            },
            Msg::Auth(result) => {
                self.busy = false;
                match result {
                    Ok(account) => {
                        self.pending = Some(account);
                        self.status.clear();
                        return self.update(Msg::LoadGroups);
                    }
                    Err(e) => self.status = e,
                }
            }
            Msg::LoadGroups if !self.busy => {
                if let Some(account) = self.pending.clone() {
                    self.busy = true;
                    self.status = "Loading conversations…".into();
                    return Task::perform(desktop::inbox(account.service), Msg::Groups);
                }
            }
            Msg::Groups(result) => {
                self.busy = false;
                match result {
                    Ok(inbox) => {
                        let groups = inbox.rows;
                        let Some(account) = self.pending.take() else {
                            return Task::none();
                        };
                        let chats = groups
                            .into_iter()
                            .map(|c| Chat::from_info(c, &account.me.id))
                            .collect();
                        self.welcome = false;
                        self.agreed = false;
                        self.previous = Some((
                            std::mem::replace(&mut self.active, account),
                            std::mem::replace(&mut self.chats, chats),
                        ));
                        self.epoch += 1;
                        self.desktop.reset();
                        self.fx = Default::default();
                        self.layers = Default::default();
                        self.pool = Pool::default();
                        self.picker = None;
                        self.pack = 0;
                        self.packs.clear();
                        self.catalog_pending = false;
                        self.current = 0;
                        self.search.clear();
                        self.organization.activate(&self.active.me.id, &self.chats);
                        self.status = inbox.warning;
                        return Task::batch([self.sidebar.jump(0.), self.close_popouts()]);
                    }

                    Err(e) => self.status = e,
                }
            }
            Msg::Refresh(i) => return self.refresh(i),
            Msg::Cached(epoch, i, rows) if epoch == self.epoch && !rows.is_empty() => {
                let c = &mut self.chats[i];
                if !c.loaded && c.loading && c.arrivals.is_empty() {
                    c.revision += 1;
                    c.loaded = true;
                    c.snapshot += 1;
                    c.inbox_head = InboxHead::Summary(c.entries.pop_back().map(Box::new));
                    c.entries = rows
                        .into_iter()
                        .map(|m| Entry::from_message(m, &self.active.me.id))
                        .collect();
                    c.regroup();
                }
            }
            Msg::History(epoch, i, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.loading = false;
                match result {
                    Ok(mut rows) => {
                        c.inbox_head = InboxHead::Timeline;
                        let tombstones = c
                            .entries
                            .iter()
                            .filter(|m| m.kind == chat_service::MessageKind::Deleted)
                            .cloned()
                            .collect::<Vec<_>>();
                        let old_head = c.entries.back().map(|e| e.id.clone());
                        let was_loaded = c.loaded;
                        let count = rows.len();
                        for m in c.arrivals.drain(..) {
                            if !rows.iter().any(|e| e.id == m.id) {
                                rows.push(m)
                            }
                        }
                        let overlap = rows
                            .first()
                            .and_then(|r| c.entries.iter().position(|e| e.id == r.id));
                        if !c.loaded || overlap.is_none() || count < PAGE {
                            c.more = count >= PAGE;
                            c.entries.clear();
                        } else {
                            c.entries.truncate(overlap.unwrap_or_default());
                        }
                        if c.updated.is_none() {
                            c.more = count >= PAGE;
                        }
                        c.page_error = false;
                        c.updated = Some(std::time::Instant::now());
                        c.snapshot += 1;
                        c.revision += 1;
                        c.loaded = true;
                        c.known = c.entries.iter().map(|m| m.id.clone()).collect();
                        for m in rows {
                            if c.known.insert(m.id.clone()) {
                                c.entries
                                    .push_back(Entry::from_message(m, &self.active.me.id));
                            }
                        }
                        for tombstone in tombstones {
                            if !c.known.contains(&tombstone.id)
                                && (!c.more
                                    || c.entries.front().is_some_and(|first| {
                                        first.timestamp <= tombstone.timestamp
                                    }))
                            {
                                let position = c.entries.partition_point(|entry| {
                                    entry.timestamp <= tombstone.timestamp
                                });
                                c.known.insert(tombstone.id.clone());
                                c.entries.insert(position, tombstone);
                            }
                        }
                        c.regroup();
                        self.organization
                            .layout_mut(&self.active.me.id)
                            .check(&c.id, c.latest());
                        if was_loaded && c.entries.back().map(|m| &m.id) != old_head.as_ref() {
                            c.tail += 1;
                        }
                        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview") {
                            if std::env::args().any(|s| s == "--trim-test") {
                                return self.update(Msg::Files(
                                    epoch,
                                    i,
                                    vec!["target/color-sample.mp4".into()],
                                ));
                            }
                            if std::env::args().any(|s| s == "--pending-test") {
                                c.draft = "Map and notes for tomorrow".into();
                                if let Some(art) = c.entries.iter().find_map(|e| e.media.clone()) {
                                    c.attachments.push(art);
                                }
                                c.attachments.push(Media::File {
                                    name: "Trail notes.txt".into(),
                                    size: 5,
                                    source: chat_service::FileSource::Local(Bytes::from_static(
                                        b"notes",
                                    )),
                                });
                                return self.update(Msg::Send(i));
                            }
                            if std::env::args().any(|s| s == "--video-test")
                                && let Ok(clip) =
                                    compose::attachment("target/color-sample.mp4".into())
                            {
                                return self.media_action(viewer::Action::Play(self.main, i, clip));
                            }
                            if std::env::args().any(|s| s == "--typing")
                                && std::env::args().any(|s| s == "--local")
                            {
                                if std::env::args().any(|s| s == "--receipt") {
                                    if i == 0 {
                                        self.chats[1].unread = 0;
                                        return self.update(Msg::Select(1));
                                    }
                                    c.presence.display = true;
                                    c.presence.seen = c
                                        .entries
                                        .iter()
                                        .rev()
                                        .find(|e| e.mine)
                                        .map(|e| e.id.clone());
                                    return self.update(Msg::Desk(Command::Info(self.main, i)));
                                }
                                if let Some(e) = c.entries.iter().rev().find(|e| !e.mine) {
                                    c.presence.typing.insert(
                                        e.author.clone(),
                                        std::time::Instant::now()
                                            + std::time::Duration::from_secs(5),
                                    );
                                }
                            }
                            if std::env::args().any(|s| s == "--attach") {
                                return self.desktop_action(Command::Add(self.main, i));
                            }
                            if std::env::args().any(|s| s == "--info") {
                                return self.desktop_action(Command::Info(self.main, i));
                            }
                            for (flag, section) in [
                                ("--calendar", chat_service::Section::Calendar),
                                ("--polls", chat_service::Section::Polls),
                            ] {
                                if std::env::args().any(|s| s == flag) {
                                    let page = if std::env::args().any(|s| s == "--create") {
                                        planning::Page::Form
                                    } else if std::env::args().any(|s| s == "--detail") {
                                        planning::Page::Detail(if flag == "--calendar" {
                                            "walk".into()
                                        } else {
                                            "food".into()
                                        })
                                    } else {
                                        planning::Page::List
                                    };
                                    return self
                                        .planning(planning::Op::Open(self.main, i, section, page));
                                }
                            }
                            if std::env::args().any(|s| s == "--settings") {
                                return self.manage(manage::Edit::Open(
                                    self.main,
                                    i,
                                    manage::Page::Settings,
                                ));
                            }
                            if std::env::args().any(|s| s == "--members") {
                                return self.desktop_action(Command::Members(self.main, i));
                            }
                            if let Some(e) = c.entries.back() {
                                if std::env::args().any(|s| s == "--profile") {
                                    let u = User {
                                        id: e.author.clone(),
                                        name: e.name.clone(),
                                        photo: e.photo.clone(),
                                    };
                                    return self.desktop_action(Command::Profile(self.main, u));
                                }
                                if std::env::args().any(|s| s == "--reply") {
                                    let mid = e.id.clone();
                                    c.entries.back_mut().unwrap().body =
                                        "Great :gm_0_0: view :gm_0_1:".into();
                                    return self.desktop_action(Command::Reply(self.main, i, mid));
                                }
                            }
                        }
                        if cfg!(debug_assertions)
                            && std::env::args().any(|s| s == "--preview")
                            && std::env::args().any(|s| s == "--viewer")
                            && let Some(e) = c.entries.iter().rev().find(|m| m.media.is_some())
                        {
                            let action = viewer::Action::Post(
                                self.main,
                                e.media.clone().unwrap(),
                                Box::new(e.clone()),
                            );
                            return self.media_action(action);
                        }
                        let n = c.entries.len();
                        return Task::batch([
                            self.read(i),
                            self.seek(i),
                            self.request_details(i, n.saturating_sub(count)..n),
                        ]);
                    }
                    Err(e) => {
                        c.arrivals.clear();
                        c.notice = e;
                        return self.seek(i);
                    }
                }
            }
            Msg::Older(epoch, i) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                if c.paging || c.loading || !c.more || c.entries.is_empty() {
                    return Task::none();
                }
                c.paging = true;
                c.page_error = false;
                let cursor = c.entries[0].id.clone();
                let key = cursor.clone();
                let id = c.id.clone();
                let svc = self.active.service.clone();
                return Task::perform(async move { svc.older(&id, &key).await }, move |r| {
                    Msg::Page(epoch, i, cursor.clone(), r)
                });
            }
            Msg::Page(epoch, i, cursor, r) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.paging = false;
                if c.entries.front().is_none_or(|e| e.id != cursor) {
                    return self.seek(i);
                }
                match r {
                    Ok(rows) => {
                        let count = rows.len();
                        let previous = c.entries.len();
                        for m in rows.into_iter().rev() {
                            if c.known.insert(m.id.clone()) {
                                c.entries
                                    .push_front(Entry::from_message(m, &self.active.me.id));
                            }
                        }
                        c.regroup();
                        c.more = count >= PAGE && c.entries.len() > previous;
                        c.revision += 1;
                        c.snapshot += 1;
                        return Task::batch([self.seek(i), self.request_details(i, 0..count)]);
                    }
                    Err(_) => {
                        c.page_error = true;
                        return self.seek(i);
                    }
                }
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
