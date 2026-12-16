#[cfg(test)]
mod tests;
use crate::media::{Frames, Pool};
use chat_service::{Bytes, Icon, PAGE, Pack, Reaction, replace_reaction};
use chat_service::{Capabilities, Conversation, Draft, Kind, Media, Message, Service, User};
use chrono::{DateTime, Local};
use iced::{
    Event, Subscription, Task,
    keyboard::{self, Key, key::Named},
    widget::{operation, scrollable::AbsoluteOffset},
    window::{self, Id},
};
use std::sync::Arc;
use std::{collections::HashMap, path::PathBuf, pin::Pin};

pub type Connect = fn() -> Pin<Box<dyn Future<Output = Result<Service, String>> + Send>>;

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

pub struct Entry {
    pub id: String,
    pub mine: bool,
    pub name: String,
    pub time: String,
    pub day: String,
    pub body: String,
    pub media: Option<Media>,
    pub photo: Option<String>,
    pub extra_images: Vec<Media>,
    pub reactions: Vec<Reaction>,
    pub height: crate::virtual_list::Measure,
    pub version: u64,
}
impl Entry {
    fn from_message(m: Message, me: &str) -> Self {
        let mine = m.author.id == me;
        let (time, day) = DateTime::from_timestamp(m.timestamp, 0)
            .map(|t| {
                let t = t.with_timezone(&Local);
                let day = match (Local::now().date_naive() - t.date_naive()).num_days() {
                    0 => "Today".into(),
                    1 => "Yesterday".into(),
                    _ => t.format("%b %-d").to_string(),
                };
                (t.format("%-I:%M %p").to_string(), day)
            })
            .unwrap_or_default();
        Self {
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
            height: Default::default(),
            version: 0,
        }
    }
}

#[derive(Default)]
pub struct Chat {
    pub id: String,
    pub name: String,
    search_key: String,
    pub revision: u64,
    pub subtitle: String,
    pub group: bool,
    pub avatar: Option<&'static [u8]>,
    pub photo: Option<String>,
    pub default_reaction: Icon,
    pub paging: bool,
    pub more: bool,
    pub page_error: bool,
    pub entries: std::collections::VecDeque<Entry>,
    known: std::collections::HashSet<String>,
    pub unread: u32,
    pub draft: String,
    pub attachment: Option<Media>,
    pub loading: bool,
    pub notice: String,
    pub writing: bool,
    sending: Option<Draft>,
    pub loaded: bool,
    updated: Option<std::time::Instant>,
}
impl Chat {
    fn from_info(c: Conversation, me: &str) -> Self {
        let subtitle = match c.kind {
            Kind::Direct => "Direct message".into(),
            Kind::Group { members: Some(n) } => format!("{n} members"),
            Kind::Group { members: None } => "Group".into(),
        };
        Self {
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
    SidebarScrolled(f32, f32),
    BenchmarkFrame,
    BenchScroll(&'static str, f32),
    FocusComposer,
    Closed(Id),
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
    Drop(Id, PathBuf),
    Attach(u64, usize, Result<Option<Media>, String>),
    Login,
    Auth(Result<Account, String>),
    LoadGroups,
    Groups(Result<Vec<Conversation>, String>),
    Refresh(usize),
    History(u64, usize, Result<Vec<Message>, String>),
    Written(u64, usize, Result<Message, String>),
    Logout,
    Capture,
    Saved,
}

pub struct App {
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
    offset: f32,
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
        size: if main {
            (1080., 760.).into()
        } else {
            (640., 720.).into()
        },
        min_size: Some(if main {
            (780., 490.).into()
        } else {
            (430., 420.).into()
        }),
        position: window::Position::Centered,
        ..Default::default()
    }
}

fn prepare_image(path: PathBuf) -> Result<Option<Media>, String> {
    let file = std::fs::File::open(&path).map_err(|_| "Cannot open that file")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 20 * 1024 * 1024)
    {
        return Err("Choose an image under 20 MB".into());
    }
    let mut reader = ::image::ImageReader::new(std::io::BufReader::new(file))
        .with_guessed_format()
        .map_err(|_| "Cannot read this file")?;
    if reader.format() == Some(::image::ImageFormat::Gif) {
        use std::{
            hash::{Hash, Hasher},
            io::Read,
        };
        let mut data = Vec::new();
        reader
            .into_inner()
            .take(20 * 1024 * 1024)
            .read_to_end(&mut data)
            .map_err(|_| "Cannot read GIF")?;
        let mut hash = std::hash::DefaultHasher::new();
        data.hash(&mut hash);
        return Ok(Some(Media::Encoded(
            format!("local:{}", hash.finish()),
            data.into(),
        )));
    }
    let mut limits = ::image::Limits::default();
    limits.max_alloc = Some(128 * 1024 * 1024);
    limits.max_image_width = Some(10000);
    limits.max_image_height = Some(10000);
    reader.limits(limits);
    let input = reader
        .decode()
        .map_err(|_| "Choose a valid JPEG, PNG, WebP or GIF")?;
    let img = input.thumbnail(1200, 900).to_rgba8();
    Ok(Some(Media::Rgba {
        width: img.width(),
        height: img.height(),
        pixels: img.into_raw().into(),
    }))
}

fn attach(epoch: u64, i: usize, path: PathBuf) -> Task<Msg> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || prepare_image(path))
                .await
                .unwrap_or_else(|_| Err("Cannot load image".into()))
        },
        move |result| Msg::Attach(epoch, i, result),
    )
}

