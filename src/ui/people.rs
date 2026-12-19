use super::*;
use chat_service::{Reply, User};
use iced::widget::column;

impl App {
    pub(super) fn quote_card(&self, reply: &Reply, p: Colors) -> View<'static> {
        let label = if reply.sender.is_empty() {
            "Reply"
        } else {
            &reply.sender
        };
        let mut summary = row![].align_y(Center).spacing(2);
        if reply.attachment {
            summary = summary.push(icon(PHOTO, p.muted, 16., false))
        }
        let shown = if reply.text.is_empty() && !reply.attachment {
            "Loading original…"
        } else {
            &reply.text
        };
        let display = crate::compose::Display::new(shown);
        let mut start = 0;
        for (at, image) in &display.icons {
            let end = display.byte(*at);
            if start < end {
                summary = summary.push(
                    text(shown[start..end].to_owned())
                        .size(13)
                        .color(p.muted)
                        .wrapping(text::Wrapping::None),
                )
            }
            summary = summary.push(self.glyph(image, 17., p));
            start = display.byte(*at + 1);
        }
        if start < shown.len() {
            summary = summary.push(
                text(shown[start..].to_owned())
                    .size(13)
                    .color(p.muted)
                    .wrapping(text::Wrapping::None),
            )
        }
        container(
            row![
                container(space())
                    .width(3)
                    .height(34)
                    .style(panel(p.blue, 2.)),
                column![
                    text(clip(label, 42))
                        .size(13)
                        .font(font(true))
                        .color(p.blue)
                        .wrapping(text::Wrapping::None),
                    container(summary).height(18).clip(true)
                ]
                .width(Fill)
            ]
            .spacing(9),
        )
        .height(44)
        .padding([5, 8])
        .width(Fill)
        .clip(true)
        .into()
    }

    pub(super) fn quote_preview(&self, i: usize, id: Id, r: &Reply, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let original = c
            .known
            .contains(&r.id)
            .then(|| c.entries.iter().find(|e| e.id == r.id).map(Entry::as_reply))
            .flatten();
        let supplied = original.as_ref().or_else(|| c.quotes.get(&r.id));
        let pending = supplied.is_none() && !r.attachment && r.text.is_empty();
        let quote = supplied.unwrap_or(r);
        let mid = r.id.clone();
        let card = button(self.quote_card(quote, p))
            .padding(0)
            .width(Fill)
            .style(flat(p.field, p.active, 6.))
            .on_press_maybe(
                (!quote.sender.is_empty()).then(|| Msg::Desk(Cmd::Jump(id, i, mid.clone()))),
            );
        if pending {
            iced::widget::sensor(card)
                .on_show(move |_| Msg::Desk(Cmd::Lookup(i, mid.clone())))
                .into()
        } else {
            card.into()
        }
    }
    pub(super) fn reactor(&self, id: Id, c: &Chat, uid: &str, p: Colors) -> View<'static> {
        let (name, photo) = if uid == self.active.me.id {
            ("You", self.active.me.photo.as_deref())
        } else if let Some(u) = c.members.iter().flatten().find(|u| u.id == uid) {
            (u.name.as_str(), u.photo.as_deref())
        } else if c.peer.as_deref() == Some(uid) {
            (c.name.as_str(), c.photo.as_deref())
        } else if let Some(m) = c.entries.iter().rev().find(|m| m.author == uid) {
            (m.name.as_str(), m.photo.as_deref())
        } else if c.loading_members {
            ("Loading…", None)
        } else {
            ("Former member", None)
        };
        row![
            self.face(id, name, 30., photo, false),
            container(
                text(clip(name, 26))
                    .size(13)
                    .wrapping(text::Wrapping::None)
                    .color(p.ink)
            )
            .width(Fill)
            .clip(true)
        ]
        .spacing(9)
        .align_y(Center)
        .height(33)
        .into()
    }
    pub(super) fn face(
        &self,
        id: Id,
        name: &str,
        size: f32,
        photo: Option<&str>,
        group: bool,
    ) -> View<'static> {
        let fallback = avatar(name, size, None, group);
        if let Some(url) = photo {
            let key = self
                .active
                .service
                .image_key(url, Some((size * self.scale(id)).ceil() as u32));
            stack![fallback, self.pool.view(key, None, size, size, !group)].into()
        } else {
            fallback
        }
    }
    fn recipient_picker<'a>(
        &'a self,
        id: Id,
        picker: &'a recipient::Picker,
        p: Colors,
    ) -> View<'a> {
        use recipient::{Edit, Match, Source};
        let rows = std::rc::Rc::new(self.recipients(picker));
        let keys = rows.clone();
        let (hint, back) = match picker.source {
            Source::People => ("Search people", ("Browse groups", Source::Groups)),
            Source::Groups => ("Search groups", ("All people", Source::People)),
            Source::Roster(_) => ("Search members", ("All groups", Source::Groups)),
        };
        let heading = match picker.source {
            Source::People => "People".to_string(),
            Source::Groups => "Groups".to_string(),
            Source::Roster(i) => clip(&self.chats[i].name, 22),
        };
        let mut body = column![
            row![
                text(heading)
                    .size(14)
                    .font(font(true))
                    .color(p.ink)
                    .width(Fill),
                action(back.0, Msg::Recipient(Edit::Browse(back.1)), p)
            ]
            .align_y(Center),
            text_input(hint, &picker.query)
                .id("recipient")
                .on_input(|s| Msg::Recipient(Edit::Search(s)))
                .on_submit(Msg::Recipient(Edit::First))
                .style(input(p))
                .padding(10)
                .size(15)
        ]
        .spacing(9);
        let status = match picker.source {
            Source::People => match &picker.contacts {
                None => "Loading contacts…",
                Some(Err(_)) => "Contacts unavailable. Try a recent chat or browse groups.",
                Some(Ok(_)) => "Recent chats, contacts and loaded group members",
            },
            Source::Groups => "Choose a group to see its members.",
            Source::Roster(i) if self.chats[i].loading_members => "Loading members…",
            Source::Roster(i) if self.chats[i].members.is_none() => "Members unavailable.",
            _ => "Choose a member to open a private chat.",
        };
        body = body.push(text(status).size(13).color(p.muted));
        if rows.is_empty() {
            if !matches!(picker.source,Source::People if picker.contacts.is_none())
                && !matches!(picker.source,Source::Roster(i) if self.chats[i].members.is_none())
            {
                body =
                    body.push(container(text("No matches").size(14).color(p.muted)).center(Fill));
            }
        } else {
            let list: View<'a> = Element::new(List {
                len: rows.len(),
                fixed: Some(52.),
                seek: None,
                measure: None,
                revision: 0,
                from_bottom: false,
                prefetch: None,
                key: Box::new(move |j| match &keys[j] {
                    Match::Peer(u) => hash((
                        self.epoch,
                        &u.id,
                        &u.name,
                        &u.photo,
                        self.dark,
                        self.scale(id).to_bits(),
                    )),
                    Match::Group(i) => hash((
                        self.epoch,
                        i,
                        self.chats[*i].revision,
                        self.dark,
                        self.scale(id).to_bits(),
                    )),
                }),
                build: Box::new(move |j| {
                    let msg = rows[j].message(id);
                    match &rows[j] {
                        Match::Peer(u) => self.person_row(id, u.name, u.photo, false, msg, p),
                        Match::Group(i) => {
                            let c = &self.chats[*i];
                            self.person_row(id, &c.name, c.photo.as_deref(), true, msg, p)
                        }
                    }
                }),
            });
            body = body.push(
                scrollable(list)
                    .id("recipient-list")
                    .height(Fill)
                    .style(rail_style),
            );
        }
        body.push(
            text("Nothing is sent until you choose Send.")
                .size(12)
                .color(p.muted),
        )
        .into()
    }
    fn person_row(
        &self,
        id: Id,
        name: &str,
        photo: Option<&str>,
        group: bool,
        msg: Msg,
        p: Colors,
    ) -> View<'static> {
        button(
            row![
                self.face(id, name, 36., photo, group),
                container(
                    text(clip(name, 52))
                        .size(15)
                        .color(p.ink)
                        .wrapping(text::Wrapping::None)
                )
                .clip(true)
                .width(Fill)
            ]
            .align_y(Center)
            .spacing(12),
        )
        .width(Fill)
        .height(52)
        .padding(8)
        .on_press(msg)
        .style(flat(p.side, p.field, 7.))
        .into()
    }
    pub(super) fn dialog<'a>(&'a self, id: Id, which: &'a Panel, t: f32, p: Colors) -> View<'a> {
        let (title, body): (&str, View<'_>) = match which {
            Panel::Account if self.desktop.account.details.is_some() => self.showcase(p),
            Panel::Add(i, pt) => return self.attachment_menu(id, *i, *pt, t, p),
            Panel::Search(_) => ("Search messages", self.search_messages(id, p)),
            Panel::Safety(dialog) => self.safety_dialog(id, dialog, p),
            Panel::Info(i) => {
                let rail = crate::motion::slide(opaque(self.info_rail(id, *i, p)), 1. - t);
                return opaque(
                    mouse_area(
                        container(rail)
                            .align_right(Fill)
                            .height(Fill)
                            .style(panel(Color::from_rgba(0., 0., 0., 0.28 * t), 0.)),
                    )
                    .on_press(Msg::Desk(Cmd::Close)),
                );
            }
            Panel::Recipient(picker) => {
                ("New direct message", self.recipient_picker(id, picker, p))
            }
            Panel::Pinned(i) => ("Pinned messages", self.pinned_panel(id, *i, p)),
            Panel::Plans(i) => self.plans_dialog(id, *i, p),
            Panel::Profile(u) | Panel::Detailed(u, ..) => {
                let details = if let Panel::Detailed(_, result, _) = which {
                    Some(result.as_ref())
                } else {
                    None
                };
                let shared = self.desktop.shared.get(&u.id);
                let label = match shared {
                    Some(Ok(v)) => format!(
                        "{} group{} in common",
                        v.len(),
                        if v.len() == 1 { "" } else { "s" }
                    ),
                    Some(Err(_)) => "Shared groups unavailable".into(),
                    None => "Finding shared groups…".into(),
                };
                let mut identity =
                    column![text(u.name.clone()).font(font(true)).size(21).color(p.ink)]
                        .spacing(4)
                        .width(Fill);
                if let Some(Ok(info)) = details
                    && let Some(bio) = &info.bio
                {
                    identity = identity.push(text(bio.clone()).size(14).color(p.ink));
                }
                let mut profile = column![
                    container(
                        row![
                            self.portrait(id, &u.name, 60., None, u.photo.as_deref()),
                            identity
                        ]
                        .spacing(14)
                        .align_y(Center)
                    )
                    .padding(14)
                    .width(Fill)
                    .style(panel(p.active, 14.))
                ]
                .spacing(12)
                .width(Fill);
                if let Some(Ok(info)) = details {
                    let heading = |path: &str, label: &'static str| {
                        row![
                            icon(path, p.blue, 17., false),
                            text(label).size(14).font(font(true)).color(p.ink)
                        ]
                        .spacing(7)
                        .align_y(Center)
                    };
                    for (label, path, values, tint) in [
                        (
                            "Interests",
                            "M12 21 3 12a5.5 5.5 0 0 1 9-7 5.5 5.5 0 0 1 9 7Z",
                            &info.interests,
                            p.active,
                        ),
                        (
                            "Tags",
                            "M3 3h9l10 10-9 9L3 12ZM8 7a1 1 0 1 0 0 2 1 1 0 1 0 0-2",
                            &info.tags,
                            p.field,
                        ),
                    ] {
                        if !values.is_empty() {
                            let mut chips = row![].spacing(5);
                            for value in values {
                                chips = chips.push(
                                    container(text(value.clone()).size(13).color(p.ink))
                                        .padding([4, 10])
                                        .style(panel(tint, 13.)),
                                );
                            }
                            profile = profile
                                .push(column![heading(path, label), chips.wrap()].spacing(5));
                        }
                    }
                    if !info.schools.is_empty()
                        || !info.majors.is_empty()
                        || info.graduation.is_some()
                    {
                        let mut school = column![heading(
                            "M2 9 12 4l10 5-10 5ZM6 11v6q6 5 12 0v-6M22 9v7",
                            "Education"
                        )]
                        .spacing(4)
                        .width(Fill);
                        if !info.schools.is_empty() {
                            school = school.push(
                                text(info.schools.join(" · "))
                                    .size(15)
                                    .font(font(true))
                                    .color(p.ink),
                            );
                        }
                        let mut subtitle = info.majors.clone();
                        if let Some(year) = &info.graduation {
                            subtitle.push(format!("Class of {year}"));
                        }
                        if !subtitle.is_empty() {
                            school =
                                school.push(text(subtitle.join(" · ")).size(13).color(p.muted));
                        }
                        profile =
                            profile.push(container(school).padding(11).style(panel(p.field, 10.)));
                    }
                    if let Some(link) = info.song_link() {
                        profile = profile.push(button(row![icon("M9 18V5l12-3v13M9 9l12-3M9 18a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0M21 15a3.5 3 0 1 1-7 0 3.5 3 0 1 1 7 0",p.blue,19.,false),text("Open song on Spotify  ↗").size(14).font(font(true)).color(p.blue)].spacing(8).align_y(Center)).padding(7).style(flat(p.side,p.field,8.)).on_press(Msg::Url(link)));
                    }
                    if !info.photos.is_empty() {
                        if matches!(which, Panel::Detailed(_, _, true)) {
                            let mut photos = row![].spacing(6);
                            for photo in &info.photos {
                                photos = photos.push(clickable(
                                    self.thumb(photo, 72.),
                                    Msg::View(Action::Show(id, photo.clone())),
                                ));
                            }
                            profile = profile.push(photos.wrap());
                        } else {
                            profile = profile.push(action(
                                &format!("Show photos ({})", info.photos.len()),
                                Msg::Desk(Cmd::ShowPhotos),
                                p,
                            ));
                        }
                    }
                } else if details.is_none() {
                    profile = profile.push(text("Loading profile…").size(13).color(p.muted));
                } else {
                    profile =
                        profile.push(text("Profile details unavailable").size(13).color(p.muted));
                }
                if u.id != self.active.me.id {
                    profile = profile.push(
                        button(
                            container(
                                text("Direct message")
                                    .size(15)
                                    .font(font(true))
                                    .color(p.base),
                            )
                            .center_x(Fill),
                        )
                        .style(flat(p.blue, p.blue.scale_alpha(0.85), 8.))
                        .padding(10)
                        .on_press(Msg::Desk(Cmd::Dm(id, u.clone()))),
                    );
                    if self.active.service.supports_blocks() {
                        profile = profile.push(action(
                            "Block or unblock",
                            Msg::Safety(safety::Op::Open(id, Some(u.clone()))),
                            p,
                        ));
                    }
                    profile =
                        profile.push(action("Report contact", Msg::Safety(safety::Op::Report), p));
                    profile = profile.push(
                        button(row![icon("M15 21v-2a5 5 0 0 0-5-5H7a5 5 0 0 0-5 5v2M12 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0M16 4a4 4 0 0 1 0 7M18 14q4 1 4 7",p.blue,17.,false),text(label).size(14).color(p.blue)].spacing(7).align_y(Center))
                            .padding(8)
                            .style(flat(p.side, p.field, 7.))
                            .on_press_maybe(
                                matches!(shared, Some(Ok(_)))
                                    .then(|| Msg::Desk(Cmd::Common(id, u.clone()))),
                            ),
                    );
                }
                (
                    "Profile",
                    scrollable(profile.padding([0, 8]))
                        .height(iced::Length::Shrink)
                        .direction(rail_direction())
                        .style(rail_style)
                        .into(),
                )
            }
            Panel::Highlights(feed, days, limit, filter, ..) => (
                if matches!(feed, crate::app::highlights::Feed::Thread(..)) {
                    "Reply thread"
                } else {
                    "Activity"
                },
                self.highlights_view(id, feed, *days, *limit, *filter, p),
            ),
            Panel::Account => {
                use crate::app::profile::Edit;
                let f = &self.desktop.account;
                let busy = f.picking || f.saving;
                let preview = match &f.photo {
                    Some(media) => self.thumb(media, 52.),
                    None => self.face(id, &f.name, 52., self.active.me.photo.as_deref(), false),
                };
                let mut photos =
                    row![action("Choose picture", Msg::AccountEdit(Edit::Pick), p)].align_y(Center);
                if f.photo.is_some() {
                    photos = photos
                        .push(action(
                            "Edit",
                            picture::msg(picture::Op::Open(id, picture::Target::Account)),
                            p,
                        ))
                        .push(action("Undo", Msg::AccountEdit(Edit::Undo), p));
                }
                use crate::app::profile::details::{Op, msg};
                let mut content = column![
                    row![preview, photos.wrap()].spacing(8).align_y(Center),
                    text("Display name").size(13).font(font(true)).color(p.ink),
                    text_input("First and last name", &f.name)
                        .on_input_maybe(
                            (!busy).then_some(|name| Msg::AccountEdit(Edit::Name(name)))
                        )
                        .style(manage::field_style(p))
                        .padding(9)
                        .size(15),
                    text("Group nicknames and pictures stay the same.")
                        .color(p.muted)
                        .size(13),
                    line(p),
                    manage::settings::destination(
                        "M4 4h16v16H4ZM4 16l5-6 4 4 3-3 4 5",
                        "Bio, song & photos",
                        msg(Op::Open(false)),
                        p,
                        false
                    ),
                    manage::settings::destination(
                        "M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h3v3h4v4h-7Z",
                        "Share profile",
                        msg(Op::Open(true)),
                        p,
                        false
                    )
                ]
                .spacing(7);
                if !f.error.is_empty() {
                    content = content.push(text(&f.error).size(14).color(p.ink));
                }
                let save = button(
                    text(if f.saving {
                        "Saving…"
                    } else {
                        "Save account"
                    })
                    .font(font(true))
                    .color(p.base)
                    .size(14),
                )
                .on_press_maybe(
                    (!busy && f.changed(&self.active.me)).then_some(Msg::AccountEdit(Edit::Save)),
                )
                .padding([9, 14])
                .style(flat(
                    if !busy && f.changed(&self.active.me) {
                        p.blue
                    } else {
                        p.muted
                    },
                    p.blue,
                    7.,
                ));
                (
                    "Account profile",
                    scrollable(
                        content
                            .push(
                                row![
                                    space().width(Fill),
                                    action(
                                        if f.saving { "Close" } else { "Cancel" },
                                        Msg::Desk(Cmd::Close),
                                        p
                                    ),
                                    save
                                ]
                                .spacing(8)
                                .align_y(Center),
                            )
                            .padding(iced::Padding::ZERO.right(10)),
                    )
                    .direction(rail_direction())
                    .style(rail_style)
                    .into(),
                )
            }
            Panel::Invite(dialog) => self.invitation(dialog, p),
            Panel::Members(i) => self.management(id, *i, p),
            Panel::Discovery(d) => self.discovery_dialog(d, p),
            Panel::Campus(f) => ("Campus", self.campus_view(f, p)),
            Panel::Pin(_, f) => {
                use pins::Op;
                let field = |label: &'static str, value: &str, op: fn(String) -> Op| {
                    column![
                        text(label).size(13).font(font(true)).color(p.ink),
                        text_input("", value)
                            .size(15)
                            .padding(9)
                            .style(manage::field_style(p))
                            .on_input(move |s| Msg::Pin(op(s)))
                    ]
                    .spacing(5)
                };
                let mut body =
                    column![
                    text("Enter a fixed point manually. CrabMe won’t access your device location.")
                        .size(14)
                        .color(p.muted),
                    field("Place name", &f.name, Op::Name),
                    row![field("Latitude (±90)", &f.lat, Op::Lat),
                    field("Longitude (±180)", &f.lng, Op::Lng)].spacing(8)
                ]
                    .spacing(12);
                if let Ok(pin) = f.pin() {
                    body = body.push(map::preview(&pin, 118));
                }
                if !f.error.is_empty() {
                    body = body.push(text(f.error.clone()).size(14).color(p.ink));
                }
                (
                    "Add location",
                    container(
                        column![
                            scrollable(body.padding([0, 6]))
                                .height(iced::Length::Shrink)
                                .direction(rail_direction())
                                .style(rail_style),
                            row![
                                space().width(Fill),
                                action("Cancel", Msg::Desk(Cmd::Close), p),
                                container(manage::primary(
                                    "Attach pin",
                                    Some(Msg::Pin(Op::Attach)),
                                    p,
                                    false
                                ))
                                .width(112)
                            ]
                            .spacing(8)
                        ]
                        .spacing(10),
                    )
                    .max_height(405)
                    .into(),
                )
            }
            Panel::Common(u) => {
                let mut items = column![];
                if let Some(Ok(groups)) = self.desktop.shared.get(&u.id) {
                    if groups.is_empty() {
                        items = items.push(text("No groups in common").color(p.muted))
                    }
                    for g in groups {
                        items = items.push(self.person_row(
                            id,
                            &g.name,
                            g.photo.as_deref(),
                            true,
                            Msg::Desk(Cmd::OpenGroup(g.id.clone())),
                            p,
                        ));
                    }
                }
                (
                    "Groups in common",
                    scrollable(items).height(260).style(rail_style).into(),
                )
            }
            Panel::Alerts(form) => ("Notifications", self.alert_form(form, p)),
            Panel::Signals(i, f) => ("Group like and notices", self.signal_view(id, *i, f, p)),
            Panel::Delete(i, mid) => {
                let c = &self.chats[*i];
                let preview = c
                    .entries
                    .iter()
                    .find(|e| e.id == *mid)
                    .map(Entry::brief)
                    .unwrap_or_default();
                (
                    "Delete message?",
                    column![
                        text(clip(&preview, 100)).size(14).color(p.muted),
                        text("This can’t be undone.").color(p.ink).size(14),
                        row![
                            space().width(Fill),
                            action("Cancel", Msg::Desk(Cmd::Close), p),
                            button(text("Delete").font(font(true)).size(14).color(Color::WHITE))
                                .padding([8, 16])
                                .style(flat(rgb(0xbe3549), rgb(0xdd4051), 7.))
                                .on_press_maybe(
                                    (!c.writing && !c.loading).then_some(Msg::Desk(Cmd::Confirm))
                                )
                        ]
                        .align_y(Center)
                        .spacing(12)
                    ]
                    .spacing(16)
                    .into(),
                )
            }
            Panel::ChatSettings(i) => ("Chat settings", self.chat_settings(id, *i, p)),
            Panel::Requests => ("Join requests", self.request_queue(p)),
            Panel::Tools => ("Inbox tools", self.inbox_tools(p)),
            Panel::Settings => ("Settings", self.rail_settings(p)),
            Panel::Former => ("Former groups", self.former_groups(p)),
        };
        let roster = matches!(which, Panel::Members(_))
            && self.desktop.manage.page.roster()
            && self.desktop.manage.confirm.is_none();
        let mut header = row![
            text(title)
                .size(18)
                .color(p.ink)
                .font(font(true))
                .width(Fill)
        ]
        .align_y(Center);
        if roster
            && let Panel::Members(i) = which
            && let Some(g) = &self.chats[*i].details
        {
            use crate::app::manage::{Edit, Page};
            let uid = &self.active.me.id;
            if g.find(uid).is_some() {
                header = header.push(tool(
                    "M10 14l4-4M8 11l-2 2a4 4 0 0 0 6 6l2-2M16 13l2-2a4 4 0 0 0-6-6l-2 2",
                    "Share invitation",
                    Msg::Invite(crate::app::invites::Op::Share(*i)),
                    p,
                ));
            }
            if g.manage(uid) {
                header = header.push(
                    button(
                        row![
                            icon("M12 5v14M5 12h14", p.blue, 16., false),
                            text("Add").size(14).font(font(true)).color(p.blue)
                        ]
                        .align_y(Center)
                        .spacing(4),
                    )
                    .on_press(Msg::Manage(Edit::Go(Page::Invite)))
                    .padding([7, 9])
                    .style(flat(p.active, p.field, 7.)),
                );
            }
        }
        let header = header.push(tool(CLOSE, "Close", Msg::Desk(Cmd::Close), p));
        let card = container(column![header, body].spacing(12))
            .max_height(
                if matches!(which, Panel::Profile(..) | Panel::Detailed(..)) {
                    680.
                } else {
                    f32::INFINITY
                },
            )
            .padding(18)
            .width(Fill)
            .max_width(if matches!(which, Panel::Plans(_) | Panel::Search(_)) {
                482
            } else if matches!(which, Panel::Members(_)) {
                456
            } else if matches!(which, Panel::Highlights(..)) {
                520
            } else {
                390
            })
            .style(panel(p.side, 16.));
        let card = if roster || matches!(which, Panel::Recipient(_)) {
            card.height(Fill).max_height(608)
        } else {
            card
        };
        opaque(
            mouse_area(
                container(opaque(card))
                    .padding(iced::Padding::new(14.).top(14. + 48. * (1. - t)))
                    .center(Fill)
                    .style(panel(Color::from_rgba(0., 0., 0., 0.48 * t), 0.)),
            )
            .on_press(Msg::Desk(Cmd::Close)),
        )
    }
    fn safety_dialog(
        &self,
        id: Id,
        dialog: &safety::Dialog,
        p: Colors,
    ) -> (&'static str, View<'static>) {
        use safety::Op;
        let mut body = column![].spacing(12).width(Fill);
        let title = if let Some(u) = &dialog.person {
            body = body.push(
                text(clip(&u.name, 60))
                    .size(19)
                    .font(font(true))
                    .color(p.ink),
            );
            "Contact safety"
        } else {
            "Blocked contacts"
        };
        if self.desktop.block_write.is_some() {
            body = body.push(text("Updating block…").color(p.muted));
        } else {
            match &dialog.status {
                None => body = body.push(text("Checking blocks…").color(p.muted)),
                Some(Err(err)) => {
                    body = body
                        .push(text(err.clone()).size(14).color(p.ink))
                        .push(action(
                            "Check again",
                            Msg::Safety(Op::Open(id, dialog.person.clone())),
                            p,
                        ));
                }
                Some(Ok(status)) => {
                    if let Some(blocked) = dialog.blocked() {
                        let label = if blocked { "Unblock" } else { "Block" };
                        let state = if blocked {
                            "You blocked this contact."
                        } else if status.between == Some(true) {
                            "A block exists between these accounts. This contact is not on your block list."
                        } else {
                            "You haven’t blocked this contact."
                        };
                        body=body.push(text(state).size(14).color(p.ink))
                            .push(text("Blocking stops this person from sending you direct messages. You can still see each other in shared groups. Group membership and bans stay unchanged.").size(14).color(p.muted));
                        if status.between.is_none() && !dialog.confirm {
                            body = body
                                .push(
                                    text("Only your block list could be checked.")
                                        .size(13)
                                        .color(p.muted),
                                )
                                .push(action(
                                    "Check again",
                                    Msg::Safety(Op::Open(id, dialog.person.clone())),
                                    p,
                                ));
                        }
                        if dialog.confirm {
                            body = body
                                .push(
                                    text(if blocked {
                                        "Remove this contact from your block list?"
                                    } else {
                                        "Add this contact to your block list?"
                                    })
                                    .size(15)
                                    .font(font(true))
                                    .color(p.ink),
                                )
                                .push(
                                    row![
                                        action("Cancel", Msg::Safety(Op::Review(false)), p),
                                        space().width(Fill),
                                        container(manage::primary(
                                            &format!("Confirm {}", label.to_lowercase()),
                                            Some(Msg::Safety(Op::Apply)),
                                            p,
                                            !blocked
                                        ))
                                        .width(150)
                                    ]
                                    .align_y(Center),
                                );
                        } else {
                            body = body.push(
                                row![
                                    action(label, Msg::Safety(Op::Review(true)), p),
                                    action("Blocked contacts", Msg::Safety(Op::Open(id, None)), p)
                                ]
                                .spacing(4),
                            );
                        }
                    } else if status.list.is_empty() {
                        body = body.push(text("No blocked contacts").color(p.muted));
                    } else {
                        for uid in &status.list {
                            let person = self
                                .chats
                                .iter()
                                .find(|c| c.peer.as_ref() == Some(uid))
                                .map(|c| User {
                                    id: uid.clone(),
                                    name: c.name.clone(),
                                    photo: c.photo.clone(),
                                })
                                .unwrap_or_else(|| User {
                                    id: uid.clone(),
                                    name: format!("User {uid}"),
                                    photo: None,
                                });
                            body = body.push(self.person_row(
                                id,
                                &person.name,
                                person.photo.as_deref(),
                                false,
                                Msg::Safety(Op::Open(id, Some(person.clone()))),
                                p,
                            ));
                        }
                    }
                }
            }
        }
        if !dialog.confirm {
            body=body.push(line(p)).push(text("To report a person, message or group, follow the steps in GroupMe. Nothing is submitted here.").size(13).color(p.muted))
            .push(action("GroupMe reporting instructions ↗",Msg::Safety(Op::Report),p));
        }
        (
            title,
            container(
                scrollable(body.padding([0, 6]))
                    .height(iced::Length::Shrink)
                    .direction(rail_direction())
                    .style(rail_style),
            )
            .max_height(340)
            .into(),
        )
    }
    pub(super) fn member_button(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let label = text(c.activity_label())
            .size(13)
            .color(if c.group { p.blue } else { p.muted })
            .wrapping(text::Wrapping::None);
        if let Some(topic) = &c.topic {
            let parent = self
                .chats
                .iter()
                .find(|g| g.id == topic.parent)
                .map_or("Parent group", |g| g.name.as_str());
            return button(text(clip(parent, 28)).size(13).color(p.blue))
                .padding(0)
                .style(styles::text)
                .on_press(Msg::Desk(Cmd::OpenGroup(topic.parent.clone())))
                .into();
        }
        if c.group {
            button(label)
                .padding(0)
                .on_press(Msg::Desk(Cmd::Members(id, i)))
                .style(styles::text)
                .into()
        } else {
            label.into()
        }
    }
}
