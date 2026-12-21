use super::*;
use crate::app::creation::{Form, Op};
use iced::widget::column;

pub(super) const NEW_GROUP: &str =
    "M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8M2 21v-2a7 5 0 0 1 14 0v2M19 7v8M15 11h8";

impl App {
    pub(super) fn creation_form(&self, form: &Form, p: Colors) -> View<'static> {
        let msg = Msg::CreateGroup;
        let g = form.draft();
        let name = g.name.trim();
        let saving = self.desktop.creating.is_some();
        let ready = !saving && form.picking.is_none();
        let valid = g.validate();
        let submit = (ready && valid.is_ok()).then_some(msg(Op::Submit));
        let field = |hint: &'static str, value: &str, op: fn(String) -> Op| {
            let input = text_input(hint, value)
                .padding(10)
                .size(15)
                .style(manage::field_style(p));
            if ready {
                input
                    .on_input(move |s| Msg::CreateGroup(op(s)))
                    .on_submit_maybe(submit.clone())
            } else {
                input
            }
        };
        let preview = if let Some(m) = &form.photo {
            self.thumb(m, 58.)
        } else if name.is_empty() {
            container(icon(NEW_GROUP, p.blue, 28., false))
                .center(58)
                .style(panel(p.active, 11.))
                .into()
        } else {
            avatar(name, 58., None, true)
        };
        let mut photo = row![preview].align_y(Center).spacing(8);
        if ready {
            if form.photo.is_some() {
                photo = photo
                    .push(action(
                        "Edit",
                        picture::msg(picture::Op::Open(self.main, picture::Target::Creation)),
                        p,
                    ))
                    .push(action("Remove", msg(Op::Remove), p));
            } else {
                photo = photo.push(action("Choose photo", msg(Op::Pick), p));
            }
        }
        let hint = |s: &'static str| text(s).size(13).color(p.muted);
        let mut body = column![
            photo,
            field("Group name", &g.name, Op::Name).id("group-name"),
            field("Topic (optional)", &g.topic, Op::Topic),
            line(p),
        ]
        .spacing(9);
        body = body.push(choices::check(
            "Customize access",
            g.access.is_some(),
            msg(Op::Customize),
            p,
        ));
        if let Some(a) = &g.access {
            body = body
                .push(choices::selector(
                    "Group type",
                    a.open,
                    [(false, "Closed"), (true, "Open")],
                    form.type_menu,
                    msg(Op::TypeMenu),
                    |open| msg(Op::OpenGroup(open)),
                    p,
                ))
                .push(hint(if a.open {
                    "All members can manage settings and people."
                } else {
                    "Only admins can manage settings and people."
                }))
                .push(choices::check(
                    "Show in Discover",
                    a.searchable,
                    msg(Op::Discover),
                    p,
                ));
            if a.searchable {
                body = body.push(hint("Anyone can find this group in Discover."));
            }
            body = body.push(choices::check(
                "Require approval to join",
                a.approval,
                msg(Op::Approve),
                p,
            ));
            if a.approval {
                body = body.push(field(
                    "Join question (optional)",
                    &form.access.question,
                    Op::Question,
                ));
            }
        } else {
            body = body.push(hint("Use GroupMe’s default permissions and visibility."));
        }
        let error = if !form.error.is_empty() {
            Some(form.error.clone())
        } else {
            valid.err().filter(|_| !g.name.is_empty())
        };
        // Reserve the footer first, even at minimum window height.
        let height = match &g.access {
            None => 320,
            Some(a) if a.approval || form.type_menu => 540,
            Some(_) => 480,
        };
        container(
            column![
                scrollable(body.padding(iced::Padding::default().left(6).right(14)))
                    .height(Fill)
                    .direction(rail_direction())
                    .style(rail_style),
                match error {
                    Some(message) => text(message).size(13).color(p.ink),
                    None => hint("Link sharing is off. You can add people next."),
                },
                manage::primary(
                    if saving {
                        "Creating group…"
                    } else {
                        "Create group"
                    },
                    submit,
                    p,
                    false
                )
            ]
            .spacing(12),
        )
        .height(height)
        .into()
    }
}
