use super::*;
use crate::{
    compose::{Display, Inline, SIZE},
    viewer::{Canvas, Viewer},
};
use iced::widget::column;
use iced::widget::responsive;
pub(super) const GALLERY: &str = "M2 7v13q0 2 2 2h14M6 3h16v15H6ZM6 14l5-5 4 4 2-2 5 5M17 7h.01";
const DOCUMENT: &str = "M6 2h8l5 5v15H5V2h1M14 2v6h5M9 12h6M9 16h5";
pub(super) const PLAY: &str = "M7 4v16l13-8Z";
const DOWNLOAD: &str = "M12 3v12m-5-5 5 5 5-5M4 16v5h16v-5";
const PLUS: &str = "M5 12h14M12 5v14";
const MINUS: &str = "M5 12h14";

pub(super) fn copy_menu(
    id: Id,
    at: iced::Point,
    source: crate::viewer::Source,
    p: Colors,
) -> View<'static> {
    responsive(move |size| {
        let item = inbox::menu_option(
            "M8 8h12v13H8zM16 5V3H4v13h1",
            source.label(),
            Msg::View(Action::Copy(id, source.clone())),
            p,
        );
        let menu = container(item)
            .width(152)
            .padding(6)
            .style(inbox::menu_style(p));
        let pinned = iced::widget::pin(opaque(menu))
            .x(at.x.min(size.width - 160.).max(8.))
            .y(at.y.min(size.height - 52.).max(8.));
        opaque(
            mouse_area(container(pinned).width(Fill).height(Fill))
                .on_press(Msg::HideMenu)
                .on_right_press(Msg::HideMenu),
        )
    })
    .into()
}

const PIN: &str =
    "M20 10c0 6-8 12-8 12S4 16 4 10a8 8 0 1 1 16 0ZM15 10a3 3 0 1 1-6 0 3 3 0 1 1 6 0";
pub(super) fn place_card(pin: &chat_service::Place, p: Colors) -> View<'static> {
    let map = format!(
        "https://www.openstreetmap.org/?mlat={}&mlon={}#map=16/{}/{}",
        pin.lat(),
        pin.lng(),
        pin.lat(),
        pin.lng()
    );
    container(
        column![
            map::preview(pin, 128),
            row![
                icon(PIN, p.blue, 25., false),
                column![
                    text(clip(pin.name(), 60))
                        .size(15)
                        .font(font(true))
                        .color(p.ink),
                    text(pin.coordinates()).size(13).color(p.muted)
                ]
                .width(Fill)
                .spacing(3)
            ]
            .spacing(9)
            .align_y(Center),
            row![
                action("Copy coordinates", Msg::Copy(pin.coordinates()), p),
                action("Open map ↗", Msg::Url(map), p)
            ]
            .wrap()
        ]
        .spacing(6),
    )
    .padding(10)
    .width(Fill)
    .max_width(330)
    .style(panel(p.field, 10.))
    .into()
}

