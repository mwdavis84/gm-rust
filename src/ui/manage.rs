use super::*;
mod admission;
pub(super) mod settings;
use crate::app::manage::{Edit, Field, Page};
use chat_service::{
    GroupChange as Change, GroupInfo, Member, MemberAction as Act, Role, Status, User,
};
use iced::widget::column;
pub(super) const SETTINGS: &str = "M4 6h5m4 0h7M4 12h10m4 0h2M4 18h3m4 0h9M13 6a2 2 0 1 1-4 0 2 2 0 0 1 4 0M18 12a2 2 0 1 1-4 0 2 2 0 0 1 4 0M11 18a2 2 0 1 1-4 0 2 2 0 0 1 4 0";
const PEOPLE: &str =
    "M14 8a4 4 0 1 1-8 0 4 4 0 0 1 8 0M3 21v-2a7 5 0 0 1 14 0v2M17 5q6 4 0 7M19 15q3 1 3 5";
fn edit(e: Edit) -> Msg {
    Msg::Manage(e)
}
fn go(p: Page) -> Msg {
    edit(Edit::Go(p))
}
fn review(c: Change) -> Msg {
    edit(Edit::Review(Box::new(c)))
}
fn label(a: Act) -> &'static str {
    match a {
        Act::Promote => "Make admin",
        Act::Demote => "Remove admin role",
        Act::Remove => "Remove from group",
        Act::Ban => "Ban from group",
        Act::Transfer => "Transfer ownership",
    }
}
pub(super) fn primary(name: &str, msg: Option<Msg>, p: Colors, danger: bool) -> View<'static> {
    let color = if danger { rgb(0xb52b43) } else { rgb(0x007ab9) };
    button(
        container(
            text(name.to_owned())
                .font(font(true))
                .size(14)
                .color(if msg.is_some() { Color::WHITE } else { p.muted }),
        )
        .center_x(Fill),
    )
    .padding([10, 12])
    .style(flat(
        if msg.is_some() { color } else { p.field },
        color.scale_alpha(0.85),
        8.,
    ))
    .on_press_maybe(msg)
    .into()
}
pub(super) fn field_style(p: Colors) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |theme, status| {
        let focus = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: p.base.into(),
            border: Border::default().rounded(7).width(1).color(if focus {
                p.blue
            } else {
                p.rule
            }),
            ..input(p)(theme, status)
        }
    }
}
fn field(label: &str, value: &str, key: Field, p: Colors) -> View<'static> {
    column![
        text(label.to_owned()).size(12).color(p.muted),
        text_input(label, value)
            .on_input(move |s| edit(Edit::Input(key, s)))
            .size(15)
            .padding(10)
            .style(field_style(p))
    ]
    .spacing(4)
    .into()
}
fn confirm(change: &Change, g: &GroupInfo, p: Colors) -> View<'static> {
    let (name, description, danger) = match change {
        Change::Admission { after, .. } => (
            "Save access settings",
            format!(
                "Change access to “{}”? {}{}",
                g.name,
                after.audience(),
                if after.approval == Some(true) && after.ask == Some(true) {
                    format!("\nJoin question · {}", after.question)
                } else {
                    String::new()
                }
            ),
            after.searchable == Some(true) || after.approval == Some(false),
        ),
        Change::Decide { approve, requests } => {
            let verb = if *approve { "Approve" } else { "Decline" };
            (
                verb,
                format!(
                    "{verb} requests to join “{}” from {}?",
                    g.name,
                    requests
                        .iter()
                        .map(|r| r.user.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                !*approve,
            )
        }
        Change::Delete => (
            "Delete group",
            format!("Delete “{}” for everyone? This cannot be undone.", g.name),
            true,
        ),
        Change::Leave => (
            "Leave group",
            format!("Leave “{}”? You may need an invitation to return.", g.name),
            true,
        ),
        Change::Member(a, m) => {
            let n = &m.user.name;
            let message = match a {
                Act::Remove => format!(
                    "Remove {n} from “{}”? They will lose access to this group.",
                    g.name
                ),
                Act::Ban => format!("Prevent {n} from rejoining “{}”?", g.name),
                Act::Transfer => format!(
                    "Make {n} the owner of “{}”? You will give up ownership and the ability to delete this group.",
                    g.name
                ),
                Act::Promote => {
                    format!("Allow {n} to manage members and settings for “{}”?", g.name)
                }
                Act::Demote => format!("Take away {n}’s admin privileges in “{}”?", g.name),
            };
            (label(*a), message, *a != Act::Promote)
        }
        Change::Add(users) => (
            "Add members",
            format!(
                "Add {} to “{}”?",
                users
                    .iter()
                    .map(|u| u.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                g.name
            ),
            false,
        ),
        Change::Details { .. } => (
            "Save changes",
            format!("Update the details everyone sees in “{}”?", g.name),
            false,
        ),
        Change::Personal { .. } => (
            "Save profile",
            format!("Update your profile only in “{}”?", g.name),
            false,
        ),
    };
    column![
        container(scrollable(text(description).size(16).color(p.ink))).max_height(180),
        primary(name, Some(edit(Edit::Approve)), p, danger),
        action("Cancel", edit(Edit::Cancel), p)
    ]
    .spacing(14)
    .into()
}

impl App {
    pub(super) fn info_rail(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let item = |path: &str, name: &str, msg| settings::destination(path, name, msg, p, false);
        let mut panel_body = column![
            self.portrait(id, &c.name, 82., c.avatar, c.photo.as_deref()),
            text(clip(&c.name, 60))
                .size(21)
                .color(p.ink)
                .font(font(true))
                .center()
        ]
        .align_x(Center)
        .spacing(5);
        if let Some(topic) = &c.topic {
            panel_body = panel_body.push(item(
                "M19 12H5m6-6-6 6 6 6",
                "Parent group",
                Msg::Desk(Cmd::OpenGroup(topic.parent.clone())),
            ));
        } else if let Some(g) = &c.details
            && !g.topic.trim().is_empty()
        {
            panel_body = panel_body.push(text(clip(&g.topic, 160)).center().size(14).color(p.muted))
        }
        panel_body = panel_body.push(item(
            attachments::GALLERY,
            "Gallery",
            Msg::View(Action::Gallery(id)),
        ));
        panel_body = panel_body.push(item(
            plans::CALENDAR,
            "Calendar",
            plans::browse(id, i, chat_service::Section::Calendar),
        ));
        if self.active.service.supports_message_pins() {
            panel_body = panel_body.push(item(
                super::message_pins::PIN,
                "Pinned messages",
                crate::app::message_pins::msg(crate::app::message_pins::Op::Open(id, i)),
            ));
        }
        if c.group && c.topic.is_none() {
            panel_body = panel_body
                .push(item(
                    plans::POLL,
                    "Polls",
                    plans::browse(id, i, chat_service::Section::Polls),
                ))
                .push(settings::counted(
                    PEOPLE,
                    "Members",
                    Msg::Desk(Cmd::Members(id, i)),
                    p,
                    false,
                    self.desktop.requests.count(&c.id),
                ));
        }
        panel_body = panel_body.push(item(
            SETTINGS,
            "Settings",
            Msg::Desk(Cmd::ChatSettings(id, i)),
        ));
        let mut topics = self
            .chats
            .iter()
            .filter(|g| !g.archived && g.topic.as_ref().is_some_and(|t| t.parent == c.id))
            .peekable();
        if topics.peek().is_some() {
            panel_body = panel_body.push(
                text("Topics")
                    .color(p.muted)
                    .size(14)
                    .font(font(true))
                    .width(Fill),
            );
            for child in topics {
                let t = child.topic.as_ref().unwrap();
                let label = if child.unread > 0 {
                    format!("{}  ·  {}", t.name, child.unread)
                } else {
                    t.name.clone()
                };
                panel_body = panel_body.push(item(
                    if t.access == chat_service::TopicAccess::Admins {
                        "M3 9h5l12-5v16L8 15H3ZM6 15l2 6h4l-2-5"
                    } else {
                        "M10 3 6 21M18 3l-4 18M4 9h17M3 15h17"
                    },
                    &label,
                    Msg::Desk(Cmd::OpenGroup(child.id.clone())),
                ));
            }
            panel_body = panel_body.push(line(p));
        }
        container(
            scrollable(
                panel_body
                    .width(Fill)
                    .padding(iced::Padding::ZERO.right(10)),
            )
            .direction(rail_direction())
            .style(rail_style),
        )
        .width(292)
        .height(Fill)
        .padding([18, 14])
        .style(panel(p.side, 0.))
        .into()
    }
    pub(super) fn chat_settings(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let item = |path: &str, name: &str, msg| settings::destination(path, name, msg, p, false);
        let mut panel_body = column![].spacing(2);
        panel_body = panel_body.push(item(
            PHOTO,
            "Appearance",
            appearance::msg(appearance::Op::Open(id, Some(i))),
        ));
        if c.group && c.topic.is_none() {
            panel_body = panel_body.push(item(
                SETTINGS,
                "Group settings",
                edit(Edit::Open(id, i, Page::Settings)),
            ));
        } else if let Some(uid) = &c.peer {
            panel_body = panel_body.push(item(
                PEOPLE,
                "View profile",
                Msg::Desk(Cmd::Profile(
                    id,
                    User {
                        id: uid.clone(),
                        name: c.name.clone(),
                        photo: c.photo.clone(),
                    },
                )),
            ));
        }
        if self.active.service.supports_blocks() {
            let person = c.peer.as_ref().map(|uid| User {
                id: uid.clone(),
                name: c.name.clone(),
                photo: c.photo.clone(),
            });
            panel_body = panel_body.push(item(
                "M21 12a9 9 0 1 1-18 0 9 9 0 1 1 18 0M6 6l12 12",
                if person.is_some() {
                    "Block or unblock"
                } else {
                    "Blocked contacts"
                },
                Msg::Safety(safety::Op::Open(id, person)),
            ));
        }
        panel_body = panel_body.push(item(
            "M12 3 2 21h20ZM12 9v5M12 17v1",
            if c.group {
                "Report group"
            } else {
                "Report contact"
            },
            Msg::Safety(safety::Op::Report),
        ));

        inbox::rail_menu(panel_body.into())
    }
    pub(super) fn former_groups(&self, p: Colors) -> View<'_> {
        use crate::app::former::{HELP, Op};
        use chat_service::Eligibility::*;
        let f = &self.desktop.former;
        let search = text_input("Search former groups", &f.query)
            .style(field_style(p))
            .size(14)
            .padding(10)
            .on_input_maybe(
                f.joining
                    .is_none()
                    .then_some(|q| Msg::Former(Op::Search(q))),
            );
        let mut body = column![].spacing(9);
        if f.loading {
            body = body.push(text("Checking former groups…").color(p.muted));
        }
        if !f.error.is_empty() {
            body = body.push(text(&f.error).color(p.ink).size(14));
        }
        if !f.loading && f.error.is_empty() && f.filtered().next().is_none() {
            body = body.push(
                text(if f.groups.is_empty() {
                    "No former groups"
                } else {
                    "No matching groups"
                })
                .color(p.muted),
            );
        }
        for (index, g) in f.filtered().enumerate() {
            let label = match g.eligibility {
                Left => "You left this group",
                Removed => "Removed · A member must add you back",
                Pending => "Waiting for approval",
                Unavailable => "Rejoining unavailable",
                Denied => "Request declined · Check GroupMe",
            };
            let mut tile = column![
                text(&g.name).size(15).font(font(true)).color(p.ink),
                text(label).size(13).color(p.muted)
            ]
            .spacing(5);
            if f.joining.as_ref() == Some(&g.id) {
                tile = tile.push(text("Checking membership…").size(13).color(p.blue));
            } else if f.confirm.as_ref() == Some(&g.id) {
                tile = tile
                    .push(
                        text("Rejoin this group? Approval may be required.")
                            .size(14)
                            .color(p.ink),
                    )
                    .push(
                        row![
                            action("Cancel", Msg::Former(Op::Review(None)), p),
                            container(primary(
                                "Confirm rejoin",
                                Some(Msg::Former(Op::Confirm)),
                                p,
                                false
                            ))
                            .width(132)
                        ]
                        .spacing(8),
                    );
            } else if g.eligibility == Left && f.joining.is_none() {
                tile = tile.push(action(
                    "Rejoin",
                    Msg::Former(Op::Review(Some(g.id.clone()))),
                    p,
                ));
            }
            if index > 0 {
                body = body.push(line(p));
            }
            body = body.push(
                row![avatar(&g.name, 36., None, true), tile.width(Fill)]
                    .spacing(12)
                    .align_y(Center),
            );
        }
        let mut tools = row![
            action("GroupMe help ↗", Msg::Url(HELP.into()), p),
            space().width(Fill)
        ];
        if !f.loading && f.joining.is_none() {
            tools = tools.push(action("Refresh", Msg::Former(Op::Open), p));
        }
        container(
            column![
                search,
                scrollable(body.padding([0, 6]))
                    .height(Fill)
                    .direction(rail_direction())
                    .style(rail_style),
                tools
            ]
            .spacing(12),
        )
        .height(Fill)
        .max_height(534)
        .into()
    }
    fn edit_page(&self, id: Id, g: &GroupInfo, p: Colors) -> View<'static> {
        let uid = &self.active.me.id;
        let f = &self.desktop.manage;
        let own = f.page == Page::Personal;
        let me = g.find(uid);
        let can_edit = if own { me.is_some() } else { g.manage(uid) };
        let (name, photo) = if own {
            me.map(|m| (&m.user.name, m.user.photo.as_deref()))
                .unwrap_or((&self.active.me.name, None))
        } else {
            (&g.name, g.photo.as_deref())
        };
        let picture = if let Some(m) = &f.photo {
            self.thumb(m, 58.)
        } else {
            self.face(id, name, 58., photo, !own)
        };
        let mut form = column![].spacing(11).width(Fill);
        if can_edit {
            form = form.push(
                row![
                    picture,
                    if f.photo.is_some() {
                        row![
                            action(
                                "Edit",
                                picture::msg(picture::Op::Open(id, picture::Target::Group)),
                                p
                            ),
                            action("Undo photo", edit(Edit::ClearPhoto), p)
                        ]
                        .into()
                    } else {
                        action("Choose photo", edit(Edit::Pick), p)
                    }
                ]
                .align_y(Center)
                .spacing(8),
            );
            if own {
                form = form.push(field(
                    "Nickname",
                    f.nickname.as_deref().unwrap_or(name),
                    Field::Nickname,
                    p,
                ))
            } else {
                form = form
                    .push(field(
                        "Group name",
                        f.name.as_deref().unwrap_or(name),
                        Field::Name,
                        p,
                    ))
                    .push(field(
                        "Topic",
                        f.topic.as_deref().unwrap_or(&g.topic),
                        Field::Topic,
                        p,
                    ))
            }
            let change = f
                .change(g, uid)
                .filter(|change| g.validate(uid, change).is_ok());
            form = form.push(primary("Save changes", change.map(review), p, false));
        } else {
            form = form
                .push(text(g.name.clone()).size(18).font(font(true)).color(p.ink))
                .push(text(g.topic.clone()).size(14).color(p.muted))
                .push(
                    text("Only group admins can edit these details.")
                        .size(13)
                        .color(p.muted),
                );
        }
        container(
            scrollable(container(form).padding(iced::Padding::default().right(14)))
                .style(rail_style),
        )
        .max_height(330)
        .into()
    }

    fn member_line(
        &self,
        id: Id,
        user: &User,
        m: Option<&Member>,
        g: &GroupInfo,
        p: Colors,
    ) -> View<'static> {
        let uid = &self.active.me.id;
        let page = self.desktop.manage.page;
        let selected = self.desktop.manage.selected.iter().any(|u| u.id == user.id);
        let role = match m.map(|m| (m.role, m.status)) {
            Some((Role::Owner, _)) => "Owner",
            Some((_, Status::Banned)) => "Banned",
            Some((_, Status::Removed)) => "Removed",
            Some((_, Status::Left)) => "Left",
            Some((Role::Admin, _)) => "Admin",
            _ if user.id == *uid => "You",
            _ => "",
        };
        let label = container(
            column![
                text(clip(&user.name, 50))
                    .wrapping(text::Wrapping::None)
                    .size(15)
                    .color(p.ink)
            ]
            .push(if role.is_empty() {
                View::from(space().height(0))
            } else {
                View::from(text(role).size(12).color(p.muted))
            }),
        )
        .width(Fill)
        .clip(true);
        let msg = match (page, m) {
            (Page::Invite, _) => edit(Edit::Toggle(user.clone())),
            (Page::Transfer, Some(m)) => review(Change::Member(Act::Transfer, m.clone())),
            _ => Msg::Desk(Cmd::Profile(id, user.clone())),
        };
        let mut content = row![
            self.face(id, &user.name, 36., user.photo.as_deref(), false),
            label
        ]
        .align_y(Center)
        .spacing(10);
        if page == Page::Invite {
            content = content.push(icon(
                if selected {
                    "M4 12l5 5L20 6"
                } else {
                    "M5 12h14M12 5v14"
                },
                if selected { p.blue } else { p.muted },
                20.,
                false,
            ))
        }
        let mut row = row![
            button(content)
                .padding(7)
                .width(Fill)
                .on_press(msg)
                .style(flat(if selected { p.active } else { p.side }, p.field, 7.))
        ]
        .align_y(Center);
        if let Some(m) = m {
            if page == Page::People
                && [Act::Remove, Act::Demote, Act::Promote, Act::Transfer]
                    .iter()
                    .any(|a| g.allows(uid, *a, m))
            {
                row = row.push(
                    tool("M5 12h.01M12 12h.01M19 12h.01M5 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2M12 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2M19 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2","Manage member",edit(Edit::Actions(m.clone())),p),
                );
            } else if page == Page::Former && g.allows(uid, Act::Ban, m) {
                row = row.push(action(
                    "Ban",
                    review(Change::Member(Act::Ban, m.clone())),
                    p,
                ))
            }
        }
        container(row)
            .padding(iced::Padding::default().right(11))
            .height(54)
            .into()
    }
    pub(super) fn management(&self, id: Id, i: usize, p: Colors) -> (&'static str, View<'_>) {
        let f = &self.desktop.manage;
        let c = &self.chats[i];
        let uid = &self.active.me.id;
        let title = match f.page {
            Page::Admission => "Visibility and admission",
            Page::Requests => "Join requests",
            Page::Settings => "Group settings",
            Page::Details => "Edit group details",
            Page::Personal => "My group profile",
            Page::People | Page::Former | Page::Banned => "Members",
            Page::Invite if f.after_creation => "Add people",
            Page::Invite => "Add members",
            Page::Transfer => "Transfer ownership",
            Page::Actions => "Manage member",
        };
        if c.admin_busy || c.loading_members && (c.details.is_none() || f.page.access()) {
            return (
                title,
                text(if c.admin_busy {
                    "Saving changes…"
                } else {
                    "Loading group…"
                })
                .color(p.muted)
                .into(),
            );
        }
        if f.page.access() && c.members.is_none() {
            let message = if c.notice.is_empty() {
                "Couldn’t verify current group access."
            } else {
                &c.notice
            };
            return (
                title,
                column![
                    text(message.to_owned()).color(p.muted),
                    action("Retry", go(f.page), p)
                ]
                .spacing(10)
                .into(),
            );
        }
        let Some(g) = &c.details else {
            return (
                title,
                text(if c.notice.is_empty() {
                    "Group details unavailable".to_owned()
                } else {
                    c.notice.clone()
                })
                .color(p.muted)
                .into(),
            );
        };
        if f.page.access() && !g.admin(uid) {
            return (title, text("Admin access required.").color(p.muted).into());
        }
        if let Some(change) = &f.confirm {
            return ("Confirm change", confirm(change, g, p));
        }
        let mut body = column![].spacing(10).width(Fill);
        if f.page.roster() && g.admin(uid) {
            let count = self.desktop.requests.count(&c.id);
            if count > 0 || self.desktop.requests.unavailable {
                body = body.push(settings::request_row(go(Page::Requests), p, count));
            }
            body = body.push(choices::tabs(
                [
                    (Page::People, "Current"),
                    (Page::Former, "Former"),
                    (Page::Banned, "Banned"),
                ]
                .map(|(page, label)| (label, f.page == page, go(page))),
                p,
            ));
        }
        if !f.page.roster() && !f.error.is_empty() {
            body = body.push(text(f.error.clone()).color(p.ink).size(13))
        }
        if f.page.access() {
            return (
                title,
                body.push(admission::view(self, id, f, g, uid, p)).into(),
            );
        }
        if matches!(f.page, Page::Details | Page::Personal | Page::Transfer) {
            body = body.push(action("‹  Group settings", go(Page::Settings), p))
        }
        if f.page == Page::Invite && f.after_creation {
            body = body.push(
                row![
                    text(format!(
                        "{} is ready. You can add people later.",
                        clip(&g.name, 36)
                    ))
                    .width(Fill)
                    .size(14)
                    .color(p.muted),
                    action("Skip", Msg::Desk(Cmd::Close), p)
                ]
                .spacing(10)
                .align_y(Center),
            );
        } else if f.page == Page::Invite {
            body = body.push(row![
                action("‹  Members", go(Page::People), p),
                space().width(Fill),
                action(
                    "Campus",
                    crate::app::campus::msg(crate::app::campus::Op::Invite),
                    p
                )
            ]);
        } else if f.page == Page::Actions {
            body = body.push(action("‹  Members", go(Page::People), p))
        }
        if f.loading {
            return (
                title,
                body.push(text("Loading…").size(14).color(p.muted)).into(),
            );
        }
        if f.page == Page::Settings {
            return (title, body.push(self.group_settings(id, g, p)).into());
        }
        if matches!(f.page, Page::Details | Page::Personal) {
            return (title, body.push(self.edit_page(id, g, p)).into());
        }
        if f.page == Page::Actions {
            if let Some(m) = &f.target {
                body = body.push(self.member_line(id, &m.user, Some(m), g, p));
                for a in [Act::Promote, Act::Demote, Act::Transfer, Act::Remove] {
                    if g.allows(uid, a, m) {
                        if a == Act::Remove {
                            body = body.push(line(p))
                        }
                        body = body.push(settings::member_action(a, m, p))
                    }
                }
            }
            return (title, body.into());
        }
        let query = f.query.trim().to_lowercase();
        let matches = |u: &User| query.is_empty() || u.name.to_lowercase().contains(&query);
        let mut rows: Vec<(&User, Option<&Member>)> = vec![];
        match f.page {
            Page::Invite => {
                let existing = g
                    .members
                    .iter()
                    .map(|m| &m.user.id)
                    .collect::<std::collections::HashSet<_>>();
                for u in f.people.iter().flatten() {
                    if !existing.contains(&u.id) && matches(u) {
                        rows.push((u, None))
                    }
                }
            }
            Page::Former | Page::Banned if g.admin(uid) => {
                for m in f.former.iter().flatten() {
                    if matches(&m.user)
                        && ((m.status == Status::Banned) == (f.page == Page::Banned))
                    {
                        rows.push((&m.user, Some(m)))
                    }
                }
            }
            Page::People | Page::Transfer => {
                for m in &g.members {
                    if matches(&m.user)
                        && (f.page == Page::People || g.allows(uid, Act::Transfer, m))
                    {
                        rows.push((&m.user, Some(m)))
                    }
                }
            }
            _ => {}
        }
        body = body.push(
            text_input(
                if f.page == Page::Invite {
                    "Search GroupMe contacts"
                } else {
                    "Search members"
                },
                &f.query,
            )
            .on_input(|s| edit(Edit::Input(Field::Search, s)))
            .padding(10)
            .size(14)
            .style(field_style(p)),
        );
        if f.page == Page::Invite && !f.selected.is_empty() {
            let mut chips = row![].spacing(6);
            for user in &f.selected {
                chips = chips.push(
                    button(
                        row![
                            self.face(id, &user.name, 22., user.photo.as_deref(), false),
                            text(clip(&user.name, 18)).size(13).color(p.ink),
                            icon(CLOSE, p.blue, 12., false)
                        ]
                        .align_y(Center)
                        .spacing(6),
                    )
                    .style(flat(p.active, p.field, 18.))
                    .padding([4, 9])
                    .on_press(edit(Edit::Toggle(user.clone()))),
                );
            }
            body = body.push(
                scrollable(chips)
                    .direction(scrollable::Direction::Horizontal(
                        scrollable::Scrollbar::new().width(4).scroller_width(3),
                    ))
                    .style(rail_style)
                    .width(Fill)
                    .height(37),
            );
        }
        if f.page.inactive() && f.loading_former {
            body = body.push(
                container(text("Loading members…").size(14).color(p.muted))
                    .center_x(Fill)
                    .padding(16),
            );
        } else if f.page.roster() && !f.error.is_empty() {
            body = body.push(
                column![
                    text(&f.error).size(14).color(p.ink),
                    action("Try again", go(f.page), p)
                ]
                .align_x(Center)
                .width(Fill)
                .spacing(6),
            );
        } else if rows.is_empty() {
            let message = match f.page {
                Page::Former if query.is_empty() => "No former members",
                Page::Banned if query.is_empty() => "No banned members",
                _ => "No matching people",
            };
            body = body.push(
                container(text(message).size(14).color(p.muted))
                    .center_x(Fill)
                    .padding(16),
            );
        } else {
            // Share the filtered roster between the virtual list's key and row callbacks.
            let rows = std::rc::Rc::new(rows);
            let keys = rows.clone();
            let list = Element::new(List {
                len: rows.len(),
                seek: None,
                measure: None,
                fixed: Some(54.),
                revision: 0,
                from_bottom: false,
                prefetch: None,
                key: Box::new(move |j| {
                    hash((
                        i,
                        c.revision,
                        self.dark,
                        f.generation,
                        f.page,
                        &keys[j].0.id,
                        f.selected.iter().any(|u| u.id == keys[j].0.id),
                    ))
                }),
                build: Box::new(move |j| self.member_line(id, rows[j].0, rows[j].1, g, p)),
            });
            let list = scrollable(list).id("people").style(rail_style);
            body = body.push(match f.page {
                Page::Invite => list.height(if f.selected.is_empty() { 172 } else { 125 }),
                Page::Transfer => list.height(218),
                _ => list.height(Fill),
            });
        }
        if f.page == Page::Invite {
            let count = f.selected.len();
            body = body.push(primary(
                &format!("Add selected ({count})"),
                (count > 0).then(|| review(Change::Add(f.selected.clone()))),
                p,
                false,
            ));
        }
        (title, body.into())
    }
}
