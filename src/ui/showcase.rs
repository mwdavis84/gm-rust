use super::*;
use crate::app::profile::details::{Op, msg};
use iced::widget::{column, image};

impl App {
    pub(super) fn showcase(&self, p: Colors) -> (&'static str, View<'_>) {
        let editor = &self.desktop.account;
        let f = editor.details.as_ref().unwrap();
        let ready = !editor.saving && !editor.picking;
        let title = |s: &'static str| text(s).size(14).font(font(true)).color(p.ink);
        let note = |s: &'static str| text(s).size(13).color(p.muted);
        let mut body = column![].spacing(9);
        let mut footer = row![
            action(
                if f.changed() { "Discard" } else { "Back" },
                msg(Op::Back),
                p
            ),
            space().width(Fill)
        ]
        .align_y(Center);
        if f.sharing && editor.saving {
            footer = row![];
        } else if f.sharing && f.confirm_sharing {
            let enabled = f.draft.share.is_some();
            let (question, warning, button) = if enabled {
                (
                    "Turn off profile sharing?",
                    "Existing links and printed QR codes will stop working. Turning sharing on again creates a new link.",
                    "Turn off sharing",
                )
            } else {
                (
                    "Enable profile sharing?",
                    "Anyone with your new link or QR code can reach your profile. You choose who receives it.",
                    "Enable sharing",
                )
            };
            body = body
                .push(title(question))
                .push(note(warning))
                .push(manage::primary(
                    button,
                    Some(msg(Op::ToggleSharing)),
                    p,
                    enabled,
                ));
            footer = row![action("Cancel", msg(Op::ConfirmSharing(false)), p)];
        } else if f.original.is_some() && f.sharing {
            if let Some(url) = &f.draft.share {
                let audience = "Anyone with this link or QR code can reach your GroupMe profile. Share it only with people you trust.";
                body = body
                    .align_x(Center)
                    .push(
                        text(&self.active.me.name)
                            .size(19)
                            .font(font(true))
                            .color(p.ink),
                    )
                    .push(note(audience).center());
                if let Some(qr) = &f.qr {
                    body = body.push(image(qr.clone()).width(200).height(200));
                }
                body = body.push(text(url).size(14).color(p.blue).center());
                footer = footer.push(action("Turn off", msg(Op::ConfirmSharing(true)), p));
                footer = footer.push(manage::primary("Copy link", Some(msg(Op::Copy)), p, false));
            } else if f.draft.can_toggle {
                body = body
                    .push(title("Sharing is off"))
                    .push(note("Your profile has no active sharing link or QR code."))
                    .push(action("Enable sharing", msg(Op::ConfirmSharing(true)), p));
            } else {
                let help = "Check profile sharing in GroupMe, then reopen this screen to refresh the link.";
                body = body.push(title("Sharing unavailable")).push(note(help));
            }
        } else if f.original.is_some() {
            let scope = "Visible on your account profile. Group nicknames and group pictures stay the same.";
            body = body.push(note(scope));
            if f.draft.bio.is_none() && f.draft.song.is_none() && f.draft.gallery.is_none() {
                body = body.push(note("GroupMe returned no editable details."));
            }
            let field = |label: &'static str, v: &str, change: fn(String) -> Op| {
                text_input(label, v)
                    .on_input_maybe(ready.then_some(move |v| msg(change(v))))
                    .style(manage::field_style(p))
                    .padding(9)
                    .size(14)
            };
            if let Some(v) = &f.draft.bio {
                body = body
                    .push(title("Bio"))
                    .push(field("A little about you", v, Op::Bio));
            }
            if let Some(v) = &f.draft.song {
                body =
                    body.push(title("Theme song"))
                        .push(field("Spotify track link", v, Op::Song));
            }
            if let Some(list) = &f.draft.gallery {
                body = body.push(
                    row![
                        title("Profile photos"),
                        space().width(Fill),
                        action("+ Add photo", msg(Op::Add), p)
                    ]
                    .align_y(Center),
                );
                for (chunk, photos) in list.chunks(3).enumerate() {
                    let mut line = row![].spacing(6);
                    for (offset, m) in photos.iter().enumerate() {
                        let i = chunk * 3 + offset;
                        let mut controls = row![].align_y(Center);
                        if i > 0 {
                            controls = controls.push(tool(
                                "M15 6l-6 6 6 6",
                                "Move earlier",
                                msg(Op::Left(i)),
                                p,
                            ));
                        }
                        controls =
                            controls.push(tool(CLOSE, "Remove photo", msg(Op::Remove(i)), p));
                        line = line.push(
                            column![
                                container(self.thumb(m, 70.))
                                    .padding(4)
                                    .style(panel(p.field, 8.)),
                                controls
                            ]
                            .align_x(Center)
                            .width(86),
                        );
                    }
                    body = body.push(line);
                }
                body = body.push(note(
                    "Move photos left to reorder. Keep at least three when saving a gallery.",
                ));
            }
            if let Some(n) = f.draft.interest_count {
                body = body.push(
                    text(format!("Interests ({n}) · Edit in GroupMe"))
                        .size(13)
                        .color(p.muted),
                );
            }
            footer = footer.push(manage::primary(
                "Save details",
                (ready && f.changed()).then_some(msg(Op::Save)),
                p,
                false,
            ));
        }
        let mut page = column![
            scrollable(body.padding(iced::Padding::default().right(12)))
                .height(Fill)
                .direction(rail_direction())
                .style(rail_style)
        ]
        .spacing(10);
        if !f.status.is_empty() {
            page = page.push(text(&f.status).size(14).color(p.ink));
        }
        (
            if f.sharing {
                "Share profile"
            } else {
                "Profile details"
            },
            container(page.push(footer))
                .height(
                    if f.sharing && (f.draft.share.is_none() || f.confirm_sharing) {
                        205.
                    } else if f.sharing {
                        414.
                    } else {
                        484.
                    },
                )
                .into(),
        )
    }
}