impl App {
    pub(super) fn attachment_menu(
        &self,
        id: Id,
        i: usize,
        pt: iced::Point,
        t: f32,
        p: Colors,
    ) -> View<'static> {
        let option = |path: &str, name: &'static str, action: Msg| {
            button(
                row![
                    icon(path, p.blue, 20., false),
                    text(name).size(15).color(p.ink)
                ]
                .spacing(13)
                .align_y(Center),
            )
            .on_press(action)
            .style(flat(p.side, p.active, 8.))
            .width(Fill)
            .padding([10, 13])
        };
        let mut items = column![].spacing(2);
        if self.active.caps.images {
            items = items.push(option(PHOTO, "Photos and videos", Msg::Browse(i)));
            items = items.push(option(DOCUMENT, "File", Msg::Documents(i)));
            #[cfg(windows)]
            {
                items = items.push(option(
                    "M3 7h4l2-3h6l2 3h4v13H3ZM16 13a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
                    "Camera",
                    Msg::Camera(id, i),
                ));
            }
        }
        if self.active.service.supports_pins() && !self.chats[i].writing {
            items = items.push(option(PIN, "Location", Msg::Pin(pins::Op::Open(id, i))));
        }
        items = items.push(option(
            plans::CALENDAR,
            "Create event",
            plans::create(id, i, chat_service::Section::Calendar),
        ));
        if self.chats[i].group {
            items = items.push(option(
                plans::POLL,
                "Create poll",
                plans::create(id, i, chat_service::Section::Polls),
            ));
        }
        let popup = container(items)
            .width(216)
            .padding(6)
            .style(move |_| container::Style {
                background: Some(p.side.into()),
                border: Border::default().color(p.rule).rounded(12).width(1),
                shadow: iced::Shadow {
                    color: Color::BLACK.scale_alpha(0.24 * t),
                    offset: iced::Vector::new(0., 4.),
                    blur_radius: 18.,
                },
                ..Default::default()
            });
        let anchor = container(opaque(popup))
            .padding(iced::Padding::default().left(pt.x))
            .align_bottom((pt.y - 14. + (1. - t) * 18.).max(0.));
        opaque(
            mouse_area(container(anchor).width(Fill).height(Fill)).on_press(Msg::Desk(Cmd::Close)),
        )
    }
    fn editor(&self, id: Id, i: usize, c: &Chat, p: Colors) -> View<'static> {
        let display = Display::new(&c.draft);
        let images = display
            .icons
            .iter()
            .map(|(_, icon)| self.glyph(icon, SIZE, p))
            .collect();
        let submit = c.completion(id, i);
        let field = if id == self.main {
            "compose".to_owned()
        } else {
            format!("compose-{i}")
        };
        let input = text_input(
            if id == self.main && self.desktop.compact_header {
                "Message"
            } else {
                "Write a message"
            },
            &display.shown,
        )
        .id(field)
        .size(SIZE)
        .font(font(false))
        .style(input(p))
        .padding(4)
        .on_input(move |s| Msg::Draft(i, s))
        .on_submit(submit);
        Element::new(Inline {
            ink: p.ink,
            suggesting: c.query.is_some(),
            chat: i,
            can_paste: self.active.caps.images,
            blocked: self.layers.open(id)
                || self
                    .picker
                    .as_ref()
                    .is_some_and(|(window, _)| *window == id),
            input: input.into(),
            display,
            images,
            caret: c.caret.clone(),
        })
    }
    pub(super) fn compose_box(&self, id: Id, i: usize, c: &Chat, p: Colors) -> View<'static> {
        let mut above = column![].spacing(3);
        let mut panel_content = column![];
        if let Some(r) = &c.reply {
            panel_content = panel_content.push(
                row![
                    self.quote_card(r, p),
                    tool(CLOSE, "Cancel reply", Msg::Desk(Cmd::CancelReply(i)), p)
                ]
                .align_y(Center),
            );
        }
        if let Some(pin) = &c.pin {
            panel_content = panel_content.push(map::preview(pin, 96));
            panel_content = panel_content.push(
                row![
                    icon(PIN, p.blue, 20., false),
                    container(column![
                        text(clip(pin.name(), 32)).size(14).color(p.ink),
                        text(pin.coordinates()).size(12).color(p.muted)
                    ])
                    .width(Fill),
                    action("Edit", Msg::Pin(pins::Op::Open(id, i)), p),
                    tool(CLOSE, "Remove location", Msg::Pin(pins::Op::Remove(i)), p)
                ]
                .spacing(5)
                .align_y(Center),
            );
        }
        if c.loading_members && c.query.is_some() {
            above = above.push(text("Looking up members…").size(13).color(p.muted));
        }
        let choices = c.candidates();
        let selected = if c.suggestion < choices.len() {
            c.suggestion
        } else {
            0
        };
        if choices.len() > 4 {
            above = above.push(
                text(format!(
                    "{} of {} · ↑ ↓ to choose, Enter to mention",
                    selected + 1,
                    choices.len()
                ))
                .size(12)
                .color(p.muted),
            );
        }
        for (j, u) in choices
            .into_iter()
            .enumerate()
            .skip(selected / 4 * 4)
            .take(4)
        {
            let label = row![
                self.portrait(id, &u.name, 24., None, u.photo.as_deref()),
                text(if c.name_collision(u) {
                    format!("{} · {}", clip(&u.name, 22), u.id)
                } else {
                    clip(&u.name, 32)
                })
                .size(14)
                .font(font(true))
                .color(p.ink)
            ]
            .align_y(Center)
            .spacing(9);
            above = above.push(
                button(label)
                    .width(Fill)
                    .padding([4, 9])
                    .style(flat(
                        if j == selected { p.active } else { p.base },
                        p.field,
                        6.,
                    ))
                    .on_press(Msg::Mention(id, i, u.clone())),
            );
        }
        let mut tray = row![].spacing(8);
        for (j, m) in c.attachments.iter().enumerate() {
            let card = if matches!(m, Media::Clip(..) | Media::Video { .. }) {
                self.video_tile(id, i, m, p, 66., 66.)
            } else {
                clickable(
                    container(self.thumb(m, 64.))
                        .center(66)
                        .style(panel(p.base, 9.))
                        .into(),
                    if matches!(m, Media::File { .. }) {
                        Msg::SaveFile(i, m.clone())
                    } else {
                        Msg::View(Action::Show(id, m.clone()))
                    },
                )
            };
            let card: View<'static> = if let Media::File { name, .. } = m {
                tooltip(
                    card,
                    container(text(name.clone()).size(13).color(p.ink))
                        .padding(6)
                        .style(panel(p.field, 6.)),
                    tooltip::Position::Top,
                )
                .into()
            } else {
                card
            };
            let remove = button(container(icon(CLOSE, Color::WHITE, 13., false)).center(21))
                .style(flat(rgb(0x25292f), rgb(0xc44154), 13.))
                .padding(0)
                .on_press(Msg::Remove(i, j));
            let edit: View<'static> = if matches!(m, Media::Encoded(..)) {
                button(text("Edit").size(12).font(font(true)).color(Color::WHITE))
                    .padding([3, 7])
                    .style(flat(rgb(0x164970), rgb(0x007ab9), 6.))
                    .on_press(picture::msg(picture::Op::Open(
                        id,
                        picture::Target::Draft(i, j),
                    )))
                    .into()
            } else {
                space().width(0).into()
            };
            let mut order = row![].spacing(3);
            if j > 0 {
                order = order.push(tool(
                    "M15 6l-6 6 6 6",
                    "Move earlier",
                    Msg::Reorder(i, j, j - 1),
                    p,
                ));
            }
            if j + 1 < c.attachments.len() {
                order = order.push(tool(
                    "M9 6l6 6-6 6",
                    "Move later",
                    Msg::Reorder(i, j, j + 1),
                    p,
                ));
            }
            tray = tray.push(column![
                stack![
                    container(card).width(72).height(72).align_bottom(72),
                    container(remove).align_right(72),
                    container(edit).align_bottom(72)
                ],
                order
            ]);
        }
        if !c.reviews.is_empty() {
            tray = tray.push(action(
                "Review attachment",
                Msg::Review(crate::app::uploads::Op::Open(i)),
                p,
            ));
        }
        if c.preparing > 0 {
            tray = tray.push(text("Preparing…").size(13).color(p.muted));
        }
        let tray: View<'static> =
            if c.attachments.is_empty() && c.preparing == 0 && c.reviews.is_empty() {
                space().height(0).into()
            } else {
                scrollable(tray)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(5).scroller_width(4),
                    ))
                    .style(rail_style)
                    .width(Fill)
                    .height(if c.attachments.len() > 1 { 118 } else { 80 })
                    .into()
            };
        if !c.draft.is_empty() || !c.attachments.is_empty() {
            let mut info = row![].spacing(6).align_y(Center);
            if c.duplicate_draft() {
                info = info.push(text("Possible duplicate").size(13).color(p.ink));
            }
            above = above.push(
                info.push(space().width(Fill))
                    .push(delivery::remaining(&c.draft, p)),
            );
        }
        let ready = !c.writing
            && c.failure.is_none()
            && chat_service::message_len(&c.draft) <= chat_service::MESSAGE_LIMIT
            && !c.loading
            && c.preparing == 0
            && c.reviews.is_empty()
            && (c.pin.is_some() || !c.draft.trim().is_empty() || !c.attachments.is_empty());
        let mut controls = row![
            container(tool(PLUS, "Add to message", Msg::Desk(Cmd::Add(id, i)), p))
                .id(format!("add-{id:?}"))
        ]
        .spacing(7)
        .align_y(Center);
        controls = controls
            .push(self.editor(id, i, c, p))
            .push(tool(SMILE, "Emoji and PowerUps", Msg::Picker(id, None), p))
            .push(
                button(icon(SEND, Color::WHITE, 19., false))
                    .on_press_maybe(ready.then_some(Msg::Send(i)))
                    .padding(9)
                    .style(flat(
                        rgb(if ready { 0x007ab9 } else { 0x3886b5 }),
                        rgb(0x007dc1),
                        9.,
                    )),
            );
        panel_content = panel_content.push(tray).push(controls);
        column![
            container(above).width(Fill),
            container(panel_content)
                .padding(8)
                .style(panel(p.field, 12.))
        ]
        .into()
    }
    pub(super) fn thumb(&self, m: &Media, w: f32) -> View<'static> {
        match m {
            Media::Remote(u) => self.pool.view(
                self.active.service.image_key(u, Some(200)),
                None,
                w,
                w,
                false,
            ),
            Media::Encoded(key, data) => {
                self.pool.view(key.clone(), Some(data.clone()), w, w, false)
            }
            Media::Illustration(data) => svg(svg::Handle::from_memory(*data))
                .width(w)
                .height(w)
                .into(),
            Media::File { name, .. } => {
                let p = Colors::new(self.dark);
                container(
                    column![
                        icon(DOCUMENT, p.blue, 26., false),
                        text(clip(name, 9))
                            .size(11)
                            .color(p.ink)
                            .wrapping(text::Wrapping::None)
                    ]
                    .align_x(Center)
                    .spacing(4),
                )
                .center(w)
                .clip(true)
                .into()
            }
            Media::Clip(_, Some((key, data))) => {
                self.pool.view(key.clone(), Some(data.clone()), w, w, false)
            }
            Media::Clip(..) => container(icon(PLAY, Color::WHITE, 22., true))
                .center(w)
                .style(panel(rgb(0x272d39), 8.))
                .into(),
            Media::Video { preview, .. } => preview
                .as_ref()
                .map(|s| self.pool.view(s.clone(), None, w, w, false))
                .unwrap_or_else(|| space().width(w).height(w).into()),
        }
    }
    fn video_tile(&self, id: Id, i: usize, m: &Media, p: Colors, w: f32, h: f32) -> View<'static> {
        let poster = match m {
            Media::Video { preview, .. } => preview.as_ref(),
            _ => None,
        }
        .map(|s| self.pool.view(s.clone(), None, w, h, false))
        .unwrap_or_else(|| space().width(w).height(h).into());
        let poster = if let Media::Clip(_, Some((key, data))) = m {
            self.pool.view(key.clone(), Some(data.clone()), w, h, false)
        } else {
            poster
        };
        let compact = w <= 72.;
        let play = container(icon(
            PLAY,
            Color::WHITE,
            if compact { 16. } else { 22. },
            true,
        ))
        .center(if compact { 28. } else { 43. })
        .style(panel(Color::from_rgba(0., 0., 0., 0.72), 24.));
        let tile = stack![
            container(poster).style(panel(if compact { p.base } else { p.field }, 9.)),
            container(play)
                .width(Fill)
                .height(Fill)
                .align_x(Center)
                .align_y(Center)
        ];
        clickable(tile.into(), Msg::View(Action::Play(id, i, m.clone())))
    }
    pub(super) fn message_media(
        &self,
        id: Id,
        i: usize,
        m: &Media,
        e: &Entry,
        p: Colors,
    ) -> View<'static> {
        if let Media::File { name, size, .. } = m {
            return clickable(document(name, *size, p), Msg::SaveFile(i, m.clone()));
        }
        let tile = if matches!(m, Media::Video { .. } | Media::Clip(..)) {
            self.video_tile(id, i, m, p, 302., 170.)
        } else {
            clickable(
                self.picture(m, 302.),
                Msg::View(Action::Post(id, m.clone(), Box::new(e.clone()))),
            )
        };
        mouse_area(tile)
            .on_right_press(Msg::Menu(id, e.id.clone(), Some(m.clone())))
            .into()
    }

    fn gallery_grid(&self, id: Id, i: usize, width: f32, p: Colors) -> View<'_> {
        let g = &self.chats[i].gallery;
        let cols = ((width - 10.) / 118.).floor().clamp(3., 6.) as usize;
        let pitch = ((width - 10.) / cols as f32).floor();
        let d = (pitch - 6.).max(16.);
        Element::new(List {
            seek: None,
            len: g.items.len().div_ceil(cols),
            fixed: Some(pitch),
            revision: 0,
            measure: None,
            key: Box::new(move |j| hash((self.epoch, i, j, g.items.len(), cols, self.dark))),
            build: Box::new(move |j| {
                let mut tiles = row![].spacing(6);
                for item in g.items.iter().skip(j * cols).take(cols) {
                    let m = &item.image;
                    let tile = if matches!(m, Media::Video { .. } | Media::Clip(..)) {
                        self.video_tile(id, i, m, p, d, d)
                    } else {
                        clickable(
                            container(self.thumb(m, d))
                                .center(d)
                                .style(panel(p.field, 6.))
                                .into(),
                            Msg::View(if let Some(message) = &item.message {
                                Action::Post(
                                    id,
                                    m.clone(),
                                    Box::new(Entry::from_message(
                                        (**message).clone(),
                                        &self.active.me.id,
                                    )),
                                )
                            } else {
                                Action::Show(id, m.clone())
                            }),
                        )
                    };
                    tiles = tiles.push(tile);
                }
                tiles.into()
            }),
            from_bottom: true,
            prefetch: (!g.done && !g.loading && g.error.is_none())
                .then_some(Msg::View(Action::More(self.epoch, i))),
        })
    }
    pub(super) fn gallery_view(&self, id: Id, p: Colors) -> View<'_> {
        let i = self.index(id);
        let c = &self.chats[i];
        let gallery = &c.gallery;
        let header = row![
            text("Gallery").font(font(true)).size(21).color(p.ink),
            container(
                text(clip(&c.name, 26))
                    .wrapping(text::Wrapping::None)
                    .size(14)
                    .color(p.muted)
            )
            .clip(true)
            .width(Fill),
            tool(CLOSE, "Close gallery", Msg::View(Action::Close(id)), p)
        ]
        .align_y(Center)
        .spacing(13);
        let filter = self.layers.file_filters.get(&id);
        let tab = |title: &'static str, files: bool| {
            button(
                text(title)
                    .size(14)
                    .font(font(true))
                    .color(if filter.is_some() == files {
                        p.blue
                    } else {
                        p.muted
                    }),
            )
            .style(flat(
                if filter.is_some() == files {
                    p.active
                } else {
                    Color::TRANSPARENT
                },
                p.active,
                7.,
            ))
            .padding([8, 16])
            .on_press(Msg::View(Action::Files(id, files.then(String::new))))
        };
        let mut grid = column![
            row![tab("Media", false), tab("Files", true)]
                .spacing(6)
                .align_y(Center)
        ]
        .spacing(10);
        if let Some(query) = filter {
            let rows = gallery.matching_files(query);
            grid = grid.push(
                text_input("Filter loaded files by name", query)
                    .padding(10)
                    .size(14)
                    .style(input(p))
                    .on_input(move |q| Msg::View(Action::Files(id, Some(q)))),
            );
            if rows.is_empty() {
                grid = grid.push(
                    container(
                        text(if query.trim().is_empty() {
                            "No files on loaded pages"
                        } else {
                            "No matching files on loaded pages"
                        })
                        .size(14)
                        .color(p.muted),
                    )
                    .center(Fill),
                );
            } else {
                let list = iced::widget::Column::with_children(rows.into_iter().map(|item| {
                    let Media::File { name, size, .. } = &item.image else {
                        unreachable!()
                    };
                    let info = if *size == 0 {
                        "Details unavailable".to_owned()
                    } else if *size < 1024 {
                        format!("{size} bytes")
                    } else {
                        format!("{:.1} KiB", *size as f64 / 1024.)
                    };
                    let mut line = row![
                        icon(DOCUMENT, p.blue, 24., false),
                        tooltip(
                            container(
                                column![
                                    text(name.clone())
                                        .wrapping(text::Wrapping::None)
                                        .size(15)
                                        .font(font(true))
                                        .color(p.ink),
                                    text(info).size(12).color(p.muted)
                                ]
                                .spacing(4)
                                .width(Fill)
                            )
                            .width(Fill)
                            .clip(true),
                            container(text(name.clone()).size(13).color(p.ink))
                                .padding(8)
                                .max_width(260)
                                .style(panel(p.base, 6.)),
                            tooltip::Position::FollowCursor
                        )
                        .gap(10),
                        tool(
                            DOWNLOAD,
                            "Save file",
                            Msg::SaveFile(i, item.image.clone()),
                            p
                        )
                    ]
                    .spacing(8)
                    .align_y(Center);
                    if let Some(m) = &item.message
                        && !m.id.is_empty()
                    {
                        line = line.push(action(
                            "Message",
                            Msg::View(Action::Jump(id, m.id.clone())),
                            p,
                        ));
                    }
                    container(line)
                        .padding(10)
                        .width(Fill)
                        .height(68)
                        .align_y(Center)
                        .style(panel(p.field, 9.))
                        .into()
                }))
                .spacing(8)
                .padding([0, 10]);
                grid = grid.push(
                    scrollable(list)
                        .height(Fill)
                        .width(Fill)
                        .direction(rail_direction())
                        .style(rail_style),
                );
            }
        } else if !gallery.items.is_empty() {
            grid = grid.push(responsive(move |size| {
                scrollable(self.gallery_grid(id, i, size.width, p))
                    .height(Fill)
                    .width(Fill)
                    .direction(rail_direction())
                    .style(rail_style)
                    .into()
            }));
        } else if gallery.done {
            grid = grid.push(container(text("No shared images yet").color(p.muted)).center(Fill));
        } else {
            grid = grid.push(space().height(Fill));
        }
        let status: View<'_> = if gallery.error.is_some() {
            action(
                "Couldn’t load gallery · Retry",
                Msg::View(Action::More(self.epoch, i)),
                p,
            )
        } else if gallery.loading {
            text("Loading gallery…").color(p.muted).size(13).into()
        } else if (filter.is_some() || gallery.items.is_empty()) && !gallery.done {
            action(
                if filter.is_some() {
                    "Load older files"
                } else {
                    "Load earlier media"
                },
                Msg::View(Action::More(self.epoch, i)),
                p,
            )
        } else if filter.is_none() && !c.notice.is_empty() {
            text(c.notice.clone()).size(13).color(p.muted).into()
        } else {
            text(if filter.is_some() {
                format!("{} files", gallery.files.len())
            } else {
                format!("{} items", gallery.items.len())
            })
            .color(p.muted)
            .size(13)
            .into()
        };
        if filter.is_some()
            && let Some(error) = &gallery.save_error
        {
            grid = grid.push(text(error).size(13).color(p.muted));
        }
        grid = grid.push(container(status).height(32).align_y(Center));
        let dialog = container(column![header, line(p), grid].spacing(13))
            .padding(18)
            .max_width(820)
            .max_height(700)
            .width(Fill)
            .height(Fill)
            .style(panel(p.base, 14.));
        opaque(
            mouse_area(
                container(opaque(dialog))
                    .padding(20)
                    .center(Fill)
                    .style(panel(Color::from_rgba(0., 0., 0., 0.56), 0.)),
            )
            .on_press(Msg::View(Action::Close(id))),
        )
    }
    pub(super) fn lightbox(&self, id: Id, v: &Viewer, p: Colors) -> View<'static> {
        let content = match &v.image {
            Media::Remote(url) => self
                .pool
                .view(self.pool.viewer_key(url), None, 1., 1., false),
            Media::Encoded(k, b) => {
                self.pool
                    .view(self.pool.viewer_key(k), Some(b.clone()), 1., 1., false)
            }
            Media::Illustration(data) => svg(svg::Handle::from_memory(*data))
                .width(Fill)
                .height(Fill)
                .into(),
            Media::Video { .. } | Media::Clip(..) | Media::File { .. } => unreachable!(),
        };
        let canvas: View<'static> = Element::new(Canvas {
            id,
            serial: v.serial,
            content,
            scale: v.scale,
        });
        let controls = row![
            tool(MINUS, "Zoom out", Msg::View(Action::Zoom(id, 0.8)), p),
            button(
                text(format!("{:.0}%", v.scale * 100.))
                    .size(14)
                    .color(p.ink)
            )
            .on_press(Msg::View(Action::Zoom(id, 0.)),)
            .style(flat(p.field, p.rule, 6.))
            .padding([7, 11]),
            tool(PLUS, "Zoom in", Msg::View(Action::Zoom(id, 1.25)), p),
            space().width(Fill),
            tool(DOWNLOAD, "Save original", Msg::View(Action::Save(id)), p),
            tool(CLOSE, "Close image · Esc", Msg::View(Action::Close(id)), p)
        ]
        .align_y(Center)
        .spacing(7);
        let bar = container(controls)
            .padding([9, 15])
            .style(panel(p.side, 0.));
        let mut image = stack![canvas];
        if v.caption
            && let Some(e) = &v.message
        {
            let mut top = row![
                text(e.name.clone())
                    .font(font(true))
                    .size(17)
                    .color(Color::WHITE),
                text(format!("{}  ·  {}", e.day, e.time))
                    .size(13)
                    .color(rgb(0xd0d7df)),
                space().width(Fill)
            ]
            .align_y(Center)
            .spacing(12);
            if !e.id.is_empty() {
                top = top.push(action(
                    "Jump to message",
                    Msg::View(Action::Jump(id, e.id.clone())),
                    Colors::new(true),
                ));
            }
            let mut details = column![top].spacing(5);
            if !e.body.is_empty() {
                let mut dark = Colors::new(true);
                dark.ink = Color::WHITE;
                dark.mine = Color::WHITE;
                details = details.push(
                    scrollable(self.rich_body(id, self.index(id), e, dark))
                        .style(rail_style)
                        .height(iced::Length::Shrink),
                );
            }
            let fade = iced::gradient::Linear::new(std::f32::consts::PI)
                .add_stop(0., Color::TRANSPARENT)
                .add_stop(0.5, Color::from_rgba(0., 0., 0., 0.6))
                .add_stop(1., Color::from_rgba(0., 0., 0., 0.92));
            let strip = container(details)
                .width(Fill)
                .max_height(190)
                .padding(iced::Padding::new(22.).top(42.))
                .style(move |_| container::Style {
                    background: Some(iced::Background::Gradient(fade.into())),
                    ..Default::default()
                });
            image = image.push(container(strip).align_bottom(Fill).width(Fill));
        }
        let mut view = column![bar, tab::viewer(id, image.into())];
        let key = match &v.image {
            Media::Remote(key) | Media::Encoded(key, _) => Some(key),
            _ => None,
        };
        if let Some(message) = key.and_then(|k| self.pool.status(&self.pool.viewer_key(k))) {
            view = view.push(container(text(message).color(Color::WHITE).size(14)).padding(10));
        }
        if !v.status.is_empty() {
            view = view
                .push(container(text(v.status.clone()).color(Color::WHITE).size(14)).padding(12));
        }
        opaque(
            container(view)
                .width(Fill)
                .height(Fill)
                .style(panel(rgb(0x111317), 0.)),
        )
    }
}
#[cfg(windows)]
impl App {
    pub(super) fn player_view(&self, id: Id, v: &crate::player::Player) -> View<'static> {
        use crate::player::Control;
        let p = Colors::new(true);
        let state = v.state.lock().unwrap().clone();
        let cut = self
            .layers
            .editing
            .filter(|(w, _)| *w == id)
            .and_then(|(_, i)| match self.chats[i].reviews.front() {
                Some(crate::prepare::Review::Movie(cut)) => Some(cut),
                _ => None,
            });
        let stamp = |ms: u64| format!("{}:{:02}.{}", ms / 60000, ms / 1000 % 60, ms % 1000 / 100);
        let mut title = row![].align_y(Center);
        if let Some(cut) = cut {
            title = title
                .push(
                    text(format!(
                        "{}  /  {}",
                        stamp(state.elapsed),
                        stamp(cut.duration)
                    ))
                    .size(13)
                    .color(p.ink),
                )
                .push(space().width(Fill))
                .push(
                    text(format!("{} selected", stamp(cut.end - cut.start)))
                        .size(13)
                        .color(p.muted),
                );
        } else {
            title = title.push(space().width(Fill));
        }
        let title = title.push(tool(CLOSE, "Close · Esc", Msg::View(Action::Close(id)), p));
        let mut middle = column![].align_x(Center).spacing(18);
        if let Some(e) = state.error {
            middle = middle.push(text(e).size(15).color(p.muted));
            if v.file.is_some() {
                middle = middle.push(action(
                    "Open in default player",
                    Msg::View(Action::External),
                    p,
                ));
            }
        } else if let Some(frame) = state.frame {
            middle = middle.push(responsive(move |size| {
                let scale =
                    (size.width / frame.width as f32).min(size.height / frame.height as f32);
                let w = frame.width as f32 * scale;
                let mut strips = column![];
                for (h, band) in &frame.bands {
                    strips = strips.push(
                        iced::widget::image(band.clone())
                            .width(w)
                            .height(*h as f32 * scale)
                            .content_fit(iced::ContentFit::Fill),
                    );
                }
                container(strips).center(Fill).into()
            }));
        } else {
            middle = middle.push(text("Opening video…").size(16).color(p.muted));
        }
        let play = tool(
            if state.playing {
                "M8 5v14m8-14v14"
            } else {
                PLAY
            },
            if state.playing { "Pause" } else { "Play" },
            Msg::View(Action::Control(Control::Toggle)),
            p,
        );
        let mute = tool(
            if state.muted {
                "M3 9h4l5-5v16l-5-5H3zM16 9l6 6m0-6l-6 6"
            } else {
                "M3 9h4l5-5v16l-5-5H3zM16 8q4 4 0 8M19 5q6 7 0 14"
            },
            if state.muted { "Unmute" } else { "Mute" },
            Msg::View(Action::Control(Control::Mute)),
            p,
        );
        let controls = if let Some(cut) = cut {
            let label = |ms| {
                text(stamp(ms))
                    .size(12)
                    .color(p.ink)
                    .width(48)
                    .align_x(Center)
                    .wrapping(text::Wrapping::None)
            };
            let track = super::trim_track::view(cut, state.elapsed, p.blue);
            if self.desktop.narrow || id != self.main {
                row![
                    column![play, label(cut.start)].align_x(Center),
                    track,
                    column![mute, label(cut.end)].align_x(Center)
                ]
            } else {
                row![play, label(cut.start), track, label(cut.end), mute]
            }
            .spacing(4)
        } else {
            let time = |n: u64| format!("{}:{:02}", n / 60000, n / 1000 % 60);
            let ms = v.dragging.unwrap_or(state.elapsed);
            row![
                play,
                text(time(ms)).size(13).color(p.ink),
                iced::widget::slider(0.0..=state.length.max(1) as f64, ms as f64, |x| Msg::View(
                    Action::Drag(x as u64)
                ))
                .on_release(Msg::View(Action::Release)),
                text(time(state.length)).size(13).color(p.ink),
                mute
            ]
            .spacing(10)
        }
        .align_y(Center)
        .width(Fill);
        let middle = container(middle).center(Fill).into();
        let middle = if cut.is_none() && v.file.is_some() {
            tab::viewer(id, middle)
        } else {
            middle
        };
        opaque(
            container(column![
                container(title).padding([0, 12]).height(48).align_y(Center),
                middle,
                container(controls)
                    .height(64)
                    .padding([0, 12])
                    .align_y(Center)
            ])
            .style(panel(Color::BLACK, 0.))
            .width(Fill)
            .height(Fill),
        )
    }
}
fn document(name: &str, size: u64, p: Colors) -> View<'static> {
    let info = if size > 0 {
        format!("{:.1} KiB · Save file", size as f64 / 1024.)
    } else {
        "Save file".into()
    };
    container(
        row![
            icon(DOCUMENT, p.blue, 28., false),
            column![
                text(clip(name, 32)).size(14).font(font(true)).color(p.ink),
                text(info).size(12).color(p.muted)
            ]
            .spacing(3)
            .width(Fill),
            icon(DOWNLOAD, p.blue, 19., false)
        ]
        .align_y(Center)
        .spacing(10),
    )
    .padding(12)
    .width(302)
    .style(panel(p.field, 9.))
    .into()
}

