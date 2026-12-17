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
enum Kind {
    Layer(Option<widget::Id>),
    Button(Box<Msg>),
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
        t.diff_children(std::slice::from_ref(&self.child))
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut t.children[0], r, limits)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        match &self.kind {
            Kind::Layer(scope) => {
                op.container(scope.as_ref(), l.bounds());
                op.traverse(&mut |op| {
                    self.child
                        .as_widget_mut()
                        .operate(&mut t.children[0], l, r, op)
                })
            }
            Kind::Button(_) => op.focusable(None, l.bounds(), t.state.downcast_mut::<Focus>()),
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
                    if let Kind::Button(msg) = &self.kind {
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
                    border: Border::default()
                        .rounded(6)
                        .width(2)
                        .color(Color::from_rgb8(40, 164, 243)),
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
pub fn anchor(id: Id, i: usize) -> Task<Msg> {
    struct Find(widget::Id, Option<iced::Point>);
    impl Operation<iced::Point> for Find {
        fn container(&mut self, id: Option<&widget::Id>, r: Rectangle) {
            if id == Some(&self.0) {
                self.1 = Some(r.position());
            }
        }
        fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation<iced::Point>)) {
            if self.1.is_none() {
                f(self);
            }
        }
        fn finish(&self) -> operation::Outcome<iced::Point> {
            self.1
                .map_or(operation::Outcome::None, operation::Outcome::Some)
        }
    }
    widget::operate(Find(widget::Id::from(format!("add-{id:?}")), None))
        .map(move |pt| Msg::Desk(super::Cmd::Anchor(id, i, pt)))
}
