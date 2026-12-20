use super::*;
use iced::widget::column;

const PROFILE: &str = "M16 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M4 21v-2a8 5 0 0 1 16 0v2";
const REQUESTS: &str = "M3 4h18v16H3ZM8 12l3 3 5-6";
const TRANSFER: &str = "M3 7h17l-4-4M21 17H4l4 4";
const LEAVE: &str = "M11 4H4v16h7M10 12h11l-4-4m4 4-4 4";
const DELETE: &str = "M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7";
const REMOVE: &str = "M14 8a4 4 0 1 1-8 0 4 4 0 1 1 8 0M3 21v-2a7 5 0 0 1 12-3M16 12h6";
const ROLE: &str = "M12 3l8 3v6q0 6-8 10-8-4-8-10V6ZM8 12l3 3 5-6";

pub(in crate::ui) fn destination(
    path: &str,
    label: &str,
    msg: Msg,
    p: Colors,
    danger: bool,
) -> View<'static> {
    counted(path, label, msg, p, danger, 0)
}

pub(in crate::ui) fn counted(
    path: &str,
    label: &str,
    msg: Msg,
    p: Colors,
    danger: bool,
    count: usize,
) -> View<'static> {
    let ink = if !danger {
        p.ink
    } else if p.base.r < 0.5 {
        rgb(0xff8295)
    } else {
        rgb(0xb3233a)
    };
    let mut content = row![
        icon(path, if danger { ink } else { p.muted }, 19., false),
        text(label.to_owned()).size(15).color(ink).width(Fill),
    ];
    if count > 0 {
        content = content.push(request_queue::badge(count));
    }
    button(
        content
            .push(icon(choices::NEXT, p.muted, 14., false))
            .align_y(Center)
            .spacing(12),
    )
    .on_press(msg)
    .width(Fill)
    .padding([11, 6])
    .style(flat(Color::TRANSPARENT, p.active, 7.))
    .into()
}

pub(in crate::ui) fn request_row(msg: Msg, p: Colors, n: usize) -> View<'static> {
    counted(REQUESTS, "Join requests", msg, p, false, n)
}

pub(super) fn member_action(action: Act, m: &Member, p: Colors) -> View<'static> {
    let path = match action {
        Act::Demote | Act::Promote => ROLE,
        Act::Remove | Act::Ban => REMOVE,
        Act::Transfer => TRANSFER,
    };
    destination(
        path,
        label(action),
        review(Change::Member(action, m.clone())),
        p,
        matches!(action, Act::Remove | Act::Ban),
    )
}

impl App {
    pub(super) fn group_settings(&self, id: Id, g: &GroupInfo, p: Colors) -> View<'static> {
        let uid = &self.active.me.id;
        let mut identity = column![text(g.name.clone()).size(17).font(font(true)).color(p.ink)]
            .spacing(3)
            .width(Fill);
        if !g.topic.trim().is_empty() {
            identity = identity.push(text(g.topic.clone()).size(13).color(p.muted))
        }
        let mut summary = row![
            self.face(id, &g.name, 52., g.photo.as_deref(), true),
            identity
        ]
        .align_y(Center)
        .spacing(12);
        if g.manage(uid) {
            summary = summary.push(action("Edit", go(Page::Details), p));
        }
        let mut body = column![container(summary).padding([8, 4]), line(p)].spacing(4);
        if g.find(uid).is_some() {
            body = body
                .push(destination(
                    PROFILE,
                    "My profile in this group",
                    go(Page::Personal),
                    p,
                    false,
                ))
                .push(destination(PEOPLE, "Members", go(Page::People), p, false));
            body = body.push(destination(
                HEART,
                "Group like and notices",
                crate::app::signals::msg(crate::app::signals::Op::Open(id, self.index(id))),
                p,
                false,
            ));
            if g.admin(uid) {
                body = body
                    .push(line(p))
                    .push(destination(
                        choices::LOCK,
                        "Visibility and admission",
                        go(Page::Admission),
                        p,
                        false,
                    ))
                    .push(request_row(
                        go(Page::Requests),
                        p,
                        self.desktop.requests.count(&self.chats[self.index(id)].id),
                    ));
            }
            body = body.push(line(p));
            if g.owner(uid) {
                body = body
                    .push(destination(
                        TRANSFER,
                        "Transfer ownership",
                        go(Page::Transfer),
                        p,
                        false,
                    ))
                    .push(destination(
                        DELETE,
                        "Delete group",
                        review(Change::Delete),
                        p,
                        true,
                    ));
            } else {
                body = body.push(destination(
                    LEAVE,
                    "Leave group",
                    review(Change::Leave),
                    p,
                    true,
                ));
            }
        }
        scrollable(body.padding(iced::Padding::ZERO.right(10)))
            .height(iced::Length::Shrink)
            .direction(rail_direction())
            .style(rail_style)
            .into()
    }
}
