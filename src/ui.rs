use crate::app::*;
use chat_service::Media;
use iced::{
    Border, Center, Color, Element, Fill, Font, Left, Right, Theme, font,
    widget::{
        button, column, container, image, lazy, row, scrollable, space, svg, text, text_input,
        tooltip,
    },
    window::Id,
};

type View<'a> = Element<'a, Msg>;
pub fn font(bold: bool) -> Font {
    Font {
        weight: if bold {
            font::Weight::Semibold
        } else {
            font::Weight::Normal
        },
        ..if cfg!(windows) {
            Font::with_name("Segoe UI")
        } else {
            Font::DEFAULT
        }
    }
}
fn rgb(hex: u32) -> Color {
    Color::from_rgb8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
#[derive(Clone, Copy)]
struct Colors {
    base: Color,
    side: Color,
    field: Color,
    rule: Color,
    ink: Color,
    muted: Color,
    blue: Color,
    active: Color,
    mine: Color,
}
impl Colors {
    fn new(dark: bool) -> Self {
        let c = |d, l| rgb(if dark { d } else { l });
        Self {
            base: c(0x181a1e, 0xffffff),
            side: c(0x202328, 0xf5f7fa),
            field: c(0x282c32, 0xeff2f6),
            rule: c(0x353a41, 0xdee4ea),
            ink: c(0xf5f6f8, 0x182332),
            muted: c(0xa3acb8, 0x5b6879),
            blue: c(0x60c9ff, 0x006ea9),
            active: c(0x243f53, 0xdcedfb),
            mine: c(0x134e74, 0xd8efff),
        }
    }
}
fn panel(bg: Color, r: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(bg.into()),
        border: Border::default().rounded(r),
        ..Default::default()
    }
}
fn flat(bg: Color, hover: Color, r: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| button::Style {
        background: Some(
            if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                hover
            } else {
                bg
            }
            .into(),
        ),
        border: Border::default().rounded(r),
        ..Default::default()
    }
}
fn input(p: Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: p.muted,
        placeholder: p.muted,
        value: p.ink,
        selection: p.active,
    }
}
fn clip(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n {
        s
    } else {
        format!("{}…", s.chars().take(n).collect::<String>())
    }
}
const SEARCH: &str = "M17 10a7 7 0 1 1-14 0 7 7 0 0 1 14 0M15 15l6 6";
const SUN: &str = "M16.5 12a4.5 4.5 0 1 1-9 0 4.5 4.5 0 1 1 9 0M12 1v3m0 16v3M1 12h3m16 0h3M4 4l2 2m12 12 2 2M4 20l2-2M18 6l2-2";
const MOON: &str = "M20.5 14A9 9 0 0 1 10 3.5a9 9 0 1 0 10.5 10.5Z";
const POP: &str = "M13 3h8v8M21 3 11 13M9 5H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4";
const PHOTO: &str = "M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2ZM3 17l5-5 5 5 3-3 5 5M17 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0";
const SEND: &str = "M3 3l18 9-18 9 3-9-3-9ZM6 12h15";
const HEART: &str = "M12 21 3.7 12.7C-2 5.8 7-1 12 6c5-7 14 0 8.3 6.7Z";
const CLOSE: &str = "M6 6l12 12M6 18 18 6";
const REFRESH: &str = "M21 4v6h-6M3 20v-6h6M20 10a8 8 0 0 0-14-4M4 14a8 8 0 0 0 14 4";
fn icon(path: &str, c: Color, size: f32, solid: bool) -> View<'static> {
    let fill = if solid { "black" } else { "none" };
    let data = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24"><path d="{path}" stroke="black" fill="{fill}" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"/></svg>"#
    );
    svg(svg::Handle::from_memory(data.into_bytes()))
        .width(size)
        .height(size)
        .style(move |_, _| svg::Style { color: Some(c) })
        .into()
}
fn tool(path: &str, tip: &'static str, msg: Msg, p: Colors) -> View<'static> {
    tooltip(
        button(icon(path, p.ink, 19., false))
            .padding(9)
            .style(flat(Color::TRANSPARENT, p.active, 7.))
            .on_press(msg),
        container(text(tip).size(13).color(p.ink))
            .padding([6, 10])
            .style(panel(p.field, 6.)),
        tooltip::Position::FollowCursor,
    )
    .gap(10)
    .into()
}
fn avatar(name: &str, size: f32, art: Option<&'static [u8]>) -> View<'static> {
    if let Some(bytes) = art {
        return svg(svg::Handle::from_memory(bytes))
            .width(size)
            .height(size)
            .into();
    }
    let colors = [
        0xb96244, 0x6a65bc, 0x287b99, 0xb34d72, 0x387f70, 0x5371be, 0x9760a2,
    ];
    let n = name
        .bytes()
        .fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    let initials: String = name
        .split_whitespace()
        .take(2)
        .filter_map(|w| w.chars().next())
        .collect();
    container(
        text(initials)
            .size(size * 0.37)
            .font(font(true))
            .color(Color::WHITE),
    )
    .center(size)
    .style(panel(rgb(colors[n % colors.len()]), size))
    .into()
}
fn line(p: Colors) -> View<'static> {
    container(space())
        .width(Fill)
        .height(1)
        .style(panel(p.rule, 0.))
        .into()
}
fn picture(m: &Media, w: f32) -> View<'static> {
    match m {
        Media::Illustration(bytes) => svg(svg::Handle::from_memory(*bytes))
            .width(w)
            .height(w * 0.48125)
            .into(),
        Media::Rgba {
            width,
            height,
            pixels,
        } => image(image::Handle::from_rgba(*width, *height, pixels.clone()))
            .width(w)
            .height(w * 0.62)
            .border_radius(8.)
            .into(),
    }
}
fn action(label: &str, msg: Msg, p: Colors) -> View<'static> {
    button(
        text(label.to_owned())
            .font(font(true))
            .size(14)
            .color(p.blue),
    )
    .on_press(msg)
    .padding([7, 10])
    .style(flat(Color::TRANSPARENT, p.active, 6.))
    .into()
}

