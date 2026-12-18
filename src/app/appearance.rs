use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    pub contrast: bool,
    pub compact: bool,
    pub accent: u8,
    pub larger: u8,
}
impl Options {
    pub fn zoom(self) -> f32 {
        1. + self.larger.min(3) as f32 * 0.1
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Surface {
    Sky,
    Sage,
    Rose,
    Dusk,
    Coast,
    Photo(Photo),
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Backdrop {
    pub surface: Surface,
    pub dim: u8,
    pub position: u8,
}
impl Backdrop {
    pub fn new(surface: Surface) -> Self {
        Self {
            surface,
            dim: 40,
            position: 50,
        }
    }
}
// Store only a bounded, re-encoded local image. No file path or remote URL.
#[derive(Clone, Serialize, Deserialize)]
pub struct Photo {
    data: String,
    pub width: u32,
    pub height: u32,
    #[serde(skip)]
    handle: Arc<std::sync::OnceLock<Option<iced::widget::image::Handle>>>,
}
impl Photo {
    pub fn handle(&self) -> Option<iced::widget::image::Handle> {
        self.handle
            .get_or_init(|| {
                if self.width.min(self.height) == 0
                    || self.width.max(self.height) > 960
                    || self.data.len() > 180_000
                {
                    return None;
                }
                let data = STANDARD.decode(&self.data).ok()?;
                let dimensions = image::ImageReader::with_format(
                    std::io::Cursor::new(&data),
                    image::ImageFormat::Jpeg,
                )
                .into_dimensions()
                .ok()?;
                if dimensions != (self.width, self.height) {
                    return None;
                }
                Some(iced::widget::image::Handle::from_bytes(data))
            })
            .clone()
    }
    pub(super) fn load(path: PathBuf) -> Result<Self, String> {
        use image::ImageDecoder;
        let Media::Encoded(_, bytes) = compose::file(path)? else {
            return Err("Choose a photo.".into());
        };
        let mut decoder = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|_| "Invalid photo.")?
            .into_decoder()
            .map_err(|_| "Cannot open photo.")?;
        if decoder.total_bytes() > 128 * 1024 * 1024 {
            return Err("Choose a smaller photo.".into());
        }
        let orientation = decoder
            .orientation()
            .map_err(|_| "Invalid photo orientation.")?;
        let mut photo =
            image::DynamicImage::from_decoder(decoder).map_err(|_| "Cannot decode photo.")?;
        photo.apply_orientation(orientation);
        for side in [960, 720, 480, 320] {
            let resized = photo.thumbnail(side, side).into_rgb8();
            let mut bytes = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, 78)
                .encode_image(&resized)
                .map_err(|_| "Cannot resize photo.")?;
            if bytes.len() <= 128 * 1024 {
                return Ok(Self {
                    data: STANDARD.encode(bytes),
                    width: resized.width(),
                    height: resized.height(),
                    handle: Default::default(),
                });
            }
        }
        Err("Choose a smaller photo.".into())
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Selector {
    Theme,
    Size,
}
pub struct Dialog {
    pub selector: Option<Selector>,
    pub window: Id,
    pub chat: Option<usize>,
    pub error: String,
    pub loading: Option<Instant>,
}
#[derive(Clone)]
pub enum Op {
    System(iced::theme::Mode),
    Open(Id, Option<usize>),
    Close,
    Menu(Selector),
    Theme(Option<bool>),
    Options(Options),
    Set(Option<Surface>),
    Dim(u8),
    Position(u8),
    Pick,
    Loaded(u64, Instant, Result<Option<Photo>, String>),
}
pub fn msg(op: Op) -> Msg {
    Msg::Appearance(Box::new(op))
}
// Iced supplies the initial position in OS coordinates. Subsequent move
// events are scaled by both monitor DPI and application zoom.
pub(super) fn window_position(
    size: Option<iced::Size>,
    point: Option<iced::Point>,
    zoom: f32,
) -> Option<iced::Point> {
    if size.is_some() {
        point
    } else {
        point.map(|pt| iced::Point::new(pt.x * zoom, pt.y * zoom))
    }
}
pub fn system(mode: iced::theme::Mode) -> Msg {
    msg(Op::System(mode))
}
impl App {
    pub fn backdrop(&self, i: usize) -> Option<&Backdrop> {
        self.layout().backgrounds.get(&self.chats.get(i)?.id)
    }
    pub(super) fn appearance_action(&mut self, op: Op) -> Task<Msg> {
        use Op::*;
        let before = self.look.larger;
        match op {
            System(mode) => {
                if mode != iced::theme::Mode::None {
                    self.system_dark = mode == iced::theme::Mode::Dark;
                    self.dark = self.theme_override.unwrap_or(self.system_dark);
                }
                return Task::none();
            }
            Open(window, chat) if !self.welcome => {
                let chat = chat.filter(|&i| i < self.chats.len() && self.showing(window, i));
                self.desktop.panel = None;
                self.desktop.appearance = Some(Dialog {
                    selector: None,
                    window,
                    chat,
                    error: String::new(),
                    loading: None,
                });
                return Task::none();
            }
            Close => {
                self.desktop.appearance = None;
                if self.preferences.is_some() {
                    self.organization.save();
                }
                return Task::none();
            }
            _ if self.desktop.appearance.is_none() => return Task::none(),
            Menu(menu) => {
                let d = self.desktop.appearance.as_mut().unwrap();
                d.selector = (d.selector != Some(menu)).then_some(menu);
            }
            Theme(choice) => {
                self.desktop.appearance.as_mut().unwrap().selector = None;
                self.theme_override = choice;
                self.dark = choice.unwrap_or(self.system_dark);
            }
            Options(options) => {
                self.desktop.appearance.as_mut().unwrap().selector = None;
                if self.look.compact != options.compact || self.look.larger != options.larger {
                    for c in &mut self.chats {
                        c.revision += 1;
                        for e in &c.entries {
                            e.height.set([None, None]);
                        }
                    }
                }
                self.look = options;
            }
            _ => {
                let dialog = self.desktop.appearance.as_mut().unwrap();
                let Some(chat) = dialog
                    .chat
                    .and_then(|i| self.chats.get(i))
                    .filter(|c| !c.archived)
                else {
                    return Task::none();
                };
                let map = &mut self.organization.layout_mut(&self.active.me.id).backgrounds;
                let key = &chat.id;
                let sliding = matches!(op, Dim(_) | Position(_));
                match op {
                    Pick if dialog.loading.is_none() => {
                        let t = Instant::now();
                        let epoch = self.epoch;
                        dialog.loading = Some(t);
                        dialog.error.clear();
                        return Task::perform(
                            async {
                                let Some(file) = rfd::AsyncFileDialog::new()
                                    .add_filter("Local background", &["jpg", "jpeg", "png", "webp"])
                                    .pick_file()
                                    .await
                                else {
                                    return Ok(None);
                                };
                                tokio::task::spawn_blocking(move || {
                                    Photo::load(file.path().to_owned())
                                })
                                .await
                                .map_err(|_| "Could not prepare photo.")?
                                .map(Some)
                            },
                            move |r| msg(Loaded(epoch, t, r)),
                        );
                    }
                    Loaded(epoch, t, result)
                        if epoch == self.epoch && dialog.loading == Some(t) =>
                    {
                        dialog.loading = None;
                        match result {
                            Ok(Some(photo)) => {
                                map.insert(key.clone(), Backdrop::new(Surface::Photo(photo)));
                            }
                            Ok(None) => return Task::none(),
                            Err(e) => {
                                dialog.error = e;
                                return Task::none();
                            }
                        }
                    }
                    Set(surface) => {
                        dialog.loading = None;
                        dialog.error.clear();
                        if let Some(s) = surface {
                            if let Some(bg) = map.get_mut(key) {
                                bg.surface = s;
                            } else {
                                map.insert(key.clone(), Backdrop::new(s));
                            }
                        } else {
                            map.remove(key);
                        }
                    }
                    Dim(n) => {
                        if let Some(bg) = map.get_mut(key) {
                            bg.dim = n.min(100);
                        }
                    }
                    Position(n) => {
                        if let Some(bg) = map.get_mut(key) {
                            bg.position = n.min(100);
                        }
                    }
                    _ => return Task::none(),
                }
                if self.preferences.is_some() && !sliding {
                    self.organization.save();
                }
                return Task::none();
            }
        }
        if let Some(p) = &mut self.preferences {
            p.dark = self.theme_override;
            p.appearance = self.look;
            p.save();
        }
        if before != self.look.larger {
            let main = self.main;
            return Task::batch(
                std::iter::once(main)
                    .chain(self.windows.keys().copied())
                    .map(|id| {
                        let min = settings(id == main).min_size;
                        window::set_min_size(id, min)
                    }),
            )
            .chain(window::size(main).map(move |s| Msg::Bounds(main, Some(s), None)));
        }
        Task::none()
    }
    pub(super) fn preview_appearance(&mut self) {
        self.look.accent = 1;
        if std::env::args().any(|s| s == "--contrast") {
            self.look.contrast = true;
            self.look.compact = true;
        }
        let surface = if std::env::args().any(|s| s == "--photo-background") {
            Surface::Photo(Photo::load("assets/branding/app-icon-512.png".into()).unwrap())
        } else {
            Surface::Dusk
        };
        self.organization
            .layout_mut(&self.active.me.id)
            .backgrounds
            .insert(self.chats[0].id.clone(), Backdrop::new(surface));
        if !std::env::args().any(|s| s == "--backdrop") {
            let _ = self.appearance_action(Op::Open(self.main, Some(0)));
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use iced::theme::Mode;
    #[test]
    fn saved_position_does_not_drift_with_zoom() {
        let point = Some(iced::Point::new(150., 300.));
        assert_eq!(
            window_position(Some(iced::Size::new(900., 600.)), point, 1.25),
            point
        );
        assert_eq!(
            window_position(None, Some(iced::Point::new(120., 240.)), 1.25),
            point
        );
    }
    #[tokio::test]
    async fn system_changes_respect_override_and_zoom_invalidates_metrics() {
        let mut app = super::super::tests::local().await;
        let id = app.main;
        let _ = app.update(msg(Op::Open(id, Some(0))));
        let _ = app.update(system(Mode::Light));
        assert!(!app.dark);
        let _ = app.update(msg(Op::Menu(Selector::Theme)));
        let _ = app.update(Msg::Escape(id));
        assert!(app.desktop.appearance.as_ref().unwrap().selector.is_none());
        let _ = app.update(msg(Op::Theme(Some(false))));
        let _ = app.update(system(Mode::Dark));
        assert!(!app.dark && app.system_dark);
        let _ = app.update(msg(Op::Theme(None)));
        assert!(app.dark);
        let _ = app.update(system(Mode::Light));
        assert!(!app.dark);
        app.chats[0].entries[0]
            .height
            .set([Some((300, false, 30.)), None]);
        let look = Options {
            contrast: true,
            compact: true,
            accent: 3,
            larger: 2,
        };
        let _ = app.update(msg(Op::Options(look)));
        assert_eq!(app.look.zoom(), 1.2);
        assert_eq!(app.chats[0].entries[0].height.get(), [None, None]);
        let old: crate::preferences::Preferences =
            serde_json::from_str(r#"{"dark":true}"#).unwrap();
        assert_eq!(old.dark, Some(true));
        assert_eq!(old.appearance, Options::default());
        let mut prefs = old;
        prefs.appearance = look;
        let serialized = serde_json::to_string(&prefs).unwrap();
        assert_eq!(
            serde_json::from_str::<crate::preferences::Preferences>(&serialized).unwrap(),
            prefs
        );
    }
    #[tokio::test]
    async fn local_photo_is_account_scoped_and_reset_invalidates_the_picker() {
        let mut app = super::super::tests::local().await;
        let id = app.main;
        let key = app.active.me.id.clone();
        let _ = app.update(msg(Op::Open(id, Some(0))));
        let photo = Photo::load("assets/branding/app-icon-512.png".into()).unwrap();
        let _ = app.update(msg(Op::Set(Some(Surface::Photo(photo.clone())))));
        let _ = app.update(msg(Op::Position(15)));
        let _ = app.update(msg(Op::Dim(60)));
        let data = serde_json::to_string(app.layout()).unwrap();
        assert!(!data.contains("app-icon") && !data.contains("assets"));
        let layout: organization::Layout = serde_json::from_str(&data).unwrap();
        let bg = &layout.backgrounds[&app.chats[0].id];
        assert_eq!((bg.position, bg.dim), (15, 60));
        let Surface::Photo(saved) = &bg.surface else {
            panic!()
        };
        assert!(saved.handle().is_some());
        assert!(app.backdrop(1).is_none());
        app.active.me.id = "second".into();
        app.organization.activate(&app.active.me.id, &app.chats);
        assert!(app.backdrop(0).is_none());
        app.active.me.id = key;
        assert!(app.backdrop(0).is_some());
        for surface in [Surface::Sky, Surface::Sky, Surface::Rose] {
            let _ = app.update(msg(Op::Set(Some(surface))));
            assert_eq!(app.backdrop(0).unwrap().dim, 60);
        }
        let _unpolled = app.update(msg(Op::Pick));
        let token = app.desktop.appearance.as_ref().unwrap().loading.unwrap();
        let _ = app.update(msg(Op::Set(None)));
        let _ = app.update(msg(Op::Loaded(app.epoch, token, Ok(Some(photo)))));
        assert!(app.backdrop(0).is_none());
        assert!(app.chats[0].draft.is_empty() && app.chats[0].attachments.is_empty());
        let _ = app.update(Msg::Escape(id));
        assert!(app.desktop.appearance.is_none());
    }
}
