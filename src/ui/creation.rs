use super::*;
use crate::app::creation::{Form, Op};
use iced::widget::column;

pub(super) const NEW_GROUP: &str =
    "M9 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8M2 21v-2a7 5 0 0 1 14 0v2M19 7v8M15 11h8";
impl App {
    pub(super) fn creation_form(&self, form: &Form, p: Colors) -> View<'static> {
        let saving = self.desktop.creating.is_some();
        let name = form.name.trim();
        let valid = chat_service::group_name(name);
        let submit = (!saving && valid.is_ok()).then_some(Msg::CreateGroup(Op::Submit));
        let mut field = text_input("Group name", &form.name)
            .id("group-name")
            .padding(11)
            .size(16)
            .style(manage::field_style(p));
        if !saving {
            field = field
                .on_input(|s| Msg::CreateGroup(Op::Name(s)))
                .on_submit_maybe(submit.clone());
        }
        let preview = if name.is_empty() {
            View::from(
                container(icon(NEW_GROUP, p.blue, 25., false))
                    .center(46)
                    .style(panel(p.active, 9.)),
            )
        } else {
            avatar(name, 46., None, true)
        };
        let mut body = column![
            row![preview, field].align_y(Center).spacing(12),
            text("Only you will be in this group. Add people later from Members.")
                .size(14)
                .color(p.muted),
        ]
        .spacing(14);
        if !form.error.is_empty() {
            body = body.push(text(form.error.clone()).size(14).color(p.ink));
        } else if !form.name.is_empty()
            && let Err(e) = valid
        {
            body = body.push(text(e).size(14).color(p.ink));
        }
        body.push(manage::primary(
            if saving {
                "Creating group…"
            } else {
                "Create group"
            },
            submit,
            p,
            false,
        ))
        .into()
    }
}
