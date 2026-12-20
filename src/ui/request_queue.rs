use super::*;
use crate::app::requests::Op;
use iced::widget::column;

pub(super) fn badge(n: usize) -> View<'static> {
    let label = if n > 99 {
        "99+".to_owned()
    } else {
        n.to_string()
    };
    container(text(label).font(font(true)).size(11).color(Color::WHITE))
        .center_x(if n > 99 {
            29
        } else if n > 9 {
            22
        } else {
            17
        })
        .center_y(17)
        .style(panel(rgb(0x0074b5), 9.))
        .into()
}

impl App {
    pub(super) fn inbox_button(&self, p: Colors) -> View<'static> {
        const DOTS: &str = "M5 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2M12 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2M19 11a1 1 0 1 1 0 2 1 1 0 1 1 0-2";
        let n = self.desktop.requests.total();
        if n == 0 {
            return tool(DOTS, "Inbox tools", Msg::Desk(Cmd::Tools), p);
        }
        let content = stack![
            container(icon(DOTS, p.ink, 19., false))
                .center_x(37)
                .center_y(37)
                .padding(iced::Padding::ZERO.top(8)),
            container(badge(n)).align_right(Fill)
        ];
        tooltip(
            button(content)
                .padding(0)
                .style(flat(Color::TRANSPARENT, p.active, 7.))
                .on_press(Msg::Desk(Cmd::Tools)),
            container(
                text(format!("Inbox tools · {n} pending"))
                    .size(13)
                    .color(p.ink),
            )
            .padding([6, 10])
            .style(panel(p.field, 6.)),
            tooltip::Position::FollowCursor,
        )
        .gap(10)
        .into()
    }

    pub(super) fn request_queue(&self, p: Colors) -> View<'static> {
        let summary = &self.desktop.requests;
        let mut body = column![
            row![
                action("‹ Inbox tools", Msg::Desk(Cmd::Tools), p),
                space().width(Fill),
                if summary.loading.is_some() {
                    View::from(text("Checking…").size(13).color(p.muted))
                } else {
                    action("Refresh", Msg::Requests(Op::Open), p)
                }
            ]
            .align_y(Center)
        ]
        .spacing(10);
        if summary.unavailable {
            body = body.push(
                text("Couldn’t refresh all groups. Open Members in a group to check its requests.")
                    .size(14)
                    .color(p.muted),
            );
        } else if summary.total() == 0 && summary.loading.is_none() {
            body = body.push(text("No join requests to review.").size(15).color(p.muted));
        }
        for chat in &self.chats {
            let n = summary.count(&chat.id);
            if n == 0 || chat.archived || !chat.group || chat.topic.is_some() {
                continue;
            }
            body = body.push(
                button(
                    row![
                        self.face(self.main, &chat.name, 40., chat.photo.as_deref(), true),
                        text(clip(&chat.name, 48))
                            .font(font(true))
                            .color(p.ink)
                            .size(15)
                            .width(Fill),
                        badge(n),
                        icon(choices::NEXT, p.muted, 14., false)
                    ]
                    .align_y(Center)
                    .spacing(10),
                )
                .width(Fill)
                .padding(8)
                .style(flat(Color::TRANSPARENT, p.active, 8.))
                .on_press(Msg::Requests(Op::Review(chat.id.clone()))),
            );
        }
        container(
            scrollable(body.padding([0, 7]))
                .height(iced::Length::Shrink)
                .direction(rail_direction())
                .style(rail_style),
        )
        .max_height(478)
        .into()
    }
}
