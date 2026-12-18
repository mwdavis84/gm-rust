use super::*;
use crate::app::highlights::{Feed, Filter, Op, msg};
use iced::widget::column;
fn note(s: impl Into<String>, p: Colors) -> View<'static> {
    text(s.into()).size(13).color(p.muted).into()
}
impl App {
    pub(super) fn highlights_view(
        &self,
        id: Id,
        feed: &Feed,
        days: u32,
        limit: usize,
        filter: Option<Filter>,
        p: Colors,
    ) -> View<'static> {
        use Feed::*;
        let mut body = column![].spacing(9);
        let likes = matches!(feed, Given | Received | Top);
        if let Thread(..) = feed {
            let back = match &self.desktop.panel {
                Some((_, Panel::Highlights(_, _, _, _, Some(origin)), _)) => {
                    Op::Show(id, origin.feed.clone(), origin.days, origin.limit)
                }
                _ => Op::Show(id, Mentions, 0, 30),
            };
            body = body.push(action("‹  Activity", msg(back), p));
        } else {
            body = body.push(choices::tabs(
                [
                    ("Mentions", Mentions),
                    ("Replies", Replies),
                    ("Saved", Saved),
                    ("Likes", if likes { feed.clone() } else { Given }),
                ]
                .map(|(title, f)| {
                    (
                        title,
                        *feed == f,
                        msg(Op::Show(id, f, if title == "Likes" { days } else { 0 }, 30)),
                    )
                }),
                p,
            ));
        }
        if likes {
            body = body
                .push(choices::selector(
                    "Reactions",
                    feed.clone(),
                    [
                        (Given, "I gave"),
                        (Received, "I received"),
                        (Top, "Most popular"),
                    ],
                    filter == Some(Filter::Kind),
                    msg(Op::Menu(Filter::Kind)),
                    |kind| msg(Op::Show(id, kind, days, 30)),
                    p,
                ))
                .push(choices::selector(
                    "Message date",
                    days,
                    [
                        (1, "Last 24 hours"),
                        (7, "Last 7 days"),
                        (30, "Last 30 days"),
                        (0, "All time"),
                    ],
                    filter == Some(Filter::Period),
                    msg(Op::Menu(Filter::Period)),
                    |d| msg(Op::Show(id, feed.clone(), d, 30)),
                    p,
                ))
                .push(note("Includes custom reactions on loaded messages.", p));
        } else {
            body = body.push(note(
                match feed {
                    Saved => "Saved on this device until you sign out. Only IDs are stored.",
                    Thread(..) => "Loaded replies only. Select a message to open it in chat.",
                    _ => "Loaded messages only. Select a message to see replies.",
                },
                p,
            ))
        }
        let hits = self.highlights(feed, days);
        if hits.is_empty() {
            body = body.push(note("No matching messages yet.", p))
        }
        for h in hits.iter().take(limit) {
            let chat = h.index.map(|i| &self.chats[i]);
            let name = chat.map_or("Unavailable chat", |c| &c.name);
            let mut card =
                column![text(clip(name, 48)).color(p.blue).size(13).font(font(true))].spacing(5);
            let mut controls = column![].spacing(1);
            let mut target = None;
            if let Some(e) = h.entry {
                let mut meta = format!("{}  ·  {}  {}", clip(&e.name, 26), e.day, e.time);
                if h.count > 0 {
                    meta.push_str(&format!("  ·  {} reactions", h.count))
                }
                card = card
                    .push(note(meta, p))
                    .push(text(clip(&e.brief(), 170)).size(15).color(p.ink));
            } else {
                card = card.push(note(
                    if h.deleted {
                        "Message deleted"
                    } else {
                        "Message outside loaded history"
                    },
                    p,
                ))
            }
            if let Some(i) = h.index
                && !h.deleted
            {
                let jump = msg(Op::Jump(id, i, h.mid.into()));
                target = Some(jump.clone());
                if let Some(e) = h.entry {
                    if !matches!(feed, Thread(..)) {
                        target = Some(msg(Op::Show(id, Thread(i, e.root().into()), 0, 30)));
                        controls = controls.push(tool(
                            "M13 4h7v7M20 4 9 15M10 5H4v15h15v-6",
                            "Open in chat",
                            jump,
                            p,
                        ));
                    } else if let Some(r) = &e.reply
                        && !r.id.is_empty()
                    {
                        if self.chats[i].removed(&r.id) {
                            card = card.push(note("Parent deleted", p))
                        } else {
                            controls = controls.push(tool(
                                "M10 5 3 12l7 7v-4q8 0 11 5 0-11-11-11Z",
                                "Go to parent",
                                msg(Op::Jump(id, i, r.id.clone())),
                                p,
                            ));
                        }
                    }
                }
            }
            if h.entry.is_some() || *feed == Saved {
                let saved = self.bookmarked(h.chat, h.mid);
                controls = controls.push(tool(
                    if saved {
                        "M5 3h14v18l-7-5-7 5ZM8 9l3 3 5-6"
                    } else {
                        "M5 3h14v18l-7-5-7 5Z"
                    },
                    if saved {
                        "Remove from saved"
                    } else {
                        "Save message"
                    },
                    msg(Op::Toggle(h.chat.into(), h.mid.into())),
                    p,
                ));
            }
            let content = button(card.width(Fill))
                .padding(7)
                .width(Fill)
                .style(flat(Color::TRANSPARENT, p.active, 6.))
                .on_press_maybe(target);
            body = body.push(line(p)).push(row![content, controls].spacing(4));
        }
        if hits.len() > limit {
            body = body.push(action(
                &format!("Show more · {} remaining", hits.len() - limit),
                msg(Op::Show(id, feed.clone(), days, limit + 30)),
                p,
            ))
        }
        container(
            scrollable(container(body).padding(iced::Padding::default().right(12)))
                .style(rail_style),
        )
        .max_height(525)
        .into()
    }
}
