use super::*;
use crate::app::picture::{Editor, Menu};
pub(super) use crate::app::picture::{Op, Target, msg};
use crate::photo::{Edit, Tool};
use iced::widget::column;
use iced::widget::{responsive, slider};

const STAR: &str = "M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1Z";
fn glyph(t: Tool) -> (&'static str, &'static str) {
    match t {
        Tool::Crop => ("Crop", "M6 2v16h16M2 6h16v16M9 15 21 3"),
        Tool::Pen => ("Draw", "M4 16 17 3l4 4-13 13H4ZM14 6l4 4"),
        Tool::Highlight => ("Highlight", "M4 14 16 2l6 6-12 12ZM6 16l-4 5h7M12 6l6 6"),
        Tool::Arrow => ("Arrow", "M4 20 20 4M9 4h11v11"),
        Tool::Box => ("Rectangle", "M3 5h18v14H3Z"),
        Tool::Oval => ("Oval", "M22 12a10 7 0 1 1-20 0 10 7 0 1 1 20 0"),
        Tool::Text => ("Text", "M4 8V4h16v4M12 4v16M8 20h8"),
        Tool::Sticker => (
            "Sticker",
            "M21 14V7a4 4 0 0 0-4-4H7a4 4 0 0 0-4 4v10a4 4 0 0 0 4 4h7ZM14 21v-7h7M8 9v1m6-1v1M8 14q2 2 3 1",
        ),
        Tool::Blur => (
            "Blur",
            "M12 2Q5 10 5 14a7 7 0 0 0 14 0Q19 10 12 2ZM9 14q0 3 3 3",
        ),
        Tool::Redact => ("Redact", "M3 4h12M3 9h18v6H3ZM3 12h18M3 20h10"),
    }
}

