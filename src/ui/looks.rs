use super::*;
use crate::app::appearance::{Backdrop, Dialog, Op, Options, Surface, msg};
use iced::widget::{column, responsive, slider};

fn accent(n: u8, dark: bool) -> Color {
    let (light, night) = match n {
        1 => (0x6332ac, 0xd3b5ff),
        2 => (0x00604f, 0x65e6c1),
        3 => (0x993042, 0xffafbd),
        _ => (0x00528a, 0x8ed4ff),
    };
    rgb(if dark { night } else { light })
}
fn label(name: &str, p: Colors) -> View<'static> {
    text(name.to_owned())
        .font(font(true))
        .color(p.ink)
        .size(15)
        .into()
}
fn adjustment(name: &str, value: u8, op: fn(u8) -> Op, p: Colors) -> View<'static> {
    let value = value.min(100);
    row![
        text(name.to_owned()).size(14).color(p.ink).width(72),
        action("−", msg(op(value.saturating_sub(10))), p),
        slider(0..=100, value, move |n| msg(op(n))),
        action("+", msg(op((value + 10).min(100))), p)
    ]
    .align_y(Center)
    .into()
}
fn crop(w: u32, h: u32, size: iced::Size, position: u8) -> iced::Rectangle<u32> {
    let factor = (size.width.max(1.) / w as f32).max(size.height.max(1.) / h as f32);
    let width = ((size.width / factor).round() as u32).clamp(1, w);
    let height = ((size.height / factor).round() as u32).clamp(1, h);
    let pos = u32::from(position.min(100));
    iced::Rectangle {
        x: (w - width) * pos / 100,
        y: (h - height) * pos / 100,
        width,
        height,
    }
}
impl App {
    pub(super) fn palette(&self) -> Colors {
        let mut p = Colors::new(self.dark);
        p.blue = accent(self.look.accent, self.dark);
        if self.look.contrast {
            let (bg, fg) = if self.dark {
                (Color::BLACK, Color::WHITE)
            } else {
                (Color::WHITE, Color::BLACK)
            };
            p.base = bg;
            p.ink = fg;
            p.side = bg;
            p.muted = fg;
            p.rule = fg.scale_alpha(0.65);
            p.field = if self.dark {
                rgb(0x151515)
            } else {
                rgb(0xf4f4f4)
            };
        }
        p
    }
    pub(super) fn over_background(&self, mut p: Colors) -> Colors {
        if !self.look.contrast {
            p.muted = if self.dark {
                rgb(0xe6eaf0)
            } else {
                rgb(0x353b42)
            };
        }
        p
    }
    pub(super) fn wallpaper(&self, bg: &Backdrop, p: Colors) -> View<'static> {
        let cover: View<'static> = match &bg.surface {
            Surface::Photo(photo) => {
                let (w, h, pos) = (photo.width, photo.height, bg.position);
                let Some(handle) = photo.handle() else {
                    return space().width(Fill).height(Fill).into();
                };
                responsive(move |size| {
                    iced::widget::image(handle.clone())
                        .crop(crop(w, h, size, pos))
                        .content_fit(iced::ContentFit::Cover)
                        .width(Fill)
                        .height(Fill)
                        .into()
                })
                .into()
            }
            s => {
                let (a, b) = match s {
                    Surface::Sky => (0x309bd3, 0x309bd3),
                    Surface::Sage => (0x24b89b, 0x24b89b),
                    Surface::Rose => (0xe76588, 0xe76588),
                    Surface::Dusk => (0x9140ec, 0xff8062),
                    _ => (0x00c7a7, 0x1473e4),
                };
                let gradient = iced::gradient::Linear::new(iced::Radians(2.35))
                    .add_stop(0., rgb(a))
                    .add_stop(1., rgb(b));
                container(space())
                    .width(Fill)
                    .height(Fill)
                    .style(move |_| container::Style {
                        background: Some(gradient.into()),
                        ..Default::default()
                    })
                    .into()
            }
        };
        // Bound the brightest or darkest photograph behind message text.
        let strength = if self.look.contrast {
            0.05
        } else if self.dark && matches!(bg.surface, Surface::Photo(_)) {
            0.065
        } else if self.dark {
            0.12
        } else {
            0.18
        };
        let shade = p
            .base
            .scale_alpha(1. - strength * (1. - f32::from(bg.dim.min(100)) / 100.));
        stack![
            cover,
            container(space())
                .width(Fill)
                .height(Fill)
                .style(panel(shade, 0.))
        ]
        .into()
    }
    pub(super) fn appearance_card(&self, d: &Dialog, p: Colors) -> View<'static> {
        let o = self.look;
        use crate::app::appearance::Selector;
        let theme = choices::selector(
            "Theme",
            self.theme_override,
            [
                (None, "System"),
                (Some(false), "Light"),
                (Some(true), "Dark"),
            ],
            d.selector == Some(Selector::Theme),
            msg(Op::Menu(Selector::Theme)),
            |v| msg(Op::Theme(v)),
            p,
        );
        let scale = choices::selector(
            "Interface size",
            o.larger.min(3),
            (0..=3).map(|n| (n, format!("{}%", 100 + n * 10))),
            d.selector == Some(Selector::Size),
            msg(Op::Menu(Selector::Size)),
            |larger| msg(Op::Options(Options { larger, ..o })),
            p,
        );
        let mut colors = row![label("Accent", p), space().width(Fill)]
            .align_y(Center)
            .spacing(9);
        for n in 0..4 {
            let color = accent(n, self.dark);
            colors = colors.push(
                button(
                    container(text(if o.accent == n { "✓" } else { "" }).color(p.base)).center(30),
                )
                .style(flat(color, color, 16.))
                .padding(0)
                .on_press(msg(Op::Options(Options { accent: n, ..o }))),
            );
        }
        let mut body = column![
            theme,
            colors,
            line(p),
            scale,
            choices::switch(
                "High contrast",
                o.contrast,
                msg(Op::Options(Options {
                    contrast: !o.contrast,
                    ..o
                })),
                p
            ),
            choices::switch(
                "Compact spacing",
                o.compact,
                msg(Op::Options(Options {
                    compact: !o.compact,
                    ..o
                })),
                p
            )
        ]
        .spacing(10);
        if let Some(i) = d.chat
            && let Some(chat) = self.chats.get(i)
            && !chat.archived
        {
            let bg = self.backdrop(i);
            let mut choices = row![].spacing(6);
            for (name, s) in [
                ("Sky", Surface::Sky),
                ("Sage", Surface::Sage),
                ("Rose", Surface::Rose),
                ("Dusk", Surface::Dusk),
                ("Coast", Surface::Coast),
            ] {
                let active = bg.is_some_and(|b| {
                    std::mem::discriminant(&b.surface) == std::mem::discriminant(&s)
                });
                let swatch = self.wallpaper(&Backdrop::new(s.clone()), p);
                choices = choices.push(tooltip(
                    button(
                        container(stack![
                            swatch,
                            container(text(if active { "✓" } else { "" }).color(p.ink))
                                .center(Fill)
                        ])
                        .width(44)
                        .height(32),
                    )
                    .padding(3)
                    .style(flat(
                        if active { p.blue } else { Color::TRANSPARENT },
                        p.active,
                        5.,
                    ))
                    .on_press(msg(Op::Set(Some(s)))),
                    text(name).color(p.ink),
                    tooltip::Position::FollowCursor,
                ));
            }
            let sample = container(
                column![
                    text("Alex  ·  4:12 PM")
                        .color(self.over_background(p).muted)
                        .size(13),
                    text("See you at the trailhead!").size(16).color(p.ink)
                ]
                .spacing(5),
            )
            .padding(13)
            .width(Fill)
            .height(75);
            let preview: View<'static> = if let Some(bg) = bg {
                container(stack![self.wallpaper(bg, p), sample])
                    .height(75)
                    .width(Fill)
                    .into()
            } else {
                sample.style(panel(p.base, 8.)).into()
            };
            body = body
                .push(line(p))
                .push(line(p))
                .push(label(&format!("Background · {}", clip(&chat.name, 28)), p))
                .push(
                    text("Visible only here on this device.")
                        .color(p.muted)
                        .size(13),
                )
                .push(preview)
                .push(choices.wrap())
                .push(
                    row![
                        action(
                            if d.loading.is_some() {
                                "Loading…"
                            } else {
                                "Local photo"
                            },
                            msg(Op::Pick),
                            p
                        ),
                        space().width(Fill),
                        action("Reset background", msg(Op::Set(None)), p)
                    ]
                    .align_y(Center),
                );
            if let Some(bg) = bg {
                if matches!(bg.surface, Surface::Photo(_)) {
                    body = body.push(adjustment("Position", bg.position, Op::Position, p));
                }
                body = body.push(adjustment("Dimming", bg.dim, Op::Dim, p));
            }
            if !d.error.is_empty() {
                body = body.push(text(d.error.clone()).size(14).color(p.ink));
            }
        }
        let heading = row![
            text("Appearance").size(21).font(font(true)).color(p.ink),
            space().width(Fill),
            action("Done", msg(Op::Close), p)
        ]
        .align_y(Center);
        let card = container(
            column![
                heading,
                scrollable(container(body.width(Fill)).padding(iced::Padding::default().right(13)))
                    .style(rail_style)
            ]
            .spacing(12),
        )
        .padding(18)
        .width(Fill)
        .max_width(406)
        .max_height(670)
        .style(panel(p.side, 14.));
        opaque(
            mouse_area(
                container(opaque(card))
                    .padding(14)
                    .center(Fill)
                    .style(panel(Color::BLACK.scale_alpha(0.48), 0.)),
            )
            .on_press(msg(Op::Close)),
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn position_uses_only_the_overflowing_axis() {
        let size = iced::Size::new(300., 200.);
        let left = crop(800, 400, size, 0);
        let right = crop(800, 400, size, 100);
        assert_eq!(
            (left.x, right.x, right.width, right.height),
            (0, 200, 600, 400)
        );
        let bottom = crop(300, 500, size, 100);
        assert_eq!(
            (bottom.x, bottom.y, bottom.width, bottom.height),
            (0, 300, 300, 200)
        );
    }
    #[test]
    fn accents_contrast_with_selected_controls() {
        let brightness = |c: Color| {
            let [r, g, b, _] = c.into_linear();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        for dark in [false, true] {
            let p = Colors::new(dark);
            for n in 0..4 {
                let a = brightness(accent(n, dark));
                let b = brightness(p.active);
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
            }
        }
    }
}
