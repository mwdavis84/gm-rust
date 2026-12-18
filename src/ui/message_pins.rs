use super::*;
use crate::app::message_pins::{Op, msg};
use iced::widget::column;
pub(super) const PIN: &str = "M14 3l7 7-3 1-4 5v4L4 10h4l5-4ZM4 20l6-6";
fn excerpt(m: &chat_service::PinnedMessage) -> String {
    if m.deleted {
        "Message deleted".into()
    } else if m.text.trim().is_empty() {
        "Attachment".into()
    } else {
        clip(&m.text, 140).replace(['\n', '\r'], " ")
    }
}
impl App {
    pub(super) fn pin_banner(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let pins = &self.chats[i].pins;
        let Some(m) = pins
            .rows
            .first()
            .filter(|m| pins.loaded && Some(&m.id) != pins.dismissed.as_ref())
        else {
            return space().height(0).into();
        };
        container(
            row![
                button(
                    row![
                        icon(PIN, p.blue, 18., false),
                        column![
                            text(format!("Pinned messages  ·  {}", pins.rows.len()))
                                .size(13)
                                .font(font(true))
                                .color(p.blue),
                            text(excerpt(m))
                                .size(13)
                                .color(p.ink)
                                .wrapping(text::Wrapping::None)
                                .height(19)
                        ]
                        .width(Fill)
                    ]
                    .align_y(Center)
                    .spacing(10)
                )
                .width(Fill)
                .padding([6, 12])
                .style(flat(p.active, p.field, 6.))
                .on_press(msg(Op::Open(id, i))),
                tool(CLOSE, "Dismiss pinned messages", msg(Op::Dismiss(id, i)), p)
            ]
            .align_y(Center),
        )
        .padding([4, 10])
        .style(panel(p.active, 0.))
        .into()
    }
    pub(super) fn pinned_panel(&self, id: Id, i: usize, p: Colors) -> View<'static> {
        let pins = &self.chats[i].pins;
        let mut body = column![].spacing(9);
        if !pins.error.is_empty() {
            body = body.push(text(pins.error.clone()).size(14).color(p.ink));
        }
        if pins.loaded && pins.rows.is_empty() {
            body = body.push(text("No pinned messages yet.").color(p.muted));
        }
        if pins.loaded {
            for m in &pins.rows {
                let mut entry = column![].spacing(6).width(Fill);
                if !m.author.is_empty() {
                    entry = entry.push(
                        text(m.author.clone())
                            .size(14)
                            .font(font(true))
                            .color(p.blue),
                    );
                }
                entry = entry.push(text(excerpt(m)).size(15).color(if m.deleted {
                    p.muted
                } else {
                    p.ink
                }));
                let active = !pins.busy && self.chats[i].can_post(&self.active.me.id);
                let jump = (!pins.busy && !m.deleted).then(|| msg(Op::Jump(id, i, m.id.clone())));
                if jump.is_some() {
                    entry = entry.push(text("Open in chat").size(13).color(p.blue));
                }
                let mut item = row![
                    button(entry)
                        .width(Fill)
                        .padding(6)
                        .style(flat(Color::TRANSPARENT, p.active, 6.))
                        .on_press_maybe(jump)
                ]
                .align_y(Center);
                if active {
                    item = item.push(action(
                        "Unpin",
                        msg(Op::Change(id, i, m.id.clone(), false)),
                        p,
                    ));
                }
                body = body.push(line(p)).push(item);
            }
        }
        if pins.busy {
            body = body.push(text("Checking pins…").size(14).color(p.muted));
        } else {
            body = body.push(action("Refresh", msg(Op::Refresh(i)), p));
        }
        container(
            scrollable(body.padding([0, 7]))
                .height(iced::Length::Shrink)
                .direction(rail_direction())
                .style(rail_style),
        )
        .max_height(462)
        .into()
    }
}
