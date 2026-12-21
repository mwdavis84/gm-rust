//! Adjust the bottom-anchored scroll state during layout, before the first
//! paint of a new message. Prepending a page must never start an animation.
use crate::app::Msg;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Operation, Tree, operation::Scrollable, tree},
    },
    widget::scrollable::AbsoluteOffset,
    window::Id,
};
use std::{cell::Cell, rc::Rc, time::Instant};
pub struct Thread<'a> {
    pub child: Element<'a, Msg>,
    pub id: Id,
    pub chat: usize,
    pub epoch: u64,
    pub tail: u64,
    pub pointers: crate::app::activity::Pointers,
    pub offsets: crate::app::activity::Offsets,
    pub restore: Option<f32>,
    pub return_offset: Option<Rc<Cell<f32>>>,
    pub jump: Option<(u64, Option<Rc<Cell<f32>>>)>,
}
#[derive(Default)]
struct State {
    key: Option<(u64, usize)>,
    max: f32,
    tail: u64,
    jump: u64,
    animation: Option<(Instant, f32, f32)>,
    reported: (bool, bool),
}
#[derive(Default)]
struct Scroll {
    set: Option<f32>,
    offset: f32,
    max: f32,
}
impl Operation for Scroll {
    fn traverse(&mut self, _: &mut dyn FnMut(&mut dyn Operation)) {}
    fn scrollable(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        self.max = (content.height - bounds.height).max(0.);
        self.offset = (self.max - translation.y).max(0.);
        if let Some(y) = self.set {
            self.offset = y.clamp(0., self.max);
            state.scroll_to(AbsoluteOffset {
                x: None,
                y: Some(self.offset),
            })
        }
    }
}
impl Thread<'_> {
    fn scroll(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, set: Option<f32>) -> Scroll {
        let mut op = Scroll {
            set,
            ..Default::default()
        };
        self.child
            .as_widget_mut()
            .operate(&mut t.children[0], l, r, &mut op);
        op
    }
}
fn step(start: Instant, from: f32, now: Instant) -> f32 {
    let t = (now.saturating_duration_since(start).as_secs_f32() / 0.28).min(1.);
    from * (1. - t).powi(3)
}
impl Widget<Msg, Theme, Renderer> for Thread<'_> {
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(std::slice::from_ref(&self.child))
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self
            .child
            .as_widget_mut()
            .layout(&mut t.children[0], r, limits);
        let l = Layout::new(&node);
        let op = self.scroll(t, l, r, None);
        let s = t.state.downcast_mut::<State>();
        let key = Some((self.epoch, self.chat));
        let scrolling_to_bottom = s.animation.is_some_and(|(_, _, target)| target == 0.);
        let mut set = None;
        if s.key != key {
            *s = State {
                key,
                ..State::default()
            };
            set = Some(
                self.offsets
                    .borrow()
                    .get(&(self.id, self.chat))
                    .copied()
                    .unwrap_or_default(),
            );
        } else if self.tail != s.tail && (op.max > s.max || scrolling_to_bottom) {
            // Sending can shrink the composer in the same layout that adds a row.
            // Anchor existing rows by the change in scroll range, including any
            // size correction when the confirmed message replaces the pending one.
            let delta = op.max - s.max;
            if let Some(saved) = &self.return_offset {
                saved.set((saved.get() + delta).clamp(0., op.max));
            }
            let from = (op.offset + delta).clamp(0., op.max);
            if op.offset <= 2. || scrolling_to_bottom {
                s.animation = Some((Instant::now(), from, 0.))
            }
            set = Some(from);
        }
        s.max = op.max;
        s.tail = self.tail;
        if let Some((serial, to)) = &self.jump
            && s.jump != *serial
        {
            s.jump = *serial;
            // Even a jump inside a short conversation must report its settled position.
            s.reported = (true, true);
            if let Some(offset) = self.restore {
                s.animation = None;
                set = Some(offset);
            } else if let Some(distance) = to {
                let target = (distance.get() - node.size().height * 0.8).clamp(0., op.max);
                s.animation = Some((Instant::now(), op.offset, target));
            } else {
                s.animation = Some((Instant::now(), set.unwrap_or(op.offset), 0.));
            }
        }
        if set.is_some() {
            self.scroll(t, l, r, set);
        }
        node
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.child
            .as_widget_mut()
            .operate(&mut t.children[0], l, r, op)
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
        if let Some(pt) = cursor.position() {
            self.pointers.borrow_mut().insert(self.id, (pt, *vp));
        } else {
            // A keyboard-opened menu also needs the viewport before the first mouse move.
            self.pointers.borrow_mut().entry(self.id).or_default().1 = *vp;
        }
        let s = t.state.downcast_mut::<State>();
        if cursor.is_over(l.bounds())
            && matches!(
                e,
                Event::Mouse(mouse::Event::WheelScrolled { .. } | mouse::Event::ButtonPressed(_))
                    | Event::Touch(_)
            )
        {
            s.animation = None;
        }
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = e
            && let Some((start, from, target)) = s.animation
        {
            let y = step(start, from - target, *now);
            if y.abs() < 0.5 {
                s.animation = None
            } else {
                shell.request_redraw()
            }
            self.scroll(
                t,
                l,
                r,
                Some(if y.abs() < 0.5 { target } else { target + y }),
            );
        }
        self.child
            .as_widget_mut()
            .update(&mut t.children[0], e, l, cursor, r, clip, shell, vp);
        let op = self.scroll(t, l, r, None);
        let s = t.state.downcast_mut::<State>();
        self.offsets
            .borrow_mut()
            .insert((self.id, self.chat), op.offset);
        let next = (
            op.offset > 2.,
            s.animation.is_some_and(|(_, _, target)| target == 0.),
        );
        if next != s.reported && (s.animation.is_none() || next.0) {
            s.reported = next;
            shell.publish(Msg::Scrolled(self.id, self.chat, next.0, next.1));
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
        self.child
            .as_widget()
            .draw(&t.children[0], r, theme, style, l, cursor, vp)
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
}
// Translate the already-sized pane so the message list never reflows during navigation.
struct Slide<'a> {
    child: Element<'a, Msg>,
    offset: f32,
}
pub fn slide(child: Element<'_, Msg>, offset: f32) -> Element<'_, Msg> {
    Element::new(Slide { child, offset })
}
impl Widget<Msg, Theme, Renderer> for Slide<'_> {
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Slide<'static>>()
    }
    fn state(&self) -> tree::State {
        tree::State::None
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(std::slice::from_ref(&self.child))
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let pane = self
            .child
            .as_widget_mut()
            .layout(&mut t.children[0], r, limits);
        let size = pane.size();
        layout::Node::with_children(
            size,
            vec![pane.move_to(iced::Point::new(size.width * self.offset, 0.))],
        )
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.child
            .as_widget_mut()
            .operate(&mut t.children[0], l.children().next().unwrap(), r, op)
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
        // A pane sliding in from the left extends underneath the sidebar.
        // Match the stack's visual clip when dispatching pointer input.
        let cursor = if self.offset < 0. && !cursor.is_over(l.bounds()) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.child.as_widget_mut().update(
            &mut t.children[0],
            e,
            l.children().next().unwrap(),
            cursor,
            r,
            clip,
            shell,
            vp,
        );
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
        self.child.as_widget().draw(
            &t.children[0],
            r,
            theme,
            style,
            l.children().next().unwrap(),
            cursor,
            vp,
        )
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        if self.offset < 0. && !cursor.is_over(l.bounds()) {
            return mouse::Interaction::None;
        }
        self.child.as_widget().mouse_interaction(
            &t.children[0],
            l.children().next().unwrap(),
            cursor,
            vp,
            r,
        )
    }
    fn overlay<'a>(
        &'a mut self,
        t: &'a mut Tree,
        l: Layout<'a>,
        r: &Renderer,
        vp: &Rectangle,
        translation: Vector,
    ) -> Option<iced::advanced::overlay::Element<'a, Msg, Theme, Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut t.children[0],
            l.children().next().unwrap(),
            r,
            vp,
            translation,
        )
    }
}
pub struct Pull<'a> {
    pub at_top: bool,
    pub child: Element<'a, Msg>,
}
#[derive(Default)]
struct Drag {
    start: Option<f32>,
    armed: bool,
}
impl Widget<Msg, Theme, Renderer> for Pull<'_> {
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Drag::default())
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
        self.child
            .as_widget_mut()
            .operate(&mut t.children[0], l, r, op)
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
        use iced::touch::Event as Touch;
        let d = t.state.downcast_mut::<Drag>();
        let b = l.bounds();
        let mut cursor = cursor;
        match e {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if self.at_top => {
                d.start = cursor
                    .position_over(b)
                    .filter(|p| p.x < b.x + b.width - 15.)
                    .map(|p| p.y)
            }
            Event::Touch(Touch::FingerPressed { position, .. })
                if self.at_top && b.contains(*position) =>
            {
                d.start = Some(position.y)
            }
            Event::Touch(Touch::FingerMoved { position, .. })
            | Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(start) = d.start {
                    let armed = position.y - start > 54. && self.at_top;
                    if armed != d.armed {
                        d.armed = armed;
                        shell.publish(Msg::Pull(armed))
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(Touch::FingerLifted { .. }) => {
                if d.armed {
                    shell.publish(Msg::Sync);
                    cursor = mouse::Cursor::Unavailable;
                }
                *d = Drag::default();
            }
            Event::Window(iced::window::Event::Unfocused)
            | Event::Touch(Touch::FingerLost { .. }) => {
                if d.armed {
                    shell.publish(Msg::Pull(false))
                }
                *d = Drag::default();
            }
            _ => {}
        }
        self.child
            .as_widget_mut()
            .update(&mut t.children[0], e, l, cursor, r, clip, shell, vp);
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
            .draw(&t.children[0], r, theme, style, l, cursor, vp)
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
}