fn mode(path: &str, name: &'static str, active: bool, op: Op, p: Colors) -> View<'static> {
    let ink = if active { p.blue } else { p.ink };
    tooltip(
        button(
            column![
                icon(path, ink, 20., false),
                container(space())
                    .width(20)
                    .height(2)
                    .style(panel(if active { ink } else { Color::TRANSPARENT }, 1.))
            ]
            .spacing(3),
        )
        .padding([5, 5])
        .style(flat(
            if active { p.active } else { Color::TRANSPARENT },
            p.field,
            6.,
        ))
        .on_press(msg(op)),
        container(text(name).size(13).color(p.ink))
            .padding(7)
            .style(panel(p.field, 6.)),
        tooltip::Position::FollowCursor,
    )
    .gap(8)
    .into()
}
impl App {
    pub(super) fn photo_editor<'a>(&'a self, e: &'a Editor, p: Colors) -> View<'a> {
        let preview_status = e.output.as_ref().and_then(|out| match &out.media {
            Media::Encoded(k, _) => self.pool.status(k),
            _ => None,
        });
        let can_apply = !e.busy
            && e.output.is_some()
            && e.error.is_empty()
            && !e.original
            && preview_status.is_none();
        let header = row![
            action("Cancel", msg(Op::Cancel), p),
            space().width(Fill),
            action(
                if e.original {
                    "Resume editing"
                } else {
                    "Original"
                },
                msg(Op::Compare),
                p
            ),
            tool("M9 5 3 11l6 6M4 11h10q7 0 7 8", "Undo", msg(Op::Undo), p),
            container(manage::primary(
                "Apply",
                can_apply.then(|| msg(Op::Apply)),
                p,
                false
            ))
            .width(80)
        ]
        .align_y(Center)
        .spacing(5);
        let mut tools =
            row![]
                .align_y(Center)
                .spacing(if self.desktop.narrow || e.window != self.main {
                    2
                } else {
                    7
                });
        for t in Tool::ALL {
            if matches!(t, Tool::Pen | Tool::Text | Tool::Blur) {
                tools = tools.push(
                    container(space())
                        .height(20)
                        .width(1)
                        .style(panel(p.muted.scale_alpha(0.6), 0.)),
                );
            }
            let (name, path) = glyph(t);
            tools = tools.push(mode(path, name, t == e.tool, Op::Tool(t), p));
        }
        let mut options = column![].spacing(10);
        let hint = match e.tool {
            Tool::Crop => {
                options = options
                    .push(choices::selector(
                        "Aspect ratio",
                        e.aspect,
                        [
                            (None, "Free"),
                            (Some(1.), "Square"),
                            (Some(4. / 3.), "4:3"),
                            (Some(16. / 9.), "16:9"),
                            (Some(9. / 16.), "9:16"),
                        ],
                        e.menu == Some(Menu::Aspect),
                        msg(Op::Menu(Menu::Aspect)),
                        |v| msg(Op::Aspect(v)),
                        p,
                    ))
                    .push(
                        row![
                            tool(
                                "M3 10a9 9 0 1 1 4 10M3 4v6h6",
                                "Rotate 90°",
                                msg(Op::Change(Edit::Rotate)),
                                p
                            ),
                            tool(
                                "M12 2v20M9 5 2 19h7ZM15 5l7 14h-7Z",
                                "Flip horizontally",
                                msg(Op::Change(Edit::Flip)),
                                p
                            ),
                            space().width(Fill),
                            action(
                                &format!("Straighten {}°", e.angle),
                                msg(Op::Change(Edit::Straighten(e.angle))),
                                p
                            )
                        ]
                        .align_y(Center),
                    )
                    .push(slider(-15..=15, i32::from(e.angle), |v| {
                        msg(Op::Angle(v as i8))
                    }));
                "Drag across the area to keep."
            }
            Tool::Blur => "Drag to blur. Use Redact to hide private details completely.",
            Tool::Redact => {
                "Drag to cover with solid black. The exported copy contains no original layer."
            }
            t => {
                if t == Tool::Text {
                    options = options.push(
                        text_input("Enter text", &e.label)
                            .on_input(|s| msg(Op::Label(s)))
                            .style(manage::field_style(p))
                            .width(160)
                            .size(14)
                            .padding(6),
                    );
                }
                use crate::photo::Sticker;
                if t == Tool::Sticker {
                    let mut stamps = row![].spacing(10);
                    for (s, name, path) in [
                        (
                            Sticker::Crab,
                            "Crab",
                            "M6 11Q12 8 18 11L17 17Q12 20 7 17ZM6 12 2 8V4l3 3 3-2-2 5M18 12l4-4V4l-3 3-3-2 2 5M6 14l-4 3m5 0-3 4m14-7 4 3m-5 0 3 4",
                        ),
                        (Sticker::Star, "Star", STAR),
                        (Sticker::Heart, "Heart", HEART),
                    ] {
                        stamps = stamps.push(mode(path, name, e.sticker == s, Op::Stamp(s), p));
                    }
                    options = options.push(stamps);
                }
                if t != Tool::Sticker || e.sticker != Sticker::Crab {
                    let mut colors = row![].spacing(8);
                    for color in [0xff653c, 0xffca28, 0x009ee8, 0x20c98c, 0xffffff, 0x101216] {
                        colors = colors.push(
                            button(
                                container(
                                    text(if e.color == color { "✓" } else { "" })
                                        .size(15)
                                        .color(if color == 0x101216 {
                                            Color::WHITE
                                        } else {
                                            Color::BLACK
                                        }),
                                )
                                .center(25),
                            )
                            .style(flat(rgb(color), rgb(color), 14.))
                            .on_press(msg(Op::Color(color)))
                            .padding(0),
                        );
                    }
                    options = options.push(colors.wrap());
                }
                options = options.push(
                    row![
                        text("Size").color(p.muted).size(13),
                        slider(1..=15, e.size, |n| msg(Op::Size(n))).width(Fill)
                    ]
                    .spacing(8)
                    .align_y(Center),
                );
                match t {
                    Tool::Sticker => "Click to place the selected sticker.",
                    Tool::Text => "Type a caption, then click to place it.",
                    _ => "Drag on the photo to draw.",
                }
            }
        };
        let stage = responsive(move |size| {
            let Some(out) = &e.output else {
                return container(text("Photo editor").color(p.muted))
                    .center(Fill)
                    .into();
            };
            let Media::Encoded(key, bytes) = &out.media else {
                unreachable!()
            };
            if e.original {
                return self.pool.view(
                    e.source_key.clone(),
                    Some(e.source.clone()),
                    size.width,
                    size.height,
                    false,
                );
            }
            let scale = (size.width / out.width as f32).min(size.height / out.height as f32);
            let w = out.width as f32 * scale;
            let h = out.height as f32 * scale;
            let mut preview = stack![
                self.pool
                    .view(key.clone(), Some(bytes.clone()), w, h, false)
            ];
            if let Some(mark) = &e.mark {
                preview = preview.push(
                    svg(svg::Handle::from_memory(
                        mark.svg(out.width, out.height).into_bytes(),
                    ))
                    .width(w)
                    .height(h),
                );
            }
            let area = mouse_area(preview)
                .on_move(move |pt| msg(Op::Move(pt.x / w, pt.y / h)))
                .on_press(msg(Op::Begin))
                .on_release(msg(Op::End))
                .on_exit(msg(Op::Exit))
                .interaction(iced::mouse::Interaction::Crosshair);
            container(area).center(Fill).into()
        });
        let mut info = format!("Source {:.1} KiB", e.source.len() as f64 / 1024.);
        if let Some(out) = &e.output
            && let Media::Encoded(_, bytes) = &out.media
        {
            info = format!(
                "{} × {}   ·   {:.1} KiB   ·   {}",
                out.width,
                out.height,
                bytes.len() as f64 / 1024.,
                if e.keep && e.edits.is_empty() {
                    "Original bytes"
                } else if out.animated {
                    "GIF without metadata"
                } else {
                    "Metadata removed"
                }
            );
        }
        let status = if e.busy {
            "Rendering…"
        } else if !e.error.is_empty() {
            &e.error
        } else if e.original {
            "Viewing original. Click Original to resume editing."
        } else if let Some(reason) = preview_status {
            reason
        } else {
            hint
        };
        let (name, path) = glyph(e.tool);
        let mut settings = column![
            choices::section(path, name, p),
            text(status).size(14).color(if e.error.is_empty() {
                p.ink
            } else {
                rgb(0xe46647)
            }),
            options,
            line(p),
            choices::section(PHOTO, "Output", p),
            text(info).size(13).color(p.muted)
        ]
        .spacing(12);
        if let Some(out) = &e.output {
            let longest = out.width.max(out.height);
            let sizes = std::iter::once(longest)
                .chain([2048, 1280, 640].into_iter().filter(|&n| n < longest))
                .map(|n| (n, format!("{n} px")));
            if longest > 640 || e.edits.iter().any(|edit| matches!(edit, Edit::Resize(_))) {
                settings = settings.push(choices::selector(
                    "Longest edge",
                    longest,
                    sizes,
                    e.menu == Some(Menu::Resize),
                    msg(Op::Menu(Menu::Resize)),
                    |n| {
                        msg(if n == longest {
                            Op::Menu(Menu::Resize)
                        } else {
                            Op::Change(Edit::Resize(n))
                        })
                    },
                    p,
                ));
            }
        }
        if e.edits.is_empty() {
            settings = settings.push(choices::check("Remove metadata", !e.keep, msg(Op::Keep), p));
        }
        let controls = scrollable(
            container(settings.width(Fill))
                .padding(iced::Padding::new(12.).right(22))
                .style(panel(p.side, 10.)),
        )
        .direction(rail_direction())
        .style(rail_style);
        let stage = container(stage)
            .width(Fill)
            .height(Fill)
            .padding(6)
            .style(panel(p.field, 10.));
        let workspace: View<'a> = if e.original {
            stage.into()
        } else if self.desktop.narrow || e.window != self.main {
            column![stage, container(controls).width(Fill).max_height(160)]
                .spacing(8)
                .into()
        } else {
            row![stage, container(controls).width(254).height(Fill)]
                .spacing(14)
                .into()
        };
        let mut content = column![header].align_x(Center).spacing(10);
        if !e.original {
            content = content.push(tools.wrap());
        }
        let content = content.push(workspace);
        container(content)
            .padding(14)
            .width(Fill)
            .height(Fill)
            .style(panel(p.base, 0.))
            .into()
    }
}
