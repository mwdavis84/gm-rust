use super::*;
use iced::widget::column;
impl App {
    pub(super) fn entry(&self, id: Id, i: usize, j: usize, p: Colors) -> View<'static> {
        let c = &self.chats[i];
        let e = &c.entries[j];
        use chat_service::MessageKind as K;
        if e.span == 0 {
            return space().height(0).into();
        }
        if let K::Plan(key) = &e.kind {
            let mut out = column![].align_x(Center).width(Fill).spacing(6);
            if j == 0 || e.day != c.entries[j - 1].day {
                out = out.push(text(e.day.clone()).size(12).color(p.muted));
            }
            return container(out.push(self.plan_inline(id, i, key, &e.body, p)))
                .padding([6, 12])
                .into();
        }
        if !e.can_reply() {
            let mut events = column![].spacing(5).align_x(Center).width(Fill);
            if j == 0 || e.day != c.entries[j - 1].day {
                events = events.push(text(e.day.clone()).size(12).color(p.muted))
            }
            if e.span > 1 {
                let verb = match e.kind {
                    K::Joined => "joined the group",
                    K::Left => "left the group",
                    _ => "were removed",
                };
                let summary = format!(
                    "{} people {verb}  {}",
                    e.span,
                    if e.expanded { "⌃" } else { "⌄" }
                );
                events = events.push(
                    button(text(summary).size(13).color(p.blue))
                        .padding([5, 12])
                        .style(flat(p.field, p.active, 14.))
                        .on_press(Msg::Expand(i, e.id.clone())),
                );
                if e.expanded {
                    for row in c.entries.range(j..j + e.span) {
                        events =
                            events.push(text(row.body.clone()).size(13).center().color(p.muted))
                    }
                }
            } else if e.kind == K::Deleted {
                events = events
                    .push(
                        row![
                            text(e.name.clone())
                                .font(font(true))
                                .size(13)
                                .color(p.muted),
                            text(e.time.clone()).size(12).color(p.muted)
                        ]
                        .spacing(10)
                        .align_y(Center)
                        .width(Fill),
                    )
                    .push(
                        row![
                            icon("M4 6h16M9 6V3h6v3M6 6l1 15h10l1-15", p.muted, 15., false),
                            text("Message deleted").size(14).color(p.muted)
                        ]
                        .width(Fill)
                        .spacing(7)
                        .align_y(Center),
                    );
            } else {
                events = events.push(text(e.body.clone()).size(13).center().color(p.muted))
            }
            return container(events)
                .padding(iced::Padding::default().bottom(16))
                .width(Fill)
                .into();
        }
        let mut line1 = row![
            container(
                text(clip(&e.name, 32))
                    .wrapping(text::Wrapping::None)
                    .size(14)
                    .font(font(true))
                    .color(if e.mine { p.blue } else { p.ink })
            )
            .clip(true)
            .max_width(169)
            .height(20),
            text(e.time.clone()).size(12).color(p.muted),
        ]
        .spacing(9)
        .align_y(Center);
        if e.mine {
            line1 = line1.push(
                container(space())
                    .width(5)
                    .height(5)
                    .style(panel(p.blue, 3.)),
            );
        }
        let mut content = column![line1].spacing(1).width(Fill);
        if let Some(r) = &e.reply {
            content = content.push(self.quote_preview(i, id, r, p))
        }
        if !e.body.is_empty() {
            content = content.push(self.rich_body(id, i, e, p));
        }
        if let Some(pin) = &e.place {
            content = content.push(attachments::place_card(pin, p));
        }
        for m in e.media.iter().chain(&e.extra_images) {
            content = content.push(self.message_media(id, i, m, e, p));
        }
        for url in e
            .urls
            .iter()
            .filter(|u| !e.links.iter().any(|l| l.url == **u))
            .chain(e.links.iter().map(|l| &l.url))
        {
            let info = e
                .links
                .iter()
                .find(|l| l.url == *url)
                .or_else(|| self.fx.previews.get(url).and_then(Option::as_ref));
            let Some(target) = web_url(url) else { continue };
            let domain = url::Url::parse(&target)
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            let title = info
                .map(|l| l.title.as_str())
                .filter(|x| !x.is_empty())
                .unwrap_or(url);
            let mut labels = column![
                text(clip(&domain, 44)).size(12).color(p.blue).height(16),
                text(clip(title, 66))
                    .size(14)
                    .color(p.ink)
                    .font(font(true))
                    .height(19)
                    .wrapping(text::Wrapping::None)
            ]
            .width(Fill)
            .spacing(3);
            if let Some(link) = info
                && !link.description.is_empty()
            {
                labels = labels.push(
                    text(clip(&link.description, 128))
                        .color(p.muted)
                        .size(13)
                        .height(34),
                )
            }
            let mut inner = row![
                container(space())
                    .width(3)
                    .height(74)
                    .style(panel(p.blue, 2.))
            ]
            .align_y(Center)
            .spacing(10);
            if let Some(m) = info.and_then(|l| l.image.as_ref()) {
                inner = inner.push(self.thumb(m, 72.));
            }
            if let Some(external) = info.and_then(|l| l.external_thumbnail.as_ref()) {
                let host = url::Url::parse(external)
                    .ok()
                    .and_then(|u| u.host_str().map(str::to_owned))
                    .unwrap_or_default();
                inner = inner.push(
                    button(
                        column![
                            icon(PHOTO, p.blue, 22., false),
                            text("Load image").size(11).color(p.blue),
                            text(clip(&host, 13)).size(10).color(p.muted)
                        ]
                        .align_x(Center)
                        .spacing(3),
                    )
                    .padding(5)
                    .style(flat(p.base, p.rule, 6.))
                    .on_press(Msg::LoadThumbnail(url.clone())),
                );
            }
            let card = button(
                container(inner.push(container(labels).width(Fill).clip(true)))
                    .max_width(420)
                    .height(76)
                    .clip(true),
            )
            .padding(8)
            .style(flat(p.field, p.active, 9.))
            .on_press(Msg::Url(target));
            let key = url.clone();
            content = if info.is_some() {
                content.push(card)
            } else {
                content.push(iced::widget::sensor(card).on_show(move |_| Msg::Preview(key.clone())))
            };
        }
        if !e.reactions.is_empty() {
            let mut reactions = row![].spacing(5).align_y(Center);
            for r in &e.reactions {
                reactions = reactions.push(
                    mouse_area(
                        button(
                            row![
                                self.glyph(&r.icon, 18., p),
                                text(r.count)
                                    .size(12)
                                    .color(if r.mine { p.blue } else { p.ink })
                            ]
                            .align_y(Center)
                            .spacing(5),
                        )
                        .padding([3, 8])
                        .style(flat(if r.mine { p.active } else { p.field }, p.rule, 10.))
                        .on_press_maybe(
                            self.active
                                .caps
                                .like
                                .then(|| Msg::React(i, e.id.clone(), r.icon.clone())),
                        ),
                    )
                    .on_enter(Msg::Hover(id, i, e.id.clone(), r.icon.clone(), true))
                    .on_exit(Msg::Hover(
                        id,
                        i,
                        e.id.clone(),
                        r.icon.clone(),
                        false,
                    )),
                );
            }
            content = content.push(reactions.wrap());
        }
        let name = if e.mine {
            &self.active.me.name
        } else {
            &e.name
        };
        let photo = if e.mine && !c.group {
            self.active.me.photo.as_deref()
        } else {
            e.photo.as_deref().or({
                if e.mine {
                    self.active.me.photo.as_deref()
                } else {
                    None
                }
            })
        };
        let head = self.face(id, name, 36., photo, false);
        let head: View<'static> = if matches!(e.author.as_str(), "system" | "" | "0") {
            head
        } else {
            button(head)
                .padding(0)
                .style(styles::text)
                .on_press(Msg::Desk(Cmd::Profile(
                    id,
                    chat_service::User {
                        id: e.author.clone(),
                        name: name.clone(),
                        photo: photo.map(String::from),
                    },
                )))
                .into()
        };
        let body = row![head, container(content).clip(true).width(Fill)].spacing(12);
        let body: View<'static> = if self.active.caps.like {
            let pressed = e
                .reactions
                .iter()
                .any(|r| r.mine && r.icon == c.default_reaction);
            let glyph = if c.default_reaction == Icon::default() {
                icon(
                    HEART,
                    if pressed { rgb(0xed5d77) } else { p.muted },
                    16.,
                    pressed,
                )
            } else {
                self.glyph(&c.default_reaction, 18., p)
            };
            let tools = row![
                button(icon(
                    "M10 5L3 12l7 7v-4q8 0 11 5Q21 9 10 9Z",
                    p.muted,
                    17.,
                    false
                ))
                .padding(6)
                .style(flat(Color::TRANSPARENT, p.active, 7.))
                .on_press(Msg::Desk(Cmd::Reply(id, i, e.id.clone()))),
                button(container(glyph).center(20))
                    .padding(5)
                    .style(flat(Color::TRANSPARENT, p.field, 7.))
                    .on_press(Msg::React(i, e.id.clone(), c.default_reaction.clone())),
                button(icon(SMILE, p.muted, 17., false))
                    .padding(6)
                    .style(flat(Color::TRANSPARENT, p.field, 7.))
                    .on_press(Msg::Picker(id, Some(e.id.clone())))
            ]
            .align_y(Center);
            iced::widget::hover(
                body,
                container(container(tools).style(panel(p.field, 7.))).align_right(Fill),
            )
        } else {
            body.into()
        };
        let mut rows = column![].spacing(14);
        if j == 0 || e.day != c.entries[j - 1].day {
            rows = rows.push(
                row![
                    line(p),
                    text(e.day.clone()).size(12).color(p.muted),
                    line(p)
                ]
                .align_y(Center)
                .spacing(12),
            );
        }
        tab::row(
            mouse_area(
                container(rows.push(body))
                    .clip(true)
                    .padding(iced::Padding::default().bottom(if self.look.compact {
                        7
                    } else {
                        19
                    }))
                    .width(Fill),
            )
            .on_right_press(Msg::Menu(id, e.id.clone(), e.menu_text())),
            e.id.clone(),
            Msg::KeyMenu(id),
        )
    }
}
