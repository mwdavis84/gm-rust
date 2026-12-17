use super::*;
use iced::widget::column;

pub(super) fn sign_out(id: Id, p: Colors) -> View<'static> {
    let cancel = Msg::ConfirmLogout(false);
    let card = container(
        column![
            text("Sign out of CrabMe?")
                .size(20)
                .font(font(true))
                .color(p.ink),
            text("You’ll need to sign in again to access your chats.")
                .size(15)
                .color(p.muted),
            row![
                space().width(Fill),
                action("Cancel", cancel.clone(), p),
                button(
                    text("Sign out")
                        .size(14)
                        .font(font(true))
                        .color(Color::WHITE)
                )
                .padding([8, 16])
                .style(flat(rgb(0xbe3549), rgb(0xdd4051), 7.))
                .on_press(Msg::ConfirmLogout(true))
            ]
            .align_y(Center)
            .spacing(8)
        ]
        .spacing(16),
    )
    .padding(20)
    .width(Fill)
    .max_width(380)
    .style(panel(p.side, 16.));
    tab::layer(
        id,
        opaque(
            mouse_area(
                container(opaque(card))
                    .padding(14)
                    .center(Fill)
                    .style(panel(Color::from_rgba(0., 0., 0., 0.48), 0.)),
            )
            .on_press(cancel),
        ),
        true,
    )
}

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