fn ring(value: Option<u8>, angle: f32, size: f32, color: Color) -> View<'static> {
    let turn = value.map_or(0.28, |v| (v as f32 / 100.).clamp(0.008, 0.999));
    let offset = if value.is_some() {
        -std::f32::consts::FRAC_PI_2
    } else {
        angle
    };
    let end = offset + turn * std::f32::consts::TAU;
    let path = format!(
        "M{} {} A9 9 0 {} 1 {} {}",
        12. + offset.cos() * 9.,
        12. + offset.sin() * 9.,
        u8::from(turn > 0.5),
        12. + end.cos() * 9.,
        12. + end.sin() * 9.
    );
    icon(&path, color, size, false)
}
impl App {
    pub(super) fn pending_row(&self, id: Id, i: usize, send: &Pending, p: Colors) -> View<'static> {
        let e = &send.entry;
        let angle =
            ((send.started.elapsed().as_millis() / 40) % 24) as f32 * std::f32::consts::TAU / 24.;
        let mut body = column![
            row![
                text("You")
                    .size(14)
                    .font(font(true))
                    .color(p.blue)
                    .height(20),
                text(e.time.clone()).size(12).color(p.muted),
                ring(None, angle, 17., p.blue)
            ]
            .spacing(9)
            .align_y(Center)
        ]
        .spacing(1)
        .width(Fill);
        if let Some(reply) = &e.reply {
            body = body.push(self.quote_preview(i, id, reply, p));
        }
        if !e.body.is_empty() {
            body = body.push(self.rich_body(id, i, e, p));
        }
        if let Some(pin) = &e.place {
            body = body.push(place_card(pin, p));
        }
        for (index, item) in e.media.iter().chain(&e.extra_images).enumerate() {
            let pct = send.progress.percent(index);
            let preview = match item {
                Media::File { name, .. } => container(
                    row![
                        icon(DOCUMENT, p.blue, 28., false),
                        text(clip(name, 23)).color(p.ink).size(14)
                    ]
                    .align_y(Center)
                    .spacing(9),
                )
                .padding(12)
                .width(302)
                .height(64)
                .style(panel(p.field, 9.))
                .into(),
                Media::Clip(_, Some((key, data))) => {
                    self.pool
                        .view(key.clone(), Some(data.clone()), 302., 170., false)
                }
                Media::Clip(..) => container(icon(PLAY, p.muted, 22., true))
                    .center_x(302)
                    .center_y(170)
                    .style(panel(p.field, 8.))
                    .into(),
                _ => self.picture(item, 302.),
            };
            let label = if pct == 100 {
                icon("M5 12l5 5L20 7", Color::WHITE, 20., false)
            } else {
                text(format!("{pct}%")).size(11).color(Color::WHITE).into()
            };
            let badge = container(stack![
                ring(Some(pct), angle, 48., Color::WHITE),
                container(label).center(48)
            ])
            .center(50)
            .style(panel(Color::BLACK.scale_alpha(0.72), 26.));
            let mut layer = container(badge).align_y(Center).width(Fill).height(Fill);
            if matches!(item, Media::File { .. }) {
                layer = layer.align_x(iced::alignment::Horizontal::Right).padding(6);
            } else {
                layer = layer.align_x(Center);
            }
            body = body.push(stack![preview, layer]);
        }
        let spacing = self.message_spacing();
        let rise = spacing.min(16.)
            * (1. - send.started.elapsed().as_secs_f32() / 0.2)
                .max(0.)
                .powi(2);
        container(
            row![
                self.portrait(id, &self.active.me.name, 36., None, e.photo.as_deref()),
                body
            ]
            .spacing(12),
        )
        .padding(iced::Padding::default().top(rise).bottom(spacing - rise))
        .into()
    }
}
impl App {
    pub(super) fn review_dialog(&self, id: Id, i: usize, p: Colors) -> View<'_> {
        use crate::{app::uploads::Op, prepare::Review};
        let c = &self.chats[i];
        let mut card = column![].spacing(12);
        let width;
        let mut commands = row![].spacing(6).align_y(Center);
        if !c.rendering {
            commands = commands
                .push(action("Cancel", Msg::Review(Op::Cancel), p))
                .push(space().width(Fill));
        }
        match c.reviews.front() {
            Some(Review::Image {
                bytes,
                width: w,
                height: h,
            }) => {
                width = 410.;
                card=card.push(text("Compress photo?").size(20).color(p.ink).font(font(true)))
                    .push(text(format!("{} × {}  ·  {:.1} MiB",w,h,bytes.len() as f64/1048576.)).size(14).color(p.muted))
                    .push(text("This image exceeds the size or resolution limit. Attach a smaller copy that fits within 25 MiB? Your original stays unchanged.").size(15).color(p.ink));
                if !c.rendering {
                    commands = commands.push(action(
                        "Compress and attach",
                        Msg::Review(Op::Apply(true)),
                        p,
                    ));
                }
            }
            Some(Review::Movie(cut)) => {
                width = 990.;
                card = card.push(
                    row![
                        text("Trim video").font(font(true)).size(19).color(p.ink),
                        space().width(Fill),
                        text(format!(
                            "{} × {}  ·  {:.1} MiB",
                            cut.width,
                            cut.height,
                            cut.size as f64 / 1048576.
                        ))
                        .size(13)
                        .color(p.muted)
                    ]
                    .align_y(Center),
                );
                use crate::export::Format;
                card = card.push(iced::widget::responsive(move |size| {
                    #[cfg(windows)]
                    let preview = self
                        .layers
                        .player
                        .as_ref()
                        .map_or_else(|| space().into(), |v| self.player_view(id, v));
                    #[cfg(not(windows))]
                    let preview = super::trim_track::view(cut, cut.poster_ms, p.blue);
                    if c.rendering || cut.encoder.is_none() {
                        return container(preview).height(Fill).width(Fill).into();
                    }
                    let controls = scrollable(
                        container(super::export::controls(cut, p))
                            .width(Fill)
                            .padding(iced::Padding::ZERO.right(12)),
                    )
                    .style(rail_style)
                    .direction(rail_direction());
                    if size.width < 720. {
                        let height = (size.height - 177.).clamp(52., 174.);
                        column![
                            container(preview).height(Fill).width(Fill),
                            container(controls).max_height(height)
                        ]
                        .spacing(8)
                        .into()
                    } else {
                        row![
                            container(preview).width(Fill).height(Fill),
                            container(controls).width(260).height(Fill)
                        ]
                        .height(Fill)
                        .spacing(14)
                        .into()
                    }
                }));
                if cut.encoder.is_none() {
                    card = card.push(
                        text("Install FFmpeg for GIFs and advanced edits.")
                            .color(p.muted)
                            .size(13),
                    );
                }
                if !c.rendering && cut.options.format != Format::Original {
                    let label = match cut.options.format {
                        Format::Gif => "Attach GIF",
                        Format::Still => "Attach JPEG",
                        _ => "Attach edited MP4",
                    };
                    commands = commands.push(super::manage::primary(
                        label,
                        Some(Msg::Review(Op::Apply(false))),
                        p,
                        false,
                    ));
                } else if !c.rendering {
                    let big = cut.oversized() || c.edit_error.contains("350 MiB");
                    if big {
                        card = card.push(
                            text("Over 350 MiB. Compress a smaller copy or shorten the selection.")
                                .size(14)
                                .color(p.muted),
                        );
                        commands =
                            commands.push(action("Compress", Msg::Review(Op::Apply(true)), p));
                    }
                    if !big || cut.changed() {
                        commands = commands.push(action(
                            if cut.changed() {
                                "Trim video"
                            } else {
                                "Attach video"
                            },
                            Msg::Review(Op::Apply(false)),
                            p,
                        ));
                    }
                }
            }
            None => return space().into(),
        }
        #[cfg(not(windows))]
        let _ = id;
        if !c.edit_error.is_empty() {
            card = card.push(text(c.edit_error.clone()).color(p.ink).size(14));
        }
        if c.rendering {
            card = card.push(
                row![
                    text("Preparing attachment…").size(14).color(p.blue),
                    space().width(Fill)
                ]
                .align_y(Center)
                .extend(match c.reviews.front() {
                    Some(Review::Movie(cut))
                        if cut.options.format != crate::export::Format::Original =>
                    {
                        Some(action("Cancel export", Msg::Review(Op::Cancel), p))
                    }
                    _ => None,
                }),
            );
        } else {
            card = card.push(commands);
        }
        let sheet = container(card)
            .padding(18)
            .width(Fill)
            .max_width(width)
            .max_height(720)
            .style(panel(p.side, 14.));
        opaque(
            container(sheet)
                .center(Fill)
                .padding(12)
                .style(panel(Color::BLACK.scale_alpha(0.6), 0.)),
        )
    }
}
