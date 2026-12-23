//! Iced buttons delegate focus to their contents. Give enabled actions their own
//! tab stop, and restrict traversal to the top dialog in the initiating window.
use super::{Msg, View};
use iced::{
    Border, Color, Event, Length, Padding, Rectangle, Renderer, Size, Task, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
        widget::{
            self, Operation, Tree,
            operation::{self, Focusable},
            tree,
        },
    },
    keyboard::{self, Key, key::Named},
    widget::{Button, button as styles},
    window::Id,
};
pub fn traverse(id: Id, back: bool) -> Task<Msg> {
    let scope = widget::Id::from(format!("active-{id:?}"));
    if back {
        widget::operate(operation::scope(
            scope,
            operation::focusable::focus_previous(),
        ))
    } else {
        widget::operate(operation::scope(scope, operation::focusable::focus_next()))
    }
}
pub(super) fn layer<'a>(id: Id, content: View<'a>, active: bool) -> View<'a> {
    iced::Element::new(Control {
        child: content,
        kind: Kind::Layer(active.then(|| widget::Id::from(format!("active-{id:?}")))),
    })
}
/// Viewer surfaces are outside the timeline, so capture their window coordinates here.
pub(super) fn viewer(id: Id, child: View<'_>) -> View<'_> {
    iced::Element::new(Control {
        child,
        kind: Kind::Viewer(id),
    })
}
/// Wrap a message row so Tab can stop on it. Enter or Space publishes `action`;
/// [`locate`] reports the row's key when it, or a control inside it, has focus.
pub(super) fn row<'a>(content: impl Into<View<'a>>, key: String, action: Msg) -> View<'a> {
    iced::Element::new(Control {
        child: content.into(),
        kind: Kind::Row(Box::new(action), key),
    })
}
/// Find the message row that holds keyboard focus in the active layer of `id`,
/// with a window-relative point for anchoring its context menu.
pub fn locate(id: Id) -> Task<(String, iced::Point)> {
    widget::operate(operation::scope(
        widget::Id::from(format!("active-{id:?}")),
        Locate::default(),
    ))
}
/// Row keys reach the operation through `custom`, so other operations ignore
/// them. Scroll translations accumulate per traversal level, because a
/// scrollable reports untranslated child bounds.
#[derive(Default)]
pub(super) struct Locate {
    offset: iced::Vector,
    scroll: Option<iced::Vector>,
    row: Option<(String, Rectangle)>,
    pending: Option<(String, Rectangle)>,
    found: Option<(String, iced::Point)>,
}
pub(super) struct RowKey(pub String);
impl Locate {
    fn anchor(&self, (key, b): &(String, Rectangle)) -> (String, iced::Point) {
        // Open beside the avatar and just below the row's top edge.
        let at = iced::Point::new(b.x + 48., b.y + 24.) - self.offset;
        (key.clone(), at)
    }
}
impl Operation<(String, iced::Point)> for Locate {
    fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation<(String, iced::Point)>)) {
        if self.found.is_some() {
            return;
        }
        let saved = (self.offset, self.row.clone());
        if let Some(t) = self.scroll.take() {
            self.offset += t;
        }
        if let Some(row) = self.pending.take() {
            self.row = Some(row);
        }
        f(self);
        (self.offset, self.row) = saved;
    }
    fn scrollable(
        &mut self,
        _: Option<&widget::Id>,
        _: Rectangle,
        _: Rectangle,
        translation: iced::Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        self.scroll = Some(translation);
    }
    fn custom(&mut self, _: Option<&widget::Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
        if let Some(RowKey(key)) = state.downcast_ref::<RowKey>() {
            self.pending = Some((key.clone(), bounds));
        }
    }
    fn focusable(&mut self, _: Option<&widget::Id>, _: Rectangle, state: &mut dyn Focusable) {
        if self.found.is_none() && state.is_focused() {
            let row = self.pending.as_ref().or(self.row.as_ref());
            self.found = row.map(|r| self.anchor(r));
        }
    }
    fn finish(&self) -> operation::Outcome<(String, iced::Point)> {
        self.found
            .clone()
            .map_or(operation::Outcome::None, operation::Outcome::Some)
    }
}
pub(super) struct KeyButton<'a> {
    inner: Button<'a, Msg>,
    action: Option<Msg>,
}
pub(super) fn button<'a>(content: impl Into<View<'a>>) -> KeyButton<'a> {
    KeyButton {
        inner: Button::new(content),
        action: None,
    }
}
impl<'a> KeyButton<'a> {
    pub fn padding(mut self, n: impl Into<Padding>) -> Self {
        self.inner = self.inner.padding(n);
        self
    }
    pub fn width(mut self, n: impl Into<Length>) -> Self {
        self.inner = self.inner.width(n);
        self
    }
    pub fn height(mut self, n: impl Into<Length>) -> Self {
        self.inner = self.inner.height(n);
        self
    }
    pub fn style(mut self, s: impl Fn(&Theme, styles::Status) -> styles::Style + 'a) -> Self {
        self.inner = self.inner.style(s);
        self
    }
    pub fn on_press(self, msg: Msg) -> Self {
        self.on_press_maybe(Some(msg))
    }
    pub fn on_press_maybe(mut self, msg: Option<Msg>) -> Self {
        self.action = msg.clone();
        self.inner = self.inner.on_press_maybe(msg);
        self
    }
}
impl<'a> From<KeyButton<'a>> for View<'a> {
    fn from(button: KeyButton<'a>) -> Self {
        let child = button.inner.into();
        if let Some(action) = button.action {
            Self::new(Control {
                child,
                kind: Kind::Button(Box::new(action)),
            })
        } else {
            child
        }
    }
}
#[derive(Default)]
pub(super) struct Focus(bool);
impl Focusable for Focus {
    fn is_focused(&self) -> bool {
        self.0
    }
    fn focus(&mut self) {
        self.0 = true
    }
    fn unfocus(&mut self) {
        self.0 = false
    }
}
/// When a list folds away, preserve keyboard position on its remaining button.
/// Pointer activation already clears focus, so it does not add a focus ring.
pub(super) fn disclosure(child: View<'_>, open: bool) -> View<'_> {
    iced::Element::new(Control {
        child,
        kind: Kind::Disclosure(open),
    })
}

fn has_focus(t: &Tree) -> bool {
    (t.tag == tree::Tag::of::<Focus>() && t.state.downcast_ref::<Focus>().is_focused())
        || t.children.iter().any(has_focus)
}

fn first_button(t: &mut Tree) -> Option<&mut Focus> {
    if t.tag == tree::Tag::of::<Focus>() {
        return Some(t.state.downcast_mut::<Focus>());
    }
    t.children.iter_mut().find_map(first_button)
}
enum Kind {
    Viewer(Id),
    Disclosure(bool),
    Layer(Option<widget::Id>),
    Button(Box<Msg>),
    Row(Box<Msg>, String),
}
struct Control<'a> {
    child: View<'a>,
    kind: Kind,
}
impl Widget<Msg, Theme, Renderer> for Control<'_> {
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Focus>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Focus::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, t: &mut Tree) {
        let restore =
            matches!(self.kind, Kind::Disclosure(false)) && t.children.iter().any(has_focus);
        t.diff_children(std::slice::from_ref(&self.child));
        if restore && let Some(trigger) = t.children.iter_mut().find_map(first_button) {
            trigger.focus();
        }
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut t.children[0], r, limits)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        match &self.kind {
            Kind::Layer(_) | Kind::Disclosure(_) | Kind::Viewer(_) => {
                if let Kind::Layer(scope) = &self.kind {
                    op.container(scope.as_ref(), l.bounds());
                }
                op.traverse(&mut |op| {
                    self.child
                        .as_widget_mut()
                        .operate(&mut t.children[0], l, r, op)
                })
            }
            Kind::Button(_) => op.focusable(None, l.bounds(), t.state.downcast_mut::<Focus>()),
            Kind::Row(_, key) => {
                op.custom(None, l.bounds(), &mut RowKey(key.clone()));
                op.focusable(None, l.bounds(), t.state.downcast_mut::<Focus>());
                op.traverse(&mut |op| {
                    self.child
                        .as_widget_mut()
                        .operate(&mut t.children[0], l, r, op)
                })
            }
        }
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
        if matches!(self.kind, Kind::Layer(None))
            && matches!(e, Event::Keyboard(_) | Event::InputMethod(_))
        {
            return;
        }
        let focused = t.state.downcast_mut::<Focus>();
        if let Kind::Viewer(id) = self.kind
            && matches!(
                e,
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
            )
            && !shell.is_event_captured()
            && let Some(at) = cursor.position_over(l.bounds())
        {
            shell.capture_event();
            shell.publish(Msg::View(crate::viewer::Action::Menu(id, at)));
            return;
        }
        if let Kind::Button(action) = &self.kind
            && let Msg::Select(i) = action.as_ref()
            && !shell.is_event_captured()
        {
            let at = match e {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => cursor
                    .position_over(l.bounds())
                    .filter(|pt| vp.contains(*pt)),
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    repeat: false,
                    ..
                }) if focused.0
                    && (*key == Key::Named(Named::ContextMenu)
                        || (*key == Key::Named(Named::F10) && modifiers.shift())) =>
                {
                    Some(l.bounds().center())
                }
                _ => None,
            };
            if let Some(point) = at {
                shell.capture_event();
                shell.publish(Msg::Organize(crate::app::organization::Change::Menu(Some(
                    (*i, point),
                ))));
                return;
            }
        }
        if focused.0 {
            match e {
                Event::Mouse(mouse::Event::ButtonPressed(_)) | Event::Touch(_) => {
                    focused.unfocus();
                    shell.request_redraw()
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Enter | Named::Space),
                    repeat: false,
                    ..
                }) if !shell.is_event_captured() => {
                    if let Kind::Button(msg) | Kind::Row(msg, _) = &self.kind {
                        shell.capture_event();
                        shell.publish(*msg.clone());
                        return;
                    }
                }
                _ => {}
            }
        }
        self.child
            .as_widget_mut()
            .update(&mut t.children[0], e, l, cursor, r, clip, shell, vp)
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
        self.child
            .as_widget()
            .draw(&t.children[0], r, theme, style, l, cursor, vp);
        if t.state.downcast_ref::<Focus>().0 {
            r.fill_quad(
                renderer::Quad {
                    bounds: l.bounds(),
                    border: Border::default().rounded(6).width(2).color(ring(theme)),
                    ..Default::default()
                },
                Color::TRANSPARENT,
            )
        }
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.child
            .as_widget()
            .mouse_interaction(&t.children[0], l, cursor, vp, r)
    }
    fn overlay<'a>(
        &'a mut self,
        t: &'a mut Tree,
        l: Layout<'a>,
        r: &Renderer,
        vp: &Rectangle,
        translation: iced::Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Msg, Theme, Renderer>> {
        self.child
            .as_widget_mut()
            .overlay(&mut t.children[0], l, r, vp, translation)
    }
}
/// Keep the ring at 3:1 or better against every surface of its theme
/// (WCAG 1.4.11): #28A4F3 on the dark surfaces, #006EA9 on the light ones.
pub(super) fn ring(theme: &Theme) -> Color {
    if theme.extended_palette().is_dark {
        Color::from_rgb8(0x28, 0xa4, 0xf3)
    } else {
        Color::from_rgb8(0x00, 0x6e, 0xa9)
    }
}
pub fn anchor(id: Id, i: usize) -> Task<Msg> {
    bounds(format!("add-{id:?}")).map(move |r| Msg::Desk(super::Cmd::Anchor(id, i, r.position())))
}
/// Measure the trigger in window coordinates for keyboard and pointer activation.
pub fn bounds(key: impl Into<widget::Id>) -> Task<Rectangle> {
    struct Find(widget::Id, Option<Rectangle>);
    impl Operation<Rectangle> for Find {
        fn container(&mut self, id: Option<&widget::Id>, r: Rectangle) {
            if id == Some(&self.0) {
                self.1 = Some(r);
            }
        }
        fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation<Rectangle>)) {
            if self.1.is_none() {
                f(self);
            }
        }
        fn finish(&self) -> operation::Outcome<Rectangle> {
            self.1
                .map_or(operation::Outcome::None, operation::Outcome::Some)
        }
    }
    widget::operate(Find(key.into(), None))
}
#[cfg(test)]
mod tests {
    use super::*;
    use iced::{Point, Vector};
    #[test]
    fn collapsing_choices_returns_keyboard_focus_only_if_the_list_had_it() {
        let field = |open| {
            super::super::choices::selector(
                "Notify me",
                true,
                [(true, "All"), (false, "None")],
                open,
                Msg::Done,
                |_| Msg::Done,
                super::super::Colors::new(false),
            )
        };
        let expanded = field(true);
        let collapsed = field(false);
        let mut tree = Tree::new(&expanded);
        fn last_button(t: &mut Tree) -> Option<&mut Focus> {
            if t.tag == tree::Tag::of::<Focus>() {
                return Some(t.state.downcast_mut::<Focus>());
            }
            t.children.iter_mut().rev().find_map(last_button)
        }
        let content = &mut tree.children[0];
        last_button(content).unwrap().focus();
        assert!(!first_button(content).unwrap().is_focused());
        tree.diff(&collapsed);
        assert!(first_button(&mut tree.children[0]).unwrap().is_focused());
        let mut untouched = Tree::new(&expanded);
        untouched.diff(&collapsed);
        assert!(!has_focus(&untouched));
    }
    fn luminance(c: Color) -> f32 {
        let f = |v: f32| {
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
    }
    fn contrast(a: Color, b: Color) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    #[test]
    fn focus_ring_meets_non_text_contrast_on_every_surface() {
        for (dark, theme) in [(true, Theme::Dark), (false, Theme::Light)] {
            let p = super::super::Colors::new(dark);
            for surface in [p.base, p.side, p.field, p.active, p.rule] {
                let ratio = contrast(ring(&theme), surface);
                assert!(ratio >= 3., "{ratio:.2}:1 on {surface:?}, dark: {dark}");
            }
        }
    }
    struct Focused(bool);
    impl Focusable for Focused {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {}
        fn unfocus(&mut self) {}
    }
    struct Scroll;
    impl operation::Scrollable for Scroll {
        fn snap_to(&mut self, _: operation::scrollable::RelativeOffset<Option<f32>>) {}
        fn scroll_to(&mut self, _: operation::scrollable::AbsoluteOffset<Option<f32>>) {}
        fn scroll_by(
            &mut self,
            _: operation::scrollable::AbsoluteOffset,
            _: Rectangle,
            _: Rectangle,
        ) {
        }
    }
    type Op<'a> = &'a mut dyn Operation<(String, Point)>;
    fn row(op: Op<'_>, key: &str, y: f32, own: bool, child: bool) {
        let b = Rectangle::new(Point::new(10., y), Size::new(300., 60.));
        op.custom(None, b, &mut RowKey(key.into()));
        op.focusable(None, b, &mut Focused(own));
        op.traverse(&mut |op| {
            let tool = Rectangle::new(Point::new(260., y + 4.), Size::new(20., 20.));
            op.focusable(None, tool, &mut Focused(child));
        });
    }
    /// Mimic a timeline scrolled by 500px: two rows, where focus is on the
    /// second row itself or on a control inside it.
    fn locate_in(row_focused: bool, child_focused: bool) -> Option<(String, Point)> {
        let mut op = Locate::default();
        op.traverse(&mut |op| {
            // A sidebar control that is not focused and lies outside any row.
            op.focusable(None, Rectangle::default(), &mut Focused(false));
            let (b, content) = (Rectangle::default(), Rectangle::default());
            op.scrollable(None, b, content, Vector::new(0., 500.), &mut Scroll);
            op.traverse(&mut |op| {
                row(op, "a", 520., false, false);
                row(op, "b", 600., row_focused, child_focused);
            });
            // After the scrollable, offsets no longer apply.
            op.focusable(None, Rectangle::default(), &mut Focused(false));
        });
        match op.finish() {
            operation::Outcome::Some(found) => Some(found),
            _ => None,
        }
    }
    #[test]
    fn locate_reports_the_focused_row_in_window_coordinates() {
        let expected = Some(("b".to_string(), Point::new(58., 124.)));
        assert_eq!(locate_in(true, false), expected);
        assert_eq!(locate_in(false, true), expected);
        assert_eq!(locate_in(false, false), None);
    }
}
