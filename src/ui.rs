mod body;
use crate::app::organization::{Change, Filter, Folder};
mod welcome;

mod campus;
use welcome::policy_links;
mod manage;
mod people;
mod plans;
mod presence;
pub mod tab;
#[cfg(windows)]
mod trim_track;
use crate::app::desktop::{Command as Cmd, Panel};
pub use body::{urls, web_url};
use tab::button;
mod agenda;
mod attachments;
use crate::app::*;
use crate::branding;
use crate::viewer::Action;
use crate::virtual_list::List;
use chat_service::{Icon, Media};
use std::hash::{Hash, Hasher};
fn hash(value: impl Hash) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    value.hash(&mut h);
    h.finish()
}
const SMILE: &str = "M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M8 14q4 6 8 0M8.5 9v1M15.5 9v1";
use iced::{
    Border, Center, Color, Element, Fill, Font, Theme, font,
    widget::{
        button as styles, column, container, mouse_area, opaque, row, scrollable, space, stack,
        svg, text, text_input, tooltip,
    },
    window::Id,
};

type View<'a> = Element<'a, Msg>;
fn mascot(dark: bool, size: f32) -> View<'static> {
    let data: &'static [u8] = if dark {
        include_bytes!("../assets/branding/on-dark.svg")
    } else {
        include_bytes!("../assets/branding/on-light.svg")
    };
    svg(svg::Handle::from_memory(data))
        .width(size)
        .height(size)
        .into()
}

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
            mine: c(0xb6e5ff, 0x00558a),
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
fn flat(bg: Color, hover: Color, r: f32) -> impl Fn(&Theme, styles::Status) -> styles::Style {
    move |_, s| styles::Style {
        background: Some(
            if matches!(s, styles::Status::Hovered | styles::Status::Pressed) {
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
fn avatar(name: &str, size: f32, art: Option<&'static [u8]>, square: bool) -> View<'static> {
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
    .style(panel(
        rgb(colors[n % colors.len()]),
        if square { 7. } else { size },
    ))
    .into()
}
fn rail_style(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    style.vertical_rail.background = None;
    style.vertical_rail.scroller.border = Border::default().rounded(4.);
    style
}
fn rail_direction() -> scrollable::Direction {
    scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(9).scroller_width(5))
}
fn line(p: Colors) -> View<'static> {
    container(space())
        .width(Fill)
        .height(1)
        .style(panel(p.rule, 0.))
        .into()
}
impl App {
    fn picture(&self, m: &Media, w: f32) -> View<'static> {
        match m {
            Media::Remote(url) => {
                let dims = url
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.split('.').next())
                    .and_then(|s| s.split_once('x'))
                    .and_then(|(a, b)| Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)));
                let ratio = dims
                    .filter(|(x, y)| *x > 0 && *y > 0)
                    .map(|(x, y)| y as f32 / x as f32)
                    .unwrap_or(0.65);
                let h = (w * ratio).clamp(42., w * 0.94);
                let key = self.active.service.image_key(url, None);
                container(self.pool.view(key, None, w, h, false))
                    .style(panel(Colors::new(self.dark).field, 7.))
                    .into()
            }
            Media::Encoded(key, bytes) => {
                self.pool
                    .view(key.clone(), Some(bytes.clone()), w, w * 0.72, false)
            }
            Media::Illustration(bytes) => svg(svg::Handle::from_memory(*bytes))
                .width(w)
                .height(w * 0.48125)
                .into(),
            Media::Video { .. } | Media::Clip(..) | Media::File { .. } => space().into(),
        }
    }
    fn scale(&self, id: Id) -> f32 {
        self.scales.get(&id).copied().unwrap_or(1.)
    }
    fn portrait(
        &self,
        id: Id,
        name: &str,
        size: f32,
        art: Option<&'static [u8]>,
        photo: Option<&str>,
    ) -> View<'static> {
        let fallback = avatar(name, size, art, false);
        if let Some(url) = photo {
            let key = self
                .active
                .service
                .image_key(url, Some((size * self.scale(id)).ceil() as u32));
            clickable(
                stack![fallback, self.pool.view(key, None, size, size, true)].into(),
                Msg::View(Action::Show(id, Media::Remote(url.into()))),
            )
        } else if let Some(bytes) = art {
            clickable(
                fallback,
                Msg::View(Action::Show(id, Media::Illustration(bytes))),
            )
        } else {
            fallback
        }
    }
}
fn clickable(child: View<'static>, message: Msg) -> View<'static> {
    button(child)
        .padding(0)
        .style(flat(Color::TRANSPARENT, Color::TRANSPARENT, 0.))
        .on_press(message)
        .into()
}
fn chip(s: &str, on: bool, press: Option<Msg>, p: Colors) -> View<'static> {
    button(
        container(text(s.to_owned()).size(13).font(font(on)).color(if on {
            p.blue
        } else {
            p.ink
        }))
        .center_x(Fill),
    )
    .padding([8, 4])
    .width(Fill)
    .style(flat(if on { p.active } else { p.field }, p.rule, 8.))
    .on_press_maybe(press)
    .into()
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
    fn chat_row(&self, i: usize, c: &Chat, selected: bool, p: Colors) -> View<'static> {
        let latest = c.inbox_preview();
        let preview = latest
            .map(|m| {
                let prefix = if m.mine {
                    "You: ".to_owned()
                } else if c.group {
                    format!("{}: ", m.name.split_whitespace().next().unwrap_or_default())
                } else {
                    String::new()
                };
                let body = if m.body.contains(":gm_") {
                    crate::compose::Display::new(&m.body)
                        .shown
                        .replace('\u{2003}', "◈")
                } else {
                    m.body.replace(['\n', '\r'], " ")
                };
                clip(
                    &format!(
                        "{}{}",
                        prefix,
                        if body.is_empty() { m.brief() } else { body }
                    ),
                    26,
                )
            })
            .unwrap_or_else(|| "Open conversation".into());
        let preview = if !c.draft.trim().is_empty() {
            clip(c.draft.trim(), 26).replace(['\n', '\r'], " ")
        } else if !c.attachments.is_empty() {
            "Attachment".into()
        } else if c.reply.is_some() {
            "Reply".into()
        } else {
            preview
        };
        let stamp = latest.map_or("", |m| {
            if m.day == "Today" {
                m.time.as_str()
            } else {
                m.day.as_str()
            }
        });
        let mut bottom = row![
            text(format!(
                "{}{}{}",
                if self.layout().rank(c).is_some() {
                    "Pinned · "
                } else {
                    ""
                },
                if c.has_draft() { "Draft · " } else { "" },
                preview
            ))
            .font(font(c.unread > 0))
            .wrapping(text::Wrapping::None)
            .height(19)
            .size(13)
            .color(if c.unread > 0 { p.ink } else { p.muted })
            .width(Fill)
        ]
        .align_y(Center);
        if c.unread > 0 {
            bottom = bottom.push(
                container(text(c.unread).size(12).font(font(true)).color(Color::WHITE))
                    .padding([0, 5])
                    .width((c.unread.to_string().len() as f32 * 7.5 + 11.).max(20.))
                    .center_y(20)
                    .align_x(Center)
                    .style(panel(rgb(0x007db8), 10.)),
            );
        }
        let labels = column![
            row![
                text(clip(&c.name, if stamp.is_empty() { 22 } else { 17 }))
                    .wrapping(text::Wrapping::None)
                    .height(21)
                    .font(font(selected || c.unread > 0))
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
            self.face(self.main, &c.name, 44., c.photo.as_deref(), c.group),
            labels
        ]
        .spacing(11)
        .align_y(Center);
        row![
            button(
                container(content)
                    .clip(true)
                    .padding(iced::Padding::default().right(4))
                    .center_y(ROW_HEIGHT - 3.),
            )
            .padding(0)
            .width(Fill)
            .on_press(Msg::Select(i))
            .style(flat(
                if selected { p.active } else { p.side },
                if selected { p.active } else { p.field },
                8.,
            )),
            button(text("…").size(18).color(p.muted))
                .padding([5, 6])
                .style(flat(Color::TRANSPARENT, p.field, 6.))
                .on_press(Msg::Organize(Change::Menu(
                    (self.organization.menu != Some(i)).then_some(i)
                )))
        ]
        .align_y(Center)
        .into()
    }

    fn inbox_controls(&self, p: Colors) -> View<'static> {
        let chip = |label: String, change: Change, on: bool| {
            button(
                container(text(label).size(12).font(font(on)).color(if on {
                    p.blue
                } else {
                    p.ink
                }))
                .center_x(Fill),
            )
            .padding([5, 1])
            .width(Fill)
            .style(flat(
                if on { p.active } else { Color::TRANSPARENT },
                p.field,
                5.,
            ))
            .on_press(Msg::Organize(change))
        };
        let folder_row = |menu: Option<usize>| {
            let mut folders = row![].spacing(2);
            for (folder, name) in [
                (Folder::Work, "Work"),
                (Folder::Friends, "Friends"),
                (Folder::Teams, "Teams"),
            ] {
                let (change, on) = if let Some(i) = menu {
                    let on = self.layout().folder(&self.chats[i]) == folder;
                    (Change::File(if on { Folder::None } else { folder }), on)
                } else {
                    (
                        Change::Show(Filter::In(folder)),
                        self.organization.filter == Filter::In(folder),
                    )
                };
                folders = folders.push(chip(name.into(), change, on));
            }
            folders
        };
        if let Some(i) = self.organization.menu {
            let c = &self.chats[i];
            let pinned = self.layout().rank(c).is_some();
            let mut actions = row![chip(
                if pinned { "Unpin" } else { "Pin" }.into(),
                Change::Pin,
                false
            )];
            if pinned {
                actions = actions
                    .push(chip("Up".into(), Change::Move(true), false))
                    .push(chip("Down".into(), Change::Move(false), false));
            }
            let archived = self.layout().matches(c, Filter::Archive);
            return column![
                row![
                    text(clip(&c.name, 22))
                        .size(13)
                        .font(font(true))
                        .color(p.ink)
                        .width(Fill),
                    tool(
                        CLOSE,
                        "Close chat options",
                        Msg::Organize(Change::Menu(None)),
                        p
                    )
                ]
                .align_y(Center),
                actions.push(chip(
                    if archived { "Restore" } else { "Archive" }.into(),
                    Change::Archive,
                    false
                )),
                folder_row(Some(i)),
                text("New messages restore archived chats.")
                    .size(12)
                    .color(p.muted)
            ]
            .spacing(3)
            .into();
        }
        let mut tabs = row![].spacing(2);
        let counts = self.inbox_counts();
        for ((filter, name), count) in [
            (Filter::All, "All"),
            (Filter::Unread, "Unread"),
            (Filter::Direct, "DMs"),
            (Filter::Groups, "Groups"),
        ]
        .into_iter()
        .zip(counts)
        {
            let on = self.organization.filter == filter;
            let color = if on { p.blue } else { p.ink };
            tabs = tabs.push(
                button(
                    container(
                        column![
                            text(count.to_string())
                                .size(15)
                                .font(font(true))
                                .color(color),
                            text(name).size(12).color(color)
                        ]
                        .align_x(Center),
                    )
                    .center_x(Fill),
                )
                .width(Fill)
                .padding([4, 0])
                .style(flat(
                    if on { p.active } else { Color::TRANSPARENT },
                    p.field,
                    6.,
                ))
                .on_press(Msg::Organize(Change::Show(filter))),
            );
        }
        column![
            tabs,
            folder_row(None).push(
                chip(
                    format!("Archive {}", counts[4]),
                    Change::Show(Filter::Archive),
                    self.organization.filter == Filter::Archive
                )
                .width(76)
            )
        ]
        .spacing(3)
        .into()
    }

    fn rail(&self, p: Colors) -> View<'_> {
        let heading: View<'_> = if self.fx.pulling || self.fx.refreshing {
            text(if self.fx.pulling {
                "Release to refresh"
            } else {
                "Refreshing…"
            })
            .size(17)
            .font(font(true))
            .color(p.ink)
            .into()
        } else {
            row![
                mascot(self.dark, 34.),
                text(branding::NAME).size(25).font(font(true)).color(p.ink),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        };
        let header = row![
            heading,
            space().width(Fill),
            tool(
                plans::CALENDAR,
                "My Calendar",
                calendar::msg(calendar::Op::Open(true)),
                p
            ),
            tool(
                "M2 12l5 5L18 6M10 15l3 3L23 8",
                "Mark all read",
                Msg::Desk(Cmd::MarkAll),
                p
            ),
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
                    .style(styles::text)
                    .into()
            }
        ]
        .spacing(9)
        .align_y(Center);
        let top = container(
            column![
                header,
                container(search).padding([10, 12]).style(panel(p.base, 7.)),
                self.inbox_controls(p)
            ]
            .spacing(13),
        )
        .padding([16, 18]);
        let filtered = self.filtered();
        let list: View<'_> = if filtered.is_empty() {
            container(text("No matching chats").size(14).color(p.muted))
                .padding(16)
                .into()
        } else {
            let keys = filtered.clone();
            Element::new(List {
                seek: None,
                len: filtered.len(),
                fixed: Some(ROW_HEIGHT),
                measure: None,
                revision: 0,
                key: Box::new(move |j| {
                    let i = keys[j];
                    let c = &self.chats[i];
                    hash((
                        self.epoch,
                        i,
                        self.dark,
                        c.revision,
                        c.unread,
                        (&c.draft, !c.attachments.is_empty(), c.reply.is_some()),
                        self.layout().rank(c).is_some(),
                        self.organization.menu == Some(i),
                        self.desktop.open && self.current == i,
                        self.scale(self.main).to_bits(),
                    ))
                }),
                build: Box::new(move |j| {
                    let i = filtered[j];
                    self.chat_row(i, &self.chats[i], self.desktop.open && self.current == i, p)
                }),
                from_bottom: false,
                prefetch: None,
            })
        };
        let mut footer = column![].spacing(4);
        if self.fx.reconnecting {
            footer = footer.push(text("Reconnecting…").size(12).color(p.muted));
        }
        if !self.status.is_empty() {
            footer = footer.push(text(&self.status).size(13).color(p.muted));
        }
        if self.active.caps.edit_profile && self.pending.is_none() && !self.busy {
            footer = footer.push(if self.desktop.account.saving {
                text("Saving account profile…")
                    .size(13)
                    .color(p.muted)
                    .into()
            } else {
                action(
                    "Edit account profile",
                    Msg::AccountEdit(crate::app::profile::Edit::Open),
                    p,
                )
            });
            footer = footer.push(action(
                "Campus",
                crate::app::campus::msg(crate::app::campus::Op::Browse(
                    chat_service::campus::Tab::Groups,
                )),
                p,
            ));
        }
        if self.pending.is_some() || self.previous.is_some() {
            let user = &self.pending.as_ref().unwrap_or(&self.active).me;
            footer = footer.push(
                row![
                    self.face(self.main, &user.name, 34., user.photo.as_deref(), false),
                    container(
                        text(&user.name)
                            .color(p.ink)
                            .font(font(true))
                            .size(15)
                            .wrapping(text::Wrapping::None)
                    )
                    .clip(true)
                    .width(Fill),
                ]
                .align_y(Center)
                .spacing(10),
            );
            let mut links = row![].align_y(Center);
            if !self.busy {
                links = links.push(action("Sign out", Msg::Logout, p));
            }
            footer = footer
                .push(links.push(policy_links(p)))
                .push(text("powered by GroupMe®").size(11).color(p.muted));
        } else if !self.busy {
            let mut actions = row![
                text("Local only").size(14).color(p.muted),
                space().width(Fill)
            ]
            .align_y(Center);
            if self.connect.is_some() {
                actions = actions.push(action("Sign in with GroupMe", Msg::Welcome(true), p));
            }
            footer = footer
                .push(policy_links(p))
                .push(actions)
                .push(text(&self.active.me.name).size(12).color(p.muted));
        }
        container(column![
            top,
            Element::new(crate::motion::Pull {
                at_top: self.sidebar.offset <= 1.,
                child: scrollable(container(list).padding([0, 9]).width(Fill))
                    .height(Fill)
                    .direction(rail_direction())
                    .style(rail_style)
                    .id("chats")
                    .on_scroll(|v| Msg::SidebarScrolled(v.absolute_offset().y, v.bounds().height))
                    .into()
            }),
            line(p),
            container(footer).padding([12, 20])
        ])
        .width(if self.desktop.narrow {
            Fill
        } else {
            iced::Length::Fixed(if self.desktop.compact_header {
                278.
            } else {
                316.
            })
        })
        .height(Fill)
        .style(panel(p.side, 0.))
        .into()
    }

    fn glyph(&self, which: &Icon, size: f32, p: Colors) -> View<'static> {
        self.fading_glyph(which, size, p, 1.)
    }
    fn fading_glyph(&self, which: &Icon, size: f32, p: Colors, alpha: f32) -> View<'static> {
        match which {
            Icon::Power(pack, n) => match self.active.service.power_image(*pack, *n) {
                Some(Media::Remote(key)) => self.pool.faded(key, size, alpha),
                Some(Media::Illustration(bytes)) => svg(svg::Handle::from_memory(bytes))
                    .opacity(alpha)
                    .width(size)
                    .height(size)
                    .into(),
                _ => text("◇").size(size).color(p.blue).into(),
            },
            Icon::Unicode(s) if s == "❤️" || s == "❤" => {
                icon(HEART, rgb(0xeb5871).scale_alpha(alpha), size * 0.85, true)
            }
            Icon::Unicode(s) => container(
                text(s.clone())
                    .font(if cfg!(windows) {
                        Font::with_name("Segoe UI Emoji")
                    } else {
                        Font::DEFAULT
                    })
                    .shaping(text::Shaping::Advanced)
                    .size(size * 0.8)
                    .color(p.ink.scale_alpha(alpha)),
            )
            .center(size)
            .into(),
        }
    }
    fn entry(&self, id: Id, i: usize, j: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let e = &c.entries[j];
        use chat_service::MessageKind as K;
        if e.span == 0 {
            return space().height(0).into();
        }
        if let K::Plan(key) = &e.kind {
            let mut out = column![].align_x(Center).width(Fill).spacing(6);
            if j == 0 || e.day != c.entries[j - 1].day {
                out = out.push(text(e.day.clone()).size(12).color(p.muted));
            }
            return container(out.push(self.plan_inline(id, i, key, &e.body, p)))
                .padding([6, 12])
                .into();
        }
        if !e.can_reply() {
            let mut events = column![].spacing(5).align_x(Center).width(Fill);
            if j == 0 || e.day != c.entries[j - 1].day {
                events = events.push(text(e.day.clone()).size(12).color(p.muted))
            }
            if e.span > 1 {
                let verb = match e.kind {
                    K::Joined => "joined the group",
                    K::Left => "left the group",
                    _ => "were removed",
                };
                let summary = format!(
                    "{} people {verb}  {}",
                    e.span,
                    if e.expanded { "⌃" } else { "⌄" }
                );
                events = events.push(
                    button(text(summary).size(13).color(p.blue))
                        .padding([5, 12])
                        .style(flat(p.field, p.active, 14.))
                        .on_press(Msg::Expand(i, e.id.clone())),
                );
                if e.expanded {
                    for row in c.entries.range(j..j + e.span) {
                        events =
                            events.push(text(row.body.clone()).size(13).center().color(p.muted))
                    }
                }
            } else if e.kind == K::Deleted {
                events = events
                    .push(
                        row![
                            text(e.name.clone())
                                .font(font(true))
                                .size(13)
                                .color(p.muted),
                            text(e.time.clone()).size(12).color(p.muted)
                        ]
                        .spacing(10)
                        .align_y(Center)
                        .width(Fill),
                    )
                    .push(
                        row![
                            icon("M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15", p.muted, 15., false),
                            text("Message deleted").size(14).color(p.muted)
                        ]
                        .width(Fill)
                        .spacing(7)
                        .align_y(Center),
                    );
            } else {
                events = events.push(text(e.body.clone()).size(13).center().color(p.muted))
            }
            return container(events)
                .padding(iced::Padding::default().bottom(16))
                .width(Fill)
                .into();
        }
        let mut line1 = row![
            container(
                text(clip(&e.name, 32))
                    .wrapping(text::Wrapping::None)
                    .size(14)
                    .font(font(true))
                    .color(if e.mine { p.blue } else { p.ink })
            )
            .clip(true)
            .max_width(169)
            .height(20),
            text(e.time.clone()).size(12).color(p.muted),
        ]
        .spacing(9)
        .align_y(Center);
        if e.mine {
            line1 = line1.push(
                container(space())
                    .width(5)
                    .height(5)
                    .style(panel(p.blue, 3.)),
            );
        }
        let mut content = column![line1].spacing(1).width(Fill);
        if let Some(r) = &e.reply {
            content = content.push(self.quote_preview(i, id, r, p))
        }
        if !e.body.is_empty() {
            content = content.push(self.rich_body(e, p));
        }
        for m in e.media.iter().chain(&e.extra_images) {
            content = content.push(self.message_media(id, i, m, e, p));
        }
        for url in e
            .urls
            .iter()
            .filter(|u| !e.links.iter().any(|l| l.url == **u))
            .chain(e.links.iter().map(|l| &l.url))
        {
            let info = e
                .links
                .iter()
                .find(|l| l.url == *url)
                .or_else(|| self.fx.previews.get(url).and_then(Option::as_ref));
            let Some(target) = web_url(url) else { continue };
            let domain = url::Url::parse(&target)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            let title = info
                .map(|l| l.title.as_str())
                .filter(|x| !x.is_empty())
                .unwrap_or(url);
            let mut labels = column![
                text(clip(&domain, 44)).size(12).color(p.blue).height(16),
                text(clip(title, 66))
                    .size(14)
                    .color(p.ink)
                    .font(font(true))
                    .height(19)
                    .wrapping(text::Wrapping::None)
            ]
            .width(Fill)
            .spacing(3);
            if let Some(link) = info
                && !link.description.is_empty()
            {
                labels = labels.push(
                    text(clip(&link.description, 128))
                        .color(p.muted)
                        .size(13)
                        .height(34),
                )
            }
            let mut inner = row![
                container(space())
                    .width(3)
                    .height(74)
                    .style(panel(p.blue, 2.))
            ]
            .align_y(Center)
            .spacing(10);
            if let Some(m) = info.and_then(|l| l.image.as_ref()) {
                inner = inner.push(self.thumb(m, 72.));
            }
            if let Some(external) = info.and_then(|l| l.external_thumbnail.as_ref()) {
                let host = url::Url::parse(external)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
                inner = inner.push(
                    button(
                        column![
                            icon(PHOTO, p.blue, 22., false),
                            text("Load image").size(11).color(p.blue),
                            text(clip(&host, 13)).size(10).color(p.muted)
                        ]
                        .align_x(Center)
                        .spacing(3),
                    )
                    .padding(5)
                    .style(flat(p.base, p.rule, 6.))
                    .on_press(Msg::LoadThumbnail(url.clone())),
                );
            }
            let card = button(
                container(inner.push(container(labels).width(Fill).clip(true)))
                    .max_width(420)
                    .height(76)
                    .clip(true),
            )
            .padding(8)
            .style(flat(p.field, p.active, 9.))
            .on_press(Msg::Url(target));
            let key = url.clone();
            content = if info.is_some() {
                content.push(card)
            } else {
                content.push(iced::widget::sensor(card).on_show(move |_| Msg::Preview(key.clone())))
            };
        }
        if !e.reactions.is_empty() {
            let mut reactions = row![].spacing(5).align_y(Center);
            for r in &e.reactions {
                reactions = reactions.push(
                    mouse_area(
                        button(
                            row![
                                self.glyph(&r.icon, 18., p),
                                text(r.count)
                                    .size(12)
                                    .color(if r.mine { p.blue } else { p.ink })
                            ]
                            .align_y(Center)
                            .spacing(5),
                        )
                        .padding([3, 8])
                        .style(flat(if r.mine { p.active } else { p.field }, p.rule, 10.))
                        .on_press_maybe(
                            self.active
                                .caps
                                .like
                                .then(|| Msg::React(i, e.id.clone(), r.icon.clone())),
                        ),
                    )
                    .on_enter(Msg::Hover(id, i, e.id.clone(), r.icon.clone(), true))
                    .on_exit(Msg::Hover(
                        id,
                        i,
                        e.id.clone(),
                        r.icon.clone(),
                        false,
                    )),
                );
            }
            content = content.push(reactions.wrap());
        }
        let name = if e.mine {
            &self.active.me.name
        } else {
            &e.name
        };
        let photo = if e.mine && !c.group {
            self.active.me.photo.as_deref()
        } else {
            e.photo.as_deref().or({
                if e.mine {
                    self.active.me.photo.as_deref()
                } else {
                    None
                }
            })
        };
        let head = self.face(id, name, 36., photo, false);
        let head: View<'static> = if matches!(e.author.as_str(), "system" | "" | "0") {
            head
        } else {
            button(head)
                .padding(0)
                .style(styles::text)
                .on_press(Msg::Desk(Cmd::Profile(
                    id,
                    chat_service::User {
                        id: e.author.clone(),
                        name: name.clone(),
                        photo: photo.map(String::from),
                    },
                )))
                .into()
        };
        let body = row![head, container(content).clip(true).width(Fill)].spacing(12);
        let body: View<'static> = if self.active.caps.like {
            let pressed = e
                .reactions
                .iter()
                .any(|r| r.mine && r.icon == c.default_reaction);
            let glyph = if c.default_reaction == Icon::default() {
                icon(
                    HEART,
                    if pressed { rgb(0xed5d77) } else { p.muted },
                    16.,
                    pressed,
                )
            } else {
                self.glyph(&c.default_reaction, 18., p)
            };
            let tools = row![
                button(icon(
                    "M10 5L3 12l7 7v-4q8 0 11 5Q21 9 10 9Z",
                    p.muted,
                    17.,
                    false
                ))
                .padding(6)
                .style(flat(Color::TRANSPARENT, p.active, 7.))
                .on_press(Msg::Desk(Cmd::Reply(id, i, e.id.clone()))),
                button(container(glyph).center(20))
                    .padding(5)
                    .style(flat(Color::TRANSPARENT, p.field, 7.))
                    .on_press(Msg::React(i, e.id.clone(), c.default_reaction.clone())),
                button(icon(SMILE, p.muted, 17., false))
                    .padding(6)
                    .style(flat(Color::TRANSPARENT, p.field, 7.))
                    .on_press(Msg::Picker(id, Some(e.id.clone())))
            ]
            .align_y(Center);
            iced::widget::hover(
                body,
                container(container(tools).style(panel(p.field, 7.))).align_right(Fill),
            )
        } else {
            body.into()
        };
        let mut rows = column![].spacing(14);
        if j == 0 || e.day != c.entries[j - 1].day {
            rows = rows.push(
                row![
                    line(p),
                    text(e.day.clone()).size(12).color(p.muted),
                    line(p)
                ]
                .align_y(Center)
                .spacing(12),
            );
        }
        tab::row(
            mouse_area(
                container(rows.push(body))
                    .clip(true)
                    .padding(iced::Padding::default().bottom(19))
                    .width(Fill),
            )
            .on_right_press(Msg::Menu(id, e.id.clone(), e.menu_text())),
            e.id.clone(),
            Msg::KeyMenu(id),
        )
    }
    fn timeline(&self, id: Id, i: usize, p: Colors) -> View<'_> {
        let c = &self.chats[i];
        if !c.loaded && c.loading {
            let mut placeholders = column![].spacing(31);
            for w in [192., 248., 168., 222.] {
                let bar = |width| {
                    container(space())
                        .width(width)
                        .height(11)
                        .style(panel(p.field, 6.))
                };
                placeholders = placeholders.push(
                    row![
                        container(space()).center(36).style(panel(p.field, 18.)),
                        column![bar(95.), bar(w)].spacing(10)
                    ]
                    .spacing(12),
                );
            }
            return container(placeholders)
                .align_bottom(Fill)
                .width(Fill)
                .padding(26)
                .into();
        }
        if c.entries.is_empty() || !c.loaded {
            return container(
                text(if c.notice.is_empty() {
                    "No messages"
                } else {
                    "Unable to load messages"
                })
                .size(14)
                .color(p.muted),
            )
            .center(Fill)
            .into();
        }
        let day = move |j: usize| j == 0 || c.entries[j - 1].day != c.entries[j].day;
        let mut seek = None;
        let jump = self.fx.jumps.get(&id).map(|(serial, target)| {
            let distance = target
                .as_ref()
                .and_then(|mid| c.entries.iter().position(|m| m.id == *mid))
                .map(|j| {
                    let d = std::rc::Rc::new(std::cell::Cell::new(0.));
                    seek = Some((j, d.clone()));
                    d
                });
            (*serial, distance)
        });
        let list: View<'_> = Element::new(List {
            seek,
            len: c.entries.len(),
            fixed: None,
            revision: hash((self.epoch, i, c.revision)),
            measure: Some(Box::new(move |j| (&c.entries[j].height, day(j)))),
            key: Box::new(move |j| {
                let e = &c.entries[j];
                hash((
                    self.epoch,
                    i,
                    c.snapshot,
                    &e.id,
                    e.version,
                    e.mine
                        .then_some((&self.active.me.name, &self.active.me.photo)),
                    day(j),
                    c.boundary.as_ref() == Some(&e.id),
                    self.dark,
                    self.scale(id).to_bits(),
                ))
            }),
            build: Box::new(move |j| {
                let entry = self.entry(id, i, j, p);
                if c.boundary.as_ref() == Some(&c.entries[j].id) {
                    column![
                        row![
                            line(p),
                            text("Unread messages")
                                .size(12)
                                .font(font(true))
                                .color(p.blue),
                            line(p)
                        ]
                        .align_y(Center)
                        .spacing(8),
                        entry
                    ]
                    .spacing(6)
                    .into()
                } else {
                    entry
                }
            }),
            from_bottom: false,
            prefetch: (c.more && !c.paging && !c.loading && !c.page_error)
                .then_some(Msg::Older(self.epoch, i)),
        });
        let mut rows = column![];
        if c.page_error {
            rows = rows.push(action(
                "Couldn’t load earlier messages · Retry",
                Msg::Older(self.epoch, i),
                p,
            ));
        } else if c.paging {
            rows = rows.push(
                container(text("Loading earlier messages…").size(13).color(p.muted))
                    .center_x(Fill)
                    .height(26),
            );
        }
        rows = rows.push(list);
        if let Some(pending) = &c.pending {
            rows = rows.push(self.pending_row(id, i, pending, p));
        }
        let mut history = scrollable(
            container(rows)
                .padding(iced::Padding::new(0.).left(22).right(19).top(18))
                .width(Fill),
        )
        .height(Fill)
        .direction(rail_direction())
        .style(rail_style)
        .anchor_bottom();
        if id == self.main {
            history = history.id("thread");
        } else {
            history = history.id(format!("thread-{i}"));
        }
        let track: View<'_> = Element::new(crate::motion::Thread {
            child: history.into(),
            id,
            chat: i,
            epoch: self.epoch,
            tail: c.tail,
            pointers: self.fx.pointers.clone(),
            offsets: self.fx.offsets.clone(),
            restore: self.fx.restore.get(&id).copied(),
            return_offset: self.fx.returns.get(&id).cloned(),
            jump,
        });
        let mut view = stack![track];
        if self.fx.away.contains(&id) && !self.fx.moving.contains(&id) {
            let bg = if c.unread > 0 {
                rgb(0x007fbe)
            } else {
                rgb(0x626d79)
            };
            let arrow = button(icon("M12 4v16M5 13l7 7 7-7", Color::WHITE, 21., false))
                .on_press(Msg::Bottom(id))
                .padding(10)
                .style(flat(bg, rgb(0x168ac3), 24.));
            view = view.push(
                container(arrow)
                    .padding([
                        12,
                        if id == self.main && self.desktop.narrow {
                            14
                        } else {
                            28
                        },
                    ])
                    .align_right(Fill)
                    .align_bottom(Fill),
            );
        }
        view.into()
    }
    fn picker_view(&self, id: Id, target: &Option<String>, p: Colors) -> View<'static> {
        let i = self.index(id);
        let choose = |icon: Icon| match target {
            Some(mid) => Msg::React(i, mid.clone(), icon),
            None => Msg::Insert(i, icon),
        };
        let term = self.fx.picker_search.trim().to_lowercase();
        let title = if target.is_some() {
            "React to message"
        } else {
            "Emoji"
        };
        let mut content = column![
            row![
                text(title).size(17).font(font(true)).color(p.ink),
                space().width(Fill),
                tool(CLOSE, "Close", Msg::Dismiss, p)
            ]
            .align_y(Center),
            container(
                row![
                    icon(SEARCH, p.muted, 16., false),
                    text_input("Search emoji and PowerUps", &self.fx.picker_search)
                        .id("emoji-search")
                        .on_input(Msg::EmojiSearch)
                        .style(input(p))
                        .padding(0)
                        .size(14)
                ]
                .align_y(Center)
                .spacing(9)
            )
            .padding([8, 10])
            .style(panel(p.base, 7.))
        ]
        .spacing(8);
        let mut choices = row![].spacing(3);
        let mut count = 0;
        for (value, name) in [
            ("❤️", "heart love"),
            ("👍", "thumbs up like"),
            ("🤣", "laugh lol"),
            ("🎉", "party celebrate"),
            ("🔥", "fire hot"),
            ("😮", "surprise wow"),
            ("👀", "eyes"),
            ("😭", "cry sad"),
            ("🥺", "plead"),
            ("🙏", "pray thanks"),
            ("💀", "skull"),
            ("🫶", "hands heart"),
            ("🤬", "angry"),
            ("💅", "nails"),
            ("🫠", "melt smile"),
        ] {
            if !name.contains(&term) && !value.contains(&term) {
                continue;
            }
            let item = Icon::Unicode(value.into());
            count += 1;
            choices = choices.push(
                button(self.glyph(&item, 28., p))
                    .padding(5)
                    .style(flat(p.side, p.active, 6.))
                    .on_press(choose(item)),
            );
        }
        if count > 0 {
            content = content.push(choices.wrap())
        }
        if let Some(pack) = self.packs.get(self.pack) {
            let n = self.packs.len();
            let label = if term.is_empty() {
                format!("PowerUps  ·  {}", clip(&pack.name, 18))
            } else {
                "Search results".into()
            };
            content = content.push(line(p)).push(
                row![
                    action("‹", Msg::Pack((self.pack + n - 1) % n), p),
                    text(label).color(p.ink).size(14).width(Fill),
                    action("›", Msg::Pack((self.pack + 1) % n), p)
                ]
                .align_y(Center),
            );
            let mut grid = row![].spacing(3);
            let mut rail = row![].spacing(5);
            let mut hits = 0;
            for (index, category) in self.packs.iter().enumerate() {
                let image = if let Some(url) = &category.cover {
                    self.pool.view(
                        format!("pack-{}:{url}", if self.dark { "light" } else { "dark" }),
                        None,
                        26.,
                        26.,
                        false,
                    )
                } else {
                    self.glyph(&Icon::Power(category.id, 0), 26., p)
                };
                rail = rail.push(tooltip(
                    button(image)
                        .padding(6)
                        .style(flat(
                            if index == self.pack && term.is_empty() {
                                p.active
                            } else {
                                p.side
                            },
                            p.field,
                            9.,
                        ))
                        .on_press(Msg::Pack(index)),
                    container(text(category.name.clone()).size(12).color(p.ink))
                        .padding(5)
                        .style(panel(p.field, 5.)),
                    tooltip::Position::Top,
                ));
                if term.is_empty() && index != self.pack {
                    continue;
                }
                let all = category.name.to_lowercase().contains(&term);
                for (j, label) in category.labels.iter().enumerate() {
                    if !all && !label.to_lowercase().contains(&term) {
                        continue;
                    }
                    hits += 1;
                    let icon = Icon::Power(category.id, j as u32);
                    grid = grid.push(tooltip(
                        button(self.glyph(&icon, 36., p))
                            .padding(5)
                            .style(flat(p.side, p.active, 6.))
                            .on_press(choose(icon)),
                        container(text(label.clone()).size(12).color(p.ink))
                            .style(panel(p.field, 5.))
                            .padding(4),
                        tooltip::Position::FollowCursor,
                    ));
                }
            }
            if hits == 0 {
                grid = grid.push(text("No matching PowerUps").size(14).color(p.muted))
            }
            content = content
                .push(
                    scrollable(grid.wrap())
                        .id("emoji-grid")
                        .height(if id == self.main { 146 } else { 90 })
                        .style(rail_style)
                        .direction(rail_direction()),
                )
                .push(line(p))
                .push(
                    scrollable(rail)
                        .id("emoji-rail")
                        .width(Fill)
                        .height(48)
                        .direction(scrollable::Direction::Horizontal(
                            scrollable::Scrollbar::default().width(4).scroller_width(4),
                        ))
                        .style(rail_style),
                );
        } else if self.catalog_pending {
            content = content.push(text("Loading PowerUps…").size(13).color(p.muted))
        }
        container(content)
            .width(390)
            .padding(14)
            .style(panel(p.side, 16.))
            .into()
    }
    fn conversation(&self, id: Id, p: Colors) -> View<'_> {
        let i = self.index(id);
        let c = &self.chats[i];
        let narrow = id == self.main && self.desktop.narrow;
        let wide = id == self.main && self.desktop.wide;
        let compact = id == self.main && (self.desktop.compact_header || narrow);
        let mut start = row![];
        if narrow {
            start = start.push(tool(
                "M20 12H4M11 5l-7 7 7 7",
                "Back to chats",
                Msg::Desk(Cmd::Back),
                p,
            ));
        }
        let mut header = start
            .push(if c.group && !wide && !narrow {
                let photo = if c.photo.is_some() {
                    self.face(id, &c.name, 42., c.photo.as_deref(), false)
                } else {
                    avatar(&c.name, 42., c.avatar, false)
                };
                clickable(photo, Msg::Desk(Cmd::Info(id, i)))
            } else {
                self.portrait(id, &c.name, 42., c.avatar, c.photo.as_deref())
            })
            .push(
                column![
                    {
                        let label = container(
                            text(clip(&c.name, if compact { 15 } else { 56 }))
                                .wrapping(text::Wrapping::None)
                                .font(font(true))
                                .size(if compact { 16 } else { 18 })
                                .color(p.ink),
                        )
                        .clip(true)
                        .height(25)
                        .width(Fill);
                        if wide {
                            View::from(label)
                        } else {
                            View::from(
                                button(label)
                                    .width(Fill)
                                    .padding(0)
                                    .style(flat(Color::TRANSPARENT, p.field, 5.))
                                    .on_press(Msg::Desk(Cmd::Info(id, i))),
                            )
                        }
                    },
                    self.member_button(id, i, p)
                ]
                .width(Fill)
                .spacing(2),
            )
            .spacing(if compact { 6 } else { 11 })
            .align_y(Center);
        if !compact && (self.previous.is_some() || !self.active.caps.send) {
            header = header.push(tool(REFRESH, "Refresh messages", Msg::Refresh(i), p));
        }
        if id == self.main && !compact {
            header = header.push(tool(POP, "Open in new window  ·  Ctrl O", Msg::Pop, p));
        }
        if !wide {
            if c.group {
                header = header.push(tool(
                    manage::SETTINGS,
                    "Group settings",
                    Msg::Manage(crate::app::manage::Edit::Open(
                        id,
                        i,
                        crate::app::manage::Page::Settings,
                    )),
                    p,
                ))
            }
            header = header.push(tool(
                attachments::GALLERY,
                "Gallery",
                Msg::View(Action::Gallery(id)),
                p,
            ));
        }
        if id == self.main && !compact {
            header = header.push(tool(CLOSE, "Close chat", Msg::Desk(Cmd::Back), p));
        }
        let history = self.timeline(id, i, p);
        let mut footer = column![].spacing(8);
        if self.desktop.seeking.contains_key(&id) {
            footer = footer.push(
                text("Finding original message…   Esc to cancel")
                    .size(13)
                    .color(p.muted),
            )
        } else {
            if let Some(error) = self.fx.jump_error.get(&id) {
                footer = footer.push(text(*error).size(13).color(p.muted));
            }
            let mut nav = row![].align_y(Center);
            if self.fx.returns.contains_key(&id) {
                nav = nav.push(action("Return", Msg::Desk(Cmd::Return(id)), p));
            }
            if c.unread > 0 || c.reminder.is_some() {
                nav = nav
                    .push(action("First unread", Msg::Desk(Cmd::CatchUp(id, i)), p))
                    .push(action("Latest", Msg::Bottom(id), p));
            }
            if c.unread > 0 || c.reminder.is_some() || self.fx.returns.contains_key(&id) {
                footer = footer.push(nav);
            }
        }
        if !c.notice.is_empty() {
            footer = footer.push(text(&c.notice).size(14).color(p.muted));
        }
        if !c.can_post(&self.active.me.id) {
            footer = footer.push(
                text("Only admins can post in this announcement group.")
                    .color(p.muted)
                    .size(13),
            );
        } else if !self.active.caps.send {
            footer = footer.push(
                text("Read only  ·  Refresh for updates")
                    .color(p.muted)
                    .size(13),
            );
        } else {
            footer = footer.push(self.compose_box(id, i, c, p));
        }
        container(column![
            container(header).padding([14, if compact { 8 } else { 16 }]),
            line(p),
            container(
                container(column![
                    history,
                    container(footer).padding([14, if narrow { 8 } else { 22 }])
                ])
                .max_width(800)
                .width(Fill)
            )
            .center_x(Fill)
            .height(Fill)
        ])
        .style(panel(p.base, 0.))
        .width(Fill)
        .height(Fill)
        .into()
    }

    pub fn view(&self, id: Id) -> View<'_> {
        let p = Colors::new(self.dark);
        let confirm = id == self.main && self.confirm_logout;
        if self.welcome || (id == self.main && self.legal.is_some()) {
            let base = tab::layer(id, self.welcome_view(p), !confirm);
            return if confirm {
                stack![base, welcome::sign_out(id, p)].into()
            } else {
                base
            };
        }
        let d = &self.desktop;
        let active = (id != self.main || d.open || d.transition.is_some())
            && self.index(id) < self.chats.len();
        let empty = || -> View<'_> {
            container(
                column![
                    mascot(self.dark, 88.),
                    text(format!(
                        "You look great today, {}",
                        self.active
                            .me
                            .name
                            .split_whitespace()
                            .next()
                            .unwrap_or("friend")
                    ))
                    .center()
                    .size(24)
                    .font(font(true))
                    .color(p.ink),
                    text("Pop open a chat to start the conversation")
                        .size(15)
                        .center()
                        .color(p.muted)
                ]
                .spacing(10)
                .align_x(Center),
            )
            .padding(24)
            .center(Fill)
            .style(panel(p.base, 0.))
            .into()
        };
        let chat = || self.conversation(id, p);
        let base: View<'_> = if id == self.main && d.narrow {
            let mut scene = stack![if d.open && d.transition.is_none() {
                View::from(space().width(Fill).height(Fill))
            } else {
                self.rail(p)
            }];
            if active {
                scene = scene.push(crate::motion::slide(opaque(chat()), d.slide_offset()))
            }
            scene.into()
        } else if id == self.main {
            let divider = || {
                container(space())
                    .height(Fill)
                    .width(1)
                    .style(panel(p.rule, 0.))
            };
            // Keep the advancing edge behind the fixed chat rail. The details
            // pane travels with the timeline, so neither has to reflow.
            let mut scene = stack![if active && d.transition.is_none() {
                View::from(space().width(Fill).height(Fill))
            } else {
                empty()
            }]
            .clip(true);
            if active {
                let mut panes = row![chat()].width(Fill).height(Fill);
                if d.wide {
                    panes = panes
                        .push(divider())
                        .push(self.info_rail(id, self.current, p));
                }
                scene = scene.push(crate::motion::slide(opaque(panes), d.slide_offset()));
            }
            row![self.rail(p), divider(), scene].into()
        } else if active {
            chat()
        } else {
            empty()
        };
        let dialog = d.panel.as_ref().is_some_and(|(w, _, _)| *w == id);
        let modal = confirm
            || (id == self.main && d.calendar.open)
            || self.layers.open(id)
            || dialog
            || self.picker.as_ref().is_some_and(|x| x.0 == id)
            || self.fx.menu.as_ref().is_some_and(|x| x.0 == id);
        let mut scene = stack![tab::layer(id, base, !modal)];
        if !confirm && id == self.main && d.calendar.open {
            return scene.push(tab::layer(id, self.agenda(p), true)).into();
        }
        if id == self.main
            && !modal
            && let Some(alert) = d.calendar.alerts.last()
        {
            scene = scene.push(
                container(opaque(
                    container(
                        row![
                            text(alert.clone()).width(Fill).color(p.ink),
                            action("Dismiss", calendar::msg(calendar::Op::Dismiss), p)
                        ]
                        .align_y(Center),
                    )
                    .max_width(480)
                    .padding(12)
                    .style(panel(p.active, 12.)),
                ))
                .padding(12)
                .center_x(Fill),
            );
        }
        if confirm {
            return scene.push(welcome::sign_out(id, p)).into();
        }
        if let Some((window, target)) = &self.picker
            && id == *window
        {
            let overlay = mouse_area(
                container(opaque(self.picker_view(id, target, p)))
                    .center(Fill)
                    .style(panel(Color::from_rgba(0., 0., 0., 0.3), 0.)),
            )
            .on_press(Msg::Dismiss);
            scene = scene.push(tab::layer(id, opaque(overlay), true));
        }

        if self.layers.galleries.contains(&id) {
            scene = scene.push(tab::layer(
                id,
                self.gallery_view(id, p),
                !self.layers.images.contains_key(&id) && !self.layers.playing(id),
            ));
        }
        if let Some((w, which, time)) = &d.panel
            && *w == id
        {
            let t = (time.elapsed().as_secs_f32() / 0.18).min(1.);
            scene = scene.push(tab::layer(
                id,
                self.dialog(id, which, 1. - (1. - t).powi(3), p),
                !self.layers.images.contains_key(&id),
            ));
        }
        if let Some(viewer) = self.layers.images.get(&id) {
            scene = scene.push(tab::layer(id, self.lightbox(id, viewer, p), true));
        }
        use iced::widget::pin;
        let bounds = self
            .fx
            .pointers
            .borrow()
            .get(&id)
            .map(|p| p.1)
            .unwrap_or_default();
        if let Some((w, pt, i, mid, icon)) = &self.fx.hover
            && *w == id
            && self.showing(id, *i)
            && self.desktop.panel.is_none()
            && !self.layers.open(id)
            && self.picker.is_none()
        {
            let c = &self.chats[*i];
            if let Some(reaction) = c
                .entries
                .iter()
                .find(|m| m.id == *mid)
                .and_then(|m| m.reactions.iter().find(|r| r.icon == *icon))
            {
                let names = Element::new(List {
                    seek: None,
                    len: reaction.users.len(),
                    fixed: Some(33.),
                    measure: None,
                    revision: 0,
                    key: Box::new(move |j| {
                        hash((
                            &reaction.users[j],
                            self.dark,
                            c.revision,
                            c.members.is_some(),
                            c.loading_members,
                            self.scale(id).to_bits(),
                        ))
                    }),
                    build: Box::new(move |j| self.reactor(id, c, &reaction.users[j], p)),
                    from_bottom: false,
                    prefetch: None,
                });
                let height = (reaction.users.len() as f32 * 33. + 18.).min(212.);
                let tooltip = container(scrollable(names).height(height - 16.).style(rail_style))
                    .padding(8)
                    .width(222)
                    .style(panel(p.field, 10.));
                scene = scene.push(
                    pin(mouse_area(opaque(tooltip))
                        .on_enter(Msg::KeepHover)
                        .on_exit(Msg::LeaveHover))
                    .x(pt.x.min(bounds.width - 232.).max(0.))
                    .y(if pt.y >= height + 8. {
                        pt.y - height - 8.
                    } else {
                        (pt.y + 8.).min(bounds.height - height).max(0.)
                    }),
                );
            }
        }
        if let Some((w, pt, chosen, time)) = &self.fx.burst
            && *w == id
        {
            let t = (time.elapsed().as_secs_f32() / 0.64).min(1.);
            let size = 23. + 25. * t.sqrt();
            scene = scene.push(
                pin(self.fading_glyph(chosen, size, p, 1. - t * t))
                    .x((pt.x - size / 2.).max(0.))
                    .y((pt.y - size - 62. * t).max(0.)),
            );
        }
        if let Some((w, pt, mid, body)) = &self.fx.menu
            && *w == id
        {
            let i = self.index(id);
            let mut items = column![action(
                "Reply",
                Msg::Desk(Cmd::Reply(id, i, mid.clone())),
                p
            )];
            let mut count = 3;
            // The hover tools are mouse-first; repeat them here for keyboard users.
            if self.active.caps.like {
                count += 2;
                let c = &self.chats[i];
                items = items
                    .push(action(
                        "React",
                        Msg::React(i, mid.clone(), c.default_reaction.clone()),
                        p,
                    ))
                    .push(action(
                        "Add reaction",
                        Msg::Picker(id, Some(mid.clone())),
                        p,
                    ));
            }
            items = items.push(action(
                "Mark unread",
                Msg::Desk(Cmd::MarkUnread(id, i, mid.clone())),
                p,
            ));
            items = items.push(action("Copy message", Msg::Copy(body.clone()), p));
            if self.chats[i].can_delete()
                && self.chats[i]
                    .entries
                    .iter()
                    .any(|m| m.id == *mid && m.mine && m.can_reply())
            {
                count += 1;
                items = items.push(action(
                    "Delete message",
                    Msg::Desk(Cmd::Delete(id, i, mid.clone())),
                    p,
                ))
            }
            let menu = container(items)
                .padding(6)
                .width(158)
                .style(panel(p.field, 10.));
            let pinned = pin(opaque(menu))
                .x(pt.x.min(bounds.width - 166.).max(0.))
                .y(pt.y.min(bounds.height - 12. - 36. * count as f32).max(0.));
            scene = scene.push(tab::layer(
                id,
                opaque(
                    mouse_area(container(pinned).width(Fill).height(Fill))
                        .on_press(Msg::HideMenu)
                        .on_right_press(Msg::HideMenu),
                ),
                true,
            ));
        }
        if let Some((owner, i)) = self.layers.editing
            && owner == id
        {
            scene = scene.push(tab::layer(id, self.review_dialog(id, i, p), true));
            return scene.into();
        }
        #[cfg(windows)]
        if let Some(v) = &self.layers.player
            && v.window == id
        {
            scene = scene.push(tab::layer(id, self.player_view(id, v), true));
        }
        scene.into()
    }
}
