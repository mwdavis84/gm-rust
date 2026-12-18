use super::*;
use chat_service::Reply;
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
            Panel::Add(i, pt) => return self.attachment_menu(id, *i, *pt, t, p),
            Panel::Search(_) => ("Search messages", self.search_messages(id, p)),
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
            Panel::Plans(i) => self.plans_dialog(id, *i, p),
            Panel::Profile(u) => {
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
                let mut profile = column![
                    self.portrait(id, &u.name, 96., None, u.photo.as_deref()),
                    text(u.name.clone())
                        .font(font(true))
                        .size(22)
                        .color(p.ink)
                        .center()
                ]
                .align_x(Center)
                .spacing(14)
                .width(Fill);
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
                    profile = profile.push(
                        button(text(label).size(14).color(p.blue))
                            .padding(8)
                            .style(flat(p.side, p.field, 7.))
                            .on_press_maybe(
                                matches!(shared, Some(Ok(_)))
                                    .then(|| Msg::Desk(Cmd::Common(id, u.clone()))),
                            ),
                    );
                }
                ("", profile.into())
            }
            Panel::Account => {
                use crate::app::profile::Edit;
                let f = &self.desktop.account;
                let busy = f.picking || f.saving;
                let preview = match &f.photo {
                    Some(media) => self.thumb(media, 80.),
                    None => self.face(id, &f.name, 80., self.active.me.photo.as_deref(), false),
                };
                let mut photos =
                    row![action("Choose picture", Msg::AccountEdit(Edit::Pick), p)].align_y(Center);
                if f.photo.is_some() {
                    photos = photos.push(action("Undo", Msg::AccountEdit(Edit::Undo), p));
                }
                let mut content=column![
                    text("This changes your GroupMe account. Group nicknames and group-specific pictures stay the same.").color(p.muted).size(14),
                    container(column![preview,text(f.name.trim()).size(18).font(font(true)).color(p.ink).center(),photos].spacing(7).align_x(Center)).padding(12).center_x(Fill).style(panel(p.field,10.)),
                    text("Display name").size(13).font(font(true)).color(p.ink),
                    text_input("First and last name",&f.name).on_input_maybe((!busy).then_some(|name|Msg::AccountEdit(Edit::Name(name)))).style(manage::field_style(p)).padding(10).size(15)
                ].spacing(10);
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
                    container(
                        column![
                            scrollable(content.padding([0, 6]))
                                .height(Fill)
                                .direction(rail_direction())
                                .style(rail_style),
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
                            .align_y(Center)
                        ]
                        .spacing(12),
                    )
                    .height(Fill)
                    .max_height(432)
                    .into(),
                )
            }
            Panel::Members(i) => self.management(id, *i, p),
            Panel::Campus(f) => ("Campus", self.campus_view(f, p)),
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
            && self.chats[*i]
                .details
                .as_ref()
                .is_some_and(|g| g.manage(&self.active.me.id))
        {
            use crate::app::manage::{Edit, Page};
            header = header.push(action("+ Add", Msg::Manage(Edit::Go(Page::Invite)), p));
        }
        let header = header.push(tool(CLOSE, "Close", Msg::Desk(Cmd::Close), p));
        let card = container(column![header, body].spacing(12))
            .padding(18)
            .width(Fill)
            .max_width(if matches!(which, Panel::Plans(_) | Panel::Search(_)) {
                482
            } else if matches!(which, Panel::Members(_)) {
                456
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
    pub(super) fn member_button(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let label = text(c.activity_label())
            .size(13)
            .color(if c.group { p.blue } else { p.muted })
            .wrapping(text::Wrapping::None);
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
