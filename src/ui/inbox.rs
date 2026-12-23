use super::*;
use crate::app::organization::{Change, Filter, Folder};
use iced::widget::column;
const FOLDERS: [(Folder, &str); 3] = [
    (Folder::Work, "Work"),
    (Folder::Friends, "Friends"),
    (Folder::Teams, "Teams"),
];
pub(super) fn menu_option(path: &str, label: &'static str, msg: Msg, p: Colors) -> View<'static> {
    button(
        row![
            icon(path, p.muted, 16., false),
            text(label).size(14).color(p.ink)
        ]
        .spacing(10)
        .align_y(Center),
    )
    .padding([6, 9])
    .width(Fill)
    .height(32)
    .style(flat(Color::TRANSPARENT, p.active, 5.))
    .on_press(msg)
    .into()
}

pub(super) fn menu_style(p: Colors) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.side.into()),
        border: Border::default().color(p.rule).rounded(9).width(1),
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.24),
            offset: iced::Vector::new(0., 4.),
            blur_radius: 18.,
        },
        ..Default::default()
    }
}

fn preview_content(c: &Chat) -> (String, String) {
    let mut sender = String::new();
    let body = if !c.draft.trim().is_empty() {
        &c.draft
    } else if let Some(pin) = &c.pin {
        return (sender, clip(pin.name(), 26));
    } else if !c.attachments.is_empty() {
        return (sender, "Attachment".into());
    } else if c.reply.is_some() {
        return (sender, "Reply".into());
    } else if let Some(m) = c.inbox_preview() {
        if m.mine {
            sender.push_str("You: ");
        } else if c.group {
            sender = format!("{}: ", m.name.split_whitespace().next().unwrap_or_default());
        }
        if m.body.is_empty() {
            return (clip(&format!("{sender}{}", m.brief()), 26), String::new());
        }
        &m.body
    } else {
        return (sender, "Open conversation".into());
    };
    let used = sender.chars().count();
    if used >= 26 {
        return (clip(&format!("{sender}{body}"), 26), String::new());
    }
    let limit = 26 - used;
    if !body.contains(":gm_") {
        return (sender, clip(body, limit));
    }
    // Normalize whitespace before parsing so each PowerUp occupies one slot.
    let mut body = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let display = crate::compose::Display::new(&body);
    if display.len() > limit {
        body.truncate(display.byte(limit));
        body.push('…');
    }
    (sender, body)
}

impl App {
    fn can_create_group(&self) -> bool {
        !self.welcome
            && self.pending.is_none()
            && !self.busy
            && self.active.service.supports_group_creation()
    }

