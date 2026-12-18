use super::*;
use crate::app::discovery::{Browser, Op, msg};
use chat_service::{Directory, Listing};
use iced::widget::column;

impl App {
    pub(super) fn discovery_dialog(&self, d: &Browser, p: Colors) -> (&'static str, View<'static>) {
        let hint = |s: &str| text(s.to_owned()).size(13).color(p.muted);
        let button_for = |label: &str, op| action(label, msg(op), p);
        let details = |g: &Listing| {
            let mut line = g.category.to_string();
            if let Some(n) = g.count {
                line.push_str(&format!(" · {n} members"));
            }
            if self.directory_member(&g.id) && !d.unconfirmed.contains(&g.id) {
                line.push_str(" · Joined");
            } else if g.pending {
                line.push_str(" · Pending");
            } else if g.approval {
                line.push_str(" · Approval");
            }
            line
        };
        let mut body = column![].spacing(12).width(Fill);
        let title = if let Some(i) = d.selected {
            let g = &d.results[i];
            body = body.push(button_for("‹ Results", Op::Back)).push(
                container(
                    row![
                        self.face(self.main, &g.name, 54., g.photo.as_deref(), true),
                        column![
                            text(g.name.clone()).font(font(true)).size(19).color(p.ink),
                            hint(&details(g))
                        ]
                        .spacing(4)
                        .width(Fill)
                    ]
                    .spacing(12)
                    .align_y(Center),
                )
                .padding(12)
                .style(panel(p.active, 12.)),
            );
            if !g.description.is_empty() {
                body = body.push(text(g.description.clone()).size(15).color(p.ink));
            }
            if let Some(q) = &g.question {
                body = body.push(
                    container(
                        column![
                            text("Membership question")
                                .size(14)
                                .font(font(true))
                                .color(p.blue),
                            text(q.clone()).size(14).color(p.ink)
                        ]
                        .spacing(5),
                    )
                    .width(Fill)
                    .padding(12)
                    .style(panel(p.field, 10.)),
                );
            }
            if !d.busy {
                body=body.push(hint(if g.pending {"Your request is pending. Check its status in GroupMe."}else{"Find this group in GroupMe’s Discover tab to join or request approval. Return here to check membership."}))
                    .push(row![button_for("Open GroupMe ↗",Op::Handoff),button_for("Check membership",Op::Refresh)].wrap());
            }
            "Group preview"
        } else {
            body = body.push(choices::tabs(
                [
                    (Directory::Search, "Search"),
                    (Directory::Popular, "Popular"),
                    (Directory::Trending, "Trending"),
                    (Directory::Nearby, "Nearby"),
                ]
                .map(|(mode, label)| (label, d.directory == mode, msg(Op::Tab(mode)))),
                p,
            ));
            let field = |label: &'static str, v: &str, op: fn(String) -> Op| {
                text_input(label, v)
                    .on_input(move |s| msg(op(s)))
                    .on_submit(msg(Op::Find))
                    .size(14)
                    .padding(9)
                    .style(manage::field_style(p))
            };
            if d.directory == Directory::Nearby {
                body=body.push(hint("Enter a point to share with GroupMe for this search. CrabMe won’t access your device location."))
                    .push(row![field("Latitude",&d.lat,Op::Lat),field("Longitude",&d.lon,Op::Lon)].spacing(8));
            }
            if matches!(d.directory, Directory::Search | Directory::Nearby) {
                body = body.push(
                    row![
                        field("Group name or topic", &d.keyword, Op::Keyword),
                        button_for("Search", Op::Find)
                    ]
                    .align_y(Center)
                    .spacing(6),
                );
            }
            for (i, g) in d.results.iter().enumerate() {
                body = body.push(
                    button(
                        row![
                            self.face(self.main, &g.name, 40., g.photo.as_deref(), true),
                            column![
                                text(clip(&g.name, 42))
                                    .font(font(true))
                                    .size(15)
                                    .color(p.ink),
                                hint(&details(g))
                            ]
                            .spacing(3)
                            .width(Fill),
                            icon("M9 5l7 7-7 7", p.blue, 16., false)
                        ]
                        .spacing(10)
                        .align_y(Center),
                    )
                    .padding(10)
                    .style(flat(Color::TRANSPARENT, p.active, 8.))
                    .on_press_maybe((!d.busy).then_some(msg(Op::Select(i)))),
                );
            }
            if d.searched && d.results.is_empty() {
                body = body.push(hint("No groups found. Try another search."));
            }
            if !d.busy && d.next.is_some() {
                body = body.push(button_for("More groups", Op::More));
            }
            "Discover groups"
        };
        if d.busy {
            body = body.push(hint("Checking GroupMe…"));
        }
        if !d.notice.is_empty() {
            body = body.push(text(d.notice.clone()).size(14).color(p.ink));
        }
        (
            title,
            container(
                scrollable(body.padding([0, 7]))
                    .height(iced::Length::Shrink)
                    .direction(rail_direction())
                    .style(rail_style),
            )
            .max_height(478)
            .into(),
        )
    }
}
