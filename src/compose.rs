//! The native input handles keyboard and IME events. Flow lays out up to four visible lines.
use crate::app::Msg;
use chat_service::{Icon, Media};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        text::{self, Paragraph},
        widget::{Operation, Tree},
    },
    keyboard,
    widget::text_input::{self, Value, cursor},
};
use std::{cell::Cell, ops::Range, path::PathBuf, rc::Rc};
use unicode_segmentation::UnicodeSegmentation;

type Para = <Renderer as text::Renderer>::Paragraph;
type View = Element<'static, Msg>;
pub type Caret = Rc<Cell<Option<(usize, usize)>>>;
pub const SIZE: f32 = 16.;

#[derive(Default)]
pub struct Display {
    pub shown: String,
    pub icons: Vec<(usize, Icon)>,
    offsets: Vec<usize>,
}
impl Display {
    pub fn new(raw: &str) -> Self {
        let mut result = Self::default();
        let mut rest = raw;
        while !rest.is_empty() {
            let n = raw.len() - rest.len();
            if let Some((code, next)) = rest.strip_prefix(":gm_").and_then(|r| r.split_once(':'))
                && let Some(icon) = Icon::parse_token(&format!(":gm_{code}:"))
            {
                result.icons.push((result.offsets.len(), icon));
                result.offsets.push(n);
                result.shown.push('\u{2003}');
                rest = next;
            } else {
                let start = rest.chars().next().unwrap().len_utf8();
                let end = rest[start..].find(":gm_").map_or(rest.len(), |j| j + start);
                result
                    .offsets
                    .extend(rest[..end].grapheme_indices(true).map(|(i, _)| n + i));
                result.shown.push_str(&rest[..end]);
                rest = &rest[end..];
            }
        }
        result.offsets.push(raw.len());
        result
    }
    pub fn len(&self) -> usize {
        self.offsets.len() - 1
    }
    pub fn byte(&self, i: usize) -> usize {
        self.offsets[i.min(self.len())]
    }
    pub fn range(&self, caret: &Caret) -> Range<usize> {
        let (l, r) = caret.get().unwrap_or((self.len(), self.len()));
        self.byte(l)..self.byte(r)
    }
    // A contiguous edit leaves a prefix and suffix intact. Anchor the
    // suffix at the caret, even between identical adjacent placeholders.
    fn expand(&self, value: String, caret: usize) -> String {
        if self.icons.is_empty() {
            return value;
        }
        let length = value.graphemes(true).count();
        let mut out = String::new();
        for (i, g) in value.graphemes(true).enumerate() {
            if g == "\u{2003}" {
                let original = if i < caret {
                    Some(i)
                } else {
                    self.len().checked_sub(length - i)
                };
                if let Some(idx) = original
                    && let Ok(j) = self.icons.binary_search_by_key(&idx, |t| t.0)
                {
                    out.push_str(&self.icons[j].1.token());
                    continue;
                }
            }
            out.push_str(g);
        }
        out
    }
}

