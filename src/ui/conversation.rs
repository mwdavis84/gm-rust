use super::*;
use iced::widget::column;
impl App {
    pub(super) fn conversation(&self, id: Id, p: Colors) -> View<'_> {
        let i = self.index(id);
        let c = &self.chats[i];
        let narrow = id == self.main && self.desktop.narrow;
        let wide = id == self.main && self.desktop.wide;
        let compact = id == self.main && (self.desktop.compact_header || narrow);
        let mut start = row![];
        if narrow {
            start = start.push(tool(
                "M20 12H4M11 5l-7 7 7 7",
                "Back to chats",
                Msg::Desk(Cmd::Back),
                p,
            ));
        }
        let mut header = start
            .push(if c.group && !wide && !narrow {
                let photo = if c.photo.is_some() {
                    self.face(id, &c.name, 42., c.photo.as_deref(), false)
                } else {
                    avatar(&c.name, 42., c.avatar, false)
                };
                clickable(photo, Msg::Desk(Cmd::Info(id, i)))
            } else {
                self.portrait(id, &c.name, 42., c.avatar, c.photo.as_deref())
            })
            .push(
                column![
                    {
                        let label = container(
                            text(clip(
                                c.topic.as_ref().map_or(&c.name, |t| &t.name),
                                if compact { 15 } else { 56 },
                            ))
                            .wrapping(text::Wrapping::None)
                            .font(font(true))
                            .size(if compact { 16 } else { 18 })
                            .color(p.ink),
                        )
                        .clip(true)
                        .height(25)
                        .width(Fill);
                        if wide {
                            View::from(label)
                        } else {
                            View::from(
                                button(label)
                                    .width(Fill)
                                    .padding(0)
                                    .style(flat(Color::TRANSPARENT, p.field, 5.))
                                    .on_press(Msg::Desk(Cmd::Info(id, i))),
                            )
                        }
                    },
                    self.member_button(id, i, p)
                ]
                .width(Fill)
                .spacing(2),
            )
            .spacing(if compact { 6 } else { 11 })
            .align_y(Center);
        if !compact && (self.previous.is_some() || !self.active.caps.send) {
            header = header.push(tool(REFRESH, "Refresh messages", Msg::Refresh(i), p));
        }
        if id == self.main && !compact {
            header = header.push(tool(POP, "Open in new window  ·  Ctrl O", Msg::Pop, p));
        }
        if !wide {
            if c.group && c.topic.is_none() {
                header = header.push(tool(
                    manage::SETTINGS,
                    "Group settings",
                    Msg::Manage(crate::app::manage::Edit::Open(
                        id,
                        i,
                        crate::app::manage::Page::Settings,
                    )),
                    p,
                ))
            }
            header = header.push(tool(
                attachments::GALLERY,
                "Gallery",
                Msg::View(Action::Gallery(id)),
                p,
            ));
        }
        if id == self.main && !compact {
            header = header.push(tool(CLOSE, "Close chat", Msg::Desk(Cmd::Back), p));
        }
        let history = self.timeline(
            id,
            i,
            if self.backdrop(i).is_some() {
                self.over_background(p)
            } else {
                p
            },
        );
        // The timeline must keep its widget state when a backdrop is set or reset.
        let background: View<'static> = self
            .backdrop(i)
            .map(|bg| self.wallpaper(bg, p))
            .unwrap_or_else(|| space().width(Fill).height(Fill).into());
        let history = stack![background, history];
        let mut footer = column![].spacing(8);
        if self.desktop.seeking.contains_key(&id) {
            footer = footer.push(
                text("Finding original message…   Esc to cancel")
                    .size(13)
                    .color(p.muted),
            )
        } else {
            if let Some(error) = self.fx.jump_error.get(&id) {
                footer = footer.push(text(*error).size(13).color(p.muted));
            }
            let mut nav = row![].align_y(Center);
            if self.fx.returns.contains_key(&id) {
                nav = nav.push(action("Return", Msg::Desk(Cmd::Return(id)), p));
            }
            if c.unread > 0 || c.reminder.is_some() {
                nav = nav
                    .push(action("First unread", Msg::Desk(Cmd::CatchUp(id, i)), p))
                    .push(action("Latest", Msg::Bottom(id), p));
            }
            if c.unread > 0 || c.reminder.is_some() || self.fx.returns.contains_key(&id) {
                footer = footer.push(nav);
            }
        }
        if !c.notice.is_empty() {
            footer = footer.push(text(&c.notice).size(14).color(p.muted));
        }
        if !c.can_post(&self.active.me.id) {
            footer = footer.push(
                text(match &c.topic {
                    Some(t) if t.access == chat_service::TopicAccess::Unknown => {
                        "Read only · Topic permissions unavailable"
                    }
                    Some(_) if c.details.is_none() => "Read only · Checking topic membership",
                    Some(_) => "Only authorized members can post in this topic.",
                    None => "Only admins can post in this announcement group.",
                })
                .color(p.muted)
                .size(13),
            );
        } else if !self.active.caps.send {
            footer = footer.push(
                text("Read only  ·  Refresh for updates")
                    .color(p.muted)
                    .size(13),
            );
        } else {
            if self.fx.reconnecting {
                footer = footer.push(
                    text("Reconnecting to live updates…")
                        .size(13)
                        .color(p.muted),
                );
            }
            if let Some(form) = &c.correction {
                footer = footer.push(self.correction_box(id, i, form, p));
            } else {
                if let Some(f) = &c.failure {
                    footer = footer.push(self.recovery_box(id, i, c, f, p));
                }
                footer = footer.push(self.compose_box(id, i, c, p));
            }
        }
        container(column![
            container(header).padding([14, if compact { 8 } else { 16 }]),
            line(p),
            self.pin_banner(id, i, p),
            container(
                container(column![
                    history,
                    container(footer).padding([14, if narrow { 8 } else { 22 }])
                ])
                .max_width(800)
                .width(Fill)
            )
            .center_x(Fill)
            .height(Fill)
        ])
        .style(panel(p.base, 0.))
        .width(Fill)
        .height(Fill)
        .into()
    }
}
