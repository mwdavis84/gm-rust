//! One shaped space per inline PowerUp. Keep the text input responsible
//! for selection, cursor movement, horizontal scrolling, IME and editing.
use crate::app::Msg;
use chat_service::{Icon, Media};
use iced::{
    Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Text, Widget, layout, mouse, renderer,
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
pub const SIZE: f32 = 18.;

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
    fn byte(&self, i: usize) -> usize {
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
impl Inline {
    fn shift(&self, t: &Tree, l: Layout<'_>) -> f32 {
        if self.images.is_empty() || !state(t).is_focused() {
            return 0.;
        }
        let index = range(t, &Value::new(&self.display.shown)).1;
        let para = t.state.downcast_ref::<Para>();
        (para
            .grapheme_position(0, index)
            .map_or(para.min_width(), |p| p.x)
            + 5.
            - l.children()
                .next()
                .unwrap()
                .children()
                .next()
                .unwrap()
                .bounds()
                .width)
            .max(0.)
    }
}
impl Widget<Msg, Theme, Renderer> for Inline {
    fn size(&self) -> Size<Length> {
        self.input.as_widget().size()
    }
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        iced::advanced::widget::tree::Tag::of::<Self>()
    }
    fn state(&self) -> iced::advanced::widget::tree::State {
        iced::advanced::widget::tree::State::new(Para::default())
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
        let size = node.size();
        let bounds = node.children()[0].bounds();
        let mut children = vec![node];
        if !self.images.is_empty() {
            let para = Para::with_text(Text {
                content: &self.display.shown,
                bounds: Size::new(f32::INFINITY, bounds.height),
                size: SIZE.into(),
                line_height: Default::default(),
                font: crate::ui::font(false),
                align_x: text::Alignment::Default,
                align_y: iced::alignment::Vertical::Center,
                shaping: text::Shaping::Advanced,
                wrapping: Default::default(),
            });
            let x = |index| {
                para.grapheme_position(0, index)
                    .map_or(para.min_width(), |p| p.x)
            };
            for (j, ((i, _), image)) in self.display.icons.iter().zip(&mut self.images).enumerate()
            {
                let (left, right) = (x(*i), x(*i + 1));
                let width = (left - right).abs().max(14.);
                let d = width.min(SIZE);
                let node = image.as_widget_mut().layout(
                    &mut t.children[j + 1],
                    r,
                    &layout::Limits::new(Size::ZERO, Size::new(d, d)),
                );
                children.push(node.move_to(Point::new(
                    bounds.x + left.min(right),
                    bounds.center_y() - d / 2.,
                )));
            }
            *t.state.downcast_mut::<Para>() = para;
        }
        layout::Node::with_children(size, children)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.input
            .as_widget_mut()
            .operate(&mut t.children[0], l.children().next().unwrap(), r, op);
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
        if self.blocked && matches!(event, Event::Keyboard(_) | Event::InputMethod(_)) {
            return;
        }
        if state(t).is_focused()
            && self.can_paste
            && let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
            && modifiers.command()
            && key.as_ref() == keyboard::Key::Character("v")
        {
            shell.capture_event();
            shell.publish(Msg::Paste(self.chat));
            return;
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
            && matches!(
                event,
                Event::Window(iced::window::Event::RedrawRequested(_))
            )
        {
            let (a, b) = range(t, &Value::new(&self.display.shown));
            self.caret.set(Some((a.min(b), a.max(b))));
        }
        let shift = self.shift(t, l);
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
                    x: l.bounds().x + shift,
                    ..l.bounds()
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
        self.input
            .as_widget()
            .draw(&t.children[0], r, theme, style, field, mouse, vp);
        if self.images.is_empty() {
            return;
        }
        let shift = self.shift(t, l);
        let bounds = field.children().next().unwrap().bounds();
        r.with_layer(bounds, |r| {
            r.with_translation(iced::Vector::new(-shift, 0.), |r| {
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
                            x: bounds.x + shift,
                            ..bounds
                        },
                    );
                }
            })
        });
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        c: mouse::Cursor,
        vp: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.input.as_widget().mouse_interaction(
            &t.children[0],
            l.children().next().unwrap(),
            c,
            vp,
            r,
        )
    }
}

const MAX: usize = 20 * 1024 * 1024;
fn encoded(bytes: Vec<u8>) -> Result<Media, String> {
    use std::hash::{Hash, Hasher};
    if bytes.len() > MAX {
        return Err("Choose an image under 20 MiB.".into());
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
pub fn file(path: PathBuf) -> Result<Media, String> {
    use std::io::Read;
    let file = std::fs::File::open(path).map_err(|_| "Cannot open image.")?;
    if !file
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX as u64)
    {
        return Err("Choose an image under 20 MiB.".into());
    }
    let mut bytes = vec![];
    file.take(MAX as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read image.")?;
    encoded(bytes)
}
#[derive(Clone)]
pub enum Paste {
    Image(Media),
    Text(String),
}
pub fn clipboard() -> Result<Paste, String> {
    let mut clipboard = arboard::Clipboard::new().map_err(|_| "Clipboard unavailable.")?;
    let Ok(bitmap) = clipboard.get_image() else {
        return Ok(Paste::Text(clipboard.get_text().unwrap_or_default()));
    };
    bitmap_to_png(bitmap).map(Paste::Image)
}
fn bitmap_to_png(bitmap: arboard::ImageData<'_>) -> Result<Media, String> {
    use image::ImageEncoder;
    if bitmap.width.saturating_mul(bitmap.height) > 30_000_000 {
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
    encoded(png)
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
        let Media::Encoded(_, png) = bitmap_to_png(data).unwrap() else {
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
