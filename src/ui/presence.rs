use super::*;
use crate::app::presence::Action as Activity;
use iced::widget::column;
impl App {
    pub(super) fn presence_controls(&self, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let epoch = self.epoch;
        let mut items = column![
            line(p),
            choices::section(choices::LOCK, "Activity in this chat", p)
        ]
        .spacing(6)
        .width(Fill);
        let hint = |s: String| text(s).size(13).color(p.muted);
        if !self.active.service.activity_available(&c.id) {
            return items
                .push(hint("Unavailable for pending or unverified chats.".into()))
                .into();
        }
        if c.can_post(&self.active.me.id) {
            items = items.push(choices::switch(
                "Share when I’m typing",
                c.presence.share,
                Msg::Presence(epoch, i, Activity::Share(!c.presence.share)),
                p,
            ));
        }
        if c.peer.is_some() {
            items = items.push(choices::switch(
                "Show seen receipts",
                c.presence.display,
                Msg::Presence(epoch, i, Activity::Display(!c.presence.display)),
                p,
            ));
            items = items
                .push(hint("Reading a message never sends a receipt.".into()))
                .push(line(p));
            if let Some(e) = c.receipt_target() {
                let label = if e.body.is_empty() {
                    "Attachment".into()
                } else {
                    e.body.chars().take(48).collect::<String>()
                };

                items = items
                    .push(
                        text("Latest message")
                            .color(p.muted)
                            .size(13)
                            .font(font(true)),
                    )
                    .push(
                        row![
                            container(space())
                                .width(3)
                                .height(20)
                                .style(panel(p.blue, 2.)),
                            text(label).size(14).color(p.ink).width(Fill)
                        ]
                        .spacing(8)
                        .align_y(Center),
                    );
                if let Some((mid, status)) = &c.presence.result
                    && (*status == "Sharing…" || mid == &e.id)
                {
                    items = items.push(hint(status.to_string()));
                } else {
                    items = items.push(action(
                        "Send seen receipt once",
                        Msg::Presence(epoch, i, Activity::Send(e.id.clone())),
                        p,
                    ));
                }
            } else {
                items = items.push(hint("No new incoming message to acknowledge.".into()));
            }
        }
        items
            .push(hint("Preferences reset on sign-out.".into()))
            .push(line(p))
            .into()
    }
}
