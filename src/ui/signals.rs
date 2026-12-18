use super::*;
use crate::app::signals::{Form, Op, msg};
use chat_service::{GroupUpdate as U, MessageKind as K};
use iced::widget::column;

impl App {
    pub(super) fn signal_view(&self, id: Id, i: usize, f: &Form, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let mut body =
            column![text(c.name.clone()).font(font(true)).size(16).color(p.ink)].spacing(10);
        if !f.status.is_empty() {
            body = body.push(text(f.status.clone()).size(14).color(p.ink));
        }
        if let Some(s) = &f.settings {
            let eligible = s.admin
                && !c.archived
                && c.details
                    .as_ref()
                    .is_some_and(|g| g.admin(&self.active.me.id));
            if f.picking && eligible {
                return scrollable(self.picker_view(id, &None, true, p))
                    .height(390)
                    .style(rail_style)
                    .into();
            }

            let tile = |name: &str, icon: &Icon, color| {
                container(
                    column![
                        container(self.glyph(icon, 34., p)).center(40),
                        text(name.to_owned()).size(13).font(font(true)).color(p.ink)
                    ]
                    .spacing(4)
                    .align_x(Center),
                )
                .center_x(Fill)
                .padding(10)
                .style(panel(color, 10.))
            };
            let mut icons = row![tile("Current like", &s.icon, p.field)].spacing(10);
            if let Some(next) = &f.choice {
                icons = icons.push(tile("New like", next, p.active));
            }
            body = body.push(icons);
            if eligible && !c.admin_busy {
                let option = |name: &str, op| {
                    button(
                        container(
                            text(name.to_owned())
                                .size(14)
                                .font(font(true))
                                .color(p.blue),
                        )
                        .center_x(Fill),
                    )
                    .padding([9, 4])
                    .style(flat(Color::TRANSPARENT, p.active, 8.))
                    .on_press(msg(op))
                };
                let mut actions = row![option("Choose PowerUp", Op::Pick(true))].spacing(10);
                if s.icon != Icon::default() || f.choice.is_some() {
                    actions = actions.push(option("Use heart", Op::Choose(Icon::default())));
                }
                body = body.push(actions);
                if f.choice.is_some() {
                    body = body.push(manage::primary(
                        "Save group like",
                        Some(msg(Op::Save)),
                        p,
                        false,
                    ));
                }
            } else if !eligible {
                body = body.push(
                    text("Only owners and admins can change the group like.")
                        .size(14)
                        .color(p.muted),
                );
            }
            body = body.push(space().height(2)).push(
                row![
                    text("Group settings")
                        .size(16)
                        .font(font(true))
                        .color(p.ink)
                        .width(Fill),
                    text("Read only").size(13).color(p.muted)
                ]
                .align_y(Center),
            );
            let item = |name: &str, value: &str| {
                row![
                    text(name.to_owned()).size(14).color(p.muted).width(Fill),
                    text(value.to_owned())
                        .size(14)
                        .color(p.ink)
                        .width(Fill)
                        .align_x(iced::alignment::Horizontal::Right)
                ]
                .spacing(12)
                .align_y(Center)
            };
            let mut policies = column![item(
                "All notices",
                match s.all {
                    Some(true) => "On",
                    Some(false) => "Off",
                    None => "Unknown",
                }
            )]
            .spacing(8);
            for (name, values) in &s.categories {
                let value = if values.is_empty() {
                    "None listed".into()
                } else {
                    values.join(", ")
                };
                policies = policies.push(item(name, &value));
            }
            policies = policies
                .push(line(p))
                .push(item("Quiet removals", "GroupMe decides"))
                .push(item("Voice restrictions", "Unknown"))
                .push(item(
                    "Copilot access",
                    s.copilot.as_deref().unwrap_or("Unknown"),
                ));
            body = body.push(line(p)).push(container(policies).padding([4, 0]));
        }
        container(scrollable(body.padding(iced::Padding::new(2.).right(14.))).style(rail_style))
            .max_height(490)
            .into()
    }
    pub(super) fn notice_list(&self, id: Id, i: usize, j: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let e = &c.entries[j];
        let heading = format!("{} {}", e.span, e.notice_group().unwrap_or("updates"));
        let toggle = button(
            row![
                text(heading)
                    .size(14)
                    .font(font(true))
                    .color(p.ink)
                    .width(Fill),
                text(if e.expanded { "Hide" } else { "Show" })
                    .size(13)
                    .color(p.blue)
            ]
            .align_y(Center),
        )
        .padding([9, 12])
        .style(flat(p.field, p.active, 8.))
        .on_press(Msg::Expand(i, e.id.clone()));
        let mut list = column![toggle].spacing(6);
        if e.expanded {
            for entry in c.entries.range(j..j + e.span) {
                let mut detail = row![
                    text(entry.time.clone()).size(12).width(61).color(p.muted),
                    text(if entry.body.is_empty() {
                        "Group update".into()
                    } else {
                        entry.body.clone()
                    })
                    .size(14)
                    .width(Fill)
                    .color(p.ink)
                ]
                .spacing(8)
                .align_y(Center);
                if let K::Update(U::Pin(Some(mid))) = &entry.kind
                    && c.group
                {
                    detail =
                        detail.push(action("View", Msg::Desk(Cmd::Jump(id, i, mid.clone())), p));
                }
                list = list.push(container(detail).padding([3, 12]));
            }
            if c.group
                && let Some((label, op)) = self.notice_action(id, i, e)
                && !matches!(e.kind, K::Update(U::Pin(_)))
            {
                list = list.push(container(action(label, op, p)).padding([0, 4]));
            } else {
                list = list.push(space().height(4));
            }
        }
        container(list)
            .width(Fill)
            .max_width(460)
            .style(panel(p.field, 9.))
            .into()
    }
    fn notice_action(&self, id: Id, i: usize, e: &Entry) -> Option<(&'static str, Msg)> {
        match &e.kind {
            K::Update(U::Topic | U::Details) => Some(("Group info", Msg::Desk(Cmd::Info(id, i)))),
            K::Update(U::Role) => Some(("Members", Msg::Desk(Cmd::Members(id, i)))),
            K::Update(U::Pin(Some(mid))) => {
                Some(("Go to message", Msg::Desk(Cmd::Jump(id, i, mid.clone()))))
            }
            K::Update(U::Like) => Some(("Group like", msg(Op::Open(id, i)))),
            K::PlanNotice(key) if key.0 == chat_service::Section::Polls => {
                Some(("Open poll", plans::detail(id, i, key)))
            }
            _ => None,
        }
    }
    pub(super) fn notice_detail(&self, id: Id, i: usize, e: &Entry, p: Colors) -> View<'static> {
        let label = if e.body.trim().is_empty() {
            "Group update".into()
        } else {
            e.body.clone()
        };
        let mut detail = column![text(label).size(13).center().color(p.muted)].align_x(Center);
        if self.chats[i].group
            && let Some((name, op)) = self.notice_action(id, i, e)
        {
            detail = detail.push(action(name, op, p));
        }
        detail.into()
    }
}
