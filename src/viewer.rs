//! Shared lightbox, gallery and native media handoff. All I/O stays off the UI thread.
mod copy;
pub use copy::Source;
mod voice;
use crate::app::{App, Msg};
use chat_service::{Bytes, GalleryItem, GalleryPage, Media, Service};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Task, Theme, Vector,
    advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, renderer, widget::Tree},
    window::Id,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default)]
pub struct Gallery {
    pub items: Vec<GalleryItem>,
    pub files: Vec<GalleryItem>,
    pub save_error: Option<String>,
    pub loading: bool,
    pub error: Option<String>,
    pub done: bool,
    before: Option<String>,
    seen: HashSet<String>,
    cursors: HashSet<String>,
    generation: u64,
}
impl Gallery {
    pub fn matching_files(&self, query: &str) -> Vec<&GalleryItem> {
        let needle = query.trim().to_lowercase();
        self.files.iter().filter(|item| matches!(&item.image, Media::File{name,..} if needle.is_empty() || name.to_lowercase().contains(&needle))).collect()
    }
    pub fn refresh(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
    pub fn incoming(&mut self, message: &chat_service::Message) {
        if self.items.is_empty() && self.files.is_empty() && !self.loading && !self.done {
            return;
        }
        let message = Arc::new(message.clone());
        let mut items = Vec::new();
        for (j, image) in message
            .media
            .iter()
            .chain(&message.extra_images)
            .enumerate()
        {
            let id = format!("{}/{j}", message.id);
            if self.seen.insert(id.clone()) {
                items.push(GalleryItem {
                    id,
                    image: image.clone(),
                    message: Some(message.clone()),
                });
            }
        }
        let (files, media): (Vec<_>, Vec<_>) = items
            .into_iter()
            .partition(|item| matches!(item.image, Media::File { .. }));
        self.files.splice(..0, files);
        self.items.splice(..0, media);
    }
    fn accept(&mut self, page: GalleryPage) {
        for item in page.items {
            if self.seen.insert(item.id.clone()) {
                if matches!(item.image, Media::File { .. }) {
                    self.files.push(item)
                } else {
                    self.items.push(item)
                }
            }
        }
        self.done = page
            .before
            .as_ref()
            .is_none_or(|ts| !self.cursors.insert(ts.clone()));
        self.before = page.before;
    }
}
pub(crate) fn hydrate_files(items: &mut [GalleryItem], details: &[(String, String, u64)]) {
    for item in items {
        if let Media::File {
            source: chat_service::FileSource::Remote(id),
            name,
            size,
        } = &mut item.image
            && let Some((_, title, bytes)) = details.iter().find(|(key, _, _)| key == id)
        {
            if !title.is_empty() {
                name.clone_from(title);
            }
            if *bytes > 0 {
                *size = *bytes;
            }
        }
    }
}

#[derive(Default)]
pub struct Layers {
    pub copy: copy::State,
    pub editing: Option<(Id, usize)>,
    pub galleries: HashSet<Id>,
    pub file_filters: HashMap<Id, String>,
    pub images: HashMap<Id, Viewer>,
    #[cfg(not(windows))]
    last_voice: Option<Arc<tempfile::TempPath>>,
    #[cfg(not(windows))]
    pending_voice: HashMap<usize, u64>,
    videos: HashMap<String, Arc<tempfile::TempPath>>,
    #[cfg(windows)]
    pub player: Option<crate::player::Player>,
    pub(crate) serial: u64,
}
impl Layers {
    pub fn playing(&self, id: Id) -> bool {
        #[cfg(windows)]
        {
            self.player.as_ref().is_some_and(|p| p.window == id)
        }
        #[cfg(not(windows))]
        {
            let _ = id;
            false
        }
    }
    pub fn open(&self, id: Id) -> bool {
        if self.editing.is_some_and(|(w, _)| w == id) {
            return true;
        }
        #[cfg(windows)]
        if self.player.as_ref().is_some_and(|v| v.window == id) {
            return true;
        }
        self.galleries.contains(&id) || self.images.contains_key(&id)
    }
    pub fn remove(&mut self, id: Id) {
        if self.editing.is_some_and(|(w, _)| w == id) {
            self.editing = None;
        }
        #[cfg(windows)]
        if self.player.as_ref().is_some_and(|v| v.window == id) {
            self.player = None;
        }
        self.file_filters.remove(&id);
        self.galleries.remove(&id);
        self.images.remove(&id);
    }
}
pub struct Viewer {
    pub message: Option<Box<crate::app::Entry>>,
    pub caption: bool,
    pub image: Media,
    pub scale: f32,
    pub status: String,
    pub busy: bool,
    pub serial: u64,
}
#[derive(Clone)]
pub enum Action {
    Menu(Id, Point),
    Copy(Id, Source),
    Copied(u64, u64, Result<(), String>),
    ClearCopy(u64, u64),
    Paste(Id),
    Gallery(Id),
    Files(Id, Option<String>),
    More(u64, usize),
    Page(u64, usize, u64, Result<GalleryPage, String>),
    Show(Id, Media),
    Post(Id, Media, Box<crate::app::Entry>),
    Toggle(Id),
    Jump(Id, String),
    Close(Id),
    Zoom(Id, f32),
    Save(Id),
    Saved(Id, u64, u64, Result<bool, String>),
    Play(Id, usize, Media),
    Listen(Id, usize, String, usize),
    VoiceReady(
        u64,
        Id,
        usize,
        u64,
        String,
        usize,
        Result<Arc<tempfile::TempPath>, String>,
    ),
    #[cfg(windows)]
    VoiceSpeed(Option<u16>),
    Ready(
        u64,
        Id,
        usize,
        u64,
        Option<String>,
        Result<Arc<tempfile::TempPath>, String>,
    ),
    #[cfg(windows)]
    Control(crate::player::Control),
    #[cfg(windows)]
    Drag(u64),
    #[cfg(windows)]
    Release,
    #[cfg(windows)]
    External,
    Played(u64, usize, Result<(), String>),
}
impl App {
    pub fn media_action(&mut self, action: Action) -> Task<Msg> {
        let epoch = self.epoch;
        match action {
            Action::Menu(..) | Action::Copy(..) | Action::Copied(..) | Action::ClearCopy(..) => {
                return self.copy_action(action);
            }
            Action::Paste(id)
                if self.desktop.panel.is_none()
                    && !self.layers.open(id)
                    && self.picker.is_none()
                    && !self.chats.is_empty()
                    && self.showing(id, self.index(id)) =>
            {
                return self.update(Msg::Paste(self.index(id)));
            }
            Action::Files(id, query) if self.layers.galleries.contains(&id) => {
                if let Some(q) = query {
                    self.layers.file_filters.insert(id, q);
                } else {
                    self.layers.file_filters.remove(&id);
                    let i = self.index(id);
                    if self.chats[i].gallery.items.is_empty() {
                        return self.media_action(Action::More(epoch, i));
                    }
                }
            }
            Action::Gallery(id) => {
                if matches!(self.desktop.panel,Some((w,crate::app::desktop::Panel::Info(_),_)) if w==id)
                {
                    self.desktop.panel = None;
                }
                let i = self.index(id);
                self.layers.galleries.insert(id);
                if self.chats[i].gallery.items.is_empty() {
                    return self.media_action(Action::More(epoch, i));
                }
            }
            Action::More(e, i) if epoch == e => {
                let chat = &mut self.chats[i];
                let gallery = &mut chat.gallery;
                if gallery.loading || gallery.done {
                    return Task::none();
                }
                gallery.loading = true;
                gallery.error = None;
                let generation = gallery.generation;
                let before = gallery.before.clone();
                let key = chat.id.clone();
                let service = self.active.service.clone();
                return Task::perform(
                    async move {
                        let mut page = service.gallery(&key, before.as_deref()).await?;
                        let ids: Vec<_> = page
                            .items
                            .iter()
                            .filter_map(|item| match &item.image {
                                Media::File {
                                    source: chat_service::FileSource::Remote(id),
                                    name,
                                    size,
                                } if *size == 0 || name == "Attachment" => Some(id.clone()),
                                _ => None,
                            })
                            .collect();
                        if !ids.is_empty() {
                            let details = service.file_details(&key, &ids).await;
                            hydrate_files(&mut page.items, &details);
                        }
                        Ok(page)
                    },
                    move |r| Msg::View(Action::Page(epoch, i, generation, r)),
                );
            }
            Action::Page(e, i, generation, result) if e == epoch => {
                let visible =
                    self.layers.galleries.iter().any(|id| {
                        self.index(*id) == i && !self.layers.file_filters.contains_key(id)
                    });
                let gallery = &mut self.chats[i].gallery;
                if gallery.generation != generation {
                    return Task::none();
                }
                gallery.loading = false;
                match result {
                    Ok(page) => {
                        gallery.accept(page);
                        if visible && gallery.items.is_empty() && !gallery.done {
                            return self.media_action(Action::More(epoch, i));
                        }
                    }
                    Err(err) => gallery.error = Some(err),
                }
            }
            Action::Post(id, image, message) => {
                let task = self.media_action(Action::Show(id, image));
                self.layers.images.get_mut(&id).unwrap().message = Some(message);
                return task;
            }
            Action::Toggle(id) => {
                if let Some(v) = self.layers.images.get_mut(&id) {
                    v.caption = !v.caption;
                }
            }
            Action::Jump(id, mid) => {
                let i = self.index(id);
                if self.showing(id, i) {
                    self.layers.remove(id);
                    return self.update(Msg::Desk(crate::app::desktop::Command::Jump(id, i, mid)));
                }
            }
            Action::Show(id, image) => {
                self.layers.serial += 1;
                self.layers.images.insert(
                    id,
                    Viewer {
                        message: None,
                        caption: true,
                        image,
                        scale: 1.,
                        status: String::new(),
                        busy: false,
                        serial: self.layers.serial,
                    },
                );
            }
            Action::Close(id) if self.layers.editing.is_some_and(|(w, _)| w == id) => {
                return self.update(Msg::Review(crate::app::uploads::Op::Cancel));
            }
            Action::Close(id) => {
                #[cfg(windows)]
                if self.layers.player.as_ref().is_some_and(|p| p.window == id) {
                    self.layers.player = None;
                    return Task::none();
                }
                if self.layers.images.remove(&id).is_none() {
                    self.layers.file_filters.remove(&id);
                    self.layers.galleries.remove(&id);
                }
                return self.read(self.index(id));
            }
            Action::Zoom(id, factor) => {
                if let Some(view) = self.layers.images.get_mut(&id) {
                    view.scale = if factor == 0. {
                        1.
                    } else {
                        (view.scale * factor).clamp(1., 12.)
                    };
                }
            }
            Action::Save(id) => {
                if let Some(v) = self.layers.images.get_mut(&id)
                    && !v.busy
                {
                    v.busy = true;
                    v.status = "Preparing original…".into();
                    let serial = v.serial;
                    let media = v.image.clone();
                    let service = self.active.service.clone();
                    return Task::perform(save(service, media), move |r| {
                        Msg::View(Action::Saved(id, epoch, serial, r))
                    });
                }
            }
            Action::Saved(id, e, serial, result) if e == epoch => {
                if let Some(v) = self.layers.images.get_mut(&id)
                    && v.serial == serial
                {
                    v.busy = false;
                    v.status = match result {
                        Ok(true) => "Image saved".into(),
                        Ok(false) => String::new(),
                        Err(e) => e,
                    }
                }
            }
            Action::Listen(..) | Action::VoiceReady(..) => return self.voice_action(action),
            #[cfg(windows)]
            Action::VoiceSpeed(rate) => {
                if let Some(player) = &mut self.layers.player
                    && let Some(voice) = &mut player.voice
                {
                    if let Some(rate) = rate {
                        voice.speed = rate;
                        voice.menu = false;
                        player.send(crate::player::Control::Speed(rate));
                    } else {
                        voice.menu = !voice.menu;
                    }
                }
            }
            Action::Play(id, i, media) if self.showing(id, i) && self.layers.editing.is_none() => {
                self.layers.serial += 1;
                let serial = self.layers.serial;
                #[cfg(windows)]
                {
                    self.layers.player = Some(crate::player::Player::new(id, serial));
                }
                #[cfg(not(windows))]
                {
                    self.chats[i].notice = "Loading video…".into();
                }
                let key = match &media {
                    Media::Video { url, .. } => Some(url.clone()),
                    _ => None,
                };
                let cached = key
                    .as_ref()
                    .and_then(|u| self.layers.videos.get(u))
                    .cloned();
                let service = self.active.service.clone();
                return Task::perform(
                    async move {
                        if let Some(f) = cached {
                            return Ok(f);
                        }
                        prepare_video(service, media).await
                    },
                    move |r| Msg::View(Action::Ready(epoch, id, i, serial, key.clone(), r)),
                );
            }
            Action::Ready(e, id, i, serial, key, r) if e == epoch && self.showing(id, i) => {
                #[cfg(windows)]
                if self
                    .layers
                    .player
                    .as_ref()
                    .is_none_or(|p| p.serial != serial)
                {
                    return Task::none();
                }
                match r {
                    Ok(file) => {
                        if let Some(key) = key {
                            if self.layers.videos.len() >= 4 {
                                self.layers.videos.clear();
                            }
                            self.layers.videos.insert(key, file.clone());
                        }
                        #[cfg(windows)]
                        {
                            if let Some(p) = &mut self.layers.player {
                                p.start(file);
                            }
                        }
                        #[cfg(not(windows))]
                        {
                            let _ = serial;
                            self.chats[i].notice.clear();
                            return play(epoch, i, file);
                        }
                    }
                    Err(error) => {
                        #[cfg(windows)]
                        if let Some(p) = &self.layers.player {
                            p.state.lock().unwrap().error = Some(error);
                        }
                        #[cfg(not(windows))]
                        {
                            self.chats[i].notice = error;
                        }
                    }
                }
            }
            #[cfg(windows)]
            Action::Control(control) => {
                if let Some(p) = &self.layers.player {
                    p.send(control)
                }
            }
            #[cfg(windows)]
            Action::Drag(ms) => {
                if let Some(p) = &mut self.layers.player {
                    p.dragging = Some(ms);
                }
            }
            #[cfg(windows)]
            Action::Release => {
                if let Some(p) = &mut self.layers.player
                    && let Some(ms) = p.dragging.take()
                {
                    p.send(crate::player::Control::Seek(ms));
                }
            }
            #[cfg(windows)]
            Action::External => {
                if let Some(p) = &self.layers.player
                    && let Some(file) = &p.file
                {
                    return play(epoch, self.index(p.window), file.clone());
                }
            }
            Action::Played(e, i, Err(err)) if e == epoch => self.chats[i].notice = err,
            _ => {}
        }
        Task::none()
    }
}
async fn prepare_video(service: Service, media: Media) -> Result<Arc<tempfile::TempPath>, String> {
    let data = match media {
        Media::Clip(bytes, _) => bytes,
        Media::Video { url, .. } => service.video(&url).await?,
        _ => return Err("Video unavailable".into()),
    };
    tokio::task::spawn_blocking(move || video_file(data))
        .await
        .map_err(|_| "Video unavailable")?
}
fn video_file(data: Bytes) -> Result<Arc<tempfile::TempPath>, String> {
    if data.len() > chat_service::MAX_VIDEO_BYTES || data.get(4..8) != Some(b"ftyp") {
        return Err("This video format is unsupported.".into());
    }
    media_file(&data, ".mp4")
}
fn media_file(data: &[u8], suffix: &str) -> Result<Arc<tempfile::TempPath>, String> {
    use std::io::Write;
    let mut f = tempfile::Builder::new()
        .prefix("CrabMe-")
        .suffix(suffix)
        .tempfile()
        .map_err(|_| "Cannot prepare media file.")?;
    f.write_all(data).map_err(|_| "Cannot write media file.")?;
    let path = f.into_temp_path();
    // Other apps may open the file, so tag it like a download.
    crate::zone::mark(&path);
    Ok(Arc::new(path))
}
fn play(epoch: u64, i: usize, path: Arc<tempfile::TempPath>) -> Task<Msg> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                open::that(&**path).map_err(|_| String::from("No default media player available."))
            })
            .await
            .unwrap_or_else(|_| Err("Cannot start media player.".into()))
        },
        move |r| Msg::View(Action::Played(epoch, i, r)),
    )
}
async fn original(service: Service, image: Media) -> Result<(Bytes, &'static str), String> {
    Ok(match image {
        Media::Illustration(svg) => (Bytes::from_static(svg), "svg"),
        Media::Video { .. } | Media::File { .. } | Media::Clip(..) => {
            return Err("Use the video player to save this clip".into());
        }
        other => {
            let b = match other {
                Media::Remote(url) => service.image(&url).await?,
                Media::Encoded(_, bytes) => bytes,
                _ => unreachable!(),
            };
            let format = image::guess_format(&b).map_err(|_| "Unknown image type")?;
            let ext = match format {
                image::ImageFormat::Png => "png",
                image::ImageFormat::Jpeg => "jpg",
                image::ImageFormat::Gif => "gif",
                image::ImageFormat::WebP => "webp",
                _ => return Err("Unsupported image".into()),
            };
            (b, ext)
        }
    })
}
async fn save(service: Service, image: Media) -> Result<bool, String> {
    let (data, ext) = original(service, image).await?;
    let Some(dest) = rfd::AsyncFileDialog::new()
        .set_file_name(format!("{}.{ext}", crate::branding::NAME))
        .add_filter("Image", &[ext])
        .save_file()
        .await
    else {
        return Ok(false);
    };
    dest.write(&data)
        .await
        .map_err(|_| "Unable to save image.")?;
    crate::zone::mark_async(dest.path().to_owned()).await;
    Ok(true)
}

