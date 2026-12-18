use super::*;
use crate::{compose::Display, flow::Flow};
use iced::{
    Event, Length, Point, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        text::{Paragraph, Span},
        widget::{Tree, tree},
    },
};
use std::ops::Range;
pub fn web_url(s: &str) -> Option<String> {
    let u = if s.starts_with("www.") {
        url::Url::parse(&format!("https://{s}"))
    } else {
        url::Url::parse(s)
    }
    .ok()?;
    (matches!(u.scheme(), "https" | "http")
        && u.has_host()
        && u.username().is_empty()
        && u.password().is_none())
    .then(|| u.into())
}
fn links(s: &str) -> Vec<(Range<usize>, String)> {
    let mut finder = linkify::LinkFinder::new();
    finder
        .kinds(&[linkify::LinkKind::Url])
        .url_must_have_scheme(false);
    finder
        .links(s)
        .filter_map(|l| Some((l.start()..l.end(), web_url(l.as_str())?)))
        .collect()
}
pub fn urls(s: &str) -> Vec<String> {
    if !s.contains("://") && !s.contains("www.") {
        return vec![];
    }
    links(s)
        .into_iter()
        .map(|(_, u)| u)
        .filter(|u| !crate::app::invites::sensitive(u))
        .take(1)
        .collect()
}
struct Body {
    raw: String,
    display: Display,
    spans: Vec<Span<'static, (), Font>>,
    links: Vec<(Range<usize>, Msg)>,
    style_key: u64,
    icons: Vec<View<'static>>,
    ink: Color,
    size: f32,
    line: f32,
}
#[derive(Default)]
struct State {
    key: Option<u64>,
    flow: Flow,
    selection: Option<(usize, usize)>,
    drag: Option<Point>,
}
impl App {
    pub(super) fn rich_body(&self, id: Id, chat: usize, e: &Entry, p: Colors) -> View<'static> {
        let display = Display::new(&e.body);
        let stickers = !display.icons.is_empty()
            && display.shown.trim().is_empty()
            && e.media.is_none()
            && e.links.is_empty();
        let size = if stickers {
            60.
        } else if !display.icons.is_empty() {
            24.
        } else {
            15.
        };
        let line = if stickers {
            68.
        } else if !display.icons.is_empty() {
            30.
        } else {
            20.
        };
        let ink = if e.mine { p.mine } else { p.ink };
        let links = if e.urls.is_empty() && !e.body.contains("://") && !e.body.contains("www.") {
            vec![]
        } else {
            links(&e.body)
        };
        let mut spans = vec![];
        let mut styles: Vec<_> = links
            .iter()
            .map(|(r, _)| (r.clone(), 1))
            .chain(e.mentions.iter().map(|m| {
                (
                    m.range.clone(),
                    if m.user_id == self.active.me.id { 4 } else { 2 },
                )
            }))
            .collect();
        styles.sort_by_key(|s| s.0.start);
        if !styles.is_empty() || !display.icons.is_empty() {
            let mut start = 0;
            let mut last = None;
            for (i, (at, _)) in unicode_segmentation::UnicodeSegmentation::grapheme_indices(
                display.shown.as_str(),
                true,
            )
            .chain([(display.shown.len(), "")])
            .enumerate()
            {
                let style = if at == display.shown.len() {
                    None
                } else if display.icons.binary_search_by_key(&i, |x| x.0).is_ok() {
                    Some(3)
                } else if let Some((_, mention)) =
                    styles.iter().find(|(r, _)| r.contains(&display.byte(i)))
                {
                    Some(*mention)
                } else {
                    Some(0)
                };
                if style != last {
                    if let Some(kind) = last {
                        let mut span = Span::new(display.shown[start..at].to_owned());
                        if kind == 3 {
                            span = span.size(size)
                        }
                        if kind == 1 || kind == 2 {
                            span = span.color(p.blue)
                        }
                        if kind == 4 {
                            span = span.color(if self.dark {
                                rgb(0xffd783)
                            } else {
                                rgb(0x954500)
                            })
                        }
                        if kind == 2 || kind == 4 {
                            span = span.font(font(true))
                        }
                        spans.push(span);
                    }
                    start = at;
                    last = style;
                }
            }
        }
        let icons = display
            .icons
            .iter()
            .map(|(_, i)| self.glyph(i, size, p))
            .collect();
        let links = links
            .into_iter()
            .map(|(range, url)| (range, Msg::Url(url)))
            .chain(
                e.mentions
                    .iter()
                    .filter(|m| {
                        !matches!(m.user_id.as_str(), "" | "0" | "system" | "everyone")
                            && e.body.get(m.range.clone()).is_some()
                    })
                    .map(|m| {
                        (
                            m.range.clone(),
                            highlights::msg(highlights::Op::Mention(id, chat, m.user_id.clone())),
                        )
                    }),
            )
            .collect();
        Element::new(Body {
            style_key: hash((&styles, self.dark)),
            raw: e.body.clone(),
            display,
            spans,
            links,
            icons,
            ink,
            size,
            line,
        })
    }
}
impl Body {
    fn link(&self, s: &State, pt: Point) -> Option<&Msg> {
        if self.links.is_empty() {
            return None;
        }
        let i = s.flow.hit(pt);
        for j in [i, i.saturating_sub(1)] {
            let pos = s.flow.caret(j);
            if pt.y >= pos.y
                && pt.y < pos.y + self.line
                && pt.x >= pos.x
                && pt.x < pos.x + 19.
                && let Some((_, url)) = self
                    .links
                    .iter()
                    .find(|(r, _)| r.contains(&self.display.byte(j)))
            {
                return Some(url);
            }
        }
        None
    }
}
impl Widget<Msg, Theme, Renderer> for Body {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.icons.iter().map(Tree::new).collect()
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(&self.icons)
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let s = t.state.downcast_mut::<State>();
        let w = limits.max().width;
        let key = Some(hash((
            w.to_bits(),
            &self.raw,
            self.line.to_bits(),
            self.style_key,
        )));
        if s.key != key {
            s.flow = Flow::shape(&self.display.shown, w, 15., self.line, &self.spans);
            s.key = key;
        }
        let mut children = vec![];
        for (j, ((i, _), icon)) in self.display.icons.iter().zip(&mut self.icons).enumerate() {
            let at = s.flow.caret(*i);
            let d = Size::new(self.size, self.size);
            let node =
                icon.as_widget_mut()
                    .layout(&mut t.children[j], r, &layout::Limits::new(d, d));
            children.push(node.move_to(Point::new(at.x, at.y + (self.line - self.size) * 0.5)));
        }
        layout::Node::with_children(
            Size::new(w, s.flow.para.min_height().max(self.line)),
            children,
        )
    }
    fn update(
        &mut self,
        t: &mut Tree,
        e: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clip: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        vp: &Rectangle,
    ) {
        let s = t.state.downcast_mut::<State>();
        let b = l.bounds();
        let pt = cursor.position_in(b);
        match e {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                s.drag = pt;
                s.selection = pt.map(|p| {
                    let k = s.flow.hit(p);
                    (k, k)
                });
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if s.drag.is_some() => {
                if let Some((a, _)) = s.selection
                    && let Some(p) = cursor.position_from(b.position())
                {
                    s.selection = Some((a, s.flow.hit(p)));
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let Some(start) = s.drag.take()
                    && let Some(p) = pt
                    && start.distance(p) < 4.
                    && let Some(action) = self.link(s, p)
                {
                    shell.publish(action.clone());
                    shell.capture_event()
                }
            }
            Event::Keyboard(iced::keyboard::Event::KeyPressed { key, modifiers, .. })
                if modifiers.command() && key.as_ref() == iced::keyboard::Key::Character("c") =>
            {
                if let Some((a, z)) = s.selection
                    && a != z
                {
                    let text = &self.raw[self.display.byte(a.min(z))..self.display.byte(a.max(z))];
                    shell.publish(Msg::Copy(text.into()));
                    shell.capture_event()
                }
            }
            _ => {}
        }
        for ((icon, tree), layout) in self.icons.iter_mut().zip(&mut t.children).zip(l.children()) {
            icon.as_widget_mut()
                .update(tree, e, layout, cursor, r, clip, shell, vp);
        }
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
    ) {
        let s = t.state.downcast_ref::<State>();
        let b = l.bounds();
        let Some(clip) = vp.intersection(&b) else {
            return;
        };
        let (a, z) = s.selection.unwrap_or_default();
        s.flow
            .draw(r, b.position(), clip, self.ink, a.min(z)..a.max(z));
        for ((icon, tree), layout) in self.icons.iter().zip(&t.children).zip(l.children()) {
            icon.as_widget()
                .draw(tree, r, theme, style, layout, cursor, vp)
        }
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if let Some(pt) = cursor.position_in(l.bounds()) {
            if self.link(t.state.downcast_ref(), pt).is_some() {
                mouse::Interaction::Pointer
            } else {
                mouse::Interaction::Text
            }
        } else {
            mouse::Interaction::None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn url_detection_and_launch_share_the_same_allowlist() {
        let raw = "😀 Visit https://example.com/path?x=1, then www.rust-lang.org.";
        let matches = links(raw);
        assert_eq!(matches.len(), 2);
        assert_eq!(&raw[matches[0].0.clone()], "https://example.com/path?x=1");
        assert_eq!(matches[1].1, "https://www.rust-lang.org/");
        for unsafe_link in [
            "file:///C:/Windows",
            "javascript:alert(0)",
            "https://example.com@elsewhere.com",
        ] {
            assert!(web_url(unsafe_link).is_none());
        }
    }
}
