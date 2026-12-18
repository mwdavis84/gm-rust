use super::*;
use crate::app::organization::{Change, Filter, Folder};
use iced::widget::column;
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
        } else if let Some(pin) = &c.pin {
            clip(pin.name(), 26)
        } else if !c.attachments.is_empty() {
            "Attachment".into()
        } else if c.reply.is_some() {
            "Reply".into()
        } else {
            preview
        };
        let preview = if let Some(t) = &c.topic {
            let parent = self
                .chats
                .iter()
                .find(|g| g.id == t.parent)
                .map_or("Group", |g| g.name.as_str());
            format!("{} · {preview}", clip(parent, 16))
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
                text(clip(
                    c.topic.as_ref().map_or(&c.name, |t| &t.name),
                    if stamp.is_empty() { 22 } else { 17 }
                ))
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
                    self.alert_button(Some(i), p),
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
                action("Sync chat pins…", Msg::Organize(Change::ComparePins), p),
                text("Archive is local. New messages restore chats.")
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
                text(branding::NAME).size(25).font(font(true)).color(p.ink),
            ]
            .spacing(8)
            .align_y(Center)
            .into()
        };
        let header = row![
            heading,
            space().width(Fill),
            if self.active.caps.send {
                tool(
                    "M13 6H5a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-8M17 3l4 4-10 10-5 1 1-5z",
                    "New direct message",
                    Msg::Recipient(recipient::Edit::Open),
                    p
                )
            } else {
                View::from(space().width(0))
            },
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
                "M5 4h14v17l-7-5-7 5z",
                "Activity and saved messages",
                highlights::msg(highlights::Op::Show(
                    self.main,
                    highlights::Feed::Mentions,
                    0,
                    30
                )),
                p
            ),
            tool(
                if self.dark { SUN } else { MOON },
                "Appearance",
                appearance::msg(appearance::Op::Open(self.main, Some(self.current))),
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
                row![
                    container(search)
                        .width(Fill)
                        .padding([10, 10])
                        .style(panel(p.base, 7.)),
                    action(
                        "Messages",
                        Msg::FindMessage(search::Edit::Open(self.main)),
                        p
                    )
                ]
                .align_y(Center),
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
        if !self.status.is_empty() {
            footer = footer.push(text(&self.status).size(13).color(p.muted));
        }
        let can_edit = self.active.caps.edit_profile && self.pending.is_none() && !self.busy;
        let shortcut = |path: &str, label: &'static str, message| {
            button(
                row![
                    icon(path, p.muted, 17., false),
                    text(label).size(14).color(p.ink)
                ]
                .spacing(7)
                .align_y(Center),
            )
            .padding([7, 5])
            .on_press(message)
            .style(flat(Color::TRANSPARENT, p.active, 6.))
        };
        if !self.welcome && self.pending.is_none() && !self.busy {
            footer = footer.push(shortcut(
                "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M16 8l-3 6-5 2 3-6Z",
                "Discover groups",
                crate::app::discovery::msg(crate::app::discovery::Op::Open),
            ));
            let mut shortcuts = row![].align_y(Center);
            if can_edit {
                shortcuts = shortcuts
                    .push(shortcut(
                        "M2 9l10-5 10 5-10 5ZM6 12v5q6 5 12 0v-5M22 9v7",
                        "Campus",
                        crate::app::campus::msg(crate::app::campus::Op::Browse(
                            chat_service::campus::Tab::Groups,
                        )),
                    ))
                    .push(space().width(Fill));
            }
            footer = footer.push(shortcuts.push(shortcut(
                "M3 5h18v14H3ZM3 6l9 7 9-7",
                "Invitations",
                Msg::Invite(crate::app::invites::Op::Open(None)),
            )));
            if self.active.service.supports_former_groups() {
                footer = footer.push(shortcut(
                    "M3 11a9 9 0 1 1 2 7M3 5v6h6M12 7v5l4 2",
                    "Former groups",
                    Msg::Former(former::Op::Open),
                ));
            }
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
            let mut account = row![
                self.face(self.main, &user.name, 34., user.photo.as_deref(), false),
                identity
            ]
            .align_y(Center)
            .spacing(6);
            if can_edit && !self.desktop.account.saving {
                account = account.push(tool(
                    "M4 16L16 4l4 4-12 12H4ZM14 6l4 4",
                    "Edit account profile",
                    Msg::AccountEdit(crate::app::profile::Edit::Open),
                    p,
                ));
            }
            if self.active.service.supports_blocks()
                && self.pending.is_none()
                && !self.busy
                && !self.welcome
            {
                account = account.push(tool(
                    "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M6 6l12 12",
                    "Blocked contacts",
                    Msg::Safety(safety::Op::Open(self.main, None)),
                    p,
                ));
            }
            footer = footer.push(account.push(self.alert_button(None, p)));
            let mut links = row![].align_y(Center);
            if signed_in && !self.busy {
                links = links.push(action("Sign out", Msg::Logout, p));
            }
            if !signed_in && self.connect.is_some() {
                footer = footer.push(action("Sign in with GroupMe", Msg::Welcome(true), p));
            }
            footer = footer.push(links.push(policy_links(p)));
            if signed_in {
                footer = footer.push(text("powered by GroupMe®").size(11).color(p.muted));
            }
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
