//! Scrollable supplies its translated viewport to draw and update. Realize
//! rows there so even a scrollbar thumb jump is painted in the same frame.
use crate::app::Msg;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Tree, tree},
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ops::Range,
};
type Row = Element<'static, Msg>;
// Main window and pop-out may render the same entry at two widths.
pub type Measure = Cell<[Option<(u32, bool, f32)>; 2]>;
type Measurement<'a> = Box<dyn Fn(usize) -> (&'a Measure, bool) + 'a>;
pub struct List<'a> {
    pub len: usize,
    pub seek: Option<(usize, std::rc::Rc<Cell<f32>>)>,
    pub fixed: Option<f32>,
    pub measure: Option<Measurement<'a>>,
    pub revision: u64,
    pub key: Box<dyn Fn(usize) -> u64 + 'a>,
    pub build: Box<dyn Fn(usize) -> Row + 'a>,
    pub prefetch: Option<Msg>,
    pub from_bottom: bool,
}
struct Item {
    key: u64,
    view: Row,
    tree: Tree,
    node: layout::Node,
}
impl Item {
    fn new(key: u64, mut view: Row, renderer: &Renderer, width: f32) -> Self {
        let mut tree = Tree::new(&view);
        let limits = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let node = view.as_widget_mut().layout(&mut tree, renderer, &limits);
        Self {
            key,
            view,
            tree,
            node,
        }
    }
}
#[derive(Default)]
struct State {
    width: f32,
    revision: u64,
    ends: Vec<f32>,
    visible: Cell<(usize, usize)>,
    items: RefCell<HashMap<usize, Item>>,
}
impl State {
    fn range(&self, top: f32, height: f32) -> Range<usize> {
        let first = self.ends.partition_point(|y| *y <= top);
        let end = self.ends.partition_point(|y| *y < top + height);
        first.saturating_sub(2)..(end + 3).min(self.ends.len())
    }
    fn offset(&self, i: usize) -> f32 {
        if i == 0 { 0. } else { self.ends[i - 1] }
    }
}
impl List<'_> {
    fn visit(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> Range<usize> {
        let state = tree.state.downcast_ref::<State>();
        let range = state.range(viewport.y - layout.bounds().y, viewport.height);
        let top = viewport.y - layout.bounds().y;
        state.visible.set((
            state.ends.partition_point(|y| *y <= top),
            (state.ends.partition_point(|y| *y < top + viewport.height) + 1).min(self.len),
        ));
        let mut slots = state.items.borrow_mut();
        slots.retain(|i, _| range.contains(i));
        for i in range.clone() {
            let key = (self.key)(i);
            if slots.get(&i).is_none_or(|s| s.key != key) {
                slots.insert(i, Item::new(key, (self.build)(i), renderer, state.width));
            }
        }
        range
    }
}
impl Widget<Msg, Theme, Renderer> for List<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let w = limits.max().width;
        if state.width != w || state.revision != self.revision || state.ends.len() != self.len {
            if state.width != w {
                state.items.get_mut().clear();
            }
            state.width = w;
            state.revision = self.revision;
            state.ends.clear();
            let mut total = 0.;
            for i in 0..self.len {
                total += self.fixed.unwrap_or_else(|| {
                    let (memo, day) = (self.measure.as_ref().unwrap())(i);
                    let cache = memo.get();
                    for (width, d, h) in cache.into_iter().flatten() {
                        if width == w.to_bits() && day == d {
                            return h;
                        }
                    }
                    // Iced's own text shaping and wrapping determine the exact extent.
                    let row = Item::new(0, (self.build)(i), renderer, w);
                    let h = row.node.size().height.ceil().max(1.);
                    memo.set([Some((w.to_bits(), day, h)), cache[0]]);
                    h
                });
                state.ends.push(total);
            }
        }
        if let Some((j, distance)) = &self.seek
            && *j < self.len
        {
            distance.set(state.offset(self.len) - state.offset(*j));
        }
        layout::Node::new(Size::new(w, state.ends.last().copied().unwrap_or_default()))
    }
    fn operate(
        &mut self,
        t: &mut Tree,
        l: Layout<'_>,
        r: &Renderer,
        op: &mut dyn iced::advanced::widget::Operation,
    ) {
        let state = t.state.downcast_ref::<State>();
        let b = l.bounds();
        let (start, end) = state.visible.get();
        let mut items = state.items.borrow_mut();
        for i in start..end.min(self.len) {
            if let Some(item) = items.get_mut(&i) {
                let layout =
                    Layout::with_offset(Vector::new(b.x, b.y + state.offset(i)), &item.node);
                item.view
                    .as_widget_mut()
                    .operate(&mut item.tree, layout, r, op);
            }
        }
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        if let Some(msg) = &self.prefetch
            && (if self.from_bottom {
                b.y + b.height - viewport.y - viewport.height
            } else {
                viewport.y - b.y
            }) <= viewport.height * 2.0
            && matches!(
                event,
                Event::Window(iced::window::Event::RedrawRequested(_))
            )
        {
            shell.publish(msg.clone());
        }
        let range = self.visit(tree, layout, viewport, renderer);
        let state = tree.state.downcast_ref::<State>();
        let mut items = state.items.borrow_mut();
        for i in range {
            let item = items.get_mut(&i).unwrap();
            let l = Layout::with_offset(Vector::new(b.x, b.y + state.offset(i)), &item.node);
            item.view.as_widget_mut().update(
                &mut item.tree,
                event,
                l,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let range = self.visit(tree, layout, viewport, renderer);
        let state = tree.state.downcast_ref::<State>();
        let items = state.items.borrow();
        for i in range {
            let item = &items[&i];
            let l = Layout::with_offset(Vector::new(b.x, b.y + state.offset(i)), &item.node);
            if l.bounds().intersects(viewport) {
                item.view
                    .as_widget()
                    .draw(&item.tree, renderer, theme, style, l, cursor, viewport);
            }
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let b = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let items = state.items.borrow();
        state
            .range(viewport.y - b.y, viewport.height)
            .filter_map(|i| {
                let item = items.get(&i)?;
                let l = Layout::with_offset(Vector::new(b.x, b.y + state.offset(i)), &item.node);
                Some(
                    item.view
                        .as_widget()
                        .mouse_interaction(&item.tree, l, cursor, viewport, renderer),
                )
            })
            .max()
            .unwrap_or_default()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thumb_jumps_retain_only_a_small_visible_range() {
        let state = State {
            ends: (1..=100_000).map(|i| 69. * i as f32).collect(),
            ..State::default()
        };
        for i in [0, 77_700, 99_990] {
            let range = state.range(i as f32 * 69., 500.);
            assert!(range.contains(&i));
            assert!(range.len() <= 14);
            assert!(range.end <= 100_000);
        }
    }
}
