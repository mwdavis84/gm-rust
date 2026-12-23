mod showcase;

mod agenda;
mod alerts;
mod attachments;
mod map;

mod body;

mod campus;
mod creation;
mod discovery;

mod choices;
mod conversation;
mod delivery;
mod highlights_view;
mod inbox;
mod pin_sync;

mod invites;
mod looks;
mod manage;
mod message_pins;
mod message_search;
mod messages;
mod moderation_view;
mod people;
mod picture;
mod plans;
mod presence;
mod reactions;
mod request_queue;
mod signals;
pub mod tab;
mod timeline;

mod export;
mod trim_track;

mod voice;
mod welcome;

use crate::app::desktop::{Command as Cmd, Panel};
use crate::app::*;
use crate::branding;
use crate::viewer::Action;
use crate::virtual_list::List;
pub use body::{urls, web_url};
use chat_service::{Icon, Media};
use std::hash::{Hash, Hasher};
use tab::button;
use welcome::policy_links;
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
    pub fn view(&self, id: Id) -> View<'_> {
        let p = self.palette();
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
        if let Some(e) = &d.picture
            && e.window == id
        {
            return tab::layer(id, self.photo_editor(e, p), true);
        }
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
        let appearance = d.appearance.as_ref().filter(|e| e.window == id);
        let chat_menu = self.organization.menu.filter(|_| id == self.main);
        let menu = self.fx.menu.as_ref().filter(|x| x.0 == id);
        let modal = chat_menu.is_some()
            || appearance.is_some()
            || confirm
            || (id == self.main && d.calendar.open)
            || self.layers.open(id)
            || dialog
            || self.picker.as_ref().is_some_and(|x| x.0 == id)
            || menu.is_some();
        let mut scene = stack![tab::layer(id, base, !modal)];
        if let Some((i, at)) = chat_menu {
            return scene
                .push(tab::layer(id, self.chat_options(i, at, p), true))
                .into();
        }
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
        if let Some(dialog) = appearance {
            return scene
                .push(tab::layer(id, self.appearance_card(dialog, p), true))
                .into();
        }
        if let Some((window, target)) = &self.picker
            && id == *window
        {
            let overlay = mouse_area(
                container(opaque(self.picker_view(id, target, false, p)))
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
            scene = scene.push(tab::layer(id, self.lightbox(id, viewer, p), menu.is_none()));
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
                            (self.dark, self.look),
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
        if let Some((_, pt, activity::Menu::Message { mid, body, media })) = menu {
            let i = self.index(id);
            let mut items = column![];
            let mut count = 4;
            if let Some(media) = media {
                let source = crate::viewer::Source::Attachment(media.clone());
                items = items.push(action(
                    source.label(),
                    Msg::View(Action::Copy(id, source)),
                    p,
                ));
                count += 1;
            }
            items = items.push(action(
                "Reply",
                Msg::Desk(Cmd::Reply(id, i, mid.clone())),
                p,
            ));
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
            let chat = &self.chats[i];
            if let Some(e) = chat.entries.iter().find(|e| e.id == *mid && e.can_reply()) {
                use highlights::{Feed, Op, msg};
                count += 2;
                items = items
                    .push(action(
                        if self.bookmarked(&chat.id, mid) {
                            "Unsave"
                        } else {
                            "Save message"
                        },
                        msg(Op::Toggle(chat.id.clone(), mid.clone())),
                        p,
                    ))
                    .push(action(
                        "View replies",
                        msg(Op::Show(id, Feed::Thread(i, e.root().to_owned()), 0, 30)),
                        p,
                    ));
                if chat.group && !e.mine && !matches!(e.author.as_str(), "system" | "" | "0") {
                    count += 1;
                    items = items.push(action(
                        "Message author",
                        msg(Op::Message(id, i, mid.clone())),
                        p,
                    ))
                }
            }
            items = items.push(action(
                "Mark unread",
                Msg::Desk(Cmd::MarkUnread(id, i, mid.clone())),
                p,
            ));
            let pins = &self.chats[i].pins;
            if self.active.service.supports_message_pins() && !pins.busy {
                use crate::app::message_pins::{Op, msg};
                count += 1;
                let set = !pins.has(mid);
                items = items.push(
                    if pins.loaded && self.chats[i].can_post(&self.active.me.id) {
                        action(
                            if set { "Pin message" } else { "Unpin message" },
                            msg(Op::Change(id, i, mid.clone(), set)),
                            p,
                        )
                    } else {
                        action("Pinned messages", msg(Op::Open(id, i)), p)
                    },
                );
            }
            if !self.chats[i].writing
                && self.chats[i].correction.is_none()
                && self.can_correct(i, mid)
            {
                count += 1;
                items = items.push(action(
                    "Edit message",
                    Msg::Correct(i, edits::Op::Open(id, Some(mid.clone()))),
                    p,
                ));
            }
            items = items.push(action("Copy message", Msg::Copy(body.clone()), p));
            items = items.push(action("Report message", Msg::Safety(safety::Op::Report), p));
            if let Some(entry) = self.deletable(i, mid) {
                count += 1;
                items = items.push(action(
                    "Delete message",
                    Msg::Desk(Cmd::Delete(id, i, mid.clone())),
                    p,
                ));
                if self.removable(i, &entry.author).is_some() {
                    count += 1;
                    items = items.push(action(
                        "Delete & kick",
                        Msg::Desk(Cmd::DeleteAndKick(id, i, mid.clone())),
                        p,
                    ));
                }
            }
            let menu = container(scrollable(items).height(iced::Length::Shrink))
                .max_height((bounds.height - 16.).max(40.))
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
            let view = if let Some(note) = &v.voice {
                voice::player(v, note, p)
            } else {
                self.player_view(id, v)
            };
            scene = scene.push(tab::layer(id, view, menu.is_none()));
        }
        if let Some((_, at, activity::Menu::Viewer)) = menu
            && let Some(source) = self.layers.viewer_source(id)
        {
            scene = scene.push(tab::layer(
                id,
                attachments::copy_menu(id, *at, source, p),
                true,
            ));
        }
        if let Some((w, status)) = &self.layers.copy.status
            && *w == id
        {
            scene = scene.push(
                container(
                    container(text(status.as_str()).size(14).color(p.ink))
                        .padding([8, 16])
                        .style(inbox::menu_style(p)),
                )
                .center_x(Fill)
                .padding(16),
            );
        }
        scene.into()
    }
}