pub struct Inline {
    pub ink: iced::Color,
    pub suggesting: bool,
    pub input: View,
    pub display: Display,
    pub images: Vec<View>,
    pub caret: Caret,
    pub chat: usize,
    pub can_paste: bool,
    pub blocked: bool,
}
fn state(t: &Tree) -> &text_input::State<Para> {
    t.children[0].state.downcast_ref()
}
fn range(t: &Tree, v: &Value) -> (usize, usize) {
    match state(t).cursor().state(v) {
        cursor::State::Index(i) => (i, i),
        cursor::State::Selection { start, end } => (start, end),
    }
}
const LINE: f32 = 22.;
const PAD: f32 = 4.;
#[derive(Default)]
struct Editor {
    width: f32,
    shown: String,
    flow: crate::flow::Flow,
    offset: f32,
    cursor: Option<(usize, u32)>,
    drag: Option<usize>,
}
impl Editor {
    fn follow(&mut self, pos: usize, h: f32) {
        let y = self.flow.caret(pos).y;
        let key = (pos, y.to_bits());
        if self.cursor != Some(key) {
            self.cursor = Some(key);
            self.offset = self.offset.min(y).max(y + LINE - h);
        }
        self.offset = self
            .offset
            .clamp(0., (self.flow.para.min_height() - h).max(0.));
    }
}
fn edit(t: &mut Tree) -> &mut text_input::State<Para> {
    t.children[0].state.downcast_mut()
}
impl Widget<Msg, Theme, Renderer> for Inline {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<Self>()
    }
    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(Editor::default())
    }
    fn children(&self) -> Vec<Tree> {
        std::iter::once(&self.input)
            .chain(&self.images)
            .map(Tree::new)
            .collect()
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(
            &std::iter::once(&self.input)
                .chain(&self.images)
                .collect::<Vec<_>>(),
        );
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self
            .input
            .as_widget_mut()
            .layout(&mut t.children[0], r, limits);
        let width = node.size().width;
        let mut children = vec![node];
        let pos = range(t, &Value::new(&self.display.shown)).1;
        let s = t.state.downcast_mut::<Editor>();
        if s.width != width || s.shown != self.display.shown {
            s.width = width;
            s.shown.clone_from(&self.display.shown);
            s.cursor = None;
            s.flow = crate::flow::Flow::shape(
                &self.display.shown,
                width - 2. * PAD - 5.,
                SIZE,
                LINE,
                &[],
            );
        }
        let h = s.flow.para.min_height().clamp(LINE, 4. * LINE);
        s.follow(pos, h);
        for (j, ((i, _), image)) in self.display.icons.iter().zip(&mut self.images).enumerate() {
            let at = s.flow.caret(*i);
            let child = image.as_widget_mut().layout(
                &mut t.children[j + 1],
                r,
                &layout::Limits::new(Size::ZERO, Size::new(SIZE, SIZE)),
            );
            children.push(child.move_to(Point::new(at.x + PAD, at.y + PAD + (LINE - SIZE) * 0.5)));
        }
        layout::Node::with_children(Size::new(width, h + PAD * 2.), children)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.input
            .as_widget_mut()
            .operate(&mut t.children[0], l.children().next().unwrap(), r, op)
    }
    fn update(
        &mut self,
        t: &mut Tree,
        event: &Event,
        l: Layout<'_>,
        mouse: mouse::Cursor,
        r: &Renderer,
        clip: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        vp: &Rectangle,
    ) {
        use keyboard::{Event::KeyPressed, Key, key::Named};
        if self.blocked && matches!(event, Event::Keyboard(_) | Event::InputMethod(_)) {
            return;
        }
        let b = l.bounds();
        let h = b.height - 2. * PAD;
        let value = Value::new(&self.display.shown);
        let focused = state(t).is_focused();
        let (anchor, end) = range(t, &value);
        let s = t.state.downcast_mut::<Editor>();
        let hit = |pt: Point| {
            s.flow
                .hit(Point::new(pt.x - b.x - PAD, pt.y - b.y - PAD + s.offset))
        };
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if mouse.is_over(b) && s.flow.para.min_height() > h =>
            {
                let dy = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y * LINE,
                    mouse::ScrollDelta::Pixels { y, .. } => *y,
                };
                s.offset = (s.offset - dy).clamp(0., s.flow.para.min_height() - h);
                shell.request_redraw();
                shell.capture_event();
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if mouse.is_over(b) && h > LINE =>
            {
                let pos = hit(mouse.position().unwrap());
                s.drag = Some(pos);
                edit(t).focus();
                edit(t).move_cursor_to(pos);
                shell.capture_event();
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if s.drag.is_some() => {
                let pos = hit(*position);
                let from = s.drag.unwrap();
                edit(t).select_range(from, pos);
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => s.drag = None,
            Event::Keyboard(KeyPressed { key, modifiers, .. }) if focused => match key.as_ref() {
                Key::Character("v") if self.can_paste && modifiers.command() => {
                    shell.capture_event();
                    shell.publish(Msg::Paste(self.chat));
                    return;
                }
                Key::Named(Named::Enter) if modifiers.shift() => {
                    let mut shown = self.display.shown.clone();
                    let at = anchor.min(end);
                    shown.replace_range(s.flow.byte(at)..s.flow.byte(anchor.max(end)), "\n");
                    self.caret.set(Some((at + 1, at + 1)));
                    edit(t).move_cursor_to(at + 1);
                    shell.capture_event();
                    shell.publish(Msg::Draft(self.chat, self.display.expand(shown, at + 1)));
                    return;
                }
                Key::Named(k @ (Named::ArrowUp | Named::ArrowDown | Named::Home | Named::End))
                    if h > LINE && !self.suggesting && !modifiers.command() =>
                {
                    let mut p = s.flow.caret(end);
                    p.y += LINE * 0.5;
                    match k {
                        Named::ArrowUp => p.y -= LINE,
                        Named::ArrowDown => p.y += LINE,
                        Named::Home => p.x = 0.,
                        _ => p.x = b.width,
                    }
                    let next = s.flow.hit(p);
                    if modifiers.shift() {
                        edit(t).select_range(anchor, next)
                    } else {
                        edit(t).move_cursor_to(next)
                    }
                    shell.capture_event();
                    shell.request_redraw();
                    return;
                }
                _ => {}
            },
            _ => {}
        }
        let mut msgs = vec![];
        let mut child = Shell::new(&mut msgs);
        let mut layouts = l.children();
        self.input.as_widget_mut().update(
            &mut t.children[0],
            event,
            layouts.next().unwrap(),
            mouse,
            r,
            clip,
            &mut child,
            vp,
        );
        shell.merge(child, |msg| match msg {
            Msg::Draft(i, s) => {
                let (_, end) = range(t, &Value::new(&s));
                self.caret.set(Some((end, end)));
                Msg::Draft(i, self.display.expand(s, end))
            }
            m => m,
        });
        if state(t).is_focused()
            && !self.blocked
            && matches!(
                event,
                Event::Window(iced::window::Event::RedrawRequested(_))
            )
        {
            let (a, b) = range(t, &value);
            self.caret.set(Some((a.min(b), a.max(b))));
            t.state.downcast_mut::<Editor>().follow(b, h);
        }
        let offset = t.state.downcast_ref::<Editor>().offset;
        for ((image, tree), layout) in self
            .images
            .iter_mut()
            .zip(t.children.iter_mut().skip(1))
            .zip(layouts)
        {
            image.as_widget_mut().update(
                tree,
                event,
                layout,
                mouse,
                r,
                clip,
                shell,
                &Rectangle {
                    y: b.y + offset,
                    ..b
                },
            );
        }
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        l: Layout<'_>,
        mouse: mouse::Cursor,
        vp: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let mut layouts = l.children();
        let field = layouts.next().unwrap();
        if self.display.shown.is_empty() {
            self.input
                .as_widget()
                .draw(&t.children[0], r, theme, style, field, mouse, vp);
            return;
        }
        let s = t.state.downcast_ref::<Editor>();
        let b = l.bounds();
        let h = b.height - 2. * PAD;
        let bounds = Rectangle {
            y: b.y + PAD,
            height: h,
            ..b
        };
        let origin = Point::new(b.x + PAD, b.y + PAD - s.offset);
        let (a, z) = range(t, &Value::new(&self.display.shown));
        let focused = state(t).is_focused() && !self.blocked;
        r.with_layer(bounds, |r| {
            s.flow.draw(
                r,
                origin,
                bounds,
                self.ink,
                if focused { a.min(z)..a.max(z) } else { 0..0 },
            );
            if focused && a == z {
                let c = s.flow.caret(z);
                r.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: origin.x + c.x,
                            y: origin.y + c.y + 2.,
                            width: 1.5,
                            height: LINE - 4.,
                        },
                        ..Default::default()
                    },
                    self.ink,
                );
            }
            r.with_translation(iced::Vector::new(0., -s.offset), |r| {
                for ((image, tree), layout) in self
                    .images
                    .iter()
                    .zip(t.children.iter().skip(1))
                    .zip(layouts)
                {
                    image.as_widget().draw(
                        tree,
                        r,
                        theme,
                        style,
                        layout,
                        mouse,
                        &Rectangle {
                            y: b.y + s.offset,
                            ..b
                        },
                    );
                }
            });
            let total = s.flow.para.min_height();
            if total > h {
                r.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: b.x + b.width - 4.,
                            y: bounds.y + h * s.offset / total,
                            width: 3.,
                            height: h * h / total,
                        },
                        ..Default::default()
                    },
                    self.ink.scale_alpha(0.45),
                );
            }
        })
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        l: Layout<'_>,
        c: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if c.is_over(l.bounds()) {
            mouse::Interaction::Text
        } else {
            mouse::Interaction::None
        }
    }
}