pub struct Canvas {
    pub id: Id,
    pub serial: u64,
    pub scale: f32,
    pub content: Element<'static, Msg>,
}
#[derive(Default)]
struct Gesture {
    serial: u64,
    offset: Vector,
    tap: Option<Point>,
    drag: Option<Point>,
    fingers: HashMap<iced::touch::Finger, Point>,
}
impl Gesture {
    fn distance(&self) -> Option<f32> {
        let mut points = self.fingers.values();
        Some(points.next()?.distance(*points.next()?))
    }
    fn clamp(&mut self, size: Size, scale: f32) {
        let x = size.width * (scale - 1.) * 0.5;
        let y = size.height * (scale - 1.) * 0.5;
        self.offset.x = self.offset.x.clamp(-x, x);
        self.offset.y = self.offset.y.clamp(-y, y);
    }
}
impl Widget<Msg, Theme, Renderer> for Canvas {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<Gesture>()
    }
    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(Gesture::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(std::slice::from_ref(&self.content))
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let gesture = t.state.downcast_mut::<Gesture>();
        if gesture.serial != self.serial {
            *gesture = Gesture {
                serial: self.serial,
                ..Gesture::default()
            };
        }
        let size = limits.max();
        gesture.clamp(size, self.scale);
        let dest = size * self.scale;
        let child = self.content.as_widget_mut().layout(
            &mut t.children[0],
            r,
            &layout::Limits::new(dest, dest),
        );
        layout::Node::with_children(
            size,
            vec![child.move_to(Point::new(
                (size.width - dest.width) * 0.5,
                (size.height - dest.height) * 0.5,
            ))],
        )
    }
    fn update(
        &mut self,
        t: &mut Tree,
        event: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clip: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        use iced::touch::Event as Touch;
        let b = l.bounds();
        let g = t.state.downcast_mut::<Gesture>();
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(b) => {
                let step = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y * 0.16,
                    mouse::ScrollDelta::Pixels { y, .. } => *y * 0.004,
                };
                shell.publish(Msg::View(Action::Zoom(self.id, step.clamp(-1., 1.).exp())));
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                g.drag = cursor.position_over(b);
                g.tap = g.drag;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(start) = g.tap.take()
                    && cursor
                        .position_over(b)
                        .is_some_and(|pt| pt.distance(start) < 5.)
                {
                    shell.publish(Msg::View(Action::Toggle(self.id)));
                }
                g.drag = None;
            }
            Event::Mouse(mouse::Event::CursorMoved { position })
                if g.drag.is_some() && g.fingers.is_empty() =>
            {
                if g.tap.is_some_and(|pt| pt.distance(*position) > 5.) {
                    g.tap = None;
                }
                let old = g.drag.replace(*position).unwrap();
                g.offset += *position - old;
                shell.request_redraw();
            }
            Event::Touch(Touch::FingerPressed { id, position }) if b.contains(*position) => {
                g.tap = g.fingers.is_empty().then_some(*position);
                g.fingers.insert(*id, *position);
            }
            Event::Touch(Touch::FingerMoved { id, position }) if g.fingers.contains_key(id) => {
                if g.tap.is_some_and(|pt| pt.distance(*position) > 5.) {
                    g.tap = None;
                }
                let old = g.distance();
                let prev = g.fingers.insert(*id, *position).unwrap();
                if let (Some(before), Some(now)) = (old, g.distance()) {
                    if before > 1. && now > 1. {
                        shell.publish(Msg::View(Action::Zoom(self.id, now / before)))
                    }
                } else {
                    g.offset += *position - prev;
                    shell.request_redraw();
                }
                shell.capture_event();
            }
            Event::Touch(Touch::FingerLifted { id, .. } | Touch::FingerLost { id, .. }) => {
                if g.tap.take().is_some()
                    && matches!(event, Event::Touch(Touch::FingerLifted { .. }))
                {
                    shell.publish(Msg::View(Action::Toggle(self.id)))
                }
                g.fingers.remove(id);
            }
            _ => {}
        }
        g.clamp(b.size(), self.scale);
        self.content.as_widget_mut().update(
            &mut t.children[0],
            event,
            l.children().next().unwrap(),
            cursor,
            r,
            clip,
            shell,
            &b,
        )
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let g = t.state.downcast_ref::<Gesture>();
        let b = l.bounds();
        r.with_layer(b, |r| {
            r.with_translation(g.offset, |r| {
                self.content.as_widget().draw(
                    &t.children[0],
                    r,
                    theme,
                    style,
                    l.children().next().unwrap(),
                    cursor,
                    &b,
                )
            })
        });
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.scale > 1. && cursor.is_over(l.bounds()) {
            if t.state.downcast_ref::<Gesture>().drag.is_some() {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Grab
            }
        } else {
            mouse::Interaction::default()
        }
    }
}
#[cfg(windows)]
pub fn native_window(id: Id) -> Task<isize> {
    iced::window::run(id, |w| match w.window_handle().map(|h| h.as_raw()) {
        Ok(raw_window_handle::RawWindowHandle::Win32(win)) => win.hwnd.get(),
        _ => 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pinch_distance_and_pan_respect_bounds() {
        let mut g = Gesture::default();
        g.fingers.insert(iced::touch::Finger(0), Point::new(0., 0.));
        g.fingers
            .insert(iced::touch::Finger(1), Point::new(30., 40.));
        assert_eq!(g.distance(), Some(50.));
        g.offset = Vector::new(-500., 300.);
        g.clamp(Size::new(640., 480.), 2.);
        assert_eq!(g.offset, Vector::new(-320., 240.));
        g.clamp(Size::new(640., 480.), 1.);
        assert_eq!(g.offset, Vector::ZERO);
    }
    #[test]
    fn only_mp4_files_are_handed_to_the_player_and_paths_are_temporary() {
        assert!(video_file(Bytes::from_static(b"<html>error")).is_err());
        let data = Bytes::from_static(b"\0\0\0\x18ftypmp42");
        let temp = video_file(data.clone()).unwrap();
        let path = temp.to_path_buf();
        assert_eq!(std::fs::read(&path).unwrap(), data);
        drop(temp);
        assert!(!path.exists());
    }
}