    pub(super) fn new_chat_menu(&self, at: iced::Point, t: f32, p: Colors) -> View<'static> {
        let mut items = column![].spacing(2);
        if self.can_create_group() {
            items = items.push(menu_option(
                super::creation::NEW_GROUP,
                "New group",
                Msg::CreateGroup(crate::app::creation::Op::Open),
                p,
            ));
        }
        items = items.push(menu_option(
            "M4 4h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H9l-6 4v-4a2 2 0 0 1-1-2V6a2 2 0 0 1 2-2Z",
            "New DM",
            Msg::Recipient(recipient::Edit::Open),
            p,
        ));
        let actions: View<'static> = items.into();
        let width = 174.;
        let menu = container(actions.map(|msg| Msg::RailAction(Box::new(msg))))
            .width(width)
            .padding(6)
            .style(menu_style(p));
        let popup = iced::widget::pin(opaque(menu))
            .x((at.x - width).max(8.))
            .y(at.y + 6. * t);
        opaque(
            mouse_area(container(popup).width(Fill).height(Fill))
                .on_press(Msg::Desk(Cmd::Close))
                .on_right_press(Msg::Desk(Cmd::Close)),
        )
    }

    pub(super) fn chat_options(&self, i: usize, at: iced::Point, p: Colors) -> View<'_> {
        let chat = &self.chats[i];
        let pinned = self.layout().rank(chat).is_some();
        let archived = self.layout().matches(chat, Filter::Archive);
        let folder = self.layout().folder(chat);
        iced::widget::responsive(move |size| {
            let option = |path: &str, label: &'static str, msg| menu_option(path, label, msg, p);
            let mut items = column![option(
                message_pins::PIN,
                if pinned { "Unpin" } else { "Pin" },
                Msg::Organize(Change::Pin)
            )];
            if pinned {
                items = items
                    .push(option(
                        "M12 20V4M5 11l7-7 7 7",
                        "Move up",
                        Msg::Organize(Change::Move(true)),
                    ))
                    .push(option(
                        "M12 4v16M5 13l7 7 7-7",
                        "Move down",
                        Msg::Organize(Change::Move(false)),
                    ));
            }
            items = items
                .push(option(
                    "M3 4h18v4H3ZM5 8v12h14V8M10 12h4",
                    if archived { "Restore" } else { "Archive" },
                    Msg::Organize(Change::Archive),
                ))
                .push(option(
                    alerts::BELL,
                    "Notifications",
                    Msg::Alerts(crate::app::alerts::Edit::Open(Some(i))),
                ))
                .push(line(p));
            for (value, label) in FOLDERS {
                let selected = folder == value;
                items = items.push(option(
                    if selected {
                        "M4 12l5 5L20 6"
                    } else {
                        "M3 5h7l2 3h9v11H3Z"
                    },
                    label,
                    Msg::Organize(Change::File(if selected { Folder::None } else { value })),
                ));
            }
            items = items.push(line(p)).push(option(
                "M4 10a8 8 0 0 1 14-4l2 3m0-6v6h-6M20 14a8 8 0 0 1-14 4l-2-3m0 6v-6h6",
                "Sync chat pins…",
                Msg::Organize(Change::ComparePins),
            ));
            let menu = container(
                scrollable(items)
                    .direction(rail_direction())
                    .style(rail_style),
            )
            .max_height((size.height - 16.).max(40.))
            .width(196)
            .padding(6)
            .style(menu_style(p));
            let height = 14. + 32. * if pinned { 9. } else { 7. };
            let pinned = iced::widget::pin(opaque(menu))
                .x(at.x.min(size.width - 204.).max(8.))
                .y(at.y.min(size.height - height - 8.).max(8.));
            let close = Msg::Organize(Change::Menu(None));
            opaque(
                mouse_area(container(pinned).width(Fill).height(Fill))
                    .on_press(close.clone())
                    .on_right_press(close),
            )
        })
        .into()
    }

    fn chat_row(&self, i: usize, c: &Chat, selected: bool, p: Colors) -> View<'static> {
        let latest = c.inbox_preview();
        let mut prefix = String::new();
        if self.layout().rank(c).is_some() {
            prefix.push_str("Pinned · ");
        }
        if c.has_draft() {
            prefix.push_str("Draft · ");
        }
        if let Some(t) = &c.topic {
            let parent = self
                .chats
                .iter()
                .find(|g| g.id == t.parent)
                .map_or("Group", |g| g.name.as_str());
            prefix.push_str(&format!("{} · ", clip(parent, 16)));
        }
        let (sender, body) = preview_content(c);
        prefix.push_str(&sender);
        let stamp = latest.map_or("", |m| {
            if m.day == "Today" {
                m.time.as_str()
            } else {
                m.day.as_str()
            }
        });
        let mut bottom = row![
            container(self.inline_preview(prefix, &body, c.unread > 0, p))
                .height(19)
                .clip(true)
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
                container(
                    text(clip(
                        c.topic.as_ref().map_or(&c.name, |t| &t.name),
                        if stamp.is_empty() { 22 } else { 17 }
                    ))
                    .wrapping(text::Wrapping::None)
                    .height(21)
                    .font(font(selected || c.unread > 0))
                    .size(15)
                    .color(p.ink)
                )
                .clip(true)
                .width(Fill),
                text(stamp.to_owned())
                    .size(12)
                    .color(if c.unread > 0 { p.blue } else { p.muted })
            ]
            .spacing(4)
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
        ))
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
        let mut folders = row![].spacing(2);
        for (folder, name) in FOLDERS {
            folders = folders.push(chip(
                name.into(),
                Change::Show(Filter::In(folder)),
                self.organization.filter == Filter::In(folder),
            ));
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
            folders.push(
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

    pub(super) fn inbox_tools(&self, p: Colors) -> View<'static> {
        let item = |path: &str, label: &str, msg| {
            manage::settings::destination(path, label, msg, p, false)
        };
        let mut items = column![
            item(
                plans::CALENDAR,
                "My Calendar",
                calendar::msg(calendar::Op::Open(true))
            ),
            item(
                "M2 12l5 5L18 6M10 15l3 3L23 8",
                "Mark all read",
                Msg::Desk(Cmd::MarkAll)
            ),
            item(
                "M5 4h14v17l-7-5-7 5z",
                "Activity and saved messages",
                highlights::msg(highlights::Op::Show(
                    self.main,
                    highlights::Feed::Mentions,
                    0,
                    30
                ))
            )
        ]
        .spacing(2);
        if self.active.service.supports_join_decisions() {
            items = items.push(manage::settings::request_row(
                Msg::Requests(requests::Op::Open),
                p,
                self.desktop.requests.total(),
            ));
        }
        if !self.welcome && self.pending.is_none() && !self.busy {
            items = items.push(line(p));
            if self.can_create_group() {
                items = items.push(item(
                    super::creation::NEW_GROUP,
                    "New group",
                    Msg::CreateGroup(crate::app::creation::Op::Open),
                ));
            }
            items = items.push(item(
                "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M16 8l-3 6-5 2 3-6Z",
                "Discover groups",
                crate::app::discovery::msg(crate::app::discovery::Op::Open),
            ));

            if self.active.caps.edit_profile {
                items = items.push(item(
                    "M2 9l10-5 10 5-10 5ZM6 12v5q6 5 12 0v-5M22 9v7",
                    "Campus",
                    crate::app::campus::msg(crate::app::campus::Op::Browse(
                        chat_service::campus::Tab::Groups,
                    )),
                ));
            }
            items = items.push(item(
                "M3 5h18v14H3ZM3 6l9 7 9-7",
                "Invitations",
                Msg::Invite(crate::app::invites::Op::Open(None)),
            ));
            if self.active.service.supports_former_groups() {
                items = items.push(item(
                    "M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l4 2",
                    "Former groups",
                    Msg::Former(former::Op::Open),
                ));
            }
        }

        rail_menu(items.into())
    }

    pub(super) fn rail_settings(&self, p: Colors) -> View<'static> {
        let signed_in = self.pending.is_some() || self.previous.is_some();
        let item = |path: &str, label: &str, msg| {
            manage::settings::destination(path, label, msg, p, false)
        };
        let mut items = column![
            item(
                if self.dark { SUN } else { MOON },
                "Appearance",
                appearance::msg(appearance::Op::Open(self.main, Some(self.current)))
            ),
            item(
                alerts::BELL,
                "Notifications",
                Msg::Alerts(crate::app::alerts::Edit::Open(None))
            )
        ]
        .spacing(2);

        if self.active.service.supports_blocks()
            && self.pending.is_none()
            && !self.busy
            && !self.welcome
        {
            items = items.push(item(
                "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M6 6l12 12",
                "Blocked contacts",
                Msg::Safety(safety::Op::Open(self.main, None)),
            ));
        }

        let mut links = row![].align_y(Center);
        if signed_in && !self.busy {
            links = links.push(action("Sign out", Msg::Logout, p));
        }
        if !signed_in && self.connect.is_some() {
            items = items.push(action("Sign in with GroupMe", Msg::Welcome(true), p));
        }
        let mut body = column![
            items,
            line(p),
            self.privacy_controls(p),
            line(p),
            links.push(policy_links(p))
        ]
        .spacing(10);
        if signed_in {
            body = body.push(text("powered by GroupMe®").size(11).color(p.muted));
        }
        rail_menu(body.into())
    }

    pub(super) fn rail(&self, p: Colors) -> View<'_> {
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
                text(branding::NAME).size(22).font(font(true)).color(p.ink),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        };
        let header = row![
            heading,
            space().width(Fill),
            if self.active.caps.send {
                container(tool(
                    "M13 6H5a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-8M17 3l4 4-10 10-5 1 1-5z",
                    "New chat",
                    Msg::Desk(Cmd::NewChat),
                    p
                )).id("new-chat").into()
            } else {
                View::from(space().width(0))
            },
            self.inbox_button(p)
        ]
        .align_y(Center);
        let search = row![
            icon(SEARCH, p.muted, 17., false),
            text_input("Search chats and messages", &self.search)
                .id("search")
                .on_input(Msg::Search)
                .on_submit(Msg::First)
                .style(input(p))
                .padding(0)
                .size(14),
            if self.search.is_empty() {
                View::from(space().width(0))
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
                container(search)
                    .width(Fill)
                    .padding([10, 10])
                    .style(panel(p.base, 7.)),
                self.inbox_controls(p)
            ]
            .spacing(13),
        )
        .padding([16, 18]);
        let filtered = self.filtered();
        let chat_count = filtered.len();
        let has_chats = chat_count > 0;
        let list: View<'_> = if !has_chats {
            container(text("No matching chats").size(14).color(p.muted))
                .padding(16)
                .into()
        } else if !self.search.trim().is_empty() && !self.desktop.expand_chats {
            let mut rows = column![];
            for &i in filtered.iter().take(2) {
                let c = &self.chats[i];
                let name = c.topic.as_ref().map_or(&c.name, |t| &t.name);
                rows = rows.push(
                    button(
                        row![
                            self.face(self.main, &c.name, 28., c.photo.as_deref(), c.group),
                            container(
                                text(name.clone())
                                    .wrapping(text::Wrapping::None)
                                    .size(14)
                                    .color(p.ink)
                            )
                            .clip(true)
                            .width(Fill)
                        ]
                        .spacing(10)
                        .align_y(Center),
                    )
                    .width(Fill)
                    .padding([5, 6])
                    .style(flat(p.side, p.field, 6.))
                    .on_press(Msg::Select(i)),
                );
            }
            rows.into()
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
                        (self.dark, self.look),
                        c.revision,
                        c.unread,
                        (
                            &c.draft,
                            !c.attachments.is_empty(),
                            c.reply.is_some(),
                            c.pin.as_ref().map(|p| p.name()),
                        ),
                        self.layout().rank(c).is_some(),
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
        let list: View<'_> = if self.search.trim().is_empty() {
            list
        } else {
            let matches: View<'_> = match &self.desktop.rail_results {
                None => text("Searching messages…").size(13).color(p.muted).into(),
                Some(s) if s.hits.is_empty() => text(if has_chats {
                    "No matches in loaded messages"
                } else {
                    "No matching chats or loaded messages"
                })
                .size(13)
                .color(p.muted)
                .into(),
                Some(s) => self.message_hits(self.main, s, true, p),
            };
            let mut results = column![].spacing(6);
            if has_chats {
                let mut heading = row![
                    text(format!("Chats ({chat_count})"))
                        .size(13)
                        .font(font(true))
                        .color(p.muted)
                        .width(Fill)
                ]
                .align_y(Center);
                if chat_count > 2 {
                    heading = heading.push(action(
                        if self.desktop.expand_chats {
                            "Show fewer"
                        } else {
                            "Show all"
                        },
                        Msg::ExpandChats,
                        p,
                    ));
                }
                results = results.push(heading).push(list).push(line(p));
            }
            results
                .push(
                    row![
                        text("Messages")
                            .size(13)
                            .font(font(true))
                            .color(p.muted)
                            .width(Fill),
                        action(
                            "Filters",
                            Msg::FindMessage(search::Edit::Open(self.main)),
                            p
                        )
                    ]
                    .align_y(Center),
                )
                .push(matches)
                .into()
        };
        let mut footer = column![].spacing(4);
        if !self.status.is_empty() {
            footer = footer.push(text(&self.status).size(13).color(p.muted));
        }
        let signed_in = self.pending.is_some() || self.previous.is_some();
        if signed_in || !self.busy {
            let user = &self.pending.as_ref().unwrap_or(&self.active).me;
            let mut identity = column![
                container(
                    text(&user.name)
                        .color(p.ink)
                        .font(font(true))
                        .size(14)
                        .wrapping(text::Wrapping::None)
                )
                .clip(true)
                .width(Fill)
            ]
            .spacing(2)
            .width(Fill);
            if self.desktop.account.saving {
                identity = identity.push(text("Saving profile…").size(12).color(p.muted));
            } else if !signed_in {
                identity = identity.push(text("Local only").size(12).color(p.muted));
            }
            let account = row![
                self.face(self.main, &user.name, 34., user.photo.as_deref(), false),
                identity
            ]
            .align_y(Center)
            .spacing(6);
            let can_edit = self.active.caps.edit_profile
                && self.pending.is_none()
                && !self.busy
                && !self.desktop.account.saving;
            let profile = button(account)
                .width(Fill)
                .padding(4)
                .style(flat(Color::TRANSPARENT, p.active, 6.))
                .on_press_maybe(
                    can_edit.then_some(Msg::AccountEdit(crate::app::profile::Edit::Open)),
                );
            footer = footer.push(row![profile,tool(
                "M10 2H14L14.6 4.4L16 5L18.2 3.7L20.3 5.8L19 8L19.6 9.4L22 10V14L19.6 14.6L19 16L20.3 18.2L18.2 20.3L16 19L14.6 19.6L14 22H10L9.4 19.6L8 19L5.8 20.3L3.7 18.2L5 16L4.4 14.6L2 14V10L4.4 9.4L5 8L3.7 5.8L5.8 3.7L8 5L9.4 4.4ZM16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0",
                "Settings", Msg::Desk(Cmd::Settings), p)].align_y(Center));
        }
        let rail: View<'_> = if let Some(sync) = &self.organization.sync {
            self.pin_review(sync, p)
        } else {
            column![
                top,
                Element::new(crate::motion::Pull {
                    at_top: self.sidebar.offset <= 1.,
                    child: scrollable(container(list).padding([0, 9]).width(Fill))
                        .height(Fill)
                        .direction(rail_direction())
                        .style(rail_style)
                        .id("chats")
                        .on_scroll(|v| Msg::SidebarScrolled(
                            v.absolute_offset().y,
                            v.bounds().height
                        ))
                        .into()
                }),
                line(p),
                container(footer).padding([12, 20])
            ]
            .into()
        };
        container(rail)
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
}