const MAX: usize = chat_service::MAX_IMAGE_BYTES;
pub fn encoded(bytes: Vec<u8>) -> Result<Media, String> {
    use std::hash::{Hash, Hasher};
    if bytes.len() > MAX {
        return Err("Choose an image under 25 MiB.".into());
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| "Unknown image format")?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|_| "Choose a JPEG, PNG, GIF or WebP image.")?;
    if w == 0 || h == 0 || w > 10000 || h > 10000 || u64::from(w) * u64::from(h) > 30_000_000 {
        return Err("Image dimensions too large.".into());
    }
    let mut hash = std::hash::DefaultHasher::new();
    bytes.hash(&mut hash);
    Ok(Media::Encoded(
        format!("local:{}", hash.finish()),
        bytes.into(),
    ))
}
pub fn attachment(path: PathBuf) -> Result<Media, String> {
    use std::io::Read;
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
    {
        let file = std::fs::File::open(path).map_err(|_| "Cannot open video")?;
        let mut bytes = Vec::new();
        file.take(chat_service::MAX_VIDEO_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Could not read video")?;
        if bytes.len() > chat_service::MAX_VIDEO_BYTES {
            return Err("Choose a video under 350 MiB".into());
        }
        if bytes.get(4..8) != Some(b"ftyp") {
            return Err("Choose an MP4 video".into());
        }
        return Ok(Media::Clip(bytes.into(), None));
    }
    file(path)
}
pub fn file(path: PathBuf) -> Result<Media, String> {
    use std::io::Read;
    let ext = path
        .extension()
        .and_then(|x| x.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    let file = std::fs::File::open(path).map_err(|_| "Cannot open image.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
    {
        return Err("Choose an image under 25 MiB.".into());
    }
    let mut bytes = vec![];
    file.take(MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read image.")?;
    encoded(crate::photo::import(bytes, &ext)?)
}
#[derive(Clone)]
pub enum Paste {
    Image(crate::prepare::Prepared),
    Text(String),
}
pub fn clipboard(copied: Option<std::sync::Arc<tempfile::TempPath>>) -> Result<Paste, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable.")?;
    // Only follow file references to the attachment we put on the clipboard.
    if let Some(path) = copied
        && let Ok(files) = clipboard.get().file_list()
        && matches!(files.as_slice(), [file] if file == &**path)
    {
        return crate::prepare::prepare(path.to_path_buf()).map(Paste::Image);
    }
    let Ok(bitmap) = clipboard.get_image() else {
        return Ok(Paste::Text(clipboard.get_text().unwrap_or_default()));
    };
    bitmap_to_png(bitmap).map(Paste::Image)
}
fn bitmap_to_png(bitmap: arboard::ImageData<'_>) -> Result<crate::prepare::Prepared, String> {
    use image::ImageEncoder;
    if bitmap.width.saturating_mul(bitmap.height) > 100_000_000 {
        return Err("Clipboard image too large.".into());
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new_with_quality(
        &mut png,
        image::codecs::png::CompressionType::Fast,
        image::codecs::png::FilterType::Adaptive,
    )
    .write_image(
        &bitmap.bytes,
        bitmap.width as u32,
        bitmap.height as u32,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(|_| "Could not encode clipboard image.")?;
    crate::prepare::photo(png)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn powerups_are_editable_graphemes_not_visible_codes() {
        let d = Display::new("Hi :gm_3_11::gm_2_1: 🌏");
        assert_eq!(d.shown, "Hi \u{2003}\u{2003} 🌏");
        assert_eq!(d.len(), 7);
        let after = "Hi \u{2003} 🌏";
        assert_eq!(d.expand(after.into(), 3), "Hi :gm_2_1: 🌏");
        assert_eq!(d.expand(after.into(), 4), "Hi :gm_3_11: 🌏");
        assert_eq!(
            d.expand("Hi \u{2003}x\u{2003} 🌏".into(), 5),
            "Hi :gm_3_11:x:gm_2_1: 🌏"
        );
    }
    #[test]
    fn pasted_pixels_keep_color_and_alpha() {
        let bytes = [10, 20, 30, 40, 50, 60, 70, 80];
        let data = arboard::ImageData {
            width: 2,
            height: 1,
            bytes: std::borrow::Cow::Borrowed(&bytes),
        };
        let crate::prepare::Prepared::Ready(Media::Encoded(_, png)) = bitmap_to_png(data).unwrap()
        else {
            panic!()
        };
        assert_eq!(
            image::load_from_memory(&png)
                .unwrap()
                .into_rgba8()
                .into_raw(),
            bytes
        );
    }
    #[test]
    fn file_loader_preserves_original_encoded_bytes() {
        let file = tempfile::Builder::new().suffix(".png").tempfile().unwrap();
        image::RgbaImage::new(45, 22).save(file.path()).unwrap();
        let Media::Encoded(_, data) = super::file(file.path().to_path_buf()).unwrap() else {
            panic!()
        };
        assert_eq!(data, std::fs::read(file.path()).unwrap());
        assert!(encoded(b"not an image".to_vec()).is_err());
    }
}
#[cfg(test)]
mod layout_tests {
    use super::*;
    #[test]
    fn wraps_and_follows_the_caret_in_both_directions() {
        let body = "Short line :gm_0_0: and some text. ".repeat(10);
        let d = Display::new(&body);
        let flow = crate::flow::Flow::shape(&d.shown, 140., SIZE, LINE, &[]);
        assert!(flow.para.min_height() > 4. * LINE);
        let mut state = Editor {
            flow,
            ..Default::default()
        };
        state.follow(d.len(), 4. * LINE);
        assert!(state.offset > 0.);
        let y = state.flow.caret(d.len()).y;
        assert!((0.0..4. * LINE).contains(&(y - state.offset)));
        state.follow(0, 4. * LINE);
        assert_eq!(state.offset, 0.);
    }
    #[test]
    fn explicit_breaks_and_multibyte_graphemes_preserve_offsets() {
        let flow = crate::flow::Flow::shape("😀a\nthird", 400., SIZE, LINE, &[]);
        assert_eq!(flow.byte(3), 6);
        assert_eq!(flow.caret(3).y, LINE);
        assert_eq!(flow.hit(Point::new(0., LINE + 2.)), 3);
    }
}
