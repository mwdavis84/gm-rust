use super::*;
use crate::app::alerts::{Edit, Form, Mode, Preview};
use iced::widget::column;
impl App {
    pub(super) fn alert_button(&self, i: Option<usize>, p: Colors) -> View<'static> {
        tool(
            "M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 20a2 2 0 0 0 4 0",
            if i.is_some() {
                "Chat notifications"
            } else {
                "Notification settings"
            },
            Msg::Alerts(Edit::Open(i)),
            p,
        )
    }
    pub(super) fn alert_form(&self, f: &Form, p: Colors) -> View<'static> {
        let option = |name: &'static str, selected: bool, edit: Edit| {
            button(
                container(text(name).size(13).font(font(selected)).color(if selected {
                    p.blue
                } else {
                    p.ink
                }))
                .center_x(Fill),
            )
            .on_press(Msg::Alerts(edit))
            .padding([8, 2])
            .width(Fill)
            .style(flat(
                if selected { p.active } else { p.field },
                p.active,
                6.,
            ))
        };
        let field = |hint: &str, value: &str, edit: fn(String) -> Edit| {
            container(
                text_input(hint, value)
                    .style(input(p))
                    .size(14)
                    .padding(9)
                    .on_input(move |s| Msg::Alerts(edit(s))),
            )
            .style(panel(p.field, 6.))
            .width(Fill)
        };
        let label = |s: &'static str| text(s).size(13).font(font(true)).color(p.ink);
        let scope = f.chat.map_or_else(
            || "All chats on this device".into(),
            |i| clip(&self.chats[i].name, 34),
        );
        let mut body = column![
            text(scope).size(15).font(font(true)).color(p.ink),
            row![
                option("All", f.rule.mode == Mode::All, Edit::Mode(Mode::All)),
                option(
                    "Mentions",
                    f.rule.mode == Mode::Direct,
                    Edit::Mode(Mode::Direct)
                ),
                option("Mute", f.rule.mode == Mode::Muted, Edit::Mode(Mode::Muted))
            ]
            .spacing(5),
            text("Mentions includes replies to your loaded messages.")
                .size(12)
                .color(p.muted),
            label("Snooze until · local time"),
            row![
                field("Off", &f.snooze, Edit::Snooze),
                action("Clear", Msg::Alerts(Edit::Snooze(String::new())), p)
            ]
            .align_y(Center),
        ]
        .spacing(9);
        if f.chat.is_none() {
            body = body
                .push(label("Quiet hours · leave both blank to turn off"))
                .push(
                    row![
                        field("Start", &f.start, Edit::Start),
                        field("End", &f.end, Edit::End)
                    ]
                    .spacing(8),
                );
        }
        let exception = if f.chat.is_some() {
            "Allow this chat during quiet hours"
        } else {
            "Allow mentions and replies during quiet hours"
        };
        body = body
            .push(option(
                if f.rule.exception {
                    "Exception enabled"
                } else {
                    "No exception"
                },
                f.rule.exception,
                Edit::Exception,
            ))
            .push(text(exception).size(12).color(p.muted));
        if f.chat.is_none() {
            body = body
                .push(label("Preview"))
                .push(
                    row![
                        option(
                            "Full",
                            f.preview == Preview::Full,
                            Edit::Preview(Preview::Full)
                        ),
                        option(
                            "Sender",
                            f.preview == Preview::Sender,
                            Edit::Preview(Preview::Sender)
                        ),
                        option(
                            "Generic",
                            f.preview == Preview::Private,
                            Edit::Preview(Preview::Private)
                        )
                    ]
                    .spacing(5),
                )
                .push(label("Sound"))
                .push(
                    row![
                        option("System", !f.silent, Edit::Sound(false)),
                        option("Silent", f.silent, Edit::Sound(true))
                    ]
                    .spacing(5),
                );
        } else {
            body = body.push(
                text("Account-wide mute, snooze and mentions rules still apply.")
                    .size(12)
                    .color(p.muted),
            );
        }
        let mut footer = column![].spacing(6);
        if !f.error.is_empty() {
            footer = footer.push(text(f.error.clone()).size(13).color(p.ink));
        }
        footer = footer.push(
            row![
                space().width(Fill),
                action("Cancel", Msg::Desk(Cmd::Close), p),
                button(text("Apply").size(14).font(font(true)).color(Color::WHITE))
                    .padding([8, 16])
                    .style(flat(rgb(0x007fbe), rgb(0x00659b), 7.))
                    .on_press(Msg::Alerts(Edit::Apply))
            ]
            .spacing(6)
            .align_y(Center),
        );
        column![
            container(
                scrollable(body.padding(iced::Padding::new(0.).right(14)))
                    .style(rail_style)
                    .height(Fill)
            )
            .height(Fill)
            .max_height(if f.chat.is_some() { 310 } else { 495 }),
            footer
        ]
        .spacing(10)
        .into()
    }
}
