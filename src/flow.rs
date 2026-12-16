//! Layout, hit testing, and selection share the exact glyph positions painted by Iced.
use iced::{
    Color, Point, Rectangle, Renderer, Size,
    advanced::{
        Renderer as _, Text, renderer,
        text::{self, Paragraph, Renderer as _},
    },
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
pub type Para = <Renderer as text::Renderer>::Paragraph;
#[derive(Default)]
pub struct Flow {
    pub para: Para,
    starts: Vec<usize>,
    bytes: Vec<usize>,
}
impl Flow {
    pub fn shape(
        s: &str,
        w: f32,
        size: f32,
        h: f32,
        spans: &[text::Span<'_, (), iced::Font>],
    ) -> Self {
        let t = Text {
            content: s,
            bounds: Size::new(w.max(1.), f32::INFINITY),
            size: size.into(),
            line_height: text::LineHeight::Absolute(h.into()),
            font: crate::ui::font(false),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::WordOrGlyph,
        };
        let para = if spans.is_empty() {
            Para::with_text(t)
        } else {
            Para::with_spans(Text {
                content: spans,
                bounds: t.bounds,
                size: t.size,
                line_height: t.line_height,
                font: t.font,
                align_x: t.align_x,
                align_y: t.align_y,
                shaping: t.shaping,
                wrapping: t.wrapping,
            })
        };
        let starts = std::iter::once(0)
            .chain(s.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let bytes = s
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .chain([s.len()])
            .collect();
        Self {
            para,
            starts,
            bytes,
        }
    }
    pub fn byte(&self, g: usize) -> usize {
        self.bytes
            .get(g)
            .copied()
            .unwrap_or_else(|| *self.bytes.last().unwrap_or(&0))
    }
    pub fn hit(&self, p: Point) -> usize {
        let Some(c) = self.para.buffer().hit(p.x, p.y) else {
            return 0;
        };
        let absolute = self.starts.get(c.line).copied().unwrap_or_default() + c.index;
        self.bytes.partition_point(|b| *b < absolute)
    }
    pub fn caret(&self, g: usize) -> Point {
        let b = self.byte(g);
        let mut end = Point::ORIGIN;
        for run in self.para.buffer().layout_runs() {
            let start = self.starts.get(run.line_i).copied().unwrap_or_default();
            end = Point::new(run.line_w, run.line_top);
            for glyph in run.glyphs {
                if start + glyph.end > b {
                    return Point::new(
                        if glyph.level.is_rtl() {
                            glyph.x + glyph.w
                        } else {
                            glyph.x
                        },
                        run.line_top,
                    );
                }
            }
        }
        end
    }
    pub fn draw(
        &self,
        r: &mut Renderer,
        origin: Point,
        clip: Rectangle,
        ink: Color,
        selection: Range<usize>,
    ) {
        if !selection.is_empty() {
            let range = self.byte(selection.start)..self.byte(selection.end);
            for run in self.para.buffer().layout_runs() {
                let start = self.starts.get(run.line_i).copied().unwrap_or_default();
                for glyph in run.glyphs {
                    if start + glyph.end > range.start && start + glyph.start < range.end {
                        let b = Rectangle {
                            x: origin.x + glyph.x,
                            y: origin.y + run.line_top,
                            width: glyph.w,
                            height: run.line_height,
                        };
                        if let Some(bounds) = b.intersection(&clip) {
                            r.fill_quad(
                                renderer::Quad {
                                    bounds,
                                    ..Default::default()
                                },
                                Color::from_rgba(0.12, 0.56, 0.98, 0.39),
                            )
                        }
                    }
                }
            }
        }
        r.fill_paragraph(&self.para, origin, ink, clip)
    }
}
