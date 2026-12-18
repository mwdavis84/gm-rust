use super::*;
use crate::app::presence::Action as Activity;
use iced::widget::{checkbox, column};
impl App {
    pub(super) fn presence_controls(&self, i: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let epoch = self.epoch;
        let mut items = column![
            space().height(10),
            text("Activity in this chat")
                .size(15)
                .font(font(true))
                .color(p.ink)
        ]
        .spacing(10)
        .padding(iced::Padding::default().right(14));
        let hint = |s: String| text(s).size(13).color(p.muted);
        if !self.active.service.activity_available(&c.id) {
            return items
                .push(hint("Unavailable for pending or unverified chats.".into()))
                .into();
        }
        if c.can_post(&self.active.me.id) {
            items = items.push(
                checkbox(c.presence.share)
                    .label("Share when I’m typing")
                    .text_size(14)
                    .on_toggle(move |on| Msg::Presence(epoch, i, Activity::Share(on))),
            );
        }
        if c.peer.is_some() {
            items = items.push(
                checkbox(c.presence.display)
                    .label("Show seen receipts")
                    .text_size(14)
                    .on_toggle(move |on| Msg::Presence(epoch, i, Activity::Display(on))),
            );
            let explanation =
                "Reading won’t send a receipt. Share once to say you’ve seen their latest message.";
            items = items.push(hint(explanation.into()));
            if let Some(e) = c.receipt_target() {
                let label = if e.body.is_empty() {
                    "Attachment".into()
                } else {
                    e.body.chars().take(48).collect::<String>()
                };
                items = items.push(text(format!("“{label}”")).size(14).color(p.ink));
                if let Some((mid, status)) = &c.presence.result
                    && (*status == "Sharing…" || mid == &e.id)
                {
                    items = items.push(hint(status.to_string()));
                } else {
                    items = items.push(manage::primary(
                        "Share seen receipt",
                        Some(Msg::Presence(epoch, i, Activity::Send(e.id.clone()))),
                        p,
                        false,
                    ));
                }
            } else {
                items = items.push(hint("No new incoming message to acknowledge.".into()));
            }
        }
        items
            .push(hint("Settings reset on sign-out.".into()))
            .into()
    }
}
