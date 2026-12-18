//! A single, full-duration timeline. Moving either grip never changes the time
//! scale or the position of the other grip.
use super::{Msg, View, tab::Focus};
use crate::app::uploads::{Grip, Op};
use iced::{
    Border, Color, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
        widget::{Operation, Tree, operation::Focusable, tree},
    },
    keyboard::{self, Key, key::Named},
    touch,
};

const HANDLE: f32 = 17.;
const PARTS: [Grip; 3] = [Grip::Start, Grip::Playhead, Grip::End];
struct Track {
    duration: u64,
    positions: [u64; 3],
    accent: Color,
}
pub(super) fn view(cut: &crate::export::Cut, ms: u64, accent: Color) -> View<'static> {
    View::new(Track {
        duration: cut.duration,
        positions: [cut.start, ms.clamp(cut.start, cut.end), cut.end],
        accent,
    })
}

#[derive(Default)]
struct State {
    drag: Option<(Grip, f32, Option<touch::Finger>)>,
    focus: [Focus; 3],
}
impl Track {
    fn at(&self, part: Grip) -> u64 {
        self.positions[part as usize]
    }
    fn span(b: Rectangle) -> f32 {
        (b.width - 2. * HANDLE).max(1.)
    }
    fn x(&self, b: Rectangle, part: Grip) -> f32 {
        b.x + HANDLE + Self::span(b) * (self.at(part) as f64 / self.duration as f64) as f32
    }
    fn time(&self, b: Rectangle, x: f32) -> u64 {
        (f64::from(((x - b.x - HANDLE) / Self::span(b)).clamp(0., 1.)) * self.duration as f64)
            .round() as u64
    }
    fn hit(&self, b: Rectangle, x: f32) -> Grip {
        let left = self.x(b, Grip::Start);
        let right = self.x(b, Grip::End);
        let pad = ((right - left) / 3.).min(5.);
        if x <= left + pad {
            Grip::Start
        } else if x >= right - pad {
            Grip::End
        } else {
            Grip::Playhead
        }
    }
    fn press(
        &self,
        b: Rectangle,
        x: f32,
        finger: Option<touch::Finger>,
        state: &mut State,
    ) -> (Grip, u64) {
        let part = self.hit(b, x);
        let dx = x - self.x(b, part);
        // Preserve the grab point across drags, even at the outer ends.
        let offset = if part != Grip::Playhead && dx.abs() <= HANDLE + 4. {
            dx
        } else {
            0.
        };
        state.drag = Some((part, offset, finger));
        state.focus[part as usize].focus();
        (
            part,
            if offset == 0. {
                self.time(b, x)
            } else {
                self.at(part)
            },
        )
    }
}
impl Widget<Msg, Theme, Renderer> for Track {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(48.))
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, 48., Size::ZERO))
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, _: &Renderer, op: &mut dyn Operation) {
        for focus in &mut t.state.downcast_mut::<State>().focus {
            op.focusable(None, l.bounds(), focus);
        }
    }
    fn update(
        &mut self,
        t: &mut Tree,
        e: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _: &Rectangle,
    ) {
        use touch::Event as Touch;
        let s = t.state.downcast_mut::<State>();
        let b = l.bounds();
        if matches!(
            e,
            Event::Mouse(mouse::Event::ButtonPressed(_))
                | Event::Touch(Touch::FingerPressed { .. })
        ) {
            for f in &mut s.focus {
                f.unfocus();
            }
        }
        let change = match e {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                cursor.position_over(b).map(|p| self.press(b, p.x, None, s))
            }
            Event::Touch(Touch::FingerPressed { id, position })
                if b.contains(*position) && s.drag.is_none() =>
            {
                Some(self.press(b, position.x, Some(*id), s))
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                s.drag.and_then(|(part, offset, finger)| {
                    finger
                        .is_none()
                        .then(|| (part, self.time(b, position.x - offset)))
                })
            }
            Event::Touch(Touch::FingerMoved { id, position }) => {
                s.drag.and_then(|(part, offset, finger)| {
                    (finger == Some(*id)).then(|| (part, self.time(b, position.x - offset)))
                })
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Window(iced::window::Event::Unfocused) => {
                s.drag = None;
                None
            }
            Event::Touch(Touch::FingerLifted { id, .. } | Touch::FingerLost { id, .. })
                if s.drag.is_some_and(|(_, _, f)| f == Some(*id)) =>
            {
                s.drag = None;
                None
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Named(key),
                modifiers,
                ..
            }) => {
                let Some(index) = s.focus.iter().position(Focusable::is_focused) else {
                    return;
                };
                let part = PARTS[index];
                let step = if modifiers.shift() { 1000 } else { 100 };
                let time = match key {
                    Named::ArrowLeft => self.at(part).saturating_sub(step),
                    Named::ArrowRight => self.at(part).saturating_add(step).min(self.duration),
                    Named::Home => 0,
                    Named::End => self.duration,
                    _ => return,
                };
                Some((part, time))
            }
            _ => None,
        };
        if let Some((part, ms)) = change {
            shell.capture_event();
            shell.publish(Msg::Review(Op::Scrub(part, ms)));
        }
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        _: &Theme,
        _: &renderer::Style,
        l: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let s = t.state.downcast_ref::<State>();
        let b = l.bounds();
        let left = self.x(b, Grip::Start);
        let right = self.x(b, Grip::End);
        let head = self.x(b, Grip::Playhead);
        let mut bar = |x: f32, width: f32, height: f32, rad: f32, color: Color| {
            r.fill_quad(
                renderer::Quad {
                    bounds: Rectangle {
                        x,
                        y: b.center_y() - height / 2.,
                        width: width.max(0.),
                        height,
                    },
                    border: Border::default().rounded(rad),
                    ..Default::default()
                },
                color,
            );
        };
        bar(b.x, b.width, 6., 3., Color::from_rgb8(74, 81, 92));
        bar(left, right - left, 8., 0., self.accent.scale_alpha(0.55));
        bar(left, head - left, 8., 0., self.accent);
        for (part, x) in [(Grip::Start, left - HANDLE), (Grip::End, right)] {
            let active = s.focus[part as usize].is_focused();
            bar(
                x,
                HANDLE,
                38.,
                5.,
                if active { Color::WHITE } else { self.accent },
            );
            let ink = Color::from_rgb8(10, 38, 54);
            for dx in [-1.7, 1.7] {
                bar(x + HANDLE / 2. + dx - 0.8, 1.6, 16., 0.8, ink);
            }
        }
        let focus = s.focus[Grip::Playhead as usize].is_focused();
        bar(
            head - 2.5,
            5.,
            if focus { 36. } else { 24. },
            2.5,
            Color::WHITE,
        );
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        c: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if t.state.downcast_ref::<State>().drag.is_some() {
            return mouse::Interaction::Grabbing;
        }
        match c.position_over(l.bounds()) {
            Some(p) if self.hit(l.bounds(), p.x) == Grip::Playhead => mouse::Interaction::Pointer,
            Some(_) => mouse::Interaction::ResizingHorizontally,
            _ => mouse::Interaction::default(),
        }
    }
}
#[test]
fn handles_keep_their_grab_offset_and_full_time_scale() {
    let b = Rectangle {
        x: 15.,
        y: 0.,
        width: 534.,
        height: 48.,
    };
    let mut t = Track {
        duration: 10000,
        positions: [1000, 5000, 9000],
        accent: Color::WHITE,
    };
    let end = t.x(b, Grip::End);
    let x = t.x(b, Grip::Start) - 12.;
    let mut state = State::default();
    assert!(matches!(
        t.press(b, x, None, &mut state),
        (Grip::Start, 1000)
    ));
    let (_, offset, _) = state.drag.unwrap();
    t.positions[0] = t.time(b, x + 50. - offset);
    assert_eq!(t.positions[0], 2000);
    assert_eq!(t.x(b, Grip::End), end);
    assert!(matches!(t.hit(b, end + 5.), Grip::End));
    assert!(matches!(t.hit(b, b.center_x()), Grip::Playhead));
    assert_eq!(t.time(b, -100.), 0);
    assert_eq!(t.time(b, 1000.), 10000);
}
