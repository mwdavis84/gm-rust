use super::*;
use crate::app::campus::{Form, Op, msg};
use chat_service::campus::{LIMIT, Tab};
use iced::widget::column;

impl App {
    pub(super) fn campus_view<'a>(&'a self, f: &'a Form, p: Colors) -> View<'a> {
        let tab = f.query.tab;
        let hint = |s: &'static str| text(s).size(13).color(p.muted);
        let mut panel = column![].spacing(9);
        if let Some(i) = f.destination {
            panel = panel.push(action("‹  Add members", msg(Op::Back), p)).push(
                text(format!("Choose for {}", self.chats[i].name))
                    .size(16)
                    .font(font(true))
                    .color(p.ink),
            );
        } else {
            let mut tabs = row![].spacing(5);
            for (target, label) in [
                (Tab::Groups, "Groups"),
                (Tab::Students, "Students"),
                (Tab::Profile, "My profile"),
            ] {
                tabs = tabs.push(
                    button(
                        text(label)
                            .size(14)
                            .font(font(true))
                            .color(if tab == target { p.blue } else { p.muted }),
                    )
                    .padding([7, 9])
                    .style(flat(
                        if target == tab {
                            p.active
                        } else {
                            Color::TRANSPARENT
                        },
                        p.active,
                        7.,
                    ))
                    .on_press(msg(Op::Switch(target))),
                );
            }
            panel = panel.push(tabs);
        }
        let mut body = column![].spacing(9);
        if !f.school.is_empty() {
            body = body.push(text(&f.school).font(font(true)).size(18).color(p.ink));
        }
        let field = |name: &'static str, s: &str, change: fn(String) -> Op| {
            text_input(name, s)
                .on_input(move |v| msg(change(v)))
                .padding(8)
                .size(14)
                .style(manage::field_style(p))
        };
        if f.query.school.is_some() && tab != Tab::Profile {
            body = body.push(field("Filter this page by name", &f.name, Op::Name));
            if tab == Tab::Students {
                body = body.push(
                    row![
                        field("Class year", &f.query.year, Op::Year),
                        field("Major code", &f.query.major, Op::Major),
                        action("Apply", msg(Op::Search), p)
                    ]
                    .spacing(6)
                    .align_y(Center),
                );
                body = body.push(hint(if f.destination.is_some() {
                    "Choose a visible student to review before adding."
                } else {
                    "Only students visible to you appear. Pick students from Add members."
                }));
            }
        }
        if !f.message.is_empty() && tab != Tab::Profile {
            body = body.push(text(&f.message).size(14).color(p.muted));
        }
        if let Some(page) = &f.page {
            let mut count = 0;
            match tab {
                Tab::Groups => {
                    for g in page.groups.iter().filter(|g| f.matches(&g.name)) {
                        count += 1;
                        body = body.push(
                            container(
                                column![
                                    text(clip(&g.name, 65))
                                        .font(font(true))
                                        .color(p.ink)
                                        .size(15),
                                    text(clip(&g.description, 130)).size(13).color(p.muted)
                                ]
                                .spacing(4),
                            )
                            .padding(12)
                            .width(Fill)
                            .style(super::panel(p.field, 10.)),
                        );
                    }
                }
                Tab::Students => {
                    for s in page.students.iter().filter(|s| f.matches(&s.user.name)) {
                        count += 1;
                        let mut details = Vec::new();
                        if !s.year.is_empty() {
                            details.push(format!("Class of {}", s.year));
                        }
                        if !s.majors.is_empty() {
                            details.push(format!("Major {}", s.majors.join(", ")));
                        }
                        let mut line = row![
                            avatar(&s.user.name, 34., None, false),
                            column![
                                text(clip(&s.user.name, 45))
                                    .size(15)
                                    .font(font(true))
                                    .color(p.ink),
                                text(details.join(" · ")).size(13).color(p.muted)
                            ]
                            .width(Fill)
                        ]
                        .spacing(10)
                        .align_y(Center);
                        if let Some(i) = f.destination {
                            if self.chats[i]
                                .details
                                .as_ref()
                                .is_some_and(|g| g.find(&s.user.id).is_some())
                            {
                                line = line.push(hint("Member"));
                            } else if self
                                .desktop
                                .manage
                                .selected
                                .iter()
                                .any(|u| u.id == s.user.id)
                            {
                                line = line.push(hint("Selected"));
                            } else {
                                line = line.push(action(
                                    "Pick",
                                    msg(Op::Pick(self.desktop.campus_serial, s.user.id.clone())),
                                    p,
                                ));
                            }
                        }
                        body = body.push(
                            container(line)
                                .padding(9)
                                .width(Fill)
                                .style(super::panel(p.field, 10.)),
                        );
                    }
                }
                Tab::Profile => {
                    if let (Some(old), Some(d)) = (&page.profile, &f.draft) {
                        let audience = match d.visibility.as_str() {
                            "visible" => "Everyone at school",
                            "graduation_year" => "My class year",
                            "major" => "My major",
                            _ => "Nobody",
                        };
                        if f.confirm {
                            let year = if d.year.is_empty() {
                                "Not shown"
                            } else {
                                &d.year
                            };
                            body=body.push(text(format!("Save your school profile?\n\nVisible to · {audience}\nGraduation · {year}\nMajor codes · {}",d.majors.join(", "))).size(15).color(p.ink));
                            if self.desktop.campus_saving {
                                body = body.push(hint("Saving…"));
                            } else {
                                body = body
                                    .push(manage::primary(
                                        "Save campus profile",
                                        Some(msg(Op::Save)),
                                        p,
                                        false,
                                    ))
                                    .push(action("Cancel", msg(Op::Cancel), p));
                            }
                        } else {
                            body = body
                                .push(hint("Graduation year · Leave blank to hide your year"))
                                .push(field("Year", &d.year, Op::EditYear))
                                .push(hint(
                                    "Major codes · Save separately from year and visibility",
                                ))
                                .push(field(
                                    "Comma-separated codes",
                                    &d.majors.join(","),
                                    Op::EditMajors,
                                ))
                                .push(hint("Who can find you in the directory?"));
                            for (value, label) in [
                                ("hidden", "Nobody"),
                                ("major", "My major"),
                                ("graduation_year", "My class year"),
                                ("visible", "Everyone at school"),
                            ] {
                                body =
                                    body.push(
                                        button(text(label).size(14).color(
                                            if value == d.visibility { p.blue } else { p.ink },
                                        ))
                                        .width(Fill)
                                        .padding([6, 9])
                                        .style(flat(
                                            if value == d.visibility {
                                                p.active
                                            } else {
                                                p.field
                                            },
                                            p.active,
                                            6.,
                                        ))
                                        .on_press(msg(Op::Visibility(value.into()))),
                                    );
                            }
                            body = body.push(manage::primary(
                                "Review changes",
                                (old != d).then(|| msg(Op::Review)),
                                p,
                                false,
                            ));
                        }
                    } else {
                        body=body.push(hint("Full campus profile unavailable. Manage your school profile in GroupMe."));
                    }
                }
            }
            if count == 0 && tab != Tab::Profile {
                body = body.push(hint("No visible matches on this page."));
            }
            if f.query.offset > 0 || page.more {
                let mut paging = row![].align_y(Center);
                if f.query.offset > 0 {
                    paging = paging.push(action("Previous", msg(Op::Previous), p));
                }
                paging = paging
                    .push(space().width(Fill))
                    .push(
                        text(format!("Page {}", f.query.offset / LIMIT + 1))
                            .size(13)
                            .color(p.muted),
                    )
                    .push(space().width(Fill));
                if page.more {
                    paging = paging.push(action("Next", msg(Op::Next), p));
                }
                body = body.push(paging);
            }
        } else if !f.loading {
            body = body.push(action("Refresh", msg(Op::Search), p));
        }
        panel = panel.push(
            scrollable(body.padding(iced::Padding::default().right(12)))
                .id("campus-results")
                .height(Fill)
                .direction(rail_direction())
                .style(rail_style),
        );
        if tab == Tab::Profile && !f.message.is_empty() {
            panel = panel.push(text(&f.message).size(14).color(p.ink));
        }
        container(panel).height(450).into()
    }
}