impl App {
    fn chat_row(i: usize, c: &Chat, selected: bool, p: Colors) -> View<'static> {
        let latest = c.entries.last();
        let preview = latest
            .map(|m| {
                let prefix = if m.mine {
                    "You: ".to_owned()
                } else if c.group {
                    format!("{}: ", m.name.split_whitespace().next().unwrap_or_default())
                } else {
                    String::new()
                };
                clip(
                    &format!(
                        "{}{}",
                        prefix,
                        if m.body.is_empty() { "Photo" } else { &m.body }
                    ),
                    26,
                )
            })
            .unwrap_or_else(|| "Open conversation".into());
        let stamp = latest.map_or("", |m| {
            if m.day == "Today" {
                m.time.as_str()
            } else {
                m.day.as_str()
            }
        });
        let mut bottom = row![
            text(preview)
                .size(13)
                .color(if c.unread > 0 { p.ink } else { p.muted })
                .width(Fill)
        ]
        .align_y(Center);
        if c.unread > 0 {
            bottom = bottom.push(
                container(text(c.unread).size(12).font(font(true)).color(Color::WHITE))
                    .center(19)
                    .style(panel(rgb(0x007db8), 10.)),
            );
        }
        let labels = column![
            row![
                text(clip(&c.name, if stamp.is_empty() { 22 } else { 17 }))
                    .font(font(true))
                    .size(15)
                    .color(p.ink)
                    .width(Fill),
                text(stamp.to_owned())
                    .size(12)
                    .color(if c.unread > 0 { p.blue } else { p.muted })
            ]
            .align_y(Center),
            bottom
        ]
        .spacing(4);
        let content = row![
            container(space()).width(3).height(32).style(panel(
                if selected { p.blue } else { Color::TRANSPARENT },
                2.
            )),
            avatar(&c.name, 44., c.avatar),
            labels
        ]
        .spacing(11)
        .align_y(Center);
        button(
            container(content)
                .padding(iced::Padding::default().right(12))
                .center_y(ROW_HEIGHT - 3.),
        )
        .padding(0)
        .width(Fill)
        .on_press(Msg::Select(i))
        .style(flat(
            if selected { p.active } else { p.side },
            if selected { p.active } else { p.field },
            8.,
        ))
        .into()
    }

    fn rail(&self, p: Colors) -> View<'_> {
        let header = row![
            text("Chats").size(27).font(font(true)).color(p.ink),
            space().width(Fill),
            tool(
                if self.dark { SUN } else { MOON },
                "Switch theme",
                Msg::ToggleTheme,
                p
            )
        ]
        .align_y(Center);
        let search = row![
            icon(SEARCH, p.muted, 17., false),
            text_input("Search chats", &self.search)
                .id("search")
                .on_input(Msg::Search)
                .on_submit(Msg::First)
                .style(input(p))
                .padding(0)
                .size(14),
            if self.search.is_empty() {
                View::from(text("Ctrl K").size(12).color(p.muted))
            } else {
                button(icon(CLOSE, p.muted, 15., false))
                    .padding(0)
                    .on_press(Msg::Search(String::new()))
                    .style(button::text)
                    .into()
            }
        ]
        .spacing(9)
        .align_y(Center);
        let top = container(
            column![
                header,
                container(search).padding([10, 12]).style(panel(p.base, 7.))
            ]
            .spacing(13),
        )
        .padding([16, 18]);
        let mut list = column![];
        let filtered = self.filtered();
        if filtered.is_empty() {
            list =
                list.push(container(text("No matching chats").size(14).color(p.muted)).padding(16));
        }
        let visible = self.sidebar.range(filtered.len());
        list = list.push(space().height(visible.start as f32 * ROW_HEIGHT));
        for &i in &filtered[visible.clone()] {
            let c = &self.chats[i];
            let selected = self.current == i;
            let key = (self.epoch, i, self.dark, c.revision, c.unread, selected);
            list = list.push(
                container(lazy(key, move |_| Self::chat_row(i, c, selected, p)))
                    .height(ROW_HEIGHT)
                    .width(Fill),
            );
        }
        list = list.push(space().height((filtered.len() - visible.end) as f32 * ROW_HEIGHT));
        let mut footer = column![].spacing(5);
        if !self.status.is_empty() {
            footer = footer.push(text(&self.status).size(13).color(p.muted));
        }
        if self.pending.is_some() || self.previous.is_some() {
            let user = &self.pending.as_ref().unwrap_or(&self.active).me;
            footer = footer.push(
                text(clip(&user.name, 30))
                    .color(p.ink)
                    .font(font(true))
                    .size(14),
            );
            if !self.busy {
                let mut actions = row![];
                if self.pending.is_some() {
                    actions = actions.push(action("Load groups", Msg::LoadGroups, p));
                }
                footer = footer.push(actions.push(action("Sign out", Msg::Logout, p)));
            }
        } else if !self.busy {
            let mut actions = row![
                text("Local only").size(14).color(p.muted),
                space().width(Fill)
            ]
            .align_y(Center);
            if self.connect.is_some() {
                actions = actions.push(action("Sign in with GroupMe", Msg::Login, p));
            }
            footer = footer
                .push(actions)
                .push(text(&self.active.me.name).size(12).color(p.muted));
        }
        if self.previous.is_some() || self.pending.is_some() {
            footer = footer.push(text("powered by GroupMe®").size(11).color(p.muted));
        }
        container(column![
            top,
            scrollable(container(list).padding([0, 9]).width(Fill))
                .height(Fill)
                .id("chats")
                .on_scroll(|v| Msg::SidebarScrolled(v.absolute_offset().y, v.bounds().height)),
            line(p),
            container(footer).padding([12, 20])
        ])
        .width(316)
        .height(Fill)
        .style(panel(p.side, 0.))
        .into()
    }

    fn entry(&self, i: usize, j: usize, e: &Entry, p: Colors) -> View<'static> {
        let mine = e.mine;
        let heading = row![
            text(e.name.clone())
                .size(13)
                .font(font(true))
                .color(if mine { p.blue } else { p.muted }),
            text(e.time.clone()).size(12).color(p.muted)
        ]
        .spacing(9)
        .align_y(Center);
        let mut content = column![heading]
            .spacing(5)
            .align_x(if mine { Right } else { Left });
        let mut bubble = column![].spacing(9);
        if !e.body.is_empty() {
            bubble = bubble.push(text(e.body.clone()).size(15).color(p.ink));
        }
        if let Some(m) = &e.media {
            bubble = bubble.push(picture(m, 286.));
        }
        let mut body = row![
            container(bubble)
                .max_width(480)
                .padding([10, 14])
                .style(panel(if mine { p.mine } else { p.field }, 13.))
        ]
        .align_y(Center)
        .spacing(4);
        if self.active.caps.like && !mine {
            body = body.push(
                button(icon(
                    HEART,
                    if e.liked { rgb(0xef5273) } else { p.muted },
                    16.,
                    e.liked,
                ))
                .on_press(Msg::Like(i, j))
                .padding(6)
                .style(flat(Color::TRANSPARENT, p.field, 9.)),
            );
        }
        content = content.push(body);
        if mine {
            container(content).align_right(Fill).into()
        } else {
            row![avatar(&e.name, 34., None), content].spacing(11).into()
        }
    }

    fn history_rows(&self, c: &Chat, i: usize, p: Colors) -> View<'static> {
        let mut rows = column![].spacing(16);
        for (j, e) in c.entries.iter().enumerate() {
            if j == 0 || c.entries[j - 1].day != e.day {
                rows = rows
                    .push(container(text(e.day.clone()).size(12).color(p.muted)).center_x(Fill));
            }
            rows = rows.push(self.entry(i, j, e, p));
        }
        if c.loading {
            rows = rows.push(text("Loading messages…").size(14).color(p.muted));
        } else if c.entries.is_empty() && c.notice.is_empty() {
            rows = rows.push(text("No messages").size(14).color(p.muted));
        }

        rows.into()
    }

    fn conversation(&self, id: Id, p: Colors) -> View<'_> {
        let i = self.index(id);
        let c = &self.chats[i];
        let mut header = row![
            avatar(&c.name, 42., c.avatar),
            column![
                text(&c.name).font(font(true)).size(18).color(p.ink),
                text(&c.subtitle).size(13).color(p.muted)
            ]
            .width(Fill)
            .spacing(2)
        ]
        .spacing(13)
        .align_y(Center);
        if !self.active.caps.send {
            header = header.push(tool(REFRESH, "Refresh messages", Msg::Refresh(i), p));
        }
        if id == self.main {
            header = header.push(tool(POP, "Open in new window  ·  Ctrl O", Msg::Pop, p));
        }
        // A keystroke in another widget must not rebuild message widgets or
        // allocate fresh GPU texture handles for unchanged attachments.
        let key = (
            self.epoch,
            i,
            self.dark,
            c.revision,
            c.loading,
            c.notice.is_empty(),
        );
        let rows = lazy(key, move |_| self.history_rows(c, i, p));
        let mut history = scrollable(container(rows).width(Fill).padding([16, 24]))
            .height(Fill)
            .anchor_bottom();
        if id == self.main {
            history = history.id("thread");
        }
        let mut footer = column![].spacing(8);
        if !c.notice.is_empty() {
            footer = footer.push(text(&c.notice).size(14).color(p.muted));
        }
        if !self.active.caps.send {
            footer = footer.push(
                text("Read only  ·  Refresh for updates")
                    .color(p.muted)
                    .size(13),
            );
        } else {
            if let Some(m) = &c.attachment {
                footer = footer.push(
                    row![
                        picture(m, 86.),
                        tool(
                            CLOSE,
                            "Remove image",
                            Msg::Attach(self.epoch, i, Ok(None)),
                            p
                        )
                    ]
                    .align_y(Center),
                );
            }
            let mut draft = text_input("Write a message", &c.draft)
                .size(15)
                .style(input(p))
                .padding(4)
                .on_input(move |s| Msg::Draft(i, s))
                .on_submit(Msg::Send(i));
            if id == self.main {
                draft = draft.id("compose");
            }
            let ready =
                !c.writing && !c.loading && (!c.draft.trim().is_empty() || c.attachment.is_some());
            footer = footer.push(
                container(
                    row![
                        if self.active.caps.images {
                            tool(PHOTO, "Attach a JPEG or PNG", Msg::Browse(i), p)
                        } else {
                            space().into()
                        },
                        draft,
                        button(icon(SEND, Color::WHITE, 19., false))
                            .on_press_maybe(ready.then_some(Msg::Send(i)))
                            .padding(9)
                            .style(flat(
                                rgb(if ready { 0x007ab9 } else { 0x3886b5 }),
                                rgb(0x007dc1),
                                9.
                            ))
                    ]
                    .spacing(7)
                    .align_y(Center),
                )
                .padding(8)
                .style(panel(p.field, 12.)),
            );
        }
        container(column![
            container(header).padding([14, 23]),
            line(p),
            history,
            container(footer).padding([14, 22])
        ])
        .style(panel(p.base, 0.))
        .width(Fill)
        .height(Fill)
        .into()
    }

    pub fn view(&self, id: Id) -> View<'_> {
        let p = Colors::new(self.dark);
        if self.chats.is_empty() {
            return container(text("No conversations")).center(Fill).into();
        }
        let chat = self.conversation(id, p);
        if id == self.main {
            row![
                self.rail(p),
                container(space())
                    .height(Fill)
                    .width(1)
                    .style(panel(p.rule, 0.)),
                chat
            ]
            .into()
        } else {
            chat
        }
    }
}
