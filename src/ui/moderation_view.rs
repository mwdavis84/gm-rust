use super::*;
use crate::app::moderation::Review;
use iced::widget::column;

impl App {
    pub(super) fn remove_button(&self, id: Id, i: usize, uid: &str, p: Colors) -> View<'static> {
        let ink = if p.base.r < 0.5 {
            rgb(0xff8295)
        } else {
            rgb(0xb3233a)
        };
        button(
            text("Remove from group")
                .font(font(true))
                .size(14)
                .color(ink),
        )
        .padding([7, 10])
        .style(flat(Color::TRANSPARENT, p.field, 7.))
        .on_press(Msg::Desk(Cmd::RemoveFromGroup(id, i, uid.into())))
        .into()
    }

    pub(super) fn moderation_dialog(
        &self,
        i: usize,
        review: &Review,
        p: Colors,
    ) -> (&'static str, View<'static>) {
        let c = &self.chats[i];
        let group = clip(c.details.as_ref().map_or(&c.name, |g| &g.name), 64);
        let mut body = column![].spacing(10);
        let (title, label, description) = match review {
            Review::Remove(m) => (
                "Remove from group?",
                "Remove",
                format!(
                    "Remove {} from {group}? Their messages will stay in the chat.",
                    clip(&m.user.name, 54)
                ),
            ),
            Review::Delete(mid, kick) => {
                if let Some(entry) = c.entries.iter().find(|e| e.id == *mid) {
                    body = body
                        .push(
                            text(clip(&entry.name, 54))
                                .font(font(true))
                                .size(14)
                                .color(p.ink),
                        )
                        .push(text(clip(&entry.brief(), 120)).size(14).color(p.muted));
                }
                if let Some(m) = kick {
                    (
                        "Delete & kick?",
                        "Delete & kick",
                        format!(
                            "Permanently delete this message for everyone, then remove {} from {group}?",
                            clip(&m.user.name, 54)
                        ),
                    )
                } else {
                    (
                        "Delete message?",
                        "Delete",
                        "Permanently delete this message for everyone?".into(),
                    )
                }
            }
        };
        body = body.push(text(description).color(p.ink).size(14));
        let ready = self.can_confirm_moderation(i, review);
        if !ready && !c.writing && !c.loading {
            body = body.push(
                text("This action is no longer available. Check the chat and group permissions.")
                    .size(14)
                    .color(p.ink),
            );
        }
        let buttons = row![
            space().width(Fill),
            action("Cancel", Msg::Desk(Cmd::Close), p),
            container(manage::primary(
                label,
                ready.then_some(Msg::Desk(Cmd::Confirm)),
                p,
                true
            ))
            .width(128)
        ]
        .align_y(Center)
        .spacing(10);
        (
            title,
            column![
                scrollable(body)
                    .height(iced::Length::Shrink)
                    .style(rail_style),
                buttons
            ]
            .spacing(16)
            .into(),
        )
    }
}
