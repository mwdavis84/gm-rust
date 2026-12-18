use super::*;
use crate::app::organization::Change;
use crate::app::organization::PinSync;
use iced::widget::column;

fn note(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
impl App {
    fn pin_order(&self, title: &'static str, ids: &[String], p: Colors) -> View<'static> {
        let mut list = column![choices::section(
            "M8 3h8v2l-1 1v5l3 3H6l3-3V6L8 5ZM12 14v7",
            title,
            p
        )]
        .spacing(6);
        if ids.is_empty() {
            list = list.push(note("No pins", p))
        }
        for (n, id) in ids.iter().enumerate() {
            let name = self
                .chats
                .iter()
                .find(|c| c.id == *id && !c.archived)
                .map_or("Unloaded chat", |c| &c.name);
            list = list.push(
                row![
                    note(format!("{:02}", n + 1), p),
                    text(name.to_owned()).color(p.ink).size(14)
                ]
                .spacing(10),
            )
        }
        list.width(Fill).into()
    }
    pub(super) fn pin_review(&self, sync: &PinSync, p: Colors) -> View<'static> {
        use PinSync::*;
        let close = Msg::Organize(Change::CancelPins);
        let title = row![
            text("Sync chat pins")
                .size(18)
                .font(font(true))
                .color(p.ink)
                .width(Fill)
        ]
        .align_y(Center);
        let mut body = column![if matches!(sync, Saving(_)) {
            title
        } else {
            title.push(tool(CLOSE, "Close", close.clone(), p))
        }]
        .spacing(12);
        let refresh = action("Refresh", Msg::Organize(Change::ComparePins), p);
        if self.previous.is_none() {
            body = body.push(note("Local sample · Simulated GroupMe pins", p))
        }
        match sync {
            Loading => body = body.push(note("Checking GroupMe pins…", p)),
            Saving(_) => body = body.push(note("Updating and checking pin order…", p)),
            Done(s) => {
                body = body.push(text(*s).size(15).color(p.ink)).push(action(
                    "Back to inbox",
                    close,
                    p,
                ))
            }
            Error(e) => {
                body = body
                    .push(note(e, p))
                    .push(refresh)
                    .push(action("Back to inbox", close, p))
            }
            Review {
                remote,
                merged,
                removed,
                ..
            } => {
                body = body
                    .push(self.pin_order("This device", &self.loaded_pins(), p))
                    .push(line(p))
                    .push(self.pin_order("GroupMe", remote, p));
                if merged != remote {
                    body = body.push(
                        container(self.pin_order("After sync", merged, p))
                            .width(Fill)
                            .padding(12)
                            .style(panel(p.field, 8.)),
                    );
                    if !removed.is_empty() {
                        body = body.push(self.pin_order("Will unpin on all devices", removed, p))
                    }
                    body=body.push(note("Update your account’s pins on all devices. Unloaded chats stay pinned. No messages are removed.",p))
 .push(manage::primary("Sync this order",Some(Msg::Organize(Change::PublishPins)),p,!removed.is_empty()));
                } else {
                    body = body.push(note("No changes to publish.", p))
                }
                body=body.push(line(p)).push(note("Restore replaces local pins for loaded chats with the GroupMe order. Offline edits will be lost.",p))
 .push(action("Restore from GroupMe",Msg::Organize(Change::RestorePins),p))
 .push(row![refresh,space().width(Fill),action("Cancel",close,p)]);
            }
        }
        scrollable(container(body).padding(18).width(Fill))
            .height(Fill)
            .style(rail_style)
            .into()
    }
}
