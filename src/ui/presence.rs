use super::*;
use iced::widget::column;
impl App {
    pub(super) fn privacy_controls(&self, p: Colors) -> View<'static> {
        use crate::app::presence::Preference;
        let prefs = &self.desktop.privacy;
        column![
            choices::section(choices::LOCK, "Privacy", p),
            choices::switch(
                "Share when I’m typing",
                prefs.share,
                Msg::Privacy(self.epoch, Preference::Share(!prefs.share)),
                p
            ),
            text("Applies to all groups and approved DMs where you can post.")
                .size(13)
                .color(p.muted),
            choices::switch(
                "Show read receipts",
                prefs.display,
                Msg::Privacy(self.epoch, Preference::Display(!prefs.display)),
                p
            ),
            text("Shows when someone reads your DM. Reading a message never sends a receipt.")
                .size(13)
                .color(p.muted),
            text("Both settings reset on sign-out.")
                .size(13)
                .color(p.muted)
        ]
        .spacing(6)
        .into()
    }
}