pub(super) fn rail_menu(body: View<'static>) -> View<'static> {
    View::from(
        scrollable(
            container(body)
                .width(Fill)
                .padding(iced::Padding::ZERO.right(10)),
        )
        .direction(rail_direction())
        .style(rail_style),
    )
    .map(|msg| match msg {
        Msg::Privacy(..) => msg,
        _ => Msg::RailAction(Box::new(msg)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chat_service::ChatService;

    #[tokio::test]
    async fn preview_keeps_powerups_whole_and_respects_the_sender_and_draft() {
        let service = local_service::LocalService::default();
        let mut message = service
            .conversations()
            .await
            .unwrap()
            .remove(0)
            .latest
            .unwrap();
        message.author.name = "Kai Taylor".into();
        message.body = ":gm_3_4:".into();
        let mut chat = Chat::default();
        chat.group = true;
        chat.entries.push_back(Entry::from_message(message, "me"));
        assert_eq!(preview_content(&chat), ("Kai: ".into(), ":gm_3_4:".into()));
        let m = chat.entries.back_mut().unwrap();
        m.mine = true;
        m.body = "123456789012345678\n:gm_3_4::gm_12_3:more".into();
        assert_eq!(
            preview_content(&chat),
            (
                "You: ".into(),
                "123456789012345678 :gm_3_4::gm_12_3:…".into()
            )
        );
        chat.draft = "🙂 :gm_0_1:".into();
        assert_eq!(preview_content(&chat), (String::new(), chat.draft.clone()));
    }
}
