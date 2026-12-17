use super::*;
use iced::widget::column;

pub(super) fn policy_links(p: Colors) -> View<'static> {
    row![
        action("Terms", Msg::Legal(Some(Policy::Terms)), p),
        action("Privacy", Msg::Legal(Some(Policy::Privacy)), p),
    ]
    .into()
}

impl App {
    pub(super) fn welcome_view(&self, p: Colors) -> View<'_> {
        if let Some(policy) = self.legal {
            let source = match policy {
                Policy::Terms => include_str!("../../TERMS.md"),
                Policy::Privacy => include_str!("../../PRIVACY.md"),
            };
            let mut body = column![].spacing(12).max_width(700).padding(20);
            for line in source.lines().filter(|line| !line.is_empty()) {
                body = if let Some(title) = line.strip_prefix("# ") {
                    body.push(text(title).font(font(true)).size(26))
                } else if let Some(title) = line.strip_prefix("## ") {
                    body.push(text(title).font(font(true)).size(19))
                } else if line.starts_with("https://") {
                    body.push(action(line, Msg::Url(line.into()), p))
                } else {
                    body.push(text(line).size(16))
                };
            }
            return column![
                row![
                    action("Back", Msg::Legal(None), p),
                    space().width(Fill),
                    policy_links(p)
                ]
                .padding(10),
                scrollable(container(body).center_x(Fill)).height(Fill)
            ]
            .into();
        }
        let mut card = column![
            text(format!("Welcome to {}!", branding::NAME))
                .size(30)
                .font(font(true))
                .center(),
            mascot(self.dark, 104.),
            text("An independent client powered by GroupMe®")
                .size(15)
                .center(),
            text("Not built or endorsed by GroupMe or Microsoft.")
                .color(p.muted)
                .size(13)
                .center(),
            row![
                policy_links(p),
                action(
                    "GroupMe Terms",
                    Msg::Url("https://groupme.com/terms".into()),
                    p
                )
            ],
        ]
        .align_x(Center)
        .spacing(12)
        .padding(20)
        .max_width(460);
        if !self.status.is_empty() {
            card = card.push(text(&self.status).center().size(15));
        }
        if self.connect.is_none() {
            card = card.push(text("Sign-in requires a build with GroupMe support."));
        } else if !cfg!(windows) {
            card = card.push(text("GroupMe sign-in currently requires Windows."));
        } else if !self.busy {
            if self.pending.is_some() {
                card = card
                    .push(action("Retry loading chats", Msg::LoadGroups, p))
                    .push(action("Sign out", Msg::Logout, p));
            } else {
                card = card.push(iced::widget::checkbox(self.agreed)
                    .label("I agree to the GroupMe Terms and CrabMe Terms and acknowledge the Privacy Policy.")
                    .on_toggle(Msg::Agree).text_size(14))
                    .push(button(text("Sign in with GroupMe").font(font(true)))
                        .padding([12,24]).on_press_maybe(self.agreed.then_some(Msg::Login)));
            }
        }
        if cfg!(debug_assertions) && !self.busy && self.pending.is_none() {
            card = card.push(action("Back to local chats", Msg::Welcome(false), p));
        }
        container(scrollable(container(card).center_x(Fill)))
            .center(Fill)
            .style(panel(p.base, 0.))
            .into()
    }
}
