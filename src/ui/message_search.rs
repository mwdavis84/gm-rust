use super::*;
use crate::app::search::{Edit, Field, Flag};
use chrono::Local;
use iced::widget::column;
use iced::widget::{rich_text, span};

fn msg(edit: Edit) -> Msg {
    Msg::FindMessage(edit)
}
impl App {
    pub(super) fn search_messages(&self, id: Id, p: Colors) -> View<'_> {
        let Some((_, Panel::Search(s), _)) = &self.desktop.panel else {
            return space().into();
        };
        let field = |hint: &str, value: &str, field: Field| {
            text_input(hint, value)
                .on_input(move |v| msg(Edit::Input(field, v)))
                .on_submit(msg(Edit::Run))
                .padding(8)
                .style(manage::field_style(p))
                .size(14)
        };
        let filter = |label: &str, flag: Flag, on: bool| {
            choices::check(label, on, msg(Edit::Toggle(flag)), p)
        };
        let scope = s
            .chat
            .map_or_else(|| "All chats".to_owned(), |i| clip(&self.chats[i].name, 21));
        let mut heading = row![
            text(scope)
                .color(p.ink)
                .font(font(true))
                .size(14)
                .width(Fill)
        ]
        .align_y(Center);
        if id == self.main && self.desktop.open {
            heading = heading.push(action(
                if s.chat.is_some() {
                    "All chats"
                } else {
                    "This chat"
                },
                msg(Edit::Scope),
                p,
            ));
        }
        let today = crate::regional::REGION.date(Local::now().date_naive());
        let mut body = column![
            heading,
            field("Text or caption", &s.text, Field::Text).id("message-query"),
            row![
                field("Sender", &s.sender, Field::Sender),
                field(&format!("Date · {today}"), &s.date, Field::Date)
            ]
            .spacing(8),
            row![
                filter("Mentions", Flag::Mention, s.mention),
                filter("Attachments", Flag::Attachment, s.attachment),
                filter("Links", Flag::Link, s.link)
            ]
            .spacing(12)
            .wrap(),
            row![
                button(
                    text("Search loaded")
                        .color(Color::WHITE)
                        .font(font(true))
                        .size(13)
                )
                .padding([7, 12])
                .style(flat(rgb(0x007fbe), rgb(0x00659b), 6.))
                .on_press(msg(Edit::Run)),
                space().width(Fill),
                if s.scanning {
                    action("Stop", msg(Edit::Cancel), p)
                } else if s.more {
                    action("Search older", msg(Edit::Older), p)
                } else {
                    View::from(space().width(0))
                }
            ]
            .align_y(Center),
            text(if s.status.is_empty() {
                "Search loaded messages only. Choose a chat to search older history.".into()
            } else if s.scanning {
                format!("{} · Searching…", s.status)
            } else {
                s.status.clone()
            })
            .color(p.muted)
            .size(12)
        ]
        .spacing(8);
        if !s.hits.is_empty() {
            let list = self.message_hits(id, s, false, p);
            body = body.push(
                scrollable(list)
                    .height(Fill)
                    .id("message-results")
                    .style(rail_style),
            );
        }
        container(body).height(Fill).max_height(528).into()
    }

    pub(super) fn message_hits<'a>(
        &'a self,
        id: Id,
        s: &'a crate::app::search::Search,
        rail: bool,
        p: Colors,
    ) -> View<'a> {
        let list: View<'_> = Element::new(List {
            len: s.hits.len(),
            fixed: Some(76.),
            seek: None,
            measure: None,
            revision: s.generation,
            from_bottom: false,
            prefetch: None,
            key: Box::new(move |j| {
                let hit = &s.hits[j];
                hash((
                    s.generation,
                    hit.chat,
                    &hit.mid,
                    j,
                    self.dark,
                    self.chats[hit.chat].revision,
                    self.chats[hit.chat].archived,
                    self.scale(id).to_bits(),
                ))
            }),
            build: Box::new(move |j| {
                let hit = &s.hits[j];
                if self.chats[hit.chat].archived || self.chats[hit.chat].is_erased(&hit.mid) {
                    return container(text("Message deleted").color(p.muted).size(13))
                        .height(76)
                        .into();
                }
                let [before, matched, after] = hit.snippet.clone();
                let excerpt = rich_text([
                    span::<(), Font>(before).color(p.ink),
                    span(matched)
                        .color(p.blue)
                        .font(font(true))
                        .background(p.active),
                    span(after).color(p.ink),
                ])
                .size(14);
                button(
                    container(
                        column![
                            text(if rail {
                                clip(&hit.context, 29)
                            } else {
                                hit.context.clone()
                            })
                            .size(12)
                            .color(p.muted)
                            .wrapping(text::Wrapping::None)
                            .height(17),
                            excerpt
                        ]
                        .spacing(4),
                    )
                    .clip(true)
                    .width(Fill)
                    .height(60),
                )
                .height(76)
                .padding(8)
                .width(Fill)
                .style(flat(p.side, p.field, 6.))
                .on_press(if rail {
                    Msg::SelectResult(hit.chat, hit.mid.clone())
                } else {
                    msg(Edit::Jump(hit.chat, hit.mid.clone()))
                })
                .into()
            }),
        });

        list
    }
}
