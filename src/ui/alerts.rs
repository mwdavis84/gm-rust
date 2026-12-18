use super::*;
use crate::app::alerts::{Edit, Form, Mode, Preview};
use iced::widget::column;
const BELL: &str = "M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 20a2 2 0 0 0 4 0";
impl App {
    pub(super) fn alert_button(&self, i: Option<usize>, p: Colors) -> View<'static> {
        tool(
            BELL,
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
        use crate::app::alerts::Selector;
        let field = |hint: &str, value: &str, edit: fn(String) -> Edit| {
            text_input(hint, value)
                .style(manage::field_style(p))
                .size(14)
                .padding(8)
                .on_input(move |s| Msg::Alerts(edit(s)))
        };
        let note = |s: &'static str| text(s).size(13).color(p.muted);
        let scope = f.chat.map_or_else(
            || "All chats on this device".into(),
            |i| clip(&self.chats[i].name, 34),
        );
        let mut body = column![
            choices::section(BELL, &scope, p),
            choices::selector(
                "Notify me",
                f.rule.mode,
                [
                    (Mode::All, "All messages"),
                    (Mode::Direct, "Mentions and replies"),
                    (Mode::Muted, "Mute")
                ],
                f.selector == Some(Selector::Delivery),
                Msg::Alerts(Edit::Expand(Selector::Delivery)),
                |v| Msg::Alerts(Edit::Mode(v)),
                p
            )
        ]
        .spacing(10);
        if f.chat.is_some() {
            body = body.push(note("Account mute, snooze and mention rules still apply."));
        }
        if f.rule.mode == Mode::Direct {
            body = body.push(note("Includes replies to messages loaded in CrabMe."));
        }
        let mut snooze = row![
            text("Snooze until").size(14).color(p.ink).width(Fill),
            field("Off", &f.snooze, Edit::Snooze).width(108)
        ]
        .align_y(Center)
        .spacing(5);
        if !f.snooze.is_empty() {
            snooze = snooze.push(tool(
                CLOSE,
                "Clear snooze",
                Msg::Alerts(Edit::Snooze(String::new())),
                p,
            ))
        }
        body = body
            .push(line(p))
            .push(choices::section(choices::CLOCK, "Schedule · local time", p))
            .push(snooze);
        if f.chat.is_none() {
            body = body
                .push(text("Quiet hours").size(14).color(p.ink))
                .push(
                    row![
                        field("Start", &f.start, Edit::Start),
                        note("to"),
                        field("End", &f.end, Edit::End)
                    ]
                    .align_y(Center)
                    .spacing(9),
                )
                .push(note("Clear both times to turn off quiet hours."));
        }
        let exception = if f.chat.is_some() {
            "Allow this chat during quiet hours"
        } else {
            "Allow mentions and replies during quiet hours"
        };
        body = body.push(choices::check(
            exception,
            f.rule.exception,
            Msg::Alerts(Edit::Exception),
            p,
        ));
        if f.chat.is_none() {
            let (sender, content) = match f.preview {
                Preview::Full => ("Maya Chen", "Meet at the trailhead at 6?"),
                Preview::Sender => ("Maya Chen", "New message"),
                Preview::Private => (branding::NAME, "New message"),
            };
            let sample = container(
                row![
                    icon(BELL, p.blue, 19., false),
                    column![
                        text(sender).size(14).font(font(true)).color(p.ink),
                        text(content).size(13).color(p.muted)
                    ]
                    .spacing(2)
                    .width(Fill),
                    note("Example")
                ]
                .align_y(Center)
                .spacing(10),
            )
            .padding([10, 12])
            .style(panel(p.field, 8.));
            body = body
                .push(line(p))
                .push(choices::section(choices::LOCK, "On this device", p))
                .push(choices::selector(
                    "Preview",
                    f.preview,
                    [
                        (Preview::Full, "Sender and message"),
                        (Preview::Sender, "Sender only"),
                        (Preview::Private, "Hide details"),
                    ],
                    f.selector == Some(Selector::Content),
                    Msg::Alerts(Edit::Expand(Selector::Content)),
                    |v| Msg::Alerts(Edit::Preview(v)),
                    p,
                ))
                .push(sample)
                .push(choices::check(
                    "Play system sound",
                    !f.silent,
                    Msg::Alerts(Edit::Sound(!f.silent)),
                    p,
                ));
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
        // Allocate the footer first so an expanded list or validation error
        // can only shrink the scroll area on a short window.
        column![
            scrollable(body.padding(iced::Padding::ZERO.right(12)))
                .height(Fill)
                .direction(rail_direction())
                .style(rail_style),
            line(p),
            footer
        ]
        .spacing(10)
        .height(if f.chat.is_some() {
            if f.selector.is_some() { 440 } else { 330 }
        } else {
            565
        })
        .into()
    }
}
