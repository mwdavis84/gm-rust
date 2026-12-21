use super::*;
use crate::app::invites::{Dialog, Op};
use iced::widget::column;

impl App {
    pub(super) fn invitation(&self, d: &Dialog, p: Colors) -> (&'static str, View<'static>) {
        let hint = |s: &'static str| text(s).size(14).color(p.muted);
        let choice = |label: &str, op| action(label, Msg::Invite(op), p);
        let mut body = column![].spacing(10).width(Fill);
        let title = if let Some(i) = d.sharing {
            body = body.push(
                text(self.chats[i].name.clone())
                    .font(font(true))
                    .color(p.ink)
                    .size(19),
            );
            if let Some(link) = &d.link {
                if let Some(qr) = &d.qr {
                    body = body.push(
                        container(iced::widget::image(qr.clone()).width(202).height(202))
                            .center_x(Fill),
                    );
                }
                body=body.push(hint("Anyone with this link or code can request access. Only share it with people you trust."));
                let buttons = row![action("Copy link", Msg::Copy(link.url.clone()), p)].spacing(8);
                #[cfg(windows)]
                let buttons = buttons.push(choice("Share…", Op::System));
                body = body.push(buttons);
            }
            "Share invitation"
        } else {
            if let Some(link) = &d.link {
                body = body.push(
                    text("GroupMe invitation")
                        .size(18)
                        .font(font(true))
                        .color(p.ink),
                );
                if !d.missing
                    && let Some(i) = self.invited_chat(link)
                {
                    body = body
                        .push(text(self.chats[i].name.clone()).color(p.ink))
                        .push(choice("Open chat", Op::Chat));
                } else {
                    body = body
                        .push(
                            text(format!("groupme.com  ·  Group {}", link.group))
                                .size(14)
                                .color(p.blue),
                        )
                        .push(action(
                            "Preview group",
                            crate::app::discovery::msg(crate::app::discovery::Op::Invitation(
                                link.clone(),
                            )),
                            p,
                        ))
                        .push(choice("Review in GroupMe ↗", Op::Visit));
                }
                body = body.push(choice("Use a different invitation", Op::Open(None)));
            } else if !d.busy {
                body = body
                    .push(hint(
                        "Paste a private group invitation or choose a QR image on this device.",
                    ))
                    .push(
                        text_input("GroupMe invitation link", &d.input)
                            .secure(true)
                            .padding(10)
                            .style(manage::field_style(p))
                            .on_input(|s| Msg::Invite(Op::Input(s)))
                            .on_submit(Msg::Invite(Op::Review)),
                    )
                    .push(
                        row![
                            choice("Review link", Op::Review),
                            choice("Scan QR image", Op::Scan)
                        ]
                        .wrap(),
                    )
                    .push(line(p));
                if self.active.service.supports_group_creation() {
                    body = body.push(action(
                        "New group",
                        Msg::CreateGroup(crate::app::creation::Op::Open),
                        p,
                    ));
                }
                body = body.push(choice("Open GroupMe to clone a group ↗", Op::Create));
            }
            if d.waiting {
                body=body.push(hint("Membership may still be pending. If the invitation expired, ask for a new link.")).push(choice("Refresh chats",Op::Refresh));
            }
            "Group invitations"
        };
        if d.busy {
            body = body.push(hint("Checking invitation…"));
        }
        if !d.notice.is_empty() {
            body = body.push(text(d.notice).size(14).color(p.ink));
        }
        (
            title,
            container(
                scrollable(body.padding([0, 7]))
                    .height(iced::Length::Shrink)
                    .direction(rail_direction())
                    .style(rail_style),
            )
            .max_height(440)
            .into(),
        )
    }
}