impl App {
    pub fn boot(
        active: Account,
        mut list: Vec<Conversation>,
        connect: Option<Connect>,
    ) -> (Self, Task<Msg>) {
        let mut initial = settings(true);
        if cfg!(debug_assertions) && std::env::args().any(|s| s == "--narrow") {
            initial.size = initial.min_size.unwrap();
        }
        let (main, open) = window::open(initial);
        let capture = cfg!(debug_assertions) && std::env::args().any(|s| s == "--preview");
        let mut app = Self {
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
            dark: !std::env::args().any(|s| s == "--light"),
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
        let task = open.then(move |id| {
            if capture {
                Task::perform(
                    tokio::time::sleep(std::time::Duration::from_millis(600)),
                    |_| Msg::Capture,
                )
            } else {
                window::scale_factor(id).map(move |s| Msg::Scale(id, s))
            }
        });
        let load = if app.chats.is_empty() {
            Task::none()
        } else {
            app.refresh(0)
        };
        let preview = if capture && std::env::args().any(|s| s == "--picker") {
            app.update(Msg::Picker(main, None))
        } else {
            Task::none()
        };
        (app, Task::batch([task, load, preview]))
    }

    pub fn index(&self, id: Id) -> usize {
        self.windows.get(&id).copied().unwrap_or(self.current)
    }
    pub fn title(&self, id: Id) -> String {
        if id == self.main {
            "gm-rust".into()
        } else {
            format!("{}  ·  gm-rust", self.chats[self.index(id)].name)
        }
    }

    pub fn filtered(&self) -> Vec<usize> {
        let term = self.search.trim().to_lowercase();
        self.chats
            .iter()
            .enumerate()
            .filter_map(|(i, c)| (term.is_empty() || c.search_key.contains(&term)).then_some(i))
            .collect()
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
            iced::event::listen_with(|event, _, id| match event {
                Event::Window(window::Event::Rescaled(s)) => Some(Msg::Scale(id, s)),
                Event::Window(window::Event::FileDropped(path)) => Some(Msg::Drop(id, path)),
                Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    match key.as_ref() {
                        Key::Character("k") if modifiers.command() => Some(Msg::Find(id)),
                        Key::Character("o") if modifiers.command() => Some(Msg::Pop),
                        Key::Named(Named::Tab) if modifiers.command() => {
                            Some(Msg::Next(modifiers.shift()))
                        }
                        Key::Named(Named::Escape) => Some(Msg::Escape(id)),
                        _ => None,
                    }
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
        if c.loading || c.writing {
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
            body: c.draft.clone(),
            media: c.attachment.clone(),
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
        if draft.body.trim().is_empty() && draft.media.is_none() {
            return Task::none();
        }
        c.writing = true;
        c.sending = Some(draft.clone());
        c.draft.clear();
        c.attachment = None;
        Task::perform(async move { service.send(&id, draft).await }, move |r| {
            Msg::Written(epoch, i, r)
        })
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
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
            Msg::Dismiss => self.picker = None,
            Msg::Pack(n) => self.pack = n,
            Msg::Escape(_) if self.picker.is_some() => self.picker = None,
            Msg::Picker(id, target) => {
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
                let pop = self.picker.take().is_some_and(|(w, _)| w != self.main);
                let field = if pop {
                    format!("compose-{i}")
                } else {
                    "compose".into()
                };
                self.chats[i].draft.push_str(&icon.token());
                return Task::batch([
                    operation::focus(field.clone()),
                    operation::move_cursor_to_end(field),
                ]);
            }
            Msg::Closed(id) => {
                if id == self.main {
                    return iced::exit();
                }
                self.scales.remove(&id);
                self.picker = None;
                self.windows.remove(&id);
            }
            Msg::Escape(id) if id != self.main => return window::close(id),
            Msg::Escape(_) => {
                self.search.clear();
                return Task::batch([
                    self.sidebar.reveal(self.current),
                    operation::focus("compose"),
                ]);
            }
            Msg::Select(i) => {
                self.picker = None;
                self.current = i;
                self.chats[i].unread = 0;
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
                    operation::focus("compose"),
                    operation::scroll_to("thread", AbsoluteOffset { x: 0., y: 0. }),
                ]);
            }
            Msg::Search(s) => {
                self.search = s;
                return self.sidebar.jump(0.);
            }
            Msg::Find(source) => {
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
                    return Task::batch([self.sidebar.reveal(i), self.update(Msg::Select(i))]);
                }
            }
            Msg::Next(backward) => {
                let list = self.filtered();
                if !list.is_empty() {
                    let index = list
                        .iter()
                        .position(|i| *i == self.current)
                        .map(|p| {
                            if backward {
                                (p + list.len() - 1) % list.len()
                            } else {
                                (p + 1) % list.len()
                            }
                        })
                        .unwrap_or(0);
                    return Task::batch([
                        self.sidebar.reveal(index),
                        self.update(Msg::Select(list[index])),
                    ]);
                }
            }
            Msg::ToggleTheme => self.dark = !self.dark,
            Msg::Pop if !self.chats.is_empty() => {
                if let Some((&id, _)) = self.windows.iter().find(|&(_, i)| *i == self.current) {
                    return window::gain_focus(id);
                }
                let (id, open) = window::open(settings(false));
                self.windows.insert(id, self.current);
                return open
                    .then(move |id| window::scale_factor(id).map(move |s| Msg::Scale(id, s)));
            }
            Msg::Draft(i, value) if self.active.caps.send => self.chats[i].draft = value,
            Msg::Send(i) if self.active.caps.send && self.picker.is_none() => {
                return self.write(i, None);
            }
            Msg::React(i, message, icon) if self.active.caps.like => {
                self.picker = None;
                return self.write(i, Some((message, icon)));
            }
            Msg::Reacted(epoch, i, id, next, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.writing = false;
                match result {
                    Ok(()) => {
                        if let Some(m) = c.entries.iter_mut().find(|m| m.id == id) {
                            replace_reaction(&mut m.reactions, next);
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
                match result {
                    Ok(m) => {
                        c.revision += 1;
                        if c.known.insert(m.id.clone()) {
                            c.entries
                                .push_back(Entry::from_message(m, &self.active.me.id));
                        }
                        let pop = operation::scroll_to(
                            format!("thread-{i}"),
                            AbsoluteOffset { x: 0., y: 0. },
                        );
                        return if self.current == i {
                            Task::batch([
                                pop,
                                operation::scroll_to("thread", AbsoluteOffset { x: 0., y: 0. }),
                            ])
                        } else {
                            pop
                        };
                    }
                    Err(e) => {
                        if let Some(draft) = sent {
                            if c.draft.is_empty() {
                                c.draft = draft.body;
                            } else {
                                c.draft = format!("{} {}", draft.body, c.draft);
                            }
                            c.attachment = draft.media;
                        }
                        c.notice = e;
                    }
                }
            }
            Msg::Drop(id, path) if self.active.caps.images => {
                return attach(self.epoch, self.index(id), path);
            }
            Msg::Browse(i) if self.active.caps.images => {
                let epoch = self.epoch;
                return Task::perform(
                    async {
                        rfd::AsyncFileDialog::new()
                            .add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp"])
                            .pick_file()
                            .await
                    },
                    |f| f,
                )
                .then(move |file| match file {
                    Some(f) => attach(epoch, i, f.path().to_owned()),
                    None => Task::none(),
                });
            }
            Msg::Attach(epoch, i, result)
                if epoch == self.epoch && self.active.caps.images && !self.chats[i].writing =>
            {
                let c = &mut self.chats[i];
                match result {
                    Ok(media) => {
                        c.attachment = media;
                        c.notice.clear();
                    }
                    Err(error) => c.notice = error,
                }
            }
            Msg::Login if !self.busy && self.previous.is_none() => {
                if let Some(connect) = self.connect {
                    self.status = "Finish sign-in in your browser.".into();
                    self.busy = true;
                    return Task::perform(
                        async move { Account::open(connect().await?).await },
                        Msg::Auth,
                    );
                }
            }
            Msg::Auth(result) => {
                self.busy = false;
                match result {
                    Ok(account) => {
                        self.pending = Some(account);
                        self.status.clear();
                    }
                    Err(e) => self.status = e,
                }
            }
            Msg::LoadGroups if !self.busy => {
                if let Some(account) = self.pending.clone() {
                    self.busy = true;
                    self.status = "Loading conversations…".into();
                    return Task::perform(
                        async move { account.service.conversations().await },
                        Msg::Groups,
                    );
                }
            }
            Msg::Groups(result) => {
                self.busy = false;
                match result {
                    Ok(groups) if !groups.is_empty() => {
                        let Some(account) = self.pending.take() else {
                            return Task::none();
                        };
                        let chats = groups
                            .into_iter()
                            .map(|c| Chat::from_info(c, &account.me.id))
                            .collect();
                        self.previous = Some((
                            std::mem::replace(&mut self.active, account),
                            std::mem::replace(&mut self.chats, chats),
                        ));
                        self.epoch += 1;
                        self.pool = Pool::default();
                        self.picker = None;
                        self.pack = 0;
                        self.packs.clear();
                        self.catalog_pending = false;
                        self.current = 0;
                        self.search.clear();
                        self.status.clear();
                        return Task::batch([
                            self.sidebar.jump(0.),
                            self.close_popouts(),
                            self.refresh(0),
                        ]);
                    }
                    Ok(_) => self.status = "No active conversations found.".into(),
                    Err(e) => self.status = e,
                }
            }
            Msg::Refresh(i) => return self.refresh(i),
            Msg::Cached(epoch, i, rows) if epoch == self.epoch && !rows.is_empty() => {
                let c = &mut self.chats[i];
                if !c.loaded && c.loading {
                    c.revision += 1;
                    c.loaded = true;
                    c.entries = rows
                        .into_iter()
                        .map(|m| Entry::from_message(m, &self.active.me.id))
                        .collect();
                }
            }
            Msg::History(epoch, i, result) if epoch == self.epoch => {
                let c = &mut self.chats[i];
                c.loading = false;
                match result {
                    Ok(rows) => {
                        let overlap = rows
                            .first()
                            .and_then(|r| c.entries.iter().position(|e| e.id == r.id));
                        if !c.loaded || overlap.is_none() || rows.len() < PAGE {
                            c.more = rows.len() >= PAGE;
                            c.entries.clear();
                        } else {
                            c.entries.truncate(overlap.unwrap_or_default());
                        }
                        if c.updated.is_none() {
                            c.more = rows.len() >= PAGE;
                        }
                        c.page_error = false;
                        c.updated = Some(std::time::Instant::now());
                        c.revision += 1;
                        c.loaded = true;
                        c.known = c.entries.iter().map(|m| m.id.clone()).collect();
                        for m in rows {
                            if c.known.insert(m.id.clone()) {
                                c.entries
                                    .push_back(Entry::from_message(m, &self.active.me.id));
                            }
                        }
                    }
                    Err(e) => c.notice = e,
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
                    return Task::none();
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
                        c.more = count >= PAGE && c.entries.len() > previous;
                        c.revision += 1;
                    }
                    Err(_) => c.page_error = true,
                }
            }
            Msg::Logout if !self.busy => {
                self.pending = None;
                self.status.clear();
                if let Some((account, chats)) = self.previous.take() {
                    self.epoch += 1;
                    self.pool = Pool::default();
                    self.picker = None;
                    self.pack = 0;
                    self.packs.clear();
                    self.catalog_pending = false;
                    self.active = account;
                    self.chats = chats;
                    self.current = 0;
                    self.search.clear();
                    for c in &mut self.chats {
                        c.loading = false;
                        c.writing = false;
                        c.sending = None;
                        c.paging = false;
                        c.loaded = false;
                    }
                    return Task::batch([
                        self.sidebar.jump(0.),
                        self.close_popouts(),
                        self.refresh(0),
                    ]);
                }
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
